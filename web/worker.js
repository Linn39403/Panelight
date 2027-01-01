import init, { Comic, panels, rtlPanels } from "./lite.js?v=8";

let file, files, book, pdf, total, current, ahead;
const reader = new FileReaderSync();

// Rust seeks through the local File without copying the whole comic into Wasm.
self.readLocal = (offset, bytes) => {
  const chunk = reader.readAsArrayBuffer(file.slice(offset, offset + bytes.length));
  bytes.set(new Uint8Array(chunk));
  return chunk.byteLength;
};

function boxes(bounds) {
  const result = [];
  for (let i = 0; i < bounds.length; i += 4) result.push(Array.from(bounds.subarray(i,i+4)));
  return result;
}

async function readPage(blob, thumbnail = false) {
  if (!blob.size || blob.size > 64 * 1024 * 1024) throw Error("Choose an image up to 64 MiB.");
  const bitmap = await createImageBitmap(blob);
  try {
    const { width, height } = bitmap;
    const longest = Math.max(width, height);
    if (longest > 16384 || width * height > 48000000) throw Error("This image exceeds the 48 MP or 16,384 pixel limit.");
    const scale = Math.min(1, (thumbnail ? 192 : 1024) / longest);
    const w = Math.max(1, Math.round(width * scale)), h = Math.max(1, Math.round(height * scale));
    const canvas = new OffscreenCanvas(w, h);
    if (thumbnail) {
      const ctx = canvas.getContext("2d", {alpha:false});
      ctx.fillStyle = "white";
      ctx.fillRect(0,0,w,h);
      ctx.drawImage(bitmap,0,0,w,h);
      return canvas.convertToBlob({type:"image/jpeg", quality:0.78});
    }
    const ctx = canvas.getContext("2d");
    ctx.drawImage(bitmap,0,0,w,h);
    const data = ctx.getImageData(0,0,w,h).data;
    let hasAlpha = false;
    for (let i = 0; i < data.length; i += 4) {
      const a = data[i+3];
      if (a < 255) {
        hasAlpha = true;
        const inv = 255 - a;
        data[i] = (data[i] * a + 255 * inv + 127) / 255 | 0;
        data[i+1] = (data[i+1] * a + 255 * inv + 127) / 255 | 0;
        data[i+2] = (data[i+2] * a + 255 * inv + 127) / 255 | 0;
        data[i+3] = 255;
      }
    }
    const bounds = panels(w, h, data);
    const reversed = boxes(rtlPanels(bounds));
    if (longest > 2048 || hasAlpha) {
      const outScale = Math.min(1, 2048 / longest);
      canvas.width = Math.max(1, Math.round(width * outScale));
      canvas.height = Math.max(1, Math.round(height * outScale));
      ctx.fillStyle = "white";
      ctx.fillRect(0,0,canvas.width,canvas.height);
      ctx.drawImage(bitmap,0,0,canvas.width,canvas.height);
      blob = await canvas.convertToBlob({type:"image/jpeg",quality:0.94});
    }
    return {blob, page:[0,0,w,h], panels:boxes(bounds), reversed};
  } finally {
    bitmap.close();
  }
}

async function image(number, thumbnail = false) {
  if (pdf) {
    const pixels = pdf.page(number - 1, thumbnail ? 192 : 2048);
    const [w,h] = new Uint16Array(pixels.buffer, pixels.byteOffset, 2);
    const canvas = new OffscreenCanvas(w,h);
    const rgba = new Uint8ClampedArray(pixels.buffer, pixels.byteOffset + 4, w*h*4);
    canvas.getContext("2d").putImageData(new ImageData(rgba,w,h),0,0);
    return canvas.convertToBlob({type:"image/jpeg",quality:thumbnail ? 0.78 : 0.94});
  }
  return files ? files[number-1] : book ? new Blob([book.page(number-1)]) : file;
}

async function load(number) {
  return {...await readPage(await image(number)), number, total};
}

async function handle(data) {
  const {thumbnail} = data;
  if (thumbnail) {
    let blob = null;
    try {
      const cached = [current, ahead].find(page => page?.number === thumbnail);
      if (pdf && !cached) blob = await image(thumbnail, true);
      else blob = await readPage(cached?.blob ?? await image(thumbnail), true);
    } catch { /* A broken thumbnail must not interrupt reading. */ }
    self.postMessage({thumbnail, blob});
    return;
  }

  let number = data.number ?? 1;
  try {
    if (data.file || data.files) {
      await init({module_or_path:new URL("./lite_bg.wasm?v=8", import.meta.url)});
      file = data.file;
      files = data.files;
      if (file) {
        const ext = file.name.split(".").pop().toLowerCase();
        if (ext === "pdf") {
          if (file.size > 256 * 1024 * 1024) throw Error("PDF exceeds the 256 MiB limit.");
          const module = await import("./pdf.js?v=8");
          await module.default({module_or_path:new URL("./pdf_bg.wasm?v=8", import.meta.url)});
          pdf = new module.Document(new Uint8Array(await file.arrayBuffer()));
        } else if (!/^(png|jpg|jpeg|jfif|webp|gif|bmp|apng)$/.test(ext)) {
          book = new Comic(file.size, ext);
        }
      }
      total = files?.length ?? book?.pages() ?? pdf?.pages() ?? 1;
      if (!total) throw Error("No readable pages found.");
      number = Math.min(total, Math.max(1, number));
    }
    if (ahead?.number !== number) ahead = null;
    current = ahead ?? await load(number);
    ahead = null;
    self.postMessage(current);
  } catch (e) {
    const error = typeof e === "string" ? e : e.name === "Error" ? e.message : "Could not read this page. Try another comic or image.";
    self.postMessage({error, number});
    return;
  }
  // Only keep the next prepared page. Report failures only if the reader turns to it.
  if (number < total) {
    try {
      ahead = await load(number+1);
      self.postMessage({ahead: {blob: ahead.blob, page: ahead.page, number: ahead.number}});
    } catch { /* Retry on demand. */ }
  }
}

// Serialize image decodes so a large scan, a thumbnail and lookahead never pile up.
let queue = Promise.resolve();
self.onmessage = ({data}) => { queue = queue.then(() => handle(data)); };
