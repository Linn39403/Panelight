import init, { Comic, panels } from "./lite.js";

let file, book;
const reader = new FileReaderSync();

// Rust seeks through the local File without copying the whole comic into Wasm.
self.readLocal = (offset, bytes) => {
  const chunk = reader.readAsArrayBuffer(file.slice(offset, offset + bytes.length));
  bytes.set(new Uint8Array(chunk));
  return chunk.byteLength;
};

async function readPage(blob) {
  if (!blob.size || blob.size > 64 * 1024 * 1024) throw Error("Choose an image up to 64 MiB.");
  const bitmap = await createImageBitmap(blob);
  try {
    const { width, height } = bitmap;
    const longest = Math.max(width, height);
    if (longest > 16384 || width * height > 48000000) throw Error("This image exceeds the 48 MP or 16,384 pixel limit.");
    const scale = Math.min(1, 1024 / longest);
    const w = Math.max(1, Math.round(width * scale)), h = Math.max(1, Math.round(height * scale));
    const canvas = new OffscreenCanvas(w, h);
    const ctx = canvas.getContext("2d", {alpha:false});
    ctx.fillStyle = "white";
    ctx.fillRect(0,0,w,h);
    ctx.drawImage(bitmap,0,0,w,h);
    const bounds = panels(w, h, ctx.getImageData(0,0,w,h).data);
    const boxes = [];
    for (let i = 0; i < bounds.length; i += 4) boxes.push(Array.from(bounds.subarray(i,i+4)));
    if (longest > 2048) {
      canvas.width = Math.max(1, Math.round(width * 2048 / longest));
      canvas.height = Math.max(1, Math.round(height * 2048 / longest));
      ctx.fillStyle = "white";
      ctx.fillRect(0,0,canvas.width,canvas.height);
      ctx.drawImage(bitmap,0,0,canvas.width,canvas.height);
      blob = await canvas.convertToBlob({type:"image/jpeg",quality:0.94});
    }
    return {blob, page:[0,0,w,h], panels:boxes};
  } finally {
    bitmap.close();
  }
}

self.onmessage = async ({data}) => {
  try {
    if (data.file) {
      await init();
      file = data.file;
      const ext = file.name.split(".").pop().toLowerCase();
      if (!/^(png|jpg|jpeg|jfif|webp|gif|bmp|apng)$/.test(ext)) {
        book = new Comic(file.size, ext);
      }
    }
    const image = book ? new Blob([book.page(data.number - 1)]) : file;
    const result = await readPage(image);
    self.postMessage({...result, number:data.number, total:book ? book.pages() : 1});
  } catch (e) {
    const error = typeof e === "string" ? e : e.name === "Error" ? e.message : "Could not read this page. Try another comic or image.";
    self.postMessage({error, number:data.number});
  }
};
