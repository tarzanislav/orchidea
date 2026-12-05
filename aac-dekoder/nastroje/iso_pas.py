#!/usr/bin/env python3
"""D4-0: sú konformančné toky ISO/IEC 14496-26 (MPEG-4 audio) voľne na ISO Publicly Available Standards?

Len v CI, nie súčasť programu. Prehľadá oficiálne umiestnenie ISO PAS (standards.iso.org), nájde adresár tokov
14496-26, vypíše, čo obsahuje, a časť AAC-LC (`al<nastavenie>_<fs>` – prieskum A6 v #23 – aj so vzormi PCM rovnakého
mena) stiahne **len do pamäte behúňa** (actions/cache). Súbory nikdy nejdú do repozitára ani do artefaktov:
repozitár je verejný a licencia ISO PAS dovoľuje len vlastné použitie. Návrh MPEG N2203 sa tu nesťahuje (rieši ho
vlákno A s vlastníkom súkromne).

Použitie:
  iso_pas.py zoznam <zoznam.json>          prehľadá ISO PAS; súhrn v Markdowne na stdout; do $GITHUB_OUTPUT zapíše
                                           kluc=<odtlačok výberu> (prázdny = nie je čo stiahnuť)
  iso_pas.py stiahni <zoznam.json> <cieľ>  stiahne vybrané súbory (zo ZIP len vybrané členy cez HTTP Range);
                                           do $GITHUB_OUTPUT zapíše ok=1, ak sa stiahlo všetko
Nedostupná sieť nie je chyba (návratový kód 0, výsledok je v súhrne). Len štandardná knižnica Pythonu.
"""
import concurrent.futures
import hashlib
import html.parser
import io
import json
import os
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import zipfile

# ISO_PAS_KOREN len na miestnu skúšku (napr. http://127.0.0.1:8000/ittf/PubliclyAvailableStandards/)
PAS = os.environ.get("ISO_PAS_KOREN", "https://standards.iso.org/ittf/PubliclyAvailableStandards/")
# adresár tokov podľa indexu vyhľadávača (prieskum A6) a novšie umiestnenie elektronických príloh ISO
KANDIDATI = [PAS + "ISO_IEC_14496-26_2010_Bitstreams/", PAS.split("/ittf/")[0] + "/iso-iec/14496/-26/"]
SUVISIACE = re.compile(r"14496-26|14496-4|14496-5|13818-4|13818-5", re.I)
AAC_LC = re.compile(r"^al\d+_\d+", re.I)
# toky HE-AAC (SBR aj PS) – D4d; rovnaký výber ako over_aac.py
HE_AAC = re.compile(r"^al_sbr_", re.I)
VYBER = re.compile(AAC_LC.pattern + "|" + HE_AAC.pattern, re.I)
# rodina toku = slová na začiatku mena pred prvou číslicou (al, al_sbr_hq …) – prehľad, len mená
RODINA = re.compile(r"^([a-z]+(?:_[a-z]+)*)", re.I)
# vzor po kanáloch pri viackanálových tokoch: <tok>_<f|s|b|l><nn>.wav (varianty DRC „cut/boost“ sa nesťahujú)
VZOR_KANALA = re.compile(r"^(al\d+_\d+)_[fsbl]\d{2}$", re.I)
# HE-AAC: vzor dekodéra HQ `al_sbr_hq_<meno toku>`, viackanálový po kanáloch `…_f00`, `…_l00`
VZOR_KANALA_HE = re.compile(r"^(al_sbr_\S+?)_[fsbl]\d{2}$", re.I)
# PS: vzor dekodéra základnej úrovne `…_bl` a neobmedzeného `…_ur` (k toku al_sbr_ps_NN aj …_new, …_sigN)
VZOR_PS = re.compile(r"^(al_sbr_ps_\d+)_(bl|ur)$", re.I)
TOKY = (".mp4", ".m4a", ".3gp", ".aac", ".adts", ".adif", ".latm", ".loas")
HLAVICKY = {"User-Agent": "orchidea-ci/1.0 (overenie konformity AAC)"}
MAX_ADRESAROV = 2500
MAX_CAS = 300
MAX_BAJTOV = 3 * 2 ** 30
BLOK = 1 << 20
KONECNA = {}


def ziskaj(url, rozsah=None, hlava=False, timeout=40):
    """GET/HEAD s 3 pokusmi → (stav | None, hlavičky, telo, chyba); konečná adresa po presmerovaní v KONECNA[url]."""
    h = dict(HLAVICKY)
    if rozsah:
        h["Range"] = f"bytes={rozsah[0]}-{rozsah[1]}"
    chyba = ""
    for pokus in range(3):
        try:
            req = urllib.request.Request(url, headers=h, method="HEAD" if hlava else "GET")
            with urllib.request.urlopen(req, timeout=timeout) as o:
                KONECNA[url] = o.geturl()
                return o.status, o.headers, b"" if hlava else o.read(), ""
        except urllib.error.HTTPError as e:
            if e.code in (401, 403, 404, 410, 416):
                return e.code, e.headers, b"", f"HTTP {e.code}"
            chyba = f"HTTP {e.code}"
        except (urllib.error.URLError, TimeoutError, OSError) as e:
            chyba = str(getattr(e, "reason", e))[:160]
        if pokus < 2:
            time.sleep(2 * (pokus + 1))
    return None, None, b"", chyba


class Odkazy(html.parser.HTMLParser):
    def __init__(self):
        super().__init__()
        self.odkazy, self.titul, self._v_titule = [], "", False

    def handle_starttag(self, tag, attrs):
        if tag == "a":
            self.odkazy += [v for k, v in attrs if k == "href" and v]
        self._v_titule = tag == "title"

    def handle_data(self, data):
        if self._v_titule:
            self.titul += data.strip()

    def handle_endtag(self, tag):
        self._v_titule = False


def rozbor(url, telo):
    p = Odkazy()
    p.feed(telo.decode("utf-8", "replace"))
    return p


def odkazy(url, telo):
    p = rozbor(url, telo)
    vysl = []
    for h in p.odkazy:
        if h.startswith(("?", "#", "mailto:", "javascript:")):
            continue
        u = urllib.parse.urljoin(url, h).split("#")[0]
        if "?" not in u:
            vysl.append(u)
    return vysl


def meno(url):
    return urllib.parse.unquote(url.rstrip("/").rsplit("/", 1)[-1])


def je_html(hl):
    return "html" in (hl.get("Content-Type", "") if hl else "").lower()


def prehladaj(koren, stat):
    """Prehľadanie výpisu adresárov do šírky; vráti zoznam adries súborov pod koreňom. Odkaz bez lomky a bez
    prípony môže byť adresár (niektoré servery lomku nepíšu) – rozhodne HEAD podľa typu obsahu."""
    fronta, videne, subory = [koren], {koren}, []
    while fronta and stat["adresarov"] < MAX_ADRESAROV and time.monotonic() < stat["koniec"]:
        url = fronta.pop(0)
        if not url.endswith("/"):
            stav, hl, _, chyba = ziskaj(url, hlava=True)
            if stav != 200 or not je_html(hl):
                subory.append(url)
                continue
        stav, hl, telo, chyba = ziskaj(url)
        stat["adresarov"] += 1
        konecna = KONECNA.get(url, url)
        if stav != 200:
            stat["chyby"].append(f"{url}: {stav or chyba}")
            continue
        if not je_html(hl):
            subory.append(url.rstrip("/"))
            continue
        if not konecna.startswith(koren.rstrip("/")):
            stat["chyby"].append(f"{url}: presmerované na {konecna}")
            continue
        for u in odkazy(konecna, telo):
            if not u.startswith(koren) or u in videne:
                continue
            videne.add(u)
            bez_pripony = "." not in meno(u)
            (fronta if u.endswith("/") or bez_pripony else subory).append(u)
    stat["nedokoncene"] = stat.get("nedokoncene", False) or bool(fronta)
    return subory


class HttpSubor(io.RawIOBase):
    """Súbor na serveri čítaný po kúskoch cez HTTP Range – zo ZIP sa stiahne len adresár a vybrané členy."""

    def __init__(self, url, velkost):
        super().__init__()
        self.url, self.velkost, self.poz, self.pamat = url, velkost, 0, {}

    def readable(self):
        return True

    def seekable(self):
        return True

    def tell(self):
        return self.poz

    def seek(self, poz, odkial=0):
        self.poz = poz if odkial == 0 else self.poz + poz if odkial == 1 else self.velkost + poz
        return self.poz

    def readinto(self, b):
        n = max(0, min(len(b), self.velkost - self.poz))
        von = bytearray()
        while len(von) < n:
            i = (self.poz + len(von)) // BLOK
            if i not in self.pamat:
                od = i * BLOK
                stav, _, telo, chyba = ziskaj(self.url, (od, min(self.velkost, od + BLOK) - 1))
                if stav != 206:
                    raise OSError(f"HTTP Range: {stav or chyba}")
                if len(self.pamat) > 32:
                    self.pamat.clear()
                self.pamat[i] = telo
            zac = self.poz + len(von) - i * BLOK
            von += self.pamat[i][zac:zac + n - len(von)]
        b[:n] = von
        self.poz += n
        return n


def velkost_a_rozsah(url):
    stav, hl, _, chyba = ziskaj(url, hlava=True)
    if stav != 200 or hl is None:
        return None, False, stav or chyba
    return int(hl.get("Content-Length") or -1), "bytes" in (hl.get("Accept-Ranges") or "").lower(), ""


def bezpecna_cesta(cesta):
    c = os.path.normpath(cesta.replace("\\", "/")).lstrip("/")
    return None if c.startswith("..") or os.path.isabs(c) else c


def popis_stranky(url, stav, hl, telo, chyba):
    """Na rozbor, čo server naozaj vracia: konečná adresa, typ, veľkosť, titul a ukážka odkazov."""
    d = {"url": url, "stav": stav or chyba, "konecna": KONECNA.get(url, url),
         "typ": (hl.get("Content-Type", "") if hl else ""), "bajtov": len(telo or b"")}
    if stav == 200 and je_html(hl):
        p = rozbor(url, telo)
        d["titul"] = p.titul[:120]
        d["odkazov"] = len(p.odkazy)
        d["ukazka"] = list(dict.fromkeys(p.odkazy))[:25]
    return d


def mib(n):
    return f"{n / 2 ** 20:.1f} MiB"


def zapis_vystup(**hodnoty):
    if os.environ.get("GITHUB_OUTPUT"):
        with open(os.environ["GITHUB_OUTPUT"], "a") as s:
            for k, v in hodnoty.items():
                s.write(f"{k}={v}\n")


def zoznam(cesta_zoznamu):
    stat = {"adresarov": 0, "chyby": [], "koniec": time.monotonic() + MAX_CAS}
    vysl = {"pas": None, "suvisiace": [], "korene": [], "subory": 0, "pripony": {}, "vyber": [], "archivy": []}
    stav, hl, telo, chyba = ziskaj(PAS)
    vysl["pas"] = stav or chyba
    vysl["stranky"] = [popis_stranky(PAS, stav, hl, telo, chyba)]
    korene = list(KANDIDATI)
    if stav == 200:
        for u in odkazy(PAS, telo):
            m = meno(u)
            if SUVISIACE.search(m) and m not in vysl["suvisiace"]:
                vysl["suvisiace"].append(m)
                if "14496-26" in m and u.endswith("/") and u not in korene:
                    korene.insert(0, u)
    subory = []
    for k in korene:
        stav, hl, telo, chyba = ziskaj(k)
        vysl["korene"].append({"url": k, "stav": stav or chyba})
        vysl["stranky"].append(popis_stranky(k, stav, hl, telo, chyba))
        if stav == 200:
            subory += [(k, u) for u in prehladaj(k, stat)]
    vysl["subory"] = len(subory)
    for _, u in subory:
        p = os.path.splitext(meno(u))[1].lower() or "(bez prípony)"
        vysl["pripony"][p] = vysl["pripony"].get(p, 0) + 1
    # voľné toky AAC-LC a k nim vzory PCM rovnakého mena (ostatné súbory al* sa len spočítajú);
    # ZIP sa prezrie, len ak voľné toky nie sú
    al = [(k, u) for k, u in subory if VYBER.match(meno(u))]
    vysl["al_pripony"] = {}
    for _, u in al:
        p = os.path.splitext(meno(u))[1].lower() or "(bez prípony)"
        vysl["al_pripony"][p] = vysl["al_pripony"].get(p, 0) + 1
    rodiny = {}
    for _, u in subory:
        m = meno(u)
        if m.lower().endswith(TOKY):
            r = RODINA.match(m)
            kluc_r = r[1].lower() if r else "?"
            pocet, priklady = rodiny.get(kluc_r, (0, []))
            if len(priklady) < 4:
                priklady.append(m)
            rodiny[kluc_r] = (pocet + 1, priklady)
    vysl["rodiny"] = sorted(([k, n, p] for k, (n, p) in rodiny.items()), key=lambda x: -x[1])[:60]
    adresare = {}
    for k, u in subory:
        d = urllib.parse.unquote(u[len(k):]).rsplit("/", 1)[0] if "/" in u[len(k):] else "."
        adresare[d] = adresare.get(d, 0) + 1
    vysl["adresare"] = sorted(adresare.items(), key=lambda x: -x[1])[:40]
    toky = [(k, u) for k, u in al if meno(u).lower().endswith(TOKY)]
    kmene = {os.path.splitext(meno(u))[0].lower() for _, u in toky}
    def k_toku(u):
        stem = os.path.splitext(meno(u))[0].lower()
        m = VZOR_KANALA.match(stem)
        if stem in kmene or (m and m[1] in kmene):
            return True
        mp = VZOR_PS.match(stem)
        if mp:
            return any(k == mp[1].lower() or k.startswith(mp[1].lower() + "_") for k in kmene)
        if stem.startswith("al_sbr_hq_"):
            zak = "al_sbr_" + stem[len("al_sbr_hq_"):]
            mh = VZOR_KANALA_HE.match(zak)
            return zak in kmene or bool(mh and mh[1].lower() in kmene)
        return False

    vzory = [(k, u) for k, u in al if meno(u).lower().endswith((".wav", ".pcm")) and k_toku(u)]
    vysl["vzory_ine"] = sum(1 for _, u in al if meno(u).lower().endswith((".wav", ".pcm"))) - len(vzory)
    # vzory HE-AAC, ktoré sa k toku nepriradili (iné mená) – len mená, na doplnenie výberu
    vybrane = {u for _, u in vzory}
    vysl["he_vzory_ine"] = sorted(meno(u) for _, u in subory if HE_AAC.match(meno(u))
                                  and meno(u).lower().endswith((".wav", ".pcm")) and u not in vybrane)[:80]
    for k, u in toky + vzory:
        c = bezpecna_cesta(urllib.parse.unquote(u[len(k):]))
        if c:
            vysl["vyber"].append({"url": u, "cesta": c})
    if not vysl["vyber"]:
        for _, u in subory:
            if not u.lower().endswith(".zip") or time.monotonic() > stat["koniec"]:
                continue
            velkost, rozsah, chyba = velkost_a_rozsah(u)
            a = {"url": u, "velkost": velkost, "rozsah": rozsah, "clenov": 0, "aac_lc": 0, "chyba": chyba}
            if velkost and velkost > 0 and rozsah:
                try:
                    with zipfile.ZipFile(HttpSubor(u, velkost)) as z:
                        clenovia = z.infolist()
                    a["clenov"] = len(clenovia)
                    for c in clenovia:
                        if not c.is_dir() and AAC_LC.match(os.path.basename(c.filename)):
                            cesta = bezpecna_cesta(meno(u)[:-4] + "/" + c.filename)
                            if cesta:
                                a["aac_lc"] += 1
                                vysl["vyber"].append({"url": u, "clen": c.filename, "cesta": cesta,
                                                      "velkost": c.file_size, "zip_velkost": velkost})
                except (OSError, zipfile.BadZipFile, ValueError) as e:
                    a["chyba"] = str(e)[:160]
            vysl["archivy"].append(a)
    bez_velkosti = [v for v in vysl["vyber"] if "velkost" not in v]
    if len(bez_velkosti) <= 2000:
        with concurrent.futures.ThreadPoolExecutor(8) as ex:
            for v, (n, _, _) in zip(bez_velkosti, ex.map(lambda x: velkost_a_rozsah(x["url"]), bez_velkosti)):
                v["velkost"] = n
    vysl["adresarov"], vysl["nedokoncene"], vysl["chyby"] = stat["adresarov"], stat.get("nedokoncene"), stat["chyby"]
    with open(cesta_zoznamu, "w") as s:
        json.dump(vysl, s, ensure_ascii=False, indent=1)
    kluc = ""
    if vysl["vyber"]:
        kluc = hashlib.sha256(json.dumps([(v["url"], v.get("clen"), v.get("velkost")) for v in vysl["vyber"]])
                              .encode()).hexdigest()[:16]
    zapis_vystup(kluc=kluc)
    suhrn_zoznamu(vysl)


def suhrn_zoznamu(v):
    print(f"- **ISO PAS** ({PAS}): {'HTTP 200' if v['pas'] == 200 else 'nedostupné – ' + str(v['pas'])}")
    if v["suvisiace"]:
        print("- súvisiace položky PAS: " + ", ".join(f"`{m}`" for m in v["suvisiace"][:20]))
    elif v["pas"] == 200:
        print("- súvisiace položky PAS (14496-26/-4/-5, 13818-4/-5): v zozname nie sú")
    for k in v["korene"]:
        print(f"- adresár tokov {k['url']}: {'HTTP 200' if k['stav'] == 200 else k['stav']}")
    print(f"- prehľadaných adresárov: {v['adresarov']}{' (limit – nedokončené)' if v['nedokoncene'] else ''}, "
          f"súborov: {v['subory']}")
    if v["pripony"]:
        print("- prípony: " + ", ".join(f"{p} {n}" for p, n in sorted(v["pripony"].items(), key=lambda x: -x[1])[:15]))
    for a in v["archivy"]:
        print(f"- ZIP {meno(a['url'])}: {mib(a['velkost']) if a['velkost'] and a['velkost'] > 0 else '?'}, "
              f"HTTP Range {'áno' if a['rozsah'] else 'nie'}, členov {a['clenov']}, AAC-LC {a['aac_lc']}"
              f"{', ' + a['chyba'] if a['chyba'] else ''}")
    vyber = v["vyber"]
    toky = [x for x in vyber if x["cesta"].lower().endswith(TOKY)]
    vzory = set()
    for x in vyber:
        if x["cesta"].lower().endswith((".wav", ".pcm")):
            stem = os.path.splitext(os.path.basename(x["cesta"]))[0].lower()
            m = VZOR_KANALA.match(stem)
            vzory.add(m[1] if m else stem)
    spolu = sum(max(0, x.get("velkost") or 0) for x in vyber)
    if v.get("al_pripony"):
        print("- súbory `al*` podľa prípony: " + ", ".join(f"{p} {n}" for p, n in
                                                          sorted(v["al_pripony"].items(), key=lambda x: -x[1])))
    so_vzorom = sum(1 for x in toky if os.path.splitext(os.path.basename(x["cesta"]))[0].lower() in vzory)
    print(f"- **výber AAC-LC (`al<nastavenie>_<fs>`) na stiahnutie**: tokov {len(toky)}, z nich so vzorom PCM rovnakého "
          f"mena alebo po kanáloch {so_vzorom}; "
          f"spolu {len(vyber)} súborov, {mib(spolu)}; ďalších vzorov `al*` (iné mená, nesťahujú sa): "
          f"{v.get('vzory_ine', 0)}")
    if v.get("he_vzory_ine"):
        print("- vzory HE-AAC bez toku (prvých 80): " + ", ".join(f"`{m}`" for m in v["he_vzory_ine"]))
    if v.get("rodiny"):
        print("\n<details><summary>rodiny tokov podľa začiatku mena (počet, príklady)</summary>\n\n```")
        for k, n, p in v["rodiny"]:
            print(f"{n:6d}  {k:10s} {', '.join(p)}")
        print("```\n</details>")
    if v.get("adresare"):
        print("\n<details><summary>adresáre (súborov)</summary>\n\n```")
        for d, n in v["adresare"]:
            print(f"{n:6d}  {d}")
        print("```\n</details>")
    if toky:
        print("\n<details><summary>toky AAC-LC (veľkosť; * = má vzor PCM)</summary>\n\n```")
        for x in toky:
            k = os.path.splitext(os.path.basename(x["cesta"]))[0].lower()
            print(f"{'*' if k in vzory else ' '} {x['cesta']}  {x.get('velkost', '?')} B")
        print("```\n</details>")
    if v["chyby"]:
        print(f"- chyby prehľadávania ({len(v['chyby'])}): " + "; ".join(v["chyby"][:5]))
    if v.get("stranky"):
        print("\n<details><summary>čo vracia server (konečná adresa, typ, titul, ukážka odkazov)</summary>\n\n```")
        for d in v["stranky"]:
            print(f"{d['url']}\n  stav {d['stav']}, konečná {d['konecna']}, {d['typ']}, {d['bajtov']} B"
                  + (f", titul „{d.get('titul', '')}“, odkazov {d.get('odkazov', 0)}" if "odkazov" in d else ""))
            for o in d.get("ukazka", []):
                print(f"    {o[:150]}")
        print("```\n</details>")


def stiahni_jeden(x, ciel, koniec):
    """Jeden súbor (alebo člen ZIP) do cieľa; 2 pokusy. Vráti (bajtov, chyba)."""
    cesta = os.path.join(ciel, x["cesta"])
    if time.monotonic() > koniec:
        return 0, f"{x['cesta']}: časový limit"
    os.makedirs(os.path.dirname(cesta) or ".", exist_ok=True)
    chyba = ""
    for _ in range(2):
        try:
            if "clen" in x:
                with zipfile.ZipFile(HttpSubor(x["url"], x["zip_velkost"])) as zf, zf.open(x["clen"]) as z, \
                        open(cesta, "wb") as s:
                    while b := z.read(BLOK):
                        s.write(b)
            else:
                req = urllib.request.Request(x["url"], headers=HLAVICKY)
                with urllib.request.urlopen(req, timeout=120) as o, open(cesta, "wb") as s:
                    while b := o.read(BLOK):
                        s.write(b)
            n = os.path.getsize(cesta)
            if x.get("velkost") not in (None, -1, n):
                raise OSError(f"veľkosť {n} ≠ {x['velkost']}")
            return n, ""
        except (OSError, zipfile.BadZipFile, urllib.error.URLError, ValueError) as e:
            chyba = f"{x['cesta']}: {str(e)[:120]}"
            if os.path.exists(cesta):
                os.remove(cesta)
    return 0, chyba


def stiahni(cesta_zoznamu, ciel):
    with open(cesta_zoznamu) as s:
        v = json.load(s)
    vyber = v.get("vyber", [])
    os.makedirs(ciel, exist_ok=True)
    spolu, chyby, pocet = 0, [], 0
    if sum(max(0, x.get("velkost") or 0) for x in vyber) > MAX_BAJTOV:
        print(f"- výber je väčší ako {mib(MAX_BAJTOV)} – sťahujú sa len toky a vzory do limitu")
    koniec = time.monotonic() + 1500
    zaciatok = time.monotonic()
    # toky sú vo výbere pred vzormi; najviac MAX_BAJTOV spolu (podľa veľkostí zo zoznamu)
    davka, odhad = [], 0
    for x in vyber:
        odhad += max(0, x.get("velkost") or 0)
        if odhad > MAX_BAJTOV:
            chyby.append(f"{x['cesta']}: limit veľkosti")
            continue
        davka.append(x)
    with concurrent.futures.ThreadPoolExecutor(6) as ex:
        for n, chyba in ex.map(lambda x: stiahni_jeden(x, ciel, koniec), davka):
            if chyba:
                chyby.append(chyba)
            else:
                spolu += n
                pocet += 1
    with open(os.path.join(ciel, "ZOZNAM.txt"), "w") as s:
        for x in vyber:
            s.write(f"{x['cesta']}\n")
    print(f"- stiahnuté (len do pamäte behúňa, nie do repozitára ani artefaktov): {pocet} z {len(vyber)} súborov, "
          f"{mib(spolu)} za {time.monotonic() - zaciatok:.0f} s")
    if chyby:
        print(f"- chyby sťahovania ({len(chyby)}): " + "; ".join(chyby[:5]))
    zapis_vystup(ok="1" if not chyby and pocet else "0")


def main():
    if len(sys.argv) >= 3 and sys.argv[1] == "zoznam":
        zoznam(sys.argv[2])
    elif len(sys.argv) >= 4 and sys.argv[1] == "stiahni":
        stiahni(sys.argv[2], sys.argv[3])
    else:
        print(__doc__)
        sys.exit(2)


main()
