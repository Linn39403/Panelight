import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import init, { Comic, panels } from "../dist/web/lite.js";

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
