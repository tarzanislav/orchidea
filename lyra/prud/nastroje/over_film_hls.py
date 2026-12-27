#!/usr/bin/env python3
"""Nezávislý rozhodca pre zvuk filmu IPTV cez HLS (A Fable zvuk, 25. 12. 2026).

FFmpeg (nezávislý zapisovač – kodér AAC / E-AC-3 a muxer hls) vytvorí krátky film s obrazom H.264 a zvukovými
vydaniami (`EXT-X-MEDIA:TYPE=AUDIO` s `URI`) v tvaroch, ktoré dávajú servery filmov IPTV; program `film_hls`
(`lyra/prud/examples/film_hls.rs`) každý tvar podá vlastným serverom HTTP a otvorí tou istou cestou ako prehrávač
filmu bez servera. Overí sa, že sa vydanie otvorí, jadro prehrávania zvuk hrá (`hra=ano`), dekodér dekóduje všetky
rámce bez chyby, zvuk nie je ticho a začína s obrazom.

Tvary:
  ts         segmenty MPEG-TS len so zvukom (muxer hls, `var_stream_map` – jedna skupina s AAC aj E-AC-3)
  fmp4       fMP4 s `EXT-X-MAP` (`-hls_segment_type fmp4`)
  rozsahy    jeden súbor MPEG-TS na vydanie, segmenty ako `EXT-X-BYTERANGE`
  aes        segmenty šifrované AES-128 (`EXT-X-KEY` s IV); `aes_none` – `EXT-X-KEY:METHOD=NONE`
  baleny     balený zvuk RFC 8216 §3.4: `.aac` (ADTS) a `.ec3` so značkou ID3 PRIV s časom (značku píše tento skript)
  priecinky  vydania v podpriečinkoch (adresy vydaní voči hlavnému zoznamu, segmentov voči zoznamu vydania),
             absolútna cesta a `./`
  velky      prvý segment obrazu väčší ako 1 MiB (obraz sa ešte sťahuje, keď sa otvára zvuk)
Každý tvar aj cez presmerovanie 302 na cestu s tokenom (ako Xtream) a zvlášť len s vydaním E-AC-3 a len AAC 48 kHz.

A Fable 206 (H446, X96 25. 12.: „zvukové vydanie i/4 sa neotvorilo (segmenty fmp4): … server odpovedal 206“): tie
isté filmy zo servera, ktorý na GET bez poľa Range odpovie 206 Partial Content (`film_hls --206 <režim>`): s celým
telom (`Content-Range` od 0, bez poľa, s `/*`, s jednotkou `Bytes`), s úsekom „odinakiaľ“ a len so začiatkom tela
(zvyšok dá až na požiadavky s Range) a H448 „virtuálny súbor“ (`bytes 0-(n−1)/(n+1000000)` aj na Range – server
Range ignoruje) – zvuk musí hrať rovnako ako zo servera, ktorý odpovedá 200.

Kanály AAC: vydanie fMP4 s AAC mono a 5.1, v ktorého zázname vzorky `mp4a` je pole `channelcount` prepísané na 2
(šablóna ISO/IEC 14496-12 – tak ho píšu viaceré zapisovače; rozhoduje `AudioSpecificConfig`) – dekodér musí dať
1 a 6 kanálov bez chyby (predtým každý paket „AAC: 1 kanálov, stopa má 2“ a film ticho).

Zvuk „cs“ je AAC-LC s jadrom 24 kHz (v ADTS a v dvojbajtovej konfigurácii nerozoznateľné od HE-AAC s implicitnou
signalizáciou – dekodér ho otvára ako HE-AAC, výstup 48 kHz); skutočný kodér HE-AAC bežná zostava FFmpeg nemá.

H451 (vlastník 25. 12.: prvé prepnutie jazyka filmu 15–60 s, niekedy vôbec; na „čeština E-AC-3“ sa prepnúť nedalo):
dlhší film (fMP4 a MPEG-TS; AAC cs, AAC en, E-AC-3 cs 5.1) sa „prehráva“ v reálnom čase s frontou vlákna 4 MiB, ktorá
je plná (`film_hls --prepni`), zo servera s oneskorením 150 ms na odpoveď a linkou 20 Mb/s; počas prehrávania sa
prepína medzi vydaniami (aj AAC ↔ E-AC-3 výmenou dekodéra a raz po prečítaní celého filmu). Každé prepnutie musí
skončiť `hotovo` do 2 s, zvuk po ňom dekódovať bez chyby a obraz sa nesmie zaseknúť.

H450: titulky HLS – tie isté filmy (ts, fmp4) s vydaniami titulkov WebVTT od servera (`film_hls --titulky`): čas
každej značky na osi kontajnera musí sedieť s obrazom (mapa `X-TIMESTAMP-MAP` s posunom aj jeden súbor bez mapy).

Použitie: over_film_hls.py <program film_hls> <pracovný priečinok>
"""

import os
import re
import shutil
import struct
import subprocess
import sys

PROGRAM, PRIECINOK = sys.argv[1], sys.argv[2]
CHYBY = []
SEKUND = 12

ZDROJ = [
    "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=25",
    "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000",
    "-f", "lavfi", "-i", "sine=frequency=880:sample_rate=48000",
    "-t", str(SEKUND), "-map", "0:v", "-map", "1:a", "-map", "2:a", "-map", "1:a",
    "-c:v", "libx264", "-preset", "veryfast", "-g", "50", "-sc_threshold", "0",
    "-c:a:0", "aac", "-b:a:0", "64k", "-ac:a:0", "2", "-ar:a:0", "24000",
    "-c:a:1", "aac", "-b:a:1", "96k", "-ac:a:1", "2",
    "-c:a:2", "eac3", "-b:a:2", "192k", "-ac:a:2", "6",
]
MAPA = "v:0,agroup:aud a:0,agroup:aud,language:cze,default:yes a:1,agroup:aud,language:eng a:2,agroup:aud,language:cze"
HLS = ["-f", "hls", "-hls_time", "4", "-hls_playlist_type", "vod", "-master_pl_name", "master.m3u8",
       "-var_stream_map", MAPA]


def ffmpeg(kde, argumenty):
    os.makedirs(kde, exist_ok=True)
    r = subprocess.run(["ffmpeg", "-v", "error", "-y"] + argumenty, cwd=kde, capture_output=True, text=True)
    if r.returncode != 0:
        raise RuntimeError("FFmpeg: " + r.stderr.strip()[-300:])


def citaj(cesta):
    with open(cesta, encoding="utf-8") as f:
        return f.read()


def pis(cesta, text):
    os.makedirs(os.path.dirname(cesta), exist_ok=True)
    with open(cesta, "w", encoding="utf-8") as f:
        f.write(text)


def id3(tikov):
    """Značka ID3v2.4 s rámcom PRIV com.apple.streaming.transportStreamTimestamp (RFC 8216 §3.4)."""
    udaje = b"com.apple.streaming.transportStreamTimestamp\0" + struct.pack(">Q", tikov & ((1 << 33) - 1))
    syn = lambda n: bytes([(n >> 21) & 0x7F, (n >> 14) & 0x7F, (n >> 7) & 0x7F, n & 0x7F])
    ramec = b"PRIV" + syn(len(udaje)) + b"\0\0" + udaje
    return b"ID3\x04\0\0" + syn(len(ramec)) + ramec


def ramce_adts(d):
    i, v = 0, []
    while i + 7 <= len(d) and d[i] == 0xFF and d[i + 1] & 0xF6 == 0xF0:
        n = ((d[i + 3] & 3) << 11) | (d[i + 4] << 3) | (d[i + 5] >> 5)
        v.append(d[i:i + n])
        i += n
    return v, 1024


def ramce_eac3(d):
    i, v = 0, []
    while i + 6 <= len(d) and d[i] == 0x0B and d[i + 1] == 0x77:
        n = ((((d[i + 2] & 7) << 8) | d[i + 3]) + 1) * 2
        v.append(d[i:i + n])
        i += n
    return v, 1536


def baleny(kde, zdroj_ts):
    """Balený zvuk: obraz z tvaru MPEG-TS, vydania ako .aac / .ec3 po 4 s so značkou ID3 (čas na osi obrazu)."""
    os.makedirs(kde, exist_ok=True)
    for m in os.listdir(zdroj_ts):
        if m.startswith(("s0_", "p0.")) or m == "master.m3u8":
            shutil.copy(os.path.join(zdroj_ts, m), kde)
    # začiatok osi obrazu MPEG-TS z FFmpeg (PTS prvého paketu)
    r = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=start_time", "-of", "csv=p=0",
                        os.path.join(zdroj_ts, "s1_000.ts")], capture_output=True, text=True)
    zaciatok = round(float(r.stdout.strip()) * 90000)
    for i, (format_, pripona, rozloz, frekvencia) in enumerate(
            [("adts", "aac", ramce_adts, 24000), ("adts", "aac", ramce_adts, 48000), ("eac3", "ec3", ramce_eac3, 48000)], 1):
        surovy = os.path.join(kde, f"cely{i}.{pripona}")
        vstup = "".join(f"file '{os.path.join(zdroj_ts, m)}'\n" for m in sorted(os.listdir(zdroj_ts))
                        if m.startswith(f"s{i}_"))
        pis(os.path.join(kde, f"z{i}.txt"), vstup)
        ffmpeg(kde, ["-f", "concat", "-safe", "0", "-i", f"z{i}.txt", "-c", "copy", "-f", format_, surovy])
        with open(surovy, "rb") as f:
            ramce, vzoriek = rozloz(f.read())
        os.remove(surovy)
        v_segmente = 4 * frekvencia // vzoriek
        t = "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:5\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-PLAYLIST-TYPE:VOD\n"
        for k in range(0, len(ramce), v_segmente):
            cast = ramce[k:k + v_segmente]
            meno = f"s{i}_{k // v_segmente:03d}.{pripona}"
            with open(os.path.join(kde, meno), "wb") as f:
                f.write(id3(zaciatok + k * vzoriek * 90000 // frekvencia) + b"".join(cast))
            t += f"#EXTINF:{len(cast) * vzoriek / frekvencia:.6f},\n{meno}\n"
        pis(os.path.join(kde, f"p{i}.m3u8"), t + "#EXT-X-ENDLIST\n")


def len_vydanie(zdroj, kde, ponechat):
    """Kópia tvaru, v ktorej hlavný zoznam ponúka len vydanie číslo `ponechat` (p<n>.m3u8)."""
    shutil.copytree(zdroj, kde, dirs_exist_ok=True)
    riadky = [r for r in citaj(os.path.join(zdroj, "master.m3u8")).split("\n")
              if "TYPE=AUDIO" not in r or f'URI="p{ponechat}.m3u8"' in r]
    pis(os.path.join(kde, "master.m3u8"), "\n".join(riadky))


def priecinky(zdroj, kde):
    """Vydania v podpriečinkoch: adresy vydaní voči hlavnému zoznamu (aj absolútna cesta a ./), segmenty voči
    zoznamu vydania; hlavný zoznam vo vlastnom podpriečinku s `../`."""
    for m in os.listdir(zdroj):
        cislo = re.match(r"[sp](\d)", m)
        ciel = os.path.join(kde, "zvuk", f"a{cislo.group(1)}") if cislo and cislo.group(1) != "0" else \
            os.path.join(kde, "obraz") if cislo else None
        if ciel:
            os.makedirs(ciel, exist_ok=True)
            shutil.copy(os.path.join(zdroj, m), ciel)
    t = citaj(os.path.join(zdroj, "master.m3u8"))
    t = t.replace('URI="p1.m3u8"', 'URI="../zvuk/a1/p1.m3u8"')
    t = t.replace('URI="p2.m3u8"', 'URI="/movie/meno/heslo/zvuk/a2/p2.m3u8"')
    t = t.replace('URI="p3.m3u8"', 'URI="./../zvuk/a3/p3.m3u8?x=1&y=a%20b"')
    t = t.replace("\np0.m3u8", "\n../obraz/p0.m3u8")
    pis(os.path.join(kde, "hlavny", "master.m3u8"), t)


def kanaly_aac(kde, pocet):
    """Film s jedným vydaním AAC 48 kHz s `pocet` kanálmi vo fMP4; `channelcount` záznamu vzorky prepísaný na 2."""
    ffmpeg(kde, ["-f", "lavfi", "-i", "testsrc2=size=320x180:rate=25",
                 "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000",
                 "-t", str(SEKUND), "-map", "0:v", "-map", "1:a",
                 "-c:v", "libx264", "-preset", "veryfast", "-g", "50", "-sc_threshold", "0",
                 "-c:a:0", "aac", "-b:a:0", str(64 * pocet) + "k", "-ac:a:0", str(pocet),
                 "-f", "hls", "-hls_time", "4", "-hls_playlist_type", "vod", "-master_pl_name", "master.m3u8",
                 "-var_stream_map", "v:0,agroup:aud a:0,agroup:aud,language:cze,default:yes",
                 "-hls_segment_type", "fmp4", "-hls_fmp4_init_filename", "i%v.mp4",
                 "-hls_segment_filename", "s%v_%03d.m4s", "p%v.m3u8"])
    with open(os.path.join(kde, "i1.mp4"), "rb") as f:
        d = bytearray(f.read())
    # záznam vzorky zvuku (ISO/IEC 14496-12 §12.2.3): za typom 6 B vyhradených, 2 B index, 8 B vyhradených, 2 B kanály
    o = d.find(b"mp4a") + 4 + 6 + 2 + 8
    assert struct.unpack(">H", d[o:o + 2])[0] == pocet, "FFmpeg píše skutočný počet kanálov"
    d[o:o + 2] = struct.pack(">H", 2)
    with open(os.path.join(kde, "i1.mp4"), "wb") as f:
        f.write(d)


def skus(meno, kde, hlavny="master.m3u8", navyse=(), kodek="AAC", dekoder="48000Hz/2k", segmenty=None,
         s_206=False, titulky=False):
    r = subprocess.run([PROGRAM, kde, hlavny, *navyse], capture_output=True, text=True, timeout=300)
    vysledok = next((x for x in r.stdout.split("\n") if x.startswith("VYSLEDOK ")), "")
    p = dict(x.split("=", 1) for x in vysledok.split()[1:] if "=" in x)
    zle = []
    # A Fable 206: server naozaj odpovedal 206 na požiadavky bez Range a prehrávač to zapísal (riadok s počtami)
    if s_206 and (int(p.get("odpovedi_206_bez_range", "0")) < 2
                  or not any(x.startswith("HLS: zvukové vydanie 1/") and "206 aj bez Range" in x
                             for x in r.stdout.split("\n"))):
        zle.append("server neodpovedal 206 bez Range alebo chýba riadok záznamu")
    if p.get("otvorene") != "ano" or p.get("hra") != "ano":
        zle.append("zvuk nehrá")
    if p.get("vyber") != "vydanie" or p.get("neotvorenych") != "0":
        zle.append("vydanie sa neotvorilo")
    if p.get("kodek") != kodek or p.get("dekoder") != dekoder:
        zle.append(f"kodek {p.get('kodek')} dekodér {p.get('dekoder')}")
    if segmenty and p.get("segmenty") != segmenty:
        zle.append(f"segmenty {p.get('segmenty')}")
    ramcov = int(p.get("ramcov", "0"))
    if p.get("chyb") != "0" or abs(ramcov - SEKUND * 48000) > 48000 // 5:
        zle.append(f"dekódovanie: chýb {p.get('chyb')}, rámcov {ramcov}")
    if float(p.get("spicka", "0")) < 0.01:
        zle.append("ticho")
    try:
        if abs(int(p["prvy_zvuk_ms"]) - int(p["prvy_obraz_ms"])) > 200:
            zle.append("zvuk nezačína s obrazom")
    except (KeyError, ValueError):
        zle.append("bez času")
    if p.get("chyba", "-") != "-":
        zle.append("chyba čítania")
    # H450: titulky HLS – obe vydania ponúknuté, všetky značky (cs 7 so značkou cez hranicu raz, en 6) presne
    # v čase obrazu (odchýlka do 1 ms), bez chyby
    if titulky and (p.get("titulky_ponuknutych") != "2" or p.get("titulky_cs") != "7" or p.get("titulky_en") != "6"
                    or int(p.get("titulky_odchylka_ms", "999999")) > 1 or p.get("titulky_chyby") != "0"):
        zle.append("titulky HLS")
    print(f"{'ZLE' if zle else 'OK '} {meno:28s} {vysledok or r.stderr.strip()[-200:]}")
    if zle:
        CHYBY.append(f"{meno}: {', '.join(zle)}")
        for x in r.stdout.split("\n"):
            if x.startswith("HLS:"):
                print("      " + x)


def film_prepnutie(kde, typ, segment=6):
    """H451: 75 s film s tokom ~1,3 Mb/s a vydaniami AAC cs, AAC en a E-AC-3 cs 5.1 po `segment` s (fMP4 alebo TS)."""
    zdroj = [x for x in ZDROJ]
    zdroj[zdroj.index("testsrc2=size=320x180:rate=25")] = "testsrc2=size=640x360:rate=25,noise=alls=20:allf=t"
    zdroj[zdroj.index(str(SEKUND))] = "75"
    zdroj[zdroj.index("-ar:a:0") + 1] = "48000"
    zdroj[zdroj.index("-b:a:0") + 1] = "128k"
    hls = [x for x in HLS]
    hls[hls.index("-hls_time") + 1] = str(segment)
    if segment < 2:
        zdroj[zdroj.index("-g") + 1] = "25"
    tvar = ["-hls_segment_type", "fmp4", "-hls_fmp4_init_filename", "i%v.mp4", "-hls_segment_filename",
            "s%v_%03d.m4s"] if typ == "fmp4" else ["-hls_segment_filename", "s%v_%03d.ts"]
    ffmpeg(kde, zdroj + ["-b:v", "1200k", "-maxrate", "1200k", "-bufsize", "1200k"] + hls + tvar + ["p%v.m3u8"])


def skus_prepnutie(meno, kde, fronta="4096"):
    """H451: prepínanie vydaní počas prehrávania s plnou frontou (aj na E-AC-3 a po prečítaní celého filmu)."""
    plan = "20:2,28:3,36:1,44:3,52:2,62:1"
    r = subprocess.run([PROGRAM, kde, "master.m3u8", "--siet", "150:20000", "--fronta", fronta, "--prepni", plan],
                       capture_output=True, text=True, timeout=600)
    vysledok = next((x for x in r.stdout.split("\n") if x.startswith("VYSLEDOK_PREPNUTI ")), "")
    p = dict(x.split("=", 1) for x in vysledok.split()[1:] if "=" in x)
    zle = []
    if p.get("vysledky") != ",".join(["hotovo"] * 6):
        zle.append(f"prepnutia {p.get('vysledky')}")
    if int(p.get("najviac_ms", "99999")) > 2000:
        zle.append(f"najdlhšie prepnutie {p.get('najviac_ms')} ms")
    if p.get("chyb") != "0" or int(p.get("ramcov", "0")) < 60 * 48000:
        zle.append(f"dekódovanie: chýb {p.get('chyb')}, rámcov {p.get('ramcov')}")
    if int(p.get("zasek_ms", "1")) > 0:
        zle.append(f"obraz stál {p.get('zasek_ms')} ms")
    print(f"{'ZLE' if zle else 'OK '} {meno:28s} {vysledok or r.stderr.strip()[-200:]}")
    for x in r.stdout.split("\n"):
        if x.startswith("PREPNUTIE na="):
            print("      " + x)
    if zle:
        CHYBY.append(f"{meno}: {', '.join(zle)}")


def main():
    c = lambda m: os.path.join(PRIECINOK, m)
    shutil.rmtree(PRIECINOK, ignore_errors=True)
    ffmpeg(c("ts"), ZDROJ + HLS + ["-hls_segment_filename", "s%v_%03d.ts", "p%v.m3u8"])
    ffmpeg(c("fmp4"), ZDROJ + HLS + ["-hls_segment_type", "fmp4", "-hls_fmp4_init_filename", "i%v.mp4",
                                     "-hls_segment_filename", "s%v_%03d.m4s", "p%v.m3u8"])
    ffmpeg(c("rozsahy"), ZDROJ + HLS + ["-hls_flags", "single_file", "p%v.m3u8"])
    os.makedirs(c("aes"), exist_ok=True)
    with open(c("aes/k.key"), "wb") as f:
        f.write(os.urandom(16))
    pis(c("aes/ki"), "k.key\nk.key\n")
    ffmpeg(c("aes"), ZDROJ + HLS + ["-hls_key_info_file", "ki", "-hls_segment_filename", "s%v_%03d.ts", "p%v.m3u8"])
    shutil.copytree(c("ts"), c("aes_none"))
    for i in range(4):
        z = c(f"aes_none/p{i}.m3u8")
        pis(z, citaj(z).replace("#EXTINF", "#EXT-X-KEY:METHOD=NONE\n#EXTINF", 1))
    baleny(c("baleny"), c("ts"))
    priecinky(c("ts"), c("priecinky"))
    velky = [x for x in ZDROJ]
    velky[velky.index("testsrc2=size=320x180:rate=25")] = "testsrc2=size=1280x720:rate=25,noise=alls=40:allf=t"
    ffmpeg(c("velky"), velky + ["-b:v", "6M", "-minrate", "6M", "-maxrate", "6M", "-bufsize", "6M"] + HLS +
           ["-hls_segment_filename", "s%v_%03d.ts", "p%v.m3u8"])
    assert os.path.getsize(c("velky/s0_000.ts")) > (1 << 20) + (1 << 18), "prvý segment obrazu má byť nad 1 MiB"

    typ = {"ts": "ts", "fmp4": "fmp4", "rozsahy": "ts", "aes": "ts", "aes_none": "ts", "velky": "ts"}
    for tvar in ["ts", "fmp4", "rozsahy", "aes", "aes_none", "velky"]:
        skus(tvar, c(tvar), segmenty=typ[tvar])
        skus(tvar + " +302", c(tvar), navyse=["--presmeruj"], segmenty=typ[tvar])
    skus("baleny", c("baleny"), segmenty="aac")
    skus("baleny +302", c("baleny"), navyse=["--presmeruj"], segmenty="aac")
    skus("priecinky", c("priecinky"), hlavny="hlavny/master.m3u8", segmenty="ts")
    skus("priecinky +302", c("priecinky"), hlavny="hlavny/master.m3u8", navyse=["--presmeruj"], segmenty="ts")
    skus("priecinky en", c("priecinky"), hlavny="hlavny/master.m3u8", navyse=["--jazyky", "en"], segmenty="ts")
    for tvar, seg_aac, seg_ec3 in [("ts", "ts", "ts"), ("fmp4", "fmp4", "fmp4"), ("baleny", "aac", "ec3"),
                                    ("rozsahy", "ts", "ts"), ("aes", "ts", "ts")]:
        len_vydanie(c(tvar), c(tvar + "_en"), 2)
        skus(tvar + " len AAC 48 kHz", c(tvar + "_en"), segmenty=seg_aac)
        len_vydanie(c(tvar), c(tvar + "_ec3"), 3)
        skus(tvar + " len E-AC-3 5.1", c(tvar + "_ec3"), kodek="E-AC-3", segmenty=seg_ec3)
    priecinky(c("ts_ec3"), c("priecinky_ec3"))
    skus("priecinky E-AC-3 (?x=…)", c("priecinky_ec3"), hlavny="hlavny/master.m3u8", kodek="E-AC-3", segmenty="ts")

    # A Fable 206 (H446): server odpovedá 206 Partial Content aj na GET bez poľa Range
    for rezim in ["cele", "bez", "hviezda", "velke", "od", "cast20000", "cast1000", "virtualny"]:
        skus(f"fmp4 206 {rezim}", c("fmp4"), navyse=["--206", rezim], segmenty="fmp4", s_206=True)
        skus(f"fmp4 206 {rezim} E-AC-3", c("fmp4_ec3"), navyse=["--206", rezim], kodek="E-AC-3", segmenty="fmp4",
             s_206=True)
    for tvar, seg in [("fmp4", "fmp4"), ("ts", "ts"), ("rozsahy", "ts"), ("baleny", "aac"), ("aes", "ts")]:
        for rezim in ["cele:vsetko", "cast1500:vsetko", "od:segmenty", "virtualny:segmenty"]:
            # jeden súbor s úsekmi sa žiada s Range – 206 bez Range tam dostanú len zoznamy; virtuálny súbor (H448)
            # na Range dá vždy začiatok, súbor s úsekmi s ním hrať nemôže
            if tvar == "rozsahy" and (rezim.startswith("od") or rezim.startswith("virtualny")):
                continue
            skus(f"{tvar} 206 {rezim} +302", c(tvar), navyse=["--206", rezim, "--presmeruj"], segmenty=seg,
                 s_206=True)

    # H450: titulky HLS (vydania WebVTT, ktoré pridá server `film_hls --titulky <posun ms>`): segmenty
    # s X-TIMESTAMP-MAP s posunom LOCAL a jeden súbor bez mapy – časovanie voči obrazu MPEG-TS aj fMP4
    for tvar, seg in [("ts", "ts"), ("fmp4", "fmp4")]:
        for posun in ["0", "5000"]:
            skus(f"{tvar} titulky posun {posun}", c(tvar), navyse=["--titulky", posun], segmenty=seg, titulky=True)
        skus(f"{tvar} titulky +302", c(tvar), navyse=["--titulky", "3000", "--presmeruj"], segmenty=seg,
             titulky=True)

    # kanály AAC podľa konfigurácie dekodéra, nie podľa záznamu vzorky MP4 (`channelcount` = 2)
    for pocet in [1, 6]:
        kanaly_aac(c(f"kanaly{pocet}"), pocet)
        skus(f"fmp4 AAC {pocet} k. (záznam vzorky 2 k.)", c(f"kanaly{pocet}"), dekoder=f"48000Hz/{pocet}k",
             segmenty="fmp4")

    # H451: prepnutie jazyka počas prehrávania (plná fronta, sieť s oneskorením)
    for typ in ["fmp4", "ts"]:
        film_prepnutie(c(f"prepnutie_{typ}"), typ)
        skus_prepnutie(f"prepnutie {typ}", c(f"prepnutie_{typ}"))
    # segmenty po 1 s a fronta 64 MiB – celý film dopredu, poloha prehrávania pred najstarším zapamätaným začiatkom
    # segmentu (pred H451 nový zvuk začal desiatky sekúnd za polohou – ticho a vynechané snímky)
    film_prepnutie(c("prepnutie_1s"), "fmp4", segment=1)
    skus_prepnutie("prepnutie fmp4 1 s, fronta 64 MiB", c("prepnutie_1s"), fronta="65536")

    print()
    if CHYBY:
        print(f"over_film_hls: {len(CHYBY)} CHÝB")
        for x in CHYBY:
            print("  " + x)
        sys.exit(1)
    print("over_film_hls: všetky tvary prešli")


main()
