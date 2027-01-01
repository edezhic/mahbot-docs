# The development oracle

Two explicit, development-only views of what an outside source shows for the documents the engine
produces, and for the few the corpus builds directly because no operation can:

- the **record**: what LibreOffice lays out for every Office document the corpus declares, and the
  per-cell values it computes for a workbook;
- the **comparison**: the engine's own Office pages against that record on structure — page count,
  page size, every line's text, position, size and colour, every picture's box, every painted area,
  every stroked path and the draw order — and on pixels, and its PDF pages against PDFium, an
  independent rasteriser, on pixels.

The gate judges **files**. It cannot say what a page of a document this system produces looks like.
The record captures that shape from the **outside reference** — LibreOffice, driven headless — and
the comparison judges the engine's own renderer against it, family by family. All four families are
compared on a machine whose faces match the record's: Word, PowerPoint and Excel pages page by page
against the committed record, and a PDF against PDFium. A workbook the corpus builds is judged on its
cells rather than its pages: it states no geometry, so each side lays it out on its own defaults and
the record says so (`compare/README.md`). Only the PDF half needs outside software at compare time;
the Office half reads the record, rasterises the record's own produced PDF with the engine's own
rasteriser, and runs on a machine whose faces match the record's, saying so when they do not.
`compare/README.md` states the comparison's whole contract: what is compared, what is not, the
rasteriser, the tolerances and thresholds, the controls, the report and its decisions.

The engine's writer draws a character its own face cannot in a face this machine installs, so the
Office half runs on a machine whose faces match the record's, and says so when they do not: a
differing set reports the Office cases as not compared — neither a pass nor a failure — because a
picture is only comparable under the set it was drawn with.

The reference is the **outside programs**: LibreOffice for the record, PDFium for the PDF half of
the comparison. They are a **second opinion, not the truth**. LibreOffice's line heights can be a
fraction of a point taller than the engine's, so its page boundaries can differ; PDFium and the
engine round a page's edges differently; a face's shape and a glyph's outline are not compared
structurally, and the Office pixel metric rasterises the record's produced PDF with the engine's own
rasteriser so both sides share one latter stage. What is recorded and what is compared is what they
show. Both are used for development only: the oracle is a test target, its dependencies are
dev-dependencies, and nothing here is part of what the crate ships.

It is a **gate for what a page shows**: a structural divergence no recorded decision or statement
covers fails the run, and a page whose pixel fraction is higher than the recorded one fails it too.
A decision or a statement is the reviewed allowance, and one that no longer attaches fails the run.
The baseline is what "unchanged" means; the record is the outside opinion.

The oracle is a development-only target of the crate: `dev/oracle_target.rs` is its test target, its
committed data sits beside its sources, and its modes are hidden modes of that one test binary.

## Running it

The modes are `#[ignore]`d tests of the crate's `oracle` target, so an ordinary run never reaches
one. A mode's own arguments follow its `--`.

```
cargo test --test oracle -- --ignored --exact verify
                                          # verify the committed record against this machine's reference
cargo test --test oracle -- --ignored --exact installation
                                          # report whether this machine's LibreOffice is found and
                                          # answers; absence passes, a broken launcher fails
DOCUMENT_ENGINE_RECORD=1 cargo test --test oracle -- --ignored --exact record
                                          # deliberately re-record it (two runs, which must agree)
DOCUMENT_ENGINE_RECORD=1 cargo test --test oracle -- --ignored --exact record -- \
    --document <id> [--document <id> ...]
                                          # re-record only the named documents, leaving the rest
                                          # of the record and its pixel fractions alone
cargo test --test oracle -- --ignored --exact verify -- --root <dir>
                                          # use <dir> instead of dev/oracle/record
cargo test --test oracle -- --ignored --exact compare
                                          # compare the engine's Office pages against the record and
                                          # its PDF pages against PDFium
cargo test --test oracle -- --ignored --exact compare -- --generate-decisions
                                          # generate the reviewed allowance from this run's output
cargo test --test oracle -- --ignored --exact measure
                                          # print the numbers a re-calibration is written from
cargo test --test oracle -- --ignored --exact canonical_pdf -- \
    <produced.pdf> [<other.pdf>]          # review a changed page digest
cargo test --test oracle
                                          # the oracle's own tests: no LibreOffice, no PDFium; the
                                          # Office comparison and its controls run here
```

`verify` needs LibreOffice and `measure` needs PDFium; where a machine has none, they print one
sentence naming what is missing and pass, so `cargo test` never requires either. A launcher that is
found but cannot answer is a refusal in `verify` and `record`, never an absence. `installation` is
the explicit check of the machine's installation: a machine with none passes, naming what it looked
for, while a present-but-unresponsive or broken launcher fails.
`compare` needs only the committed record: its Office half compares every Office family on a machine
whose faces match the record's, and reports them as not compared, with the reason, when they do not;
its PDF half is reported as not compared, with the reason, when PDFium is absent.
`record` and `measure` are the two that rewrite something, and both are explicit; `record` also
refuses without `DOCUMENT_ENGINE_RECORD=1`: `--ignored` alone reaches every hidden mode, and a
routine `cargo test -- --ignored` must not rewrite the committed record. `--exact` is required
beside it: a bare `--ignored` runs every mode in turn, and each exits the process, which ends the
test binary before it prints a summary.

On a machine that has both programs, the absence path is exercised without uninstalling anything:
run the test binary under a sandbox that denies reading every launcher the machine has — the bundle,
and the launcher `PATH` names where one does — and, for `compare`, the PDFium cache. On macOS that
is a profile of `(deny file-read* (subpath …))` lines passed to `sandbox-exec`; the mode then prints
the sentence above and exits `0`. Denying only the bundle is not enough on a machine whose `PATH`
launcher survives: a launcher that is found and cannot run is a refusal, not an absence.

`compare` needs PDFium fetched once into `~/.cache/page-oracle/pdfium/` for its PDF half; `--library
<file>` names a copy elsewhere. `compare/fetch-pdfium.sh` fetches and verifies the recorded archive
and library digests. It never runs as part of a build or a test, and a machine without it reports the
PDF half as not run rather than passing it silently — the Office half still compares when the faces
match. The comparison is a gate: an undecided structural divergence, a stale decision or statement,
a pixel regression, or a failed control fails the run; a page above its class's pixel target is
printed as a known gap and does not fail. The Office half of the comparison also runs in the
ordinary test suite (`cargo test --test oracle`), so every change exercises it.
`compare/README.md` states the exit contract, the fixed set, the tolerances, the coverage and the
evidence.

`--record` surveys the corpus **twice**, in one temporary area with a directory per survey and a
profile of its own for each, and refuses to write anything unless the second run reproduces the
first's pages under the record's canonical equality. It then records the Office pages' pixel
fractions in `pixel-fractions.json`, the ratchet the comparison reads, beside the entry that states
the record itself. With `--document <id>` it surveys only the named documents and writes only their
entries and the recomputed union aggregates, refusing unless the recorded ambient identity, reference,
font set and every other declared document are current. A deliberate re-record is then a reviewable
diff:
`record/documents/*/*/document.json` is the canonical description of every page, so a changed line
break, page size, face or text shows up as text. A document the reference cannot lay out is a
verdict in either survey — nothing is recorded — and the record written is read back and compared
with what was written before the run reports success, so a record that does not describe itself
fails the run rather than being left for the next reader.

The exit code is the verdict: `0` when the run passed, `1` when a document could not be laid out or
its record does not match what the reference produced (including a stale entry), and `2` when the
invocation cannot mean anything — no record, another version or build of the reference, another
version of this tool, another locale, paper or font set. A machine with no reference at all is not a
verdict: `verify` says what is missing and passes.

A verification re-describes every kept PDF, so a record run and a verification cost much the same.
What is durable is the ceiling: one conversion is bounded by `reference::CONVERSION_TIMEOUT`, and a
survey starts no further document once its ceiling (`SURVEY_TIMEOUT`) has passed — a run that reaches
it fails rather than reporting a partial record. The ceiling is what the corpus's slowest documents need —
the ones whose text the reference draws in a face it substitutes and the engine's own renderer
resolves a face for, character by character — on a machine that is doing nothing else.

The oracle's own tests need no network, no LibreOffice and no PDFium: every test builds its subject
in code, except the ones that read the committed record — to prove it is whole, to bind it to the
engine's current output, and to state a font configuration that is a real one. The comparison's
controls, calibration consistency, digest check, stale-decision check, Office comparison and
determinism all run through the engine's own renderer, and the Office half renders the corpus
documents with this machine's own faces (`Faces::system`): those tests — the ones that compare a
corpus document's pages with an entry, and the one that asserts the Office half still compares
without a rasteriser — depend on the host's face set, and on a machine whose set is not the record's
the Office cases come back not compared rather than judged. Three other tests read what this machine
happens to have — two read a system face and one the reference's own bundled Carlito — and each
passes whether or not it is there. The reference is otherwise exercised only by the explicit modes
above, including `installation`, which is why the verification cannot be bypassed by a build that
does not see it and an ordinary test run never waits on a launcher that is installed but
unresponsive.

## The corpus

The documents `documents()` returns, and four operations, declared in `src/corpus.rs` and generated
in code — no binary sample document is committed anywhere, and what the corpus needs is generated by
the run: the one picture is a PNG it writes, and the filled report's template, the volatile workbook
and the workbook the writer is handed to refresh are packages the crate's own `test_support::build`
assembles (`docx_fill_rows`, `xlsx_formulas_volatile`, `xlsx_formulas_derived`).

A document is either the **writer's product**, produced by the operations the corpus declares, or
**direct**: a builder's own bytes, which no operation produced. The seven formula workbooks are
direct, because one workbook has to hold a whole surface at once — a shared or array formula, a
spill, a data table, a volatile function, one cell per function family or one witness per function
the engine implements — and the formulas an operation can write are built beside them.
`xlsx/formulas-written` is the writer's product: the same workbook of arrays, handed to an edit so
the writer refreshes every cache in it, which is what makes the reference's own recomputation of the
produced file a judgement of the caches the writer wrote. The record states `"direct": true` and an
empty chain for a direct document, so its provenance is never mistaken for the writer's.

| Document | What it carries |
|---|---|
| `docx/report` | headings at all three levels, paragraphs, a bulleted and an ordered list, a table with headers and rows, an embedded picture, a link, a page break, a table of contents, a running header and footer with a page-number and a page-count token, a paragraph footnote |
| `docx/tables` | a styled table (a carried table style with conditional header, banding and corner regions, a direct cell shading, a vertical merge, row height rules with a clipped row, a wave border and cell margins, alignment and vertical alignment) and a long table whose heading row repeats across pages, whose merged column crosses a page break and whose unsplittable row is taller than a page, plus a table naming a style the package does not carry |
| `docx/picture` | one embedded picture between two paragraphs, on a single page |
| `docx/blank-page` | two consecutive page breaks, which leave a page with no ink at all |
| `docx/header-only-page` | the same page breaks under a running header and footer: the page between them carries only that ink and is therefore not blank |
| `docx/filled-report` | a filled Word report: a template whose table row is a section's body, repeated once per item of a five-item list between the header row and the total row, on an A4 page whose text size the sample states, so the repeated rows are compared as a page |
| `docx/arabic` | a level-1 heading over a paragraph of Latin prose carrying Arabic words long enough to run past one page, a second heading after it, a table of contents that lists both, and a running footer with both tokens: the witness for the Arabic widths, which are the joined forms one table states and the isolated letters another does |
| `docx/thai` | the same shape in Thai: the witness for the Thai widths |
| `docx/hebrew` | the same shape in Hebrew: the witness for the Hebrew widths |
| `docx/devanagari` | the same shape in Devanagari: the witness for the Devanagari widths |
| `docx/cjk` | the same shape with East Asian characters on every line: the witness for the East Asian fallback's line metrics, which is what a line holding one is as tall as. The prose beside them is Latin, and every line carries the script the metrics are for either way |
| `docx/symbols` | the same shape whose prose carries box drawing, arrows and dingbats among ordinary words: the witness for the supplementary symbol widths |
| `docx/greek` | the same shape in polytonic Greek: the witness for the Greek widths in the supplementary table |
| `docx/cyrillic` | the same shape in Cyrillic supplement and extended letters: the witness for the Cyrillic widths in the supplementary table |
| `docx/armenian` | the same shape in Armenian: the witness for the Armenian widths |
| `docx/georgian` | the same shape in Georgian: the witness for the Georgian widths |
| `docx/ethiopic` | the same shape in Ethiopic: the witness for the Ethiopic widths |
| `docx/lao` | the same shape in Lao: the witness for the Lao widths |
| `docx/core-symbols` | the same shape whose text is the characters the core table states above ASCII — the Greek and Latin letters it reaches, and the punctuation, currency, letterlike and mathematical symbols: the witness for every core width that moved |
| `docx/canadian-aboriginal` | the same shape in Canadian Aboriginal syllabics: the witness for the Canadian Aboriginal widths |
| `docx/common-indic` | the same shape in the Common Indic number forms: the witness for the Common Indic widths |
| `docx/kayah-li` | the same shape in Kayah Li: the witness for the Kayah Li widths |
| `docx/latin` | the same shape in the Latin phonetic extensions, Latin Extended-D and the ligatures: the witness for the Latin widths |
| `docx/lisu` | the same shape in Lisu: the witness for the Lisu widths |
| `docx/nko` | the same shape in N'Ko: the witness for the NKo widths |
| `docx/ogham` | the same shape in Ogham: the witness for the Ogham widths |
| `docx/old-italic` | the same shape in Old Italic: the witness for the Old Italic widths |
| `docx/tifinagh` | the same shape in Tifinagh: the witness for the Tifinagh widths |
| `docx/vedic` | the same shape in the Vedic extensions: the witness for the Vedic widths |
| `pptx/deck` | a widescreen deck with title and body frames, a table, a placed picture, speaker notes and three slides |
| `pptx/tables` | one slide whose table is styled by a carried table style (header row, banded rows, a theme-coloured dashed border) and carries a direct cell fill and anchor, a horizontal merge, a vertical merge and a theme-coloured double border |
| `pptx/layout-deck` | a slide added to a deck that carries a real template: the deck states five layouts and a master whose own title and body styles state another size, and the slide is built on a named layout, so the page shows the layout's frame and the layout's size rather than the engine's |
| `pptx/fills-outlines` | a direct deck with one plain rectangle shape: a solid fill and a solid outline, so the record holds a painted area and stroked edges the writer's `create` cannot produce |
| `docx/shape` | a direct Word document with a filled, outlined and rotated ellipse shape |
| `pptx/shape` | a direct deck with a filled, outlined and rotated ellipse shape |
| `xlsx/shape` | a direct workbook with a filled, outlined and rotated ellipse shape |
| `pptx/gradient-fill` | a direct deck with a gradient-filled shape |
| `pptx/picture-fill` | a direct deck with a picture-filled shape |
| `pptx/custom-outline` | a direct deck with a shape drawn from a custom outline |
| `pptx/cropped-picture` | a direct deck with one picture cropped on its left side: the box and the page's pixels are recorded and compared, and the crop itself is stated rather than recorded |
| `xlsx/workbook` | three sheets, values of several kinds, a merged range, and number formats set by a second operation — the chain a created workbook needs, because a created workbook states one plain cell style |
| `xlsx/hidden-filter` | a workbook that hides a row, freezes a header and applies a filter, so the reference's export shows only the rows a person sees; the frozen pane itself is not compared because the export draws no pane boundary |
| `xlsx/cell-paint` | one sheet carrying a solid, theme and indexed fill, borders of several weights and forms including a double top and a diagonal, a wrapped cell, a rotated cell, a number too wide for its column, overflow, clipping, a merged range, a data bar, a colour scale, an icon set, a conditional rule the renderer does not draw, an icon set the carried face cannot draw and a sparkline |
| `xlsx/formulas` | the formula reading's whole surface in one direct workbook: arithmetic, a shared formula, a spill, a cross-sheet reference, a converging circular reference, a lookup, two defined names, a stale cached value and the errors a formula can compute |
| `xlsx/formulas-dates` | the 1904 date system: a date's serial, the year, month and day read back from it, and the system's own first day |
| `xlsx/formulas-tables` | a what-if data table, a legacy array formula, a spill that fits and one that does not, the six errors a formula computes from its values, the two it can only read from the file's cache, and the reasons the engine leaves one uncomputed |
| `xlsx/formulas-volatile` | `RAND`, `NOW`, `TODAY`, `RANDBETWEEN` and `RANDARRAY` on a hidden sheet beside a visible sheet of values that do not move, so the record holds the volatile markers and its pages stay reproducible |
| `xlsx/formulas-families` | one formula per function family — arithmetic, trigonometry, statistics, text, dates, logic, information, lookup, finance, engineering and the database family — the two cases where Excel's decimal rounding differs from the double's binary product, the array a caller writes in an argument a function reads as one value, the row, column and return a lookup's array index names, a name `LET` binds to a range and to an array, both approximate match modes, a reference to a spill's anchor, ranges that do not line up, a sort index that is not a position and a multiple of a negative significance |
| `xlsx/formulas-arrays` | legacy array formulas over a range: a choice, a maximum, a rounding, an absolute and an error guard, and the coercion rules that separate a value inside an array from one inside a reference |
| `xlsx/formulas-witnesses` | one row block for every function the engine implements: its ordinary call, one call per argument shape and the array it lifts over, so the outside opinion judges every function rather than one cell per family |
| `xlsx/formulas-written` | the writer's own output: the workbook of array shapes handed to an edit, so the writer refreshes every cache across it — a legacy array's rectangle kept with `#N/A` in its surplus, a dynamic array's `cm` marker kept and its `ref` held to the range it filled — and the reference's recomputation of the produced file judges those caches cell by cell |

The two witness documents `docx/core-symbols` and `docx/symbols` also carry a table whose header row
holds the character whose bold advance moved, because a created document sets bold on a table's
header row and nowhere else, so a bold-only move is witnessed there.

Each formula document whose cells read the clock or a random source states the moment and the seed
they read — 2024-06-01T12:00:00Z and 42 — and the cells the reference cannot answer twice, which the
record marks `volatile`. A document whose *page* shows a clock value is reproducible only on the day
it was recorded: the reference reads the wall clock, not the declared moment, so a re-record on
another day is a page diff. No formula document does: its clock cells sit on a hidden sheet the page
does not draw, so its pages are reproducible and its clock cells are markers in the cells record.

The filled report is one page: its five rows fit the A4 body, so the record shows the repeated rows
laid out and their geometry compared, not where a longer report's copies fall on later pages. A
sample that ran past one page would compare the engine's page breaks and row breaks against the
reference's, which is the layout pass's own subject rather than filling's.

`src/corpus.rs` states, where the corpus is written, every shape the writer cannot produce (a Word
text box, comment or tracked change; a Word page with no ink except through two page breaks; a
created Word document that names a font; an Excel date, time or currency *type*; an Excel page setup;
a hidden PowerPoint slide or a slide transition; a slide background supplied as an image). Those are
gaps in what the record can say, not silent omissions. The comparison states them a second time, feature by feature, in its coverage table
(`src/compare/office.rs`, printed in every report): each feature names the document that exercises it
or the reason no recorded document exercises it, and the legacy formats are a named exception — the engine
reads `.doc`, `.xls` and `.ppt` with their structure lost, and rendering them is a separate body of
work.

## The record

```
record/
  identity.json                  the tool that wrote it, the page reading's source digest (every
                                 extractor module discovered by directory, non-extractor harnesses
                                 excluded) and the line band it grouped by, the
                                 reference, the invocation, the pinned locale and paper, the font
                                 set the reference was given and the digest of every face a page
                                 drew in, and the engine's own face set with the digest of every
                                 face its pages drew text in
  fonts.conf                     the font configuration the reference was given, byte for byte
  README.md                      how to read an entry
  documents/<family>/<name>/
    document.json                the canonical description of the document's pages, and for a
                                 workbook the reference's per-cell values
    produced.pdf                 the document the reference produced, kept as produced
```

A document the reference cannot lay out — a deck stating no slide size, which LibreOffice cannot
export — has `document.json` only: its `produced.digest` is empty, its pages are empty, and the
comparison reports its pages not compared with the corpus's reason.

A record entry is a **captured artefact, not a sample document**: the tree's rule against
committing sample documents is unaffected, because a sample document is an input the writer is
judged on, and this is an output an outside producer was judged on. Reading a record entry, and
later comparing against it, needs nothing but the tree. `record/README.md` reads an entry field
by field; `src/record.rs` is its shape, and the only place the shape is stated.

`identity.json` states the face set **twice**: the set the reference was given, and the set the
engine drew with. The reference's half is the configuration and the digest of every face a page drew
a glyph in; the engine's half is the digest of its whole set — every face's family, style and file —
and the digest of every face's *file* its pages drew text in. A picture is only comparable under the
set it was drawn with, because the engine draws a character its own face cannot in a face the machine
installs, so another set is another picture. The comparison reads the engine's half once: a set digest
that differs reports the Office cases as not compared. The digest folds in the digest of every face's
file, so a machine that installs another version of the same family answers another set digest and is
another picture even though the names agree; a verification compares the per-face digests too, so a
record whose drawn faces moved is refused rather than read as this machine's.

### Equality

Equality of a record is **not** byte equality. The reference stamps the current time, a wall-clock
identifier, a document checksum and a font-subset tag into what it produces, and it splits one face
into subsets differently from one run to the next. The record's equality is judged on
`document.json` — the pages, the cells and the identity — and `produced.digest` is the digest of the
kept PDF's object graph with the reference's own stamps and its font encoding excluded. What is excluded, and
why, is stated in `src/canonical.rs`; `produced.pdf` itself is kept because the pages must be
rasterisable later, and rasters are not part of the record.

Two surveys of the same document agree when their page sizes are within the tolerance `identity.json`
states as `re_record_tolerance_pt` — `0.5 pt` per side, an order of magnitude above the reference's
own rounding unit (a twentieth of a point for Writer and Calc, a hundredth of a millimetre for
Impress) and far below a line of text. A run whose tolerance differs from the recorded one refuses,
and so does a run by another version of the tool: `recorded_by` states what wrote the record, and a
version bump re-records deliberately rather than leaving that field describing a run that no longer
exists. The comparison's own page-size tolerance is a different number with its own home:
`office.page_size_pt` in `compare/calibration.json`.

### Blank pages

A page is blank when it carries **no ink**, and the rule is structural rather than a raster: a raster
would let the reference's own master background make an empty page look inked. Ink is a text run with
a glyph other than a space, a painted path with a non-zero width *and* height, an image, a shading or
an inline image — excluding a white fill, a rule that paints no extent (a path of one point), an
empty text run, a clip path, a marked-content boundary and a fill that covers at least 99 % of the
page, which is the reference's background. A page whose only ink is a running header or footer is
therefore not blank. An image is always ink: the writer cannot supply a master background as one, and
the reference draws its own as a fill.

The same walk records the faces a page **drew a glyph in**, not the faces its resources hold: a page
that draws nothing lists none, however many it could have drawn in.

The reason a page is empty is **declared by the corpus**, and a page the run finds empty that the
corpus does not declare — or the other way round — fails the run. A document the reference lays out
into no page at all is a failure of the run, never a recorded finding.

## The outside reference

LibreOffice is installed normally on this machine and is found in the system; nothing here downloads
or installs it, no part of it is committed, and the shipped crate neither needs it nor knows about
it. A run against a version or build other than the recorded one **refuses** rather than producing a
record that means nothing, and an intentional upgrade re-records the identity deliberately.

The record is made on **macOS**: the font set it supplies is that machine's directories, and the
paper and the faces it records are that machine's. A machine holding none of those directories
refuses rather than recording pages it cannot see.

- **The profile is one per survey** and is removed when the survey ends, so two runs cannot collide.
  Its path is handed to the reference as a percent-encoded `file://` URL, so a temporary directory
  whose name holds a space cannot silently fall back to the default profile.
- **Its processes are bounded and reaped**: the conversion runs in a process group of its own, is
  killed when the deadline passes, and the group is reaped before the launcher is waited for, because
  killing only the launcher leaves children holding the profile. Its pipes are read with a deadline,
  so a process that escaped the group cannot hang the run.
- **Success is judged by the produced document**: a conversion that exits zero and writes nothing,
  or writes a PDF with no page, fails the run.
- **The document it is given is never modified**: the conversion reads the engine's own output from
  the run's temporary area and writes into one, and the input's digest is taken before and after
  every conversion — a reference that rewrote its input fails the run.

### The font set is supplied, not observed

A headless build enumerates fonts through the fontconfig it carries, and that build's fontconfig
starts with no font directories at all — so it sees only the faces the reference itself ships and
lays everything else out in its fallback face. A record made that way is not a record of this
machine's documents. The run therefore writes a font configuration naming the machine's font
directories and the reference's own, hands it over through `FONTCONFIG_FILE`, and records its digest
and the directories it names. Each directory is named once: fontconfig and the scan both recurse, so
naming `/System/Library/Fonts` already reaches its `Supplemental` directory.

Whether the reference can actually see the machine's font set is not assumed: a probe document
naming one face is converted, and the run **refuses** unless that page is drawn in that face. A build
that cannot see the fonts is not a record of this machine, so there is no such record.

A file in a font directory that cannot be read or parsed is skipped rather than failing the scan, and
so are a directory whose contents it could not read in full, a subtree nested absurdly deep and a link to a
directory, which is not followed so that a self-referential link cannot recurse: a machine may hold a
broken file or a stray deep directory, and a page laid out in a face only a skipped file names still
refuses when the face resolves to nothing. The run's own output names every directory whose contents
the scan could not read in full, every subtree it did not descend into and every link to a directory it
did not follow, so a font set the run could not see whole is never silent about it. A file it could
not parse is not named, and neither is a link that points at no directory — a broken one or a loop —
because such a link leads nowhere the configuration could name a face from.

### Metric compatibility

The reference's bundled Carlito, Caladea and Liberation give Calibri, Cambria, Arial, Times New Roman
and Courier New the same advances as the real faces, and the reference substitutes them
automatically. A release of the same face from its upstream project need not, which is why every face
a page drew in is recorded with the digest of its file, and why a face that is not the one recorded
refuses the run. There is no metric-compatible free face
for **Calibri Light**, which is what a created deck resolves its titles to: the record states
`metric_substitute: null` for it and names, in `measured_in`, the faces its text can have been
measured in instead.

A created Word document names no face of its own — its document defaults are empty, its font table
has no entries, and nothing in it reaches the theme it carries — so the reference applies its own
default, Times New Roman at ten points, and so does our own layout pass, by the same default; an
edit step can name a face, as `docx/multi-section` does, and then both sides draw it. The record
states the family the pages were actually drawn in as `faces.default`: `"Times New Roman"` on a
machine that has it, its declared metric-compatible substitute when it does not (which
`metric_compatible` names), and whatever it fell back to when even that is missing (which
`not_metric_compatible` names). The agreement with our layout pass is therefore recorded as an
observation, never as fidelity.

### Locale and paper

Both are **pinned, not merely recorded**. The profile is written before the reference first starts,
with `ooSetupSystemLocale` set to `en-US`, which pins the number and date spellings a page shows and
the paper a document that states no page setup is printed on — a created workbook states none, so
its pages are the reference's default paper, not the workbook's. The identity records the locale, the
paper the produced pages actually take and the document it was observed in, and a verification
refuses when they differ.

### Recalculation and the per-cell values

A workbook's formula is not a page: the export draws a formatted display, and a cell's own answer is
what an agent edits documents by. So the profile also pins LibreOffice's workbook load mode —
`OOXMLRecalcMode` and `ODFRecalcMode` set to `0`, "always recalculate" — because its default for
OOXML is **never** to recalculate on load, and a value read under that default is whatever the file
happened to cache. `invocation.recalculation` states the mode (`always`), a record made under
another mode is refused, and `CellTable.recalculation` repeats it per entry.

Each workbook is converted a second time, with its own export filter (`xlsx:Calc MS Excel 2007
XML`), and every `<c>` of every sheet is read: the raw `<v>` parsed by the type the cell states — a
number, a boolean, an error's literal, text (with the shared strings resolved), or empty. The
record holds `cells` as `CellTable { recalculation, sheets: [{ name, cells: [{ cell, value }] }] }`,
with every cell the sheet states and none it does not: an absent cell and an empty one are different
statements.

A cell whose formula reads the clock or a random source cannot be held as a value: the reference
answers another one on every run. The corpus declares those cells (`volatile_cells`, a `(sheet,
cell)` pair each), the record writes `CellValue::Volatile` for them instead of a value, and the
two-run determinism check therefore compares markers rather than values. A document that uses a
volatile function states the moment and the seed the engine reads them at, so the engine's
own answer is reproducible while the reference's is not.

`record/README.md` says how to read a recorded entry.

