#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Nezávislý rozhodca teletextových titulkov (formaty::teletext) – FFmpeg s libzvbi, len skúška, nie závislosť programu.

Vlastný kodér podľa noriem ETSI EN 300 706 a EN 300 472 vyrobí MPEG-TS so stranou 888: všetky znaky každej národnej
sady, doplnky X/26 (písmená so znamienkami a sada G2), rámčeky, farby a dvojitú výšku. Text z nášho dekodéra
(`teletext_vypis`) sa musí zhodovať s textom z libzvbi.

Text mimo rámčeka a skrytý text (Conceal) sa tu neporovnáva: FFmpeg vypíše celú stranu, na obrazovku podľa normy
nepatria. Overujú to vlastné skúšky v `formaty/tests/teletext.rs`.

Spustenie: python3 -I nastroje/teletext_rozhodca.py <teletext_vypis> <pracovný priečinok>
Len štandardná knižnica Pythonu.
"""

import html
import os
import re
import subprocess
import sys
import unicodedata

VYPIS, PRAC = sys.argv[1], sys.argv[2]
os.makedirs(PRAC, exist_ok=True)


# ---------------------------------------------------------------- teletext
def h8(n):
    d = [n >> i & 1 for i in range(4)]
    p1, p2, p3 = 1 ^ d[0] ^ d[2] ^ d[3], 1 ^ d[0] ^ d[1] ^ d[3], 1 ^ d[0] ^ d[1] ^ d[2]
    p4 = 1 ^ p1 ^ d[0] ^ p2 ^ d[1] ^ p3 ^ d[2] ^ d[3]
    return sum(b << i for i, b in enumerate([p1, d[0], p2, d[1], p3, d[2], p4, d[3]]))


def h24(v):
    b, n = [0] * 25, 0
    for i in range(1, 24):
        if i & (i - 1):
            b[i] = v >> n & 1
            n += 1
    for p in (1, 2, 4, 8, 16):
        b[p] = 1 ^ sum(b[i] for i in range(1, 24) if i & p and i != p) % 2
    b[24] = 1 ^ sum(b[1:24]) % 2
    return sum(b[i] << (i - 1) for i in range(1, 25)).to_bytes(3, "little")


def parita(b):
    return b | 0x80 if bin(b).count("1") % 2 == 0 else b


def paket(magazin, y, data):
    assert len(data) == 40
    return bytes([h8(magazin & 7 | (y & 1) << 3), h8(y >> 1)]) + data


def hlavicka(magazin, strana, volba, zmaz=1, titulky=1):
    n = [strana & 15, strana >> 4, 0, zmaz << 3, 0, titulky << 3, 1,
         (volba >> 2 & 1) << 1 | (volba >> 1 & 1) << 2 | (volba & 1) << 3]
    return paket(magazin, 0, bytes(map(h8, n)) + bytes(map(parita, b" " * 32)))


def riadok(y, kody):
    k = bytes(kody)
    return paket(0, y, bytes(map(parita, k + b" " * (40 - len(k)))))


def doplnky(trojice):
    """Trojice (adresa, spôsob, údaj) do paketov X/26 po trinástich."""
    v = []
    for i in range(0, len(trojice), 13):
        kus = trojice[i:i + 13]
        kus += [(63, 31, 7)] * (13 - len(kus))
        v.append(paket(0, 26, bytes([h8(i // 13)]) + b"".join(h24(a | s << 6 | u << 11) for a, s, u in kus)))
    return v


def ram(text):
    """Text v rámčeku; začiatok aj koniec sa vysiela dvakrát."""
    return [0x0B, 0x0B] + list(text) + [0x0A, 0x0A]


# ---------------------------------------------------------------- MPEG-TS
def crc(d):
    c = 0xFFFFFFFF
    for b in d:
        c ^= b << 24
        for _ in range(8):
            c = (c << 1 ^ (0x04C11DB7 if c >> 31 else 0)) & 0xFFFFFFFF
    return c.to_bytes(4, "big")


def u16(*c):
    return b"".join(x.to_bytes(2, "big") for x in c)


def sekcia(tabulka, telo):
    d = bytes([tabulka]) + u16(0xB000 | len(telo) + 9, 1) + b"\xC1\x00\x00" + telo
    return b"\x00" + d + crc(d)


def ts(cesta, jazyk, strany):
    pocitadla = {}

    def pakety(pid, d):
        v, prvy = b"", True
        while d:
            kus, d = d[:184], d[184:]
            n = pocitadla[pid] = (pocitadla.get(pid, -1) + 1) % 16
            v += b"\x47" + u16((0x4000 if prvy else 0) | pid) + bytes([0x10 | n]) + kus + b"\xFF" * (184 - len(kus))
            prvy = False
        return v

    popis = jazyk + bytes([2 << 3 | 0, 0x88])
    pat = sekcia(0, u16(1, 0xE100))
    pmt = sekcia(2, u16(0xFFFF, 0xF000) + b"\x06" + u16(0xE200, 0xF000 | len(popis) + 2)
                 + bytes([0x56, len(popis)]) + popis)
    with open(cesta, "wb") as f:
        for i, riadky in enumerate(strany):
            f.write(pakety(0, pat) + pakety(0x100, pmt))
            d = b"\x10" + b"".join(
                bytes([3, 0x2C, 0xE7 + j % 16, 0xE4]) + bytes(int(f"{b:08b}"[::-1], 2) for b in r)
                for j, r in enumerate(riadky))
            # hlavička PES má vždy 45 bajtov, celý paket končí na hranici paketu TS
            celkom = -(-(45 + len(d)) // 184) * 184
            while celkom - 45 - len(d):
                chyba = min(celkom - 45 - len(d), 46)
                d += b"\xFF" * chyba if chyba < 2 else bytes([0xFF, chyba - 2]) + b"\xFF" * (chyba - 2)
            pts = 90000 * (2 * i + 1)
            cas = bytes([0x21 | (pts >> 29) & 14]) + u16((pts >> 14) & 0xFFFE | 1, (pts << 1) & 0xFFFE | 1)
            f.write(pakety(0x200, b"\x00\x00\x01\xBD" + u16(celkom - 6) + b"\x84\x80\x24" + cas + b"\xFF" * 31 + d))


# ---------------------------------------------------------------- porovnanie
# Kde libzvbi používa iný znak a náš je správny podľa jazyka alebo normy: chorvátske a rumunské písmená, euro
# (norma, poznámka k tabuľke 37), grécka alfa; tureckú líru libzvbi nepozná.
INAK = str.maketrans({"Ð": "Đ", "ð": "đ", "Ǎ": "Ă", "ǎ": "ă", "Í": "Î", "₠": "€", "ɑ": "α", "₺": None})


def uprav(t):
    """Rovnaký tvar na porovnanie: zložené písmená, jedna medzera medzi slovami."""
    t = "".join(z for z in unicodedata.normalize("NFC", t).translate(INAK) if unicodedata.category(z) != "Co")
    return [" ".join(r.split()) for r in t.split("\n") if r.strip()]


def skuska(meno, strany, jazyk=b"slk", oblast=0, podla_cisla=0):
    film = os.path.join(PRAC, meno + ".ts")
    ts(film, jazyk, strany + [[hlavicka(0, 0x88, 0)], [hlavicka(0, 0xFF, 0)], [hlavicka(0, 0xFF, 0)]])
    nas = subprocess.run([VYPIS, film], check=True, capture_output=True, text=True).stdout
    nas = [uprav(b) for b in nas.split("--\n") if b.strip()]
    ich = subprocess.run(
        ["ffmpeg", "-v", "error", "-txt_page", "888", "-txt_format", "text", "-txt_default_region", str(oblast),
         # čas z paketov, nie z hodín PCR, ktoré tento umelý tok nemá
         "-fix_teletext_pts", "0", "-i", film, "-map", "0:s", "-f", "srt", "-"], check=True, capture_output=True, text=True).stdout
    ich = [uprav(html.unescape(re.sub(r"</?(?:font|b|i|u)\b[^>]*>|\{[^}]*\}", "", b.split("\n", 2)[2])))
           for b in re.split(r"\n\n(?=\d+\n)", ich.strip()) if b.count("\n") >= 2]
    rozdiely = []
    if podla_cisla:
        spolu = {x[0]: x for x in ich if len(x) == 2}
        nas = [x for x in nas if x[0] in spolu]
        ich = [spolu[x[0]] for x in nas]
        if len(nas) < podla_cisla:
            rozdiely.append((0, 0, f"{len(nas)} porovnaných strán", f"aspoň {podla_cisla}"))
    for i in range(max(len(nas), len(ich))):
        a, b = (x[i] if i < len(x) else ["(nič)"] for x in (nas, ich))
        for j in range(max(len(a), len(b))):
            p, q = (x[j] if j < len(x) else "(nič)" for x in (a, b))
            if p != q:
                rozdiely.append((i, j, p, q))
    print(f"{'ZLYHALO ' if rozdiely else 'OK      '} {meno}: strán {len(nas)}, riadkov {sum(map(len, nas))}")
    for r in rozdiely[:12]:
        print("    strana %d riadok %d\n      my:   %s\n      zvbi: %s" % r)
    return not rozdiely


def cela_sada(volba):
    # znak & a znaky < > sú v titulkoch SRT zvláštne, preto sú medzi písmenami
    return [hlavicka(0, 0x88, volba)] + [riadok(2 * i + 2, ram(range(0x20 + 16 * i, 0x30 + 16 * i))) for i in range(6)]


vysledky = []
for meno, jazyk, oblast, volby in [("zapad", b"slk", 0, range(7)), ("polska", b"pol", 8, [0]),
                                   ("turecka", b"tur", 16, [6]), ("juh", b"hrv", 24, [5, 7])]:
    vysledky.append(skuska("sady_" + meno, [cela_sada(v) for v in volby], jazyk, oblast))

pismena = [c for c in range(0x41, 0x7B) if chr(c).isalpha()]
PRIPOJIT = " \u0300\u0301\u0302\u0303\u0304\u0306\u0307\u0308 \u030a\u0327 \u030b\u0328\u030c"
# Každé písmeno so znamienkom má svoju stranu s číslom: stranu, ktorej písmeno libzvbi nepozná, FFmpeg vynechá.
strany = []
for znamienko, z in enumerate(PRIPOJIT):
    for c in pismena:
        if z != " " and len(unicodedata.normalize("NFC", chr(c) + z)) == 1:
            strany.append([hlavicka(0, 0x88, 6), riadok(2, ram(b"%d" % len(strany))), riadok(6, ram(b"x.x"))]
                          + doplnky([(46, 4, 0), (3, 16 + znamienko, c)]))
vysledky.append(skuska("znamienka", strany, podla_cisla=100))

d, r = [], [hlavicka(0, 0x88, 6)]
for i in (0, 1, 3, 4, 5):                    # štvrtý stĺpec sú samotné znamienka
    y = 2 * i + 2
    r.append(riadok(y, ram(b"." * 16)))
    d += [(40 + y, 4, 0)] + [(2 + j, 15, 0x20 + 16 * i + j) for j in range(16)]
d += [(62, 4, 0), (3, 16, 0x2A), (4, 16, 0x41)]
r.append(riadok(22, ram(b"xyz")))
vysledky.append(skuska("sada_g2", [r + doplnky(d)]))

vysledky.append(skuska("rozlozenie", [
    [hlavicka(0, 0x88, 6), riadok(20, ram(b"v ramceku")),
     riadok(22, [0x0D, 0x03] + ram(b"  dvojita   vyska "))],
    [hlavicka(0, 0x88, 6), riadok(20, [0x06] + ram(b"prvy \x02druhy\x07 treti")), riadok(22, ram(b"spodny"))],
]))
sys.exit(0 if all(vysledky) else 1)
