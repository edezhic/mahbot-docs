//! The layout's numeric constants, read from `assets/docx-layout/constants.json`.
//!
//! Every constant is stated once there, with the quantity it counts and its unit, so the
//! layout-data check can tell a constant that duplicates a vocabulary bound from one that merely
//! spells the same numeral in another quantity. The data is derived from the pinned npm `docx`
//! package's bundle; a constant the crate needs and the data does not state is a defect in that
//! derivation, which is why [`value`] answers `None` rather than a made-up number.

use std::sync::LazyLock;

use serde_json::Value;

static CONSTANTS: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../../assets/docx-layout/constants.json"
    ))
    .expect("assets/docx-layout/constants.json states the layout constants")
});

/// A constant's value, by the name the data states it under.
pub(super) fn value(name: &str) -> Option<f64> {
    CONSTANTS.get(name)?.get("value")?.as_f64()
}
