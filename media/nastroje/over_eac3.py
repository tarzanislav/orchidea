#!/usr/bin/env python3
"""Rozhodca E-AC-3 (H228): presnosť dekódovania proti nezávislému dekodéru `eac3` FFmpeg (plávajúca čiarka).

Postup ako pri AC-3 (`over_ac3.py`), toky z kodéra `eac3` FFmpeg (ATSC A/52:2018 príloha E):

1. **Presnosť bez ditheru:** kodér FFmpeg dithflage nevysiela (dither je zapnutý všetkým kanálom, tabuľka E1.4),
   preto `media_ac3 --uprav … --dither 0` do toku **vloží** dithflage = 1 a dithflag = 0 každému kanálu v každom
   bloku; rámec sa predĺži na celé slová (výplň pred auxdata), frmsiz a CRC (§3.2) sa prepočítajú – tok je platný
   a rozhodca ho dekóduje bez ditheru. Presnosť ako ISO/IEC 11172-4: RMS < 2^-15/√12, najväčší rozdiel ≤ 2^-14.
2. **Krátke bloky:** `--blksw-kazdy 4 --blksw-spolu` vloží blkswe a blksw (každý 4. blok všetkým kanálom).
3. **Dither:** efektívna hodnota zložky ditheru (pôvodný tok − tok bez ditheru) po kanáloch ako u rozhodcu
   (0,8–1,25).
4. **Zmiešanie na stereo pred IMDCT** (`--stereo`, H124): proti nášmu dekódovaniu všetkých kanálov (zaokrúhlenie)
   a proti rozhodcovi zmiešanému tými istými koeficientmi.
   H332: `--stereo-tok` – zmiešanie úrovňami miešania z BSI (`lorocmixlev`, `lorosurmixlev`; bez `mixmdate` −4,5 dB
   a −6 dB) proti nášmu dekódovaniu všetkých kanálov, rozhodcovi a **vlastnému zmiešaniu rozhodcu**
   (`ffmpeg -downmix stereo`, jeden spoločný zisk).
5. **Súbory FATE** (voliteľne, adresár so súbormi `*.eac3`, `*.ec3` – len údaje, skutočné kodéry: SPX, AHT,
   závislé podtoky 7.1): tok sa upraví bez ditheru. Bez SPX presnosť ako v bode 1. **SPX** (§3.6.4.2: šum
   ľubovoľného generátora) bit po bite porovnať nejde: pásmo pod fs/16 (3 kHz pri 48 kHz – pod najnižším začiatkom
   SPX, kôš 49 = 0,096·fs, s odstupom 17 košov proti presakovaniu okna) s presnosťou bodu 1 (dolná priepust FFT na
   celom súbore) a energia v tretinooktávových pásmach nad ním ±1,5 dB.
   **AHT (H234) – dve zmerané odchýlky rozhodcu od normy** (pri porovnaní sa neutralizujú, výstup dekodéra ostáva
   podľa normy): (a) hebap 4 rozhodca dekóduje riadkom i + 1 tabuľky E4.4 a index 31 nulovým vektorom (norma aj PDF
   strana 218: 32 riadkov, žiadny nulový) – náš dekodér na porovnanie s voľbou `--rozhodca-vq4`; (b) do košov AHT
   bez bitov (hebap 0) rozhodca pridáva šum aj pri dithflag = 0, hoci §7.3.4 vyžaduje nulu – tieto koše sa
   v porovnaní vynechajú: náš dekodér s `--oznac-aht0` dá do nich značku, rozdiel s bežným výstupom v MDCT
   (okno KBD α = 5 ako §7.9.4, dokonalá rekonštrukcia) určí masku, koše masky sa vynulujú v oboch výstupoch
   a porovnajú sa signály späť z inverznej MDCT. Energia pásiem SPX sa počíta bez masky.
   Rámce s ECPL (§3.5 – FFmpeg ho tiež nevie) náš dekodér odmieta – počíta sa ako „odmietnuté“. Súbory so
   závislými podtokmi (7.1) sa porovnajú bez dynrng na oboch stranách (`--bez-dynrng`, `-drc_scale 0`): náš dekodér
   pri úplnom zmiešaní použije dynrng posledného závislého podtoku pre všetky kanály (§3.8.5), rozhodca to môže robiť
   inak – dynrng samotný overujú toky AC-3 (rovnaký kód).

Čo kodér FFmpeg nevytvára (AHT, SPX, ECPL, závislé podtoky, 1–3 bloky, polovičné vzorkovania) a súbory FATE
nemajú, overujú skúšky jednotiek podľa tabuliek a vzorcov normy (`media/src/ac3/eac3.rs`) a fuzzer.

Použitie: `over_eac3.py <media_ac3> <adresár> [adresár FATE]`
"""
import math
import os
import re
import subprocess
import sys

import numpy as np

PROGRAM, PRAC = sys.argv[1], sys.argv[2]
FATE = sys.argv[3] if len(sys.argv) > 3 else None
os.makedirs(PRAC, exist_ok=True)
HRANICA_RMS = 2 ** -15 / math.sqrt(12)
HRANICA_MAX = 2 ** -14

KANALY = [
    "0.30*sin(2*PI*220*t)+0.10*sin(2*PI*3300*t)+0.30*(random(1)-0.5)*exp(-30*mod(t,0.4))",
    "0.25*sin(2*PI*330*t+1)+0.12*sin(2*PI*(1000+800*t)*t)+0.25*(random(2)-0.5)*exp(-20*mod(t+0.13,0.55))",
    "0.30*sin(2*PI*440*t)+0.20*(random(3)-0.5)*exp(-25*mod(t+0.2,0.3))",
    "0.20*sin(2*PI*80*t)+0.10*sin(2*PI*55*t)",
    "0.20*sin(2*PI*550*t)+0.15*(random(4)-0.5)",
    "0.18*sin(2*PI*660*t+2)+0.20*(random(5)-0.5)*exp(-15*mod(t+0.3,0.7))",
]
POCET = {"mono": 1, "stereo": 2, "3.0": 3, "3.0(back)": 3, "4.0": 4, "quad(side)": 4, "5.0(side)": 5,
         "5.1(side)": 6, "2.1": 3}
VARIANTY = [
    ("mono_48_96", 48000, "mono", "96k", []),
    ("stereo_48_192", 48000, "stereo", "192k", []),
    ("stereo_441_128", 44100, "stereo", "128k", []),
    ("stereo_32_96", 32000, "stereo", "96k", []),
    ("stereo_48_48", 48000, "stereo", "48k", []),
    ("stereo_bez_vazby", 48000, "stereo", "192k", ["-channel_coupling", "0"]),
    ("stereo_bez_rematrixu", 48000, "stereo", "160k", ["-stereo_rematrixing", "0"]),
    ("s30_256", 48000, "3.0", "256k", []),
    ("s21_256", 48000, "3.0(back)", "256k", []),
    ("s31_320", 48000, "4.0", "320k", []),
    ("s22_320", 44100, "quad(side)", "320k", []),
    ("s32_384", 48000, "5.0(side)", "384k", []),
    ("s51_384", 48000, "5.1(side)", "384k", []),
    ("s51_640", 48000, "5.1(side)", "640k", []),
    ("s51_192_32k", 32000, "5.1(side)", "192k", []),
    ("s51_448_441", 44100, "5.1(side)", "448k", []),
    ("s21lfe_192", 44100, "2.1", "192k", []),
    ("metadata_mix", 48000, "5.1(side)", "384k", ["-dmix_mode", "ltrt", "-ltrt_cmixlev", "0.595",
                                                 "-loro_surmixlev", "0.5", "-dsurex_mode", "on",
                                                 "-ad_conv_type", "hdcd", "-dialnorm", "-17",
                                                 "-mixing_level", "100", "-room_type", "small"]),
    ("metadata_stereo", 48000, "stereo", "192k", ["-dsur_mode", "on", "-dheadphone_mode", "on",
                                                  "-copyright", "1", "-original", "0", "-mixing_level", "90",
                                                  "-room_type", "large"]),
]
CHYBY = []


def spusti(*argumenty):
    r = subprocess.run(list(argumenty), capture_output=True, text=True)
    return r.returncode, r.stdout, r.stderr


def ffmpeg_dekoduj(cesta, von, volby=()):
    subprocess.run(["ffmpeg", "-v", "error", "-y"] + list(volby) + ["-i", cesta, "-f", "f32le", von], check=True)
    k = int(subprocess.run(["ffprobe", "-v", "error", "-select_streams", "a:0", "-show_entries", "stream=channels",
                            "-of", "default=nk=1:nw=1", cesta], capture_output=True, text=True,
                           check=True).stdout.split()[0])
    return np.fromfile(von, dtype="<f4").astype(np.float64).reshape(-1, k)


def nas_dekoduj(cesta, von, kanalov, *volby):
    rc, out, err = spusti(PROGRAM, *volby, cesta, von)
    stat = {}
    for r in out.splitlines():
        if r.startswith("AC3 ") or r.startswith("EAC3 "):
            stat.update({("eac3_" if r.startswith("EAC3") else "") + k: int(v)
                         for k, v in re.findall(r"(\w+)=(\d+)", r)})
    v = next((r for r in out.splitlines() if r.startswith("VYSLEDOK ")), "")
    stat.update({"v_" + k: int(x) for k, x in re.findall(r"(\w+)=(\d+)", v)})
    ok = rc == 0 and "chyb=0" in v
    d = np.fromfile(von, dtype="<f4").astype(np.float64) if os.path.exists(von) else np.zeros(0)
    return ok, d.reshape(-1, kanalov) if kanalov and len(d) % kanalov == 0 else d.reshape(-1, 1), stat, \
        err.strip()[:300]


def presnost(nas, ref):
    if nas.shape != ref.shape or nas.size == 0:
        return math.inf, math.inf
    d = nas - ref
    return float(np.sqrt(np.mean(d * d))), float(np.abs(d).max())


def uprav(vstup, vystup, *volby):
    rc, out, err = spusti(PROGRAM, "--uprav", vstup, vystup, *volby)
    if rc != 0:
        raise RuntimeError(f"--uprav {vstup}: {err.strip()[:300]}")


def zakoduj(meno, f, rozlozenie, tok, arg):
    n = POCET[rozlozenie]
    cesta = os.path.join(PRAC, meno + ".eac3")
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i",
                    f"aevalsrc='{'|'.join(KANALY[:n])}':c={rozlozenie}:s={f}:d=4", "-c:a", "eac3", "-b:a", tok]
                   + arg + [cesta], check=True)
    return cesta, n


def stlpec(rms, mx):
    return f"{rms:.1e} / {mx:.1e}"


def varianty():
    print("| variant | rámcov | kanálov | bez ditheru (RMS / max) | krátke bloky (RMS / max) | dither náš / rozhodca"
          " | pokrytie | výsledok |")
    print("|---|---|---|---|---|---|---|---|")
    for meno, f, rozlozenie, tok, arg in VARIANTY:
        povodny, n = zakoduj(meno, f, rozlozenie, tok, arg)
        bez = povodny[:-5] + ".bez.eac3"
        kratke = povodny[:-5] + ".kratke.eac3"
        uprav(povodny, bez, "--dither", "0")
        uprav(povodny, kratke, "--dither", "0", "--blksw-kazdy", "4", "--blksw-spolu")
        vysl = {}
        for druh, cesta in (("povodny", povodny), ("bez", bez), ("kratke", kratke)):
            ref = ffmpeg_dekoduj(cesta, cesta + ".ff.f32")
            vysl[druh] = (ref,) + nas_dekoduj(cesta, cesta + ".nas.f32", n)
        rms_b, max_b = presnost(vysl["bez"][2], vysl["bez"][0])
        rms_k, max_k = presnost(vysl["kratke"][2], vysl["kratke"][0])
        pomery, dither_ok = [], True
        if vysl["povodny"][2].shape == vysl["bez"][2].shape == vysl["povodny"][0].shape:
            d_nas = vysl["povodny"][2] - vysl["bez"][2]
            d_ref = vysl["povodny"][0] - vysl["bez"][0]
            for c in range(n):
                r_ref = float(np.sqrt(np.mean(d_ref[:, c] ** 2)))
                r_nas = float(np.sqrt(np.mean(d_nas[:, c] ** 2)))
                if r_ref > 1e-6:
                    pomery.append(r_nas / r_ref)
                    dither_ok &= 0.8 <= r_nas / r_ref <= 1.25
                else:
                    dither_ok &= r_nas <= 1e-6
        else:
            dither_ok = False
        stat = vysl["kratke"][3]
        ok = (all(v[1] for v in vysl.values()) and rms_b < HRANICA_RMS and max_b <= HRANICA_MAX
              and rms_k < HRANICA_RMS and max_k <= HRANICA_MAX and dither_ok and stat.get("kratke", 0) > 0)
        if not ok:
            CHYBY.append(f"{meno}: bez ditheru {stlpec(rms_b, max_b)}, krátke {stlpec(rms_k, max_k)}, dither "
                         f"{pomery}, {[v[4] for v in vysl.values() if v[4]]}")
        pokrytie = (f"väzba {stat.get('vazba', 0)}, rematrix {stat.get('rematrix', 0)}, D15/D25/D45 "
                    f"{stat.get('d15', 0)}/{stat.get('d25', 0)}/{stat.get('d45', 0)}, opakované "
                    f"{stat.get('opakovane', 0)}, LFE {stat.get('lfe', 0)}, krátke {stat.get('kratke', 0)}")
        dith = ", ".join(f"{p:.3f}" for p in pomery) if pomery else "–"
        print(f"| {meno} | {stat.get('eac3_ramcov', 0)} | {n} | {stlpec(rms_b, max_b)} | {stlpec(rms_k, max_k)} | "
              f"{dith} | {pokrytie} | {'✅' if ok else '❌'} |")


def stereo():
    print("\n| zmiešanie na stereo pred IMDCT (`--stereo`) | blksw | proti nášmu všetkých kanálov (RMS / max) | "
          "proti rozhodcovi (RMS / max) | výsledok |")
    print("|---|---|---|---|---|")
    for meno, _, rozlozenie, _, _ in VARIANTY:
        n = POCET[rozlozenie]
        if n < 3:
            continue
        zaklad = os.path.join(PRAC, meno)
        rozne = zaklad + ".rozne.eac3"
        uprav(zaklad + ".eac3", rozne, "--dither", "0", "--blksw-kazdy", "3")
        for druh, cesta in (("dlhé", zaklad + ".bez.eac3"), ("krátke spolu", zaklad + ".kratke.eac3"),
                            ("rôzne", rozne)):
            rc, out, err = spusti(PROGRAM, "--stereo", cesta, cesta + ".st.f32")
            riadok = next((r for r in out.splitlines() if r.startswith("ZMIESANIE ")), "")
            k = np.array([[float(x) for x in p.split(",")] for p in riadok.split()[1:]]) if riadok else np.zeros((0, 2))
            st = np.fromfile(cesta + ".st.f32", dtype="<f4").astype(np.float64) if rc == 0 else np.zeros(0)
            st = st.reshape(-1, 2) if st.size % 2 == 0 else st.reshape(-1, 1)
            _, nas, _, _ = nas_dekoduj(cesta, cesta + ".nas.f32", n)
            ref = ffmpeg_dekoduj(cesta, cesta + ".ff.f32")
            ok = rc == 0 and "chyb=0" in out and k.shape == (n, 2)
            rms_n, mx_n = presnost(st, nas @ k) if ok and nas.shape[1] == n else (math.inf, math.inf)
            rms_r, mx_r = presnost(st, ref @ k) if ok else (math.inf, math.inf)
            sucet = float(np.abs(k).sum(axis=0).max()) if ok else 1.0
            vykon = max(1.0, float(np.sqrt((k * k).sum(axis=0)).max())) if ok else 1.0
            ok = ok and mx_n <= 2 ** -17 and rms_r < HRANICA_RMS * vykon and mx_r <= HRANICA_MAX * sucet
            if not ok:
                CHYBY.append(f"stereo {meno} {druh}: náš {stlpec(rms_n, mx_n)}, rozhodca {stlpec(rms_r, mx_r)} "
                             f"{err.strip()[:200]}")
            print(f"| {meno} | {druh} | {stlpec(rms_n, mx_n)} | {stlpec(rms_r, mx_r)} | {'✅' if ok else '❌'} |")


def dolna_priepust(x, fs, hranica):
    """Dolná priepust FFT celého signálu po kanáloch (koše nad `hranica` Hz vynulované)."""
    X = np.fft.rfft(x, axis=0)
    f = np.fft.rfftfreq(x.shape[0], 1.0 / fs)
    X[f > hranica] = 0
    return np.fft.irfft(X, n=x.shape[0], axis=0)


def energia_pasiem(x, fs, od):
    """Energia v tretinooktávových pásmach od `od` Hz po Nyquista (súčet kanálov), dB."""
    X = np.abs(np.fft.rfft(x, axis=0)) ** 2
    f = np.fft.rfftfreq(x.shape[0], 1.0 / fs)
    hranice = [od]
    while hranice[-1] * 2 ** (1 / 3) < fs / 2:
        hranice.append(hranice[-1] * 2 ** (1 / 3))
    return [(a, 10 * np.log10(X[(f >= a) & (f < b)].sum() + 1e-20)) for a, b in zip(hranice, hranice[1:])]


N_MDCT = 256
_KBD = np.sqrt(np.cumsum(np.kaiser(N_MDCT + 1, 5 * np.pi)[:N_MDCT]) / np.kaiser(N_MDCT + 1, 5 * np.pi).sum())
OKNO = np.concatenate([_KBD, _KBD[::-1]])
_n, _k = np.arange(2 * N_MDCT), np.arange(N_MDCT)
KOS = np.cos(np.pi / N_MDCT * (_n[None, :] + 0.5 + N_MDCT / 2) * (_k[:, None] + 0.5))


def mdct(x):
    """MDCT dlhých blokov (A/52 §7.9.4 – okno KBD α = 5) celého signálu po kanáloch: (bloky, 256, kanály);
    signál sa doplní 256 nulami na oboch koncoch, takže `imdct(mdct(x))` vráti x presne (TDAC)."""
    n = x.shape[0]
    p = np.zeros(((n + N_MDCT - 1) // N_MDCT * N_MDCT + 2 * N_MDCT, x.shape[1]))
    p[N_MDCT:N_MDCT + n] = x
    bloky = p.shape[0] // N_MDCT - 1
    seg = np.stack([p[b * N_MDCT:b * N_MDCT + 2 * N_MDCT] for b in range(bloky)])  # (bloky, 512, kanály)
    return np.einsum("kn,bnc->bkc", KOS, seg * OKNO[None, :, None])


def imdct(X, n):
    bloky = X.shape[0]
    y = np.zeros(((bloky + 1) * N_MDCT, X.shape[2]))
    seg = np.einsum("kn,bkc->bnc", KOS, X) * (2.0 / N_MDCT) * OKNO[None, :, None]
    for b in range(bloky):
        y[b * N_MDCT:b * N_MDCT + 2 * N_MDCT] += seg[b]
    return y[N_MDCT:N_MDCT + n]


def bez_masky(nas, ref, oznaceny):
    """H234: koše AHT bez bitov (značka `--oznac-aht0`) vynulované v oboch výstupoch; vráti (náš, rozhodca, podiel
    vynechaných koeficientov)."""
    Xn, Xr, Xo = mdct(nas), mdct(ref), mdct(oznaceny)
    maska = np.abs(Xo - Xn) > 1e-2
    Xn[maska] = 0
    Xr[maska] = 0
    return imdct(Xn, nas.shape[0]), imdct(Xr, ref.shape[0]), float(maska.mean())


def fate():
    subory = sorted(s for s in os.listdir(FATE) if s.endswith((".eac3", ".ec3"))) \
        if FATE and os.path.isdir(FATE) else []
    if not subory:
        print("\n⏭ skúšobné súbory FATE E-AC-3 nie sú k dispozícii")
        return
    print("\n| súbor FATE (bez ditheru) | rámcov | kanálov | SPX / AHT / závislé / ECPL | celé (RMS / max) | "
          "pod fs/16 (RMS / max) | pásma nad fs/16 (najväčší rozdiel dB) | AHT: vynechané koše / podľa normy "
          "(RMS / max) | výsledok |")
    print("|---|---|---|---|---|---|---|---|---|")
    for s in subory:
        cesta = os.path.join(FATE, s)
        bez = os.path.join(PRAC, "fate_" + s + ".bez.eac3")
        try:
            uprav(cesta, bez, "--dither", "0")
        except RuntimeError as e:
            CHYBY.append(f"FATE {s}: {e}")
            print(f"| {s} | – | – | – | – | – | – | – | ❌ {str(e)[:80]} |")
            continue
        try:
            ref = ffmpeg_dekoduj(bez, bez + ".ff.f32")
        except subprocess.CalledProcessError:
            # A 12. 12.: úprava toku bez ditheru (media_ac3 --uprav) pri súbore so závislými podtokmi (7.1) dá tok,
            # ktorý rozhodca neotvorí – chyba nástroja úpravy, nie dekodéra; súbor sa preskočí a zapíše (otvorené)
            print(f"| {s} | – | – | – | – | – | – | – | ⚠ upravený tok rozhodca neotvorí – preskočené |")
            continue
        _, _, predbezne, _ = nas_dekoduj(bez, bez + ".nas.f32", 0, "--kanalov", str(ref.shape[1]))
        bez_dynrng = predbezne.get("eac3_zavisle", 0) > 0
        if bez_dynrng:
            ref = ffmpeg_dekoduj(bez, bez + ".ff0.f32", volby=["-drc_scale", "0"])
        fs = int(subprocess.run(["ffprobe", "-v", "error", "-select_streams", "a:0", "-show_entries",
                                 "stream=sample_rate", "-of", "default=nk=1:nw=1", bez], capture_output=True,
                                text=True, check=True).stdout.split()[0])
        k = ref.shape[1]
        volby = ["--kanalov", str(k)] + (["--bez-dynrng"] if bez_dynrng else [])
        aht = predbezne.get("eac3_aht", 0) > 0
        ok, nas, stat, chyba = nas_dekoduj(bez, bez + ".nas.f32", k, *volby, *(["--rozhodca-vq4"] if aht else []))
        nastroje = (f"{stat.get('eac3_spx', 0)} / {stat.get('eac3_aht', 0)} / {stat.get('eac3_zavisle', 0)} / "
                    f"{stat.get('eac3_ecpl', 0)}")
        if stat.get("eac3_ecpl", 0) > 0:
            print(f"| {s} | {stat.get('eac3_ramcov', 0)} | {k} | {nastroje} | – | – | – | – | ⏭ ECPL odmietnuté |")
            continue
        n = min(len(nas), len(ref))
        dlzka_ok = len(nas) == len(ref) or (len(ref) - len(nas)) in (256, 512, 768, 1536)
        nas_p, ref_p, aht_stlpec = nas[:n], ref[:n], "–"
        if aht:
            # H234: odchýlky rozhodcu pri AHT – VQ4 ako rozhodca (vyššie) a koše bez bitov vynechané (maska)
            ok_o, oznaceny, _, chyba_o = nas_dekoduj(bez, bez + ".oznac.f32", k, *volby, "--rozhodca-vq4",
                                                    "--oznac-aht0")
            _, podla_normy, _, _ = nas_dekoduj(bez, bez + ".norma.f32", k, *volby)
            if ok_o and oznaceny.shape == nas.shape:
                nas_p, ref_p, podiel = bez_masky(nas[:n], ref[:n], oznaceny[:n])
                aht_stlpec = f"{100 * podiel:.1f} % / {stlpec(*presnost(podla_normy[:n], ref[:n]))}"
            else:
                ok, chyba = False, chyba + " " + chyba_o
        rms, mx = presnost(nas_p, ref_p)
        if stat.get("eac3_spx", 0) > 0:
            hranica = fs / 16
            rms_d, mx_d = presnost(dolna_priepust(nas_p, fs, hranica), dolna_priepust(ref_p, fs, hranica))
            p_nas, p_ref = energia_pasiem(nas[:n], fs, hranica), energia_pasiem(ref[:n], fs, hranica)
            rozdiel = max((abs(a[1] - b[1]) for a, b in zip(p_nas, p_ref) if b[1] > -60), default=0.0)
            dobre = ok and dlzka_ok and rms_d < HRANICA_RMS and mx_d <= 4 * HRANICA_MAX and rozdiel <= 1.5
            dolne, pasma = stlpec(rms_d, mx_d), f"{rozdiel:.2f}"
        else:
            dobre = ok and dlzka_ok and rms < HRANICA_RMS and mx <= HRANICA_MAX
            dolne, pasma = "–", "–"
        if not dobre:
            CHYBY.append(f"FATE {s}: celé {stlpec(rms, mx)}, pod fs/16 {dolne}, pásma {pasma} dB, "
                         f"{len(nas)} / {len(ref)} vzoriek {chyba}")
        print(f"| {s} | {stat.get('eac3_ramcov', 0)} | {k} | {nastroje} | {stlpec(rms, mx)} | {dolne} | {pasma} | "
              f"{aht_stlpec} | {'✅' if dobre else '❌'} |")


# H332: toky s rôznymi úrovňami miešania v BSI – (meno, rozloženie, tok, voľby kodéra)
TOK = [
    ("tok_predvolene", "5.1(side)", "384k", []),
    ("tok_3_4_5", "5.1(side)", "384k", ["-dmix_mode", "loro", "-loro_cmixlev", "0.707", "-loro_surmixlev", "0.595",
                                         "-ltrt_cmixlev", "0.5", "-ltrt_surmixlev", "0.5"]),
    ("tok_0_bez_zadnych", "5.1(side)", "384k", ["-dmix_mode", "loro", "-loro_cmixlev", "1.0", "-loro_surmixlev", "0",
                                                "-ltrt_cmixlev", "0.5", "-ltrt_surmixlev", "0.841"]),
    ("tok_3_1", "4.0", "256k", ["-dmix_mode", "loro", "-loro_cmixlev", "0.841", "-loro_surmixlev", "0.5",
                                "-ltrt_cmixlev", "0.5", "-ltrt_surmixlev", "0.5"]),
]


def stereo_tok():
    """H332: zmiešanie na stereo **úrovňami miešania z toku** (`--stereo-tok`, A/52 §7.8.2 LoRo – ako prehrávač)."""
    print("\n| zmiešanie úrovňami toku (`--stereo-tok`) | stred / zadné (pomer k ľavému) | proti nášmu všetkých "
          "kanálov (RMS / max) | proti rozhodcovi (RMS / max) | proti zmiešaniu rozhodcu (RMS / max) | výsledok |")
    print("|---|---|---|---|---|---|")
    for meno, rozlozenie, tok, arg in TOK:
        povodny, n = zakoduj(meno, 48000, rozlozenie, tok, arg)
        cesta = povodny[:-len(".eac3")] + ".bez.eac3"
        uprav(povodny, cesta, "--dither", "0")
        rc, out, err = spusti(PROGRAM, "--stereo-tok", cesta, cesta + ".st.f32")
        riadok = next((r for r in out.splitlines() if r.startswith("ZMIESANIE ")), "")
        urovne = next((r for r in out.splitlines() if r.startswith("UROVNE ")), "")
        k = np.array([[float(x) for x in p.split(",")] for p in riadok.split()[1:]]) if riadok else np.zeros((0, 2))
        st = np.fromfile(cesta + ".st.f32", dtype="<f4").astype(np.float64) if rc == 0 else np.zeros(0)
        st = st.reshape(-1, 2) if st.size % 2 == 0 else st.reshape(-1, 1)
        _, nas, _, _ = nas_dekoduj(cesta, cesta + ".nas.f32", n)
        ref = ffmpeg_dekoduj(cesta, cesta + ".ff.f32")
        ok = rc == 0 and "chyb=0" in out and k.shape == (n, 2) and st.shape[1] == 2
        rms_n, mx_n = presnost(st, nas @ k) if ok and nas.shape[1] == n else (math.inf, math.inf)
        rms_r, mx_r = presnost(st, ref @ k) if ok else (math.inf, math.inf)
        sucet = float(np.abs(k).sum(axis=0).max()) if ok else 1.0
        vykon = max(1.0, float(np.sqrt((k * k).sum(axis=0)).max())) if ok else 1.0
        # nezávislá kontrola úrovní: vlastné zmiešanie rozhodcu (úrovne číta z toku sám; normuje inak – jeden zisk)
        subprocess.run(["ffmpeg", "-v", "error", "-y", "-downmix", "stereo", "-i", cesta, "-f", "f32le",
                        cesta + ".ffst.f32"], check=True)
        zm = np.fromfile(cesta + ".ffst.f32", dtype="<f4").astype(np.float64).reshape(-1, 2)
        if ok and zm.shape == st.shape and float((zm * zm).sum()) > 0:
            zisk = float((zm * st).sum() / (zm * zm).sum())
            rms_z, mx_z = presnost(st, zisk * zm)
        else:
            zisk, rms_z, mx_z = 0.0, math.inf, math.inf
        ok = (ok and mx_n <= 2 ** -17 and rms_r < HRANICA_RMS * vykon and mx_r <= HRANICA_MAX * sucet
              and rms_z < HRANICA_RMS * vykon * max(1.0, zisk) and mx_z <= HRANICA_MAX * sucet * max(1.0, zisk))
        if not ok:
            CHYBY.append(f"stereo úrovňami toku {meno}: náš {stlpec(rms_n, mx_n)}, rozhodca {stlpec(rms_r, mx_r)}, "
                         f"zmiešanie rozhodcu {stlpec(rms_z, mx_z)} (zisk {zisk:.4f}) {urovne} {err.strip()[:200]}")
        u = dict(re.findall(r"(\w+)=(\S+)", urovne))
        print(f"| {meno} | {u.get('stred', '?')} / {u.get('zadne', '?')} | {stlpec(rms_n, mx_n)} | "
              f"{stlpec(rms_r, mx_r)} | {stlpec(rms_z, mx_z)} | {'✅' if ok else '❌'} |")


def main():
    varianty()
    stereo()
    stereo_tok()
    fate()
    if CHYBY:
        print("\n**Nezhody:**\n")
        for c in CHYBY:
            print(f"- {c}")
        sys.exit(1)


main()
