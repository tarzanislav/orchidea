#!/usr/bin/env python3
"""Rozbor skúšky vlastníka z denníka servera zberača (H144, vlákno A).

Z `_dennik-servera.txt` (riadky `YYYY-MM-DD HH:MM:SS  <krabička> (<id>): <riadok KLÍČa>`) urobí za zvolené okno
času a jednu krabičku prehľadný súhrn v Markdowne, aby vlákno A po skúške hneď videlo fakty:

1. filmy a stanice v poradí času (zdroj, tok, rozmer, prvý obraz, dĺžka, výsledok, teplota a jej krivka, takt,
   jadrá a zmeny strážcu s dôvodom, snímky po úsekoch, pauza, FILM_CPU, dekódovanie zvuku, merané takty),
2. pauzy, spánok dekodéra (FILM_SPANOK), držanie snímky (FILM_DRZANIE) a posuny (FILM_POSUN*),
3. zvuk (FILM_ZVUK*, riadky HLS, jazyk),
4. obraz (FILM_OBRAZOVKA, FILM_ZACIATOK_OBRAZU s vyhodnotením podľa pravidiel H127 – `zaciatok_obrazu.rs`),
5. IPTV (prvá snímka po prepnutí, IPTV_UPOZORNENIE, pamäť staníc, VOD, CEC_CISLICA),
6. Domov (DOMOV_POKOJ, šetrič na menšej rovine SETRIC – trvanie, návrat, teplota pred/počas, odozva kláves → obraz,
   S3, plagáty, chyby siete),
7. upozornenia (FILM_CHYBA, pády, reštarty, zhoršenia strážcu, S3 – treba nové párovanie, lehota obrazu I),
8. S3 – tokeny a párovanie (H153, H156), titulky (H154), náhľady (H147),
a na konci „Kľúčové otázky skúšky 9. 12.“ – automatické odpovede áno / nie / nevieme.

H160 (9. 12.): riadky, ktoré pribudli v KLÍČi 9. 12. – `SETRIC zaciatok/koniec` (H145), `zmiesanie=` vo FILM
a FILM_ZVUK (H146), `S3: náhľady`, `PLAGATY … nahlad=`, `plagáty: … vlakien=` (H147/H149), `FILM_BRANA` s čakaním na
údaje, `FILM_BRANA_LEHOTA_I`, `FILM_BRANA_SUHRN … i_po_lehote …` (H148/H152), tokeny S3 a dôvody odhlásenia,
`TV PANIKA` (H153/H156), titulky S3 (H154), `FILM_CHLAD … dno_jadier rozbeh_vyn hladovanie_vyn` a zmeny strážcu
„ďalší film rovnakého druhu“ (H133/H139/H141), `FILM_SPANOK zdroj=`, `FILM_DRZANIE … snimka=kopia` (H136/H141).

H171/H176 (10. 12.): `FILM_START` (rozpis štartu), `FILM_CISTY_ZACIATOK` (sivé snímky dekodéra skryté pod snímkou
predošlej stanice, dôvod, `citanie_us`), `hore=` vo FILM_ZACIATOK_OBRAZU (biely pásik hore, bod 36), `FILM_CHLAD …
osd_vyn strop_ucinku` a rozhodnutia `osd`/`overuje`/`bez_ucinku`/`zvysenie_nepomohlo`, zmena strážcu „zvýšenie
nepomohlo“; kľúčové otázky 10–12.

Súkromie: vypisujú sa len čísla, slová z pevného slovníka a číslo krabičky – nikdy adresy, tokeny, mená titulov
ani id krabičiek (MAC). Voľný text (FILM_CHYBA, dôvody) prechádza cez `bezpecny_text`. Súbor sa len číta – nástroj
nič nezapisuje (ani do ZBER_MERANI).

Použitie:
  python3 nastroje/rozbor_skusky.py --od 19:55 [--do 21:32] [--den 2026-12-08] --krabicka 02 [--subor cesta]
Bez `--den` deň posledného záznamu krabičky v okne; bez `--subor` `_dennik-servera.txt` v aktuálnom priečinku.
Len štandardná knižnica Pythonu.
"""

import argparse
import datetime
import math
import re
import sys
from pathlib import Path

# ---------------------------------------------------------------------------------------------- čítanie denníka

# koniec hlavičky riadka: „ (<id krabičky>): “ – id je MAC so spojovníkmi (zberač) alebo dvojbodkami
ID_KRABICKY = re.compile(r" \([0-9a-fA-F]{2}(?:[-:][0-9a-fA-F]{2}){5}\): ")
# predpony zdroja riadka: Domov/prehrávač (`TV (A8): TV …`), skúška A6 (`film (A6): …`), stdout KLÍČa (`KLÍČ: …`);
# H160: aj dvojité `TV TV …` (Domov píše `TV IPTV logá`, `TV PANIKA`, `TV S3: skúška spojenia` s vlastným „TV “)
PREDPONA = re.compile(r"^(?:KLÍČ: )?(?:(?:TV|film) \(A\d+[a-z]?\): )?(?:TV )*")
# pole kľúč=hodnota (kľúč môže mať lomku: `obr/s`, `cakanie_ms_p50/p95`)
POLE = re.compile(r"([A-Za-z_][A-Za-z0-9_/]*)=(\S*)")


def polia(text):
    """Polia `kľúč=hodnota` riadka (prvý výskyt kľúča vyhráva)."""
    d = {}
    for k, v in POLE.findall(text):
        d.setdefault(k, v)
    return d


def cislo(x):
    """Číslo z poľa (`-`, `?`, prázdne → None)."""
    if x is None:
        return None
    try:
        return float(x)
    except ValueError:
        return None


def cele(x):
    c = cislo(x)
    return None if c is None else int(c)


def dvojica(x, odd="/"):
    """`a/b` → (a, b) ako čísla (chýbajúce None)."""
    if not x:
        return (None, None)
    casti = x.split(odd)
    return (cislo(casti[0]), cislo(casti[1]) if len(casti) > 1 else None)


def rozsah(x):
    """`56.0-64.3` → (56.0, 64.3); záporné čísla tu nie sú (teploty, takty)."""
    if not x or "-" not in x:
        return (cislo(x), cislo(x))
    a, b = x.split("-", 1)
    return (cislo(a), cislo(b))


def okno_casu(den, od, do):
    """Začiatok a koniec okna ako reťazce `YYYY-MM-DD HH:MM:SS` (koniec vrátane celej minúty `do`)."""
    zac = f"{den} {od}:00"
    if do is None:
        return zac, f"{den} 23:59:59"
    kon_den = den
    if do < od:  # okno cez polnoc
        kon_den = (datetime.date.fromisoformat(den) + datetime.timedelta(days=1)).isoformat()
    return zac, f"{kon_den} {do}:59"


def nacitaj(subor, krabicka, den, od, do):
    """Riadky krabičky v okne: (deň, [(čas, text bez predpony)], verzia pred oknom, počet riadkov krabičky)."""
    pref = krabicka + " "
    n = len(pref)
    riadky = []
    with open(subor, encoding="utf-8", errors="replace") as f:
        for l in f:
            if l[21:21 + n] != pref or l[19:21] != "  ":
                continue
            m = ID_KRABICKY.search(l, 21)
            if not m:
                continue  # riadky prenosu súborov (bez riadka KLÍČa)
            riadky.append((l[:19], l[m.end():].rstrip("\r\n")))
    if den is None:
        # posledný deň, v ktorom má krabička záznam v okne
        dni = sorted({ts[:10] for ts, _ in riadky if not ts.startswith("1970")}, reverse=True)
        den = dni[0] if dni else datetime.date.today().isoformat()
        for d in dni:
            z, k = okno_casu(d, od, do)
            if any(z <= ts <= k for ts, _ in riadky):
                den = d
                break
    zac, kon = okno_casu(den, od, do)
    verzia = None
    vybrane = []
    for ts, t in riadky:
        if ts < zac:
            m = VERZIA.search(t)
            if m:
                verzia = (ts, m.group(1))
        elif ts <= kon:
            vybrane.append((ts, PREDPONA.sub("", t, count=1)))
    vybrane.sort(key=lambda r: r[0])  # zberač zapisuje v poradí príchodu; stabilné triedenie podľa času
    return den, zac, kon, vybrane, verzia, len(riadky)


VERZIA = re.compile(r"reštart do verzie ([0-9a-f]{7,40})\b")

# ---------------------------------------------------------------------------------------------- súkromie

_SUKROMNE = [
    (re.compile(r"[A-Za-z][A-Za-z0-9+.\-]*://\S*"), "<adresa>"),
    (re.compile(r"\b[0-9a-fA-F]{2}(?:[-:][0-9a-fA-F]{2}){5}\b"), "<id>"),
    (re.compile(r"\b\d{1,3}(?:\.\d{1,3}){3}(?::\d+)?\b"), "<adresa>"),
    (re.compile(r"\[?\b[0-9a-fA-F]{0,4}::[0-9a-fA-F:]*\]?(?::\d+)?"), "<adresa>"),
    (re.compile(r"(?i)\b(token|heslo|password|passwd|api_?key|key|user(?:name)?|pass)\s*[=:]\s*\S+"), r"\1=<skryté>"),
    (re.compile(r"[\"„“”'«»‚‘’][^\"„“”'«»‚‘’]{0,200}[\"„“”'«»‚‘’]"), "„…“"),
    (re.compile(r"Some\([^)]*\)"), "…"),
    (re.compile(r"(?:/[^\s/]+){2,}/?"), "<cesta>"),
    (re.compile(r"\b(?:[\w\-]+\.)+[A-Za-z][A-Za-z0-9]{1,23}\b"), "<meno>"),
    (re.compile(r"\bemb_\w+"), "<id>"),
    (re.compile(r"\b[A-Za-z0-9_\-]{20,}\b"), "<…>"),
]


def bezpecny_text(t, dlzka=140):
    """Voľný text bez adries, mien súborov a titulov, tokenov a id; skrátený."""
    for vzor, nahrada in _SUKROMNE:
        t = vzor.sub(nahrada, t)
    t = " ".join(t.split())
    return t if len(t) <= dlzka else t[:dlzka - 1] + "…"


def bezpecne_slovo(t):
    """Slovo z pevného slovníka (meno vlákna, jazyk, dôvod) – len písmená, číslice, `_ - . :`."""
    t = re.sub(r"[^\w\-.:,+/@=?]", "", t)
    return t[:40] if t else "?"


# ---------------------------------------------------------------------------------------------- pomocné výpisy


def ds(x, n=1):
    """Desatinné číslo po slovensky (čiarka); None → –."""
    if x is None:
        return "–"
    return f"{x:.{n}f}".replace(".", ",")


def cs(x):
    """Celé číslo; None → –."""
    return "–" if x is None else str(int(round(x)))


def percentil(hodnoty, p):
    """Percentil najbližším poradím (p50 = medián zdola)."""
    h = sorted(hodnoty)
    if not h:
        return None
    i = max(0, math.ceil(p / 100 * len(h)) - 1)
    return h[i]


def p50_p95_max(hodnoty):
    if not hodnoty:
        return "–"
    return f"{cs(percentil(hodnoty, 50))} / {cs(percentil(hodnoty, 95))} / {cs(max(hodnoty))}"


def hm(ts):
    """`YYYY-MM-DD HH:MM:SS` → `HH:MM:SS`."""
    return ts[11:19]


def sekundy(ts):
    return datetime.datetime.fromisoformat(ts).timestamp()


def tabulka(hlavicka, riadky):
    if not riadky:
        return []
    out = ["| " + " | ".join(hlavicka) + " |", "|" + "|".join("---" for _ in hlavicka) + "|"]
    for r in riadky:
        out.append("| " + " | ".join(str(x) for x in r) + " |")
    return out + [""]  # prázdny riadok – tabuľka v Markdowne končí


def krivka(hodnoty, najviac=12):
    """Krivka hodnôt (prvá a posledná vždy), najviac `najviac` bodov rovnomerne."""
    h = [x for x in hodnoty if x is not None]
    if len(h) > najviac:
        idx = sorted({round(i * (len(h) - 1) / (najviac - 1)) for i in range(najviac)})
        h = [h[i] for i in idx]
    return " → ".join(ds(x) for x in h)


def druh_zmeny_strazcu(dovod):
    """H133/H139/H141: druh zmeny strážcu podľa dôvodu v zátvorke riadka `strážca: chladné prehrávanie – …` (texty
    `strazca.rs`: `riadok_zmeny`, `skonci`)."""
    if dovod.startswith("začiatok filmu"):
        return "začiatok filmu – teplá krabička" if "teplá krabička" in dovod else "začiatok filmu"
    if dovod.startswith("ďalší film rovnakého druhu"):
        m = re.search(r"rozbeh na (\d+) jadr", dovod)
        return f"ďalší film rovnakého druhu – rozbeh na {m.group(1)} jadrách" if m else "ďalší film rovnakého druhu"
    if dovod.startswith("hladovanie siete"):
        return "hladovanie siete – druhé jadro"
    if dovod.startswith("úsek na dne bez vynechaných"):
        return "úsek na dne bez vynechaných – 1 jadro"
    if dovod.startswith("zhoršenie"):
        return "zhoršenie"
    if dovod.startswith("zvýšenie nepomohlo"):
        return "zvýšenie nepomohlo – späť (H171)"
    if dovod.startswith("predpoveď"):
        return "predpoveď"
    if dovod.startswith("pokoj"):
        return "pokoj"
    if "normál" in dovod:
        return "koniec – normál"
    return "iné"


def p50(hodnoty):
    return cs(percentil(hodnoty, 50)) if hodnoty else "–"


# ---------------------------------------------------------------------------------------------- model


class Film:
    """Jeden film alebo stanica: od riadka FILM_OBRAZOVKA/FILM po FILM_VYSLEDOK."""

    def __init__(self, cislo_filmu, ts, kontext):
        self.cislo = cislo_filmu
        self.zaciatok = ts
        self.koniec = None
        k = kontext or {}
        self.zdroj = k.get("druh")
        self.stanica = k.get("stanica")
        self.ako = k.get("ako")  # IPTV: prepnutie / cislo / zoznam
        self.plan_od_s = k.get("od_s")
        self.dlzka_ms = k.get("dlzka_ms")
        self.film = None  # polia riadka FILM
        self.obrazovka = None
        self.vysledok = None
        self.celok = None
        self.siet = None
        self.zvuk = None
        # H229: riadok `FILM_ZVUK cesta=… dovod=… volba=…` pri štarte filmu (cesta zvuku podľa EDID)
        self.cesta_zvuku = None
        # H408: riadok `FILM_ZVUK vyber=…` pri štarte filmu (vydanie HLS alebo stopa, jazyk, kodek, hrá / nehrá)
        self.vyber_zvuku = None
        self.useky = []  # (ts, polia FILM_TEPLO cast=usek)
        self.cpu = []  # (ts, polia FILM_CPU)
        self.chlad = []  # (ts, polia FILM_CHLAD)
        self.strazca = []  # (ts, strop, jadrá, dôvod)
        self.chyby = []  # (ts, text)
        self.upozornenia = []
        self.brana = []  # (ts, polia)
        self.posuny = []
        self.pauzy_s3 = 0
        self.prva_snimka_prepnutia = None
        self.zaciatok_obrazu = None
        self.hlad = []
        self.obnovene = []
        self.sw = []
        self.obnova_spojenia = 0
        self.brana_suhrn = None  # H148/H152: polia FILM_BRANA_SUHRN

    # --- odvodené hodnoty
    def nazov_zdroja(self):
        if self.zdroj == "IPTV" and self.stanica is not None:
            return f"IPTV st. {self.stanica}"
        return self.zdroj or "?"

    def teplota(self):
        """(min, max) z FILM_TEPLO celok, inak z úsekov, inak z FILM_VYSLEDOK (od–do)."""
        if self.celok:
            return rozsah(self.celok.get("teplota"))
        if self.useky:
            mn = [rozsah(p.get("teplota"))[0] for _, p in self.useky]
            mx = [rozsah(p.get("teplota"))[1] for _, p in self.useky]
            mn = [x for x in mn if x is not None]
            mx = [x for x in mx if x is not None]
            return (min(mn) if mn else None, max(mx) if mx else None)
        if self.vysledok:
            a, b = rozsah(self.vysledok.get("teplota"))
            if a is not None and b is not None:
                return (min(a, b), max(a, b))
        return (None, None)

    def takt(self):
        z = self.celok or self.vysledok or {}
        return z.get("takt_mhz") or "–"

    def jadra(self):
        """Najmenej zapnutých jadier / všetky (`1/4`)."""
        if self.celok:
            return self.celok.get("jadier", "–")
        if self.useky:
            j = [dvojica(p.get("jadier")) for _, p in self.useky]
            mn = [x for x, _ in j if x is not None]
            if mn:
                return f"{cs(min(mn))}/{cs(j[0][1])}"
        return "–"

    def vysledok_text(self):
        if self.vysledok is None:
            t = "bez FILM_VYSLEDOK"
        else:
            t = self.vysledok.get("stav", "?")
            ch = cele(self.vysledok.get("chybnych"))
            if ch:
                t += f", chybných {ch}"
            if self.vysledok.get("prvy_obraz_ms") in ("-", None) and (cele(self.vysledok.get("zobrazenych")) or 0) == 0:
                t += ", bez obrazu"
        if self.chyby:
            t += ", FILM_CHYBA"
        return t

    def snimky(self):
        z = self.vysledok or self.celok or {}
        zo, de, vy = cele(z.get("zobrazenych")), cele(z.get("dekodovanych")), cele(z.get("vynechanych"))
        if zo is None and de is None:
            return "–"
        return f"{cs(zo)}/{cs(de)}, vyn. {cs(vy)}"


CAKA = object()  # značka: udalosť patrí filmu, ktorý sa práve otvára


class Rozbor:
    """Prechod riadkami okna – filmy a udalosti v poradí času."""

    def __init__(self):
        self.filmy = []
        self.otvoreny = None
        self.posledny = None
        self.posledny_koniec = None
        self.kontext = None
        self.cakajuce = []  # udalosti otvárajúcej sa stanice – číslo filmu dostanú pri jeho otvorení
        self.prepnutie_ts = None
        self.cislo_ts = None
        # udalosti mimo filmu alebo za celé okno
        self.spanok = []  # (ts, film, polia, druh)
        self.drzanie = []
        self.posuny = []  # (ts, film, druh, polia)
        self.zvuk_hls = []  # (ts, film, druh, hodnota)
        self.jazyk = []  # (ts, film, text)
        self.zaciatky_obrazu = []  # (ts, film, polia, text vzoriek)
        self.film_start = []  # (ts, film, polia) – H171 FILM_START (rozpis štartu)
        self.cisty_zaciatok = []  # (ts, film, polia) – H171 FILM_CISTY_ZACIATOK (sivé snímky dekodéra skryté)
        self.nepomohlo = []  # (ts, film, dôvod) – H171 strážca „zvýšenie nepomohlo“
        self.obrazovky = []  # (ts, film, polia)
        self.brana_bez_obrazu = []
        self.prepnutia_prva = []  # (ts, ms)
        self.iptv_upozornenia = []
        self.iptv_pamat = []
        self.iptv_vod = []
        self.iptv_vod_casy = []  # (ts, sekcia, ms kláves → obraz)
        self.vod_ts = None
        self.iptv_cislo = []
        self.iptv_loga = []
        self.cec = []
        self.domov_pokoj = []
        self.vstup = {}  # (kontext, druh) → [ms]
        self.udaje_po = []  # (ts, kontext, ms)
        self.domov_cas = []  # (ts, text)
        self.s3_casy = []  # (ts, druh, ms)
        self.s3_token = []
        self.plagaty = []  # (ts, polia)
        self.plagaty_davky = []  # (ts, ks, zo_siete, priemer, najdlhsie, chyby)
        self.siet_chyby = []  # (ts, druh)
        self.film_chyby = []
        self.pady = []
        self.restarty = []
        self.zhorsenia = []
        self.film_upozornenia = []
        self.poistky = []
        self.verzie = []
        self.ostatne_tagy = {}
        # H160: riadky, ktoré pribudli 9. 12. (H145–H156)
        self.pauza_s3_od = None  # (ts, film) poslednej `S3_PRIEBEH udalost=pause` bez ďalšej udalosti
        self.pauzy_s3_dlzky = []  # (ts, film, s, ďalšia udalosť)
        self.setric = []  # (ts, „zaciatok“ | „koniec“, polia) – H145
        self.brana_lehota_i = []  # (ts, film, dôvod) – H152 FILM_BRANA_LEHOTA_I
        self.strazca_druhy = []  # (ts, film, druh zmeny) – H133/H139/H141
        self.s3_nahlady = []  # (ts, text) – H147 `S3: náhľady – …`
        self.plagaty_vlakna = []  # (ts, vlákien, jadrá prítomné, zapnuté) – H147/H149
        self.plagaty_nahlad_nejde = []  # (ts, skupina, dôvod) – H147 náhľady servera odmietnuté
        self.s3_token_zdroj = []  # (ts, zdroj) – H153 `S3: token obnovený (zdroj=…)`
        self.s3_zamok = []  # ts – H156 `S3: čakám na zámok tokenov`
        self.s3_skuska_vlakno = []  # ts – H153 skúška spojenia, vlákno S3 už beží
        self.s3_odhlasenie = []  # (ts, dôvod) – H156: treba nové párovanie
        self.s3_odhlasenie_vlastnik = []  # (ts, text) – odhlásenie z ponuky (nie chyba)
        self.s3_parovanie = []  # ts – párovanie schválené
        self.s3_koniec_procesu = []  # (ts, text) – obnova tokenu pri konci Domova
        self.s3_panika = []  # (ts, text) – H156 vlákno S3 skončilo po panike
        self.titulky = []  # (ts, druh, číslo, ms, id) – H154 (id sa nikdy nevypisuje, len počíta)

    # --- filmy
    def _novy(self, ts, zo_kontextu=False):
        k = self.kontext
        if k and sekundy(ts) - sekundy(k["ts"]) > 120:
            k = None
        f = Film(len(self.filmy) + 1, k["ts"] if (zo_kontextu and k) else ts, k)
        self.filmy.append(f)
        self.otvoreny = f
        self.kontext = None  # kontext patrí tomuto filmu
        for e in self.cakajuce:
            e[1] = f.cislo
        self.cakajuce = []
        return f

    def _zavri(self, ts):
        if self.otvoreny:
            self.otvoreny.koniec = ts
            self.posledny = self.otvoreny
            self.posledny_koniec = ts
            self.otvoreny = None

    def _kontext_plati(self, ts):
        return self.kontext is not None and sekundy(ts) - sekundy(self.kontext["ts"]) <= 120

    def film_pre(self, ts, otvor=False, vpred=False):
        """Film, ku ktorému riadok patrí: otvorený, inak naposledy zavretý do 10 s (riadky po FILM_VYSLEDOK),
        inak pri `otvor` nový (film bez riadka FILM – napr. chyba pri otváraní stanice). `vpred` – riadok otvárajúcej
        sa stanice (HLS, jazyk) po konci predošlej: `CAKA` – číslo dostane pri otvorení ďalšieho filmu."""
        if self.otvoreny:
            return self.otvoreny
        if otvor and self._kontext_plati(ts):
            return self._novy(ts, zo_kontextu=True)
        if vpred and self._kontext_plati(ts):
            return CAKA
        if self.posledny and self.posledny_koniec and sekundy(ts) - sekundy(self.posledny_koniec) <= 10:
            return self.posledny
        if otvor:
            return self._novy(ts)
        return None

    # --- hlavný rozbor
    def riadok(self, ts, t):
        if t.startswith("FILM"):
            return self._film(ts, t)
        if t.startswith("strážca: chladné prehrávanie"):
            return self._strazca(ts, t)
        if t.startswith("S3_PRIEBEH "):
            p = polia(t)
            f = self.film_pre(ts)
            u = p.get("udalost")
            # H160: dĺžka pauzy = od `pause` po ďalšiu udalosť (progress, stop) – aj pre verzie pred H136
            if self.pauza_s3_od and u != "pause":
                od_ts, cf = self.pauza_s3_od
                self.pauzy_s3_dlzky.append((od_ts, cf, sekundy(ts) - sekundy(od_ts), bezpecne_slovo(u or "?")))
                self.pauza_s3_od = None
            if u == "pause":
                if f:
                    f.pauzy_s3 += 1
                if not self.pauza_s3_od:
                    self.pauza_s3_od = (ts, f.cislo if f else None)
            return
        if t.startswith("HLS: ") or t.startswith("TS: "):
            return self._hls(ts, t)
        if t.startswith("HLS_ZVUK_PRED_OBRAZOM "):
            # H148: samostatný zvuk pred prvým obrazom zahodený (štart stanice, posun) – rozdiel časov v ms
            return self._udalost(self.zvuk_hls, ts, self.film_pre(ts, vpred=True), "pred_obrazom",
                                 cele(polia(t).get("rozdiel_ms")))
        if t.startswith("IPTV"):
            return self._iptv(ts, t)
        if t.startswith("SETRIC zaciatok") or t.startswith("SETRIC koniec"):
            # H145: šetrič Domova na menšej rovine (`setric_rovina.rs`)
            self.setric.append((ts, "zaciatok" if t.startswith("SETRIC zaciatok") else "koniec", polia(t)))
            return
        if t.startswith("PANIKA vlákno"):
            # H156: `TV PANIKA vlákno <meno> – <súbor:riadok>` – len meno vlákna a meno súboru kódu s riadkom
            m = re.match(r"PANIKA vlákno (\S+)", t)
            miesto = re.search(r"([A-Za-z0-9_\-]+\.rs):(\d+)", t)
            self.pady.append((ts, f"PANIKA vlákno {bezpecne_slovo(m.group(1) if m else '?')} – "
                                  f"{miesto.group(1) + ':' + miesto.group(2) if miesto else '?'}"))
            return
        if t.startswith("S3"):
            return self._s3(ts, t)
        if t.startswith("PRUD_ZVUK_VOLBA"):
            return
        if t.startswith("CEC_CISLICA"):
            p = polia(t)
            self.cec.append((ts, p))
            return
        if t.startswith("DOMOV_POKOJ"):
            self.domov_pokoj.append((ts, polia(t), t))
            return
        if t.startswith("PLAGATY "):
            self.plagaty.append((ts, polia(t)))
            return
        if t.startswith("vstup ("):
            return self._vstup(ts, t)
        if t.startswith("plagáty: "):
            m = re.match(
                r"plagáty: (\d+) ks \(.*?zo siete (\d+)(?:, chyby (\d+))?\), priemer (\d+) ms, najdlhšie (\d+) ms", t
            )
            if m:
                ks, siet, ch, pr, na = m.groups()
                self.plagaty_davky.append((ts, int(ks), int(siet), int(pr), int(na), int(ch or 0)))
            # H147/H149: `plagáty: RAM … ; vlakien=3 (jadrá prítomné 4, zapnuté 1)` pri štarte služby
            m = re.search(r"vlakien=(\d+) \(jadrá prítomné (\d+|\?), zapnuté (\d+)\)", t)
            if m:
                self.plagaty_vlakna.append((ts, m.group(1), m.group(2), m.group(3)))
            # H147: `plagáty: <skupina> – zmenšené zo servera nejdú (HTTP 403 …) – ďalej len originály …` (aj z karty:
            # `… nejdú (z karty: …, pred N h) – len originály`); nie súhrn dávky `…; zmenšené zo servera nejdú N (…)`
            m = re.match(r"plagáty: (\S+) – zmenšené zo servera nejdú \((.*?)\) – (?:ďalej )?len originály", t)
            if m:
                self.plagaty_nahlad_nejde.append((ts, bezpecne_slovo(m.group(1)), bezpecny_text(m.group(2), 80)))
            return self._siet(ts, t)
        if t.startswith("štart Domova") or t.startswith("návrat (Domov)") or t.startswith("Domov: pomalé"):
            self.domov_cas.append((ts, t))
            return
        if "reštart do verzie" in t:
            m = VERZIA.search(t)
            if m:
                self.verzie.append((ts, m.group(1)))  # ohlásený reštart po aktualizácii – nie porucha
            return
        if "aktualizácia" in t and "pripravená" in t:
            return  # ten istý reštart ohlási „reštart do verzie“
        if "riadený reštart" in t:
            # H196 D3: Domov požiadal o riadený reštart (opustený prehrávač v stave D) – dôvod do reštartov
            self.restarty.append((ts, bezpecny_text(t)))
            return
        if "bez ohláseného reštartu" in t:
            # „spustila sa bez ohláseného reštartu, predošlá správa pred N min“ / „znova sa spustila N s po predošlej
            # správe bez ohláseného reštartu“ (A3b) – pád, strážny časovač alebo napájanie
            m = re.search(r"pred (\d+) min|spustila (\d+) s po", t)
            kedy = (f", predošlá správa pred {m.group(1)} min" if m and m.group(1)
                    else f", {m.group(2)} s po predošlej správe" if m else "")
            self.restarty.append((ts, f"spustila sa bez ohláseného reštartu{kedy} – pád, strážny časovač alebo "
                                      "napájanie"))
            return
        if re.search(r"(?i)\bpanic|panik", t):
            self.pady.append((ts, bezpecny_text(t)))
            return
        if "neskončil" in t or "(poistka)" in t:
            self.poistky.append((ts, bezpecny_text(t)))
        self._siet(ts, t)

    def _siet(self, ts, t):
        for druh, vzor in (
            ("sieť nedostupná", "sieť nedostupná"),
            ("sieť alebo server nedostupný", "sieť alebo server nedostupný"),
            ("Network unreachable", "Network unreachable"),
            ("čas vypršal", "čas vypršal"),
        ):
            if vzor in t:
                zdroj = t.split(":", 1)[0] if ":" in t[:20] else "?"
                self.siet_chyby.append((ts, druh, bezpecne_slovo(zdroj)))
                return

    def _strazca(self, ts, t):
        m = re.match(r"strážca: chladné prehrávanie – strop (\d+) MHz, jadrá (\d+) \((.*)\)$", t)
        if not m:
            return
        strop, jadra, dovod = int(m.group(1)), int(m.group(2)), bezpecny_text(m.group(3), 100)
        f = self.film_pre(ts)  # aj „koniec filmu – normál“ po FILM_VYSLEDOK patrí filmu, ktorý skončil
        if f:
            f.strazca.append((ts, strop, jadra, dovod))
        self.strazca_druhy.append((ts, f.cislo if f else None, druh_zmeny_strazcu(m.group(3))))  # druh z celého textu
        if dovod.startswith("zhoršenie"):
            self.zhorsenia.append((ts, f.cislo if f else None, strop, jadra, dovod))
        elif dovod.startswith("zvýšenie nepomohlo"):
            self.nepomohlo.append((ts, f.cislo if f else None, dovod))

    def _film(self, ts, t):
        tag = t.split(" ", 1)[0]
        p = polia(t)
        if tag == "FILM_OBRAZOVKA":
            if self.otvoreny and self.otvoreny.film is not None:
                self._zavri(ts)
            f = self.otvoreny or self._novy(ts)
            f.obrazovka = p
            self.obrazovky.append((ts, f.cislo, p))
            return
        if tag == "FILM":
            if self.otvoreny and self.otvoreny.film is not None:
                self._zavri(ts)
            f = self.otvoreny or self._novy(ts)
            f.film = p
            sub = p.get("subor", "")
            if sub == "s3":
                f.zdroj = "S3"
            elif sub == "prud":
                if f.zdroj not in ("IPTV", "IPTV VOD"):
                    f.zdroj = "IPTV"
            else:
                f.zdroj = "súbor"  # meno súboru sa nevypisuje (môže byť titul)
            return
        if tag == "FILM_VYSLEDOK":
            f = self.otvoreny or self.film_pre(ts, otvor=True)
            if f is self.posledny and self.otvoreny is None:
                f = self._novy(ts)  # VYSLEDOK bez začiatku – nový záznam
            f.vysledok = p
            self._zavri(ts)
            return
        f = self.film_pre(ts, otvor=tag in ("FILM_CHYBA", "FILM_SIET", "FILM_BRANA", "FILM_DEKODER", "FILM_TEPLO"))
        cf = f.cislo if f else None
        if tag == "FILM_TEPLO":
            if p.get("cast") == "celok":
                f.celok = p
            else:
                f.useky.append((ts, p))
        elif tag == "FILM_CPU":
            f.cpu.append((ts, p))
        elif tag == "FILM_CHLAD":
            if f:
                f.chlad.append((ts, p))
        elif tag == "FILM_SIET":
            f.siet = p
        elif tag == "FILM_ZVUK":
            if f and "cesta" in p:
                f.cesta_zvuku = p
            elif f and "vyber" in p:
                # H408: výber zvuku pri štarte – nie súhrn zvuku z konca filmu (ten je `zariadenie=…`)
                f.vyber_zvuku = p
            elif f:
                f.zvuk = p
        elif tag == "FILM_ZVUK_HLADUJE":
            if f:
                f.hlad.append((ts, p))
            self.zvuk_hls.append([ts, cf, "hladuje", p])
        elif tag == "FILM_ZVUK_OBNOVENY":
            if f:
                f.obnovene.append((ts, p))
            self.zvuk_hls.append([ts, cf, "obnoveny", p])
        elif tag == "FILM_CHYBA":
            text = bezpecny_text(t[len("FILM_CHYBA"):].strip())
            f.chyby.append((ts, text))
            self.film_chyby.append((ts, cf, text))
        elif tag == "FILM_UPOZORNENIE":
            text = bezpecny_text(t[len("FILM_UPOZORNENIE"):].strip(), 80)
            if f:
                f.upozornenia.append((ts, text))
            self.film_upozornenia.append((ts, cf, text))
        elif tag == "FILM_SPANOK":
            self.spanok.append((ts, cf, p))
        elif tag == "FILM_DRZANIE":
            druh = t.split(" ")[1] if " " in t else "?"
            self.drzanie.append((ts, cf, bezpecne_slovo(druh), p))
        elif tag in ("FILM_POSUN", "FILM_POSUN_UDAJE", "FILM_POSUN_ZLYHAL", "FILM_PRETACANIE", "FILM_POSUN_OBRAZ",
                     "FILM_POSUN_KOPIA", "FILM_POSUN_CISTY", "FILM_ZASEKNUTIE"):
            self.posuny.append((ts, cf, tag, p))
        elif tag == "FILM_BRANA":
            if f:
                f.brana.append((ts, p))
            if p.get("dovod") == "posun":
                self.posuny.append((ts, cf, "FILM_BRANA", p))
            elif p.get("dovod") in ("bez_obrazu", "nespojitost") and "druh" not in p:
                self.brana_bez_obrazu.append((ts, cf, p))
            elif p.get("dovod") == "nespojitost":
                self.brana_bez_obrazu.append((ts, cf, p))
        elif tag == "FILM_ZACIATOK_OBRAZU":
            m = re.search(r"vzorky=(\S*)", t)
            self.zaciatky_obrazu.append((ts, cf, p, m.group(1) if m else ""))
            if f:
                f.zaciatok_obrazu = p
        elif tag == "FILM_START":
            # H171: rozpis štartu – otvorené, dekodér, zmena zdroja, prvá dekódovaná, prvý obraz (ms), sivé skryté
            self.film_start.append((ts, cf, p))
        elif tag == "FILM_CISTY_ZACIATOK":
            # H171/H176: sivé snímky dekodéra skryté na začiatku stanice, dôvod otvorenia a čas čítania dmabuf
            self.cisty_zaciatok.append((ts, cf, p))
        elif tag == "FILM_SW":
            if f:
                f.sw.append((ts, p))
        elif tag == "FILM_OBNOVA":
            if f:
                f.obnova_spojenia += 1
        elif tag == "FILM_BRANA_SUHRN":
            # H148/H152: súhrn brány za film – obraz I po lehote, reštarty a chyby po ňom, lehota vypnutá
            if f:
                f.brana_suhrn = p
        elif tag == "FILM_BRANA_LEHOTA_I":
            # H152: `FILM_BRANA_LEHOTA_I vypnuta dovod=restart|chyba` – do konca prúdu len skutočný kľúč
            self.brana_lehota_i.append((ts, cf, bezpecne_slovo(p.get("dovod", "?"))))
        else:
            self.ostatne_tagy[tag] = self.ostatne_tagy.get(tag, 0) + 1

    def _udalost(self, zoznam, ts, f, *zvysok):
        """Udalosť [čas, číslo filmu, …] do zoznamu; pri `CAKA` číslo doplní otvorenie ďalšieho filmu."""
        e = [ts, f.cislo if f not in (None, CAKA) else None, *zvysok]
        if f is CAKA:
            self.cakajuce.append(e)
        zoznam.append(e)

    def _hls(self, ts, t):
        f = self.film_pre(ts, vpred=True)
        m = re.match(r"HLS: zvuk nejde (\d+) ms", t)
        if m:
            return self._udalost(self.zvuk_hls, ts, f, "nejde", int(m.group(1)))
        m = re.match(r"HLS: zvuk sa pripojil po (\d+) ms", t)
        if m:
            return self._udalost(self.zvuk_hls, ts, f, "pripojil", int(m.group(1)))
        m = re.match(r"HLS: časy zvuku a obrazu sa líšia o (-?\d+) s", t)
        if m:
            return self._udalost(self.zvuk_hls, ts, f, "lisia", int(m.group(1)))
        if t.startswith("HLS: nový zvuk má inú časovú os"):
            return self._udalost(self.zvuk_hls, ts, f, "nova_os", None)
        m = re.match(r"HLS: zvukových vydaní (\d+) \(jazyky ([^)]*)\), vybraté (\S+)", t)
        if m:
            return self._udalost(self.jazyk, ts, f, f"vydaní {m.group(1)} ({bezpecne_slovo(m.group(2))}), vybraté "
                                                    f"{bezpecne_slovo(m.group(3))}")
        m = re.match(r"(HLS|TS): zvuk prepnutý na (\S+) \((\d+/\d+)\)(.*)", t)
        if m:
            od = re.search(r"od (\d+) ms", m.group(4))
            rez = re.search(r"z rezervy (\d+) paketov", m.group(4))
            dopl = []
            if rez:
                dopl.append(f"z rezervy {rez.group(1)} paketov")
            if od:
                dopl.append(f"od {od.group(1)} ms")
            self._udalost(self.jazyk, ts, f, f"{m.group(1)} prepnutý na {bezpecne_slovo(m.group(2))} ({m.group(3)})"
                          + (", " + ", ".join(dopl) if dopl else ""))

    def _iptv(self, ts, t):
        if t.startswith("IPTV_UPOZORNENIE") or "IPTV_UPOZORNENIE" in t[:30]:
            r = t[t.find("IPTV_UPOZORNENIE") + len("IPTV_UPOZORNENIE"):].strip()
            druh = r.split(":", 1)[0] if ":" in r else r[:30]
            pocet = polia(r).get("pocet")
            self.iptv_upozornenia.append((ts, bezpecny_text(druh, 40), pocet))
            return
        m = re.match(r"IPTV: stanica (\d+) \(", t)
        if m:
            ako = "zoznam"
            if self.prepnutie_ts and sekundy(ts) - sekundy(self.prepnutie_ts) <= 3:
                ako = "šípka"
            elif self.cislo_ts and sekundy(ts) - sekundy(self.cislo_ts) <= 5:
                ako = "číslo"
            self.kontext = {"druh": "IPTV", "stanica": int(m.group(1)), "ts": ts, "ako": ako}
            return
        m = re.match(r"IPTV: stanica číslo (\d+)", t)
        if m:
            self.cislo_ts = ts
            self.iptv_cislo.append((ts, int(m.group(1))))
            return
        if t.startswith("IPTV: prepnutie stanice – prvá snímka"):
            m = re.search(r"prvá snímka (\d+) ms", t)
            if m:
                ms = int(m.group(1))
                self.prepnutia_prva.append((ts, ms))
                f = self.film_pre(ts)
                if f:
                    f.prva_snimka_prepnutia = ms
            return
        if t.startswith("IPTV: prepnutie stanice"):
            self.prepnutie_ts = ts
            return
        if t.startswith("IPTV: VOD – Uloha"):
            self.kontext = {"druh": "IPTV VOD", "ts": ts}
            self.iptv_vod.append((ts, "prehrávanie VOD"))
            return
        if t.startswith("IPTV: VOD"):
            m = re.match(r"IPTV: VOD – (Filmy|Serialy)\b", t)
            if m:
                self.vod_ts = (ts, m.group(1))
            m = re.search(r"VOD kategórie z pamäte karty – .*?, (\d+) ms", t)
            if m:
                self.iptv_vod_casy.append((ts, "kategórie z karty", int(m.group(1))))
            self.iptv_vod.append((ts, bezpecny_text(t[len("IPTV: "):], 100)))
            self._siet(ts, t)
            return
        if re.match(r"IPTV: (pamäť staníc|stanice z pamäte|obnova zo siete|načítanie|obnova staníc)", t):
            self.iptv_pamat.append((ts, bezpecny_text(t[len("IPTV: "):], 120)))
            self._siet(ts, t)
            return
        m = re.match(
            r"IPTV logá: z karty (\d+), zo siete (\d+), čakanie priemer (\d+) ms / max (\d+) ms, chýb (\d+)", t
        )
        if m:
            self.iptv_loga.append((ts,) + tuple(int(x) for x in m.groups()))
            return
        m = re.match(r"IPTV: zvuk – prepínam na (\S+) \((\d+/\d+)\)", t)
        if m:
            f = self.film_pre(ts, vpred=True)
            return self._udalost(self.jazyk, ts, f, f"IPTV prepínam na {bezpecne_slovo(m.group(1))} ({m.group(2)})")
        self._siet(ts, t)

    def _s3(self, ts, t):
        if self._s3_novy(ts, t):
            return
        m = re.match(
            r"S3: film – prehrávač spustený \(UlohaS3\((\w+), dĺžka Some\((\d+)\) ms, pokračovať Some\((\d+)\)", t
        )
        if m:
            self.kontext = {"druh": "S3", "ts": ts, "dlzka_ms": int(m.group(2)), "od_s": int(m.group(3)) // 1000}
            return
        m = re.match(r"S3: otvorenie z pamäte (\d+|\?) ms · obnova zo servera (?:(\d+) ms|zlyhala po (\d+) ms)", t)
        if m:
            if m.group(1) != "?":
                self.s3_casy.append((ts, "otvorenie z pamäte", int(m.group(1))))
            if m.group(2):
                self.s3_casy.append((ts, "obnova zo servera", int(m.group(2))))
            else:
                self.s3_casy.append((ts, "obnova zo servera – zlyhala", int(m.group(3))))
            return
        m = re.match(r"S3: otvorenie (?:z pamäte )?(\d+) ms \(", t)
        if m:
            return  # rozpis toho istého otvorenia
        m = re.match(r"S3: detail z pamäte (\d+) ms(?: · doplnené zo servera (\d+) ms)?", t)
        if m:
            self.s3_casy.append((ts, "detail z pamäte", int(m.group(1))))
            if m.group(2):
                self.s3_casy.append((ts, "detail doplnený zo servera", int(m.group(2))))
            return
        m = re.match(r"S3: detail vopred \(id skryté\) · (\d+) ms", t)
        if m:
            self.s3_casy.append((ts, "detail vopred", int(m.group(1))))
            return
        m = re.match(r"S3: domov(?: \(predohrev\))? – (\d+) ms po údaje", t)
        if m:
            self.s3_casy.append((ts, "domov – údaje zo servera", int(m.group(1))))
            return
        if t.startswith("S3: náhodný výber – z "):
            self.s3_casy.append((ts, "náhodný výber (bez času)", None))
            return
        # H172/H181 (d2): návrhy Náhodného výberu – zásobník server (prvá strana pri OK) alebo RAM, čas od príkazu
        m = re.match(r"S3: náhodný výber – .* · zásobník (server|RAM) · .* · za (\d+) ms \(strán (\d+)", t)
        if m:
            self.s3_casy.append((ts, f"náhodný výber – zásobník {m.group(1)}", int(m.group(2))))
            return
        m = re.match(r"S3: náhodný výber – zásobník hotový: .*\(posledná strana za (\d+) ms\)", t)
        if m:
            self.s3_casy.append((ts, "náhodný výber – zásobník hotový (posledná strana na pozadí)", int(m.group(1))))
            return
        if t.startswith("S3: náhodný výber – zber na pozadí"):
            druh = "teplo" if "teplá" in t else "chyba" if "chyba" in t else "iné"
            self.s3_casy.append((ts, f"náhodný výber – zber na pozadí: {druh}", None))
            return
        if "token obnovený" in t or "obnova tokenu" in t:
            m = re.search(r"platil ešte (\d+) s", t)
            zlyhala = "zlyhala" in t
            self.s3_token.append((ts, int(m.group(1)) if m else None, zlyhala))
            return
        self._siet(ts, t)

    def _s3_novy(self, ts, t):
        """H160: riadky S3 z 9. 12. – náhľady (H147), tokeny a párovanie (H153, H156), titulky (H154). `True` = riadok
        spracovaný. Id titulkov (`emb_…`, `ext_…`) sa nikdy nevypisuje – len počíta."""
        if t.startswith("S3: titulky "):
            return self._titulky(ts, t)
        if t.startswith("S3: náhľady – "):
            r = t[len("S3: náhľady – "):]
            m = re.match(r"šírky (\d+) \((\d+)–(\d+)\)", r)
            if m:
                text = f"šírky {m.group(1)} ({m.group(2)}–{m.group(3)})"
            elif r.startswith("žiadne"):
                text = "žiadne" + (" (server pole image_widths neposlal)" if "image_widths" in r else "")
            elif "/setup nedostupné" in r:
                d = re.search(r"nedostupné \((.*?)\) →", r)
                text = f"/setup nedostupné ({bezpecny_text(d.group(1), 40) if d else '?'}) → sondovanie"
            elif "bez poľa image_widths" in r:
                text = "/setup bez poľa image_widths → sondovanie"
            else:
                text = bezpecny_text(r, 60)
            self.s3_nahlady.append((ts, text))
            return True
        m = re.match(r"S3: token obnovený \(zdroj=(\w+)\)", t)
        if m:
            self.s3_token_zdroj.append((ts, bezpecne_slovo(m.group(1))))
            return True
        if t.startswith("S3: čakám na zámok tokenov"):
            self.s3_zamok.append(ts)
            return True
        if t.startswith("S3: skúška spojenia – vlákno S3 už beží"):
            self.s3_skuska_vlakno.append(ts)
            return True
        if t.startswith("S3: párovanie schválené"):
            self.s3_parovanie.append(ts)
            return True
        if t.startswith("S3: odhlásené – adresa servera ostáva") or t.startswith("S3: odhlásiť"):
            self.s3_odhlasenie_vlastnik.append((ts, "odhlásenie v Nastaveniach S3"))
            return True
        if t.startswith("S3: koniec procesu – "):
            if "ešte beží" in t:
                m = re.search(r"po (\d+) s ešte beží", t)
                text = f"obnova tokenu po {m.group(1) if m else '?'} s ešte bežala – na karte môže ostať značka"
            elif "dobehla" in t:
                m = re.search(r"\((\d+) ms\)", t)
                text = f"obnova tokenu dobehla a uložila sa ({m.group(1) if m else '?'} ms)"
            else:
                text = bezpecny_text(t[len("S3: koniec procesu – "):], 80)
            self.s3_koniec_procesu.append((ts, text))
            return True
        if "(panika)" in t and t.startswith("S3: vlákno S3 skončilo"):
            self.s3_panika.append((ts, "vlákno S3 skončilo po panike" + (" – spúšťam nové" if "spúšťam" in t else "")))
            return True
        # H156: prečo treba nové párovanie – dôvod presne (pád uprostred obnovy ≠ server odmietol)
        if t.startswith("S3: pád uprostred obnovy"):
            self.s3_odhlasenie.append((ts, "pád uprostred obnovy tokenu (značka na karte)"))
            return True
        if t.startswith("S3: odpoveď na obnovu tokenu sa stratila"):
            self.s3_odhlasenie.append((ts, "odpoveď na obnovu tokenu sa stratila alebo je neistá"))
            return True
        m = re.match(r"S3: server odmietol obnovovací token \(([^)]*)\)", t)
        if m:
            kod = bezpecne_slovo(m.group(1).replace(" ", "_"))
            self.s3_odhlasenie.append((ts, f"server odmietol obnovovací token ({kod})"))
            return True
        if "treba nové párovanie" in t:
            # následok (priebeh, obnova, otvorenie) – len začiatok riadka po „ (“ alebo „ – “, bez adries
            co = re.split(r" \(| – ", t[len("S3: "):], maxsplit=1)[0]
            self.s3_odhlasenie.append((ts, "následok: " + bezpecny_text(co, 50)))
            return True
        return False

    def _titulky(self, ts, t):
        """H154: `S3: titulky <id> – už sa sťahujú / 2 sťahovania bežia / miesto voľné / server neodpovedal / N kB za
        M ms / chyba (…)`; `S3: titulky pre prehrávač (…)` – odovzdané prehrávaču."""
        if t.startswith("S3: titulky pre prehrávač"):
            b = re.search(r"(\d+) B\)", t)
            self.titulky.append((ts, "pre prehrávač", int(b.group(1)) // 1024 if b else None, None, None))
            return True
        if t.startswith("S3: titulky sa nezapísali"):
            self.titulky.append((ts, "nezapísali sa", None, None, None))
            return True
        m = re.match(r"S3: titulky (\S+) – (.*)", t)
        if not m:
            return False
        ident, r = m.group(1), m.group(2)
        cislo_, ms = None, None
        if "vynechan" in r:
            druh = "VYNECHANÉ"  # pred H154: „priveľa sťahovaní naraz, vynechané“
        elif r.startswith("už sa sťahujú"):
            druh = "už sa sťahujú (bez druhého)"
        elif re.match(r"\d+ sťahovania bežia", r):
            druh = "čaká na miesto"
        elif r.startswith("miesto voľné"):
            druh = "miesto voľné – spustené"
        elif r.startswith("server neodpovedal"):
            s = re.search(r"za (\d+) s", r)
            cislo_ = int(s.group(1)) if s else None
            druh = "server neodpovedal – opakuje" if "ešte raz" in r else "server neodpovedal – bez opakovania"
        elif r.startswith("už nie sú zvolené"):
            druh = "už nie sú zvolené"
        elif re.match(r"\d+ kB", r):
            k = re.match(r"(\d+) kB(?: za (\d+) ms)?", r)
            cislo_ = int(k.group(1))
            ms = int(k.group(2)) if k.group(2) else None
            druh = "stiahnuté"
        elif r.startswith("chyba"):
            d = re.search(r"chyba \((.*)\)", r)
            druh = "chyba: " + bezpecny_text(d.group(1) if d else "?", 50)
        else:
            druh = bezpecny_text(r, 50)
        self.titulky.append((ts, druh, cislo_, ms, ident))
        return True

    def _vstup(self, ts, t):
        m = re.match(r"vstup \(([^)]*)\): (kláves|pokoj|stlačenie) → (?:obraz|správca systému) (\d+) ms(.*)", t)
        if not m:
            return
        kontext = bezpecny_text(m.group(1), 40)
        druh = "stlačenie → KLÍČ" if m.group(2) == "stlačenie" else m.group(2)
        ms = int(m.group(3))
        self.vstup.setdefault((kontext, druh), []).append(ms)
        u = re.search(r"· údaje po (\d+) ms", m.group(4))
        if u:
            self.udaje_po.append((ts, kontext, int(u.group(1)), ms))
        # H120: VOD Filmy/Seriály – obraz po prepnutí sekcie (riadok `IPTV: VOD – Filmy` tesne pred ním)
        if self.vod_ts and kontext.startswith("IPTV") and sekundy(ts) - sekundy(self.vod_ts[0]) <= 2:
            self.iptv_vod_casy.append((ts, self.vod_ts[1], ms))
            self.vod_ts = None


# ---------------------------------------------------------------------------------------------- H127: začiatok obrazu


def vzorky_obrazu(text):
    """`0:120/128/136/1,500:…o,…` → [(ms, y5, y50, y95, s, osd) | (ms, None…, chyba)]."""
    out = []
    for kus in text.split(","):
        if ":" not in kus:
            continue
        ms, v = kus.split(":", 1)
        if v.startswith("chyba"):
            out.append((cele(ms), None, None, None, None, False, True))
            continue
        osd = v.endswith("o")
        casti = v.rstrip("o").split("/")
        if len(casti) != 4:
            continue
        y5, y50, y95, s = (cele(x) for x in casti)
        out.append((cele(ms), y5, y50, y95, s, osd, False))
    return out


# H171 (bod 36 – „tenký biely pásik úplne hore“): prahy [H] – vzorka má pásik v snímke dekodéra, keď je medián
# jasu prvých dvoch riadkov (`hore=`) aspoň 200 a aspoň o 80 kódov nad mediánom celej snímky (y50)
PASIK_HORE_JAS = 200
PASIK_HORE_NAD_Y50 = 80


def pasik_hore(vzorky, hore_text):
    """`hore=128,235,-,…` k vzorkám v rovnakom poradí → (vzoriek s pásikom, platných vzoriek, text hodnôt);
    bez poľa `hore` (verzia pred H171) → None."""
    if hore_text is None:
        return None
    hodnoty = hore_text.split(",") if hore_text else []
    s_pasikom = platnych = 0
    for v, h in zip(vzorky, hodnoty):
        jas = cele(h)
        if v[6] or jas is None or v[2] is None:
            continue
        platnych += 1
        if jas >= PASIK_HORE_JAS and jas - v[2] >= PASIK_HORE_NAD_Y50:
            s_pasikom += 1
    return s_pasikom, platnych, hore_text


# prahy [H] k pravidlám `zaciatok_obrazu.rs`: „s blízko 0“ = sýtosť najviac 4; „y5 vysoko“ = nad 40; „úzke y5–y95“ =
# rozpätie pod 64 kódov; čierna snímka (y50 pod 40) nie je sivá
SIVA_SYTOST = 4
SIVA_Y5 = 40
SIVA_ROZPATIE = 64
CIERNA_Y50 = 40


def je_siva(v):
    _, y5, y50, y95, s, _, chyba = v
    if chyba or None in (y5, y50, y95, s):
        return False
    return s <= SIVA_SYTOST and y50 >= CIERNA_Y50 and (y5 > SIVA_Y5 or (y95 - y5) < SIVA_ROZPATIE)


def vyhodnot_zaciatok(hlavna, vzorky):
    """Verdikt podľa pravidiel H127 (`sklenik/klic/src/zaciatok_obrazu.rs`, „Ako čítať“)."""
    if not vzorky:
        return "bez vzoriek"
    if any(v[6] for v in vzorky):
        return "vzorky sa nedali prečítať (chyba) – bez záveru"
    sive = [je_siva(v) for v in vzorky]
    osd_zac = [v[0] for v in vzorky if v[5] and (v[0] or 0) <= 3000]
    casti = []
    if all(sive):
        casti.append("všetky vzorky sivé (sivá scéna alebo dekodér) – bez záveru")
    elif sive[0]:
        posledna = max(v[0] for v, s in zip(vzorky, sive) if s)
        prva_dobra = min(v[0] for v, s in zip(vzorky, sive) if not s)
        casti.append(f"DEKODÉR – sivé prvé snímky (do {posledna} ms, normálne od {prva_dobra} ms)")
    elif any(sive):
        casti.append("sivá vzorka až neskôr (scéna?) – bez záveru")
    if osd_zac:
        casti.append(f"OSD nad videom pri začiatku ({', '.join(str(x) for x in osd_zac)} ms)")
    if not casti:
        if hlavna in ("vypnuta", "priehladna", "pod_videom", "ostava"):
            casti.append(f"obraz z krabičky v poriadku (hlavná rovina {hlavna}, bez OSD) – sivý nádych, ak bol, "
                         "robí TELEVÍZOR")
        else:
            casti.append("vzorky normálne, stav hlavnej roviny neznámy – skôr televízor")
    return "; ".join(casti)


# ---------------------------------------------------------------------------------------------- výpis


def zluc_useky(useky, najviac=12):
    """Úseky FILM_TEPLO (po 30 s) – pri dlhom filme zlúčené po k za sebou (súčty, min/max)."""
    if len(useky) <= najviac:
        skupiny = [[u] for u in useky]
    else:
        k = math.ceil(len(useky) / najviac)
        skupiny = [useky[i:i + k] for i in range(0, len(useky), k)]
    out = []
    for s in skupiny:
        ps = [p for _, p in s]

        def suma(kluc):
            h = [cele(p.get(kluc)) for p in ps]
            h = [x for x in h if x is not None]
            return sum(h) if h else None

        tmin = [rozsah(p.get("teplota"))[0] for p in ps]
        tmax = [rozsah(p.get("teplota"))[1] for p in ps]
        tmin = [x for x in tmin if x is not None]
        tmax = [x for x in tmax if x is not None]
        takty = [p.get("takt_mhz", "").split("/") for p in ps]
        priem = [cislo(t[1]) for t in takty if len(t) == 3]
        maxi = [cislo(t[2]) for t in takty if len(t) == 3]
        priem = [x for x in priem if x is not None]
        maxi = [x for x in maxi if x is not None]
        jad = [cele(dvojica(p.get("jadier"))[0]) for p in ps]
        jad = [x for x in jad if x is not None]
        cpu = [cislo(p.get("cpu_pct")) for p in ps]
        cpu = [x for x in cpu if x is not None]
        hl = [cislo(p.get("hlavne_pct")) for p in ps]
        hl = [x for x in hl if x is not None]
        out.append({
            "ts": s[0][0], "ts_do": s[-1][0], "n": len(s),
            "teplota": (min(tmin) if tmin else None, max(tmax) if tmax else None),
            "takt": (sum(priem) / len(priem) if priem else None, max(maxi) if maxi else None),
            "jadra": min(jad) if jad else None,
            "zobrazenych": suma("zobrazenych"), "dekodovanych": suma("dekodovanych"),
            "vynechanych": suma("vynechanych"), "bez_snimky": suma("bez_snimky"),
            "pauza": sum(1 for p in ps if p.get("pauza") == "ano"),
            "dekod_zvuku_ms": suma("dekod_zvuku_ms"), "cpu_pct": max(cpu) if cpu else None,
            "hlavne_pct": max(hl) if hl else None, "kol": suma("kol"),
        })
    return out


def vlakna_filmu(cpu):
    """Súčet `vlakna=` zo všetkých FILM_CPU filmu: [(meno, ms, ms_jadra)] zoradené."""
    sucet = {}
    spolu = 0
    for _, p in cpu:
        spolu += cele(p.get("cpu_ms")) or 0
        for meno, ms, jadro in re.findall(r"([^/:]+):(\d+):(\d+)", p.get("vlakna", "")):
            m = bezpecne_slovo(meno)
            a, b = sucet.get(m, (0, 0))
            sucet[m] = (a + int(ms), b + int(jadro))
    return sorted(((m, a, b) for m, (a, b) in sucet.items()), key=lambda x: -x[1]), spolu


def vypis(r, krabicka, den, zac, kon, verzia, n_krabicky, n_okna):
    o = []
    o.append(f"# Rozbor skúšky – krabička {krabicka}, {den} {zac[11:16]}–{kon[11:16]}")
    o.append("")
    o.append(f"- riadkov krabičky v okne: {n_okna} (v súbore spolu {n_krabicky})")
    if verzia:
        o.append(f"- verzia KLÍČa pred oknom: {verzia[1]} (reštart {verzia[0]})")
    for ts, v in r.verzie:
        o.append(f"- reštart do verzie {v} v okne: {hm(ts)}")
    filmy = r.filmy
    tep = [x for f in filmy for x in f.teplota() if x is not None]
    if tep:
        o.append(f"- teplota počas filmov a staníc: {ds(min(tep))}–{ds(max(tep))} °C")
    o.append(f"- filmov a staníc: {len(filmy)} (S3 {sum(1 for f in filmy if f.zdroj == 'S3')}, IPTV "
             f"{sum(1 for f in filmy if (f.zdroj or '').startswith('IPTV'))}, súbor "
             f"{sum(1 for f in filmy if f.zdroj == 'súbor')})")
    o.append("- [F] = čísla z denníka; vyhodnotenia (verdikt H127, prahy) sú [H] podľa pravidiel v kóde")
    o += kluc_fakty(r, filmy)
    o.append("")

    # 1. filmy a stanice
    o.append("## 1. Filmy a stanice")
    o.append("")
    riadky = []
    for f in filmy:
        fp = f.film or {}
        vy = f.vysledok or {}
        tmin, tmax = f.teplota()
        dlzka = vy.get("cas_s")
        riadky.append([
            f.cislo, hm(f.zaciatok), f.nazov_zdroja() + (f" ({f.ako})" if f.ako and f.ako != "zoznam" else ""),
            fp.get("tok", "–"), fp.get("video", "–"), fp.get("fps", "–").replace("?", "–"),
            vy.get("prvy_obraz_ms", "–").replace("-", "–"),
            ds(cislo(dlzka)) if dlzka else "–", f.vysledok_text(),
            f"{ds(tmin)}–{ds(tmax)}", f.takt(), f.jadra(), f.snimky(),
        ])
    o += tabulka(["#", "začiatok", "zdroj", "tok", "rozmer", "fps", "prvý obraz ms", "dĺžka s", "výsledok",
                  "teplota °C", "takt MHz min/priem/max", "jadrá min", "zobr./dek., vyn."], riadky)
    o.append("")
    o += vypis_strazcu(r, filmy)
    for f in filmy:
        o += vypis_filmu(f)

    # 2. pauzy a spánok dekodéra
    o.append("## 2. Pauzy, spánok dekodéra, posuny")
    o.append("")
    pauzy = [(f.cislo, f.pauzy_s3, sum(1 for _, p in f.useky if p.get("pauza") == "ano")) for f in filmy
             if f.pauzy_s3 or any(p.get("pauza") == "ano" for _, p in f.useky)]
    if pauzy:
        o.append("- pauzy: " + "; ".join(f"film {c}: S3_PRIEBEH pause {n}×, úsekov s pauza=ano {u}"
                                         for c, n, u in pauzy))
        o.append("")
    if r.pauzy_s3_dlzky:
        d = [x[2] for x in r.pauzy_s3_dlzky]
        dlhe = [x for x in r.pauzy_s3_dlzky if x[2] > 60]
        o.append(f"- dĺžka pauz S3 (S3_PRIEBEH pause → ďalšia udalosť): {len(d)}×, p50/max {p50(d)}/{cs(max(d))} s; "
                 f"nad 60 s {len(dlhe)}×" + (" (" + ", ".join(f"{hm(ts)} film {cf or '–'} {cs(s)} s → {u}"
                                                            for ts, cf, s, u in dlhe[:8]) + ")" if dlhe else ""))
        o.append("")
    riadky = []
    for ts, cf, p in r.spanok:
        if "uspany" in p:
            if p["uspany"] == "ano":
                d = (f"uspaný po {p.get('po_ms', '?')} ms, kópia {p.get('kopia_ms', '?')} ms, OSD {p.get('osd', '?')}, "
                     f"hlavná {bezpecne_slovo(p.get('hlavna', '?'))}, zdroj {bezpecne_slovo(p.get('zdroj', '?'))}")
            else:
                d = f"NEUSPANÝ – dôvod {bezpecny_text(p.get('dovod', '?'), 60)}"
        elif "prebudenie" in p:
            d = (f"prebudenie {bezpecne_slovo(p['prebudenie'])}, spal {p.get('spal_ms', '?')} ms, "
                 f"zdroj {bezpecne_slovo(p.get('zdroj', '?'))}")
        elif "obnova_ms" in p:
            d = f"obnova {p['obnova_ms']} ms (prebudenie → prvá nová snímka)"
        elif "posun" in p:
            d = f"posun po spánku – chyba, obraz {bezpecne_slovo(p.get('obraz', '?'))}"
        else:
            d = "?"
        riadky.append([hm(ts), cf or "–", "FILM_SPANOK", d])
    for ts, cf, druh, p in r.drzanie:
        if druh == "vyprsalo":
            d = (f"lehota vypršala – druh {bezpecne_slovo(p.get('druh', '?'))}, {p.get('ms', '?')} ms, "
                 f"vypnuté {p.get('vypnute', '?')}")
        elif druh == "upratanie":
            d = f"upratanie – na rovine ostala snímka: {bezpecne_slovo(p.get('snimka', '?'))}"
            if p.get("snimka") == "kopia":
                d += " (kópia po spánku dekodéra – H141)"
        elif druh == "cudzia_snimka":
            d = (f"cudzia snímka vypnutá {bezpecne_slovo(p.get('vypnute', '?'))} (dôvod "
                 f"{bezpecne_slovo(p.get('dovod', '?'))})")
        else:
            d = f"{druh} {bezpecny_text(' '.join(f'{k}={v}' for k, v in p.items()), 60)}"
        riadky.append([hm(ts), cf or "–", "FILM_DRZANIE", d])
    riadky.sort(key=lambda x: x[0])
    o += tabulka(["čas", "film", "riadok", "fakty"], riadky)
    if not riadky:
        o.append("- FILM_SPANOK, FILM_DRZANIE: žiadne")
    obnovy = [cele(p.get("obnova_ms")) for _, _, p in r.spanok if "obnova_ms" in p]
    obnovy = [x for x in obnovy if x is not None]
    if obnovy:
        o.append(f"- obnova po spánku (p50/p95/max ms): {p50_p95_max(obnovy)}")
    o.append("")
    riadky = []
    for ts, cf, tag, p in r.posuny:
        if tag == "FILM_POSUN":
            c, od = cele(p.get("ciel_ms")), cele(p.get("od_ms"))
            if c is not None and od is not None:
                d = ("návrat na to isté miesto (pauza)" if c == od
                     else f"z {ds(od / 1000, 0)} s na {ds(c / 1000, 0)} s (skok {ds((c - od) / 1000, 0)} s)")
            else:
                d = "?"
            d += f", stlačení {p.get('stlaceni', '?')}"
            if p.get("kopia_ms") not in (None, "-"):
                d += f", kópia snímky {p.get('kopia_ms')} ms"
            # H195: pretáčanie na blízku kľúčovú snímku (do 1 s od cieľa) alebo presný posun
            if p.get("sposob") == "kluc" and p.get("blizko") not in ("ano", "nie"):
                # H196 D5: vlákno siete posun ešte nedokončilo – čas kľúča neznámy
                d += ", na kľúč (čas kľúča neznámy – vlákno siete ešte posúvalo)"
            elif p.get("sposob") == "kluc":
                d += (f", na kľúč {p.get('kluc_ms', '?')} ms"
                      f" ({'do 1 s od cieľa' if p.get('blizko') == 'ano' else 'ďalej ako 1 s – od 1 s pred cieľom'})")
            elif p.get("sposob") == "presny":
                d += ", presný"
            # B 26. 12.: pretáčanie filmu zo siete – snímky od kľúča, najviac 10 s pred cieľom
            if p.get("prah_siete_ms") not in (None, "-"):
                d += f", zo siete od {p.get('prah_siete_ms')} ms (kľúč, nie presne)"
        elif tag == "FILM_BRANA":
            d = (f"čakanie na IDR {p.get('cakanie_na_idr_ms', '?')} ms, "
                 f"reštart dekodéra {p.get('restart_dekodera', '?')}")
            # H148: čakanie na údaje (prvý paket obrazu) oddelene od čakania na kľúč; druh a zdroj bodu prístupu
            if "cakanie_na_udaje_ms" in p:
                d += (f", z toho na údaje {p.get('cakanie_na_udaje_ms')} ms, kľúč po "
                      f"{p.get('kluc_po_ms', '?')} ms média, druh {bezpecne_slovo(p.get('druh', '?'))}, "
                      f"zdroj {bezpecne_slovo(p.get('zdroj', '?'))}")
            elif p.get("zahodenych") == "0":
                d += ", zahodených 0 – prvý paket už bol kľúč (čakanie = údaje, nie kľúč)"
            else:
                d += f", zahodených {p.get('zahodenych', '?')}"
        elif tag == "FILM_POSUN_UDAJE":
            d = f"prvé údaje po {p.get('cakanie_ms', '?')} ms (pokus {p.get('pokus', '?')})"
        elif tag == "FILM_POSUN_OBRAZ":
            d = f"nová snímka po {p.get('po_ms', '?')} ms (dovtedy kópia poslednej, nie čierna – H148)"
        elif tag == "FILM_POSUN_KOPIA":
            d = f"kópia snímky pri posune zlyhala ({bezpecne_slovo(p.get('chyba', '?'))}) – čierna"
        elif tag == "FILM_POSUN_CISTY":
            # H195: sivé snímky po reštarte dekodéra skryté (na obrazovke ostala kópia poslednej snímky)
            d = (f"čistý obraz po posune: skrytých sivých {p.get('skrytych', '?')}, otvorené po {p.get('ms', '?')} ms "
                 f"({bezpecne_slovo(p.get('dovod', '?'))}), vzorky y5/y50/y95/sýtosť "
                 f"{re.sub(r'[^0-9/,]', '', p.get('vzorky', ''))[:120] or '-'}")
        elif tag == "FILM_ZASEKNUTIE":
            # H195: strážca slučky prehrávača – kolo stálo (stoji / pokracuje / ukoncene)
            d = (f"ZASEKNUTIE slučky – časť {bezpecne_slovo(p.get('etapa', '?'))}, bez pokroku "
                 f"{p.get('bez_pokroku_ms', '?')} ms, stav {bezpecne_slovo(p.get('stav', '?'))}")
        elif tag == "FILM_POSUN_ZLYHAL":
            d = (f"ZLYHAL – čakanie {p.get('cakanie_ms', '?')} ms, pokus {p.get('pokus', '?')}, riešenie "
                 f"{bezpecne_slovo(p.get('riesenie', '?'))}")
        else:  # FILM_PRETACANIE
            d = f"pretáčanie držaním – stlačení {p.get('stlaceni', '?')}"
        riadky.append([hm(ts), cf or "–", tag, d])
    if riadky:
        o.append("Posuny (FILM_POSUN*, brána po posune):")
        o.append("")
        o += tabulka(["čas", "film", "riadok", "fakty"], riadky)
    else:
        o.append("- posuny: žiadne")
    o.append("")
    o += vypis_cakania(r, filmy)

    # 3. zvuk
    o += vypis_zvuku(r, filmy)

    # 4. obraz
    o += vypis_obrazu(r, filmy)

    # 5. IPTV
    o += vypis_iptv(r, filmy)

    # 6. Domov
    o += vypis_domova(r)

    # 7. upozornenia
    o.append("## 7. Upozornenia")
    o.append("")
    if r.film_chyby:
        o.append(f"- FILM_CHYBA: {len(r.film_chyby)}×")
        for ts, cf, text in r.film_chyby:
            o.append(f"  - {hm(ts)} film {cf or '–'}: {text}")
    else:
        o.append("- FILM_CHYBA: žiadna")
    o.append(f"- pády (panic): {len(r.pady)}" + "".join(f"\n  - {hm(ts)} {t}" for ts, t in r.pady))
    o.append(f"- neohlásené reštarty (A3b): {len(r.restarty)}"
             + "".join(f"\n  - {hm(ts)} {t}" for ts, t in r.restarty))
    o.append(f"- ohlásené reštarty do novej verzie: {len(r.verzie)}"
             + (" (" + ", ".join(f"{hm(ts)} {v}" for ts, v in r.verzie[:12]) + ")" if r.verzie else ""))
    if r.poistky:
        o.append(f"- poistky (proces neskončil): {len(r.poistky)}"
                 + "".join(f"\n  - {hm(ts)} {t}" for ts, t in r.poistky[:10]))
    o.append(f"- strážca – zhoršenie: {len(r.zhorsenia)}×")
    for ts, cf, strop, jadra, dovod in r.zhorsenia[:20]:
        o.append(f"  - {hm(ts)} film {cf or '–'}: strop {strop} MHz, jadrá {jadra} ({dovod})")
    if len(r.zhorsenia) > 20:
        o.append(f"  - … ďalších {len(r.zhorsenia) - 20}")
    if r.film_upozornenia:
        druhy = {}
        for _, _, t in r.film_upozornenia:
            k = t.split(":", 1)[0]
            druhy[k] = druhy.get(k, 0) + 1
        o.append("- FILM_UPOZORNENIE: " + ", ".join(f"{k} {n}×" for k, n in sorted(druhy.items())))
    opak = [(f.cislo, cele(f.siet.get("opakovani"))) for f in filmy if f.siet]
    opak = [(c, n) for c, n in opak if n]
    if opak:
        o.append("- FILM_SIET opakovania po chybe siete: " + ", ".join(f"film {c}: {n}" for c, n in opak))
    obn = [(f.cislo, f.obnova_spojenia) for f in filmy if f.obnova_spojenia]
    if obn:
        o.append("- FILM_OBNOVA (stanica sa pripájala znova): " + ", ".join(f"film {c}: {n}×" for c, n in obn))
    # H160: S3 – nové párovanie musí byť vidieť (H156), panika vlákna S3, lehota obrazu I vypnutá (H152)
    duvody = [x for x in r.s3_odhlasenie if not x[1].startswith("následok")]
    if r.s3_odhlasenie:
        o.append(f"- **S3 – treba nové párovanie: {len(r.s3_odhlasenie)}×** (dôvod {len(duvody)}×, následky "
                 f"{len(r.s3_odhlasenie) - len(duvody)}×)")
        for ts, t in r.s3_odhlasenie[:10]:
            o.append(f"  - {hm(ts)} {t}")
    else:
        o.append("- S3 – treba nové párovanie: nie")
    for ts, t in r.s3_koniec_procesu:
        if "značka" in t:
            o.append(f"- S3 koniec procesu Domova: {hm(ts)} {t}")
    if r.s3_panika:
        o.append(f"- S3 – panika vlákna S3: {len(r.s3_panika)}×"
                 + "".join(f"\n  - {hm(ts)} {t}" for ts, t in r.s3_panika[:6]))
    if r.brana_lehota_i:
        o.append(f"- FILM_BRANA_LEHOTA_I vypnutá (H152 – po obraze I reštart/chyba dekodéra): "
                 f"{len(r.brana_lehota_i)}× ("
                 + ", ".join(f"{hm(ts)} film {cf or '–'} {d}" for ts, cf, d in r.brana_lehota_i[:8]) + ")")
    o.append("")

    # 8. S3 (H147, H153, H154, H156)
    o += vypis_s3(r)

    # kľúčové otázky skúšky 9. 12.
    o += klucove_otazky(r, filmy)
    return re.sub(r"\n{3,}", "\n\n", "\n".join(o)) + "\n"


def kluc_fakty(r, filmy):
    """Najdôležitejšie čísla na prvý pohľad (podrobnosti v častiach 1–8, odpovede na konci)."""
    o = []
    if r.s3_odhlasenie:
        # H156: nové párovanie musí byť vidieť hneď – prvý z kľúčových faktov
        ts, t = r.s3_odhlasenie[0]
        o.append(f"- **POZOR – S3: treba nové párovanie** ({len(r.s3_odhlasenie)}×, prvé {hm(ts)}: {t})")
    s_teplotou = [(f.teplota()[1], f) for f in filmy if f.teplota()[1] is not None]
    if s_teplotou:
        t, f = max(s_teplotou, key=lambda x: x[0])
        o.append(f"- najvyššia teplota {ds(t)} °C – film {f.cislo} ({hm(f.zaciatok)}, {f.nazov_zdroja()})")
    vyn = [(cele((f.vysledok or {}).get("vynechanych")) or 0, f) for f in filmy]
    vyn = [(n, f) for n, f in vyn if n > 0]
    if vyn:
        n, f = max(vyn, key=lambda x: x[0])
        o.append(f"- vynechané snímky spolu {sum(x for x, _ in vyn)} v {len(vyn)} filmoch "
                 f"(najviac {n} – film {f.cislo})")
    bez = [f for f in filmy if f.vysledok and f.vysledok.get("prvy_obraz_ms") == "-"]
    chyby = len(r.film_chyby)
    o.append(f"- FILM_CHYBA {chyby}×, filmov bez obrazu {len(bez)}, zhoršení strážcu {len(r.zhorsenia)}, "
             f"neohlásených reštartov {len(r.restarty)}, panic {len(r.pady)}")
    prve = [cele(f.vysledok.get("prvy_obraz_ms")) for f in filmy if f.vysledok]
    prve = [x for x in prve if x is not None]
    if prve:
        o.append(f"- prvý obraz filmu/stanice (p50/p95/max ms): {p50_p95_max(prve)}")
    nejde = sum(1 for x in r.zvuk_hls if x[2] == "nejde")
    if nejde:
        o.append(f"- `HLS: zvuk nejde` {nejde}×")
    domov = r.vstup.get(("Domov", "kláves"))
    if domov:
        o.append(f"- odozva Domova kláves → obraz (p50/p95/max ms): {p50_p95_max(domov)}")
    o.append("- odpovede áno/nie/nevieme: časť „Kľúčové otázky skúšky 9. 12.“ na konci")
    return o


def vypis_filmu(f):
    """Podrobnosti filmu – len keď je čo povedať (úseky, strážca, chyba, CPU)."""
    if not (f.useky or f.chlad or f.cpu or f.chyby or len(f.strazca) > 2):
        return []
    fp = f.film or {}
    hlava = f"{fp.get('tok', '?')} {fp.get('video', '?')}" if fp else "bez riadka FILM"
    o = [f"### Film {f.cislo} – {hm(f.zaciatok)} · {f.nazov_zdroja()} · {hlava}"]
    o.append("")
    if f.zdroj == "S3" and f.plan_od_s is not None:
        o.append(f"- S3: pokračovať od {f.plan_od_s} s")
    if fp:
        zvuk = fp.get("zvuk", "")
        cesta = zvuk.split(":")[1] if ":" in zvuk else zvuk
        zm = zmiesanie_filmu(f)
        o.append(f"- dekodér {bezpecne_slovo(fp.get('dekoder', '?'))}, režim {fp.get('rezim', '?')}, zvuk "
                 f"{bezpecne_slovo(cesta)}, monotónne hodiny {fp.get('monotonne', '?')}"
                 + (f", zmiešanie na stereo {zm} (H146)" if zm else ""))
    tmin, tmax = f.teplota()
    kr = [rozsah(p.get("teplota"))[1] for _, p in f.useky]
    t = f"- teplota {ds(tmin)}–{ds(tmax)} °C"
    if kr:
        t += f"; krivka (max. úsekov po 30 s): {krivka(kr)}"
    o.append(t)
    if f.chlad:
        posl = f.chlad[-1][1]
        o.append(f"- FILM_CHLAD ({len(f.chlad)}×, posledný {hm(f.chlad[-1][0])}): teplota {posl.get('teplota', '?')}, "
                 f"sklon {posl.get('sklon', '?')} °C/min, ustáli sa {posl.get('ustali', '?')}, o 10 min "
                 f"{posl.get('o10min', '?')}, úroveň {posl.get('uroven', '?')}, rozhodnutie "
                 f"{bezpecne_slovo(posl.get('rozhodnutie', '?'))}"
                 + (f", dno jadier {posl.get('dno_jadier')}, úsekov s vynechanými – rozbeh "
                    f"{posl.get('rozbeh_vyn', '?')}, hladovanie {posl.get('hladovanie_vyn', '?')}"
                    if "dno_jadier" in posl else "")
                 + (f", OSD {posl.get('osd_vyn')}, strop účinku {posl.get('strop_ucinku', '-')}"
                    if "osd_vyn" in posl else ""))
        roz = {}
        for _, p in f.chlad:
            k = bezpecne_slovo(p.get("rozhodnutie", "?"))
            roz[k] = roz.get(k, 0) + 1
        if len(f.chlad) > 1:
            o.append("- FILM_CHLAD rozhodnutia: " + ", ".join(f"{k} {n}×" for k, n in roz.items()))
        merane = [p.get("merane_mhz") for _, p in f.chlad if p.get("merane_mhz")]
        if merane:
            hodn = {}
            for m in merane:
                for k, v in re.findall(r"(\w+):(\d+)", m):
                    hodn.setdefault(k, []).append(int(v))
            o.append("- merane_mhz: " + ", ".join(
                f"{k} {min(v)}" + (f"–{max(v)}" if max(v) != min(v) else "") for k, v in hodn.items()))
    o.append(f"- takt {f.takt()} MHz, jadrá najmenej {f.jadra()}")
    if f.strazca:
        zmeny = [f"{hm(ts)} {s} MHz/{j} j. ({d})" for ts, s, j, d in f.strazca]
        if len(zmeny) > 8:
            zmeny = zmeny[:4] + [f"… {len(zmeny) - 8} ďalších …"] + zmeny[-4:]
        o.append("- strážca: " + "; ".join(zmeny))
    if f.useky:
        riadky = []
        for u in zluc_useky(f.useky):
            od = sekundy(u["ts"]) - sekundy(f.zaciatok)
            cas = f"{int(od // 60)}:{int(od % 60):02d}" + (f" (+{u['n'] * 30} s)" if u["n"] > 1 else "")
            riadky.append([
                cas, f"{ds(u['teplota'][0])}–{ds(u['teplota'][1])}", f"{cs(u['takt'][0])}/{cs(u['takt'][1])}",
                cs(u["jadra"]), f"{cs(u['zobrazenych'])}/{cs(u['dekodovanych'])}", cs(u["vynechanych"]),
                cs(u["bez_snimky"]), u["pauza"] or "", cs(u["dekod_zvuku_ms"]),
                f"{cs(u['cpu_pct'])} ({cs(u['hlavne_pct'])})", cs(u["kol"]),
            ])
        o.append("")
        o += tabulka(["od začiatku", "teplota °C", "takt priem./max", "jadrá", "zobr./dek.", "vyn.", "bez snímky",
                      "pauza", "dekod_zvuku_ms", "cpu % (hlavné)", "kôl"], riadky)
        o.append("")
        dz = [cele(p.get("dekod_zvuku_ms")) for _, p in f.useky if p.get("pauza") != "ano"]
        dz = [x for x in dz if x is not None]
        if dz:
            o.append(f"- dekod_zvuku_ms za 30 s (bez pauzy): {min(dz)}–{max(dz)}, priemer {cs(sum(dz) / len(dz))}")
        pz = [p for _, p in f.useky if p.get("pauza") == "ano"]
        if pz:
            kol = [cele(p.get("kol")) for p in pz if cele(p.get("kol")) is not None]
            cpu = [cislo(p.get("cpu_pct")) for p in pz if cislo(p.get("cpu_pct")) is not None]
            o.append(f"- úseky s pauzou: {len(pz)}; kôl {min(kol) if kol else '–'}–{max(kol) if kol else '–'}, "
                     f"cpu % {cs(min(cpu)) if cpu else '–'}–{cs(max(cpu)) if cpu else '–'} "
                     "(H136: v tichu pauzy ~120 kôl, 0 %)")
    if f.cpu:
        vl, spolu = vlakna_filmu(f.cpu)
        if vl:
            o.append(f"- FILM_CPU ({len(f.cpu)}×, cpu_ms spolu {spolu}): " + ", ".join(
                f"{m} {a} ms (jadro {b})" + (f" {ds(100 * a / spolu, 0)} %" if spolu else "") for m, a, b in vl[:4]))
    if f.sw:
        fps = [cislo(p.get("obr/s")) for _, p in f.sw]
        fps = [x for x in fps if x is not None]
        if fps:
            o.append(f"- FILM_SW obr/s: {ds(min(fps))}–{ds(max(fps))}")
    if f.siet:
        n = f.siet
        o.append(f"- FILM_SIET: spojení nové {n.get('spojeni_nove', '?')}, znova {n.get('spojeni_znova', '?')}; "
                 f"TLS chacha {n.get('tls_chacha', '?')}, aes {n.get('tls_aes', '?')} (aes_hw {n.get('aes_hw', '?')}); "
                 f"opakovaní {n.get('opakovani', '?')}")
    if f.brana_suhrn and "i_po_lehote" in f.brana_suhrn:
        b = f.brana_suhrn
        o.append(f"- FILM_BRANA_SUHRN: otvorení {b.get('otvoreni', '?')}, poistka {b.get('poistka', '?')}, reštartov "
                 f"{b.get('restartov', '?')}; obraz I po lehote {b.get('i_po_lehote', '?')}, reštartov po I "
                 f"{b.get('restartov_po_i', '?')}, chýb po I {b.get('chyb_po_i', '?')}, I čiastočných "
                 f"{b.get('i_ciastocnych', '?')}, lehota I {bezpecne_slovo(b.get('lehota_i', '?'))}")
    for ts, text in f.chyby:
        o.append(f"- FILM_CHYBA {hm(ts)}: {text}")
    o.append("")
    return o


def zmiesanie_filmu(f):
    """H146: `zmiesanie=` z riadka FILM (pri štarte), inak z FILM_ZVUK (na konci); `None` = verzia pred H146."""
    for z in (f.film or {}, f.zvuk or {}):
        if "zmiesanie" in z:
            return bezpecne_slovo(z["zmiesanie"])
    return None


def dekod_zvuku_30s(f):
    """Priemer `dekod_zvuku_ms` za 30 s úsekov bez pauzy (None bez úsekov)."""
    dz = [cele(p.get("dekod_zvuku_ms")) for _, p in f.useky if p.get("pauza") != "ano"]
    dz = [x for x in dz if x is not None]
    return sum(dz) / len(dz) if dz else None


def vypis_strazcu(r, filmy):
    """H133/H139/H141: zmeny strážcu podľa druhu a rozhodnutia FILM_CHLAD (dno jadier, rozbeh, hladovanie)."""
    o = []
    if r.strazca_druhy:
        druhy = {}
        for _, _, d in r.strazca_druhy:
            druhy[d] = druhy.get(d, 0) + 1
        o.append("- strážca – zmeny podľa druhu: "
                 + ", ".join(f"{d} {n}×" for d, n in sorted(druhy.items(), key=lambda x: (-x[1], x[0]))))
        dalsi = [(ts, cf, d) for ts, cf, d in r.strazca_druhy if d.startswith("ďalší film")]
        if dalsi:
            o.append(f"  - ďalší film rovnakého druhu (H141 – naučené ostáva): {len(dalsi)}× – "
                     + ", ".join(f"{hm(ts)} film {cf or '–'}" for ts, cf, _ in dalsi[:10])
                     + (" …" if len(dalsi) > 10 else ""))
    chlad = [(f.cislo, p) for f in filmy for _, p in f.chlad]
    if chlad:
        roz = {}
        for _, p in chlad:
            k = bezpecne_slovo(p.get("rozhodnutie", "?"))
            roz[k] = roz.get(k, 0) + 1
        t = f"- FILM_CHLAD {len(chlad)}×: rozhodnutia " + ", ".join(
            f"{k} {n}×" for k, n in sorted(roz.items(), key=lambda x: (-x[1], x[0])))
        dno = [cele(p.get("dno_jadier")) for _, p in chlad]
        dno = [x for x in dno if x is not None]
        if dno:
            rb = max(((cele(p.get("rozbeh_vyn")) or 0, c) for c, p in chlad), key=lambda x: x[0])
            hl = max(((cele(p.get("hladovanie_vyn")) or 0, c) for c, p in chlad), key=lambda x: x[0])
            t += (f"; dno jadier {min(dno)}–{max(dno)}; úsekov s vynechanými vysvetlených rozbehom najviac {rb[0]}"
                  + (f" (film {rb[1]})" if rb[0] else "") + f", hladovaním siete najviac {hl[0]}"
                  + (f" (film {hl[1]})" if hl[0] else ""))
        else:
            t += "; dno_jadier/rozbeh_vyn/hladovanie_vyn – nie sú (verzia pred H139)"
        osd = [(cele(p.get("osd_vyn")) or 0, c) for c, p in chlad if "osd_vyn" in p]
        if osd:
            najv = max(osd, key=lambda x: x[0])
            ucinok = sorted({(c, p["strop_ucinku"]) for c, p in chlad
                             if p.get("strop_ucinku") not in (None, "-")}, key=lambda x: str(x))
            t += (f"; úsekov s vynechanými vysvetlených kolom OSD najviac {najv[0]}"
                  + (f" (film {najv[1]})" if najv[0] else "")
                  + ("; strop účinku (zvýšenie nepomohlo) " + ", ".join(f"film {c} úroveň {u}" for c, u in ucinok)
                     if ucinok else "; strop účinku nikde"))
        o.append(t)
    if r.nepomohlo:
        o.append(f"- zvýšenie nepomohlo (H171/H176 – úroveň späť): {len(r.nepomohlo)}× – " + "; ".join(
            f"{hm(ts)} film {cf or '–'}: {bezpecny_text(d, 220)}" for ts, cf, d in r.nepomohlo[:6])
                 + (" …" if len(r.nepomohlo) > 6 else ""))
    if o:
        o.append("")
    return o


def vypis_cakania(r, filmy):
    """H148: čakanie po zatvorení brány – na údaje (prvý paket obrazu zo zdroja) vs. čisté čakanie na kľúč
    (`cakanie_na_idr_ms − cakanie_na_udaje_ms`); posun s kópiou snímky namiesto čiernej."""
    o = []
    skupiny = {}
    for f in filmy:
        for _, p in f.brana:
            skupiny.setdefault(bezpecne_slovo(p.get("dovod", "?")), []).append(p)
    riadky = []
    for dovod in sorted(skupiny, key=lambda d: ["start", "posun", "nespojitost", "bez_obrazu"].index(d)
                        if d in ("start", "posun", "nespojitost", "bez_obrazu") else 9):
        ps = skupiny[dovod]
        spolu = [cele(p.get("cakanie_na_idr_ms")) for p in ps]
        spolu = [x for x in spolu if x is not None]
        nove = [p for p in ps if "cakanie_na_udaje_ms" in p]
        udaje = [cele(p.get("cakanie_na_udaje_ms")) for p in nove]
        ciste = [max(0, a - b) for a, b in ((cele(p.get("cakanie_na_idr_ms")), cele(p.get("cakanie_na_udaje_ms")))
                                            for p in nove) if a is not None and b is not None]
        udaje = [x for x in udaje if x is not None]
        kluc = [cele(p.get("kluc_po_ms")) for p in nove]
        kluc = [x for x in kluc if x is not None]
        druh, zdroj = {}, {}
        for p in ps:
            if "druh" in p:
                k = bezpecne_slovo(p["druh"])
                druh[k] = druh.get(k, 0) + 1
            if "zdroj" in p:
                k = bezpecne_slovo(p["zdroj"])
                zdroj[k] = zdroj.get(k, 0) + 1
        riadky.append([dovod, len(ps), len(nove), p50_p95_max(spolu), p50_p95_max(udaje), p50_p95_max(ciste),
                       f"{p50(kluc)} / {max(kluc) if kluc else '–'}",
                       ", ".join(f"{k} {n}" for k, n in druh.items()) or "–",
                       ", ".join(f"{k} {n}" for k, n in zdroj.items()) or "–"])
    if riadky:
        o.append("Čakanie po zatvorení brány (FILM_BRANA, H148 – ms p50 / p95 / max; čisté na kľúč = spolu − údaje):")
        o.append("")
        o += tabulka(["dôvod", "počet", "s rozpisom H148", "spolu", "na údaje", "čisté na kľúč",
                      "kľúč po ms média p50 / max", "druh", "zdroj"], riadky)
        for dovod in ("posun", "start"):
            nove = [p for p in skupiny.get(dovod, []) if "cakanie_na_udaje_ms" in p]
            u = sum(cele(p.get("cakanie_na_udaje_ms")) or 0 for p in nove)
            s = sum(cele(p.get("cakanie_na_idr_ms")) or 0 for p in nove)
            if nove and s > 0:
                podiel = 100 * u / s
                o.append(f"- {dovod}: z čakania spolu {s} ms je na údaje {ds(podiel, 0)} %, na kľúč "
                         f"{ds(100 - podiel, 0)} % → [H] čaká sa najmä na "
                         + ("údaje zo zdroja (sieť, server)" if podiel >= 50 else "kľúčovú snímku (skupina obrazov)"))
        o.append("")
    pos = [p for _, _, tag, p in r.posuny if tag == "FILM_POSUN"]
    if pos:
        s_kopiou = [cele(p["kopia_ms"]) for p in pos if cele(p.get("kopia_ms")) is not None]
        pomlcka = sum(1 for p in pos if p.get("kopia_ms") == "-")
        bez_pola = sum(1 for p in pos if "kopia_ms" not in p)
        obraz = [cele(p.get("po_ms")) for _, _, tag, p in r.posuny if tag == "FILM_POSUN_OBRAZ"]
        obraz = [x for x in obraz if x is not None]
        chyby = sum(1 for _, _, tag, _ in r.posuny if tag == "FILM_POSUN_KOPIA")
        o.append(f"- posuny FILM_POSUN {len(pos)}×: s kópiou snímky {len(s_kopiou)}× (kópia p50/p95/max "
                 f"{p50_p95_max(s_kopiou)} ms), kopia_ms=- {pomlcka}×, bez poľa kopia_ms (pred H148) {bez_pola}×; "
                 f"FILM_POSUN_OBRAZ {len(obraz)}× (nová snímka po p50/p95/max {p50_p95_max(obraz)} ms); "
                 f"FILM_POSUN_KOPIA chyba {chyby}×")
        o.append("")
    return o


def vypis_zvuku(r, filmy):
    o = ["## 3. Zvuk", ""]
    riadky = []
    for f in filmy:
        z = f.zvuk
        if not z and not f.hlad:
            continue
        z = z or {}
        problem = (cele(z.get("podteceni")) or 0) > 0 or z.get("ramcov") == "0" or f.hlad or f.obnovene
        if not problem:
            continue
        riadky.append([f.cislo, f.nazov_zdroja(), z.get("ramcov", "–"), z.get("ramcov_spolu", "–"),
                       z.get("podteceni", "–"), z.get("zaseknuti", "–"), len(f.hlad),
                       max((cele(p.get("ms")) or 0 for _, p in f.hlad), default=0) or "–",
                       max((cele(p.get("po_ms")) or 0 for _, p in f.obnovene), default=0) or "–"])
    s_zvukom = [f for f in filmy if f.zvuk]
    o.append(f"- FILM_ZVUK: {len(s_zvukom)} filmov; podtečení spolu "
             f"{sum(cele(f.zvuk.get('podteceni')) or 0 for f in s_zvukom)}; s ramcov=0 "
             f"{sum(1 for f in s_zvukom if f.zvuk.get('ramcov') == '0')}")
    # H408: výber zvuku pri štarte filmu (vydanie HLS alebo stopa, jazyk, kodek) a filmy, ktoré zvuk nehrali
    s_vyberom = [f for f in filmy if f.vyber_zvuku]
    if s_vyberom:
        bez = [f for f in s_vyberom if f.vyber_zvuku.get("hra") == "nie"]
        popis = "; ".join(
            f"film {f.cislo}: vyber={f.vyber_zvuku.get('vyber', '?')} dovod={f.vyber_zvuku.get('dovod', '?')}"
            + (f" chyba={f.vyber_zvuku['chyba']}" if f.vyber_zvuku.get("chyba") else "")
            for f in bez[:8])
        o.append(f"- výber zvuku pri štarte (H408, `FILM_ZVUK vyber=`): {len(s_vyberom)} filmov; bez zvuku "
                 f"{len(bez)}" + (f" ({popis})" if bez else ""))
    # H146: kde sa zmiešava na stereo a koľko stojí dekódovanie zvuku (za 30 s bez pauzy)
    zm = {}
    for f in filmy:
        z = zmiesanie_filmu(f)
        if z is not None:
            zm.setdefault(z, []).append(f)
    if zm:
        casti = []
        for z, fs in sorted(zm.items()):
            dz = [x for x in (dekod_zvuku_30s(f) for f in fs) if x is not None]
            casti.append(f"{z} {len(fs)}× (filmy {', '.join(str(f.cislo) for f in fs[:8])}"
                         + (" …" if len(fs) > 8 else "") + ")"
                         + (f", dekod_zvuku_ms za 30 s p50 {p50(dz)}" if dz else ""))
        o.append("- zmiešanie na stereo (H146, `zmiesanie=`): " + "; ".join(casti)
                 + " – pred_bankou = dekodér pred IMDCT, po_banke = prevodník HDMI, - = bez zmiešania")
    else:
        o.append("- zmiešanie na stereo (`zmiesanie=`): v riadkoch FILM/FILM_ZVUK nie je (verzia pred H146)")
    if riadky:
        o.append("")
        o += tabulka(["film", "zdroj", "ramcov", "ramcov_spolu", "podtečení", "zaseknutí", "hladovaní",
                      "hladovanie max ms", "obnovené po max ms"], riadky)
        o.append("")
    nejde = [x for x in r.zvuk_hls if x[2] == "nejde"]
    prip = [x[3] for x in r.zvuk_hls if x[2] == "pripojil"]
    lisia = [x for x in r.zvuk_hls if x[2] == "lisia"]
    nova = [x for x in r.zvuk_hls if x[2] == "nova_os"]
    o.append(f"- `HLS: zvuk nejde` {len(nejde)}×, `zvuk sa pripojil` {len(prip)}× (p50/p95/max ms {p50_p95_max(prip)})")
    # série hladovania: riadky „zvuk nejde“ do 20 s od seba
    serie = []
    for ts, cf, _, _ in nejde:
        if serie and sekundy(ts) - sekundy(serie[-1][1]) <= 20 and serie[-1][3] == cf:
            serie[-1][1] = ts
            serie[-1][2] += 1
        else:
            serie.append([ts, ts, 1, cf])
    for a, b, n, cf in serie:
        if n >= 3:
            o.append(f"  - séria {hm(a)}–{hm(b)} (film {cf or '–'}): {n}× zvuk nejde, priemerne každých "
                     f"{ds((sekundy(b) - sekundy(a)) / max(1, n - 1), 1)} s")
    o.append(f"- `časy zvuku a obrazu sa líšia`: {len(lisia)}×" + (
        f" (o {', '.join(str(x[3]) for x in lisia[:8])} s)" if lisia else ""))
    o.append(f"- `nový zvuk má inú časovú os`: {len(nova)}×")
    pred = [x[3] for x in r.zvuk_hls if x[2] == "pred_obrazom" and x[3] is not None]
    o.append(f"- `HLS_ZVUK_PRED_OBRAZOM` (H148, zvuk pred prvým obrazom zahodený): {len(pred)}×"
             + (f", rozdiel p50/p95/max ms {p50_p95_max(pred)}" if pred else ""))
    hlad = [x for x in r.zvuk_hls if x[2] == "hladuje"]
    obn = [x for x in r.zvuk_hls if x[2] == "obnoveny"]
    o.append(f"- FILM_ZVUK_HLADUJE {len(hlad)}×, FILM_ZVUK_OBNOVENY {len(obn)}×")
    for ts, cf, _, p in obn[:10]:
        o.append(f"  - {hm(ts)} film {cf or '–'}: po {p.get('po_ms', '?')} ms, "
                 f"zahodené {p.get('zahodene_ms', '?')} ms, "
                 f"stálo {p.get('stalo_ms', '?')} ms, odchýlka {p.get('odchylka_ms', '?')} ms")
    if r.jazyk:
        o.append("- jazyk zvuku:")
        for ts, cf, t in r.jazyk[:30]:
            o.append(f"  - {hm(ts)} film {cf or '–'}: {t}")
        if len(r.jazyk) > 30:
            o.append(f"  - … ďalších {len(r.jazyk) - 30}")
    o.append("")
    return o


def vypis_obrazu(r, filmy):
    o = ["## 4. Obraz", ""]
    ano = [(ts, cf, p) for ts, cf, p in r.obrazovky if p.get("modeset") == "ano"]
    o.append(f"- FILM_OBRAZOVKA: {len(r.obrazovky)}×, modeset áno {len(ano)}×" + (
        " (" + ", ".join(f"{hm(ts)} film {cf} {bezpecne_slovo(p.get('dovod', '?'))} commit {p.get('commit_ms', '?')} ms"
                         for ts, cf, p in ano[:10]) + ")" if ano else ""))
    if r.brana_bez_obrazu:
        o.append(f"- FILM_BRANA bez obrazu / nespojitosť: {len(r.brana_bez_obrazu)}× – " + ", ".join(
            f"{hm(ts)} film {cf or '–'} ({bezpecne_slovo(p.get('dovod', '?'))})"
            for ts, cf, p in r.brana_bez_obrazu[:10]))
    # H148/H152: druh bodu prístupu, obraz I po lehote a jeho poistky
    druhy = {}
    for f in filmy:
        for _, p in f.brana:
            if "druh" in p:
                k = bezpecne_slovo(p["druh"])
                druhy[k] = druhy.get(k, 0) + 1
    if druhy:
        o.append("- FILM_BRANA druh bodu prístupu: " + ", ".join(
            f"{k} {n}×" for k, n in sorted(druhy.items(), key=lambda x: (-x[1], x[0])))
                 + (" (i = obraz I po 2 s bez IDR – H148)" if "i" in druhy else ""))
    suhrny = [(f.cislo, f.brana_suhrn) for f in filmy if f.brana_suhrn and "i_po_lehote" in f.brana_suhrn]
    if suhrny:
        def sucet(k):
            return sum(cele(s.get(k)) or 0 for _, s in suhrny)
        vyp = [c for c, s in suhrny if s.get("lehota_i") == "vypnuta"]
        s_i = [c for c, s in suhrny if (cele(s.get("i_po_lehote")) or 0) > 0]
        o.append(f"- FILM_BRANA_SUHRN (H152) za {len(suhrny)} filmov: obraz I po lehote {sucet('i_po_lehote')}"
                 + (f" (filmy {', '.join(str(c) for c in s_i[:8])})" if s_i else "")
                 + f", reštartov po I {sucet('restartov_po_i')}, chýb po I {sucet('chyb_po_i')}, I čiastočných "
                 f"{sucet('i_ciastocnych')}, poistka {sucet('poistka')}; lehota I vypnutá v {len(vyp)} filmoch"
                 + (f" ({', '.join(str(c) for c in vyp[:8])})" if vyp else ""))
    elif any(f.brana_suhrn for f in filmy):
        o.append("- FILM_BRANA_SUHRN: bez polí obrazu I (verzia pred H152)")
    if r.brana_lehota_i:
        o.append(f"- FILM_BRANA_LEHOTA_I vypnuta: {len(r.brana_lehota_i)}× – " + ", ".join(
            f"{hm(ts)} film {cf or '–'} dôvod {d}" for ts, cf, d in r.brana_lehota_i[:10]))
    o += vypis_startu(r)
    o.append("")
    if r.zaciatky_obrazu:
        o.append("FILM_ZACIATOK_OBRAZU (vzorky `ms:y5/y50/y95/sýtosť`, `o` = OSD; verdikt podľa pravidiel H127 [H]; "
                 f"hore = jas prvých dvoch riadkov, pásik = hore ≥ {PASIK_HORE_JAS} a o ≥ {PASIK_HORE_NAD_Y50} nad "
                 "y50 [H]):")
        o.append("")
        riadky = []
        for ts, cf, p, text in r.zaciatky_obrazu:
            vz = vzorky_obrazu(text)
            kratke = " ".join(
                f"{v[0]}:chyba" if v[6] else f"{v[0]}:{v[1]}/{v[2]}/{v[3]}/{v[4]}{'o' if v[5] else ''}" for v in vz
            )
            film = next((f for f in filmy if f.cislo == cf), None)
            ph = pasik_hore(vz, p.get("hore"))
            hore = "–" if ph is None else (ph[2] + (f" (pásik {ph[0]}/{ph[1]})" if ph[0] else ""))
            riadky.append([hm(ts), cf or "–", film.nazov_zdroja() if film else "–",
                           bezpecne_slovo(p.get("hlavna", "-")), bezpecne_slovo(p.get("farba", "-")),
                           kratke, hore, vyhodnot_zaciatok(p.get("hlavna"), vz)])
        o += tabulka(["čas", "film", "zdroj", "hlavná", "farba z/p/m/rozsah", "vzorky", "hore", "verdikt"], riadky)
    else:
        o.append("- FILM_ZACIATOK_OBRAZU: žiadny (verzia pred H127 alebo bez filmu)")
    o.append("")
    return o


def vypis_startu(r):
    """H171/H176: rozpis štartu (`FILM_START`) a čistý začiatok stanice (`FILM_CISTY_ZACIATOK` – sivé snímky
    dekodéra skryté pod snímkou predošlej stanice, dôvod otvorenia, čas čítania dmabuf)."""
    o = []
    if r.film_start:
        def stlpec(k):
            hodn = [cele(p.get(k)) for _, _, p in r.film_start]
            hodn = [x for x in hodn if x is not None]
            return f"{p50(hodn)}/{max(hodn)}" if hodn else "–"
        sive = [cele(p.get("sive")) or 0 for _, _, p in r.film_start]
        o.append(f"- FILM_START {len(r.film_start)}× (p50/max ms od začiatku): otvorené {stlpec('otvorene_ms')}, "
                 f"dekodér {stlpec('dekoder_ms')}, zmena zdroja {stlpec('zdroj_ms')}, prvá dekódovaná "
                 f"{stlpec('dekodovana_ms')}, prvý obraz {stlpec('obraz_ms')}; sivé skryté spolu {sum(sive)}"
                 + (f" (najviac {max(sive)})" if sive else ""))
    if r.cisty_zaciatok:
        dovody = {}
        for _, _, p in r.cisty_zaciatok:
            k = bezpecne_slovo(p.get("dovod", "?"))
            dovody[k] = dovody.get(k, 0) + 1
        skryte = [cele(p.get("skrytych")) or 0 for _, _, p in r.cisty_zaciatok]
        ms = [cele(p.get("ms")) for _, _, p in r.cisty_zaciatok]
        ms = [x for x in ms if x is not None]
        t = (f"- FILM_CISTY_ZACIATOK {len(r.cisty_zaciatok)}×: dôvod " + ", ".join(
            f"{k} {n}×" for k, n in sorted(dovody.items(), key=lambda x: (-x[1], x[0])))
             + f"; skrytých sivých spolu {sum(skryte)} (najviac {max(skryte)})"
             + (f"; skrývanie p50/max {p50(ms)}/{max(ms)} ms" if ms else ""))
        citanie = [p.get("citanie_us", "").split("/") for _, _, p in r.cisty_zaciatok]
        citanie = [[cele(x) for x in c] for c in citanie if len(c) == 3]
        citanie = [c for c in citanie if None not in c and c[2] > 0]
        if citanie:
            spolu, pocet = sum(c[1] for c in citanie), sum(c[2] for c in citanie)
            t += (f"; čítanie dmabuf najviac {max(c[0] for c in citanie)} µs, priemer {spolu // pocet} µs "
                  f"({pocet} čítaní)")
        # H195 (doplnok 19:59): čas do čistého obrazu – prvá snímka (prva_ms) a z toho skrývanie (ms − prva_ms)
        prve = [(cele(p.get("prva_ms")), cele(p.get("ms"))) for _, _, p in r.cisty_zaciatok]
        prve = [(a, b) for a, b in prve if a is not None and b is not None]
        if prve:
            t += (f"; prvá snímka p50/max {p50([a for a, _ in prve])}/{max(a for a, _ in prve)} ms, čistý obraz "
                  f"o p50/max {p50([b - a for a, b in prve])}/{max(b - a for a, b in prve)} ms neskôr")
        o.append(t)
        lehota = [(ts, cf) for ts, cf, p in r.cisty_zaciatok if p.get("dovod") == "lehota"]
        if lehota:
            o.append(f"  - lehota (sivé ukázané po 5 s od začiatku stanice): {len(lehota)}× – "
                     + ", ".join(f"{hm(ts)} film {cf or '–'}" for ts, cf in lehota[:10]))
    return o


def vypis_iptv(r, filmy):
    o = ["## 5. IPTV", ""]
    iptv = [f for f in filmy if (f.zdroj or "").startswith("IPTV")]
    if not iptv and not r.iptv_pamat and not r.iptv_vod and not r.cec:
        o.append("- IPTV v okne nebolo")
        o.append("")
        return o
    prve = [cele(f.vysledok.get("prvy_obraz_ms")) for f in iptv if f.vysledok]
    prve = [x for x in prve if x is not None]
    o.append(f"- staníc (filmov IPTV): {len(iptv)}; `prvy_obraz_ms` {len(prve)}×: "
             + (f"{min(prve)}–{max(prve)}, p50 {cs(percentil(prve, 50))}" if prve else "–"))
    for ako, slovo in (("šípka", "šípkou"), ("číslo", "číslom"), ("zoznam", "zo zoznamu")):
        h = [cele(f.vysledok.get("prvy_obraz_ms")) for f in iptv if f.vysledok and f.ako == ako]
        h = [x for x in h if x is not None]
        if h:
            o.append(f"  - stanica {slovo}: {len(h)}×, {min(h)}–{max(h)} ms, p50 {cs(percentil(h, 50))}")
    bez = [f for f in iptv if f.vysledok and f.vysledok.get("prvy_obraz_ms") == "-"]
    if bez:
        o.append(f"  - bez prvého obrazu: {len(bez)}× ("
                 + ", ".join(f"{hm(f.zaciatok)} {f.nazov_zdroja()}" for f in bez) + ")")
    if r.prepnutia_prva:
        h = [ms for _, ms in r.prepnutia_prva]
        o.append(f"- `prepnutie stanice – prvá snímka` (stará snímka držaná): {len(h)}×, "
                 f"p50/p95/max {p50_p95_max(h)} ms")
    else:
        o.append("- `prepnutie stanice – prvá snímka`: žiadne (verzia pred H122 alebo bez prepnutia)")
    idr = [cele(p.get("cakanie_na_idr_ms")) for f in iptv for _, p in f.brana if p.get("dovod") == "start"]
    idr = [x for x in idr if x is not None]
    if idr:
        o.append(f"- FILM_BRANA start – čakanie na IDR: {min(idr)}–{max(idr)} ms, p50 {cs(percentil(idr, 50))}")
    if r.iptv_upozornenia:
        druhy = {}
        for _, d, pocet in r.iptv_upozornenia:
            druhy.setdefault(d, []).append(pocet)
        o.append("- IPTV_UPOZORNENIE: " + "; ".join(
            f"{d} {len(v)}×" + (f" (pocet do {max(cele(x) or 0 for x in v)})" if any(v) else "")
            for d, v in druhy.items()))
    else:
        o.append("- IPTV_UPOZORNENIE: žiadne")
    if r.iptv_pamat:
        o.append("- pamäť a načítanie staníc:")
        for ts, t in r.iptv_pamat[:12]:
            o.append(f"  - {hm(ts)} {t}")
    if r.iptv_vod_casy:
        druhy = {}
        for _, d, ms in r.iptv_vod_casy:
            druhy.setdefault(d, []).append(ms)
        o.append("- VOD časy (ms, p50/p95/max): "
                 + "; ".join(f"{d} {len(h)}× {p50_p95_max(h)}" for d, h in druhy.items()))
    if r.iptv_vod:
        o.append("- VOD:")
        for ts, t in r.iptv_vod[:15]:
            o.append(f"  - {hm(ts)} {t}")
        if len(r.iptv_vod) > 15:
            o.append(f"  - … ďalších {len(r.iptv_vod) - 15}")
    if r.iptv_loga:
        o.append(f"- logá staníc: dávok {len(r.iptv_loga)}, zo siete {sum(x[2] for x in r.iptv_loga)}, čakanie max "
                 f"{max(x[4] for x in r.iptv_loga)} ms, chýb {sum(x[5] for x in r.iptv_loga)}")
    if r.iptv_cislo:
        o.append("- stanica číslom: " + ", ".join(f"{hm(ts)} → {n}" for ts, n in r.iptv_cislo))
    if r.cec:
        o.append("")
        o.append("CEC_CISLICA (opakovanie číslice bez Released – podklad k pravidlu podržanej číslice):")
        o.append("")
        o += tabulka(["čas", "číslica", "od predošlého ms", "od prvého ms", "poradie"],
                     [[hm(ts), p.get("cislica", "?"), p.get("od_predosleho_ms", "?"), p.get("od_prveho_ms", "?"),
                       p.get("poradie", "?")] for ts, p in r.cec])
    else:
        o.append("- CEC_CISLICA: žiadne (KLÍČ ho píše len do denníka na karte – `hlas`, nie zberaču)")
    o.append("")
    return o


def vypis_domova(r):
    o = ["## 6. Domov", ""]
    if r.domov_pokoj:
        o.append(f"DOMOV_POKOJ ({len(r.domov_pokoj)}×):")
        o.append("")
        riadky = []
        vyber = r.domov_pokoj if len(r.domov_pokoj) <= 12 else r.domov_pokoj[:6] + r.domov_pokoj[-6:]
        for ts, p, t in vyber:
            m = re.search(r"teplota=(\S+)(?: \(([\d.]+-[\d.]+)\))?", t)
            tep = (m.group(1) + (f" ({m.group(2)})" if m.group(2) else "")) if m else "–"
            riadky.append([hm(ts), bezpecne_slovo(p.get("obraz", "?")), tep, p.get("takt", "–"), p.get("jadra", "–"),
                           p.get("park", "–"), p.get("cpu_pct", "–"), p.get("prebudeni_s", "–"), p.get("slucka_s", "–"),
                           bezpecne_slovo(p.get("siet", "–")), bezpecne_slovo(p.get("gpu", "–")), p.get("vpu", "–"),
                           bezpecne_slovo(p.get("rovina", "–"))])
        o += tabulka(["čas", "obraz", "teplota", "takt/strop", "jadrá", "park", "cpu %", "prebudení/s", "slučka/s",
                      "sieť", "gpu", "vpu", "rovina"], riadky)
        if len(r.domov_pokoj) > 12:
            o.append(f"(prvých 6 a posledných 6 z {len(r.domov_pokoj)})")
        o.append("")
    else:
        o.append("- DOMOV_POKOJ: žiadny (verzia pred H137 alebo Domov nebol v pokoji)")
        o.append("")
    o += vypis_setrica(r)
    if r.vstup:
        o.append("Odozva `vstup (…)` (ms):")
        o.append("")
        riadky = []
        for (k, druh), h in sorted(r.vstup.items(), key=lambda x: (-len(x[1]), x[0])):
            riadky.append([k, druh, len(h), p50_p95_max(h)])
        o += tabulka(["kontext", "druh", "počet", "p50 / p95 / max"], riadky)
        o.append("")
    for ts, t in r.domov_cas[:12]:
        o.append(f"- {hm(ts)} {bezpecny_text(t.split(' · ')[0].split(' – skladanie')[0], 100)}")
    if r.s3_casy:
        o.append("- S3 časy:")
        druhy = {}
        for ts, d, ms in r.s3_casy:
            druhy.setdefault(d, []).append(ms)
        for d, h in druhy.items():
            h2 = [x for x in h if x is not None]
            o.append(f"  - {d}: {len(h)}×" + (f", p50/p95/max {p50_p95_max(h2)} ms" if h2 else ""))
    if r.udaje_po:
        h = [x[2] for x in r.udaje_po]
        o.append(f"- `· údaje po` (detail, náhodný výber, návrat): {len(h)}×, p50/p95/max {p50_p95_max(h)} ms")
    if r.s3_token:
        o.append(f"- S3 token: {len(r.s3_token)}× (platil ešte: "
                 + ", ".join("zlyhala" if z else f"{'?' if p is None else p} s" for _, p, z in r.s3_token[:10]) + ")")
        if len(r.s3_token) > 1:
            odst = [sekundy(b[0]) - sekundy(a[0]) for a, b in zip(r.s3_token, r.s3_token[1:])]
            o.append(f"  - najkratší odstup {cs(min(odst))} s")
    if r.plagaty_davky:
        d = r.plagaty_davky
        siet = [x for x in d if x[2] > 0]
        o.append(f"- plagáty: dávok {len(d)}, ks {sum(x[1] for x in d)}, zo siete {sum(x[2] for x in d)}, chyby "
                 f"{sum(x[5] for x in d)}; najdlhšie {max(x[4] for x in d)} ms"
                 + (f"; priemer dávok zo siete {cs(sum(x[3] for x in siet) / len(siet))} ms" if siet else ""))
    if r.plagaty:
        if not r.plagaty_davky:
            o.append(f"- PLAGATY: {len(r.plagaty)}×")
        for ts, p in r.plagaty[:10]:
            o.append(f"  - PLAGATY {hm(ts)}: načítaných {p.get('nacitanych', '?')}, zo siete {p.get('zo_siete', '?')}, "
                     f"čakanie p50/p95 {p.get('cakanie_ms_p50/p95', '?')} ms, dekódovanie p50/p95 "
                     f"{p.get('dekod_ms_p50/p95', '?')} ms, chýb {p.get('chyb', '?')}"
                     + (f", náhľad S3 {bezpecne_slovo(p['nahlad'])}" if "nahlad" in p else ""))
        if len(r.plagaty) > 10:
            o.append(f"  - … ďalších {len(r.plagaty) - 10} riadkov PLAGATY")
    for ts, v, pr, zap in r.plagaty_vlakna[:4]:
        o.append(f"- služba plagátov {hm(ts)}: vlákien {v} (jadrá prítomné {pr}, zapnuté {zap}) – H149")
    if r.siet_chyby:
        druhy = {}
        for ts, d, z in r.siet_chyby:
            druhy.setdefault((z, d), []).append(ts)
        o.append(f"- chyby siete: {len(r.siet_chyby)}×")
        for (z, d), h in druhy.items():
            o.append(f"  - {z}: {d} {len(h)}× ({', '.join(hm(x) for x in h[:8])}{' …' if len(h) > 8 else ''})")
    else:
        o.append("- chyby siete: žiadne")
    o.append("")
    return o


def teplota_pokoja(p):
    return cislo(p.get("teplota"))


def epizody_setrica(r):
    """H145: dvojice `SETRIC zaciatok` → `SETRIC koniec` (koniec bez začiatku v okne – začiatok odhadnutý z
    `trvanie_min`; začiatok bez konca – šetrič ešte bežal na konci okna)."""
    out = []
    otvorena = None
    for ts, druh, p in r.setric:
        if druh == "zaciatok":
            if otvorena:
                out.append(otvorena)
            otvorena = {"zac": ts, "zp": p, "kon": None, "kp": None}
        else:
            e = otvorena or {"zac": None, "zp": None}
            e["kon"], e["kp"] = ts, p
            out.append(e)
            otvorena = None
    if otvorena:
        out.append(otvorena)
    return out


def vypis_setrica(r):
    """H145: šetrič na menšej rovine – trvanie, návrat do Domova (bez modesetu = televízor nezabliká), teplota
    v DOMOV_POKOJ pred šetričom (30 min, obraz Domova) a počas neho."""
    o = []
    pokoj = [(sekundy(ts), p) for ts, p, _ in r.domov_pokoj]
    if r.domov_pokoj:
        podla = {}
        for _, p in pokoj:
            podla.setdefault(bezpecne_slovo(p.get("obraz", "?")), []).append(p)
        casti = []
        for obraz, ps in podla.items():
            t = [x for x in (teplota_pokoja(p) for p in ps) if x is not None]
            rov = {bezpecne_slovo(p.get("rovina", "-")) for p in ps}
            casti.append(f"{obraz} {len(ps)}×" + (f" teplota p50 {ds(percentil(t, 50))} °C ({ds(min(t))}–{ds(max(t))})"
                                                   if t else "") + f", rovina {', '.join(sorted(rov)[:3])}")
        o.append("- DOMOV_POKOJ podľa obrazu: " + "; ".join(casti))
    ep = epizody_setrica(r)
    if not ep:
        o.append("- šetrič (SETRIC zaciatok/koniec, H145): v okne nebol")
        o.append("")
        return o
    riadky = []
    for e in ep:
        zp, kp = e["zp"] or {}, e["kp"] or {}
        zac = sekundy(e["zac"]) if e["zac"] else None
        kon = sekundy(e["kon"]) if e["kon"] else None
        if zac is None and kon is not None and cele(kp.get("trvanie_min")) is not None:
            zac = kon - 60 * cele(kp.get("trvanie_min"))
        if zp:
            rov = f"{bezpecne_slovo(zp.get('rovina', '?'))} ({zp.get('mbs', '?')} MB/s)"
        else:
            rov = bezpecne_slovo(kp.get("setric", "?"))
        pred = [teplota_pokoja(p) for s, p in pokoj
                if zac is not None and zac - 1800 <= s < zac and p.get("obraz") != "setric"]
        pred = [x for x in pred if x is not None]
        pocas = [teplota_pokoja(p) for s, p in pokoj
                 if zac is not None and zac <= s <= (kon if kon is not None else float("inf"))]
        pocas = [x for x in pocas if x is not None]
        riadky.append([
            hm(e["zac"]) if e["zac"] else "pred oknom", hm(e["kon"]) if e["kon"] else "beží",
            kp.get("trvanie_min", "–"), rov, bezpecne_slovo((zp or kp).get("dovod_zaloha", "-")),
            bezpecne_slovo(kp.get("navrat", "–")), kp.get("navrat_ms", "–"),
            (f"{ds(pred[-1])} ({ds(min(pred))}–{ds(max(pred))}, {len(pred)}×)" if pred else "–"),
            (f"{ds(min(pocas))}–{ds(max(pocas))} ({len(pocas)}×)" if pocas else "–"),
        ])
    o.append("")
    o.append("Šetrič na menšej rovine (SETRIC, H145; teplota °C z DOMOV_POKOJ – pred = 30 min pred šetričom, "
             "posledná (rozsah)):")
    o.append("")
    o += tabulka(["začiatok", "koniec", "trvanie min", "rovina šetriča", "dôvod zálohy", "návrat", "návrat ms",
                  "teplota pred", "teplota počas"], riadky)
    nav = [bezpecne_slovo(e["kp"].get("navrat", "?")) for e in ep if e["kp"]]
    if nav:
        pocty = {}
        for n in nav:
            pocty[n] = pocty.get(n, 0) + 1
        o.append("- návrat do Domova: " + ", ".join(f"{k} {n}×" for k, n in pocty.items())
                 + " (bez_modesetu = televízor nezabliká)")
    o.append("")
    return o


def vypis_s3(r):
    """H147, H153, H154, H156: náhľady servera, tokeny a párovanie, titulky."""
    o = ["## 8. S3 – tokeny, párovanie, titulky, náhľady", ""]
    # tokeny
    zdroje = {}
    for _, z in r.s3_token_zdroj:
        zdroje[z] = zdroje.get(z, 0) + 1
    vopred = [x for x in r.s3_token if not x[2]]
    z = ", ".join(f"{k} {n}×" for k, n in zdroje.items()) or "– (riadok zdroj= nie je)"
    o.append(f"- token obnovený: zdroj {z}"
             f"; vopred {len(vopred)}×; čakanie na zámok tokenov (iný proces) {len(r.s3_zamok)}×; skúška spojenia – "
             f"vlákno S3 už bežalo {len(r.s3_skuska_vlakno)}×")
    zlyhala = [x for x in r.s3_token if x[2]]
    if zlyhala:
        o.append(f"- obnova tokenu zlyhala: {len(zlyhala)}× ({', '.join(hm(x[0]) for x in zlyhala[:8])})")
    if r.s3_odhlasenie:
        o.append(f"- **treba nové párovanie: {len(r.s3_odhlasenie)}×**")
        for ts, t in r.s3_odhlasenie[:10]:
            o.append(f"  - {hm(ts)} {t}")
    else:
        o.append("- treba nové párovanie: nie")
    if r.s3_parovanie:
        o.append(f"- párovanie schválené: {', '.join(hm(x) for x in r.s3_parovanie)}")
    for ts, t in r.s3_odhlasenie_vlastnik:
        o.append(f"- {hm(ts)} {t} (vlastník)")
    for ts, t in r.s3_koniec_procesu:
        o.append(f"- koniec procesu Domova {hm(ts)}: {t}")
    for ts, t in r.s3_panika:
        o.append(f"- {hm(ts)} {t}")
    # titulky
    if r.titulky:
        druhy = {}
        for _, d, _, _, _ in r.titulky:
            druhy[d] = druhy.get(d, 0) + 1
        stop = len({i for _, _, _, _, i in r.titulky if i})
        ms = [m for _, d, _, m, _ in r.titulky if d == "stiahnuté" and m is not None]
        kb = [k for _, d, k, _, _ in r.titulky if d == "stiahnuté" and k is not None]
        o.append(f"- titulky S3 (H154): {len(r.titulky)} riadkov, stôp {stop}: "
                 + ", ".join(f"{d} {n}×" for d, n in druhy.items()))
        if ms:
            o.append(f"  - stiahnuté za p50/p95/max {p50_p95_max(ms)} ms ({min(kb)}–{max(kb)} kB)")
        for ts, d, c, _, _ in r.titulky:
            if d.startswith("server neodpovedal") or d.startswith("chyba") or d == "VYNECHANÉ":
                o.append(f"  - {hm(ts)} {d}" + (f" (za {c} s)" if c is not None and "neodpovedal" in d else ""))
    else:
        o.append("- titulky S3: v okne sa nesťahovali")
    # náhľady
    for ts, t in r.s3_nahlady[:6]:
        o.append(f"- náhľady S3 {hm(ts)}: {t}")
    nahlad = [p for _, p in r.plagaty if "nahlad" in p]
    if nahlad:
        ano = [p for p in nahlad if p.get("nahlad") == "ano"]
        nie_siet = [p for p in nahlad if p.get("nahlad") != "ano" and (cele(p.get("zo_siete")) or 0) > 0]
        o.append(f"- PLAGATY s poľom nahlad (H147): {len(nahlad)}×, nahlad=ano {len(ano)}×, nahlad=nie so "
                 f"sťahovaním zo siete {len(nie_siet)}×")
    for ts, sk, d in r.plagaty_nahlad_nejde:
        o.append(f"- {hm(ts)} plagáty {sk}: zmenšené zo servera nejdú ({d})")
    o.append("")
    return o


def odpoved(otazka, ano_nie, fakty):
    return f"- {otazka} → **{ano_nie}** – {fakty}"


def klucove_otazky(r, filmy):
    """Automatické odpovede na otázky skúšky 9. 12. (áno / nie / nevieme) – z riadkov okna, pravidlá v komentároch."""
    o = ["## Kľúčové otázky skúšky 9. 12.", ""]

    # 1. posun bez čiernej – H148 kópia poslednej snímky
    pos = [p for _, _, tag, p in r.posuny if tag == "FILM_POSUN"]
    kopie = [cele(p["kopia_ms"]) for p in pos if cele(p.get("kopia_ms")) is not None]
    pomlcka = sum(1 for p in pos if p.get("kopia_ms") == "-")
    chyby = sum(1 for _, _, tag, _ in r.posuny if tag == "FILM_POSUN_KOPIA")
    obraz = [cele(p.get("po_ms")) for _, _, tag, p in r.posuny if tag == "FILM_POSUN_OBRAZ"]
    obraz = [x for x in obraz if x is not None]
    q = "Posun bez čiernej (kópia snímky)?"
    if not pos:
        o.append(odpoved(q, "nevieme", "posun v okne nebol"))
    elif all("kopia_ms" not in p for p in pos):
        o.append(odpoved(q, "nevieme", f"{len(pos)} posunov bez poľa kopia_ms (verzia pred H148)"))
    elif chyby:
        o.append(odpoved(q, "nie", f"FILM_POSUN_KOPIA chyba {chyby}× (po posune čierna); s kópiou {len(kopie)} "
                                   f"z {len(pos)}"))
    elif kopie:
        o.append(odpoved(q, "áno", f"{len(kopie)} z {len(pos)} posunov s kópiou (p50 {p50(kopie)} ms), nová snímka "
                                   f"po p50/max {p50(obraz)}/{max(obraz) if obraz else '–'} ms, chyba kópie 0×"
                         + (f"; {pomlcka}× kopia_ms=- (kópia už na rovine po spánku alebo bez kópie – overiť)"
                            if pomlcka else "")))
    else:
        o.append(odpoved(q, "nevieme", f"všetkých {len(pos)} posunov s kopia_ms=- (kópia už na rovine alebo bez "
                                       "kópie)"))

    # 2. pauza > 60 s → spánok dekodéra a obnova pod 2 s (H136/H141: zo siete spánok po 60 s)
    q = "Pauza > 60 s → spánok a obnova < 2 s?"
    uspane = [(ts, cf, p) for ts, cf, p in r.spanok if p.get("uspany") == "ano"]
    neuspane = [(ts, cf, p) for ts, cf, p in r.spanok if p.get("uspany") == "nie"]
    obnovy = [cele(p.get("obnova_ms")) for _, _, p in r.spanok if "obnova_ms" in p]
    obnovy = [x for x in obnovy if x is not None]
    dlhe_s3 = [x for x in r.pauzy_s3_dlzky if x[2] > 60]  # S3_PRIEBEH pause → ďalšia udalosť
    dlhe = 0  # úseky FILM_TEPLO s pauzou aspoň 2 za sebou (≥ 60 s)
    for f in filmy:
        rad = 0
        for _, p in f.useky:
            rad = rad + 1 if p.get("pauza") == "ano" else 0
            if rad == 2:
                dlhe += 1
    if uspane:
        po = [cele(p.get("po_ms")) for _, _, p in uspane]
        po = [x for x in po if x is not None]
        zdroj = {bezpecne_slovo(p.get("zdroj", "?")) for _, _, p in uspane}
        fakty = (f"uspaný {len(uspane)}× (po p50 {p50(po)} ms, zdroj {', '.join(sorted(zdroj))}), obnova "
                 f"p50/max {p50(obnovy)}/{max(obnovy) if obnovy else '–'} ms")
        if not obnovy:
            o.append(odpoved(q, "nevieme", fakty + " – obnova nezmeraná (film skončil v pauze?)"))
        elif max(obnovy) >= 2000:
            o.append(odpoved(q, "nie", fakty + f" – obnova ≥ 2 s {sum(1 for x in obnovy if x >= 2000)}×"))
        else:
            o.append(odpoved(q, "áno", fakty))
    elif neuspane:
        o.append(odpoved(q, "nie", f"spánok nenastal – uspany=nie {len(neuspane)}× (dôvod "
                                   + ", ".join(bezpecny_text(p.get("dovod", "?"), 30) for _, _, p in neuspane[:3])
                                   + ")"))
    elif dlhe_s3:
        najdlhsia = cs(max(x[2] for x in dlhe_s3))
        o.append(odpoved(q, "nie", f"pauza > 60 s {len(dlhe_s3)}× (S3_PRIEBEH, najdlhšia {najdlhsia} "
                                   "s), FILM_SPANOK žiadny – spánok nenastal (verzia pred H136?)"))
    elif dlhe:
        o.append(odpoved(q, "nie", f"pauza ≥ 60 s {dlhe}× (úseky FILM_TEPLO pauza=ano), FILM_SPANOK žiadny"))
    else:
        o.append(odpoved(q, "nevieme", "pauza > 60 s v okne nebola (FILM_SPANOK ani dlhá pauza v úsekoch)"))

    # 3. teplota filmu max (strop 65 °C)
    q = "Teplota filmu max?"
    s_t = [(f.teplota()[1], f) for f in filmy if f.teplota()[1] is not None]
    if s_t:
        t, f = max(s_t, key=lambda x: x[0])
        nad = [g for x, g in s_t if x > 65.0]
        o.append(odpoved(q, f"{ds(t)} °C", f"film {f.cislo} ({hm(f.zaciatok)}, {f.nazov_zdroja()}); strop 65 °C "
                                          + (f"prekročený v {len(nad)} filmoch" if nad else "neprekročený")))
    else:
        o.append(odpoved(q, "nevieme", "film s teplotou v okne nebol"))

    # 4. šetrič bez bliknutia – návrat bez modesetu (H145)
    q = "Šetrič bez bliknutia (navrat=bez_modesetu)?"
    nav = [bezpecne_slovo(p.get("navrat", "?")) for _, d, p in r.setric if d == "koniec"]
    ms = [cele(p.get("navrat_ms")) for _, d, p in r.setric if d == "koniec" and p.get("navrat") == "bez_modesetu"]
    ms = [x for x in ms if x is not None]
    zle = [n for n in nav if n in ("s_modesetom", "chyba")]
    dobre = [n for n in nav if n in ("bez_modesetu", "ta_ista_rovina")]
    if not r.setric:
        o.append(odpoved(q, "nevieme", "šetrič v okne nebol (SETRIC zaciatok/koniec chýba)"))
    elif zle:
        o.append(odpoved(q, "nie", f"návrat {', '.join(zle)} {len(zle)}× z {len(nav)}"))
    elif dobre:
        o.append(odpoved(q, "áno", f"bez_modesetu {nav.count('bez_modesetu')}× (návrat p50 {p50(ms)} ms), "
                                   f"ta_ista_rovina {nav.count('ta_ista_rovina')}× z {len(nav)} koncov"))
    else:
        o.append(odpoved(q, "nevieme", "šetrič neskončil návratom do Domova (" + (", ".join(nav) or "beží") + ")"))

    # 5. náhľady S3 (H147)
    q = "Náhľady S3 áno?"
    nahlad = [p for _, p in r.plagaty if "nahlad" in p]
    ano = [p for p in nahlad if p.get("nahlad") == "ano"]
    nie_siet = [p for p in nahlad if p.get("nahlad") != "ano" and (cele(p.get("zo_siete")) or 0) > 0]
    sirky = [t for _, t in r.s3_nahlady if t.startswith("šírky")]
    if ano:
        o.append(odpoved(q, "áno", f"PLAGATY nahlad=ano {len(ano)}× z {len(nahlad)}"
                         + (f"; server {sirky[-1]}" if sirky else "")))
    elif r.plagaty_nahlad_nejde:
        o.append(odpoved(q, "nie", f"zmenšené zo servera nejdú {len(r.plagaty_nahlad_nejde)}× ("
                         + r.plagaty_nahlad_nejde[0][2] + ")"))
    elif nie_siet:
        o.append(odpoved(q, "nie", f"{len(nie_siet)} dávok PLAGATY zo siete s nahlad=nie (môžu byť aj plagáty mimo "
                                   "S3)" + (f"; server {sirky[-1]}" if sirky else "")))
    elif any(t.startswith("žiadne") for _, t in r.s3_nahlady):
        o.append(odpoved(q, "nie", "server šírky náhľadov nedáva (`S3: náhľady – žiadne`)"))
    else:
        o.append(odpoved(q, "nevieme", "plagáty S3 zo siete v okne neboli" + (f"; server {sirky[-1]}" if sirky
                                                                             else "")))

    # 6. token obnovený bez odhlásenia (H153, H156)
    q = "Token obnovený bez odhlásenia?"
    vopred = [x for x in r.s3_token if not x[2]]
    if r.s3_odhlasenie:
        dovody = [t for _, t in r.s3_odhlasenie if not t.startswith("následok")] or [r.s3_odhlasenie[0][1]]
        o.append(odpoved(q, "nie", f"treba nové párovanie {len(r.s3_odhlasenie)}× (od {hm(r.s3_odhlasenie[0][0])}: "
                                   f"{dovody[0]})"))
    elif r.s3_token_zdroj or vopred:
        zdroje = {}
        for _, z in r.s3_token_zdroj:
            zdroje[z] = zdroje.get(z, 0) + 1
        o.append(odpoved(q, "áno", (("zdroj " + ", ".join(f"{k} {n}×" for k, n in zdroje.items())) if zdroje
                                    else "riadok zdroj= nie je (verzia pred H153)")
                                   + f"; vopred {len(vopred)}×; treba nové párovanie 0×"))
    else:
        o.append(odpoved(q, "nevieme", "obnova tokenu v okne nebola"))

    # 7. titulky – prepínanie bez „vynechané“ (H154)
    q = "Prepínanie titulkov bez „vynechané“?"
    vyn = [x for x in r.titulky if x[1] == "VYNECHANÉ"]
    stiahnute = [x for x in r.titulky if x[1] == "stiahnuté"]
    chyb = [x for x in r.titulky if x[1].startswith("chyba") or x[1].startswith("server neodpovedal")]
    if not r.titulky:
        o.append(odpoved(q, "nevieme", "titulky S3 sa v okne nesťahovali"))
    elif vyn:
        o.append(odpoved(q, "nie", f"vynechané {len(vyn)}× (verzia pred H154?)"))
    elif stiahnute:
        caka = sum(1 for x in r.titulky if x[1] == "čaká na miesto")
        prip = sum(1 for x in r.titulky if x[1].startswith("už sa sťahujú"))
        o.append(odpoved(q, "áno", f"stiahnuté {len(stiahnute)}×, už sa sťahujú {prip}×, čakali na miesto {caka}×, "
                                   f"chyba/server neodpovedal {len(chyb)}×, vynechané 0×"))
    else:
        o.append(odpoved(q, "nie", f"bez „vynechané“, ale nič sa nestiahlo (chyba/server neodpovedal {len(chyb)}×)"))

    # 8. sivý nádych – FILM_ZACIATOK_OBRAZU podľa pravidiel H127
    q = "Sivý nádych (FILM_ZACIATOK_OBRAZU, H127)?"
    verdikty = []
    for ts, cf, p, text in r.zaciatky_obrazu:
        film = next((f for f in filmy if f.cislo == cf), None)
        verdikty.append((ts, cf, film.nazov_zdroja() if film else "?", vyhodnot_zaciatok(p.get("hlavna"),
                                                                                         vzorky_obrazu(text))))
    dek = [v for v in verdikty if v[3].startswith("DEKODÉR")]
    osd = [v for v in verdikty if "OSD nad videom" in v[3]]
    tv = [v for v in verdikty if "TELEVÍZOR" in v[3] or "skôr televízor" in v[3]]
    # postup skúšky: A – S3 (Pokračovať od …), B – IPTV (stanica A) – verdikt aj podľa zdroja
    podla = {}
    for _, _, z, v in verdikty:
        druh = ("dekodér" if v.startswith("DEKODÉR") else "OSD" if "OSD nad videom" in v
                else "v poriadku" if ("TELEVÍZOR" in v or "skôr televízor" in v) else "bez záveru")
        k = podla.setdefault("IPTV" if z.startswith("IPTV") else z, {})
        k[druh] = k.get(druh, 0) + 1
    zdroje = "; podľa zdroja: " + "; ".join(
        f"{z} – " + ", ".join(f"{d} {n}×" for d, n in k.items()) for z, k in podla.items())
    if not verdikty:
        o.append(odpoved(q, "nevieme", "FILM_ZACIATOK_OBRAZU v okne nie je"))
    elif dek:
        o.append(odpoved(q, "áno – dekodér", f"{len(dek)}× z {len(verdikty)} ("
                         + ", ".join(f"{hm(ts)} film {cf} {z}" for ts, cf, z, _ in dek[:5]) + ")" + zdroje))
    elif osd:
        o.append(odpoved(q, "áno – rovina OSD", f"OSD nad videom pri začiatku {len(osd)}× z {len(verdikty)} ("
                         + ", ".join(f"{hm(ts)} film {cf} {z}" for ts, cf, z, _ in osd[:5]) + ")" + zdroje))
    elif len(tv) == len(verdikty):
        o.append(odpoved(q, "nie z krabičky", f"obraz z krabičky v poriadku {len(tv)}× – ak vlastník nádych videl, "
                                              "robí ho televízor" + zdroje))
    else:
        o.append(odpoved(q, "nevieme", f"bez záveru {len(verdikty) - len(tv)}× z {len(verdikty)} (sivá scéna, chyba "
                                       f"vzoriek), v poriadku {len(tv)}×" + zdroje))

    # 9. CEC číslice – časy opakovaní bez Released
    q = "CEC číslice – časy opakovaní (p50)?"
    od = [cele(p.get("od_predosleho_ms")) for _, p in r.cec]
    od = [x for x in od if x is not None]
    if od:
        retaze = sum(1 for _, p in r.cec if (cele(p.get("poradie")) or 0) >= 2)
        o.append(odpoved(q, f"p50 {p50(od)} ms", f"{len(od)} opakovaní, od predošlého {min(od)}–{max(od)} ms, "
                                                 f"s poradím ≥ 2 (podržanie) {retaze}×"))
    else:
        o.append(odpoved(q, "nevieme", "CEC_CISLICA v denníku servera nie je (píše sa do denníka na karte – treba "
                                       "ho od vlastníka)"))

    # 10. prepnutie stanice bez sivej a kockatej snímky – H171/H176 čistý začiatok (FILM_CISTY_ZACIATOK)
    q = "Prepnutie stanice bez sivej/kockatej snímky (H171 čistý začiatok)?"
    cz = r.cisty_zaciatok
    lehota = [(ts, cf) for ts, cf, p in cz if p.get("dovod") == "lehota"]
    chyba = [(ts, cf) for ts, cf, p in cz if p.get("dovod") == "chyba"]
    skryte = sum(cele(p.get("skrytych")) or 0 for _, _, p in cz)
    obraz = [cele(p.get("obraz_ms")) for _, _, p in r.film_start]
    obraz = [x for x in obraz if x is not None]
    start = (f"; prvý obraz p50/max {p50(obraz)}/{max(obraz)} ms (FILM_START {len(r.film_start)}×)"
             if obraz else "")
    if not cz:
        o.append(odpoved(q, "nevieme", "FILM_CISTY_ZACIATOK v okne nie je (verzia pred H171, stanica bez snímky "
                                       "predošlej alebo bez prepnutia)" + start))
    elif lehota:
        o.append(odpoved(q, "nie – lehota", f"sivé ukázané po lehote 5 s {len(lehota)}× z {len(cz)} ("
                         + ", ".join(f"{hm(ts)} film {cf or '–'}" for ts, cf in lehota[:5])
                         + f"); skrytých sivých spolu {skryte}" + start))
    elif chyba:
        o.append(odpoved(q, "nevieme", f"čítanie snímky zlyhalo {len(chyba)}× z {len(cz)} (obraz pustený bez "
                                       f"posúdenia); skrytých sivých spolu {skryte}" + start))
    else:
        o.append(odpoved(q, "áno", f"{len(cz)} začiatkov, sivé snímky dekodéra skryté spolu {skryte}, lehota 0×"
                                   + start))

    # 11. biely pásik hore (bod 36) – jas prvých riadkov snímky dekodéra (`hore=`, H171)
    q = "Biely pásik hore v snímke dekodéra (hore=, H171)?"
    s_hore = [(ts, cf, pasik_hore(vzorky_obrazu(text), p.get("hore"))) for ts, cf, p, text in r.zaciatky_obrazu]
    s_hore = [(ts, cf, ph) for ts, cf, ph in s_hore if ph is not None and ph[1] > 0]
    s_pasikom = [(ts, cf, ph) for ts, cf, ph in s_hore if ph[0] * 2 >= ph[1]]
    if not s_hore:
        o.append(odpoved(q, "nevieme", "FILM_ZACIATOK_OBRAZU s poľom hore v okne nie je (verzia pred H171)"))
    elif s_pasikom:
        o.append(odpoved(q, "áno – dekodér", f"pásik v aspoň polovici vzoriek {len(s_pasikom)}× z {len(s_hore)} ("
                         + ", ".join(f"{hm(ts)} film {cf or '–'} {ph[0]}/{ph[1]}" for ts, cf, ph in s_pasikom[:5])
                         + ")"))
    else:
        o.append(odpoved(q, "nie v snímke", f"{len(s_hore)} začiatkov bez pásika v snímke dekodéra – ak ho vlastník "
                                            "videl, [H] robí ho rovina, zmena mierky alebo televízor"))

    # 12. strážca – zvýšenie pre vynechané snímky, ktoré nepomohlo (H171/H176 – úroveň späť)
    q = "Strážca – zbytočné zvýšenie vrátené (H171/H176)?"
    overene = [p for f in filmy for _, p in f.chlad if "strop_ucinku" in p]
    if r.nepomohlo:
        o.append(odpoved(q, "áno", f"zvýšenie nepomohlo {len(r.nepomohlo)}× (úroveň späť): " + ", ".join(
            f"{hm(ts)} film {cf or '–'}" for ts, cf, _ in r.nepomohlo[:5]) + f"; zhoršení spolu {len(r.zhorsenia)}"))
    elif not r.zhorsenia:
        o.append(odpoved(q, "nevieme", "zvýšenie strážcu v okne nebolo"))
    elif not overene:
        o.append(odpoved(q, "nevieme", f"zhoršení {len(r.zhorsenia)}, FILM_CHLAD bez strop_ucinku (verzia pred "
                                       "H171)"))
    else:
        o.append(odpoved(q, "nie – pomohlo", f"zhoršení {len(r.zhorsenia)}, žiadne „zvýšenie nepomohlo“"))
    o.append("")
    return o


# ---------------------------------------------------------------------------------------------- hlavná časť


def rozober(subor, krabicka, od, do=None, den=None):
    """Celý rozbor ako text Markdown (pre skúšky aj príkazový riadok)."""
    den, zac, kon, riadky, verzia, n_krabicky = nacitaj(subor, krabicka, den, od, do)
    r = Rozbor()
    for ts, t in riadky:
        r.riadok(ts, t)
    return vypis(r, krabicka, den, zac, kon, verzia, n_krabicky, len(riadky)), r


def cas(t):
    if not re.fullmatch(r"\d\d:\d\d", t) or int(t[:2]) > 23 or int(t[3:]) > 59:
        raise argparse.ArgumentTypeError("čas v tvare HH:MM")
    return t


def datum(t):
    try:
        datetime.date.fromisoformat(t)
    except ValueError:
        raise argparse.ArgumentTypeError("deň v tvare YYYY-MM-DD") from None
    return t


def main(argv=None):
    a = argparse.ArgumentParser(description="Rozbor skúšky z denníka servera zberača (len čítanie).")
    a.add_argument("--od", required=True, type=cas, help="začiatok okna HH:MM")
    a.add_argument("--do", dest="do", type=cas, help="koniec okna HH:MM (vrátane minúty; menší ako --od = cez polnoc)")
    a.add_argument("--den", type=datum, help="deň YYYY-MM-DD (predvolene posledný deň so záznamom v okne)")
    a.add_argument("--krabicka", required=True, help="číslo krabičky, napr. 02")
    a.add_argument("--subor", default="_dennik-servera.txt", help="denník servera zberača")
    x = a.parse_args(argv)
    if not re.fullmatch(r"\d{1,3}", x.krabicka):
        a.error("--krabicka je číslo krabičky (napr. 02)")
    if not Path(x.subor).is_file():
        a.error(f"súbor {x.subor} nie je")
    text, _ = rozober(x.subor, x.krabicka, x.od, x.do, x.den)
    sys.stdout.write(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
