// Never cache library data, queue responses or a previous version of the app.
self.addEventListener("fetch", event => {
  if (event.request.mode !== "navigate" || new URL(event.request.url).pathname !== "/") return;
  event.respondWith(fetch(event.request).catch(() => new Response(
    '<!doctype html><meta name="viewport" content="width=device-width"><title>Request</title><body style="margin:10%;background:#f6f1e6;color:#22251d"><h1>Request is offline</h1><p>Connect to your home network or VPN to reach your library.</p><a href="/">Try again</a>',
    {headers:{"Content-Type":"text/html;charset=utf-8"}}
  )));
});
self.addEventListener("notificationclick", event => {
  event.notification.close();
  event.waitUntil(self.clients.matchAll({type:"window",includeUncontrolled:true}).then(windows => {
    const app = windows.find(c => new URL(c.url).pathname === "/");
    if (!app) return self.clients.openWindow("/?view=downloads");
    app.postMessage("downloads");
    return app.focus();
  }));
});
