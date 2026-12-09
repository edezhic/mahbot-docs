//! Rendering a postparsed part: plain values, sections that render once or once per item of a
//! list, raw XML, line breaks, and the repair the reference applies to an empty table, row or cell.

use std::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::content::{self, Config};
use super::errors;
use super::parts::{self, Kind, Part, Placeholder, Position};
use super::{CONTINUOUS_TYPE, Filling, HEADER_FOOTER_REFS};
use crate::support::{escaped_x_string, one_line, unescaped_x_string, unrepresentable};
use crate::vocabulary::Family;
use crate::writing::{code_unit, interpolated, xml};

/// The state one part's render carries: the run whose properties a line break repeats, the section
/// properties a next-page section needs, the frame a presentation table is drawn in, and the
/// failures the render collected.
pub(super) struct State<'a> {
    pub config: &'static Config,
    pub linebreaks: bool,
    pub recorded_run: String,
    pub record_run: bool,
    pub sects: &'a [Vec<Part>],
    pub content_type: &'a str,
    /// The failures this part's render collected, in the order the reference collects them.
    pub errors: errors::Errors,
    /// Whether the stream is inside a `p:xfrm`, and where the last `a:ext` it drew stands in the
    /// part's output: the frame holding a repeated table row grows by the rows a copy adds.
    in_xfrm: bool,
    last_ext: Option<usize>,
    /// The highest `a16:rowId` the part has drawn so far: every row a copy after the first draws is
    /// numbered past it, so a copy's rows stay clear of every row drawn before the copy whatever ids
    /// the sample stated. A row drawn after them keeps the id it states, so it can still meet a
    /// copy's, as the reference answers too.
    row_id_max: Option<i64>,
    /// How many section bodies the walk is inside. Only an extent drawn outside every body is the
    /// frame a repeated row is drawn in, so an `a:ext` a body states — a chart's or an OLE object's
    /// own — never displaces it.
    bodies: usize,
    /// How many presentation tables the walk is inside: a section whose rows are rows of the
    /// outermost one grows the frame, and a table a cell draws grows none.
    tables: usize,
}

impl<'a> State<'a> {
    pub fn new(
        config: &'static Config,
        linebreaks: bool,
        sects: &'a [Vec<Part>],
        content_type: &'a str,
    ) -> Self {
        Self {
            config,
            linebreaks,
            recorded_run: String::new(),
            record_run: false,
            sects,
            content_type,
            errors: errors::Errors::default(),
            in_xfrm: false,
            last_ext: None,
            row_id_max: None,
            bodies: 0,
            tables: 0,
        }
    }
}

/// The scopes a fill reads names from, outermost first: the request's `values`, and one more for
/// every section copy that gives its body a scope of its own.
///
/// The reference asks the innermost scope for a name first and the enclosing ones in turn, and only
/// a scope that answers null or nothing passes the question on, so a name a copy does not provide is
/// read from the scope around it. `null` and an absent value fault before this at the root, so the
/// root scope is always there.
pub(super) struct Scope<'a> {
    frames: Vec<Frame<'a>>,
    /// The sections rendered so far, so a gap is attributed to the section it happened in: two
    /// loops of one name each report their own copies.
    sections: u64,
}

/// One scope: a value, the name its own members are reported under, and the copy of a section it is.
struct Frame<'a> {
    value: &'a Value,
    /// The repeating section this scope is: `orders[1]` for a list item, `orders` for a map, empty
    /// at the root.
    path: String,
    /// The same path with the item's index left out: `orders[]`, or `orders` for a map.
    pattern: String,
    /// The section the scope is a copy of, and the copy's number in it.
    site: Site,
}

/// Where a name was missing: the section, the copy's number in it, and how many copies it renders.
#[derive(Clone, Copy)]
pub(super) struct Site {
    pub section: u64,
    pub index: usize,
    pub copies: usize,
}

/// The scope one section copy renders in: the value the copy reads its own names from, the item's
/// number when the section repeats over a list — `None` for a map, which renders once — and the
/// section the copy belongs to.
#[derive(Clone, Copy)]
pub(super) struct Enter<'a> {
    value: &'a Value,
    index: Option<usize>,
    section: u64,
    copies: usize,
}

impl<'a> Scope<'a> {
    pub fn new(value: &'a Value) -> Self {
        Self {
            frames: vec![Frame {
                value,
                path: String::new(),
                pattern: String::new(),
                site: Site {
                    section: 0,
                    index: 0,
                    copies: 1,
                },
            }],
            sections: 0,
        }
    }

    /// The number of the next section, which its copies are attributed to.
    fn next_section(&mut self) -> u64 {
        self.sections += 1;
        self.sections
    }

    /// Push the scope a section copy renders in, reporting its names under `name`.
    fn push(&mut self, enter: Enter<'a>, name: &str) {
        let outer = self.current();
        let step = enter.index;
        let suffix = step.map_or_else(String::new, |index| format!("[{index}]"));
        let path = extend(&outer.path, name, &suffix);
        let pattern = extend(&outer.pattern, name, if step.is_some() { "[]" } else { "" });
        self.frames.push(Frame {
            value: enter.value,
            path,
            pattern,
            site: Site {
                section: enter.section,
                index: step.unwrap_or(0),
                copies: enter.copies,
            },
        });
    }

    /// Pop the innermost scope.
    fn pop(&mut self) {
        self.frames.pop();
    }

    /// Whether a scope was pushed for an item past the first, which makes every copy inside it a
    /// copy after the first too.
    fn not_first(&self) -> bool {
        self.frames.iter().any(|frame| frame.site.index != 0)
    }

    /// The innermost scope, which is always there: the root scope is pushed when the fill starts and
    /// only a copy pushes and pops its own.
    fn current(&self) -> &Frame<'a> {
        self.frames
            .last()
            .expect("the root scope is always present")
    }

    /// `name` as an answer reports it: the repeating sections it sits in, then the name.
    pub(super) fn name_of(&self, name: &str) -> String {
        self.report(name, false)
    }

    /// `name_of` with every item index left out, which the gaps of one name are grouped by.
    pub(super) fn pattern_of(&self, name: &str) -> String {
        self.report(name, true)
    }

    fn report(&self, name: &str, pattern: bool) -> String {
        let frame = self.current();
        let outer = if pattern { &frame.pattern } else { &frame.path };
        if name != "." {
            return extend(outer, name, "");
        }
        // `{.}` at the root names the request's own `values` map, which is what the answer calls it.
        if outer.is_empty() {
            ROOT_SCOPE.to_string()
        } else {
            outer.clone()
        }
    }

    /// The value `name` names, as the reference's own lookup finds it: the innermost scope that
    /// answers, with an object's member borrowed and a string's code unit or an array's length
    /// computed here.
    pub(super) fn get(&self, name: &str) -> Option<Cow<'a, Value>> {
        self.frames
            .iter()
            .rev()
            .find_map(|frame| member(frame.value, name).filter(|found| !found.is_null()))
    }

    /// Where the innermost scope stands: the section it is a copy of, and the copy's number.
    fn site(&self) -> Site {
        self.current().site
    }

    /// The scope itself, which `{.}` names.
    fn whole(&self) -> &'a Value {
        self.current().value
    }
}

/// The name the answer reports the root scope under, which `{.}` at the root names: the request's
/// own `values` map.
const ROOT_SCOPE: &str = "values";

/// `name` under `outer`, then `suffix` — the item's `[3]`, or a pattern's `[]`. A name the template
/// states is flattened here, where it becomes the text of an answer line, so no name a document
/// holds can add a line the engine did not write.
fn extend(outer: &str, name: &str, suffix: &str) -> String {
    let name = one_line(name.to_owned());
    if outer.is_empty() {
        format!("{name}{suffix}")
    } else {
        format!("{outer}.{name}{suffix}")
    }
}

/// One scope's own answer for a name, as an own-property read finds it: an object's member is
/// borrowed, a string's code unit and an array's element or `length` are computed, and a number, a
/// boolean or null answers `None` — such a value provides no names of its own, so the enclosing
/// scope is asked instead.
fn member<'a>(value: &'a Value, name: &str) -> Option<Cow<'a, Value>> {
    match value {
        Value::Object(map) => map.get(name).map(Cow::Borrowed),
        Value::String(text) => string_member(text, name),
        Value::Array(items) => array_member(items, name),
        Value::Number(_) | Value::Bool(_) | Value::Null => None,
    }
}

/// A canonical array index: JavaScript reads `"1"` as an index but `"01"` as a plain name.
fn index_of(name: &str) -> Option<usize> {
    let index: usize = name.parse().ok()?;
    (index.to_string() == name).then_some(index)
}

/// A string's own members: its UTF-16 code units by index and its `length`.
///
/// An index that lands on half a surrogate pair is lossy: JavaScript yields the lone code unit, and
/// a Rust string cannot hold one, so it becomes U+FFFD — the same limit `errors::first_characters`
/// records for a quoted context.
fn string_member<'a>(text: &'a str, name: &str) -> Option<Cow<'a, Value>> {
    if name == "length" {
        return Some(Cow::Owned(Value::from(text.encode_utf16().count())));
    }
    let unit = text.encode_utf16().nth(index_of(name)?)?;
    Some(Cow::Owned(code_unit(unit)))
}

/// An array's own members: its elements by index and its `length`.
fn array_member<'a>(items: &'a [Value], name: &str) -> Option<Cow<'a, Value>> {
    if name == "length" {
        return Some(Cow::Owned(Value::from(items.len())));
    }
    items.get(index_of(name)?).map(Cow::Borrowed)
}

/// Render one postparsed part into the strings the part's text is joined from.
pub(super) fn render(
    parts: &mut [Part],
    scope: &mut Scope<'_>,
    state: &mut State<'_>,
    answer: &mut Filling,
    out: &mut Vec<String>,
) {
    for part in parts {
        // The values asked for more than a bound allows: the run is refused, so the rest of the
        // part is not walked.
        if answer.failure.is_some() {
            return;
        }
        if state.linebreaks {
            record_runs(part, state);
        }
        match part {
            Part::Tag(tag) => {
                track_frame(tag, out.len(), state);
                track_row_id(tag, state);
                track_table(tag, state);
                out.push(tag.value.clone());
            }
            Part::Text { value, .. } => out.push(value.clone()),
            Part::Placeholder(placeholder) => {
                render_placeholder(placeholder, scope, state, answer, out);
            }
        }
    }
}

/// Note the frame a presentation table is drawn in: the reference grows the `a:ext` inside a
/// `p:xfrm` by the height of the rows a section repeats. The extent the fill grows is one the
/// graphic frame holding the table states, outside every section body: a frame that states none is
/// never grown in place of an earlier shape's, an `a:ext` that states a `uri` is a namespace
/// extension rather than the frame's extent, and an extent inside a body — a chart's or an OLE
/// object's own — never displaces it. All three are deliberate divergences, since the reference
/// grows whichever `a:ext` it last saw inside a `p:xfrm`, even a nested shape's own inside the
/// repeated body.
fn track_frame(tag: &parts::Tag, index: usize, state: &mut State<'_>) {
    // A graphic frame is the only shape that states a `p:xfrm`, and the extent the fill grows
    // belongs to the frame holding the repeated table: a frame that starts outside every body drops
    // the one before it.
    if tag.name == "p:graphicFrame" && tag.position == Position::Start && state.bodies == 0 {
        state.last_ext = None;
    }
    if tag.name == "p:xfrm" {
        state.in_xfrm = tag.position == Position::Start;
    }
    if tag.name == "a:ext"
        && state.in_xfrm
        && state.bodies == 0
        && xml::attribute_value(&tag.value, "uri").is_none()
    {
        state.last_ext = Some(index);
    }
}

/// Note the highest row id the part has drawn: a row a copy after the first draws is numbered past
/// every id drawn before it.
fn track_row_id(tag: &parts::Tag, state: &mut State<'_>) {
    if tag.name != "a16:rowId" {
        return;
    }
    if let Some(id) = xml::attribute_value(&tag.value, "val").and_then(|value| value.parse().ok()) {
        state.row_id_max = Some(state.row_id_max.map_or(id, |max: i64| max.max(id)));
    }
}

/// Note how deep in presentation tables the walk is, so a section knows whether the rows it repeats
/// are rows of the outermost table — the one whose frame the fill grows — or of a table a cell draws.
fn track_table(tag: &parts::Tag, state: &mut State<'_>) {
    if tag.name != "a:tbl" {
        return;
    }
    match tag.position {
        Position::Start => state.tables += 1,
        Position::End => state.tables = state.tables.saturating_sub(1),
        // A self-closing `<a:tbl/>` holds no rows and opens nothing.
        Position::SelfClosing => {}
    }
}

/// The text a plain `{name}` answers with for `value`, or `None` when the fill is refused because the
/// name holds a list or a map: joining a structure into text would invent a sentence the caller never
/// wrote. A name no value answered keeps its tag and is reported.
pub(super) fn plain_text(
    scope: &Scope<'_>,
    name: &str,
    value: Option<Cow<'_, Value>>,
    answer: &mut Filling,
    failures: &mut errors::Errors,
) -> Option<String> {
    match value {
        Some(value) if value.is_array() || value.is_object() => {
            let site = scope.pattern_of(name);
            failures.push(errors::structure_where_scalar(&scope.name_of(name)).with_site(&site));
            None
        }
        Some(value) => Some(interpolated(Some(value.as_ref()))),
        None => {
            record_missing(answer, scope, name);
            Some(parts::tag_text(name))
        }
    }
}

fn render_placeholder(
    placeholder: &mut Placeholder,
    scope: &mut Scope<'_>,
    state: &mut State<'_>,
    answer: &mut Filling,
    out: &mut Vec<String>,
) {
    match &placeholder.kind {
        Kind::Plain => {
            let value = resolve(scope, &placeholder.value);
            let Some(text) =
                plain_text(scope, &placeholder.value, value, answer, &mut state.errors)
            else {
                return;
            };
            if text.chars().any(unrepresentable) {
                state
                    .errors
                    .push(errors::corrupt_characters(&placeholder.value));
                return;
            }
            if state.linebreaks {
                out.extend(render_line_breaks(&text, state));
            } else {
                out.push(xml::xml_escape(&text));
            }
        }
        Kind::Raw => match resolve(scope, &placeholder.value) {
            // The null getter's own text is a string and is written out as the raw value.
            None => {
                record_missing(answer, scope, &placeholder.value);
                out.push(parts::tag_text(&placeholder.value));
            }
            Some(value) => render_raw(&value, placeholder, state, out),
        },
        Kind::Open { inverted, .. } => {
            let name = &placeholder.value;
            let section = if let Some(value) = resolve(scope, name) {
                classify(value)
            } else {
                record_missing(answer, scope, name);
                // The null getter's own text is a non-empty string, so a section no value answers
                // for still renders its body once, as the kit's own getter does.
                Section::Once
            };
            let inverted = *inverted;
            if inverted {
                // The template's own marker for the empty case: the section it addresses is not
                // also told it produced nothing.
                answer.inverted(scope.pattern_of(name));
            }
            render_section(placeholder, inverted, section, scope, state, answer, out);
        }
        Kind::Close => {}
    }
}

/// What a section's value makes it render, the reference's own table of section values.
#[derive(Clone, Copy)]
enum Section<'a> {
    /// A falsy value: nothing, or — inverted — one copy with the scope unchanged.
    Falsy,
    /// An empty list: nothing, and a note that the section produced nothing.
    EmptyList,
    /// A non-empty list: one copy per item, with that item as the copy's scope.
    Items(&'a [Value]),
    /// A map: one copy, with the map as its scope.
    Map(&'a Value),
    /// Any other truthy value, and the null getter's own text: one copy, scope unchanged.
    Once,
}

/// Classify a resolved section value. A computed value — a string's code unit or an array's
/// `length` — is always a scalar, so only a borrowed value can be a list or a map.
fn classify(value: Cow<'_, Value>) -> Section<'_> {
    match value {
        Cow::Borrowed(value) => match value {
            Value::Array(items) if items.is_empty() => Section::EmptyList,
            Value::Array(items) => Section::Items(items),
            Value::Object(_) => Section::Map(value),
            other if is_value_falsy(other) => Section::Falsy,
            _ => Section::Once,
        },
        Cow::Owned(value) => {
            if is_value_falsy(&value) {
                Section::Falsy
            } else {
                Section::Once
            }
        }
    }
}

/// The template library's own falsiness test (`isValueFalsy`): null, `false`, zero, the empty
/// string and an empty list are falsy; a map is true however empty. It is narrower than
/// JavaScript's truthiness (`js_truthy`), which counts an empty list as true, and the library's loop
/// module uses it to decide whether a section renders at all.
fn is_value_falsy(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Bool(boolean) => !boolean,
        Value::Number(number) => number.as_f64() == Some(0.0),
        Value::String(text) => text.is_empty(),
        Value::Array(values) => values.is_empty(),
        Value::Object(_) => false,
    }
}

/// Render one section: nothing, one copy, or one copy per item of a list.
fn render_section<'a>(
    placeholder: &mut Placeholder,
    inverted: bool,
    section: Section<'a>,
    scope: &mut Scope<'a>,
    state: &mut State<'_>,
    answer: &mut Filling,
    out: &mut Vec<String>,
) {
    let Some(sub) = placeholder.sub.as_deref() else {
        return;
    };
    // The rows a copy adds to the frame, and none from a body drawn inside a cell: only a body that
    // opens rows of the outermost table grows the frame it is drawn in.
    let height = if state.tables == 1 {
        body_height(sub)
    } else {
        0
    };
    let start = out.len();
    let mut copies = 1;
    let id = scope.next_section();
    match (section, inverted) {
        (Section::Items(items), false) => {
            copies = items.len();
            // The copies a list multiplies, charged before any is rendered: the sample's own copy
            // is not the values' to pay for, and a report is refused rather than cut short.
            if !answer.charge_copies(copies) {
                return;
            }
            for (index, item) in items.iter().enumerate() {
                if answer.failure.is_some() {
                    return;
                }
                render_copy(
                    placeholder,
                    scope,
                    state,
                    answer,
                    out,
                    Iteration {
                        enter: Some(Enter {
                            value: item,
                            index: Some(index),
                            section: id,
                            copies,
                        }),
                        last: index + 1 == items.len(),
                    },
                );
            }
        }
        (Section::Map(value), false) => {
            render_copy(
                placeholder,
                scope,
                state,
                answer,
                out,
                Iteration {
                    enter: Some(Enter {
                        value,
                        index: None,
                        section: id,
                        copies,
                    }),
                    last: true,
                },
            );
        }
        (Section::Once, false) | (Section::Falsy | Section::EmptyList, true) => {
            render_copy(
                placeholder,
                scope,
                state,
                answer,
                out,
                Iteration {
                    enter: None,
                    last: true,
                },
            );
        }
        (Section::EmptyList, false) => {
            answer.empty_list(scope.pattern_of(&placeholder.value));
            copies = 0;
        }
        // An inverted section over a truthy value, and a section over a falsy one, render nothing.
        (Section::Items(_) | Section::Map(_) | Section::Once, true) | (Section::Falsy, false) => {
            copies = 0;
        }
    }
    // The run was refused, so neither the frame nor the part is finished.
    if answer.failure.is_some() {
        return;
    }
    if copies == 0 {
        empty_section(placeholder, out);
        return;
    }
    // The frame that holds a repeated table row grows by the rows a copy adds, for every copy past
    // the first: `last_ext` is the extent drawn outside every section body, which is the outermost
    // table's frame.
    let growth = height.saturating_mul(i64::try_from(copies - 1).unwrap_or(i64::MAX));
    if growth != 0
        && let Some(index) = state.last_ext
        && let Some(ext) = out.get_mut(index)
    {
        *ext = grown_ext(ext, growth);
    }
    let pieces = join_uncorrupt(out.split_off(start), state.config, state.content_type);
    out.extend(pieces);
}

/// One copy of a section's body: the scope it pushes — none for a section that renders with the scope
/// unchanged — and whether it is the last copy.
#[derive(Clone, Copy)]
struct Iteration<'a> {
    enter: Option<Enter<'a>>,
    last: bool,
}

/// One copy of a section's body, with the copy's own scope pushed and the reference's per-copy
/// bookkeeping applied: a page break only on the last copy, the header and footer references dropped
/// and a continuous break declared on copies after the first, and the next-page section the first
/// copy inserts.
fn render_copy<'a>(
    placeholder: &mut Placeholder,
    scope: &mut Scope<'a>,
    state: &mut State<'_>,
    answer: &mut Filling,
    out: &mut Vec<String>,
    copy: Iteration<'a>,
) {
    let Some(sub) = placeholder.sub.as_mut() else {
        return;
    };
    let inside_paragraph_loop = inside_paragraph_loop(sub);
    let start = out.len();
    let pushed = copy.enter.is_some();
    if let Some(enter) = copy.enter {
        scope.push(enter, &placeholder.value);
    }
    let not_first = scope.not_first();
    // A copy that is not the first of a repetition it sits in numbers every row id its body holds,
    // a static table a cell draws included, past every id the part has drawn, so a body of several
    // rows, a gap in the sample's own ids and a row a nested section draws all stay distinct from the
    // rows drawn before the copy.
    if not_first {
        renumber_row_ids(sub, &mut state.row_id_max);
    }
    let charged = answer.added_bytes;
    state.bodies += 1;
    render(sub, scope, state, answer, out);
    state.bodies -= 1;
    if pushed {
        scope.pop();
    }
    // The run was refused inside the body: nothing of this copy is finished or charged.
    if answer.failure.is_some() {
        return;
    }
    // A copy after the first is one the values asked for, so the text it adds is charged against
    // the bound that keeps a small sample from asking for gigabytes. The copies inside it have
    // charged their own text already, so only what is left of this copy's is charged here.
    if not_first {
        let emitted: u64 = out[start..].iter().map(|text| text.len() as u64).sum();
        let nested = answer.added_bytes.saturating_sub(charged);
        if !answer.charge_bytes(emitted.saturating_sub(nested)) {
            return;
        }
    }
    if placeholder.page_break && copy.last && inside_paragraph_loop {
        add_page_break_at_end(out);
    }
    if not_first {
        if placeholder.one_header_footer_ref {
            drop_header_footer_refs(&mut out[start..]);
        }
        if placeholder.continuous {
            add_continuous_type(out, start);
        }
    } else if let Some(index) = placeholder.next_page {
        // `sects` is the list the pair's index was found in, so the section the first copy inserts
        // is there.
        add_section_before(out, start, &state.sects[index]);
    }
    // The reference adds the break for a next-page section on every copy, and inserts the section
    // itself only before the first.
    if placeholder.next_page.is_some() {
        add_page_break_at_end(out);
    }
    if placeholder.page_break_beginning && inside_paragraph_loop {
        out.insert(start, PAGE_BREAK_PARAGRAPH.to_string());
    }
}

/// What a section that rendered no copy leaves: the section properties its last paragraph states,
/// which a document still needs, or the page break a paragraph loop carries.
fn empty_section(placeholder: &Placeholder, out: &mut Vec<String>) {
    if let Some(sect) = &placeholder.last_paragraph_sect_pr {
        if placeholder.paragraph_loop {
            out.push(format!("<w:p><w:pPr>{sect}</w:pPr></w:p>"));
        } else {
            out.push(format!(
                "</w:t></w:r></w:p><w:p><w:pPr>{sect}</w:pPr><w:r><w:t>"
            ));
        }
    } else if placeholder.page_break
        && placeholder
            .sub
            .as_deref()
            .is_some_and(inside_paragraph_loop)
    {
        out.push(PAGE_BREAK_PARAGRAPH.to_string());
    } else {
        out.push(String::new());
    }
}

/// A raw tag's value: the empty string for a falsy value, a string as it stands, and a failure for
/// anything else, as the reference's raw module renders it.
fn render_raw(
    value: &Value,
    placeholder: &Placeholder,
    state: &mut State<'_>,
    out: &mut Vec<String>,
) {
    if is_value_falsy(value) {
        out.push(String::new());
    } else if let Value::String(text) = value {
        out.push(text.clone());
    } else {
        state.errors.push(errors::raw_not_text(&placeholder.raw));
    }
}

/// The value `name` names: the scope itself for `{.}`, or the innermost scope that answers the name.
/// A null answers neither — it is a name no value answered, everywhere: the tag is kept and the name
/// reported, rather than the library's own spelling of a null written into the document.
pub(super) fn resolve<'a>(scope: &Scope<'a>, name: &str) -> Option<Cow<'a, Value>> {
    if name == "." {
        let whole = scope.whole();
        return (!whole.is_null()).then(|| Cow::Borrowed(whole));
    }
    scope.get(name)
}

/// Note that no value answered `name` in `scope`: the path it was looked up at, the same path with
/// the item indices left out, and the copy of the section it was missing from.
pub(super) fn record_missing(answer: &mut Filling, scope: &Scope<'_>, name: &str) {
    answer.missing_name(&scope.pattern_of(name), &scope.name_of(name), scope.site());
}

/// `text` with every plain `{name}` substituted, recording every name the sample declared and every
/// one no value answered. A name is looked up own-property, as the reference does, so a placeholder
/// named after an object-prototype member is one the caller gave no value for; `{.}` names the scope
/// itself, as it does on the rendered path. A list or a map where one value is expected is a failure
/// rather than joined text — a deliberate divergence on the two paths that use this pass, a
/// workbook's cells and a presentation's notes pages: the reference fills those with the same plainer
/// pass and writes the value's own JavaScript spelling into the document, a list comma-joined and a
/// map as `[object Object]`, where this engine refuses and says which value is not text.
pub(super) fn substitute_placeholders(
    text: &str,
    scope: &Scope<'_>,
    answer: &mut Filling,
    failures: &mut errors::Errors,
) -> String {
    PLACEHOLDER_PATTERN
        .replace_all(text, |capture: &regex::Captures<'_>| {
            let name = capture.get(1).map_or("", |found| found.as_str());
            answer.tags.insert(name.to_string());
            let value = resolve(scope, name);
            plain_text(scope, name, value, answer, failures).unwrap_or_else(|| {
                capture
                    .get(0)
                    .map_or("", |found| found.as_str())
                    .to_string()
            })
        })
        .into_owned()
}

/// Whether the first part of a section's body that is not text is something other than a run's
/// text element: a paragraph loop's body starts with its paragraph, an inline section's does not.
fn inside_paragraph_loop(sub: &[Part]) -> bool {
    for part in sub {
        match part {
            Part::Text { .. } => {}
            Part::Tag(tag) => return tag.name != "w:t",
            Part::Placeholder(_) => return true,
        }
    }
    false
}

/// A value's line breaks as the run breaks the reference writes for them.
fn render_line_breaks(value: &str, state: &State<'_>) -> Vec<String> {
    let config = state.config;
    let mut result = Vec::new();
    let lines: Vec<&str> = value.split('\n').collect();
    for (index, line) in lines.iter().enumerate() {
        result.push(xml::xml_escape(line));
        if index + 1 < lines.len() {
            result.push(format!(
                "</{text}></{run}>{br}<{run}>{recorded}<{text}{suffix}>",
                text = config.text_element,
                run = config.run_tag,
                br = config.break_tag,
                recorded = state.recorded_run,
                suffix = config.linebreak_suffix,
            ));
        }
    }
    result
}

/// The run properties the reference repeats across a line break.
fn record_runs(part: &Part, state: &mut State<'_>) {
    let config = state.config;
    match part {
        Part::Tag(tag) if tag.name == config.run_tag => state.recorded_run.clear(),
        Part::Tag(tag) if tag.name == config.run_properties_tag => {
            if tag.position == Position::Start {
                state.record_run = true;
                state.recorded_run.push_str(&tag.value);
            }
            if matches!(tag.position, Position::End | Position::SelfClosing) {
                state.recorded_run.push_str(&tag.value);
                state.record_run = false;
            }
        }
        other if state.record_run => state.recorded_run.push_str(other.text()),
        _ => {}
    }
}

const PAGE_BREAK_PARAGRAPH: &str = "<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>";

fn add_page_break_at_end(parts: &mut Vec<String>) {
    if parts
        .last()
        .is_some_and(|part| parts::is_closing(part, "w:p"))
    {
        parts.insert(
            parts.len() - 1,
            "<w:r><w:br w:type=\"page\"/></w:r>".to_string(),
        );
    } else {
        parts.push(PAGE_BREAK_PARAGRAPH.to_string());
    }
}

fn add_section_before(out: &mut Vec<String>, start: usize, sect: &[Part]) {
    let body: String = sect.iter().map(Part::text).collect();
    out.insert(start, format!("<w:p><w:pPr>{body}</w:pPr></w:p>"));
}

/// Drop the header and footer references a copy of a section repeats, so the first copy keeps them
/// and the rest draw the header and footer their section already gives them. The scan covers the
/// whole copy — a reference a nested section states inside it included — and drops a paired
/// reference with its close tag so the copy stays well-formed: a deliberate divergence from the
/// reference, which clears only the opening tag and leaves the close tag behind.
fn drop_header_footer_refs(copy: &mut [String]) {
    for part in copy {
        if HEADER_FOOTER_REFS
            .iter()
            .any(|element| parts::is_starting(part, element) || parts::is_closing(part, element))
        {
            part.clear();
        }
    }
}

/// Declare a copy's section properties continuous, so the copy does not start a page of its own:
/// the reference's `addContinuousType`, which inserts the type before every `</w:sectPr>` of the copy
/// that states none, and stops at the first section that states one — so a copy whose first section
/// already states a type leaves its later sections alone. Only sections are read: the walk starts
/// inserting once it has passed a `w:sectPr` opening tag, and a `w:type` after that ends it.
fn add_continuous_type(out: &mut Vec<String>, start: usize) {
    let mut stop = false;
    let mut in_section = false;
    let mut index = start;
    while index < out.len() {
        let part = &out[index];
        if parts::is_starting(part, "w:sectPr") {
            in_section = true;
        }
        if in_section {
            if parts::is_starting(part, "w:type") {
                stop = true;
            }
            if !stop && parts::is_closing(part, "w:sectPr") {
                out.insert(index, format!("<w:type {CONTINUOUS_TYPE}/>"));
                index += 1;
            }
        }
        index += 1;
    }
}

/// The height a repeated presentation table's body states, when the section's body opens a row: the
/// `a:tr` rows at the body's own table level, summed with saturation. A table a cell draws states
/// rows of its own, which add no row to the table around them and are not counted. The frame the
/// table is drawn in grows by that much for every copy past the first, so a body of several rows
/// grows it by all of them — a deliberate divergence from the reference, which grows it by the body's
/// first row alone and lets a two-row body overflow the frame.
fn body_height(sub: &[Part]) -> i64 {
    let is_row = |part: &Part| {
        part.tag()
            .is_some_and(|tag| tag.name == "a:tr" && tag.position == Position::Start)
    };
    if !sub.first().is_some_and(is_row) {
        return 0;
    }
    let mut tables = 0usize;
    let mut height = 0i64;
    for part in sub {
        let Some(tag) = part.tag() else {
            continue;
        };
        match (tag.name.as_str(), tag.position) {
            ("a:tbl", Position::Start) => tables += 1,
            ("a:tbl", Position::End) => tables = tables.saturating_sub(1),
            ("a:tr", Position::Start) if tables == 0 => {
                height = xml::attribute_value(&tag.value, "h")
                    .and_then(|value| value.parse::<i64>().ok())
                    .map_or(height, |stated| height.saturating_add(stated));
            }
            _ => {}
        }
    }
    height
}

/// `tag`'s `cy` grown by `growth`, the attribute the reference adjusts on the frame holding a
/// repeated row.
fn grown_ext(tag: &str, growth: i64) -> String {
    let Some(cy) = xml::attribute_value(tag, "cy").and_then(|value| value.parse::<i64>().ok())
    else {
        return tag.to_string();
    };
    xml::set_xml_attribute(tag, "cy", Some(&cy.saturating_add(growth).to_string()))
}

/// Give the rows a copy draws ids of their own: every `a16:rowId` the section's body holds is
/// numbered past `row_id_max`, the highest id the part has drawn, and that mark moves with it — a
/// static table a cell draws included, while a table a section draws numbers its own rows when that
/// section renders. A copy that is the first of every repetition it sits in is not renumbered, so it
/// keeps the ids the sample wrote; every other copy numbers its rows, which is what keeps a body of
/// several rows, a gap in the sample's own numbering and a row a nested section draws distinct from
/// the rows drawn before them.
///
/// That only a copy past the first is numbered is a deliberate divergence from the reference, which
/// steps every id but the first one it meets and so changes the sample's own second row. So is
/// numbering past the part's highest id rather than adding the body's row count to each id, which
/// collides across copies as soon as the sample's ids are not consecutive.
///
/// A row after the body is not numbered here, so it keeps the id it states and can still meet a
/// copy's; that is the reference's answer too, and `tests/fill.rs` states it.
fn renumber_row_ids(sub: &mut [Part], row_id_max: &mut Option<i64>) {
    for part in sub {
        let Part::Tag(tag) = part else {
            continue;
        };
        if tag.name != "a16:rowId" {
            continue;
        }
        let next = row_id_max.map_or(0, |max| max.saturating_add(1));
        *row_id_max = Some(next);
        tag.value = xml::set_xml_attribute(&tag.value, "val", Some(&next.to_string()));
    }
}

// ── the reference's render repair ──────────────────────────────────────────────────────────────

/// The strings a render produced, with the reference's repair of an empty table, row or cell.
fn join_uncorrupt(mut parts: Vec<String>, config: &Config, content_type: &str) -> Vec<String> {
    if config.family == Family::Docx && content::is_docx_type(content_type) {
        parts = add_empty_paragraph_after_table(parts);
    }
    for rule in config.should_contain {
        let mut collecting: Option<usize> = None;
        let mut collected: Vec<String> = Vec::new();
        for index in 0..parts.len() {
            if let Some(start) = collecting {
                if parts::is_closing(&parts[index], rule.tag) {
                    collecting = None;
                    if let Some(parent) = rule.drop_parent {
                        let mut from = start;
                        while from > 0 && !parts::is_starting(&parts[from], parent) {
                            from -= 1;
                        }
                        for part in &mut parts[from..] {
                            let last = parts::is_closing(part, parent);
                            part.clear();
                            if last {
                                break;
                            }
                        }
                    } else {
                        let closing = std::mem::take(&mut parts[index]);
                        for part in &mut parts[start..index] {
                            part.clear();
                        }
                        if !rule.drop {
                            parts[index] =
                                format!("{}{}{}", collected.concat(), rule.value, closing);
                        }
                    }
                    collected.clear();
                } else {
                    if !rule.drop && rule.drop_parent.is_none() {
                        collected.push(parts[index].clone());
                    }
                    if rule
                        .contains
                        .iter()
                        .any(|name| parts::is_starting(&parts[index], name))
                    {
                        collecting = None;
                        collected.clear();
                    }
                }
            }
            let part = &parts[index];
            if collecting.is_none()
                && parts::is_starting(part, rule.tag)
                && part.len() > 1
                && !part[1..].contains('<')
            {
                if part.as_bytes().get(part.len().wrapping_sub(2)) == Some(&b'/') {
                    parts[index].clear();
                } else {
                    collecting = Some(index);
                    collected = if rule.drop || rule.drop_parent.is_some() {
                        Vec::new()
                    } else {
                        vec![part.clone()]
                    };
                }
            }
        }
    }
    parts
}

/// The reference's repair of a table that a render left followed by something a table may not be
/// followed by: an empty paragraph is placed between them.
fn add_empty_paragraph_after_table(parts: Vec<String>) -> Vec<String> {
    let mut parts = parts;
    let mut last_non_empty = String::new();
    for part in &mut parts {
        if parts::is_whitespace(part) || part.starts_with("<w:bookmarkEnd") {
            continue;
        }
        if parts::is_closing(&last_non_empty, "w:tbl")
            && !part.starts_with("<w:p")
            && !part.starts_with("<w:tbl")
            && !part.starts_with("<w:sectPr")
            && !parts::is_closing(part, "w:ftr")
            && !parts::is_closing(part, "w:hdr")
        {
            part.insert_str(0, "<w:p/>");
        }
        last_non_empty.clone_from(part);
    }
    parts
}

/// The reference's final pass over a part's rendered strings: the Word space-preserve module turns
/// a text element it emptied into a self-closing one, then every module's join runs.
pub(super) fn postrender(parts: Vec<String>, config: &Config, content_type: &str) -> Vec<String> {
    let parts = if config.space_preserve {
        empty_text_elements(parts)
    } else {
        parts
    };
    join_uncorrupt(parts, config, content_type)
}

/// `<w:t xml:space="preserve"></w:t>` as `<w:t/>`, the shape the reference writes for a text
/// element a render emptied.
fn empty_text_elements(mut parts: Vec<String>) -> Vec<String> {
    const OPEN: &str = "<w:t xml:space=\"preserve\">";
    const CLOSE: &str = "</w:t>";
    let mut last_non_empty = 0;
    let mut ends_with_open = false;
    for index in 0..parts.len() {
        if parts[index].is_empty() {
            continue;
        }
        let mut part = parts[index].clone();
        if ends_with_open && part.starts_with(CLOSE) {
            if let Some(position) = parts[last_non_empty].rfind(OPEN) {
                parts[last_non_empty].truncate(position);
                parts[last_non_empty].push_str("<w:t/>");
            }
            part = part[CLOSE.len()..].to_string();
            parts[index].clone_from(&part);
        }
        ends_with_open = part.ends_with(OPEN);
        last_non_empty = index;
    }
    parts
}

// ── the kit's plainer container pass: presenter notes and shared strings ────────────────────────

/// The run element of a part: its namespace, and whether its text element declares `xml:space` so a
/// significant space survives. A further format is a variant rather than a prefix, so the pattern
/// and the element cannot name different namespaces.
#[derive(Clone, Copy)]
pub(super) enum Run {
    /// DrawingML's `a:t`, which declares no attributes at all: the attribute is not part of that
    /// format, and a presentation holding one offers to repair the file.
    Drawing,
    /// SpreadsheetML's `<t>`, the shape a workbook part writes.
    Workbook,
}

impl Run {
    /// The element's qualified name.
    fn name(self) -> &'static str {
        match self {
            Self::Drawing => "a:t",
            Self::Workbook => "t",
        }
    }

    /// The run element as a pattern, capturing its text.
    fn pattern(self) -> &'static Regex {
        match self {
            Self::Drawing => &DRAWING_RUN,
            Self::Workbook => &WORKBOOK_RUN,
        }
    }

    /// The element holding one run's text, written as markup rather than as a pattern.
    fn element(self, content: &str) -> String {
        let name = self.name();
        match self {
            Self::Drawing => format!("<{name}>{content}</{name}>"),
            Self::Workbook => format!("<{name} xml:space=\"preserve\">{content}</{name}>"),
        }
    }

    /// `text` as this run's own format states it: a spreadsheet writes a character it cannot carry
    /// with the format's own escape, and a drawing run has none to write it with.
    fn escape(self, text: &str) -> String {
        match self {
            Self::Drawing => xml::xml_escape(text),
            Self::Workbook => escaped_x_string(text),
        }
    }

    /// `text` with the escapes this run's own format states undone — the reader's half of
    /// [`Self::escape`], so a text the fill writes out is not escaped twice.
    fn unescape(self, text: &str) -> String {
        match self {
            Self::Drawing => text.to_owned(),
            Self::Workbook => unescaped_x_string(text).into_owned(),
        }
    }
}

/// The kit's `fillTextContainers`: every `element` of `text` whose runs hold a plain `{name}` tag
/// has its runs joined, substituted once and written back into its first run.
pub(super) fn fill_text_containers(
    text: &str,
    element: &str,
    run: Run,
    scope: &Scope<'_>,
    answer: &mut Filling,
    failures: &mut errors::Errors,
) -> String {
    xml::element_pattern(element)
        .replace_all(text, |captures: &regex::Captures<'_>| {
            let found = captures.get(0).map_or("", |found| found.as_str());
            let Some(text) = placeholder_text(found, run) else {
                return found.to_string();
            };
            rewrite_runs(
                found,
                run,
                &substitute_placeholders(&text, scope, answer, failures),
            )
        })
        .into_owned()
}

/// `element` with its first run holding `text` and every further run emptied, the run wrappers
/// kept.
fn rewrite_runs(element: &str, run: Run, text: &str) -> String {
    let mut first = true;
    run.pattern()
        .replace_all(element, |_: &regex::Captures<'_>| {
            let content = if first { text } else { "" };
            first = false;
            run.element(&run.escape(content))
        })
        .into_owned()
}

/// The joined, unescaped text of every run of `element`, or `None` when it holds no placeholder.
pub(super) fn placeholder_text(element: &str, run: Run) -> Option<String> {
    let text = run_text(element, run);
    PLACEHOLDER_PATTERN.is_match(&text).then_some(text)
}

/// The joined text of every run of `element`, with the escapes the run's own format states undone.
pub(super) fn run_text(element: &str, run: Run) -> String {
    let mut joined = String::new();
    for found in run.pattern().captures_iter(element) {
        joined.push_str(found.get(1).map_or("", |found| found.as_str()));
    }
    run.unescape(&xml::xml_unescape(&joined))
}

/// The run element of a presenter-notes page, capturing its text.
static DRAWING_RUN: LazyLock<Regex> = LazyLock::new(|| run_pattern(Run::Drawing));

/// The run element of a workbook part, capturing its text.
static WORKBOOK_RUN: LazyLock<Regex> = LazyLock::new(|| run_pattern(Run::Workbook));

/// `run`'s element as a pattern, capturing its text.
fn run_pattern(run: Run) -> Regex {
    let name = run.name();
    Regex::new(&format!(
        "{}([\\s\\S]*?){}",
        xml::open_tag(name),
        xml::close_tag(name),
    ))
    .expect("the run pattern is built from fixed words")
}

/// A plain `{name}` tag, the only kind the plainer passes understand.
static PLACEHOLDER_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{([^{}]+)\}").expect("the tag pattern is a fixed pattern"));

#[cfg(test)]
mod tests {
    use super::{Run, rewrite_runs, run_text};

    /// A run of a workbook part reads back the escape its own format states, so a template text
    /// that already spells one is written out as the character it states rather than escaped twice;
    /// a drawing run has no escape of its own, so a text spelling one is the text it is.
    #[test]
    fn a_workbook_run_is_escaped_once() {
        let element = r"<si><t>{name}_x0001_</t></si>";
        assert_eq!(run_text(element, Run::Workbook), "{name}\u{1}");
        assert_eq!(
            rewrite_runs(element, Run::Workbook, "value\u{1}"),
            r#"<si><t xml:space="preserve">value_x0001_</t></si>"#
        );
        assert_eq!(
            run_text(r"<a:t>{name}_x0001_</a:t>", Run::Drawing),
            "{name}_x0001_"
        );
    }
}
