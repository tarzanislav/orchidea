#!/usr/bin/env python3
"""Rozhodca čítačky MPG a VOB: FFmpeg zapíše súbory, ffprobe vypíše pakety. Sedieť musí počet, čas, kľúčovosť, dĺžka
a obsah (MD5) každého paketu; nekomprimovaný zvuk DVD sa porovná po dekódovaní vzorka po vzorke.

Použitie: over_ps.py <media_pakety> <media_mpa> <priečinok>
"""
import json
import os
import re
import subprocess
import sys

import numpy as np

HUDBA = ["-f", "lavfi", "-i", "aevalsrc='0.3*sin(2*PI*440*t)+0.1*random(0)|0.3*sin(2*PI*660*t)':s=48000:d=9"]
MPEG2 = ["-c:v", "mpeg2video", "-b:v", "5M", "-maxrate", "8M", "-bufsize", "1835k", "-bf", "2"]


def obraz(rozmer, frekvencia):
    return ["-f", "lavfi", "-i", f"testsrc2=size={rozmer}:rate={frekvencia}:duration=9"]


# (meno, prípona, vstupy, nastavenie); FFmpeg pri VOB pozná len AC-3, MP2, DTS a PCM
SUBORY = [
    ("DVD PAL, AC-3 a MP2", "vob", obraz("720x576", 25) + HUDBA,
     MPEG2 + ["-map", "0", "-map", "1", "-map", "1", "-c:a:0", "ac3", "-c:a:1", "mp2", "-f", "vob"]),
    ("DVD NTSC, prekladané polia", "vob", obraz("720x480", "30000/1001") + HUDBA,
     MPEG2 + ["-flags", "+ildct+ilme", "-top", "1", "-c:a", "ac3", "-f", "vob"]),
    ("bez obrazov B", "mpg", obraz("720x576", 25) + HUDBA,
     ["-c:v", "mpeg2video", "-b:v", "5M", "-bf", "0", "-g", "12", "-c:a", "mp2", "-f", "mpeg"]),
    ("MPEG-1", "mpg", obraz("352x288", 25) + HUDBA,
     ["-c:v", "mpeg1video", "-b:v", "1M", "-bf", "2", "-c:a", "mp2", "-f", "mpeg"]),
    ("Video CD", "mpg", obraz("352x240", "30000/1001") + HUDBA, ["-target", "ntsc-vcd"]),
    ("H.264", "mpg", obraz("640x360", 25) + HUDBA,
     ["-c:v", "libx264", "-preset", "ultrafast", "-bf", "2", "-c:a", "mp2", "-f", "mpeg"]),
    ("H.264 a AC-3 bez hlavičky DVD", "mpg", obraz("640x360", 50) + HUDBA,
     ["-c:v", "libx264", "-preset", "ultrafast", "-c:a", "ac3", "-f", "mpeg"]),
]
LPCM = [("pcm_s16be", 48000, 2), ("pcm_dvd", 48000, 2), ("pcm_dvd", 96000, 2), ("pcm_dvd", 48000, 6)]


def spusti(*prikaz):
    return subprocess.run(prikaz, check=True, capture_output=True, text=True).stdout


def nase(program, cesta):
    stopy, pakety = {}, {}
    for r in spusti(program, cesta).splitlines():
        p = dict(x.split("=", 1) for x in r.split()[1:] if "=" in x)
        if r.startswith("STOPA"):
            stopy[p["index"]] = (int(p["cislo"]), p["kodek"])
        elif r.startswith("PAKET"):
            pakety.setdefault(p["stopa"], []).append((p["pts"], p["kluc"], p["velkost"], p["md5"]))
    return {stopy[k][0]: (stopy[k][1], v) for k, v in pakety.items()}


def rozhodca(cesta):
    r = json.loads(spusti("ffprobe", "-v", "error", "-show_data_hash", "MD5", "-show_entries",
                          "stream=index,id:packet=stream_index,pts,size,flags,data_hash", "-of", "json", cesta))
    # ffprobe čísluje podtoky DVD samotným číslom, ostatné toky 0x1C0 a podobne
    cislo = {s["index"]: int(s["id"], 16) for s in r["streams"]}
    cislo = {k: (v & 0xFF) << 8 if v > 0xFF else 0xBD00 | v for k, v in cislo.items()}
    von = {}
    for p in r["packets"]:
        von.setdefault(cislo[p["stream_index"]], []).append(
            (str(p.get("pts", "-")), str(int("K" in p["flags"])), p["size"], p["data_hash"].split(":")[1].lower()))
    return von


def porovnaj(program, cesta):
    a, b = nase(program, cesta), rozhodca(cesta)
    if set(a) != set(b):
        return f"stopy {sorted(a)} a {sorted(b)}"
    for cislo, ref in b.items():
        kodek, nas = a[cislo]
        if len(nas) != len(ref):
            return f"{kodek}: paketov {len(nas)} a {len(ref)}"
        casy = [int(x[0]) for x in nas if x[0] != "-"]
        if len(set(casy)) < len(casy):
            return f"{kodek}: dva pakety majú rovnaký čas"
        for i, (x, y) in enumerate(zip(nas, ref)):
            # FFmpeg zaokrúhľuje trvanie každého obrazu, preto sa môže líšiť o tik. Niektorým obrazom čas nedá. Zvuk
            # na hranici PES občas označí o rámec neskôr; náš čas vtedy musí plynulo nadväzovať.
            cas = y[0] == "-" or x[0] != "-" and abs(int(x[0]) - int(y[0])) <= 2
            if not cas and 1 < i < len(nas) - 1 and kodek in ("AC-3", "MPEG_audio_vrstva_2"):
                pred, tu, po = (int(p[0]) for p in nas[i - 1:i + 2])
                cas = abs(2 * tu - pred - po) <= 1
            if x[1:] != y[1:] or not cas:
                return f"{kodek}, paket {i}: náš {x}, rozhodca {y}"
    return None


def main():
    program, dekoder, kam = sys.argv[1:4]
    os.makedirs(kam, exist_ok=True)
    zle = 0

    def zapis(meno, chyba):
        nonlocal zle
        zle += chyba is not None
        print(f"- {'✓' if chyba is None else '✗'} {meno}{'' if chyba is None else ': ' + chyba}")

    for i, (meno, pripona, vstupy, nastavenie) in enumerate(SUBORY):
        cesta = os.path.join(kam, f"{i}.{pripona}")
        spusti("ffmpeg", "-v", "error", "-y", *vstupy, *nastavenie, cesta)
        zapis(meno, porovnaj(program, cesta))
    for kodek, frekvencia, kanalov in LPCM:
        cesta, nas, ref = (os.path.join(kam, "lpcm" + p) for p in (".vob", ".nas", ".ref"))
        zdroj = "|".join(f"0.5*sin(2*PI*{300 + 91 * i}*t)+0.2*random({i})" for i in range(kanalov))
        spusti("ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", f"aevalsrc='{zdroj}':s={frekvencia}:d=2",
               "-c:a", kodek, "-f", "vob", cesta)
        spusti("ffmpeg", "-v", "error", "-y", "-i", cesta, "-f", "f32le", ref)
        r = spusti(dekoder, "--kontajner", cesta, nas)
        a, b = np.fromfile(nas, "<f4"), np.fromfile(ref, "<f4")
        dobre = len(a) == len(b) and np.array_equal(a, b) and re.search("chyb=0", r)
        zapis(f"LPCM {kodek} {frekvencia} Hz, kanálov {kanalov}", None if dobre else f"vzoriek {len(a)} a {len(b)}")
    print(f"\n**MPG a VOB: {'v poriadku' if not zle else f'nesedí {zle}'}**")
    sys.exit(zle > 0)


main()
