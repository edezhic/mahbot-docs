// What a created document's runs state, and the face its East Asian characters measure in.
// The disposition table's rows for `arabic-widths.ts`, `font-widths.ts`, `more-widths.ts` and
// `text-width.ts` rest on this: those modules' rules are ported while their numbers are this
// project's own measurement of one Latin face, so what matters is which of its numbers a created
// document can reach — no run names a face, none names an italic one, the only bold run is a table's
// header row, and its East Asian characters measure in the fallback face.
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { docx, documentOf, packageDir, paragraph, readParts, report } from "./lib.mjs";

const table = (rows) =>
  new docx.Table({
    width: { size: 100, type: docx.WidthType.PERCENTAGE },
    rows: rows.map(
      (cells) =>
        new docx.TableRow({
          children: cells.map(
            (text) =>
              new docx.TableCell({
                children: [new docx.Paragraph({ children: [new docx.TextRun({ text })] })],
              }),
          ),
        }),
    ),
  });

const document = documentOf([
  paragraph("Hello world"),
  // The characters a created document's Latin face cannot draw: Word lays them out in the fallback
  // East Asian face, whose characters are an em wide.
  paragraph("日本語"),
  table([["Region", "Notes"], ["East", "plain"]]),
]);
const parts = await readParts(document);
const body = Buffer.from(parts["word/document.xml"]).toString("utf8");

// The pinned Word library's measurer, which the bundle does not export: a temporary copy carries it
// out, as the kerning probe does.
const scratch = mkdtempSync(join(tmpdir(), "docx-widths-probe-"));
let measured;
try {
  const copy = join(scratch, "layout.mjs");
  writeFileSync(
    copy,
    `${readFileSync(join(packageDir, "dist/layout.mjs"), "utf8")}\nexport { measureTextWidth };\n`,
  );
  measured = await import(pathToFileURL(copy).href);
} finally {
  rmSync(scratch, { recursive: true, force: true });
}

// A created table's header row is its first, and its body cells state `w:b w:val="false"` for
// themselves: the header row's runs are the only bold ones the body holds.
const rows = [...body.matchAll(/<w:tr\b[\s\S]*?<\/w:tr>/g)].map(([row]) => row);
const boldRuns = (xml) => (xml.match(/<w:b\/>/g) ?? []).length;
report("widths", {
  // No run names a face and none names an italic one, so every run of a created document is measured
  // in the one face the width tables state, in its regular or its bold string.
  runsNamingAFace: (body.match(/<w:rFonts\b/g) ?? []).length,
  runsNamingAnItalicFace: (body.match(/<w:i\/>/g) ?? []).length,
  boldRuns: boldRuns(body),
  boldRunsOutsideTheHeaderRow: rows.slice(1).reduce((count, row) => count + boldRuns(row), 0),
  // No run names an East Asian face either, so the East Asian characters are measured in the fallback
  // face: an em each, which is that face's own rule rather than a width the Latin table states.
  runsNamingAnEastAsianFace: (body.match(/<w:rFonts\b[^>]*w:eastAsia=/g) ?? []).length,
  eastAsianWidthPerCharacter: measured.measureTextWidth("日"),
  latinWidthPerCharacter: measured.measureTextWidth("a"),
});
