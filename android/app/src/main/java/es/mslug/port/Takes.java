package es.mslug.port;

import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Context;
import android.net.Uri;
import android.os.Build;
import android.os.Environment;
import android.os.Handler;
import android.os.Looper;
import android.provider.MediaStore;
import android.widget.Toast;

import java.io.File;
import java.io.IOException;
import java.io.OutputStream;
import java.nio.file.Files;
import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.Locale;

/**
 * Recordings of games: the pads of each frame (not video), in the same format
 * as on PC, which is where they are played back ({@code mslug-sdl --only-manual
 * --keep-going --replay FILE}). They are written in the app's folder and, at
 * the end, moved to Downloads/Metal Slug (Android 10 or later; on earlier ones
 * they stay in the app's folder).
 */
final class Takes {
    private static final String FOLDER = "Metal Slug";

    private Takes() {}

    private static File dir(Context c) {
        File d = c.getExternalFilesDir(null);
        return new File(d != null ? d : c.getFilesDir(), "records");
    }

    /**
     * Starts recording the game just turned on; the file name starts with
     * {@code base}.
     */
    static void start(Context c, long game, String base) {
        // Whatever was left of a game cut off abruptly.
        publish(c);
        String name = base + "-" + new SimpleDateFormat("yyyyMMdd-HHmmss", Locale.ROOT).format(new Date());
        if (!Native.recordStart(game, dir(c).getAbsolutePath(), name)) {
            toast(c, L.t("No se puede grabar la partida: ", "The match cannot be recorded: ") + Native.lastError());
        }
    }

    /** Ends the recording, if any, and leaves it in Downloads. */
    static void finish(Context c, long game) {
        int r = Native.recordStop(game);
        if (r == 0) return;
        if (r < 0) {
            toast(c, L.t("No se ha podido grabar la partida: ", "The match could not be recorded: ") + Native.lastError());
            return;
        }
        String where = publish(c);
        if (where != null) toast(c, L.t("Partida grabada en ", "Match recorded in ") + where);
    }

    /** Moves the recordings to Downloads; returns where the last one ended up. */
    private static String publish(Context c) {
        File[] files = dir(c).listFiles();
        if (files == null) return null;
        String where = null;
        for (File f : files) {
            if (f.length() == 0) continue;
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
                where = f.getAbsolutePath();
                continue;
            }
            try {
                copy(c, f);
                if (!f.delete()) throw new IOException(f.getName());
                where = L.t("Descargas/", "Downloads/") + FOLDER + "/" + f.getName();
            } catch (IOException | RuntimeException e) {
                where = f.getAbsolutePath();
            }
        }
        return where;
    }

    @android.annotation.TargetApi(Build.VERSION_CODES.Q)
    private static void copy(Context c, File f) throws IOException {
        ContentResolver cr = c.getContentResolver();
        ContentValues v = new ContentValues();
        v.put(MediaStore.MediaColumns.DISPLAY_NAME, f.getName());
        v.put(MediaStore.MediaColumns.MIME_TYPE, "text/plain");
        v.put(MediaStore.MediaColumns.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS + "/" + FOLDER);
        Uri u = cr.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, v);
        if (u == null) throw new IOException(f.getName());
        try (OutputStream out = cr.openOutputStream(u)) {
            if (out == null) throw new IOException(f.getName());
            Files.copy(f.toPath(), out);
        } catch (IOException | RuntimeException e) {
            cr.delete(u, null, null);
            throw e;
        }
    }

    private static void toast(Context c, String s) {
        Context app = c.getApplicationContext();
        new Handler(Looper.getMainLooper()).post(() -> Toast.makeText(app, s, Toast.LENGTH_LONG).show());
    }
}
