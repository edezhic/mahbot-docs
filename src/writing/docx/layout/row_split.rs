//! How a table row fits the room a page leaves, shared by the layout pass and the page view.

/// The highest cut at or below `cut` that crosses no `band` and stays at or above `start`,
/// allowing the page's fit slack. Bands are `(top, bottom)` in the row's own coordinates.
pub(crate) fn clear_cut(mut cut: f64, start: f64, bands: &mut [(f64, f64)]) -> f64 {
    let fit = crate::writing::page::FIT;
    bands.sort_by(|one, two| two.0.total_cmp(&one.0));
    for &(top, bottom) in bands.iter() {
        if top < cut - fit && bottom > cut + fit {
            cut = top;
            if cut <= start + fit {
                return start;
            }
        }
    }
    cut.max(start)
}

/// How a table row may cross a page boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowSplit {
    /// The row may split between its lines.
    Free,
    /// The row may not split and fits a whole page, so it moves whole to the next page.
    KeepWhole,
    /// The row may not split but is taller than the page, so it splits anyway.
    PastPage,
}

/// Classify how a table row of `row_height` points may cross a `body_height`-point page.
pub(crate) fn row_split(cant_split: bool, row_height: f64, body_height: f64) -> RowSplit {
    if !cant_split {
        RowSplit::Free
    } else if row_height <= body_height {
        RowSplit::KeepWhole
    } else {
        RowSplit::PastPage
    }
}
