package es.mslug.port;

import android.app.Activity;
import android.graphics.Color;
import android.net.wifi.WifiManager;
import android.os.Build;
import android.os.Bundle;
import android.view.Gravity;
import android.view.ViewGroup;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.widget.FrameLayout;
import android.widget.Toast;

/**
 * Game screen: picture, touch controls, gamepads and pause menu (side plate
 * over the dimmed game, as on PC, with live settings).
 */
public final class GameActivity extends Activity implements ControlsView.Listener, GameLoop.Listener, SettingsPanel.Host {
    public static final String EXTRA_ROM = "rom";
    /** Zip with the Neo Geo BIOSes (optional). */
    public static final String EXTRA_BIOS = "bios";
    /** Online game ({@code Native.hostPoll}/{@code joinTake}); 0 = offline. */
    public static final String EXTRA_NET = "net";

    private long game;
    private GameView view;
    private ControlsView controls;
    private InputRouter inputs;
    private GameLoop loop;
    private Prefs prefs;
    /** Pause menu (null = closed) and the settings plate inside it. */
    private FrameLayout menu;
    private FrameLayout menuContent;
    private SettingsPanel settings;
    private final java.util.List<Ui.Entry> menuEntries = new java.util.ArrayList<>();
    private FrameLayout root;
    private ControlsEditor editor;
    /** Online game (0 = offline) and its notice at the top. */
    private long net;
    /**
     * Online: Wi-Fi without power saving, which holds packets for 100 ms or
     * more.
     */
    private WifiManager.WifiLock wifi;
    private TextView netNote;
    /** Soldier selection screen (online; null once playing). */
    private PickView pick;
    private View pickExit;
    /** Bar and panel of the debug app (null in the normal one). */
    private DebugBar debugBar;

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        Ui.init(this);
        prefs = new Prefs(this);
        L.apply(prefs);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        getWindow().getAttributes().layoutInDisplayCutoutMode =
                WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;

        String rom = getIntent().getStringExtra(EXTRA_ROM);
        net = getIntent().getLongExtra(EXTRA_NET, 0);
        // Online, the cheats are the room's (set by netStart).
        if (net == 0) prefs.applyTweaks();
        // The chosen boot mode is for a single machine only.
        Native.setBoot(DebugOpts.ON && net == 0 ? DebugOpts.boot : 0);
        // The sound is always generated: muting is volume 0 (can be changed
        // live).
        game = Native.create(rom, getIntent().getStringExtra(EXTRA_BIOS), true);
        if (game == 0) {
            Toast.makeText(this, L.t("No se puede cargar la ROM: ", "Cannot load the ROM: ") + Native.lastError(), Toast.LENGTH_LONG).show();
            leaveNet();
            finish();
            return;
        }
        if (net != 0) keepWifiAwake();
        if (net == 0) Native.setRegion(game, prefs.region());
        if (net != 0 && Native.netStart(game, net) == 0) {
            Toast.makeText(this, L.t("No se puede empezar la partida en red: ", "Cannot start the network match: ") + Native.lastError(), Toast.LENGTH_LONG).show();
            leaveNet();
            finish();
            return;
        }
        if (net != 0 && prefs.recordNet()) Takes.start(this, game, "red");
        String bios = getIntent().getStringExtra(EXTRA_BIOS);
        Preview.configure(this, new java.io.File(rom), bios == null ? null : new java.io.File(bios));
        if (net == 0) DebugOpts.poweredOn(this, game);
        // Online, everyone plays with their player 1 controls.
        inputs = new InputRouter(net == 0 && prefs.mode() == Prefs.MODE_LOCAL);
        view = new GameView(this);
        view.setPixelAspect(prefs.originalAspect() ? GameView.PIXEL_ASPECT : 1f);
        controls = new ControlsView(this, this);
        controls.configure(prefs.opacity(), prefs.size(), prefs.vibrate());
        controls.setLayout(prefs.layout());
        // When hidden, the pause button stays.
        controls.setTouchVisible(prefs.showControls());
        root = new FrameLayout(this);
        root.addView(view);
        root.addView(controls);
        if (net != 0) {
            int[] info = Native.netInfo(net);
            netNote = Ui.text(this, "", 14, Ui.TEXT, Ui.bold());
            netNote.setPadding(px(12), px(6), px(12), px(6));
            netNote.setBackground(new Ui.Solid(Color.argb(210, 20, 16, 10), Color.TRANSPARENT, 0));
            FrameLayout.LayoutParams np = new FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.TOP | Gravity.CENTER_HORIZONTAL);
            np.topMargin = px(10);
            root.addView(netNote, np);
            String other = Native.netOther(net);
            netNote.setText(L.t("EN RED", "ONLINE") + (other.isEmpty() ? "" : L.t(" · con ", " · with ") + other) + L.t(" · retraso ", " · delay ") + info[5]);
            pick = new PickView(this, game, prefs.skin(), (info[2] & 0x10) != 0, (who, ready) -> {
                if (loop != null) loop.choose(who, ready);
            });
            pick.update(Native.netPick(net));
            root.addView(pick);
            pickExit = Ui.close(this, this::showMenu);
            FrameLayout.LayoutParams xp = new FrameLayout.LayoutParams(px(40), px(40), Gravity.TOP | Gravity.END);
            xp.setMargins(0, px(14), px(20), 0);
            root.addView(pickExit, xp);
            netNote.setVisibility(View.GONE);
            netNote.setTag("");
        }
        if (DebugOpts.ON && net == 0) {
            debugBar = new DebugBar(this, () -> loop, inputs);
            root.addView(debugBar, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.TOP));
        }
        setContentView(root);
        hideBars();
    }

    private void hideBars() {
        WindowInsetsController c = getWindow().getInsetsController();
        if (c != null) {
            c.hide(WindowInsets.Type.systemBars());
            c.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
        } else {
            getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_FULLSCREEN
                    | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY);
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (game == 0) return;
        hideBars();
        if (loop == null) {
            loop = new GameLoop(game, net, view, inputs, true, prefs, this);
            loop.start();
        }
        if (menu == null && editor == null) loop.setPaused(false);
    }

    @Override
    protected void onPause() {
        super.onPause();
        if (loop != null) loop.setPaused(true);
        if (inputs != null) inputs.clear();
        if (controls != null) controls.clear();
    }

    @Override
    protected void onDestroy() {
        super.onDestroy();
        if (loop != null) {
            loop.quit();
            try {
                loop.join(2000);
            } catch (InterruptedException ignored) {
            }
            loop = null;
        }
        leaveNet();
        if (game != 0) {
            Takes.finish(this, game);
            Native.destroy(game);
            game = 0;
        }
    }

    @Override
    public void onWindowFocusChanged(boolean has) {
        super.onWindowFocusChanged(has);
        if (has) hideBars();
        else if (inputs != null) inputs.clear();
    }

    @Override
    public void onPad(int pad) {
        inputs.setTouch(pad);
    }

    @Override
    public void onMenu() {
        showMenu();
    }

    @Override
    public void onHalted(int address) {
        runOnUiThread(() -> Toast.makeText(this,
                String.format(L.t("El juego se ha parado en la rutina $%06X", "The game stopped at routine $%06X"), address), Toast.LENGTH_LONG).show());
    }

    @Override
    public void onBackPressed() {
        if (editor != null) editor.cancel();
        else if (menu == null) showMenu();
        else if (settings != null) showMenuHome();
        else closeMenu();
    }

    @Override
    public boolean dispatchKeyEvent(KeyEvent e) {
        int code = e.getKeyCode();
        if (code == KeyEvent.KEYCODE_BUTTON_MODE || code == KeyEvent.KEYCODE_ESCAPE
                || code == KeyEvent.KEYCODE_P) {
            if (e.getAction() == KeyEvent.ACTION_UP) onBackPressed();
            return true;
        }
        // With the menu open, the first direction key enters it.
        if (menu != null && menu.findFocus() == null && e.getAction() == KeyEvent.ACTION_DOWN
                && (code == KeyEvent.KEYCODE_DPAD_UP || code == KeyEvent.KEYCODE_DPAD_DOWN
                || code == KeyEvent.KEYCODE_DPAD_LEFT || code == KeyEvent.KEYCODE_DPAD_RIGHT) && !menuEntries.isEmpty()) {
            menuEntries.get(0).requestFocus();
            return true;
        }
        if (menu == null && editor == null) {
            if (inputs != null && inputs.onKey(e)) return true;
        }
        return super.dispatchKeyEvent(e);
    }

    @Override
    public boolean dispatchGenericMotionEvent(MotionEvent e) {
        if (inputs != null && inputs.onMotion(e)) return true;
        return super.dispatchGenericMotionEvent(e);
    }

    @SuppressWarnings("deprecation")
    private void keepWifiAwake() {
        WifiManager w = (WifiManager) getApplicationContext().getSystemService(WIFI_SERVICE);
        if (w == null) return;
        int mode = Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q ? WifiManager.WIFI_MODE_FULL_LOW_LATENCY : WifiManager.WIFI_MODE_FULL_HIGH_PERF;
        wifi = w.createWifiLock(mode, "mslug-partida");
        wifi.setReferenceCounted(false);
        wifi.acquire();
    }

    /** Leaves the online game and restores the user's own cheats. */
    private void leaveNet() {
        if (net == 0) return;
        if (wifi != null && wifi.isHeld()) wifi.release();
        wifi = null;
        Native.netLeave(net);
        net = 0;
        prefs.applyTweaks();
    }

    @Override
    public void onDebugPanel(String lines) {
        runOnUiThread(() -> {
            if (debugBar != null) debugBar.show(lines);
        });
    }

    @Override
    public void onNetStatus(boolean waiting, boolean desync) {
        runOnUiThread(() -> {
            if (netNote == null) return;
            if (desync) {
                netNote.setText(L.t("Desincronizados: las partidas ya no son iguales", "Out of sync: the two games are no longer the same"));
                netNote.setTextColor(Color.rgb(240, 110, 80));
            } else if (waiting) {
                netNote.setText(L.t("Esperando al otro jugador…", "Waiting for the other player…"));
                netNote.setTextColor(Ui.ACCENT);
            }
            netNote.setTag(waiting || desync ? "on" : "");
            netNote.setVisibility(waiting || desync ? View.VISIBLE : View.GONE);
        });
    }

    @Override
    public void onNetPick(int[] p) {
        runOnUiThread(() -> {
            if (pick == null) return;
            if (p != null) {
                pick.update(p);
                return;
            }
            // The mission starts: the selection fades and the game is shown.
            PickView v = pick;
            pick = null;
            root.removeView(pickExit);
            v.animate().alpha(0f).setDuration(300).withEndAction(() -> root.removeView(v));
            netNote.setVisibility(View.VISIBLE);
            netNote.postDelayed(() -> {
                if ("".equals(netNote.getTag())) netNote.setVisibility(View.GONE);
            }, 6000);
        });
    }

    @Override
    public void onNetEnded(String message) {
        runOnUiThread(() -> {
            if (isFinishing()) return;
            Toast.makeText(this, message, Toast.LENGTH_LONG).show();
            finish();
        });
    }

    private int px(float dp) {
        return Ui.px(this, dp);
    }

    /** File with the saved scores. */
    static java.io.File scoresFile(android.content.Context c) {
        return new java.io.File(c.getFilesDir(), "scores.bin");
    }

    private static final int M_CONTINUE = 0, M_RESET = 1, M_SETTINGS = 2, M_CONTROLS = 3, M_MAIN = 4, M_QUIT = 5;
    private static final int[] MENU = {M_CONTINUE, M_RESET, M_SETTINGS, M_CONTROLS, M_MAIN, M_QUIT};
    /** Online there is no restart (the other one keeps playing). */
    private static final int[] MENU_NET = {M_CONTINUE, M_SETTINGS, M_CONTROLS, M_MAIN};

    private int[] menuItems() {
        return net != 0 ? MENU_NET : MENU;
    }

    private int menuIndex(int id) {
        int[] it = menuItems();
        for (int i = 0; i < it.length; i++) if (it[i] == id) return i;
        return 0;
    }

    private String menuLabel(int id) {
        switch (id) {
            case M_CONTINUE: return L.t("CONTINUAR", "CONTINUE");
            case M_RESET: return L.t("REINICIAR", "RESTART");
            case M_SETTINGS: return L.t("AJUSTES", "SETTINGS");
            case M_CONTROLS: return L.t("COLOCAR CONTROLES", "PLACE CONTROLS");
            case M_MAIN: return net != 0 ? L.t("SALIR DE LA PARTIDA", "LEAVE MATCH") : L.t("MENÚ PRINCIPAL", "MAIN MENU");
            default: return L.t("SALIR", "QUIT");
        }
    }

    /** Opens the pause menu: side plate over the dimmed game. */
    private void showMenu() {
        if (loop == null || editor != null || menu != null) return;
        loop.setPaused(true);
        inputs.clear();
        controls.clear();
        menu = new FrameLayout(this);
        menu.setBackgroundColor(Color.argb(150, 0, 0, 0));
        menu.setClickable(true);
        menu.setOnApplyWindowInsetsListener((v, in) -> {
            android.graphics.Insets i = in.getInsets(WindowInsets.Type.displayCutout());
            v.setPadding(i.left, i.top, i.right, i.bottom);
            return in;
        });
        LinearLayout row = new LinearLayout(this);
        menu.addView(row, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        // Side plate.
        LinearLayout side = new LinearLayout(this);
        side.setOrientation(LinearLayout.VERTICAL);
        side.setBackground(new Ui.Plate(this, Ui.PLATE, false));
        int b = Math.max(2, px(3)), sh = Math.max(3, b * 3);
        side.setPadding(b, b, b + sh, b + sh);
        Ui.Hazard band = new Ui.Hazard(this, 12, true);
        band.setTag(L.t("PAUSA", "PAUSED"), true);
        side.addView(band, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, px(30)));
        ScrollView sc = new ScrollView(this);
        sc.setVerticalScrollBarEnabled(false);
        LinearLayout in = new LinearLayout(this);
        in.setOrientation(LinearLayout.VERTICAL);
        in.setPadding(px(18), px(10), px(14), px(12));
        sc.addView(in);
        side.addView(sc, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
        // On a phone in landscape, everything lower so that no scrolling is
        // needed.
        boolean low = Ui.low(this);
        in.addView(low ? new Ui.Stencil(this, "METAL SLUG", 28) : Ui.title(this, 32));
        View rule = new View(this);
        rule.setBackgroundColor(Ui.BORDER);
        LinearLayout.LayoutParams rp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, Math.max(1, px(2)));
        rp.topMargin = px(8);
        rp.bottomMargin = px(8);
        in.addView(rule, rp);
        menuEntries.clear();
        int[] items = menuItems();
        for (int i = 0; i < items.length; i++) {
            Ui.Entry e = new Ui.Entry(this, menuLabel(items[i]));
            final int k = i;
            e.setOnClickListener(v -> onMenuEntry(k));
            // The bar follows the focus (d-pad or keyboard).
            e.setOnFocusChangeListener((v, f) -> {
                if (f) selectMenu(k);
            });
            LinearLayout.LayoutParams ep = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, px(low ? 40 : 46));
            ep.bottomMargin = px(2);
            in.addView(e, ep);
            menuEntries.add(e);
        }
        int w = getResources().getDisplayMetrics().widthPixels;
        int sideW = Math.min(px(300), Math.round(w * 0.4f));
        LinearLayout.LayoutParams sp = new LinearLayout.LayoutParams(sideW, ViewGroup.LayoutParams.MATCH_PARENT);
        sp.setMargins(px(14), px(14), 0, px(14));
        row.addView(side, sp);

        // On the right: the settings (or nothing, and the game is visible).
        menuContent = new FrameLayout(this);
        LinearLayout.LayoutParams cp = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1);
        cp.setMargins(px(12), px(14), px(14), px(14));
        row.addView(menuContent, cp);

        root.addView(menu, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        menu.setAlpha(0f);
        menu.animate().alpha(1f).setDuration(160);
        side.setTranslationX(-sideW);
        side.animate().translationX(0).setDuration(200);
        selectMenu(0);
        menuEntries.get(0).requestFocus();
    }

    private void selectMenu(int k) {
        for (int i = 0; i < menuEntries.size(); i++) menuEntries.get(i).setSelected(i == k);
    }

    private void onMenuEntry(int k) {
        switch (menuItems()[k]) {
            case M_CONTINUE:
                closeMenu();
                break;
            case M_RESET:
                loop.requestReset();
                closeMenu();
                break;
            case M_SETTINGS:
                if (settings == null) showSettings();
                else showMenuHome();
                break;
            case M_CONTROLS:
                closeMenu();
                root.post(this::startEditor);
                break;
            case M_MAIN:
                finish();
                break;
            default:
                // Also closes the main menu.
                finishAffinity();
                break;
        }
    }

    /** Settings to the right of the pause menu. */
    private void showSettings() {
        selectMenu(menuIndex(M_SETTINGS));
        menuContent.removeAllViews();
        LinearLayout p = new LinearLayout(this);
        p.setOrientation(LinearLayout.VERTICAL);
        p.setBackground(new Ui.Plate(this, Ui.PLATE, true));
        int b = Math.max(2, px(3)), sh = Math.max(3, b * 3);
        p.setPadding(b + px(18), b + px(12), b + sh + px(18), b + sh + px(12));
        LinearLayout head = new LinearLayout(this);
        head.setGravity(Gravity.CENTER_VERTICAL);
        head.addView(Ui.fit(this, L.t("AJUSTES", "SETTINGS"), 24, 12, Ui.ACCENT, Ui.stencil()), new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
        head.addView(Ui.close(this, this::showMenuHome));
        p.addView(head);
        View band = Ui.band(this);
        ((LinearLayout.LayoutParams) band.getLayoutParams()).topMargin = px(6);
        p.addView(band);
        float wdp = Ui.widthDp(this) - 330;
        settings = new SettingsPanel(this, prefs, this, wdp >= 480, true, DebugOpts.ON && net == 0);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1);
        lp.topMargin = px(6);
        p.addView(settings, lp);
        menuContent.addView(p);
        p.setAlpha(0f);
        p.setTranslationX(px(24));
        p.animate().alpha(1f).translationX(0).setDuration(200);
    }

    /** Back to the pause menu without settings. */
    private void showMenuHome() {
        settings = null;
        if (menuContent != null) menuContent.removeAllViews();
        int k = menuIndex(M_SETTINGS);
        selectMenu(k);
        if (k < menuEntries.size()) menuEntries.get(k).requestFocus();
    }

    private void closeMenu() {
        if (menu == null) return;
        FrameLayout m = menu;
        menu = null;
        menuContent = null;
        settings = null;
        menuEntries.clear();
        m.animate().alpha(0f).setDuration(140).withEndAction(() -> root.removeView(m));
        resumeIfIdle();
    }

    /** Applies live a setting changed in the pause. */
    @Override
    public void changed(int row) {
        switch (row) {
            case SettingsPanel.R_FILTER:
            case SettingsPanel.R_QUALITY:
                loop.setFilter(prefs.filter(), prefs.quality());
                break;
            case SettingsPanel.R_ASPECT:
                view.setPixelAspect(prefs.originalAspect() ? GameView.PIXEL_ASPECT : 1f);
                loop.redraw();
                break;
            case SettingsPanel.R_BEZEL:
                loop.setBezel(prefs.bezel());
                break;
            case SettingsPanel.R_SKIN:
                loop.setSkin(prefs.skin());
                break;
            case SettingsPanel.R_LANG:
                // The whole menu in the other language.
                L.apply(prefs);
                root.removeView(menu);
                menu = null;
                menuEntries.clear();
                showMenu();
                showSettings();
                settings.reveal(SettingsPanel.R_LANG);
                break;
            case SettingsPanel.R_VOLUME:
            case SettingsPanel.R_MUTE:
                loop.setGain(prefs.gain());
                break;
            case SettingsPanel.R_FORCE:
                loop.requestForce();
                closeMenu();
                break;
            case SettingsPanel.R_TIME:
            case SettingsPanel.R_PANEL:
                if (debugBar != null) debugBar.refresh();
                break;
            case SettingsPanel.R_TOUCH:
                controls.setTouchVisible(prefs.showControls());
                break;
            case SettingsPanel.R_OPACITY:
            case SettingsPanel.R_SIZE:
            case SettingsPanel.R_VIBRATE:
                controls.configure(prefs.opacity(), prefs.size(), prefs.vibrate());
                break;
            default:
                // Those of the game are locked (SettingsPanel.locked).
                break;
        }
    }

    @Override
    public void editControls() {
        closeMenu();
        root.post(this::startEditor);
    }

    /** The game goes on if no menu or editor is left open. */
    private void resumeIfIdle() {
        hideBars();
        root.post(() -> {
            if (!isFinishing() && loop != null && menu == null && editor == null) loop.setPaused(false);
        });
    }

    /** Editor of the touch controls on top of the paused game. */
    private void startEditor() {
        if (loop == null || editor != null) return;
        loop.setPaused(true);
        inputs.clear();
        editor = new ControlsEditor(this, controls, prefs, saved -> {
            root.removeView(editor);
            editor = null;
            resumeIfIdle();
        });
        root.addView(editor);
    }
}
