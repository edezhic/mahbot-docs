//! The scaffolding the crate's own tests share: a scratch directory and a fixture written into one.
//! A produced package's part is read back through [`crate::test_support::part`], the same helper the
//! crate's integration tests use.

use std::path::{Path, PathBuf};

/// A temporary directory for one test, removed when the test ends.
pub(crate) fn scratch() -> tempfile::TempDir {
    tempfile::TempDir::new().expect("a temporary directory")
}

/// `bytes` written into `directory` under `name`, answering its path.
pub(crate) fn fixture(directory: &Path, name: &str, bytes: Vec<u8>) -> PathBuf {
    let path = directory.join(name);
    std::fs::write(&path, bytes).expect("a fixture");
    path
}

/// One `pptx_edit` over `document`, placed in `directory`, answering the input path and the call's
/// answer. The one way the presentation tests run an edit, so the request shape is stated once.
pub(crate) fn pptx_edit(
    directory: &Path,
    document: crate::test_support::Document,
    edit: &serde_json::Value,
) -> (PathBuf, crate::operation::Outcome) {
    let input = fixture(directory, document.name, (document.build)());
    let outcome = crate::operation::execute(&crate::operation::Request {
        operation: "pptx_edit".to_string(),
        values: serde_json::json!({
            "input": input.to_string_lossy(),
            "edits": [edit],
        })
        .as_object()
        .cloned()
        .unwrap_or_default(),
        destination: crate::operation::Destination {
            directory: directory.to_path_buf(),
            base_name: "edited".to_string(),
        },
    });
    (input, outcome)
}
