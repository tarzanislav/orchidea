#!/usr/bin/env python3
"""Nezávislý rozhodca pre zoznamy HLS a živý prúd (D5, RFC 8216).

FFmpeg (muxer hls – nezávislý zapisovač) vytvorí zoznamy a segmenty: VOD s MPEG-TS (MP2, AAC), jeden súbor
s úsekmi (EXT-X-BYTERANGE), hlavný zoznam s dvoma variantmi, segmenty fMP4 (EXT-X-MAP) a dva samostatné
zoznamy s inou časovou osou, ktoré tento skript spojí cez EXT-X-DISCONTINUITY (RFC 8216 §4.3.2.3). Overí sa:

1. **rozbor zoznamu** (`media_hls`) proti jednoduchému samostatnému rozboru textu v tomto skripte – počet a
   poradie segmentov, trvania EXTINF, adresy, úseky, mapa, varianty (šírka pásma, rozlíšenie, kodeky);
2. **pakety** – segmenty za sebou idú po náhodných kúskoch cez živý zdroj (`ZivyZdroj`) do čítačky MPEG-TS;
   každý paket (čas, kľúčovosť, veľkosť, MD5 obsahu) sa porovná s **ffprobe** na tých istých bajtoch
   spojených do jedného súboru;
3. **výber variantu** podľa obrazovky;
4. **nespojitosť** – pred hranicou pakety bit po bite ako ffprobe na prvej časti, za ňou ako ffprobe na druhej
   časti posunuté o jednu konštantu pre všetky stopy; čas žiadnej stopy necúvne a aspoň jedna nadviaže presne.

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
    koniec = nesp = 0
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
        elif r == "#EXT-X-DISCONTINUITY":
            nesp = 1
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
            s = {"cislo": prve + len(seg), "trvanie": trvanie, "adresa": adresa, "nespojitost": nesp,
                 "mapa": os.path.join(os.path.dirname(cesta), mapa) if mapa else "-"}
            if rozsah:
                s["n"], s["o"] = rozsah
            seg.append(s)
            trvanie = rozsah = None
            nesp = 0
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
                                     "trvanie": cislo("trvanie"), "kluc": pole["kluc"] == "1",
                                     "velkost": int(pole["velkost"]), "md5": pole["md5"]})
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
                "rozsah": f"{b['n']}@{b['o']}" if "n" in b else "-", "nespojitost": str(b["nespojitost"])}
        for k, v in ocak.items():
            if a.get(k) != v:
                nezhody.append(f"segment {b['cislo']} {k}: náš {a.get(k)}, text {v}")
    if n is not None and len(seg) < n:
        nezhody.append(f"segmentov len {len(seg)}")
    return seg, moje, nezhody


def spoj_a_rozhodni(seg, meno="_spojene.ts"):
    """ffprobe na bajtoch segmentov spojených za sebou (rovnako ako ich dostal živý zdroj)."""
    spojene = os.path.join(os.path.dirname(seg[0]["adresa"]), meno)
    with open(spojene, "wb") as f:
        for s in seg:
            d = open(s["adresa"], "rb").read()
            f.write(d[s["o"]:s["o"] + s["n"]] if "n" in s else d)
    return rozhodca_paketov(spojene)


def porovnaj_pakety(seg, moje):
    """Rozhodca: ffprobe na bajtoch segmentov spojených za sebou (rovnako ako ich dostal živý zdroj)."""
    return porovnaj_zoznam(spoj_a_rozhodni(seg), moje)


def porovnaj_zoznam(ocak, moje):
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
        pocet = "–"
        if all(s["mapa"] == "-" for s in seg):
            nezhody.append("FFmpeg nenapísal EXT-X-MAP")
        else:
            # rozhodca: ffprobe na inicializácii a segmentoch za sebou (to isté dostal živý zdroj)
            spojene = os.path.join(p, "_spojene.mp4")
            with open(spojene, "wb") as f:
                f.write(open(seg[0]["mapa"], "rb").read())
                for s in seg:
                    f.write(open(s["adresa"], "rb").read())
            pocet, n2 = porovnaj_zoznam(rozhodca_paketov(spojene), moje["pakety"])
            nezhody += n2
        v = moje["vysledok"]
        stav = ("✅ zoznam ako text (EXT-X-MAP), pakety fMP4 cez živý zdroj bit po bite" if not nezhody
                else "❌ " + "; ".join(nezhody[:5]))
        RIADKY.append(f"| {meno} | {len(seg)} | {pocet} | {v.get('najviac_v_okne')} B, čakaní {v.get('cakani')} | {stav} |")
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


def nespojitost():
    """Dve časti s inou časovou osou (druhá -output_ts_offset 5000 s) spojené cez EXT-X-DISCONTINUITY."""
    meno = "hls_nespojitost"
    p = os.path.join(PRIECINOK, meno)
    try:
        casti = []
        for cast, posun in (("a", "0"), ("b", "5000")):
            ffmpeg(os.path.join(p, cast), OBRAZ + ["-t", "8"] + H264 +
                   ["-c:a", "mp2", "-output_ts_offset", posun, "-f", "hls", "-hls_time", "4", "-hls_list_size", "0",
                    "-hls_playlist_type", "vod", "-hls_segment_filename", "seg%03d.ts", "index.m3u8"])
            riadky = open(os.path.join(p, cast, "index.m3u8"), encoding="utf-8").read().splitlines()
            casti.append(riadky)
        ciel = max(int(r.split(":")[1]) for c in casti for r in c if r.startswith("#EXT-X-TARGETDURATION:"))
        text = ["#EXTM3U", "#EXT-X-VERSION:3", f"#EXT-X-TARGETDURATION:{ciel}", "#EXT-X-MEDIA-SEQUENCE:0",
                "#EXT-X-PLAYLIST-TYPE:VOD"]
        for cast, riadky in zip("ab", casti):
            if cast == "b":
                text.append("#EXT-X-DISCONTINUITY")
            for r in riadky:
                if r.startswith("#EXTINF:"):
                    text.append(r)
                elif r and not r.startswith("#"):
                    text.append(f"{cast}/{r}")
        text.append("#EXT-X-ENDLIST")
        cesta = os.path.join(p, "index.m3u8")
        open(cesta, "w", encoding="utf-8").write("\n".join(text) + "\n")
        seg, moje, nezhody = over_segmenty(meno, cesta, 4)
        hranica = next(i for i, s in enumerate(seg) if s["nespojitost"])
        a = spoj_a_rozhodni(seg[:hranica], "_a.ts")
        b = spoj_a_rozhodni(seg[hranica:], "_b.ts")
        pakety = moje["pakety"]
        posun = None
        presne = 0
        for stopa in sorted({x["stopa"] for x in a + b + pakety}):
            m_s = [x for x in pakety if x["stopa"] == stopa]
            a_s = [x for x in a if x["stopa"] == stopa]
            b_s = [x for x in b if x["stopa"] == stopa]
            if len(m_s) != len(a_s) + len(b_s):
                nezhody.append(f"stopa {stopa}: paketov {len(m_s)}, rozhodca {len(a_s)} + {len(b_s)}")
                continue
            for i, (x, y) in enumerate(zip(m_s, a_s + b_s)):
                za = i >= len(a_s)
                if za and posun is None and x["pts"] is not None and y["pts"] is not None:
                    posun = x["pts"] - y["pts"]
                d = posun if za else 0
                for k in ("pts", "dts", "kluc", "velkost", "md5"):
                    v = y[k] + d if k in ("pts", "dts") and y[k] is not None and d is not None else y[k]
                    if x[k] != v and not (k == "dts" and (x[k] is None or y[k] is None)):
                        nezhody.append(f"stopa {stopa} paket {i} {k}: náš {x[k]}, rozhodca {v}"
                                       + (" (za hranicou, posun)" if za else ""))
                if len(nezhody) > 5:
                    break
            koniec = max((x["pts"] + x["trvanie"] for x in m_s[:len(a_s)]
                          if x["pts"] is not None and x["trvanie"] is not None), default=None)
            zaciatok = min((x["pts"] for x in m_s[len(a_s):] if x["pts"] is not None), default=None)
            if koniec is not None and zaciatok is not None:
                if zaciatok < koniec:
                    nezhody.append(f"stopa {stopa}: za hranicou {zaciatok} < koniec pred ňou {koniec} (cúvnutie)")
                presne += zaciatok == koniec
        if not presne:
            nezhody.append("žiadna stopa nenadviazala presne na svoj koniec")
        stav = (f"✅ pred hranicou bit po bite, za ňou posun {posun} tikov pre všetky stopy, čas necúva"
                if not nezhody else "❌ " + "; ".join(nezhody[:5]))
        v = moje["vysledok"]
        RIADKY.append(f"| {meno} | {len(seg)} | {len(a) + len(b)} | {v.get('najviac_v_okne')} B, čakaní "
                      f"{v.get('cakani')} | {stav} |")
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
    nespojitost()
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
