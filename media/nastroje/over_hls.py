#!/usr/bin/env python3
"""Nezávislý rozhodca pre zoznamy HLS a živý prúd (D5, RFC 8216).

FFmpeg (muxer hls – nezávislý zapisovač) vytvorí zoznamy a segmenty: VOD s MPEG-TS (MP2, AAC), jeden súbor
s úsekmi (EXT-X-BYTERANGE), hlavný zoznam s dvoma variantmi a segmenty fMP4 (EXT-X-MAP). Overí sa:

1. **rozbor zoznamu** (`media_hls`) proti jednoduchému samostatnému rozboru textu v tomto skripte – počet a
   poradie segmentov, trvania EXTINF, adresy, úseky, mapa, varianty (šírka pásma, rozlíšenie, kodeky);
2. **pakety** – segmenty za sebou idú po náhodných kúskoch cez živý zdroj (`ZivyZdroj`) do čítačky MPEG-TS;
   každý paket (čas, kľúčovosť, veľkosť, MD5 obsahu) sa porovná s **ffprobe** na tých istých bajtoch
   spojených do jedného súboru;
3. **výber variantu** podľa obrazovky.

Použitie: over_hls.py <program media_hls> <pracovný priečinok>
"""

import hashlib
import json
import os
import re
import subprocess
import sys

PROGRAM, PRIECINOK = sys.argv[1], sys.argv[2]
CHYBY, RIADKY = [], []

OBRAZ = ["-f", "lavfi", "-i", "testsrc2=size=640x360:rate=25", "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000"]
H264 = ["-c:v", "libx264", "-preset", "veryfast", "-g", "50", "-keyint_min", "50", "-sc_threshold", "0", "-bf", "2"]


def ffmpeg(priecinok, argumenty):
    os.makedirs(priecinok, exist_ok=True)
    r = subprocess.run(["ffmpeg", "-v", "error", "-y"] + argumenty, cwd=priecinok, capture_output=True, text=True)
    if r.returncode != 0:
        raise RuntimeError("FFmpeg: " + r.stderr.strip()[-300:])


def rozbor_textu(cesta):
    """Samostatný jednoduchý rozbor (regulárne výrazy) – nezávislý od rozboru v media::hls."""
    text = open(cesta, encoding="utf-8").read().replace("\r\n", "\n")
    riadky = [r for r in text.split("\n") if r.strip()]
    seg, var = [], []
    prve = 0
    trvanie = rozsah = mapa = None
    koniec = 0
    for r in riadky:
        if m := re.match(r"#EXT-X-MEDIA-SEQUENCE:(\d+)$", r):
            prve = int(m.group(1))
        elif m := re.match(r"#EXTINF:([0-9.]+),", r):
            cela, _, zlomok = m.group(1).partition(".")
            trvanie = int(cela) * 10**9 + int((zlomok + "0" * 9)[:9])
        elif m := re.match(r"#EXT-X-BYTERANGE:(\d+)(?:@(\d+))?$", r):
            n = int(m.group(1))
            o = int(m.group(2)) if m.group(2) else (seg[-1]["o"] + seg[-1]["n"])
            rozsah = (n, o)
        elif m := re.match(r'#EXT-X-MAP:URI="([^"]+)"', r):
            mapa = m.group(1)
        elif r == "#EXT-X-ENDLIST":
            koniec = 1
        elif m := re.match(r"#EXT-X-STREAM-INF:(.*)$", r):
            a = m.group(1)
            sirka = re.search(r"(?:^|,)BANDWIDTH=(\d+)", a)
            roz = re.search(r"RESOLUTION=(\d+x\d+)", a)
            kod = re.search(r'CODECS="([^"]*)"', a)
            var.append({"sirka": int(sirka.group(1)), "rozlisenie": roz.group(1) if roz else "-",
                        "kodeky": kod.group(1) if kod else "-", "adresa": None})
        elif not r.startswith("#"):
            adresa = os.path.join(os.path.dirname(cesta), r.strip())
            if var and var[-1]["adresa"] is None:
                var[-1]["adresa"] = adresa
                continue
            s = {"cislo": prve + len(seg), "trvanie": trvanie, "adresa": adresa,
                 "mapa": os.path.join(os.path.dirname(cesta), mapa) if mapa else "-"}
            if rozsah:
                s["n"], s["o"] = rozsah
            seg.append(s)
            trvanie = rozsah = None
    return seg, var, koniec


def nas(cesta, *argumenty):
    r = subprocess.run([PROGRAM, cesta, *argumenty], capture_output=True, text=True)
    vystup = {"segmenty": [], "varianty": [], "pakety": [], "zoznam": {}, "vyber": None, "vysledok": {}}
    for riadok in r.stdout.splitlines():
        slova = riadok.split()
        if not slova:
            continue
        pole = dict(s.split("=", 1) for s in slova[1:] if "=" in s)
        if slova[0] == "CHYBA":
            raise RuntimeError(riadok)
        if slova[0] == "ZOZNAM":
            vystup["zoznam"] = pole
        elif slova[0] == "SEGMENT":
            vystup["segmenty"].append(pole)
        elif slova[0] == "VARIANT":
            vystup["varianty"].append(pole)
        elif slova[0] == "VYBER":
            vystup["vyber"] = pole["index"]
        elif slova[0] == "PAKET":
            cislo = lambda k: None if pole[k] == "-" else int(pole[k])
            vystup["pakety"].append({"stopa": int(pole["stopa"]), "pts": cislo("pts"), "dts": cislo("dts"),
                                     "kluc": pole["kluc"] == "1", "velkost": int(pole["velkost"]), "md5": pole["md5"]})
        elif slova[0] == "VYSLEDOK":
            vystup["vysledok"] = pole
    if r.returncode != 0:
        raise RuntimeError(f"návratový kód {r.returncode}: {r.stderr.strip()[-200:]}")
    return vystup


def rozhodca_paketov(spojene):
    r = subprocess.run(["ffprobe", "-v", "error", "-show_packets", "-show_data_hash", "MD5", "-of", "json", spojene],
                       capture_output=True, text=True, check=True)
    return [{"stopa": p["stream_index"], "pts": p.get("pts"), "dts": p.get("dts"), "kluc": "K" in p.get("flags", ""),
             "velkost": int(p["size"]), "md5": p.get("data_hash", "").split(":")[-1]}
            for p in json.loads(r.stdout).get("packets", [])]


def over_segmenty(meno, cesta, n):
    seg, _, koniec = rozbor_textu(cesta)
    moje = nas(cesta)
    z = moje["zoznam"]
    nezhody = []
    if z.get("druh") != "medialny" or int(z.get("segmentov", -1)) != len(seg) or int(z.get("koniec", -1)) != koniec:
        nezhody.append(f"zoznam {z}, rozbor textu {len(seg)} segmentov, koniec {koniec}")
    for a, b in zip(moje["segmenty"], seg):
        ocak = {"cislo": str(b["cislo"]), "trvanie_ns": str(b["trvanie"]), "adresa": b["adresa"], "mapa": b["mapa"],
                "rozsah": f"{b['n']}@{b['o']}" if "n" in b else "-"}
        for k, v in ocak.items():
            if a.get(k) != v:
                nezhody.append(f"segment {b['cislo']} {k}: náš {a.get(k)}, text {v}")
    if n is not None and len(seg) < n:
        nezhody.append(f"segmentov len {len(seg)}")
    return seg, moje, nezhody


def porovnaj_pakety(seg, moje):
    """Rozhodca: ffprobe na bajtoch segmentov spojených za sebou (rovnako ako ich dostal živý zdroj)."""
    spojene = os.path.join(os.path.dirname(seg[0]["adresa"]), "_spojene.ts")
    with open(spojene, "wb") as f:
        for s in seg:
            d = open(s["adresa"], "rb").read()
            f.write(d[s["o"]:s["o"] + s["n"]] if "n" in s else d)
    ocak = rozhodca_paketov(spojene)
    nezhody = []
    for stopa in sorted({p["stopa"] for p in ocak} | {p["stopa"] for p in moje}):
        a_s = [p for p in moje if p["stopa"] == stopa]
        b_s = [p for p in ocak if p["stopa"] == stopa]
        if len(a_s) != len(b_s):
            nezhody.append(f"stopa {stopa}: paketov {len(a_s)}, rozhodca {len(b_s)}")
            continue
        for i, (a, b) in enumerate(zip(a_s, b_s)):
            for k in ("pts", "dts", "kluc", "velkost", "md5"):
                if a[k] != b[k] and not (k == "dts" and (a[k] is None or b[k] is None)):
                    nezhody.append(f"stopa {stopa} paket {i} {k}: náš {a[k]}, rozhodca {b[k]}")
            if len(nezhody) > 5:
                break
    return len(ocak), nezhody


def vod(meno, zvuk, extra, segmentovy_subor="seg%03d.ts"):
    p = os.path.join(PRIECINOK, meno)
    try:
        ffmpeg(p, OBRAZ + ["-t", "20"] + H264 + zvuk + ["-f", "hls", "-hls_time", "4", "-hls_list_size", "0",
                                                     "-hls_playlist_type", "vod"] + extra +
               (["-hls_segment_filename", segmentovy_subor] if segmentovy_subor else []) + ["index.m3u8"])
        seg, moje, nezhody = over_segmenty(meno, os.path.join(p, "index.m3u8"), 4)
        pocet, n2 = porovnaj_pakety(seg, moje["pakety"])
        nezhody += n2
        v = moje["vysledok"]
        stav = "✅ zoznam ako text, pakety bit po bite" if not nezhody else "❌ " + "; ".join(nezhody[:5])
        RIADKY.append(f"| {meno} | {len(seg)} | {pocet} | {v.get('najviac_v_okne')} B, čakaní {v.get('cakani')} | {stav} |")
        if nezhody:
            CHYBY.append(f"{meno}: " + "; ".join(nezhody[:5]))
    except Exception as e:  # noqa: BLE001 – každá chyba je výsledok skúšky
        CHYBY.append(f"{meno}: {e}")
        RIADKY.append(f"| {meno} | – | – | – | ❌ {e} |")


def fmp4():
    meno = "hls_fmp4_mapa"
    p = os.path.join(PRIECINOK, meno)
    try:
        ffmpeg(p, OBRAZ + ["-t", "12"] + H264 + ["-c:a", "aac", "-f", "hls", "-hls_time", "4", "-hls_list_size", "0",
                                              "-hls_playlist_type", "vod", "-hls_segment_type", "fmp4", "index.m3u8"])
        seg, moje, nezhody = over_segmenty(meno, os.path.join(p, "index.m3u8"), 3)
        if all(s["mapa"] == "-" for s in seg):
            nezhody.append("FFmpeg nenapísal EXT-X-MAP")
        stav = "✅ zoznam ako text (EXT-X-MAP); pakety fMP4 zatiaľ nie" if not nezhody else "❌ " + "; ".join(nezhody[:5])
        RIADKY.append(f"| {meno} | {len(seg)} | – | – | {stav} |")
        if nezhody:
            CHYBY.append(f"{meno}: " + "; ".join(nezhody[:5]))
    except Exception as e:  # noqa: BLE001
        CHYBY.append(f"{meno}: {e}")
        RIADKY.append(f"| {meno} | – | – | – | ❌ {e} |")


def hlavny():
    meno = "hls_hlavny_2_varianty"
    p = os.path.join(PRIECINOK, meno)
    try:
        ffmpeg(p, OBRAZ + ["-t", "12", "-filter_complex", "[0:v]split=2[a][b];[b]scale=320:180[c]",
                           "-map", "[a]", "-map", "[c]", "-map", "1:a", "-map", "1:a"] + H264 +
               ["-b:v:0", "1500k", "-b:v:1", "400k", "-c:a", "aac", "-b:a", "96k", "-f", "hls", "-hls_time", "4",
                "-hls_list_size", "0", "-hls_playlist_type", "vod", "-master_pl_name", "master.m3u8",
                "-var_stream_map", "v:0,a:0 v:1,a:1", "-hls_segment_filename", "v%v_%03d.ts", "v%v.m3u8"])
        cesta = os.path.join(p, "master.m3u8")
        _, var, _ = rozbor_textu(cesta)
        moje = nas(cesta, "--obrazovka", "1920x1080")
        nezhody = []
        if moje["zoznam"].get("druh") != "hlavny" or len(moje["varianty"]) != len(var) or len(var) != 2:
            nezhody.append(f"variantov náš {len(moje['varianty'])}, text {len(var)}")
        for a, b in zip(moje["varianty"], var):
            for k in ("sirka", "rozlisenie", "kodeky", "adresa"):
                if a.get(k) != str(b[k]):
                    nezhody.append(f"variant {k}: náš {a.get(k)}, text {b[k]}")
        rozl = [v["rozlisenie"] for v in var]
        if sorted(rozl) != ["320x180", "640x360"]:
            nezhody.append(f"rozlíšenia {rozl} (FFmpeg)")
        velky = rozl.index("640x360") if "640x360" in rozl else None
        if moje["vyber"] != str(velky):
            nezhody.append(f"výber pri Full HD {moje['vyber']}, čakal sa {velky} (640x360)")
        maly = nas(cesta, "--obrazovka", "480x270")["vyber"]
        if maly != str(rozl.index("320x180") if "320x180" in rozl else None):
            nezhody.append(f"výber pri 480x270 {maly}, čakal sa 320x180")
        # každý variant: mediálny zoznam a pakety
        pakety = 0
        for v in var:
            seg, m2, n2 = over_segmenty(meno, v["adresa"], 3)
            pocet, n3 = porovnaj_pakety(seg, m2["pakety"])
            pakety += pocet
            nezhody += n2 + n3
        stav = ("✅ varianty ako text, výber podľa obrazovky, pakety oboch variantov bit po bite" if not nezhody
                else "❌ " + "; ".join(nezhody[:5]))
        RIADKY.append(f"| {meno} | 2 varianty | {pakety} | – | {stav} |")
        if nezhody:
            CHYBY.append(f"{meno}: " + "; ".join(nezhody[:5]))
    except Exception as e:  # noqa: BLE001
        CHYBY.append(f"{meno}: {e}")
        RIADKY.append(f"| {meno} | – | – | – | ❌ {e} |")


def main():
    vod("hls_ts_mp2", ["-c:a", "mp2", "-b:a", "192k"], [])
    vod("hls_ts_aac", ["-c:a", "aac", "-b:a", "128k"], ["-hls_flags", "independent_segments"])
    vod("hls_jeden_subor_useky", ["-c:a", "mp2"], ["-hls_flags", "single_file"], segmentovy_subor=None)
    fmp4()
    hlavny()
    print("| zoznam | segmentov | paketov | okno živého zdroja | výsledok |")
    print("|---|---|---|---|---|")
    for r in RIADKY:
        print(r)
    if CHYBY:
        print("\nCHYBY:\n" + "\n".join(CHYBY))
        sys.exit(1)
    print(f"\nVšetkých {len(RIADKY)} zoznamov HLS v poriadku.")


if __name__ == "__main__":
    main()
