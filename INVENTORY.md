# mahbot-docs — document handling, lifted out of the product

This folder holds everything in the MahBot product that deals with documents: the Rust document
readers, the Rust↔JavaScript glue, the prompts, and reference copies of the shared product files that
carry document code. It also holds `document-engine`, the one crate of the root workspace: the engine
the product will depend on, the gate that judges it, and the development oracle that records what
LibreOffice lays out for the documents the engine writes and compares the engine's Office pages
against that record, and its PDF pages against PDFium.

Copied from `/Users/egordezic/Desktop/mahbot` on 2026-11-06. The product repository
was not modified.

## The words this folder uses

Four words recur, and they are defined here rather than in each document that uses them:

- **the kit** — the JavaScript document kit that produced the writer's output until it retired. It is
  gone from this folder; a sentence that names it says what it did or what its numbers were, never
  that it is alive or that a build drives it.
- **the product reader** — the product's own reader sources, copied byte for byte under
  `document-engine/dev/reference_sources/` and compiled into the gate, so the engine is still held to
  reading as the product does, apart from the differences a **declared reading divergence** names.
- **a declared reading divergence** — a difference between the record and the product reader's answer
  that a person has declared deliberate, named by its document, the fields it lies in and its reason
  in `document-engine/dev/baseline/declared-readings.json`. The product-reader replay forgives
  exactly those fields and fails every other difference, and a declaration the readings no longer
  bear out is stale and fails the run. It is data beside the record, never a code change.
- **the reference** — the behaviour the engine is held to, wherever it is read from: the product's
  document code under `src/` and the retired kit's writer, whose answers the engine reproduces and
  which `document-engine/PARSER.md` and `document-engine/VOCABULARY.md` state; and, for the oracle,
  the outside programs it drives — LibreOffice and PDFium — which are a second opinion rather than
  the truth. No part of the reference is a dependency of the crate.

## The package this folder holds

One: `document-engine`, the crate the product will depend on instead of its own document modules. The
gate and the development oracle are development-only targets of it — `dev/gate.rs` and
`dev/oracle_target.rs` — so the folder has one lockfile and one resolution:

| Target | What it is |
|---|---|
| `document-engine/dev/gate.rs` | the gate: the engine against what was recorded last time |
| `document-engine/dev/oracle_target.rs` | the development oracle: what LibreOffice lays out for the documents the corpus declares, the engine's Office pages and workbook cells compared against that record on content, and the engine's PDF pages compared against PDFium |

## Layout

### `assets/docgen/` — the retired JavaScript document kit

The JavaScript kit that was the source of truth for the writer's behaviour has retired. Its source,
bundle, rules, manifest, lockfile and build script are gone; the baseline is now recorded from the
engine's own writer and reader. Two files remain because the product's own source copy embeds them:

| File | What it is |
|---|---|
| `NotoSans-Regular.ttf` | 569 208 bytes, the PDF font. A real copy of `document-engine/assets/NotoSans-Regular.ttf`; the gate compares the two by digest. It stays because the product's own source copy embeds it here. |
| `NotoSans-LICENSE.txt` | Font licence. |

### `src/` — the product's Rust side, the behaviour the crate is held to

These are the product's own sources, copied verbatim. The reader half is no longer only here: it
now lives in `document-engine/` as well, and `document-engine/dev/reference_sources/` holds the
byte-for-byte copies the gate compiles. This directory remains the original those copies are checked
against.

| Path | What it is |
|---|---|
| `document.rs` | PDF reading: text layer, structure, page rendering, classification, test fixtures. `render_page_image` and the fixtures are also used by the rasterizer. |
| `ooxml.rs` + `ooxml/` | PPTX reader (the file sits next to the directory, not inside it), plus `docx.rs`, `xlsx.rs`, `chart.rs`, `numfmt.rs`. |
| `legacy.rs` | Old binary `.doc`/`.xls`/`.ppt` through `office_oxide`. |
| `pdf_marks.rs` | Annotations, form fields, page labels. |
| `reader_output.rs` | The output vocabulary of the readers, including "what was not shown". Also used by the writing tool and the read prompt. |
| `docgen.rs` | The product's own glue: runs bun on the embedded bundle, checks its provenance, reads `rules.json` and holds the font data. The kit retired in this folder, so the file it embeds is gone here; the copy is kept verbatim as contract material and is never compiled. `TEXT_FONT_DATA` is also used by the rasterizer. |
| `tools/document.rs` | Tool registration, argument schema, validation, request building, file delivery. 7 394 lines, about a third of them tests (44 tests). |
| `tools/read_document.rs` | The document branch of the shared `read` tool; called from `tools/read.rs` and from the CLI. |
| `prompt/tool/document.md` | Tool description for the model, 8 036 bytes, 13 substitutions. |
| `prompt/tool/read.md` | Shared with other readers: lines 13–25 (seven paragraphs about documents) and 32 of its 33 substitutions are document-related. |

### `product-touchpoints/` — copies of shared product files, for reference only

These files live in the product and belong to several features at once. They are
copied here so the cut points are visible; nothing here is meant to be edited in
place. Document code inside them:

- `src/lib.rs` — module declarations: `document`, `docgen`, `ooxml`, `legacy`, `pdf_marks`, `reader_output`, `tools::document`, `tools::read_document`.
- `src/agent/role.rs` — `assistant_core_tools` adds `DocumentTool` (admin and guest; custom roles inherit).
- `src/cli/mod.rs` — the `document` command family (817–1010), 26 document flag constants (1106–1314) plus the shared `IMAGE_EDITS_FLAG` (1200) and `OUTPUT_DIR_FLAG` (1096), and the `FAMILIES` entry (820–825) whose `protocol` is `CALL_STORE`, marking `document` as a producing family.
- `src/cli/instance.rs` — the instance-side executor of `read`; its tests use document fixtures.
- `src/tools/read.rs` — `resolve_content_read`, 32 document placeholder substitutions, document routing.
- `src/tools/rasterize.rs` — three references: `render_page_image` (439), `TEXT_FONT_DATA` (594), and the `multi_page_pdf` fixture (tests only).
- `src/channels/enrichment.rs` — the incoming document-attachment branch: `handle_file`, `deliver_document_images`, `extracted_text_annotation`, the `convert_document_file` call; tests on document fixtures.
- `src/logs.rs` — the `pdf_extract=error` directive in `DEFAULT_LOG_FILTER`, its paragraph and its test.
- `src/util/mod.rs` — `FILE_MAX_BYTES` (50 MB, shared with attachments and reading).
- `src/util/media_target.rs` — hayro rasterization limits, shared with the computer tool on Linux.
- `src/tools/shell/readonly.rs` — tests that lock down the refusal of `mahbot document create` and `mahbot document read` in read-only mode.
- `Cargo.toml` — `pdf-extract 0.12`, `hayro 0.7`, `office_oxide =0.1.13`, `quick-xml 0.39` (zip and image are shared).
- `.gitattributes` — LF for four kit sources and `-text` for the bundle: the provenance hash depends on it.
  The product's own file, unchanged; the kit it names has retired here, so nothing in this folder is
  bound by it.

## Things that are not here on purpose

- No binary sample documents: every test document is synthesized in code. Captured XML text parts
  live under `document-engine/assets/docx-create/`, the Word layout's measured JSON data under
  `document-engine/assets/docx-layout/`, and the font programs the engine carries under
  `document-engine/assets/fonts/` — the exception, because a face is an asset and not a document;
  none of them is a sample document.
- No sample document is recorded either, but `document-engine/dev/oracle/record/` does hold binary
  PDFs. They are a **captured artefact**: a sample document is an input the writer is judged on, and
  these are an outside producer's output for the documents the corpus declares — the writer's own
  products and seven formula workbooks the corpus builds directly — kept so the pages can be
  rasterised and reviewed later. Reading them needs nothing but the workspace, and the oracle's own
  tests read them.
- No settings: the document part has no config key, no migration and no Settings entry.
- Nothing in the tree needs a JavaScript runtime, and no build step reads a JavaScript file:
  the kit that did retired with its bundle, its generator and its lockfile.

## `document-engine/dev/` — the gate and the oracle (new work, not copied from the product)

Two development-only targets of the crate, rooted at `dev/gate.rs` and `dev/oracle_target.rs`. They
are declared in `document-engine/Cargo.toml` between two marker lines, so an ordinary build does not
compile them and the crate's isolated copy leaves them out; they are never binaries, so `cargo build`
never reaches them, and their dependencies are dev-dependencies.

The **gate** judges the engine against what was recorded last time. It runs a corpus generated in
code — 910 writer cases and 122 readings — in a child process of its own per entry, several in flight
at once, the product-reader replay beside it being the one pass that runs in process; it compares
each transcript with `dev/baseline/baseline.json` by a declared canonical model per format, and
checks each case's declared effect. A test that observes what supervision does to one case walks
that case alone rather than replaying the corpus, and a subset walk reports no staleness. It used to
judge the engine against the JavaScript kit; the kit retired, so "correct" now means "agrees with
the record", and a behaviour change is accepted by re-recording and reviewing the difference rather
than by agreeing with another implementation. That is a deliberate trade: the gate detects *change*,
not divergence from an outside implementation, and a green gate is not a statement of correctness.
The product's own reader sources stay as byte-for-byte copies under `dev/reference_sources/`,
compiled there, and the gate command's crate run and one test replay the recorded readings through
them, so the engine is still held to reading as the product does, apart from the differences
`dev/baseline/declared-readings.json` declares — each with its document, the
fields it lies in and its reason — and a declaration the readings no longer bear out fails the run
as stale. Forty-one readings are declared: one whose page tree states a page inline beside a reference,
one whose page states two columns row by row and draws a line twice in the same place — the engine
reads it column by column and delivers the duplicate once, where the product reader follows the
content stream — the same page in a document that states its own order in a structure tree, which
the engine does not consult, one whose page is turned a quarter clockwise for display and one
written right to left, each read in the orientation and the direction a person sees it in where the
product reader delivers its columns interleaved, four whose page pictures are rasterised with
the engine's own face set while the product reader draws them with its library's resolver, nine
decks whose reading states the deck's layouts and each slide's own layout — for three of them, each
slide's table as a table block too, and for one, a slide whose relationship list stops inside a tag,
named by the part it stopped in where the product reader names the slide whose list it was — where
the product reader prints the slides' text alone,
four whose equations the product reader treats as text, gluing a numerator to its denominator and
never saying an equation is there, where the engine prints the equation's own linear form in a mark —
its fractions, scripts, radicals, limits, matrices and delimiters as the markup states them — and cuts
one past the reader's character bound, and thirteen workbooks — eleven whose formula cells the
product reader quotes rather than evaluates,
where the engine computes each value, prints a shared follower's translated expression, marks a
value the file does not state as computed, names a value the file states differently, prints a
spilled range's values and names a data table, one that differs for two causes at once, its
formula cells evaluated and its date cell shown in the number format it states where the product
reader prints the serial, and one whose values, sheet names, defined names and table names spell the
format's own `_xHHHH_` escape, which the engine undoes and the product reader does not. Three
packages whose own relationship list stops inside a tag are declared too: the product reader throws
such a list away, so a part it names is read by its conventional name and one named only there is
lost, where the engine delivers the entries the list states before the cut and names the cut with the
part. A slide, a sheet and a workbook whose own part is cut before its end are declared too: the
product reader declines a slide or a sheet it cannot read to the end and names it as unreadable, and
names a cut workbook part as "the workbook part" without saying which part stopped, where the engine
delivers the text the part states and names the cut with the part.
Two kinds of entry depend on the machine's faces and say so: a writer case declares it
(`Case::machine_faces`), and a reading whose page picture was rasterised carries the families it was
drawn in. A run whose face set differs from the baseline's reports both as not compared rather than
passing or failing them — the baseline records the digest of the set it was recorded under, and that
digest pins each face's *file*, not only its name.

A case that writes without limit, hangs or exhausts memory costs that case: `dev/supervisor.rs` bounds
each child (memory footprint where the platform reports it, file size, directory entries, wall time)
and sweeps a dead owner's root. `dev/helper.rs` is the harness's own helper engine, used only by its
tests. See `document-engine/dev/README.md` for the model, the engine boundary, the baseline, the
bounds and how to run it.

The **oracle** is a report, not a gate: it records what LibreOffice lays out for the Office documents
the corpus declares, and compares the engine's output against two outside opinions — the Office pages
against that record, on content (page count, page size, every line's text, position and size, the
pictures drawn and whether a page drew text), each workbook's cells against the record's cell values,
and the engine's PDF pages against PDFium, on pixels. A family or a document it cannot compare is
reported as not compared, with its reason. See `document-engine/dev/oracle/README.md`.

Nothing in the product was changed to build either.

## `document-engine/` — the document engine crate (new work, not copied from the product)

The crate the product will depend on instead of its own document modules. It owns six things and
nothing of the tool interface: reading (`detect`, `read`, `render_page`), rendering (one `render`
call turning any of the four families into its pages, each with its size in points and a picture,
plus the description and the named gaps, drawn with a face set the caller states), operations (one
`execute` call for the thirteen operations, returning the neutral outcome the gate records), the
formula engine (`src/formula/` computes the formulas a workbook states, `src/number.rs` is the one
home of the way a number is shown and `src/numfmt.rs` the one home of the number formats it is
shown under), the vocabulary (`vocabulary.json` plus the embedded font; a mark the `rules` section
states is read from there at load time, never copied), and the font layer beneath all of them —
one parser for the containers a document and a platform state, one shaper, one bidirectional
ordering, one line breaker and one set of faces (`src/font/`). It depends on nothing in this
workspace but itself: the gate and the oracle are its own development-only targets. A deck's own
facts — its layouts, the master behind each and a placeholder's family — have one home in
`src/deck.rs`, read by the reading, the rendering and the writing half alike, and an equation's own
markup has one home in `src/math.rs`, read by the reading's linear form and the renderer's layout.
What a package's names mean has one home in `src/names.rs`, which states the one rule a name is
resolved by and reads the table `vocabulary.json` states (the transitional and strict spellings of one
vocabulary are one entry). What that rule does with a name it does not recognise is stated there and
nowhere else. What a part that stops short of its own end means has one home too, `xml_cut_short` in
`src/support.rs`, and every half reads it from there rather than restating it: it is a difference of
what the halves are for, not of what the bytes say.

The reading half has landed: whole-file content-first detection, every family the product reads
(PDF, Word, Excel, PowerPoint and the legacy binary formats), the pictures, notes and unshown report,
and the flags that tell a document with no text layer from one that could not be read. It applies
no input-size bound and clamps no page size or scale a caller asked for; it never overwrites the
file it reads.

The rendering half has landed beside it: `src/render/` lays a Word document, a workbook and a
presentation out as their pages with their own geometry, and a PDF keeps the pages it already has.
The page is built in points and rasterised by the same renderer the reading uses; it consults no
outside program. Text is drawn in the faces the document, the machine and the crate provide, chosen
per shaped unit in the order `src/font/set.rs` states: the face the document embeds, the face it names
or the metric substitute a suite draws that name with, a face the machine installs, a face the crate
carries, and only then is the character named undrawable — so a run is placed where the glyphs that
are drawn put it, and a machine's faces decide a character the crate's own cannot draw: the same
document draws the same picture only under the same set of faces. A bullet or a mark is drawn as the
shape it names, and a character no face in the set can draw is named through the answer's
unsupported-character channel — a page of the engine's own output shows no placeholder box. An
equation is laid out as its markup says rather than as its runs read: its fractions, scripts,
radicals, limits, matrices and delimiters are the engine's own geometry, its characters are drawn in
the math face the crate carries beside the text face, and a construct the layout cannot reach is
named on the page rather than left as an unexplained gap.

A workbook's formulas are computed by the engine itself: `src/formula/` parses and evaluates the
formula text a package states, reads the workbook's sheets (hidden ones included), its defined
names and their scope, its shared formulas, its data tables, its date system and its iteration
settings, and both kinds of array formula — a legacy one, which the cell metadata does not mark as
dynamic, entered over the rectangle its `ref` states: a result of one value repeats across the
whole rectangle, a shorter result leaves `#N/A` in the surplus, a longer one is truncated, and
every cell of the rectangle, the anchor included, shows the element at its own position in it; and
a dynamic one, whose anchor's cell metadata marks the kind, whose result spills into the cells it
reaches — and answers every cell's value, the value the file caches and the reason a formula could
not be computed. It covers arithmetic, comparison, text, dates and times in both of Excel's date
systems, logic, information, lookup and reference, statistics, mathematics, trigonometry,
financial, engineering and database functions; a declared manifest is the set it implements, so a
name the format defines and the manifest does not is uncomputed and named by function rather than
answered with `#NAME?`. Three exclusions are named: a function the workbook's macros define, an
XLM macro sheet and a reference to another workbook. The date and time functions read the moment
the caller states; with none stated they are uncomputed and the file's value is shown. The random
functions read the seed; with none stated they derive one from the shape of the document's
formulas. The reading prints
the computed value beside the formula and names the file's own value where it differs; the
renderer draws the computed value, the file's cache when the engine could not compute one, and
nothing (named) when neither exists; a workbook the writer produces carries the computed values —
a legacy array's rectangle kept as the file declares it, its surplus carrying `#N/A`, and a
dynamic array's `ref` held to the range it filled — drops a stale calculation chain with its
content-type override and its relationship, and asks for a recalculation whenever the cache it
writes is not the computation's whole answer. The format's own
`_xHHHH_` escape is undone
wherever a name or a formula is read — a sheet's name, a defined name and its body, a table's name
and its columns, a stored value and a formula's text — so the page, the reading and the computation
read the characters the file names, and a formula the writer carries spells a character the part
cannot hold the same way, so it reads back as stated.

The font layer beneath the page view is the engine's own and the only source of a glyph: a face
comes from the document, from the machine or from the crate, and no platform text stack is
consulted. For the Office families it resolves a face a document names but does not embed through
the document's own theme, so a deck whose runs state no face is drawn in the face its master names;
a PDF page is drawn by hayro from the program the file states, the file's own font dictionaries
read first (`src/font/pdf/`), so a name the renderer would take for a standard face is redirected to
the resolver, a simple font's standard-face question is traced back to the name the file states, and
a composite font is drawn one character at a time — each character its own map states is resolved by
the one face order above, the page is drawn once per face those choices need, and the passes make one
picture. A code whose map states several characters is a ligature: the face whose own layout forms
them into one glyph draws it, and where none does the characters are named — and where a face places
every character but would draw them as several, the page's losses say one position holds one glyph.
Several of a font's codes that reach one index can carry only one glyph there, which a viewer shows at
every one of their positions: the index is drawn from the fullest statement the chosen face can form
into one glyph, in an order that does not depend on the order the page draws the codes in, and nothing
at the index is named undrawn — where the glyph stands for other statements, the document's notes say
so. The same code drawn twice is drawn at every position and charged the page's bound once; a code
whose map states no character records no statement, but its index is still one the page reaches, so a
program's composite components start past it. A page's survey spends `render.items_max_per_page` on
reading its codes — one for each composite font it reads, one for each distinct code it reads and one
for each character a statement retains past its first — and its face choice spends the same number
again on its own: one for each face it tests and one for each scan of the set a font's names cost. The
two are separate spends of one stated number, never one budget covering both, and the page draws in at
most `render.faces_per_page_max` faces. A character either bound leaves out is named. A font the
record's bound cut short draws nothing at all and is named as this reader's limit rather than as a map
that states nothing, with every character it stated named, and so is a composite font the page's bound
leaves out. A pass states the face's own glyph at the index the renderer falls back to for each code it
owns and nothing at every other index, so a code it does not own, and a code the file's own map states
no character for, draws nothing whatever form the face's program is in — unless the font's map states
no character for any of the codes its pages draw, when its codes are the glyph numbers of the face the
file names and that face draws them. The programs one page states are bounded by
`render.program_glyphs_max`, one glyph per index and one more for each composite component: a font
whose program does not fit is named with the face it was to be drawn in
(`render_face_program_beyond_bound`), and a face whose outlines cannot be stated in a program at all
is named with the font it leaves out (`render_face_program_unstatable`). Both are per program,
because one font's text can be split across faces and the program that fits draws the rest; the
programs past the names one report line prints are counted, with the fonts they belong to
(`render_programs_more`).

Two composite fonts the file states under one name are each given a name of their own, so neither map
is lost to the other. Every face the file states is named — absent, damaged, unmappable, out of reach,
stating a map that states no character for the codes its pages draw, or cut short by the page's own
bound — and so is every character the face that drew it drew as its missing glyph or as an empty
outline, rather than either being passed over in silence. What a produced PDF states about a font is
`PARSER.md` §7; the bounds the layer enforces, and the order it chooses a face in, are
`VOCABULARY.md`'s and `src/font/set.rs`'s module doc.

The report of what was not drawn obeys one rule, stated once in `src/render/mod.rs`.

A value cut by the page's own edge is named once: by the column line the workbook arm prints on the
page it falls on for a value in a column the sheet states wider than the printable area, and by the
finishing pass for any other run that lands outside the page, which subtracts the runs the arm's own
line already named. A page that could not be produced is named rather than passed off as empty, and
the report also names a slide the deck hides or its list does not name, a sheet the workbook hides or
holds no readable part for, and a PDF page the structure reader declined.

A line that states what a page *drew* where the document stated it differently — a run at a smaller
size, a page's own margins, a placeholder drawn where its kind puts it, a slide size one axis of which
the deck left out, a paper code this renderer does not know, a section's columns, an anchor resolved to
the text's own place — is a note rather than a loss, and joins the answer's `notes` instead of either
report: the report of what was not drawn holds losses only, and its name is its contract.

The legacy binary formats are read but not rendered; that exclusion is a stated gap. The page,
picture, item and picture-byte bounds, the names one report line lists, the elements a part may hold,
the tabs a paragraph may state, and the canvas a document stating no page is drawn on, are in
`vocabulary.json`; the renderer enforces them rather than restating them, and a created PDF states
its own page there so neither canvas can move the other.

The writing half is landing one (operation, family) pair at a time. For a package, `src/writing/`
opens it, changes the parts an edit names and writes it back, carrying every part the edit does
not name through with the content it had: `xlsx_edit` — the workbook edit, all fourteen
sub-operations — `docx_edit` — the Word edit, all nine — and `pptx_edit` — the presentation edit,
all fourteen — are carried out end to end. `mod.rs` holds the `Editor`, `package.rs` the archive,
`xml.rs` the string surgery, `opc.rs` the packaging conventions every family's edit shares,
`image.rs` the picture a placement embeds, `text.rs` the paragraph machinery the Word and
presentation edits share, `xlsx/` the workbook port, `docx/` the Word port (under `docx/create/`
the document a created Word document is built from, and under `docx/layout/` the pinned library's
layout pass) and `pptx/` the presentation port (the deck's own layouts a new slide is built on,
its slide text, the slide, picture and table it writes, and — under `pptx/create/` — the deck a
created presentation is built from: the content walk, the pinned writer library's own serialiser
transliterated, the package around it, and the post-pass that declares titles and corrects the
application properties). A created deck's invariant parts are not hand-written: they were captured
from the kit's own output, before it retired, into `assets/pptx-create/`, mirroring the archive's
paths, and are written exactly as captured. Nothing re-derives them now;
`dev/tests/pptx_create_parts.rs` pins the shipped bytes and the set the crate's own table names,
so a change there is a deliberate replacement of a frozen expectation. A created Word document is
the same shape of port, one library deeper: `docx/create/` walks the content list and serialises
each block, and `docx/layout/` is the pinned library's layout pass — the measurer over the width
tables shipped as data, the line breaker, the paginator and the passes that settle a table of
contents' page numbers and a page-count token — so the numbers a created document shows are the
pinned library's own for the shapes a created document reaches, which `docx/layout/disposition.rs`
states one module at a time.

For a PDF, `src/writing/pdf/` is the object model the page actions build on (`lopdf`, which the
crate's lockfile already resolved through `pdf-extract`): a page is deep-copied between documents
with everything it reaches, a page's boxes and turn are read and written, its content is wrapped and
the annotations that sit on it are moved. A copy is memoised per destination and source, so an
object two pages share is copied once, and every produced page states the page tree it belongs to.
The file itself is read by `scan.rs`, the way the reference's library reads it: object by object, in
order, and never through the cross-reference index, so an index that is shifted, absent or pointing
at the wrong place changes nothing. `scan.rs` states what the walk recovers and what it refuses, and
`graph.rs` and `serialise.rs` are the object graph's own walkers and the writer: every one of them
keeps its own stack, so a document nested as deep as the scan builds costs heap rather than the
process's stack, and an object the walk could not parse is written back as the bytes it stated.
`page.rs` states the shapes the page model refuses rather than write what it cannot carry: where
the two part company it is usually the reference that loses — its resize faults inside its library
or its split refuses where this engine carries the file — while a page's `/Contents` shapes and a
copied page that states no area are where this engine faults as the reference does.
`document-engine/PARSER.md` enumerates the whole of it: every place the reference's parser and its
stream decoders accept something a stricter reader refuses, one shape per entry, with what each side
does and whether the engine matches it or states the difference — and the entries whose answers
differ are listed there once, rather than in each file that touches them. An object the file held
that the produced file does not — the objects inside a container the walk could not expand, one a
later statement of its own number replaced, or one the index cannot name — and a reference inside a
carried body that no longer names what the input named are reported in the answer's loss field,
which the reference's PDF answers never carry; both are recorded unreached in `coverage.rs` and
raised by the crate's tests. A case is judged by the expectation it declares — produced, refused
or failed — rather than by whether both sides produce, so a refusal where a case expects a produced
file fails rather than passing quietly, and a shape both sides refuse is a case too.

The nine PDF operations are carried out end to end — `pdf_merge` and `pdf_split` build a fresh
document out of the pages, `pdf_rotate`, `pdf_crop` and `pdf_resize` change what the pages they name
show and keep everything else the file holds, `pdf_text`, `pdf_image` and `pdf_form_fill` draw text,
a placed picture or a filled form into the pages they name, with one subset per face the text was
shaped in and the glyphs that call draws, and `create` makes a new PDF from one ordered content list — one
page per picture when the list is pictures alone, a text column otherwise — or a PowerPoint deck from
the same kind of list, laid out down a slide's flow and written through the pinned presentation
library's own serialiser, or a workbook made from one list of sheets, each with its name, rows and
merge ranges, written part by part and sharing the edit path's styles part and merge reading. A
created Word document is the pinned writer library's serialiser transliterated — its body walk, its
package, its table of contents field — and the page numbers its contents entries and its page-count
token show are the library's own layout pass, ported under `docx/layout/` to the reach its
disposition table states: the measurer over the width tables shipped as data, the line breaker for
the column and the tab stops a created document states, the paginator, and the passes that settle the
numbers.
`create` carries out all four families, and `fill_template` all three of its OOXML families — a
Word or presentation sample through the template library, a workbook through the kit's own
cell-wise filler. The engine states which (operation, family) pairs it carries out as data, and the
dispatch reads that statement and nothing else.

Every sentence the engine prints — an edit's refusals, notes and losses, a template fill's own
refusals and the sentences of the library it ports, the request surface's own shape refusals, a PDF
action's refusals and its notes, a page-render refusal and the panic fallback — is a vocabulary mark
(writing: `edit_*`, `fill_*`, `create_*`, `surface_*`, `write_*`, `pdf_page_*`, `pdf_text_*`,
`pdf_image_*`, `pdf_form_*`; reading: `pdf_*`, `block_*`, `chart_*`, `xlsx_*`, `docx_*`, `legacy_*`,
`unshown_*`, `pptx_*`, `word_*`, `number_*`, `render_*`; shared: `note_*`, `reason_*`,
`engine_failed`), not a sentence in code, and
`src/test_support/coverage.rs` records every writing mark as witnessed by a corpus case or as
unreached with its reason.

The document builders live in the crate's `test_support`, the one home shared by the crate's tests
and the gate. `tests/standalone.rs` holds the standing-alone check in two halves: the ordinary run
resolves every path the crate's manifest names — and every `include!` path its sources spell — and
fails on one that lands outside the crate, and the isolated build, run on demand, builds and tests
the crate in a temporary copy with no product sources present, taking the workspace's `[profile]`
tables with it. `document-engine/VOCABULARY.md` states the vocabulary's boundary, who
enforces each bound, and the restatement scan's reviewed lists and blind spots, and
`document-engine/PARSER.md` enumerates the retired kit's PDF library's parser tolerance, one shape
per entry, with what each side does about it.

`assets/docgen/NotoSans-Regular.ttf` is a real copy of `document-engine/assets/NotoSans-Regular.ttf`
(the gate compares their digests). It stays because the product's own source copy, `src/docgen.rs`,
embeds it at that path and that copy may not be edited; the kit's sources, bundle, rules, manifest,
lockfile and build script are gone, so the provenance hash that covered them no longer applies. The
gate copies the product's reader sources rather than linking them, so nothing in this workspace can
rewrite the product's.

The crate's own asset directory holds six things: the writer's face; `fonts/` — the faces the
engine carries beside it, so that a machine with no fonts of its own still draws the scripts a
document most often needs (see below); `linebreak/` — the line-start and line-end prohibitions the
breaker applies, read as data; `pptx-create/` — the parts a created deck does not vary in,
captured from the kit's own output before it retired and written exactly as captured;
`docx-create/` — the same for a created Word document, plus the fragments its footnotes, numbering
and content-types parts are built around; and `docx-layout/` — the width, supplementary, Arabic and
East Asian tables the Word layout measures with, which are this project's own measurement of the
freely licensed font programs `docx-layout/sources.json` records, cut to what a created document
reaches; the character-class ranges, the layout constants the port reads and the module list, which
are still derived from the pinned `docx` 9.12.0; the probe scripts its exclusions rest on; the record
that states the programs and the command that reproduces the numbers, and the record of what moved and
which document witnesses each move, beside the reasons the reference and the engine disagree on one;
and the package's licence, which covers the three derived files.
Nothing re-derives the two captured-part directories or the layout's `constants.json`, `modules.json`
and `unicode.json`, so a change to any of them is a deliberate replacement. The layout's width tables
are not frozen that way: `dev/measure` measures them from the programs the record names, and the
instrument's ordinary test holds the committed bytes to what those programs measure. The measuring
programs are the crate's own carried faces and the two Liberation Serif weights in
`dev/measure/fonts/`; the one the repository does not carry is fetched by `dev/measure/fetch-cjk.sh`,
which checks the size and digest `sources.json` states. The captured
parts' line endings differ part by part, so the root `.gitattributes` pins the two captured-part
directories with rules scoped to those directories alone rather than a blanket setting, and pins the
layout data's JSON, whose bytes the measurer's test compares with what the programs state. Notices
ship beside the data they cover: `pptxgenjs-LICENSE.txt` for the deck's captured parts (the output of
`pptxgenjs` 4.0.1, which ships under the MIT licence), `docx-create/NOTICE` for the Word parts the
same library writes, `docx-layout/LICENSE` for the three files still derived from its 9.12.0 tables —
whose licence position `docx-layout/README.md` states — and `linebreak/NOTICE` for the prohibitions
composed in this project.

The carried faces, and what they are for. `assets/NotoSans-Regular.ttf` is the writer's own face and
draws Latin, Greek and Cyrillic; `assets/fonts/` holds one Noto Sans program each for Arabic, Hebrew,
Armenian, Georgian, Devanagari, Thai and Ethiopic, DejaVu Sans, which carries the symbols, the
arrows and the check marks and a broad Latin, Greek and Cyrillic repertoire of its own, and Noto Sans
Math, which draws an equation's symbols. The math face ranks after every family the preferences name,
so it draws only a character no other face can — a math alphanumeric in prose, say; an equation's run
states it by name, and the name is the engine's own rather than a document's, so the copy the crate
carries is the one drawn whatever the machine installed under that name. Each is embedded
at build time and each ships with the licence that covers it (`NotoSans-LICENSE.txt` for the eight
Noto programs and `NotoSansMath-LICENSE.txt` for the math face, each stating its own copyright
record, and `DejaVu-LICENSE.txt` for DejaVu's Bitstream Vera and Arev notices). The set is a floor,
not a ceiling: it exists so that a machine with no fonts draws the scripts a document most often
needs, and a face the machine installs outranks it for a character the machine's face can draw.
What it does not carry is CJK, whose program alone is ten to sixteen megabytes — the package's size
budget does not afford it — so those scripts come from the machine, and a script neither carried nor
installed is named in the answer rather than drawn as boxes.
The line-break prohibitions the breaker applies are data of their own, in `assets/linebreak/`, and the
build identity digests them beside the programs because both are bytes the crate reads. A font program
is an asset and not a sample document, and the `.gitattributes` rules that pin the captured-part
directories are scoped to them alone so these programs keep their own bytes.

The width data's provenance, exactly as established: the tables are this project's own measurement of
the freely licensed programs `document-engine/assets/docx-layout/sources.json` records, cut to what a
created Word document reaches. The core table and the line metrics come from Liberation Serif 2.1.5 in
two weights — the open program metric-compatible with Times New Roman, the family a created document
is measured in — the supplementary table from the Noto Sans and DejaVu Sans programs the crate
carries, the Arabic table from Noto Sans Arabic, and the East Asian fallback's line metrics from Noto
Sans Mono CJK JP, which is fetched by digest and never shipped. Every program is under the SIL Open
Font License 1.1 except DejaVu Sans, which is under the Bitstream Vera Fonts Copyright with its Arev
glyphs in the public domain, and the record states each one's version, digest, licence and notice
file, so the licence position is settled: no number in the width tables is taken from another
vendor's application or its fonts. The three files still derived from the package —
`constants.json`, `modules.json` and `unicode.json` — ship under the package's own `LICENSE`
beside them. `document-engine/assets/docx-layout/README.md` travels with the data and is the
statement of all this.

## `document-engine/dev/oracle/` — the development oracle (new work, not copied from the product)

The gate above judges **files**. It cannot say what a page of a document this system produces
looks like. This target has two explicit, development-only parts:

- the **record** — what LibreOffice lays out for every Office document the corpus declares, the
  writer's products and seven formula workbooks the corpus builds directly, captured as the outside
  opinion the engine's own renderer is judged against;
- the **comparison** — the engine's own Office pages against that record, on content, each
  workbook's cells against the record's cell values, and its PDF pages against **PDFium**, an
  independent rasteriser, on pixels.

Both halves compare the engine's own renderer, and every family is compared: page count, page size,
lines, pictures and whether a page drew text for the Word, PowerPoint and Excel documents that claim
a layout, a workbook's cell values against the record's, and page count, pixel dimensions and the
drawn page for a PDF. The Office half needs no outside software at compare time —
it reads the committed record and the engine — so only the PDF half is skipped, with a stated reason,
on a machine without PDFium. It is not a check on arbitrary user PDFs. `dev/oracle/compare/README.md`
states the whole contract, including the coverage table that names what the record exercises and what
it cannot.

It was a package of its own with its own resolution; it is a development-only test target of the
crate now, so it shares the one lockfile and reads the engine's identity from the crate's own
`crate_identity` module when its comparison runs. It is a **report, not a gate**: a divergence is
reviewed by a person, not by an exit code, and where the outside program is absent the mode says so
and passes. Its corpus is declared in `dev/oracle/src/corpus.rs` and generated in code — every
document the corpus declares and every operation it drives, over the three Office families — and
its record lives under `dev/oracle/record/`: per document, the PDF the reference produced and
`document.json`, the canonical description of its pages; once for the whole record, `identity.json`
(the reference's version and build, the invocation, the pinned locale and paper, and the font set
with the digest of every face a page drew a glyph in) and `fonts.conf`, the font configuration the
reference was given.

Four properties are worth stating here because they are what makes the record usable:

- **It is bound to the engine's own output.** `document.json` carries the canonical digest of the
  document the writer produced, with the dates the writer stamps left out, so a change to our
  writer makes the entry stale and fails the run — as does an entry whose corpus document
  disappeared.
- **The kept document is bound to its entry.** Reading the record digests and re-describes every
  kept PDF and refuses when its entry is not what the file shows — the same object graph, pages,
  blank pages and drawn faces — and `fonts.conf` must be the configuration the identity digests
  and must name the directories the identity states. A replaced artefact, or an entry edited by
  hand, is refused rather than trusted by a later rasteriser.
- **It is reproduced, not asserted.** The `record` mode surveys twice and refuses to write
  anything unless the second run reproduces the first's pages under the record's canonical
  equality, then reads the written record back and compares it with what it wrote, failing the run
  when the record does not describe itself or reads back as something else; the `verify` mode
  checks the committed record against the reference on the machine and refuses when the version,
  build, locale, paper, tolerance, font set or the tool's own version is not the one recorded.
  Every conversion's input is digested before and after, so a reference that rewrote the document
  it was given fails the run rather than being trusted.
- **The font set is supplied and proved.** A headless build's own fontconfig names no directories,
  so the run hands the reference an explicit configuration naming the machine's fonts and the
  reference's own, and a probe document naming one machine face proves the reference could see it;
  a build that cannot is refused rather than recorded.

### The comparison

`document-engine/dev/oracle/compare/` holds the comparison's committed data: `rasteriser.json` (the
PDFium release, the platform, the library and archive digests and PDFium's licence notice),
`calibration.json` (the metric, the per-class thresholds, the measurement each was chosen from, the
library digest they were measured with, and the Office tolerances), `decisions.json` (what a recorded
page divergence was decided to be, or nothing), `cell-decisions.json` (what a recorded cell
disagreement was decided to be, or nothing) and `pdfium/` (the licence notices). `evidence/` is
generated by a run, replaced rather than accumulated, and ignored by version control.

The fixed set is five PDFs the engine produces, declared in `dev/oracle/src/compare/cases.rs` and
generated in code: a dense text page, a picture page, a two-page picture document, a 300-point square
page and a page carrying a square annotation. No sample PDF is committed. The outside tool is PDFium,
fetched once into `~/.cache/page-oracle/pdfium/` and driven through a minimal binding in a child
process, one per document, so an abort costs one document rather than the run; a run against another
library digest refuses. White background and annotations are matched; the visible area and rotation are
applied by each library's own page model, and the fixed set carries no cropped or rotated page, so
those two are stated rather than exercised. Form widgets cannot be matched by the minimal binding and
a page carrying one states the difference and suppresses the pixel comparison.

The Office half needs no fixed set of its own: it compares every document the record holds against the
engine's renderer — page by page for the documents that claim a layout (page count, each page's size
in points, every line's text, position and size, every picture's box, and whether a page drew text),
and cell by cell for the seven formula workbooks the corpus builds and for the workbook the writer
edits out of one, whose pages state no geometry and are reported as not compared — and states that
face identity, glyph shapes, pixel appearance, word spacing, hidden slides, notes pages and
animations are not compared, with the reason. It runs whether or not PDFium is present, and a run
without it prints `pdf: not compared — <reason>` and still compares the Office pages. Every report
also carries a coverage section naming, for each promised feature, the corpus document that exercises
it or the reason no recorded document can; the legacy `.doc`, `.xls` and `.ppt` formats are a named
exception there, read-only with their structure lost.

The PDF half reports the page count, the page's pixel dimensions and the drawn page, and states that
text, faces and the size in points are not compared, with the reason. The comparison is a report, not
a gate: a divergence never fails it; the run fails only when the mechanism did — nothing compared, a
control did not fire, a stale decision, a document the record covers that the engine refused to
render, the outside tool produced nothing, the outside tool could not be driven, or it answered in a
shape the comparison does not know. The controls run on every invocation that had a rasteriser. Each
divergence has a stable key (family, document, page, kind), which the divergence itself states,
evidence in the stated directory, and an optional recorded decision; a decision whose key no longer
occurs is stale and fails the run. The comparison's identity is its own — the engine
build under the crate's identity rule, the PDFium release and library digest, the calibration and the
decisions — and it changes neither the record's identity nor the baseline.

The oracle never runs as part of an ordinary `cargo test`: its six modes (`verify`, `record`,
`compare`, `measure`, `canonical_pdf`, `pdfium_child`) are `#[ignore]`d and invoked explicitly, and
its own tests need no network, no LibreOffice and no PDFium. Four of its tests touch what the
machine has — one asks the reference for its version, two read a system face and one the reference's
own bundled Carlito — and each passes when it is absent; the comparison's controls, calibration
consistency, digest check, stale-decision check, Office comparison and determinism all run through
the engine's own renderer. See `document-engine/dev/oracle/README.md`,
`document-engine/dev/oracle/record/README.md` and `document-engine/dev/oracle/compare/README.md`.

## Two traps when moving this code

1. `src/document.rs` and `src/tools/document.rs` share a basename, as do `src/docgen.rs`
   and the `assets/docgen/` directory. A move script keyed on basenames will confuse them.
2. Moving the code across crate boundaries breaks `pub(crate)` visibility for
   `render_page_image` and the fixtures — they have to be opened up or duplicated.
