"use strict";
const el = id => document.getElementById(id);
const stage = el("stage"), art = el("art"), glass = el("glass");
const phone = matchMedia("(max-width: 820px) and (orientation: portrait)");
let page, panels, automatic, normalOrder, reverseOrder, buttons;
let book, pending, imageUrl, number = 1, total = 1, beforeJump;
let index = 0, full = phone.matches, rtl = false, showingPages = false;
let zoom = 1, fitWidth = false, sidebarOpen = true, x = 0, y = 0, maxPanX = 0, maxPanY = 0, drag, peek = false, timer, lastWheel = -Infinity;
let dim = 0, warmth = 0, invert = false;
let spread = false, spreadOffset = false, scrollMode = false, aheadPage = null, aheadUrl = null;
let scrollPage1Span = 0, scrollFirstH = 0, pendingScrollBottom = false;
let lens = false, diameter = 320, power = 2, pointer;
const pressed = (id, on) => el(id).setAttribute("aria-pressed", on);
const clamp = (n, a, b) => Math.max(a, Math.min(b, n));
const canPan = () => maxPanX > 0.5 || maxPanY > 0.5;

if (/Mac|iPhone|iPad/.test(navigator.platform)) {
  for (const hint of document.querySelectorAll("#helpDialog dt, .menu-row .kbd")) {
    hint.textContent = hint.textContent.replaceAll("Ctrl+", "Cmd+");
  }
  for (const node of document.querySelectorAll("[title*='Ctrl+']")) {
    node.title = node.title.replaceAll("Ctrl+", "Cmd+");
  }
}

// One image for all views. Boxes use Lite's original page coordinates.
function crop(node, [l,t,r,b], w, h, factor = 1, widthOnly = false) {
  const k = (widthOnly ? w / (r-l) : Math.min(w / (r-l), h / (b-t))) * factor;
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
  button.innerHTML = '<div><img alt="" decoding="async"></div><span>' + (i+1) + '</span>';
  button.querySelector("img").src = art.firstChild.src;
  button.onclick = () => jump(number, {index:i, full:false});
  el("thumbs").append(button);
  return button;
}

function clearAhead() {
  if (aheadUrl) { URL.revokeObjectURL(aheadUrl); aheadUrl = null; }
  aheadPage = null;
}
function setSampleAhead() {
  clearAhead();
  if (!book && number < samplePages.length) {
    const next = samplePages[number];
    aheadPage = {url: next.src, page: next.page, number: number + 1};
  }
}
function showingSpread() {
  return full && !peek && spread && !(spreadOffset && number === 1) &&
    aheadPage?.number === number + 1 &&
    page[2] <= page[3] * 1.2 && aheadPage.page[2] <= aheadPage.page[3] * 1.2;
}
function showingScroll() {
  return full && !peek && scrollMode && aheadPage?.number === number + 1;
}

function draw() {
  const pad = stage.clientWidth < 700 ? 16 : 48;
  const w = Math.max(1, stage.clientWidth-pad), h = Math.max(1, stage.clientHeight-pad);
  const mainImg = art.firstElementChild, nextImg = el("nextImg");
  const edgePad = zoom > 1 ? [w * 0.2, h * 0.2] : [0, 0];
  let k;
  scrollPage1Span = 0;
  scrollFirstH = 0;
  if (showingSpread()) {
    const gap = 4, [, , w1, h1] = page, [, , w2, h2] = aheadPage.page;
    const r1 = w1 / h1, r2 = w2 / h2, rSum = r1 + r2;
    const availW = Math.max(1, w - gap);
    const dispH = (fitWidth ? availW / rSum : Math.min(availW / rSum, h)) * zoom;
    const dw1 = dispH * r1, dw2 = dispH * r2;
    const totalW = dw1 + gap + dw2, totalH = dispH;
    k = dispH / h1;
    art.style.width = totalW + "px";
    art.style.height = totalH + "px";
    Object.assign(mainImg.style, {left: (rtl ? dw2 + gap : 0) + "px", top: "0px", width: dw1 + "px", height: totalH + "px"});
    Object.assign(nextImg.style, {left: (rtl ? 0 : dw1 + gap) + "px", top: "0px", width: dw2 + "px", height: totalH + "px"});
    if (nextImg.getAttribute("src") !== aheadPage.url) nextImg.src = aheadPage.url;
    nextImg.hidden = false;
    maxPanX = Math.max(0, (totalW - w) / 2) + Math.min(edgePad[0], totalW / 2);
    maxPanY = Math.max(0, (totalH - h) / 2) + Math.min(edgePad[1], totalH / 2);
  } else if (showingScroll()) {
    const gap = 2, [, , w1, h1] = page, [, , w2, h2] = aheadPage.page;
    const dw = (fitWidth ? w : Math.min(w, h * (w1 / h1))) * zoom;
    const dh1 = dw * (h1 / w1), dh2 = dw * (h2 / w2);
    const totalW = dw, totalH = dh1 + gap + dh2;
    k = dw / w1;
    scrollFirstH = dh1;
    scrollPage1Span = dh1 + gap;
    art.style.width = totalW + "px";
    art.style.height = totalH + "px";
    Object.assign(mainImg.style, {left: "0px", top: "0px", width: dw + "px", height: dh1 + "px"});
    Object.assign(nextImg.style, {left: "0px", top: (dh1 + gap) + "px", width: dw + "px", height: dh2 + "px"});
    if (nextImg.getAttribute("src") !== aheadPage.url) nextImg.src = aheadPage.url;
    nextImg.hidden = false;
    maxPanX = Math.max(0, (totalW - w) / 2) + Math.min(edgePad[0], totalW / 2);
    maxPanY = Math.max(0, (totalH - h) / 2);
  } else {
    nextImg.hidden = true;
    if (!aheadPage) nextImg.removeAttribute("src");
    const box = full || peek ? page : panels[index];
    k = crop(art, box, w, h, peek ? 1 : zoom, !peek && fitWidth);
    if (!peek) {
      const boxH = (box[3] - box[1]) * k;
      scrollFirstH = boxH;
      maxPanX = Math.max(0, ((box[2]-box[0])*k-w)/2) + Math.min(edgePad[0], (box[2]-box[0])*k/2);
      maxPanY = Math.max(0, (boxH-h)/2) + (full && scrollMode ? 0 : Math.min(edgePad[1], boxH/2));
    }
  }
  if (!peek) {
    if (pendingScrollBottom) {
      pendingScrollBottom = false;
      y = maxPanY - Math.max(0, scrollFirstH - h);
    }
    x = clamp(x, -maxPanX, maxPanX);
    y = clamp(y, -maxPanY, maxPanY);
  }
  art.style.transform = "translate(-50%,-50%) translate("+(peek ? 0 : x)+"px,"+(peek ? 0 : y)+"px)";
  const outline = el("outline");
  outline.hidden = !peek || full;
  if (!outline.hidden) {
    const [l,t,r,b] = panels[index];
    Object.assign(outline.style, {left:l*k+"px", top:t*k+"px", width:(r-l)*k+"px", height:(b-t)*k+"px"});
  }
  stage.style.cursor = lens ? "none" : canPan() ? "grab" : full ? "pointer" : "default";
  drawLens();
}

function drawLens() {
  glass.hidden = !lens || peek;
  if (glass.hidden) return;
  const frame = stage.getBoundingClientRect(), image = art.firstChild.getBoundingClientRect();
  const r = Math.min(diameter, frame.width, frame.height)/2;
  const px = pointer?.clientX ?? frame.left+frame.width/2;
  const py = pointer?.clientY ?? frame.top+frame.height/2;
  const bounds = art.getBoundingClientRect();
  // Keep the magnified pixel under the pointer. Clip to the selected panel.
  Object.assign(glass.style,{width:2*r+"px",height:2*r+"px",
    left:px-frame.left-r+"px", top:py-frame.top-r+"px"});
  Object.assign(glass.firstChild.style,{
    width:image.width*power+"px", height:image.height*power+"px",
    left:r+(image.left-px)*power+"px", top:r+(image.top-py)*power+"px",
    clipPath:"inset("+[bounds.top-image.top,image.right-bounds.right,image.bottom-bounds.bottom,bounds.left-image.left].map(v=>v*power+"px").join(" ")+")"
  });
}
function toggleLens() {
  lens = !lens;
  pressed("lens",lens);
  if (lens) glass.firstChild.src = art.firstChild.src;
  else glass.firstChild.removeAttribute("src");
  draw();
}
function adjustLens(step, magnify) {
  if (magnify) power = clamp(power + step*0.25,1.25,6);
  else diameter = clamp(diameter + step*32,128,768);
  drawLens();
}

function render() {
  draw();
  const isSpread = showingSpread();
  const pageLabel = isSpread ? number + "–" + (number + 1) + " / " + total : number + " / " + total;
  buttons.forEach((button,i) => button.setAttribute("aria-current", !full && i === index));
  pressed("guided",!full);
  pressed("full",full);
  pressed("spread",spread);
  pressed("coverOffset",spreadOffset);
  el("coverOffset").hidden = !spread;
  pressed("scrollMode",scrollMode);
  document.body.classList.toggle("full",full);
  el("direction").textContent = rtl ? "RTL" : "LTR";
  el("prev").disabled = number === 1 && (full || index === 0);
  el("next").disabled = (isSpread ? number + 1 >= total : number === total) && (full || index === panels.length-1);
  el("count").textContent = full ? pageLabel : (index+1) + " / " + panels.length;
  el("scale").value = Math.round(zoom*100) + "%";
  el("minus").disabled = zoom <= 0.25;
  el("plus").disabled = zoom >= 8;
  el("jump").textContent = pageLabel;
  const scrub = el("scrubber");
  scrub.hidden = total <= 1;
  scrub.dir = rtl ? "rtl" : "ltr";
  scrub.max = total;
  scrub.value = number;
  const fp = el("focusProgress").firstElementChild;
  const frac = !full && panels.length ? (index + 1) / panels.length : isSpread ? 2 : 1;
  fp.style.width = Math.min(100, ((number - 1 + frac) / total) * 100) + "%";
  el("pagePrev").disabled = number === 1;
  el("pageNext").disabled = isSpread ? number + 1 >= total : number === total;
  el("back").hidden = !beforeJump;
  el("volume").hidden = !(book?.next?.length && el("next").disabled);
  library.render();
}

function resize() {
  for (const [i,button] of buttons.entries()) {
    if (button.clientWidth) crop(button.firstChild,panels[i],button.clientWidth-6,button.clientHeight-6);
  }
  draw();
  previews.render();
}
function sidebar(pages) {
  showingPages = pages;
  el("thumbs").hidden = pages;
  el("pageThumbs").hidden = !pages;
  el("edit").hidden = pages;
  pressed("panelTab",!pages);
  pressed("pageTab",pages);
  resize();
  if (!pages) buttons[index].scrollIntoView({block:"nearest",inline:"nearest"});
}
function select(i, showPage = false) {
  if (i < 0 || i >= panels.length || peek) return;
  index = i;
  full = showPage;
  x = 0;
  y = fitWidth ? 1e9 : 0;
  render();
  if (!full && !showingPages) buttons[index].scrollIntoView({block:"nearest",inline:"nearest"});
}
function step(delta) {
  if (pending || peek) return;
  if (full && spread) {
    if (delta > 0) {
      if (showingSpread()) {
        if (number + 1 < total) turn(number + 2, {full:true});
      } else {
        turn(number + 1, {full:true});
      }
    } else if (delta < 0 && number > 1) {
      const stride = (spreadOffset && number === 2) ? 1 : 2;
      turn(Math.max(1, number - stride), {full:true});
    }
    return;
  }
  const next = index + delta;
  if (full || next < 0 || next >= panels.length) turn(number + delta, {last:delta < 0 && !full});
  else select(next);
}
function setZoom(value, point) {
  if (peek || !Number.isFinite(value)) return;
  const next = clamp(value,0.25,8);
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
function position() { return {number,index,full,rtl,zoom,x,y}; }
function jump(n, view = {}) {
  if (pending || n < 1 || n > total || !Number.isInteger(n)) return;
  const previous = position();
  const state = {...view, previous};
  if (n === number) restoreView(state);
  else turn(n,state);
}
function back() {
  if (!beforeJump || pending) return;
  const state = {...beforeJump, previous:null};
  if (number === state.number) restoreView(state);
  else turn(state.number,state);
}
function restoreView(state) {
  if ("previous" in state) beforeJump = state.previous;
  rtl = state.rtl ?? rtl;
  full = state.full ?? full;
  automatic = rtl ? reverseOrder : normalOrder;
  panels = library.getEdits(number) || automatic;
  index = state.last ? panels.length-1 : clamp(state.index ?? 0,0,panels.length-1);
  zoom = state.zoom ?? zoom;
  pendingScrollBottom = !!state.scrollBottom;
  x = state.x ?? 0;
  y = state.y ?? (fitWidth || (full && scrollMode) ? 1e9 : 0);
  el("thumbs").replaceChildren();
  buttons = panels.map(thumbnail);
  render();
  sidebar(showingPages);
}
function applyEdits(boxes,selected) {
  library.saveEdits(number,boxes);
  restoreView({index:selected,full:false});
}
function showPage(data, state) {
  releaseSpace(false);
  drag = null;
  if (imageUrl) URL.revokeObjectURL(imageUrl);
  imageUrl = data.blob && URL.createObjectURL(data.blob);
  ({page,panels:normalOrder,reversed:reverseOrder,number,total} = data);
  if (!book) setSampleAhead();
  else if (aheadPage?.number !== number + 1) clearAhead();
  art.firstChild.src = imageUrl || data.src;
  if (lens) glass.firstChild.src = art.firstChild.src;
  document.title = book ? "Panelight Lite" : "Last Train to Orbit · Panelight Lite";
  art.firstChild.alt = el("name").textContent = book ? book.name : "Last Train to Orbit";
  restoreView(state);
}
function notice(text,cancel = false) {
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
function read(source,target,state,input) {
  pending = source;
  const worker = source.worker;
  if (input) notice("Opening on this device…",true);
  else notice("");
  const fail = message => {
    if (source !== pending) return;
    if (source !== book) worker.terminate();
    pending = null;
    notice(message);
  };
  worker.onerror = () => fail("Could not start the local reader. Try reloading the page.");
  worker.onmessage = ({data}) => {
    if (data.thumbnail) {
      if (source === book) previews.receive(data);
      return;
    }
    if (data.ahead) {
      if (source === book && data.ahead.number === number + 1) {
        clearAhead();
        aheadUrl = URL.createObjectURL(data.ahead.blob);
        aheadPage = {url: aheadUrl, page: data.ahead.page, number: data.ahead.number};
        if (full && (spread || scrollMode)) render();
      }
      return;
    }
    if (source !== pending || (!input && target !== data.number)) return;
    if (data.error) return fail(data.error);
    if (input) {
      previews.reset();
      book?.worker.terminate();
      book = source;
    }
    pending = null;
    notice("");
    showPage(data,state);
    if (input) library.opened(input);
  };
  const files = Array.isArray(input) ? {files:input} : {file:input};
  worker.postMessage({...files,number:target});
}
function turn(n,state = {}) {
  if (pending || n < 1 || n > total || n === number) return;
  if (book) read(book,n,state);
  else showSample(n,state);
}
function initial(id) {
  return {zoom:1,full:phone.matches,rtl:false,previous:null,...library.restore(id)};
}
function openComic(input, next = []) {
  if (!input) return;
  dismiss();
  previews.close();
  clearAhead();
  const id = library.key(input), state = initial(id);
  const name = Array.isArray(input) ? input[0].webkitRelativePath?.split("/")[0] || input[0].name : input.name;
  const worker = new Worker("worker.js?v=11",{type:"module"});
  read({worker,id,name,next},state.number || 1,state,input);
}
function openFiles(list, folder = false) {
  const order = new Intl.Collator(undefined,{numeric:true,sensitivity:"base"});
  const sorted = Array.from(list).filter(f=>!f.name.startsWith(".")).sort((a,b)=>order.compare(a.name,b.name));
  const volumes = sorted.filter(f=>/\.(cbz|zip|cbr|rar|cb7|7z|cbt|tar|epub|pdf)$/i.test(f.name));
  if (!folder && volumes.length) return openComic(volumes[0],volumes.slice(1));
  const images = sorted.filter(f=>/\.(png|jpg|jpeg|jfif|apng|gif|bmp|webp)$/i.test(f.name)
    && (!folder || f.webkitRelativePath.split("/").length === 2));
  if (images.length) openComic(folder || images.length > 1 ? images : images[0]);
  else notice(folder ? "Choose a folder containing page images." : "Choose a CBZ, CBR, CB7, CBT, PDF or image.");
}
function nextVolume() {
  if (el("volume").hidden || pending) return;
  const [first,...rest] = book.next;
  if (confirm("Open " + first.name + "?")) openComic(first,rest);
}
function showSample(n,state) {
  showPage({...samplePages[n-1],number:n,total:samplePages.length},state);
}
function sample() {
  dismiss();
  previews.reset();
  clearAhead();
  book?.worker.terminate();
  pending = book = null;
  const state = initial("sample");
  showSample(clamp(state.number ?? 1,1,samplePages.length),state);
}
for (const id of ["folder","file"]) {
  el(id).onchange = e => {
    if (e.target.files.length) openFiles(e.target.files,id === "folder");
    e.target.value = "";
  };
}
window.ondragover = e => e.preventDefault();
window.ondrop = e => {
  e.preventDefault();
  if (!document.querySelector("dialog[open]")) openFiles(e.dataTransfer.files);
};

function panelAt(point) {
  const bounds = art.firstElementChild.getBoundingClientRect();
  const px = page[2] * (point.clientX-bounds.left)/bounds.width;
  const py = page[3] * (point.clientY-bounds.top)/bounds.height;
  return panels.findIndex(([l,t,r,b]) => l <= px && px < r && t <= py && py < b);
}
function releaseSpace(advance) {
  if (!timer) return;
  clearTimeout(timer);
  timer = null;
  if (peek) {
    peek = false;
    draw();
  } else if (advance) step(1);
}
function modal(action) {
  if (pending) return;
  releaseSpace(false);
  previews.close();
  action();
}
function pageEntry() {
  el("total").textContent = "/ " + total;
  const input = el("pageNumber");
  input.value = number;
  input.max = total;
  el("jumpDialog").showModal();
  input.focus();
  input.select();
}
el("jumpForm").onsubmit = e => {
  e.preventDefault();
  el("jumpDialog").close();
  jump(el("pageNumber").valueAsNumber);
};
function changeDirection() {
  if (pending) return;
  restoreView({rtl:!rtl,index:0});
}
function fit() { fitWidth = false; x = y = 0; setZoom(1); }
function setFitWidth() { fitWidth = true; x = 0; y = 1e9; setZoom(1); }
function toggleSpread() {
  if (!full) return;
  spread = !spread;
  if (spread) { scrollMode = false; fitWidth = false; }
  x = y = 0;
  zoom = 1;
  render();
}
function toggleCoverOffset() {
  if (!full || !spread) return;
  spreadOffset = !spreadOffset;
  x = y = 0;
  render();
}
function toggleScrollMode() {
  if (!full) return;
  scrollMode = !scrollMode;
  if (scrollMode) { spread = false; setFitWidth(); }
  else fit();
}
function toggleSidebar() {
  sidebarOpen = !sidebarOpen;
  document.body.classList.toggle("no-sidebar", !sidebarOpen);
  el("sidebarToggle").setAttribute("aria-expanded",sidebarOpen);
  resize();
}
function applyTint() {
  const layers = [];
  if (dim > 0) layers.push(`rgba(0,0,0,${dim})`);
  if (warmth > 0) layers.push(`rgba(255,168,64,${warmth})`);
  el("tintOverlay").style.background = layers.length ? layers.map(c => `linear-gradient(${c},${c})`).join(",") : "none";
  document.body.classList.toggle("invert", invert);
  el("dimRange").value = Math.round(dim * 100);
  el("dimVal").textContent = Math.round(dim * 100) + "%";
  el("dimVal").classList.toggle("active", dim > 0);
  el("warmRange").value = Math.round(warmth * 100);
  el("warmVal").textContent = Math.round(warmth * 100) + "%";
  el("warmVal").classList.toggle("active", warmth > 0);
  el("invertToggle").checked = invert;
  el("resetTint").hidden = !(dim > 0 || warmth > 0 || invert);
  try {
    localStorage.setItem("panelight.tint", `${dim.toFixed(2)} ${warmth.toFixed(2)}`);
    localStorage.setItem("panelight.invert", invert ? "1" : "0");
  } catch {}
}
el("dimRange").oninput = e => { dim = Number(e.target.value) / 100; applyTint(); };
el("warmRange").oninput = e => { warmth = Number(e.target.value) / 100; applyTint(); };
el("invertToggle").onchange = e => { invert = e.target.checked; applyTint(); };
el("resetTint").onclick = () => { dim = 0; warmth = 0; invert = false; applyTint(); };
try {
  const savedInvert = localStorage.getItem("panelight.invert");
  const savedTint = localStorage.getItem("panelight.tint");
  if (savedInvert === "1") invert = true;
  if (savedTint) {
    const [d, w] = savedTint.split(/\s+/).map(Number);
    if (Number.isFinite(d) && Number.isFinite(w)) { dim = clamp(d, 0, 0.65); warmth = clamp(w, 0, 0.35); }
  }
  if (savedTint || savedInvert === "1") applyTint();
} catch {}
el("scrubber").oninput = e => {
  const n = Number(e.target.value);
  if (n !== number) jump(n);
};
function chipInk(hex) {
  const n = parseInt(hex.slice(1), 16);
  const r = (n >> 16) & 255, g = (n >> 8) & 255, b = n & 255;
  return (r * 299 + g * 587 + b * 114) / 1000 > 140 ? "#101218" : "#f6f7fa";
}
function background(color) {
  document.documentElement.style.setProperty("--reading",color);
  el("customColor").value = color;
  let preset = false;
  for (const btn of el("swatches").children) {
    const match = btn.dataset.color === color.toLowerCase();
    btn.setAttribute("aria-pressed", match);
    if (match) preset = true;
  }
  const chip = el("customColor").parentElement;
  chip.style.setProperty("--chip-bg", color);
  chip.style.setProperty("--chip-fg", chipInk(color));
  chip.dataset.active = String(!preset);
  try { localStorage.setItem("panelight.background",color); } catch {}
}
for (const [label,color] of Object.entries({"Black":"#000000","Ink":"#0e1015","Dark gray":"#3a3a3a","Sepia":"#e8d8ba","White":"#ffffff"})) {
  const button = document.createElement("button");
  button.title = label;
  button.setAttribute("aria-label", label);
  button.dataset.color = button.style.background = color;
  button.onclick = () => background(color);
  el("swatches").append(button);
}
el("customColor").oninput = e => background(e.target.value);
try {
  const saved = localStorage.getItem("panelight.background");
  background(/^#[a-f0-9]{6}$/i.test(saved) ? saved : "#0e1015");
} catch { background("#0e1015"); }
function settings() {
  const tools = el("smallTools");
  tools.replaceChildren();
  el("menuEdit").disabled = !panels?.length;
  // Offer any controls outside the compact phone layout here as well.
  for (const id of ["focus","direction","bookmark","fit","back","volume"]) {
    const control = el(id);
    if (control.offsetWidth || control.hidden) continue;
    const button = control.cloneNode(true);
    button.removeAttribute("id");
    button.hidden = false;
    if (id === "bookmark") button.textContent = "Toggle bookmark";
    if (id === "direction") button.textContent = rtl ? "Read left to right" : "Read right to left";
    button.onclick = () => { el("settingsDialog").close(); control.click(); };
    tools.append(button);
  }
  el("settingsDialog").showModal();
}
el("settingsDialog").onclick = e => {
  const r = e.currentTarget.getBoundingClientRect();
  if (e.target === e.currentTarget && (e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom)) {
    e.currentTarget.close();
  }
};
for (const button of document.querySelectorAll("[data-close]")) {
  button.onclick = () => button.closest("dialog").close();
}
function exportEdits() {
  const json = library.exportEditsJson();
  el("settingsDialog").close();
  if (!json) return notice("No panel edits saved for this comic.");
  const base = (book ? book.name : "last-train-to-orbit")
    .replace(/\.(cbz|zip|cbr|rar|cb7|7z|cbt|tar|epub|pdf)$/i, "")
    .replace(/[\\/:*?"<>|]+/g, "_") || "panelight";
  const url = URL.createObjectURL(new Blob([json], {type:"application/json"}));
  const link = document.createElement("a");
  link.href = url;
  link.download = base + ".panelight.json";
  document.body.append(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
el("importEditsFile").onchange = e => {
  const file = e.target.files[0];
  e.target.value = "";
  if (!file) return;
  el("settingsDialog").close();
  if (file.size > 512 * 1024) return notice("Panel edits file exceeds 512 KiB.");
  file.text().then(text => {
    const count = library.importEditsJson(text);
    restoreView({});
    notice(count ? "Imported panel edits for " + count + (count === 1 ? " page." : " pages.") : "Cleared saved panel edits.");
  }).catch(err => notice(err?.message || "Could not import panel edits."));
};
const closeMenuThen = fn => () => { el("settingsDialog").close(); fn(); };
const actions = {
  home:()=>modal(library.home), sidebarToggle:toggleSidebar,
  open:closeMenuThen(()=>el("file").click()), openFolder:closeMenuThen(()=>el("folder").click()),
  menuEdit:closeMenuThen(()=>modal(editor.open)), menuBookmarks:closeMenuThen(()=>modal(library.bookmarks)),
  guided:()=>select(index), full:()=>select(index,true), focus:focusMode, exit:focusMode,
  direction:changeDirection, settings:()=>modal(settings),
  exportEdits, importEdits:closeMenuThen(()=>el("importEditsFile").click()),
  help:closeMenuThen(()=>el("helpDialog").showModal()),
  panelTab:()=>sidebar(false), pageTab:()=>sidebar(true),
  bookmark:library.toggleBookmark, bookmarks:()=>modal(library.bookmarks),
  edit:()=>modal(editor.open), back, volume:nextVolume, preview:previews.toggle,
  spread:toggleSpread, coverOffset:toggleCoverOffset, scrollMode:toggleScrollMode,
  pagePrev:()=>turn(number-1),pageNext:()=>turn(number+1),jump:()=>modal(pageEntry),
  prev:()=>step(-1),next:()=>step(1),lens:toggleLens,fit,
  plus:()=>setZoom(zoom*1.25),minus:()=>setZoom(zoom/1.25),dismiss
};
for (const [id,action] of Object.entries(actions)) el(id).onclick = action;
const scale = el("scale");
scale.onfocus = () => scale.select();
scale.onblur = () => {
  const value = scale.value.trim().replace(/%$/,"");
  if (/^\d+$/.test(value)) setZoom(Number(value)/100);
  scale.value = Math.round(zoom*100)+"%";
};
scale.onkeydown = e => {
  if (e.key === "Escape") scale.value = Math.round(zoom*100)+"%";
  if (e.key === "Escape" || e.key === "Enter") scale.blur();
};

// Pointer input, including pinch and two-finger trackpad zoom.
stage.onwheel = e => {
  e.preventDefault();
  if (peek || !el("previewBar").hidden) return;
  if (full && scrollMode && !lens && !(e.ctrlKey || e.metaKey)) {
    if (!e.deltaY) return;
    y -= e.deltaY;
    if (e.deltaY > 0 && (y < -maxPanY || (showingScroll() && maxPanY - y >= scrollPage1Span))) {
      if (number < total && !pending && e.timeStamp - lastWheel > 120) {
        lastWheel = e.timeStamp;
        turn(number + 1, {full:true, y:1e9});
        return;
      }
    } else if (e.deltaY < 0 && y > maxPanY) {
      if (number > 1 && !pending && e.timeStamp - lastWheel > 120) {
        lastWheel = e.timeStamp;
        turn(number - 1, {full:true, scrollBottom:true});
        return;
      }
    }
    draw();
    return;
  }
  const delta = Math.sign(e.deltaY || (e.shiftKey && e.deltaX));
  if (!delta) return;
  if (lens) adjustLens(-delta,e.shiftKey);
  else if (e.ctrlKey || e.metaKey) setZoom(zoom*Math.pow(1.15,-delta),e);
  else {
    if (e.timeStamp-lastWheel > 120) step(rtl ? -delta : delta);
    lastWheel = e.timeStamp;
  }
};
const fingers = new Map();
let pinch, enteredPanelAt = -Infinity;
function pinchDistance() {
  const [a,b] = fingers.values();
  return Math.hypot(a.clientX-b.clientX,a.clientY-b.clientY);
}
stage.onpointerdown = e => {
  if (peek || e.target !== stage) return;
  pointer = e;
  if (e.button === 1) { e.preventDefault(); toggleLens(); return; }
  if (e.button !== 0) return;
  stage.setPointerCapture(e.pointerId);
  if (e.pointerType === "touch") fingers.set(e.pointerId,e);
  if (fingers.size === 2) {
    pinch = pinchDistance();
    drag = null;
  } else if (e.isPrimary) drag = {left:e.clientX,top:e.clientY,x,y};
  drawLens();
};
stage.onpointermove = e => {
  if (fingers.has(e.pointerId)) fingers.set(e.pointerId,e);
  if (fingers.size === 2 && pinch) {
    const [a,b] = fingers.values(), distance = pinchDistance();
    setZoom(zoom*distance/pinch,{clientX:(a.clientX+b.clientX)/2,clientY:(a.clientY+b.clientY)/2});
    pinch = distance;
    return;
  }
  pointer = e;
  if (lens) drawLens();
  if (!drag || !e.isPrimary || !canPan() || peek || lens) return;
  x = drag.x + e.clientX - drag.left;
  y = drag.y + e.clientY - drag.top;
  draw();
};
stage.onpointerleave = () => { pointer = null; glass.hidden = true; };
stage.onpointercancel = e => { fingers.delete(e.pointerId); drag = null; };
stage.onpointerup = e => {
  fingers.delete(e.pointerId);
  if (!drag || !e.isPrimary) return;
  const dx = e.clientX-drag.left, dy = e.clientY-drag.top;
  drag = null;
  if (lens) return;
  if (!el("previewBar").hidden) {previews.close();return;}
  if (!canPan() && Math.abs(dx) > Math.max(45, Math.abs(dy))) step((dx < 0) !== rtl ? 1 : -1);
  else if (Math.hypot(dx,dy) < 6) {
    if (full) {
      const nextImg = el("nextImg");
      if (!nextImg.hidden) {
        const nb = nextImg.getBoundingClientRect();
        if (e.clientX >= nb.left && e.clientX <= nb.right && e.clientY >= nb.top && e.clientY <= nb.bottom) {
          turn(number + 1, {full:true});
          return;
        }
      }
      enteredPanelAt = e.timeStamp;
      select(panelAt(e));
    } else if (!el("exit").hidden || e.pointerType === "touch") {
      const bounds = stage.getBoundingClientRect();
      step((e.clientX < bounds.left + bounds.width/2) !== rtl ? -1 : 1);
    }
  }
};
stage.ondblclick = e => {
  // The first click on a full page has already entered the selected panel.
  if (!lens && !full && e.target === stage && e.timeStamp-enteredPanelAt > 500) select(index,true);
};
stage.oncontextmenu = e => {
  if (!el("exit").hidden) {e.preventDefault();focusMode();}
};
document.addEventListener("click", e => {
  if (e.detail) e.target.closest("button, #scrubber")?.blur();
});
function panX(dx) {
  const prev = x;
  x = clamp(x + dx, -maxPanX, maxPanX);
  if (x === prev) return false;
  draw();
  return true;
}
window.onkeydown = e => {
  if (e.altKey || e.target === scale) return;
  const key = e.key.toLowerCase();
  if (el("homeDialog").open && (e.ctrlKey || e.metaKey) && key === "o") {
    e.preventDefault();
    el("homeDialog").close();
    return e.shiftKey ? actions.openFolder() : actions.open();
  }
  if (document.querySelector("dialog[open]")) return;
  if (e.ctrlKey || e.metaKey) {
    const action = {o:e.shiftKey ? actions.openFolder : actions.open,h:actions.home,b:actions.bookmarks,g:actions.jump}[key];
    if (action) {e.preventDefault();action();}
    return;
  }
  if (key === "escape" && !el("notice").hidden) { dismiss(); return; }
  if (previews.key(e)) {e.preventDefault();return;}
  if (!el("previewBar").hidden) return;
  if (key === " ") {
    if (e.target.matches("button:focus-visible") && !timer) return;
    e.preventDefault();
    if (!e.repeat) timer = setTimeout(() => { peek = true; draw(); },220);
    return;
  }
  if (timer) return;
  const action = {
    pagedown:actions.pageNext,pageup:actions.pagePrev,
    tab:toggleSidebar,
    arrowup:()=>{ if (maxPanY > 0.5) { y += 120; draw(); } },
    arrowdown:()=>{ if (maxPanY > 0.5) { y -= 120; draw(); } },
    arrowright:()=>{ if (maxPanX <= 0.5 || !panX(-120)) (rtl ? actions.prev : actions.next)(); },
    arrowleft:()=>{ if (maxPanX <= 0.5 || !panX(120)) (rtl ? actions.next : actions.prev)(); },
    g:()=>select(index,!full),f:focusMode,p:()=>sidebar(!showingPages),
    s:()=>{if(!full)return;if(e.shiftKey)toggleCoverOffset();else toggleSpread();},
    v:toggleScrollMode,i:()=>{invert=!invert;applyTint();},
    b:actions.bookmark,e:actions.edit,n:nextVolume,backspace:back,
    escape:()=>{if(lens)toggleLens();else if(!el("exit").hidden)focusMode();else select(index,true);},
    z:toggleLens,"[":()=>lens && adjustLens(-1),"]":()=>lens && adjustLens(1),
    "/":()=>{if(lens){diameter=320;power=2;drawLens();}},
    "0":fit,"1":fit,"2":setFitWidth,"+":actions.plus,"=":actions.plus,"-":actions.minus,
    "?":()=>modal(actions.help)
  }[key];
  if (action) {
    e.preventDefault();
    if (!e.repeat || key.startsWith("arrow") || key.startsWith("page") || ["+","=","-","[","]"].includes(key)) action();
  }
};
window.onkeyup = e => { if (e.key === " ") releaseSpace(true); };
window.onblur = () => { drag = null; fingers.clear(); releaseSpace(false); };
window.onresize = resize;
sample();
