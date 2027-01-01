//! A document's table of contents, as the edit has to respect it.
//!
//! The table's entries and the page numbers beside them are that field's own result, which no edit
//! addresses; a heading the table lists is protected from editing, keyed on the `_Toc` bookmarks the
//! table writes into the document, and a heading level the table covers but does not list is
//! reported rather than silently changed.

use std::sync::{Arc, LazyLock};

use regex::Regex;

use super::super::js_trim;
use super::super::quoted;
use super::text;
use crate::operation::Failure;
use crate::vocabulary::heading_levels;
use crate::vocabulary::vocabulary;
use crate::writing::xml;

/// A field's own instruction as its elements spell it, or `""` for a field stating none. The
/// instruction is trimmed by JavaScript's own whitespace set, which differs from Rust's at U+0085
/// and U+FEFF.
fn field_instruction(field: &str) -> String {
    let spelled: String = xml::local_text_pattern("instrText")
        .captures_iter(field)
        .filter_map(|captures| captures.get(1))
        .map(|found| found.as_str())
        .collect();
    let spelled = js_trim(&spelled);
    if !spelled.is_empty() {
        return spelled.to_string();
    }
    let simple = xml::element_edges_local(field, "fldSimple")
        .and_then(|edges| xml::local_attribute_value(edges.open, "instr"));
    simple.map_or_else(String::new, |found| {
        js_trim(&xml::xml_unescape(found)).to_string()
    })
}

/// Every field of a part whose instruction starts with `TOC`.
fn contents_fields(xml_text: &str) -> Vec<String> {
    static TOC: LazyLock<Arc<Regex>> = LazyLock::new(|| xml::pattern("^TOC\\b".to_string()));
    text::field_regions(xml_text)
        .into_iter()
        .map(|(start, end)| xml_text[start..end].to_string())
        .filter(|field| TOC.is_match(&field_instruction(field)))
        .collect()
}

/// Whether the part carries a table of contents at all.
pub(super) fn docx_has_contents(xml_text: &str) -> bool {
    !contents_fields(xml_text).is_empty()
        || xml::local_tag_pattern("docPartGallery")
            .find_iter(xml_text)
            .any(|found| {
                let tag = found.as_str();
                !tag.starts_with("</")
                    && xml::local_attribute_value(tag, "val") == Some("Table of Contents")
            })
}

/// Whether the part carries a table of contents or a cached page-reference result an edit does not
/// recompute.
pub(super) fn docx_has_cached_fields(xml_text: &str) -> bool {
    static PAGES: LazyLock<Arc<Regex>> =
        LazyLock::new(|| xml::pattern(r"^(?:PAGE|PAGEREF|NUMPAGES|SECTIONPAGES)\b".to_string()));
    docx_has_contents(xml_text)
        || text::field_regions(xml_text)
            .into_iter()
            .map(|(start, end)| xml_text[start..end].to_string())
            .any(|field| PAGES.is_match(&field_instruction(&field)))
}

/// Whether a table of contents' own field holds `needle` — its entries' text and the page numbers
/// beside them, which the writer wrote as that field's result rather than as runs of the body.
pub(super) fn docx_contents_holds(xml_text: &str, needle: &str) -> bool {
    contents_fields(xml_text)
        .iter()
        .any(|field| text::spelled_text(field).contains(needle))
}

/// Whether a paragraph's own markup is one the table of contents lists: the writer wraps each
/// heading it writes an entry for in a `_Toc` bookmark.
pub(super) fn toc_listed(paragraph: &str) -> bool {
    xml::local_tag_pattern("bookmarkStart")
        .find_iter(paragraph)
        .any(|found| {
            let tag = found.as_str();
            !tag.starts_with("</")
                && xml::local_attribute_value(tag, "name").is_some_and(is_toc_bookmark)
        })
}

fn is_toc_bookmark(name: &str) -> bool {
    name.strip_prefix("_Toc")
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Whether a paragraph style id states a heading level the table of contents covers.
pub(super) fn heading_style_id(id: &str) -> bool {
    static HEADING: LazyLock<Arc<Regex>> =
        LazyLock::new(|| xml::pattern(r"(?i)^heading\s*(\d+)$".to_string()));
    HEADING
        .captures(id)
        .and_then(|captures| captures.get(1))
        .and_then(|found| found.as_str().parse::<u64>().ok())
        .is_some_and(|level| heading_levels().contains(&level))
}

/// The refusal a text op, a paragraph formatting op that names a style or a list, or a paragraph
/// removal gets when it addresses a paragraph the table lists.
pub(super) fn refuse_listed_heading(find: &str) -> Failure {
    Failure::usage(
        vocabulary()
            .marks
            .format("edit_docx_listed_heading", &[("find", &quoted(find))]),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_simple_field_states_its_instruction_as_an_attribute() {
        let field = concat!(
            r#"<w:fldSimple w:instr=" TOC \o &quot;1-3&quot; \h ">"#,
            r#"<w:r><w:t>an entry</w:t></w:r></w:fldSimple>"#,
        );
        assert_eq!(field_instruction(field), "TOC \\o \"1-3\" \\h");
        assert_eq!(contents_fields(field).len(), 1, "the field is a contents");
    }

    #[test]
    fn a_begin_end_field_joins_the_instruction_it_splits() {
        let field = concat!(
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
            r#"<w:r><w:instrText> TOC </w:instrText></w:r>"#,
            r#"<w:r><w:instrText>\o "1-3"</w:instrText></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
        );
        assert_eq!(field_instruction(field), "TOC \\o \"1-3\"");
    }

    #[test]
    fn a_heading_the_table_lists_is_the_one_its_bookmark_names() {
        assert!(toc_listed(
            r#"<w:p><w:bookmarkStart w:id="1" w:name="_Toc123"/></w:p>"#
        ));
        // A document carrying a table of contents but none of its bookmarks protects nothing.
        assert!(!toc_listed(
            r#"<w:p><w:bookmarkStart w:id="1" w:name="Mine"/></w:p>"#
        ));
        assert!(heading_style_id("Heading2"));
        assert!(!heading_style_id("CustomBody"));
    }

    /// The create path's contents generator and this reader know a contents entry's target by one
    /// convention, and this holds the two to it: the name the writer places is the name this reader
    /// looks for, at every counter value the writer can reach.
    #[test]
    fn the_bookmark_the_writer_places_is_the_one_this_reader_finds() {
        for id in [1_u64, 2, 9, 10, 123, u64::from(u32::MAX)] {
            let name = crate::writing::docx::create::fields::bookmark_name(id);
            assert!(
                toc_listed(&format!(
                    r#"<w:p><w:bookmarkStart w:id="{id}" w:name="{name}"/></w:p>"#
                )),
                "{name} is not a name this reader lists"
            );
        }
    }

    #[test]
    fn cached_page_references_are_detected_without_a_contents_field() {
        let page = r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#;
        assert!(docx_has_cached_fields(page));
        assert!(!docx_has_contents(page));
        let plain = r"<w:p><w:r><w:t>PAGE</w:t></w:r></w:p>";
        assert!(!docx_has_cached_fields(plain));
    }

    #[test]
    fn contents_markers_are_read_by_local_name_and_either_quote() {
        let gallery = r"<x:docPartGallery x:val='Table of Contents'/>";
        assert!(docx_has_contents(gallery));
        let bookmark = r"<x:p><x:bookmarkStart x:id='1' x:name = '_Toc123'/></x:p>";
        assert!(toc_listed(bookmark));
        let field = concat!(
            r#"<x:fldSimple x:instr=' TOC \o "1-3" '>"#,
            r#"<x:r><x:t>an entry</x:t></x:r></x:fldSimple>"#,
        );
        assert_eq!(contents_fields(field).len(), 1);
    }
}
