//! The one reader of `[Content_Types].xml`: its `Override` and `Default` declarations and the
//! content type each part resolves to.

use super::PartSource;
use crate::package::Entry;
use crate::package::family::CONTENT_TYPES;
use crate::support::{any_prefix, element_pattern};
use std::collections::HashSet;

/// One `Override` or `Default` declaration, in document order.
pub(crate) struct ContentTypes {
    /// `Override` entries: `PartName` without its leading slash, and `ContentType`.
    pub(crate) overrides: Vec<(String, String)>,
    /// `Default` entries: `Extension` and `ContentType`.
    pub(crate) defaults: Vec<(String, String)>,
}

impl ContentTypes {
    /// Read the package's content-type part once. A missing or unreadable part yields no
    /// declarations.
    pub(crate) fn load<A: PartSource>(archive: &mut A) -> Self {
        match archive.read(CONTENT_TYPES) {
            Entry::Bytes(bytes) => Self::parse(&bytes),
            Entry::Missing | Entry::Unreadable => Self {
                overrides: Vec::new(),
                defaults: Vec::new(),
            },
        }
    }

    /// The content type one part resolves to: its override, else the first default its extension
    /// matches.
    pub(crate) fn of_part<'a>(&'a self, part: &str) -> Option<&'a str> {
        if let Some((_, content_type)) = self.overrides.iter().find(|(name, _)| name == part) {
            return Some(content_type.as_str());
        }
        let extension = std::path::Path::new(part)
            .extension()
            .and_then(|extension| extension.to_str())?;
        self.defaults
            .iter()
            .find(|(candidate, _)| candidate.eq_ignore_ascii_case(extension))
            .map(|(_, content_type)| content_type.as_str())
    }

    /// Parse a content-type part. A part that is not XML yields no declarations.
    pub(crate) fn parse(bytes: &[u8]) -> Self {
        let text = String::from_utf8_lossy(bytes);
        let overrides = elements(&text, "Override")
            .into_iter()
            .filter_map(|tag| {
                let part = part_name(&tag)?;
                let content_type = crate::support::attribute_value_any_quote(&tag, "ContentType")?;
                Some((part.to_owned(), content_type.to_owned()))
            })
            .collect();
        let defaults = elements(&text, "Default")
            .into_iter()
            .filter_map(|tag| {
                let extension = crate::support::attribute_value_any_quote(&tag, "Extension")?;
                let content_type = crate::support::attribute_value_any_quote(&tag, "ContentType")?;
                Some((extension.to_owned(), content_type.to_owned()))
            })
            .collect();
        Self {
            overrides,
            defaults,
        }
    }

    /// Each archive part's content type, in `names` order, as the fill reads the list: overrides
    /// first, then the first default each part matches, and the empty type for a part neither
    /// names.
    pub(crate) fn declared_types(&self, names: &[String]) -> Vec<(String, String)> {
        let mut files: Vec<(String, String)> = Vec::new();
        for (part, content_type) in &self.overrides {
            set_type(&mut files, part, content_type);
        }
        for name in names {
            for (extension, content_type) in &self.defaults {
                if name.ends_with(extension) && !holds(&files, name) && name != CONTENT_TYPES {
                    set_type(&mut files, name, content_type);
                }
            }
            if !holds(&files, name) {
                set_type(&mut files, name, "");
            }
        }
        files
    }
}

/// Set `name`'s content type, keeping the position it first held.
pub(crate) fn set_type(files: &mut Vec<(String, String)>, name: &str, content_type: &str) {
    match files.iter_mut().find(|(held, _)| held == name) {
        Some((_, held)) => *held = content_type.to_string(),
        None => files.push((name.to_string(), content_type.to_string())),
    }
}

/// Whether `files` already holds a type for `name`.
fn holds(files: &[(String, String)], name: &str) -> bool {
    files.iter().any(|(held, _)| held == name)
}

/// Every `element` of `xml`, in document order, in both the self-closing and paired shapes, under
/// any namespace prefix.
fn elements(xml: &str, element: &str) -> Vec<String> {
    content_type_pattern(element)
        .find_iter(xml)
        .map(|found| found.as_str().to_owned())
        .collect()
}

/// The `<Override>` a package already declares for `part`, as the span it sits at: OPC gives a
/// part one content type, so this is the declaration no caller may add a second of.
pub(crate) fn override_span(xml_text: &str, part: &str) -> Option<(usize, usize)> {
    override_spans(xml_text, &[part]).into_iter().next()
}

/// The spans of every `<Override>` declaring a part in `parts`, in document order — the same
/// declaration [`override_span`] finds one by.
pub(crate) fn override_spans(xml_text: &str, parts: &[impl AsRef<str>]) -> Vec<(usize, usize)> {
    if parts.is_empty() {
        return Vec::new();
    }
    let wanted: HashSet<String> = parts
        .iter()
        .map(|part| part.as_ref().to_ascii_lowercase())
        .collect();
    let mut lowered = String::new();
    override_pattern()
        .find_iter(xml_text)
        .filter(|found| {
            declares(found.as_str(), |candidate| {
                lowered.clear();
                lowered.push_str(candidate);
                lowered.make_ascii_lowercase();
                wanted.contains(&lowered)
            })
        })
        .map(|found| (found.start(), found.end()))
        .collect()
}

fn content_type_pattern(local: &str) -> std::sync::Arc<regex::Regex> {
    element_pattern(&any_prefix(local))
}

fn override_pattern() -> std::sync::Arc<regex::Regex> {
    content_type_pattern("Override")
}

/// An `Override` tag's `PartName` without its leading slash.
fn part_name(tag: &str) -> Option<&str> {
    let part = crate::support::attribute_value_any_quote(tag, "PartName")?;
    Some(part.strip_prefix('/').unwrap_or(part))
}

fn declares(tag: &str, matches: impl FnMut(&str) -> bool) -> bool {
    part_name(tag).is_some_and(matches)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrides_win_over_defaults_and_the_fill_keeps_its_suffix_match() {
        let types = ContentTypes::parse(
            br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="d"/><Override PartName="/a.xml" ContentType="o"/></Types>"#,
        );
        let names = vec![
            "a.xml".to_owned(),
            "b.xml".to_owned(),
            CONTENT_TYPES.to_owned(),
        ];
        let declared = types.declared_types(&names);
        assert_eq!(declared[0], ("a.xml".to_owned(), "o".to_owned()));
        assert_eq!(declared[1], ("b.xml".to_owned(), "d".to_owned()));
        assert_eq!(declared[2], (CONTENT_TYPES.to_owned(), String::new()));
    }

    #[test]
    fn an_override_span_matches_paired_and_prefixed_declarations() {
        let xml = r#"<ct:Types xmlns:ct="urn:ct"><ct:Override PartName="/word/Pair.xml" ContentType="a">ignored</ct:Override><ct:Override PartName="/word/prefixed.xml" ContentType="b"/></ct:Types>"#;
        let (start, end) = override_span(xml, "word/pair.xml").expect("a paired span");
        assert_eq!(
            &xml[start..end],
            r#"<ct:Override PartName="/word/Pair.xml" ContentType="a">ignored</ct:Override>"#
        );
        assert!(override_span(xml, "word/PREFixed.xml").is_some());
        let spans = override_spans(xml, &["word/pair.xml", "word/prefixed.xml"]);
        assert_eq!(spans.len(), 2);
    }
}
