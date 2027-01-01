"use strict";
importScripts("./sample.js?v=5");
const CACHE = "panelight-{{VERSION}}-v14";
const SHELL = [
  "./",
  "./index.html",
  "./manifest.json",
  "./panelight.svg",
  "./sample.js?v=5",
  ...samplePages.flatMap(p => [p.src, p.thumb]),
  "./reader.css?v=12",
  "./reader.js?v=14",
  "./preview.css?v=4",
  "./preview.js?v=6",
  "./library.css?v=5",
  "./library.js?v=9",
  "./editor.css?v=5",
  "./editor.js?v=5",
  "./worker.js?v=10",
  "./lite.js?v=8",
  "./lite_bg.wasm?v=8"
];

self.addEventListener("install", e => {
  e.waitUntil(caches.open(CACHE).then(c => c.addAll(SHELL)).then(() => self.skipWaiting()));
});

self.addEventListener("activate", e => {
  e.waitUntil(
    caches.keys()
      .then(keys => Promise.all(keys.filter(k => k.startsWith("panelight-") && k !== CACHE).map(k => caches.delete(k))))
      .then(() => self.clients.claim())
  );
});

self.addEventListener("fetch", e => {
  if (e.request.method !== "GET" || new URL(e.request.url).origin !== self.location.origin) return;
  e.respondWith(
    caches.match(e.request).then(cached => cached || fetch(e.request).then(res => {
      if (res.ok) {
        const copy = res.clone();
        caches.open(CACHE).then(c => c.put(e.request, copy));
      }
      return res;
    }))
  );
});
