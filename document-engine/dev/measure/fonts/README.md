# The measuring programs of the Word layout data

`LiberationSerif-Regular.ttf` and `LiberationSerif-Bold.ttf` are the two programs the core width
table and the line metrics are measured from. They are liberation-fonts **2.1.5**, the release
the LibreOffice bundle ships byte for byte, under the SIL Open Font License 1.1 (`LICENSE` beside
them). They are metric-compatible with Times New Roman, the face a created document is measured in.

They are measuring programs, not drawing faces: the engine never draws with them, and they never
ship in the crate — `document-engine/Cargo.toml`'s `include` list carries `src`, `tests`, `assets`,
`vocabulary.json`, `*.md` and `LICENSE-*`, so `dev/` never ships. The instrument that measures them
is `dev/measure`, and `assets/docx-layout/sources.json` records each program's version, digest and
licence — the one home of those, which the instrument refuses a program that does not match.
