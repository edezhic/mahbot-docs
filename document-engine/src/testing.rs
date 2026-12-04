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
