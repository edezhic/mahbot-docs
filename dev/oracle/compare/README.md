# The comparison

Two halves, because the two sides can be read two ways.

- **Office** (Word, PowerPoint, Excel): the engine's own pages against the **committed record** — the
  pages the outside reference laid out for the same documents. Compared on structure: page count,
  page size, every line's text, position, size and colour, every picture's box, every painted area —
  a rule, a border or a fill — with its extent, colour and alpha, every stroked path with its
  geometry, width, colour and alpha, the draw order of overlapping elements, and whether a page
  drew text. Each
  claimed page is also rasterised on both sides, the record's own produced PDF by the engine's own
  rasteriser and the engine's page from its own render, and their difference is a fraction that is
  recorded and ratcheted. A workbook is also compared **cell by cell**: the engine's own computed
  values against the values the reference recorded, because a page draws a formatted display and a
  cell's answer is not a display. A workbook the corpus builds is compared **on its cells only**: it
  states no column widths, row heights, margins or paper, so each side lays its cells out on its own
  defaults, and the record says so for every one of them — see "Not compared for Office" below. It
  reads the record and the engine's renderer, so it needs no outside software at compare time and
  runs on a machine whose faces' files match the record's.
- **PDF**: the engine's own pages against **PDFium**, an independent rasteriser. Compared on the
  drawing: page count, pixel dimensions and the drawn page, with its existing calibrated block
  metric, classes and decisions untouched.

It is a **gate for what a page shows**: a structural divergence that no recorded decision or
document-level statement covers fails the run, a page whose pixel fraction is higher than the
recorded one fails the run, and a stale decision or statement fails the run. A page above its
class's pixel target is printed as a known gap and does not fail. Each divergence is still printed
and recorded with evidence. The run also fails when the mechanism failed — no page or cell was
compared and no reason states every family as not compared, a control did not fire, the outside tool
produced nothing, the outside tool could not be driven, it answered in a shape this comparison does
not know, or a document the record covers could not be rendered. An invocation that cannot mean
anything refuses before it judges a page.

The Office half runs whenever this machine's faces match the record's: the digest of the whole set
folds in every face's family, PostScript name, weight, slant and file digest, so a set holding another
face, or another version of one, is another picture. A machine whose set differs prints the Office
families as `not compared — <reason>`, stating the set it holds and the set the record states, because
another set is another picture. A machine without PDFium prints the PDF half as `pdf: not compared —
<reason>` and still compares the Office pages. The workbook cell comparison is not gated on the face
set: no face decides a value, so a machine whose faces are not the record's still judges the cells.

## What it proves, and what it does not

The Office half compares two independent descriptions of the same document: the engine's renderer and
the outside reference's layout. It proves that the engine places the same content with the same
colours, at the same size and in the same place, draws the same pictures and the same painted areas
and stroked paths, paints overlapping elements in the same order, covers the same pages, and draws a
page whose pixels stay within the recorded fraction, under a face set the record states. The formula
workbooks state no page geometry, so their pages are not compared; each is judged on its cells
instead — `xlsx/formulas-written` included, whose produced file is the writer's own and whose cells
are therefore the reference's recomputation of it. A face's shape and a glyph's outline are still not
compared structurally, and the reference is a second opinion rather than the truth.

The PDF half reads one file with two renderers, so the text and the faces are the same input by
construction. What it proves is the **drawing**: that the engine renders the pages the file holds, at
the right size, and puts the same marks on them as an independent implementation.

Neither half is a check on arbitrary user documents. The documents judged are the engine's own
output; a file the engine did not write is not its business here.

## Compared per Office page

| Quantity | How |
|---|---|
| page count | the engine's pages against the record's, for a document that states its own geometry |
| page size | each page's width and height in points, within `office.page_size_pt` |
| line text, position, size and colour | each recorded line against an engine line whose words are the same words in the same order — a run of whitespace counts as one space, and a word glued to its neighbour is a different line — and whose start is within `office.line_position_tolerance_pt` and size within `office.line_size_tolerance_pt`. A line drawn somewhere else is a `moved` divergence and one drawn at another size is a `resized` divergence, so one that both moved and resized is both; one drawn in another colour is a `colour` divergence, its eight-bit channels required to be equal. Matching is one-to-one, greedy by nearest position, so two identical lines on a page are never counted twice. An empty line is not compared |
| pictures drawn | every picture's box, matched one-to-one within `office.picture_position_tolerance_pt` and `office.picture_size_tolerance_pt` |
| painted areas | every rule, border and filled area, normalised to one model — extent, eight-bit colour and alpha — matched one-to-one within `office.fill_position_tolerance_pt` and `office.fill_extent_tolerance_pt`. An area the engine paints that the record does not hold is a `fill` divergence of the sub-quantity `extra`. A full-page fill in the paper's white is the paper and is dropped; a full-page fill in any other colour is the page's background and is compared as a paint of its own |
| a chart page | a page the corpus declares a chart page must exist, have its stated size, draw its chart inside the declared frame — an area covering the frame within the fill tolerances, or chart paint or text occupying at least half its width and height — and not be blank, page background fills not counting while a full-bleed chart area with other chart paint does; the record carries the page's declared kind and chart frame, and a divergence in either is its own `chart-frame` or `chart-blank` kind |
| stroked paths | every stroked path that still carries geometry, after collinear segments merge and an axis-aligned stroke becomes the area it paints; geometry compared within `office.path_geometry_tolerance_pt`, width within `office.stroke_width_tolerance_pt`, colour and alpha exactly |
| draw order | the relative order of matched elements whose boxes overlap on both sides; two elements painted in the same operation are unordered on that side and are not compared |
| faces used | whether a page drew text at all, not counting the faces in `office.symbol_faces` (a bullet or a check box is a symbol, and its own face is a substitution rather than a difference) |
| the drawn page | the page rasterised on both sides at the same long side — the record's own produced PDF through the engine's own rasteriser, one page at a time, and the engine's page from its own render — and the fraction of pixels whose colour differs by more than `office.pixel.channel_threshold` of 255 in any channel, ratcheted against the recorded fraction |

A recorded line the engine does not draw is a `text` divergence of the sub-quantity `missing`; a
line the engine draws where the record does not hold one is `extra`; a line drawn somewhere else is
one `moved` divergence saying where each side put it; a line drawn at another size is one `resized`
divergence, which a decision accepting a placement does not accept; and a line drawn in another
colour is one `colour` divergence. A picture with no counterpart is a `picture` divergence of
`missing` or `extra`; a recorded picture whose size matches one the engine draws elsewhere carries
the `picture-moved` cause. A painted area with no counterpart is a `fill` divergence of `missing`,
`extra`, `moved`, `resized`, `colour` or `alpha`; a path that differs is a `path` divergence of
`missing`, `extra`, `geometry`, `width`, `colour` or `alpha`; and a page whose overlapping elements
are painted in another order is an `order` divergence. A page whose size differs, or which drew text
on one side and none on the other, is a `page-size` or `faces` divergence. A page whose compared
quantities all agree is a pass.
The sub-quantity is part of the divergence's key, so a decision that accepts lines moving on a page
does not also accept a line going missing from it. A structural divergence no recorded decision or
statement covers fails the run.

The tolerances are in `calibration.json` under `office`, beside the pixel metric, and a calibration
that states none is refused:

```json
"office": {
  "page_size_pt": 1.0,
  "line_position_tolerance_pt": 2.0,
  "line_size_tolerance_pt": 0.5,
  "picture_position_tolerance_pt": 2.0,
  "picture_size_tolerance_pt": 2.0,
  "fill_position_tolerance_pt": 2.0,
  "fill_extent_tolerance_pt": 0.5,
  "stroke_width_tolerance_pt": 0.5,
  "path_geometry_tolerance_pt": 2.0,
  "symbol_faces": ["OpenSymbol", "Symbol", "Wingdings", "Wingdings 2", "Wingdings 3", "Webdings"],
  "pixel": {
    "channel_threshold": 16,
    "classes": { "text": 0.01, "shapes": 0.03, "picture": 0.05 }
  }
}
```

They are stated in points because the record states a page in points. Two points is above the
reference's own line-placement noise on these documents and far below a line of text; half a point
is the extent and stroke-width tolerance; colour is compared on eight-bit channels, each rounded to
the nearest 1/255. The committed tolerances were reviewed against the first run's divergences, not
chosen to make them pass.

## The Office pixel metric

Every compared Office page is rasterised on both sides at the same long side. The record's page is
rasterised from the record's own committed `produced.pdf` by the engine's own rasteriser (one page
at a time, so the per-call picture budget is not multiplied), and the engine's page is its own rendered
picture; both sides therefore share one rasteriser and the fraction measures drawing, not a
difference between renderers. A one-pixel rounding difference on the short side at the same long
side is resampled onto the engine's pixel grid rather than suppressing the page. No reference page
pictures are committed.

A page's class is derived from what the record holds for it, so no page's class is a person's
judgement: a picture or chart image covering more than half the page is the **picture** class, a
page holding any painted area or stroke or a picture with no text is the **shapes** class, and
otherwise it is **text**. The
targets are 1 % for text, 3 % for shapes and 5 % for a picture, and they never decide acceptance:
a page above its class's target is printed as a **known gap of its class** and does not fail. What
decides is the ratchet: each compared page's fraction is recorded in `record/pixel-fractions.json`,
a run whose fraction is higher than the recorded one fails, and a lower one is printed as an
improvement and enters the file only through the record mode. The first run records the fractions
as they are; a class above its target is closed by drawing, never by raising the threshold.

A page whose pixels cannot be compared is **stated**, never silently skipped, while its structure
is still compared: a page whose size diverged cannot be aligned, and a page the record drew under a
face this run does not have has no comparable picture. A document-level face-set difference still
reports the Office cases as not compared, neither a pass nor a failure.

## Compared per workbook cell

A page draws a formatted display; a cell's own answer is what a document is edited by. For every
workbook the corpus declares, the engine's formula evaluation answers each cell it computed
(`test_support::formula_cells`, with the document's own moment and seed) and the comparison judges it
against the record's `cells` table:

| Quantity | How |
|---|---|
| numbers | the engine's own rule: equal at fifteen significant digits (`test_support::same_number`, the `number::same` the engine compares with) |
| text, booleans and errors | exactly; an error is its literal, `#DIV/0!` against `#DIV/0!` |
| empty | `Empty` agrees with a missing engine value, because a cell the engine's model does not hold and one it holds empty state the same thing |
| which cells | every cell either side states. A cell the record states and the engine answered nothing for is `missing`; a cell the engine answered and the record does not state is `extra` |
| a cell the engine could not compute | `uncomputed`, with the engine's own sentence for why |

A cell whose formula reads the clock or a random source is **volatile**: the corpus declares it, the
record holds the marker instead of a value, and the comparison skips it and counts it as volatile.
The engine's answer there is computed from the document's stated moment and seed, which the reference
cannot share, so it is neither right nor wrong.

## Not compared for Office, and stated in the report

- **Face identity.** The record states the set the engine drew with, the digest of every face its
  pages drew text in and the digest of each of those faces' files. A run whose set differs reports the
  Office cases as **not compared** — the same honesty the PDF half applies to a missing rasteriser —
  because another set is another picture; and a run that draws text in a face whose file is not the
  recorded one is not compared either, with the face named and both digests stated, because a newer
  release of a substitute face moves every line break without moving a name. A face's shape and a
  glyph's outline are still not compared: two faces that name the same family and draw different
  outlines pass, and only whether a page drew text is compared — symbol faces excepted, because a
  bullet's own face is a substitution, not a difference.
- **Glyph shapes.** A face's outline is not compared structurally, so the same characters may be
  drawn with different outlines under the same set; the pixel metric sees what the rasteriser draws.
- **Picture crop.** The record holds a picture's box and not how much of the picture is shown; the
  crop is not a recorded quantity, and a cropped picture's effect is judged by its page's pixels.
  `pptx/cropped-picture` exercises the placement and the pixels, and the crop itself is stated here.
- **Fills and strokes the model cannot express.** A filled area is recorded by its extent, colour,
  alpha and path geometry, so a non-rectangular fill is distinguished from a rectangle of the same
  extent. Gradient and picture fills are judged by the page's pixels; pattern fills are named by the
  engine; dash patterns, caps, joins, compound lines, arrowheads and effects are judged by the
  pixels and the engine's unshown report. The coverage table names each gap, and the corpus paints
  none the engine cannot draw.
- **The distance between two words.** A line's words are compared as words, so a glued or a dropped
  word is a difference; how far apart the words stand inside the line is not compared.
- **Hidden slides, notes pages, animations.** The export draws a slide's final state and no notes
  page, and a created deck marks nothing hidden and animates nothing; there is nothing recorded to
  compare against.
- **A cell's formatting.** The cell comparison judges values, not how a cell is drawn, and the
  record states a cell's value and not its style. A number format is judged only where a claimed
  page's comparison sees the text it prints; an alignment and a fill are the page comparison's
  subject where a workbook's pages are claimed, and for a workbook whose pages are not compared
  (the formula workbooks) nothing of a cell's style is judged at all.
- **The pages of a workbook the corpus builds.** A workbook the corpus builds is held to its cells
  alone: its pages are not compared, and the record states that as the reason for each. It states no
  column widths, row heights, margins or paper, so each side lays its cells out on its own defaults
  and breaks the pages where its own metrics do — `xlsx/formulas-written` included, though a writer
  operation made that file, because what is judged there is the reference's recomputation of its
  cells. The report prints the reason once for a run of pages and still prints the page counts, so
  what the difference is stays visible: the engine's rows and column bands are its own, and a
  workbook it breaks differently from the reference is visible as a page count. A page with no
  counterpart is not a divergence, so those pages are counted as not compared rather than as
  disagreements, and every cell the workbook states is compared either way: what the extra pages
  hold is judged even though the pages are not.

## What the record exercises

Every report carries a **coverage** section: one row per feature, naming the corpus document whose
recorded pages exercise it, or the reason no recorded document exercises it. `../src/compare/office.rs` is that
table's one home, and a row that names no document and states no reason — or names a document the
corpus does not declare — is refused before a page is judged.

The features with no recorded document are stated gaps rather than silent omissions: a deck stating
no slide size (the reference cannot export one, so its pages are recorded empty and reported not
compared with that reason), a workbook's page order, centring, black-and-white, printed headings,
fit-to-page, first-page numbering and header/footer variants (the reference ignores black-and-white
in PDF export and no recorded workbook exercises the rest; the renderer's own tests witness each), a
slide master placeholder (a created deck places its text in frames of its own), equations (the writer
emits none), rotated pictures
(the writer places a picture inline or anchored and never rotates one), and what the record's painted model
cannot express — picture crop and picture-fill clipping, gradient and pattern fills, shadings and
inline images, a line whose runs draw in more than one colour, clipping narrower than a fill or
stroke, stroke dash patterns, line caps and joins, compound lines, arrowheads, effects, and text and
other transparency beyond area and path alpha. **Legacy `.doc`, `.xls` and `.ppt` are a named
exception**: the engine reads them only, with their structure lost, and rendering them is a separate
body of work.

## Compared per PDF page

| Quantity | How |
|---|---|
| page count | the engine's count, read from `render_page`'s `NoSuchPage { pages }`, against the outside tool's `FPDF_GetPageCount` |
| pixel dimensions | both rendered at the same long side; a difference at or below `dimension_rounding_px` is a stated rounding residual, a larger one is a dimension divergence. The overlap of the two canvases is where the residual is measured, not a promise to compare pixels across it: a stated residual suppresses the page's pixel comparison, because the same rounding that moves the canvas also moves the ink |
| the drawn page | an 8-pixel block comparison of mean luminance; a block is changed when the two means differ by more than the calibrated amount; the class threshold is the changed-block fraction it tolerates |

## Not compared for PDF, and stated in the report

- **Text.** One extractor on one file gives the same answer on both sides by construction; a
  difference would be an extractor difference, not a drawing defect.
- **Faces.** `render_page` answers pixels, not the faces that drew them, so the PDF half has
  nothing to compare a face against. The engine does draw the embedded faces; it does not name them
  for this half.
- **The page's size in points.** `render_page` answers pixels, not a page box, so the PDF half has
  no size to compare: re-deriving one here would make the comparison agree with its own assumption.
  The render half does answer each PDF page's size in points (`render::render`), and the Office half
  compares the sizes it reports; this half judges the drawing, and says what it leaves out.

The Office half compares what the PDF half cannot: it reads a page's size in points from both
sides, compares the lines' text, position, size and colour, the pictures' boxes, the painted areas
(rules, borders and fills) by extent, colour and alpha, the stroked paths by geometry, width, colour
and alpha, the draw order of overlapping elements, and whether a page drew text at all. Each claimed
page is also rasterised on both sides and its changed-pixel fraction ratcheted against the recorded
one. Text is compared there because the two sides are two independent descriptions of the same
document rather than one file read twice.

## The fixed set

Six PDFs, declared in `../src/compare/cases.rs` and generated in code — no sample PDF is
committed. The set is named, not "every PDF a gate case produces": the comparison's runtime must
not move with a corpus it does not own. The Office half needs no fixed set of its own: it compares
the oracle's corpus (`../src/corpus.rs`) — every document `documents()` declares, which is every
document the record covers.

| Document | What it covers |
|---|---|
| `pdf/text` | a dense text page, enough lines that a whole-pixel shift moves many block means |
| `pdf/picture` | one picture on a page of its own |
| `pdf/pages` | two pictures, two pages |
| `pdf/small` | a 300-point square page, a non-standard size; the comparison asks for a scale large enough not to clamp it |
| `pdf/annotated` | a generated one-page PDF with a red square annotation and its appearance stream, put through the engine's `pdf_text`, so the judged file is the engine's and carries the annotation it preserves and moves |
| `pdf/limits` | a generated PDF carrying the shapes a page report names — an unusable font, an undecodable picture, annotations with no appearance or no rectangle, non-isolated, knockout, blended and plain form groups, and a field widget — put through the engine's `pdf_text`; the two stated departures are recorded with their reasons |

A created document cannot carry an annotation or these page-report shapes, which is why the
annotation and limits cases begin from a generated input; the file under comparison is still the
engine's output.

## The outside rasteriser

PDFium, development only, loaded at run time through a minimal binding of its own. It ships as a
library with no command-line tool and no version call, so its identity is the digest of the library
and the release it came from; a run against another digest **refuses**. `rasteriser.json` records
the release (`chromium/8165`), the platform, the archive and library digests and PDFium's licence
notice.

The library is fetched once into a development location outside the repository, by default
`~/.cache/page-oracle/pdfium/chromium-8165/`. `fetch-pdfium.sh` fetches the archive, checks its
digest, extracts it and checks the library's; nothing in a build or a test downloads anything, and a
machine without the library fails the comparison's mechanism rather than passing it. The packaging's
licence and PDFium's own notice are committed under `pdfium/`.

Neither `rasteriser.json` nor `calibration.json` is written by a normal run: the first is written
when a release is fetched and its digests computed, the second by `--measure` and a deliberate edit.
`decisions.json` is edited only to record a judgement about a divergence.

PDFium can abort the process on input it cannot handle, so it runs in a child process, one per
document (the `pdfium_child` mode). A document it aborts on does not kill the run: the run reports it as not
compared and continues. The helper writes its result atomically, and the run judges the result, not
the exit code — PDFium reports success on input it cannot draw.

## Options

Both sides are asked for the same page: the visible area, the page's rotation, white behind it, and
annotations drawn. PDFium needs `FPDF_ANNOT` for the last; the engine draws annotations by default.
PDFium's page size and render matrix already apply the page's `/Rotate` and its visible box, so a
rotated or cropped page is not a special case in the binding; the fixed set carries neither, which is
why those two rows below are stated rather than exercised.

| Option | State |
|---|---|
| visible-area box | applied by both through their own page model (the crop box intersected with the media box). The fixed set carries no cropped page, so this is stated rather than exercised |
| rotation | applied by both through their own page model. The fixed set carries no rotated page, so this is stated rather than exercised; the comparison does not claim rotation as a compared quantity |
| annotations | matched; `FPDF_ANNOT` against the engine's default |
| optional content | matched in principle; both draw the default configuration. The fixed set carries none, so this is stated rather than exercised |
| form widgets | **unmatched by design**: PDFium excludes widget annotations even with `FPDF_ANNOT` (they need a form-fill environment). A page carrying one states the difference and suppresses the pixel comparison; its page count and dimensions are still compared |

## Calibration

`calibration.json` states the metric, the per-class thresholds and the measurement that produced
each. The pixel signal is coarse by design: it catches a blank page, a wrong page, a gross
displacement or a missing picture, not a small colour shift.

The metric also commits `ink_luminance`, the luminance below which a pixel counts as ink. It decides
the mechanism failure "the outside tool produced nothing", so it is stated beside the block threshold
rather than left in code, and a calibration that states none is refused.

The committed measurement was made on this fixed set with the recorded library:

| Class | Real pair | ±16 noise | 0.5-px shift | 1-px shift | 24-px move | Blank | Threshold |
|---|---|---|---|---|---|---|---|
| text | 1 | 13 | 14 | 221 | 1272 | 2817 | 0.0025 (28 of 11125 blocks) |
| picture | 0 | 0 | 19 | 38 | 280 | 649 | 0.003 (34 of 11125 blocks) |
| annotation | 31 | 39 | 45 | 53 | 228 | 397 | 0.006 (67 of 11125 blocks) |

The weaker pages the notes quote are stored as `secondary` measurements rather than left in prose:
the 300-point page (15625 blocks: whole-pixel 3, 24-px move 46, blank 47) and the second picture
page (11125 blocks: whole-pixel 7, 24-px move 110, blank 106). `measure` prints a measurement for
every page of every document, so each committed number can be reproduced.

The text class separates the two directions on its dense page: a sub-pixel shift and antialiasing
noise are below the threshold, a whole-pixel shift and the control's visible move are far above it.
The picture class separates them on the full-size picture. The annotation class cannot: the
annotation's rectangle is rounded to device pixels differently by the two renderers, so a one-pixel
shift is not separable from a sub-pixel one; its threshold is the coarse signal it can honestly give,
and it catches a blank page and a visible move, not a one-pixel shift. The notes in
`calibration.json` state each class's limit, including the weaker signal on the smaller placed
picture and on the 300-point page.

The calibration is not loosened until everything passes. A threshold change is a deliberate edit
followed by `measure`, which prints the numbers for this exact library; the
calibration names the library's digest, and a comparison run whose library is another digest
refuses.

`--measure` is the exception: it does not require the calibration to agree with the record, because
it is the mode that writes one. After a new release is fetched and `rasteriser.json` updated,
`--measure` runs against that release and prints the numbers the new calibration is written from;
`rasteriser.json` states the release and digest the calibration must then name. A comparison run
refuses until it does.

## Controls, on every invocation

They are the only thing proving the comparison can see, so they run every time, not on demand.

| Control | What it proves |
|---|---|
| negative | the same page set compared against itself — both sides are the engine's own rendering — reports no divergence. A second run's report, identity, decisions and evidence are checked separately, at the run level |
| page removed | a page count divergence |
| page inserted | a page count divergence |
| dimensions changed | a dimension divergence |
| page blanked | a pixel divergence |
| element moved | a pixel divergence, by a visible 24 pixels |
| office-pixels-self | an Office page compared with itself changes no pixel |
| office-pixels-perturbed | an Office page compared with a deliberately perturbed copy exceeds its class's target |

A control that does not fire fails the run. The first six are the PDF half's and run when a
rasteriser is present; the two Office pixel controls run whenever the Office half compares pages,
on a measured page or a record page when every page was suppressed.

## The report, its evidence, its identity

`compare` prints a deterministic report — no timings, and no machine path it knows: the run's
temporary root, the home directory, the library and the helper are replaced with `<machine>` before
the report is assembled, so a failed run reports the same bytes from any temporary area. It writes
`evidence/report.json` beside its images. The evidence directory is stated, survives the run, is
replaced on the next one rather than accumulating, is ignored by version control and never
committed. It is bounded: each side is scaled to `EVIDENCE_LONG_SIDE_PX` and the total is checked
against `EVIDENCE_MAX_BYTES`. A failed write removes the directory it created, so a half-written run
does not wedge the next one. A PDF page divergence gets both page images side by side — the engine's page
on the left, the outside tool's on the right; a document-level divergence, and an Office page
divergence, get a text file naming what differed, because the evidence images are the PDF half's.

The comparison has its own identity, in the report: the engine build under the harness's own rule
(the same computation the crate's `crate_identity` uses, whose component digests include hayro's resolved
versions), the outside rasteriser's release and library digest, the calibration's digest and the
digests of the decisions, the cell decisions and the statements. It is not an extension of the
companion record's identity, and it changes neither that record nor the gate's baseline.

## Decisions

A divergence states a stable key — family, document, page, kind and, for a divergence whose kind
states one, what within it: for text `missing`, `moved`, `extra`, `resized` or `colour`; for pictures
`missing` or `extra`; for painted areas `missing`, `extra`, `moved`, `resized`, `colour` or `alpha`;
for paths `missing`, `extra`, `geometry`, `width`, `colour` or `alpha` — in the report and in the printed
line, so a recorded decision attaches to the same divergence across runs without anyone
reconstructing it. A decision says `engine-defect`, `writer-defect`, `outside-quirk` or
`out-of-scope` with a reason, and states **how many** divergences its key had when it was
reviewed. The `writer-defect` category is reachable here: a construct the writer emits can be
tolerated by the engine and rejected by the outside tool.

A decision also states the **cause** the comparison showed the divergence to be, and the run must
show the same cause. The causes are the comparison's own, not the reviewer's: `words-agree` (the page
holds the record's own words in the record's own order, so every text divergence on it is a
placement, a size or a break), `dots-differ` (the same, once a run of dots and the space around it is
set aside), `picture-moved` (a recorded picture stands at the recorded box elsewhere on the page),
`default-paper` (the engine printed the page on the vocabulary's stated default paper),
`formula-value` (the page holds every word the record does, and the one it lacks is a formula value
the workbook does not state), `declared-departure` (the page differs from the reference as a
recorded departure states), and `unexplained`. A `declared-departure` decision also records the
mechanical cause it overrides as `observed_cause`; the run refuses it if the divergence now shows a
different mechanical cause, so the departure cannot absorb a later regression at the same key.

A decision whose key no longer occurs, whose key now occurs a different number of times, or whose
key now shows another cause, is **stale and fails the run**: the page it was reviewed on is not the
page this run holds, so one more missing line, a line that changed its words, a line that changed
its size, or a page that moved to another paper has to be reviewed rather than absorbed. A decision
for a document this run did not compare — narrowed out with `--document`, or reported as not
compared — was judged on nothing, so it is neither used nor stale; one for a document no run
declares is stale. A decision stating `unexplained` says, in its reason, that a person reviewed a
divergence the comparison could not attribute. A divergence with no decision or statement **fails
the run**: the comparison is a gate for what a page shows. A decision never turns a mechanism
failure into a pass. A changed decisions file is not a refusal: its digest changes the report's
identity, and every decision is then checked against what this run produced.

The committed decisions are the ones the Office run needs, each reviewed against the divergences it
attaches to:

- **`xlsx/workbook/<page>/page-size`** — `out-of-scope`, cause `default-paper`, one per page. A
  created workbook states no page setup, so each side prints it on its own default paper: the record
  is Letter, the paper the outside suite's pinned `en-US` locale gives a document that states none,
  and the engine draws A4, the vocabulary's stated default.
- **`xlsx/workbook/<page>/text/moved`** — `out-of-scope`, cause `words-agree`. The workbook states
  no column widths, row heights or margins, so each side lays its cells out on its own defaults:
  the engine uses Excel's own margins (0.7 inch left and right, 0.75 inch top and bottom), where the
  reference uses its own; the words and their order agree, and only where they sit differs.
- **`pptx/master-background/1/text/moved`** — `out-of-scope`, cause `words-agree`, two lines. The
  master and layout bars state their own 12-point text bodies, and the reference and the engine
  place a shape's own text body on their own line-height metrics; the words, their size and their
  horizontal position agree, and the page's pixels stay within the shapes class target.
- **`xlsx/workbook/2/text/moved`** — `out-of-scope`, cause `words-agree`, six lines. The same
  placement difference, and the formula value is now one of the agreeing words: the profile makes the
  reference recompute `=SUM(B2:B4)`, so both sides draw `3,720.00` where the old record drew nothing.
- **`docx/report/2/text/missing`** and **`/extra`** — `out-of-scope`, cause `dots-differ`. A contents
  entry's dot leader is filled with the engine's own count of dots to the tab stop, and the
  reference's count differs by one, so the entry's characters differ and the space before the page
  number differs with them. The footnote's mark is one line more: the engine separates the mark from
  the word it belongs to, so the line reads `footnote. 1` where the record glues the two. The words
  themselves agree.
- **`docx/tables`** — `outside-quirk`, cause `declared-departure` (observed `unexplained`). The
  engine's own measured line height is the rule for an unstated row height: it measures the line
  with its own face metrics (11.499 pt at 10 pt), where the reference measures the same text at
  11.55 pt and exports its own border extents, while the engine draws half-border extents. The
  drift moves, resizes or splits areas and baselines against the record's, and a fill whose extent
  differs is paired with the nearest border area; the repeated heading row's top rule also keeps
  the table's outer #808080 colour where the reference paints it #BFBFBF. The engine paints cell
  fills before text and table borders after it, as the format states; the reference paints some
  borders before the text they overlap. The resolved colours, widths and forms agree to tolerance
  and the words and their order agree.
- **`pptx/tables`** — `outside-quirk`, cause `declared-departure` (observed `unexplained`). The
  reference does not apply the table style's banded row fill (`a:band1Horz`), where the engine
  draws the style's #D9E2F3 fill; the reference exports each table border with its own 0.85 pt
  width and half-width endpoint extension, where the engine draws the stated 1.0 pt width; it
  exports the double theme-coloured border beside the dashed cell as a 1.304 pt painted area, where
  the engine draws the shared edge as its compound stroked path; and the paint-order entries are
  the reference's own order. The colours and forms agree to tolerance.
- **`xlsx/cell-paint`** — `outside-quirk`, cause `declared-departure` (observed `unexplained`). The
  reference exports a data bar as a gradient of narrow strips fading to white, sets column widths
  and row heights from its own metrics, exports icon-set icons as small pictures, exports
  sparkline strokes in a form's local coordinates as hairlines, draws a diagonal border as a
  hairline and truncates clipped glyphs, reports each glyph of a rotated run on its own baseline
  and draws its own count of hashes for a wide number. The engine draws one solid data bar in the
  rule's colour, draws the icon glyphs from the carried symbols face, draws the sparkline and
  diagonal border at the stated widths in page coordinates, clips the whole run at the cell edge,
  draws the rotated run as one line and fills the cell with its own hashes.
- **`docx/tracked-render`** — `out-of-scope`, cause `declared-departure` (observed `unexplained`).
  Unaccepted changes are drawn as a reviewer sees them: an insertion is underlined and a deletion
  struck through in the author's colour, a move as both halves, and a formatting-only change as a
  change bar in the margin; the reference colours the revised text, draws its own stroked revision
  lines and move colour, bars every revised paragraph and drops block-level inserted paragraphs,
  tables and deleted paragraphs, which the engine draws as the blocks they contain.
- **`docx/footnote-heavy`** and **`docx/endnote-story`** — `out-of-scope`, cause
  `declared-departure` (observed `unexplained`). The engine reserves the note area at the page
  bottom and reflows the body above it, continues a note that does not fit with the continuation
  separator, restarts footnote numbering at the section boundary as the section states, and draws
  endnotes on a new page of their own with their own separator; the reference splits the same notes
  at its own point, continues its numbering and draws endnotes on the body's page. The engine also
  draws the separator as the stated two-inch fill rule, where the reference strokes it at 0.1 pt,
  and separates a note's mark from its word with a space where the reference glues them.
- **`docx/hidden-run`** — `out-of-scope`, cause `declared-departure` (observed `unexplained`). The
  engine draws neither a run hidden directly nor one hidden through a character or paragraph style
  and marks each hidden in the reading; the reference export draws the hidden text.
- **`xlsx/comment-cell`** — `out-of-scope`, cause `declared-departure` (observed `unexplained`).
  The engine draws the editor's corner comment indicator for a commented cell and names the
  comment's text as not drawn, where the reference draws a comment box at the cell and no comment
  text; the engine also keeps an overflowing cell's text whole and clips it at the cell edge where
  the reference truncates it to the column.
- **`docx/chart`, `xlsx/chart-sheet` (page 2)** — `out-of-scope`, cause `unexplained` or
  `words-agree`. The reference lays the chart out with its own chart engine, so the two charts'
  marks, labels and frame differ. A page the corpus declares a chart page is judged on its
  existence, its size, its declared chart frame and that it is not blank; the pixel fraction is
  recorded and the class target stays the instrument's target, not a pass bar.
- **`docx/chart-workbook`, `docx/chart-unreadable`** — `out-of-scope`. The chart's values live only
  in its attached workbook, or its part cannot be read, so the engine names the chart not drawn on
  its page while the reference draws its own chart.
- **`docx/chart-extended`** — `out-of-scope`. The inline frame takes its stated space in the flow
  even when the reference does not draw the extended chart, so the text after it sits lower.
- **`xlsx/chart-sheet/1`** — `out-of-scope`, cause `words-agree`. The workbook states no column
  widths or row heights, so each side lays its cells out on its own defaults; the cell comparison
  judges the values.
- **`pptx/diagram`** — `outside-quirk`. The reference does not draw the diagram's cached drawing, so
  the engine's shapes, paths and labels have no counterpart in the record.
Every divergence a decision or statement covers attaches to one of them, and each decision states
how many of its kind it accounts for. The first run's generated allowance also carries the
painted-area gaps the drawing work has not closed: the table borders and cell fills on
`docx/report` (pages 1 and 2), `docx/symbols` and `docx/core-symbols` — each `engine-defect`, cause
`unexplained`, with its count and the first divergence's detail in its reason. They are reviewed
allowances, retired by drawing rather than by widening the record's coverage. A divergence a later
run reports without one — or one more of a kind than a decision states, or one the comparison now
shows to be another cause — **fails the run**: a decision attaches to a divergence a reviewer has
judged, and a divergence without one is what the next review reads. The pages a document's own
record says are not a picture claim are reported as not compared rather than as divergences, so
they need no decision and cannot hide one: the run's own summary states how many there are.

The first run's allowance is generated from the run's own output and reviewed in the diff; writing a
hundred and fifty entries by hand is not the plan. `compare -- --generate-decisions` writes one entry
per divergence key into `decisions.json` and one statement per witness document into
`statements.json`, preserving entries for documents the run did not compare; an ordinary run never
rewrites either file.

### Statements

The witness documents the moves record names carry one document-level reviewed allowance beside the
per-key decisions: `statements.json` states a key (`<family>/<document>/document/line-height`), a
count and a reason, and the report prints the `line-height` statement's detail — the record's line
height is a fraction of a point taller than the engine's own for the same face and size, every
recorded page is within the tolerance, the difference accumulates down a long page, and the cause is
not established — and a line of script text is drawn in a face the reference substituted on this
machine, whose advances differ. A statement attaches to exactly the count of unexplained text and
page-count divergences it was reviewed on and covers them; one that no longer attaches, or whose count changed,
is stale and fails the run exactly as a stale decision does. Both mechanisms are reviewed, both must
attach, and both retire when the gap they tolerate closes. A divergence that statement does not
explain needs a decision.

### Cell decisions

The workbook comparison has its own decisions file, `cell-decisions.json`, with its own schema and
its own place in the report's identity. A cell decision states:

```json
{ "document": "xlsx/formulas", "cell": "Calc!B5", "reason": "…", "side": "reference", "cause": "uncomputed" }
```

- `cell` is the **most specific selector that covers the disagreement**: a cell (`Calc!B5`), a range
  (`Calc!B2:B9`), or a function family (`function:VLOOKUP`, which covers a cell whose formula names
  that function however it calls it). A decision covers every disagreement its selector matches.
- `side` is which side the reviewer judged wrong: `engine` or `reference`. A cell the engine refuses
  to compute blames the reference when the refusal is right and the reference answered a value
  anyway, which is why an `uncomputed` decision reads `reference` too.
- `cause` is the reviewer's own word — `uncomputed`, `function`, `value`, `reference-quirk`,
  `formatting` — and is not the comparison's cause, which the report states separately (`value`,
  `uncomputed`, `missing` or `extra`).
- `reason` is why.

A decision that covers no disagreement this run is **stale and fails the run**, exactly as a page
decision does: the cell it was reviewed on agrees now, or the key no longer occurs. A decision whose
document no run declares is stale too. A decision whose document was not compared — the record could
not be read, the document was narrowed out with `--document`, or the record holds no cells for it — is
neither used nor stale: the absence is the stated reason, not a stale judgement. An **unreviewed
disagreement is reported and does not fail the run**: the page gate judges pages, and what the next
review reads is the printed line with the sheet, the cell and both values.

The committed cell decisions are:

- **`xlsx/formulas` `Calc!C2`** — `reference`, `uncomputed`. `CONVERT` is a function the engine does
  not implement, so it answers no value and names the reason; the reference rejects the arguments as
  `#VALUE!`.
- **`xlsx/formulas` `Calc!G2:G3`** and **`function:SEQUENCE`** — `reference`, `function`. `SEQUENCE`
  spills `1, 2, 3`; the reference's function set has no `SEQUENCE`, so it answers `#NAME?` and states
  no spilled cells.
- **`xlsx/formulas-tables` `Errors!A4`** and **`A5`** — `reference`, `reference-quirk`. A bare error
  literal is `#REF!` to the engine and `#NAME?` to the reference, and `SQRT(-1)` is `#NUM!` to the
  engine and `#VALUE!` to the reference.
- **`xlsx/formulas-tables` `Errors!A9`–`A11`** — `reference`, `uncomputed`. Three formulas the engine
  refuses to compute, each with its own sentence: `1+` is not a formula it can read, the structured
  reference names no table, and `SEQUENCE(2000000)` is past its array bound.
- **`xlsx/formulas-tables` `Errors!A13`** — `reference`, `uncomputed`. The formula nests sixty-five
  levels deep, past the engine's depth bound and past the format's own limit of sixty-four, so the
  engine names the bound; the reference has no such limit and answers a value.
- **`xlsx/formulas-tables` `Errors!B1`** — `reference`, `uncomputed`. `CONVERT` is not implemented, so
  the engine names the reason and the page draws the file's cached 7; the reference refuses the
  arguments as `#VALUE!`, which is a different answer to the same cell.
- **`xlsx/formulas-tables` `Errors!A12`** — `reference`, `reference-quirk`. `A12+1` reads itself; the
  workbook iterates for ten passes, so the engine answers the value the last pass computed, which is
  what Excel answers, while the reference reports the circular reference as `#N/A`.
- **`xlsx/formulas-tables` `Records!D2`** — `reference`, `reference-quirk`. A bare table name is the
  table's data body, so `ROWS(Table1)` is 3; the reference counts the header row and answers 4.
- **`xlsx/formulas-tables` `Spill!A2:A3`** and **`function:SEQUENCE`** — `reference`, `function`. The
  same missing `SEQUENCE`, seen in the spilled cells and in the blocked spill that is `#SPILL!` to
  the engine and `#NAME?` to the reference.
- **`xlsx/formulas-families` `Families!B4`** and **`B10`** — `reference`, `value`. The population
  standard deviation of 1, 2, 3 and 4 is sqrt(1.25) = 1.1180339887498949, which is what the engine
  answers, and the reference is a part in 10^13 away from it; its `PMT` is one unit in the last place
  below the annuity formula's own value.
- **`xlsx/formulas-families` `Families!C4`** and **`C5`** — `reference`, `reference-quirk`. The engine
  lifts a condition and a guard over a range and sums what they keep — 7 and 5, which is what
  Excel's dynamic arrays answer — while the reference intersects the range at the formula's own row,
  so it sums the whole range (10) and one empty value (1).
- **`xlsx/formulas-families` `Families!C7`** — `reference`, `reference-quirk`. `INFO`'s `numfile` is the
  number of worksheets in the open workbooks, which is what the engine answers; the reference answers
  the number of open documents.
- **`xlsx/formulas-families` `Families!C14`** — `reference`, `uncomputed`. A column's width is the
  caller's environment, which the engine does not read, so it names the reason and answers no value;
  the reference answers the width it lays the column out at.
- **`xlsx/formulas-families` `Families!C23`** — `reference`, `reference-quirk`. An array lookup value
  answers one block per value, each the whole row of the return array, which is what Excel's dynamic
  arrays answer; the reference pairs the k-th lookup value with the k-th column of the return array.
- **`xlsx/formulas-families` `Families!B20`** — `reference`, `reference-quirk`. `CHOOSE` over an array
  of indexes stacks the ranges it chooses, which is what Excel's array form answers — the sum of both
  ranges; the reference intersects each chosen range at the formula's own row.
- **`xlsx/formulas-families` `Families!H1`, `H2:H3`, `B28:C28`, `B24:C25`, `D25:D27` and `C29`** —
  `reference`, `function`. The reference's function set holds neither `SEQUENCE` nor `LET`, so the
  anchor `H1` spills nothing on its side, the two cells that read it answer `#NAME?`, and the four
  `LET` cells and the array `LET` spills are `#NAME?` there; the engine answers the values the
  format defines. `C29` is `SORT` with a negative sort index, which both sides refuse — the engine
  as `#VALUE!`, which is Excel's answer, and the reference as `#NAME?` because it has no `SORT`.
- **`xlsx/formulas` `Calc!A8:A9`, `Calc!B8` and `Calc!C8`** — `reference`, `function`. Three formulas
  state a future function or one of Excel's two operator-as-call spellings the way a file stores
  them (`_xlfn._xlws.FILTER`, `_xlfn.SINGLE`, `_xlfn.ANCHORARRAY`); the engine computes them and the
  reference's import table holds no entry for those spellings.
- **`xlsx/formulas-written` `Array!J1:J3`, `Array!S1` and `Array!S2`** — `reference`, `function`.
  The produced file carries the caches the writer computed: `SEQUENCE(3)` spilling 1, 2 and 3 across
  `J1:J3`, and `FILTER(A1:A3,A1:A3>9)` answering `#CALC!` at `S1`, which the writer states as the
  cell's value the way a file states any error a cell holds. The reference's function set holds
  neither, so it answers `#NAME?` across `J1:J3` and, reading `S1:S2` as one array, at `S2` too,
  where the file states its own `0` and no result of the errored array reaches it.
- **`xlsx/formulas-witnesses`** — one decision per function or per cell the manifest's witness
  workbook disagrees on, 80 in all, and they fall into four classes. A **function the reference's own
  set does not hold** (`ISO.CEILING`, `NETWORKDAYS.INTL`, `WORKDAY.INTL`, `ARRAYTOTEXT`,
  `VALUETOTEXT`, `FORECAST.LINEAR`, `TEXTAFTER`, `NUMBERVALUE`) answers `#NAME?` there and the
  engine's value stands. A **logical answer** (`ISBLANK`, `ISERROR`, `ISNA`, `ISLOGICAL`,
  `ISNONTEXT`, `ISNUMBER`, `ISTEXT`, `ISEVEN`, `ISODD`, `EXACT`, `NOT`) is `TRUE`/`FALSE` to the
  engine and `1`/`0` in the reference's export, which states a logical as a number. A **difference in
  the last digit of the double** (`ERFC`, `IRR`, `XIRR`, `NPV`, `NOMINAL`, `EFFECT`, `PDURATION`,
  `PPMT`, `NPER`, `CUMPRINC`, `STDEV.P`, `STDEVP`, `STDEVPA`, `TAN`, `IMSQRT`, `IMTAN`, `IMPOWER`)
  is the same quantity computed by two routes, which the fifteen-digit rule then shows as a unit in
  the last place. And an **Excel rule the reference reads differently**: `CELL`'s address without a
  sheet, `ERROR.TYPE` answering instead of propagating, `PERCENTRANK`'s truncation, a year below 1900,
  `DAYS360` and `YEARFRAC`'s day count, `INFO`'s `numfile`, a text argument where a number is
  expected, the Treasury bill day count, `ADDRESS`'s sheet separator, and an error argument the
  reference answers with a value or `#VALUE!`. Each decision states its own reason, and the file is
  the record.
- **`xlsx/pivot` `Report!A2:B7`** — `reference`, `reference-quirk`. The reference regenerates the
  pivot table from its cache on load rather than drawing the stored displayed cells, so its table
  starts one row higher, labels the grand total `Total Result` and holds no cell at the stored
  table's last row; the engine answers the stored displayed cells.

## Running it

```
cargo test --test oracle -- --ignored --exact compare
                                     # compare, print the report, write the evidence
cargo test --test oracle -- --ignored --exact measure
                                     # print the calibration's numbers
cargo test --test oracle -- --ignored --exact compare -- \
    --library <file>                 # still digest-checked
cargo test --test oracle -- --ignored --exact compare -- \
    --document docx/report --document xlsx/formulas
                                     # the Office half, on the documents it names
cargo test --test oracle -- --ignored --exact compare -- \
    --generate-decisions             # generate decisions.json and statements.json for review
cargo test --test oracle             # the ordinary suite runs the Office comparison and its controls
```

`--document <id>` narrows the Office half to the documents it names, so the pipeline can be
exercised on a corpus of its own; an id the corpus does not declare refuses the invocation. A
decision for a document the run did not compare is neither used nor stale: nothing about it was
judged. No `--document` compares every document the record names.

The contained rasteriser is not a program of its own: it is the `pdfium_child` mode of the same test
binary, which the comparison spawns once per document. `--helper <file>` names a program of the
caller's own instead, run as it is.

The oracle's own tests need neither PDFium nor LibreOffice: the controls, the calibration's
consistency, the digest check, the stale-decision check and the whole Office half run without
either. The Office comparison and its controls run in the ordinary test suite, so every change
exercises it; the Office half runs on a machine whose faces' files match the record's, and a machine
whose set differs prints the Office families as not compared with the reason. A machine with no
rasteriser prints the PDF half as `pdf: not compared — <reason>` and still passes when the Office
pages were compared — an ordinary `cargo test` run must not require PDFium.

The exit code is the verdict: `0` when the mechanism held — something was compared, or every family
was explicitly reported as not compared (printed as `verdict: NOT COMPARED`, neither a pass nor a
failure) — including a run whose PDF half was skipped because the rasteriser is absent or whose
Office half was not compared because this machine's faces are not the record's; `1` when the run
failed — no page or cell compared and no reason stating every family as not compared, a control that
did not fire, a stale decision, statement or cell decision, a divergence no decision or statement
covers, a pixel fraction higher than the recorded one, a document the record covers that the engine
refused to render, the outside tool produced nothing, the outside tool drew pure background where
the engine drew ink, the outside tool could not be driven at all (a library the caller named, or a
helper it named, that is not there), or it answered in a shape this comparison does not know; `2`
when the invocation cannot mean anything — a different rasteriser digest, a rasteriser, calibration,
decisions, statements or cell-decisions record that does not hold, a record that holds no pixel
fraction for a compared page, or an evidence directory that is not this tool's own. `--root` and
`--evidence` are independent: an explicit `--evidence` wins whichever order the two appear in.

"The outside tool produced nothing" is judged by its output, not its exit code: it produced
nothing when it answered with no pages at all where the engine holds pages, or with a page of pure
background where the engine's page carries ink. Either is a mechanism failure, not a divergence. A
page-count difference between two non-zero counts is a page-count divergence, not a mechanism
failure. A document the outside tool aborts on does not kill the run: the run reports it as not
compared and continues.

`--measure` is not a run: it prints the numbers a re-calibration is written from, and it fails when
any page of the fixed set could not be measured, because a calibration written from part of the set
would claim more than it measured.
