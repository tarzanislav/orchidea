#!/usr/bin/env python3
"""Skúšobné súbory WebP pre formaty/tests/data – vyrobí ich cudzí kodér libwebp (cez Pillow), len ako dáta.

Vypíše riadky pre formaty/tests/subory.rs: meno, rozmery, kanály a CRC-32 vzoriek, ako ich dekóduje libwebp
(referencia). Spustenie: python3 -I nastroje/webp_skusobne.py <cieľový priečinok>
"""
import io
import math
import random
import sys
import zlib

from PIL import Image, features


def obraz_rgb(w, h, semienko):
    r = random.Random(semienko)
    im = Image.new("RGB", (w, h))
    px = im.load()
    for y in range(h):
        for x in range(w):
            # plynulý prechod, vlny a trochu šumu – predikcia, farebná transformácia aj LZ77
            a = int(127 + 120 * math.sin(x / 7.0) * math.cos(y / 5.0))
            b = (x * 255) // max(1, w - 1)
            c = (y * 255) // max(1, h - 1)
            n = r.randint(-6, 6)
            px[x, y] = (max(0, min(255, a + n)), b, max(0, min(255, c - n)))
    # opakovaný blok (spätné odkazy)
    blok = im.crop((0, 0, w // 4, h // 4))
    im.paste(blok, (w // 2, h // 2))
    return im


def obraz_rgba(w, h, semienko):
    im = obraz_rgb(w, h, semienko).convert("RGBA")
    px = im.load()
    for y in range(h):
        for x in range(w):
            r, g, b, _ = px[x, y]
            a = 0 if (x < 4 and y < 4) else (x * 7 + y * 13) % 256
            px[x, y] = (r, g, b, a)
    return im


def obraz_paleta(w, h, farieb, semienko):
    r = random.Random(semienko)
    farby = [(r.randrange(256), r.randrange(256), r.randrange(256)) for _ in range(farieb)]
    im = Image.new("RGB", (w, h))
    px = im.load()
    # náhodné body – kodéru sa oplatí paleta (pri 2, 4 a 16 farbách s balením viac indexov do bodu)
    for y in range(h):
        for x in range(w):
            px[x, y] = farby[r.randrange(farieb)]
    return im


def uloz(im, meno, ciel, **nastavenie):
    b = io.BytesIO()
    im.save(b, "WEBP", lossless=True, **nastavenie)
    data = b.getvalue()
    open(f"{ciel}/{meno}", "wb").write(data)
    ref = Image.open(io.BytesIO(data))
    ref.load()
    rezim = "RGBA" if ref.mode == "RGBA" else "RGB"
    vzorky = ref.convert(rezim).tobytes()
    kanaly = len(rezim)
    print(f'    subor!("{meno}", {ref.width}, {ref.height}, {kanaly}, 0x{zlib.crc32(vzorky):08X}),  // {len(data)} B')


def main():
    ciel = sys.argv[1]
    print(f"# Pillow libwebp: {features.version('webp')}", file=sys.stderr)
    uloz(obraz_rgb(48, 32, 1), "bezstratovy_rgb.webp", ciel, quality=100, method=6)
    uloz(obraz_rgb(48, 32, 1), "bezstratovy_rgb_m0.webp", ciel, quality=0, method=0)
    uloz(obraz_rgba(40, 24, 2), "bezstratovy_rgba.webp", ciel, quality=100, method=6, exact=True)
    uloz(obraz_paleta(37, 19, 2, 3), "bezstratovy_paleta2.webp", ciel, quality=100, method=6)
    uloz(obraz_paleta(61, 43, 4, 4), "bezstratovy_paleta4.webp", ciel, quality=100, method=6)
    uloz(obraz_paleta(64, 48, 16, 9), "bezstratovy_paleta16.webp", ciel, quality=100, method=6)
    uloz(obraz_paleta(41, 23, 200, 6), "bezstratovy_paleta200.webp", ciel, quality=100, method=6)
    uloz(obraz_rgb(160, 120, 7), "bezstratovy_velky.webp", ciel, quality=100, method=6)
    # rozšírený kontajner VP8X s profilom ICC a Exif
    icc = b"\0" * 128  # len dáta kusu ICCP – obsah sa nekontroluje
    exif = Image.Exif()
    exif[0x0112] = 6
    uloz(obraz_rgb(24, 16, 8), "bezstratovy_vp8x.webp", ciel, quality=50, method=4, icc_profile=icc, exif=exif.tobytes())


main()
