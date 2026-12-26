package es.mslug.port;

import android.content.Context;
import android.content.SharedPreferences;

/** Preferences of the app (cheats, controls, multiplayer). */
public final class Prefs {
    public static final int F_INF_LIVES = 1;
    public static final int F_INF_BOMBS = 1 << 1;
    public static final int F_INF_AMMO = 1 << 2;
    public static final int F_INVINCIBLE = 1 << 3;
    public static final int F_PLAYER2 = 1 << 4;

    /** Game modes: single, two on the same device, online (beta). */
    public static final int MODE_SOLO = 0;
    public static final int MODE_LOCAL = 1;
    public static final int MODE_NET = 2;

    private final SharedPreferences sp;

    public Prefs(Context c) {
        sp = c.getSharedPreferences("mslug", Context.MODE_PRIVATE);
    }

    public int lives() { return sp.getInt("lives", 0); }
    public int difficulty() { return sp.getInt("difficulty", 0); }
    public int flags() { return sp.getInt("flags", 0); }
    public int weapon() { return sp.getInt("weapon", 0); }
    /** Unmuted (the sound is always generated; muting = volume 0). */
    public boolean sound() { return sp.getBoolean("sound", true); }
    /** Master volume (0-100). */
    public int volume() { return sp.getInt("volume", 100); }
    /** Smooth speed (CPU at double) or accurate (the arcade's). */
    public boolean fluid() { return sp.getBoolean("fluid", true); }
    /** BIOS country: 0 Japan, 1 USA, 2 Europe (online, that of the loaded BIOS). */
    public int region() { return sp.getInt("region", 2); }
    /** Effective volume (0-1) with the mute applied. */
    public float gain() { return sound() ? volume() / 100f : 0f; }
    public boolean vibrate() { return sp.getBoolean("vibrate", true); }
    public boolean showControls() { return sp.getBoolean("controls", true); }
    /** Opacity of the touch controls (0-100). */
    public int opacity() { return sp.getInt("opacity", 55); }
    /** Size of the touch controls (50-150 %). */
    public int size() { return sp.getInt("size", 100); }
    public int mode() { return sp.getInt("mode", MODE_SOLO); }
    /**
     * Picture filter: index of {@code mslug_core::post::Preset::ALL} (0 =
     * none).
     */
    public int filter() {
        int f = sp.getInt("filter", 0);
        // Older versions stored "smooth the picture" as a separate setting,
        // only without a filter.
        return f == 0 && sp.getBoolean("smooth", false) ? F_SMOOTH : f;
    }

    public void setFilter(int f) {
        sp.edit().putInt("filter", f).remove("smooth").apply();
    }

    /** Index of the filter that only smooths on enlarging. */
    static final int F_SMOOTH = 6;

    /**
     * Quality of the tube with a frame: index of {@code
     * mslug_core::post::Quality::ALL} (1 = medium).
     */
    public int quality() { return sp.getInt("quality", 1); }
    /** Pixels with the original aspect (45:44) instead of square. */
    public boolean originalAspect() { return sp.getBoolean("aspect", false); }
    /** Frame of the black bars: index of {@code mslug_core::bezel::Bezel::ALL}. */
    public int bezel() { return sp.getInt("bezel", 2); }
    /**
     * Look of the soldiers on the bars and in the online selection: index of
     * {@code mslug_core::skins::Style::ALL}.
     */
    public int skin() { return sp.getInt("skin", 0); }
    /** Record online games. */
    public boolean recordNet() { return sp.getBoolean("record_net", false); }
    /** Look for a new version on opening. */
    public boolean updates() { return sp.getBoolean("updates", true); }
    /** Language of the menus: auto, es, en. */
    public String lang() { return sp.getString("lang", "auto"); }
    /** Layout of the touch controls ({@code null} = the default one). */
    public TouchLayout layout() { return TouchLayout.decode(sp.getString("layout", "")); }

    public boolean flag(int f) { return (flags() & f) != 0; }

    public void setFlag(int f, boolean on) {
        put("flags", on ? flags() | f : flags() & ~f);
    }

    public void put(String k, int v) { sp.edit().putInt(k, v).apply(); }
    public void put(String k, boolean v) { sp.edit().putBoolean(k, v).apply(); }
    public void putString(String k, String v) { sp.edit().putString(k, v).apply(); }

    /** Applies the cheats to the native library. */
    public void applyTweaks() {
        Native.setTweaks(lives(), difficulty(), flags(), weapon());
    }
}
