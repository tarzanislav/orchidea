#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Nezávislý rozhodca titulkov DVB (formaty::dvb_titulky) – FFmpeg, len skúška, nie závislosť programu.

Vlastný kodér podľa normy ETSI EN 300 743 zapíše do MPEG-TS niekoľko strán titulkov: všetky hĺbky a tvary behov,
predvolené aj vlastné palety a mapy farieb, veľkú aj pôvodnú obrazovku. Stranu nakreslí na čierny
podklad náš dekodér (`dvb_vzorka`) aj FFmpeg a obrazy sa musia zhodovať do 2/255.

Nemenná farba (non_modifying_colour_flag) sa tu neporovnáva: FFmpeg po jej bodoch neposunie pero a zvyšok riadka
nakreslí viac vľavo. Podľa normy (7.2.5) má pod takými bodmi ostať pôvodný obraz na svojom mieste; overuje to vlastná
skúška v `formaty/tests/dvb_titulky.rs`.

Spustenie: python3 -I nastroje/dvb_rozhodca.py <dvb_vzorka> <pracovný priečinok>
Len štandardná knižnica Pythonu.
"""

import os
import random
import subprocess
import sys

VZORKA, PRAC = sys.argv[1], sys.argv[2]
os.makedirs(PRAC, exist_ok=True)
nahoda = random.Random(743)


# ---------------------------------------------------------------- titulky
class Bity:
    def __init__(self):
        self.b = ""

    def daj(self, v, n):
        self.b += format(v, f"0{n}b")

    def bajty(self):
        self.b += "0" * (-len(self.b) % 8)
        return bytes(int(self.b[i:i + 8], 2) for i in range(0, len(self.b), 8))


def beh(z, hlbka, k, n):
    """Zapíše najviac `n` bodov s kódom `k` a vráti, koľko ich bolo."""
    if hlbka == 4 and k == 0 and 3 <= n <= 9:
        z.daj(n - 2, 8)
        return n
    # (najmenej, najviac, úvod, bity úvodu, bity dĺžky, posun)
    tvary = {
        2: [(29, 284, 0b000011, 6, 8, 29), (12, 27, 0b000010, 6, 4, 12), (3, 10, 0b001, 3, 3, 3)],
        4: [(25, 280, 0b00001111, 8, 8, 25), (9, 24, 0b00001110, 8, 4, 9), (4, 7, 0b000010, 6, 2, 4)],
        8: [(3, 127, 1, 9, 7, 0)],
    }
    for od, po, uvod, bitov, dlzka, posun in tvary[hlbka]:
        if n >= od:
            n = min(n, po)
            z.daj(uvod, bitov)
            z.daj(n - posun, dlzka)
            z.daj(k, hlbka)
            return n
    if k:
        z.daj(k, hlbka)
        return 1
    if hlbka == 8:
        z.daj(n, 16)
        return n
    if n >= 2:
        z.daj(*((0b000001, 6) if hlbka == 2 else (0b00001101, 8)))
        return 2
    z.daj(*((0b0001, 4) if hlbka == 2 else (0b00001100, 8)))
    return 1


def pole(riadky, hlbka, mapa=b""):
    v = bytearray(mapa)
    for r in riadky:
        v.append({2: 0x10, 4: 0x11, 8: 0x12}[hlbka])
        z, i = Bity(), 0
        while i < len(r):
            n = 1
            while i + n < len(r) and r[i + n] == r[i]:
                n += 1
            i += beh(z, hlbka, r[i], n)
        z.daj(0, {2: 6, 4: 8, 8: 16}[hlbka])
        v += z.bajty()
        v.append(0xF0)
    return bytes(v)


def u16(*c):
    return b"".join(x.to_bytes(2, "big") for x in c)


def segment(druh, telo):
    return bytes([0x0F, druh]) + u16(1, len(telo)) + telo


def obrazok(s, v, farieb):
    body = []
    while len(body) < s * v:
        n = nahoda.choice([nahoda.randint(1, 4), nahoda.randint(1, 30), nahoda.randint(1, 330)])
        body += [nahoda.randrange(farieb)] * n
    return [body[i * s:(i + 1) * s] for i in range(v)]


def strana(hd, oblasti):
    """oblasti: (x, y, šírka, výška, hĺbka oblasti, hĺbka bodov, mapa, vyplnenie, vlastná paleta)"""
    d = segment(0x14, b"\x00" + u16(1919, 1079)) if hd else b""
    d += segment(0x10, bytes([30, 2 << 2]) + b"".join(bytes([i, 0]) + u16(o[0], o[1]) for i, o in enumerate(oblasti)))
    for i, (_, _, s, v, ho, _, _, vypln, _) in enumerate(oblasti):
        k = vypln or 0
        d += segment(0x11, bytes([i, 0 if vypln is None else 8]) + u16(s, v)
                     + bytes([{2: 1, 4: 2, 8: 3}[ho] * 0x24, i, k, (k & 15) << 4 | (k & 3) << 2]) + u16(i, 0, 0))
    for i, o in enumerate(oblasti):
        if o[8]:
            bit = {2: 0x80, 4: 0x40, 8: 0x20}[o[4]]
            telo = b"".join(bytes([k, bit | 1, nahoda.randint(16, 235), nahoda.randint(60, 190),
                                   nahoda.randint(60, 190), nahoda.choice([0, 0, 128, 255])]) for k in range(1 << o[4]))
            d += segment(0x12, bytes([i, 0]) + telo)
    for i, (_, _, s, v, _, hb, mapa, _, _) in enumerate(oblasti):
        # osembitový riadok je o bod užší ako oblasť: FFmpeg pri úplnom riadku prečíta z ukončenia len jeden z dvoch
        # bajtov a objekt zahodí (robí to aj s vlastnými súbormi, ktoré zakódoval)
        r = obrazok(s - (hb == 8), v, 1 << hb)
        a, b = pole(r[0::2], hb, mapa), pole(r[1::2], hb, mapa)
        t = u16(i) + b"\x00" + u16(len(a), len(b)) + a + b
        d += segment(0x13, t + b"\x00" * (len(t) % 2))
    return d + segment(0x80, b"")


# ---------------------------------------------------------------- MPEG-TS
def crc(d):
    c = 0xFFFFFFFF
    for b in d:
        c ^= b << 24
        for _ in range(8):
            c = (c << 1 ^ (0x04C11DB7 if c >> 31 else 0)) & 0xFFFFFFFF
    return c.to_bytes(4, "big")


def sekcia(tabulka, cislo, telo):
    d = bytes([tabulka]) + u16(0xB000 | len(telo) + 9, cislo) + b"\xC1\x00\x00" + telo
    return b"\x00" + d + crc(d)


def pes(pts, d):
    cas = bytes([0x21 | (pts >> 29) & 14]) + u16((pts >> 14) & 0xFFFE | 1, (pts << 1) & 0xFFFE | 1)
    return b"\x00\x00\x01\xBD" + u16(len(d) + 8) + b"\x84\x80\x05" + cas + d


def ts(cesta, strany):
    pocitadla = {}

    def pakety(pid, d, vypln=b"\xFF"):
        v, prvy = b"", True
        while d:
            kus, d = d[:184], d[184:]
            n = pocitadla[pid] = (pocitadla.get(pid, -1) + 1) % 16
            hlava, chyba = b"\x47" + u16((0x4000 if prvy else 0) | pid), 184 - len(kus)
            if chyba and vypln:
                kus += vypln * chyba
                chyba = 0
            if chyba:
                dopln = bytes([chyba - 1]) + (b"\x00" + b"\xFF" * (chyba - 2) if chyba > 1 else b"")
                v += hlava + bytes([0x30 | n]) + dopln + kus
            else:
                v += hlava + bytes([0x10 | n]) + kus
            prvy = False
        return v

    popis = b"slk\x10" + u16(1, 1)
    pat = sekcia(0, 1, u16(1, 0xE100))
    pmt = sekcia(2, 1, u16(0xFFFF, 0xF000) + b"\x06" + u16(0xE200, 0xF000 | len(popis) + 2)
                 + bytes([0x59, len(popis)]) + popis)
    with open(cesta, "wb") as f:
        for i, d in enumerate(strany):
            f.write(pakety(0, pat) + pakety(0x100, pmt))
            f.write(pakety(0x200, pes(90000 * (2 * i + 1), b"\x20\x00" + d + b"\xFF"), b""))


# ---------------------------------------------------------------- porovnanie
def skuska(meno, hd, oblasti):
    film, nas, ich = (os.path.join(PRAC, meno + p) for p in (".ts", "_nas.rgb", "_ffmpeg.rgb"))
    koniec = segment(0x10, bytes([1, 1 << 4])) + segment(0x80, b"")
    ts(film, [strana(hd, oblasti), koniec, koniec])
    subprocess.run([VZORKA, film, nas], check=True, stdout=subprocess.DEVNULL)
    s, v = (1920, 1080) if hd else (720, 576)
    subprocess.run(
        ["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", f"color=c=black:s={s}x{v}:d=3:r=5,format=rgba",
         # bez palety v toku má platiť predvolená z normy, nie odhad FFmpegu
         "-compute_clut", "0", "-i", film, "-filter_complex", "[0:v][1:s]overlay=format=rgb", "-ss", "1", "-frames:v", "1", "-f", "rawvideo",
         "-pix_fmt", "rgb24", ich], check=True)
    with open(nas, "rb") as a, open(ich, "rb") as b:
        a, b = a.read(), b.read()
    najviac = max(map(lambda p, q: abs(p - q), a, b)) if len(a) == len(b) == s * v * 3 else 999
    zlych = sum(abs(p - q) > 2 for p, q in zip(a, b))
    vidno = sum(1 for x in b if x)
    ok = najviac <= 2 and vidno > 1000
    print(f"{'OK      ' if ok else 'ZLYHALO '} {meno}: najväčší rozdiel {najviac}/255, nad 2: {zlych}, "
          f"viditeľných zložiek {vidno}")
    return ok


MAPA4, MAPA8 = bytes([0x20, 0x3A, 0x5C]), bytes([0x21, 9, 200, 77, 130])
MAPA48 = bytes([0x22]) + bytes((i * 37 + 5) % 256 for i in range(16))
vysledky = [
    skuska("farby_4", True, [(300, 900, 700, 61, 2, 2, b"", None, True)]),
    skuska("farby_16", True, [(300, 900, 700, 61, 4, 4, b"", None, True)]),
    skuska("farby_256", True, [(300, 900, 700, 60, 8, 8, b"", None, True)]),
    skuska("predvolene_palety", False, [(10, 100, 600, 40, 2, 2, b"", 3, False),
                                        (10, 200, 600, 40, 4, 4, b"", None, False),
                                        (10, 300, 600, 40, 8, 8, b"", None, False)]),
    skuska("predvolene_mapy", False, [(10, 100, 600, 40, 4, 2, b"", None, True),
                                      (10, 200, 600, 40, 8, 2, b"", None, True),
                                      (10, 300, 600, 40, 8, 4, b"", None, True)]),
    skuska("vlastne_mapy", False, [(10, 100, 600, 40, 4, 2, MAPA4, None, True),
                                   (10, 200, 600, 40, 8, 2, MAPA8, None, True),
                                   (10, 300, 600, 40, 8, 4, MAPA48, None, True)]),
]
sys.exit(0 if all(vysledky) else 1)
