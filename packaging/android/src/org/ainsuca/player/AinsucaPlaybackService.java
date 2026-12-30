package org.ainsuca.player;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.media.session.MediaSession;
import android.os.Build;
import android.os.IBinder;
import android.util.Log;

import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;

/**
 * Servicio en primer plano (mediaPlayback) que mantiene vivo el audio de Ainsuca
 * en segundo plano y muestra los controles multimedia en notificación y pantalla de bloqueo.
 * Cero dependencias de AndroidX/Gradle.
 */
public class AinsucaPlaybackService extends Service {
    private static final String TAG = "AinsucaService";
    public static final String CHANNEL_ID = "ainsuca_playback";
    public static final int NOTIF_ID = 4201;

    public static final String ACTION_UPDATE = "org.ainsuca.player.ACTION_UPDATE";
    public static final String ACTION_STOP_SERVICE = "org.ainsuca.player.ACTION_STOP_SERVICE";
    public static final String ACTION_PREV = "org.ainsuca.player.ACTION_PREV";
    public static final String ACTION_TOGGLE = "org.ainsuca.player.ACTION_TOGGLE";
    public static final String ACTION_NEXT = "org.ainsuca.player.ACTION_NEXT";
    public static final String ACTION_STOP = "org.ainsuca.player.ACTION_STOP";

    private static volatile MediaSession.Token activeToken;
    private static volatile ControlListener controlListener;
    private volatile String lastArtUrl = "";
    private volatile Bitmap cachedArt = null;

    public interface ControlListener {
        void onControlAction(String action);
    }

    public static void attach(MediaSession.Token token, ControlListener listener) {
        activeToken = token;
        controlListener = listener;
    }

    public static void detach() {
        controlListener = null;
    }

    public static void syncState(
            Context ctx,
            String title,
            String artist,
            String album,
            String artworkUrl,
            boolean playing
    ) {
        try {
            Intent i = new Intent(ctx, AinsucaPlaybackService.class);
            i.setAction(ACTION_UPDATE);
            i.putExtra("title", title == null ? "" : title);
            i.putExtra("artist", artist == null ? "" : artist);
            i.putExtra("album", album == null ? "" : album);
            i.putExtra("artworkUrl", artworkUrl == null ? "" : artworkUrl);
            i.putExtra("playing", playing);
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && playing) {
                ctx.startForegroundService(i);
            } else {
                ctx.startService(i);
            }
        } catch (Exception e) {
            Log.w(TAG, "No se pudo sincronizar servicio: " + e.getMessage());
        }
    }

    public static void stopService(Context ctx) {
        try {
            Intent i = new Intent(ctx, AinsucaPlaybackService.class);
            i.setAction(ACTION_STOP_SERVICE);
            ctx.stopService(i);
        } catch (Exception ignored) { }
    }

    @Override
    public void onCreate() {
        super.onCreate();
        ensureChannel();
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        if (intent == null) {
            return START_NOT_STICKY;
        }
        String action = intent.getAction();
        if (ACTION_PREV.equals(action)
                || ACTION_TOGGLE.equals(action)
                || ACTION_NEXT.equals(action)
                || ACTION_STOP.equals(action)) {
            ControlListener l = controlListener;
            if (l != null) {
                l.onControlAction(action);
            }
            if (ACTION_STOP.equals(action)) {
                stopForeground(true);
                stopSelf();
            }
            return START_NOT_STICKY;
        }
        if (ACTION_STOP_SERVICE.equals(action)) {
            stopForeground(true);
            stopSelf();
            return START_NOT_STICKY;
        }

        final String title = intent.getStringExtra("title");
        final String artist = intent.getStringExtra("artist");
        final String album = intent.getStringExtra("album");
        final String artworkUrl = intent.getStringExtra("artworkUrl");
        final boolean playing = intent.getBooleanExtra("playing", false);

        Notification notif = buildNotification(title, artist, album, playing, cachedArt);
        try {
            if (playing) {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    startForeground(NOTIF_ID, notif, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK);
                } else {
                    startForeground(NOTIF_ID, notif);
                }
            } else {
                stopForeground(false);
                NotificationManager nm = (NotificationManager) getSystemService(Context.NOTIFICATION_SERVICE);
                if (nm != null) {
                    nm.notify(NOTIF_ID, notif);
                }
            }
        } catch (Exception e) {
            Log.w(TAG, "Error publicando notificación de reproducción: " + e.getMessage());
        }

        if (artworkUrl != null && !artworkUrl.isEmpty() && !artworkUrl.equals(lastArtUrl)
                && (artworkUrl.startsWith("https://") || artworkUrl.startsWith("http://"))) {
            lastArtUrl = artworkUrl;
            new Thread(() -> {
                Bitmap bmp = fetchArtworkBitmap(artworkUrl);
                if (bmp != null && artworkUrl.equals(lastArtUrl)) {
                    cachedArt = bmp;
                    try {
                        NotificationManager nm = (NotificationManager) getSystemService(Context.NOTIFICATION_SERVICE);
                        if (nm != null) {
                            nm.notify(NOTIF_ID, buildNotification(title, artist, album, playing, bmp));
                        }
                    } catch (Exception ignored) { }
                }
            }, "ainsuca-notif-art").start();
        } else if (artworkUrl == null || artworkUrl.isEmpty()) {
            lastArtUrl = "";
            cachedArt = null;
        }

        return START_NOT_STICKY;
    }

    private void ensureChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            NotificationManager nm = (NotificationManager) getSystemService(Context.NOTIFICATION_SERVICE);
            if (nm == null) return;
            NotificationChannel ch = new NotificationChannel(
                    CHANNEL_ID,
                    "Reproducción de Ainsuca",
                    NotificationManager.IMPORTANCE_LOW
            );
            ch.setDescription("Controles multimedia y reproducción en segundo plano");
            ch.setShowBadge(false);
            ch.setLockscreenVisibility(Notification.VISIBILITY_PUBLIC);
            nm.createNotificationChannel(ch);
        }
    }

    private PendingIntent actionIntent(String action, int reqCode) {
        Intent i = new Intent(this, AinsucaPlaybackService.class);
        i.setAction(action);
        int flags = PendingIntent.FLAG_UPDATE_CURRENT;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            flags |= PendingIntent.FLAG_IMMUTABLE;
        }
        return PendingIntent.getService(this, reqCode, i, flags);
    }

    private Notification buildNotification(
            String title,
            String artist,
            String album,
            boolean playing,
            Bitmap art
    ) {
        Intent openIntent = new Intent(this, MainActivity.class);
        openIntent.setFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP | Intent.FLAG_ACTIVITY_CLEAR_TOP);
        int piFlags = PendingIntent.FLAG_UPDATE_CURRENT;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            piFlags |= PendingIntent.FLAG_IMMUTABLE;
        }
        PendingIntent contentIntent = PendingIntent.getActivity(this, 0, openIntent, piFlags);

        Notification.Builder b = Build.VERSION.SDK_INT >= Build.VERSION_CODES.O
                ? new Notification.Builder(this, CHANNEL_ID)
                : new Notification.Builder(this);

        String displayTitle = (title == null || title.trim().isEmpty()) ? "Ainsuca" : title;
        String displaySub = (artist == null || artist.trim().isEmpty())
                ? (album == null ? "Reproduciendo" : album)
                : artist;

        b.setContentTitle(displayTitle)
                .setContentText(displaySub)
                .setSubText(album == null || album.trim().isEmpty() ? null : album)
                .setSmallIcon(android.R.drawable.ic_media_play)
                .setContentIntent(contentIntent)
                .setOngoing(playing)
                .setOnlyAlertOnce(true)
                .setVisibility(Notification.VISIBILITY_PUBLIC);

        if (art != null) {
            b.setLargeIcon(art);
        }

        b.addAction(new Notification.Action.Builder(
                android.R.drawable.ic_media_previous, "Anterior", actionIntent(ACTION_PREV, 1)).build());
        b.addAction(new Notification.Action.Builder(
                playing ? android.R.drawable.ic_media_pause : android.R.drawable.ic_media_play,
                playing ? "Pausar" : "Reproducir",
                actionIntent(ACTION_TOGGLE, 2)).build());
        b.addAction(new Notification.Action.Builder(
                android.R.drawable.ic_media_next, "Siguiente", actionIntent(ACTION_NEXT, 3)).build());
        b.addAction(new Notification.Action.Builder(
                android.R.drawable.ic_menu_close_clear_cancel, "Detener", actionIntent(ACTION_STOP, 4)).build());

        Notification.MediaStyle style = new Notification.MediaStyle()
                .setShowActionsInCompactView(0, 1, 2);
        if (activeToken != null) {
            style.setMediaSession(activeToken);
        }
        b.setStyle(style);
        return b.build();
    }

    private Bitmap fetchArtworkBitmap(String urlStr) {
        HttpURLConnection conn = null;
        try {
            conn = (HttpURLConnection) new URL(urlStr).openConnection();
            conn.setConnectTimeout(6000);
            conn.setReadTimeout(8000);
            conn.setInstanceFollowRedirects(true);
            if (conn.getResponseCode() != 200) return null;
            int len = conn.getContentLength();
            if (len > 3 * 1024 * 1024) return null;
            try (InputStream in = conn.getInputStream()) {
                return BitmapFactory.decodeStream(in);
            }
        } catch (Exception ignored) {
            return null;
        } finally {
            if (conn != null) conn.disconnect();
        }
    }

    @Override
    public void onTaskRemoved(Intent rootIntent) {
        stopForeground(true);
        stopSelf();
        super.onTaskRemoved(rootIntent);
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
