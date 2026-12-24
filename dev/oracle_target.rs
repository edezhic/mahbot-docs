//! The development oracle, as a test target of the crate: what the outside programs show for the
//! documents the engine's writer produces, and the engine's own PDF pages compared against an
//! independent rasteriser.
//!
//! It is a gate for what a page shows: a structural divergence no decision or statement covers, a
//! pixel regression, a stale decision or statement, or a failed control fails it. Its own
//! invariants need no outside program.
//!
//! The modes are `#[ignore]`d tests, listed with their arguments in `dev/oracle/README.md`. A mode's
//! own arguments are everything after libtest's `--` separator; `--exact` is required, because a
//! bare `--ignored` reaches every mode in turn and each exits the process.

// The oracle's modules live beside `oracle/src/lib.rs`; `#[path]` makes them children of this
// module, so `crate::` inside them names this test binary rather than the oracle.
//
// The oracle reads the `zip` 8 and `quick-xml` 0.39 interfaces; these bindings give it those
// versions under the names its sources spell.
extern crate pinned_quick_xml as quick_xml;
extern crate pinned_zip as zip;
#[path = "oracle/src/lib.rs"]
mod oracle;

// The oracle's tests are modules of this target, which has one root.
#[path = "oracle/tests/compare.rs"]
mod compare;
#[path = "oracle/tests/moves.rs"]
mod moves;
#[path = "oracle/tests/record.rs"]
mod record;

// The identity rule and the codec list the gate shares, so the comparison names the same build the
// gate records.
mod codecs;
mod crate_identity;
mod modes;
mod notices;

pub(crate) use modes::{hidden_mode, mode_arguments};

// ── the hidden modes ────────────────────────────────────────────────────────────────────────────

/// Verify the committed record against the reference installed on this machine.
///
/// Where the machine has no reference, it says so and passes: the record's check is a report, and
/// an ordinary test run must not require LibreOffice.
#[test]
#[ignore]
fn verify() {
    std::process::exit(crate::oracle::modes::record::run(&mode_arguments()));
}

/// Deliberately re-record the committed record: two surveys that must agree. It refuses unless
/// `DOCUMENT_ENGINE_RECORD=1` is set; `--ignored` alone reaches the mode without meaning it.
#[test]
#[ignore = "rewrites the committed record; set DOCUMENT_ENGINE_RECORD=1 to mean it"]
fn record() {
    let mut arguments = vec!["--record".to_string()];
    arguments.extend(mode_arguments());
    std::process::exit(crate::oracle::modes::record::run(&arguments));
}

/// Report whether this machine's office suite is found and answers `--version`.
///
/// Absence is not a failure: it says what it looked for and passes. A launcher that is present but
/// does not answer or answers wrongly fails.
#[test]
#[ignore]
fn installation() {
    std::process::exit(crate::oracle::modes::installation::run(&mode_arguments()));
}

/// Compare the engine's own PDF pages against PDFium, and report what was not compared.
///
/// Where the machine has no rasteriser, it says so and passes, for the same reason.
#[test]
#[ignore]
fn compare() {
    std::process::exit(crate::oracle::modes::compare::run(&mode_arguments()));
}

/// Print the numbers a deliberate re-calibration of the comparison is written from.
#[test]
#[ignore]
fn measure() {
    let mut arguments = vec!["--measure".to_string()];
    arguments.extend(mode_arguments());
    std::process::exit(crate::oracle::modes::compare::run(&arguments));
}

/// The canonical form of a produced PDF, so a changed digest can be reviewed line by line.
#[test]
#[ignore]
fn canonical_pdf() {
    std::process::exit(crate::oracle::modes::canonical_pdf::run(&mode_arguments()));
}

/// The contained rasteriser child: one document, drawn by PDFium in a process of its own.
#[test]
#[ignore]
fn pdfium_child() {
    std::process::exit(crate::oracle::modes::pdfium_child::run(&mode_arguments()));
}
