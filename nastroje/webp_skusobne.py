#!/usr/bin/env python3
"""Skúšobné súbory WebP pre formaty/tests/data – vyrobí ich cudzí kodér libwebp (cez Pillow), len ako dáta.

Vypíše riadky pre formaty/tests/subory.rs: meno, rozmery, kanály a CRC-32 vzoriek, ako ich dekóduje libwebp
(bezstratové), a pre stratové CRC-32 rovín Y, U, V (a A) z nezávislého dekodéra FFmpeg (rozhodca).
Spustenie: python3 -I nastroje/webp_skusobne.py <cieľový priečinok>
"""
import io
import math
import random
import subprocess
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


def uloz_stratovy(im, meno, ciel, **nastavenie):
    im.save(f"{ciel}/{meno}", "WEBP", **nastavenie)
    alfa = im.mode == "RGBA"
    format = "yuva420p" if alfa else "yuv420p"
    roviny = subprocess.run(
        ["ffmpeg", "-v", "error", "-i", f"{ciel}/{meno}", "-f", "rawvideo", "-pix_fmt", format, "-"],
        check=True, capture_output=True,
    ).stdout
    dlzka = len(open(f"{ciel}/{meno}", "rb").read())
    print(f'    stratovy!("{meno}", {im.width}, {im.height}, {str(alfa).lower()}, 0x{zlib.crc32(roviny):08X}),  // {dlzka} B')


def obraz_stratovy(w, h, semienko, alfa=None):
    r = random.Random(semienko)
    im = Image.new("RGBA" if alfa is not None else "RGB", (w, h))
    px = im.load()
    f1, f2 = r.uniform(3, 9), r.uniform(3, 9)
    for y in range(h):
        for x in range(w):
            c = (int(127 + 110 * math.sin(x / f1) * math.cos(y / f2)), (x * 5 + y * 3) % 256, (y * 7 + r.randrange(20)) % 256)
            if alfa == "prechod":
                c += (int(255 * x / max(1, w - 1)),)
            elif alfa == "kruh":
                c += (255 if (x - w / 2) ** 2 + (y - h / 2) ** 2 < (min(w, h) / 3) ** 2 else 0,)
            elif alfa == "sum":
                c += (r.randrange(256),)
            elif alfa == "schody":
                c += ((x // 4 * 40 + y // 3 * 20) % 256,)
            px[x, y] = c
    return im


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
    # stratové (VP8): rozmery nie násobkom 16, kvalita 10–100, metódy 0–6; s priehľadnosťou ALPH
    uloz_stratovy(obraz_stratovy(50, 38, 11), "stratovy_q80.webp", ciel, quality=80, method=4)
    uloz_stratovy(obraz_stratovy(97, 61, 12), "stratovy_q10.webp", ciel, quality=10, method=6)
    uloz_stratovy(obraz_stratovy(64, 48, 13), "stratovy_q100.webp", ciel, quality=100, method=0)
    uloz_stratovy(obraz_stratovy(33, 129, 14), "stratovy_q50.webp", ciel, quality=50, method=2)
    uloz_stratovy(obraz_stratovy(61, 37, 15, "prechod"), "stratovy_alfa_prechod.webp", ciel, quality=70, method=4)
    uloz_stratovy(obraz_stratovy(48, 40, 16, "kruh"), "stratovy_alfa_kruh.webp", ciel, quality=90, method=6)
    uloz_stratovy(obraz_stratovy(40, 30, 17, "sum"), "stratovy_alfa_sum.webp", ciel, quality=50, method=3)
    uloz_stratovy(obraz_stratovy(57, 43, 18, "schody"), "stratovy_alfa_schody.webp", ciel, quality=80, method=4)
    uloz_stratovy(obraz_stratovy(70, 52, 19, "schody"), "stratovy_alfa_schody6.webp", ciel, quality=60, method=6)
    # väčší obraz (plagát): viac radov makroblokov, segmenty a slučkový filter na mnohých hranách
    uloz_stratovy(obraz_stratovy(160, 240, 20), "stratovy_plagat.webp", ciel, quality=75, method=4)


main()
