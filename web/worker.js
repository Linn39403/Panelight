import init, { Comic, panels, rtlPanels } from "./lite.js?v=8";

const MAX_PANEL_CACHE = 512;
let file, files, book, pdf, total, current, ahead, panelCache = new Map();
const reader = new FileReaderSync();

async function isJpeg(blob) {
  if (blob.type === "image/jpeg") return true;
  const head = new Uint8Array(await blob.slice(0, 2).arrayBuffer());
  return head.length === 2 && head[0] === 0xff && head[1] === 0xd8;
}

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

async function readPage(blob, thumbnail = false, pageNum = 0) {
  const cached = !thumbnail && pageNum ? panelCache.get(pageNum) : null;
  if (cached && !cached.needsReencode) return {blob, ...cached.layout};
  if (!blob.size || blob.size > 64 * 1024 * 1024) throw Error("Choose an image up to 64 MiB.");
  const bitmap = await createImageBitmap(blob);
  try {
    const { width, height } = bitmap;
    const longest = Math.max(width, height);
    if (longest > 16384 || width * height > 48000000) throw Error("This image exceeds the 48 MP or 16,384 pixel limit.");
    if (cached) {
      const outScale = Math.min(1, 2048 / longest);
      const cw = Math.max(1, Math.round(width * outScale)), ch = Math.max(1, Math.round(height * outScale));
      const canvas = new OffscreenCanvas(cw, ch);
      const ctx = canvas.getContext("2d", {alpha:false});
      ctx.fillStyle = "white";
      ctx.fillRect(0,0,cw,ch);
      ctx.drawImage(bitmap,0,0,cw,ch);
      blob = await canvas.convertToBlob({type:"image/jpeg",quality:0.94});
      return {blob, ...cached.layout};
    }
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
    const jpeg = await isJpeg(blob);
    const ctx = canvas.getContext("2d", {alpha:!jpeg});
    ctx.drawImage(bitmap,0,0,w,h);
    const data = ctx.getImageData(0,0,w,h).data;
    let hasAlpha = false;
    if (!jpeg) {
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
    }
    const bounds = panels(w, h, data);
    const reversed = boxes(rtlPanels(bounds));
    const layout = {page:[0,0,w,h], panels:boxes(bounds), reversed};
    const needsReencode = longest > 2048 || hasAlpha;
    if (pageNum) {
      if (panelCache.size >= MAX_PANEL_CACHE) panelCache.delete(panelCache.keys().next().value);
      panelCache.set(pageNum, {layout, needsReencode});
    }
    if (needsReencode) {
      const outScale = Math.min(1, 2048 / longest);
      canvas.width = Math.max(1, Math.round(width * outScale));
      canvas.height = Math.max(1, Math.round(height * outScale));
      ctx.fillStyle = "white";
      ctx.fillRect(0,0,canvas.width,canvas.height);
      ctx.drawImage(bitmap,0,0,canvas.width,canvas.height);
      blob = await canvas.convertToBlob({type:"image/jpeg",quality:0.94});
    }
    return {blob, ...layout};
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
  return {...await readPage(await image(number), false, number), number, total};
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
      panelCache.clear();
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
