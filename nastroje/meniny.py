#!/usr/bin/env python3
"""A16 (R9, 4. 12. 2026): kalendáre mien Česka a Slovenska pre balík lokalizacia – stiahnutie, kontrola, porovnanie.

Rozhodnutie vlastníka z 28. 11. 2026: CZ – oficiálny kalendár od roku 1989 nie je, preto bežne používaný občiansky
kalendár z otvoreného zdroja; SK – kalendár Kalendárovej komisie MK SR je len odporúčanie pre vydavateľov a licenciu
na prevzatie zoznamu neuvádza, preto tiež otvorený zdroj. Oba sú vo vlastnom súbore s uvedenou licenciou
(zdroje.json). Mená ostávajú v krabičke – krabička nič nesťahuje, sťahuje sa len tu v CI.

Zdroje:
  - CZ: Wikipedie (cs.wikipedia.org) – články dní roka „1. leden“ … „31. prosinec“: veta v úvode „Svátek má …“,
    bez nej prvá odrážka pod Česko (mená s odkazom; `den_cz`); licencia CC BY-SA 4.0; sviatky CZ nie z článkov, ale
    pevný zoznam podľa zákona č. 245/2000 Sb. (`SVIATKY_CZ`), v dňoch bez mena (`DNI_BEZ_MENA_CZ`) len veta v úvode;
  - SK: Wikipédia (sk.wikipedia.org) – články dní „1. január“ … „31. december“, sekcia Sviatky / Meniny
    (Slovensko), alebo veta „Meniny má …“; licencia CC BY-SA 4.0;
  - porovnanie – druhý nezávislý zdroj (rozdiely sa len VYPÍŠU, nič sa neopravuje): Wikidata, vlastnosť P1750
    „meniny“ s kvalifikátorom krajiny (Česko Q213, Slovensko Q214), CC0; navyše krížovo mená SK z českých článkov
    dní a mená CZ zo slovenských (iné spoločenstvo autorov).
Záložne – ak články dní nedajú aspoň 360 dní – zoznamová stránka (--cz-stranka / --sk-stranka „wiki:Názov“,
inak známe názvy); pri neúspechu skript vypíše výsledky vyhľadávania na wiki, aby vlákno A vedelo stránku zvoliť.

Výstup do priečinka: meniny-cz.tsv a meniny-sk.tsv (tvar lokalizacia/data: `MM-DD<TAB>meno|meno|!sviatok`),
porovnanie-meniny.md (všetky rozdiely a rozbor dní bez mena); súhrn v Markdowne na štandardný výstup (pre
$GITHUB_STEP_SUMMARY). Kontroly ako skúška Rustu skutocne_udaje_su_platne: 366 dní (aj 29. 2.), každý deň meno
alebo sviatok, nič dvakrát v jednom dni. Mená sa neprekladajú (vlastník 5. 12. 2026: „mená pre angličtinu vylúč“).

Použitie: python3 nastroje/meniny.py <výstupný priečinok> [--cz-stranka WIKI:NÁZOV] [--sk-stranka WIKI:NÁZOV]
                                                        [--bez-wikidata]
          python3 nastroje/meniny.py --skusky      (skúšky rozboru wikitextu bez siete)
Len štandardná knižnica Pythonu. Návratový kód: 0 = súbory zapísané (výsledky kontrol sú v súhrne – posúdi ich
vlákno A), 1 = zdroj nedal použiteľný kalendár (aspoň 300 dní) alebo zlyhali skúšky.
"""

import datetime
import html
import json
import re
import sys
import time
import unicodedata
import urllib.parse
import urllib.request
from pathlib import Path

KOREN = Path(__file__).resolve().parent.parent
API = {w: f"https://{w}.wikipedia.org/w/api.php" for w in ("cs", "sk", "en")}
SPARQL = "https://query.wikidata.org/sparql"
AGENT = "ORCHIDEA-meniny/1.0 (https://github.com/tarzanislav/orchidea; nastroje/meniny.py)"
LICENCIA = "CC BY-SA 4.0 (https://creativecommons.org/licenses/by-sa/4.0/)"

MESIACE = {
    "cs": ["leden", "únor", "březen", "duben", "květen", "červen", "červenec", "srpen", "září", "říjen", "listopad",
           "prosinec"],
    "sk": ["január", "február", "marec", "apríl", "máj", "jún", "júl", "august", "september", "október", "november",
           "december"],
    "en": ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October",
           "November", "December"],
}
# druhý pád (zoznamy „1. ledna – Karina“)
MESIACE_2 = {
    "cs": ["ledna", "února", "března", "dubna", "května", "června", "července", "srpna", "září", "října",
           "listopadu", "prosince"],
    "sk": ["januára", "februára", "marca", "apríla", "mája", "júna", "júla", "augusta", "septembra", "októbra",
           "novembra", "decembra"],
}
DNI_V_MESIACI = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
VSETKY_DNI = [(m, d) for m in range(1, 13) for d in range(1, DNI_V_MESIACI[m - 1] + 1)]
# dni, ktorých rozbor sa vždy vypíše (sviatky, 29. 2., dvojice mien)
VZORKA = [(1, 1), (2, 2), (2, 29), (3, 14), (5, 1), (5, 8), (7, 5), (7, 6), (8, 10), (9, 1), (9, 11), (10, 9), (10, 21),
          (10, 28), (11, 2), (11, 17), (11, 30), (12, 15), (12, 24), (12, 25)]

VLASTNA = {"cs": "CZ", "sk": "SK"}
NADPIS = re.compile(r"^(={2,6})\s*(.+?)\s*\1\s*$")
SEKCIA = re.compile(r"sv[áa]t(?:ky|ek)|sviat(?:ky|ok)|j?menin|meniny", re.I)
NADPIS_MIEN = re.compile(r"j?menin|sv[áa]tek\s+(?:m[áa]|maj[íú]|slav)", re.I)
KRAJINA = {
    "CZ": re.compile(r"(?<!\w)(?:Česk(?!oslov)\w*|ČR|CZE?)(?!\w)"),
    "SK": re.compile(r"(?<!\w)(?:Slovensk\w*|SR|SVK|SK)(?!\w)"),
}
NAVESTIE_MIEN = re.compile(r"^(?:j?menin\w*|jm[ée]na?|men[áa]|sv[áa]tek|sviatok)(?:\s+(?:m[áa]|maj[íú]|slav[íi]|oslavuj[eú]))?$",
                           re.I)
NAVESTIE_SVIATKU = re.compile(r"st[áa]tn|št[áa]tn|v[ýy]znamn|pam[ěä]tn|sviatk|sv[áa]tk|prázdnin|den\b|deň\b", re.I)
VETA_MIEN = {
    "cs": re.compile(r"(?:Svátek|Jmeniny)(?:\s+v\s+Česku)?\s+(?:má|mají|slaví)\s+(.+?)(?:\.\s|\.$|\n|$)", re.M),
    "sk": re.compile(r"(?:Meniny|Sviatok)(?:\s+na\s+Slovensku)?\s+(?:má|majú|oslavuje|oslavujú|slávi)\s+(.+?)"
                     r"(?:\.\s|\.$|\n|$)", re.M),
}
# návestie za pomlčkou: „* Slovensko – Ondrej, Andrej“ (len ak je v ňom krajina)
POMLCKA = re.compile(r"\s+[–—-]\s+")
# parameter šablóny v riadku („| jmeniny = Ondřej“, „| slovensko = Ondrej, Andrej“) – infobox alebo šablóna sviatkov
PARAMETER = re.compile(r"^\|\s*([^=|{}\[\]]+?)\s*=\s*(.*)$")
PARAMETER_MIEN = re.compile(r"^(?:j?menin[^\W\d_]*|sv[áa]tek|sviatok)(?:[\s_-]+([^\W\d_]+))?$", re.I)


def krajina_parametra(meno):
    """Krajina z mena parametra šablóny (malé písmená): česko, cz, čr / slovensko, sk, sr."""
    meno = meno.lower()
    if meno in ("cz", "cs", "čr", "cr") or meno.startswith(("česk", "cesk")):
        return "CZ"
    if meno in ("sk", "sr") or meno.startswith("slovensk"):
        return "SK"
    return None
JEDNO_MENO = re.compile(r"^[A-ZÁÄČĎÉĚÍĹĽŇÓÔŔŘŠŤÚŮÝŽÖÜ][a-záäčďéěíĺľňóôŕřšťúůýžöü'’-]+$")
# jedno slovo s veľkým písmenom, ktoré nie je meno (sviatky a slová z viet)
NIE_MENA = {"Hromnice", "Velikonoce", "Vánoce", "Dušičky", "Silvestrovská", "Svátek", "Sviatok", "Meniny", "Jmeniny",
            "Česko", "Slovensko", "Žádné", "Žiadne", "Nikdo", "Nikto", "Nie", "Ne", "Turíce", "Letnice", "Vianoce"}


class Chyba(Exception):
    pass


# ---------------------------------------------------------------- sieť


def ziadost(url, parametre=None, data=None, prijmi="application/json"):
    """GET (parametre) alebo POST (data) s opakovaním; vráti JSON."""
    adresa = url + ("?" + urllib.parse.urlencode(parametre) if parametre else "")
    telo = urllib.parse.urlencode(data).encode() if data else None
    for pokus in range(5):
        try:
            req = urllib.request.Request(adresa, data=telo, headers={"User-Agent": AGENT, "Accept": prijmi})
            with urllib.request.urlopen(req, timeout=180) as r:
                j = json.load(r)
            if isinstance(j, dict) and j.get("error", {}).get("code") == "maxlag":
                time.sleep(5 * (pokus + 1))
                continue
            if isinstance(j, dict) and "error" in j:
                raise Chyba(f"{url}: {j['error'].get('code')} – {j['error'].get('info')}")
            return j
        except Chyba:
            raise
        except Exception as e:  # noqa: BLE001 – zopakovať (služba občas preťažená)
            print(f"{url}: pokus {pokus + 1} zlyhal: {e}", file=sys.stderr)
            time.sleep(5 * (pokus + 1))
    raise Chyba(f"{url} neodpovedá")


def stranky(wiki, nazvy):
    """Wikitext stránok (po 50, presmerovania sa nasledujú): {požadovaný názov: (text, revízia, skutočný názov)}."""
    vysledok = {}
    for i in range(0, len(nazvy), 50):
        skupina = nazvy[i:i + 50]
        parametre = {"action": "query", "prop": "revisions", "rvprop": "content|ids", "rvslots": "main",
                     "titles": "|".join(skupina), "redirects": "1", "format": "json", "formatversion": "2",
                     "maxlag": "5"}
        stranky_v, prevod = {}, {}
        pokracuj = {}
        while True:
            j = ziadost(API[wiki], {**parametre, **pokracuj})
            q = j.get("query", {})
            for x in q.get("normalized", []) + q.get("redirects", []):
                prevod[x["from"]] = x["to"]
            for s in q.get("pages", []):
                rev = (s.get("revisions") or [{}])[0]
                text = rev.get("slots", {}).get("main", {}).get("content")
                if text is not None:
                    stranky_v[s["title"]] = (text, rev.get("revid", 0), s["title"])
            if "continue" not in j:
                break
            pokracuj = j["continue"]
        for n in skupina:
            cielovy = n
            for _ in range(3):
                cielovy = prevod.get(cielovy, cielovy)
            if cielovy in stranky_v:
                vysledok[n] = stranky_v[cielovy]
        time.sleep(1)
    return vysledok


def rozbal_sablony(wiki, titul, fragmenty):
    """Rozbalí šablóny vo fragmentoch textu (v kontexte stránky `titul`) – jedna požiadavka na stránku."""
    if not fragmenty:
        return []
    znacka = "\n@@ORCHIDEA-ODDEL-%d@@\n"
    text = "".join(f + znacka % i for i, f in enumerate(fragmenty))
    j = ziadost(API[wiki], data={"action": "expandtemplates", "format": "json", "formatversion": "2",
                                 "prop": "wikitext", "title": titul, "text": text})
    casti = re.split(r"\n?@@ORCHIDEA-ODDEL-\d+@@\n?", j.get("expandtemplates", {}).get("wikitext", ""))
    time.sleep(0.3)
    return (casti + [""] * len(fragmenty))[:len(fragmenty)]


def hladaj(wiki, dotaz):
    j = ziadost(API[wiki], {"action": "query", "list": "search", "srsearch": dotaz, "srlimit": "10",
                            "format": "json", "formatversion": "2"})
    return [x["title"] for x in j.get("query", {}).get("search", [])]


# ---------------------------------------------------------------- rozbor wikitextu


def bez_poznamok(t):
    t = re.sub(r"<!--.*?-->", "", t, flags=re.S)
    t = re.sub(r"<ref[^>/]*/>", "", t)
    return re.sub(r"<ref[^>]*>.*?</ref>", "", t, flags=re.S)


def odstran_znacky(t):
    """Wikitext → čistý text: odkazy na text, bez šablón, súborov, kategórií, HTML a zvýraznenia."""
    t = bez_poznamok(t)
    while True:
        u = re.sub(r"\{\{[^{}]*\}\}", "", t)
        if u == t:
            break
        t = u
    t = re.sub(r"\[\[(?:Soubor|Súbor|File|Image|Obrázek|Obrázok|Kategorie|Kategória|Category):[^\]]*\]\]", "", t,
               flags=re.I)
    t = re.sub(r"\[\[(?:[^|\]]*\|)?([^\]]*)\]\]", r"\1", t)
    t = re.sub(r"\[https?://\S+\s*([^\]]*)\]", r"\1", t)
    t = re.sub(r"<[^>]+>", "", t)
    t = t.replace("'''", "").replace("''", "")
    return html.unescape(t).replace("\xa0", " ").strip()


def rozdel_navestie(t):
    """„Návestie: obsah“ – prvá dvojbodka mimo [[…]] a {{…}}; bez dvojbodky (None, t)."""
    hlbka, i = 0, 0
    while i < len(t):
        dva = t[i:i + 2]
        if dva in ("[[", "{{"):
            hlbka += 1
            i += 2
            continue
        if dva in ("]]", "}}"):
            hlbka = max(0, hlbka - 1)
            i += 2
            continue
        if t[i] == ":" and hlbka == 0:
            navestie = t[:i]
            if len(odstran_znacky(navestie)) <= 60:
                return navestie, t[i + 1:]
            return None, t
        i += 1
    return None, t


def krajiny_v(t):
    return [k for k, vzor in KRAJINA.items() if vzor.search(t)]


def druh_navestia(navestie):
    """'mena', 'sviatok' alebo None podľa slov návestia (bez krajiny)."""
    cisty = odstran_znacky(navestie)
    for k in KRAJINA.values():
        cisty = k.sub("", cisty)
    cisty = cisty.strip(" -–,;'")
    if not cisty:
        return None
    if NAVESTIE_MIEN.match(cisty):
        return "mena"
    if NAVESTIE_SVIATKU.search(cisty):
        return "sviatok"
    return None


def useky_mien(wikitext, wiki):
    """Úseky s menami z článku dňa: [(krajina, druh, wikitext úseku)], druh 'mena' / 'sviatok' / None (podľa slov).

    Hľadá sekciu Svátky / Sviatky / Jmeniny / Meniny; v nej krajinu z podnadpisu („=== Česko ===“) alebo
    z návestia odrážky („* Slovensko: …“, ďalšie hlbšie odrážky patria k nej). Sekcia Meniny bez krajiny patrí
    krajine wiki. Ak pre krajinu wiki nič nie je, skúsi vetu v úvode („Svátek má …“, „Meniny má …“)."""
    vlastna = VLASTNA.get(wiki)
    text = bez_poznamok(wikitext)
    useky = []
    v_sekcii, uroven_sekcie = False, 0
    prazdna_sekcia, useky_na_zaciatku = None, 0
    k_sekcie, mena_sekcie = [], False
    k_pod, mena_pod = [], False
    k_odrazky, hlbka_odrazky = [], 0
    for riadok in text.split("\n"):
        pz = PARAMETER.match(riadok.strip())
        if pz:
            meno_p, hodnota = pz.group(1).strip(), pz.group(2)
            zm = PARAMETER_MIEN.match(meno_p)
            if zm:
                # „jmeniny“, „meniny_sk“ – kdekoľvek v článku (infobox)
                k = krajina_parametra(zm.group(1) or "") or vlastna
                if k:
                    useky.append((k, "mena", hodnota))
            elif v_sekcii and krajina_parametra(meno_p):
                useky.append((krajina_parametra(meno_p), None, hodnota))
            continue
        h = NADPIS.match(riadok.strip())
        if h:
            uroven, nazov = len(h.group(1)), h.group(2)
            if v_sekcii and uroven <= uroven_sekcie:
                v_sekcii = False
                # sekcia sviatkov bez obsahu: podnadpis krajiny môže prísť až za ďalším nadpisom (13. září 2026)
                prazdna_sekcia = uroven_sekcie if len(useky) == useky_na_zaciatku else None
            if not v_sekcii and SEKCIA.search(odstran_znacky(nazov)):
                v_sekcii, uroven_sekcie, useky_na_zaciatku = True, uroven, len(useky)
                k_sekcie, mena_sekcie = krajiny_v(nazov), bool(NADPIS_MIEN.search(odstran_znacky(nazov)))
                k_pod, mena_pod, k_odrazky = [], False, []
            elif not v_sekcii and prazdna_sekcia is not None and uroven > prazdna_sekcia and krajiny_v(nazov):
                v_sekcii, uroven_sekcie, useky_na_zaciatku = True, prazdna_sekcia, len(useky)
                k_sekcie, mena_sekcie = [], False
                k_pod, mena_pod, k_odrazky = krajiny_v(nazov), bool(NADPIS_MIEN.search(odstran_znacky(nazov))), []
                prazdna_sekcia = None
            elif v_sekcii:
                k_pod, mena_pod, k_odrazky = krajiny_v(nazov), bool(NADPIS_MIEN.search(odstran_znacky(nazov))), []
            continue
        if not v_sekcii or not riadok.strip() or riadok.lstrip().startswith(("{|", "|}", "|-", "|+", "!")):
            continue
        hlbka = len(riadok) - len(riadok.lstrip("*#:;"))
        t = riadok.lstrip("*#:;|").strip()
        # pseudonadpis: „; Česko“ (definičný zoznam) alebo riadok len s tučným textom „'''Slovensko'''“
        # „'''Česko:'''“ (4. listopad) – dvojbodka v tučnom texte nie je návestie s obsahom
        tucny = re.fullmatch(r"'''[^']+'''\s*:?", t)
        definicia = riadok.lstrip().startswith(";") and rozdel_navestie(t.rstrip(":"))[0] is None
        if (tucny or definicia) and len(odstran_znacky(t)) <= 40:
            k_pod, mena_pod, k_odrazky = krajiny_v(t), bool(NADPIS_MIEN.search(odstran_znacky(t))), []
            continue
        navestie, obsah = rozdel_navestie(t)
        if navestie is None:
            casti = POMLCKA.split(t, maxsplit=1)
            if len(casti) == 2 and krajiny_v(casti[0]) and len(odstran_znacky(casti[0])) <= 40:
                navestie, obsah = casti
        k_nav = krajiny_v(navestie) if navestie is not None else []
        druh = druh_navestia(navestie) if navestie is not None else None
        if navestie is not None and not k_nav and druh is None:
            # dvojbodka nie je návestie (napr. čas „8:00“) – celý riadok je obsah
            obsah = t
        if k_nav:
            krajiny = k_nav
            k_odrazky, hlbka_odrazky = k_nav, max(hlbka, 1)
        elif k_odrazky and hlbka > hlbka_odrazky:
            krajiny = k_odrazky
        else:
            k_odrazky = []
            # „Meniny: …“ / „Jmeniny: …“ bez krajiny patrí krajine wiki
            mena_tu = mena_pod or mena_sekcie or druh == "mena"
            krajiny = k_pod or k_sekcie or ([vlastna] if mena_tu and vlastna else [])
        if (mena_pod or mena_sekcie) and druh is None:
            druh = "mena"
        for k in krajiny:
            useky.append((k, druh, obsah))
    if vlastna:
        # veta v úvode („Svátek má Kristián.“) – meno občianskeho kalendára; pre CZ má prednosť pred odrážkami
        uvod = re.split(r"^==", text, maxsplit=1, flags=re.M)[0]
        for m in VETA_MIEN[wiki].finditer(uvod):
            useky.append((vlastna, "uvod", m.group(1)))
    return useky


def polozky_useku(obsah, druh):
    """Úsek → ([mená], [sviatky]). Dvojice „Adam a Eva“, „Rút/Matylda“ sa rozdelia; viacslovné = sviatok."""
    t = odstran_znacky(obsah).replace("||", ",")
    t = re.sub(r"\([^()]*\)", "", t)
    t = re.sub(r"(?<!\w)(?:též|také|tiež|aj)\s+", "", t, flags=re.I)
    mena, sviatky = [], []
    for cast in re.split(r"\s*[,;•·]\s*", t):
        cast = cast.strip(" .:–—-*|\"„“")
        if not cast:
            continue
        slova = re.split(r"\s+(?:a|i|alebo|nebo|und|and)\s+|\s*/\s*|\s+[–—-]\s+", cast)
        if len(slova) > 1 and all(JEDNO_MENO.match(s.strip()) for s in slova):
            kusy = [s.strip() for s in slova]
        else:
            kusy = [cast]
        for k in kusy:
            if druh != "sviatok" and JEDNO_MENO.match(k) and k not in NIE_MENA:
                mena.append(k)
            elif len(k) > 1 and not NAVESTIE_MIEN.match(k):
                sviatky.append(k[0].upper() + k[1:])
    return mena, sviatky


def bez_opakovania(v):
    videne, out = set(), []
    for x in v:
        if x not in videne:
            videne.add(x)
            out.append(x)
    return out


def den_z_usekov(useky, krajina, rozbalene=None):
    """Mená a sviatky krajiny z úsekov článku (šablóny už rozbalené v `rozbalene` – rovnaké poradie).

    CZ: mená občianskeho kalendára z **vety v úvode** („Svátek má Kristián.“), aj keď je bez mena (sviatok); bez
    vety z **prvého úseku, ktorý nejaké meno má** – ďalšie odrážky pod „Česko“ sú doplnkové mená (4. listopad: Karel;
    Jesika, Mojžíš …). SK (zoznam alebo odrážka „Slovensko: …“) a sviatky zo všetkých úsekov."""
    mena, sviatky = [], []
    uvod = krajina == "CZ" and any(k == krajina and d == "uvod" for k, d, _ in useky)
    for i, (k, druh, obsah) in enumerate(useky):
        if k != krajina:
            continue
        if druh == "uvod":
            m, s = polozky_useku(obsah, "mena")
            mena = m if krajina == "CZ" else bez_opakovania(mena + m)
            sviatky += s
            continue
        if rozbalene is not None and rozbalene[i] is not None:
            obsah = rozbalene[i]
        if "{|" in obsah:
            # šablóna rozbalená na tabuľku (napr. počasie Klementina v sekcii Svátky, 5. srpen) – nie mená
            continue
        m, s = polozky_useku(obsah, druh)
        if krajina != "CZ" or not (mena or uvod):
            mena += m
        sviatky += s
    return bez_opakovania(mena), bez_opakovania([s for s in sviatky if s not in mena])


def mena_v_odkazoch(obsah):
    """Mená z odkazov [[…]] úseku: „[[Vavřinec (jméno)|Vavřinec]]“ → Vavřinec, „[[Xenie (jméno)]]“ → Xenie."""
    out = []
    for ciel, popis in re.findall(r"\[\[([^\]|]*)(?:\|([^\]]*))?\]\]", bez_poznamok(obsah)):
        t = re.sub(r"\s*\([^()]*\)", "", popis or ciel).strip()
        if JEDNO_MENO.match(t):
            out.append(t)
    return out


def mena_z_vety(obsah):
    """Mená občianskeho kalendára z vety v úvode („Svátek má …“) – bez častí o iných kalendároch („v církevním
    kalendáři Germanikus“, „podle katolického kalendáře …“, „dle pravoslavného …“) a bez doplnkov „též Uršula“;
    „podle občanského kalendáře Denis a Denisa“ → Denis, Denisa."""
    t = re.sub(r"\([^()]*\)?", "", odstran_znacky(obsah))
    mena = []
    for cast in re.split(r"\s*[,;]\s*", t):
        cast = cast.strip(" .")
        if re.match(r"(?:též|také)\b", cast, re.I):
            continue
        if re.search(r"kalendář|\b(?:podle|dle)\b", cast, re.I):
            if not re.search(r"občansk", cast, re.I):
                continue
            cast = re.sub(r"^.*?kalendář\w*\s+", "", cast, flags=re.I)
        mena += polozky_useku(cast, "mena")[0]
    return bez_opakovania(mena)


def den_cz(useky, den, rozbalene=None):
    """Deň českého občianskeho kalendára z úsekov článku: (mená, sviatky).

    Mená: **veta v úvode** („Svátek má …“, všetky výskyty, pozri `mena_z_vety`); bez nej v dni bez mena
    (`DNI_BEZ_MENA_CZ`) nič, inak **prvá odrážka pod Česko, ktorá má meno** – z nej mená s odkazom (meno kalendára
    má odkaz na článok, varianty sú obyčajný text: „[[Vavřinec (jméno)|Vavřinec]], Lars, Laurenc …“), bez odkazu
    všetky („Baltazar, Kašpar, Melichar“). Sviatky: len `SVIATKY_CZ` (zákon), nie z článku."""
    sviatky = list(SVIATKY_CZ.get(den, []))
    uvod = bez_opakovania([x for k, druh, o in useky if k == "CZ" and druh == "uvod" for x in mena_z_vety(o)])
    if uvod:
        return uvod, sviatky
    if den in DNI_BEZ_MENA_CZ:
        return [], sviatky
    for i, (k, druh, obsah) in enumerate(useky):
        if k != "CZ" or druh in ("uvod", "sviatok"):
            continue
        if rozbalene is not None and rozbalene[i] is not None:
            obsah = rozbalene[i]
        if "{|" in obsah:
            continue
        mena = bez_opakovania(polozky_useku(obsah, druh)[0])
        if mena:
            odkazy = mena_v_odkazoch(obsah)
            return [x for x in mena if x in odkazy] or mena, sviatky
    return [], sviatky


def nazov_dna(wiki, m, d):
    return f"{d}. {MESIACE[wiki][m - 1]}"


def vypis_ukazku(meno, text, najviac=40):
    """Do záznamu behu (stderr): nadpisy a riadky okolo slov o menách a sviatkoch – na úpravu rozboru."""
    riadky = text.splitlines()
    vyber = set()
    for i, r in enumerate(riadky):
        if r.startswith("=="):
            vyber.add(i)
            if SEKCIA.search(r):
                vyber.update(range(i, min(len(riadky), i + 25)))
        elif re.search(r"menin|meniny|sviat|sv[áa]tek|jmenin", r, re.I):
            vyber.update(range(max(0, i - 1), min(len(riadky), i + 3)))
    pocty, nadpis = {}, None
    for r in riadky:
        if r.startswith("=="):
            nadpis = r.strip("= ")
        elif r.startswith("#") and nadpis:
            pocty[nadpis] = pocty.get(nadpis, 0) + 1
    if pocty:
        print("--- riadky „#“ pod nadpismi: " + ", ".join(f"{k} {v}" for k, v in pocty.items()), file=sys.stderr)
    print(f"--- ukážka {meno} ({len(riadky)} riadkov)", file=sys.stderr)
    for i in sorted(vyber)[:najviac]:
        print(f"{i:5} {riadky[i][:160]}", file=sys.stderr)


def kalendar_z_clankov_dni(wiki):
    """Z článkov dní wiki: ({krajina: {(m, d): (mená, sviatky)}}, {(m, d): úseky}, popis zdroja, najvyššia revízia)."""
    nazvy = {nazov_dna(wiki, m, d): (m, d) for m, d in VSETKY_DNI}
    st = stranky(wiki, list(nazvy))
    print(f"{wiki}.wikipedia: článkov dní {len(st)} z 366", file=sys.stderr)
    vysledok = {"CZ": {}, "SK": {}}
    surove = {}
    najvyssia = 0
    for nazov, (m, d) in nazvy.items():
        if nazov not in st:
            continue
        text, revizia, titul = st[nazov]
        najvyssia = max(najvyssia, revizia)
        useky = useky_mien(text, wiki)
        surove[(m, d)] = useky
        sablony = [i for i, (_, _, o) in enumerate(useky) if "{{" in o]
        rozbalene = None
        if sablony:
            try:
                r = rozbal_sablony(wiki, titul, [useky[i][2] for i in sablony])
                rozbalene = [None] * len(useky)
                for i, x in zip(sablony, r):
                    rozbalene[i] = x
            except Chyba as e:
                print(f"{wiki} {nazov}: šablóny sa nerozbalili ({e})", file=sys.stderr)
        for k in ("CZ", "SK"):
            mena, sviatky = den_cz(useky, (m, d), rozbalene) if k == "CZ" else den_z_usekov(useky, k, rozbalene)
            if mena or sviatky:
                vysledok[k][(m, d)] = (mena, sviatky)
    # A16 (4. 12. 2026): ukážka riadkov s menami z dvoch dní do záznamu behu – pri neúspechu treba vidieť zápis wiki
    if len(vysledok["CZ" if wiki == "cs" else "SK"]) < 366:
        for m, d in ((3, 15), (8, 5), (9, 13), (11, 4)):
            nazov = nazov_dna(wiki, m, d)
            if nazov in st:
                vypis_ukazku(f"{wiki}:{nazov}", st[nazov][0])
    prvy, posledny = nazov_dna(wiki, 1, 1), nazov_dna(wiki, 12, 31)
    popis = f"{wiki}.wikipedia.org – články dní roka „{prvy}“ … „{posledny}“"
    return vysledok, surove, popis, najvyssia


def mesiac_v(text):
    t = odstran_znacky(text).lower()
    for zoznam in list(MESIACE.values()) + list(MESIACE_2.values()):
        for i, n in enumerate(zoznam):
            if re.search(r"(?<!\w)" + re.escape(n.lower()) + r"(?!\w)", t):
                return i + 1
    return None


def rozober_zoznam(wikitext):
    """Zoznamová stránka (záloha): mesiac z nadpisu alebo z riadku, riadky „1. – Karina“, „| 1 || Karina“,
    „* 1. ledna: Karina“ aj tabuľka s dňom a menami v dvoch bunkách pod sebou. → {(m, d): (mená, sviatky)}."""
    # dlhšie tvary najprv („února“ pred „únor“)
    tvary = sorted({n for z in list(MESIACE.values()) + list(MESIACE_2.values()) for n in z}, key=len, reverse=True)
    mesiace_vzor = "|".join(re.escape(n) for n in tvary)
    riadok_dna = re.compile(r"^(\d{1,2})\.?\s*(?:(\d{1,2})\.|(" + mesiace_vzor + r"))?\s*(?:\|\||[–—:\-|])?\s*(.*)$",
                            re.I)
    vysledok = {}
    mesiac, cakajuci = None, None
    for r in bez_poznamok(wikitext).split("\n"):
        h = NADPIS.match(r.strip())
        if h:
            mesiac = mesiac_v(h.group(2)) or mesiac
            cakajuci = None
            continue
        if r.startswith("|-") or r.startswith("{|") or r.startswith("|}"):
            continue
        t = r.lstrip("*#:|! ").strip()
        z = riadok_dna.match(odstran_znacky(t)) if t else None
        if z:
            d = int(z.group(1))
            m = int(z.group(2)) if z.group(2) else (mesiac_v(z.group(3)) if z.group(3) else mesiac)
            obsah = z.group(4).strip()
            if m and 1 <= m <= 12 and 1 <= d <= DNI_V_MESIACI[m - 1]:
                if obsah:
                    mena, sviatky = polozky_useku(obsah.replace("||", ","), None)
                    stare = vysledok.get((m, d), ([], []))
                    vysledok[(m, d)] = (bez_opakovania(stare[0] + mena), bez_opakovania(stare[1] + sviatky))
                    cakajuci = None
                else:
                    cakajuci = (m, d)
                continue
        if cakajuci and r.startswith("|") and t:
            mena, sviatky = polozky_useku(t.replace("||", ","), None)
            stare = vysledok.get(cakajuci, ([], []))
            vysledok[cakajuci] = (bez_opakovania(stare[0] + mena), bez_opakovania(stare[1] + sviatky))
            cakajuci = None
    return vysledok


# ---------------------------------------------------------------- Wikidata (porovnanie)

DOTAZ_WD = """
SELECT ?polozka ?krajina ?denLabel ?menoMul ?menoCs ?menoSk ?menoEn WHERE {
  VALUES ?krajina { wd:Q213 wd:Q214 }
  ?polozka p:P1750 ?vyrok .
  ?vyrok ps:P1750 ?den ; ?kvalifikator ?krajina .
  ?den rdfs:label ?denLabel . FILTER(LANG(?denLabel) = "en")
  OPTIONAL { ?polozka rdfs:label ?menoMul . FILTER(LANG(?menoMul) = "mul") }
  OPTIONAL { ?polozka rdfs:label ?menoCs . FILTER(LANG(?menoCs) = "cs") }
  OPTIONAL { ?polozka rdfs:label ?menoSk . FILTER(LANG(?menoSk) = "sk") }
  OPTIONAL { ?polozka rdfs:label ?menoEn . FILTER(LANG(?menoEn) = "en") }
}
"""
DOTAZ_WD_KVALIFIKATORY = """
SELECT ?kvalifikator (COUNT(*) AS ?pocet) WHERE {
  ?polozka p:P1750 ?vyrok . ?vyrok ?kvalifikator ?x .
  FILTER(STRSTARTS(STR(?kvalifikator), "http://www.wikidata.org/prop/qualifier/P"))
} GROUP BY ?kvalifikator ORDER BY DESC(?pocet) LIMIT 12
"""
DOTAZ_WD_POCET = "SELECT (COUNT(*) AS ?pocet) WHERE { ?polozka p:P1750 ?vyrok . }"


def sparql(dotaz):
    return ziadost(SPARQL, {"query": dotaz, "format": "json"}, prijmi="application/sparql-results+json")[
        "results"]["bindings"]


def den_z_popisu(popis):
    """„November 30“ alebo „30 November“ → (11, 30)."""
    for i, n in enumerate(MESIACE["en"]):
        z = re.fullmatch(rf"\s*(?:{n}\s+(\d{{1,2}})|(\d{{1,2}})\s+{n})\s*", popis)
        if z:
            d = int(z.group(1) or z.group(2))
            if 1 <= d <= DNI_V_MESIACI[i]:
                return i + 1, d
    return None


def kalendar_z_wikidata(diagnostika):
    """{krajina: {(m, d): [mená]}} z P1750 s kvalifikátorom krajiny."""
    try:
        diagnostika.append(f"Wikidata: výrokov P1750 spolu {sparql(DOTAZ_WD_POCET)[0]['pocet']['value']}")
        kv = sparql(DOTAZ_WD_KVALIFIKATORY)
        diagnostika.append("Wikidata: najčastejšie kvalifikátory P1750: " + ", ".join(
            f"{b['kvalifikator']['value'].rsplit('/', 1)[-1]} ({b['pocet']['value']})" for b in kv))
        riadky = sparql(DOTAZ_WD)
    except Chyba as e:
        diagnostika.append(f"Wikidata: dotaz zlyhal ({e}) – porovnanie s Wikidata chýba")
        return None
    out = {"CZ": {}, "SK": {}}
    zle_dni = set()
    for b in riadky:
        k = "CZ" if b["krajina"]["value"].endswith("/Q213") else "SK"
        den = den_z_popisu(b["denLabel"]["value"])
        if not den:
            zle_dni.add(b["denLabel"]["value"])
            continue
        poradie = ("menoMul", "menoCs", "menoSk", "menoEn") if k == "CZ" else ("menoMul", "menoSk", "menoCs", "menoEn")
        meno = next((b[p]["value"] for p in poradie if p in b), None)
        if meno:
            out[k].setdefault(den, [])
            if meno not in out[k][den]:
                out[k][den].append(meno)
    for k in out:
        diagnostika.append(f"Wikidata {k}: {sum(len(v) for v in out[k].values())} mien v {len(out[k])} dňoch")
    if zle_dni:
        diagnostika.append(f"Wikidata: neznámy tvar dňa: {', '.join(sorted(zle_dni)[:10])}")
    return out


# ---------------------------------------------------------------- kontroly, porovnanie, zápis


def over(kal):
    """Kontrola ako v Ruste (lokalizacia::meniny::over_kalendar): (chyby, upozornenia)."""
    chyby, upozornenia = [], []
    chybaju = [f"{m:02}-{d:02}" for m, d in VSETKY_DNI if not any(kal.get((m, d), ([], [])))]
    if chybaju:
        chyby.append(f"chýbajúce dni ({len(chybaju)} z 366, bez mena aj sviatku): {', '.join(chybaju)}")
    kde = {}
    for (m, d), (mena, sviatky) in sorted(kal.items()):
        polozky = mena + ["!" + s for s in sviatky]
        if len(set(polozky)) != len(polozky):
            chyby.append(f"{m:02}-{d:02}: položka dvakrát")
        for x in polozky:
            if "|" in x or "\t" in x:
                chyby.append(f"{m:02}-{d:02}: „{x}“ obsahuje | alebo tabulátor")
        for meno in mena:
            kde.setdefault(meno, []).append(f"{m:02}-{d:02}")
    for meno, dni in sorted(kde.items()):
        if len(dni) > 1:
            upozornenia.append(f"meno „{meno}“ je vo viacerých dňoch: {', '.join(dni)}")
    return chyby, upozornenia


def norm(meno):
    return unicodedata.normalize("NFC", meno).casefold()


def porovnaj(prvy, druhy, meno_druheho):
    """Rozdiely mien po dňoch (len výpis): riadky Markdownu."""
    rovnako, rozdiely, len_druhy_dni = 0, [], 0
    for m, d in VSETKY_DNI:
        a = {norm(x) for x in prvy.get((m, d), ([], []))[0]}
        b_povodne = druhy.get((m, d), [])
        if isinstance(b_povodne, tuple):
            b_povodne = b_povodne[0]
        b = {norm(x) for x in b_povodne}
        if not b:
            continue
        len_druhy_dni += 1
        if a == b:
            rovnako += 1
            continue
        len_a = [x for x in prvy.get((m, d), ([], []))[0] if norm(x) not in b]
        len_b = [x for x in b_povodne if norm(x) not in a]
        rozdiely.append(f"- {m:02}-{d:02}: len v kalendári: {', '.join(len_a) or '–'} · len v zdroji "
                        f"„{meno_druheho}“: {', '.join(len_b) or '–'}")
    hlava = [f"- dní s menami v zdroji „{meno_druheho}“: {len_druhy_dni}; rovnaké mená: {rovnako}; "
             f"rozdielne: {len(rozdiely)}"]
    return hlava, rozdiely


def zapis_tsv(cesta, krajina, kal, zdroj, revizia):
    nazov = {"CZ": "Česko (občiansky kalendár; oficiálny kalendár od roku 1989 nie je)", "SK": "Slovensko"}[krajina]
    mien = sum(len(v[0]) for v in kal.values())
    with open(cesta, "w", encoding="utf-8") as f:
        f.write(f"# Kalendár mien – {nazov} – balík lokalizacia (A16, R9)\n")
        f.write(f"# Zdroj: {zdroj}; stiahnuté {datetime.date.today().isoformat()}"
                + (f", najnovšia revízia {revizia}" if revizia else "") + "\n")
        f.write(f"# Licencia: {LICENCIA} – autori: história stránok na Wikipédii; vytvoril nastroje/meniny.py\n")
        f.write(f"# dní: {len(kal)}, mien: {mien}; tvar: MM-DD<TAB>položka|položka… (položka = meno, alebo !sviatok)\n")
        for (m, d), (mena, sviatky) in sorted(kal.items()):
            polozky = mena + ["!" + s for s in sviatky]
            if polozky:
                f.write(f"{m:02}-{d:02}\t{'|'.join(polozky)}\n")


def popis_dna(kal, m, d):
    mena, sviatky = kal.get((m, d), ([], []))
    return f"{m:02}-{d:02}: {', '.join(mena) or '–'}" + (f" · sviatky: {'; '.join(sviatky)}" if sviatky else "")


# Sviatky Slovenska s pevným dátumom – zákon č. 241/1993 Z. z. o štátnych sviatkoch, dňoch pracovného pokoja a pamätných
# dňoch, § 1 a § 2 (mená sviatkov podľa zákona; overiť s textom na slov-lex.sk [H]). Pohyblivé (Veľká noc) nie sú.
SVIATKY_SK = {
    (1, 1): "Deň vzniku Slovenskej republiky", (1, 6): "Zjavenie Pána (Traja králi)", (5, 1): "Sviatok práce",
    (5, 8): "Deň víťazstva nad fašizmom", (7, 5): "Sviatok svätého Cyrila a svätého Metoda",
    (8, 29): "Výročie Slovenského národného povstania", (9, 1): "Deň Ústavy Slovenskej republiky",
    (9, 15): "Sedembolestná Panna Mária", (11, 1): "Sviatok všetkých svätých",
    (11, 17): "Deň boja za slobodu a demokraciu", (12, 24): "Štedrý deň", (12, 25): "Prvý sviatok vianočný",
    (12, 26): "Druhý sviatok vianočný",
    # nie zo zákona: v slovenskom kalendári deň bez mena (riadok „# -“ zoznamu, beh 4. 12.) – cirkevný sviatok
    (11, 2): "Pamiatka zosnulých",
}
# Sviatky Česka s pevným dátumom – zákon č. 245/2000 Sb. o státních svátcích, o ostatních svátcích, o významných dnech
# a o dnech pracovního klidu, § 1 (štátne sviatky) a § 2 (ostatné sviatky); mená podľa zákona – overiť s textom zákona
# na zakonyprolidi.cz [H]. Pohyblivé (Velký pátek, Velikonoční pondělí) nie sú. Sviatky z článkov dní sa pre CZ
# nepoužívajú (šum: „Socialistický kalendář …“, „Den matek“ každý deň, „[chybí zdroj]“ – beh 4. 12. 2026).
SVIATKY_CZ = {
    (1, 1): ["Den obnovy samostatného českého státu", "Nový rok"], (5, 1): ["Svátek práce"],
    (5, 8): ["Den vítězství"], (7, 5): ["Den slovanských věrozvěstů Cyrila a Metoděje"],
    (7, 6): ["Den upálení mistra Jana Husa"], (9, 28): ["Den české státnosti"],
    (10, 28): ["Den vzniku samostatného československého státu"],
    (11, 17): ["Den boje za svobodu a demokracii a Mezinárodní den studentstva"], (12, 24): ["Štědrý den"],
    (12, 25): ["1. svátek vánoční"], (12, 26): ["2. svátek vánoční"],
    # nie zo zákona: v občianskom kalendári deň bez mena (ako „Pamiatka zosnulých“ v SVIATKY_SK)
    (11, 2): ["Památka zesnulých"],
}
# Dni bez mena v českom občianskom kalendári (sviatok namiesto mena): mená z odrážok článku dňa sú tu doplnkové
# (1. 1. Mečislav, 25. 12. Anastazja …) – meno dá len veta v úvode („Svátek má …“), ak ju článok má.
DNI_BEZ_MENA_CZ = {(1, 1), (5, 1), (5, 8), (7, 6), (10, 28), (11, 2), (12, 25)}
TUCNE = re.compile(r"'''(.+?)'''")


def rozober_cislovany_zoznam(wikitext):
    """Zoznam „Meniny na Slovensku“: pod nadpisom mesiaca (úroveň 3) riadok „# …“ za každý deň po poradí; oficiálne
    mená sú tučné, ostatné sú doplnkové a vynechajú sa; „# -“ = deň bez mena. Sviatky z `SVIATKY_SK`."""
    vysledok, mesiac, den = {}, None, 0
    for r in bez_poznamok(wikitext).split("\n"):
        h = NADPIS.match(r.strip())
        if h:
            mesiac, den = (mesiac_v(h.group(2)) if len(h.group(1)) >= 3 else None), 0
            continue
        if not mesiac or not r.startswith("#") or r.startswith(("##", "#:", "#*")):
            continue
        den += 1
        if den > DNI_V_MESIACI[mesiac - 1]:
            continue
        mena = [odstran_znacky(t).strip() for t in TUCNE.findall(r)]
        mena = bez_opakovania([m for x in mena for m in re.split(r"\s*,\s*", x) if m])
        sviatok = SVIATKY_SK.get((mesiac, den))
        vysledok[(mesiac, den)] = (mena, [sviatok] if sviatok else [])
    return vysledok


def zaloha(krajina, volba, diagnostika):
    """Zoznamová stránka namiesto článkov dní: zvolená (--cz-stranka wiki:Názov) alebo známe názvy."""
    kandidati = []
    if volba:
        wiki, _, nazov = volba.partition(":")
        kandidati.append((wiki, nazov))
    elif krajina == "CZ":
        kandidati += [("cs", "Seznam jmenin v Česku"), ("cs", "Jmeniny v Česku"), ("cs", "Kalendář jmen"),
                      ("en", "Name days in the Czech Republic")]
    else:
        kandidati += [("sk", "Zoznam menín na Slovensku"), ("sk", "Meniny na Slovensku"), ("sk", "Menný kalendár"),
                      ("en", "Name days in Slovakia")]
    for wiki, nazov in kandidati:
        if wiki not in API:
            diagnostika.append(f"{krajina}: neznáma wiki „{wiki}“ (cs, sk, en)")
            continue
        try:
            st = stranky(wiki, [nazov])
        except Chyba as e:
            diagnostika.append(f"{krajina}: {wiki}:{nazov} – {e}")
            continue
        if nazov not in st:
            diagnostika.append(f"{krajina}: stránka {wiki}:{nazov} neexistuje")
            continue
        text, revizia, titul = st[nazov]
        kal = rozober_zoznam(text)
        if len(kal) < 360:
            kal = max(kal, rozober_cislovany_zoznam(text), key=len)
        diagnostika.append(f"{krajina}: zoznam {wiki}:{titul} – rozpoznaných dní {len(kal)}")
        if len(kal) < 360:
            vypis_ukazku(f"{wiki}:{titul}", text, najviac=60)
        if len(kal) >= 360:
            return kal, f"{wiki}.wikipedia.org – stránka „{titul}“", revizia
    for wiki, dotaz in ([("cs", "jmeniny kalendář"), ("en", "name days Czech")] if krajina == "CZ"
                        else [("sk", "meniny kalendár"), ("en", "name days Slovakia")]):
        try:
            diagnostika.append(f"{krajina}: hľadanie „{dotaz}“ na {wiki}: " + "; ".join(hladaj(wiki, dotaz)))
        except Chyba as e:
            diagnostika.append(f"{krajina}: hľadanie zlyhalo ({e})")
    return None, None, None


def hlavny(argv):
    vystup, volby, bez_wd = None, {"CZ": None, "SK": None}, False
    i = 0
    while i < len(argv):
        a = argv[i]
        if a in ("--cz-stranka", "--sk-stranka") and i + 1 < len(argv):
            volby["CZ" if a.startswith("--cz") else "SK"] = argv[i + 1]
            i += 2
            continue
        if a == "--bez-wikidata":
            bez_wd = True
        elif a.startswith("-") or vystup:
            raise SystemExit(__doc__)
        else:
            vystup = Path(a)
        i += 1
    if not vystup:
        raise SystemExit(__doc__)
    vystup.mkdir(parents=True, exist_ok=True)
    diagnostika, kalendare, zdroje, surove = [], {}, {}, {}
    # články dní: CZ z cs, SK zo sk; krížovo SK z cs a CZ zo sk
    z_clankov = {}
    for wiki in ("cs", "sk"):
        if volby[VLASTNA[wiki]]:
            continue
        try:
            z_clankov[wiki] = kalendar_z_clankov_dni(wiki)
        except Chyba as e:
            diagnostika.append(f"{wiki}.wikipedia: články dní sa nestiahli ({e})")
    for k, wiki in (("CZ", "cs"), ("SK", "sk")):
        if wiki in z_clankov:
            kal, sur, popis, rev = z_clankov[wiki]
            surove[k] = sur
            diagnostika.append(f"{k}: z článkov dní {len(kal[k])} dní")
            if len(kal[k]) >= 360:
                kalendare[k] = kal[k]
                sekcia = ("veta „Svátek má …“ v úvode, inak sekcia Svátky (Česko); sviatky nie z Wikipédie, ale zákon "
                          "č. 245/2000 Sb." if k == "CZ" else "sekcia Sviatky / Meniny (Slovensko)")
                zdroje[k] = (f"{popis}, {sekcia}", rev)
                continue
        kal, popis, rev = zaloha(k, volby[k], diagnostika)
        if kal:
            kalendare[k], zdroje[k] = kal, (popis, rev)
    wd = None if bez_wd else kalendar_z_wikidata(diagnostika)

    navratovy_kod = 0
    suhrn = [f"## Kalendáre mien CZ a SK (A16) – nastroje/meniny.py, {datetime.date.today().isoformat()}", ""]
    porovnanie = ["# Porovnanie kalendárov mien (A16) – rozdiely sa len vypisujú, nič sa neopravuje", ""]
    for k in ("CZ", "SK"):
        suhrn.append(f"### {k}")
        if k not in kalendare:
            suhrn.append(f"- **CHYBA: zdroj nedal použiteľný kalendár (aspoň 360 dní) – súbor sa nezapísal**")
            navratovy_kod = 1
            continue
        kal = kalendare[k]
        zdroj, rev = zdroje[k]
        subor = vystup / f"meniny-{k.lower()}.tsv"
        zapis_tsv(subor, k, kal, zdroj, rev)
        chyby, upozornenia = over(kal)
        suhrn.append(f"- zdroj: {zdroj}; licencia CC BY-SA 4.0")
        suhrn.append(f"- dní: {len(kal)} z 366, mien: {sum(len(v[0]) for v in kal.values())}, "
                     f"dní so sviatkom: {sum(1 for v in kal.values() if v[1])}")
        suhrn.append("- KONTROLA: " + ("v poriadku (366 dní, každý deň meno alebo sviatok, nič dvakrát v dni)"
                                        if not chyby else "**CHYBA** – " + " · ".join(chyby)))
        for u in upozornenia:
            suhrn.append(f"- upozornenie: {u}")
        suhrn.append("- vzorka (posúdi A):")
        suhrn += [f"  - {popis_dna(kal, m, d)}" for m, d in VZORKA]
        # porovnania
        porovnanie.append(f"## {k}: {zdroj}")
        druhe = []
        if wd is not None:
            druhe.append(("Wikidata P1750", wd[k]))
        krizovy = {"CZ": "sk", "SK": "cs"}[k]
        if krizovy in z_clankov and any(v[0] for v in z_clankov[krizovy][0][k].values()):
            druhe.append((f"články dní {krizovy}.wikipedia", z_clankov[krizovy][0][k]))
        for meno, data in druhe:
            hlava, rozdiely = porovnaj(kal, data, meno)
            suhrn.append(f"- porovnanie so zdrojom „{meno}“: " + hlava[0].removeprefix("- "))
            porovnanie += [f"### {k} × {meno}"] + hlava + rozdiely + [""]
        bez_mena = [(m, d) for m, d in VSETKY_DNI if not kal.get((m, d), ([], []))[0]]
        porovnanie.append(f"### {k}: dni bez mena ({len(bez_mena)}) – rozbor článku dňa")
        for m, d in bez_mena:
            porovnanie.append(f"- {popis_dna(kal, m, d)}")
            for kr, druh, obsah in surove.get(k, {}).get((m, d), [])[:6]:
                porovnanie.append(f"  - úsek {kr}/{druh or '?'}: `{obsah[:200]}`")
        porovnanie.append("")
    suhrn.append("### Diagnostika")
    suhrn += [f"- {x}" for x in diagnostika]
    (vystup / "porovnanie-meniny.md").write_text("\n".join(porovnanie) + "\n", encoding="utf-8")
    suhrn.append(f"- úplné porovnanie a rozbor dní bez mena: porovnanie-meniny.md "
                 f"({len(porovnanie)} riadkov)")
    print("\n".join(suhrn))
    return navratovy_kod


# ---------------------------------------------------------------- skúšky bez siete


def skusky():
    chyby = []

    def rovne(a, b, co):
        if a != b:
            chyby.append(f"{co}: {a!r} ≠ {b!r}")

    # 1. cs: podnadpis Česko, odrážka Slovensko v sekcii Svět, šablóna a sviatok
    cs = """'''30. listopad''' je 334. den roku.
== Události ==
* [[1999]] – Slovensko: niečo
== Svátky ==
=== Česko ===
* [[Ondřej]]
* [[Den boje za svobodu a demokracii]] <ref>zdroj</ref>
=== Svět ===
* {{Vlajka a název|Slovensko}}: [[Ondrej]], [[Andrej (meno)|Andrej]]
* [[Barbados]]: Den nezávislosti
== Externí odkazy ==
* Česko: nič
"""
    u = useky_mien(cs, "cs")
    rovne(den_z_usekov(u, "CZ"), (["Ondřej"], ["Den boje za svobodu a demokracii"]), "cs podnadpis")
    rovne(den_z_usekov(u, "SK"), (["Ondrej", "Andrej"], []), "cs odrážka SK")
    # 2. sk: sekcia Sviatky s odrážkou krajiny a hlbšími odrážkami, návestie Meniny, dvojica „Adam a Eva“
    sk = """'''24. december''' je 358. deň roka.
== Sviatky ==
* Slovensko:
** Meniny: [[Adam]] a [[Eva]]
** Štátny sviatok: [[Štedrý deň]]
* Česko: [[Adam a Eva]]
* Svet: Vianoce
"""
    u = useky_mien(sk, "sk")
    rovne(den_z_usekov(u, "SK"), (["Adam", "Eva"], ["Štedrý deň"]), "sk hlbšie odrážky")
    rovne(den_z_usekov(u, "CZ"), (["Adam", "Eva"], []), "sk dvojica")
    # 3. veta v úvode a sekcia Meniny bez krajiny
    rovne(den_z_usekov(useky_mien("'''1. leden''' je den. Svátek má [[Karina]].\n== Události ==\n", "cs"), "CZ"),
          (["Karina"], []), "cs veta Svátek má")
    rovne(den_z_usekov(useky_mien("Text.\n== Meniny ==\n* [[Rút]]/[[Matylda]]\n", "sk"), "SK"),
          (["Rút", "Matylda"], []), "sk sekcia Meniny")
    # 3b. pomlčka namiesto dvojbodky, návestie Meniny bez krajiny, veta „Meniny na Slovensku má“, tabuľka v sekcii
    rovne(den_z_usekov(useky_mien("== Sviatky ==\n* [[Slovensko]] – [[Ondrej]], [[Andrej]]\n", "sk"), "SK"),
          (["Ondrej", "Andrej"], []), "sk pomlčka")
    rovne(den_z_usekov(useky_mien("== Sviatky ==\n* Meniny: [[Ondrej]]\n{| class=\"wikitable\"\n|-\n|}\n", "sk"),
                       "SK"), (["Ondrej"], []), "sk Meniny bez krajiny")
    rovne(den_z_usekov(useky_mien("Text. Meniny na Slovensku má [[Ondrej]], [[Andrej]].\n== Udalosti ==\n", "sk"),
                       "SK"), (["Ondrej", "Andrej"], []), "sk veta")
    rovne(den_z_usekov(useky_mien("== Svátky ==\n* Jmeniny: Ondřej\n* Barbados – Den nezávislosti\n", "cs"), "CZ"),
          (["Ondřej"], []), "cs Jmeniny bez krajiny")
    # 3c. parametre šablón: infobox mimo sekcie a šablóna sviatkov v sekcii
    u = useky_mien("{{Infobox den\n| jmeniny = [[Ondřej]]\n| meniny_sk = Ondrej, Andrej\n}}\n== Svátky ==\n"
                   "{{Svátky\n| slovensko = Ondrej\n| svět = Den nezávislosti\n}}\n", "cs")
    rovne(den_z_usekov(u, "CZ"), (["Ondřej"], []), "cs infobox jmeniny")
    rovne(den_z_usekov(u, "SK"), (["Ondrej", "Andrej"], []), "cs infobox meniny_sk a šablóna sviatkov")
    # 3d. definičný zoznam a tučný pseudonadpis, bunka tabuľky
    rovne(den_z_usekov(useky_mien("== Svátky ==\n; Česko\n: [[Ondřej]]\n; Svět\n: Den nezávislosti\n", "cs"),
                       "CZ"), (["Ondřej"], []), "cs definičný zoznam")
    rovne(den_z_usekov(useky_mien("== Sviatky ==\n'''Slovensko'''\n* Ondrej\n| Andrej\n'''Svet'''\n* Deň\n", "sk"),
                       "SK"), (["Ondrej", "Andrej"], []), "sk tučný pseudonadpis a bunka")
    # 4. deň bez mena (len sviatok), jedno slovo, ktoré nie je meno, poznámka v zátvorke
    rovne(den_z_usekov(useky_mien("== Svátky ==\n=== Česko ===\n* [[Nový rok]]\n* Hromnice\n* Nela (jméno)\n",
                                  "cs"), "CZ"), (["Nela"], ["Nový rok", "Hromnice"]), "cs sviatky")
    # 5. zoznamová stránka (záloha): mesiac z nadpisu, tabuľka aj bunky pod sebou
    zoznam = """== Leden ==
{| class="wikitable"
|-
| 1. || ''Nový rok''
|-
| 2. || [[Karina]]
|-
| 3.
| [[Radmila]]
|}
== Únor ==
* 29. – [[Horymír]]
* 14. února: [[Valentýn]]
"""
    z = rozober_zoznam(zoznam)
    rovne(z.get((1, 1)), ([], ["Nový rok"]), "zoznam sviatok")
    rovne(z.get((1, 2)), (["Karina"], []), "zoznam tabuľka")
    rovne(z.get((1, 3)), (["Radmila"], []), "zoznam bunky pod sebou")
    rovne(z.get((2, 29)), (["Horymír"], []), "zoznam odrážka")
    rovne(z.get((2, 14)), (["Valentýn"], []), "zoznam mesiac v riadku")
    # 5b. sekcia Svátky len so šablónou, podnadpis Česko až pod Externí odkazy (13. září); tabuľka zo šablóny
    u = useky_mien("== Svátky ==\n{{Klementinum|měsíc=9|den=13}}\n== Externí odkazy ==\n* {{Commonscat}}\n"
                   "=== Česko ===\n* [[Lubor]]\n", "cs")
    rovne(den_z_usekov(u, "CZ"), (["Lubor"], []), "cs Česko za Externí odkazy")
    u = useky_mien("== Svátky ==\n=== Česko ===\n* [[Kristián]]\n{{Klementinum|měsíc=8|den=5}}\n", "cs")
    rozb = [None if "{{" not in o else "{| class=\"wikitable\"\n! minimum\n|}" for _, _, o in u]
    rovne(den_z_usekov(u, "CZ", rozb), (["Kristián"], []), "cs šablóna s tabuľkou")
    u = useky_mien("== Narození ==\n=== Česko ===\n* [[1900]] – Pavel\n== Úmrtí ==\n=== Česko ===\n* x\n", "cs")
    rovne(den_z_usekov(u, "CZ"), ([], []), "cs bez sekcie Svátky nič")
    # 5c. číslovaný zoznam SK – tučné mená, „-“ = bez mena (sviatok zo zákona), 29. február
    z = rozober_cislovany_zoznam("== Slovenský menný kalendár ==\n=== Január ===\n# -\n"
                                 "# '''[[Alexandra]]''', '''[[Karina]]''', [[Ábel]]\n"
                                 "=== Február ===\n" + "# '''[[X]]'''\n" * 28 + "# -, [[Doplnok]]\n"
                                 "=== Máj ===\n# -, [[Amarila]]\n# '''[[Žigmund (prvé meno)|Žigmund]]'''\n")
    rovne(z.get((1, 1)), ([], ["Deň vzniku Slovenskej republiky"]), "sk zoznam 1. 1.")
    rovne(z.get((1, 2)), (["Alexandra", "Karina"], []), "sk zoznam tučné mená")
    rovne(z.get((2, 29)), ([], []), "sk zoznam 29. 2.")
    rovne(z.get((5, 1)), ([], ["Sviatok práce"]), "sk zoznam 1. 5.")
    rovne(z.get((5, 2)), (["Žigmund"], []), "sk zoznam odkaz s menovkou")
    # 5d. tučný pseudonadpis s dvojbodkou, „též“, doplnkové mená v ďalších odrážkach (4. listopad)
    u = useky_mien("== Svátky ==\n'''Česko:'''\n* [[Karel]], též [[Karla (jméno)|Karla]]\n* Jesika\n* Mojžíš\n\n"
                   "'''Katolický kalendář:'''\n* svatý [[Karel Boromejský]]\n'''Svět:'''\n* [[Itálie]]: Den sjednocení\n",
                   "cs")
    rovne(den_z_usekov(u, "CZ"), (["Karel", "Karla"], []), "cs tučné Česko: a doplnkové mená")
    # 5e. CZ: veta v úvode má prednosť pred odrážkami; veta so sviatkom = deň bez mena
    t = ("'''5. srpen''' je den. Svátek má [[Kristián]].\n== Svátky ==\n=== Česko ===\n* [[Mečislav]]\n* Ota\n")
    rovne(den_z_usekov(useky_mien(t, "cs"), "CZ"), (["Kristián"], []), "cs veta v úvode")
    t = ("'''1. leden''' je den. Svátek má [[Den obnovy samostatného českého státu]].\n== Svátky ==\n"
         "=== Česko ===\n* [[Mečislav]]\n")
    rovne(den_z_usekov(useky_mien(t, "cs"), "CZ"), ([], ["Den obnovy samostatného českého státu"]),
          "cs veta v úvode – sviatok bez mena")
    # 5f. den_cz (H16, 5. 12. 2026): veta „podle občanského kalendáře“, iné kalendáre a „též“ sa vynechajú, viac viet
    t = ("'''11. září''' je den. Svátek slaví podle občanského kalendáře [[Denis]] a [[Denisa]], podle katolického "
         "kalendáře svatý [[Emilián z Vercelli|Emilián]], dle pravoslavného svatí mučedníci [[Prótus a Hyacint]].\n"
         "== Svátky ==\n=== Česko ===\n* [[Denisa]], Denis, Dionýzie\n")
    rovne(den_cz(useky_mien(t, "cs"), (9, 11)), (["Denis", "Denisa"], []), "cs den_cz občiansky kalendár")
    t = ("Text. Svátek má [[Brigita]], v křesťanském kalendáři [[Hilarion z Gazy|Hilarion]]. Svátek slaví též "
         "[[Uršula]] (resp. [[Voršila]]), kterou nové české kalendáře už neuvádí.\n== Svátky ==\n")
    rovne(den_cz(useky_mien(t, "cs"), (10, 21)), (["Brigita"], []), "cs den_cz též a druhá veta")
    # bez vety: mená s odkazom z prvej odrážky s menom; bez odkazu všetky; sviatky len zo zákona
    t = "== Svátky ==\n=== Česko ===\n* [[Vavřinec (jméno)|Vavřinec]], Lars, Laurenc\n* [[Zuzana]]\n"
    rovne(den_cz(useky_mien(t, "cs"), (8, 10)), (["Vavřinec"], []), "cs den_cz meno s odkazom")
    t = "== Svátky ==\n=== Česko ===\n* [[Tři králové (svátek)|Tři králové]]\n* Baltazar, Kašpar, Melichar\n"
    rovne(den_cz(useky_mien(t, "cs"), (1, 6)), (["Baltazar", "Kašpar", "Melichar"], []), "cs den_cz bez odkazu")
    t = ("== Svátky ==\n=== Česko ===\n* [[Státní svátky Česka|Státní svátek]]: [[Den vítězství]]\n* [[Den matek]]\n"
         "* Ctibora, Tiburcius, [[Tibor]]{{Fakt/dne|20230502172250|}}\n")
    rovne(den_cz(useky_mien(t, "cs"), (5, 8)), ([], ["Den vítězství"]), "cs den_cz deň bez mena, sviatok zo zákona")
    t = ("== Svátky ==\n=== Česko ===\n* [[Státní svátky Česka|Státní svátek]]: [[Den boje za svobodu a demokracii "
         "a Mezinárodní den studentstva]]\n* [[Mahulena]]\n* Socialistický kalendář: Mezinárodní den studentstva\n")
    rovne(den_cz(useky_mien(t, "cs"), (11, 17)),
          (["Mahulena"], ["Den boje za svobodu a demokracii a Mezinárodní den studentstva"]), "cs den_cz sviatok a meno")
    rovne(den_cz(useky_mien("'''1. květen''' je den. V tento den je [[Svátek práce]].\n== Svátky ==\n=== Česko ===\n"
                            "* [[Jeremiáš]], [[Pamela (jméno)|Pamela]]\n", "cs"), (5, 1)), ([], ["Svátek práce"]),
          "cs den_cz 1. máj")
    rovne(mena_v_odkazoch("[[Xenie (jméno)]], [[Dana|Danuše]], [[Den vítězství]]"), ["Xenie", "Danuše"],
          "mená v odkazoch")
    rovne(len(SVIATKY_CZ), 12, "sviatky CZ – 11 dní zo zákona a Památka zesnulých")
    # 6. Wikidata – deň z anglického popisu
    rovne(den_z_popisu("November 30"), (11, 30), "wd deň 1")
    rovne(den_z_popisu("29 February"), (2, 29), "wd deň 2")
    rovne(den_z_popisu("February 30"), None, "wd zlý deň")
    # 7. kontrola a porovnanie
    kal = {(m, d): (["Meno"], []) for m, d in VSETKY_DNI}
    ch, up = over(kal)
    rovne(ch, [], "over úplný")
    rovne(len(up), 1, "over upozornenie pre opakované meno")
    del kal[(2, 29)]
    rovne(over(kal)[0][0].startswith("chýbajúce dni (1 z 366"), True, "over chýba 29. 2.")
    hlava, rozdiely = porovnaj({(11, 30): (["Ondřej"], [])}, {(11, 30): ["Ondřej", "Andrej"]}, "X")
    rovne(len(rozdiely), 1, "porovnanie rozdiel")
    rovne("len v zdroji „X“: Andrej" in rozdiely[0], True, "porovnanie text")
    # 8. zápis TSV v tvare lokalizacia/data
    import tempfile
    with tempfile.TemporaryDirectory() as d:
        cesta = Path(d) / "x.tsv"
        zapis_tsv(cesta, "CZ", {(1, 1): ([], ["Nový rok"]), (12, 24): (["Adam", "Eva"], ["Štědrý den"])},
                  "skúška", 0)
        riadky = [r for r in cesta.read_text(encoding="utf-8").splitlines() if not r.startswith("#")]
        rovne(riadky, ["01-01\t!Nový rok", "12-24\tAdam|Eva|!Štědrý den"], "zápis TSV")
    for c in chyby:
        print(f"CHYBA: {c}")
    print(f"skúšky meniny.py: {'v poriadku' if not chyby else f'{len(chyby)} chýb'}")
    return 1 if chyby else 0


if __name__ == "__main__":
    if sys.argv[1:] == ["--skusky"]:
        sys.exit(skusky())
    sys.exit(hlavny(sys.argv[1:]))
