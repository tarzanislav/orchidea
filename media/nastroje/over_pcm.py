#!/usr/bin/env python3
"""Rozhodca čítačky WAV a AIFF: FFmpeg zapíše súbory vo všetkých podporených tvaroch, náš zvuk musí byť presne taký
ako jeho dekódovanie, vzorka po vzorke.

Použitie: over_pcm.py <media_mpa> <priečinok>
"""
import os
import subprocess
import sys

import numpy as np

ZVUK = "aevalsrc='{}':s={}:d=1.237"
WAV = ["pcm_u8", "pcm_s16le", "pcm_s24le", "pcm_s32le", "pcm_f32le", "pcm_f64le", "pcm_alaw", "pcm_mulaw"]
AIFF = ["pcm_s8", "pcm_s16be", "pcm_s24be", "pcm_s32be", "pcm_s16le", "pcm_f32be", "pcm_f64be", "pcm_alaw",
        "pcm_mulaw"]
MOV = ["pcm_alaw", "pcm_mulaw", "pcm_s24be"]


def main():
    program, kam = sys.argv[1:3]
    os.makedirs(kam, exist_ok=True)
    pokusy = [("wav", k, f, n, []) for k in WAV for f, n in ((44100, 2), (48000, 6))]
    pokusy += [("wav", "pcm_s16le", f, n, []) for f, n in ((8000, 1), (192000, 8), (22050, 4))]
    pokusy += [("wav", "pcm_s24le", 96000, 2, ["-rf64", "always"])]
    pokusy += [("aiff", k, f, 2, []) for k in AIFF for f in (11025, 48000)]
    pokusy += [("mov", k, 48000, 2, []) for k in MOV]
    zle = 0
    for pripona, kodek, frekvencia, kanalov, navyse in pokusy:
        meno = f"{pripona} {kodek} {frekvencia} Hz, kanálov {kanalov} {' '.join(navyse)}".strip()
        cesta, nas, ref = (os.path.join(kam, "zvuk" + p) for p in ("." + pripona, ".nas", ".ref"))
        zdroj = "|".join(f"0.7*sin(2*PI*{300 + 91 * i}*t)+0.2*(random({i})-0.5)" for i in range(kanalov))
        subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", ZVUK.format(zdroj, frekvencia),
                        "-c:a", kodek, *navyse, cesta], check=True)
        subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", cesta, "-f", "f32le", ref], check=True)
        r = subprocess.run([program, "--kontajner", cesta, nas], capture_output=True, text=True)
        dobre = r.returncode == 0 and np.array_equal(np.fromfile(nas, "<f4"), np.fromfile(ref, "<f4"))
        zle += not dobre
        print(f"- {'✓' if dobre else '✗'} {meno} {'' if dobre else r.stderr[-200:]}")
    print(f"\n**WAV a AIFF: {'v poriadku' if not zle else f'nesedí {zle}'}** ({len(pokusy)} súborov)")
    sys.exit(zle > 0)


main()
