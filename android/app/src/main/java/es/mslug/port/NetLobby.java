package es.mslug.port;

import android.app.Activity;
import android.graphics.Color;
import android.net.wifi.WifiManager;
import android.os.Handler;
import android.os.Looper;
import android.text.InputFilter;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.io.File;
import java.util.ArrayList;
import java.util.List;

/**
 * Online multiplayer (beta): rooms of the local network with their settings,
 * page to configure one's own room and wait for the second player. Whoever
 * joins plays with the room's settings; on leaving the game their own come back
 * (the online game does not save them).
 */
final class NetLobby {
    interface Host {
        File rom();
        File bios();
        void note(String msg);
        /**
         * Starts the online game ({@code net} of {@link Native#hostPoll}/{@link
         * Native#joinTake}).
         */
        void startNet(long net);
        /**
         * Puts {@code layer} over the whole page, without moving (null =
         * removes it).
         */
        void layer(View layer);
    }

    /** Room found. */
    private static final class Room {
        String name, addr;
        int problem;
        int[] settings = new int[7];
    }

    private static final int[] LIVES = {0, 1, 2, 3, 5, 9, 99};
    private static final int[] DELAYS = {2, 3, 4, 6, 8, 10};
    /** Region of the room: BIOS, Europe, USA, Japan. */
    private static final int[] REGIONS = {0, 3, 2, 1};

    /** Digest of the ROM and the BIOS (slow to load: it is kept). */
    private static String fpKey;
    private static long fp;

    private final Activity a;
    private final Prefs prefs;
    private final Host host;
    private final Handler ui = new Handler(Looper.getMainLooper());
    private long browser, room, join;
    private boolean running;
    /**
     * Without it, many phones drop broadcast packets (the room searches) on
     * Wi-Fi: the room is seen on and off or not at all.
     */
    private WifiManager.MulticastLock lock;
    private final List<Room> rooms = new ArrayList<>();
    private int sel;
    /** Last list of rooms shown (null = none yet). */
    private String shown;
    private LinearLayout list, details;
    private TextView joinBtn, status;
    /** Page open on top of the list (configuring the room or waiting). */
    private View layer;

    NetLobby(Activity a, Prefs prefs, Host host) {
        this.a = a;
        this.prefs = prefs;
        this.host = host;
    }

    private int px(float dp) {
        return Ui.px(a, dp);
    }

    /** List of rooms (left), settings of the chosen one (right) and buttons. */
    View build() {
        LinearLayout col = new LinearLayout(a);
        col.setOrientation(LinearLayout.VERTICAL);
        LinearLayout row = new LinearLayout(a);
        col.addView(row, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));

        LinearLayout left = new LinearLayout(a);
        left.setOrientation(LinearLayout.VERTICAL);
        left.addView(Ui.section(a, L.t("Salas en la red", "Rooms on the network")));
        status = Ui.text(a, L.t("Preparando…", "Getting ready…"), 15, Ui.HINT, Ui.regular());
        left.addView(status);
        ScrollView ls = Ui.scroller(a);
        list = new LinearLayout(a);
        list.setOrientation(LinearLayout.VERTICAL);
        ls.addView(list);
        left.addView(ls, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
        row.addView(left, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1));

        View rule = new View(a);
        rule.setBackgroundColor(Ui.BORDER);
        LinearLayout.LayoutParams rp = new LinearLayout.LayoutParams(Math.max(1, px(2)), ViewGroup.LayoutParams.MATCH_PARENT);
        rp.setMargins(px(14), px(8), px(14), 0);
        row.addView(rule, rp);

        ScrollView ds = Ui.scroller(a);
        details = new LinearLayout(a);
        details.setOrientation(LinearLayout.VERTICAL);
        ds.addView(details);
        row.addView(ds, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1));

        LinearLayout buttons = new LinearLayout(a);
        buttons.setGravity(Gravity.END);
        buttons.setPadding(0, px(6), 0, 0);
        TextView create = Ui.button(a, L.t("CREAR SALA", "CREATE ROOM"), false);
        create.setOnClickListener(v -> showConfig());
        joinBtn = Ui.button(a, L.t("UNIRSE", "JOIN"), false);
        joinBtn.setOnClickListener(v -> join());
        buttons.addView(create);
        LinearLayout.LayoutParams bp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        bp.leftMargin = px(10);
        buttons.addView(joinBtn, bp);
        col.addView(buttons);
        showDetails();
        start();
        return col;
    }

    private void start() {
        running = true;
        if (lock == null) {
            WifiManager w = (WifiManager) a.getApplicationContext().getSystemService(Activity.WIFI_SERVICE);
            if (w != null) {
                lock = w.createMulticastLock("mslug-salas");
                lock.setReferenceCounted(false);
            }
        }
        if (lock != null) lock.acquire();
        File r = host.rom(), b = host.bios();
        if (r == null) {
            status.setText(L.t("Carga antes la ROM (y las BIOS).", "Load the ROM (and the BIOS) first."));
            return;
        }
        String key = r.getAbsolutePath() + r.length() + r.lastModified() + (b == null ? "" : b.getAbsolutePath() + b.length() + b.lastModified());
        if (key.equals(fpKey) && fp != 0) {
            startBrowsing();
            return;
        }
        new Thread(() -> {
            long f = Native.romFingerprint(r.getAbsolutePath(), b == null ? null : b.getAbsolutePath());
            ui.post(() -> {
                if (f == 0) {
                    if (running) status.setText(L.t("No se puede cargar la ROM: ", "Cannot load the ROM: ") + Native.lastError());
                    return;
                }
                fpKey = key;
                fp = f;
                if (running) startBrowsing();
            });
        }, "mslug-fp").start();
    }

    private void startBrowsing() {
        if (browser == 0) browser = Native.browseOpen();
        if (browser == 0) {
            status.setText(L.t("No se puede buscar salas: ", "Cannot search for rooms: ") + Native.lastError());
            return;
        }
        ui.post(poll);
    }

    /** Looks for rooms (every 0.25 s while the page is visible). */
    private final Runnable poll = new Runnable() {
        @Override
        public void run() {
            if (!running || browser == 0) return;
            String s = Native.browsePoll(browser, fp);
            if (s != null && !s.equals(shown)) {
                shown = s;
                parse(s);
                showList();
                showDetails();
            }
            ui.postDelayed(this, 250);
        }
    };

    private void parse(String s) {
        rooms.clear();
        for (String line : s.split("\n")) {
            String[] f = line.split("\t");
            if (f.length < 9) continue;
            Room r = new Room();
            r.name = f[0];
            r.addr = f[1];
            r.problem = Integer.parseInt(f[2]);
            for (int i = 0; i < 7; i++) r.settings[i] = Integer.parseInt(f[3 + i]);
            rooms.add(r);
        }
        sel = Math.min(sel, Math.max(0, rooms.size() - 1));
    }

    private static String chip(int problem) {
        switch (problem) {
            case 0: return L.t("LIBRE", "OPEN");
            case 4: return L.t("LLENA", "FULL");
            case 2: return L.t("OTRA ROM", "OTHER ROM");
            default: return L.t("OTRA VERSIÓN", "OTHER VERSION");
        }
    }

    private void showList() {
        list.removeAllViews();
        status.setText(rooms.isEmpty()
                ? L.t("Buscando salas… Las de esta red aparecen solas. Uno crea la sala y el otro se une.", "Searching for rooms… The ones on this network show up by themselves. One creates the room and the other joins.")
                : "");
        status.setVisibility(rooms.isEmpty() ? View.VISIBLE : View.GONE);
        for (int i = 0; i < rooms.size(); i++) {
            Room r = rooms.get(i);
            final int k = i;
            boolean on = i == sel;
            LinearLayout row = new LinearLayout(a);
            row.setGravity(Gravity.CENTER_VERTICAL);
            row.setPadding(px(14), px(10), px(12), px(10));
            row.setBackground(on ? new Ui.Solid(Color.argb(220, 52, 50, 32), Ui.ACCENT, Math.max(1, px(1.5f))) : new Ui.Solid(Ui.ROW, Color.TRANSPARENT, 0));
            LinearLayout txt = new LinearLayout(a);
            txt.setOrientation(LinearLayout.VERTICAL);
            txt.addView(Ui.fit(a, r.name, 18, 12, on ? Ui.ACCENT : Ui.TEXT, Ui.bold()));
            TextView sub = Ui.fit(a, r.addr.split(":")[0] + " · " + speed(r.settings), 14, 9, Ui.HINT, Ui.regular());
            sub.setPadding(0, px(3), 0, 0);
            txt.addView(sub);
            row.addView(txt, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
            TextView c = Ui.text(a, chip(r.problem), 12, Ui.INK, Ui.bold());
            c.setPadding(px(7), px(3), px(7), px(3));
            c.setBackgroundColor(r.problem == 0 ? Ui.OK : r.problem == 4 ? Ui.DISABLED : Ui.RED);
            row.addView(c);
            row.setClickable(true);
            row.setFocusable(true);
            row.setOnClickListener(v -> {
                if (sel == k) {
                    join();
                    return;
                }
                sel = k;
                showList();
                showDetails();
            });
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
            lp.bottomMargin = px(6);
            list.addView(row, lp);
        }
    }

    /** Settings in rows "label … value". */
    private void addSettings(LinearLayout to, int[] s) {
        for (String line : Native.describeSettings(s).split("\n")) {
            String[] kv = line.split("\t");
            if (kv.length < 2) continue;
            LinearLayout r = new LinearLayout(a);
            r.setPadding(0, px(3), 0, px(3));
            r.addView(Ui.fit(a, kv[0], 15, 11, Ui.HINT, Ui.regular()), new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
            r.addView(Ui.text(a, kv[1], 15, Ui.TEXT, Ui.bold()));
            to.addView(r);
        }
    }

    private void showDetails() {
        details.removeAllViews();
        Room r = sel < rooms.size() ? rooms.get(sel) : null;
        joinBtn.setEnabled(r != null && r.problem == 0);
        joinBtn.setAlpha(joinBtn.isEnabled() ? 1f : 0.45f);
        if (r == null) {
            details.addView(Ui.section(a, L.t("Ajustes de la sala", "Room settings")));
            details.addView(Ui.text(a, L.t("Al elegir una sala aparecen aquí sus ajustes. Al unirte juegas con ellos; al salir de la partida vuelves a tener los tuyos.", "When you choose a room its settings appear here. You play with them when you join, and get yours back when you leave."), 15, Ui.HINT, Ui.regular()));
            return;
        }
        TextView t = Ui.fit(a, r.name.toUpperCase(), 22, 12, Ui.TEXT, Ui.stencil());
        t.setPadding(0, px(10), 0, px(2));
        details.addView(t);
        TextView ad = Ui.fit(a, r.addr + " · " + (r.problem == 4 ? L.t("2/2 jugadores", "2/2 players") : L.t("1/2 jugadores", "1/2 players")), 14, 9, Ui.KHAKI, Ui.bold());
        ad.setPadding(0, 0, 0, px(8));
        details.addView(ad);
        addSettings(details, r.settings);
        TextView msg = Ui.text(a, r.problem == 0 ? L.t("Al unirte juegas con estos ajustes; al salir vuelves a tener los tuyos.", "You play with these settings when you join, and get yours back when you leave.") : Native.rejectText(r.problem),
                14, r.problem == 0 ? Ui.HINT : Ui.ACCENT, Ui.regular());
        msg.setPadding(0, px(8), 0, 0);
        details.addView(msg);
    }

    private void join() {
        if (join != 0 || sel >= rooms.size()) return;
        Room r = rooms.get(sel);
        if (r.problem != 0) {
            host.note(Native.rejectText(r.problem));
            return;
        }
        host.note(L.t("Entrando en «", "Joining “") + r.name + L.t("»…", "”…"));
        final String addr = r.addr;
        final long f = fp;
        new Thread(() -> {
            long j = Native.joinStart(addr, f);
            String err = j == 0 ? Native.lastError() : null;
            ui.post(() -> {
                if (j == 0) {
                    host.note(err);
                    return;
                }
                if (!running) {
                    Native.joinFree(j);
                    return;
                }
                join = j;
                ui.post(joinPoll);
            });
        }, "mslug-join").start();
    }

    private final Runnable joinPoll = new Runnable() {
        @Override
        public void run() {
            if (join == 0) return;
            int st = Native.joinPoll(join);
            if (st == 0) {
                ui.postDelayed(this, 50);
                return;
            }
            long net = st == 1 ? Native.joinTake(join) : 0;
            String err = st == 1 ? null : Native.joinError(join);
            Native.joinFree(join);
            join = 0;
            if (net != 0) host.startNet(net);
            else host.note(err);
        }
    };

    // --- Own room ---

    /** Settings of the room: the user's own on opening the page. */
    private int[] cfg;
    private String name;

    private int[] localSettings() {
        int flags = prefs.flags() & 0xF;
        return new int[]{prefs.lives(), prefs.difficulty(), flags, prefs.weapon(), prefs.fluid() ? 1 : 0, 3, 0};
    }

    private static String speed(int[] s) {
        return s[4] != 0 ? L.t("Fluida", "Smooth") : L.t("Precisa", "Accurate");
    }

    private static int cycle(int[] list, int cur, int d) {
        int at = 0;
        for (int i = 0; i < list.length; i++) if (list[i] == cur) at = i;
        return list[Math.floorMod(at + d, list.length)];
    }

    // Rows of the room.
    private static final int C_SPEED = 0, C_REGION = 1, C_LIVES = 2, C_DIFFICULTY = 3, C_WEAPON = 4, C_FLAGS = 5, C_SAME = 9, C_DELAY = 10, C_ROWS = 11;

    private static String rowName(int r) {
        switch (r) {
            case C_SPEED: return L.t("Velocidad", "Speed");
            case C_REGION: return L.t("Región", "Region");
            case C_LIVES: return L.t("Vidas al empezar", "Starting lives");
            case C_DIFFICULTY: return L.t("Dificultad", "Difficulty");
            case C_WEAPON: return L.t("Arma al empezar", "Starting weapon");
            case C_FLAGS: return L.t("Vidas infinitas", "Infinite lives");
            case C_FLAGS + 1: return L.t("Bombas infinitas", "Infinite bombs");
            case C_FLAGS + 2: return L.t("Munición infinita", "Infinite ammo");
            case C_FLAGS + 3: return L.t("Invencible", "Invincible");
            case C_SAME: return L.t("Mismo personaje", "Same character");
            default: return L.t("Retraso de red", "Network delay");
        }
    }

    private static String rowHelp(int r) {
        switch (r) {
            case C_SPEED: return L.t("Fluida: CPU al doble, sin ralentizaciones. Precisa: la de la recreativa.", "Smooth: double CPU, no slowdowns. Accurate: the arcade speed.");
            case C_REGION: return L.t("País de la máquina para los dos: idioma, sangre, créditos y final. «BIOS» deja el de la BIOS cargada.", "Machine country for both: language, blood, credits and ending. “BIOS” keeps the loaded BIOS one.");
            case C_LIVES: return L.t("Vidas con las que empieza cada jugador. «BIOS» deja el ajuste de la máquina.", "Lives each player starts with. “BIOS” keeps the machine setting.");
            case C_DIFFICULTY: return L.t("Nivel de 1 (fácil) a 8 (difícil). «BIOS» deja el ajuste de la máquina.", "Level from 1 (easy) to 8 (hard). “BIOS” keeps the machine setting.");
            case C_WEAPON: return L.t("Arma con la que se empieza cada vida.", "Weapon you start each life with.");
            case C_SAME: return L.t("Truco: los dos pueden elegir el mismo soldado. Sin él, si coinciden, se lo queda P1.", "Cheat: both players can pick the same soldier. Without it, if both want the same one, P1 keeps it.");
            case C_DELAY: return L.t("Más aguanta una red más lenta, pero los mandos responden más tarde. En casa basta con 2-3.", "Higher tolerates a slower network, but the controls respond later. At home 2-3 is enough.");
            default: return L.t("Truco para los dos jugadores.", "Cheat for both players.");
        }
    }

    private String rowValue(int r) {
        switch (r) {
            case C_SPEED: return speed(cfg);
            case C_REGION: return cfg[6] == 0 ? "BIOS" : SettingsPanel.regionName(cfg[6] - 1);
            case C_LIVES: return cfg[0] == 0 ? "BIOS" : String.valueOf(cfg[0]);
            case C_DIFFICULTY: return cfg[1] == 0 ? "BIOS" : L.t("Nivel ", "Level ") + cfg[1];
            case C_WEAPON: return SettingsPanel.weaponName(cfg[3]);
            case C_DELAY: return cfg[5] + " frames";
            default: return (cfg[2] & (1 << (r - C_FLAGS))) != 0 ? L.t("Sí", "Yes") : "No";
        }
    }

    private void stepRow(int r, int d) {
        switch (r) {
            case C_SPEED: cfg[4] ^= 1; break;
            case C_REGION: cfg[6] = cycle(REGIONS, cfg[6], d); break;
            case C_LIVES: cfg[0] = cycle(LIVES, cfg[0], d); break;
            case C_DIFFICULTY: cfg[1] = Math.floorMod(cfg[1] + d, 9); break;
            case C_WEAPON: cfg[3] = Math.floorMod(cfg[3] + d, 5); break;
            case C_DELAY: cfg[5] = cycle(DELAYS, cfg[5], d); break;
            default: cfg[2] ^= 1 << (r - C_FLAGS); break;
        }
    }

    /** Page to configure the room. */
    private void showConfig() {
        if (fp == 0) {
            host.note(L.t("Espera a que se cargue la ROM.", "Wait until the ROM is loaded."));
            return;
        }
        if (cfg == null) cfg = localSettings();
        if (name == null) name = L.t("Sala de ", "Room on ") + android.os.Build.MODEL;
        boolean low = Ui.low(a);
        LinearLayout p = window(L.t("CONFIGURAR SALA", "ROOM SETUP"));

        LinearLayout nr = new LinearLayout(a);
        nr.setGravity(Gravity.CENTER_VERTICAL);
        TextView nl = Ui.text(a, L.t("Nombre de la sala", "Room name"), 16, Ui.KHAKI, Ui.bold());
        nl.setPadding(px(2), 0, px(12), 0);
        nr.addView(nl);
        EditText ed = new EditText(a);
        ed.setText(name);
        ed.setSingleLine(true);
        ed.setTextSize(16);
        ed.setTextColor(Ui.TEXT);
        ed.setTypeface(Ui.regular());
        ed.setImeOptions(EditorInfo.IME_ACTION_DONE | EditorInfo.IME_FLAG_NO_EXTRACT_UI | EditorInfo.IME_FLAG_NO_FULLSCREEN);
        ed.setFilters(new InputFilter[]{new InputFilter.LengthFilter(24)});
        ed.setBackground(new Ui.Solid(Ui.ROW, Ui.BORDER, Math.max(1, px(1.5f))));
        ed.setPadding(px(12), px(6), px(12), px(6));
        ed.setOnEditorActionListener((v, act, ev) -> {
            hideKeyboard(ed);
            return true;
        });
        nr.addView(ed, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
        p.addView(nr);

        ScrollView sc = Ui.scroller(a);
        LinearLayout in = new LinearLayout(a);
        in.setOrientation(LinearLayout.VERTICAL);
        in.setPadding(0, px(6), 0, 0);
        sc.addView(in);
        p.addView(sc, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
        TextView help = Ui.text(a, "", 14, Ui.HINT, Ui.regular());
        help.setGravity(Gravity.CENTER_VERTICAL);
        help.setAutoSizeTextTypeUniformWithConfiguration(8, 14, 1, android.util.TypedValue.COMPLEX_UNIT_SP);
        for (int i = 0; i < C_ROWS; i++) {
            final int k = i;
            LinearLayout r = new LinearLayout(a);
            r.setGravity(Gravity.CENTER_VERTICAL);
            r.setPadding(px(14), px(2), px(8), px(2));
            r.setBackground(new Ui.Solid(Ui.ROW, Color.TRANSPARENT, 0));
            r.addView(Ui.fit(a, rowName(i), 17, 11, Ui.TEXT, Ui.regular()), new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
            Ui.Stepper[] st = new Ui.Stepper[1];
            Ui.Step step = d -> {
                stepRow(k, d);
                st[0].setValue(rowValue(k));
                help.setText(rowHelp(k));
            };
            st[0] = new Ui.Stepper(a, 17, step);
            st[0].setValue(rowValue(i));
            LinearLayout.LayoutParams vp = new LinearLayout.LayoutParams(0, px(low ? 36 : 44), 1);
            vp.leftMargin = px(8);
            r.addView(st[0], vp);
            r.setFocusable(true);
            r.setOnClickListener(v -> help.setText(rowHelp(k)));
            r.setOnKeyListener((v, code, e) -> {
                int d = code == android.view.KeyEvent.KEYCODE_DPAD_LEFT ? -1 : code == android.view.KeyEvent.KEYCODE_DPAD_RIGHT ? 1 : 0;
                if (d == 0) return false;
                if (e.getAction() == android.view.KeyEvent.ACTION_DOWN) step.step(d);
                return true;
            });
            r.setOnFocusChangeListener((v, f) -> {
                r.setBackground(new Ui.Solid(Ui.ROW, f ? Ui.ACCENT : Color.TRANSPARENT, f ? Math.max(1, px(1.5f)) : 0));
                if (f) help.setText(rowHelp(k));
            });
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
            lp.bottomMargin = px(4);
            in.addView(r, lp);
        }
        help.setText(L.t("Quien se una jugará con estos ajustes y al salir recuperará los suyos.", "Whoever joins plays with these settings and gets their own back on leaving."));

        LinearLayout bar = new LinearLayout(a);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setPadding(0, px(6), 0, 0);
        bar.addView(help, new LinearLayout.LayoutParams(0, px(38), 1));
        TextView open = Ui.button(a, L.t("ABRIR SALA", "OPEN ROOM"), false);
        open.setBackground(new Ui.Solid(Ui.ACCENT, Ui.INK, px(2)));
        open.setTextColor(Ui.INK);
        open.setOnClickListener(v -> {
            hideKeyboard(ed);
            name = ed.getText().toString().trim();
            if (name.isEmpty()) name = L.t("Sala", "Room");
            openRoom();
        });
        LinearLayout.LayoutParams bp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        bp.leftMargin = px(12);
        bar.addView(open, bp);
        p.addView(bar);
        show(p);
    }

    private void hideKeyboard(EditText ed) {
        ed.clearFocus();
        InputMethodManager im = (InputMethodManager) a.getSystemService(Activity.INPUT_METHOD_SERVICE);
        if (im != null) im.hideSoftInputFromWindow(ed.getWindowToken(), 0);
    }

    private void openRoom() {
        room = Native.hostOpen(name, cfg, fp);
        if (room == 0) {
            host.note(Native.lastError());
            return;
        }
        LinearLayout p = window(L.t("SALA ABIERTA", "ROOM OPEN"));
        p.addView(Ui.fit(a, name.toUpperCase(), 22, 12, Ui.TEXT, Ui.stencil()));
        // Pulses non-stop while waiting.
        TextView w = new TextView(a) {
            @Override
            protected void onDraw(android.graphics.Canvas c) {
                setAlpha(0.65f + 0.35f * (float) Math.cos(Ui.secs() * 3));
                super.onDraw(c);
                postInvalidateOnAnimation();
            }
        };
        w.setText(L.t("Esperando a P2…", "Waiting for P2…"));
        w.setTextSize(18);
        w.setTextColor(Ui.ACCENT);
        w.setTypeface(Ui.bold());
        w.setPadding(0, px(6), 0, px(2));
        p.addView(w);
        String ip = Native.localIp();
        p.addView(Ui.fit(a, L.t("Dirección: ", "Address: ") + (ip.isEmpty() ? L.t("este dispositivo", "this device") : ip) + L.t(" (puerto 47210)", " (port 47210)"), 14, 10, Ui.KHAKI, Ui.regular()));
        ScrollView sc = Ui.scroller(a);
        LinearLayout in = new LinearLayout(a);
        in.setOrientation(LinearLayout.VERTICAL);
        in.setPadding(0, px(6), 0, 0);
        sc.addView(in);
        TextView rej = Ui.text(a, "", 14, Ui.ACCENT, Ui.regular());
        in.addView(rej);
        in.addView(Ui.text(a, L.t("Tú eres P1 y quien se una, P2. Cuando entre, cada uno elige soldado y la partida empieza al estar los dos listos.", "You are P1 and whoever joins is P2. When they join, each one picks a soldier and the match starts once both are ready."), 14, Ui.HINT, Ui.regular()));
        View gap = new View(a);
        in.addView(gap, new LinearLayout.LayoutParams(1, px(6)));
        addSettings(in, cfg);
        p.addView(sc, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
        LinearLayout bar = new LinearLayout(a);
        bar.setGravity(Gravity.END);
        bar.setPadding(0, px(6), 0, 0);
        TextView close = Ui.button(a, L.t("CERRAR SALA", "CLOSE ROOM"), false);
        close.setOnClickListener(v -> closeLayer());
        bar.addView(close);
        p.addView(bar);
        show(p);
        ui.post(new Runnable() {
            @Override
            public void run() {
                if (room == 0) return;
                long net = Native.hostPoll(room);
                if (net != 0) {
                    Native.hostFree(room);
                    room = 0;
                    closeLayer();
                    host.startNet(net);
                    return;
                }
                String r = Native.hostLastReject(room);
                if (!r.contentEquals(rej.getText())) rej.setText(r);
                ui.postDelayed(this, 50);
            }
        });
    }

    /** Plate of a room page, with its title and the close cross. */
    private LinearLayout window(String title) {
        LinearLayout p = new LinearLayout(a);
        p.setOrientation(LinearLayout.VERTICAL);
        p.setBackground(new Ui.Plate(a, Color.rgb(24, 26, 18), true));
        p.setClickable(true);
        int b = Math.max(2, px(3)), sh = Math.max(3, b * 3);
        p.setPadding(b + px(18), b + px(10), b + sh + px(18), b + sh + px(10));
        LinearLayout head = new LinearLayout(a);
        head.setGravity(Gravity.CENTER_VERTICAL);
        head.addView(Ui.fit(a, title, Ui.low(a) ? 24 : 30, 14, Ui.ACCENT, Ui.stencil()), new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
        head.addView(Ui.chip(a, "BETA", Ui.ACCENT));
        head.addView(Ui.close(a, this::closeLayer));
        p.addView(head);
        View band = Ui.band(a);
        LinearLayout.LayoutParams hp = (LinearLayout.LayoutParams) band.getLayoutParams();
        hp.setMargins(0, px(7), 0, px(8));
        p.addView(band, hp);
        return p;
    }

    private void show(View content) {
        layer = content;
        host.layer(content);
    }

    /** Closes the room page (and the room, if it was open). */
    private void closeLayer() {
        if (room != 0) {
            Native.hostFree(room);
            room = 0;
        }
        if (layer != null) {
            layer = null;
            host.layer(null);
        }
    }

    /** Back button: closes the room page; false if there was none. */
    boolean back() {
        if (layer == null) return false;
        closeLayer();
        return true;
    }

    /** On leaving the page: stops looking and closes rooms and joins. */
    void stop() {
        running = false;
        ui.removeCallbacksAndMessages(null);
        closeLayer();
        if (browser != 0) {
            Native.browseFree(browser);
            browser = 0;
        }
        if (join != 0) {
            Native.joinFree(join);
            join = 0;
        }
        if (lock != null && lock.isHeld()) lock.release();
    }
}
