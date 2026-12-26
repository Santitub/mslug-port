package es.mslug.port;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Rect;
import android.os.Handler;
import android.os.Looper;
import android.text.Layout;
import android.text.StaticLayout;
import android.text.TextPaint;
import android.view.View;

import java.io.File;
import java.util.ArrayList;
import java.util.List;

/**
 * Preview of the picture filters, as on PC: a clip of the demo's "HOW TO PLAY"
 * recorded once from the user's ROM ({@code files/tutorial.clip}) and played in
 * a loop with the chosen filter. Prepared in another thread and shared within
 * the app.
 */
public final class Preview {
    public static final int NO_ROM = 0, RECORDING = 1, READY = 2, FAILED = 3;

    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static final List<Runnable> listeners = new ArrayList<>();
    private static String key = "";
    private static int state = NO_ROM;
    private static long handle;
    private static File rom, bios, clip;
    private static int generation;

    private Preview() {}

    /**
     * Fingerprint of a file: path, size and date (if it changes, it is recorded
     * again).
     */
    private static String stamp(File f) {
        if (f == null) return "";
        return f.getAbsolutePath() + "|" + f.length() + "|" + f.lastModified() / 1000;
    }

    /** Files the preview comes from (call on changing the ROM or the BIOS). */
    public static synchronized void configure(Context c, File romFile, File biosFile) {
        String k = stamp(romFile) + "#" + stamp(biosFile);
        if (k.equals(key) && (state != NO_ROM || romFile == null)) return;
        key = k;
        generation++;
        if (handle != 0) {
            Native.previewFree(handle);
            handle = 0;
        }
        rom = romFile;
        bios = biosFile;
        clip = new File(c.getFilesDir(), "tutorial.clip");
        if (rom == null) {
            setState(NO_ROM);
            return;
        }
        long h = Native.previewOpen(clip.getAbsolutePath(), key);
        if (h != 0) {
            handle = h;
            setState(READY);
            return;
        }
        setState(RECORDING);
        final int gen = generation;
        final String k2 = key;
        final String r = rom.getAbsolutePath(), b = bios == null ? null : bios.getAbsolutePath(), out = clip.getAbsolutePath();
        Thread t = new Thread(() -> {
            boolean ok = Native.previewRecord(r, b, out, k2);
            long nh = ok ? Native.previewOpen(out, k2) : 0;
            MAIN.post(() -> {
                synchronized (Preview.class) {
                    if (gen != generation) {
                        if (nh != 0) Native.previewFree(nh);
                        return;
                    }
                    handle = nh;
                    setState(nh != 0 ? READY : FAILED);
                }
            });
        }, "mslug-preview");
        t.setPriority(Thread.MIN_PRIORITY);
        t.start();
    }

    private static void setState(int s) {
        state = s;
        for (Runnable l : new ArrayList<>(listeners)) l.run();
    }

    public static synchronized int state() {
        return state;
    }

    static synchronized long handle() {
        return handle;
    }

    public static void listen(Runnable r) {
        listeners.add(r);
    }

    public static void unlisten(Runnable r) {
        listeners.remove(r);
    }

    /**
     * The video: the clip with the filter and aspect of the settings, with a
     * frame and the footer "PREVIEW · FILTER".
     */
    public static final class VideoView extends View {
        private final Paint p = new Paint();
        private final TextPaint tp = new TextPaint(Paint.ANTI_ALIAS_FLAG);
        private final Rect dst = new Rect();
        private final Runnable onChange = this::invalidate;
        private int filter, quality;
        private boolean aspect;
        private String filterName = "";
        private int[] buf = new int[0];
        private Bitmap bmp;
        private long shown;

        public VideoView(Context c) {
            super(c);
            tp.setTypeface(Ui.bold());
            p.setFilterBitmap(false);
        }

        public void set(int filter, int quality, String name, boolean originalAspect) {
            this.filter = filter;
            this.quality = quality;
            this.filterName = name;
            this.aspect = originalAspect;
            requestLayout();
            invalidate();
        }

        private float px(float dp) {
            return dp * getResources().getDisplayMetrics().density;
        }

        @Override
        protected void onAttachedToWindow() {
            super.onAttachedToWindow();
            listen(onChange);
            shown = android.os.SystemClock.uptimeMillis();
        }

        @Override
        protected void onDetachedFromWindow() {
            unlisten(onChange);
            super.onDetachedFromWindow();
        }

        private int videoH(int w) {
            float a = aspect ? GameView.PIXEL_ASPECT : 1f;
            return Math.round(w * Native.previewHeight() / (Native.previewWidth() * a));
        }

        @Override
        protected void onMeasure(int ws, int hs) {
            // On low screens the video is smaller so that the explanation below
            // fits without scrolling.
            int w = Math.min(MeasureSpec.getSize(ws), Math.round(px(Ui.low(getContext()) ? 230 : 400)));
            if (MeasureSpec.getMode(ws) == MeasureSpec.UNSPECIFIED) w = Math.round(px(320));
            int h = videoH(w) + Math.round(px(30));
            setMeasuredDimension(w, resolveSize(h, hs));
        }

        @Override
        protected void onDraw(Canvas c) {
            int w = getWidth();
            float b = Math.max(1, px(2));
            int vh = videoH(w - Math.round(2 * b));
            dst.set(Math.round(b), Math.round(b), Math.round(w - b), Math.round(b) + vh);
            p.setColor(Color.rgb(8, 9, 6));
            c.drawRect(0, 0, w, dst.bottom + b, p);
            long h = handle();
            float e = Math.min(1f, (android.os.SystemClock.uptimeMillis() - shown) / 300f);
            if (h != 0) {
                int ow = dst.width(), oh = dst.height();
                int need = Math.max(ow * oh, Native.previewWidth() * Native.previewHeight());
                if (buf.length < need) buf = new int[need];
                int r = Native.previewFrame(h, filter, quality, ow, oh, buf);
                int bw = r == 1 ? ow : Native.previewWidth(), bh = r == 1 ? oh : Native.previewHeight();
                if (r >= 0) {
                    if (bmp == null || bmp.getWidth() != bw || bmp.getHeight() != bh) {
                        bmp = Bitmap.createBitmap(bw, bh, Bitmap.Config.ARGB_8888);
                    }
                    bmp.setPixels(buf, 0, bw, 0, 0, bw, bh);
                    p.setFilterBitmap(filter == Prefs.F_SMOOTH);
                    c.drawBitmap(bmp, null, dst, p);
                }
                // On appearing, the picture fades in from black.
                if (e < 1f) {
                    p.setColor(Color.argb(Math.round((1 - e) * 255), 8, 9, 6));
                    c.drawRect(dst, p);
                }
                postInvalidateOnAnimation();
            } else {
                String msg;
                switch (state()) {
                    case RECORDING: msg = L.t("Preparando la vista previa…", "Preparing the preview…"); break;
                    case FAILED: msg = L.t("No se ha podido preparar la vista previa con esta ROM.", "The preview could not be prepared with this ROM."); break;
                    default: msg = L.t("Carga la ROM para ver aquí cómo queda cada filtro.", "Load the ROM to see here how each filter looks."); break;
                }
                tp.setTypeface(Ui.regular());
                tp.setTextSize(px(15));
                float pulse = state() == RECORDING ? 0.55f + 0.45f * (float) Math.abs(Math.cos(Ui.secs() * 3)) : 1f;
                tp.setColor(Ui.fade(Ui.HINT, pulse));
                StaticLayout sl = StaticLayout.Builder.obtain(msg, 0, msg.length(), tp, Math.max(10, dst.width() - Math.round(px(30))))
                        .setAlignment(Layout.Alignment.ALIGN_CENTER).build();
                c.save();
                c.translate(dst.left + px(15), dst.top + (dst.height() - sl.getHeight()) / 2f);
                sl.draw(c);
                c.restore();
                if (state() == RECORDING) postInvalidateOnAnimation();
            }
            // Frame and footer.
            p.setColor(Ui.BORDER);
            c.drawRect(0, 0, w, b, p);
            c.drawRect(0, dst.bottom, w, dst.bottom + b, p);
            c.drawRect(0, 0, b, dst.bottom + b, p);
            c.drawRect(w - b, 0, w, dst.bottom + b, p);
            tp.setTypeface(Ui.bold());
            tp.setTextSize(px(13));
            tp.setLetterSpacing(0.06f);
            tp.setColor(Ui.HINT);
            String cap = L.t("VISTA PREVIA · ", "PREVIEW · ") + filterName.toUpperCase();
            // If it does not fit the width, it is shrunk.
            float tw = tp.measureText(cap);
            if (tw > w) tp.setTextSize(tp.getTextSize() * w / tw);
            c.drawText(cap, 0, dst.bottom + b + px(8) - tp.ascent(), tp);
            tp.setLetterSpacing(0f);
        }
    }
}
