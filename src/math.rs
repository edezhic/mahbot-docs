//! One equation's own markup, read once and walked by both halves.
//!
//! A Word equation is Office Math Markup: an `m:oMath` (or an `m:oMathPara` holding several) whose
//! children state a construct — a fraction's numerator and denominator, a base and its script, a
//! radical's degree and radicand, an operator and its limits — rather than the order the characters
//! are read in. [`Element`] is that markup as a tree: a local name, the prefix it was written with,
//! its attributes, the text it holds and its children. The reading half linearises the tree into the
//! form [`linear`] states; the rendering half lays it out (`render::math`). One tree, so the two
//! halves can never disagree about which construct a node is or what it says: the operator a `m:nary`
//! defaults to, a `m:d`'s brackets, a `m:acc`'s accent, a `m:groupChr`'s brace and the property that
//! hides a part are all read through [`Element`].
//!
//! The tree is built iteratively and bounded: past
//! [`math_depth_max`](crate::vocabulary::EngineBounds::math_depth_max) levels or
//! [`math_elements_max`](crate::vocabulary::EngineBounds::math_elements_max) elements the
//! subtree is not built, and the caller is told the equation was cut short. Reading a part cannot
//! exhaust the stack, and a crafted equation cannot exhaust memory. The reading half applies both
//! bounds; the rendering half converts the part's own tree, which the part's element and depth
//! bounds already limit, and lays it out under
//! [`math_depth_max`](crate::vocabulary::EngineBounds::math_depth_max).
//!
//! # The linear form
//!
//! [`linear`] states an equation as what it says, not as its text runs glued together: a numerator
//! over a denominator is `\frac{num}{den}`, a base with its script is `{base}^{sup}`, a radical is
//! `\sqrt[deg]{radicand}`, an operator with its limits is `chr_{sub}^{sup}{operand}`, a delimiter is
//! `\left( … \right)`, a matrix is `\matrix{a & b \cr c & d}`. The document's own characters are
//! escaped so they cannot be mistaken for the form's own marks: `\` is `\\`, `{` is `\{`, `}` is
//! `\}`, `[` is `\[`, `]` is `\]`, `^` is `\^`, `_` is `\_`, `&` is `\&`, the cut mark's own tail is
//! `\…`, and a newline or a tab is a space.
use std::sync::LazyLock;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::support::{Step, append_entity, step};
use crate::vocabulary::vocabulary;

/// The property containers a construct may state: how it is drawn, never what it says.
const PROPERTY_CONTAINERS: &[&str] = &[
    "rPr",
    "fPr",
    "naryPr",
    "dPr",
    "mPr",
    "accPr",
    "barPr",
    "funcPr",
    "eqArrPr",
    "limLowPr",
    "limUppPr",
    "groupChrPr",
    "boxPr",
    "borderBoxPr",
    "phantPr",
    "radPr",
    "sSupPr",
    "sSubPr",
    "sSubSupPr",
    "sPrePr",
    "oMathParaPr",
    "ctrlPr",
];

/// One element of an equation: the prefix it was written with, its local name, its attributes and
/// its children, with the text it holds.
#[derive(Clone, Default)]
pub(crate) struct Element {
    /// The prefix the part spells the element with — `m`, `w`, `a14` — or empty for a walker that
    /// keeps only local names. The layout reads it to tell `m:rPr` from `w:rPr`, which are one local
    /// name.
    pub(crate) prefix: String,
    /// The element's own name, with the prefix removed.
    pub(crate) name: String,
    /// Its attributes, with their prefixes removed.
    pub(crate) attributes: Vec<(String, String)>,
    /// The character data the element holds, entities resolved.
    pub(crate) text: String,
    /// Its children, in order.
    pub(crate) children: Vec<Element>,
}

impl Element {
    /// An attribute's value, by its local name.
    pub(crate) fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// The first child of this local name.
    pub(crate) fn child(&self, name: &str) -> Option<&Element> {
        self.children.iter().find(|child| child.name == name)
    }

    /// Every child of this local name, in order.
    pub(crate) fn children_named<'a>(
        &'a self,
        name: &'a str,
    ) -> impl Iterator<Item = &'a Element> + 'a {
        self.children.iter().filter(move |child| child.name == name)
    }

    /// The first element of this local name anywhere below this one, depth first.
    pub(crate) fn find(&self, name: &str) -> Option<&Element> {
        if self.name == name {
            return Some(self);
        }
        self.children.iter().find_map(|child| child.find(name))
    }

    /// The value of the property `property`'s own child `name`: `m:radPr/m:degHide@m:val` is
    /// `value("radPr", "degHide")`.
    pub(crate) fn value(&self, property: &str, name: &str) -> Option<&str> {
        self.child(property)?.child(name)?.attribute("val")
    }

    /// An element of `name` under `prefix`, holding `attributes`, with nothing in it yet.
    pub(crate) fn with(prefix: String, name: String, attributes: Vec<(String, String)>) -> Self {
        Self {
            prefix,
            name,
            attributes,
            text: String::new(),
            children: Vec::new(),
        }
    }

    /// Whether this is one of [`PROPERTY_CONTAINERS`].
    pub(crate) fn is_property(&self) -> bool {
        PROPERTY_CONTAINERS.contains(&self.name.as_str())
    }

    /// Whether the element states no construct and no character — nothing at all, only how a
    /// construct it does not hold is drawn, or a construct whose own content states nothing. Such an
    /// equation is drawn as nothing rather than counted as one the page could not draw.
    pub(crate) fn states_nothing(&self) -> bool {
        self.text.trim().is_empty()
            && self
                .children
                .iter()
                .all(|child| child.is_property() || child.states_nothing())
    }

    /// Whether a construct's property hides one of its parts: a `m:degHide`, `m:subHide` or
    /// `m:supHide` that is on.
    pub(crate) fn hides(&self, property: &str) -> bool {
        let owner = match property {
            "degHide" => "radPr",
            "subHide" | "supHide" => "naryPr",
            _ => return false,
        };
        on(self
            .child(owner)
            .and_then(|properties| properties.child(property)))
    }

    /// The operator a `m:nary` states, or the integral the markup defaults to.
    pub(crate) fn nary_character(&self) -> &str {
        self.value("naryPr", "chr").unwrap_or("\u{222b}")
    }

    /// The characters a `m:d` states: its opening, its separator and its closing.
    pub(crate) fn delimiters(&self) -> (&str, &str, &str) {
        (
            self.value("dPr", "begChr").unwrap_or("("),
            self.value("dPr", "sepChr").unwrap_or("|"),
            self.value("dPr", "endChr").unwrap_or(")"),
        )
    }

    /// The character a `m:acc` states, or the circumflex the markup defaults to.
    pub(crate) fn accent_character(&self) -> &str {
        self.value("accPr", "chr").unwrap_or("\u{302}")
    }

    /// The character a `m:groupChr` states, or the bottom brace the markup defaults to.
    pub(crate) fn group_character(&self) -> &str {
        self.value("groupChrPr", "chr").unwrap_or("\u{23df}")
    }

    /// Whether a `m:bar` is drawn over its base rather than under it.
    pub(crate) fn bar_over(&self) -> bool {
        self.value("barPr", "pos") != Some("bot")
    }

    /// The kind a `m:f` states, `bar` when it states none.
    pub(crate) fn fraction_type(&self) -> &str {
        self.value("fPr", "type").unwrap_or("bar")
    }

    /// Where a `m:nary` puts its limits, when it states it.
    pub(crate) fn limit_location(&self) -> Option<&str> {
        self.value("naryPr", "limLoc")
    }

    /// Where a display paragraph puts each equation: `m:oMathParaPr/m:jc`, centred when it states
    /// none.
    pub(crate) fn justification(&self) -> Justification {
        match self.value("oMathParaPr", "jc") {
            Some("left") => Justification::Left,
            Some("right") => Justification::Right,
            _ => Justification::Centre,
        }
    }

    /// The element with every name and attribute prefix removed, and the prefix kept beside it.
    pub(crate) fn of_start(event: &BytesStart<'_>) -> Self {
        let qualified = event.name();
        let (prefix, name) = split(qualified.as_ref());
        let attributes = event
            .attributes()
            .with_checks(false)
            .flatten()
            .map(|attribute| {
                let (_, name) = split(attribute.key.as_ref());
                (
                    name.to_owned(),
                    crate::support::value(&attribute).unwrap_or_default(),
                )
            })
            .collect();
        Self::with(prefix.to_owned(), name.to_owned(), attributes)
    }
}

/// Where a display paragraph's own markup puts its equations.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Justification {
    Left,
    Centre,
    Right,
}

/// Whether an OOXML toggle property is on: one that is present and states no value is on, and so is
/// one whose value is anything but off — `<m:degHide/>` and `<w:b/>` are on by their presence, and
/// `m:val="0"`, `"false"` and `"off"` are off. Every toggle the engine reads goes through here, so
/// a valueless property cannot mean one thing in one half and the opposite in the other.
pub(crate) fn on(property: Option<&Element>) -> bool {
    property
        .is_some_and(|property| !matches!(property.attribute("val"), Some("0" | "false" | "off")))
}

/// An element's qualified name as its prefix and its local name; the prefix is empty when the
/// name states none.
pub(crate) fn split(qualified: &str) -> (&str, &str) {
    match qualified.split_once(':') {
        Some((prefix, name)) => (prefix, name),
        None => ("", qualified),
    }
}

/// One equation subtree as it was read, and whether a bound stopped it short.
pub(crate) struct Parsed {
    pub(crate) element: Element,
    /// Whether the tree was cut at its depth or element bound: what the tree holds is what the
    /// caller reads, and the rest was not read.
    pub(crate) cut: bool,
    /// Whether a chunk of the part is not valid UTF-8 and was left out: what the tree holds is what
    /// stands around the hole, and the caller names the part with it.
    pub(crate) lost_chunk: bool,
}

impl Parsed {
    /// A subtree a walker has already read whole: an empty element, which no bound stopped.
    pub(crate) fn whole(element: Element) -> Self {
        Self {
            element,
            cut: false,
            lost_chunk: false,
        }
    }
}

/// Read the element whose start tag the caller has already consumed, through its matching end.
///
/// `None` when the part cannot be read at all. A part cut short inside the equation is not that: the
/// walk ends where the bytes do, as it does everywhere else, and the tree answers what it read. A
/// bound that is reached stops the tree growing but not the walk: the subtree is consumed so the
/// caller's own reader is left after it, and [`Parsed::cut`] says the equation was cut short. A
/// chunk that is not valid UTF-8 is skipped and the walk goes on past it, as everywhere else: the
/// form it held is not the whole equation, and [`Parsed::lost_chunk`] says so.
pub(crate) fn read(
    reader: &mut Reader<&[u8]>,
    start: Element,
    depth_max: usize,
    elements_max: usize,
) -> Option<Parsed> {
    let mut root = start;
    let mut stack: Vec<Element> = Vec::new();
    let mut depth = 0_usize;
    let mut elements = 1_usize;
    let mut cut = false;
    let mut lost_chunk = false;
    let mut buffer = Vec::new();
    loop {
        match step(reader, &mut buffer) {
            Step::Event(Event::Start(event)) => {
                depth += 1;
                if depth <= depth_max && elements < elements_max {
                    elements += 1;
                    stack.push(Element::of_start(&event));
                } else {
                    cut = true;
                }
            }
            Step::Event(Event::Empty(event)) => {
                if depth < depth_max && elements < elements_max {
                    elements += 1;
                    push_child(&mut root, &mut stack, Element::of_start(&event));
                } else {
                    cut = true;
                }
            }
            Step::Event(Event::End(_)) => {
                if depth == 0 {
                    return Some(Parsed {
                        element: root,
                        cut,
                        lost_chunk,
                    });
                }
                depth -= 1;
                if stack.len() > depth
                    && let Some(done) = stack.pop()
                {
                    push_child(&mut root, &mut stack, done);
                }
            }
            Step::Event(Event::Text(event)) => {
                if stack.len() == depth
                    && let Some(open) = stack.last_mut()
                {
                    open.text.push_str(&event.xml10_content());
                }
            }
            Step::Event(Event::GeneralRef(reference)) => {
                if stack.len() == depth
                    && let Some(open) = stack.last_mut()
                {
                    append_entity(&mut open.text, &reference);
                }
            }
            // A part that ends inside the equation is cut short, as it is anywhere else: the
            // constructs still open are closed where the bytes stop, so the equation says what it
            // read, and the caller is told the rest was not there.
            Step::Event(Event::Eof) => {
                while let Some(done) = stack.pop() {
                    push_child(&mut root, &mut stack, done);
                }
                return Some(Parsed {
                    element: root,
                    cut: true,
                    lost_chunk,
                });
            }
            Step::LostChunk => lost_chunk = true,
            Step::Event(_) => {}
            Step::Cut(_) | Step::Malformed(_) => return None,
        }
        buffer.clear();
    }
}

/// Hand a finished element to the one that holds it.
fn push_child(root: &mut Element, stack: &mut [Element], child: Element) {
    match stack.last_mut() {
        Some(open) => open.children.push(child),
        None => root.children.push(child),
    }
}

/// The equations one subtree states: each `m:oMath` of an `m:oMathPara`, the `m:oMath` a wrapper
/// such as the deck's `a14:m` holds, or the element itself.
pub(crate) fn equation_elements(element: &Element) -> Vec<&Element> {
    if let Some(paragraph) = element.find("oMathPara") {
        let found: Vec<&Element> = paragraph.children_named("oMath").collect();
        if !found.is_empty() {
            return found;
        }
    }
    if element.name != "oMath"
        && let Some(math) = element.find("oMath")
    {
        return vec![math];
    }
    vec![element]
}

/// Whether a subtree is a display paragraph rather than an inline equation.
pub(crate) fn display(element: &Element) -> bool {
    element.name == "oMathPara" || element.find("oMathPara").is_some()
}

/// The spacing glyph a combining accent stands for, so an accent drawn over a base is not a mark with
/// nothing to sit on. An accent with no spacing form is used as it stands.
///
/// Both halves read this one table: the renderer draws the glyph it states, and [`words`] states the
/// character a page shows, so the two cannot disagree about what an accent says.
pub(crate) fn spacing(character: &str) -> &str {
    match character {
        "\u{302}" => "\u{2c6}",
        "\u{303}" => "\u{2dc}",
        "\u{304}" => "\u{af}",
        "\u{305}" => "\u{203e}",
        "\u{306}" => "\u{2d8}",
        "\u{307}" => "\u{2d9}",
        "\u{308}" => "\u{a8}",
        "\u{30a}" => "\u{2da}",
        "\u{30c}" => "\u{2c7}",
        "\u{20d6}" => "\u{2190}",
        "\u{20d7}" => "\u{2192}",
        _ => character,
    }
}

/// The mark each equation of `element` prints, in order: `[equation: …]`, or the mark that says the
/// form was cut short. `tree_cut` is the caller's own bound, which cuts every form the tree holds.
pub(crate) fn marks(element: &Element, tree_cut: bool, chars_max: usize) -> Vec<String> {
    let marks = &vocabulary().marks;
    equation_elements(element)
        .into_iter()
        .map(|equation| linear(equation, chars_max))
        .filter(|(linear, _)| !linear.trim().is_empty())
        .map(|(linear, cut)| {
            let key = if cut || tree_cut {
                "equation_cut"
            } else {
                "equation"
            };
            marks.format(key, &[("equation", &linear)])
        })
        .collect()
}

/// What one equation adds to the reading: the entries it prints and whether it is a display equation,
/// whose entries each stand on a line of their own, or an inline one, whose one entry a space
/// separates from a word it follows so the mark never glues to the text. `tail` is the text the mark
/// is printed after; nothing is added for an equation that states nothing.
pub(crate) fn printed(element: &Element, cut: bool, chars_max: usize, tail: &str) -> Printed {
    let display = display(element);
    let marks = marks(element, cut, chars_max);
    if display || marks.is_empty() {
        return Printed {
            display,
            lines: marks,
        };
    }
    let mut mark = marks.join(" ");
    if !tail.is_empty() && !tail.ends_with(char::is_whitespace) {
        mark.insert(0, ' ');
    }
    Printed {
        display,
        lines: vec![mark],
    }
}

/// One equation's entry in the reading, as [`printed`] answers it: whether it is a display equation,
/// and the lines its mark is printed on.
pub(crate) struct Printed {
    pub(crate) display: bool,
    pub(crate) lines: Vec<String>,
}

/// Whether an equation a part states holds `find`: the characters its runs spell, the linear form the
/// reading prints for it, or the mark that form is printed in.
///
/// This is what tells an edit that its find names an equation's own text — which the reading prints
/// as the equation it states and an edit does not address — rather than text the part does not hold.
/// The part is parsed again here, equation by equation, because a find that missed the text the walk
/// reads is asked this only after that miss. A chunk that is not valid UTF-8 costs the equations it
/// stands in and no other, so the walk goes on past it.
pub(crate) fn part_states(xml: &[u8], find: &str) -> bool {
    if find.trim().is_empty() {
        return false;
    }
    let engine = &vocabulary().engine;
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    loop {
        match step(&mut reader, &mut buffer) {
            Step::Event(Event::Start(event))
                if matches!(event.local_name().as_ref(), "oMath" | "oMathPara") =>
            {
                if let Some(parsed) = read(
                    &mut reader,
                    Element::of_start(&event),
                    engine.math_depth_max,
                    engine.math_elements_max,
                ) && states(&parsed.element, find, engine.math_chars_max, parsed.cut)
                {
                    return true;
                }
            }
            Step::Event(Event::Eof) | Step::Cut(_) | Step::Malformed(_) => return false,
            Step::Event(_) | Step::LostChunk => {}
        }
        buffer.clear();
    }
}

/// Whether one equation states `find`, by any of the three forms [`part_states`] reads. Each equation
/// the subtree states is asked on its own: a display paragraph holds several, and a find spanning two
/// of them names no one equation. The mark compared is the one the reading prints for that equation,
/// so a find copied from a cut equation's mark — the form with the ellipsis that says it was cut
/// short, whether the character bound or the tree's own cut it — is answered as the equation's own
/// text too.
fn states(element: &Element, find: &str, chars_max: usize, tree_cut: bool) -> bool {
    equation_elements(element).into_iter().any(|equation| {
        let mut text = String::new();
        texts(equation, &mut text);
        let (linear, cut) = self::linear(equation, chars_max);
        text.contains(find)
            || linear.contains(find)
            || marks(equation, cut || tree_cut, chars_max)
                .iter()
                .any(|mark| mark.contains(find))
    })
}

/// Every character the runs below `element` spell, in document order.
fn texts(element: &Element, out: &mut String) {
    if element.name == "t" {
        out.push_str(&element.text);
    }
    for child in &element.children {
        texts(child, out);
    }
}

/// The linear form of one equation, and whether its own text was cut at the character bound.
///
/// The form is stated in this module's doc: a numerator over a denominator is `\frac{num}{den}`, a
/// base with its script is `{base}^{sup}`, and the document's own `\`, braces and brackets are
/// escaped so they cannot be read as the form's marks.
pub(crate) fn linear(element: &Element, chars_max: usize) -> (String, bool) {
    let mut out = Out::new(chars_max);
    walk(element, &mut out);
    (out.text, out.cut)
}

/// One linear form being built, with the character bound it may reach.
struct Out {
    text: String,
    used: usize,
    limit: usize,
    cut: bool,
}

impl Out {
    fn new(limit: usize) -> Self {
        Self {
            text: String::new(),
            used: 0,
            limit,
            cut: false,
        }
    }

    /// Append `text`, stopping at the bound. Past it the equation is cut, and the caller prints the
    /// mark that says so.
    fn push(&mut self, text: &str) {
        for character in text.chars() {
            self.push_char(character);
        }
    }

    /// Append one character, stopping at the bound.
    fn push_char(&mut self, character: char) {
        if self.cut {
            return;
        }
        if self.used >= self.limit {
            self.cut = true;
            return;
        }
        self.text.push(character);
        self.used += 1;
    }

    /// Append document text, escaped: every character the form states a mark with — a backslash, a
    /// brace, a bracket, a script's `^` or `_`, a matrix's `&`, and the cut mark's own tail — stands
    /// with a backslash before it, so the document's characters are never read as the form's syntax.
    fn document(&mut self, text: &str) {
        let tail = cut_tail();
        for character in text.chars() {
            match character {
                '\\' | '{' | '}' | '[' | ']' | '^' | '_' | '&' => {
                    self.push_char('\\');
                    self.push_char(character);
                }
                '\n' | '\r' | '\t' => self.push_char(' '),
                _ if tail.contains(character) => {
                    self.push_char('\\');
                    self.push_char(character);
                }
                _ => self.push_char(character),
            }
        }
    }
}

/// The text the reading prints after a form it cut short: the cut mark's own tail, which is what the
/// form's escape must protect and what [`forms`] looks for. Read from the vocabulary, so the mark and
/// the escape that protects a document's own tail cannot drift apart.
fn cut_tail() -> &'static str {
    static TAIL: LazyLock<String> = LazyLock::new(|| {
        let marks = &vocabulary().marks;
        let after = |key: &str| {
            marks
                .get(key)
                .split_once("{equation}")
                .unwrap_or_else(|| panic!("the `{key}` mark states {{equation}}"))
                .1
        };
        let cut = after("equation_cut");
        cut.strip_suffix(after("equation"))
            .expect("the cut mark ends with the equation mark's own tail")
            .to_owned()
    });
    TAIL.as_str()
}

/// The characters a linear form states as the equation's own text, in the order it states them: the
/// document's characters and the marks a construct states — an accent, a delimiter, a group character,
/// an operator. The form's own syntax is dropped: its commands, the braces and brackets that hold a
/// group or a radical's degree, and the `^`, `_` and `&` it states a script or a matrix cell with —
/// the document's own stand escaped, so they arrive as the characters they are. A group's close stands
/// as a space, so the content either side of it is not read as one word; and a `\phantom{…}` group's
/// content is drawn as the space it takes rather than as its characters, so it is dropped whole.
///
/// The reading of the form [`linear`] writes, kept beside it so the two cannot disagree about what an
/// equation says: a check that the page draws an equation's words reads them through here rather than
/// deriving the grammar a second time.
#[cfg(any(test, feature = "test-support"))]
#[must_use]
pub fn words(linear: &str) -> String {
    let mut out = String::new();
    let mut characters = linear.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\\' => {
                let mut command = String::new();
                while characters.peek().is_some_and(char::is_ascii_alphabetic) {
                    command.extend(characters.next());
                }
                match command.as_str() {
                    // A phantom draws the space its content takes and never its characters.
                    "phantom" => skip_group(&mut characters),
                    // A doubled backslash is the document's own; the form states no other one.
                    "" => out.extend(characters.next()),
                    _ => {}
                }
            }
            // The form's own braces, brackets and script or cell marks are syntax; a document's are
            // stated escaped. A group's close stands as a space, so the content either side of it is
            // not read as one word, and a radical's degree — `\sqrt[3]{x}` — is drawn apart from what
            // it covers.
            '{' | '^' | '_' | '&' => {}
            '}' | '[' | ']' => out.push(' '),
            // An accent is drawn in its spacing form, which is the character a page shows.
            _ => out.push_str(spacing(&character.to_string())),
        }
    }
    out
}

/// Every equation mark's form in `line`, in order, and whether the mark is the one that says the form
/// was cut short.
///
/// The mark's own text is read from the vocabulary and the form's own syntax is honoured: `\`
/// protects the character after it, and a bracketed degree — `\sqrt[3]{x}` — is part of the form
/// rather than the end of it, since the document's own brackets are stated escaped. A document's own
/// tail is escaped where the reading's is not.
#[cfg(any(test, feature = "test-support"))]
#[must_use]
pub fn forms(line: &str) -> Vec<(&str, bool)> {
    let marks = &vocabulary().marks;
    let Some((open, close)) = marks.get("equation").split_once("{equation}") else {
        return Vec::new();
    };
    let mut forms = Vec::new();
    let mut rest = line;
    while let Some(at) = rest.find(open) {
        let after = &rest[at + open.len()..];
        let mut end = None;
        let mut brackets = 0_usize;
        let mut escaped = false;
        for (index, character) in after.char_indices() {
            if escaped {
                escaped = false;
                continue;
            }
            match character {
                '\\' => escaped = true,
                '[' => brackets += 1,
                ']' if brackets > 0 => brackets -= 1,
                ']' if after[index..].starts_with(close) => {
                    end = Some(index);
                    break;
                }
                _ => {}
            }
        }
        let Some(end) = end else { break };
        let form = &after[..end];
        forms.push((form, cut_short(form, cut_tail())));
        rest = &after[end + close.len()..];
    }
    forms
}

/// Whether `form` ends with the cut mark's tail as the mark states it: a document's own tail is
/// escaped, so an odd number of backslashes before it protects it and an even number leaves it as the
/// reading's.
#[cfg(any(test, feature = "test-support"))]
fn cut_short(form: &str, tail: &str) -> bool {
    if tail.is_empty() {
        return false;
    }
    let Some(rest) = form.strip_suffix(tail) else {
        return false;
    };
    rest.chars()
        .rev()
        .take_while(|character| *character == '\\')
        .count()
        .is_multiple_of(2)
}

/// Skip one braced group, the way the form states a construct's argument, escapes and all.
#[cfg(any(test, feature = "test-support"))]
fn skip_group(characters: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    let mut depth = 0_usize;
    let mut escaped = false;
    for next in characters.by_ref() {
        if escaped {
            escaped = false;
            continue;
        }
        match next {
            '\\' => escaped = true,
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    break;
                }
            }
            _ => {}
        }
    }
}

/// Walk one element into its linear form.
#[expect(
    clippy::too_many_lines,
    reason = "one walk over every construct the markup states, each one beside the element it is"
)]
fn walk(element: &Element, out: &mut Out) {
    match element.name.as_str() {
        // A run's text is the equation's own characters; its properties say how it is drawn, not
        // what it says.
        "r" => {
            for child in element.children_named("t") {
                out.document(&child.text);
            }
        }
        "t" => out.document(&element.text),
        "f" => {
            out.push("\\frac");
            braces(element.child("num"), out);
            braces(element.child("den"), out);
        }
        "sSup" => {
            braces(element.child("e"), out);
            out.push("^");
            braces(element.child("sup"), out);
        }
        "sSub" => {
            braces(element.child("e"), out);
            out.push("_");
            braces(element.child("sub"), out);
        }
        "sSubSup" => {
            braces(element.child("e"), out);
            out.push("_");
            braces(element.child("sub"), out);
            out.push("^");
            braces(element.child("sup"), out);
        }
        "sPre" => {
            out.push("{}");
            out.push("_");
            braces(element.child("sub"), out);
            out.push("^");
            braces(element.child("sup"), out);
            braces(element.child("e"), out);
        }
        "rad" => {
            out.push("\\sqrt");
            if !element.hides("degHide") && element.child("deg").is_some() {
                out.push("[");
                children(element.child("deg"), out);
                out.push("]");
            }
            braces(element.child("e"), out);
        }
        "nary" => {
            out.document(element.nary_character());
            if !element.hides("subHide") && element.child("sub").is_some() {
                out.push("_");
                braces(element.child("sub"), out);
            }
            if !element.hides("supHide") && element.child("sup").is_some() {
                out.push("^");
                braces(element.child("sup"), out);
            }
            braces(element.child("e"), out);
        }
        "d" => {
            let (begin, separator, end) = element.delimiters();
            out.push("\\left");
            out.document(if begin.is_empty() { "." } else { begin });
            let mut first = true;
            for item in element.children_named("e") {
                if !first {
                    out.document(separator);
                }
                first = false;
                children(Some(item), out);
            }
            out.push("\\right");
            out.document(if end.is_empty() { "." } else { end });
        }
        "m" => {
            out.push("\\matrix");
            let mut rows = Vec::new();
            for row in element.children_named("mr") {
                let mut cells = Out::new(out.limit);
                let mut first = true;
                for cell in row.children_named("e") {
                    if !first {
                        cells.push(" & ");
                    }
                    first = false;
                    children(Some(cell), &mut cells);
                }
                rows.push(cells.text);
            }
            out.push("{");
            out.push(&rows.join(" \\cr "));
            out.push("}");
        }
        "acc" => {
            let accent = element.accent_character();
            out.push("\\accent{");
            out.document(accent);
            out.push("}");
            braces(element.child("e"), out);
        }
        "bar" => {
            let over = element.bar_over();
            out.push(if over { "\\overline" } else { "\\underline" });
            braces(element.child("e"), out);
        }
        "func" => {
            out.push("\\func");
            braces(element.child("fName"), out);
            braces(element.child("e"), out);
        }
        "eqArr" => {
            out.push("\\eqarray{");
            let mut first = true;
            for line in element.children_named("e") {
                if !first {
                    out.push(" \\cr ");
                }
                first = false;
                children(Some(line), out);
            }
            out.push("}");
        }
        "limLow" => {
            out.push("\\underset");
            braces(element.child("lim"), out);
            braces(element.child("e"), out);
        }
        "limUpp" => {
            out.push("\\overset");
            braces(element.child("lim"), out);
            braces(element.child("e"), out);
        }
        "groupChr" => {
            let character = element.group_character();
            out.push("\\group{");
            out.document(character);
            out.push("}");
            braces(element.child("e"), out);
        }
        "box" => {
            out.push("\\box");
            braces(element.child("e"), out);
        }
        "borderBox" => {
            out.push("\\boxed");
            braces(element.child("e"), out);
        }
        "phant" => {
            out.push("\\phantom");
            braces(element.child("e"), out);
        }
        _ if element.is_property() => {}
        // Anything else is a container this walk does not know: its children are the equation's
        // content, so they are read in order and nothing is lost.
        _ => children(Some(element), out),
    }
}

/// Every child of `element`, in order.
fn children(element: Option<&Element>, out: &mut Out) {
    if let Some(element) = element {
        for child in &element.children {
            walk(child, out);
        }
    }
}

/// `element`'s content in braces, which is how every construct of the form states an argument.
fn braces(element: Option<&Element>, out: &mut Out) {
    out.push("{");
    children(element, out);
    out.push("}");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The character bound the tests read their linear forms under.
    const LIMIT: usize = 4000;

    /// The subtree `markup` states, and whether the markup ended before the subtree did.
    fn parsed(markup: &str) -> Parsed {
        let mut reader = Reader::from_str(markup);
        reader.config_mut().trim_text(false);
        let start = loop {
            match reader.read_event().expect("an element") {
                Event::Start(event) => break Element::of_start(&event),
                Event::Eof => panic!("no element"),
                _ => {}
            }
        };
        read(
            &mut reader,
            start,
            crate::vocabulary::vocabulary().engine.math_depth_max,
            crate::vocabulary::vocabulary().engine.math_elements_max,
        )
        .expect("a subtree")
    }

    fn element(markup: &str) -> Element {
        parsed(markup).element
    }

    #[test]
    fn a_fraction_is_a_numerator_over_a_denominator() {
        let math = element(
            "<m:oMath><m:f><m:num><m:r><m:t>a+b</m:t></m:r></m:num><m:den><m:r><m:t>2</m:t></m:r></m:den></m:f></m:oMath>",
        );
        assert_eq!(linear(&math, LIMIT).0, "\\frac{a+b}{2}");
    }

    #[test]
    fn a_script_is_a_base_with_its_script() {
        let math = element(
            "<m:oMath><m:sSup><m:e><m:r><m:t>x</m:t></m:r></m:e><m:sup><m:r><m:t>2</m:t></m:r></m:sup></m:sSup></m:oMath>",
        );
        assert_eq!(linear(&math, LIMIT).0, "{x}^{2}");
    }

    #[test]
    fn a_radical_is_a_square_root_over_what_it_covers() {
        let math = element(
            "<m:oMath><m:rad><m:radPr><m:degHide m:val=\"1\"/></m:radPr><m:deg/><m:e><m:r><m:t>x+1</m:t></m:r></m:e></m:rad></m:oMath>",
        );
        assert_eq!(linear(&math, LIMIT).0, "\\sqrt{x+1}");
    }

    #[test]
    fn an_operator_carries_its_limits() {
        let math = element(
            "<m:oMath><m:nary><m:naryPr><m:chr m:val=\"\u{2211}\"/></m:naryPr><m:sub><m:r><m:t>i=1</m:t></m:r></m:sub><m:sup><m:r><m:t>n</m:t></m:r></m:sup><m:e><m:r><m:t>i</m:t></m:r></m:e></m:nary></m:oMath>",
        );
        assert_eq!(linear(&math, LIMIT).0, "\u{2211}_{i=1}^{n}{i}");
    }

    #[test]
    fn the_documents_own_brackets_and_braces_are_escaped() {
        let math = element("<m:oMath><m:r><m:t>a{b}[c]\\d</m:t></m:r></m:oMath>");
        assert_eq!(linear(&math, LIMIT).0, "a\\{b\\}\\[c\\]\\\\d");
    }

    #[test]
    fn the_forms_own_syntax_is_escaped_in_the_documents_text() {
        // A document that states the form's own marks literally says what it says: `2^10` is not a
        // superscript, `A&B` is not two matrix cells, and an equation that ends in the cut mark's tail
        // was not cut short.
        let math = element("<m:oMath><m:r><m:t>2^10 A&amp;B x… a_b</m:t></m:r></m:oMath>");
        let (linear, cut) = linear(&math, LIMIT);
        assert!(!cut, "the equation states fewer characters than the bound");
        assert_eq!(linear, "2\\^10 A\\&B x\\… a\\_b");
        // The form says the same words a page draws.
        assert_eq!(words(&linear), "2^10 A&B x… a_b");
        // A mark whose form ends in an escaped tail is not the mark that says the form was cut.
        let marks = &vocabulary().marks;
        let whole = marks.format("equation", &[("equation", linear.as_str())]);
        assert_eq!(forms(&whole), vec![(linear.as_str(), false)]);
    }

    #[test]
    fn a_display_paragraph_states_one_equation_per_line() {
        let math = element(
            "<m:oMathPara><m:oMath><m:r><m:t>a</m:t></m:r></m:oMath><m:oMath><m:r><m:t>b</m:t></m:r></m:oMath></m:oMathPara>",
        );
        let equations: Vec<&Element> = equation_elements(&math);
        assert_eq!(equations.len(), 2);
        assert_eq!(linear(equations[0], LIMIT).0, "a");
        assert_eq!(linear(equations[1], LIMIT).0, "b");
    }

    #[test]
    fn a_matrix_states_its_rows_and_cells() {
        let math = element(
            "<m:oMath><m:m><m:mr><m:e><m:r><m:t>1</m:t></m:r></m:e><m:e><m:r><m:t>0</m:t></m:r></m:e></m:mr><m:mr><m:e><m:r><m:t>0</m:t></m:r></m:e><m:e><m:r><m:t>1</m:t></m:r></m:e></m:mr></m:m></m:oMath>",
        );
        assert_eq!(linear(&math, LIMIT).0, "\\matrix{1 & 0 \\cr 0 & 1}");
    }

    #[test]
    fn an_equation_past_the_character_bound_is_cut_short() {
        let text = "a".repeat(LIMIT + 1);
        let math = element(&format!("<m:oMath><m:r><m:t>{text}</m:t></m:r></m:oMath>"));
        let (linear, cut) = linear(&math, LIMIT);
        assert!(cut);
        assert_eq!(linear.chars().count(), LIMIT);
    }

    #[test]
    fn a_part_that_ends_inside_an_equation_answers_what_it_read() {
        let whole = parsed("<m:oMath><m:r><m:t>a</m:t></m:r>");
        assert!(whole.cut, "the part ended before the equation did");
        assert_eq!(linear(&whole.element, LIMIT).0, "a");
        // A construct still open where the bytes stop is closed there, so the characters it already
        // read are part of what the equation says.
        let fraction = parsed("<m:oMath><m:f><m:num><m:r><m:t>b</m:t></m:r></m:num>");
        assert!(fraction.cut, "the part ended inside the fraction");
        assert_eq!(linear(&fraction.element, LIMIT).0, "\\frac{b}{}");
    }

    #[test]
    fn an_equation_holding_a_hole_answers_the_runs_around_it() {
        // A chunk that is not valid UTF-8 costs the run it sits in and no other, and it is a hole
        // rather than a cut: the caller names the part, not an equation that was shortened.
        let markup =
            b"<m:oMath><m:r><m:t>Kept</m:t></m:r><m:r><m:t>bad \xff</m:t></m:r><m:r><m:t>words</m:t></m:r></m:oMath>";
        let mut reader = Reader::from_reader(&markup[..]);
        reader.config_mut().trim_text(false);
        let start = loop {
            match reader.read_event().expect("an element") {
                Event::Start(event) => break Element::of_start(&event),
                Event::Eof => panic!("no element"),
                _ => {}
            }
        };
        let parsed = read(
            &mut reader,
            start,
            crate::vocabulary::vocabulary().engine.math_depth_max,
            crate::vocabulary::vocabulary().engine.math_elements_max,
        )
        .expect("a subtree");
        assert!(parsed.lost_chunk, "the equation names its hole");
        assert!(!parsed.cut, "a hole is not a cut");
        let (linear, _) = linear(&parsed.element, LIMIT);
        assert_eq!(linear, "Keptwords", "the runs around the hole");
    }

    #[test]
    fn a_hide_property_that_states_no_value_hides_its_part() {
        let math = element(
            "<m:oMath><m:rad><m:radPr><m:degHide/></m:radPr><m:deg><m:r><m:t>3</m:t></m:r></m:deg><m:e><m:r><m:t>x</m:t></m:r></m:e></m:rad></m:oMath>",
        );
        assert_eq!(linear(&math, LIMIT).0, "\\sqrt{x}");
    }

    #[test]
    fn a_form_states_the_words_a_page_draws() {
        // The form's own commands are syntax, a group's close separates the content either side of
        // it, a phantom's content is drawn as the space it takes, and a doubled backslash is the
        // document's own.
        assert_eq!(words("\\frac{a+b}{2}").trim_end(), "a+b 2");
        assert_eq!(words("\\phantom{xy}z"), "z");
        assert_eq!(words("\\phantom{\\{}y"), "y");
        assert_eq!(words("\\\\"), "\\");
        assert_eq!(words("\\left(x\\right)"), "(x)");
        // A radical's degree is drawn apart from what the radical covers, so it is not one word with
        // it; a document's own brackets are stated escaped and stand as the characters they are.
        assert_eq!(words("\\sqrt[3]{d}").trim(), "3 d");
        assert_eq!(words("\\left\\[x\\right\\]").trim_end(), "[x]");
        // The form's own script and cell marks are syntax; a document's `^`, `_` or `&` stands
        // escaped and is the character a page draws.
        assert_eq!(
            words("{x}^{2}").split_whitespace().collect::<Vec<_>>(),
            ["x", "2"]
        );
        assert_eq!(
            words("\\matrix{a & b}")
                .split_whitespace()
                .collect::<Vec<_>>(),
            ["a", "b"]
        );
        assert_eq!(words(r"a\^b").trim(), "a^b");
    }

    #[test]
    fn a_mark_is_read_with_its_escape_and_its_cut() {
        let marks = &vocabulary().marks;
        // A form's own bracket is escaped, so the mark does not end at it.
        let line = format!(
            "before {} after",
            marks.format("equation", &[("equation", r"a\[b\]c")])
        );
        assert_eq!(forms(&line), vec![(r"a\[b\]c", false)]);
        // The form's own brackets — a radical's degree — stand inside the mark rather than closing
        // it, so what follows the degree is read too.
        let degree = marks.format("equation", &[("equation", r"\sqrt[3]{b}")]);
        assert_eq!(forms(&degree), vec![(r"\sqrt[3]{b}", false)]);
        // A form the reading cut short is printed with the cut mark's tail and read as cut.
        let cut = marks.format("equation_cut", &[("equation", r"\frac{a}{b}")]);
        assert_eq!(forms(&cut), vec![(r"\frac{a}{b}…", true)]);
    }

    #[test]
    fn an_equation_states_the_text_the_reading_prints_for_it() {
        let part = concat!(
            r#"<w:p><m:oMath><m:f><m:num><m:r><m:t>a+b</m:t></m:r></m:num>"#,
            r#"<m:den><m:r><m:t>2</m:t></m:r></m:den></m:f></m:oMath></w:p>"#,
        );
        assert!(part_states(part.as_bytes(), "a+b"), "the runs' characters");
        assert!(
            part_states(part.as_bytes(), "\\frac{a+b}{2}"),
            "the linear form"
        );
        assert!(
            part_states(part.as_bytes(), "[equation: "),
            "the mark the form is printed in"
        );
        assert!(!part_states(part.as_bytes(), "elsewhere"));
        // Two equations side by side state no one equation's text between them.
        let pair = concat!(
            r#"<w:p><m:oMath><m:r><m:t>a</m:t></m:r></m:oMath>"#,
            r#"<m:oMath><m:r><m:t>b</m:t></m:r></m:oMath></w:p>"#,
        );
        assert!(!part_states(pair.as_bytes(), "ab"));
        // A display paragraph holds its equations in one element, and each is asked on its own: a
        // find spanning two of them names no one equation.
        let display = concat!(
            r#"<w:p><m:oMathPara><m:oMath><m:r><m:t>a</m:t></m:r></m:oMath>"#,
            r#"<m:oMath><m:r><m:t>b</m:t></m:r></m:oMath></m:oMathPara></w:p>"#,
        );
        assert!(!part_states(display.as_bytes(), "ab"));
        assert!(part_states(display.as_bytes(), "a"));
        assert!(part_states(display.as_bytes(), "b"));
        // A find of nothing is not an equation's text, however many equations the part holds.
        assert!(!part_states(part.as_bytes(), "  "));
    }

    #[test]
    fn a_display_paragraph_states_each_equation_its_own_mark() {
        let paragraph = element(concat!(
            "<m:oMathPara><m:oMath><m:r><m:t>a</m:t></m:r></m:oMath>",
            "<m:oMath><m:r><m:t>bbbb</m:t></m:r></m:oMath></m:oMathPara>",
        ));
        // The second equation is cut at the bound and the first is not: the mark the reading prints
        // for the first is the one a find is answered with, not the paragraph's own cut mark.
        let first = marks(&paragraph, false, 2)
            .first()
            .cloned()
            .expect("a mark");
        assert!(!first.contains('\u{2026}'), "the first equation is whole");
        assert!(
            states(&paragraph, &first, 2, false),
            "the first equation's own mark: {first}"
        );
    }

    #[test]
    fn an_equation_cut_short_states_the_mark_that_says_so() {
        // The reading prints a cut equation's form with the mark that says it was cut, and an agent
        // copying that mark back into a find is answered as the equation's own text rather than as
        // text the part does not hold.
        let math = element("<m:oMath><m:r><m:t>a long run of characters</m:t></m:r></m:oMath>");
        let mark = marks(&math, false, 5);
        assert_eq!(mark.len(), 1, "one equation, one mark");
        assert!(
            states(&math, &mark[0], 5, false),
            "the cut mark the reading printed: {:?}",
            mark[0]
        );
    }
}
