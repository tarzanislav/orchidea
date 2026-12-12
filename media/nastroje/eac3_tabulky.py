#!/usr/bin/env python3
"""Generátor tabuliek E-AC-3 (`media/src/ac3/tabulky_eac3.rs`) – H228.

Zdroj: text normy **ATSC A/52:2018, príloha E** (rovnako ako `ac3_tabulky.py`; kód iných dekodérov sa nečíta).
Text sa číta nástrojom `pdftotext -layout`; pri každej tabuľke je v kóde číslo tabuľky normy. Kontroly:
- tabuľka E2.10 (stratégie exponentov rámca) – 32 riadkov, blok 0 nikdy „R“ (opakovanie);
- tabuľka E3.1 (hebaptab) – 64 hodnôt 0–19, neklesajúca;
- tabuľka E3.2 – bity mantisy pre hebap 8–19 a bity indexu VQ pre hebap 1–7 (zlomky „n/6“);
- tabuľka E3.6 (premapovanie veľkých mantís) – pre Gk = 1 sa `a` zhoduje s 2^m/(2^m − 1) − 1 v 16-bitovom
  zlomku (±1), pre hebap 17–19 sú Gk = 2 a 4 „N/A“;
- tabuľka E3.14 (útlm SPX) = 2^(−(kód + 1)(index + 1)/15) na 9 desatinných miest;
- tabuľky E2.11 a E2.12 (predvolené pásma SPX a väzby);
- tabuľky E4.1–E4.7 (VQ) – presne 2^bity riadkov (4, 8, 16, 32, 128, 256, 512) s indexmi 0, 1, 2, … a po 6
  hodnotách; kontrolný súčet každej tabuľky ide do kódu (skúška `eac3_vq_kontrolne_sucty`).

Použitie: `eac3_tabulky.py <A52-2018.pdf> > media/src/ac3/tabulky_eac3.rs`
PDF sa do repozitára nedáva (licencia ATSC); generátor číta len čísla tabuliek.
"""

import re
import subprocess
import sys


def text(pdf):
    return subprocess.run(["pdftotext", "-layout", pdf, "-"], check=True, capture_output=True,
                          text=True).stdout.splitlines()


RIADKY = text(sys.argv[1])


def telo(nadpis_rx, koniec_rx=r"^\s*(Table E\d|\d+\.\d+(\.\d+)*\s+\S)"):
    """Riadky tabuľky od posledného výskytu nadpisu (prvý je v zozname tabuliek) po ďalší nadpis alebo oddiel."""
    zac = [i for i, r in enumerate(RIADKY) if re.match(r"^\s+" + nadpis_rx, r)]
    assert zac, nadpis_rx
    von = []
    for r in RIADKY[zac[-1] + 1:]:
        if re.match(koniec_rx, r):
            break
        von.append(r)
    return von


def s16(x):
    return x - 0x10000 if x & 0x8000 else x


# --- E2.10: stratégie exponentov rámca (0 = R, 1 = D15, 2 = D25, 3 = D45) ---
KOD = {"R": 0, "D15": 1, "D25": 2, "D45": 3}
frm = []
for r in telo(r"Table E2\.10 "):
    m = re.match(r"^\s*(\d+)\s+((?:(?:D15|D25|D45|R)\s*){6})$", r)
    if m:
        assert int(m.group(1)) == len(frm), r
        frm.append([KOD[x] for x in m.group(2).split()])
assert len(frm) == 32 and all(x[0] != 0 for x in frm), "E2.10"

# --- E3.1: hebaptab ---
heb = {}
for r in telo(r"Table E3\.1 "):
    c = [int(x) for x in re.findall(r"\b\d+\b", r)]
    if len(c) == 4:
        heb[c[0]] = c[1]
        heb[c[2]] = c[3]
hebaptab = [heb[i] for i in range(64)]
assert all(0 <= x <= 19 for x in hebaptab) and hebaptab == sorted(hebaptab), "E3.1"

# --- E3.2: bity mantisy (hebap 8–19) a bity indexu VQ (hebap 1–7) ---
bity_mant = [0] * 20
bity_vq = [0] * 8
for r in telo(r"Table E3\.2 "):
    m = re.match(r"^\s*(\d+)\s+VQ\s+N/A\s+\((\d+)/6\)", r)
    if m:
        bity_vq[int(m.group(1))] = int(m.group(2))
    m = re.match(r"^\s*(\d+)\s+symmetric \+ GAQ\s+([\d,]+)\s+(\d+)\s*$", r)
    if m:
        h, urovne, bity = int(m.group(1)), int(m.group(2).replace(",", "")), int(m.group(3))
        assert urovne == 2 ** bity - 1, r
        bity_mant[h] = bity
assert bity_vq[1:] == [2, 3, 4, 5, 7, 8, 9] and all(bity_mant[h] for h in range(8, 20)), "E3.2"

# --- E3.6: premapovanie (a, b pre x ≥ 0 a x < 0) pre Gk = 1, 2, 4 ---
remap = {}
predosly = None
for r in telo(r"Table E3\.6 "):
    m = re.match(r"^\s*(\d+)?\s*x\s*(≥|<)\s*0\s+(.*)$", r)
    if not m:
        continue
    h = int(m.group(1)) if m.group(1) else predosly
    predosly = h
    hodnoty = [None if x == "N/A" else s16(int(x, 16)) for x in re.findall(r"0x[0-9a-f]{4}|N/A", m.group(3))]
    assert len(hodnoty) == 6, r
    remap.setdefault(h, {})["+" if m.group(2) == "≥" else "-"] = hodnoty
assert sorted(remap) == list(range(8, 20)), "E3.6"
for h in range(8, 20):
    p, n = remap[h]["+"], remap[h]["-"]
    assert p[0] == n[0] and p[1] == 0 and n[1] == 0, h  # Gk = 1: rovnaké a, b = 0
    mm = bity_mant[h]
    assert abs(p[0] - (2 ** mm / (2 ** mm - 1) - 1) * 32768) <= 1.0, (h, p[0])
    assert (p[2] is None) == (h >= 17), h

# --- E3.14: útlm SPX ---
atten = []
for r in telo(r"Table E3\.14 ", r"^\s*\d+\.\d+(\.\d+)*\s+\S"):
    m = re.match(r"^\s*(\d+)\s+([\d.]+)\s+([\d.]+)\s+([\d.]+)\s*$", r)
    if m:
        assert int(m.group(1)) == len(atten)
        atten.append([float(m.group(i)) for i in (2, 3, 4)])
assert len(atten) == 32
for c, riadok in enumerate(atten):
    for i, v in enumerate(riadok):
        assert abs(v - 2 ** (-(c + 1) * (i + 1) / 15)) < 1e-9, (c, i, v)


# --- E2.11, E2.12: predvolené štruktúry pásiem SPX a väzby ---
def struktura(nadpis, n):
    v = {}
    for r in telo(nadpis):
        c = re.findall(r"\b\d+\b", r)
        if len(c) == 2:
            v[int(c[0])] = int(c[1])
        elif len(c) == 1 and r.strip() == c[0]:
            v[int(c[0])] = 0  # podpásmo 0 – prvé pásmo sa nevysiela
    assert sorted(v) == list(range(n)), nadpis
    return [v[i] for i in range(n)]


def_spx = struktura(r"Table E2\.11 ", 17)
def_cpl = struktura(r"Table E2\.12 Default Coupling", 18)

# --- E4.1–E4.7: tabuľky VQ ---
vq = []
for k in range(1, 8):
    riadky = []
    for r in telo(r"Table E4\." + str(k) + r" ", r"^\s*(Table E4\.\d|\d+\.\d+(\.\d+)*\s+\S)"):
        m = re.match(r"^\s*(\d+)\s+((?:0x[0-9a-f]{4}\s*){6})$", r)
        if m:
            assert int(m.group(1)) == len(riadky), r
            riadky.append([s16(int(x, 16)) for x in m.group(2).split()])
    assert len(riadky) == 2 ** bity_vq[k], (k, len(riadky))
    vq.append(riadky)


def sucet(t):
    """Kontrolný súčet tabuľky VQ: Σ (i·6 + j + 1)·hodnota mod 2^32 (poradie aj hodnoty)."""
    return sum((i * 6 + j + 1) * v for i, r in enumerate(t) for j, v in enumerate(r)) & 0xFFFFFFFF


o = []
o.append("//! Tabuľky E-AC-3 z textu **ATSC A/52:2018, príloha E** – vygenerované skriptom `media/nastroje/eac3_tabulky.py`")
o.append("//! (neupravovať ručne). Čísla tabuliek sú čísla normy; kontroly zhody so vzorcami textu robí generátor.")
o.append("")
o.append("/// Tabuľka E2.10 – stratégie exponentov rámca `[frmchexpstr][blok]`: 0 = opakovať (R), 1 = D15, 2 = D25, 3 = D45.")
o.append("pub(super) const STRATEGIE_RAMCA: [[u8; 6]; 32] = [")
for r in frm:
    o.append("    [" + ", ".join(map(str, r)) + "],")
o.append("];")
o.append("")
o.append("/// Tabuľka E3.1 – hebaptab[adresa].")
o.append("pub(super) const HEBAPTAB: [u8; 64] = [" + ", ".join(map(str, hebaptab)) + "];")
o.append("")
o.append("/// Tabuľka E3.2 – bity indexu VQ pre hebap 1–7 (na 6 mantís).")
o.append("pub(super) const BITY_VQ: [u8; 8] = [" + ", ".join(map(str, bity_vq)) + "];")
o.append("/// Tabuľka E3.2 – bity mantisy `m` pre hebap 8–19 (skalárny kvantizér, GAQ).")
o.append("pub(super) const BITY_HEBAP: [u8; 20] = [" + ", ".join(map(str, bity_mant)) + "];")
o.append("")
o.append("/// Tabuľka E3.6 – premapovanie `y = x + a·x + b` (16-bitové zlomky) pre hebap 8–19: `[a₁, a₂, b₂(x ≥ 0),")
o.append("/// b₂(x < 0), a₄, b₄(x ≥ 0), b₄(x < 0)]` (index Gk = 1, 2, 4; pre hebap 17–19 Gk = 2 a 4 nie sú – 0).")
o.append("pub(super) const PREMAPOVANIE: [[i16; 7]; 12] = [")
for h in range(8, 20):
    p, n = remap[h]["+"], remap[h]["-"]
    r = [p[0], p[2] or 0, p[3] or 0, n[3] or 0, p[4] or 0, p[5] or 0, n[5] or 0]
    o.append("    [" + ", ".join(map(str, r)) + "],")
o.append("];")
o.append("")
o.append("/// Tabuľka E3.14 – útlm na hranici SPX `spxattentab[spxattencod][binindex]` (= 2^(−(kód + 1)(i + 1)/15)).")
o.append("pub(super) const UTLM_SPX: [[f32; 3]; 32] = [")
for r in atten:
    o.append("    [" + ", ".join(f"{v:.9f}" for v in r) + "],")
o.append("];")
o.append("")
o.append("/// Tabuľka E2.11 – predvolená štruktúra pásiem SPX `defspxbndstrc[podpásmo]`.")
o.append("pub(super) const PREDVOLENE_PASMA_SPX: [bool; 17] = [" + ", ".join("true" if x else "false" for x in def_spx) + "];")
o.append("/// Tabuľka E2.12 – predvolená štruktúra pásiem väzby `defcplbndstrc[podpásmo]`.")
o.append("pub(super) const PREDVOLENE_PASMA_VAZBY: [bool; 18] = [" + ", ".join("true" if x else "false" for x in def_cpl) + "];")
o.append("")
o.append("/// Kontrolné súčty tabuliek VQ (generátor): Σ (6·i + j + 1)·val[i][j] mod 2^32.")
o.append("#[cfg(test)]")
o.append("pub(super) const SUCTY_VQ: [u32; 7] = [" + ", ".join(f"0x{sucet(t):08x}" for t in vq) + "];")
for k, t in enumerate(vq, start=1):
    o.append("")
    o.append(f"/// Tabuľka E4.{k} – VQ pre hebap {k} (16-bitové zlomky, {len(t)} vektorov po 6).")
    o.append(f"pub(super) const VQ{k}: [[i16; 6]; {len(t)}] = [")
    for r in t:
        o.append("    [" + ", ".join(map(str, r)) + "],")
    o.append("];")
print("\n".join(o))
