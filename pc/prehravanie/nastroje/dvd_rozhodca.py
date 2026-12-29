#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Nezávislý rozhodca titulkov DVD (formaty::vobsub) – FFmpeg, len skúška, nie závislosť programu.

1. Vlastný kodér podľa verejného opisu (dvd.sourceforge.net/dvdinfo/spu.html) zapíše jednotku titulkov so všetkými
   tvarmi behov do Matrosky, raz priamo a raz zbalenú zlib, ako to robí mkvmerge.
2. Titulky DVD zakóduje sám FFmpeg z titulkov vysielania.
Obraz nakreslí na čierny podklad náš dekodér (`dvb_vzorka`) aj FFmpeg a musia sa zhodovať do 2/255.

Spustenie: python3 -I nastroje/dvd_rozhodca.py <dvb_vzorka> <pracovný priečinok> [titulky DVB z dvb_rozhodca.py]
Len štandardná knižnica Pythonu.
"""

import os
import random
import subprocess
import sys
import zlib

VZORKA, PRAC = sys.argv[1], sys.argv[2]
os.makedirs(PRAC, exist_ok=True)
nahoda = random.Random(2048)
u16 = lambda *c: b"".join(x.to_bytes(2, "big") for x in c)


# ---------------------------------------------------------------- jednotka titulkov
def riadky(r):
    """Riadky bodov (kódy 0 až 3) ako behy; každý riadok končí celým bajtom."""
    von = bytearray()
    for body in r:
        s, i = "", 0
        while i < len(body):
            n = 1
            while i + n < len(body) and body[i + n] == body[i]:
                n += 1
            po_koniec = n > 63 and i + n == len(body)
            n = min(n, 255)
            v = (0 if po_koniec else n) << 2 | body[i]
            s += f"{v:04x}" if po_koniec or n > 63 else f"{v:03x}" if n > 15 else f"{v:02x}" if n > 3 else f"{v:x}"
            i = len(body) if po_koniec else i + n
        von += bytes.fromhex(s + "0" * (len(s) % 2))
    return bytes(von)


def jednotka(x, y, r, farby, krytie):
    """farby a krytie: hodnota kódu 3, 2, 1, 0"""
    a, b = riadky(r[0::2]), riadky(r[1::2])
    dvanast = lambda p, q: (p << 12 | q).to_bytes(3, "big")
    stvorice = lambda h: bytes([h[0] << 4 | h[1], h[2] << 4 | h[3]])
    prikazy = (b"\x03" + stvorice(farby) + b"\x04" + stvorice(krytie)
               + b"\x05" + dvanast(x, x + len(r[0]) - 1) + dvanast(y, y + len(r) - 1)
               + b"\x06" + u16(4, 4 + len(a)) + b"\x01\xff")
    tabulka = 4 + len(a) + len(b)
    zhasni = tabulka + 4 + len(prikazy)
    telo = a + b + u16(0, zhasni) + prikazy + u16(351, zhasni) + b"\x02\xff"
    return u16(4 + len(telo), tabulka) + telo


def obrazok(s, v):
    body = []
    while len(body) < s * v:
        body += [nahoda.randrange(4)] * nahoda.choice([nahoda.randint(1, 5), nahoda.randint(1, 70),
                                                       nahoda.randint(1, 600)])
    return [body[i * s:(i + 1) * s] for i in range(v)]


# ---------------------------------------------------------------- Matroska
def prvok(cislo, d):
    d = d if isinstance(d, bytes) else d.to_bytes(max(1, (d.bit_length() + 7) // 8), "big")
    return cislo.to_bytes((cislo.bit_length() + 7) // 8, "big") + (1 << 56 | len(d)).to_bytes(8, "big") + d


def mkv(cesta, idx, spu, zbalit):
    kodovanie = prvok(0x6D80, prvok(0x6240, prvok(0x5031, 0) + prvok(0x5032, 1) + prvok(0x5033, 0)
                                    + prvok(0x5034, prvok(0x4254, 0))))
    stopa = (prvok(0xD7, 1) + prvok(0x73C5, 1) + prvok(0x83, 0x11) + prvok(0x86, b"S_VOBSUB")
             + prvok(0x63A2, idx) + (kodovanie if zbalit else b""))
    blok = b"\x81" + u16(0) + b"\x00" + (zlib.compress(spu) if zbalit else spu)
    with open(cesta, "wb") as f:
        f.write(prvok(0x1A45DFA3, prvok(0x4282, b"matroska") + prvok(0x4287, 4) + prvok(0x4285, 2)))
        f.write(prvok(0x18538067, prvok(0x1549A966, prvok(0x2AD7B1, 1000000)) + prvok(0x1654AE6B, prvok(0xAE, stopa))
                      + prvok(0x1F43B675, prvok(0xE7, 0) + prvok(0xA0, prvok(0xA1, blok) + prvok(0x9B, 4000)))))


# ---------------------------------------------------------------- porovnanie
def porovnaj(meno, film, s, v, cas):
    nas, ich = (os.path.join(PRAC, meno + p) for p in ("_nas.rgb", "_ffmpeg.rgb"))
    subprocess.run([VZORKA, film, nas], check=True, stdout=subprocess.DEVNULL)
    subprocess.run(
        ["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", f"color=c=black:s={s}x{v}:d=4:r=5,format=rgba",
         "-i", film, "-filter_complex", "[0:v][1:s]overlay=format=rgb", "-ss", cas, "-frames:v", "1",
         "-f", "rawvideo", "-pix_fmt", "rgb24", ich], check=True)
    with open(nas, "rb") as a, open(ich, "rb") as b:
        a, b = a.read(), b.read()
    najviac = max(map(lambda p, q: abs(p - q), a, b)) if len(a) == len(b) == s * v * 3 else 999
    vidno = sum(1 for x in b if x)
    ok = najviac <= 2 and vidno > 1000
    print(f"{'OK      ' if ok else 'ZLYHALO '} {meno}: najväčší rozdiel {najviac}/255, viditeľných zložiek {vidno}")
    return ok


def vlastna(meno, s, v, x, y, r, farby, krytie, zbalit):
    paleta = ", ".join(f"{nahoda.randrange(1 << 24):06x}" for _ in range(16))
    film = os.path.join(PRAC, meno + ".mkv")
    mkv(film, f"size: {s}x{v}\npalette: {paleta}\n".encode(), jednotka(x, y, r, farby, krytie), zbalit)
    return porovnaj(meno, film, s, v, "1")


vysledky = [
    vlastna("pal", 720, 576, 10, 400, obrazok(700, 120), (15, 9, 4, 2), (15, 15, 15, 0), False),
    vlastna("pal_zlib", 720, 576, 33, 21, obrazok(601, 99), (1, 0, 7, 11), (15, 8, 3, 0), True),
    vlastna("ntsc_kryte_pozadie", 720, 480, 0, 0, obrazok(720, 480), (3, 5, 8, 13), (15, 15, 10, 6), True),
]
if len(sys.argv) > 3:
    # FFmpeg pri kódovaní zredukuje farby na štyri; porovnáva sa až to, čo je v súbore
    film = os.path.join(PRAC, "od_ffmpegu.mkv")
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", sys.argv[3], "-c:s", "dvdsub", film], check=True)
    vysledky.append(porovnaj("od_ffmpegu", film, 720, 576, "0.4"))
sys.exit(0 if all(vysledky) else 1)
