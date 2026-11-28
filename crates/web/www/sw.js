// Cross-origin isolation for a host that can't send the headers (GitHub
// Pages): this service worker adds them to every response the page gets,
// so the page can have SharedArrayBuffer and the threaded build (workers
// and an AudioWorklet on one shared memory). index.html registers it and
// reloads once; without it the page runs the plain one-thread build.
//
//   Cross-Origin-Opener-Policy: same-origin
//   Cross-Origin-Embedder-Policy: require-corp
//
// Under require-corp a cross-origin resource must opt in. The deck's own
// cross-origin fetches (the Audius API and streams) are CORS fetches, which
// do; a no-cors one (an <img> from elsewhere) would be blocked.
self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (e) => e.waitUntil(self.clients.claim()));

self.addEventListener("fetch", (e) => {
  const req = e.request;
  // Leave alone what we can't or needn't rewrite.
  if (req.cache === "only-if-cached" && req.mode !== "same-origin") return;
  if (new URL(req.url).origin !== self.location.origin) return;
  e.respondWith((async () => {
    const res = await fetch(req);
    if (res.status === 0) return res;   // opaque
    const headers = new Headers(res.headers);
    headers.set("Cross-Origin-Opener-Policy", "same-origin");
    headers.set("Cross-Origin-Embedder-Policy", "require-corp");
    headers.set("Cross-Origin-Resource-Policy", "same-origin");
    return new Response(res.body, { status: res.status, statusText: res.statusText, headers });
  })());
});
