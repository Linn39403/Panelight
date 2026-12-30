import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import init, { Comic, panels, rtlPanels } from "../dist/web/lite.js";
import initPdf, { Document } from "../dist/web/pdf.js";

await init({module_or_path: readFileSync("dist/web/lite_bg.wasm")});
for (const ext of ["cbr", "cb7", "cbt"]) {
  const file = readFileSync("tests/fixtures/pages." + ext);
  let reads = 0;
  globalThis.readLocal = (offset, bytes) => {
    reads++;
    const part = file.subarray(offset, offset + bytes.length);
    bytes.set(part);
    return part.length;
  };
  const comic = new Comic(file.length, ext);
  assert.equal(comic.pages(), 2);
  assert.notDeepEqual(comic.page(1), comic.page(0));
  assert.equal(reads, 1, "seeks within a small archive should reuse the same buffer");
  comic.free();
}

// Two gray panels with a white gutter.
const rgba = new Uint8Array(200 * 300 * 4).fill(100);
rgba.fill(255, 200 * 140 * 4, 200 * 160 * 4);
assert.equal(panels(200, 300, rgba).length, 2 * 4);
assert.deepEqual([...rtlPanels(new Uint32Array([0,0,40,60,50,0,90,60]))], [50,0,90,60,0,0,40,60]);

// The PDF worker reads a pair of little-endian u16 dimensions followed by RGBA.
await initPdf({module_or_path: readFileSync("dist/web/pdf_bg.wasm")});
const pdf = new Document(new TextEncoder().encode(`%PDF-1.4
1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj
2 0 obj << /Type /Pages /Count 2 /Kids [3 0 R 4 0 R] >> endobj
3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 400 200] >> endobj
4 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 200 400] /Contents 5 0 R >> endobj
5 0 obj << /Length 25 >> stream
1 0 0 rg 0 0 200 400 re f
endstream
endobj
trailer << /Root 1 0 R /Size 6 >>
%%EOF`));
assert.equal(pdf.pages(), 2);
assert.deepEqual([...pdf.page(0, 200).slice(0, 8)], [200,0,100,0,255,255,255,255]);
const second = pdf.page(1, 200);
assert.equal(second.length, 4 + 100 * 200 * 4);
assert.deepEqual([...second.slice(0, 8)], [100,0,200,0,255,0,0,255]);
pdf.free();
