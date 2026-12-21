//! The recorded per-page pixel fractions: each compared Office page's fraction, in its own file
//! beside the record so `document.json` stays derived from the produced PDF alone.
//!
//! An ordinary comparison reads the fractions and never rewrites them. A page whose fraction rose
//! is a regression and fails the run; a lower fraction is printed as an improvement and enters the
//! file only through the oracle's explicit `record` mode.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::oracle::compare::Options;
use crate::oracle::compare::metric::{Calibration, OfficeTolerances, is_symbol_face};
use crate::oracle::compare::paint::{self, OfficePixelClass, PixelError};
use crate::oracle::corpus;
use crate::oracle::record::{DocumentRecord, PageRecord, Record};

/// One page's measured pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeasuredPage {
    /// The pixel class the record derives for the page.
    pub class: OfficePixelClass,
    /// Pixels whose colour differed beyond the channel threshold.
    pub changed_pixels: u64,
    /// Pixels in the compared canvases.
    pub total_pixels: u64,
}

/// What measuring one page's pixels came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageMeasurement {
    /// Both sides were rasterised and compared.
    Measured(MeasuredPage),
    /// The page's pixels are not comparable; the reason is stated rather than skipped.
    Suppressed(String),
    /// The pixels could not be measured: a picture could not be rasterised or was malformed.
    Failed(String),
}

/// The file the fractions live in, beside the record's `identity.json`.
pub const FILE: &str = "pixel-fractions.json";

/// The shape version of the fractions file.
pub const SCHEMA: u32 = 1;

/// One recorded page's pixel fraction.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FractionRecord {
    /// The corpus document's id, `<family>/<name>`.
    pub document: String,
    /// The page number, counted from one.
    pub page: u32,
    /// The pixel class the page was compared in.
    pub class: OfficePixelClass,
    /// Pixels whose colour differed beyond the channel threshold.
    pub changed_pixels: u64,
    /// Pixels in the compared canvases.
    pub total_pixels: u64,
    /// The fraction as the report prints it, to six decimal places.
    pub fraction: String,
}

/// The committed fractions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fractions {
    /// The shape version.
    pub schema: u32,
    /// The pages, sorted by document and page.
    pub pages: Vec<FractionRecord>,
}

/// Where the fractions file lives under `root`.
#[must_use]
pub fn path(root: &Path) -> PathBuf {
    root.join(FILE)
}

/// Why a page's pixels cannot be compared, or `None` when they can. The comparison states this as
/// a suppression and the recorder skips the same pages, so the two cannot drift apart.
#[must_use]
pub fn pixel_blocker(
    record_page: &PageRecord,
    engine_page: &document_engine::render::RenderedPage,
    picture_over_budget: bool,
    fonts: &BTreeMap<String, String>,
    run_families: &BTreeSet<String>,
    tolerances: &OfficeTolerances,
) -> Option<String> {
    if (record_page.width_pt - engine_page.width_pt).abs() > tolerances.page_size_pt
        || (record_page.height_pt - engine_page.height_pt).abs() > tolerances.page_size_pt
    {
        return Some(format!(
            "the page size differs (the record holds {:.3} by {:.3} pt and the engine draws {:.3} \
             by {:.3} pt), so the two pictures cannot be aligned",
            record_page.width_pt,
            record_page.height_pt,
            engine_page.width_pt,
            engine_page.height_pt
        ));
    }
    if let Some(missing) = record_page.faces.iter().find(|face| {
        !is_symbol_face(face, tolerances)
            && !fonts
                .get(face.as_str())
                .is_some_and(|family| run_families.contains(family))
    }) {
        let family = fonts
            .get(missing.as_str())
            .map_or("an unknown family", String::as_str);
        return Some(format!(
            "the record drew the page in {missing} ({family}), which this run's face set does not \
             have"
        ));
    }
    if engine_page.picture.is_some() {
        return None;
    }
    Some(if picture_over_budget {
        format!(
            "the engine's page picture was not drawn because it would pass the {} byte picture \
             budget",
            document_engine::vocabulary::vocabulary()
                .render
                .picture_bytes_max
        )
    } else {
        "the engine produced no picture for the page".to_string()
    })
}

/// Measure one page's pixels once for both the recorder and the comparison: apply the shared
/// blocker, rasterise the record's own produced PDF page, and compare it with the engine picture.
#[must_use]
pub fn measure_page(
    record_page: &PageRecord,
    engine_page: &document_engine::render::RenderedPage,
    picture_over_budget: bool,
    produced_pdf: &Path,
    fonts: &BTreeMap<String, String>,
    run_families: &BTreeSet<String>,
    tolerances: &OfficeTolerances,
) -> PageMeasurement {
    if let Some(reason) = pixel_blocker(
        record_page,
        engine_page,
        picture_over_budget,
        fonts,
        run_families,
        tolerances,
    ) {
        return PageMeasurement::Suppressed(reason);
    }
    let engine_picture = engine_page
        .picture
        .as_ref()
        .expect("the blocker checked the picture");
    let record_picture = match document_engine::reading::render_page(
        produced_pdf,
        record_page.page,
        document_engine::vocabulary::vocabulary()
            .reading
            .raster_long_side_px,
        document_engine::vocabulary::vocabulary()
            .reading
            .raster_max_scale,
    ) {
        Ok(picture) => picture,
        Err(error) => {
            return PageMeasurement::Failed(format!(
                "the record's produced PDF page cannot be rasterised: {error}"
            ));
        }
    };
    let record_picture = if resamples_to_rounding(
        engine_picture.width,
        engine_picture.height,
        record_picture.width,
        record_picture.height,
    ) {
        match paint::resample(&record_picture, engine_picture.width, engine_picture.height) {
            Ok(picture) => picture,
            Err(error) => return PageMeasurement::Failed(error.to_string()),
        }
    } else {
        record_picture
    };
    let channel = tolerances.pixel.channel_threshold;
    let (changed_pixels, total_pixels) =
        match paint::pixel_fraction(engine_picture, &record_picture, channel) {
            Ok(counts) => counts,
            Err(error @ PixelError::Dimensions { .. }) => {
                return PageMeasurement::Suppressed(error.to_string());
            }
            Err(error @ PixelError::Malformed) => {
                return PageMeasurement::Failed(error.to_string());
            }
        };
    let class = paint::page_class(record_page);
    PageMeasurement::Measured(MeasuredPage {
        class,
        changed_pixels,
        total_pixels,
    })
}

/// Whether two pictures differ only by a one-pixel rounding on the short side at the same long
/// side, and can therefore be resampled onto one grid. A larger difference is not stretched.
fn resamples_to_rounding(
    first_width: u32,
    first_height: u32,
    second_width: u32,
    second_height: u32,
) -> bool {
    first_width > 0
        && first_height > 0
        && second_width > 0
        && second_height > 0
        && first_width.max(first_height) == second_width.max(second_height)
        && ((first_width == second_width && first_height.abs_diff(second_height) == 1)
            || (first_height == second_height && first_width.abs_diff(second_width) == 1))
}

/// Whether a measured fraction rose above, fell below, or matched the recorded one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ratchet {
    Regression,
    Improvement,
    Same,
}

/// Compare a measured fraction with the recorded one, exactly, by cross-multiplying counts.
#[must_use]
pub fn ratchet(recorded: &FractionRecord, changed: u64, total: u64) -> Ratchet {
    let measured = u128::from(changed) * u128::from(recorded.total_pixels);
    let committed = u128::from(recorded.changed_pixels) * u128::from(total);
    if measured > committed {
        Ratchet::Regression
    } else if measured < committed {
        Ratchet::Improvement
    } else {
        Ratchet::Same
    }
}

/// Format a pixel fraction the way the report and the file state it.
#[must_use]
pub fn fraction_string(changed: u64, total: u64) -> String {
    let fraction = if total == 0 {
        0.0
    } else {
        changed as f64 / total as f64
    };
    format!("{fraction:.6}")
}

impl Fractions {
    /// Parse the fractions file under `root` and check its shape, without judging its entries.
    pub(crate) fn parse(root: &Path) -> Result<Self, String> {
        let path = path(root);
        let bytes = std::fs::read(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let fractions: Self = serde_json::from_slice(&bytes)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        if fractions.schema != SCHEMA {
            return Err(format!(
                "{} states shape {}, not {SCHEMA}",
                path.display(),
                fractions.schema
            ));
        }
        Ok(fractions)
    }

    /// Read the fractions under `root`, against the record's own documents.
    ///
    /// # Errors
    ///
    /// The file cannot be read or parsed, its shape is not this tool's, a document is not one the
    /// corpus declares or is not a page-claimed document, a page repeats, the record holds no such
    /// document or page, the stated class is not the one the record derives, a fraction states no
    /// pixels, changed pixels exceed the total, or the stated fraction does not match its counts.
    pub fn read(root: &Path, documents: &BTreeMap<String, DocumentRecord>) -> Result<Self, String> {
        Self::parse(root)?.validate(root, documents, &BTreeSet::new())
    }

    /// Read the fractions under `root` for a record, ignoring entries of documents the record
    /// refused: those documents are reported as not compared rather than refusing the whole run.
    ///
    /// # Errors
    ///
    /// As [`Fractions::read`], for every entry whose document the record did not refuse.
    pub fn read_for(root: &Path, record: &Record) -> Result<Self, String> {
        let refused: BTreeSet<&str> = record.refused.keys().map(String::as_str).collect();
        Self::parse(root)?.validate(root, &record.documents, &refused)
    }

    /// Validate every entry against the record's documents, skipping refused documents.
    pub(crate) fn validate(
        self,
        root: &Path,
        documents: &BTreeMap<String, DocumentRecord>,
        refused: &BTreeSet<&str>,
    ) -> Result<Self, String> {
        let path = path(root);
        let mut seen = std::collections::BTreeSet::new();
        for entry in &self.pages {
            let Some(document) = corpus::documents()
                .iter()
                .find(|document| document.id == entry.document)
            else {
                return Err(format!(
                    "{} states a fraction for {}, which the corpus does not declare",
                    path.display(),
                    entry.document
                ));
            };
            if document.layout != corpus::Layout::PagesClaimed {
                return Err(format!(
                    "{} states a fraction for {}, whose cells are claimed and whose pages are not",
                    path.display(),
                    entry.document
                ));
            }
            if !seen.insert((entry.document.clone(), entry.page)) {
                return Err(format!(
                    "{} states the page {} {} twice",
                    path.display(),
                    entry.document,
                    entry.page
                ));
            }
            if refused.contains(entry.document.as_str()) {
                continue;
            }
            let Some(record) = documents.get(&entry.document) else {
                return Err(format!(
                    "{} states a fraction for {}, which the record does not hold",
                    path.display(),
                    entry.document
                ));
            };
            let Some(page) = record
                .pages
                .pages
                .iter()
                .find(|page| page.page == entry.page)
            else {
                return Err(format!(
                    "{} states a fraction for {} page {}, which the record does not hold",
                    path.display(),
                    entry.document,
                    entry.page
                ));
            };
            let class = paint::page_class(page);
            if entry.class != class {
                return Err(format!(
                    "{} states class {} for {} page {} and the record derives {}; run the oracle's \
                     `record` mode",
                    path.display(),
                    entry.class.as_str(),
                    entry.document,
                    entry.page,
                    class.as_str()
                ));
            }
            if entry.total_pixels == 0 || entry.changed_pixels > entry.total_pixels {
                return Err(format!(
                    "{} states {} of {} changed pixels for {} page {}, which is not a fraction",
                    path.display(),
                    entry.changed_pixels,
                    entry.total_pixels,
                    entry.document,
                    entry.page
                ));
            }
            if entry.fraction != fraction_string(entry.changed_pixels, entry.total_pixels) {
                return Err(format!(
                    "{} states the fraction {} for {} page {} and counts {}/{}",
                    path.display(),
                    entry.fraction,
                    entry.document,
                    entry.page,
                    entry.changed_pixels,
                    entry.total_pixels
                ));
            }
        }
        Ok(self)
    }

    /// The recorded fraction for one page.
    #[must_use]
    pub fn find(&self, document: &str, page: u32) -> Option<&FractionRecord> {
        self.pages
            .iter()
            .find(|entry| entry.document == document && entry.page == page)
    }
}

/// Merge newly measured fractions into the recorded ones: every re-measured document's entries are
/// replaced and every other document's entries are kept untouched, sorted by document and page.
#[must_use]
pub fn merge(existing: &Fractions, measured: &Fractions, replaced: &BTreeSet<String>) -> Fractions {
    let mut pages: Vec<FractionRecord> = existing
        .pages
        .iter()
        .filter(|entry| !replaced.contains(&entry.document))
        .cloned()
        .collect();
    pages.extend(measured.pages.iter().cloned());
    pages.sort_by(|one, other| {
        one.document
            .cmp(&other.document)
            .then(one.page.cmp(&other.page))
    });
    Fractions {
        schema: SCHEMA,
        pages,
    }
}

/// A fractions file written to its temporary path, ready to be published by one rename.
pub struct PreparedFractions {
    temporary: PathBuf,
    target: PathBuf,
    count: usize,
    published: bool,
}

impl PreparedFractions {
    /// Publish the prepared file over the record's fractions file.
    ///
    /// # Errors
    ///
    /// The temporary file cannot be renamed into place.
    pub fn publish(mut self) -> Result<usize, String> {
        let temporary = std::mem::take(&mut self.temporary);
        if let Err(error) = std::fs::rename(&temporary, &self.target) {
            self.temporary = temporary;
            return Err(format!("cannot write {}: {error}", self.target.display()));
        }
        self.published = true;
        Ok(self.count)
    }
}

impl Drop for PreparedFractions {
    fn drop(&mut self) {
        if !self.published {
            let _ = std::fs::remove_file(&self.temporary);
        }
    }
}

/// Prepare the fractions file under `root` without publishing it yet.
///
/// # Errors
///
/// The file cannot be serialised or its temporary file written.
pub fn prepare(root: &Path, mut fractions: Fractions) -> Result<PreparedFractions, String> {
    fractions.schema = SCHEMA;
    fractions.pages.sort_by(|one, other| {
        one.document
            .cmp(&other.document)
            .then(one.page.cmp(&other.page))
    });
    let target = path(root);
    let mut text = serde_json::to_string_pretty(&fractions)
        .map_err(|error| format!("cannot serialise {}: {error}", target.display()))?;
    text.push('\n');
    let temporary = target.with_extension("json.tmp");
    if let Err(error) = std::fs::write(&temporary, text) {
        let _ = std::fs::remove_file(&temporary);
        return Err(format!("cannot write {}: {error}", temporary.display()));
    }
    Ok(PreparedFractions {
        temporary,
        target,
        count: fractions.pages.len(),
        published: false,
    })
}

/// The calibration a record root measures with: one in the root itself, beside it in `compare/`, or
/// the committed comparison calibration when an arbitrary `--root` holds none.
///
/// # Errors
///
/// None of those places holds a calibration.
pub fn calibration_path(root: &Path) -> Result<PathBuf, String> {
    let local = root.join("calibration.json");
    if local.is_file() {
        return Ok(local);
    }
    if let Some(beside) = root
        .parent()
        .map(|parent| parent.join("compare/calibration.json"))
        && beside.is_file()
    {
        return Ok(beside);
    }
    let committed = Options::new().root.join("calibration.json");
    if committed.is_file() {
        return Ok(committed);
    }
    Err(format!(
        "no calibration.json under {} or beside it",
        root.display()
    ))
}

/// Measure the pixel fractions of `documents`, or of every compared Office document when `None`,
/// in the record `record` at `root` with the calibration at `calibration_path`, without writing
/// the file.
///
/// # Errors
///
/// The calibration cannot be read, a corpus document cannot be built or rendered, or the temporary
/// area cannot be made.
pub fn measure(
    record: &Record,
    root: &Path,
    calibration_path: &Path,
    documents: Option<&BTreeSet<String>>,
) -> Result<Fractions, String> {
    let calibration_bytes = std::fs::read(calibration_path)
        .map_err(|error| format!("cannot read {}: {error}", calibration_path.display()))?;
    let calibration: Calibration = serde_json::from_slice(&calibration_bytes)
        .map_err(|error| format!("cannot read {}: {error}", calibration_path.display()))?;
    calibration.validate()?;
    let tolerances = &calibration.office;
    let mut fonts: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    for face in &record.identity.fonts.faces {
        fonts.insert(face.face.clone(), face.family.clone());
    }
    let run_families: std::collections::BTreeSet<String> = document_engine::render::Faces::system()
        .names()
        .into_iter()
        .collect();
    let temp = crate::oracle::TempArea::new("fractions").map_err(|error| error.to_string())?;
    let assets = crate::oracle::chain::Assets::write(&temp.path().join("assets"), corpus::ASSETS)?;
    let mut pages = Vec::new();
    for document in corpus::documents() {
        if document.layout != corpus::Layout::PagesClaimed {
            continue;
        }
        if let Some(only) = documents
            && !only.contains(document.id)
        {
            continue;
        }
        let Some(entry) = record.documents.get(document.id) else {
            continue;
        };
        let built = crate::oracle::engine::build(document, temp.path(), &assets)?;
        let (rendered, marks) = document_engine::test_support::drawn::render_with_marks(
            &built.path,
            document.name(),
            document_engine::render::Faces::system(),
        );
        let document_engine::render::Rendered::Pages {
            pages: rendered, ..
        } = rendered
        else {
            return Err(format!("the engine refused to render {}", document.id));
        };
        let produced = entry.produced_path(root);
        for record_page in &entry.pages.pages {
            let Some(engine_page) = rendered
                .iter()
                .find(|page| page.number as u32 == record_page.page)
            else {
                continue;
            };
            let picture_over_budget = marks
                .iter()
                .find(|page| page.number as u32 == record_page.page)
                .is_some_and(|page| page.picture_over_budget);
            match measure_page(
                record_page,
                engine_page,
                picture_over_budget,
                &produced,
                &fonts,
                &run_families,
                tolerances,
            ) {
                PageMeasurement::Measured(measured) => pages.push(FractionRecord {
                    document: document.id.to_string(),
                    page: record_page.page,
                    class: measured.class,
                    changed_pixels: measured.changed_pixels,
                    total_pixels: measured.total_pixels,
                    fraction: fraction_string(measured.changed_pixels, measured.total_pixels),
                }),
                PageMeasurement::Suppressed(_) => {}
                PageMeasurement::Failed(detail) => {
                    return Err(format!(
                        "{} page {}: {detail}",
                        document.id, record_page.page
                    ));
                }
            }
        }
    }
    Ok(Fractions {
        schema: SCHEMA,
        pages,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recorded(changed_pixels: u64, total_pixels: u64) -> FractionRecord {
        FractionRecord {
            document: "docx/report".to_string(),
            page: 1,
            class: OfficePixelClass::Text,
            changed_pixels,
            total_pixels,
            fraction: fraction_string(changed_pixels, total_pixels),
        }
    }

    #[test]
    fn the_ratchet_compares_counts_by_cross_multiplication() {
        let record = recorded(50, 1000);
        assert_eq!(ratchet(&record, 50, 1000), Ratchet::Same);
        assert_eq!(ratchet(&record, 51, 1000), Ratchet::Regression);
        assert_eq!(ratchet(&record, 49, 1000), Ratchet::Improvement);
        assert_eq!(ratchet(&record, 100, 2000), Ratchet::Same);
        assert_eq!(ratchet(&record, 101, 2000), Ratchet::Regression);
        assert_eq!(ratchet(&record, 99, 2000), Ratchet::Improvement);
    }

    #[test]
    fn resampling_requires_a_one_pixel_rounding_on_the_short_side() {
        assert!(resamples_to_rounding(1600, 900, 1600, 899));
        assert!(resamples_to_rounding(900, 1600, 899, 1600));
        assert!(!resamples_to_rounding(1600, 900, 1600, 898));
        assert!(!resamples_to_rounding(1600, 900, 1601, 900));
    }

    #[test]
    fn a_fresh_root_measures_with_the_committed_calibration() {
        let temp = crate::oracle::TempArea::new("fractions-calibration").unwrap();
        let root = temp.path().join("record");
        let calibration = calibration_path(&root).expect("the committed calibration is found");
        assert_eq!(calibration, Options::new().root.join("calibration.json"));
        assert!(calibration.is_file());
    }

    #[test]
    fn a_fraction_for_a_workbook_whose_pages_are_not_claimed_is_refused() {
        let temp = crate::oracle::TempArea::new("fractions").unwrap();
        let root = temp.path();
        prepare(
            root,
            Fractions {
                schema: SCHEMA,
                pages: vec![FractionRecord {
                    document: "xlsx/formulas".to_string(),
                    page: 1,
                    class: OfficePixelClass::Shapes,
                    changed_pixels: 1,
                    total_pixels: 100,
                    fraction: fraction_string(1, 100),
                }],
            },
        )
        .unwrap()
        .publish()
        .unwrap();
        let error = Fractions::read(root, &BTreeMap::new()).unwrap_err();
        assert!(error.contains("cells are claimed"), "{error}");
    }
}
