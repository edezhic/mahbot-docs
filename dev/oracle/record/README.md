# The record

What LibreOffice shows for every Office document the corpus declares — the writer's products, and the
few the corpus builds directly because no operation can. `../README.md` says
how the record is produced and what the machinery is; this file says how to read what is here.

**This is a captured artefact, not a sample document.** A sample document is an input the writer is
judged on, and the tree commits none: every corpus input is synthesised in code. What is here is
an output an outside producer was judged on, kept so the pages can be rasterised and reviewed later.
Nothing in the engine's build or tests reads it; the oracle's own tests read it to prove it is whole.
The comparison reads this record twice: the Office half judges the engine's own rendered pages
against the pages recorded here — page count, page size, every line's text, position, size and
colour, every picture's box, every painted area with its extent, colour and alpha, every stroked path
with its geometry, width, colour and alpha, the draw order of overlapping elements, whether a page drew text,
and each claimed page's pixel fraction ratcheted against `pixel-fractions.json` — and, for a
workbook, its own computed cell values against the ones recorded here; the PDF half judges the
engine's own PDF output against PDFium (`../compare/README.md`). A workbook the corpus builds is the
exception the entry itself states: it holds no geometry, so its pages are recorded but not compared,
and what the record is for there is the `cells` table.

Reading an entry needs nothing but this directory: no LibreOffice, no network, no build. Reading it
also checks it: the kept PDF must be the one its entry describes — the same object graph, and the
same pages, blank pages and drawn faces — `fonts.conf` must be the one `identity.json` digests and
must name the directories `identity.json` states, and every face a page drew in must be one the
identity states. `../README.md` shows the tree.

## Reading an entry

`document.json` is meant to be read top to bottom.

- `shape` is the digest of the entry's own JSON type skeleton, so a field added or removed is
  refused rather than silently defaulted or ignored.
- `chain` is what produced the document, with `"$previous"` standing for the file the previous
  operation wrote and `"$asset:picture"` for the generated picture. It is path-free, so the entry
  reads the same on any machine.
- `direct` is `true` for a document the corpus builds from a builder's own bytes rather than
  producing with an operation — a formula workbook the writer cannot produce. Its `chain` is empty,
  and its provenance is stated rather than left to be read from an empty list.
- `source.digest` is the canonical content of the document the corpus built — the engine's own
  output for a writer product, the builder's own bytes for a direct document — its parts in sorted
  order, with the two dates the writer stamps left out. If our writer changes, this digest changes
  and the entry is stale: the run fails rather than letting a recorded page stand as if it still
  described today's output.
- `produced.filter` is the export filter, `produced.metadata_excluded` what the digest leaves out,
  and `produced.digest` the digest of the kept file's object graph with the reference's own stamps
  and its font encoding left out (see `../src/canonical.rs` for exactly what, and why).
- `pages.pages` is every page the reference laid the document out into, each with its size in
  points, its lines, its pictures, its filled areas and its stroked paths, and the faces it drew a
  glyph in. Every line states its text, its `runs` — each part with the face that drew it, in reading
  order, whose texts concatenate to the line's text — its `x_pt` and `y_pt`, its `size_pt`, its
  eight-bit `colour`, its `width_pt` and its paint `order`: `x_pt` is the distance from the page's
  left edge to the line's start, `y_pt` the distance from its top edge to the line's baseline, and
  `size_pt` the size the line is drawn at. Every picture states its box the same way and its paint
  `order`.
  Every filled area states its extent, its eight-bit `colour` and `alpha`, and its `order`; every
  stroked path states its segments in page coordinates, its width, colour, alpha and `order`. Lines
  and pictures are in visual order — from the top of the page down, and from the left across — so a
  running header comes first and a footer last, whatever order the content streams draw them in; the
  `order` field carries the paint order the pages show. A run on another baseline is another line,
  which is why a superscript marker stands beside the line it marks. `pages.blank` names every page
  that carries no ink, with the reason it is empty. A page that draws nothing lists no face and no
  line, and a page whose only ink is a running header or footer is not blank. A page the corpus
  declares a chart page carries `kind: "chart"` and its declared `chart_frame` in points; both are
  absent from a page the corpus does not declare.
- `faces.named` is what the document itself asks for, and where it says so. `faces.default` is the
  family the pages were actually drawn in when the document names nothing at all — a created Word
  document names nothing, so this is what the reference laid it out in: its own default when the
  machine has that face, its declared metric-compatible substitute when it does not (which
  `faces.metric_compatible` names the pair for), and whatever it fell back to when even that is
  missing (which `faces.not_metric_compatible` names). A script the default face draws no glyph for
  is drawn in a face the reference falls back to, so a document whose text is in another script than
  Latin is drawn in both: the default stays the family the document asks for, and the face the script
  is drawn in is the fallback beside it.
  `faces.used` is every face the pages drew a glyph in; `faces.metric_compatible` names the ones that
  are a declared metric-compatible substitute for a face the document asks for (the default included
  when it asks for none), and `faces.not_metric_compatible` the ones that are not, each with the
  reason it is there: the reference fell back to it, or it draws its own glyphs in it.
  `faces.without_metric_substitute` names the families the document asks for that
  the record declares no metric-compatible substitute for — Calibri Light is the one the corpus
  reaches — and `measured_in`, the faces their text can have been measured in instead. A produced
  page names the face that drew a run, not the family that asked for it, and one face can serve more
  than one family, so the record states the candidates rather than guessing the assignment.
  `faces.used` and `measured_in` are the names the produced PDF spells (PostScript names); the
  `face` of a named, substitute or fallback entry is a family name. `identity.json`'s
  `fonts.faces` states both spellings for every face a page drew in, with the digest of its file;
  `engine_fonts.faces` states every face the engine's pages drew text in, with the digest of its file.
- `engine_faces` is every face the engine's own pages drew text in, so the identity's engine face
  union can be recomputed from the recorded documents.
- `engine_computed` names the numbers the document prints from the engine's own layout pass rather
  than from the reference. A table of contents' page numbers are ours, not the reference's, so a
  recorded document that looks self-inconsistent about them is showing exactly that and nothing
  more. A `{pages}` token's count is not one of them: the reference recomputes the field when it lays
  the document out, so the count a recorded page shows is the reference's own.
- `not_shown` is what the reference's export leaves out, declared where the corpus writes the
  document (`../src/corpus.rs`) and stated per document rather than per family, because the export
  draws what a printed page would show and nothing else. Its silence about a thing is never a
  mandate about that thing. The declarations with a visible counterpart are held to the pages: a
  recorded line holding a replacement character, and a document holding a contents block, each
  require the matching declaration, and `../tests/record.rs` fails when the two drift.
- `cells` is a workbook's per-cell values, read from a second export of the same document after the
  reference recalculated it (`identity.json`'s `invocation.recalculation` states the mode, and the
  table repeats it). Each sheet states its name and every cell it states: `cell` is an address such
  as `B5`, and `value` is a number, text, a boolean, an error's literal, `empty`, or `volatile` for a
  cell whose formula reads the clock or a random source and therefore answers differently on every
  run. A cell the sheet does not state is not listed: an absent cell and an empty one are different
  statements. Every other family states none.

## The faces

`produced.pdf` carries the font subsets the reference embedded in it, as any PDF that embeds a face
does — in the committed record, subsets of Times New Roman and of the faces the reference draws a
script in, DejaVu Sans, Arial Unicode MS, Songti SC, Linux Libertine G and the Noto faces among
them. They are kept
because the pages must be rasterisable and the record must stand without the reference, and they are
part of the artefact as produced rather than a font distributed here: no font file is committed on
its own, and the faces themselves stay with their own distributions under their own licences.
`identity.json` names each face, the file it came from and that file's digest, so the same faces can
be identified without being shipped, and a verification refuses when a face is not the one recorded —
a newer release of a substitute face would silently move every line break.

`identity.json` also states the **engine's** face set: the digest of the whole set the engine drew
with, and the digest of every face the engine's pages drew text in and of the file that face was read
from. The engine's writer draws a character its own face cannot in a face this machine installs, so a
picture is only comparable under the set it was drawn with; the comparison reads the set digest and
reports the Office cases as not compared when this machine's set differs, rather than passing or
failing on a difference nobody asked about. The set digest folds in the digest of every face's file,
so a machine that installs another version of one answers another set digest and is another picture
even though the names agree; a verification compares the per-face digests too, so a record whose drawn
faces moved is refused rather than read as this machine's.

`identity.json` also names the reading that grouped the recorded lines, pictures, painted areas and
strokes and the band it grouped them by — the reading's own source digest and `line_band_pt`. The
digest covers every top-level module under `../src` that the extraction uses, discovered by
directory: `positions.rs` (the walk), `pages.rs` (the page box and content streams it walks),
`ink.rs` (its ink rule and drawn faces), and `lib.rs` (the form depth and containment). Only the
non-extractor sources listed in `../src/lib.rs`'s `EXTRACTOR_EXCLUDED` are left out, each with the
reason stated beside it for deciding no extracted coordinate. A change to any included module
changes what the recorded pages mean, so verification refuses the record until it is re-recorded.
`comparison` names the canonical comparison model and the comparison harness that decide what
counts as the same document, by the digest of their sources; a change to any of them moves that
digest and makes the record stale until it is re-recorded.

`pixel-fractions.json` is the ratchet beside the entry: each compared Office page's pixel class and
pixel counts, with the fraction they state, recorded for the comparison to compare against. It is
written only by the `record` mode and read by the comparison; an ordinary run never rewrites it. It
is separate from `document.json` so that file stays derived from the produced PDF alone.

## `declared-moves.json`

The reasons the reference and the engine disagree about a witness in
`../../../assets/docx-layout/moves.json`. Each moved group of layout numbers names a corpus document, and
the oracle's `../tests/moves.rs` lays that document out and holds the engine's answer to the
reference's own: the page count, and the page each heading was put on. Where the two disagree, the
document is named here with the reason — the reference draws its text in a face it substitutes on this
machine, say — and where a declared disagreement no longer holds the declaration is stale and fails
the run, so the file states only the divergences that are still there.

## Re-recording

`DOCUMENT_ENGINE_RECORD=1 cargo test -p document-engine --test oracle -- --ignored --exact record`
re-records the whole corpus; without the variable the mode refuses, because `--ignored` alone reaches
every hidden mode. It surveys twice, refuses unless the second run reproduces the first's pages and
its workbook cells (the declared volatile ones compared as markers), writes this directory and
prints what it removed because the corpus no longer declares it. Review the
diff: every changed page is a line of `document.json`.

Passing one or more `--document <id>` re-records only those entries: the rest of the record and its
pixel-fraction entries stay untouched, the union aggregates are recomputed from all recorded
documents, and the run refuses unless the recorded ambient identity, reference, font set and every
other declared document are current.

An entry the corpus no longer declares is **stale and fails the run**: it is never silently kept or
dropped.

An entry whose description is unchanged keeps the `produced.pdf` already on disk, once that file has
been re-checked against the entry — its digest and its pages — so a re-record against an unchanged
writer leaves the tree byte-identical and a corrupted kept document is rewritten rather than trusted.
The kept bytes are the artefact the description binds, and the exporter stamps its own dates and ids
into them, so they are not a change to review. Measured on the machine the record was taken on, a
second recording rewrote nothing. When a description *does* change, that entry's PDF is written anew
— its bytes differ even where its pages do not — and the diff to review is `document.json`; the
`canonical_pdf` mode (`-- --ignored --exact canonical_pdf -- <old> <new>`) says which object of the
kept PDF moved when `produced.digest` does.

