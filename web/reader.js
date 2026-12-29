"use strict";
const el = id => document.getElementById(id);
const stage = el("stage"), art = el("art"), help = document.querySelector("dialog");
let page = samplePage, panels = samplePanels, buttons;
let book, pending, imageUrl, number = 1, total = 1;
let full = matchMedia("(max-width: 820px) and (orientation: portrait)").matches;
let index = 0, zoom = 1, x = 0, y = 0;
let drag, peek = false, timer, lastWheel = -Infinity;

// One image for all views. Boxes use Lite's original page coordinates.
function crop(node, [l,t,r,b], w, h, factor = 1) {
  const k = Math.min(w / (r-l), h / (b-t)) * factor;
  node.style.width = (r-l)*k + "px";
  node.style.height = (b-t)*k + "px";
  Object.assign(node.firstElementChild.style, {
    left: -l*k+"px", top: -t*k+"px", width: page[2]*k+"px", height: page[3]*k+"px"
  });
  return k;
}

function thumbnail(box, i) {
  const button = document.createElement("button");
  button.setAttribute("aria-label", "Panel " + (i+1));
  button.innerHTML = '<div><img alt=""></div><span>' + (i+1) + '</span>';
  button.querySelector("img").src = art.firstChild.src;
  button.onclick = () => select(i);
  el("thumbs").append(button);
  return button;
}

function draw() {
  const pad = stage.clientWidth < 700 ? 16 : 48;
  const w = Math.max(1, stage.clientWidth-pad), h = Math.max(1, stage.clientHeight-pad);
  const box = full || peek ? page : panels[index];
  const k = crop(art, box, w, h, peek ? 1 : zoom);
  const bound = (n, limit) => Math.sign(n) * Math.min(Math.abs(n), Math.max(0, limit/2));
  if (!peek) {
    x = bound(x, (box[2]-box[0])*k-w);
    y = bound(y, (box[3]-box[1])*k-h);
  }
  art.style.transform = "translate(-50%,-50%) translate("+(peek ? 0 : x)+"px,"+(peek ? 0 : y)+"px)";
  const outline = el("outline");
  outline.hidden = !peek || full;
  if (!outline.hidden) {
    const [l,t,r,b] = panels[index];
    Object.assign(outline.style, {left:l*k+"px", top:t*k+"px", width:(r-l)*k+"px", height:(b-t)*k+"px"});
  }
  stage.style.cursor = zoom > 1 ? "grab" : full ? "pointer" : "default";
}

function render() {
  draw();
  buttons.forEach((button,i) => button.setAttribute("aria-current", !full && i === index));
  el("guided").setAttribute("aria-pressed", !full);
  el("full").setAttribute("aria-pressed", full);
  el("prev").disabled = number === 1 && (full ? total > 1 : index === 0);
  el("next").disabled = number === total && (full ? total > 1 : index === panels.length-1);
  el("count").textContent = full ? "Page " + number + " / " + total : "Panel " + (index+1) + " / " + panels.length;
  el("scale").textContent = Math.round(zoom*100) + "%";
  el("minus").disabled = zoom <= 0.25;
  el("plus").disabled = zoom >= 8;
}

function resize() {
  buttons.forEach((button,i) => {
    if (button.clientWidth) crop(button.firstChild, panels[i], button.clientWidth-8, button.clientHeight-8);
  });
  draw();
}
function select(i, showPage = false) {
  if (i < 0 || i >= panels.length || peek) return;
  index = i;
  full = showPage;
  x = y = 0;
  render();
  if (!full) buttons[index].scrollIntoView({block:"nearest",inline:"nearest"});
}
function step(delta) {
  if (pending || peek) return;
  const next = index + delta;
  if (full && total === 1) select(delta > 0 ? 0 : panels.length-1);
  else if (full || next < 0 || next >= panels.length) turn(number + delta, delta < 0 && !full);
  else select(next);
}
function setZoom(value, point) {
  if (peek) return;
  const next = Math.min(8, Math.max(0.25, value));
  if (point) {
    const rect = stage.getBoundingClientRect();
    x += (point.clientX-rect.left-rect.width/2-x) * (1-next/zoom);
    y += (point.clientY-rect.top-rect.height/2-y) * (1-next/zoom);
  }
  zoom = next;
  render();
}
function focusMode() {
  el("exit").hidden = !document.body.classList.toggle("focus");
  resize();
}
el("prev").onclick = () => step(-1);
el("next").onclick = () => step(1);
el("guided").onclick = () => select(index);
el("full").onclick = () => select(index, true);
el("focus").onclick = el("exit").onclick = focusMode;
el("plus").onclick = () => setZoom(zoom*1.25);
el("minus").onclick = () => setZoom(zoom/1.25);
el("scale").onclick = el("fit").onclick = () => setZoom(1);
el("help").onclick = () => help.showModal();
el("close").onclick = () => help.close();

// Keep Space available for reading after a click, and for activation after Tab.
document.addEventListener("click", e => {
  if (e.detail) e.target.closest("button")?.blur();
});

stage.onwheel = e => {
  e.preventDefault();
  if (!e.deltaY || peek) return;
  const delta = Math.sign(e.deltaY);
  if (e.ctrlKey || e.metaKey) setZoom(zoom*Math.pow(1.15,-delta), e);
  else {
    if (e.timeStamp-lastWheel > 120) step(delta);
    lastWheel = e.timeStamp;
  }
};
stage.onpointerdown = e => {
  if (!e.isPrimary || e.button || peek || e.target !== stage) return;
  stage.setPointerCapture(e.pointerId);
  drag = {left:e.clientX, top:e.clientY, x, y};
};
stage.onpointermove = e => {
  if (!drag || !e.isPrimary || zoom <= 1 || peek) return;
  x = drag.x + e.clientX - drag.left;
  y = drag.y + e.clientY - drag.top;
  draw();
};
stage.onpointercancel = () => { drag = null; };
stage.onpointerup = e => {
  if (!drag || !e.isPrimary) return;
  const dx = e.clientX-drag.left, dy = e.clientY-drag.top;
  drag = null;
  if (zoom <= 1 && Math.abs(dx) > Math.max(45, Math.abs(dy))) step(dx < 0 ? 1 : -1);
  else if (Math.hypot(dx,dy) < 6) {
    const bounds = art.getBoundingClientRect();
    if (full) {
      const px = page[2] * (e.clientX-bounds.left)/bounds.width;
      const py = page[3] * (e.clientY-bounds.top)/bounds.height;
      select(panels.findIndex(([l,t,r,b]) => l <= px && px < r && t <= py && py < b));
    } else if (!el("exit").hidden || e.pointerType === "touch") {
      step(e.clientX < bounds.left + bounds.width/2 ? -1 : 1);
    }
  }
};

function releaseSpace(advance) {
  if (!timer) return;
  clearTimeout(timer);
  timer = null;
  if (peek) {
    peek = false;
    draw();
  } else if (advance) step(1);
}
window.onkeydown = e => {
  if (e.target === el("pageNumber")) {
    if (e.key === "Escape") e.target.value = number;
    if (["Escape","Enter"].includes(e.key)) e.target.blur();
    return;
  }
  if (help.open || e.ctrlKey || e.metaKey || e.altKey) return;
  if (e.key === "Escape" && !el("notice").hidden) { dismiss(); return; }
  if (e.key === " ") {
    if (e.target.matches("button:focus-visible") && !timer) return;
    e.preventDefault();
    if (!e.repeat) timer = setTimeout(() => { peek = true; draw(); }, 220);
    return;
  }
  if (timer) return;
  switch (e.key.toLowerCase()) {
    case "pagedown": turn(number+1); break;
    case "pageup": turn(number-1); break;
    case "arrowright": step(1); break;
    case "arrowleft": step(-1); break;
    case "g": select(index, !full); break;
    case "f": focusMode(); break;
    case "escape": if (!el("exit").hidden) focusMode(); else select(index,true); break;
    case "0": setZoom(1); break;
    case "+": case "=": setZoom(zoom*1.25); break;
    case "-": setZoom(zoom/1.25); break;
    case "?": help.showModal(); break;
    default: return;
  }
  e.preventDefault();
};
window.onkeyup = e => { if (e.key === " ") releaseSpace(true); };
window.onblur = () => { drag = null; releaseSpace(false); };
window.onresize = resize;

function showPage(data, last = false) {
  releaseSpace(false);
  drag = null;
  if (imageUrl) URL.revokeObjectURL(imageUrl);
  imageUrl = data.blob && URL.createObjectURL(data.blob);
  ({page,panels,number,total} = data);
  art.firstChild.src = imageUrl || "sample.webp";
  document.title = book ? "Panelight Lite" : "Last Train to Orbit · Panelight Lite";
  art.firstChild.alt = el("name").textContent = book ? book.name : "Last Train to Orbit";
  el("source").textContent = book ? "Local file · Only on this device" : "Sample comic";
  el("pages").hidden = !book;
  el("pageNumber").value = number;
  el("pageNumber").max = total;
  el("pagePrev").disabled = number === 1;
  el("pageNext").disabled = number === total;
  el("total").textContent = "/ " + total;
  el("thumbs").replaceChildren();
  el("thumbs").style.setProperty("--panels", panels.length);
  buttons = panels.map(thumbnail);
  index = last ? panels.length - 1 : 0;
  x = y = 0;
  resize();
  render();
  buttons[index].scrollIntoView({block:"nearest",inline:"nearest"});
}

function notice(text, cancel = false) {
  el("notice").firstChild.textContent = text;
  el("dismiss").textContent = cancel ? "Cancel" : "Dismiss";
  el("notice").hidden = !text;
}
function dismiss() {
  notice("");
  if (pending && pending === book) return;
  pending?.worker.terminate();
  pending = null;
}
function read(source, target, last, file) {
  pending = source;
  const worker = source.worker;
  notice(file ? "Opening on this device…" : "Reading page " + target + "…", !!file);
  const fail = message => {
    if (source !== pending) return;
    if (source !== book) worker.terminate();
    pending = null;
    notice(message);
  };
  worker.onerror = () => fail("Could not start the local reader. Try reloading the page.");
  worker.onmessage = ({data}) => {
    if (source !== pending || target !== data.number) return;
    if (data.error) return fail(data.error);
    if (file) {
      book?.worker.terminate();
      book = source;
      zoom = 1;
    }
    pending = null;
    notice("");
    showPage(data,last);
  };
  worker.postMessage({file,number:target});
}
function turn(target,last = false) {
  el("pageNumber").value = number;
  if (!book || pending || !Number.isInteger(target) || target < 1 || target > total || target === number) return;
  read(book,target,last);
}
function openComic(file) {
  if (!file) return;
  dismiss();
  if (!/\.(cbz|zip|cbr|rar|cb7|7z|cbt|tar|png|jpg|jpeg|jfif|apng|gif|bmp|webp)$/i.test(file.name)) {
    notice("Choose a CBZ, CBR, CB7, CBT or image. Use the desktop app for PDF.");
    return;
  }
  read({worker:new Worker("worker.js",{type:"module"}),name:file.name},1,false,file);
}
function sample() {
  dismiss();
  book?.worker.terminate();
  pending = book = null;
  zoom = 1;
  showPage({page:samplePage,panels:samplePanels,number:1,total:1});
}
el("open").onclick = () => el("file").click();
el("file").onchange = e => { openComic(e.target.files[0]); e.target.value = ""; };
el("pagePrev").onclick = () => turn(number-1);
el("pageNext").onclick = () => turn(number+1);
el("pageNumber").onchange = e => turn(e.target.valueAsNumber);
el("dismiss").onclick = dismiss;
el("sample").onclick = sample;
window.ondragover = e => e.preventDefault();
window.ondrop = e => { e.preventDefault(); openComic(e.dataTransfer.files[0]); };
sample();
