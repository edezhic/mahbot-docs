//! The small helpers both halves share: path and name handling, text flattening, entity decoding,
//! the escape a spreadsheet states a character XML cannot carry with, the extension tables a
//! package's media parts are classified by, a plain reader of a vocabulary mark, and the streaming
//! XML walks (`step`, `events`, `attr`, `rel_id`, `scan_names`, and the namespace-aware
//! `scan_names_in`)
//! that the deck traversal, the reading's chart/docx/xlsx/table walks and the writer's own readers
//! all read a part's elements through. The cell-address grammar is [`crate::package::address`]'s.
//!
//! A name taken from a document is untrusted, so [`neutralized_name`] is what every artifact name
//! is built from. A line break in a document's text is flattened by [`one_line`] before it reaches
//! a one-line field, so a value cannot forge a report line.

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use regex::Regex;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex};

/// The move count of a Word part: one moved range is one move, whatever marks it carries. A
/// producer that brackets a move with no range marks leaves the content marks to count instead,
/// and `w:moveTo` decides it where `w:moveFrom` is only the fallback.
#[must_use]
pub(crate) fn moves_tally(
    moved_here: usize,
    moved_away: usize,
    move_ranges: usize,
    move_from_ranges: usize,
    move_to_ranges: usize,
) -> usize {
    // A range whose content no wrapper marks is one move, counted by the walk when it drew
    // the range's markers; a range that brackets no content draws none and counts none.
    if moved_here == 0 && moved_away == 0 {
        return move_from_ranges.max(move_to_ranges);
    }
    if move_ranges > 0 {
        move_ranges
    } else if moved_here > 0 {
        moved_here
    } else {
        moved_away
    }
}

/// The next free positive number in `used`: one past its highest value when that is below
/// `ceiling`, otherwise the first free number from `start` upwards, wrapping at the top of the
/// range so a crafted maximum never stalls the search.
#[must_use]
pub(crate) fn next_free_number(used: &HashSet<u64>, ceiling: u64, start: u64) -> u64 {
    let start = start.max(1);
    let max = used.iter().copied().max().unwrap_or(0);
    if max < ceiling {
        return max.saturating_add(1);
    }
    for next in start..=u64::MAX {
        if !used.contains(&next) {
            return next;
        }
    }
    for next in 1..start {
        if !used.contains(&next) {
            return next;
        }
    }
    start
}

/// The reader's own byte position in the part, clamped to the platform's `usize`. After a lost
/// chunk the reader was resumed over the remaining bytes, so the position counts from that resume
/// point rather than from the start of the part.
#[must_use]
pub(crate) fn reader_position(reader: &Reader<&[u8]>) -> usize {
    usize::try_from(reader.buffer_position()).unwrap_or(usize::MAX)
}

/// Whether an OOXML on/off attribute value states on.
#[must_use]
pub(crate) fn truthy(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "on" | "t"
    )
}

/// The start of the tag `xml_text[from..to]` ends inside, for a reader's byte offset.
#[must_use]
pub(crate) fn tag_start(xml_text: &str, from: usize, to: usize) -> usize {
    xml_text
        .get(from..to)
        .and_then(|slice| slice.rfind('<'))
        .map_or(from, |at| from.saturating_add(at))
}

/// One compiled pattern per distinct pattern text, bounded to a cache that clears when full. Most
/// texts are built from a format's own words, but a document's own prefix or tag name can reach it,
/// so the map is capped rather than growing with what a caller's documents name; without it a
/// per-cell read recompiles the same expression on every row.
///
/// The compile happens before the guard is taken, so the lock is never held across a panic and a
/// pattern text that does not build an expression cannot poison the cache for every later call. Two
/// threads asking for one pattern at once may each compile it; one of the two is dropped.
///
/// # Panics
///
/// The pattern text does not build a regular expression: every caller escapes the names it embeds.
#[must_use]
pub(crate) fn pattern(text: String) -> Arc<Regex> {
    static CACHE: LazyLock<Mutex<HashMap<String, Arc<Regex>>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    const MAX: usize = 256;
    if let Some(compiled) = CACHE
        .lock()
        .expect("the pattern cache's lock is never poisoned")
        .get(&text)
    {
        return Arc::clone(compiled);
    }
    let compiled = Arc::new(
        Regex::new(&text)
            .expect("a pattern built from format words and escaped names must compile"),
    );
    let mut cache = CACHE
        .lock()
        .expect("the pattern cache's lock is never poisoned");
    if cache.len() >= MAX {
        cache.clear();
    }
    cache.insert(text, Arc::clone(&compiled));
    compiled
}

/// Percent-decode a URL segment, leaving invalid escapes and non-UTF-8 bytes as written.
#[must_use]
pub(crate) fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%'
            && index + 2 < bytes.len()
            && let (Some(high), Some(low)) =
                (hex_nibble(bytes[index + 1]), hex_nibble(bytes[index + 2]))
        {
            out.push((high << 4) | low);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| raw.to_owned())
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// One attribute of a tag: where it sits, whitespace before its name included, and its raw value.
pub(crate) struct TagAttribute<'a> {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) value: &'a str,
}

/// The attribute `name` on a tag, read the way an XML parser reads it: both quote styles and
/// whitespace around the `=` are read, each style keeps its own quote as the terminator, and
/// attribute-like text inside another attribute's quoted value is not read.
#[must_use]
pub(crate) fn attribute_any_quote<'a>(tag: &'a str, name: &str) -> Option<TagAttribute<'a>> {
    attribute_any_quote_matching(tag, |attribute| attribute == name)
}

/// The value of the attribute `name` on a tag, read by [`attribute_any_quote`].
#[must_use]
pub(crate) fn attribute_value_any_quote<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    attribute_any_quote(tag, name).map(|attribute| attribute.value)
}

/// [`attribute_any_quote`] for the attribute whose local name is `local`, under any namespace
/// prefix. Namespace declarations (`xmlns` and `xmlns:*`) are not attributes of the element.
#[must_use]
pub(crate) fn attribute_any_quote_local<'a>(tag: &'a str, local: &str) -> Option<TagAttribute<'a>> {
    attribute_any_quote_matching(tag, |attribute| {
        attribute != "xmlns"
            && !attribute.starts_with("xmlns:")
            && attribute
                .rsplit_once(':')
                .map_or(attribute, |(_, name)| name)
                == local
    })
}

pub(crate) fn attribute_any_quote_matching(
    tag: &str,
    matches: impl Fn(&str) -> bool,
) -> Option<TagAttribute<'_>> {
    let bytes = tag.as_bytes();
    let mut index = if let Some(open) = tag.find('<') {
        let mut index = open + 1;
        while index < bytes.len()
            && !matches!(bytes[index], b' ' | b'\t' | b'\n' | b'\r' | b'/' | b'>')
        {
            index += 1;
        }
        index
    } else {
        0
    };
    loop {
        let attribute_start = index;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() || matches!(bytes[index], b'/' | b'>') {
            return None;
        }
        let name_start = index;
        while index < bytes.len()
            && !matches!(
                bytes[index],
                b' ' | b'\t' | b'\n' | b'\r' | b'=' | b'/' | b'>'
            )
        {
            index += 1;
        }
        let attribute = &tag[name_start..index];
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() || bytes[index] != b'=' {
            continue;
        }
        index += 1;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() {
            return None;
        }
        let quote = bytes[index];
        if quote != b'"' && quote != b'\'' {
            while index < bytes.len()
                && !bytes[index].is_ascii_whitespace()
                && !matches!(bytes[index], b'/' | b'>')
            {
                index += 1;
            }
            continue;
        }
        let value_start = index + 1;
        let value_end = value_start + tag[value_start..].find(quote as char)?;
        if matches(attribute) {
            return Some(TagAttribute {
                start: attribute_start,
                end: value_end + 1,
                value: &tag[value_start..value_end],
            });
        }
        index = value_end + 1;
    }
}

/// The attributes and whitespace between an element's name and its tag's close, stopping at the
/// first `>` outside a quoted value so a read never runs past the tag it is on. An element may state
/// no attributes at all.
pub(crate) const TAG_MIDDLE: &str = r#"(?:\s(?:[^"'<>]|"[^"]*"|'[^']*')*)?"#;
/// [`TAG_MIDDLE`] for a tag that does not close itself: the middle may not end in `/` outside a
/// quoted value, so a self-closing tag never matches it.
///
/// A backtracking engine backs out of the greedy middle until `/>` fits, so the self-closing shape
/// wins whenever a tag is written that way. Rust's `regex` does not: a greedy middle swallows the
/// `/`, the paired shape wins the alternation, and one match covers a self-closing element and the
/// next one. Keeping the two shapes disjoint makes the alternation's order irrelevant.
pub(crate) const PAIRED_MIDDLE: &str =
    r#"(?:\s(?:[^"'<>]|"[^"]*"|'[^']*')*(?:[^/"'<>]|"[^"]*"|'[^']*')|\s)?"#;
/// The open spelling of a tag of `name`.
#[must_use]
pub(crate) fn open_tag(name: &str) -> String {
    open_tag_with(name, TAG_MIDDLE)
}
/// [`open_tag`] with a caller's own `middle`, for a pattern that captures part of the tag or states
/// what it must hold.
#[must_use]
pub(crate) fn open_tag_with(name: &str, middle: &str) -> String {
    format!("<{name}{middle}>")
}
/// The self-closing spelling of a tag of `name`.
#[must_use]
pub(crate) fn self_closing_tag(name: &str) -> String {
    self_closing_tag_with(name, TAG_MIDDLE)
}
/// [`self_closing_tag`] with a caller's own `middle`; see [`open_tag_with`].
#[must_use]
pub(crate) fn self_closing_tag_with(name: &str, middle: &str) -> String {
    format!("<{name}{middle}\\s*/>")
}
/// The close spelling of a tag of `name`, tolerating the whitespace XML allows before its `>`.
#[must_use]
pub(crate) fn close_tag(name: &str) -> String {
    format!("</{name}\\s*>")
}
/// The two shapes a tag of `name` can take where a pattern is anchored at the start of a text: the
/// element opens and closes itself, or it opens and its close tag follows.
///
/// The alternatives may overlap; where they do they match the same text, so their order in the
/// alternation does not matter.
#[must_use]
pub(crate) fn tag_shapes(name: &str) -> String {
    format!("^(?:{}|{})", self_closing_tag(name), open_tag(name))
}

/// A local name with any namespace prefix (or none) in front of it.
#[must_use]
pub(crate) fn any_prefix(local: &str) -> String {
    format!(r"(?:[A-Za-z_][\w.-]*:)?{}", regex::escape(local))
}

/// The pattern of an element of `name` in both shapes a part may write it: self-closing, or opened
/// and closed with a non-greedy body between.
///
/// # Panics
///
/// The name is a format word the caller states, not document bytes; a name that does not build a
/// regular expression is a defect here.
#[must_use]
pub(crate) fn element_pattern(name: &str) -> Arc<Regex> {
    pattern(format!(
        "{}|{}[\\s\\S]*?{}",
        self_closing_tag(name),
        open_tag_with(name, PAIRED_MIDDLE),
        close_tag(name)
    ))
}

/// The containers a video rides in, in the engine's own order.
pub(crate) const VIDEO_EXTENSIONS: &[&str] = &[
    "mp4", "m4v", "mov", "mkv", "avi", "webm", "flv", "wmv", "mpg", "mpeg", "ogv", "3gp", "3g2",
    "vob", "rm", "rmvb", "asf", "f4v", "divx", "m2ts",
];

/// Excel's last column (XFD): the grid every address the engine reads or writes is held inside.
pub(crate) const GRID_COLUMNS: u32 = 16_384;

/// Excel's last row: the grid every address the engine reads or writes is held inside.
pub(crate) const GRID_ROWS: u32 = 1_048_576;

/// One vocabulary mark's text, for a caller that prints a fixed sentence with no values to fill.
/// A mark with placeholders is read through [`crate::vocabulary::Marks::format`] instead.
pub(crate) fn mark(key: &str) -> &'static str {
    crate::vocabulary::vocabulary().marks.get(key)
}

/// Whether `path`'s extension, case-insensitively, is one of `table`.
pub(crate) fn has_extension(path: &std::path::Path, table: &[&str]) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| table.contains(&ext.to_ascii_lowercase().as_str()))
}

/// Whether a part's name states XML: the one extension a package's parts are read as markup rather
/// than as bytes, and the test every pass that walks a package's parts asks.
pub(crate) fn is_xml(name: &str) -> bool {
    has_extension(std::path::Path::new(name), &["xml"])
}

/// Whether a media part's name is a video's.
pub(crate) fn is_video_extension(path: &std::path::Path) -> bool {
    has_extension(path, VIDEO_EXTENSIONS)
}

/// The spreadsheet column letters for a zero-based column index (`0` is `A`). Every cell address,
/// read or written, spells its column through this.
pub(crate) fn column_letters(index: usize) -> String {
    crate::package::address::column_letters(index)
}

/// The file name of a package entry, which names a part by a path.
pub(crate) fn file_name_or_path(path: &str) -> &str {
    std::path::Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path)
}

/// The `s` a mark's sentence needs after a count: one is singular, everything else plural. A mark
/// that states a count states this beside it, so no sentence prints a placeholder of its own.
pub(crate) fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

/// `count` and its noun, singular for one and plural otherwise: `1 row` / `3 rows`.
pub(crate) fn counted(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", plural(count))
}

/// A relationship target resolved against the part that owns it, the way the reader's own resolver
/// does: an absolute target drops its leading slash, a relative one appends to `base`, and `..`
/// segments are folded away.
pub(crate) fn resolve_part(base: &str, target: &str) -> String {
    let path = target
        .strip_prefix('/')
        .map_or_else(|| format!("{base}{target}"), str::to_string);
    let mut parts: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

/// The `.rels` part that belongs to `part`, by the OPC convention all three families follow.
pub(crate) fn rels_part_for(part: &str) -> String {
    part.rfind('/').map_or_else(
        || format!("_rels/{part}.rels"),
        |cut| {
            format!(
                "{}/_rels/{}.rels",
                &part[..cut],
                &part[cut.saturating_add(1)..]
            )
        },
    )
}

/// Whether `name` is a relationships part: a part under a `_rels` directory.
pub(crate) fn is_rels_part(name: &str) -> bool {
    name.starts_with("_rels/") || name.contains("/_rels/")
}

/// The part a relationships part belongs to: the inverse of [`rels_part_for`], with the empty
/// string for the package's own `_rels/.rels`.
pub(crate) fn rels_owner(rels_part: &str) -> Option<String> {
    let (directory, file) = match rels_part.rsplit_once("/_rels/") {
        Some((directory, file)) => (Some(directory), file),
        None => (None, rels_part.strip_prefix("_rels/")?),
    };
    let owner = file.strip_suffix(".rels")?;
    Some(match directory {
        Some(directory) => format!("{directory}/{owner}"),
        None => owner.to_string(),
    })
}

/// The directory a part's own relationships resolve their targets against.
pub(crate) fn part_directory(part: &str) -> &str {
    part.rfind('/')
        .map_or("", |cut| &part[..cut.saturating_add(1)])
}

/// Every `<base>N.xml` part among `names`, as its number and its own name, in the archive's order.
/// A package numbers its parts by file name, so both halves order a deck's layouts and a workbook's
/// sheets the same way.
pub(crate) fn numbered_parts(names: &[impl AsRef<str>], base: &str) -> Vec<(u64, String)> {
    names
        .iter()
        .filter_map(|name| {
            let name = name.as_ref();
            let rest = name.strip_prefix(base)?;
            let digits = rest.strip_suffix(".xml")?;
            if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            Some((digits.parse().ok()?, name.to_string()))
        })
        .collect()
}

/// Resolve one XML entity reference (`&amp;`, `&#x41;`) into `text`. An unresolvable reference is
/// dropped rather than aborting the walk that met it.
pub(crate) fn append_entity(text: &mut String, reference: &quick_xml::events::BytesRef<'_>) {
    if let Some(resolved) = quick_xml::escape::resolve_predefined_entity(reference.as_ref()) {
        text.push_str(resolved);
        return;
    }
    if let Ok(Some(character)) = reference.resolve_char_ref() {
        text.push(character);
    }
}

/// The value of the attribute `name`, read through the part's own scopes so the prefix a part
/// happens to spell a namespace with never decides: `name` is a conventional name (`r:id`,
/// `w:val`), or a bare one for an attribute in no namespace (`r`, `t`). The one rule every reader
/// of a part asks by, the streaming one here and the tree `crate::render::xml` builds.
pub(crate) fn attr(
    scopes: &crate::names::Scopes,
    event: &BytesStart<'_>,
    name: &str,
) -> Option<String> {
    event
        .attributes()
        .with_checks(false)
        .flatten()
        .find(|attribute| scopes.attribute_is(attribute.key.as_ref(), name))
        .and_then(|attribute| value(&attribute))
}

/// An attribute's value with its entity references resolved and nothing else: the value the part
/// states. `normalized_value` would also fold a tab, a carriage return and a line feed into spaces,
/// which are characters the value carries, so the unescaping is done here rather than through it.
pub(crate) fn value(attribute: &quick_xml::events::attributes::Attribute<'_>) -> Option<String> {
    quick_xml::escape::unescape(attribute.value.as_ref())
        .ok()
        .map(std::borrow::Cow::into_owned)
}

/// The value of the attribute whose local name is `local`, whatever prefix the part spells it with.
pub(crate) fn local_attribute(event: &BytesStart<'_>, local: &str) -> Option<String> {
    event
        .attributes()
        .with_checks(false)
        .flatten()
        .find(|attribute| attribute.key.local_name().as_ref() == local)
        .and_then(|attribute| value(&attribute))
}

/// The relationship-id attribute of an element that refers to a part (`r:id="rId1"`), matched in
/// the relationships namespace: a slide carries both its own `id` and the relationship one, and
/// only the namespace tells them apart.
pub(crate) fn rel_id(scopes: &crate::names::Scopes, event: &BytesStart<'_>) -> Option<String> {
    attr(scopes, event, "r:id")
}

/// Every open or empty element whose local name is one of `names`, in one pass, with what `collect`
/// makes of it and how the walk ended: the values with the hole left out are answered, and the
/// caller names the part with the ending ([`Ending::report`]).
///
/// This scan does not decide by namespace: it is for a dedicated comment or author registry the page
/// view never draws, where the local name alone is unambiguous (the exception `reading::ooxml`'s
/// module doc states).
pub(crate) fn scan_names<T>(
    xml: &[u8],
    names: &[&str],
    mut collect: impl FnMut(&BytesStart<'_>) -> Option<T>,
) -> (Vec<T>, Ending) {
    walk(xml, |_, event| {
        names
            .contains(&event.local_name().as_ref())
            .then(|| collect(event))
            .flatten()
    })
}

/// Every open or empty element of `local` in `xml` in one of `namespaces`, in one pass, with what
/// `collect` makes of it — the namespace-aware form of [`scan_names`], for a part a caller scans
/// rather than walks. `namespaces` names the namespaces the element may be in, by the engine's own
/// name for each ([`crate::names`]) — more than one where the vocabulary spells one thing two ways
/// (a chart reference is `c` or `cx`). `None` when the part cannot be read at all; a part cut short
/// answers what it reached and names nothing, and a chunk that is not valid UTF-8 is left out with
/// the values around it still answered and the answer's flag saying so — both are for a part whose
/// own walk already names the loss, [`scan_names_in_checked`] for a scan that has a part to name.
pub(crate) fn scan_names_in<T>(
    xml: &[u8],
    namespaces: &[&str],
    local: &str,
    collect: impl FnMut(&crate::names::Scopes, &BytesStart<'_>) -> Option<T>,
) -> Option<(Vec<T>, bool)> {
    let (found, ending) = collect_in(xml, namespaces, local, collect);
    ending.fault.is_none().then_some((found, ending.lost_chunk))
}

/// [`scan_names_in`], answering the sentences naming `part` when the part is not read whole: the
/// lines beside the values for a part cut short or holding a chunk that is not valid UTF-8, which
/// delivers what it states, and the line instead of them for one that cannot be read at all.
pub(crate) fn scan_names_in_checked<T>(
    xml: &[u8],
    part: &str,
    namespaces: &[&str],
    local: &str,
    collect: impl FnMut(&crate::names::Scopes, &BytesStart<'_>) -> Option<T>,
) -> Result<(Vec<T>, Vec<String>), String> {
    let (found, ending) = collect_in(xml, namespaces, local, collect);
    let mut lines = Vec::new();
    if ending.report(&mut lines, part) {
        return Err(lines.pop().unwrap_or_default());
    }
    Ok((found, lines))
}

/// The values [`scan_names_in`] collects and how the walk ended: the scan itself, which says nothing
/// about a part because it is not told which part it reads.
fn collect_in<T>(
    xml: &[u8],
    namespaces: &[&str],
    local: &str,
    mut collect: impl FnMut(&crate::names::Scopes, &BytesStart<'_>) -> Option<T>,
) -> (Vec<T>, Ending) {
    walk(xml, |scopes, event| {
        (scopes
            .namespace(event.name().as_ref())
            .is_some_and(|name| namespaces.contains(&name))
            && event.local_name().as_ref() == local)
            .then(|| collect(scopes, event))
            .flatten()
    })
}

/// How a part's walk ended: cut short, missing a chunk, or stopped on a fault.
#[derive(Default)]
pub(crate) struct Ending {
    /// The reader stopped inside a construct, or the part ended with an element still open.
    pub(crate) cut: bool,
    /// A chunk is not valid UTF-8 and was skipped.
    pub(crate) lost_chunk: bool,
    /// The fault that stopped the walk.
    pub(crate) fault: Option<crate::names::Fault>,
}

impl Ending {
    /// Fold the walk's open scopes into the cut it states, as [`cut_short`] does.
    pub(crate) fn finish(mut self, scopes: &crate::names::Scopes) -> Self {
        self.cut = cut_short(self.cut, scopes, self.lost_chunk);
        self
    }

    /// Note what the walk lost, or the fault that stopped it, naming `part`; answers whether a
    /// fault stopped it.
    pub(crate) fn report(&self, notes: &mut Vec<String>, part: &str) -> bool {
        if let Some(fault) = &self.fault {
            note_fault(notes, part, fault);
            true
        } else {
            note_ending(notes, part, self.cut, self.lost_chunk);
            false
        }
    }
}

/// One step of a walk: the next event, a chunk that is not valid UTF-8 and was skipped, the part
/// stopped short, or a fault that stopped it — a fault carries the reader's fault text.
pub(crate) enum Step<'b> {
    /// The next event of the part.
    Event(Event<'b>),
    /// The construct reached is not valid UTF-8 and was skipped: the walk goes on past it.
    LostChunk,
    /// The part stops inside a construct.
    Cut,
    /// The reader found a fault that is no cut, with its text.
    Malformed(String),
}

/// The next step of a walk: [`next_event`] classified by the cut/malformed rule ([`xml_cut_short`])
/// once, for every walker to apply its own policy to — break, partial return, tree error or render
/// fault.
pub(crate) fn step<'b>(reader: &mut Reader<&[u8]>, buffer: &'b mut Vec<u8>) -> Step<'b> {
    match next_event(reader, buffer) {
        Ok(Some(event)) => Step::Event(event),
        Ok(None) => Step::LostChunk,
        Err(error) if xml_cut_short(&error) => Step::Cut,
        Err(error) => Step::Malformed(fault_text(&error)),
    }
}

/// One walk over `xml`'s events: the walk's [`Ending`] and the scopes it kept. `visit` sees every
/// event and answers whether to continue; a `false` ends the walk at once, closing the stopped
/// element's own scope. A caller that stops early does not fold the returned scopes with
/// [`Ending::finish`], which would count ancestors left open as a cut.
pub(crate) fn events(
    xml: &[u8],
    mut visit: impl FnMut(&mut crate::names::Scopes, Event<'_>) -> bool,
) -> (Ending, crate::names::Scopes) {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut scopes = crate::names::Scopes::new();
    let mut ending = Ending::default();
    loop {
        let event = match step(&mut reader, &mut buffer) {
            Step::Event(event) => event,
            Step::LostChunk => {
                ending.lost_chunk = true;
                continue;
            }
            Step::Cut => {
                ending.cut = true;
                break;
            }
            Step::Malformed(reason) => {
                ending.fault = Some(crate::names::Fault::Malformed(reason));
                break;
            }
        };
        if matches!(event, Event::Eof) {
            let _ = scopes.advance(&event);
            break;
        }
        if let Err(fault) = scopes.advance(&event) {
            ending.fault = Some(fault);
            break;
        }
        let closes = matches!(event, Event::Start(_) | Event::Empty(_) | Event::End(_));
        let keep_going = visit(&mut scopes, event);
        if !keep_going {
            if closes {
                scopes.consumed();
            }
            break;
        }
        buffer.clear();
    }
    (ending, scopes)
}

/// `xml` walked under the engine's namespace rules, with what `collect` makes of every start tag:
/// the values it answers and how the walk ended.
fn walk<T>(
    xml: &[u8],
    mut collect: impl FnMut(&crate::names::Scopes, &BytesStart<'_>) -> Option<T>,
) -> (Vec<T>, Ending) {
    let mut found = Vec::new();
    let (ending, scopes) = events(xml, |scopes, event| {
        if let Event::Start(event) | Event::Empty(event) = &event
            && let Some(value) = collect(scopes, event)
        {
            found.push(value);
        }
        true
    });
    (found, ending.finish(&scopes))
}

/// The conditional table regions a `w:tblLook` element enables.
#[derive(Clone, Copy, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each of the six flags chooses one conditional style region"
)]
pub(crate) struct TableLook {
    pub(crate) first_row: bool,
    pub(crate) last_row: bool,
    pub(crate) first_column: bool,
    pub(crate) last_column: bool,
    pub(crate) no_h_band: bool,
    pub(crate) no_v_band: bool,
}

impl TableLook {
    /// Read the flags a `w:tblLook` states, its attributes over its bitmask.
    pub(crate) fn of(val: Option<&str>, mut flag: impl FnMut(&str, bool) -> bool) -> Self {
        let mask = val
            .map(str::trim)
            .map(|text| {
                text.strip_prefix("0x")
                    .or_else(|| text.strip_prefix("0X"))
                    .unwrap_or(text)
            })
            .and_then(|text| u32::from_str_radix(text, 16).ok())
            .unwrap_or(0);
        let bit = |flag: u32| mask & flag != 0;
        Self {
            first_row: flag("w:firstRow", bit(0x0020)),
            last_row: flag("w:lastRow", bit(0x0040)),
            first_column: flag("w:firstColumn", bit(0x0080)),
            last_column: flag("w:lastColumn", bit(0x0100)),
            no_h_band: flag("w:noHBand", bit(0x0200)),
            no_v_band: flag("w:noVBand", bit(0x0400)),
        }
    }

    /// Whether a `w:tblLook` flag states on: `0`, `false`, `off` and `none` state off.
    pub(crate) fn flag_on(value: &str) -> bool {
        !matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "0" | "false" | "off" | "none"
        )
    }
}

/// The conditional style regions that apply to a cell at `(row, col)`, in precedence order.
#[expect(
    clippy::too_many_arguments,
    reason = "the cell and its grid position decide the regions that apply"
)]
pub(crate) fn conditional_regions(
    look: TableLook,
    row: usize,
    row_span: usize,
    col: usize,
    col_span: usize,
    rows: usize,
    columns: usize,
    row_band: usize,
    col_band: usize,
) -> Vec<&'static str> {
    let mut regions = Vec::new();
    let row_end = row + row_span;
    let col_end = col + col_span;
    if !look.no_v_band {
        let start = usize::from(look.first_column);
        let end = if look.last_column {
            columns.saturating_sub(1)
        } else {
            columns
        };
        if col >= start && col_end <= end && start < end {
            let band = (col - start) / col_band.max(1);
            regions.push(if band.is_multiple_of(2) {
                "band1Vert"
            } else {
                "band2Vert"
            });
        }
    }
    if !look.no_h_band {
        let start = usize::from(look.first_row);
        let end = if look.last_row {
            rows.saturating_sub(1)
        } else {
            rows
        };
        if row >= start && row_end <= end && start < end {
            let band = (row - start) / row_band.max(1);
            regions.push(if band.is_multiple_of(2) {
                "band1Horz"
            } else {
                "band2Horz"
            });
        }
    }
    if look.first_column && col == 0 {
        regions.push("firstCol");
    }
    if look.last_column && col_end == columns {
        regions.push("lastCol");
    }
    if look.first_row && row == 0 {
        regions.push("firstRow");
    }
    if look.last_row && row_end == rows {
        regions.push("lastRow");
    }
    if look.first_row && look.first_column && row == 0 && col == 0 {
        regions.push("nwCell");
    }
    if look.first_row && look.last_column && row == 0 && col_end == columns {
        regions.push("neCell");
    }
    if look.last_row && look.first_column && row_end == rows && col == 0 {
        regions.push("swCell");
    }
    if look.last_row && look.last_column && row_end == rows && col_end == columns {
        regions.push("seCell");
    }
    regions
}

/// The first `max` of `items`, and the rest: what a report prints whole, and what it counts instead.
///
/// A crafted document cannot grow a report without bound: the caller prints the first list and counts
/// the second, so the count says what the report left out.
pub(crate) fn capped<T>(mut items: Vec<T>, max: usize) -> (Vec<T>, Vec<T>) {
    if items.len() > max {
        let rest = items.split_off(max);
        (items, rest)
    } else {
        (items, Vec::new())
    }
}

/// `text` with every break [`LINE_BREAKS`] names replaced by `fold`, a CRLF counted as one break, or
/// `None` when the text takes no break at all — so a one-line value is answered without an
/// allocation. [`one_line`] and a page's own fold differ only in what they replace a break with.
pub(crate) fn folded_lines(text: &str, fold: &str) -> Option<String> {
    if !text.chars().any(is_line_break) {
        return None;
    }
    let mut out = String::with_capacity(text.len() + fold.len());
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\r' => {
                characters.next_if_eq(&'\n');
                out.push_str(fold);
            }
            _ if is_line_break(character) => out.push_str(fold),
            _ => out.push(character),
        }
    }
    Some(out)
}

/// A document's text as one line: runs of whitespace folded to a single space, with no leading or
/// trailing space.
pub(crate) fn flatten(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The element's local name, whatever namespace the tree spells it in.
pub(crate) fn local_name(name: &str) -> &str {
    let name = name.rsplit('}').next().unwrap_or(name);
    name.rsplit(':').next().unwrap_or(name)
}

/// Whether an XML boolean attribute is true: `1` or `true`, as Excel writes it.
pub(crate) fn is_true(value: &str) -> bool {
    value == "1" || value.eq_ignore_ascii_case("true")
}

/// A spreadsheet `sqref` range list in canonical form: whitespace and comma separators folded to
/// one space, `$` markers removed and letters upper-cased.
pub(crate) fn canonical_sqref(sqref: &str) -> String {
    sqref
        .split(|character: char| character.is_whitespace() || character == ',')
        .filter(|token| !token.is_empty())
        .map(|token| token.replace('$', "").to_ascii_uppercase())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The first range token of an `sqref`, canonicalised.
pub(crate) fn sqref_first_token(sqref: &str) -> String {
    sqref
        .split(|character: char| character.is_whitespace() || character == ',')
        .find(|token| !token.is_empty())
        .unwrap_or_default()
        .replace('$', "")
        .to_ascii_uppercase()
}

/// `text` as one line: every break a text stack may take becomes `\n`. A line of a reading's own text
/// keeps every other character the document states, so this is not the fold a printed sentence uses —
/// [`sentence_value`] is.
pub(crate) fn one_line(text: String) -> String {
    folded_lines(&text, "\\n").unwrap_or(text)
}

/// A value as a printed sentence carries it: [`one_line`], and every other control character
/// replaced by `_`. A sentence is the engine's own words around values a document supplies — a part's
/// name, a namespace, a name it spells — and XML lets an attribute value hold a line break and, in a
/// document no parser validates, a terminal escape, so a value that reached the sentence unchanged
/// could break the line or drive the terminal that prints it. A refusal folds its whole reason with
/// this where the failure is built ([`Failure`](crate::operation::Failure)), and a sentence that
/// names a part folds the name, so no refusal can be written into whatever the document states.
pub(crate) fn sentence_value(text: String) -> String {
    let line = one_line(text);
    if !line.chars().any(char::is_control) {
        return line;
    }
    line.chars()
        .map(|character| {
            if character.is_control() {
                '_'
            } else {
                character
            }
        })
        .collect()
}

/// Whether an element named `local` in `namespace` is the drawing element that carries an anchor's
/// name: the spreadsheet drawing's, presentation's or wordprocessing drawing's shape properties.
pub(crate) fn anchor_name_element(local: &str, namespace: Option<&str>) -> bool {
    matches!(local, "cNvPr" | "docPr") && matches!(namespace, Some("xdr" | "p" | "wp"))
}

/// A fault or a reason in one line and with no control character, cut to the engine's own bound:
/// what every sentence that names a malformed part states, and what a refusal's own reason is bounded
/// with, whatever bytes the part supplied to it.
pub(crate) fn fault_text(fault: impl std::fmt::Display) -> String {
    truncate(
        &sentence_value(fault.to_string()),
        crate::vocabulary::vocabulary().engine.part_fault_chars_max,
    )
}

/// The fault a part whose bytes are not valid UTF-8 states, as the shared reader words it.
pub(crate) fn utf8_fault(error: std::str::Utf8Error) -> String {
    fault_text(quick_xml::Error::Encoding(
        quick_xml::encoding::EncodingError::Utf8(error),
    ))
}

/// The reason a walk that stopped on `fault` names its part with, when the part is malformed: a
/// namespace declaration whose value cannot be unescaped leaves every name below it unknown. `None`
/// for a part that is merely nested past the depth bound, which is named with [`too_deep_note`].
pub(crate) fn scope_fault(fault: &crate::names::Fault) -> Option<String> {
    fault.malformed().map(str::to_owned)
}

/// The line naming `part` as one that is not readable XML: the part and the fault the reader found.
/// The name is folded where the sentence is built, so no part a document names can write into it.
pub(crate) fn part_malformed_note(part: &str, reason: &str) -> String {
    crate::vocabulary::vocabulary().marks.format(
        "part_malformed",
        &[
            ("name", &sentence_value(part.to_owned())),
            ("reason", reason),
        ],
    )
}

/// The line naming `part` as one whose entry the archive could not read.
pub(crate) fn part_unreadable_note(part: &str) -> String {
    crate::vocabulary::vocabulary().marks.format(
        "part_unreadable",
        &[("name", &sentence_value(part.to_owned()))],
    )
}

/// The line naming `part` with what stopped its walk: the bound it reached, or the fault the reader
/// found. Every walk that keeps a scope and cannot go on names its part with this one sentence.
pub(crate) fn part_note(part: &str, fault: &crate::names::Fault) -> String {
    match scope_fault(fault) {
        Some(reason) => part_malformed_note(part, &reason),
        None => too_deep_note(part),
    }
}

/// Note `part` with the fault that stopped its walk.
pub(crate) fn note_fault(notes: &mut Vec<String>, part: &str, fault: &crate::names::Fault) {
    notes.push(part_note(part, fault));
}

/// The line naming `part` as one cut short: what it states after the point it stops is not read, so
/// whatever that would have named is the loss — the sentence a reader states instead of passing a
/// shortened answer off as everything the part holds.
pub(crate) fn part_cut_note(part: &str) -> String {
    crate::vocabulary::vocabulary()
        .marks
        .format("part_cut", &[("name", &sentence_value(part.to_owned()))])
}

/// The line naming `part` as one that holds a chunk which is not valid UTF-8: the chunk is left out
/// and what the part states around it is delivered, so the sentence says which part lost what
/// ([`step`] is what a walk goes on past it with).
pub(crate) fn part_lost_chunk_note(part: &str) -> String {
    crate::vocabulary::vocabulary().marks.format(
        "part_lost_chunk",
        &[("name", &sentence_value(part.to_owned()))],
    )
}

/// Name what a walk of `part` lost at its end: the point it was cut at, and a chunk that is not
/// valid UTF-8, each with the part. A part that is both states both lines — they are different
/// losses — and a part that lost neither states nothing.
pub(crate) fn note_ending(notes: &mut Vec<String>, part: &str, cut: bool, lost_chunk: bool) {
    if cut {
        notes.push(part_cut_note(part));
    }
    if lost_chunk {
        notes.push(part_lost_chunk_note(part));
    }
}

/// Note `part` as nested past the engine's depth bound when the walk's `scopes` say it is: the part
/// was read down to the bound, and the note says what it left out.
pub(crate) fn note_depth(notes: &mut Vec<String>, scopes: &crate::names::Scopes, part: &str) {
    if scopes.too_deep() {
        notes.push(too_deep_note(part));
    }
}

/// The line naming `part` as one nested past the engine's depth bound: the part was read down to the
/// bound, and this is what it left out.
pub(crate) fn too_deep_note(part: &str) -> String {
    let vocabulary = crate::vocabulary::vocabulary();
    vocabulary.marks.format(
        "part_too_deep",
        &[
            ("name", &sentence_value(part.to_owned())),
            ("max", &vocabulary.limits.xml_element_depth_max.to_string()),
        ],
    )
}

/// `part` read as well-formed and complete XML, or the fault its bytes state: every end tag is
/// checked against the start it closes, every element must close before the bytes end, every
/// comment is legal XML, and every namespace declaration can be unescaped — what tells a part an
/// editor can rewrite from one it cannot, because a part that stops with an element still open
/// would be written back unreadable, and one whose declaration cannot be unescaped states no name
/// the engine could read.
pub(crate) fn xml_well_formed(part: &[u8]) -> Result<(), String> {
    if let Err(error) = std::str::from_utf8(part) {
        return Err(utf8_fault(error));
    }
    let mut reader = quick_xml::Reader::from_reader(part);
    reader.config_mut().check_comments = true;
    let mut buffer = Vec::new();
    let mut root: Option<String> = None;
    let mut open = 0usize;
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(event)) => {
                declarations_unescape(&event)?;
                if open == 0 {
                    root = Some(event.name().as_ref().to_owned());
                }
                open += 1;
            }
            Ok(Event::Empty(event)) => declarations_unescape(&event)?,
            Ok(Event::End(_)) => open = open.saturating_sub(1),
            Ok(Event::Comment(comment)) => {
                if comment.xml10_content().ends_with('-') {
                    return Err(fault_text(quick_xml::Error::IllFormed(
                        quick_xml::errors::IllFormedError::DoubleHyphenInComment,
                    )));
                }
            }
            // quick-xml reports a part cut at an element boundary as a document that simply ends,
            // so only the count of open elements can tell a half-written part from a finished one.
            Ok(Event::Eof) => {
                return match root {
                    Some(name) if open > 0 => Err(fault_text(quick_xml::Error::IllFormed(
                        quick_xml::errors::IllFormedError::MissingEndTag(name),
                    ))),
                    _ => Ok(()),
                };
            }
            Ok(_) => {}
            Err(error) => return Err(fault_text(&error)),
        }
        buffer.clear();
    }
}

/// Every namespace declaration `tag` states can be unescaped, or the fault the reader found: a
/// declaration's value is a namespace, so a part whose declaration cannot be unescaped states no
/// name the engine could read — the reading and the page view refuse such a part, and the writing
/// half must not edit it as if it were conventional. The unescaping itself is
/// [`crate::names::declaration`]'s, so this check and the walk that resolves names refuse a part
/// for the same fault.
fn declarations_unescape(tag: &BytesStart<'_>) -> Result<(), String> {
    for attribute in tag.attributes().with_checks(false).flatten() {
        if crate::names::is_declaration(attribute.key.as_ref()) {
            crate::names::declaration(attribute.value.as_ref())?;
        }
    }
    Ok(())
}

/// `part` read as the reading checks a part it does not read for content: well-formed XML, no deeper
/// than a part may nest, every declaration's value unescapable — the line naming it when it is
/// neither, and `None` when it is whole. A part cut short is named with the cut rather than as one
/// that is not readable XML, as the page view names the same bytes; one that is only holed is named
/// with the hole. The cut wins a part that is both, because it is the larger loss: everything after
/// the point it stops is unread, where the hole costs the one chunk it stands in.
pub(crate) fn scan_part(name: &str, part: &[u8]) -> Option<String> {
    let (_, ending) = walk::<()>(part, |_, _| None);
    if let Some(fault) = &ending.fault {
        return Some(part_note(name, fault));
    }
    if ending.cut {
        Some(part_cut_note(name))
    } else if ending.lost_chunk {
        Some(part_lost_chunk_note(name))
    } else {
        None
    }
}

/// Whether a part's walk stopped short: the reader failed inside a construct (`stopped`), or the part
/// ended with an element still open. A part cut before the element it is read for leaves nothing
/// open, so a walk that asks its scopes alone misses that cut — and a part cut at an element
/// boundary is [`Event::Eof`](quick_xml::events::Event::Eof), which only the scopes can tell from a
/// part that ended where it meant to.
///
/// A part that lost a chunk is the one exception: the hole may have taken a start or an end tag with
/// it ([`resume`]), so an element left open there is not evidence of a cut and only the reader's own
/// fault is.
pub(crate) fn cut_short(stopped: bool, scopes: &crate::names::Scopes, lost_chunk: bool) -> bool {
    stopped || (scopes.still_open() && !lost_chunk)
}

/// Whether an XML error means the part stopped short rather than being malformed: the reader
/// reached the end of the bytes inside a construct it had begun. A part cut at an element boundary
/// reports [`Event::Eof`](quick_xml::events::Event::Eof) instead, so a caller that keeps what it
/// read states that cut itself, with [`cut_short`].
///
/// This is the one place the two halves' answers are stated together, because it is the one
/// difference between them. A part cut short *states* everything up to the cut, so a reader — the
/// reading and the page view alike — delivers what the part states and names the loss with the part,
/// as it names a page whose text it could not read. The parts this statement settles are every part
/// either half walks: the Word body, a slide, a worksheet, the workbook part, a relationship list, a
/// comment or author registry, a styles or shared-string table, a diagram or chart part and a
/// slide's notes. A part cut before the element it is read for states nothing, and the two halves
/// answer that shape alike too: a worksheet is delivered with no cell, a relationship list with no
/// entry and a slide with no text of its own, each naming the cut with the part; a body has no page,
/// so the reading delivers what the document's other parts state and the page view refuses the
/// document, both naming the cut with the part; and the workbook part is declined whole, because
/// every sheet comes from the element that never opened — the reading and the page view both decline
/// it and both name the cut with the part.
///
/// A writer must produce a file a reader can open, so it refuses a part it would write back
/// unreadable, naming the part and the fault ([`xml_well_formed`]), and refuses only where it
/// cannot produce a sound one. That is a difference of what the two halves are for, not of what the
/// bytes say, and neither half may answer a cut part with a shorter answer than it states and no
/// word about it.
///
/// [`SyntaxError::InvalidBangMarkup`](quick_xml::errors::SyntaxError::InvalidBangMarkup) is the one
/// syntax error that is not a cut: a truncated `<!` at the end of the bytes raises it, and so does a
/// genuine `<!x`, and it carries no byte to tell the two apart — so a part stating it is named with
/// its fault rather than passed off as one that merely stopped.
pub(crate) fn xml_cut_short(error: &quick_xml::Error) -> bool {
    match error {
        quick_xml::Error::Syntax(syntax) => {
            !matches!(syntax, quick_xml::errors::SyntaxError::InvalidBangMarkup)
        }
        _ => false,
    }
}

/// The next event of a walk, or `None` when the construct the reader reached is not valid UTF-8: the
/// construct — a run of text, or a whole tag — is left out, the walk goes on with the next byte, and
/// the caller names the hole with the part ([`resume`] states what a walk can still trust after one).
///
/// # Errors
///
/// The fault the reader found: anything but a construct it cannot decode, which this answers `None`
/// for.
fn next_event<'b>(
    reader: &mut Reader<&[u8]>,
    buffer: &'b mut Vec<u8>,
) -> Result<Option<Event<'b>>, quick_xml::Error> {
    match reader.read_event_into(buffer) {
        Ok(event) => Ok(Some(event)),
        Err(error) if undecodable(&error) => {
            resume(reader);
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

/// Whether an XML error means a chunk of the part is not valid UTF-8, rather than the part being
/// unreadable: the reader decodes a construct after consuming its bytes, so a walk can go on past the
/// hole ([`step`] is what it goes on with) and what the part states around it is still read.
fn undecodable(error: &quick_xml::Error) -> bool {
    matches!(error, quick_xml::Error::Encoding(_))
}

/// The reader a walk goes on with after a chunk that is not valid UTF-8 ([`undecodable`] is what
/// asks before calling this): `reader` is replaced by one over the bytes the chunk left. The reader
/// decodes what it has already consumed, so the hole costs the whole construct it sits in — a run of
/// text up to the next markup, or an entire tag — and quick-xml ends its own walk on any error that
/// is not a well-formedness one, so the reader it leaves answers nothing but end of file.
///
/// A hole that took a tag is missing from the walk: the declarations it carried never apply, and its
/// end tag closes the frame of the element above it, so a walk's scopes are the part's own only up to
/// the hole — which is why [`cut_short`] does not read an element left open at the end as a cut when
/// the part lost a chunk. The resumed reader allows an end tag it opened nothing for, because it does
/// not know the elements the part opened before the hole; a mismatched end tag is still reported once
/// a start tag has been read since. Its offsets count from where it resumed, so a position after a
/// hole is relative to the hole, not to the start of the part.
fn resume(reader: &mut Reader<&[u8]>) {
    let mut resumed = Reader::from_reader(*reader.get_ref());
    *resumed.config_mut() = reader.config().clone();
    resumed.config_mut().allow_unmatched_ends = true;
    *reader = resumed;
}

/// The characters a text stack takes a line break at: what [`folded_lines`] replaces for a report and
/// for a page, so the two read a stored value the same way.
const LINE_BREAKS: [char; 7] = [
    '\n', '\r', '\u{0B}', '\u{0C}', '\u{85}', '\u{2028}', '\u{2029}',
];

fn is_line_break(character: char) -> bool {
    LINE_BREAKS.contains(&character)
}

/// Whether XML 1.0 cannot carry the character at all, which no part may state as itself.
pub(crate) fn unrepresentable(character: char) -> bool {
    matches!(
        character,
        '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}'
    )
}

/// Whether a spreadsheet part cannot carry the character as itself: one XML 1.0 forbids, and a
/// carriage return, which XML's own line-ending normalisation would read back as a line feed.
pub(crate) fn uncarryable(character: char) -> bool {
    unrepresentable(character) || character == '\r'
}

/// The entity XML states one of its own five characters as, when `character` is one.
pub(crate) fn xml_entity(character: char) -> Option<&'static str> {
    Some(match character {
        '&' => "&amp;",
        '<' => "&lt;",
        '>' => "&gt;",
        '"' => "&quot;",
        '\'' => "&apos;",
        _ => return None,
    })
}

/// The character an `_xHHHH_` escape at the start of `text` spells and the bytes it spans, when one
/// starts there.
fn escaped_character(text: &str) -> Option<(char, usize)> {
    let rest = text.strip_prefix("_x")?;
    let (digits, rest) = rest.split_at_checked(4)?;
    let rest = rest.strip_prefix('_')?;
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let character = u32::from_str_radix(digits, 16)
        .ok()
        .and_then(char::from_u32)?;
    Some((character, text.len() - rest.len()))
}

/// `text` as a spreadsheet's `ST_Xstring` states it: XML's predefined characters escaped, and every
/// character the part cannot carry as itself written `_xHHHH_` — the format's own escape, which
/// [`unescaped_x_string`] undoes — with the escape's own spelling escaped as `_x005F_`, so a text
/// that holds one reads back as itself.
pub(crate) fn escaped_x_string(text: &str) -> String {
    escaped(text, false)
}

/// The same text as an attribute value states it: every character [`escaped_x_string`] escapes, and
/// also a tab and a line break, which XML's own attribute normalisation reads back as a space — so a
/// sheet name, a number format or a face's name carrying one reads back as the characters it holds.
pub(crate) fn escaped_x_string_attribute(text: &str) -> String {
    escaped(text, true)
}

/// [`escaped_x_string`], with `attribute` adding the two characters an attribute value cannot state.
fn escaped(text: &str, attribute: bool) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(character) = rest.chars().next() {
        if let Some(entity) = xml_entity(character) {
            out.push_str(entity);
        } else if character == '_' && escaped_character(rest).is_some() {
            out.push_str("_x005F_");
        } else if uncarryable(character) || (attribute && matches!(character, '\t' | '\n')) {
            let _ = write!(out, "_x{:04X}_", u32::from(character));
        } else {
            out.push(character);
        }
        rest = &rest[character.len_utf8()..];
    }
    out
}

/// A value a spreadsheet part states, with the part's XML entities already undone, as a report
/// prints it: the format's escape undone, then every line break folded to one, so a value that
/// spells a break reads as the single line a report holds.
pub(crate) fn printed_x_string(text: &str) -> String {
    one_line(unescaped_x_string(text).into_owned())
}

/// `text` with the `_xHHHH_` escapes a spreadsheet's `ST_Xstring` carries undone — the half of
/// [`escaped_x_string`]'s work the XML layer does not do, since XML's own entities are undone by
/// whoever read the text. A text with no escape to undo is answered borrowed, which is every cell
/// on a page that states none.
pub(crate) fn unescaped_x_string(text: &str) -> Cow<'_, str> {
    if !text.contains("_x") {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(character) = rest.chars().next() {
        if let Some((escaped, span)) = escaped_character(rest) {
            out.push(escaped);
            rest = &rest[span..];
        } else {
            out.push(character);
            rest = &rest[character.len_utf8()..];
        }
    }
    Cow::Owned(out)
}

/// Neutralize a name taken from an untrusted source: control characters, line breaks, both path
/// separators and the `[`/`]` a media marker is built from become `_`.
pub(crate) fn neutralized_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_control() || is_line_break(c) || matches!(c, '/' | '\\' | '[' | ']') {
                '_'
            } else {
                c
            }
        })
        .collect()
}

/// Order items depth-first by parent: each root followed by its descendants, roots and children in
/// their input order, and any item a cycle leaves unreached after the roots. Each item answers its
/// index and the parent it was reached under, in print order. Iterative, so a chain a document
/// states cannot exhaust the stack.
#[must_use]
pub(crate) fn depth_first_by_parent(parents: &[Option<usize>]) -> Vec<(usize, Option<usize>)> {
    let len = parents.len();
    let mut children = vec![Vec::new(); len];
    let mut roots = Vec::new();
    for (index, parent) in parents.iter().enumerate() {
        match parent.filter(|&parent| parent < len && parent != index) {
            Some(parent) => children[parent].push(index),
            None => roots.push(index),
        }
    }
    let mut seen = vec![false; len];
    let mut ordered = Vec::with_capacity(len);
    let mut stack: Vec<(usize, Option<usize>)> = Vec::new();
    for root in roots {
        stack.push((root, None));
        while let Some((index, parent)) = stack.pop() {
            if seen[index] {
                continue;
            }
            seen[index] = true;
            ordered.push((index, parent));
            for &child in children[index].iter().rev() {
                stack.push((child, Some(index)));
            }
        }
    }
    for (index, seen) in seen.iter().enumerate() {
        if !seen {
            ordered.push((index, None));
        }
    }
    ordered
}

/// Truncate to at most `max_chars` Unicode characters, appending "…" if truncated.
pub(crate) fn truncate(input: &str, max_chars: usize) -> String {
    let Some(last_kept) = max_chars.checked_sub(1) else {
        return String::new();
    };
    let mut chars = input.char_indices();
    let Some((cut, _)) = chars.nth(last_kept) else {
        return input.to_string();
    };
    if chars.next().is_none() {
        return input.to_string();
    }
    format!("{}…", input[..cut].trim_end())
}

/// `bytes` as lowercase hexadecimal, for a test fixture's PDF literal string.
#[cfg(test)]
pub(crate) fn hex_string(bytes: &[u8]) -> String {
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut acc, b| {
            use std::fmt::Write as _;
            let _ = write!(acc, "{b:02x}");
            acc
        })
}

/// `name` without the six-character tag a subset states in front of it: a PDF that embeds a face's
/// subset names it `ABCDEF+Baskerville`, and the face a machine installs is `Baskerville`. Every
/// comparison of a file's `/BaseFont` against a face's own name reads the name through this, and the
/// test is the one the renderer applies — any six characters before a `+`, not six upper-case ones —
/// so a file it reads as `Baskerville` is not one this reader calls `ABCxyz+Baskerville`.
pub(crate) fn without_subset_prefix(name: &str) -> &str {
    // The tag is the six characters a subset states before its `+`: `ABCDEF+Baskerville` is a subset
    // of `Baskerville`.
    match name.split_once('+') {
        Some((tag, rest)) if tag.len() == "ABCDEF".len() => rest,
        _ => name,
    }
}

/// `name` without its extension.
fn name_stem(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => name,
    }
}

/// `name` with `_n` before its extension, or `name` itself for `n <= 1`.
pub(crate) fn suffixed_name(name: &str, n: u32) -> String {
    let stem = name_stem(name);
    let ext = name.strip_prefix(stem).unwrap_or_default();
    let numbered = if n <= 1 {
        stem.to_string()
    } else {
        format!("{stem}_{n}")
    };
    format!("{numbered}{ext}")
}

/// The five HTML entities the readers decode back to characters, in the order that makes
/// double-encoded input (`&amp;#39;`) come out right.
const HTML_ENTITIES: &[(char, &str)] = &[
    ('&', "&amp;"),
    ('\'', "&#39;"),
    ('<', "&lt;"),
    ('>', "&gt;"),
    ('"', "&quot;"),
];

/// `s` with the five HTML entities decoded.
pub(crate) fn decode_html_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut result = s.to_string();
    for &(ch, entity) in HTML_ENTITIES {
        let mut buf = [0u8; 4];
        let replacement = ch.encode_utf8(&mut buf);
        result = result.replace(entity, replacement);
    }
    result
}

/// A VML shape's stated extent in points from its `style` attribute (`width:72pt;height:36pt`).
pub(crate) fn vml_extent(style: &str) -> Option<(f64, f64)> {
    let mut width = None;
    let mut height = None;
    for part in style.split(';') {
        let Some((name, value)) = part.split_once(':') else {
            continue;
        };
        let value = value.trim();
        let points = |text: &str| -> Option<f64> {
            let text = text.trim();
            let parse = |number: &str| number.trim().parse::<f64>().ok();
            let value = if let Some(number) = text.strip_suffix("pt") {
                parse(number)
            } else if let Some(number) = text.strip_suffix("in") {
                parse(number).map(|value| value * 72.0)
            } else if let Some(number) = text.strip_suffix("cm") {
                parse(number).map(|value| value * 72.0 / 2.54)
            } else if let Some(number) = text.strip_suffix("mm") {
                parse(number).map(|value| value * 72.0 / 25.4)
            } else if let Some(number) = text.strip_suffix("pc") {
                parse(number).map(|value| value * 12.0)
            } else if let Some(number) = text.strip_suffix("emu") {
                parse(number).map(|value| value / 12_700.0)
            } else if let Some(number) = text.strip_suffix("px") {
                parse(number).map(|value| value * 0.75)
            } else {
                parse(text)
            };
            value.filter(|value| value.is_finite() && *value >= 0.0)
        };
        match name.trim() {
            "width" => width = points(value),
            "height" => height = points(value),
            _ => {}
        }
    }
    Some((width?, height?))
}

#[cfg(test)]
pub(crate) mod test {
    use super::{
        escaped_x_string, escaped_x_string_attribute, fault_text, part_cut_note,
        part_lost_chunk_note, part_malformed_note, too_deep_note, unescaped_x_string,
    };

    /// A `width` × `height` RGB PNG whose samples vary with their position, so a test that needs
    /// a picture no reader can mistake for a flat colour has one.
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the samples are taken modulo 256, so they fit a byte"
    )]
    pub(crate) fn noisy_png(width: u32, height: u32) -> Vec<u8> {
        let mut image = image::RgbImage::new(width, height);
        for (x, y, pixel) in image.enumerate_pixels_mut() {
            *pixel = image::Rgb([
                (x.wrapping_mul(37) % 256) as u8,
                (y.wrapping_mul(59) % 256) as u8,
                ((x + y).wrapping_mul(23) % 256) as u8,
            ]);
        }
        let mut bytes = Vec::new();
        {
            use image::ImageEncoder as _;
            image::codecs::png::PngEncoder::new(&mut bytes)
                .write_image(
                    image.as_raw(),
                    width,
                    height,
                    image::ExtendedColorType::Rgb8,
                )
                .expect("a PNG encoder writes into memory");
        }
        bytes
    }

    /// A character the format cannot carry as itself — one XML forbids, and a carriage return,
    /// which XML would read back as a line feed — goes out as the format's own escape and comes
    /// back as itself.
    #[test]
    fn a_character_the_format_cannot_carry_survives_its_own_escape() {
        let text = "a\u{1}b\u{1f}c\rd";
        let escaped = escaped_x_string(text);
        assert_eq!(escaped, "a_x0001_b_x001F_c_x000D_d");
        assert_eq!(unescaped_x_string(&escaped), text);
    }

    /// A text that spells the escape is escaped itself, so it reads back as the text it was, and
    /// the five characters XML states as entities are the only other escape the text gains.
    #[test]
    fn a_text_spelling_the_escape_is_escaped_so_it_reads_back_as_itself() {
        assert_eq!(escaped_x_string("_x0001_"), "_x005F_x0001_");
        assert_eq!(unescaped_x_string("_x005F_x0001_"), "_x0001_");
        assert_eq!(escaped_x_string("a & b"), "a &amp; b");
        // The format defines no `_X` escape, so a text spelling one is the text it is, both ways.
        assert_eq!(escaped_x_string("_X0041_"), "_X0041_");
        assert_eq!(unescaped_x_string("_X0041_"), "_X0041_");
        // A text with nothing to undo is answered borrowed rather than copied.
        assert!(matches!(
            unescaped_x_string("plain"),
            std::borrow::Cow::Borrowed(_)
        ));
    }

    /// A tab and a line break are carried as themselves in an element's text, where they are
    /// content, and as the format's escape in an attribute value, where XML reads them back as a
    /// space.
    #[test]
    fn an_attribute_states_a_tab_and_a_line_break_with_the_escape() {
        let text = "a\tb\nc";
        assert_eq!(escaped_x_string(text), text);
        assert_eq!(escaped_x_string_attribute(text), "a_x0009_b_x000A_c");
        assert_eq!(unescaped_x_string("a_x0009_b_x000A_c"), text);
    }

    /// The reader's fault carries the part's own bytes — an entity name XML does not define is
    /// reported verbatim — so it is folded where it becomes the sentence a malformed part is named
    /// with, before the engine's own bound cuts it.
    #[test]
    fn a_fault_is_one_line_with_no_control_character() {
        assert_eq!(fault_text("a\nb\u{1b}[31m"), "a\\nb_[31m");
    }

    #[test]
    fn stopping_on_an_empty_element_closes_its_scope() {
        let (_, scopes) = super::events(br#"<a xmlns="urn:x"/>"#, |_, event| {
            !matches!(event, quick_xml::events::Event::Empty(_))
        });
        assert!(!scopes.still_open());
    }

    #[test]
    fn depth_first_by_parent_orders_children_after_their_parent_and_breaks_cycles() {
        // 0 root, 1 child of 0, 2 root, 3 child of 1, 4 child of 2.
        assert_eq!(
            super::depth_first_by_parent(&[None, Some(0), None, Some(1), Some(2)]),
            vec![
                (0, None),
                (1, Some(0)),
                (3, Some(1)),
                (2, None),
                (4, Some(2))
            ]
        );
        // A cycle is unreached from any root and follows in input order.
        assert_eq!(
            super::depth_first_by_parent(&[Some(1), Some(0), None]),
            vec![(2, None), (0, None), (1, None)]
        );
    }

    /// A part's name is folded where its sentence is built, so a name a document states cannot write
    /// into a reading's note or a render's report.
    #[test]
    fn every_sentence_that_names_a_part_folds_the_name() {
        let part = "word/a\nb\u{1b}[31m.xml";
        for line in [
            part_cut_note(part),
            part_lost_chunk_note(part),
            part_malformed_note(part, "a fault"),
            too_deep_note(part),
        ] {
            assert!(
                !line.chars().any(char::is_control) && !line.contains('\n'),
                "one line, no control character: {line:?}"
            );
            assert!(line.contains("word/a\\nb_[31m.xml"), "{line:?}");
        }
    }
}
