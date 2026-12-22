//! What counts as the same document and the same record identity.
//!
//! The rules the record's identity names: an entry against a fresh run, and an identity against the
//! one this machine states. A change here moves [`crate::oracle::comparison`].

use std::collections::BTreeSet;

use crate::oracle::record::{
    BlankPageRecord, DocumentRecord, FaceIdentity, Identity, Invocation, PageRecord, numbers,
};

impl DocumentRecord {
    /// Every difference between this record and a run of the same corpus document, as sentences.
    ///
    /// A page's size is compared to within `tolerance_pt` — the tolerance the record states, so the
    /// number has one home — and everything else is compared exactly, because everything else is
    /// either text or a count.
    #[must_use]
    pub fn differences(&self, current: &Self, tolerance_pt: f64) -> Vec<String> {
        let mut out = Vec::new();
        if self.id != current.id {
            out.push(format!("the id is now {}", current.id));
        }
        if self.format != current.format {
            out.push(format!("the format is now {}", current.format));
        }
        if self.direct != current.direct {
            out.push("its provenance is now another one".to_string());
        }
        if self.chain != current.chain {
            out.push("the request chain the corpus declares has changed".to_string());
        }
        if self.source.digest != current.source.digest {
            out.push(format!(
                "the engine's own output has changed: {} is now {}",
                self.source.digest, current.source.digest
            ));
        }
        if self.source.metadata_excluded != current.source.metadata_excluded {
            out.push("what the source digest leaves out has changed".to_string());
        }
        if self.produced.filter != current.produced.filter {
            out.push(format!(
                "the export filter is now {}",
                current.produced.filter
            ));
        }
        if self.produced.metadata_excluded != current.produced.metadata_excluded {
            out.push("what the produced digest leaves out has changed".to_string());
        }
        if self.produced.digest != current.produced.digest {
            out.push(format!(
                "the produced pages have changed beyond the reference's producer metadata: {} is now {}",
                self.produced.digest, current.produced.digest
            ));
        }
        if self.pages.pages.len() != current.pages.pages.len() {
            out.push(format!(
                "the page count is now {} (the record states {})",
                current.pages.pages.len(),
                self.pages.pages.len()
            ));
        }
        out.extend(blank_differences(&self.pages.blank, &current.pages.blank));
        for (recorded, page) in self.pages.pages.iter().zip(&current.pages.pages) {
            out.extend(page_differences(recorded, page, tolerance_pt));
        }
        if self.faces != current.faces {
            out.push("the faces the document names or drew a glyph in have changed".to_string());
        }
        if self.engine_faces != current.engine_faces {
            out.push("the engine's drawn faces have changed".to_string());
        }
        if self.engine_computed != current.engine_computed {
            out.push("the numbers the engine's layout pass prints have changed".to_string());
        }
        if self.not_shown != current.not_shown {
            out.push("what the reference does not show has changed".to_string());
        }
        if self.cells != current.cells {
            out.push("the reference's per-cell values have changed".to_string());
        }
        out
    }
}

/// Every difference between two descriptions of one page. The one comparison both a fresh run and a
/// kept document are judged by, so the sentences have one home.
pub(crate) fn page_differences(
    recorded: &PageRecord,
    observed: &PageRecord,
    tolerance_pt: f64,
) -> Vec<String> {
    let mut out = Vec::new();
    if recorded.page != observed.page {
        out.push(format!(
            "page {} is now page {}",
            recorded.page, observed.page
        ));
    }
    if (recorded.width_pt - observed.width_pt).abs() > tolerance_pt
        || (recorded.height_pt - observed.height_pt).abs() > tolerance_pt
    {
        out.push(format!(
            "page {} is now {} by {} points (the record states {} by {})",
            observed.page,
            observed.width_pt,
            observed.height_pt,
            recorded.width_pt,
            recorded.height_pt
        ));
    }
    if recorded.kind != observed.kind {
        out.push(format!(
            "page {} is now declared {:?} (the record states {:?})",
            observed.page, observed.kind, recorded.kind
        ));
    }
    if recorded.chart_frame != observed.chart_frame {
        out.push(format!(
            "page {}'s declared chart frame has changed",
            observed.page
        ));
    }
    if recorded.faces != observed.faces {
        out.push(format!(
            "page {} is now drawn in {} (the record states {})",
            observed.page,
            faces_text(&observed.faces),
            faces_text(&recorded.faces)
        ));
    }
    if recorded.lines != observed.lines {
        out.push(format!(
            "page {}'s text or its position has changed",
            observed.page
        ));
    }
    if recorded.pictures != observed.pictures {
        out.push(format!("page {}'s pictures have changed", observed.page));
    }
    if recorded.fills != observed.fills {
        out.push(format!("page {}'s fills have changed", observed.page));
    }
    if recorded.paths != observed.paths {
        out.push(format!("page {}'s paths have changed", observed.page));
    }
    out
}

/// A list of faces as a sentence names it.
pub(crate) fn faces_text(faces: &[String]) -> String {
    if faces.is_empty() {
        "no face".to_string()
    } else {
        faces.join(", ")
    }
}

/// Every difference between the pages a record states carry no ink and the pages a run found empty:
/// which pages they are, or — when they are the same pages — why one of them is empty.
fn blank_differences(recorded: &[BlankPageRecord], observed: &[BlankPageRecord]) -> Vec<String> {
    let was: Vec<u32> = recorded.iter().map(|blank| blank.page).collect();
    let now: Vec<u32> = observed.iter().map(|blank| blank.page).collect();
    if was != now {
        return vec![format!(
            "the pages that carry no ink are now {} (the record states {})",
            numbers(&now),
            numbers(&was)
        )];
    }
    recorded
        .iter()
        .zip(observed)
        .filter(|(was, now)| was.reason != now.reason)
        .map(|(was, now)| {
            format!(
                "page {} is empty for another reason now: {} (the record states {})",
                now.page, now.reason, was.reason
            )
        })
        .collect()
}

/// Every face a set of pages drew a glyph in, sorted.
#[must_use]
pub fn used_faces(pages: &[PageRecord]) -> Vec<String> {
    pages
        .iter()
        .flat_map(|page| page.faces.iter().cloned())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// The identity parts that do not depend on any document having laid out: everything except the
/// paper a document that states no page setup is printed on and the faces the pages drew in.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Ambient {
    /// The tool that recorded it, with its version.
    pub recorded_by: String,
    /// The reading of a produced PDF's text and positions, as the record names it. A run by another
    /// reading refuses rather than judging the pages with one the record does not state.
    pub page_text_extractor: String,
    /// The canonical comparison model and the comparison harness, as the record names them.
    pub comparison: String,
    /// How far apart two baselines the reading groups into one line may be, in points.
    pub line_band_pt: f64,
    /// How wide a gap between two runs the reading joins with a space, in points.
    pub line_gap_pt: f64,
    /// The smallest box the reading records as a picture, in points.
    pub min_picture_pt: f64,
    /// How the reference was invoked.
    pub invocation: Invocation,
    /// The locale it was pinned to.
    pub locale: String,
    /// How far a page's size may move between two surveys of the same document and still be the same
    /// page.
    pub re_record_tolerance_pt: f64,
}

impl Identity {
    /// The parts of this identity that do not depend on any document.
    #[must_use]
    pub(crate) fn ambient(&self) -> Ambient {
        Ambient {
            recorded_by: self.recorded_by.clone(),
            page_text_extractor: self.page_text_extractor.clone(),
            comparison: self.comparison.clone(),
            line_band_pt: self.line_band_pt,
            line_gap_pt: self.line_gap_pt,
            min_picture_pt: self.min_picture_pt,
            invocation: self.invocation.clone(),
            locale: self.locale.clone(),
            re_record_tolerance_pt: self.re_record_tolerance_pt,
        }
    }

    /// Every difference in the ambient state, as sentences.
    ///
    /// A difference here is a **refusal whatever the documents did**: it means the record was
    /// produced on another machine, not that a document failed to lay out, so it is never hidden
    /// behind a document's own verdict. The reference's version and build, the record's shape and
    /// the font configuration are answered before a survey starts and are not repeated here.
    #[must_use]
    pub(crate) fn ambient_differences(&self, current: &Ambient) -> Vec<String> {
        let mut out = Vec::new();
        if self.recorded_by != current.recorded_by {
            out.push(format!(
                "the record was written by {} and this run is {}",
                self.recorded_by, current.recorded_by
            ));
        }
        if self.page_text_extractor != current.page_text_extractor {
            out.push(format!(
                "the page text was read by {} and the record states {}",
                current.page_text_extractor, self.page_text_extractor
            ));
        }
        if self.comparison != current.comparison {
            out.push(format!(
                "the comparison was made by {} and the record states {}",
                current.comparison, self.comparison
            ));
        }
        for (recorded, current, what) in [
            (self.line_gap_pt, current.line_gap_pt, "line gap"),
            (self.min_picture_pt, current.min_picture_pt, "picture floor"),
        ] {
            if (recorded - current).abs() > f64::EPSILON {
                out.push(format!(
                    "the {what} is {current} pt and the record states {recorded} pt"
                ));
            }
        }
        if (self.line_band_pt - current.line_band_pt).abs() > f64::EPSILON {
            out.push(format!(
                "the line band is {} points and the record states {}",
                current.line_band_pt, self.line_band_pt
            ));
        }
        if self.invocation.recalculation != current.invocation.recalculation {
            out.push(format!(
                "the reference recalculates a workbook {} and the record states {}",
                current.invocation.recalculation, self.invocation.recalculation
            ));
        }
        if self.invocation != current.invocation {
            out.push("the invocation has changed".to_string());
        }
        if self.locale != current.locale {
            out.push(format!(
                "the locale is {} and the record states {}",
                current.locale, self.locale
            ));
        }
        if (self.re_record_tolerance_pt - current.re_record_tolerance_pt).abs() > f64::EPSILON {
            out.push(format!(
                "the re-record tolerance is {} points and the record states {}",
                current.re_record_tolerance_pt, self.re_record_tolerance_pt
            ));
        }
        out
    }

    /// Every difference that depends on a document having laid out: the paper a document that states
    /// no page setup is printed on, and the faces the pages drew in.
    #[must_use]
    pub(crate) fn document_differences(&self, current: &Self) -> Vec<String> {
        let mut out = Vec::new();
        if (self.paper.width_pt - current.paper.width_pt).abs() > self.re_record_tolerance_pt
            || (self.paper.height_pt - current.paper.height_pt).abs() > self.re_record_tolerance_pt
        {
            out.push(format!(
                "the default paper is {} by {} points and the record states {} by {}",
                current.paper.width_pt,
                current.paper.height_pt,
                self.paper.width_pt,
                self.paper.height_pt
            ));
        }
        if self.fonts.visibility != current.fonts.visibility {
            out.push(format!(
                "the visibility probe is now {} in {} and the record states {} in {}",
                current.fonts.visibility.probe_face,
                faces_text(&current.fonts.visibility.used_families),
                self.fonts.visibility.probe_face,
                faces_text(&self.fonts.visibility.used_families)
            ));
        }
        out.extend(face_differences(
            &self.fonts.faces,
            &current.fonts.faces,
            |face| format!("the face {face} is not the one recorded"),
            |face| format!("the record states the face {face}, which no page draws in now"),
        ));
        // The engine's half: the set it drew with and the files that decided its pages. A picture
        // is only comparable under the set it was drawn with, so another set is another record.
        if self.engine_fonts.digest != current.engine_fonts.digest {
            out.push(format!(
                "the engine's face set is now {} and the record states {}",
                current.engine_fonts.digest, self.engine_fonts.digest
            ));
        }
        for face in &current.engine_fonts.faces {
            match self
                .engine_fonts
                .faces
                .iter()
                .find(|recorded| recorded.face == face.face)
            {
                Some(recorded) if recorded.digest != face.digest => out.push(format!(
                    "the face {} is now {} and the record states {}",
                    face.face, face.digest, recorded.digest
                )),
                Some(_) => {}
                None => out.push(format!(
                    "the engine's pages draw in {}, which the record does not state",
                    face.face
                )),
            }
        }
        for recorded in &self.engine_fonts.faces {
            if !current
                .engine_fonts
                .faces
                .iter()
                .any(|face| face.face == recorded.face)
            {
                out.push(format!(
                    "the record states the engine face {}, which no page draws in now",
                    recorded.face
                ));
            }
        }
        out
    }

    /// Every difference that means the record cannot be verified on this machine, as sentences.
    ///
    /// A difference here is a **refusal**, not a verdict: a record produced under another locale,
    /// paper, tolerance, extractor, comparison or font set means nothing on this one.
    #[must_use]
    pub fn differences(&self, current: &Self) -> Vec<String> {
        let mut out = self.ambient_differences(&current.ambient());
        out.extend(self.document_differences(current));
        out
    }
}

/// Every difference between the faces a record states and the faces a font set holds, with the
/// caller's wording for a face only one side has.
pub(crate) fn face_differences(
    recorded: &[FaceIdentity],
    current: &[FaceIdentity],
    absent: impl Fn(&str) -> String,
    gone: impl Fn(&str) -> String,
) -> Vec<String> {
    let mut out = Vec::new();
    for face in current {
        match recorded.iter().find(|stated| stated.face == face.face) {
            Some(stated) => {
                if stated.digest != face.digest {
                    out.push(format!(
                        "the face {} is now {} and the record states {}",
                        face.face, face.digest, stated.digest
                    ));
                }
                if stated.family != face.family {
                    out.push(format!(
                        "the face {} is now the family {} and the record states {}",
                        face.face, face.family, stated.family
                    ));
                }
                if stated.file != face.file {
                    out.push(format!(
                        "the face {} is now read from {} and the record states {}",
                        face.face, face.file, stated.file
                    ));
                }
            }
            None => out.push(absent(&face.face)),
        }
    }
    for stated in recorded {
        if !current.iter().any(|face| face.face == stated.face) {
            out.push(gone(&stated.face));
        }
    }
    out
}
