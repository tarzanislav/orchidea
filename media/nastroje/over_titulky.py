#!/usr/bin/env python3
"""Nezávislé overenie rozboru titulkov ORCHIDEE (balík media, modul titulky – S3-2d) – len v CI.

Pravda sú udalosti v tomto skripte (časy, riadky, značky <i> a <b>). Zapíše sa z nich SRT a cudzí nástroj
FFmpeg ho prevedie vlastnými zapisovačmi do ASS a WebVTT a z ASS späť do SRT. Náš program `media_titulky` musí
v každom súbore nájsť tie isté udalosti: časy (SRT a WebVTT na milisekundu, ASS na stotinu sekundy – formát má
stotiny), text bez formátu po riadkoch a tučné/kurzíva tam, kde boli značky.

Použitie: over_titulky.py <cesta k media_titulky> <pracovný priečinok>
Návratový kód 0 = všetko sedí. Výsledok je tabuľka v Markdowne (pre súhrn CI).
"""

import json
import os
import re
import subprocess
import sys

PROGRAM, PRAC = sys.argv[1], sys.argv[2]
os.makedirs(PRAC, exist_ok=True)

# (od ms, do ms, riadky so značkami SRT)
UDALOSTI = [
    (1000, 3500, ["Prvý titulok"]),
    (3600, 6000, ["Dva riadky,", "druhý riadok"]),
    (5000, 7000, ["Prekrytie s predošlým"]),
    (8123, 9456, ["<i>kurzíva</i> a <b>tučné</b>"]),
    (10_000, 12_000, ["Ampersand & znak"]),
    (65_432, 70_001, ["Ľščťžýáíé ÔÄ – úvodzovky „áno“"]),
    (3_725_678, 3_730_000, ["Po hodine", "<i>celý kurzívou</i>"]),
]


def cas_srt(ms):
    h, ms = divmod(ms, 3_600_000)
    m, ms = divmod(ms, 60_000)
    s, ms = divmod(ms, 1000)
    return f"{h:02}:{m:02}:{s:02},{ms:03}"


def bez_znaciek(t):
    return re.sub(r"</?[bi]>", "", t)


def nas(cesta):
    r = subprocess.run([PROGRAM, cesta], capture_output=True, text=True)
    if r.returncode != 0:
        raise RuntimeError(f"{os.path.basename(cesta)}: {r.stdout.strip()} {r.stderr.strip()}")
    udalosti = []
    for riadok in r.stdout.splitlines():
        if not riadok.startswith("UDALOST "):
            continue
        hlava, text = riadok.split(" text=", 1)
        pole = dict(s.split("=", 1) for s in hlava.split()[1:])
        udalosti.append({"od": int(pole["od_ms"]), "do": int(pole["do_ms"]), "tucne": pole["tucne"] == "1",
                         "kurziva": pole["kurziva"] == "1", "text": json.loads(text)})
    return udalosti


def porovnaj(meno, cesta, tolerancia_ms):
    try:
        nase = nas(cesta)
    except RuntimeError as e:
        return [str(e)], 0
    pravda = sorted(UDALOSTI, key=lambda u: u[0])
    nezhody = []
    if len(nase) != len(pravda):
        nezhody.append(f"{len(nase)} udalostí, má byť {len(pravda)}")
    for n, (od, do, riadky) in zip(sorted(nase, key=lambda u: u["od"]), pravda):
        if abs(n["od"] - od) > tolerancia_ms or abs(n["do"] - do) > tolerancia_ms:
            nezhody.append(f"čas {n['od']}–{n['do']} ms, má byť {od}–{do} ms")
        text = "\n".join(bez_znaciek(r) for r in riadky)
        if n["text"] != text:
            nezhody.append(f"text {n['text']!r}, má byť {text!r}")
        spolu = " ".join(riadky)
        if n["kurziva"] != ("<i>" in spolu) or n["tucne"] != ("<b>" in spolu):
            nezhody.append(f"formát pri {od} ms: tučné {n['tucne']}, kurzíva {n['kurziva']}")
    return nezhody, len(nase)


def ffmpeg(vstup, vystup):
    r = subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", vstup, vystup], capture_output=True, text=True)
    return r.returncode == 0, r.stderr.strip()[-300:]


def main():
    srt = os.path.join(PRAC, "titulky.srt")
    with open(srt, "w", encoding="utf-8") as f:
        for i, (od, do, riadky) in enumerate(UDALOSTI, 1):
            f.write(f"{i}\n{cas_srt(od)} --> {cas_srt(do)}\n" + "\n".join(riadky) + "\n\n")
    subory = [("SRT (pravda)", srt, 1)]
    for meno, zo, do, tolerancia in [
        ("ASS (FFmpeg zo SRT)", "titulky.srt", "titulky.ass", 10),
        ("WebVTT (FFmpeg zo SRT)", "titulky.srt", "titulky.vtt", 1),
        ("SRT (FFmpeg z ASS)", "titulky.ass", "titulky_z_ass.srt", 10),
        ("WebVTT (FFmpeg z ASS)", "titulky.ass", "titulky_z_ass.vtt", 10),
    ]:
        ok, chyba = ffmpeg(os.path.join(PRAC, zo), os.path.join(PRAC, do))
        subory.append((meno, os.path.join(PRAC, do), tolerancia) if ok else (meno, None, chyba))
    print("| Súbor | Udalostí | Zhoda s pravdou (zapisovače FFmpeg) |")
    print("|---|---|---|")
    chyby = []
    for meno, cesta, tolerancia in subory:
        if cesta is None:
            print(f"| {meno} | – | ⏭ FFmpeg nevie ({tolerancia}) |")
            continue
        nezhody, n = porovnaj(meno, cesta, tolerancia)
        print(f"| {meno} | {n} | {'✅' if not nezhody else '❌ ' + '; '.join(nezhody[:3])} |")
        chyby += [f"{meno}: {x}" for x in nezhody]
    if chyby:
        print("\n**Nezhody:**\n")
        for c in chyby[:30]:
            print(f"- {c}")
        sys.exit(1)


main()
