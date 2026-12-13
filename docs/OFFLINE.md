# Offline audio backups

This mode stores local copies of authorized recordings on the Request server. It runs without network access or Audiobookshelf. It does not fetch library loans, synchronize external returns, publish audio to the browser or import temporary files into the permanent library.

## Set up on Arcane / rootless Podman

1. Preserve the existing Compose project and persistent Request data volume. Back up the stopped SQLite database before upgrading. Keep the server clock synchronized. Reserve space for the recordings under the data volume. Use a separate physical disk from the originals if you want protection against drive failure.
2. Create two separate private host directories outside the repository, the app data directory and any acquisition or library mounts. The input contains completed recordings. Only trusted operators should write approval records. Give the mapped container UID 10001 read and directory traversal permissions on both. Files created by the helper are private by default. Check ACLs and SELinux permissions on Bazzite.
3. Set these values in the private stack environment, substituting actual paths. The LAN queue flag enables the read-only dashboard for everyone who can reach the service. The backup worker runs independently of that flag.

```dotenv
HOST_OFFLINE_INBOX=/srv/request-offline/input
HOST_OFFLINE_INDEX=/srv/request-offline/approvals
REQUEST_ENABLE_LAN_QUEUE=true
```

4. Merge [the overlay](../deploy/offline.compose.yaml) with your existing service in Arcane or run the following from the existing Compose project. Keep any other overlays you already use and retain your existing network bindings.

```sh
podman compose -f compose.yaml -f deploy/offline.compose.yaml up -d --build
```

The overlay sets REQUEST_ENABLE_OFFLINE=true (default false) and read-only mounts REQUEST_OFFLINE_INBOX=/offline-input and REQUEST_OFFLINE_INDEX=/offline-approvals. For a native Linux deployment set these three variables directly using absolute, distinct, canonical paths. Install FFprobe. Keep REQUEST_DATA_DIR persistent and run one instance.

## Approve a recording

Use Python 3.11 or newer from the checkout on the host. The examples assume the two host variables are exported in your shell. Replace the sample key, label, filenames and rights statement. Use the actual LibriVox recording key or Open Library work key. Choose exactly one of --owned or --expires. Do not use the permanent acquisition index for loans.

```sh
python3 tools/approve_audio.py "$HOST_OFFLINE_INBOX" librivox:42 "Personal copy" \
  "Personal copy.m4b" --rights "Authorized permanent copy" \
  --offline-index "$HOST_OFFLINE_INDEX" --owned

python3 tools/approve_audio.py "$HOST_OFFLINE_INBOX" /works/OL42W "Temporary copy" \
  --parts "Temporary copy" --expected-parts 12 --rights "Permission for temporary local copy" \
  --offline-index "$HOST_OFFLINE_INDEX" --expires "$LOAN_DUE"
```

Set LOAN_DUE to the actual future deadline with UTC offset, such as `2030-01-15T14:00:00-05:00`. For numbered MP3 folders use consecutive numbers starting at 1. Otherwise list the files in playback order. Supported formats are mp3, m4b, m4a, flac, ogg and opus. The helper writes a small JSON record containing hashes and relative paths, never audio. The server checks approvals about every ten seconds. Identical approvals are deduplicated. The deadline is recorded once in SQLite. Editing or removing a JSON file does not modify or revoke an existing record. Only approve a loan where keeping a copy until the supplied deadline is permitted.

## Check and recover

Open **Settings → Offline backups**. The list shows verified bytes, latest check, status and local deadline. The dashboard is visible to the trusted LAN, so the titles and deadlines are shared. Under **Locate on server**, the prefix identifies numbered files inside REQUEST_DATA_DIR/offline (normally /data/offline in the container). Copy verified owned tracks in numeric order to a separate restore destination. Never add unrelated files to this app-private folder. The app reserves every generated filename, including .partial files.

New copies are staged, checked against the approved byte count and SHA-256, inspected with FFprobe, then published without overwriting another file. Verification repeats about daily, with five-minute retries for failures. Existing corrupt copies are flagged and preserved for investigation. After confirming the original matches the original approval, move the damaged owned copy outside the store while Request is stopped. With inputs enabled the next due check can recreate missing tracks. A failed check does not certify any part of that recording.

Expiry runs every five seconds and at startup, even after disabling new backups. An offline server cannot delete anything until it starts again. Cleanup removes managed temporary tracks and partial files, retains status records and retries blocked cleanup. It does not delete source files, external copies, filesystem snapshots or backups elsewhere. Exclude temporary audio from snapshots and replication. Normal filesystem removal is not secure erasure. Do not remove the database or detach its data volume independently of the audio.

## Verification

Run `cargo build --locked`, then `python3 tests/offline_smoke.py`. The test uses disposable storage, a generated audio fixture and a loopback server. It checks approval validation, duplicate suppression, content integrity, running and startup expiry, disabled imports, partial cleanup, symlink handling and preservation of original files.
