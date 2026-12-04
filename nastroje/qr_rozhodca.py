#!/usr/bin/env python3
"""Nezávislý rozhodca kodéra QR (formaty::qr) – len skúška, nie závislosť programu.

1. libqrencode (QRcode_encodeData – bajtový režim) zakóduje tie isté bajty na tej istej úrovni; z jeho formátovej
   informácie sa prečíta maska a náš kodér dostane tú istú – matice sa musia zhodovať bit po bite (verzia, dáta,
   oprava, prekladanie, funkčné vzory, formát a verzia).
2. Výber masky: počíta sa, koľkokrát náš výber (penalizácia podľa normy) súhlasí s libqrencode – líšiť sa môže, lebo
   pravidlo N3 implementácie čítajú rôzne; platný je každý.
3. libzbar dekóduje náš kód (výber masky náš) vykreslený s tichou zónou 4 moduly – text sa musí zhodovať.

Spustenie: python3 nastroje/qr_rozhodca.py [počet náhodných] alebo --obrazky súbor.png … (kód QR na nakreslenej
obrazovke) – potrebuje zostavený
`cargo build --release -p orchidea-formaty --example qr_vypis` a knižnice libqrencode.so.4 a libzbar.so.0.
"""

import ctypes
import os
import random
import subprocess
import sys

KOREN = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
VYPIS = os.path.join(KOREN, "target", "release", "examples", "qr_vypis")
UROVNE = {"L": 0, "M": 1, "Q": 2, "H": 3}


class QRcode(ctypes.Structure):
    _fields_ = [("version", ctypes.c_int), ("width", ctypes.c_int), ("data", ctypes.POINTER(ctypes.c_ubyte))]


qrenc = ctypes.CDLL("libqrencode.so.4")
qrenc.QRcode_encodeData.restype = ctypes.POINTER(QRcode)
qrenc.QRcode_encodeData.argtypes = [ctypes.c_int, ctypes.c_char_p, ctypes.c_int, ctypes.c_int]
qrenc.QRcode_free.argtypes = [ctypes.POINTER(QRcode)]

zbar = ctypes.CDLL("libzbar.so.0")
zbar.zbar_image_scanner_create.restype = ctypes.c_void_p
zbar.zbar_image_scanner_set_config.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_int]
zbar.zbar_image_create.restype = ctypes.c_void_p
zbar.zbar_image_set_format.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
zbar.zbar_image_set_size.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_uint]
zbar.zbar_image_set_data.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_ulong, ctypes.c_void_p]
zbar.zbar_scan_image.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
zbar.zbar_image_first_symbol.restype = ctypes.c_void_p
zbar.zbar_image_first_symbol.argtypes = [ctypes.c_void_p]
zbar.zbar_symbol_get_data.restype = ctypes.POINTER(ctypes.c_char)
zbar.zbar_symbol_get_data.argtypes = [ctypes.c_void_p]
zbar.zbar_symbol_get_data_length.restype = ctypes.c_uint
zbar.zbar_symbol_get_data_length.argtypes = [ctypes.c_void_p]
zbar.zbar_image_destroy.argtypes = [ctypes.c_void_p]


def libqrencode(data, uroven):
    k = qrenc.QRcode_encodeData(len(data), data, 0, UROVNE[uroven])
    if not k:
        return None
    w = k.contents.width
    m = [[k.contents.data[y * w + x] & 1 for x in range(w)] for y in range(w)]
    v = k.contents.version
    qrenc.QRcode_free(k)
    return v, m


def maska_z_formatu(m):
    """Maska z formátovej informácie pri ľavom hornom vzore (bity 10–12 po XOR 0x5412)."""
    bity = 0
    for i in range(6):
        bity |= m[i][8] << i
    bity |= m[7][8] << 6 | m[8][8] << 7 | m[8][7] << 8
    for i in range(9, 15):
        bity |= m[8][14 - i] << i
    return ((bity ^ 0x5412) >> 10) & 7


def nas(ulohy):
    vstup = "".join(f"{u} {m} {d.hex() or '00'}\n" for u, m, d in ulohy)
    out = subprocess.run([VYPIS], input=vstup, capture_output=True, text=True, check=True).stdout.splitlines()
    vysledky, i = [], 0
    while i < len(out):
        if out[i].startswith("chyba"):
            vysledky.append(None)
            i += 1
            continue
        v, maska, n = map(int, out[i].split())
        m = [[int(c) for c in out[i + 1 + y]] for y in range(n)]
        vysledky.append((v, maska, m))
        i += 1 + n
    return vysledky


def zbar_dekoduj(m, mierka=4, ticho=4):
    n = len(m)
    s = (n + 2 * ticho) * mierka
    obraz = bytearray([255]) * (s * s)
    for y in range(n):
        for x in range(n):
            if m[y][x]:
                for dy in range(mierka):
                    r = ((y + ticho) * mierka + dy) * s + (x + ticho) * mierka
                    obraz[r : r + mierka] = b"\x00" * mierka
    sk = zbar.zbar_image_scanner_create()
    zbar.zbar_image_scanner_set_config(sk, 0, 0, 0)  # všetky druhy vypnuté …
    zbar.zbar_image_scanner_set_config(sk, 64, 0, 1)  # … okrem QR (ZBAR_QRCODE = 64)
    img = zbar.zbar_image_create()
    zbar.zbar_image_set_format(img, int.from_bytes(b"Y800", "little"))
    zbar.zbar_image_set_size(img, s, s)
    buf = ctypes.create_string_buffer(bytes(obraz))
    zbar.zbar_image_set_data(img, buf, len(obraz), None)
    zbar.zbar_scan_image(sk, img)
    sym = zbar.zbar_image_first_symbol(img)
    vysl = None
    if sym:
        vysl = ctypes.string_at(zbar.zbar_symbol_get_data(sym), zbar.zbar_symbol_get_data_length(sym))
    return vysl


def obrazky(cesty):
    """Kód QR na nakreslenej obrazovke (PNG) – libzbar ho musí prečítať (Pillow len na načítanie PNG)."""
    from PIL import Image

    chyby = 0
    for c in cesty:
        o = Image.open(c).convert("L")
        sk = zbar.zbar_image_scanner_create()
        zbar.zbar_image_scanner_set_config(sk, 0, 0, 0)
        zbar.zbar_image_scanner_set_config(sk, 64, 0, 1)
        img = zbar.zbar_image_create()
        zbar.zbar_image_set_format(img, int.from_bytes(b"Y800", "little"))
        zbar.zbar_image_set_size(img, o.width, o.height)
        buf = ctypes.create_string_buffer(o.tobytes())
        zbar.zbar_image_set_data(img, buf, o.width * o.height, None)
        zbar.zbar_scan_image(sk, img)
        sym = zbar.zbar_image_first_symbol(img)
        text = ctypes.string_at(zbar.zbar_symbol_get_data(sym), zbar.zbar_symbol_get_data_length(sym)) if sym else None
        print(f"{os.path.basename(c)}: {text!r}")
        chyby += text is None
    sys.exit(1 if chyby else 0)


def main():
    if len(sys.argv) > 1 and sys.argv[1] == "--obrazky":
        obrazky(sys.argv[2:])
    pocet = int(sys.argv[1]) if len(sys.argv) > 1 else 300
    rnd = random.Random(18004)
    vzorky = [
        b"https://example.org/activate",
        b"ABCD-1234",
        b"0123456789",
        "Hory nad mestom – Prvý sneh".encode(),
        b"",
    ]
    for _ in range(pocet):
        n = rnd.choice([rnd.randint(1, 40), rnd.randint(40, 400), rnd.randint(400, 2300)])
        vzorky.append(bytes(rnd.randrange(32, 127) for _ in range(n)))
    ulohy_q, ulohy_n, ocak = [], [], []
    for d in vzorky:
        for u in "LMQH":
            q = libqrencode(d, u)
            if q is None:
                continue
            ocak.append((d, u, q))
            ulohy_q.append((u, maska_z_formatu(q[1]), d))
            ulohy_n.append((u, "-", d))
    s_maskou = nas(ulohy_q)
    vlastne = nas(ulohy_n)
    chyby, rovnaka_maska, verzie = 0, 0, set()
    for (d, u, (vq, mq)), a, b in zip(ocak, s_maskou, vlastne):
        verzie.add(vq)
        if a is None or a[0] != vq or a[2] != mq:
            chyby += 1
            if chyby <= 5:
                print(f"NEZHODA matice: {u} {len(d)} B, verzia libqrencode {vq}, naša {a and a[0]}")
            continue
        if b[1] == maska_z_formatu(mq):
            rovnaka_maska += 1
        dek = zbar_dekoduj(b[2])
        if dek != d and not (dek is None and d == b""):
            chyby += 1
            if chyby <= 5:
                print(f"NEZHODA dekódovania libzbar: {u} {len(d)} B → {dek!r:.40}")
    print(
        f"kódov {len(ocak)}, verzie {min(verzie)}–{max(verzie)} ({len(verzie)} rôznych), "
        f"matice zhodné s libqrencode {len(ocak) - chyby}/{len(ocak)}, "
        f"rovnaká maska ako libqrencode {rovnaka_maska}/{len(ocak)}"
    )
    sys.exit(1 if chyby else 0)


if __name__ == "__main__":
    main()
