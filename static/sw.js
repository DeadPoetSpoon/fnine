const CACHE = "fnine-shell-v6";
const ASSETS = [
  "/static/css/library.css", "/static/css/reader.css", "/static/css/forms.css",
  "/static/js/login.js", "/static/js/upload.js", "/static/js/settings.js", "/static/icons/ui.svg",
  "/static/css/style.css", "/static/js/app.js", "/static/js/reader.js",
  "/static/js/bookmarks.js", "/static/js/book-status.js", "/static/js/book-detail.js",
  "/static/js/annotations.js", "/static/icons/icon-192.png", "/static/icons/icon-512.png",
  "/static/icons/fnine.svg", "/static/icons/icon-192-maskable.png", "/static/icons/icon-512-maskable.png",
  "/static/offline.html"
];
self.addEventListener("install", function (event) {
  event.waitUntil(caches.open(CACHE).then(function (cache) { return cache.addAll(ASSETS); }).then(function () { return self.skipWaiting(); }));
});
self.addEventListener("activate", function (event) {
  event.waitUntil(caches.keys().then(function (keys) {
    return Promise.all(keys.filter(function (key) { return key.startsWith("fnine-shell-") && key !== CACHE; }).map(function (key) { return caches.delete(key); }));
  }).then(function () { return self.clients.claim(); }));
});
self.addEventListener("fetch", function (event) {
  const url = new URL(event.request.url);
  if (event.request.method !== "GET" || url.origin !== self.location.origin) return;
  if (ASSETS.includes(url.pathname) && !url.search) {
    event.respondWith(fetch(event.request).then(function (response) {
      if (response.ok) {
        const copy = response.clone();
        event.waitUntil(caches.open(CACHE).then(function (cache) { return cache.put(event.request, copy); }));
      }
      return response;
    }).catch(function () { return caches.match(event.request); }));
  } else if (event.request.mode === "navigate" && (url.pathname === "/" || url.pathname === "/upload" || url.pathname === "/settings" || /^\/book\/[^/]+(?:\/read(?:\/\d+)?)?$/.test(url.pathname))) {
    event.respondWith(fetch(event.request).catch(function () { return caches.match("/static/offline.html"); }));
  }
});
