package es.mslug.port;

import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInstaller;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileNotFoundException;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.SocketException;
import java.net.SocketTimeoutException;
import java.net.URL;
import java.net.UnknownHostException;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.Arrays;
import java.util.Locale;

/**
 * Updates, as in the PC version ({@code update.rs}): looks for a newer release on
 * GitHub (pre-releases do not count), checks its APK against the release's {@code
 * SHA256SUMS.txt} and hands it to Android, which asks before installing it.
 */
final class Updater {
    /** Whoever shows it; always called on the main thread. */
    interface Listener {
        /** {@link #found} or {@link #status} have changed; {@code tell}: worth a notice. */
        void updated(boolean tell);
    }

    private static final String SUMS = "SHA256SUMS.txt";

    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    static Listener listener;
    /** Newer version that can be installed, or null. */
    static String found;
    /** How the last search or download went. */
    static String status = "";
    private static String apkUrl, apkSum;
    private static boolean busy, checked;

    private Updater() {}

    /** This build has a version to compare (not the ones built at home). */
    static boolean available() {
        return !BuildConfig.DEBUG_MENU && parse(BuildConfig.VERSION_NAME) != null;
    }

    /** Search on opening the app: once. */
    static void checkOnce() {
        if (!checked && available()) check(false);
        checked = true;
    }

    /** Looks for a new version; {@code asked}: also says that there is none. */
    static void check(boolean asked) {
        if (!available()) {
            say(L.t("Esta copia no es de una release: no se actualiza.", "This copy is not from a release: it does not update."), true);
            return;
        }
        if (busy) return;
        if (asked) say(L.t("Buscando…", "Looking…"), true);
        run(() -> look(asked));
    }

    private interface Job {
        void run() throws Exception;
    }

    private static void run(Job job) {
        busy = true;
        new Thread(() -> {
            String error = null;
            try {
                job.run();
            } catch (UnknownHostException | SocketException | SocketTimeoutException e) {
                error = L.t("Sin conexión a internet: no se han podido buscar actualizaciones.", "No internet connection: could not look for updates.");
            } catch (Exception e) {
                error = L.t("No se ha podido actualizar: ", "Could not update: ") + e.getMessage();
            }
            String msg = error;
            MAIN.post(() -> {
                busy = false;
                if (msg != null) say(msg, true);
            });
        }).start();
    }

    private static void say(String msg, boolean tell) {
        status = msg;
        if (listener != null) listener.updated(tell);
    }

    private static void post(String msg, boolean tell) {
        MAIN.post(() -> say(msg, tell));
    }

    private static void look(boolean asked) throws Exception {
        String current = L.t("Tienes la última versión, la ", "You have the latest version, ") + BuildConfig.VERSION_NAME + ".";
        JSONObject r;
        try {
            r = new JSONObject(text(BuildConfig.UPDATE_URL));
        } catch (FileNotFoundException e) {
            // 404: no release published.
            post(current, asked);
            return;
        }
        String tag = r.getString("tag_name"), version = tag.startsWith("v") ? tag.substring(1) : tag;
        if (r.optBoolean("prerelease") || r.optBoolean("draft") || !newer(version, BuildConfig.VERSION_NAME)) {
            post(current, asked);
            return;
        }
        String name = "metal-slug-android-" + Build.SUPPORTED_ABIS[0] + ".apk";
        JSONArray files = r.getJSONArray("assets");
        String url = file(files, name), sums = file(files, SUMS), sum = sums == null ? null : sumOf(text(sums), name);
        if (url == null || sum == null) {
            post(L.t("Ha salido la versión " + version + ", pero todavía no está para este sistema.", "Version " + version + " is out, but not for this system yet."), asked);
            return;
        }
        MAIN.post(() -> {
            apkUrl = url;
            apkSum = sum;
            found = version;
            say(L.t("Hay una versión nueva, la " + version + ": elige ACTUALIZAR en el menú principal.", "There is a new version, " + version + ": choose UPDATE in the main menu."), true);
        });
    }

    private static String file(JSONArray files, String name) throws Exception {
        for (int i = 0; i < files.length(); i++) {
            JSONObject f = files.getJSONObject(i);
            if (name.equals(f.getString("name"))) return f.getString("browser_download_url");
        }
        return null;
    }

    /** SHA-256 of file {@code name} in the list, in the format of {@code sha256sum}. */
    private static String sumOf(String list, String name) {
        for (String l : list.split("\n")) {
            String[] p = l.trim().split("[ *]+", 2);
            if (p.length == 2 && p[1].equals(name) && p[0].length() == 64) return p[0].toLowerCase(Locale.ROOT);
        }
        return null;
    }

    /** Numbers of a final version, or null ({@code 1.1-beta1}, {@code dev}). */
    private static int[] parse(String v) {
        try {
            return Arrays.stream(v.split("\\.")).mapToInt(Integer::parseInt).toArray();
        } catch (NumberFormatException e) {
            return null;
        }
    }

    private static boolean newer(String theirs, String ours) {
        int[] t = parse(theirs), o = parse(ours);
        if (t == null || o == null) return false;
        for (int i = 0; i < Math.max(t.length, o.length); i++) {
            int a = i < t.length ? t[i] : 0, b = i < o.length ? o[i] : 0;
            if (a != b) return a > b;
        }
        return false;
    }

    private static HttpURLConnection open(String url) throws IOException {
        HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection();
        c.setConnectTimeout(10000);
        c.setReadTimeout(20000);
        c.setRequestProperty("User-Agent", "mslug-port");
        return c;
    }

    private static String text(String url) throws IOException {
        HttpURLConnection c = open(url);
        try (InputStream in = c.getInputStream()) {
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] buf = new byte[1 << 14];
            for (int n; (n = in.read(buf)) > 0; ) out.write(buf, 0, n);
            return new String(out.toByteArray(), StandardCharsets.UTF_8);
        } finally {
            c.disconnect();
        }
    }

    // --- Installation ---

    /** Downloads {@link #found} and asks Android to install it. */
    static void install(Context context) {
        if (busy || found == null) return;
        Context app = context.getApplicationContext();
        String url = apkUrl, sum = apkSum;
        say(L.t("Descargando la actualización…", "Downloading the update…"), true);
        run(() -> {
            File apk = new File(app.getCacheDir(), "update.apk");
            try {
                if (!download(url, apk).equals(sum)) {
                    throw new IOException(L.t("la descarga está dañada (su SHA-256 no coincide)", "the download is damaged (its SHA-256 does not match)"));
                }
                post(L.t("Confirma la instalación. La app se cerrará: vuelve a abrirla.", "Confirm the installation. The app will close: open it again."), true);
                commit(app, apk);
            } finally {
                apk.delete();
            }
        });
    }

    /** Downloads to {@code to}; returns the SHA-256. */
    private static String download(String url, File to) throws Exception {
        MessageDigest sha = MessageDigest.getInstance("SHA-256");
        HttpURLConnection c = open(url);
        try (InputStream in = c.getInputStream(); OutputStream out = new FileOutputStream(to)) {
            long total = c.getContentLengthLong(), done = 0, shown = 0;
            byte[] buf = new byte[1 << 16];
            for (int n; (n = in.read(buf)) > 0; ) {
                out.write(buf, 0, n);
                sha.update(buf, 0, n);
                done += n;
                long pct = total > 0 ? done * 100 / total : 0;
                if (pct != shown) {
                    shown = pct;
                    post(L.t("Descargando la actualización… ", "Downloading the update… ") + pct + " %", true);
                }
            }
        } finally {
            c.disconnect();
        }
        StringBuilder s = new StringBuilder();
        for (byte b : sha.digest()) s.append(String.format("%02x", b));
        return s.toString();
    }

    private static void commit(Context app, File apk) throws IOException {
        PackageInstaller pi = app.getPackageManager().getPackageInstaller();
        PackageInstaller.SessionParams p = new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
        p.setAppPackageName(app.getPackageName());
        int id = pi.createSession(p);
        try (PackageInstaller.Session s = pi.openSession(id)) {
            try (InputStream in = new FileInputStream(apk); OutputStream out = s.openWrite("app", 0, apk.length())) {
                byte[] buf = new byte[1 << 16];
                for (int n; (n = in.read(buf)) > 0; ) out.write(buf, 0, n);
                s.fsync(out);
            }
            // Android adds the result to the intent: it has to be mutable.
            int flags = PendingIntent.FLAG_UPDATE_CURRENT | (Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0);
            s.commit(PendingIntent.getBroadcast(app, id, new Intent(app, Result.class), flags).getIntentSender());
        } catch (IOException | RuntimeException e) {
            pi.abandonSession(id);
            throw e;
        }
    }

    /** What Android says of the installation. */
    public static final class Result extends BroadcastReceiver {
        @Override
        public void onReceive(Context c, Intent i) {
            switch (i.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
                case PackageInstaller.STATUS_PENDING_USER_ACTION: {
                    Intent ask = i.getParcelableExtra(Intent.EXTRA_INTENT);
                    if (ask != null) c.startActivity(ask.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
                    break;
                }
                case PackageInstaller.STATUS_SUCCESS:
                    break;
                case PackageInstaller.STATUS_FAILURE_ABORTED:
                    say(L.t("Actualización cancelada.", "Update cancelled."), true);
                    break;
                case PackageInstaller.STATUS_FAILURE_CONFLICT:
                case PackageInstaller.STATUS_FAILURE_INCOMPATIBLE:
                    say(L.t("Android no deja instalarla encima de esta (otra firma): desinstala la app e instala la nueva a mano.", "Android does not allow installing it over this one (another signature): uninstall the app and install the new one by hand."), true);
                    break;
                default:
                    say(L.t("No se ha podido actualizar: ", "Could not update: ") + i.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE), true);
            }
        }
    }
}
