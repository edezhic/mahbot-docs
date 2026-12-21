//! The engine crate's contract, proved from the harness side: its outcome and reading shapes carry
//! every field the baseline records under the same names, and its closed operation set holds every
//! operation and edit sub-operation the corpus exercises.

use crate::baseline::Baseline;
use crate::corpus;
use crate::transcript::CaseTranscript;
use document_engine::operation::{Destination, Failure, Outcome, Request, execute};
use document_engine::reading;
use document_engine::vocabulary;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

/// The recorded baseline, exactly as it is stored.
fn baseline_json() -> Value {
    let path = Baseline::default_path();
    let bytes = std::fs::read(&path)
        .unwrap_or_else(|e| panic!("cannot read the baseline at {}: {e}", path.display()));
    serde_json::from_slice(&bytes).expect("the baseline is valid JSON")
}

/// The strings under `key`, or none when the transcript leaves the field out.
fn strings(case: &Value, key: &str) -> Vec<String> {
    case.get(key)
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn every_recorded_reading_round_trips_through_the_engine_shape() {
    let baseline = baseline_json();
    let readings = baseline["readings"]
        .as_object()
        .expect("the baseline records readings");
    assert!(!readings.is_empty());
    for (document, entry) in readings {
        let value = entry["reading"].clone();
        let reading: reading::Reading = serde_json::from_value(value.clone()).unwrap_or_else(|e| {
            panic!("{document}: the reading does not fit the engine's shape: {e}")
        });
        assert_eq!(
            serde_json::to_value(&reading).expect("a reading serialises"),
            value,
            "{document}"
        );
    }
}

#[test]
fn every_recorded_outcome_round_trips_through_the_engine_shape() {
    let baseline = baseline_json();
    let cases = baseline["cases"]
        .as_object()
        .expect("the baseline records cases");
    assert!(!cases.is_empty());
    for (slug, case) in cases {
        let failure = case
            .get("class")
            .and_then(Value::as_str)
            .map(|class| Failure {
                class: class.to_string(),
                reason: case
                    .get("reason")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            });
        let outcome = Outcome {
            outputs: Vec::new(),
            missing: strings(case, "missing"),
            placeholders: case
                .get("placeholders")
                .and_then(Value::as_u64)
                .map(|count| count as usize),
            unsupported: strings(case, "unsupported"),
            notes: strings(case, "notes"),
            losses: strings(case, "losses"),
            failure,
        };
        let rebuilt = CaseTranscript::build(&outcome, |_| unreachable!("no output is named"))
            .expect("an outcome builds a transcript");
        let mut actual = serde_json::to_value(&rebuilt).expect("a transcript serialises");
        actual
            .as_object_mut()
            .expect("a transcript is an object")
            .remove("outputs");
        let mut expected = case.clone();
        expected
            .as_object_mut()
            .expect("a transcript is an object")
            .remove("outputs");
        assert_eq!(actual, expected, "{slug}");
    }
}

#[test]
fn the_outcome_carries_the_recorded_field_names() {
    // The baseline records the fields a reading's answer carries; a field it gains must be a field
    // the engine's outcome carries.
    let baseline = baseline_json();
    let recorded: BTreeSet<&str> = baseline["cases"]
        .as_object()
        .expect("the baseline records cases")
        .values()
        .flat_map(|case| {
            case.as_object()
                .expect("a case is an object")
                .keys()
                .map(String::as_str)
        })
        .filter(|key| !matches!(*key, "status" | "class" | "reason"))
        .collect();
    let shape = serde_json::to_value(Outcome::default()).expect("an outcome serialises");
    let keys: BTreeSet<&str> = shape
        .as_object()
        .expect("an outcome is an object")
        .keys()
        .map(String::as_str)
        .collect();
    assert!(
        recorded.is_subset(&keys),
        "the outcome is missing {recorded:?}"
    );
    // The two fields the recorded corpus never exercises are part of the frozen shape too.
    assert_eq!(
        keys,
        BTreeSet::from([
            "outputs",
            "missing",
            "placeholders",
            "unsupported",
            "notes",
            "losses",
        ]),
        "a produced outcome carries these fields and no others"
    );
    assert_eq!(shape["outputs"], serde_json::json!([]));
    assert_eq!(shape["placeholders"], Value::Null);
    let failed =
        serde_json::to_value(Outcome::failed("usage", "no")).expect("a failure serialises");
    assert_eq!(failed["failure"]["class"], "usage");
    assert_eq!(failed["failure"]["reason"], "no");
}

#[test]
fn every_corpus_operation_and_edit_is_in_the_engines_closed_set() {
    let root = tempfile::TempDir::new().expect("a temporary destination");
    let mut operations = BTreeSet::new();
    let mut edits = BTreeSet::new();
    for (index, case) in corpus::writer_cases().into_iter().enumerate() {
        // Each case gets its own directory: once the operations write, two cases with the same
        // base must not collide on an existing output.
        let directory = root.path().join(format!("case-{index}"));
        std::fs::create_dir(&directory).expect("a case directory");
        let mut values = case
            .request
            .as_object()
            .cloned()
            .expect("a case's request is an object");
        // The destination carries the outputs; a value must not.
        values.remove("op");
        values.remove("output");
        values.remove("outputs");
        let request = Request {
            operation: case.operation.to_string(),
            values,
            destination: Destination {
                directory,
                base_name: "out".to_string(),
            },
        };
        let outcome = execute(&request);
        // Recognition, not execution: an operation the engine does not know answers that its name
        // is unknown, and an edit sub-operation it does not know answers the same about the edit.
        // Every other answer — a refusal of an unresolved value included, such as `unknown
        // format` — means the name is in the closed set, which is what this test pins. The two
        // sentences are read from the vocabulary the engine prints from, so the check tracks the
        // engine's wording instead of restating it and a rewording cannot make it vacuous.
        if let Some(failure) = outcome.failure {
            let family = case.operation.strip_suffix("_edit").unwrap_or_default();
            let marks = &vocabulary::vocabulary().marks;
            let unknown_operation =
                marks.format("surface_unknown_operation", &[("name", case.operation)]);
            let unknown_edit = case.sub_operation.map(|sub| {
                marks.format("surface_unknown_edit", &[("family", family), ("name", sub)])
            });
            assert!(
                failure.reason != unknown_operation
                    && unknown_edit.as_deref() != Some(failure.reason.as_str()),
                "{} is not recognised: {}",
                case.key(),
                failure.reason
            );
        }
        operations.insert(case.operation);
        if let Some(sub) = case.sub_operation
            && case.expect == corpus::Expect::Produced
            && matches!(case.operation, "docx_edit" | "xlsx_edit" | "pptx_edit")
        {
            edits.insert((case.operation, sub));
        }
    }
    assert_eq!(operations.len(), 13, "the corpus covers every operation");
    assert_eq!(
        edits.len(),
        37,
        "the corpus covers every edit sub-operation"
    );
}

/// Every font program the crate carries is pinned by digest: the set of programs under `assets/` is
/// exactly the set [`Faces::carried`] reads — one digest per carried program — so a program added,
/// removed or replaced fails here rather than shipping unpinned. The
/// scan takes every container extension the crate can carry, so a program cannot slip past by naming
/// another one.
#[test]
fn every_carried_font_program_is_pinned() {
    use document_engine::render::Faces;

    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let faces = Faces::carried();
    let carried: BTreeSet<String> = (0..faces.names().len())
        .map(|index| faces.face_digest(index))
        .collect();
    let mut programs = Vec::new();
    programs_under(&root.join("assets"), &mut programs);
    let on_disk: BTreeSet<String> = programs
        .iter()
        .map(|path| {
            let bytes = std::fs::read(path)
                .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
            sha256(&bytes)
        })
        .collect();
    assert_eq!(
        on_disk, carried,
        "the programs under assets/ are not exactly the set the crate carries"
    );
}

/// Every font program the crate carries states the licence it is conveyed under: a program added
/// without a notice fails here rather than shipping unlicensed.
#[test]
fn every_carried_font_program_states_its_licence() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut programs = Vec::new();
    programs_under(&root, &mut programs);
    for path in &programs {
        let program = path
            .strip_prefix(&root)
            .expect("a program under assets")
            .to_string_lossy()
            .into_owned();
        let notice = crate::notices::FONT_PROGRAMS
            .iter()
            .find(|(name, _)| *name == program)
            .map(|(_, notice)| *notice)
            .unwrap_or_else(|| panic!("the font program `{program}` has no licence entry"));
        assert!(
            path.with_file_name(notice).exists(),
            "the notice `{notice}` beside `{program}` is missing"
        );
        assert!(
            crate::notices::FONT_NOTICES.contains(&notice),
            "the notice `{notice}` is not one the identity excludes"
        );
    }
    for (program, _) in crate::notices::FONT_PROGRAMS {
        assert!(
            programs.iter().any(|path| path
                .strip_prefix(&root)
                .is_ok_and(|relative| relative == Path::new(program))),
            "the notices name `{program}`, and the crate does not carry it"
        );
    }
}

/// Every font program under `directory`, recursively: a program is a file with one of the container
/// extensions the crate can carry, so one added under another of them is scanned, licensed and pinned
/// like every other rather than passing the two checks silently.
fn programs_under(directory: &Path, found: &mut Vec<std::path::PathBuf>) {
    /// The extensions a font program can be carried in: the two single-face containers and the two
    /// collections that hold several faces.
    const CONTAINERS: [&str; 4] = ["ttf", "otf", "ttc", "otc"];
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            programs_under(&path, found);
        } else if path
            .extension()
            .and_then(std::ffi::OsStr::to_str)
            .is_some_and(|extension| CONTAINERS.contains(&extension))
        {
            found.push(path);
        }
    }
}

/// The scan behind the two checks takes every container extension, so a program cannot be added in
/// one the scan does not know and pass unlicensed and unpinned.
#[test]
fn the_font_program_scan_takes_every_container_the_crate_can_carry() {
    let area = tempfile::TempDir::new().expect("a temporary directory");
    let nested = area.path().join("fonts");
    std::fs::create_dir_all(&nested).expect("a font directory");
    for name in [
        "a.ttf",
        "b.otf",
        "c.ttc",
        "d.otc",
        "a-licence.txt",
        "e.ttf.bak",
        "no-extension",
    ] {
        std::fs::write(nested.join(name), b"program").expect("a file");
    }
    let mut found = Vec::new();
    programs_under(area.path(), &mut found);
    let names: BTreeSet<String> = found
        .iter()
        .map(|path| {
            path.file_name()
                .expect("a program has a name")
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(
        names,
        BTreeSet::from([
            "a.ttf".to_string(),
            "b.otf".to_string(),
            "c.ttc".to_string(),
            "d.otc".to_string(),
        ]),
        "the scan takes every container the crate can carry and nothing else"
    );
}

/// The SHA-256 of `bytes`, as the crate reports an artifact's content.
fn sha256(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    format!("{:x}", sha2::Sha256::digest(bytes))
}

/// The codec versions are pinned in the manifests and recorded in every engine identity. A
/// dependency bump changes every compared digest, so it must change the identity rather than pass
/// unnoticed.
#[test]
fn the_identities_record_the_codec_versions() {
    use crate::engine::Reader as _;

    let codecs = crate::codecs::codec_versions();
    assert!(!codecs.is_empty(), "the lockfile resolves the codec list");

    // The list has one home — `crate::codecs` — so a codec added there is automatically held to
    // being recorded rather than needing a second copy.
    for name in crate::codecs::CODECS {
        assert!(
            codecs
                .split(';')
                .any(|entry| entry.starts_with(&format!("{name}="))),
            "the identity does not record `{name}`"
        );
    }

    // Every arm that decodes a compared byte carries the digest: the reader and the writer.
    let digest = sha256(codecs.as_bytes());
    let reader = crate::engines::CrateReader.identity();
    assert_eq!(
        reader.components.get("codecs"),
        Some(&digest),
        "`{}` does not record the codec versions",
        reader.engine
    );
    let baseline = baseline_json();
    assert_eq!(
        baseline["writer"]["components"]["codecs"].as_str(),
        Some(digest.as_str()),
        "the recorded writer identity does not record the codec versions"
    );

    // Every codec in `CODECS` that the manifest names is pinned exactly, so a patch bump is a
    // deliberate edit rather than a caret range the lock can move under the identity. A codec a
    // manifest adds must join `CODECS` to be recorded at all; this loop then holds its pin.
    let manifest =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"))
            .expect("the manifest");
    for codec in crate::codecs::CODECS {
        for line in manifest.lines() {
            let line = line.trim_start();
            // A codec may be named under an alias, as `hayro_current` names the `hayro` package:
            // the pin is then on the alias line's `version`, which must still be exact.
            if line.starts_with(&format!("{codec} = "))
                || line.contains(&format!("package = \"{codec}\""))
            {
                assert!(
                    line.contains("\"="),
                    "`Cargo.toml` must pin `{codec}` exactly"
                );
            }
        }
    }
}

/// The crate's build identity covers the canonical comparison model and the comparison harness: a
/// change to what counts as the same document must move the identity rather than pass as the same
/// build.
#[test]
fn the_crate_identity_covers_the_comparison_model_and_harness() {
    use crate::engine::Reader as _;

    let identity = crate::engines::CrateReader.identity();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let canonical = crate::crate_identity::canonical_sources(root);
    assert!(!canonical.is_empty(), "the canonical model has sources");
    for (name, _) in canonical {
        let key = format!("canonical:{name}");
        assert!(
            identity.components.contains_key(&key),
            "the crate's identity does not cover `{key}`"
        );
    }
    let harness = crate::crate_identity::harness_sources(root);
    assert!(!harness.is_empty(), "the comparison harness has sources");
    for (name, _) in harness {
        let key = format!("harness:{name}");
        assert!(
            identity.components.contains_key(&key),
            "the crate's identity does not cover `{key}`"
        );
    }
}

/// The crate's build identity covers the parts a created deck is captured from: a captured byte is
/// a byte the writer produces, so a re-captured part must move the identity rather than pass as the
/// same build. The licence notices beside the parts are not parts, so they stay out of it.
#[test]
fn the_crate_identity_covers_the_captured_parts() {
    use crate::engine::Reader as _;

    let identity = crate::engines::CrateReader.identity();
    let parts = document_engine::test_support::pptx_captured_parts();
    assert!(
        !parts.is_empty(),
        "a created deck captures the parts it shares"
    );
    for name in parts {
        assert!(
            identity
                .components
                .contains_key(&format!("pptx-create:{name}")),
            "the crate's identity does not cover the captured part `{name}`"
        );
    }
    assert!(
        identity
            .components
            .contains_key("shape-definitions:presetShapeDefinitions.xml"),
        "the crate's identity does not cover the preset shape definitions"
    );
    for notice in crate::notices::PPTX_NOTICES
        .iter()
        .chain(crate::notices::DOCX_NOTICES)
        .chain(crate::notices::SHAPE_NOTICES)
    {
        assert!(
            !identity.components.keys().any(|key| key.ends_with(notice)),
            "a licence notice is not a part a deck holds: `{notice}`"
        );
    }
}

/// Every notice the harness knows of is a file the crate ships beside the data it covers, so a
/// rename cannot drop a licence silently.
#[test]
fn every_asset_notice_is_present() {
    use crate::notices::notices;

    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    for directory in [
        "pptx-create",
        "docx-create",
        "linebreak",
        "docx-layout",
        "fonts",
        "shape-definitions",
        "symbols",
    ] {
        let named = notices(directory);
        assert!(
            !named.is_empty(),
            "`{directory}` states the notices it ships"
        );
        for notice in named {
            assert!(
                assets.join(directory).join(notice).exists(),
                "the notice `{directory}/{notice}` is missing"
            );
        }
    }
}
