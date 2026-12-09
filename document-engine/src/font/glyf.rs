//! `glyf`, `loca`, `hmtx` and `maxp`: a TrueType face's outlines and metrics.
//!
//! `loca` states where each glyph's bytes start in `glyf` — `maxp`'s glyph count plus one offsets,
//! each a `u16` doubled or a `u32` as stated — so a glyph's outline is a slice of `glyf` and a glyph
//! with no outline is an empty one. `hmtx` states an advance and a left side bearing for each of the
//! first `numberOfHMetrics` glyphs and a bearing alone for the rest, whose advance repeats the last
//! one stated. Both are read for every glyph at once: a face is asked for a glyph's metrics far more
//! often than it is parsed, and a table that ends early answers zeros for the glyphs it does not
//! describe rather than failing the face.
//!
//! A composite glyph is an outline made of other glyphs, each named by id and placed by its own
//! record. The records are walked, never followed: [`components`] reads one glyph's records, and
//! [`within_depth`] walks the chain they make with its own stack, because a glyph that names itself
//! — or a ring of them — is exactly the input this layer exists to survive, and a recursive walk
//! would take the process down instead of answering.

use super::tables::{i16_at, u16_at, u32_at};

/// One glyph's advance and left side bearing, in font units.
#[derive(Clone, Copy)]
pub(super) struct Metric {
    pub(super) advance: u16,
    pub(super) lsb: i16,
}

/// One component a composite glyph names, and where its glyph id sits in the glyph's bytes.
#[derive(Clone, Copy)]
pub(crate) struct Component {
    pub(crate) glyph: u16,
    pub(crate) at: usize,
}

/// One `hmtx` entry, and one 32-bit word.
const WORD: usize = 4;
/// A glyph record's header: its contour count and the box it states for the glyph, which a composite
/// states beside the component records that follow.
const HEADER: usize = 10;
/// `ARG_1_AND_2_ARE_WORDS`: the component's arguments are two `i16`s rather than two `i8`s.
const ARGUMENTS_ARE_WORDS: u16 = 0x0001;
/// `WE_HAVE_A_SCALE`: one `F2Dot14` scale follows the arguments.
const HAVE_A_SCALE: u16 = 0x0008;
/// `MORE_COMPONENTS`: another component record follows this one.
const MORE_COMPONENTS: u16 = 0x0020;
/// `WE_HAVE_AN_X_AND_Y_SCALE`: two `F2Dot14` scales follow the arguments.
const HAVE_X_AND_Y_SCALE: u16 = 0x0040;
/// `WE_HAVE_A_TWO_BY_TWO`: four `F2Dot14` values follow the arguments.
const HAVE_TWO_BY_TWO: u16 = 0x0080;

/// Every glyph's `hmtx` entry. Past `number_of_h_metrics` the advance repeats the last one stated and
/// only the left side bearing is stated, one after another.
pub(super) fn metrics(hmtx: &[u8], num_glyphs: u16, number_of_h_metrics: u16) -> Vec<Metric> {
    let stated = usize::from(number_of_h_metrics);
    let last = stated.saturating_sub(1);
    let mut metrics = Vec::with_capacity(usize::from(num_glyphs));
    for glyph in 0..num_glyphs {
        let index = usize::from(glyph);
        let (advance, lsb) = if index < stated {
            let at = index * WORD;
            (
                u16_at(hmtx, at).unwrap_or(0),
                i16_at(hmtx, at.saturating_add(2)).unwrap_or(0),
            )
        } else {
            let at = stated
                .saturating_mul(WORD)
                .saturating_add(index.saturating_sub(stated) * 2);
            (
                u16_at(hmtx, last.saturating_mul(WORD)).unwrap_or(0),
                i16_at(hmtx, at).unwrap_or(0),
            )
        };
        metrics.push(Metric { advance, lsb });
    }
    metrics
}

/// Every glyph's start in `glyf`, short offsets doubled and long ones taken as they are.
pub(super) fn locations(loca: &[u8], num_glyphs: u16, long: bool) -> Vec<u32> {
    let mut locations = Vec::with_capacity(usize::from(num_glyphs) + 1);
    for index in 0..=usize::from(num_glyphs) {
        let at = if long { index * WORD } else { index * 2 };
        let offset = if long {
            u32_at(loca, at).unwrap_or(0)
        } else {
            u32::from(u16_at(loca, at).unwrap_or(0)) * 2
        };
        locations.push(offset);
    }
    locations
}

/// The glyph's bytes in `glyf`, empty when `loca` gives it none.
pub(super) fn outline<'a>(glyf: &'a [u8], locations: &[u32], glyph: u16) -> &'a [u8] {
    let index = usize::from(glyph);
    let (Some(&start), Some(&end)) = (locations.get(index), locations.get(index + 1)) else {
        return &[];
    };
    let start = usize::try_from(start).unwrap_or(usize::MAX);
    let end = usize::try_from(end).unwrap_or(0);
    glyf.get(start..end).unwrap_or(&[])
}

/// Whether a glyph's data is a composite rather than an outline.
pub(super) fn is_composite(data: &[u8]) -> bool {
    i16_at(data, 0).is_some_and(|contours| contours < 0)
}

/// The box a glyph's record states — `xMin`, `yMin`, `xMax`, `yMax` — or `None` for a glyph the face
/// states no record for. The format states the box of the outline's control points: it contains the
/// glyph, and may be looser than the ink the glyph draws. A face whose box is narrower than its own
/// outline is malformed, and the face the crate carries states such a box for a few glyphs, so this
/// answers the reach a face states rather than the ink it draws. A composite states its box beside
/// its components, so the components are never followed to answer it.
pub(super) fn bounds(data: &[u8]) -> Option<[i16; 4]> {
    if data.len() < HEADER {
        return None;
    }
    Some([
        i16_at(data, 2)?,
        i16_at(data, 4)?,
        i16_at(data, 6)?,
        i16_at(data, 8)?,
    ])
}

/// The component records a composite glyph names, in the order it names them.
pub(super) fn components(data: &[u8]) -> Vec<Component> {
    let mut components = Vec::new();
    let mut at = HEADER;
    while let (Some(flags), Some(glyph)) = (u16_at(data, at), u16_at(data, at.saturating_add(2))) {
        components.push(Component {
            glyph,
            at: at.saturating_add(2),
        });
        at = at.saturating_add(4);
        at = at.saturating_add(if flags & ARGUMENTS_ARE_WORDS == 0 {
            2
        } else {
            4
        });
        at = at.saturating_add(if flags & HAVE_A_SCALE != 0 {
            2
        } else if flags & HAVE_X_AND_Y_SCALE != 0 {
            4
        } else if flags & HAVE_TWO_BY_TWO != 0 {
            8
        } else {
            0
        });
        if flags & MORE_COMPONENTS == 0 {
            break;
        }
    }
    components
}

/// Whether every composite glyph's chain of components is at most `max` deep.
///
/// The chain is resolved by relaxation rather than recursion: a glyph that is not composite is zero
/// deep, and a glyph whose components are all resolved is one more than the deepest of them. `max`
/// rounds resolve every chain up to `max` long, so a glyph still unresolved afterwards names a chain
/// past the bound — or a ring — and is refused. A component past the face's own glyph count draws
/// nothing and so adds no depth.
pub(super) fn within_depth(glyf: &[u8], locations: &[u32], glyphs: u16, max: usize) -> bool {
    let count = usize::from(glyphs);
    let named: Vec<Option<Vec<u16>>> = (0..count)
        .map(|index| {
            let glyph = u16::try_from(index).unwrap_or(0);
            let data = outline(glyf, locations, glyph);
            is_composite(data).then(|| {
                components(data)
                    .into_iter()
                    .map(|component| component.glyph)
                    .collect()
            })
        })
        .collect();
    let mut depth: Vec<Option<usize>> = named
        .iter()
        .map(|names| names.is_none().then_some(0))
        .collect();
    for _ in 0..max {
        let mut resolved = false;
        for index in 0..count {
            if depth.get(index).is_some_and(Option::is_some) {
                continue;
            }
            let Some(parts) = named.get(index).and_then(Option::as_ref) else {
                continue;
            };
            let mut deepest = 0;
            let mut known = true;
            for &component in parts {
                match depth.get(usize::from(component)) {
                    None => {}
                    Some(Some(component_depth)) => deepest = deepest.max(*component_depth),
                    Some(None) => {
                        known = false;
                        break;
                    }
                }
            }
            if known {
                if let Some(slot) = depth.get_mut(index) {
                    *slot = Some(deepest + 1);
                }
                resolved = true;
            }
        }
        if !resolved {
            break;
        }
    }
    depth.iter().all(Option::is_some)
}
