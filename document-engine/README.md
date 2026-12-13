# document-engine

The MahBot document engine: read documents, produce and edit them, and the vocabulary both halves
share.

The crate is the whole of the product's document work. It reads PDF, Word, Excel and PowerPoint
documents (the current OOXML packages and the legacy binary formats), renders pages and produces or
edits documents in each family. It carries its own font layer, so a page is drawn from the font
programs the document, the machine and the crate provide, and never from a platform text stack.

It carries the document engine only. The product's model-facing tool interface — the tool
description, the argument schema, the refusal wording and the answer rendering the model sees — is
deliberately absent; the crate answers a caller's request with its own request-and-result contract.

The crate is self-contained. Its vocabulary, its fonts and the parts its writer produces are
embedded at build time; nothing is fetched at build or run time.

## Tests

`cargo test --features test-support` runs the crate's own suite. The feature turns on the generated
corpus the tests read; a published package has no self dev-dependency to enable it, so it is named
on the command.

The manifest also declares the development harness's dependencies. Its gate and oracle targets are
not part of the published package, but Cargo keeps dev-dependencies in the manifest, so a test run
builds them for nothing. They do not affect the library.

## Licence

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in
this crate by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without
any additional terms or conditions.

The crate ships third-party data and fonts under their own licences; each carries its notice beside
it, and the layout's width data states the programs it is measured from, with their licences, in
`assets/docx-layout/sources.json`.
