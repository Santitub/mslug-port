package es.mslug.port;

/** Bits of a logical pad (the same as {@code mslug_core::Pad}). */
public final class Pad {
    public static final int UP = 1;
    public static final int DOWN = 1 << 1;
    public static final int LEFT = 1 << 2;
    public static final int RIGHT = 1 << 3;
    /** A fire, B jump, C grenade. */
    public static final int A = 1 << 4;
    public static final int B = 1 << 5;
    public static final int C = 1 << 6;
    public static final int D = 1 << 7;
    public static final int START = 1 << 8;
    public static final int SELECT = 1 << 9;
    public static final int COIN = 1 << 10;

    private Pad() {}
}
