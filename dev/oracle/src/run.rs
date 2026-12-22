//! The two explicit invocations, and the survey they share.
//!
//! A **survey** is one pass over the whole corpus: the engine writes every document, the outside
//! reference converts each one, and the pages it produced are described — and, for a workbook, the
//! document is converted a second time so the values the reference computed are read cell by cell.
//! Nothing is written to the
//! workspace by a survey; it lives in a temporary area that is removed when it ends.
//!
//! `verify` surveys once and compares what it found with the committed record. `record` surveys
//! **twice**, in one temporary area with a directory per survey — each with a profile of its own —
//! and refuses to write a record the reference cannot reproduce:
//! a part counts as invariant only if a second run begun later reproduces it, and producer metadata
//! is never part of the comparison.
//!
//! Every refusal here — no reference, no record, a kept document that is not the one its entry
//! describes, another version or build, another locale, paper, tolerance or font set — is answered
//! as `Err`, which the binary reports as an invocation that cannot mean anything (exit `2`). A
//! document that could not be laid out, whose pages differ, or whose engine output changed, is a
//! **verdict** (`FAIL`, exit `1`): a document the reference cannot open is a finding, never a reason
//! to stop judging the rest. A recording run writes nothing while any document fails.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::oracle::canonical;
use crate::oracle::chain::Assets;
use crate::oracle::corpus::{self, Document};
use crate::oracle::engine::{self, Built};
use crate::oracle::equivalence::{Ambient, faces_text, used_faces};
use crate::oracle::fonts::{self, FontSet};
use crate::oracle::record::{
    BlankPageRecord, CellTable, DocumentRecord, DrawnFace, EngineFontIdentity, FontIdentity,
    Identity, Invocation, Paper, Produced, Record, ReferenceIdentity, Source, Visibility, numbers,
};
use crate::oracle::reference::{Converter, Reference};
use crate::oracle::{Format, LOCALE, RE_RECORD_TOLERANCE_PT, TempArea, pages, reference, workbook};

/// The record's root: `dev/oracle/record`, beside the oracle's own sources. The crate's manifest
/// directory is the crate's root now that the oracle is a target of it, so the path carries the
/// oracle's own directory.
#[must_use]
pub fn record_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("dev/oracle")
        .join("record")
}

/// The ceiling a survey states: it starts no further document once this much time has passed, and a
/// run that reaches it fails rather than reporting a partial record. A conversion already running is
/// bounded by [`reference::CONVERSION_TIMEOUT`], so a survey can overshoot by at most that.
const SURVEY_TIMEOUT: Duration = Duration::from_secs(1800);

/// What one survey produced.
struct Survey {
    /// The full identity, when the survey covered the whole corpus and every document laid out. A
    /// survey with a failed document states none, so the parts that depend on a document — the
    /// paper, the visibility probe and the face digests — are compared only by a run whose documents
    /// all laid out. That is deliberate: those parts describe pages, and a run whose pages are
    /// missing cannot say whether they differ.
    identity: Option<Identity>,
    /// The visibility probe the survey ran.
    visibility: Visibility,
    /// Each document, in corpus order, and what became of it.
    documents: Vec<(String, Outcome)>,
}

/// What became of one corpus document.
enum Outcome {
    /// The reference laid it out and its pages were described.
    Laid(Box<DocumentRecord>, Vec<u8>),
    /// The reference could not open it, laid it out into nothing, or laid it out against what the
    /// corpus declares. A failure of the run, never a document quietly left out.
    Failed(String),
}

impl Outcome {
    /// The record, when the document was laid out.
    fn laid(&self) -> Option<&DocumentRecord> {
        match self {
            Self::Laid(document, _) => Some(document.as_ref()),
            Self::Failed(_) => None,
        }
    }
}

/// What a run judged.
pub struct Summary {
    /// How many corpus documents were judged. Always the corpus size, so the counts add up.
    pub judged: usize,
    /// How many of them failed.
    pub failed: usize,
    /// The record entries the corpus no longer declares. In `verify` they fail the run; a recording
    /// run leaves none, because it removes them.
    pub stale: Vec<String>,
}

/// Verify the committed record under `root` against the reference this machine has.
///
/// # Errors
///
/// There is no record, the reference is absent or is another version or build, the machine's
/// locale, tolerance, page-text extractor or comparison is not the one the record states, this tool
/// is not the version that wrote the record, the font set is not the one the record holds, or a
/// kept document is not the one its entry describes: the run cannot
/// mean anything and refuses before judging a page. An ambient difference is a refusal whatever the
/// documents did, so a document that failed to lay out never hides it. The parts that describe pages
/// — the paper, the visibility probe and the face digests — are compared only by a run whose
/// documents all laid out, because a run without those pages cannot say whether they differ.
pub fn verify(root: &Path, out: &mut dyn Write) -> Result<Summary, String> {
    // The cheap refusals first, from the identity alone: an upgrade, a hand-edited font
    // configuration or a changed extractor is answered before a survey spends a minute producing
    // pages nobody will look at.
    let (identity, fonts) = Record::identity(root)?;
    let reference = reference::find()?;
    let _ = writeln!(out, "{}", announce(&reference));
    if identity.reference.version != reference.version
        || identity.reference.build != reference.build
    {
        return Err(refusal(
            "the reference is not the one the record states",
            &[format!(
                "the reference is {} build {}, and the record states {} build {}",
                reference.version,
                reference.build,
                identity.reference.version,
                identity.reference.build
            )],
        ));
    }
    // The ambient state is compared before the font scan and the survey, and whatever the documents
    // do: a changed locale, tolerance or extractor is "your machine does not match this record",
    // never "this document did not lay out".
    let ambient = identity.ambient_differences(&ambient());
    if !ambient.is_empty() {
        return Err(refusal(
            "the record was produced under another identity",
            &ambient,
        ));
    }
    // The record's own integrity — every kept document is the one its entry describes — is checked
    // before the font scan and the survey: a replaced artefact is refused in a second, before a
    // minute of scanning and conversion is spent on pages nothing will be compared with.
    let record = Record::read(root, identity)?;
    let set = FontSet::resolve(&reference.installation)?;
    report_font_scan(&set, out);
    if fonts != set.config {
        return Err(refusal(
            "the font configuration the record holds is not the one this machine's font set makes",
            &["run the oracle's `record` mode to produce a record of this machine".to_string()],
        ));
    }
    let temp = TempArea::new("run")?;
    let all: Vec<&Document> = corpus::documents().iter().collect();
    let survey = survey(
        &reference,
        &set,
        &temp.path().join("survey"),
        out,
        false,
        &all,
        None,
    )?;
    if let Some(current) = &survey.identity {
        let differences = record.identity.document_differences(current);
        if !differences.is_empty() {
            return Err(refusal(
                "the record was produced under another identity",
                &differences,
            ));
        }
    }
    let stale = record.stale(&declared_ids());
    let mut failed = 0;
    for (id, outcome) in &survey.documents {
        let current = match outcome {
            Outcome::Laid(current, _) => current,
            Outcome::Failed(reason) => {
                failed += 1;
                failed_line(out, id, reason);
                continue;
            }
        };
        match record.documents.get(id) {
            None => {
                failed += 1;
                let reason = record
                    .refused(id)
                    .unwrap_or("the record holds no entry for it");
                failed_line(out, id, reason);
            }
            Some(recorded) => {
                let differences =
                    recorded.differences(current, record.identity.re_record_tolerance_pt);
                if differences.is_empty() {
                    let _ = writeln!(out, "PASS {id} — {}", describe(current));
                } else {
                    failed += 1;
                    failed_line(out, id, &differences.join("; "));
                }
            }
        }
    }
    for id in &stale {
        failed_line(out, id, "stale: the corpus no longer declares it");
    }
    Ok(Summary {
        judged: survey.documents.len(),
        failed,
        stale,
    })
}

/// Deliberately re-record the whole corpus under `root`.
///
/// # Errors
///
/// The reference is absent, a recovery copy from an earlier recording still exists, two runs do not
/// reproduce the same pages, or the record written does not read back as the one it describes: a
/// record that is not reproducible, or does not describe itself, is never reported as recorded. A
/// document that cannot be produced or laid out is a verdict (`FAIL`), not a refusal: nothing is
/// written while any document fails, and a document that fails only in the second survey is a
/// verdict too. A failure after the record is written restores the previous record, or keeps the
/// recovery copy and names its path; a recovery copy that cannot be removed is reported.
pub fn record(root: &Path, out: &mut dyn Write) -> Result<Summary, String> {
    let backup = recovery_path(root);
    if backup.exists() {
        return Err(format!(
            "{} already exists: remove the recovery copy left by an earlier record before recording",
            backup.display()
        ));
    }
    let reference = reference::find()?;
    let _ = writeln!(out, "{}", announce(&reference));
    let set = FontSet::resolve(&reference.installation)?;
    report_font_scan(&set, out);
    let temp = TempArea::new("run")?;
    let all: Vec<&Document> = corpus::documents().iter().collect();
    let first = survey(
        &reference,
        &set,
        &temp.path().join("first"),
        out,
        true,
        &all,
        None,
    )?;
    let Some(identity) = first.identity.clone() else {
        // The full identity is stated only when every document laid out, so a missing one means a
        // document failed: that is a verdict, and nothing is written. Answered before the second
        // survey, which could only be discarded.
        return Ok(nothing_recorded(&first, out));
    };
    // A second run begun later: the reference stamps the current second into what it produces, and
    // a part counts as invariant only if a later run reproduces it. Its progress is not printed
    // again: the first survey already showed what each document holds.
    std::thread::sleep(Duration::from_secs(1));
    let second = survey(
        &reference,
        &set,
        &temp.path().join("second"),
        out,
        false,
        &all,
        None,
    )?;
    // A document the second run could not lay out is the document's own verdict, exactly as in
    // `verify`, not a refusal: nothing is written either way.
    let (mut differences, second_failed) =
        reproduced(&first, &second, identity.re_record_tolerance_pt);
    if !second_failed.is_empty() {
        return Ok(second_survey_failed(&first, &second_failed, out));
    }
    // The second survey laid every document out — a failed one returned above — so it states its
    // identity.
    let second_identity = second
        .identity
        .as_ref()
        .expect("a second survey without a failed document states its identity");
    differences.extend(identity.differences(second_identity));
    if !differences.is_empty() {
        return Err(refusal(
            "the reference does not reproduce its own pages, so nothing was recorded",
            &differences,
        ));
    }
    let laid: Vec<(DocumentRecord, Vec<u8>)> = first
        .documents
        .into_iter()
        .filter_map(|(_, outcome)| match outcome {
            Outcome::Laid(document, pdf) => Some((*document, pdf)),
            Outcome::Failed(_) => None,
        })
        .collect();
    let calibration = crate::oracle::compare::fractions::calibration_path(root)?;
    let _ = writeln!(
        out,
        "measuring pixel fractions with calibration {}",
        calibration.display()
    );
    std::fs::create_dir_all(root)
        .map_err(|error| format!("cannot create {}: {error}", root.display()))?;
    // Stage and validate the new record and measure its pixel fractions before the committed
    // record changes, so a measurement or validation failure cannot leave it out of step.
    let staged = temp.path().join("staged-record");
    Record::write(&staged, &identity, &set.config, &laid)?;
    let staged_written = Record::load(&staged).map_err(|error| {
        format!(
            "the record staged at {} does not describe itself: {error}",
            staged.display()
        )
    })?;
    let written_documents: Vec<&DocumentRecord> =
        laid.iter().map(|(document, _)| document).collect();
    reads_back(&staged, &staged_written, &identity, &written_documents, &[])?;
    let fractions =
        crate::oracle::compare::fractions::measure(&staged_written, &staged, &calibration, None)?;
    let prepared = crate::oracle::compare::fractions::prepare(root, fractions)?;
    let (removed, count) = commit_record(
        root,
        &backup,
        None,
        || Record::write(root, &identity, &set.config, &laid),
        |written| reads_back(root, written, &identity, &written_documents, &[]),
        || prepared.publish(),
    )?;
    Ok(report_recorded(root, out, &laid, count, &removed))
}

const AGGREGATES_REFUSAL: &str = "the recorded union aggregates are not reproducible from its documents, so a partial re-record cannot recompute them; run a full re-record";

fn aggregates_refusal(error: String) -> String {
    refusal(AGGREGATES_REFUSAL, &[error])
}

fn paper_difference(identity: &Identity, paper: &Paper) -> Option<String> {
    (identity.paper != *paper).then(|| {
        format!(
            "the identity states the default paper {} by {} points from {} and its documents state {} by {} points from {}",
            identity.paper.width_pt,
            identity.paper.height_pt,
            identity.paper.observed_from,
            paper.width_pt,
            paper.height_pt,
            paper.observed_from
        )
    })
}

/// Deliberately re-record `selected` corpus documents under `root`, leaving every other entry alone.
///
/// The recorded ambient identity, reference, font set and every untouched declared document must
/// already be current; the union aggregates and the identity are then recomputed from all recorded
/// documents, never from the subset alone.
///
/// # Errors
///
/// A precondition is not met, the reference is absent or different, two surveys do not reproduce
/// each other, or the record written does not read back as the one it describes. A selected
/// document that cannot be laid out is a verdict (`FAIL`), not a refusal, and nothing is written.
pub fn record_subset(
    root: &Path,
    selected: &[String],
    out: &mut dyn Write,
) -> Result<Summary, String> {
    let backup = recovery_path(root);
    if backup.exists() {
        return Err(format!(
            "{} already exists: remove the recovery copy left by an earlier record before recording",
            backup.display()
        ));
    }
    let replaced: BTreeSet<String> = selected.iter().cloned().collect();
    for id in &replaced {
        if !corpus::documents()
            .iter()
            .any(|document| document.id == id.as_str())
        {
            return Err(format!("the corpus declares no document {id}"));
        }
    }
    let chosen: Vec<&Document> = corpus::documents()
        .iter()
        .filter(|document| replaced.contains(document.id))
        .collect();
    let (identity, fonts) = Record::identity(root)?;
    let untouched: BTreeSet<String> = declared_ids()
        .into_iter()
        .filter(|id| !replaced.contains(*id))
        .map(str::to_owned)
        .collect();
    let record = Record::read_rechecking(root, identity.clone(), &untouched)?;
    let ambient_differences = identity.ambient_differences(&ambient());
    if !ambient_differences.is_empty() {
        return Err(refusal(
            "the record was produced under another identity, so a partial re-record would mix two records; run a full re-record",
            &ambient_differences,
        ));
    }
    let stale = record.stale(&declared_ids());
    if !stale.is_empty() {
        return Err(refusal(
            "the record holds entries the corpus no longer declares, so a partial re-record cannot leave it current; run a full re-record",
            &stale,
        ));
    }
    let reference = reference::find()?;
    let _ = writeln!(out, "{}", announce(&reference));
    let reference_differences = reference_differences(&identity.reference, &reference);
    if !reference_differences.is_empty() {
        return Err(refusal(
            "the reference is not the one the record states, so a partial re-record would mix two records; run a full re-record",
            &reference_differences,
        ));
    }
    let set = FontSet::resolve(&reference.installation)?;
    report_font_scan(&set, out);
    let mut font_differences = Vec::new();
    if identity.fonts.config_digest != set.config_digest {
        font_differences.push(format!(
            "the font configuration is {} and the record states {}",
            set.config_digest, identity.fonts.config_digest
        ));
    }
    let current_directories: Vec<String> = set
        .directories
        .iter()
        .map(|directory| directory.to_string_lossy().into_owned())
        .collect();
    if identity.fonts.directories != current_directories {
        font_differences.push(format!(
            "the font directories are {} and the record states {}",
            faces_text(&current_directories),
            faces_text(&identity.fonts.directories)
        ));
    }
    if fonts != set.config {
        font_differences.push("the generated font configuration differs".to_string());
    }
    if !font_differences.is_empty() {
        return Err(refusal(
            "the font configuration is not the one the record holds, so a partial re-record would mix two records; run a full re-record",
            &font_differences,
        ));
    }
    let recorded_faces: Vec<String> = identity
        .fonts
        .faces
        .iter()
        .map(|face| face.face.clone())
        .collect();
    let current_faces = set.identities(&recorded_faces).map_err(|error| {
        refusal(
            "the font set is not the one the record states, so a partial re-record would mix two records; run a full re-record",
            &[error],
        )
    })?;
    if identity.fonts.faces != current_faces {
        return Err(refusal(
            "the font set is not the one the record states, so a partial re-record would mix two records; run a full re-record",
            &crate::oracle::equivalence::face_differences(
                &identity.fonts.faces,
                &current_faces,
                |face| format!("the face {face} is not one the record states"),
                |face| {
                    format!("the record states the face {face}, which the font set no longer holds")
                },
            ),
        ));
    }
    let engine_digest = document_engine::render::Faces::system().digest();
    if identity.engine_fonts.digest != engine_digest {
        return Err(refusal(
            "the engine's face set is not the one the record states, so a partial re-record would mix two records; run a full re-record",
            &[format!(
                "the engine's face set is now {engine_digest} and the record states {}",
                identity.engine_fonts.digest
            )],
        ));
    }
    let mut missing = Vec::new();
    for document in corpus::documents() {
        if replaced.contains(document.id) {
            continue;
        }
        if !record.documents.contains_key(document.id) {
            let reason = record
                .refused(document.id)
                .unwrap_or("the record holds no entry for it");
            missing.push(format!("{}: {reason}", document.id));
        }
    }
    if !missing.is_empty() {
        return Err(refusal(
            "a partial re-record needs every other declared document recorded so the union aggregates can be recomputed; run a full re-record",
            &missing,
        ));
    }
    let identity_faces: BTreeSet<String> = identity
        .fonts
        .faces
        .iter()
        .map(|face| face.face.clone())
        .collect();
    let selected_missing = replaced.iter().any(|id| !record.documents.contains_key(id));
    let mut aggregate_differences = Vec::new();
    let recorded_aggregates = if selected_missing {
        let untouched: Vec<&DocumentRecord> = record
            .documents
            .iter()
            .filter(|(id, _)| !replaced.contains(id.as_str()))
            .map(|(_, document)| document)
            .collect();
        let recorded = unions(untouched).map_err(aggregates_refusal)?;
        for face in &recorded.used_faces {
            if !identity_faces.contains(face) {
                aggregate_differences.push(format!(
                    "the identity does not state the face {face}, which the untouched documents draw in"
                ));
            }
        }
        for face in &recorded.engine_faces {
            match identity
                .engine_fonts
                .faces
                .iter()
                .find(|stated| stated.face == face.face)
            {
                Some(stated) if stated.digest != face.digest => aggregate_differences.push(format!(
                    "the engine face {} is {} and the record states {}",
                    face.face, face.digest, stated.digest
                )),
                Some(_) => {}
                None => aggregate_differences.push(format!(
                    "the identity does not state the engine face {}, which the untouched documents draw in",
                    face.face
                )),
            }
        }
        None
    } else {
        Some(aggregates(&record.documents).map_err(aggregates_refusal)?)
    };
    if let Some(recorded_aggregates) = &recorded_aggregates {
        if let Some(difference) = paper_difference(&identity, &recorded_aggregates.paper) {
            aggregate_differences.push(difference);
        }
        let document_faces: BTreeSet<String> =
            recorded_aggregates.used_faces.iter().cloned().collect();
        if identity_faces != document_faces {
            aggregate_differences.push(format!(
                "the identity states the faces {} and its documents draw in {}",
                faces_text(&identity_faces.iter().cloned().collect::<Vec<_>>()),
                faces_text(&recorded_aggregates.used_faces)
            ));
        }
        if identity.engine_fonts.faces != recorded_aggregates.engine_faces {
            aggregate_differences.push(
                "the identity's engine faces are not the ones its documents state".to_string(),
            );
        }
    } else if !replaced.contains(corpus::WORKBOOK.id) {
        let recorded_paper = recorded_paper(&record.documents).map_err(aggregates_refusal)?;
        if let Some(difference) = paper_difference(&identity, &recorded_paper) {
            aggregate_differences.push(difference);
        }
    }
    if !aggregate_differences.is_empty() {
        return Err(refusal(AGGREGATES_REFUSAL, &aggregate_differences));
    }
    let existing_fractions = crate::oracle::compare::fractions::Fractions::parse(root)?;
    let temp = TempArea::new("run")?;
    let probe_root = temp.path().join("visibility-probe");
    let converter = Converter::new(&reference, &probe_root.join("reference"), &set.config)?;
    let probed = visibility(&converter, &set, &probe_root.join("probe"))?;
    let probe_differences = visibility_differences(&identity.fonts.visibility, &probed);
    if !probe_differences.is_empty() {
        return Err(refusal(
            "the visibility probe is not the one the record states, so a partial re-record would mix two records; run a full re-record",
            &probe_differences,
        ));
    }
    let first = survey(
        &reference,
        &set,
        &temp.path().join("first"),
        out,
        true,
        &chosen,
        Some(&probed),
    )?;
    if first
        .documents
        .iter()
        .any(|(_, outcome)| matches!(outcome, Outcome::Failed(_)))
    {
        return Ok(nothing_recorded(&first, out));
    }
    std::thread::sleep(Duration::from_secs(1));
    let second = survey(
        &reference,
        &set,
        &temp.path().join("second"),
        out,
        false,
        &chosen,
        None,
    )?;
    let (mut differences, second_failed) =
        reproduced(&first, &second, identity.re_record_tolerance_pt);
    if !second_failed.is_empty() {
        return Ok(second_survey_failed(&first, &second_failed, out));
    }
    if first.visibility != second.visibility {
        differences.push(format!(
            "the visibility probe changed from {} in {} to {} in {}",
            first.visibility.probe_face,
            faces_text(&first.visibility.used_families),
            second.visibility.probe_face,
            faces_text(&second.visibility.used_families)
        ));
    }
    if !differences.is_empty() {
        return Err(refusal(
            "the reference does not reproduce its own pages, so nothing was recorded",
            &differences,
        ));
    }
    let visible = first.visibility.clone();
    let laid: Vec<(DocumentRecord, Vec<u8>)> = first
        .documents
        .into_iter()
        .filter_map(|(_, outcome)| match outcome {
            Outcome::Laid(document, pdf) => Some((*document, pdf)),
            Outcome::Failed(_) => None,
        })
        .collect();
    let mut merged_documents = record.documents.clone();
    for (document, _) in &laid {
        merged_documents.insert(document.id.clone(), document.clone());
    }
    let new_identity = aggregate_identity(&identity, &set, &visible, &merged_documents)?;
    let calibration = crate::oracle::compare::fractions::calibration_path(root)?;
    let _ = writeln!(
        out,
        "measuring pixel fractions with calibration {}",
        calibration.display()
    );
    let staged = temp.path().join("staged-record");
    copy_record_for_partial(root, &staged)?;
    Record::write_partial(&staged, &new_identity, &set.config, &laid)?;
    let staged_written = Record::load_rechecking(&staged, &replaced).map_err(|error| {
        format!(
            "the record staged at {} does not describe itself: {error}",
            staged.display()
        )
    })?;
    let written_documents: Vec<&DocumentRecord> =
        laid.iter().map(|(document, _)| document).collect();
    let untouched: Vec<&DocumentRecord> = record
        .documents
        .iter()
        .filter(|(id, _)| !replaced.contains(id.as_str()))
        .map(|(_, document)| document)
        .collect();
    reads_back(
        &staged,
        &staged_written,
        &new_identity,
        &written_documents,
        &untouched,
    )?;
    let measured = crate::oracle::compare::fractions::measure(
        &staged_written,
        &staged,
        &calibration,
        Some(&replaced),
    )?;
    let merged_fractions =
        crate::oracle::compare::fractions::merge(&existing_fractions, &measured, &replaced);
    let merged_fractions =
        merged_fractions.validate(&staged, &staged_written.documents, &BTreeSet::new())?;
    let prepared = crate::oracle::compare::fractions::prepare(root, merged_fractions)?;
    let ((), count) = commit_record(
        root,
        &backup,
        Some(&replaced),
        || Record::write_partial(root, &new_identity, &set.config, &laid),
        |written| reads_back(root, written, &new_identity, &written_documents, &untouched),
        || prepared.publish(),
    )?;
    Ok(report_recorded(root, out, &laid, count, &[]))
}

/// Every difference between the reference the record states and the one this machine has.
fn reference_differences(recorded: &ReferenceIdentity, current: &Reference) -> Vec<String> {
    [
        (
            "program",
            recorded.program.as_str(),
            current.program.clone(),
        ),
        (
            "version",
            recorded.version.as_str(),
            current.version.clone(),
        ),
        ("build", recorded.build.as_str(), current.build.clone()),
        (
            "installation",
            recorded.installation.as_str(),
            current.installation.to_string_lossy().into_owned(),
        ),
        (
            "launcher",
            recorded.launcher.as_str(),
            current.launcher.to_string_lossy().into_owned(),
        ),
    ]
    .into_iter()
    .filter(|(_, recorded, current)| *recorded != current.as_str())
    .map(|(what, recorded, current)| {
        format!("the reference's {what} is {current} and the record states {recorded}")
    })
    .collect()
}

/// The union aggregates an identity states, recomputed from every recorded document.
#[derive(Debug)]
pub(crate) struct Aggregates {
    /// The default paper, observed from the workbook's first recorded page.
    pub paper: Paper,
    /// Every face any recorded page drew a glyph in, sorted.
    pub used_faces: Vec<String>,
    /// Every face any engine page drew text in, sorted by name.
    pub engine_faces: Vec<DrawnFace>,
}

/// The union of the faces recorded documents draw in, and the engine faces they state.
#[derive(Debug)]
pub(crate) struct Unions {
    /// Every face any recorded page drew a glyph in, sorted.
    pub used_faces: Vec<String>,
    /// Every face any engine page drew text in, sorted by name.
    pub engine_faces: Vec<DrawnFace>,
}

/// Recompute the face unions from `documents`.
///
/// # Errors
///
/// A record states one face with two digests across its documents.
pub(crate) fn unions<'a>(
    documents: impl IntoIterator<Item = &'a DocumentRecord>,
) -> Result<Unions, String> {
    let mut used = BTreeSet::new();
    let mut engine: BTreeMap<String, String> = BTreeMap::new();
    for document in documents {
        used.extend(document.faces.used.iter().cloned());
        for face in &document.engine_faces {
            match engine.get(&face.face) {
                Some(digest) if *digest != face.digest => {
                    return Err(format!(
                        "the record states the engine face {} with two digests ({} and {}) across its documents",
                        face.face, digest, face.digest
                    ));
                }
                _ => {
                    engine.insert(face.face.clone(), face.digest.clone());
                }
            }
        }
    }
    let engine_faces = engine
        .into_iter()
        .map(|(face, digest)| DrawnFace { face, digest })
        .collect();
    Ok(Unions {
        used_faces: used.into_iter().collect(),
        engine_faces,
    })
}

/// The default paper, observed from the workbook's first recorded page.
fn recorded_paper(documents: &BTreeMap<String, DocumentRecord>) -> Result<Paper, String> {
    let workbook = documents.get(corpus::WORKBOOK.id).ok_or_else(|| {
        format!(
            "the record holds no entry for {}, so the default paper cannot be recomputed",
            corpus::WORKBOOK.id
        )
    })?;
    let page = workbook.pages.pages.first().ok_or_else(|| {
        format!(
            "the record holds no page for {}, so the default paper cannot be recomputed",
            corpus::WORKBOOK.id
        )
    })?;
    Ok(Paper {
        width_pt: page.width_pt,
        height_pt: page.height_pt,
        observed_from: corpus::WORKBOOK.id.to_string(),
    })
}

/// Recompute the union aggregates from a mixed set of recorded documents.
///
/// # Errors
///
/// The workbook's entry or page is absent, or a record states one face with two digests.
pub(crate) fn aggregates(
    documents: &BTreeMap<String, DocumentRecord>,
) -> Result<Aggregates, String> {
    let paper = recorded_paper(documents)?;
    let unions = unions(documents.values())?;
    Ok(Aggregates {
        paper,
        used_faces: unions.used_faces,
        engine_faces: unions.engine_faces,
    })
}

/// The sentences stating how `current`'s visibility probe differs from `recorded`'s.
pub(crate) fn visibility_differences(recorded: &Visibility, current: &Visibility) -> Vec<String> {
    if recorded == current {
        Vec::new()
    } else {
        vec![format!(
            "the visibility probe changed: the record states {} in {} and this survey probed {} in {}",
            recorded.probe_face,
            faces_text(&recorded.used_families),
            current.probe_face,
            faces_text(&current.used_families)
        )]
    }
}

/// The identity a partial re-record publishes: the recorded identity with its union aggregates
/// recomputed from every recorded document.
fn aggregate_identity(
    recorded: &Identity,
    set: &FontSet,
    visibility: &Visibility,
    documents: &BTreeMap<String, DocumentRecord>,
) -> Result<Identity, String> {
    let aggregates = aggregates(documents)?;
    let mut identity = recorded.clone();
    identity.paper = aggregates.paper;
    identity.fonts.visibility = visibility.clone();
    identity.fonts.faces = set.identities(&aggregates.used_faces)?;
    identity.engine_fonts.faces = aggregates.engine_faces;
    Ok(identity)
}

/// Copy the record entries a partial write reads and preserves into a staging root.
fn copy_record_for_partial(root: &Path, staged: &Path) -> Result<(), String> {
    std::fs::create_dir_all(staged)
        .map_err(|error| format!("cannot create {}: {error}", staged.display()))?;
    for name in ["documents", "fonts.conf"] {
        let source = root.join(name);
        if record_entry(&source)?.is_some() {
            copy_path(&source, &staged.join(name))?;
        }
    }
    Ok(())
}

/// The differences between the two surveys of one recording run, and the documents the second run
/// did not lay out. The first survey is complete — a recording run checks its identity before it runs
/// the second — and the two are matched by id, so a document the second run failed is reported as
/// that document's verdict rather than mis-paired with another.
fn reproduced<'a>(
    first: &'a Survey,
    second: &Survey,
    tolerance_pt: f64,
) -> (Vec<String>, Vec<(&'a str, String)>) {
    let mut differences = Vec::new();
    let mut failed = Vec::new();
    for (id, outcome) in &first.documents {
        let left = outcome
            .laid()
            .expect("a complete first survey laid every document out");
        match second
            .documents
            .iter()
            .find(|(other, _)| other == id)
            .map(|(_, outcome)| outcome)
        {
            Some(Outcome::Laid(right, _)) => differences.extend(
                left.differences(right, tolerance_pt)
                    .into_iter()
                    .map(|difference| format!("{id}: {difference}")),
            ),
            Some(Outcome::Failed(reason)) => {
                failed.push((id.as_str(), format!("the second run failed: {reason}")));
            }
            None => failed.push((
                id.as_str(),
                "the second run has no verdict for it".to_string(),
            )),
        }
    }
    (differences, failed)
}

/// The recovery copy's path: beside the record root, never inside the committed record tree.
fn recovery_path(root: &Path) -> PathBuf {
    let absolute = std::path::absolute(root).unwrap_or_else(|_| root.to_path_buf());
    let name = absolute.file_name().map_or_else(
        || "record".to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    match absolute.parent() {
        Some(parent) => parent.join(format!("{name}-record-before")),
        None => std::env::temp_dir().join(format!("{name}-record-before")),
    }
}

/// The entries a recording run publishes; a rollback restores only these, leaving the record's README
/// and other hand-kept files alone.
const RECORD_ENTRIES: [&str; 4] = [
    "documents",
    "fonts.conf",
    "identity.json",
    "pixel-fractions.json",
];

/// Copy the record-owned entries of `root` under `backup`, when they exist, so a failure after a
/// commit can restore them.
fn snapshot_record(root: &Path, backup: &Path) -> Result<(), String> {
    std::fs::create_dir_all(backup)
        .map_err(|error| format!("cannot create {}: {error}", backup.display()))?;
    for name in RECORD_ENTRIES {
        let source = root.join(name);
        if record_entry(&source)?.is_some() {
            copy_path(&source, &backup.join(name))?;
        }
    }
    Ok(())
}

/// Restore the record-owned entries of `root` from `backup`, removing entries the failed write
/// created that did not exist before.
fn restore_record(root: &Path, backup: &Path) -> Result<(), String> {
    for name in RECORD_ENTRIES {
        let target = root.join(name);
        if let Some(metadata) = record_entry(&target)? {
            if metadata.is_dir() {
                std::fs::remove_dir_all(&target)
                    .map_err(|error| format!("cannot remove {}: {error}", target.display()))?;
            } else {
                std::fs::remove_file(&target)
                    .map_err(|error| format!("cannot remove {}: {error}", target.display()))?;
            }
        }
        let source = backup.join(name);
        if record_entry(&source)?.is_some() {
            copy_path(&source, &target)?;
        }
    }
    Ok(())
}

/// Snapshot the record, run `write`, read it back, publish the prepared fractions, and remove the
/// recovery copy — or restore the previous record and name the copy if any step fails.
fn commit_record<W>(
    root: &Path,
    backup: &Path,
    recheck: Option<&BTreeSet<String>>,
    write: impl FnOnce() -> Result<W, String>,
    read_back: impl FnOnce(&Record) -> Result<(), String>,
    publish: impl FnOnce() -> Result<usize, String>,
) -> Result<(W, usize), String> {
    if let Err(error) = snapshot_record(root, backup) {
        let cleanup = match std::fs::remove_dir_all(backup) {
            Ok(()) => String::new(),
            Err(cleanup) => format!(
                "; the partial recovery copy {} could not be removed: {cleanup}; remove it before recording again",
                backup.display()
            ),
        };
        return Err(format!("{error}{cleanup}"));
    }
    let committed = (|| -> Result<(W, usize), String> {
        let written = write()?;
        // Read back what was written, and compare it with what was written: a record that does not
        // describe itself, or reads back as something else, is a failed write — never a successful
        // run that leaves a broken record for the next reader.
        let loaded = match recheck {
            Some(only) => Record::load_rechecking(root, only),
            None => Record::load(root),
        }
        .map_err(|error| {
            format!(
                "the record written to {} does not describe itself: {error}",
                root.display()
            )
        })?;
        read_back(&loaded)?;
        let count = publish()?;
        Ok((written, count))
    })();
    match committed {
        Ok(committed) => {
            if let Err(error) = std::fs::remove_dir_all(backup) {
                return Err(format!(
                    "the record was written, but the recovery copy {} could not be removed: {error}; remove it before recording again",
                    backup.display()
                ));
            }
            Ok(committed)
        }
        Err(error) => {
            let cleanup = match restore_record(root, backup) {
                Ok(()) => match std::fs::remove_dir_all(backup) {
                    Ok(()) => String::new(),
                    Err(cleanup) => format!(
                        "; the previous record was restored, but the recovery copy {} could not be removed: {cleanup}; remove it before recording again",
                        backup.display()
                    ),
                },
                Err(restore) => format!(
                    "; the previous record could not be restored: {restore}; the recovery copy is \
                     at {}",
                    backup.display()
                ),
            };
            Err(format!("{error}{cleanup}"))
        }
    }
}

/// The metadata of a record entry, `None` when it is absent, and a refusal for an entry that is a
/// symlink: a rollback must copy what the record holds, never materialise another target.
fn record_entry(path: &Path) -> Result<Option<std::fs::Metadata>, String> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            Err(format!("{} is a symlink", path.display()))
        }
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("cannot read {}: {error}", path.display())),
    }
}

/// Copy a file or a directory tree.
fn copy_path(from: &Path, to: &Path) -> Result<(), String> {
    let Some(metadata) = record_entry(from)? else {
        return Err(format!("{} does not exist", from.display()));
    };
    if metadata.is_dir() {
        std::fs::create_dir_all(to)
            .map_err(|error| format!("cannot create {}: {error}", to.display()))?;
        let entries = std::fs::read_dir(from)
            .map_err(|error| format!("cannot read {}: {error}", from.display()))?;
        for entry in entries {
            let entry =
                entry.map_err(|error| format!("cannot read {}: {error}", from.display()))?;
            copy_path(&entry.path(), &to.join(entry.file_name()))?;
        }
    } else {
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
        }
        std::fs::copy(from, to)
            .map_err(|error| format!("cannot copy {}: {error}", from.display()))?;
    }
    Ok(())
}

/// Refuse a record that does not read back as the one just written: the same identity, and every
/// entry as it was written, with the untouched entries left unchanged.
fn reads_back(
    root: &Path,
    written: &Record,
    identity: &Identity,
    documents: &[&DocumentRecord],
    untouched: &[&DocumentRecord],
) -> Result<(), String> {
    if written.identity != *identity {
        return Err(format!(
            "the record written to {} reads back with another identity",
            root.display()
        ));
    }
    let expected = documents.len() + untouched.len();
    if written.documents.len() != expected {
        return Err(format!(
            "the record written to {} holds {} entries and {} were written",
            root.display(),
            written.documents.len(),
            expected
        ));
    }
    for document in documents {
        if written.documents.get(&document.id) != Some(&document.with_shape()) {
            return Err(format!(
                "the record written to {} does not read back as {} was written",
                root.display(),
                document.id
            ));
        }
    }
    for document in untouched {
        if written.documents.get(&document.id) != Some(*document) {
            return Err(format!(
                "the record written to {} no longer holds the untouched entry {}",
                root.display(),
                document.id
            ));
        }
    }
    Ok(())
}

/// The verdict for a first survey that could not lay every document out.
fn nothing_recorded(survey: &Survey, out: &mut dyn Write) -> Summary {
    let mut failed = 0;
    for (id, outcome) in &survey.documents {
        if let Outcome::Failed(reason) = outcome {
            failed += 1;
            failed_line(out, id, reason);
        }
    }
    let _ = writeln!(
        out,
        "nothing was recorded: a document the corpus declares was not laid out"
    );
    Summary {
        judged: survey.documents.len(),
        failed,
        stale: Vec::new(),
    }
}

/// The verdict for a second survey that did not lay every document out.
fn second_survey_failed(
    first: &Survey,
    second_failed: &[(&str, String)],
    out: &mut dyn Write,
) -> Summary {
    for (id, reason) in second_failed {
        failed_line(out, id, reason);
    }
    let _ = writeln!(
        out,
        "nothing was recorded: the reference laid a document out once and not twice"
    );
    Summary {
        judged: first.documents.len(),
        failed: second_failed.len(),
        stale: Vec::new(),
    }
}

/// Report a completed recording run, naming any entries a full re-record removed.
fn report_recorded(
    root: &Path,
    out: &mut dyn Write,
    laid: &[(DocumentRecord, Vec<u8>)],
    count: usize,
    removed: &[String],
) -> Summary {
    let _ = writeln!(
        out,
        "recorded {count} pixel fractions in {}",
        crate::oracle::compare::fractions::path(root).display()
    );
    for (document, _) in laid {
        let _ = writeln!(out, "RECORDED {}", document.id);
    }
    for id in removed {
        let _ = writeln!(out, "REMOVED {id} — the corpus no longer declares it");
    }
    let _ = writeln!(
        out,
        "recorded {} documents under {}; review the diff before committing it",
        laid.len(),
        root.display()
    );
    Summary {
        judged: laid.len(),
        failed: 0,
        stale: Vec::new(),
    }
}

/// The ids the corpus declares.
fn declared_ids() -> Vec<&'static str> {
    corpus::documents()
        .iter()
        .map(|document| document.id)
        .collect()
}

/// The line every run prints before it judges anything.
fn announce(reference: &Reference) -> String {
    format!(
        "reference: {} {} (build {}, {})",
        reference.program,
        reference.version,
        reference.build,
        reference.installation.display()
    )
}

/// Name the font subtrees the scan did not see, when it did not see all of them: a machine with a deep
/// directory, a directory link or a directory it may not read would otherwise lose faces without a
/// word.
fn report_font_scan(set: &FontSet, out: &mut dyn Write) {
    if let Some(line) = set.unseen_line() {
        let _ = writeln!(out, "{line}");
    }
}

/// A refusal, as one sentence followed by one line per difference.
fn refusal(what: &str, differences: &[String]) -> String {
    let mut message = format!("{what}:");
    for difference in differences {
        let _ = write!(message, "\n  {difference}");
    }
    message
}

/// One document's verdict, as every run prints it.
fn failed_line(out: &mut dyn Write, id: &str, reason: &str) {
    let _ = writeln!(out, "FAIL {id} — {reason}");
}

/// One pass over `documents`, in `root`, with a profile of its own.
fn survey(
    reference: &Reference,
    set: &FontSet,
    root: &Path,
    out: &mut dyn Write,
    progress: bool,
    selected: &[&Document],
    visible: Option<&Visibility>,
) -> Result<Survey, String> {
    let deadline = std::time::Instant::now() + SURVEY_TIMEOUT;
    let assets = Assets::write(&root.join("corpus/assets"), corpus::ASSETS)?;
    let converter = Converter::new(reference, &root.join("reference"), &set.config)?;
    let visible = match visible {
        Some(visible) => visible.clone(),
        None => visibility(&converter, set, &root.join("probe"))?,
    };
    let mut documents = Vec::with_capacity(selected.len());
    for document in selected.iter().copied() {
        if std::time::Instant::now() > deadline {
            return Err(format!(
                "the survey reached its ceiling of {} seconds before {}",
                SURVEY_TIMEOUT.as_secs(),
                document.id
            ));
        }
        let outcome = lay_out(document, &root.join("corpus"), &assets, &converter, set);
        if progress {
            match &outcome {
                Outcome::Laid(record, _) => {
                    let _ = writeln!(out, "  {} — {}", record.id, describe(record));
                }
                Outcome::Failed(reason) => {
                    let _ = writeln!(out, "  {} — FAILED: {reason}", document.id);
                }
            }
        }
        documents.push((document.id.to_string(), outcome));
    }
    let ambient = ambient();
    let complete = selected.len() == corpus::documents().len()
        && documents
            .iter()
            .all(|(_, outcome)| matches!(outcome, Outcome::Laid(..)));
    let identity = if complete {
        Some(identity(
            &documents,
            reference,
            set,
            visible.clone(),
            ambient,
            drawn_faces(&documents),
        )?)
    } else {
        None
    };
    Ok(Survey {
        identity,
        visibility: visible,
        documents,
    })
}

/// Every face any engine page of the survey drew text in, sorted by name.
fn drawn_faces(documents: &[(String, Outcome)]) -> Vec<DrawnFace> {
    let mut faces: BTreeMap<String, String> = BTreeMap::new();
    for (_, outcome) in documents {
        if let Some(record) = outcome.laid() {
            for face in &record.engine_faces {
                faces
                    .entry(face.face.clone())
                    .or_insert_with(|| face.digest.clone());
            }
        }
    }
    faces
        .into_iter()
        .map(|(face, digest)| DrawnFace { face, digest })
        .collect()
}

/// The tool that writes a record, as the record names it. The name is preserved rather than derived:
/// the committed record states it and verification compares it (`crate::oracle::RECORDED_BY`).
fn recorded_by() -> String {
    crate::oracle::RECORDED_BY.to_string()
}

/// The identity parts that do not depend on any document: what this machine's engine and oracle
/// state, which a run compares the record's own against before judging a page.
pub(crate) fn ambient() -> Ambient {
    Ambient {
        recorded_by: recorded_by(),
        page_text_extractor: crate::oracle::page_text_extractor(),
        comparison: crate::oracle::comparison(),
        line_band_pt: document_engine::vocabulary::vocabulary()
            .render
            .line_band_pt,
        line_gap_pt: document_engine::vocabulary::vocabulary().render.line_gap_pt,
        min_picture_pt: document_engine::vocabulary::vocabulary()
            .render
            .min_picture_pt,
        invocation: Invocation {
            arguments: reference::ARGUMENTS
                .iter()
                .map(|argument| (*argument).to_string())
                .collect(),
            filters: Format::ALL
                .into_iter()
                .map(|format| (format.name().to_string(), format.filter().to_string()))
                .collect(),
            recalculation: reference::RECALCULATION.to_string(),
        },
        locale: LOCALE.to_string(),
        re_record_tolerance_pt: RE_RECORD_TOLERANCE_PT,
    }
}

/// The identity a complete survey was produced under.
fn identity(
    documents: &[(String, Outcome)],
    reference: &Reference,
    set: &FontSet,
    visible: Visibility,
    ambient: Ambient,
    drawn_faces: Vec<DrawnFace>,
) -> Result<Identity, String> {
    let laid: Vec<&DocumentRecord> = documents
        .iter()
        .filter_map(|(_, outcome)| outcome.laid())
        .collect();
    Ok(Identity {
        schema: crate::oracle::record::SCHEMA,
        recorded_by: ambient.recorded_by,
        page_text_extractor: ambient.page_text_extractor,
        comparison: ambient.comparison,
        line_band_pt: ambient.line_band_pt,
        line_gap_pt: ambient.line_gap_pt,
        min_picture_pt: ambient.min_picture_pt,
        reference: ReferenceIdentity {
            program: reference.program.clone(),
            version: reference.version.clone(),
            build: reference.build.clone(),
            installation: reference.installation.to_string_lossy().into_owned(),
            launcher: reference.launcher.to_string_lossy().into_owned(),
        },
        invocation: ambient.invocation,
        locale: ambient.locale,
        paper: paper(&laid),
        re_record_tolerance_pt: ambient.re_record_tolerance_pt,
        fonts: FontIdentity {
            config_digest: set.config_digest.clone(),
            directories: set
                .directories
                .iter()
                .map(|directory| directory.to_string_lossy().into_owned())
                .collect(),
            visibility: visible,
            faces: set.identities(&survey_faces(&laid))?,
        },
        engine_fonts: EngineFontIdentity {
            digest: document_engine::render::Faces::system().digest(),
            faces: drawn_faces,
        },
    })
}

/// Produce one corpus document with the engine and lay it out with the reference. Every failure is
/// the document's own and is answered as one, so the rest of the corpus is still judged.
fn lay_out(
    document: &Document,
    corpus: &Path,
    assets: &Assets,
    converter: &Converter,
    set: &FontSet,
) -> Outcome {
    let built = match engine::build(document, corpus, assets) {
        Ok(built) => built,
        Err(reason) => return Outcome::Failed(reason),
    };
    if let corpus::Layout::ReferenceRefused(_) = document.layout {
        return match refused_record(document, &built, set) {
            Ok(mut record) => {
                record.engine_faces = engine_faces(&built, document);
                Outcome::Laid(Box::new(record), Vec::new())
            }
            Err(reason) => Outcome::Failed(reason),
        };
    }
    let produced = corpus.join("produced").join(document.id.replace('/', "-"));
    let pdf = match converter.convert(&built.path, &produced) {
        Ok(pdf) => pdf,
        Err(reason) => return Outcome::Failed(reason),
    };
    // A workbook is converted a second time, with its own filter, so the reference's own computed
    // values are recorded beside its pages: a page draws a formatted display, and a cell's answer is
    // not a display. The export is a reading of the reference, not of the engine, so it is the
    // outside opinion the cell comparison judges the engine's computation against.
    let cells = match document.format {
        Format::Xlsx => {
            let directory = corpus
                .join("produced-cells")
                .join(document.id.replace('/', "-"));
            match reference_cells(document, &built, converter, &directory) {
                Ok(cells) => Some(cells),
                Err(reason) => return Outcome::Failed(reason),
            }
        }
        Format::Docx | Format::Pptx => None,
    };
    match document_record(document, &built, &pdf, cells, set) {
        Ok(mut record) => {
            record.engine_faces = engine_faces(&built, document);
            Outcome::Laid(Box::new(record), pdf)
        }
        Err(reason) => Outcome::Failed(reason),
    }
}

/// The filter the reference converts a workbook with when its computed cells are read: its own
/// `xlsx` export. The profile's recalculation mode ([`reference::RECALCULATION`]) decides whether the
/// values it states were recomputed on load.
const WORKBOOK_FILTER: &str = "Calc MS Excel 2007 XML";

/// The reference's own per-cell values for a workbook: a second conversion, with the workbook's own
/// export filter, read cell by cell.
fn reference_cells(
    document: &Document,
    built: &Built,
    converter: &Converter,
    directory: &Path,
) -> Result<CellTable, String> {
    let bytes = converter.convert_to(
        built.path.as_path(),
        directory,
        WORKBOOK_FILTER,
        document.format.name(),
    )?;
    let exported = workbook::read(&bytes)?;
    Ok(exported.table(document.volatile_cells, reference::RECALCULATION))
}

/// The faces the engine's own pages of `built` drew text in, with the digest of each face's file.
///
/// The engine draws a produced page with `Faces::system`, the set the comparison renders with, so
/// these are the files that decided the picture the Office half judges. A page names the family
/// each face was chosen as; the set's own order resolves that name to the face it holds.
fn engine_faces(built: &Built, document: &Document) -> Vec<DrawnFace> {
    let faces = document_engine::render::Faces::system();
    let document_engine::render::Rendered::Pages { pages, .. } =
        document_engine::render::render(&built.path, document.name(), faces)
    else {
        return Vec::new();
    };
    let names = faces.names();
    let mut drawn: BTreeMap<String, String> = BTreeMap::new();
    for name in pages.iter().flat_map(|page| page.faces.iter()) {
        if let Some(index) = names.iter().position(|held| held == name) {
            drawn
                .entry(name.clone())
                .or_insert_with(|| faces.face_digest(index));
        }
    }
    drawn
        .into_iter()
        .map(|(face, digest)| DrawnFace { face, digest })
        .collect()
}

/// Whether the reference could see the machine's own font set, shown by a probe document that names
/// one face and by the face its page was actually laid out in.
fn visibility(converter: &Converter, set: &FontSet, root: &Path) -> Result<Visibility, String> {
    std::fs::create_dir_all(root)
        .map_err(|error| format!("cannot create {}: {error}", root.display()))?;
    let input = root.join("probe.docx");
    std::fs::write(&input, reference::probe_document(fonts::PROBE_FACE)?)
        .map_err(|error| format!("cannot write {}: {error}", input.display()))?;
    let pdf = converter.convert(&input, &root.join("produced"))?;
    let pages = pages::describe(&pdf)?.pages;
    let used: BTreeSet<String> = pages.iter().flat_map(|page| page.faces.clone()).collect();
    let families: BTreeSet<String> = used
        .iter()
        .filter_map(|name| set.resolve_face(name))
        .map(|face| face.family.clone())
        .collect();
    let stated = families.iter().cloned().collect::<Vec<_>>().join(", ");
    if families.is_empty() {
        return Err(format!(
            "the visibility probe names {}, and the page it produced draws in no face the configuration holds",
            fonts::PROBE_FACE
        ));
    }
    if !families
        .iter()
        .any(|family| family.eq_ignore_ascii_case(fonts::PROBE_FACE))
    {
        return Err(format!(
            "the reference could not see the machine's font set: the probe names {}, and its page was laid out in {stated}",
            fonts::PROBE_FACE
        ));
    }
    Ok(Visibility {
        probe_face: fonts::PROBE_FACE.to_string(),
        used_families: families.into_iter().collect(),
    })
}

/// The paper a document that states no page setup is printed on, taken from the workbook's first
/// page.
///
/// A survey states an identity only when every document laid out, and a laid-out document holds at
/// least one page — [`pages::describe`] refuses a PDF with no page — so a complete survey's laid
/// documents always hold the workbook and its first page.
fn paper(laid: &[&DocumentRecord]) -> Paper {
    let page = laid
        .iter()
        .find(|document| document.id == corpus::WORKBOOK.id)
        .and_then(|document| document.pages.pages.first())
        .expect("a complete survey laid the workbook out into a page");
    Paper {
        width_pt: page.width_pt,
        height_pt: page.height_pt,
        observed_from: corpus::WORKBOOK.id.to_string(),
    }
}

/// Every face any page of the survey drew a glyph in, sorted.
fn survey_faces(documents: &[&DocumentRecord]) -> Vec<String> {
    documents
        .iter()
        .flat_map(|document| document.faces.used.iter().cloned())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// One document's record from what the engine wrote, the pages the reference laid out and the
/// faces it drew.
fn document_entry(
    document: &Document,
    built: &Built,
    set: &FontSet,
    pages: crate::oracle::record::Pages,
    digest: String,
    cells: Option<CellTable>,
    used: &[String],
) -> Result<DocumentRecord, String> {
    let named = fonts::named(&built.bytes, document.format)?;
    Ok(DocumentRecord {
        shape: String::new(),
        id: document.id.to_string(),
        format: document.format.name().to_string(),
        direct: matches!(document.source, corpus::Source::Direct(_)),
        chain: built.chain.clone(),
        source: Source {
            digest: built.digest.clone(),
            metadata_excluded: canonical::DOCUMENT_METADATA_EXCLUDED
                .iter()
                .map(|item| (*item).to_string())
                .collect(),
        },
        produced: Produced {
            filter: document.format.filter().to_string(),
            metadata_excluded: canonical::PDF_METADATA_EXCLUDED
                .iter()
                .map(|item| (*item).to_string())
                .collect(),
            digest,
        },
        pages,
        cells,
        faces: fonts::classify(&named, used, set)?,
        engine_faces: Vec::new(),
        engine_computed: document
            .engine_computed
            .iter()
            .map(|item| (*item).to_string())
            .collect(),
        not_shown: document
            .not_shown
            .iter()
            .map(|item| (*item).to_string())
            .collect(),
    })
}

/// One document's record, from what the engine wrote and what the reference laid out.
fn document_record(
    document: &Document,
    built: &Built,
    pdf: &[u8],
    cells: Option<CellTable>,
    set: &FontSet,
) -> Result<DocumentRecord, String> {
    let mut described = pages::describe(pdf)?;
    corpus::apply_chart_pages(document.id, &mut described.pages);
    let declared: Vec<u32> = document.blank.iter().map(|blank| blank.page).collect();
    if described.blank != declared {
        return Err(format!(
            "{}: the pages that carry no ink are {} and the corpus declares {}",
            document.id,
            numbers(&described.blank),
            numbers(&declared)
        ));
    }
    let used = used_faces(&described.pages);
    let digest = canonical::pdf_digest(pdf).map_err(|error| format!("{}: {error}", document.id))?;
    document_entry(
        document,
        built,
        set,
        crate::oracle::record::Pages {
            blank: document
                .blank
                .iter()
                .map(|blank| BlankPageRecord {
                    page: blank.page,
                    reason: blank.reason.to_string(),
                })
                .collect(),
            pages: described.pages,
        },
        digest,
        cells,
        &used,
    )
}

/// One document's record when the reference cannot lay it out: the engine's own output and chain
/// are recorded, the pages are empty, and the reason is kept with the document's statements.
fn refused_record(
    document: &Document,
    built: &Built,
    set: &FontSet,
) -> Result<DocumentRecord, String> {
    document_entry(
        document,
        built,
        set,
        crate::oracle::record::Pages {
            blank: Vec::new(),
            pages: Vec::new(),
        },
        String::new(),
        None,
        &[],
    )
}

/// One line saying what a document's record holds.
fn describe(document: &DocumentRecord) -> String {
    let count = document.pages.pages.len();
    let pages = if count == 1 { "page" } else { "pages" };
    let faces = if document.faces.used.is_empty() {
        "none".to_string()
    } else {
        document.faces.used.join(", ")
    };
    let cells = document.cells.as_ref().map_or_else(String::new, |cells| {
        let count: usize = cells.sheets.iter().map(|sheet| sheet.cells.len()).sum();
        format!(", {count} cells")
    });
    format!(
        "{count} {pages}, {} empty{cells}, faces: {faces}",
        document.pages.blank.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle::record::{FaceReport, LineRecord, PageRecord, Pages};
    use std::collections::BTreeMap;

    /// A document record with one page of the stated text, which no kept file stands behind.
    fn document(id: &str, text: &str) -> DocumentRecord {
        DocumentRecord {
            shape: String::new(),
            id: id.to_string(),
            format: "docx".to_string(),
            direct: false,
            chain: Vec::new(),
            source: Source {
                digest: "sha256-source".to_string(),
                metadata_excluded: Vec::new(),
            },
            produced: Produced {
                filter: "writer_pdf_Export".to_string(),
                metadata_excluded: Vec::new(),
                digest: "sha256-produced".to_string(),
            },
            pages: Pages {
                blank: Vec::new(),
                pages: vec![PageRecord {
                    page: 1,
                    width_pt: 595.0,
                    height_pt: 842.0,
                    kind: None,
                    chart_frame: None,
                    faces: Vec::new(),
                    lines: vec![LineRecord {
                        text: text.to_string(),
                        runs: vec![crate::oracle::record::RunRecord {
                            text: text.to_string(),
                            face: "Carlito".to_string(),
                        }],
                        x_pt: 72.0,
                        y_pt: 100.0,
                        size_pt: 10.0,
                        colour: [0, 0, 0],
                        width_pt: 0.0,
                        order: 0,
                    }],
                    pictures: Vec::new(),
                    fills: Vec::new(),
                    paths: Vec::new(),
                }],
            },
            cells: None,
            faces: FaceReport {
                named: Vec::new(),
                default: None,
                used: Vec::new(),
                metric_compatible: Vec::new(),
                not_metric_compatible: Vec::new(),
                without_metric_substitute: Vec::new(),
            },
            engine_faces: Vec::new(),
            engine_computed: Vec::new(),
            not_shown: Vec::new(),
        }
    }

    /// A survey holding `documents`, with the identity a complete one states: a survey in which a
    /// document did not lay out has none, as the real survey has none.
    fn survey(documents: Vec<(&str, Outcome)>) -> Survey {
        let complete = documents
            .iter()
            .all(|(_, outcome)| matches!(outcome, Outcome::Laid(..)));
        Survey {
            identity: complete.then(|| Identity {
                schema: crate::oracle::record::SCHEMA,
                recorded_by: "page-oracle 0.1.0".to_string(),
                page_text_extractor: crate::oracle::page_text_extractor(),
                comparison: crate::oracle::comparison(),
                line_band_pt: document_engine::vocabulary::vocabulary()
                    .render
                    .line_band_pt,
                line_gap_pt: document_engine::vocabulary::vocabulary().render.line_gap_pt,
                min_picture_pt: document_engine::vocabulary::vocabulary()
                    .render
                    .min_picture_pt,
                reference: ReferenceIdentity {
                    program: "LibreOffice".to_string(),
                    version: "26.8.2.2".to_string(),
                    build: "build".to_string(),
                    installation: "/Applications/LibreOffice.app".to_string(),
                    launcher: "/Applications/LibreOffice.app/Contents/MacOS/soffice".to_string(),
                },
                invocation: Invocation {
                    arguments: Vec::new(),
                    filters: BTreeMap::new(),
                    recalculation: reference::RECALCULATION.to_string(),
                },
                locale: LOCALE.to_string(),
                paper: Paper {
                    width_pt: 612.0,
                    height_pt: 792.0,
                    observed_from: corpus::WORKBOOK.id.to_string(),
                },
                re_record_tolerance_pt: RE_RECORD_TOLERANCE_PT,
                fonts: FontIdentity {
                    config_digest: "sha256-config".to_string(),
                    directories: Vec::new(),
                    visibility: Visibility {
                        probe_face: fonts::PROBE_FACE.to_string(),
                        used_families: vec![fonts::PROBE_FACE.to_string()],
                    },
                    faces: Vec::new(),
                },
                engine_fonts: EngineFontIdentity {
                    digest: "sha256-set".to_string(),
                    faces: Vec::new(),
                },
            }),
            visibility: Visibility {
                probe_face: fonts::PROBE_FACE.to_string(),
                used_families: vec![fonts::PROBE_FACE.to_string()],
            },
            documents: documents
                .into_iter()
                .map(|(id, outcome)| (id.to_string(), outcome))
                .collect(),
        }
    }

    /// A laid-out outcome for `id` holding `text`.
    fn laid(id: &str, text: &str) -> Outcome {
        Outcome::Laid(Box::new(document(id, text)), Vec::new())
    }

    #[test]
    fn a_second_survey_that_reproduces_the_first_has_no_differences() {
        let first = survey(vec![("docx/report", laid("docx/report", "text"))]);
        let second = survey(vec![("docx/report", laid("docx/report", "text"))]);
        let (differences, failed) = reproduced(&first, &second, RE_RECORD_TOLERANCE_PT);
        assert!(differences.is_empty(), "{differences:?}");
        assert!(failed.is_empty(), "{failed:?}");
    }

    #[test]
    fn a_second_survey_whose_page_moved_is_a_refusal() {
        let first = survey(vec![("docx/report", laid("docx/report", "text"))]);
        let second = survey(vec![("docx/report", laid("docx/report", "other text"))]);
        let (differences, failed) = reproduced(&first, &second, RE_RECORD_TOLERANCE_PT);
        assert_eq!(
            differences,
            ["docx/report: page 1's text or its position has changed"]
        );
        assert!(failed.is_empty(), "{failed:?}");
    }

    #[test]
    fn a_document_the_second_survey_failed_is_a_verdict_not_a_refusal() {
        let first = survey(vec![
            ("docx/report", laid("docx/report", "text")),
            ("docx/picture", laid("docx/picture", "text")),
        ]);
        let second = survey(vec![
            ("docx/report", laid("docx/report", "text")),
            (
                "docx/picture",
                Outcome::Failed("the reference produced no document".to_string()),
            ),
        ]);
        let (differences, failed) = reproduced(&first, &second, RE_RECORD_TOLERANCE_PT);
        assert!(differences.is_empty(), "{differences:?}");
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].0, "docx/picture");
        assert!(failed[0].1.contains("the second run failed"), "{failed:?}");
    }

    #[test]
    fn a_document_the_second_survey_has_no_verdict_for_is_a_verdict() {
        let first = survey(vec![("docx/report", laid("docx/report", "text"))]);
        let second = survey(vec![("docx/other", laid("docx/other", "text"))]);
        let (differences, failed) = reproduced(&first, &second, RE_RECORD_TOLERANCE_PT);
        assert!(differences.is_empty(), "{differences:?}");
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].0, "docx/report");
        assert!(failed[0].1.contains("no verdict"), "{failed:?}");
    }

    #[test]
    fn a_record_that_reads_back_as_what_was_written_is_accepted() {
        let identity = survey(Vec::new()).identity.unwrap();
        let documents = [document("docx/report", "text")];
        let written = Record {
            identity: identity.clone(),
            documents: documents
                .iter()
                .map(|document| (document.id.clone(), document.with_shape()))
                .collect(),
            refused: BTreeMap::new(),
        };
        assert_eq!(
            reads_back(
                Path::new("/record"),
                &written,
                &identity,
                &documents.iter().collect::<Vec<_>>(),
                &[]
            ),
            Ok(())
        );
    }

    #[test]
    fn a_record_that_reads_back_with_another_identity_is_refused() {
        let identity = survey(Vec::new()).identity.unwrap();
        let documents = [document("docx/report", "text")];
        let mut other = identity.clone();
        other.locale = "en-GB".to_string();
        let written = Record {
            identity: other,
            documents: BTreeMap::new(),
            refused: BTreeMap::new(),
        };
        let message = reads_back(
            Path::new("/record"),
            &written,
            &identity,
            &documents.iter().collect::<Vec<_>>(),
            &[],
        )
        .expect_err("another identity must be refused");
        assert!(message.contains("another identity"), "{message}");
    }

    #[test]
    fn a_record_that_reads_back_as_another_entry_or_without_one_is_refused() {
        let identity = survey(Vec::new()).identity.unwrap();
        let documents = [document("docx/report", "text")];
        let written_documents: Vec<&DocumentRecord> = documents.iter().collect();
        let mut changed = document("docx/report", "other text");
        changed.pages.pages[0].lines = vec![LineRecord {
            text: "other text".to_string(),
            runs: vec![crate::oracle::record::RunRecord {
                text: "other text".to_string(),
                face: "Carlito".to_string(),
            }],
            x_pt: 72.0,
            y_pt: 100.0,
            size_pt: 10.0,
            colour: [0, 0, 0],
            width_pt: 0.0,
            order: 0,
        }];
        let written = Record {
            identity: identity.clone(),
            documents: [(changed.id.clone(), changed.with_shape())]
                .into_iter()
                .collect(),
            refused: BTreeMap::new(),
        };
        let message = reads_back(
            Path::new("/record"),
            &written,
            &identity,
            &written_documents,
            &[],
        )
        .expect_err("an entry that is not the one written must be refused");
        assert!(message.contains("docx/report"), "{message}");

        let written = Record {
            identity: identity.clone(),
            documents: BTreeMap::new(),
            refused: BTreeMap::new(),
        };
        let message = reads_back(
            Path::new("/record"),
            &written,
            &identity,
            &written_documents,
            &[],
        )
        .expect_err("a record missing an entry must be refused");
        assert!(message.contains("0 entries"), "{message}");
    }

    #[test]
    fn a_leftover_recovery_copy_refuses_before_the_reference_is_needed() {
        let temp = TempArea::new("run-recovery").unwrap();
        let root = temp.path().join("record");
        let backup = recovery_path(&root);
        assert!(
            !backup.starts_with(&root),
            "the recovery copy is beside the root"
        );
        assert!(
            !recovery_path(Path::new(".")).starts_with(Path::new(".")),
            "a root with no file name still gets a copy beside it"
        );
        std::fs::create_dir_all(&backup).unwrap();
        let mut out = Vec::new();
        let error = match record(&root, &mut out) {
            Err(error) => error,
            Ok(_) => panic!("a leftover recovery copy must refuse"),
        };
        assert!(error.contains(&backup.display().to_string()), "{error}");
        assert!(error.contains("already exists"), "{error}");
    }

    #[test]
    fn reference_and_face_differences_name_what_moved() {
        let recorded = ReferenceIdentity {
            program: "LibreOffice".to_string(),
            version: "26.8.2.2".to_string(),
            build: "b".to_string(),
            installation: "/opt/lo".to_string(),
            launcher: "/opt/lo/soffice".to_string(),
        };
        let current = Reference {
            program: "LibreOffice".to_string(),
            version: "26.8.2.2".to_string(),
            build: "b".to_string(),
            installation: PathBuf::from("/opt/lo2"),
            launcher: PathBuf::from("/opt/lo/soffice"),
        };
        assert_eq!(
            reference_differences(&recorded, &current),
            ["the reference's installation is /opt/lo2 and the record states /opt/lo"]
        );
        let face = |digest: &str| crate::oracle::record::FaceIdentity {
            face: "Arial".to_string(),
            family: "Arial".to_string(),
            file: "/fonts/a.ttf".to_string(),
            digest: digest.to_string(),
        };
        let differences = crate::oracle::equivalence::face_differences(
            &[face("one")],
            &[face("two")],
            |face| format!("the face {face} is not one the record states"),
            |face| format!("the record states the face {face}, which the font set no longer holds"),
        );
        assert_eq!(differences.len(), 1);
        assert!(differences[0].contains("Arial"), "{differences:?}");
        assert!(differences[0].contains("two"), "{differences:?}");
    }
}
