//! The content of a chart, as text, printed where the chart sits.
//!
//! A chart part carries the values its last rendering drew beside the table it points at: a classic
//! chart (`c:chartSpace`) caches each series' name, its category labels and its numbers in
//! `c:strCache`/`c:numCache`/`c:numLit`, with the number format the value was shown under. An
//! extended chart (`cx:chartSpace`) records its series' layout and the data dimensions it plots in
//! `cx:chartData`, caching each dimension's levels in `cx:lvl`. This module reads that content —
//! the chart's kind, its title and other text, one line per series of category and value, and the
//! references each series plots — so a reading tells a model what a chart says instead of only that
//! one is there. Nothing is drawn, and nothing beside the chart part is opened.
//!
//! # Charts without cached values
//!
//! A chart part that carries only references to its attached table (no caches) is still described
//! where it sits: each series says its values are in that table and names the cells it plots. A
//! part that cannot be read says so instead of passing itself off as a chart with no content, and
//! keeps its place in the package's report ([`crate::unshown::Unshown`]). An extended part is read
//! with the layout facts it records and its cached values; a part that records no layout has no
//! named kind.
//!
//! A chart part this module describes where it sits is not a loss the report names; the readers
//! exclude every described part from their census. The parts read are the ones that census names —
//! `charts/chart<N>.xml` and the `chartEx<N>.xml` beside them — so a part a producer files under
//! another name is outside the reading and its report alike.
//!
//! # Invariants
//!
//! - **A value is shown the way the reading shows a spreadsheet cell**: the number the chart plots
//!   first, with the display beside it where the display says something the number does not, through
//!   the one rule [`crate::reading::output::stated_number`] shares with the workbook cell; a
//!   per-point format the chart states is honoured over the series' or the cache's own, and a
//!   number under a format that cannot be reproduced is shown as stored, under the same stored-value
//!   mark ([`mark`](crate::support::mark) `number_stored_mark`), never invented. A category or
//!   x-value the document states as a date or a label is shown as that date or label, never as a
//!   serial number first.
//! - **Bounded rather than document-decided**: the walk keeps at most
//!   [`max_series`] series and [`max_points`] points of each list — the rest is
//!   counted, not allocated or formatted — and prints at most [`max_texts`] of
//!   the chart's other texts, saying how much more it holds rather than cutting
//!   it off silently. At most [`max_charts`] of a package's parts are read, and
//!   the ones left out stay in the report.
//! - **The notation the model reads**: a chart's header, its series labels, a
//!   bubble point's size annotation and the count standing in for the series or
//!   texts the bounds above leave out are built once in
//!   [`crate::reading::output`]; every other mark — its field labels, its value
//!   marks, a series' own excess count and the line saying why there is no
//!   content — this module reads from the vocabulary, and the notes standing for
//!   a part the reading could not take come from [`crate::support`].

use super::{append_entity, is_chart_part, resolve_part};
use crate::names::Fault;
use crate::numfmt;
use crate::package::Entry;
#[cfg(test)]
use crate::package::Package;
use crate::package::PartSource;
use crate::package::family::{REL_CHART, REL_CHART_EX};
use crate::package::rels::Relationship;
use crate::reading::output::{
    chart_excess, chart_header, chart_series, chart_size, note, stated_number,
};
use crate::support::{
    Step, attr, events, mark, one_line, percent_decode, printed_x_string, rel_id, sentence_value,
    step, unescaped_x_string,
};
use quick_xml::Reader;
use quick_xml::events::{BytesRef, BytesStart, Event};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::rc::Rc;

/// How many chart parts of one package are read. A package that holds more keeps the rest as a loss
/// its census still names, so the number of parts a crafted package carries cannot decide the
/// reading's cost.
fn max_charts() -> usize {
    crate::vocabulary::vocabulary().limits.chart_parts_max
}

fn max_series() -> usize {
    crate::vocabulary::vocabulary().limits.chart_series_max
}

fn max_points() -> usize {
    crate::vocabulary::vocabulary().limits.chart_points_max
}

fn max_texts() -> usize {
    crate::vocabulary::vocabulary().limits.chart_texts_max
}

/// How deep a part's elements may nest before it is read as unreadable: the walk keeps one stack
/// entry per level, so a crafted part must not decide its size.
fn max_depth() -> usize {
    crate::vocabulary::vocabulary().limits.xml_element_depth_max
}

#[derive(Debug)]
pub(crate) enum ChartRead {
    Content {
        kind: Option<String>,
        body: Vec<String>,
    },
    /// The part cannot be read, or is a kind whose own schema this reading does not parse.
    Unreadable(ChartLoss),
    /// The part lies past the reading's part bound; the census still reports it.
    Capped,
}

/// Why a chart part's content is not described.
#[derive(Debug)]
pub(crate) enum ChartLoss {
    /// The part is no chart space: its root is another schema, or the package does not hold it.
    Part,
    /// The part's walk stopped on a fault of its own — a declaration that cannot be unescaped, or
    /// nesting past the depth bound — with the part and the fault, which the reading names where the
    /// chart sits.
    Fault { part: String, fault: Fault },
    /// The part is cut short before its chart element, with the part.
    Cut { part: String },
}

impl ChartLoss {
    /// The loss of `part`, whose walk stopped on `fault`.
    fn fault(part: &str, fault: Fault) -> Self {
        Self::Fault {
            part: part.to_owned(),
            fault,
        }
    }

    /// The line the reading prints where the chart sits.
    fn line(&self, number: usize) -> String {
        match self {
            Self::Part => note(
                "chart_unreadable_line",
                &[
                    ("number", &number.to_string()),
                    ("mark", mark("chart_unreadable")),
                ],
            ),
            Self::Fault { part, fault } => crate::support::part_note(part, fault),
            Self::Cut { part } => crate::support::part_cut_note(part),
        }
    }
}

/// Separate a captured run of text where the part starts a new paragraph or line break.
fn separate_text(
    capture: &mut Option<Capture>,
    tx_depth: Option<usize>,
    series: &mut Option<Series>,
) {
    if let Some(capture) = capture.as_mut() {
        push_break(&mut capture.text);
    } else if tx_depth.is_some()
        && let Some(series) = series.as_mut()
        && let Some(name) = series.name.as_mut()
    {
        push_break(name);
    }
}

/// File one finished run of text: the title, an axis title or a data label. The last two are
/// bounded together, so a label per point cannot crowd the axis titles out or grow the
/// description without limit.
fn read_text(
    kind: CaptureKind,
    text: String,
    title: &mut Option<String>,
    texts: &mut Vec<String>,
    labels: &mut Vec<String>,
    more_texts: &mut usize,
) {
    if kind == CaptureKind::Title {
        *title = Some(text);
        return;
    }
    if texts.len() + labels.len() >= max_texts() {
        *more_texts += 1;
        return;
    }
    if kind == CaptureKind::Axis {
        texts.push(text);
    } else {
        labels.push(text);
    }
}

/// One chart parser's streaming state: the open-element stack, the namespace scopes and the
/// callbacks the shared XML walk drives.
trait ChartVisitor {
    fn scopes_mut(&mut self) -> &mut crate::names::Scopes;
    fn stack_mut(&mut self) -> &mut Vec<(Option<&'static str>, String)>;
    fn root(&self) -> bool;
    fn start_event(
        &mut self,
        event: &BytesStart<'_>,
        name: &str,
        namespace: Option<&'static str>,
    ) -> Result<(), ChartLoss>;
    fn end_event(&mut self);
    fn text_target(&mut self) -> Option<&mut String>;

    fn text(&mut self, text: &str) {
        if let Some(target) = self.text_target() {
            target.push_str(text);
        }
    }

    fn entity(&mut self, reference: &BytesRef<'_>) {
        if let Some(target) = self.text_target() {
            append_entity(target, reference);
        }
    }
}

/// Walk one chart part's XML through `visitor`, answering whether it stopped short and whether it
/// held a chunk that is not valid UTF-8.
fn run_xml<V: ChartVisitor>(
    visitor: &mut V,
    part: &str,
    xml: &[u8],
) -> Result<(bool, bool), ChartLoss> {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut stopped = false;
    let mut lost_chunk = false;
    loop {
        match step(&mut reader, &mut buffer) {
            Step::Event(event) => {
                if let Err(fault) = visitor.scopes_mut().advance(&event) {
                    return Err(ChartLoss::fault(part, fault));
                }
                match &event {
                    Event::Start(start) => {
                        let namespace = visitor.scopes_mut().namespace(start.name().as_ref());
                        let name = start.local_name().as_ref().to_owned();
                        visitor.stack_mut().push((namespace, name.clone()));
                        visitor.start_event(start, &name, namespace)?;
                    }
                    Event::Empty(start) => {
                        let namespace = visitor.scopes_mut().namespace(start.name().as_ref());
                        let name = start.local_name().as_ref().to_owned();
                        visitor.stack_mut().push((namespace, name.clone()));
                        visitor.start_event(start, &name, namespace)?;
                        visitor.stack_mut().pop();
                        visitor.end_event();
                    }
                    Event::Text(text) => visitor.text(&text.xml10_content()),
                    Event::CData(data) => visitor.text(&data.xml10_content()),
                    Event::GeneralRef(reference) => visitor.entity(reference),
                    Event::End(_) => {
                        visitor.stack_mut().pop();
                        visitor.end_event();
                    }
                    Event::Eof => break,
                    _ => {}
                }
            }
            Step::LostChunk => lost_chunk = true,
            Step::Cut => {
                stopped = true;
                break;
            }
            Step::Malformed(reason) => {
                return Err(ChartLoss::fault(part, Fault::Malformed(reason)));
            }
        }
        buffer.clear();
    }
    let cut = crate::support::cut_short(stopped, visitor.scopes_mut(), lost_chunk);
    if !visitor.root() {
        return Err(if cut {
            ChartLoss::Cut {
                part: part.to_owned(),
            }
        } else {
            ChartLoss::Part
        });
    }
    Ok((lost_chunk, cut))
}

/// The ancestor `back` levels up the open-element stack.
fn stack_ancestor<'a>(
    stack: &'a [(Option<&'static str>, String)],
    back: usize,
) -> Option<(Option<&'static str>, &'a str)> {
    let index = stack.len().checked_sub(back)?;
    stack
        .get(index)
        .map(|(namespace, name)| (*namespace, name.as_str()))
}

/// Whether the ancestor `back` levels up is `namespace:local`.
fn stack_ancestor_is(
    stack: &[(Option<&'static str>, String)],
    back: usize,
    namespace: &str,
    local: &str,
) -> bool {
    matches!(stack_ancestor(stack, back), Some((Some(found), name)) if found == namespace && name == local)
}

impl ChartRead {
    pub(crate) fn described(&self) -> bool {
        matches!(self, Self::Content { .. })
    }

    /// The chart's lines: a numbered header naming the drawing and kind over its content indented
    /// by two spaces — or the numbered header naming the drawing over why there is no content.
    pub(crate) fn lines(&self, number: usize, name: Option<&str>) -> Vec<String> {
        match self {
            Self::Content { kind, body, .. } => {
                let mut lines = vec![chart_header(number, name, kind.as_deref())];
                lines.extend(body.iter().map(|line| format!("  {line}")));
                lines
            }
            Self::Unreadable(loss) => match name {
                None => vec![loss.line(number)],
                Some(name) => {
                    let mut lines = vec![chart_header(number, Some(name), None)];
                    let body = match loss {
                        ChartLoss::Part => mark("chart_unreadable").to_owned(),
                        ChartLoss::Fault { .. } | ChartLoss::Cut { .. } => loss.line(number),
                    };
                    lines.extend(body.lines().map(|line| format!("  {line}")));
                    lines
                }
            },
            Self::Capped => Vec::new(),
        }
    }
}

/// Every chart part under `prefix` — the same parts the package's census counts — read into the
/// content a reading prints where the chart sits. `date1904` is the workbook's date system, used
/// for a part that does not state its own.
pub(crate) fn read_charts<A: PartSource>(
    archive: &mut A,
    prefix: &str,
    date1904: bool,
) -> HashMap<String, ChartRead> {
    let names = archive.names();
    let parts: Vec<String> = names
        .iter()
        .filter(|name| is_chart_part(name, prefix))
        .cloned()
        .collect();
    let external = Rc::new(external_workbooks(archive, &names));
    let name_set: std::collections::HashSet<&str> = names.iter().map(String::as_str).collect();
    let max = max_charts();
    parts
        .into_iter()
        .enumerate()
        .map(|(index, part)| {
            if index >= max {
                return (part, ChartRead::Capped);
            }
            let workbooks = Workbooks {
                carried: carried_workbook(archive, &part, &name_set),
                external: Rc::clone(&external),
            };
            let read = match archive.read(&part) {
                Entry::Bytes(xml) => read_part(&part, &xml, date1904, workbooks),
                Entry::Missing | Entry::Unreadable => ChartRead::Unreadable(ChartLoss::Part),
            };
            (part, read)
        })
        .collect()
}

/// The workbooks a package's external links name, by the one-based external-link index a formula
/// uses: `externalLink1.xml`'s relationship target gives `[1]`'s workbook name.
fn external_workbooks<A: PartSource>(archive: &mut A, names: &[String]) -> HashMap<usize, String> {
    let mut books = HashMap::new();
    for part in names {
        let Some(index) = external_link_index(part) else {
            continue;
        };
        let rels_part = crate::support::rels_part_for(part);
        let Some(entries) = super::read_relationships(archive, &rels_part)
            .ok()
            .and_then(|declared| declared.entries)
        else {
            continue;
        };
        let base = crate::support::part_directory(part);
        let target = entries
            .iter()
            .find(|rel| rel.kind.ends_with("/externalLinkPath"))
            .or_else(|| entries.first());
        if let Some(target) = target {
            let resolved = resolve_part(base, &target.target);
            let name = external_workbook_name(&resolved);
            if !name.is_empty() {
                books.insert(index, name);
            }
        }
    }
    books
}

/// The one-based index of an `externalLinks/externalLink<N>.xml` part.
fn external_link_index(part: &str) -> Option<usize> {
    if !crate::support::part_directory(part).ends_with("externalLinks/") {
        return None;
    }
    let file = crate::support::file_name_or_path(part);
    let number = file.strip_prefix("externalLink")?.strip_suffix(".xml")?;
    (!number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| number.parse().ok())
        .flatten()
}

/// The base name of an external link's workbook target, with both path separators folded and URL
/// escapes decoded.
fn external_workbook_name(target: &str) -> String {
    let Some(last) = target
        .rsplit(['/', '\\'])
        .find(|segment| !segment.is_empty())
    else {
        return String::new();
    };
    percent_decode(last)
}

/// The workbook a chart part keeps beside itself in the package, by its own base name: the target
/// of the relationship its `externalData` names, when the package carries that target. A path is
/// never kept: only the workbook's own name is stated.
fn carried_workbook<A: PartSource>(
    archive: &mut A,
    part: &str,
    names: &std::collections::HashSet<&str>,
) -> Option<String> {
    let rels_part = crate::support::rels_part_for(part);
    let declared = super::read_relationships(archive, &rels_part).ok()?;
    let entries = declared.entries?;
    let base = crate::support::part_directory(part);
    entries
        .iter()
        .filter(|rel| rel.kind.ends_with("/package") || rel.kind.ends_with("/oleObject"))
        .map(|rel| resolve_part(base, &rel.target))
        .find(|target| names.contains(target.as_str()))
        .map(|target| crate::support::file_name_or_path(&target).to_owned())
}

/// The chart parts `xml` names through `rels`, resolved against the part's own directory (`base`) —
/// in the order the part draws them, and never the same part twice — and the line naming `part` when
/// its bytes stop before it ends: a part cut short names the charts it reached, and the caller names
/// the cut unless its own walk of the same bytes already does. The reference is the `chart` element of
/// a slide, a worksheet's drawing or a Word body, whichever namespace wraps it.
pub(crate) fn chart_parts(
    xml: &[u8],
    rels: &[Relationship],
    base: &str,
    part: &str,
) -> (Vec<(String, Option<String>)>, Vec<String>) {
    let mut ids: Vec<(String, Option<String>)> = Vec::new();
    let mut anchor: Option<String> = None;
    let (ending, scopes) = events(xml, |scopes, event| {
        if let Event::Start(start) | Event::Empty(start) = &event {
            let local = start.local_name();
            let local = local.as_ref();
            if matches!(
                local,
                "twoCellAnchor"
                    | "oneCellAnchor"
                    | "absoluteAnchor"
                    | "inline"
                    | "anchor"
                    | "graphicFrame"
            ) {
                anchor = None;
            } else if crate::support::anchor_name_element(
                local,
                scopes.namespace(start.name().as_ref()),
            ) {
                anchor = attr(scopes, start, "name")
                    .map(|name| unescaped_x_string(&name).trim().to_owned())
                    .filter(|name| !name.is_empty())
                    .map(sentence_value);
            } else if local == "chart"
                && scopes
                    .namespace(start.name().as_ref())
                    .is_some_and(|name| matches!(name, "c" | "cx"))
                && let Some(id) = rel_id(scopes, start)
            {
                ids.push((id, anchor.clone()));
            }
        }
        true
    });
    let ending = ending.finish(&scopes);
    let mut lines = Vec::new();
    if ending.report(&mut lines, part) {
        return (Vec::new(), vec![lines.pop().unwrap_or_default()]);
    }
    let mut parts: Vec<(String, Option<String>)> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut rel_targets: std::collections::HashMap<&str, &Relationship> =
        std::collections::HashMap::new();
    for rel in rels {
        if !rel.external && (rel.kind.ends_with(REL_CHART) || rel.kind.ends_with(REL_CHART_EX)) {
            rel_targets.entry(rel.id.as_str()).or_insert(rel);
        }
    }
    for (id, name) in ids {
        let Some(rel) = rel_targets.get(id.as_str()) else {
            continue;
        };
        let target = resolve_part(base, &rel.target);
        if seen.insert(target.clone()) {
            parts.push((target, name));
        }
    }
    (parts, lines)
}

/// The content of every chart among `parts` the package holds — printed lines, ready to place where
/// the charts sit — and the parts whose content those lines are, which the package's census leaves
/// out. A caller that does not deliver its block (a slide or a sheet it could not read) records
/// none of them, so no chart leaves both the reading and the report.
pub(crate) fn lines(
    charts: &HashMap<String, ChartRead>,
    parts: &[(String, Option<String>)],
) -> (Vec<String>, Vec<String>) {
    lines_from(1, charts, parts)
}

/// [`lines`], numbering the first chart block `start` — a caller printing charts across parts of
/// one document continues the document's numbering rather than restarting it.
pub(crate) fn lines_from(
    start: usize,
    charts: &HashMap<String, ChartRead>,
    parts: &[(String, Option<String>)],
) -> (Vec<String>, Vec<String>) {
    let mut lines = Vec::new();
    let mut described = Vec::new();
    let mut number = start;
    for (part, name) in parts {
        match charts.get(part) {
            Some(ChartRead::Capped) => {}
            Some(read) => {
                if read.described() {
                    described.push(part.clone());
                }
                lines.extend(read.lines(number, name.as_deref()));
                number = number.saturating_add(1);
            }
            None => {
                lines.extend(ChartRead::Unreadable(ChartLoss::Part).lines(number, name.as_deref()));
                number = number.saturating_add(1);
            }
        }
    }
    (lines, described)
}

/// Read one chart part's content. A part that is not a chart space is [`ChartRead::Unreadable`],
/// never a chart with no content. The root's namespace decides which schema the part is written
/// in; the prefix it binds the namespace to does not.
fn read_part(part: &str, xml: &[u8], date1904: bool, workbooks: Workbooks) -> ChartRead {
    match root_namespace(part, xml) {
        Ok(Some("cx")) => {
            let mut parser = ExParser::new(date1904, workbooks);
            match parser.run(part, xml) {
                Ok((lost_chunk, cut)) => parser.finish(part, lost_chunk, cut),
                Err(loss) => ChartRead::Unreadable(loss),
            }
        }
        Ok(_) => {
            let mut parser = Parser::new(date1904, workbooks);
            match parser.run(part, xml) {
                Ok((lost_chunk, cut)) => parser.finish(part, lost_chunk, cut),
                Err(loss) => ChartRead::Unreadable(loss),
            }
        }
        Err(loss) => ChartRead::Unreadable(loss),
    }
}

/// The namespace the part's root element binds, or the fault the peek met: a part cut before its
/// root is [`ChartLoss::Cut`], and one whose declaration cannot be unescaped is a fault.
fn root_namespace(part: &str, xml: &[u8]) -> Result<Option<&'static str>, ChartLoss> {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut scopes = crate::names::Scopes::new();
    loop {
        match step(&mut reader, &mut buffer) {
            Step::Event(event) => {
                if let Err(fault) = scopes.advance(&event) {
                    return Err(ChartLoss::fault(part, fault));
                }
                match event {
                    Event::Start(start) | Event::Empty(start) => {
                        return Ok(scopes.namespace(start.name().as_ref()));
                    }
                    Event::Eof => return Ok(None),
                    _ => {}
                }
            }
            Step::LostChunk => {}
            Step::Cut => return Ok(None),
            Step::Malformed(reason) => {
                return Err(ChartLoss::Fault {
                    part: part.to_owned(),
                    fault: Fault::Malformed(reason),
                });
            }
        }
    }
}

#[derive(Default, Clone)]
struct Cache {
    numeric: bool,
    format: Option<String>,
    points: BTreeMap<usize, String>,
    /// Per-point number formats the cache states (`formatCode` on a point), overriding the cache's.
    point_formats: BTreeMap<usize, String>,
    /// How many points the cache held past [`max_points`]: counted, never kept.
    more: usize,
}

impl Cache {
    /// The format the point at `index` is shown under: its own when it states one, else the
    /// series' or the cache's own.
    fn format_at<'a>(&'a self, index: usize, series: Option<&'a str>) -> Option<&'a str> {
        self.point_formats
            .get(&index)
            .map(String::as_str)
            .or(series)
            .or(self.format.as_deref())
    }
}

/// A series' recorded references to the workbook cells it plots, one per slot.
#[derive(Default)]
struct SeriesRefs {
    name: Option<String>,
    categories: Option<String>,
    values: Option<String>,
    x_values: Option<String>,
    sizes: Option<String>,
}

impl SeriesRefs {
    fn slot(&mut self, slot: RefSlot) -> &mut Option<String> {
        match slot {
            RefSlot::Name => &mut self.name,
            RefSlot::Categories => &mut self.categories,
            RefSlot::Values => &mut self.values,
            RefSlot::X => &mut self.x_values,
            RefSlot::Sizes => &mut self.sizes,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RefSlot {
    Name,
    Categories,
    Values,
    X,
    Sizes,
}

impl RefSlot {
    fn mark(self) -> &'static str {
        match self {
            Self::Name => "chart_reference_name",
            Self::Categories => "chart_reference_categories",
            Self::Values => "chart_reference_values",
            Self::X => "chart_reference_x_values",
            Self::Sizes => "chart_reference_sizes",
        }
    }
}

/// The layout facts a chart part records beside a series, never computed ones.
#[derive(Default, Clone)]
struct LayoutFacts {
    /// How many levels the series' category dimension records.
    levels: usize,
    /// The recorded subtotal point indices.
    subtotals: Vec<String>,
    /// The recorded binning settings.
    binning: Option<Binning>,
    /// The recorded quartile method.
    quartile: Option<String>,
}

#[derive(Default, Clone)]
struct Binning {
    size: Option<String>,
    count: Option<String>,
    interval_closed: Option<String>,
    underflow: Option<String>,
    overflow: Option<String>,
}

#[derive(Default)]
struct Series {
    name: Option<String>,
    categories: Vec<Cache>,
    values: Vec<Cache>,
    sizes: Vec<Cache>,
    refs: SeriesRefs,
    /// The series' own number format, where the part states one.
    format: Option<String>,
    /// The recorded layout identifier (an extended chart's `layoutId`).
    layout_id: Option<String>,
    layout: LayoutFacts,
    /// The extended chart's data identifier this series plots.
    data_id: Option<String>,
}

impl Series {
    fn slot(&mut self, slot: Slot) -> &mut Vec<Cache> {
        match slot {
            Slot::Category => &mut self.categories,
            Slot::Value => &mut self.values,
            Slot::Size => &mut self.sizes,
        }
    }

    /// Undo the format's escape in every cache's format code, once per series rather than once per
    /// point: a code spelling `_x20AC_` is the euro sign it stands for, exactly as a cell's own
    /// `numFmt` is read.
    fn decode_formats(&mut self) {
        if let Some(format) = &mut self.format {
            *format = unescaped_x_string(format).into_owned();
        }
        let Self {
            categories,
            values,
            sizes,
            ..
        } = self;
        for cache in categories.iter_mut().chain(values).chain(sizes) {
            if let Some(format) = &mut cache.format {
                *format = unescaped_x_string(format).into_owned();
            }
            for format in cache.point_formats.values_mut() {
                *format = unescaped_x_string(format).into_owned();
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Slot {
    Category,
    Value,
    Size,
}

struct Capture {
    depth: usize,
    kind: CaptureKind,
    text: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CaptureKind {
    Title,
    Axis,
    Label,
}

struct KindBuilder {
    depth: usize,
    kind: Kind,
    bar_dir: Option<String>,
    grouping: Option<String>,
    of_pie: Option<String>,
}

impl KindBuilder {
    fn name(&self) -> String {
        let grouping = match self.grouping.as_deref() {
            Some("stacked") => mark("chart_kind_grouping_stacked"),
            Some("percentStacked") => mark("chart_kind_grouping_percent"),
            _ => "",
        };
        let kind = match self.kind {
            Kind::Area => mark("chart_kind_area"),
            Kind::Area3D => mark("chart_kind_area_3d"),
            Kind::Bar => {
                if self.bar_dir.as_deref() == Some("bar") {
                    mark("chart_kind_bar")
                } else {
                    mark("chart_kind_column")
                }
            }
            Kind::Bar3D => {
                if self.bar_dir.as_deref() == Some("bar") {
                    mark("chart_kind_bar_3d")
                } else {
                    mark("chart_kind_column_3d")
                }
            }
            Kind::Bubble => mark("chart_kind_bubble"),
            Kind::Doughnut => mark("chart_kind_doughnut"),
            Kind::Line => mark("chart_kind_line"),
            Kind::Line3D => mark("chart_kind_line_3d"),
            Kind::OfPie if self.of_pie.as_deref() == Some("bar") => mark("chart_kind_bar_of_pie"),
            Kind::OfPie => mark("chart_kind_pie_of_pie"),
            Kind::Pie => mark("chart_kind_pie"),
            Kind::Pie3D => mark("chart_kind_pie_3d"),
            Kind::Radar => mark("chart_kind_radar"),
            Kind::Scatter => mark("chart_kind_scatter"),
            Kind::Stock => mark("chart_kind_stock"),
            Kind::Surface => mark("chart_kind_surface"),
            Kind::Surface3D => mark("chart_kind_surface_3d"),
        };
        format!("{grouping}{kind}")
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Area,
    Area3D,
    Bar,
    Bar3D,
    Bubble,
    Doughnut,
    Line,
    Line3D,
    OfPie,
    Pie,
    Pie3D,
    Radar,
    Scatter,
    Stock,
    Surface,
    Surface3D,
}

fn kind_of(name: &str) -> Option<Kind> {
    Some(match name {
        "areaChart" => Kind::Area,
        "area3DChart" => Kind::Area3D,
        "barChart" => Kind::Bar,
        "bar3DChart" => Kind::Bar3D,
        "bubbleChart" => Kind::Bubble,
        "doughnutChart" => Kind::Doughnut,
        "lineChart" => Kind::Line,
        "line3DChart" => Kind::Line3D,
        "ofPieChart" => Kind::OfPie,
        "pieChart" => Kind::Pie,
        "pie3DChart" => Kind::Pie3D,
        "radarChart" => Kind::Radar,
        "scatterChart" => Kind::Scatter,
        "stockChart" => Kind::Stock,
        "surfaceChart" => Kind::Surface,
        "surface3DChart" => Kind::Surface3D,
        _ => return None,
    })
}

struct Parser {
    /// The workbook's date system, for a part that does not state its own.
    date1904: bool,
    /// The workbook names a reference can resolve to.
    workbooks: Workbooks,
    part_date1904: Option<bool>,
    /// Whether the part's root was a chart space — a part that is no chart at all is not a chart
    /// with no values.
    root: bool,
    /// The open elements, innermost last: the namespace the part binds and the local name.
    stack: Vec<(Option<&'static str>, String)>,
    /// The prefixes in scope.
    scopes: crate::names::Scopes,
    kinds: Vec<String>,
    kind: Option<KindBuilder>,
    capture: Option<Capture>,
    title: Option<String>,
    texts: Vec<String>,
    labels: Vec<String>,
    more_texts: usize,
    series: Option<Series>,
    series_depth: Option<usize>,
    series_done: Vec<Series>,
    /// How many series the part held past [`max_series`]: counted, never kept.
    more_series: usize,
    /// A date format the part's date axis states for numeric categories.
    date_format: Option<String>,
    slot: Option<(Slot, usize)>,
    /// The slot whose reference is being read, and the depth of its container element.
    ref_slot: Option<(RefSlot, usize)>,
    /// The reference text being read, with the depth of its `c:f` element.
    ref_capture: Option<(RefSlot, usize, String)>,
    point: Option<(usize, usize)>,
    tx_depth: Option<usize>,
    attached: bool,
}

impl Parser {
    fn new(date1904: bool, workbooks: Workbooks) -> Self {
        Self {
            date1904,
            workbooks,
            part_date1904: None,
            root: false,
            stack: Vec::new(),
            scopes: crate::names::Scopes::new(),
            kinds: Vec::new(),
            kind: None,
            capture: None,
            title: None,
            texts: Vec::new(),
            labels: Vec::new(),
            more_texts: 0,
            series: None,
            series_depth: None,
            series_done: Vec::new(),
            more_series: 0,
            date_format: None,
            slot: None,
            ref_slot: None,
            ref_capture: None,
            point: None,
            tx_depth: None,
            attached: false,
        }
    }

    /// The part's content, and whether it stopped short or held a chunk that is not valid UTF-8:
    /// the chart around either loss is read, and the caller names the loss with the part.
    fn run(&mut self, part: &str, xml: &[u8]) -> Result<(bool, bool), ChartLoss> {
        run_xml(self, part, xml)
    }

    fn ancestor(&self, back: usize) -> Option<(Option<&'static str>, &str)> {
        stack_ancestor(&self.stack, back)
    }

    /// Whether the ancestor `back` levels up is `namespace:local`.
    fn ancestor_is(&self, back: usize, namespace: &str, local: &str) -> bool {
        stack_ancestor_is(&self.stack, back, namespace, local)
    }

    /// One element opening, read in the namespace `namespace` it is in. A chart element is only the
    /// chart namespace's own, and only the drawing namespace's paragraphs and breaks separate rich
    /// text.
    #[expect(
        clippy::too_many_lines,
        reason = "one arm per chart element, in a single streaming pass"
    )]
    fn start(
        &mut self,
        event: &BytesStart<'_>,
        name: &str,
        namespace: Option<&'static str>,
    ) -> Result<(), ChartLoss> {
        let depth = self.stack.len();
        if depth > max_depth() {
            return Err(ChartLoss::Part);
        }
        if depth == 1 {
            // The root's namespace says which schema this is: a chart part's own, the extended
            // chart's, or a namespace this reading does not parse — said plainly rather than read
            // as a chart with none. The prefix the part binds it to does not decide.
            match namespace {
                Some("c") if name == "chartSpace" => {}
                _ => return Err(ChartLoss::Part),
            }
            self.root = true;
        }
        // Only the chart namespace's own elements are chart elements, and only the drawing
        // namespace's paragraphs and breaks separate the rich text a chart's title or label holds.
        if namespace == Some("a") && matches!(name, "p" | "br") {
            self.separate();
            return Ok(());
        }
        if namespace != Some("c") {
            return Ok(());
        }
        match name {
            "title" => {
                let kind = if self.ancestor_is(2, "c", "chart") {
                    CaptureKind::Title
                } else {
                    CaptureKind::Axis
                };
                if self.capture.is_none() {
                    self.capture = Some(Capture {
                        depth,
                        kind,
                        text: String::new(),
                    });
                }
            }
            "ser" if self.series.is_none() => {
                if self.series_done.len() < max_series() {
                    self.series = Some(Series::default());
                    self.series_depth = Some(depth);
                } else {
                    self.more_series += 1;
                }
            }
            "tx" => match self.ancestor(2) {
                Some((Some("c"), "ser")) => {
                    self.tx_depth = Some(depth);
                    self.ref_slot = Some((RefSlot::Name, depth));
                }
                Some((Some("c"), "dLbl")) if self.capture.is_none() => {
                    self.capture = Some(Capture {
                        depth,
                        kind: CaptureKind::Label,
                        text: String::new(),
                    });
                }
                _ => {}
            },
            "cat" | "val" | "xVal" | "yVal" | "bubbleSize" => {
                if self.series.is_some() {
                    let (slot, reference) = match name {
                        "cat" => (Slot::Category, RefSlot::Categories),
                        "xVal" => (Slot::Category, RefSlot::X),
                        "val" | "yVal" => (Slot::Value, RefSlot::Values),
                        _ => (Slot::Size, RefSlot::Sizes),
                    };
                    self.slot = Some((slot, depth));
                    self.ref_slot = Some((reference, depth));
                }
            }
            "f" => {
                if let Some((reference, _)) = self.ref_slot
                    && self.series.is_some()
                    && self.ref_capture.is_none()
                {
                    self.ref_capture = Some((reference, depth, String::new()));
                }
            }
            "numCache" | "strCache" | "numLit" | "strLit" => {
                self.open_cache(matches!(name, "numCache" | "numLit"));
            }
            "lvl" => self.open_cache(false),
            "pt" => {
                if self.slot.is_some()
                    && let Some(index) =
                        attr(&self.scopes, event, "idx").and_then(|idx| idx.trim().parse().ok())
                {
                    self.keep_point(index, depth);
                    if let Some(format) = attr(&self.scopes, event, "formatCode") {
                        self.keep_point_format(index, format);
                    }
                }
            }
            "numFmt" => {
                if let Some(format) = attr(&self.scopes, event, "formatCode") {
                    if self.ancestor_is(2, "c", "dateAx") {
                        self.date_format = Some(format);
                    } else if self.ancestor_is(2, "c", "ser")
                        && let Some(series) = self.series.as_mut()
                    {
                        series.format = Some(format);
                    }
                }
            }
            "externalData" => self.attached = true,
            "date1904" => {
                self.part_date1904 = Some(matches!(
                    attr(&self.scopes, event, "val").as_deref(),
                    Some("1" | "true")
                ));
            }
            "barDir" | "grouping" | "ofPieType" => {
                if let Some(kind) = self.kind.as_mut() {
                    let value = attr(&self.scopes, event, "val");
                    match name {
                        "barDir" => kind.bar_dir = value,
                        "grouping" => kind.grouping = value,
                        _ => kind.of_pie = value,
                    }
                }
            }
            _ => {
                if self.ancestor_is(2, "c", "plotArea")
                    && let Some(kind) = kind_of(name)
                {
                    self.kind = Some(KindBuilder {
                        depth,
                        kind,
                        bar_dir: None,
                        grouping: None,
                        of_pie: None,
                    });
                }
            }
        }
        Ok(())
    }

    /// Open the next cache of the series slot being read; a cache outside one (a series' own name,
    /// a title's) is not a value this reading prints.
    fn open_cache(&mut self, numeric: bool) {
        let Some((slot, _)) = self.slot else {
            return;
        };
        let Some(series) = self.series.as_mut() else {
            return;
        };
        let caches = series.slot(slot);
        if caches.len() >= max_points() {
            self.slot = None;
            return;
        }
        caches.push(Cache {
            numeric,
            ..Cache::default()
        });
    }

    /// Keep the point at `index` of the cache now being read — unless the cache already holds
    /// [`max_points`] of them, which the cache counts instead of allocating and formatting. A point
    /// past the cap is read but not kept, so its value reaches nothing.
    fn keep_point(&mut self, index: usize, depth: usize) {
        let Some((slot, _)) = self.slot else {
            return;
        };
        let kept = match self
            .series
            .as_mut()
            .and_then(|series| series.slot(slot).last_mut())
        {
            Some(cache)
                if cache.points.contains_key(&index) || cache.points.len() < max_points() =>
            {
                true
            }
            Some(cache) => {
                cache.more += 1;
                false
            }
            None => false,
        };
        if kept {
            self.point = Some((index, depth));
        }
    }

    /// Keep a point's own number format, when the cache states one on the point.
    fn keep_point_format(&mut self, index: usize, format: String) {
        let Some((slot, _)) = self.slot else {
            return;
        };
        if let Some(series) = self.series.as_mut()
            && let Some(cache) = series.slot(slot).last_mut()
            && cache.numeric
            && (cache.point_formats.contains_key(&index)
                || cache.point_formats.len() < max_points())
        {
            cache.point_formats.insert(index, format);
        }
    }

    /// Start a new line of a captured run of text: a rich-text paragraph and a line break both
    /// separate what came before from what follows.
    fn separate(&mut self) {
        separate_text(&mut self.capture, self.tx_depth, &mut self.series);
    }

    fn target(&mut self) -> Option<&mut String> {
        let depth = self.stack.len();
        let (namespace, leaf) = self.stack.last()?;
        let namespace = *namespace;
        let leaf = leaf.as_str();
        // The text a chart reads is a drawing run (`a:t`) or a chart value (`c:v`); anything else,
        // whatever it is called, is not a text this reading prints.
        let text_leaf = matches!((namespace, leaf), (Some("a"), "t") | (Some("c"), "v"));
        // The reference a series plots: its `c:f` text, whatever leaf holds it.
        if let Some((_, ref_depth, text)) = self.ref_capture.as_mut()
            && *ref_depth <= depth
        {
            return Some(text);
        }
        // A title, an axis title or a data label: its rich text runs and its cached string, never
        // the reference it points at.
        if let Some(capture) = self.capture.as_mut()
            && capture.depth < depth
        {
            return text_leaf.then_some(&mut capture.text);
        }
        if let Some(tx) = self.tx_depth
            && tx < depth
        {
            if !text_leaf {
                return None;
            }
            let series = self.series.as_mut()?;
            return Some(series.name.get_or_insert_with(String::new));
        }
        if namespace == Some("c")
            && leaf == "v"
            && let (Some((index, _)), Some((slot, _))) = (self.point, self.slot)
        {
            let series = self.series.as_mut()?;
            let cache = series.slot(slot).last_mut()?;
            return Some(cache.points.entry(index).or_default());
        }
        match (namespace, leaf) {
            (Some("c"), "formatCode") => {
                let (slot, _) = self.slot?;
                let series = self.series.as_mut()?;
                let cache = series.slot(slot).last_mut()?;
                Some(cache.format.get_or_insert_with(String::new))
            }
            _ => None,
        }
    }

    /// File one finished run of text: the title, an axis title or a data label. The last two are
    /// bounded together, so a label per point cannot crowd the axis titles out or grow the
    /// description without limit.
    fn text_read(&mut self, kind: CaptureKind, text: String) {
        read_text(
            kind,
            text,
            &mut self.title,
            &mut self.texts,
            &mut self.labels,
            &mut self.more_texts,
        );
    }

    fn end(&mut self) {
        let depth = self.stack.len();
        if self
            .capture
            .as_ref()
            .is_some_and(|capture| capture.depth == depth + 1)
            && let Some(capture) = self.capture.take()
        {
            let text = printed_x_string(capture.text.trim());
            if !text.is_empty() {
                self.text_read(capture.kind, text);
            }
        }
        if self.tx_depth == Some(depth + 1) {
            self.tx_depth = None;
        }
        if self
            .ref_slot
            .as_ref()
            .is_some_and(|(_, ref_depth)| *ref_depth == depth + 1)
        {
            self.ref_slot = None;
        }
        if self
            .ref_capture
            .as_ref()
            .is_some_and(|(_, ref_depth, _)| *ref_depth == depth + 1)
            && let Some((slot, _, text)) = self.ref_capture.take()
        {
            let text = text.trim().to_owned();
            if !text.is_empty()
                && let Some(series) = self.series.as_mut()
            {
                let target = series.refs.slot(slot);
                if target.is_none() {
                    *target = Some(text);
                }
            }
        }
        if self
            .slot
            .as_ref()
            .is_some_and(|(_, slot_depth)| *slot_depth == depth + 1)
        {
            self.slot = None;
        }
        if self
            .point
            .as_ref()
            .is_some_and(|(_, point_depth)| *point_depth == depth + 1)
        {
            self.point = None;
        }
        if self
            .kind
            .as_ref()
            .is_some_and(|kind| kind.depth == depth + 1)
            && let Some(kind) = self.kind.take()
        {
            let name = kind.name();
            if !self.kinds.contains(&name) {
                self.kinds.push(name);
            }
        }
        if self.series_depth == Some(depth + 1) {
            self.series_depth = None;
            if let Some(mut series) = self.series.take() {
                series.name = series
                    .name
                    .map(|name| printed_x_string(&name))
                    .filter(|name| !name.is_empty());
                series.decode_formats();
                self.series_done.push(series);
            }
        }
    }

    /// The part's content: the header's kind and the lines under it — its title, its other text and
    /// one line per series, or the mark standing in for the values a series does not carry.
    fn finish(self, part: &str, lost_chunk: bool, cut: bool) -> ChartRead {
        let date1904 = self.part_date1904.unwrap_or(self.date1904);
        let kind = (!self.kinds.is_empty()).then(|| self.kinds.join(mark("chart_kind_separator")));
        let mut series_done = self.series_done;
        if let Some(format) = self.date_format {
            for series in &mut series_done {
                for cache in &mut series.categories {
                    if cache.numeric
                        && cache
                            .format
                            .as_deref()
                            .is_none_or(|format| !numfmt::is_date_format(0, Some(format)))
                    {
                        cache.format = Some(format.clone());
                    }
                }
            }
        }
        finish_chart(
            part,
            lost_chunk,
            cut,
            kind,
            ChartBody {
                title: self.title.as_deref(),
                texts: &self.texts,
                labels: &self.labels,
                more_texts: self.more_texts,
                series: &series_done,
                more_series: self.more_series,
                attached: self.attached,
                workbooks: &self.workbooks,
                date1904,
            },
            |_, _| {},
        )
    }
}

/// The shared body of one chart part: its kind and the lines under it.
#[derive(Clone, Copy)]
struct ChartBody<'a> {
    title: Option<&'a str>,
    texts: &'a [String],
    labels: &'a [String],
    more_texts: usize,
    series: &'a [Series],
    more_series: usize,
    attached: bool,
    workbooks: &'a Workbooks,
    date1904: bool,
}

/// Finish a chart part through the one body both chart parsers share; `decorate` adds the
/// parser-specific facts to each series line.
fn finish_chart(
    part: &str,
    lost_chunk: bool,
    cut: bool,
    kind: Option<String>,
    summary: ChartBody<'_>,
    decorate: impl Fn(&mut String, &Series),
) -> ChartRead {
    let mut body = Vec::new();
    if let Some(title) = summary.title {
        body.push(format!("{} {title}", mark("chart_title")));
    }
    for text in summary.texts {
        body.push(format!("{} {text}", mark("chart_text")));
    }
    for label in summary.labels {
        body.push(format!("{} {label}", mark("chart_label")));
    }
    if summary.more_texts > 0 {
        body.push(chart_excess(summary.more_texts, mark("chart_noun_text")));
    }
    let mut shown = false;
    let mut external = BTreeSet::new();
    for (index, series) in summary.series.iter().enumerate() {
        let (mut line, series_shown) = series_line(
            index,
            series,
            summary.date1904,
            summary.attached,
            summary.workbooks,
            &mut external,
        );
        shown |= series_shown;
        decorate(&mut line, series);
        body.push(line);
    }
    if summary.more_series > 0 {
        body.push(chart_excess(summary.more_series, mark("chart_noun_series")));
    }
    if summary.series.is_empty() {
        // A part naming no series at all says what it does not carry the way a series without
        // values does.
        body.push(values_mark(summary.attached).to_owned());
    }
    if shown {
        body.push(mark("chart_cached_values").to_owned());
    }
    for workbook in external {
        body.push(note("chart_external_workbook", &[("workbook", &workbook)]));
    }
    crate::support::note_ending(&mut body, part, cut, lost_chunk);
    ChartRead::Content { kind, body }
}

/// The mark standing in for values a chart part does not carry.
fn values_mark(attached: bool) -> &'static str {
    if attached {
        mark("chart_values_attached")
    } else {
        mark("chart_no_values")
    }
}

/// A break between two runs of a captured text, unless `text` is empty or already ends in one.
fn push_break(text: &mut String) {
    if !text.is_empty() && !text.ends_with(' ') {
        text.push(' ');
    }
}

/// Whether a cached point is a plotted value or a category/x-value slot. A plotted value is stated
/// number-first; a category or x-value the document states as a date or a label is stated as that
/// date or label, never as a serial number first.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Plotted,
    Category,
}

/// One series' line: its label, then its categories and values — `Jan: 10` where the part carries a
/// category label for the value, the value alone where it does not, and a bubble's size beside its
/// value — or, when the part carries none of its values, the categories it does carry and the mark
/// standing in for them, followed by every reference the series plots. `index` numbers an unnamed
/// series, and the second value says whether its line printed the values it carries.
fn series_line(
    index: usize,
    series: &Series,
    date1904: bool,
    attached: bool,
    workbooks: &Workbooks,
    external: &mut BTreeSet<String>,
) -> (String, bool) {
    let label = chart_series(series.name.as_deref(), index);
    let mut stored = false;
    let series_format = series.format.as_deref();
    let Some(values) = series
        .values
        .first()
        .filter(|cache| !cache.points.is_empty())
    else {
        // The labels the missing values would be keyed by are the chart's own content, so the
        // categories the part carries are still printed.
        let mut categories = Vec::new();
        for point_index in series
            .categories
            .first()
            .map(|cache| cache.points.keys())
            .into_iter()
            .flatten()
        {
            let (category, category_stored) =
                category_label(&series.categories, *point_index, date1904);
            stored |= category_stored;
            categories.extend(category);
        }
        let categories = categories.join(", ");
        let mut line = if categories.is_empty() {
            format!("{label} {}", values_mark(attached))
        } else {
            note(
                "chart_series_missing",
                &[
                    ("label", &label),
                    ("categories", &categories),
                    ("mark", values_mark(attached)),
                ],
            )
        };
        if stored {
            line.push_str(mark("number_stored_mark"));
        }
        append_references(&mut line, series, workbooks, external);
        return (line, false);
    };
    let mut points = Vec::new();
    for point_index in values.points.keys() {
        let Some((value, value_stored)) =
            point_text(values, *point_index, date1904, Role::Plotted, series_format)
        else {
            continue;
        };
        stored |= value_stored;
        let (category, category_stored) =
            category_label(&series.categories, *point_index, date1904);
        stored |= category_stored;
        let mut point = match category {
            Some(category) => note(
                "chart_series_point",
                &[("category", &category), ("value", &value)],
            ),
            None => value,
        };
        if let Some((size, size_stored)) = series.sizes.first().and_then(|cache| {
            point_text(cache, *point_index, date1904, Role::Plotted, series_format)
        }) {
            stored |= size_stored;
            let _ = write!(point, " {}", chart_size(&size));
        }
        points.push(point);
    }
    let mut line = note(
        "chart_series_line",
        &[("label", &label), ("points", &points.join(", "))],
    );
    if values.more > 0 {
        let _ = write!(
            line,
            "{}",
            note(
                "chart_series_excess",
                &[("count", &values.more.to_string())],
            )
        );
    }
    if stored {
        line.push_str(mark("number_stored_mark"));
    }
    append_references(&mut line, series, workbooks, external);
    (line, true)
}

/// Append every reference the series plots, in the order the values, categories, x-values, sizes
/// and name are stated, each reduced to the workbook's own name and never to a path. A reference
/// into another workbook is named in `external`.
fn append_references(
    line: &mut String,
    series: &Series,
    workbooks: &Workbooks,
    external: &mut BTreeSet<String>,
) {
    let slots = [
        (RefSlot::Values, series.refs.values.as_deref()),
        (RefSlot::Categories, series.refs.categories.as_deref()),
        (RefSlot::X, series.refs.x_values.as_deref()),
        (RefSlot::Sizes, series.refs.sizes.as_deref()),
        (RefSlot::Name, series.refs.name.as_deref()),
    ];
    for (slot, raw) in slots {
        let Some(raw) = raw else {
            continue;
        };
        let (reference, workbook) = format_reference(raw, workbooks);
        if let Some(workbook) = workbook {
            external.insert(workbook);
        }
        let _ = write!(line, "{}", note(slot.mark(), &[("reference", &reference)]));
    }
}

/// The workbook names a chart's references can resolve to: the workbook the package carries beside
/// the chart, and the workbooks its external links name by one-based index.
#[derive(Default)]
struct Workbooks {
    carried: Option<String>,
    external: Rc<HashMap<usize, String>>,
}

/// One reference reduced to the workbook's own name and never to a path: `Book1.xlsx: Sheet1!$A$1`
/// where it names a workbook, the sheet reference alone where it does not. A workbook the package
/// carries is named as that workbook; any other named workbook is returned as external.
fn format_reference(raw: &str, workbooks: &Workbooks) -> (String, Option<String>) {
    let raw = raw.trim();
    if raw.is_empty() {
        return (String::new(), None);
    }
    if let Some((workbook, sheet)) = split_workbook(raw) {
        let (name, external) = match workbook {
            WorkbookRef::Named(name) => {
                let external =
                    (workbooks.carried.as_deref() != Some(name.as_str())).then(|| name.clone());
                (name, external)
            }
            WorkbookRef::Indexed(raw) => {
                let index = raw.parse::<usize>().ok();
                let resolved = index.and_then(|index| workbooks.external.get(&index).cloned());
                if let Some(name) = resolved {
                    let external =
                        (workbooks.carried.as_deref() != Some(name.as_str())).then(|| name.clone());
                    (name, external)
                } else if index.is_some()
                    && let Some(carried) = workbooks.carried.as_deref()
                {
                    (carried.to_owned(), None)
                } else {
                    let index = format!("[{raw}]");
                    (index.clone(), Some(index))
                }
            }
        };
        return (one_line(format!("{name}: {sheet}")), external.map(one_line));
    }
    match workbooks.carried.as_deref() {
        Some(workbook) => (one_line(format!("{workbook}: {raw}")), None),
        None => (one_line(raw.to_owned()), None),
    }
}

/// A workbook named by a reference: its own base name, or an external-link index.
enum WorkbookRef {
    Named(String),
    Indexed(String),
}

/// Split `[workbook]sheet!range` — with an optional path and quote around the sheet — into the
/// workbook's own base name (or external-link index) and the sheet reference, never keeping a path.
fn split_workbook(raw: &str) -> Option<(WorkbookRef, String)> {
    let open = raw.find('[')?;
    let close = raw[open + 1..].find(']')? + open + 1;
    let inside = raw[open + 1..close].trim();
    let name = inside
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(inside)
        .trim()
        .to_owned();
    if name.is_empty() {
        return None;
    }
    let workbook = if name.chars().all(|c| c.is_ascii_digit()) {
        WorkbookRef::Indexed(name)
    } else {
        WorkbookRef::Named(name)
    };
    let rest = &raw[close + 1..];
    let (sheet_raw, range) = match rest.find('!') {
        Some(bang) => (&rest[..bang], Some(&rest[bang + 1..])),
        None => (rest, None),
    };
    let sheet_name = sheet_raw.trim().trim_matches('\'').trim();
    let sheet = if sheet_name.chars().any(|c| !c.is_alphanumeric() && c != '_') {
        format!("'{sheet_name}'")
    } else {
        sheet_name.to_owned()
    };
    let sheet = match range {
        Some(range) => format!("{sheet}!{range}"),
        None => sheet,
    };
    Some((workbook, sheet))
}

/// One cached point as the reading shows it: a number through the shared number-first rule under the
/// point's, the series' or the cache's format — the stored text where that format cannot be
/// reproduced, which the second value says — or the text the part wrote. A category or x-value the
/// document states as a date is shown as that date alone.
fn point_text(
    cache: &Cache,
    index: usize,
    date1904: bool,
    role: Role,
    series_format: Option<&str>,
) -> Option<(String, bool)> {
    let stored = cache.points.get(&index)?;
    // The cache's own values are the same `ST_Xstring` a cell's are, so the escape is undone before
    // the text is shown, exactly as a cell's value is read.
    let written = || printed_x_string(stored.trim());
    if !cache.numeric {
        return Some((written(), false));
    }
    let format = cache.format_at(index, series_format);
    if role == Role::Category
        && format.is_some_and(|format| numfmt::is_date_format(0, Some(format)))
    {
        let display = stored
            .trim()
            .parse::<f64>()
            .ok()
            .and_then(|value| numfmt::display(value, 0, format, date1904));
        return Some(display.map_or_else(|| (written(), true), |text| (text, false)));
    }
    match stored.trim().parse::<f64>() {
        Ok(value) => Some(match stated_number(value, 0, format, date1904) {
            Some(text) => (text, false),
            None => (written(), true),
        }),
        Err(_) => Some((written(), false)),
    }
}

/// The label of the point at `index`: the innermost level's own entry for it, with each coarser
/// level's label — the last one at or before the index, since a group label spans the points under
/// it — in front of it (`East / Q1`). A single level is just its own entry, and an empty label is
/// no label. The second value says whether a label is shown as stored.
fn category_label(levels: &[Cache], index: usize, date1904: bool) -> (Option<String>, bool) {
    let Some((innermost, coarse)) = levels.split_first() else {
        return (None, false);
    };
    let mut parts: Vec<String> = Vec::new();
    let mut stored = false;
    for level in coarse.iter().rev() {
        if let Some((group, _)) = level.points.range(..=index).next_back()
            && let Some((text, level_stored)) =
                point_text(level, *group, date1904, Role::Category, None)
            && !text.is_empty()
        {
            stored |= level_stored;
            parts.push(text);
        }
    }
    if let Some((text, level_stored)) = point_text(innermost, index, date1904, Role::Category, None)
        && !text.is_empty()
    {
        stored |= level_stored;
        parts.push(text);
    }
    if parts.is_empty() {
        (None, stored)
    } else {
        (Some(parts.join(mark("chart_label_separator"))), stored)
    }
}

/// One dimension of an extended chart's data: its type, the cells it points at and the levels it
/// caches.
struct ExDim {
    numeric: bool,
    kind: String,
    reference: Option<String>,
    levels: Vec<Cache>,
}

/// The dimensions of one extended chart data entry.
struct ExData {
    dims: Vec<ExDim>,
}

/// Where a captured `cx:f` reference belongs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ExRefTarget {
    Dim,
    SeriesName,
}

/// The extended chart reader: the `cx:` schema, whose layout facts and cached values are read
/// without computing any of them.
struct ExParser {
    date1904: bool,
    workbooks: Workbooks,
    part_date1904: Option<bool>,
    root: bool,
    stack: Vec<(Option<&'static str>, String)>,
    scopes: crate::names::Scopes,
    title: Option<String>,
    texts: Vec<String>,
    labels: Vec<String>,
    more_texts: usize,
    capture: Option<Capture>,
    tx_depth: Option<usize>,
    series: Option<Series>,
    series_depth: Option<usize>,
    series_done: Vec<Series>,
    more_series: usize,
    data: BTreeMap<String, ExData>,
    current_data: Option<(String, ExData)>,
    current_dim: Option<(ExDim, usize)>,
    lvl_depth: Option<usize>,
    pt_capture: Option<(usize, String)>,
    ref_capture: Option<(ExRefTarget, usize, String)>,
    bin_capture: Option<(bool, usize, String)>,
    attached: bool,
}

impl ExParser {
    fn new(date1904: bool, workbooks: Workbooks) -> Self {
        Self {
            date1904,
            workbooks,
            part_date1904: None,
            root: false,
            stack: Vec::new(),
            scopes: crate::names::Scopes::new(),
            title: None,
            texts: Vec::new(),
            labels: Vec::new(),
            more_texts: 0,
            capture: None,
            tx_depth: None,
            series: None,
            series_depth: None,
            series_done: Vec::new(),
            more_series: 0,
            data: BTreeMap::new(),
            current_data: None,
            current_dim: None,
            lvl_depth: None,
            pt_capture: None,
            ref_capture: None,
            bin_capture: None,
            attached: false,
        }
    }

    fn ancestor_is(&self, back: usize, namespace: &str, local: &str) -> bool {
        stack_ancestor_is(&self.stack, back, namespace, local)
    }

    fn run(&mut self, part: &str, xml: &[u8]) -> Result<(bool, bool), ChartLoss> {
        run_xml(self, part, xml)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one arm per extended chart element, in a single streaming pass"
    )]
    fn start(
        &mut self,
        event: &BytesStart<'_>,
        name: &str,
        namespace: Option<&'static str>,
    ) -> Result<(), ChartLoss> {
        let depth = self.stack.len();
        if depth > max_depth() {
            return Err(ChartLoss::Part);
        }
        if depth == 1 {
            if namespace != Some("cx") || name != "chartSpace" {
                return Err(ChartLoss::Part);
            }
            self.root = true;
        }
        if namespace == Some("a") && matches!(name, "p" | "br") {
            self.separate();
            return Ok(());
        }
        if namespace != Some("cx") {
            return Ok(());
        }
        match name {
            "title" => {
                let kind = if self.ancestor_is(2, "cx", "chart") {
                    CaptureKind::Title
                } else {
                    CaptureKind::Axis
                };
                if self.capture.is_none() {
                    self.capture = Some(Capture {
                        depth,
                        kind,
                        text: String::new(),
                    });
                }
            }
            "data" if self.ancestor_is(2, "cx", "chartData") => {
                let id = attr(&self.scopes, event, "id").unwrap_or_default();
                self.current_data = Some((id, ExData { dims: Vec::new() }));
            }
            "strDim" | "numDim" => {
                if self
                    .current_data
                    .as_ref()
                    .is_some_and(|(_, data)| data.dims.len() < max_points())
                {
                    let kind = attr(&self.scopes, event, "type").unwrap_or_default();
                    self.current_dim = Some((
                        ExDim {
                            numeric: name == "numDim",
                            kind,
                            reference: None,
                            levels: Vec::new(),
                        },
                        depth,
                    ));
                }
            }
            "lvl" => {
                if let Some((dim, _)) = self.current_dim.as_mut()
                    && dim.levels.len() < max_points()
                {
                    dim.levels.push(Cache {
                        numeric: dim.numeric,
                        format: attr(&self.scopes, event, "formatCode"),
                        ..Cache::default()
                    });
                    self.lvl_depth = Some(depth);
                } else {
                    self.lvl_depth = None;
                }
            }
            "pt" => {
                if self.lvl_depth.is_some()
                    && let Some(index) =
                        attr(&self.scopes, event, "idx").and_then(|idx| idx.trim().parse().ok())
                    && let Some((dim, _)) = self.current_dim.as_mut()
                    && let Some(cache) = dim.levels.last_mut()
                {
                    if cache.points.contains_key(&index) || cache.points.len() < max_points() {
                        self.pt_capture = Some((index, String::new()));
                    } else {
                        cache.more += 1;
                    }
                    if let Some(format) = attr(&self.scopes, event, "formatCode")
                        && cache.numeric
                        && (cache.point_formats.contains_key(&index)
                            || cache.point_formats.len() < max_points())
                    {
                        cache.point_formats.insert(index, format);
                    }
                }
            }
            "series" if self.series.is_none() => {
                if self.series_done.len() < max_series() {
                    let layout_id = attr(&self.scopes, event, "layoutId");
                    self.series = Some(Series {
                        layout_id,
                        ..Series::default()
                    });
                    self.series_depth = Some(depth);
                } else {
                    self.more_series += 1;
                }
            }
            "tx" => {
                if self.ancestor_is(2, "cx", "series") {
                    self.tx_depth = Some(depth);
                }
            }
            "dataId" => {
                if let Some(series) = self.series.as_mut() {
                    series.data_id = attr(&self.scopes, event, "val");
                }
            }
            "numFmt" => {
                if let Some(format) = attr(&self.scopes, event, "formatCode")
                    && self.ancestor_is(2, "cx", "series")
                    && let Some(series) = self.series.as_mut()
                {
                    series.format = Some(format);
                }
            }
            "f" => {
                if let Some((_, _)) = self.current_dim.as_ref() {
                    if self.ref_capture.is_none() {
                        self.ref_capture = Some((ExRefTarget::Dim, depth, String::new()));
                    }
                } else if self.tx_depth.is_some() && self.ref_capture.is_none() {
                    self.ref_capture = Some((ExRefTarget::SeriesName, depth, String::new()));
                }
            }
            "binning" => {
                if self.ancestor_is(2, "cx", "layoutPr")
                    && let Some(series) = self.series.as_mut()
                {
                    series.layout.binning = Some(Binning {
                        interval_closed: attr(&self.scopes, event, "intervalClosed"),
                        underflow: attr(&self.scopes, event, "underflow"),
                        overflow: attr(&self.scopes, event, "overflow"),
                        ..Binning::default()
                    });
                }
            }
            "binSize" | "binCount" => {
                if self
                    .series
                    .as_ref()
                    .is_some_and(|s| s.layout.binning.is_some())
                {
                    if let Some(value) = attr(&self.scopes, event, "val") {
                        if let Some(series) = self.series.as_mut()
                            && let Some(binning) = series.layout.binning.as_mut()
                        {
                            if name == "binSize" {
                                binning.size = Some(value);
                            } else {
                                binning.count = Some(value);
                            }
                        }
                    } else {
                        self.bin_capture = Some((name == "binSize", depth, String::new()));
                    }
                }
            }
            "idx" => {
                if self.ancestor_is(2, "cx", "subtotals")
                    && let Some(series) = self.series.as_mut()
                    && let Some(value) = attr(&self.scopes, event, "val")
                    && series.layout.subtotals.len() < max_points()
                {
                    series.layout.subtotals.push(value);
                }
            }
            "statistics" => {
                if self.ancestor_is(2, "cx", "layoutPr")
                    && let Some(series) = self.series.as_mut()
                {
                    series.layout.quartile = attr(&self.scopes, event, "quartileMethod");
                }
            }
            "externalData" => self.attached = true,
            "date1904" => {
                self.part_date1904 = Some(matches!(
                    attr(&self.scopes, event, "val").as_deref(),
                    Some("1" | "true")
                ));
            }
            _ => {}
        }
        Ok(())
    }

    fn separate(&mut self) {
        separate_text(&mut self.capture, self.tx_depth, &mut self.series);
    }

    fn target(&mut self) -> Option<&mut String> {
        let depth = self.stack.len();
        let (namespace, leaf) = self.stack.last()?;
        let namespace = *namespace;
        let leaf = leaf.as_str();
        if let Some((_, ref_depth, text)) = self.ref_capture.as_mut()
            && *ref_depth <= depth
        {
            return Some(text);
        }
        if let Some((_, bin_depth, text)) = self.bin_capture.as_mut()
            && *bin_depth <= depth
        {
            return Some(text);
        }
        if let Some((_, text)) = self.pt_capture.as_mut()
            && self.lvl_depth.is_some()
        {
            return Some(text);
        }
        let text_leaf = matches!((namespace, leaf), (Some("a"), "t") | (Some("cx"), "v"));
        if let Some(capture) = self.capture.as_mut()
            && capture.depth < depth
        {
            return text_leaf.then_some(&mut capture.text);
        }
        if let Some(tx) = self.tx_depth
            && tx < depth
        {
            if !text_leaf {
                return None;
            }
            let series = self.series.as_mut()?;
            return Some(series.name.get_or_insert_with(String::new));
        }
        None
    }

    fn end(&mut self) {
        let depth = self.stack.len();
        if self
            .capture
            .as_ref()
            .is_some_and(|capture| capture.depth == depth + 1)
            && let Some(capture) = self.capture.take()
        {
            let text = printed_x_string(capture.text.trim());
            if !text.is_empty() {
                self.text_read(capture.kind, text);
            }
        }
        if self.tx_depth == Some(depth + 1) {
            self.tx_depth = None;
        }
        if self
            .ref_capture
            .as_ref()
            .is_some_and(|(_, ref_depth, _)| *ref_depth == depth + 1)
            && let Some((target, _, text)) = self.ref_capture.take()
        {
            let text = text.trim().to_owned();
            if !text.is_empty() {
                match target {
                    ExRefTarget::Dim => {
                        if let Some((dim, _)) = self.current_dim.as_mut()
                            && dim.reference.is_none()
                        {
                            dim.reference = Some(text);
                        }
                    }
                    ExRefTarget::SeriesName => {
                        if let Some(series) = self.series.as_mut()
                            && series.refs.name.is_none()
                        {
                            series.refs.name = Some(text);
                        }
                    }
                }
            }
        }
        if self
            .bin_capture
            .as_ref()
            .is_some_and(|(_, bin_depth, _)| *bin_depth == depth + 1)
            && let Some((is_size, _, text)) = self.bin_capture.take()
            && let Some(series) = self.series.as_mut()
            && let Some(binning) = series.layout.binning.as_mut()
        {
            let text = text.trim().to_owned();
            if !text.is_empty() {
                if is_size {
                    binning.size = Some(text);
                } else {
                    binning.count = Some(text);
                }
            }
        }
        if self
            .pt_capture
            .as_ref()
            .is_some_and(|_| self.lvl_depth == Some(depth))
            && let Some((index, text)) = self.pt_capture.take()
            && let Some((dim, _)) = self.current_dim.as_mut()
            && let Some(cache) = dim.levels.last_mut()
        {
            cache.points.insert(index, text);
        }
        if self.lvl_depth == Some(depth + 1) {
            self.lvl_depth = None;
        }
        self.close_dim_and_data(depth);
        if self.series_depth == Some(depth + 1) {
            self.series_depth = None;
            if let Some(mut series) = self.series.take() {
                series.name = series
                    .name
                    .map(|name| printed_x_string(&name))
                    .filter(|name| !name.is_empty());
                self.series_done.push(series);
            }
        }
    }

    /// Close the current data dimension and chart data entry when their elements end.
    fn close_dim_and_data(&mut self, depth: usize) {
        if self
            .current_dim
            .as_ref()
            .is_some_and(|(_, dim_depth)| *dim_depth == depth + 1)
            && let Some((dim, _)) = self.current_dim.take()
            && let Some((_, data)) = self.current_data.as_mut()
            && data.dims.len() < max_points()
        {
            data.dims.push(dim);
        }
        if self
            .current_data
            .as_ref()
            .is_some_and(|(_, _)| self.ancestor_is(1, "cx", "chartData"))
            && let Some((id, data)) = self.current_data.take()
        {
            if self.data.contains_key(&id) || self.data.len() < max_series() {
                self.data.insert(id, data);
            } else {
                self.more_series += 1;
            }
        }
    }

    fn text_read(&mut self, kind: CaptureKind, text: String) {
        read_text(
            kind,
            text,
            &mut self.title,
            &mut self.texts,
            &mut self.labels,
            &mut self.more_texts,
        );
    }

    fn finish(mut self, part: &str, lost_chunk: bool, cut: bool) -> ChartRead {
        let date1904 = self.part_date1904.unwrap_or(self.date1904);
        if self.series_done.is_empty() {
            for id in self.data.keys() {
                self.series_done.push(Series {
                    data_id: Some(id.clone()),
                    ..Series::default()
                });
            }
        }
        for series in &mut self.series_done {
            resolve_ex_data(series, &self.data);
            series.decode_formats();
        }
        let mut kinds: Vec<String> = Vec::new();
        for series in &self.series_done {
            if let Some(kind) = ex_kind(series)
                && !kinds.contains(&kind)
            {
                kinds.push(kind);
            }
        }
        let kind = (!kinds.is_empty()).then(|| kinds.join(mark("chart_kind_separator")));
        finish_chart(
            part,
            lost_chunk,
            cut,
            kind,
            ChartBody {
                title: self.title.as_deref(),
                texts: &self.texts,
                labels: &self.labels,
                more_texts: self.more_texts,
                series: &self.series_done,
                more_series: self.more_series,
                attached: self.attached,
                workbooks: &self.workbooks,
                date1904,
            },
            append_layout_facts,
        )
    }
}

/// Resolve an extended series' data identifier against the chart's data dimensions.
fn resolve_ex_data(series: &mut Series, data: &BTreeMap<String, ExData>) {
    let Some(id) = series.data_id.as_deref() else {
        return;
    };
    let Some(entry) = data.get(id) else {
        return;
    };
    for dim in &entry.dims {
        let levels = dim.levels.len();
        if levels > series.layout.levels {
            series.layout.levels = levels;
        }
        match dim.kind.as_str() {
            "cat" => {
                series.categories.extend(dim.levels.iter().cloned());
                if series.refs.categories.is_none() {
                    series.refs.categories.clone_from(&dim.reference);
                }
            }
            "val" | "y" => {
                series.values.extend(dim.levels.iter().cloned());
                if series.refs.values.is_none() {
                    series.refs.values.clone_from(&dim.reference);
                }
            }
            "x" => {
                series.categories.extend(dim.levels.iter().cloned());
                if series.refs.x_values.is_none() {
                    series.refs.x_values.clone_from(&dim.reference);
                }
            }
            "size" => {
                series.sizes.extend(dim.levels.iter().cloned());
                if series.refs.sizes.is_none() {
                    series.refs.sizes.clone_from(&dim.reference);
                }
            }
            _ => {}
        }
    }
}

macro_rules! chart_visitor {
    ($parser:ident) => {
        impl ChartVisitor for $parser {
            fn scopes_mut(&mut self) -> &mut crate::names::Scopes {
                &mut self.scopes
            }

            fn stack_mut(&mut self) -> &mut Vec<(Option<&'static str>, String)> {
                &mut self.stack
            }

            fn root(&self) -> bool {
                self.root
            }

            fn start_event(
                &mut self,
                event: &BytesStart<'_>,
                name: &str,
                namespace: Option<&'static str>,
            ) -> Result<(), ChartLoss> {
                self.start(event, name, namespace)
            }

            fn end_event(&mut self) {
                self.end();
            }

            fn text_target(&mut self) -> Option<&mut String> {
                self.target()
            }
        }
    };
}

chart_visitor!(Parser);
chart_visitor!(ExParser);

/// The kind one extended series' recorded layout facts state: its layout, refined by binning, a
/// Pareto line, subtotals or a quartile method. A series that records no layout has no named kind.
fn ex_kind(series: &Series) -> Option<String> {
    let layout = series.layout_id.as_deref().filter(|id| !id.is_empty())?;
    if series.layout.binning.is_some() {
        return Some(mark("chart_kind_histogram").to_owned());
    }
    if layout == "paretoLine" {
        return Some(mark("chart_kind_pareto_line").to_owned());
    }
    if !series.layout.subtotals.is_empty() {
        return Some(mark("chart_kind_waterfall").to_owned());
    }
    if series.layout.quartile.is_some() {
        return Some(mark("chart_kind_box_whisker").to_owned());
    }
    let (grouping, kind) = match layout {
        "clusteredColumn" | "column" => ("", mark("chart_kind_column")),
        "stackedColumn" => (
            mark("chart_kind_grouping_stacked"),
            mark("chart_kind_column"),
        ),
        "percentStackedColumn" => (
            mark("chart_kind_grouping_percent"),
            mark("chart_kind_column"),
        ),
        "clusteredBar" | "bar" => ("", mark("chart_kind_bar")),
        "stackedBar" => (mark("chart_kind_grouping_stacked"), mark("chart_kind_bar")),
        "percentStackedBar" => (mark("chart_kind_grouping_percent"), mark("chart_kind_bar")),
        "clusteredColumn3D" => ("", mark("chart_kind_column_3d")),
        "stackedColumn3D" => (
            mark("chart_kind_grouping_stacked"),
            mark("chart_kind_column_3d"),
        ),
        "percentStackedColumn3D" => (
            mark("chart_kind_grouping_percent"),
            mark("chart_kind_column_3d"),
        ),
        "clusteredBar3D" => ("", mark("chart_kind_bar_3d")),
        "stackedBar3D" => (
            mark("chart_kind_grouping_stacked"),
            mark("chart_kind_bar_3d"),
        ),
        "percentStackedBar3D" => (
            mark("chart_kind_grouping_percent"),
            mark("chart_kind_bar_3d"),
        ),
        "line" | "lineMarker" | "clusteredLine" => ("", mark("chart_kind_line")),
        "stackedLine" | "stackedLineMarker" => {
            (mark("chart_kind_grouping_stacked"), mark("chart_kind_line"))
        }
        "percentStackedLine" | "percentStackedLineMarker" => {
            (mark("chart_kind_grouping_percent"), mark("chart_kind_line"))
        }
        "line3D" => ("", mark("chart_kind_line_3d")),
        "scatter" | "scatterMarker" | "scatterSmooth" | "scatterSmoothMarker" => {
            ("", mark("chart_kind_scatter"))
        }
        "bubble" | "bubble3D" => ("", mark("chart_kind_bubble")),
        "pie" => ("", mark("chart_kind_pie")),
        "pie3D" => ("", mark("chart_kind_pie_3d")),
        "doughnut" => ("", mark("chart_kind_doughnut")),
        "radar" => ("", mark("chart_kind_radar")),
        "stock" => ("", mark("chart_kind_stock")),
        "surface" => ("", mark("chart_kind_surface")),
        "surface3D" => ("", mark("chart_kind_surface_3d")),
        "area" => ("", mark("chart_kind_area")),
        "area3D" => ("", mark("chart_kind_area_3d")),
        "boxWhisker" => ("", mark("chart_kind_box_whisker")),
        "funnel" => ("", mark("chart_kind_funnel")),
        "sunburst" => ("", mark("chart_kind_sunburst")),
        "treemap" => ("", mark("chart_kind_treemap")),
        "waterfall" => ("", mark("chart_kind_waterfall")),
        "histogram" => ("", mark("chart_kind_histogram")),
        _ => return None,
    };
    Some(format!("{grouping}{kind}"))
}

/// Append the recorded layout facts a series states, never computed ones.
fn append_layout_facts(line: &mut String, series: &Series) {
    if series.layout.levels > 0 {
        let _ = write!(
            line,
            "{}",
            note(
                "chart_levels_line",
                &[("levels", &series.layout.levels.to_string())],
            )
        );
    }
    if let Some(binning) = &series.layout.binning {
        let mut settings = Vec::new();
        if let Some(size) = &binning.size {
            settings.push(note("chart_bin_size", &[("value", size)]));
        }
        if let Some(count) = &binning.count {
            settings.push(note("chart_bin_count", &[("value", count)]));
        }
        if let Some(side) = &binning.interval_closed {
            match side.as_str() {
                "l" => settings.push(mark("chart_bin_interval_left").to_owned()),
                "r" => settings.push(mark("chart_bin_interval_right").to_owned()),
                _ => {}
            }
        }
        for (value, key) in [
            (&binning.underflow, "chart_bin_underflow"),
            (&binning.overflow, "chart_bin_overflow"),
        ] {
            if let Some(value) = value {
                let value = if value == "auto" {
                    mark("chart_bin_automatic")
                } else {
                    value
                };
                settings.push(note(key, &[("value", value)]));
            }
        }
        if !settings.is_empty() {
            let _ = write!(
                line,
                "{}",
                note("chart_binning_line", &[("settings", &settings.join(", "))])
            );
        }
    }
    if !series.layout.subtotals.is_empty() {
        let _ = write!(
            line,
            "{}",
            note(
                "chart_subtotals_line",
                &[("indices", &series.layout.subtotals.join(", "))],
            )
        );
    }
    if let Some(method) = &series.layout.quartile {
        let _ = write!(
            line,
            "{}",
            note("chart_quartile_line", &[("method", method)])
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chart_space(plot: &str, chart: &str, space: &str) -> String {
        format!(
            r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">{space}<c:chart>{chart}<c:plotArea>{plot}</c:plotArea></c:chart></c:chartSpace>"#
        )
    }

    fn series(name: &str, categories: &[&str], values: &[&str]) -> String {
        let categories = cache("strCache", None, categories);
        let values = cache("numCache", None, values);
        format!(
            r#"<c:ser><c:tx><c:strRef><c:f>Sheet1!$B$1</c:f><c:strCache><c:pt idx="0"><c:v>{name}</c:v></c:pt></c:strCache></c:strRef></c:tx><c:cat>{categories}</c:cat><c:val>{values}</c:val></c:ser>"#
        )
    }

    fn cache(kind: &str, format: Option<&str>, points: &[&str]) -> String {
        let format = format.map_or_else(String::new, |format| {
            format!("<c:formatCode>{format}</c:formatCode>")
        });
        let mut cached = String::new();
        for (index, value) in points.iter().enumerate() {
            let _ = write!(cached, r#"<c:pt idx="{index}"><c:v>{value}</c:v></c:pt>"#);
        }
        format!(r"<c:{kind}>{format}{cached}</c:{kind}>")
    }

    /// The part name every fixture is read as: a chart part's own name, which a fault line states.
    const PART: &str = "word/charts/chart1.xml";

    fn lines_of(xml: &str) -> Vec<String> {
        read_part(PART, xml.as_bytes(), false, Workbooks::default()).lines(1, None)
    }

    /// A chart's content is printed as its kind, its title, its other text and one line per series
    /// of category and value. A rich-text title keeps its paragraphs apart, and a data label's own
    /// text prints under its own label, so a model can tell it from an axis title.
    #[test]
    fn a_chart_is_described_by_its_kind_title_and_series() {
        let plot = format!(
            r#"<c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:ser><c:tx><c:strRef><c:f>Sheet1!$B$1</c:f><c:strCache><c:pt idx="0"><c:v>Revenue</c:v></c:pt></c:strCache></c:strRef></c:tx><c:cat>{}</c:cat><c:val>{}</c:val></c:ser>{}</c:barChart><c:catAx><c:title><c:tx><c:rich><a:p><a:r><a:t>Month</a:t></a:r></a:p></c:rich></c:tx></c:title></c:catAx>"#,
            cache("strCache", None, &["Jan", "Feb"]),
            cache("numCache", Some("General"), &["10", "20"]),
            series("Cost", &["Jan", "Feb"], &["4", "8"]),
        );
        let title = r"<c:title><c:tx><c:rich><a:p><a:r><a:t>Sales by region</a:t></a:r></a:p></c:rich></c:tx></c:title>";
        let labelled = format!(
            r#"<c:barChart><c:barDir val="col"/><c:ser>{}</c:ser><c:dLbls><c:dLbl><c:tx><c:rich><a:p><a:r><a:t>Peak</a:t></a:r></a:p></c:rich></c:tx></c:dLbl></c:dLbls></c:barChart>"#,
            r#"<c:val><c:numCache><c:pt idx="0"><c:v>10</c:v></c:pt></c:numCache></c:val>"#,
        );
        let rich_title = r"<c:title><c:tx><c:rich><a:p><a:r><a:t>Sales</a:t></a:r></a:p><a:p><a:r><a:t>by region</a:t></a:r></a:p></c:rich></c:tx></c:title>";
        for (label, xml, shown) in [
            (
                "a kind, a title, an axis text and two series",
                chart_space(&plot, title, ""),
                &[
                    "Chart 1 (column chart):",
                    "  Title: Sales by region",
                    "  Text: Month",
                    "  Series \"Revenue\": Jan: 10, Feb: 20; name: Sheet1!$B$1",
                    "  Series \"Cost\": Jan: 4, Feb: 8; name: Sheet1!$B$1",
                    "  the values shown are the last values the chart used",
                ][..],
            ),
            (
                "a rich-text title and a data label kept apart",
                chart_space(&labelled, rich_title, ""),
                &[
                    "Chart 1 (column chart):",
                    "  Title: Sales by region",
                    "  Label: Peak",
                    "  Series 1: 10",
                    "  the values shown are the last values the chart used",
                ][..],
            ),
        ] {
            assert_eq!(lines_of(&xml), shown, "{label}");
        }
    }

    /// The cache's own format decides how a value is shown, so a date reads as a date; a format the
    /// reading cannot reproduce shows the stored number, under the mark a spreadsheet cell carries,
    /// once for the series.
    #[test]
    fn a_cached_value_keeps_its_own_number_format() {
        let dates = cache("numCache", Some("mmm-yy"), &["45200", "45231"]);
        let shares = cache("numCache", Some("0.00%"), &["0.25", "0.5"]);
        let formatted = format!(
            r#"<c:lineChart><c:ser><c:tx><c:strRef><c:strCache><c:pt idx="0"><c:v>Sales</c:v></c:pt></c:strCache></c:strRef></c:tx><c:cat>{dates}</c:cat><c:val>{shares}</c:val></c:ser></c:lineChart>"#
        );
        let values = cache("numCache", Some("0.00 @"), &["1.5"]);
        let unreproduced = format!(
            r#"<c:pieChart><c:ser><c:tx><c:strRef><c:strCache><c:pt idx="0"><c:v>Share</c:v></c:pt></c:strCache></c:strRef></c:tx><c:val>{values}</c:val></c:ser></c:pieChart>"#
        );
        for (label, xml, shown) in [
            (
                "a date and a percentage",
                chart_space(&formatted, "", ""),
                &[
                    "Chart 1 (line chart):",
                    "  Series \"Sales\": Oct-23: 0.25 (25.00%), Nov-23: 0.5 (50.00%)",
                    "  the values shown are the last values the chart used",
                ][..],
            ),
            (
                "a format this reading does not reproduce",
                chart_space(&unreproduced, "", ""),
                &[
                    "Chart 1 (pie chart):",
                    "  Series \"Share\": 1.5 (stored number, format not shown)",
                    "  the values shown are the last values the chart used",
                ][..],
            ),
        ] {
            assert_eq!(lines_of(&xml), shown, "{label}");
        }
    }

    /// A data label's number format never overrides a value or date category format.
    #[test]
    fn a_data_label_format_does_not_override_a_value_or_date_format() {
        let dates = cache("numCache", Some("mmm-yy"), &["45200"]);
        let values = cache("numCache", None, &["1"]);
        let plot = format!(
            r#"<c:lineChart><c:ser><c:tx><c:strRef><c:strCache><c:pt idx="0"><c:v>Sales</c:v></c:pt></c:strCache></c:strRef></c:tx><c:dLbls><c:numFmt formatCode="0.00%"/></c:dLbls><c:cat>{dates}</c:cat><c:val>{values}</c:val></c:ser></c:lineChart>"#
        );
        assert_eq!(
            lines_of(&chart_space(&plot, "", "")),
            [
                "Chart 1 (line chart):",
                "  Series \"Sales\": Oct-23: 1",
                "  the values shown are the last values the chart used",
            ]
        );
        let values = cache("numCache", Some("0.00%"), &["0.25"]);
        let plot = format!(
            r#"<c:lineChart><c:ser><c:tx><c:strRef><c:strCache><c:pt idx="0"><c:v>Share</c:v></c:pt></c:strCache></c:strRef></c:tx><c:dLbls><c:numFmt formatCode="0.0%"/></c:dLbls><c:val>{values}</c:val></c:ser></c:lineChart>"#
        );
        assert_eq!(
            lines_of(&chart_space(&plot, "", "")),
            [
                "Chart 1 (line chart):",
                "  Series \"Share\": 0.25 (25.00%)",
                "  the values shown are the last values the chart used",
            ]
        );
    }

    /// A numeric category cache without a date format takes the date format its date axis states.
    #[test]
    fn a_date_axis_format_reaches_a_numeric_category_cache() {
        for format in [None, Some("General")] {
            let dates = cache("numCache", format, &["45200"]);
            let values = cache("numCache", None, &["1"]);
            let plot = format!(
                r#"<c:lineChart><c:ser><c:tx><c:strRef><c:strCache><c:pt idx="0"><c:v>Sales</c:v></c:pt></c:strCache></c:strRef></c:tx><c:cat>{dates}</c:cat><c:val>{values}</c:val></c:ser></c:lineChart><c:dateAx><c:numFmt formatCode="mmm-yy"/></c:dateAx>"#
            );
            assert_eq!(
                lines_of(&chart_space(&plot, "", "")),
                [
                    "Chart 1 (line chart):",
                    "  Series \"Sales\": Oct-23: 1",
                    "  the values shown are the last values the chart used",
                ],
                "{format:?}"
            );
        }
    }

    /// A format code that spells the format's own escape is the code it stands for, exactly as a
    /// cell's `numFmt` is read: `_x20AC_` is the euro sign, not padding.
    #[test]
    fn a_cached_values_format_code_is_read_with_its_escape_undone() {
        let values = cache("numCache", Some("_x20AC_#,##0"), &["1234"]);
        let plot = format!(
            r#"<c:lineChart><c:ser><c:tx><c:strRef><c:strCache><c:pt idx="0"><c:v>Sales</c:v></c:pt></c:strCache></c:strRef></c:tx><c:val>{values}</c:val></c:ser></c:lineChart>"#
        );
        assert_eq!(
            lines_of(&chart_space(&plot, "", "")),
            [
                "Chart 1 (line chart):",
                "  Series \"Sales\": 1234 (\u{20ac}1,234)",
                "  the values shown are the last values the chart used",
            ]
        );
    }

    /// The cache's own text is the `ST_Xstring` a cell's is: a series name and a category label
    /// spelling the format's escape read as the characters they spell, as a cell's value does.
    #[test]
    fn a_cached_text_is_read_with_its_escape_undone() {
        let plot = format!(
            r#"<c:lineChart><c:ser><c:tx><c:strRef><c:strCache><c:pt idx="0"><c:v>_x0041_ sales</c:v></c:pt></c:strCache></c:strRef></c:tx><c:cat>{}</c:cat><c:val>{}</c:val></c:ser></c:lineChart>"#,
            cache("strCache", None, &["_x0042_"]),
            cache("numCache", None, &["1"]),
        );
        assert_eq!(
            lines_of(&chart_space(&plot, "", "")),
            [
                "Chart 1 (line chart):",
                "  Series \"A sales\": B: 1",
                "  the values shown are the last values the chart used",
            ]
        );
    }

    /// A series without a name is numbered, a chart without a plot type prints no kind, several
    /// plot types are named together, and a scatter chart's x values are the labels its y values
    /// are paired with. A multi-level category list prints its levels root first, a group label
    /// stated once spanning every point under it, and a bubble chart prints each value's size
    /// beside it.
    #[test]
    fn kinds_names_and_scatter_are_all_printed() {
        let plot = format!(
            r#"<c:barChart><c:barDir val="bar"/><c:grouping val="stacked"/><c:ser><c:cat>{}</c:cat><c:val>{}</c:val></c:ser></c:barChart><c:scatterChart><c:ser><c:tx><c:strRef><c:strCache><c:pt idx="0"><c:v>Points</c:v></c:pt></c:strCache></c:strRef></c:tx><c:xVal>{}</c:xVal><c:yVal>{}</c:yVal></c:ser></c:scatterChart>"#,
            cache("strCache", None, &["A"]),
            cache("numCache", None, &["1"]),
            cache("numCache", None, &["1", "2"]),
            cache("numCache", None, &["10", "20"]),
        );
        let two_levels = format!(
            r"<c:multiLvlStrRef><c:multiLvlStrCache>{}{}</c:multiLvlStrCache></c:multiLvlStrRef>",
            cache("lvl", None, &["Q1", "Q2"]),
            cache("lvl", None, &["East", "West"]),
        );
        let spanning = format!(
            r"<c:multiLvlStrRef><c:multiLvlStrCache>{}{}</c:multiLvlStrCache></c:multiLvlStrRef>",
            cache("lvl", None, &["Q1", "Q2"]),
            cache("lvl", None, &["East"]),
        );
        let sizes = cache("numCache", None, &["5", "7"]);
        let values = cache("numCache", None, &["10", "20"]);
        let bubble = |categories: &str| {
            format!(
                r"<c:bubbleChart><c:ser><c:cat>{categories}</c:cat><c:val>{values}</c:val><c:bubbleSize>{sizes}</c:bubbleSize></c:ser></c:bubbleChart>"
            )
        };
        for (label, xml, shown) in [
            (
                "several kinds, a numbered series and a scatter chart",
                chart_space(&plot, "", ""),
                &[
                    "Chart 1 (stacked bar chart + scatter chart):",
                    "  Series 1: A: 1",
                    "  Series \"Points\": 1: 10, 2: 20",
                    "  the values shown are the last values the chart used",
                ][..],
            ),
            (
                "a chart naming no kind",
                chart_space("", "", ""),
                &["Chart 1:", "  (no values in the chart part)"][..],
            ),
            (
                "multi-level categories and bubble sizes",
                chart_space(&bubble(&two_levels), "", ""),
                &[
                    "Chart 1 (bubble chart):",
                    "  Series 1: East / Q1: 10 (size 5), West / Q2: 20 (size 7)",
                    "  the values shown are the last values the chart used",
                ][..],
            ),
            (
                "a group label stated once spanning its points",
                chart_space(&bubble(&spanning), "", ""),
                &[
                    "Chart 1 (bubble chart):",
                    "  Series 1: East / Q1: 10 (size 5), East / Q2: 20 (size 7)",
                    "  the values shown are the last values the chart used",
                ][..],
            ),
        ] {
            assert_eq!(lines_of(&xml), shown, "{label}");
        }
    }

    /// A cut chart part is a loss, not a chart whose content happens to end where the package
    /// stopped — and a part nested past the depth bound is a loss that states its part and the bound
    /// rather than passing for a chart that could not be read.
    #[test]
    fn a_cut_part_is_a_loss() {
        let cut = r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart><c:plotArea><c:barChart><c:ser><c:tx><c:strRef><c:strCache><c:pt idx="0"><c:v>Revenue</c:v>"#;
        let deep = format!(
            r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart><c:plotArea><c:barChart>{}{}</c:barChart></c:plotArea></c:chart></c:chartSpace>"#,
            "<c:x>".repeat(max_depth()),
            "</c:x>".repeat(max_depth()),
        );
        assert_eq!(
            read_part(PART, cut.as_bytes(), false, Workbooks::default()).lines(1, None),
            [
                "Chart 1:",
                "  (no values in the chart part)",
                "  the part word/charts/chart1.xml is cut short, so what it states after that point is not read",
            ],
            "a part cut short delivers what it states and names the cut"
        );
        assert_eq!(
            read_part(PART, deep.as_bytes(), false, Workbooks::default()).lines(1, None),
            [crate::support::too_deep_note(PART)],
            "a part nested past the bound"
        );
    }

    /// A chart whose values are only referenced states that for the series that carries none, keeps
    /// the names the part does carry, and one whose table is attached says where its values are
    /// instead of claiming the file holds none.
    #[test]
    fn a_chart_without_cached_values_says_where_its_numbers_are() {
        let plot = r#"<c:barChart><c:barDir val="col"/><c:ser><c:tx><c:strRef><c:f>Sheet1!$B$1</c:f></c:strRef></c:tx><c:val><c:numRef><c:f>Sheet1!$B$2:$B$3</c:f></c:numRef></c:val></c:ser></c:barChart>"#;
        let external = r#"<c:externalData r:id="rId1"/>"#;
        let title = r"<c:title><c:tx><c:rich><a:p><a:r><a:t>Sales</a:t></a:r></a:p></c:rich></c:tx></c:title>";
        let named = r#"<c:barChart><c:barDir val="col"/><c:ser><c:tx><c:strRef><c:f>Sheet1!$B$1</c:f><c:strCache><c:pt idx="0"><c:v>Revenue</c:v></c:pt></c:strCache></c:strRef></c:tx><c:val><c:numRef><c:f>Sheet1!$B$2:$B$3</c:f></c:numRef></c:val></c:ser></c:barChart>"#;
        let labelled = format!(
            r#"<c:barChart><c:barDir val="col"/><c:ser><c:cat>{}</c:cat><c:val><c:numRef><c:f>Sheet1!$B$2:$B$3</c:f></c:numRef></c:val></c:ser></c:barChart>"#,
            cache("strCache", None, &["Jan", "Feb"]),
        );
        let uncached = r"<c:ser><c:tx><c:strRef><c:f>Sheet1!$C$1</c:f></c:strRef></c:tx><c:val><c:numRef><c:f>Sheet1!$C$2:$C$3</c:f></c:numRef></c:val></c:ser>";
        let mixed = format!(
            r#"<c:barChart><c:barDir val="col"/><c:ser><c:tx><c:strRef><c:strCache><c:pt idx="0"><c:v>Revenue</c:v></c:pt></c:strCache></c:strRef></c:tx><c:val><c:numCache><c:pt idx="0"><c:v>10</c:v></c:pt></c:numCache></c:val></c:ser>{uncached}</c:barChart>"#
        );
        for (label, xml, shown) in [
            (
                "a series whose values are only referenced",
                chart_space(plot, "", ""),
                &[
                    "Chart 1 (column chart):",
                    "  Series 1: (no values in the chart part); values: Sheet1!$B$2:$B$3; name: Sheet1!$B$1",
                ][..],
            ),
            (
                "a chart with its table attached",
                chart_space(plot, "", external),
                &[
                    "Chart 1 (column chart):",
                    "  Series 1: (values only in the attached table); values: Sheet1!$B$2:$B$3; name: Sheet1!$B$1",
                ][..],
            ),
            (
                "the title and the name the part does carry",
                chart_space(named, title, external),
                &[
                    "Chart 1 (column chart):",
                    "  Title: Sales",
                    "  Series \"Revenue\": (values only in the attached table); values: Sheet1!$B$2:$B$3; name: Sheet1!$B$1",
                ][..],
            ),
            (
                "the categories the part still caches",
                chart_space(&labelled, "", ""),
                &[
                    "Chart 1 (column chart):",
                    "  Series 1: Jan, Feb (no values in the chart part); values: Sheet1!$B$2:$B$3",
                ][..],
            ),
            (
                "one cached series beside one that is not",
                chart_space(&mixed, "", ""),
                &[
                    "Chart 1 (column chart):",
                    "  Series \"Revenue\": 10",
                    "  Series 2: (no values in the chart part); values: Sheet1!$C$2:$C$3; name: Sheet1!$C$1",
                    "  the values shown are the last values the chart used",
                ][..],
            ),
        ] {
            assert_eq!(lines_of(&xml), shown, "{label}");
        }
        // A chart with no cached values is still described where it sits.
        assert!(
            read_part(
                PART,
                chart_space(plot, "", "").as_bytes(),
                false,
                Workbooks::default()
            )
            .described(),
            "a chart with no cached values is still described"
        );
    }

    #[test]
    fn per_point_formats_are_bounded_without_values() {
        let mut points = String::new();
        for index in 0..(max_points() + 5) {
            let _ = write!(points, r#"<c:pt idx="{index}" formatCode="0.00%"/>"#);
        }
        let plot = format!(
            r"<c:lineChart><c:ser><c:val><c:numRef><c:numCache>{points}</c:numCache></c:numRef></c:val></c:ser></c:lineChart>"
        );
        let xml = chart_space(&plot, "", "");
        let mut parser = Parser::new(false, Workbooks::default());
        assert!(parser.run(PART, xml.as_bytes()).is_ok());
        let series = parser.series_done.first().expect("one series");
        let values = &series.values[0];
        assert!(values.points.is_empty());
        assert_eq!(values.point_formats.len(), max_points());
    }

    /// The description is bounded: the series, the points and the other texts past their caps are
    /// counted, never silently dropped.
    #[test]
    fn the_description_is_bounded_and_says_what_it_left_out() {
        let values: Vec<String> = (0..(max_points() + 3)).map(|i| i.to_string()).collect();
        let values: Vec<&str> = values.iter().map(String::as_str).collect();
        let sers: String = (0..(max_series() + 2))
            .map(|i| series(&format!("S{i}"), &[], &values))
            .collect();
        let axes = (0..=max_texts()).fold(String::new(), |mut axes, i| {
            let _ = write!(
                axes,
                r"<c:catAx><c:title><c:tx><c:rich><a:p><a:r><a:t>T{i}</a:t></a:r></a:p></c:rich></c:tx></c:title></c:catAx>"
            );
            axes
        });
        let plot = format!(r"<c:lineChart>{sers}{axes}</c:lineChart>");
        let lines = lines_of(&chart_space(&plot, "", ""));
        assert_eq!(lines[0], "Chart 1 (line chart):", "the kind line");
        assert_eq!(
            lines.len(),
            1 + max_texts() + 1 + max_series() + 1 + 1,
            "one line per kept text and series, one per excess and the cached-values line"
        );
        assert_eq!(
            lines[max_texts() + 1],
            format!("  {} more text(s)", 1),
            "the texts past the cap are counted"
        );
        assert_eq!(
            lines[lines.len() - 2].as_str(),
            "  2 more series",
            "the series past the cap are counted"
        );
        assert!(
            lines[max_texts() + 2].contains(", 3 more value(s)"),
            "{:?}",
            lines[max_texts() + 2]
        );
    }

    /// The series label and every mark and annotation a chart's lines carry are names `docx_marks`
    /// matches, so a find copied out of a reading that carries one is refused for what it is rather
    /// than searched for as the document's own text.
    #[test]
    fn the_marks_a_chart_prints_are_the_ones_the_vocabulary_names() {
        let patterns: Vec<regex::Regex> = crate::vocabulary::docx_marks()
            .iter()
            .map(|mark| regex::Regex::new(&mark.pattern).expect("a mark's own pattern"))
            .collect();
        for mark in [
            chart_header(1, None, None),
            chart_header(1, Some("Sales"), None),
            chart_header(1, None, Some("column chart")),
            chart_header(1, Some("Sales"), Some("column chart")),
            chart_series(Some("Revenue"), 0),
            chart_size("12"),
            chart_excess(3, "value(s)"),
            chart_excess(1, "series"),
            chart_excess(1, "text(s)"),
            mark("number_stored_mark").trim().to_owned(),
            mark("chart_no_values").to_owned(),
            mark("chart_values_attached").to_owned(),
            mark("chart_unreadable").to_owned(),
        ] {
            assert!(
                patterns.iter().any(|pattern| pattern.is_match(&mark)),
                "{mark:?} is a mark a chart reading prints, which no entry of the shared list \
                 names — a mark a chart reading prints belongs in the vocabulary's docx_marks"
            );
        }
    }

    /// An extended chart is read with its recorded layout facts and cached values: binning makes a
    /// histogram, a Pareto line a Pareto line, subtotals a waterfall and a quartile method a
    /// box-and-whisker, and a part that records no layout has no named kind.
    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one fixture table for every extended chart layout fact"
    )]
    fn an_extended_chart_reads_its_layout_facts_and_values() {
        let space = |series: &str, layout: &str| {
            format!(
                concat!(
                    r#"<cx:chartSpace xmlns:cx="http://schemas.microsoft.com/office/drawing/2014/chartex">"#,
                    r#"<cx:chartData><cx:data id="0">"#,
                    r#"<cx:strDim type="cat"><cx:f>Data!$A$2:$A$3</cx:f>"#,
                    r#"<cx:lvl ptCount="2"><cx:pt idx="0">A</cx:pt><cx:pt idx="1">B</cx:pt></cx:lvl>"#,
                    r#"<cx:lvl ptCount="2"><cx:pt idx="0">East</cx:pt><cx:pt idx="1">West</cx:pt></cx:lvl>"#,
                    r#"</cx:strDim><cx:numDim type="val"><cx:f>Data!$B$2:$B$3</cx:f>"#,
                    r#"<cx:lvl ptCount="2" formatCode="0.00%"><cx:pt idx="0">0.25</cx:pt><cx:pt idx="1">0.5</cx:pt></cx:lvl>"#,
                    r#"</cx:numDim></cx:data></cx:chartData>"#,
                    r#"<cx:chart><cx:plotArea><cx:plotAreaRegion><cx:series{layout}>"#,
                    r#"<cx:tx><cx:txData><cx:v>Share</cx:v></cx:txData></cx:tx>"#,
                    r#"<cx:dataId val="0"/>{series}</cx:series></cx:plotAreaRegion></cx:plotArea></cx:chart>"#,
                    r#"</cx:chartSpace>"#,
                ),
                layout = layout,
                series = series,
            )
        };
        let histogram = space(
            r#"<cx:layoutPr><cx:binning intervalClosed="l" underflow="auto"><cx:binCount>5</cx:binCount></cx:binning></cx:layoutPr>"#,
            r#" layoutId="clusteredColumn""#,
        );
        let waterfall = space(
            r#"<cx:layoutPr><cx:subtotals><cx:idx val="1"/><cx:idx val="3"/></cx:subtotals></cx:layoutPr>"#,
            r#" layoutId="clusteredColumn""#,
        );
        let box_whisker = space(
            r#"<cx:layoutPr><cx:statistics quartileMethod="inclusive"/></cx:layoutPr>"#,
            r#" layoutId="boxWhisker""#,
        );
        let pareto = space("", r#" layoutId="paretoLine""#);
        let line = space("", r#" layoutId="line""#);
        let scatter = space("", r#" layoutId="scatterMarker""#);
        let bubble = space("", r#" layoutId="bubble""#);
        let clustered_bar = space("", r#" layoutId="clusteredBar""#);
        let stacked_column = space("", r#" layoutId="stackedColumn""#);
        let none = space("", "");
        for (label, xml, header) in [
            ("histogram", histogram.clone(), "Chart 1 (histogram chart):"),
            ("waterfall", waterfall.clone(), "Chart 1 (waterfall chart):"),
            (
                "box-and-whisker",
                box_whisker.clone(),
                "Chart 1 (box-and-whisker chart):",
            ),
            (
                "Pareto line",
                pareto.clone(),
                "Chart 1 (Pareto line chart):",
            ),
            ("line", line, "Chart 1 (line chart):"),
            ("scatter", scatter, "Chart 1 (scatter chart):"),
            ("bubble", bubble, "Chart 1 (bubble chart):"),
            ("clustered bar", clustered_bar, "Chart 1 (bar chart):"),
            (
                "stacked column",
                stacked_column,
                "Chart 1 (stacked column chart):",
            ),
            ("no layout", none, "Chart 1:"),
        ] {
            let lines = lines_of(&xml);
            assert_eq!(lines[0], header, "{label}");
        }
        let lines = lines_of(&histogram);
        assert!(
            lines[1].contains("0.25 (25.00%)"),
            "number first: {:?}",
            lines[1]
        );
        assert!(
            lines[1].contains("values: Data!$B$2:$B$3"),
            "{:?}",
            lines[1]
        );
        assert!(
            lines[1].contains("categories: Data!$A$2:$A$3"),
            "{:?}",
            lines[1]
        );
        assert!(lines[1].contains("Levels: 2"), "{:?}", lines[1]);
        assert!(
            lines[1].contains("Binning: bin count 5, closed on the left, underflow automatic"),
            "{:?}",
            lines[1]
        );
        assert!(
            lines
                .iter()
                .any(|line| line.contains("the values shown are the last values the chart used"))
        );
        assert!(
            lines_of(&waterfall)[1].contains("Subtotals: 1, 3"),
            "{:?}",
            lines_of(&waterfall)
        );
        assert!(
            lines_of(&box_whisker)[1].contains("Quartile method: inclusive"),
            "{:?}",
            lines_of(&box_whisker)
        );
    }

    /// A per-point number format the chart states overrides the cache's own.
    #[test]
    fn a_per_point_format_overrides_the_caches_own() {
        let values = concat!(
            r#"<c:numCache><c:formatCode>0.00%</c:formatCode>"#,
            r#"<c:pt idx="0" formatCode="0.0%"><c:v>0.25</c:v></c:pt>"#,
            r#"<c:pt idx="1"><c:v>0.5</c:v></c:pt></c:numCache>"#,
        );
        let plot = format!(
            r#"<c:barChart><c:barDir val="col"/><c:ser><c:val>{values}</c:val></c:ser></c:barChart>"#
        );
        assert_eq!(
            lines_of(&chart_space(&plot, "", "")),
            [
                "Chart 1 (column chart):",
                "  Series 1: 0.25 (25.0%), 0.5 (50.00%)",
                "  the values shown are the last values the chart used",
            ]
        );
    }

    /// A numeric external-book index is named by the workbook the package's external link or its
    /// carried workbook names, not left as the bare index.
    #[test]
    fn an_indexed_external_reference_uses_the_workbook_name() {
        let carried = Workbooks {
            carried: Some("Data.xlsx".to_owned()),
            ..Workbooks::default()
        };
        assert_eq!(
            format_reference("[1]Sheet1!$B$2:$B$3", &carried),
            ("Data.xlsx: Sheet1!$B$2:$B$3".to_owned(), None)
        );
        let external = Workbooks {
            external: Rc::new(HashMap::from([(1, "Budget.xlsx".to_owned())])),
            ..Workbooks::default()
        };
        assert_eq!(
            format_reference("[1]Sheet1!$B$2:$B$3", &external),
            (
                "Budget.xlsx: Sheet1!$B$2:$B$3".to_owned(),
                Some("Budget.xlsx".to_owned())
            )
        );
        assert_eq!(
            format_reference("[1]Sheet1!$B$2:$B$3", &Workbooks::default()),
            ("[1]: Sheet1!$B$2:$B$3".to_owned(), Some("[1]".to_owned()))
        );
        assert_eq!(
            format_reference(
                "[999999999999999999999]Sheet1!$A$1",
                &Workbooks {
                    carried: Some("Data.xlsx".to_owned()),
                    ..Workbooks::default()
                }
            ),
            (
                "[999999999999999999999]: Sheet1!$A$1".to_owned(),
                Some("[999999999999999999999]".to_owned())
            )
        );
    }

    /// The package's external links map their one-based index to the target workbook's base name,
    /// including Windows path separators and URL escapes in a `file:` target.
    #[test]
    fn external_links_map_the_index_to_the_workbook_name() {
        let bytes = crate::test_support::build::xlsx_formulas_external();
        let mut archive = Package::open(&bytes).expect("a package");
        let names = archive.names();
        assert_eq!(
            external_workbooks(&mut archive, &names)
                .get(&1)
                .map(String::as_str),
            Some("Book1.xlsx")
        );
        assert_eq!(
            external_workbook_name(r"file:///C:\Reports\Budget%20Plan.xlsx"),
            "Budget Plan.xlsx"
        );
    }

    /// Percent escapes decode only two hex digits, and a decoded workbook name cannot inject a
    /// line into a formatted reference.
    #[test]
    fn percent_decoding_keeps_escapes_sound_and_references_on_one_line() {
        assert_eq!(percent_decode("%2B1%20x"), "+1 x");
        assert_eq!(percent_decode("%+1%20x"), "%+1 x");
        let newline = Workbooks {
            external: Rc::new(HashMap::from([(
                1,
                external_workbook_name("Budget%0APlan.xlsx"),
            )])),
            ..Workbooks::default()
        };
        assert_eq!(
            format_reference("[1]Sheet1!$A$1", &newline),
            (
                "Budget\\nPlan.xlsx: Sheet1!$A$1".to_owned(),
                Some("Budget\\nPlan.xlsx".to_owned())
            )
        );
    }

    /// The chart parts a part names are the `chart` elements' relationship targets, in part order,
    /// without repeats, and only the ones the part's own relationships resolve.
    #[test]
    fn chart_references_resolve_in_part_order() {
        let xml = br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="2" name="First chart"/></p:nvGraphicFramePr><a:graphic><a:graphicData><c:chart r:id="rId2"/></a:graphicData></a:graphic></p:graphicFrame><p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="3" name="Second chart"/></p:nvGraphicFramePr><a:graphic><a:graphicData><c:chart r:id="rId1"/></a:graphicData></a:graphic></p:graphicFrame><p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="4" name="Again"/></p:nvGraphicFramePr><a:graphic><a:graphicData><c:chart r:id="rId2"/></a:graphicData></a:graphic></p:graphicFrame>"#;
        let rels = vec![
            Relationship {
                id: "rId1".to_owned(),
                kind: "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart"
                    .to_owned(),
                target: "../charts/chart1.xml".to_owned(),
                external: false,
            },
            Relationship {
                id: "rId2".to_owned(),
                kind: "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart"
                    .to_owned(),
                target: "../charts/chart2.xml".to_owned(),
                external: false,
            },
        ];
        assert_eq!(
            chart_parts(xml, &rels, "ppt/slides/", "ppt/slides/slide1.xml").0,
            [
                (
                    "ppt/charts/chart2.xml".to_owned(),
                    Some("First chart".to_owned())
                ),
                (
                    "ppt/charts/chart1.xml".to_owned(),
                    Some("Second chart".to_owned())
                ),
            ]
        );
    }
}
