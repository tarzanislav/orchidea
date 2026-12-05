#!/usr/bin/env python3
"""H22 (plán C): meranie chýbajúcich tabuliek AAC-LC na konformančných tokoch ISO/IEC 14496-26.

Len v CI, nie súčasť programu. Pripraví toky AAC-LC (`al<nastavenie>_<fs>`) z pamäte behúňa (D4-0, actions/cache) pre
príklad `zmeraj_pasma` (aac-dekoder/examples/zmeraj_pasma.rs): MP4 rozbalí na prístupové jednotky (AUL + ASC – FFmpeg
tu slúži len ako demultiplexor, rovnako ako v `over_aac.py`), ADTS odovzdá priamo, k tokom pridá vzory PCM ISO
(`<tok>.wav` alebo po kanáloch `<tok>_<f|s|b|l><nn>.wav`). Príklad potom odvodí `swb_offset` pre 64, 88,2 a 96 kHz
a `TNS_MAX_BANDS` z toho, či rámce sedia do posledného bitu a či výstup sedí so vzorom ISO.

**Do výstupu (súhrn CI) idú len odvodené čísla** – hranice pásiem, počty rámcov, zhody (K) –, nikdy obsah tokov ani PCM.
Toky, AUL ani vzory sa nikam nekopírujú mimo pracovného adresára behúňa (repozitár je verejný).

Použitie: `zmeraj_pasma.py <zmeraj_pasma> <adresár tokov ISO> <pracovný adresár> [--cas <s>]`
Návratový kód je kód príkladu (0 = meranie prebehlo; výsledok je v Markdowne na stdout).
"""
import argparse
import concurrent.futures
import json
import os
import re
import struct
import subprocess
import sys

ARG = argparse.ArgumentParser(description="H22: meranie tabuliek AAC na tokoch ISO/IEC 14496-26")
ARG.add_argument("program", help="cesta k príkladu zmeraj_pasma")
ARG.add_argument("iso", help="adresár tokov ISO/IEC 14496-26 (D4-0)")
ARG.add_argument("prac", help="pracovný adresár (AUL, zoznam)")
ARG.add_argument("--cas", type=int, default=900, help="časový rozpočet príkladu v sekundách")
A = ARG.parse_args()

AAC_LC = re.compile(r"^(al\d+_\d+)$", re.I)
VZOR_KANALA = re.compile(r"^(al\d+_\d+)_([fsbl])(\d{2})$", re.I)
TOKY = (".mp4", ".m4a", ".adts", ".aac")


def spusti(arg, timeout=180):
    try:
        r = subprocess.run(list(arg), capture_output=True, text=True, timeout=timeout)
        return r.returncode, r.stdout, r.stderr
    except (subprocess.TimeoutExpired, OSError) as e:
        return -9, "", str(e)


def hexdump_bajty(text):
    """Výpis ffprobe -show_data („00000000: 1190 56e5 00   ..V..“) → bajty (rovnako ako over_aac.py)."""
    b = bytearray()
    for r in (text or "").splitlines():
        if ":" in r:
            b += bytes.fromhex(r.split(":", 1)[1][1:41].replace(" ", ""))
    return bytes(b)


def rozbal_mp4(tok, ciel):
    """Pakety prvej zvukovej stopy → AUL ([u32 BE dĺžka][AU]…) a AudioSpecificConfig (hex); chyba → výnimka."""
    data = ciel + ".data"
    rc, _, err = spusti(["ffmpeg", "-v", "error", "-y", "-i", tok, "-map", "0:a:0", "-c", "copy", "-f", "data", data])
    if rc != 0:
        raise RuntimeError(f"rozbalenie: {err.strip()[:120]}")
    rc, out, _ = spusti(["ffprobe", "-v", "error", "-select_streams", "a:0", "-show_entries", "packet=size",
                         "-of", "csv=p=0", tok])
    velkosti = [int(x.split(",")[0]) for x in out.split()]
    with open(data, "rb") as s:
        d = s.read()
    os.remove(data)
    if rc != 0 or sum(velkosti) != len(d):
        raise RuntimeError(f"veľkosti paketov {sum(velkosti)} ≠ {len(d)} B")
    rc, out, err = spusti(["ffprobe", "-v", "error", "-select_streams", "a:0", "-show_data", "-show_entries",
                           "stream=extradata", "-of", "json", tok])
    asc = hexdump_bajty(((json.loads(out).get("streams") or [{}])[0]).get("extradata")) if rc == 0 else b""
    if not asc:
        raise RuntimeError("chýba AudioSpecificConfig")
    with open(ciel + ".aul", "wb") as s:
        i = 0
        for v in velkosti:
            s.write(struct.pack(">I", v) + d[i:i + v])
            i += v
    return ciel + ".aul", asc.hex()


def priprav(polozka):
    meno, tok, vzory = polozka
    pripona = os.path.splitext(tok)[1].lower()
    try:
        if pripona in (".mp4", ".m4a"):
            cesta, asc = rozbal_mp4(tok, os.path.join(A.prac, meno))
            return f"{meno}\taul\t{cesta}\t{asc}\t{'|'.join(vzory) or '-'}", None
        return f"{meno}\tadts\t{tok}\t-\t{'|'.join(vzory) or '-'}", None
    except (RuntimeError, OSError, ValueError) as e:
        return None, f"{meno}: {e}"


def main():
    os.makedirs(A.prac, exist_ok=True)
    print("### H22 – meranie tabuliek AAC-LC na tokoch ISO/IEC 14496-26 (plán C)\n")
    if not os.path.isdir(A.iso):
        print("⏭ toky ISO/IEC 14496-26 nie sú v pamäti behúňa (D4-0) – meranie sa preskočí.")
        return 0
    if not (os.path.isfile(A.program) and os.access(A.program, os.X_OK)):
        print("⏭ príklad zmeraj_pasma sa nezostavil – meranie sa preskočí.")
        return 0
    subory = [os.path.join(k, s) for k, _, ss in os.walk(A.iso) for s in ss]
    vzory, kanaly = {}, {}
    for s in subory:
        stem, pripona = os.path.splitext(os.path.basename(s))
        if pripona.lower() != ".wav":
            continue
        stem = stem.lower()
        vzory.setdefault(stem, s)
        m = VZOR_KANALA.match(stem)
        if m:
            kanaly.setdefault(m[1].lower(), []).append(("fsbl".index(m[2].lower()), int(m[3]), s))
    polozky, mena = [], set()
    for s in sorted(subory):
        stem, pripona = os.path.splitext(os.path.basename(s))
        if pripona.lower() not in TOKY or not AAC_LC.match(stem):
            continue
        stem = stem.lower()
        if stem in vzory:
            v = [vzory[stem]]
        else:
            v = [c for _, _, c in sorted(kanaly.get(stem, []))]
        meno = stem if stem not in mena else f"{stem}{pripona.lower().replace('.', '_')}"
        mena.add(meno)
        polozky.append((meno, s, v))
    zoznam, chyby = [], []
    with concurrent.futures.ThreadPoolExecutor(max_workers=max(2, os.cpu_count() or 2)) as ex:
        for riadok, chyba in ex.map(priprav, polozky):
            if riadok:
                zoznam.append(riadok)
            if chyba:
                chyby.append(chyba)
    cesta = os.path.join(A.prac, "zoznam.tsv")
    with open(cesta, "w") as s:
        s.write("\n".join(sorted(zoznam)) + "\n")
    print(f"Tokov AAC-LC: {len(polozky)}, pripravených {len(zoznam)} (MP4 → AUL rozbalí FFmpeg len ako demultiplexor)"
          + (f"; nepripravené: {'; '.join(chyby[:6])}" if chyby else "") + "\n")
    sys.stdout.flush()
    r = subprocess.run([A.program, cesta, "--cas", str(A.cas)])
    return r.returncode


sys.exit(main())
