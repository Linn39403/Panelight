"use strict";
const CACHE = "panelight-v8";
const SHELL = [
  "./",
  "./index.html",
  "./manifest.json",
  "./panelight.svg",
  "./sample.js?v=4",
  "./sample.webp",
  "./reader.css?v=8",
  "./reader.js?v=8",
  "./preview.css?v=4",
  "./preview.js?v=4",
  "./library.css?v=4",
  "./library.js?v=7",
  "./editor.css?v=4",
  "./editor.js?v=4"
];

self.addEventListener("install", e => {
  e.waitUntil(caches.open(CACHE).then(c => c.addAll(SHELL)).then(() => self.skipWaiting()));
});

self.addEventListener("activate", e => {
  e.waitUntil(
    caches.keys()
      .then(keys => Promise.all(keys.filter(k => k !== CACHE).map(k => caches.delete(k))))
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
