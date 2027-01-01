package org.northcoded.requesttv;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.content.pm.Signature;
import android.net.Uri;
import android.os.Bundle;
import android.provider.Settings;
import android.view.KeyEvent;
import android.view.WindowManager;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.EditText;
import android.widget.Toast;
import org.json.JSONObject;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URI;
import java.net.URL;
import java.security.MessageDigest;
import java.util.Arrays;
import java.util.concurrent.Executors;
import java.util.concurrent.ExecutorService;

public final class MainActivity extends Activity {
    private static final String RELEASE = "/apps/fire-tv/";
    private static final long LIMIT = 64L * 1024 * 1024;
    private final ExecutorService worker = Executors.newSingleThreadExecutor();
    private WebView web;
    private String server;
    private boolean checking, failed, clearHistoryOnLoad;
    private long lastCheck;

    @Override public void onCreate(Bundle saved) {
        super.onCreate(saved);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        web = new WebView(this);
        web.getSettings().setJavaScriptEnabled(true);
        web.getSettings().setDomStorageEnabled(true);
        web.getSettings().setAllowFileAccess(false);
        web.getSettings().setAllowContentAccess(false);
        web.getSettings().setUserAgentString(web.getSettings().getUserAgentString() + " RequestTV/1");
        web.setWebChromeClient(new WebChromeClient());
        web.setWebViewClient(new WebViewClient() {
            @Override public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                if (!request.isForMainFrame()) return false;
                Uri uri = request.getUrl();
                if (sameOrigin(uri)) return false;
                if (request.hasGesture() && ("http".equals(uri.getScheme()) || "https".equals(uri.getScheme()))) {
                    try { startActivity(new Intent(Intent.ACTION_VIEW, uri)); }
                    catch (RuntimeException e) { notice("No compatible app found for this link."); }
                }
                return true;
            }
            @Override public void onPageFinished(WebView view, String url) {
                if (clearHistoryOnLoad && sameOrigin(Uri.parse(url))) {
                    clearHistoryOnLoad = false;
                    view.clearHistory();
                }
            }
            @Override public void onReceivedError(WebView view, WebResourceRequest request, WebResourceError error) {
                if (request.isForMainFrame() && !failed) {
                    failed = true;
                    new AlertDialog.Builder(MainActivity.this).setTitle("Request is offline")
                        .setMessage("Check that your server and TV are on the same network.")
                        .setPositiveButton("Retry", (d,w) -> open())
                        .setNeutralButton("Change server", (d,w) -> configure())
                        .setNegativeButton("Close", null).show();
                }
            }
        });
        web.setFocusable(true);
        web.setFocusableInTouchMode(true);
        setContentView(web);
        server = getPreferences(MODE_PRIVATE).getString("server", "");
        if (server.isEmpty()) configure(); else open();
    }

    private static String origin(String input) throws Exception {
        String value = input.trim();
        if (!value.contains("://")) value = "http://" + value;
        URI u = new URI(value);
        if (!("http".equalsIgnoreCase(u.getScheme()) || "https".equalsIgnoreCase(u.getScheme()))
            || u.getHost() == null || u.getRawUserInfo() != null || u.getRawQuery() != null
            || u.getRawFragment() != null || !(u.getPath().isEmpty() || "/".equals(u.getPath()))
            || u.getPort() > 65535 || u.getPort() == 0) throw new IllegalArgumentException("Enter a server origin");
        return new URI(u.getScheme().toLowerCase(java.util.Locale.ROOT), null, u.getHost(), u.getPort(), null, null, null).toString();
    }
    private boolean sameOrigin(Uri uri) {
        try {
            URI a = new URI(server), b = new URI(uri.toString());
            return a.getHost().equalsIgnoreCase(b.getHost()) && a.getScheme().equalsIgnoreCase(b.getScheme())
                && port(a) == port(b) && b.getRawUserInfo() == null;
        } catch (Exception e) { return false; }
    }
    private static int port(URI uri) {
        return uri.getPort() >= 0 ? uri.getPort() : ("https".equalsIgnoreCase(uri.getScheme()) ? 443 : 80);
    }
    private void configure() {
        EditText input = new EditText(this);
        input.setSingleLine(true);
        input.setHint("http://server:8787");
        input.setText(server);
        AlertDialog dialog = new AlertDialog.Builder(this).setTitle("Connect to Request")
            .setMessage("Enter the address of your own Request server on your trusted home network.")
            .setView(input).setPositiveButton("Connect", null).setNegativeButton("Cancel", null).create();
        dialog.setOnShowListener(d -> dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v -> {
            try {
                String next = origin(input.getText().toString());
                if (!server.equals(next)) { web.stopLoading(); clearHistoryOnLoad = true; lastCheck = 0; }
                server = next;
                getPreferences(MODE_PRIVATE).edit().putString("server", server).apply();
                dialog.dismiss(); open();
            } catch (Exception e) { input.setError("Use an address like http://server:8787"); }
        }));
        dialog.show();
    }
    private void open() {
        failed = false;
        web.loadUrl(server + "/");
        web.requestFocus();
        maybeCheck();
    }
    @Override protected void onResume() { super.onResume(); maybeCheck(); }
    private void maybeCheck() {
        if (server != null && !server.isEmpty() && System.currentTimeMillis() - lastCheck > 6L*60*60*1000) check(false);
    }
    private void notice(String s) { Toast.makeText(this, s, Toast.LENGTH_LONG).show(); }
    private void menu() {
        new AlertDialog.Builder(this).setTitle("Request TV")
            .setItems(new String[]{"Reload Request", "Check for updates", "Change server", "Close Request"}, (d,w) -> {
                switch (w) {
                    case 0: open(); break;
                    case 1: check(true); break;
                    case 2: configure(); break;
                    default: finish();
                }
            }).show();
    }
    @Override public boolean dispatchKeyEvent(KeyEvent event) {
        if (event.getKeyCode() == KeyEvent.KEYCODE_MENU) {
            if (event.getAction() == KeyEvent.ACTION_UP) menu();
            return true;
        }
        return super.dispatchKeyEvent(event);
    }
    @Override public void onBackPressed() { if (web.canGoBack() && sameOrigin(Uri.parse(web.getUrl()))) web.goBack(); else menu(); }

    private HttpURLConnection connection(String url) throws Exception {
        HttpURLConnection c = (HttpURLConnection)new URL(url).openConnection();
        c.setInstanceFollowRedirects(false);
        c.setConnectTimeout(5000); c.setReadTimeout(12000);
        c.setUseCaches(false);
        return c;
    }
    private JSONObject manifest(String base) throws Exception {
        HttpURLConnection c = connection(base + RELEASE + "version.json");
        try {
            if (c.getResponseCode() != 200) throw new IllegalStateException("No update manifest");
            try (InputStream in = c.getInputStream(); ByteArrayOutputStream out = new ByteArrayOutputStream()) {
                byte[] b = new byte[1024]; int n;
                while ((n=in.read(b)) != -1) {
                    if (out.size()+n > 8192) throw new IllegalStateException("Manifest too big");
                    out.write(b,0,n);
                }
                return new JSONObject(out.toString("UTF-8"));
            }
        } finally { c.disconnect(); }
    }
    private void check(boolean manual) {
        if (checking) return;
        checking = true; lastCheck = System.currentTimeMillis();
        String base = server;
        worker.execute(() -> {
            try {
                JSONObject m = manifest(base);
                long version = m.getLong("versionCode");
                long current = getPackageManager().getPackageInfo(getPackageName(),0).getLongVersionCode();
                String digest = m.getString("sha256");
                long size = m.getLong("size");
                if (!digest.matches("[a-f0-9]{64}") || size <= 0 || size > LIMIT)
                    throw new IllegalStateException("Invalid update manifest");
                runOnUiThread(() -> {
                    checking = false;
                    if (isFinishing() || !base.equals(server)) return;
                    if (version <= current) { if (manual) notice("Request TV is up to date."); return; }
                    new AlertDialog.Builder(this).setTitle("Request TV update available")
                        .setMessage("Download the verified update? Fire OS will ask you to approve installation.")
                        .setPositiveButton("Download", (d,w) -> download(base,version,digest,size))
                        .setNegativeButton("Later", null).show();
                });
            } catch (Exception e) { runOnUiThread(() -> { checking=false; if (manual) notice("No update information available."); }); }
        });
    }
    private void download(String base, long version, String digest, long size) {
        if (checking) return;
        checking=true; notice("Downloading Request TV update…");
        worker.execute(() -> {
            File temp = new File(getCacheDir(), "request.tmp.apk");
            try {
                HttpURLConnection c = connection(base + RELEASE + "request.apk");
                MessageDigest sha = MessageDigest.getInstance("SHA-256");
                long total=0;
                try {
                    if (c.getResponseCode()!=200) throw new IllegalStateException("Download failed");
                    try (InputStream in=c.getInputStream(); FileOutputStream out=new FileOutputStream(temp)) {
                        byte[] b=new byte[32768]; int n;
                        while ((n=in.read(b))!=-1) {
                            total+=n; if (total>size) throw new IllegalStateException("APK larger than expected");
                            sha.update(b,0,n); out.write(b,0,n);
                        }
                    }
                } finally { c.disconnect(); }
                StringBuilder hex=new StringBuilder();
                for (byte b:sha.digest()) hex.append(String.format(java.util.Locale.ROOT,"%02x",b&255));
                if (total != size || !hex.toString().equals(digest)) throw new SecurityException("Checksum mismatch");
                PackageManager pm=getPackageManager();
                PackageInfo installed=pm.getPackageInfo(getPackageName(),PackageManager.GET_SIGNING_CERTIFICATES);
                PackageInfo archive=pm.getPackageArchiveInfo(temp.getAbsolutePath(),PackageManager.GET_SIGNING_CERTIFICATES);
                if (archive==null || archive.signingInfo==null || installed.signingInfo==null
                    || !getPackageName().equals(archive.packageName) || archive.getLongVersionCode()!=version
                    || version<=installed.getLongVersionCode()
                    || !sameSigners(installed.signingInfo.getApkContentsSigners(),archive.signingInfo.getApkContentsSigners()))
                    throw new SecurityException("Package signature or version mismatch");
                File target=new File(getCacheDir(),"request.apk");
                if (!temp.renameTo(target)) throw new IllegalStateException("Cannot stage APK");
                runOnUiThread(() -> { checking=false; if (!isFinishing() && base.equals(server)) install(); });
            } catch (Exception e) {
                temp.delete();
                runOnUiThread(() -> { checking=false; notice("Update could not be verified or downloaded."); });
            }
        });
    }
    private static boolean sameSigners(Signature[] a, Signature[] b) {
        return a.length>0 && a.length==b.length && Arrays.asList(a).containsAll(Arrays.asList(b));
    }
    private void install() {
        if (!getPackageManager().canRequestPackageInstalls()) {
            new AlertDialog.Builder(this).setTitle("Allow app updates")
                .setMessage("Allow Request to install its own updates in Fire OS settings, then return and check again.")
                .setPositiveButton("Open settings", (d,w) -> {
                    try { startActivity(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,Uri.parse("package:"+getPackageName()))); }
                    catch (RuntimeException e) { notice("Use Fire OS developer options to allow installs."); }
                }).setNegativeButton("Later",null).show();
            return;
        }
        Uri uri=Uri.parse("content://"+getPackageName()+".update/request.apk");
        Intent intent=new Intent(Intent.ACTION_VIEW).setDataAndType(uri,"application/vnd.android.package-archive")
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        try { startActivity(intent); } catch (RuntimeException e) { notice("Fire OS could not open the installer."); }
    }
    @Override protected void onDestroy() { worker.shutdownNow(); web.destroy(); super.onDestroy(); }
}
