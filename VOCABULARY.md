# The engine's vocabulary

`vocabulary.json` is the one statement of everything the engine enforces and prints. It is
embedded at build time (`include_str!`) and read through `src/vocabulary.rs`. The faces are not
vocabulary but assets: `assets/NotoSans-Regular.ttf` is the writer's own face, and `assets/fonts/`
holds the rest of the set the crate carries — the four members of each metric-compatible counterpart
(Liberation Serif, Liberation Sans, Liberation Mono, Carlito and Caladea), the face of each script
group, and the math face. All are embedded the same way and drawn with only after the faces the
document and the machine supply have been tried — `src/font/set.rs` is the one statement of that
order, and `src/font/carried.rs` of which face stands in for a family the set does not hold. Each copy
carries its licence beside it (`NotoSans-LICENSE.txt` beside the Noto Sans faces,
`NotoSansMath-LICENSE.txt` beside the math one, `DejaVu-LICENSE.txt` beside DejaVu Sans,
`Liberation-LICENSE.txt` and `Carlito-LICENSE.txt` beside the two families under the open font
licence, and `Caladea-LICENSE.txt` beside the one under Apache), and the programs the layout's width
tables are measured from are recorded, with their licences and notice files, in
`assets/docx-layout/sources.json`. `assets/shape-definitions/` carries the standard's published
preset shape definitions verbatim, with the licence, notice and digest that state where they came
from (`sources.json`).

## The sections

| Section | What it states |
|---|---|
| `rules` | The shared writer/reader rules. It is kept as data, not restated as a typed graph: the code that reads a rule adds the view it needs. |
| `reading` | The bounds and constants of the reading surface: the prefix a caller peeks, the input size a caller caps, the pictures a caller delivers and the text a caller spills, the page-text floor, the crop-box slack, the raster envelope (target, quality, scale ceiling) and the raster decode envelope applied to an embedded image. |
| `reading_order` | The thresholds a PDF page's text order is reconstructed by: the duplicate-draw tolerance, what makes a column prose and a line one of the whole block, the narrowest gutter, the baseline band, the spacing that sets a page's own line apart from a column, the balance two columns must keep, and the length and aspect that make a drawn line a ruling line. They are not bounds. |
| `limits` | The reader and producer caps: the ZIP entry, XML depth, Word table/style/field/link, Excel range-probe, chart, number-format, PDF mark/field/catalogue, edit-work and multi-file bounds. Three of them — `pdf_catalogue_max`, `pdf_catalogue_chars_max` and `edit_work_max_code_units` — are vocabulary values nothing re-derives. |
| `engine` | The bounds the engine states for itself: the paragraph-, template- and object-nesting caps, the copies and bytes a fill may add, the gaps of one name a fill names, the depth of the object graph the PDF body scan builds, the bytes one look at what comes next may inspect, the bytes one PDF stream chain it decodes may expand to, the columns a table row may state and a PowerPoint table's grid is read over, a page's reading-order characters, drawn lines and candidate gutters, the longest fault one part's reader prints, the three an equation's walk is bounded by — its depth, the elements its tree may hold and the characters its linear form prints — and the bounds a formula's evaluation is held to, from its nesting to the longest defined name a workbook may state. Each entry's own doc states the value and what it counts. |
| `render` | The page renderer's bounds: the pages one call may produce, the page a document may state, the things one page may draw, the names one report line lists, the bytes its page rasters and the pictures they embed may hold, the bytes of picture parts it reads and of a package it reads, the elements one part's tree may hold, the tab stops a paragraph may state and the tabs it may hold, the line band, the gap that makes a space between two runs, the smallest box that counts as a picture, the bounds a font file is opened and parsed under (files discovered, their size, tables and glyphs, collection faces, composite depth, what a process and a document keep parsed, the decisions one document keeps, and the faces one page may draw in), and the three the shaper states for what a face's own layout tables may make of one unit. The picture's long side and scale ceiling stay in `reading`, where the raster envelope already lives, and name the renderer as a second enforcer; so does the largest side a picture a page embeds may claim, which the reading applies before it decodes an image and the renderer before it embeds one. Each bound's doc states the value and the reason it has that value; the three thresholds a line or a picture is grouped by are stated data rather than limits, and the restatement scan names them. The shape renderer's guide-formula depth, custom path commands, group nesting, arrowhead size, picture-tile, curve-step, reflection-strip, alpha-step, gradient-stop and effect-entry bounds are stated with them. |
| `page` | The one canvas the renderer draws a document that states none on, and the paper sizes a workbook's `pageSetup` names: the default width, height and margin, where a header and a footer stand from the page's own edges, the default column width and row height in twips, the `paperSize` codes that mean this page, and the other codes' sizes. It is stated data rather than a bound, so it is not classified in `enforced`; the rendering half is its only reader — a created PDF's page is the `create` section's — so one page size is stated once. |
| `create` | The layout a created PDF lays its content out with, and the fragments its Word-only refusal is composed from. `heading_size_points` states one point size per level of `rules.heading_levels`, and the list of levels stays in `rules`, its one home; a crate-side test holds the refusal sentence to it, so neither can drift. `pdf_page_width_pt` and `pdf_page_height_pt` state the page a created PDF is laid out on, apart from the rendering canvas so a change to one cannot move the other. `word_only_features` holds the words a block, a footnote, a running header and a running footer are named by; they are not marks — the sentence they are interpolated into is — but the restatement scan reads them too, so a fragment spelled in code fails it. |
| `namespaces` | The namespaces the engine recognises, each with the name the engine calls it, the conventional prefix the crate's own names are written in and every URI that means it: the transitional spelling first and the strict spelling of the same vocabulary second where the format states one. Several namespaces — the package relationships, the content types, the spreadsheet vocabulary — are spelled with the default declaration, so the table states the name the engine calls each and a walk matches that rather than a prefix; `src/names.rs` is where a part's own declarations are resolved through it, and where what the engine does with a name it does not recognise is stated. It is stated data rather than a bound, so it is not classified in `enforced`. |
| `marks` | The fixed words, labels, templates and note fragments a reading, an operation or a rendering prints, by key, each with the producers that print it. `{name}` placeholders are replaced with `Marks::format`. A mark the `rules` section already states (a Word tracked-change or chart label, a peripheral part's kind, a PDF form word) is not repeated here: `src/vocabulary.rs` reads it from `rules` under its key. A note with no values ("the workbook declares no sheets") is a fixed sentence and lives here; one that interpolates values is composed at the reporting site from this section's fragments and marks. |
| `derived_marks` | The `rules` sections whose values are printed marks (Word marks and their chart labels, slide labels, PDF form words and field kinds, metadata keys, and peripheral parts), each naming the producers that print them today. The Word marks and peripheral parts are printed by both halves — a reading labels them and a Word edit names them in a refusal — and so are the presentation marks and slide labels, which a presentation edit names in a refusal and prints for a slide it could not read. The PDF form words and field kinds and the metadata keys are the reading's alone; a chart's labels live in `docx_marks`, so both halves print them. They live in `rules` as request vocabulary; this section says they are marks too. |
| `enforced` | Who enforces each entry of `reading`, `reading_order`, `limits`, `engine` and `render`: `reading`, `writing`, `rendering` or `caller`. An entry may name more than one, because one number can be enforced in more than one place. `reading_order` holds thresholds rather than bounds, but each is still applied by a side and classified here. `rules` stands for the whole rules section, which is request vocabulary rather than a bound. |

The four families are not in the file: `Family::ALL` is their one home, and every operation and
result names them through `Family::as_str`.

A workbook's formula evaluation states its own reasons and marks in this file, read through `Marks`
like every other sentence the engine prints: the `formula_reason_*` entries are the reasons a formula
cell has no value. The formula bounds are read by `src/formula/`, which all three halves run —
the reading, the writing (a produced workbook's caches) and the rendering — so `enforced` names all
three for each of them.

The writing half's marks have their own namespaces: a refusal or a value an edit names is an `edit_*`
mark (a presentation edit's are `edit_pptx_*`; a sentence it shares with the Word edit keeps that
family's key), a note or a loss it raises is a `note_*` mark, and a refusal of a request's shape is a
`surface_*` mark. A PDF page action's refusals and its one note are `pdf_page_*`, the three drawing
actions' own refusals are `pdf_text_*`, `pdf_image_*` and `pdf_form_*` (the image-size sentences are
shared with the OOXML arms and live under `edit_*`), a created document's own sentences are `create_*`,
and a template fill's own refusals are `fill_*`; a `note_*` mark is a note in the answer's note list
rather than a refusal. A third-party library's own reason is not a mark — the sentence that quotes it
is, and the library's message is carried as a value. A sentence two surfaces share keeps one key rather
than a copy: an unreadable sample is `edit_open_unreadable`, a wrong family is `edit_wrong_family`, a
structure where one value is expected is `surface_value_structure`, and the word JavaScript prints for
a value that is not one is `surface_object_value`. A write that fails after it created files and cannot
remove one is `write_leftover`, whichever half was writing; a part name the writer is handed twice is
`write_part_duplicate`, a guard no request can reach (`package.rs` states why); and a face whose
licence does not allow the produced file to carry its text is one `write_face_*` mark per licence the
`OS/2` table states, because the sentence a reader needs is what the licence forbids rather than the
bits it sets. The reading's marks keep their own prefixes (`pdf_*`, `block_*`, `chart_*`, `xlsx_*`,
`docx_*`, `legacy_*`, `unshown_*`, `pptx_*`, `word_*`, `number_*` and `render_*`) and share `note_*`,
`reason_*` and `engine_failed` with the writing half, so a key rather than a prefix keeps the two
halves' sentences apart. Both halves also print the panic fallback `engine_failed` and the Word marks
`rules` states. A sentence an edit or a fill prints that no case reaches is recorded in
`test_support/coverage.rs`'s writing ledger — one entry per reason, naming every mark that reason
covers — exactly as a reading mark no generated document states is recorded there.

A document cannot write into what the engine prints: a line break and a control character inside an
attribute value are legal XML, and a sentence that carried one would span lines or drive the terminal
that shows it. Every value a document supplies to a sentence the engine composes — a refusal's reason,
a part's name in a note or a render line — is folded once, where the sentence is built: the rule, and
the fold, are `support::sentence_value`'s. A reading's content is not a sentence: a cell's value or a
sheet's name is delivered as the document states it, folded only to one line.

A bound is stated once, in this file, and read by the code that enforces it; a bound whose consumer
has not landed yet is stated ahead of it, so a caller and the engine agree on one number from the
start. No reading bound or printed mark is restated in code. The one exception is an
implementation's own loop bound, such as the most name suffixes the collision guard tries: it
bounds a loop rather than a reading, so it lives beside the loop and is named in the test's
reviewed list.

## Who enforces what

The `enforced` map is the reading of every bound and every `reading_order` threshold:

- the **reading** enforces its own raster target, quality and scale ceiling, its page-text floor,
  its crop-box slack, the raster decode envelope it applies before decoding an embedded image, the
  page-order thresholds it reconstructs a PDF page's text order by (the `reading_order` section),
  and every `limits` cap it applies — the ZIP entry, XML depth, Word table/style/field/link, Excel
  range-probe, chart, number-format and PDF mark/field bounds. Each is read through the typed field
  (`vocabulary().limits.<entry>`), so changing the JSON changes the reading; a test holds every
  entry the crate's own halves enforce to being read by such a field access (whether the enclosing
  statement consumes the value is a review question);
- a **caller** owns the gates above the reading: the prefix a read caller peeks, the input size it
  refuses, the pictures it delivers and the text it spills. It also owns the rasterize caller's
  ceiling on a requested page size. The reading itself applies no input-size bound and clamps no
  size or scale a caller explicitly asked for;
- the **writing** half owns the edit-work bound, the engine's own paragraph- and template-nesting
  caps (`engine.paragraph_nesting_max`, `engine.template_nesting_max`), the template-repeat cap
  (`engine.template_repeat_max`, the most section copies one fill adds beyond the sample's own), the
  text those copies may add (`engine.template_fill_max_bytes`), the gaps of one name one fill names
  by their paths (`engine.template_missing_max`), the depth of the object graph the body scan builds
  (`engine.object_depth_max`), the most a container's bytes may decode to
  (`engine.container_decode_max_bytes`), the bytes one look at what comes next may inspect
  (`engine.scan_look_bytes_max`), and the four request numbers the crate refuses as usage failures:
  the most columns a table row may state as a `length` without holding cells
  (`engine.stated_columns_max`), the most inputs one merge may name, the most bytes one merge may
  read, and the most parts one split may produce. The corpus holds no case for them, so each is
  read from the vocabulary and pinned by the crate's own tests;
- the **rendering** half owns the page-renderer bounds: the pages one call may produce, the page a
  document may state, the things one page may draw, the names one report line lists, the picture and
  package bytes, the part elements and tabs, the line band, the gap and the smallest picture, the
  font bounds the layer it draws with applies, the glyphs one page's programs may state, the three
  the shaper applies to what a face's layout tables state, and the two bounds on how much of a
  machine's faces a process keeps — `enforced` names each entry. Each bound's own doc states the
  value and the reason it has it; which face draws a given unit is `src/font/set.rs`'s rule, and how
  a page is surveyed, planned and drawn — including what each `render_face_*` names — is
  `src/font/pdf/draw.rs`'s. The picture's long side and scale ceiling are the reading's raster
  envelope, which the renderer enforces too, so those two entries name both sides; the line band, the
  gap and the smallest picture are the record's thresholds too, and the oracle's extractor reads the
  same entries. The reading's own per-entry archive bound (`limits.zip_entry_max_bytes`) is enforced
  by both halves as well, since a renderer draws the package the reading would read. The package's
  total is the renderer's own, not the PDF decoder's container ceiling: a rendering holds a whole
  package at once, so its bound sits where a modest machine still has room, and it fires before the
  process is at risk;
- the **page** section is stated data rather than a bound, and the rendering half is its only
  reader: the page a document that states none is drawn on (`page.width_pt`, `page.height_pt`,
  `page.margin_pt`), where a section that states no margins stands its header and its footer
  (`page.header_pt`, `page.footer_pt`), the column width and row height a workbook that states none
  is drawn with (`page.column_width_twips`, `page.row_height_twips`), and the paper sizes a page
  setup names (`page.a4_codes`, `page.sizes`). A PDF the engine creates states its own page in
  `create.pdf_page_width_pt` and `create.pdf_page_height_pt`, so the two canvases coincide today and
  are two decisions: a change to one cannot move the other;
- `rules` is enforced by the writing half and by a caller, which may validate before it builds a
  request.

### The PDF bounds, and what justifies each

A PDF file pdf-lib reads and edits is never refused where pdf-lib itself does not refuse
or fault on it, and `PARSER.md` enumerates the whole of its tolerance — one shape per
entry, with what each side does — so that this section's bounds can be read against it. The bounds
recorded here are bounds on the engine's own cost, not on the file, and each is recorded with the
measurement or the argument that fixes it. The writing half enforces three more numbers on a PDF —
the most inputs one merge may name, the most bytes they may hold, and the most parts one split may
produce — and those are usage refusals a caller can fix, so they are stated with the request caps
rather than here. A reading that would otherwise cost the square of the file's length is not bounded
but remembered instead: the recovery scan's record of the tail (`PARSER.md` §3.4) is what keeps a
file of never-ending streams to one pass over it.

| bound | value | why it cannot refuse a file pdf-lib reads |
|---|---|---|
| `engine.object_depth_max` | 30 000 | Past it the scan keeps an object as the bytes it states — never refusing the file — so the bound costs nothing a reader can see. pdf-lib's own parser gives up in the same place: measured, a page dictionary holding a value nested 20 000 arrays deep is parsed and its page turned, one nested 30 000 is kept as the bytes it states, page and all, and the point between them is the runtime's own stack rather than a number. The bound sits above the deepest depth measured to parse, so nothing pdf-lib parses is carried here. A bound low enough for the language's own clone and drop to survive it was rejected on that evidence: it would carry a page pdf-lib turns. So the depth is not kept away from the language's recursion by this number — the walks are, and `writing/pdf/graph.rs` states that rule. |
| `engine.container_decode_max_bytes` | 4 294 967 296 | A stream's filter chain applies stage by stage, so a chain of expanding filters multiplies rather than adds: a `RunLengthDecode` stage states up to sixty-four times its input, so five of them over two bytes state 2.1 GiB and a sixth states 135 GiB. The ceiling is the most a typed array holds, which is where pdf-lib's own decoder throws — measured, a five-stage chain decodes to 2.1 GiB in seconds, and a six-stage one, which would decode to 135 GiB, spends tens of seconds and produces too, its decoder having given up at that wall. The filters that expand — `FlateDecode`, `LZWDecode` and `RunLengthDecode` — count their output while they produce it, so a stage past the ceiling is abandoned rather than built, and its buffer can reserve up to twice the ceiling before it stops, a worst case of how the buffer doubles rather than a measurement (`LZWDecode` caps its reservation at the ceiling). `ASCIIHexDecode` builds its whole output too, but only shrinks its data, so its peak is no larger than the stage before it. `ASCII85Decode`, through the object model, builds its whole output and is measured afterwards, and a `z` states four bytes, so one stage of it can build four times the bytes it was given before the ceiling is consulted. What the ceiling does not do: it is 4 GiB, past what a small host holds, so a container at the ceiling is still an allocation failure there, and an allocation failure is not a panic the engine contains; and a chain's next stage holds that output while it builds its own, so a container at the ceiling can cost twice it. A container past it is not decoded here either, so it is carried rather than the file refused. A container in the corpus never reaches the ceiling; the bound's own witnesses are the crate's tests, which inject it (`writing/pdf/lzw.rs` and `writing/pdf/scan.rs`). The ceiling is held as a `u64` because it is past what a 32-bit `usize` states. |
| `engine.page_order_chars_max` | 65 536 | A page's reading order is reconstructed from where its characters sit, and the reconstruction is bounded by this count. A page past it is delivered in the order its content stream states, which is what the pass produces, so the bound costs a reader a better order on a page no real document holds and never refuses or drops a character. It is not a cap on a page's text: the text is delivered whole either way. What a page at the bound costs is stated in the page-order module's own doc. |
| `engine.page_rules_max` | 3 000 | The drawn lines one page may keep while deciding whether it is tabular — a dense ruled table many times over. A page past it cannot be ruled out tabular, so it keeps the order its content stream states, and a crafted page's drawn paths cost a bounded amount of memory. |
| `engine.page_order_bands_max` | 64 | The candidate gutters one page may measure — well past the gutters of a five-column page and of a page holding several tables. Each one costs a pass over the page's lines, so this is what bounds the sweep's work on a page of many aligned wide gaps; a page past it establishes no layout and keeps the order its content stream states. |
| `engine.scan_look_bytes_max` | 512 | A look at what comes next inspects at most this many bytes of its own, so a body built of long comment or digit runs costs at most 4 096 byte-reads per byte of the file, and every other shape costs the file's own length except a container whose entries all name one offset, which costs the entries the file states (`PARSER.md` §3.18) — a stream's recovery scan included, which reads to the file's end and is remembered rather than bounded: a recovery that finds its marker ends the stream where the walk resumes past it, and the first one that reaches the end without balancing records the tail, so every later one inside it reads nothing and is answered by two lookups, except one that begins inside a recorded keyword, which reads the tail once itself (`PARSER.md` §3.4). An exhausted look is not a refusal — it answers "not here" and the walk steps one byte on, which is what pdf-lib does — so the bound costs no file, and no body walk has a budget of its own to refuse one with. Measured: with the look bound lowered to sixteen bytes, every corpus file still reads; 512 is thirty-two times that. |

A separate rule, not a bound, is that no value a file states is ever cloned or dropped with the
language's own recursion — a stack overflow is not a panic the engine's containment can catch, so a
walk that recursed over a file-stated value would abort the process rather than answer.
`writing/pdf/graph.rs` is its one home: it states the rule, the helpers that keep it, and what guards
it and what cannot. The field tree's cycle stop is the one walk that ends on a shape rather than a
depth: measured, pdf-lib dies with `Maximum call stack size exceeded` on a field whose kid list
or parent link returns to itself, where the engine ends the cycle and answers (`PARSER.md` §5.17).

No bound stands on the highest object number the writer can state or on the depth of the page tree:
pdf-lib reads and edits a file stating either, and the page-tree walk keeps its own stack, so a
tree's depth costs heap and the nodes it visits rather than the process's stack. The container ceiling
above is the typed array's own limit, the wall pdf-lib hits rather than one of the engine's
choosing.

The reading half states no nesting bound of its own: the structure reader's object reader is the one
that decides, so the table above states no bound a reading applies. Its page-tree walk is iterative
and bounds nothing, which is why a tree nested thousands of levels deep is answered. The table's one
nesting number, `engine.object_depth_max`, bounds the object graph the *writing* half's PDF body scan
builds. What the reading half answers and what it leaves open is stated in the crate's own claim
(`src/lib.rs`). The walk that carries a page's inherited resources, reports the pages the reader
declined and pairs the text pass's pages with the tree's is `src/reading/page_tree.rs`, and
`tests/pdf_page_tree.rs` witnesses it on the two-mebibyte stack a caller's thread runs on.

Two spill numbers are deliberately separate because they bound different things: `text_spill_bytes`
is the read caller's budget for its whole composed answer, in bytes, and `text_spill_chars` is the
inbound caller's cap on the extracted text it inlines, in characters. Neither is the reading's.

### The page-order thresholds, and what fixes each

The thresholds that decide the order a page's text is delivered in are the `reading_order` section's;
`src/reading/page_order.rs` states the rule they measure. They are not bounds — no input is refused
by one — but each is read by the reading alone, which is what `enforced` says of it.

They sit apart from `reading` because that section states the bounds the reading applies to an input,
and these decide the delivered text; they sit apart from `engine` because that section holds caps on
the engine's cost.

| threshold | value | what it decides |
|---|---|---|
| `reading_order.duplicate_draw_pt` | 0.5 pt | How far apart two draws of the same text may sit and still be one draw. |
| `reading_order.min_lines_per_column` | 5 | The fewest lines a column must hold before it is taken for prose. |
| `reading_order.min_words_per_line` | 5 | The fewest words one of those lines must average. |
| `reading_order.prose_fill` | 0.6 | The share of a column's width its lines must fill, on average. |
| `reading_order.min_gutter_em` | 1.2 | The narrowest vertical whitespace that may be a gutter, in multiples of the page's own type size. |
| `reading_order.line_band_em` | 0.45 | How far two characters' baselines may differ and still be one line. |
| `reading_order.spanning_line_share` | 0.8 | The share of the text block's width a line must cover, as one stretch of text, to be a line of the whole block — a title, an abstract, a note — rather than one column's. |
| `reading_order.detached_lines` | 3 | How many of a column's own line spacings a run of its lines may stand from the rest and still belong to it. |
| `reading_order.column_balance` | 0.5 | The share of the widest column's width the narrowest one must reach. |
| `reading_order.min_rule_em` | 3 | The shortest drawn line that counts as a ruling line, in multiples of the type size. |
| `reading_order.rule_aspect` | 8 | How much longer than it is thick a *filled* path must be to be a ruling line rather than a filled area. |

`Marks::printed(Producer::Reading)` and `Marks::printed(Producer::Writing)` enumerate the marks the
given producer prints; a mark both halves print (a Word mark, a chart label) appears in both and says
so in `printed_by`, and the reading ledger witnesses it. `printed_by` says which producers print a
mark.

The three ledgers in `src/test_support/coverage.rs` are the corpus's own account of that: every mark
a reading prints is witnessed by a recorded reading or recorded unproducible with its reason, every
mark only the writing half prints is witnessed by a recorded case's answer or recorded unreached
with its reason, and every mark the renderer prints is witnessed by a rendered corpus page or
recorded unrendered with its reason. The development tree's coverage checks compare them against the
recorded baseline and the corpus, in both directions — a mark recorded as not produced must not be
one a recorded answer prints — so a mark added without a witness is a failing test rather than an
invisible gap.

## What is deliberately not here

- **Product prose.** The model-facing description, the argument schema, the answer rendered around
  a result and its phrasing belong to the caller, not the engine. What the engine prints itself —
  a refusal's reason, a note, a loss — comes from this file, so a caller renders those sentences as
  they stand rather than rewording them. `rules` carries a few strings a caller uses;
  they are not the engine's business, and no test here reads a caller's sources.
- **A sentence the reading composes.** A note that interpolates values ("slide 3 could not be
  read") is composed at the reporting site from this file's fragments and marks, not stated whole.
  A note with no values is a fixed sentence and is in `marks`, so a restatement of it in code fails
  the scan.
- **A sentence the caller composes from a reading.** The no-text sentence, the spilled-text note
  and the sentence about pictures left out are chosen by the caller from what a reading returned,
  so they are the caller's prose.
- **Error descriptions and class tokens.** A `RenderError` variant's sentence and the
  `usage`/`internal` class are the engine's typed contract, which a caller may word itself; they
  are not the reading's printed marks.
- **Structural characters.** Separators (`", "`, `" | "`), indentation, tabs, a plural `"s"` and
  single characters are formatting, not marks.
- **A decoder's algorithm constants.** A number-format value limit or a date epoch is part of the
  decoder that uses it, not a bound the engine states.
- **Format knowledge.** Magic bytes, part names, extensions and XML schema words are the reader's
  own knowledge of a format, not vocabulary. Where such a name or number happens to equal a mark or
  a bound, it is listed once in `tests/vocabulary.rs` with its reason, not exempted by a blanket
  rule.
- **The corpus.** `src/test_support/` is generated test data — the one home of the document
  builders, shared by the crate's tests and the harness. Its document names and round numbers are
  not the engine's statement of a bound, so the restatement scan does not read it.

## The restatement check

`tests/vocabulary.rs` scans the crate's `src/` and its layout data for a literal that repeats a
limit or a mark and fails on a match. It reads:

- every `.rs` file under `src/`, including `src/vocabulary.rs`, except the generated corpus under
  `src/test_support/` and the formula library's function files under `src/formula/functions/`
  (Excel's own function semantics — an argument position, a radix, a calendar constant — rather than
  a bound the engine enforces), stopping at a `#[cfg(test)]` module. The function library is still
  scanned for the engine's own `formula_*` bounds, so a bound hard-coded there is not invisible;
- the layout data files under `assets/docx-layout/` — `widths.json`, `more_widths.json`,
  `arabic_widths.json`, `unicode.json`, `east_asian.json`, `constants.json` and `modules.json` — and
  the records that ship with them (`sources.json`, whose numbers are counts of programs and code
  points, and `moves.json`, whose numbers are the widths, line metrics and code points that moved) —
  as data: a value is a finding
  when it equals a vocabulary bound **in the same unit** *and* the quantity the data states for it
  names the same thing the bound's key does. A numeral that coincides with a bound of another
  quantity or another unit is not a restatement (a width in thousandths of an em is not a page count
  in pages, a pass cap is not a raster scale, and a module's version number is not a bound at all).
  The source scan keeps its reviewed `EXEMPTIONS` entries, each stating what its number counts as
  well as why it is exempt, and a test holds each of them to the same rule: a quantity that names the
  colliding bound's quantity would fail it. The entry is the one home of both the exemption and its
  quantity;
- a string literal's value — normal, byte or raw, with escapes decoded where they apply — compared
  exactly with a mark; a one-word mark included;
- a decimal numeric literal in code whose value is one of the vocabulary's bounds — every entry of
  `reading`, `limits`, `engine` and `render`, except the three `render` thresholds the section table
  names as stated data rather than limits. Every bound is scanned; there is no size threshold. The
  `reading_order` section is not scanned: its entries are small numbers that coincide with literals
  stating something else entirely all over the crate, so a scan would report restatements that are
  not ones. Each is read through its own accessor, which is what holds it.

The mark set is the `marks` section plus the `derived_marks` sections of `rules` a reading or the
writing half prints (`ppt_marks`, `ppt_slide_labels`, `pdf_form_words`, `pdf_field_kinds`, each
`docx_marks` example, each `docx_peripheral_parts` kind that names a part of its own, and each PDF
metadata field's key), plus the fragments the `create` section states for its Word-only refusal,
which are composed into a sentence rather than printed on their own. The marks read from `rules` are
therefore scanned in their one home. The `marks` section includes the fixed note sentences, so a
restated note fails the scan; a note the reader composes with values is composed from fragments and
is not a whole sentence in the set. A rule that is request vocabulary — an alignment, a size, a
header or footer part the engine asks for — is not a printed mark and is not scanned.

Two reviewed lists carry what a test needs named rather than read, each entry tied to the file or
bound it covers:

- `FORMAT_NAMES` — the names a file needs as format knowledge: an extension, an Info dictionary key,
  a Word package part, an annotation subtype, an element or placeholder name, a value or attribute
  name an edit's request states. A name is an exact literal, so the file that matches the format is
  the scope; each still collides with a vocabulary mark, and a test fails when an entry stops
  colliding, so the list cannot rot into silence;
- `EXEMPTIONS` — the constants a file states that coincide with a bound without being one. Each names
  the one file and value it covers, how many occurrences of it the file states, what the number
  counts, and why it is not a restatement; entries for one file and value are summed into one
  exemption. A number the layout port states also carries its quantity, and a number whose quantity
  names the same thing a bound's key does is that bound restated, so it must be read from the
  vocabulary instead — the column bound the layout shares with the rules is read that way, not
  exempted.

Neither silences the check wholesale: a coincidence in a file that does not state the value fails
until it is added with a reason. Because the scope is the file, the value and the number of
occurrences its entries account for, a further literal of an already-exempted value in that file is a
restatement until it is reviewed into the entry — the list cannot mask a bound restated beside a
constant it already covers. The mark check does not fire on a format name, nor the number check on a
specification constant, and the same word or number in another file still fails. The number scan is
deliberately a cheap heuristic — file, value and count, with no site — so a rename or a reformat never
fails it. The number check scans `reading`, `limits`, `engine` and `render` apart from the three
`render` thresholds the section table names as stated data, and does not scan `reading_order`, whose
entries are thresholds rather than bounds; a cap restated in code therefore fails wherever it lives.

What it cannot see, and why that is recorded rather than fixed:

- `tests/` and the `#[cfg(test)]` modules: a fixture's round numbers and expected strings are not
  the engine's statement of a limit, and a formatter test necessarily spells a mark to exercise it;
  a test that needs a bound reads it from the vocabulary;
- comments: line and block comments are removed, so a mark in a comment is prose, not a finding;
- a mark embedded in a longer literal: the literal's whole value is compared with a mark, so a mark
  that is only part of a string is invisible;
- hex, octal and binary literals, and values computed at run time;
- a restatement that replaces a reviewed occurrence of the same number: the count is the scope, not
  the purpose, so the scan cannot tell a specification constant from a bound written over it;
- an escape other than `\n`, `\t`, `\r`, `\0`, `\\`, `\"`, `\'` or `\u{…}`: it is left as written,
  so a mark spelled with `\xNN` is invisible;
- any other crate and a caller's sources;
- a synonym in a quantity: an exemption states what its number counts, and the rule that a number
  coinciding with a bound must count something else decides "the same quantity" by matching words of
  the bound's key inside that phrase. A phrase that says "extent" where the key says `length` passes
  a restatement the rule means to catch, and one that happens to share a word with an unrelated
  bound fails spuriously; the quantity is reviewed prose, so a reviewer is the check;
- coincidence: a literal that happens to equal a limit fails whether or not it was meant as one,
  which is the intended strictness.

## Standing alone

`tests/standalone.rs` holds the crate's standing-alone check in two halves. The ordinary run carries
the fast half, `the_crate_stands_alone`: every path the crate's own manifest names and every
`include!` path its sources spell lands inside the crate, no source names the development-only tree,
and the files the build embeds are present. The isolated build is the slow
half and runs on demand, because compiling and testing the whole crate in a copy costs far more than
the rest of the suite. It builds and runs the crate's own tests in a temporary copy that holds only
the crate's files — no development-only target, no workspace outside it — so "the crate
stands alone" is a build, not a textual claim. The copy drops the delimited block of development-only
targets from the manifest, because their sources are not copied: that is the one stated exception to
"the crate builds and tests with nothing but its own files", and it is why a path stated there is out
of the check's scope — it never participates in the copy's build. The manifest carries its own
`[profile]` tables, so the copy's nested build runs at the same optimisation as the ordinary one.

Before building the copy, the test asks one question of the manifest the copy is built with: does
every path it names land inside the copy? A `path` key counts, whatever table states it — a
dependency of any kind, a patch, a replacement, a workspace dependency, a target — as does a
`workspace` key naming a workspace root, a `build` script, and the manifest's own workspace
`members`, `exclude` and `default-members`. A path is resolved rather than matched as text, so it
does not matter whether it is absolute or relative, how it is quoted, or that it leaves and comes
back; a path that lands outside fails before the build starts, naming the key, the path as written
and where it landed. The same statement is applied to the `include!`, `include_str!` and
`include_bytes!` paths the copied sources spell. `tests/common` holds it once, as `reaching_outside`.

What that does not cover is stated beside it: a build script that reads a file, a
`.cargo/config.toml` above the copy, an `include!` whose argument is not a string literal, and
`cargo package`'s metadata — `include`, `exclude`, `readme`, `license-file` — which names files for
packaging rather than for a build. The claim is that the paths this manifest names land inside the
copy, not that the crate cannot reach outside.

`tests/standalone.rs` keeps the other half over the crate's own `src/`: no code path names a caller's
source, the development-only tree or a runtime, while prose may name them; `tests/common` names the
forbidden references once, the ordinary run applies that scan to the crate's `src/` and `tests/`,
and the isolated build applies it again to the copy's before building it.
