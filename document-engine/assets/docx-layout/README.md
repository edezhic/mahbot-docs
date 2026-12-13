# The Word layout data

The tables the Word port measures text with, and the records that state where their numbers come
from and what moved. They are this project's own measurement of the freely licensed font programs
`sources.json` names, cut to what a created Word document can reach: they are not the pinned `docx`
package's tables. The probes beside them are hand-written scripts that report what a created
document reaches.

## What the numbers are

Every width and every line metric here is read from a font program's own tables by the instrument in
`document-engine/dev/measure/`, through the crate's own parser
(`document_engine::test_support::measure`), so the data is reproducible with nothing but `cargo` and
the repository. `sources.json` states each program's version, digest and licence — the SIL Open Font
License for most, and the Bitstream Vera licence for DejaVu Sans — so no number here rests on a
program whose terms are unstated; the digest is part of the record because a different release of the
same face need not state the same advances. `dev/measure/fonts/` holds the two Liberation Serif
weights the core table and the line metrics are measured from — the open program metric-compatible
with Times New Roman, the family a created document is measured in — `assets/fonts/` and
`assets/NotoSans-Regular.ttf` hold the carried programs the fallback table is measured from, and the
East Asian fallback's program is fetched to a cache and never ships. The licence position is
settled by that: the tables state measurements of open programs, and no number in them is taken from
another vendor's application or its fonts.

## The command that reproduces it

`sources.json` states it under `command`. It measures every program and rewrites the four tables and
`sources.json` beside them, with two-space indentation and a trailing newline. The East Asian program
is the one input the repository does not carry: it is fetched by digest to
`~/.cache/document-engine/measure/` by `document-engine/dev/measure/fetch-cjk.sh`, which takes the
URL, size, digest and path from `sources.json`, and the command refuses without it. The instrument's
ordinary test recomputes the tables it can measure and compares them with what is committed, so the
data cannot drift from the programs it names; without the fetched program in the cache it checks the
three tables that need no fetch and says which of the four and of `sources.json` it did not.

## What a created document reaches

A created document's runs name no face of their own, so the tables hold only what such a document can
reach:

- one Latin face in two weights over the core ranges — the widths a run of text is measured with, and
  the line height and descent a line of it is given — with a core-range character that face draws no
  glyph for measured in the first carried program that does, which is also the face a line holding it
  is as tall as, and one none of them draws stated as no width at all;
- the characters the core ranges do not cover, each measured in the carried face that draws it, in the
  weight the renderer draws that face in. A carried face has one weight, and the renderer draws bold
  from the regular with unchanged advances, so both classes of the supplementary table state the same
  numbers;
- the joined forms of the Arabic letters, which is what a joined run is measured narrower than the sum
  of its isolated letters by;
- the East Asian fallback's line metrics, which is the one face a created document's East Asian
  characters are measured in.

## Files

### `widths.json`

Read by the layout port's measurer (`document-engine/src/writing/docx/layout/text.rs`), which embeds
it.

| Field | Shape |
| --- | --- |
| `ranges` | the five code point ranges the core table covers — U+0020–U+007E, U+00A0–U+02FF, U+0370–U+04FF, U+1E00–U+1EFF and U+2000–U+22FF |
| `faces` | one face: `{name, line_height, descent, regular, bold, fonts}` |
| `fallback_fonts` | the faces a core-range character the face cannot draw is measured in, each `{name, ascent, descent, gap}` |

A width is two base-64 digits, whole thousandths of an em, one token per code point of the ranges in
range order, one string per weight; `!` states no width and `*` with two digits repeats the width
before it that many times. There is no `=` or `~` token: a width is either stated or absent, and an
absent one stops the layout rather than standing for another character's width. The face is named for
the family a created document is measured in, and its `line_height` and `descent` are thousandths of
an em; both come from the measuring program, which is why they are not whole numbers. A width the
face does not state is the first carried program's that does — Noto Sans Math, then DejaVu Sans, then
Noto Sans — so the table's numbers are its own face's except where that face has no glyph, and
`fonts` names that program for every such code point, an index into `fallback_fonts` (`!` where the
face draws the character itself). A fallback face's `ascent`, `descent` and `gap` are its own `hhea`
metrics in thousandths of an em, so a line holding a character drawn in that face is as tall as
ascent + gap + descent.

### `more_widths.json`

Read by the layout port's measurer (`document-engine/src/writing/docx/layout/text.rs`).

| Field | Shape |
| --- | --- |
| `ranges` | the code point ranges the supplementary table covers |
| `faces` | one face: `{name, classes}`, `classes` holding `regular` and `bold` |
| `fallback_fonts` | the faces a supplementary character is drawn in, each `{name, ascent, descent, gap}` |

A class holds `{widths, fonts}`: three base-64 digits per code point, tenths of a thousandth of an
em, and one digit per code point naming the fallback face that measured it — an index into
`fallback_fonts`. Every code point of the ranges states both, because a code point no carried face
draws is not in the table at all. A fallback face's `ascent`, `descent` and `gap` are its own `hhea`
metrics in thousandths of an em, so a line holding a character drawn in another face is as tall as
ascent + gap + descent.

### `arabic_widths.json`

Read by the layout port's measurer (`document-engine/src/writing/docx/layout/text.rs`).

| Field | Shape |
| --- | --- |
| `letters` | the Arabic letters the table is for |
| `lam_alefs` | the four lam-alef ligature letters |
| `faces` | one face: `{name, regular, bold}` |

The table states four numbers per letter — isolated, final, initial and medial, in that order — the
two joinings of each lam-alef, and the tatweel. They are three base-64 digits each,
tenths of a thousandth of an em. `bold` repeats `regular`'s numbers, because the measuring program has
no bold member and the renderer draws bold from the regular with unchanged advances.

### `east_asian.json`

Read by the layout port's measurer (`document-engine/src/writing/docx/layout/text.rs`).

| Field | Shape |
| --- | --- |
| `faces` | one face: `{name, lineHeight, descent, monospaced}` |

The face is named for the family the layout measures a created document's East Asian characters in;
`lineHeight` and `descent` are the measuring program's own line metrics in thousandths of an em, and
`monospaced` states that its characters are an em or half an em wide rather than a measured width.
A created document's runs name no East Asian face, so this is the face their East Asian text is
measured in.

### `constants.json`, `modules.json` and `unicode.json`

These three are still derived from the npm package `docx` **9.12.0** — the version the retired kit
pinned — and ship under the package's own `LICENSE` beside them, which `sources.json`'s `package`
field records.

`constants.json` is read by the layout port's `constants` module
(`document-engine/src/writing/docx/layout/constants.rs`). It is an object keyed by constant name,
each `{value, quantity, unit}`: the number, what it counts and its unit. It holds exactly the seven
constants the port reads — `PASSES`, `TAB_STOP`, `TOLERANCE`, `EIGHTHS_PER_POINT`,
`FIFTIETHS_OF_A_PERCENT`, `WORD_2007_MODE` and `WORD_2010_MODE` — and nothing else: a constant nothing
reads has no place in the data, and `document-engine/tests/vocabulary.rs` fails if the data states a
name no source reads or a source reads a name the data does not state. Which module of the package
states a constant is the package's own business, so the data does not carry it. The bundler's
`$1`/`$2` aliases are folded into one name, and so are two names the package gives one quantity: its
four `36`s for the distance between automatic tab stops are stated once, as `TAB_STOP`. The scan
reads `quantity` and `unit`: a numeral that coincides with a vocabulary bound **of another quantity in
another unit** is not a restatement of it, and one that names the same quantity in the same unit is.
(The scan's own exemptions state their quantity the same way, as a field rather than as prose, so a
rewording cannot pass the rule.)

`unicode.json` is read by the layout port's line-break rules
(`document-engine/src/writing/docx/layout/breaks.rs`): `marks` — the code points of `\p{M}`, a mark
that belongs to the character before it — `east_asian` — the code points of the reference's
`EAST_ASIAN` class — and `hangul` — those of its `HANGUL` class. The three regular expressions the
reference evaluates are enumerated here rather than restated in Rust, so the port cannot drift from
the expression the pinned library runs.

`modules.json` is read by `document-engine/tests/docx_layout_modules.rs`, which walks it against the
disposition table in `document-engine/src/writing/docx/layout/disposition.rs` in both directions. It
states the package and its version, the 30 `src/…` paths the bundle's region markers name in bundle
order, and the 7 `\0@oxc-project+runtime@…` helper markers as the bundle spells them.

### `sources.json` and `moves.json`

The two records that ship with the data, neither of them data the layout reads.

`sources.json` states what the data is and the one command that reproduces it, each measuring program
with its role, family, weight, version, digest, licence and notice file, its path and its origin (and,
for the fetched program, its URL, size and cache path); each table's convention and its counts of code
points, numbers and measurements by face; the vertical rule; and the three files still
derived from the package with the licence they ship under. A table's `numbers` is how many widths one
string of it states, and `measured` is how many of those numbers each program measured, counted once
each, so a table's `measured` counts sum to its `numbers`.

`moves.json` states what moved when the tables became this project's own measurement, group by group:
the code point ranges under `moved`, `takes_no_room` and `stopped`, samples of the numbers the retired
package answered (`was`), and the corpus document that witnesses the group. Those ranges, those retired
numbers and that document are what nothing else can state — every current number is the tables' — so
`document-engine/tests/docx_layout.rs` holds each range's code points to the rule and each moved
sample's `was` against the table's number, instead of the record restating it. A `was` of `null` is a
code point the retired table stated no width for; only a `moved` sample may state it, and a `stopped`
or `takes_no_room` sample states a number. A width is in thousandths of an em, with the tenth where
the table states tenths; a sample states the regular weight's number unless it names `weight: bold`,
which is how a move the bold class alone carries is stated. A group whose move was a line metric rather
than a width states it under `moved_metrics`. A `stopped` block with code points states the reason they
stop, so the account of what moved is complete. `moved` is the move of the regular advance, whether it
moved from one number to another or from no stated number to one: a code point whose two weights both
moved is in the ranges, and its bold number is the table's alone.

The oracle's `tests/moves.rs` holds each group's witness to the outside opinion. The document a group
names carries, in its body, one code point per distinct set of advances the group states: two code
points a table gives the same advances are one witness for the group's numbers and carrying both would
say nothing more about them, and the corpus derives the set from the record and the tables rather than
restating it here. What the check proves is that the body carries the code points; whether the layout
applies each number is the table's own rule. The core and supplementary width tables apply the number
they state to the code point the witness carries. The Arabic letters are measured as joined forms, so the
layout applies whichever of a letter's four forms its neighbours give it: the Arabic table's key is all
four forms and the witness carries the letter rather than one of them, so three of its four numbers
are carried but not applied by that occurrence. The same limit applies to the Arabic letters of
`more_widths.json`, which are measured as joined forms too. A move only the bold class carries is
reached on a table's header row and nowhere else, so the witness states it there and the test reads it
from there. The reference's own page count must equal the engine's, and the page it put each heading
on must be the page the engine's contents entry names. The reasons the two disagree on a document live
in `../../dev/oracle/record/declared-moves.json`.

What that opinion cannot hold is a modestly wrong advance: a witness's script characters sit inside a
paragraph of Latin prose and are a small part of its width, so a page count catches a pagination
difference rather than an advance, and the numbers themselves are held to the committed tables by
`tests/docx_layout.rs`. The East Asian group is the other limit: its move is a line metric and the group
has no moved code point, so what its witness is judged on is the page count, beside the test's check
that its body carries a character the East Asian width rules measure — a wide form or a half-width one.
The reference substitutes its own East Asian face on this machine, so its line height is not the moved
metric's and the page count is not an exact outside opinion.

A witness is a paragraph, not a page of solid script: the engine's renderer resolves a face for every
character no carried face draws, which costs it a fraction of a second per character, so a document
that filled pages with one script would cost the record minutes a page.

### `probes/`

Scripts that report what a created document reaches, each named by the disposition table rows whose
gap it backs. They are hand-written documentation, not part of a run — bun retired with the kit and
the package is not installed — and the layout reads none of them, so they are not part of the data's
identity.

## The vertical rule

`sources.json` states it under `vertical`, with which of the data's metrics are the program's own and
which are rounded.

## A character no table states

A nonspacing mark and a default ignorable take no room before any table is consulted — the direction
controls, the joiners, the deprecated formatting characters and the variation selectors among them, so
a document holding one gains no gap and does not stop the layout. The tables answer next, and then two
rules: an East Asian wide form is an em and a half-width form half an em. A tab moves to the next tab
stop and a line break in a run's text is shown as a space, as Word shows it. A character none of these
answers is not given an average width: the layout stops, and the page count and the contents numbers
are left blank rather than filled in with a wrong number. `takes_no_room` in
`document-engine/src/font/unicode.rs` is the one statement of the no-room rule.

## Licence

`LICENSE` is the pinned package's own licence, copied verbatim, and it covers the three files still
derived from that package: `constants.json`, `modules.json` and `unicode.json`. The same library
writes the parts captured in `../docx-create/`, which carry the same licence as their own `NOTICE`
beside them.

The width tables are not that package's data and are not under its licence: they are measurements of
the programs `sources.json` records, each with the licence and notice file its record names — the SIL
Open Font License 1.1 for the Liberation Serif, Noto Sans and Noto Sans Math programs
(`assets/fonts/NotoSans-LICENSE.txt` and `assets/fonts/NotoSansMath-LICENSE.txt`), and the Bitstream
Vera Fonts Copyright, with the Arev glyphs in the public domain, for DejaVu Sans
(`assets/fonts/DejaVu-LICENSE.txt`). Ten of the thirteen programs are the crate's own carried faces,
which ship and draw, and their notices ship beside them. The two Liberation Serif weights and the
fetched program are instruments rather than drawing faces, so they stay outside the package: the
record names their licence and no notice file, because no notice of theirs travels with it.

