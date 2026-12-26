#!/usr/bin/env python3
"""Icon of the application: stencil letters on olive plate, with a hazard stripe.

Everything is drawn here (no assets from the game). Writes the window and
Windows icons of mslug-sdl and the two layers of the Android one.

    python3 tools/ui/icon.py
"""
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[2]
ASSETS = ROOT / "crates/mslug-sdl/assets"
ANDROID = ROOT / "android/app/src/main/res/drawable-nodpi"

# Drawn four times larger than the design (512) and reduced.
K = 4
SIZE = 512 * K

INK = (22, 20, 12)
YELLOW = [(255, 221, 107), (242, 190, 44), (181, 127, 18)]
OLIVE = [(107, 113, 64), (74, 79, 43), (42, 45, 24)]
KHAKI, SAND = (176, 160, 104), (234, 226, 200)


def gradient(colours, w, h):
    """Vertical gradient through three colours."""
    column = Image.new("RGB", (1, h))
    for y in range(h):
        t = 2 * y / (h - 1)
        a, b = colours[min(int(t), 1)], colours[min(int(t), 1) + 1]
        t -= min(int(t), 1)
        column.putpixel((0, y), tuple(round(p + (q - p) * t) for p, q in zip(a, b)))
    return column.resize((w, h)).convert("RGBA")


def stripe(img, top):
    """Hazard stripe from `top` to the bottom."""
    d = ImageDraw.Draw(img)
    d.rectangle((0, top - 8 * K, SIZE, SIZE), fill=INK)
    step, lean = 56 * K, 0.7
    h = SIZE - top
    for x in range(0, SIZE + int(h * lean) + step, step):
        d.polygon([(x, top), (x + step // 2, top), (x + step // 2 - h * lean, SIZE), (x - h * lean, SIZE)], fill=YELLOW[1])


def letters(img, size, middle):
    """The letters, centred on `middle` (height), with their shadow."""
    font = ImageFont.truetype(str(ASSETS / "BlackOpsOne-Regular.ttf"), size * K)
    box = font.getbbox("MS")
    w, h = box[2] - box[0], box[3] - box[1]
    x, y = (SIZE - w) // 2, middle * K - h // 2
    mask = Image.new("L", (w, h))
    ImageDraw.Draw(mask).text((-box[0], -box[1]), "MS", font=font, fill=255)
    s = size * K // 40
    for layer, at in ((Image.new("RGBA", (w, h), INK), s), (gradient(YELLOW, w, h), 0)):
        layer.putalpha(mask)
        img.alpha_composite(layer, (x + at, y + at))


def rivet(img, x, y):
    d = ImageDraw.Draw(img)
    for dx, dy, r, c in ((0, 3, 13, INK), (0, 0, 12, KHAKI), (-3, -3, 5, SAND)):
        d.ellipse([v * K for v in (x + dx - r, y + dy - r, x + dx + r, y + dy + r)], fill=c)


def icon():
    img = gradient(OLIVE, SIZE, SIZE)
    stripe(img, 392 * K)
    letters(img, 270, 226)
    rivet(img, 62, 62)
    rivet(img, 450, 62)
    # Dark edge and round corners.
    ImageDraw.Draw(img).rounded_rectangle((0, 0, SIZE - 1, SIZE - 1), 96 * K, outline=INK, width=10 * K)
    mask = Image.new("L", (SIZE, SIZE))
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, SIZE - 1, SIZE - 1), 96 * K, fill=255)
    img.putalpha(mask)
    return img


def small(img, size):
    return img.resize((size, size), Image.LANCZOS)


full = icon()
small(full, 256).save(ASSETS / "icon.png", optimize=True)
sizes = [16, 24, 32, 48, 64, 128, 256]
images = [small(full, s) for s in sizes]
images[-1].save(ASSETS / "icon.ico", sizes=[(s, s) for s in sizes], append_images=images[:-1])

# Android cuts out the centre with the shape of each phone: only a circle of
# 66/108 is always seen, and 72/108 at most.
back = gradient(OLIVE, SIZE, SIZE)
stripe(back, 338 * K)
small(back.convert("RGB"), 432).save(ANDROID / "ic_launcher_bg.png", optimize=True)
front = Image.new("RGBA", (SIZE, SIZE))
letters(front, 160, 244)
small(front, 432).save(ANDROID / "ic_launcher_fg.png", optimize=True)
