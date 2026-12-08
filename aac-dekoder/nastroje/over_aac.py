#!/usr/bin/env python3
"""Rozhodca dekodéra AAC (D4c, pomocník P1): náš `aac_pcm` proti nezávislému dekodéru `aac` FFmpeg a vzorom ISO.

Len v CI, nie súčasť programu. FFmpeg je tu len rozhodca a zdroj skúšobných údajov (zásada projektu): kodér `aac`
FFmpeg zapíše toky, dekodér `aac` FFmpeg (plávajúca čiarka) dá vzorové PCM v f32 aj s16. Kód FFmpeg ani iných
dekodérov AAC sa nečíta. Len štandardná knižnica Pythonu (aj FFT na zarovnanie je vlastná).

**Rozhranie, ktoré implementuje vlákno D** – príklad `aac-dekoder/examples/aac_pcm.rs`:

    aac_pcm <vstup.aac> <výstup.f32>                     ADTS (synchronizačné slovo 0xFFF; ID 0 aj 1, s CRC aj bez)
    aac_pcm --loas <vstup.latm> <výstup.f32>             LOAS AudioSyncStream (0x2B7) s AudioMuxElement(1), teda
                                                         LATM; voliteľné – kód 3 = LATM číta až `media` (riadok ⏭)
    aac_pcm --asc <hex> --aul <vstup.aul> <výstup.f32>   surové prístupové jednotky (AU) s AudioSpecificConfig;
                                                         súbor AUL = opakovane [dĺžka AU: u32 big-endian][bajty AU]

- Výstup: prekladané f32 LE pri plnom rozsahu ±1,0, bez orezania na ±1,0; každá AU celá (1024 vzoriek na kanál),
  bez odstránenia oneskorenia kodéra; kanály v poradí prvkov raw_data_block (SCE/CPE/LFE tak, ako idú v toku).
- Stdout (v štýle `media_mpa`), počty v hranatých zátvorkách sú voliteľné – rozhodca ukáže, čo dostane:

      AAC aot=<n> ramcov=<AU> [sce= cpe= lfe= cce= pce= dse= fil= dlhe= start= kratke= stop= kbd= ms= is= pns= tns= pulz=]
      ZVUK kanalov=<n> frekvencia=<Hz> vzoriek=<na kanál>
      VYSLEDOK ramcov=<n> chyb=<n>

  Prvky raw_data_block; ICS podľa window_sequence (ONLY_LONG = dlhe, LONG_START, EIGHT_SHORT = kratke, LONG_STOP)
  a s window_shape = 1 (kbd); CPE s ms_mask_present ≠ 0 (ms); ICS aspoň s jedným pásmom intensity (is), PNS (pns),
  s tns_data_present (tns) a pulse_data_present (pulz).
- Návratový kód: 0 = dekódované (chybné AU sú v chyb=), 2 = zlé argumenty, 3 = nepodporovaný typ objektu alebo
  nástroj (Main, LTP, SBR, PS, LATM …), iný = zlyhanie. Kým príklad neexistuje, porovnanie sa preskočí (⏭).

**Hranice** (plný rozsah ±1,0; 1 LSB = 2^-15 pri 16 bitoch):

- f32 proti dekodéru `aac` FFmpeg – **presnosť K = 16** podľa ISO/IEC 14496-4 (Cor. 2, N5042; znenie citované
  v konferencii MPEG4IF mp4-tech, správy 2003-June/002269 a 2003-July/002452): RMS rozdielu < 2^-(K-1)/√12
  (= 0,289 LSB) a najväčší rozdiel ≤ 2^-(K-2) (= 2 LSB); K = 16 je predvolená úroveň. 3GPP TS 26.406 §5.1: pri
  K < 15 sa konformita AAC-LC tvrdiť nesmie. Vypíše sa aj dosiahnuté K (najväčšie K, pri ktorom platia obe
  podmienky; strop 24 = presnosť f32). Samokontrola zmeria, že dva dekodéry FFmpeg (`aac` a `aac_fixed`) sa
  zhodujú len na K = 15 – vlastný dekodér v plávajúcej čiarke má K = 16 proti `aac` dosiahnuť.
- s16: náš výstup zaokrúhlený rozhodcom (×32768, k najbližšiemu párnemu, orezanie na −32768…32767 – samokontrola
  overí, že to je presne prevod FFmpeg) proti výstupu s16 FFmpeg: najväčší rozdiel ≤ 1 LSB.
- Vzoriek presne ako rozhodca a posun 0 (normovaná vzájomná korelácia súčtu kanálov v prvých 8 rámcoch, ±3 rámce,
  vlastná FFT; pri tokoch ISO 16 rámcov, ±8 rámcov).
  M4A: náš dekodér dostane všetky AU, rozhodca dekóduje s `-ignore_editlist 1`; samokontrola overí, že výstup
  so zoznamom úprav je presne ADTS bez prvých 1024 vzoriek (oneskorenie kodéra) – to oreže až `media`.
- Poradie kanálov: rozhodca priradí kanály podľa najmenšieho rozdielu; pri konfigurácii 1–6 musí priradenie
  sedieť s poradím prvkov (ARIB STD-B32 časť 2, 5.2.3: C, L/R, Ls/Rs, LFE), inak stačí vzájomne jednoznačné.
- Pokrytie: riadky s nástrojom (krátke okná, TNS, PNS, intensity, M/S, PCE) – ak dekodér počet vypíše, musí byť
  > 0. Kodér FFmpeg krátke okná vynútiť nevie (vyvolajú ich prechody: kastanety, kliknutia); ostatné nástroje
  zapína voľba a rozhodca overí, že sa tok s nástrojom líši od toku bez neho (nástroj sa naozaj použil).
- Toky ISO/IEC 14496-26 (`--iso`): so 16-bitovým vzorom sa náš výstup zaokrúhli na 16 bitov (16-bitový výstup
  K = 16 zaručiť nevie – R. Sperschneider, mp4-tech 2006-December/007082), s 24-bitovým alebo f32 vzorom priamo;
  bez vzoru proti FFmpeg. Vypíše sa aj FFmpeg proti vzoru ISO (spoľahlivosť rozhodcu); FFmpeg aj náš dekodér
  dekódujú všetky AU (MP4 bez zoznamu úprav) a od nášho výstupu sa čaká rovnaký posun a rozdiel dĺžky proti vzoru
  ako u FFmpeg, ak FFmpeg so vzorom dosiahne K ≥ 16 (konvencia vzorov ISO sa tak zmeria, nehádže sa). Rozhoduje
  vzor ISO: nezhoda FFmpeg so vzorom je len upozornenie. Viackanálové toky majú vzor po kanáloch
  `<tok>_<f|s|b|l><nn>.wav` (predné, bočné, zadné, LFE); varianty DRC (`cut…`, `boost…`) sa nepoužijú.

**Sada**: 1, 2 a 6 kanálov pri 7,35–96 kHz (všetkých 13 frekvencií kodéra) v ADTS; nástroje (krátke okná pri
8/44,1/48/96 kHz, TNS, PNS, intensity, M/S, kodéry fast a twoloop, PCE pri 2.1/6.1/5.1, konfigurácie 3.0, 4.0,
5.0, 7.1, ADTS MPEG-2, nízky a vysoký tok, ticho, prebudenie nad ±1,0); kontajnery ADTS, M4A, MPEG-TS s ADTS,
MPEG-TS s LATM, LOAS/LATM (StreamMuxConfig každých 20 rámcov aj v každom). Kodér ANMR a informatívne Main a LTP
(mimo AAC-LC) len vtedy, ak ich kodér ešte má – FFmpeg 6.1 áno, FFmpeg 8.0 (Ubuntu 26.04 v CI) už nie (⏭).

Použitie: `over_aac.py <aac_pcm | -> <pracovný adresár> [--iso <adresár tokov>] [--media <media_mpa>]`
Návratový kód 0 = všetko sedí alebo sa preskočilo; 1 = nezhoda alebo chyba rozhodcu. Výstup je Markdown pre súhrn CI.
"""
import argparse
import array
import cmath
import concurrent.futures
import json
import math
import os
import random
import re
import struct
import subprocess
import sys
import time

ARG = argparse.ArgumentParser(description="Rozhodca dekodéra AAC")
ARG.add_argument("program", help="cesta k aac_pcm alebo - (dekodér ešte nie je)")
ARG.add_argument("prac", help="pracovný adresár")
ARG.add_argument("--iso", help="adresár s konformančnými tokmi ISO/IEC 14496-26 (D4-0)")
ARG.add_argument("--media", help="media_mpa (--kontajner) – AAC cez kontajnery a DekoderZvuku balíka media")
A = ARG.parse_args()
PROGRAM = A.program if A.program != "-" and os.path.isfile(A.program) and os.access(A.program, os.X_OK) else None
MEDIA = A.media if A.media and os.path.isfile(A.media) else None
PRAC = A.prac
os.makedirs(PRAC, exist_ok=True)

K_MIN = 16
# Toky ISO/IEC 14496-26, pri ktorých sa so vzorom nezhoduje náš dekodér ani FFmpeg (meranie H22, 5. 12. 2026;
# rámce sedia do bitu s tabuľkami N2203 a nepomôže žiadna hodnota TNS_MAX_BANDS) – len upozornenie, kým ich
# D nevysvetlí; ak sa FFmpeg so vzorom zhodne, platí znova ako chyba.
ZNAME_ISO = {
    "al14_64": "K 8, aj FFmpeg pod K 16 – rozbor D",
    "al14_88": "K 4, aj FFmpeg pod K 16 – rozbor D",
    "al14_96": "K 5, aj FFmpeg pod K 16 – rozbor D",
    "al07_88": "CCE, kanál 0 od rámca 283, aj FFmpeg – rozbor D",
    "al07_96": "CCE, kanál 0 od rámca 283, aj FFmpeg – rozbor D",
}
SKALA = 32768.0
CHYBY = []
UPOZORNENIA = []
ZACIATOK = time.monotonic()
# toky AAC-LC v ISO/IEC 14496-26: al<nastavenie>_<fs> (prieskum A6, #23) – rovnaký výber ako iso_pas.py
AAC_LC = re.compile(r"^al\d+_\d+", re.I)
# toky HE-AAC (SBR aj PS) – rovnaký výber ako iso_pas.py; porovnanie je informatívne, kým SBR_OVERENE = false
HE_AAC = re.compile(r"^al_sbr_", re.I)

# kanály s rôznym obsahom (priradenie kanálov musí byť jednoznačné): tóny, údery šumu, kliknutia; kanál 3 = LFE pri 5.1
ZMES = [
    "0.25*sin(2*PI*220*t)+0.30*(random(1)-0.5)*exp(-30*mod(t,0.4))+0.6*eq(mod(n,floor(s*0.29)),5)",
    "0.25*sin(2*PI*330*t+1)+0.25*(random(2)-0.5)*exp(-20*mod(t+0.13,0.55))",
    "0.30*sin(2*PI*440*t)+0.20*(random(3)-0.5)*exp(-25*mod(t+0.2,0.3))",
    "0.20*sin(2*PI*80*t)+0.10*sin(2*PI*55*t)",
    "0.20*sin(2*PI*550*t)+0.15*(random(4)-0.5)",
    "0.18*sin(2*PI*660*t+2)+0.20*(random(5)-0.5)*exp(-15*mod(t+0.3,0.7))",
    "0.15*sin(2*PI*770*t)+0.15*(random(6)-0.5)*exp(-40*mod(t+0.1,0.45))",
    "0.15*sin(2*PI*990*t+1)+0.10*(random(7)-0.5)",
]
# kastanety: ostrý nástup šumu a rezonancie 1,9–2,6 kHz po tichu, nepravidelne; kliknutia (jedna vzorka) – EIGHT_SHORT
KASTANETY = [
    "(0.6*(random(1)-0.5)+0.4*sin(2*PI*2400*t))*exp(-90*mod(t,0.183))+0.8*eq(mod(n,floor(s*0.29)),7)+0.02*sin(2*PI*300*t)",
    "(0.6*(random(2)-0.5)+0.4*sin(2*PI*1900*t))*exp(-80*mod(t+0.05,0.211))+0.02*sin(2*PI*350*t)",
    "(0.5*(random(3)-0.5)+0.3*sin(2*PI*2600*t))*exp(-100*mod(t+0.09,0.157))",
    "0.20*sin(2*PI*70*t)",
    "(0.5*(random(4)-0.5))*exp(-70*mod(t+0.02,0.233))+0.7*eq(mod(n,floor(s*0.37)),3)",
    "(0.5*(random(5)-0.5)+0.3*sin(2*PI*2100*t))*exp(-85*mod(t+0.12,0.191))",
]
# šum (PNS, intensity pri nízkom toku) a silno korelované kanály (M/S)
SUM = ["0.25*(random(1)-0.5)+0.1*sin(2*PI*500*t)", "0.2*(random(1)-0.5)+0.05*(random(2)-0.5)+0.1*sin(2*PI*500*t)"]
KORELOVANE = ["0.3*sin(2*PI*440*t)+0.2*(random(1)-0.5)*exp(-20*mod(t,0.3))",
              "0.28*sin(2*PI*440*t)+0.2*(random(1)-0.5)*exp(-20*mod(t,0.3))+0.02*(random(2)-0.5)"]
TICHO = ["0", "0"]
PREBUDENIE = ["1.25*sin(2*PI*200*t)", "1.1*(2*gt(sin(2*PI*150*t),0)-1)"]

POCET = {"mono": 1, "stereo": 2, "2.1": 3, "3.0": 3, "4.0": 4, "quad": 4, "5.0": 5, "5.1": 6, "6.1": 7, "7.1": 8}
# poradie prvkov podľa channel_configuration (ARIB STD-B32 časť 2, 5.2.3) → index kanála FFmpeg (poradie vstupu
# aevalsrc, napr. 5.1 = FL FR FC LFE BL BR): náš kanál i ↔ kanál rozhodcu PORADIE[i]
PORADIE = {"mono": [0], "stereo": [0, 1], "3.0": [2, 0, 1], "4.0": [2, 0, 1, 3], "5.0": [2, 0, 1, 3, 4],
           "5.1": [2, 0, 1, 4, 5, 3]}
FREKVENCIE = [7350, 8000, 11025, 12000, 16000, 22050, 24000, 32000, 44100, 48000, 64000, 88200, 96000]


def riadok(meno, skupina, fs, rozlozenie, vyrazy, tok, arg=(), kontajner="adts", treba=(), info=False, trvanie=1.0,
           vystup=()):
    return {"meno": meno, "skupina": skupina, "fs": fs, "rozlozenie": rozlozenie, "kanalov": POCET[rozlozenie],
            "vyrazy": vyrazy, "tok": tok, "arg": list(arg), "kontajner": kontajner, "treba": treba, "info": info,
            "trvanie": trvanie, "vystup": list(vystup)}


def sada():
    r = []
    for fs in FREKVENCIE:
        for rozl in ("mono", "stereo", "5.1"):
            n = POCET[rozl]
            r.append(riadok(f"zmes_{fs}_{n}", "frekvencie × kanály", fs, rozl, ZMES, str(n * min(64000, 3 * fs))))
    t = "nástroje"
    r += [
        riadok("kratke_mono_44", t, 44100, "mono", KASTANETY, "96k", treba=("kratke",), trvanie=1.5),
        riadok("kratke_stereo_44", t, 44100, "stereo", KASTANETY, "128k", treba=("kratke",), trvanie=1.5),
        riadok("kratke_51_48", t, 48000, "5.1", KASTANETY, "384k", treba=("kratke",), trvanie=1.5),
        riadok("kratke_mono_8", t, 8000, "mono", KASTANETY, "24k", treba=("kratke",), trvanie=1.5),
        riadok("kratke_stereo_96", t, 96000, "stereo", KASTANETY, "192k", treba=("kratke",), trvanie=1.5),
        riadok("tns_zap", t, 44100, "stereo", KASTANETY, "128k", ["-aac_tns", "1"], treba=("tns",), trvanie=1.5),
        riadok("tns_vyp", t, 44100, "stereo", KASTANETY, "128k", ["-aac_tns", "0"], trvanie=1.5),
        riadok("pns_zap", t, 44100, "stereo", SUM, "48k", ["-aac_pns", "1"], treba=("pns",), trvanie=1.5)
        | {"sum": True},
        riadok("pns_vyp", t, 44100, "stereo", SUM, "48k", ["-aac_pns", "0"], trvanie=1.5),
        riadok("is_zap", t, 44100, "stereo", SUM, "40k", ["-aac_is", "1"], treba=("is",), trvanie=1.5),
        riadok("is_vyp", t, 44100, "stereo", SUM, "40k", ["-aac_is", "0"], trvanie=1.5),
        # M/S všade (ms_mask_present = 2) s intensity: FFmpeg obracia znamienko intensity aj tu, N2203 (tft 3.7.2.3)
        # len pri ms_mask_present = 1 – zmerané 4. 12. 2026: s obrátením by bolo 136 dB, inak sa toky zhodujú;
        # dekodér ide podľa normy, riadok je informatívny (rozhodnú toky ISO/IEC 14496-26)
        riadok("ms_vynutene", t, 44100, "stereo", KORELOVANE, "96k", ["-aac_ms", "1"], treba=("ms",), trvanie=1.5,
               info=True),
        riadok("ms_vynutene_bez_is", t, 44100, "stereo", KORELOVANE, "96k", ["-aac_ms", "1", "-aac_is", "0"],
               treba=("ms",), trvanie=1.5),
        riadok("ms_vyp", t, 44100, "stereo", KORELOVANE, "96k", ["-aac_ms", "0"], trvanie=1.5),
        riadok("koder_fast", t, 44100, "stereo", ZMES, "128k", ["-aac_coder", "fast"]),
        riadok("koder_twoloop", t, 44100, "stereo", ZMES, "128k", ["-aac_coder", "twoloop"]),
        riadok("koder_anmr", t, 44100, "stereo", ZMES, "128k", ["-aac_coder", "anmr", "-strict", "-2"]),
        riadok("pce_51", t, 48000, "5.1", ZMES, "384k", ["-aac_pce", "1"], treba=("pce",)),
        riadok("pce_21", t, 48000, "2.1", ZMES, "160k", treba=("pce",)),
        riadok("pce_61", t, 48000, "6.1", ZMES, "384k", treba=("pce",)),
        riadok("konf_30", t, 48000, "3.0", ZMES, "192k"),
        riadok("konf_40", t, 48000, "4.0", ZMES, "256k"),
        riadok("konf_50", t, 48000, "5.0", ZMES, "320k"),
        riadok("konf_71", t, 48000, "7.1", ZMES, "448k"),
        riadok("adts_mpeg2", t, 44100, "stereo", ZMES, "128k", ["-profile:a", "mpeg2_aac_low"],
               vystup=["-write_mpeg2", "1"]),
        riadok("nizky_tok_16k", t, 44100, "stereo", ZMES, "16k"),
        riadok("vysoky_tok_512k", t, 48000, "stereo", ZMES, "512k"),
        riadok("ticho", t, 48000, "stereo", TICHO, "128k"),
        riadok("prebudenie", t, 44100, "stereo", PREBUDENIE, "192k"),
        riadok("main_predikcia", "mimo AAC-LC (informatívne)", 44100, "stereo", ZMES, "128k",
               ["-profile:a", "aac_main", "-aac_pred", "1"], info=True),
        riadok("ltp", "mimo AAC-LC (informatívne)", 44100, "stereo", ZMES, "128k",
               ["-profile:a", "aac_ltp", "-aac_ltp", "1", "-strict", "-2"], info=True),
    ]
    for rozl in ("stereo", "5.1"):
        n = POCET[rozl]
        tok = "160k" if n == 2 else "384k"
        for kont in ("adts", "m4a", "ts", "ts-latm", "latm", "latm-smc1"):
            r.append(riadok(f"kont_{kont}_{n}", "kontajnery", 48000, rozl, ZMES, tok, kontajner=kont))
    return r


# nástroj kodéra → (voľba, riadok so zapnutým nástrojom, riadok bez neho, kľúč pokrytia z aac_pcm)
NASTROJE = [
    ("TNS", "-aac_tns", "tns_zap", "tns_vyp", "tns"),
    ("PNS", "-aac_pns", "pns_zap", "pns_vyp", "pns"),
    ("intensity", "-aac_is", "is_zap", "is_vyp", "is"),
    ("M/S (vynútené)", "-aac_ms", "ms_vynutene", "ms_vyp", "ms"),
    ("kodér fast / twoloop", "-aac_coder", "koder_fast", "koder_twoloop", None),
    ("kodér ANMR (experimentálny)", "-aac_coder", "koder_anmr", "koder_twoloop", None),
    ("PCE (vynútené pri 5.1)", "-aac_pce", "pce_51", "kont_adts_6", "pce"),
    ("Main s predikciou (mimo LC)", "-aac_pred", "main_predikcia", None, None),
    ("LTP (mimo LC)", "-aac_ltp", "ltp", None, None),
    ("krátke okná (prechody)", None, "kratke_stereo_44", None, "kratke"),
]


# ---------------------------------------------------------------- pomocné: procesy, súbory, FFmpeg

def spusti(arg, timeout=180):
    try:
        r = subprocess.run(list(arg), capture_output=True, text=True, timeout=timeout)
        return r.returncode, r.stdout, r.stderr
    except subprocess.TimeoutExpired:
        return -9, "", f"časový limit {timeout} s"
    except OSError as e:
        return -8, "", str(e)


def ffprobe_stopa(cesta):
    rc, out, err = spusti(["ffprobe", "-v", "error", "-select_streams", "a:0", "-show_streams", "-show_data",
                           "-show_entries", "format=format_name", "-of", "json", cesta])
    if rc != 0:
        raise RuntimeError(f"ffprobe {os.path.basename(cesta)}: {err.strip()[:200]}")
    j = json.loads(out)
    s = (j.get("streams") or [{}])[0]
    s["format_name"] = j.get("format", {}).get("format_name", "")
    return s


def hexdump_bajty(text):
    """Výpis ffprobe -show_data („00000000: 1190 56e5 00   ..V..“) → bajty; za dvojbodkou je 40 znakov šestnástkovo."""
    b = bytearray()
    for r in (text or "").splitlines():
        if ":" in r:
            b += bytes.fromhex(r.split(":", 1)[1][1:41].replace(" ", ""))
    return bytes(b)


def pakety(vstup, von):
    """Pakety prvej zvukovej stopy (rozbalí ich FFmpeg – len skúšobné údaje): -f data + veľkosti z ffprobe."""
    rc, _, err = spusti(["ffmpeg", "-v", "error", "-y", "-i", vstup, "-map", "0:a:0", "-c", "copy", "-f", "data", von])
    if rc != 0:
        raise RuntimeError(f"vyťaženie paketov: {err.strip()[:200]}")
    rc, out, err = spusti(["ffprobe", "-v", "error", "-select_streams", "a:0", "-show_entries", "packet=size",
                           "-of", "csv=p=0", vstup])
    velkosti = [int(x.split(",")[0]) for x in out.split()]
    with open(von, "rb") as s:
        d = s.read()
    if rc != 0 or sum(velkosti) != len(d):
        raise RuntimeError(f"veľkosti paketov {sum(velkosti)} ≠ {len(d)} B")
    vysl, i = [], 0
    for v in velkosti:
        vysl.append(d[i:i + v])
        i += v
    return vysl


def nacitaj(cesta, kanalov, typ="f"):
    a = array.array(typ)
    if os.path.exists(cesta):
        with open(cesta, "rb") as s:
            a.frombytes(s.read())
    if sys.byteorder != "little":
        a.byteswap()
    n = len(a) // max(kanalov, 1)
    return [a[c::kanalov][:n] for c in range(kanalov)]


def nacitaj_wav(cesta):
    """Vlastné čítanie RIFF/WAVE: PCM 8/16/24/32 b, IEEE float 32/64 b, WAVE_FORMAT_EXTENSIBLE → (kanály, fs, bitov)."""
    with open(cesta, "rb") as s:
        d = s.read()
    if d[:4] != b"RIFF" or d[8:12] != b"WAVE":
        raise ValueError("nie je RIFF/WAVE")
    i, fmt, data = 12, None, None
    while i + 8 <= len(d):
        ident, dlzka = d[i:i + 4], struct.unpack_from("<I", d, i + 4)[0]
        telo = memoryview(d)[i + 8:i + 8 + dlzka]
        if ident == b"fmt ":
            tag, kanalov, fs, _, _, bitov = struct.unpack_from("<HHIIHH", telo)
            if tag == 0xFFFE and len(telo) >= 26:
                tag = struct.unpack_from("<H", telo, 24)[0]
            fmt = (tag, kanalov, fs, bitov)
        elif ident == b"data":
            data = bytes(telo)
        i += 8 + dlzka + (dlzka & 1)
    if fmt is None or data is None:
        raise ValueError("chýba fmt alebo data")
    tag, kanalov, fs, bitov = fmt
    if tag == 3 and bitov in (32, 64):
        a = array.array("f" if bitov == 32 else "d")
        a.frombytes(data[:len(data) // a.itemsize * a.itemsize])
        m = 1.0
    elif tag == 1 and bitov == 16:
        a = array.array("h")
        a.frombytes(data[:len(data) // 2 * 2])
        m = 1 / 32768
    elif tag == 1 and bitov == 24:
        n = len(data) // 3
        b = bytearray(4 * n)
        b[1::4], b[2::4], b[3::4] = data[0:3 * n:3], data[1:3 * n:3], data[2:3 * n:3]
        a = array.array("i")
        a.frombytes(bytes(b))
        m = 1 / 2 ** 31
    elif tag == 1 and bitov == 32:
        a = array.array("i")
        a.frombytes(data[:len(data) // 4 * 4])
        m = 1 / 2 ** 31
    elif tag == 1 and bitov == 8:
        a = array.array("d", (x - 128 for x in data))
        m = 1 / 128
    else:
        raise ValueError(f"nepodporovaný formát WAV {tag}/{bitov} b")
    if sys.byteorder != "little" and a.itemsize > 1:
        a.byteswap()
    n = len(a) // kanalov
    return [array.array("d", (x * m for x in a[c::kanalov][:n])) for c in range(kanalov)], fs, bitov


def zapis_aul(pakety_au, cesta):
    with open(cesta, "wb") as s:
        for p in pakety_au:
            s.write(struct.pack(">I", len(p)) + p)


# ---------------------------------------------------------------- meranie: FFT, zarovnanie, presnosť

def fft(x, inverzna=False):
    """Iteratívna FFT radix 2 (Cooley–Tukey s obrátením bitov), dĺžka mocnina 2."""
    a = list(x)
    n = len(a)
    j = 0
    for i in range(1, n):
        bit = n >> 1
        while j & bit:
            j ^= bit
            bit >>= 1
        j |= bit
        if i < j:
            a[i], a[j] = a[j], a[i]
    znak = 1 if inverzna else -1
    m = 2
    while m <= n:
        pol = m // 2
        tw = [cmath.exp(znak * 2j * math.pi * k / m) for k in range(pol)]
        for s in range(0, n, m):
            dolne = a[s:s + pol]
            horne = [w * h for w, h in zip(tw, a[s + pol:s + m])]
            a[s:s + pol] = [u + v for u, v in zip(dolne, horne)]
            a[s + pol:s + m] = [u - v for u, v in zip(dolne, horne)]
        m *= 2
    if inverzna:
        a = [v / n for v in a]
    return a


def sucet(kanaly, n):
    return [math.fsum(v) for v in zip(*(k[:n] for k in kanaly))] if kanaly else []


def zarovnaj(nas, ref, okno=8192, najviac=3072):
    """Posun nášho výstupu proti rozhodcovi: maximum normovanej vzájomnej korelácie súčtu kanálov v prvých
    rámcoch (FFT; delí sa odmocninou energií prekrytých úsekov – inak by pri periodickom signáli vyhral menší
    posun s väčším prekrytím; prekrytie aspoň štvrtina okna). Kladný posun = náš výstup je oneskorený
    (náš[posun:] ↔ rozhodca[0:])."""
    a, b = sucet(nas, okno), sucet(ref, okno)
    if not a or not b or not any(a) or not any(b):
        return 0
    n = 1 << (len(a) + len(b) - 1).bit_length()
    fa = fft(a + [0.0] * (n - len(a)))
    fb = fft(b + [0.0] * (n - len(b)))
    r = fft([x * y.conjugate() for x, y in zip(fa, fb)], inverzna=True)
    pa, pb = [0.0], [0.0]
    for x in a:
        pa.append(pa[-1] + x * x)
    for x in b:
        pb.append(pb[-1] + x * x)
    najlepsi, posun = -2.0, 0
    for k in range(-najviac, najviac + 1):
        za, zb = max(k, 0), max(-k, 0)
        dlzka = min(len(a) - za, len(b) - zb)
        if dlzka < min(len(a), len(b)) // 4:
            continue
        energia = (pa[za + dlzka] - pa[za]) * (pb[zb + dlzka] - pb[zb])
        if energia > 0:
            c = r[k % n].real / math.sqrt(energia)
            if c > najlepsi:
                najlepsi, posun = c, k
    return posun


def presnost_k(rms, mx):
    """Najväčšie K, pri ktorom RMS < 2^-(K-1)/√12 a max ≤ 2^-(K-2) (ISO/IEC 14496-4 Cor. 2); strop 24."""
    for k in range(24, 0, -1):
        if rms < 2.0 ** -(k - 1) / math.sqrt(12) and mx <= 2.0 ** -(k - 2):
            return k
    return 0


def prirad(nas, ref, n0, r0, m):
    """Priradenie kanálov podľa najmenšieho rozdielu (chamtivo, vzájomne jednoznačne)."""
    k = len(nas)
    chyby = []
    for i in range(k):
        a = nas[i][n0:n0 + m]
        for j in range(k):
            b = ref[j][r0:r0 + m]
            chyby.append((sum((x - y) * (x - y) for x, y in zip(a, b)), i, j))
    poradie, pouzite = [None] * k, set()
    for _, i, j in sorted(chyby):
        if poradie[i] is None and j not in pouzite:
            poradie[i] = j
            pouzite.add(j)
    return poradie


def porovnaj(nas, ref, ref16=None, zaokruhli_na=None, okno=8192, najviac=3072, orez=False):
    """Zarovnanie, priradenie kanálov a presnosť (RMS a max v LSB pri 16 bitoch, K, s16).

    Posun z korelácie začiatku sa pri rozdiele od 0 porovná aj s posunom 0 a ostane ten s menším RMS (B, 8. 12.:
    gh_44_1 – korelácia prvých 16 384 vzoriek našla −8192, hoci pri posune 0 je korelácia 1,000). `orez` = vzor je
    celočíselné PCM (ISO, 24 b): náš výstup sa pred porovnaním oreže na rozsah vzoru [−1, 1 − 2⁻²³] ako každý
    výstup PCM (cm_96_5: vzor −1,000000, náš −1,0288 v špičke)."""
    if len(nas) != len(ref) or not nas:
        return {"chyba": f"kanálov náš {len(nas)} ≠ rozhodca {len(ref)}"}
    zarovnany = zarovnaj(nas, ref, okno, najviac)
    kandidati = [pre_posun(nas, ref, ref16, zaokruhli_na, orez, p) for p in dict.fromkeys((zarovnany, 0))]
    return min(kandidati, key=lambda v: v["rms"])


def pre_posun(nas, ref, ref16, zaokruhli_na, orez, posun):
    n0, r0 = (posun, 0) if posun >= 0 else (0, -posun)
    n = max(0, min(len(nas[0]) - n0, len(ref[0]) - r0))
    poradie = prirad(nas, ref, n0, r0, min(n, 16384 if len(nas) <= 8 else 4096))
    stvorce, mx, roznych, mx16 = 0.0, 0.0, 0, 0
    horna = 8388607 / 8388608
    for c, j in enumerate(poradie):
        a = nas[c][n0:n0 + n]
        if zaokruhli_na:
            q = 2.0 ** (zaokruhli_na - 1)
            a = [min(q - 1, max(-q, round(x * q))) / q for x in a]
        elif orez:
            a = [min(horna, max(-1.0, x)) for x in a]
        d = [x - y for x, y in zip(a, ref[j][r0:r0 + n])]
        stvorce += math.fsum(x * x for x in d)
        mx = max(mx, max(map(abs, d), default=0.0))
        if ref16 is not None:
            q16 = [min(32767, max(-32768, round(x * SKALA))) for x in nas[c][n0:n0 + n]]
            d16 = [abs(x - y) for x, y in zip(q16, ref16[j][r0:r0 + n])]
            roznych += sum(1 for x in d16 if x)
            mx16 = max(mx16, max(d16, default=0))
    rms = math.sqrt(stvorce / (n * len(nas))) if n else math.inf
    if not n:
        mx = math.inf
    return {"posun": posun, "n": n, "poradie": poradie, "rms": rms, "max": mx, "k": presnost_k(rms, mx),
            "s16_roznych": roznych if ref16 is not None else None, "s16_max": mx16 if ref16 is not None else None,
            "vzoriek_nas": len(nas[0]), "vzoriek_ref": len(ref[0])}


def k_kanalov(nas, ref, v):
    """K každého kanála zvlášť a prvý rámec (1024 vzoriek) s odchýlkou nad 2^-10 – na hľadanie chyby."""
    n0, r0 = (v["posun"], 0) if v["posun"] >= 0 else (0, -v["posun"])
    von = []
    for c, j in enumerate(v["poradie"]):
        d = [x - y for x, y in zip(nas[c][n0:n0 + v["n"]], ref[j][r0:r0 + v["n"]])]
        rms = math.sqrt(math.fsum(x * x for x in d) / len(d)) if d else math.inf
        prvy = next((i // 1024 for i, x in enumerate(d) if abs(x) > 2 ** -10), None)
        von.append(f"{presnost_k(rms, max(map(abs, d), default=math.inf))}"
                   + (f"/r{prvy}" if prvy is not None else ""))
    return " ".join(von)


def lsb(x):
    return "∞" if math.isinf(x) else f"{x * SKALA:.3f}"


# ---------------------------------------------------------------- náš dekodér a media

def nas_dekoduj(forma, vstup, von, asc=None):
    """forma: adts | loas | aul. Vráti (kód, AAC{}, ZVUK{}, VYSLEDOK{}, chyba)."""
    volby = {"adts": [], "loas": ["--loas"], "aul": ["--asc", asc or "", "--aul"]}[forma]
    rc, out, err = spusti([PROGRAM, *volby, vstup, von])
    polia = {}
    for r in out.splitlines():
        if r.split(" ", 1)[0] in ("AAC", "ZVUK", "VYSLEDOK"):
            polia[r.split(" ", 1)[0]] = {k: int(v) for k, v in re.findall(r"(\w+)=(-?\d+)", r)}
        elif r.startswith("SBR hlavicky="):
            polia["SBR"] = r.split("=", 1)[1].strip()
    if "SBR" in polia:
        polia.setdefault("AAC", {})["hlavicky"] = polia["SBR"]
    return rc, polia.get("AAC", {}), polia.get("ZVUK", {}), polia.get("VYSLEDOK", {}), err.strip()[-300:]


# ---------------------------------------------------------------- príprava riadku (beží súbežne)

def priprav(r):
    """Zakóduje tok, rozbalí ho pre aac_pcm, vytvorí vzorové PCM (f32, s16) a spustí náš dekodér."""
    z = os.path.join(PRAC, r["meno"])
    kont = r["kontajner"]
    pripona = {"adts": ".aac", "m4a": ".m4a", "ts": ".ts", "ts-latm": ".ts", "latm": ".latm", "latm-smc1": ".latm"}[kont]
    mux = {"ts-latm": ["-f", "mpegts", "-mpegts_flags", "latm"], "latm-smc1": ["-f", "latm", "-smc-interval", "1"],
           "latm": ["-f", "latm"], "ts": ["-f", "mpegts"]}.get(kont, [])
    tok = z + pripona
    vyraz = "|".join(r["vyrazy"][:r["kanalov"]])
    # PNS dáva náhodný šum (nie je súčasťou zhody bit po bite) – vypnutý všade okrem riadku pns_zap, ktorý sa
    # posudzuje energiou pásiem (porovnaj_sum)
    pns = [] if "-aac_pns" in r["arg"] else ["-aac_pns", "0"]
    rc, _, err = spusti(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i",
                         f"aevalsrc='{vyraz}':c={r['rozlozenie']}:s={r['fs']}:d={r['trvanie']}",
                         "-c:a", "aac", "-b:a", r["tok"], *pns, *r["arg"], *mux, *r["vystup"], tok])
    if rc != 0 or not os.path.exists(tok) or os.path.getsize(tok) == 0:
        r["generovanie"] = err.strip().splitlines()[0][:160] if err.strip() else "kodér nič nezapísal"
        return r
    r["tok_cesta"] = tok
    r["velkost"] = os.path.getsize(tok)
    with open(tok, "rb") as s:
        hl = s.read(7)
    if kont == "adts" and len(hl) == 7:
        r["konfiguracia"] = ((hl[2] & 1) << 2) | (hl[3] >> 6)
        r["id_mpeg2"] = (hl[1] >> 3) & 1
    try:
        # vstup pre aac_pcm: ADTS a LOAS priamo; M4A → AUL + ASC; TS → elementárny tok (ADTS alebo LOAS)
        if kont in ("adts", "latm", "latm-smc1"):
            r["nas_forma"] = ("adts" if kont == "adts" else "loas", tok, None)
        elif kont == "m4a":
            p = pakety(tok, z + ".data")
            asc = hexdump_bajty(ffprobe_stopa(tok).get("extradata"))
            zapis_aul(p, z + ".aul")
            r["nas_forma"] = ("aul", z + ".aul", asc.hex())
            r["asc"] = asc.hex()
        else:
            p = pakety(tok, z + ".data")
            es = b"".join(p)
            forma = "adts" if es[:2] and es[0] == 0xFF and es[1] & 0xF0 == 0xF0 else "loas"
            if forma == "loas" and not (es[0] == 0x56 and es[1] & 0xE0 == 0xE0):
                raise RuntimeError(f"neznámy elementárny tok v TS (začiatok {es[:4].hex()})")
            cesta = z + (".es.aac" if forma == "adts" else ".es.latm")
            with open(cesta, "wb") as s:
                s.write(es)
            r["nas_forma"] = (forma, cesta, None)
        # vzorové PCM: M4A bez zoznamu úprav (náš dekodér dostane všetky AU)
        vst = ["-ignore_editlist", "1"] if kont == "m4a" else []
        for fmt, pr in (("f32le", ".ref.f32"), ("s16le", ".ref.s16")):
            rc, _, err = spusti(["ffmpeg", "-v", "error", "-y", *vst, "-i", tok, "-map", "0:a:0", "-f", fmt, z + pr])
            if rc != 0:
                raise RuntimeError(f"rozhodca {fmt}: {err.strip()[:160]}")
        info = ffprobe_stopa(tok)
        r["ref_kanalov"] = int(info.get("channels", 0))
        r["kodek"] = info.get("codec_name", "")
        r["profil"] = info.get("profile", "")
    except (RuntimeError, ValueError, OSError) as e:
        r["generovanie"] = f"príprava: {e}"
        return r
    if PROGRAM:
        forma, vstup, asc = r["nas_forma"]
        r["nas"] = nas_dekoduj(forma, vstup, z + ".nas.f32", asc)
    if MEDIA and kont != "adts":
        rc, out, err = spusti([MEDIA, "--kontajner", tok, z + ".media.f32"])
        r["media"] = (rc, out, err.strip()[-200:])
        spusti(["ffmpeg", "-v", "error", "-y", "-i", tok, "-map", "0:a:0", "-f", "f32le", z + ".refm.f32"])
    return r


# ---------------------------------------------------------------- vyhodnotenie riadku

def pokrytie_text(aac):
    if not aac:
        return "–"
    casti = []
    if any(k in aac for k in ("dlhe", "start", "kratke", "stop")):
        casti.append("D/Š/K/S " + "/".join(str(aac.get(k, "?")) for k in ("dlhe", "start", "kratke", "stop")))
    casti += [f"{k} {aac[k]}" for k in ("kbd", "ms", "is", "pns", "tns", "pulz", "pce", "cce", "lfe") if k in aac]
    return ", ".join(casti) or "–"


# frekvencie, ktorých pásma (swb_offset) N2203 nemá (7350 Hz je z novšej normy) – náš dekodér vráti kód 3 a prehrávanie
# použije vonkajší dekodér; 64–96 kHz majú pásma od 5. 12. (FCD tab. 2.12 – 2.15, zmerané H22 – plán C)
BEZ_TABULIEK = {7350}
# PNS: rozdiel energie v pásme frekvencií najviac ±1,5 dB (šum sa nedá porovnať po vzorkách)
SUM_DB = 1.5
SUM_PASMA = [(0, 2000), (2000, 4000), (4000, 8000), (8000, 12000), (12000, 16000), (16000, 24000)]


def energia_pasiem(kanal, fs, n=2048, najviac_ramcov=160):
    """Energia signálu v pásmach SUM_PASMA (Hannovo okno, rámce po n so 50 % prekrytím, vlastná FFT).
    Pri dlhom signáli (toky ISO) len `najviac_ramcov` rovnomerne rozložených rámcov – rovnaké miesta pre náš
    výstup aj vzor, pretože obidva majú rovnakú dĺžku a posun je proti 1 min zanedbateľný."""
    okno = [0.5 - 0.5 * math.cos(2 * math.pi * i / n) for i in range(n)]
    e = [0.0] * len(SUM_PASMA)
    zaciatky = range(0, max(0, len(kanal) - n), n // 2)
    if len(zaciatky) > najviac_ramcov:
        zaciatky = [zaciatky[i * len(zaciatky) // najviac_ramcov] for i in range(najviac_ramcov)]
    for z in zaciatky:
        spektrum = fft([x * w for x, w in zip(kanal[z:z + n], okno)])
        for k in range(1, n // 2):
            f = k * fs / n
            for i, (od, do) in enumerate(SUM_PASMA):
                if od <= f < do:
                    e[i] += abs(spektrum[k]) ** 2
    return e


def vyhodnot_sum(r, nas, ref, aac, vysl):
    """Riadok s PNS: počet vzoriek, pokrytie a energia pásiem každého kanála (±SUM_DB) namiesto K."""
    zle = []
    if len(nas) != len(ref) or not nas:
        zle.append(f"kanálov náš {len(nas)} ≠ rozhodca {len(ref)}")
    elif len(nas[0]) != len(ref[0]):
        zle.append(f"vzoriek {len(nas[0])} ≠ {len(ref[0])}")
    odchylky = []
    for c in range(min(len(nas), len(ref))):
        en, er = energia_pasiem(nas[c], r["fs"]), energia_pasiem(ref[c], r["fs"])
        celkom = sum(er) or 1.0
        for i, (a, b) in enumerate(zip(en, er)):
            if b > celkom * 1e-6:
                db = 10 * math.log10(max(a, 1e-30) / b)
                odchylky.append(db)
                if abs(db) > SUM_DB:
                    zle.append(f"kanál {c}, {SUM_PASMA[i][0] // 1000}–{SUM_PASMA[i][1] // 1000} kHz: {db:+.1f} dB")
    if vysl.get("chyb", 0):
        zle.append(f"chybných AU {vysl['chyb']}")
    for k in r["treba"]:
        if k in aac and aac[k] == 0:
            zle.append(f"pokrytie {k} = 0")
    if zle:
        CHYBY.append(f"{r['meno']}: " + "; ".join(zle))
    najviac = max(map(abs, odchylky), default=0.0)
    vz = f"{len(nas[0]) if nas else '–'} / {len(ref[0]) if ref else '–'}"
    return ("❌" if zle else "✅"), [vz, "–", f"energia pásiem ≤ {najviac:.1f} dB", "šum", "–", pokrytie_text(aac),
                                     "; ".join(zle)[:160]]


def vyhodnot(r):
    """Vráti (výsledok, stĺpce) pre riadok tabuľky; nezhody pridá do CHYBY (informatívne len do UPOZORNENIA)."""
    if "generovanie" in r:
        nepovinne = r["meno"] in ("koder_anmr", "ltp", "main_predikcia") or r["kontajner"] in ("latm", "latm-smc1",
                                                                                                  "ts-latm")
        (UPOZORNENIA if nepovinne else CHYBY).append(f"{r['meno']}: {r['generovanie']}")
        return "⏭" if nepovinne else "❌", ["–"] * 6 + [r["generovanie"]]
    ref = nacitaj(os.path.join(PRAC, r["meno"] + ".ref.f32"), r["ref_kanalov"])
    vz_ref = len(ref[0]) if ref else 0
    if not PROGRAM:
        return "⏭", [f"– / {vz_ref}", "–", "–", "–", "–", "–", "dekodér ešte nie je"]
    rc, aac, zvuk, vysl, err = r["nas"]
    zle = []
    if rc == 3:
        if r["info"] or r["nas_forma"][0] == "loas":
            return "⏭", [f"– / {vz_ref}", "–", "–", "–", "–", "–", "nepodporované (kód 3)"]
        if r["fs"] in BEZ_TABULIEK:
            UPOZORNENIA.append(f"{r['meno']}: {r['fs']} Hz – pásma v N2203 nie sú, hrá vonkajší dekodér")
            return "⏭", [f"– / {vz_ref}", "–", "–", "–", "–", "–", "pásma v N2203 nie sú (vonkajší dekodér)"]
        zle.append("nepodporované (kód 3), ale AAC-LC musí prejsť")
    elif rc != 0:
        zle.append(f"kód {rc}: {err[-160:]}")
    kanalov = zvuk.get("kanalov", r["ref_kanalov"])
    nas = nacitaj(os.path.join(PRAC, r["meno"] + ".nas.f32"), kanalov) if rc == 0 else []
    ref16 = nacitaj(os.path.join(PRAC, r["meno"] + ".ref.s16"), r["ref_kanalov"], "h")
    if rc == 0 and r.get("sum"):
        return vyhodnot_sum(r, nas, ref, aac, vysl)
    v = porovnaj(nas, ref, ref16) if rc == 0 else {"chyba": "nedekódované"}
    cakane = PORADIE.get(r["rozlozenie"]) if r.get("konfiguracia", 1) != 0 else None
    if "chyba" in v:
        zle.append(v["chyba"])
        v = {}
    else:
        if v["vzoriek_nas"] != v["vzoriek_ref"]:
            zle.append(f"vzoriek {v['vzoriek_nas']} ≠ {v['vzoriek_ref']}")
        if v["posun"] != 0:
            zle.append(f"posun {v['posun']}")
        if v["k"] < K_MIN:
            zle.append(f"K = {v['k']} < {K_MIN}")
        if v["s16_max"] > 1:
            zle.append(f"s16 najviac {v['s16_max']} LSB")
        if cakane and v["poradie"] != cakane:
            zle.append(f"poradie kanálov {v['poradie']} ≠ {cakane}")
    if vysl.get("chyb", 0):
        zle.append(f"chybných AU {vysl['chyb']}")
    if zvuk.get("frekvencia") not in (None, r["fs"]):
        zle.append(f"frekvencia {zvuk.get('frekvencia')} ≠ {r['fs']}")
    for k in r["treba"]:
        if k in aac and aac[k] == 0:
            zle.append(f"pokrytie {k} = 0")
    if zle:
        (UPOZORNENIA if r["info"] else CHYBY).append(f"{r['meno']}: " + "; ".join(zle))
    stav = ("⚠️" if r["info"] else "❌") if zle else "✅"
    if not v:
        return stav, [f"– / {vz_ref}", "–", "–", "–", "–", pokrytie_text(aac), "; ".join(zle)[:160]]
    s16 = f"{v['s16_roznych']} ({v['s16_max']})"
    # priradenie kanálov sa vypíše, ak ho neurčuje poradie prvkov (PCE, 7.1 …) a nie je totožné
    poznamka = "; ".join(zle)[:160]
    if not poznamka and not cakane and v["poradie"] != list(range(len(v["poradie"]))):
        poznamka = f"kanály {v['poradie']}"
    return stav, [f"{v['vzoriek_nas']} / {v['vzoriek_ref']}", str(v["posun"]), f"{lsb(v['rms'])} / {lsb(v['max'])}",
                  str(v["k"]), s16, pokrytie_text(aac), poznamka]


def kontajner_text(r):
    t = {"adts": "ADTS", "m4a": "M4A → AUL", "ts": "TS → ADTS", "ts-latm": "TS → LOAS", "latm": "LOAS/LATM",
         "latm-smc1": "LOAS/LATM (SMC 1)"}[r["kontajner"]]
    if "konfiguracia" in r:
        t += f", konf. {r['konfiguracia']}" + (" = PCE" if r["konfiguracia"] == 0 else "")
        if r.get("id_mpeg2"):
            t += ", ID 1"
    return t


# ---------------------------------------------------------------- samokontrola rozhodcu

def samokontrola(riadky):
    """Overí stroj rozhodcu na skutočných výstupoch FFmpeg (beží vždy, aj bez nášho dekodéra)."""
    print("\n#### Samokontrola rozhodcu (zarovnanie, presnosť, prevod s16, zoznam úprav M4A)\n")
    print("| skúška | očakávané | zmerané | výsledok |")
    print("|---|---|---|---|")
    z = {r["meno"]: r for r in riadky}
    zaklad = z.get("kont_adts_2")
    if not zaklad or "generovanie" in zaklad:
        CHYBY.append("samokontrola: chýba tok kont_adts_2")
        print("| – | – | chýba tok kont_adts_2 | ❌ |")
        return
    p = os.path.join(PRAC, "kont_adts_2")
    R = nacitaj(p + ".ref.f32", 2)
    S = nacitaj(p + ".ref.s16", 2, "h")
    nahoda = random.Random(1)

    def skuska(meno, ocakavane, zmerane, ok, povinne=True):
        print(f"| {meno} | {ocakavane} | {zmerane} | {'✅' if ok else ('❌' if povinne else '⚠️')} |")
        if not ok:
            (CHYBY if povinne else UPOZORNENIA).append(f"samokontrola {meno}: {zmerane}")

    v = porovnaj(R, R, S)
    skuska("rozhodca sám so sebou", "posun 0, K 24, s16 0", f"posun {v['posun']}, K {v['k']}, s16 {v['s16_roznych']}",
           v["posun"] == 0 and v["k"] == 24 and v["s16_roznych"] == 0)
    v = porovnaj([array.array("f", [0.0] * 1024) + c for c in R], R)
    skuska("náš o rámec neskôr (+1024)", "posun 1024", f"posun {v['posun']}, K {v['k']}", v["posun"] == 1024)
    v = porovnaj([c[37:] for c in R], R)
    skuska("náš o 37 vzoriek skôr", "posun −37", f"posun {v['posun']}, K {v['k']}", v["posun"] == -37)
    for amp, ocak in ((0.4, 16), (0.9, 15)):
        sum_ = [array.array("f", (x + (nahoda.random() * 2 - 1) * amp / SKALA for x in c)) for c in R]
        v = porovnaj(sum_, R)
        skuska(f"šum ±{amp:.1f} LSB".replace(".", ","), f"K = {ocak}", f"RMS {lsb(v['rms'])} LSB, max {lsb(v['max'])}, K {v['k']}",
               v["k"] == ocak)
    v = porovnaj([R[1], R[0]], R)
    skuska("vymenené kanály", "priradenie [1, 0]", f"{v['poradie']}, K {v['k']}", v["poradie"] == [1, 0])
    s6 = z.get("kont_adts_6")
    if s6 and "generovanie" not in s6:
        R6 = nacitaj(os.path.join(PRAC, "kont_adts_6.ref.f32"), 6)
        v = porovnaj([R6[j] for j in PORADIE["5.1"]], R6)
        skuska("5.1 v poradí prvkov (C, L, R, Ls, Rs, LFE)", f"priradenie {PORADIE['5.1']}", str(v["poradie"]),
               v["poradie"] == PORADIE["5.1"])
    # prevod s16 rozhodcu: náš (×32768, k párnemu, orezanie) musí dať presne s16 FFmpeg – aj pri prebudení nad ±1,0
    for meno in ("kont_adts_2", "prebudenie"):
        r = z.get(meno)
        if r and "generovanie" not in r:
            f = nacitaj(os.path.join(PRAC, meno + ".ref.f32"), 2)
            s = nacitaj(os.path.join(PRAC, meno + ".ref.s16"), 2, "h")
            rozne = sum(1 for c in range(2) for x, y in zip(f[c], s[c])
                        if min(32767, max(-32768, round(x * SKALA))) != y)
            skuska(f"prevod f32 → s16 ({meno})", "0 rozdielov", f"{rozne} rozdielov", rozne == 0)
    # M4A: bez zoznamu úprav = ADTS bit po bite; so zoznamom úprav = ADTS bez oneskorenia kodéra
    m = z.get("kont_m4a_2")
    if m and "generovanie" not in m:
        M = nacitaj(os.path.join(PRAC, "kont_m4a_2.ref.f32"), 2)
        spusti(["ffmpeg", "-v", "error", "-y", "-i", m["tok_cesta"], "-f", "f32le", p + ".m4a_uprav.f32"])
        U = nacitaj(p + ".m4a_uprav.f32", 2)
        skuska("M4A s -ignore_editlist 1 = ADTS", "bit po bite", "rovnaké" if M == R else "líši sa", M == R)
        v = porovnaj(R, U)
        skuska("M4A so zoznamom úprav", "ADTS bez prvých 1024 vzoriek", f"posun {v['posun']}, K {v['k']}, vzoriek "
               f"{len(U[0])} / {len(R[0])}", v["posun"] == 1024 and v["k"] >= K_MIN)
    # dva dekodéry FFmpeg navzájom – ako presne sa zhodujú nezávislé dekodéry (informatívne)
    spusti(["ffmpeg", "-v", "error", "-y", "-c:a", "aac_fixed", "-i", zaklad["tok_cesta"], "-f", "f32le",
            p + ".fixed.f32"])
    F = nacitaj(p + ".fixed.f32", 2)
    v = porovnaj(F, R)
    skuska("FFmpeg aac_fixed proti aac (informatívne)", "K ≥ 15 (TS 26.406)",
           f"RMS {lsb(v['rms'])} LSB, max {lsb(v['max'])}, K {v['k']}", v["k"] >= 15, povinne=False)


# ---------------------------------------------------------------- nástroje kodéra

def nastroje_kodera(riadky):
    rc, pomoc, _ = spusti(["ffmpeg", "-hide_banner", "-h", "encoder=aac"])
    z = {r["meno"]: r for r in riadky}
    print("\n#### Nástroje kodéra FFmpeg `aac` – čo sada naozaj použila\n")
    print("| nástroj | voľba v kodéri | tok s nástrojom sa líši od toku bez neho | pokrytie z aac_pcm (riadok s nástrojom) |")
    print("|---|---|---|---|")
    for meno, volba, s, bez, kluc in NASTROJE:
        hladaj = "anmr" if "ANMR" in meno else volba
        ma = "–" if volba is None else ("áno" if hladaj in pomoc else "nie")
        rs, rb = z.get(s), z.get(bez) if bez else None
        if rs is None or "generovanie" in rs:
            ucinok = "tok sa nevytvoril" + (f" ({rs['generovanie'][:80]})" if rs else "")
        elif rb is None:
            ucinok = "– (bez dvojice; krátke okná potvrdí len dekodér)" if volba is None else "– (len vytvorenie toku)"
        elif "generovanie" in rb:
            ucinok = "dvojica sa nevytvorila"
        else:
            with open(rs["tok_cesta"], "rb") as a, open(rb["tok_cesta"], "rb") as b:
                rozdiel = a.read() != b.read()
            ucinok = "áno" if rozdiel else "**nie** – nástroj sa neprejavil"
            if not rozdiel:
                UPOZORNENIA.append(f"nástroj {meno}: tok s voľbou {volba} je rovnaký ako bez nej")
        pokr = "–"
        if kluc and rs and "nas" in rs:
            pokr = f"{kluc} = {rs['nas'][1].get(kluc, '? (nevypísané)')}"
        elif kluc and not PROGRAM:
            pokr = "overí aac_pcm"
        print(f"| {meno} | {volba or 'nie je'} {'(' + ma + ')' if volba else ''} | {ucinok} | {pokr} |")


# ---------------------------------------------------------------- toky ISO/IEC 14496-26

# vzor po kanáloch pri viackanálových tokoch ISO: <tok>_<f|s|b|l><nn>.wav (predné, bočné, zadné, LFE)
VZOR_KANALA = re.compile(r"^(al\d+_\d+)_([fsbl])(\d{2})$", re.I)


def iso_vzor(stem, vzory, vzory_kanalov):
    """Vzor ISO: WAV rovnakého mena, alebo mono WAV po kanáloch → (kanály, bitov, popis) alebo None."""
    if stem in vzory:
        kanaly, _, bitov = nacitaj_wav(vzory[stem])
        return kanaly, bitov, f"{os.path.basename(vzory[stem])} ({bitov} b)"
    if stem in vzory_kanalov:
        kanaly, bitov = [], 32
        for _, _, cesta in sorted(vzory_kanalov[stem]):
            k, _, b = nacitaj_wav(cesta)
            kanaly += k
            bitov = min(bitov, b)
        n = min(len(k) for k in kanaly)
        return [k[:n] for k in kanaly], bitov, f"{len(kanaly)} × {stem}_<f/s/b/l><nn>.wav ({bitov} b)"
    return None


# rozbor po rámcoch (chyba proti vzoru + vlastnosti rámca SBR) pri tokoch s nevysvetlenou odchýlkou
ROZBOR_HE = ("al_sbr_gh_32_2", "al_sbr_cm_96_5", "al_sbr_gh_44_1")


def diagnostika_posunu(nas, vzor, decimacia=8, najviac=65536):
    """Pri K < 10 s posunom na hranici hľadania (B, 8. 12.): normovaná korelácia na širšom rozsahu ±`najviac` vzoriek
    po decimácii (priemer `decimacia` vzoriek = dolná prepusť), celé pásmo aj len nízke pásmo (priemer 4 decimovaných
    vzoriek, ≈ fs / 64). Ukáže, či jadro AAC sedí s iným posunom, alebo nesedí vôbec. Vráti riadok do rozboru."""
    def decimuj(kanaly, n):
        x = sucet(kanaly, n)
        return [math.fsum(x[i:i + decimacia]) for i in range(0, len(x) - decimacia + 1, decimacia)]

    def najlepsi(a, b, m):
        n = 1 << (len(a) + len(b) - 1).bit_length()
        fa = fft(a + [0.0] * (n - len(a)))
        fb = fft(b + [0.0] * (n - len(b)))
        r = fft([x * y.conjugate() for x, y in zip(fa, fb)], inverzna=True)
        pa, pb = [0.0], [0.0]
        for x in a:
            pa.append(pa[-1] + x * x)
        for x in b:
            pb.append(pb[-1] + x * x)
        vysledok = (-2.0, 0)
        for k in range(-m, m + 1):
            za, zb = max(k, 0), max(-k, 0)
            dlzka = min(len(a) - za, len(b) - zb)
            if dlzka < min(len(a), len(b)) // 4:
                continue
            e = (pa[za + dlzka] - pa[za]) * (pb[zb + dlzka] - pb[zb])
            if e > 0:
                vysledok = max(vysledok, (r[k % n].real / math.sqrt(e), k))
        return vysledok

    okno = 4 * najviac
    a, b = decimuj(nas, okno), decimuj(vzor, okno)
    m = najviac // decimacia
    c1, k1 = najlepsi(a, b, m)
    a4 = [math.fsum(a[i:i + 4]) for i in range(0, len(a) - 3, 4)]
    b4 = [math.fsum(b[i:i + 4]) for i in range(0, len(b) - 3, 4)]
    c2, k2 = najlepsi(a4, b4, m // 4)
    return (f"posun na širšom rozsahu ±{najviac}: celé pásmo (decimácia {decimacia}) c = {c1:.3f} pri {k1 * decimacia}; "
            f"nízke pásmo c = {c2:.3f} pri {k2 * decimacia * 4}")


def profil_ramca(a, b, f, ramec=2048):
    """Kde v rámci je chyba: po riadkoch QMF (64 vzoriek, dB voči priemernej energii riadku vzoru) a po pásmach QMF
    (64 pásiem, podiel energie chyby v %, najväčšie)."""
    x, y = a[f * ramec:(f + 1) * ramec], b[f * ramec:(f + 1) * ramec]
    d = [p - q for p, q in zip(x, y)]
    e_vzoru = max(math.fsum(t * t for t in y) / (ramec // 64), 1e-30)
    riadky = [10 * math.log10(max(math.fsum(t * t for t in d[r * 64:(r + 1) * 64]) / e_vzoru, 1e-15))
              for r in range(ramec // 64)]
    spektrum = fft(d)  # spoločná FFT rozhodcu (dĺžka rámca je mocnina 2)
    na_pasmo = ramec // 2 // 64
    pasma = [math.fsum(abs(c) ** 2 for c in spektrum[k * na_pasmo:(k + 1) * na_pasmo]) for k in range(64)]
    spolu = max(math.fsum(pasma), 1e-30)
    naj = sorted(range(64), key=lambda k: -pasma[k])[:8]
    return (f"  rámec {f} po riadkoch QMF [dB]: " + " ".join(f"{r:.0f}" for r in riadky),
            f"  rámec {f} po pásmach QMF [% chyby]: " + " ".join(f"{k}:{100 * pasma[k] / spolu:.0f}" for k in naj))


def rozbor_ramcov(forma, z, nas, vzor, v, ramec=2048, varianty=(0, 32768)):
    """Riadky rozboru: pre najhorší kanál chyba každého rámca v dB voči energii vzoru (rámce s tichým vzorom sa
    vynechajú) pri niekoľkých variantoch a vlastnosti rámcov SBR (`aac_pcm` s AAC_SBR_RAMCE=1); súhrn podielu zlých
    rámcov podľa resetu, xover, triedy mriežky a lA."""
    volby = {"adts": [], "loas": ["--loas"], "aul": ["--asc", forma[2] or "", "--aul"]}[forma[0]]
    n0, r0 = (v["posun"], 0) if v["posun"] >= 0 else (0, -v["posun"])
    vystupy, ramce = {}, {}
    for var in varianty:
        os.environ["AAC_SBR_RAMCE"] = "1"
        os.environ["AAC_SBR_VARIANT"] = str(var)
        try:
            rc, out, _ = spusti([PROGRAM, *volby, forma[1], z + f".rozbor{var}.f32"])
        finally:
            os.environ.pop("AAC_SBR_RAMCE", None)
            os.environ.pop("AAC_SBR_VARIANT", None)
        if rc != 0:
            return [f"rozbor: variant {var} kód {rc}"]
        if var == varianty[0]:
            for r in out.splitlines():
                if r.startswith("SBR_RAMEC "):
                    d = {k: int(x) for k, x in re.findall(r"(\w+)=(-?\d+)", r)}
                    ramce.setdefault(d["n"], []).append(d)
        x = nacitaj(z + f".rozbor{var}.f32", len(nas))
        if len(vzor) == 1 and len(x) == 2 and x[0] == x[1]:
            x = x[:1]
        vystupy[var] = x

    def chyby_kanala(x, c, j):
        a, b = x[c][n0:n0 + v["n"]], vzor[j][r0:r0 + v["n"]]
        energie = [math.fsum(y * y for y in b[f * ramec:(f + 1) * ramec]) for f in range(len(a) // ramec)]
        prah = max(energie, default=0.0) * 1e-6
        po = []
        for f, e in enumerate(energie):
            if e <= prah:
                po.append(None)
                continue
            d = math.fsum((p - q) ** 2 for p, q in zip(a[f * ramec:(f + 1) * ramec], b[f * ramec:(f + 1) * ramec]))
            po.append(10 * math.log10(max(d, 1e-30) / e))
        return po

    zakl = [chyby_kanala(vystupy[varianty[0]], c, j) for c, j in enumerate(v["poradie"])]
    c = max(range(len(zakl)), key=lambda i: sum(x is not None and x > -60 for x in zakl[i]))
    j = v["poradie"][c]
    po_var = {var: chyby_kanala(vystupy[var], c, j) for var in varianty}
    zle = [f for f, x in enumerate(po_var[varianty[0]]) if x is not None and x > -60]
    if not zle:
        return [f"kanál {c}: žiadny rámec nad −60 dB"]
    von = [f"kanál {c}; zlých rámcov (nad −60 dB) pri variantoch "
           + ", ".join(f"{var}: {sum(x is not None and x > -60 for x in po_var[var])}" for var in varianty),
           "rámec: chyba dB pri variantoch " + " / ".join(map(str, varianty)) + " | prvky: reset x/kx trieda LE lA"]
    for f in range(max(0, zle[0] - 3), min(len(zakl[c]), zle[0] + 30)):
        ch = " / ".join("  –  " if po_var[var][f] is None else f"{po_var[var][f]:6.1f}" for var in varianty)
        prvky = "; ".join(f"{d['reset']} {d['xover']}/{d['kx']} {d['trieda']} {d['obalok']} {d['la']}"
                          for d in ramce.get(f, []))
        von.append(f"{f:5d}: {ch} | {prvky}")
    x0 = vystupy[varianty[0]]
    for f in zle[:3]:
        von.extend(profil_ramca(x0[c][n0:n0 + v["n"]], vzor[j][r0:r0 + v["n"]], f, ramec))
        # [H] B 8. 12.: chyba v jednom podvzorku a len v nízkych pásmach – orezanie na plný rozsah vo vzore?
        a = x0[c][n0 + f * ramec:n0 + (f + 1) * ramec]
        b = vzor[j][r0 + f * ramec:r0 + (f + 1) * ramec]
        if a and b:
            i = max(range(min(len(a), len(b))), key=lambda k: abs(a[k] - b[k]))
            von.append(f"  rámec {f}: najväčší rozdiel vo vzorke {i} (podvzorok {i // 64}): náš {a[i]:+.6f}, vzor "
                       f"{b[i]:+.6f}; max |náš| {max(map(abs, a)):.6f}, max |vzor| {max(map(abs, b)):.6f}")
    for var in varianty:
        for kluc in ("reset", "xover", "trieda", "la"):
            skup = {}
            for f, x in enumerate(po_var[var]):
                d = ramce.get(f)
                if d and x is not None:
                    sk = skup.setdefault(d[0][kluc], [0, 0])
                    sk[0] += x > -60
                    sk[1] += 1
            von.append(f"variant {var}, podľa {kluc}: " + ", ".join(f"{k}: {zz}/{n}" for k, (zz, n) in sorted(skup.items())))
    return von


VARIANTY_HE = (0, 32768)
VZOR_KANALA_HE = re.compile(r"^(al_sbr_\S+?)_([fsbl])(\d{2})$", re.I)


def k_kanalov_he(nas, ref, v, ramec=2048, orez=False):
    """K každého kanála, prvý rámec HE-AAC (2048 vzoriek) s odchýlkou nad 2^-10 a počet takých rámcov (`orez` ako
    v `porovnaj`)."""
    n0, r0 = (v["posun"], 0) if v["posun"] >= 0 else (0, -v["posun"])
    horna = 8388607 / 8388608
    von = []
    for c, j in enumerate(v["poradie"]):
        a = nas[c][n0:n0 + v["n"]]
        if orez:
            a = [min(horna, max(-1.0, x)) for x in a]
        d = [x - y for x, y in zip(a, ref[j][r0:r0 + v["n"]])]
        rms = math.sqrt(math.fsum(x * x for x in d) / len(d)) if d else math.inf
        zle = sorted({i // ramec for i, x in enumerate(d) if abs(x) > 2 ** -10})
        von.append(f"{presnost_k(rms, max(map(abs, d), default=math.inf))}"
                   + (f"/r{zle[0]}×{len(zle)}" if zle else ""))
    return " ".join(von)


def iso_he(adresar):
    """Toky HE-AAC (SBR, aj PS) z ISO/IEC 14496-26 proti vzoru ISO (inak FFmpeg) – **informatívne** (D4d): nezhody nejdú
    do chýb, kým dekodér nemá SBR_OVERENE. Okrem K vypíše posun, počet údajov SBR a odchýlku energie v pásmach."""
    print("\n#### HE-AAC (SBR) – toky ISO/IEC 14496-26, informatívne (D4d)\n")
    if not adresar or not os.path.isdir(adresar):
        print("⏭ toky nie sú k dispozícii.")
        return
    subory = [os.path.join(k, s) for k, _, ss in os.walk(adresar) for s in ss]
    vzory = {os.path.splitext(os.path.basename(s))[0].lower(): s for s in subory if s.lower().endswith(".wav")}
    # vzory dekodéra HQ: al_sbr_hq_<zvyšok mena toku>.wav, viackanálové po kanáloch …_f00.wav, …_l00.wav
    vzory_kanalov = {}
    for stem, cesta in vzory.items():
        m = VZOR_KANALA_HE.match(stem)
        if m:
            vzory_kanalov.setdefault(m[1].lower(), []).append(("fsbl".index(m[2].lower()), int(m[3]), cesta))
    toky = sorted(s for s in subory if HE_AAC.match(os.path.basename(s))
                  and os.path.splitext(s)[1].lower() in (".mp4", ".m4a", ".aac", ".adts", ".latm", ".loas"))
    if not toky or not PROGRAM:
        print(f"⏭ tokov HE-AAC: {len(toky)}{'' if PROGRAM else ', dekodér nie je'}.")
        return
    print("Varianty `AAC_SBR_VARIANT` (sbr/varianty.rs): 0 = potvrdené (syntéza od tHFAdj, `Q_MLim²`, `S_IndexMapped`, "
          "`δ` zosilnenia aj pri `lAPrev`, bez vyhladenia pri `lAPrev`, záplaty a reset podľa N5203, PS vždy miešanie Ra "
          "ako dekodér základnej úrovne, PS 34 → 20 podľa SP tab. 8.20, pri resete ostane zvyšok Y za rámcom); 32768 = "
          "X_Low všetkých 32 pásiem (predvolene len pod kx rámca analýzy – gh_* K 23); rozbor po rámcoch aj po riadkoch a pásmach QMF. "
          "Vzor ISO = výstup dekodéra HQ (`al_sbr_hq_*`), pri PS dekodéra základnej úrovne (`…_bl`), inak FFmpeg.\n")
    print("Rámce SBR: var = premenná mriežka, sin = sínusovky, vaz = väzba, pre = prechodová obálka `lA`, "
          "reset = reset tabuliek, ps = parametre PS (ps_34 = 34 pásiem, ps_ipd = IPD/OPD, ps_jem = jemná IID, ps_rb = miešanie Rb). Hlavička: a amp_res, s/e štart/koniec, x xover, f freq_scale+alter, "
          "n noise_bands, l limiter_bands+gains, i interpol_freq, h smoothing_mode.\n")
    print("| tok | fs (FFmpeg) | kanálov | vzor | variant 0: fs, vzoriek / vzor, posun | sbr / chyby | "
          f"K (posun) pre varianty {' / '.join(map(str, VARIANTY_HE))} | v0 po kanáloch: K/r prvý zlý rámec×zlých "
          "| v0 proti FFmpeg: K (posun) | energia pásiem v0 [dB] | rámce SBR | hlavičky | výsledok v0 |")
    print("|---|---|---|---|---|---|---|---|---|---|---|---|---|")
    limit = time.monotonic() + 900
    rozbory = []
    for t in toky:
        meno = os.path.basename(t)
        if time.monotonic() > limit:
            print(f"| {meno} | – | – | – | – | – | – | – | – | – | – | – | ⏭ časový limit |")
            continue
        z = os.path.join(PRAC, "he_" + os.path.splitext(meno)[0])
        try:
            info = ffprobe_stopa(t)
            kanalov, fs, fmt = int(info.get("channels", 0)), int(info.get("sample_rate", 0)), info["format_name"]
            vst = ["-ignore_editlist", "1"] if fmt.startswith("mov") else []
            rc, _, _ = spusti(["ffmpeg", "-v", "error", "-y", *vst, "-i", t, "-map", "0:a:0", "-f", "f32le",
                               z + ".ff.f32"])
            ff = nacitaj(z + ".ff.f32", kanalov) if rc == 0 else []
            stem = os.path.splitext(meno)[0].lower()
            nacitany = None
            # PS: vzor dekodéra základnej úrovne (…_bl) – aj k tokom …_new, …_sigN
            zaklad_ps = re.match(r"^(al_sbr_ps_\d+)", stem)
            kand_ps = (stem + "_bl", zaklad_ps[1] + "_bl") if zaklad_ps else ()
            for kand in (stem, *kand_ps, "al_sbr_hq_" + stem[len("al_sbr_"):]):
                nacitany = iso_vzor(kand, vzory, vzory_kanalov)
                if nacitany:
                    break
            if nacitany:
                vzor, bitov, popis = nacitany[0], nacitany[1], "ISO " + nacitany[2]
            else:
                vzor, bitov, popis = ff, 32, "FFmpeg"
            if fmt.startswith("mov"):
                zapis_aul(pakety(t, z + ".data"), z + ".aul")
                forma = ("aul", z + ".aul", hexdump_bajty(info.get("extradata")).hex())
            elif fmt == "loas":
                forma = ("loas", t, None)
            else:
                forma = ("adts", t, None)
        except (RuntimeError, OSError, ValueError, KeyError) as e:
            print(f"| {meno} | – | – | – | – | – | – | – | – | – | – | – | ⏭ {str(e)[:80]} |")
            continue
        varianty = []
        for variant in VARIANTY_HE:
            os.environ["AAC_SBR_VARIANT"] = str(variant)
            try:
                rc, aac, zvuk, vysl, err = nas_dekoduj(forma[0], forma[1], z + f".nas{variant}.f32", forma[2])
            finally:
                os.environ.pop("AAC_SBR_VARIANT", None)
            if rc != 0:
                varianty.append((variant, None, f"kód {rc}: {err[-60:]}", aac, zvuk))
                continue
            nas = nacitaj(z + f".nas{variant}.f32", zvuk.get("kanalov", kanalov))
            if vzor is not ff and len(vzor) == 1 and len(nas) == 2 and nas[0] == nas[1]:
                # mono HE-AAC: implicitné PS bez údajov dá 2 rovnaké kanály, vzor ISO je mono
                nas = nas[:1]
            v = porovnaj(nas, vzor, zaokruhli_na=16 if bitov <= 16 and vzor is not ff else None, okno=16384,
                         najviac=8192, orez=vzor is not ff)
            varianty.append((variant, v, nas, aac, zvuk))
        prvy = varianty[0]
        if prvy[1] is None:
            print(f"| {meno} | {fs} | {kanalov} | {popis} | – | – | – | – | – | – | – | – | ℹ {prvy[2]} |")
            continue
        _, v, nas, aac, zvuk = prvy
        fs_nas = zvuk.get("frekvencia", 0)
        if "chyba" in v:
            print(f"| {meno} | {fs} | {kanalov} | {popis} | {fs_nas} | {aac.get('sbr', 0)} / "
                  f"{aac.get('sbr_chyby', 0)} | – | – | – | – | – | – | ℹ {v['chyba'][:80]} |")
            continue
        n0, r0 = (v["posun"], 0) if v["posun"] >= 0 else (0, -v["posun"])
        en = [sum(x) for x in zip(*(energia_pasiem(nas[c][n0:n0 + v["n"]], fs) for c in range(len(nas))))]
        ev = [sum(x) for x in zip(*(energia_pasiem(vzor[j][r0:r0 + v["n"]], fs) for j in v["poradie"]))]
        celkom = sum(ev) or 1.0
        odch = [10 * math.log10(max(x, 1e-30) / y) for x, y in zip(en, ev) if y > celkom * 1e-6]
        pasma = " ".join(f"{o:+.1f}" for o in odch)
        k_var = " / ".join("–" if x[1] is None or "chyba" in x[1] else f"{x[1]['k']} ({x[1]['posun']})"
                           for x in varianty)
        vysledok = "✅" if v["k"] >= K_MIN and fs_nas == fs else f"ℹ K {v['k']}"
        ramce = " ".join(f"{m} {aac.get('sbr_' + m, 0)}" for m in ("var", "sin", "vaz", "pre", "reset"))
        if aac.get("ps", 0):
            ramce += " " + " ".join(f"{m} {aac.get(m, 0)}" for m in ("ps", "ps_34", "ps_ipd", "ps_jem", "ps_rb"))
        po_kanaloch = k_kanalov_he(nas, vzor, v, orez=vzor is not ff)
        if vzor is not ff and ff:
            vf = porovnaj(nas, ff, okno=16384, najviac=8192)
            proti_ff = "–" if "chyba" in vf else f"{vf['k']} ({vf['posun']})"
        else:
            proti_ff = "= vzor"
        # PS: aj proti vzoru neobmedzeného dekodéra (…_ur) – informatívne
        zaklad = re.match(r"^(al_sbr_ps_\d+)", os.path.splitext(meno)[0].lower())
        if zaklad and zaklad[1] + "_ur" in vzory:
            try:
                ur, _, bitov_ur = nacitaj_wav(vzory[zaklad[1] + "_ur"])
                vu = porovnaj(nas, ur, zaokruhli_na=16 if bitov_ur <= 16 else None, okno=16384, najviac=8192,
                              orez=True)
                proti_ff += "; _ur: " + ("–" if "chyba" in vu else f"{vu['k']} ({vu['posun']})")
            except (OSError, ValueError) as e:
                proti_ff += f"; _ur: {str(e)[:40]}"
        print(f"| {meno} | {fs} | {kanalov} | {popis} | {fs_nas}, {v['vzoriek_nas']} / {v['vzoriek_ref']}, "
              f"{v['posun']} | {aac.get('sbr', 0)} / {aac.get('sbr_chyby', 0)} | {k_var} | {po_kanaloch} | "
              f"{proti_ff} | {pasma} | {ramce} | {aac.get('hlavicky', '–')} | {vysledok} |")
        if os.path.splitext(meno)[0].lower() in ROZBOR_HE and vzor is not ff:
            try:
                riadky = rozbor_ramcov(forma, z, nas, vzor, v)
                if v["k"] < 10:
                    riadky = [diagnostika_posunu(nas, vzor)] + riadky
                rozbory.append((meno, riadky))
            except (OSError, ValueError, KeyError, IndexError) as e:
                rozbory.append((meno, [f"rozbor zlyhal: {str(e)[:80]}"]))
    for meno, riadky in rozbory:
        print(f"\n<details><summary>rozbor po rámcoch: {meno}</summary>\n\n```")
        print("\n".join(riadky))
        print("```\n</details>")


def iso(adresar):
    """Toky AAC-LC z ISO/IEC 14496-26 proti ich vzorom PCM (rozhoduje vzor ISO); FFmpeg proti vzoru informatívne."""
    print("\n#### Konformančné toky ISO/IEC 14496-26 (AAC-LC, D4-0)\n")
    if not adresar or not os.path.isdir(adresar):
        print("⏭ toky ISO/IEC 14496-26 nie sú k dispozícii (pozri D4-0 v súhrne).")
        return
    subory = [os.path.join(k, s) for k, _, ss in os.walk(adresar) for s in ss]
    vzory, vzory_kanalov = {}, {}
    for s in subory:
        if s.lower().endswith(".wav"):
            stem = os.path.splitext(os.path.basename(s))[0].lower()
            vzory.setdefault(stem, s)
            m = VZOR_KANALA.match(stem)
            if m:
                vzory_kanalov.setdefault(m[1], []).append(("fsbl".index(m[2]), int(m[3]), s))
    toky = sorted(s for s in subory if AAC_LC.match(os.path.basename(s))
                  and os.path.splitext(s)[1].lower() in (".mp4", ".m4a", ".3gp", ".aac", ".adts", ".adif", ".latm",
                                                         ".loas"))
    if not toky:
        print(f"⏭ v adresári nie sú toky AAC-LC (`al<nastavenie>_<fs>`); súborov spolu {len(subory)}.")
        return
    print("| tok | formát | fs | kanálov | vzor ISO | FFmpeg proti vzoru: posun, K | náš: vzoriek, posun "
          "| RMS / max [LSB] | K | výsledok |")
    print("|---|---|---|---|---|---|---|---|---|---|")
    stat = {"tokov": len(toky), "vzor": 0, "ff_k16": 0, "posuny": {}, "ff_zle": []}
    limit = time.monotonic() + 420
    for t in toky:
        meno = os.path.basename(t)
        if time.monotonic() > limit:
            print(f"| {meno} | – | – | – | – | – | – | – | – | ⏭ časový limit |")
            continue
        z = os.path.join(PRAC, "iso_" + os.path.splitext(meno)[0])
        try:
            info = ffprobe_stopa(t)
        except RuntimeError as e:
            # napr. ADIF – FFmpeg 8 ho nečíta; rozhranie aac_pcm ADIF nemá
            UPOZORNENIA.append(f"ISO {meno}: FFmpeg tok nečíta ({str(e)[:100]})")
            print(f"| {meno} | ? | – | – | – | – | – | – | – | ⏭ FFmpeg ho nečíta |")
            continue
        kanalov, fs, fmt = int(info.get("channels", 0)), int(info.get("sample_rate", 0)), info["format_name"]
        lc = info.get("profile", "") in ("LC", "")
        # rozhodca dekóduje všetky AU (MP4 bez zoznamu úprav) – rovnako ako náš dekodér
        vst = ["-ignore_editlist", "1"] if fmt.startswith("mov") else []
        rc, _, err = spusti(["ffmpeg", "-v", "error", "-y", *vst, "-i", t, "-map", "0:a:0", "-f", "f32le",
                             z + ".ff.f32"])
        ff = nacitaj(z + ".ff.f32", kanalov) if rc == 0 else []
        stem = os.path.splitext(meno)[0].lower()
        vzor, bitov, popis, ff_vzor, ff_ok = ff, 32, "FFmpeg (vzor ISO nie je)", "–", False
        # konvencia vzoru ISO (s oneskorením kodéra alebo bez neho) sa zmeria na FFmpeg; ak FFmpeg so vzorom
        # dosiahne K ≥ 16, od nášho výstupu sa čaká rovnaký posun a rovnaký rozdiel dĺžky
        cakany_posun, cakany_rozdiel = 0, 0
        try:
            nacitany = iso_vzor(stem, vzory, vzory_kanalov)
        except (ValueError, OSError) as e:
            nacitany, popis = None, f"vzor nečitateľný ({e})"
        if nacitany:
            vzor, bitov, popis = nacitany
            stat["vzor"] += 1
            v = porovnaj(ff, vzor, zaokruhli_na=16 if bitov <= 16 else None, okno=16384, najviac=8192)
            if "chyba" in v:
                ff_vzor = v["chyba"]
            else:
                ff_vzor = f"{v['posun']}, K {v['k']}"
                stat["posuny"][v["posun"]] = stat["posuny"].get(v["posun"], 0) + 1
                ff_ok = v["k"] >= K_MIN
                if ff_ok:
                    stat["ff_k16"] += 1
                    cakany_posun, cakany_rozdiel = v["posun"], v["vzoriek_nas"] - v["vzoriek_ref"]
                else:
                    stat["ff_zle"].append(f"{stem} (K {v['k']})")
        if not PROGRAM:
            print(f"| {meno} | {fmt} | {fs} | {kanalov} | {popis} | {ff_vzor} | – | – | – | ⏭ dekodér ešte nie je |")
            continue
        try:
            if fmt.startswith("mov"):
                zapis_aul(pakety(t, z + ".data"), z + ".aul")
                forma = ("aul", z + ".aul", hexdump_bajty(info.get("extradata")).hex())
            elif fmt == "loas":
                forma = ("loas", t, None)
            elif fmt == "aac":
                forma = ("adts", t, None)
            else:
                raise RuntimeError(f"formát {fmt}")
        except (RuntimeError, OSError) as e:
            CHYBY.append(f"ISO {meno}: {e}")
            print(f"| {meno} | {fmt} | {fs} | {kanalov} | {popis} | {ff_vzor} | – | – | – | ❌ {e} |")
            continue
        rc, aac, zvuk, vysl, err = nas_dekoduj(forma[0], forma[1], z + ".nas.f32", forma[2])
        if rc == 3 and (not lc or forma[0] == "loas"):
            print(f"| {meno} | {fmt} | {fs} | {kanalov} | {popis} | {ff_vzor} | – | – | – | ⏭ nepodporované |")
            continue
        if rc == 3 and fs in BEZ_TABULIEK:
            UPOZORNENIA.append(f"ISO {meno}: {fs} Hz – pásma v N2203 nie sú, hrá vonkajší dekodér")
            print(f"| {meno} | {fmt} | {fs} | {kanalov} | {popis} | {ff_vzor} | – | – | – | "
                  f"⏭ pásma v N2203 nie sú (vonkajší dekodér) |")
            continue
        nas = nacitaj(z + ".nas.f32", zvuk.get("kanalov", kanalov)) if rc == 0 else []
        iso_vzor_je = vzor is not ff
        v = porovnaj(nas, vzor, zaokruhli_na=16 if bitov <= 16 and iso_vzor_je else None, okno=16384,
                     najviac=8192, orez=iso_vzor_je) if rc == 0 else {}
        zle = [] if rc == 0 else [f"kód {rc}: {err[-120:]}"]
        if v and "chyba" not in v and aac.get("pns", 0) > 0:
            # PNS: náhodný šum (aj FFmpeg má proti vzoru K ≈ 4) – energia pásiem zarovnaného výstupu proti vzoru
            # ±SUM_DB, súčet kanálov; posun a počet vzoriek ako pri ostatných tokoch
            n0, r0 = (v["posun"], 0) if v["posun"] >= 0 else (0, -v["posun"])
            en = [sum(x) for x in zip(*(energia_pasiem(nas[c][n0:n0 + v["n"]], fs) for c in range(len(nas))))]
            ev = [sum(x) for x in zip(*(energia_pasiem(vzor[j][r0:r0 + v["n"]], fs) for j in v["poradie"]))]
            celkom = sum(ev) or 1.0
            odch = [10 * math.log10(max(x, 1e-30) / y) for x, y in zip(en, ev) if y > celkom * 1e-6]
            najviac = max(map(abs, odch), default=0.0)
            if najviac > SUM_DB:
                zle.append(f"PNS: energia pásiem {najviac:.1f} dB > {SUM_DB}")
            if (ff_ok or not iso_vzor_je) and v["posun"] != cakany_posun:
                zle.append(f"posun {v['posun']} (FFmpeg {cakany_posun})")
            if vysl.get("chyb", 0):
                zle.append(f"chybných AU {vysl['chyb']}")
            stlpce = (f"{v['vzoriek_nas']} / {v['vzoriek_ref']}, {v['posun']}", f"PNS {aac['pns']}: ≤ {najviac:.1f} dB",
                      f"{v['k']} (šum)")
        elif v and "chyba" not in v:
            if (ff_ok or not iso_vzor_je) and v["posun"] != cakany_posun:
                zle.append(f"posun {v['posun']} (FFmpeg {cakany_posun})")
            if v["k"] < K_MIN:
                prvky = " ".join(f"{k} {aac[k]}" for k in ("sce", "cpe", "lfe", "cce", "ms", "is", "tns", "pulz",
                                                          "kratke") if aac.get(k))
                zle.append(f"K = {v['k']} ({prvky}; po kanáloch {k_kanalov(nas, vzor, v)})")
            if (ff_ok or not iso_vzor_je) and v["vzoriek_nas"] - v["vzoriek_ref"] != cakany_rozdiel:
                zle.append(f"vzoriek {v['vzoriek_nas']} / {v['vzoriek_ref']} (FFmpeg o {cakany_rozdiel} viac)")
            if vysl.get("chyb", 0):
                zle.append(f"chybných AU {vysl['chyb']}")
            stlpce = (f"{v['vzoriek_nas']} / {v['vzoriek_ref']}, {v['posun']}", f"{lsb(v['rms'])} / {lsb(v['max'])}",
                      str(v["k"]))
        else:
            zle.append(v.get("chyba", "nedekódované") if v else "nedekódované")
            stlpce = ("–", "–", "–")
        znacka = "❌ "
        if zle and stem in ZNAME_ISO and iso_vzor_je and not ff_ok:
            # známy rozdiel: so vzorom ISO sa nezhoduje ani FFmpeg – upozornenie pre D, nie chyba behu; rozbor:
            # náš výstup proti FFmpeg (ak sa zhodujú, odchýlka je vo vzore alebo v spoločnom výklade normy)
            proti_ff = ""
            if rc == 0 and ff:
                vf = porovnaj(nas, ff, okno=16384, najviac=8192)
                if "chyba" not in vf:
                    proti_ff = f"; náš proti FFmpeg K {vf['k']} (po kanáloch {k_kanalov(nas, ff, vf)})"
            UPOZORNENIA.append(f"ISO {meno}: známe ({ZNAME_ISO[stem]}): " + "; ".join(zle) + proti_ff)
            znacka = "⚠ známe – "
        elif zle:
            CHYBY.append(f"ISO {meno}: " + "; ".join(zle))
        print(f"| {meno} | {fmt} | {fs} | {kanalov} | {popis} | {ff_vzor} | {stlpce[0]} | {stlpce[1]} | "
              f"{stlpce[2]} | {znacka + '; '.join(zle)[:240] if zle else '✅'} |")
    posuny = ", ".join(f"{p}: {n}×" for p, n in sorted(stat["posuny"].items(), key=lambda x: -x[1]))
    print(f"\n**Toky ISO:** {stat['tokov']}, so vzorom ISO {stat['vzor']}; FFmpeg proti vzoru K ≥ {K_MIN} pri "
          f"{stat['ff_k16']} z {stat['vzor']}; posun vzoru proti všetkým AU (vzoriek: počet tokov): {posuny or '–'}")
    if stat["ff_zle"]:
        print(f"\nFFmpeg sa so vzorom ISO nezhoduje (K < {K_MIN}; rozhoduje vzor ISO, nie FFmpeg): "
              + ", ".join(stat["ff_zle"]))


# ---------------------------------------------------------------- media (kontajner + DekoderZvuku)

def media(riadky):
    print("\n#### AAC cez kontajnery balíka media (`media_mpa --kontajner`, so zoznamom úprav)\n")
    if not MEDIA:
        print("⏭ media_mpa nebol zadaný (AAC ešte nie je zapojený do `media` ako DekoderZvuku).")
        return
    print("| tok | kontajner | vzoriek media / rozhodca | posun | RMS / max [LSB] | K | výsledok |")
    print("|---|---|---|---|---|---|---|")
    for r in riadky:
        if "media" not in r:
            continue
        rc, out, err = r["media"]
        if rc != 0:
            print(f"| {r['meno']} | {kontajner_text(r)} | – | – | – | – | ⏭ media AAC nedekóduje ({err[-80:]}) |")
            continue
        ref = nacitaj(os.path.join(PRAC, r["meno"] + ".refm.f32"), r["ref_kanalov"])
        nas = nacitaj(os.path.join(PRAC, r["meno"] + ".media.f32"), r["ref_kanalov"])
        v = porovnaj(nas, ref)
        if "chyba" in v:
            CHYBY.append(f"media {r['meno']}: {v['chyba']}")
            print(f"| {r['meno']} | {kontajner_text(r)} | – | – | – | – | ❌ {v['chyba']} |")
            continue
        # FFmpeg pri M4A koniec podľa zoznamu úprav neoreže – media smie byť kratšie najviac o rámec
        rozdiel = v["vzoriek_ref"] - v["vzoriek_nas"]
        dlzka_ok = rozdiel == 0 or (r["kontajner"] == "m4a" and 0 <= rozdiel < 1024)
        ok = dlzka_ok and v["posun"] == 0 and v["k"] >= K_MIN and "chyb=0" in out
        if not ok:
            CHYBY.append(f"media {r['meno']}: vzoriek {v['vzoriek_nas']} / {v['vzoriek_ref']}, posun {v['posun']}, "
                         f"K {v['k']}, {out.strip()[-120:]}")
        print(f"| {r['meno']} | {kontajner_text(r)} | {v['vzoriek_nas']} / {v['vzoriek_ref']} | {v['posun']} | "
              f"{lsb(v['rms'])} / {lsb(v['max'])} | {v['k']} | {'✅' if ok else '❌'} |")


# ---------------------------------------------------------------- hlavný postup

def main():
    verzia = spusti(["ffmpeg", "-hide_banner", "-version"])[1].splitlines()[:1]
    print(f"Rozhodca: {verzia[0] if verzia else 'FFmpeg nenájdený'} (kodér `aac`, dekodér `aac` v plávajúcej čiarke).")
    if PROGRAM:
        print(f"Náš dekodér: `{os.path.basename(PROGRAM)}` – hranica K = {K_MIN} (ISO/IEC 14496-4 Cor. 2).")
    else:
        print("\n> ⏭ **Dekodér ešte nie je** (`aac-dekoder/examples/aac_pcm.rs` neexistuje alebo sa nezostavil) – "
              "sada a vzorové PCM sa vytvoria, rozhodca sa skontroluje sám, porovnanie sa preskočí. Rozhranie je "
              "opísané v `aac-dekoder/nastroje/over_aac.py`.")
    riadky = sada()
    with concurrent.futures.ThreadPoolExecutor(max_workers=max(2, os.cpu_count() or 2)) as ex:
        riadky = list(ex.map(priprav, riadky))
    print(f"\nSada: {len(riadky)} tokov, vytvorené za {time.monotonic() - ZACIATOK:.0f} s.\n")
    print("| tok | skupina | kontajner | fs | kanálov | B | vzoriek náš / rozhodca | posun | RMS / max [LSB] | K "
          "| s16 rozdielnych (max) | pokrytie | poznámka | výsledok |")
    print("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|")
    pocty = {}
    spolu = {}
    for r in riadky:
        stav, st = vyhodnot(r)
        pocty[stav] = pocty.get(stav, 0) + 1
        if "nas" in r:
            for k, hodnota in r["nas"][1].items():
                spolu[k] = spolu.get(k, 0) + hodnota
        print(f"| {r['meno']} | {r['skupina']} | {kontajner_text(r)} | {r['fs']} | {r['kanalov']} | "
              f"{r.get('velkost', '–')} | {' | '.join(st)} | {stav} |")
    if spolu:
        print("\nPokrytie spolu (aac_pcm): " + ", ".join(f"{k} {v}" for k, v in spolu.items() if k != "aot"))
    samokontrola(riadky)
    nastroje_kodera(riadky)
    media(riadky)
    iso(A.iso)
    try:
        iso_he(A.iso)
    except Exception as e:  # informatívna časť nesmie zhodiť rozhodcu
        UPOZORNENIA.append(f"HE-AAC: časť zlyhala ({type(e).__name__}: {str(e)[:120]})")
    print("\n**Spolu:** " + ", ".join(f"{k} {v}" for k, v in sorted(pocty.items())) +
          f" · čas {time.monotonic() - ZACIATOK:.0f} s")
    if UPOZORNENIA:
        print("\n**Upozornenia (nebránia):**\n")
        for u in UPOZORNENIA:
            print(f"- {u}")
    if CHYBY:
        print("\n**Nezhody:**\n")
        for c in CHYBY:
            print(f"- {c}")
        sys.exit(1)


main()
