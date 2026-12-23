#!/usr/bin/env python3
"""H385 (D, 23. 12. 2026): krajiny pôvodu filmov a seriálov z Wikidata (CC0) zabudované v systéme – filter Krajina
v Náhodnom výbere S3 funguje aj na krabičke u používateľa bez zberača.

Zdroj: **len Wikidata** (licencia CC0 – voľné dielo; posudok Fable H380: z API TMDB ani z dátových súborov IMDb nie).
Rovnaké pravidlo ako zberač (sklenik/zberac/src/krajiny.rs): TMDB movie ID (P4947) alebo TMDB TV series ID (P4983),
IMDb ID (P345) → krajina pôvodu (P495) → kód ISO 3166-1 alpha-2 (P297), pri bývalom štáte prvé dve písmená
ISO 3166-3 (P773 – `CSHH` → `CS`). Len pravdivé tvrdenia (`wdt:`).

1. **Tituly verejných zoznamov** (lyra/s3/verejne/*.TXT, ~900): podľa TMDB po dávkach (`VALUES`), čo Wikidata podľa
   TMDB nemá, podľa IMDb (riadok dostane TMDB zo zoznamu).
2. **Všetky filmy a seriály s TMDB** po krajinách pôvodu (každá krajina zvlášť – jeden dotaz nesmie trvať viac ako
   limit služby; veľká krajina sa delí podľa prvej číslice TMDB).

Slušne: User-Agent s odkazom na repozitár, jeden dotaz naraz, aspoň 2 s medzi dotazmi; pri 5xx a vypršaní najviac 3
pokusy; **pri 429 sa prestane** (čo je, sa zapíše a hlavička povie „neúplné“; bez úplnej časti 1 súbor nevznikne).

Výstup:
  - `<výstup>.tsv` – hlavička `#` (dátum, zdroj, licencia, počty, úplnosť), riadky `druh|tmdb|imdb|kódy`
    (druh film|serial, imdb `-` = chýba, kódy oddelené čiarkou, zoradené), zoradené podľa druhu a TMDB;
  - binárna tabuľka pre KLÍČ (`--binarne`, tvar v `zapis_binarne`), vytvorená z TSV bez siete.

Použitie: python3 nastroje/krajiny_wikidata.py <výstup.tsv> [--len-zoznamy]       (len v CI – sieť na Wikidata)
          python3 nastroje/krajiny_wikidata.py --binarne <vstup.tsv> <výstup.bin>  (bez siete)
          python3 nastroje/krajiny_wikidata.py --skusky                            (skúšky bez siete)
Len štandardná knižnica Pythonu. Návratový kód 0 = zapísané, 1 = chyba (aj neúplná časť 1).
"""

import datetime
import json
import re
import struct
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

KOREN = Path(__file__).resolve().parent.parent
VEREJNE = KOREN / "lyra" / "s3" / "verejne"
KONCOVY_BOD = "https://query.wikidata.org/sparql"
AGENT = "ORCHIDEA-krajiny/1.0 (https://github.com/tarzanislav/orchidea; nastroje/krajiny_wikidata.py)"
VLASTNOST = {"film": "P4947", "serial": "P4983"}
DAVKA = 50
PAUZA_S = 2.0
# krajina s viac titulmi sa delí podľa prvej číslice TMDB (dotaz s ~100 000 riadkami by mohol prekročiť limit 60 s)
DELIT_NAD = 40_000
# kód krajiny: ISO 3166-1 alpha-2 alebo prvé dve písmená ISO 3166-3
KOD = re.compile(r"^[A-Z]{2}$")
# najmenej riadkov celej tabuľky, pod ktorým je časť 2 podozrivá (Wikidata 2026: stovky tisíc filmov s TMDB)
NAJMENEJ_VSETKYCH = 50_000
# binárna tabuľka
MAGIA = b"OKRW"
VERZIA = 1


class Zastav(Exception):
    """Služba odpovedala 429 – prestať (pokyn A)."""


def dotaz(q: str, pokusov: int = 3):
    """Výsledky dotazu SPARQL (zoznam slovníkov premenná → hodnota). 429 → Zastav; 5xx a vypršanie → nový pokus."""
    time.sleep(PAUZA_S)
    url = KONCOVY_BOD + "?" + urllib.parse.urlencode({"query": q, "format": "json"})
    req = urllib.request.Request(url, headers={"User-Agent": AGENT, "Accept": "application/sparql-results+json"})
    for pokus in range(pokusov):
        try:
            with urllib.request.urlopen(req, timeout=90) as r:
                return [{k: v["value"] for k, v in b.items()} for b in json.load(r)["results"]["bindings"]]
        except urllib.error.HTTPError as e:
            if e.code == 429:
                raise Zastav(f"429 Too Many Requests (Retry-After {e.headers.get('Retry-After', '-')})") from e
            print(f"  pokus {pokus + 1}: HTTP {e.code}", file=sys.stderr)
        except Exception as e:  # noqa: BLE001 – vypršanie, prerušené spojenie
            print(f"  pokus {pokus + 1}: {type(e).__name__}: {e}", file=sys.stderr)
        time.sleep(10 * (pokus + 1))
    raise TimeoutError("Wikidata neodpovedá")


def vyber_kodu(premenna_krajiny: str) -> str:
    """Časť dotazu: kód krajiny `?kod` z položky krajiny (P297, inak prvé dve písmená P773)."""
    k = premenna_krajiny
    return f"{{ {k} wdt:P297 ?kod }} UNION {{ {k} wdt:P773 ?k3 . BIND(SUBSTR(?k3, 1, 2) AS ?kod) }}"


def platny_kod(k: str) -> str | None:
    k = k.strip().upper()
    return k if KOD.match(k) else None


def platne_imdb(i: str | None) -> str | None:
    i = (i or "").strip()
    return i if re.fullmatch(r"tt\d{7,10}", i) else None


def platne_tmdb(t: str) -> int | None:
    t = t.strip()
    return int(t) if t.isdigit() and 0 < int(t) < 1 << 32 else None


# ------------------------------------------------------------------------------------------------- tabuľka v pamäti


class Tabulka:
    """(druh, tmdb) → (kódy, imdb)."""

    def __init__(self):
        self.r: dict[tuple[str, int], list] = {}

    def pridaj(self, druh: str, tmdb: int | None, imdb: str | None, kod: str | None):
        kod = platny_kod(kod or "")
        if tmdb is None or kod is None:
            return
        z = self.r.setdefault((druh, tmdb), [set(), None])
        z[0].add(kod)
        imdb = platne_imdb(imdb)
        # pri viacerých IMDb (zdvojené položky) najmenšie – výsledok nezávisí od poradia odpovede
        if imdb and (z[1] is None or imdb < z[1]):
            z[1] = imdb

    def riadky(self):
        for (druh, tmdb), (kody, imdb) in sorted(self.r.items()):
            yield f"{druh}|{tmdb}|{imdb or '-'}|{','.join(sorted(kody))}"


def tituly_zoznamov(priecinok: Path = VEREJNE):
    """Tituly verejných zoznamov: množina (druh, tmdb, imdb) – riadky `druh | tmdb:<id> | imdb:<id> | názov | rok`."""
    v = set()
    for s in sorted(priecinok.glob("*.TXT")):
        for r in s.read_text(encoding="utf-8").splitlines():
            if r.startswith("#") or "|" not in r:
                continue
            p = [x.strip() for x in r.split("|")]
            if len(p) < 3 or p[0] not in VLASTNOST:
                continue
            tmdb = platne_tmdb(p[1].removeprefix("tmdb:")) if p[1].startswith("tmdb:") else None
            imdb = platne_imdb(p[2].removeprefix("imdb:")) if p[2].startswith("imdb:") else None
            if tmdb or imdb:
                v.add((p[0], tmdb, imdb))
    return v


def dotaz_tmdb(druh: str, idy) -> str:
    hodnoty = " ".join(f'"{i}"' for i in idy)
    return (
        f"SELECT ?id ?imdb ?kod WHERE {{ VALUES ?id {{ {hodnoty} }} ?t wdt:{VLASTNOST[druh]} ?id ; wdt:P495 ?k . "
        f"{vyber_kodu('?k')} OPTIONAL {{ ?t wdt:P345 ?imdb }} }}"
    )


def dotaz_imdb(idy) -> str:
    hodnoty = " ".join(f'"{i}"' for i in idy)
    return f"SELECT ?imdb ?kod WHERE {{ VALUES ?imdb {{ {hodnoty} }} ?t wdt:P345 ?imdb ; wdt:P495 ?k . {vyber_kodu('?k')} }}"


def po_davkach(v, n=DAVKA):
    v = sorted(v)
    for i in range(0, len(v), n):
        yield v[i : i + n]


def cast_zoznamy(t: Tabulka, tituly, dotazuj=dotaz):
    """Časť 1: tituly verejných zoznamov podľa TMDB, potom chýbajúce podľa IMDb. Vráti (s TMDB, nájdených)."""
    for druh in VLASTNOST:
        idy = {x[1] for x in tituly if x[0] == druh and x[1]}
        for d in po_davkach(idy):
            for b in dotazuj(dotaz_tmdb(druh, d)):
                t.pridaj(druh, platne_tmdb(b["id"]), b.get("imdb"), b.get("kod"))
    # čo Wikidata podľa TMDB nemá: podľa IMDb (TMDB zo zoznamu)
    chyba = {x for x in tituly if x[2] and (not x[1] or (x[0], x[1]) not in t.r)}
    podla_imdb = {}
    for x in chyba:
        podla_imdb.setdefault(x[2], []).append(x)
    for d in po_davkach(podla_imdb):
        for b in dotazuj(dotaz_imdb(d)):
            for druh, tmdb, imdb in podla_imdb.get(b["imdb"], []):
                t.pridaj(druh, tmdb, imdb, b.get("kod"))
    s_tmdb = {(x[0], x[1]) for x in tituly if x[1]}
    return len(s_tmdb), len(s_tmdb & t.r.keys())


DOTAZ_KRAJINY = f"SELECT ?k ?kod WHERE {{ {vyber_kodu('?k')} }}"


def dotaz_pocty(druh: str) -> str:
    return f"SELECT ?k (COUNT(?t) AS ?n) WHERE {{ ?t wdt:{VLASTNOST[druh]} [] ; wdt:P495 ?k }} GROUP BY ?k"


def dotaz_krajiny(druh: str, qid: str, cislica: str | None = None) -> str:
    f = f' FILTER(STRSTARTS(?id, "{cislica}"))' if cislica else ""
    return (
        f"SELECT ?id ?imdb WHERE {{ ?t wdt:P495 wd:{qid} ; wdt:{VLASTNOST[druh]} ?id .{f} "
        f"OPTIONAL {{ ?t wdt:P345 ?imdb }} }}"
    )


def cast_vsetky(t: Tabulka, dotazuj=dotaz, zaznam=print):
    """Časť 2: všetky filmy a seriály s TMDB po krajinách pôvodu. Vráti počet krajín (položiek s kódom) prejdených."""
    kody = {}
    for b in dotazuj(DOTAZ_KRAJINY):
        kod = platny_kod(b.get("kod", ""))
        if kod:
            kody.setdefault(b["k"].rsplit("/", 1)[-1], set()).add(kod)
    prejdene = 0
    for druh in VLASTNOST:
        try:
            pocty = {b["k"].rsplit("/", 1)[-1]: int(b["n"]) for b in dotazuj(dotaz_pocty(druh))}
        except TimeoutError:
            pocty = {q: DELIT_NAD + 1 for q in kody}  # počty nevedno – všetky krajiny po číslach
        for qid in sorted(q for q in kody if pocty.get(q, 0) > 0):
            casti = [None] if pocty[qid] <= DELIT_NAD else [str(c) for c in range(1, 10)]
            for c in casti:
                for b in dotazuj(dotaz_krajiny(druh, qid, c)):
                    for kod in kody[qid]:
                        t.pridaj(druh, platne_tmdb(b["id"]), b.get("imdb"), kod)
            prejdene += 1
        zaznam(f"- {druh}: krajín s titulmi {sum(1 for q in kody if pocty.get(q, 0) > 0)}, riadkov spolu {len(t.r)}")
    return prejdene


def zapis_tsv(t: Tabulka, cesta: str, hlavicka):
    with open(cesta, "w", encoding="utf-8") as f:
        for h in hlavicka:
            f.write(f"# {h}\n")
        f.write("# druh|tmdb|imdb|kody\n")
        for r in t.riadky():
            f.write(r + "\n")


def citaj_tsv(cesta: str):
    """Riadky TSV → zoznam (druh, tmdb, imdb, [kódy]); hlavička preč."""
    v = []
    for r in Path(cesta).read_text(encoding="utf-8").splitlines():
        if not r or r.startswith("#"):
            continue
        druh, tmdb, imdb, kody = r.split("|")
        v.append((druh, int(tmdb), None if imdb == "-" else imdb, kody.split(",")))
    return v


# ------------------------------------------------------------------------------------------------- binárna tabuľka


def varint(n: int) -> bytes:
    """LEB128 bez znamienka."""
    b = bytearray()
    while True:
        x = n & 0x7F
        n >>= 7
        if n:
            b.append(x | 0x80)
        else:
            b.append(x)
            return bytes(b)


def imdb_cislo(i: str) -> int:
    return int(i[2:])


def zapis_binarne(riadky, cesta: str):
    """Tvar (všetko malým koncom):
    `OKRW` | u8 verzia | u16 K kombinácií | K × (u8 n, n × 2 B kódu ASCII) |
    3 oddiely – film podľa TMDB, seriál podľa TMDB, IMDb (číslo za `tt`; film aj seriál):
    u32 N | N × (varint rozdiel kľúča od predošlého, varint index kombinácie). Kľúče rastú (bez opakovania).
    Kombinácie podľa početnosti (najčastejšie s indexom 0 – jeden bajt)."""
    pocet = {}
    for _, _, _, kody in riadky:
        k = tuple(sorted(kody))
        pocet[k] = pocet.get(k, 0) + 1
    kombinacie = sorted(pocet, key=lambda k: (-pocet[k], k))
    index = {k: i for i, k in enumerate(kombinacie)}
    if len(kombinacie) >= 1 << 16:
        raise SystemExit("priveľa kombinácií krajín")
    out = bytearray(MAGIA + bytes([VERZIA]) + struct.pack("<H", len(kombinacie)))
    for k in kombinacie:
        out += bytes([len(k)]) + "".join(k).encode("ascii")
    oddiely = [{}, {}, {}]
    for druh, tmdb, imdb, kody in riadky:
        i = index[tuple(sorted(kody))]
        oddiely[0 if druh == "film" else 1][tmdb] = i
        if imdb:
            oddiely[2].setdefault(imdb_cislo(imdb), i)
    for o in oddiely:
        out += struct.pack("<I", len(o))
        pred = 0
        for kluc in sorted(o):
            out += varint(kluc - pred) + varint(o[kluc])
            pred = kluc
    Path(cesta).write_bytes(bytes(out))
    return len(kombinacie), [len(o) for o in oddiely], len(out)


def citaj_binarne(d: bytes):
    """Spätné čítanie (skúška): (kombinácie, [ {kľúč: kódy} × 3 ])."""

    def vi(p):
        n, s = 0, 0
        while True:
            b = d[p]
            p += 1
            n |= (b & 0x7F) << s
            s += 7
            if b < 0x80:
                return n, p

    assert d[:4] == MAGIA and d[4] == VERZIA
    (k,) = struct.unpack_from("<H", d, 5)
    p = 7
    komb = []
    for _ in range(k):
        n = d[p]
        komb.append([d[p + 1 + 2 * j : p + 3 + 2 * j].decode() for j in range(n)])
        p += 1 + 2 * n
    oddiely = []
    for _ in range(3):
        (n,) = struct.unpack_from("<I", d, p)
        p += 4
        o, kluc = {}, 0
        for _ in range(n):
            r, p = vi(p)
            i, p = vi(p)
            kluc += r
            o[kluc] = komb[i]
        oddiely.append(o)
    assert p == len(d)
    return komb, oddiely


# ------------------------------------------------------------------------------------------------- skúšky


def skusky():
    # dotazy majú čakané vlastnosti
    q = dotaz_tmdb("film", ["771", "603"])
    assert 'VALUES ?id { "771" "603" }' in q and "wdt:P4947 ?id" in q and "wdt:P297 ?kod" in q and "P773" in q
    assert "wdt:P4983" in dotaz_tmdb("serial", ["1399"])
    assert 'FILTER(STRSTARTS(?id, "3"))' in dotaz_krajiny("film", "Q30", "3")
    assert platny_kod(" cs ") == "CS" and platny_kod("CSHH") is None and platny_kod("") is None
    assert platne_imdb("tt0099785") and not platne_imdb("nm0000123") and not platne_imdb("tt12")
    # časť 1 s náhradou služby: TMDB nájde 771, 1399; 999 len podľa IMDb; 5 nikde
    tituly = {("film", 771, "tt0099785"), ("film", 999, "tt0167331"), ("film", 5, None), ("serial", 1399, None)}

    def sluzba(q):
        if "VALUES ?id" in q and "P4947" in q:
            return [{"id": "771", "imdb": "tt0099785", "kod": "US"}, {"id": "771", "kod": "GB"}]
        if "VALUES ?id" in q and "P4983" in q:
            return [{"id": "1399", "imdb": "tt0944947", "kod": "US"}]
        if "VALUES ?imdb" in q:
            assert '"tt0167331"' in q and '"tt0099785"' not in q, q
            return [{"imdb": "tt0167331", "kod": "CZ"}, {"imdb": "tt0167331", "kod": "CSHH"}]
        raise AssertionError(q)

    t = Tabulka()
    assert cast_zoznamy(t, tituly, sluzba) == (4, 3)
    assert list(t.riadky()) == [
        "film|771|tt0099785|GB,US",
        "film|999|tt0167331|CZ",
        "serial|1399|tt0944947|US",
    ], list(t.riadky())

    # časť 2: krajiny s kódom, počty, veľká krajina po číslach
    volane = []

    def sluzba2(q):
        volane.append(q)
        if q == DOTAZ_KRAJINY:
            return [
                {"k": "http://www.wikidata.org/entity/Q30", "kod": "US"},
                {"k": "http://www.wikidata.org/entity/Q33946", "kod": "CS"},
                {"k": "http://www.wikidata.org/entity/Q1", "kod": "x"},
            ]
        if "COUNT" in q:
            return [{"k": "http://www.wikidata.org/entity/Q30", "n": str(DELIT_NAD + 1)},
                    {"k": "http://www.wikidata.org/entity/Q33946", "n": "2"}] if "P4947" in q else []
        if "wd:Q33946" in q:
            return [{"id": "100", "imdb": "tt0059527"}, {"id": "abc"}]
        if "wd:Q30" in q:
            c = re.search(r'STRSTARTS\(\?id, "(\d)"\)', q).group(1)
            return [{"id": f"{c}0"}] if c in "13" else []
        raise AssertionError(q)

    t2 = Tabulka()
    assert cast_vsetky(t2, sluzba2, zaznam=lambda *_: None) == 2
    assert list(t2.riadky()) == ["film|10|-|US", "film|30|-|US", "film|100|tt0059527|CS"], list(t2.riadky())
    assert sum("wd:Q30" in q for q in volane) == 9, "veľká krajina po 9 číslach"
    assert not any("P4983" in q and "wd:" in q for q in volane), "seriály bez počtov sa nepýtajú"

    # 429 = zastaviť
    def sluzba429(_q):
        raise Zastav("429")

    try:
        cast_zoznamy(Tabulka(), tituly, sluzba429)
        raise AssertionError("429 musí zastaviť")
    except Zastav:
        pass

    # binárny tvar tam a späť
    import tempfile

    riadky = [
        ("film", 771, "tt0099785", ["GB", "US"]),
        ("film", 3, None, ["US"]),
        ("film", 1_000_000, "tt12345678", ["US"]),
        ("serial", 1399, "tt0944947", ["US"]),
        ("serial", 7, None, ["CS"]),
    ]
    with tempfile.TemporaryDirectory() as d:
        cesta = str(Path(d) / "t.bin")
        komb, pocty, velkost = zapis_binarne(riadky, cesta)
        assert (komb, pocty) == (3, [3, 2, 3]), (komb, pocty)
        k, o = citaj_binarne(Path(cesta).read_bytes())
        assert k[0] == ["US"], "najčastejšia kombinácia prvá"
        assert o[0] == {3: ["US"], 771: ["GB", "US"], 1_000_000: ["US"]}
        assert o[1] == {7: ["CS"], 1399: ["US"]}
        assert o[2] == {99785: ["GB", "US"], 944947: ["US"], 12345678: ["US"]}
        assert velkost == len(Path(cesta).read_bytes())
        # TSV tam a späť
        tsv = str(Path(d) / "t.tsv")
        tt = Tabulka()
        for druh, tmdb, imdb, kody in riadky:
            for kod in kody:
                tt.pridaj(druh, tmdb, imdb, kod)
        zapis_tsv(tt, tsv, ["skúška"])
        assert sorted(citaj_tsv(tsv)) == sorted((a, b, c, sorted(e)) for a, b, c, e in riadky)
    # verejné zoznamy v repozitári sa dajú prečítať
    v = tituly_zoznamov()
    assert len(v) > 500 and all(x[0] in VLASTNOST for x in v), len(v)
    print(f"skúšky OK (titulov verejných zoznamov {len(v)})")


# ------------------------------------------------------------------------------------------------- hlavný beh


def main():
    a = sys.argv[1:]
    if a == ["--skusky"]:
        skusky()
        return
    if len(a) == 3 and a[0] == "--binarne":
        komb, pocty, velkost = zapis_binarne(citaj_tsv(a[1]), a[2])
        print(f"binárna tabuľka: kombinácií {komb}, film {pocty[0]}, seriál {pocty[1]}, IMDb {pocty[2]}, {velkost} B")
        return
    if not a or len(a) > 2 or (len(a) == 2 and a[1] != "--len-zoznamy"):
        raise SystemExit(__doc__)
    vystup = a[0]
    t = Tabulka()
    tituly = tituly_zoznamov()
    hlavicka = [
        f"krajiny pôvodu filmov a seriálov (H385) – Wikidata (CC0 1.0), {datetime.date.today().isoformat()}",
        "P4947/P4983 (TMDB), P345 (IMDb) → P495 → P297 (pri bývalom štáte P773, prvé 2 písmená); "
        "vytvoril nastroje/krajiny_wikidata.py",
    ]
    try:
        s_tmdb, najdene = cast_zoznamy(t, tituly)
    except (Zastav, TimeoutError) as e:
        raise SystemExit(f"časť 1 (verejné zoznamy) neúplná: {e} – súbor sa nezapíše")
    print(f"- časť 1 – verejné zoznamy: titulov s TMDB {s_tmdb}, s krajinou {najdene}")
    hlavicka.append(f"časť 1 – tituly verejných zoznamov: s TMDB {s_tmdb}, s krajinou {najdene}")
    if len(a) == 1:
        try:
            n = cast_vsetky(t)
            hlavicka.append(f"časť 2 – všetky filmy a seriály s TMDB: úplné ({n} krajín a druhov)")
            if len(t.r) < NAJMENEJ_VSETKYCH:
                raise SystemExit(f"časť 2: len {len(t.r)} riadkov (čakám aspoň {NAJMENEJ_VSETKYCH})")
        except (Zastav, TimeoutError) as e:
            print(f"- časť 2 prerušená: {e}")
            hlavicka.append(f"časť 2 – NEÚPLNÉ (prerušené: {e})")
    hlavicka.append(f"riadkov {len(t.r)}")
    zapis_tsv(t, vystup, hlavicka)
    print(f"- zapísané: {len(t.r)} riadkov")


if __name__ == "__main__":
    main()
