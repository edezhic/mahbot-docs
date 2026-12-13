# The gate

The instrument that judges the document engine against **what was recorded last time**. It runs a
corpus generated in code — 910 writer cases and 122 readings — through the engine's own writer and
reader, compares each transcript with `dev/baseline/baseline.json` by a declared canonical model per
format, and checks each case's declared effect.

**This is a change of meaning, and it is deliberate.** The gate used to judge the engine against the
JavaScript document kit: a green run meant "agrees with another implementation". The kit has retired,
so a green run now means "agrees with the record" — the gate detects *change*, not divergence from an
outside implementation, and a green gate is not a statement of correctness. A behaviour change is
accepted by re-recording the baseline and reviewing the difference, which is the only way the record
moves. The outside opinion that remains is the oracle's comparison (`dev/oracle/`): the engine's
Office pages against the pages LibreOffice laid out for the same documents, each workbook's cells
against the record's cell values, and the engine's PDF pages against PDFium. The baseline says what
"unchanged" means; the oracle says what the outside programs show.

The product's own reader sources stay here as byte-for-byte copies under `dev/reference_sources/`,
compiled in; one test — and the gate command's own crate run — replays every recorded reading
through them, so the engine is still held to reading as the product does, apart from the differences
a declared reading divergence names (§"Declared reading divergences"). The words this folder uses —
**the kit**, **the product reader**, **a declared reading divergence** and **the reference** — are
defined once in `../../INVENTORY.md` and used here as defined there.

Nothing here is part of the product. The product's tool layer — the model-facing description, the
argument schema, refusal wording, answer rendering, registration — is deliberately absent: the
harness drives the engine's own request-and-result contract and the reader's one bounded entry
point, exactly as the product does underneath its tool.

## Running it

The harness is a development-only test target of the engine crate, so every command is run from the
workspace root and reaches it through `cargo test -p document-engine --test gate`. Below, `gate`
stands for `cargo test -p document-engine --test gate -- --ignored --exact cli --`.

```
cargo test -p document-engine --test gate      # the gate: the crate's writer and reader against the baseline
cargo test -p document-engine                   # every ordinary test: the crate's, the gate's and the oracle's
                                                # (the isolated copy is on demand, below)
DOCUMENT_ENGINE_RECORD=1 \
cargo test -p document-engine --test gate -- --ignored --exact record_baseline
                                                # deliberately re-record the baseline, printing the diff
cargo test -p document-engine --test standalone -- --ignored --exact \
    the_crate_builds_and_tests_with_no_product_sources_present
                                                # the isolated copy; run it on demand, see below
```

The ordinary run is `cargo test -p document-engine`; it is optimised rather than a plain debug build
(the workspace's `[profile.dev]` sets `opt-level = 2` and keeps debug assertions on), because the
same hashing, parsing and encoding is four to twelve times faster and the face set's digest alone
reads about 600 MB in each process that asks for it. A full run takes a couple of minutes on this
machine, with compilation measured separately: a cold build is under five minutes and a rebuild with
no source change under one. The gate walks its corpus with several cases in flight (the table's own
number, below) and each still runs in a child of its own.

The isolated copy is the one check that does not run by default. It builds and tests the crate in a
temporary copy that holds only the crate's files, and it is the only check that proves a module that
was not copied, a dependency that resolves to a path, or a test that reaches for a product fixture
fails to compile rather than to scan. Run it before a change to the producing or the reading
behaviour, to packaging, to the module layout, to the dependencies or to an embedded asset is
considered finished: those are exactly what it uniquely proves. The ordinary run keeps the fast half
of the same check — `tests/standalone.rs::the_crate_stands_alone` resolves every manifest path and
every `include!` path and fails on one that lands outside the crate or names the product tree — so a
packaging change that breaks the copy is named in the ordinary run as well.

The published archive is built with `cargo package -p document-engine`; it leaves `dev/` out, and
the extracted copy is tested with `cargo test --features test-support`, which is what enables the
corpus builders now that packaging drops the self dev-dependency.

The hidden modes — `cli`, `child`, `helper_child`, `record_baseline` — are `#[ignore]`d tests of
that one binary, so `--exact` is not optional: a bare `--ignored` (or `--include-ignored`) reaches
every one of them in turn, and each exits the process, which aborts the test binary before it prints
a summary. `--nocapture` is not needed: a mode writes its report and its diagnostics to the
process's own stdout and stderr rather than through libtest's capture, so the identity lines, the
per-pair block, the aggregate summary and a supervisor's warnings reach the terminal however the mode
was invoked — and a summary's absence stays the signal that a run was cut short.

The `bun` toolchain the kit needed has retired with it. The derivation and probe scripts the harness
tree carried retired too — `parity/scripts/derive-docx-layout-data.mjs`, which drove the `docx`
package the kit pinned, and `parity/scripts/probe-pdf-bounds.mjs`, which drove the kit itself: the
captured parts and the three caps those probes measured are frozen expectations now,
so nothing re-derives them, and a change to any is a deliberate replacement rather than a re-capture.
The layout's width tables are not frozen that way: `dev/measure` measures them from the freely
licensed programs `assets/docx-layout/sources.json` records, and its ordinary test holds the committed
bytes to what those programs measure. The hand-written probes under `assets/docx-layout/probes/`
remain documentation, not part of a run.

The root workspace holds one member: `document-engine`, the engine crate the harness is a
development-only target of. `cargo test -p document-engine` runs the crate's own suite (including its
vocabulary restatement scan) and this harness; the harness is the `gate` target. The development
oracle is the crate's other development-only target, `dev/oracle_target.rs`: it records what
LibreOffice lays out for the documents the corpus declares, and it compares the engine's own output
against two outside opinions — the Office pages against that committed record, on content, each
workbook's cells against the record's cell values, and the PDF pages against PDFium, on pixels
(`dev/oracle/compare/README.md`). The Office half needs no outside program at compare time, so an
ordinary run compares all four families on a machine whose faces match the record's; only the PDF
half is skipped, with a stated reason, on a machine without PDFium, and only the Office half is
reported as not compared, with a stated reason, on a machine whose faces differ. It is a report, not
a gate. The third target, `dev/measure.rs`, is the instrument the Word layout data is measured with:
its hidden `write` mode rewrites the tables and their record from the font programs, and its
ordinary test recomputes the tables it can measure and compares them with what is committed, naming
the two it skipped without the fetched program.

The harness needs no external runtime: it drives the crate's own writer and reader, and the
product's reader sources compiled in. A pass — 910 cases and 122 readings — is bounded by the run
budget below, a backstop rather than a target; a crate run makes two passes, the engine's own and the
product-reader replay's, each with its own budget. The suite walks the whole corpus with the crate's
engine twice — the gate test's run, which the tests that read its report share, and the determinism
test's second run, which must answer the same transcripts at a later moment — and the no-op
control's walks cost the supervision rather than the engine's work: a do-nothing engine still gets a
child and its fixtures for every case, and only the work inside the case is skipped. Every other
test walks only what it observes: a supervision test that watches what happens to one case runs that
case alone rather than replaying the rest of the corpus, while a test that drives the gate as a
command walks what the command walks — the whole corpus, or, for the one test that witnesses the
completeness guard, the first cases `GATE_CASES` names, which the guard then refuses. A subset run
reports no staleness, because the entries it did not walk say nothing about the corpus; the full walk
still checks staleness in both directions.

The baseline is a record of the engine's own writer and reader: a behaviour change is accepted by
re-recording and reviewing the difference, not by matching another implementation. `record_baseline`
loads the baseline on disk, prints how many cases and readings were added, removed and changed and
whether either identity or the face set moved, and only then writes the file. This baseline was
recorded on this machine; the build digest is machine-independent, so another machine with the same
sources has the same identity; a differing identity is a printed note rather than a verdict failure.
The strict identity check a run against the kit once had is gone with it: there is no second build a
run could be required to match, so the identity is **provenance** — it says which build recorded
the file, and nothing more. It is computed when this target runs, from the working tree, and the
crate has no build script: an ordinary `cargo build` digests no source, reads no lockfile and
spawns no compiler, so a consumer of the crate pays nothing for the identity. The product reader's
own identity is printed beside a run as provenance too; the baseline records the engine's identity
for both roles.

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

The gate exits `0` when the run passes, `1` when a case verdict or a replay reading fails or a
declaration is stale, `2` when the invocation or the harness is wrong, and `3` when the run was cut
short — by a signal or by its own budget. A cut-short run prints no aggregate summary: the absence of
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
| `dev/contract.rs` | What the product's reader prints and parses, exposed so a test can prove the engine crate's vocabulary is the same data, plus the three caps whose only source was the producing kit's own source text, frozen: `pdf_catalogue_max`, `pdf_catalogue_chars_max` and `edit_work_max_code_units`. Their values survive as data and nothing re-derives them, so the frozen table is what holds the engine to them. |
| `dev/reference/reader.rs` | The product's reader: `document::convert_document_file`, the one bounded entry point every product read passes through, plus the product converter's own detection verdict built from its `pub(crate)` primitives. Nothing in the gate's verdicts drives it; the product-reader replay does, from the gate command and from its test. |
| `dev/reference/crate_reader.rs` | The engine crate's reader: `document_engine::reading::{detect, read}`, whose shapes are already the harness's. This is the default reader. |
| `dev/reference/crate_writer.rs` | The engine crate's writer: `document_engine::operation::execute`, bridged from the product's request shape to the crate's `Request`/`Destination`. The crate's writer carries out the (operation, family) pairs the engine's own statement names, and the harness judges only those; the rest are unjudged rather than failed. |
| `dev/reference/noop.rs` | The negative control. |
| `dev/reference/helper.rs` | The parent's stand-in for the helper engine the bound tests point a supervised run at: it answers the identity and the coverage decision, and refuses to run anything itself. |
| `dev/reference_sources/` | Byte-for-byte copies of the product's reader modules, compiled here. `dev/tests/engine_contract.rs` compares them with `../../src/` and fails when they diverge. |
| `dev/host/` | The minimal host the reader sources need: the engine's own `vocabulary.json` and its typed rules views, `contain_panics`, and the handful of `util` helpers the readers call. |
| `dev/corpus/` | The writer scenarios (`cases.rs`) and their declared effects (`effect.rs`); `ledger.rs` records, per (operation, family) pair, what the crate's writer delivers — checked against the engine's statement and compiled for the tests only, never read by the gate; the document builders are re-exported from `document_engine::test_support`, their one home. |
| `dev/canonical/` | The canonical model, one module per format; each states what it compares, normalises, does not compare and refuses, and the diff. |
| `dev/pptx_capture.rs`, `dev/docx_capture.rs`, `dev/notices.rs` | The created deck's and created Word document's frozen parts: the archive readers the tests use, the sets the crate ships, and the one home of the licence notices' names, which the crate's identity and the archive comparison both read so they cannot disagree about what is a part. |
| `dev/crate_identity.rs`, `dev/codecs.rs` | The one rule that digests a build: the engine's own identity over `src/`, `vocabulary.json`, the font, the captured parts and the layout data, the product reader's over its sources and the host, and the codec list read from the lockfile. Computed when a target runs, so an ordinary build digests nothing. |
| `dev/modes.rs` | How a hidden mode is reached — the argument prefix and the re-invocation command — shared by the gate, the oracle and the measurer, plus the opt-in the destructive modes require. |
| `dev/measure.rs`, `dev/measure/` | The instrument the Word layout data is measured with: the tables, their record, `fetch-cjk.sh` for the one program the repository does not carry, and the ordinary tests that hold the committed bytes to what the programs state and the record's counts to the tables. |
| `dev/harness.rs` | Runs a corpus against an engine, compares, and produces verdicts. `run()` is the in-process path (the recorder and the fake-engine tests); `readings()` is the readings-only path the product-reader replay uses; `supervise()` is the gate's, one child per case. |
| `dev/supervisor.rs` | The supervised seam: the child protocol, the per-case bounds and their defaults, the poller, the descendant walk and its teardown, the signal flag, the claim that proves a root's owner alive, and the leftover-root sweep. `dev/README.md` is the one statement of what is bounded and what is not. |
| `dev/cli.rs` | The gate, and the same test binary's hidden `child` mode. |
| `dev/helper.rs` | The harness's helper child: the same protocol, with a runaway (writer or reading), a spike that finishes above a lowered ceiling, a hanging case with an own-group descendant, a path-bearing failure, an oversized transcript, two deaths outside any bound, and the three disk-bound shapes, each selected per case from the environment the supervisor hands the child. The bound and interrupt tests in `dev/tests/supervision.rs` and the gate test that judges nothing use it. |
| `dev/baseline.rs` | The recorded baseline, with the identity of the engine that produced it. |
| `dev/transcript.rs` | The normalised transcript: no paths, no nonces, no timings. |
| `dev/tests/supervision.rs` | The bounds and the containment: a runaway writer and a runaway reading are one failed verdict each (macOS, where the footprint bound is enforced), a case that finishes above the ceiling is failed too, each disk bound names itself and only its target, the directory bound outranks the entry bound when both are tripped, a writer and a reading that outlive the supervisor's own budget name the budget and nothing else, the transcript cap and an unparseable transcript name themselves, and an in-process and a supervised transcript agree. The sweep: a leftover root is reclaimed only when nobody claims it, its owner is dead and the grace passed; a sweep reports exactly what it took; a held claim outranks a probe that reads its owner as dead; a sweep never takes a run's transcript directory, which lives beside its root. The budget: a spent run budget cuts a run short without failing a case it never reached, and a run with more cases than workers never has more children in flight than its stated number. And each of the interrupt, termination and hang-up signals kills the case's tree and exits three. |
| `dev/tests/engine_contract.rs` | The engine crate's contract, proved from here: its vocabulary is the product reader's data, its result shapes carry every recorded field, its closed operation set holds every corpus operation and edit, the product reader copies are byte-for-byte the product's, and the host's media tables are the product's own. |
| `dev/tests/coverage.rs` | The corpus's depth: every reading mark is witnessed by a recorded reading or recorded as unproducible with its reason, every mark only the writing half prints is witnessed by a recorded case's answer or recorded unreached with its reason, neither ledger's "not produced" side names a mark a recorded answer really prints, every per-family failure verdict is witnessed, and every corpus document is in the baseline. |
| `dev/tests/teeth.rs` | The comparison has teeth: a reading or a produced case altered in a field its sample populates — a picture dropped, a note or a loss reworded, an output renamed, a produced file's content changed, a status flipped — fails it, and so does a detection answer changed for one input. |
| `dev/tests/declared.rs` | The declared reading divergences: a difference a declaration names passes and is listed with its reason and its field-level difference, a difference outside the named fields fails, a detection difference and a reader failure are never forgiven, the engine's own comparison forgives nothing, a declared document is compared past the difference cap, a declaration whose readings agree, whose document the record does not hold or whose document the corpus no longer reads is stale, and the committed file is checked and held to the corpus. |
| `dev/tests/pptx_create_parts.rs`, `dev/tests/pptx_create.rs` | What the model cannot see about a created deck: the shipped parts are pinned by digest and are exactly the crate's captured set, the core properties carry the engine's own name where the library stated its, two stamps and the library's revision, the application properties state the frozen slide count, notes count, titles, format string, and the engine's own application and company, the archive states exactly the frozen entry set, a `.jpg` and a `.jpeg` source both arrive as a `.jpeg` media part, and a created deck is one the crate's own editor can open. Permanent and outside the baseline. |
| `dev/tests/docx_create_parts.rs`, `dev/tests/docx_create_entries.rs`, `dev/tests/docx_assets_identity.rs` | What the model cannot see about a created Word document: the shipped parts and fragments are pinned by digest, the archive states exactly the frozen entry list as a set — folder entries included — and the crate's identity covers the captured parts and the layout data but leaves out the notices, the README, the records and the probes. Permanent and outside the baseline. |
| `dev/tests/pdf_create_shapes.rs` | What the PDF model cannot see about a created document: the description entries it drops — `/Producer`, `/Creator`, the two dates, a key the rules do not name, a date it does not validate and an entry cleared with an empty string — pinned as frozen values. The mark-by-mark drawing comparison retired with the kit; the graphics state a painted path is drawn under is pinned by the engine's own `tests/pdf_text_drawing.rs` instead. Permanent and outside the baseline. |
| `dev/baseline/baseline.json` | The recorded engine baseline (canonical documents, tens of megabytes — it grows with the corpus). |
| `dev/declared.rs`, `dev/baseline/declared-readings.json` | The declared reading divergences: the differences between the record and the product reader's answer that a person has declared deliberate, the field each lies in and the reason, and the replay that judges the readings under them. |
| `dev/cli.rs`, `dev/record.rs` | The gate, and the deliberate recorder that prints the diff before it writes. |
| `tests/docx_layout_modules.rs` (in the engine crate) | The layout's disposition table against the committed module list, walked in both directions in the isolated copy where the pinned package does not exist, with every row that is not a full port naming a probe the crate ships. |

The reader sources are **copies** under `dev/reference_sources/`, byte for byte those of
`../../src/`. Nothing here is a link, so nothing in this workspace can rewrite the product's
sources; `dev/tests/engine_contract.rs` reads both sides and fails when a copy diverges, which is what
makes a change to the product's sources fail the gate instead of passing unnoticed. A deliberate
re-copy is a small, visible change to this crate. (The `host` beside them is a hand copy of the few
product helpers the reader calls, and is part of the reader's recorded identity, so a change to it
is attributable too.)

The product modules' own unit tests are built and run with this crate's: the product reader's
136 tests are part of the suite, which is what proves the minimal host faithful. The harness's own
tests live in `dev/tests/`, with the model's, the harness's and the runner's unit tests beside the code
they test under `dev/`.

The behaviours only the producing kit once witnessed are pinned by the crate's own tests, not here:
`tests/sentences.rs` freezes every sentence the producing side prints, `tests/operations.rs` drives
every accepted pair to a file that reads back, `tests/fill.rs` drives template filling end to end for
the three OOXML families, and `tests/pdf_text_drawing.rs` freezes the graphics state a painted mark is
drawn under.

`cargo fmt` here can no longer rewrite the product's sources, so it is safe; a formatting fix
belongs in the files this crate owns.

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

The request the writer receives is the product's own: the same keys the tool builds
(`../../src/tools/document.rs` is where the shapes come from), with `$in/<name>` and `$out/<name>`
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
the `document-engine` crate's own shapes, re-exported so the product's reader answers in them and the
baseline proves them. The dependency runs one way: the gate is a development-only target of the
crate, and nothing in the crate's own `src/` names it — `tests/vocabulary.rs` fails a source that
does.

`dev/contract.rs` exposes what the product reader prints and parses, and
`dev/tests/engine_contract.rs` proves the crate's vocabulary is the same data. A change to one of those
shapes is caught by `dev/tests/engine_contract.rs`, which reads the recorded baseline, rather than by a
build identity: the identities hash the sources the product reader compiles, and these shapes live in
the crate.

Two conventions let a different engine answer the same corpus:

- **A refusal is the engine's own.** The transcript carries the class (`usage` for the caller's to
  fix, `internal` otherwise) and the reason the engine gave, and the gate compares both;
  `Expect::Refused(Reason::contains(…))` additionally requires the reason to mention the case's own
  fragment. A reason that is partly a third-party library's is declared as
  `Reason::template("… {} …")`: the engine's own words must frame a non-empty variable, and the
  transcript records the variable as `{{variable}}`, so a different library message does not fail a
  case the engine answered correctly. What the product prints *around* a refusal — its `usage:`
  prefix and hint — never enters the transcript, so it is not the harness's to reproduce.
- **The engine names its outputs, and the corpus records those names.** The crate's `execute` is
  given a destination (a directory and a base name) and derives `{base}.{ext}`, or
  `{base}_part{n}.{ext}` for a split — the same rule the product's tool applies. Every corpus
  output is named that way; the split case's base is `basic`, taken from its own `outputs`
  (`$out/basic_part1.pdf`, …). An adapter implementing `Writer::run` turns the product request's output
  path into the crate's `Destination`: that directory, and the path's file stem as the base — for a
  split, the first output's stem before `_part1`. The engine's names are then the recorded ones,
  and transcripts compare by file name with no positional remapping. A unit test checks that the
  recorded split names fit that rule; the adapter derives the base itself.

The PDF writing side's font is `document-engine/assets/NotoSans-Regular.ttf`; the product's own
source copy embeds the same face at `assets/docgen/NotoSans-Regular.ttf`, and
`dev/tests/engine_contract.rs` compares the two digests. The reading side uses neither: it renders
with its own library, so the product reader's identity does not name a font.

The gate compares two answers per document: the reading and the engine's own detection. Detection
is recorded beside the reading, a difference is a failed reading named `detection differs: …`, and
a baseline recorded before detection existed is reported rather than passed. The product reader's answer
is the product converter's verdict rebuilt from its `pub(crate)` primitives, so the two classifiers
are compared without editing a source the product owns. A container whose directory decoder panics
answers `unreadable`, which is what the converter's own conversion answers for the same bytes.

A picture a reading writes is recorded by the SHA-256 of its whole bytes, whatever its size: a
size limit here would replace a large picture with a marker and hide a difference the gate exists
to see. Byte identity is the rule, not an approximation, and it holds across the two libraries the
two sides render with (see the recording section): the crate turns the newer renderer's text
defaults off, so a page it rasterizes is the same file the kit produced unless it draws one of
the shapes below. Three shapes are not reached by any recorded reading — a page that draws a
downscaled image, whose resampler changed, a page that draws an annotation appearance, which the
newer renderer draws differently, and a rasterized page whose own `/Resources` states only part of
what it inherits, which the newer renderer resolves from the nearest node rather than the merged set
— and the crate states them as limits of its page-render entry and of a reading's pictures. A
reading that rasterized one of them would fail here with its digest, and the difference would be
named with its reason rather than recorded again quietly.

## The vocabulary cross-check

`dev/contract.rs` exposes what the product's reader prints and parses, and
`dev/tests/engine_contract.rs` proves the crate's `vocabulary.json` is the same data: every mark
`reader_output.rs` exports, the fixed note sentences it prints, the unshown report, the font by
digest, and every `reading` and `limits` bound against `reference_reading`/`reference_limits`.

The `rules` section is no longer compared with anything: the kit's `rules.json` retired with the kit
and `vocabulary.json` is the one home of that data, so the pin had nothing left to compare against.
Three `limits` entries lost their source the same way — `pdf_catalogue_max`, `pdf_catalogue_chars_max`
and `edit_work_max_code_units` were read out of the kit's own source text — and `dev/contract.rs`
keeps them as a frozen table that the same test compares against the vocabulary, so a change to
either side is a reviewed diff rather than an invisible move. Their values survive as data; the proof
that they are the kit's numbers does not.

Every other value is read from where the product states it: `reader_output.rs` constants where they
are public, the source text of the reader's own modules where they are private, and the tool-layer
sources (`../../src/tools/`, `../../product-touchpoints/src/util/`) for the bounds above the reader.
The one exception is the legacy reader's four note sentences: they are inline in the reader's code
rather than named constants, so the harness states them and asserts each is present in the reader's
source verbatim; a reworded reader fails that assertion instead of being read. Everywhere else a
change in a source is read, not missed.

What it cannot see, and why:

- the comparison runs one way: every mark the product's reader prints must be in the vocabulary,
  except the sentences `contract::exempt_notes` names — a loss the engine states
  another way, so the note the product reader prints is deliberately not carried. A mark
  the vocabulary adds with no producer in the product (an engine reason) is not compared. The fixed note
  sentences are the one closed class checked both ways, because a note the vocabulary adds alone
  would be prose the engine never prints;
- the marks `reader_output.rs` exports, plus the fixed note sentences, are compared; every other
  mark the vocabulary states is not. They are not all templates: some are fixed, valueless marks
  the product's reader does print (`block_description`, `docx_mark_inserted`, `xlsx_boolean_true`). A
  change to the product's wording there would not fail this check; the recorded baseline proves
  those marks when the reading itself is ported and compared;
- a note is read from the product reader's source text, so the check proves the sentence is the
  product's own, not that the product prints it in that situation. The baseline is what proves
  the situation, once the reading is ported.

## The corpus

Every document is built at run time by `document_engine::test_support::build`; the harness never
asks the engine under test to create its own input, and no sample document is committed. The
builders have one home in `document_engine::test_support`, which the crate's own tests read too, and
`corpus` re-exports them rather than holding a copy. Coverage is by behaviour:

- `create` for all four output formats;
- `create`'s PDF family in depth, since it is one of the families of that operation the crate's
  writer carries out: the two layouts (one page per picture, and the text column that breaks pages),
  every block it draws at every heading level, a numbered list beside a bulleted one, a ragged table,
  a table past the writer's Word-only column bound of 63, a word cut mid-way, a whitespace-only
  paragraph, the two code points the two languages' whitespace definitions disagree on, a picture
  given both sides and one taller than the page, the characters the bundled face cannot draw, and the
  answer's unsupported list; the metadata shapes (an unknown key, an empty object, a non-object
  value, a cleared entry, and a null object on each of the three fresh-document paths); and the
  shapes the kit faults on, each with the class it answers, beside the two pairs of adjacent
  checks a case can straddle;
- `create`'s presentation family in depth, since it is another of the families of that operation
  the crate's writer carries out: every block the family accepts at every heading level, the
  blocks it silently ignores and the ones it refuses, each naming the block it was on; the
  internal faults a wrong-shaped value answers, beside every adjacent pair of checks a caller can
  violate at once; the four size spellings (the default reached by omitting the value and by
  passing null, the three the rules name, a non-string and an unknown name refused); a table with
  headers, one left empty, one carrying only headers, a ragged one, one whose grid width rounds,
  and each wrong-shaped table value; a numbered list beside a bulleted one and one longer than the
  product's bullet bound; pictures at their natural size and fitted, given one side, broken, of a
  refused extension, WebP and JPEG, beside the extension-to-content-type-to-media-name chain, and
  a picture the flow takes before the wrap beside the one it takes after it; speaker notes, a
  slide carrying two notes blocks, a notes-only slide, a blank notes block that produces no page,
  and a deck whose first slide carries none; a character outside the basic multilingual plane; a
  paragraph past the edit path's text bound; the blocks that push a deck past a slide edge; and
  the sheets and metadata values the family never reads;
- `create`'s workbook family in depth, since it is one of the families of that operation the
  crate's writer carries out: one sheet and several, a sheet that takes the name its position
  derives, rows of text, numbers and booleans, an empty row beside an all-empty one and the empty
  cell both serialisers treat differently, two non-overlapping merges and a merge past the cell
  bound, a cell past the column bound, a formula cell beside a string that begins with `=`, the
  five number spellings (an integer and a float rounded past 2^53, one past the 64-bit range, one
  in the exponent branch and one between the fraction and exponent thresholds), the two prefixes a
  sheet is named by, the five orderings two faults can be paired in, a content list carrying a
  harmless block, a null header and footer, a null footnote and a block that is neither null nor
  an object, and every refusal and fault the family prints — a null name, a null `merges`, a name
  used twice ignoring case, a malformed range with its row and its column out of range, an
  overlap, a header and a footer (empty strings included), and a block only a Word document holds;
- `create`'s Word family in depth, since it is one of the families of that operation the crate's
  writer carries out: every block kind with a footnote beside it, a numbered list beside a bulleted
  one (they take different numbering definitions), an empty table beside a header-only one and a
  table past the edit path's column bound, a picture at its natural size, given one side, past the
  page's edge and in WebP, the `{page}` and `{pages}` tokens in one part and in two, a `{page}` with
  no count beside it, and the `size` and `metadata` values the family never reads; the text the
  layout must break without a space (Chinese and Japanese, and Arabic); the layout situations that
  move a number — rows spanning pages, a footnote at the bottom of the first page, a picture pushed
  to the next one, a tall header, and a contents entry that wraps — and the numbers a heading's own
  size decides: forty level-1, fifty level-2 and sixty level-3 headings each cross a page boundary,
  sixteen of each level together cross it, and an empty or space-only heading is the line that
  crosses it; a contents entry's page number ends on its right stop, at each level and mixed, with
  the wrapped title whose last line carries the number, and a contents block with no page-count token
  beside it; the four link shapes a caller can state beside the two addresses the kit refuses;
  and the direct-call shapes a typed port would guess wrong: a scalar bullet, a level that is text, a
  list with no `items` beside an empty one, a row or a `headers` value that is not an array, a block
  that is not an object, and a table whose rows mix an array with a number;
- `fill_template` for all three template families;
- the Word and presentation fill in depth, now that a section takes a list: a table row that
  repeats once per value with the header and total rows kept (`rows`, and the deck's own
  `rows`, whose row ids are numbered past the sample's own), a body of two rows whose every
  copy keeps every row distinct and whose frame holds them all (`two_row_body`), a paragraph
  loop that repeats once per item (`sections_repeat`), a nested section that repeats inside
  each repetition with a name read from the enclosing scope (`nested`), a map that is a
  section's own scope (`map_section`), an empty list that produces nothing — leaving the note,
  or rendering the template's own inverted marker (`empty_list`, `empty_rows`) — a repeating
  paragraph whose copies after the first drop the body's one header reference and declare
  themselves continuous (`repeated_section`), a name every copy of a section lacks, reported
  once with its count (`missing_from_every_item`), a name only some copies lack, named by the
  first few paths and then counted (`missing_many_items`), a section inside a repetition whose
  own section is empty, noted once by its path (`empty_nested`), a map no tag addresses, which the fill
  leaves alone (`unused_map`), a structure where one value is expected, refused by name — a
  list, a named map, `{.}` inside a list and `{.}` at the root (`list_in_placeholder`,
  `map_in_placeholder`, `dot_in_placeholder`, `dot_in_root`) — and a member whose value is
  null, which is a name no value answered (`null_value`);
- the workbook fill in depth, since it is one of the families of `fill_template` the crate's
  writer carries out: a shared-string table's whole-cell, partial and unreferenced entries, a
  whole-cell number beside a boolean and a formula-looking substitute written as text, a formula
  cell whose cached value the refresh computes from the number the fill wrote, an address-less
  cell and a run set collapsed to one, a row number no `u32` holds and one at `u32::MAX`, each
  followed by a row without one, a literal past `u64` in a number cell, a worksheet part the name
  pattern does not reach, an archive ordered differently from the sheets, a duplicate part name, a
  package with no `[Content_Types].xml`, an array, a string and a scalar value map beside the
  structures and nulls it refuses, a macro-enabled sample named as one and under an ordinary name,
  a signed sample, a template's main type under a workbook's name, another family's package, and a
  file that is not a ZIP;
- every `docx_edit` sub-operation (9), every `xlsx_edit` sub-operation (14) and every `pptx_edit`
  sub-operation (14), each with the precondition it needs — a second sheet to move, a merged range
  to unmerge, a picture to place, a paragraph to remove that is not the last one;
- the workbook edit in depth, since it is one of the actions the crate's writer carries out: one
  case per sub-operation against a plain workbook, and a case with its own identifier for each
  behaviour the action promises — a merge that keeps the content it covers and each way a merge is
  refused, the only-sheet and last-visible-sheet refusals beside a hidden sheet removed while
  everything left is hidden, the parts a deleted sheet leaves behind and the sheet-scoped names it
  drops, what a move remaps, the dangling references named after a rename and a removal, the count
  of formulas left behind when a row or a column shifts, a number, a boolean and a formula written
  into a cell, a number format beside a value, a cell range as a format target, a column and a row
  as targets carrying a width and a height, a column-wide range refused, the edit-count, text-length
  and format-target bounds — the text bound with a multi-byte value, so counting characters rather
  than bytes is what the case tells apart — a macro-enabled input whose copy keeps its extension, a
  signed package, and the chart and pivot notes a content change raises. The sheet-part readers are
  exercised over a self-closing empty cell and a self-closing row: a cell write, a column shift and
  two inserts in one call each keep the element beside the empty one, and an insert undone by a
  delete leaves the sheet as it was. Three refusals name the input itself — another family's
  package, a package with no family part, and one with no `[Content_Types].xml`, met by a
  part-adding edit, by a duplicate sheet name and by a formatting edit, since the styles path asks
  for the content-type list before it declares a styles part. Its inputs are generated for the
  purpose: a workbook holding charts, a pivot cache, defined names (global and sheet-scoped), an
  existing picture and its drawing, merges over content, conditional formats, a data validation,
  hyperlinks, a page break and a table; a macro-enabled copy of it with a signature part; and the
  small workbooks each sheet refusal and each self-closing case needs;
- the Word edit in depth, since it is another action the crate's writer carries out: one case
  per sub-operation against a combined document, and a case with its own identifier for each
  behaviour the action promises — every occurrence in every matching paragraph rewritten, a
  fragment reaching across a paragraph boundary, a replacement spanning differently formatted runs
  and the loss it raises, inserting before, a match across a tab, a find carrying the reader's own
  label, a header's, a footer's, a footnote's, an endnote's and a comment's text refused as that
  part's, a table of contents' entry refused as the field's, a field's cached result, text a
  tracked deletion holds, a heading the table lists protected through its bookmark, a text box's
  and a table cell's own text addressed, a removal refused for a page break, a section break or the
  last paragraph of a container, each run property, size and colour, each one switched off, each
  paragraph property with its indent, spacing, line-spacing rule and list level, a style resolved
  against the styles part and a built-in one the document does not define, a list definition
  allocated, a list cancelled in place and one cancelled through its style, the six text-length
  refusals, a package whose paragraph properties, run properties or numbering root cannot be read
  refused by name, one with no body refused rather than appended to, a picture at its own size, at
  a stated size and past the page, a table after a paragraph and after a table cell's paragraph, a
  table at the writing action's column bound and one past it, a call whose second edit acts on the
  text the first wrote, the markup an edit reached without naming it (a bookmark, a comment, a
  hyperlink, a footnote and an endnote reference, a tracked change, a page break, a section break),
  a strict-dialect document, a macro-enabled input whose copy keeps its extension and whose
  signature note is reached, and a document with revisions tracking on. Its inputs are generated
  for the purpose: one combined document holding a header, a footer, footnotes, endnotes, comments,
  tracked changes, a text box, a picture, numbering, a section break, a field, a bookmark, a link,
  a table and a table of contents with its bookmarks; the same document with a macro project and a
  signature part; one with revisions tracking on; a strict-dialect document; a document holding a
  table at the column bound; one whose text sits beside a page break and beside a text box that
  ends a section; one whose own markup is broken where a call writes (a paragraph's properties, a
  run's and the numbering part's root each opened and never closed); and one with no body at all;
- the presentation edit in depth, since it is another action the crate's writer carries out: one
  case per sub-operation against a plain deck, and a case with its own identifier for each
  behaviour the action promises — a deck stating no slide size, read at the four-by-three default
  a reading uses rather than the size a created deck gets, and the title frame and table column
  placed by that geometry; a deck with no slide layout, one with no notes master, one whose slide
  declares a notes part the package does not hold, and one with no `[Content_Types].xml`, whose
  refusal comes before the edit-count bound; a slide list that does not number the slides the
  reader shows, where a move, a copy and a placement after a slide are refused while an append and
  a deletion resolved by relationship target are carried out; a list ordered differently from the
  file names and still accepted; a section list and custom shows carried through untouched; a
  macro-enabled deck whose copy keeps its extension and whose new slide states the plain slide
  content type; a signed deck, whose note is raised for a call that changed the file and not for
  one that wrote the bytes a run already had; a deck holding a chart, a picture, a comment and a
  diagram, so a deletion leaves those parts behind and a copy shares them while gaining its own
  notes part; a paragraph of differently formatted runs and the replacement loss it raises; the
  partial-run and whole-paragraph notes a formatting request raises; table cells addressed by
  `add_paragraph` and `remove_paragraph` and a cell address refused by the find-based text ops,
  where a shape's last paragraph is refused and a cell's is blanked, a slide's second table
  addressable beside its first; a new slide built on a layout named by name or by position, or on
  the deck's default, with the frame the engine places itself where neither the layout nor its
  master states one, the layout's own typography inherited where the layout styles a title it does
  not frame, and a spare content placeholder left empty, and the refusals a layout raises — no
  placeholder that holds bullets, no such name and no such position; a picture and a table placed
  past the slide's edge; slides with no shape tree and no text body; a notes part with no body; a
  slide stored outside `ppt/slides/`; a slide slot the package cannot resolve; a deck that lists
  no master, whose layout parts are still offered in part-number order; and the find refusals — a
  fragment across a paragraph boundary, the reader's indentation, its label, a tab, a diagram's
  text and a comment's text. Its inputs are generated for the purpose: one deck per promise (no
  size, no layout, no notes master, a missing notes part, no content types, a list that disagrees
  and one reordered, sections and custom shows, a macro project, a signature part, the
  chart-picture-comment-diagram deck, a body of mixed runs, a table whose cell holds two
  paragraphs, a merged table cell, a deck of five layouts whose placeholders state their own
  frames and text, the fifth styling its title without framing it, decks with no shape tree or no
  text body, a notes part with no body, a slide outside the slides folder and a slot that resolves
  to nothing), and the diagram-bearing deck the reading corpus already holds, whose diagram text a
  case supplied to the kit so its refusal names the diagram while the crate derives the same text
  itself;
- the eight PDF actions, with form filling over every field kind a form can hold and flattening
  both on and off;
- the five PDF page actions in depth, since they are the actions the crate's writer carries out
  without a package: a rotated page (its turn stated on the page tree) rotated, cropped and
  resized; a rich document — a picture, a filled form field, a page-level attachment, an outline,
  page labels, a structure tree, marked content and a description — merged, and rotated, cropped
  and resized; a hybrid form rotated, which keeps its XFA entry because only a fill drops it;
  a page whose annotation has no geometry, so the resize note is reached; a third
  distinct document, so a merge's order is judged; a description passed to each action; a merge of
  no input and of one; a split whose group names one page twice, so the produced part holds two
  page objects; and the refusals the kit itself makes — a quarter turn that is not one, an
  area of the wrong shape, outside the page or degenerate, a side a page cannot be fitted into, a
  description value that is not text, an encrypted file, a page with no visible area, a page the
  document does not have and an input that is a PDF by its magic bytes alone;
- the three PDF drawing actions: text drawn with defaults, with Greek and Cyrillic, with a
  character the font lacks (the answer lists it), inside a stamp, turned, and off the page (the
  note names the page); a picture fitted whole, sized by one side, placed off the page and turned
  with a rotated page, and one whose image chunk carries a damaged checksum (the kit embeds
  it, so the writer does too); a picture refused as WebP or as a broken PNG, and a side or implied side
  outside the rule; a form filled and kept, filled and flattened (with its appearance text read),
  with a Greek-and-Cyrillic value, with a value the font cannot draw, with a checkbox and a radio
  set by their states, with a radio whose export value names its widget's on-state and one whose
  option outruns the states it has, with a field listed as an annotation beside the widget it owns
  (the flatten removes both references), with a widget whose `/P` names no page (the flatten
  reaches the page whose annotations list it), with a multi-line field wrapped at the fitted size
  and another wrapped at the size it states, with a value past the field's own `/MaxLen`, with a
  combed field drawn one character per cell, with an option list drawing every option it offers,
  with one whose `/Opt` entries are value-and-display pairs (the appearance lists the display
  name), with a push button whose caption is drawn into its appearance, with a value map that has
  no entries (a number, which leaves every field as it was), and described; a hybrid form — an
  ordinary form that also names an XFA entry — filled with a value, with an empty value map, with
  a scalar value map, and flattened, each of which drops the form's entry so a viewer that prefers
  the packet shows the fields, once more with the form written in the catalog rather than as an
  object of its own; and the form refusals — a missing field with its catalogue, a pushbutton, an
  option outside the list, an option list with no choice, a checkbox given a state name, a
  structured value, a value map that is a string or a list (indexed by the name its entry states,
  so the field it names is the index), a combed value wider than its cells (the kit's own
  layout failure), a pair whose display entry is not text, a text widget that states no rectangle,
  a button that states none and is regenerated, and a button that states none while flattening, a
  signature field whose appearance is never regenerated (the library's own failures), and a radio
  group whose `/Opt` entries are pairs, which names no export value and so offers no choice;
- the failure side: requests the engine refuses as the caller's to fix, and one it accepts and
  fails to carry out (a PDF whose `/AcroForm` is not a dictionary).

The reader corpus is the same generated documents plus the negative and depth cases:

- one document per family the reader reads, with the features that family has: Word comments,
  tracked changes, text boxes and charts; workbook charts, comments, defined names, hyperlinks and
  hidden rows; presentation tables, charts, hidden slides, comments, layouts and diagrams; a PDF with
  annotations, form fields, an attachment, a description and a page that states no `/MediaBox`;
- the legacy `.doc`, `.xls` and `.ppt` families, each a compound file (CFB) assembled byte by byte
  in `document_engine::test_support::legacy_formats`, including cut stories, a chart and notes, and
  a container that is that family by name alone, so its corrupt verdict is witnessed;
- a document with more than six pictures, one whose text exceeds the spill threshold, one whose
  embedded picture is larger than 64 MiB, and one just over the size the product documents — the
  reading has no size gate and records a big picture by its digest, and the corpus exercises both
  rather than assuming them;
- a page whose picture is defined only on the page tree's own `/Resources`, not on the page's: the
  product reader merges the inherited resources, and the crate reads it because its newer structure
  reader stopped carrying them, so the engine's own page-tree walk supplies what the page inherits.
  It is a corpus case because both readers can read it, and so is the one page shape the two answer
  differently — a page stated inline beside a reference, which the product reader draws one of and
  the engine draws both — because a declared reading divergence names the difference (§"Declared
  reading divergences"). The shapes no recorded reading is one of — among them a page tree nested
  thousands of levels deep, which the product reader overflows on, and a page whose dictionary nests
  past the reader's bound, which it reads — are witnessed by `document-engine/tests/pdf_page_tree.rs`
  instead;
- the negative side: a truncated package and PDF, an empty file, an empty package, a renamed file,
  a package under a name claiming another family, a package under a name claiming none, a ZIP that
  is not an Office package, and an encrypted package;
- a truncated workbook and presentation and a corrupt legacy workbook and presentation, so every
  family's corrupt verdict — `.docx`, `.xlsx`, `.pptx`, `.doc`, `.xls` and `.ppt` — is witnessed;
- a fixed, recorded set of mutations of the corpus (a flipped byte, a truncated head, a renamed
  part), recorded from the product's reader like every other input, so the crate is compared
  against what the product makes of those bytes rather than against a guess.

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
  because the file states no text for it. The twelve formula workbooks are `formulas.xlsx`
  (arithmetic, text, dates, a shared formula, a spill, a converging circular reference, defined
  names with scope and a formula reading one, a cross-sheet reference, a stale cache, a function
  outside the manifest, an undefined name, a whole fifteen-digit number stated and computed, an
  argument's own error carried through a function, and a volatile function with no instant
  stated), `formulas-dates.xlsx` (the 1904 system), `formulas-macro.xlsx` (a macro project, an XLM
  macro sheet), `formulas-external.xlsx` (an external workbook), `formulas-hidden.xlsx` (a visible
  sheet reading a hidden one), `formulas-tables.xlsx` (a data table, a legacy array, a spill and a
  blocked spill, a cell that reads a blocked spill's anchor, a spill wider than the sheet, every
  error the engine produces — the classic seven beside `#SPILL!` and `#CALC!` — the
  data-connection errors it reads, a formula for each remaining uncomputed reason including one
  nested past the parser's bound, a random function on the hidden sheet, and a table read as a
  bare name and with `[#Data]`, `[#All]` and one column) and `formulas-derived.xlsx` (a legacy
  array whose rectangle the file states the way Excel writes it — the formula and the range on the
  anchor, only a value on the cells below, stale — a formula reading them, a computed number under
  a format the reader declines, a stored text that is the empty string, two dynamic arrays, marked
  by their cell metadata, whose declarations are wider than the results they fill — one spilling
  two cells into five, one filling a single cell — a legacy array formula entered over two cells,
  four legacy array formulas whose one answer — a number, a one-cell array, a text and an error —
  repeats across the rectangle each was entered over, a legacy array whose result is shorter than
  its rectangle so the surplus carries `#N/A` and a formula reading that surplus, a legacy array
  whose result is longer than its rectangle so it is truncated to it, a legacy array entered over a
  two-by-two block, a dynamic array whose declaration is narrower than the result it fills, and a
  dynamic array whose formula answers an error so its declaration stands and the cell below keeps
  the file's value), `formulas-families.xlsx` (one formula on each of eleven function families,
  the two decimal-rounding cases, the two places above a value, a count and a blank count over a
  range holding an error, a conditional total and an error fallback over a range, the two
  aggregates that take the whole of what they are given, a text value inside an array, `CELL`
  and `INFO`, the arrays a window, an address and a range branch spill, the array a caller
  writes in an argument a function reads as one value — a criteria array, a rank, an index, a
  lookup value, a stack of choices and a reference that answers one number per row it covers — a
  name `LET` binds to a range and to an array, both approximate match modes, a reference to a
  spill's anchor, ranges that do not line up, a sort index that is not a position and a multiple
  of a negative significance), `formulas-arrays.xlsx` (the legacy array formulas as Excel saves
  them: a choice, a maximum, a rounding, an absolute and an error guard over a range, and the
  coercion rules that separate a value inside an array from one inside a reference) and
  `formulas-witnesses.xlsx` (the manifest's own witness: one row block for every function the
  engine implements, its ordinary call, one call per shape kind — a range, an error argument, an
  omitted argument and text where a number is expected — and, where a function lifts over an
  array, the call that shows it lifting) and `formulas-bounds.xlsx` (a formula past the text
  bound and a call past the argument bound, each with the sentence it is named by) and
  `escapes.xlsx` (the format's own `_xHHHH_` escape spelled on a sheet's name, a value, a defined
  name, a table's name and a column: `D_x0061_ta` is the sheet `Data`, `_x0031_` is the number
  one, a formula over the defined name computes 2 where the file states a stale 3, a structured
  reference names the table and its column, and a text that spells the escape reads as the text it
  spells — the page, the reading and the computation read each one as the characters it names). A volatile
  cell's value cannot be recorded; the reading corpus states no moment, so a date or time
  formula is uncomputed and its line says so, while a random function reads a seed derived from
  the shape of the document's formulas and the reading's notes say that it did. Both are
  deterministic.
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
  corpus's eight formula workbooks are recorded too — `xlsx/formulas`, `xlsx/formulas-dates`,
  `xlsx/formulas-tables`, `xlsx/formulas-volatile`, `xlsx/formulas-families`, `xlsx/formulas-arrays`,
  `xlsx/formulas-witnesses` and `xlsx/formulas-written` — and judged on their cells, not their
  pages, so the reference's own answer is held cell by cell for every function the manifest
  implements and for the shapes that change a function's answer, where a wrong value would
  otherwise pass unnoticed. A witness is complete over the manifest: a test fails on a function
  the table does not name, on a witness that states no shape, and on a call the engine cannot
  compute or whose array answers another shape than the table states. The decisions live in
  `dev/oracle/compare/cell-decisions.json`, and a decision the comparison no longer bears out is
  stale and fails the run. `dev/oracle/README.md` states the recalculation pin and the pass rule.

## Declared reading divergences

The record holds the engine's own reading, and the product-reader replay holds the product reader to
it. The engine is meant to read more than the product, so requiring the two to agree everywhere would
leave only two ways out of a difference: abandon the gain, or leave the replay failing for good.
Neither is acceptable. A difference is therefore **declared**: the document, the fields it lies in and
the reason are data beside the record, and the replay forgives exactly those fields on exactly that
document.

`dev/baseline/declared-readings.json` holds them, with a schema version, so a file written for
another shape is refused rather than read as this one. It is a sibling of the record, so
`--baseline <path>` names another record with its own declarations beside it, and a record with none
beside it has none — the strict reading, which forgives nothing. One entry per document:

```json
{ "document": "page-dictionary-inline-beside-a-reference.pdf",
  "fields": ["[\"reading\"][\"images\"]", "[\"reading\"][\"notes\"]"],
  "reason": "…" }
```

A declaration states exactly one of `reason`, the sentence itself, and `reason_key`, the key of a
sentence the file states once under `reasons` — several documents that differ for one cause share the
sentence rather than repeating it, so a correction is one edit rather than one per document.

A field is a path in the comparison's own spelling — the path a failed comparison prints, so a person
copies it out of the replay's output rather than translating it. A field must name something inside
the reading, and a field covers every difference at or under it: `["reading"]["images"]` covers
`["reading"]["images"].length` and `["reading"]["images"][0]["sha256"]`, and never
`["reading"]["imagesX"]`. The reading as a whole is refused as a field, because a declaration that
forgives the whole reading is a document-level claim — the one thing this mechanism exists to
prevent. The narrower the field, the tighter the pin: within a declared field any difference is
forgiven, which is what naming the field means, so a difference that moves elsewhere on the
document, into a field no declaration names, fails.

A difference between two successful readings is the ordinary case, and the most valuable one is
declarable the same way: a document the product reader answers as unreadable while the engine reads it
differs in almost every field of the reading, so a declaration lists the fields the two answers differ
in — the outcome, the reason one side states, the text, pictures, notes and report the other states,
and both flags — and the reason says what the engine delivers. What a declaration may never forgive:

- a difference in what the document is detected as — detection is compared beside the reading and is
  an instrument question, not a reading gain;
- a reading that produced no transcript, a record that does not hold the document, and a reader that
  failed or timed out: those are failures of the instrument, and the verdict names them;
- anything on another document, or in another field of the same one.

The replay runs in the gate command's crate run and in `the_product_reader_answers_what_the_record_says`;
both print every declared divergence with its reason and a bounded list of the field-level differences
it forgave, with a count of those past the bound, under a `product reader:` header so its lines cannot
be mistaken for the crate run's, and the summary states how many readings the record holds, how many
were replayed, what agreed, what was declared, what failed and how many declarations are stale. The
product reader states no family for a picture, so no reading here is ever reported as not compared. A
reading that agrees is counted, not printed, so the report is the divergences and nothing else.

Re-recording and declaring are two deliberate acts, in that order: the record moves first, the replay
then prints the field-level difference the change left, and a declaration forgives it. A declaration
written before the record moves names the difference the old record had, so it is likely to be
reported stale once the record is the engine's new answer.

The replay runs in process, as the recorder does: its inputs are the corpus's own generated
documents, and each reading is bounded by the harness's reading timeout on a thread of its own, so a
reading that hangs is that reading's own verdict. What that leaves open is stated with the other
in-process limits §"Supervision and the bounds".

A declaration that no longer corresponds to a real difference is **stale**, and staleness fails the
run as it does in the oracle's comparison. Three shapes are stale:

- a declared field no longer differs — with every field, the two readings agree;
- the record does not hold the document;
- the document is one the corpus no longer reads, which is what keeps a gain from being dropped by
  removing its document from the corpus.

The summary counts stale declarations per document: one declaration with two fields that both stopped
differing is one stale declaration, and each stale field is printed.

A declaration is a statement about a difference, not a claim that the engine is better: a difference
where the engine delivers less is declarable too, with a reason that says why, which is how a known
loss stays named instead of being recorded away.

The policy applies to the product-reader replay alone. The crate's own reading against the record and
the no-op control compare with no declarations at all: a control that can be forgiven forgives
nothing. `dev/declared.rs` holds the shape the file must have, the matching rule and the replay; the
readings that agree with the product stay byte-identical, and forty-one do not. Each declaration states
its document and the fields it lies in in `dev/baseline/declared-readings.json`; a reason several
documents share is stated once under `reasons` and named by a declaration's `reason_key`, so a
correction is one edit rather than one per document. This list names what each one is:

- `page-dictionary-inline-beside-a-reference.pdf` — a page tree that states a page inline beside a
  reference, which the engine draws and notes the text's numbering as not the tree's. That note is
  the mark `note_pages_unaligned`, which the reading ledger witnesses from this document because the
  corpus can now hold a shape the product reader answers differently;
- `two-columns.pdf`, `tagged-two-columns.pdf`, `rotated-two-columns.pdf` and
  `right-to-left-two-columns.pdf` — pages whose columns the content stream states row by row, which
  the engine reads down one column and then the next; the second is the same page in a document that
  states its own reading order in a structure tree, which the engine does not consult; the third is
  turned a quarter for display and the fourth is written right to left. Each names
  `["reading"]["text"]` alone;
- and nothing is declared for `columned-table.pdf` or `ruled-table.pdf` — a table of short cells and
  a table of prose cells ruled between its rows, each of which a person reads row by row. Both are
  read as the product reads them, which is what holds the fallback to its word: a page that rules
  its rows is tabular, so it keeps the order its content stream states;
- `basic.pdf`, `lost-text.pdf`, `partial-text.pdf` and `without-media-box.pdf` — page pictures drawn
  with the engine's own face set where the product reader draws them with its library's resolver.
  Each names `["reading"]["images"]` alone, so the text, notes and report those readings state stay
  compared;
- `basic.pptx`, `template.pptx`, `many-pictures.pptx`, `diagram-media.pptx` and `layout-deck.pptx` —
  decks whose reading states the deck's layouts and each slide's own layout, which the product reader
  never prints, so a caller can name the layout it wants instead of learning the names from a failed
  call. Each names `["reading"]["text"]` alone;
- `broken-deck.pptx` — the same, and a slide whose relationship list stops inside a tag is named by
  the part it stopped in, where the product reader throws the list away and names the slide whose
  list it was. It names `["reading"]["text"]` and `["reading"]["notes"]`;
- `rich.pptx`, `two-tables.pptx` and `wide-table.pptx` — the same, and each slide's tables printed as
  a table block whose rows and cells a caller addresses, where the product reader flattens a table's
  cells into the slide's body lines. Each names `["reading"]["text"]` alone, and `wide-table.pptx`
  also names `["reading"]["notes"]`, where the reading says how many columns the table states past
  the reader's bound;
- `formulas.xlsx`, `formulas-dates.xlsx`, `formulas-macro.xlsx`, `formulas-external.xlsx`,
  `formulas-hidden.xlsx`, `formulas-tables.xlsx`, `formulas-derived.xlsx`,
  `formulas-families.xlsx`, `formulas-arrays.xlsx`, `formulas-witnesses.xlsx` and
  `formulas-bounds.xlsx` — workbooks whose
  formula cells the product reader quotes rather than evaluates, where the engine computes each
  value, prints a shared follower's translated expression, marks a value the file does not state as
  computed, names a value the file states differently, names an uncomputed formula's reason, prints
  each cell the file states as the array computes it — a legacy array's rectangle with `#N/A` in a
  surplus, a dynamic array's anchor naming the range it spills — names the range an array filled and
  the rectangle the file declares when the two differ, and names a data table. Each names `["reading"]["text"]` alone, and
  `formulas-tables.xlsx` also names `["reading"]["notes"]`, where the reading says a random function
  derived its seed from the workbook;
- `cut-slide.pptx` and `cut-sheet.xlsx` — a deck's slide and a workbook's sheet, each cut before its
  own end. The product reader declines a part it cannot read to the end and names the slide or the
  sheet as one that could not be read; the engine delivers the text the part states and names the cut
  with the part. Each names `["reading"]["text"]` and `["reading"]["notes"]`;
- `cut-workbook.xlsx` — a workbook whose own part stops before its end. The product reader names it
  as "the workbook part" without saying which part stopped; the engine names the part it stopped in,
  as it names every part a cut leaves short. It names `["reading"]["notes"]`;
- `cut-relationships.xlsx`, `cut-relationships.pptx` and `broken-parts.xlsx` — packages whose own
  relationship list stops inside a tag. The product reader throws such a list away, so every part it
  names is read by its conventional name and one named only there is lost; the engine delivers the
  entries the list states before the cut and names the cut with the part, so `cut-relationships.xlsx`'s
  sheet — named at a part no conventional name reaches — is read and drawn where the product reader
  reads nothing, the deck's master and the layout it lists are read where the product reader lists no
  layout, and `broken-parts.xlsx`'s note states the part and the cut where the product reader's says
  the list could not be read at all. The first names `["reading"]["text"]`, `["reading"]["notes"]` and
  `["reading"]["page_text"]`, the deck the first two, the second `["reading"]["notes"]` alone;
- `escapes.xlsx` — a workbook whose values, sheet names, defined names and table names spell the
  format's own `_xHHHH_` escape: the engine reads each as the characters it names, where the product
  reader never undoes the escape and prints its spelling. It names `["reading"]["text"]` alone;
- `rich.xlsx` — a workbook that differs for two causes at once: its two formula cells are evaluated
  by the engine and only quoted by the product reader, and its date cell is shown in the built-in
  number format it states where the product reader prints the serial. It names `["reading"]["text"]`
  alone;
- `math-fraction.docx`, `math-long.docx`, `math-story.docx` and `math.pptx` — documents whose equations
  the product reader treats as text, gluing a numerator to its denominator (`a+b2`) and never saying an
  equation is there, where the engine prints the equation's own linear form in a mark — its fractions,
  scripts, radicals, limits, matrices and delimiters as the markup states them — and cuts one past the
  reader's character bound. One states its equations in a header and in a footnote, and one in a table
  cell. Each names `["reading"]["text"]` alone.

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
  Where no document the corpus can hold expresses the difference, the statement says so instead, and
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
so `Comparison::truncated` says the differences beyond it were never looked for. A reading a
declaration could forgive is compared in full (`compare_all`) instead, so a declaration never covers
a difference the walk did not reach.

The model's own tests are in `dev/tests/ooxml_model.rs` and `dev/tests/pdf_canonical.rs`: unchanged
documents compare equal, every field a table names is shown sensitive or shown ignored, and a
single meaningful change compares unequal at a named path. Each table row constructs the one change
it names, and the OOXML model's self-tests iterate the tables that state its normalisations, so a
rule added to a table without a test fails the table.

`dev/tests/pdf_create_shapes.rs` holds what the PDF model cannot see about a created document: the
description entries the model drops — the producer, the creator, both dates, an unknown key, an
unvalidated date and a cleared entry — pinned as frozen values. The mark-by-mark drawing comparison
retired with the kit, and the recorded `pdf/create` cases hold the shapes' text and vector content;
the graphics state a painted path is drawn under, which the vector digest ignores, is frozen by the
crate's own `tests/pdf_text_drawing.rs`. Both are permanent and outside the baseline.

The damaged-shape comparison retired with the kit. It drove each damaged shape through both writers
and compared what each side wrote, which the recorded model cannot see; with the kit gone there is no
second writer to compare against, so that out-of-model witness is gone rather than moved into the
baseline.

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
part, and the workbook's defined names in order; a formula cell is never mistaken for an empty one,
so `CellAbsent` cannot pass over a formula a call failed to remove. The Word effects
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
by the reason, with volatile parts normalised; the sentence the product prints around it is not the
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
A crate run also states the product-reader replay's counts on a line of its own (§"Declared reading
divergences"). The replay is a second comparison of the same record rather than a second set of
cases, so its readings are counted apart from the crate reader's and its agreeing readings are not
printed; a failure or a stale declaration anywhere fails the run with exit `1`.

`dev/baseline/baseline.json` is recorded from the engine's own writer and reader and kept with
their identity: one build digest over every Rust source in `document-engine/src`, its
`vocabulary.json`, its font, the parts a created deck is captured from (`assets/pptx-create/`), the
parts and fragments a created Word document is built from (`assets/docx-create/`), the layout data it
is measured with (`assets/docx-layout/`), the faces the page view draws with (`assets/fonts/`) and the
line-break prohibitions the breaker reads (`assets/linebreak/`), each recorded as its own component
under `pptx-create:`, `docx-create:`, `docx-layout:`, `fonts:` and `linebreak:` respectively, so the
two are one crate and one digest and a replaced part moves both. A licence notice, the layout's
`README.md`, its records and its probes are documentation rather than bytes the writer produces or the
layout reads, so they are left out of the identity. Every engine identity also records a `codecs`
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
The gate always prints both identities and states whether they match; a difference is a printed
`note`, never a verdict failure, and passing means every case verdict and every reading matches the
baseline and the product-reader replay has no undeclared difference and no stale declaration. The
product
reader is still compiled from `dev/reference_sources/` and its own identity is still built from those
copies, but the baseline records the engine, so a run asks whether the engine still behaves as it did
last time rather than whether it is another implementation.

The product reader keeps the product's own pin of the PDF structure reader while the crate takes
the latest release, so two versions of it live side by side in one lockfile — the `hayro 0.7.1` the
product reader and the canonical PDF model parse with, and the crate's `hayro 0.9.0`, the latest the
registry index lists — and the `codecs` digest names both copies. That is deliberate: the product
reader is the product's behaviour and the model's answers are what the baseline records, and
refreshing either along with the crate would re-record the baseline from the new library and destroy
what the comparison means. Two consequences follow. The codec list records **every resolved copy**,
so the engine's identity moves when either pin does — including the product reader's, which nothing
in the library links. That is provenance, not a statement about the engine's own bytes: it says which build
recorded the file. A bump of an engine dependency moves the recorded codec identity too, so a run
reports a differing identity as a note until the baseline is recorded again deliberately. And `document-engine/Cargo.toml` pins the product reader's version exactly: a lock refresh that
unified the two copies would be a visible manifest edit, not an accident of resolution.

Recording is a deliberate act on the recording machine: only the `record_baseline` mode, and only
with `DOCUMENT_ENGINE_RECORD=1` set
(`DOCUMENT_ENGINE_RECORD=1 cargo test -p document-engine --test gate -- --ignored --exact record_baseline`),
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
in the workspace checks another architecture — this is the boundary of what the recorded bytes mean,
not a test.

## Supervision and the bounds

The gate runs one child process per case — the same test binary in a hidden `child` mode, selected
with `--ignored --exact child --` — and the harness's own per-case body inside it: the inputs are built, the engine runs and the output is
canonicalised in the child. Only the comparison with the recorded baseline and the printing of the
verdict are the parent's. Several cases are in flight at once (the table's own number), and the
isolation is per case: a case that writes without limit or hangs costs that case, and so does one
that exhausts memory on a platform that reports physical footprint: its verdict names the bound, and
every verdict already decided was written and flushed, so a run killed mid-way leaves everything
judged up to that point — verdicts are printed in the order they finish, not corpus order. The child
is a fresh program image of the same binary, so its footprint is its own and not the parent's. The
child writes its raw transcript to a directory outside every root a sweep considers — it is not
named like one, so reclamation cannot take it before the parent reads it, and the directory and
entry bounds do not count it — and the parent reads it back under a cap.

The supervisor's bounds are configuration with the defaults stated here, because a bound that cannot
be set small cannot be tested. A test lowers one bound for one named case through
`Supervision::override_for` and walks that case beside a legitimate neighbour, so the lowered limit
must fail the target and leave the neighbour alone; the rest of the corpus is not replayed, because
it says nothing about the bound being observed.

| Bound | Default | Enforced by |
|---|---|---|
| physical footprint of the case's process tree | 2048 MiB | the parent's poller, by killing the tree — **macOS only**: the metric is that platform's, and elsewhere the gate runs supervised without this bound |
| one file's apparent size | 256 MiB | `RLIMIT_FSIZE`, soft and hard equal, installed before the child execs |
| a case's directory, allocated bytes | 1 GiB | the parent's poller, by killing the tree |
| a case's directory, entries counted recursively | 256 entries | the parent's poller, by killing the tree |
| the parent's read of one transcript | 4 MiB | a failed verdict naming the cap |
| cases in flight | 6 (or the machine's core count, whichever is lower) | the walk's worker count: one worker per case, one child per worker |
| the poller's interval | 100 ms | — |
| the grace before a dead owner's root is reclaimed | 60 s | the sweep |
| one writer case's supervisor budget | 240 s | the supervisor |
| one reading's supervisor budget | 330 s | the supervisor |
| the whole run's budget | 3600 s | the gate and the recorder |

`RLIMIT_FSIZE` is a property of the child process, not of a file: it bounds **every** file the child
writes, including the case's own fixture and its transcript. The cap sits above any fixture the
corpus holds today (the bound tests pick cases whose fixtures are under 256 KiB) and above the
transcript cap, so it is never what decides a legitimate case; a future case whose fixture exceeded
it would be killed before the engine ran, and its verdict would name the per-file bound for a file
the case did not choose to write.

The memory ceiling is derived from legitimate cases. Measured today, the largest is
`pdf/create@large_picture` under the retired kit's writer at about 787 MiB — the child's exact peak
plus the runtime's sampled peak, a sum that overstates the simultaneous footprint — while the
engine's largest is about 495 MiB and the largest reading about 265 MiB. The ceiling is 2048 MiB,
about 2.6 times the largest: the kit case's peak was a JavaScript heap whose collection timing moved
it by more than a tight margin would allow, and the ceiling is left where that measurement put it
rather than tightened to the engine's own reach, so the widest legitimate case still fits. The child's own peak is exact: the platform reports a lifetime maximum, read before
the child is reaped, since the ordinary wait path would leave the verdict resting on the last
sample. The grandchildren's half is the largest, over the poller's samples, of the sum of the
descendants' lifetime maxima in that sample; it is a lower bound because a descendant may exit and
be reaped between samples and the supervisor does not own its exit status to read a lifetime
maximum, while the sum can overstate the tree's simultaneous footprint because two lifetime maxima
need not coincide. A legitimate case just under the ceiling can therefore be killed by the sum. The
ceiling is not a product bound: if that happens, the number is re-derived from the case and raised
in a deliberate change. A merge at the engine's declared 200 MiB input bound was measured once at
about 903 MiB of physical footprint — under the 2048 MiB ceiling — with an output of about 200 MiB.
It cannot be a judged case, because its output exceeds the harness's 64 MiB read bound; the
measurement records engine reach the ceiling covers but the harness cannot judge.

The disk bounds have no run-level cap, and the reasons differ by kind. A cumulative run measure
would have to absorb the whole corpus's rewrites, and no number derived from one run's total means
anything for the next; a cap on live bytes is reachable but redundant, because per-case reclamation
bounds live bytes to one case. The worst a runaway run
can write is the corpus's case count times the per-case cap, which is finite because the corpus is
finite, and each case's directory is reclaimed as that case finishes. A reclamation that fails is
reported on standard error rather than swallowed, by the per-case reclaim and by the sweep alike; the
live bytes a failed reclamation leaves behind are the one way this bound stops holding. The directory
bound has two bases: it is about eight times the largest legitimate case directory measured today,
and about two and a half times a merge at the declared input bound once its output and the transcript
are counted.

The poller's overshoot is a rate assumption, not a bound: every sampled bound is observed one poll
interval late, so a runaway growing at a gigabyte per second reaches 2048 MiB in about two seconds
and is killed some hundred mebibytes later, and a faster one overshoots more. The same assumption
covers the directory-size and entry-count bounds: they are sampled one interval late too, so a case
that writes faster overshoots further. A symlink inside a case's directory is neither followed nor
charged, so a link to a tree outside the root cannot trip a bound the case never reached.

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
bounded: the walk stops at sixteen times the entry bound plus a margin, so a case with more entries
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
| `GATE_HELPER_NOT_CARRIED_OUT` | the helper's reader is the real product one, for the gate test that judges nothing; the writer is the ordinary helper's, because the parent classifies every writer case as unjudged before a child starts |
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
file is; and the recording mode, the parent's own corpus enumeration and the product-reader replay
stay in process, unbounded in memory and on disk — the recorder is run deliberately and rarely, and
the replay's inputs are the corpus's own generated documents; all three are named here rather than
implied to be covered.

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
the parent creates before the child starts and reclaims when the case finishes — never the product's
storage root: a root must be named `document-gate-…` and lie under the OS temporary directory, or
the harness refuses it. A root the harness did not create carries no marker, and so the sweep never
removes it. The transcript directory is not a root: it is a sibling of the run's root, named from it,
and carries no root prefix, so no sweep may take it, and the run removes it itself however it ends.
Being a sibling, it cannot collide with a root that happens to share its file name in another
directory. A child's failure prose is normalised against that directory and against the case's own
root, both paths before the nonces they carry, so a path either of them names cannot reach a verdict;
a transcript that parses is normalised against the case's root alone.

The whole run is bounded by a budget of 3600 s, a backstop rather than a target: a pass measures a
fraction of it, so reaching the budget means something is wrong — a case spending its full per-case
bound over and over — not that the machine was busy. A crate run makes two passes, the engine's own
and the product-reader replay's, and each is bounded by its own budget. A spent budget cuts the run
short: it prints no aggregate summary, reports the entries it did not reach as absent rather than
failed, and exits 3, the same cut-short exit a signal produces. A case nobody ran is not a case that
failed, and a case that is genuinely wrong or over its own bound still fails on its own verdict. The
budget is checked before a case is started, so a run that reaches it overshoots by at most the cases
in flight (the table's number), each of which stops at its own bound: it is a backstop on the run,
not a hard ceiling on the case in flight, which its own bound decides. The recorder refuses a
cut-short run, so a baseline can never be missing an entry nobody judged. Inside the budget each case
has its own bound: the in-process path runs a writer under a 120 s timeout and a reading under one
too, and the supervised path gives a writer case 240 s (the engine's 120 s, fixture construction and
canonicalisation) and a reading 330 s (the two bounded engine calls and the fixture and
canonicalisation). An engine that hangs on every case or every
document is cut short in bounded time rather than once per call. A case or reading that does not
finish within its bound is that entry's own problem — a timeout recorded as its outcome — and the
rest of the corpus still runs; the recorder refuses to bake such a run into the baseline, because a
timeout measures the machine rather than the bytes. The in-process path — the recorder, the
fake-engine tests and the product-reader replay — still abandons a timed-out writer thread, which may
keep writing into that case's directory after the verdict is decided, and an abandoned reading thread
still holds one of the product's two conversion permits, so two hung readings there make every later
reading time out (each still with its own verdict). The replay reads and never writes, so only the
second hazard is its own. The gate's supervised path has neither limit: each case is a process, and
per-case reclamation bounds what is live. The recorder and the product-reader replay are the two
phases the supervisor does not bound, in memory and on disk.

The writer engine runs with its case's own directory under its case root as its working directory —
never a workspace. On Unix it leads a process group of its own, so anything it starts is killed with
it; the supervisor walks the child's descendants before killing it, so an interactive Ctrl-C reaches
a running child through the ordinary teardown rather than leaving it behind.

A panicking engine — or a panicking corpus builder — is one failed verdict, not a dead run, and the
document-shaped bounds are verdicts too: a produced file over 64 MiB, each pipe's output beyond its
last 64 KiB, a result file over 8 MiB, an OOXML part over 64 MiB, a package of more than 4096 parts
or 256 MiB of parts, an archive whose stated entry count exceeds what it yields, an XML part nesting
deeper than 256 elements, a PDF of more than 10,000 pages, a content stream running more than
100,000 operators or an image claiming more than 64 MiB to decode fails the case with a message
rather than exhausting the harness, and so does a document whose decoded streams — page content,
form XObjects, `/ToUnicode` maps, images — pass 256 MiB in total. An image is charged its declared
area before it is decoded; any other stream is decoded first and then charged, so one stream's own
expansion is the decoder's, and the bound refuses the document rather than letting a document of
many of them exhaust the run. The comparison's own recursion is bounded above the model's deepest
tree, so a document the model can hold is never declared undecidable. None of these bounds covers an
engine that allocates without limit; the supervisor's footprint bound is what does, and an
in-process memory ceiling cannot produce a per-case verdict on this toolchain: an allocation failure
aborts the process and cannot be caught, and a global allocator may not unwind. Address-space and
data-segment limits cannot be set to a useful value here — the process's virtual size at start is
hundreds of gigabytes of shared cache and reservations — and the resident-set limit is an advisory
hint, not a boundary.

The harness's own tests hold **one** heavy run in flight at a time per test binary: each test that
spawns the gate — and the replay test, which does not — takes the permit from
`dev/tests/common/mod.rs`, so the cap holds under any `cargo test` invocation — from
`document-engine/` or from the workspace root — and an operator's `RUST_TEST_THREADS` is left alone.
`cargo test` runs the test binaries one after another, so a suite run carries one heavy run at a
time. The cap is in the tests because supervision multiplies process spawning and several tests
spawn the whole gate, while the crate's own suite is not throttled.

Cases in flight are the walk's own: one worker per case in flight (the table's number), each running
one child at a time, and the tests' one-run permit means a spawned gate never overlaps another
supervised run in the same suite. So a suite run carries one run's number of case children, not a
run's workers multiplied by the number of runs; two concurrent `cargo test` invocations are two
operators' runs, each carrying its own. A case is decided only by its own child's answer: a child
that cannot start or is killed by a bound is that case's verdict, and a case the run never started
produces no verdict — under memory pressure a legitimate case may fail or the run may take longer,
but no case is ever counted as passed without having been checked. The permit bounds the whole run
rather than its children, because a run also builds its fixtures and keeps its report; the walk's
worker count is what bounds the children.
