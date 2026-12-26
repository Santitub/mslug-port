package es.mslug.port;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.ColorFilter;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.PixelFormat;
import android.graphics.Rect;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.os.SystemClock;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.widget.LinearLayout;
import android.widget.TextView;

/**
 * Military look shared with the PC version ({@code crates/mslug-sdl}, {@code
 * ui.rs}): steel plates with rivets, hazard strips, title in a stencil font
 * (Black Ops One) and texts in Barlow Condensed.
 */
public final class Ui {
    // Colours of `ui::theme`.
    public static final int BORDER = Color.rgb(112, 102, 64);
    public static final int TEXT = Color.rgb(234, 226, 200);
    public static final int HINT = Color.rgb(162, 154, 122);
    public static final int DISABLED = Color.rgb(98, 96, 78);
    public static final int ACCENT = Color.rgb(242, 190, 44);
    /** Text on yellow. */
    public static final int INK = Color.rgb(22, 20, 12);
    /** Khaki of the section titles. */
    public static final int KHAKI = Color.rgb(176, 160, 104);
    /** Stamp red. */
    public static final int RED = Color.rgb(168, 52, 34);
    /** "Correct" green. */
    public static final int OK = Color.rgb(132, 178, 74);
    /**
     * Background of the plates (slightly transparent, lets the landscape
     * through).
     */
    public static final int PLATE = Color.argb(236, 24, 26, 18);
    /** Background of the rows and strips. */
    public static final int ROW = Color.argb(200, 34, 36, 26);
    public static final int STRIP = Color.argb(238, 14, 15, 10);

    private static Typeface regular, bold, stencil;

    private Ui() {}

    public static void init(Context c) {
        if (regular != null) return;
        regular = Typeface.createFromAsset(c.getAssets(), "fonts/BarlowCondensed-Medium.ttf");
        bold = Typeface.createFromAsset(c.getAssets(), "fonts/BarlowCondensed-SemiBold.ttf");
        stencil = Typeface.createFromAsset(c.getAssets(), "fonts/BlackOpsOne-Regular.ttf");
    }

    public static Typeface regular() { return regular; }
    public static Typeface bold() { return bold; }
    public static Typeface stencil() { return stencil; }

    public static int px(Context c, float dp) {
        return Math.round(dp * c.getResources().getDisplayMetrics().density);
    }

    /** Screen width in dp. */
    public static float widthDp(Context c) {
        return c.getResources().getDisplayMetrics().widthPixels / c.getResources().getDisplayMetrics().density;
    }

    /**
     * Seconds for the animations. In {@code double}: in {@code float}, with the
     * device on for several days, the clock moves in jumps.
     */
    static double secs() {
        return SystemClock.uptimeMillis() / 1000.0;
    }

    /** Low screen (a phone in landscape): everything more compact. */
    static boolean low(Context c) {
        return c.getResources().getDisplayMetrics().heightPixels / c.getResources().getDisplayMetrics().density < 520;
    }

    public static int fade(int color, float a) {
        return Color.argb(Math.round(Color.alpha(color) * Math.max(0f, Math.min(1f, a))),
                Color.red(color), Color.green(color), Color.blue(color));
    }

    public static TextView text(Context c, String s, float sp, int color, Typeface tf) {
        TextView t = new TextView(c);
        t.setText(s);
        t.setTextSize(TypedValue.COMPLEX_UNIT_SP, sp);
        t.setTextColor(color);
        t.setTypeface(tf);
        t.setIncludeFontPadding(false);
        return t;
    }

    /** A line of text that shrinks (down to {@code min}) to fit its width. */
    public static TextView fit(Context c, String s, float sp, float min, int color, Typeface tf) {
        Fit t = new Fit(c, sp, min);
        t.setText(s);
        t.setTextColor(color);
        t.setTypeface(tf);
        t.setIncludeFontPadding(false);
        return t;
    }

    private static final class Fit extends TextView {
        private final float max, min;

        Fit(Context c, float max, float min) {
            super(c);
            this.max = sp(max);
            this.min = sp(min);
            setTextSize(TypedValue.COMPLEX_UNIT_PX, this.max);
            setSingleLine(true);
            setEllipsize(android.text.TextUtils.TruncateAt.END);
        }

        private float sp(float v) {
            return TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, v, getResources().getDisplayMetrics());
        }

        @Override
        protected void onMeasure(int ws, int hs) {
            int avail = MeasureSpec.getSize(ws) - getPaddingLeft() - getPaddingRight();
            if (MeasureSpec.getMode(ws) != MeasureSpec.UNSPECIFIED && avail > 0) {
                Paint q = new Paint(getPaint());
                q.setTextSize(max);
                float w = q.measureText(getText().toString()) + 1;
                float size = w > avail ? Math.max(min, max * avail / w) : max;
                if (Math.abs(size - getTextSize()) > 0.25f) setTextSize(TypedValue.COMPLEX_UNIT_PX, size);
            }
            super.onMeasure(ws, hs);
        }
    }

    /** Scrolling list: bar visible on the right, without bounce. */
    public static android.widget.ScrollView scroller(Context c) {
        android.widget.ScrollView s = new android.widget.ScrollView(c);
        s.setOverScrollMode(View.OVER_SCROLL_NEVER);
        s.setScrollbarFadingEnabled(false);
        s.setScrollBarStyle(View.SCROLLBARS_OUTSIDE_OVERLAY);
        s.setScrollBarSize(px(c, 3));
        s.setVerticalScrollbarThumbDrawable(new Solid(BORDER, Color.TRANSPARENT, 0));
        s.setPadding(0, 0, px(c, 10), 0);
        return s;
    }

    /** Thin animated hazard strip (headers and bottom strip). */
    public static View band(Context c) {
        Hazard h = new Hazard(c, 8, true);
        h.setLayoutParams(new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, px(c, 5)));
        return h;
    }

    /** Cross to close a page. */
    public static View close(Context c, Runnable onClose) {
        View v = new View(c) {
            private final Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);

            @Override
            protected void onDraw(Canvas cv) {
                float w = getWidth(), h = getHeight(), b = Math.max(1, px(getContext(), 1.5f));
                p.setStyle(Paint.Style.STROKE);
                p.setStrokeWidth(b);
                p.setColor(isFocused() ? ACCENT : BORDER);
                cv.drawRect(b / 2, b / 2, w - b / 2, h - b / 2, p);
                p.setColor(isFocused() || isPressed() ? ACCENT : TEXT);
                p.setStrokeWidth(Math.max(2, px(getContext(), 2)));
                float m = w * 0.3f;
                cv.drawLine(m, m, w - m, h - m, p);
                cv.drawLine(w - m, m, m, h - m, p);
            }
        };
        int d = px(c, 34);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(d, d);
        lp.leftMargin = px(c, 10);
        v.setLayoutParams(lp);
        v.setContentDescription(L.t("Cerrar", "Close"));
        v.setClickable(true);
        v.setFocusable(true);
        v.setOnFocusChangeListener((x, f) -> x.invalidate());
        v.setOnClickListener(x -> onClose.run());
        return v;
    }

    /** {@link Stepper} event: -1 = previous, 1 = next. */
    public interface Step {
        void step(int d);
    }

    /**
     * Value between arrows, {@code ‹ value ›}, of fixed width: the left half
     * goes back to the previous value and the right half to the next.
     */
    public static final class Stepper extends LinearLayout {
        private final TextView val;
        private final TextView[] arrows = new TextView[2];
        private final Step step;

        public Stepper(Context c, float sp, Step step) {
            super(c);
            this.step = step;
            setGravity(Gravity.CENTER_VERTICAL);
            // Two lines rather than tiny letters or "…": "Automático
            // (español)".
            val = text(c, "", sp - 2, TEXT, bold);
            val.setGravity(Gravity.CENTER);
            val.setMaxLines(2);
            val.setEllipsize(android.text.TextUtils.TruncateAt.END);
            val.setLineSpacing(0, 0.9f);
            arrows[0] = arrow(c, "‹");
            arrows[1] = arrow(c, "›");
            addView(arrows[0]);
            addView(val, new LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
            addView(arrows[1]);
            setClickable(true);
        }

        private static TextView arrow(Context c, String s) {
            TextView t = text(c, s, 26, ACCENT, bold);
            t.setGravity(Gravity.CENTER);
            t.setPadding(0, 0, 0, px(c, 4));
            // Touch area of 40 dp even though the arrow is thin.
            t.setLayoutParams(new LayoutParams(px(c, 40), ViewGroup.LayoutParams.MATCH_PARENT));
            return t;
        }

        public void setValue(String s) {
            val.setText(s);
        }

        @Override
        public void setEnabled(boolean e) {
            super.setEnabled(e);
            for (TextView a : arrows) a.setVisibility(e ? VISIBLE : INVISIBLE);
            val.setTextColor(e ? TEXT : HINT);
        }

        @Override
        public boolean onTouchEvent(MotionEvent e) {
            if (!isEnabled()) return false;
            int side = e.getX() < getWidth() / 2f ? 0 : 1;
            switch (e.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    arrows[side].setTextColor(TEXT);
                    return true;
                case MotionEvent.ACTION_UP:
                    if (e.getX() >= 0 && e.getX() <= getWidth() && e.getY() >= 0 && e.getY() <= getHeight()) {
                        playSoundEffect(android.view.SoundEffectConstants.CLICK);
                        step.step(side == 0 ? -1 : 1);
                    }
                    // fallthrough
                case MotionEvent.ACTION_CANCEL:
                    for (TextView a : arrows) a.setTextColor(ACCENT);
                    return true;
                default:
                    return true;
            }
        }
    }

    /** Section title in khaki, as in the PC settings. */
    public static TextView section(Context c, String s) {
        TextView t = text(c, s.toUpperCase(), 15, KHAKI, bold);
        t.setLetterSpacing(0.12f);
        t.setPadding(0, px(c, 14), 0, px(c, 6));
        return t;
    }

    /** Visual response on pressing (darkens slightly). */
    public static void pressable(View v) {
        v.setOnTouchListener((view, e) -> {
            switch (e.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    view.setAlpha(0.75f);
                    break;
                case MotionEvent.ACTION_UP:
                case MotionEvent.ACTION_CANCEL:
                    view.setAlpha(view.isEnabled() ? 1f : 0.45f);
                    break;
                default:
                    break;
            }
            return false;
        });
    }

    /** Yellow button with dark letters (the PLAY one) or steel. */
    public static TextView button(Context c, String s, boolean primary) {
        TextView b = text(c, s.toUpperCase(), primary ? 26 : 18, primary ? INK : TEXT, bold);
        b.setLetterSpacing(0.08f);
        b.setGravity(Gravity.CENTER);
        int ph = px(c, primary ? 28 : 18), pv = px(c, primary ? 12 : 9);
        b.setPadding(ph, pv, ph, pv);
        b.setBackground(primary ? new Solid(ACCENT, INK, px(c, 2)) : new Solid(ROW, BORDER, px(c, 2)));
        b.setClickable(true);
        b.setFocusable(true);
        pressable(b);
        return b;
    }

    /** Chip with a border (e.g. "COMING SOON"). */
    public static TextView chip(Context c, String s, int color) {
        TextView t = text(c, s.toUpperCase(), 12, color, bold);
        t.setLetterSpacing(0.08f);
        t.setPadding(px(c, 7), px(c, 3), px(c, 7), px(c, 3));
        t.setBackground(new Solid(Color.TRANSPARENT, color, Math.max(1, px(c, 1.5f))));
        return t;
    }

    /** Round status light. */
    public static View dot(Context c, int color) {
        View v = new View(c) {
            final Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);

            @Override
            protected void onDraw(Canvas cv) {
                p.setColor(color);
                float r = Math.min(getWidth(), getHeight()) / 2f;
                cv.drawCircle(getWidth() / 2f, getHeight() / 2f, r, p);
            }
        };
        int d = px(c, 9);
        v.setLayoutParams(new LinearLayout.LayoutParams(d, d));
        return v;
    }

    /** Rectangle of a colour with a border. */
    public static final class Solid extends Drawable {
        private final Paint fill = new Paint(), line = new Paint();
        private final int b;

        public Solid(int color, int border, int width) {
            fill.setColor(color);
            line.setColor(border);
            b = width;
        }

        @Override
        public void draw(Canvas c) {
            Rect r = getBounds();
            c.drawRect(r.left + b, r.top + b, r.right - b, r.bottom - b, fill);
            if (b > 0) {
                // Only the frame: the fill may be transparent.
                c.drawRect(r.left, r.top, r.right, r.top + b, line);
                c.drawRect(r.left, r.bottom - b, r.right, r.bottom, line);
                c.drawRect(r.left, r.top + b, r.left + b, r.bottom - b, line);
                c.drawRect(r.right - b, r.top + b, r.right, r.bottom - b, line);
            }
        }

        @Override public void setAlpha(int a) {}
        @Override public void setColorFilter(ColorFilter f) {}
        @Override public int getOpacity() { return PixelFormat.TRANSLUCENT; }
    }

    /**
     * Steel plate: shadow, border, background and rivets in the corners ({@code
     * Ui::plate}).
     */
    public static final class Plate extends Drawable {
        private final Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final int b, fill;
        private final boolean rivets;

        public Plate(Context c, int fill, boolean rivets) {
            this.b = Math.max(2, px(c, 3));
            this.fill = fill;
            this.rivets = rivets;
        }

        @Override
        public void draw(Canvas c) {
            Rect r = getBounds();
            int sh = Math.max(3, b * 3);
            p.setColor(Color.argb(90, 0, 0, 0));
            c.drawRect(r.left + sh, r.top + sh, r.right, r.bottom, p);
            p.setColor(BORDER);
            c.drawRect(r.left, r.top, r.right - sh, r.bottom - sh, p);
            p.setColor(fill);
            c.drawRect(r.left + b, r.top + b, r.right - sh - b, r.bottom - sh - b, p);
            if (!rivets) return;
            int rr = Math.max(2, b * 2), o = b + rr + Math.max(2, b);
            int right = r.right - sh, bottom = r.bottom - sh;
            int[][] at = {{r.left + o, r.top + o}, {right - o, r.top + o}, {r.left + o, bottom - o}, {right - o, bottom - o}};
            for (int[] q : at) rivet(c, p, q[0], q[1], rr);
        }

        @Override public void setAlpha(int a) {}
        @Override public void setColorFilter(ColorFilter f) {}
        @Override public int getOpacity() { return PixelFormat.TRANSLUCENT; }
    }

    /** Rivet of radius {@code r} ({@code Ui::rivet}). */
    static void rivet(Canvas c, Paint p, float x, float y, float r) {
        p.setColor(Color.argb(140, 0, 0, 0));
        c.drawCircle(x + 1, y + 1, r, p);
        p.setColor(Color.rgb(132, 122, 86));
        c.drawCircle(x, y, r, p);
        p.setColor(Color.rgb(206, 196, 150));
        c.drawCircle(x - r / 4f, y - r / 4f, Math.max(1f, r / 3f), p);
    }

    /**
     * Diagonal hazard strips, yellow and black; if {@code march}, they move
     * slowly as on the plate of the PC menu.
     */
    public static final class Hazard extends View {
        private final Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Path path = new Path();
        private final boolean march;
        private final float period;
        private String tag;
        private boolean blink;
        private final Paint tp = new Paint(Paint.ANTI_ALIAS_FLAG);

        public Hazard(Context c, float periodDp, boolean march) {
            super(c);
            this.march = march;
            this.period = px(c, periodDp);
            tp.setTypeface(bold);
            tp.setTextSize(px(c, 15));
        }

        /**
         * Label over the strips ("NEO GEO · MVS", "PAUSE"); {@code blink} makes
         * it pulse.
         */
        public void setTag(String t, boolean blink) {
            this.tag = t;
            this.blink = blink;
            invalidate();
        }

        @Override
        protected void onDraw(Canvas c) {
            int w = getWidth(), h = getHeight();
            c.drawColor(INK);
            p.setColor(ACCENT);
            float shift = march ? (float) (secs() * px(getContext(), 14) % (2 * period)) : 0;
            for (float x = -h - 2 * period + shift; x < w + h; x += 2 * period) {
                path.reset();
                path.moveTo(x, h);
                path.lineTo(x + period, h);
                path.lineTo(x + period + h, 0);
                path.lineTo(x + h, 0);
                path.close();
                c.drawPath(path, p);
            }
            if (tag != null) {
                float pad = px(getContext(), 10);
                Paint.FontMetrics fm = tp.getFontMetrics();
                float tw = tp.measureText(tag) + 2 * pad;
                float th = (fm.descent - fm.ascent) + px(getContext(), 6);
                float x0 = px(getContext(), 16), y0 = (h - th) / 2f;
                p.setColor(INK);
                c.drawRect(x0, y0, x0 + tw, y0 + th, p);
                float a = 1f;
                if (blink) a = 0.65f + 0.35f * (float) Math.abs(Math.cos(secs() * 4));
                tp.setColor(fade(ACCENT, a));
                c.drawText(tag, x0 + pad, y0 + px(getContext(), 3) - fm.ascent, tp);
            }
            if (march || blink) postInvalidateOnAnimation();
        }
    }

    /**
     * Side menu option: arrow and text; when selected, yellow bar with dark
     * letters and the pushing arrow (as on PC).
     */
    public static final class Entry extends View {
        private final Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint tp = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint cp = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Path arrow = new Path();
        private String label;
        private String chip;
        private boolean selected, locked;

        public Entry(Context c, String label) {
            super(c);
            this.label = label;
            tp.setTypeface(bold);
            tp.setTextSize(px(c, 24));
            tp.setLetterSpacing(0.04f);
            cp.setTypeface(bold);
            cp.setTextSize(px(c, 11));
            cp.setLetterSpacing(0.08f);
            setMinimumHeight(px(c, 46));
            setClickable(true);
            setFocusable(true);
        }

        public void setLabel(String l) {
            label = l;
            invalidate();
        }

        /** Dimmed, but tapping it still reports (to say what is missing). */
        public void setLocked(boolean l) {
            locked = l;
            setFocusable(!l);
            invalidate();
        }

        public boolean locked() {
            return locked;
        }

        /** Chip on the right ("COMING SOON"). */
        public void setChip(String c) {
            chip = c;
            invalidate();
        }

        @Override
        public void setSelected(boolean s) {
            selected = s;
            invalidate();
        }

        @Override
        public void setEnabled(boolean e) {
            super.setEnabled(e);
            invalidate();
        }

        @Override
        protected void onMeasure(int ws, int hs) {
            setMeasuredDimension(getDefaultSize(px(getContext(), 240), ws), getDefaultSize(px(getContext(), 46), hs));
        }

        @Override
        protected void drawableStateChanged() {
            super.drawableStateChanged();
            invalidate();
        }

        @Override
        protected void onDraw(Canvas c) {
            int w = getWidth(), h = getHeight();
            boolean on = isEnabled() && !locked;
            boolean bar = on && (selected || isPressed());
            float ah = px(getContext(), 16);
            if (bar) {
                p.setColor(ACCENT);
                c.drawRect(0, 0, w, h, p);
                // Continuous swing, without stops at the ends.
                float push = (float) (0.5 - 0.5 * Math.cos(secs() * 6)) * 4 * getResources().getDisplayMetrics().density;
                drawArrow(c, px(getContext(), 12) + push, (h - ah) / 2f, ah, INK);
                postInvalidateOnAnimation();
            } else if (on) {
                drawArrow(c, px(getContext(), 14), (h - ah / 2f) / 2f, ah / 2f, BORDER);
            }
            // The letters adjust to the height of the row.
            tp.setTextSize(Math.min(px(getContext(), 24), h * 0.62f));
            float x0 = px(getContext(), 38), room = w - x0 - px(getContext(), 6), tw = tp.measureText(label);
            if (tw > room) tp.setTextSize(tp.getTextSize() * room / tw);
            tp.setColor(bar ? INK : on ? TEXT : DISABLED);
            Paint.FontMetrics fm = tp.getFontMetrics();
            c.drawText(label, x0, (h - (fm.descent + fm.ascent)) / 2f, tp);
            if (chip != null) {
                Paint.FontMetrics cm = cp.getFontMetrics();
                float pad = px(getContext(), 6);
                float cw = cp.measureText(chip) + 2 * pad, ch = (cm.descent - cm.ascent) + px(getContext(), 5);
                float x1 = w - px(getContext(), 10), cx = x1 - cw, y0 = (h - ch) / 2f;
                p.setColor(DISABLED);
                p.setStyle(Paint.Style.STROKE);
                p.setStrokeWidth(Math.max(1, px(getContext(), 1.5f)));
                c.drawRect(new RectF(cx, y0, x1, y0 + ch), p);
                p.setStyle(Paint.Style.FILL);
                cp.setColor(DISABLED);
                c.drawText(chip, cx + pad, y0 + px(getContext(), 2.5f) - cm.ascent, cp);
            }
        }

        private void drawArrow(Canvas c, float x, float y, float h, int color) {
            arrow.reset();
            arrow.moveTo(x, y);
            arrow.lineTo(x + h * 0.6f, y + h / 2f);
            arrow.lineTo(x, y + h);
            arrow.close();
            p.setColor(color);
            c.drawPath(arrow, p);
        }
    }

    /** Title "METAL / SLUG" in stencil letters, as on PC. */
    public static LinearLayout title(Context c, float sp) {
        LinearLayout col = new LinearLayout(c);
        col.setOrientation(LinearLayout.VERTICAL);
        for (String w : new String[]{"METAL", "SLUG"}) col.addView(new Stencil(c, w, sp));
        return col;
    }

    /**
     * Text in stencil letters with the effect of the PC title ({@code
     * stencil_title}): offset red shadow, dark outline and sand-to-khaki fill
     * from top to bottom, in ten bands.
     */
    public static final class Stencil extends View {
        private final Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
        private String text;

        public Stencil(Context c, String text, float sp) {
            super(c);
            this.text = text;
            p.setTypeface(stencil);
            p.setTextSize(TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, sp, c.getResources().getDisplayMetrics()));
        }

        public void setText(String t) {
            text = t;
            requestLayout();
            invalidate();
        }

        private float off() {
            return Math.max(2f, p.getTextSize() / 16f);
        }

        private float outline() {
            return Math.max(1f, p.getTextSize() / 36f);
        }

        /** Width of the text (without shadow or outline). */
        public float textWidth() {
            return p.measureText(text);
        }

        @Override
        protected void onMeasure(int ws, int hs) {
            Paint.FontMetrics fm = p.getFontMetrics();
            int w = (int) Math.ceil(p.measureText(text) + off() + 2 * outline());
            int h = (int) Math.ceil(fm.descent - fm.ascent + off());
            setMeasuredDimension(resolveSize(w, ws), resolveSize(h, hs));
        }

        @Override
        protected void onDraw(Canvas c) {
            Paint.FontMetrics fm = p.getFontMetrics();
            float o = outline(), off = off();
            float x = o, base = -fm.ascent;
            // Centred if the view is wider than the text.
            float tw = p.measureText(text) + off + 2 * o;
            if (getWidth() > tw && (getLayoutParams() == null || getLayoutParams().width == ViewGroup.LayoutParams.MATCH_PARENT)) {
                x += (getWidth() - tw) / 2f;
            }
            draw(c, p, text, x, base, 1f);
        }

        /**
         * Draws {@code text} with the effect, with the baseline at {@code
         * base}.
         */
        static void draw(Canvas c, Paint p, String text, float x, float base, float alpha) {
            float size = p.getTextSize();
            float off = Math.max(2f, size / 16f), o = Math.max(1f, size / 36f);
            p.setColor(fade(RED, alpha));
            c.drawText(text, x + off, base + off, p);
            p.setColor(fade(INK, alpha));
            float[][] d = {{-o, 0}, {o, 0}, {0, -o}, {0, o}, {-o, -o}, {o, o}, {-o, o}, {o, -o}};
            for (float[] q : d) c.drawText(text, x + q[0], base + q[1], p);
            Paint.FontMetrics fm = p.getFontMetrics();
            float top = base + fm.ascent, bottom = base + fm.descent;
            float capTop = base - size * 0.72f;
            int n = 10;
            for (int i = 0; i < n; i++) {
                float t = i / (float) (n - 1);
                int col = Color.rgb(Math.round(250 + (200 - 250) * t), Math.round(242 + (172 - 242) * t), Math.round(214 + (112 - 214) * t));
                float y0 = i == 0 ? top : capTop + (base - capTop) * i / n;
                float y1 = i == n - 1 ? bottom : capTop + (base - capTop) * (i + 1) / n;
                c.save();
                c.clipRect(-10000, y0, 10000, Math.max(y0 + 1, y1));
                p.setColor(fade(col, alpha));
                c.drawText(text, x, base, p);
                c.restore();
            }
        }
    }
}
