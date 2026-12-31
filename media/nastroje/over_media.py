#!/usr/bin/env python3
"""Nezávislé overenie čítačiek kontajnerov ORCHIDEE (balík media) – len v CI, nie súčasť programu.

Rozhodcami sú cudzie nástroje: FFmpeg vytvorí skúšobné súbory rôznymi kodekmi a nastaveniami zapisovača,
MKVToolNix (mkvmerge, ak je) ich prebalí iným zapisovačom (lacing, iné rozloženie), ffprobe vypíše pakety
(čas, trvanie, kľúčovosť, veľkosť, MD5 obsahu). Náš program `media_pakety` musí dať bit po bite tie isté pakety.
Porovnáva sa poradie paketov v rámci každej stopy (poradie medzi stopami norma neurčuje; my čítame súvisle
v poradí súboru). PCM sa porovná ako celý tok bajtov stopy (rozdelenie PCM na pakety norma neurčuje).
Pripustené a vypísané rozdiely – každý je overiteľný z ostatných údajov:
- čas ďalších rámcov lacingu a trvanie z DefaultDuration ±1 tik (my k najbližšiemu tiku, FFmpeg nadol),
- trvanie zo súboru, ktoré presne sedí s časom ďalšieho paketu (FFmpeg hlási dĺžku rámca), a trvanie
  posledného paketu stopy (BlockDuration, posledná vzorka),
- stály posun PTS celej stopy pri zhodných DTS: FFmpeg pri záporných posunoch zobrazenia posunie PTS, aby
  PTS ≥ DTS; podľa ISO/IEC 14496-12 platí PTS = DTS + posun,
- MPEG-TS: čas ďalších rámcov zvuku v tom istom PES ±1 tik (my presne z počtu vzoriek a PTS PES, FFmpeg sčíta
  zaokrúhlené trvania rámcov),
- MPEG-TS, video Annex B: nulový bajt (zero_byte) pred počiatočným kódom 00 00 01 patrí podľa ITU-T H.264/H.265
  príloha B k prístupovej jednotke za ním (my), FFmpeg ho nechá v predošlom pakete – overí sa, že celý tok
  stopy je bit po bite rovnaký a hranice paketov sa líšia len o tento nulový bajt (obsah paketov je tým určený).

Použitie: over_media.py <cesta k media_pakety> <pracovný priečinok> [cesta k media_mpa]
S tretím argumentom sa súbory Ogg aj dekódujú (`kontajner::otvor` + `DekoderZvuku`, príklad `media_mpa
--kontajner`) a porovnajú s dekódovaním FFmpeg: počet vzoriek po pre-skip a orezaní stránkou EOS (RFC 7845 §4.1,
§4.5) presne ako rozhodca, FLAC bit po bite, Opus s odstupom signálu od rozdielu ≥ 100 dB (dekodér FFmpeg nie je
bitovo zhodný s libopus; bitovú presnosť proti libopus overuje over_opus.py). Vorbis podrobne over_vorbis.py.
Návratový kód 0 = všetko sedí. Výsledok je tabuľka v Markdowne (pre súhrn CI).
"""

import hashlib
import json
import math
import os
import shutil
import subprocess
import sys

PROGRAM = sys.argv[1]
PRAC = sys.argv[2]
DEKODER = sys.argv[3] if len(sys.argv) > 3 else None
os.makedirs(PRAC, exist_ok=True)
CHYBY = []
RIADKY = []

OBRAZ = ["-f", "lavfi", "-i", "testsrc2=size=320x240:rate=25:duration=3"]
ZVUK = ["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000:duration=3", "-ac", "2"]
ZVUK44 = ["-f", "lavfi", "-i", "sine=frequency=1000:sample_rate=44100:duration=3"]

# meno, prípona, argumenty FFmpeg (bez vstupu a výstupu)
VARIANTY = [
    ("h264_flac", "mkv", OBRAZ + ZVUK + ["-c:v", "libx264", "-g", "12", "-bf", "2", "-c:a", "flac"]),
    ("vp9_opus", "webm", OBRAZ + ZVUK + ["-c:v", "libvpx-vp9", "-g", "10", "-deadline", "realtime", "-c:a", "libopus"]),
    ("hevc_ac3", "mkv", OBRAZ + ZVUK + ["-c:v", "libx265", "-x265-params", "log-level=none:keyint=10", "-c:a", "ac3"]),
    ("mpeg2_mp2", "mkv", OBRAZ + ZVUK + ["-c:v", "mpeg2video", "-c:a", "mp2"]),
    ("vp8_vorbis", "webm", OBRAZ + ZVUK + ["-c:v", "libvpx", "-deadline", "realtime", "-c:a", "libvorbis"]),
    ("pcm16_mp3", "mkv", ZVUK44 + ZVUK + ["-map", "0", "-map", "1", "-c:a:0", "pcm_s16le", "-c:a:1", "libmp3lame"]),
    ("pcm24_f32", "mkv", ZVUK + ZVUK44 + ["-map", "0", "-map", "1", "-c:a:0", "pcm_s24le", "-c:a:1", "pcm_f32le"]),
    ("zivy_webm", "webm", OBRAZ + ZVUK + ["-c:v", "libvpx-vp9", "-deadline", "realtime", "-c:a", "libopus", "-live", "1"]),
    ("male_zhluky", "mkv", OBRAZ + ZVUK + ["-c:v", "libx264", "-c:a", "flac", "-cluster_time_limit", "100", "-cluster_size_limit", "20000"]),
    # dlhší súbor (≈ 20 MB) – čítanie ide cez viac dávok po 4 MiB
    ("dlhy_h264_opus", "mkv", ["-f", "lavfi", "-i", "testsrc2=size=1280x720:rate=30:duration=40"] + ZVUK[:3]
     + ["sine=frequency=440:sample_rate=48000:duration=40", "-ac", "2", "-c:v", "libx264", "-preset", "ultrafast",
        "-b:v", "4M", "-c:a", "libopus"]),
    # MP4 a MOV (L3): zoznamy úprav (snímky B, posun AAC), moov na konci aj na začiatku, fragmenty, QuickTime PCM
    ("mp4_h264_aac", "mp4", OBRAZ + ZVUK + ["-c:v", "libx264", "-bf", "2", "-g", "12", "-c:a", "aac"]),
    ("mp4_rychly_start", "mp4", OBRAZ + ZVUK + ["-c:v", "libx264", "-c:a", "aac", "-movflags", "+faststart"]),
    ("mp4_hevc_ac3", "mp4", OBRAZ + ZVUK + ["-c:v", "libx265", "-tag:v", "hvc1", "-x265-params", "log-level=none", "-c:a", "ac3"]),
    ("mp4_vp9_opus", "mp4", OBRAZ + ZVUK + ["-c:v", "libvpx-vp9", "-deadline", "realtime", "-c:a", "libopus"]),
    ("mp4_av1_flac", "mp4", OBRAZ + ZVUK + ["-c:v", "libaom-av1", "-cpu-used", "8", "-g", "10", "-c:a", "flac", "-strict", "-2"]),
    ("mp4_mp3", "mp4", OBRAZ + ZVUK + ["-c:v", "mpeg4", "-c:a", "libmp3lame"]),
    ("mp4_fragmenty", "mp4", OBRAZ + ZVUK + ["-c:v", "libx264", "-g", "12", "-c:a", "aac", "-movflags", "frag_keyframe+empty_moov"]),
    ("mp4_fragmenty_moof", "mp4", OBRAZ + ZVUK + ["-c:v", "libx264", "-g", "12", "-c:a", "aac", "-movflags", "frag_keyframe+empty_moov+default_base_moof"]),
    ("mp4_cmaf", "mp4", OBRAZ + ZVUK + ["-c:v", "libx264", "-g", "25", "-c:a", "aac", "-movflags", "cmaf+frag_keyframe+empty_moov+separate_moof"]),
    ("m4a_aac", "m4a", ZVUK + ["-c:a", "aac"]),
    ("mov_h264_sowt", "mov", OBRAZ + ZVUK + ["-c:v", "libx264", "-c:a", "pcm_s16le"]),
    ("mov_twos", "mov", ZVUK + ["-c:a", "pcm_s16be"]),
    ("mov_in24", "mov", ZVUK + ["-c:a", "pcm_s24be"]),
    ("mov_fl32", "mov", ZVUK + ["-c:a", "pcm_f32be"]),
    ("mov_prores_s24le", "mov", OBRAZ + ZVUK + ["-c:v", "prores_ks", "-c:a", "pcm_s24le"]),
    # MPEG-TS a M2TS (L4): zvuk vyrezaný po rámcoch (ADTS, AC-3, E-AC-3, MPEG audio, Opus), video po PES
    ("ts_h264_aac", "ts", OBRAZ + ZVUK + ["-c:v", "libx264", "-bf", "2", "-g", "12", "-c:a", "aac"]),
    ("ts_hevc_opus", "ts", OBRAZ + ZVUK + ["-c:v", "libx265", "-x265-params", "log-level=none:keyint=10", "-c:a", "libopus"]),
    ("ts_mpeg2_mp2", "ts", OBRAZ + ZVUK + ["-c:v", "mpeg2video", "-c:a", "mp2"]),
    ("ts_mpeg2_mp3_44k", "ts", OBRAZ + ZVUK44 + ["-c:v", "mpeg2video", "-c:a", "libmp3lame"]),
    ("ts_aac_44k", "ts", ZVUK44 + ["-c:a", "aac"]),
    ("ts_mpeg4_eac3", "ts", OBRAZ + ZVUK + ["-c:v", "mpeg4", "-c:a", "eac3"]),
    ("ts_dva_zvuky", "ts", OBRAZ + ZVUK + ZVUK44 + ["-map", "0", "-map", "1", "-map", "2", "-c:v", "libx264",
                                                   "-c:a:0", "ac3", "-c:a:1", "mp2"]),
    ("m2ts_h264_ac3", "m2ts", OBRAZ + ZVUK + ["-c:v", "libx264", "-c:a", "ac3", "-mpegts_m2ts_mode", "1"]),
    ("ts_vysoky_tok", "ts", ["-f", "lavfi", "-i", "testsrc2=size=1280x720:rate=30:duration=20"] + ZVUK[:3]
     + ["sine=frequency=440:sample_rate=48000:duration=20", "-ac", "2", "-c:v", "libx264", "-preset", "ultrafast",
        "-b:v", "6M", "-c:a", "aac", "-mpegts_flags", "+resend_headers"]),
    ("av1_opus", "mkv", OBRAZ + ZVUK + ["-c:v", "libaom-av1", "-cpu-used", "8", "-g", "10", "-c:a", "libopus"]),
    # Ogg (RFC 3533, RFC 7845): Opus s pre-skip a orezaním konca, 5.1, 20 ms aj 60 ms, FLAC v Ogg, Vorbis
    ("ogg_opus", "opus", ZVUK + ["-c:a", "libopus"]),
    ("ogg_opus_mono_60ms", "opus", ZVUK44 + ["-ac", "1", "-c:a", "libopus", "-frame_duration", "60"]),
    ("ogg_opus_51", "opus", ["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000:duration=3",
                             "-af", "pan=5.1|c0=c0|c1=c0|c2=c0|c3=c0|c4=c0|c5=c0", "-c:a", "libopus"]),
    ("ogg_flac", "oga", ZVUK44 + ["-c:a", "flac"]),
    ("ogg_vorbis", "ogg", ZVUK + ["-c:a", "libvorbis"]),
    # FLV: pôvodné kodeky aj Enhanced RTMP (HEVC, AV1, VP9)
    ("flv_h264_aac", "flv", OBRAZ + ZVUK44 + ["-c:v", "libx264", "-bf", "2", "-g", "12", "-c:a", "aac"]),
    ("flv_h264_mp3", "flv", OBRAZ + ZVUK44 + ["-c:v", "libx264", "-c:a", "libmp3lame"]),
    ("flv_hevc_aac", "flv", OBRAZ + ZVUK + ["-c:v", "libx265", "-x265-params", "log-level=none:keyint=10", "-c:a", "aac"]),
    ("flv_av1_aac", "flv", OBRAZ + ZVUK + ["-c:v", "libaom-av1", "-cpu-used", "8", "-g", "10", "-c:a", "aac"]),
    ("flv_vp9_mp3", "flv", OBRAZ + ZVUK44 + ["-c:v", "libvpx-vp9", "-deadline", "realtime", "-c:a", "libmp3lame"]),
    ("flv_sorenson_pcm", "flv", OBRAZ + ZVUK44 + ["-c:v", "flv", "-c:a", "pcm_s16le"]),
    ("flv_alaw", "flv", ZVUK + ["-ar", "8000", "-ac", "1", "-c:a", "pcm_alaw"]),
    # AVI: obrazy B (MPEG-4), rôzny zvuk, veľký index OpenDML
    ("avi_mjpeg_pcm8", "avi", OBRAZ + ZVUK + ["-c:v", "mjpeg", "-pix_fmt", "yuvj422p", "-c:a", "pcm_u8"]),
    ("mov_mjpeg_pcm", "mov", OBRAZ + ZVUK + ["-c:v", "mjpeg", "-pix_fmt", "yuvj420p", "-c:a", "pcm_s16le"]),
    ("mkv_mjpeg_mp3", "mkv", OBRAZ + ZVUK + ["-c:v", "mjpeg", "-pix_fmt", "yuvj420p", "-c:a", "libmp3lame"]),
    ("avi_mpeg4_mp3", "avi", OBRAZ + ZVUK + ["-c:v", "mpeg4", "-bf", "2", "-g", "24", "-c:a", "libmp3lame"]),
    ("avi_mpeg4_ac3", "avi", OBRAZ + ZVUK + ["-c:v", "mpeg4", "-bf", "2", "-g", "12", "-c:a", "ac3"]),
    ("avi_mpeg4_pcm", "avi", OBRAZ + ZVUK44 + ["-c:v", "mpeg4", "-c:a", "pcm_s16le"]),
    ("avi_mpeg2_mp2", "avi", OBRAZ + ZVUK + ["-c:v", "mpeg2video", "-c:a", "mp2"]),
    ("avi_h264_aac", "avi", OBRAZ + ZVUK + ["-c:v", "libx264", "-bf", "0", "-c:a", "aac"]),
    # surové toky AC-3 a E-AC-3 (`media::ac3_subor`): FFmpeg počíta čas v 1/90 000 s – pri 48 a 32 kHz presne
    ("surovy_ac3_51", "ac3", ["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000:duration=3", "-ac", "6",
                               "-c:a", "ac3", "-b:a", "448k"]),
    ("surovy_ac3_32k", "ac3", ["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=32000:duration=3", "-ac", "2",
                                "-c:a", "ac3"]),
    ("surovy_eac3", "eac3", ZVUK + ["-c:a", "eac3"]),
    # surové MPEG audio (`media::mpa_subor`, aj internetové rádio D5): bez hlavičky Xing, so značkou ID3v2 od FFmpeg
    ("surovy_mp3_cbr", "mp3", ZVUK44 + ["-c:a", "libmp3lame", "-b:a", "128k", "-write_xing", "0"]),
    ("surovy_mp3_vbr", "mp3", ZVUK + ["-c:a", "libmp3lame", "-q:a", "4", "-write_xing", "0"]),
    ("surovy_mp2", "mp2", ZVUK + ["-c:a", "mp2", "-b:a", "192k"]),
    # surový AAC v ADTS (`media::adts_subor`, aj internetové rádio AAC – žiadosť A5): paket = celý rámec ADTS
    ("surovy_aac_adts", "aac", ZVUK44 + ["-c:a", "aac", "-b:a", "128k"]),
    ("surovy_aac_adts_mono", "aac", ZVUK + ["-ac", "1", "-c:a", "aac", "-b:a", "64k"]),
]

# formáty, ktoré LÝRA vie čítať aj ako živý prúd zo siete (D5) – `media_pakety --zivo` musí dať to isté ako súbor
ZIVE = (".ts", ".m2ts", ".mp3", ".mp2", ".aac", ".mp4", ".m4a", ".mov", ".opus", ".oga", ".ogg")


def ffmpeg(vystup, argumenty):
    r = subprocess.run(["ffmpeg", "-v", "error", "-y"] + argumenty + [vystup], capture_output=True, text=True)
    return r.returncode == 0, r.stderr.strip()[-300:]


def tok_rozhodcu(cesta, index):
    """MD5 všetkých údajov stopy za sebou (FFmpeg kopíruje pakety bez zmeny do surového výstupu)."""
    r = subprocess.run(["ffmpeg", "-v", "error", "-i", cesta, "-map", f"0:{index}", "-c", "copy", "-f", "data", "-"],
                       capture_output=True, check=True)
    return hashlib.md5(r.stdout).hexdigest(), len(r.stdout)


def rozhodca(cesta):
    r = subprocess.run(["ffprobe", "-v", "error", "-show_packets", "-show_streams", "-show_data_hash", "MD5",
                        "-of", "json", cesta], capture_output=True, text=True, check=True)
    j = json.loads(r.stdout)
    if cesta.endswith(".flv"):
        # FLV zoznam stôp nemá; my dávame obraz ako prvý, FFmpeg podľa prvej značky v súbore
        poradie = sorted(j["streams"], key=lambda s: s["codec_type"] != "video")
        nove = {s["index"]: i for i, s in enumerate(poradie)}
        for s in j["streams"]:
            s["index"] = nove[s["index"]]
        for p in j["packets"]:
            p["stream_index"] = nove[p["stream_index"]]
    # PCM: rozdelenie na pakety norma neurčuje (každé je správne) – porovná sa celý tok stopy
    pcm = {s["index"] for s in j.get("streams", []) if s.get("codec_name", "").startswith("pcm_")}
    pakety = []
    for p in j.get("packets", []):
        pakety.append({
            "stopa": p["stream_index"],
            "pts": p.get("pts"),
            "dts": p.get("dts"),
            "trvanie": p.get("duration"),
            "kluc": "K" in p.get("flags", ""),
            "velkost": int(p["size"]),
            "md5": p.get("data_hash", "").split(":")[-1],
        })
    kodeky = {s["index"]: s.get("codec_name", "") for s in j.get("streams", [])}
    if cesta.endswith(".avi"):
        # zvuk v rámcoch: náš čas je v 1/90 000 s, pri AAC vo vzorkách, FFmpeg ráta v jednotkách prúdu
        for s in j.get("streams", []):
            cit, men = (int(x) for x in s["time_base"].split("/"))
            tikov = int(s["sample_rate"]) if s["codec_name"] == "aac" else 90_000
            for p in pakety:
                if p["stopa"] == s["index"] and s["codec_type"] == "audio":
                    for k in ("pts", "dts", "trvanie"):
                        p[k] = None if p[k] is None else round(p[k] * tikov * cit / men)
    if cesta.endswith((".ac3", ".eac3", ".mp3", ".mp2", ".aac")):
        # surový tok: náš čas je v 1/frekvencia (presne z počtu vzoriek), FFmpeg v time_base prúdu
        # (AC-3: 1/90 000, MPEG audio: 1/14 112 000)
        for s in j.get("streams", []):
            cit, men = (int(x) for x in s["time_base"].split("/"))
            f = int(s["sample_rate"])
            for p in pakety:
                if p["stopa"] == s["index"]:
                    for k in ("pts", "dts", "trvanie"):
                        if p[k] is not None and (p[k] * f * cit) % men == 0:
                            p[k] = p[k] * f * cit // men
    return pakety, pcm, kodeky


def nas(cesta, *argumenty):
    r = subprocess.run([PROGRAM, cesta, *argumenty], capture_output=True, text=True)
    pakety, stopy, citani, toky = [], 0, None, {}
    for riadok in r.stdout.splitlines():
        slova = riadok.split()
        if not slova:
            continue
        pole = dict(s.split("=", 1) for s in slova[1:] if "=" in s)
        if slova[0] == "STOPA":
            stopy += 1
        elif slova[0] == "PAKET":
            cislo = lambda k: None if pole[k] == "-" else int(pole[k])
            pakety.append({"stopa": int(pole["stopa"]), "pts": cislo("pts"), "dts": cislo("dts"),
                           "trvanie": cislo("trvanie"),
                           "kluc": pole["kluc"] == "1", "velkost": int(pole["velkost"]), "md5": pole["md5"],
                           "blok": pole.get("blok"), "zaciatok": pole.get("zaciatok", ""),
                           "orezat": int(pole.get("orezat", 0)), "orezat_zaciatok": int(pole.get("orezat_zaciatok", 0))})
        elif slova[0] == "TOK":
            toky[int(pole["index"])] = (pole["md5"], int(pole["bajtov"]))
        elif slova[0] == "VYSLEDOK":
            citani = pole.get("citani")
        elif slova[0] == "CHYBA":
            raise RuntimeError(riadok)
    if r.returncode != 0:
        raise RuntimeError(f"návratový kód {r.returncode}: {r.stderr.strip()}")
    return pakety, stopy, citani, toky


def porovnaj(meno, cesta):
    try:
        ocak, pcm, kodeky = rozhodca(cesta)
        moje, stopy, citani, toky = nas(cesta)
        zo_suboru = moje
        pcm_zhoda = []
        for i in sorted(pcm):
            md5, n = tok_rozhodcu(cesta, i)
            if toky.get(i) != (md5, n):
                raise RuntimeError(f"tok PCM stopy {i}: náš {toky.get(i)}, rozhodca {(md5, n)}")
            pcm_zhoda.append(f"tok PCM stopy {i} ({n} B) bit po bite")
        ocak = [p for p in ocak if p["stopa"] not in pcm]
        moje = [p for p in moje if p["stopa"] not in pcm]
    except Exception as e:  # noqa: BLE001 – každá chyba je výsledok skúšky
        CHYBY.append(f"{meno}: {e}")
        RIADKY.append(f"| {meno} | – | – | ❌ {e} |")
        return
    nezhody, poznamky = [], []
    if len(ocak) != len(moje):
        nezhody.append(f"paketov {len(moje)}, rozhodca {len(ocak)}")
    # poradie medzi stopami norma neurčuje (my čítame súvisle v poradí súboru, FFmpeg niekedy podľa DTS) –
    # porovnáva sa poradie paketov v rámci každej stopy
    for stopa in sorted({p["stopa"] for p in ocak} | {p["stopa"] for p in moje}):
        a_s = [p for p in moje if p["stopa"] == stopa]
        b_s = [p for p in ocak if p["stopa"] == stopa]
        if len(a_s) != len(b_s):
            nezhody.append(f"stopa {stopa}: paketov {len(a_s)}, rozhodca {len(b_s)}")
            continue
        # stály posun PTS pri rovnakých DTS: FFmpeg pri záporných posunoch zobrazenia (trun v1, ctts v1) posunie
        # všetky PTS, aby PTS ≥ DTS; podľa ISO/IEC 14496-12 je PTS = DTS + posun bez ďalšieho posunu
        rozdiely = {b["pts"] - a["pts"] for a, b in zip(a_s, b_s) if a["pts"] is not None and b["pts"] is not None}
        dts_rovnake = all(a["dts"] is not None and a["dts"] == b["dts"] for a, b in zip(a_s, b_s))
        posun_pts = 0
        if len(rozdiely) == 1 and dts_rovnake and 0 not in rozdiely:
            posun_pts = rozdiely.pop()
            poznamky.append(f"stopa {stopa}: FFmpeg posúva PTS o {posun_pts} (PTS ≥ DTS), my PTS = DTS + posun (ISO/IEC 14496-12)")
        if cesta.endswith((".ts", ".m2ts")) and kodeky.get(stopa) in ("h264", "hevc") and \
                [p["velkost"] for p in a_s] != [p["velkost"] for p in b_s]:
            # zero_byte pred počiatočným kódom: hranice sa smú líšiť len o nulový bajt na začiatku nášho paketu
            md5, n = tok_rozhodcu(cesta, stopa)
            if toky.get(stopa) != (md5, n):
                nezhody.append(f"stopa {stopa}: tok {toky.get(stopa)}, rozhodca {(md5, n)}")
                continue
            z = [1 if p["zaciatok"].startswith("00000001") else 0 for p in a_s] + [0]
            # prvý paket toku si svoj nulový bajt nechá aj u FFmpeg (nie je predošlý paket)
            ok = all(b["velkost"] == a["velkost"] - (z[i] if i else 0) + (z[i + 1] if i + 1 < len(a_s) else 0)
                     for i, (a, b) in enumerate(zip(a_s, b_s)))
            if not ok:
                nezhody.append(f"stopa {stopa}: hranice paketov sa líšia viac ako o zero_byte")
                continue
            posunutych = sum(1 for a, b in zip(a_s, b_s) if a["velkost"] != b["velkost"] or a["md5"] != b["md5"])
            poznamky.append(f"stopa {stopa}: tok {n} B bit po bite, {posunutych} paketov s nulovým bajtom zero_byte "
                            "na začiatku (H.26x príloha B), FFmpeg ho dáva na koniec predošlého")
            a_s = [dict(a, md5=b["md5"], velkost=b["velkost"]) for a, b in zip(a_s, b_s)]
        if cesta.endswith(".ogg") and kodeky.get(stopa) == "vorbis" and b_s[0]["trvanie"]:
            # prvý paket Vorbis nedá žiadny zvuk: u nás trvá 0, FFmpeg mu dá čas pred začiatkom
            b_s = [dict(b_s[0], pts=b_s[0]["pts"] + b_s[0]["trvanie"], trvanie=0), *b_s[1:]]
            poznamky.append(f"stopa {stopa}: prvý paket Vorbis bez zvuku (FFmpeg mu dáva čas pred začiatkom)")
        if cesta.endswith(".avi"):
            bez_casu = sum(b["pts"] is None for b in b_s)
            casy = [a["pts"] for a in a_s]
            if len(set(casy)) < len(casy):
                nezhody.append(f"stopa {stopa}: dva pakety majú rovnaký čas")
            if bez_casu:
                poznamky.append(f"stopa {stopa}: {bez_casu} obrazov bez času u rozhodcu")
            b_s = [dict(b, pts=a["pts"] + posun_pts) if b["pts"] is None or abs(b["pts"] - posun_pts - a["pts"]) <= 1
                   and b["trvanie"] != 1 else b for a, b in zip(a_s, b_s)]
            b_s = [dict(b, dts=a["dts"]) if a["dts"] is not None and abs((b["dts"] or 0) - a["dts"]) <= 1 else b
                   for a, b in zip(a_s, b_s)]
        zaokruhlenych = trvani_zaokruhlenych = trvani_zo_suboru = 0
        predosly_blok = None
        for i, (a, b) in enumerate(zip(a_s, b_s)):
            v_lacingu = a["blok"] is not None and predosly_blok == a["blok"]
            predosly_blok = a["blok"]
            b = dict(b, pts=None if b["pts"] is None else b["pts"] - posun_pts)
            if v_lacingu and a["pts"] is not None and b["pts"] is not None and abs(a["pts"] - b["pts"]) == 1:
                zaokruhlenych += 1
                b["pts"] = a["pts"]
            if v_lacingu and a["dts"] is not None and b["dts"] is not None and abs(a["dts"] - b["dts"]) == 1:
                b["dts"] = a["dts"]
            for k in ("pts", "kluc", "velkost", "md5"):
                if a[k] != b[k]:
                    nezhody.append(f"stopa {stopa} paket {i} {k}: náš {a[k]}, rozhodca {b[k]}")
            if a["dts"] is not None and b["dts"] is not None and a["dts"] != b["dts"]:
                nezhody.append(f"stopa {stopa} paket {i} dts: náš {a['dts']}, rozhodca {b['dts']}")
            if a["trvanie"] is not None and b["trvanie"] is not None and a["trvanie"] != b["trvanie"]:
                dalsi = a_s[i + 1]["pts"] if i + 1 < len(a_s) else None
                if abs(a["trvanie"] - b["trvanie"]) == 1:
                    trvani_zaokruhlenych += 1  # DefaultDuration nie je násobok tiku: my k najbližšiemu, FFmpeg nadol
                elif dalsi is not None and a["pts"] is not None and a["trvanie"] == dalsi - a["pts"]:
                    trvani_zo_suboru += 1  # trvanie zo súboru presne sedí s časom ďalšieho paketu
                elif i + 1 == len(a_s):
                    poznamky.append(f"posledný paket stopy {stopa}: trvanie zo súboru {a['trvanie']}, rámec {b['trvanie']}")
                else:
                    nezhody.append(f"stopa {stopa} paket {i} trvanie: náš {a['trvanie']}, rozhodca {b['trvanie']}")
            if len(nezhody) > 5:
                break
        if zaokruhlenych:
            if cesta.endswith((".ts", ".m2ts")):
                poznamky.append(f"stopa {stopa}: čas {zaokruhlenych} ďalších rámcov v PES ±1 tik (my presne z počtu vzoriek, rozhodca súčtom zaokrúhlených trvaní)")
            else:
                poznamky.append(f"stopa {stopa}: čas {zaokruhlenych} rámcov lacingu ±1 tik (my k najbližšiemu, rozhodca nadol)")
        if trvani_zaokruhlenych:
            poznamky.append(f"stopa {stopa}: trvanie {trvani_zaokruhlenych} paketov ±1 tik (DefaultDuration nie je násobok tiku)")
        if trvani_zo_suboru:
            poznamky.append(f"stopa {stopa}: trvanie {trvani_zo_suboru} paketov zo súboru = odstup k ďalšiemu paketu (FFmpeg: dĺžka rámca)")
    poznamky.extend(pcm_zhoda)
    if cesta.endswith(ZIVE):
        # živý prúd (D5): ten istý súbor po náhodných kúskoch cez živý zdroj – pakety musia byť tie isté
        try:
            zive = nas(cesta, "--zivo")[0]
            if zive == zo_suboru:
                poznamky.append(f"živý prúd po kúskoch = súbor ({len(zive)} paketov)")
            else:
                i = next((i for i, (a, b) in enumerate(zip(zive, zo_suboru)) if a != b), min(len(zive), len(zo_suboru)))
                nezhody.append(f"živý prúd: paketov {len(zive)}, súbor {len(zo_suboru)}, prvý rozdiel na pakete {i}")
        except Exception as e:  # noqa: BLE001
            if cesta.endswith((".mp4", ".m4a", ".mov")) and "moov" in str(e):
                poznamky.append("živo nie – moov za údajmi (taký súbor ide len zo súboru alebo cez Range)")
            else:
                nezhody.append(f"živý prúd: {e}")
    stav = "✅ bit po bite" if not nezhody else "❌ " + "; ".join(nezhody[:5])
    if poznamky:
        stav += " – " + "; ".join(poznamky)
    if nezhody:
        CHYBY.append(f"{meno}: " + "; ".join(nezhody[:5]))
    RIADKY.append(f"| {meno} | {stopy} | {len(moje)} | {stav} |")


def dekodovanie_ogg(subory):
    """Dekódovanie súborov Ogg (Opus, FLAC, Vorbis) cez kontajner a DekoderZvuku proti dekódovaniu FFmpeg."""
    import numpy as np
    print("\n| Ogg – dekódovanie | kodek | kanálov | vzoriek | vzoriek rozhodcu | SNR rozdielu | výsledok |")
    print("|---|---|---|---|---|---|---|")
    for meno, cesta in subory:
        ref_cesta, nas_cesta = cesta + ".ff.f32", cesta + ".nas.f32"
        subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", cesta, "-f", "f32le", ref_cesta], check=True)
        kanalov = int(json.loads(subprocess.run(
            ["ffprobe", "-v", "error", "-select_streams", "a:0", "-show_entries", "stream=channels", "-of", "json",
             cesta], capture_output=True, text=True, check=True).stdout)["streams"][0]["channels"])
        r = subprocess.run([DEKODER, "--kontajner", cesta, nas_cesta], capture_output=True, text=True)
        kodek = next((c.split("=", 1)[1] for c in r.stdout.split() if c.startswith("kodek=")), "?")
        nas = np.fromfile(nas_cesta, dtype="<f4").astype(np.float64) if r.returncode == 0 else np.zeros(0)
        ref = np.fromfile(ref_cesta, dtype="<f4").astype(np.float64)
        dlzka = len(nas) == len(ref) and len(ref) > 0
        snr = -1.0
        if dlzka:
            sum_ = float(np.sum((nas - ref) ** 2))
            snr = math.inf if sum_ == 0 else 10 * math.log10(float(np.sum(ref ** 2)) / sum_)
        flac = kodek.lower() == "flac"
        ok = r.returncode == 0 and "chyb=0" in r.stdout and dlzka and (snr == math.inf if flac else snr >= 100)
        if not ok:
            CHYBY.append(f"{meno}: dekódovanie Ogg – vzoriek {len(nas) // kanalov} / {len(ref) // kanalov}, "
                         f"SNR {snr:.1f} dB {r.stderr.strip()[:200]}")
        print(f"| {meno} | {kodek} | {kanalov} | {len(nas) // kanalov} | {len(ref) // kanalov} | "
              f"{'bitovo zhodné' if snr == math.inf else f'{snr:.1f} dB'} | {'✅' if ok else '❌'} |")


def zretazeny_ogg():
    """Internetové rádio (Icecast): dva súbory Ogg Opus z FFmpeg s iným sériovým číslom spojené za sebou (RFC 3533
    §4 – zreťazenie). Živo: prvý článok ako jeho súbor, druhý ako jeho súbor (obsah bit po bite) s časom posunutým
    o jednu konštantu tak, že prvá vzorka za pre-skip nadviaže presne na koniec prvého článku."""
    meno = "ogg_opus_zretazeny (živo)"
    casti = []
    # 30 s + 20 s pri 128 kb/s ≈ 0,8 MB – viac ako okno 256 KiB, teda naozaj po kúskoch počas čítania
    for i, (f, n) in enumerate(((440, 30), (660, 20))):
        cesta = os.path.join(PRAC, f"zretazeny_{i}.opus")
        ok, chyba = ffmpeg(cesta, ["-f", "lavfi", "-i", f"sine=frequency={f}:sample_rate=48000:duration={n}",
                                   "-c:a", "libopus", "-b:a", "128k", "-metadata", f"title=Skladba {i + 1}",
                                   "-serial_offset", str(1000 * (i + 1))])
        if not ok:
            RIADKY.append(f"| {meno} | – | – | ⏭ zapisovač FFmpeg nevie ({chyba}) |")
            return
        casti.append(cesta)
    spolu = os.path.join(PRAC, "zretazeny.opus")
    with open(spolu, "wb") as f:
        for c in casti:
            f.write(open(c, "rb").read())
    nezhody = []
    try:
        a, b = (nas(c)[0] for c in casti)
        zive = nas(spolu, "--zivo")[0]
        if len(zive) != len(a) + len(b):
            nezhody.append(f"paketov {len(zive)}, články {len(a)} + {len(b)}")
        elif zive[:len(a)] != a:
            nezhody.append("prvý článok sa líši od svojho súboru")
        else:
            koniec = a[-1]["pts"] + a[-1]["trvanie"] - a[-1]["orezat"]
            posun = zive[len(a)]["pts"] - b[0]["pts"]
            for i, (x, y) in enumerate(zip(zive[len(a):], b)):
                for k in ("md5", "velkost", "trvanie", "orezat"):
                    if x[k] != y[k]:
                        nezhody.append(f"druhý článok, paket {i} {k}: {x[k]} × {y[k]}")
                if x["pts"] - y["pts"] != posun:
                    nezhody.append(f"druhý článok, paket {i}: posun času {x['pts'] - y['pts']} ≠ {posun}")
                if len(nezhody) > 5:
                    break
            prvy = zive[len(a)]
            if prvy["pts"] + prvy["orezat_zaciatok"] != koniec:
                nezhody.append(f"čas nenadväzuje: prvá vzorka {prvy['pts'] + prvy['orezat_zaciatok']}, koniec {koniec}")
            if prvy["orezat_zaciatok"] != -b[0]["pts"]:
                nezhody.append(f"pre-skip druhého článku {prvy['orezat_zaciatok']} ≠ {-b[0]['pts']}")
        # jadro prehrávania: zvuk zreťazeného živého prúdu = zvuk článkov zvlášť, bit po bite (dekodér sa na hranici
        # vynuluje, pre-skip druhého článku sa oreže)
        prehravanie = os.path.join(os.path.dirname(PROGRAM), "media_prehravanie")
        zvuk = ""
        if os.path.exists(prehravanie):
            pcm = []
            for c, volby in ((casti[0], []), (casti[1], []), (spolu, ["--zivo"])):
                von = c + ".pcm"
                subprocess.run([prehravanie, *volby, "--zvuk-do", von, c], capture_output=True, check=True)
                pcm.append(open(von, "rb").read())
            if pcm[0] + pcm[1] != pcm[2]:
                nezhody.append(f"zvuk jadra prehrávania: {len(pcm[2])} B, články {len(pcm[0])} + {len(pcm[1])} B "
                               "– nie bit po bite")
            else:
                zvuk = f"; zvuk jadra prehrávania = články zvlášť bit po bite ({len(pcm[2])} B)"
    except Exception as e:  # noqa: BLE001
        nezhody.append(str(e))
    stav = (f"✅ články bit po bite ako ich súbory, čas nadväzuje presne (pre-skip orezaný){zvuk}" if not nezhody
            else "❌ " + "; ".join(nezhody[:5]))
    if nezhody:
        CHYBY.append(f"{meno}: " + "; ".join(nezhody[:5]))
    RIADKY.append(f"| {meno} | 1 | {len(zive) if not nezhody else '–'} | {stav} |")


# FFmpeg obrazom B v AVI čas nedá, preto sa časy porovnajú s tým istým obrazom v Matroske, kde sú zapísané
# (kodér libxvid ich tam zapisuje v poradí toku, preto tu nie je).
AVI_CASY = [
    ("libx264", "-bf 3 -x264opts b-pyramid=2"),
    ("libx264", "-bf 3 -flags +ilme+ildct -x264opts tff=1:b-pyramid=2"),
    ("libx264", "-bf 5 -b_strategy 2 -x264opts open-gop=1"),
    ("mpeg4", "-bf 2"),
    ("mpeg4", "-bf 2 -vtag XVID"),
    ("mpeg2video", "-bf 2"),
    ("mpeg2video", "-bf 2 -flags +ilme+ildct"),
]


def avi_casy():
    for i, (koder, volby) in enumerate(AVI_CASY):
        casy = []
        for pripona in ("mkv", "avi"):
            cesta = os.path.join(PRAC, f"avi_casy_{i}.{pripona}")
            argumenty = ["-f", "lavfi", "-i", "testsrc2=size=320x240:rate=25:duration=6", "-pix_fmt", "yuv420p",
                         "-c:v", koder, "-threads", "1", "-g", "40"] + volby.split()
            ok, chyba = ffmpeg(cesta, argumenty)
            if not ok:
                RIADKY.append(f"| časy AVI: {koder} {volby} | – | – | ⏭ zapisovač FFmpeg nevie ({chyba}) |")
                break
            casy.append([p["pts"] for p in nas(cesta)[0]])
        if len(casy) < 2:
            continue
        mkv, avi = casy
        # AVI prevedené do Matrosky má časy v poradí toku (V_MS/VFW/FOURCC), čítačka ich musí prerovnať rovnako
        prevedene = os.path.join(PRAC, f"avi_casy_{i}_prevedene.mkv")
        if koder == "mpeg4" and shutil.which("mkvmerge"):
            subprocess.run(["mkvmerge", "-q", "-o", prevedene, cesta], check=True)
            if [p["pts"] for p in nas(prevedene)[0]] != mkv:
                CHYBY.append(f"časy AVI {koder} {volby}: po prevode do Matrosky sú iné")
        ine = [(j, a, round(m / 40)) for j, (m, a) in enumerate(zip(mkv, avi)) if a != round(m / 40)]
        sedi = not ine and len(mkv) == len(avi) == 150
        if not sedi:
            CHYBY.append(f"časy AVI {koder} {volby}: {len(mkv)} a {len(avi)} obrazov, iné časy {ine[:5]}")
        RIADKY.append(f"| časy AVI: {koder} {volby} | 1 | {len(avi)} | {'✅ ako v Matroske' if sedi else '❌'} |")


def main():
    mkvmerge = shutil.which("mkvmerge")
    na_dekodovanie = []
    for meno, pripona, argumenty in VARIANTY:
        cesta = os.path.join(PRAC, f"{meno}.{pripona}")
        ok, chyba = ffmpeg(cesta, argumenty)
        if not ok:
            RIADKY.append(f"| {meno} | – | – | ⏭ zapisovač FFmpeg nevie ({chyba}) |")
            continue
        porovnaj(meno, cesta)
        if DEKODER and meno.startswith("ogg_"):
            na_dekodovanie.append((meno, cesta))
        if mkvmerge and pripona == "mkv":
            druhy = os.path.join(PRAC, f"{meno}_mkvmerge.mkv")
            r = subprocess.run([mkvmerge, "-q", "-o", druhy, cesta], capture_output=True, text=True)
            if r.returncode in (0, 1):
                porovnaj(f"{meno} (mkvmerge)", druhy)
    zretazeny_ogg()
    avi_casy()
    print("| Súbor | Stôp | Paketov | Zhoda s rozhodcom (ffprobe) |")
    print("|---|---|---|---|")
    print("\n".join(RIADKY))
    if na_dekodovanie:
        dekodovanie_ogg(na_dekodovanie)
    if CHYBY:
        print("\n**Nezhody:**\n")
        for c in CHYBY:
            print(f"- {c}")
        sys.exit(1)


main()
