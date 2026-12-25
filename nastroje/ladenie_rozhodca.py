#!/usr/bin/env python3
"""Nezávislý rozhodca ladenia LÝRY (H433, krok L11) – porovná náš balík lyra-ladenie s FFmpeg.

FFmpeg je len rozhodca (zásady projektu): nič z neho sa nepreberá. Porovnáva sa na umelých signáloch so známou
pravdou (48 kHz):

1. hlasitosť I a skutočná špička – náš `ladenie_wav meraj` proti filtru FFmpeg `ebur128=peak=true`
   (stereo 1 kHz −23 dBFS → −23,0 LUFS; sínus 12 kHz s medzivzorkovou špičkou),
2. preladenie 440 → 432 Hz so zachovaním tempa – náš vokodér proti `rubberband` v najlepšej kvalite pre tóny
   (`pitchq=quality:window=long:transients=smooth`; predvolené nastavenie FFmpeg dáva pri čistom tóne ~428 Hz
   so zvyškom −4 dB – namerané 25. 12.): zvyšok proti ideálnemu sínusu 432 Hz (najmenšie štvorce),
3. verné preladenie (len prevzorkovanie) – naše proti `asetrate` + `aresample` (FFmpeg vie len celú frekvenciu:
   47 127 Hz → 431,9975 Hz; jeho zvyšok sa meria pri tejto frekvencii, aby sa porovnávala kvalita, nie zaokrúhlenie),
4. úder v tichu – predozvena (energia pred úderom) náš vokodér proti rubberband pre údery
   (`pitchq=quality:transients=crisp`).

Použitie: ladenie_rozhodca.py <cesta k ladenie_wav> <pracovný priečinok>. Výstup: tabuľka Markdown (súhrn CI)
a návratový kód 0 = naše je v každej miere aspoň tak dobré (a v prahoch návrhu), 1 = nie.
Len štandardná knižnica Pythonu.
"""

import math
import re
import struct
import subprocess
import sys
from pathlib import Path

FS = 48_000
POMER = 54 / 55


def zapis_wav(cesta, kanaly, vzorky):
    data = struct.pack(f"<{len(vzorky)}f", *vzorky)
    hlava = b"RIFF" + struct.pack("<I", 36 + len(data)) + b"WAVEfmt " + struct.pack(
        "<IHHIIHH", 16, 3, kanaly, FS, FS * 4 * kanaly, 4 * kanaly, 32) + b"data" + struct.pack("<I", len(data))
    Path(cesta).write_bytes(hlava + data)


def citaj_wav(cesta):
    d = Path(cesta).read_bytes()
    i, fmt, data = 12, None, None
    while i + 8 <= len(d):
        meno, dlzka = d[i:i + 4], struct.unpack("<I", d[i + 4:i + 8])[0]
        if meno == b"fmt ":
            fmt = d[i + 8:i + 8 + dlzka]
        elif meno == b"data":
            data = d[i + 8:i + 8 + dlzka]
        i += 8 + dlzka + (dlzka & 1)
    format_, kanaly, _, _, _, bity = struct.unpack("<HHIIHH", fmt[:16])
    if format_ == 0xFFFE:
        format_ = struct.unpack("<H", fmt[24:26])[0]
    if format_ == 3 and bity == 32:
        v = list(struct.unpack(f"<{len(data) // 4}f", data))
    elif format_ == 1 and bity == 16:
        v = [x / 32768 for x in struct.unpack(f"<{len(data) // 2}h", data)]
    else:
        raise SystemExit(f"{cesta}: nepodporovaný WAV {format_}/{bity}")
    return kanaly, v


def sinus(f, a, n, faza=0.0):
    return [a * math.sin(2 * math.pi * f * i / FS + faza) for i in range(n)]


def zvysok_db(y, f, od, po):
    """Zvyšok po preložení sínusu známej frekvencie (najmenšie štvorce, váhy Hann) v dB."""
    n = po - od
    w = [0.5 - 0.5 * math.cos(2 * math.pi * i / n) for i in range(n)]
    c = [math.cos(2 * math.pi * f * (od + i) / FS) for i in range(n)]
    s = [math.sin(2 * math.pi * f * (od + i) / FS) for i in range(n)]
    scc = sum(wi * ci * ci for wi, ci in zip(w, c))
    sss = sum(wi * si * si for wi, si in zip(w, s))
    scs = sum(wi * ci * si for wi, ci, si in zip(w, c, s))
    syc = sum(wi * y[od + i] * c[i] for i, wi in enumerate(w))
    sys_ = sum(wi * y[od + i] * s[i] for i, wi in enumerate(w))
    det = scc * sss - scs * scs
    a = (syc * sss - sys_ * scs) / det
    b = (sys_ * scc - syc * scs) / det
    chyba = sum(wi * (y[od + i] - a * c[i] - b * s[i]) ** 2 for i, wi in enumerate(w))
    signal = sum(wi * (a * c[i] + b * s[i]) ** 2 for i, wi in enumerate(w))
    return 10 * math.log10(max(chyba, 1e-300) / signal)


def ffmpeg(vstup, vystup, filter_):
    subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-i", str(vstup), "-af", filter_,
                    "-c:a", "pcm_f32le", str(vystup)], check=True)


def ffmpeg_ebur128(vstup):
    r = subprocess.run(["ffmpeg", "-hide_banner", "-nostats", "-i", str(vstup), "-af", "ebur128=peak=true",
                        "-f", "null", "-"], capture_output=True, text=True, check=True).stderr
    suhrn = r[r.rfind("Summary:"):]
    i = float(re.search(r"I:\s+(-?[\d.]+) LUFS", suhrn).group(1))
    tp = float(re.search(r"Peak:\s+(-?[\d.]+) dBFS", suhrn).group(1))
    return i, tp


def nas_meraj(program, vstup):
    r = subprocess.run([program, "meraj", str(vstup)], capture_output=True, text=True, check=True).stdout
    p = dict(x.split("=", 1) for x in r.split())
    return float(p["I"]) if p["I"] != "-" else None, float(p["TP"])


def main():
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    program, d = sys.argv[1], Path(sys.argv[2])
    d.mkdir(parents=True, exist_ok=True)
    riadky, ok = [], True

    def vysledok(meno, nase, ich, splnene, poznamka=""):
        nonlocal ok
        ok &= splnene
        riadky.append(f"| {meno} | {nase} | {ich} | {'✅' if splnene else '❌'} {poznamka} |")

    # 1. hlasitosť a skutočná špička
    a = 10 ** (-23 / 20)
    s = sinus(1000, a, 20 * FS)
    zapis_wav(d / "ebu.wav", 2, [x for v in s for x in (v, v)])
    (ni, ntp), (fi, ftp) = nas_meraj(program, d / "ebu.wav"), ffmpeg_ebur128(d / "ebu.wav")
    vysledok("1 kHz −23 dBFS: hlasitosť I", f"{ni:.2f} LUFS", f"{fi:.2f} LUFS", abs(ni - fi) <= 0.2 and abs(ni + 23) <= 0.1)
    s = sinus(12_000, 0.5, 4 * FS, math.pi / 4)
    zapis_wav(d / "tp.wav", 2, [x for v in s for x in (v, v)])
    (_, ntp), (_, ftp) = nas_meraj(program, d / "tp.wav"), ffmpeg_ebur128(d / "tp.wav")
    pravda = 20 * math.log10(0.5)
    vysledok("12 kHz, fáza 45°: skutočná špička (pravda −6,02 dBTP)", f"{ntp:.2f} dBTP", f"{ftp:.2f} dBTP",
             abs(ntp - pravda) <= 0.3 and abs(ntp - pravda) <= abs(ftp - pravda))

    # 2. a 3. preladenie sínusu
    zapis_wav(d / "s440.wav", 1, sinus(440, 0.5, 4 * FS))
    subprocess.run([program, "tempo", str(d / "s440.wav"), str(d / "nas_tempo.wav")], check=True)
    ffmpeg(d / "s440.wav", d / "rb_tempo.wav", f"rubberband=pitch={POMER:.9f}:pitchq=quality:window=long:transients=smooth")
    _, nt = citaj_wav(d / "nas_tempo.wav")
    _, rt = citaj_wav(d / "rb_tempo.wav")
    zn, zr = zvysok_db(nt, 432, FS, 3 * FS), zvysok_db(rt, 432, FS, 3 * FS)
    vysledok("440 → 432 Hz, zachované tempo: zvyšok", f"{zn:.1f} dB", f"{zr:.1f} dB (rubberband)", zn <= -90 and zn <= zr)
    vysledok("440 → 432 Hz, zachované tempo: dĺžka", f"{len(nt)} vz.", f"{len(rt)} vz.", abs(len(nt) - 4 * FS) <= 2)
    subprocess.run([program, "verne", str(d / "s440.wav"), str(d / "nas_verne.wav")], check=True)
    cela = round(FS * POMER)
    ffmpeg(d / "s440.wav", d / "ff_verne.wav", f"asetrate={cela},aresample={FS}")
    _, nv = citaj_wav(d / "nas_verne.wav")
    _, fv = citaj_wav(d / "ff_verne.wav")
    zn, zf = zvysok_db(nv, 432, FS, 3 * FS), zvysok_db(fv, 440 * cela / FS, FS, 3 * FS)
    vysledok("440 → 432 Hz, verné (prevzorkovanie): zvyšok", f"{zn:.1f} dB", f"{zf:.1f} dB (asetrate+aresample)",
             zn <= -100 and zn <= zf + 3)

    # 4. úder v tichu – predozvena
    x = [0.0] * (3 * FS)
    stav = 12345
    for i in range(240):
        stav = (stav * 6364136223846793005 + 1) % (1 << 64)
        x[FS + i] = ((stav >> 40) / (1 << 24) * 2 - 1) * 0.8 * math.exp(-i / 40)
    zapis_wav(d / "uder.wav", 1, x)
    subprocess.run([program, "tempo", str(d / "uder.wav"), str(d / "nas_uder.wav")], check=True)
    ffmpeg(d / "uder.wav", d / "rb_uder.wav", f"rubberband=pitch={POMER:.9f}:pitchq=quality:transients=crisp")

    def predozvena(y):
        e = lambda v: sum(t * t for t in v) or 1e-300  # noqa: E731
        return 10 * math.log10(e(y[FS - 4096:FS - 100]) / e(y[FS - 200:FS + 800]))

    _, nu = citaj_wav(d / "nas_uder.wav")
    _, ru = citaj_wav(d / "rb_uder.wav")
    pn, pr = predozvena(nu), predozvena(ru)
    vysledok("úder v tichu: predozvena (85 ms pred úderom)", f"{pn:.1f} dB", f"{pr:.1f} dB (rubberband)", pn <= -90 and pn <= pr)

    print("| Skúška | LÝRA (lyra-ladenie) | FFmpeg | Výsledok |")
    print("|---|---|---|---|")
    print("\n".join(riadky))
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
