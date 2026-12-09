//! The theme both OOXML families state: the faces a document's own theme names for each slot and for
//! each script.
//!
//! `word/theme/theme1.xml` and `ppt/theme/theme1.xml` hold the same `a:themeElements/a:fontScheme`, so
//! one reader answers both arms. A run names a face either directly — `w:ascii="Calibri"`,
//! `<a:latin typeface="Calibri"/>` — or by a reference to the theme, which both formats spell two
//! ways: an attribute beside the name (`w:asciiTheme="minorHAnsi"`) and the `+mn-lt` form a producer
//! writes in the name itself. Both mean the theme's own typeface for that slot, so both are resolved
//! here rather than looked up as family names.
//!
//! A theme also names one face per script — `<a:font script="Hans" typeface="等线"/>` — which is where
//! a real document names its Chinese, Japanese or Arabic face: a run that leaves a slot to the theme
//! is drawn in the script's own face rather than in the slot the theme leaves empty. The set the
//! run's reference named answers first and the other set second, because a run that names the major
//! set's Chinese face means that one and a run that names nothing still needs a face.
//!
//! A theme's colour scheme, `a:themeElements/a:clrScheme`, is the twelve colours a deck's own
//! `a:schemeClr` names — which colour a logical slot like `tx1` means is the presentation arm's
//! question, decided by the master's colour map, so [`Palette`] reads the scheme and nothing else.

use std::collections::BTreeMap;

use super::package::Package;
use super::page::{self, Colour};
use crate::font::set::Named;
use crate::font::unicode::{self, Slot};

/// The faces a document's theme states, for its major and minor font sets.
#[derive(Default, Clone)]
pub(crate) struct Theme {
    major: FontSet,
    minor: FontSet,
}

/// One of a theme's two font sets: its three slots and the face it states for each script.
#[derive(Default, Clone)]
struct FontSet {
    /// The set's Latin face.
    latin: Option<String>,
    /// Its East Asian face.
    east_asian: Option<String>,
    /// Its complex-script face.
    complex: Option<String>,
    /// The face it states for each script, by the tag the theme names it under.
    scripts: Vec<(String, String)>,
}

impl Theme {
    /// The theme `part` states, or an empty one when the package holds none.
    ///
    /// The two font sets stand inside the theme's font scheme, `a:themeElements/a:fontScheme`, which
    /// is where the format puts them: a lookup of the root's own children would find neither and a
    /// document's theme reference would resolve to nothing.
    pub(crate) fn read(package: &Package<'_>, part: &str) -> Self {
        let mut theme = Self::default();
        let Some(root) = package.tree(part) else {
            return theme;
        };
        for (name, set) in [
            ("a:majorFont", &mut theme.major),
            ("a:minorFont", &mut theme.minor),
        ] {
            let Some(fonts) = root.find(name) else {
                continue;
            };
            let typeface = |element: &str| {
                fonts
                    .child(element)
                    .and_then(|face| face.attribute("typeface"))
                    .filter(|name| !name.is_empty())
                    .map(str::to_string)
            };
            set.latin = typeface("a:latin");
            set.east_asian = typeface("a:ea");
            set.complex = typeface("a:cs");
            set.scripts = fonts
                .children_named("a:font")
                .filter_map(|font| {
                    let script = font
                        .attribute("script")
                        .filter(|script| !script.is_empty())?;
                    let face = font.attribute("typeface").filter(|face| !face.is_empty())?;
                    Some((script.to_string(), face.to_string()))
                })
                .collect();
        }
        theme
    }

    /// The face `name` resolves to: a theme reference's own typeface, or the name as it stands.
    ///
    /// `None` only for a reference the theme states no face for — a document that names the theme's
    /// East Asian slot of a theme that leaves it empty names no face at all.
    pub(crate) fn resolve(&self, name: &str) -> Option<String> {
        let Some((set, slot)) = reference(name) else {
            return Some(name.to_string());
        };
        let fonts = match set {
            Set::Major => &self.major,
            Set::Minor => &self.minor,
        };
        match slot {
            Slot::Latin => fonts.latin.clone(),
            Slot::EastAsian => fonts.east_asian.clone(),
            Slot::Complex => fonts.complex.clone(),
        }
    }

    /// The face the theme states for `script`, by the script's own tag, read from `set` first: a
    /// `+mn-*` reference takes the minor set and a `+mj-*` one the major, and the other set answers
    /// only when the run's own states nothing for the script.
    pub(crate) fn script(&self, script: &str, set: Set) -> Option<String> {
        let mut tags: Vec<&'static str> = Vec::new();
        match script {
            // A Han character does not say which of the East Asian groups a document meant, so every
            // tag it could have written is tried in turn.
            "Han" => tags.extend(["Hans", "Hant", "Jpan"]),
            "Hiragana" | "Katakana" => tags.push("Jpan"),
            // Korean is named by one tag; the East Asian groups beside it name Chinese, which is not
            // the script a Hangul character states.
            "Hangul" => tags.push("Hang"),
            _ => tags.extend(crate::font::unicode::iso_tag(script)),
        }
        let sets = match set {
            Set::Major => [&self.major, &self.minor],
            Set::Minor => [&self.minor, &self.major],
        };
        for fonts in sets {
            for tag in &tags {
                if let Some((_, face)) = fonts.scripts.iter().find(|(named, _)| named == tag) {
                    return Some(face.clone());
                }
            }
        }
        None
    }

    /// Whether the theme names a face per script at all, which is what makes a run's own text decide
    /// its face: a theme stating none needs no run read.
    pub(crate) fn states_scripts(&self) -> bool {
        !self.major.scripts.is_empty() || !self.minor.scripts.is_empty()
    }

    /// The faces the theme's minor set states, as the three slots a run names: the last place a run
    /// that states no face takes its slot from, which is the theme's own default for body text.
    pub(crate) fn minor(&self) -> Named {
        Named {
            latin: self.minor.latin.clone(),
            east_asian: self.minor.east_asian.clone(),
            complex: self.minor.complex.clone(),
            ..Named::default()
        }
    }
}

/// The colours a theme's colour scheme states, by the slot it names each under: `dk1`, `lt1`, `dk2`,
/// `lt2`, `accent1`…`accent6`, `hlink` and `folHlink`.
///
/// A deck rarely states a colour of its own: a shape states `a:schemeClr val="tx1"` and the scheme —
/// through the master's colour map — decides what that is. A slot the theme states no colour for is
/// absent, so a colour the deck cannot resolve stays unresolved rather than becoming an invented one.
#[derive(Default)]
pub(crate) struct Palette {
    slots: BTreeMap<String, Colour>,
}

impl Palette {
    /// The colour scheme `part` states, or an empty one when the package holds none.
    ///
    /// The slots stand inside `a:themeElements/a:clrScheme`, and each states its colour either as an
    /// RGB triple or as a system colour whose `lastClr` is the one the scheme was authored with.
    pub(crate) fn read(package: &Package<'_>, part: &str) -> Self {
        let mut palette = Self::default();
        let Some(root) = package.tree(part) else {
            return palette;
        };
        let Some(scheme) = root
            .child("a:themeElements")
            .and_then(|elements| elements.child("a:clrScheme"))
        else {
            return palette;
        };
        for slot in &scheme.children {
            let colour = slot
                .child("a:srgbClr")
                .and_then(|colour| page::colour(colour.attribute("val")))
                .or_else(|| {
                    slot.child("a:sysClr")
                        .and_then(|colour| page::colour(colour.attribute("lastClr")))
                });
            if let Some(colour) = colour {
                palette
                    .slots
                    .insert(slot.name.trim_start_matches("a:").to_string(), colour);
            }
        }
        palette
    }

    /// The colour the scheme states for `slot`.
    pub(crate) fn get(&self, slot: &str) -> Option<Colour> {
        self.slots.get(slot).copied()
    }
}

/// Which of a theme's two font sets a reference names: a run states `+mn-…` for the minor set and
/// `+mj-…` for the major, and the script's own face is read from the set it named.
#[derive(Clone, Copy)]
pub(crate) enum Set {
    /// `a:majorFont`, which a document's headings name.
    Major,
    /// `a:minorFont`, which body text names and a run that names no theme reference takes.
    Minor,
}

impl Set {
    /// The set a theme reference names, by the spellings [`reference`] accepts: a reference to the
    /// major set's slots is the major set, and every other name — a reference the theme states no
    /// face for, or no reference at all — takes the minor one.
    pub(crate) fn of(name: &str) -> Self {
        reference(name).map_or(Self::Minor, |(set, _)| set)
    }
}

/// The set and the slot a theme reference names, by every spelling both formats write one in: the
/// `+mn-…`/`+mj-…` form a producer writes in the name itself, and the `minorHAnsi`/`majorEastAsia`
/// form it writes in an attribute beside it. `None` for a name that is not a theme reference, which
/// is a face's own name.
///
/// One function decides both, so a spelling added here is a spelling [`Theme::resolve`] and
/// [`Set::of`] both know: the two answers can never disagree about what a reference means.
fn reference(name: &str) -> Option<(Set, Slot)> {
    let (set, slot) = match name {
        "+mn-lt" | "minorHAnsi" | "minorAscii" => (Set::Minor, Slot::Latin),
        "+mj-lt" | "majorHAnsi" | "majorAscii" => (Set::Major, Slot::Latin),
        "+mn-ea" | "minorEastAsia" => (Set::Minor, Slot::EastAsian),
        "+mj-ea" | "majorEastAsia" => (Set::Major, Slot::EastAsian),
        "+mn-cs" | "minorBidi" => (Set::Minor, Slot::Complex),
        "+mj-cs" | "majorBidi" => (Set::Major, Slot::Complex),
        _ => return None,
    };
    Some((set, slot))
}

/// The first character of `text` that belongs to a script of its own, and that script's name.
///
/// A space, a digit or a punctuation mark belongs to the text around it rather than to a script, so
/// the walk looks past them to the first character that states one.
pub(crate) fn script_of(text: &str) -> Option<(char, &'static str)> {
    text.chars().find_map(|character| {
        let script = unicode::script(character);
        (!matches!(script, "Common" | "Inherited" | "Unknown")).then_some((character, script))
    })
}

/// The slot a run's own text draws from and the face the theme states for the script it is written
/// in: the first character that belongs to a script of its own decides the slot, `stated` answers
/// the set the run's own reference for that slot names, and the theme's script entry for that set is
/// the face.
///
/// `None` when the run's text states no script, when the run states a family of its own rather than
/// a reference to the theme — `stated` answers `None` for that, because a family the run names keeps
/// its slot — or when the theme states no face for the script. One function decides both families'
/// answer, so a Word run's `w:eastAsiaTheme` and a drawing's `+mn-ea` are read the same way.
pub(crate) fn scripted(
    theme: &Theme,
    text: &str,
    stated: impl FnOnce(Slot) -> Option<Set>,
) -> Option<(Slot, String)> {
    if !theme.states_scripts() {
        return None;
    }
    let (character, script) = script_of(text)?;
    let slot = unicode::slot(character);
    let face = theme.script(script, stated(slot)?)?;
    Some((slot, face))
}

/// `named` with `face` in the slot `slot`: the theme's face for a run's script fills the slot that
/// script draws from, and leaves the run's other two slots as it stated them.
pub(crate) fn set_slot(named: &mut Named, slot: Slot, face: String) {
    match slot {
        Slot::Latin => named.latin = Some(face),
        Slot::EastAsian => named.east_asian = Some(face),
        Slot::Complex => named.complex = Some(face),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A theme part stating the two font sets a test names.
    fn part(major: &str, minor: &str) -> Vec<(String, Vec<u8>)> {
        vec![(
            "ppt/theme/theme1.xml".to_string(),
            format!(
                "<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">\
                 <a:themeElements><a:fontScheme name=\"Test\">\
                 <a:majorFont>{major}</a:majorFont><a:minorFont>{minor}</a:minorFont>\
                 </a:fontScheme></a:themeElements></a:theme>"
            )
            .into_bytes(),
        )]
    }

    /// The theme a test's parts state, read from `part`.
    fn read_theme(parts: &[(String, Vec<u8>)], part: &str) -> Theme {
        Theme::read(&Package::new(parts), part)
    }

    #[test]
    fn a_theme_reference_reads_the_font_set_it_names() {
        // `+mj-…` names the theme's major set and `+mn-…` its minor: a run's `+mj-ea` takes the major
        // set's Chinese face — the one a deck's headings are drawn in — and the set the run did not
        // name answers only when its own states nothing for the script.
        let parts = part(
            concat!(
                r#"<a:latin typeface="Major Latin"/>"#,
                r#"<a:font script="Hans" typeface="Major Han"/>"#,
                r#"<a:font script="Hant" typeface="Major Traditional Chinese"/>"#,
            ),
            concat!(
                r#"<a:latin typeface="Minor Latin"/>"#,
                r#"<a:font script="Hans" typeface="Minor Han"/>"#,
                r#"<a:font script="Hang" typeface="Minor Korean"/>"#,
            ),
        );
        let theme = read_theme(&parts, "ppt/theme/theme1.xml");
        assert_eq!(
            theme.script("Han", Set::Major).as_deref(),
            Some("Major Han")
        );
        assert_eq!(
            theme.script("Han", Set::Minor).as_deref(),
            Some("Minor Han")
        );
        assert_eq!(
            theme.script("Hangul", Set::Minor).as_deref(),
            Some("Minor Korean")
        );
        assert_eq!(theme.resolve("+mn-lt").as_deref(), Some("Minor Latin"));
        assert_eq!(theme.resolve("+mj-lt").as_deref(), Some("Major Latin"));
        // The stated set answers before the other one: the major set states no Korean face, so a
        // major reference takes the minor set's.
        assert_eq!(
            theme.script("Hangul", Set::Major).as_deref(),
            Some("Minor Korean")
        );

        // A Hangul character is not a Chinese one: a theme stating only Chinese faces states no
        // Korean face, rather than drawing Korean text in the traditional Chinese one.
        let chinese = part(
            r#"<a:font script="Hant" typeface="Major Traditional Chinese"/>"#,
            r#"<a:font script="Hant" typeface="Minor Traditional Chinese"/>"#,
        );
        assert_eq!(
            read_theme(&chinese, "ppt/theme/theme1.xml").script("Hangul", Set::Minor),
            None
        );
    }

    #[test]
    fn a_name_resolves_to_the_theme_s_face_or_stands_as_it_is() {
        // The same theme is named by four spellings of two references, and a family name is a family
        // name: resolving it here would look the document's own statement up as a reference.
        let parts = part(
            r#"<a:latin typeface="Major Latin"/><a:ea typeface="Major East Asian"/>"#,
            r#"<a:latin typeface="Minor Latin"/><a:cs typeface="Minor Complex"/>"#,
        );
        let theme = read_theme(&parts, "ppt/theme/theme1.xml");
        for reference in ["+mn-lt", "minorHAnsi", "minorAscii"] {
            assert_eq!(
                theme.resolve(reference).as_deref(),
                Some("Minor Latin"),
                "{reference}"
            );
        }
        for reference in ["+mj-ea", "majorEastAsia"] {
            assert_eq!(
                theme.resolve(reference).as_deref(),
                Some("Major East Asian"),
                "{reference}"
            );
        }
        for reference in ["+mn-cs", "minorBidi"] {
            assert_eq!(
                theme.resolve(reference).as_deref(),
                Some("Minor Complex"),
                "{reference}"
            );
        }
        assert_eq!(theme.resolve("Calibri").as_deref(), Some("Calibri"));
        // A reference the theme states no face for names no face, rather than the reference itself.
        assert_eq!(theme.resolve("+mj-cs"), None);
        // The theme's minor set is what a run naming nothing falls back to.
        assert_eq!(theme.minor().latin.as_deref(), Some("Minor Latin"));
        assert_eq!(theme.minor().complex.as_deref(), Some("Minor Complex"));
    }

    #[test]
    fn a_script_s_tag_is_the_iso_code_icu_states() {
        // The tag is ICU's, not a table here: the scripts a theme can name are the scripts Unicode
        // states, and a renamed one is still resolved.
        assert_eq!(crate::font::unicode::iso_tag("Arabic"), Some("Arab"));
        assert_eq!(crate::font::unicode::iso_tag("Georgian"), Some("Geor"));
        assert_eq!(crate::font::unicode::iso_tag("Devanagari"), Some("Deva"));
        // Scripts the hand-written table never held, and one it could not have kept in step.
        assert_eq!(crate::font::unicode::iso_tag("Coptic"), Some("Copt"));
        assert_eq!(crate::font::unicode::iso_tag("Glagolitic"), Some("Glag"));
        assert_eq!(crate::font::unicode::iso_tag("Old_Italic"), Some("Ital"));
        // A script of no tag of its own, and a name that is no script at all.
        assert_eq!(crate::font::unicode::iso_tag("Unknown"), Some("Zzzz"));
        assert_eq!(crate::font::unicode::iso_tag("no such script"), None);
    }

    #[test]
    fn the_script_a_run_s_text_is_in_is_the_first_that_states_one() {
        assert_eq!(script_of("42 %  "), None);
        assert_eq!(script_of("42% مرحبا"), Some(('م', "Arabic")));
        assert_eq!(script_of("42% שלום"), Some(('ש', "Hebrew")));
    }
}
