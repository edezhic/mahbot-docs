//! Helpers shared by the gate's tests.

use crate::engine::{Writer, WriterOutcome};
use crate::harness::{ReadingVerdict, Verdict, VerdictSink};
use crate::transcript::ReadingTranscript;
use document_engine::reading::{ImageArtifact, Kind, Reading};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};

/// One reading with every compared field populated: text, two pictures, two notes, two report lines,
/// both flags and a detection. The comparison's teeth and the declared reading divergences are
/// tested on it, so neither can stop looking at a field the other still compares.
///
/// The families a page picture was drawn in are left empty, as they are for every reading whose
/// pictures are the document's own: a reading that names one is compared under the face set it was
/// drawn with rather than on its content, which is a rule of its own and not a field this sample
/// decides.
pub fn reading_sample() -> ReadingTranscript {
    ReadingTranscript {
        document: "sample.pdf".to_string(),
        reading: Reading::Text {
            text: "Page 1:\nfirst page\nPage 2:\nsecond page".to_string(),
            images: vec![
                ImageArtifact {
                    name: "page_1_img_1.jpg".to_string(),
                    sha256: "a".repeat(64),
                    len: 1_024,
                },
                ImageArtifact {
                    name: "page_2.jpg".to_string(),
                    sha256: "b".repeat(64),
                    len: 2_048,
                },
            ],
            notes: vec![
                "page 2 has no text layer".to_string(),
                "a second note".to_string(),
            ],
            unshown: vec!["annotations: 1".to_string(), "attachments: 1".to_string()],
            all_page_text_lost: false,
            page_text: true,
            faces: Vec::new(),
        },
        detection: Some(Kind::Pdf),
    }
}

/// Every string in a JSON value, at any depth.
pub fn strings(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(text) => out.push(text.clone()),
        Value::Array(items) => items.iter().for_each(|item| strings(item, out)),
        Value::Object(fields) => fields.values().for_each(|item| strings(item, out)),
        _ => {}
    }
}

/// How many whole supervised runs the harness's own tests may have in flight at once. The cap lives
/// in the tests rather than in a cargo config, so it holds under any `cargo test` invocation and
/// leaves an operator's `RUST_TEST_THREADS` alone. One, because the case children are already
/// several: a single heavy run at a time means the machine carries one run's number of children, and
/// a gate invoked as a command is a process of its own with the same number.
const CONCURRENCY: usize = 1;

static AVAILABLE: Mutex<usize> = Mutex::new(CONCURRENCY);
static FREED: Condvar = Condvar::new();

thread_local! {
    /// Whether this thread holds a permit. A second one on the same thread would wait for the first
    /// forever, and a thread that holds one cannot wait for a run whose initialiser takes one
    /// either, so [`permit`] refuses rather than hangs.
    static HELD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether this thread holds one of the suite's permits.
pub fn held() -> bool {
    HELD.with(std::cell::Cell::get)
}

/// Hold one of the suite's concurrency permits for as long as the guard lives. A test that panics
/// releases it, because the guard's `Drop` runs.
///
/// # Panics
///
/// If this thread already holds one: the wait would never end.
pub fn permit() -> Permit {
    assert!(
        !held(),
        "a thread cannot hold two of the suite's permits: the second would wait for the first forever"
    );
    let mut available = AVAILABLE.lock().unwrap_or_else(|e| e.into_inner());
    while *available == 0 {
        available = FREED.wait(available).unwrap_or_else(|e| e.into_inner());
    }
    *available -= 1;
    HELD.with(|held| held.set(true));
    Permit::new()
}

/// One of the suite's concurrency permits, held for as long as the guard lives.
///
/// A permit belongs to the thread that took it, so it cannot be moved to another one: a drop
/// elsewhere would release a permit that thread never took.
pub struct Permit {
    _thread: std::marker::PhantomData<*const ()>,
}

impl Permit {
    fn new() -> Self {
        Self {
            _thread: std::marker::PhantomData,
        }
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        HELD.with(|held| held.set(false));
        let mut available = AVAILABLE.lock().unwrap_or_else(|e| e.into_inner());
        *available += 1;
        FREED.notify_one();
    }
}

/// A sink that keeps nothing: a test reads the collected report, not the printed lines.
pub struct NullSink;

impl VerdictSink for NullSink {
    fn writer(&mut self, _verdict: &Verdict) {}
    fn reading(&mut self, _verdict: &ReadingVerdict) {}
}

/// Run one request through one writer, and answer what it said with the path it was asked to write.
fn run(writer: &dyn Writer, root: &Path, name: &str, request: &Value) -> (WriterOutcome, PathBuf) {
    let output = root.join(format!("{name}.pdf"));
    let scratch = root.join(format!("scratch-{name}"));
    std::fs::create_dir_all(&scratch).expect("a scratch directory");
    let mut request = request.clone();
    request["output"] = json!(output.to_string_lossy());
    let outcome = writer
        .run(&request, &scratch)
        .unwrap_or_else(|error| panic!("{name}: the writer did not run the request: {error}"));
    (outcome, output)
}

/// Run one request through one writer that must carry it out: what it said, and the file it wrote.
pub fn carried_out(
    writer: &dyn Writer,
    root: &Path,
    name: &str,
    request: &Value,
) -> (WriterOutcome, Vec<u8>) {
    let (outcome, output) = run(writer, root, name, request);
    require_carried_out(name, &outcome);
    let bytes = read(name, &output);
    (outcome, bytes)
}

/// Require that a run carried the request out.
fn require_carried_out(who: &str, outcome: &WriterOutcome) {
    assert!(
        outcome.failure.is_none(),
        "{who}: the writer refused the request: {:?}",
        outcome.failure
    );
}

/// Read a produced file, naming the side whose file it is when it cannot be read.
fn read(who: &str, output: &Path) -> Vec<u8> {
    std::fs::read(output)
        .unwrap_or_else(|error| panic!("{who}: cannot read {}: {error}", output.display()))
}
