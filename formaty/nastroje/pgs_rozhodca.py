#!/usr/bin/env python3
"""Nezávislý rozhodca obrazových titulkov Blu-ray (PGS, formaty::pgs) – FFmpeg, len skúška, nie závislosť programu.

1. Vlastný kodér (`pgs_vzorka`) zapíše súbor SUP podľa verejného opisu a náš dekodér ho vykreslí na čierny podklad
   1920 × 1080 (matica BT.709 aj BT.601 na porovnanie).
2. FFmpeg ten istý súbor SUP prekryje na čierny podklad (overlay v RGB) v čase 1 s.
3. Náš obraz s maticou BT.709 sa musí zhodovať s FFmpeg do 2/255 v každej zložke (poloha, rozmer, RLE, paleta,
   priehľadnosť, farby); rozdiel s maticou BT.601 sa len vypíše (ukazuje, že voľba matice je overená).

Spustenie: python3 -I formaty/nastroje/pgs_rozhodca.py <pgs_vzorka> <pracovný priečinok>
Len štandardná knižnica Pythonu (spúšťa sa izolovane `-I`, bez balíkov používateľa).
"""

import os
import subprocess
import sys

VZORKA, PRAC = sys.argv[1], sys.argv[2]
os.makedirs(PRAC, exist_ok=True)
sup, n709, n601, ff = (os.path.join(PRAC, m) for m in ("vzorka.sup", "nas_bt709.rgb", "nas_bt601.rgb", "ffmpeg.rgb"))
subprocess.run([VZORKA, sup, n709, n601], check=True)
subprocess.run(
    ["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", "color=c=black:s=1920x1080:d=2,format=rgba", "-i", sup,
     "-filter_complex", "[0:v][1:s]overlay=format=rgb", "-ss", "1", "-frames:v", "1", "-f", "rawvideo",
     "-pix_fmt", "rgb24", ff],
    check=True)


def citaj(c):
    with open(c, "rb") as s:
        d = s.read()
    assert len(d) == 1920 * 1080 * 3, f"{c}: {len(d)} bajtov"
    return d


def rozdiel(x, y):
    return max(abs(p - q) for p, q in zip(x, y))


f, a, b = citaj(ff), citaj(n709), citaj(n601)
vidno = sum(1 for i in range(0, len(f), 3) if f[i] or f[i + 1] or f[i + 2])
d709, d601 = rozdiel(f, a), rozdiel(f, b)
ok = vidno > 40000 and d709 <= 2
print(f"{'OK      ' if ok else 'ZLYHALO '} PGS proti FFmpeg: {vidno} viditeľných bodov, najväčší rozdiel s BT.709 "
      f"{d709}/255 (dovolené 2), s BT.601 {d601}/255 (len pre porovnanie)")
sys.exit(0 if ok else 1)
