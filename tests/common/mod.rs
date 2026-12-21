//! Helpers shared by the crate's integration tests: the crate root, a source walk, the references
//! the crate must not contain, where the paths a crate names land, and a ZIP package for a
//! hand-built document.
//!
//! This module is not a test target: Cargo compiles only the top-level `.rs` files under `tests/`,
//! so `tests/common/mod.rs` is reached through `mod common;` from a test that needs it.
//!
//! Each target compiles the module separately and uses the part it needs, so a helper another target
//! uses is dead code here; a target that leaves one unused states the expectation on its `mod common;`.

use regex::Regex;
use std::path::{Component, Path, PathBuf};

/// The crate's own root.
pub fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// Every `.rs` file under `directory`, recursively, in a stable order.
pub fn rust_files(directory: &Path) -> Vec<PathBuf> {
    fn walk(directory: &Path, files: &mut Vec<PathBuf>) {
        let entries = std::fs::read_dir(directory)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", directory.display()));
        for entry in entries {
            let path = entry.expect("a directory entry").path();
            if path.is_dir() {
                walk(&path, files);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                files.push(path);
            }
        }
    }
    let mut files = Vec::new();
    walk(directory, &mut files);
    files.sort();
    files
}

/// Strings that name the development-only tree, a caller's crate, or a runtime the engine must not
/// reach for.
///
/// A path out of the crate is not a spelling: it is wherever a manifest or an `include!` leads,
/// which [`reaching_outside`] answers by resolving it.
pub const FORBIDDEN_REFERENCES: &[&str] = &["dev/", "mahbot::", "std::process::Command"];

/// Which kind of file a reference scan reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scan {
    /// An engine source: a path-shaped string literal is a reference, while a sentence with a
    /// space in it (a panic message, a note) is prose.
    Source,
    /// A test: it necessarily spells a forbidden string to prove the scan catches it, so every
    /// string literal is data rather than a reference.
    Tests,
}

/// The references the crate must not contain in one file, as `line: what` findings.
///
/// Full-line comments are skipped and, for a source, the scan stops at the first `#[cfg(test)]`
/// module. A string literal with whitespace in it is prose rather than a path, so it is masked
/// before the check; a bare token such as `"dev/"` is a reference and is kept. In a test every
/// literal is masked, because the test's own list of forbidden strings is data.
pub fn forbidden_references(text: &str, scan: Scan) -> Vec<String> {
    let literal = Regex::new(r#""((?:[^"\\]|\\.)*)""#).expect("the string-literal pattern");
    let mut found = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") {
            continue;
        }
        if scan == Scan::Source && trimmed == "#[cfg(test)]" {
            break;
        }
        // A raw string is one literal however many quotes it holds, and in a test it is data like
        // any other string. The test files spell forbidden names inside `r#"…"#`; a line that
        // opens one is data, not a reference.
        if scan == Scan::Tests && (line.contains("r#\"") || line.contains("r\"")) {
            continue;
        }
        let masked = literal.replace_all(line, |captures: &regex::Captures<'_>| {
            let prose = captures[1].chars().any(char::is_whitespace);
            if scan == Scan::Tests || prose {
                "\"\"".to_string()
            } else {
                captures[0].to_string()
            }
        });
        for forbidden in FORBIDDEN_REFERENCES {
            if masked.contains(forbidden) {
                found.push(format!("{}: {forbidden}", index + 1));
            }
        }
    }
    found
}

/// One path a manifest or a source names: what names it, the directory it is resolved against, and
/// the path as written.
#[derive(Debug)]
pub struct Named {
    /// A manifest key such as `patch.crates-io.serde.path`, or `<file>: include_str!`.
    pub key: String,
    /// The directory `written` is relative to: the manifest's or the including file's.
    pub base: PathBuf,
    pub written: String,
}

/// Where `written` lands when resolved against `base`: `.` is dropped, `..` removes the component
/// before it, and a path that exists is resolved through the filesystem as well, so a link or
/// another spelling of the same directory lands where it really is.
///
/// A `..` left unresolved would make [`Path::starts_with`] answer "inside" for a path that leaves,
/// because it compares components rather than resolving them.
pub fn landing(base: &Path, written: &str) -> PathBuf {
    let mut landed = PathBuf::new();
    for component in base.join(written).components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                landed.pop();
            }
            other => landed.push(other),
        }
    }
    landed.canonicalize().unwrap_or(landed)
}

/// The paths an `include!`, `include_str!` or `include_bytes!` in `text` names — a plain or a raw
/// string — in source order, resolved against the including file's directory.
pub fn include_paths(file: &Path, text: &str) -> Vec<Named> {
    let include = Regex::new(r#"(include(?:_str|_bytes)?)!\s*\(\s*r?#*"([^"]*)""#)
        .expect("the include pattern");
    let base = file.parent().expect("a file has a parent");
    include
        .captures_iter(text)
        .map(|captures| Named {
            key: format!("{}: {}!", file.display(), &captures[1]),
            base: base.to_path_buf(),
            written: captures[2].to_string(),
        })
        .collect()
}

/// The references the crate must not contain in every `.rs` file under `directory`, as
/// `file: line: name` findings, and the paths those files `include!`.
pub fn scan_sources(directory: &Path, scan: Scan) -> (Vec<String>, Vec<Named>) {
    let mut found = Vec::new();
    let mut named = Vec::new();
    for path in rust_files(directory) {
        let text = std::fs::read_to_string(&path).expect("a source file");
        for finding in forbidden_references(&text, scan) {
            found.push(format!("{}: {finding}", path.display()));
        }
        named.extend(include_paths(&path, &text));
    }
    (found, named)
}

/// The paths among `named` that land outside `root`, one line each: the key that names the path,
/// the path as written, and where it landed. `root` is resolved the same way, so a caller may pass
/// it as it was given.
pub fn reaching_outside(root: &Path, named: &[Named]) -> Vec<String> {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    named
        .iter()
        .filter_map(|path| {
            let landed = landing(&path.base, &path.written);
            (!landed.starts_with(&root)).then(|| {
                format!(
                    "{}: {:?} lands at {}",
                    path.key,
                    path.written,
                    landed.display()
                )
            })
        })
        .collect()
}

/// A ZIP package from the named parts, for a hand-built document.
pub fn zip_parts(parts: &[(&str, &[u8])]) -> Vec<u8> {
    use std::io::Write as _;
    let mut buffer = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buffer);
        for (name, bytes) in parts {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .expect("a part");
            zip.write_all(bytes).expect("part bytes");
        }
        zip.finish().expect("a package");
    }
    buffer.into_inner()
}

/// A one-slide deck whose slide part is `slide`, for a hand-built document.
pub fn pptx_package(slide: &str) -> Vec<u8> {
    pptx_package_with(slide, "")
}

/// A one-slide deck whose presentation part carries `extra` before its end.
fn pptx_package_with(slide: &str, extra: &str) -> Vec<u8> {
    let presentation = format!(
        concat!(
            r#"<p:presentation xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
            r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
            r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
            r#"<p:sldIdLst><p:sldId id="256" r:id="rId2"/></p:sldIdLst>"#,
            r#"<p:sldSz cx="12192000" cy="6858000"/>{extra}</p:presentation>"#,
        ),
        extra = extra,
    );
    let relationships = concat!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" "#,
        r#"Target="slides/slide1.xml"/></Relationships>"#,
    );
    zip_parts(&[
        ("ppt/presentation.xml", presentation.as_bytes()),
        ("ppt/_rels/presentation.xml.rels", relationships.as_bytes()),
        ("ppt/slides/slide1.xml", slide.as_bytes()),
    ])
}

/// A one-slide deck whose shape tree holds `shapes`, for a hand-built symbol deck.
pub fn pptx_shapes_package(shapes: &str) -> Vec<u8> {
    pptx_shapes_package_with(shapes, "")
}

/// A one-slide deck whose shape tree holds `shapes` and whose presentation part carries `extra`.
pub fn pptx_shapes_package_with(shapes: &str, extra: &str) -> Vec<u8> {
    let slide = format!(
        concat!(
            r#"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
            r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
            r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
            r#"<p:cSld><p:spTree><p:nvGrpSpPr/><p:grpSpPr/>{shapes}</p:spTree></p:cSld></p:sld>"#,
        ),
        shapes = shapes,
    );
    pptx_package_with(&slide, extra)
}

/// A one-sheet workbook whose worksheet part is `sheet`, with `styles` beside it when stated.
pub fn xlsx_package(sheet: &str, styles: Option<&str>) -> Vec<u8> {
    let workbook = concat!(
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    );
    let mut relationships = String::from(concat!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" "#,
        r#"Target="worksheets/sheet1.xml"/>"#,
    ));
    if styles.is_some() {
        relationships.push_str(concat!(
            r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" "#,
            r#"Target="styles.xml"/>"#,
        ));
    }
    relationships.push_str("</Relationships>");
    let mut parts = vec![
        ("xl/workbook.xml", workbook.as_bytes()),
        ("xl/_rels/workbook.xml.rels", relationships.as_bytes()),
        ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
    ];
    if let Some(styles) = styles {
        parts.push(("xl/styles.xml", styles.as_bytes()));
    }
    zip_parts(&parts)
}
