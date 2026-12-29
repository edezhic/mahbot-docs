//! The page geometry the writing and rendering halves share: the paper sizes and sheet page bounds,
//! the rotation and flip matrix, the coordinate clamp, and whether the page view can place an
//! anchored picture.

use crate::vocabulary::{MarginUnit, vocabulary};

/// The room a measurement may overrun the space it is placed in by and still count as fitting, in
/// points: a measured width and a stated box never agree to the last bit.
pub(crate) const FIT: f64 = 0.001;

/// A 2x2 linear matrix as `[a, b, c, d]`.
pub(crate) type Matrix = [f64; 4];

/// The 2x2 matrix a rotation and flip state, mapping `(x, y)` to `(a x + b y, c x + d y)`.
pub(crate) fn matrix(rotation_deg: f64, flip_h: bool, flip_v: bool) -> Matrix {
    let (sin, cos) = rotation_deg.to_radians().sin_cos();
    let sx = if flip_h { -1.0 } else { 1.0 };
    let sy = if flip_v { -1.0 } else { 1.0 };
    [sx * cos, -sy * sin, sx * sin, sy * cos]
}

/// The bounding box of a rectangle turned and flipped about its own centre.
pub(crate) fn rotated_bounds(
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    rotation_deg: f64,
    flip_h: bool,
    flip_v: bool,
) -> (f64, f64, f64, f64) {
    let [xx, xy, yx, yy] = matrix(rotation_deg, flip_h, flip_v);
    let (centre_x, centre_y) = (x + width / 2.0, y + height / 2.0);
    let mut corners = [
        (-width / 2.0, -height / 2.0),
        (width / 2.0, -height / 2.0),
        (width / 2.0, height / 2.0),
        (-width / 2.0, height / 2.0),
    ]
    .into_iter()
    .map(|(dx, dy)| (centre_x + xx * dx + xy * dy, centre_y + yx * dx + yy * dy));
    let (first_x, first_y) = corners.next().expect("a rectangle has four corners");
    let (mut left, mut top, mut right, mut bottom) = (first_x, first_y, first_x, first_y);
    for (px, py) in corners {
        left = left.min(px);
        top = top.min(py);
        right = right.max(px);
        bottom = bottom.max(py);
    }
    let tidy = |value: f64| (value * 1e9).round() / 1e9;
    (
        tidy(left),
        tidy(top),
        tidy(right - left),
        tidy(bottom - top),
    )
}

/// A named paper size: its name, the spreadsheet `paperSize` code that names it, and its portrait
/// width and height in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Paper {
    pub(crate) name: &'static str,
    pub(crate) code: u32,
    pub(crate) width_pt: f64,
    pub(crate) height_pt: f64,
}

impl Paper {
    /// The paper's width in twips, as Word states it.
    pub(crate) fn width_twips(self) -> f64 {
        super::js_round(self.width_pt * 20.0)
    }

    /// The paper's height in twips, as Word states it.
    pub(crate) fn height_twips(self) -> f64 {
        super::js_round(self.height_pt * 20.0)
    }
}

/// The point dimensions of paper `code`, from the vocabulary's own `page` table.
fn points(code: u32) -> Option<(f64, f64)> {
    let page = &vocabulary().page;
    if page.a4_codes.contains(&code) {
        return Some((page.width_pt, page.height_pt));
    }
    page.sizes
        .iter()
        .find(|(known, _, _)| *known == code)
        .map(|(_, width, height)| (*width, *height))
}

/// Every named paper size, with its code and dimensions in points.
pub(crate) fn papers() -> impl Iterator<Item = Paper> {
    vocabulary()
        .page
        .paper_names
        .iter()
        .filter_map(|(name, code)| {
            let (width_pt, height_pt) = points(*code)?;
            Some(Paper {
                name: name.as_str(),
                code: *code,
                width_pt,
                height_pt,
            })
        })
}

/// The named paper size called `name`, or `None` when the format does not name it.
pub(crate) fn named(name: &str) -> Option<Paper> {
    papers().find(|paper| paper.name == name)
}

/// The point dimensions of paper `code`, or `None` when the vocabulary does not hold it.
pub(crate) fn size_pt(code: u32) -> Option<(f64, f64)> {
    points(code)
}

/// The paper names, comma-separated, as a refusal lists them.
pub(crate) fn names() -> String {
    vocabulary()
        .page
        .paper_names
        .iter()
        .map(|(name, _)| name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The margin units a surface accepts, in the order a refusal lists them.
pub(crate) fn margin_units(sheet: bool) -> impl Iterator<Item = &'static MarginUnit> {
    crate::vocabulary::margin_units()
        .iter()
        .filter(move |unit| !sheet || unit.sheet)
}

/// The margin units a surface accepts, comma-separated, as a refusal lists them.
pub(crate) fn margin_unit_names(sheet: bool) -> String {
    margin_units(sheet)
        .map(|unit| unit.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The margin unit named `name` when the surface accepts it.
pub(crate) fn margin_unit(name: &str, sheet: bool) -> Option<&'static MarginUnit> {
    margin_units(sheet).find(|unit| unit.name == name)
}

/// Whether the orientation `word` names is landscape, when the vocabulary states it.
pub(crate) fn orientation_landscape(word: &str) -> Option<bool> {
    crate::vocabulary::page_orientations()
        .iter()
        .find(|orientation| orientation.word == word)
        .map(|orientation| orientation.landscape)
}

/// The orientation word for a landscape or portrait page.
pub(crate) fn orientation_word(landscape: bool) -> &'static str {
    crate::vocabulary::page_orientations()
        .iter()
        .find(|orientation| orientation.landscape == landscape)
        .map(|orientation| orientation.word.as_str())
        .expect("the rules must state both page orientations")
}

/// The unit a surface takes when a request names none.
pub(crate) fn default_margin_unit(sheet: bool) -> &'static str {
    let defaults = crate::vocabulary::margin_unit_defaults();
    if sheet {
        defaults.sheet.as_str()
    } else {
        defaults.docx.as_str()
    }
}

/// Hold a coordinate to the largest page the engine draws, mapping a non-finite value to zero.
pub(crate) fn held(value: f64) -> f64 {
    let max = vocabulary().render.page_pt_max;
    if value.is_finite() {
        value.clamp(-max, max)
    } else {
        0.0
    }
}

/// Whether the page view cannot place an anchored picture: a note, footer or comment story (a
/// comment is not drawn), or a table cell's flow cannot, so both the answer and the page name it
/// unresolved.
pub(crate) const fn anchor_unresolved(note_or_footer: bool, table_cell: bool) -> bool {
    note_or_footer || table_cell
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_paper_derives_the_twips_word_states() {
        let twips: Vec<(&str, u32, f64, f64)> = papers()
            .map(|paper| {
                (
                    paper.name,
                    paper.code,
                    paper.width_twips(),
                    paper.height_twips(),
                )
            })
            .collect();
        assert_eq!(
            twips,
            [
                ("Letter", 1, 12_240.0, 15_840.0),
                ("Tabloid", 3, 15_840.0, 24_480.0),
                ("Legal", 5, 12_240.0, 20_160.0),
                ("Executive", 7, 10_440.0, 15_120.0),
                ("A3", 8, 16_838.0, 23_811.0),
                ("A4", 9, 11_906.0, 16_838.0),
                ("A5", 11, 8_391.0, 11_906.0),
            ]
        );
    }
}
