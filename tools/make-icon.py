# SPDX-License-Identifier: GPL-3.0-or-later
"""Erzeugt das eigene Programmsymbol (PNG und ICO). Aufruf: python tools/make-icon.py"""

from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "crates" / "de-ui" / "ui"


def icon(size: int) -> Image.Image:
    s = size * 4  # Überabtastung für glatte Kanten
    grad = Image.new("RGBA", (s, s))
    a, b = (0x6D, 0x5B, 0xFF), (0x22, 0xD3, 0xEE)
    px = grad.load()
    for y in range(s):
        for x in range(s):
            t = (x + y) / (2 * s - 2)
            px[x, y] = tuple(round(a[i] + (b[i] - a[i]) * t) for i in range(3)) + (255,)
    mask = Image.new("L", (s, s), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, s - 1, s - 1), radius=s * 0.24, fill=255)
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    img.paste(grad, (0, 0), mask)
    d = ImageDraw.Draw(img)
    # Breites Display als weißer Balken mit dunklem Bildbereich.
    d.rounded_rectangle((s * 0.16, s * 0.36, s * 0.84, s * 0.64), radius=s * 0.06, fill=(255, 255, 255, 255))
    d.rounded_rectangle((s * 0.21, s * 0.41, s * 0.79, s * 0.59), radius=s * 0.03, fill=(20, 18, 40, 255))
    d.rectangle((s * 0.25, s * 0.45, s * 0.52, s * 0.55), fill=(0x22, 0xD3, 0xEE, 255))
    return img.resize((size, size), Image.LANCZOS)


OUT.mkdir(parents=True, exist_ok=True)
icon(64).save(OUT / "icon.png")
icon(256).save(OUT / "icon.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (256, 256)])
print("ok")
