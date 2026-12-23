//! The crate is actually built and tested with nothing outside it present.
//!
//! The ordinary run carries the fast half: [`the_crate_stands_alone`] applies
//! [`assert_stands_alone`] to this tree — every path the manifest names and every `include!` path
//! the sources spell must land inside the crate, and no source may name the development-only tree —
//! the check a packaging change breaks. The isolated build is the slow half and runs on demand,
//! because compiling and testing the whole crate in a copy costs far more than the rest of the suite.
//!
//! The isolated build copies the crate — its manifest, `src/`, `tests/` (without this file),
//! `assets/` and `vocabulary.json` — into a fresh directory under the system temp directory, runs
//! the copied crate's test suite there with a target directory inside the copy, and asserts both
//! that the build passes and that the copy reaches nothing outside itself.
//!
//! "Reaches nothing outside itself" is one statement, [`common::reaching_outside`], applied to the
//! copy's manifest and to the paths its sources include. A manifest path is resolved, not matched
//! as text: a `path` key — a dependency of any kind, a patch, a replacement, a workspace dependency
//! or a target — a `workspace` key naming a workspace root, a `build` script, and the manifest's
//! own workspace `members`, `exclude` and `default-members` must land inside the copy, however the
//! path is written or quoted. The check runs before the copy is built, so a manifest that reaches
//! outside is reported as reaching outside, naming the key, the path as written and where it
//! landed, rather than surfacing as a compilation error.
//!
//! The copy's sources are scanned as well: no code path names the development-only tree or a
//! runtime, while prose may name them, and every `include!` path a source spells must land inside
//! the copy.
//!
//! The claim's boundary is the paths a build uses: the manifest's, and the `include!` paths the
//! sources spell. A build script that reads a file, a `.cargo/config.toml` above the copy, and an
//! `include!` whose argument is not a string literal are outside it: what is checked is that the
//! paths this manifest names for the build land inside the copy, not that the crate cannot reach
//! outside. Packaging metadata names files for packaging rather than for a build, so it is not part
//! of this claim; the manifest's include list is checked against the files the crate ships by
//! [`the_include_list_ships_every_file_it_should`].
//!
//! The copy leaves out the manifest's development-only dependencies and test targets, whose sources
//! are not part of the package, and removes their delimited block from the copied manifest, because
//! a target whose path is absent is a broken manifest rather than a smaller crate, and their
//! dependencies would be built for no target. That is the one exception to "the crate builds and
//! tests with nothing but its own files", and it is what lets those targets spawn processes while
//! nothing in `src/` or `tests/` may.
//!
//! The copy lies outside the tree, but its manifest is self-contained: it states the workspace and
//! its declared minimum, and carries the `[profile]` tables, so the nested build runs at the same
//! optimisation as the ordinary one with the same `cargo`, and so the same toolchain, as this suite.

#[expect(
    dead_code,
    reason = "the shared test helpers are compiled per target and this target uses only some of them"
)]
mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// A temporary directory that removes itself when dropped, including while an assertion unwinds.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Copy `from` into `to`, skipping any entry whose file name is in `skip`.
fn copy_tree(from: &Path, to: &Path, skip: &[&str]) {
    std::fs::create_dir_all(to).unwrap_or_else(|e| panic!("cannot create {}: {e}", to.display()));
    for entry in
        std::fs::read_dir(from).unwrap_or_else(|e| panic!("cannot read {}: {e}", from.display()))
    {
        let entry = entry.expect("a directory entry");
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if skip.contains(&name.as_ref()) {
            continue;
        }
        let target = to.join(name.as_ref());
        if entry.file_type().expect("a file type").is_dir() {
            copy_tree(&entry.path(), &target, skip);
        } else {
            std::fs::copy(entry.path(), &target)
                .unwrap_or_else(|e| panic!("cannot copy {}: {e}", entry.path().display()));
        }
    }
}

/// The manifest's development-only block — dependencies and test targets whose sources are not part
/// of the package — removed.
///
/// The isolated copy has no development-only sources, so a `[[test]]` target pointing into them
/// would declare a target whose path does not exist, and the development-only dependencies would be
/// resolved and built for no target. The two marker lines bound the block exactly, so the copy keeps
/// the crate's own dependencies and targets and states nothing about the development-only ones.
///
/// What the block names never participates in the copy's build, so it is out of the path check's
/// scope: a path outside the copy stated there is not a path the copy's build uses.
fn without_development_only(manifest: &str) -> String {
    const START: &str = "# --- development-only";
    const END: &str = "# --- end development-only";
    let mut kept = String::new();
    let mut skipping = false;
    for line in manifest.lines() {
        if line.starts_with(START) {
            skipping = true;
        } else if line.starts_with(END) {
            skipping = false;
        } else if !skipping {
            kept.push_str(line);
            kept.push('\n');
        }
    }
    kept
}

/// Every path the copied manifest names that a build uses, with the key that names it; the sites it
/// reads are the module doc's list. The manifest is read as TOML, so how a path is quoted and which
/// table states it do not matter, and the walk is by key name: a `path` in a table cargo ignores is
/// reported too, because a false failure is a manifest edit and a missed escape is not. Packaging
/// metadata — `include`, `exclude`, `readme`, `license-file` — names files for packaging rather
/// than for a build, so it is not read here; the include list is checked by
/// [`the_include_list_ships_every_file_it_should`].
fn manifest_paths(manifest: &str, base: &Path) -> Vec<common::Named> {
    let mut named = Vec::new();
    let table: toml::Table = toml::from_str(manifest).expect("the manifest is TOML");
    collect_paths(&table, "", base, &mut named);
    named
}

/// Walk `table`, whose key path from the manifest's root is `at`, and keep every path it names.
fn collect_paths(table: &toml::Table, at: &str, base: &Path, named: &mut Vec<common::Named>) {
    for (name, value) in table {
        let key = if at.is_empty() {
            name.clone()
        } else {
            format!("{at}.{name}")
        };
        match value {
            // A path wherever it appears: a dependency's, a patch's, a replacement's, a target's,
            // or a `workspace` key naming a workspace root.
            toml::Value::String(written)
                if name == "path" || name == "build" || name == "workspace" =>
            {
                named.push(common::Named {
                    key,
                    base: base.to_path_buf(),
                    written: written.clone(),
                })
            }
            // The manifest's own workspace: its members, the directories it leaves out, and the
            // members a bare `cargo build` builds.
            toml::Value::Array(items)
                if at == "workspace"
                    && ["members", "exclude", "default-members"].contains(&name.as_str()) =>
            {
                for (index, item) in items.iter().enumerate() {
                    if let toml::Value::String(written) = item {
                        named.push(common::Named {
                            key: format!("{key}[{index}]"),
                            base: base.to_path_buf(),
                            written: written.clone(),
                        });
                    }
                }
            }
            toml::Value::Table(child) => collect_paths(child, &key, base, named),
            toml::Value::Array(items) => {
                for (index, item) in items.iter().enumerate() {
                    if let toml::Value::Table(child) = item {
                        collect_paths(child, &format!("{key}[{index}]"), base, named);
                    }
                }
            }
            _ => {}
        }
    }
}

/// The `package.include` patterns the manifest states, as written.
fn include_patterns(manifest: &str) -> Vec<String> {
    let table: toml::Table = toml::from_str(manifest).expect("the manifest is TOML");
    table["package"]["include"]
        .as_array()
        .expect("the manifest states its include list")
        .iter()
        .map(|item| {
            item.as_str()
                .expect("an include pattern is a string")
                .to_string()
        })
        .collect()
}

/// Whether `pattern` matches the crate-relative `path`, following the gitignore-style patterns
/// Cargo's include list uses: a leading `/` anchors to the crate root, `**` spans any number of
/// components, `*` matches within one component, and a pattern with no `/` matches a file name at
/// any depth.
fn include_matches(pattern: &str, path: &str) -> bool {
    let anchored = pattern.starts_with('/');
    let pattern = pattern.strip_prefix('/').unwrap_or(pattern);
    if !anchored && !pattern.contains('/') {
        return path
            .rsplit('/')
            .next()
            .is_some_and(|name| match_component(pattern, name));
    }
    let pattern_parts: Vec<&str> = pattern.split('/').collect();
    let path_parts: Vec<&str> = path.split('/').collect();
    match_parts(&pattern_parts, &path_parts)
}

/// Whether `pattern`'s components match `path`'s components.
fn match_parts(pattern: &[&str], path: &[&str]) -> bool {
    match pattern.split_first() {
        None => path.is_empty(),
        Some((&"**", rest)) => (0..=path.len()).any(|skip| match_parts(rest, &path[skip..])),
        Some((first, rest)) => match path.split_first() {
            Some((&part, path_rest)) if match_component(first, part) => {
                match_parts(rest, path_rest)
            }
            _ => false,
        },
    }
}

/// Whether one path component matches a pattern component, where `*` matches any run of characters.
fn match_component(pattern: &str, text: &str) -> bool {
    let Some((before, after)) = pattern.split_once('*') else {
        return pattern == text;
    };
    let Some(rest) = text.strip_prefix(before) else {
        return false;
    };
    after.is_empty()
        || rest
            .char_indices()
            .map(|(at, _)| at)
            .chain(std::iter::once(rest.len()))
            .any(|split| match_component(after, &rest[split..]))
}

/// Every file in the crate tree, relative to `root` with forward slashes, skipping version control
/// and build output.
fn crate_files(root: &Path) -> Vec<String> {
    fn walk(root: &Path, directory: &Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(directory)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", directory.display()))
        {
            let path = entry.expect("a directory entry").path();
            let name = path
                .file_name()
                .expect("a tree entry has a name")
                .to_string_lossy();
            if name == ".git" || name == "target" {
                continue;
            }
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                out.push(
                    path.strip_prefix(root)
                        .expect("a path under the crate root")
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
    }
    let mut files = Vec::new();
    walk(root, root, &mut files);
    files.sort();
    files
}

/// The files the package must carry: the crate's sources, tests, embedded data, vocabulary, its
/// three documents and its licence files.
fn expected_shipped(root: &Path) -> BTreeSet<String> {
    crate_files(root)
        .into_iter()
        .filter(|path| {
            path.starts_with("src/")
                || path.starts_with("tests/")
                || path.starts_with("assets/")
                || path == "vocabulary.json"
                || path == "README.md"
                || path == "VOCABULARY.md"
                || path == "PARSER.md"
                || (path.starts_with("LICENSE-") && !path.contains('/'))
        })
        .collect()
}

/// The manifest's include list selects exactly the files the package must carry: every pattern
/// matches at least one file, so a mistyped or newly added pattern cannot silently ship nothing,
/// and every shipped file — including every path the sources `include!` — is selected.
#[test]
fn the_include_list_ships_every_file_it_should() {
    let root = common::root();
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).expect("the manifest");
    let patterns = include_patterns(&manifest);
    let files = crate_files(root);
    let mut selected = BTreeSet::new();
    for pattern in &patterns {
        let matched: Vec<&String> = files
            .iter()
            .filter(|path| include_matches(pattern, path))
            .collect();
        assert!(
            !matched.is_empty(),
            "the include pattern {pattern:?} matches no file"
        );
        selected.extend(matched.into_iter().cloned());
    }
    assert_eq!(
        selected,
        expected_shipped(root),
        "the manifest's include list does not select exactly the crate's shipped files"
    );
    let canonical = root.canonicalize().expect("the crate root");
    for (directory, scan) in [
        ("src", common::Scan::Source),
        ("tests", common::Scan::Tests),
    ] {
        let (_, includes) = common::scan_sources(&root.join(directory), scan);
        for path in includes {
            let landed = common::landing(&path.base, &path.written);
            let relative = landed
                .strip_prefix(&canonical)
                .unwrap_or_else(|_| panic!("{}: lands outside the crate", path.key))
                .to_string_lossy()
                .replace('\\', "/");
            assert!(
                selected.contains(&relative),
                "{}: {relative:?} is not in the package include list",
                path.key
            );
        }
    }
}

/// The stand-alone claim, applied to `root` and the manifest its build uses: every path the
/// manifest names and every `include!` path the sources spell lands inside `root` and exists, and
/// no source or test names the development-only tree. `exempt` is the one file allowed one reference of
/// its own: the isolated build runs `cargo` in the copy, and the crate's tests may not spawn a
/// process. Only that `Command` is dropped; any other finding in the file still fails. The ordinary
/// run applies the check to this tree and the isolated build applies it to the copy, so the two
/// halves are the same check rather than two transcriptions.
fn assert_stands_alone(root: &Path, manifest: &str, exempt: Option<&Path>) {
    let mut named = manifest_paths(manifest, root);
    let mut found = Vec::new();
    for (directory, scan) in [
        ("src", common::Scan::Source),
        ("tests", common::Scan::Tests),
    ] {
        let (references, includes) = common::scan_sources(&root.join(directory), scan);
        found.extend(references);
        named.extend(includes);
    }
    if let Some(exempt) = exempt {
        let exempt = exempt.display().to_string();
        found.retain(|finding| {
            !(finding.starts_with(&exempt) && finding.ends_with("std::process::Command"))
        });
    }
    assert!(
        found.is_empty(),
        "the crate must not reference the development-only tree:\n{}",
        found.join("\n")
    );
    let outside = common::reaching_outside(root, &named);
    assert!(
        outside.is_empty(),
        "every path must land inside the crate:\n{}",
        outside.join("\n")
    );
    for path in &named {
        let landed = common::landing(&path.base, &path.written);
        assert!(
            landed.exists(),
            "{}: {:?} does not exist",
            path.key,
            path.written
        );
    }
}

#[test]
fn the_crate_stands_alone() {
    // The ordinary run's half of the isolated build: the same check the copy's build applies, run
    // against this tree so a packaging change is named before it breaks a compile.
    let root = common::root();
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).expect("the manifest");
    assert_stands_alone(
        root,
        &without_development_only(&manifest),
        Some(&root.join("tests").join("standalone.rs")),
    );
}

/// The manifest check resolves where a path lands rather than matching how it is spelled.
///
/// A spelling list catches `path = "../…"` and nothing else, so an absolute path, a patch or
/// replacement entry, or a differently quoted path walks past it. Every manifest below is a planted
/// case: the ones that land outside fail, the ones that land inside pass, and each failure names the
/// key, the path as written and where it landed.
#[test]
fn the_manifest_check_resolves_where_a_path_lands() {
    // The temp directory is resolved once and the copy is named inside it, so the landings below are
    // stated in the spelling the check reports whatever this machine's temp directory is linked to.
    let temp = std::env::temp_dir()
        .canonicalize()
        .expect("the temp directory");
    let copy = temp.join("document-engine-standalone-manifest");
    for manifest in [
        // The crate's own self-reference.
        "[dev-dependencies]\ndocument-engine = { path = \".\", features = [\"test-support\"] }",
        // Paths that leave and come back, and a literal string.
        "[dependencies.document-engine]\npath = \"./src\"",
        "[patch.crates-io.serde]\npath = \"assets/../assets\"",
        "[[test]]\nname = \"x\"\npath = 'tests/../tests/x.rs'",
        // A dependency of a target, and a workspace dependency.
        "[target.'cfg(unix)'.dependencies.x]\npath = \".\"",
        "[workspace.dependencies.document-engine]\npath = \".\"",
    ] {
        let named = manifest_paths(manifest, &copy);
        assert_eq!(named.len(), 1, "{manifest:?} names one path: {named:?}");
        let outside = common::reaching_outside(&copy, &named);
        assert!(outside.is_empty(), "{manifest:?} lands inside: {outside:?}");
    }
    let absolute = format!(
        "[dependencies.x]\npath = {:?}",
        copy.to_str().expect("a UTF-8 temp path")
    );
    assert!(
        common::reaching_outside(&copy, &manifest_paths(&absolute, &copy)).is_empty(),
        "a path to the copy written in full is inside"
    );

    // The shapes a spelling list misses, with the key, the path and — resolved from the copy's own
    // parent rather than from the check — where the failure must say the path landed.
    for (manifest, key, written, landed) in [
        (
            "[dependencies.engine]\npath = \"/elsewhere/engine\"",
            "dependencies.engine.path",
            "/elsewhere/engine",
            PathBuf::from("/elsewhere/engine"),
        ),
        (
            "[patch.crates-io.serde]\npath = '../serde'",
            "patch.crates-io.serde.path",
            "../serde",
            temp.join("serde"),
        ),
        (
            "[replace]\n\"serde:1.0.0\" = { path = \"../serde\" }",
            "replace.serde:1.0.0.path",
            "../serde",
            temp.join("serde"),
        ),
        (
            "[package]\nbuild = \"../build.rs\"",
            "package.build",
            "../build.rs",
            temp.join("build.rs"),
        ),
        (
            "[package]\nworkspace = \"../outside\"",
            "package.workspace",
            "../outside",
            temp.join("outside"),
        ),
        (
            "[[bin]]\nname = \"x\"\npath = \"../outside/main.rs\"",
            "bin[0].path",
            "../outside/main.rs",
            temp.join("outside").join("main.rs"),
        ),
        (
            "[workspace]\nmembers = [\"member\", \"../product\"]",
            "workspace.members[1]",
            "../product",
            temp.join("product"),
        ),
    ] {
        let outside = common::reaching_outside(&copy, &manifest_paths(manifest, &copy));
        assert_eq!(outside.len(), 1, "{manifest:?}: {outside:?}");
        assert!(
            outside[0].contains(key),
            "the failure names the key: {}",
            outside[0]
        );
        assert!(
            outside[0].contains(written),
            "the failure names the path as written: {}",
            outside[0]
        );
        assert!(
            outside[0].ends_with(&format!(" lands at {}", landed.display())),
            "the failure names where the path landed: {}",
            outside[0]
        );
    }

    // A path that leaves through a parent component is outside: an unresolved `starts_with` would
    // call it inside.
    let leaving = "[dependencies.x]\npath = \"src/../..\"";
    assert_eq!(
        common::reaching_outside(&copy, &manifest_paths(leaving, &copy)).len(),
        1,
        "`src/../..` lands above the copy"
    );
}

#[test]
#[ignore = "builds and tests an isolated copy of the crate; run it before a change to producing, \
            reading, packaging, module layout, dependencies or embedded assets is finished"]
fn the_crate_builds_and_tests_with_nothing_outside_it() {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("the clock")
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "document-engine-standalone-{}-{stamp}",
        std::process::id()
    ));
    let _scratch = Scratch(root.clone());
    std::fs::create_dir_all(&root).expect("the isolated copy");

    let source = common::root();
    let manifest = std::fs::read_to_string(source.join("Cargo.toml")).expect("the manifest");
    // The copy holds no development-only sources, so the development-only target block would name a
    // target whose path is missing; the ordinary targets and dependencies stay exactly as they are.
    let manifest = without_development_only(&manifest);
    std::fs::write(root.join("Cargo.toml"), &manifest).expect("the copied manifest");
    std::fs::copy(source.join("vocabulary.json"), root.join("vocabulary.json"))
        .expect("the vocabulary");
    copy_tree(&source.join("src"), &root.join("src"), &[]);
    copy_tree(&source.join("assets"), &root.join("assets"), &[]);
    // This file is left out: the copy would otherwise run this test again, recursively.
    copy_tree(
        &source.join("tests"),
        &root.join("tests"),
        &["standalone.rs"],
    );

    // The copy must reach nothing outside itself — no manifest path, no `include!` path — and must
    // not name the development-only tree. This is the ordinary run's own check, applied to the copy,
    // so the fast half and the isolated build cannot drift.
    let copy = root.canonicalize().expect("the copy root");
    assert_stands_alone(&copy, &manifest, None);

    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let output = std::process::Command::new(cargo)
        .current_dir(&root)
        .args([
            "test",
            "--offline",
            "--quiet",
            "--features",
            "test-support",
            "--",
            "--test-threads=4",
        ])
        .env("CARGO_TARGET_DIR", root.join("target"))
        .env_remove("RUSTFLAGS")
        .env_remove("RUSTDOCFLAGS")
        .output()
        .expect("run cargo in the isolated copy");
    assert!(
        output.status.success(),
        "the isolated crate did not build and test cleanly. Re-run the check with `--nocapture` \
         to see why, or build the copy by hand — a copy of the crate (its Cargo.toml, src/, \
         tests/ without tests/standalone.rs, assets/ and vocabulary.json) and run its test suite \
         there.\nstatus: {}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}
