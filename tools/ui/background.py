#!/usr/bin/env python3
"""Background of the start screen of mslug-sdl (original pixel art).

Desert at sunset: dithered sky, striped sun, mesas, dunes with battle smoke and,
in the foreground, the silhouette of a tank, palm trees and a wire fence.
Everything is drawn here (no assets from the game).

    python3 tools/ui/background.py crates/mslug-sdl/assets/background.png
"""
import math
import random
import sys

from PIL import Image

W, H = 384, 216
HORIZON = 150
BAYER = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]]

SKY = [
    (22, 18, 40), (34, 24, 56), (56, 32, 72), (88, 42, 80), (128, 56, 82),
    (172, 76, 74), (208, 104, 64), (234, 146, 70), (248, 192, 104),
]
SUN_TOP, SUN_BOT = (255, 240, 170), (252, 156, 72)
MESA, MESA_LIT = (104, 52, 76), (140, 70, 80)
DUNE = [(150, 78, 58), (122, 60, 54), (92, 44, 48)]
DUNE_LIT = [(206, 122, 72), (176, 98, 64), (140, 76, 58)]
SMOKE = (84, 60, 82)
DARK, RIM = (30, 18, 26), (196, 104, 70)

img = Image.new("RGB", (W, H))
px = img.load()
rng = random.Random(1996)


def put(x, y, c):
    if 0 <= x < W and 0 <= y < H:
        px[x, y] = c


def mix(a, b, t):
    return tuple(int(a[i] + (b[i] - a[i]) * t) for i in range(3))


def band(colors, t, x, y):
    """Colour of a banded gradient with ordered dithering (t in 0..1)."""
    f = t * (len(colors) - 1)
    i = min(int(f), len(colors) - 2)
    return colors[i + 1] if (f - i) * 16 > BAYER[y % 4][x % 4] + 0.5 else colors[i]


# Sky.
for y in range(H):
    for x in range(W):
        px[x, y] = band(SKY, min(y / HORIZON, 1.0) ** 1.15, x, y)

# Stars at the top.
for _ in range(60):
    x, y = rng.randrange(W), rng.randrange(40)
    put(x, y, (200, 180, 200) if rng.random() < 0.3 else (120, 96, 140))

# Striped sun (the stripes let the sky show).
cx, cy, r = 292, 112, 42
for y in range(cy - r, cy + r + 1):
    d = y - cy
    if d > 0:
        k = d // 8
        if (d % 8) < min(1 + k, 5):
            continue
    half = int(math.sqrt(max(r * r - d * d, 0)))
    c = mix(SUN_TOP, SUN_BOT, (d + r) / (2 * r))
    for x in range(cx - half, cx + half + 1):
        put(x, y, c)
# Halo.
for y in range(cy - r - 10, cy + r + 10):
    for x in range(cx - r - 10, cx + r + 10):
        dd = math.hypot(x - cx, y - cy)
        if r < dd < r + 8 and BAYER[y % 4][x % 4] < (r + 8 - dd) * 1.2:
            put(x, y, mix(px[x, y], SUN_TOP, 0.25))


# Elongated clouds (flattened ellipses), lit from below.
def cloud(x0, y0, length, thick, dark=(132, 62, 92), lit=(238, 146, 100)):
    mask = set()
    x = x0
    while x < x0 + length:
        rx = rng.randint(6, 14)
        ry = max(1, int(thick * rng.uniform(0.6, 1.0) * math.sin(math.pi * (x - x0) / length) + 1))
        for yy in range(-ry, 1):
            half = int(rx * math.sqrt(max(1 - (yy / (ry + 0.5)) ** 2, 0)))
            for xx in range(x - half, x + half + 1):
                mask.add((xx, y0 + yy))
        x += rx
    for (xx, yy) in mask:
        below = (xx, yy + 1) not in mask
        above = (xx, yy - 1) not in mask
        put(xx, yy, lit if below else mix(dark, lit, 0.25) if above else dark)


for x0, y0, l, t in [(10, 36, 130, 5), (96, 54, 80, 3), (200, 72, 170, 4), (240, 96, 70, 2), (0, 84, 60, 3), (300, 42, 84, 4)]:
    cloud(x0, y0, l, t)

# Birds.
for x, y in [(150, 46), (160, 42), (171, 49), (60, 62)]:
    for dx, dy in [(-2, -1), (-1, 0), (0, 0), (1, 0), (2, -1)]:
        put(x + dx, y + dy, (40, 24, 46))


# Far mesas (profile of straight stretches, flat top).
def ridge(points, base, color, lit):
    for (xa, ya), (xb, yb) in zip(points, points[1:]):
        for x in range(xa, xb):
            t = (x - xa) / max(xb - xa, 1)
            top = int(ya + (yb - ya) * t)
            for y in range(top, base):
                put(x, y, color)
            if yb > ya and x % 1 == 0:
                put(x, top, lit)


ridge([(0, 120), (30, 120), (38, 132), (70, 134), (78, 118), (128, 118), (136, 140), (186, 142),
       (192, 128), (214, 128), (220, 146), (250, 148), (258, 136), (270, 136), (276, 150),
       (330, 150), (338, 126), (384, 126)], 170, MESA, MESA_LIT)
# Ruined watchtower on a mesa.
for y in range(98, 118):
    for x in range(102, 108):
        if not (y < 102 and x in (103, 106)):
            put(x, y, MESA)
for x in range(99, 111):
    put(x, 100, MESA)


# Battle smoke: puffs that grow as they rise and drift with the wind.
def smoke(x0, y0, height):
    puffs = []
    for i in range(0, height, 5):
        t = i / height
        puffs.append((x0 + int(t * t * 26), y0 - i, 3 + int(t * 9)))
    for k, (cx_, cy_, rr) in enumerate(puffs):
        for y in range(cy_ - rr, cy_ + rr + 1):
            for x in range(cx_ - rr, cx_ + rr + 1):
                d = math.hypot(x - cx_, y - cy_)
                if d > rr:
                    continue
                t = k / len(puffs)
                # More transparent at the top (dithering).
                if BAYER[y % 4][x % 4] >= 16 * (1 - t * 0.75):
                    continue
                lit = (x - cx_) > rr * 0.3 and (y - cy_) < 0
                put(x, y, mix(SMOKE, (150, 92, 96), 0.5) if lit else SMOKE)


smoke(170, 152, 60)
smoke(238, 154, 44)


# Dunes (three layers).
def dune(level, base, amp, freq, phase, color, lit):
    for x in range(W):
        top = int(base + amp * math.sin(x * freq + phase) + amp * 0.4 * math.sin(x * freq * 2.3 + phase * 2))
        for y in range(top, H):
            put(x, y, color)
        put(x, top, lit)
        if math.cos(x * freq + phase) < 0:
            put(x, top + 1, lit)


dune(0, 160, 5, 0.020, 0.5, DUNE[0], DUNE_LIT[0])
dune(1, 174, 6, 0.016, 2.0, DUNE[1], DUNE_LIT[1])
dune(2, 190, 5, 0.022, 4.0, DUNE[2], DUNE_LIT[2])

# Foreground: dark ground.
ground = [int(200 + 3 * math.sin(x * 0.05) + 2 * math.sin(x * 0.13)) for x in range(W)]
for x in range(W):
    for y in range(ground[x], H):
        put(x, y, DARK)
    put(x, ground[x], (66, 34, 40))


def fill(points, color=DARK):
    """Filled polygon (even-odd) by rows."""
    ys = [p[1] for p in points]
    for y in range(min(ys), max(ys) + 1):
        xs = []
        for (xa, ya), (xb, yb) in zip(points, points[1:] + points[:1]):
            if (ya <= y < yb) or (yb <= y < ya):
                xs.append(xa + (y - ya) * (xb - xa) / (yb - ya))
        xs.sort()
        for a, b in zip(xs[::2], xs[1::2]):
            for x in range(int(round(a)), int(round(b)) + 1):
                put(x, y, color)


def line(x0, y0, x1, y1, color=DARK, thick=1):
    n = max(abs(x1 - x0), abs(y1 - y0), 1)
    for i in range(n + 1):
        x = round(x0 + (x1 - x0) * i / n)
        y = round(y0 + (y1 - y0) * i / n)
        for t in range(thick):
            put(x, y + t, color)


# Tank (facing left), silhouette with sunlight behind.
tx, ty = 236, 202
fill([(tx, ty), (tx + 4, ty - 10), (tx + 86, ty - 10), (tx + 92, ty), (tx + 84, ty + 4), (tx + 8, ty + 4)])
fill([(tx + 6, ty - 10), (tx + 12, ty - 18), (tx + 82, ty - 18), (tx + 88, ty - 10)])
fill([(tx + 30, ty - 18), (tx + 34, ty - 28), (tx + 64, ty - 29), (tx + 70, ty - 18)])
line(tx + 34, ty - 24, tx - 8, ty - 31, thick=3)
fill([(tx - 12, ty - 33), (tx - 4, ty - 33), (tx - 4, ty - 28), (tx - 12, ty - 28)])
line(tx + 62, ty - 29, tx + 70, ty - 44)
line(tx + 52, ty - 29, tx + 52, ty - 33, thick=1)
fill([(tx + 46, ty - 33), (tx + 58, ty - 33), (tx + 58, ty - 31), (tx + 46, ty - 31)])
# Wheels (gaps in the track).
for k in range(7):
    wx = tx + 12 + k * 11
    for dx, dy in [(0, 0), (1, 0), (0, 1), (1, 1)]:
        put(wx + dx, ty - 4 + dy, (58, 30, 38))
# Lit edge (sun side: right and top).
snapshot = img.copy().load()
for y in range(150, H):
    for x in range(1, W - 1):
        if snapshot[x, y] == DARK and snapshot[x + 1, y] != DARK and y < ground[x + 1]:
            put(x, y, RIM)
        if snapshot[x, y] == DARK and y > 0 and snapshot[x, y - 1] not in (DARK, RIM) and y < ground[x] - 1 and x > 200:
            put(x, y, mix(RIM, DARK, 0.4))


# Palmeras.
def palm(x0, y0, height, lean):
    pts = []
    for i in range(height):
        x = x0 + int(lean * (i / height) ** 2)
        pts.append((x, y0 - i))
        put(x, y0 - i, DARK)
        put(x + 1, y0 - i, DARK)
        if i % 4 == 0:
            put(x - 1, y0 - i, DARK)
    hx, hy = pts[-1]
    for ang, ln in [(-170, 26), (-140, 22), (-100, 14), (-60, 20), (-20, 26), (10, 22), (170, 18), (200, 20)]:
        a = math.radians(ang)
        for i in range(ln):
            droop = (i / ln) ** 2 * 10
            x = hx + int(math.cos(a) * i)
            y = hy + int(math.sin(a) * i * 0.5 + droop)
            put(x, y, DARK)
            put(x, y + 1, DARK)
            if i % 3 == 0:
                put(x, y + 2, DARK)
    for dx, dy in [(-1, 1), (1, 1), (0, 2)]:
        put(hx + dx, hy + dy + 1, (74, 40, 40))


palm(354, ground[354] + 1, 70, 14)
palm(374, ground[374] + 1, 54, -10)
palm(150, ground[150] + 1, 40, -8)

# Wire fence: posts and barbed wire.
posts = list(range(6, 230, 26))
for x in posts:
    line(x, ground[x] - 16, x, ground[x], thick=1)
    line(x + 1, ground[x] - 16, x + 1, ground[x], thick=1)
for a, b in zip(posts, posts[1:]):
    for wire in (13, 7):
        for x in range(a, b + 1):
            t = (x - a) / (b - a)
            sag = int(3 * math.sin(math.pi * t))
            y = int(ground[a] + (ground[b] - ground[a]) * t) - wire + sag
            put(x, y, DARK)
            if (x - a) % 5 == 2:
                put(x, y - 1, DARK)
                put(x, y + 1, DARK)

# Sandbags on the left.
for row, n in [(0, 6), (1, 5), (2, 4)]:
    for i in range(n):
        x = 40 + i * 9 + row * 4
        y = ground[x] - 4 - row * 4
        fill([(x, y), (x + 8, y), (x + 9, y + 2), (x + 8, y + 4), (x, y + 4), (x - 1, y + 2)])
        put(x + 2, y + 1, (60, 32, 38))

out = sys.argv[1] if len(sys.argv) > 1 else "background.png"
img.save(out, optimize=True)
print(out, img.size)
