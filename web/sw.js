// Keeps a copy of the Cashdays page on the phone, so it opens without internet. It only ever
// handles the page and its icon. Your data never goes through here.
const KEPT = "cashdays-page", PAGE = "balances.html", REST = ["manifest.webmanifest", "icon-192.png", "icon-512.png"];
const here = name => new URL(name, self.registration.scope).href;

// Hotel Wi-Fi and the like answer with a page of their own, and a download can be cut short.
// Only a whole Cashdays page is kept.
async function whole(answer) {
  if (!answer.ok || answer.redirected) return false;
  const t = await answer.clone().text();
  return t.includes("<title>Cashdays</title>") && t.trimEnd().endsWith("</html>");
}
// The newest page from the web ("no-cache" asks the site if there is a newer one).
async function newest() {
  const answer = await fetch(here(PAGE), { cache: "no-cache" });
  if (!await whole(answer)) throw new Error("not the Cashdays page");
  await (await caches.open(KEPT)).put(here(PAGE), answer.clone());
  return answer;
}

self.addEventListener("install", e => e.waitUntil((async () => {
  await newest();
  await (await caches.open(KEPT)).addAll(REST.map(n => new Request(here(n), { cache: "no-cache" })));
  await self.skipWaiting();
})()));
self.addEventListener("activate", e => e.waitUntil(self.clients.claim()));

self.addEventListener("fetch", e => {
  const url = new URL(e.request.url), name = [PAGE, ...REST].find(n => url.origin + url.pathname === here(n));
  if (!name || e.request.method !== "GET") return;
  if (name !== PAGE) { e.respondWith(caches.match(here(name)).then(a => a || fetch(e.request))); return; }
  // The newest page if it comes within 3 seconds, otherwise the kept one. A slow one is still
  // kept when it arrives, for next time.
  const fresh = newest();
  e.waitUntil(fresh.catch(() => {}));
  e.respondWith((async () => {
    const kept = await caches.match(here(PAGE));
    if (!kept) return fresh.catch(() => fetch(e.request));
    return Promise.race([fresh, new Promise(done => setTimeout(done, 3000, kept))]).catch(() => kept);
  })());
});
