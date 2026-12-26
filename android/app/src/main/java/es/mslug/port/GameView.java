package es.mslug.port;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapShader;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Rect;
import android.graphics.RuntimeShader;
import android.graphics.Shader;
import android.os.Build;
import android.view.SurfaceHolder;
import android.view.SurfaceView;

/**
 * Surface where the game's picture is painted, scaled without distortion and
 * with the chosen pixel aspect. With a filter, the game already delivers the
 * picture at the target size ({@link #targetWidth()}) and it is painted as is.
 */
public final class GameView extends SurfaceView implements SurfaceHolder.Callback {
    /** Aspect of the original pixel (6 MHz clock on a 4:3 screen). */
    public static final float PIXEL_ASPECT = 45f / 44f;
    /**
     * Maximum output lines per game line when filtering. The CPU filter costs
     * as much as its number of pixels: at screen height (1080) it is not in
     * time on a normal phone. With an integer multiple all the scan lines come
     * out equal, and the GPU scales the rest (smoothed).
     */
    private static final int MAX_FILTER_SCALE = 3;

    private volatile boolean ready;

    // --- Filter on the GPU (Android 13+) ---
    // The same computation as `post.rs` (Gaussian beam per line by brightness,
    // horizontal interpolation with the preset's sharpness, mask, glow,
    // curvature and vignette), done per screen pixel in a shader: only the
    // game's picture (304×224) is uploaded and the CPU stays free. On a Galaxy
    // A16 the CPU filter took ~10 ms per frame.
    /** Runtime shaders (AGSL) are available. */
    public static final boolean GPU_FILTER = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU;
    private static final String CRT_AGSL =
            "uniform shader image;\n"
            + "uniform float2 origin;\n"   // corner of the picture on the surface
            + "uniform float2 dsize;\n"    // size of the picture on the surface
            + "uniform float2 src;\n"      // size of the game
            + "uniform float vscale;\n"    // mask pixels per screen pixel
            + "uniform float4 p0;\n"       // lines, min. beam, max. beam, sharpness
            + "uniform float4 p1;\n"       // mask, strength, curvature, vignette
            + "uniform float4 p2;\n"       // glow, gain, mean of the mask
            + "uniform float4 p3;\n"       // bezel: on, brightness, reflection, glass
            + "uniform float2 cab;\n"      // bezel thickness and corner radius (fraction of the height)
            + "uniform shader glow;\n"     // brightness map (post::glow_argb), linear filtering
            + "uniform float2 gsize;\n"    // size of the brightness map
            + "float3 px(float x, float y) {\n"
            + "  return image.eval(float2(clamp(x, 0.0, src.x - 1.0) + 0.5, clamp(y, 0.0, src.y - 1.0) + 0.5)).rgb;\n"
            + "}\n"
            + "float3 beam(float3 a, float d) {\n"
            + "  float3 c = pow(a, float3(2.4));\n"
            + "  float3 w = p0.y + (p0.z - p0.y) * sqrt(c);\n"
            + "  float3 r = d / w;\n"
            + "  float3 g = exp(-0.5 * r * r);\n"
            + "  float nearLine = d < 0.5 ? 1.0 : 0.0;\n"
            + "  return c * (nearLine * (1.0 - p0.x) + g * p0.x + p2.x * (1.0 - d));\n"
            + "}\n"
            + "float vig(float t) {\n"
            + "  return p1.w > 0.0 ? pow(max(4.0 * t * (1.0 - t), 0.0), p1.w * 0.6) : 1.0;\n"
            + "}\n"
            // Barrel distortion (as in post.rs); outside [-1, 1] there is no
            // picture.
            + "float2 warp(float2 n) {\n"
            + "  if (p1.z <= 0.0) return n;\n"
            + "  float k = p1.z * 4.0;\n"
            + "  float s = 1.0 / (1.0 + k * 0.25);\n"
            + "  return float2(n.x * (1.0 + n.y * n.y * k * 0.5 + n.x * n.x * k * 0.25),\n"
            + "                n.y * (1.0 + n.x * n.x * k * 0.5 + n.y * n.y * k * 0.25)) * s;\n"
            + "}\n"
            // Tube at the game's point `n` (-1..1), linear.
            + "float3 crt(float2 n, float2 p, float2 q) {\n"
            + "  float fu = (n.x + 1.0) * 0.5 * src.x - 0.5;\n"
            + "  float x0 = floor(fu);\n"
            + "  float t = clamp((fu - x0 - 0.5) * p0.w + 0.5, 0.0, 1.0);\n"
            + "  float fv = (n.y + 1.0) * 0.5 * src.y - 0.5;\n"
            + "  float y0 = floor(fv);\n"
            + "  float d = fv - y0;\n"
            + "  float3 a = mix(px(x0, y0), px(x0 + 1.0, y0), t);\n"
            + "  float3 b = mix(px(x0, y0 + 1.0), px(x0 + 1.0, y0 + 1.0), t);\n"
            + "  float3 v = beam(a, d) + beam(b, 1.0 - d);\n"
            + "  float3 m = float3(1.0);\n"
            + "  if (p1.x > 0.0) {\n"
            + "    float2 mp = floor((p - origin) * vscale);\n"
            + "    float ix = mod(mp.x, 6.0);\n"
            + "    float row = mod(mp.y, 2.0);\n"
            + "    float ch = p1.x > 2.5 ? mod(ix + row * 2.0, 3.0) : mod(ix, 3.0);\n"
            + "    float lo = 1.0 - p1.y;\n"
            + "    m = float3(ch < 0.5 ? 1.0 : lo, (ch > 0.5 && ch < 1.5) ? 1.0 : lo, ch > 1.5 ? 1.0 : lo);\n"
            + "    if (p1.x > 1.5 && p1.x < 2.5 && row > 0.5 && ix < 3.0) m *= 1.0 - p1.y * 0.5;\n"
            + "  }\n"
            + "  return v * m / p2.z * p2.y * vig(q.x) * vig(q.y);\n"
            + "}\n"
            // Diffuse brightness at point `uv` (0..1) of the picture, linear.
            + "float3 glowAt(float2 uv) {\n"
            + "  float2 g = clamp(uv * gsize, float2(0.5), gsize - 0.5);\n"
            + "  return pow(glow.eval(g).rgb, float3(2.2));\n"
            + "}\n"
            // The game's picture at point `uv` (0..1), bilinear and linear.
            + "float3 linAt(float2 uv) {\n"
            + "  float2 f = uv * src - 0.5;\n"
            + "  float2 i = floor(f);\n"
            + "  float2 t = f - i;\n"
            + "  float3 a = mix(px(i.x, i.y), px(i.x + 1.0, i.y), t.x);\n"
            + "  float3 b = mix(px(i.x, i.y + 1.0), px(i.x + 1.0, i.y + 1.0), t.x);\n"
            + "  return pow(mix(a, b, t.y), float3(2.4));\n"
            + "}\n"
            + "float hash(float2 c) {\n"
            + "  return fract(sin(dot(c, float2(12.9898, 78.233))) * 43758.5453);\n"
            + "}\n"
            // Tube with a frame: the same computation as `cab_cell` in post.rs
            // (CAB_GAP, CAB_WALL, CAB_PLASTIC, CAB_LIGHT, CAB_EDGE and
            // CAB_SATURATION are written out here).
            + "float3 cabinet(float2 p, float2 q) {\n"
            + "  float unit = dsize.y;\n"
            + "  float bz = cab.x * unit;\n"
            + "  float rc = cab.y * unit;\n"
            + "  float2 h = dsize * 0.5;\n"
            + "  float2 d = p - origin - h;\n"
            + "  float2 b = max(h - bz, float2(1.0));\n"
            + "  float2 n = warp(d / b);\n"
            + "  float2 wp = n * b;\n"
            + "  float2 e = abs(wp) - b + rc;\n"
            + "  float outside = length(max(e, float2(0.0)));\n"
            + "  float sd = outside + min(max(e.x, e.y), 0.0) - rc;\n"
            + "  if (sd < 0.0) {\n"
            + "    n = clamp(n, -1.0, 1.0);\n"
            + "    float2 gp = d / b + float2(0.55, 0.65);\n"
            + "    float g = max(1.0 - length(gp) / 0.8, 0.0);\n"
            + "    float edge = smoothstep(0.0, 0.006 * unit, -sd);\n"
            + "    float3 c = crt(n, p, q) * edge;\n"
            + "    float l = dot(c, float3(0.2126, 0.7152, 0.0722));\n"
            + "    float3 v = max(mix(float3(l), c, 0.88), 0.0) + p3.w * 0.03 * g * g;\n"
            + "    if (p3.y > 0.0) v += p3.y * glowAt((n + 1.0) * 0.5);\n"
            + "    return v;\n"
            + "  }\n"
            + "  float2 sg = float2(wp.x < 0.0 ? -1.0 : 1.0, wp.y < 0.0 ? -1.0 : 1.0);\n"
            + "  float2 nn = (e.x > 0.0 && e.y > 0.0) ? e / outside * sg : (e.x > e.y ? float2(sg.x, 0.0) : float2(0.0, sg.y));\n"
            + "  float t = min(sd / bz, 1.0);\n"
            + "  float light = nn.y < -0.5 ? 0.55 : (nn.y > 0.5 ? 1.45 : 0.95);\n"
            + "  float level;\n"
            + "  if (t < 0.10) level = 0.003;\n"
            + "  else if (t < 0.78) level = 0.030 * light * (0.35 + 0.65 * (t - 0.10) / 0.68);\n"
            + "  else level = 0.030 * (1.0 + 1.2 * max(1.0 - (t - 0.78) / 0.05, 0.0));\n"
            + "  level *= 1.0 + 0.10 * (hash(floor((p - origin) * vscale)) - 0.5);\n"
            + "  float3 v = float3(level, level, level * 1.08);\n"
            // The inner walls reflect the picture like a mirror: sharp next to
            // the screen, blurred towards the front.
            + "  if (p3.z > 0.0 && t < 0.78) {\n"
            + "    float k = max((t - 0.10) / 0.68, 0.0);\n"
            + "    float side = nn.y < -0.5 ? 0.6 : (nn.y > 0.5 ? 1.0 : 0.85);\n"
            + "    float w = p3.z * side * (1.0 - 0.5 * k);\n"
            + "    float2 m = wp - 2.0 * nn * sd * 1.6;\n"
            + "    float2 uv = clamp((m / b + 1.0) * 0.5, 0.0, 1.0);\n"
            + "    float blur = min(0.8 + 0.2 * k * 1.5, 1.0);\n"
            + "    v += w * mix(linAt(uv), glowAt(uv), blur);\n"
            + "  }\n"
            + "  return v;\n"
            + "}\n"
            + "half4 main(float2 p) {\n"
            + "  float2 q = (p - origin) / dsize;\n"
            + "  float3 v;\n"
            + "  if (p3.x > 0.5) {\n"
            + "    v = cabinet(p, q);\n"
            + "  } else {\n"
            + "    float2 n = warp(q * 2.0 - 1.0);\n"
            + "    if (abs(n.x) > 1.0 || abs(n.y) > 1.0) return half4(0.0, 0.0, 0.0, 1.0);\n"
            + "    v = crt(n, p, q);\n"
            + "  }\n"
            + "  return half4(half3(pow(clamp(v, 0.0, 1.0), float3(1.0 / 2.2))), 1.0);\n"
            + "}\n";
    /** Preset of the GPU filter (0 = none); set by the game thread. */
    private volatile int gpuPreset, gpuQuality;
    private int shaderPreset = -1, shaderQuality = -1;
    /**
     * Brightness map of the tube with a frame (used by the medium and high
     * qualities).
     */
    private boolean needGlow;
    private int[] glowPx = new int[0];
    private Bitmap glowBitmap;
    private Object crt;          // RuntimeShader (as Object for API < 33)
    private Bitmap crtBitmap;
    private final Paint crtPaint = new Paint();

    /** Picks the preset for the GPU; false if this device cannot. */
    public boolean setGpuFilter(int preset, int quality) {
        if (!GPU_FILTER || preset != 0 && Native.postParams(preset) == null) {
            gpuPreset = 0;
            return false;
        }
        gpuQuality = quality;
        gpuPreset = preset;
        return true;
    }

    /** Paints {@code bitmap} with the filter's shader on {@code dst}. */
    @android.annotation.TargetApi(Build.VERSION_CODES.TIRAMISU)
    private void drawCrt(Canvas c, int preset, int quality, int[] pixels) {
        RuntimeShader rs = (RuntimeShader) crt;
        if (rs == null) {
            rs = new RuntimeShader(CRT_AGSL);
            crt = rs;
        }
        boolean newPreset = preset != shaderPreset;
        if (newPreset) {
            float[] p = Native.postParams(preset);
            if (p == null) return;
            shaderPreset = preset;
            rs.setFloatUniform("p0", p[0], p[1], p[2], p[3]);
            rs.setFloatUniform("p1", p[4], p[5], p[6], p[7]);
            rs.setFloatUniform("p2", p[8], p[9], p[10], 0f);
        }
        if (newPreset || quality != shaderQuality) {
            shaderQuality = quality;
            float[] k = Native.postCabinet(preset, quality);
            if (k == null) k = new float[6];
            rs.setFloatUniform("p3", k[0], k[1], k[2], k[3]);
            rs.setFloatUniform("cab", k[4], k[5]);
            needGlow = k[0] > 0.5f && (k[1] > 0f || k[2] > 0f);
            if (glowBitmap == null) {
                // The shader always needs the map, even if unused.
                setGlow(rs, Bitmap.createBitmap(1, 1, Bitmap.Config.ARGB_8888));
            }
        }
        if (needGlow) {
            int need = (bitmap.getWidth() + 3) / 4 * ((bitmap.getHeight() + 3) / 4);
            if (glowPx.length < need) glowPx = new int[need];
            int r = Native.glowMap(pixels, bitmap.getWidth(), bitmap.getHeight(), glowPx);
            int gw = r >>> 16, gh = r & 0xFFFF;
            if (r != 0) {
                if (glowBitmap.getWidth() != gw || glowBitmap.getHeight() != gh) {
                    setGlow(rs, Bitmap.createBitmap(gw, gh, Bitmap.Config.ARGB_8888));
                }
                glowBitmap.setPixels(glowPx, 0, gw, 0, 0, gw, gh);
            }
        }
        if (crtBitmap != bitmap) {
            crtBitmap = bitmap;
            BitmapShader bs = new BitmapShader(bitmap, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP);
            bs.setFilterMode(BitmapShader.FILTER_MODE_NEAREST);
            rs.setInputShader("image", bs);
            rs.setFloatUniform("src", bitmap.getWidth(), bitmap.getHeight());
        }
        rs.setFloatUniform("origin", dst.left, dst.top);
        rs.setFloatUniform("dsize", dst.width(), dst.height());
        // The mask has the size it would have in the CPU filter.
        rs.setFloatUniform("vscale", filterHeight(dst) / (float) dst.height());
        crtPaint.setShader(rs);
        c.drawRect(dst, crtPaint);
    }

    @android.annotation.TargetApi(Build.VERSION_CODES.TIRAMISU)
    private void setGlow(RuntimeShader rs, Bitmap b) {
        glowBitmap = b;
        BitmapShader bs = new BitmapShader(b, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP);
        bs.setFilterMode(BitmapShader.FILTER_MODE_LINEAR);
        rs.setInputShader("glow", bs);
        rs.setFloatUniform("gsize", b.getWidth(), b.getHeight());
    }
    private volatile float pixelAspect = 1f;
    private volatile int surfaceW, surfaceH;
    private Bitmap bitmap;
    private final Paint paint = new Paint();
    private final Rect dst = new Rect();

    public GameView(Context c) {
        super(c);
        getHolder().addCallback(this);
    }

    /** Smooth the game's picture on enlarging it (done by the GPU). */
    private volatile boolean smooth;

    public void setSmooth(boolean on) {
        smooth = on;
    }

    public void setPixelAspect(float a) {
        pixelAspect = a;
    }

    /** Frame of the bars for the current size (null = black) and its key. */
    private Bitmap bezel;
    private long bezelKey = -1;
    /**
     * Ambient light: the game itself reduced to a few cells, which looks
     * blurred when enlarged.
     */
    private static final int AMB_W = 20, AMB_H = 14;
    private final float[] amb = new float[AMB_W * AMB_H * 3];
    private final int[] ambPx = new int[AMB_W * AMB_H];
    private Bitmap ambBmp;
    private final Paint ambPaint = new Paint(Paint.FILTER_BITMAP_FLAG);

    /**
     * Prepares the bars' frame {@code style} if something has changed (from the
     * game thread: the drawings come from the ROM).
     */
    public void setBezel(long game, int style, int skin) {
        int w = surfaceW, h = surfaceH;
        if (w == 0) return;
        Rect r = new Rect();
        fit(w, h, r);
        long key = ((long) skin << 56) ^ ((long) style << 48) ^ ((long) w << 32) ^ ((long) h << 16) ^ r.width() * 31L ^ r.height();
        if (key == bezelKey) return;
        bezelKey = key;
        int[] px = Native.bezel(game, style, skin, w, h, r.left, r.top, r.width(), r.height());
        bezel = px == null ? null : Bitmap.createBitmap(px, w, h, Bitmap.Config.ARGB_8888);
        ambient = ambientNew = style == AMBIENT;
    }

    private static final int AMBIENT = 3;
    private boolean ambient, ambientNew;

    /** Mean colour of each cell, smoothed over time. */
    private void updateAmbient(int[] px, int w, int h) {
        // At once the first time.
        float rate = ambientNew ? 1f : 0.25f;
        ambientNew = false;
        for (int cy = 0, i = 0; cy < AMB_H; cy++) {
            int y0 = cy * h / AMB_H, y1 = (cy + 1) * h / AMB_H, sy = Math.max(1, (y1 - y0) / 6);
            for (int cx = 0; cx < AMB_W; cx++, i++) {
                int x0 = cx * w / AMB_W, x1 = (cx + 1) * w / AMB_W, sx = Math.max(1, (x1 - x0) / 6);
                int r = 0, g = 0, b = 0, n = 0;
                for (int y = y0; y < y1; y += sy) {
                    for (int x = x0; x < x1; x += sx, n++) {
                        int q = px[y * w + x];
                        r += q >> 16 & 255;
                        g += q >> 8 & 255;
                        b += q & 255;
                    }
                }
                int k = i * 3;
                amb[k] += ((float) r / n - amb[k]) * rate;
                amb[k + 1] += ((float) g / n - amb[k + 1]) * rate;
                amb[k + 2] += ((float) b / n - amb[k + 2]) * rate;
                // Darker than the game, so as not to distract.
                ambPx[i] = Color.rgb((int) (amb[k] * 0.47f), (int) (amb[k + 1] * 0.47f), (int) (amb[k + 2] * 0.47f));
            }
        }
        if (ambBmp == null) ambBmp = Bitmap.createBitmap(AMB_W, AMB_H, Bitmap.Config.ARGB_8888);
        ambBmp.setPixels(ambPx, 0, AMB_W, 0, 0, AMB_W, AMB_H);
    }

    /** Rectangle of the picture on the surface (undistorted, centred). */
    private void fit(int cw, int ch, Rect out) {
        float ar = Native.width() * pixelAspect / Native.height();
        int dw, dh;
        if (cw / (float) ch > ar) {
            dh = ch;
            dw = Math.round(ch * ar);
        } else {
            dw = cw;
            dh = Math.round(cw / ar);
        }
        out.set((cw - dw) / 2, (ch - dh) / 2, (cw - dw) / 2 + dw, (ch - dh) / 2 + dh);
    }

    /** Size to filter the picture to (0 if there is no surface yet). */
    public int targetWidth() {
        Rect r = new Rect();
        if (surfaceW == 0) return 0;
        fit(surfaceW, surfaceH, r);
        return Math.max(1, Math.round(r.width() * filterHeight(r) / (float) r.height()));
    }

    public int targetHeight() {
        Rect r = new Rect();
        if (surfaceW == 0) return 0;
        fit(surfaceW, surfaceH, r);
        return filterHeight(r);
    }

    /**
     * Filtered height: an integer multiple of the game's, no taller than the
     * screen.
     */
    private static int filterHeight(Rect r) {
        int k = Math.max(1, Math.min(MAX_FILTER_SCALE, r.height() / Native.height()));
        return k * Native.height();
    }

    // --- Presentation in a separate thread ---
    // lockHardwareCanvas waits for the screen to release a buffer (up to 20 ms
    // on some frames); done by the game thread, frames would be lost. Triple
    // buffer: the game leaves the frame in `pending` and goes on; the painting
    // thread always takes the last one (late ones are discarded).
    private final Object frameLock = new Object();
    private int[] pending, free;
    private int pendW, pendH;
    private Thread renderer;
    private boolean rendering;

    /**
     * From the game thread: hands over the frame and returns the array to write
     * the next one in (it may not have the requested size).
     */
    public int[] present(int[] pixels, int w, int h) {
        synchronized (frameLock) {
            int[] back = pending != null ? pending : free;
            if (pending == null) free = null;
            pending = pixels;
            pendW = w;
            pendH = h;
            if (renderer == null) {
                rendering = true;
                renderer = new Thread(this::renderLoop, "mslug-pintado");
                renderer.setPriority(Thread.MAX_PRIORITY);
                renderer.start();
            }
            frameLock.notify();
            return back != null && back.length == w * h ? back : new int[w * h];
        }
    }

    /** Stops the painting thread (on leaving the game). */
    public void stopRenderer() {
        Thread t;
        synchronized (frameLock) {
            rendering = false;
            frameLock.notify();
            t = renderer;
            renderer = null;
        }
        if (t != null) {
            try {
                t.join(500);
            } catch (InterruptedException ignored) {
            }
        }
    }

    private void renderLoop() {
        int[] cur = null;
        while (true) {
            int w, h;
            synchronized (frameLock) {
                while (rendering && pending == null) {
                    try {
                        frameLock.wait();
                    } catch (InterruptedException ignored) {
                    }
                }
                if (!rendering) return;
                if (cur != null) free = cur;
                cur = pending;
                pending = null;
                w = pendW;
                h = pendH;
            }
            paintFrame(cur, w, h);
        }
    }

    /** From the painting thread. */
    private void paintFrame(int[] pixels, int w, int h) {
        if (!ready) return;
        if (bitmap == null || bitmap.getWidth() != w || bitmap.getHeight() != h) {
            bitmap = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888);
        }
        bitmap.setPixels(pixels, 0, w, 0, 0, w, h);
        SurfaceHolder sh = getHolder();
        Canvas c;
        try {
            c = sh.lockHardwareCanvas();
        } catch (Exception e) {
            c = null;
        }
        if (c == null) return;
        try {
            fit(c.getWidth(), c.getHeight(), dst);
            c.drawColor(Color.BLACK);
            boolean bands = dst.width() < c.getWidth() || dst.height() < c.getHeight();
            if (ambient && bands) {
                updateAmbient(pixels, w, h);
                c.drawBitmap(ambBmp, null, new Rect(0, 0, c.getWidth(), c.getHeight()), ambPaint);
            }
            Bitmap b = bezel;
            if (b != null && b.getWidth() == c.getWidth() && b.getHeight() == c.getHeight()) c.drawBitmap(b, 0, 0, null);
            // The filtered picture is scaled smoothly; the game's, to sharp
            // pixels unless smoothing was chosen.
            int gp = gpuPreset;
            if (gp != 0 && bitmap.getHeight() == Native.height()) {
                drawCrt(c, gp, gpuQuality, pixels);
            } else {
                paint.setFilterBitmap(smooth || bitmap.getHeight() != Native.height());
                c.drawBitmap(bitmap, null, dst, paint);
            }
        } finally {
            try {
                sh.unlockCanvasAndPost(c);
            } catch (IllegalStateException ignored) {
                // The surface was destroyed while painting.
            }
        }
    }

    @Override
    public void surfaceCreated(SurfaceHolder h) {
        ready = true;
    }

    @Override
    public void surfaceChanged(SurfaceHolder h, int f, int w, int ht) {
        surfaceW = w;
        surfaceH = ht;
        ready = true;
    }

    @Override
    public void surfaceDestroyed(SurfaceHolder h) {
        ready = false;
    }
}
