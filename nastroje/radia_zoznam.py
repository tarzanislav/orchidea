#!/usr/bin/env python3
"""H430 (D, 25. 12. 2026): zabudovaný štartovací zoznam rádií LÝRY – lyra/radia/STANICE.TXT z KURATOR.TXT.

Pre každú stanicu kurátorského zoznamu: známu adresu prúdu overí **sondou**; keď ju nemá alebo sonda neprejde,
nájde stanicu v adresári **Radio Browser** (údaje sú voľné dielo – api.radio-browser.info; bez kľúča) a overí
sondou jej `url_resolved`. Riadky `top` vezmú najobľúbenejšie súkromné stanice krajiny podľa hlasov.
**Počítadlo kliknutí ani hlasovanie Radio Browser sa nevolá** (rozhodnutie vlastníka 25. 12.: nič o počúvaní).

Sonda: GET s `Icy-MetaData: 1`, najviac 32 kB alebo 8 s, potom zavrie. Rozpozná formát podľa hlavičky
`Content-Type` a prvých bajtov (ADTS, MPEG audio, Ogg s Opus/FLAC/Vorbis, FLAC, HLS). Do zoznamu ide len to, čo LÝRA
dnes hrá: MP3, AAC (ADTS), Ogg Opus a Ogg FLAC, HLS. Živý FLAC bez Ogg a Vorbis zatiaľ nie (kroky R4, R9).

Slušne: User-Agent s odkazom na repozitár, jedna požiadavka naraz, 1 s medzi požiadavkami do adresára; pri 429 koniec.

Výstup: `<výstup>` (tvar STANICE.TXT – hlavička `#`, riadky `id|meno|krajina|skupiny|vlajky|kodek|tok|hls|adresa`)
a súhrn v Markdowne na štandardný výstup (aj čo neprešlo a prečo).

Použitie: python3 nastroje/radia_zoznam.py <výstup STANICE.TXT>   (len v CI – sieť)
          python3 nastroje/radia_zoznam.py --skusky                (bez siete)
Len štandardná knižnica Pythonu. Návratový kód 0 = zapísané, 1 = priveľa staníc neprešlo alebo chyba.
"""

import datetime
import json
import re
import socket
import sys
import time
import unicodedata
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

KOREN = Path(__file__).resolve().parent.parent
KURATOR = KOREN / "lyra" / "radia" / "KURATOR.TXT"
AGENT = "ORCHIDEA-LYRA/1.0 (https://github.com/tarzanislav/orchidea; nastroje/radia_zoznam.py)"
ZALOZNE_SERVERY = ["de1.api.radio-browser.info", "fi1.api.radio-browser.info", "at1.api.radio-browser.info",
                   "nl1.api.radio-browser.info"]
HRATELNE = {"mp3", "aac", "hls"}  # Opus a FLAC v Ogg až po kroku R4 (prehrávač živého prúdu)
SONDA_BAJTOV = 32 * 1024
SONDA_S = 8.0
NAJMENEJ_STANIC = 35
SKUPINY = {"sk", "cz", "vazna", "jazz", "relax", "detske", "spravy", "vesmir", "svet", "pop"}
VLAJKY = {"verejnopravne", "bez-reklamy", "cista-hudba", "posluchaci"}


class Zastav(Exception):
    pass


def bez_diakritiky(t: str) -> str:
    return "".join(c for c in unicodedata.normalize("NFD", t) if unicodedata.category(c) != "Mn").casefold()


def podpis_mena(meno: str) -> str:
    """Rovnaká stanica pod iným zápisom („Rock Radio“ = „Radio ROCK“): slová bez diakritiky, bez slova rádio."""
    slova = re.findall(r"[0-9a-z]+", re.sub(r"(.)\1{2,}", r"\1", bez_diakritiky(meno)))
    return " ".join(sorted(set(slova) - {"radio", "radi", "fm"}))


def latinkou(meno: str) -> bool:
    """Štartovací zoznam SK a CZ len s menami latinkou (iné písmo = vysielanie pre inú krajinu)."""
    return all(not c.isalpha() or bez_diakritiky(c).isascii() for c in meno)


# ------------------------------------------------------------------------------------------------- kurátorský zoznam


def citaj_kurator(text: str):
    """Riadky → (stanice, top): stanica = dict(id, meno, krajina, skupiny, vlajky, adresa, hladaj)."""
    stanice, top, idy = [], [], set()
    for i, r in enumerate(text.splitlines(), 1):
        if not r.strip() or r.startswith("#"):
            continue
        p = [x.strip() for x in r.split("|")]
        if p[0] == "top":
            if len(p) != 5:
                raise ValueError(f"riadok {i}: top má 5 polí")
            top.append({"krajina": p[1], "pocet": int(p[2]), "skupiny": p[3].split(","),
                        "vylucit": [bez_diakritiky(x) for x in p[4].split(",") if x]})
            continue
        if len(p) != 7:
            raise ValueError(f"riadok {i}: čakám 7 polí, je {len(p)}")
        id_, meno, krajina, skupiny, vlajky, adresa, hladaj = p
        skupiny = [s for s in skupiny.split(",") if s]
        vlajky = [v for v in vlajky.split(",") if v]
        if id_ in idy or not id_.replace("-", "").isalnum() or id_ != id_.lower():
            raise ValueError(f"riadok {i}: zlé alebo opakované id {id_!r}")
        if not set(skupiny) <= SKUPINY or not set(vlajky) <= VLAJKY or len(krajina) != 2:
            raise ValueError(f"riadok {i}: neznáma skupina, vlajka alebo krajina")
        if adresa == "-" and hladaj == "-":
            raise ValueError(f"riadok {i}: chýba adresa aj hľadanie")
        idy.add(id_)
        stanice.append({"id": id_, "meno": meno, "krajina": krajina, "skupiny": skupiny, "vlajky": vlajky,
                        "adresa": None if adresa == "-" else adresa,
                        "hladaj": None if hladaj == "-" else tuple(hladaj.rsplit("@", 1))})
    return stanice, top


# ------------------------------------------------------------------------------------------------- sonda


def rozpoznaj(typ: str, d: bytes) -> str | None:
    """Formát prúdu z Content-Type a prvých bajtov."""
    typ = (typ or "").split(";")[0].strip().lower()
    if d.lstrip().startswith(b"#EXTM3U") or "mpegurl" in typ:
        return "hls"
    if d.startswith(b"OggS"):
        hlava = d[:512]
        if b"OpusHead" in hlava:
            return "opus"
        if b"\x7fFLAC" in hlava:
            return "oggflac"
        if b"\x01vorbis" in hlava:
            return "vorbis"
        return "ogg"
    if d.startswith(b"fLaC"):
        return "flac"
    # ADTS: 12 bitov synchronizácie, vrstva 00; MPEG audio: 11 bitov, vrstva ≠ 00 – nájsť dva rámce za sebou
    for i in range(min(len(d) - 7, 8192)):
        if d[i] != 0xFF:
            continue
        b1 = d[i + 1]
        if b1 & 0xF6 == 0xF0:
            dlzka = ((d[i + 3] & 0x03) << 11) | (d[i + 4] << 3) | (d[i + 5] >> 5)
            j = i + dlzka
            if dlzka > 7 and j + 1 < len(d) and d[j] == 0xFF and d[j + 1] & 0xF6 == 0xF0:
                return "aac"
        elif b1 & 0xE0 == 0xE0 and b1 & 0x06 != 0:
            if typ in ("audio/mpeg", "audio/mp3", "audio/x-mpeg") or d.startswith(b"ID3"):
                return "mp3"
    if typ in ("audio/aac", "audio/aacp", "audio/x-aac"):
        return "aac"
    if typ in ("audio/mpeg", "audio/mp3"):
        return "mp3"
    return None


def sonda(adresa: str):
    """(formát, tok kb/s alebo None, chyba alebo None)."""
    req = urllib.request.Request(adresa, headers={"User-Agent": AGENT, "Icy-MetaData": "1"})
    try:
        with urllib.request.urlopen(req, timeout=SONDA_S) as r:
            typ = r.headers.get("Content-Type", "")
            tok = r.headers.get("icy-br")
            zaciatok, d = time.monotonic(), b""
            while len(d) < SONDA_BAJTOV and time.monotonic() - zaciatok < SONDA_S:
                kus = r.read(4096)
                if not kus:
                    break
                d += kus
    except urllib.error.HTTPError as e:
        return None, None, f"HTTP {e.code}"
    except Exception as e:  # noqa: BLE001
        return None, None, type(e).__name__
    f = rozpoznaj(typ, d)
    try:
        tok = int(str(tok).split(",")[0]) if tok else None
    except ValueError:
        tok = None
    if f is None:
        return None, tok, f"neznámy formát ({typ or 'bez typu'}, {len(d)} B)"
    if f not in HRATELNE:
        return f, tok, f"formát {f} LÝRA zatiaľ nehrá"
    return f, tok, None


# ------------------------------------------------------------------------------------------------- Radio Browser


class Adresar:
    def __init__(self, ziskaj=None):
        self.server = None
        self.ziskaj = ziskaj or self._ziskaj

    def servery(self):
        mena = []
        try:
            for ip in {a[4][0] for a in socket.getaddrinfo("all.api.radio-browser.info", 443, proto=socket.IPPROTO_TCP)}:
                try:
                    mena.append(socket.gethostbyaddr(ip)[0])
                except OSError:
                    pass
        except OSError:
            pass
        return sorted(set(mena)) + [s for s in ZALOZNE_SERVERY if s not in mena]

    def _ziskaj(self, cesta: str):
        time.sleep(1.0)
        if self.server is None:
            for s in self.servery():
                try:
                    self._get(s, "/json/stats")
                    self.server = s
                    break
                except Zastav:
                    raise
                except Exception:  # noqa: BLE001
                    continue
            if self.server is None:
                raise SystemExit("Radio Browser: žiadny server neodpovedá")
        return self._get(self.server, cesta)

    def _get(self, server: str, cesta: str):
        req = urllib.request.Request(f"https://{server}{cesta}", headers={"User-Agent": AGENT})
        try:
            with urllib.request.urlopen(req, timeout=20) as r:
                return json.load(r)
        except urllib.error.HTTPError as e:
            if e.code == 429:
                raise Zastav("Radio Browser 429") from e
            raise

    def hladaj(self, meno: str, krajina: str):
        q = urllib.parse.urlencode({"name": meno, "countrycode": krajina, "hidebroken": "true", "order": "votes",
                                    "reverse": "true", "limit": "30"})
        return self.ziskaj(f"/json/stations/search?{q}")

    def top(self, krajina: str):
        q = urllib.parse.urlencode({"countrycode": krajina, "hidebroken": "true", "order": "votes",
                                    "reverse": "true", "limit": "80"})
        return self.ziskaj(f"/json/stations/search?{q}")


def kandidati(vysledky, meno: str):
    """Stanice adresára zoradené: všetky slová mena v názve, hrateľný kodek, dobrý tok, hlasy."""
    slova = bez_diakritiky(meno).split()

    def kluc(s):
        n = bez_diakritiky(s.get("name", ""))
        kodek = (s.get("codec") or "").upper()
        tok = s.get("bitrate") or 0
        return (
            not all(w in n for w in slova),
            kodek not in ("MP3", "AAC", "AAC+"),
            not 96 <= tok <= 320,
            -(s.get("votes") or 0),
        )

    v = [s for s in vysledky if s.get("lastcheckok") == 1 and s.get("url_resolved")]
    return sorted(v, key=kluc)


def zostav(stanice, top, adresar, sonduj=sonda, zaznam=print):
    """Vráti (riadky výstupu, neprešli [(id, dôvod)])."""
    vysledok, chyby, adresy = [], [], set()

    def pridaj(st, adresa, f, tok):
        adresy.add(adresa)
        vysledok.append("|".join([st["id"], st["meno"].replace("|", "/"), st["krajina"], ",".join(st["skupiny"]),
                                  ",".join(st["vlajky"]), f, str(tok or 0), "1" if f == "hls" else "0", adresa]))

    for st in stanice:
        duvod = None
        if st["adresa"]:
            f, tok, duvod = sonduj(st["adresa"])
            if duvod is None:
                pridaj(st, st["adresa"], f, tok)
                continue
        if st["hladaj"]:
            meno, krajina = st["hladaj"]
            for k in kandidati(adresar.hladaj(meno, krajina), meno)[:4]:
                if not all(w in bez_diakritiky(k["name"]) for w in bez_diakritiky(meno).split()):
                    break
                f, tok, d = sonduj(k["url_resolved"])
                if d is None:
                    pridaj(st, k["url_resolved"], f, tok or k.get("bitrate"))
                    duvod = None
                    break
                duvod = d
            else:
                duvod = duvod or "v adresári nenájdená"
        if duvod is not None or not vysledok or not vysledok[-1].startswith(st["id"] + "|"):
            chyby.append((st["id"], duvod or "v adresári nenájdená"))
    mena = {podpis_mena(r.split("|")[1]) for r in vysledok}  # tá istá stanica len raz v celom zozname
    for t in top:
        n = 0
        for s in kandidati(adresar.top(t["krajina"]), ""):
            meno = s["name"].strip()
            nm = podpis_mena(meno)
            if n >= t["pocet"] or any(w in bez_diakritiky(meno) for w in t["vylucit"]) or nm in mena or not latinkou(meno):
                continue
            if (s.get("codec") or "").upper() not in ("MP3", "AAC", "AAC+") or s["url_resolved"] in adresy:
                continue
            f, tok, d = sonduj(s["url_resolved"])
            if d is not None:
                continue
            mena.add(nm)
            st = {"id": "rb-" + s["stationuuid"].replace("-", "")[:10], "meno": meno, "krajina": t["krajina"],
                  "skupiny": t["skupiny"], "vlajky": []}
            pridaj(st, s["url_resolved"], f, tok or s.get("bitrate"))
            n += 1
        zaznam(f"- top {t['krajina']}: {n} z {t['pocet']}")
    return vysledok, chyby


# ------------------------------------------------------------------------------------------------- skúšky


def skusky():
    st, top = citaj_kurator(KURATOR.read_text(encoding="utf-8"))
    assert len(st) >= 40 and len(top) == 2, (len(st), len(top))
    assert all(s["adresa"] or s["hladaj"] for s in st)
    assert podpis_mena("Rock Radio") == podpis_mena("Radio ROCK") == "rock"
    assert podpis_mena("Impuls Ráááádio") == podpis_mena("Rádio Impuls")
    assert podpis_mena("RÁDIO VLNA") != podpis_mena("RÁDIO VLNA Classic Rock")
    assert latinkou("Rádio BLANÍK") and latinkou("ČRo D-dur") and not latinkou("Свобода")
    for zle in ("a | b", "x | X | SK | sk | | - | -", "x | m | SK | zle | | - | -"):
        try:
            citaj_kurator(zle)
            raise AssertionError(zle)
        except ValueError:
            pass
    # rozpoznanie formátu
    adts = bytes([0xFF, 0xF1, 0x50, 0x80, 0x02, 0x1F, 0xFC]) + bytes(9)
    assert rozpoznaj("", adts * 3) == "aac"
    assert rozpoznaj("audio/mpeg", bytes([0xFF, 0xFB, 0x90, 0x64]) * 4) == "mp3"
    assert rozpoznaj("", b"OggS" + bytes(24) + b"OpusHead") == "opus"
    assert rozpoznaj("", b"OggS" + bytes(24) + b"\x01vorbis") == "vorbis"
    assert rozpoznaj("", b"fLaC\x00") == "flac"
    assert rozpoznaj("application/vnd.apple.mpegurl", b"#EXTM3U\n") == "hls"
    assert rozpoznaj("text/html", b"<html>") is None
    # zostavenie s náhradou adresára a sondy
    stanice = [
        {"id": "a", "meno": "Rádio A", "krajina": "SK", "skupiny": ["sk"], "vlajky": [], "adresa": "http://a/ok",
         "hladaj": ("Rádio A", "SK")},
        {"id": "b", "meno": "Rádio B", "krajina": "SK", "skupiny": ["sk"], "vlajky": ["verejnopravne"],
         "adresa": "http://b/zle", "hladaj": ("Radio B", "SK")},
        {"id": "c", "meno": "Nikde", "krajina": "SK", "skupiny": ["sk"], "vlajky": [], "adresa": None,
         "hladaj": ("Nikde", "SK")},
    ]

    class Adr:
        def hladaj(self, meno, krajina):
            if meno == "Radio B":
                return [{"name": "Iné", "url_resolved": "http://x", "lastcheckok": 1, "codec": "MP3"},
                        {"name": "Rádio B Slovensko", "url_resolved": "http://b/rb", "lastcheckok": 1,
                         "codec": "MP3", "bitrate": 128, "votes": 5}]
            return []

        def top(self, krajina):
            return [{"name": "Rádio A", "url_resolved": "http://a/ok", "lastcheckok": 1, "codec": "MP3",
                     "stationuuid": "u1"},
                    {"name": "Expres", "url_resolved": "http://e", "lastcheckok": 1, "codec": "AAC",
                     "stationuuid": "12345678-9abc-def0-0000-000000000000", "bitrate": 128, "votes": 9},
                    {"name": "STVR niečo", "url_resolved": "http://s", "lastcheckok": 1, "codec": "MP3",
                     "stationuuid": "u3"}]

    def snd(a):
        return {"http://a/ok": ("mp3", 128, None), "http://b/rb": ("aac", None, None),
                "http://e": ("aac", 128, None)}.get(a, (None, None, "HTTP 404"))

    v, ch = zostav(stanice, [{"krajina": "SK", "pocet": 2, "skupiny": ["sk"], "vylucit": ["stvr"]}], Adr(), snd,
                   zaznam=lambda *_: None)
    assert v == [
        "a|Rádio A|SK|sk||mp3|128|0|http://a/ok",
        "b|Rádio B|SK|sk|verejnopravne|aac|128|0|http://b/rb",
        "rb-123456789a|Expres|SK|sk||aac|128|0|http://e",
    ], v
    assert ch == [("c", "v adresári nenájdená")], ch
    print(f"skúšky OK (staníc v kurátorskom zozname {len(st)})")


# ------------------------------------------------------------------------------------------------- hlavný beh


def main():
    a = sys.argv[1:]
    if a == ["--skusky"]:
        skusky()
        return
    if len(a) != 1:
        raise SystemExit(__doc__)
    stanice, top = citaj_kurator(KURATOR.read_text(encoding="utf-8"))
    try:
        riadky, chyby = zostav(stanice, top, Adresar())
    except Zastav as e:
        raise SystemExit(f"prerušené: {e}")
    print(f"- staníc v zozname: {len(riadky)}; z kurátorského zoznamu neprešlo {len(chyby)}")
    for i, d in chyby:
        print(f"  - {i}: {d}")
    if len(riadky) < NAJMENEJ_STANIC:
        raise SystemExit(f"len {len(riadky)} staníc (čakám aspoň {NAJMENEJ_STANIC}) – zoznam sa nezapíše")
    with open(a[0], "w", encoding="utf-8") as f:
        f.write(f"# zabudovaný štartovací zoznam rádií LÝRY (H430) – {datetime.date.today().isoformat()}; "
                "vytvoril nastroje/radia_zoznam.py z lyra/radia/KURATOR.TXT\n")
        f.write("# adresy: kurátorský zoznam a Radio Browser (údaje sú voľné dielo), každá overená sondou\n")
        f.write("# id|meno|krajina|skupiny|vlajky|kodek|tok|hls|adresa\n")
        for r in riadky:
            f.write(r + "\n")


if __name__ == "__main__":
    main()
