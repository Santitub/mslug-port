package es.mslug.port;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.view.Gravity;
import android.view.InputDevice;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.util.ArrayList;
import java.util.List;

/**
 * Settings with tabs ({@code DISPLAY}, {@code SOUND}, {@code GAME}, {@code
 * CONTROLS}) like those of the PC version: the options on one side and the
 * explanation of the chosen one on the other (or below, on narrow screens).
 * Each value goes between two arrows: the left one goes back to the previous
 * and the right one to the next. Used in the main menu and in the pause: each
 * change is saved in {@link Prefs} and reported to the {@link Host}.
 */
public final class SettingsPanel extends LinearLayout {
    /** Whoever uses the panel: applies live what changes. */
    public interface Host {
        /** Setting {@code row} (one of the {@code R_*} constants) has changed. */
        void changed(int row);

        /** Open the editor of the touch controls. */
        void editControls();
    }

    // Filas.
    static final int R_FILTER = 0, R_ASPECT = 1, R_VOLUME = 3, R_MUTE = 4, R_SPEED = 5,
            R_LIVES = 6, R_DIFFICULTY = 7, R_WEAPON = 8, R_PLAYER2 = 9, R_INF_LIVES = 10, R_INF_BOMBS = 11,
            R_INF_AMMO = 12, R_INVINCIBLE = 13, R_ORIGINAL = 14, R_TOUCH = 15, R_OPACITY = 16, R_SIZE = 17,
            R_VIBRATE = 18, R_EDIT = 19, R_PAD1 = 20, R_PAD2 = 21, R_BEZEL = 22, R_LANG = 23, R_SKIN = 24,
            R_QUALITY = 25, R_REGION = 26, R_RECORD_NET = 27, R_UPDATES = 35, R_CHECK = 36,
            // DEBUG tab (DebugOpts).
            R_BOOT = 28, R_TIME = 29, R_PANEL = 30, R_WHAT = 31, R_PLACE = 32, R_FORCE = 33, R_RECORD = 34;

    private static String tabName(int t) {
        switch (t) {
            case 0: return L.t("PANTALLA", "DISPLAY");
            case 1: return L.t("SONIDO", "SOUND");
            case 2: return L.t("PARTIDA", "GAME");
            case 4: return "DEBUG";
            default: return L.t("CONTROLES", "CONTROLS");
        }
    }

    private static String tabText(int t) {
        switch (t) {
            case 0: return L.t("Cómo se ve el juego: filtros que imitan una pantalla de tubo, la proporción del píxel de la Neo Geo, un marco para las franjas negras, el idioma de los menús y las actualizaciones.",
                    "How the game looks: filters that imitate a CRT screen, the Neo Geo pixel aspect ratio, a frame for the black bars, the language of the menus and the updates.");
            case 1: return L.t("Volumen del juego (música, voces y efectos salen mezclados del chip de sonido de la Neo Geo).",
                    "Game volume (music, voices and effects come already mixed from the Neo Geo sound chip).");
            case 2: return L.t("Velocidad del juego, región de la BIOS, vidas, dificultad, arma inicial y trucos.", "Game speed, BIOS region, lives, difficulty, starting weapon and cheats.");
            case 4: return L.t("Herramientas para probar el port: en qué modo arranca la máquina, a qué velocidad va el tiempo, un panel de datos, forzar cosas en la partida y grabarla. No se guardan: al abrir la app se empieza normal.",
                    "Tools to test the port: the mode the machine starts in, how fast time goes, a data panel, forcing things in the game and recording it. They are not saved: the app always opens as normal.");
            default: return L.t("Controles táctiles y mandos conectados.", "Touch controls and connected gamepads.");
        }
    }

    /** Contents of each tab: {@code -1 - i} = title of section {@code i}. */
    private static String section(int i) {
        switch (i) {
            case 0: return L.t("IMAGEN", "PICTURE");
            case 1: return L.t("VOLUMEN", "VOLUME");
            case 2: return L.t("VELOCIDAD", "SPEED");
            case 3: return L.t("PARTIDA", "GAME");
            case 4: return L.t("TRUCOS", "CHEATS");
            case 5: return L.t("TÁCTILES", "TOUCH");
            case 6: return L.t("MANDOS CONECTADOS", "CONNECTED GAMEPADS");
            case 8: return L.t("MÁQUINA", "MACHINE");
            case 9: return L.t("MULTIJUGADOR EN RED", "NETWORK MULTIPLAYER");
            case 10: return L.t("ARRANQUE", "START");
            case 11: return L.t("TIEMPO", "TIME");
            case 12: return L.t("FORZAR EN LA PARTIDA", "FORCE IN THE GAME");
            case 13: return L.t("GRABACIONES", "RECORDINGS");
            case 14: return L.t("ACTUALIZACIONES", "UPDATES");
            default: return L.t("IDIOMA", "LANGUAGE");
        }
    }

    private static final int[][] ITEMS = {
            {-1, R_FILTER, R_QUALITY, R_ASPECT, R_BEZEL, R_SKIN, -8, R_LANG, -15, R_UPDATES, R_CHECK},
            {-2, R_VOLUME, R_MUTE},
            {-3, R_SPEED, -9, R_REGION, -4, R_LIVES, R_DIFFICULTY, R_WEAPON, R_PLAYER2, -5, R_INF_LIVES, R_INF_BOMBS, R_INF_AMMO, R_INVINCIBLE, R_ORIGINAL, -10, R_RECORD_NET},
            {-6, R_TOUCH, R_OPACITY, R_SIZE, R_VIBRATE, R_EDIT, -7, R_PAD1, R_PAD2},
            {-11, R_BOOT, -12, R_TIME, R_PANEL, -13, R_WHAT, R_PLACE, R_FORCE, -14, R_RECORD},
    };

    /** Weapons of the initial weapon cheat (id, name), in the PC order. */
    private static final int[] WEAPON_IDS = {0, 4, 1, 3, 2};
    private static final int[] LIVES = {0, 1, 2, 3, 5, 9, 99};
    private static final int QUALITIES = 3, BEZELS = 4, SKINS = 2;
    /** Filters, in the menu order (that of {@code Preset::MENU}). */
    private static final int[] FILTERS = {0, Prefs.F_SMOOTH, 1, 2, 3, 4, 5};
    /** Index of the tube with a frame, the only filter with quality. */
    private static final int F_CABINET = 5;
    /** BIOS countries, in the PC order (Europe, USA, Japan). */
    private static final int[] REGIONS = {2, 1, 0};
    private static final String[] LANGS = {"auto", "es", "en"};

    /**
     * Name of weapon {@code id} (those of {@code
     * mslug_core::netplay::weapon_name}).
     */
    static String weaponName(int id) {
        switch (id) {
            case 1: return L.t("Escopeta (S)", "Shotgun (S)");
            case 2: return L.t("Lanzallamas (F)", "Flame Shot (F)");
            case 3: return L.t("Lanzacohetes (R)", "Rocket Launcher (R)");
            case 4: return L.t("Ametralladora (H)", "Heavy Machine Gun (H)");
            default: return L.t("Pistola (original)", "Pistol (original)");
        }
    }

    private static String filterName(int f) {
        switch (f) {
            case 1: return L.t("Líneas de barrido", "Scanlines");
            case 2: return L.t("Monitor arcade (MVS)", "Arcade monitor (MVS)");
            case 3: return L.t("Tele de casa (AES)", "Home TV (AES)");
            case 4: return L.t("Monitor PVM", "PVM monitor");
            case 5: return L.t("Tubo con marco", "Tube with bezel");
            case Prefs.F_SMOOTH: return L.t("Suavizado", "Smooth");
            default: return L.t("Ninguno", "None");
        }
    }

    private static String qualityName(int q) {
        switch (q) {
            case 0: return L.t("Baja", "Low");
            case 2: return L.t("Alta", "High");
            default: return L.t("Media", "Medium");
        }
    }

    static String qualityHelp(int q) {
        switch (q) {
            case 0: return L.t("Baja: el tubo y el bisel de plástico, sin brillo ni reflejos. La más ligera.", "Low: the tube and the plastic bezel, with no glow or reflections. The lightest.");
            case 2: return L.t("Alta: además, la imagen se refleja en el bisel y el cristal tiene un brillo suave. La que más cuesta.", "High: also, the picture reflects on the bezel and the glass has a soft sheen. The most demanding.");
            default: return L.t("Media: añade el brillo que la imagen deja alrededor, sobre el cristal del tubo.", "Medium: adds the glow the picture leaves around it, on the tube glass.");
        }
    }

    static String regionName(int r) {
        switch (r) {
            case 0: return L.t("Japón", "Japan");
            case 1: return L.t("EE. UU.", "USA");
            default: return L.t("Europa", "Europe");
        }
    }

    private static String regionHelp(int r) {
        switch (r) {
            case 0: return L.t("Textos en japonés, con sangre y otro final si acabáis los dos jugadores. En red vale la de la sala.", "Japanese text, blood and a different ending if both players finish. Online games use the room's region.");
            case 1: return L.t("En inglés y sin sangre; cada jugador tiene sus créditos. En red vale la de la sala.", "In English, without blood; each player has their own credits. Online games use the room's region.");
            default: return L.t("En inglés y sin sangre; los créditos son comunes. En red vale la de la sala.", "In English, without blood; credits are shared. Online games use the room's region.");
        }
    }

    private static String bezelName(int b) {
        switch (b) {
            case 0: return L.t("Negras", "Black");
            case 1: return L.t("Chapa militar", "Army plate");
            case 3: return L.t("Luz ambiental", "Ambient light");
            default: return L.t("Marco y Tarma", "Marco and Tarma");
        }
    }

    private final Prefs prefs;
    private final Host host;
    private final boolean wide, playing;
    private final LinearLayout tabBar, list;
    private final ScrollView scroll;
    private final TextView helpTitle, helpBody, tabHelp;
    /** Video of the filter preview (with the filter row chosen). */
    private final Preview.VideoView video;
    private final List<TextView> tabViews = new ArrayList<>();
    private final List<RowView> rows = new ArrayList<>();
    private int tab;
    private int selected = -1;

    public SettingsPanel(Context c, Prefs prefs, Host host, boolean wide, boolean playing, boolean debug) {
        super(c);
        this.prefs = prefs;
        this.host = host;
        this.wide = wide;
        this.playing = playing;
        setOrientation(VERTICAL);

        tabBar = new LinearLayout(c);
        for (int i = 0; i < (debug ? 5 : 4); i++) {
            TextView t = Ui.fit(c, tabName(i), 17, 9, Ui.TEXT, Ui.bold());
            t.setLetterSpacing(0.04f);
            t.setGravity(Gravity.CENTER);
            // Lower tabs on a phone in landscape: more rows in view.
            int tv = Ui.low(c) ? 6 : 9;
            t.setPadding(px(4), px(tv), px(4), px(tv));
            final int k = i;
            t.setOnClickListener(v -> showTab(k));
            t.setClickable(true);
            t.setFocusable(true);
            LayoutParams lp = new LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1);
            if (i > 0) lp.leftMargin = px(6);
            tabBar.addView(t, lp);
            tabViews.add(t);
        }
        addView(tabBar);
        tabBar.setPadding(0, 0, 0, px(6));
        tabHelp = Ui.text(c, "", 14, Ui.HINT, Ui.regular());
        tabHelp.setPadding(0, px(8), 0, px(2));
        // Does not fit on low screens (phone in landscape): the explanation of
        // each option is already next to it.
        if (!Ui.low(c)) addView(tabHelp);

        list = new LinearLayout(c);
        list.setOrientation(VERTICAL);
        scroll = Ui.scroller(c);
        scroll.addView(list);
        // If the chosen row goes out of view on scrolling, the help moves to
        // the first visible row.
        scroll.setOnScrollChangeListener((v, x, y, ox, oy) -> {
            RowView cur = null;
            for (RowView r : rows) if (r.row == selected) cur = r;
            int bottom = y + v.getHeight();
            if (cur != null && cur.getBottom() > y && cur.getTop() < bottom) return;
            for (RowView r : rows) {
                if (r.getTop() >= y && r.getBottom() <= bottom) {
                    select(r.row);
                    return;
                }
            }
        });

        LinearLayout help = new LinearLayout(c);
        help.setOrientation(VERTICAL);
        help.setPadding(px(14), px(12), px(14), px(12));
        help.setBackground(new Ui.Solid(Color.argb(210, 20, 21, 14), Ui.BORDER, Math.max(1, px(1.5f))));
        helpTitle = Ui.text(c, "", 17, Ui.ACCENT, Ui.bold());
        helpTitle.setLetterSpacing(0.06f);
        helpBody = Ui.text(c, "", 15, Ui.TEXT, Ui.regular());
        helpBody.setLineSpacing(px(2), 1f);
        helpBody.setPadding(0, px(6), 0, 0);
        help.addView(helpTitle);
        // The filter video goes at the top so that it is seen without
        // scrolling.
        video = new Preview.VideoView(c);
        video.setVisibility(GONE);
        LayoutParams vp = new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        vp.topMargin = px(10);
        help.addView(video, vp);
        help.addView(helpBody);

        if (wide) {
            LinearLayout body = new LinearLayout(c);
            body.addView(scroll, new LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1.4f));
            ScrollView hs = Ui.scroller(c);
            hs.addView(help);
            LayoutParams hp = new LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1f);
            hp.leftMargin = px(8);
            hp.topMargin = px(10);
            body.addView(hs, hp);
            addView(body, new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
        } else if (Ui.low(c)) {
            // Small screen: the whole list and, below, the explanation in two
            // lines (without title or video).
            addView(scroll, new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
            help.removeAllViews();
            helpBody.setPadding(0, px(6), 0, 0);
            helpBody.setTextColor(Ui.HINT);
            helpBody.setLineSpacing(0, 1f);
            helpBody.setGravity(Gravity.CENTER_VERTICAL);
            helpBody.setAutoSizeTextTypeUniformWithConfiguration(8, 14, 1, android.util.TypedValue.COMPLEX_UNIT_SP);
            addView(helpBody, new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, px(44)));
        } else {
            addView(scroll, new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
            ScrollView hs = Ui.scroller(c);
            hs.addView(help);
            // The list takes more room; the explanation (and the video)
            // scrolls.
            ((LayoutParams) scroll.getLayoutParams()).weight = 1.5f;
            LayoutParams hp = new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1);
            hp.topMargin = px(8);
            addView(hs, hp);
        }
        showTab(0);
    }

    private int px(float dp) {
        return Ui.px(getContext(), dp);
    }

    public void showTab(int k) {
        tab = k;
        for (int i = 0; i < tabViews.size(); i++) {
            TextView t = tabViews.get(i);
            boolean on = i == k;
            t.setTextColor(on ? Ui.INK : Ui.TEXT);
            t.setBackground(on ? new Ui.Solid(Ui.ACCENT, Ui.INK, px(1)) : new Ui.Solid(Ui.ROW, Ui.BORDER, Math.max(1, px(1.5f))));
        }
        tabHelp.setText(tabText(k));
        list.removeAllViews();
        rows.clear();
        selected = -1;
        for (int it : ITEMS[k]) {
            if (it < 0) {
                list.addView(Ui.section(getContext(), section(-1 - it)));
            } else {
                RowView r = new RowView(getContext(), it);
                LayoutParams lp = new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
                lp.bottomMargin = px(4);
                list.addView(r, lp);
                rows.add(r);
            }
        }
        scroll.scrollTo(0, 0);
        select(rows.isEmpty() ? -1 : rows.get(0).row);
    }

    /** Chooses row {@code row} (of the visible tab) and brings it into view. */
    public void reveal(int row) {
        select(row);
        for (RowView r : rows) if (r.row == row) post(() -> scroll.scrollTo(0, Math.max(0, r.getTop() - px(40))));
    }

    /** The settings of the game cannot be changed once it has started. */
    private boolean locked(int r) {
        return playing && (r >= R_SPEED && r <= R_ORIGINAL || r == R_REGION || r == R_RECORD_NET || r == R_CHECK);
    }

    /** Quality can only be set with the tube with a frame. */
    private boolean disabled(int r) {
        if (r == R_FORCE) return !playing;
        if (r == R_PLACE) return !Native.forcePlaced(DebugOpts.what);
        return locked(r) || r == R_QUALITY && prefs.filter() != F_CABINET;
    }

    /** Reads the values again (e.g. on connecting a pad). */
    public void refresh() {
        for (RowView r : rows) r.update();
        if (selected >= 0) showHelp(selected);
    }

    private void select(int row) {
        selected = row;
        for (RowView r : rows) r.setActive(r.row == row);
        showHelp(row);
    }

    private void showHelp(int row) {
        if (row < 0) {
            helpTitle.setText("");
            helpBody.setText("");
            video.setVisibility(GONE);
            return;
        }
        helpTitle.setText(label(row).toUpperCase());
        helpBody.setText(row == R_QUALITY && disabled(row) ? L.t("Sólo se ajusta con el filtro «Tubo con marco».", "Only adjustable with the «Tube with bezel» filter.") : locked(row) ? L.t("No se pueden cambiar con la partida empezada: hazlo desde el menú principal, antes de JUGAR. En red los fija la sala.", "They cannot be changed once the game has started: do it from the main menu, before PLAY. Online, the room sets them.") : help(row));
        boolean f = row == R_FILTER || row == R_QUALITY;
        video.setVisibility(f ? VISIBLE : GONE);
        if (f) video.set(prefs.filter(), prefs.quality(), filterName(prefs.filter()), prefs.originalAspect());
    }

    // --- Data of each row ---

    private static final int K_VALUE = 0, K_SLIDER = 1, K_BUTTON = 2, K_FIELD = 3;

    private static int kind(int r) {
        switch (r) {
            case R_ORIGINAL:
            case R_EDIT:
            case R_FORCE:
            case R_CHECK:
                return K_BUTTON;
            case R_PAD1:
            case R_PAD2:
                return K_FIELD;
            case R_VOLUME:
            case R_OPACITY:
            case R_SIZE:
                return K_SLIDER;
            default:
                return K_VALUE;
        }
    }

    private static String label(int r) {
        switch (r) {
            case R_FILTER: return L.t("Filtro de imagen", "Picture filter");
            case R_QUALITY: return L.t("Calidad del filtro", "Filter quality");
            case R_ASPECT: return L.t("Proporción original", "Original aspect");
            case R_BEZEL: return L.t("Franjas negras", "Black bars");
            case R_SKIN: return L.t("Soldados", "Soldiers");
            case R_LANG: return L.t("Idioma", "Language");
            case R_VOLUME: return L.t("Volumen general", "Master volume");
            case R_MUTE: return L.t("Silenciar", "Mute");
            case R_SPEED: return L.t("Velocidad", "Speed");
            case R_REGION: return L.t("Región de la BIOS", "BIOS region");
            case R_LIVES: return L.t("Vidas al empezar", "Starting lives");
            case R_DIFFICULTY: return L.t("Dificultad", "Difficulty");
            case R_WEAPON: return L.t("Arma al empezar", "Starting weapon");
            case R_PLAYER2: return L.t("Jugar con Tarma", "Play as Tarma");
            case R_INF_LIVES: return L.t("Vidas infinitas", "Infinite lives");
            case R_INF_BOMBS: return L.t("Bombas infinitas", "Infinite bombs");
            case R_INF_AMMO: return L.t("Munición infinita", "Infinite ammo");
            case R_INVINCIBLE: return L.t("Invencible", "Invincible");
            case R_ORIGINAL: return L.t("Todo como el original", "Everything as the original");
            case R_TOUCH: return L.t("Mostrar los controles", "Show the controls");
            case R_OPACITY: return L.t("Opacidad", "Opacity");
            case R_SIZE: return L.t("Tamaño", "Size");
            case R_VIBRATE: return L.t("Vibrar al pulsar", "Vibrate on touch");
            case R_EDIT: return L.t("Colocar los controles", "Place the controls");
            case R_PAD1: return L.t("Jugador 1", "Player 1");
            case R_PAD2: return L.t("Jugador 2", "Player 2");
            case R_RECORD_NET: return L.t("Grabar las partidas", "Record the matches");
            case R_UPDATES: return L.t("Buscar al abrir", "Check on opening");
            case R_CHECK: return L.t("Buscar ahora", "Check now");
            case R_BOOT: return L.t("Arrancar en", "Start in");
            case R_TIME: return L.t("Velocidad del tiempo", "Time speed");
            case R_PANEL: return L.t("Panel de datos", "Data panel");
            case R_WHAT: return L.t("Qué", "What");
            case R_PLACE: return L.t("Dónde", "Where");
            case R_FORCE: return L.t("Forzar ahora", "Force now");
            case R_RECORD: return L.t("Grabar la partida", "Record the game");
            default: return "";
        }
    }

    private static String yes(boolean b) {
        return b ? L.t("Sí", "Yes") : "No";
    }

    private static int flagOf(int r) {
        switch (r) {
            case R_PLAYER2: return Prefs.F_PLAYER2;
            case R_INF_LIVES: return Prefs.F_INF_LIVES;
            case R_INF_BOMBS: return Prefs.F_INF_BOMBS;
            case R_INF_AMMO: return Prefs.F_INF_AMMO;
            case R_INVINCIBLE: return Prefs.F_INVINCIBLE;
            default: return 0;
        }
    }

    private String value(int r) {
        switch (r) {
            case R_FILTER: return filterName(prefs.filter());
            case R_QUALITY: return qualityName(prefs.quality());
            case R_BEZEL: return bezelName(prefs.bezel());
            case R_SKIN: return prefs.skin() == 1 ? L.t("Navidad", "Christmas") : L.t("Clásicos", "Classic");
            case R_LANG:
                switch (prefs.lang()) {
                    case "es": return "Español";
                    case "en": return "English";
                    default: return L.t("Automático (español)", "Automatic (English)");
                }
            case R_ASPECT: return yes(prefs.originalAspect());
            case R_VOLUME: return prefs.volume() + " %";
            case R_MUTE: return yes(!prefs.sound());
            case R_SPEED: return prefs.fluid() ? L.t("Fluida", "Smooth") : L.t("Precisa", "Accurate");
            case R_REGION: return regionName(prefs.region());
            case R_LIVES: return prefs.lives() == 0 ? "BIOS" : String.valueOf(prefs.lives());
            case R_DIFFICULTY: return prefs.difficulty() == 0 ? "BIOS" : L.t("Nivel ", "Level ") + prefs.difficulty();
            case R_WEAPON: {
                return weaponName(prefs.weapon());
            }
            case R_PLAYER2:
            case R_INF_LIVES:
            case R_INF_BOMBS:
            case R_INF_AMMO:
            case R_INVINCIBLE:
                return yes(prefs.flag(flagOf(r)));
            case R_TOUCH: return yes(prefs.showControls());
            case R_OPACITY: return prefs.opacity() + " %";
            case R_SIZE: return prefs.size() + " %";
            case R_VIBRATE: return yes(prefs.vibrate());
            case R_PAD1: return pad(0);
            case R_PAD2: return pad(1);
            case R_RECORD_NET: return yes(prefs.recordNet());
            case R_UPDATES: return yes(prefs.updates());
            case R_BOOT: return DebugOpts.names(0)[DebugOpts.boot];
            case R_TIME: return DebugOpts.speedName(DebugOpts.speed);
            case R_PANEL: return yes(DebugOpts.panel);
            case R_WHAT: return DebugOpts.names(1)[DebugOpts.what];
            case R_PLACE: return disabled(r) ? "—" : DebugOpts.names(2)[DebugOpts.place];
            case R_RECORD: return yes(DebugOpts.record);
            default: return "";
        }
    }

    /** Name of connected pad {@code i}, or "Touch" / "None". */
    static String pad(int i) {
        List<String> names = pads();
        if (i < names.size()) return names.get(i);
        return i == 0 ? L.t("Táctil", "Touch") : L.t("Ninguno", "None");
    }

    static List<String> pads() {
        List<String> out = new ArrayList<>();
        for (int id : InputDevice.getDeviceIds()) {
            InputDevice d = InputDevice.getDevice(id);
            if (d == null || d.isVirtual()) continue;
            int s = d.getSources();
            if ((s & InputDevice.SOURCE_GAMEPAD) == InputDevice.SOURCE_GAMEPAD
                    || (s & InputDevice.SOURCE_JOYSTICK) == InputDevice.SOURCE_JOYSTICK) {
                out.add(d.getName());
            }
        }
        return out;
    }

    private String help(int r) {
        switch (r) {
            case R_FILTER: return filterHelp(prefs.filter());
            case R_QUALITY: return qualityHelp(prefs.quality());
            case R_ASPECT: return L.t("La Neo Geo dibuja píxeles un poco más anchos que altos (45:44). Actívalo para ver la imagen con la forma que tenía en un monitor de la época; desactivado, los píxeles son cuadrados.", "The Neo Geo draws pixels slightly wider than tall (45:44). Turn it on to see the picture with the shape it had on a period monitor; off, pixels are square.");
            case R_SKIN: return L.t("Cómo van vestidos Marco y Tarma en las franjas («Marco y Tarma») y al elegir soldado en el multijugador: como en el juego o de Navidad. En la partida siempre son los del juego.", "How Marco and Tarma are dressed in the bars («Marco and Tarma») and when choosing a soldier in multiplayer: as in the game or for Christmas. In the game itself they are always the original ones.");
            case R_BEZEL: return L.t("Qué se pinta en las franjas que quedan alrededor del juego cuando la pantalla es más ancha que su imagen: nada, una chapa militar, la chapa con los dos soldados o el propio juego difuminado.", "What fills the bars left around the game when the screen is wider than its picture: nothing, an army plate, the plate with both soldiers, or the game itself blurred.");
            case R_LANG: return L.t("Idioma de los menús. El automático es el del sistema. El juego no cambia.", "Language of the menus. Automatic follows the system. The game itself does not change.");
            case R_VOLUME: return L.t("Volumen de todo el sonido del juego, de 0 a 100 %. Arrastra la barra o tócala.", "Volume of all the game sound, from 0 to 100 %. Drag the bar or tap it.");
            case R_MUTE: return L.t("Quita el sonido sin perder el volumen elegido.", "Turns the sound off without losing the chosen volume.");
            case R_SPEED:
                return prefs.fluid()
                        ? L.t("Fluida: el procesador del juego va al doble de rápido, así que las partes con muchos enemigos y explosiones ya no van a cámara lenta. El juego no va más deprisa: sigue el ritmo de la pantalla.", "Smooth: the game processor runs twice as fast, so the parts with many enemies and explosions no longer go in slow motion. The game is not faster: it follows the pace of the screen.")
                        : L.t("Precisa: el procesador va a la velocidad de la recreativa, con las mismas ralentizaciones cuando hay mucho en pantalla. Es el modo para jugar igual que en la máquina original.", "Accurate: the processor runs at the speed of the arcade machine, with the same slowdowns when there is a lot on screen. The mode to play just like on the original machine.");
            case R_REGION: return regionHelp(prefs.region());
            case R_LIVES: return L.t("Vidas con las que empieza cada jugador. «BIOS» deja el ajuste de la máquina.", "Lives each player starts with. “BIOS” keeps the machine setting.");
            case R_DIFFICULTY: return L.t("Nivel de dificultad, de 1 (el más fácil) a 8 (el más difícil). «BIOS» deja el ajuste de la máquina.", "Difficulty level, from 1 (easiest) to 8 (hardest). “BIOS” keeps the machine setting.");
            case R_WEAPON: return L.t("Arma con la que se empieza cada vida en lugar de la pistola.", "Weapon you start each life with instead of the pistol.");
            case R_PLAYER2: return L.t("Juega con el segundo soldado (Tarma) usando los controles del jugador 1.", "Play as the second soldier (Tarma) with the player 1 controls.");
            case R_INF_LIVES: return L.t("Las vidas no se gastan.", "Lives are not used up.");
            case R_INF_BOMBS: return L.t("Las granadas no se gastan.", "Grenades are not used up.");
            case R_INF_AMMO: return L.t("La munición de las armas especiales no se gasta.", "Special weapon ammo is not used up.");
            case R_INVINCIBLE: return L.t("Nada te hace daño.", "Nothing hurts you.");
            case R_ORIGINAL: return L.t("Quita todos los trucos y deja la partida exactamente como en el original.", "Removes every cheat and leaves the game exactly as the original.");
            case R_TOUCH: return L.t("Muestra la palanca y los botones en la pantalla. Ocultos, sigue el botón de pausa. Con un mando conectado puedes quitarlos.", "Shows the stick and the buttons on the screen. When hidden, the pause button stays. You can hide them with a gamepad connected.");
            case R_OPACITY: return L.t("Cuánto se ven los controles táctiles, de 10 a 100 %.", "How visible the touch controls are, from 10 to 100 %.");
            case R_SIZE: return L.t("Tamaño de todos los controles táctiles, de 50 a 150 %. Para cambiar uno solo, usa «Colocar los controles».", "Size of all the touch controls, from 50 to 150 %. To change just one, use “Place the controls”.");
            case R_VIBRATE: return L.t("Una vibración corta al pulsar un botón táctil.", "A short vibration when you press a touch button.");
            case R_EDIT: return L.t("Arrastra cada control a donde quieras; pellízcalo o usa la barra para cambiar su tamaño.", "Drag each control wherever you want; pinch it or use the bar to change its size.");
            case R_RECORD_NET: return L.t("Guarda cada partida en red (los mandos de los dos, no vídeo) en Descargas/Metal Slug. Se vuelve a ver en el PC: mslug-sdl --replay FICHERO.", "Saves each network match (both players' inputs, not video) in Downloads/Metal Slug. Watch it again on a PC: mslug-sdl --replay FILE.");
            case R_UPDATES: return L.t("Al abrir la app mira en GitHub si ha salido una versión nueva. Si la hay, avisa y aparece ACTUALIZAR en el menú principal: la descarga y Android pide permiso para instalarla.", "On opening, the app looks on GitHub for a new version. If there is one, it says so and UPDATE appears in the main menu: it downloads it and Android asks for permission to install it.");
            case R_CHECK: return L.t("Mira ahora si ha salido una versión nueva.", "Looks for a new version now.") + (Updater.status.isEmpty() ? "" : "\n" + Updater.status);
            case R_BOOT: return L.t("En qué modo arranca la máquina la próxima vez: al JUGAR o con REINICIAR en la pausa. En el modo test, los botones A, B, C y D son los del mando (el D está en la barra de arriba). Sólo «Juego» y el modo test guardan récords y ajustes.", "The mode the machine starts in next time: when you PLAY or RESTART from the pause menu. In test mode, A, B, C and D are the gamepad buttons (D is in the top bar). Only “Game” and test mode save scores and settings.");
            case R_TIME: return L.t("A qué velocidad va el tiempo del juego. Si no es x1, no suena.", "How fast game time goes. Without sound unless it is x1.");
            case R_PANEL: return L.t("Datos sobre la partida: frame, velocidad, lo que tarda en emularse, rutina en curso y rutinas sin portar.", "Data about the game: frame, speed, emulation time, current routine and routines not ported.");
            case R_WHAT: return L.t("Qué se hace aparecer o se cambia en la partida.", "What to spawn or change in the game.");
            case R_PLACE: return L.t("Dónde aparece respecto al jugador.", "Where it appears relative to the player.");
            case R_FORCE: return playing ? L.t("Lo hace ya. Desde ahí, la partida no guarda récords. También con FORZAR en la barra de arriba.", "Does it now. From then on the game does not save scores. Also with FORCE in the top bar.") : L.t("Hace falta una partida en marcha.", "A running game is needed.");
            case R_RECORD: return L.t("Graba los mandos desde el próximo encendido (JUGAR o REINICIAR), sin récords ni tarjeta guardados, y al salir deja el fichero en Descargas/Metal Slug. Se vuelve a ver en el PC con --replay.", "Records the inputs from the next power on (PLAY or RESTART), without saved scores or card, and leaves the file in Downloads/Metal Slug when you quit. Watch it again on a PC with --replay.");
            case R_PAD1:
            case R_PAD2:
                return L.t("El primer mando que se conecta es el jugador 1 y el segundo, el jugador 2 (en «Dos jugadores»). Los controles táctiles son siempre del jugador 1.\n"
                        + "Mandos: X/R1 disparo, A salto, B/L1 granada, START empezar, SELECT moneda, botón central pausa. Teclado: flechas o WASD, Z/J disparo, X/K salto, C/L granada, 1 START, 5 moneda, Esc pausa.", "The first gamepad connected is player 1 and the second is player 2 (in “Two players”). The touch controls are always player 1.\n"
                        + "Gamepads: X/R1 shoot, A jump, B/L1 grenade, START to begin, SELECT coin, centre button pause. Keyboard: arrows or WASD, Z/J shoot, X/K jump, C/L grenade, 1 START, 5 coin, Esc pause.");
            default: return "";
        }
    }

    static String filterHelp(int f) {
        switch (f) {
            case Prefs.F_SMOOTH: return L.t("Sin filtro de tubo, pero con los bordes de los píxeles suavizados al ampliar la imagen: se ve más blanda.", "No CRT filter, but the pixel edges are softened when the picture is enlarged: it looks softer.");
            case 1: return L.t("Sólo las líneas de barrido: entre cada línea de la imagen queda una franja oscura, como en cualquier pantalla de tubo de baja resolución. Sin curvatura ni máscara de color.", "Scanlines only: a dark gap between the lines of the picture, as on any low-resolution CRT. No curvature and no colour mask.");
            case 2: return L.t("Monitor de recreativa de un mueble MVS: líneas de barrido marcadas, máscara de ranuras (las franjas verticales de colores del tubo) y una ligera curvatura.", "Arcade monitor of an MVS cabinet: strong scanlines, slot mask (the vertical colour stripes of the tube) and a slight curvature.");
            case 3: return L.t("Televisor de casa con una consola AES: imagen más blanda, máscara de puntos, más curvatura y bordes oscurecidos.", "Home TV with an AES console: softer picture, dot mask, more curvature and darkened edges.");
            case 5: return L.t("Tubo con marco: el monitor de recreativa dentro de un bisel de plástico, con el brillo del tubo y su reflejo en el bisel según la calidad elegida.", "Tube with bezel: the arcade monitor inside a plastic bezel, with the tube glow and its reflection on the bezel depending on the chosen quality.");
            case 4: return L.t("Monitor profesional (PVM) de los que se usaban en estudios: muy nítido, con una rejilla fina y pantalla plana.", "Professional monitor (PVM) like those used in studios: very sharp, with a fine grille and a flat screen.");
            default: return L.t("Sin filtro: los píxeles se ven nítidos y cuadrados, tal cual los dibuja la máquina. Es lo más fiel a los datos, pero no a cómo se veía en una pantalla de tubo.", "No filter: pixels look sharp and square, just as the machine draws them. The most faithful to the data, but not to how it looked on a CRT.");
        }
    }

    private static int cycle(int[] list, int cur, int d) {
        int i = 0;
        for (int k = 0; k < list.length; k++) if (list[k] == cur) i = k;
        return list[Math.floorMod(i + d, list.length)];
    }

    /** Next index of a list of {@link DebugOpts#names}. */
    private static int turn(int kind, int cur, int d) {
        return Math.floorMod(cur + d, DebugOpts.names(kind).length);
    }

    /** Changes row {@code r} to the next ({@code d} = 1) or previous (-1) value. */
    private void change(int r, int d) {
        switch (r) {
            case R_FILTER:
                prefs.setFilter(cycle(FILTERS, prefs.filter(), d));
                // The quality row is enabled or dimmed.
                for (RowView v : rows) if (v.row == R_QUALITY) v.update();
                break;
            case R_QUALITY: prefs.put("quality", Math.floorMod(prefs.quality() + d, QUALITIES)); break;
            case R_BEZEL: prefs.put("bezel", Math.floorMod(prefs.bezel() + d, BEZELS)); break;
            case R_SKIN: prefs.put("skin", Math.floorMod(prefs.skin() + d, SKINS)); break;
            case R_LANG: {
                int i = java.util.Arrays.asList(LANGS).indexOf(prefs.lang());
                prefs.putString("lang", LANGS[Math.floorMod(i + d, LANGS.length)]);
                break;
            }
            case R_ASPECT: prefs.put("aspect", !prefs.originalAspect()); break;
            case R_MUTE: prefs.put("sound", !prefs.sound()); break;
            case R_SPEED: prefs.put("fluid", !prefs.fluid()); break;
            case R_REGION: prefs.put("region", cycle(REGIONS, prefs.region(), d)); break;
            case R_LIVES: prefs.put("lives", cycle(LIVES, prefs.lives(), d)); break;
            case R_DIFFICULTY: prefs.put("difficulty", Math.floorMod(prefs.difficulty() + d, 9)); break;
            case R_WEAPON: prefs.put("weapon", cycle(WEAPON_IDS, prefs.weapon(), d)); break;
            case R_PLAYER2:
            case R_INF_LIVES:
            case R_INF_BOMBS:
            case R_INF_AMMO:
            case R_INVINCIBLE:
                prefs.setFlag(flagOf(r), !prefs.flag(flagOf(r)));
                break;
            case R_ORIGINAL:
                prefs.put("lives", 0);
                prefs.put("difficulty", 0);
                prefs.put("weapon", 0);
                prefs.put("flags", 0);
                refresh();
                break;
            case R_TOUCH: prefs.put("controls", !prefs.showControls()); break;
            case R_RECORD_NET: prefs.put("record_net", !prefs.recordNet()); break;
            case R_UPDATES: prefs.put("updates", !prefs.updates()); break;
            case R_CHECK: break;
            case R_BOOT: DebugOpts.boot = turn(0, DebugOpts.boot, d); break;
            case R_TIME: DebugOpts.speed = turn(3, DebugOpts.speed, d); break;
            case R_PANEL: DebugOpts.panel = !DebugOpts.panel; break;
            case R_WHAT:
                DebugOpts.what = turn(1, DebugOpts.what, d);
                for (RowView v : rows) if (v.row == R_PLACE) v.update();
                break;
            case R_PLACE: DebugOpts.place = turn(2, DebugOpts.place, d); break;
            case R_RECORD: DebugOpts.record = !DebugOpts.record; break;
            case R_FORCE: break;
            case R_VIBRATE: prefs.put("vibrate", !prefs.vibrate()); break;
            case R_EDIT:
                host.editControls();
                return;
            default:
                return;
        }
        host.changed(r);
    }

    private void setSlider(int r, int v) {
        switch (r) {
            case R_VOLUME: prefs.put("volume", v); break;
            case R_OPACITY: prefs.put("opacity", v); break;
            case R_SIZE: prefs.put("size", v); break;
            default: return;
        }
        host.changed(r);
    }

    private int sliderValue(int r) {
        switch (r) {
            case R_VOLUME: return prefs.volume();
            case R_OPACITY: return prefs.opacity();
            case R_SIZE: return prefs.size();
            default: return 0;
        }
    }

    private static int[] sliderRange(int r) {
        switch (r) {
            case R_OPACITY: return new int[]{10, 100, 5};
            case R_SIZE: return new int[]{50, 150, 5};
            default: return new int[]{0, 100, 5};
        }
    }

    // --- Vistas ---

    /** Row: label and value (or bar, or button). */
    private final class RowView extends LinearLayout {
        final int row;
        private final TextView name, val;
        private Ui.Stepper stepper;
        private Slider slider;
        private boolean active;

        RowView(Context c, int row) {
            super(c);
            this.row = row;
            setGravity(Gravity.CENTER_VERTICAL);
            setPadding(px(14), px(2), px(6), px(2));
            setMinimumHeight(px(Ui.low(c) ? 40 : 48));
            int k = kind(row);
            // Same size on all the rows; if it does not fit, it goes to two
            // lines.
            name = Ui.text(c, label(row), 17, k == K_FIELD ? Ui.HINT : Ui.TEXT, k == K_BUTTON ? Ui.bold() : Ui.regular());
            name.setMaxLines(2);
            name.setEllipsize(android.text.TextUtils.TruncateAt.END);
            name.setLineSpacing(0, 0.9f);
            addView(name, new LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
            val = Ui.text(c, "", 18, Ui.TEXT, Ui.bold());
            val.setGravity(Gravity.END);
            if (k == K_VALUE) {
                stepper = new Ui.Stepper(c, 18, d -> {
                    select(row);
                    step(d);
                });
                stepper.setEnabled(!disabled(row));
                LayoutParams sp = new LayoutParams(0, px(Ui.low(c) ? 44 : 48), 1.3f);
                sp.leftMargin = px(4);
                addView(stepper, sp);
            } else if (k == K_SLIDER) {
                int[] rg = sliderRange(row);
                slider = new Slider(c, rg[0], rg[1], rg[2], sliderValue(row), v -> {
                    select(row);
                    setSlider(row, v);
                    val.setText(value(row));
                });
                // The bar takes the same width as the arrows of the other rows.
                addView(slider, new LayoutParams(0, px(40), 1.3f));
                val.setMinWidth(px(56));
                addView(val);
            } else if (k == K_FIELD) {
                val.setTextColor(Ui.TEXT);
                val.setMaxWidth(px(220));
                val.setSingleLine(true);
                val.setEllipsize(android.text.TextUtils.TruncateAt.END);
                addView(val);
            } else {
                TextView go = Ui.text(c, "›", 24, Ui.ACCENT, Ui.bold());
                addView(go);
            }
            setClickable(true);
            setFocusable(true);
            setOnClickListener(v -> {
                // The arrows change the value; tapping the name chooses the row
                // and, if already chosen, goes to the next value.
                boolean was = selected == row;
                if (!was) select(row);
                if (k == K_BUTTON || (k == K_VALUE && was)) step(1);
            });
            setOnFocusChangeListener((v, f) -> {
                if (f && selected != row) select(row);
            });
            update();
        }

        /** D-pad: left and right change the value. */
        @Override
        public boolean onKeyDown(int code, android.view.KeyEvent e) {
            int d = code == android.view.KeyEvent.KEYCODE_DPAD_LEFT ? -1 : code == android.view.KeyEvent.KEYCODE_DPAD_RIGHT ? 1 : 0;
            int k = kind(row);
            if (d != 0 && k == K_VALUE) {
                step(d);
                return true;
            }
            if (d != 0 && k == K_SLIDER) {
                int[] rg = sliderRange(row);
                int v = Math.max(rg[0], Math.min(rg[1], sliderValue(row) + d * rg[2]));
                setSlider(row, v);
                update();
                return true;
            }
            return super.onKeyDown(code, e);
        }

        /** Goes to the next (1) or previous (-1) value. */
        private void step(int d) {
            if (disabled(row)) return;
            change(row, d);
            update();
            if (selected == row) showHelp(row);
        }

        void update() {
            val.setText(value(row));
            if (stepper != null) {
                stepper.setValue(value(row));
                stepper.setEnabled(!disabled(row));
            }
            name.setAlpha((row == R_QUALITY || row == R_FORCE || row == R_PLACE) && disabled(row) ? 0.45f : 1f);
            if (slider != null) slider.setValue(sliderValue(row));
        }

        void setActive(boolean a) {
            active = a;
            setBackground(a ? new Ui.Solid(Color.argb(220, 52, 50, 32), Ui.ACCENT, Math.max(1, px(1.5f)))
                    : new Ui.Solid(Ui.ROW, Color.TRANSPARENT, 0));
        }

        @Override
        protected void dispatchDraw(Canvas c) {
            super.dispatchDraw(c);
            if (active) {
                Paint p = new Paint();
                p.setColor(Ui.ACCENT);
                c.drawRect(0, 0, px(5), getHeight(), p);
            }
        }
    }

    private interface IntSink {
        void set(int v);
    }

    /** Value bar with steps (volume, opacity, size). */
    private static final class Slider extends View {
        private final int min, max, step;
        private int value;
        private final IntSink sink;
        private final Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);

        Slider(Context c, int min, int max, int step, int value, IntSink sink) {
            super(c);
            this.min = min;
            this.max = max;
            this.step = step;
            this.value = value;
            this.sink = sink;
        }

        void setValue(int v) {
            value = v;
            invalidate();
        }

        @Override
        public boolean onTouchEvent(MotionEvent e) {
            switch (e.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    getParent().requestDisallowInterceptTouchEvent(true);
                    // fallthrough
                case MotionEvent.ACTION_MOVE: {
                    float pad = getHeight() / 4f;
                    float k = (e.getX() - pad) / Math.max(1f, getWidth() - 2 * pad);
                    k = Math.max(0f, Math.min(1f, k));
                    int v = min + Math.round(k * (max - min) / step) * step;
                    v = Math.max(min, Math.min(max, v));
                    if (v != value) {
                        value = v;
                        sink.set(v);
                        invalidate();
                    }
                    return true;
                }
                case MotionEvent.ACTION_UP:
                case MotionEvent.ACTION_CANCEL:
                    getParent().requestDisallowInterceptTouchEvent(false);
                    return true;
                default:
                    return true;
            }
        }

        @Override
        protected void onDraw(Canvas c) {
            float h = getHeight(), w = getWidth(), pad = h / 4f;
            float th = Math.max(4f, h / 5f), y = (h - th) / 2f;
            float k = (value - min) / (float) (max - min);
            float x = pad + k * (w - 2 * pad);
            p.setColor(Ui.INK);
            c.drawRect(pad, y, w - pad, y + th, p);
            p.setColor(Ui.ACCENT);
            c.drawRect(pad, y, x, y + th, p);
            p.setColor(Ui.BORDER);
            float kw = h / 3.2f;
            c.drawRect(x - kw / 2f, h * 0.18f, x + kw / 2f, h * 0.82f, p);
            p.setColor(Ui.TEXT);
            c.drawRect(x - kw / 2f + 2, h * 0.18f + 2, x + kw / 2f - 2, h * 0.82f - 2, p);
        }
    }
}
