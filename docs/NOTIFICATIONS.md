# Notifications

A phone or computer can be told the moment a movie or season is ready, even with Request closed. No account, app store or outside service is needed. Request talks straight to the push service built into the browser.

## Turn it on

1. Open Request at its **https** address. Browsers don't allow notifications on a plain `http://` address, so [sign-in with Pocket ID](POCKET-ID.md) must be set up first.
2. On an iPhone or iPad, tap Share → **Add to Home Screen**, then open Request from there.
3. In **Settings → Notifications**, tap **Turn on notifications**, then **Send a test**.

Each device chooses for itself: only what was asked for there, or everything in the house. Audiobook alerts go to every device.

## What arrives

- **Ready:** the title, year or episode count, and quality. Android and desktop browsers also show the artwork and a **Play now** button that opens Jellyfin. Apple devices show the text only.
- **Needs a hand:** something stopped the request, with the reason.
- **Is back** or **is gone for now:** TorBox had deleted a title's file. See [Why titles vanish](KEEPING.md#why-titles-vanish).
- **Is not working:** TorBox, Jellyfin, its folders, Prowlarr or TMDB hasn't worked for 30 minutes, with the reason. Another message follows once it works again. It goes to devices that want everything in the house, or to all of them when none does.
- **Finished with…?** a movie or season Request added has been watched. See [Done watching](TV-SEASONS.md#request-asks-when-youve-finished).

Tapping it opens that title in Request. Nothing is sent to someone who is watching it finish on the page.

## Requests finish by themselves

Once a copy is on its way, Request checks it on the server when the page has been closed for about 20 seconds. That is every 10 seconds at first, then once a minute. It picks another copy by itself only when a [download got stuck](PATIENCE.md). It gives up after 12 hours, or 48 for a download that is still getting somewhere.

## Privacy

- The message is encrypted for that one device (RFC 8291). Apple, Google, Mozilla or Microsoft carry it but cannot read it.
- Only those four push services are ever contacted, over HTTPS. The container needs outgoing access to them.
- The signing key is created once and kept in Request's database. Restoring an older database than the subscriptions means turning notifications on again.
- Device addresses are never shown or logged. A device that stops accepting messages is forgotten.

No settings are needed. `REQUEST_ALARM_SECONDS` changes how often the services are checked (default 600). Under 60 it also shortens the 30 minutes, which is meant for tests. `REQUEST_PUSH_FIXTURE` is for tests only and is ignored unless sign-in is off on a loopback address.

## Verify

After both builds, run `python3 tests/push_smoke.py`. It decrypts what a phone would receive and shows one in Chromium. Delivery through Apple's or Google's real service is still a manual check.
