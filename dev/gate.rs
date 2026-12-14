//! The gate: the instrument that judges the document engine against what was recorded last time.
//!
//! It runs a corpus generated in code through the engine's own writer and reader and compares each
//! transcript with a recorded baseline by a declared canonical model per format. A green run means
//! "agrees with the record": the gate detects change, and a behaviour change is accepted by
//! re-recording the baseline and reviewing the difference.
//!
//! This file is the test target's root, so it also carries the hidden modes: one supervised case
//! (`child`), the harness's own helper engine (`helper_child`), the gate as a command (`cli`) and
//! the deliberate recorder (`record_baseline`). A hidden mode is the same binary in another
//! argument shape, selected with `--ignored --exact <mode> -- <its own arguments>`: `--exact`
//! because a bare `--ignored` reaches every mode and each exits the process. A mode writes its
//! report and its diagnostics to the process's own stdout and stderr, past libtest's capture, so
//! `--nocapture` is not needed.
//! The recorder rewrites a committed record, so it also refuses unless `DOCUMENT_ENGINE_RECORD=1` is
//! set: `--ignored` reaches it without meaning it.
//!
//! The harness knows nothing about either engine beyond [`engine::Writer`] and [`engine::Reader`]:
//! the corpus, the canonical model and the verdict rules are written against those traits, so a
//! different implementation is a new pair of `impl`s rather than a change here.

// The canonical model parses through the `zip` 8 and `quick-xml` 0.39 interfaces; these bindings
// give the whole gate those versions under the names their sources spell.
extern crate pinned_quick_xml as quick_xml;
extern crate pinned_zip as zip;

pub mod baseline;
pub mod canonical;
pub mod codecs;
pub mod corpus;
pub mod crate_identity;
pub mod docx_capture;
pub mod engine;
pub mod engines;
pub mod harness;
pub mod notices;
pub mod pptx_capture;
pub mod supervisor;
pub mod transcript;

mod contained;

// The gate, its hidden child, the helper engine the supervision tests point a run at, and the
// recorder are hidden modes of this test binary; `tests` holds its tests.
mod cli;
mod helper;
mod modes;
mod record;
mod tests;

pub(crate) use modes::{RECORD_ENV, hidden_mode, mode_arguments, mode_prefix, permitted};

// ── the hidden modes ────────────────────────────────────────────────────────────────────────────

/// The gate as a command: run it with `cargo test --test gate -- --ignored --exact cli -- <args>`.
#[test]
#[ignore]
fn cli() {
    std::process::exit(crate::cli::run(&mode_arguments()));
}

/// One supervised case, as its own process: the supervisor re-invokes this same binary here.
#[test]
#[ignore]
fn child() {
    let args = mode_arguments();
    let code = match crate::supervisor::ChildInvocation::parse(&args) {
        Ok(Some(invocation)) => match crate::cli::run_child(invocation) {
            Ok(()) => 0,
            Err(error) => {
                crate::modes::err(&format!("gate: {error:#}"));
                2
            }
        },
        Ok(None) => {
            crate::modes::err("gate child: this mode only speaks the child protocol");
            2
        }
        Err(error) => {
            crate::modes::err(&format!("gate: {error:#}"));
            2
        }
    };
    std::process::exit(code);
}

/// The harness's own helper engine, selected per case by the environment the supervisor hands it.
#[test]
#[ignore]
fn helper_child() {
    std::process::exit(crate::helper::run(&mode_arguments()));
}

/// Accept a change: re-record the baseline from the engine in hand. It refuses unless
/// `DOCUMENT_ENGINE_RECORD=1` is set; `--ignored` alone reaches the mode without meaning it.
#[test]
#[ignore = "rewrites the committed baseline; set DOCUMENT_ENGINE_RECORD=1 to mean it"]
fn record_baseline() {
    std::process::exit(crate::record::run(&mode_arguments()));
}
