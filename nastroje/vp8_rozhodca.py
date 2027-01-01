#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Vlastný dekodér filmu VP8 proti dvom nezávislým dekodérom (libvpx a dekodér FFmpegu).

vp8_rozhodca.py <vp8_yuv> <priečinok> [<počet náhodných tokov>]

1. Filmy od kodéra libvpx: všetky štyri verzie, skryté náhradné predlohy, viac oddielov, nepárne rozmery.
2. Náhodné toky: hlavička má náhodné, ale platné hodnoty všetkých polí a za ňou sú náhodné bajty. Aritmetický
   dekodér z nich prečíta platné režimy, vektory aj koeficienty, takže sa vyskytne všetko, čo norma dovoľuje –
   aj vektory ďaleko za okraj, segmenty, opačné znamienka a kopírovanie predlôh.

Každá snímka musí byť bajt po bajte rovnaká.
"""

import hashlib
import pathlib
import random
import re
import struct
import subprocess
import sys

KOREN = pathlib.Path(__file__).resolve().parents[1]


def cisla(meno):
    """Čísla z tabuľky dekodéra (pravdepodobnosti zmien); keby boli zlé, toky by rozhodca dekódoval inak."""
    text = (KOREN / "formaty/src/webp/vp8_tabulky.rs").read_text(encoding="utf-8")
    telo = re.search(rf"pub const {meno}: [^=]*= (\[.*?\n\]);", text, re.S).group(1)
    return [int(c) for c in re.findall(r"\d+", telo)]


class Koder:
    """Booleovský kodér (RFC 6386, časť 7) nad celým číslom ľubovoľnej dĺžky."""

    def __init__(self):
        self.spodok, self.rozsah, self.posun = 0, 255, 0

    def bit(self, hodnota, p=128):
        delenie = 1 + (((self.rozsah - 1) * p) >> 8)
        if hodnota:
            self.spodok += delenie
            self.rozsah -= delenie
        else:
            self.rozsah = delenie
        while self.rozsah < 128:
            self.rozsah *= 2
            self.spodok *= 2
            self.posun += 1

    def cislo(self, v, n):
        for i in reversed(range(n)):
            self.bit(v >> i & 1)

    def volitelne(self, v, n):
        self.bit(v != 0)
        if v:
            self.cislo(abs(v), n)
            self.bit(v < 0)

    def bajty(self, r, dalsich):
        """Koniec hlavičky: ľubovoľné pokračovanie vnútri rozsahu je platné, preto sa doplnia náhodné bajty."""
        bitov = self.posun + 8
        dlzka = (bitov + 7) // 8 + dalsich
        navyse = dlzka * 8 - bitov
        v = (self.spodok << navyse) + r.randrange(self.rozsah << navyse)
        return v.to_bytes(dlzka, "big")


def snimka(r, rozmer, klucova, zmeny, zmeny_mv, verzia, na_makroblok=(120, 900)):
    k = Koder()
    if klucova:
        k.bit(r.random() < 0.3)
        k.bit(0)
    segmenty = r.random() < 0.6
    k.bit(segmenty)
    if segmenty:
        mapa, udaje = r.random() < 0.6, r.random() < 0.7
        k.bit(mapa)
        k.bit(udaje)
        if udaje:
            absolutne = r.random() < 0.5
            k.bit(absolutne)
            for n, rozsah in ((7, 20), (6, 60)):
                for _ in range(4):
                    k.volitelne(r.randrange(rozsah) if absolutne else r.randrange(-rozsah // 2, rozsah // 2), n)
        if mapa:
            for _ in range(3):
                zmena = r.random() < 0.8
                k.bit(zmena)
                if zmena:
                    k.cislo(r.randrange(1, 256), 8)
    k.bit(r.random() < 0.3)
    k.cislo(r.choice((0, 1, 8, 14, 15, 19, 20, 39, 40, 63, r.randrange(64))), 6)
    k.cislo(r.randrange(8), 3)
    delty = r.random() < 0.6
    k.bit(delty)
    if delty:
        zmena = r.random() < 0.7
        k.bit(zmena)
        for _ in range(8 if zmena else 0):
            d = r.choice((0, r.randrange(-63, 64)))
            k.bit(d != 0)
            if d:
                k.cislo(abs(d), 6)
                k.bit(d < 0)
    log = r.randrange(4)
    k.cislo(log, 2)
    # malý krok kvantizácie: norma počíta v 16 bitoch a pri pretečení si každý dekodér robí, čo chce
    k.cislo(r.choice((0, 4, 10, r.randrange(20))), 7)
    for _ in range(5):
        k.volitelne(r.choice((0, 0, r.randrange(-15, 16))), 4)
    if not klucova:
        zlata, nahradna = r.random() < 0.2, r.random() < 0.2
        k.bit(zlata)
        k.bit(nahradna)
        for nova in (zlata, nahradna):
            if not nova:
                k.cislo(r.choice((0, 0, 1, 2)), 2)
        k.bit(r.random() < 0.3)
        k.bit(r.random() < 0.3)
    k.bit(r.random() < 0.5)
    if not klucova:
        k.bit(r.random() < 0.8)
    hustota = r.choice((0, 0.01, 0.1))
    for i, p in enumerate(zmeny):
        zmena = r.random() < hustota
        k.bit(zmena, p)
        if zmena:
            # posledných 5 z 11 rozhoduje o veľkých koeficientoch; majú ostať vzácne, aby výsledok nepretiekol
            k.cislo(r.randrange(200 if i % 11 > 5 else 1, 256), 8)
    preskok = r.random() < 0.8
    k.bit(preskok)
    if preskok:
        k.cislo(r.choice((1, 60, 128, 220)), 8)
    if not klucova:
        k.cislo(r.choice((5, 40, 128, 250)), 8)
        k.cislo(r.choice((20, 128, 230)), 8)
        k.cislo(r.choice((20, 128, 230)), 8)
        for n in (4, 3):
            zmena = r.random() < 0.2
            k.bit(zmena)
            for _ in range(n if zmena else 0):
                k.cislo(r.randrange(1, 256), 8)
        for p in zmeny_mv:
            zmena = r.random() < hustota
            k.bit(zmena, p)
            if zmena:
                k.cislo(r.randrange(128), 7)
    w, h = rozmer
    mb = ((w + 15) // 16) * ((h + 15) // 16)
    prvy = k.bajty(r, na_makroblok[0] * mb)
    # prvý bajt 255 by bol mimo rozsahu aritmetického dekodéra, kodér ho nikdy nevyrobí
    oddiely = [bytes([r.randrange(255)]) + r.randbytes(na_makroblok[1] * mb) for _ in range(1 << log)]
    ukazat = klucova or r.random() < 0.85
    znacka = (not klucova) | verzia << 1 | ukazat << 4 | len(prvy) << 5
    von = struct.pack("<I", znacka)[:3]
    if klucova:
        von += b"\x9d\x01\x2a" + struct.pack("<HH", w, h)
    von += prvy + b"".join(struct.pack("<I", len(o))[:3] for o in oddiely[:-1]) + b"".join(oddiely)
    return von


def ivf(subor, rozmer, snimky):
    w, h = rozmer
    hlava = b"DKIF" + struct.pack("<HH4sHHIIII", 0, 32, b"VP80", w, h, 25, 1, len(snimky), 0)
    subor.write_bytes(hlava + b"".join(struct.pack("<IQ", len(s), i) + s for i, s in enumerate(snimky)))


def pakety(subor):
    zvysok = subor.read_bytes()[32:]
    while zvysok:
        dlzka = struct.unpack("<I", zvysok[:4])[0]
        yield zvysok[12 : 12 + dlzka]
        zvysok = zvysok[12 + dlzka :]


def nahodny(r, subor, zmeny, zmeny_mv):
    rozmer = (r.randrange(1, 100), r.randrange(1, 80))
    # verzia 3 chýba: libvpx v nej pri vektore tesne za okrajom farbu vôbec neposkladá (poistka proti chybným tokom)
    verzia = r.choice((0, 0, 1, 2))
    ivf(subor, rozmer, [snimka(r, rozmer, i == 0 or r.random() < 0.05, zmeny, zmeny_mv, verzia) for i in range(14)])


def rozhodca(dekoder, subor):
    p = subprocess.run(
        ["ffmpeg", "-v", "error", "-c:v", dekoder, "-i", subor, "-fps_mode", "passthrough", "-f", "rawvideo", "-pix_fmt", "yuv420p", "-"],
        capture_output=True, check=True,
    )
    return p.stdout


def porovnaj(program, subor, meno, dekodery=("libvpx", "vp8")):
    von = subor.with_suffix(".yuv")
    sprava = subprocess.run([program, subor, von], capture_output=True, text=True, check=True).stderr.strip()
    nase = von.read_bytes()
    von.unlink()
    for dekoder in dekodery:
        ich = rozhodca(dekoder, subor)
        if nase != ich or not nase:
            kde = next((i for i, (a, b) in enumerate(zip(nase, ich)) if a != b), min(len(nase), len(ich)))
            sys.exit(f"{meno}: nezhoda s dekodérom {dekoder} od bajtu {kde} (naše {len(nase)}, ich {len(ich)}); {sprava}")
    return hashlib.sha256(nase).hexdigest()[:12], sprava


def main():
    program, priecinok = sys.argv[1], pathlib.Path(sys.argv[2])
    pocet = int(sys.argv[3]) if len(sys.argv) > 3 else 200
    priecinok.mkdir(parents=True, exist_ok=True)
    filmy = [
        ("verzia 0", "testsrc2=s=642x362:r=25:d=4", ["-b:v", "800k", "-slices", "4"]),
        ("náhradné predlohy", "mandelbrot=s=353x287:r=25", ["-t", "4", "-b:v", "500k", "-auto-alt-ref", "1", "-lag-in-frames", "16", "-arnr-maxframes", "5"]),
        ("verzia 1", "testsrc2=s=322x182:r=25:d=4", ["-profile:v", "1", "-b:v", "300k"]),
        ("verzia 2", "testsrc2=s=322x182:r=25:d=4", ["-profile:v", "2", "-b:v", "300k"]),
        ("verzia 3", "testsrc2=s=322x182:r=25:d=4", ["-profile:v", "3", "-b:v", "300k"]),
        ("šum", "testsrc2=s=640x360:r=25:d=2,noise=alls=20:allf=t", ["-b:v", "4M", "-quality", "realtime", "-cpu-used", "6", "-noise-sensitivity", "3"]),
    ]
    for meno, zdroj, volby in filmy:
        subor = priecinok / "film.ivf"
        # skryté predlohy robí kodér len pri dvoch prechodoch
        prechody = [["-pass", str(i), "-passlogfile", priecinok / "prechod"] for i in (1, 2)] if "-auto-alt-ref" in volby else [[]]
        for prechod in prechody:
            subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", zdroj, "-c:v", "libvpx", *volby, *prechod, "-pix_fmt", "yuv420p", subor], check=True)
        skrytych = sum(not p[0] >> 4 & 1 for p in pakety(subor))
        if (skrytych > 0) != (len(prechody) > 1):
            sys.exit(f"{meno}: skrytých snímok {skrytych}, film neskúša to, čo má")
        print("✅", meno, *porovnaj(program, subor, meno), f"skrytých {skrytych}")
    zmeny, zmeny_mv = cisla("AKTUALIZACIA"), cisla("AKTUALIZACIA_VEKTORA")
    assert (len(zmeny), len(zmeny_mv)) == (4 * 8 * 3 * 11, 2 * 19)
    for i in range(pocet):
        subor = priecinok / "nahodny.ivf"
        nahodny(random.Random(i), subor, zmeny, zmeny_mv)
        # dekodér FFmpegu sa v neobvyklých tokoch líši aj od libvpx, rozhoduje pôvodný
        porovnaj(program, subor, f"náhodný tok {i}", ("libvpx",))
    print(f"✅ náhodné toky: {pocet}")


if __name__ == "__main__":
    main()
