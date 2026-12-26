package es.mslug.port;

import android.annotation.TargetApi;
import android.content.Context;
import android.media.AudioAttributes;
import android.media.AudioFormat;
import android.media.AudioTrack;
import android.os.Build;
import android.os.PerformanceHintManager;
import android.os.Process;
import android.util.Log;

/**
 * Game thread: runs a frame every 1/59.19 s with the inputs of {@link Inputs},
 * paints on the {@link GameView} and sends the sound to an {@link AudioTrack}.
 * All the native calls of the game are made from here.
 */
public final class GameLoop extends Thread {
    /**
     * Source of both players' pads for each frame (online, only the first
     * counts: the local one).
     */
    public interface Inputs {
        void pads(int frame, int[] out);
    }

    public interface Listener {
        /** The port stopped in a routine (should not happen). */
        void onHalted(int address);

        /**
         * Online: the state changed (waiting for the other one,
         * desynchronised).
         */
        default void onNetStatus(boolean waiting, boolean desync) {}

        /**
         * Online: how the character selection is going ({@link Native#netPick};
         * null = over).
         */
        default void onNetPick(int[] pick) {}

        /**
         * Data panel of the debug app ({@link Native#debugPanel}; null = remove
         * it).
         */
        default void onDebugPanel(String lines) {}

        /**
         * Online: the game ended (the other one left or the connection
         * dropped).
         */
        default void onNetEnded(String message) {}
    }

    private static final String TAG = "mslug";
    /** 59,185606 Hz (MVS). */
    private static final long FRAME_NS = 16_896_247L;

    private final long game;
    private final GameView view;
    private final Inputs inputs;
    private final Listener listener;
    private final boolean sound;
    private volatile boolean running = true;
    private volatile boolean paused;
    private volatile boolean resetRequested;
    /** Chosen picture filter (index of the presets of {@code mslug_core::post}). */
    private volatile int filter;
    /** Quality of the tube with a frame (index of {@code Quality::ALL}). */
    private volatile int quality;
    private volatile int bezel;
    private volatile int skin;
    private volatile boolean dirty;
    /** Volume (0-1) requested by the interface. */
    private volatile float gain = 1f;
    /** CPU speed: set when the game starts. */
    private final int cpuSpeed;
    /** Online game (0 = offline) and local pad released (menu open). */
    private final long net;
    private volatile boolean neutral;

    public GameLoop(long game, GameView view, Inputs inputs, boolean sound, Prefs prefs, Listener listener) {
        this(game, 0, view, inputs, sound, prefs, listener);
    }

    /**
     * With {@code net} != 0 the game is online: it never stops (the other one
     * goes on), the settings are the room's and the frames follow the pace of
     * both inputs.
     */
    public GameLoop(long game, long net, GameView view, Inputs inputs, boolean sound, Prefs prefs, Listener listener) {
        super("mslug-game");
        this.game = game;
        this.net = net;
        this.view = view;
        this.inputs = inputs;
        this.sound = sound;
        this.listener = listener;
        this.filter = prefs.filter();
        this.quality = prefs.quality();
        this.bezel = prefs.bezel();
        this.skin = prefs.skin();
        this.gain = prefs.gain();
        this.cpuSpeed = prefs.fluid() ? FLUID_CPU : 1;
    }

    /** CPU speed in smooth mode (as on PC). */
    public static final int FLUID_CPU = 2;

    public void setGain(float g) {
        gain = g;
    }

    /**
     * Selection state already reported and the screen's request (soldier,
     * ready); applied by the game thread.
     */
    private int[] lastPick = {};
    private volatile int[] choice;

    /**
     * Online: picks a soldier (0 Marco, 1 Tarma, -1 = the current one) and
     * confirms, or not.
     */
    public void choose(int character, boolean ready) {
        choice = new int[]{character, ready ? 1 : 0};
    }

    /** Frame of the black bars (index of {@code mslug_core::bezel::Bezel::ALL}). */
    public void setBezel(int b) {
        bezel = b;
        redraw();
    }

    /**
     * Look of the soldiers on the bars (index of {@code
     * mslug_core::skins::Style::ALL}).
     */
    public void setSkin(int k) {
        skin = k;
        redraw();
    }

    /** Repaints the frame, even if the game is paused (the picture changed). */
    public void redraw() {
        dirty = true;
        synchronized (this) {
            notifyAll();
        }
    }

    public void setPaused(boolean p) {
        if (net != 0) {
            // Online it does not stop: the local pad is released.
            neutral = p;
            return;
        }
        paused = p;
        synchronized (this) {
            notifyAll();
        }
    }

    public boolean isPaused() {
        return paused;
    }

    // --- Debugging (DebugOpts): offline ---

    /**
     * Time stopped with the game in view, single frames requested and something
     * to force.
     */
    private volatile boolean frozen;
    private final java.util.concurrent.atomic.AtomicInteger steps = new java.util.concurrent.atomic.AtomicInteger();
    private volatile boolean forceRequested;
    private int[][] speeds;
    /** Refreshes accumulated in slow motion. */
    private int slow;
    private String forced;
    private int forcedUntil;
    /**
     * Panel: refreshes until the next reading, and what has happened since the
     * last one.
     */
    private int panelLeft, panelFrames, panelRefreshes, panelLast = -1;
    private long panelEmu, panelSince;
    private boolean panelShown;

    public boolean isFrozen() {
        return frozen;
    }

    public void setFrozen(boolean f) {
        frozen = f;
    }

    /** Stops time and advances one frame. */
    public void stepFrame() {
        frozen = true;
        steps.incrementAndGet();
    }

    /** Forces what is chosen in {@link DebugOpts}. */
    public void requestForce() {
        forceRequested = true;
    }

    /** Frames due on this refresh. */
    private int due() {
        if (steps.get() > 0) {
            steps.decrementAndGet();
            return 1;
        }
        if (frozen) return 0;
        if (speeds == null) speeds = DebugOpts.speeds();
        int[] s = speeds[DebugOpts.speed];
        slow += s[0];
        int n = slow / s[1];
        slow %= s[1];
        return n;
    }

    /** Asks for the panel every half second; when stopped, on a change of frame. */
    private void debugPanel(int frames, long emuNs) {
        int f = Native.frameCount(game);
        if (Native.forceRefused()) {
            forced = L.t("No se ha podido forzar: hace falta un jugador en una misión", "Could not force it: a player in a mission is needed");
            forcedUntil = f + 180;
        }
        panelFrames += frames;
        panelRefreshes++;
        panelEmu += emuNs;
        if (!DebugOpts.panel) {
            if (panelShown) listener.onDebugPanel(null);
            panelShown = false;
            panelLeft = 0;
            return;
        }
        if (--panelLeft > 0 && !(frozen && f != panelLast)) return;
        long now = System.nanoTime();
        double fps = panelFrames * 1e9 / Math.max(1, now - panelSince);
        listener.onDebugPanel(Native.debugPanel(game, fps, panelEmu / 1e6 / panelRefreshes, DebugOpts.speed, frozen, f < forcedUntil ? forced : null));
        panelShown = true;
        panelLast = f;
        panelLeft = 30;
        panelFrames = panelRefreshes = 0;
        panelEmu = 0;
        panelSince = now;
    }

    public void requestReset() {
        resetRequested = true;
    }

    public void setFilter(int f, int q) {
        filter = f;
        quality = q;
        redraw();
    }

    public void quit() {
        running = false;
        setPaused(false);
    }

    @Override
    public void run() {
        int[] pads = new int[2];
        int[] lastPads = new int[2];
        short[] audio = new short[8192];
        AudioTrack track = null;
        if (sound) {
            int rate = Native.sampleRate();
            int min = AudioTrack.getMinBufferSize(rate, AudioFormat.CHANNEL_OUT_STEREO, AudioFormat.ENCODING_PCM_16BIT);
            track = new AudioTrack.Builder()
                    .setAudioAttributes(new AudioAttributes.Builder()
                            .setUsage(AudioAttributes.USAGE_GAME)
                            .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build())
                    .setAudioFormat(new AudioFormat.Builder()
                            .setSampleRate(rate)
                            .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                            .setChannelMask(AudioFormat.CHANNEL_OUT_STEREO).build())
                    .setBufferSizeInBytes(Math.max(min, rate / 8 * 4))
                    .setTransferMode(AudioTrack.MODE_STREAM)
                    .setPerformanceMode(AudioTrack.PERFORMANCE_MODE_LOW_LATENCY)
                    .build();
            track.play();
        }
        pixels = new int[w * h];
        float curGain = -1f;
        // Online, the speed is the room's.
        if (net == 0) Native.setCpuSpeed(game, cpuSpeed);
        boolean haltShown = false;
        // Display priority: otherwise the scheduler leaves it on the slow cores
        // at low load.
        try {
            Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_DISPLAY);
        } catch (RuntimeException ignored) {
        }
        Object hint = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S ? openHint(view.getContext()) : null;
        next = System.nanoTime();
        while (running) {
            long workStart = System.nanoTime();
            if (paused) {
                if (track != null) track.pause();
                saveScores();
                synchronized (this) {
                    while (paused && running) {
                        if (dirty) {
                            dirty = false;
                            draw();
                        }
                        try {
                            wait();
                        } catch (InterruptedException ignored) {
                        }
                    }
                }
                if (track != null) {
                    track.flush();
                    track.play();
                }
                next = System.nanoTime();
                continue;
            }
            if (net != 0) {
                // Online there is no restart.
                resetRequested = false;
            }
            if (track != null && gain != curGain) {
                curGain = gain;
                track.setVolume(curGain);
            }
            if (resetRequested) {
                resetRequested = false;
                if (!DebugOpts.reset(view.getContext(), game)) Log.e(TAG, "reinicio: " + Native.lastError());
                haltShown = false;
            }
            boolean debug = DebugOpts.ON && net == 0;
            int due = debug ? due() : 1;
            if (debug && forceRequested) {
                forceRequested = false;
                // The high scores from before count; later ones do not.
                Native.scoresClose(game);
                Native.force(game, DebugOpts.what, DebugOpts.place);
                forced = L.t("Forzado: ", "Forced: ") + DebugOpts.names(1)[DebugOpts.what];
                forcedUntil = Native.frameCount(game) + 180;
            }
            if (due == 0) {
                debugPanel(0, 0);
                pace();
                continue;
            }
            inputs.pads(Native.frameCount(game), pads);
            if (BuildConfig.DEBUG && (pads[0] != lastPads[0] || pads[1] != lastPads[1])) {
                Log.d(TAG, "frame " + Native.frameCount(game) + " mandos " + Integer.toHexString(pads[0]) + " " + Integer.toHexString(pads[1]));
                lastPads[0] = pads[0];
                lastPads[1] = pads[1];
            }
            int halt = -1;
            if (net != 0) {
                int[] c = choice;
                if (c != null) {
                    choice = null;
                    Native.netChoose(net, c[0], c[1] != 0);
                }
                int r = Native.netStep(game, net, neutral ? 0 : pads[0]);
                // Before playing, the soldier selection covers the game:
                // reported when something changes (null = already playing).
                boolean picking = (r >> 12 & 3) != 2;
                int[] pick = picking ? Native.netPick(net) : null;
                if (!java.util.Arrays.equals(pick, lastPick)) {
                    lastPick = pick;
                    listener.onNetPick(pick);
                }
                int stepped = r & 0xFF;
                long now = System.nanoTime();
                if (picking || stepped > 0) lastStep = now;
                boolean waiting = now - lastStep > 300_000_000L;
                boolean desync = (r & (1 << 9)) != 0;
                if (waiting != netWaiting || desync != netDesync) {
                    netWaiting = waiting;
                    netDesync = desync;
                    listener.onNetStatus(waiting, desync);
                }
                if ((r & (1 << 8)) != 0) {
                    listener.onNetEnded((r & (1 << 10)) != 0 ? otherName() + L.t(" ha salido de la partida.", " has left the match.")
                            : L.t("Se ha cortado la conexión con ", "The connection was lost with ") + otherName() + ".");
                    break;
                }
                if (stepped == 0) {
                    if (picking) {
                        pace();
                    } else {
                        // The other one's input is missing: checked often, so
                        // as not to lose a whole frame for a packet that comes
                        // slightly late, and the pace goes on from there.
                        try {
                            Thread.sleep(1);
                        } catch (InterruptedException ignored) {
                        }
                        next = System.nanoTime();
                    }
                    continue;
                }
            } else {
                long ts = System.nanoTime();
                halt = Native.step(game, pads[0], pads[1]);
                for (int i = 1; i < due && running; i++) {
                    inputs.pads(Native.frameCount(game), pads);
                    halt = Native.step(game, pads[0], pads[1]);
                }
                if (debug) debugPanel(due, System.nanoTime() - ts);
                if (BuildConfig.DEBUG) {
                    long d = System.nanoTime() - ts;
                    tStep += d;
                    tStepMax = Math.max(tStepMax, d);
                }
            }
            if (halt >= 0 && !haltShown) {
                haltShown = true;
                Log.e(TAG, String.format("port stopped at $%06X", halt));
                listener.onHalted(halt);
            }
            draw();
            if (Native.frameCount(game) % 120 == 0) saveScores();
            int n = Native.audio(game, audio);
            if (debug && (DebugOpts.speed != DebugOpts.NORMAL || frozen)) {
                // Off its pace the sound would come out in pieces.
                while (n > 0) n = Native.audio(game, audio);
            }
            if (track != null && n > 0) {
                track.write(audio, 0, n, AudioTrack.WRITE_NON_BLOCKING);
            }
            if (hint != null) reportHint(hint, System.nanoTime() - workStart);
            pace();
        }
        view.stopRenderer();
        if (hint != null) closeHint(hint);
        saveScores();
        if (track != null) {
            track.stop();
            track.release();
        }
    }

    /** Picture, active filter and size it is prepared for. */
    private int w = Native.width(), h = Native.height();
    private int[] pixels;
    private int curFilter = -1, curQuality = -1, curW = -1, curH = -1;
    private long tFrame, tPresent, tStep, tStepMax, tDrawMax, tGapMax, tLast, tFrameMax, tPresentMax;
    private int tLate;
    private int tCount;

    /** Paints the current frame with the chosen filter and frame. */
    private void draw() {
        int f = filter, q = quality, tw = view.targetWidth(), th = view.targetHeight();
        if (f != curFilter || q != curQuality || tw != curW || th != curH) {
            curFilter = f;
            view.setSmooth(f == Prefs.F_SMOOTH);
            curQuality = q;
            curW = tw;
            curH = th;
            if (view.setGpuFilter(f, q)) {
                // The GPU filters on painting: the game's picture is handed
                // over as is.
                Native.setPost(game, 0, 0, 0, 0);
                w = Native.width();
                h = Native.height();
            } else if (f != 0 && tw > 0 && Native.setPost(game, f, q, tw, th)) {
                w = tw;
                h = th;
            } else {
                Native.setPost(game, 0, 0, 0, 0);
                w = Native.width();
                h = Native.height();
            }
            if (pixels.length != w * h) pixels = new int[w * h];
        }
        long t0 = System.nanoTime();
        Native.frame(game, pixels);
        long t1 = System.nanoTime();
        view.setBezel(game, bezel, skin);
        pixels = view.present(pixels, w, h);
        if (BuildConfig.DEBUG) {
            long t2 = System.nanoTime();
            tFrame += t1 - t0;
            tDrawMax = Math.max(tDrawMax, t2 - t0);
            tFrameMax = Math.max(tFrameMax, t1 - t0);
            tPresentMax = Math.max(tPresentMax, t2 - t1);
            if (tLast != 0) {
                long gap = t2 - tLast;
                tGapMax = Math.max(tGapMax, gap);
                if (gap > FRAME_NS * 3 / 2) tLate++;
            }
            tLast = t2;
            tPresent += t2 - t1;
            if (++tCount == 300) {
                Log.d(TAG, String.format("picture %.1f ms, present %.1f ms (%dx%d); game %.1f ms (max %.1f), picture max %.1f, present max %.1f, gap max %.1f ms, %d late",
                        tFrame / 300e6, tPresent / 300e6, w, h, tStep / 300e6, tStepMax / 1e6, tFrameMax / 1e6, tPresentMax / 1e6, tGapMax / 1e6, tLate));
                tFrame = tPresent = tStep = tStepMax = tDrawMax = tGapMax = tFrameMax = tPresentMax = 0;
                tCount = tLate = 0;
            }
        }
    }

    /** Saves the high scores if they have changed (online they are not saved). */
    private void saveScores() {
        if (net == 0) Native.scoresSave(game);
    }

    /** The other player: P1 or P2. */
    private String otherName() {
        int[] info = Native.netPick(net);
        return info != null && info[1] == 1 ? "P1" : "P2";
    }

    private long next;
    /** Online: when the last frame was run. */
    private long lastStep;
    private boolean netWaiting, netDesync;

    /** Waits for the next frame (1/59.19 s). */
    // --- Performance hint (Android 12+) ---
    // With little work per frame the phone lowers the CPU clock, and a game
    // step that takes 3-4 ms on a fast core goes up to 7-8 ms, with peaks that
    // eat the frame. Told the target (one frame) and how long each one takes,
    // the system keeps the clock needed. (The target is shorter than the frame
    // to leave a margin.)

    @TargetApi(Build.VERSION_CODES.S)
    private static Object openHint(Context ctx) {
        try {
            PerformanceHintManager pm = ctx.getSystemService(PerformanceHintManager.class);
            if (pm == null) return null;
            // Target of a third of a frame: the system only raises the clock if
            // the work exceeds the target, and this leaves a margin for the
            // peaks.
            return pm.createHintSession(new int[]{Process.myTid()}, FRAME_NS / 3);
        } catch (RuntimeException e) {
            return null;
        }
    }

    @TargetApi(Build.VERSION_CODES.S)
    private static void reportHint(Object hint, long ns) {
        try {
            ((PerformanceHintManager.Session) hint).reportActualWorkDuration(Math.max(1, ns));
        } catch (RuntimeException ignored) {
        }
    }

    @TargetApi(Build.VERSION_CODES.S)
    private static void closeHint(Object hint) {
        ((PerformanceHintManager.Session) hint).close();
    }

    private void pace() {
        next += FRAME_NS;
        long now = System.nanoTime();
        long wait = next - now;
        if (wait > 0) {
            try {
                Thread.sleep(wait / 1_000_000, (int) (wait % 1_000_000));
            } catch (InterruptedException ignored) {
            }
        } else if (wait < -5 * FRAME_NS) {
            // Far behind (the system stopped the app): do not rush to catch up.
            next = now;
        }
    }
}
