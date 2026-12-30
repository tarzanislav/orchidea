#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Nezávislý rozhodca dekodéra MPEG-4 časť 2 (DivX, Xvid): náhodné platné toky, ktoré prejdú každý kód tabuliek a
každý druh predikcie, a toky dvoch skutočných kodérov (FFmpeg a Xvid) dekóduje náš dekodér aj FFmpeg a snímky sa
porovnajú.

Tabuľky sa čítajú priamo z `mpeg4-dekoder/src/tabulky.rs`: chybný kód by FFmpeg prečítal inak a snímky by sa líšili.

FFmpeg beží v jednom vlákne: vo viacerých si prekladané obrazy B berú vektory z iného vlákna a výsledok je náhodný. A bez
vektorových inštrukcií, lebo s nimi pohyb celého obrazu počíta menej presne.
Známe odchýlky FFmpegu od normy, ktorým sa toky vyhýbajú: vektor posledného bloku pred deliacou značkou vynuluje,
vektor pod okrajom obrazu s výškou mimo násobku 16 skráti, polia na štvrť bodu počíta po ôsmich stĺpcoch a pri posune
celého obrazu s presnosťou na polbod dá priemerný vektor o jednotku menší.

Použitie: python3 -I nastroje/mpeg4_rozhodca.py <program mpeg4_yuv> <priečinok> [<počet tokov>]
"""
import pathlib
import random
import re
import subprocess
import sys

KOREN = pathlib.Path(__file__).resolve().parent.parent
ZDROJ = (KOREN / "mpeg4-dekoder/src/tabulky.rs").read_text(encoding="utf-8")
CIKCAK = [int(x) for x in re.findall(r"\d+", re.search(
    r"const CIKCAK: \[u8; 64\] = \[(.*?)\];", (KOREN / "mpeg2-dekoder/src/tabulky.rs").read_text(encoding="utf-8"),
    re.S).group(1))]
VYPLN = 20


def cast(meno):
    return re.search(rf"const {meno}: [^=]*= (.*?);\n", ZDROJ, re.S).group(1)


def kody(meno):
    return {VYPLN if h == "VYPLN" else int(h): k for k, h in re.findall(r'\("([01]+)", (\w+)\)', cast(meno))}


def koeficienty(meno):
    v = {}
    for p, n, k in re.findall(r'\((\d), (\d+), &\[(.*?)\]\)', cast(meno), re.S):
        for h, kod in enumerate(re.findall(r'"([01]+)"', k), 1):
            v[int(p), int(n), h] = kod
    return v


TAB = {m: kody(m) for m in ("MCBPC_INTRA", "MCBPC_INTER", "CBPY", "VEKTOR", "JAS", "FARBA", "DRAHA")}
KOEF = [koeficienty("INTER"), koeficienty("INTRA")]
UNIK = re.search(r'const UNIK: &str = "([01]+)"', ZDROJ).group(1)
NAJVIAC = [{(p, n): max(h for q, m, h in t if (q, m) == (p, n)) for p, n, _ in t} for t in KOEF]
NUL = [{(p, h): max(n for q, n, g in t if (q, g) == (p, h)) for p, _, h in t} for t in KOEF]
MATICE = [[int(x) for x in re.findall(r"\d+", m)] for m in re.findall(r"\[\s*([\d,\s]+?)\s*\]", cast("MATICE"))]


class Zapis:
    def __init__(self):
        self.b, self.dlzka = [], 0

    def n(self, v, n):
        assert 0 <= v < 1 << n or n == 0 == v, (v, n)
        self.k(format(v, f"0{n}b") if n else "")

    def k(self, kod):
        self.b.append(kod)
        self.dlzka += len(kod)

    def vypln(self):
        """Nula a jednotky po koniec bajtu."""
        self.k("0" + "1" * (7 - self.dlzka % 8))

    def bajty(self):
        s = "".join(self.b)
        assert len(s) % 8 == 0
        return int(s, 2).to_bytes(len(s) // 8, "big") if s else b""


def podiel(a, b):
    """Zaokrúhlený na najbližšie, polovica od nuly."""
    return (abs(a) + b // 2) // b * (1 if a >= 0 else -1)


class Tok:
    def __init__(self, semeno, sirka, vyska):
        r = self.r = random.Random(semeno)
        self.w, self.h = sirka, vyska
        self.von, self.pouzite = bytearray(), set()
        self.verzia = r.choice([1, 2, 2, 2])
        self.prekladany = r.random() < 0.4
        self.stvrt = self.verzia > 1 and r.random() < 0.4
        # počet bodov a presnosť
        self.gmc = r.choice([(b, p) for b in range(4) for p in range(4) if p or b > 1]) if self.verzia > 1 and \
            r.random() < 0.5 else None
        self.znacky = r.random() < 0.3
        self.matice = None
        self.hlavicka()

    def jednotka(self, kod, z):
        self.von += bytes([0, 0, 1, kod]) + z.bajty()

    def matica(self, z, i):
        r = self.r
        m = [r.randint(8, 60) for _ in range(64)]
        n = r.choice([64, 64, r.randint(1, 63)])
        for j in range(n, 64):
            m[j] = m[n - 1]
        for v in m[:n]:
            z.n(v, 8)
        if n < 64:
            z.n(0, 8)
        for v, j in zip(m, CIKCAK):
            self.matice[i][j] = v

    def hlavicka(self):
        r, z = self.r, Zapis()
        z.n(0, 1), z.n(17 if self.verzia > 1 else 1, 8)
        z.n(self.verzia > 1, 1)
        if self.verzia > 1:
            z.n(self.verzia, 4), z.n(1, 3)
        z.n(r.choice([1, 2, 3]), 4)
        z.n(1, 1), z.n(1, 2), z.n(0, 1), z.n(0, 1)
        z.n(0, 2), z.n(1, 1)
        self.dielov = r.choice([25, 30, 1000, 30000, 1])
        self.bitov = max((self.dielov - 1).bit_length(), 1)
        z.n(self.dielov, 16), z.n(1, 1), z.n(0, 1), z.n(1, 1), z.n(self.w, 13), z.n(1, 1), z.n(self.h, 13), z.n(1, 1)
        z.n(self.prekladany, 1), z.n(1, 1)
        z.n(2 if self.gmc else 0, 1 if self.verzia == 1 else 2)
        if self.gmc:
            z.n(self.gmc[0], 6), z.n(self.gmc[1], 2), z.n(0, 1)
        z.n(0, 1)
        podla_matice = r.random() < 0.5
        z.n(podla_matice, 1)
        if podla_matice:
            self.matice = [list(m) for m in MATICE]
            for i in range(2):
                vlastna = r.random() < 0.5
                z.n(vlastna, 1)
                if vlastna:
                    self.matica(z, i)
        if self.verzia > 1:
            z.n(self.stvrt, 1)
        z.n(1, 1), z.n(not self.znacky, 1), z.n(0, 1)
        if self.verzia > 1:
            z.n(0, 1), z.n(0, 1)
        z.n(0, 1)
        z.vypln()
        self.jednotka(0x00, Zapis())
        self.jednotka(0x20, z)

    def cas(self, z, t):
        """Čas obrazu; `t` je v snímkach, sekunda má 25 snímok (pri jednom dieli jednu)."""
        diel = t if self.dielov == 1 else t * self.dielov // 25
        sekund = diel // self.dielov
        zaklad = self.zaklady[0 if self.druh == "B" else 1]
        if self.druh != "B":
            self.zaklady = [self.zaklady[1], sekund]
        z.k("1" * (sekund - zaklad) + "0")
        z.n(1, 1), z.n(diel % self.dielov, self.bitov), z.n(1, 1)

    zaklady = [0, 0]

    def rozdiel(self, z, v, n):
        z.n(v if v >= 0 else v + (1 << n) - 1, n)

    def draha(self, z):
        for v in self.body:
            n = abs(v).bit_length()
            z.k(TAB["DRAHA"][n])
            self.pouzite.add(("draha", n))
            self.rozdiel(z, v, n)
            z.n(1, 1)

    def obraz(self, druh, t):
        r, z = self.r, Zapis()
        self.druh = druh
        z.n("IPBS".index(druh), 2)
        self.cas(z, t)
        z.n(1, 1)
        if druh in "PS":
            z.n(r.randint(0, 1), 1)
        kod = r.randint(0, 7)
        self.prah = [99, 13, 15, 17, 19, 21, 23, 0][kod]
        z.n(kod, 3)
        self.ine = 0
        if self.prekladany:
            self.ine = r.randint(0, 1)
            z.n(r.randint(0, 1), 1), z.n(self.ine, 1)
        if druh == "S":
            velky = r.choice([0, 3, 20, 60])
            self.body = [r.randint(-velky, velky) for _ in range(2 * self.gmc[0])]
            if not self.gmc[1]:
                self.body[2] = self.body[2] or 5
            self.draha(z)
        self.krok = r.randint(1, 31)
        z.n(self.krok, 5)
        self.f = [r.randint(1, 5), r.randint(1, 5)]
        if druh != "I":
            z.n(self.f[0], 3)
        if druh == "B":
            z.n(self.f[1], 3)
        self.mb = (self.w + 15) // 16
        pocet = self.mb * ((self.h + 15) // 16)
        self.cislo, self.pamat = 0, {}
        if druh != "B":
            self.nove_preskocene = {}
        for a in range(pocet):
            if self.znacky and a and r.random() < 0.08:
                self.znacka(z, a, pocet, t)
            if druh == "B":
                self.makroblok_b(z, a)
            else:
                self.makroblok(z, a)
        z.vypln()
        self.jednotka(0xB6, z)

    def znacka(self, z, a, pocet, t):
        z.vypln()
        nul = 16 if self.druh == "I" else 15 + self.f[0]
        z.n(1, nul + 1), z.n(a, (pocet - 1).bit_length())
        self.krok = self.r.randint(1, 31)
        z.n(self.krok, 5)
        znova = self.r.random() < 0.4
        z.n(znova, 1)
        if znova:
            diel = t if self.dielov == 1 else t * self.dielov // 25
            z.k("0"), z.n(1, 1), z.n(diel % self.dielov, self.bitov), z.n(1, 1), z.n("IPBS".index(self.druh), 2)
            z.n([99, 13, 15, 17, 19, 21, 23, 0].index(self.prah), 3)
            if self.druh == "S":
                self.draha(z)
            if self.druh != "I":
                z.n(self.f[0], 3)
        self.cislo += 1

    def vektor(self, z, f):
        for _ in range(2):
            n = self.r.choice([0, 0, 1, 2, 3, self.r.randint(0, 32)])
            z.k(TAB["VEKTOR"][n])
            self.pouzite.add(("vektor", n))
            if n:
                z.n(self.r.randint(0, 1), 1), z.n(self.r.randrange(1 << (f - 1)), f - 1)

    def makroblok(self, z, a):
        r = self.r
        if self.druh != "I":
            preskoceny = r.random() < 0.2
            z.n(preskoceny, 1)
            if preskoceny:
                self.nove_preskocene[a] = self.druh == "P"
                return
        tab = TAB["MCBPC_INTRA" if self.druh == "I" else "MCBPC_INTER"]
        if r.random() < 0.03:
            z.k(tab[VYPLN])
            if self.druh != "I":
                z.n(0, 1)
        kod = r.choice([k for k in tab if k != VYPLN])
        self.pouzite.add((self.druh == "I", kod))
        z.k(tab[kod])
        druh, farby = kod >> 2, kod & 3
        intra = druh >= 3
        gmc = False
        if self.druh == "S" and druh < 2:
            gmc = r.random() < 0.5
            z.n(gmc, 1)
        ac = intra and r.random() < 0.6
        if intra:
            z.n(ac, 1)
        jas = r.randint(0, 15)
        z.k(TAB["CBPY"][jas if intra else 15 - jas])
        self.pouzite.add(("cbpy", jas))
        zvlast = self.krok < self.prah
        if druh in (1, 4):
            o = r.randint(0, 3)
            z.n(o, 2)
            self.krok = min(max(self.krok + [-1, -2, 1, 2][o], 1), 31)
        bloky = jas << 2 | farby
        if self.prekladany:
            if intra or bloky:
                z.n(r.randint(0, 1), 1)
        if not intra and not gmc:
            polia = False
            if self.prekladany and druh < 2:
                polia = not self.stvrt and r.random() < 0.5
                z.n(polia, 1)
                if polia:
                    z.n(r.randint(0, 3), 2)
            for _ in range(4 if druh == 2 else 2 if polia else 1):
                self.vektor(z, self.f[0])
        if intra:
            self.pamat[a] = (self.cislo, self.krok, [None] * 6, [None] * 6)
        for i in range(6):
            ma = bloky >> (5 - i) & 1
            if intra:
                self.blok_intra(z, a, i, ma, zvlast, ac)
            elif ma:
                self.koeficienty(z, 0, {}, False)

    def makroblok_b(self, z, a):
        r = self.r
        if self.preskocene.get(a):
            return
        modb = r.choice(["1", "01", "00", "00"])
        z.k(modb)
        if modb == "1":
            return
        druh = r.choice(["1", "01", "001", "0001"])
        z.k(druh)
        self.pouzite.add(("b", druh))
        bloky = r.randint(0, 63) if modb == "00" else 0
        if modb == "00":
            z.n(bloky, 6)
        if druh != "1" and bloky:
            o = r.choice(["0", "10", "11"])
            z.k(o)
            self.krok = min(max(self.krok + {"0": 0, "10": -2, "11": 2}[o], 1), 31)
        polia = False
        if self.prekladany:
            if bloky:
                z.n(r.randint(0, 1), 1)
            if druh != "1":
                polia = not self.stvrt and r.random() < 0.5
                z.n(polia, 1)
        smery = {"1": [], "01": [0, 1], "001": [1], "0001": [0]}[druh]
        if polia:
            for _ in smery:
                z.n(r.randint(0, 3), 2)
        for s in smery:
            for _ in range(2 if polia else 1):
                self.vektor(z, self.f[s])
        if druh == "1":
            self.vektor(z, 1)
        for i in range(6):
            if bloky >> (5 - i) & 1:
                self.koeficienty(z, 0, {}, False)

    def blok_intra(self, z, a, i, ma, zvlast, ac):
        r = self.r

        def sused(dx, dy):
            if not 0 <= a % self.mb + dx < self.mb:
                return None
            p = self.pamat.get(a + dx + dy * self.mb)
            return p if p and p[0] == self.cislo else None
        tu = self.pamat[a]
        l, u, h = [((sused(-1, 0), 1), (sused(-1, -1), 3), (sused(0, -1), 2)),
                   ((tu, 0), (sused(0, -1), 2), (sused(0, -1), 3)),
                   ((sused(-1, 0), 3), (sused(-1, 0), 1), (tu, 0)),
                   ((tu, 2), (tu, 0), (tu, 1))][i] if i < 4 else [(sused(x, y), i) for x, y in ((-1, 0), (-1, -1), (0, -1))]
        dc = [p[2][b] if p else 1024 for p, b in (l, u, h)]
        zhora = abs(dc[0] - dc[1]) < abs(dc[1] - dc[2])
        zdroj, b = h if zhora else l
        q = self.krok
        if i < 4:
            mierka = 8 if q < 5 else 2 * q if q < 9 else q + 8 if q < 25 else 2 * q - 16
        else:
            mierka = 8 if q < 5 else (q + 13) // 2 if q < 25 else q - 6
        predpoved = (dc[2 if zhora else 0] + mierka // 2) // mierka
        novy = r.randint(0, 2047 // mierka) if r.random() < 0.3 else min(predpoved, 2047 // mierka)
        zmena = novy - predpoved
        if not zvlast and not ma:
            zmena = 0
        tu[2][i] = max(0, min(2047, (predpoved + zmena) * mierka))
        # predpoveď AC: koľko sa pripočíta na ktoré miesto
        k = {}
        if ac and zdroj:
            for j, v in enumerate(zdroj[3][b][0 if zhora else 1], 1):
                k[j if zhora else 8 * j] = podiel(v * zdroj[1], q)
        if zvlast:
            n = abs(zmena).bit_length()
            z.k(TAB["FARBA" if i >= 4 else "JAS"][n])
            self.pouzite.add(("dc", i >= 4, n))
            self.rozdiel(z, zmena, n)
            if n > 8:
                z.n(1, 1)
        poradie = self.poradie(ac, zhora)
        if ma:
            self.koeficienty(z, 1 if zvlast else 0, k, True, poradie, zmena)
        tu[3][i] = [[k.get(j, 0) for j in range(1, 8)], [k.get(8 * j, 0) for j in range(1, 8)]]

    def poradie(self, ac, zhora):
        if self.ine or ac and not zhora:
            return ZVISLE
        return VODOROVNE if ac else CIKCAK

    def koeficienty(self, z, od, k, intra, poradie=None, dc=0):
        """Náhodné koeficienty; `k` sú už predpovedané hodnoty, ktoré sa s nimi sčítajú."""
        r, t = self.r, int(intra)
        poradie = poradie or (ZVISLE if self.ine else CIKCAK)
        zoznam = [(0, dc)] if dc and od == 0 else []
        i = max(od, t)
        for _ in range(r.choice([1, 1, 2, 5, 20])):
            i += r.choice([0, 0, 1, 2, r.randint(0, 40)])
            if i > 63:
                break
            miesto = poradie[i]
            h, m = r.choice([1, 1, 2, 3, r.randint(1, 30), r.randint(1, 2047)]), k.get(miesto, 0)
            vaha = self.matice[1 - t][miesto] if self.matice else 16
            # norma hodnoty obmedzí, platné kodéry sa tam nedostanú
            while h and (2 * (h + abs(m)) + 1) * vaha * self.krok // 16 > 1900:
                h //= 2
            if h == 0:
                break
            zoznam.append((i, h if r.random() < 0.5 else -h))
            k[miesto] = m + zoznam[-1][1]
            i += 1
        if not zoznam:
            # blok bez koeficientov sa nesmie poslať
            m = k.get(poradie[63], 0)
            zoznam.append((63, -1 if m > 0 else 1))
            k[poradie[63]] = m + zoznam[-1][1]
        predosle = od - 1
        for i, v in zoznam:
            self.koeficient(z, int(i == zoznam[-1][0]), i - predosle - 1, v, t)
            predosle = i

    def koeficient(self, z, p, nul, v, t):
        h, tab = abs(v), KOEF[t]
        znak = int(v < 0)
        moznosti = []
        if (p, nul, h) in tab:
            moznosti += [(0, (p, nul, h))] * 6
        najviac = NAJVIAC[t].get((p, nul), 0)
        if (p, nul, h - najviac) in tab:
            moznosti.append((1, (p, nul, h - najviac)))
        m = nul - NUL[t].get((p, h), 99) - 1
        if (p, m, h) in tab:
            moznosti.append((2, (p, m, h)))
        moznosti.append((3, None))
        ako, kluc = self.r.choice(moznosti)
        self.pouzite.add(("únik", t, ako))
        if ako == 3:
            z.k(UNIK), z.k("11"), z.n(p, 1), z.n(nul, 6), z.n(1, 1), z.n(v & 4095, 12), z.n(1, 1)
            return
        z.k(["", UNIK + "0", UNIK + "10"][ako])
        self.pouzite.add((t, *kluc))
        z.k(tab[kluc]), z.n(znak, 1)


VODOROVNE = [int(x) for x in re.findall(r"\d+", cast("VODOROVNE"))]
ZVISLE = [int(x) for x in re.findall(r"\d+", re.search(
    r"const PRE_POLIA: \[u8; 64\] = \[(.*?)\];", (KOREN / "mpeg2-dekoder/src/tabulky.rs").read_text(encoding="utf-8"),
    re.S).group(1))]


def vyrob(semeno, sirka, vyska):
    t = Tok(semeno, sirka, vyska)
    s = "S" if t.gmc else "P"
    if t.znacky:
        postup = [("I", 0), ("P", 1), (s, 2), ("P", 3)]
    else:
        postup = [("I", 0), ("P", 3), ("B", 1), ("B", 2), (s, 6), ("B", 4), ("B", 5), ("I", 8), ("B", 7)]
    t.preskocene = {}
    for druh, cas in postup:
        t.obraz(druh, cas)
        if druh != "B":
            t.preskocene = t.nove_preskocene
    return t


KODERY = [
    ("mpeg4", "-g 25 -bf 2 -qscale 4 -flags +mv4+aic"),
    ("mpeg4", "-g 25 -bf 2 -qscale 6 -mpeg_quant 1 -flags +mv4+aic"),
    ("mpeg4", "-g 25 -bf 2 -qscale 4 -flags +qpel+mv4+aic"),
    ("mpeg4", "-g 25 -bf 2 -qscale 4 -flags +ildct+ilme+mv4+aic -alternate_scan 1"),
    ("mpeg4", "-g 25 -bf 0 -qscale 4 -ps 400 -flags +mv4"),
    ("libxvid", "-g 50 -bf 2 -qscale 4 -flags +mv4+aic"),
    ("libxvid", "-g 50 -bf 2 -qscale 4 -mpeg_quant 1 -flags +mv4+aic+qpel"),
    ("libxvid", "-g 50 -bf 0 -qscale 4 -gmc 1 -flags +mv4+aic"),
    ("libxvid", "-g 50 -bf 2 -qscale 5 -gmc 1 -flags +mv4+aic+qpel"),
]


def porovnaj(program, kam, tok, meno):
    """Počet bodov, počet iných o viac ako jeden stupeň a najväčší rozdiel. O jeden stupeň sa líši zaokrúhlenie
    presnej polovice: náš dekodér ju dáva nahor ako kodéry, FFmpeg s presnou transformáciou na párne číslo."""
    nas, ich = kam / "nas.yuv", kam / "ich.yuv"
    v = subprocess.run([program, tok, nas], capture_output=True, text=True)
    if v.returncode or "chýb 0," not in v.stderr:
        sys.exit(f"{meno}: náš dekodér: {v.stderr}")
    ffmpeg = ["ffmpeg", "-y", "-loglevel", "warning", "-cpuflags", "0", "-threads", "1", "-flags", "+bitexact", "-idct",
              "faani", "-f", "m4v", "-i", tok, "-f", "rawvideo", "-pix_fmt", "yuv420p", "-fps_mode", "passthrough", ich]
    v = subprocess.run(ffmpeg, capture_output=True, text=True)
    if v.returncode or re.search("error|invalid|damaged|marker", v.stderr, re.I):
        sys.exit(f"{meno}: FFmpeg: {v.stderr}")
    a, b = nas.read_bytes(), ich.read_bytes()
    # prázdny obraz na konci toku FFmpeg zopakuje, my nie
    if not a or not 0 <= len(b) - len(a) <= len(a) // 20:
        sys.exit(f"{meno}: rôzny počet snímok ({len(a)} a {len(b)} bajtov)")
    rozdiely = [abs(p - q) for p, q in zip(a, b) if p != q]
    return len(a), sum(d > 1 for d in rozdiely), max(rozdiely, default=0)


def main():
    program, kam = sys.argv[1], pathlib.Path(sys.argv[2])
    pocet = int(sys.argv[3]) if len(sys.argv) > 3 else 120
    kam.mkdir(parents=True, exist_ok=True)
    zle = []
    for i, (koder, volby) in enumerate(KODERY):
        tok = kam / f"koder_{i}.m4v"
        v = subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-f", "lavfi", "-i",
                            "testsrc2=size=352x288:rate=25:duration=2,rotate=0.05*sin(t*3):c=gray", "-pix_fmt",
                            "yuv420p", "-c:v", koder, *volby.split(), "-f", "m4v", tok], capture_output=True, text=True)
        if v.returncode:
            sys.exit(f"kodér {koder} {volby}: {v.stderr}")
        bodov, inych, najviac = porovnaj(program, kam, tok, f"{koder} {volby}")
        print(f"{koder} {volby}: iných {inych} z {bodov} bodov, najviac o {najviac} z 255")
        if najviac > 8 or inych * 200 > bodov:
            zle.append(koder + " " + volby)
    pouzite, najhorsi, inych, bodov = set(), 0, 0, 0
    for semeno in range(pocet):
        sirka, vyska = [(96, 64), (176, 96), (720, 32), (64, 128)][semeno % 4]
        t = vyrob(semeno, sirka, vyska)
        pouzite |= t.pouzite
        tok = kam / "tok.m4v"
        tok.write_bytes(t.von)
        opis = {k: v for k, v in vars(t).items() if k in ("verzia", "prekladany", "stvrt", "gmc", "znacky", "dielov")}
        b, i, n = porovnaj(program, kam, tok, f"tok {semeno} {opis} matice {bool(t.matice)}")
        bodov, inych, najhorsi = bodov + b, inych + i, max(najhorsi, n)
        if n > 8 or i * 100 > b:
            sys.exit(f"tok {semeno} ({sirka} × {vyska}, {opis}, matice {bool(t.matice)}): iných {i} z {b}, najviac o {n}")
    chyba = [(i, *k) for i in range(2) for k in KOEF[i] if (i, *k) not in pouzite]
    chyba += [(d, k) for d, m in ((True, "MCBPC_INTRA"), (False, "MCBPC_INTER")) for k in TAB[m]
              if k != VYPLN and (d, k) not in pouzite]
    chyba += [("cbpy", k) for k in range(16) if ("cbpy", k) not in pouzite]
    chyba += [("vektor", k) for k in TAB["VEKTOR"] if ("vektor", k) not in pouzite]
    chyba += [("draha", k) for k in TAB["DRAHA"] if k < 7 and ("draha", k) not in pouzite]
    chyba += [("dc", c, n) for c in (False, True) for n in range(9) if ("dc", c, n) not in pouzite]
    chyba += [("únik", t, a) for t in range(2) for a in range(4) if ("únik", t, a) not in pouzite]
    print(f"{pocet} tokov, {bodov} bodov: iných {inych} (najviac o {najhorsi} z 255), neskúšané kódy: {chyba or 'žiadne'}")
    if chyba or zle or inych * 200 > bodov:
        sys.exit(f"skúška neprešla {zle}")


if __name__ == "__main__":
    main()
