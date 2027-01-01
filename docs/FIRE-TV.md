# Request on Fire TV (foundation)

Request TV is an Android launcher and browser shell for the existing Request app.
It does not replace Jellyfin or Audiobookshelf. Native playback, voice search,
full remote-only coverage and hardware validation are follow-up work (#106).
The first target is Android API 28 (Fire OS 7 or newer Android-based Fire OS);
the actual TCL model and Fire OS version still need checking.

## Install on the home network

Open `http://<Request LAN host>:8787/apps/fire-tv/` on your computer or
supported Fire TV downloader. This route is separate from `/tv/<show>`.
It uses the same Request access gate as other static assets. The APK is
available only in a signed release image; the page says when it is missing.

Allow unknown-app installs for your chosen downloader in Fire OS settings.
Download the APK (or use `adb install request.apk` from a trusted computer),
open Request in the app launcher, and enter the actual LAN origin in the setup
dialog. Do not expose Request to the internet or disable its existing auth
checks. This version is intended for the configured trusted LAN mode; redirect-
based Pocket ID sign-in in a WebView is not supported yet.

The D-pad moves focus between visible semantic controls, centre selects,
Back follows browser history, and Menu opens the native app settings. Input
fields use Fire OS's keyboard. Some nested controls, complex carousels and
playback experiences will need real-device testing. External HTTP(S) links
opened by the user are handed to a compatible installed app when available.

## Build and signing

CI builds/lints a debug APK and tests directional ranking. The Android
project requires Java 17, Gradle 8.9 and Android SDK 35/build tools 35.0.0.
Locally: `cd apps/android-tv && gradle :app:assembleDebug :app:lintDebug`.
A debug APK is only for development (it cannot update a release-signed
installation); use `adb install -r app/build/outputs/apk/debug/app-debug.apk`.

For signed release builds, create and securely back up a dedicated release
keystore. Configure GitHub Actions repository secrets:

- `REQUEST_TV_KEYSTORE_B64`: base64 of the keystore file.
- `REQUEST_TV_STORE_PASSWORD`: store password.
- `REQUEST_TV_KEY_ALIAS`: signing alias.
- `REQUEST_TV_KEY_PASSWORD`: key password.

Keep the key and its passwords private and keep the same key for all releases.
No secret is needed for pull request debug builds. On main, when these secrets
are configured, CI signs and verifies the APK, publishes the manifest and APK
into the Request image's static directory, and retains an Actions artifact.
No unsigned/debug APK is included in production images. The workflow run
number is the Android version code; do not reset it.

The manifest contains the version code, byte length and SHA-256. The TV checks
at launch/resume (at most every six hours), and immediately on Menu → Check
for updates. Downloads are bounded and do not follow redirects. The updater
checks the package name, increasing version, SHA-256 and exact signing
certificate before opening the OS package installer. Fire OS requires user
approval and may require enabling unknown-app installation for Request.
Web interface changes come directly from the server when reloaded.

This project uses cleartext LAN HTTP for the explicitly entered trusted server;
HTTPS works with system-trusted certificates. It does not bypass TLS errors.
The first APK should come from a trusted server or verified release artifact.

## Acceptance (before claiming household-ready)

- CI produces debug APK and signed release with the configured key; install
  signed release from the LAN on the actual TCL.
- D-pad navigation through Home, Movies, TV, Audiobooks, search and settings;
  confirm visible focused item, centre select, back and on-screen keyboard.
- Disconnect server, retry, change origin and relaunch; preferences persist.
- Upgrade a signed APK with a higher code via Menu; confirm settings survive.
  Wrong-signature, checksum, wrong-package and downgrade updates must fail.
- Confirm movie/TV routes still work and desktop/mobile keyboard behaviour
  is unchanged. Check existing auth gates for the download routes.
- Test media handoff on TCL, then implement scoped native playback before
  calling Request a standalone TV playback application.
