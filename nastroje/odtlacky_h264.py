#!/usr/bin/env python3
"""A13 (žiadosť B, #20): odtlačky snímok skutočného toku H.264 pre skúšku hardvérového dekodéra na krabičke.

Použitie: odtlacky_h264.py <tok.h264>  → na štandardný výstup text pre správcu systému (KLÍČ,
`video::OdtlackyToku::z_textu`):

    ROZMER <šírka> <výška>
    <SHA-256 snímky> <8 B SHA-256 radu makroblokov 0> <… rad 1> …     (jeden riadok na snímku, hex)

Snímku dekóduje **FFmpeg ako nezávislý rozhodca** (rawvideo yuv420p – roviny Y, Cb, Cr za sebou bez zarovnania,
v poradí zobrazenia). Rad makroblokov = 16 riadkov Y a 8 riadkov Cb a Cr (posledný rad môže byť neúplný).
KLÍČ počíta to isté z výstupu hardvérového dekodéra a ohlási prvú chybnú snímku a rady s rozdielom.
"""

import hashlib
import subprocess
import sys


def main():
    if len(sys.argv) != 2:
        print(__doc__)
        sys.exit(2)
    tok = sys.argv[1]
    rozmer = subprocess.run(
        ["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height", "-of", "csv=p=0", tok],
        capture_output=True, text=True, check=True,
    ).stdout.strip().split(",")
    sirka, vyska = int(rozmer[0]), int(rozmer[1])
    surove = subprocess.run(
        ["ffmpeg", "-v", "error", "-i", tok, "-f", "rawvideo", "-pix_fmt", "yuv420p", "-"],
        capture_output=True, check=True,
    ).stdout
    cs, cv = sirka // 2, vyska // 2
    velkost = sirka * vyska + 2 * cs * cv
    if len(surove) == 0 or len(surove) % velkost:
        sys.exit(f"neočakávaná dĺžka dekódovaného výstupu {len(surove)} B (snímka {velkost} B)")
    print(f"ROZMER {sirka} {vyska}")
    for k in range(len(surove) // velkost):
        s = surove[k * velkost:(k + 1) * velkost]
        y, cb, cr = s[:sirka * vyska], s[sirka * vyska:sirka * vyska + cs * cv], s[sirka * vyska + cs * cv:]
        rady = []
        for r in range((vyska + 15) // 16):
            h = hashlib.sha256()
            h.update(y[r * 16 * sirka:min((r + 1) * 16, vyska) * sirka])
            for rov in (cb, cr):
                h.update(rov[r * 8 * cs:min((r + 1) * 8, cv) * cs])
            rady.append(h.hexdigest()[:16])
        print(hashlib.sha256(s).hexdigest(), " ".join(rady))


if __name__ == "__main__":
    main()
