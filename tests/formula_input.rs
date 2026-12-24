//! The formula input a caller states, through the reading's and the renderer's own doors: the
//! instant a volatile function reads, the reason it has none when the caller states none, the date
//! a page draws, and the seed a random function derives from the document rather than from the
//! clock.

use document_engine::operation::{Destination, Request, execute};
use document_engine::reading::{self, Reading};
use document_engine::render::{self, Rendered};
use document_engine::test_support::{Faces, build};
use document_engine::{FormulaInput, Moment};
use std::path::{Path, PathBuf};

/// The instant the volatile functions read: 2024-06-01T12:00:00Z, in UTC. Stated rather than read
/// from the clock, so the values a test asserts do not move with the day.
const MOMENT: Moment = Moment {
    unix_seconds: 1_717_243_200,
    zone_offset_minutes: 0,
};

/// The input that states the moment and no seed: the clock reads it and the random functions
/// derive one from the document.
fn stated_moment() -> FormulaInput {
    FormulaInput {
        moment: Some(MOMENT),
        seed: None,
    }
}

/// A temporary directory the test owns.
fn scratch() -> tempfile::TempDir {
    tempfile::TempDir::new().expect("a temporary directory")
}

/// Write `bytes` under `name` in `directory`, answering the path.
fn write(directory: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = directory.join(name);
    std::fs::write(&path, bytes).expect("a temporary document");
    path
}

/// The text and notes one reading of the workbook answered.
fn read_clock(path: &Path, out_dir: &Path, formula: &FormulaInput) -> (String, Vec<String>) {
    match reading::read_with(path, "clock.xlsx", out_dir, formula) {
        Reading::Text { text, notes, .. } => (text, notes),
        Reading::Unreadable { reason } => panic!("the workbook must be readable: {reason}"),
        Reading::Unsupported => panic!("a workbook is a document this engine reads"),
    }
}

/// The lines one render of the workbook drew, page by page.
fn render_lines(path: &Path, formula: &FormulaInput) -> Vec<String> {
    match render::render_with(path, "clock.xlsx", Faces::carried(), formula) {
        Rendered::Pages { pages, .. } => pages
            .into_iter()
            .flat_map(|page| page.lines.into_iter().map(|line| line.text))
            .collect(),
        Rendered::Refused(failure) => {
            panic!(
                "the workbook must be drawable: {}: {}",
                failure.class, failure.reason
            )
        }
    }
}

/// The pictures one render of the workbook drew, page by page.
fn render_pictures(path: &Path, formula: &FormulaInput) -> Vec<Vec<u8>> {
    match render::render_with(path, "clock.xlsx", Faces::carried(), formula) {
        Rendered::Pages { pages, .. } => pages
            .into_iter()
            .map(|page| {
                page.picture
                    .expect("a workbook's page is drawn within the byte budget")
                    .rgba
            })
            .collect(),
        Rendered::Refused(failure) => {
            panic!(
                "the workbook must be drawable: {}: {}",
                failure.class, failure.reason
            )
        }
    }
}

#[test]
fn a_stated_moment_is_the_date_the_reading_shows() {
    let directory = scratch();
    let path = write(
        directory.path(),
        "clock.xlsx",
        &build::xlsx_volatile_clock(),
    );
    let out = directory.path().join("read");
    let (text, _) = read_clock(&path, &out, &stated_moment());
    assert!(
        text.contains("A1: 45444 (06-01-24) (=TODAY()) (computed)"),
        "the clock reads the moment the caller stated: {text}"
    );
    assert!(
        text.contains("(=RAND()) (computed)"),
        "a random function is computed from the seed the document derives: {text}"
    );
}

#[test]
fn no_moment_leaves_the_clock_uncomputed_and_says_why() {
    let directory = scratch();
    let path = write(
        directory.path(),
        "clock.xlsx",
        &build::xlsx_volatile_clock(),
    );
    let out = directory.path().join("read");
    let (text, _) = read_clock(&path, &out, &FormulaInput::default());
    assert!(
        text.contains("A1: =TODAY() (not computed: a volatile function with no instant stated)"),
        "a clock with no instant is uncomputed and the line says why: {text}"
    );
}

#[test]
fn a_stated_moment_is_the_date_the_page_draws() {
    let directory = scratch();
    let path = write(
        directory.path(),
        "clock.xlsx",
        &build::xlsx_volatile_clock(),
    );
    let drawn = render_lines(&path, &stated_moment());
    assert!(
        drawn.iter().any(|line| line.contains("06-01-24")),
        "the page draws the date the moment names: {drawn:?}"
    );
    let unstated = render_lines(&path, &FormulaInput::default());
    assert!(
        !unstated.iter().any(|line| line.contains("06-01-24")),
        "a clock with no instant draws no date: {unstated:?}"
    );
}

#[test]
fn one_document_answers_the_same_values_every_time() {
    let directory = scratch();
    let path = write(
        directory.path(),
        "clock.xlsx",
        &build::xlsx_volatile_clock(),
    );
    let first = directory.path().join("first");
    let second = directory.path().join("second");
    let one = read_clock(&path, &first, &stated_moment());
    let other = read_clock(&path, &second, &stated_moment());
    assert_eq!(
        one, other,
        "the seed is derived from the document, so the same bytes answer the same reading"
    );
    assert_eq!(
        render_pictures(&path, &stated_moment()),
        render_pictures(&path, &stated_moment()),
        "the seed is derived from the document, so the same bytes answer the same picture"
    );
}

/// A workbook the engine writes with a random formula stores the value its own reading of the
/// written file computes: the seed is derived from the shape of the workbook's formulas, which a
/// refresh that writes the caches leaves as it found them.
#[test]
fn a_written_random_value_is_the_one_the_written_file_computes() {
    let directory = scratch();
    let created = Request {
        operation: "create".to_string(),
        values: serde_json::json!({
            "format": "xlsx",
            "sheets": [{"name": "Sheet1", "rows": [["Random"]]}]
        })
        .as_object()
        .expect("an object")
        .clone(),
        destination: Destination {
            directory: directory.path().to_path_buf(),
            base_name: "book".to_string(),
        },
    };
    let path = execute(&created).outputs.first().expect("one file").clone();
    let edit = Request {
        operation: "xlsx_edit".to_string(),
        values: serde_json::json!({
            "input": path,
            "edits": [{"op": "set_cell", "sheet": "Sheet1", "cell": "A2", "value": {"formula": "=RAND()"}}]
        })
        .as_object()
        .expect("an object")
        .clone(),
        destination: Destination {
            directory: directory.path().to_path_buf(),
            base_name: "book-2".to_string(),
        },
    };
    let written = execute(&edit).outputs.first().expect("one file").clone();
    let out = directory.path().join("read");
    let (text, _) = read_clock(&written, &out, &FormulaInput::default());
    assert!(text.contains("(=RAND())"), "{text}");
    assert!(
        !text.contains("the file states"),
        "the value the writer stored is the one the written file computes: {text}"
    );
}
