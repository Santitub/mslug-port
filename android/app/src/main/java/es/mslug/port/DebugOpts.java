package es.mslug.port;

import android.content.Context;

/**
 * What is chosen in the {@code DEBUG} tab of the settings, which only the debug
 * app has ({@code ./build.sh android --debug-menu}). Not saved: the app
 * always opens in the normal state. Changed by the interface and read by the
 * game thread.
 */
final class DebugOpts {
    static final boolean ON = BuildConfig.DEBUG_MENU;

    /** Boot mode; applies to the next power-on (or RESTART). */
    static volatile int boot;
    /** Speed of time: index of {@link #speeds()}. */
    static volatile int speed = 3;
    static final int NORMAL = 3;
    static volatile boolean panel = true;
    static volatile int what, place;
    /** Record the games from power-on. */
    static volatile boolean record;

    private DebugOpts() {}

    static String[] names(int kind) {
        return Native.debugNames(kind).split("\n");
    }

    /** {frames, refreshes} of each speed. */
    static int[][] speeds() {
        String[] n = names(3);
        int[][] out = new int[n.length][];
        for (int i = 0; i < n.length; i++) {
            String[] f = n[i].split(" ");
            out[i] = new int[]{Integer.parseInt(f[0]), Integer.parseInt(f[1])};
        }
        return out;
    }

    static String speedName(int i) {
        return names(3)[i].split(" ")[2];
    }

    /**
     * The machine of {@code game} has just been turned on: saved scores or
     * recording. A recorded game starts with nothing saved, so that it repeats
     * exactly.
     */
    static void poweredOn(Context c, long game) {
        if (ON && record) Takes.start(c, game, "partida");
        else if (!ON || Native.bootKeeps(boot)) Native.scoresOpen(game, GameActivity.scoresFile(c).getAbsolutePath());
    }

    /** Restarts the machine with the chosen boot mode. */
    static boolean reset(Context c, long game) {
        if (!ON) return Native.reset(game);
        Native.scoresClose(game);
        Takes.finish(c, game);
        Native.setBoot(boot);
        if (!Native.reset(game)) return false;
        poweredOn(c, game);
        return true;
    }
}
