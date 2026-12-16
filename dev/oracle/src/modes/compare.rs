//! The comparison's entry point.
//!
//! It compares the engine's own Office pages against the committed record and, when the rasteriser
//! is there, the engine's own PDF pages against PDFium. The Office half needs no outside software,
//! so it runs on a machine whose faces match the record's, and reports the Office cases as not
//! compared when they do not; a machine without PDFium prints the PDF half as not compared, with
//! the reason, and still compares the Office pages.
//!
//! It is a gate for what a page shows: a structural divergence no decision or statement covers, a
//! pixel regression, a stale decision or statement, or a failed control exits `1`. The exit code is
//! the verdict — `0` when the gate held (including a run whose families were all explicitly not
//! compared, which is neither a pass nor a failure), `1` when it failed (including a run with no
//! compared page and no stated reason for that, a control that did not fire, the outside tool
//! produced nothing, the outside tool could not be driven, it answered in a shape this comparison
//! does not know, or a document the record covers could not be rendered), `2` when the invocation
//! cannot mean anything (a
//! different rasteriser digest, a rasteriser, calibration, decisions, statements or cell-decisions
//! record that does not hold, a record with no pixel fraction for a compared page, or an evidence
//! directory that is not this tool's own).
//!
//! `--measure` prints the numbers a deliberate re-calibration is written from; it is not part of a
//! run, and it is PDF-only, so it does need the rasteriser.

use std::io::Write as _;

use crate::oracle::compare::{self, Error, Options};

/// Run the comparison with `args`.
pub fn run(args: &[String]) -> i32 {
    if args
        .iter()
        .any(|argument| argument == "--help" || argument == "-h")
    {
        crate::modes::out(USAGE);
        return 0;
    }
    let options = match Options::parse(args.iter().cloned()) {
        Ok(options) => options,
        Err(message) => return refuse(&message),
    };
    // `--measure` is the mode that writes a new calibration, so it cannot run without the
    // rasteriser. A plain comparison runs its Office half either way.
    if options.measure
        && let Some(message) = compare::absence(&options)
    {
        return absent(&message);
    }
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    match compare::run(&options, &mut out) {
        Err(Error::Refused(message)) => {
            let _ = writeln!(out, "REFUSED {message}");
            2
        }
        Err(Error::Failed(message)) => {
            let _ = writeln!(out, "FAILED {message}");
            1
        }
        Ok(compare::Ran::Measured) => 0,
        Ok(compare::Ran::Compared(summary)) => i32::from(summary.failed),
    }
}

/// Report an invocation that cannot mean anything.
fn refuse(message: &str) -> i32 {
    crate::modes::err(&format!("REFUSED {message}\n\n{USAGE}"));
    2
}

/// Report a machine with no outside rasteriser, and pass: the mode that needs it is `--measure`,
/// and an ordinary test run must not require PDFium.
fn absent(message: &str) -> i32 {
    crate::modes::out(&format!(
        "NOT COMPARED: {message}; a measurement needs PDFium, and an ordinary test run passes \
         without it"
    ));
    0
}

/// What this mode does.
const USAGE: &str = "\
compare, measure: compare the engine's Office pages against the committed record and its PDF pages
against PDFium, and say what was not compared

    compare                 compare every family and write the report and evidence
    measure                 print the numbers a deliberate re-calibration is written from
    --root <dir>            use <dir> instead of the committed compare directory
    --evidence <dir>        write the report and evidence there instead of <root>/evidence
    --library <file>        load this PDFium library (still digest-checked)
    --helper <file>         run this rasteriser helper
    --document <id>         narrow the Office half to this corpus document (repeatable); every other
                            document's decisions are then neither used nor stale
    --generate-decisions    write decisions.json and statements.json from this run's divergences
                            for a person to review; an ordinary run never rewrites them

The Office half needs no outside program; the PDF half needs PDFium and is reported as not compared
without it. Both are hidden modes of the crate's `oracle` test target, and a mode's own arguments
follow its `--`:
    cargo test --test oracle -- --ignored --exact compare -- --measure";
