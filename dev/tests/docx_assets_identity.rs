//! Every shipped asset file is either covered by the crate identity or is documentation: a licence
//! notice or the layout's probes. Every asset directory and top-level asset file is covered
//! automatically, and a directory with no notice list fails the checks rather than shipping
//! uncovered.
use crate::engine::Reader as _;
use crate::notices::{Entry, classify, entries, entry_name, files, is_documentation, relative};
use std::path::Path;

#[test]
fn the_crate_identity_covers_every_asset_file() {
    let identity = crate::engines::CrateReader.identity();
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut directories = 0;
    for path in entries(&assets) {
        let entry = entry_name(&path);
        match classify(&entry, path.is_dir()) {
            Entry::Directory(_) => {
                directories += 1;
                let found = files(&path);
                assert!(
                    !found.is_empty(),
                    "assets/{entry} holds the assets it names"
                );
                let mut data = 0;
                for file in found {
                    let relative = relative(&path, &file);
                    if is_documentation(&entry, &relative) {
                        continue;
                    }
                    data += 1;
                    let key = format!("{entry}:{relative}");
                    assert!(
                        identity.components.contains_key(&key),
                        "the crate's identity does not cover `{key}`"
                    );
                }
                assert!(
                    data > 0,
                    "assets/{entry} holds data the crate's identity covers"
                );
            }
            Entry::Notice => {}
            Entry::Data => {
                let key = format!("assets:{entry}");
                assert!(
                    identity.components.contains_key(&key),
                    "the crate's identity does not cover `{key}`"
                );
            }
        }
    }
    assert!(directories > 0, "the crate ships asset directories");
}

#[test]
fn the_crate_identity_leaves_the_notices_and_probes_out() {
    let identity = crate::engines::CrateReader.identity();
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    for path in entries(&assets) {
        let entry = entry_name(&path);
        match classify(&entry, path.is_dir()) {
            Entry::Directory(listed) => {
                for notice in listed {
                    let key = format!("{entry}:{notice}");
                    assert!(
                        !identity.components.contains_key(&key),
                        "a notice is not data the crate reads: `{key}`"
                    );
                }
            }
            Entry::Notice => {
                assert!(
                    !identity.components.contains_key(&format!("assets:{entry}")),
                    "a notice is not data the crate reads: `assets/{entry}`"
                );
            }
            Entry::Data => {}
        }
    }
    assert!(
        !identity
            .components
            .keys()
            .any(|key| key.starts_with("docx-layout:probes/")),
        "a probe is documentation, not data the layout reads"
    );
}
