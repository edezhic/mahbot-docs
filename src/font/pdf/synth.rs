//! The program a composite font is drawn with when its face is chosen one character at a time.
//!
//! A PDF renderer asks a resolver once per font and draws every code of that font with the one
//! program it answered. A code the file's own map cannot take to a glyph of that program falls back
//! to the code's own glyph number, whatever form the program is in, so [`program`] states the face's
//! own outline at each index this pass owns and nothing at every other index: a code this pass does
//! not own draws nothing, and so does a code the file's map states no character for.
//!
//! One rule therefore holds for every form of face — a `glyf` face's records are copied with each
//! composite's component ids rewritten, a CFF face's charstrings are copied by [`Cff::subset`] — and
//! the program never states a character map: the index a code falls back to is the renderer's own,
//! so nothing in the program has to agree with the file's map about it, and the picture cannot
//! depend on whether the face keeps its outlines one way or another.
//!
//! [`Cff::subset`]: super::super::Cff::subset

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap};

use super::super::{Face, Glyph};
use crate::font::sfnt;

/// Why a program cannot be built for a face's glyphs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Program {
    /// The program would state more glyphs than the page's own bound leaves.
    BeyondBound,
    /// The face's own outlines cannot be stated in the program's format: a glyph count or an offset
    /// past the field that states it.
    Unstatable,
}

/// The program that draws the characters `owned` states and nothing for any other code, and how many
/// glyphs it states.
///
/// `owned` is, for each index this pass draws a statement at, the glyph of the pass's face that
/// draws it; the missing glyph — zero — is the face's own box where it states one, and the engine's
/// box where the face states no missing glyph of its own, at the advance the face gives it. `reach`
/// is one past the highest index any code of the page falls back to — silent codes included, whose
/// index the survey still reads — which is where a composite's components start: every code's index
/// is below it, so no code can reach a component, and an index below it that this pass owns nothing
/// at states no glyph and draws nothing. [`Program::BeyondBound`] when the program would state more
/// glyphs than `glyphs` allows, and [`Program::Unstatable`] when the face's own tables do not fit the
/// fields the program states them in.
pub(super) fn program(
    face: &Face,
    owned: &BTreeMap<u16, u16>,
    reach: usize,
    glyphs: usize,
) -> Result<(Vec<u8>, usize), Program> {
    // The plan builds a program only for a font it owns a glyph of; a program for none states none.
    let Some(&last) = owned.keys().next_back() else {
        return Ok((Vec::new(), 0));
    };
    let reach = reach.max(usize::from(last) + 1);
    if reach > glyphs {
        return Err(Program::BeyondBound);
    }
    let mut order: Vec<Glyph> = vec![Glyph::Face(Face::NO_GLYPH); reach];
    // Where the program states each of the face's own glyphs, so that a composite's components are
    // named by the index they are carried at.
    let mut cids: HashMap<u16, u16> = HashMap::new();
    for (&at, &glyph) in owned {
        order[usize::from(at)] = match glyph {
            // A character no face drew is the box the engine draws where the face states no box of
            // its own, at the advance the face gives its missing glyph.
            0 if !face.has_outline(0) => Glyph::Box(face.advance(0)),
            _ => Glyph::Face(glyph),
        };
        if glyph != Face::NO_GLYPH {
            cids.entry(glyph).or_insert(at);
        }
    }
    // A composite names its components by glyph id, so each component joins the program behind the
    // glyphs the characters named, where no code reaches it; the walk continues because a component
    // may be composite itself.
    let mut next = 0;
    while next < order.len() {
        if let Glyph::Face(glyph) = order[next]
            && glyph != Face::NO_GLYPH
            && face.is_composite(glyph)
        {
            for component in face.components(glyph) {
                if let Entry::Vacant(entry) = cids.entry(component.glyph) {
                    // A component is a glyph the program states as well, and the page's bound counts
                    // it: a composite naming a great many components is not one glyph of work.
                    if order.len() >= glyphs {
                        return Err(Program::BeyondBound);
                    }
                    let cid = u16::try_from(order.len()).map_err(|_| Program::Unstatable)?;
                    order.push(Glyph::Face(component.glyph));
                    entry.insert(cid);
                }
            }
        }
        next += 1;
    }
    // The program states its glyph count in a `u16`: a set that does not fit is refused rather than
    // clamped.
    let stated = order.len();
    let count = u16::try_from(stated).map_err(|_| Program::Unstatable)?;
    let bytes = match face.cff() {
        Some(cff) => sfnt::cff(
            face,
            &order,
            count,
            cff.subset_nameless(&order, face.units_per_em())
                .ok_or(Program::Unstatable)?,
        )
        .ok_or(Program::Unstatable)?,
        None => sfnt::truetype(face, &order, count, &cids, false).ok_or(Program::Unstatable)?,
    };
    Ok((bytes, stated))
}

#[cfg(test)]
mod tests {
    use super::{Program, program};
    use crate::font::Face;
    use crate::test_support::font::{Builder, SQUARE_OUTLINE, composite};
    use std::collections::BTreeMap;

    /// More room than any program can state: the test is not about the page's bound.
    const ROOM: usize = usize::MAX;

    /// A face drawing `A` and `B`, with the outlines of a `glyf` face or a CFF one.
    fn face(cff: bool) -> Face {
        let builder = Builder::new("Synth")
            .glyph(1, 250, &[])
            .map(' ', 1)
            .glyph(2, 500, &SQUARE_OUTLINE)
            .map('A', 2)
            .glyph(3, 600, &SQUARE_OUTLINE)
            .map('B', 3);
        let bytes = if cff {
            builder.build_cff()
        } else {
            builder.build()
        };
        Face::parse(bytes.into(), 0).expect("the fixture parses")
    }

    #[test]
    fn a_program_draws_the_glyphs_it_owns_and_nothing_for_the_others() {
        // A code the pass does not own falls back to its own glyph number, so the program must state
        // nothing there. This is the whole rule, and it is the same for a `glyf` face and a CFF one:
        // the program states no character map, and the renderer never looks for a character in it.
        for cff in [false, true] {
            let face = face(cff);
            let (program, stated) =
                program(&face, &BTreeMap::from([(2, 2)]), 3, ROOM).expect("the face carries it");
            assert_eq!(stated, 3, "the index the character sits at, and no more");
            let parsed = Face::parse(program.into(), 0).expect("the program is a font");
            assert_eq!(
                parsed.glyph('A'),
                None,
                "the program states no character map"
            );
            assert_ne!(
                parsed.glyph_data(2).len(),
                0,
                "the owned index draws the outline"
            );
            assert_eq!(
                parsed.advance(2),
                500,
                "with the face's own advance for the character"
            );
            for index in [0_u16, 1, 3, 4] {
                assert_eq!(
                    parsed.glyph_data(index).len(),
                    0,
                    "the index at {index} draws nothing"
                );
            }
        }
    }

    #[test]
    fn the_missing_glyph_is_the_faces_own_or_the_engines_box_where_it_states_none() {
        // A face whose missing glyph carries an outline draws it at the index; a face that states no
        // missing glyph with an outline is given the engine's box in its place, at the advance the
        // face gives its missing glyph — for a `glyf` face and a CFF one alike.
        for cff in [false, true] {
            for (outline, engine) in [(&SQUARE_OUTLINE[..], false), (&[][..], true)] {
                let builder = Builder::new("Synth")
                    .glyph(0, 600, outline)
                    .glyph(2, 500, &SQUARE_OUTLINE)
                    .map('A', 2);
                let bytes = if cff {
                    builder.build_cff()
                } else {
                    builder.build()
                };
                let face = Face::parse(bytes.into(), 0).expect("the fixture parses");
                let owned = BTreeMap::from([(1, 0)]);
                let (program, _) = program(&face, &owned, 2, ROOM).expect("the face carries it");
                let built = Face::parse(program.into(), 0).expect("the program is a font");
                assert!(!built.glyph_data(1).is_empty(), "the index draws a box");
                assert_eq!(
                    built.glyph_data(1) == face.glyph_data(0),
                    !engine,
                    "the outline is the face's own where it states one, and the engine's where not"
                );
                assert_eq!(built.advance(1), 600, "at the missing glyph's advance");
                if engine && !cff {
                    let [outer, _] =
                        crate::font::box_ring(face.units_per_em(), 600).expect("a box fits");
                    let expected = outer.map(|value| i16::try_from(value).expect("a coordinate"));
                    assert_eq!(
                        built.glyph_box(1),
                        Some(expected),
                        "the `glyf` record's bounds are the box's own"
                    );
                }
            }
        }
    }

    #[test]
    fn a_character_the_face_draws_nothing_for_draws_nothing_at_its_index() {
        // A face places a default ignorable and states no outline for it, so the plan may own one the
        // face cannot draw. Its index must draw nothing rather than whatever the program states
        // elsewhere.
        let face = face(false);
        // The space is mapped to a glyph the face states no outline for, so the plan may own it and
        // the face draws nothing for it.
        let owned = BTreeMap::from([(1, Face::NO_GLYPH), (3, 2)]);
        let (program, stated) = program(&face, &owned, 4, ROOM).expect("the face carries them");
        assert_eq!(stated, 4, "up to the last index it owns");
        let parsed = Face::parse(program.into(), 0).expect("the program is a font");
        assert_eq!(
            parsed.glyph_data(1).len(),
            0,
            "the character with no outline draws nothing at its own index"
        );
        assert_eq!(parsed.advance(1), 0, "and states no advance");
        assert_eq!(
            parsed.advance(3),
            500,
            "the character beside it keeps its own"
        );
    }

    #[test]
    fn a_pass_past_the_glyph_bound_is_refused() {
        // The program states one glyph per index it reaches, and a glyph count is a `u16`: an index
        // at the field's end has no program, which the caller names rather than drawing a shifted
        // page.
        let face = face(false);
        assert_eq!(
            program(
                &face,
                &BTreeMap::from([(u16::MAX, 2)]),
                usize::from(u16::MAX) + 1,
                ROOM
            ),
            Err(Program::Unstatable),
            "an index the count cannot state is refused"
        );
    }

    #[test]
    fn a_program_states_a_composites_components_and_the_bound_counts_them() {
        // A composite names its components by id, so the program carries them behind the glyphs the
        // characters named: a page's glyph bound has to count them, or one glyph of charge would buy
        // a program stating as many glyphs as the face holds.
        let face = composite_face();
        let owned = BTreeMap::from([(1, 4)]);
        let (bytes, stated) = program(&face, &owned, 2, ROOM).expect("the face carries it");
        assert_eq!(
            stated, 4,
            "the index the character sits at and its two components"
        );
        let parsed = Face::parse(bytes.into(), 0).expect("the program is a font");
        assert!(
            parsed.is_composite(1),
            "the character's own index states the composite"
        );
        assert!(
            !parsed.is_composite(2) && !parsed.is_composite(3),
            "and the components follow it as plain outlines"
        );
        assert_eq!(
            program(&face, &owned, 2, 3),
            Err(Program::BeyondBound),
            "a page with room for the character alone is refused, not drawn shifted"
        );
    }

    #[test]
    fn a_program_carries_a_composites_components_past_every_index_a_code_reaches() {
        // A code the pass owns nothing at still falls back to its own index, so the components start
        // past the last index the font's codes reach — not past the last index the pass owns, which
        // would put a component where a code the answer names draws nothing.
        let face = composite_face();
        let owned = BTreeMap::from([(1, 4)]);
        let (bytes, stated) = program(&face, &owned, 6, ROOM).expect("the face carries it");
        assert_eq!(stated, 8, "six indices the page reaches and two components");
        let parsed = Face::parse(bytes.into(), 0).expect("the program is a font");
        for index in [2_u16, 3, 4, 5] {
            assert_eq!(
                parsed.glyph_data(index).len(),
                0,
                "no code reaches a component at {index}"
            );
        }
        assert!(
            !parsed.is_composite(6) && !parsed.is_composite(7),
            "the components sit past every index a code falls back to"
        );
    }

    /// A face whose glyph 4 is the composite of glyphs 2 and 3, drawn by `A`.
    fn composite_face() -> Face {
        Face::parse(
            Builder::new("Synth")
                .glyph(1, 250, &[])
                .map(' ', 1)
                .glyph(2, 500, &SQUARE_OUTLINE)
                .glyph(3, 500, &SQUARE_OUTLINE)
                .glyph(4, 500, &composite(&[2, 3]))
                .map('A', 4)
                .build()
                .into(),
            0,
        )
        .expect("the fixture parses")
    }
}
