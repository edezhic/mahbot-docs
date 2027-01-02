//! The engine's vocabulary: every bound it enforces, every mark it prints, the enumerations it
//! shares between reading and producing, and the font its producing half draws with.
//!
//! The data lives in one file, `vocabulary.json`, embedded at build time. It is the one home of a
//! bound or a mark: a limit is read through [`Vocabulary`], a mark through [`Marks::get`], the
//! crate's tests hold every enforced bound to the identifier that reads it and catch a restated
//! printed mark (see `tests/vocabulary.rs` and `VOCABULARY.md`). Its
//! sections are `rules`, `reading`, `limits`, `engine`, `reading_order`, `render`, `page`, `create`,
//! `namespaces`, `enforced`, `marks` and `derived_marks`. The font is `assets/NotoSans-Regular.ttf`,
//! embedded as [`FONT`].

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::OnceLock;

use crate::support::plural;

pub use crate::symbols::Symbols;

/// The one statement of the engine's vocabulary, embedded at build time.
const VOCABULARY_JSON: &str = include_str!("../vocabulary.json");

/// The font the producing side draws with, embedded at build time.
pub const FONT: &[u8] = include_bytes!("../assets/NotoSans-Regular.ttf");

/// The vocabulary key of the reason a reading gives for a file it could not open or parse.
pub(crate) const REASON_COULD_NOT_BE_READ: &str = "reason_could_not_be_read";

/// The vocabulary key of the reason a reading gives for a file neither of its PDF passes could
/// open.
pub(crate) const REASON_COULD_NOT_BE_PARSED: &str = "reason_could_not_be_parsed";

/// The vocabulary key of the reason a reading gives for an encrypted package.
pub(crate) const REASON_PASSWORD_PROTECTED: &str = "reason_password_protected";

/// The vocabulary key of the reason a reading gives for a document whose pages the structure
/// reader resolved none of, and whose reading holds nothing else.
pub(crate) const REASON_PAGES_COULD_NOT_BE_READ: &str = "reason_pages_could_not_be_read";

/// The engine's vocabulary, parsed once.
///
/// # Panics
///
/// The embedded file is part of this crate, so a file that does not parse is a defect here, never
/// caller input; the crate's tests parse it before any caller can.
pub fn vocabulary() -> &'static Vocabulary {
    static VOCABULARY: OnceLock<Vocabulary> = OnceLock::new();
    VOCABULARY.get_or_init(|| {
        let mut vocabulary: Vocabulary = serde_json::from_str(VOCABULARY_JSON)
            .expect("the embedded vocabulary must be a valid statement of the engine's rules");
        for (key, text, section) in marks_from_rules(&vocabulary.rules) {
            let producers = vocabulary
                .derived_marks
                .get(section)
                .unwrap_or_else(|| {
                    panic!("the vocabulary does not say who prints the `{section}` marks")
                })
                .clone();
            vocabulary.marks.insert(&key, text, producers);
        }
        vocabulary
    })
}

/// The symbol table the legacy faces' code maps are read through.
#[must_use]
pub fn symbols() -> &'static Symbols {
    crate::symbols::symbols()
}

/// The marks the `rules` section states, under this vocabulary's key and the section it derives
/// from.
///
/// The rules file is their one home: a value is located there by its own pattern, part or key, so
/// a reordering does not move a mark and a changed value is read, never a stale copy. The section
/// name is the vocabulary's own key into `derived_marks`, which says who prints it.
fn marks_from_rules(rules: &Value) -> Vec<(String, String, &'static str)> {
    let docx = rules["docx_marks"]
        .as_array()
        .expect("the rules state the marks a Word reading prints");
    let example = |pattern: &str| {
        docx.iter()
            .find(|mark| mark["pattern"] == pattern)
            .and_then(|mark| mark["example"].as_str())
            .unwrap_or_else(|| panic!("the rules no longer state the mark `{pattern}`"))
            .to_string()
    };
    let peripheral = rules["docx_peripheral_parts"]
        .as_array()
        .expect("the rules state the peripheral parts a Word edit leaves alone");
    let form = &rules["pdf_form_words"];
    let word = |key: &str| {
        form[key]
            .as_str()
            .unwrap_or_else(|| panic!("the rules no longer state the form word `{key}`"))
            .to_string()
    };
    let table = [
        ("docx_text_box", example(r"\[text box\]")),
        ("docx_hidden_open", example(r"\[hidden\]")),
        ("docx_hidden_close", example(r"\[/hidden\]")),
        ("docx_link_internal", example(r"\(link: .*\)")),
        (
            "chart_no_values",
            example(r"\(no values in the chart part\)"),
        ),
        (
            "chart_values_attached",
            example(r"\(values only in the attached table\)"),
        ),
        (
            "chart_unreadable",
            example(r"\(the chart part could not be read\)"),
        ),
        ("pdf_field_no_value", word("no_value")),
        ("pdf_field_unnamed", word("unnamed")),
    ];
    let mut marks: Vec<(String, String, &'static str)> = table
        .into_iter()
        .map(|(key, value)| {
            let section = if key.starts_with("pdf_field_") {
                "pdf_form_words"
            } else {
                "docx_marks"
            };
            (key.to_string(), value, section)
        })
        .collect();
    // A note kind is the word the rules state for a peripheral part that has a part of its own.
    for part in peripheral.iter().filter(|part| part.get("part").is_some()) {
        let kind = part["kind"]
            .as_str()
            .expect("a peripheral part's kind is a word");
        marks.push((
            format!("docx_note_kind_{kind}"),
            kind.to_string(),
            "docx_peripheral_parts",
        ));
    }
    for (key, phrase) in rules["xlsx_phrases"]
        .as_object()
        .expect("the rules state the phrases a workbook refusal fills")
    {
        marks.push((
            format!("xlsx_phrase_{key}"),
            phrase
                .as_str()
                .expect("a workbook refusal phrase is a string")
                .to_string(),
            "xlsx_phrases",
        ));
    }
    marks
}

/// The vocabulary exactly as embedded, for a check that compares it with another statement of the
/// same data rather than with this crate's typed view of it.
///
/// # Panics
///
/// The embedded file is part of this crate; see [`vocabulary`].
pub fn json() -> &'static serde_json::Value {
    static JSON: OnceLock<serde_json::Value> = OnceLock::new();
    JSON.get_or_init(|| {
        serde_json::from_str(VOCABULARY_JSON)
            .expect("the embedded vocabulary must be a valid statement of the engine's rules")
    })
}

/// One document family the engine produces, and the word every request and result uses for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Family {
    Docx,
    Xlsx,
    Pptx,
    Pdf,
}

impl Family {
    /// Every family, in a fixed order.
    pub const ALL: [Self; 4] = [Self::Docx, Self::Xlsx, Self::Pptx, Self::Pdf];

    /// The family's own word.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Docx => "docx",
            Self::Xlsx => "xlsx",
            Self::Pptx => "pptx",
            Self::Pdf => "pdf",
        }
    }

    /// The extensions a package of this family may carry — the plain one and, for the three
    /// Office families, the macro-enabled spelling a copy of such an input keeps.
    #[must_use]
    pub const fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Docx => &["docx", "docm"],
            Self::Xlsx => &["xlsx", "xlsm"],
            Self::Pptx => &["pptx", "pptm"],
            Self::Pdf => &["pdf"],
        }
    }
}

/// The parsed vocabulary.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Vocabulary {
    /// The shared writer/reader rules: the one home of the input rules and of the marks both sides
    /// print.
    pub rules: Value,
    /// The bounds of the reading surface.
    pub reading: ReadingLimits,
    /// The reader and producer caps.
    pub limits: Limits,
    /// The bounds the engine states for itself.
    pub engine: EngineBounds,
    /// The thresholds the page-order reconstruction decides by.
    pub reading_order: ReadingOrder,
    /// The page renderer's bounds.
    pub render: RenderBounds,
    /// The rendering half's own page: the canvas it draws a document that states none on, and the
    /// paper sizes a page setup names. A created PDF states its own page in `create`.
    pub page: PageCanvas,
    /// The layout a created PDF lays its content out with, and the fragments its Word-only refusal
    /// is composed from.
    pub create: CreateLayout,
    /// The namespaces the engine recognises, each with its conventional prefix and every URI that
    /// means it: the one home of the rule a package's names decide.
    pub namespaces: Namespaces,
    /// The fixed words, labels, templates and note fragments a reading or an operation prints.
    pub marks: Marks,
    /// Who prints the marks the `rules` section states, by the section they derive from.
    pub derived_marks: BTreeMap<String, Vec<Producer>>,
    /// Which side enforces each bound and each `reading_order` threshold, by entry name.
    pub enforced: Enforcement,
}

/// Which side of the engine a bound belongs to or a mark is printed by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Producer {
    /// The reading: detection, conversion, page rendering.
    Reading,
    /// The producing operations.
    Writing,
    /// The page renderer: a document drawn as its pages.
    Rendering,
    /// The caller, above the engine.
    Caller,
}

impl Producer {
    /// Every side, in a fixed order.
    pub const ALL: [Self; 4] = [Self::Reading, Self::Writing, Self::Rendering, Self::Caller];
}

/// Which side enforces each bound and each `reading_order` threshold, by entry name. An entry
/// enforced in more than one place names each of them; `rules` stands for the whole `rules`
/// section, whose entries are request vocabulary.
#[derive(Debug, Deserialize)]
#[serde(transparent)]
pub struct Enforcement(BTreeMap<String, Vec<Producer>>);

impl Enforcement {
    /// Whether `producer` enforces the bound `entry`.
    ///
    /// # Panics
    ///
    /// An entry the vocabulary does not classify is a defect in the vocabulary, not a document
    /// condition.
    #[must_use]
    pub fn enforces(&self, entry: &str, producer: Producer) -> bool {
        self.0.get(entry).map_or_else(
            || panic!("the vocabulary does not say who enforces `{entry}`"),
            |producers| producers.contains(&producer),
        )
    }

    /// Every classified entry, with the sides that enforce it.
    pub fn entries(&self) -> impl Iterator<Item = (&str, &[Producer])> {
        self.0
            .iter()
            .map(|(entry, producers)| (entry.as_str(), producers.as_slice()))
    }
}

/// The bounds the reading surface states — those `read`/`render_page` enforce and those the caller
/// applies above it: the input size, the pictures-per-reading limit, the two text-spill
/// thresholds, the page-text floor, and the raster envelope.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadingLimits {
    /// The most bytes a caller peeks to decide a format whose magic is at the start.
    pub head_sniff_bytes: usize,
    /// The largest input a caller hands the engine.
    pub file_max_bytes: u64,
    /// The most pictures one reading's caller delivers.
    pub max_pictures: usize,
    /// The most bytes a caller's composed answer may hold before it spills the text to a file.
    pub text_spill_bytes: usize,
    /// The most characters a caller inlines as an annotation before it spills the text to a file.
    pub text_spill_chars: usize,
    /// The shortest page text that needs no image of the page.
    pub min_page_text_chars: usize,
    /// The slack, in points, on a page's crop box when deciding whether a character is visible.
    pub crop_edge_slack: f64,
    /// The target pixel size of a rasterized page's long side.
    pub raster_long_side_px: u32,
    /// The largest long side a caller lets a request ask for; the reading itself honours whatever
    /// size it is given.
    pub raster_long_side_max_px: u32,
    /// The most a small page is blown up past its own size.
    pub raster_max_scale: f32,
    /// The JPEG quality of a rasterized page.
    pub raster_jpeg_quality: u8,
    /// The most memory one embedded image may claim before it is decoded.
    pub raster_decode_max_alloc_bytes: u64,
    /// The largest width or height one embedded image may claim before it is decoded.
    pub raster_decode_max_dimension_px: u32,
    /// The first bytes of a picture a media walk reads to decide its format by its bytes.
    pub picture_sniff_bytes: usize,
    /// The most leading bytes an SVG's XML prologue is scanned through.
    pub picture_svg_prologue_max_bytes: usize,
    /// The most image file directories a TIFF's page chain is followed through.
    pub picture_tiff_pages_max: usize,
    /// The most embedded pictures one reading decodes to apply a stated crop, rotation or flip.
    pub crop_decode_max: usize,
    /// The deepest form-XObject nesting one PDF content walk follows.
    pub form_depth_max: usize,
    /// The most form-XObject visits one PDF page's content walk makes.
    pub form_visits_max: usize,
}

/// The reader and producer caps that are not input rules.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    /// The most bytes decompressed from a single ZIP entry.
    pub zip_entry_max_bytes: u64,
    /// The deepest XML element walk a reading's structure scan descends.
    pub xml_element_depth_max: usize,
    /// The most columns a Word table's geometry is read for.
    pub docx_table_columns_max: usize,
    /// The longest style-inheritance chain a Word run resolves.
    pub docx_style_chain_max: usize,
    /// The longest link target a Word reading prints.
    pub link_target_chars_max: usize,
    /// The most range-to-cell tests one sheet's marks may cost.
    pub xlsx_range_probes_max: usize,
    /// The most conditional-format rules one sheet may state.
    pub xlsx_conditional_formats_max: usize,
    /// The most data validations one sheet may state.
    pub xlsx_validations_max: usize,
    /// The longest hyperlink target a workbook may state.
    pub xlsx_hyperlink_target_chars_max: usize,
    /// The most rows or columns one edit may hide, and the most a reading states at once.
    pub xlsx_hidden_lines_max: usize,
    /// The most chart parts one package's reading describes.
    pub chart_parts_max: usize,
    /// The most series one chart's reading prints.
    pub chart_series_max: usize,
    /// The most points one chart series prints.
    pub chart_points_max: usize,
    /// The most texts one chart part's reading prints.
    pub chart_texts_max: usize,
    /// The most fields a pivot table's layout states.
    pub pivot_fields_max: usize,
    /// The most pivot tables one package's reading describes.
    pub pivot_tables_max: usize,
    /// The most records a pivot table's source range holds.
    pub pivot_records_max: usize,
    /// The most cells a pivot table's source range may cover.
    pub pivot_source_cells_max: usize,
    /// The most items one pivot filter may select.
    pub pivot_selection_items_max: usize,
    /// The most characters one selected pivot item's label prints.
    pub pivot_selection_item_chars_max: usize,
    /// The most cells one pivot table's displayed grid may cover.
    pub pivot_display_cells_max: usize,
    /// The longest number-format code a format may state.
    pub number_format_code_max: usize,
    /// The most placeholders one number format may hold.
    pub number_format_placeholders_max: usize,
    /// The most `;`-separated sections one number format may hold.
    pub number_format_sections_max: usize,
    /// The most sub-second digits a date serial prints.
    pub number_format_sub_second_digits_max: usize,
    /// The most annotations or comments one PDF reading prints.
    pub pdf_marks_max: usize,
    /// The most form fields one PDF reading prints.
    pub pdf_fields_max: usize,
    /// The most options one form field's list prints.
    pub pdf_field_options_max: usize,
    /// The deepest form-field parent chain a PDF reading resolves.
    pub pdf_field_depth_max: usize,
    /// The most fields a form-fill refusal's catalogue lists.
    ///
    /// Frozen, not derived: no source in the crate re-derives it.
    pub pdf_catalogue_max: usize,
    /// The most characters a form-fill refusal's catalogue prints.
    ///
    /// Frozen with [`Self::pdf_catalogue_max`], for the same reason.
    pub pdf_catalogue_chars_max: usize,
    /// The most part text one edit call may rewrite, in UTF-16 code units.
    ///
    /// Frozen with [`Self::pdf_catalogue_max`], for the same reason.
    pub edit_work_max_code_units: u64,
    /// The most inputs one merge may name.
    pub merge_inputs_max: usize,
    /// The most bytes one merge may load in total.
    pub merge_bytes_max: u64,
    /// The most parts one split may produce.
    pub split_parts_max: usize,
    /// The smallest percentage a sheet's `pageSetup` scale may state.
    pub sheet_scale_percent_min: f64,
    /// The largest percentage a sheet's `pageSetup` scale may state.
    pub sheet_scale_percent_max: f64,
    /// The widest margin a sheet's page setup may state, in inches.
    pub sheet_margin_max_in: f64,
    /// The largest fit-to-page count a sheet's `pageSetup` may state.
    pub sheet_fit_max: u64,
}

/// The bounds the engine states for itself.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngineBounds {
    /// The most `<w:p>` elements one Word part may hold open at once before a walk over it refuses:
    /// the body, or a header, footer or footnote a text edit searches.
    ///
    /// A walk that re-serialised each level costs more with the nesting (measured: 0.55 s at a
    /// thousand levels, 47 s at five thousand). The cap is therefore deliberately conservative, set
    /// where such a walk was still under a second, so the crate answers in bounded time on a
    /// document that would have taken minutes.
    pub paragraph_nesting_max: usize,
    /// The deepest section nesting a template's parser follows before it refuses. A real sample
    /// nests a handful of levels; the bound keeps a crafted one from making the parse and the
    /// render as deep as the file, which this engine's panic containment cannot survive. A parser
    /// with no such bound recurses until the stack runs out.
    pub template_nesting_max: usize,
    /// The most section copies one fill renders beyond the sample's own: 10 000, so a hundred
    /// orders of a hundred lines each — 99 copies past the first for the orders, and 99 for each
    /// order's lines — fits inside it. A list makes the output's size the values' to choose, so
    /// this is what keeps one request's work bounded. A section that renders once costs nothing,
    /// because the sample already holds that copy. A request past the bound is refused with the
    /// engine's own sentence rather than cut short, because a report that silently lost its last
    /// hundred rows would be worse than one that was never written.
    pub template_repeat_max: usize,
    /// The most bytes the copies one fill adds beyond the sample's own may hold, in the rendered
    /// text of the sample's parts: 32 MiB, about ten thousand pages of text.
    ///
    /// A copy count alone is not a bound: a sample whose row body is a few hundred kilobytes would
    /// ask for gigabytes from a list of ten thousand items. Every copy past the first is charged the
    /// text it adds, and a request past the bound is refused rather than cut short.
    pub template_fill_max_bytes: u64,
    /// The most gaps of one name one fill names by their paths: 8, the same count a render's report
    /// line lists. A name some copies lack is reported by the path of each, so one gap in a long
    /// report can be found — but the values would otherwise choose the answer's size, since a
    /// thousand-item report missing one name in every item would answer with a thousand paths. The
    /// first eight are named and the rest are one entry that counts the places they were looked up
    /// at, a path two sections reach being one place; a name every copy lacks is one entry from the
    /// start, whatever the count.
    pub template_missing_max: usize,
    /// The deepest object syntax the body scan builds. Past it the scan keeps an object as the bytes
    /// it states instead of parsing it — never refusing the file — so the bound costs nothing a
    /// reader can see, and it sits above the deepest nesting pdf-lib's parser was measured to read. It
    /// does not keep the depth away from the language's recursion: `graph` states that rule and why, and
    /// the paths that touch a value a file states have a case on the tests' two-mebibyte stack.
    /// `VOCABULARY.md` records the measurements that fix this number and the one below.
    pub object_depth_max: usize,
    /// The most a PDF stream's bytes may decode to. A stream's filter chain applies stage by stage,
    /// so a chain of expanding filters multiplies rather than adding, and a few hundred bytes can
    /// state gigabytes. The ceiling is the most a JavaScript typed array holds, and past it the
    /// container is not decoded here: nothing is refused and nothing is invented. It bounds the PDF
    /// stream chain only: a package's expansion is the renderer's own bound
    /// ([`RenderBounds::package_bytes_max`](crate::vocabulary::RenderBounds::package_bytes_max)),
    /// sized for one rendering rather than for the container ceiling.
    pub container_decode_max_bytes: u64,
    /// The bytes one look at what comes next may inspect, so a body built of long comment or digit
    /// runs costs at most that many reads per byte of its own. Far more than an object header with
    /// comments between its numbers takes, and small enough that no look can walk the file. An
    /// exhausted look is not a refusal: it answers "not here" and the walk steps one byte on.
    pub scan_look_bytes_max: usize,
    /// The most columns a table row may state as a `length` without being a list of cells. A column
    /// loop running `c < cols` over the widest row's length draws a billion columns for a row that
    /// states a billion and never returns; a row that holds cells is bounded by the file it arrives
    /// in, and a page shows far fewer columns than this. A stated length past the bound is refused
    /// with the engine's own sentence, which loses no behaviour to match: nothing is produced from
    /// that input either way.
    pub stated_columns_max: usize,
    /// The longest run of a repeated counter mark (Chicago footnote marks, repeated letters): 64,
    /// small enough that a stated counter cannot demand a huge string and long enough for any real
    /// page.
    pub repeated_mark_max: u64,
    /// The most columns a PowerPoint table's grid is read over: the part states the grid itself, so
    /// a crafted one must not decide how wide the model is. The engine states it because nothing
    /// else bounds a slide table's grid. A cell stated past it is dropped, and the reading names the
    /// columns it left out, so no table text is lost silently.
    pub pptx_table_columns_max: usize,
    /// The most characters one PDF page may hold for its reading order to be reconstructed: 65 536,
    /// a dense page's text many times over. A page past it keeps the order its content stream
    /// states, and its text is delivered whole either way. What a page at the bound costs is stated
    /// in the page-order module's own doc.
    pub page_order_chars_max: usize,
    /// The most drawn lines one page may keep while deciding whether it is tabular: 3 000, which is
    /// a dense ruled table many times over and about a hundred kibibytes of the crate's own record.
    /// A page past it cannot be ruled out tabular, so it keeps the order its content stream states,
    /// and a crafted page's drawn paths cost a bounded amount of memory.
    pub page_rules_max: usize,
    /// The most candidate gutters one page may measure: 64, well past the gutters of a five-column
    /// page and of a page holding several tables. Each candidate costs a pass over the page's
    /// lines, so this is what bounds the sweep's work on a page of many aligned wide gaps; a page
    /// past it establishes no layout and keeps the order its content stream states.
    pub page_order_bands_max: usize,
    /// The deepest an equation's markup is walked: a construct nested past it is not read, so the
    /// walk cannot exhaust the stack.
    pub math_depth_max: usize,
    /// The most elements one equation's markup may hold. The reading builds its tree under this
    /// bound and cuts it short past it; the renderer lays out a tree the package parse already
    /// holds, so there it is the depth bound that bounds the walk.
    pub math_elements_max: usize,
    /// The most characters one equation's linear form prints, the form's own marks included.
    pub math_chars_max: usize,
    /// The deepest formula nesting an evaluation descends: a cell's formula may call a function
    /// whose argument is another cell's formula, and a workbook can make that chain as long as it
    /// likes; the expression inside one cell's formula is counted from that formula's own start.
    /// 256 is far past an ordinary workbook and well inside the stack a contained panic can answer;
    /// a formula past it is uncomputed and named.
    pub formula_depth_max: usize,
    /// The deepest nesting a formula's own text may state: 64, the limit Excel itself enforces, so a
    /// formula a person could write is read and a crafted one is refused before the parse descends.
    /// A bracket, a call's argument, an array constant, an implicit-intersection `@`, a sign and each
    /// postfix operator is one level.
    pub formula_nesting_max: usize,
    /// The longest formula text the engine reads: 8 192 characters, Excel's own cell-formula limit.
    pub formula_text_chars_max: usize,
    /// The longest text one cell may hold: 32 767 characters, Excel's own cell limit. A formula
    /// whose text result is longer answers `#VALUE!`, which is what Excel says, and every path that
    /// builds text is held to it as it builds, so a chain of doublings cannot allocate past it.
    pub formula_text_output_max: usize,
    /// The most arguments one function call may state: 255, Excel's own limit.
    pub formula_arguments_max: usize,
    /// The most cells one array result or spill may cover: 1 048 576, one whole Excel column. An
    /// array past it is uncomputed rather than materialised.
    pub formula_array_cells_max: usize,
    /// The most cells a workbook's formula model may hold: 2 000 000, a large real workbook many
    /// times over. It counts every cell the file states and every cell a computation adds that the
    /// file does not state — the cells of an array a formula keeps and of the rectangle it fills,
    /// and the body of a data table a file declares without stating its cells — each counted
    /// once when it is added, an array before the model stores it and a table's body before it is
    /// built, and an array's cells given back when the value that held them is replaced or dropped,
    /// so the counter's own peak is the model plus the one array being decided. A workbook whose own
    /// cells pass it computes nothing and every formula is named as uncomputed; a computation that
    /// would add past it stops there, and the cell it would have added is named instead, so a
    /// crafted package is held to the same bound however few cells it states.
    pub formula_model_cells_max: usize,
    /// The most evaluation steps one formula cell's evaluation may spend: 20 000 000, which leaves
    /// every ordinary workbook far inside it and bounds a crafted one. A formula past it is
    /// uncomputed and named.
    pub formula_work_max: u64,
    /// The most evaluation steps the whole call may spend across every cell and every pass: ten
    /// times one cell's bound. A cell's own bound is not a bound on the workbook — a workbook of
    /// two million cells each near its own limit, or a circular reference iterated a thousand
    /// times, would run far past it — so the work one call may do is stated once, here. A step past
    /// it is uncomputed with the call's own reason, named on the cell that spent it.
    pub formula_total_work_max: u64,
    /// The most passes a circular reference's fixed-point iteration may make: 1 000, past Excel's
    /// own default of 100 and well inside a bounded run. The workbook's own iteration settings are
    /// honoured inside this clamp.
    pub formula_iterations_max: usize,
    /// The most passes the cells the file does not state — a spill's targets and a data table's
    /// body — may take to settle: 8, a chain of derived cells resolving one link per pass, so a
    /// workbook deeper than this is answered from the last pass rather than run without end.
    pub formula_derived_passes_max: usize,
    /// The most times a Word page lays out while its header's page-count fields settle: 7. A
    /// header stating a total that changes pagination is laid out again with the new count; a
    /// document that does not settle inside the bound is drawn from its last layout and named.
    pub docx_header_passes_max: usize,
    /// The longest defined name a workbook may state: 255 characters, Excel's own limit.
    pub formula_name_length_max: usize,
    /// The longest fault one part's reader prints for a part it cannot parse: 240 characters. A
    /// malformed part is named with the fault the XML reader found, and that sentence is the part's
    /// own bytes as much as the reader's words, so it is cut rather than repeated whole.
    pub part_fault_chars_max: usize,
    /// The most characters a field's stated type or instruction prints inside its mark.
    pub field_mark_chars_max: usize,
    /// The most lines one vector drawing's text prints.
    pub vector_text_lines_max: usize,
    /// The most characters one vector drawing's text prints across its lines.
    pub vector_text_chars_max: usize,
    /// The longest value one description field may state, in characters.
    pub description_chars_max: usize,
    /// The longest text one comment may state, in characters.
    pub comment_text_chars_max: usize,
    /// The most comments one call may state across its edits.
    pub comments_per_call_max: usize,
}

/// The thresholds the reading's page-order reconstruction decides by: how a page's lines are
/// grouped, what reads as prose, and where a gutter and a ruling line are.
///
/// They are not bounds — no input is refused by one — so they sit apart from `reading`, the
/// reader's own statement of its numbers, and from `engine`, which holds the caps on the engine's
/// cost. They are data because they decide the text a page delivers: a change to one is a reviewed
/// change to the delivered order, not a tuning knob. What each entry means is stated in
/// `VOCABULARY.md`'s `reading_order` table.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadingOrder {
    /// How far apart two draws of the same text may sit and still be one draw.
    pub duplicate_draw_pt: f64,
    /// The fewest lines a column must hold before it is taken for prose.
    pub min_lines_per_column: usize,
    /// The fewest words one of those lines must average.
    pub min_words_per_line: usize,
    /// The share of a column's width its lines must fill, on average, to read as prose.
    pub prose_fill: f64,
    /// The narrowest vertical whitespace that may be a gutter, in multiples of the type size.
    pub min_gutter_em: f64,
    /// How far two characters' baselines may differ and still be one line, in multiples of the type
    /// size.
    pub line_band_em: f64,
    /// The share of the text block's width a line must cover to be a line of the whole block.
    pub spanning_line_share: f64,
    /// How many of a column's own line spacings a run of its lines may stand from the rest of them
    /// and still belong to the column.
    pub detached_lines: f64,
    /// The share of the widest column's width the narrowest one must reach for the page to be two
    /// columns of prose.
    pub column_balance: f64,
    /// The shortest drawn line that counts as a ruling line, in multiples of the type size.
    pub min_rule_em: f64,
    /// How much longer than it is thick a filled path must be to be taken for a ruling line.
    pub rule_aspect: f64,
}

/// The chart features the drawing names when it does not draw them as the document states.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChartFeatures {
    pub trendline: String,
    pub error_bars: String,
    pub data_table: String,
    pub legend_keys: String,
    pub workbook_values: String,
    pub plot: String,
    pub plots: String,
    pub series: String,
    pub points: String,
    pub labels: String,
    pub axes: String,
    pub pie_of_pie: String,
    pub bar_of_pie: String,
    pub stock: String,
    pub surface: String,
    pub pattern_fill: String,
    pub fill: String,
    pub outline: String,
    pub smooth: String,
    pub label_format: String,
    pub chart_sheet_scale: String,
}

/// The page renderer's bounds.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenderBounds {
    /// The most pages one call may produce: 1000, a thousand pages at the stated long side being
    /// more pictures than one answer is useful to carry. A document stating more pages than this —
    /// a PDF's page tree, a presentation's slides — is refused; a workbook naming more sheets than
    /// this, or a layout computing more pages, is drawn up to the bound and the rest named.
    pub pages_max: usize,
    /// The largest width or height, in points, a page may state: 14 400, which is 200 inches — nearly
    /// twelve times the long side of the largest paper the vocabulary states (1 224 points), far past
    /// any paper, and small enough that a page's own geometry cannot overflow. A larger one is
    /// refused rather than allocated.
    pub page_pt_max: f64,
    /// The most things one page may be asked to draw: 131 072, the most a page's own items can be
    /// before one document's layout is worth more than the page it describes. Past it the rest are
    /// named as not drawn. Every page's face choice spends it too, as a spend of its own: an item for
    /// each candidate a unit's walk asked whether it can draw it, whether the walk was made to draw
    /// the unit or to measure the run it stands in — asking a face is what drawing in it costs. The
    /// bound is the page's: the text a box lays out on a page of its own — a table cell, a header, a
    /// footer, a footnote — spends the bound of the page it is carried onto, and an equation, whose
    /// text is shaped before the page exists, spends an item for each character of it. A unit the
    /// document's keep already decided asks no candidate and spends nothing; so does a unit whose
    /// block no candidate states, whose walk passes the candidates over. The characters a page's bound
    /// leaves unanswered are named as undrawn. In the PDF arm a name a page resolves in the set is
    /// charged a scan of its entries, three lookups at most, and a PDF page spends the bound once
    /// besides, on its survey: an item for each composite font it reads, an item for each *distinct*
    /// code of it the survey reads and an item for each character a statement retains past its first,
    /// so a code drawn a thousand times costs one item and a map stating a long sequence cannot make
    /// one sighting cost more than it is charged. No spend is another's budget.
    pub items_max_per_page: usize,
    /// The most work items one PDF page's report scan reads: 65 536. It charges one item for each
    /// annotation-array element, content instruction, Type 3 width or encoding difference, shown
    /// glyph code, text-array entry, blend-mode, color-space, shading-function, optional-content or
    /// graphics-state-font array entry, annotation media action, mesh shading bit, vertex or patch,
    /// image colour-space or ICC stream, and nested form, pattern or glyph procedure it enters. The
    /// scan names the annotations a page did not draw and the transparency groups it cannot
    /// composite as stated; past this bound it stops and the page names the bound.
    pub pdf_scan_max: usize,
    /// How deep a PDF form, tiling pattern, Type 3 glyph procedure or colour space may nest while
    /// that scan follows it: 50, the interpreter's own nested-interpretation limit. A real file nests
    /// a form or two, and a ring or an attack is stopped and reported rather than walked.
    pub pdf_scan_depth_max: usize,
    /// The most glyphs the programs one page draws its composite fonts with may state: 262 144, four
    /// faces of the most glyphs a program may state. A program states one glyph per index the
    /// renderer falls back to, and one more for each component of a composite glyph it carries, so a
    /// file whose codes fall back to high indices would otherwise make a page state far more than its
    /// characters. A font whose program does not fit the remainder is named rather than drawn from a
    /// program that was cut short.
    pub program_glyphs_max: usize,
    /// The most names one report line lists: 8. A workbook naming a hundred thousand sheets would
    /// otherwise print every sheet it did not draw, and one hiding as many ranges would print every
    /// range, so such a line names the first few and says how many it left out. Only names are
    /// capped — a sheet, a range of hidden positions; a line carrying the words of content that was
    /// not drawn lists them all.
    pub report_names_max: usize,
    /// The most bytes of page pictures one render may hold: 256 MiB, the point past which one
    /// answer's pictures are more than a caller can use and a modest machine is at risk. The count
    /// is what a page really holds at its peak — its own raster at the stated long side, plus the
    /// bytes of the pictures it embeds, a PNG's four bytes a sample held three times while the
    /// picture is produced. So a page whose pictures would not fit gives the largest of them up, each
    /// named as not drawn, and a page the budget cannot hold at all keeps its text and its
    /// description and names its picture. A render is never stopped by exhausting memory.
    pub picture_bytes_max: u64,
    /// The most bytes of picture parts one render may decode: 256 MiB. A document that references
    /// one picture many times would otherwise hold a copy of its pixels per reference, so the
    /// samples are charged once per part as it is decoded and a part past the bound is a picture
    /// the page names as not drawn. A compressed picture therefore costs what it decodes to, not
    /// the size its bytes state.
    pub picture_part_bytes_max: u64,
    /// The most bytes a package's parts together may expand to before it is refused: 256 MiB. A
    /// rendering holds a whole package at once, so this is the bound for one such document on a
    /// modest machine — far above any document a user carries, and below what a host holds, so the
    /// refusal is reached before the process is at risk. It is the renderer's own bound, not the
    /// container ceiling the PDF stream decoder states, which is past what a small host holds.
    pub package_bytes_max: u64,
    /// The most elements one part may hold: 1 000 000. A part is read into a tree before it is
    /// drawn, and a tree's node is far larger than the element that states it, so a part made of
    /// nothing but empty elements would expand a few hundred kilobytes into gigabytes. A part past
    /// the bound is refused with its own sentence rather than read; a document a reader was written
    /// for states far fewer elements than this.
    pub part_elements_max: usize,
    /// The most tab stops a paragraph may state, and the most tabs one paragraph may hold: 64. A
    /// right-aligned tab measures everything that follows it against those stops, so an unbounded
    /// count is quadratic work a few kilobytes of input can ask for; a document states a handful.
    pub tabs_max: usize,
    /// How far apart two text baselines may be and still belong to one visual line, in points: 4,
    /// the most a superscript marker or a bullet stands above the text it belongs to. The
    /// page-layout comparison's extractor groups its lines by this same value, so the two sides
    /// agree on what a line is.
    pub line_band_pt: f64,
    /// How wide a gap between two runs must be, in points, before the report joins them with a
    /// space: 1, the narrowest gap a document leaves between two words it states separately. The
    /// page-layout comparison's extractor applies the same value, so a line reads the same on both
    /// sides.
    pub line_gap_pt: f64,
    /// The smallest box, in points, that counts as a picture: 1, below which a box is a mask or a
    /// rule rather than something a reader sees. The page-layout comparison's extractor applies the
    /// same value.
    pub min_picture_pt: f64,
    /// How many font files one discovery opens: 2 048. A document names the faces it draws with and
    /// the system's own files are searched for the rest, so a discovery that walked everything
    /// installed would spend a render's budget on files no page draws with; the scan stops at this
    /// many and the rest are not found.
    pub faces_scanned_max: usize,
    /// The largest font file a discovery opens: 64 MiB. The biggest face a real document embeds is
    /// a full CJK program at some tens of megabytes, so a file past this one is a file that is not a
    /// font, or is one no page could use; it is skipped rather than parsed.
    pub face_bytes_max: usize,
    /// The most tables one face may state: 64. A face states a directory of them, and a real one
    /// holds between ten and thirty; a count past this is a header claiming work, not a font.
    pub face_tables_max: usize,
    /// The most glyphs one face may state: 65 535, which is the format's own ceiling — a glyph id
    /// is a `u16` — so this bound costs nothing a real font can exceed and holds the metric and
    /// location tables to a quarter of a megabyte each.
    pub face_glyphs_max: usize,
    /// The fewest units to the em a face may state: 16, the low end of the range OpenType states for
    /// `head`'s `unitsPerEm`. Every metric a face is measured by is a division by its em, so a face
    /// stating none would divide a document's text by zero; a face outside the range is refused as
    /// malformed rather than measured.
    pub units_per_em_min: u16,
    /// The most units to the em a face may state: 16 384, the high end of that range.
    pub units_per_em_max: u16,
    /// The most faces one collection may hold: 64. A collection shares one file between the faces of
    /// a family, and a real one holds a handful; the count is what keeps a header of nothing from
    /// asking for sixty-five thousand parses.
    pub collection_faces_max: usize,
    /// How deep a composite glyph's chain of components may be: 8. A composite glyph is drawn from
    /// other glyphs, which may be composite themselves; a real font nests two or three, and a chain
    /// past this one is a ring or an attack, refused rather than walked.
    pub face_composite_depth_max: usize,
    /// How many faces one page may draw text in: 16. A page states its fonts by resource name and a
    /// real one draws in a handful, while a document naming a face per run would otherwise make one
    /// page carry hundreds of embedded programs; past this many the page stops drawing the text, and
    /// the faces it left out are counted in its report rather than passed over in silence. The PDF
    /// arm draws a page once per face its composite fonts need, so this is also how many passes one
    /// page costs at most, and a character whose face the bound left out is named as undrawn.
    pub faces_per_page_max: usize,
    /// The most glyphs one shaped unit may hold: 2048. A unit is one grapheme cluster, one joining
    /// run or one Indic syllable, and a real one is tens of glyphs; the bound is what keeps a
    /// multiple substitution from turning one glyph into sixty-five thousand and the segment it
    /// stands in from growing without end. A substitution that would pass it is refused, and the
    /// glyphs it would have replaced stay as they are.
    pub shape_glyphs_max: usize,
    /// The most characters one hashed workbook cell may draw: 2048. A tiny stated font can make a
    /// hash run wider than any column, so the count is held to a character bound rather than the
    /// page's item count.
    pub hash_chars_max: usize,
    /// How deep a context lookup's nested lookups may go: 8. A context lookup names lookups to apply
    /// where its input matched, and those may be context lookups themselves; a real font nests one
    /// or two, and a table that nests deeper is a ring. Past this the nested lookups are not
    /// applied, and the glyphs the substitution already made stay.
    pub shape_context_depth_max: usize,
    /// How many lookup applications one call to the shaper may ask for: 65 536. The depth bound
    /// above keeps a ring from recursing, but a context lookup names up to 65 535 records at each
    /// level, so depth alone still lets a crafted table ask for 65 535 to the eighth applications —
    /// a hang rather than a panic, which the panic boundary cannot catch. A stretch that passes this
    /// bound stops being shaped where it stands, and the page says so.
    pub shape_work_max: usize,
    /// How many font files one process keeps parsed: 32. A render parses the face a unit is drawn
    /// with and keeps it, so a process that renders many scripts would otherwise grow for as long as
    /// it runs. Past this many the files still in use are kept and no more are added.
    pub faces_retained_max: usize,
    /// How many bytes of font files one process keeps parsed: 134 217 728, a 128 MiB ceiling. A CJK
    /// program is tens of megabytes, so this keeps a few of the largest faces; the count above is what
    /// keeps the small ones. A document drawing with a set of its own keeps the faces it parses for
    /// itself up to the same number, and drops them with it. A face past the keep is read for the call
    /// that asks it, so the page view loses no glyph; the PDF arm states its own reading of this bound
    /// where it draws.
    pub faces_retained_bytes_max: usize,
    /// How many units one document keeps a face decision for: 131 072, one page's worth of the things
    /// a page may draw. A decision is the face the walk reached for a unit, so a document that repeats
    /// a unit — a workbook of many cells of the same few values — walks it once; a document with more
    /// distinct units than this keeps the first and walks the rest again, which costs the choice and
    /// never a glyph. A decision also states the unit's own characters, so what a document's decisions
    /// hold is bounded by this count and by the document's own text.
    pub face_decisions_max: usize,
    /// How deep a guide formula's operands may nest: 16. Every preset definition evaluates its own
    /// published formulas; a document's custom geometry states its own, and a formula nested past
    /// this is not evaluated.
    pub shape_formula_depth_max: usize,
    /// The most path entries, commands or emitted segments an outline may state: 6000. A custom
    /// path's entries and commands are bounded while parsing and every path's emitted segments
    /// while it is evaluated; one past this is drawn as the shape's frame and named.
    pub shape_path_commands_max: usize,
    /// How deeply a group of shapes may nest: 8. A group states its children's coordinates; a
    /// group past this depth is not descended into.
    pub shape_group_depth_max: usize,
    /// The largest side an arrowhead or a line end is drawn at, in points: 144. An arrowhead is
    /// stated as a size relative to the line's width, and a line wide enough to ask for more is
    /// drawn at this size.
    pub shape_arrow_pt_max: f64,
    /// The most tiles a tiled picture fill is repeated in one direction: 64. A tile fill is sized
    /// from the picture's own dimensions and repeated across the shape; a fill asking for more
    /// tiles is clamped so one shape cannot flood a page with image draws.
    pub shape_tile_max: usize,
    /// The line segments a cubic curve is flattened into when a path is offset, bounded or given an
    /// arrowhead: 16. More steps would be lost in rasterisation; fewer would distort curves.
    pub shape_curve_steps_max: usize,
    /// The strips a reflection's fade is split into: 16. The page description has no alpha
    /// gradient on a fill, so the reflection is drawn as this many fading bands.
    pub shape_reflection_strips_max: usize,
    /// The steps an ExtGState alpha is quantised into: 255, the eight-bit channel's resolution.
    /// Quantising keeps a page from adding one state object per micro-difference in a translucent
    /// stop or a reflection's fade.
    pub shape_alpha_steps_max: usize,
    /// The most gradient stops a gradient fill may state and be drawn with: 256. A fill stating
    /// more keeps the first entries and names the fill.
    pub shape_gradient_stops_max: usize,
    /// The most effects a shape may state and be drawn with: 64. An effect list stating more keeps
    /// the first entries and names the effect.
    pub shape_effects_max: usize,
    /// The most plot areas one chart may state and be drawn with: 8. Plots past the bound are
    /// named rather than laid out.
    pub chart_draw_plots_max: usize,
    /// The most series one chart plot may state and be drawn with: 32. Series past the bound are
    /// named rather than laid out.
    pub chart_draw_series_max: usize,
    /// The most points one chart series may state and be drawn with: 512. Points past the bound
    /// are named rather than laid out.
    pub chart_draw_points_max: usize,
    /// The most text labels one chart may draw: 128. Labels past the bound are not drawn and are
    /// named.
    pub chart_draw_texts_max: usize,
    /// The most axes one chart plot area may state and be drawn with: 16. Axes past the bound are
    /// named rather than laid out.
    pub chart_draw_axes_max: usize,
    /// What a chart states and the drawing does not draw, named through
    /// `render_chart_feature`.
    pub chart_features: ChartFeatures,
    /// How deeply a table may nest inside another table or a text box: 8. A table past this depth
    /// is not descended into.
    pub table_depth_max: usize,
    /// The width of a change bar drawn in the margin beside a paragraph whose formatting changed.
    pub change_bar_width_pt: f64,
    /// How far the change bar stands from the column's edge.
    pub change_bar_gap_pt: f64,
    /// The colour a change bar is drawn in, as eight-bit RGB.
    pub change_bar_colour: [u8; 3],
    /// The margin side a change bar stands on: `"left"` or `"right"`.
    pub change_bar_margin: String,
    /// The colours a revision's author is drawn in, in order of first appearance, as eight-bit RGB.
    pub revision_palette: Vec<[u8; 3]>,
    /// The colour an anonymous revision is drawn in, as eight-bit RGB.
    pub revision_anonymous_colour: [u8; 3],
    /// The length a footnote or endnote separator is drawn at, narrowed to the column when the
    /// column is narrower.
    pub note_separator_length_pt: f64,
    /// The gap between a note separator rule and the note text below it.
    pub note_gap_pt: f64,
    /// The thickness of a note separator rule.
    pub note_rule_pt: f64,
    /// The colour a note separator rule is drawn in, as eight-bit RGB.
    pub note_rule_colour: [u8; 3],
    /// The most passes note numbering and reflow may take to settle.
    pub note_numbering_passes_max: usize,
    /// The legs of the triangle a cell comment indicator is drawn as.
    pub comment_indicator_size_pt: f64,
    /// The colour a cell comment indicator is drawn in, as eight-bit RGB.
    pub comment_indicator_colour: [u8; 3],
}

/// The page a document that states none is drawn on, and the paper sizes a page setup names.
///
/// The shared page canvas: a rendered page of a document stating no page setup is drawn on this
/// page, and the writing half reads its paper sizes and workbook page defaults. A created PDF
/// states its own page in the `create` section, so a change to one canvas cannot move the other. A
/// spreadsheet's column width and row height are stated in twips, the sub-point unit a worksheet's
/// own lengths are counted in; a page is drawn in points.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageCanvas {
    /// The page's width, in points: A4's 595.28.
    pub width_pt: f64,
    /// Its height: A4's 841.89.
    pub height_pt: f64,
    /// The room it leaves on every side, in points: 72, one inch.
    pub margin_pt: f64,
    /// Where a section that states no header distance stands its header from the page's top edge,
    /// in points: 35.4, the distance this engine's Word layout stands a header at when the section
    /// names none — not the top margin, so a section stating no margins does not draw its header
    /// over its body.
    pub header_pt: f64,
    /// Where it stands its footer from the page's bottom edge, in points: the same 35.4.
    pub footer_pt: f64,
    /// The width a deck stating no slide size is drawn at, in points: 720, the format's assumed
    /// default.
    pub slide_width_pt: f64,
    /// Its height: 540.
    pub slide_height_pt: f64,
    /// The room a spreadsheet stating no margins leaves on its left, in points: 50.4, Excel's own
    /// 0.7 inch default.
    pub sheet_margin_left_pt: f64,
    /// Its right room: the same 50.4.
    pub sheet_margin_right_pt: f64,
    /// Its top room: 54, Excel's own 0.75 inch default.
    pub sheet_margin_top_pt: f64,
    /// Its bottom room: the same 54.
    pub sheet_margin_bottom_pt: f64,
    /// Where a spreadsheet's printed header stands from the page's top edge, in points: 21.6,
    /// Excel's own 0.3 inch default.
    pub sheet_header_pt: f64,
    /// Where its printed footer stands from the page's bottom edge: the same 21.6.
    pub sheet_footer_pt: f64,
    /// The width of a spreadsheet column that states none, in twips: 960, forty-eight points.
    pub column_width_twips: f64,
    /// The height of a spreadsheet row that states none, in twips: 300, fifteen points.
    pub row_height_twips: f64,
    /// The `paperSize` codes that name A4, this page's own size: 9 and 10. A code listed here is
    /// answered by [`width_pt`](Self::width_pt) rather than by a second statement of it.
    pub a4_codes: Vec<u32>,
    /// The other paper sizes a `pageSetup`'s `paperSize` code names, as its code, width and height
    /// in points: the ISO and ANSI sizes a spreadsheet is usually printed on.
    pub sizes: Vec<(u32, f64, f64)>,
    /// The paper names the engine accepts, in the order a refusal lists them, each with the
    /// `paperSize` code that names it.
    pub paper_names: Vec<(String, u32)>,
}

/// The layout a created PDF lays its content out with, and the fragments its Word-only refusal is
/// composed from. The sizes are one per level of `rules.heading_levels` — the list of levels stays
/// there, so this section names sizes rather than restating which levels exist.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateLayout {
    /// The point size of a heading, indexed by its level: `heading_size_points[level - 1]`.
    pub heading_size_points: Vec<f64>,
    /// The width of the page a created PDF lays its content out on, in points: A4's 595.28. Stated
    /// here rather than read from the page a renderer draws on, so a change to the rendering canvas
    /// cannot move a produced document: the two coincide today and are two decisions.
    pub pdf_page_width_pt: f64,
    /// Its height: A4's 841.89, stated apart from the rendering canvas for the same reason.
    pub pdf_page_height_pt: f64,
    /// The words a Word-only block, footnote, header or footer is named by in the refusal a
    /// document of another family answers with. They are not marks: the sentence is one mark, and
    /// these are the fragments it interpolates.
    pub word_only_features: WordOnlyFeatures,
}

/// The fragments a created document's Word-only refusal interpolates, one per feature.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WordOnlyFeatures {
    /// A running header the request names.
    pub header: String,
    /// A running footer the request names.
    pub footer: String,
    /// A paragraph's footnote.
    pub footnote: String,
    /// Any other block, with `{type}` replaced by the block's own type word.
    pub block: String,
}

/// The heading sizes a created PDF draws with, one per level.
///
/// # Panics
///
/// The embedded vocabulary does not state them: a defect in this crate, never caller input.
#[must_use]
pub(crate) fn heading_size_points() -> &'static [f64] {
    &vocabulary().create.heading_size_points
}

/// The fragments a created document's Word-only refusal interpolates.
///
/// # Panics
///
/// The embedded vocabulary does not state them: a defect in this crate, never caller input.
#[must_use]
pub(crate) fn word_only_features() -> &'static WordOnlyFeatures {
    &vocabulary().create.word_only_features
}

/// One namespace the engine recognises: the name the engine calls it, the prefix it spells it with
/// and every URI that means it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Namespace {
    /// The engine's own name for this namespace — what a walk names the namespace it matched a name
    /// in. The prefix where the namespace has one, and a name of its own for the several namespaces
    /// the engine spells with the default declaration, which no prefix tells apart.
    pub name: String,
    /// The prefix the engine spells this namespace with — the conventional one the crate's own
    /// names are written in. Empty for a namespace the engine spells with the default declaration,
    /// whose elements and attributes are then named by their local name alone.
    pub prefix: String,
    /// Every URI that means this namespace: the transitional spelling and, where the format states
    /// one, the strict spelling of the same vocabulary. Two spellings in one entry are one
    /// namespace to the engine (`crate::names`), which is what makes a strict part read as the
    /// format it is.
    pub uris: Vec<String>,
}

/// The namespaces the engine recognises, each with its conventional prefix and every URI that means
/// it. What a name means in them is `crate::names`'s rule, stated there.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(transparent)]
pub struct Namespaces(Vec<Namespace>);

impl Namespaces {
    /// Every recognised namespace, in the order the vocabulary states them.
    pub fn iter(&self) -> impl Iterator<Item = &Namespace> {
        self.0.iter()
    }

    /// The namespace the engine calls `name`.
    ///
    /// # Panics
    ///
    /// A name the table does not state is a defect in the vocabulary, never caller input.
    #[must_use]
    pub fn get(&self, name: &str) -> &Namespace {
        self.0
            .iter()
            .find(|namespace| namespace.name == name)
            .unwrap_or_else(|| panic!("the embedded vocabulary has no namespace `{name}`"))
    }

    /// The URIs that mean the namespace the engine calls `name`, the transitional spelling first and
    /// the strict one second where the format states one.
    ///
    /// # Panics
    ///
    /// A name the table does not state is a defect in the vocabulary, never caller input.
    #[must_use]
    pub fn uris(&self, name: &str) -> &[String] {
        self.get(name).uris.as_slice()
    }

    /// The URI the namespace the engine calls `name` states at `index`: the transitional spelling at
    /// 0, the strict one at 1.
    ///
    /// # Panics
    ///
    /// A name or index the table does not state is a defect in the vocabulary, never caller input.
    #[must_use]
    pub fn uri(&self, name: &str, index: usize) -> &str {
        self.uris(name).get(index).map_or_else(
            || panic!("the embedded vocabulary states no URI {index} for namespace `{name}`"),
            String::as_str,
        )
    }
}

/// One mark: the text it prints and the sides that print it.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mark {
    /// The word, label, template or note fragment, with `{name}` placeholders where it takes
    /// values.
    pub text: String,
    /// The sides that print it.
    pub printed_by: Vec<Producer>,
}

/// The fixed words, labels, templates and note fragments the engine prints, by key.
///
/// A key is the vocabulary's own name for the mark. A template's `{name}` placeholders are
/// replaced by [`Marks::format`]; a mark with none is printed verbatim. [`Marks::printed`] yields
/// the marks a given producer prints, so the crate's tests can require every one of them to be
/// exercised.
#[derive(Debug, Deserialize)]
#[serde(transparent)]
pub struct Marks(BTreeMap<String, Mark>);

impl Marks {
    /// Add the mark `key` spells, printed by `producers`. Used to resolve the marks the `rules`
    /// section states.
    ///
    /// # Panics
    ///
    /// A key the `marks` section already states is a defect in the vocabulary: a mark has one home,
    /// and a duplicate must fail loudly rather than be masked by the rules' value.
    pub(crate) fn insert(&mut self, key: &str, text: String, producers: Vec<Producer>) {
        assert!(
            !self.0.contains_key(key),
            "the mark `{key}` is stated twice"
        );
        self.0.insert(
            key.to_string(),
            Mark {
                text,
                printed_by: producers,
            },
        );
    }

    /// The mark `key` spells.
    ///
    /// # Panics
    ///
    /// A key the embedded vocabulary does not carry is a programming error, not a document
    /// condition.
    #[must_use]
    pub fn get(&self, key: &str) -> &str {
        self.0.get(key).map_or_else(
            || panic!("the embedded vocabulary has no mark `{key}`"),
            |mark| mark.text.as_str(),
        )
    }

    /// The sides that print `key`.
    ///
    /// # Panics
    ///
    /// A key the embedded vocabulary does not carry is a programming error; see [`Marks::get`].
    #[must_use]
    pub fn printed_by(&self, key: &str) -> &[Producer] {
        self.0.get(key).map_or_else(
            || panic!("the embedded vocabulary has no mark `{key}`"),
            |mark| mark.printed_by.as_slice(),
        )
    }

    /// Every mark `producer` prints, by key, in the vocabulary's own order.
    pub fn printed(&self, producer: Producer) -> impl Iterator<Item = (&str, &str)> {
        self.0
            .iter()
            .filter(move |(_, mark)| mark.printed_by.contains(&producer))
            .map(|(key, mark)| (key.as_str(), mark.text.as_str()))
    }

    /// `key`'s template with each `{name}` replaced by its value, in one pass: a value that itself
    /// contains a placeholder's spelling is never rewritten, and a placeholder with no value is
    /// left as it stands.
    ///
    /// # Panics
    ///
    /// A key the embedded vocabulary does not carry is a programming error; see [`Marks::get`]. In a
    /// build with debug assertions, so is a call that leaves one of the sentence's placeholders
    /// unfilled: the answer is what a caller reads, so a `{s}` or a `{count}` standing in it is a
    /// defect of the sentence rather than a value nobody had.
    #[must_use]
    pub fn format(&self, key: &str, values: &[(&str, &str)]) -> String {
        let template = self.get(key);
        debug_assert!(
            placeholders(template).all(|name| values.iter().any(|(given, _)| *given == name)),
            "`{key}` is formatted without every value it names: {values:?}"
        );
        format_template(template, values)
    }
}

/// The line a page states for the boxes it drew: `count` characters no face drew, each drawn as a
/// box at the face's missing-glyph advance. One sentence for both halves — the renderer's page and a
/// reading's rasterised page state the same one.
#[must_use]
pub(crate) fn boxes_note(count: usize) -> Option<String> {
    (count > 0).then(|| {
        vocabulary().marks.format(
            "render_face_boxes",
            &[("count", &count.to_string()), ("s", plural(count))],
        )
    })
}

/// The names of the placeholders a template states: a name is a lower-case word, so a sentence's own
/// braces — `{"formula": "SUM(A1:A2)"}` is the shape a value must take — name nothing.
fn placeholders(template: &str) -> impl Iterator<Item = &str> {
    template
        .split('{')
        .skip(1)
        .filter_map(|after| after.split_once('}').map(|(name, _)| name))
        .filter(|name| {
            !name.is_empty()
                && name
                    .chars()
                    .all(|letter| letter.is_ascii_lowercase() || letter == '_')
        })
}

/// A template with each `{name}` replaced by its value, in one pass.
pub(crate) fn format_template(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        if let Some(close) = after.find('}') {
            let name = &after[..close];
            if let Some((_, value)) = values
                .iter()
                .find(|(name_in_template, _)| *name_in_template == name)
            {
                out.push_str(value);
            } else {
                out.push('{');
                out.push_str(name);
                out.push('}');
            }
            rest = &after[close + 1..];
        } else {
            out.push('{');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

// ── the typed views of `rules` ──────────────────────────────────────────────────────────────────
//
// The rules section is kept as data. These views are the reader's and the operation's access to the
// parts of it they print or validate, so a rule is read from its one home rather than restated in
// code. A missing key is a defect in the embedded data, never caller input.

/// The shared rules: the one home of the input rules and of the marks both sides print.
#[must_use]
pub fn rules() -> &'static Value {
    &vocabulary().rules
}

/// The marks a presentation's reading prints.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PptMarks {
    pub title: String,
    pub hidden_slide: String,
    pub no_text: String,
}

/// The marks a reading prints for a diagram, whichever family carries it.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiagramMarks {
    pub diagram_text: String,
    pub diagram_text_lost: String,
}

/// The labels a presentation's reading prints, with `{n}` for the slide number.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PptSlideLabels {
    pub slide: String,
    pub notes: String,
    pub comments: String,
}

/// A deck's own size in EMU, as `rules.pptx_default_size` and `rules.pptx_sizes` state it.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SlideSize {
    pub width_emu: u64,
    pub height_emu: u64,
}

/// One size a created deck may name: the word the request spells it with and the EMU it is.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct NamedSlideSize {
    pub name: String,
    pub width_emu: u64,
    pub height_emu: u64,
}

impl NamedSlideSize {
    /// The size in EMU, which is what a layout is defined with.
    #[must_use]
    pub const fn size(&self) -> SlideSize {
        SlideSize {
            width_emu: self.width_emu,
            height_emu: self.height_emu,
        }
    }
}

/// The word a form list prints for each field kind.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PdfFieldKinds {
    pub text: String,
    pub checkbox: String,
    pub radio: String,
    pub choice: String,
}

/// The words a form list prints around a field.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PdfFormWords {
    pub fields: String,
    pub no_value: String,
    pub not_fillable: String,
    pub unnamed: String,
}

/// One metadata field a PDF's description names.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PdfMetadataField {
    /// The Info dictionary's key, which is also the word the description prints.
    pub key: String,
    /// The field's display name.
    pub name: String,
    /// What the key means, for the model-facing description.
    pub description: String,
    /// Whether the value is a date.
    pub date: bool,
}

/// One metadata field an Office document's description names.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OfficeMetadataField {
    /// The request key, which is also the word the description prints.
    pub key: String,
    /// The core-properties element the value is written to.
    pub element: String,
    /// What the key means, for the model-facing description.
    pub description: String,
    /// Whether the value is a date.
    pub date: bool,
}

/// One mark a Word reading prints, as the pattern this crate matches and an example of its
/// rendering.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocxMark {
    pub pattern: String,
    pub example: String,
}

/// One peripheral part a Word document may carry.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocxPeripheralPart {
    pub kind: String,
    pub rel: String,
    /// How the model-facing description names the part.
    pub phrase: String,
    /// The part's conventional name, present only for the kinds that have a part of their own.
    #[serde(default)]
    pub part: Option<String>,
}

/// One numeric range a rule states: the low end it may exclude and the high end it reaches. It is
/// `Copy`, so a rule view hands out a `&'static Span` and a caller that needs its own may copy it.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Span {
    /// The low end.
    pub min: f64,
    /// The high end, which a value may reach.
    pub max: f64,
    /// Whether a value must exceed `min` rather than reach it.
    pub min_exclusive: bool,
}

/// One unit a page margin may be stated in.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct MarginUnit {
    /// The unit's request word.
    pub name: String,
    /// How many twips one of the unit is worth.
    pub twips: f64,
    /// Whether a sheet's page setup accepts the unit.
    pub sheet: bool,
}

/// The default margin unit of each page-setup surface.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct MarginUnitDefaults {
    /// The unit a Word section takes when a request names none.
    pub docx: String,
    /// The unit a sheet page setup takes when a request names none.
    pub sheet: String,
}

/// One page orientation: its request word and whether it is landscape.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct PageOrientation {
    /// The orientation's request word.
    pub word: String,
    /// Whether the orientation is landscape.
    pub landscape: bool,
}

/// One way text may wrap around a floating picture: its request word and what it writes.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct AnchorWrap {
    /// The wrap's request word.
    pub word: String,
    /// The `wp:` element the wrap writes.
    pub element: String,
    /// Whether the wrap states which side text stands on.
    pub side: bool,
    /// Whether the wrap carries a contour polygon.
    pub contour: bool,
    /// Whether the wrap requires an explicit behind-or-front choice.
    pub requires_behind: bool,
}

/// One side a picture's wrap lets text stand on: its request word and its `wrapText` value.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct AnchorSide {
    /// The side's request word.
    pub word: String,
    /// The `wrapText` value the side writes.
    pub wrap_text: String,
}

/// One insertion position: its request word and whether it inserts before its anchor.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct InsertPosition {
    /// The position's request word.
    pub word: String,
    /// Whether the position inserts before its anchor.
    pub before: bool,
}

/// The kind of story a Word edit applies to, named by the vocabulary's request word.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, strum::Display, strum::IntoStaticStr)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum StoryKind {
    Body,
    Header,
    Footer,
    Footnote,
    Endnote,
    Comment,
}

impl StoryKind {
    /// The story kind's request word, as the vocabulary states it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        self.into()
    }
}

/// One story kind a Word edit may name: its request word, the local name of the root element of
/// the part it addresses, and the article its refusal sentence uses.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct StoryKindRule {
    /// The story kind's request word.
    pub word: StoryKind,
    /// The local name of the root element of the part the story addresses.
    pub part: String,
    /// The article the story's refusal sentence states before its word.
    pub article: String,
}

/// The unit a Word edit's change note counts: the occurrence a find selected, the cell a cell
/// selector named, or the story the edit applied to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, strum::Display, strum::IntoStaticStr)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum SelectorUnit {
    Occurrence,
    Cell,
    Story,
}

impl SelectorUnit {
    /// The unit's request word, as the vocabulary states it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        self.into()
    }

    /// The unit as a sentence prints it after `count`: the vocabulary's singular word for one and
    /// its plural otherwise.
    #[must_use]
    pub(crate) fn label(self, count: usize) -> &'static str {
        let rule = selector_units()
            .iter()
            .find(|rule| rule.word == self)
            .expect("the vocabulary states every selector unit");
        if count == 1 {
            rule.word.as_str()
        } else {
            rule.plural.as_str()
        }
    }
}

/// One unit a Word edit's change note counts: its request word and its plural.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct SelectorUnitRule {
    /// The unit's request word.
    pub word: SelectorUnit,
    /// The unit's plural, as a sentence prints it after a count other than one.
    pub plural: String,
}

/// A typed view of one `rules` entry, parsed once.
macro_rules! rule_view {
    ($vis:vis $name:ident, $ty:ty, $key:literal, $doc:literal) => {
        #[doc = $doc]
        ///
        /// # Panics
        ///
        /// The embedded rules do not state it: a defect in this crate, never caller input.
        #[must_use]
        $vis fn $name() -> &'static $ty {
            static VIEW: OnceLock<$ty> = OnceLock::new();
            VIEW.get_or_init(|| {
                serde_json::from_value(rules()[$key].clone()).expect(concat!(
                    "the rules must state `",
                    $key,
                    "`"
                ))
            })
        }
    };
}

rule_view!(
    pub ppt_marks,
    PptMarks,
    "ppt_marks",
    "The marks a presentation's reading prints."
);
rule_view!(
    pub diagram_marks,
    DiagramMarks,
    "diagram_marks",
    "The marks a reading prints for a diagram, whichever family carries it."
);
rule_view!(
    pub ppt_slide_labels,
    PptSlideLabels,
    "ppt_slide_labels",
    "The labels a presentation's reading prints."
);
rule_view!(
    pub pdf_field_kinds,
    PdfFieldKinds,
    "pdf_field_kinds",
    "The word a form list prints for each field kind."
);
rule_view!(
    pub pdf_form_words,
    PdfFormWords,
    "pdf_form_words",
    "The words a form list prints around a field."
);
rule_view!(
    pub(crate) pdf_opacity,
    Span,
    "pdf_opacity",
    "The opacities a drawn mark may be given."
);
rule_view!(
    pub(crate) pdf_point_abs_max,
    f64,
    "pdf_point_abs_max",
    "The magnitude of a PDF position or angle a page operation may state."
);
rule_view!(
    pub(crate) scalar_kinds,
    Vec<String>,
    "scalar_kinds",
    "The JSON kinds a workbook cell or a PDF form value may be."
);
rule_view!(
    pub(crate) chart_kinds,
    Vec<String>,
    "chart_kinds",
    "The classic chart kinds a chart operation may name."
);
rule_view!(
    pub(crate) chart_groupings,
    Vec<String>,
    "chart_groupings",
    "The groupings a chart kind that has one may state."
);
rule_view!(
    pub(crate) pivot_aggregations,
    Vec<String>,
    "pivot_aggregations",
    "The aggregations a pivot value may name."
);
rule_view!(
    pub(crate) pivot_aggregation_xml,
    Vec<[String; 2]>,
    "pivot_aggregation_xml",
    "Each pivot aggregation's request token and the OOXML subtotal value it is written as."
);
rule_view!(
    pub(crate) pivot_cache_version,
    String,
    "pivot_cache_version",
    "The format version a created pivot cache and table state."
);
rule_view!(
    pub(crate) chart_default_cell,
    String,
    "chart_default_cell",
    "The cell a created sheet chart sits at when the request states none."
);
rule_view!(
    pub(crate) chart_default_width_points,
    u64,
    "chart_default_width_points",
    "The width a created chart gets when the request states none."
);
rule_view!(
    pub(crate) chart_default_height_points,
    u64,
    "chart_default_height_points",
    "The height a created chart gets when the request states none."
);
rule_view!(
    pub(crate) chart_default_legend,
    bool,
    "chart_default_legend",
    "Whether a created chart shows a legend when the request states none."
);
rule_view!(
    pub(crate) chart_default_x_fraction,
    f64,
    "chart_default_x_fraction",
    "The left edge a created slide chart gets when the request states none."
);
rule_view!(
    pub(crate) chart_default_y_fraction,
    f64,
    "chart_default_y_fraction",
    "The top edge a created slide chart gets when the request states none."
);
rule_view!(
    pub(crate) chart_default_width_fraction,
    f64,
    "chart_default_width_fraction",
    "The width a created slide chart gets when the request states none."
);
rule_view!(
    pub(crate) chart_default_height_fraction,
    f64,
    "chart_default_height_fraction",
    "The height a created slide chart gets when the request states none."
);
rule_view!(
    pub(crate) chart_name_prefix,
    String,
    "chart_name_prefix",
    "The prefix a chart's generated name takes before its number."
);
rule_view!(
    pub(crate) pivot_default_cell,
    String,
    "pivot_default_cell",
    "The cell a created pivot table sits at when the request states none."
);
rule_view!(
    pub(crate) pivot_name_prefix,
    String,
    "pivot_name_prefix",
    "The prefix a pivot table's generated name takes before its number."
);

// The presentation edit's rules: the bounds, lists and geometry `writing/pptx` reads a request and
// a deck against. The geometry is the created deck's own, so a slide this engine adds is placed by the
// same inches a created deck lays its content out in.
rule_view!(
    pub(crate) pptx_default_size,
    SlideSize,
    "pptx_default_size",
    "The size a created deck gets when the request names none, which every self-placed measurement is drawn on."
);
rule_view!(
    pub pptx_sizes,
    Vec<NamedSlideSize>,
    "pptx_sizes",
    "The sizes a created deck may name, in the order the unknown-size refusal lists them."
);
rule_view!(
    pub(crate) slide_alignments,
    Vec<[String; 2]>,
    "slide_alignments",
    "The words a slide text's alignment may name, and the `algn` value each writes."
);
rule_view!(
    pub(crate) slide_text_size_points,
    Span,
    "slide_text_size_points",
    "The sizes a slide text's formatting may state."
);
rule_view!(
    pub(crate) slide_position_fraction,
    Span,
    "slide_position_fraction",
    "The fractions of a slide a placed shape's position may name."
);
rule_view!(
    pub(crate) slide_size_fraction,
    Span,
    "slide_size_fraction",
    "The fractions of a slide a placed shape's size may name."
);
rule_view!(
    pub(crate) bullets_max,
    u64,
    "bullets_max",
    "The most bullets a slide this engine adds may hold."
);

// The workbook edits' rules: the bounds and lists `writing/xlsx` validates a request against.
rule_view!(
    pub(crate) edits_max,
    u64,
    "edits_max",
    "The most edits one call may carry."
);
rule_view!(
    pub(crate) edit_text_max,
    u64,
    "edit_text_max",
    "The longest text one edit may name."
);
rule_view!(
    pub(crate) format_cells_max,
    u64,
    "format_cells_max",
    "The most cells one `format_cells` target may cover."
);
rule_view!(
    pub(crate) number_format_max,
    u64,
    "number_format_max",
    "The longest number-format code an edit may write."
);
rule_view!(
    pub(crate) font_name_max,
    u64,
    "font_name_max",
    "The longest font name a format may name."
);
rule_view!(
    pub(crate) color_digits,
    u64,
    "color_digits",
    "The number of hex digits a colour is written with."
);
rule_view!(
    pub(crate) sheet_name_max,
    u64,
    "sheet_name_max",
    "The longest sheet name a workbook accepts."
);
rule_view!(
    pub(crate) sheet_row_max,
    u64,
    "sheet_row_max",
    "The most rows a sheet holds."
);
rule_view!(
    pub(crate) sheet_column_max,
    u64,
    "sheet_column_max",
    "The most columns a sheet holds."
);
rule_view!(
    pub(crate) sheet_name_forbidden,
    String,
    "sheet_name_forbidden",
    "The characters a sheet name may not hold."
);
rule_view!(
    pub(crate) image_extensions,
    Vec<String>,
    "image_extensions",
    "The extensions a picture may be embedded under."
);
rule_view!(
    pub(crate) cell_border_sides,
    Vec<String>,
    "cell_border_sides",
    "The sides a cell border names."
);
rule_view!(
    pub(crate) cell_alignments,
    Vec<String>,
    "cell_alignments",
    "The horizontal alignments a cell format names."
);
rule_view!(
    pub(crate) cell_verticals,
    Vec<String>,
    "cell_verticals",
    "The vertical alignments a cell format names."
);
rule_view!(
    pub(crate) cell_font_points,
    Span,
    "cell_font_points",
    "The point sizes a font may be set to."
);
rule_view!(
    pub(crate) column_width_chars,
    Span,
    "column_width_chars",
    "The widths a column may be set to."
);
rule_view!(
    pub(crate) row_height_points,
    Span,
    "row_height_points",
    "The heights a row may be set to."
);
rule_view!(
    pub(crate) dimension_points,
    Span,
    "dimension_points",
    "The sizes a placed picture may be given."
);

rule_view!(
    pub(crate) xlsx_conditional_kinds,
    Vec<String>,
    "xlsx_conditional_kinds",
    "The conditional-format kinds a request may name, in the refusal's own order."
);
rule_view!(
    pub(crate) xlsx_conditional_text_operators,
    Vec<String>,
    "xlsx_conditional_text_operators",
    "The text operators a conditional format may name, in the refusal's own order."
);
rule_view!(
    pub(crate) xlsx_conditional_periods,
    Vec<String>,
    "xlsx_conditional_periods",
    "The date periods a conditional format may name, in the refusal's own order."
);
rule_view!(
    pub(crate) xlsx_conditional_thresholds,
    Vec<[String; 2]>,
    "xlsx_conditional_thresholds",
    "The threshold words a conditional format may name, and the OOXML type each writes."
);
/// The word `allowed` states equal to `raw`, or `None` when the vocabulary does not list it.
#[must_use]
pub(crate) fn canonical_word<'a>(allowed: &'a [String], raw: &str) -> Option<&'a str> {
    allowed.iter().map(String::as_str).find(|word| *word == raw)
}

/// The OOXML threshold type a caller's threshold word names.
#[must_use]
pub(crate) fn xlsx_conditional_threshold(raw: &str) -> Option<&'static str> {
    let pairs: &'static Vec<[String; 2]> = xlsx_conditional_thresholds();
    pairs
        .iter()
        .find(|pair| pair[0] == raw)
        .map(|pair| pair[1].as_str())
}
/// The threshold word an OOXML threshold type names.
#[must_use]
pub(crate) fn xlsx_conditional_threshold_word(ooxml: &str) -> Option<&'static str> {
    let pairs: &'static Vec<[String; 2]> = xlsx_conditional_thresholds();
    pairs
        .iter()
        .find(|pair| pair[1] == ooxml)
        .map(|pair| pair[0].as_str())
}

rule_view!(
    pub(crate) xlsx_comparison_operators,
    Vec<String>,
    "xlsx_comparison_operators",
    "The comparison operators a conditional format or validation may name, in the refusal's own order."
);
rule_view!(
    pub(crate) xlsx_validation_types,
    Vec<String>,
    "xlsx_validation_types",
    "The validation types a request may name, in the refusal's own order."
);
rule_view!(
    pub(crate) xlsx_link_kinds,
    BTreeMap<String, String>,
    "xlsx_link_kinds",
    "The hyperlink kinds a request may name, with the word each is printed as."
);
/// The printed word a hyperlink kind's key names.
///
/// # Panics
///
/// The vocabulary states every link kind; an unknown key is a defect here.
#[must_use]
pub(crate) fn xlsx_link_kind(key: &str) -> &'static str {
    xlsx_link_kinds().get(key).map_or_else(
        || panic!("the vocabulary has no link kind `{key}`"),
        String::as_str,
    )
}
rule_view!(
    pub(crate) xlsx_filter_operators,
    Vec<[String; 2]>,
    "xlsx_filter_operators",
    "The filter operators a criterion may name, and the comparison sign a reading prints."
);
/// The operator's own OOXML word and the comparison sign a reading prints.
#[must_use]
pub(crate) fn xlsx_filter_operator(raw: &str) -> Option<(&'static str, &'static str)> {
    xlsx_filter_operators()
        .iter()
        .map(|pair| (pair[0].as_str(), pair[1].as_str()))
        .find(|(word, _)| *word == raw)
}

rule_view!(
    pub(crate) xlsx_validation_alert_styles,
    Vec<String>,
    "xlsx_validation_alert_styles",
    "The alert styles a validation may name, in the refusal's own order."
);
rule_view!(
    pub(crate) xlsx_conditional_icon_default,
    String,
    "xlsx_conditional_icon_default",
    "The icon-set an icon-set rule states when it names none."
);
rule_view!(
    pub(crate) xlsx_conditional_icon_sets,
    Vec<[String; 2]>,
    "xlsx_conditional_icon_sets",
    "The base icon-set names a conditional format may name, and the icon count each draws."
);
rule_view!(
    pub(crate) xlsx_conditional_icon_sets_extended,
    Vec<[String; 2]>,
    "xlsx_conditional_icon_sets_extended",
    "The icon-set names only the extended spelling states, and the icon count each draws."
);
rule_view!(
    pub(crate) xlsx_conditional_ext_uri,
    String,
    "xlsx_conditional_ext_uri",
    "The extension URI a worksheet's extended conditional-formatting block carries."
);
/// A phrase a workbook edit refusal fills a placeholder with.
#[must_use]
pub(crate) fn xlsx_phrase(key: &str) -> &'static str {
    rules()
        .get("xlsx_phrases")
        .and_then(|phrases| phrases.get(key))
        .and_then(serde_json::Value::as_str)
        .unwrap_or_else(|| panic!("the rules must state the phrase `{key}`"))
}

rule_view!(
    pub(crate) xlsx_format_none,
    String,
    "xlsx_format_none",
    "The OOXML value that states no fill or border style."
);
rule_view!(
    pub(crate) xlsx_percent_suffix,
    String,
    "xlsx_percent_suffix",
    "The sign a reading prints after a top or bottom count stated as a percent."
);
rule_view!(
    pub(crate) xlsx_data_bar_color_default,
    String,
    "xlsx_data_bar_color_default",
    "The colour a written data bar carries when the request names none."
);

// The PDF page actions' rules: the bounds `writing/pdf` validates a request against.
rule_view!(
    pub(crate) degrees_step,
    u64,
    "degrees_step",
    "The step a page rotation must be a multiple of."
);
rule_view!(
    pub(crate) pdf_page_fraction,
    Span,
    "pdf_page_fraction",
    "The fractions of a page a crop area's sides may name."
);
rule_view!(
    pub(crate) pdf_fraction_slack,
    f64,
    "pdf_fraction_slack",
    "The slack a crop area's inside test allows for a fraction a caller computed."
);
rule_view!(
    pub(crate) max_pages_per_request,
    u64,
    "max_pages_per_request",
    "The most pages one call may name."
);

// The Word edits' rules: the bounds and lists `writing/docx` validates a request against.
rule_view!(
    pub(crate) paragraph_alignments,
    Vec<[String; 2]>,
    "paragraph_alignments",
    "The words a paragraph's alignment may name, and the `w:jc` value each writes."
);
rule_view!(
    pub(crate) paragraph_lists,
    Vec<[String; 2]>,
    "paragraph_lists",
    "The list kinds a paragraph may name, and the `w:numFmt` each writes."
);
rule_view!(
    pub(crate) paragraph_indent_points,
    Span,
    "paragraph_indent_points",
    "The point values a paragraph's indents may be set to."
);
rule_view!(
    pub(crate) paragraph_spacing_points,
    Span,
    "paragraph_spacing_points",
    "The point values a paragraph's spacing may be set to."
);
rule_view!(
    pub(crate) paragraph_line_points,
    Span,
    "paragraph_line_points",
    "The point values a paragraph's line spacing may be set to."
);
rule_view!(
    pub(crate) text_size_points,
    Span,
    "text_size_points",
    "The point sizes a run's text may be set to."
);
rule_view!(
    pub(crate) paragraph_level_max,
    u64,
    "paragraph_level_max",
    "The deepest list level a paragraph may be set to."
);
rule_view!(
    pub(crate) table_columns_max,
    u64,
    "table_columns_max",
    "The most columns a table an edit adds may hold."
);
rule_view!(
    pub(crate) heading_levels,
    Vec<u64>,
    "heading_levels",
    "The heading levels a table of contents covers."
);
rule_view!(
    pub(crate) margin_units,
    Vec<MarginUnit>,
    "margin_units",
    "The units a page margin may be stated in, with the twips each unit is worth and whether a sheet's page setup accepts it."
);
rule_view!(
    pub(crate) margin_unit_defaults,
    MarginUnitDefaults,
    "margin_unit_defaults",
    "The unit a Word section and a sheet page setup take when a request names none."
);
rule_view!(
    pub(crate) anchor_horizontal,
    Vec<String>,
    "anchor_horizontal",
    "The things a horizontal anchor may be measured from."
);
rule_view!(
    pub(crate) anchor_vertical,
    Vec<String>,
    "anchor_vertical",
    "The things a vertical anchor may be measured from."
);
rule_view!(
    pub(crate) anchor_wraps,
    Vec<AnchorWrap>,
    "anchor_wraps",
    "The ways text may wrap around a floating picture."
);
rule_view!(
    pub(crate) anchor_wrap_default,
    String,
    "anchor_wrap_default",
    "The wrap a floating picture takes when a request names none."
);
rule_view!(
    pub(crate) anchor_sides,
    Vec<AnchorSide>,
    "anchor_sides",
    "The sides a picture's wrap lets text stand on."
);
rule_view!(
    pub(crate) anchor_side_default,
    String,
    "anchor_side_default",
    "The wrap side a floating picture takes when a request names none."
);
rule_view!(
    pub(crate) anchor_distance_default,
    f64,
    "anchor_distance_default",
    "The distance a floating picture keeps from text on every side when a request names none."
);
rule_view!(
    pub(crate) page_orientations,
    Vec<PageOrientation>,
    "page_orientations",
    "The orientations a page setup may state, with whether each is landscape."
);
rule_view!(
    pub(crate) section_starts,
    Vec<[String; 2]>,
    "section_starts",
    "The words a section's start may name, and the `w:type` value each writes."
);
rule_view!(
    pub(crate) insert_positions,
    Vec<InsertPosition>,
    "insert_positions",
    "The positions an insertion may name relative to its anchor."
);
rule_view!(
    pub(crate) insert_position_default,
    String,
    "insert_position_default",
    "The position an insertion takes when a request names none."
);
rule_view!(
    pub(crate) story_kinds,
    Vec<StoryKindRule>,
    "story_kinds",
    "The words a story selector may name, the part kind each addresses and the article each takes."
);
rule_view!(
    pub(crate) selector_units,
    Vec<SelectorUnitRule>,
    "selector_units",
    "The units a Word edit's change note counts, with each unit's plural."
);

/// Every peripheral part a Word document may carry, in the rules' order.
///
/// # Panics
///
/// The embedded rules do not state them: a defect in this crate, never caller input.
#[must_use]
pub fn docx_peripheral_parts() -> &'static [DocxPeripheralPart] {
    static PARTS: OnceLock<Vec<DocxPeripheralPart>> = OnceLock::new();
    PARTS.get_or_init(|| {
        serde_json::from_value(rules()["docx_peripheral_parts"].clone())
            .expect("the rules must state the peripheral parts an edit leaves alone")
    })
}

/// The metadata fields a PDF's description names, in the rules' order.
#[must_use]
pub fn pdf_metadata_fields() -> &'static [PdfMetadataField] {
    static FIELDS: OnceLock<Vec<PdfMetadataField>> = OnceLock::new();
    FIELDS.get_or_init(|| {
        serde_json::from_value(rules()["pdf_metadata_fields"].clone())
            .expect("the rules must state the metadata fields a description names")
    })
}

/// The metadata fields an Office document's description names, in the rules' order.
#[must_use]
pub fn office_metadata_fields() -> &'static [OfficeMetadataField] {
    static FIELDS: OnceLock<Vec<OfficeMetadataField>> = OnceLock::new();
    FIELDS.get_or_init(|| {
        serde_json::from_value(rules()["office_metadata_fields"].clone())
            .expect("the rules must state the metadata fields an Office description names")
    })
}

/// The request keys an Office document refuses as description fields.
#[must_use]
pub fn office_metadata_refused() -> &'static [String] {
    static REFUSED: OnceLock<Vec<String>> = OnceLock::new();
    REFUSED.get_or_init(|| {
        serde_json::from_value(rules()["office_metadata_refused"].clone())
            .expect("the rules must state the metadata fields an Office document refuses")
    })
}

/// The date form an Office document's description accepts.
#[must_use]
pub fn office_date_format() -> &'static str {
    rules()["office_date_format"]
        .as_str()
        .expect("the rules must state the date form an Office description accepts")
}

/// The marks a Word reading prints, each pattern a valid regular expression.
///
/// # Panics
///
/// The embedded rules do not state them, or a pattern is not a valid regular expression.
#[must_use]
pub fn docx_marks() -> &'static [DocxMark] {
    static MARKS: OnceLock<Vec<DocxMark>> = OnceLock::new();
    MARKS.get_or_init(|| {
        let marks: Vec<DocxMark> = serde_json::from_value(rules()["docx_marks"].clone())
            .expect("the rules must state the marks a Word reading prints");
        for mark in &marks {
            regex::Regex::new(&mark.pattern)
                .expect("a docx mark's pattern must be a valid regular expression");
        }
        marks
    })
}

/// The peripheral part of kind `kind`.
///
/// # Panics
///
/// The embedded rules do not name it: a defect in this crate, never caller input.
#[must_use]
pub fn docx_peripheral_part(kind: &str) -> &'static DocxPeripheralPart {
    docx_peripheral_parts()
        .iter()
        .find(|part| part.kind == kind)
        .unwrap_or_else(|| panic!("the rules do not name the peripheral part `{kind}`"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_template_fills_its_placeholders_in_one_pass() {
        let marks = &vocabulary().marks;
        assert_eq!(marks.format("block_page", &[("n", "3")]), "Page 3:");
        // A value that spells a placeholder is never rewritten by a later one.
        assert_eq!(marks.format("block_page", &[("n", "{n}")]), "Page {n}:");
        // A placeholder with no value stands as it is, which is the template's own rule; a mark is
        // formatted with every value it names, so the rule is not one a caller meets.
        assert_eq!(format_template("Page {n}:", &[]), "Page {n}:");
        assert_eq!(
            marks.format("unshown_line", &[("count", "2"), ("what", "page(s)")]),
            "2 page(s) not shown"
        );
    }

    #[test]
    #[should_panic(expected = "without every value it names")]
    fn a_mark_formatted_without_one_of_its_values_is_a_defect() {
        // The answer is what a caller reads: a sentence that keeps its `{s}` or `{count}` is worse
        // than a panic in a build that can still report it.
        let _ = vocabulary().marks.format("block_page", &[]);
    }
    #[test]
    fn every_reason_the_engine_prints_exists() {
        let marks = &vocabulary().marks;
        for key in [
            REASON_COULD_NOT_BE_PARSED,
            REASON_COULD_NOT_BE_READ,
            REASON_PAGES_COULD_NOT_BE_READ,
            REASON_PASSWORD_PROTECTED,
        ] {
            assert!(!marks.get(key).is_empty(), "mark `{key}`");
        }
    }

    #[test]
    fn a_mark_stated_twice_is_refused() {
        let mut marks = Marks(std::collections::BTreeMap::from([(
            "page".to_string(),
            Mark {
                text: "Page".to_string(),
                printed_by: vec![Producer::Reading],
            },
        )]));
        assert!(
            crate::contained::contain_panics(|| marks.insert(
                "page",
                "Page".to_string(),
                vec![Producer::Reading]
            ))
            .is_err(),
            "a duplicate mark must fail loudly rather than be masked"
        );
    }

    #[test]
    fn every_family_states_its_own_word_and_extension() {
        for family in Family::ALL {
            assert!(family.extensions().contains(&family.as_str()));
            assert_eq!(
                serde_json::to_value(family).expect("a family serialises"),
                serde_json::Value::String(family.as_str().to_string())
            );
        }
    }
}
