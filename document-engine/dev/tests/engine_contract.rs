//! The engine crate's contract, proved from the harness side: its vocabulary is the product
//! reader's own data, its outcome and reading shapes carry every field the baseline records under
//! the same names, and its closed operation set holds every operation and edit sub-operation the
//! corpus exercises.

use crate::baseline::Baseline;
use crate::contract;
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
fn the_vocabulary_is_the_references_own_statement_of_the_same_data() {
    let vocabulary = vocabulary::vocabulary();
    assert_eq!(
        vocabulary.reading,
        contract::reference_reading(),
        "every reading bound must be the product reader's"
    );
    // Three caps whose only independent source was the producing kit's text are frozen, and the rest
    // are still read from the product reader's own sources; `reference_limits` substitutes the frozen
    // three, so one comparison covers the struct and a failure prints it.
    assert_eq!(
        vocabulary.limits,
        contract::reference_limits(),
        "the reader and producer caps must be the product reader's (three frozen, the rest live)"
    );
    assert_eq!(
        sha256(vocabulary::FONT),
        sha256(contract::product_font()),
        "the crate's font must be the product's own bytes"
    );

    let marks = &vocabulary.marks;
    for mark in contract::reference_marks() {
        let actual = if mark.values.is_empty() {
            marks.get(mark.key).to_string()
        } else {
            marks.format(mark.key, mark.values)
        };
        assert_eq!(actual, mark.rendered, "mark `{}`", mark.key);
    }
    for (key, line) in contract::reference_unshown() {
        assert_eq!(
            marks.format("unshown_line", &[("count", "1"), ("what", marks.get(key))]),
            line,
            "unshown noun `{key}`"
        );
    }
    // The mark check runs one way: every mark the product reader prints must be in the
    // vocabulary. A mark the vocabulary adds with no reference producer (an engine reason) is not
    // compared. The fixed note sentences are the one closed class where the other direction is
    // checked too, because a note the vocabulary adds alone would be prose the engine never prints.
    // Their keys name the reader that prints them; the `docx_note_*` marks are templates, not
    // fixed notes. A sentence the engine deliberately does not carry is named in
    // `contract::exempt_notes`, and is held below to being absent from the
    // vocabulary and to no mark carrying it under another key.
    let is_note = |key: &str| {
        key.starts_with("pdf_note_")
            || key.starts_with("xlsx_note_")
            || key.starts_with("legacy_note_")
    };
    let vocabulary_notes: BTreeSet<&str> = vocabulary::json()["marks"]
        .as_object()
        .expect("the vocabulary states its marks")
        .keys()
        .map(String::as_str)
        .filter(|key| is_note(key))
        .collect();
    let reference_notes: BTreeSet<&str> = contract::reference_marks()
        .iter()
        .map(|mark| mark.key)
        .filter(|key| is_note(key))
        .collect();
    assert_eq!(vocabulary_notes, reference_notes, "the note sentences");
    let exempt = contract::exempt_notes();
    for (key, sentence) in exempt {
        assert!(
            !vocabulary_notes.contains(key),
            "`{key}` is carried, so it is not exempt"
        );
        assert!(
            !vocabulary::json()["marks"]
                .as_object()
                .expect("the vocabulary states its marks")
                .values()
                .any(|mark| mark["text"].as_str() == Some(sentence.as_str())),
            "the engine prints `{key}`'s sentence under another key: {sentence}"
        );
    }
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
    // The baseline records the fields the product reader's answer carries; a field it gains must
    // be a field the engine's outcome carries.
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
/// exactly the set [`Faces::carried`] reads — one digest per carried program, NotoSans and the eight
/// beside it — so a program added, removed or replaced fails here rather than shipping unpinned. The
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

/// The product reader's sources are copies, never links: this is what makes a change to the
/// product's sources fail the gate instead of passing unnoticed, and what lets `cargo fmt` here
/// run without ever touching a file this crate does not own.
#[test]
fn the_reference_sources_are_byte_for_byte_the_products() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let product = root
        .parent()
        .expect("the harness lives inside the workspace");
    for relative in [
        "document.rs",
        "ooxml.rs",
        "ooxml/docx.rs",
        "ooxml/xlsx.rs",
        "ooxml/chart.rs",
        "ooxml/numfmt.rs",
        "legacy.rs",
        "pdf_marks.rs",
        "reader_output.rs",
    ] {
        let copied = root.join("dev/reference_sources").join(relative);
        let original = product.join("src").join(relative);
        let copied_bytes = std::fs::read(&copied)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", copied.display()));
        let original_bytes = std::fs::read(&original)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", original.display()));
        assert!(
            copied_bytes == original_bytes,
            "dev/reference_sources/{relative} is not byte-for-byte the product's src/{relative} — \
             re-copy it deliberately"
        );
    }
}

/// The host's copies of the product's media tables and raster bounds are the product's own values,
/// not hand-copied numbers that can drift.
#[test]
fn the_host_media_tables_and_raster_limits_are_the_products_own() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let workspace = root
        .parent()
        .expect("the harness lives inside the workspace");
    let util = std::fs::read_to_string(workspace.join("product-touchpoints/src/util/mod.rs"))
        .expect("the product's util module");
    let media =
        std::fs::read_to_string(workspace.join("product-touchpoints/src/util/media_target.rs"))
            .expect("the product's media-target module");

    let host = |values: &[&str]| -> Vec<String> {
        values.iter().map(|value| (*value).to_string()).collect()
    };
    assert_eq!(
        host(contract::host_video_extensions()),
        contract::string_list(&util, "VIDEO_EXTENSIONS"),
        "the host's video list is not the product's"
    );
    assert_eq!(
        host(contract::host_image_extensions()),
        contract::string_list(&util, "IMAGE_EXTENSIONS"),
        "the host's image list is not the product's"
    );
    assert_eq!(
        contract::host_raster_decode_max_alloc_bytes(),
        contract::integer(&media, "RASTER_DECODE_MAX_ALLOC_BYTES"),
        "the host's raster allocation bound is not the product's"
    );
    assert_eq!(
        contract::host_raster_decode_max_dimension_px(),
        contract::integer(&media, "RASTER_DECODE_MAX_DIMENSION_PX") as u32,
        "the host's raster dimension bound is not the product's"
    );
    // The crate's own media tables are the product's too: a drift there would only surface
    // indirectly through the corpus.
    let support = std::fs::read_to_string(workspace.join("document-engine/src/support.rs"))
        .expect("the crate's support module");
    assert_eq!(
        contract::string_list(&support, "VIDEO_EXTENSIONS"),
        contract::string_list(&util, "VIDEO_EXTENSIONS"),
        "the crate's video list is not the product's"
    );
    assert_eq!(
        contract::string_list(&support, "IMAGE_EXTENSIONS"),
        contract::string_list(&util, "IMAGE_EXTENSIONS"),
        "the crate's image list is not the product's"
    );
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

    // Every arm that decodes a compared byte carries the digest: both readers and the writer.
    let digest = sha256(codecs.as_bytes());
    let reference = crate::reference::ReferenceReader;
    let crate_reader = crate::reference::CrateReader;
    for identity in [reference.identity(), crate_reader.identity()] {
        assert_eq!(
            identity.components.get("codecs"),
            Some(&digest),
            "`{}` does not record the codec versions",
            identity.engine
        );
    }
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

/// The crate's build identity covers the parts a created deck is captured from: a captured byte is
/// a byte the writer produces, so a re-captured part must move the identity rather than pass as the
/// same build. The licence notices beside the parts are not parts, so they stay out of it.
#[test]
fn the_crate_identity_covers_the_captured_parts() {
    use crate::engine::Reader as _;

    let identity = crate::reference::CrateReader.identity();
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
    for notice in crate::notices::PPTX_NOTICES
        .iter()
        .chain(crate::notices::DOCX_NOTICES)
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
