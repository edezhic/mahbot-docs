//! Excel number formats: a stored numeric value rendered the way Excel would display
//! it, or `None` when the format cannot be reproduced — a sheet cell's value and a
//! chart cache's value alike, so one number is shown one way.
//!
//! The General format is not this module's: a value with no format of its own is shown by
//! [`crate::number::general`], the crate's one statement of Excel's fifteen-significant-digit
//! display, which the formula half and both reading halves share. [`display`] declines a General
//! code rather than reproducing it, so the two cannot disagree; [`general_or_display`] is the one
//! call that chooses between them for a computed value.
//!
//! # Invariants
//!
//! - **Never panics.** The format code, the placeholders and fractional-second digits a
//!   section names, the denominator a fraction searches, the scaled integer its display may
//!   need and the serial domain are all bounded before they are used.
//! - **Never silently wrong.** An unimplemented format, a value outside the format's
//!   domain, a scaled value with no exact display, a format no section of which serves
//!   the value, and a section that shows nothing or would have to carry the value's own
//!   sign all come back as `None` — which the caller turns into the stored value, marked
//!   as stored, never an empty or invented rendering.
//! - **The shown value is the one Excel displays.** Excel works with 15 significant
//!   decimal digits, so `1.005` under `0.00` shows `1.01` although the double holding it
//!   is a hair below the tie; [`scaled_magnitude`] canonicalises before rounding
//!   half-away-from-zero.
//! - **A section serves a value by Excel's own rule.** Sections carrying a comparison
//!   make a conditional format: the first two sections' conditions are tested in order
//!   and the holder serves the value — as a magnitude when the condition names the
//!   negative side (`[<0]0.0;0.00` shows -1 as `1.0`), else keeping its own minus
//!   (`[>=1]0;0` shows -2 as `-2`). A value no condition serves falls to the section
//!   Excel keeps for it (the second of two, the third of more), where the minus is
//!   dropped only for a format that has a section of its own for the negative side.
//!   Otherwise sections stand for positive;negative;zero;text, the negative one carrying
//!   its own sign, and a lone section shows the minus for a value that did not round
//!   away to nothing. A value no section serves is declined.
//! - **A code is read as Excel reads it.** Digits go where the section puts them, with
//!   the literals it stands between (`000-00-0000`), and a currency symbol or `%` prints
//!   where it stands; what shows nothing of its own (a colour, a condition, a bare
//!   locale, a `*` fill) leaves nothing behind. A fraction is laid out as Excel lays one
//!   out — the whole part, then the closest numerator and denominator the denominator's
//!   own placeholders hold (`# ?/?` shows 1.5 as `1 1/2`) — while a text placeholder, an
//!   unknown localized format word, a misplaced decimal point, a digit the layout has no
//!   place for or a place the digits do not fill are declined rather than guessed at. A
//!   section naming a fractional part keeps the point even with no digit behind it
//!   (`#.#####` shows 1 as `1.`).

use std::cmp::Ordering;
use std::fmt::Write as _;

/// Excel's own limit: a longer code is not a format the application could store.
fn max_format_length() -> usize {
    crate::vocabulary::vocabulary()
        .limits
        .number_format_code_max
}

/// Past this a section stops being one this reader reproduces.
fn max_placeholders() -> usize {
    crate::vocabulary::vocabulary()
        .limits
        .number_format_placeholders_max
}

/// Excel writes at most three (a millisecond).
fn max_sub_second_digits() -> usize {
    crate::vocabulary::vocabulary()
        .limits
        .number_format_sub_second_digits_max
}

/// Far past anything Excel displays, but still a value whose days, seconds and hours
/// have an exact integer form.
const VALUE_LIMIT: f64 = 1e9;

/// One per sign and one for text, Excel's own limit.
fn max_sections() -> usize {
    crate::vocabulary::vocabulary()
        .limits
        .number_format_sections_max
}

/// The serial of 9999-12-31 in the 1900 system: the last day Excel's calendar holds, and the bound a
/// computed date is held to as well.
pub(crate) const SERIAL_LIMIT: i64 = 2_958_465;

/// The same last day in the 1904 system, whose day 0 is four years later.
const SERIAL_LIMIT_1904: i64 = SERIAL_LIMIT - 1_462;
/// So a value without a plausible display is declined rather than rendered into a
/// three-hundred-digit line.
const MAX_SCALED: i128 = 10_i128.pow(30);

/// `None` when the id has no ECMA-376/POI builtin meaning.
const fn builtin(id: u32) -> Option<&'static str> {
    Some(match id {
        0 => "General",
        1 => "0",
        2 => "0.00",
        3 => "#,##0",
        4 => "#,##0.00",
        5 => "\"$\"#,##0_);(\"$\"#,##0)",
        6 => "\"$\"#,##0_);[Red](\"$\"#,##0)",
        7 => "\"$\"#,##0.00_);(\"$\"#,##0.00)",
        8 => "\"$\"#,##0.00_);[Red](\"$\"#,##0.00)",
        9 => "0%",
        10 => "0.00%",
        11 => "0.00E+00",
        12 => "# ?/?",
        13 => "# ??/??",
        14 => "mm-dd-yy",
        15 => "d-mmm-yy",
        16 => "d-mmm",
        17 => "mmm-yy",
        18 => "h:mm AM/PM",
        19 => "h:mm:ss AM/PM",
        20 => "h:mm",
        21 => "h:mm:ss",
        22 => "m/d/yy h:mm",
        37 => "#,##0_);(#,##0)",
        38 => "#,##0_);[Red](#,##0)",
        39 => "#,##0.00_);(#,##0.00)",
        40 => "#,##0.00_);[Red](#,##0.00)",
        41 => "_(* #,##0_);_(* (#,##0);_(* \"-\"_);_(@_)",
        42 => "_(\"$\"* #,##0_);_(\"$\"* (#,##0);_(\"$\"* \"-\"_);_(@_)",
        43 => "_(* #,##0.00_);_(* (#,##0.00);_(* \"-\"??_);_(@_)",
        44 => "_(\"$\"* #,##0.00_);_(\"$\"* (#,##0.00);_(\"$\"* \"-\"??_);_(@_)",
        45 => "mm:ss",
        46 => "[h]:mm:ss",
        47 => "mm:ss.0",
        48 => "##0.0E+0",
        49 => "@",
        _ => return None,
    })
}

/// The ECMA-376 built-in id whose code is `code`, when one has it.
pub(crate) fn builtin_id(code: &str) -> Option<u32> {
    (0..=49).find(|id| builtin(*id) == Some(code))
}

/// The ECMA-376 built-in format code for `id`, when the id has one.
pub(crate) fn builtin_code(id: u32) -> Option<&'static str> {
    builtin(id)
}

/// The format `id` and `code` resolve to: a non-empty declared code wins over the built-in
/// meaning of `id`, while an empty declared code names no format this reader can show.
fn resolved_format(id: u32, code: Option<&str>) -> Option<&str> {
    match code {
        Some("") => None,
        Some(code) => Some(code),
        None => builtin(id),
    }
}

/// The tokens of the section `value` selects under `id` and `code`, and whether the section leaves
/// the value's sign to this reader.
fn resolved_tokens(id: u32, code: Option<&str>, value: f64) -> Option<(Vec<Tok>, bool)> {
    let format = resolved_format(id, code)?;
    if format.len() > max_format_length() {
        return None;
    }
    let sections = split_sections(format)?;
    let Selection { body, signed } = select_section(&sections, value)?;
    if body.trim().is_empty() {
        return None;
    }
    Some((tokenize(body), signed))
}

/// Whether a cell shows its stored text: the format its `id` and `code` resolve to is `General`.
#[must_use]
pub(crate) fn is_general(id: u32, code: Option<&str>) -> bool {
    resolved_format(id, code).is_some_and(is_general_code)
}

/// `General` under the directives a workbook wraps it in (`[DBNum1][$-804]General`),
/// the padding it carries and its repetition across sections (`General;General`).
fn is_general_code(code: &str) -> bool {
    split_sections(code).map_or_else(
        || general_section(code),
        |sections| sections.iter().all(|section| general_section(section)),
    )
}

/// The body does not depend on the value its condition is read against.
fn general_section(section: &str) -> bool {
    split_section(section, 0.0)
        .0
        .trim()
        .eq_ignore_ascii_case("General")
}

/// `None` when this reader has no display for it: an unparseable or unsupported
/// format, a value outside the format's domain, no serving section, a section showing
/// nothing or one that would have to carry the value's sign. `General` is never asked
/// here — its display is the value's own stored text, so the caller shows that text
/// itself ([`is_general`]).
#[must_use]
pub(crate) fn display(value: f64, id: u32, code: Option<&str>, date1904: bool) -> Option<String> {
    if !value.is_finite() {
        return None;
    }
    let (tokens, signed) = resolved_tokens(id, code, value)?;
    let rendered = if is_date(&tokens) {
        render_date(value, date1904, &tokens)?
    } else {
        let Rendered { text, shows_number } = render_number(value.abs(), &tokens)?;
        // A section with no digit placeholder shows the format's own text. For a negative
        // value whose sign is this reader's to write, that sign has no place, so the
        // format is declined rather than shown with the sign dropped.
        if signed && value < 0.0 && !tokens.iter().any(|tok| matches!(tok, Tok::Digit(_))) {
            return None;
        }
        // The minus is the reader's only where the section writes none of its own, and
        // only for a value that did not round away: Excel shows `0` for -0.4 under `0`.
        if signed && value < 0.0 && shows_number && !text.starts_with('-') {
            format!("-{text}")
        } else {
            text
        }
    };
    let rendered = rendered.trim();
    if rendered.is_empty() {
        return None;
    }
    Some(rendered.to_owned())
}

/// A computed number as the cell that holds it shows it: General's display
/// ([`crate::number::general`]) when the format is General or none can be read, and [`display`]'s
/// otherwise.
///
/// This is the one place that decision is made: the reading and the page both show a computed number
/// through here, so a value cannot be displayed one way in the text and another way on the page. A
/// format this reader cannot reproduce answers `None`, and each caller falls back its own way — the
/// reading to the file's stored text under its mark, the renderer to General.
#[must_use]
pub(crate) fn general_or_display(
    value: f64,
    id: u32,
    code: Option<&str>,
    date1904: bool,
) -> Option<String> {
    if is_general(id, code) {
        return Some(crate::number::general(value));
    }
    display(value, id, code, date1904)
}

/// A stored number as the reading states it: the number the value is, and the display beside it
/// only when the display says something the number does not. A General number, or a format that
/// spells the number plainly, answers the number alone; a percentage, a currency, a date or any
/// other display answers both. `None` when the format cannot be reproduced, as [`display`].
#[must_use]
pub(crate) fn stated(value: f64, id: u32, code: Option<&str>, date1904: bool) -> Option<Stated> {
    let number = crate::number::general(value);
    let display = general_or_display(value, id, code, date1904)?;
    let plain = display == number || is_plain_number_display(&display, &number);
    Some(Stated {
        number,
        display: (!plain).then_some(display),
    })
}

/// Whether `display` writes `number` as a plain decimal — digits, an optional sign, decimal point
/// and grouping commas — so the display says nothing the stored number does not.
fn is_plain_number_display(display: &str, number: &str) -> bool {
    let mut cleaned = String::with_capacity(display.len());
    for ch in display.trim().chars() {
        match ch {
            '0'..='9' | '+' | '-' | '.' => cleaned.push(ch),
            ',' => {}
            _ => return false,
        }
    }
    if cleaned.starts_with('+') {
        cleaned.remove(0);
    }
    if let Some(dot) = cleaned.find('.') {
        while cleaned.ends_with('0') && cleaned.len() > dot + 1 {
            cleaned.pop();
        }
        if cleaned.ends_with('.') {
            cleaned.pop();
        }
    }
    cleaned == number
}

/// One stored number as the reading states it: the number itself and, when the format shows
/// something the number does not, the display beside it.
pub(crate) struct Stated {
    pub(crate) number: String,
    pub(crate) display: Option<String>,
}

/// Whether the format `id` and `code` resolve to is a date or time format, so a category or
/// x-value the document states as a date is shown as that date rather than as its serial number.
#[must_use]
pub(crate) fn is_date_format(id: u32, code: Option<&str>) -> bool {
    resolved_tokens(id, code, 0.0).is_some_and(|(tokens, _)| is_date(&tokens))
}

/// One date unit at the width its run states: a run of two pads to two digits, a run of one does not.
fn push_unit(out: &mut String, value: i64, run: usize) {
    if run >= 2 {
        let _ = write!(out, "{value:02}");
    } else {
        let _ = write!(out, "{value}");
    }
}

/// Split on top-level `;`; `None` beyond four sections. A `;` inside `"..."`, escaped
/// by `\`, or inside `[...]` never splits.
fn split_sections(format: &str) -> Option<Vec<&str>> {
    let bytes = format.as_bytes();
    let mut sections = Vec::new();
    let mut start = 0usize;
    let mut index = 0usize;
    while index < bytes.len() {
        match bytes[index] {
            b'"' => {
                index += 1;
                while index < bytes.len() && bytes[index] != b'"' {
                    index += 1;
                }
                index += 1;
            }
            b'\\' => index += 2,
            b'[' => {
                index += 1;
                while index < bytes.len() && bytes[index] != b']' {
                    index += 1;
                }
                index += 1;
            }
            b';' => {
                sections.push(&format[start..index]);
                if sections.len() == max_sections() {
                    return None;
                }
                index += 1;
                start = index;
            }
            _ => index += 1,
        }
    }
    sections.push(&format[start..]);
    Some(sections)
}

/// The section `value` renders with, and whether the minus it shows is the reader's
/// to write (the rule is in the module's invariants).
struct Selection<'a> {
    body: &'a str,
    /// A lone section for every value shows it; a conditional format shows it unless
    /// its condition serves the value through a section written to display a negative
    /// side. A sign-ordered format's negative section carries its own sign.
    signed: bool,
}

/// For a conditional format the one Excel's rule serves ([`conditional_section`]),
/// otherwise the one its sign names. `None` when no section serves the value.
fn select_section<'a>(sections: &[&'a str], value: f64) -> Option<Selection<'a>> {
    // One walk reads each section once for both questions: does the format compare,
    // and which section serves this value.
    let mut split: Vec<(&str, Option<Condition>)> = vec![("", None); sections.len()];
    for (slot, section) in split.iter_mut().zip(sections) {
        *slot = split_section(section, value);
    }
    let split = &split[..sections.len()];
    // Only the first two sections can carry a condition; one standing later is no part
    // of Excel's rule, so the format is read by sign.
    if split
        .iter()
        .take(2)
        .any(|(_, condition)| condition.is_some())
    {
        return conditional_section(split, value);
    }
    let position = sign_position(split.len(), value)?;
    Some(Selection {
        body: split[position].0,
        // A lone section stands for every value, so a negative one has no section of its
        // own to carry the minus.
        signed: split.len() == 1,
    })
}

/// The rule is the module's invariants; worked out here is its order — a first section
/// stating no condition, then the first two sections' conditions, then the section Excel
/// keeps for what none of them takes. `None` where no section serves the value.
fn conditional_section<'a>(
    split: &[(&'a str, Option<Condition>)],
    value: f64,
) -> Option<Selection<'a>> {
    // A one-section format draws every value through it; a two-section one repeats its
    // first for a zero value.
    let at = |index: usize| split.get(index).copied().unwrap_or(split[0]);
    let (first, second) = (at(0).1, at(1).1);
    if first.is_none() && value > 0.0 {
        return Some(Selection {
            body: at(0).0,
            signed: false,
        });
    }
    if let Some(held) = first.filter(|it| it.held) {
        return Some(Selection {
            body: at(0).0,
            signed: !held.names_the_negative(),
        });
    }
    if let Some(held) = second.filter(|it| it.held) {
        return Some(Selection {
            body: at(1).0,
            signed: !held.names_the_negative(),
        });
    }
    let (index, signed) = if second.is_none() && value < 0.0 {
        // The second section states no condition, so it is the format's own negative side.
        // Three or more sections carry such a side showing its own minus, and a zero
        // boundary named from above ([`Condition::covers_the_positive`]) leaves a
        // two-section one no positive side: either way the value goes through the second as
        // its magnitude (`[>=1]0;0;0.00` and `[>=-1]0;0` both show -2 as `2`). Otherwise it
        // keeps its own minus (`[>=1]0;0` shows -2 as `-2`).
        (
            1,
            !(split.len() >= 3 || first.is_some_and(Condition::covers_the_positive)),
        )
    } else if split.len() >= 3 {
        // A longer format's third section serves the value no condition takes, and shows
        // the value's own minus.
        (2, true)
    } else if value < 0.0 || split.len() == 1 {
        // Declined rather than shown against a condition that does not hold — which is also
        // what a format whose only section is gated comes to.
        return None;
    } else {
        // A positive value both conditions let past goes through the second section when
        // they do not compare (the negative side, the only one left), else through the
        // first — where a two-section format repeats its first for a zero value.
        (usize::from(!(first.is_some() && second.is_some())), false)
    };
    Some(Selection {
        body: at(index).0,
        signed,
    })
}

/// One section serves every value, two pick the second for a negative value, three or four
/// pick positive, negative and zero in order.
fn sign_position(count: usize, value: f64) -> Option<usize> {
    match count {
        1 => Some(0),
        2 => Some(usize::from(value < 0.0)),
        3 | 4 => Some(if value > 0.0 {
            0
        } else if value < 0.0 {
            1
        } else {
            2
        }),
        _ => None,
    }
}

/// A section split into the text it renders and the condition it is gated on
/// (`[>1000]0.0;[<=1000]0.00`), already evaluated for `value`. Every bracket in the run the
/// section leads with is read wherever it stands: a comparison is evaluated, a directive
/// printing nothing leaves the body, and a bracket that *is* a format element (`[h]`,
/// `[$€-407]`) begins it.
fn split_section(section: &str, value: f64) -> (&str, Option<Condition>) {
    let mut rest = section;
    let mut condition = None;
    let mut body = None;
    while let Some(inner) = rest.trim_start().strip_prefix('[') {
        let Some((bracket, after)) = inner.split_once(']') else {
            break;
        };
        if body.is_none()
            && (elapsed_unit(bracket).is_some() || !currency_symbol(bracket).is_empty())
        {
            body = Some(rest.trim_start());
        }
        if condition.is_none()
            && let Some(read) = condition_of(bracket, value)
        {
            condition = Some(read);
        }
        rest = after;
    }
    (body.unwrap_or(rest), condition)
}

/// Longest first, so a two-character operator is never read as one of its halves.
const CONDITIONS: [&str; 6] = ["<=", ">=", "<>", "<", ">", "="];

/// How Excel tests a value against it, and whether the test passed.
#[derive(Clone, Copy)]
struct Condition {
    operator: &'static str,
    threshold: f64,
    held: bool,
}

impl Condition {
    /// Whether the condition is Excel's way of naming the negative side — `[<0]`,
    /// `[<=-1]`, `[=-3]`: such a section displays a negative value, so Excel shows the
    /// magnitude through it and writes no minus.
    fn names_the_negative(self) -> bool {
        match self.operator {
            // Named from below, the negative side includes its own zero boundary; from
            // above, a zero boundary still names a positive range.
            "=" | "<=" => self.threshold < 0.0,
            "<" => self.threshold <= 0.0,
            _ => false,
        }
    }

    /// Whether it holds for every non-negative number — `[>-1]`, `[>=0]`. Such a format
    /// has no positive section of its own, so no minus can be written through one.
    fn covers_the_positive(self) -> bool {
        match self.operator {
            ">" => self.threshold < 0.0,
            ">=" => self.threshold <= 0.0,
            _ => false,
        }
    }
}

/// `None` when the run is not a comparison at all (a colour, a locale), which is what
/// tells a gated section from one the value's sign selects.
///
/// An operand that is not a number is a condition no value satisfies: the value falls to
/// another section or is declined and marked as stored.
fn condition_of(bracket: &str, value: f64) -> Option<Condition> {
    let (operator, operand) = CONDITIONS
        .iter()
        .find_map(|operator| bracket.strip_prefix(operator).map(|rest| (*operator, rest)))?;
    // Not a number, and no reading of it as a negative or a positive side either.
    let Some(threshold) = operand.trim().parse::<f64>().ok() else {
        return Some(Condition {
            operator,
            threshold: f64::NAN,
            held: false,
        });
    };
    // Excel compares the named serial with the exactness the stored value carries.
    let ordering = value.partial_cmp(&threshold);
    let held = match operator {
        "<" => ordering == Some(Ordering::Less),
        ">" => ordering == Some(Ordering::Greater),
        "<=" => matches!(ordering, Some(Ordering::Less | Ordering::Equal)),
        ">=" => matches!(ordering, Some(Ordering::Greater | Ordering::Equal)),
        "<>" => ordering != Some(Ordering::Equal),
        _ => ordering == Some(Ordering::Equal),
    };
    Some(Condition {
        operator,
        threshold,
        held,
    })
}

/// `m` is emitted as `Month` and reclassified as a minute by its neighbours; `Minute` is
/// only ever produced by an elapsed `[m]`.
#[derive(Clone, Copy)]
enum Unit {
    Year,
    Month,
    Day,
    Hour,
    Minute,
    Second,
    AmPm,
}

/// The runs the two markers state: `AM/PM` and the shorter `A/P`.
const AM_PM_RUN: usize = 5;
const A_P_RUN: usize = 3;

/// With the literal text a number format prints around its placeholders.
#[derive(Clone, Copy)]
enum Tok {
    /// Asked for by the format's author, printed as written.
    Lit(char),
    /// In a section with no placeholder it is as likely a format word this reader does
    /// not know as text the author meant to show.
    Raw(char),
    /// `0`, `#` or `?`.
    Digit(char),
    Dot,
    Comma,
    Percent,
    Slash,
    /// The unquoted `@`: a number cell has no text for it, so its section is declined.
    Text,
    /// A bracketed directive printing a symbol into the placeholders around it
    /// (`[$€-407]`); any other bracket contributes nothing to a number.
    Directive(char),
    /// A `*` jump: Excel pads the cell to its width with the next character — not
    /// reproducible in a line of text.
    Star,
    /// `E+`/`E-`/`e+`/`e-`.
    ExpSign(char),
    /// A date unit and the length of the run that states it (`yy` is a run of two), so a page can
    /// spell the unit at the width the document states.
    Date(Unit, usize),
    /// An elapsed `[h]`/`[m]`/`[s]`.
    Elapsed(Unit),
}

/// Quoted and escaped text is literal, `_x`/`*x` emit nothing, and a bracketed run emits
/// nothing unless it is an elapsed unit or a currency directive (`[$€-407]`, whose symbol
/// is printed). Conditions and colours carry no text.
fn tokenize(section: &str) -> Vec<Tok> {
    let chars: Vec<char> = section.chars().collect();
    let mut tokens = Vec::new();
    let mut index = 0usize;
    while index < chars.len() {
        let current = chars[index];
        match current {
            '"' => {
                index += 1;
                while index < chars.len() && chars[index] != '"' {
                    tokens.push(Tok::Lit(chars[index]));
                    index += 1;
                }
                index += 1;
            }
            '\\' => {
                if let Some(&escaped) = chars.get(index + 1) {
                    tokens.push(Tok::Lit(escaped));
                }
                index += 2;
            }
            '_' => index += 2,
            '*' => {
                tokens.push(Tok::Star);
                index += 2;
            }
            '[' => {
                let close = chars[index + 1..]
                    .iter()
                    .position(|&c| c == ']')
                    .map_or(chars.len(), |offset| index + 1 + offset);
                let inner: String = chars[index + 1..close].iter().collect();
                if let Some(unit) = elapsed_unit(&inner) {
                    tokens.push(Tok::Elapsed(unit));
                } else {
                    for symbol in currency_symbol(&inner).chars() {
                        tokens.push(Tok::Directive(symbol));
                    }
                }
                index = close + 1;
            }
            '0' | '#' | '?' => {
                tokens.push(Tok::Digit(current));
                index += 1;
            }
            '.' => {
                tokens.push(Tok::Dot);
                index += 1;
            }
            ',' => {
                tokens.push(Tok::Comma);
                index += 1;
            }
            '%' => {
                tokens.push(Tok::Percent);
                index += 1;
            }
            '/' => {
                tokens.push(Tok::Slash);
                index += 1;
            }
            '@' => {
                tokens.push(Tok::Text);
                index += 1;
            }
            'y' | 'Y' => push_date_run(&chars, &mut index, Unit::Year, &mut tokens),
            'd' | 'D' => push_date_run(&chars, &mut index, Unit::Day, &mut tokens),
            'h' | 'H' => push_date_run(&chars, &mut index, Unit::Hour, &mut tokens),
            's' | 'S' => push_date_run(&chars, &mut index, Unit::Second, &mut tokens),
            'm' | 'M' => push_date_run(&chars, &mut index, Unit::Month, &mut tokens),
            'a' | 'A' if starts_with_ignore_ascii_case(&chars, index, "am/pm") => {
                tokens.push(Tok::Date(Unit::AmPm, AM_PM_RUN));
                index += AM_PM_RUN;
            }
            'a' | 'A' if starts_with_ignore_ascii_case(&chars, index, "a/p") => {
                tokens.push(Tok::Date(Unit::AmPm, A_P_RUN));
                index += A_P_RUN;
            }
            'e' | 'E' if matches!(chars.get(index + 1), Some('+' | '-')) => {
                tokens.push(Tok::ExpSign(chars[index + 1]));
                index += 2;
            }
            other => {
                tokens.push(Tok::Raw(other));
                index += 1;
            }
        }
    }
    tokens
}

fn push_date_run(chars: &[char], index: &mut usize, unit: Unit, tokens: &mut Vec<Tok>) {
    let letter = chars[*index].to_ascii_lowercase();
    let start = *index;
    *index += 1;
    while *index < chars.len() && chars[*index].to_ascii_lowercase() == letter {
        *index += 1;
    }
    tokens.push(Tok::Date(unit, *index - start));
}

fn starts_with_ignore_ascii_case(chars: &[char], at: usize, needle: &str) -> bool {
    let needle: Vec<char> = needle.chars().collect();
    chars.len() >= at + needle.len()
        && chars[at..at + needle.len()]
            .iter()
            .zip(&needle)
            .all(|(current, expected)| current.to_ascii_lowercase() == *expected)
}

/// `None` for any other bracket (`[Red]`, `[$-409]`, `[>=100]`, …).
fn elapsed_unit(inner: &str) -> Option<Unit> {
    match inner.to_ascii_lowercase().as_str() {
        "h" | "hh" => Some(Unit::Hour),
        "m" | "mm" => Some(Unit::Minute),
        "s" | "ss" => Some(Unit::Second),
        _ => None,
    }
}

/// `€` from `[$€-407]`, `$` from `[$$-409]`, `USD` from `[$USD-409]` — or `""` when the
/// bracket names no symbol: a colour, a condition, or a locale alone (the hex LCID
/// `[$-409]` or a BCP-47 tag like `[$-en-US]`). The locale is always dropped: the code's
/// own separators print, so the format stays locale-independent.
fn currency_symbol(inner: &str) -> &str {
    let Some(rest) = inner.strip_prefix('$') else {
        return "";
    };
    match rest.split_once('-') {
        Some((symbol, _)) if !symbol.is_empty() => symbol,
        Some(_) => "",
        None => rest,
    }
}

fn is_date(tokens: &[Tok]) -> bool {
    tokens
        .iter()
        .any(|tok| matches!(tok, Tok::Date(..) | Tok::Elapsed(_)))
}

/// And whether a minute-role `m`, a day, a month or a year is present — the shape the
/// date renderer works from.
#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each unit is an independent yes/no the renderer reads"
)]
struct DateShape {
    has_date: bool,
    hour: bool,
    minute: bool,
    second: bool,
    elapsed_hour: bool,
    elapsed_minute: bool,
    elapsed_second: bool,
}

fn date_shape(tokens: &[Tok]) -> DateShape {
    let mut shape = DateShape::default();
    for (index, tok) in tokens.iter().enumerate() {
        match tok {
            Tok::Date(Unit::Month, _) if minute_role(tokens, index) => shape.minute = true,
            Tok::Date(Unit::Year | Unit::Month | Unit::Day, _) => shape.has_date = true,
            Tok::Date(Unit::Hour, _) => shape.hour = true,
            Tok::Date(Unit::Second, _) => shape.second = true,
            Tok::Elapsed(Unit::Hour) => {
                shape.hour = true;
                shape.elapsed_hour = true;
            }
            Tok::Elapsed(Unit::Minute) => {
                shape.minute = true;
                shape.elapsed_minute = true;
            }
            Tok::Elapsed(Unit::Second) => {
                shape.second = true;
                shape.elapsed_second = true;
            }
            _ => {}
        }
    }
    shape
}

/// It follows an hour, or precedes a second, else it is a month.
fn minute_role(tokens: &[Tok], index: usize) -> bool {
    let is_date_token = |tok: &&Tok| matches!(tok, Tok::Date(..) | Tok::Elapsed(_));
    let preceding = tokens[..index].iter().rev().find(is_date_token);
    if matches!(
        preceding,
        Some(Tok::Date(Unit::Hour, _) | Tok::Elapsed(Unit::Hour))
    ) {
        return true;
    }
    let following = tokens[index + 1..].iter().find(is_date_token);
    matches!(
        following,
        Some(Tok::Date(Unit::Second, _) | Tok::Elapsed(Unit::Second))
    )
}

/// `None` outside the domain a serial has: a negative value or one past
/// [`VALUE_LIMIT`] (Excel shows `#####`, this reader declines to guess), and a day the
/// calendar Excel's epochs define does not hold.
///
/// The section is spelled as it stands, not as one civil spelling of the reading's own: each unit
/// at the width its run states, a month or a weekday by name where the run asks for one, the
/// marker the section writes and its literals where they stand, so `m/d/yyyy` is `1/5/2024`,
/// `ddd, d mmm yyyy` is `Fri, 5 Jan 2024` and `yyyy-mm-dd` is `2024-01-05`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a value bounded by VALUE_LIMIT has a day count that fits i64"
)]
fn render_date(value: f64, date1904: bool, tokens: &[Tok]) -> Option<String> {
    if !(0.0..=VALUE_LIMIT).contains(&value) {
        return None;
    }
    let shape = date_shape(tokens);
    let places = fractional_second_places(tokens);
    if places > max_sub_second_digits() {
        return None;
    }
    let mut days = value.trunc() as i64;
    let (mut seconds, ticks) = split_seconds(value.fract() * 86_400.0, places);
    if seconds >= 86_400 {
        seconds -= 86_400;
        days += 1;
    }
    let fraction = if places == 0 {
        String::new()
    } else {
        format!(".{ticks:0places$}")
    };
    if shape.elapsed_hour || shape.elapsed_minute || shape.elapsed_second {
        let total = days * 86_400 + seconds;
        return Some(duration(&shape, total, &fraction));
    }
    let hour = seconds / 3_600;
    let minute = (seconds % 3_600) / 60;
    let second = seconds % 60;
    // A section naming only a time says nothing about the day, so it never consults the calendar
    // and a serial past the last day still shows its clock.
    let (year, month, day) = if shape.has_date {
        civil_date(days, date1904)?
    } else {
        (0, 0, 0)
    };
    // The fractional seconds belong to the second the section names, in place of the digits that
    // state them.
    let fraction_at = (places > 0)
        .then(|| tokens.iter().rposition(|tok| matches!(tok, Tok::Dot)))
        .flatten();
    let mut out = String::new();
    for (index, token) in tokens.iter().enumerate() {
        match token {
            Tok::Date(Unit::Year, run) if *run >= 3 => {
                let _ = write!(out, "{year:04}");
            }
            Tok::Date(Unit::Year, run) => push_unit(&mut out, year % 100, *run),
            Tok::Date(Unit::Month, run) if minute_role(tokens, index) => {
                push_unit(&mut out, minute, *run);
            }
            // A month's or a weekday's name where the run asks for one, its number where it does
            // not, and no spelling of its own for a run wider than the name's longest form.
            Tok::Date(Unit::Month, run) if *run >= 3 => out.push_str(month_name(month, *run)?),
            Tok::Date(Unit::Month, run) => push_unit(&mut out, i64::from(month), *run),
            Tok::Date(Unit::Day, run) if *run >= 3 => {
                out.push_str(weekday_name(days, date1904, *run)?);
            }
            Tok::Date(Unit::Day, run) => push_unit(&mut out, i64::from(day), *run),
            Tok::Date(Unit::Hour, run) => push_unit(&mut out, hour, *run),
            Tok::Date(Unit::Minute, run) => push_unit(&mut out, minute, *run),
            Tok::Date(Unit::Second, run) => push_unit(&mut out, second, *run),
            Tok::Date(Unit::AmPm, run) => out.push_str(marker(hour, *run)),
            // The format's own literal text, in the order it stands.
            Tok::Raw(character) | Tok::Lit(character) | Tok::Directive(character) => {
                out.push(*character);
            }
            Tok::Slash => out.push('/'),
            Tok::Comma => out.push(','),
            Tok::Dot if Some(index) == fraction_at => {
                out.push('.');
                let _ = write!(out, "{ticks:0places$}");
            }
            Tok::Dot => out.push('.'),
            _ => {}
        }
    }
    Some(out)
}

/// The month names a date format can spell, short and whole, in English as the reading's one
/// locale spells them.
pub(crate) const MONTH_NAMES: [(&str, &str); 12] = [
    ("Jan", "January"),
    ("Feb", "February"),
    ("Mar", "March"),
    ("Apr", "April"),
    ("May", "May"),
    ("Jun", "June"),
    ("Jul", "July"),
    ("Aug", "August"),
    ("Sep", "September"),
    ("Oct", "October"),
    ("Nov", "November"),
    ("Dec", "December"),
];

/// The month a `mmm`-`mmmmm` run names, its short form and its whole one, in English as the
/// reading's one locale spells it.
fn month_name(month: u32, run: usize) -> Option<&'static str> {
    let month = usize::try_from(month).ok()?.checked_sub(1)?;
    name_form(*MONTH_NAMES.get(month)?, run)
}

/// The weekday a `ddd` or `dddd` run names, Saturday first because the 1900 system's day 0 is the
/// Saturday Excel numbers as its zero date. The 1904 system counts from a day the 1900 system
/// numbers 1462, so a serial's weekday is its 1900 twin's.
fn weekday_name(days: i64, date1904: bool, run: usize) -> Option<&'static str> {
    const WEEKDAYS: [(&str, &str); 7] = [
        ("Sat", "Saturday"),
        ("Sun", "Sunday"),
        ("Mon", "Monday"),
        ("Tue", "Tuesday"),
        ("Wed", "Wednesday"),
        ("Thu", "Thursday"),
        ("Fri", "Friday"),
    ];
    let serial = if date1904 { days + 1_462 } else { days };
    let weekday = usize::try_from(serial.rem_euclid(7)).ok()?;
    name_form(*WEEKDAYS.get(weekday)?, run)
}

/// A name at the width its run states: the short form a run as wide as it, the whole name one
/// wider and its first letter one wider again — `mmm`, `mmmm` and `mmmmm` for a month. `None` for
/// a run wider than that, which is a spelling this reader does not reproduce.
fn name_form((short, whole): (&'static str, &'static str), run: usize) -> Option<&'static str> {
    match run.checked_sub(short.len())? {
        0 => Some(short),
        1 => Some(whole),
        2 => whole.get(..1),
        _ => None,
    }
}

/// The `AM/PM` or `A/P` marker an hour before noon or after it writes, in capitals.
fn marker(hour: i64, run: usize) -> &'static str {
    match (hour < 12, run) {
        (true, AM_PM_RUN) => "AM",
        (false, AM_PM_RUN) => "PM",
        (true, _) => "A",
        (false, _) => "P",
    }
}

/// The section's own precision decides both: no fractional digit rounds the second itself,
/// and naming them carries a rounded-up fraction into it.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "the seconds a day holds bound every count here, so each fits both the integer type it \
              is cast to and the 53-bit mantissa it is cast from"
)]
fn split_seconds(raw: f64, places: usize) -> (i64, i64) {
    if places == 0 {
        return (raw.round() as i64, 0);
    }
    let scale = 10_i64.pow(u32::try_from(places).unwrap_or(0));
    let mut ticks = (raw.fract() * scale as f64).round() as i64;
    let mut seconds = raw.trunc() as i64;
    if ticks >= scale {
        ticks -= scale;
        seconds += 1;
    }
    (seconds, ticks)
}

/// (`ss.0` names one, `ss.000` three); zero when the smallest unit named is not a second.
fn fractional_second_places(tokens: &[Tok]) -> usize {
    let Some(dot) = tokens.iter().rposition(|tok| matches!(tok, Tok::Dot)) else {
        return 0;
    };
    let places = tokens[dot + 1..]
        .iter()
        .filter(|tok| matches!(tok, Tok::Digit(_)))
        .count();
    if places == 0 {
        return 0;
    }
    match tokens[..dot]
        .iter()
        .rev()
        .find(|tok| matches!(tok, Tok::Date(..) | Tok::Elapsed(_)))
    {
        Some(Tok::Date(Unit::Second, _) | Tok::Elapsed(Unit::Second)) => places,
        _ => 0,
    }
}

/// The elapsed unit counts the whole span, the smaller named units the remainder, the
/// fraction belongs to the seconds.
fn duration(shape: &DateShape, total_seconds: i64, fraction: &str) -> String {
    let mut parts = Vec::new();
    if shape.hour {
        parts.push(format!("{:02}", total_seconds / 3_600));
    }
    if shape.minute {
        let minutes = if shape.elapsed_minute {
            total_seconds / 60
        } else {
            (total_seconds % 3_600) / 60
        };
        parts.push(format!("{minutes:02}"));
    }
    if shape.second {
        let seconds = if shape.elapsed_second {
            total_seconds
        } else {
            total_seconds % 60
        };
        parts.push(format!("{seconds:02}{fraction}"));
    }
    parts.join(":")
}

/// Whether that text holds a non-zero digit of the value's own.
struct Rendered {
    text: String,
    /// A body of nothing but zeros is what a value rounded away to nothing shows, and the
    /// minus on it is a zero Excel never writes (`-0.4` under `0` is `0`); a digit from the
    /// format's own literals (`"v1 "0`) is no number of the cell's. Neither earns the minus
    /// a lone section adds.
    shows_number: bool,
}

/// The digits alone, the format's literals excluded.
fn has_digits(digits: &str) -> bool {
    digits
        .bytes()
        .any(|byte| byte.is_ascii_digit() && byte != b'0')
}

/// Where the one decimal point a section body may name stands.
#[derive(Clone, Copy)]
enum Point {
    /// The section names no point at all: its layout has no fraction.
    Absent,
    /// The section's point, as its position in the section's tokens.
    At(usize),
}

impl Point {
    /// Every placeholder when the section names no point.
    fn is_integer(self, index: usize) -> bool {
        match self {
            Self::Absent => true,
            Self::At(at) => index < at,
        }
    }

    /// Whether the placeholder at `index` is one of the section's fractional ones.
    fn is_fraction(self, index: usize) -> bool {
        match self {
            Self::Absent => false,
            Self::At(at) => index > at,
        }
    }
}

/// `None` is a section this reader has no place for: one naming a second point
/// (`0.0.0`), or one whose point stands outside the placeholders `first..=last` — before
/// the first (`.00`, whose digits would be counted as the whole part) or after the last
/// (`0.5`, whose `5` is literal in Excel).
fn decimal_point(tokens: &[Tok], first: usize, last: usize) -> Option<Point> {
    let mut point = Point::Absent;
    for (index, tok) in tokens.iter().enumerate() {
        // A second point is no layout this reader has a place for.
        if matches!(tok, Tok::Dot) {
            if matches!(point, Point::At(_)) {
                return None;
            }
            point = Point::At(index);
        }
    }
    if let Point::At(at) = point
        && (at <= first || at >= last)
    {
        return None;
    }
    Some(point)
}

/// `None` for a form this reader does not implement: the text placeholder, or a section
/// naming no placeholder at all — a format string or a directive, never a number a cell holds. A
/// fraction is laid out by [`render_fraction`].
fn render_number(value: f64, tokens: &[Tok]) -> Option<Rendered> {
    if tokens.iter().any(|tok| matches!(tok, Tok::Text)) {
        return None;
    }
    if tokens.iter().any(|tok| matches!(tok, Tok::Slash)) {
        return render_fraction(value, tokens);
    }
    if tokens.iter().any(|tok| matches!(tok, Tok::ExpSign(_))) {
        return render_scientific(value, tokens);
    }
    let (Some(first), Some(last)) = (
        tokens.iter().position(|tok| matches!(tok, Tok::Digit(_))),
        tokens.iter().rposition(|tok| matches!(tok, Tok::Digit(_))),
    ) else {
        // With no placeholder, only text the format asked for is shown: a quoted or escaped
        // run (`"neg"`, `_(* "-"_)`). Anything else — an unknown localized format word, a
        // lone marker or directive (`%`, `,`, `[$USD-409]`) or `General` — is a format
        // string, never a number a cell holds.
        return tokens
            .iter()
            .any(|tok| matches!(tok, Tok::Lit(_)))
            .then(|| Rendered {
                text: literal_text(tokens),
                shows_number: false,
            });
    };
    // The point must stand between the placeholders; anywhere else it would be dropped with
    // the layout around it, so the section is declined ([`decimal_point`]).
    let point = decimal_point(tokens, first, last)?;
    // A literal standing *between* the placeholders (`000-00-0000`) is laid between the
    // digits; one only around them is a plain prefix or suffix.
    if tokens[first..=last].iter().copied().any(is_text) {
        return render_layered(value, tokens, first, last, point);
    }
    render_plain(value, tokens, first, last, point)
}

/// A literal, a directive's symbol or the sign a `%` stands for. A body holding one cannot
/// be a plain layout of digits — the text would drop out of it — so such a section is laid
/// out in place instead ([`render_layered`]).
fn is_text(tok: Tok) -> bool {
    matches!(
        tok,
        Tok::Lit(_) | Tok::Raw(_) | Tok::Directive(_) | Tok::Percent
    )
}

/// The `%` a section prints, a currency directive's symbol, and escaped or quoted characters.
fn literal_text(tokens: &[Tok]) -> String {
    let mut out = String::new();
    for tok in tokens {
        push_literal(*tok, &mut out);
    }
    out
}

fn push_literal(tok: Tok, out: &mut String) {
    match tok {
        Tok::Lit(c) | Tok::Raw(c) | Tok::Directive(c) => out.push(c),
        Tok::Percent => out.push('%'),
        Tok::Comma => out.push(','),
        _ => {}
    }
}

/// How many placeholders are in the integer part (the `0`s force its width), how many
/// are fractional and how many of those force a digit, and whether a `,` groups the
/// integer part.
#[derive(Default)]
struct PlainShape {
    int_zeros: usize,
    frac_zeros: usize,
    frac_placeholders: usize,
    grouping: bool,
}

/// Count the shape of the placeholders in `tokens[first..=last]`, whose section names its
/// decimal point `point`: a `,` inside the body groups rather than scales.
fn plain_shape(tokens: &[Tok], first: usize, last: usize, point: Point) -> PlainShape {
    let mut shape = PlainShape::default();
    for (offset, tok) in tokens[first..=last].iter().enumerate() {
        let fractional = point.is_fraction(first + offset);
        match *tok {
            Tok::Digit('0') if fractional => {
                shape.frac_placeholders += 1;
                shape.frac_zeros += 1;
            }
            Tok::Digit('0') => shape.int_zeros += 1,
            Tok::Digit(_) if fractional => shape.frac_placeholders += 1,
            Tok::Comma => shape.grouping = true,
            _ => {}
        }
    }
    shape
}

/// Each scales the value by a thousand; a `,` between placeholders groups instead.
fn leading_commas(tokens: &[Tok]) -> usize {
    tokens
        .iter()
        .take_while(|tok| matches!(tok, Tok::Comma))
        .count()
}

/// Each scales the value by a thousand (`,`, `,,`).
fn scaling_commas(tokens: &[Tok], last: usize) -> usize {
    leading_commas(&tokens[last + 1..])
}

/// `value` after the `%` and trailing-comma scaling the section asks for, rounded at its
/// own precision.
fn scaled_plain(value: f64, tokens: &[Tok], last: usize, places: i32) -> Option<i128> {
    let mut value = value;
    for tok in tokens {
        if matches!(tok, Tok::Percent) {
            value *= 100.0;
        }
    }
    for _ in 0..scaling_commas(tokens, last) {
        value /= 1_000.0;
    }
    scaled_magnitude(value, places)
}

/// The integer part padded to the `0`s that force its width and grouped when the section
/// asks, the fraction trimmed to the digits that force one, behind the point a section
/// naming any fractional part always carries.
fn digit_text(scaled: i128, shape: &PlainShape) -> Option<String> {
    let rendered = magnitude_text(scaled, u32::try_from(shape.frac_placeholders).ok()?)?;
    let (int_raw, mut frac_digits) = rendered.find('.').map_or_else(
        || (rendered.clone(), String::new()),
        |at| (rendered[..at].to_owned(), rendered[at + 1..].to_owned()),
    );
    while frac_digits.len() > shape.frac_zeros && frac_digits.ends_with('0') {
        frac_digits.pop();
    }
    // The integer part: `0`s force its width, and a bare zero prints nothing.
    let mut int_digits = if int_raw == "0" && shape.int_zeros == 0 {
        String::new()
    } else {
        int_raw
    };
    while int_digits.len() < shape.int_zeros {
        int_digits.insert(0, '0');
    }
    if shape.grouping {
        int_digits = group_thousands(&int_digits);
    }
    // The point stands even when the value shows no digit after it (`#.#####` shows 1 as
    // `1.` and 0 as `.`); a section naming no fraction never writes one.
    if shape.frac_placeholders > 0 {
        int_digits.push('.');
        int_digits.push_str(&frac_digits);
    }
    Some(int_digits)
}

/// The literal text standing before and after a digit body, and the body itself.
struct Pieces {
    digits: String,
    prefix: String,
    suffix: String,
}

/// The integer part padded to the `0`s that force its width and grouped when the section
/// asks, the fraction trimmed to the digits that force one, with the literals before and
/// after it (scaling commas excluded). `grouping` says whether this form can carry the
/// section's grouping at all: a body whose literals stand *between* its placeholders
/// cannot, since the commas would land in a placeholder.
fn plain_pieces(
    value: f64,
    tokens: &[Tok],
    first: usize,
    last: usize,
    grouping: bool,
    point: Point,
) -> Option<Pieces> {
    let shape = plain_shape(tokens, first, last, point);
    if shape.int_zeros > max_placeholders()
        || shape.frac_placeholders > max_placeholders()
        || (shape.grouping && !grouping)
    {
        return None;
    }
    let places = i32::try_from(shape.frac_placeholders).ok()?;
    let digits = digit_text(scaled_plain(value, tokens, last, places)?, &shape)?;
    Some(Pieces {
        digits,
        prefix: literal_text(&tokens[..first]),
        suffix: literal_text(&tokens[last + 1 + scaling_commas(tokens, last)..]),
    })
}

/// Literals around a digit body of integer and fractional placeholders, with `%`, scaling
/// commas and grouping.
fn render_plain(
    value: f64,
    tokens: &[Tok],
    first: usize,
    last: usize,
    point: Point,
) -> Option<Rendered> {
    let Pieces {
        digits,
        prefix,
        suffix,
    } = plain_pieces(value, tokens, first, last, true, point)?;
    Some(Rendered {
        text: format!("{prefix}{digits}{suffix}"),
        shows_number: has_digits(&digits),
    })
}

/// The digits are laid into the placeholder positions and the literals keep their own. A
/// body naming a fractional part or a grouping comma is not one this layout can carry, nor
/// is a value whose digits do not fill it exactly — more digits would be shown shorter
/// than they are, fewer leave a literal nothing stands beside.
fn render_layered(
    value: f64,
    tokens: &[Tok],
    first: usize,
    last: usize,
    point: Point,
) -> Option<Rendered> {
    let body = &tokens[first..=last];
    // The section's own point is the one its body names ([`decimal_point`]); a body with
    // literals between its placeholders cannot carry a fractional part.
    if matches!(point, Point::At(_)) {
        return None;
    }
    let Pieces {
        digits,
        prefix,
        suffix,
    } = plain_pieces(value, tokens, first, last, false, point)?;
    let places = body
        .iter()
        .filter(|tok| matches!(tok, Tok::Digit(_)))
        .count();
    if digits.len() != places {
        return None;
    }
    // Each placeholder takes the next digit; the lengths above are equal, so every one has one.
    let mut chars = digits.chars();
    let mut out = prefix;
    for tok in body {
        match *tok {
            Tok::Digit(_) => out.push(chars.next()?),
            other => push_literal(other, &mut out),
        }
    }
    out.push_str(&suffix);
    Some(Rendered {
        text: out,
        shows_number: has_digits(&digits),
    })
}

/// The widest denominator a fraction section names: a `?` holds one digit and a `??` two, so the
/// placeholders a section states decide the one searched, and no search runs past this. A section
/// stating more places than this bound has digits names a fraction finer than a cell shows, and is
/// declined rather than searched.
const DENOMINATOR_BOUND: u32 = 999;

/// The decimal digits a value states.
fn decimal_digits(value: u32) -> u32 {
    value.ilog10() + 1
}

/// A section that is a fraction: an optional whole part, the numerator's placeholders, the slash
/// and the denominator — either its placeholders or the digits the section writes itself.
struct FractionShape {
    prefix: String,
    integer: Vec<char>,
    between: String,
    numerator: Vec<char>,
    denominator: Vec<char>,
    /// The denominator the section writes (`?/16`), else `None` and the placeholders' width bounds
    /// the one searched.
    fixed: Option<u32>,
    suffix: String,
}

/// `None` for a section that is no fraction this reader lays out: a second slash, a point, a `%` or
/// a scaling comma beside it, no numerator or no denominator, or a denominator mixing written
/// digits with placeholders.
fn fraction_shape(tokens: &[Tok]) -> Option<FractionShape> {
    let slash = tokens.iter().position(|tok| matches!(tok, Tok::Slash))?;
    if tokens[slash + 1..]
        .iter()
        .any(|tok| matches!(tok, Tok::Slash))
        || tokens.iter().any(|tok| {
            matches!(
                tok,
                Tok::Dot
                    | Tok::Percent
                    | Tok::Comma
                    | Tok::ExpSign(_)
                    | Tok::Text
                    | Tok::Date(..)
                    | Tok::Elapsed(_)
            )
        })
    {
        return None;
    }
    // The numerator: the placeholder run the slash closes.
    let numerator_start = tokens[..slash]
        .iter()
        .rposition(|tok| !matches!(tok, Tok::Digit(_)))
        .map_or(0, |at| at + 1);
    let numerator = placeholders(&tokens[numerator_start..slash])?;
    if numerator.is_empty() {
        return None;
    }
    // The whole part: the placeholder run before the numerator, with the section's own text on
    // either side of it. Without one the fraction is improper and names the value itself.
    let before = &tokens[..numerator_start];
    let (prefix, integer, between) =
        match before.iter().rposition(|tok| matches!(tok, Tok::Digit(_))) {
            Some(end) => {
                let start = before[..end]
                    .iter()
                    .rposition(|tok| !matches!(tok, Tok::Digit(_)))
                    .map_or(0, |at| at + 1);
                (
                    literal_run(&before[..start])?,
                    placeholders(&before[start..=end])?,
                    literal_run(&before[end + 1..])?,
                )
            }
            None => (literal_run(before)?, Vec::new(), String::new()),
        };
    // The denominator: the run of placeholders or written digits that follows the slash.
    let rest = &tokens[slash + 1..];
    let width = rest
        .iter()
        .take_while(|tok| match tok {
            Tok::Digit(_) => true,
            Tok::Raw(character) => character.is_ascii_digit(),
            _ => false,
        })
        .count();
    if width == 0 {
        return None;
    }
    let run = &rest[..width];
    let (denominator, fixed) = if run.iter().all(|tok| matches!(tok, Tok::Digit(_))) {
        (placeholders(run)?, None)
    } else if run
        .iter()
        .all(|tok| matches!(tok, Tok::Raw(character) if character.is_ascii_digit()))
    {
        let digits: String = run
            .iter()
            .filter_map(|tok| match tok {
                Tok::Raw(character) => Some(*character),
                _ => None,
            })
            .collect();
        let fixed: u32 = digits.parse().ok()?;
        if fixed == 0 {
            return None;
        }
        (Vec::new(), Some(fixed))
    } else {
        return None;
    };
    Some(FractionShape {
        prefix,
        integer,
        between,
        numerator,
        denominator,
        fixed,
        suffix: literal_run(&rest[width..])?,
    })
}

/// The `0`, `#` and `?` placeholders a run states, or `None` for a token that is no placeholder.
fn placeholders(tokens: &[Tok]) -> Option<Vec<char>> {
    tokens
        .iter()
        .map(|tok| match tok {
            Tok::Digit(placeholder) => Some(*placeholder),
            _ => None,
        })
        .collect()
}

/// The section's own text in `tokens`, or `None` for a token that is part of a fraction's layout
/// rather than text around it.
fn literal_run(tokens: &[Tok]) -> Option<String> {
    let mut out = String::new();
    for tok in tokens {
        match tok {
            Tok::Lit(character) | Tok::Raw(character) | Tok::Directive(character) => {
                out.push(*character);
            }
            Tok::Star => {}
            _ => return None,
        }
    }
    Some(out)
}

/// A fraction laid out as Excel lays one out: the whole part the section names, then the closest
/// numerator and denominator the denominator's width holds — or the denominator the section writes
/// — so `# ?/?` shows 1.5 as `1 1/2` and `?/?` shows it as `3/2`. A value with no fractional part
/// leaves the fraction's own field blank.
fn render_fraction(value: f64, tokens: &[Tok]) -> Option<Rendered> {
    let shape = fraction_shape(tokens)?;
    let places = u32::try_from(shape.denominator.len()).ok()?;
    if shape.integer.len() + shape.numerator.len() + shape.denominator.len() > max_placeholders()
        || places > decimal_digits(DENOMINATOR_BOUND)
    {
        return None;
    }
    // Without a whole part the fraction is improper: it names the value itself, not its remainder.
    let mixed = !shape.integer.is_empty();
    let whole = if mixed { value.trunc() } else { 0.0 };
    let fraction = value - whole;
    let (mut numerator, denominator) = match shape.fixed {
        Some(fixed) => (scaled_magnitude(fraction * f64::from(fixed), 0)?, fixed),
        None => closest_fraction(fraction, places)?,
    };
    // A fraction that reaches its denominator is the whole number after this one.
    let whole = if mixed && numerator == i128::from(denominator) {
        numerator = 0;
        whole + 1.0
    } else {
        whole
    };
    let mut out = shape.prefix;
    let mut own = String::new();
    if mixed {
        let digits = scaled_magnitude(whole, 0)?.to_string();
        // A whole part of nothing prints nothing unless a `0` forces its place.
        let digits = if whole == 0.0 && !shape.integer.contains(&'0') {
            String::new()
        } else {
            digits
        };
        out.push_str(&laid_out(&digits, &shape.integer));
        out.push_str(&shape.between);
        own.push_str(&digits);
    }
    let numerator_text = laid_out(&numerator.to_string(), &shape.numerator);
    let denominator_text = match shape.fixed {
        Some(fixed) => fixed.to_string(),
        None => laid_out(&denominator.to_string(), &shape.denominator),
    };
    if mixed && numerator == 0 {
        // A whole value leaves the fraction's field blank, at the width it would have shown.
        out.push_str(&" ".repeat(numerator_text.len()));
        out.push(' ');
        out.push_str(&" ".repeat(denominator_text.len()));
    } else {
        out.push_str(&numerator_text);
        out.push('/');
        out.push_str(&denominator_text);
        own.push_str(&numerator.to_string());
        own.push_str(&denominator.to_string());
    }
    out.push_str(&shape.suffix);
    Some(Rendered {
        text: out,
        shows_number: has_digits(&own),
    })
}

/// The fraction closest to `fraction` whose denominator the placeholders' width holds: `?` states
/// at most nine, `??` at most ninety-nine. A tie keeps the smaller denominator, which is the
/// reduced form.
fn closest_fraction(fraction: f64, places: u32) -> Option<(i128, u32)> {
    let mut best = None;
    let mut best_error = f64::INFINITY;
    for denominator in 1..=DENOMINATOR_BOUND {
        // A denominator with more digits than the placeholders state is one the section cannot
        // write, and every wider one is too.
        if decimal_digits(denominator) > places {
            break;
        }
        let scaled = fraction * f64::from(denominator);
        let error = (scaled - scaled.round()).abs() / f64::from(denominator);
        if error < best_error {
            best_error = error;
            best = Some((scaled_magnitude(scaled, 0)?, denominator));
        }
    }
    best
}

/// The digits laid into a placeholder run, right-aligned: a `0` fills its place with a zero, a `?`
/// with a space and a `#` with nothing, and a number wider than the run keeps all its digits.
fn laid_out(digits: &str, placeholders: &[char]) -> String {
    let Some(padding) = placeholders.len().checked_sub(digits.len()) else {
        return digits.to_owned();
    };
    let mut out = String::new();
    for (index, placeholder) in placeholders.iter().enumerate() {
        match index
            .checked_sub(padding)
            .and_then(|at| digits.as_bytes().get(at))
        {
            Some(digit) => out.push(char::from(*digit)),
            None => match placeholder {
                '0' => out.push('0'),
                '?' => out.push(' '),
                _ => {}
            },
        }
    }
    out
}

/// A mantissa the section's placeholders lay out, then `E`, the sign and the exponent.
/// Excel normalises the mantissa into `[1, 10^width)`, `width` being the integer
/// placeholders the section names, so the exponent is the largest multiple of that width at
/// or below the value's decade: `##0.0E+0` shows 1234 as `1.2E+3`, `00.0E+0` shows 12345
/// as `01.2E+4`.
fn render_scientific(value: f64, tokens: &[Tok]) -> Option<Rendered> {
    let marker = tokens
        .iter()
        .position(|tok| matches!(tok, Tok::ExpSign(_)))?;
    let Tok::ExpSign(sign) = tokens[marker] else {
        return None;
    };
    let mantissa_tokens = &tokens[..marker];
    let first = mantissa_tokens
        .iter()
        .position(|tok| matches!(tok, Tok::Digit(_)))?;
    let last = mantissa_tokens
        .iter()
        .rposition(|tok| matches!(tok, Tok::Digit(_)))?;
    let exponent_tokens = &tokens[marker + 1..];
    // The exponent prints its one run of placeholders, with the literals around them and the
    // scaling commas after them. A decimal point in the region, or a placeholder the run does
    // not reach (`E+0.0`, `E+0,0`), would be dropped from the display, so the section is declined.
    let digits_at = exponent_tokens
        .iter()
        .position(|tok| matches!(tok, Tok::Digit(_)))?;
    let last_digit = exponent_tokens
        .iter()
        .rposition(|tok| matches!(tok, Tok::Digit(_)))?;
    if exponent_tokens.iter().any(|tok| matches!(tok, Tok::Dot))
        || exponent_tokens[digits_at..=last_digit]
            .iter()
            .any(|tok| !matches!(tok, Tok::Digit(_)))
    {
        return None;
    }
    let exponent_width = last_digit - digits_at + 1;

    // The point must stand between the mantissa's placeholders; anywhere else it would be
    // dropped with the part around it, so the section is declined ([`decimal_point`]).
    let point = decimal_point(mantissa_tokens, first, last)?;
    // The mantissa's integer placeholders that force a digit.
    let int_zeros = plain_shape(mantissa_tokens, first, last, point).int_zeros;
    let width = mantissa_tokens
        .iter()
        .enumerate()
        .filter(|(index, tok)| matches!(tok, Tok::Digit(_)) && point.is_integer(*index))
        .count()
        .max(1);
    let places = mantissa_tokens
        .iter()
        .enumerate()
        .filter(|(index, tok)| matches!(tok, Tok::Digit(_)) && point.is_fraction(*index))
        .count();
    if width > max_placeholders()
        || places > max_placeholders()
        || exponent_width > max_placeholders()
    {
        return None;
    }
    let width = i32::try_from(width).ok()?;
    let places = i32::try_from(places).ok()?;

    // A `%` scales by a hundred each and prints where it stands; a `,` run after the
    // mantissa's or the exponent's placeholders scales by a thousand each and does not
    // print — as in a plain section.
    let mut value = value;
    for tok in tokens {
        if matches!(tok, Tok::Percent) {
            value *= 100.0;
        }
    }
    let exponent_end = digits_at + exponent_width;
    let scaling = leading_commas(&exponent_tokens[exponent_end..]);
    let mantissa_scaling = scaling_commas(mantissa_tokens, last);
    for _ in 0..scaling + mantissa_scaling {
        value /= 1_000.0;
    }

    let mut exponent = 0i32;
    let mut scaled = 0i128;
    if value != 0.0 {
        exponent = decade(value.abs())?.div_euclid(width) * width;
        scaled = scaled_magnitude(value, places - exponent)?;
        // The mantissa's own rounding can carry it into the next decade (`0.00E+00` shows
        // 999.5 as `1.00E+03`), which raises the exponent.
        let ceiling = pow10_int(usize::try_from(places).ok()?)?
            .checked_mul(pow10_int(usize::try_from(width).ok()?)?)?;
        if scaled >= ceiling {
            exponent += width;
            scaled = scaled_magnitude(value, places - exponent)?;
        }
    }

    // Excel lays a zero mantissa out to the section's integer width, so `##0.0E+0` shows 0 as
    // `000.0E+0`; this reader does not, and declines a section whose integer placeholders
    // force a wider zero (an all-`0` run like `0.00E+00` keeps its zero).
    if scaled == 0 && usize::try_from(width).ok()? > int_zeros {
        return None;
    }

    let mantissa = mantissa_text(mantissa_tokens, first, last, scaled, point)?;
    if mantissa.trim().is_empty() {
        return None;
    }
    let mut exponent_digits = exponent.unsigned_abs().to_string();
    while exponent_digits.len() < exponent_width {
        exponent_digits.insert(0, '0');
    }
    let mut out = mantissa;
    out.push('E');
    if exponent < 0 {
        out.push('-');
    } else if sign == '+' {
        out.push('+');
    }
    out.push_str(&literal_text(&exponent_tokens[..digits_at]));
    out.push_str(&exponent_digits);
    out.push_str(&literal_text(&exponent_tokens[exponent_end + scaling..]));
    Some(Rendered {
        text: out,
        shows_number: scaled != 0,
    })
}

/// The digits `scaled` stands for, laid out by the section's placeholders with the literals
/// around them. A mantissa with literals between its placeholders, or with placeholders a
/// display cannot hold, is declined rather than laid out wrong.
fn mantissa_text(
    tokens: &[Tok],
    first: usize,
    last: usize,
    scaled: i128,
    point: Point,
) -> Option<String> {
    if tokens[first..=last].iter().copied().any(is_text) {
        return None;
    }
    let shape = plain_shape(tokens, first, last, point);
    if shape.int_zeros > max_placeholders() || shape.frac_placeholders > max_placeholders() {
        return None;
    }
    Some(format!(
        "{}{}{}",
        literal_text(&tokens[..first]),
        digit_text(scaled, &shape)?,
        literal_text(&tokens[last + 1 + scaling_commas(tokens, last)..])
    ))
}

/// Its digits and the decimal point `places` digits from the right. The sign is the
/// section's own business — every caller here works from a magnitude.
fn magnitude_text(scaled: i128, places: u32) -> Option<String> {
    let digits = scaled.to_string();
    let places = usize::try_from(places).ok()?;
    if places == 0 {
        return Some(digits);
    }
    Some(match digits.len().checked_sub(places) {
        Some(point) => format!("{}.{}", &digits[..point], &digits[point..]),
        // Fewer digits than places: the magnitude is a fraction of one.
        None => format!("0.{}{digits}", "0".repeat(places - digits.len())),
    })
}

/// The magnitude canonicalised to the 15 significant decimal digits Excel works with, then
/// rounded half away from zero at the place `shift` names; `None` when it has no exact
/// display there.
///
/// The 15-digit step is what displays `1.005` under `0.00` as `1.01` — the double holding it
/// is a hair below the tie — and what normalises a scientific mantissa. A `shift` no integer
/// can reach means the value rounds to nothing there.
fn scaled_magnitude(value: f64, shift: i32) -> Option<i128> {
    if !value.is_finite() {
        return None;
    }
    let magnitude = value.abs();
    // `d.dddddddddddddde±XX`: the magnitude's 15 significant decimal digits, so
    // `magnitude == digits * 10^(exponent - 14)`.
    let text = format!("{magnitude:.14e}");
    let (mantissa, exponent) = text.split_once('e')?;
    let exponent: i32 = exponent.parse().ok()?;
    let digits: i128 = mantissa.replace('.', "").parse().ok()?;
    let shift = exponent.checked_sub(14)?.checked_add(shift)?;
    let rounded = if shift >= 0 {
        // The digits reach past the place: the multiplication is exact.
        let mut value = digits;
        for _ in 0..usize::try_from(shift).ok()? {
            value = value.checked_mul(10)?;
        }
        value
    } else {
        // The place is finer than the digits reach: round at it. A divisor past
        // what an integer holds is far beyond them, so they round to nothing.
        let Some(divisor) = pow10_int(usize::try_from(shift.unsigned_abs()).ok()?) else {
            return Some(0);
        };
        let quotient = digits / divisor;
        let remainder = digits % divisor;
        if remainder * 2 >= divisor {
            quotient + 1
        } else {
            quotient
        }
    };
    (rounded <= MAX_SCALED).then_some(rounded)
}
/// The exponent of its leading significant digit, read from the same canonical decimal the
/// display rounding works from rather than from a logarithm a binary value can land just under.
fn decade(magnitude: f64) -> Option<i32> {
    let text = format!("{magnitude:.14e}");
    text.split_once('e')?.1.parse().ok()
}

/// `10^power` as an exact integer, or `None` when it has no integer form here.
fn pow10_int(power: usize) -> Option<i128> {
    let mut value: i128 = 1;
    for _ in 0..power {
        value = value.checked_mul(10)?;
    }
    Some(value)
}

/// Insert Excel's thousands separators into a run of ASCII digits.
fn group_thousands(digits: &str) -> String {
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// Days from the Unix epoch to 1899-12-31, the 1900 system's day 0.
pub(crate) const EPOCH_1900: i64 = days_from_civil(1899, 12, 31);
/// Days from the Unix epoch to 1904-01-01, the 1904 system's day 0.
pub(crate) const EPOCH_1904: i64 = days_from_civil(1904, 1, 1);

/// The serial's civil date, applying Excel's phantom 1900-02-29 (serial 60) in
/// the 1900 system and the 1904 base otherwise. `None` for a serial day outside
/// the calendar that system defines — a negative one, and anything past 9999-12-31 in either.
/// Day 0 of the 1900 system is the `1900-01-00` Excel shows for a zero date.
///
/// This is the crate's one conversion from a workbook's serial to a civil date: a displayed number
/// and a computed `YEAR`/`MONTH`/`DAY` both read it, so the two cannot name different days.
pub(crate) fn civil_date(serial_days: i64, date1904: bool) -> Option<(i64, u32, u32)> {
    if date1904 {
        return (0..=SERIAL_LIMIT_1904)
            .contains(&serial_days)
            .then(|| civil_from_days(EPOCH_1904 + serial_days));
    }
    if !(0..=SERIAL_LIMIT).contains(&serial_days) {
        return None;
    }
    Some(match serial_days.cmp(&60) {
        Ordering::Equal => (1900, 2, 29),
        Ordering::Greater => civil_from_days(EPOCH_1900 + serial_days - 1),
        // The day before the system's first, which Excel numbers as the zero date's own.
        Ordering::Less if serial_days == 0 => (1900, 1, 0),
        Ordering::Less => civil_from_days(EPOCH_1900 + serial_days),
    })
}

/// Days since 1970-01-01 for a proleptic Gregorian date (Howard Hinnant's
/// `days_from_civil`).
///
/// A day of zero is the 1900 system's own zero date, `1900-01-00`, and answers the day before the
/// month's first rather than failing: [`civil_date`] names that date, and a formula asks what day it
/// is on.
pub(crate) const fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    // March is month zero of the calendar's year, which is what the day-of-year arithmetic needs.
    let month_index = (if month > 2 { month - 3 } else { month + 9 }) as i64;
    let day_of_year = (153 * month_index + 2) / 5 + day as i64 - 1;
    let year_of_era = year - era * 400;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The proleptic Gregorian `(year, month, day)` for days since 1970-01-01
/// (Howard Hinnant's `civil_from_days`).
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "the day count is bounded by the callers, so every era, year and day-of-month here \
              fits the type it is cast to and is non-negative where it is cast to an unsigned one"
)]
pub(crate) const fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let days = days + 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let day_of_era = (days - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_phase = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_phase + 2) / 5 + 1) as u32;
    let month = if month_phase < 10 {
        month_phase + 3
    } else {
        month_phase - 9
    } as u32;
    let year = if month <= 2 { year + 1 } else { year };
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [`display`] for a builtin format of the 1900 system, the shape most of these
    /// tests use.
    fn by_id(value: f64, id: u32) -> Option<String> {
        display(value, id, None, false)
    }

    #[test]
    fn general_is_detected_from_the_id_or_the_declared_code() {
        assert!(is_general(0, None));
        assert!(!is_general(0, Some("")));
        assert!(!is_general(14, None));
        assert!(is_general(5, Some("General")));
        assert!(is_general(5, Some("general")));
        assert!(!is_general(0, Some("#,##0")));
        // A directive, padding or a repeated section does not hide `General`.
        assert!(is_general(164, Some("[DBNum1][$-804]General")));
        assert!(is_general(164, Some(" General ")));
        assert!(is_general(164, Some("General;General")));
        assert!(!is_general(164, Some("General;0")));
        assert_eq!(by_id(5.0, 0), None);
        assert_eq!(display(5.0, 164, Some("General"), false), None);
        assert_eq!(display(5.0, 164, Some("[$-409]general"), false), None);
    }

    #[test]
    fn a_plain_decimal_display_adds_nothing_to_the_stored_number() {
        let plain = stated(5.0, 164, Some("0.00"), false).expect("a plain decimal");
        assert_eq!(plain.number, "5");
        assert_eq!(plain.display, None);
        let grouped = stated(1234.0, 164, Some("#,##0"), false).expect("a grouped number");
        assert_eq!(grouped.number, "1234");
        assert_eq!(grouped.display, None);
        let percentage = stated(0.25, 164, Some("0.00%"), false).expect("a percentage");
        assert_eq!(percentage.number, "0.25");
        assert_eq!(percentage.display.as_deref(), Some("25.00%"));
        let currency = stated(5.0, 164, Some("$0.00"), false).expect("a currency");
        assert_eq!(currency.display.as_deref(), Some("$5.00"));
    }

    /// The plain, grouped and percentage sections of the builtin table: the places
    /// a section names decide what is shown, and a `%` scales the value by a hundred.
    #[test]
    fn plain_formats_round_pad_and_group() {
        for (label, value, id, shown) in [
            ("a whole section has no places", 5.4, 1_u32, "5"),
            ("a value on the tie rounds up", 5.5, 1, "6"),
            ("two places pad a short fraction", 5.5, 2, "5.50"),
            ("a grouped section prints its commas", 1234.0, 3, "1,234"),
            ("a grouped section rounds", 1234.5, 3, "1,235"),
            ("a grouped section keeps two places", 1234.5, 4, "1,234.50"),
            ("a percentage scales the value", 0.25, 9, "25%"),
            ("a percentage keeps two places", 0.25, 10, "25.00%"),
        ] {
            assert_eq!(by_id(value, id).as_deref(), Some(shown), "{label}");
        }
    }

    /// The currency and accounting sections, and the `[$…]` directive a format may
    /// name: a negative is parenthesised where the format says so, a zero shows the
    /// dash section, and a directive prints the symbol it names while a directive
    /// naming no symbol is only a locale.
    #[test]
    fn currency_formats_wrap_negatives_in_parentheses() {
        for (label, value, id, code, shown) in [
            ("a dollar section", 1234.0, 5_u32, None, Some("$1,234")),
            (
                "a negative is parenthesised",
                -1234.0,
                5,
                None,
                Some("($1,234)"),
            ),
            (
                "the plain currency negative section",
                -1234.0,
                6,
                None,
                Some("($1,234)"),
            ),
            (
                "a negative with places",
                -1234.5,
                7,
                None,
                Some("($1,234.50)"),
            ),
            ("a positive with places", 1234.5, 8, None, Some("$1,234.50")),
            ("an accounting section", 1234.0, 41, None, Some("1,234")),
            ("an accounting negative", -1234.0, 41, None, Some("(1,234)")),
            ("zero shows the dash section", 0.0, 41, None, Some("-")),
            (
                "zero in the dollar accounting zero section",
                0.0,
                42,
                None,
                Some("$-"),
            ),
            (
                "zero in the two-place accounting zero section",
                0.0,
                43,
                None,
                Some("-"),
            ),
            (
                "zero in the two-place dollar zero section",
                0.0,
                44,
                None,
                Some("$-"),
            ),
            (
                "a suffix directive",
                1234.5,
                164,
                Some("#,##0.00 [$€-407]"),
                Some("1,234.50 €"),
            ),
            (
                "a prefix directive",
                1234.5,
                164,
                Some("[$$-409]#,##0.00"),
                Some("$1,234.50"),
            ),
            (
                "a named symbol",
                1234.5,
                164,
                Some("[$USD-409]#,##0.00"),
                Some("USD1,234.50"),
            ),
            (
                "a locale-only directive prints nothing",
                1234.5,
                164,
                Some("#,##0.00[$-409]"),
                Some("1,234.50"),
            ),
            (
                "a BCP-47 locale prints nothing",
                1234.5,
                164,
                Some("[$-en-US]#,##0.00"),
                Some("1,234.50"),
            ),
            (
                "a system-date directive prints nothing",
                1234.5,
                164,
                Some("[$-x-sysdate]0.0"),
                Some("1234.5"),
            ),
        ] {
            assert_eq!(display(value, id, code, false).as_deref(), shown, "{label}");
        }
    }

    /// Excel displays a number rounded from the 15 significant decimal digits it
    /// works with, so a value that is really the decimal `1.005` shows `1.01`
    /// under `0.00` even though the binary double holding it is a hair below the
    /// tie. A value that rounds away to nothing is never shown as a negative zero.
    #[test]
    fn a_tie_rounds_the_way_excel_displays_it() {
        for (label, value, id, shown) in [
            ("a decimal tie", 1.005, 2_u32, "1.01"),
            ("a tie from below", 0.145, 2, "0.15"),
            ("another tie", 0.285, 2, "0.29"),
            ("a tie in a longer fraction", 8.575, 2, "8.58"),
            ("a half rounds away from zero", 2.5, 1, "3"),
            ("a tie rounds into the exponent", 999.5, 11, "1.00E+03"),
            ("a tie rounds to the next decade", 0.9995, 11, "1.00E+00"),
            ("a value rounding to nothing has no minus", -0.4, 1, "0"),
            ("a value keeping a digit keeps its minus", -0.04, 2, "-0.04"),
            ("a negative half rounds away from zero", -0.5, 1, "-1"),
        ] {
            assert_eq!(by_id(value, id).as_deref(), Some(shown), "{label}");
        }
    }

    /// Excel normalises a scientific mantissa into `[1, 10^width)` — `width` the
    /// integer placeholders the section names — so the exponent is a multiple of
    /// that width, and the section keeps everything it names after the exponent: a
    /// `%` scales the value and is printed where it is written, and a literal
    /// stands where it is written.
    #[test]
    fn scientific_formats_normalise_the_mantissa() {
        for (label, value, id, code, shown) in [
            (
                "a two-integer mantissa",
                12345.678,
                11_u32,
                None,
                "1.23E+04",
            ),
            ("three integer places", 12345.0, 48, None, "12.3E+3"),
            ("one integer place", 1234.0, 48, None, "1.2E+3"),
            ("a single digit", 1.0, 48, None, "1.0E+0"),
            ("a million", 1_000_000.0, 48, None, "1.0E+6"),
            (
                "a zero placeholder pads the mantissa",
                12_345.0,
                164,
                Some("00.0E+0"),
                "01.2E+4",
            ),
            (
                "a trailing percent scales and prints",
                0.25,
                164,
                Some("0.00E+00%"),
                "2.50E+01%",
            ),
            (
                "a percent inside the mantissa is applied once",
                0.25,
                164,
                Some("0.00%E+00"),
                "2.50%E+01",
            ),
            (
                "a percent ahead of the mantissa",
                0.25,
                164,
                Some("%0.00E+00"),
                "%2.50E+01",
            ),
            (
                "a literal after the exponent",
                1234.5,
                164,
                Some("0.00E+00\" kg\""),
                "1.23E+03 kg",
            ),
            ("a negative mantissa", -1234.5, 11, None, "-1.23E+03"),
            (
                "a trailing comma run scales and is not printed",
                1.5,
                164,
                Some("0.0E+0,,"),
                "1.5E-6",
            ),
        ] {
            assert_eq!(
                display(value, id, code, false).as_deref(),
                Some(shown),
                "{label}"
            );
        }
    }

    /// Excel uses the first section whose condition holds — not simply the section
    /// the value's sign names. The first two sections' conditions are tested in
    /// order, the one that holds serves the value through its own section — as a
    /// magnitude when the condition itself names the negative side (`[<0]`,
    /// `[<=-1]`, `[=-3]`) — and a value no condition serves falls to the section
    /// Excel keeps for what none of them takes. A colour is not a condition.
    #[test]
    fn a_conditional_section_serves_the_value_its_condition_names() {
        for &(label, value, code, shown) in CONDITIONAL_SECTIONS {
            assert_eq!(
                display(value, 164, Some(code), false).as_deref(),
                shown,
                "{label}"
            );
        }
    }

    const CONDITIONAL_SECTIONS: &[(&str, f64, &str, Option<&str>)] = &[
        (
            "the first condition holds",
            500.0,
            "[>1000]0.0;[<=1000]0.00",
            Some("500.00"),
        ),
        (
            "the second condition holds",
            1500.0,
            "[>1000]0.0;[<=1000]0.00",
            Some("1500.0"),
        ),
        (
            "a positive through the second section",
            1234.0,
            "[<0]\"neg\";0",
            Some("1234"),
        ),
        (
            "a negative through the first section",
            -1234.0,
            "[<0]\"neg\";0",
            Some("neg"),
        ),
        (
            "a colour is not a condition",
            1234.0,
            "[Red]0.0",
            Some("1234.0"),
        ),
        (
            "a condition after a directive still gates",
            5000.0,
            "[$$-409][>100]0.00;0.0",
            Some("$5000.00"),
        ),
        (
            "a value under the condition",
            5.0,
            "[$$-409][>100]0.00;0.0",
            Some("5.0"),
        ),
        (
            "a negative under the condition",
            -5.0,
            "[$$-409][>100]0.00;0.0",
            Some("-5.0"),
        ),
        (
            "a positive the first condition serves",
            5.0,
            "[>=1]0;0",
            Some("5"),
        ),
        (
            "a negative the second section serves",
            -2.0,
            "[>=1]0;0",
            Some("-2"),
        ),
        (
            "a negative through the second's places",
            -12.3,
            "[>=1000000]#,,\" M\";####.00",
            Some("-12.30"),
        ),
        (
            "a negative through a third section",
            -2.0,
            "[>=1]0;0;0.00",
            Some("2"),
        ),
        (
            "a value no condition takes draws the third section",
            -2.0,
            "[>=1]0.0;[>=0]0.0;0.00",
            Some("-2.00"),
        ),
        (
            "a scaling section keeps its literal",
            1_021_021.0,
            "[>=1000000]0.0,,\"M\";[>=1000]0.0,\"K\";0",
            Some("1.0M"),
        ),
        (
            "the second scaling section",
            102_102.0,
            "[>=1000000]0.0,,\"M\";[>=1000]0.0,\"K\";0",
            Some("102.1K"),
        ),
        (
            "a negative no condition takes",
            -500.0,
            "[>=1000000]0.0,,\"M\";[>=1000]0.0,\"K\";0",
            Some("-500"),
        ),
        (
            "a condition serving a negative shows its magnitude",
            -2.0,
            "[>=-1]0;0",
            Some("2"),
        ),
        (
            "a negative served as a magnitude",
            -1.0,
            "[<0]0.0;0.00",
            Some("1.0"),
        ),
        (
            "a negative against a negative bound",
            -2.0,
            "[<=-1]0;0",
            Some("2"),
        ),
        ("an equality condition", -3.0, "[=-3]0;0", Some("3")),
        (
            "a minus the section writes itself",
            -2.0,
            "[<0]-0.0;0.00",
            Some("-2.0"),
        ),
        (
            "a value no condition takes draws the fallback",
            5.0,
            "[>10]0;0.0;\"n/a\"",
            Some("n/a"),
        ),
        (
            "a negative falls to the second section",
            -1.0,
            "[>10]0;0.0;\"n/a\"",
            Some("1.0"),
        ),
        (
            "a positive through a condition-less first section",
            200.0,
            "0.00;[>100]#,##0",
            Some("200.00"),
        ),
        (
            "a value no section serves is declined",
            -5.0,
            "0.00;[>100]#,##0",
            None,
        ),
        (
            "a value both conditions miss is declined",
            -2.0,
            "[>=1]0;[>=0]0",
            None,
        ),
        (
            "a text-only section whose minus would be the reader's is declined",
            -1.0,
            "[>0]\"plus\";\"minus\"",
            None,
        ),
    ];

    #[test]
    fn unsupported_formats_come_back_as_none() {
        for (label, value, id, code, shown) in [
            (
                "a fraction beside a percent",
                1.5,
                164_u32,
                Some("# ?/?%"),
                None,
            ),
            ("an id beyond the table", 1.5, 999, None, None),
            (
                "a declared code wins over an unknown id",
                1.5,
                999,
                Some("0.0"),
                Some("1.5"),
            ),
        ] {
            assert_eq!(display(value, id, code, false).as_deref(), shown, "{label}");
        }
    }

    /// A format no value can be shown through is declined rather than rendered
    /// into a wrong or unrepresentable line: a code past what Excel stores, a
    /// section naming more placeholders than a display could hold, a value
    /// without a finite display at the section's precision, and a serial outside
    /// the domain a date or a duration has.
    #[test]
    fn a_format_or_value_with_no_display_is_declined() {
        let long_code = format!("\"{}\"0", "x".repeat(max_format_length()));
        assert_eq!(display(1.5, 164, Some(&long_code), false), None);
        let many_places = format!("0.{}", "0".repeat(max_placeholders() + 1));
        assert_eq!(display(1.5, 164, Some(&many_places), false), None);
        assert_eq!(
            display(1.5, 164, Some(&format!("0{}.0", "0".repeat(100))), false),
            None
        );
        assert_eq!(by_id(1e308, 2), None);
        assert_eq!(by_id(1e308, 9), None);
        assert_eq!(by_id(1e19, 14), None);
        assert_eq!(display(1e19, 164, Some("[h]"), false), None);
        // A magnitude no integer can hold as a display: declined, not rendered
        // into a line that could not be a cell's value.
        assert_eq!(display(f64::MAX, 164, Some("0.000"), false), None);
        // A decimal point outside the placeholders' run — a section whose whole
        // part is empty (`.00`), one with a literal where a fraction belongs
        // (`0.5`) or one naming two (`.0.0`) — is a layout whose dot and the part
        // around it would be dropped, so it is declined.
        for code in [".00", "0.5", "0.5%", "0.0.0", "0.", "#,##0."] {
            assert_eq!(display(0.5, 164, Some(code), false), None, "{code}");
        }
        assert_eq!(display(5.0, 164, Some("0.0.0"), false), None);
        // The exponent region is held to the same rule: the placeholders it prints
        // are one run, so a point between them (`0E+0.0`), a token between them
        // (`0E+0,0`) or a point outside the run, before the placeholders (`0E+.0`)
        // or after them (`0E+0.`), is declined.
        for code in ["0E+0.0", "0E+0,0", "0E+.0", "0E+0."] {
            assert_eq!(display(5.0, 164, Some(code), false), None, "{code}");
        }
        // A scientific mantissa's point is held to the same rule: one outside the
        // placeholders, or a second beside it, is declined too.
        for code in [".0E+0", "0.E+0", "0.0.0E+0", "#.E+0"] {
            assert_eq!(display(1234.0, 164, Some(code), false), None, "{code}");
        }
    }

    /// The 1900 system's zero date is `1900-01-00` — a day of nothing — and the conversion answers it
    /// as the day before the month's first rather than failing, which is what a formula asking what
    /// day it is on reads.
    #[test]
    fn the_zero_date_is_the_day_before_the_calendars_first() {
        assert_eq!(civil_date(0, false), Some((1900, 1, 0)));
        assert_eq!(days_from_civil(1900, 1, 0), days_from_civil(1899, 12, 31));
        assert_eq!(days_from_civil(1900, 3, 0), days_from_civil(1900, 2, 28));
    }

    /// The 1900 system counts from its own epoch, `1904` from its, and a section is spelled as the
    /// code writes it: the builtin date format is `m/d/yyyy`, so its own order and separators show.
    #[test]
    fn dates_follow_the_1900_system_by_default() {
        for (label, value, id, date1904, shown) in [
            ("a 1900 serial", 45000.0, 14_u32, false, "03-15-23"),
            ("the 1900 leap-day fiction", 60.0, 14, false, "02-29-00"),
            ("the day after the fiction", 61.0, 14, false, "03-01-00"),
            ("a 1904 serial", 45000.0, 14, true, "03-16-27"),
            ("the 1904 epoch", 0.0, 14, true, "01-01-04"),
            ("the zero date", 0.0, 14, false, "01-00-00"),
            ("a date and a time", 45000.5, 22, false, "3/15/23 12:00"),
            // A section naming no time shows none, though the value carries one.
            (
                "a date section with a time fraction",
                45000.5,
                14,
                false,
                "03-15-23",
            ),
        ] {
            assert_eq!(
                display(value, id, None, date1904).as_deref(),
                Some(shown),
                "{label}"
            );
        }
    }

    /// A date section's units are written at the width their run states, a month or a weekday by
    /// the name its run asks for, and the section's own literals where they stand.
    #[test]
    fn a_date_section_is_spelled_as_the_code_states_it() {
        for (label, value, code, shown) in [
            ("a short weekday", 45296.0, "ddd", "Fri"),
            ("a full weekday", 45296.0, "dddd", "Friday"),
            ("a short month", 45296.0, "mmm", "Jan"),
            ("a full month", 45296.0, "mmmm", "January"),
            ("a month's first letter", 45296.0, "mmmmm", "J"),
            (
                "the short month beside a weekday",
                45296.0,
                "ddd, d mmm yyyy",
                "Fri, 5 Jan 2024",
            ),
            (
                "a month in the middle of a date",
                45296.0,
                "d mmmm yyyy",
                "5 January 2024",
            ),
            ("a two-digit year", 45296.0, "yy", "24"),
            ("a one-digit month and day", 45296.0, "m/d/yyyy", "1/5/2024"),
            (
                "the same day in its own separators",
                45296.0,
                "yyyy-mm-dd",
                "2024-01-05",
            ),
            ("an am/pm marker", 45296.5, "h:mm AM/PM", "12:00 PM"),
            ("a one-letter marker", 45296.25, "h:mm A/P", "6:00 A"),
            (
                "a literal between the units",
                45296.0,
                "\"on \"d mmmm",
                "on 5 January",
            ),
        ] {
            assert_eq!(
                display(value, 164, Some(code), false).as_deref(),
                Some(shown),
                "{label}"
            );
        }
    }

    /// A time-only section prints the units it names, and nothing it does not.
    #[test]
    fn time_only_sections_print_the_units_they_name() {
        for (label, value, id, shown) in [
            ("a half day is noon", 0.5, 20_u32, "12:00"),
            ("minutes and seconds alone", 1805.0 / 86_400.0, 45, "30:05"),
        ] {
            assert_eq!(by_id(value, id).as_deref(), Some(shown), "{label}");
        }
    }

    /// A section naming fractional seconds shows them, and the section's own
    /// precision decides the rounding — a `mm:ss.0` rounds at the tenth of a
    /// second, a `hh:mm:ss` at the second — while an elapsed unit counts the whole
    /// span, however long.
    #[test]
    fn a_section_naming_fractional_seconds_shows_them() {
        for (label, value, id, code, shown) in [
            (
                "a tenth of a second rounds at the tenth",
                0.500_046_3,
                47_u32,
                None,
                "00:04.0",
            ),
            (
                "seconds alone round at the second",
                0.500_046_3,
                45,
                None,
                "00:04",
            ),
            (
                "three fractional digits",
                4.492 / 86_400.0,
                164,
                Some("hh:mm:ss.000"),
                "00:00:04.492",
            ),
            (
                "an elapsed hour keeps its tenth",
                1.5,
                164,
                Some("[h]:mm:ss.0"),
                "36:00:00.0",
            ),
        ] {
            assert_eq!(
                display(value, id, code, false).as_deref(),
                Some(shown),
                "{label}"
            );
        }
    }

    #[test]
    fn a_negative_date_serial_is_declined() {
        for (label, value, id) in [
            ("a negative serial", -1.0, 14_u32),
            ("a negative serial with a clock", -0.5, 22),
        ] {
            assert_eq!(by_id(value, id), None, "{label}");
        }
    }

    /// A fraction section shows the whole part the section names and the closest fraction its
    /// denominator placeholders hold — at most nine for `?` and ninety-nine for `??` — or the
    /// denominator the section writes itself. A value with no fractional part leaves the fraction's
    /// field blank, and a section finer than three denominator places is declined.
    #[test]
    fn a_fraction_section_shows_a_whole_part_and_the_closest_fraction() {
        for (label, value, id, code, shown) in [
            (
                "a mixed fraction",
                1.5,
                164_u32,
                Some("# ?/?"),
                Some("1 1/2"),
            ),
            ("the builtin fraction", 1.5, 12, None, Some("1 1/2")),
            (
                "a fraction with no whole part",
                0.5,
                164,
                Some("?/?"),
                Some("1/2"),
            ),
            (
                "an improper fraction names the value",
                1.5,
                164,
                Some("?/?"),
                Some("3/2"),
            ),
            (
                "the closest fraction two places hold",
                2.14159,
                164,
                Some("# ??/??"),
                Some("2 14/99"),
            ),
            (
                "a written denominator is kept",
                1.5,
                164,
                Some("# ?/16"),
                Some("1 8/16"),
            ),
            (
                "a written denominator of an improper fraction",
                1.5,
                164,
                Some("?/16"),
                Some("24/16"),
            ),
            (
                "a whole value leaves the field blank",
                3.0,
                164,
                Some("# ?/?"),
                Some("3"),
            ),
            (
                "a fraction rounding to one carries into the whole",
                1.999,
                164,
                Some("# ?/?"),
                Some("2"),
            ),
            (
                "a forced whole part prints its zero",
                0.5,
                164,
                Some("0 ?/?"),
                Some("0 1/2"),
            ),
            (
                "a minus is the reader's",
                -1.5,
                164,
                Some("# ?/?"),
                Some("-1 1/2"),
            ),
            (
                "a literal after the fraction",
                1.5,
                164,
                Some("# ?/? \"in\""),
                Some("1 1/2 in"),
            ),
            (
                "a denominator finer than a cell shows",
                1.5,
                164,
                Some("# ????/????"),
                None,
            ),
        ] {
            assert_eq!(display(value, id, code, false).as_deref(), shown, "{label}");
        }
    }

    /// The minus the reader writes follows the cell's own number and the section's
    /// own text: a digit standing in that text (`"v1 "0`) is no number of the
    /// cell's, and a minus standing there is not written a second time.
    #[test]
    fn the_reader_writes_the_minus_only_where_no_section_does() {
        for (label, value, code, shown) in [
            ("a literal digit is no number", -0.4, "\"v1 \"0", "v1 0"),
            ("the reader writes the minus", -1.4, "\"v1 \"0", "-v1 1"),
            (
                "a minus in the section's own text",
                -2.0,
                "-$0.00",
                "-$2.00",
            ),
        ] {
            assert_eq!(
                display(value, 164, Some(code), false).as_deref(),
                Some(shown),
                "{label}"
            );
        }
    }

    /// The point a section names stands even when the value shows no digit behind
    /// it, and a zero scientific mantissa is laid out to the section's own integer
    /// width: one whose width would widen the zero is declined rather than shown
    /// with a mantissa Excel would fill, while one whose integer run is all `0`
    /// keeps its zero.
    #[test]
    fn a_named_point_stands_and_a_zero_mantissa_follows_its_width() {
        for (label, value, id, code, shown) in [
            (
                "the point stands alone",
                1.0,
                164_u32,
                Some("#.#####"),
                Some("1."),
            ),
            (
                "a zero value still names its point",
                0.0,
                164,
                Some("#.#####"),
                Some("."),
            ),
            (
                "a fraction with no integer",
                0.5,
                164,
                Some("#.##"),
                Some(".5"),
            ),
            (
                "a grouped whole part leaves its point",
                1000.0,
                164,
                Some("#,##0.##"),
                Some("1,000."),
            ),
            (
                "a zero mantissa whose width would widen it is declined",
                0.0,
                48,
                None,
                None,
            ),
            (
                "a zero mantissa keeps its integer run",
                0.0,
                11,
                None,
                Some("0.00E+00"),
            ),
        ] {
            assert_eq!(display(value, id, code, false).as_deref(), shown, "{label}");
        }
    }

    /// A literal standing *between* the placeholders keeps its place among the
    /// digits — a phone number or an identifier is never rendered as its digits
    /// followed by the format's punctuation — and a `*` fill contributes nothing.
    /// The `@` text placeholder has no text to stand for in a cell holding a
    /// number, so the caller shows the stored value instead.
    #[test]
    fn a_literal_between_placeholders_lays_out_with_the_digits() {
        let phone = "[<=9999999]###-####;(###) ###-####";
        for (label, value, id, code, shown) in [
            (
                "a phone number",
                5_551_234.0,
                164_u32,
                Some(phone),
                Some("555-1234"),
            ),
            (
                "a parenthesised phone number",
                5_551_234_567.0,
                164,
                Some(phone),
                Some("(555) 123-4567"),
            ),
            (
                "an identifier",
                123_456_789.0,
                164,
                Some("000-00-0000"),
                Some("123-45-6789"),
            ),
            (
                "a percent keeps its place among the digits",
                1.0,
                164,
                Some("0%00"),
                Some("1%00"),
            ),
            (
                "a percent with no digit to hold it",
                5.0,
                164,
                Some("0%0"),
                None,
            ),
            (
                "an escaped prefix",
                1234.5,
                164,
                Some("\\$#,##0.00"),
                Some("$1,234.50"),
            ),
            (
                "a quoted suffix",
                -1234.5,
                164,
                Some("#,##0.00\" kr\""),
                Some("-1,234.50 kr"),
            ),
            (
                "a fill contributes nothing",
                5_551_234.0,
                164,
                Some("###-####* "),
                Some("555-1234"),
            ),
            ("a text-only builtin section", 1.5, 49, None, None),
            ("a text placeholder beside text", 1.5, 164, Some("@"), None),
            (
                "a text placeholder after text",
                1.5,
                164,
                Some("pre @"),
                None,
            ),
        ] {
            assert_eq!(display(value, id, code, false).as_deref(), shown, "{label}");
        }
    }

    /// An over-wide value, an under-wide one, a fractional part and a grouping
    /// comma are all layouts this reader cannot put the digits into, so they are
    /// declined rather than shown as a shorter, longer, ungrouped or misplaced number.
    #[test]
    fn a_layered_body_declines_what_it_cannot_hold() {
        for (label, value, code) in [
            ("more digits than places", 1_234_567_890.0, "000-00-0000"),
            ("a value wider than the layout", 12_345_678.0, "###-####"),
            (
                "a value wider than a parenthesised layout",
                55_512_345_678.0,
                "(###) ###-####",
            ),
            (
                "fewer digits than places, so no literal keeps its neighbour",
                123.0,
                "###-####",
            ),
            (
                "a literal with no digits beside it",
                5_551_234.0,
                "(###) ###-####",
            ),
            ("a grouping comma in a layered body", 12_345.0, "#,##0-#"),
            ("a fraction in a layered body", 1234.5, "##-###.0"),
        ] {
            assert_eq!(display(value, 164, Some(code), false), None, "{label}");
        }
    }

    /// A section with no placeholder at all is a format's own wording, and only
    /// the text its author asked for is shown: a quoted or escaped literal is text
    /// the format prints, while an unquoted run, a lone marker or a directive is a
    /// format string this reader does not know, so it is declined rather than
    /// passed off as the cell's value.
    #[test]
    fn a_placeholder_less_section_is_text_only_when_the_format_asks_for_it() {
        for (label, value, code, shown) in [
            ("a quoted text section", -5.0, "0;\"neg\"", Some("neg")),
            ("a quoted literal", 5.0, "\"-\"", Some("-")),
            ("a date-format code", 5.0, "[$-419]ДД.ММ.ГГГГ", None),
            ("General names no placeholder", 5.0, "General", None),
            ("padding does not hide General", 5.0, " General ", None),
            ("a repeated General", 5.0, "General;General", None),
            ("a lone percent", 5.0, "%", None),
            ("a lone comma", 5.0, ",", None),
            ("a lone directive", 5.0, "[$USD-409]", None),
        ] {
            assert_eq!(
                display(value, 164, Some(code), false).as_deref(),
                shown,
                "{label}"
            );
        }
    }
}
