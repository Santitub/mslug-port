package es.mslug.port;

import android.app.Activity;
import android.content.Intent;
import android.graphics.Color;
import android.net.Uri;
import android.os.Bundle;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import android.widget.HorizontalScrollView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.graphics.Canvas;
import android.graphics.Paint;

import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.Enumeration;
import java.util.List;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;

/**
 * Main menu with the look of the PC launcher: desert landscape at sunset, steel
 * side plate with the title and the options (PLAY, LOAD BIOS, LOAD ROM,
 * SETTINGS, MULTIPLAYER, HIGH SCORES, CREDITS, UPDATE if there is one, QUIT), the chosen page on the
 * right and a strip at the bottom with the BIOS, the ROM, the pad and the
 * version. On narrow screens the menu is a drawer that comes out from the left.
 */
public final class MainActivity extends Activity implements SettingsPanel.Host, Updater.Listener {
    private static final int PICK_ROM = 1, PICK_BIOS = 2;
    private static final String ROM_NAME = "mslug.zip", BIOS_NAME = "neogeo.zip";

    private static final int P_HOME = 0, P_SETTINGS = 1, P_MULTI = 2, P_CREDITS = 3, P_SCORES = 4;
    private static final int E_PLAY = 0, E_BIOS = 1, E_ROM = 2, E_SETTINGS = 3, E_MULTI = 4, E_SCORES = 5, E_CREDITS = 6, E_UPDATE = 7, E_QUIT = 8, ENTRIES = 9;

    private static String entryName(int e) {
        switch (e) {
            case E_PLAY: return L.t("JUGAR", "PLAY");
            case E_BIOS: return L.t("CARGAR BIOS", "LOAD BIOS");
            case E_ROM: return L.t("CARGAR ROM", "LOAD ROM");
            case E_SETTINGS: return L.t("AJUSTES", "SETTINGS");
            case E_MULTI: return L.t("MULTIJUGADOR", "MULTIPLAYER");
            case E_SCORES: return L.t("RÉCORDS", "HIGH SCORES");
            case E_CREDITS: return L.t("CRÉDITOS", "CREDITS");
            case E_UPDATE: return L.t("ACTUALIZAR", "UPDATE") + (Updater.found == null ? "" : " · v" + Updater.found);
            default: return L.t("SALIR", "QUIT");
        }
    }

    private Prefs prefs;
    private FrameLayout content;
    private LinearLayout side, strip;
    private final List<Ui.Entry> entries = new ArrayList<>();
    private int page = -1;
    private TextView note;
    private SettingsPanel settings;
    /** Online rooms (MULTIPLAYER page in online mode). */
    private NetLobby lobby;
    private final Runnable hideNote = () -> {
        if (note != null) note.animate().alpha(0f).setDuration(250).withEndAction(() -> {
            note.setVisibility(View.GONE);
            missingNote();
        });
    };

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        Ui.init(this);
        prefs = new Prefs(this);
        L.apply(prefs);
        setContentView(build());
        showPage(P_HOME);
        Updater.listener = this;
        if (prefs.updates()) Updater.checkOnce();
    }

    @Override
    protected void onDestroy() {
        super.onDestroy();
        if (Updater.listener == this) Updater.listener = null;
    }

    /** News of the updates: notice, option in the menu and help in the settings. */
    @Override
    public void updated(boolean tell) {
        Ui.Entry e = entries.get(E_UPDATE);
        if (Updater.found != null && e.getVisibility() != View.VISIBLE) rebuild(page);
        else if (settings != null) settings.refresh();
        if (tell) note(Updater.status);
    }

    @Override
    protected void onResume() {
        super.onResume();
        // The language may have been changed in the pause of a game.
        if (L.english() != builtEnglish) rebuild(page);
        refresh();
    }

    @Override
    protected void onPause() {
        super.onPause();
        // Stops looking for rooms (starts again on coming back).
        if (lobby != null) {
            lobby.stop();
            lobby = null;
        }
    }

    private int px(float dp) {
        return Ui.px(this, dp);
    }

    // --- Ficheros ---

    /**
     * ROM to use: the imported one or one copied with adb to
     * Android/data/es.mslug.port/files/.
     */
    private File rom() {
        return find(ROM_NAME);
    }

    /** Separate Neo Geo BIOS ({@code neogeo.zip}), if loaded. */
    private File bios() {
        return find(BIOS_NAME);
    }

    private File find(String name) {
        File f = new File(getFilesDir(), name);
        if (f.isFile()) return f;
        File ext = getExternalFilesDir(null);
        if (ext != null) {
            File e = new File(ext, name);
            if (e.isFile()) return e;
        }
        return null;
    }

    /**
     * Names (in lower case, without a folder) of the zip's files; null if it is
     * not a zip.
     */
    private static List<String> zipNames(File f) {
        List<String> out = new ArrayList<>();
        try (ZipFile z = new ZipFile(f)) {
            Enumeration<? extends ZipEntry> en = z.entries();
            while (en.hasMoreElements()) {
                String n = en.nextElement().getName().toLowerCase();
                out.add(n.substring(n.lastIndexOf('/') + 1));
            }
        } catch (Exception e) {
            return null;
        }
        return out;
    }

    /** Whether the list has any Neo Geo BIOS. */
    private static boolean hasBios(List<String> names) {
        if (names == null) return false;
        for (String n : names) {
            if (n.startsWith("sp-") || n.startsWith("uni-bios") || n.contains("bios") || n.startsWith("asia-") || n.startsWith("vs-bios")) {
                return true;
            }
        }
        return false;
    }

    private static boolean hasProgram(List<String> names) {
        if (names == null) return false;
        for (String n : names) if (n.endsWith(".p1") || n.contains("-p1")) return true;
        return false;
    }

    /** Whether the ROM brings the BIOSes inside (then neogeo.zip is not needed). */
    private boolean romHasBios() {
        File r = rom();
        return r != null && hasBios(zipNames(r));
    }

    private boolean ready() {
        return rom() != null && (bios() != null || romHasBios());
    }

    private void pick(int req) {
        Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        i.addCategory(Intent.CATEGORY_OPENABLE);
        i.setType("*/*");
        i.putExtra(Intent.EXTRA_MIME_TYPES, new String[]{"application/zip", "application/x-zip-compressed", "application/octet-stream"});
        try {
            startActivityForResult(i, req);
            note(L.t("Elige el fichero en el diálogo…", "Choose the file in the dialog…"));
        } catch (Exception e) {
            note(L.t("No hay ningún explorador de ficheros para elegir el zip.", "There is no file browser to choose the zip."));
        }
    }

    @Override
    protected void onActivityResult(int req, int res, Intent data) {
        super.onActivityResult(req, res, data);
        if ((req != PICK_ROM && req != PICK_BIOS) || res != RESULT_OK || data == null || data.getData() == null) {
            hideNote.run();
            return;
        }
        Uri uri = data.getData();
        note(req == PICK_ROM ? L.t("Importando la ROM…", "Importing the ROM…") : L.t("Importando las BIOS…", "Importing the BIOS…"));
        new Thread(() -> {
            String msg = importZip(uri, req == PICK_ROM);
            runOnUiThread(() -> {
                refresh();
                note(msg);
            });
        }).start();
    }

    /**
     * Copies the chosen zip and checks its contents; returns the notice to
     * show.
     */
    private String importZip(Uri uri, boolean isRom) {
        String name = isRom ? ROM_NAME : BIOS_NAME;
        File tmp = new File(getFilesDir(), name + ".tmp");
        try (InputStream in = getContentResolver().openInputStream(uri); OutputStream out = new FileOutputStream(tmp)) {
            if (in == null) return L.t("No se pudo leer el fichero.", "The file could not be read.");
            byte[] buf = new byte[1 << 16];
            int n;
            while ((n = in.read(buf)) > 0) out.write(buf, 0, n);
        } catch (Exception e) {
            tmp.delete();
            return L.t("No se pudo leer el fichero: ", "The file could not be read: ") + e.getMessage();
        }
        List<String> names = zipNames(tmp);
        if (names == null) {
            tmp.delete();
            return L.t("El fichero no es un .zip válido.", "The file is not a valid .zip.");
        }
        if (isRom && !hasProgram(names)) {
            tmp.delete();
            return L.t("Ese zip no es un romset de Metal Slug: no tiene el programa del juego (*.p1).", "That zip is not a Metal Slug romset: it does not have the game program (*.p1).");
        }
        if (!isRom && !hasBios(names)) {
            tmp.delete();
            return L.t("Ese zip no contiene las BIOS de la Neo Geo: busca tu neogeo.zip.", "That zip does not contain the Neo Geo BIOS: look for your neogeo.zip.");
        }
        File dst = new File(getFilesDir(), name);
        if (!tmp.renameTo(dst)) return L.t("No se pudo guardar el fichero.", "The file could not be saved.");
        if (isRom) {
            return hasBios(names) || bios() != null ? L.t("ROM cargada: ¡a jugar!", "ROM loaded: ready to play!")
                    : L.t("ROM cargada. Faltan las BIOS de la Neo Geo: usa CARGAR BIOS con tu neogeo.zip.", "ROM loaded. The Neo Geo BIOS is missing: use LOAD BIOS with your neogeo.zip.");
        }
        return rom() != null ? L.t("BIOS cargadas: ¡a jugar!", "BIOS loaded: ready to play!") : L.t("BIOS cargadas. Ahora usa CARGAR ROM con tu mslug.zip.", "BIOS loaded. Now use LOAD ROM with your mslug.zip.");
    }

    private void play() {
        File r = rom();
        Intent i = new Intent(this, GameActivity.class);
        i.putExtra(GameActivity.EXTRA_ROM, r.getAbsolutePath());
        File b = bios();
        if (b != null) i.putExtra(GameActivity.EXTRA_BIOS, b.getAbsolutePath());
        startActivity(i);
    }

    // --- Ajustes ---

    @Override
    public void changed(int row) {
        if (row == SettingsPanel.R_LANG) {
            L.apply(prefs);
            rebuild(P_SETTINGS);
            settings.reveal(SettingsPanel.R_LANG);
        } else if (row == SettingsPanel.R_CHECK) {
            Updater.check(true);
        }
    }

    @Override
    public void editControls() {
        startActivity(new Intent(this, ControlsEditorActivity.class));
    }

    // --- Interfaz ---

    /** Language the screen was built with. */
    private boolean builtEnglish;

    /** Rebuilds the screen (the language changed) on page {@code p}. */
    private void rebuild(int p) {
        page = -1;
        entries.clear();
        setContentView(build());
        showPage(p);
        refreshStrip();
    }

    private View build() {
        builtEnglish = L.english();
        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(Color.rgb(20, 16, 24));
        root.addView(new Backdrop(this));

        LinearLayout col = new LinearLayout(this);
        col.setOrientation(LinearLayout.VERTICAL);
        root.addView(col, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        FrameLayout body = new FrameLayout(this);
        col.addView(body, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
        strip = new LinearLayout(this);
        strip.setOrientation(LinearLayout.VERTICAL);
        col.addView(strip);

        side = buildSide();
        content = new FrameLayout(this);
        int sideW = Math.min(px(330), Math.round(getResources().getDisplayMetrics().widthPixels * 0.38f));
        LinearLayout row = new LinearLayout(this);
        LinearLayout.LayoutParams sp = new LinearLayout.LayoutParams(sideW, ViewGroup.LayoutParams.MATCH_PARENT);
        sp.setMargins(px(14), px(12), 0, px(10));
        row.addView(side, sp);
        LinearLayout.LayoutParams cp = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1);
        cp.setMargins(px(12), px(12), px(14), px(10));
        row.addView(content, cp);
        body.addView(row);

        // Notice, above the strip on the right (as on PC).
        note = Ui.text(this, "", 15, Ui.TEXT, Ui.regular());
        note.setPadding(px(22), px(10), px(16), px(10));
        note.setMaxWidth(px(440));
        note.setBackground(new NoteBg());
        note.setVisibility(View.GONE);
        FrameLayout.LayoutParams np = new FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM | Gravity.END);
        np.setMargins(px(16), 0, px(16), px(14));
        body.addView(note, np);

        // Android 15 draws edge to edge: margin for the system bars.
        root.setOnApplyWindowInsetsListener((v, in) -> {
            android.graphics.Insets i = in.getInsets(android.view.WindowInsets.Type.systemBars()
                    | android.view.WindowInsets.Type.displayCutout());
            col.setPadding(i.left, i.top, i.right, i.bottom);
            return in;
        });
        return root;
    }

    /** Side plate: hazard strip, title and options. */
    private LinearLayout buildSide() {
        LinearLayout s = new LinearLayout(this);
        s.setOrientation(LinearLayout.VERTICAL);
        s.setBackground(new Ui.Plate(this, Ui.PLATE, false));
        int b = Math.max(2, px(3)), sh = Math.max(3, b * 3);
        s.setPadding(b, b, b + sh, b + sh);

        // In landscape the height is tight: the title and the options are
        // adjusted so that everything fits without scrolling.
        float hDp = getResources().getDisplayMetrics().heightPixels / getResources().getDisplayMetrics().density;
        boolean tall = hDp >= 520, tiny = hDp < 395;
        Ui.Hazard band = new Ui.Hazard(this, 12, true);
        s.addView(band, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, px(tall ? 32 : tiny ? 20 : 26)));

        LinearLayout in = new LinearLayout(this);
        in.setOrientation(LinearLayout.VERTICAL);
        in.setPadding(px(18), px(tall ? 14 : 8), px(14), px(tall ? 14 : 6));
        s.addView(in, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));

        if (tall) {
            in.addView(Ui.title(this, 44));
        } else {
            in.addView(new Ui.Stencil(this, "METAL SLUG", 30),
                    new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        }
        TextView sub = Ui.text(this, L.t("PORT 1:1 A RUST", "1:1 PORT TO RUST"), tall ? 16 : 13, Ui.KHAKI, Ui.bold());
        sub.setLetterSpacing(0.1f);
        sub.setPadding(px(3), px(tall ? 4 : 2), 0, px(tall ? 10 : 6));
        if (!tiny) in.addView(sub);

        View rule = new View(this);
        rule.setBackgroundColor(Ui.BORDER);
        LinearLayout.LayoutParams rp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, Math.max(1, px(2)));
        rp.bottomMargin = px(tall ? 10 : 6);
        in.addView(rule, rp);
        // The options share the height left (between 24 and 46 dp each).
        LinearLayout list = new LinearLayout(this);
        list.setOrientation(LinearLayout.VERTICAL);
        in.addView(list, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
        list.addOnLayoutChangeListener((v, l, t, r, bt, ol, ot, or, ob) -> {
            int eh = Math.max(px(24), Math.min(px(46), (bt - t) / (Updater.found == null ? ENTRIES - 1 : ENTRIES) - px(2)));
            for (Ui.Entry e : entries) {
                LinearLayout.LayoutParams lp = (LinearLayout.LayoutParams) e.getLayoutParams();
                if (lp.height != eh) {
                    lp.height = eh;
                    v.post(e::requestLayout);
                }
            }
        });

        for (int i = 0; i < ENTRIES; i++) {
            Ui.Entry e = new Ui.Entry(this, entryName(i));
            final int k = i;
            e.setOnClickListener(v -> onEntry(k));
            // The bar follows the focus (d-pad or keyboard).
            e.setOnFocusChangeListener((v, f) -> {
                if (f) selectEntry(k);
            });
            LinearLayout.LayoutParams ep = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, px(34));
            ep.bottomMargin = px(2);
            if (k == E_UPDATE && Updater.found == null) e.setVisibility(View.GONE);
            list.addView(e, ep);
            entries.add(e);
        }
        return s;
    }

    /** Options that need the ROM and the BIOSes loaded. */
    private static boolean needsFiles(int k) {
        return k == E_PLAY || k == E_MULTI || k == E_SCORES;
    }

    /** Locks what needs the files while any is missing. */
    private void lockEntries() {
        boolean ok = ready(), was = !entries.get(E_PLAY).locked();
        for (int i = 0; i < entries.size(); i++) entries.get(i).setLocked(!ok && needsFiles(i));
        if (ok != was && page == P_HOME) selectEntry(homeEntry());
        // Nothing is missing now: remove the notice.
        if (ok && !was) {
            note.removeCallbacks(hideNote);
            note.setVisibility(View.GONE);
        }
    }

    /** Option selected at the start: play or the missing file. */
    private int homeEntry() {
        return ready() ? E_PLAY : rom() == null ? E_ROM : E_BIOS;
    }

    private void onEntry(int k) {
        if (needsFiles(k) && !ready()) {
            note(rom() == null
                    ? L.t("No hay ROM: usa CARGAR ROM con tu mslug.zip.", "No ROM: use LOAD ROM with your mslug.zip.")
                    : L.t("Faltan las BIOS de la Neo Geo: usa CARGAR BIOS con tu neogeo.zip.", "The Neo Geo BIOS is missing: use LOAD BIOS with your neogeo.zip."));
            lockEntries();
            return;
        }
        switch (k) {
            case E_PLAY:
                play();
                return;
            case E_BIOS:
                pick(PICK_BIOS);
                break;
            case E_ROM:
                pick(PICK_ROM);
                break;
            case E_SETTINGS:
                showPage(P_SETTINGS);
                break;
            case E_MULTI:
                showPage(P_MULTI);
                break;
            case E_SCORES:
                showPage(P_SCORES);
                break;
            case E_CREDITS:
                showPage(P_CREDITS);
                break;
            case E_UPDATE:
                Updater.install(this);
                break;
            case E_QUIT:
                finishAndRemoveTask();
                return;
            default:
                break;
        }
    }

    private void selectEntry(int k) {
        for (int i = 0; i < entries.size(); i++) entries.get(i).setSelected(i == k);
    }

    private void showPage(int p) {
        if (lobby != null) {
            lobby.stop();
            lobby = null;
        }
        lobbyLayer = null;
        page = p;
        // Phone in landscape: with a page open the menu steps aside so that the
        // page uses the full width (the cross or back returns).
        side.setVisibility(Ui.low(this) && p != P_HOME ? View.GONE : View.VISIBLE);
        content.removeAllViews();
        settings = null;
        View v;
        switch (p) {
            case P_SETTINGS:
                v = buildSettings();
                selectEntry(E_SETTINGS);
                break;
            case P_MULTI:
                v = buildMulti();
                selectEntry(E_MULTI);
                break;
            case P_SCORES:
                v = buildScores();
                selectEntry(E_SCORES);
                break;
            case P_CREDITS:
                v = buildCredits();
                selectEntry(E_CREDITS);
                break;
            default:
                v = buildHome();
                selectEntry(homeEntry());
                break;
        }
        v.setAlpha(0f);
        v.setTranslationX(px(24));
        content.addView(v, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        v.animate().alpha(1f).translationX(0).setDuration(220);
    }

    /** Plate of a page: title, close cross and thin hazard strip. */
    private LinearLayout pagePlate(String title, String tag) {
        LinearLayout p = new LinearLayout(this);
        p.setOrientation(LinearLayout.VERTICAL);
        p.setBackground(new Ui.Plate(this, Ui.PLATE, true));
        int b = Math.max(2, px(3)), sh = Math.max(3, b * 3);
        p.setPadding(b + px(18), b + px(10), b + sh + px(18), b + sh + px(10));
        LinearLayout head = new LinearLayout(this);
        head.setGravity(Gravity.CENTER_VERTICAL);
        TextView t = Ui.fit(this, title, Ui.low(this) ? 24 : 30, 14, Ui.ACCENT, Ui.stencil());
        head.addView(t, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
        if (tag != null) head.addView(Ui.chip(this, tag, Ui.KHAKI));
        head.addView(Ui.close(this, () -> showPage(P_HOME)));
        p.addView(head);
        View band = Ui.band(this);
        LinearLayout.LayoutParams rp = (LinearLayout.LayoutParams) band.getLayoutParams();
        rp.setMargins(0, px(7), 0, px(8));
        p.addView(band, rp);
        return p;
    }

    /**
     * Home: only the landscape, as on PC (the state goes in the strip at the
     * bottom).
     */
    private View buildHome() {
        return new View(this);
    }

    private static String mb(File f) {
        return Math.max(1, (f.length() + 512 * 1024) / (1024 * 1024)) + " MB";
    }

    private View buildSettings() {
        LinearLayout p = pagePlate(L.t("AJUSTES", "SETTINGS"), null);
        boolean roomy = Ui.widthDp(this) >= 760;
        settings = new SettingsPanel(this, prefs, this, roomy, false, DebugOpts.ON);
        p.addView(settings, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
        return p;
    }

    private View buildMulti() {
        LinearLayout p = pagePlate(L.t("MULTIJUGADOR", "MULTIPLAYER"), prefs.mode() == Prefs.MODE_NET ? "BETA" : null);
        // Game mode: three buttons at the top.
        String[] names = {L.t("UN JUGADOR", "ONE PLAYER"), L.t("DOS JUGADORES", "TWO PLAYERS"), L.t("EN RED", "ONLINE")};
        LinearLayout modes = new LinearLayout(this);
        for (int i = 0; i < names.length; i++) {
            final int m = i;
            boolean sel = prefs.mode() == i;
            TextView b = Ui.fit(this, names[i], 16, 9, sel ? Ui.INK : Ui.TEXT, Ui.bold());
            b.setGravity(Gravity.CENTER);
            b.setPadding(px(8), px(9), px(8), px(9));
            b.setBackground(sel ? new Ui.Solid(Ui.ACCENT, Ui.ACCENT, 0) : new Ui.Solid(Ui.ROW, Ui.BORDER, Math.max(1, px(1.5f))));
            b.setClickable(true);
            b.setFocusable(true);
            Ui.pressable(b);
            b.setOnClickListener(v -> {
                prefs.put("mode", m);
                showPage(P_MULTI);
                refreshStrip();
            });
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1);
            if (i > 0) lp.leftMargin = px(6);
            modes.addView(b, lp);
        }
        p.addView(modes);
        if (prefs.mode() == Prefs.MODE_NET) {
            lobby = new NetLobby(this, prefs, new NetLobby.Host() {
                @Override
                public File rom() {
                    return ready() ? MainActivity.this.rom() : null;
                }

                @Override
                public File bios() {
                    return MainActivity.this.bios();
                }

                @Override
                public void note(String msg) {
                    MainActivity.this.note(msg);
                }

                @Override
                public void startNet(long net) {
                    playNet(net);
                }

                @Override
                public void layer(View v) {
                    MainActivity.this.layer(v);
                }
            });
            p.addView(lobby.build(), new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
            return p;
        }
        ScrollView sc = new ScrollView(this);
        LinearLayout in = new LinearLayout(this);
        in.setOrientation(LinearLayout.VERTICAL);
        sc.addView(in);
        p.addView(sc, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
        String desc = prefs.mode() == Prefs.MODE_LOCAL
                ? L.t("El primer mando es el jugador 1 y el segundo, el jugador 2. Los controles táctiles son siempre del jugador 1.", "The first gamepad is player 1 and the second is player 2. The touch controls are always player 1.")
                : L.t("Marco con los controles táctiles o el primer mando.", "You play as Marco, with the touch controls or the first gamepad.");
        TextView d = Ui.text(this, desc, 15, Ui.HINT, Ui.regular());
        d.setPadding(0, px(10), 0, 0);
        in.addView(d);
        in.addView(Ui.section(this, L.t("Mandos conectados", "Connected gamepads")));
        List<String> pads = SettingsPanel.pads();
        if (pads.isEmpty()) {
            in.addView(Ui.text(this, L.t("Ninguno: conecta un mando por Bluetooth o USB.", "None: connect a gamepad over Bluetooth or USB."), 15, Ui.HINT, Ui.regular()));
        } else {
            for (int i = 0; i < pads.size(); i++) {
                in.addView(Ui.text(this, L.t("Jugador ", "Player ") + (i + 1) + ": " + pads.get(i), 16, Ui.TEXT, Ui.regular()));
            }
        }
        // The buttons and how each player joins.
        in.addView(Ui.section(this, L.t("Botones", "Buttons")));
        String[][] keys = {
                {"A", L.t("Disparar", "Shoot")}, {"B", L.t("Saltar", "Jump")}, {"C", L.t("Granada", "Grenade")},
                {"START", L.t("Empezar o unirse a la partida", "Start or join the game")},
                {L.t("MONEDA", "COIN"), L.t("Meter un crédito", "Insert a credit")}};
        for (String[] k : keys) {
            LinearLayout line = new LinearLayout(this);
            line.setGravity(Gravity.CENTER_VERTICAL);
            line.setPadding(0, px(3), 0, px(3));
            TextView key = Ui.chip(this, k[0], Ui.ACCENT);
            key.setMinWidth(px(74));
            key.setGravity(Gravity.CENTER);
            line.addView(key);
            TextView what = Ui.text(this, k[1], 16, Ui.TEXT, Ui.regular());
            what.setPadding(px(12), 0, 0, 0);
            line.addView(what);
            in.addView(line);
        }
        if (prefs.mode() == Prefs.MODE_LOCAL) {
            TextView j2 = Ui.text(this, L.t("El jugador 2 entra pulsando START en su mando con la partida en marcha.", "Player 2 joins by pressing START on their gamepad during the game."), 15, Ui.HINT, Ui.regular());
            j2.setPadding(0, px(10), 0, 0);
            in.addView(j2);
        }
        return p;
    }

    /** Room page, on top of the multiplayer one. */
    private View lobbyLayer;

    private void layer(View v) {
        if (lobbyLayer != null) content.removeView(lobbyLayer);
        lobbyLayer = v;
        // What is underneath can neither be seen nor focused.
        View under = content.getChildAt(0);
        if (under != null) under.setVisibility(v == null ? View.VISIBLE : View.INVISIBLE);
        if (v != null) content.addView(v, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
    }

    /** High score table: the one saved on playing, or the default one. */
    private View buildScores() {
        LinearLayout p = pagePlate(L.t("RÉCORDS", "HIGH SCORES"), null);
        ScoresView v = new ScoresView(this);
        p.addView(v, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
        TextView help = Ui.fit(this, L.t("Se guardan solos al jugar y salen también en la tabla del propio juego (no en red).", "Saved automatically as you play, and shown in the game's own table too (not online)."), 13, 9, Ui.HINT, Ui.regular());
        help.setPadding(px(8), px(6), px(8), 0);
        p.addView(help);
        File r = ready() ? rom() : null, b = bios();
        String path = GameActivity.scoresFile(this).getAbsolutePath();
        new Thread(() -> {
            String t = Native.scoresTable(path, r == null ? null : r.getAbsolutePath(), b == null ? null : b.getAbsolutePath());
            runOnUiThread(() -> v.set(t));
        }, "mslug-scores").start();
        return p;
    }

    /** The ten scores: rank, name and points, spread over the available height. */
    private static final class ScoresView extends View {
        private final Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
        private String[][] rows;

        ScoresView(android.content.Context c) {
            super(c);
        }

        void set(String table) {
            List<String[]> l = new ArrayList<>();
            for (String line : table.split("\n")) {
                String[] f = line.split("\t", -1);
                if (f.length == 3) l.add(f);
            }
            rows = l.toArray(new String[0][]);
            invalidate();
        }

        private void cell(Canvas c, String t, float x, float y, float h, Paint.Align al) {
            Paint.FontMetrics fm = p.getFontMetrics();
            p.setTextAlign(al);
            c.drawText(t, x, y + (h - (fm.descent - fm.ascent)) / 2 - fm.ascent, p);
        }

        @Override
        protected void onDraw(Canvas c) {
            float w = getWidth(), d = getResources().getDisplayMetrics().density;
            if (rows == null || rows.length == 0) {
                p.setTypeface(Ui.regular());
                p.setTextSize(16 * d);
                p.setColor(Ui.HINT);
                cell(c, rows == null ? L.t("Leyendo…", "Reading…") : L.t("Carga la ROM para ver la tabla.", "Load the ROM to see the table."), w / 2, 0, getHeight(), Paint.Align.CENTER);
                return;
            }
            float h = Math.min(40 * d, getHeight() / (rows.length + 1f)), pad = 14 * d;
            p.setTypeface(Ui.bold());
            p.setTextSize(Math.min(14 * d, h * 0.6f));
            p.setColor(Ui.KHAKI);
            cell(c, L.t("PUESTO", "RANK"), pad, 0, h, Paint.Align.LEFT);
            cell(c, L.t("NOMBRE", "NAME"), w * 0.36f, 0, h, Paint.Align.LEFT);
            cell(c, L.t("PUNTOS", "SCORE"), w - pad, 0, h, Paint.Align.RIGHT);
            for (int i = 0; i < rows.length; i++) {
                float y = (i + 1) * h;
                p.setColor(i == 0 ? Color.argb(230, 58, 50, 22) : i % 2 == 0 ? Ui.ROW : Color.argb(120, 34, 36, 26));
                c.drawRect(0, y, w, y + h - 2, p);
                p.setTypeface(i == 0 ? Ui.stencil() : Ui.bold());
                p.setTextSize(Math.min(20 * d, h * 0.66f));
                p.setColor(i == 0 ? Ui.ACCENT : Ui.TEXT);
                cell(c, rows[i][0], pad, y, h - 2, Paint.Align.LEFT);
                cell(c, rows[i][2].isEmpty() ? "---" : rows[i][2], w * 0.36f, y, h - 2, Paint.Align.LEFT);
                cell(c, rows[i][1], w - pad, y, h - 2, Paint.Align.RIGHT);
            }
        }
    }

    /** Starts an online game (beta) with the room's settings. */
    private void playNet(long net) {
        File r = rom();
        if (r == null || !ready()) {
            Native.netLeave(net);
            note(L.t("Faltan la ROM o las BIOS.", "The ROM or the BIOS is missing."));
            return;
        }
        Intent i = new Intent(this, GameActivity.class);
        i.putExtra(GameActivity.EXTRA_ROM, r.getAbsolutePath());
        File b = bios();
        if (b != null) i.putExtra(GameActivity.EXTRA_BIOS, b.getAbsolutePath());
        i.putExtra(GameActivity.EXTRA_NET, net);
        startActivity(i);
    }

    /**
     * Text of the credits (the PC one), in Spanish and English: 0 = title, 1 =
     * section, 2 = line, 3 = gap.
     */
    private static final Object[][] CREDITS = {
            {0, "METAL SLUG", "METAL SLUG"}, {2, "Super Vehicle-001", "Super Vehicle-001"}, {3, "", ""},
            {1, "JUEGO ORIGINAL", "ORIGINAL GAME"}, {2, "Nazca Corporation · 1996", "Nazca Corporation · 1996"}, {2, "Publicado por SNK", "Published by SNK"}, {3, "", ""},
            {1, "PORT", "PORT"}, {2, "Decompilación y port", "Decompilation and port"}, {2, "Santitub", "Santitub"}, {3, "", ""},
            {1, "BETA TESTERS", "BETA TESTERS"}, {2, "RetroPeri", "RetroPeri"}, {3, "", ""},
            {1, "TECNOLOGÍA", "TECHNOLOGY"}, {2, "Rust · Android · JNI", "Rust · Android · JNI"}, {2, "miniz_oxide · cargo-ndk", "miniz_oxide · cargo-ndk"}, {3, "", ""},
            {1, "LETRAS DEL MENÚ", "MENU FONTS"}, {2, "Barlow Condensed (OFL)", "Barlow Condensed (OFL)"}, {2, "The Barlow Project Authors", "The Barlow Project Authors"},
            {2, "Black Ops One (OFL)", "Black Ops One (OFL)"}, {2, "The Black-Ops Project Authors", "The Black-Ops Project Authors"}, {3, "", ""},
            {1, "AGRADECIMIENTOS", "THANKS TO"}, {2, "MAME y la NeoGeo Development Wiki", "MAME and the NeoGeo Development Wiki"}, {2, "por documentar el hardware", "for documenting the hardware"}, {3, "", ""},
            {1, "AVISO", "NOTICE"}, {2, "Metal Slug es una marca de SNK.", "Metal Slug is a trademark of SNK."}, {2, "Proyecto sin ánimo de lucro", "Non-profit project"},
            {2, "y sin relación con SNK.", "not affiliated with SNK."}, {2, "Las ROM no se distribuyen:", "ROMs are not distributed:"}, {2, "usa las tuyas.", "use your own."}, {3, "", ""}, {3, "", ""},
            {0, "GRACIAS POR JUGAR", "THANKS FOR PLAYING"},
    };

    private View buildCredits() {
        LinearLayout p = pagePlate(L.t("CRÉDITOS", "CREDITS"), null);
        p.addView(new CreditsView(this), new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
        TextView help = Ui.text(this, L.t("Arrastra para avanzar o retroceder.", "Drag to move forward or back."), 13, Ui.HINT, Ui.regular());
        help.setPadding(px(8), px(6), px(8), 0);
        p.addView(help);
        return p;
    }

    /**
     * Roll of the credits (like the PC one): rises slowly and starts again;
     * fades on entering and leaving. Lines that do not fit the width are
     * shrunk.
     */
    private static final class CreditsView extends View {
        private final Paint[] paints = new Paint[3];
        private final float[] sizes = new float[3];
        private float manual, lastY;
        private boolean started;
        private final double t0 = Ui.secs();

        CreditsView(android.content.Context c) {
            super(c);
            float[] sp = {40, 19, 19};
            for (int i = 0; i < 3; i++) {
                sizes[i] = android.util.TypedValue.applyDimension(android.util.TypedValue.COMPLEX_UNIT_SP, sp[i], getResources().getDisplayMetrics());
                paints[i] = new Paint(Paint.ANTI_ALIAS_FLAG);
                paints[i].setTypeface(i == 2 ? Ui.regular() : Ui.stencil());
            }
        }

        @Override
        public boolean onTouchEvent(android.view.MotionEvent e) {
            switch (e.getActionMasked()) {
                case android.view.MotionEvent.ACTION_DOWN:
                    lastY = e.getY();
                    getParent().requestDisallowInterceptTouchEvent(true);
                    return true;
                case android.view.MotionEvent.ACTION_MOVE:
                    manual += lastY - e.getY();
                    lastY = e.getY();
                    return true;
                default:
                    return true;
            }
        }

        /** Height of a line of type {@code st}. */
        private float lineHeight(int st) {
            float d = getResources().getDisplayMetrics().density;
            if (st == 3) return 28 * d;
            Paint.FontMetrics fm = paints[st].getFontMetrics();
            return fm.descent - fm.ascent + (st == 2 ? 3 : 8) * d;
        }

        @Override
        protected void onDraw(Canvas c) {
            float w = getWidth(), h = getHeight(), d = getResources().getDisplayMetrics().density;
            float total = 0;
            for (int i = 0; i < 3; i++) paints[i].setTextSize(sizes[i]);
            for (Object[] cr : CREDITS) total += lineHeight((Integer) cr[0]);
            float span = total + h;
            // On opening, the title already starts at a third of the height
            // instead of fading in at the bottom, next to the notice below.
            if (!started && h > 0) {
                started = true;
                manual += h * 0.68f;
            }
            double at = ((Ui.secs() - t0) * 36 * d + manual) % span;
            float y = (float) (h - (at < 0 ? at + span : at)), fadeH = Math.min(56 * d, h / 4);
            c.save();
            c.clipRect(0, 0, w, h);
            for (Object[] cr : CREDITS) {
                int st = (Integer) cr[0];
                String text = L.t((String) cr[1], (String) cr[2]);
                float lh = lineHeight(st);
                if (y + lh >= 0 && y <= h && !text.isEmpty()) {
                    float mid = y + lh / 2f;
                    float a = Math.max(0f, Math.min(1f, Math.min(mid / fadeH, (h - mid) / fadeH)));
                    Paint p = paints[st];
                    float base = y - p.getFontMetrics().ascent, tw = p.measureText(text), room = w - 16 * d;
                    if (tw > room) {
                        p.setTextSize(sizes[st] * room / tw);
                        tw = p.measureText(text);
                    }
                    float x = (w - tw) / 2f;
                    if (st == 0) {
                        Ui.Stencil.draw(c, p, text, x, base, a);
                    } else {
                        p.setColor(Ui.fade(st == 1 ? Ui.ACCENT : Ui.TEXT, a));
                        c.drawText(text, x, base, p);
                    }
                    p.setTextSize(sizes[st]);
                }
                y += lh;
            }
            c.restore();
            postInvalidateOnAnimation();
        }
    }

    // --- Bottom strip ---

    private void refresh() {
        Preview.configure(this, ready() ? rom() : null, bios());
        // Without the files there are no rooms or high scores to show.
        if (!ready() && (page == P_MULTI || page == P_SCORES)) showPage(P_HOME);
        refreshStrip();
        // (with the room page open nothing is touched)
        if (page == P_MULTI && lobbyLayer == null) showPage(page);
        else if (settings != null) settings.refresh();
        missingNote();
    }

    private void refreshStrip() {
        lockEntries();
        strip.removeAllViews();
        strip.addView(Ui.band(this));
        HorizontalScrollView hs = new HorizontalScrollView(this);
        hs.setHorizontalScrollBarEnabled(false);
        hs.setBackgroundColor(Ui.STRIP);
        LinearLayout row = new LinearLayout(this);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(px(16), px(7), px(16), px(7));
        hs.addView(row);
        strip.addView(hs, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        File r = rom(), b = bios();
        boolean inside = romHasBios();
        List<String> pads = SettingsPanel.pads();
        stripItem(row, "BIOS", b != null ? b.getName() : inside ? L.t("En la ROM", "In the ROM") : L.t("No encontrado", "Not found"), b != null || inside ? Ui.OK : Ui.ACCENT);
        stripItem(row, "ROM", r != null ? r.getName() + " · " + mb(r) : L.t("No encontrado", "Not found"), r != null ? Ui.OK : Ui.ACCENT);
        stripItem(row, L.t("MANDO", "PAD"), pads.isEmpty() ? L.t("Táctil", "Touch") : pads.size() == 1 ? pads.get(0) : pads.get(0) + " · " + pads.get(1), pads.isEmpty() ? Ui.HINT : Ui.OK);
        // KHAKI and not HINT: hardly readable on the dark strip.
        TextView ver = Ui.text(this, (BuildConfig.VERSION_NAME.equals("dev") ? "" : "v") + BuildConfig.VERSION_NAME + " · Android", 13, Ui.KHAKI, Ui.regular());
        ver.setPadding(px(12), 0, 0, 0);
        row.addView(ver);
    }

    private void stripItem(LinearLayout row, String chip, String value, int dot) {
        TextView c = Ui.text(this, chip, 12, Ui.INK, Ui.bold());
        c.setLetterSpacing(0.1f);
        c.setPadding(px(5), px(2), px(5), px(2));
        c.setBackgroundColor(Ui.KHAKI);
        row.addView(c);
        View d = Ui.dot(this, dot);
        LinearLayout.LayoutParams dp = (LinearLayout.LayoutParams) d.getLayoutParams();
        dp.leftMargin = px(8);
        dp.rightMargin = px(6);
        row.addView(d, dp);
        TextView v = Ui.text(this, value, 14, Ui.TEXT, Ui.regular());
        v.setPadding(0, 0, px(22), 0);
        row.addView(v);
    }

    /** On the home page, if files are missing, the notice stays (as on PC). */
    private void missingNote() {
        if (page != P_HOME || ready() || note.getVisibility() == View.VISIBLE) return;
        note.removeCallbacks(hideNote);
        note.setText(rom() == null
                ? L.t("No hay ROM: usa CARGAR ROM y elige tu mslug.zip (las ROM no se incluyen: usa las tuyas).", "No ROM: use LOAD ROM and choose your mslug.zip (ROMs are not included: use your own).")
                : L.t("Faltan las BIOS de la Neo Geo: usa CARGAR BIOS y elige tu neogeo.zip.", "The Neo Geo BIOS is missing: use LOAD BIOS and choose your neogeo.zip."));
        note.animate().cancel();
        note.setAlpha(1f);
        note.setTranslationX(0);
        note.setVisibility(View.VISIBLE);
    }

    /** Notice at the bottom right (6 s), with a hazard strip on the left. */
    private void note(String msg) {
        boolean shown = note.getVisibility() == View.VISIBLE && note.getTranslationX() == 0;
        note.removeCallbacks(hideNote);
        note.setText(msg);
        note.animate().cancel();
        note.setVisibility(View.VISIBLE);
        note.setAlpha(1f);
        // Already in view (a download in progress): only the text changes.
        if (!shown) {
            note.setTranslationX(px(60));
            note.animate().translationX(0).setDuration(250);
        }
        note.postDelayed(hideNote, 6000);
    }

    /** Background of the notice. */
    private final class NoteBg extends android.graphics.drawable.Drawable {
        private final android.graphics.Paint p = new android.graphics.Paint();

        @Override
        public void draw(android.graphics.Canvas c) {
            android.graphics.Rect r = getBounds();
            p.setColor(Color.argb(240, 20, 21, 14));
            c.drawRect(r, p);
            p.setColor(Ui.BORDER);
            float b = Math.max(1, px(1.5f));
            p.setStyle(android.graphics.Paint.Style.STROKE);
            p.setStrokeWidth(b);
            c.drawRect(r.left + b / 2, r.top + b / 2, r.right - b / 2, r.bottom - b / 2, p);
            p.setStyle(android.graphics.Paint.Style.FILL);
            float w = px(8), s = px(6);
            c.save();
            c.clipRect(r.left, r.top, r.left + w, r.bottom);
            c.drawColor(Ui.INK);
            p.setColor(Ui.ACCENT);
            for (float y = r.top - w; y < r.bottom + w; y += 2 * s) {
                android.graphics.Path path = new android.graphics.Path();
                path.moveTo(r.left, y + w);
                path.lineTo(r.left + w, y);
                path.lineTo(r.left + w, y + s);
                path.lineTo(r.left, y + w + s);
                path.close();
                c.drawPath(path, p);
            }
            c.restore();
        }

        @Override public void setAlpha(int a) {}
        @Override public void setColorFilter(android.graphics.ColorFilter f) {}
        @Override public int getOpacity() { return android.graphics.PixelFormat.TRANSLUCENT; }
    }

    // --- Teclas ---

    @Override
    public void onBackPressed() {
        if (lobby != null && lobby.back()) return;
        if (page != P_HOME) showPage(P_HOME);
        else super.onBackPressed();
    }

    @Override
    public void onWindowFocusChanged(boolean has) {
        super.onWindowFocusChanged(has);
        if (has) hideBars();
    }

    /** Full screen: in landscape all the height is needed. */
    private void hideBars() {
        android.view.WindowInsetsController c = getWindow().getInsetsController();
        if (c != null) {
            c.hide(android.view.WindowInsets.Type.systemBars());
            c.setSystemBarsBehavior(android.view.WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
        }
    }

    /** Pixel art background landscape, cropped to cover the screen. */
    static final class Backdrop extends View {
        private final android.graphics.Bitmap bmp;
        private final android.graphics.Paint p = new android.graphics.Paint();
        private final android.graphics.Rect src = new android.graphics.Rect(), dst = new android.graphics.Rect();

        Backdrop(android.content.Context c) {
            super(c);
            android.graphics.BitmapFactory.Options o = new android.graphics.BitmapFactory.Options();
            o.inScaled = false;
            bmp = android.graphics.BitmapFactory.decodeResource(c.getResources(), R.drawable.background, o);
            p.setFilterBitmap(false);
        }

        @Override
        protected void onDraw(android.graphics.Canvas c) {
            if (bmp == null) return;
            int w = getWidth(), h = getHeight(), bw = bmp.getWidth(), bh = bmp.getHeight();
            float s = Math.max(w / (float) bw, h / (float) bh);
            int sw = Math.round(w / s), sh = Math.round(h / s);
            // Centred horizontally, stuck to the bottom (the ground and the
            // tanks).
            int x0 = (bw - sw) / 2, y0 = bh - sh;
            src.set(x0, y0, x0 + sw, y0 + sh);
            dst.set(0, 0, w, h);
            c.drawBitmap(bmp, src, dst, p);
            // Dark veil so that the plates can be read.
            c.drawColor(Color.argb(70, 8, 6, 12));
        }
    }
}
