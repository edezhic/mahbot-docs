# The preset shape definitions

`presetShapeDefinitions.xml` is the standard's own published definition of every DrawingML preset
shape: each shape's default adjustment values, its guide formulas, its path list and the rectangle
its text stands in. The renderer evaluates those formulas against a shape's frame; the XML is the
source of truth, carried unchanged with the notice, the licence and the digest that state where it
came from (`NOTICE`, `ECMA-text-copyright-notice.txt`, `sources.json`).

Where PowerPoint or LibreOffice draws a preset differently from these definitions, the difference
is a recorded divergence and the definitions do not change.
