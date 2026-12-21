//! The engine's build identity: every byte that decides what the crate reads or writes, or what
//! counts as the same document, digested under one rule.
//!
//! It is computed when a development-only target runs, from the working tree, so it names the bytes
//! that ran rather than whatever a build script saw. Nothing in the library reads it and no ordinary
//! build step computes it: `cargo build` never digests a source, reads a lockfile or spawns a
//! compiler, so a consumer of this crate pays nothing for it.
//!
//! The identity is **provenance, not a verdict**: it is printed beside a run and recorded in the
//! baseline, and a difference is a note a person reads.

use crate::codecs;
use crate::notices::notices;
use sha2::{Digest as _, Sha256};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// What a build of the engine is: one digest over its sources, its vocabulary, its font, the parts
/// its writer produces, the canonical comparison model and the comparison harness, and the codecs
/// it resolves, plus the named digest of each.
pub struct Identity {
    /// The digest of every byte below, in the rule's order.
    pub build: String,
    /// `name=digest;` for every component, so a changed build can be read rather than guessed at.
    pub components: String,
}

/// The engine crate's own root, wherever the crate is vendored.
fn crate_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// The development files that are instrument drivers or corpus data rather than comparison
/// harness, relative to `dev/`. Every other Rust file directly under `dev/` or `dev/corpus/` is
/// part of the comparison harness, so a newly added harness module moves the identity by default.
pub(crate) const NOT_HARNESS: &[&str] = &[
    "cli.rs",
    "codecs.rs",
    "contained.rs",
    "crate_identity.rs",
    "docx_capture.rs",
    "gate.rs",
    "helper.rs",
    "measure.rs",
    "modes.rs",
    "notices.rs",
    "oracle_target.rs",
    "pptx_capture.rs",
    "record.rs",
    "supervisor.rs",
    "corpus/cases.rs",
    "corpus/ledger.rs",
    "corpus/mod.rs",
];

/// Every comparison-harness source under `dev/` and `dev/corpus/`, as its name relative to `dev/`
/// and its path, sorted by name.
pub(crate) fn harness_sources(root: &Path) -> Vec<(String, PathBuf)> {
    let dev = root.join("dev");
    let mut candidates = Vec::new();
    for directory in [dev.clone(), dev.join("corpus")] {
        let entries = std::fs::read_dir(&directory)
            .unwrap_or_else(|error| panic!("cannot read {}: {error}", directory.display()));
        for entry in entries {
            let path = entry
                .unwrap_or_else(|error| panic!("cannot read {}: {error}", directory.display()))
                .path();
            if path.is_file() && path.extension().is_some_and(|extension| extension == "rs") {
                candidates.push(path);
            }
        }
    }
    candidates.sort();
    candidates
        .into_iter()
        .filter(|path| !NOT_HARNESS.contains(&relative(&dev, path).as_str()))
        .map(|path| (relative(&dev, &path), path))
        .collect()
}

/// Every Rust source under `dev/canonical`, as its name relative to that directory and its path,
/// sorted by name.
pub(crate) fn canonical_sources(root: &Path) -> Vec<(String, PathBuf)> {
    let canonical_root = root.join("dev/canonical");
    let mut canonical = Vec::new();
    collect(&canonical_root, Some("rs"), &mut canonical);
    canonical.sort();
    canonical
        .into_iter()
        .map(|path| (relative(&canonical_root, &path), path))
        .collect()
}

/// The engine's own build identity: every Rust source under `src`, its vocabulary and the font it
/// rasterises with, the parts its writer produces, the canonical comparison model and the
/// comparison harness, and the codecs it resolves.
///
/// Computed once per process: a case's child asks for it too, and re-digesting every source there
/// would cost more than the case.
pub fn crate_identity() -> &'static Identity {
    static IDENTITY: OnceLock<Identity> = OnceLock::new();
    IDENTITY.get_or_init(|| {
        let root = crate_root();
        let codecs = codecs::codec_versions();
        let mut sources = Vec::new();
        collect(&root.join("src"), Some("rs"), &mut sources);
        sources.push(root.join("vocabulary.json"));
        sources.push(root.join("assets/NotoSans-Regular.ttf"));
        sources.sort();
        let mut combined = Sha256::new();
        let mut components = String::new();
        for path in &sources {
            let bytes = read(path);
            combined.update(&bytes);
            components.push_str(&format!(
                "document-engine/{}={:x};",
                relative(root, path),
                Sha256::digest(&bytes)
            ));
        }
        // The parts a created deck and a created Word document are captured from, the layout data
        // the Word port reads, the faces the page view draws with, and the line-break prohibitions
        // the breaker reads: a captured byte is a byte the crate's writer produces, and a data file
        // is a byte it reads, so a change in either is a change to what it writes. The crate's
        // reader and writer share one build digest — one crate, one digest.
        for (directory, prefix) in [
            ("assets/pptx-create", "pptx-create"),
            ("assets/docx-create", "docx-create"),
            ("assets/docx-layout", "docx-layout"),
            ("assets/fonts", "fonts"),
            ("assets/linebreak", "linebreak"),
            ("assets/shape-definitions", "shape-definitions"),
            ("assets/symbols", "symbols"),
        ] {
            let captured_root = root.join(directory);
            let mut captured = Vec::new();
            collect(&captured_root, None, &mut captured);
            captured.sort();
            for path in &captured {
                let name = relative(&captured_root, path);
                // A licence notice is not a part a deck holds, so it is not a byte the writer
                // produces; the layout's notices and its probes are documentation the layout never
                // reads.
                if notices(prefix).contains(&name.as_str()) || name.starts_with("probes/") {
                    continue;
                }
                let bytes = read(path);
                combined.update(&bytes);
                components.push_str(&format!("{prefix}:{name}={:x};", Sha256::digest(&bytes)));
            }
        }
        // The canonical comparison model and the comparison harness decide what counts as the same
        // document, so a change to either is a change to what the gate judges.
        for (name, path) in canonical_sources(root) {
            let bytes = read(&path);
            combined.update(&bytes);
            components.push_str(&format!("canonical:{name}={:x};", Sha256::digest(&bytes)));
        }
        for (name, path) in harness_sources(root) {
            let bytes = read(&path);
            combined.update(&bytes);
            components.push_str(&format!("harness:{name}={:x};", Sha256::digest(&bytes)));
        }
        components.push_str(&format!("codecs={:x};", Sha256::digest(codecs.as_bytes())));
        combined.update(codecs.as_bytes());
        Identity {
            build: format!("{:x}", combined.finalize()),
            components,
        }
    })
}

/// A file's bytes, or a panic naming it: a source the identity cannot read is a defect, not a
/// smaller identity.
fn read(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// A path as the identity spells it: relative to `root`, with forward slashes.
fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Every file under `directory`, recursively, whose extension is `extension` — or every file when
/// it is `None`.
fn collect(directory: &Path, extension: Option<&str>, out: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(directory)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", directory.display()));
    for entry in entries {
        let path = entry
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", directory.display()))
            .path();
        if path.is_dir() {
            collect(&path, extension, out);
        } else if extension
            .is_none_or(|extension| path.extension().is_some_and(|own| own == extension))
        {
            out.push(path);
        }
    }
}
