//! The faces a page may draw with, from the outside: the set the crate carries, the set the machine
//! installs, and the sets a caller builds.
//!
//! What a set *draws* is the choice's own business, and its tests sit beside it in
//! `src/font/set.rs`. What is public is the set itself — the faces it holds, its digest, and what it
//! could not read — so that is what this file holds.

use document_engine::test_support::font::Builder;
use document_engine::test_support::{Embedded, Faces, build};
use sha2::{Digest as _, Sha256};

/// A face that draws `a` and `b`, built here rather than read off the machine.
fn face(family: &str) -> Vec<u8> {
    build::drawing_face(family, "ab")
}

#[test]
fn the_carried_set_holds_the_faces_the_crate_ships() {
    let faces = Faces::carried();
    // The five counterpart families come first, each with its four members, and the faces of the
    // scripts the set carries after them.
    assert_eq!(
        faces.names(),
        [
            "Liberation Serif",
            "Liberation Serif",
            "Liberation Serif",
            "Liberation Serif",
            "Liberation Sans",
            "Liberation Sans",
            "Liberation Sans",
            "Liberation Sans",
            "Liberation Mono",
            "Liberation Mono",
            "Liberation Mono",
            "Liberation Mono",
            "Carlito",
            "Carlito",
            "Carlito",
            "Carlito",
            "Caladea",
            "Caladea",
            "Caladea",
            "Caladea",
            "Noto Sans",
            "Noto Sans Math",
            "Noto Sans Arabic",
            "Noto Sans Hebrew",
            "Noto Sans Armenian",
            "Noto Sans Georgian",
            "Noto Sans Devanagari",
            "Noto Sans Thai",
            "Noto Sans Ethiopic",
            "DejaVu Sans",
            "Noto Sans Symbols 2",
            "Noto Sans Symbols",
        ]
    );
    assert!(!faces.cut_short(), "the carried set is never a scan");
    assert!(faces.unreadable().is_empty());
}

#[test]
fn two_sets_holding_the_same_faces_in_another_order_answer_one_digest() {
    // The digest is the set's identity: the order a caller lists its files in is not part of it, and
    // a set holding one more face is another set.
    let alpha = face("Alpha");
    let beta = face("Beta");
    let one = Faces::of(vec![alpha.clone(), beta.clone()]);
    let other = Faces::of(vec![beta, alpha.clone()]);
    assert_eq!(one.digest(), other.digest());
    assert_ne!(Faces::of(vec![alpha]).digest(), one.digest());
}

#[test]
fn two_sets_whose_faces_differ_only_in_their_bytes_answer_different_digests() {
    // The digest pins each face's file, so a machine whose copy of a face is another version — a
    // very common difference between two installations — answers another digest. Without the file
    // in the digest, the two answer the same one and a machine-dependent picture goes undetected.
    let outline = |width: u16| {
        let mut contour = [0_u8; 10];
        contour[7] = u8::try_from(width).expect("a test states a narrow box");
        contour[9] = u8::try_from(width).expect("a test states a narrow box");
        contour
    };
    let one = Builder::new("Same Face")
        .glyph(1, 500, &outline(100))
        .map('a', 1)
        .build();
    let other = Builder::new("Same Face")
        .glyph(1, 500, &outline(120))
        .map('a', 1)
        .build();
    // One family, one PostScript name, one style: only the files differ.
    let first = Faces::of(vec![one]);
    let second = Faces::of(vec![other]);
    assert_eq!(first.names(), second.names());
    assert_ne!(first.digest(), second.digest());
}

#[test]
fn the_systems_faces_are_scanned_once_and_their_digest_is_stable() {
    // The machine's own set: the scan is once per process, and two calls answer the same faces.
    let faces = Faces::system();
    let names = faces.names();
    assert!(!names.is_empty(), "the crate's own faces are in the set");
    // The crate's own faces come after the machine's, so a set always draws something.
    for carried in Faces::carried().names() {
        assert!(names.contains(&carried), "`{carried}` is not in the set");
    }
    // How many faces a machine owns is the machine's business: a bare container holds a handful and
    // a desktop several hundred, and the scan is the subject here rather than the count.
    assert_eq!(Faces::system().digest(), faces.digest());
}

#[test]
fn a_set_of_the_files_it_is_given_holds_exactly_them() {
    let alpha = face("Alpha");
    let faces = Faces::of(vec![alpha.clone(), face("Beta")]);
    assert_eq!(faces.names(), ["Alpha", "Beta"]);
    assert!(faces.unreadable().is_empty());
    // A face is pinned by the digest of the file it was built from.
    assert_eq!(
        faces.face_digest(0),
        format!("{:x}", Sha256::digest(&alpha))
    );
    // A file that is not a font is named rather than held.
    let faces = Faces::of(vec![face("Alpha"), b"not a font".to_vec()]);
    assert_eq!(faces.names(), ["Alpha"]);
    assert_eq!(
        faces.unreadable(),
        [("font 2".to_owned(), "not a font".to_owned())]
    );
}

#[test]
fn a_set_answers_nothing_for_an_index_it_does_not_hold() {
    // The index is a caller's: a caller that kept one across a set rebuilt without that face is
    // answered nothing rather than taken down.
    let faces = Faces::of(vec![face("Alpha")]);
    assert_eq!(faces.face_digest(1), "");
    assert_eq!(faces.face_digest(usize::MAX), "");
    assert!(
        !faces.face_digest(0).is_empty(),
        "the face it holds is pinned"
    );
}

#[test]
fn a_scanned_directory_holds_its_faces_and_the_crates_after_them() {
    let directory = tempfile::TempDir::new().expect("a directory");
    let alpha = face("Alpha");
    std::fs::write(directory.path().join("alpha.ttf"), alpha.clone()).expect("a face");
    std::fs::write(directory.path().join("notes.txt"), b"not a font").expect("a file");
    // A subdirectory is walked, and a file's extension is compared without regard to case.
    std::fs::create_dir(directory.path().join("deeper")).expect("a directory");
    std::fs::write(
        directory.path().join("deeper").join("beta.OTF"),
        face("Beta"),
    )
    .expect("a face");

    let faces = Faces::from_roots(&[directory.path().to_path_buf()]);
    let names = faces.names();
    assert_eq!(&names[..2], ["Alpha", "Beta"]);
    assert_eq!(&names[2..], Faces::carried().names().as_slice());
    assert!(!faces.cut_short());
    assert!(faces.unreadable().is_empty(), "{:?}", faces.unreadable());
    // The face's bytes are read from its path when its digest is asked for, and answer the same
    // digest the bytes in hand do.
    assert_eq!(
        faces.face_digest(0),
        format!("{:x}", Sha256::digest(&alpha))
    );
}

#[test]
fn a_file_the_scan_cannot_read_is_named_and_the_rest_of_the_directory_still_loads() {
    let directory = tempfile::TempDir::new().expect("a directory");
    std::fs::write(directory.path().join("broken.ttf"), b"not a font").expect("a file");
    std::fs::write(directory.path().join("alpha.ttf"), face("Alpha")).expect("a face");

    let faces = Faces::from_roots(&[directory.path().to_path_buf()]);
    assert_eq!(
        faces.unreadable(),
        [("broken.ttf".to_owned(), "not a font".to_owned())]
    );
    assert_eq!(faces.names().first().map(String::as_str), Some("Alpha"));
}

#[test]
fn a_face_the_document_carries_outranks_the_sets_own() {
    let faces = Faces::of(vec![face("Alpha")]);
    let carried = document_engine::test_support::with_document(
        &faces,
        vec![Embedded {
            family: "Calibri".to_owned(),
            bold: true,
            italic: false,
            bytes: face("Something Else"),
        }],
    );
    // The document's own statement of the family is the name the face is held under, and it comes
    // first: it outranks everything the set already held.
    assert_eq!(carried.names(), ["Calibri", "Alpha"]);
    assert_ne!(carried.digest(), faces.digest());
}
