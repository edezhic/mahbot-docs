// The mathematical characters a created document can place, and the face each is measured in.
// The disposition table's row for `cambria-math.ts` rests on this.
import { docx, documentOf, paragraph, readParts, report } from "./lib.mjs";

const counted = (content) =>
  documentOf(content, {
    footers: { default: new docx.Footer({ children: [new docx.Paragraph({ children: [new docx.TextRun({ children: [docx.PageNumber.TOTAL_PAGES] })] })] }) },
  });
const nabla = await readParts(counted([paragraph("\u2207")]));
const settles = await readParts(counted([paragraph("\u2211"), paragraph("\u222b")]));
const pageCountOf = (parts) => {
  const footer = Buffer.from(parts["word/footer1.xml"] ?? "").toString("utf8");
  return /<w:t[^>]*>(\d+)<\/w:t>/.exec(footer)?.[1] ?? null;
};
report("nabla", {
  // The summation and the integral settle: the table states a width for each. The nabla stops: the
  // table states none for it.
  nablaSettles: pageCountOf(nabla) !== null,
  nablaPageCount: pageCountOf(nabla),
  summationAndIntegralSettle: pageCountOf(settles) !== null,
  summationPageCount: pageCountOf(settles),
});
