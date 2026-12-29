//! The document the layout lays out, read from the parts the writer produced.
//!
//! The pass measures the parts, not the request: the body, the styles, the numbering, the settings,
//! the header and the footer are read back through this reader, which makes its numbers
//! reproducible. The reader keeps only the shapes a created document carries — styled paragraphs,
//! runs, fields, tables, inline pictures, list items, footnotes, one section, a header and a
//! footer — and nothing else. A shape a created document cannot carry is not read as content; it is
//! skipped, and the layout therefore lays out the document this writer produced and no other.

use std::collections::HashMap;

use quick_xml::Reader;
use quick_xml::events::Event;

use super::text::Font;
use crate::operation::Failure;
use crate::package::family::{
    DOCX_BODY_PART, DOCX_FOOTER_PART, DOCX_FOOTNOTES_PART, DOCX_HEADER_PART, DOCX_NUMBERING_PART,
    DOCX_SETTINGS_PART, DOCX_STYLES_PART,
};

/// One page's geometry, in points: the page's own size, its margins, and where its header and footer
/// stand from the page's top and bottom edges.
#[derive(Clone, Copy)]
pub(crate) struct Page {
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) top: f64,
    pub(crate) right: f64,
    pub(crate) bottom: f64,
    pub(crate) left: f64,
    pub(crate) header: f64,
    pub(crate) footer: f64,
}

impl Page {
    /// The page a section that states none of its own is laid out as: the library's
    /// `sectionPageSizeDefaults` and `sectionMarginDefaults` — A4, an inch of margin and 708 twips
    /// of header and footer room — which is what the literals below are. A created document always
    /// states its section, so these are unreachable from the create path; the crate's layout data
    /// states only the constants the port reads, so these defaults are not carried in it. The
    /// renderer starts from the vocabulary's canvas instead.
    pub(crate) fn defaults() -> Self {
        // The library's own defaults, in the twips it states them in: A4's 11 906 by 16 838, an
        // inch of margin and 708 twips of header and footer room. They are the writer's and must
        // not follow the renderer's canvas, so they are stated here rather than read from it.
        Self {
            width: points(11_906.0),
            height: points(16_838.0),
            top: points(1_440.0),
            right: points(1_440.0),
            bottom: points(1_440.0),
            left: points(1_440.0),
            header: points(708.0),
            footer: points(708.0),
        }
    }
}

/// The element access a section's geometry is read through: the writer's own tree and the
/// renderer's are different types reading the same attributes, and one reader serves both.
pub(crate) trait Geometry {
    /// An attribute's value, by its qualified name.
    fn attribute(&self, name: &str) -> Option<&str>;
    /// The first child of this name.
    fn child(&self, name: &str) -> Option<&Self>;
}

/// A run of text: its characters, and the font they are measured in.
#[derive(Clone)]
pub(super) struct Run {
    pub(super) text: String,
    pub(super) font: Font,
}

/// An item of a paragraph: text, a tab, a page break, or a field whose text is a number the pass
/// works out.
#[derive(Clone)]
pub(super) enum Item {
    Text(Run),
    /// A tab, in the font of the run that carries it, which is what its line height is measured with.
    Tab(Font),
    PageBreak,
    /// A page reference, a page count or a page number, as the field's instruction names it, in the
    /// font of the run its cached result stands in.
    Field(Field, Font),
    /// An inline picture, by its own size in points. The line it stands in carries it, so it stands on
    /// the line's baseline and adds its height to the line.
    Drawing {
        width: f64,
        height: f64,
    },
}

/// A field the pass fills: its instruction, and the bookmark a page reference names.
#[derive(Clone)]
#[expect(
    clippy::enum_variant_names,
    reason = "the three are the page fields a created document writes"
)]
pub(super) enum Field {
    PageReference(String),
    PageCount,
    PageNumber,
}

/// How a paragraph spaces its lines.
#[derive(Clone, Copy)]
pub(super) enum LineSpacing {
    /// A multiple of the line's own height, as `w:line` with `auto` states it, in twentieths of a
    /// line.
    Multiple(f64),
    Exact(f64),
    AtLeast(f64),
}

/// A paragraph's own format, in points.
#[derive(Clone, Default)]
pub(super) struct ParagraphFormat {
    pub(super) indent_left: f64,
    pub(super) indent_right: f64,
    pub(super) first_line: f64,
    pub(super) space_before: Option<f64>,
    pub(super) space_after: Option<f64>,
    pub(super) line_spacing: Option<LineSpacing>,
    pub(super) page_break_before: bool,
    /// The paragraph's own tab stops, in points from the left text margin, as `w:tabs` states them.
    pub(super) tabs: Vec<TabStop>,
}

/// A tab stop: where it stands, and how the text after a tab lines up with it.
#[derive(Clone, Copy)]
pub(super) struct TabStop {
    pub(super) position: f64,
    pub(super) alignment: TabAlignment,
}

/// How a tab stop lines the text after a tab up with it.
#[derive(Clone, Copy)]
pub(super) enum TabAlignment {
    Left,
    Center,
    Right,
}

/// One paragraph: its items, its format, and what the pass must place for it.
#[derive(Clone, Default)]
pub(super) struct Paragraph {
    pub(super) items: Vec<Item>,
    pub(super) format: ParagraphFormat,
    /// The font of the paragraph's mark: the paragraph style chain's own run properties with the
    /// paragraph's own `w:pPr/w:rPr` over them, which is what an empty paragraph's line is measured
    /// with.
    pub(super) mark_font: Font,
    /// The bookmark a `_Toc` name stands at the paragraph's start, which is what a table of
    /// contents' page reference reads.
    pub(super) bookmark: Option<String>,
    /// The footnote the paragraph refers to, by its index among the footnotes.
    pub(super) footnote: Option<usize>,
}

/// A table cell: the blocks it holds.
#[derive(Clone)]
pub(super) struct Cell {
    pub(super) blocks: Vec<Block>,
}

/// A table row: its cells, and whether it may not split across pages.
#[derive(Clone)]
pub(super) struct Row {
    pub(super) cells: Vec<Cell>,
    pub(super) cant_split: bool,
}

/// A created table: its rows, its cell margins, and the width it gives itself.
#[derive(Clone)]
pub(super) struct Table {
    pub(super) rows: Vec<Row>,
    pub(super) margin_left: f64,
    pub(super) margin_right: f64,
    pub(super) margin_top: f64,
    pub(super) margin_bottom: f64,
    /// The share of the width it is in that the table gives itself, or `None` when it is sized to its
    /// content.
    pub(super) width: Option<f64>,
    /// The room the table's borders take, in points. The top and bottom ones are what a row counts
    /// around its own text — the table's top border above its first row and its inside borders
    /// between the rest — and the bottom one is also the border a table that breaks across pages
    /// draws below the row the break falls after.
    pub(super) border_left: f64,
    pub(super) border_right: f64,
    pub(super) border_top: f64,
    pub(super) border_inside: f64,
    pub(super) border_bottom: f64,
}

/// How a section starts relative to the one before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StartType {
    NextPage,
    Continuous,
    EvenPage,
    OddPage,
    NextColumn,
}

impl StartType {
    fn from_ooxml_word(word: &str) -> Option<Self> {
        Some(match word {
            "nextPage" => Self::NextPage,
            "continuous" => Self::Continuous,
            "evenPage" => Self::EvenPage,
            "oddPage" => Self::OddPage,
            "nextColumn" => Self::NextColumn,
            _ => return None,
        })
    }

    pub(crate) fn parse(word: &str) -> Option<Self> {
        let pair = crate::vocabulary::section_starts()
            .iter()
            .find(|pair| pair[0] == word)?;
        Self::from_ooxml_word(&pair[1])
    }

    pub(crate) fn as_ooxml(self) -> &'static str {
        crate::vocabulary::section_starts()
            .iter()
            .find(|pair| Self::from_ooxml_word(&pair[1]) == Some(self))
            .map(|pair| pair[1].as_str())
            .expect("the rules must state every section start")
    }

    pub(crate) fn values() -> String {
        crate::vocabulary::section_starts()
            .iter()
            .map(|pair| pair[0].as_str())
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub(crate) fn from_ooxml(word: Option<&str>) -> Self {
        word.and_then(Self::from_ooxml_word)
            .unwrap_or(Self::NextPage)
    }
}

/// One section's page geometry and start type.
#[derive(Clone)]
pub(super) struct SectionLayout {
    pub(super) page: Page,
    pub(super) columns: usize,
    pub(super) start: StartType,
}

/// A block of the body.
#[derive(Clone)]
pub(super) enum Block {
    Paragraph(Paragraph),
    Table(Table),
    /// A paragraph-level section break: the section ending here is laid out, and the next starts
    /// with the next section's geometry.
    SectionBreak,
}

/// The whole document the pass lays out.
pub(super) struct Content {
    pub(super) page: Page,
    pub(super) sections: Vec<SectionLayout>,
    pub(super) blocks: Vec<Block>,
    pub(super) header: Vec<Block>,
    pub(super) footer: Vec<Block>,
    /// The footnotes the document carries, in id order. A created document's footnote takes room at
    /// the bottom of the page its reference starts on.
    pub(super) footnotes: Vec<Paragraph>,
    /// The compatibility mode the settings part states, as `w:compatSetting` writes it: 15 for Word
    /// 2013 and later, and Word 2007's 12 when the part states none.
    pub(super) compatibility_mode: u32,
}

impl Content {
    /// Whether Chinese and Japanese characters break between each other: the rule is turned off in a
    /// mode older than Word 2010's, and a created document states Word 2013's.
    pub(super) fn ideographs(&self) -> bool {
        self.compatibility_mode >= word_2010_mode()
    }
}

/// A paragraph's own properties, before they are resolved against the styles.
#[derive(Default, Clone)]
struct ParagraphStyle {
    based_on: Option<String>,
    name: Option<String>,
    indent_left: Option<f64>,
    indent_right: Option<f64>,
    first_line: Option<f64>,
    hanging: Option<f64>,
    space_before: Option<f64>,
    space_after: Option<f64>,
    line_spacing: Option<LineSpacing>,
    page_break_before: Option<bool>,
    tabs: Vec<TabStop>,
    /// The style's own run properties, which a paragraph of the style draws its text and its mark in.
    run: RunStyle,
}

/// A run's own properties, before they are resolved against the styles.
#[derive(Default, Clone)]
struct RunStyle {
    font: Option<String>,
    size: Option<f64>,
    bold: Option<bool>,
}

/// The style table a part states.
#[derive(Default)]
pub(super) struct Styles {
    paragraphs: HashMap<String, ParagraphStyle>,
    runs: HashMap<String, RunStyle>,
    default_paragraph: ParagraphStyle,
    default_run: RunStyle,
    /// The room the default table style's cells take around their text, from its `w:tblCellMar`: the
    /// margins a table that states none of its own is laid out with. A created table states none, and
    /// the created styles part is where its 108 twips a side come from.
    table_margins: CellMargins,
    numbering: HashMap<String, Level>,
}

/// The room a table's cells take around their text, each side `None` where nothing states it.
#[derive(Clone, Copy, Default)]
struct CellMargins {
    left: Option<f64>,
    right: Option<f64>,
    top: Option<f64>,
    bottom: Option<f64>,
}

/// The level of a list a paragraph belongs to, as the numbering part states it.
#[derive(Clone, Default)]
struct Level {
    /// The numbering definition the level belongs to: lists made from one definition count on from
    /// one another, as Word counts them.
    definition: String,
    indent_left: f64,
    hanging: f64,
    /// The level's text, with `%1` where the number goes.
    text: Option<String>,
    format: Option<String>,
    start: f64,
}

/// The number each list has counted to, by definition, for the document being read.
type Counters = HashMap<String, f64>;

impl Content {
    /// Read the parts a created document produced.
    ///
    /// # Errors
    ///
    /// A part that is not readable XML, which is the crate's own defect: the writer built it.
    pub(super) fn read(parts: &[(String, Vec<u8>)]) -> Result<Self, Failure> {
        let part = |name: &str| -> Option<&[u8]> {
            parts
                .iter()
                .find(|(part, _)| part == name)
                .map(|(_, bytes)| bytes.as_slice())
        };
        let styles = Styles::read(part(DOCX_STYLES_PART), part(DOCX_NUMBERING_PART))?;
        let document = part(DOCX_BODY_PART).ok_or_else(Failure::engine)?;
        let mut counters = Counters::new();
        let (blocks, page, sections) = read_body(document, &styles, &mut counters)?;
        let header = part(DOCX_HEADER_PART)
            .map(|bytes| read_blocks(bytes, &styles, &mut counters))
            .transpose()?
            .unwrap_or_default();
        let footer = part(DOCX_FOOTER_PART)
            .map(|bytes| read_blocks(bytes, &styles, &mut counters))
            .transpose()?
            .unwrap_or_default();
        let footnotes = part(DOCX_FOOTNOTES_PART)
            .map(|bytes| read_footnotes(bytes, &styles, &mut counters))
            .transpose()?
            .unwrap_or_default();
        Ok(Self {
            page,
            sections,
            blocks,
            header,
            footer,
            footnotes,
            compatibility_mode: match part(DOCX_SETTINGS_PART) {
                Some(settings) => compatibility_mode(settings)?,
                None => word_2007_mode(),
            },
        })
    }
}

/// The compatibility mode a settings part states, as `w:compatSetting` writes it. A part that states
/// none is laid out in the mode a document that states none is, which is Word 2007's.
pub(super) fn compatibility_mode(settings: &[u8]) -> Result<u32, Failure> {
    let root = tree(settings)?;
    Ok(root
        .child("w:compat")
        .and_then(|compat| {
            compat
                .children_named("w:compatSetting")
                .find(|setting| setting.attribute("w:name") == Some("compatibilityMode"))
                .and_then(|setting| setting.attribute("w:val"))
                .and_then(|value| value.trim().parse::<u32>().ok())
        })
        .unwrap_or_else(word_2007_mode))
}

/// The compatibility mode a document that states none is laid out in, from the layout data.
fn word_2007_mode() -> u32 {
    mode("WORD_2007_MODE")
}

/// The compatibility mode at which Word breaks lines between Chinese and Japanese characters, from
/// the layout data.
fn word_2010_mode() -> u32 {
    mode("WORD_2010_MODE")
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a compatibility mode is a small whole number the data states"
)]
fn mode(name: &str) -> u32 {
    constant(name) as u32
}

// ── reading XML ─────────────────────────────────────────────────────────────────────────────────

/// One element of a part, as the reader needs it: its name, its attributes and its children.
#[derive(Default)]
struct Node {
    name: String,
    attributes: Vec<(String, String)>,
    children: Vec<Node>,
    text: String,
}

impl Geometry for Node {
    fn attribute(&self, name: &str) -> Option<&str> {
        Node::attribute(self, name)
    }

    fn child(&self, name: &str) -> Option<&Self> {
        Node::child(self, name)
    }
}

impl Node {
    fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(attribute, _)| attribute == name)
            .map(|(_, value)| value.as_str())
    }

    fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|child| child.name == name)
    }

    fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.children.iter().filter(move |child| child.name == name)
    }
}

/// Read a part into its element tree. Comments and declarations are skipped; a text node is kept on
/// the element it stands in. The tree is bounded by the vocabulary's nesting bound, the same one the
/// document walk and the page view apply: a node is far larger than the tag that states it, so a part
/// of nested elements cannot allocate its way past what the package bound already allowed.
fn tree(bytes: &[u8]) -> Result<Node, Failure> {
    let mut reader = Reader::from_reader(bytes);
    reader.config_mut().trim_text(false);
    let mut buffer = Vec::new();
    let mut stack: Vec<Node> = vec![Node {
        name: String::new(),
        ..Node::default()
    }];
    let mut scopes = crate::names::Scopes::new();
    let max = crate::vocabulary::vocabulary().limits.xml_element_depth_max;
    loop {
        let Ok(event) = reader.read_event_into(&mut buffer) else {
            return Err(Failure::engine());
        };
        if scopes.advance(&event).is_err() {
            return Err(Failure::engine());
        }
        match event {
            Event::Start(start) => {
                if stack.len() >= max {
                    return Err(Failure::engine());
                }
                stack.push(element(&scopes, &start));
            }
            Event::Empty(start) => {
                if stack.len() >= max {
                    return Err(Failure::engine());
                }
                let node = element(&scopes, &start);
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(node);
                }
            }
            Event::End(_) => {
                if stack.len() > 1 {
                    let node = stack.pop().expect("a node to close");
                    if let Some(parent) = stack.last_mut() {
                        parent.children.push(node);
                    }
                }
            }
            Event::Text(text) => {
                if let Some(node) = stack.last_mut() {
                    node.text.push_str(text.as_ref());
                }
            }
            Event::CData(text) => {
                if let Some(node) = stack.last_mut() {
                    node.text.push_str(text.as_ref());
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    // The last node closed is the root; the frame the walk started in holds it.
    let mut root = stack.pop().unwrap_or_default();
    Ok(root.children.pop().unwrap_or(root))
}

/// One element, from its start tag: its name and its attributes in the vocabulary's conventional
/// spelling, resolved through the part's own declarations so the prefix it happens to use does not
/// decide which element this is. The renderer's own tree reader builds its nodes the same way in
/// `render::xml`; the two node types are separate, so the short walk is stated once beside each
/// rather than shared.
fn element(scopes: &crate::names::Scopes, start: &quick_xml::events::BytesStart<'_>) -> Node {
    let mut node = Node {
        name: scopes.element(start.name().as_ref()),
        ..Node::default()
    };
    for attribute in start.attributes().with_checks(false).flatten() {
        let key = attribute.key.as_ref();
        if crate::names::is_declaration(key) {
            continue;
        }
        node.attributes
            .push((scopes.attribute(key), attribute.value.to_string()));
    }
    node
}

/// The value of the first attribute of `names` the element states, for the two spellings a strict
/// part may use where a transitional one states another.
pub(crate) fn attribute_any<'a, G: Geometry>(node: &'a G, names: &[&str]) -> Option<&'a str> {
    names.iter().find_map(|name| node.attribute(name))
}

/// A length in twips as points: the unit a part states its lengths in, and the unit the page record
/// states them in.
pub(crate) fn points(twips: f64) -> f64 {
    twips / 20.0
}
/// A length in points, from a twips attribute. A value that is not a finite number is not stated at
/// all, so an infinity a part carries never reaches a page or a page count.
pub(crate) fn twips(value: Option<&str>) -> Option<f64> {
    value
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|points| points.is_finite())
        .map(points)
}

/// A section length in points, within the range a page can state: a length outside it is treated as
/// unstated rather than written or laid out.
fn section_length(value: Option<&str>, min: f64) -> Option<f64> {
    let points = twips(value)?;
    let max = crate::vocabulary::vocabulary().render.page_pt_max;
    (points >= min && points <= max).then_some(points)
}
/// Whether an `ST_OnOff` attribute states on.
pub(crate) fn on(value: Option<&str>) -> Option<bool> {
    value.map(|value| !matches!(value, "false" | "0" | "off"))
}

/// The list levels a numbering part states, by the `numId` a paragraph refers to them by.
///
/// The abstract numbers and the `num` instances that point at them are kept apart: an instance's
/// `numId` is its own number space, and one that happened to equal another abstract's id would
/// otherwise overwrite that abstract's level.
fn read_numbering(bytes: &[u8]) -> Result<HashMap<String, Level>, Failure> {
    let root = tree(bytes)?;
    let mut abstracts: HashMap<String, Level> = HashMap::new();
    for abstract_number in root.children_named("w:abstractNum") {
        let Some(id) = abstract_number.attribute("w:abstractNumId") else {
            continue;
        };
        let mut read = Level {
            definition: id.to_string(),
            start: 1.0,
            ..Level::default()
        };
        for level in abstract_number.children_named("w:lvl") {
            if level.attribute("w:ilvl") != Some("0") {
                continue;
            }
            let indent = level
                .child("w:pPr")
                .and_then(|properties| properties.child("w:ind"));
            read.indent_left = indent
                .and_then(|indent| twips(attribute_any(indent, &crate::names::EDGE_START)))
                .unwrap_or(0.0);
            // The level's hanging indent is what its marker hangs from, and it is stated by
            // the numbering part rather than restated here.
            read.hanging = indent
                .and_then(|indent| twips(indent.attribute("w:hanging")))
                .unwrap_or(0.0);
            read.text = level
                .child("w:lvlText")
                .and_then(|text| text.attribute("w:val"))
                .map(str::to_string);
            read.format = level
                .child("w:numFmt")
                .and_then(|format| format.attribute("w:val"))
                .map(str::to_string);
            read.start = level
                .child("w:start")
                .and_then(|start| start.attribute("w:val"))
                .and_then(|start| start.trim().parse::<f64>().ok())
                .unwrap_or(1.0);
        }
        abstracts.insert(id.to_string(), read);
    }
    let mut levels: HashMap<String, Level> = HashMap::new();
    for number in root.children_named("w:num") {
        let Some(id) = number.attribute("w:numId") else {
            continue;
        };
        let Some(abstract_id) = number
            .child("w:abstractNumId")
            .and_then(|abstract_id| abstract_id.attribute("w:val"))
        else {
            continue;
        };
        if let Some(level) = abstracts.get(abstract_id) {
            levels.insert(id.to_string(), level.clone());
        }
    }
    Ok(levels)
}

impl Styles {
    /// Read the style table and the numbering definitions a created document states.
    fn read(styles: Option<&[u8]>, numbering: Option<&[u8]>) -> Result<Self, Failure> {
        let mut table = Self::default();
        if let Some(bytes) = styles {
            let root = tree(bytes)?;
            if let Some(defaults) = root.child("w:docDefaults") {
                if let Some(run) = defaults
                    .child("w:rPrDefault")
                    .and_then(|node| node.child("w:rPr"))
                {
                    table.default_run = read_run_style(run);
                }
                if let Some(paragraph) = defaults
                    .child("w:pPrDefault")
                    .and_then(|node| node.child("w:pPr"))
                {
                    table.default_paragraph = read_paragraph_style(paragraph);
                }
            }
            for style in root.children_named("w:style") {
                let Some(id) = style.attribute("w:styleId") else {
                    continue;
                };
                match style.attribute("w:type") {
                    Some("paragraph") => {
                        let mut read = read_paragraph_style_node(style);
                        read.name = style
                            .child("w:name")
                            .and_then(|name| name.attribute("w:val"))
                            .map(str::to_string);
                        read.based_on = style
                            .child("w:basedOn")
                            .and_then(|base| base.attribute("w:val"))
                            .map(str::to_string);
                        read.run = style.child("w:rPr").map_or_default(read_run_style);
                        table.paragraphs.insert(id.to_string(), read);
                    }
                    Some("character") => {
                        let mut read = RunStyle::default();
                        if let Some(run) = style.child("w:rPr") {
                            read = read_run_style(run);
                        }
                        table.runs.insert(id.to_string(), read);
                    }
                    Some("table") if matches!(style.attribute("w:default"), Some("1" | "true")) => {
                        table.table_margins = cell_margins(
                            style
                                .child("w:tblPr")
                                .and_then(|properties| properties.child("w:tblCellMar")),
                        );
                    }
                    _ => {}
                }
            }
        }
        if let Some(bytes) = numbering {
            table.numbering = read_numbering(bytes)?;
        }
        Ok(table)
    }

    /// A paragraph style's chain, from the one it is based on to its own.
    fn chain(&self, style: Option<&str>) -> Vec<&ParagraphStyle> {
        let mut chain = Vec::new();
        let mut current = style;
        let mut seen = 0;
        while let Some(id) = current {
            let Some(read) = self.paragraphs.get(id) else {
                break;
            };
            chain.push(read);
            seen += 1;
            if seen > 16 {
                break;
            }
            current = read.based_on.as_deref();
        }
        chain.reverse();
        chain
    }

    /// A paragraph's chain of paragraph styles, from the one its first is based on to its own.
    fn chain_of(&self, properties: Option<&Node>) -> Vec<&ParagraphStyle> {
        let style_id = properties
            .and_then(|properties| properties.child("w:pStyle"))
            .and_then(|style| style.attribute("w:val"));
        self.chain(style_id)
    }

    /// The run style a character style states.
    fn run_style(&self, style: Option<&str>) -> Option<&RunStyle> {
        style.and_then(|style| self.runs.get(style))
    }

    /// A paragraph's resolved format.
    fn paragraph_format(
        &self,
        chain: &[&ParagraphStyle],
        properties: Option<&Node>,
        numbering: Option<&Level>,
    ) -> ParagraphFormat {
        let mut format = ParagraphFormat::default();
        let mut apply = |read: &ParagraphStyle| {
            if let Some(value) = read.indent_left {
                format.indent_left = value;
            }
            if let Some(value) = read.indent_right {
                format.indent_right = value;
            }
            if let Some(value) = read.first_line {
                format.first_line = value;
            }
            if let Some(value) = read.hanging {
                format.first_line = -value;
            }
            if read.space_before.is_some() {
                format.space_before = read.space_before;
            }
            if read.space_after.is_some() {
                format.space_after = read.space_after;
            }
            if read.line_spacing.is_some() {
                format.line_spacing = read.line_spacing;
            }
            if read.page_break_before.is_some() {
                format.page_break_before = read.page_break_before.unwrap_or(false);
            }
            if !read.tabs.is_empty() {
                format.tabs.clone_from(&read.tabs);
            }
        };
        apply(&self.default_paragraph);
        for read in chain {
            apply(read);
        }
        if let Some(properties) = properties {
            apply(&read_paragraph_style(properties));
        }
        // A numbered paragraph takes the level's own indent, which is what the marker hangs from.
        if let Some(level) = numbering {
            format.indent_left = level.indent_left;
            if format.first_line == 0.0 {
                format.first_line = -level.hanging;
            }
        }
        format
    }

    /// A run's resolved font: the paragraph's own, the character style it names, and its own
    /// properties, in the order they are combined.
    fn run_font(&self, base: &Font, run: Option<&Node>) -> Font {
        let mut font = base.clone();
        if let Some(properties) = run {
            let character = properties
                .child("w:rStyle")
                .and_then(|style| style.attribute("w:val"));
            if let Some(read) = self.run_style(character) {
                apply_run(&mut font, read);
            }
            apply_run(&mut font, &read_run_style(properties));
        }
        font
    }

    /// The font a paragraph's text is measured in before its runs' own properties: the document's
    /// defaults and the paragraph style chain's run properties, which is what a created document's
    /// headings take their size from.
    fn paragraph_font(&self, chain: &[&ParagraphStyle]) -> Font {
        let mut font = Font {
            scale: 100.0,
            ..Font::default()
        };
        apply_run(&mut font, &self.default_run);
        for read in chain {
            apply_run(&mut font, &read.run);
        }
        font
    }
}

/// The font of a paragraph's mark: the paragraph's own font, and the run properties its `w:pPr`
/// states, which is what an empty paragraph is measured with.
fn mark_font(base: &Font, properties: Option<&Node>) -> Font {
    let mut font = base.clone();
    if let Some(run) = properties.and_then(|properties| properties.child("w:rPr")) {
        apply_run(&mut font, &read_run_style(run));
    }
    font
}

/// Apply one run style's properties over a font.
fn apply_run(font: &mut Font, read: &RunStyle) {
    if let Some(name) = &read.font {
        font.name = Some(name.clone());
    }
    if let Some(size) = read.size {
        font.size = Some(size);
    }
    if let Some(bold) = read.bold {
        font.bold = bold;
    }
}

/// A paragraph style's properties, from its `w:pPr`.
fn read_paragraph_style(properties: &Node) -> ParagraphStyle {
    let mut read = ParagraphStyle::default();
    if let Some(indent) = properties.child("w:ind") {
        read.indent_left = twips(attribute_any(indent, &crate::names::EDGE_START));
        read.indent_right = twips(attribute_any(indent, &crate::names::EDGE_END));
        read.first_line = twips(indent.attribute("w:firstLine"));
        read.hanging = twips(indent.attribute("w:hanging"));
    }
    if let Some(spacing) = properties.child("w:spacing") {
        read.space_before = twips(spacing.attribute("w:before"));
        read.space_after = twips(spacing.attribute("w:after"));
        read.line_spacing = line_spacing(spacing);
    }
    read.page_break_before = properties
        .child("w:pageBreakBefore")
        .and_then(|page| on(page.attribute("w:val")));
    if let Some(tabs) = properties.child("w:tabs") {
        read.tabs = tabs
            .children_named("w:tab")
            .filter_map(|tab| {
                // A tab that states no position sits at the margin.
                let position = twips(tab.attribute("w:pos")).unwrap_or(0.0);
                tab_alignment(tab.attribute("w:val")).map(|alignment| TabStop {
                    position,
                    alignment,
                })
            })
            .collect();
    }
    read
}

/// The alignment a `w:tab` states: `start` and `left` are a left stop, `end` and `right` a right one,
/// `center` a centred one, and any other value — `decimal` among them — is a left stop. A `bar` or
/// `clear` stop is not one the layout uses, and is dropped.
fn tab_alignment(value: Option<&str>) -> Option<TabAlignment> {
    match value {
        Some("right" | "end") => Some(TabAlignment::Right),
        Some("center") => Some(TabAlignment::Center),
        Some("bar" | "clear") => None,
        _ => Some(TabAlignment::Left),
    }
}

/// A paragraph style element's own properties.
fn read_paragraph_style_node(style: &Node) -> ParagraphStyle {
    style.child("w:pPr").map_or_default(read_paragraph_style)
}

/// A run style's properties, from its `w:rPr`.
fn read_run_style(properties: &Node) -> RunStyle {
    RunStyle {
        font: properties
            .child("w:rFonts")
            .and_then(|fonts| {
                fonts
                    .attribute("w:ascii")
                    .or_else(|| fonts.attribute("w:hAnsi"))
            })
            .map(str::to_string),
        size: properties
            .child("w:sz")
            .and_then(|size| size.attribute("w:val"))
            .and_then(|value| value.trim().parse::<f64>().ok())
            .map(|half_points| half_points / 2.0),
        bold: properties
            .child("w:b")
            .map(|bold| on(bold.attribute("w:val")).unwrap_or(true)),
    }
}

/// A paragraph's line spacing, as `w:spacing` states it.
fn line_spacing(spacing: &Node) -> Option<LineSpacing> {
    let line = twips(spacing.attribute("w:line"))?;
    // A multiple is in 240ths of a line, which is a ratio rather than a length: only the exact and
    // at-least rules state twips.
    match spacing.attribute("w:lineRule") {
        Some("exact") => Some(LineSpacing::Exact(line)),
        Some("atLeast") => Some(LineSpacing::AtLeast(line)),
        _ => Some(LineSpacing::Multiple(line / 12.0)),
    }
}

/// The page geometry one section states, in points, with `None` for what it leaves out.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SectionGeometry {
    pub(crate) width: Option<f64>,
    pub(crate) height: Option<f64>,
    pub(crate) orientation: Option<bool>,
    pub(crate) top: Option<f64>,
    pub(crate) bottom: Option<f64>,
    pub(crate) left: Option<f64>,
    pub(crate) right: Option<f64>,
    pub(crate) header: Option<f64>,
    pub(crate) footer: Option<f64>,
    pub(crate) gutter: Option<f64>,
    pub(crate) columns: Option<usize>,
}

/// The page geometry a section states, read through [`Geometry`] so the writer's own tree, the
/// renderer's and an edit's part text all read the same attributes the same way.
pub(crate) fn section_geometry<N: Geometry>(section: Option<&N>) -> SectionGeometry {
    let mut geometry = SectionGeometry::default();
    let Some(section) = section else {
        return geometry;
    };
    if let Some(size) = section.child("w:pgSz") {
        // A stated non-positive page size stays stated: the edit path refuses a page that leaves no
        // area rather than silently replacing it with the default, and the page view reads it as
        // the section states it.
        let max = crate::vocabulary::vocabulary().render.page_pt_max;
        geometry.width = section_length(size.attribute("w:w"), -max);
        geometry.height = section_length(size.attribute("w:h"), -max);
        geometry.orientation = size.attribute("w:orient").map(|value| value == "landscape");
    }
    if let Some(stated) = section.child("w:cols") {
        geometry.columns = stated
            .attribute("w:num")
            .and_then(|value| value.trim().parse::<usize>().ok());
    }
    if let Some(margins) = section.child("w:pgMar") {
        geometry.top = section_length(margins.attribute("w:top"), 0.0);
        geometry.right = section_length(attribute_any(margins, &crate::names::EDGE_END), 0.0);
        geometry.bottom = section_length(margins.attribute("w:bottom"), 0.0);
        geometry.left = section_length(attribute_any(margins, &crate::names::EDGE_START), 0.0);
        geometry.header = section_length(margins.attribute("w:header"), 0.0);
        geometry.footer = section_length(margins.attribute("w:footer"), 0.0);
        geometry.gutter = section_length(margins.attribute("w:gutter"), 0.0);
    }
    geometry
}

/// The page a document's section states, in points, and how many columns it states.
///
/// A section that states no geometry of its own is laid out as `defaults`. Both halves read the same
/// attributes through [`Geometry`], so one reader serves the writer's own tree and the renderer's.
pub(crate) fn page_of<N: Geometry>(section: Option<&N>, defaults: Page) -> (Page, usize) {
    let geometry = section_geometry(section);
    let mut page = defaults;
    if let Some(width) = geometry.width {
        page.width = width;
    }
    if let Some(height) = geometry.height {
        page.height = height;
    }
    if let Some(top) = geometry.top {
        page.top = top;
    }
    if let Some(right) = geometry.right {
        page.right = right;
    }
    if let Some(bottom) = geometry.bottom {
        page.bottom = bottom;
    }
    if let Some(left) = geometry.left {
        page.left = left;
    }
    if let Some(header) = geometry.header {
        page.header = header;
    }
    if let Some(footer) = geometry.footer {
        page.footer = footer;
    }
    (page, geometry.columns.unwrap_or(1))
}

/// The body's blocks, and the page its section states.
fn read_body(
    bytes: &[u8],
    styles: &Styles,
    counters: &mut Counters,
) -> Result<(Vec<Block>, Page, Vec<SectionLayout>), Failure> {
    let root = tree(bytes)?;
    let body = root.child("w:body").ok_or_else(Failure::engine)?;
    let mut sections: Vec<SectionLayout> = Vec::new();
    for child in &body.children {
        if child.name == "w:p"
            && let Some(section) = child
                .child("w:pPr")
                .and_then(|properties| properties.child("w:sectPr"))
        {
            sections.push(section_layout(section));
        }
    }
    if let Some(section) = body.child("w:sectPr") {
        sections.push(section_layout(section));
    }
    if sections.is_empty() {
        sections.push(SectionLayout {
            page: Page::defaults(),
            columns: 1,
            start: StartType::NextPage,
        });
    }
    let page = sections[0].page;
    Ok((
        read_blocks_of(body, styles, counters, &mut Fields::default())?,
        page,
        sections,
    ))
}

/// One section's layout from its `<w:sectPr>`.
fn section_layout(section: &Node) -> SectionLayout {
    let (page, columns) = page_of(Some(section), Page::defaults());
    let start = StartType::from_ooxml(
        section
            .child("w:type")
            .and_then(|kind| kind.attribute("w:val")),
    );
    SectionLayout {
        page,
        columns,
        start,
    }
}

/// The blocks of one part, without a section of its own.
fn read_blocks(
    bytes: &[u8],
    styles: &Styles,
    counters: &mut Counters,
) -> Result<Vec<Block>, Failure> {
    let root = tree(bytes)?;
    read_blocks_of(&root, styles, counters, &mut Fields::default())
}

/// Every block an element holds, in order. The fields the reader is inside outlive one paragraph:
/// they belong to the part, and a table of contents' field opens in its first
/// paragraph and closes in its last. The footnotes part is read a note at a time, so a note's fields
/// are its own — one reader per note.
fn read_blocks_of(
    parent: &Node,
    styles: &Styles,
    counters: &mut Counters,
    fields: &mut Fields,
) -> Result<Vec<Block>, Failure> {
    let mut blocks = Vec::new();
    for child in &parent.children {
        match child.name.as_str() {
            "w:p" => {
                let breaks = child
                    .child("w:pPr")
                    .and_then(|properties| properties.child("w:sectPr"))
                    .is_some();
                blocks.push(Block::Paragraph(read_paragraph(
                    child, styles, counters, fields,
                )));
                if breaks {
                    blocks.push(Block::SectionBreak);
                }
            }
            "w:tbl" => blocks.push(Block::Table(read_table(child, styles, counters, fields)?)),
            "w:sdt" => {
                if let Some(content) = child.child("w:sdtContent") {
                    blocks.extend(read_blocks_of(content, styles, counters, fields)?);
                }
            }
            _ => {}
        }
    }
    Ok(blocks)
}

/// The footnotes a part states, in id order, without the two separator notes.
fn read_footnotes(
    bytes: &[u8],
    styles: &Styles,
    counters: &mut Counters,
) -> Result<Vec<Paragraph>, Failure> {
    let root = tree(bytes)?;
    let mut notes = Vec::new();
    for note in root.children_named("w:footnote") {
        if note.attribute("w:type").is_some() {
            continue;
        }
        // One `Fields` per note, one reader per note: a field opened in one of
        // its paragraphs closes in a later one.
        let mut fields = Fields::default();
        for paragraph in note.children_named("w:p") {
            notes.push(read_paragraph(paragraph, styles, counters, &mut fields));
        }
    }
    Ok(notes)
}

/// One paragraph, with the marker a numbered paragraph carries.
fn read_paragraph(
    node: &Node,
    styles: &Styles,
    counters: &mut Counters,
    fields: &mut Fields,
) -> Paragraph {
    let properties = node.child("w:pPr");
    let numbering = properties
        .and_then(|properties| properties.child("w:numPr"))
        .and_then(|numbering| numbering.child("w:numId"))
        .and_then(|number| number.attribute("w:val"))
        .and_then(|id| styles.numbering.get(id))
        .cloned();
    // One walk of the paragraph's style chain serves both its font and its format; its mark builds on
    // the font with the paragraph's own `w:rPr`.
    let chain = styles.chain_of(properties);
    let font = styles.paragraph_font(&chain);
    let mark = mark_font(&font, properties);
    let mut paragraph = Paragraph {
        format: styles.paragraph_format(&chain, properties, numbering.as_ref()),
        mark_font: mark.clone(),
        ..Paragraph::default()
    };
    // A numbered paragraph starts with its marker and the tab after it.
    if let Some(text) = numbering
        .as_ref()
        .and_then(|level| marker_text(level, counters))
    {
        paragraph.items.push(Item::Text(Run {
            text,
            font: mark.clone(),
        }));
        paragraph.items.push(Item::Tab(mark));
    }
    for child in &node.children {
        read_inline(child, styles, &font, &mut paragraph, fields);
    }
    paragraph
}

/// The marker a list level draws: the level's own text with `%1` replaced
/// by the formatted number, and the list's count moved on — once per item, whatever the level's text
/// states, because items are counted and not markers. A number in a format this port does not
/// write is replaced by nothing: the formatted
/// number is substituted, and a format it cannot format has none. The numbering a created document states carries
/// `%1` only on its decimal level, so a bullet's marker is the character it states.
fn marker_text(level: &Level, counters: &mut Counters) -> Option<String> {
    let number = counters
        .entry(level.definition.clone())
        .or_insert(level.start - 1.0);
    *number += 1.0;
    let text = level.text.as_deref()?;
    if !text.contains('%') {
        return Some(text.to_string());
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a list counts in whole numbers"
    )]
    let number = *number as u64;
    let written = match level.format.as_deref() {
        Some("decimal") | None => number.to_string(),
        _ => String::new(),
    };
    Some(text.replace("%1", &written))
}

/// The fields the reader is inside, as it walks a part. One per part:
/// a table of contents' field opens in its first paragraph and closes in its last.
#[derive(Default)]
struct Fields {
    /// The fields the reader is inside, outermost first.
    open: Vec<Open>,
}

/// One field the reader is inside.
#[derive(Default)]
struct Open {
    /// The field's instruction, joined from however many `w:instrText` elements spell it.
    instruction: String,
    /// Whether the reader is past the field's `separate`, where its cached result stands.
    in_result: bool,
    /// Whether the pass works this field's number out for itself. Such a field's number is read and
    /// not the cache beside it, which is stale the moment the document is laid out again.
    replaced: bool,
}

impl Fields {
    /// Whether the text inside the fields as they stand is read. A part is shown only inside a
    /// field's result, and never beside a number worked out for itself — which is what
    /// makes a table of contents' entries readable, since the pass does not replace that field.
    fn shown(&self) -> bool {
        self.open
            .iter()
            .all(|field| field.in_result && !field.replaced)
    }
}

/// Read one child of a paragraph: its runs, its hyperlinks, its bookmarks and its fields.
fn read_inline(
    node: &Node,
    styles: &Styles,
    font: &Font,
    paragraph: &mut Paragraph,
    fields: &mut Fields,
) {
    match node.name.as_str() {
        "w:r" => read_run(node, styles, font, paragraph, fields),
        "w:hyperlink" => {
            for child in &node.children {
                read_inline(child, styles, font, paragraph, fields);
            }
        }
        "w:bookmarkStart" => {
            if let Some(name) = node.attribute("w:name")
                && name.starts_with("_Toc")
            {
                paragraph.bookmark = Some(name.to_string());
            }
        }
        _ => {}
    }
}

/// Read one run's items.
fn read_run(
    node: &Node,
    styles: &Styles,
    paragraph_font: &Font,
    paragraph: &mut Paragraph,
    fields: &mut Fields,
) {
    let font = styles.run_font(paragraph_font, node.child("w:rPr"));
    for child in &node.children {
        // A field's own characters come first: `begin` opens one, `separate` opens its result and
        // `end` closes it. A field's number is placed at `separate`,
        // and only while every field around it is shown — a field's cached result is read
        // for a field it does not replace, and a field nested inside one it does is hidden.
        if child.name == "w:fldChar" {
            match child.attribute("w:fldCharType") {
                Some("begin") => fields.open.push(Open::default()),
                Some("separate") => {
                    let worked = fields.open.last_mut().and_then(|field| {
                        field.in_result = true;
                        worked_out(&field.instruction)
                    });
                    if let Some(worked) = worked
                        && fields.shown()
                    {
                        if let Some(field) = fields.open.last_mut() {
                            field.replaced = true;
                        }
                        paragraph.items.push(Item::Field(worked, font.clone()));
                    }
                }
                Some("end") => {
                    fields.open.pop();
                }
                _ => {}
            }
            continue;
        }
        // An instruction is spelled before its field's `separate`, across as many elements as the
        // writer split it into.
        if child.name == "w:instrText" {
            if let Some(field) = fields.open.last_mut()
                && !field.in_result
            {
                field.instruction.push_str(&child.text);
            }
            continue;
        }
        if !fields.shown() {
            continue;
        }
        match child.name.as_str() {
            "w:t" => paragraph.items.push(Item::Text(Run {
                text: child.text.clone(),
                font: font.clone(),
            })),
            "w:tab" => paragraph.items.push(Item::Tab(font.clone())),
            "w:br" => {
                if child.attribute("w:type") == Some("page") {
                    paragraph.items.push(Item::PageBreak);
                } else {
                    paragraph.items.push(Item::Text(Run {
                        text: "\n".to_string(),
                        font: font.clone(),
                    }));
                }
            }
            "w:footnoteReference" => {
                if let Some(id) = child
                    .attribute("w:id")
                    .and_then(|id| id.parse::<usize>().ok())
                {
                    paragraph.footnote = Some(id.saturating_sub(1));
                    paragraph.items.push(Item::Text(Run {
                        text: id.to_string(),
                        font: Font {
                            size: Some(font.size() * 0.65),
                            ..font.clone()
                        },
                    }));
                }
            }
            "w:drawing" => {
                if let Some(size) = drawing_size(child) {
                    paragraph.items.push(Item::Drawing {
                        width: size.0,
                        height: size.1,
                    });
                }
            }
            _ => {}
        }
    }
}

/// The field the pass works a number out for, from the instruction its `w:instrText` elements spell.
/// Only the three names a created document writes are read — `PAGEREF`, `NUMPAGES` and `PAGE` — not
/// the seven the package reads; `SECTIONPAGES`, `SECTION`, `DATE` and `TIME` answer `None` here as they
/// would for a field this arm never writes. A field the pass does not fill — a table of contents is one
/// — answers `None`, so its cached result is read as ordinary text, which is how the entries it holds
/// are measured.
fn worked_out(instruction: &str) -> Option<Field> {
    let (field, rest) = crate::writing::docx::field_name(
        instruction,
        &[
            ("PAGEREF", Worked::Reference),
            ("NUMPAGES", Worked::Count),
            ("PAGE", Worked::Number),
        ],
    )?;
    Some(match field {
        Worked::Reference => Field::PageReference(
            rest.split_whitespace()
                .next()
                .unwrap_or_default()
                .to_string(),
        ),
        Worked::Count => Field::PageCount,
        Worked::Number => Field::PageNumber,
    })
}

/// The three fields a created document states, each with what the pass works out for it. A name added
/// to the list above without a variant here is a compile error rather than a silent page number.
#[derive(Clone, Copy)]
enum Worked {
    /// A page reference, whose bookmark the instruction names after the field's own name.
    Reference,
    /// The document's page count.
    Count,
    /// The page the field stands on, which a created document leaves to the application.
    Number,
}

/// An inline picture's own size, in points.
fn drawing_size(drawing: &Node) -> Option<(f64, f64)> {
    let inline = drawing
        .child("wp:inline")
        .or_else(|| drawing.child("wp:anchor"))?;
    let extent = inline.child("wp:extent")?;
    let emu = |name: &str| {
        extent
            .attribute(name)
            .and_then(|value| value.trim().parse::<f64>().ok())
            .map(|emu| emu / 12_700.0)
    };
    Some((emu("cx")?, emu("cy")?))
}

/// One table, with its rows' cells and its own margins and borders.
fn read_table(
    node: &Node,
    styles: &Styles,
    counters: &mut Counters,
    fields: &mut Fields,
) -> Result<Table, Failure> {
    let properties = node.child("w:tblPr");
    let width = properties
        .and_then(|properties| properties.child("w:tblW"))
        .and_then(|width| {
            let value = width
                .attribute("w:w")
                .and_then(|value| value.trim().parse::<f64>().ok())?;
            match width.attribute("w:type").unwrap_or("dxa") {
                "pct" if value > 0.0 => Some(value / constant("FIFTIETHS_OF_A_PERCENT")),
                _ => None,
            }
        });
    let borders = properties.and_then(|properties| properties.child("w:tblBorders"));
    // A border style whose room this port does not know makes the parts unreadable for the pass: the
    // document is written again without numbers, rather than silently measuring no border room. A
    // created table states single borders only, so nothing here can reach it.
    let border = |sides: &[&str]| -> Result<f64, Failure> {
        sides
            .iter()
            .find_map(|side| borders.and_then(|borders| borders.child(side)))
            .map_or(Ok(0.0), |border| {
                border_room(border).ok_or_else(Failure::engine)
            })
    };
    let own = cell_margins(properties.and_then(|properties| properties.child("w:tblCellMar")));
    // The table's own margins are over the default table style's, side by side.
    let margin = |own: Option<f64>, style: Option<f64>| own.or(style).unwrap_or(0.0);
    let mut rows = Vec::new();
    for row in node.children_named("w:tr") {
        let mut cells = Vec::new();
        for cell in row.children_named("w:tc") {
            cells.push(Cell {
                blocks: read_blocks_of(cell, styles, counters, fields)?,
            });
        }
        let cant_split = row
            .child("w:trPr")
            .and_then(|properties| properties.child("w:cantSplit"))
            .is_some_and(|toggle| {
                toggle
                    .attribute("w:val")
                    .is_none_or(|value| !super::super::OFF_VALUES.contains(&value))
            });
        rows.push(Row { cells, cant_split });
    }
    Ok(Table {
        rows,
        margin_left: margin(own.left, styles.table_margins.left),
        margin_right: margin(own.right, styles.table_margins.right),
        margin_top: margin(own.top, styles.table_margins.top),
        margin_bottom: margin(own.bottom, styles.table_margins.bottom),
        width,
        border_left: border(&crate::names::EDGE_START)?,
        border_right: border(&crate::names::EDGE_END)?,
        border_top: border(&["w:top"])?,
        border_inside: border(&["w:insideH"])?,
        border_bottom: border(&["w:bottom"])?,
    })
}

/// A `w:tblCellMar` element's sides, each `None` where the element states none. A strict part
/// spells the leading and trailing edges `w:start`/`w:end` where a transitional one says
/// `w:left`/`w:right`, so both spellings are tried.
fn cell_margins(node: Option<&Node>) -> CellMargins {
    let side = |names: &[&str]| {
        node.and_then(|margins| names.iter().find_map(|name| margins.child(name)))
            .and_then(|side| twips(side.attribute("w:w")))
    };
    CellMargins {
        left: side(&crate::names::EDGE_START),
        right: side(&crate::names::EDGE_END),
        top: side(&["w:top"]),
        bottom: side(&["w:bottom"]),
    }
}

/// A layout constant the data states.
fn constant(name: &str) -> f64 {
    super::constants::value(name).expect("the layout data states this constant")
}

/// The room a table border takes from what is beside it, in points: a line its own width, and `None`
/// for a style whose room this port does not know. A created table states one style, a single line.
fn border_room(border: &Node) -> Option<f64> {
    let style = border.attribute("w:val").unwrap_or("none");
    let width = border
        .attribute("w:sz")
        .and_then(|size| size.trim().parse::<f64>().ok())
        .unwrap_or(0.0)
        / constant("EIGHTHS_PER_POINT");
    if matches!(style, "nil" | "none") || width == 0.0 {
        return Some(0.0);
    }
    match style {
        "single" | "thick" | "dotted" | "dashed" | "dotDash" | "dotDotDash" | "dashSmallGap"
        | "outset" | "inset" => Some(width),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The declarations every test part states, so each part is namespace-well-formed and a name is
    /// read by the namespace it is in rather than by the prefix the fixture happens to spell.
    const NS: &str = concat!(
        r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
        r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
        r#"xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math""#,
    );

    /// The three parts a test document is read from, as the writer's own package holds them, each
    /// root given [`NS`] when it states no declaration of its own.
    fn parts(document: &str, numbering: &str, settings: &str) -> Vec<(String, Vec<u8>)> {
        [
            ("word/document.xml", document),
            ("word/numbering.xml", numbering),
            ("word/settings.xml", settings),
        ]
        .into_iter()
        .map(|(name, xml)| (name.to_string(), declared(xml)))
        .collect()
    }

    /// `xml` with [`NS`] inserted into its root tag when the tag states no `xmlns`.
    fn declared(xml: &str) -> Vec<u8> {
        match xml.find('>') {
            Some(at) if !xml[..at].contains("xmlns") => {
                format!("{} {NS}{}", &xml[..at], &xml[at..]).into_bytes()
            }
            _ => xml.as_bytes().to_vec(),
        }
    }

    /// The numbering part of one level in `format`, whose text is `text`.
    fn numbering_with(format: &str, text: &str) -> String {
        format!(
            r#"<w:numbering><w:abstractNum w:abstractNumId="2">
                <w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="{format}"/>
                <w:lvlText w:val="{text}"/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl>
            </w:abstractNum><w:num w:numId="2"><w:abstractNumId w:val="2"/></w:num></w:numbering>"#
        )
    }

    /// A body of `count` paragraphs in the list.
    fn listed(count: usize) -> String {
        let paragraphs = (0..count)
            .map(|_| r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr></w:p>"#)
            .collect::<String>();
        format!("<w:document><w:body>{paragraphs}</w:body></w:document>")
    }

    fn settings(mode: u32) -> String {
        format!(
            r#"<w:settings><w:compat><w:compatSetting w:name="compatibilityMode" w:val="{mode}"/></w:compat></w:settings>"#
        )
    }

    /// The marker text of each paragraph in the body, as the reader gives it.
    fn markers(content: &Content) -> Vec<String> {
        content
            .blocks
            .iter()
            .map(|block| match block {
                Block::Paragraph(paragraph) => match paragraph.items.first() {
                    Some(Item::Text(run)) => run.text.clone(),
                    _ => panic!("a numbered paragraph starts with its marker"),
                },
                Block::Table(_) | Block::SectionBreak => panic!("the body is a list"),
            })
            .collect()
    }

    #[test]
    fn a_numbered_paragraph_s_marker_is_the_number_the_list_has_counted_to() {
        // The count is substituted for `%1`, so the marker is `1.`, `2.`, `3.` — not the
        // level's own `%1.`, which would measure the percent sign as part of every marker.
        let content = Content::read(&parts(
            &listed(3),
            &numbering_with("decimal", "%1."),
            &settings(15),
        ))
        .expect("the parts are readable");
        assert_eq!(markers(&content), vec!["1.", "2.", "3."]);
    }

    #[test]
    fn a_bullet_s_marker_is_its_character_and_a_number_in_a_format_the_port_does_not_write_is_nothing()
     {
        // A created document's bullet levels state their character and no `%1`, so the marker is that
        // character as it stands.
        let bullet = Content::read(&parts(
            &listed(1),
            &numbering_with("bullet", "\u{25cf}"),
            &settings(15),
        ))
        .expect("the parts are readable");
        assert_eq!(markers(&bullet), vec!["\u{25cf}"]);

        // The *formatted* number is substituted for `%1`, and a bullet's number formats to
        // nothing, so a level text of `%1.` measures as `.`. No created level states one, which is why
        // this shape is a port of the rule rather than of a document.
        let punctuated = Content::read(&parts(
            &listed(1),
            &numbering_with("bullet", "%1."),
            &settings(15),
        ))
        .expect("the parts are readable");
        assert_eq!(markers(&punctuated), vec!["."]);

        // The same rule for a format the port does not write: `lowerRoman`'s number is nothing too.
        let roman = Content::read(&parts(
            &listed(1),
            &numbering_with("lowerRoman", "%1."),
            &settings(15),
        ))
        .expect("the parts are readable");
        assert_eq!(markers(&roman), vec!["."]);
    }

    #[test]
    fn a_table_of_contents_entries_are_read_and_the_page_reference_s_beside_them_is_not() {
        // The text of a field it does not work out for itself is read — a table of
        // contents — so its entries are measured, the first among them. A page reference inside one
        // is a field the pass fills, so the cache beside it is stale and is not read.
        let body = r#"<w:document><w:body><w:p>
            <w:r><w:fldChar w:fldCharType="begin"/></w:r>
            <w:r><w:instrText> TOC \h \o "1-3" </w:instrText></w:r>
            <w:r><w:fldChar w:fldCharType="separate"/></w:r>
            <w:hyperlink>
                <w:r><w:t>First entry</w:t></w:r>
                <w:r><w:tab/></w:r>
                <w:r><w:fldChar w:fldCharType="begin"/></w:r>
                <w:r><w:instrText> PAGEREF _Toc1 \h </w:instrText></w:r>
                <w:r><w:fldChar w:fldCharType="separate"/></w:r>
                <w:r><w:t>7</w:t></w:r>
                <w:r><w:fldChar w:fldCharType="end"/></w:r>
            </w:hyperlink>
            <w:r><w:fldChar w:fldCharType="end"/></w:r>
        </w:p></w:body></w:document>"#;
        let content = Content::read(&parts(
            body,
            &numbering_with("decimal", "%1."),
            &settings(15),
        ))
        .expect("the parts are readable");
        let Block::Paragraph(paragraph) = &content.blocks[0] else {
            panic!("the body holds one paragraph");
        };
        let texts: Vec<&str> = paragraph
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text(run) => Some(run.text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            texts,
            vec!["First entry"],
            "the entry is read, its cache is not"
        );
        assert!(matches!(paragraph.items[1], Item::Tab(_)));
        assert!(matches!(
            &paragraph.items[2],
            Item::Field(Field::PageReference(name), _) if name == "_Toc1"
        ));
    }

    #[test]
    fn a_list_counts_one_item_at_a_time_whatever_its_level_s_text_states() {
        // Items are counted, not markers: a level whose text states no `%1` still moves the
        // list on, so the next item that states one counts from where the list stands.
        let mut counters = Counters::new();
        let level = |text: &str| Level {
            definition: "2".to_string(),
            text: Some(text.to_string()),
            format: Some("decimal".to_string()),
            start: 1.0,
            ..Level::default()
        };
        assert_eq!(
            marker_text(&level("\u{25cf}"), &mut counters),
            Some("\u{25cf}".to_string())
        );
        assert_eq!(
            marker_text(&level("%1."), &mut counters),
            Some("2.".to_string())
        );
    }

    #[test]
    fn a_field_nested_in_one_the_pass_replaces_is_not_measured() {
        // A replaced field is gated on `isShown`: a field inside one whose result the pass
        // works out itself is not shown, so its own number never reaches the measurement. No created
        // document nests one, which is why this is a port of the rule rather than of a document.
        let body = r#"<w:document><w:body><w:p>
            <w:r><w:fldChar w:fldCharType="begin"/></w:r>
            <w:r><w:instrText> NUMPAGES </w:instrText></w:r>
            <w:r><w:fldChar w:fldCharType="separate"/></w:r>
            <w:r><w:t>1</w:t></w:r>
            <w:r><w:fldChar w:fldCharType="begin"/></w:r>
            <w:r><w:instrText> PAGE </w:instrText></w:r>
            <w:r><w:fldChar w:fldCharType="separate"/></w:r>
            <w:r><w:t>9</w:t></w:r>
            <w:r><w:fldChar w:fldCharType="end"/></w:r>
            <w:r><w:fldChar w:fldCharType="end"/></w:r>
        </w:p></w:body></w:document>"#;
        let content = Content::read(&parts(
            body,
            &numbering_with("decimal", "%1."),
            &settings(15),
        ))
        .expect("the parts are readable");
        let Block::Paragraph(paragraph) = &content.blocks[0] else {
            panic!("the body holds one paragraph");
        };
        // The page count is placed at its own separator; the page number inside it is not.
        assert_eq!(paragraph.items.len(), 1, "{:?}", paragraph.items.len());
        assert!(matches!(
            paragraph.items[0],
            Item::Field(Field::PageCount, _)
        ));
    }

    #[test]
    fn a_field_name_is_anchored_the_way_the_pinned_library_anchors_it() {
        // The name is read with `^\s*(PAGEREF|NUMPAGES|PAGE)\b` under the `i` flag, so one that runs
        // on — `PAGES`, `PAGEREFX` — names no field and its cached result is read as ordinary text,
        // while one written in another case names the same field.
        assert!(matches!(
            worked_out(" PAGEREF _Toc1 \\h "),
            Some(Field::PageReference(_))
        ));
        assert!(matches!(worked_out("NUMPAGES"), Some(Field::PageCount)));
        assert!(matches!(worked_out("PAGE"), Some(Field::PageNumber)));
        assert!(worked_out("PAGES").is_none());
        assert!(worked_out("PAGEREFX _Toc1").is_none());
        assert!(matches!(
            worked_out("pageref _Toc1 \\h"),
            Some(Field::PageReference(_))
        ));
        assert!(matches!(worked_out("NuMpAgEs"), Some(Field::PageCount)));
        // The leading whitespace skipped is JavaScript's own set, which is not Rust's:
        // U+0085 is not whitespace there, so the name does not begin at it.
        assert!(worked_out("\u{85}PAGE").is_none());
        assert!(matches!(
            worked_out("\u{feff}PAGE"),
            Some(Field::PageNumber)
        ));
    }

    #[test]
    fn the_compatibility_mode_is_the_one_the_settings_part_states() {
        let mode = |settings: &str| {
            Content::read(&parts(
                &listed(1),
                &numbering_with("decimal", "%1."),
                settings,
            ))
            .expect("the parts are readable")
            .compatibility_mode
        };
        assert_eq!(mode(&settings(15)), 15);
        assert_eq!(mode(&settings(12)), 12);
        // A document that states no mode is laid out in Word 2007's.
        assert_eq!(mode("<w:settings/>"), word_2007_mode());

        let ideographs = |settings: &str| {
            Content::read(&parts(
                &listed(1),
                &numbering_with("decimal", "%1."),
                settings,
            ))
            .expect("the parts are readable")
            .ideographs()
        };
        assert!(ideographs(&settings(15)));
        assert!(ideographs(&settings(14)));
        assert!(!ideographs(&settings(12)));
        assert!(!ideographs(&settings(11)));
    }
}
