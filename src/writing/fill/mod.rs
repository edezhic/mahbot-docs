//! Filling a Word, presentation or workbook sample from a value map.
//!
//! The Word and presentation families follow a third-party template library (`docxtemplater`); this
//! module is a port of the part of it the fill uses, and its comments call it **the reference**. The
//! reference is not a dependency here, so its behaviour is reproduced part by part: the sample's XML
//! is lexed into markup, text and template tags; sections are paired and expanded to the element
//! they wrap; the result is rendered and joined back with the reference's own repair of an empty
//! table, row or cell.
//!
//! A section renders once or once per item of a list: the reference's own table of section values
//! decides it — a falsy value or an empty list renders nothing, a non-empty list renders once per
//! item with that item as the scope, a map renders once with itself as the scope, and any other
//! truthy value renders once with the scope unchanged — and sections nest, each repetition adding a
//! scope the names inside it are read from. A name is read from the innermost scope that answers it,
//! so one an item does not provide is read from the scope around it; a member whose value is null is
//! such a name, and one no scope answers is reported unfilled under the path it was looked up at.
//! Every name the answer prints is one line, flattened where it becomes answer text, so no name a
//! document holds can add a line the engine did not write.
//! What the port deliberately does not carry is the reference's own module surface and its
//! asynchronous scope resolution. The reference names no endnote part type at all; this port fills
//! endnotes too, a stated divergence.
//!
//! A list makes the answer's size the values' to choose, so two bounds keep one request's work
//! bounded: the copies a list multiplies (a section that renders once costs nothing, because the
//! sample already holds that copy) and the text those copies add. A request past either is refused
//! with the engine's own sentence rather than cut short. The answer is bounded too: a name every
//! copy of a section that repeats lacks is one entry stating how many copies lacked it, a name only
//! some copies lack is named by the first few paths and the rest are one entry that counts them —
//! counting places, so a path two loops reach is counted once — and the note an empty list raises
//! names the section's pattern rather than each instance of it.
//!
//! The workbook family does not go through the reference: [`workbook`] walks a worksheet's cells and
//! then its shared-string table. The two paths share the value check, the package open and — in
//! [`render`] — the plainer `{name}` pass. A workbook has no section mechanism, so it takes text,
//! numbers and booleans only; the families with sections take a list or a map as well, and refuse a
//! structure where one value is expected. A filled workbook's formula caches are refreshed from one
//! computation of the whole package, as the edit path refreshes them.
//!
//! The copy is written from the parts the sample holds: a folder entry is not a part, so the
//! sample's folder entries are not carried over, exactly as on the edit path. Nothing judges them —
//! the comparison parser treats a folder entry as invisible — but the copy differs there.

mod content;
mod errors;
mod lexer;
mod parser;
mod parts;
mod postparse;
mod render;
mod workbook;

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde_json::Value;

use super::{checked_values, opc, package, rounded_mebibytes, value_map, write_new};
use crate::operation::{Failure, Outcome, Request};
use crate::vocabulary::{Family, vocabulary};
use parts::Part;

/// Fill the request's sample into `output`.
///
/// The sample is never modified: it is read whole, its parts are rewritten in memory, and the copy
/// is written to `output` with `create_new`. The declared `format` names the family the caller
/// expects — `pptx` the presentation, `xlsx` the workbook, anything else (including an absent
/// value) the Word document — while what the sample really is comes
/// from its own parts. `formula` is the request's own `formula` value, parsed once by the operation
/// surface through [`super::formula_input`]; only a workbook reads it.
pub(crate) fn fill_operation(
    request: &Request,
    family: Family,
    output: &Path,
    formula: &crate::FormulaInput,
) -> Outcome {
    match run(request, family, output, formula) {
        Ok((missing, placeholders, notes)) => Outcome {
            outputs: vec![output.to_path_buf()],
            missing,
            placeholders: Some(placeholders),
            notes,
            ..Outcome::default()
        },
        Err(failure) => Outcome {
            failure: Some(failure),
            ..Outcome::default()
        },
    }
}

/// The workbook parts the fill and its formula refresh read or rewrite, in the vocabulary's
/// conventional spelling: the workbook, its relationships, the content types, the shared-string
/// table and every worksheet — each by conventional name and by the relationship the refresh
/// follows. A part none of them touches is left as the sample states it.
fn canonicalise_xlsx(parts: &mut [(String, Vec<u8>)]) -> Result<(), Failure> {
    for part in [
        package::CONTENT_TYPES,
        crate::package::family::WORKBOOK_PART,
        crate::package::family::WORKBOOK_RELS_PART,
        crate::package::family::SHARED_STRINGS_PART,
    ] {
        package::canonicalise_part(parts, part)?;
    }
    let shared = crate::formula::shared_strings_part(parts);
    if shared != crate::package::family::SHARED_STRINGS_PART {
        package::canonicalise_part(parts, &shared)?;
    }
    let mut sheets = crate::formula::sheet_parts(parts);
    for (name, _) in parts.iter() {
        if workbook::is_worksheet(name) && !sheets.contains(name) {
            sheets.push(name.clone());
        }
    }
    for sheet in &sheets {
        package::canonicalise_part(parts, sheet)?;
    }
    Ok(())
}

/// The operation's body: the values, the sample, and the filled package.
fn run(
    request: &Request,
    family: Family,
    output: &Path,
    formula: &crate::FormulaInput,
) -> Result<(Vec<String>, usize, Vec<String>), Failure> {
    let marks = &vocabulary().marks;
    // The value map is checked before the sample is opened. This engine checks the
    // destination first (the operation surface does), so a request wrong in both ways answers the
    // destination here; the difference is invisible through the comparison, which hands every case a
    // real directory.
    let values = if family == Family::Xlsx {
        // A workbook has no section mechanism: a list in a cell would have to be joined into text.
        checked_values(request)?
    } else {
        // A family with sections takes any JSON value, because a list repeats a section and a map is
        // a section's own scope. A structure where a single value is expected is refused when that
        // placeholder renders, and a member whose value is null is a name the caller gave no value
        // for, so the enclosing scope is asked and the name is reported if nothing answers.
        value_map(request)?
    };
    let mut scope = render::Scope::new(values);
    let Some(template) = request.values.get("template").and_then(Value::as_str) else {
        // Nothing above checks `template`, so an absent or non-string one is the engine's own
        // failure rather than the caller's.
        return Err(Failure::engine());
    };
    let path = Path::new(template);
    // The read and the package are shared with `Editor::open`. A package holding no family part is
    // not refused here: the Word and presentation paths refuse it in `content::select`, whose
    // `filetype_not_identified` answer is the vocabulary's own sentence, while the workbook path
    // produces the package as it stands.
    // The package's own bytes are the edit path's source, not the fill's: they are released here.
    let package::Opened {
        parts,
        family: real,
        ..
    } = package::read_named(path, family)?;
    // A package whose parts are another family's is refused before `content::select` runs, so the
    // sentence names the file rather than the family its content types name.
    if let Some(real) = real
        && real != family
    {
        let hint = marks.get("fill_wrong_family_hint").to_string();
        return Err(Failure::usage(marks.format(
            "edit_wrong_family",
            &[
                ("noun", "sample"),
                ("family", real.as_str()),
                ("expected", family.as_str()),
                ("hint", &hint),
            ],
        )));
    }
    let mut filled = parts;
    let mut answer = Filling::default();
    let mut refresh_notes = Vec::new();
    if family == Family::Xlsx {
        canonicalise_xlsx(&mut filled)?;
        workbook::fill(&mut filled, &scope, &mut answer)?;
        // A filled workbook's formula caches are refreshed from one computation of the whole
        // package, exactly as the edit path refreshes them. The fill path walks no other part of
        // its own, so the refresh is held to the whole edit-work budget.
        refresh_notes = super::xlsx::refresh_within_budget(&mut filled, formula)?.notes();
    } else {
        package::canonicalise_part(&mut filled, package::CONTENT_TYPES)?;
        let selection = content::select(&filled).map_err(|reason| fill_failure([reason]))?;
        for (part, _) in &selection.templated {
            package::canonicalise_part(&mut filled, part)?;
        }
        if selection.config.family == Family::Pptx {
            let notes: Vec<String> = filled
                .iter()
                .map(|(name, _)| name.clone())
                .filter(|name| is_notes_slide(name))
                .collect();
            for part in &notes {
                package::canonicalise_part(&mut filled, part)?;
            }
        }
        let lexed = lex_parts(&filled, &selection)?;
        let compiled = compile_parts(lexed, &selection, &mut answer)?;
        render_parts(compiled, &mut filled, &selection, &mut scope, &mut answer)?;
        fill_presenter_notes(&mut filled, selection.config.family, &scope, &mut answer)?;
    }
    let mut description_notes = Vec::new();
    super::description::apply_fill(
        &mut filled,
        request.values.get("metadata"),
        &mut description_notes,
    )?;
    let written = package::write_package(&filled).map_err(|failure| {
        Failure::internal(marks.format(FILL_WRITE_FAILED, &[("message", &failure.to_string())]))
    })?;
    write_new(output, &written, FILL_WRITE_FAILED)?;
    let missing = answer.missing_names();
    let mut notes = answer.notes();
    notes.extend(refresh_notes);
    notes.extend(description_notes);
    Ok((missing, answer.tags.len(), notes))
}

/// The lex pass, with the section properties each part states.
///
/// Every part is lexed before any is parsed: a part the lexer throws on stops the fill
/// with that sentence alone, while the balance errors it collects are reported beside the postparse
/// failures of every part. Each part keeps the section properties it states.
fn lex_parts<'a>(
    filled: &[(String, Vec<u8>)],
    selection: &'a content::Selection,
) -> Result<Vec<LexedPart<'a>>, Failure> {
    let positions: HashMap<&str, usize> = filled
        .iter()
        .enumerate()
        .map(|(index, (name, _))| (name.as_str(), index))
        .collect();
    let mut lexed: Vec<LexedPart<'a>> = Vec::new();
    for (part_name, content_type) in &selection.templated {
        // A content type naming a part the archive does not hold has nothing to render, so the
        // sample is produced with that part absent rather than refused. No generated sample
        // declares one.
        let Some(&position) = positions.get(part_name.as_str()) else {
            continue;
        };
        let text = String::from_utf8_lossy(&filled[position].1).into_owned();
        let lexed_part = lexer::lex(&text, selection.config).map_err(|error| match error {
            lexer::LexError::Template(error) => fill_failure([error]),
            lexer::LexError::Repeated => repeated_change_failure(),
        })?;
        let parsed = parser::parse(lexed_part.parts, selection.config);
        let sects = postparse::get_sect_pr(&parsed);
        lexed.push(LexedPart {
            position,
            part_name,
            content_type,
            errors: lexed_part.errors,
            parsed,
            sects,
        });
    }
    Ok(lexed)
}

/// The postparse pass. Every part is parsed before any is postparsed, and each
/// part's own failures in that part's order: its lexer errors, then its postparse errors.
fn compile_parts<'a>(
    lexed: Vec<LexedPart<'a>>,
    selection: &'a content::Selection,
    answer: &mut Filling,
) -> Result<Vec<Compiled<'a>>, Failure> {
    let bound = vocabulary().engine.template_nesting_max;
    let mut compiled: Vec<Compiled<'a>> = Vec::new();
    let mut compile_errors: Vec<errors::TemplateError> = Vec::new();
    for part in lexed {
        let LexedPart {
            position,
            part_name,
            content_type,
            parsed,
            sects,
            errors: lex_errors,
        } = part;
        let mut errors = errors::Errors::default();
        errors.extend(lex_errors);
        let mut context = postparse::Context::new(selection.config, bound, &sects);
        let postparsed = postparse::postparse(parsed, &mut context, 0, None);
        let tags = context.tags;
        match postparsed {
            Ok(postparsed) => {
                answer.tags.extend(tags);
                compiled.push(Compiled {
                    position,
                    part_name,
                    content_type,
                    postparsed,
                    sects,
                });
            }
            Err(postparse::Error::Nested(depth)) => return Err(nested_failure(depth, bound)),
            Err(postparse::Error::Template(found)) => errors.extend(found),
        }
        compile_errors.extend(errors.into_named(part_name));
    }
    if compile_errors.is_empty() {
        Ok(compiled)
    } else {
        Err(fill_failure(compile_errors))
    }
}

/// The render pass: every part is rendered before any is written, so a part that fails leaves the
/// sample untouched.
fn render_parts(
    compiled: Vec<Compiled<'_>>,
    filled: &mut [(String, Vec<u8>)],
    selection: &content::Selection,
    scope: &mut render::Scope<'_>,
    answer: &mut Filling,
) -> Result<(), Failure> {
    let mut render_errors: Vec<errors::TemplateError> = Vec::new();
    let mut rendered: Vec<(usize, String)> = Vec::new();
    for mut part in compiled {
        let mut state = render::State::new(
            selection.config,
            content::linebreaks(part.content_type),
            &part.sects,
            part.content_type,
        );
        let mut output = Vec::new();
        render::render(&mut part.postparsed, scope, &mut state, answer, &mut output);
        // The values asked for more than one of the two bounds allows: nothing is written, so the
        // refusal is the whole answer.
        if let Some(failure) = answer.failure.take() {
            return Err(failure);
        }
        if !state.errors.is_empty() {
            render_errors.extend(state.errors.into_named(part.part_name));
            continue;
        }
        let filled_text = render::postrender(output, selection.config, part.content_type).concat();
        let before = String::from_utf8_lossy(&filled[part.position].1);
        if filled_text != before {
            rendered.push((part.position, filled_text));
        }
    }
    if !render_errors.is_empty() {
        return Err(fill_failure(render_errors));
    }
    for (position, content) in rendered {
        filled[position].1 = content.into_bytes();
    }
    Ok(())
}

/// `fill` run over one part's `bytes`, with the failures it raised named for that part and added to
/// `failures`: a failure names the part it was found in, and within a part the same tag in the same
/// scope is named once however many copies reach it.
fn fill_part(
    bytes: &mut Vec<u8>,
    part_name: &str,
    failures: &mut Vec<errors::TemplateError>,
    mut fill: impl FnMut(&str, &mut errors::Errors) -> String,
) {
    let mut part_failures = errors::Errors::default();
    let text = String::from_utf8_lossy(bytes).into_owned();
    let filled = fill(&text, &mut part_failures);
    if filled != text {
        *bytes = filled.into_bytes();
    }
    failures.extend(part_failures.into_named(part_name));
}

/// The presenter-notes pass. A notes page is not a part the reference renders, so it is filled with a
/// plainer pass that understands only `{name}`: a section tag on a notes page is a literal name.
fn fill_presenter_notes(
    filled: &mut [(String, Vec<u8>)],
    family: Family,
    scope: &render::Scope<'_>,
    answer: &mut Filling,
) -> Result<(), Failure> {
    if family != Family::Pptx {
        return Ok(());
    }
    let mut failures: Vec<errors::TemplateError> = Vec::new();
    for (part_name, bytes) in filled {
        if is_notes_slide(part_name) {
            fill_part(bytes, part_name, &mut failures, |text, part_failures| {
                render::fill_text_containers(
                    text,
                    "a:p",
                    render::Run::Drawing,
                    scope,
                    answer,
                    part_failures,
                )
            });
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(fill_failure(failures))
    }
}

/// The mark a write of the filled package answers with.
const FILL_WRITE_FAILED: &str = "fill_write_failed";

/// The section properties' header and footer reference elements: the ones a copy past the first
/// drops, and the ones a body counts to decide whether it states exactly one.
pub(super) const HEADER_FOOTER_REFS: [&str; 2] = ["w:headerReference", "w:footerReference"];

/// The section type a copy past the first declares itself as: what the copy writes, and what the
/// section following a body is read for.
pub(super) const CONTINUOUS_TYPE: &str = "w:val=\"continuous\"";

/// One fill in progress: the names the sample declared, the names no value answered, the notes it
/// raises, the work it has spent, and the refusal it answers with once the values ask for more than
/// one of the two bounds allows.
#[derive(Default)]
struct Filling {
    tags: HashSet<String>,
    /// The names no value answered, one entry per name.
    missing: Vec<Missing>,
    /// The index in `missing` of each name, keyed by [`Missing::pattern`].
    seen_missing: HashMap<String, usize>,
    /// The sections an inverted section addresses: a template that states its own marker for an
    /// empty list is not also told the section produced nothing.
    inverted: HashSet<String>,
    /// The sections an empty list left with nothing to render.
    empty_lists: Vec<String>,
    /// The section copies this run has rendered past the sample's own, against the vocabulary's
    /// bound: a section that renders once adds nothing, because the sample already holds that copy.
    extra_copies: usize,
    /// The bytes the copies past the first have added, against the vocabulary's bound.
    added_bytes: u64,
    /// The refusal the run answers with once the values ask for more than one of the two bounds
    /// allows.
    failure: Option<Failure>,
}

/// A name no value answered, and the copies that lacked it.
struct Missing {
    /// The name with every item index left out: `orders[].lines[].qty`. The gaps of one name are
    /// grouped by it, however many sections read it.
    pattern: String,
    /// The path of each gap that is named, at most `engine.template_missing_max` of them.
    named: Vec<String>,
    /// The gaps past the cap, by the path each was looked up at, counted rather than named. A place
    /// two loops over one name both reach is in here once, so the count is of places and not of the
    /// loops that met them.
    unnamed: HashSet<String>,
    /// The sections that lacked the name, in the order they were first met.
    sections: Vec<Lacking>,
}

/// One section a name was missing from: the section, the copies it renders, how many of them lacked
/// the name, and the copy the last gap was counted in — two placeholders of one copy are one gap.
struct Lacking {
    section: u64,
    copies: usize,
    gaps: usize,
    last: usize,
}

impl Filling {
    /// Charge `copies` copies of one section: the copies past the first are what a list multiplies,
    /// so a section that renders once charges nothing and a sample without a list is never refused.
    /// False once the values ask for more than the bound allows, with the refusal the run answers
    /// with: a report is never cut short.
    fn charge_copies(&mut self, copies: usize) -> bool {
        self.extra_copies = self.extra_copies.saturating_add(copies.saturating_sub(1));
        let max = vocabulary().engine.template_repeat_max;
        if self.extra_copies <= max {
            return true;
        }
        self.refuse("fill_repeat_max", &[("max", &max.to_string())]);
        false
    }

    /// Charge the text one copy past the first has added, against the vocabulary's byte bound: a
    /// copy count alone would leave a small sample free to ask for gigabytes of output.
    fn charge_bytes(&mut self, added: u64) -> bool {
        self.added_bytes = self.added_bytes.saturating_add(added);
        let limit = vocabulary().engine.template_fill_max_bytes;
        if self.added_bytes <= limit {
            return true;
        }
        self.refuse(
            "fill_size_max",
            &[("limit_megabytes", &rounded_mebibytes(limit))],
        );
        false
    }

    /// Keep the run's first refusal: every charge past the bound answers the same sentence, and the
    /// run stops at the first.
    fn refuse(&mut self, mark: &str, values: &[(&str, &str)]) {
        if self.failure.is_none() {
            self.failure = Some(Failure::usage(vocabulary().marks.format(mark, values)));
        }
    }

    /// Note that a section produced nothing because its value is an empty list. The note names the
    /// section by its path with the item indices left out — `orders[].lines` — rather than each
    /// instance of it, so a long report answers once per section.
    fn empty_list(&mut self, section: String) {
        if !self.empty_lists.contains(&section) {
            self.empty_lists.push(section);
        }
    }

    /// Note that an inverted section addresses `section`, the template's own marker for the case an
    /// empty list renders nothing.
    fn inverted(&mut self, section: String) {
        self.inverted.insert(section);
    }

    /// Note that no value answered `name` at `path`, whose item indices `pattern` leaves out, in the
    /// copy of a section `site` names. A name two placeholders of one copy lack is one gap.
    fn missing_name(&mut self, pattern: &str, path: &str, site: render::Site) {
        let index = if let Some(&index) = self.seen_missing.get(pattern) {
            index
        } else {
            self.missing.push(Missing {
                pattern: pattern.to_string(),
                named: Vec::new(),
                unnamed: HashSet::new(),
                sections: Vec::new(),
            });
            self.seen_missing
                .insert(pattern.to_string(), self.missing.len() - 1);
            self.missing.len() - 1
        };
        let entry = &mut self.missing[index];
        // The root scope is one section of one copy for the whole fill, so a name it does not answer
        // is one gap however many parts state it.
        let new_gap = match entry
            .sections
            .iter_mut()
            .find(|record| record.section == site.section)
        {
            Some(record) if record.last == site.index => false,
            Some(record) => {
                record.last = site.index;
                record.gaps = record.gaps.saturating_add(1);
                true
            }
            None => {
                entry.sections.push(Lacking {
                    section: site.section,
                    copies: site.copies,
                    gaps: 1,
                    last: site.index,
                });
                true
            }
        };
        // A path already named stands for this gap too, and a place the counted tail already holds is
        // counted once, so neither the named paths nor the tail repeats a place another loop reached.
        if new_gap && !entry.named.iter().any(|seen| seen == path) {
            if entry.named.len() < vocabulary().engine.template_missing_max {
                entry.named.push(path.to_string());
            } else {
                entry.unnamed.insert(path.to_string());
            }
        }
    }

    /// The names no value answered. A name every copy of a section that repeats lacked is one entry
    /// stating how many copies lacked it, so a long report answers once; a name only some copies
    /// lacked is named by the first few paths, so one gap in a long report can be found, and the
    /// rest are one entry that counts them, so the answer does not grow with the values.
    fn missing_names(&self) -> Vec<String> {
        let marks = &vocabulary().marks;
        let mut names = Vec::new();
        for missing in &self.missing {
            let every_copy = !missing.sections.is_empty()
                && missing
                    .sections
                    .iter()
                    .all(|record| record.copies > 1 && record.gaps == record.copies);
            if every_copy {
                let copies: usize = missing.sections.iter().map(|record| record.copies).sum();
                names.push(marks.format(
                    "fill_missing_copies",
                    &[("name", &missing.pattern), ("copies", &copies.to_string())],
                ));
                continue;
            }
            names.extend(missing.named.iter().cloned());
            if !missing.unnamed.is_empty() {
                names.push(marks.format(
                    "fill_missing_more",
                    &[
                        ("name", &missing.pattern),
                        ("more", &missing.unnamed.len().to_string()),
                    ],
                ));
            }
        }
        names
    }

    /// The notes one fill raises: a section an empty list left with nothing, unless the template
    /// states its own marker for it. Both are keyed by the section's pattern — its path with the
    /// item indices left out — so a note about one section is neither raised nor suppressed by
    /// another of the same name in a different scope.
    fn notes(&self) -> Vec<String> {
        self.empty_lists
            .iter()
            .filter(|section| !self.inverted.contains(*section))
            .map(|section| {
                vocabulary()
                    .marks
                    .format("note_fill_empty_list", &[("name", section)])
            })
            .collect()
    }
}

/// One part after the lex pass: its tags assembled and the failures its lexer collected, waiting
/// for the postparse pass.
struct LexedPart<'a> {
    position: usize,
    part_name: &'a str,
    content_type: &'a str,
    parsed: Vec<Part>,
    sects: Vec<Vec<Part>>,
    errors: Vec<errors::TemplateError>,
}

/// One part that compiled, waiting for the render pass.
struct Compiled<'a> {
    position: usize,
    part_name: &'a str,
    content_type: &'a str,
    postparsed: Vec<Part>,
    sects: Vec<Vec<Part>>,
}

/// The engine's own refusal for a sample whose delimiter changes return to a pair the scan has
/// already restarted with, which the reference would walk forever.
fn repeated_change_failure() -> Failure {
    Failure::internal(vocabulary().marks.format("fill_delimiters_repeat", &[]))
}

/// The engine's own refusal for a sample whose sections nest deeper than it walks.
fn nested_failure(depth: usize, bound: usize) -> Failure {
    Failure::internal(vocabulary().marks.format(
        "fill_nested",
        &[("depth", &depth.to_string()), ("max", &bound.to_string())],
    ))
}

/// A notes page's part name, as the pattern matches it.
fn is_notes_slide(name: &str) -> bool {
    let number = name
        .strip_prefix(crate::package::family::PPTX_NOTES_SLIDES_PREFIX)
        .and_then(|rest| rest.strip_prefix("notesSlide"))
        .and_then(|rest| rest.strip_suffix(".xml"));
    number.is_some_and(opc::is_digits)
}

/// The sentence a sample's compile, render or part-selection failure is answered with. A failure is
/// named once however many copies or occurrences of a tag raised it — [`errors::Errors`] is the one
/// place that decides — so the answer's size is the sample's to choose rather than the values'.
fn fill_failure(errors: impl IntoIterator<Item = errors::TemplateError>) -> Failure {
    let details: Vec<String> = errors.into_iter().map(|error| error.detail()).collect();
    Failure::usage(
        vocabulary()
            .marks
            .format("fill_compile_failed", &[("reason", &details.join("; "))]),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::operation::{Destination, execute};
    use crate::test_support::build;
    use crate::testing::scratch;
    use serde_json::json;

    /// One request against `template`, written into `directory`.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "a test reads better with a literal value than with a borrow of one"
    )]
    fn fill(directory: &Path, template: &Path, format: &str, values: Value) -> Outcome {
        execute(&Request {
            operation: "fill_template".to_string(),
            values: json!({
                "template": template.to_string_lossy(),
                "format": format,
                "values": values,
            })
            .as_object()
            .cloned()
            .unwrap_or_default(),
            destination: Destination {
                directory: directory.to_path_buf(),
                base_name: "filled".to_string(),
            },
        })
    }

    #[test]
    fn the_property_parts_the_model_excludes_are_filled_too() {
        // The comparison's OOXML parser states that `docProps/app.xml` and `docProps/custom.xml` are
        // excluded, so the comparison cannot see a substitution in either. They are rendered, and
        // so must the port.
        let directory = scratch();
        let template = directory.path().join("parts.docx");
        std::fs::write(&template, build::docx_fill_parts()).expect("the sample is written");
        let outcome = fill(
            directory.path(),
            &template,
            "docx",
            json!({
                "main": "Body value", "hdr": "Header value", "ftr": "Footer value",
                "ftn": "Footnote value", "cmt": "Comment value", "e": "Endnote value",
                "s": "Settings value", "core": "Core title", "app": "Company value",
                "custom": "Custom value", "diag": "Diagram value", "draw": "Drawing value",
                "cx": "Cover value", "cx2": "Other value", "x": "Field value",
            }),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let produced = &outcome.outputs[0];
        let app = crate::test_support::part(produced, "docProps/app.xml");
        assert!(
            app.contains("Company value") && !app.contains("{app}"),
            "{app}"
        );
        let custom = crate::test_support::part(produced, "docProps/custom.xml");
        assert!(
            custom.contains("Custom value") && !custom.contains("{custom}"),
            "{custom}"
        );
    }

    #[test]
    fn a_balance_error_and_a_pairing_error_are_reported_together() {
        // The balance errors collected are reported and the partial result is still parsed,
        // so the pairing failure is reported beside them.
        let directory = scratch();
        let template = directory.path().join("both.docx");
        let body = "<w:p><w:r><w:t>{{#a}x{/b}</w:t></w:r></w:p>";
        std::fs::write(&template, build::docx_fill_body(body)).expect("the sample is written");
        let failure = fill(directory.path(), &template, "docx", json!({}))
            .failure
            .expect("the sample is refused");
        assert_eq!(
            failure.reason,
            concat!(
                "the sample cannot be filled: ",
                "The tag beginning with \"{{#a}x\" has duplicate open tags …{{#a}x… ",
                "word/document.xml; ",
                "The tag \"a\" is closed by the tag \"b\" word/document.xml",
            )
        );
    }

    #[test]
    fn every_pairing_error_in_a_part_is_reported() {
        // The reference's pair transformer collects each mismatch it finds rather than stopping at
        // the first, so both sections are named.
        let directory = scratch();
        let template = directory.path().join("pairs.docx");
        let body = "<w:p><w:r><w:t>{#a}x{/b} {#c}y{/d}</w:t></w:r></w:p>";
        std::fs::write(&template, build::docx_fill_body(body)).expect("the sample is written");
        let failure = fill(directory.path(), &template, "docx", json!({}))
            .failure
            .expect("the sample is refused");
        assert_eq!(
            failure.reason,
            concat!(
                "the sample cannot be filled: ",
                "The tag \"a\" is closed by the tag \"b\" word/document.xml; ",
                "The tag \"c\" is closed by the tag \"d\" word/document.xml",
            )
        );
    }

    #[test]
    fn a_sample_that_repeats_a_delimiter_change_is_refused_as_an_engine_failure() {
        // The same change is re-entered forever, so nothing about this sample is
        // reproduced: the refusal is the engine's own, and its class says so.
        let directory = scratch();
        let template = directory.path().join("repeated-change.docx");
        std::fs::write(
            &template,
            build::docx_fill_body("<w:p><w:r><w:t>{={ }=</w:t></w:r></w:p>"),
        )
        .expect("the sample is written");
        let failure = fill(directory.path(), &template, "docx", json!({}))
            .failure
            .expect("the sample is refused");
        assert!(!failure.is_usage(), "{failure:?}");
        assert_eq!(
            failure.reason,
            "the sample holds delimiter changes that never close and name delimiters an earlier \
             change already restarted the scan with, so filling it would never finish"
        );
    }

    #[test]
    fn a_deeply_nested_sample_is_refused_rather_than_aborting() {
        let directory = scratch();
        let template = directory.path().join("nested.docx");
        let bound = vocabulary().engine.template_nesting_max;
        let mut body = String::from("<w:p><w:r><w:t>");
        for depth in 0..=bound {
            let _ = std::fmt::Write::write_fmt(&mut body, format_args!("{{#s{depth}}}"));
        }
        body.push('x');
        for depth in (0..=bound).rev() {
            let _ = std::fmt::Write::write_fmt(&mut body, format_args!("{{/s{depth}}}"));
        }
        body.push_str("</w:t></w:r></w:p>");
        std::fs::write(&template, build::docx_fill_body(&body)).expect("the sample is written");
        let outcome = fill(directory.path(), &template, "docx", json!({}));
        let failure = outcome.failure.expect("the sample is refused");
        assert!(!failure.is_usage(), "{failure:?}");
        assert_eq!(
            failure.reason,
            format!(
                "the sample nests sections {} deep, and the engine reads at most {bound}",
                bound + 1
            )
        );
    }

    /// A value the fill writes into a workbook is stated the way a spreadsheet states a text: a
    /// character XML cannot carry goes out as the format's own escape, so the produced package stays
    /// one another program opens.
    #[test]
    fn a_workbook_fill_escapes_a_character_xml_cannot_carry() {
        let directory = scratch();
        let template = directory.path().join("escape.xlsx");
        std::fs::write(&template, build::xlsx_template()).expect("the sample is written");
        let outcome = fill(
            directory.path(),
            &template,
            "xlsx",
            json!({ "name": "a\u{1}b", "city": "c" }),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let sheet = crate::test_support::part(&outcome.outputs[0], "xl/worksheets/sheet1.xml");
        assert!(sheet.contains("a_x0001_b"), "{sheet}");
        assert!(
            !sheet.contains('\u{1}'),
            "no raw control character: {sheet}"
        );
    }

    #[test]
    fn a_workbook_package_with_no_family_part_is_produced_rather_than_refused() {
        // The workbook filler identifies a package by its part names and returns
        // silently when it finds none, so a plain package is copied through. The comparison parser
        // refuses such a package, so no recorded case states it; the crate's own test
        // pins it.
        let directory = scratch();
        let template = directory.path().join("no-family.xlsx");
        std::fs::write(&template, build::xlsx_no_family()).expect("the sample is written");
        let outcome = fill(directory.path(), &template, "xlsx", json!({ "a": "b" }));
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        assert_eq!(outcome.placeholders, Some(0));
        assert!(outcome.missing.is_empty(), "{:?}", outcome.missing);
        let produced = &outcome.outputs[0];
        assert_eq!(
            crate::writing::read_package(
                &std::fs::read(produced).expect("the produced package is readable")
            )
            .expect("the produced package is a ZIP"),
            crate::writing::read_package(&build::xlsx_no_family()).expect("the sample is a ZIP"),
        );
    }
}
