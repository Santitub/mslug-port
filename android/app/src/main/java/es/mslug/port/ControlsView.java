package es.mslug.port;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.DashPathEffect;
import android.graphics.Paint;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.view.HapticFeedbackConstants;
import android.view.MotionEvent;
import android.view.View;

/**
 * Touch controls on top of the game: stick, fire (A), jump (B) and grenade (C)
 * buttons, coin, START and pause, placed by a {@link TouchLayout}. Multitouch;
 * the finger can slide between buttons.
 *
 * <p>With the controls hidden only the pause button is left (to be able to open
 * the menu). In edit mode the controls do not play: drag to move them, pinch to
 * change their size, and the touched one is selected ({@link EditListener}).
 */
public final class ControlsView extends View {
    public interface Listener {
        void onPad(int pad);
        /** Pause button: open the menu. */
        void onMenu();
    }

    /** Edit mode events. */
    public interface EditListener {
        /** Selected control (or -1). */
        void onSelect(int id);
        /** The layout has changed (moved or resized). */
        void onChanged();
    }

    private static final int MAX_POINTERS = 10;

    private final Listener listener;
    private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint stroke = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint select = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint text = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final float density;
    private int alpha = 140;
    private float globalScale = 1f;
    private boolean haptics = true;
    private boolean touchVisible = true;
    private TouchLayout layout;
    /** The layout is the default one (recomputed if the size changes). */
    private boolean factory;

    /** Round buttons and pills (including the stick, as a circle). */
    private static final class Btn {
        final int id;
        final int bit;
        final String label;
        final boolean pill;
        float x, y, r;
        final RectF rect = new RectF();

        Btn(int id, int bit, String label, boolean pill) {
            this.id = id;
            this.bit = bit;
            this.label = label;
            this.pill = pill;
        }

        boolean hit(float px, float py, float slop) {
            if (pill) return px >= rect.left - slop && px <= rect.right + slop && py >= rect.top - slop && py <= rect.bottom + slop;
            float dx = px - x, dy = py - y;
            return dx * dx + dy * dy <= (r + slop) * (r + slop);
        }
    }

    private final Btn stick = new Btn(TouchLayout.STICK, 0, "", false);
    private final Btn fire = new Btn(TouchLayout.FIRE, Pad.A, "A", false);
    private final Btn jump = new Btn(TouchLayout.JUMP, Pad.B, "B", false);
    private final Btn grenade = new Btn(TouchLayout.GRENADE, Pad.C, "C", false);
    private final Btn start = new Btn(TouchLayout.START, Pad.START, "START", true);
    private final Btn coin = new Btn(TouchLayout.COIN, Pad.COIN, "", true);
    /** Pause (bit 0: does not go to the game). */
    private final Btn pause = new Btn(TouchLayout.PAUSE, 0, "II", true);
    /** In the order of {@link TouchLayout}. */
    private final Btn[] all = {stick, fire, jump, grenade, start, coin, pause};
    private final Btn[] buttons = {fire, jump, grenade, start, coin, pause};

    /** Finger on the stick (-1 = none) and position of the knob. */
    private int stickPointer = -1;
    private float knobX, knobY;
    private final Btn[] held = new Btn[MAX_POINTERS];
    private int pad;

    // Edit mode.
    private EditListener editor;
    private int selected = -1;
    private int dragPointer = -1;
    private float dragDx, dragDy;
    private float pinchStart, pinchScale;

    public ControlsView(Context c, Listener l) {
        super(c);
        listener = l;
        density = c.getResources().getDisplayMetrics().density;
        stroke.setStyle(Paint.Style.STROKE);
        stroke.setStrokeWidth(2 * density);
        select.setStyle(Paint.Style.STROKE);
        select.setStrokeWidth(3 * density);
        select.setColor(Color.rgb(255, 196, 70));
        select.setPathEffect(new DashPathEffect(new float[]{10 * density, 6 * density}, 0));
        text.setTextAlign(Paint.Align.CENTER);
        // The app's font, not the system's.
        text.setTypeface(Ui.bold());
    }

    /** Opacity 0-100, overall size 50-150 %. */
    public void configure(int opacity, int sizePct, boolean haptics) {
        alpha = Math.max(20, Math.min(255, opacity * 255 / 100));
        globalScale = Math.max(0.5f, Math.min(1.5f, sizePct / 100f));
        this.haptics = haptics;
        relayout();
    }

    /** Layout to use ({@code null} = the default one). */
    public void setLayout(TouchLayout l) {
        layout = l;
        factory = false;
        relayout();
    }

    /**
     * The current layout (the default one if no other has been chosen), to edit
     * it: from here on it no longer adapts to the size of the view.
     */
    public TouchLayout layout() {
        TouchLayout l = lay();
        factory = false;
        return l;
    }

    /** The current layout without marking it as edited. */
    private TouchLayout lay() {
        if (layout == null) {
            layout = TouchLayout.defaults(aspect());
            factory = true;
        }
        return layout;
    }

    private float aspect() {
        int w = getWidth(), h = getHeight();
        return w > 0 && h > 0 ? w / (float) h : 2.2f;
    }

    /** Shows or hides the controls; the pause is always visible. */
    public void setTouchVisible(boolean on) {
        touchVisible = on;
        clear();
    }

    public boolean touchVisible() {
        return touchVisible;
    }

    /** Enters or leaves edit mode. */
    public void setEditor(EditListener e) {
        clear();
        editor = e;
        selected = -1;
        dragPointer = -1;
        invalidate();
    }

    public int selected() {
        return selected;
    }

    public void select(int id) {
        selected = id;
        if (editor != null) editor.onSelect(id);
        invalidate();
    }

    @Override
    protected void onSizeChanged(int w, int h, int ow, int oh) {
        if (factory) layout = null;
        relayout();
    }

    /** Places the controls by the layout and the size of the view. */
    public void relayout() {
        int w = getWidth(), h = getHeight();
        if (w == 0 || h == 0) return;
        TouchLayout l = lay();
        float u = Math.min(w, h) * globalScale;
        for (Btn b : all) {
            float s = l.scale[b.id];
            float cx = l.x[b.id] * w, cy = l.y[b.id] * h;
            if (b.pill) {
                float pw = (b == pause ? 48 : 92) * density * globalScale * s;
                float ph = 34 * density * globalScale * s;
                b.rect.set(cx - pw / 2, cy - ph / 2, cx + pw / 2, cy + ph / 2);
                b.x = cx;
                b.y = cy;
                b.r = ph / 2;
            } else {
                b.x = cx;
                b.y = cy;
                b.r = u * s * (b == stick ? 0.19f : b == fire ? 0.098f : 0.085f);
            }
        }
        knobX = stick.x;
        knobY = stick.y;
        invalidate();
    }

    private int colorOf(Btn b) {
        return lay().color[b.id];
    }

    @Override
    protected void onDraw(Canvas c) {
        int a = alpha;
        boolean editing = editor != null;
        if (touchVisible || editing) {
            int sc = colorOf(stick);
            fill.setColor(withAlpha(sc, a / 3));
            c.drawCircle(stick.x, stick.y, stick.r, fill);
            stroke.setColor(withAlpha(sc, a));
            c.drawCircle(stick.x, stick.y, stick.r, stroke);
            fill.setColor(withAlpha(sc, a));
            c.drawCircle(knobX, knobY, stick.r * 0.42f, fill);
        }
        for (Btn b : buttons) {
            if (!touchVisible && !editing && b != pause) continue;
            boolean down = isHeld(b);
            int col = colorOf(b);
            fill.setColor(withAlpha(col, down ? Math.min(255, a + 80) : a));
            stroke.setColor(Color.argb(a, 255, 255, 255));
            text.setColor(Color.argb(Math.min(255, a + 60), 20, 20, 20));
            if (luminance(col) < 0.35f) text.setColor(Color.argb(Math.min(255, a + 60), 240, 240, 240));
            if (b.pill) {
                c.drawRoundRect(b.rect, b.r, b.r, fill);
                text.setTextSize(b.r * 0.85f);
            } else {
                c.drawCircle(b.x, b.y, b.r, fill);
                c.drawCircle(b.x, b.y, b.r, stroke);
                text.setTextSize(b.r * 0.8f);
            }
            c.drawText(b == coin ? L.t("MONEDA", "COIN") : b.label, b.x, b.y - (text.descent() + text.ascent()) / 2, text);
        }
        if (editing && selected >= 0) {
            Btn b = all[selected];
            float pad = 6 * density;
            if (b.pill) {
                RectF r = new RectF(b.rect.left - pad, b.rect.top - pad, b.rect.right + pad, b.rect.bottom + pad);
                c.drawRoundRect(r, b.r + pad, b.r + pad, select);
            } else {
                c.drawCircle(b.x, b.y, b.r + pad, select);
            }
        }
    }

    private static int withAlpha(int col, int a) {
        return Color.argb(a, Color.red(col), Color.green(col), Color.blue(col));
    }

    private static float luminance(int c) {
        return (0.3f * Color.red(c) + 0.59f * Color.green(c) + 0.11f * Color.blue(c)) / 255f;
    }

    private boolean isHeld(Btn b) {
        for (Btn h : held) if (h == b) return true;
        return false;
    }

    private Btn buttonAt(float x, float y, boolean withStick) {
        float slop = 6 * density;
        Btn best = null;
        float bd = Float.MAX_VALUE;
        for (Btn b : withStick ? all : buttons) {
            if (!touchVisible && editor == null && b != pause) continue;
            if (!b.hit(x, y, slop)) continue;
            float d = (x - b.x) * (x - b.x) + (y - b.y) * (y - b.y);
            if (d < bd) {
                bd = d;
                best = b;
            }
        }
        return best;
    }

    @Override
    public boolean onTouchEvent(MotionEvent e) {
        if (editor != null) return editTouch(e);
        int act = e.getActionMasked();
        int idx = e.getActionIndex();
        switch (act) {
            case MotionEvent.ACTION_DOWN:
            case MotionEvent.ACTION_POINTER_DOWN:
                down(e.getPointerId(idx), e.getX(idx), e.getY(idx));
                break;
            case MotionEvent.ACTION_MOVE:
                for (int i = 0; i < e.getPointerCount(); i++) move(e.getPointerId(i), e.getX(i), e.getY(i));
                break;
            case MotionEvent.ACTION_UP:
            case MotionEvent.ACTION_POINTER_UP:
                up(e.getPointerId(idx));
                break;
            case MotionEvent.ACTION_CANCEL:
                for (int i = 0; i < MAX_POINTERS; i++) up(i);
                break;
            default:
                break;
        }
        update();
        return true;
    }

    private void down(int id, float x, float y) {
        if (id >= MAX_POINTERS) return;
        Btn b = buttonAt(x, y, false);
        if (b == pause) {
            listener.onMenu();
            return;
        }
        if (!touchVisible) return;
        if (b != null) {
            held[id] = b;
            buzz();
            return;
        }
        // Stick: anywhere in its half of the screen (except buttons).
        boolean leftHalf = stick.x < getWidth() / 2f;
        if ((x < getWidth() / 2f) == leftHalf && stickPointer < 0) {
            stickPointer = id;
            move(id, x, y);
        }
    }

    private void move(int id, float x, float y) {
        if (id == stickPointer) {
            float dx = x - stick.x, dy = y - stick.y;
            float d = (float) Math.hypot(dx, dy);
            float max = stick.r;
            if (d > max) {
                dx *= max / d;
                dy *= max / d;
            }
            knobX = stick.x + dx;
            knobY = stick.y + dy;
            return;
        }
        if (id < MAX_POINTERS && held[id] != null) {
            Btn b = buttonAt(x, y, false);
            if (b != null && b != pause && b != held[id]) {
                held[id] = b;
                buzz();
            }
        }
    }

    private void up(int id) {
        if (id == stickPointer) {
            stickPointer = -1;
            knobX = stick.x;
            knobY = stick.y;
        }
        if (id >= 0 && id < MAX_POINTERS) held[id] = null;
    }

    /** Editing: drag moves, pinch resizes. */
    private boolean editTouch(MotionEvent e) {
        int act = e.getActionMasked();
        int idx = e.getActionIndex();
        TouchLayout l = layout();
        switch (act) {
            case MotionEvent.ACTION_DOWN: {
                Btn b = buttonAt(e.getX(), e.getY(), true);
                select(b == null ? -1 : b.id);
                if (b != null) {
                    dragPointer = e.getPointerId(0);
                    dragDx = b.x - e.getX();
                    dragDy = b.y - e.getY();
                }
                break;
            }
            case MotionEvent.ACTION_POINTER_DOWN:
                if (selected >= 0 && e.getPointerCount() == 2) {
                    pinchStart = spacing(e);
                    pinchScale = l.scale[selected];
                    dragPointer = -1;
                }
                break;
            case MotionEvent.ACTION_MOVE:
                if (selected < 0) break;
                if (e.getPointerCount() >= 2 && pinchStart > 0) {
                    l.scale[selected] = TouchLayout.clamp(pinchScale * spacing(e) / pinchStart,
                            TouchLayout.MIN_SCALE, TouchLayout.MAX_SCALE);
                    relayout();
                    editor.onChanged();
                } else if (dragPointer >= 0) {
                    int i = e.findPointerIndex(dragPointer);
                    if (i < 0) break;
                    l.x[selected] = TouchLayout.clamp((e.getX(i) + dragDx) / getWidth(), 0f, 1f);
                    l.y[selected] = TouchLayout.clamp((e.getY(i) + dragDy) / getHeight(), 0f, 1f);
                    relayout();
                    editor.onChanged();
                }
                break;
            case MotionEvent.ACTION_POINTER_UP:
                pinchStart = 0;
                break;
            case MotionEvent.ACTION_UP:
            case MotionEvent.ACTION_CANCEL:
                dragPointer = -1;
                pinchStart = 0;
                break;
            default:
                break;
        }
        return true;
    }

    private static float spacing(MotionEvent e) {
        return (float) Math.hypot(e.getX(0) - e.getX(1), e.getY(0) - e.getY(1));
    }

    private void buzz() {
        if (haptics) performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY);
    }

    private void update() {
        int p = 0;
        if (stickPointer >= 0) {
            float dx = knobX - stick.x, dy = knobY - stick.y;
            float dead = stick.r * 0.3f;
            // 8 directions: each axis counts if it is more than ~22.5° from the
            // other.
            float ax = Math.abs(dx), ay = Math.abs(dy);
            if (Math.hypot(dx, dy) > dead) {
                if (ax > ay * 0.41f) p |= dx < 0 ? Pad.LEFT : Pad.RIGHT;
                if (ay > ax * 0.41f) p |= dy < 0 ? Pad.UP : Pad.DOWN;
            }
        }
        for (Btn b : held) if (b != null) p |= b.bit;
        if (p != pad) {
            pad = p;
            listener.onPad(p);
        }
        invalidate();
    }

    /** Releases everything (on losing the focus). */
    public void clear() {
        for (int i = 0; i < MAX_POINTERS; i++) up(i);
        update();
    }
}
