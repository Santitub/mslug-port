package es.mslug.port;

import android.util.SparseIntArray;
import android.view.InputDevice;
import android.view.KeyEvent;
import android.view.MotionEvent;

/**
 * Combines the inputs of all the pads into the two players.
 *
 * <ul> <li>Touch controls: always player 1.</li> <li>Gamepads and keyboard: in
 * single-player mode, all to player 1; in the mode for two on the same device,
 * the first pad is player 1 and the second player 2. The order is the pad
 * number given by Android (by connection order); those without a number
 * (keyboards) go by order of use.</li> </ul>
 *
 * Online there is another source ({@link GameLoop.Inputs}) that combines the
 * local player from here with the remote one arriving through the lockstep
 * ({@code mslug_core::netplay}).
 */
public final class InputRouter implements GameLoop.Inputs {
    /** State of each device: buttons and axes separately. */
    private final SparseIntArray keys = new SparseIntArray();
    private final SparseIntArray axes = new SparseIntArray();
    /** Device → player (by order of use). */
    private final SparseIntArray slots = new SparseIntArray();
    /**
     * Presses the game has not seen yet: a key pressed and released between two
     * frames counts on the next one.
     */
    private final SparseIntArray latched = new SparseIntArray();
    private int touch;
    private int touchLatched;
    /** Buttons that are not among the touch ones (the D of the debug bar). */
    private int extra;
    /** Bits seen on the previous frame and frames left for each held bit. */
    private final int[] prev = new int[2];
    private final int[][] hold = new int[2][16];
    /** Minimum frames of a press. */
    private static final int MIN_FRAMES = 3;
    /**
     * Coins: each press is a pulse of COIN_ON frames and COIN_OFF released, and
     * those that arrive earlier wait their turn. The BIOS only counts another
     * coin if the slot has been free for two frames (example {@code coin_taps}
     * of mslug-core), so lengthening the press would merge quick taps into one.
     */
    private static final int COIN_ON = 6;
    private static final int COIN_OFF = 6;
    private static final int COIN_QUEUE = 9;
    private final int[] coins = new int[2];
    private final int[] coinLeft = new int[2];
    private int lastFrame = -1;
    private final boolean twoPlayers;

    public InputRouter(boolean twoPlayers) {
        this.twoPlayers = twoPlayers;
    }

    private void insertCoin(int player) {
        coins[player] = Math.min(coins[player] + 1, COIN_QUEUE);
    }

    public synchronized void setTouch(int pad) {
        if ((pad & ~touch & Pad.COIN) != 0) insertCoin(0);
        touch = pad;
        touchLatched |= pad;
    }

    public synchronized void setExtra(int pad) {
        extra = pad;
        touchLatched |= pad;
    }

    private int slot(int device) {
        int i = slots.indexOfKey(device);
        if (i >= 0) return slots.valueAt(i);
        int s = 0;
        if (twoPlayers) {
            InputDevice d = InputDevice.getDevice(device);
            int n = d != null ? d.getControllerNumber() : 0;
            // Pad 1 → player 1, pad 2 → player 2; without a number, the first
            // free one by order of use.
            s = n > 0 ? Math.min(n - 1, 1) : (slots.indexOfValue(0) < 0 ? 0 : 1);
        }
        slots.put(device, s);
        return s;
    }

    /** Pad button or key → bit of {@link Pad}; 0 if not one of the game's. */
    static int keyBit(int code) {
        switch (code) {
            case KeyEvent.KEYCODE_DPAD_UP: case KeyEvent.KEYCODE_W: return Pad.UP;
            case KeyEvent.KEYCODE_DPAD_DOWN: case KeyEvent.KEYCODE_S: return Pad.DOWN;
            case KeyEvent.KEYCODE_DPAD_LEFT: case KeyEvent.KEYCODE_A: return Pad.LEFT;
            case KeyEvent.KEYCODE_DPAD_RIGHT: case KeyEvent.KEYCODE_D: return Pad.RIGHT;
            // Fire: X (left) or R1; jump: A (bottom); grenade: B or L1.
            case KeyEvent.KEYCODE_BUTTON_X: case KeyEvent.KEYCODE_BUTTON_R1: case KeyEvent.KEYCODE_J: case KeyEvent.KEYCODE_Z: return Pad.A;
            case KeyEvent.KEYCODE_BUTTON_A: case KeyEvent.KEYCODE_K: case KeyEvent.KEYCODE_X: return Pad.B;
            case KeyEvent.KEYCODE_BUTTON_B: case KeyEvent.KEYCODE_BUTTON_L1: case KeyEvent.KEYCODE_L: case KeyEvent.KEYCODE_C: return Pad.C;
            case KeyEvent.KEYCODE_BUTTON_Y: case KeyEvent.KEYCODE_V: return Pad.D;
            case KeyEvent.KEYCODE_BUTTON_START: case KeyEvent.KEYCODE_ENTER: case KeyEvent.KEYCODE_1: return Pad.START;
            case KeyEvent.KEYCODE_BUTTON_SELECT: case KeyEvent.KEYCODE_5: return Pad.COIN;
            default: return 0;
        }
    }

    /** Handles a key; true if it was one of the game's. */
    public synchronized boolean onKey(KeyEvent e) {
        int bit = keyBit(e.getKeyCode());
        if (bit == 0) return false;
        int dev = e.getDeviceId();
        slot(dev);
        int v = keys.get(dev);
        if (e.getAction() == KeyEvent.ACTION_DOWN) {
            if (bit == Pad.COIN && e.getRepeatCount() == 0) insertCoin(slot(dev));
            v |= bit;
            latched.put(dev, latched.get(dev) | bit);
        }
        else if (e.getAction() == KeyEvent.ACTION_UP) v &= ~bit;
        keys.put(dev, v);
        return true;
    }

    /** Analogue stick and d-pad (HAT) of a pad. */
    public synchronized boolean onMotion(MotionEvent e) {
        int src = e.getSource();
        if ((src & InputDevice.SOURCE_JOYSTICK) != InputDevice.SOURCE_JOYSTICK
                && (src & InputDevice.SOURCE_GAMEPAD) != InputDevice.SOURCE_GAMEPAD) return false;
        if (e.getAction() != MotionEvent.ACTION_MOVE) return false;
        float x = e.getAxisValue(MotionEvent.AXIS_X), y = e.getAxisValue(MotionEvent.AXIS_Y);
        float hx = e.getAxisValue(MotionEvent.AXIS_HAT_X), hy = e.getAxisValue(MotionEvent.AXIS_HAT_Y);
        int v = 0;
        if (x < -0.5f || hx < -0.5f) v |= Pad.LEFT;
        if (x > 0.5f || hx > 0.5f) v |= Pad.RIGHT;
        if (y < -0.5f || hy < -0.5f) v |= Pad.UP;
        if (y > 0.5f || hy > 0.5f) v |= Pad.DOWN;
        int dev = e.getDeviceId();
        int prev = axes.get(dev);
        if (v != 0 || prev != 0) slot(dev);
        axes.put(dev, v);
        return true;
    }

    /** Releases everything (on losing the focus). */
    public synchronized void clear() {
        keys.clear();
        axes.clear();
        latched.clear();
        java.util.Arrays.fill(coins, 0);
        touch = 0;
        extra = 0;
        touchLatched = 0;
    }

    /** How many gamepads have been used. */
    public synchronized int devices() {
        return slots.size();
    }

    @Override
    public synchronized void pads(int frame, int[] out) {
        out[0] = touch | extra | touchLatched;
        out[1] = 0;
        touchLatched = 0;
        for (int i = 0; i < slots.size(); i++) {
            int dev = slots.keyAt(i);
            out[slots.valueAt(i)] |= keys.get(dev) | axes.get(dev) | latched.get(dev);
        }
        latched.clear();
        // Minimum duration of each new press.
        for (int p = 0; p < 2; p++) {
            int raw = out[p];
            int fresh = raw & ~prev[p];
            prev[p] = raw;
            for (int bit = 0; bit < 16; bit++) {
                int m = 1 << bit;
                if ((fresh & m) != 0) hold[p][bit] = MIN_FRAMES;
                if (hold[p][bit] > 0) {
                    hold[p][bit]--;
                    out[p] |= m;
                }
            }
            // The pulse advances with the game's frames (online the same one
            // may be asked for several times).
            if (frame != lastFrame) {
                if (coinLeft[p] > 0) coinLeft[p]--;
                if (coinLeft[p] == 0 && coins[p] > 0) {
                    coins[p]--;
                    coinLeft[p] = COIN_ON + COIN_OFF;
                }
            }
            out[p] &= ~Pad.COIN;
            if (coinLeft[p] > COIN_OFF) out[p] |= Pad.COIN;
        }
        lastFrame = frame;
    }
}
