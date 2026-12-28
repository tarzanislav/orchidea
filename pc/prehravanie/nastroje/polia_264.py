#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Umelý tok H.264 kódovaný po samostatných poliach (field_pic_flag = 1), aký používa televízne vysielanie.

x264 taký tok nevie, preto malý vlastný kóder podľa normy ITU-T H.264: prvé pole sú nekódované vzorky (I_PCM), ďalšie
polia len posúvajú bloky z predošlých polí rovnakej aj opačnej parity. Pohyb je náhodný, takže chyba v poradí alebo
výbere predlôh sa hneď prejaví.

Spustenie: python3 -I nastroje/polia_264.py <výstup.264>
"""

import random
import sys

SM, VM = 10, 4          # makrobloky na šírku a na výšku poľa: 160 × 128, viditeľných 120 riadkov
SNIMOK = 30
PREDLOH = 3             # predošlých snímok v pamäti dekodéra
nahoda = random.Random(264)


class Zapis:
    def __init__(self):
        self.b = []

    def u(self, v, n):
        self.b += [v >> i & 1 for i in reversed(range(n))]

    def ue(self, v):
        n = (v + 1).bit_length()
        self.u(v + 1, 2 * n - 1)

    def se(self, v):
        self.ue(2 * v - 1 if v > 0 else -2 * v)

    def zarovnaj(self):
        self.b += [0] * (-len(self.b) % 8)

    def nal(self, hlavicka):
        self.u(1, 1)
        self.zarovnaj()
        d = bytes(int("".join(map(str, self.b[i:i + 8])), 2) for i in range(0, len(self.b), 8))
        von, nul = bytearray([0, 0, 0, 1, hlavicka]), 0
        for x in d:
            if nul >= 2 and x <= 3:
                von.append(3)
                nul = 0
            von.append(x)
            nul = nul + 1 if x == 0 else 0
        return bytes(von)


def sps():
    z = Zapis()
    z.u(77, 8), z.u(0, 8), z.u(30, 8)       # Main, úroveň 3.0
    z.ue(0), z.ue(0), z.ue(0), z.ue(4)      # id, frame_num 4 bity, POC typ 0 s 8 bitmi
    z.ue(PREDLOH), z.u(0, 1)
    z.ue(SM - 1), z.ue(VM - 1)
    z.u(0, 1), z.u(0, 1), z.u(1, 1)         # polia áno, MBAFF nie, direct_8x8_inference
    z.u(1, 1), z.ue(0), z.ue(0), z.ue(0), z.ue(2)
    z.u(0, 1)
    return z.nal(0x67)


def pps():
    z = Zapis()
    z.ue(0), z.ue(0), z.u(0, 1), z.u(0, 1), z.ue(0)
    z.ue(0), z.ue(0), z.u(0, 1), z.u(0, 2)
    z.se(0), z.se(0), z.se(0), z.u(1, 1), z.u(0, 1), z.u(0, 1)
    return z.nal(0x68)


def vzorky(sx, sy, n):
    """I_PCM: šikmé prechody so šumom, jas a obe farby."""
    jas = [(sx * 16 + x) * 3 + (sy * 16 + y) * 5 + n * 11 + nahoda.randrange(9) for y in range(16) for x in range(16)]
    farba = [90 + (sx * 8 + x) + k * 20 + (sy * 8 + y) * 2 for k in range(2) for y in range(8) for x in range(8)]
    return [16 + v % 220 for v in jas] + [16 + v % 224 for v in farba]


def rez(riadok, dolne, n, idr, predloh):
    """Jeden riadok makroblokov poľa ako samostatný rez."""
    z = Zapis()
    z.ue(riadok * SM), z.ue(2 if predloh == 0 else 0), z.ue(0)
    z.u(n % 16, 4), z.u(1, 1), z.u(dolne, 1)
    if idr:
        z.ue(0)
    z.u((2 * n + dolne) % 256, 8)
    if predloh:
        z.u(1, 1), z.ue(predloh - 1), z.u(0, 1)
    if idr:
        z.u(0, 1), z.u(0, 1)
    else:
        z.u(0, 1)
    z.se(10), z.ue(0), z.se(0), z.se(0)     # QP 36, vyhladenie hrán zapnuté
    mvx = mvy = 0
    for sx in range(SM):
        if predloh:
            z.ue(0)                          # bez preskočených makroblokov
        if predloh == 0 or nahoda.random() < 0.02:
            z.ue(25 if predloh == 0 else 30)
            z.zarovnaj()
            for v in vzorky(sx, riadok * 2 + dolne, n):
                z.u(v, 8)
            mvx = mvy = 0
            continue
        z.ue(0)                              # P_L0_16x16
        ref = nahoda.randrange(predloh)
        if predloh == 2:
            z.u(1 - ref, 1)
        elif predloh > 2:
            z.ue(ref)
        x, y = nahoda.randint(-24, 24), nahoda.randint(-10, 10)
        # v prvom riadku rezu je predpoveďou vektor ľavého suseda
        z.se(x - mvx), z.se(y - mvy)
        mvx, mvy = x, y
        z.ue(0)                              # bez zvyšku: coded_block_pattern 0
    return z.nal((5 if idr else 1) | 0x60)


tok = b""
for n in range(SNIMOK):
    tok += bytes([0, 0, 0, 1, 9, 0xF0])
    if n == 0:
        tok += sps() + pps()
    for pole in range(2):
        # druhé pole má za predlohu aj prvé, ich snímka však už zaberá jedno miesto v pamäti
        predloh = 2 * min(n, PREDLOH - pole) + pole
        for riadok in range(VM):
            tok += rez(riadok, pole, n, n == 0 and pole == 0, predloh)
with open(sys.argv[1], "wb") as f:
    f.write(tok)
