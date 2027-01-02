//! Rewriting every reference carrier a sheet shift, rename or delete changes: formulas, rule
//! formulas, defined names, chart series, table and pivot references, drawing anchors and links.
//!
//! Formulas are rewritten token by token: the lexer's spans keep every byte the formula did not
//! state as a reference, so a string literal, a structured reference, an external-workbook
//! reference and every operator are carried through as written. A reference the shift moves is
//! moved by [`shift`](super::shift); a reference a delete removes becomes `#REF!`. References the
//! edit cannot move are named in the answer.
//!
//! Hyperlink relationship targets keep the document's own fragment spelling: only the sheet-name
//! part and a reference that actually moves are rewritten, and the rest of the fragment is carried
//! as written. A target whose sheet name changes to a spelling that needs quotes is re-emitted in
//! quoted form; whether an outside reader accepts that quoted target is unverified.

use std::collections::{HashMap, HashSet};

use super::super::opc::relationships;
use super::part_too_deep;
use super::{
    CHART_PART, COLUMN, Editor, PIVOT_CACHE_DEFINITION_PART, PIVOT_TABLE_PART, ROW, Rect,
    SheetList, TABLE_PART, WORKBOOK, reference_rect, sheet_column_max, sheet_row_max,
    workbook_sheet_list,
};
use crate::formula::Error;
use crate::formula::lexer::{self, Spanned, Token};
use crate::formula::refs::{parse_area, parse_cell_ref, parse_column, parse_row};
use crate::operation::Failure;
use crate::package::rels::Relationship;
use crate::support::{
    escaped_x_string, escaped_x_string_attribute, part_directory, percent_decode, plural,
    rels_part_for, resolve_part,
};
use crate::vocabulary::vocabulary;
use crate::writing::xml;

/// The chart parts' series formula elements, matched by local name under whatever prefix the part
/// binds the chart namespace to.
const CHART_FORMULA_ELEMENTS: &[&str] = &["f"];
/// The table parts' formula elements.
const TABLE_FORMULA_ELEMENTS: &[&str] = &["calculatedColumnFormula", "totalsRowFormula"];
/// The worksheet rule formula elements; `xm:f` is classified separately because it is both a rule
/// formula and a sparkline source.
const RULE_FORMULA_ELEMENTS: &[&str] = &["formula", "formula1", "formula2"];
/// What a rewrite does to a reference.
#[derive(Clone, Copy)]
pub(super) enum Edit<'a> {
    Shift {
        sheet: &'a str,
        axis: &'a str,
        at: u64,
        delta: i64,
    },
    Rename {
        from: &'a str,
        to: &'a str,
    },
    DeleteSheet {
        sheet: &'a str,
    },
}

impl Edit<'_> {
    /// The sheet the operation acts on, for deciding whether a carrier is on another sheet.
    fn target_sheet(&self) -> Option<&str> {
        match self {
            Self::Shift { sheet, .. } | Self::DeleteSheet { sheet } => Some(sheet),
            Self::Rename { .. } => None,
        }
    }
}

/// What rewriting one formula found: whether it turned into `#REF!`, and whether a reference it
/// cannot move was left as the document states it.
#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one flag per formula outcome the answer names"
)]
struct FormulaReport {
    error: bool,
    external: bool,
    three_dimensional: bool,
    unreadable: bool,
}

impl FormulaReport {
    fn merge(&mut self, other: &Self) {
        self.error |= other.error;
        self.external |= other.external;
        self.three_dimensional |= other.three_dimensional;
        self.unreadable |= other.unreadable;
    }
}

/// The reference kinds and `#REF!` counts one operation produced.
#[derive(Default)]
pub(super) struct Outcome {
    left: Vec<&'static str>,
    kinds: ReferenceKinds,
    name_errors: Vec<String>,
}

/// The kinds of reference carrier one operation found or turned into `#REF!`.
#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one flag per carrier kind the answer names"
)]
pub(super) struct ReferenceKinds {
    pub(super) formulas: usize,
    pub(super) rule_formulas: bool,
    pub(super) sparklines: bool,
    pub(super) defined_names: bool,
    pub(super) chart_series: bool,
    pub(super) links: bool,
    pub(super) table_ranges: bool,
    pub(super) table_formulas: bool,
    pub(super) pivot_cache: bool,
    pub(super) pivot_tables: bool,
    pub(super) other_sheets: bool,
    pub(super) unreadable: bool,
}

impl ReferenceKinds {
    pub(super) fn merge(&mut self, other: &Self) {
        self.formulas = self.formulas.saturating_add(other.formulas);
        self.rule_formulas |= other.rule_formulas;
        self.sparklines |= other.sparklines;
        self.defined_names |= other.defined_names;
        self.chart_series |= other.chart_series;
        self.links |= other.links;
        self.table_ranges |= other.table_ranges;
        self.table_formulas |= other.table_formulas;
        self.pivot_cache |= other.pivot_cache;
        self.pivot_tables |= other.pivot_tables;
        self.other_sheets |= other.other_sheets;
        self.unreadable |= other.unreadable;
    }

    /// The carrier kinds in the words an answer prints, including the left-reference diagnostics.
    pub(super) fn marks(&self) -> Vec<String> {
        self.marks_with(true)
    }

    /// `include_diagnostics` keeps the kinds named by their own note: an unreadable formula is a
    /// left reference rather than a `#REF!` conversion, and a defined name that became `#REF!` is
    /// named by its own note, so both are omitted from the error note.
    fn marks_with(&self, include_diagnostics: bool) -> Vec<String> {
        let marks = &vocabulary().marks;
        let mut kinds = Vec::new();
        if self.formulas > 0 {
            kinds.push(marks.format(
                "edit_kind_formulas",
                &[
                    ("count", &self.formulas.to_string()),
                    ("s", plural(self.formulas)),
                ],
            ));
        }
        if self.rule_formulas {
            kinds.push(marks.get("edit_kind_rule_formulas").to_owned());
        }
        if self.sparklines {
            kinds.push(marks.get("edit_kind_sparklines").to_owned());
        }
        if include_diagnostics && self.defined_names {
            kinds.push(marks.get("edit_kind_defined_names").to_owned());
        }
        if self.chart_series {
            kinds.push(marks.get("edit_kind_chart_series").to_owned());
        }
        if self.table_formulas {
            kinds.push(marks.get("edit_kind_table_formulas").to_owned());
        }
        if self.table_ranges {
            kinds.push(marks.get("edit_kind_table_ranges").to_owned());
        }
        if self.links {
            kinds.push(marks.get("edit_kind_links").to_owned());
        }
        if self.pivot_cache {
            kinds.push(marks.get("edit_kind_pivot_cache").to_owned());
        }
        if self.pivot_tables {
            kinds.push(marks.get("edit_kind_pivot_tables").to_owned());
        }
        if self.other_sheets {
            kinds.push(marks.get("edit_kind_other_sheets").to_owned());
        }
        if include_diagnostics && self.unreadable {
            kinds.push(marks.get("edit_kind_unreadable_formulas").to_owned());
        }
        kinds
    }
}

impl Outcome {
    fn left(&mut self, key: &'static str) {
        if !self.left.contains(&key) {
            self.left.push(key);
        }
    }

    fn merge_report(&mut self, report: &FormulaReport) {
        self.record_left(report.external, report.three_dimensional, report.unreadable);
    }

    fn record_left(&mut self, external: bool, three_dimensional: bool, unreadable: bool) {
        if external {
            self.left("edit_kind_external");
        }
        if three_dimensional {
            self.left("edit_kind_three_dimensional");
        }
        if unreadable {
            self.left("edit_kind_unreadable_formulas");
        }
    }

    /// Raise the notes the operation owes, with `what` naming the operation for both notes.
    pub(super) fn emit(&self, editor: &mut Editor, what: &str) {
        let marks = &vocabulary().marks;
        if !self.left.is_empty() {
            let kinds: Vec<&str> = self.left.iter().map(|key| marks.get(key)).collect();
            editor.note(
                marks.format(
                    "edit_left_note",
                    &[("what", what), ("kinds", &xml::listed(&kinds, "and"))],
                ),
                true,
            );
        }
        let kinds = self.kinds.marks_with(false);
        if !kinds.is_empty() {
            editor.note(
                marks.format(
                    "edit_ref_error_note",
                    &[("what", what), ("kinds", &xml::listed(&kinds, "and"))],
                ),
                true,
            );
        }
        if !self.name_errors.is_empty() {
            let count = self.name_errors.len();
            editor.note(
                marks.format(
                    "edit_name_ref_error",
                    &[
                        ("s", plural(count)),
                        ("names", &xml::listed(&self.name_errors, "and")),
                    ],
                ),
                true,
            );
        }
    }
}

// ── the formula rewriter ────────────────────────────────────────────────────────────────────

/// One sheet qualifier of a reference, as the lexer read it and the formula spelled it.
pub(super) enum Qualifier<'a> {
    Single {
        name: String,
        raw: &'a str,
        external: bool,
    },
    Span {
        first: String,
        second: String,
        raw: &'a str,
        external: bool,
    },
}

/// What follows a qualifier, or stands on its own, as a reference body.
pub(super) struct Body {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) next_index: usize,
    pub(super) kind: BodyKind,
    pub(super) reference: String,
}

pub(super) enum BodyKind {
    Reference,
    Name,
    Structured,
    Other,
}

/// The context a rewrite needs beyond the formula text: the workbook's sheet order and the edit.
struct Ctx<'a> {
    order: &'a [String],
    edit: &'a Edit<'a>,
}

/// One reference-shaped piece of a formula, with its byte span.
pub(super) enum FormulaRef<'a> {
    Qualified {
        start: usize,
        end: usize,
        qualifier: Qualifier<'a>,
        body: Option<Body>,
    },
    Unqualified {
        start: usize,
        end: usize,
        body: Body,
    },
}

/// The reference-shaped pieces of a formula, in document order.
pub(super) struct FormulaRefs<'a> {
    tokens: &'a [Spanned],
    text: &'a str,
    index: usize,
    external: bool,
}

/// Walk the reference-shaped pieces of a lexed formula.
pub(super) fn formula_refs<'a>(tokens: &'a [Spanned], text: &'a str) -> FormulaRefs<'a> {
    FormulaRefs {
        tokens,
        text,
        index: 0,
        external: false,
    }
}

impl<'a> Iterator for FormulaRefs<'a> {
    type Item = FormulaRef<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let tokens = self.tokens;
        let text = self.text;
        while self.index < tokens.len() {
            let token = &tokens[self.index];
            if token.token == Token::Eof {
                return None;
            }
            if token.token == Token::ExternalBook {
                self.external = true;
                self.index = self.index.saturating_add(1);
                continue;
            }
            let external = std::mem::take(&mut self.external);
            match &token.token {
                Token::Sheet(name) => {
                    let qualifier = Qualifier::Single {
                        name: name.clone(),
                        raw: &text[token.start..token.end],
                        external: external || is_external_sheet(name),
                    };
                    let body = parse_body(tokens, self.index.saturating_add(1), text);
                    let next_index = body
                        .as_ref()
                        .map_or(self.index.saturating_add(1), |body| body.next_index);
                    let end = body.as_ref().map_or(token.end, |body| body.end);
                    self.index = next_index.max(self.index.saturating_add(1));
                    return Some(FormulaRef::Qualified {
                        start: token.start,
                        end,
                        qualifier,
                        body,
                    });
                }
                Token::SheetSpan(first, second) => {
                    let qualifier = Qualifier::Span {
                        first: first.clone(),
                        second: second.clone(),
                        raw: &text[token.start..token.end],
                        external: external || is_external_sheet(first) || is_external_sheet(second),
                    };
                    let body = parse_body(tokens, self.index.saturating_add(1), text);
                    let next_index = body
                        .as_ref()
                        .map_or(self.index.saturating_add(1), |body| body.next_index);
                    let end = body.as_ref().map_or(token.end, |body| body.end);
                    self.index = next_index.max(self.index.saturating_add(1));
                    return Some(FormulaRef::Qualified {
                        start: token.start,
                        end,
                        qualifier,
                        body,
                    });
                }
                _ if external => {
                    if let Some(end) = reference_end(tokens, self.index, text) {
                        self.index = end;
                    } else {
                        self.index = self.index.saturating_add(1);
                    }
                }
                _ => {
                    if let Some(body) = parse_body(tokens, self.index, text) {
                        let start = body.start;
                        let end = body.end;
                        self.index = body.next_index.max(self.index.saturating_add(1));
                        return Some(FormulaRef::Unqualified { start, end, body });
                    }
                    self.index = self.index.saturating_add(1);
                }
            }
        }
        None
    }
}

/// Rewrite every reference `text` states for `edit`, with `context` naming the sheet the formula
/// belongs to (`None` for an unscoped defined name).
fn rewrite_formula(
    text: &str,
    context: Option<&str>,
    ctx: &Ctx<'_>,
    report: &mut FormulaReport,
) -> String {
    let Some(tokens) = lexer::lex(text) else {
        report.unreadable = true;
        return text.to_owned();
    };
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0usize;
    for item in formula_refs(&tokens, text) {
        match item {
            FormulaRef::Qualified {
                start,
                end,
                qualifier,
                body,
            } => {
                let original = &text[start..end];
                let rewritten =
                    rewrite_qualified(original, start, &qualifier, body.as_ref(), ctx, report);
                if rewritten != original {
                    out.push_str(&text[cursor..start]);
                    out.push_str(&rewritten);
                    cursor = end;
                }
            }
            FormulaRef::Unqualified { start, end, body } => {
                let original = &text[start..end];
                let rewritten = rewrite_unqualified(original, &body, context, ctx, report);
                if rewritten != original {
                    out.push_str(&text[cursor..start]);
                    out.push_str(&rewritten);
                    cursor = end;
                }
            }
        }
    }
    out.push_str(&text[cursor..]);
    out
}

/// One qualified reference, rewritten.
fn rewrite_qualified(
    original: &str,
    start: usize,
    qualifier: &Qualifier<'_>,
    body: Option<&Body>,
    ctx: &Ctx<'_>,
    report: &mut FormulaReport,
) -> String {
    let external = match qualifier {
        Qualifier::Single { external, .. } | Qualifier::Span { external, .. } => *external,
    };
    if external {
        if matches!(ctx.edit, Edit::Shift { .. }) {
            report.external = true;
        }
        return original.to_string();
    }
    match ctx.edit {
        Edit::Shift {
            sheet,
            axis,
            at,
            delta,
        } => match qualifier {
            Qualifier::Span { first, second, .. } => {
                if span_includes(first, second, sheet, ctx.order) {
                    report.three_dimensional = true;
                }
                original.to_string()
            }
            Qualifier::Single { name, .. } => {
                if !eq_ignore_case(name, sheet) {
                    return original.to_string();
                }
                let Some(body) = body else {
                    return original.to_string();
                };
                if !matches!(body.kind, BodyKind::Reference) {
                    return original.to_string();
                }
                let prefix = &original[..body.start.saturating_sub(start)];
                match super::shift::delete_range_ref(&body.reference, axis, *at, *delta, false) {
                    None => {
                        report.error = true;
                        Error::Ref.literal().to_string()
                    }
                    Some(next) if next != body.reference => format!("{prefix}{next}"),
                    Some(_) => original.to_string(),
                }
            }
        },
        Edit::Rename { from, to } => {
            let raw = match qualifier {
                Qualifier::Single { raw, .. } | Qualifier::Span { raw, .. } => *raw,
            };
            let changed = match qualifier {
                Qualifier::Single { name, .. } => eq_ignore_case(name, from).then(|| {
                    format!(
                        "{}{}",
                        rewrite_single_qualifier(raw, to),
                        &original[raw.len()..]
                    )
                }),
                Qualifier::Span { first, second, .. } => {
                    (eq_ignore_case(first, from) || eq_ignore_case(second, from)).then(|| {
                        format!(
                            "{}{}",
                            rewrite_span_qualifier(raw, first, second, from, to),
                            &original[raw.len()..]
                        )
                    })
                }
            };
            changed.unwrap_or_else(|| original.to_string())
        }
        Edit::DeleteSheet { sheet } => match qualifier {
            Qualifier::Single { name, .. } => {
                if eq_ignore_case(name, sheet) {
                    report.error = true;
                    Error::Ref.literal().to_string()
                } else {
                    original.to_string()
                }
            }
            Qualifier::Span {
                first, second, raw, ..
            } => match delete_span_qualifier(raw, first, second, sheet, ctx.order) {
                SpanDelete::Keep => original.to_string(),
                SpanDelete::Rewrite(qualifier) => {
                    format!("{qualifier}{}", &original[raw.len()..])
                }
                SpanDelete::Error => {
                    report.error = true;
                    Error::Ref.literal().to_string()
                }
            },
        },
    }
}

/// One unqualified reference body, rewritten.
fn rewrite_unqualified(
    original: &str,
    body: &Body,
    context: Option<&str>,
    ctx: &Ctx<'_>,
    report: &mut FormulaReport,
) -> String {
    if !matches!(body.kind, BodyKind::Reference) {
        return original.to_string();
    }
    match ctx.edit {
        Edit::Shift {
            sheet,
            axis,
            at,
            delta,
        } => {
            if !context.is_some_and(|context| eq_ignore_case(context, sheet)) {
                return original.to_string();
            }
            match super::shift::delete_range_ref(&body.reference, axis, *at, *delta, false) {
                None => {
                    report.error = true;
                    Error::Ref.literal().to_string()
                }
                Some(next) if next != body.reference => next,
                Some(_) => original.to_string(),
            }
        }
        Edit::Rename { .. } => original.to_string(),
        Edit::DeleteSheet { sheet } => {
            if context.is_some_and(|context| eq_ignore_case(context, sheet)) {
                report.error = true;
                Error::Ref.literal().to_string()
            } else {
                original.to_string()
            }
        }
    }
}

/// The reference body starting at `index`, if one starts there.
fn parse_body(tokens: &[Spanned], index: usize, text: &str) -> Option<Body> {
    let token = tokens.get(index)?;
    match &token.token {
        Token::Ident(word) => {
            if tokens
                .get(index.saturating_add(1))
                .is_some_and(|next| next.token == Token::LParen)
            {
                return None;
            }
            if parse_cell_ref(word).is_some() {
                if let Some(range) = parse_range(tokens, index, text, RangeKind::Cell) {
                    return Some(range);
                }
                return Some(Body {
                    start: token.start,
                    end: token.end,
                    next_index: index.saturating_add(1),
                    kind: BodyKind::Reference,
                    reference: word.clone(),
                });
            }
            if let Some(range) = parse_range(tokens, index, text, RangeKind::Column) {
                return Some(range);
            }
            if let Some(range) = parse_range(tokens, index, text, RangeKind::Row) {
                return Some(range);
            }
            Some(Body {
                start: token.start,
                end: token.end,
                next_index: index.saturating_add(1),
                kind: BodyKind::Name,
                reference: word.clone(),
            })
        }
        Token::Number(_) => parse_range(tokens, index, text, RangeKind::Row),
        Token::Structured(..) => Some(Body {
            start: token.start,
            end: token.end,
            next_index: index.saturating_add(1),
            kind: BodyKind::Structured,
            reference: String::new(),
        }),
        Token::Error(_) => Some(Body {
            start: token.start,
            end: token.end,
            next_index: index.saturating_add(1),
            kind: BodyKind::Other,
            reference: String::new(),
        }),
        _ => None,
    }
}

#[derive(Clone, Copy)]
enum RangeKind {
    Cell,
    Column,
    Row,
}

/// The range `first:second` starting at `index`, when both ends are of `kind`.
fn parse_range(tokens: &[Spanned], index: usize, text: &str, kind: RangeKind) -> Option<Body> {
    let colon = tokens.get(index.saturating_add(1))?;
    if colon.token != Token::Colon {
        return None;
    }
    let first = tokens.get(index)?;
    let second = tokens.get(index.saturating_add(2))?;
    let first_text = &text[first.start..first.end];
    let second_text = &text[second.start..second.end];
    let valid = |value: &str| match kind {
        RangeKind::Cell => parse_cell_ref(value).is_some(),
        RangeKind::Column => parse_column(value).is_some(),
        RangeKind::Row => parse_row(value).is_some(),
    };
    if !valid(first_text) || !valid(second_text) {
        return None;
    }
    Some(Body {
        start: first.start,
        end: second.end,
        next_index: index.saturating_add(3),
        kind: BodyKind::Reference,
        reference: format!("{first_text}:{second_text}"),
    })
}

/// The index just past the reference or other non-name token at `index`, when one starts there.
fn reference_end(tokens: &[Spanned], index: usize, text: &str) -> Option<usize> {
    let body = parse_body(tokens, index, text)?;
    matches!(
        body.kind,
        BodyKind::Reference | BodyKind::Structured | BodyKind::Other
    )
    .then_some(body.next_index)
}

// ── sheet names in qualifiers ────────────────────────────────────────────────────────────────

fn eq_ignore_case(left: &str, right: &str) -> bool {
    left.to_lowercase() == right.to_lowercase()
}

/// Whether a sheet qualifier names an external workbook's sheet: a sheet name cannot hold a
/// bracket, so a bracket in the qualifier is the workbook's own.
fn is_external_sheet(name: &str) -> bool {
    name.contains('[') && name.contains(']')
}

/// Whether a sheet name needs quotes when it is written in a formula.
fn needs_quotes(name: &str) -> bool {
    let mut characters = name.chars();
    let Some(first) = characters.next() else {
        return true;
    };
    if !(first.is_alphabetic() || matches!(first, '_' | '\\')) {
        return true;
    }
    if !name
        .chars()
        .all(|character| character.is_alphanumeric() || matches!(character, '_' | '.' | '\\'))
    {
        return true;
    }
    parse_cell_ref(name).is_some()
}

/// A sheet name as a formula spells it, quoted when the old spelling was quoted or the new name
/// needs quotes.
fn spell_sheet_name(name: &str, quoted: bool) -> String {
    if quoted || needs_quotes(name) {
        format!("'{}'", name.replace('\'', "''"))
    } else {
        name.to_string()
    }
}

/// A sheet name as a formula or defined name spells it.
pub(super) fn sheet_qualifier(name: &str) -> String {
    spell_sheet_name(name, false)
}

/// A sheet qualifier's own name, with its surrounding quotes and doubled apostrophes undone.
pub(super) fn unquote_sheet(spelling: &str) -> String {
    let spelling = spelling.trim();
    whole_quoted(spelling).map_or_else(|| spelling.to_string(), |inner| inner.replace("''", "'"))
}

fn is_quoted(spelling: &str) -> bool {
    spelling.len() >= 2 && spelling.starts_with('\'') && spelling.ends_with('\'')
}

fn rewrite_single_qualifier(raw: &str, to: &str) -> String {
    let Some(bang) = raw.rfind('!') else {
        return raw.to_string();
    };
    let head = &raw[..bang];
    let spelling = head.trim_end();
    let trail = &head[spelling.len()..];
    format!(
        "{}{trail}!{}",
        spell_sheet_name(to, is_quoted(spelling)),
        &raw[bang + 1..]
    )
}

fn rewrite_span_qualifier(raw: &str, first: &str, second: &str, from: &str, to: &str) -> String {
    let Some((spelling, spacing, suffix)) = qualifier_parts(raw) else {
        return raw.to_string();
    };
    let new_first = if eq_ignore_case(first, from) {
        to.to_string()
    } else {
        first.to_string()
    };
    let new_second = if eq_ignore_case(second, from) {
        to.to_string()
    } else {
        second.to_string()
    };
    let quoted = span_is_quoted(spelling);
    format!(
        "{}{spacing}{suffix}",
        spell_span(spelling, &new_first, &new_second, quoted)
    )
}

/// What deleting a sheet does to a 3-D qualifier.
enum SpanDelete {
    Keep,
    Rewrite(String),
    Error,
}

/// A 3-D qualifier with the deleted sheet removed: a middle sheet leaves the span, an endpoint
/// shrinks it, and a span with nothing left becomes `#REF!`.
fn delete_span_qualifier(
    raw: &str,
    first: &str,
    second: &str,
    sheet: &str,
    order: &[String],
) -> SpanDelete {
    let Some((spelling, spacing, suffix)) = qualifier_parts(raw) else {
        return SpanDelete::Keep;
    };
    let quoted = span_is_quoted(spelling);
    let first_doomed = eq_ignore_case(first, sheet);
    let second_doomed = eq_ignore_case(second, sheet);
    if first_doomed && second_doomed {
        return SpanDelete::Error;
    }
    let find = |name: &str| order.iter().position(|entry| eq_ignore_case(entry, name));
    let (Some(first_at), Some(second_at), Some(target_at)) =
        (find(first), find(second), find(sheet))
    else {
        return if first_doomed {
            let spelled = spell_sheet_name(second, quoted);
            SpanDelete::Rewrite(format!("{spelled}{spacing}{suffix}"))
        } else if second_doomed {
            let spelled = spell_sheet_name(first, quoted);
            SpanDelete::Rewrite(format!("{spelled}{spacing}{suffix}"))
        } else {
            SpanDelete::Keep
        };
    };
    let low = first_at.min(second_at);
    let high = first_at.max(second_at);
    if target_at < low || target_at > high {
        return SpanDelete::Keep;
    }
    if target_at != first_at && target_at != second_at {
        return SpanDelete::Keep;
    }
    let remaining = high.saturating_sub(low);
    if remaining == 1 {
        let kept = if first_doomed { second } else { first };
        let spelled = spell_sheet_name(kept, quoted);
        return SpanDelete::Rewrite(format!("{spelled}{spacing}{suffix}"));
    }
    let new_first = if first_doomed {
        if first_at == low {
            order[low + 1].clone()
        } else {
            order[high - 1].clone()
        }
    } else {
        first.to_string()
    };
    let new_second = if second_doomed {
        if second_at == low {
            order[low + 1].clone()
        } else {
            order[high - 1].clone()
        }
    } else {
        second.to_string()
    };
    let spelled = spell_span(spelling, &new_first, &new_second, quoted);
    SpanDelete::Rewrite(format!("{spelled}{spacing}{suffix}"))
}

/// A qualifier's spelling, trailing whitespace and `!` with whatever follows it in the token.
fn qualifier_parts(raw: &str) -> Option<(&str, &str, &str)> {
    let bang = raw.rfind('!')?;
    let head = &raw[..bang];
    let spelling = head.trim_end();
    let trail = &head[spelling.len()..];
    Some((spelling, trail, &raw[bang..]))
}

fn span_is_quoted(spelling: &str) -> bool {
    if whole_quoted(spelling).is_some() {
        return true;
    }
    span_colon(spelling).is_some_and(|colon| {
        let left = spelling[..colon].trim();
        let right = spelling[colon + 1..].trim();
        is_quoted(left) || is_quoted(right)
    })
}

/// A 3-D qualifier spelled for two sheet names, keeping the original whitespace around the colon
/// when neither name needs quotes.
fn spell_span(raw: &str, first: &str, second: &str, quoted: bool) -> String {
    if quoted || needs_quotes(first) || needs_quotes(second) {
        return format!(
            "'{}:{}'",
            first.replace('\'', "''"),
            second.replace('\'', "''")
        );
    }
    if let Some(colon) = span_colon(raw) {
        let left = &raw[..colon];
        let right = &raw[colon + 1..];
        let left_spelling = left.trim_end();
        let left_trail = &left[left_spelling.len()..];
        let right_lead_len = right.len().saturating_sub(right.trim_start().len());
        let right_lead = &right[..right_lead_len];
        let right_rest = &right[right_lead_len..];
        let right_spelling = right_rest.trim_end();
        let right_trail = &right_rest[right_spelling.len()..];
        return format!("{first}{left_trail}:{right_lead}{second}{right_trail}");
    }
    format!("{first}:{second}")
}

/// The inner text of a whole-quoted spelling, when one quote pair wraps the whole spelling.
fn whole_quoted(spelling: &str) -> Option<&str> {
    if !spelling.starts_with('\'') || !spelling.ends_with('\'') {
        return None;
    }
    let mut chars = spelling.char_indices().peekable();
    chars.next()?;
    while let Some((index, character)) = chars.next() {
        if character != '\'' {
            continue;
        }
        if chars.peek().is_some_and(|(_, next)| *next == '\'') {
            chars.next();
            continue;
        }
        return (index + 1 == spelling.len()).then_some(&spelling[1..spelling.len() - 1]);
    }
    None
}

/// The `:` separating the two ends of a 3-D qualifier, ignoring one inside quotes.
fn span_colon(head: &str) -> Option<usize> {
    let mut quoted = false;
    let mut characters = head.char_indices().peekable();
    while let Some((index, character)) = characters.next() {
        if character == '\'' {
            if quoted && characters.peek().is_some_and(|(_, next)| *next == '\'') {
                characters.next();
            } else {
                quoted = !quoted;
            }
        } else if character == ':' && !quoted {
            return Some(index);
        }
    }
    None
}

/// Whether a 3-D span includes `target`: an endpoint, or a sheet strictly between them in
/// `order`.
fn span_includes(first: &str, second: &str, target: &str, order: &[String]) -> bool {
    if eq_ignore_case(first, target) || eq_ignore_case(second, target) {
        return true;
    }
    let find = |name: &str| order.iter().position(|sheet| eq_ignore_case(sheet, name));
    let (Some(first), Some(second), Some(target)) = (find(first), find(second), find(target))
    else {
        return false;
    };
    let low = first.min(second);
    let high = first.max(second);
    target >= low && target <= high
}

// ── the shift cut refusal ───────────────────────────────────────────────────────────────────

/// Refuse a shift that would cut a shared or array formula's own range, before anything is
/// written.
///
/// # Errors
///
/// The shift inserts or deletes strictly inside such a formula's range.
pub(super) fn check_shift_cut(
    sheet: &str,
    kind: &str,
    at: u64,
    delta: i64,
    part: &str,
) -> Result<(), Failure> {
    let root_prefix = xml::root_prefix(sheet);
    let root_layers: Vec<Vec<(String, String)>> = xml::root_element(sheet)
        .map(|root| vec![xml::namespace_layer(root.edges.open)])
        .unwrap_or_default();
    let mut cut = None;
    for row in super::sheet_rows(sheet, part)? {
        for cell in super::row_cells(&row, part)? {
            let address = format!("{}{}", super::column_letters(cell.column), row.number);
            for (start, end) in xml::scoped_element_spans_in(
                &cell.xml,
                "f",
                "spreadsheetml",
                &root_prefix,
                &root_layers,
            ) {
                let element = &cell.xml[start..end];
                let Some(edges) = xml::element_edges_local(element, "f") else {
                    continue;
                };
                let open = edges.open;
                let Some(formula_type) = xml::attribute_value(open, "t") else {
                    continue;
                };
                if !matches!(formula_type, "shared" | "array") {
                    continue;
                }
                let range = match xml::attribute_value(open, "ref") {
                    Some(raw) => xml::decoded_x_string(raw).into_owned(),
                    None if formula_type == "array" => address.clone(),
                    None => continue,
                };
                let Some(area) = parse_area(&range) else {
                    continue;
                };
                let span = if kind == ROW {
                    match (area.first.row, area.last.row) {
                        (Some(first), Some(last)) => {
                            (u64::from(first.min(last)), u64::from(first.max(last)))
                        }
                        _ => continue,
                    }
                } else {
                    match (area.first.column, area.last.column) {
                        (Some(first), Some(last)) => {
                            (u64::from(first.min(last)), u64::from(first.max(last)))
                        }
                        _ => continue,
                    }
                };
                let (low, high) = span;
                let inside = if delta > 0 {
                    low < at && at <= high
                } else {
                    low < high && low <= at && at <= high
                };
                if inside {
                    cut = Some(range);
                    break;
                }
            }
            if cut.is_some() {
                break;
            }
        }
        if cut.is_some() {
            break;
        }
    }
    if let Some(range) = cut {
        return Err(Failure::usage(vocabulary().marks.format(
            "edit_shift_cut",
            &[("kind", kind), ("at", &at.to_string()), ("range", &range)],
        )));
    }
    Ok(())
}

// ── carrier rewriting ───────────────────────────────────────────────────────────────────────

/// The kind of part a reference edit walks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum CarrierKind {
    Sheet,
    SheetRels,
    Chart,
    Table,
    PivotCache,
    PivotTable,
    Drawing,
    Comments,
    ThreadedComments,
    VmlDrawing,
}

/// One carrier part and the sheet that owns it.
#[derive(Clone, Debug)]
pub(super) struct Carrier {
    pub(super) part: String,
    pub(super) sheet: Option<usize>,
    pub(super) kind: CarrierKind,
}

/// Every carrier part a workbook holds, with its owning sheet's index.
///
/// # Errors
///
/// A walk over a relationship list takes the call past its work budget.
pub(super) fn carriers(
    editor: &mut Editor,
    sheets: &[super::WorkbookSheet],
) -> Result<Vec<Carrier>, Failure> {
    let mut out = Vec::new();
    let mut chart_owner = HashMap::new();
    let mut table_owner = HashMap::new();
    let mut pivot_owner = HashMap::new();
    let mut drawings = Vec::new();
    let mut comments = Vec::new();
    let mut threaded_comments = Vec::new();
    let mut vml_drawings = Vec::new();
    for (index, sheet) in sheets.iter().enumerate() {
        out.push(Carrier {
            part: sheet.part.clone(),
            sheet: Some(index),
            kind: CarrierKind::Sheet,
        });
        out.push(Carrier {
            part: rels_part_for(&sheet.part),
            sheet: Some(index),
            kind: CarrierKind::SheetRels,
        });
        let base = part_directory(&sheet.part);
        let relations = read_relationships(editor, &sheet.part)?;
        for table in related_targets(&relations, base, "table") {
            table_owner.insert(table, index);
        }
        for pivot in related_targets(&relations, base, "pivotTable") {
            pivot_owner.insert(pivot, index);
        }
        for kind in ["chart", "chartEx"] {
            for chart in related_targets(&relations, base, kind) {
                chart_owner.insert(chart, index);
            }
        }
        for drawing in related_targets(&relations, base, "drawing") {
            let drawing_base = part_directory(&drawing);
            let drawing_relations = read_relationships(editor, &drawing)?;
            for kind in ["chart", "chartEx"] {
                for chart in related_targets(&drawing_relations, drawing_base, kind) {
                    chart_owner.insert(chart, index);
                }
            }
            drawings.push(Carrier {
                part: drawing,
                sheet: Some(index),
                kind: CarrierKind::Drawing,
            });
        }
        for vml in related_targets(&relations, base, "vmlDrawing") {
            vml_drawings.push(Carrier {
                part: vml,
                sheet: Some(index),
                kind: CarrierKind::VmlDrawing,
            });
        }
        for comment in related_targets(&relations, base, "comments") {
            comments.push(Carrier {
                part: comment,
                sheet: Some(index),
                kind: CarrierKind::Comments,
            });
        }
        for threaded in related_targets(&relations, base, "threadedComment") {
            threaded_comments.push(Carrier {
                part: threaded,
                sheet: Some(index),
                kind: CarrierKind::ThreadedComments,
            });
        }
    }
    for part in editor.part_names() {
        let carrier = if CHART_PART.is_match(&part) {
            Some((CarrierKind::Chart, chart_owner.get(&part).copied()))
        } else if TABLE_PART.is_match(&part) {
            Some((CarrierKind::Table, table_owner.get(&part).copied()))
        } else if PIVOT_CACHE_DEFINITION_PART.is_match(&part) {
            Some((CarrierKind::PivotCache, None))
        } else if PIVOT_TABLE_PART.is_match(&part) {
            Some((CarrierKind::PivotTable, pivot_owner.get(&part).copied()))
        } else {
            None
        };
        if let Some((kind, sheet)) = carrier {
            out.push(Carrier { part, sheet, kind });
        }
    }
    out.extend(drawings);
    out.extend(comments);
    out.extend(threaded_comments);
    out.extend(vml_drawings);
    Ok(out)
}

fn read_relationships(editor: &mut Editor, part: &str) -> Result<Vec<Relationship>, Failure> {
    let Some(rels) = editor.read(&rels_part_for(part))? else {
        return Ok(Vec::new());
    };
    Ok(relationships(&rels))
}

fn related_targets(relations: &[Relationship], base: &str, kind: &str) -> Vec<String> {
    relations
        .iter()
        .filter(|relation| !relation.external && relation.kind.ends_with(&format!("/{kind}")))
        .map(|relation| resolve_part(base, &relation.target))
        .collect()
}

/// Rewrite every reference carrier in the package for `edit`, returning what the operation did.
///
/// # Errors
///
/// A walk over a part takes the call past its work budget.
pub(super) fn rewrite_workbook(
    editor: &mut Editor,
    edit: &Edit<'_>,
    order: Option<&[String]>,
) -> Result<Outcome, Failure> {
    let mut outcome = Outcome::default();
    let SheetList { workbook, sheets } = workbook_sheet_list(editor)?;
    let names: Vec<String> = sheets.iter().map(|entry| entry.name.clone()).collect();
    let order = order.unwrap_or(&names);
    let ctx = Ctx { order, edit };
    let target = edit.target_sheet().and_then(|name| {
        sheets
            .iter()
            .position(|sheet| eq_ignore_case(&sheet.name, name))
    });
    if let Edit::Shift { .. } = edit
        && let Some(index) = target
        && let Some(sheet) = sheets.get(index)
    {
        super::comments::check_shift_parts(editor, sheet, &sheets)?;
    }
    if let Some(workbook) = &workbook {
        super::names::ensure_defined_names_closed(workbook)?;
    }
    if let Edit::Shift { axis, .. } = edit
        && (*axis == COLUMN || *axis == ROW)
    {
        super::pivot::maintain_shifted_caches(editor, edit)?;
    }
    {
        let mut rewriter = EditRewriter {
            ctx: &ctx,
            outcome: &mut outcome,
        };
        rewrite_carriers(editor, &sheets, target, true, &mut rewriter)?;
    }
    if let Some(workbook) = &workbook {
        rewrite_defined_names(editor, workbook, &names, &ctx, &mut outcome);
    }
    Ok(outcome)
}

/// Drop duplicate carriers for one part, preferring the edited sheet's owner when a part is shared.
fn unique_carriers(carriers: Vec<Carrier>, target: Option<usize>) -> Vec<Carrier> {
    let mut seen: HashMap<(String, CarrierKind), usize> = HashMap::new();
    let mut out: Vec<Carrier> = Vec::with_capacity(carriers.len());
    for carrier in carriers {
        let key = (carrier.part.clone(), carrier.kind);
        if let Some(&index) = seen.get(&key) {
            if target.is_some_and(|target| {
                out[index].sheet != Some(target) && carrier.sheet == Some(target)
            }) {
                out[index] = carrier;
            }
        } else {
            seen.insert(key, out.len());
            out.push(carrier);
        }
    }
    out
}

/// What scanning one formula body found, in the form both rewrites share.
#[expect(
    clippy::struct_excessive_bools,
    reason = "one flag per report the edit and name scans carry"
)]
pub(super) struct ScanOutcome {
    pub(super) text: String,
    pub(super) hit: bool,
    pub(super) external: bool,
    pub(super) three_dimensional: bool,
    pub(super) unreadable: bool,
}

impl ScanOutcome {
    pub(super) fn new(text: String, hit: bool, unreadable: bool) -> Self {
        Self {
            text,
            hit,
            external: false,
            three_dimensional: false,
            unreadable,
        }
    }

    pub(super) fn unchanged(text: &str) -> Self {
        Self::new(text.to_string(), false, false)
    }
}

/// The carrier kinds one formula-text pass found.
#[derive(Default)]
pub(super) struct FormulaTextReport {
    pub(super) kinds: ReferenceKinds,
    pub(super) external: bool,
    pub(super) three_dimensional: bool,
}

impl FormulaTextReport {
    fn absorb(&mut self, scan: &ScanOutcome) {
        self.external |= scan.external;
        self.three_dimensional |= scan.three_dimensional;
        self.kinds.unreadable |= scan.unreadable;
    }
}

/// One pass over a package's reference carriers.
pub(super) trait CarrierRewriter {
    fn accepts(&self, kind: CarrierKind) -> bool;
    fn handles_cell_formulas(&self) -> bool {
        false
    }
    fn formula(&mut self, text: &str, context: Option<&str>, sheet: Option<usize>) -> ScanOutcome;
    fn pivot_name(&mut self, name: &str, _source_sheet: Option<&str>) -> ScanOutcome {
        ScanOutcome::unchanged(name)
    }
    fn orphan_context(&self, _kind: CarrierKind) -> Option<&str> {
        None
    }
    fn record(&mut self, report: &FormulaTextReport);
    fn extra(
        &mut self,
        _carrier: &Carrier,
        _context: Option<&str>,
        text: &str,
    ) -> Result<String, Failure> {
        Ok(text.to_string())
    }
}

/// Walk every unique carrier in `sheets`, letting `rewriter` rewrite it, and write back what changed
/// when `write` is set.
pub(super) fn rewrite_carriers(
    editor: &mut Editor,
    sheets: &[super::WorkbookSheet],
    target: Option<usize>,
    write: bool,
    rewriter: &mut impl CarrierRewriter,
) -> Result<bool, Failure> {
    let mut changed = false;
    for carrier in unique_carriers(carriers(editor, sheets)?, target) {
        if !rewriter.accepts(carrier.kind) {
            continue;
        }
        let Some(text) = editor.read_skippable(&carrier.part)? else {
            continue;
        };
        if xml::nests_too_deep(&text) {
            return Err(part_too_deep(&carrier.part));
        }
        if carrier.kind == CarrierKind::Sheet {
            xml::ensure_local_closed(&text, "hyperlink", "the sheet part")?;
        }
        let context = carrier
            .sheet
            .and_then(|index| sheets.get(index))
            .map(|sheet| sheet.name.clone())
            .or_else(|| rewriter.orphan_context(carrier.kind).map(str::to_string));
        let context = context.as_deref();
        let (mut rewritten, report) = rewrite_carrier_formulas(&text, &carrier, context, rewriter);
        rewriter.record(&report);
        rewritten = rewriter.extra(&carrier, context, &rewritten)?;
        if write
            && carrier.kind == CarrierKind::Sheet
            && rewritten != text
            && !super::sheet_is_protected(&rewritten)
        {
            rewritten = super::rules::normalize_sheet_charged(editor, &rewritten, &carrier.part)?;
        }
        if write && rewritten != text {
            editor.rewrite(&carrier.part, &text, &rewritten);
            editor.mark_content();
            changed = true;
        }
    }
    Ok(changed)
}

/// Rewrite the formula text carriers one carrier holds, through `rewriter`.
fn rewrite_carrier_formulas(
    text: &str,
    carrier: &Carrier,
    context: Option<&str>,
    rewriter: &mut impl CarrierRewriter,
) -> (String, FormulaTextReport) {
    let mut report = FormulaTextReport::default();
    let mut out = text.to_string();
    match carrier.kind {
        CarrierKind::Sheet => {
            out = rewrite_sheet_formulas(&out, carrier, context, rewriter, &mut report);
        }
        CarrierKind::SheetRels => {
            let (next, hit) = rewrite_hyperlink_targets(&out, |fragment| {
                let outcome = scan_body(rewriter, &mut report, fragment, context, carrier.sheet);
                (outcome.text, outcome.hit)
            });
            out = next;
            report.kinds.links |= hit;
        }
        CarrierKind::Chart => {
            let mut count = 0usize;
            for namespace in ["c", "cx"] {
                let (next, hit) = rewrite_formula_groups(
                    &out,
                    CHART_FORMULA_ELEMENTS,
                    carrier,
                    context,
                    rewriter,
                    &mut report,
                    Some(namespace),
                );
                out = next;
                count = count.saturating_add(hit);
            }
            report.kinds.chart_series |= count > 0;
        }
        CarrierKind::Table => {
            let (next, count) = rewrite_formula_groups(
                &out,
                TABLE_FORMULA_ELEMENTS,
                carrier,
                context,
                rewriter,
                &mut report,
                None,
            );
            out = next;
            report.kinds.table_formulas |= count > 0;
        }
        CarrierKind::PivotCache => {
            let root_prefix = xml::root_prefix(&out);
            out = xml::scoped_replace_elements(
                &out,
                "spreadsheetml",
                &root_prefix,
                |local, _| local == "worksheetSource",
                |element, _| {
                    let open = xml::open_of_local(element, "worksheetSource");
                    let Some(name) = xml::x_string_attribute(open, "name") else {
                        return Some(element.to_string());
                    };
                    let source_sheet = xml::x_string_attribute(open, "sheet");
                    let outcome = rewriter.pivot_name(&name, source_sheet.as_deref());
                    report.absorb(&outcome);
                    report.kinds.pivot_cache |= outcome.hit;
                    if outcome.text == name {
                        return Some(element.to_string());
                    }
                    Some(xml::set_xml_attribute(
                        element,
                        "name",
                        Some(&escaped_x_string_attribute(&outcome.text)),
                    ))
                },
            );
        }
        CarrierKind::PivotTable
        | CarrierKind::Drawing
        | CarrierKind::Comments
        | CarrierKind::ThreadedComments
        | CarrierKind::VmlDrawing => {}
    }
    (out, report)
}

/// A sheet's cell formulas, rule formulas, sparklines and link locations rewritten through
/// `rewriter`.
fn rewrite_sheet_formulas(
    sheet: &str,
    carrier: &Carrier,
    context: Option<&str>,
    rewriter: &mut impl CarrierRewriter,
    report: &mut FormulaTextReport,
) -> String {
    let mut out = sheet.to_string();
    if !rewriter.handles_cell_formulas() {
        let (next, count) = rewrite_formula_groups(
            &out,
            &["f"],
            carrier,
            context,
            rewriter,
            report,
            Some("spreadsheetml"),
        );
        out = next;
        report.kinds.formulas = report.kinds.formulas.saturating_add(count);
    }
    let (next, count) = rewrite_formula_groups(
        &out,
        RULE_FORMULA_ELEMENTS,
        carrier,
        context,
        rewriter,
        report,
        Some("spreadsheetml"),
    );
    out = next;
    report.kinds.rule_formulas |= count > 0;
    let (next, rule_count, sparkline_count) = rewrite_xm_f(&out, |body| {
        let outcome = scan_body(rewriter, report, body, context, carrier.sheet);
        (outcome.text, outcome.hit)
    });
    out = next;
    report.kinds.rule_formulas |= rule_count > 0;
    report.kinds.sparklines |= sparkline_count > 0;
    let (next, found) = rewrite_hyperlink_location_bodies(&out, |body| {
        let outcome = scan_body(rewriter, report, body, context, carrier.sheet);
        (outcome.text, outcome.hit)
    });
    out = next;
    report.kinds.links |= found;
    out
}

/// Every formula element named in `names` rewritten through `rewriter`, counting the changed ones.
fn rewrite_formula_groups(
    out: &str,
    names: &[&str],
    carrier: &Carrier,
    context: Option<&str>,
    rewriter: &mut impl CarrierRewriter,
    report: &mut FormulaTextReport,
    namespace: Option<&str>,
) -> (String, usize) {
    let mut out = out.to_string();
    let mut count = 0usize;
    for name in names {
        out = rewrite_element_bodies(&out, name, namespace, |body| {
            let outcome = scan_body(rewriter, report, body, context, carrier.sheet);
            count = count.saturating_add(usize::from(outcome.hit));
            outcome.text
        });
    }
    (out, count)
}

fn scan_body(
    rewriter: &mut impl CarrierRewriter,
    report: &mut FormulaTextReport,
    text: &str,
    context: Option<&str>,
    sheet: Option<usize>,
) -> ScanOutcome {
    let outcome = rewriter.formula(text, context, sheet);
    report.absorb(&outcome);
    outcome
}

/// The edit pass over carriers: formula text through [`rewrite_formula`], geometry through its own
/// arms.
struct EditRewriter<'a> {
    ctx: &'a Ctx<'a>,
    outcome: &'a mut Outcome,
}

impl CarrierRewriter for EditRewriter<'_> {
    fn accepts(&self, _kind: CarrierKind) -> bool {
        true
    }

    fn handles_cell_formulas(&self) -> bool {
        true
    }

    fn formula(&mut self, text: &str, context: Option<&str>, _sheet: Option<usize>) -> ScanOutcome {
        let mut report = FormulaReport::default();
        let moved = rewrite_formula(text, context, self.ctx, &mut report);
        ScanOutcome {
            text: moved,
            hit: report.error,
            external: report.external,
            three_dimensional: report.three_dimensional,
            unreadable: report.unreadable,
        }
    }

    fn orphan_context(&self, kind: CarrierKind) -> Option<&str> {
        match self.ctx.edit {
            Edit::DeleteSheet { sheet }
                if matches!(
                    kind,
                    CarrierKind::Chart | CarrierKind::Table | CarrierKind::PivotTable
                ) =>
            {
                Some(sheet)
            }
            _ => None,
        }
    }

    fn record(&mut self, report: &FormulaTextReport) {
        self.outcome.kinds.merge(&report.kinds);
        self.outcome.record_left(
            report.external,
            report.three_dimensional,
            report.kinds.unreadable,
        );
    }

    fn extra(
        &mut self,
        carrier: &Carrier,
        context: Option<&str>,
        text: &str,
    ) -> Result<String, Failure> {
        let mut rewritten = text.to_string();
        match carrier.kind {
            CarrierKind::Sheet => {
                if let Some(context) = context {
                    rewritten = rewrite_cell_formulas(&rewritten, context, self.ctx, self.outcome);
                    rewritten = rewrite_sparkline_sqrefs(
                        &rewritten,
                        context,
                        self.ctx,
                        self.outcome,
                        &carrier.part,
                    )?;
                }
            }
            CarrierKind::Table => {
                if let Some(context) = context {
                    rewritten = rewrite_table_ranges(
                        &rewritten,
                        context,
                        self.ctx,
                        self.outcome,
                        &carrier.part,
                    )?;
                }
            }
            CarrierKind::PivotCache => {
                rewritten = rewrite_pivot_cache_text(&rewritten, self.ctx, self.outcome);
            }
            CarrierKind::PivotTable => {
                if let Some(context) = context {
                    rewritten =
                        rewrite_pivot_table_text(&rewritten, context, self.ctx, self.outcome);
                }
            }
            CarrierKind::Drawing => {
                if let Some(context) = context
                    && let Edit::Shift {
                        sheet,
                        axis,
                        at,
                        delta,
                    } = self.ctx.edit
                    && eq_ignore_case(context, sheet)
                {
                    rewritten = shift_anchors(&rewritten, axis, *at, *delta, self.outcome);
                }
            }
            CarrierKind::Comments | CarrierKind::ThreadedComments | CarrierKind::VmlDrawing => {
                if let Some(context) = context
                    && let Edit::Shift {
                        sheet,
                        axis,
                        at,
                        delta,
                    } = self.ctx.edit
                    && eq_ignore_case(context, sheet)
                {
                    rewritten = match carrier.kind {
                        CarrierKind::Comments => {
                            shift_comment_refs(&rewritten, "comment", axis, *at, *delta)
                        }
                        CarrierKind::ThreadedComments => {
                            shift_comment_refs(&rewritten, "threadedComment", axis, *at, *delta)
                        }
                        CarrierKind::VmlDrawing => shift_vml_anchors(&rewritten, axis, *at, *delta),
                        _ => rewritten,
                    };
                }
            }
            CarrierKind::SheetRels | CarrierKind::Chart => {}
        }
        Ok(rewritten)
    }
}

fn shift_comment_refs(part: &str, element_name: &str, axis: &str, at: u64, delta: i64) -> String {
    let pattern = xml::local_element_pattern(element_name);
    pattern
        .replace_all(part, |captures: &regex::Captures<'_>| {
            let element = captures.get(0).map_or("", |found| found.as_str());
            let open =
                xml::element_edges_local(element, element_name).map_or(element, |edges| edges.open);
            let Some(raw) = xml::attribute_value(open, "ref") else {
                return element.to_string();
            };
            let reference = xml::decoded_x_string(raw);
            match super::shift::delete_range_ref(&reference, axis, at, delta, false) {
                None => String::new(),
                Some(moved) if moved == reference.as_ref() => element.to_string(),
                Some(moved) => xml::set_xml_attribute(
                    element,
                    "ref",
                    Some(&escaped_x_string_attribute(&moved)),
                ),
            }
        })
        .into_owned()
}

fn shift_vml_anchors(part: &str, axis: &str, at: u64, delta: i64) -> String {
    let pattern = xml::local_element_pattern("shape");
    pattern
        .replace_all(part, |captures: &regex::Captures<'_>| {
            let shape = captures.get(0).map_or("", |found| found.as_str());
            let row0 = vml_value(shape, "Row");
            let column0 = vml_value(shape, "Column");
            if delta < 0 {
                let deleted = match axis {
                    "row" => row0.is_some_and(|row| row.saturating_add(1) == at),
                    "column" => column0.is_some_and(|column| column.saturating_add(1) == at),
                    _ => false,
                };
                if deleted {
                    return String::new();
                }
            }
            let mut out = shape.to_string();
            match axis {
                "row" => {
                    if let Some(row) = row0 {
                        let max = sheet_row_max();
                        let moved =
                            super::shift::shift_number(row.saturating_add(1), at, delta, max)
                                .saturating_sub(1);
                        out = replace_vml_value(&out, "Row", moved);
                    }
                }
                "column" => {
                    if let Some(column) = column0 {
                        let max = u64::try_from(sheet_column_max()).unwrap_or(u64::MAX);
                        let moved =
                            super::shift::shift_number(column.saturating_add(1), at, delta, max)
                                .saturating_sub(1);
                        out = replace_vml_value(&out, "Column", moved);
                    }
                }
                _ => {}
            }
            if let Some(anchor) = vml_anchor(&out) {
                let parts: Vec<&str> = anchor.split(',').map(str::trim).collect();
                if parts.len() == 8 {
                    let mut values: Vec<u64> = parts
                        .iter()
                        .map(|part| part.parse::<u64>().unwrap_or(0))
                        .collect();
                    let max = match axis {
                        "row" => sheet_row_max(),
                        "column" => u64::try_from(sheet_column_max()).unwrap_or(u64::MAX),
                        _ => 0,
                    };
                    let indices: &[usize] = match axis {
                        "row" => &[2, 6],
                        "column" => &[0, 4],
                        _ => &[],
                    };
                    for &index in indices {
                        values[index] = super::shift::shift_number(
                            values[index].saturating_add(1),
                            at,
                            delta,
                            max,
                        )
                        .saturating_sub(1);
                    }
                    let joined = values
                        .iter()
                        .map(u64::to_string)
                        .collect::<Vec<_>>()
                        .join(", ");
                    out = replace_vml_element(&out, "Anchor", &joined);
                }
            }
            out
        })
        .into_owned()
}

fn vml_value(shape: &str, name: &str) -> Option<u64> {
    let found = xml::local_element_pattern(name).find(shape)?;
    let edges = xml::element_edges_local(found.as_str(), name)?;
    if edges.self_closing {
        return None;
    }
    let close = edges.close.unwrap_or(found.as_str().len());
    xml::xml_unescape(found.as_str()[edges.body_start..close].trim())
        .trim()
        .parse()
        .ok()
}

fn replace_vml_value(shape: &str, name: &str, value: u64) -> String {
    replace_vml_element(shape, name, &value.to_string())
}

fn replace_vml_element(shape: &str, name: &str, body: &str) -> String {
    let Some(found) = xml::local_element_pattern(name).find(shape) else {
        return shape.to_string();
    };
    let prefix = xml::tag_prefix(found.as_str());
    let element = format!("<{prefix}{name}>{body}</{prefix}{name}>");
    format!(
        "{}{}{}",
        &shape[..found.start()],
        element,
        &shape[found.end()..]
    )
}

fn vml_anchor(shape: &str) -> Option<String> {
    let found = xml::local_element_pattern("Anchor").find(shape)?;
    let edges = xml::element_edges_local(found.as_str(), "Anchor")?;
    if edges.self_closing {
        return None;
    }
    let close = edges.close.unwrap_or(found.as_str().len());
    Some(
        xml::xml_unescape(found.as_str()[edges.body_start..close].trim())
            .trim()
            .to_string(),
    )
}

fn rewrite_cell_formulas(
    part: &str,
    context: &str,
    ctx: &Ctx<'_>,
    outcome: &mut Outcome,
) -> String {
    let is_other = ctx
        .edit
        .target_sheet()
        .is_some_and(|target| !eq_ignore_case(context, target));
    let shifted_sheet = matches!(
        ctx.edit,
        Edit::Shift { sheet, .. } if eq_ignore_case(context, sheet)
    );
    let mut formula_errors = 0usize;
    let mut other_sheets = false;
    let mut reports = FormulaReport::default();
    let root_prefix = xml::root_prefix(part);
    let rewritten = xml::scoped_replace_elements(
        part,
        "spreadsheetml",
        &root_prefix,
        |local, _| local == "f",
        |element, _| {
            let Some(edges) = xml::element_edges_local(element, "f") else {
                return Some(element.to_string());
            };
            let mut open = edges.open.to_string();
            let formula_type = xml::attribute_value(&open, "t");
            let shared_or_array = matches!(formula_type, Some("shared" | "array"));
            let mut moved_ref: Option<String> = None;
            if let Edit::Shift {
                axis, at, delta, ..
            } = ctx.edit
                && shifted_sheet
                && shared_or_array
                && let Some(raw_ref) = xml::attribute_value(&open, "ref")
            {
                let reference = xml::decoded_x_string(raw_ref).into_owned();
                let moved = super::shift::shift_ref(&reference, axis, *at, *delta);
                if moved != reference {
                    moved_ref = Some(moved);
                }
            }
            let keep_text = shared_or_array && moved_ref.is_some();
            let body_new = if edges.self_closing || keep_text {
                None
            } else {
                let close = edges.close.unwrap_or(element.len());
                let body = &element[edges.body_start..close];
                let decoded = xml::element_text(body);
                let mut report = FormulaReport::default();
                let moved = rewrite_formula(&decoded, Some(context), ctx, &mut report);
                reports.merge(&report);
                if report.error {
                    if is_other {
                        other_sheets = true;
                    } else {
                        formula_errors = formula_errors.saturating_add(1);
                    }
                }
                (moved != decoded).then(|| escaped_x_string(&moved))
            };
            if let Some(moved) = moved_ref {
                open = xml::set_xml_attribute(&open, "ref", Some(&moved));
            }
            if open == edges.open && body_new.is_none() {
                return Some(element.to_string());
            }
            if edges.self_closing {
                return Some(open);
            }
            let close = edges.close.unwrap_or(element.len());
            let body = body_new.as_deref().unwrap_or_else(|| {
                &element[edges.body_start..edges.close.unwrap_or(element.len())]
            });
            Some(format!("{open}{body}{}", &element[close..]))
        },
    );
    if formula_errors > 0 {
        outcome.kinds.formulas = outcome.kinds.formulas.saturating_add(formula_errors);
    }
    outcome.kinds.other_sheets |= other_sheets;
    outcome.merge_report(&reports);
    rewritten
}

/// The sheet with every sparkline source sqref rewritten.
///
/// # Errors
///
/// The sheet's `sparklineGroups` element is opened and never closed, or the part nests past the
/// vocabulary's element-depth bound (`part_too_deep`).
fn rewrite_sparkline_sqrefs(
    part: &str,
    context: &str,
    ctx: &Ctx<'_>,
    outcome: &mut Outcome,
    sheet_part: &str,
) -> Result<String, Failure> {
    xml::ensure_local_closed(part, "sparklineGroups", "the sheet part")?;
    let mut total = FormulaReport::default();
    let root_prefix = xml::root_prefix(part);
    let mut out = String::with_capacity(part.len());
    let mut walk = xml::ScopeWalk::of_layers(&[]).map_err(|_| part_too_deep(sheet_part))?;
    let mut copied = 0usize;
    let mut skip_until = 0usize;
    for token in xml::tag_token_iter(part) {
        if matches!(token.kind, xml::TagKind::Close) {
            walk.leave();
            continue;
        }
        let tag = &part[token.start..token.end];
        walk.enter(xml::namespace_layer(tag))
            .map_err(|_| part_too_deep(sheet_part))?;
        if token.start >= skip_until
            && xml::local_of(token.name) == "sparklineGroups"
            && walk.matches(token.name, "x14", &root_prefix)
            && let Some(end) = xml::element_end_from_open(part, &token)
        {
            let block = &part[token.start..end];
            out.push_str(&part[copied..token.start]);
            let block = xml::scoped_replace_elements_in(
                block,
                "xm",
                &root_prefix,
                walk.outer_layers(),
                |local, _| local == "sqref",
                |element, _| {
                    Some(rewrite_element_body(
                        element,
                        xml::element_edges_local(element, "sqref"),
                        |decoded| {
                            let mut report = FormulaReport::default();
                            let moved = rewrite_formula(decoded, Some(context), ctx, &mut report);
                            total.merge(&report);
                            moved
                        },
                    ))
                },
            );
            out.push_str(&block);
            copied = end;
            skip_until = end;
        }
        if matches!(token.kind, xml::TagKind::Empty) {
            walk.leave();
        }
    }
    out.push_str(&part[copied..]);
    outcome.merge_report(&total);
    if total.error {
        outcome.kinds.sparklines = true;
    }
    Ok(out)
}

#[cfg(test)]
fn rewrite_formula_elements(
    part: &str,
    name: &str,
    context: Option<&str>,
    ctx: &Ctx<'_>,
) -> (String, FormulaReport) {
    let mut total = FormulaReport::default();
    let rewritten = rewrite_element_bodies(part, name, None, |decoded| {
        let mut report = FormulaReport::default();
        let moved = rewrite_formula(decoded, context, ctx, &mut report);
        total.merge(&report);
        moved
    });
    (rewritten, total)
}

/// The element's text body passed through `rewrite`, keeping every other byte.
fn rewrite_element_body(
    element: &str,
    edges: Option<xml::ElementEdges<'_>>,
    mut rewrite: impl FnMut(&str) -> String,
) -> String {
    let Some(edges) = edges else {
        return element.to_string();
    };
    if edges.self_closing {
        return element.to_string();
    }
    let close = edges.close.unwrap_or(element.len());
    let body = &element[edges.body_start..close];
    let decoded = xml::element_text(body);
    let moved = rewrite(&decoded);
    if moved == decoded {
        return element.to_string();
    }
    format!(
        "{}{}{}",
        edges.open,
        escaped_x_string(&moved),
        &element[close..]
    )
}

/// Every element `name`'s text body passed through `rewrite`. A scoped name matches the given
/// vocabulary namespace with its real in-scope declarations.
fn rewrite_element_bodies(
    part: &str,
    name: &str,
    namespace: Option<&str>,
    mut rewrite: impl FnMut(&str) -> String,
) -> String {
    if let Some(namespace) = namespace {
        let root_prefix = xml::root_prefix(part);
        return xml::scoped_replace_elements(
            part,
            namespace,
            &root_prefix,
            |local, _| local == name,
            |element, _| {
                Some(rewrite_element_body(
                    element,
                    xml::element_edges_local(element, name),
                    &mut rewrite,
                ))
            },
        );
    }
    let plain = name
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b':' | b'-' | b'.'));
    let pattern = if plain {
        xml::local_element_pattern(name)
    } else {
        xml::element_pattern(name)
    };
    pattern
        .replace_all(part, |captures: &regex::Captures<'_>| {
            let element = captures.get(0).map_or("", |found| found.as_str());
            let edges = if plain {
                xml::element_edges_local(element, name)
            } else {
                xml::element_edges(element, name)
            };
            rewrite_element_body(element, edges, &mut rewrite)
        })
        .into_owned()
}

/// `xm:f` is both an extended rule formula and a sparkline source: the source inside a
/// `x14:sparklineGroups` block is reported separately from the rule formulas outside it. The walk
/// stops silently at the vocabulary's element-depth bound.
fn rewrite_xm_f(
    part: &str,
    mut rewrite: impl FnMut(&str) -> (String, bool),
) -> (String, usize, usize) {
    let root_prefix = xml::root_prefix(part);
    let mut out = String::with_capacity(part.len());
    let Ok(mut walk) = xml::ScopeWalk::of_layers(&[]) else {
        return (part.to_string(), 0, 0);
    };
    let mut copied = 0usize;
    let mut skip_until = 0usize;
    let mut rule_count = 0usize;
    let mut sparkline_count = 0usize;
    for token in xml::tag_token_iter(part) {
        if matches!(token.kind, xml::TagKind::Close) {
            walk.leave();
            continue;
        }
        let tag = &part[token.start..token.end];
        if walk.enter(xml::namespace_layer(tag)).is_err() {
            break;
        }
        if token.start >= skip_until {
            let local = xml::local_of(token.name);
            if local == "sparklineGroups" && walk.matches(token.name, "x14", &root_prefix) {
                let end = xml::element_end_from_open(part, &token).unwrap_or(part.len());
                let block = &part[token.start..end];
                out.push_str(&part[copied..token.start]);
                let block = xml::scoped_replace_elements_in(
                    block,
                    "xm",
                    &root_prefix,
                    walk.outer_layers(),
                    |local, _| local == "f",
                    |element, _| {
                        Some(rewrite_element_body(
                            element,
                            xml::element_edges_local(element, "f"),
                            |decoded| {
                                let (moved, hit) = rewrite(decoded);
                                sparkline_count = sparkline_count.saturating_add(usize::from(hit));
                                moved
                            },
                        ))
                    },
                );
                out.push_str(&block);
                copied = end;
                skip_until = end;
            } else if local == "f"
                && walk.matches(token.name, "xm", &root_prefix)
                && let Some(end) = xml::element_end_from_open(part, &token)
            {
                out.push_str(&part[copied..token.start]);
                let element = &part[token.start..end];
                out.push_str(&rewrite_element_body(
                    element,
                    xml::element_edges_local(element, "f"),
                    |decoded| {
                        let (moved, hit) = rewrite(decoded);
                        rule_count = rule_count.saturating_add(usize::from(hit));
                        moved
                    },
                ));
                copied = end;
                skip_until = end;
            }
        }
        if matches!(token.kind, xml::TagKind::Empty) {
            walk.leave();
        }
    }
    out.push_str(&part[copied..]);
    (out, rule_count, sparkline_count)
}

/// Every worksheet hyperlink's `location` passed through `rewrite`, which answers the new text and
/// whether it found what it looked for.
fn rewrite_hyperlink_location_bodies(
    part: &str,
    mut rewrite: impl FnMut(&str) -> (String, bool),
) -> (String, bool) {
    let mut found = false;
    let root_prefix = xml::root_prefix(part);
    let rewritten = xml::scoped_replace_elements(
        part,
        "spreadsheetml",
        &root_prefix,
        |local, _| local == "hyperlink",
        |element, _| {
            let open = xml::open_of_local(element, "hyperlink");
            let Some(raw) = xml::attribute_value(open, "location") else {
                return Some(element.to_string());
            };
            let decoded = xml::decoded_x_string(raw).into_owned();
            let (moved, hit) = rewrite(&decoded);
            found |= hit;
            if moved == decoded {
                return Some(element.to_string());
            }
            let value = escaped_x_string_attribute(&moved);
            Some(xml::set_xml_attribute(element, "location", Some(&value)))
        },
    );
    (rewritten, found)
}

fn rewrite_defined_names(
    editor: &mut Editor,
    workbook: &str,
    names: &[String],
    ctx: &Ctx<'_>,
    outcome: &mut Outcome,
) {
    let entries = super::names::entries(workbook);
    let mut total = FormulaReport::default();
    let mut name_errors = Vec::new();
    let mut defined = false;
    let out = super::names::rewrite_elements(workbook, &entries, |_, entry, decoded| {
        let scope = entry
            .scope
            .and_then(|index| names.get(index))
            .map(String::as_str);
        let mut report = FormulaReport::default();
        let moved = rewrite_formula(decoded, scope, ctx, &mut report);
        total.merge(&report);
        if report.error {
            defined = true;
            let label = scope.map_or_else(
                || entry.name.clone(),
                |sheet| {
                    vocabulary().marks.format(
                        "edit_name_scoped",
                        &[("name", &entry.name), ("sheet", sheet)],
                    )
                },
            );
            name_errors.push(label);
        }
        super::names::DefinedNameEdit {
            body: (moved != decoded).then_some(moved),
            name: None,
        }
    });
    outcome.merge_report(&total);
    if defined {
        outcome.kinds.defined_names = true;
    }
    outcome.name_errors.extend(name_errors);
    if out != workbook {
        editor.rewrite(WORKBOOK, workbook, &out);
        editor.mark_content();
    }
}

/// The rectangle a table's filter covers: its `autoFilter` ref, or the table's own ref when none.
///
/// # Errors
///
/// The table part opens an element it never closes.
fn table_filter_rect(part: &str) -> Result<Option<Rect>, Failure> {
    xml::ensure_local_closed(part, "table", "the table part")?;
    let Some(root) = xml::root_element(part) else {
        return Ok(None);
    };
    if xml::local_of(root.name) != "table"
        || xml::root_namespace_prefix(part, "spreadsheetml").is_none()
    {
        return Ok(None);
    }
    let filter =
        xml::root_child_in_scope(part, "autoFilter", "spreadsheetml", &xml::root_prefix(part))
            .and_then(|element| {
                xml::x_string_attribute(xml::open_of_local(&element.text, "autoFilter"), "ref")
            })
            .and_then(|reference| reference_rect(&reference));
    Ok(filter.or_else(|| {
        xml::x_string_attribute(root.edges.open, "ref")
            .and_then(|reference| reference_rect(&reference))
    }))
}

/// A table's own range, filter range and sort state, moved by a shift or turned into `#REF!` when
/// the table's sheet is deleted.
fn rewrite_table_ranges(
    part: &str,
    context: &str,
    ctx: &Ctx<'_>,
    outcome: &mut Outcome,
    part_name: &str,
) -> Result<String, Failure> {
    xml::ensure_local_closed(part, "table", "the table part")?;
    let Some(root) = xml::root_element(part) else {
        return Ok(part.to_string());
    };
    if xml::local_of(root.name) != "table"
        || xml::root_namespace_prefix(part, "spreadsheetml").is_none()
    {
        return Ok(part.to_string());
    }
    xml::ensure_local_closed(part, "autoFilter", "the table part")?;
    xml::ensure_local_closed(part, "tableColumns", "the table part")?;
    xml::ensure_local_closed(part, "tableColumn", "the table part")?;
    let mut rewritten = part.to_string();
    match ctx.edit {
        Edit::Shift {
            sheet,
            axis,
            at,
            delta,
        } if eq_ignore_case(context, sheet) => {
            let old_filter = if *axis == COLUMN {
                table_filter_rect(&rewritten)?
            } else {
                None
            };
            if *axis == COLUMN {
                rewritten = if *delta == -1 {
                    remove_table_column(&rewritten, *at)
                } else if *delta == 1 {
                    insert_table_column(&rewritten, *at)
                } else {
                    rewritten
                };
            }
            let mut vanished = false;
            for name in ["table", "autoFilter", "sortState", "sortCondition"] {
                rewritten = rewrite_range_attribute(
                    &rewritten,
                    name,
                    "ref",
                    axis,
                    *at,
                    *delta,
                    &mut vanished,
                );
            }
            if let Some(old) = old_filter
                && let Some(new) = table_filter_rect(&rewritten)?
                && let Some(span) = xml::root_child_in_scope(
                    &rewritten,
                    "autoFilter",
                    "spreadsheetml",
                    &xml::root_prefix(&rewritten),
                )
            {
                let replaced = super::shift::shift_filter_columns(
                    &span.text,
                    &old,
                    &new,
                    *at,
                    *delta,
                    &xml::namespace_layers_at(&rewritten, span.start)
                        .map_err(|_| part_too_deep(part_name))?,
                    &xml::root_prefix(&rewritten),
                );
                rewritten = format!(
                    "{}{replaced}{}",
                    &rewritten[..span.start],
                    &rewritten[span.end..]
                );
            }
            if vanished {
                outcome.kinds.table_ranges = true;
            }
        }
        Edit::DeleteSheet { sheet } if eq_ignore_case(context, sheet) => {
            let mut vanished = false;
            for name in ["table", "autoFilter", "sortState", "sortCondition"] {
                rewritten = error_range_attribute(&rewritten, name, "ref", &mut vanished);
            }
            if vanished {
                outcome.kinds.table_ranges = true;
            }
        }
        _ => {}
    }
    Ok(rewritten)
}

/// Remove the table's column entry at the deleted column, keeping its list in step with the
/// narrowed range.
fn remove_table_column(part: &str, at: u64) -> String {
    let root_prefix = xml::root_prefix(part);
    xml::scoped_replace_elements(
        part,
        "spreadsheetml",
        &root_prefix,
        |local, _| local == "table",
        |element, layers| {
            let Some((low, high)) = table_columns(element) else {
                return Some(element.to_string());
            };
            let Ok(column) = u32::try_from(at) else {
                return Some(element.to_string());
            };
            if column < low || column > high {
                return Some(element.to_string());
            }
            let table_prefix = xml::root_prefix(element);
            let Some(span) =
                xml::root_child_in_scope(element, "tableColumns", "spreadsheetml", &table_prefix)
            else {
                return Some(element.to_string());
            };
            let index = usize::try_from(column - low).unwrap_or(usize::MAX);
            let mut seen = 0usize;
            let mut inner = layers.to_vec();
            inner.push(xml::namespace_layer(xml::open_of_local(element, "table")));
            let block = xml::counted_container_in_scope(
                &span.text,
                "tableColumns",
                "tableColumn",
                &inner,
                "spreadsheetml",
                &table_prefix,
                |entry| {
                    let keep = seen != index;
                    seen = seen.saturating_add(1);
                    keep.then(|| entry.to_string())
                },
            );
            Some(format!(
                "{}{block}{}",
                &element[..span.start],
                &element[span.end..]
            ))
        },
    )
}

/// The table's own range columns as a 1-based `(low, high)` pair.
fn table_columns(element: &str) -> Option<(u32, u32)> {
    let open = xml::open_of_local(element, "table");
    let raw_ref = xml::attribute_value(open, "ref")?;
    let area = parse_area(&xml::decoded_x_string(raw_ref))?;
    let (Some(first), Some(last)) = (area.first.column, area.last.column) else {
        return None;
    };
    Some((first.min(last), first.max(last)))
}

/// Insert a table column entry at the inserted column, keeping its list in step with the widened
/// range.
#[expect(
    clippy::too_many_lines,
    reason = "one table-column insertion edits the range, the ids and the carried entry in one pass"
)]
fn insert_table_column(part: &str, at: u64) -> String {
    let root_prefix = xml::root_prefix(part);
    xml::scoped_replace_elements(
        part,
        "spreadsheetml",
        &root_prefix,
        |local, _| local == "table",
        |element, layers| {
            let Some((low, high)) = table_columns(element) else {
                return Some(element.to_string());
            };
            let Ok(column) = u32::try_from(at) else {
                return Some(element.to_string());
            };
            if column <= low || column > high {
                return Some(element.to_string());
            }
            let table_prefix = xml::root_prefix(element);
            let Some(span) =
                xml::root_child_in_scope(element, "tableColumns", "spreadsheetml", &table_prefix)
            else {
                return Some(element.to_string());
            };
            let index = usize::try_from(column - low).unwrap_or(usize::MAX);
            let block = span.text;
            let Some(edges) = xml::element_edges_local(&block, "tableColumns") else {
                return Some(element.to_string());
            };
            let (Some(close), false) = (edges.close, edges.self_closing) else {
                return Some(element.to_string());
            };
            let mut inner = layers.to_vec();
            inner.push(xml::namespace_layer(xml::open_of_local(element, "table")));
            let mut names = HashSet::new();
            let mut ids = HashSet::new();
            let mut max_id = 0u64;
            let children = xml::child_elements_in_scope(
                &block,
                "tableColumns",
                "tableColumn",
                &inner,
                "spreadsheetml",
                &table_prefix,
            );
            let existing = children.len();
            for found in children {
                let open = xml::open_of_local(found, "tableColumn");
                if let Some(name) = xml::x_string_attribute(open, "name") {
                    names.insert(name.to_lowercase());
                }
                if let Some(id) =
                    xml::attribute_value(open, "id").and_then(|raw| raw.parse::<u64>().ok())
                {
                    ids.insert(id);
                    max_id = max_id.max(id);
                }
            }
            let mut number = 1usize;
            while names.contains(&format!("column{number}")) {
                number += 1;
            }
            let name = format!("Column{number}");
            let mut id = max_id.checked_add(1).unwrap_or(1);
            while ids.contains(&id) {
                id = id.wrapping_add(1);
            }
            let column_name = xml::qualified_local(&table_prefix, "tableColumn");
            let entry = format!(
                "<{column_name} id=\"{id}\" name=\"{}\"/>",
                escaped_x_string_attribute(&name)
            );
            let body = if index < existing {
                let mut seen = 0usize;
                xml::map_children_in_scope(
                    &block,
                    "tableColumns",
                    "tableColumn",
                    &inner,
                    "spreadsheetml",
                    &table_prefix,
                    &mut |current| {
                        let replacement = if seen == index {
                            format!("{entry}{current}")
                        } else {
                            current.to_string()
                        };
                        seen = seen.saturating_add(1);
                        Some(replacement)
                    },
                )
            } else {
                let mut body = String::with_capacity(block.len().saturating_add(entry.len()));
                body.push_str(&block[..close]);
                body.push_str(&entry);
                body.push_str(&block[close..]);
                body
            };
            let count = existing.saturating_add(1);
            let open = xml::open_of_local(&body, "tableColumns");
            let body = if xml::attribute_value(open, "count").is_some() {
                xml::set_xml_attribute(&body, "count", Some(&count.to_string()))
            } else {
                body
            };
            Some(format!(
                "{}{body}{}",
                &element[..span.start],
                &element[span.end..]
            ))
        },
    )
}

/// Every element `name`'s own `attribute` set to `#REF!`, setting `vanished` when one was changed.
fn error_range_attribute(part: &str, name: &str, attribute: &str, vanished: &mut bool) -> String {
    let root_prefix = xml::root_prefix(part);
    xml::scoped_replace_elements(
        part,
        "spreadsheetml",
        &root_prefix,
        |local, _| local == name,
        |element, _| {
            let open = xml::open_of_local(element, name);
            let Some(raw) = xml::attribute_value(open, attribute) else {
                return Some(element.to_string());
            };
            if Error::from_literal(xml::decoded_x_string(raw).trim()) == Some(Error::Ref) {
                return Some(element.to_string());
            }
            *vanished = true;
            Some(xml::set_xml_attribute(
                element,
                attribute,
                Some(Error::Ref.literal()),
            ))
        },
    )
}

/// Every element `name`'s own `attribute` holding a range, moved; a range that vanishes becomes
/// `#REF!` and sets `vanished`.
fn rewrite_range_attribute(
    part: &str,
    name: &str,
    attribute: &str,
    axis: &str,
    at: u64,
    delta: i64,
    vanished: &mut bool,
) -> String {
    let root_prefix = xml::root_prefix(part);
    xml::scoped_replace_elements(
        part,
        "spreadsheetml",
        &root_prefix,
        |local, _| local == name,
        |element, _| {
            let open = xml::open_of_local(element, name);
            let Some(raw) = xml::attribute_value(open, attribute) else {
                return Some(element.to_string());
            };
            let reference = xml::decoded_x_string(raw).into_owned();
            let changed = match super::shift::delete_range_ref(&reference, axis, at, delta, false) {
                None => {
                    *vanished = true;
                    Some(Error::Ref.literal().to_string())
                }
                Some(next) if next != reference => Some(next),
                Some(_) => None,
            };
            let Some(value) = changed else {
                return Some(element.to_string());
            };
            Some(xml::set_xml_attribute(element, attribute, Some(&value)))
        },
    )
}

fn rewrite_pivot_cache_text(part: &str, ctx: &Ctx<'_>, outcome: &mut Outcome) -> String {
    let root_prefix = xml::root_prefix(part);
    xml::scoped_replace_elements(
        part,
        "spreadsheetml",
        &root_prefix,
        |local, _| local == "worksheetSource",
        |element, _| {
            let open = xml::open_of_local(element, "worksheetSource");
            let Some(raw_sheet) = xml::attribute_value(open, "sheet") else {
                return Some(element.to_string());
            };
            let sheet_name = xml::decoded_x_string(raw_sheet).into_owned();
            match ctx.edit {
                Edit::Shift {
                    sheet,
                    axis,
                    at,
                    delta,
                } => {
                    if !eq_ignore_case(&sheet_name, sheet) {
                        return Some(element.to_string());
                    }
                    let Some(raw_ref) = xml::attribute_value(open, "ref") else {
                        return Some(element.to_string());
                    };
                    let reference = xml::decoded_x_string(raw_ref).into_owned();
                    match super::shift::delete_range_ref(&reference, axis, *at, *delta, false) {
                        None => {
                            outcome.kinds.pivot_cache = true;
                            Some(xml::set_xml_attribute(
                                element,
                                "ref",
                                Some(Error::Ref.literal()),
                            ))
                        }
                        Some(next) if next != reference => {
                            Some(xml::set_xml_attribute(element, "ref", Some(&next)))
                        }
                        Some(_) => Some(element.to_string()),
                    }
                }
                Edit::Rename { from, to } => {
                    if !eq_ignore_case(&sheet_name, from) {
                        return Some(element.to_string());
                    }
                    let value = escaped_x_string_attribute(to);
                    Some(xml::set_xml_attribute(element, "sheet", Some(&value)))
                }
                Edit::DeleteSheet { sheet } => {
                    if !eq_ignore_case(&sheet_name, sheet) {
                        return Some(element.to_string());
                    }
                    let Some(raw_ref) = xml::attribute_value(open, "ref") else {
                        return Some(xml::set_xml_attribute(element, "sheet", None));
                    };
                    if Error::from_literal(xml::decoded_x_string(raw_ref).trim())
                        == Some(Error::Ref)
                    {
                        return Some(xml::set_xml_attribute(element, "sheet", None));
                    }
                    outcome.kinds.pivot_cache = true;
                    let next = xml::set_xml_attribute(element, "ref", Some(Error::Ref.literal()));
                    Some(xml::set_xml_attribute(&next, "sheet", None))
                }
            }
        },
    )
}

/// Rewrite a pivot table's `location` range for a shift or a deleted sheet.
fn rewrite_pivot_table_text(
    part: &str,
    context: &str,
    ctx: &Ctx<'_>,
    outcome: &mut Outcome,
) -> String {
    match ctx.edit {
        Edit::Shift {
            sheet,
            axis,
            at,
            delta,
        } if eq_ignore_case(context, sheet) => {
            let mut vanished = false;
            let rewritten =
                rewrite_range_attribute(part, "location", "ref", axis, *at, *delta, &mut vanished);
            if vanished {
                outcome.kinds.pivot_tables = true;
            }
            rewritten
        }
        Edit::DeleteSheet { sheet } if eq_ignore_case(context, sheet) => {
            let mut vanished = false;
            let rewritten = error_range_attribute(part, "location", "ref", &mut vanished);
            if vanished {
                outcome.kinds.pivot_tables = true;
            }
            rewritten
        }
        _ => part.to_string(),
    }
}

fn shift_anchors(part: &str, axis: &str, at: u64, delta: i64, outcome: &mut Outcome) -> String {
    let mut anchors = Vec::new();
    for name in [
        "xdr:twoCellAnchor",
        "xdr:oneCellAnchor",
        "xdr:absoluteAnchor",
    ] {
        let pattern = xml::element_pattern(name);
        anchors.extend(pattern.find_iter(part).map(|found| (found.start(), name)));
    }
    anchors.sort_unstable_by_key(|(start, _)| *start);
    let mut out = String::with_capacity(part.len());
    let mut cursor = 0usize;
    for (start, name) in anchors {
        if start < cursor {
            continue;
        }
        let Some(edges) = xml::element_edges(&part[start..], name) else {
            continue;
        };
        if edges.self_closing {
            continue;
        }
        let end = edges
            .close
            .unwrap_or(part.len() - start)
            .saturating_add(start);
        let anchor = &part[start..end];
        out.push_str(&part[cursor..start]);
        let moved = if name == "xdr:absoluteAnchor"
            || xml::attribute_value(edges.open, "editAs") == Some("absolute")
        {
            outcome.left("edit_kind_absolute_anchors");
            anchor.to_string()
        } else {
            shift_anchor(anchor, axis, at, delta)
        };
        out.push_str(&moved);
        cursor = end;
    }
    out.push_str(&part[cursor..]);
    out
}

fn shift_anchor(anchor: &str, axis: &str, at: u64, delta: i64) -> String {
    let mut out = anchor.to_string();
    for block in ["xdr:from", "xdr:to"] {
        out = xml::element_pattern(block)
            .replace_all(&out, |captures: &regex::Captures<'_>| {
                let element = captures.get(0).map_or("", |found| found.as_str());
                shift_anchor_block(element, axis, at, delta)
            })
            .into_owned();
    }
    out
}

fn shift_anchor_block(block: &str, axis: &str, at: u64, delta: i64) -> String {
    let (tag, max) = if axis == ROW {
        ("xdr:row", sheet_row_max())
    } else {
        (
            "xdr:col",
            u64::try_from(sheet_column_max()).unwrap_or(u64::MAX),
        )
    };
    let pattern = xml::pattern(format!(
        "({})(\\d+)({})",
        xml::open_tag(tag),
        xml::close_tag(tag)
    ));
    pattern
        .replace_all(block, |captures: &regex::Captures<'_>| {
            let value = captures
                .get(2)
                .and_then(|found| found.as_str().parse::<u64>().ok())
                .unwrap_or(0);
            let one_based = value.saturating_add(1);
            let moved = super::shift::shift_number(one_based, at, delta, max);
            let zero_based = moved.saturating_sub(1);
            format!(
                "{}{zero_based}{}",
                captures.get(1).map_or("", |found| found.as_str()),
                captures.get(3).map_or("", |found| found.as_str())
            )
        })
        .into_owned()
}

// ── attribute surgery ───────────────────────────────────────────────────────────────────────
/// Rewrite the fragment of every internal hyperlink relationship target through `rewrite`, which
/// answers the new fragment and whether it found what it looked for. Only the sheet-name part and
/// a reference that moves are rewritten; the rest keeps the document's own spelling.
fn rewrite_hyperlink_targets(
    rels: &str,
    mut rewrite: impl FnMut(&str) -> (String, bool),
) -> (String, bool) {
    let mut found = false;
    let rewritten = xml::pattern(xml::open_tag("Relationship"))
        .replace_all(rels, |captures: &regex::Captures<'_>| {
            let element = captures.get(0).map_or("", |found| found.as_str());
            let kind = xml::attribute_value(element, "Type").unwrap_or_default();
            if !kind.ends_with("/hyperlink") {
                return element.to_string();
            }
            if xml::attribute_value(element, "TargetMode") == Some("External") {
                return element.to_string();
            }
            let Some(raw) = xml::attribute_value(element, "Target") else {
                return element.to_string();
            };
            let target = xml::decoded_x_string(raw).into_owned();
            if target.contains("://") {
                return element.to_string();
            }
            let (prefix, fragment) = if let Some(fragment) = target.strip_prefix('#') {
                ("#".to_string(), fragment.to_string())
            } else if let Some((before, fragment)) = target.split_once('#') {
                (format!("{before}#"), fragment.to_string())
            } else {
                return element.to_string();
            };
            let (moved, hit) = rewrite_hyperlink_fragment(&fragment, &mut rewrite);
            found |= hit;
            if moved == fragment {
                return element.to_string();
            }
            let target = if moved.starts_with('#') {
                format!("{}{moved}", prefix.trim_end_matches('#'))
            } else {
                format!("{prefix}{moved}")
            };
            let value = escaped_x_string_attribute(&target);
            xml::set_xml_attribute(element, "Target", Some(&value))
        })
        .into_owned();
    (rewritten, found)
}

/// Rewrite one hyperlink target fragment, preserving the raw spelling of the parts that did not
/// change. A changed sheet name is re-emitted in quoted form when its spelling needs quotes.
fn rewrite_hyperlink_fragment(
    fragment: &str,
    rewrite: &mut impl FnMut(&str) -> (String, bool),
) -> (String, bool) {
    let Some((raw_sheet, raw_body)) = split_hyperlink_fragment(fragment) else {
        let decoded = percent_decode(fragment);
        let (moved, hit) = rewrite(&decoded);
        return if moved == decoded {
            (fragment.to_string(), hit)
        } else {
            (moved, hit)
        };
    };
    let formula_sheet = percent_decode(raw_sheet);
    let formula_sheet = if formula_sheet.starts_with('\'') {
        formula_sheet
    } else {
        spell_sheet_name(&formula_sheet, false)
    };
    let formula_body = percent_decode(raw_body);
    let formula = format!("{formula_sheet}!{formula_body}");
    let (moved, hit) = rewrite(&formula);
    if moved == formula {
        return (fragment.to_string(), hit);
    }
    if moved.starts_with('#') {
        return (moved, hit);
    }
    let Some((moved_sheet, moved_body)) = split_hyperlink_fragment(&moved) else {
        return (moved, hit);
    };
    let sheet = if moved_sheet == formula_sheet {
        raw_sheet.to_string()
    } else {
        moved_sheet.to_string()
    };
    let body = if moved_body == formula_body {
        raw_body.to_string()
    } else {
        moved_body.to_string()
    };
    (format!("{sheet}!{body}"), hit)
}

/// Split a hyperlink target fragment at the last `!` outside a quoted sheet name.
fn split_hyperlink_fragment(fragment: &str) -> Option<(&str, &str)> {
    let mut quoted = false;
    let mut last = None;
    let mut characters = fragment.char_indices().peekable();
    while let Some((index, character)) = characters.next() {
        match character {
            '\'' => {
                if quoted && matches!(characters.peek(), Some(&(_, '\''))) {
                    characters.next();
                } else {
                    quoted = !quoted;
                }
            }
            '!' if !quoted => last = Some(index),
            _ => {}
        }
    }
    last.map(|bang| (&fragment[..bang], &fragment[bang + 1..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_string()).collect()
    }

    fn shifted(
        text: &str,
        context: Option<&str>,
        edit: Edit<'_>,
        order: &[String],
    ) -> (String, FormulaReport) {
        let ctx = Ctx { order, edit: &edit };
        let mut report = FormulaReport::default();
        let rewritten = rewrite_formula(text, context, &ctx, &mut report);
        (rewritten, report)
    }

    #[test]
    fn a_shift_moves_its_sheets_references_and_leaves_another_sheets_alone() {
        let order = order(&["Data", "Other"]);
        let edit = Edit::Shift {
            sheet: "Data",
            axis: ROW,
            at: 2,
            delta: 1,
        };
        let (text, report) = shifted("SUM(A1:A3)", Some("Data"), edit, &order);
        assert_eq!(text, "SUM(A1:A4)");
        assert!(!report.error);
        let (text, _) = shifted("$A$1+$B$2", Some("Data"), edit, &order);
        assert_eq!(text, "$A$1+$B$3");
        let (text, _) = shifted("Data!B2", None, edit, &order);
        assert_eq!(text, "Data!B3");
        let (text, _) = shifted("Other!B2", Some("Data"), edit, &order);
        assert_eq!(text, "Other!B2");
        let (text, _) = shifted("'My Sheet'!A1", None, edit, &order);
        assert_eq!(text, "'My Sheet'!A1");
        let edit_sheet = Edit::Shift {
            sheet: "My Sheet",
            axis: ROW,
            at: 2,
            delta: 1,
        };
        let (text, _) = shifted("'My Sheet'!A2", None, edit_sheet, &order);
        assert_eq!(text, "'My Sheet'!A3");
        let (text, _) = shifted("SUM(A1,B2,C3)", Some("Data"), edit, &order);
        assert_eq!(text, "SUM(A1,B3,C4)");
    }

    #[test]
    fn a_delete_turns_a_removed_reference_into_ref_and_shrinks_ranges() {
        let order = order(&["Data"]);
        let edit = Edit::Shift {
            sheet: "Data",
            axis: ROW,
            at: 2,
            delta: -1,
        };
        let (text, report) = shifted("B2", Some("Data"), edit, &order);
        assert_eq!(text, "#REF!");
        assert!(report.error);
        let (text, report) = shifted("SUM(A1:B3)", Some("Data"), edit, &order);
        assert_eq!(text, "SUM(A1:B2)");
        assert!(!report.error);
        let (text, _) = shifted("#REF!+A3", Some("Data"), edit, &order);
        assert_eq!(text, "#REF!+A2");
    }

    #[test]
    fn whole_columns_and_rows_move_on_their_own_axis() {
        let order = order(&["Data"]);
        let columns = Edit::Shift {
            sheet: "Data",
            axis: COLUMN,
            at: 1,
            delta: 1,
        };
        let (text, _) = shifted("SUM(A:A)", Some("Data"), columns, &order);
        assert_eq!(text, "SUM(B:B)");
        let (text, _) = shifted("SUM(1:1)", Some("Data"), columns, &order);
        assert_eq!(text, "SUM(1:1)");
        let rows = Edit::Shift {
            sheet: "Data",
            axis: ROW,
            at: 1,
            delta: 1,
        };
        let (text, _) = shifted("SUM(1:1)", Some("Data"), rows, &order);
        assert_eq!(text, "SUM(2:2)");
        let (text, _) = shifted("SUM(A:A)", Some("Data"), rows, &order);
        assert_eq!(text, "SUM(A:A)");
    }

    #[test]
    fn a_shift_moves_chart_ex_series() {
        let order = order(&["Data"]);
        let ctx = Ctx {
            order: &order,
            edit: &Edit::Shift {
                sheet: "Data",
                axis: ROW,
                at: 2,
                delta: 1,
            },
        };
        let (text, _) = rewrite_formula_elements(r"<cx:f>Data!B2</cx:f>", "cx:f", None, &ctx);
        assert_eq!(text, r"<cx:f>Data!B3</cx:f>");
    }

    #[test]
    fn a_formula_the_lexer_cannot_read_is_reported_and_left_alone() {
        let order = order(&["Data"]);
        let edit = Edit::Shift {
            sheet: "Data",
            axis: ROW,
            at: 2,
            delta: 1,
        };
        let (text, report) = shifted("\"unterminated", Some("Data"), edit, &order);
        assert_eq!(text, "\"unterminated");
        assert!(report.unreadable);
    }

    #[test]
    fn a_rename_rewrites_qualifiers_and_quotes_only_when_needed() {
        let order = order(&["Data", "Other", "Sheet1", "Sheet 1"]);
        let edit = Edit::Rename {
            from: "Data",
            to: "My Data",
        };
        let (text, _) = shifted("Data!A1", Some("Data"), edit, &order);
        assert_eq!(text, "'My Data'!A1");
        let (text, _) = shifted("'Data'!A1", None, edit, &order);
        assert_eq!(text, "'My Data'!A1");
        let (text, _) = shifted("Other!A1", None, edit, &order);
        assert_eq!(text, "Other!A1");
        let (text, _) = shifted("A1", Some("Data"), edit, &order);
        assert_eq!(text, "A1");
        let (text, _) = shifted("Sheet1:Data!A1", None, edit, &order);
        assert_eq!(text, "'Sheet1:My Data'!A1");
        let (text, _) = shifted("'[Book]Data'!A1", None, edit, &order);
        assert_eq!(text, "'[Book]Data'!A1");
        let case_only = Edit::Rename {
            from: "Data",
            to: "DATA",
        };
        let (text, _) = shifted("'Data'!A1", None, case_only, &order);
        assert_eq!(text, "'DATA'!A1");
        let (text, _) = shifted("Data!A1", None, case_only, &order);
        assert_eq!(text, "DATA!A1");
        let looks_like_cell = Edit::Rename {
            from: "Data",
            to: "A1",
        };
        let (text, _) = shifted("Data!A1", None, looks_like_cell, &order);
        assert_eq!(text, "'A1'!A1");
    }

    #[test]
    fn a_sheet_qualifier_quotes_what_needs_it_and_unescapes_its_apostrophes() {
        assert_eq!(sheet_qualifier("Data"), "Data");
        assert_eq!(sheet_qualifier("A1"), "'A1'");
        assert_eq!(sheet_qualifier("O'Brien"), "'O''Brien'");
        assert_eq!(sheet_qualifier("My Sheet"), "'My Sheet'");
        assert_eq!(unquote_sheet("'O''Brien'"), "O'Brien");
        assert_eq!(unquote_sheet("Data"), "Data");
    }

    #[test]
    fn a_deleted_sheet_turns_qualified_and_three_dimensional_references_into_ref_errors() {
        let order = order(&["First", "Data", "Last"]);
        let edit = Edit::DeleteSheet { sheet: "Data" };
        let (text, report) = shifted("Data!A1", Some("First"), edit, &order);
        assert_eq!(text, "#REF!");
        assert!(report.error);
        let (text, report) = shifted("First!A1", Some("First"), edit, &order);
        assert_eq!(text, "First!A1");
        assert!(!report.error);
        let (text, report) = shifted("First:Last!A1", Some("First"), edit, &order);
        assert_eq!(text, "First:Last!A1");
        assert!(!report.error);
        let first_deleted = Edit::DeleteSheet { sheet: "First" };
        let (text, report) = shifted("First:Last!A1", Some("Data"), first_deleted, &order);
        assert_eq!(text, "Data:Last!A1");
        assert!(!report.error);
        let last_deleted = Edit::DeleteSheet { sheet: "Last" };
        let (text, report) = shifted("First:Last!A1", Some("Data"), last_deleted, &order);
        assert_eq!(text, "First:Data!A1");
        assert!(!report.error);
        let (text, report) = shifted("First:Other!A1", Some("First"), edit, &order);
        assert_eq!(text, "First:Other!A1");
        assert!(!report.error);
        let (text, report) = shifted("A1", Some("Data"), edit, &order);
        assert_eq!(text, "#REF!");
        assert!(report.error);
        let (text, report) = shifted("'[Book]Data'!A1", Some("First"), edit, &order);
        assert_eq!(text, "'[Book]Data'!A1");
        assert!(!report.error);
    }

    #[test]
    fn strings_structured_names_and_external_workbooks_keep_their_text() {
        let order = order(&["Data"]);
        let edit = Edit::Shift {
            sheet: "Data",
            axis: ROW,
            at: 2,
            delta: 1,
        };
        let (text, _) = shifted(
            "IF(A2=\"A2\",Table1[A2],1)+Rate+'My Name'",
            Some("Data"),
            edit,
            &order,
        );
        assert_eq!(text, "IF(A3=\"A2\",Table1[A2],1)+Rate+'My Name'");
        let (text, report) = shifted("[Book1.xlsx]Data!A2", Some("Data"), edit, &order);
        assert_eq!(text, "[Book1.xlsx]Data!A2");
        assert!(report.external);
        let (text, report) = shifted("'[Book]Data'!A2", Some("Data"), edit, &order);
        assert_eq!(text, "'[Book]Data'!A2");
        assert!(report.external);
        let (text, report) = shifted(r"'C:\Reports\[Book]Data'!A2", Some("Data"), edit, &order);
        assert_eq!(text, r"'C:\Reports\[Book]Data'!A2");
        assert!(report.external);
    }

    #[test]
    fn a_three_dimensional_span_including_the_shifted_sheet_is_left_and_recorded() {
        let order = order(&["First", "Data", "Last"]);
        let edit = Edit::Shift {
            sheet: "Data",
            axis: ROW,
            at: 2,
            delta: 1,
        };
        let (text, report) = shifted("First:Last!A2", Some("First"), edit, &order);
        assert_eq!(text, "First:Last!A2");
        assert!(report.three_dimensional);
        let (text, report) = shifted("Data:Last!A2", Some("First"), edit, &order);
        assert_eq!(text, "Data:Last!A2");
        assert!(report.three_dimensional);
        let (text, report) = shifted("First:Last!A2", Some("Data"), edit, &order);
        assert_eq!(text, "First:Last!A2");
        assert!(report.three_dimensional);
        let (text, report) = shifted("'First:Last'!A2", Some("Data"), edit, &order);
        assert_eq!(text, "'First:Last'!A2");
        assert!(report.three_dimensional);
        let rename = Edit::Rename {
            from: "First",
            to: "Start",
        };
        let (text, _) = shifted("'First:Last'!A2", None, rename, &order);
        assert_eq!(text, "'Start:Last'!A2");
        let delete = Edit::DeleteSheet { sheet: "Data" };
        let (text, report) = shifted("'First:Last'!A2", Some("First"), delete, &order);
        assert_eq!(text, "'First:Last'!A2");
        assert!(!report.error);
    }

    #[test]
    fn a_shift_that_would_cut_a_shared_or_array_formula_range_is_refused() {
        let shared = r#"<sheetData><row r="1"><c r="A1"><f t="shared" ref="A1:A3" si="0">A1</f></c></row></sheetData>"#;
        assert!(check_shift_cut(shared, ROW, 2, 1, "").is_err());
        assert!(check_shift_cut(shared, ROW, 1, 1, "").is_ok());
        assert!(check_shift_cut(shared, ROW, 4, 1, "").is_ok());
        assert!(check_shift_cut(shared, ROW, 2, -1, "").is_err());
        assert!(check_shift_cut(shared, ROW, 1, -1, "").is_err());
        assert!(check_shift_cut(shared, ROW, 4, -1, "").is_ok());
        let single =
            r#"<sheetData><row r="2"><c r="B2"><f t="array">A1:A3</f></c></row></sheetData>"#;
        assert!(check_shift_cut(single, ROW, 2, -1, "").is_ok());
        assert!(check_shift_cut(single, ROW, 3, 1, "").is_ok());
        assert!(check_shift_cut(single, ROW, 2, 1, "").is_ok());
        let multi = r#"<sheetData><row r="2"><c r="B2"><f t="array" ref="B2:B3">A1:A3</f></c></row></sheetData>"#;
        assert!(check_shift_cut(multi, ROW, 2, -1, "").is_err());
        let unaddressed =
            r#"<sheetData><row r="2"><c><f t="array">A1:A3</f></c></row></sheetData>"#;
        assert!(check_shift_cut(unaddressed, ROW, 2, -1, "").is_ok());
        assert!(check_shift_cut(unaddressed, ROW, 10, 1, "").is_ok());
        let unaddressed_multi =
            r#"<sheetData><row r="2"><c><f t="array" ref="A2:A3">A1:A3</f></c></row></sheetData>"#;
        assert!(check_shift_cut(unaddressed_multi, ROW, 2, -1, "").is_err());
    }

    #[test]
    fn drawing_anchors_move_their_cell_positions_and_absolute_anchors_are_left() {
        let drawing = r#"<xdr:wsDr xmlns:xdr="x"><xdr:oneCellAnchor><xdr:from><xdr:col>0</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:ext cx="1" cy="1"/></xdr:oneCellAnchor><xdr:twoCellAnchor editAs="absolute"><xdr:from><xdr:col>0</xdr:col><xdr:row>1</xdr:row></xdr:from><xdr:to><xdr:col>1</xdr:col><xdr:row>2</xdr:row></xdr:to></xdr:twoCellAnchor><xdr:absoluteAnchor><xdr:pos x="0" y="0"/><xdr:ext cx="1" cy="1"/></xdr:absoluteAnchor><xdr:twoCellAnchor><xdr:from><xdr:col>0</xdr:col><xdr:row>1</xdr:row></xdr:from><xdr:to><xdr:col>1</xdr:col><xdr:row>2</xdr:row></xdr:to></xdr:twoCellAnchor></xdr:wsDr>"#;
        let mut outcome = Outcome::default();
        let moved = shift_anchors(drawing, ROW, 2, 1, &mut outcome);
        assert!(moved.contains(
            "<xdr:oneCellAnchor><xdr:from><xdr:col>0</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>2</xdr:row>"
        ));
        assert!(moved.contains(
            "<xdr:twoCellAnchor editAs=\"absolute\"><xdr:from><xdr:col>0</xdr:col><xdr:row>1</xdr:row></xdr:from>"
        ));
        assert!(moved.contains(
            "<xdr:twoCellAnchor><xdr:from><xdr:col>0</xdr:col><xdr:row>2</xdr:row></xdr:from><xdr:to><xdr:col>1</xdr:col><xdr:row>3</xdr:row></xdr:to>"
        ));
        assert!(outcome.left.contains(&"edit_kind_absolute_anchors"));
        let columns = shift_anchors(drawing, COLUMN, 1, 1, &mut Outcome::default());
        assert!(columns.contains(
            "<xdr:oneCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row>"
        ));
    }

    #[test]
    fn extended_rule_sqref_stays_for_the_shift_and_sparkline_anchor_moves() {
        let order = order(&["Data"]);
        let ctx = Ctx {
            order: &order,
            edit: &Edit::Shift {
                sheet: "Data",
                axis: ROW,
                at: 2,
                delta: 1,
            },
        };
        let part = r#"<extLst><ext uri="x"><x14:conditionalFormattings><x14:conditionalFormatting sqref="A2"><x14:cfRule><xm:f>Data!B2</xm:f></x14:cfRule><xm:sqref>A2:A3</xm:sqref></x14:conditionalFormatting></x14:conditionalFormattings><x14:sparklineGroups><x14:sparkline><xm:f>Data!B2</xm:f><xm:sqref>F2</xm:sqref></x14:sparkline></x14:sparklineGroups></ext></extLst>"#;
        let mut outcome = Outcome::default();
        let mut rewriter = EditRewriter {
            ctx: &ctx,
            outcome: &mut outcome,
        };
        let carrier = Carrier {
            part: String::new(),
            sheet: None,
            kind: CarrierKind::Sheet,
        };
        let (text, _) = rewrite_carrier_formulas(part, &carrier, Some("Data"), &mut rewriter);
        let text = rewrite_sparkline_sqrefs(&text, "Data", &ctx, &mut outcome, "")
            .expect("a closed sparkline group");
        assert!(text.contains("<xm:sqref>A2:A3</xm:sqref>"), "{text}");
        assert!(text.contains("<xm:f>Data!B3</xm:f>"), "{text}");
        assert!(text.contains("<xm:sqref>F3</xm:sqref>"), "{text}");
    }

    #[test]
    fn extended_rule_formulas_and_sparklines_match_alternate_namespace_prefixes() {
        let order = order(&["Data"]);
        let ctx = Ctx {
            order: &order,
            edit: &Edit::Shift {
                sheet: "Data",
                axis: ROW,
                at: 2,
                delta: 1,
            },
        };
        let part = r#"<worksheet xmlns:xf="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xq="http://schemas.microsoft.com/office/excel/2006/main"><extLst><ext uri="x"><xf:conditionalFormattings><xf:conditionalFormatting><xf:cfRule><xq:f>Data!B2</xq:f></xf:cfRule><xq:sqref>A2:A3</xq:sqref></xf:conditionalFormatting></xf:conditionalFormattings><xf:sparklineGroups><xf:sparkline><xq:f>Data!B2</xq:f><xq:sqref>F2</xq:sqref></xf:sparkline></xf:sparklineGroups></ext></extLst></worksheet>"#;
        let mut outcome = Outcome::default();
        let mut rewriter = EditRewriter {
            ctx: &ctx,
            outcome: &mut outcome,
        };
        let carrier = Carrier {
            part: String::new(),
            sheet: None,
            kind: CarrierKind::Sheet,
        };
        let (text, _) = rewrite_carrier_formulas(part, &carrier, Some("Data"), &mut rewriter);
        let text = rewrite_sparkline_sqrefs(&text, "Data", &ctx, &mut outcome, "")
            .expect("a closed sparkline group");
        assert!(text.contains("<xq:f>Data!B3</xq:f>"), "{text}");
        assert!(text.contains("<xq:sqref>F3</xq:sqref>"), "{text}");
    }

    #[test]
    fn a_sparkline_source_error_is_reported_as_a_sparkline() {
        let order = order(&["Data"]);
        let ctx = Ctx {
            order: &order,
            edit: &Edit::Shift {
                sheet: "Data",
                axis: ROW,
                at: 2,
                delta: -1,
            },
        };
        let part = r"<x14:conditionalFormattings><x14:conditionalFormatting><x14:cfRule><xm:f>Data!B2</xm:f></x14:cfRule><xm:sqref>A2:A3</xm:sqref></x14:conditionalFormatting></x14:conditionalFormattings><x14:sparklineGroups><x14:sparkline><xm:f>Data!B2</xm:f><xm:sqref>F2</xm:sqref></x14:sparkline></x14:sparklineGroups>";
        let mut outcome = Outcome::default();
        let mut rewriter = EditRewriter {
            ctx: &ctx,
            outcome: &mut outcome,
        };
        let carrier = Carrier {
            part: String::new(),
            sheet: None,
            kind: CarrierKind::Sheet,
        };
        let (text, report) = rewrite_carrier_formulas(part, &carrier, Some("Data"), &mut rewriter);
        assert!(report.kinds.rule_formulas);
        assert!(report.kinds.sparklines);
        assert!(text.contains("<x14:cfRule><xm:f>#REF!</xm:f>"), "{text}");
        assert!(text.contains("<x14:sparkline><xm:f>#REF!</xm:f>"), "{text}");
    }

    #[test]
    fn an_unclosed_sparkline_group_is_refused() {
        let order = order(&["Data"]);
        let ctx = Ctx {
            order: &order,
            edit: &Edit::Shift {
                sheet: "Data",
                axis: ROW,
                at: 2,
                delta: -1,
            },
        };
        let part = "<x14:sparklineGroups><x14:sparkline><xm:f>Data!B2</xm:f>";
        let mut outcome = Outcome::default();
        let mut rewriter = EditRewriter {
            ctx: &ctx,
            outcome: &mut outcome,
        };
        let carrier = Carrier {
            part: String::new(),
            sheet: None,
            kind: CarrierKind::Sheet,
        };
        let (text, _) = rewrite_carrier_formulas(part, &carrier, Some("Data"), &mut rewriter);
        assert!(rewrite_sparkline_sqrefs(&text, "Data", &ctx, &mut outcome, "").is_err());
    }

    #[test]
    fn a_deleted_sheets_orphan_pivot_table_location_becomes_ref() {
        let order: Vec<String> = Vec::new();
        let ctx = Ctx {
            order: &order,
            edit: &Edit::DeleteSheet { sheet: "Data" },
        };
        let mut outcome = Outcome::default();
        let rewriter = EditRewriter {
            ctx: &ctx,
            outcome: &mut outcome,
        };
        assert_eq!(
            CarrierRewriter::orphan_context(&rewriter, CarrierKind::PivotTable),
            Some("Data")
        );
        let part = r#"<pivotTableDefinition><location ref="A1:B2"/></pivotTableDefinition>"#;
        let rewritten = rewrite_pivot_table_text(part, "Data", &ctx, &mut outcome);
        assert!(outcome.kinds.pivot_tables);
        assert!(
            rewritten.contains(r##"<location ref="#REF!"/>"##),
            "{rewritten}"
        );
    }

    #[test]
    fn a_deleted_sheets_pivot_source_loses_its_sheet_name() {
        let order = order(&["Data"]);
        let ctx = Ctx {
            order: &order,
            edit: &Edit::DeleteSheet { sheet: "Data" },
        };
        let mut outcome = Outcome::default();
        let part = r#"<pivotCacheDefinition><cacheSource type="worksheet"><worksheetSource ref="A1:B2" sheet="Data"/></cacheSource></pivotCacheDefinition>"#;
        let rewritten = rewrite_pivot_cache_text(part, &ctx, &mut outcome);
        assert!(outcome.kinds.pivot_cache);
        assert!(
            rewritten.contains(r##"<worksheetSource ref="#REF!"/>"##),
            "{rewritten}"
        );
        let mut outcome = Outcome::default();
        let part = r##"<pivotCacheDefinition><cacheSource type="worksheet"><worksheetSource ref="#REF!" sheet="Data"/></cacheSource></pivotCacheDefinition>"##;
        let rewritten = rewrite_pivot_cache_text(part, &ctx, &mut outcome);
        assert!(!outcome.kinds.pivot_cache);
        assert!(
            rewritten.contains(r##"<worksheetSource ref="#REF!"/>"##),
            "{rewritten}"
        );
        let mut outcome = Outcome::default();
        let part = r##"<pivotCacheDefinition><cacheSource type="worksheet"><worksheetSource ref="#ref!" sheet="Data"/></cacheSource></pivotCacheDefinition>"##;
        let rewritten = rewrite_pivot_cache_text(part, &ctx, &mut outcome);
        assert!(!outcome.kinds.pivot_cache);
        assert!(
            rewritten.contains(r##"<worksheetSource ref="#ref!"/>"##),
            "{rewritten}"
        );
        let mut outcome = Outcome::default();
        let part = r#"<pivotCacheDefinition><cacheSource type="worksheet"><worksheetSource ref=" #REF! " sheet="Data"/></cacheSource></pivotCacheDefinition>"#;
        let rewritten = rewrite_pivot_cache_text(part, &ctx, &mut outcome);
        assert!(!outcome.kinds.pivot_cache);
        assert!(
            rewritten.contains(r#"<worksheetSource ref=" #REF! "/>"#),
            "{rewritten}"
        );
        let mut outcome = Outcome::default();
        let part = r#"<pivotCacheDefinition><cacheSource type="worksheet"><worksheetSource name="Table1" sheet="Data"/></cacheSource></pivotCacheDefinition>"#;
        let rewritten = rewrite_pivot_cache_text(part, &ctx, &mut outcome);
        assert!(!outcome.kinds.pivot_cache);
        assert!(
            rewritten.contains(r#"<worksheetSource name="Table1"/>"#),
            "{rewritten}"
        );
    }

    #[test]
    fn deleting_a_table_column_removes_its_table_column_entry() {
        let order = order(&["Data"]);
        let ctx = Ctx {
            order: &order,
            edit: &Edit::Shift {
                sheet: "Data",
                axis: COLUMN,
                at: 2,
                delta: -1,
            },
        };
        let mut outcome = Outcome::default();
        let part = r#"<table id="1" name="Table1" displayName="Table1" ref="A2:B3"><autoFilter ref="A2:B3"/><tableColumns count="2"><tableColumn id="1" name="Alpha"/><tableColumn id="2" name="Value"/></tableColumns></table>"#;
        let rewritten =
            rewrite_table_ranges(part, "Data", &ctx, &mut outcome, "").expect("a table rewrite");
        assert!(rewritten.contains(r#"ref="A2:A3""#), "{rewritten}");
        assert!(
            rewritten.contains(
                r#"<tableColumns count="1"><tableColumn id="1" name="Alpha"/></tableColumns>"#
            ),
            "{rewritten}"
        );
    }

    #[test]
    fn an_unclosed_table_filter_or_column_list_is_refused() {
        let order = order(&["Data"]);
        let ctx = Ctx {
            order: &order,
            edit: &Edit::Shift {
                sheet: "Data",
                axis: COLUMN,
                at: 2,
                delta: -1,
            },
        };
        for part in [
            r#"<table id="1" name="Table1" ref="A2:B3"><autoFilter ref="A2:B3"><tableColumns count="2"><tableColumn id="1" name="A"/><tableColumn id="2" name="B"/></tableColumns></table>"#,
            r#"<table id="1" name="Table1" ref="A2:B3"><tableColumns count="2"><tableColumn id="1" name="A"/><tableColumn id="2" name="B"/></table>"#,
        ] {
            let mut outcome = Outcome::default();
            assert!(rewrite_table_ranges(part, "Data", &ctx, &mut outcome, "").is_err());
        }
    }

    #[test]
    fn inserting_a_table_column_adds_its_table_column_entry() {
        let order = order(&["Data"]);
        let part = r#"<table id="1" name="Table1" displayName="Table1" ref="A2:B3"><autoFilter ref="A2:B3"/><tableColumns count="2"><tableColumn id="1" name="Alpha"/><tableColumn id="2" name="Value"/></tableColumns></table>"#;
        let ctx = Ctx {
            order: &order,
            edit: &Edit::Shift {
                sheet: "Data",
                axis: COLUMN,
                at: 2,
                delta: 1,
            },
        };
        let mut outcome = Outcome::default();
        let rewritten =
            rewrite_table_ranges(part, "Data", &ctx, &mut outcome, "").expect("a table rewrite");
        assert!(
            rewritten.contains(r#"ref="A2:C3"><autoFilter ref="A2:C3""#),
            "{rewritten}"
        );
        assert!(
            rewritten.contains(
                r#"<tableColumns count="3"><tableColumn id="1" name="Alpha"/><tableColumn id="3" name="Column1"/><tableColumn id="2" name="Value"/></tableColumns>"#
            ),
            "{rewritten}"
        );
        let ctx = Ctx {
            order: &order,
            edit: &Edit::Shift {
                sheet: "Data",
                axis: COLUMN,
                at: 1,
                delta: 1,
            },
        };
        let rewritten =
            rewrite_table_ranges(part, "Data", &ctx, &mut outcome, "").expect("a table rewrite");
        assert!(rewritten.contains(r#"ref="B2:C3""#), "{rewritten}");
        assert!(
            rewritten.contains(
                r#"<tableColumns count="2"><tableColumn id="1" name="Alpha"/><tableColumn id="2" name="Value"/></tableColumns>"#
            ),
            "{rewritten}"
        );
        let self_closing = r#"<table id="1" ref="A2:B3"><tableColumns count="2"/></table>"#;
        let ctx = Ctx {
            order: &order,
            edit: &Edit::Shift {
                sheet: "Data",
                axis: COLUMN,
                at: 2,
                delta: 1,
            },
        };
        let rewritten = rewrite_table_ranges(self_closing, "Data", &ctx, &mut outcome, "")
            .expect("a table rewrite");
        assert!(
            rewritten.contains(r#"<tableColumns count="2"/>"#),
            "{rewritten}"
        );
        let taken = r#"<table id="1" ref="A2:B3"><tableColumns count="2"><tableColumn id="1" name="Column1"/><tableColumn id="2" name="Value"/></tableColumns></table>"#;
        let rewritten =
            rewrite_table_ranges(taken, "Data", &ctx, &mut outcome, "").expect("a table rewrite");
        assert!(rewritten.contains(r#"name="Column2""#), "{rewritten}");
        let spaced = r#"<table id="1" ref="A2:C3"><tableColumns count="1"><tableColumn id="1" name="Alpha"/></tableColumns ></table>"#;
        let rewritten =
            rewrite_table_ranges(spaced, "Data", &ctx, &mut outcome, "").expect("a table rewrite");
        assert!(
            rewritten.contains(
                r#"<tableColumns count="2"><tableColumn id="1" name="Alpha"/><tableColumn id="2" name="Column1"/></tableColumns >"#
            ),
            "{rewritten}"
        );
        let saturated = r#"<table id="1" ref="A2:B3"><tableColumns count="2"><tableColumn id="18446744073709551615" name="Alpha"/><tableColumn id="1" name="Value"/></tableColumns></table>"#;
        let rewritten = rewrite_table_ranges(saturated, "Data", &ctx, &mut outcome, "")
            .expect("a table rewrite");
        assert!(
            rewritten.contains(r#"<tableColumn id="2" name="Column1"/>"#),
            "{rewritten}"
        );
    }

    #[test]
    fn a_table_attribute_holding_a_greater_than_does_not_hide_its_range() {
        let order = order(&["Data"]);
        let ctx = Ctx {
            order: &order,
            edit: &Edit::Shift {
                sheet: "Data",
                axis: COLUMN,
                at: 2,
                delta: 1,
            },
        };
        let mut outcome = Outcome::default();
        let part = r#"<table id="1" note="a > b" ref="A2:B3"><autoFilter note="x > y" ref="A2:B3"/><tableColumns count="2"><tableColumn id="1" name="Alpha"/><tableColumn id="2" name="Value"/></tableColumns></table>"#;
        let rewritten =
            rewrite_table_ranges(part, "Data", &ctx, &mut outcome, "").expect("a table rewrite");
        assert!(
            rewritten.contains(r#"note="a > b" ref="A2:C3""#),
            "{rewritten}"
        );
        assert!(
            rewritten.contains(r#"<autoFilter note="x > y" ref="A2:C3""#),
            "{rewritten}"
        );
        assert!(
            rewritten.contains(r#"<tableColumns count="3">"#),
            "{rewritten}"
        );
    }

    #[test]
    fn an_existing_ref_error_is_not_reported() {
        for part in [
            r##"<table ref="#REF!"/>"##,
            r##"<table ref="#ref!"/>"##,
            r#"<table ref=" #REF! "/>"#,
            r#"<table ref="&#35;REF!"/>"#,
        ] {
            let mut vanished = false;
            let text = error_range_attribute(part, "table", "ref", &mut vanished);
            assert!(!vanished);
            assert_eq!(text, part);
        }
    }

    #[test]
    fn a_shared_carrier_is_rewritten_once_for_the_edited_sheet() {
        let carriers = vec![
            Carrier {
                part: "xl/drawings/drawing1.xml".to_string(),
                sheet: Some(0),
                kind: CarrierKind::Drawing,
            },
            Carrier {
                part: "xl/drawings/drawing1.xml".to_string(),
                sheet: Some(1),
                kind: CarrierKind::Drawing,
            },
        ];
        let unique = unique_carriers(carriers, Some(1));
        assert_eq!(unique.len(), 1);
        assert_eq!(unique[0].sheet, Some(1));
    }

    #[test]
    fn percent_encoded_hyperlink_targets_are_rewritten_preserving_their_spelling() {
        let order = order(&["My Data", "Other"]);
        let ctx = Ctx {
            order: &order,
            edit: &Edit::Rename {
                from: "My Data",
                to: "New Data",
            },
        };
        let rels = r##"<Relationships><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="#My%20Data!A2"/></Relationships>"##;
        let (text, found) = rewrite_hyperlink_targets(rels, |fragment| {
            let moved = rewrite_formula(fragment, None, &ctx, &mut FormulaReport::default());
            let hit = moved != fragment;
            (moved, hit)
        });
        assert!(found);
        assert!(
            text.contains("Target=\"#&apos;New Data&apos;!A2\""),
            "{text}"
        );
        let with_greater = r##"<Relationships><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="#My%20Data!A2" Note="a > b"/></Relationships>"##;
        let (text, found) = rewrite_hyperlink_targets(with_greater, |fragment| {
            let moved = rewrite_formula(fragment, None, &ctx, &mut FormulaReport::default());
            let hit = moved != fragment;
            (moved, hit)
        });
        assert!(found);
        assert!(
            text.contains("Target=\"#&apos;New Data&apos;!A2\""),
            "{text}"
        );
        assert!(text.contains("Note=\"a > b\""), "{text}");
        let literal = r##"<Relationships><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="#'My Data'!A2"/></Relationships>"##;
        let (text, found) = rewrite_hyperlink_targets(literal, |fragment| {
            let moved = rewrite_formula(fragment, None, &ctx, &mut FormulaReport::default());
            let hit = moved != fragment;
            (moved, hit)
        });
        assert!(found);
        assert!(
            text.contains("Target=\"#&apos;New Data&apos;!A2\""),
            "{text}"
        );
        let shifted = Ctx {
            order: &order,
            edit: &Edit::Shift {
                sheet: "My Data",
                axis: ROW,
                at: 2,
                delta: 1,
            },
        };
        let (text, found) = rewrite_hyperlink_targets(rels, |fragment| {
            let moved = rewrite_formula(fragment, None, &shifted, &mut FormulaReport::default());
            let hit = moved != fragment;
            (moved, hit)
        });
        assert!(found);
        assert!(text.contains("Target=\"#My%20Data!A3\""), "{text}");
        let literal = r##"<Relationships><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="#'100% Done'!A1"/></Relationships>"##;
        let percent = Ctx {
            order: &order,
            edit: &Edit::Rename {
                from: "100% Done",
                to: "Done",
            },
        };
        let (text, found) = rewrite_hyperlink_targets(literal, |fragment| {
            let moved = rewrite_formula(fragment, None, &percent, &mut FormulaReport::default());
            let hit = moved != fragment;
            (moved, hit)
        });
        assert!(found);
        assert!(text.contains("Target=\"#&apos;Done&apos;!A1\""), "{text}");
    }

    #[test]
    fn shared_formula_text_moves_with_its_range_and_rewrites_when_the_range_stays() {
        let order = order(&["Data"]);
        let sheet = r#"<sheetData><row r="1"><c r="D1"><f t="shared" ref="D1:D2" si="0">B3+1</f></c></row><row r="2"><c r="D2"><f t="shared" si="0"/></c></row></sheetData>"#;
        let ctx = Ctx {
            order: &order,
            edit: &Edit::Shift {
                sheet: "Data",
                axis: ROW,
                at: 3,
                delta: 1,
            },
        };
        let rewritten = rewrite_cell_formulas(sheet, "Data", &ctx, &mut Outcome::default());
        assert!(rewritten.contains(">B4+1</f>"), "{rewritten}");
        let moved = r#"<sheetData><row r="1"><c r="D1"><f t="shared" ref="D1:D2" si="0">B3+1</f></c></row></sheetData>"#;
        let ctx = Ctx {
            order: &order,
            edit: &Edit::Shift {
                sheet: "Data",
                axis: ROW,
                at: 1,
                delta: 1,
            },
        };
        let rewritten = rewrite_cell_formulas(moved, "Data", &ctx, &mut Outcome::default());
        assert!(rewritten.contains("ref=\"D2:D3\""), "{rewritten}");
        assert!(rewritten.contains(">B3+1</f>"), "{rewritten}");
    }

    #[test]
    fn a_hyperlink_location_is_rewritten_as_formula_text() {
        let order = order(&["Data"]);
        let ctx = Ctx {
            order: &order,
            edit: &Edit::Shift {
                sheet: "Data",
                axis: ROW,
                at: 2,
                delta: 1,
            },
        };
        let part =
            r#"<hyperlinks><hyperlink ref="A1" location="Data!A2" display="X"/></hyperlinks>"#;
        let (text, hit) = rewrite_hyperlink_location_bodies(part, |decoded| {
            let moved = rewrite_formula(decoded, Some("Data"), &ctx, &mut FormulaReport::default());
            (moved, false)
        });
        assert_eq!(
            text,
            r#"<hyperlinks><hyperlink ref="A1" location="Data!A3" display="X"/></hyperlinks>"#
        );
        assert!(!hit);
        let part =
            r#"<hyperlinks><hyperlink ref="A1" location="&apos;My Sheet&apos;!A2"/></hyperlinks>"#;
        let (text, _) = rewrite_hyperlink_location_bodies(part, |decoded| {
            let moved = rewrite_formula(
                decoded,
                Some("My Sheet"),
                &ctx,
                &mut FormulaReport::default(),
            );
            (moved, false)
        });
        assert_eq!(
            text,
            r#"<hyperlinks><hyperlink ref="A1" location="&apos;My Sheet&apos;!A2"/></hyperlinks>"#
        );
    }

    #[test]
    fn a_table_filter_column_follows_a_column_shift() {
        let order = order(&["Data"]);
        let part = r#"<table id="1" name="Table1" displayName="Table1" ref="A2:C4"><autoFilter ref="A2:C4"><filterColumn colId="1"><filters><filter val="x"/></filters></filterColumn></autoFilter><tableColumns count="3"><tableColumn id="1" name="A"/><tableColumn id="2" name="B"/><tableColumn id="3" name="C"/></tableColumns></table>"#;
        let insert = Ctx {
            order: &order,
            edit: &Edit::Shift {
                sheet: "Data",
                axis: COLUMN,
                at: 2,
                delta: 1,
            },
        };
        let mut outcome = Outcome::default();
        let rewritten =
            rewrite_table_ranges(part, "Data", &insert, &mut outcome, "").expect("a table rewrite");
        assert!(
            rewritten.contains(r#"<autoFilter ref="A2:D4"><filterColumn colId="2">"#),
            "{rewritten}"
        );
        let delete = Ctx {
            order: &order,
            edit: &Edit::Shift {
                sheet: "Data",
                axis: COLUMN,
                at: 2,
                delta: -1,
            },
        };
        let mut outcome = Outcome::default();
        let rewritten =
            rewrite_table_ranges(part, "Data", &delete, &mut outcome, "").expect("a table rewrite");
        assert!(
            rewritten.contains(r#"<autoFilter ref="A2:B4">"#),
            "{rewritten}"
        );
        assert!(!rewritten.contains("filterColumn"), "{rewritten}");
    }
}
