//! The moves record's witness: the document each group of moved numbers is held against, and the
//! outside opinion on it.
//!
//! The numbers themselves are held to the tables by the crate's own test. What only the record can
//! answer is the outside opinion, so it is held here: every group names a document the corpus declares
//! and the record holds, that document's body carries one code point per distinct set of advances the
//! group states — and its header row the moves only the bold class carries — the engine lays it out
//! rather than stopping, and the reference's own answer for the same document — its page count, and the
//! page it put each heading on — must equal the engine's. What the body's code points prove is that the
//! witness carries one letter or code point for each distinct set of advances the group states. A
//! document that leaves one of the group's advances out, a corpus entry renamed without the record
//! following it, or an engine answer that moved away from the reference's fails here. What a page count
//! can and cannot hold, and what the Arabic letters' joined forms mean for the check, are stated once
//! in `assets/docx-layout/README.md`. A document the two genuinely disagree on is named in
//! `declared-moves.json` with the reason, and a declaration the disagreement no longer bears out is
//! stale.
use std::collections::{BTreeMap, BTreeSet};

use document_engine::test_support::{
    Layout, docx_layout, docx_layout_moves_codes, docx_layout_states_width,
    docx_layout_table_width, docx_layout_takes_no_room, docx_written_parts,
};

use crate::oracle::corpus;
use crate::oracle::record::{PageRecord, Record};
use crate::oracle::run;

/// The committed moves record.
fn moves() -> serde_json::Value {
    serde_json::from_str(include_str!("../../../assets/docx-layout/moves.json"))
        .expect("the moves record is JSON")
}

/// The reasons the reference and the engine disagree on a witness, by document.
fn declared() -> BTreeMap<String, String> {
    let record: serde_json::Value =
        serde_json::from_str(include_str!("../record/declared-moves.json"))
            .expect("the declared divergences are JSON");
    assert_eq!(record["schema"], 1, "the declared divergences are schema 1");
    record["reasons"]
        .as_object()
        .expect("the record states its reasons")
        .iter()
        .map(|(document, reason)| {
            (
                document.clone(),
                reason.as_str().expect("a reason is a string").to_string(),
            )
        })
        .collect()
}

/// The documents the two disagree on that no declaration covers, and the declarations the record no
/// longer bears out.
fn unsettled<'a>(
    disagreed: &'a BTreeSet<String>,
    declared: &'a BTreeMap<String, String>,
) -> (Vec<&'a str>, Vec<&'a str>) {
    let undeclared = disagreed
        .iter()
        .map(String::as_str)
        .filter(|document| !declared.contains_key(*document))
        .collect();
    let stale = declared
        .keys()
        .map(String::as_str)
        .filter(|document| !disagreed.contains(*document))
        .collect();
    (undeclared, stale)
}

/// The text a document's body measures: its paragraph blocks' own text, and nothing else. A heading
/// and a footer are short and set apart from the body, so a code point that appears only there does not
/// make the witness: the body paragraph is what carries the group's advances into the page count.
fn body_text(values: &serde_json::Map<String, serde_json::Value>) -> String {
    values["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|block| block["type"] == "paragraph")
        .filter_map(|block| block["text"].as_str())
        .collect()
}

/// The text a document states in a table's header row, which is the one place a created document
/// carries bold.
fn header_text(values: &serde_json::Map<String, serde_json::Value>) -> String {
    values["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|block| block["type"] == "table")
        .flat_map(|block| block["headers"].as_array().into_iter().flatten())
        .filter_map(|header| header.as_str())
        .collect()
}

/// What a line shows, as a multiset: the reference draws a right-to-left line in visual order, drops
/// the marks its export cannot carry and its own spacing with them, so neither the order nor the marks
/// nor the spaces are comparable.
fn shown(text: &str, out: &mut BTreeMap<char, usize>) {
    for character in text.chars() {
        if character != '\u{FFFD}'
            && !character.is_whitespace()
            && !docx_layout_takes_no_room(character)
        {
            *out.entry(character).or_default() += 1;
        }
    }
}

/// The headings the reference set, each with the page it sits on and what its lines show together, in
/// the order the document states them: a heading is set larger than the body, so the lines at the
/// document's largest size are the headings, and a heading wrapped over two lines is found by what the
/// two of them show together. A heading wrapped across a page break is two entries on two pages, which
/// the count below rejects rather than reading as one heading.
fn heading_lines(pages: &[PageRecord]) -> Vec<(u32, String)> {
    let size = pages
        .iter()
        .flat_map(|page| &page.lines)
        .map(|line| line.size_pt)
        .fold(f64::MIN, f64::max);
    let mut headings: Vec<(u32, String)> = Vec::new();
    for page in pages {
        let mut current: Option<(u32, String)> = None;
        for line in &page.lines {
            if line.size_pt == size {
                current
                    .get_or_insert_with(|| (page.page, String::new()))
                    .1
                    .push_str(&line.text);
            } else if let Some(heading) = current.take() {
                headings.push(heading);
            }
        }
        headings.extend(current);
    }
    headings
}

#[test]
fn every_group_s_witness_is_the_document_the_reference_agrees_with() {
    let root = run::record_root();
    let record = Record::load(&root).expect("the committed record");
    let declared = declared();
    let declared_documents: Vec<&str> = corpus::documents()
        .iter()
        .map(|document| document.id)
        .collect();
    let mut disagreed: BTreeSet<String> = BTreeSet::new();
    for group in moves()["groups"]
        .as_array()
        .expect("the record states its groups")
    {
        let script = group["script"].as_str().expect("a script");
        let document = group["document"]
            .as_str()
            .unwrap_or_else(|| panic!("{script} names no document"));
        assert!(
            declared_documents.contains(&document),
            "{script} is held against {document}, which the corpus does not declare"
        );
        let entry = record
            .documents
            .get(document)
            .unwrap_or_else(|| panic!("{document} is not in the record"));
        let pages = &entry.pages.pages;
        assert!(
            !pages.is_empty(),
            "{document} is a witness the reference laid no page of"
        );
        // The document's own body is what makes it a witness for this group: it carries one code point
        // per distinct set of advances the group states, which is the rule the data's README states. The
        // check proves the body carries the code points. A move only the bold class carries is reached
        // on a table's header row, and the witness states it there.
        let values = entry
            .chain
            .first()
            .and_then(|step| step.values.as_object())
            .unwrap_or_else(|| panic!("{document} is not a document the writer created"))
            .clone();
        let body = body_text(&values);
        let headers = header_text(&values);
        let table = group["table"].as_str().expect("a table");
        let moved: BTreeSet<char> = group["moved"]["ranges"]
            .as_array()
            .expect("the moved ranges")
            .iter()
            .flat_map(|range| docx_layout_moves_codes(range.as_str().expect("a range")))
            .collect();
        let mut stated: BTreeSet<Vec<Option<u64>>> = BTreeSet::new();
        let mut carried: BTreeSet<Vec<Option<u64>>> = BTreeSet::new();
        for character in &moved {
            let advances = corpus::docx_layout_advances(table, *character);
            if body.contains(*character) {
                carried.insert(advances.clone());
            }
            stated.insert(advances);
        }
        assert_eq!(
            carried,
            stated,
            "{script}: {document} carries {} of the {} distinct advance sets the group states",
            carried.len(),
            stated.len()
        );
        for sample in group["moved"]["samples"].as_array().into_iter().flatten() {
            if sample["weight"].as_str() != Some("bold") {
                continue;
            }
            let character = corpus::docx_layout_moves_code(
                sample["code_point"].as_str().expect("a code point"),
            );
            assert!(
                headers.contains(character),
                "{script}: {document}'s header row does not carry {character:?}, so the move only the \
                 bold class carries is not exercised"
            );
            let retired = sample["was"].as_f64().unwrap_or_else(|| {
                panic!("{script}: {character:?}'s bold sample states no retired number")
            });
            let stated = docx_layout_table_width(character, true)
                .unwrap_or_else(|| panic!("{script}: {character:?} has no bold advance"));
            assert_ne!(
                stated, retired,
                "{script}: {character:?}'s bold advance did not move"
            );
        }
        // A group whose move is a line metric has no advance to carry, so what ties its witness to the
        // number is the text the metric is about: a character no table states a width for and the East
        // Asian width rules measure — a wide form or a half-width one — is one a line of this document
        // is as tall as the fallback makes it.
        if group["moved_metrics"].is_object() {
            assert!(
                body.chars().any(|character| {
                    !docx_layout_takes_no_room(character)
                        && docx_layout_table_width(character, false).is_none()
                        && docx_layout_states_width(character, false)
                }),
                "{script}: {document}'s body carries no character the East Asian width rules measure — \
                 a wide form or a half-width one — so the line metric it witnesses has nothing to be \
                 tall about"
            );
        }
        // The engine's own answer for the same document, and the reference's.
        let estimate = match docx_layout(&docx_written_parts(values.clone())) {
            Layout::Numbers(estimate) => estimate,
            other => panic!("{script}: the engine's layout stops on {document}: {other:?}"),
        };
        let engine = estimate
            .page_count
            .unwrap_or_else(|| panic!("{script}: the engine's layout stops on {document}"));
        let mut agrees = usize::try_from(engine).expect("a page count") == pages.len();
        // Every heading the contents lists is on the page the reference put it on.
        let headings: Vec<String> = values["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|block| block["type"] == "heading")
            .filter_map(|block| block["text"].as_str().map(ToString::to_string))
            .collect();
        let placed = heading_lines(pages);
        assert_eq!(
            placed.len(),
            headings.len(),
            "{script}: {document} sets {} headings at heading size and states {}",
            placed.len(),
            headings.len()
        );
        for (index, heading) in headings.iter().enumerate() {
            let (page, line) = &placed[index];
            let mut shows = BTreeMap::new();
            shown(heading, &mut shows);
            assert!(
                !shows.is_empty(),
                "{script}: the heading {heading:?} shows nothing, so {document} cannot be located by it"
            );
            let mut shown_here = BTreeMap::new();
            shown(line, &mut shown_here);
            assert!(
                shows
                    .iter()
                    .all(|(character, count)| shown_here.get(character) >= Some(count)),
                "{script}: {document} shows {line:?} at heading size on page {page}, which is not \
                 the heading {heading:?}"
            );
            let ours = estimate
                .bookmark_numbers
                .get(&format!("_Toc{}", index + 1))
                .copied();
            agrees &= ours == Some(*page);
            // A heading the document puts after its body is on a page the body's own measurement
            // decides, so the entry is an answer rather than the one every first page gives.
            if index > 0 {
                assert!(
                    *page > 1,
                    "{script}: {document} puts the heading {heading:?} on page {page}, so its \
                     contents entry could not move"
                );
            }
        }
        if !agrees {
            disagreed.insert(document.to_string());
        }
    }
    let (undeclared, stale) = unsettled(&disagreed, &declared);
    assert!(
        undeclared.is_empty(),
        "the engine and the reference disagree on {undeclared:?}, and no reason is declared for them"
    );
    assert!(
        stale.is_empty(),
        "{stale:?} are declared disagreements the record no longer bears out"
    );
}

#[test]
fn a_declaration_is_stale_once_the_record_no_longer_bears_it_out() {
    let declared = BTreeMap::from([("docx/agreed".to_string(), "a reason".to_string())]);
    let disagreed = BTreeSet::from(["docx/agreed".to_string(), "docx/moved".to_string()]);
    let (undeclared, stale) = unsettled(&disagreed, &declared);
    assert_eq!(undeclared, ["docx/moved"]);
    assert!(stale.is_empty(), "a borne-out declaration is not stale");
    let nothing = BTreeSet::new();
    let (undeclared, stale) = unsettled(&nothing, &declared);
    assert!(
        undeclared.is_empty(),
        "nothing disagreed, so nothing is undeclared"
    );
    assert_eq!(stale, ["docx/agreed"]);
}
