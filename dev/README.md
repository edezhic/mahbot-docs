# The gate

The instrument that judges the document engine against **what was recorded last time**. It runs a
corpus generated in code through the engine's own writer and reader, compares each transcript with
`dev/baseline/baseline.json` by a declared canonical model per format, and checks each case's
declared effect.

A green run means "agrees with the record": the gate detects *change*, not divergence from an outside
implementation, and is not a statement of correctness. A behaviour change is accepted by re-recording
the baseline and reviewing the difference, which is the only way the record moves. The outside opinion
is the oracle's comparison (`dev/oracle/`): the engine's Office pages against the pages LibreOffice
laid out for the same documents, each workbook's cells against the record's cell values, and the
engine's PDF pages against PDFium. The baseline says what "unchanged" means; the oracle says what the
outside programs show.

## Running it

The harness is a development-only test target of the engine crate, so every command is run from the
repository root and reaches it through `cargo test --test gate`. Below, `gate`
stands for `cargo test --test gate -- --ignored --exact cli --`.

```
cargo test --test gate      # the gate: the crate's writer and reader against the baseline
cargo test                   # every ordinary test: the crate's, the gate's and the oracle's
                                                # (the isolated copy is on demand, below)
DOCUMENT_ENGINE_RECORD=1 \
cargo test --test gate -- --ignored --exact record_baseline
                                                # deliberately re-record the baseline, printing the diff
cargo test --test standalone -- --ignored --exact \
    the_crate_builds_and_tests_with_nothing_outside_it
                                                # the isolated copy; run it on demand, see below
```

The ordinary run is `cargo test`; it is optimised rather than a plain debug build
(the manifest's `[profile.dev]` sets `opt-level = 2` and keeps debug assertions on), because the
same hashing, parsing and encoding is faster. The gate walks its corpus with several cases in flight
(the table's own bound, below) and each still runs in a child of its own.

The isolated copy is the one check that does not run by default. It builds and tests the crate in a
temporary copy that holds only the crate's files, and it is the only check that proves a module that
was not copied, a dependency that resolves to a path, or a test that reaches outside the crate
fails to compile rather than to scan. Run it before a change to the producing or the reading
behaviour, to packaging, to the module layout, to the dependencies or to an embedded asset is
considered finished: those are exactly what it uniquely proves. The ordinary run keeps the fast half
of the same check — `tests/standalone.rs::the_crate_stands_alone` resolves every manifest path and
every `include!` path and fails on one that lands outside the crate or names the development tree — so a
packaging change that breaks the copy is named in the ordinary run as well.

The published archive is built with `cargo package`; it leaves `dev/` out, and
the extracted copy is tested with `cargo test --features test-support`, which is what enables the
corpus builders now that packaging drops the self dev-dependency.

The hidden modes — `cli`, `child`, `helper_child`, `record_baseline` — are `#[ignore]`d tests of
that one binary, so `--exact` is not optional: a bare `--ignored` (or `--include-ignored`) reaches
every one of them in turn, and each exits the process, which aborts the test binary before it prints
a summary. `--nocapture` is not needed: a mode writes its report and its diagnostics to the
process's own stdout and stderr rather than through libtest's capture, so the identity lines, the
per-pair block, the aggregate summary and a supervisor's warnings reach the terminal however the mode
was invoked — and a summary's absence stays the signal that a run was cut short.

The captured parts are frozen expectations: nothing re-derives them, so a change to any is a
deliberate replacement. The layout's width tables are not frozen that way: `dev/measure`
measures them from the freely licensed programs `assets/docx-layout/sources.json` records, and its
ordinary test holds the committed bytes to what those programs measure. The hand-written probes under
`assets/docx-layout/probes/` are documentation, not part of a run.

The crate is the repository root; the harness is a development-only target of it. `cargo test` runs
the crate's own suite (including its vocabulary check) and this harness; the harness is
the `gate` target. The development oracle is the crate's other development-only target,
`dev/oracle_target.rs`: it records what
LibreOffice lays out for the documents the corpus declares, and it compares the engine's own output
against two outside opinions — the Office pages against that committed record, on structure (lines,
pictures, painted areas, stroked paths, draw order, text colour) and on pixels, each workbook's
cells against the record's cell values, and the PDF pages against PDFium, on pixels
(`dev/oracle/compare/README.md`). The Office half needs no outside program at compare time, so an
ordinary run compares all four families on a machine whose faces match the record's; only the PDF
half is skipped, with a stated reason, on a machine without PDFium, and only the Office half is
reported as not compared, with a stated reason, on a machine whose faces differ. It is a gate:
undecided divergences, stale decisions or statements, pixel regressions and failed controls fail it.
The third target, `dev/measure.rs`, is the instrument the Word layout data is measured with:
its hidden `write` mode rewrites the tables and their record from the font programs, and its
ordinary test recomputes the tables it can measure and compares them with what is committed, naming
the two it skipped without the fetched program.

The harness needs no external runtime: it drives the crate's own writer and reader. A pass is
bounded by the run budget below, a backstop rather than a target. The no-op control's walks cost the
supervision rather than the engine's work: a do-nothing engine still gets a child and its fixtures
for every case, and only the work inside the case is skipped. Every other test walks only what it
observes: a supervision test that watches what happens to one case runs that case alone, while a
test that drives the gate as a command walks what the command walks — the whole corpus, or, for the
one test that witnesses the completeness guard, the first cases `GATE_CASES` names, which the guard
then refuses. A subset run reports no staleness, because the entries it did not walk say nothing
about the corpus; the full walk still checks staleness in both directions.

The baseline is a record of the engine's own writer and reader: a behaviour change is accepted by
re-recording and reviewing the difference, not by matching another implementation. `record_baseline`
loads the baseline on disk, prints how many cases and readings were added, removed and changed and
whether either identity or the face set moved, and only then writes the file. This baseline was
recorded on this machine; the build digest is machine-independent, so another machine with the same
sources has the same identity; a differing identity is a printed note rather than a verdict failure.
The identity is **provenance** — it says which build recorded the file, and nothing more. It is
computed when this target runs, from the working tree, and the crate has no build script: an ordinary
`cargo build` digests no source, reads no lockfile and spawns no compiler, so a consumer of the crate
pays nothing for the identity.

The baseline also records the digest of the **face set** the run drew with. The writer draws a
character its own face cannot in a face the machine installs, so a case that draws such a character
answers a transcript of its own on another machine. Such a case declares itself machine-dependent
(`Case::machine_faces`), and a run whose set differs reports it as **not compared**, with the reason,
rather than passing or failing on a picture nobody asked about: `pdf/create@machine_faces` is the one
case that declares it. A reading is machine-dependent the same way when a page without a usable text
layer was rasterised: it names the families its picture was drawn in (`Reading::Text::faces`), and
such a reading is reported as **not compared**, with the reason, when the run's set differs from the
baseline's. A reading that names no family is the document's own pictures — every reading but those
with a rasterised page — and is compared under any set. That is why the set is recorded and printed
beside the two identities: the file says which faces its transcripts were recorded under.

The gate exits `0` when the run passes, `1` when a case verdict or a reading fails, `2` when the
invocation or the harness is wrong, and `3` when the run was cut short — by a signal or by its own
budget. A cut-short run prints no aggregate summary: the absence of
that line is what makes it visibly cut short.

`gate --engine noop` runs the same corpus against the do-nothing engine. That engine exists only
to prove the gate rejects it: a case passes only if its transcript matches the baseline **and** its
declared effect happened, and a no-op satisfies neither. `gate --engine crate` (the default) pairs
the engine crate's own writer and reader; an (operation, family) pair the crate's writer has not
landed yet is shown as `SKIP`, not failed, and a run that judged no case at all is not a pass.
`--engine helper:<path>` is for the harness's own tests only. `GATE_CASES=<n>` narrows the walk to
the corpus's first `n` cases, for the test that witnesses the completeness guard through this binary:
a narrowed walk always fails the run, so the knob can only make the gate refuse. A value that is not
a count, or a count the corpus does not hold, is refused in `cli::selection` as an invocation error
before the walk is built. The engine's identity is printed beside every run and recorded in the
baseline; a difference is a `note`, never a `FAIL`. The face set is printed beside it, and a
difference there is not a verdict either: the cases that draw with the machine's faces, and the
readings whose page picture was drawn with them, are reported as not compared.

## What is here

| Path | What it is |
|---|---|
| `dev/engine.rs` | The boundary: `Writer` and `Reader` traits, `Key`, `EngineIdentity`, and the result shapes, which are the engine crate's own (`WriterOutcome`, `Failure`, `Reading`, `ImageArtifact`, `Family`). Nothing else knows which engine is behind them. |
| `dev/contained.rs` | Panic containment: a decoder panic over a malformed document is a report with its message, not a crash, and its trace stays off the harness's stderr. |
| `dev/engines/crate_reader.rs` | The engine crate's reader: `document_engine::reading::{detect, read}`, whose shapes are already the harness's. This is the default reader. |
| `dev/engines/crate_writer.rs` | The engine crate's writer: `document_engine::operation::execute`, bridged from the harness's request shape to the crate's `Request`/`Destination`. The crate's writer carries out the (operation, family) pairs the engine's own statement names, and the harness judges only those; the rest are unjudged rather than failed. |
| `dev/engines/noop.rs` | The negative control. |
| `dev/engines/helper.rs` | The parent's stand-in for the helper engine the bound tests point a supervised run at: it answers the identity and the coverage decision, and refuses to run anything itself. |
| `dev/corpus/` | The writer scenarios (`cases.rs`) and their declared effects (`effect.rs`); `ledger.rs` records, per (operation, family) pair, what the crate's writer delivers — checked against the engine's statement and compiled for the tests only, never read by the gate. |
| `dev/canonical/` | The canonical model, one module per format; each states what it compares, normalises, does not compare and refuses, and the diff. |
| `dev/pptx_capture.rs`, `dev/docx_capture.rs`, `dev/notices.rs` | The created deck's and created Word document's frozen parts: the archive readers the tests use, the sets the crate ships, and the one home of the licence notices' names, which the crate's identity and the archive comparison both read so they cannot disagree about what is a part. |
| `dev/crate_identity.rs`, `dev/codecs.rs` | The one rule that digests a build: the engine's own identity over `src/`, `vocabulary.json`, the font, the captured parts and the layout data, the canonical comparison model and comparison harness, and the codec list read from the lockfile. Computed when a target runs, so an ordinary build digests nothing. |
| `dev/modes.rs` | How a hidden mode is reached — the argument prefix and the re-invocation command — shared by the gate, the oracle and the measurer, plus the opt-in the destructive modes require. |
| `dev/measure.rs`, `dev/measure/` | The instrument the Word layout data is measured with: the tables, their record, `fetch-cjk.sh` for the one program the repository does not carry, and the ordinary tests that hold the committed bytes to what the programs state and the record's counts to the tables. |
| `dev/harness.rs` | Runs a corpus against an engine, compares, and produces verdicts. `run()` is the in-process path (the recorder and the fake-engine tests); `supervise()` is the gate's, one child per case. |
| `dev/supervisor.rs` | The supervised seam: the child protocol, the per-case bounds and their defaults, the poller, the descendant walk and its teardown, the signal flag, the claim that proves a root's owner alive, and the leftover-root sweep. `dev/README.md` is the one statement of what is bounded and what is not. |
| `dev/cli.rs` | The gate, and the same test binary's hidden `child` mode. |
| `dev/helper.rs` | The harness's helper child: the same protocol, with a runaway (writer or reading), a spike that finishes above a lowered ceiling, a hanging case with an own-group descendant, a path-bearing failure, an oversized transcript, two deaths outside any bound, and the three disk-bound shapes, each selected per case from the environment the supervisor hands the child. The bound and interrupt tests in `dev/tests/supervision.rs` and the gate test that judges nothing use it. |
| `dev/baseline.rs` | The recorded baseline, with the identity of the engine that produced it. |
| `dev/transcript.rs` | The normalised transcript: no paths, no nonces, no timings. |
| `dev/tests/supervision.rs` | The bounds and the containment: a runaway writer and a runaway reading are one failed verdict each (macOS, where the footprint bound is enforced), a case that finishes above the ceiling is failed too, each disk bound names itself and only its target, the directory bound outranks the entry bound when both are tripped, a writer and a reading that outlive the supervisor's own budget name the budget and nothing else, the transcript cap and an unparseable transcript name themselves, and an in-process and a supervised transcript agree. The sweep: a leftover root is reclaimed only when nobody claims it, its owner is dead and the grace passed; a sweep reports exactly what it took; a held claim outranks a probe that reads its owner as dead; a sweep never takes a run's transcript directory, which lives beside its root. The budget: a spent run budget cuts a run short without failing a case it never reached, and a run with more cases than workers never has more children in flight than its stated number. And each of the interrupt, termination and hang-up signals kills the case's tree and exits three. |
| `dev/tests/engine_contract.rs` | The engine crate's contract, proved from here: its result shapes carry every recorded field, its closed operation set holds every corpus operation and edit, its carried font programs are pinned and licensed, and its identities record the codec versions and the captured parts. |
| `dev/tests/coverage.rs` | The corpus's depth: every reading mark is witnessed by a recorded reading or recorded as unproducible with its reason, every mark only the writing half prints is witnessed by a recorded case's answer or recorded unreached with its reason, neither ledger's "not produced" side names a mark a recorded answer really prints, every per-family failure verdict is witnessed, and every corpus document is in the baseline. |
| `dev/tests/teeth.rs` | The comparison has teeth: a reading or a produced case altered in a field its sample populates — a picture dropped, a note or a loss reworded, an output renamed, a produced file's content changed, a status flipped — fails it, and so does a detection answer changed for one input. |
| `dev/tests/pptx_create_parts.rs`, `dev/tests/pptx_create.rs` | What the model cannot see about a created deck: the shipped parts are pinned by digest and are exactly the crate's captured set, the core properties invent no title or author and carry the revision and the two stamps, the application properties state the frozen slide count, notes count, titles, format string, and the engine's own application and company, the archive states exactly the frozen entry set, a `.jpg` and a `.jpeg` source both arrive as a `.jpeg` media part, and a created deck is one the crate's own editor can open. Permanent and outside the baseline. |
| `dev/tests/docx_create_parts.rs`, `dev/tests/docx_create_entries.rs`, `dev/tests/docx_assets_identity.rs` | What the model cannot see about a created Word document: the shipped parts and fragments are pinned by digest, the archive states exactly the frozen entry list as a set — folder entries included — and the crate's identity covers the captured parts and the layout data but leaves out the notices, the README, the records and the probes. Permanent and outside the baseline. |
| `dev/tests/pdf_create_shapes.rs` | What the PDF model cannot see about a created document: the description entries it drops — `/Producer`, `/Creator`, the two dates, a key the rules do not name, a date it does not validate and an entry cleared with an empty string — pinned as frozen values. The graphics state a painted path is drawn under is pinned by the engine's own `tests/pdf_text_drawing.rs`. Permanent and outside the baseline. |
| `dev/baseline/baseline.json` | The recorded engine baseline: canonical documents for every corpus case and reading. |
| `dev/cli.rs`, `dev/record.rs` | The gate, and the deliberate recorder that prints the diff before it writes. |
| `tests/docx_layout_modules.rs` | The layout's disposition table against the committed module list, walked in both directions in the isolated copy where the pinned package does not exist, with every row that is not a full port naming a probe the crate ships. |

The harness's own tests live in `dev/tests/`, with the model's, the harness's and the runner's unit
tests beside the code they test under `dev/`.

The producing side's behaviours are pinned by the crate's own tests, not here:
`tests/sentences.rs` freezes every sentence the producing side prints, `tests/operations.rs` drives
every accepted pair to a file that reads back, `tests/fill.rs` drives template filling end to end for
the three OOXML families, and `tests/pdf_text_drawing.rs` freezes the graphics state a painted mark is
drawn under.

`cargo fmt` here is safe: it reaches only the files this crate owns.

## The engine boundary

A different engine is a new pair of `impl`s, not a change to the corpus, the model or the verdicts:

```rust
impl Writer for MyEngine {
    fn identity(&self) -> EngineIdentity { … }
    fn run(&self, request: &serde_json::Value, scratch: &Path) -> anyhow::Result<WriterOutcome> { … }
    // Optional: what the engine says about that (operation, family) pair. `NotCarriedOut` makes
    // its cases unjudged; `Unaccepted` makes them a corpus defect, which fails.
    fn coverage(&self, key: &Key) -> Coverage { … }
}
impl Reader for MyEngine {
    fn identity(&self) -> EngineIdentity { … }
    fn read(&self, input: &Path, file_name: &str, out_dir: &Path) -> anyhow::Result<Reading> {
        …
    }
    fn detect(&self, input: &Path, file_name: &str) -> anyhow::Result<Kind> { … }
}
```

The request the writer receives is the harness's own shape, with `$in/<name>` and `$out/<name>`
already resolved to absolute paths inside the harness's temporary directory. The reader is called
with a path, the name the document was given, and a directory for extracted images. The writer and
the reader are both `Send + Sync` and each runs on a thread of its own under a timeout, so one that
never returns costs one case or one reading rather than the gate.

An engine need not implement the whole corpus. `Writer::coverage` answers what the engine does with
the (operation, family) pair a case exercises. A pair it does not carry out is *unjudged*: the run
still produces its outcome, so the baseline's entry is not stale, and the verdict says
`SKIP <key> — <why>` rather than failing a comparison the engine never entered. The skip reason names
the pair, not the operation alone. A pair the engine does not accept fails instead. A run that
judged no case at all is not a pass — the report says `no writer case was judged: the engine carries
out none of the pairs the corpus exercises`.

Coverage is recorded per (operation, family) pair: the crate's ledger (`dev/corpus/ledger.rs`) states
for every pair the engine accepts whether it is delivered or not carried out, and a test checks that
record against the engine's own statement — every accepted pair must be recorded, a pair recorded
not carried out while the engine accepts it fails, and a pair recorded delivered must have a corpus
case that would judge it. The engine states the pairs it carries out as data
(`document_engine::operation::answer` for one pair, `accepted_pairs` for every pair, both compiled
only for a test or a `test-support` consumer), and the dispatch reads that statement rather than a
branch beside it, so the record cannot drift from the answer.

`WriterOutcome`, `Failure`, `Reading`, `ImageArtifact` and `Family` are not defined here: they are
the `document-engine` crate's own shapes, re-exported so the baseline proves them. The dependency
runs one way: the gate is a development-only target of the crate, and nothing in the crate's own
`src/` names it — `tests/standalone.rs` fails a source that does.

A change to one of those shapes is caught by `dev/tests/engine_contract.rs`, which reads the
recorded baseline, rather than by a build identity: the shapes live in the crate itself.

Two conventions let a different engine answer the same corpus:

- **A refusal is the engine's own.** The transcript carries the class (`usage` for the caller's to
  fix, `internal` otherwise) and the reason the engine gave, and the gate compares both;
  `Expect::Refused(Reason::contains(…))` additionally requires the reason to mention the case's own
  fragment. A reason that is partly a third-party library's is declared as
  `Reason::template("… {} …")`: the engine's own words must frame a non-empty variable, and the
  transcript records the variable as `{{variable}}`, so a different library message does not fail a
  case the engine answered correctly.
- **The engine names its outputs, and the corpus records those names.** The crate's `execute` is
  given a destination (a directory and a base name) and derives `{base}.{ext}`, or
  `{base}_part{n}.{ext}` for a split — the rule the engine applies. Every corpus
  output is named that way; the split case's base is `basic`, taken from its own `outputs`
  (`$out/basic_part1.pdf`, …). `dev/engines/crate_writer.rs` turns the harness's output path into the
  crate's `Destination`: that directory, and the path's file stem as the base — for a
  split, the first output's stem before `_part1`. The engine's names are then the recorded ones,
  and transcripts compare by file name with no positional remapping. A unit test checks that the
  recorded split names fit that rule; `dev/engines/crate_writer.rs` derives the base itself.

The PDF writing side's font is `assets/NotoSans-Regular.ttf`. The reading side rasterises through
hayro and embeds no font.

The gate compares two answers per document: the reading and the engine's own detection. Detection
is recorded beside the reading, a difference is a failed reading named `detection differs: …`, and
a baseline recorded before detection existed is reported rather than passed. A container whose
directory decoder panics answers `unreadable`.

A picture a reading writes is recorded by the SHA-256 of its whole bytes, whatever its size: a
size limit here would replace a large picture with a marker and hide a difference the gate exists
to see. Byte identity is the rule, not an approximation, and it holds across the two libraries the
two sides render with (see the recording section): the crate turns the newer renderer's text
defaults off, so a page it rasterizes is the same file the recorded page holds unless it draws one
of the shapes below. Three shapes are not reached by any recorded reading — a page that draws a
downscaled image, whose resampler changed, a page that draws an annotation appearance, which the
newer renderer draws differently, and a rasterized page whose own `/Resources` states only part of
what it inherits, which the newer renderer resolves from the nearest node rather than the merged set.
The `/Resources` shape is stated as a limit of the crate's page-render entry and of a reading's
pictures; the other two are stated here. A reading that rasterized one of them would fail here with
its digest, and the difference would be named with its reason rather than recorded again quietly.

## The corpus

Every document is built at run time by `document_engine::test_support::build`; the harness never
asks the engine under test to create its own input, and no sample document is committed. The
builders have one home in `document_engine::test_support`, which the crate's own tests read too, and
`corpus` re-exports them rather than holding a copy. `dev/corpus/cases.rs` states each case: its
operation and family, its input, its request and the effect it must have. The readings are the
documents `document_engine::test_support::reader_documents` lists, in its order.

Every reading mark and every per-family failure verdict is witnessed by a recorded reading or
recorded as unproducible with its reason, and every mark only the writing half prints is witnessed
by a recorded case's answer or recorded unreached with its reason;
`document_engine::test_support::coverage` is the ledger and `dev/tests/coverage.rs` checks both against
the baseline, in both directions: a mark recorded as not produced must not be one a recorded answer
prints. A writing mark both halves print (a Word mark, a chart label) is witnessed by the
reading ledger, which reads the same vocabulary entry.

## Formulas

The engine computes a workbook's formulas itself, and the harness holds it to that in four places.

- **The reading.** A formula cell's line carries the value the engine computed beside the formula,
  marks a value the file does not state as computed, names the value the file states where the two
  differ, and names the reason a formula has no value. A computed number whose cell format the
  reader cannot reproduce is shown as the engine's own display under the computed-stored mark,
  because the file states no text for it. A volatile cell's value is not recorded: the reading
  corpus states no moment, so a date or time formula is uncomputed and its line says so, while a
  random function reads a seed derived from the shape of the document's formulas and the reading's
  notes say that it did. Both are deterministic.
- **The effects.** A writer case that writes a formula declares both the formula's text
  (`Scalar::Formula`) and the value the file caches (`Scalar::Computed`, `Scalar::ComputedText`,
  `Scalar::ComputedBool` or `Scalar::ComputedError`), so a wrong computed value fails the case even
  when the transcript matches. `Scalar::Computed` reads the cell's `<v>` and never its `<f>`, and
  compares at the engine's own rule — two numbers that agree at fifteen significant digits, the
  comparison the engine itself makes — so a cache off at that precision is a difference rather than
  a match; each kind is read from its own `t` attribute — a text from `t="str"`, an error from
  `t="e"` — so a cache of the wrong kind is a difference rather than a match. One create case states
  the moment its volatile formula reads, so a produced workbook's cache of `TODAY()` is witnessed end
  to end rather than only left uncomputed.
- **The written file.** A workbook a case writes carries the computed value for every formula the
  engine could compute, keeps the file's own value for one it could not, asks for a recalculation
  whenever the cache it writes is not the computation's whole answer, and drops a stale calculation
  chain with its content-type override and its relationship. The create
  and edit cases and the fill cases are the witnesses: the workbook fill's template holds a formula
  cell whose cache is computed from the number the fill has just written, so the refresh is exercised
  by a gate case and not only by the edit path.
- **The outside opinion.** The oracle records what LibreOffice computes for every cell of every
  workbook in its corpus, under a forced recalculation that is part of the record's identity, and
  compares it with the engine's own values through `document_engine::test_support::formula_cells`.
  The comparison is on the value, not the formatted text; a cell agrees, is a reviewed decision (at a
  cell, a range or a function family), or is a volatile cell the record marks rather than holds. The
  corpus's formula workbooks are recorded too and judged on their cells, not their pages, so every
  function the manifest implements and every shape that changes a function's answer is held cell by
  cell, where a wrong value would otherwise pass unnoticed. A witness is complete over the manifest:
  a test fails on a function the table does not name, on a witness that states no shape, and on a
  call the engine cannot compute or whose array answers another shape than the table states. The
  decisions live in `dev/oracle/compare/cell-decisions.json`, and a decision the comparison no
  longer bears out is stale and fails the run. `dev/oracle/README.md` states the recalculation pin
  and the pass rule.

## The canonical model

Comparison happens on a declared model per format, never on the bytes of a file. Each format's
model is its own module's documentation: `dev/canonical/ooxml.rs` for the three package formats and
`dev/canonical/pdf.rs` for PDF. Each states what it compares and how, what it normalises away, what
it compares byte for byte, what it does not compare, and what it refuses. This section is the
orientation summary and the rule those statements follow; the statements themselves are not
restated here, because a claim with two homes drifts in one of them.

Two kinds of claim are treated differently, and each statement says which it is:

- a **limit of comparison** is something the model does not compare, so a difference confined to it
  compares equal. It is demonstrated by a test — in `dev/tests/ooxml_model.rs` or
  `dev/tests/pdf_canonical.rs` — that constructs exactly that difference and requires the comparison to
  pass, and the model's statement names that test beside the limit, or — where the limit is a rule
  the statement states under "What is normalised away" — names that rule, which names its test.
  Where no corpus case expresses the difference, the statement says so instead, and
  names the test that pins the reading if one does;
- a **limit of reporting** is something the model cannot say about a document it compares correctly,
  such as which of two archive entries of one name is the one that repeats. It is not a limit of
  comparison, gets no such test, and the statement says so and why.

Two deliberate limits concern a created Word package. `docProps/app.xml` and
`docProps/custom.xml` are excluded entirely — the first holds statistics about the file and the
application that wrote it, the second a producer's own custom properties — so a difference confined
to either compares equal (`every_ignored_part_is_ignored`); a template fill substitutes in both, and
no corpus case would show a wrong value there. And a folder entry carries no bytes: the edit path's
shared package writer drops the folder entries its input had, while a created package writes its
own, and `dev/tests/docx_create_entries.rs` compares the created entry list with a frozen set.

The model also normalises relationship ids: a reference is rewritten to its target, so which
relationship a reference names is not compared. `ReferencesResolve` is the effect a case declares
when resolution is the property being proved. The model's own statement of that limit is under "What
is normalised away" in `dev/canonical/ooxml.rs`.

The model's tests pin the model's behaviour, not its prose: a claim added to a statement without a
test fails nothing, and the prose can drift again. What they do guarantee is narrower: a normalised
case must differ from the base file it is compared with, so a case whose construction went stale
fails rather than passes.

A comparison that cannot decide whether two documents differ says so instead of passing
(`Comparison::undecided`), and a document the model cannot canonicalise is a failure ("cannot
canonicalise an output"), never an empty value — an unreadable file must not read as a pass. The
comparison itself can only fail to decide on a tree deeper than the walk bound it states; a document
the model cannot read is the failure above, not a pass. Each model states what it refuses, and every
bound that cuts a list short rather than refusing is stated there as a limit of comparison, with its
test. The one bound that cuts the walk itself short is the difference cap: `compare` stops after it,
so `Comparison::truncated` says the differences beyond it were never looked for. A reading is
compared in full (`compare_all`), so no difference is left unreached.

The model's own tests are in `dev/tests/ooxml_model.rs` and `dev/tests/pdf_canonical.rs`: unchanged
documents compare equal, every field a table names is shown sensitive or shown ignored, and a
single meaningful change compares unequal at a named path. Each table row constructs the one change
it names, and the OOXML model's self-tests iterate the tables that state its normalisations, so a
rule added to a table without a test fails the table.

`dev/tests/pdf_create_shapes.rs` holds what the PDF model cannot see about a created document: the
description entries the model drops — the producer, the creator, both dates, an unknown key, an
unvalidated date and a cleared entry — pinned as frozen values. The recorded `pdf/create` cases hold
the shapes' text and vector content; the graphics state a painted path is drawn under, which the
vector digest ignores, is frozen by the crate's own `tests/pdf_text_drawing.rs`. Both are permanent
and outside the baseline.

The OOXML model keeps a document's description elements while dropping their values to one stamp,
and tokenises generated identifiers per package so a reply's linkage to its parent stays visible to
the comparison. What it cannot judge — a date's own spelling, an edit advancing the modified date
and the revision counter — is witnessed by the crate's own tests in `src/writing/description.rs`.

## Effects

Matching the baseline is not enough: an operation implemented as a no-op could match a baseline
recorded from a no-op. Every produced case declares what it is supposed to change — text present or
absent, a table cell, a formatting property, a sheet-name list, a merged range, a slide count and
its titles, a page's rotation or box, a page annotation's subtype and rectangle, a form field's
value, whether the form still names an XFA entry, a flattened form — and the gate checks it
against the canonical model. The workbook's effects can also assert a cell's formula text and the
value the formula cell caches (`Scalar::Computed` and its siblings read the `<v>`), an attribute of
the cell or of its `<f>` child (`<c cm="1">`, `<f t="array" ref="A1:A3">`, which is how a dynamic
array's marker and a legacy array's rectangle are asserted), its number format
(resolved through the styles part), a column's width, a row's height, the presence or absence of a
part, the workbook's defined names in order and a defined name's own text, an attribute or the text
of a named element in any part (a chart series formula, a table's range or sort state, a pivot
cache's source, a hyperlink's target or a drawing anchor's coordinates); a formula cell is never
mistaken for an empty one, so `CellAbsent` cannot pass over a formula a call failed to remove. The
Word effects
also read a paragraph property's own attribute (`<w:ind w:left="400"/>`, `<w:spacing w:line="280"/>`,
the `lineRule` beside it) and an attribute of its child (`<w:numPr><w:ilvl w:val="1"/>`), so an
indent, a spacing and a list level are asserted as the value written rather than as a count; the
attribute is named by its local name, so a strict document's `start` is read as the same effect a
transitional `left` is.
`dev/tests/gate.rs` proves the rule with the no-op engine.

## The arm's own two checks

Two promises a comparison of documents cannot see are checked by the harness around every writer
case, and each is a verdict problem rather than an abort:

- **the input is unchanged**: every file in the case's `in/` directory is read before the engine
  runs and compared byte for byte after it, so an engine that edits its input in place fails the
  case by name;
- **a refused call created nothing**: when the answer is a refusal or a failure, the case's output
  directory must be empty, so an engine that leaves a half-written file behind fails the case by
  name. A produced call may of course write.

## Verdicts and the baseline

A verdict is keyed by `(family, operation, sub-operation)`, plus a case identifier when several
cases share one, and says pass, fail or unjudged; a failure lists what differed, in terms a person
can act on, bounded and without dumping two documents. A case is not judged for one of two reasons:
the engine's `coverage` says it does not carry out the case's family, or the case declares its
transcript a picture drawn with the machine's faces and the baseline was recorded under another face
set. Either way it is reported as `SKIP <key> — <why>`, counted apart, and never read as a pass — a
run that judged no case at all fails with `no writer case was judged: the engine carries out none of
the pairs the corpus exercises`. A case naming a pair the engine does not accept fails instead: it
never ran, so it is counted as failed rather than judged, and its problem names the pair.

The summary counts cases per (operation, family) pair — judged and unjudged — and lists every pair
with unjudged cases, in the `family/operation` spelling a verdict key uses and the order the block is
sorted in. The counts describe the run, so they are honest for any engine: a pair the engine does not
carry out shows as unjudged rather than passing, and a no-op engine's cases are judged and fail.
Today every pair the crate can accept is carried out, so the crate's run has no unjudged case on the
machine the baseline was recorded on; on a machine whose face set differs, the one case that draws
with those faces is unjudged and every other case is judged. The counts are printed after the
per-verdict lines and before the aggregate, and `--quiet` does not suppress them. Refusals are
compared by the class the engine reports (`usage` for the caller's to fix, `internal` otherwise) and
by the reason, with volatile parts normalised; the sentence a caller prints around it is not the
harness's business. A reason declared as a template records a third-party library's message as
`{{variable}}`, so a different message inside the same engine words is the same reason.

The aggregate line states the verdict counts, the readings' own judged, unjudged and failed counts,
the stale entries and whether the identity matches. A reading is not judged for the same reason a
case is not: its page picture was drawn with the machine's faces and the baseline was recorded under
another set. It is reported as `SKIP reading <document> — <why>`, counted apart, and never read as a
pass or a failure — a run on another machine therefore still passes on everything it could compare.
The families a page picture was drawn in are not part of what a reading is compared on: they are the
evidence that decision reads, a record made on another machine states other ones, and a reader that
records none would differ there on every page it rasterised. The picture's own digest is compared, so
a picture that changed is still reported. Both halves of the rule are held by one test in
`dev/tests/gate.rs`:
`a_reading_whose_page_picture_was_drawn_with_the_machine_s_faces_is_not_compared_under_another_set`.

`dev/baseline/baseline.json` is recorded from the engine's own writer and reader and kept with
their identity: one build digest over every Rust source in `/src`, its
`vocabulary.json`, its font, the parts a created deck is captured from (`assets/pptx-create/`), the
parts and fragments a created Word document is built from (`assets/docx-create/`), the layout data it
is measured with (`assets/docx-layout/`), the faces the page view draws with (`assets/fonts/`), the
standard's preset shape definitions the renderer evaluates (`assets/shape-definitions/`) and the
line-break prohibitions the breaker reads (`assets/linebreak/`), each recorded as its own component
under `pptx-create:`, `docx-create:`, `docx-layout:`, `fonts:`, `shape-definitions:` and
`linebreak:` respectively, so the two are one crate and one digest and a replaced part moves both. A
licence notice, the layout's `README.md`, its records and its probes are documentation rather than
bytes the writer produces or the layout reads, so they are left out of the identity. Every engine identity also records a `codecs`
digest over the resolved versions of the JPEG encoder and decoder, the PDF parser and object model,
rasterizer and image decoders, the
font program parser and glyph rasterizer the renderer draws a glyph with (`hayro-font`, the OpenType
type layer `font-types` under it, `ab_glyph_rasterizer`, `glifo` and the `fearless_simd` kernel
dispatch under them), the resampler and its filter math (`pic-scale`, `pxfm`), the legacy and OOXML
parsers, the ZIP/deflate layer, and the link parser (`url` 2.5.8) with the internationalisation
crates under it — `idna` 1.1.0, `idna_adapter` 1.2.2, `icu_normalizer` 2.4.0, `icu_properties` 2.4.0
and `zerotrie` 0.2.5 — which decide the UTS-46 mapping behind a compared link target; all are read
from `Cargo.lock`. Every codec a manifest names is pinned exactly, and every resolved copy — direct
or transitive — is recorded, so a codec bump changes the identity rather than silently changing
every compared digest. A codec that cannot decide a compared byte — a hasher (`rustc-hash`,
`siphasher`) or a casting helper (`bytemuck`) — is not recorded, because a bump there cannot move a
digest the comparison reads. A difference is therefore attributable to a build, not merely observed.
The gate prints both identities and states whether they match; a difference is a printed `note`,
never a verdict failure, and passing means every case verdict and every reading matches the
baseline. The baseline records the engine, so a run asks whether the engine still behaves as it did
last time rather than whether it is another implementation.

The canonical model keeps the pin of the PDF structure reader it was recorded with while the crate
takes a newer release, so two versions of it live side by side in one lockfile — the `hayro 0.7.1`
the canonical PDF model parses with and the crate's `hayro 0.9.0` — and the `codecs` digest names
both copies. That is deliberate: the model's answers are what
the baseline records, and refreshing it along with the crate would re-record the baseline from the
new library and destroy what the comparison means. Two consequences follow. The codec list records
**every resolved copy**, so the engine's identity moves when either pin does. That is provenance,
not a statement about the engine's own bytes: it says which build recorded the file. A bump of an
engine dependency moves the recorded codec identity too, so a run reports a differing identity as a
note until the baseline is recorded again deliberately. And `/Cargo.toml` pins the
model's version exactly: a lock refresh that unified the two copies would be a visible manifest
edit, not an accident of resolution.

Recording is a deliberate act on the recording machine: only the `record_baseline` mode, and only
with `DOCUMENT_ENGINE_RECORD=1` set
(`DOCUMENT_ENGINE_RECORD=1 cargo test --test gate -- --ignored --exact record_baseline`),
writes the file — `--ignored` alone reaches the mode without meaning it, so it refuses and exits `2`.
It also refuses to record a run in which a case or a reading could not produce a transcript, or one
that was cut short by its budget — a partial baseline would make every later gate run report "no
baseline entry" for cases nobody judged. Running the gate never rewrites the baseline. A baseline
entry the corpus no longer holds — a case or a reading — is reported as stale and fails the gate, so
the two cannot drift apart silently.

## Determinism and safety

Transcripts carry no absolute paths, nonces or timings. The normaliser applies only to the engine's
own prose — a refusal's reason, notes, losses, missing values, unsupported fields, and a case's or
reading's problem — never to what a document says: a date in a paragraph is content, not a
timestamp of the run. It replaces the harness's own root, the run's own nonce and calendar dates.
`dev/tests/gate.rs` runs the whole corpus twice and requires the two transcripts to be identical, and
asserts the serialised text holds no absolute path, the run's own date or its nonce.

The recorded picture digests come from one machine and one target architecture. The renderer chooses
its SIMD kernels at compile time, so a run on another architecture is a different build of the same
versions: its pictures are a deliberate recording there, not a regression here, and the gate compares
them against the baseline as it does any other difference rather than being assumed portable. Nothing
in the tree checks another architecture — this is the boundary of what the recorded bytes mean,
not a test.

## Supervision and the bounds

The gate runs one child process per case — the same test binary in a hidden `child` mode, selected
with `--ignored --exact child --` — and the harness's own per-case body inside it: the inputs are built, the engine runs and the output is
canonicalised in the child. Only the comparison with the recorded baseline and the printing of the
verdict are the parent's. Several cases are in flight at once (the table's own bound), and the
isolation is per case: a case that writes without limit or hangs costs that case, and so does one
that exhausts memory on a platform that reports physical footprint: its verdict names the bound, and
every verdict already decided was written and flushed, so a run killed mid-way leaves everything
judged up to that point — verdicts are printed in the order they finish, not corpus order. The child
is a fresh program image of the same binary, so its footprint is its own and not the parent's. The
child writes its raw transcript to a directory outside every root a sweep considers — it is not
named like one, so reclamation cannot take it before the parent reads it, and the directory and
entry bounds do not count it — and the parent reads it back under a cap.

The supervisor's bounds are configuration with their defaults in `dev/supervisor.rs`, because a
bound that cannot be set small cannot be tested. A test lowers one bound for one named case through
`Supervision::override_for` and walks that case beside a legitimate neighbour, so the lowered limit
must fail the target and leave the neighbour alone; the rest of the corpus is not walked, because
it says nothing about the bound being observed.

| Bound | Owner | Enforced by |
|---|---|---|
| physical footprint of the case's process tree | `dev/supervisor.rs`'s `MEMORY_BYTES` | the parent's poller, by killing the tree — **macOS only**: the metric is that platform's, and elsewhere the gate runs supervised without this bound |
| one file's apparent size | `dev/supervisor.rs`'s `FILE_BYTES` | `RLIMIT_FSIZE`, soft and hard equal, installed before the child execs |
| a case's directory, allocated bytes | `dev/supervisor.rs`'s `DIR_BYTES` | the parent's poller, by killing the tree |
| a case's directory, entries counted recursively | `dev/supervisor.rs`'s `DIR_ENTRIES` | the parent's poller, by killing the tree |
| the parent's read of one transcript | `dev/supervisor.rs`'s `TRANSCRIPT_BYTES` | a failed verdict naming the cap |
| cases in flight | `dev/supervisor.rs`'s `MAX_JOBS` | the walk's worker count: one worker per case, one child per worker |
| the poller's interval | `dev/supervisor.rs`'s `POLL` | — |
| the grace before a dead owner's root is reclaimed | `dev/supervisor.rs`'s `GRACE` | the sweep |
| one writer case's supervisor budget | `dev/supervisor.rs`'s `WRITER_TIMEOUT` | the supervisor |
| one reading's supervisor budget | `dev/supervisor.rs`'s `READING_TIMEOUT` | the supervisor |
| the whole run's budget | `dev/harness.rs`'s `RUN_BUDGET` | the gate and the recorder |

`RLIMIT_FSIZE` is a property of the child process, not of a file: it bounds **every** file the child
writes, including the case's own fixture and its transcript. The cap sits above any fixture the
corpus holds today (the bound tests pick the smallest cases) and above the
transcript cap, so it is never what decides a legitimate case; a future case whose fixture exceeded
it would be killed before the engine ran, and its verdict would name the per-file bound for a file
the case did not choose to write.

The memory ceiling is derived from legitimate cases, leaving the widest one room. The child's own
peak is exact: the platform reports a lifetime maximum, read before the child is reaped, since the
ordinary wait path would leave the verdict resting on the last sample. The grandchildren's half is
the largest, over the poller's samples, of the sum of the descendants' lifetime maxima in that
sample; it is a lower bound because a descendant may exit and be reaped between samples and the
supervisor does not own its exit status to read a lifetime maximum, while the sum can overstate the
tree's simultaneous footprint because two lifetime maxima need not coincide. A legitimate case just
under the ceiling can therefore be killed by the sum. The ceiling is not a fixed bound: if that
happens, the number is re-derived from the case and raised in a deliberate change.

The disk bounds have no run-level cap, and the reasons differ by kind. A cumulative run measure
would have to absorb the whole corpus's rewrites, and no number derived from one run's total means
anything for the next; a cap on live bytes is reachable but redundant, because per-case reclamation
bounds live bytes to one case. The worst a runaway run
can write is the corpus's case count times the per-case cap, which is finite because the corpus is
finite, and each case's directory is reclaimed as that case finishes. A reclamation that fails is
reported on standard error rather than swallowed, by the per-case reclaim and by the sweep alike; the
live bytes a failed reclamation leaves behind are the one way this bound stops holding. The directory
bound is set well above the largest legitimate case directory, with room for a merge's output and
transcript.

The poller's overshoot is a rate assumption, not a bound: every sampled bound is observed one poll
interval late, so a runaway growing at a gigabyte per second is killed one poll interval past the
memory ceiling, having overshot by that interval's growth, and a faster one overshoots more. The same
assumption covers the directory-size and entry-count bounds: they are sampled one interval late too,
so a case that writes faster overshoots further. A symlink inside a case's directory is neither
followed nor charged, so a link to a tree outside the root cannot trip a bound the case never
reached.

Where several bounds could explain a kill, the order is fixed: the file-size bound, then the
directory-size bound, then the entry-count bound, then the memory bound; the first one found tripped
is the one the verdict names. A supervisor timeout is reported only when no bound explains the case.
The per-file limit kills whichever process writes past it, which may be a helper the case started
rather than the case child; the supervisor therefore names the file-size bound when the case's
directory holds a file at the bound, and otherwise reports the engine's own error. A child that dies without a
transcript — a signal, a non-zero exit — is one failed verdict naming how; a child that exits
non-zero *and* wrote a parseable transcript is that transcript's verdict, because the child's exit
code reflects the case's own outcome, not the harness's.

Supervision requires process groups and a descendant walk, which macOS and Linux provide; another
Unix, and a platform without process groups, makes the gate refuse to run supervised rather than
claim containment it does not have. The memory metric is physical footprint, which macOS reports;
on Linux and any other host the gate runs supervised but the footprint bound is not enforced, and
the table and this section say so rather than implying a universal guarantee. `RLIMIT_FSIZE` exists
wherever process groups do. The directory, entry and footprint bounds are sampled rather than
enforced by the kernel, and all three overshoot at a rate. Measuring a case's directory is itself
bounded: the walk stops at `dev/supervisor.rs`'s `walk_limit`, so a case with more entries
than that is named by the entry bound and its entry count is stated as a lower bound (`at least N`),
and the directory-size bound is evaluated over the entries the walk reached.

The supervisor kills the whole process tree, descendants before the child: a case may spawn a
descendant in a process group of its own, so a group kill of the case child misses it, and the walk
must happen while the descendants are still its descendants. A signal handler records an interrupt,
termination or hang-up and does nothing else; the ordinary path notices the flag within one poll
interval, walks and kills the descendants, kills the child, removes the temporary root and exits
with code three, emitting no further verdicts.

`dev/helper.rs` is the helper child a supervised run is pointed at through
`--engine helper:<path>`. It speaks the same child protocol and selects one behaviour per named case
or reading from the environment the supervisor hands the child (`Supervision::env`), so a partial
run is produced deterministically and no test touches its own process environment:

| Variable | Behaviour |
|---|---|
| `GATE_HELPER_RUNAWAY` | a writer case allocates without limit |
| `GATE_HELPER_READING_RUNAWAY` | a reading allocates without limit |
| `GATE_HELPER_READING_HANG` | a reading never returns |
| `GATE_HELPER_SPIKE` | a case allocates above a lowered ceiling and finishes |
| `GATE_HELPER_HANG` | a case spawns a descendant in its own process group, writes its pid to `GATE_HELPER_PIDFILE`, then sleeps |
| `GATE_HELPER_NOT_CARRIED_OUT` | the helper's reader is the engine's own, for the gate test that judges nothing; the writer is the ordinary helper's, because the parent classifies every writer case as unjudged before a child starts |
| `GATE_HELPER_FAILING` | a case fails quoting its scratch path |
| `GATE_HELPER_BIG_TRANSCRIPT` | a case fails with a message larger than a lowered transcript cap |
| `GATE_HELPER_BAD_TRANSCRIPT` | a case writes a real transcript and then makes it unparseable |
| `GATE_HELPER_ABORT` | a case dies by `abort` |
| `GATE_HELPER_EXIT` | a case exits seven without a transcript |
| `GATE_HELPER_BIG_FILE` | a case writes one file without limit |
| `GATE_HELPER_FLOOD_FILES` | a case writes many files without limit |
| `GATE_HELPER_FLOOD_ENTRIES` | a case writes many empty files inside a subdirectory |
| `GATE_HELPER_ALIVE` | the directory a case records the instant it started and the instant it finished in, so a test computes how many cases a run had in flight from the record rather than sampling |
| `GATE_HELPER_SLEEP_MS` | a case holds itself open for the stated milliseconds, so a test can watch a run in flight |

Every other case does ordinary work. The memory, disk, interrupt and gate tests use it, because a sampled
bound needs a case that lives long enough for the poller to observe it, which an ordinary case that
finishes in milliseconds does not.

The holes are stated rather than closed: a run killed outright with an uncatchable signal cannot be
handled by anything and leaves its child alive; a harness killed outright leaves its temporary root,
its case roots and its transcript directory behind — the transcript directory for good, because no
sweep may take one; a double-forked descendant escapes a parent-walk; a case child that dies on its
own leaves its descendants reparented and unidentifiable, so a root whose owner died while its
children still live is reclaimed once the grace has passed rather than waiting for them; a write
through an already-existing memory mapping is not caught by `RLIMIT_FSIZE`, though extending the
file is; and the recording mode and the parent's own corpus enumeration stay in process, unbounded
in memory and on disk — the recorder is run deliberately and rarely, and its inputs are the corpus's
own generated documents; both are named here rather than implied to be covered.

A leftover root is reclaimed only when it carries the harness's own `.document-gate-root` marker,
no live process holds its claim, its recorded owner is no longer alive, and it is older than the
grace. For a root this harness created, the claim is what proves it live: it is the marker file,
locked by the run that created the root for as long as that run lives, and the kernel releases it
when the process dies, however it dies — so a probe that reads a live owner as gone cannot take a
root a run created and claimed. A free claim is not proof of abandonment: the recorded owner must
also be gone and the grace passed, and a root nobody claimed — an older harness's, or one created in
the instant before its claim was taken — is decided by the probe alone, which is the weaker evidence
it always was. A platform without advisory locking cannot test a claim, so it never reclaims a root
at all rather than guess; a claim that cannot be opened, a marker that does not parse and a probe
that cannot decide also leave the root for a later run. Each reclamation is reported on standard
error once the root is gone, so a root that disappears leaves evidence of what took it. The sweep
runs in the parent at the start of each pass and again before the readings, never in a child. The
harness's own root and every
case's child root carry the owner's start time before the nonce, so the normaliser strips the root
it is given and the child's and the parent's texts agree; `dev/tests/supervision.rs` compares an
in-process and a supervised transcript for a path-bearing failure.

The harness writes only inside temporary directories under the OS temporary area — the parent's own
root, created by `new_with` or validated when `at` is given one, and one child root per case, which
the parent creates before the child starts and reclaims when the case finishes — never outside the
OS temporary area: a root must be named `document-gate-…` and lie under the OS temporary directory, or
the harness refuses it. A root the harness did not create carries no marker, and so the sweep never
removes it. The transcript directory is not a root: it is a sibling of the run's root, named from it,
and carries no root prefix, so no sweep may take it, and the run removes it itself however it ends.
Being a sibling, it cannot collide with a root that happens to share its file name in another
directory. A child's failure prose is normalised against that directory and against the case's own
root, both paths before the nonces they carry, so a path either of them names cannot reach a verdict;
a transcript that parses is normalised against the case's root alone.

The whole run is bounded by `dev/harness.rs`'s `RUN_BUDGET`, a backstop rather than a target: a pass
measures a fraction of it, so reaching the budget means something is wrong — a case spending its full
per-case bound over and over — not that the machine was busy. A spent budget cuts the run
short: it prints no aggregate summary, reports the entries it did not reach as absent rather than
failed, and exits 3, the same cut-short exit a signal produces. A case nobody ran is not a case that
failed, and a case that is genuinely wrong or over its own bound still fails on its own verdict. The
budget is checked before a case is started, so a run that reaches it overshoots by at most the cases
in flight (the table's bound), each of which stops at its own bound: it is a backstop on the run,
not a hard ceiling on the case in flight, which its own bound decides. The recorder refuses a
cut-short run, so a baseline can never be missing an entry nobody judged. Inside the budget each case
has its own bound: the in-process path runs a writer and a reading under `dev/harness.rs`'s
`WRITE_TIMEOUT` and `READ_TIMEOUT`, and the supervised path gives a writer case
`dev/supervisor.rs`'s `WRITER_TIMEOUT` (`dev/harness.rs`'s `WRITE_TIMEOUT`, fixture construction and
canonicalisation) and a reading `READING_TIMEOUT` (the two bounded engine calls and the fixture and
canonicalisation). An engine that hangs on every case or every
document is cut short in bounded time rather than once per call. A case or reading that does not
finish within its bound is that entry's own problem — a timeout recorded as its outcome — and the
rest of the corpus still runs; the recorder refuses to bake such a run into the baseline, because a
timeout measures the machine rather than the bytes. The in-process path — the recorder and the
fake-engine tests — still abandons a timed-out writer thread, which may keep writing into that
case's directory after the verdict is decided, and an abandoned reading thread still holds one of
the reader's permits, so two hung readings there make every later reading time out (each still with
its own verdict). The gate's supervised path has neither limit: each case is a process, and per-case
reclamation bounds what is live. The recorder is the one phase the supervisor does not bound, in
memory and on disk.

The writer engine runs with its case's own directory under its case root as its working directory —
never a workspace. On Unix it leads a process group of its own, so anything it starts is killed with
it; the supervisor walks the child's descendants before killing it, so an interactive Ctrl-C reaches
a running child through the ordinary teardown rather than leaving it behind.

A panicking engine — or a panicking corpus builder — is one failed verdict, not a dead run, and the
bounds on a document are verdicts too: a produced file past `dev/harness.rs`'s read cap, or a part,
package, XML nesting, page count, content stream or decoded total past the bound the canonical model
states, fails the case with a message rather than exhausting the harness. A child's stream keeps only
its tail, so a chatty run is truncated rather than failed. An image is charged its declared area
before it is decoded; any other stream is decoded first and then charged, so one stream's own
expansion is the decoder's, and the bound refuses the document rather than letting a document of many
of them exhaust the run. The comparison's own recursion is bounded above the model's deepest tree, so
a document the model can hold is never declared undecidable. None of these bounds covers an engine
that allocates without limit; the supervisor's footprint bound is what does, and an in-process memory
ceiling cannot produce a per-case verdict on this toolchain: an allocation failure aborts the process
and cannot be caught, and a global allocator may not unwind. Address-space and data-segment limits
cannot be set to a useful value here — the process's virtual size at start is hundreds of gigabytes
of shared cache and reservations — and the resident-set limit is an advisory hint, not a boundary.

The harness's own tests hold **one** heavy run in flight at a time per test binary: each test that
spawns the gate takes the permit from `dev/tests/common/mod.rs`, so the cap holds under any
`cargo test` invocation — from
`/` or from the repository root — and an operator's `RUST_TEST_THREADS` is left alone.
`cargo test` runs the test binaries one after another, so a suite run carries one heavy run at a
time. The cap is in the tests because supervision multiplies process spawning and several tests
spawn the whole gate, while the crate's own suite is not throttled.

Cases in flight are the walk's own: one worker per case in flight (the table's bound), each running
one child at a time, and the tests' one-run permit means a spawned gate never overlaps another
supervised run in the same suite. So a suite run carries one run's number of case children, not a
run's workers multiplied by the number of runs; two concurrent `cargo test` invocations are two
operators' runs, each carrying its own. A case is decided only by its own child's answer: a child
that cannot start or is killed by a bound is that case's verdict, and a case the run never started
produces no verdict — under memory pressure a legitimate case may fail or the run may take longer,
but no case is ever counted as passed without having been checked. The permit bounds the whole run
rather than its children, because a run also builds its fixtures and keeps its report; the walk's
worker count is what bounds the children.
