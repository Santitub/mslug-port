package es.mslug.port;

/**
 * Functions of the native library (crate {@code mslug-android}). Each game is
 * an opaque pointer; all the calls of a game are made from the same thread (the
 * game's).
 */
public final class Native {
    static {
        System.loadLibrary("mslug");
    }

    private Native() {}

    /**
     * Loads the ROM and prepares the game; 0 on failure (see {@link
     * #lastError}). {@code biosPath} = zip with the Neo Geo BIOSes, or null if
     * they are inside the ROM.
     */
    public static native long create(String romPath, String biosPath, boolean audio);
    public static native String lastError();
    public static native void destroy(long game);

    public static native int width();
    public static native int height();
    public static native int sampleRate();

    /**
     * Cheats: lives 0 = BIOS; difficulty 0 = BIOS, otherwise 1..8; flags (see
     * {@link Prefs}); weapon 0 = pistol, 1 S, 2 F, 3 R, 4 H.
     */
    public static native void setTweaks(int lives, int difficulty, int flags, int weapon);

    /**
     * Runs a frame with both players' pads ({@link Pad}). Returns -1 or the
     * address where it stopped.
     */
    public static native int step(long game, int pad1, int pad2);
    /**
     * Picture filter and size of its output; true if it filters (then {@link
     * #frame} gives w×h).
     */
    public static native boolean setPost(long h, int preset, int quality, int w, int ht);

    /** Preset parameters for the GPU shader (null = no filter). */
    public static native float[] postParams(int preset);

    /**
     * Parameters of the frame of the tube with a frame for the shader (6
     * values).
     */
    public static native float[] postCabinet(int preset, int quality);

    /**
     * Brightness map of the tube with a frame; returns {@code width << 16 |
     * height} (0 on failure).
     */
    public static native int glowMap(int[] src, int w, int h, int[] out);

    /** Visible picture (ARGB, width()×height()) or filtered. */
    public static native void frame(long game, int[] out);
    /** Pending sound (interleaved stereo); returns the samples copied. */
    public static native int audio(long game, short[] out);
    public static native boolean reset(long game);
    /**
     * BIOS country: 0 Japan, 1 USA, 2 Europe (before the first frame; not used
     * online).
     */
    public static native void setRegion(long game, int region);
    /** CPU speed: 1 = accurate (the arcade's), 2 = smooth. */
    public static native void setCpuSpeed(long game, int n);
    public static native int frameCount(long game);
    /** Digest of the state (online multiplayer: detecting mismatches). */
    public static native long stateHash(long game);

    // --- Preview of the filters (menu) ---

    /** Records the preview clip in {@code out} (slow: call from another thread). */
    public static native boolean previewRecord(String romPath, String biosPath, String out, String key);
    /**
     * Opens the clip if it is that of the files with fingerprint {@code key}; 0
     * otherwise.
     */
    public static native long previewOpen(String path, String key);
    public static native void previewFree(long h);
    public static native int previewWidth();
    public static native int previewHeight();
    /**
     * Current picture of the clip with filter {@code preset}: 1 = filtered to
     * {@code w}×{@code h}; 0 = unfiltered, at previewWidth()×previewHeight();
     * -1 = error.
     */
    public static native int previewFrame(long h, int preset, int quality, int w, int ht, int[] out);

    /** Language of the texts given by the library. */
    public static native void setLang(boolean english);

    // --- Puntuaciones ---

    /**
     * The game saves the scores in {@code path} and starts with those in it
     * (before the first frame).
     */
    public static native void scoresOpen(long game, String path);
    /** Saves the scores if they have changed. */
    public static native void scoresSave(long game);
    /**
     * Table: "rank\tpoints\tname" per line. May be slow (reads the ROM): call
     * from another thread.
     */
    public static native String scoresTable(String path, String romPath, String biosPath);

    /** Saves the scores and stops tracking them in this game. */
    public static native void scoresClose(long game);

    // --- Recording the game (the pads, not video) ---

    /**
     * Records the game just turned on in a new file {@code base-NNNN.txt} of
     * {@code dir}.
     */
    public static native boolean recordStart(long game, String dir, String base);
    /**
     * Ends the recording: 1 saved, 0 there was none, -1 failed ({@link
     * #lastError}).
     */
    public static native int recordStop(long game);

    // --- Debugging ({@link DebugOpts}) ---

    /**
     * Boot mode of the next machine: call before each power-on (0 = the normal
     * one).
     */
    public static native void setBoot(int i);
    /** Whether high scores, settings and card are saved with that boot mode. */
    public static native boolean bootKeeps(int i);
    /**
     * Names, one per line: 0 boot modes, 1 things to force, 2 places, 3 speeds
     * ("frames refreshes name").
     */
    public static native String debugNames(int kind);
    public static native boolean forcePlaced(int what);
    public static native void force(long game, int what, int place);
    /** Whether something forced was discarded (there was no game). */
    public static native boolean forceRefused();
    /** Data panel: "tone\ttext" per line (0 normal, 1 title, 2 good, 3 dim). */
    public static native String debugPanel(long game, double fps, double emuMs, int speed, boolean paused, String forced);

    // --- Graphics of the ROM for the interface ---

    /**
     * Soldier (0 Marco, 1 Tarma) in pose 0-3 with look {@code style}: ARGB,
     * skinWidth() wide, or null.
     */
    public static native int[] skin(long game, int who, int pose, int style);
    public static native int skinWidth();
    /**
     * Frame of the bars (w×h, ARGB) with the game at x, y, gw, gh; null if not
     * due.
     */
    public static native int[] bezel(long game, int style, int skin, int w, int h, int x, int y, int gw, int gh);

    // --- Online multiplayer (beta). Room settings as int[]:
    // {lives, difficulty, flags, weapon, smooth (0/1), delay, region (0 BIOS, 1
    // Japan, 2 USA, 3 Europe)}. ---

    /**
     * Digest of the BIOS and the ROM (what must match the other one); 0 on
     * failure. Slow.
     */
    public static native long romFingerprint(String romPath, String biosPath);
    /** Text of a rejection (code 1 to 4). */
    public static native String rejectText(int code);
    /** Settings as "label\tvalue" per line. */
    public static native String describeSettings(int[] settings);
    /** IP of this device on the local network ("" if unknown). */
    public static native String localIp();

    public static native long browseOpen();
    /** Rooms: one per line, "name\tip:port\tproblem\t6 settings". */
    public static native String browsePoll(long h, long rom);
    public static native void browseFree(long h);

    /** Opens a room; 0 on failure (see {@link #lastError}). */
    public static native long hostOpen(String name, int[] settings, long rom);
    /** The game when someone joins, or 0. */
    public static native long hostPoll(long h);
    public static native String hostLastReject(long h);
    public static native void hostFree(long h);

    /** Starts joining a room (connects: call from another thread); 0 on failure. */
    public static native long joinStart(String addr, long rom);
    /** 0 = esperando, 1 = dentro ({@link #joinTake}), -1 = no ({@link #joinError}). */
    public static native int joinPoll(long h);
    public static native long joinTake(long h);
    public static native String joinError(long h);
    public static native void joinFree(long h);

    /** {settings..., player (0/1)} of the online game. */
    public static native int[] netInfo(long net);
    public static native String netOther(long net);
    /** Prepares the game with the room's settings; 0 on failure. */
    public static native int netStart(long game, long net);
    /**
     * An online refresh: frames run (bits 0-7), bit 8 over, bit 9
     * desynchronised, bit 10 the other one left, bits 12-13 the phase (0
     * choosing a soldier, 1 starting, 2 playing).
     */
    public static native int netStep(long game, long net, int pad);
    /** Leaves the game (tells the other one) and frees it. */
    public static native void netLeave(long net);

    /**
     * Soldier selection: {phase, player of this device (0/1), chosen by P1, by
     * P2, P1 ready, P2 ready, who P1 plays as, P2, start (0-100)} (0 Marco, 1
     * Tarma). Only from the game thread.
     */
    public static native int[] netPick(long net);
    /**
     * Picks a soldier and confirms or goes back to choosing. Only from the game
     * thread.
     */
    public static native void netChoose(long net, int character, boolean ready);
}
