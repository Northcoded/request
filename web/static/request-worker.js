// Never cache library data, queue responses or a previous version of the app.
self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", event => event.waitUntil(self.clients.claim()));
// Page loads are left to the browser. Passing them through here breaks signing in on Firefox.
self.addEventListener("push", event => {
  let m = {};
  try { m = event.data.json(); } catch { /* A push must always show something, or phones revoke it. */ }
  const art = u => typeof u === "string" && u.startsWith("https://image.tmdb.org/") ? u : undefined;
  const play = /^https?:\/\//.test(m.play || "") ? m.play : undefined;
  const show = self.registration.showNotification(m.title || "Request", {
    body: m.body || "Something changed. Tap to see.",
    icon: art(m.icon) || "/request-192.png",
    image: art(m.image),
    badge: "/request-badge.png",
    tag: m.tag || "request",
    renotify: true,
    vibrate: [60, 40, 60, 40, 160],
    timestamp: Date.now(),
    data: {url: typeof m.url === "string" && /^\/(?!\/)/.test(m.url) ? m.url : "/", play},
    actions: play ? [{action: "play", title: "Play now"}, {action: "open", title: "Details"}] : [],
  });
  const count = m.unread > 0 && self.navigator.setAppBadge ? self.navigator.setAppBadge(m.unread).catch(() => {}) : null;
  event.waitUntil(Promise.all([show, count]));
});
self.addEventListener("notificationclick", event => {
  event.notification.close();
  const {url = "/", play} = event.notification.data || {};
  if (event.action === "play" && play) return event.waitUntil(self.clients.openWindow(play));
  event.waitUntil(self.clients.matchAll({type:"window",includeUncontrolled:true}).then(windows => {
    const app = windows.find(c => !new URL(c.url).pathname.startsWith("/auth/"));
    if (!app) return self.clients.openWindow(url);
    app.postMessage({open: url});
    return app.focus();
  }));
});
