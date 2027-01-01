"use strict";

const previews = (() => {
  const byId = id => document.getElementById(id);
  const side = byId("pageThumbs"), strip = byId("previewStrip"), bar = byId("previewBar");
  const range = byId("previewRange"), count = byId("previewCount");
  const toggleButton = byId("preview");
  const cache = new Map(), visible = new Set();
  let cursor = 1, loading, cover, resolveCover;
  let edgeTimer, pointerX, pointerY, direction = 0;

  function request() {
    if (!book || loading) return;
    // Keep just one thumbnail in flight, even when scrubbing through a long volume.
    loading = resolveCover ? 1 : [...visible].find(n => !cache.has(n));
    if (loading) book.worker.postMessage({thumbnail:loading});
  }

  function getCover() {
    if (!book) return Promise.resolve(null);
    if (cache.has(1)) return Promise.resolve(cache.get(1).blob);
    if (!cover) cover = new Promise(resolve => { resolveCover = resolve; });
    request();
    return cover;
  }

  function receive({thumbnail, blob}) {
    if (thumbnail !== loading) return;
    loading = null;
    cache.set(thumbnail, {blob, url:blob && URL.createObjectURL(blob)});
    if (thumbnail === 1) {
      resolveCover?.(blob);
      resolveCover = null;
    }
    paint();
  }

  function commit(n) {
    close();
    if (n !== number) jump(n);
  }

  function button(n) {
    const node = document.createElement("button");
    node.dataset.page = n;
    node.setAttribute("aria-label", "Page " + n);
    node.innerHTML = '<img alt="" decoding="async" draggable="false"><span></span>';
    node.lastChild.textContent = n;
    node.onclick = () => commit(n);
    return node;
  }

  // A full-length track keeps the native scrollbar accurate. Only pages intersecting
  // the viewport have buttons, and buttons staying in view retain keyboard focus.
  function draw(list, center) {
    const preview = list === strip, track = list.firstChild;
    if (!(preview ? !bar.hidden : showingPages) || !list.clientWidth || !list.clientHeight) {
      track.replaceChildren();
      return;
    }
    const style = getComputedStyle(list), step = parseInt(style.getPropertyValue("--step"));
    const row = style.flexDirection === "row";
    const position = n => row && rtl ? total + 1 - n : n;
    const extent = row ? list.clientWidth : list.clientHeight;
    const scroll = row ? "scrollLeft" : "scrollTop";
    const pad = preview ? (extent - step) / 2 : 0;
    const size = total * step + pad * 2 + "px";
    track.style.width = row ? size : "100%";
    track.style.height = row ? "100%" : size;
    if (center) list[scroll] = (position(preview ? cursor : number) - 0.5) * step + pad - extent / 2;
    const offset = list[scroll] - pad;
    const a = position(Math.max(1, Math.floor(offset / step) + 1));
    const b = position(Math.min(total, Math.ceil((offset + extent) / step)));
    const first = Math.min(a,b), last = Math.max(a,b);
    if (preview) {
      cursor = position(Math.max(1, Math.min(total, 1 + Math.round(list[scroll] / step))));
      range.dir = rtl ? "rtl" : "ltr";
      range.value = cursor;
      count.textContent = cursor + " / " + total;
    }
    const selected = preview ? cursor : number;
    if (first <= selected && selected <= last) visible.add(selected);
    const old = new Map();
    for (const node of Array.from(track.children)) {
      const n = +node.dataset.page;
      if (n < first || n > last) node.remove();
      else old.set(n, node);
    }
    for (let n = first; n <= last; n++) {
      visible.add(n);
      const node = old.get(n) || button(n);
      node.style.setProperty("--offset", (position(n) - 1) * step + pad + "px");
      node.setAttribute("aria-current", n === selected);
      const src = book ? cache.get(n)?.url : samplePages[n-1].thumb;
      if (src && node.firstChild.getAttribute("src") !== src) node.firstChild.src = src;
      if (!node.parentNode) track.insertBefore(node, track.children[n-first] || null);
    }
  }

  function paint(centerSide = false, centerStrip = false) {
    visible.clear();
    draw(strip, centerStrip);
    draw(side, centerSide);
    for (const [n, item] of cache) {
      if (cache.size <= 36) break;
      if (visible.has(n)) continue;
      if (item.url) URL.revokeObjectURL(item.url);
      cache.delete(n);
    }
    request();
  }

  function render() { paint(true, true); }
  function move(n) {
    cursor = Math.min(total, Math.max(1, n));
    paint(false, true);
  }
  function close() {
    if (bar.hidden) return;
    stopEdge();
    bar.hidden = true;
    toggleButton.setAttribute("aria-expanded", false);
    paint();
  }
  function toggle() {
    if (!bar.hidden) return close();
    if (pending) return;
    bar.hidden = false;
    toggleButton.setAttribute("aria-expanded", true);
    range.min = 1;
    range.max = total;
    move(number);
    range.focus({preventScroll:true});
  }
  function reset() {
    stopEdge();
    bar.hidden = true;
    toggleButton.setAttribute("aria-expanded", false);
    for (const list of [side, strip]) list.firstChild.replaceChildren();
    for (const {url} of cache.values()) if (url) URL.revokeObjectURL(url);
    cache.clear();
    visible.clear();
    resolveCover?.(null);
    cover = resolveCover = loading = null;
  }

  function key(e) {
    if (e.key.toLowerCase() === "t") {
      if (!e.repeat) toggle();
      return true;
    }
    if (bar.hidden) return false;
    stopEdge();
    switch (e.key) {
      case "Escape": close(); break;
      case "Enter":
        if (e.target.matches("button")) return false;
        commit(cursor); break;
      case "ArrowLeft": move(cursor + (rtl ? 1 : -1)); break;
      case "ArrowRight": move(cursor + (rtl ? -1 : 1)); break;
      case "ArrowDown": move(cursor - 1); break;
      case "ArrowUp": move(cursor + 1); break;
      case "PageUp": move(cursor - 10); break;
      case "PageDown": move(cursor + 10); break;
      case "Home": move(1); break;
      case "End": move(total); break;
      default: return false;
    }
    return true;
  }

  for (const list of [side, strip]) {
    list.replaceChildren(document.createElement("div"));
    list.onscroll = () => paint();
  }
  function stopEdge() {
    clearTimeout(edgeTimer);
    direction = 0;
  }
  strip.onpointermove = e => {
    if (e.pointerType !== "mouse" || e.buttons) return stopEdge();
    // WebKit may dispatch another move at a stationary pointer as the list scrolls.
    if (pointerX === e.clientX && pointerY === e.clientY) return;
    pointerX = e.clientX;
    pointerY = e.clientY;
    const rect = strip.getBoundingClientRect();
    const distance = Math.min(e.clientX - rect.left, rect.right - e.clientX);
    const width = Math.max(48, Math.min(148, rect.width * 0.12));
    if (distance > width) return stopEdge();
    const delta = (e.clientX > rect.left + rect.width / 2) !== rtl ? 1 : -1;
    if (delta === direction) return;
    stopEdge();
    direction = delta;
    // Leave time to click a thumbnail before scrolling starts.
    edgeTimer = setTimeout(function browse() {
      const next = cursor + direction;
      if (next < 1 || next > total) return stopEdge();
      move(next);
      edgeTimer = setTimeout(browse, 160 + 140 * distance / width);
    }, 320);
  };
  strip.onpointerleave = () => { pointerX = pointerY = null; stopEdge(); };
  strip.onpointerdown = strip.onpointercancel = stopEdge;
  window.addEventListener("blur", stopEdge);
  strip.onwheel = e => {
    stopEdge();
    if (!e.deltaY || e.ctrlKey || e.metaKey || Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
    e.preventDefault();
    move(cursor + (rtl ? -1 : 1) * Math.sign(e.deltaY));
  };
  range.oninput = () => move(range.valueAsNumber);
  byId("previewClose").onclick = close;
  return {reset, render, receive, toggle, close, key, getCover};
})();
