package org.ainsuca.player;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.database.Cursor;
import android.graphics.Color;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.media.MediaMetadata;
import android.media.MediaPlayer;
import android.media.audiofx.Equalizer;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.os.Handler;
import android.os.Looper;
import android.os.ParcelFileDescriptor;
import android.os.PowerManager;
import android.provider.DocumentsContract;
import android.provider.MediaStore;
import android.util.Log;
import android.view.Window;
import android.view.WindowManager;
import android.webkit.ConsoleMessage;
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

import java.io.BufferedReader;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.net.URLEncoder;
import java.nio.charset.StandardCharsets;
import java.util.HashSet;
import java.util.Set;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.util.HashMap;
import java.util.Locale;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.atomic.AtomicBoolean;

public class MainActivity extends Activity {
    private static final String TAG = "AinsucaAndroid";
    private static final int FILE_CHOOSER_REQUEST = 1001;
    private static final int FOLDER_PICKER_REQUEST = 1002;
    private static final String PREFS_NAME = "ainsuca_prefs";
    private static final String KEY_FOLDERS = "selected_folders_json";
    private static final String CACHE_FILE = "tracks_cache.json";
    private static final String LOCAL_HOST = "ainsuca-local.invalid";
    private static final String MUSICMP3_REFERER = "https://musicmp3.ru/";
    private static final String LISTEN_MP3_REFERER = "https://www.goldenmp3.ru/";
    private static final String LISTEN_MP3_UA =
            "Mozilla/5.0 (Windows NT 10.0; WOW64; rv:44.0) Gecko/20100101 Firefox/44.0";
    private static final String BROWSER_UA =
            "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";
    private static final int MAX_HTTP_BYTES = 4 * 1024 * 1024;
    private static final long MAX_DOWNLOAD_BYTES = 180L * 1024L * 1024L;
    private volatile String cachedScClientId = null;
    private final ConcurrentHashMap<Integer, AtomicBoolean> downloadCancelFlags = new ConcurrentHashMap<>();
    private final ExecutorService downloadExecutor = Executors.newFixedThreadPool(2);

    private WebView webView;
    private ValueCallback<Uri[]> filePathCallback;

    // Motor de audio nativo Android (elimina bug de silencio CORS/WebAudio en WebView)
    private final Handler mainHandler = new Handler(Looper.getMainLooper());
    private AudioManager audioManager;
    private AudioFocusRequest focusRequest;
    private MediaPlayer mediaPlayer;
    private Equalizer equalizer;
    private MediaSession mediaSession;
    private float currentVolume = 0.85f;
    private boolean currentMuted = false;
    private boolean currentIsLive = false;
    private boolean isPrepared = false;
    private int pendingSeekMs = 0;
    private String currentTitle = "";
    private String currentArtist = "";
    private String currentAlbum = "";
    private String currentArtworkUrl = "";
    private String currentSrc = "";
    private boolean notifPermissionAsked = false;
    private final float[] eqGainsDb = new float[10];
    private boolean webReady = false;
    private volatile boolean isScanning = false;

    private final Runnable progressTicker = new Runnable() {
        @Override
        public void run() {
            if (mediaPlayer != null && isPrepared) {
                emitNativeState(mediaPlayer.isPlaying() ? "playing" : "paused", null);
                if (mediaPlayer.isPlaying()) {
                    mainHandler.postDelayed(this, 450);
                }
            }
        }
    };

    private final AudioManager.OnAudioFocusChangeListener focusListener = focusChange -> {
        if (mediaPlayer == null || !isPrepared) return;
        if (focusChange == AudioManager.AUDIOFOCUS_LOSS || focusChange == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT) {
            if (mediaPlayer.isPlaying()) {
                mediaPlayer.pause();
                applyMediaSessionState(PlaybackState.STATE_PAUSED);
                syncForegroundService(false);
                emitNativeState("paused", null);
            }
        } else if (focusChange == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK) {
            float v = currentMuted ? 0f : currentVolume * 0.25f;
            mediaPlayer.setVolume(v, v);
        } else if (focusChange == AudioManager.AUDIOFOCUS_GAIN) {
            float v = currentMuted ? 0f : currentVolume;
            mediaPlayer.setVolume(v, v);
        }
    };

    @SuppressLint("SetJavaScriptEnabled")
    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);

        setVolumeControlStream(AudioManager.STREAM_MUSIC);
        audioManager = (AudioManager) getSystemService(Context.AUDIO_SERVICE);
        setupMediaSession();
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.KITKAT) {
            boolean debuggable = (getApplicationInfo().flags & android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE) != 0;
            WebView.setWebContentsDebuggingEnabled(debuggable);
        }

        Window w = getWindow();
        w.setStatusBarColor(Color.parseColor("#060605"));
        w.setNavigationBarColor(Color.parseColor("#060605"));
        w.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);

        webView = new WebView(this);
        webView.setBackgroundColor(Color.parseColor("#060605"));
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
            public void onPageFinished(WebView view, String url) {
                super.onPageFinished(view, url);
                webReady = true;
                handleLaunchIntent(getIntent());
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
            public boolean onConsoleMessage(ConsoleMessage cm) {
                Log.d("AinsucaWeb", cm.messageLevel() + ": " + cm.message() + " (" + cm.sourceId() + ":" + cm.lineNumber() + ")");
                return true;
            }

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

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        if (webReady) {
            handleLaunchIntent(intent);
        }
    }

    private void handleLaunchIntent(Intent intent) {
        if (intent == null) return;
        String tab = intent.getStringExtra("open_tab");
        if (tab != null && !tab.isEmpty()) {
            String safeTab = tab.replaceAll("[^a-z]", "");
            if (!safeTab.isEmpty() && webView != null) {
                webView.evaluateJavascript("window.ainsucaNavigate && window.ainsucaNavigate('" + safeTab + "');", null);
            }
            intent.removeExtra("open_tab");
        }
        String src = intent.getStringExtra("open_stream_source");
        if (src != null && !src.isEmpty()) {
            String safeSrc = src.replaceAll("[^a-z0-9]", "");
            if (!safeSrc.isEmpty() && webView != null) {
                webView.evaluateJavascript("window.ainsucaOpenStreamSource && window.ainsucaOpenStreamSource('" + safeSrc + "');", null);
            }
            intent.removeExtra("open_stream_source");
        }
        String action = intent.getAction();
        Uri data = intent.getData();
        if (Intent.ACTION_VIEW.equals(action) && data != null) {
            String scheme = data.getScheme();
            if ("http".equals(scheme) || "https".equals(scheme) || "content".equals(scheme)) {
                String name = intent.getStringExtra("title");
                if (name == null || name.isEmpty()) name = data.getLastPathSegment();
                if (name == null) name = "Audio";
                boolean isLive = intent.getBooleanExtra("is_live", false);
                String ref = intent.getStringExtra("referer");
                String ua = intent.getStringExtra("user_agent");
                emitNativeMeta(name, "Ainsuca", "", isLive, data.toString());
                startNativePlayback(data.toString(), name, "Ainsuca", "", isLive, 0, ref, ua);
            }
        }
    }

    private void emitNativeMeta(String title, String artist, String album, boolean isLive, String url) {
        if (webView == null) return;
        try {
            JSONObject obj = new JSONObject();
            obj.put("title", title);
            obj.put("artist", artist);
            obj.put("album", album);
            obj.put("isLive", isLive);
            obj.put("url", url);
            String js = "window.onAinsucaNativeMeta && window.onAinsucaNativeMeta(" + obj.toString() + ");";
            webView.post(() -> {
                if (webView != null) webView.evaluateJavascript(js, null);
            });
        } catch (Exception ignored) { }
    }

    private void setupMediaSession() {
        try {
            mediaSession = new MediaSession(this, "Ainsuca");
            mediaSession.setCallback(new MediaSession.Callback() {
                @Override
                public void onPlay() {
                    resumeNative();
                }

                @Override
                public void onPause() {
                    pauseNative();
                }

                @Override
                public void onStop() {
                    stopNative();
                }

                @Override
                public void onSeekTo(long posMs) {
                    seekNative(posMs);
                }

                @Override
                public void onSkipToNext() {
                    sendJsEvent("next");
                }

                @Override
                public void onSkipToPrevious() {
                    sendJsEvent("prev");
                }
            });
            mediaSession.setActive(true);
            AinsucaPlaybackService.attach(mediaSession.getSessionToken(), action -> {
                if (AinsucaPlaybackService.ACTION_PREV.equals(action)) {
                    sendJsEvent("prev");
                } else if (AinsucaPlaybackService.ACTION_NEXT.equals(action)) {
                    sendJsEvent("next");
                } else if (AinsucaPlaybackService.ACTION_TOGGLE.equals(action)) {
                    mainHandler.post(() -> {
                        if (mediaPlayer != null && isPrepared && mediaPlayer.isPlaying()) {
                            pauseNative();
                        } else {
                            resumeNative();
                        }
                    });
                } else if (AinsucaPlaybackService.ACTION_STOP.equals(action)) {
                    stopNative();
                }
            });
        } catch (Exception e) {
            Log.w(TAG, "No se pudo iniciar MediaSession: " + e.getMessage());
        }
    }

    private void maybeRequestNotificationPermission() {
        if (notifPermissionAsked || Build.VERSION.SDK_INT < 33) return;
        notifPermissionAsked = true;
        try {
            if (checkSelfPermission("android.permission.POST_NOTIFICATIONS")
                    != android.content.pm.PackageManager.PERMISSION_GRANTED) {
                requestPermissions(new String[]{"android.permission.POST_NOTIFICATIONS"}, 1003);
            }
        } catch (Exception ignored) { }
    }

    private void syncForegroundService(boolean playing) {
        AinsucaPlaybackService.syncState(
                getApplicationContext(),
                currentTitle,
                currentArtist,
                currentAlbum,
                currentArtworkUrl,
                playing
        );
    }

    private void updateMediaSessionMetadata(long durationMs) {
        if (mediaSession == null) return;
        try {
            MediaMetadata.Builder b = new MediaMetadata.Builder()
                    .putString(MediaMetadata.METADATA_KEY_TITLE, currentTitle)
                    .putString(MediaMetadata.METADATA_KEY_ARTIST, currentArtist)
                    .putString(MediaMetadata.METADATA_KEY_ALBUM, currentAlbum);
            if (!currentIsLive && durationMs > 0) {
                b.putLong(MediaMetadata.METADATA_KEY_DURATION, durationMs);
            }
            mediaSession.setMetadata(b.build());
        } catch (Exception ignored) { }
    }

    private void applyMediaSessionState(int state) {
        if (mediaSession == null) return;
        try {
            long pos = (mediaPlayer != null && isPrepared && !currentIsLive) ? mediaPlayer.getCurrentPosition() : 0L;
            long actions = PlaybackState.ACTION_PLAY
                    | PlaybackState.ACTION_PAUSE
                    | PlaybackState.ACTION_PLAY_PAUSE
                    | PlaybackState.ACTION_STOP
                    | PlaybackState.ACTION_SKIP_TO_NEXT
                    | PlaybackState.ACTION_SKIP_TO_PREVIOUS
                    | (currentIsLive ? 0L : PlaybackState.ACTION_SEEK_TO);
            PlaybackState ps = new PlaybackState.Builder()
                    .setActions(actions)
                    .setState(state, pos, state == PlaybackState.STATE_PLAYING ? 1.0f : 0.0f)
                    .build();
            mediaSession.setPlaybackState(ps);
        } catch (Exception ignored) { }
    }

    private boolean requestFocus() {
        if (audioManager == null) return true;
        AudioAttributes attrs = new AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_MEDIA)
                .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                .build();
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            if (focusRequest == null) {
                focusRequest = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
                        .setAudioAttributes(attrs)
                        .setAcceptsDelayedFocusGain(false)
                        .setOnAudioFocusChangeListener(focusListener)
                        .build();
            }
            int res = audioManager.requestAudioFocus(focusRequest);
            return res == AudioManager.AUDIOFOCUS_REQUEST_GRANTED;
        }
        return audioManager.requestAudioFocus(focusListener, AudioManager.STREAM_MUSIC, AudioManager.AUDIOFOCUS_GAIN)
                == AudioManager.AUDIOFOCUS_REQUEST_GRANTED;
    }

    private void releasePlayer() {
        mainHandler.removeCallbacks(progressTicker);
        if (equalizer != null) {
            try { equalizer.release(); } catch (Exception ignored) { }
            equalizer = null;
        }
        if (mediaPlayer != null) {
            try {
                if (mediaPlayer.isPlaying()) mediaPlayer.stop();
            } catch (Exception ignored) { }
            try {
                mediaPlayer.reset();
                mediaPlayer.release();
            } catch (Exception ignored) { }
            mediaPlayer = null;
        }
        isPrepared = false;
    }

    private void attachEqualizer(int sessionId) {
        try {
            if (equalizer != null) {
                equalizer.release();
                equalizer = null;
            }
            equalizer = new Equalizer(0, sessionId);
            equalizer.setEnabled(true);
            applyEqGains();
        } catch (Exception e) {
            Log.w(TAG, "Equalizer nativo no disponible: " + e.getMessage());
        }
    }

    private void applyEqGains() {
        if (equalizer == null) return;
        try {
            short bands = equalizer.getNumberOfBands();
            short[] range = equalizer.getBandLevelRange();
            short minMb = range[0];
            short maxMb = range[1];
            float[] uiFreqs = new float[]{31f, 62f, 125f, 250f, 500f, 1000f, 2000f, 4000f, 8000f, 16000f};
            for (short b = 0; b < bands; b++) {
                float centerHz = equalizer.getCenterFreq(b) / 1000f;
                int nearest = 0;
                float bestDiff = Float.MAX_VALUE;
                for (int i = 0; i < uiFreqs.length; i++) {
                    float diff = Math.abs((float) (Math.log(Math.max(centerHz, 1f)) - Math.log(uiFreqs[i])));
                    if (diff < bestDiff) {
                        bestDiff = diff;
                        nearest = i;
                    }
                }
                int mb = Math.round(eqGainsDb[nearest] * 100f);
                short clamped = (short) Math.max(minMb, Math.min(maxMb, mb));
                equalizer.setBandLevel(b, clamped);
            }
        } catch (Exception e) {
            Log.w(TAG, "Error aplicando EQ: " + e.getMessage());
        }
    }

    private void startNativePlayback(String src, String title, String artist, String album, boolean isLive, double startSec) {
        startNativePlayback(src, title, artist, album, isLive, startSec, null, null);
    }

    private void startNativePlayback(String src, String title, String artist, String album, boolean isLive, double startSec, String referer, String userAgent) {
        mainHandler.post(() -> {
            Log.i(TAG, "playNative src=" + src + " live=" + isLive + " start=" + startSec);
            releasePlayer();
            currentSrc = src == null ? "" : src;
            currentTitle = title == null ? "" : title;
            currentArtist = artist == null ? "" : artist;
            currentAlbum = album == null ? "" : album;
            currentIsLive = isLive;
            pendingSeekMs = (!isLive && startSec > 0) ? (int) Math.round(startSec * 1000.0) : 0;

            if (currentSrc.isEmpty()) {
                emitNativeState("error", "URL o archivo vacío");
                return;
            }
            if (currentSrc.startsWith("https://" + LOCAL_HOST + "/track")) {
                try {
                    String inner = Uri.parse(currentSrc).getQueryParameter("uri");
                    if (inner != null && !inner.isEmpty()) {
                        currentSrc = inner;
                    }
                } catch (Exception ignored) { }
            }
            requestFocus();
            try {
                MediaPlayer mp = new MediaPlayer();
                mp.setWakeMode(getApplicationContext(), PowerManager.PARTIAL_WAKE_LOCK);
                mp.setAudioAttributes(new AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_MEDIA)
                        .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                        .build());
                float v = currentMuted ? 0f : currentVolume;
                mp.setVolume(v, v);

                mp.setOnPreparedListener(player -> {
                    if (player != mediaPlayer) return;
                    isPrepared = true;
                    attachEqualizer(player.getAudioSessionId());
                    if (pendingSeekMs > 0 && !currentIsLive) {
                        try { player.seekTo(pendingSeekMs); } catch (Exception ignored) { }
                        pendingSeekMs = 0;
                    }
                    player.start();
                    maybeRequestNotificationPermission();
                    long dur = currentIsLive ? 0L : Math.max(0L, player.getDuration());
                    updateMediaSessionMetadata(dur);
                    applyMediaSessionState(PlaybackState.STATE_PLAYING);
                    syncForegroundService(true);
                    emitNativeState("playing", null);
                    mainHandler.removeCallbacks(progressTicker);
                    mainHandler.postDelayed(progressTicker, 300);
                    Log.i(TAG, "MediaPlayer started! dur=" + dur + "ms session=" + player.getAudioSessionId());
                });

                mp.setOnCompletionListener(player -> {
                    if (player != mediaPlayer) return;
                    mainHandler.removeCallbacks(progressTicker);
                    applyMediaSessionState(PlaybackState.STATE_PAUSED);
                    syncForegroundService(false);
                    emitNativeState("ended", null);
                });

                mp.setOnErrorListener((player, what, extra) -> {
                    Log.e(TAG, "MediaPlayer error what=" + what + " extra=" + extra + " src=" + currentSrc);
                    if (player != mediaPlayer) return true;
                    mainHandler.removeCallbacks(progressTicker);
                    isPrepared = false;
                    applyMediaSessionState(PlaybackState.STATE_ERROR);
                    emitNativeState("error", "Error de audio (" + what + "/" + extra + ")");
                    return true;
                });

                mp.setOnInfoListener((player, what, extra) -> {
                    if (player != mediaPlayer) return false;
                    if (what == MediaPlayer.MEDIA_INFO_BUFFERING_START) {
                        emitNativeState("buffering", "Cargando buffer de streaming…");
                    } else if (what == MediaPlayer.MEDIA_INFO_BUFFERING_END) {
                        emitNativeState("playing", null);
                    }
                    return false;
                });

                mp.setOnBufferingUpdateListener((player, percent) -> {
                    if (player != mediaPlayer || percent >= 98) return;
                    if (!isPrepared) {
                        emitNativeState("buffering", "Buffer " + percent + "%…");
                    }
                });

                if (currentSrc.startsWith("content://")) {
                    Uri contentUri = Uri.parse(currentSrc);
                    try (ParcelFileDescriptor pfd = getContentResolver().openFileDescriptor(contentUri, "r")) {
                        if (pfd != null) {
                            mp.setDataSource(pfd.getFileDescriptor());
                        } else {
                            mp.setDataSource(getApplicationContext(), contentUri);
                        }
                    } catch (Exception fdErr) {
                        Log.w(TAG, "Fallback setDataSource(ctx, uri): " + fdErr.getMessage());
                        mp.setDataSource(getApplicationContext(), contentUri);
                    }
                } else if ((referer != null && !referer.isEmpty()) || (userAgent != null && !userAgent.isEmpty())) {
                    Map<String, String> hdrs = new HashMap<>();
                    if (referer != null && !referer.isEmpty()) {
                        hdrs.put("Referer", referer.replaceAll("[\\r\\n]", ""));
                    }
                    if (userAgent != null && !userAgent.isEmpty()) {
                        hdrs.put("User-Agent", userAgent.replaceAll("[\\r\\n]", ""));
                    }
                    mp.setDataSource(getApplicationContext(), Uri.parse(currentSrc), hdrs);
                } else {
                    mp.setDataSource(currentSrc);
                }
                mediaPlayer = mp;
                emitNativeState("buffering", null);
                mp.prepareAsync();
            } catch (Exception e) {
                Log.e(TAG, "Exception preparando MediaPlayer: " + e.getMessage(), e);
                emitNativeState("error", "No se pudo abrir: " + e.getMessage());
            }
        });
    }

    private void pauseNative() {
        mainHandler.post(() -> {
            if (mediaPlayer != null && isPrepared && mediaPlayer.isPlaying()) {
                mediaPlayer.pause();
                mainHandler.removeCallbacks(progressTicker);
                applyMediaSessionState(PlaybackState.STATE_PAUSED);
                syncForegroundService(false);
                emitNativeState("paused", null);
            }
        });
    }

    private void resumeNative() {
        mainHandler.post(() -> {
            if (mediaPlayer != null && isPrepared && !mediaPlayer.isPlaying()) {
                if (currentSrc.startsWith("https://" + LOCAL_HOST + "/track")) {
                try {
                    String inner = Uri.parse(currentSrc).getQueryParameter("uri");
                    if (inner != null && !inner.isEmpty()) {
                        currentSrc = inner;
                    }
                } catch (Exception ignored) { }
            }
            requestFocus();
                mediaPlayer.start();
                applyMediaSessionState(PlaybackState.STATE_PLAYING);
                syncForegroundService(true);
                emitNativeState("playing", null);
                mainHandler.removeCallbacks(progressTicker);
                mainHandler.postDelayed(progressTicker, 300);
            }
        });
    }

    private void stopNative() {
        mainHandler.post(() -> {
            releasePlayer();
            applyMediaSessionState(PlaybackState.STATE_STOPPED);
            AinsucaPlaybackService.stopService(getApplicationContext());
            emitNativeState("paused", null);
        });
    }

    private void seekNative(long posMs) {
        mainHandler.post(() -> {
            if (mediaPlayer != null && isPrepared && !currentIsLive) {
                try {
                    mediaPlayer.seekTo((int) Math.max(0L, posMs));
                    applyMediaSessionState(mediaPlayer.isPlaying() ? PlaybackState.STATE_PLAYING : PlaybackState.STATE_PAUSED);
                    emitNativeState(mediaPlayer.isPlaying() ? "playing" : "paused", null);
                } catch (Exception ignored) { }
            }
        });
    }

    private void emitNativeState(String state, String error) {
        if (webView == null) return;
        try {
            JSONObject obj = new JSONObject();
            obj.put("state", state);
            double curSec = 0.0;
            double durSec = 0.0;
            if (mediaPlayer != null && isPrepared) {
                curSec = Math.max(0, mediaPlayer.getCurrentPosition()) / 1000.0;
                if (!currentIsLive) {
                    int d = mediaPlayer.getDuration();
                    if (d > 0) durSec = d / 1000.0;
                }
            }
            obj.put("currentTime", curSec);
            obj.put("duration", durSec);
            obj.put("isLive", currentIsLive);
            if (error != null) obj.put("error", error);
            String js = "window.onAinsucaNativeState && window.onAinsucaNativeState(" + obj.toString() + ");";
            webView.post(() -> {
                if (webView != null) webView.evaluateJavascript(js, null);
            });
        } catch (Exception ignored) { }
    }

    private void sendJsEvent(String ev) {
        if (webView == null) return;
        String js = "window.onAinsucaNativeAction && window.onAinsucaNativeAction('" + ev + "');";
        webView.post(() -> {
            if (webView != null) webView.evaluateJavascript(js, null);
        });
    }

    private WebResourceResponse serveLocalDocumentAudio(Uri reqUri, Map<String, String> reqHeaders) {
        try {
            String docUriStr = reqUri.getQueryParameter("uri");
            if (docUriStr == null || docUriStr.isEmpty()) return null;
            Uri docUri = Uri.parse(docUriStr);
            ContentResolver cr = getContentResolver();
            String mime = cr.getType(docUri);
            if (mime == null || mime.isEmpty()) mime = guessAudioMime(docUriStr);
            ParcelFileDescriptor pfd = cr.openFileDescriptor(docUri, "r");
            if (pfd == null) return null;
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
                return new WebResourceResponse(mime, null, 206, "Partial Content", headers, new BoundedInputStream(fis, pfd, contentLen));
            }
            if (totalLen > 0) headers.put("Content-Length", String.valueOf(totalLen));
            return new WebResourceResponse(mime, null, 200, "OK", headers, new BoundedInputStream(fis, pfd, totalLen > 0 ? totalLen : Long.MAX_VALUE));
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
            try { inner.close(); } finally { pfd.close(); }
        }
    }

    private File tracksCacheFile() {
        return new File(getFilesDir(), CACHE_FILE);
    }

    private String loadTracksCacheJson() {
        File f = tracksCacheFile();
        if (!f.exists()) return "[]";
        try (FileInputStream fis = new FileInputStream(f);
             ByteArrayOutputStream bos = new ByteArrayOutputStream()) {
            byte[] buf = new byte[8192];
            int n;
            while ((n = fis.read(buf)) > 0) bos.write(buf, 0, n);
            String s = bos.toString(StandardCharsets.UTF_8.name());
            return s.isEmpty() ? "[]" : s;
        } catch (Exception e) {
            return "[]";
        }
    }

    private void saveTracksCacheJson(String json) {
        try (FileOutputStream fos = new FileOutputStream(tracksCacheFile())) {
            fos.write(json.getBytes(StandardCharsets.UTF_8));
        } catch (Exception ignored) { }
    }

    private String performFolderScan() {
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
        String json = tracks.toString();
        saveTracksCacheJson(json);
        return json;
    }

    private void startAsyncFolderScan() {
        if (isScanning) return;
        isScanning = true;
        new Thread(() -> {
            String json = "[]";
            try {
                json = performFolderScan();
            } finally {
                isScanning = false;
            }
            String payload = json;
            if (webView != null) {
                webView.post(() -> {
                    if (webView != null) {
                        webView.evaluateJavascript("window.onAinsucaTracksReady && window.onAinsucaTracksReady(" + payload + ");", null);
                    }
                });
            }
        }, "ainsuca-saf-scan").start();
    }

    // --- Fuentes nativas sin CORS: MusicMP3 (principal) & SoundCloud APIv2 ---
    private String httpGetText(String urlStr, String referer, String userAgent) throws Exception {
        String cur = urlStr;
        for (int hop = 0; hop < 5; hop++) {
            HttpURLConnection conn = (HttpURLConnection) new URL(cur).openConnection();
            conn.setInstanceFollowRedirects(false);
            conn.setConnectTimeout(12000);
            conn.setReadTimeout(12000);
            conn.setRequestProperty("Accept", "*/*");
            conn.setRequestProperty("User-Agent", (userAgent != null && !userAgent.isEmpty()) ? userAgent : LISTEN_MP3_UA);
            if (referer != null && !referer.isEmpty()) conn.setRequestProperty("Referer", referer);
            int code = conn.getResponseCode();
            if (code >= 300 && code < 400) {
                String loc = conn.getHeaderField("Location");
                conn.disconnect();
                if (loc == null || loc.isEmpty()) throw new Exception("Redirección sin destino");
                cur = new URL(new URL(cur), loc).toString();
                continue;
            }
            if (code < 200 || code >= 300) {
                conn.disconnect();
                throw new Exception("HTTP " + code);
            }
            try (InputStream is = conn.getInputStream(); ByteArrayOutputStream bos = new ByteArrayOutputStream()) {
                byte[] buf = new byte[8192];
                int total = 0;
                int n;
                while ((n = is.read(buf)) > 0) {
                    total += n;
                    if (total > MAX_HTTP_BYTES) break;
                    bos.write(buf, 0, n);
                }
                return bos.toString(StandardCharsets.UTF_8.name());
            } finally {
                conn.disconnect();
            }
        }
        throw new Exception("Demasiadas redirecciones");
    }

    private static String extractBetween(String hay, String start, String end) {
        int i = hay.indexOf(start);
        if (i < 0) return null;
        int from = i + start.length();
        int j = hay.indexOf(end, from);
        if (j < 0) return null;
        return hay.substring(from, j);
    }

    private static String decodeHtml(String s) {
        if (s == null) return "";
        String out = s.replace("&amp;", "&")
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&quot;", "\"")
                .replace("&#39;", "'")
                .replace("&apos;", "'")
                .replace("&nbsp;", " ");
        Matcher m = Pattern.compile("&#(\\d+);").matcher(out);
        StringBuffer sb = new StringBuffer();
        while (m.find()) {
            try {
                int cp = Integer.parseInt(m.group(1));
                m.appendReplacement(sb, Matcher.quoteReplacement(new String(Character.toChars(cp))));
            } catch (Exception ignored) { }
        }
        m.appendTail(sb);
        return sb.toString();
    }

    private static String stripTags(String s) {
        if (s == null) return "";
        return s.replaceAll("<[^>]*>", "");
    }

    private static String sanitizeField(String raw) {
        String s = stripTags(decodeHtml(raw));
        int cut = s.indexOf("\" itemprop=");
        if (cut >= 0) s = s.substring(0, cut);
        return s.replaceAll("\\s+", " ").trim();
    }

    private static String upgradeCover(String raw) {
        String u = decodeHtml(raw == null ? "" : raw.trim());
        if (u.startsWith("//")) return "https:" + u;
        if (u.startsWith("/")) return "https://files.musicmp3.ru" + u;
        if (u.startsWith("http://")) return "https://" + u.substring(7);
        return u;
    }

    private static boolean isValidRelHex(String s) {
        if (s == null || s.length() < 8) return false;
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            boolean hex = (c >= '0' && c <= '9') || (c >= 'a' && c <= 'f') || (c >= 'A' && c <= 'F');
            if (!hex) return false;
        }
        return true;
    }

    private static String extractMetaContent(String row, String itemprop) {
        String needle = "itemprop=\"" + itemprop + "\"";
        String[] segs = row.split("<meta ");
        for (int i = 1; i < segs.length; i++) {
            String seg = segs[i];
            int end = seg.indexOf('>');
            String tag = end >= 0 ? seg.substring(0, end) : seg;
            if (!tag.contains(needle)) continue;
            String val = extractBetween(tag, "content=\"", "\"");
            if (val != null) {
                String cleaned = stripTags(decodeHtml(val)).trim();
                if (!cleaned.isEmpty() && !cleaned.contains("itemprop=")) {
                    return cleaned;
                }
            }
        }
        return null;
    }

    private static String musicMp3PathForCategory(String cat) {
        if ("top".equals(cat)) return "/genres.html";
        if ("rock".equals(cat)) return "/genres/rock.html";
        if ("post-punk".equals(cat)) return "/genres/post-punk.html";
        if ("ambient".equals(cat)) return "/genres/ambient.html";
        if ("electronic".equals(cat)) return "/genres/electronic.html";
        if ("bolero".equals(cat)) return "/genres/bolero.html";
        if ("salsa".equals(cat)) return "/genres/salsa.html";
        if ("metal".equals(cat)) return "/genres/metal.html";
        if ("jazz".equals(cat)) return "/genres/jazz.html";
        if ("latin".equals(cat)) return "/genres/latin.html";
        return "/new_albums.html";
    }

    private static void checkHtmlUsable(String html) throws Exception {
        String head = html.substring(0, Math.min(4096, html.length())).toLowerCase(Locale.ROOT);
        if (head.contains("just a moment") || head.contains("access denied")
                || head.contains("cf-browser-verification") || head.contains("captcha")) {
            throw new Exception("MusicMP3 solicitó verificación o bloqueó la solicitud");
        }
    }

    private static String classifyMusicMp3Section(String heading, String title) {
        String h = heading == null ? "" : heading.toLowerCase(Locale.ROOT);
        String t = title == null ? "" : title.toLowerCase(Locale.ROOT);
        if (h.contains("single") || h.contains("ep")) return "Sencillo / EP";
        if (h.contains("compil") || h.contains("best") || h.contains("collection") || h.contains("box")) return "Compilación";
        if (h.contains("live") || h.contains("concert")) return "En vivo";
        if (h.contains("remix")) return "Remix";
        if (t.contains("(single)") || t.endsWith(" single") || t.contains(" - single") || t.endsWith(" ep") || t.contains("(ep)")) return "Sencillo / EP";
        if (t.contains("greatest hits") || t.contains("best of") || t.contains("compilation") || t.contains("the singles")) return "Compilación";
        if (t.contains("(live") || t.contains(": live") || t.endsWith(" live")) return "En vivo";
        if (t.contains("remix")) return "Remix";
        return "Álbum";
    }

    private JSONArray parseMusicMp3AlbumsWithSection(String html, String defaultArtist, String heading, int limit, Set<String> seen) {
        JSONArray out = new JSONArray();
        String[] blocks = html.split("<div class=\"album_report\">");
        for (int i = 1; i < blocks.length && out.length() < limit; i++) {
            String blk = blocks[i];
            String href = extractBetween(blk, "class=\"album_report__link\" href=\"", "\"");
            String name = extractBetween(blk, "class=\"album_report__name\">", "<");
            if (href == null || name == null) continue;
            href = decodeHtml(href);
            if (!seen.add(href)) continue;
            String title = decodeHtml(name).trim();
            String artistRaw = extractBetween(blk, "album_report__artist\"", "<");
            String artist = (defaultArtist != null && !defaultArtist.isEmpty()) ? defaultArtist : "MusicMP3";
            if (artistRaw != null && artistRaw.indexOf('>') >= 0) {
                String a = decodeHtml(artistRaw.substring(artistRaw.indexOf('>') + 1)).trim();
                if (!a.isEmpty()) artist = a;
            }
            String yearRaw = extractBetween(blk, "album_report__date\">", "<");
            String year = yearRaw == null ? "" : decodeHtml(yearRaw).trim();
            String img = extractBetween(blk, "class=\"album_report__image\" src=\"", "\"");
            if (img == null) img = extractBetween(blk, "<img src=\"", "\"");
            String art = img == null ? "" : upgradeCover(img);
            if (!art.startsWith("http://") && !art.startsWith("https://")) art = "";
            String kindLabel = classifyMusicMp3Section(heading, title);
            String releaseType = "album";
            if ("Sencillo / EP".equals(kindLabel)) releaseType = "single";
            else if ("Compilación".equals(kindLabel)) releaseType = "compilation";
            else if ("En vivo".equals(kindLabel)) releaseType = "live";
            else if ("Remix".equals(kindLabel)) releaseType = "remix";
            try {
                JSONObject it = new JSONObject();
                it.put("id", href);
                it.put("source", "MusicMP3");
                it.put("kind", "album");
                it.put("releaseType", releaseType);
                it.put("year", year);
                it.put("title", title);
                it.put("artist", artist);
                it.put("album", year.isEmpty() ? kindLabel : (year + " · " + kindLabel));
                it.put("art", art);
                it.put("referer", LISTEN_MP3_REFERER);
                it.put("userAgent", LISTEN_MP3_UA);
                it.put("isLive", false);
                out.put(it);
            } catch (Exception ignored) { }
        }
        return out;
    }

    private JSONArray parseMusicMp3Albums(String html, int limit) {
        return parseMusicMp3AlbumsWithSection(html, "MusicMP3", "", limit, new HashSet<>());
    }

    private String[] extractArtistPageMatch(String html, String query) {
        String qLow = query == null ? "" : query.trim().toLowerCase(Locale.ROOT);
        String[] first = null;
        String[] parts = html.split("class=\"artist_preview__title\" href=\"");
        for (int i = 1; i < parts.length; i++) {
            String blk = parts[i];
            int hrefEnd = blk.indexOf('"');
            if (hrefEnd < 0) continue;
            String href = decodeHtml(blk.substring(0, hrefEnd));
            if (!href.startsWith("/artist_")) continue;
            int gt = blk.indexOf('>', hrefEnd);
            if (gt < 0) continue;
            int end = blk.indexOf("</a>", gt + 1);
            String name = stripTags(decodeHtml(end >= 0 ? blk.substring(gt + 1, end) : blk.substring(gt + 1))).trim();
            if (name.toLowerCase(Locale.ROOT).equals(qLow)) return new String[]{href, name};
            if (first == null) first = new String[]{href, name};
        }
        return first;
    }

    private void appendArtistSections(String html, String fallbackArtist, JSONArray out, Set<String> seen, int limit) {
        String artistName = extractBetween(html, "<h1 class=\"page_title__h1\"><div>", "<");
        if (artistName == null || artistName.trim().isEmpty()) artistName = fallbackArtist;
        else artistName = decodeHtml(artistName).trim();
        String[] secs = html.split("<div class=\"page_section\">");
        for (int i = 1; i < secs.length && out.length() < limit; i++) {
            String sec = secs[i];
            String sub = extractBetween(sec, "class=\"page_subtitle", "</h2>");
            String heading = (sub != null && sub.indexOf('>') >= 0) ? stripTags(decodeHtml(sub.substring(sub.indexOf('>') + 1))).trim() : "";
            if (heading.toLowerCase(Locale.ROOT).contains("biography")) continue;
            JSONArray batch = parseMusicMp3AlbumsWithSection(sec, artistName, heading, limit - out.length(), seen);
            for (int j = 0; j < batch.length() && out.length() < limit; j++) {
                out.put(batch.optJSONObject(j));
            }
        }
    }

    private JSONArray parseMusicMp3Songs(String html, String defaultPoster, String defaultAlbum, String defaultArtist, int limit) {
        JSONArray out = new JSONArray();
        Set<String> seen = new HashSet<>();
        String[] rows = html.split("<tr class=\"song\"");
        for (int i = 1; i < rows.length && out.length() < limit; i++) {
            String row = rows[i];
            String rel = extractBetween(row, "rel=\"", "\"");
            if (!isValidRelHex(rel) || !seen.add(rel)) continue;
            String title = extractBetween(row, "itemprop=\"name\">", "<");
            if (title == null) {
                String alt = extractBetween(row, "song__name--search", "</a>");
                if (alt != null && alt.lastIndexOf('>') >= 0) title = alt.substring(alt.lastIndexOf('>') + 1);
            }
            title = sanitizeField(title);
            if (title.isEmpty()) title = "Canción MP3";

            String artist = extractMetaContent(row, "byArtist");
            if (artist == null) {
                String alt = extractBetween(row, "song__artist--search", "</a>");
                if (alt != null && alt.lastIndexOf('>') >= 0) artist = sanitizeField(alt.substring(alt.lastIndexOf('>') + 1));
            }
            if (artist == null || artist.isEmpty()) artist = (defaultArtist == null || defaultArtist.isEmpty()) ? "Artista" : defaultArtist;

            String album = extractMetaContent(row, "inAlbum");
            if (album == null) {
                String alt = extractBetween(row, "song__album--search", "</a>");
                if (alt != null && alt.lastIndexOf('>') >= 0) album = sanitizeField(alt.substring(alt.lastIndexOf('>') + 1));
            }
            if (album == null || album.isEmpty()) album = defaultAlbum == null ? "MusicMP3" : defaultAlbum;

            double durSec = 0.0;
            String dt = extractBetween(row, "data-time=\"", "\"");
            if (dt != null) {
                try { durSec = Double.parseDouble(dt); } catch (Exception ignored) { }
            }
            try {
                JSONObject it = new JSONObject();
                it.put("id", "m3:" + rel);
                it.put("source", "MusicMP3");
                it.put("kind", "track");
                it.put("title", title);
                it.put("artist", artist);
                it.put("album", album);
                it.put("art", defaultPoster == null ? "" : defaultPoster);
                it.put("url", "https://listen.musicmp3.ru/" + rel);
                it.put("duration", durSec);
                it.put("referer", LISTEN_MP3_REFERER);
                it.put("userAgent", LISTEN_MP3_UA);
                it.put("isLive", false);
                out.put(it);
            } catch (Exception ignored) { }
        }
        return out;
    }

    private String resolveSoundCloudClientId() throws Exception {
        if (cachedScClientId != null && !cachedScClientId.isEmpty()) return cachedScClientId;
        String page = httpGetText("https://soundcloud.com/discover", "https://soundcloud.com/", BROWSER_UA);
        Matcher jsM = Pattern.compile("https://a-v2\\.sndcdn\\.com/assets/[0-9a-zA-Z_-]+\\.js").matcher(page);
        java.util.List<String> scripts = new java.util.ArrayList<>();
        while (jsM.find()) scripts.add(jsM.group());
        for (int i = scripts.size() - 1; i >= Math.max(0, scripts.size() - 6); i--) {
            try {
                String js = httpGetText(scripts.get(i), "https://soundcloud.com/", BROWSER_UA);
                Matcher cidM = Pattern.compile("client_id:\"([A-Za-z0-9]{20,40})\"").matcher(js);
                if (cidM.find()) {
                    cachedScClientId = cidM.group(1);
                    return cachedScClientId;
                }
            } catch (Exception ignored) { }
        }
        throw new Exception("No se pudo obtener client_id público de la fuente comunitaria");
    }

    private void emitJsJson(String fn, int reqId, String payloadJson, String err) {
        if (webView == null) return;
        try {
            JSONObject wrap = new JSONObject();
            wrap.put("reqId", reqId);
            if (err != null) {
                wrap.put("error", err);
            } else {
                wrap.put("data", payloadJson.startsWith("[") ? new JSONArray(payloadJson) : new JSONObject(payloadJson));
            }
            String js = "window." + fn + " && window." + fn + "(" + wrap.toString() + ");";
            webView.post(() -> {
                if (webView != null) webView.evaluateJavascript(js, null);
            });
        } catch (Exception ignored) { }
    }

    private SharedPreferences prefs() {
        return getSharedPreferences(PREFS_NAME, MODE_PRIVATE);
    }

    private JSONArray loadFoldersArray() {
        String raw = prefs().getString(KEY_FOLDERS, "[]");
        try { return new JSONArray(raw); } catch (Exception e) { return new JSONArray(); }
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
        if (mime != null && mime.toLowerCase(Locale.ROOT).startsWith("audio/")) return true;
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
                    String docUriStr = docUri.toString();
                    String proxyUrl = "https://" + LOCAL_HOST + "/track?uri=" + URLEncoder.encode(docUriStr, "UTF-8");
                    JSONObject item = new JSONObject();
                    item.put("title", title);
                    item.put("artist", artist);
                    item.put("album", folderLabel);
                    item.put("url", proxyUrl);
                    item.put("docUri", docUriStr);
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

    private String sanitizeFileName(String raw, String fallback) {
        String s = raw == null ? "" : raw.trim().replaceAll("[\\\\/:*?\"<>|\\p{Cntrl}]+", " ").replaceAll("\\s+", " ").trim();
        if (s.isEmpty()) return fallback;
        if (s.length() > 72) s = s.substring(0, 72).trim();
        return s.isEmpty() ? fallback : s;
    }

    private String[] inferAudioExtAndMime(String contentType, String url) {
        String ct = contentType == null ? "" : contentType.toLowerCase(Locale.US);
        String u = url == null ? "" : url.toLowerCase(Locale.US);
        if (ct.contains("flac") || u.contains(".flac")) return new String[]{"flac", "audio/flac"};
        if (ct.contains("ogg") || u.contains(".ogg")) return new String[]{"ogg", "audio/ogg"};
        if (ct.contains("opus") || u.contains(".opus")) return new String[]{"opus", "audio/opus"};
        if (ct.contains("mp4") || ct.contains("aac") || u.contains(".m4a")) return new String[]{"m4a", "audio/mp4"};
        if (ct.contains("wav") || u.contains(".wav")) return new String[]{"wav", "audio/wav"};
        return new String[]{"mp3", "audio/mpeg"};
    }

    private String findOrCreateSafSubdir(ContentResolver cr, Uri treeUri, String parentDocId, String dirName) throws Exception {
        Uri childrenUri = DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, parentDocId);
        Cursor cursor = null;
        try {
            String[] proj = new String[]{
                    DocumentsContract.Document.COLUMN_DOCUMENT_ID,
                    DocumentsContract.Document.COLUMN_DISPLAY_NAME,
                    DocumentsContract.Document.COLUMN_MIME_TYPE
            };
            cursor = cr.query(childrenUri, proj, null, null, null);
            if (cursor != null) {
                while (cursor.moveToNext()) {
                    if (DocumentsContract.Document.MIME_TYPE_DIR.equals(cursor.getString(2))
                            && dirName.equalsIgnoreCase(cursor.getString(1))) {
                        return cursor.getString(0);
                    }
                }
            }
        } finally {
            if (cursor != null) cursor.close();
        }
        Uri parentDocUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, parentDocId);
        Uri created = DocumentsContract.createDocument(cr, parentDocUri, DocumentsContract.Document.MIME_TYPE_DIR, dirName);
        if (created == null) throw new Exception("No se pudo crear subcarpeta " + dirName);
        return DocumentsContract.getDocumentId(created);
    }

    private synchronized void appendDownloadedTrackToCache(String title, String artist, String album, String proxyUrl, String docUriStr, String folderUri) {
        try {
            JSONArray arr = new JSONArray(loadTracksCacheJson());
            JSONObject item = new JSONObject();
            item.put("title", title);
            item.put("artist", artist);
            item.put("album", album);
            item.put("url", proxyUrl);
            item.put("docUri", docUriStr);
            item.put("folderUri", folderUri);
            item.put("isLocal", true);
            item.put("isLive", false);
            arr.put(item);
            saveTracksCacheJson(arr.toString());
            if (webView != null) {
                String itemJson = item.toString();
                webView.post(() -> {
                    if (webView != null) {
                        webView.evaluateJavascript("window.onAinsucaLocalTrackAdded && window.onAinsucaLocalTrackAdded(" + itemJson + ");", null);
                    }
                });
            }
        } catch (Exception ignored) { }
    }

    private static boolean isAllowedGithubUrl(String url) {
        if (url == null || !url.startsWith("https://")) return false;
        String host = Uri.parse(url).getHost();
        if (host == null) return false;
        String h = host.toLowerCase(Locale.ROOT);
        return h.equals("github.com") || h.equals("api.github.com") || h.endsWith(".githubusercontent.com");
    }

    private static boolean isNewerSemver(String latest, String current) {
        try {
            String[] lp = latest.replaceFirst("^[vV]", "").split("-", 2);
            String[] cp = current.replaceFirst("^[vV]", "").split("-", 2);
            String[] lc = lp[0].split("\\.");
            String[] cc = cp[0].split("\\.");
            for (int i = 0; i < 3; i++) {
                int lv = i < lc.length ? Integer.parseInt(lc[i]) : 0;
                int cv = i < cc.length ? Integer.parseInt(cc[i]) : 0;
                if (lv != cv) return lv > cv;
            }
            if (lp.length == 1 && cp.length > 1) return true;
            if (lp.length > 1 && cp.length == 1) return false;
            if (lp.length > 1 && cp.length > 1) {
                return lp[1].compareTo(cp[1]) > 0;
            }
            return false;
        } catch (Exception e) {
            return false;
        }
    }

    private void emitUpdateProgress(int reqId, String status, long bytesDone, long bytesTotal, String error) {
        if (webView == null) return;
        try {
            JSONObject obj = new JSONObject();
            obj.put("reqId", reqId);
            obj.put("status", status);
            obj.put("bytesDone", bytesDone);
            obj.put("bytesTotal", bytesTotal);
            if (error != null) obj.put("error", error);
            String js = "window.onAinsucaUpdateProgress && window.onAinsucaUpdateProgress(" + obj.toString() + ");";
            webView.post(() -> {
                if (webView != null) webView.evaluateJavascript(js, null);
            });
        } catch (Exception ignored) { }
    }

    private void emitDownloadProgress(int reqId, String status, long bytesDone, long bytesTotal, String localUrl, String docUri, boolean imported, String error, String folderName) {
        if (webView == null) return;
        try {
            JSONObject obj = new JSONObject();
            obj.put("reqId", reqId);
            obj.put("status", status);
            obj.put("bytesDone", bytesDone);
            obj.put("bytesTotal", bytesTotal);
            obj.put("imported", imported);
            if (localUrl != null) obj.put("localUrl", localUrl);
            if (docUri != null) obj.put("docUri", docUri);
            if (error != null) obj.put("error", error);
            if (folderName != null) obj.put("folderName", folderName);
            String js = "window.onAinsucaDownloadProgress && window.onAinsucaDownloadProgress(" + obj.toString() + ");";
            webView.post(() -> {
                if (webView != null) webView.evaluateJavascript(js, null);
            });
        } catch (Exception ignored) { }
    }

    private class AndroidBridge {
        @JavascriptInterface
        public boolean hasNativeAudio() {
            return true;
        }

        @JavascriptInterface
        public boolean hasNativeSources() {
            return true;
        }

        @JavascriptInterface
        public void setCurrentArtwork(String artworkUrl) {
            currentArtworkUrl = (artworkUrl == null) ? "" : artworkUrl.trim();
        }

        @JavascriptInterface
        public void playMedia(String src, String title, String artist, String album, boolean isLive, double startSec) {
            startNativePlayback(src, title, artist, album, isLive, startSec, null, null);
        }

        @JavascriptInterface
        public void playMediaWithHeaders(String src, String title, String artist, String album, boolean isLive, double startSec, String referer, String userAgent) {
            startNativePlayback(src, title, artist, album, isLive, startSec, referer, userAgent);
        }

        @JavascriptInterface
        public void fetchMusicMp3Catalog(int reqId, String category, String query, int limit) {
            new Thread(() -> {
                try {
                    String q = query == null ? "" : query.trim();
                    String cat = category == null ? "" : category.trim().toLowerCase(Locale.ROOT);
                    int lim = Math.max(1, Math.min(160, limit));
                    JSONArray out = new JSONArray();
                    Set<String> seen = new HashSet<>();
                    if (!q.isEmpty()) {
                        String enc = URLEncoder.encode(q, "UTF-8");
                        // 1. Página completa de artista (Studio Albums, Singles/EP, Compilations, Lives, Remixes + año)
                        try {
                            String arHtml = httpGetText("https://musicmp3.ru/search.html?text=" + enc + "&all=artists", MUSICMP3_REFERER, LISTEN_MP3_UA);
                            checkHtmlUsable(arHtml);
                            String[] match = extractArtistPageMatch(arHtml, q);
                            if (match != null) {
                                String pageHtml = httpGetText("https://musicmp3.ru" + match[0], MUSICMP3_REFERER, LISTEN_MP3_UA);
                                checkHtmlUsable(pageHtml);
                                appendArtistSections(pageHtml, match[1], out, seen, lim);
                            }
                        } catch (Exception ignored) { }
                        // 2. Álbumes que coincidan
                        try {
                            String ahtml = httpGetText("https://musicmp3.ru/search.html?text=" + enc + "&all=albums", MUSICMP3_REFERER, LISTEN_MP3_UA);
                            checkHtmlUsable(ahtml);
                            JSONArray albs = parseMusicMp3AlbumsWithSection(ahtml, "", "", 40, seen);
                            for (int i = 0; i < albs.length() && out.length() < lim; i++) out.put(albs.optJSONObject(i));
                        } catch (Exception ignored) { }
                        // 3. Canciones directas
                        try {
                            String shtml = httpGetText("https://musicmp3.ru/search.html?text=" + enc + "&all=songs", MUSICMP3_REFERER, LISTEN_MP3_UA);
                            checkHtmlUsable(shtml);
                            JSONArray songs = parseMusicMp3Songs(shtml, "", "", "", 60);
                            for (int i = 0; i < songs.length() && out.length() < lim; i++) {
                                JSONObject s = songs.optJSONObject(i);
                                if (s != null && seen.add(s.optString("id"))) {
                                    s.put("releaseType", "track");
                                    out.put(s);
                                }
                            }
                        } catch (Exception ignored) { }
                    } else if (cat.isEmpty() || "all".equals(cat) || "none".equals(cat)) {
                        for (String p : new String[]{"/new_albums.html", "/genres.html"}) {
                            try {
                                String html = httpGetText("https://musicmp3.ru" + p, MUSICMP3_REFERER, LISTEN_MP3_UA);
                                checkHtmlUsable(html);
                                JSONArray batch = parseMusicMp3AlbumsWithSection(html, "MusicMP3", "", lim - out.length(), seen);
                                for (int i = 0; i < batch.length() && out.length() < lim; i++) out.put(batch.optJSONObject(i));
                            } catch (Exception ignored) { }
                        }
                    } else {
                        String path = musicMp3PathForCategory(cat);
                        String html = httpGetText("https://musicmp3.ru" + path, MUSICMP3_REFERER, LISTEN_MP3_UA);
                        checkHtmlUsable(html);
                        out = parseMusicMp3Albums(html, lim);
                    }
                    emitJsJson("onAinsucaNativeCatalog", reqId, out.toString(), null);
                } catch (Exception e) {
                    Log.e(TAG, "MusicMP3 catalog error: " + e.getMessage());
                    emitJsJson("onAinsucaNativeCatalog", reqId, "[]", e.getMessage());
                }
            }, "ainsuca-m3-cat").start();
        }

        @JavascriptInterface
        public void fetchMusicMp3Album(int reqId, String pathRel, String artist, String album, String poster) {
            new Thread(() -> {
                try {
                    String trimmed = pathRel == null ? "" : pathRel.trim();
                    String url;
                    if (trimmed.startsWith("https://") || trimmed.startsWith("http://")) {
                        String host = Uri.parse(trimmed).getHost();
                        if (host == null || (!"musicmp3.ru".equalsIgnoreCase(host) && !"www.musicmp3.ru".equalsIgnoreCase(host))) {
                            throw new Exception("Host no permitido para MusicMP3");
                        }
                        url = trimmed.replaceFirst("^http://", "https://");
                    } else if (trimmed.startsWith("/")) {
                        url = "https://musicmp3.ru" + trimmed;
                    } else {
                        throw new Exception("Ruta de álbum inválida");
                    }
                    String html = httpGetText(url, MUSICMP3_REFERER, LISTEN_MP3_UA);
                    checkHtmlUsable(html);
                    String tag = extractBetween(html, "class=\"album_report__image\"", ">");
                    String img = tag == null ? null : extractBetween(tag, "src=\"", "\"");
                    String cover = (img != null && !img.isEmpty()) ? upgradeCover(img) : (poster == null ? "" : poster);
                    JSONArray tracks = parseMusicMp3Songs(html, cover, album, artist, 80);
                    emitJsJson("onAinsucaNativeAlbum", reqId, tracks.toString(), null);
                } catch (Exception e) {
                    Log.e(TAG, "MusicMP3 album error: " + e.getMessage());
                    emitJsJson("onAinsucaNativeAlbum", reqId, "[]", e.getMessage());
                }
            }, "ainsuca-m3-alb").start();
        }

        @JavascriptInterface
        public void fetchSoundCloudCatalog(int reqId, String query, int limit) {
            new Thread(() -> {
                try {
                    String cid = resolveSoundCloudClientId();
                    String q = (query == null || query.trim().isEmpty()) ? "electronica indie" : query.trim();
                    int lim = Math.max(1, Math.min(40, limit));
                    String url = "https://api-v2.soundcloud.com/search/tracks?q=" + URLEncoder.encode(q, "UTF-8")
                            + "&limit=" + lim + "&client_id=" + URLEncoder.encode(cid, "UTF-8");
                    String raw;
                    try {
                        raw = httpGetText(url, "https://soundcloud.com/", BROWSER_UA);
                    } catch (Exception firstErr) {
                        cachedScClientId = null;
                        cid = resolveSoundCloudClientId();
                        url = "https://api-v2.soundcloud.com/search/tracks?q=" + URLEncoder.encode(q, "UTF-8")
                                + "&limit=" + lim + "&client_id=" + URLEncoder.encode(cid, "UTF-8");
                        raw = httpGetText(url, "https://soundcloud.com/", BROWSER_UA);
                    }
                    JSONObject root = new JSONObject(raw);
                    JSONArray col = root.optJSONArray("collection");
                    JSONArray out = new JSONArray();
                    if (col != null) {
                        for (int i = 0; i < col.length(); i++) {
                            JSONObject t = col.optJSONObject(i);
                            if (t == null) continue;
                            JSONObject media = t.optJSONObject("media");
                            JSONArray trans = media == null ? null : media.optJSONArray("transcodings");
                            if (trans == null || trans.length() == 0) continue;
                            String chosenUrl = null;
                            String fallbackHls = null;
                            for (int j = 0; j < trans.length(); j++) {
                                JSONObject tr = trans.optJSONObject(j);
                                if (tr == null) continue;
                                String tu = tr.optString("url", "");
                                JSONObject fmt = tr.optJSONObject("format");
                                String proto = fmt == null ? "" : fmt.optString("protocol", "");
                                if (tu.isEmpty()) continue;
                                if ("progressive".equals(proto) && chosenUrl == null) chosenUrl = tu;
                                else if ("hls".equals(proto) && fallbackHls == null) fallbackHls = tu;
                            }
                            String best = chosenUrl != null ? chosenUrl : fallbackHls;
                            if (best == null) continue;
                            JSONObject user = t.optJSONObject("user");
                            String art = t.optString("artwork_url", "");
                            if (art.isEmpty() && user != null) art = user.optString("avatar_url", "");
                            if (!art.isEmpty()) art = art.replace("-large.", "-t500x500.");
                            JSONObject it = new JSONObject();
                            it.put("id", "sc:" + t.optLong("id"));
                            it.put("source", "Comunidad");
                            it.put("kind", "track");
                            it.put("title", t.optString("title", "Audio"));
                            it.put("artist", user == null ? "Comunidad" : user.optString("username", "Comunidad"));
                            it.put("album", t.optString("genre", "Comunidad"));
                            it.put("art", art);
                            it.put("scTranscoding", best);
                            it.put("isPreview", best.contains("/preview/") || t.optDouble("duration", 0.0) <= 35000.0);
                            it.put("url", "sc://" + t.optLong("id"));
                            it.put("duration", t.optDouble("duration", 0.0) / 1000.0);
                            it.put("isLive", false);
                            out.put(it);
                        }
                    }
                    emitJsJson("onAinsucaNativeCatalog", reqId, out.toString(), null);
                } catch (Exception e) {
                    Log.e(TAG, "SoundCloud catalog error: " + e.getMessage());
                    emitJsJson("onAinsucaNativeCatalog", reqId, "[]", e.getMessage());
                }
            }, "ainsuca-sc-cat").start();
        }

        @JavascriptInterface
        public void playSoundCloud(String transcodingUrl, String title, String artist, String album) {
            new Thread(() -> {
                try {
                    String cid = resolveSoundCloudClientId();
                    String sep = transcodingUrl.contains("?") ? "&" : "?";
                    String raw = httpGetText(transcodingUrl + sep + "client_id=" + URLEncoder.encode(cid, "UTF-8"),
                            "https://soundcloud.com/", BROWSER_UA);
                    String resolved = new JSONObject(raw).optString("url", "");
                    if (resolved.isEmpty()) throw new Exception("Stream comunitario vacío");
                    startNativePlayback(resolved, title, artist, album, false, 0.0, "https://soundcloud.com/", BROWSER_UA);
                } catch (Exception e) {
                    Log.e(TAG, "SoundCloud play error: " + e.getMessage());
                    emitNativeState("error", "Audio comunitario: " + e.getMessage());
                }
            }, "ainsuca-sc-play").start();
        }

        @JavascriptInterface
        public void fetchDeezerJson(int reqId, String pathAndQuery) {
            new Thread(() -> {
                try {
                    String pq = pathAndQuery == null ? "" : pathAndQuery.trim();
                    if (!pq.startsWith("/")) pq = "/" + pq;
                    if (pq.contains("://") || pq.contains("\r") || pq.contains("\n")) {
                        throw new Exception("Ruta de catálogo inválida");
                    }
                    String raw = httpGetText("https://api.deezer.com" + pq, "https://www.deezer.com/", BROWSER_UA);
                    emitJsJson("onAinsucaNativeCatalog", reqId, raw, null);
                } catch (Exception e) {
                    Log.e(TAG, "Deezer error: " + e.getMessage());
                    emitJsJson("onAinsucaNativeCatalog", reqId, "{}", e.getMessage());
                }
            }, "ainsuca-deezer").start();
        }

        @JavascriptInterface
        public boolean deleteDocumentUri(String docUriStr) {
            try {
                if (docUriStr == null || !docUriStr.startsWith("content://")) return false;
                return DocumentsContract.deleteDocument(getContentResolver(), Uri.parse(docUriStr));
            } catch (Exception e) {
                Log.w(TAG, "No se pudo borrar documento SAF: " + e.getMessage());
                return false;
            }
        }

        @JavascriptInterface
        public String getAppVersion() {
            try {
                return getPackageManager().getPackageInfo(getPackageName(), 0).versionName;
            } catch (Exception e) {
                return "0.2.0-beta.4";
            }
        }

        @JavascriptInterface
        public void checkForUpdates(int reqId) {
            new Thread(() -> {
                try {
                    String current = getAppVersion();
                    String url = "https://api.github.com/repos/juantomoo/AinsucaMusicPlayer/releases/latest";
                    String raw;
                    try {
                        raw = httpGetText(url, "https://github.com/", BROWSER_UA);
                    } catch (Exception httpErr) {
                        String msg = httpErr.getMessage() == null ? "" : httpErr.getMessage();
                        if (msg.contains("404")) {
                            JSONObject out = new JSONObject();
                            out.put("currentVersion", current);
                            out.put("latestVersion", current);
                            out.put("updateAvailable", false);
                            out.put("notes", "Aún no hay releases publicados.");
                            emitJsJson("onAinsucaUpdateCheck", reqId, out.toString(), null);
                            return;
                        }
                        throw httpErr;
                    }
                    JSONObject rel = new JSONObject(raw);
                    String tag = rel.optString("tag_name", "");
                    String latest = tag.replaceFirst("^[vV]", "");
                    String apkUrl = "";
                    JSONArray assets = rel.optJSONArray("assets");
                    if (assets != null) {
                        for (int i = 0; i < assets.length(); i++) {
                            JSONObject a = assets.optJSONObject(i);
                            if (a == null) continue;
                            String name = a.optString("name", "");
                            String dl = a.optString("browser_download_url", "");
                            if (name.endsWith(".apk") && isAllowedGithubUrl(dl)) {
                                apkUrl = dl;
                                break;
                            }
                        }
                    }
                    JSONObject out = new JSONObject();
                    out.put("currentVersion", current);
                    out.put("latestVersion", latest);
                    out.put("tag", tag);
                    out.put("apkUrl", apkUrl);
                    out.put("releaseUrl", rel.optString("html_url", ""));
                    out.put("notes", rel.optString("body", ""));
                    out.put("updateAvailable", isNewerSemver(latest, current) && !apkUrl.isEmpty());
                    emitJsJson("onAinsucaUpdateCheck", reqId, out.toString(), null);
                } catch (Exception e) {
                    emitJsJson("onAinsucaUpdateCheck", reqId, "{}", e.getMessage());
                }
            }, "ainsuca-update-check").start();
        }

        @JavascriptInterface
        public void downloadAndInstallUpdate(int reqId, String apkUrl) {
            new Thread(() -> {
                HttpURLConnection conn = null;
                File outFile = null;
                try {
                    if (!isAllowedGithubUrl(apkUrl)) {
                        throw new Exception("URL de actualización no permitida");
                    }
                    File dir = new File(getCacheDir(), "updates");
                    if (!dir.exists()) dir.mkdirs();
                    outFile = new File(dir, "ainsuca-update.apk");
                    String cur = apkUrl;
                    int code = 0;
                    for (int hop = 0; hop < 6; hop++) {
                        conn = (HttpURLConnection) new URL(cur).openConnection();
                        conn.setInstanceFollowRedirects(false);
                        conn.setConnectTimeout(15000);
                        conn.setReadTimeout(30000);
                        conn.setRequestProperty("User-Agent", BROWSER_UA);
                        code = conn.getResponseCode();
                        if (code >= 300 && code < 400) {
                            String loc = conn.getHeaderField("Location");
                            conn.disconnect();
                            conn = null;
                            if (loc == null || loc.isEmpty()) throw new Exception("Redirección sin destino");
                            cur = new URL(new URL(cur), loc).toString();
                            if (!isAllowedGithubUrl(cur)) throw new Exception("Redirección a host no permitido");
                            continue;
                        }
                        break;
                    }
                    if (conn == null || code < 200 || code >= 300) {
                        throw new Exception("HTTP " + code);
                    }
                    long total = conn.getContentLengthLong();
                    long done = 0;
                    long lastEmit = 0;
                    try (InputStream in = conn.getInputStream();
                         FileOutputStream fos = new FileOutputStream(outFile)) {
                        byte[] buf = new byte[32 * 1024];
                        int n;
                        while ((n = in.read(buf)) > 0) {
                            fos.write(buf, 0, n);
                            done += n;
                            if (done > MAX_DOWNLOAD_BYTES) throw new Exception("APK excede límite");
                            if (done - lastEmit >= 128 * 1024) {
                                lastEmit = done;
                                emitUpdateProgress(reqId, "downloading", done, total, null);
                            }
                        }
                        fos.flush();
                    }
                    // Verificar magic header ZIP/APK ('PK')
                    if (outFile.length() < 10240) throw new Exception("APK descargado inválido");
                    try (FileInputStream check = new FileInputStream(outFile)) {
                        if (check.read() != 'P' || check.read() != 'K') {
                            throw new Exception("El archivo descargado no es un APK válido");
                        }
                    }
                    if (android.os.Build.VERSION.SDK_INT >= 26
                            && !getPackageManager().canRequestPackageInstalls()) {
                        emitUpdateProgress(reqId, "permission_needed", done, total > 0 ? total : done,
                                "Activa 'Instalar apps desconocidas' para Ainsuca y vuelve a pulsar Instalar.");
                        Intent permIntent = new Intent(
                                android.provider.Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                                Uri.parse("package:" + getPackageName()));
                        permIntent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                        startActivity(permIntent);
                        return;
                    }
                    emitUpdateProgress(reqId, "installing", done, total > 0 ? total : done, null);
                    Uri apkUri = Uri.parse("content://" + ApkFileProvider.AUTHORITY + "/" + outFile.getName());
                    Intent install = new Intent(Intent.ACTION_VIEW);
                    install.setDataAndType(apkUri, "application/vnd.android.package-archive");
                    install.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_ACTIVITY_NEW_TASK);
                    startActivity(install);
                } catch (Exception e) {
                    if (outFile != null && outFile.exists()) outFile.delete();
                    emitUpdateProgress(reqId, "failed", 0, -1, e.getMessage());
                } finally {
                    if (conn != null) conn.disconnect();
                }
            }, "ainsuca-update-dl").start();
        }

        @JavascriptInterface
        public void cancelDownload(int reqId) {
            AtomicBoolean flag = downloadCancelFlags.get(reqId);
            if (flag != null) flag.set(true);
        }

        @JavascriptInterface
        public void startDownload(
                int reqId,
                String urlStr,
                String title,
                String artist,
                String album,
                String source,
                String referer,
                String userAgent,
                boolean organizeInLibrary
        ) {
            AtomicBoolean cancelFlag = new AtomicBoolean(false);
            downloadCancelFlags.put(reqId, cancelFlag);
            downloadExecutor.submit(() -> {
                HttpURLConnection conn = null;
                Uri createdUri = null;
                boolean isMediaStorePending = false;
                try {
                    if (urlStr == null || (!urlStr.startsWith("http://") && !urlStr.startsWith("https://"))) {
                        throw new Exception("URL de descarga inválida");
                    }
                    String cur = urlStr;
                    int code = 0;
                    for (int hop = 0; hop < 6; hop++) {
                        if (cancelFlag.get()) throw new Exception("__CANCELLED__");
                        conn = (HttpURLConnection) new URL(cur).openConnection();
                        conn.setInstanceFollowRedirects(false);
                        conn.setConnectTimeout(15000);
                        conn.setReadTimeout(25000);
                        conn.setRequestProperty("User-Agent", (userAgent != null && !userAgent.trim().isEmpty()) ? userAgent : BROWSER_UA);
                        if (referer != null && !referer.trim().isEmpty()) {
                            conn.setRequestProperty("Referer", referer);
                        }
                        code = conn.getResponseCode();
                        if (code >= 300 && code < 400) {
                            String loc = conn.getHeaderField("Location");
                            conn.disconnect();
                            conn = null;
                            if (loc == null || loc.isEmpty()) throw new Exception("Redirección sin destino");
                            cur = new URL(new URL(cur), loc).toString();
                            continue;
                        }
                        break;
                    }
                    if (conn == null || code < 200 || code >= 300) {
                        throw new Exception("HTTP " + code);
                    }
                    String ct = conn.getContentType();
                    if (ct != null) {
                        String lct = ct.toLowerCase(Locale.US);
                        if (lct.contains("text/html") || lct.contains("text/plain") || lct.contains("application/json") || lct.contains("application/xml")) {
                            throw new Exception("Respuesta no-audio (" + ct + ")");
                        }
                    }
                    long totalBytes = conn.getContentLengthLong();
                    if (totalBytes <= 0 || totalBytes > MAX_DOWNLOAD_BYTES) totalBytes = -1;
                    String[] extMime = inferAudioExtAndMime(ct, cur);
                    String ext = extMime[0];
                    String mime = extMime[1];
                    String safeArtist = sanitizeFileName(artist, "Artista");
                    String safeTitle = sanitizeFileName(title, "Cancion");
                    String safeAlbum = sanitizeFileName((album == null || album.trim().isEmpty() || "MP3".equalsIgnoreCase(album.trim())) ? "Singles" : album, "Singles");
                    String fileName = organizeInLibrary
                            ? (safeTitle + "." + ext)
                            : (safeArtist + " - " + safeTitle + "." + ext);

                    boolean importedToSaf = false;
                    String savedTreeUri = null;
                    String folderName = "Descargas";
                    ContentResolver cr = getContentResolver();

                    JSONArray folders = loadFoldersArray();
                    if (organizeInLibrary && folders.length() > 0) {
                        JSONObject f0 = folders.optJSONObject(0);
                        if (f0 != null) {
                            try {
                                Uri treeUri = Uri.parse(f0.getString("uri"));
                                String rootDocId = DocumentsContract.getTreeDocumentId(treeUri);
                                String artistDocId = findOrCreateSafSubdir(cr, treeUri, rootDocId, safeArtist);
                                String albumDocId = findOrCreateSafSubdir(cr, treeUri, artistDocId, safeAlbum);
                                Uri parentDocUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, albumDocId);
                                createdUri = DocumentsContract.createDocument(cr, parentDocUri, mime, fileName);
                                if (createdUri != null) {
                                    importedToSaf = true;
                                    savedTreeUri = treeUri.toString();
                                    folderName = f0.optString("name", safeAlbum);
                                }
                            } catch (Exception safErr) {
                                Log.w(TAG, "SAF sin permiso de escritura, usando MediaStore: " + safErr.getMessage());
                                createdUri = null;
                            }
                        }
                    }

                    if (createdUri == null) {
                        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                            ContentValues cv = new ContentValues();
                            cv.put(MediaStore.Audio.Media.DISPLAY_NAME, fileName);
                            cv.put(MediaStore.Audio.Media.TITLE, title != null ? title : safeTitle);
                            cv.put(MediaStore.Audio.Media.ARTIST, artist != null ? artist : safeArtist);
                            cv.put(MediaStore.Audio.Media.ALBUM, album != null ? album : safeAlbum);
                            cv.put(MediaStore.Audio.Media.MIME_TYPE, mime);
                            String relPath = organizeInLibrary
                                    ? (Environment.DIRECTORY_MUSIC + "/Ainsuca/" + safeArtist + "/" + safeAlbum)
                                    : (Environment.DIRECTORY_DOWNLOADS + "/Ainsuca");
                            cv.put(MediaStore.Audio.Media.RELATIVE_PATH, relPath);
                            cv.put(MediaStore.Audio.Media.IS_PENDING, 1);
                            Uri coll = organizeInLibrary
                                    ? MediaStore.Audio.Media.EXTERNAL_CONTENT_URI
                                    : MediaStore.Downloads.EXTERNAL_CONTENT_URI;
                            createdUri = cr.insert(coll, cv);
                            isMediaStorePending = (createdUri != null);
                            folderName = organizeInLibrary ? "Music/Ainsuca" : "Download/Ainsuca";
                        } else {
                            File base = new File(getExternalFilesDir(Environment.DIRECTORY_MUSIC), organizeInLibrary ? (safeArtist + "/" + safeAlbum) : "Downloads");
                            if (!base.exists()) base.mkdirs();
                            File outFile = new File(base, fileName);
                            createdUri = Uri.fromFile(outFile);
                            folderName = base.getName();
                        }
                    }
                    if (createdUri == null) throw new Exception("No se pudo crear el archivo destino");

                    emitDownloadProgress(reqId, "downloading", 0, totalBytes, null, null, false, null, folderName);
                    long done = 0;
                    long lastEmit = 0;
                    try (InputStream in = conn.getInputStream();
                         OutputStream out = cr.openOutputStream(createdUri)) {
                        if (out == null) throw new Exception("No se pudo abrir flujo de salida");
                        byte[] buf = new byte[32 * 1024];
                        int n;
                        while ((n = in.read(buf)) > 0) {
                            if (cancelFlag.get()) throw new Exception("__CANCELLED__");
                            out.write(buf, 0, n);
                            done += n;
                            if (done > MAX_DOWNLOAD_BYTES) throw new Exception("Archivo excede el límite permitido");
                            if (done - lastEmit >= 128 * 1024) {
                                lastEmit = done;
                                emitDownloadProgress(reqId, "downloading", done, totalBytes, null, null, false, null, folderName);
                            }
                        }
                        out.flush();
                    }
                    if (done < 1024) throw new Exception("El archivo descargado es demasiado pequeño");

                    if (isMediaStorePending && Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                        ContentValues cv = new ContentValues();
                        cv.put(MediaStore.Audio.Media.IS_PENDING, 0);
                        cr.update(createdUri, cv, null, null);
                    }

                    String docUriStr = createdUri.toString();
                    String proxyUrl = docUriStr.startsWith("content://")
                            ? ("https://" + LOCAL_HOST + "/track?uri=" + URLEncoder.encode(docUriStr, "UTF-8"))
                            : docUriStr;

                    if (importedToSaf && savedTreeUri != null) {
                        appendDownloadedTrackToCache(title, artist, safeAlbum, proxyUrl, docUriStr, savedTreeUri);
                    }
                    emitDownloadProgress(reqId, "completed", done, totalBytes > 0 ? totalBytes : done, proxyUrl, docUriStr, importedToSaf, null, folderName);
                } catch (Exception e) {
                    if (createdUri != null) {
                        try {
                            if (createdUri.toString().startsWith("content://")) {
                                if (isMediaStorePending) getContentResolver().delete(createdUri, null, null);
                                else DocumentsContract.deleteDocument(getContentResolver(), createdUri);
                            } else if ("file".equals(createdUri.getScheme()) && createdUri.getPath() != null) {
                                new File(createdUri.getPath()).delete();
                            }
                        } catch (Exception ignored) { }
                    }
                    boolean cancelled = cancelFlag.get() || "__CANCELLED__".equals(e.getMessage());
                    emitDownloadProgress(
                            reqId,
                            cancelled ? "cancelled" : "failed",
                            0,
                            -1,
                            null,
                            null,
                            false,
                            cancelled ? null : (e.getMessage() != null ? e.getMessage() : "Error de descarga"),
                            null
                    );
                } finally {
                    downloadCancelFlags.remove(reqId);
                    if (conn != null) conn.disconnect();
                }
            });
        }

        @JavascriptInterface
        public void importDownloadToSaf(int reqId, String srcUriStr, String title, String artist, String album) {
            new Thread(() -> {
                Uri createdUri = null;
                try {
                    JSONArray folders = loadFoldersArray();
                    if (folders.length() == 0) {
                        throw new Exception("Agrega primero una carpeta en Biblioteca para importar");
                    }
                    JSONObject f0 = folders.optJSONObject(0);
                    Uri treeUri = Uri.parse(f0.getString("uri"));
                    String rootDocId = DocumentsContract.getTreeDocumentId(treeUri);
                    ContentResolver cr = getContentResolver();
                    String safeArtist = sanitizeFileName(artist, "Artista");
                    String safeTitle = sanitizeFileName(title, "Cancion");
                    String safeAlbum = sanitizeFileName((album == null || album.trim().isEmpty()) ? "Singles" : album, "Singles");
                    String artistDocId = findOrCreateSafSubdir(cr, treeUri, rootDocId, safeArtist);
                    String albumDocId = findOrCreateSafSubdir(cr, treeUri, artistDocId, safeAlbum);
                    Uri parentDocUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, albumDocId);
                    createdUri = DocumentsContract.createDocument(cr, parentDocUri, "audio/mpeg", safeTitle + ".mp3");
                    if (createdUri == null) {
                        throw new Exception("Sin permiso de escritura en la carpeta SAF (quita y vuelve a agregarla)");
                    }
                    long copied = 0;
                    try (InputStream in = cr.openInputStream(Uri.parse(srcUriStr));
                         OutputStream out = cr.openOutputStream(createdUri)) {
                        if (in == null || out == null) throw new Exception("No se pudo abrir archivo origen/destino");
                        byte[] buf = new byte[32 * 1024];
                        int n;
                        while ((n = in.read(buf)) > 0) {
                            out.write(buf, 0, n);
                            copied += n;
                        }
                        out.flush();
                    }
                    String docUriStr = createdUri.toString();
                    String proxyUrl = "https://" + LOCAL_HOST + "/track?uri=" + URLEncoder.encode(docUriStr, "UTF-8");
                    appendDownloadedTrackToCache(title, artist, safeAlbum, proxyUrl, docUriStr, treeUri.toString());
                    emitDownloadProgress(reqId, "completed", copied, copied, proxyUrl, docUriStr, true, null, f0.optString("name", safeAlbum));
                } catch (Exception e) {
                    if (createdUri != null) {
                        try { DocumentsContract.deleteDocument(getContentResolver(), createdUri); } catch (Exception ignored) { }
                    }
                    emitDownloadProgress(reqId, "import_failed", 0, -1, null, null, false, e.getMessage(), null);
                }
            }, "ainsuca-dl-imp-" + reqId).start();
        }

        @JavascriptInterface
        public void pauseMedia() {
            pauseNative();
        }

        @JavascriptInterface
        public void resumeMedia() {
            resumeNative();
        }

        @JavascriptInterface
        public void stopMedia() {
            stopNative();
        }

        @JavascriptInterface
        public void seekMedia(double sec) {
            seekNative(Math.round(sec * 1000.0));
        }

        @JavascriptInterface
        public void setVolume(double vol) {
            currentVolume = (float) Math.max(0.0, Math.min(1.0, vol));
            mainHandler.post(() -> {
                if (mediaPlayer != null) {
                    float v = currentMuted ? 0f : currentVolume;
                    mediaPlayer.setVolume(v, v);
                }
            });
        }

        @JavascriptInterface
        public void setMuted(boolean muted) {
            currentMuted = muted;
            mainHandler.post(() -> {
                if (mediaPlayer != null) {
                    float v = currentMuted ? 0f : currentVolume;
                    mediaPlayer.setVolume(v, v);
                }
            });
        }

        @JavascriptInterface
        public void setEqGains(String gainsJson) {
            try {
                JSONArray arr = new JSONArray(gainsJson);
                for (int i = 0; i < Math.min(10, arr.length()); i++) {
                    eqGainsDb[i] = (float) Math.max(-12.0, Math.min(12.0, arr.optDouble(i, 0.0)));
                }
                mainHandler.post(() -> applyEqGains());
            } catch (Exception ignored) { }
        }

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
                JSONArray cached = new JSONArray(loadTracksCacheJson());
                JSONArray filtered = new JSONArray();
                for (int i = 0; i < cached.length(); i++) {
                    JSONObject t = cached.optJSONObject(i);
                    if (t != null && !uriStr.equals(t.optString("folderUri"))) {
                        filtered.put(t);
                    }
                }
                saveTracksCacheJson(filtered.toString());
            } catch (Exception ignored) { }
            try {
                getContentResolver().releasePersistableUriPermission(
                        Uri.parse(uriStr),
                        Intent.FLAG_GRANT_READ_URI_PERMISSION
                );
            } catch (Exception ignored) { }
            return next.toString();
        }

        @JavascriptInterface
        public String getCachedTracks() {
            return loadTracksCacheJson();
        }

        @JavascriptInterface
        public void scanFoldersAsync() {
            startAsyncFolderScan();
        }

        @JavascriptInterface
        public String scanFolders() {
            return performFolderScan();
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
                    getContentResolver().takePersistableUriPermission(
                            treeUri,
                            Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION
                    );
                } catch (Exception ignored) {
                    try {
                        getContentResolver().takePersistableUriPermission(treeUri, Intent.FLAG_GRANT_READ_URI_PERMISSION);
                    } catch (Exception ignored2) {
                        try {
                            getContentResolver().takePersistableUriPermission(treeUri, flags);
                        } catch (Exception ignored3) { }
                    }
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
        releasePlayer();
        AinsucaPlaybackService.detach();
        AinsucaPlaybackService.stopService(getApplicationContext());
        if (audioManager != null) {
            try {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && focusRequest != null) {
                    audioManager.abandonAudioFocusRequest(focusRequest);
                } else {
                    audioManager.abandonAudioFocus(focusListener);
                }
            } catch (Exception ignored) { }
        }
        if (mediaSession != null) {
            try {
                mediaSession.setActive(false);
                mediaSession.release();
            } catch (Exception ignored) { }
            mediaSession = null;
        }
        if (webView != null) {
            webView.destroy();
            webView = null;
        }
        super.onDestroy();
    }
}
