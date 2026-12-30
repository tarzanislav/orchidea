#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Nezávislý rozhodca dekodéra MPEG-2 a MPEG-1: náhodné platné toky, ktoré prejdú každý kód tabuliek a každý druh
predikcie (aj tie, čo bežné kodéry nepoužívajú), dekóduje náš dekodér aj FFmpeg a snímky sa porovnajú.

Tabuľky sa čítajú priamo z `mpeg2-dekoder/src/tabulky.rs`: chybný kód by FFmpeg prečítal inak a snímky by sa líšili.

Použitie: python3 -I nastroje/mpeg2_rozhodca.py <program mpeg2_yuv> <priečinok> [<počet tokov>]
"""
import pathlib
import random
import re
import subprocess
import sys

KOREN = pathlib.Path(__file__).resolve().parent.parent
ZDROJ = (KOREN / "mpeg2-dekoder/src/tabulky.rs").read_text(encoding="utf-8")


def cast(meno):
    return re.search(rf"const {meno}: [^=]*= (.*?);\n", ZDROJ, re.S).group(1)


def kody(meno):
    znacky = {"PRESKOK": 34, "VYPLN": 35, "KVANT": 1, "VPRED": 2, "VZAD": 4, "KOEFICIENTY": 8, "INTRA": 16}
    v = {}
    for kod, hodnota in re.findall(r'\("([01]+)", ([^)]*?)\)', cast(meno)):
        v[sum(znacky[x] if x in znacky else int(x) for x in hodnota.split(" | "))] = kod
    return v


def koeficienty(vlastne, koniec):
    v = {(int(n), int(h)): k for m in (vlastne, "SPOLOCNE") for k, n, h in
         re.findall(r'\("([01]+)", (\d+), (\d+)\)', cast(m))}
    return v, re.search(r'"([01]+)"', cast(koniec)).group(1)


def cisla(meno):
    return [int(x) for x in re.findall(r"\d+", cast(meno))]


ADRESA, BLOKY, VEKTOR = kody("ADRESA"), kody("BLOKY"), kody("VEKTOR")
DRUH = {"I": kody("DRUH_I"), "P": kody("DRUH_P"), "B": kody("DRUH_B")}
VELKOST = [kody("JAS"), kody("FARBA")]
KOEF = [koeficienty("NULA", "KONIEC_NULA"), koeficienty("JEDEN", "KONIEC_JEDEN")]
CIKCAK, PRE_POLIA, MATICA, NELINEARNE = (cisla(m) for m in ("CIKCAK", "PRE_POLIA", "MATICA_INTRA", "NELINEARNE"))
KVANT, VPRED, VZAD, SKOEF, INTRA = 1, 2, 4, 8, 16


class Zapis:
    def __init__(self):
        self.b = []

    def n(self, v, n):
        assert 0 <= v < 1 << n, (v, n)
        self.b.append(format(v, f"0{n}b") if n else "")

    def k(self, kod):
        self.b.append(kod)

    def bajty(self):
        s = "".join(self.b)
        s += "0" * (-len(s) % 8)
        return int(s, 2).to_bytes(len(s) // 8, "big") if s else b""


def pol(x):
    """Polovica zaokrúhlená od nuly."""
    return (x + (x > 0)) >> 1


class Tok:
    def __init__(self, r, mpeg1, sirka, vyska):
        self.r, self.mpeg1, self.w, self.h = r, mpeg1, sirka, vyska
        self.von = bytearray()
        self.pouzite = set()

    def jednotka(self, kod, z):
        self.von += bytes([0, 0, 1, kod]) + z.bajty()

    def sekvencia(self):
        r, z = self.r, Zapis()
        z.n(self.w, 12), z.n(self.h, 12), z.n(r.choice([1, 2, 3]) if not self.mpeg1 else 1, 4), z.n(3, 4)
        z.n(50_000, 18), z.n(1, 1), z.n(200, 10), z.n(0, 1)
        self.matice = [MATICA, [16] * 64]
        for i in range(2):
            vlastna = r.random() < 0.4
            z.n(vlastna, 1)
            if vlastna:
                self.matice[i] = [r.randint(16, 60) for _ in range(64)]
                for j in CIKCAK:
                    z.n(self.matice[i][j], 8)
        self.jednotka(0xB3, z)
        self.cele = self.mpeg1 or r.random() < 0.25
        if not self.mpeg1:
            z = Zapis()
            z.n(1, 4), z.n(0x44, 8), z.n(self.cele, 1), z.n(1, 2), z.n(0, 4), z.n(0, 12), z.n(1, 1), z.n(0, 8)
            z.n(0, 1), z.n(0, 7)
            self.jednotka(0xB5, z)
        z = Zapis()
        z.n(1 << 12, 25), z.n(1, 1), z.n(0, 1)
        self.jednotka(0xB8, z)

    def obraz(self, druh, poradie):
        """Jeden obraz: snímka alebo dve polia."""
        r = self.r
        if self.cele or r.random() < 0.5:
            self.cast(druh, poradie, None, False)
        else:
            prve = r.randint(0, 1)
            self.cast(druh, poradie, prve, False)
            # druhé pole P sa smie pozerať aj na predošlú snímku, tá pri úplne prvej nie je
            druhe = "P" if druh == "I" and poradie and r.random() < 0.7 else druh
            self.cast(druhe, poradie, 1 - prve, True)

    def cast(self, druh, poradie, pole, druhe):
        r = self.r
        self.druh, self.pole, self.druhe = druh, pole, druhe
        z = Zapis()
        z.n(poradie, 10), z.n("IPB".index(druh) + 1, 3), z.n(0xFFFF, 16)
        self.cele_body = [0, 0]
        self.f = [[r.randint(4, 7) for _ in range(2)] for _ in range(2)]
        for i in range({"I": 0, "P": 1, "B": 2}[druh]):
            if self.mpeg1:
                self.cele_body[i] = r.random() < 0.3
                self.f[i] = [self.f[i][0]] * 2
                z.n(self.cele_body[i], 1), z.n(self.f[i][0], 3)
            else:
                z.n(0, 1), z.n(7, 3)
        z.n(0, 1)
        self.jednotka(0x00, z)
        self.presnost, self.tabulka1, self.ine, self.nelin, self.skryte = 0, 0, 0, 0, 0
        self.len_snimkove, self.horne_skor = 1, 1
        if not self.mpeg1:
            self.presnost, self.tabulka1, self.nelin = r.randint(0, 3), r.randint(0, 1), r.randint(0, 1)
            self.ine, self.skryte = r.randint(0, 1), r.randint(0, 1)
            okamih = self.cele or (pole is None and r.random() < 0.4)
            self.len_snimkove = int(self.cele or (pole is None and r.random() < 0.3))
            self.horne_skor = 0 if pole is not None or self.cele else r.randint(0, 1)
            z = Zapis()
            z.n(8, 4)
            for s in range(2):
                for t in range(2):
                    pouzity = druh == "B" or (s == 0 and (druh == "P" or self.skryte))
                    z.n(self.f[s][t] if pouzity else 15, 4)
            z.n(self.presnost, 2), z.n(3 if pole is None else pole + 1, 2), z.n(self.horne_skor, 1)
            for v in (self.len_snimkove, self.skryte, self.nelin, self.tabulka1, self.ine, 0, int(okamih), int(okamih)):
                z.n(v, 1)
            z.n(0, 1)
            self.jednotka(0xB5, z)
        self.mbw, self.mbh = self.w // 16, self.h // (16 if pole is None else 32)
        for y in range(self.mbh):
            # riadok môže mať viac rezov
            hranice = [0] + (sorted(r.sample(range(1, self.mbw), 1)) if r.random() < 0.4 else []) + [self.mbw]
            for a, b in zip(hranice, hranice[1:]):
                self.rez(y, a, b)

    def nastav_krok(self, z):
        self.kod_kroku = self.r.choice([1, 2, 3, 5, 9, 14, 20, 31])
        self.krok = NELINEARNE[self.kod_kroku] if self.nelin else 2 * self.kod_kroku
        z.n(self.kod_kroku, 5)

    def nuluj(self):
        self.pmv = [[[0, 0], [0, 0]], [[0, 0], [0, 0]]]

    def rez(self, y, od, po):
        r, z = self.r, Zapis()
        self.nastav_krok(z)
        if r.random() < 0.2:
            z.n(1, 1), z.n(0 if self.mpeg1 else 0, 8)
        z.n(0, 1)
        self.nuluj()
        self.dc = [128 << self.presnost] * 3
        self.smery = 0
        preskocene, posledny = 0, od - 1
        for x in range(od, po):
            stred = od < x < po - 1
            if stred and self.druh != "I" and r.random() < self.podiel_preskocenych and self.smie_preskocit(x, y):
                continue
            n = x - posledny if x > od else x + 1
            self.pouzite.add(("adresa", (n - 1) % 33 + 1))
            if self.mpeg1 and r.random() < 0.1:
                z.k(ADRESA[35])
            while n > 33:
                z.k(ADRESA[34])
                n -= 33
            z.k(ADRESA[n])
            if x > od and x - posledny > 1:
                self.dc = [128 << self.presnost] * 3
                if self.druh == "P":
                    self.nuluj()
            posledny = x
            self.makroblok(z, x, y)
        self.jednotka(y + 1, z)

    def smie_preskocit(self, x, y):
        if self.druh == "P":
            return True
        if any(self.cele_body[s] and self.smery & [VPRED, VZAD][s] for s in range(2)):
            # FFmpeg 6.1 pri preskočenom makrobloku zabudne vektor v celých bodoch zdvojnásobiť
            return False
        return self.smery and all(
            not self.smery & [VPRED, VZAD][s] or self.vojde_sa(x, y * 16, 16, self.pmv[0][s], s) for s in range(2))

    def vojde_sa(self, x, y, vyska, v, s, pole=None):
        """Ostane blok s vektorom v polbodoch v predlohe?"""
        pole = self.pole is not None if pole is None else pole
        riadkov = self.h // 2 if pole else self.h
        v = [a << self.cele_body[s] for a in v]
        return 0 <= 32 * x + v[0] <= 2 * (self.w - 16) and 0 <= 2 * y + v[1] <= 2 * (riadkov - vyska)

    def makroblok(self, z, x, y):
        r = self.r
        druh = r.choice(list(DRUH[self.druh]))
        self.pouzite.add((self.druh, druh))
        z.k(DRUH[self.druh][druh])
        smery = druh & (VPRED | VZAD)
        snimka = self.pole is None
        intra = druh & INTRA
        pohyb = 2 if snimka else 1
        if smery and not (snimka and self.len_snimkove):
            mozne = [1, 2] + ([3] if self.druh == "P" and self.dual_da else [])
            pohyb = r.choice(mozne)
            if pohyb == 3 and self.dual(x, y) is None:
                pohyb = 1
            z.n(pohyb, 2)
            self.pouzite.add(("pohyb", snimka, pohyb))
        if snimka and not self.len_snimkove and druh & (INTRA | SKOEF):
            z.n(r.randint(0, 1), 1)
        if druh & KVANT:
            self.nastav_krok(z)
        if intra and self.skryte:
            self.vektory(z, VPRED, 2 if snimka else 1, x, y)
            z.n(1, 1)
        elif intra or (not smery and self.druh == "P"):
            self.nuluj()
        else:
            self.vektory(z, smery, pohyb, x, y)
        if intra:
            self.smery = 0
        else:
            self.smery = smery or VPRED
            self.dc = [128 << self.presnost] * 3
        bloky = 63 if intra else 0
        if not intra and druh & SKOEF:
            bloky = r.choice([b for b in BLOKY if b])
            self.pouzite.add(("bloky", bloky))
            z.k(BLOKY[bloky])
        for i in range(6):
            if bloky & (32 >> i):
                self.blok(z, i, intra)

    def zlozka(self, z, s, t, ciel, predpoved):
        """Zapíše zložku vektora tak, aby vyšla `ciel`."""
        rr = self.f[s][t] - 1
        rozsah = 32 << rr
        assert -rozsah // 2 <= ciel < rozsah // 2
        d = ciel - predpoved
        if d < -rozsah // 2:
            d += rozsah
        elif d >= rozsah // 2:
            d -= rozsah
        if d == 0:
            z.k(VEKTOR[0])
            return
        velkost = ((abs(d) - 1) >> rr) + 1
        self.pouzite.add(("vektor", velkost))
        z.k(VEKTOR[velkost]), z.n(d < 0, 1), z.n((abs(d) - 1) & ((1 << rr) - 1), rr)

    def nahodny(self, x, y, vyska, s, pole):
        """Náhodný vektor, s ktorým blok ostane v predlohe."""
        riadkov = self.h // 2 if pole else self.h
        cb = self.cele_body[s]
        v = []
        for t, (od, po) in enumerate([(-32 * x, 2 * (self.w - 16) - 32 * x), (-2 * y, 2 * (riadkov - vyska) - 2 * y)]):
            od, po = -(-od >> cb), po >> cb
            najviac = 16 << (self.f[s][t] - 1)
            # zvislý vektor na pole v snímke sa pamätá dvojnásobný
            if t == 1 and pole and self.pole is None:
                najviac //= 2
            od, po = max(od, -najviac), min(po, najviac - 1)
            if self.r.random() < 0.5:
                od, po = max(od, min(-3, po)), min(po, max(3, od))
            v.append(self.r.randint(od, po))
        return v

    def dual(self, x, y):
        """Vektor a oprava, pri ktorých sa zmestí aj odvodený vektor."""
        snimka = self.pole is None
        my, vyska = (y * 8, 8) if snimka else (y * 16, 16)
        for _ in range(20):
            v = self.nahodny(x, my, vyska, 0, True)
            o = [self.r.randint(-1, 1) for _ in range(2)]
            ok = True
            for p in ([0, 1] if snimka else [self.pole]):
                m = 1 if not snimka or (p == 0) == bool(self.horne_skor) else 3
                odv = [pol(v[0] * m) + o[0], pol(v[1] * m) + (1 if p else -1) + o[1]]
                ok = ok and self.vojde_sa(x, my, vyska, odv, 0, True)
            if ok:
                self.pripraveny = (v, o)
                return v
        return None

    def vektory(self, z, smery, pohyb, x, y):
        snimka = self.pole is None
        dva = pohyb == (1 if snimka else 2)
        for s in range(2):
            if not smery & [VPRED, VZAD][s]:
                continue
            for i in range(2 if dva else 1):
                oprava = None
                if pohyb == 3:
                    v, oprava = self.pripraveny
                    delene = snimka
                else:
                    if dva or not snimka:
                        z.n(self.r.randint(0, 1), 1)
                    delene = snimka and dva
                    if snimka:
                        my, vyska = (y * 8, 8) if dva else (y * 16, 16)
                    else:
                        my, vyska = (y * 16 + 8 * i, 8) if dva else (y * 16, 16)
                    v = self.nahodny(x, my, vyska, s, not snimka or dva)
                for t in range(2):
                    deli = delene and t == 1
                    p = self.pmv[i][s][t]
                    self.zlozka(z, s, t, v[t], p >> 1 if deli else p)
                    self.pmv[i][s][t] = v[t] * 2 if deli else v[t]
                    if oprava:
                        z.k({0: "0", 1: "10", -1: "11"}[oprava[t]])
            if not dva:
                self.pmv[1][s] = list(self.pmv[0][s])

    def blok(self, z, i, intra):
        r = self.r
        j = 0
        tab, koniec = KOEF[1 if intra and self.tabulka1 else 0]
        if intra:
            c = 0 if i < 4 else i - 3
            novy = r.randint(0, (256 << self.presnost) - 1) if r.random() < 0.3 else self.dc[c]
            d = novy - self.dc[c]
            self.dc[c] = novy
            n = abs(d).bit_length()
            z.k(VELKOST[min(c, 1)][n])
            self.pouzite.add(("dc", min(c, 1), n))
            z.n(d if d >= 0 else d + (1 << n) - 1, n)
            j = 1
        prvy = not intra
        for _ in range(r.choice([0, 1, 2, 5, 20]) if intra else r.choice([1, 2, 5, 20])):
            unik = r.random() < 0.15
            if unik:
                nul, h = r.randint(0, 20), r.choice([1, 3, 60, 127, 128, 200, 255] + ([] if self.mpeg1 else [900, 2047]))
            else:
                nul, h = r.choice(list(tab))
            if j + nul > 63:
                if not prvy:
                    break
                nul, h, unik = 0, 1, False
            miesto = (PRE_POLIA if self.ine else CIKCAK)[j + nul]
            vaha = self.matice[0 if intra else 1][miesto] * self.krok
            # norma hodnoty obmedzí, FFmpeg nie; platné kodéry sa tam nedostanú
            while (h * vaha // 16 if intra else (2 * h + 1) * vaha // 32) > 2047:
                nul, h, unik = 0, h // 2, True
                miesto = (PRE_POLIA if self.ine else CIKCAK)[j]
                vaha = self.matice[0 if intra else 1][miesto] * self.krok
            if h == 0:
                break
            zaporny = r.randint(0, 1)
            if prvy and (nul, h) == (0, 1) and not unik:
                z.k("1")
                z.n(zaporny, 1)
            elif unik:
                z.k("000001"), z.n(nul, 6)
                v = -h if zaporny else h
                if not self.mpeg1:
                    z.n(v & 4095, 12)
                elif h < 128:
                    z.n(v & 255, 8)
                else:
                    z.n(128 if zaporny else 0, 8), z.n(v & 255, 8)
            else:
                self.pouzite.add((id(tab), nul, h))
                z.k(tab[nul, h]), z.n(zaporny, 1)
            prvy = False
            j += nul + 1
            if j > 63:
                break
        if prvy:
            # prázdny blok sa nesmie poslať
            z.k("1"), z.n(0, 1)
        z.k(koniec)


def vyrob(semeno, mpeg1, sirka, vyska):
    t = Tok(random.Random(semeno), mpeg1, sirka, vyska)
    t.podiel_preskocenych = t.r.choice([0.1, 0.5, 0.97])
    t.dual_da = t.r.random() < 0.5
    t.sekvencia()
    # poradie v toku a poradie zobrazenia; pri dual prime nesmú medzi predlohami byť obrazy B
    if t.dual_da:
        postup = [("I", 0), ("P", 1), ("I", 2), ("P", 3)]
    else:
        postup = [("I", 0), ("P", 3), ("B", 1), ("B", 2), ("I", 5), ("B", 4)]
    for druh, poradie in postup:
        t.obraz(druh, poradie)
    t.von += bytes([0, 0, 1, 0xB7])
    return t


def main():
    program, kam = sys.argv[1], pathlib.Path(sys.argv[2])
    pocet = int(sys.argv[3]) if len(sys.argv) > 3 else 120
    kam.mkdir(parents=True, exist_ok=True)
    pouzite, najhorsi, inych, bodov = set(), 0, 0, 0
    for semeno in range(pocet):
        mpeg1 = semeno % 4 == 3
        sirka, vyska = [(96, 64), (176, 96), (720, 64), (64, 128)][semeno // 4 % 4]
        t = vyrob(semeno, mpeg1, sirka, vyska)
        pouzite |= {(p[0] == id(KOEF[1][0]), *p[1:]) if isinstance(p[0], int) else p for p in t.pouzite}
        tok = kam / ("tok.m1v" if mpeg1 else "tok.m2v")
        tok.write_bytes(t.von)
        nas, ich = kam / "nas.yuv", kam / "ich.yuv"
        v = subprocess.run([program, tok, nas], capture_output=True, text=True)
        if v.returncode or "chýb 0," not in v.stderr:
            sys.exit(f"tok {semeno}: náš dekodér: {v.stderr}")
        v = subprocess.run(["ffmpeg", "-y", "-loglevel", "warning", "-idct", "faani", "-f", "mpegvideo", "-i", tok, "-f",
                            "rawvideo", "-pix_fmt", "yuv420p", "-fps_mode", "passthrough", ich], capture_output=True, text=True)
        if v.returncode or re.search("error|invalid|damaged|boundary", v.stderr, re.I):
            sys.exit(f"tok {semeno}: FFmpeg: {v.stderr}")
        a, b = nas.read_bytes(), ich.read_bytes()
        if len(a) != len(b) or not a:
            sys.exit(f"tok {semeno}: rôzny počet snímok ({len(a)} a {len(b)} bajtov)")
        rozdiely = [abs(p - q) for p, q in zip(a, b) if p != q]
        bodov, inych = bodov + len(a), inych + len(rozdiely)
        if rozdiely and max(rozdiely) > 3:
            sys.exit(f"tok {semeno} (MPEG-{2 - mpeg1}, {sirka} × {vyska}): rozdiel {max(rozdiely)} z 255")
        najhorsi = max([najhorsi, *rozdiely])
    chyba = [(i == 1, *k) for i in range(2) for k in KOEF[i][0] if (i == 1, *k) not in pouzite]
    chyba += [("bloky", b) for b in BLOKY if b and ("bloky", b) not in pouzite]
    chyba += [(d, k) for d in DRUH for k in DRUH[d] if (d, k) not in pouzite]
    chyba += [("vektor", v) for v in VEKTOR if v and ("vektor", v) not in pouzite]
    chyba += [("adresa", v) for v in ADRESA if v < 34 and ("adresa", v) not in pouzite]
    chyba += [("dc", c, n) for c in range(2) for n in VELKOST[c] if ("dc", c, n) not in pouzite]
    chyba += [("pohyb", s, p) for s in (True, False) for p in (1, 2, 3) if ("pohyb", s, p) not in pouzite]
    print(f"{pocet} tokov, {bodov} bodov: iných {inych} (najviac o {najhorsi} z 255), neskúšané kódy: {chyba or 'žiadne'}")
    if chyba or inych * 200 > bodov:
        sys.exit("skúška neprešla")


if __name__ == "__main__":
    main()
