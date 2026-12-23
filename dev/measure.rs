//! The instrument that measures the font programs and writes the Word layout data.
//!
//! The data beside the crate is this project's own measurement of freely licensed font programs,
//! cut to what a created Word document can reach. [`measure`] is the instrument; the ordinary test
//! beside it recomputes the tables it can measure and compares them with what is committed, naming the
//! ones it left unchecked when the fetched program is not in the cache. The command that writes the
//! data is `DOCUMENT_ENGINE_RECORD=1 cargo test -p document-engine --test measure -- --ignored
//! --exact write`; `sources.json` states its provenance by role rather than that command.
//!
//! A hidden mode is the same binary in another argument shape, selected with `--ignored --exact
//! <mode>`: `--exact` because a bare `--ignored` reaches every mode and each exits the process. The
//! mode writes its report past libtest's capture, so `--nocapture` is not needed.

// The mode shapes the development-only targets share: the opt-in a mode that rewrites committed
// data requires, and the report written past libtest's capture.
#[allow(
    dead_code,
    reason = "this target reaches some of the shapes the gate and the oracle share"
)]
mod modes;

#[path = "measure/mod.rs"]
mod measure;

/// Measure the programs and write the layout data. It refuses unless `DOCUMENT_ENGINE_RECORD=1` is
/// set; `--ignored` alone reaches the mode without meaning it.
#[test]
#[ignore = "writes the layout data; set DOCUMENT_ENGINE_RECORD=1 to mean it"]
fn write() {
    std::process::exit(crate::measure::run());
}
