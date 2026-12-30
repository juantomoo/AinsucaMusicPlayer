package org.ainsuca.player;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;

import java.io.File;
import java.io.FileNotFoundException;

/**
 * ContentProvider mínimo (sin dependencias AndroidX/Gradle) para entregar
 * únicamente el APK de actualización almacenado en cache/updates/.
 */
public class ApkFileProvider extends ContentProvider {
    public static final String AUTHORITY = "org.ainsuca.player.updates";

    private File resolveSafeApk(Uri uri) throws FileNotFoundException {
        if (getContext() == null || uri == null) {
            throw new FileNotFoundException("Contexto inválido");
        }
        String name = uri.getLastPathSegment();
        if (name == null || !name.endsWith(".apk") || name.contains("..") || name.contains("/") || name.contains("\\")) {
            throw new FileNotFoundException("Archivo no permitido");
        }
        File dir = new File(getContext().getCacheDir(), "updates");
        File target = new File(dir, name);
        try {
            if (!target.getCanonicalPath().startsWith(dir.getCanonicalPath() + File.separator)) {
                throw new FileNotFoundException("Ruta fuera de updates/");
            }
        } catch (Exception e) {
            throw new FileNotFoundException("Ruta inválida");
        }
        if (!target.isFile()) {
            throw new FileNotFoundException("APK no encontrado");
        }
        return target;
    }

    @Override
    public boolean onCreate() {
        return true;
    }

    @Override
    public Cursor query(Uri uri, String[] projection, String selection, String[] selectionArgs, String sortOrder) {
        try {
            File f = resolveSafeApk(uri);
            String[] cols = new String[]{OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE};
            MatrixCursor mc = new MatrixCursor(cols, 1);
            mc.addRow(new Object[]{f.getName(), f.length()});
            return mc;
        } catch (Exception e) {
            return null;
        }
    }

    @Override
    public String getType(Uri uri) {
        return "application/vnd.android.package-archive";
    }

    @Override
    public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        File f = resolveSafeApk(uri);
        return ParcelFileDescriptor.open(f, ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override
    public Uri insert(Uri uri, ContentValues values) {
        return null;
    }

    @Override
    public int delete(Uri uri, String selection, String[] selectionArgs) {
        return 0;
    }

    @Override
    public int update(Uri uri, ContentValues values, String selection, String[] selectionArgs) {
        return 0;
    }
}
