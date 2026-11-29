#!/usr/bin/env python3
"""A14: miestny zoznam krajov a obcí Slovenska a Česka so súradnicami pre počasie na domovskej obrazovke TV.

Zdroj: Wikidata (licencia CC0 – voľné dielo), dotaz SPARQL: obce s kódom LAU 2 (P782, 12 znakov „SK…“, „CZ…“ –
okresy majú kratší kód), súradnicami (P625) a krajom (P131 → územie s kódom ISO 3166-2 „SK-xx“, resp. „CZ-xx“,
P300; Praha je obec aj kraj zároveň); bez zaniknutých (P576). Rovnaké meno v jednom kraji dostane okres v zátvorke.
Súradnice sa zaokrúhlia na 0,1° (~10 km) – presnejšie miesto sa nikam neposiela ani neukladá (súkromie,
rozhodnutie vlastníka 28. 11. 2026 10:43).

Výstup (UTF-8, TSV, zoradené podľa krajiny, kraja a obce): `krajina	kraj	obec	šírka	dĺžka`, na začiatku
hlavička s dátumom, zdrojom, licenciou a počtami. Spúšťa sa len v CI (prostredie vlákien nemá prístup na
Wikidata); súbor sa potom vloží do repozitára (sklenik/klic/data/obce-sk-cz.tsv) a do programu.

Použitie: python3 nastroje/obce_wikidata.py <výstup.tsv>
Len štandardná knižnica Pythonu.
"""

import datetime
import json
import sys
import time
import urllib.parse
import urllib.request

KONCOVY_BOD = "https://query.wikidata.org/sparql"
AGENT = "ORCHIDEA-obce/1.0 (https://github.com/tarzanislav/orchidea; nastroje/obce_wikidata.py)"

# kraje krajiny: položky s kódom ISO 3166-2 na úrovni kraja – číselné (SK-xx, CZ-20) aj písmenové (CZ-ST); Wikidata
# má pre Česko oba tvary
DOTAZ_KRAJE = """
SELECT ?kraj ?iso ?nazovKraja WHERE {
  ?kraj wdt:P300 ?iso .
  FILTER(REGEX(?iso, "^%(K)s-([0-9]{2}|[A-Z]{2})$"))
  ?kraj rdfs:label ?nazovKraja . FILTER(LANG(?nazovKraja) = "%(j)s")
}
"""

# obce (LAU 2 – 12 znakov) jedného kraja (položka Wikidata) – po krajoch, aby dotaz Wikidata stihla (spoločný dotaz
# pre celé Česko končil 29. 11. 2026 opakovane 504)
DOTAZ = """
SELECT ?obec ?lau ?nazov ?suradnice WHERE {
  ?obec wdt:P131+ wd:%(iso)s .
  ?obec wdt:P782 ?lau .
  FILTER(STRSTARTS(?lau, "%(K)s") && STRLEN(?lau) = 12)
  ?obec wdt:P625 ?suradnice .
  FILTER NOT EXISTS { ?obec wdt:P576 [] }
  ?obec rdfs:label ?nazov . FILTER(LANG(?nazov) = "%(j)s")
}
"""

# obec, ktorá je sama krajom (Praha – CZ-10)
DOTAZ_OBEC_KRAJ = """
SELECT ?obec ?lau ?nazov ?iso ?suradnice WHERE {
  ?obec wdt:P782 ?lau ; wdt:P300 ?iso ; wdt:P625 ?suradnice .
  FILTER(STRSTARTS(?lau, "%(K)s") && STRLEN(?lau) = 12)
  ?obec rdfs:label ?nazov . FILTER(LANG(?nazov) = "%(j)s")
}
"""

# okresy (LAU 1 – 6 znakov; obec patrí do okresu podľa prvých 6 znakov svojho kódu LAU 2)
DOTAZ_OKRESY = """
SELECT ?lau ?nazov WHERE {
  ?x wdt:P782 ?lau .
  FILTER(STRSTARTS(?lau, "%(K)s") && STRLEN(?lau) = 6)
  ?x rdfs:label ?nazov . FILTER(LANG(?nazov) = "%(j)s")
}
"""

# ozajstné kraje (vyššie územné celky SK – ISO 3166-2 SK-BC…SK-ZI; kraje CZ – CZ-10…CZ-80 alebo CZ-PR…CZ-ZL, nie
# okresy CZ-xxx) a najmenší počet obcí, pod ktorým sa zoznam nezapíše (neúplná odpoveď Wikidata)
KRAJE_SK = {"SK-BC", "SK-BL", "SK-KI", "SK-NI", "SK-PV", "SK-TA", "SK-TC", "SK-ZI"}
KRAJE_CZ = {f"CZ-{k}" for k in ("10", "20", "31", "32", "41", "42", "51", "52", "53", "63", "64", "71", "72", "80")} | {
    f"CZ-{k}" for k in ("PR", "ST", "JC", "PL", "KA", "US", "LI", "KR", "PA", "VY", "JM", "OL", "ZL", "MO")
}
NAJMENEJ = {"SK": 2800, "CZ": 6000}


def dotaz(krajina: str, jazyk: str, sablona: str, iso: str = ""):
    q = sablona % {"K": krajina, "j": jazyk, "iso": iso}
    time.sleep(2)
    url = KONCOVY_BOD + "?" + urllib.parse.urlencode({"query": q, "format": "json"})
    req = urllib.request.Request(url, headers={"User-Agent": AGENT, "Accept": "application/sparql-results+json"})
    for pokus in range(4):
        try:
            with urllib.request.urlopen(req, timeout=180) as r:
                return json.load(r)["results"]["bindings"]
        except Exception as e:  # noqa: BLE001 – zopakovať (Wikidata občas preťažená)
            print(f"{krajina} {iso or sablona.split()[1]}: pokus {pokus + 1} zlyhal: {e}", file=sys.stderr)
            time.sleep(10 * (pokus + 1))
    raise SystemExit(f"{krajina} {iso}: Wikidata neodpovedá")


def suradnice(wkt: str):
    # "Point(17.1077 48.1486)" – dĺžka, šírka
    a, b = wkt.strip().removeprefix("Point(").removesuffix(")").split()
    return round(float(b), 1), round(float(a), 1)


def main():
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    riadky = set()
    pocty = {}
    for krajina, jazyk, kraje in (("SK", "sk", KRAJE_SK), ("CZ", "cs", KRAJE_CZ)):
        okresy = {b["lau"]["value"]: b["nazov"]["value"] for b in dotaz(krajina, jazyk, DOTAZ_OKRESY)}
        obce = {}
        # kraje: položka Wikidata → meno (jeden kraj môže mať číselný aj písmenový kód – raz)
        polozky = {}
        for b in dotaz(krajina, jazyk, DOTAZ_KRAJE):
            if b["iso"]["value"] in kraje:
                polozky.setdefault(b["kraj"]["value"].rsplit("/", 1)[-1], b["nazovKraja"]["value"])
        print(f"{krajina}: kraje vo Wikidata: {len(polozky)} – {', '.join(sorted(set(polozky.values())))}")
        vysledky = []
        for qid, nazov_kraja in sorted(polozky.items()):
            r = dotaz(krajina, jazyk, DOTAZ, qid)
            print(f"{krajina}: {nazov_kraja} ({qid}): {len(r)}")
            vysledky += [(b, nazov_kraja) for b in r]
        vysledky += [
            (b, b["nazov"]["value"]) for b in dotaz(krajina, jazyk, DOTAZ_OBEC_KRAJ) if b["iso"]["value"] in kraje
        ]
        for b, kraj in vysledky:
            try:
                lat, lon = suradnice(b["suradnice"]["value"])
            except ValueError:
                continue
            okres = okresy.get(b["lau"]["value"][:6], "")
            # jedna obec = jeden kraj (pri viacerých súradniciach prvá)
            obce.setdefault(b["obec"]["value"], (kraj, b["nazov"]["value"], lat, lon, okres))
        # rovnaké meno v jednom kraji → okres v zátvorke (napr. „Bezděkov (okres Klatovy)“)
        pocet = {}
        for kraj, nazov, *_ in obce.values():
            pocet[(kraj, nazov)] = pocet.get((kraj, nazov), 0) + 1
        for kraj, nazov, lat, lon, okres in obce.values():
            if pocet[(kraj, nazov)] > 1 and okres:
                nazov = f"{nazov} ({okres[0].lower() + okres[1:]})"
            riadky.add((krajina, kraj, nazov, f"{lat:.1f}", f"{lon:.1f}"))
        pocty[krajina] = (len(obce), len({o[0] for o in obce.values()}))
        if len(obce) < NAJMENEJ[krajina]:
            raise SystemExit(f"{krajina}: len {len(obce)} obcí (čakám aspoň {NAJMENEJ[krajina]}) – zoznam sa nezapíše")
    with open(sys.argv[1], "w", encoding="utf-8") as f:
        f.write(f"# obce a kraje SK a CZ pre počasie (A14) – Wikidata (CC0), {datetime.date.today().isoformat()}\n")
        f.write("# súradnice zaokrúhlené na 0,1° (~10 km); vytvoril nastroje/obce_wikidata.py\n")
        for k, (n, kr) in pocty.items():
            f.write(f"# {k}: {n} obcí v {kr} krajoch\n")
        f.write("# krajina\tkraj\tobec\tsirka\tdlzka\n")
        for r in sorted(riadky):
            f.write("\t".join(r) + "\n")
    for k, (n, kr) in pocty.items():
        print(f"{k}: {n} obcí v {kr} krajoch")


if __name__ == "__main__":
    main()
