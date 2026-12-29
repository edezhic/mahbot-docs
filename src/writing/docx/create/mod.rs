//! `create`'s Word family: a new document made from one ordered content list, with a running header
//! and footer.
//!
//! This module tree is a transliteration of the pinned writer library's own serialiser, read side by
//! side with its source: a long function is the library's long function, and a signature mirrors the
//! library's own. A place that leaves the crate's house style states why in a targeted
//! `#[expect(clippy::…, reason = "…")]` beside it rather than switching the lint off for the tree.
//!
//! # What the document is
//!
//! The package is not written by hand: a formatted body is built through the pinned writer library,
//! which serialises every part, and the same library's layout pass then works out the page numbers a
//! table of contents and a page-count token show. This port is both halves,
//! transliterated: [`body`] walks the content list and serialises the blocks, [`fields`] writes the
//! header's and footer's page-number fields and the table of contents' own field, [`parts`] assembles
//! the package, and [`super::layout`] lays the produced parts out.
//!
//! # The order the arm answers in
//!
//! The Word arm is the one `create` family that runs no Word-only scan: it is the family those
//! features belong to. Its checks are the content walk, then the header and footer:
//!
//! 1. The content list, one block at a time, each block's own fields read in the order its branch
//!    reads them: a heading's text before its level, a paragraph's text before its footnote's, a
//!    list's items, a table's headers before its rows, a picture's own value before the side it
//!    states, a page break's neighbours, a link's address before its text. A `content` value that is
//!    absent, null or not a list is a fault of this arm's own rather than a refusal — it reads
//!    `.entries()` of it — and so is a block that is null, or a list whose `items` is missing.
//! 2. The header's lines, then the footer's, each line's tokens read in the order they stand.
//!
//! Because step 1 answers in the *internal* class for a shape it faults on, the whole walk lives in
//! this arm rather than in the surface check the crate runs before an operation
//! ([`crate::operation`]'s class rule).
//!
//! # The layout pass
//!
//! A document is given an estimate of its own pages only when it carries a table of contents or a
//! `{pages}` token; a `{page}` token neither asks for the pass nor is ever filled. The pass measures
//! the parts this writer produced — the formatted body and the file parts, read back through the
//! layout's own reader — rather than the request's blocks, which is what makes its numbers
//! reproducible. A pass that cannot work the document out at all packs the document
//! again with no estimate, which leaves every number as the writer wrote it — blank — and the checks
//! below report each one.
//!
//! A `{page}` token is measured as no width: the writer never works a header's or a footer's page
//! number out, so it reads the empty result it cached for that field.
//!
//! # The vocabulary this arm prints
//!
//! Every sentence is a mark, and a mark's namespace is its key's prefix: a refusal this arm states is
//! a `create_*` mark, and a note or a loss its answer carries is a `note_*` mark. The key pattern is
//! the namespace, an underscore, and the behaviour the sentence states in lower-case words
//! (`create_link_scheme`), so a reviewer can tell a sentence's class and its subject from its key.
//! `vocabulary.json` is the one home of the keys and their sentences, and this paragraph states the
//! prefix and the pattern rather than repeating them. A sentence a fill or an edit already states
//! keeps that surface's key rather than being copied, so a block's text, a bullet's, a table
//! heading's or a cell's value, a picture and the value a refusal quotes all answer with the surface
//! that owns them. A note is not an alternative to a mark: it is a mark that appears in the answer's
//! note list rather than as a refusal, and a loss is a note the produced file does not carry.
//!
//! # Three checks no case states
//!
//! This arm's surface checks are the crate's own, and no case states three of them:
//!
//! 1. **The order of the Word-only refusal.** The surface validates a request's format before the
//!    operation runs, so a Word-only block in a request naming another format is refused for the
//!    format first. No case states both, because the recorded comparison forbids a `create` case whose format
//!    differs from its family.
//! 2. **The unknown-format sentence's punctuation.** No case states it: a case's format always
//!    names its own family.
//! 3. **The missing-format answer.** A request with no format at all asks the caller for one here.
//!    No case states it, for the same reason as 2.
//!
//! # The contents bookmark convention
//!
//! A table of contents entry names its target the one way both halves of this crate know: the heading
//! it lists carries a bookmark named `_Toc<n>`, where `<n>` is the bookmark counter's value at the
//! time the entry was built, and the entry's hyperlink anchors at that name and gives its page with a
//! `PAGEREF _Toc<n> \h` field. The edit path's contents reader holds the same convention from the
//! other side — it finds a paragraph the table lists by that bookmark — and
//! `writing::docx::contents` is where the two are held to it.
//!
//! # Notes and losses
//!
//! The notes this family's answer carries: a picture the caller sized past the page, a page break
//! left out at either edge, an empty table of contents, one whose page numbers the layout could not
//! work out, and a page count it could not work out. Each is a `note_*` mark, said once, and the
//! last two are losses too.
//!
//! # Quirks this port reproduces
//!
//! - An empty table is written: it is the edit path's add-table
//!   sub-operation that refuses one, not the shared table helper.
//! - A table states its own border set and explicit non-bold body cells, keeps an empty header cell,
//!   and drops a row with no cells.
//! - The created picture's drawing markup is its own: its namespace placement and attributes are not
//!   the edit path's.
//! - A table the request gives no widths stops the layout, and there is one cause: a created table
//!   states no widths, so the columns are sized to their content and the table is then fitted to the
//!   text column less half its borders; once a cell's own margins are wider than the room its column
//!   gets, the layout stops — at 42 columns of one character, well below the column bound the edit
//!   path's add-table sub-operation enforces. The layout itself has no column bound. That stop is
//!   the layout's loss, not a refusal.
//! - The shared table helper (`docx_table`) is the edit path's: it refuses a table past the column
//!   bound, which a create request may exceed, so this arm writes the table it was given and lets
//!   the layout answer for it.
//! - The create path inherits none of the edit path's caps: neither the text cap, nor the column
//!   bound, nor the nesting cap applies to a block.

pub(crate) mod body;
pub(crate) mod fields;
mod link;
pub(crate) mod parts;
mod serialise;
mod xml;

pub(crate) use serialise::{Row, table_xml};
pub(crate) use xml::cell_properties;

use std::path::Path;

use crate::operation::{Failure, Outcome, Request};
use crate::vocabulary::vocabulary;
use crate::writing::js_number;

use self::body::Blocks;
use self::fields::Lines;
use self::parts::{Build, Package};

/// A package's parts: each part's archive name and its bytes, as the fixture functions hand them
/// back.
#[cfg(any(test, feature = "test-support"))]
pub(crate) type Parts = Vec<(String, Vec<u8>)>;

/// `create`'s Word family: the document the request's content list makes, written to `output`.
pub(crate) fn create(request: &Request, output: &Path) -> Outcome {
    match run(request, output) {
        Ok(answer) => Outcome {
            outputs: vec![output.to_path_buf()],
            notes: answer.notes,
            losses: answer.losses,
            ..Outcome::default()
        },
        Err(failure) => Outcome {
            failure: Some(failure),
            ..Outcome::default()
        },
    }
}

/// The answer's own notes and losses, which every other `create` family leaves empty.
#[derive(Default)]
struct Answer {
    notes: Vec<String>,
    losses: Vec<String>,
}

/// The document a request makes: the blocks of its body, its header's and footer's lines, the
/// footnotes those blocks refer to, and the one bookmark counter the request owns.
struct Document {
    blocks: Blocks,
    header: Option<Lines>,
    footer: Option<Lines>,
    /// Whether a `{pages}` token asked for a layout pass, and whether a table of contents did.
    counted: bool,
    contents: bool,
    /// The bookmark counter. It is process-wide and a second pack advances it; a
    /// request that carried numbering from the request before it would fail every recorded comparison case, so
    /// it is scoped here and advanced across the two packs of one request.
    bookmarks: u64,
    answer: Answer,
}

/// What one pack produced: the package's parts, and how many of the fields a layout pass fills were
/// left without a number.
struct Packed {
    parts: Vec<(String, Vec<u8>)>,
    page_references_missing: usize,
    page_counts_missing: usize,
    sections_without_layout: bool,
}

/// Build the document, lay it out when it asks for numbers, and write it.
fn run(request: &Request, output: &Path) -> Result<Answer, Failure> {
    crate::writing::refuse_unknown_properties(
        &request.values,
        &[
            "format", "formula", "metadata", "content", "header", "footer", "page",
        ],
        "the create request",
    )?;
    let mut document = Document::build(request)?;
    let numbered = document.contents || document.counted;
    // The first pack writes the document the request asked for: a table of contents filled in from
    // the headings, and every number a layout pass owns left blank and dirty.
    let first = document.pack(None, true)?;
    let mut packed = if numbered {
        // The pass measures the parts the first pack produced, not the request's blocks.
        match crate::writing::docx::layout::estimate(&first.parts) {
            // The same body is written again with the numbers, and keeps the bookmark ids it was
            // first given: the ids are cached on the formatted body.
            crate::writing::docx::layout::Layout::Numbers(estimate) => {
                document.pack(Some(&estimate), false)?
            }
            // A pass that worked nothing out leaves every number blank and written clean.
            crate::writing::docx::layout::Layout::Blank => document.pack(
                Some(&crate::writing::docx::layout::Estimate::default()),
                false,
            )?,
            // A pass that failed writes the document again without it: a body written again is
            // numbered from where the counter stands, and its fields stay dirty — the mark a stop does
            // not leave — and are counted as gaps below, the blank fields of the packed document.
            crate::writing::docx::layout::Layout::Failed => document.pack(None, true)?,
        }
    } else {
        first
    };
    document.report(&packed);
    crate::writing::description::apply_create(&mut packed.parts, request.values.get("metadata"))?;
    // The package is written by this arm's own writer: a created package carries a folder entry for
    // each directory the archive library creates, which the shared writer drops.
    let bytes = parts::write(&packed.parts)?;
    crate::writing::write_new(output, &bytes, "create_write_failed")?;
    Ok(document.answer)
}

impl Document {
    /// The document a request asks for: its body's blocks, its header's and footer's lines, and
    /// whether either asks for a layout pass.
    fn build(request: &Request) -> Result<Self, Failure> {
        let mut document = Document {
            blocks: Blocks::walk(request)?,
            header: fields::lines(request.values.get("header"), "a header")?,
            footer: fields::lines(request.values.get("footer"), "a footer")?,
            counted: false,
            contents: false,
            bookmarks: 0,
            answer: Answer::default(),
        };
        // The notes the walk raised — a page break left out at either edge — are the answer's own.
        for note in document.blocks.take_notes() {
            document.note(note, false);
        }
        document.counted = [document.header.as_ref(), document.footer.as_ref()]
            .into_iter()
            .flatten()
            .any(Lines::counted);
        document.contents = document.blocks.toc_slot.is_some();
        Ok(document)
    }

    /// The notes a packed document leaves behind: the table of contents' empty and gap notes, and the
    /// page count's gap. Every one of them is raised from the pack — not from whether a pass ran —
    /// because the blank fields of the written document are counted, and a pass that failed
    /// leaves every one of them blank.
    fn report(&mut self, packed: &Packed) {
        // A table of contents is called empty when the request names no heading block at
        // all — not when none is listed, since a heading whose own text is empty is listed nowhere and
        // still leaves the table one the caller asked for.
        if self.contents && !self.blocks.named_a_heading {
            self.note(vocabulary().marks.get("note_contents_empty"), false);
        }
        if self.contents && packed.page_references_missing > 0 {
            let missing = packed.page_references_missing;
            let message = if missing == 1 {
                vocabulary().marks.get("note_contents_gap_one").to_string()
            } else {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "a page count is a small whole number, exactly representable"
                )]
                let count = js_number(missing as f64);
                vocabulary()
                    .marks
                    .format("note_contents_gaps", &[("count", &count)])
            };
            self.note(message, true);
        }
        if self.counted && packed.page_counts_missing > 0 {
            self.note(vocabulary().marks.get("note_page_count_gap"), true);
        }
        if packed.sections_without_layout {
            self.note(vocabulary().marks.get("note_docx_layout_sections"), false);
        }
    }

    fn note(&mut self, message: impl Into<String>, loss: bool) {
        let message = message.into();
        if !self.answer.notes.contains(&message) {
            self.answer.notes.push(message.clone());
        }
        if loss && !self.answer.losses.contains(&message) {
            self.answer.losses.push(message);
        }
    }

    /// One pack of the document: the body with its table of contents filled in and its fields
    /// written, the header and footer, and the package around them. `estimate` is the layout's
    /// answer, which fills the numbers; without it every number stays as the writer wrote it.
    fn pack(
        &mut self,
        estimate: Option<&crate::writing::docx::layout::Estimate>,
        fresh: bool,
    ) -> Result<Packed, Failure> {
        let body = self.blocks.assemble(&mut self.bookmarks, estimate, fresh);
        let header = self.header.as_ref().map(|lines| lines.assemble(estimate));
        let footer = self.footer.as_ref().map(|lines| lines.assemble(estimate));
        let build = Build {
            body: &body.nodes,
            header: header.as_ref().map(|lines| lines.nodes.as_slice()),
            footer: footer.as_ref().map(|lines| lines.nodes.as_slice()),
            footnotes: &self.blocks.footnotes,
            ordered: self.blocks.ordered,
            media: &self.blocks.media,
            links: &self.blocks.links,
            sections: &self.blocks.sections,
            section_breaks: &self.blocks.section_breaks,
        };
        let parts = Package::build(&build)?;
        Ok(Packed {
            parts,
            page_references_missing: body.page_references_missing,
            page_counts_missing: header
                .iter()
                .chain(footer.iter())
                .map(|lines| lines.page_counts_missing)
                .sum(),
            sections_without_layout: estimate.is_some_and(|estimate| estimate.unsupported_sections),
        })
    }
}

/// The writer's own parts for a request, packed once without a layout pass: what the layout's
/// writer-side tests read, beside the parts the independent builder makes.
///
/// # Errors
///
/// The request faults or is refused, as it would be through the public surface.
#[cfg(any(test, feature = "test-support"))]
pub(crate) fn written_parts(request: &Request) -> Result<Parts, Failure> {
    Ok(Document::build(request)?.pack(None, true)?.parts)
}

/// The document packed once and then written again without a layout estimate — the re-write path a
/// pass that failed takes. The second pack is what pins the numbering a second pass
/// carries: the bookmarks and the `w:id` they write advance from where the first pass left them,
/// while the drawing's own identifier does not — the same children are packed twice, and
/// the drawing counter is consumed once.
///
/// # Errors
///
/// The request faults or is refused, as it would be through the public surface.
#[cfg(any(test, feature = "test-support"))]
pub(crate) fn rewritten_parts(request: &Request) -> Result<(Parts, Parts), Failure> {
    let mut document = Document::build(request)?;
    let first = document.pack(None, true)?.parts;
    let again = document.pack(None, true)?.parts;
    Ok((first, again))
}

/// A `create` request whose values are exactly `values`, written into `directory`.
#[cfg(test)]
fn request(directory: &Path, values: &serde_json::Value) -> Request {
    Request {
        operation: "create".to_string(),
        values: values.as_object().expect("an object").clone(),
        destination: crate::operation::Destination {
            directory: directory.to_path_buf(),
            base_name: "created".to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// The body part's text.
    fn document_text(parts: &Parts) -> String {
        let (_, bytes) = parts
            .iter()
            .find(|(name, _)| name == "word/document.xml")
            .expect("the body part");
        String::from_utf8_lossy(bytes).into_owned()
    }

    #[test]
    fn a_request_with_no_content_reaches_the_walk_and_faults() {
        // `.entries()` is read of the content list, so an absent or null one is a type
        // error rather than an empty document: the walk answers it as the engine's own failure, and
        // nothing in front of the walk turns it into the caller's refusal.
        let directory = crate::testing::scratch();
        for values in [
            json!({ "format": "docx" }),
            json!({ "format": "docx", "content": null }),
        ] {
            let outcome = create(
                &request(directory.path(), &values),
                &directory.path().join("created.docx"),
            );
            let failure = outcome.failure.expect("a failure");
            assert!(!failure.is_usage(), "{values}: {failure:?}");
            assert_eq!(
                failure.reason,
                vocabulary().marks.get("engine_failed"),
                "{values}"
            );
        }
    }

    #[test]
    fn a_document_that_cannot_be_written_names_the_platform_s_message() {
        // A name the platform cannot create — a base name past the longest a file name may be — passes
        // the surface's checks and fails at the write, so the answer is this arm's own write mark with
        // the platform's message, not the engine's generic failure.
        let directory = crate::testing::scratch();
        let base_name = "x".repeat(300);
        let values =
            json!({ "format": "docx", "content": [{ "type": "paragraph", "text": "Body." }] });
        let request = Request {
            operation: "create".to_string(),
            values: values.as_object().expect("an object").clone(),
            destination: crate::operation::Destination {
                directory: directory.path().to_path_buf(),
                base_name: base_name.clone(),
            },
        };
        let output = directory.path().join(format!("{base_name}.docx"));
        let outcome = create(&request, &output);
        let failure = outcome.failure.expect("the write fails");
        assert!(
            failure
                .reason
                .starts_with("the created document could not be written: "),
            "{failure:?}"
        );
        assert!(!failure.is_usage(), "{failure:?}");
    }

    #[test]
    fn a_pass_that_failed_leaves_every_number_blank_and_counts_it() {
        // The re-write path a failed pass takes hands the answer a pack with no estimate and every
        // field blank. Both gap notes are raised from that pack, which is what makes a throw's answer
        // carry them; `run` cannot produce the failure, since this arm built the parts it reads.
        let directory = crate::testing::scratch();
        let values = json!({
            "format": "docx",
            "content": [
                { "type": "contents" },
                { "type": "heading", "level": 1, "text": "One" },
            ],
            "footer": "{pages}",
        });
        let mut document =
            Document::build(&request(directory.path(), &values)).expect("a document");
        let packed = document.pack(None, true).expect("a pack");
        assert_eq!(packed.page_references_missing, 1);
        assert_eq!(packed.page_counts_missing, 1);
        document.report(&packed);
        assert_eq!(
            document.answer.notes,
            [
                vocabulary().marks.get("note_contents_gap_one").to_string(),
                vocabulary().marks.get("note_page_count_gap").to_string(),
            ]
        );
        assert_eq!(document.answer.losses, document.answer.notes);
    }

    #[test]
    fn a_created_section_break_inherits_the_stated_page() {
        let directory = crate::testing::scratch();
        let values = json!({
            "format": "docx",
            "content": [
                { "type": "paragraph", "text": "One" },
                { "type": "section_break", "start": "even_page", "orientation": "landscape" },
                { "type": "paragraph", "text": "Two" },
            ],
            "page": { "size": "Letter", "margins": { "unit": "in", "left": 0.5 } },
        });
        let parts = written_parts(&request(directory.path(), &values)).expect("the parts");
        let text = document_text(&parts);
        let sections = super::super::blocks::document_sections(&text);
        assert_eq!(sections.len(), 2);
        let first =
            super::super::page::read_section(&text[sections[0].section.0..sections[0].section.1]);
        let second =
            super::super::page::read_section(&text[sections[1].section.0..sections[1].section.1]);
        assert_eq!(
            (first.width, first.height, first.orientation),
            (Some(12_240.0), Some(15_840.0), Some(false))
        );
        assert_eq!(
            (second.width, second.height, second.orientation),
            (Some(15_840.0), Some(12_240.0), Some(true))
        );
        for section in [&first, &second] {
            assert_eq!(section.left, Some(720.0));
            assert_eq!(section.right, Some(1440.0));
        }
        let following = &text[sections[1].section.0..sections[1].section.1];
        let parts = crate::writing::xml::element_parts(following, "w:sectPr")
            .expect("the following section");
        let kind =
            crate::writing::xml::direct_child(&parts.body, "w:type").expect("the section's start");
        assert_eq!(
            crate::writing::xml::attribute_value(&kind.text, "w:val"),
            Some("evenPage")
        );
    }

    #[test]
    fn a_created_header_takes_an_added_picture() {
        let directory = crate::testing::scratch();
        let values = json!({
            "format": "docx",
            "header": "Running header",
            "content": [{ "type": "paragraph", "text": "Body." }],
        });
        let output = directory.path().join("created.docx");
        let outcome = create(&request(directory.path(), &values), &output);
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        let image = crate::testing::fixture(
            directory.path(),
            "pic.png",
            crate::test_support::build::png(),
        );
        let mut editor = crate::writing::Editor::open(&output, crate::vocabulary::Family::Docx)
            .expect("an opened document");
        super::super::edit(
            &mut editor,
            &[json!({
                "op": "add_image",
                "story": { "kind": "header" },
                "after": "Running header",
                "image": image.display().to_string(),
            })],
        )
        .expect("an added header picture");
        let header = editor
            .peek(crate::package::family::DOCX_HEADER_PART)
            .expect("the header part");
        assert!(
            crate::writing::xml::first_element(&header, "w:drawing").is_some(),
            "{header}"
        );
    }

    #[test]
    fn a_created_picture_fits_the_stated_page_column_and_reports_its_margin() {
        let directory = crate::testing::scratch();
        let picture = crate::testing::fixture(
            directory.path(),
            "oversize.png",
            crate::test_support::build::oversize_png(),
        );
        let values = json!({
            "format": "docx",
            "content": [{
                "type": "image",
                "image": picture.display().to_string(),
                "anchor": {
                    "horizontal": { "relative": "margin", "offset": 0 },
                    "vertical": { "relative": "margin", "offset": 0 },
                    "wrap": "none",
                    "behind": false,
                },
            }],
            "page": {
                "size": "Letter",
                "margins": {
                    "unit": "in",
                    "left": 0.5,
                    "right": 0.5,
                    "top": 0.5,
                    "bottom": 0.5,
                },
            },
        });
        let req = request(directory.path(), &values);
        let parts = written_parts(&req).expect("the parts");
        let text = document_text(&parts);
        let extent =
            crate::writing::xml::first_element(&text, "wp:extent").expect("the picture's extent");
        assert_eq!(
            crate::writing::xml::attribute_value(&extent.text, "cx"),
            Some("6858000")
        );
        assert_eq!(
            crate::writing::xml::attribute_value(&extent.text, "cy"),
            Some("5143500")
        );
        let mut document = Document::build(&req).expect("a document");
        let packed = document.pack(None, true).expect("a pack");
        document.report(&packed);
        assert!(
            document.answer.notes.iter().any(|note| {
                note.contains("(36, 36) points from the page's top-left corner, 540 by 405 points")
            }),
            "{:?}",
            document.answer.notes
        );
    }

    #[test]
    fn a_created_anchored_picture_uses_the_shared_anchor_shape() {
        let directory = crate::testing::scratch();
        let picture = crate::testing::fixture(
            directory.path(),
            "picture.png",
            crate::test_support::build::png(),
        );
        let values = json!({
            "format": "docx",
            "content": [{
                "type": "image",
                "image": picture.display().to_string(),
                "anchor": {
                    "horizontal": { "relative": "page", "offset": 10 },
                    "vertical": { "relative": "page", "offset": -20 },
                    "wrap": "tight",
                    "behind": false,
                },
            }],
        });
        let req = request(directory.path(), &values);
        let parts = written_parts(&req).expect("the parts");
        let text = document_text(&parts);
        let anchor =
            crate::writing::xml::first_element(&text, "wp:anchor").expect("the anchored picture");
        assert_eq!(
            crate::writing::xml::attribute_value(&anchor.text, "simplePos"),
            Some("0")
        );
        let body = crate::writing::xml::element_parts(&anchor.text, "wp:anchor")
            .expect("the anchor body")
            .body;
        let names: Vec<String> = crate::writing::xml::any_element_spans(&body)
            .into_iter()
            .map(|(_, _, name)| name)
            .collect();
        assert_eq!(
            names,
            [
                "wp:simplePos",
                "wp:positionH",
                "wp:positionV",
                "wp:extent",
                "wp:effectExtent",
                "wp:wrapTight",
                "wp:docPr",
                "wp:cNvGraphicFramePr",
                "a:graphic"
            ]
        );
        let tight =
            crate::writing::xml::first_element(&body, "wp:wrapTight").expect("a tight wrap");
        assert_eq!(
            crate::writing::xml::attribute_value(&tight.text, "wrapText"),
            Some("bothSides")
        );
        let offsets: Vec<String> = crate::writing::xml::any_element_spans(&body)
            .into_iter()
            .filter(|(_, _, name)| matches!(name.as_str(), "wp:positionH" | "wp:positionV"))
            .filter_map(|(start, end, _)| {
                let element = &body[start..end];
                let offset = crate::writing::xml::first_element(element, "wp:posOffset")?;
                let parts = crate::writing::xml::element_parts(&offset.text, "wp:posOffset")?;
                Some(crate::writing::xml::element_text(&parts.body).into_owned())
            })
            .collect();
        assert_eq!(offsets, ["127000", "-254000"]);
    }

    #[test]
    fn a_picture_that_fits_the_stated_page_is_not_named_past_its_edge() {
        let directory = crate::testing::scratch();
        let picture = crate::testing::fixture(
            directory.path(),
            "picture.png",
            crate::test_support::build::png(),
        );
        let values = json!({
            "format": "docx",
            "content": [{
                "type": "image",
                "image": picture.display().to_string(),
                "width": 550,
                "height": 20,
            }],
            "page": {
                "size": "Letter",
                "margins": {
                    "unit": "in",
                    "left": 0.5,
                    "right": 0.5,
                    "top": 0.5,
                    "bottom": 0.5,
                },
            },
        });
        let outcome = create(
            &request(directory.path(), &values),
            &directory.path().join("created.docx"),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        assert!(
            !outcome
                .notes
                .iter()
                .any(|note| note.contains("reaches past the page")),
            "{:?}",
            outcome.notes
        );
    }

    #[test]
    fn contents_page_numbers_follow_the_stated_sections() {
        let directory = crate::testing::scratch();
        let values = json!({
            "format": "docx",
            "content": [
                { "type": "contents" },
                { "type": "heading", "level": 1, "text": "One" },
                { "type": "section_break", "start": "odd_page" },
                { "type": "heading", "level": 1, "text": "Two" },
            ],
        });
        let parts = written_parts(&request(directory.path(), &values)).expect("the parts");
        let crate::writing::docx::layout::Layout::Numbers(estimate) =
            crate::writing::docx::layout::estimate(&parts)
        else {
            panic!("the layout settles");
        };
        assert!(!estimate.unsupported_sections);
        assert_eq!(estimate.bookmark_numbers.get("_Toc1"), Some(&1));
        assert_eq!(estimate.bookmark_numbers.get("_Toc2"), Some(&3));
    }

    #[test]
    fn a_created_document_with_columns_says_what_the_layout_ignored() {
        let directory = crate::testing::scratch();
        let values = json!({
            "format": "docx",
            "content": [
                { "type": "paragraph", "text": "One" },
                { "type": "section_break", "columns": 2 },
                { "type": "paragraph", "text": "Two" },
            ],
            "footer": "{pages}",
        });
        let outcome = create(
            &request(directory.path(), &values),
            &directory.path().join("created.docx"),
        );
        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
        assert!(
            outcome
                .notes
                .iter()
                .any(|note| note.contains("computed without some of the document's sections")),
            "{:?}",
            outcome.notes
        );
    }
}
