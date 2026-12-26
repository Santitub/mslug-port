package es.mslug.port;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.RectF;
import android.view.MotionEvent;
import android.view.View;

/**
 * Screen to choose a soldier before an online game (like the PC one): it covers
 * the game, which does not start moving until both are ready. Two cards with
 * the soldiers, taken from the ROM, and the P1 and P2 tokens on each one's
 * choice. Tap a card to choose it and the button below to confirm; also with
 * the stick, A or START and B of the pad.
 */
final class PickView extends View {
    interface Listener {
        /** Choose {@code who} (-1 = the current one) and confirm or not. */
        void choose(int who, boolean ready);
    }

    private static final String[] NAMES = {"MARCO", "TARMA"};
    private static final int POSES = 4;
    /** Order and duration of the poses (like {@code skins::pose_at}). */
    private static final int[] CYCLE = {0, 1, 2, 3, 2, 1};
    private static final double POSE_SECS = 0.13;

    private final Listener listener;
    private final Bitmap[][] skins = new Bitmap[2][POSES];
    private final boolean sameChars;
    private final RectF[] cards = {new RectF(), new RectF()};
    private final RectF button = new RectF();
    private final Paint p = new Paint(Paint.ANTI_ALIAS_FLAG), img = new Paint(), tp = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final double t0 = Ui.secs();
    /** State ({@link Native#netPick}) and when the start began. */
    private int[] s = new int[9];
    private double bootAt;

    PickView(Context c, long game, int skin, boolean sameChars, Listener listener) {
        super(c);
        this.listener = listener;
        this.sameChars = sameChars;
        int w = Native.skinWidth();
        for (int who = 0; who < 2; who++) {
            for (int k = 0; k < POSES; k++) {
                int[] px = Native.skin(game, who, k, skin);
                if (px != null) skins[who][k] = Bitmap.createBitmap(px, w, px.length / w, Bitmap.Config.ARGB_8888);
            }
        }
        setClickable(true);
    }

    void update(int[] pick) {
        if (pick[0] != 0 && s[0] == 0) bootAt = Ui.secs();
        s = pick;
        invalidate();
    }

    private float dp(float v) {
        return v * getResources().getDisplayMetrics().density;
    }

    private boolean boot() {
        return s[0] != 0;
    }

    @Override
    public boolean onTouchEvent(MotionEvent e) {
        if (e.getActionMasked() != MotionEvent.ACTION_UP || boot()) return true;
        int me = s[1];
        boolean ready = s[4 + me] != 0;
        float x = e.getX(), y = e.getY();
        if (button.contains(x, y)) {
            listener.choose(-1, !ready);
        } else if (!ready) {
            for (int c = 0; c < 2; c++) if (cards[c].contains(x, y)) listener.choose(c, false);
        }
        return true;
    }

    /**
     * A line of text, shrunk if it does not fit in {@code room}, centred on
     * {@code cx}.
     */
    private void text(Canvas c, String t, android.graphics.Typeface f, float size, float cx, float top, float room, int color) {
        tp.setTypeface(f);
        tp.setTextSize(size);
        float w = tp.measureText(t);
        if (w > room) tp.setTextSize(size * room / w);
        tp.setColor(color);
        Paint.FontMetrics fm = tp.getFontMetrics();
        c.drawText(t, cx - tp.measureText(t) / 2, top + (size * 1.2f - (fm.descent - fm.ascent)) / 2 - fm.ascent, tp);
    }

    private void outline(Canvas c, RectF r, float w, int color) {
        p.setStyle(Paint.Style.STROKE);
        p.setStrokeWidth(w);
        p.setColor(color);
        c.drawRect(r.left + w / 2, r.top + w / 2, r.right - w / 2, r.bottom - w / 2, p);
        p.setStyle(Paint.Style.FILL);
    }

    private void fill(Canvas c, RectF r, int color) {
        p.setColor(color);
        c.drawRect(r, p);
    }

    @Override
    protected void onDraw(Canvas c) {
        double now = Ui.secs() - t0;
        float w = getWidth(), h = getHeight();
        // Unit: on a low phone everything shares the available height.
        float u = Math.min(h / 400f, w / 640f);
        c.drawColor(Color.rgb(14, 14, 10));
        int me = s[1];
        boolean boot = boot();
        text(c, boot ? L.t("¡A LA MISIÓN!", "MISSION START!") : L.t("ELIGE SOLDADO", "CHOOSE YOUR SOLDIER"),
                Ui.stencil(), 34 * u, w / 2, 14 * u, w - 120 * u, Ui.ACCENT);

        float top = 64 * u, foot = 66 * u, gap = 26 * u;
        float ch = h - top - foot - 10 * u;
        float cw = Math.min((w - 80 * u - gap) / 2, Math.min(260 * u, ch));
        float x0 = (w - 2 * cw - gap) / 2;
        for (int k = 0; k < 2; k++) {
            RectF r = cards[k];
            r.set(x0 + k * (cw + gap), top, x0 + k * (cw + gap) + cw, top + ch);
            // Before starting, each token goes on that player's choice; then,
            // on the final assignment.
            boolean[] on = new boolean[2];
            for (int q = 0; q < 2; q++) on[q] = s[(boot ? 6 : 2) + q] == k;
            boolean any = on[0] || on[1], mine = on[me];
            fill(c, r, mine ? Color.rgb(58, 50, 22) : Color.rgb(28, 30, 20));
            outline(c, r, Math.max(2, 3 * u), mine ? Ui.ACCENT : Ui.BORDER);
            float ns = 30 * u, ny = r.bottom - 10 * u - ns * 1.2f;
            text(c, NAMES[k], Ui.stencil(), ns, r.centerX(), ny, cw - 20 * u, any ? Ui.TEXT : Ui.HINT);

            // The soldier, with their feet on the ground and whole pixels.
            float chipH = 28 * u, at = r.top + 12 * u + chipH + 6 * u, floor = ny - 8 * u;
            int pose = any ? CYCLE[(int) (now / POSE_SECS) % CYCLE.length] : 0;
            Bitmap b = skins[k][pose];
            if (b != null) {
                int scale = (int) Math.max(1, Math.min((floor - at) / b.getHeight(), (cw - 24 * u) / b.getWidth()));
                float iw = b.getWidth() * scale, ih = b.getHeight() * scale, ix = Math.round(r.centerX() - iw / 2);
                p.setColor(Color.argb(90, 0, 0, 0));
                c.drawRect(ix, floor - scale, ix + iw, floor + scale, p);
                img.setAlpha(any ? 255 : 120);
                c.drawBitmap(b, null, new RectF(ix, floor - ih, ix + iw, floor), img);
            }

            // P1 / P2 tokens, with "READY" on confirming.
            int n = (on[0] ? 1 : 0) + (on[1] ? 1 : 0);
            float room = (cw - 24 * u - (n > 1 ? 8 * u : 0)) / Math.max(1, n), chipW = Math.min(room, 118 * u);
            float x = r.centerX() - (n * chipW + (n - 1) * 8 * u) / 2;
            for (int q = 0; q < 2; q++) {
                if (!on[q]) continue;
                boolean ok = boot || s[4 + q] != 0;
                RectF chip = new RectF(x, r.top + 12 * u, x + chipW, r.top + 12 * u + chipH);
                int col = q == me ? Ui.ACCENT : Ui.KHAKI;
                if (ok) fill(c, chip, col);
                else outline(c, chip, Math.max(1, 2 * u), Ui.fade(col, 0.6f + 0.4f * (float) Math.abs(Math.sin(now * 4))));
                text(c, "P" + (q + 1) + (ok ? L.t(" · LISTO", " · READY") : ""), Ui.bold(), 17 * u, chip.centerX(), chip.top + (chipH - 20.4f * u) / 2, chipW - 10 * u, ok ? Ui.INK : col);
                x += chipW + 8 * u;
            }
        }

        // Footer: the button and what happens now, or how the start is going.
        float fy = top + ch + 10 * u;
        if (boot) {
            float done = Math.min(s[8] / 100f, (float) ((Ui.secs() - bootAt) / 1.6));
            RectF bar = new RectF(x0, fy + 12 * u, w - x0, fy + 24 * u);
            fill(c, bar, Ui.INK);
            c.save();
            c.clipRect(bar.left, bar.top, bar.left + bar.width() * Math.max(0, done), bar.bottom);
            c.drawColor(Ui.ACCENT);
            p.setColor(Ui.INK);
            p.setStrokeWidth(6 * u);
            float step = 20 * u, sh = (float) (now * 60 * u % step);
            for (float x = bar.left - 2 * step + sh; x < bar.right + step; x += step) c.drawLine(x, bar.bottom + 4 * u, x + 20 * u, bar.top - 4 * u, p);
            c.restore();
            outline(c, bar, Math.max(1, 2 * u), Ui.BORDER);
        } else {
            boolean ready = s[4 + me] != 0;
            String b = ready ? L.t("CAMBIAR", "CHANGE") : L.t("LISTO", "READY");
            float bw = 150 * u, bh = 46 * u;
            button.set(w - x0 - bw, fy, w - x0, fy + bh);
            fill(c, button, ready ? Ui.ROW : Ui.ACCENT);
            outline(c, button, Math.max(1, 2 * u), ready ? Ui.BORDER : Ui.INK);
            text(c, b, Ui.bold(), 22 * u, button.centerX(), fy + (bh - 26.4f * u) / 2, bw - 16 * u, ready ? Ui.TEXT : Ui.INK);
            String t;
            if (ready) t = L.t("Esperando a P", "Waiting for P") + (2 - me) + "…";
            else if (!sameChars && s[2] == s[3] && me == 1)
                t = L.t("P1 también quiere a ", "P1 wants ") + NAMES[s[3]] + L.t(": si confirma, te toca ", " too: if they confirm, you get ") + NAMES[s[7]];
            else t = L.t("Toca un soldado para elegirlo", "Tap a soldier to choose");
            float room = button.left - x0 - 14 * u;
            text(c, t, Ui.bold(), 18 * u, x0 + room / 2, fy + (bh - 21.6f * u) / 2, room, Ui.TEXT);
        }
        postInvalidateOnAnimation();
    }
}
