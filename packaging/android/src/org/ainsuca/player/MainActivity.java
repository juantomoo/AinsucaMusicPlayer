package org.ainsuca.player;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.content.ContentResolver;
import android.content.Intent;
import android.content.SharedPreferences;
import android.database.Cursor;
import android.graphics.Color;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.ParcelFileDescriptor;
import android.provider.DocumentsContract;
import android.view.Window;
import android.view.WindowManager;
import android.webkit.JavascriptInterface;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.FileInputStream;
import java.io.InputStream;
import java.net.URLEncoder;
import java.util.HashMap;
import java.util.Locale;
import java.util.Map;

public class MainActivity extends Activity {
    private static final int FILE_CHOOSER_REQUEST = 1001;
    private static final int FOLDER_PICKER_REQUEST = 1002;
    private static final String PREFS_NAME = "ainsuca_prefs";
    private static final String KEY_FOLDERS = "selected_folders_json";
    private static final String LOCAL_HOST = "ainsuca-local.invalid";

    private WebView webView;
    private ValueCallback<Uri[]> filePathCallback;

    @SuppressLint("SetJavaScriptEnabled")
    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);

        Window w = getWindow();
        w.setStatusBarColor(Color.parseColor("#0A0907"));
        w.setNavigationBarColor(Color.parseColor("#0A0907"));
        w.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);

        webView = new WebView(this);
        webView.setBackgroundColor(Color.parseColor("#0A0907"));
        WebSettings settings = webView.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setDatabaseEnabled(true);
        settings.setAllowFileAccess(true);
        settings.setAllowContentAccess(true);
        settings.setMediaPlaybackRequiresUserGesture(false);
        settings.setAllowUniversalAccessFromFileURLs(true);
        settings.setAllowFileAccessFromFileURLs(true);
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.LOLLIPOP) {
            settings.setMixedContentMode(WebSettings.MIXED_CONTENT_ALWAYS_ALLOW);
        }

        webView.addJavascriptInterface(new AndroidBridge(), "AinsucaAndroid");

        webView.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                return false;
            }

            @Override
            public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest request) {
                Uri uri = request.getUrl();
                if (LOCAL_HOST.equals(uri.getHost()) && "/track".equals(uri.getPath())) {
                    return serveLocalDocumentAudio(uri, request.getRequestHeaders());
                }
                return super.shouldInterceptRequest(view, request);
            }
        });

        webView.setWebChromeClient(new WebChromeClient() {
            @Override
            public boolean onShowFileChooser(
                    WebView view,
                    ValueCallback<Uri[]> callback,
                    FileChooserParams params
            ) {
                if (filePathCallback != null) {
                    filePathCallback.onReceiveValue(null);
                }
                filePathCallback = callback;
                Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
                intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
                try {
                    startActivityForResult(intent, FOLDER_PICKER_REQUEST);
                } catch (Exception e) {
                    filePathCallback = null;
                    return false;
                }
                return true;
            }
        });

        setContentView(webView);
        webView.loadUrl("file:///android_asset/www/index.html");
    }

    private WebResourceResponse serveLocalDocumentAudio(Uri reqUri, Map<String, String> reqHeaders) {
        try {
            String docUriStr = reqUri.getQueryParameter("uri");
            if (docUriStr == null || docUriStr.isEmpty()) {
                return null;
            }
            Uri docUri = Uri.parse(docUriStr);
            ContentResolver cr = getContentResolver();
            String mime = cr.getType(docUri);
            if (mime == null || mime.isEmpty()) {
                mime = guessAudioMime(docUriStr);
            }
            ParcelFileDescriptor pfd = cr.openFileDescriptor(docUri, "r");
            if (pfd == null) {
                return null;
            }
            long totalLen = pfd.getStatSize();
            String range = null;
            if (reqHeaders != null) {
                for (Map.Entry<String, String> e : reqHeaders.entrySet()) {
                    if ("range".equalsIgnoreCase(e.getKey())) {
                        range = e.getValue();
                        break;
                    }
                }
            }
            FileInputStream fis = new FileInputStream(pfd.getFileDescriptor());
            Map<String, String> headers = new HashMap<>();
            headers.put("Accept-Ranges", "bytes");
            headers.put("Access-Control-Allow-Origin", "*");

            if (range != null && range.startsWith("bytes=") && totalLen > 0) {
                String spec = range.substring(6).trim();
                String[] parts = spec.split("-", 2);
                long start = parts[0].isEmpty() ? 0 : Long.parseLong(parts[0]);
                long end = (parts.length > 1 && !parts[1].isEmpty())
                        ? Math.min(Long.parseLong(parts[1]), totalLen - 1)
                        : (totalLen - 1);
                if (start < 0 || start >= totalLen || end < start) {
                    fis.close();
                    pfd.close();
                    return new WebResourceResponse(mime, null, 416, "Range Not Satisfiable", headers, null);
                }
                long skip = fis.skip(start);
                if (skip < start) {
                    // Fallback si skip parcial
                    long rem = start - skip;
                    byte[] buf = new byte[4096];
                    while (rem > 0) {
                        int r = fis.read(buf, 0, (int) Math.min(buf.length, rem));
                        if (r <= 0) break;
                        rem -= r;
                    }
                }
                long contentLen = (end - start) + 1;
                headers.put("Content-Range", "bytes " + start + "-" + end + "/" + totalLen);
                headers.put("Content-Length", String.valueOf(contentLen));
                InputStream wrapped = new BoundedInputStream(fis, pfd, contentLen);
                return new WebResourceResponse(mime, null, 206, "Partial Content", headers, wrapped);
            }
            if (totalLen > 0) {
                headers.put("Content-Length", String.valueOf(totalLen));
            }
            InputStream wrapped = new BoundedInputStream(fis, pfd, totalLen > 0 ? totalLen : Long.MAX_VALUE);
            return new WebResourceResponse(mime, null, 200, "OK", headers, wrapped);
        } catch (Exception e) {
            return null;
        }
    }

    private static class BoundedInputStream extends InputStream {
        private final FileInputStream inner;
        private final ParcelFileDescriptor pfd;
        private long remaining;

        BoundedInputStream(FileInputStream inner, ParcelFileDescriptor pfd, long remaining) {
            this.inner = inner;
            this.pfd = pfd;
            this.remaining = remaining;
        }

        @Override
        public int read() throws java.io.IOException {
            if (remaining <= 0) return -1;
            int b = inner.read();
            if (b >= 0) remaining--;
            return b;
        }

        @Override
        public int read(byte[] b, int off, int len) throws java.io.IOException {
            if (remaining <= 0) return -1;
            int n = inner.read(b, off, (int) Math.min(len, remaining));
            if (n > 0) remaining -= n;
            return n;
        }

        @Override
        public void close() throws java.io.IOException {
            try {
                inner.close();
            } finally {
                pfd.close();
            }
        }
    }

    private SharedPreferences prefs() {
        return getSharedPreferences(PREFS_NAME, MODE_PRIVATE);
    }

    private JSONArray loadFoldersArray() {
        String raw = prefs().getString(KEY_FOLDERS, "[]");
        try {
            return new JSONArray(raw);
        } catch (Exception e) {
            return new JSONArray();
        }
    }

    private void saveFoldersArray(JSONArray arr) {
        prefs().edit().putString(KEY_FOLDERS, arr.toString()).apply();
    }

    private static String folderDisplayName(Uri treeUri) {
        try {
            String docId = DocumentsContract.getTreeDocumentId(treeUri);
            if (docId != null && !docId.isEmpty()) {
                int colon = docId.indexOf(':');
                String tail = colon >= 0 ? docId.substring(colon + 1) : docId;
                return tail.isEmpty() ? docId : tail;
            }
        } catch (Exception ignored) { }
        return treeUri.getLastPathSegment() != null ? treeUri.getLastPathSegment() : treeUri.toString();
    }

    private static boolean isAudioFile(String name, String mime) {
        if (mime != null && mime.toLowerCase(Locale.ROOT).startsWith("audio/")) {
            return true;
        }
        String low = name == null ? "" : name.toLowerCase(Locale.ROOT);
        return low.endsWith(".mp3") || low.endsWith(".flac") || low.endsWith(".ogg")
                || low.endsWith(".opus") || low.endsWith(".m4a") || low.endsWith(".aac")
                || low.endsWith(".wav") || low.endsWith(".alac") || low.endsWith(".aiff");
    }

    private static String guessAudioMime(String name) {
        String low = name.toLowerCase(Locale.ROOT);
        if (low.endsWith(".flac")) return "audio/flac";
        if (low.endsWith(".ogg")) return "audio/ogg";
        if (low.endsWith(".opus")) return "audio/opus";
        if (low.endsWith(".m4a") || low.endsWith(".aac")) return "audio/mp4";
        if (low.endsWith(".wav")) return "audio/wav";
        return "audio/mpeg";
    }

    private void scanTreeRecursive(Uri treeUri, String parentDocId, String folderLabel, JSONArray out, int depth) {
        if (depth > 8 || out.length() >= 4000) return;
        ContentResolver cr = getContentResolver();
        Uri childrenUri = DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, parentDocId);
        String[] proj = new String[] {
                DocumentsContract.Document.COLUMN_DOCUMENT_ID,
                DocumentsContract.Document.COLUMN_DISPLAY_NAME,
                DocumentsContract.Document.COLUMN_MIME_TYPE
        };
        Cursor cursor = null;
        try {
            cursor = cr.query(childrenUri, proj, null, null, null);
            if (cursor == null) return;
            while (cursor.moveToNext() && out.length() < 4000) {
                String docId = cursor.getString(0);
                String name = cursor.getString(1);
                String mime = cursor.getString(2);
                if (DocumentsContract.Document.MIME_TYPE_DIR.equals(mime)) {
                    scanTreeRecursive(treeUri, docId, name, out, depth + 1);
                } else if (isAudioFile(name, mime)) {
                    Uri docUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, docId);
                    String base = name.replaceAll("\\.[^.]+$", "");
                    String artist = folderLabel;
                    String title = base;
                    int dash = base.indexOf(" - ");
                    if (dash > 0 && dash + 3 < base.length()) {
                        artist = base.substring(0, dash).trim();
                        title = base.substring(dash + 3).trim();
                    }
                    String proxyUrl = "https://" + LOCAL_HOST + "/track?uri=" + URLEncoder.encode(docUri.toString(), "UTF-8");
                    JSONObject item = new JSONObject();
                    item.put("title", title);
                    item.put("artist", artist);
                    item.put("album", folderLabel);
                    item.put("url", proxyUrl);
                    item.put("folderUri", treeUri.toString());
                    item.put("isLocal", true);
                    item.put("isLive", false);
                    out.put(item);
                }
            }
        } catch (Exception ignored) {
        } finally {
            if (cursor != null) cursor.close();
        }
    }

    private class AndroidBridge {
        @JavascriptInterface
        public void pickFolder() {
            runOnUiThread(() -> {
                Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
                intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
                try {
                    startActivityForResult(intent, FOLDER_PICKER_REQUEST);
                } catch (Exception ignored) { }
            });
        }

        @JavascriptInterface
        public String getFolders() {
            return loadFoldersArray().toString();
        }

        @JavascriptInterface
        public String removeFolder(String uriStr) {
            JSONArray cur = loadFoldersArray();
            JSONArray next = new JSONArray();
            for (int i = 0; i < cur.length(); i++) {
                JSONObject o = cur.optJSONObject(i);
                if (o != null && !uriStr.equals(o.optString("uri"))) {
                    next.put(o);
                }
            }
            saveFoldersArray(next);
            try {
                getContentResolver().releasePersistableUriPermission(
                        Uri.parse(uriStr),
                        Intent.FLAG_GRANT_READ_URI_PERMISSION
                );
            } catch (Exception ignored) { }
            return next.toString();
        }

        @JavascriptInterface
        public String scanFolders() {
            JSONArray folders = loadFoldersArray();
            JSONArray tracks = new JSONArray();
            for (int i = 0; i < folders.length(); i++) {
                JSONObject f = folders.optJSONObject(i);
                if (f == null) continue;
                String uriStr = f.optString("uri");
                String label = f.optString("name", "Carpeta");
                try {
                    Uri treeUri = Uri.parse(uriStr);
                    String rootDocId = DocumentsContract.getTreeDocumentId(treeUri);
                    scanTreeRecursive(treeUri, rootDocId, label, tracks, 0);
                } catch (Exception ignored) { }
            }
            return tracks.toString();
        }
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        if (requestCode == FOLDER_PICKER_REQUEST) {
            if (filePathCallback != null) {
                filePathCallback.onReceiveValue(null);
                filePathCallback = null;
            }
            if (resultCode == RESULT_OK && data != null && data.getData() != null) {
                Uri treeUri = data.getData();
                int flags = data.getFlags() & (Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
                try {
                    getContentResolver().takePersistableUriPermission(treeUri, Intent.FLAG_GRANT_READ_URI_PERMISSION);
                } catch (Exception ignored) {
                    try {
                        getContentResolver().takePersistableUriPermission(treeUri, flags);
                    } catch (Exception ignored2) { }
                }
                String uriStr = treeUri.toString();
                JSONArray arr = loadFoldersArray();
                boolean exists = false;
                for (int i = 0; i < arr.length(); i++) {
                    JSONObject o = arr.optJSONObject(i);
                    if (o != null && uriStr.equals(o.optString("uri"))) {
                        exists = true;
                        break;
                    }
                }
                if (!exists) {
                    try {
                        JSONObject entry = new JSONObject();
                        entry.put("uri", uriStr);
                        entry.put("name", folderDisplayName(treeUri));
                        arr.put(entry);
                        saveFoldersArray(arr);
                    } catch (Exception ignored) { }
                }
                if (webView != null) {
                    webView.post(() -> webView.evaluateJavascript("window.onAinsucaFoldersChanged && window.onAinsucaFoldersChanged();", null));
                }
            }
            return;
        }
        if (requestCode == FILE_CHOOSER_REQUEST && filePathCallback != null) {
            filePathCallback.onReceiveValue(null);
            filePathCallback = null;
            return;
        }
        super.onActivityResult(requestCode, resultCode, data);
    }

    @Override
    public void onBackPressed() {
        if (webView != null && webView.canGoBack()) {
            webView.goBack();
        } else {
            super.onBackPressed();
        }
    }

    @Override
    protected void onDestroy() {
        if (webView != null) {
            webView.destroy();
            webView = null;
        }
        super.onDestroy();
    }
}
