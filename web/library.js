"use strict";
const library = (() => {
  const recent = [], temporary = new Map();
  let lastSaved;

  // Browsers don't expose absolute paths. Hash metadata, never the file contents.
  function key(input) {
    if (!input) return "sample";
    const files = Array.isArray(input) ? input : [input];
    let hash = 0xcbf29ce484222325n;
    for (const file of files.map(f => [f.webkitRelativePath || f.name, f.size, f.lastModified, ""].join("\0")).sort()) {
      for (let i = 0; i < file.length; i++) {
        hash = BigInt.asUintN(64, (hash ^ BigInt(file.charCodeAt(i))) * 0x100000001b3n);
      }
    }
    return hash.toString(16);
  }
  const id = () => book?.id || "sample";
  const path = (kind, comic = id()) => "panelight." + comic + "." + kind;
  function read(name) {
    try { return JSON.parse(temporary.has(name) ? temporary.get(name) : localStorage.getItem(name)); }
    catch { return null; }
  }
  function write(name, value) {
    const json = JSON.stringify(value);
    try {
      if (value === null) localStorage.removeItem(name);
      else localStorage.setItem(name, json);
      temporary.delete(name);
    } catch { temporary.set(name, json); }
  }
  const valid = p => Number.isSafeInteger(p?.number) && p.number > 0 &&
    Number.isSafeInteger(p.index) && p.index >= 0 && typeof p.full === "boolean" && typeof p.rtl === "boolean";
  const position = () => ({number, index, full, rtl});
  function restore(comic) {
    const saved = read(path("position", comic));
    return valid(saved) ? saved : null;
  }
  function save() {
    const here = position(), name = path("position");
    const signature = name + JSON.stringify(here);
    if (signature === lastSaved || !valid(here)) return;
    write(name, here);
    lastSaved = signature;
  }

  const isPlainObj = v => v !== null && typeof v === "object" && !Array.isArray(v);
  const insideBox = (box, w, h, strictInt = false) =>
    Array.isArray(box) && box.length === 4 &&
    box.every(strictInt ? Number.isSafeInteger : Number.isFinite) &&
    box[0] >= 0 && box[1] >= 0 && box[2] <= w && box[3] <= h &&
    box[0] < box[2] && box[1] < box[3];
  function getEdits(n) {
    const edit = read(path("edit." + n));
    const sw = edit?.width, sh = edit?.height, tw = page[2], th = page[3];
    if (!Number.isFinite(sw) || !Number.isFinite(sh) || sw <= 0 || sh <= 0 ||
        !Array.isArray(edit.boxes) || !edit.boxes.length ||
        !edit.boxes.every(box => insideBox(box, sw, sh))) return null;
    if (sw === tw && sh === th) return edit.boxes;
    if (Math.abs(sw * th - tw * sh) > (Math.max(sw, tw) + Math.max(sh, th)) * 2) return null;
    const scale = (v, from, to) => Math.min(to, Math.floor((v * to + Math.floor(from / 2)) / from));
    const scaled = edit.boxes.map(([l, t, r, b]) => [
      scale(l, sw, tw), scale(t, sh, th), scale(r, sw, tw), scale(b, sh, th)
    ]);
    return scaled.every(box => insideBox(box, tw, th)) ? scaled : null;
  }
  function saveEdits(n, boxes) {
    write(path("edit." + n), boxes && {width:page[2], height:page[3], boxes});
    return true;
  }
  function exportEditsJson() {
    const entries = [];
    for (let n = 1; n <= total; n++) {
      const edit = read(path("edit." + n));
      if (!isPlainObj(edit) || !Number.isSafeInteger(edit.width) || edit.width <= 0 ||
          !Number.isSafeInteger(edit.height) || edit.height <= 0 ||
          !Array.isArray(edit.boxes) || !edit.boxes.length ||
          !edit.boxes.every(box => insideBox(box, edit.width, edit.height, true))) continue;
      const list = edit.boxes.map(box => "[" + box.join(", ") + "]").join(", ");
      entries.push(`    "${n - 1}": {"size": [${edit.width}, ${edit.height}], "panels": [${list}]}`);
    }
    if (!entries.length) return null;
    return "{\n  \"pages\": {\n" + entries.join(",\n") + "\n  }\n}\n";
  }
  function importEditsJson(text) {
    let root;
    try { root = JSON.parse(text); }
    catch { throw new Error("Panel edits file is not valid JSON."); }
    if (!isPlainObj(root) || !isPlainObj(root.pages)) {
      throw new Error("Panel edits JSON must contain a \"pages\" object.");
    }
    const parsed = [];
    for (const [key, entry] of Object.entries(root.pages)) {
      if (!/^(0|[1-9]\d*)$/.test(key)) throw new Error("Invalid page key in panel edits JSON: " + key);
      const pageIdx = Number(key);
      if (!Number.isSafeInteger(pageIdx) || !Number.isSafeInteger(pageIdx + 1)) {
        throw new Error("Page index out of range in panel edits JSON: " + key);
      }
      if (!isPlainObj(entry)) throw new Error("Invalid entry for page " + key + ".");
      const size = entry.size;
      if (!Array.isArray(size) || size.length !== 2 ||
          !Number.isSafeInteger(size[0]) || size[0] <= 0 ||
          !Number.isSafeInteger(size[1]) || size[1] <= 0) {
        throw new Error("Invalid size for page " + key + ".");
      }
      if (!Array.isArray(entry.panels) || !entry.panels.length ||
          !entry.panels.every(box => insideBox(box, size[0], size[1], true))) {
        throw new Error("Invalid panels for page " + key + ".");
      }
      parsed.push([pageIdx + 1, {width: size[0], height: size[1], boxes: entry.panels.map(b => b.slice())}]);
    }
    for (let n = 1; n <= total; n++) write(path("edit." + n), null);
    for (const [n, edit] of parsed) write(path("edit." + n), edit);
    return parsed.length;
  }

  function marks() {
    const list = read(path("marks"));
    return Array.isArray(list) ? list.filter(p => valid(p) && p.number <= total) : [];
  }
  function same(a, b) {
    return a.number === b.number && a.full === b.full && (a.full || (a.index === b.index && a.rtl === b.rtl));
  }
  function render() {
    save();
    const here = position(), active = marks().some(p => same(p, here)), button = el("bookmark");
    button.setAttribute("aria-pressed", active);
    button.title = (active ? "Remove bookmark" : "Add bookmark") + " (B)";
    button.setAttribute("aria-label", button.title);
  }
  function updateMark(place, remove = false) {
    const list = marks(), kept = list.filter(p => !same(p, place));
    if (!remove && list.length === kept.length) kept.push(place);
    write(path("marks"), kept.length ? kept : null);
    render();
  }
  function toggleBookmark() { updateMark(position()); }

  // Keep a single small canvas per cover. File references never leave this tab.
  function cover(item, image) {
    const canvas = item.canvas, width = image.naturalWidth || image.width, height = image.naturalHeight || image.height;
    const scale = Math.min(1, 192 / width, 256 / height);
    canvas.width = Math.max(1, Math.round(width * scale));
    canvas.height = Math.max(1, Math.round(height * scale));
    canvas.getContext("2d").drawImage(image, 0, 0, canvas.width, canvas.height);
    canvas.hidden = false;
  }
  document.addEventListener("DOMContentLoaded", () => {
    const image = document.querySelector("#art img");
    image.addEventListener("load", () => {
      const item = recent.find(r => r.id === book?.id);
      if (number === 1 && item?.canvas.hidden) cover(item, image);
    });
  });
  function opened(files) {
    if (!book) return;
    const prev = recent.findIndex(item => item.id === book.id);
    const item = prev < 0 ? {id:book.id, canvas:document.createElement("canvas")} : recent.splice(prev, 1)[0];
    if (prev < 0) item.canvas.hidden = true;
    Object.assign(item, {files, name:book.name, total});
    recent.unshift(item);
    if (recent.length > 12) recent.pop();
    if (number > 1 && item.canvas.hidden) {
      previews.getCover().then(async blob => {
        if (!blob || !recent.includes(item)) return;
        const bitmap = await createImageBitmap(blob);
        cover(item, bitmap);
        bitmap.close();
      }).catch(() => {}); // The reader still works without a cover.
    }
  }

  function add(parent, tag, text, action) {
    const node = document.createElement(tag);
    if (text) node.textContent = text;
    if (action) node.onclick = action;
    parent.append(node);
    return node;
  }
  function dialog(name, title) {
    const box = el(name);
    box.replaceChildren();
    box.onclose = () => { if (!box.open) box.replaceChildren(); };
    box.setAttribute("aria-label", title);
    const close = add(box, "button", "×", () => box.close());
    close.className = "library-close";
    close.setAttribute("aria-label", "Close " + title);
    add(box, "h2", title);
    if (temporary.size) add(box, "p", "Browser storage is unavailable. Recent changes last only in this tab.");
    if (!box.open) box.showModal();
    return box;
  }
  function bookmarks() {
    const box = dialog("marksDialog", "Bookmarks"), here = position();
    const list = marks().sort((a,b) => a.number-b.number || a.index-b.index);
    if (!list.length) add(box, "p", "Press B or use the bookmark button to save your place.");
    for (const mark of list) {
      const row = add(box, "div");
      const label = "Page " + mark.number + (mark.full ? " · Full page" :
        " · Panel " + (mark.index+1) + (mark.rtl ? " · RTL" : ""));
      const visit = add(row, "button", label, () => { box.close(); jump(mark.number, mark); });
      visit.setAttribute("aria-current", same(mark, here));
      add(row, "button", "Remove", () => {
        updateMark(mark, true);
        bookmarks();
      }).setAttribute("aria-label", "Remove bookmark for " + label);
    }
  }
  function home() {
    const box = dialog("homeDialog", recent.length ? "Recently opened" : "Welcome to Panelight");
    box.style.width = Math.min(900, recent.length ? Math.max(480, 225*recent.length) : 580) + "px";
    const actions = add(box, "div");
    actions.className = "library-actions";
    const open = fn => () => { box.close(); fn(); };
    for (const id of ["open","openFolder"]) {
      const button = el(id).cloneNode(true);
      button.removeAttribute("id");
      button.onclick = open(() => el(id).click());
      actions.append(button);
    }
    add(actions, "button", "Read sample", open(sample));
    if (!recent.length) {
      add(box, "p", "Open a comic or folder to see its cover here. Reopen the same file later to resume reading.");
      return;
    }
    const grid = add(box, "div");
    grid.className = "library-grid";
    for (const item of recent) {
      const panel = add(grid, "div");
      const card = add(panel, "button", "", open(() => openComic(item.files)));
      const saved = restore(item.id), n = Math.min(item.total, Math.max(1, saved?.number || 1));
      const frame = add(card, "span");
      frame.append(item.canvas);
      add(frame, "span", Math.floor(100*n/item.total) + "%");
      const bar = add(frame, "progress");
      bar.max = item.total;
      bar.value = n;
      add(card, "span", item.name).title = item.name;
      add(card, "small", "Page " + n + " / " + item.total + (saved && !saved.full ? " · Panel " + (saved.index+1) : ""));
      const remove = add(panel, "button", "×", () => { recent.splice(recent.indexOf(item), 1); home(); });
      remove.setAttribute("aria-label", "Remove " + item.name + " from recently opened");
    }
    add(box, "p", "Covers stay in this tab. Removing a cover keeps your reading position, bookmarks and edits.");
  }
  return {home, toggleBookmark, bookmarks, save, render, restore, key, opened, getEdits, saveEdits, exportEditsJson, importEditsJson};
})();
