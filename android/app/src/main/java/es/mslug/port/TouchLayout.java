package es.mslug.port;

import android.graphics.Color;

/**
 * Layout of the touch controls: for each control, its centre (in fractions of
 * the screen's width and height), its size (relative to the default) and its
 * colour. Saved as text in {@link Prefs#layout()}.
 */
public final class TouchLayout {
    public static final int STICK = 0;
    public static final int FIRE = 1;
    public static final int JUMP = 2;
    public static final int GRENADE = 3;
    public static final int START = 4;
    public static final int COIN = 5;
    public static final int PAUSE = 6;
    public static final int COUNT = 7;

    /** Default colours. */
    public static final int[] DEFAULT_COLORS = {
            Color.rgb(255, 255, 255),
            Color.rgb(220, 70, 60),
            Color.rgb(70, 150, 230),
            Color.rgb(240, 190, 60),
            Color.rgb(200, 200, 200),
            Color.rgb(200, 200, 200),
            Color.rgb(200, 200, 200),
    };

    /** Colours offered by the editor. */
    public static final int[] PALETTE = {
            Color.rgb(255, 255, 255), Color.rgb(160, 160, 166), Color.rgb(60, 60, 66),
            Color.rgb(220, 70, 60), Color.rgb(240, 130, 50), Color.rgb(240, 190, 60),
            Color.rgb(110, 200, 90), Color.rgb(60, 190, 190), Color.rgb(70, 150, 230),
            Color.rgb(150, 100, 230), Color.rgb(230, 100, 180),
    };

    public static final float MIN_SCALE = 0.5f;
    public static final float MAX_SCALE = 2.0f;

    public final float[] x = new float[COUNT];
    public final float[] y = new float[COUNT];
    public final float[] scale = new float[COUNT];
    public final int[] color = new int[COUNT];

    /** Default layout (stick at the bottom left, buttons on the right). */
    public static TouchLayout defaults(float aspect) {
        TouchLayout l = new TouchLayout();
        // The default measures depend on the short side: converted to fractions
        // with the screen's width/height ratio.
        float u = 1f / Math.max(1f, aspect);
        float m = 0.06f;
        float stickR = 0.19f;
        l.set(STICK, (m + stickR * 1.15f) * u, 1f - m - stickR * 1.15f);
        float br = 0.085f;
        float cx = 1f - (m + br * 3.2f) * u, cy = 1f - m - br * 2.3f;
        l.set(FIRE, cx - br * 1.25f * u, cy + br * 0.55f);
        l.set(JUMP, cx + br * 1.35f * u, cy + br * 0.35f);
        l.set(GRENADE, cx + br * 0.2f * u, cy - br * 1.75f);
        l.set(START, 1f - 0.08f * u - 0.04f, 0.08f);
        l.set(COIN, 1f - 0.08f * u - 0.04f, 0.19f);
        l.set(PAUSE, 0.05f + 0.03f * u, 0.08f);
        for (int i = 0; i < COUNT; i++) {
            l.scale[i] = 1f;
            l.color[i] = DEFAULT_COLORS[i];
        }
        return l;
    }

    private void set(int id, float fx, float fy) {
        x[id] = fx;
        y[id] = fy;
    }

    public TouchLayout copy() {
        TouchLayout l = new TouchLayout();
        System.arraycopy(x, 0, l.x, 0, COUNT);
        System.arraycopy(y, 0, l.y, 0, COUNT);
        System.arraycopy(scale, 0, l.scale, 0, COUNT);
        System.arraycopy(color, 0, l.color, 0, COUNT);
        return l;
    }

    /** {@code x,y,scale,colour} per control, separated by {@code ;}. */
    public String encode() {
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < COUNT; i++) {
            if (i > 0) sb.append(';');
            sb.append(x[i]).append(',').append(y[i]).append(',').append(scale[i]).append(',').append(Integer.toHexString(color[i]));
        }
        return sb.toString();
    }

    /**
     * Reads what was saved; {@code null} if there is nothing or it is not
     * understood.
     */
    public static TouchLayout decode(String s) {
        if (s == null || s.isEmpty()) return null;
        String[] parts = s.split(";");
        if (parts.length != COUNT) return null;
        TouchLayout l = new TouchLayout();
        try {
            for (int i = 0; i < COUNT; i++) {
                String[] f = parts[i].split(",");
                l.x[i] = clamp(Float.parseFloat(f[0]), 0f, 1f);
                l.y[i] = clamp(Float.parseFloat(f[1]), 0f, 1f);
                l.scale[i] = clamp(Float.parseFloat(f[2]), MIN_SCALE, MAX_SCALE);
                l.color[i] = (int) Long.parseLong(f[3], 16) | 0xFF000000;
            }
        } catch (RuntimeException e) {
            return null;
        }
        return l;
    }

    static float clamp(float v, float lo, float hi) {
        return Math.max(lo, Math.min(hi, v));
    }
}
