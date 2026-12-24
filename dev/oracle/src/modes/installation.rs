//! The installation check's entry point.
//!
//! It reports whether this machine's office suite is found and answers `--version`. Absence is not
//! a failure: it says what it looked for and passes. A launcher that is present but does not answer
//! or answers wrongly fails.
//!
//! The check is a hidden mode rather than an ordinary test, so an ordinary test run never waits on
//! a launcher that is installed but unresponsive.

use crate::oracle::reference;

/// Run the installation check with `args`.
pub fn run(args: &[String]) -> i32 {
    if args
        .iter()
        .any(|argument| argument == "--help" || argument == "-h")
    {
        crate::modes::out(USAGE);
        return 0;
    }
    if let Some(other) = args.first() {
        crate::modes::err(&format!("REFUSED unknown argument {other}\n\n{USAGE}"));
        return 2;
    }
    let launcher = match reference::locate() {
        Ok(launcher) => launcher,
        Err(message) => {
            crate::modes::out(&format!("NOT FOUND: {message}"));
            return 0;
        }
    };
    match reference::find_at(launcher) {
        Ok(reference) => {
            crate::modes::out(&format!(
                "found {} {} build {} at {}",
                reference.program,
                reference.version,
                reference.build,
                reference.launcher.display()
            ));
            0
        }
        Err(message) => {
            crate::modes::err(&format!("FAILED {message}"));
            1
        }
    }
}

/// What this mode does.
const USAGE: &str = "\
installation: report whether this machine's office suite is found and answers --version

A machine without one passes, naming what it looked for; a launcher that is present but does not
answer or answers wrongly fails.

It is a hidden mode of the crate's `oracle` test target:
    cargo test --test oracle -- --ignored --exact installation";
