#!/usr/bin/env python3
"""Rozhodca dekodéra Vorbis proti FFmpegu.

Rozhoduje libvorbis, pôvodná knižnica Xiph.Org. Vlastný dekodér FFmpegu je presnejší na porovnanie (32 bitov), ale
verzia 8.0.1 sa na časti platných tokov líši od libvorbis aj od FFmpegu 6.1. Keď nás libvorbis potvrdí, taký rozdiel
sa len vypíše.

1. Skutočné kodéry (libvorbis a vlastný kodér FFmpegu): kvality, frekvencie, 1 až 8 kanálov, Ogg, WebM a MKV.
   V Oggu musí sedieť aj dĺžka na vzorku.
2. Náhodné toky podľa normy: vlastné nastavenie s náhodnými knihami kódov, podlahami druhu 0 a 1, zvyškami druhu
   0, 1 a 2, skupinami a dvojicami kanálov. Kódy sú úplné, takže telom paketu môžu byť náhodné bity. Kodéry
   veľkú časť normy nepoužívajú.
3. Voliteľne priečinok so skúšobnými súbormi.

Použitie: over_vorbis.py <media_mpa> <priečinok> [počet náhodných tokov] [priečinok so súbormi]
"""
import os
import random
import re
import struct
import subprocess
import sys

import numpy as np

# Najväčší pomer rozdielu k signálu (efektívne hodnoty). Presnosť 32-bitových čísel je okolo 1e-7, len ostré vrcholy
# krivky druhu 0 v náhodných tokoch ju vo FFmpegu zhoršia.
HRANICA, HRANICA_NAHODNE = 1e-6, 1e-3
ZVUK = "0.25*sin(2*PI*{f}*t)+0.1*sin(2*PI*{g}*t)+0.3*(random({i})-0.5)*exp(-25*mod(t+0.07*{i}\\,0.5))"

KODERY = [(f"q{q}", ["-q:a", str(q)], 44100, 2) for q in (-1, 0, 2, 4, 6, 8, 10)]
KODERY += [(f"f{f}", ["-q:a", "4"], f, 2) for f in (8000, 11025, 16000, 22050, 32000, 48000, 96000, 192000)]
KODERY += [(f"k{k}", ["-q:a", "3"], 48000, k) for k in range(1, 9)]
KODERY += [("tok", ["-b:a", "96k"], 44100, 2), ("ffmpeg", None, 44100, 2)]


def spusti(*prikaz):
    return subprocess.run(prikaz, capture_output=True, text=True)


# poradie kanálov Vorbis v našom poradí; libvorbis cez FFmpeg ho necháva z toku
PORADIE = {3: [0, 2, 1], 5: [0, 2, 1, 3, 4], 6: [0, 2, 1, 4, 5, 3], 7: [0, 2, 1, 5, 6, 4, 3],
           8: [0, 2, 1, 6, 7, 4, 5, 3]}


def porovnaj(program, cesta, presna_dlzka, libvorbis=False):
    nas, ref = cesta + ".nas", cesta + ".ref"
    r = spusti(program, "--kontajner", cesta, nas)
    f = spusti("ffmpeg", "-v", "error", "-y", "-c:a", "libvorbis" if libvorbis else "vorbis", "-i", cesta, "-map", "0:a:0", "-f", "f32le", ref)
    if r.returncode or f.returncode:
        return None, f"náš {r.returncode} {r.stderr[-150:]} · FFmpeg {f.returncode} {f.stderr[:150]}".replace("\n", " ")
    a, b = np.fromfile(nas, "<f4").astype("f8"), np.fromfile(ref, "<f4").astype("f8")
    chyb = int(re.search(r"chyb=(\d+)", r.stdout)[1])
    n = min(len(a), len(b))
    for c in (nas, ref):
        os.remove(c)
    if chyb or n == 0 or (presna_dlzka and len(a) != len(b)):
        return None, f"chýb {chyb}, vzoriek {len(a)} a {len(b)}"
    if libvorbis:
        # libvorbis cez FFmpeg dáva 16 bitov orezaných k nule a na rozsah
        with open(cesta, "rb") as f:
            k = f.read().split(b"\x01vorbis", 1)[1][4]
        a = a.reshape(-1, k)[:, PORADIE.get(k, range(k))].ravel()
        najviac = abs(np.clip(a[:n] * 32767, -32768, 32767) - b[:n] * 32768).max()
        return (0 if najviac < 1.05 else 1), f"{n} vzoriek, najviac {najviac:.2f} stupňa"
    sila = np.sqrt((b[:n] ** 2).mean())
    pomer = np.sqrt(((a[:n] - b[:n]) ** 2).mean()) / max(sila, 1e-30)
    return pomer, f"{n} vzoriek, rozdiel / signál {pomer:.1e}"


class Zapis:
    """Bity od najnižšieho (Vorbis I, 2.1)."""

    def __init__(self):
        self.v, self.n = 0, 0

    def daj(self, x, n):
        assert 0 <= x < 1 << n
        self.v |= x << self.n
        self.n += n

    def bajty(self):
        return self.v.to_bytes((self.n + 7) // 8, "little")


def ilog(x):
    return x.bit_length()


def cislo32(mantisa, exponent):
    return (abs(mantisa) | (exponent + 788) << 21) | (mantisa < 0) << 31


def uplne_dlzky(r, n):
    """Dĺžky úplného Huffmanovho stromu s n listami."""
    d = [0]
    while len(d) < n:
        i = r.choice([i for i, x in enumerate(d) if x < 12])
        x = d.pop(i) + 1
        d += [x, x]
    r.shuffle(d)
    return d


def kody(dlzky):
    """Každej položke najnižší voľný kód jej dĺžky (3.2.1); None = nepoužitá."""
    volne, von = [(0, 0)], []
    for d in dlzky:
        if not d:
            von.append(None)
            continue
        k, od = min((k, od) for k, od in volne if od <= d)
        volne.remove((k, od))
        volne += [(k | 1 << 32 - j, j) for j in range(od + 1, d + 1)]
        von.append((int(f"{k >> 32 - d:0{d}b}"[::-1], 2), d))
    return von


def kniha(r, w, poloziek, rozmer, krok=None, kladne=False, druhy=(1,)):
    """Zapíše náhodnú knihu a vráti (kódy, vektory). Bez kroku dáva len čísla, inak vektory s krokom 2^krok."""
    w.daj(0x564342, 24)
    w.daj(rozmer, 16)
    pouzitych = poloziek
    if r.random() < 0.3 and krok is not None:
        pouzitych = r.randint(max(2, poloziek // 2), poloziek)
    dlzky = uplne_dlzky(r, pouzitych)
    w.daj(poloziek, 24)
    if pouzitych == poloziek and r.random() < 0.3:
        dlzky.sort()
        w.daj(1, 1)
        w.daj(dlzky[0] - 1, 5)
        hotovo = 0
        for d in range(dlzky[0], dlzky[-1] + 1):
            w.daj(dlzky.count(d), ilog(poloziek - hotovo))
            hotovo += dlzky.count(d)
    else:
        riedke = pouzitych < poloziek or r.random() < 0.3
        dlzky += [0] * (poloziek - pouzitych)
        r.shuffle(dlzky)
        w.daj(0, 1)
        w.daj(riedke, 1)
        for d in dlzky:
            if riedke:
                w.daj(d > 0, 1)
            if d:
                w.daj(d - 1, 5)
    if krok is None:
        w.daj(0, 4)
        return kody(dlzky), None
    druh = r.choice(druhy)
    bitov = r.randint(1, 6)
    w.daj(druh, 4)
    najmensia, nasobok = r.randint(1, 40) * (1 if kladne else -1), r.randint(1, 9)
    postupne = r.random() < 0.3
    w.daj(cislo32(najmensia, krok), 32)
    w.daj(cislo32(nasobok, krok), 32)
    w.daj(bitov - 1, 4)
    w.daj(postupne, 1)
    if druh == 1:
        n = 0
        while (n + 1) ** rozmer <= poloziek:
            n += 1
    else:
        n = poloziek * rozmer
    cisla = [r.getrandbits(bitov) for _ in range(n)]
    for x in cisla:
        w.daj(x, bitov)
    vektory = []
    for i in range(poloziek):
        v, posledna = [], 0
        for j in range(rozmer):
            x = cisla[i // n ** j % n if druh == 1 else i * rozmer + j] * nasobok + najmensia + posledna
            posledna = x if postupne else 0
            v.append(x * 2.0 ** krok)
        vektory.append(v)
    return kody(dlzky), vektory


def odmocnina_lsp(koeficienty):
    """Najmenšia hodnota √(p + q) krivky podlahy druhu 0 (6.2.3)."""
    w = np.cos(np.linspace(0, np.pi, 2000))
    sucin = [np.prod([4 * (np.cos(c) - w) ** 2 for c in koeficienty[od::2]], axis=0) for od in (0, 1)]
    if len(koeficienty) % 2:
        return np.sqrt((1 - w * w) * sucin[1] + sucin[0] / 4).min()
    return np.sqrt((1 - w) / 2 * sucin[1] + (1 + w) / 2 * sucin[0]).min()


def nahodny_tok(r, cela_norma):
    """(tri hlavičky, zvukové pakety, granule po každom). Bez `cela_norma` len to, čo vie vlastný dekodér FFmpegu:
    knihy s vektormi druhu 1, podlaha až po koniec dlhého bloku, dva režimy a celé pakety. Výstup je tichý, aby sa
    zmestil do 16 bitov libvorbis."""
    kanalov = r.choice([1, 2, 2, 3, 4, 6, 8] if cela_norma else [1, 2, 2, 4, 8])
    frekvencia = r.choice([8000, 22050, 44100, 48000])
    b0 = r.randint(6, 11)
    b1 = r.randint(b0, 12)
    h1 = b"\x01vorbis" + struct.pack("<IBIiiiBB", 0, kanalov, frekvencia, 0, 0, 0, b0 | b1 << 4, 1)
    h2 = b"\x03vorbis" + struct.pack("<II", 0, 0) + b"\x01"
    w = Zapis()
    w.daj(int.from_bytes(b"\x05vorbis", "little"), 56)
    # knihy: 0–3 čísla pre podlahu, 4–6 triedy úsekov, 7–12 vektory zvyšku, 13–14 vektory podlahy druhu 0
    triedy_knihy = [(2, 3), (3, 2), (2, 4)]
    w.daj(15 - 1, 8)
    druhy, krok = (1, 2) if cela_norma else (1,), -12
    knihy = [kniha(r, w, n, 1) for n in (4, 16, 40, 64)]
    knihy += [kniha(r, w, tried ** rozmer, rozmer) for tried, rozmer in triedy_knihy]
    knihy += [kniha(r, w, r.randint(2, 90), r.choice([1, 2, 4, 8]), krok, druhy=druhy) for _ in range(6)]
    # koeficienty LSP majú rásť od 0 po π, preto malé kladné kroky
    knihy += [kniha(r, w, r.randint(2, 40), r.randint(1, 5), -10, True, druhy) for _ in range(2)]

    def kod(p, i):
        """Náhodná použitá položka knihy i do paketu; vráti jej číslo."""
        x = r.choice([x for x, k in enumerate(knihy[i][0]) if k])
        p.daj(*knihy[i][0][x])
        return x

    w.daj(0, 6)
    w.daj(0, 16)
    podlah = r.randint(1, 3)
    w.daj(podlah - 1, 6)
    zapisy = []
    for _ in range(podlah):
        if r.random() < 0.35:
            w.daj(0, 16)
            rad = r.randint(1, 30)
            w.daj(rad, 8)
            w.daj(frekvencia if r.random() < 0.7 else r.randint(4000, 60000), 16)
            w.daj(r.randint(16, 400), 16)
            bitov, posun = r.randint(6, 16), r.randint(20, 140)
            w.daj(bitov, 6)
            w.daj(posun, 8)
            knih = r.randint(1, 3)
            w.daj(knih - 1, 4)
            zoznam = [r.choice([13, 14]) for _ in range(knih)]
            for k in zoznam:
                w.daj(k, 8)

            def nula(p, rad=rad, bitov=bitov, posun=posun, zoznam=zoznam):
                i, koeficienty, telo = r.randrange(len(zoznam)), [], Zapis()
                while len(koeficienty) < rad:
                    vektor = knihy[zoznam[i]][1][kod(telo, zoznam[i])]
                    koeficienty += [x + (koeficienty or [0])[-1] for x in vektor]
                # výška podľa najväčšej hodnoty krivky, aby výstup ostal v rozumnom rozsahu
                najviac = posun + r.randint(-60, 0)
                vyska = int(najviac * odmocnina_lsp(koeficienty[:rad]) * ((1 << bitov) - 1) / posun)
                p.daj(min(max(vyska, 0), (1 << bitov) - 1), bitov)
                if vyska > 0:
                    p.daj(i, ilog(len(zoznam)))
                    p.daj(telo.v, telo.n)

            zapisy.append(nula)
            continue
        w.daj(1, 16)
        # najviac 6 bodov na úsek; pri najkratších blokoch by sa 48 rôznych bodov nezmestilo
        useky = [r.randint(0, 3) for _ in range(r.randint(0, 8 if b1 > 6 else 4))]
        w.daj(len(useky), 5)
        for u in useky:
            w.daj(u, 4)
        triedy = []
        for _ in range(max(useky, default=-1) + 1):
            rozmer, bitov, hlavna = r.randint(1, 6), r.randint(0, 3), r.randint(0, 3)
            podtriedy = [r.randint(0, 4) for _ in range(1 << bitov)]
            triedy.append((rozmer, bitov, hlavna, podtriedy))
            w.daj(rozmer - 1, 3)
            w.daj(bitov, 2)
            if bitov:
                w.daj(hlavna, 8)
            for x in podtriedy:
                w.daj(x, 8)
        nasobok = r.randint(0, 3)
        w.daj(nasobok, 2)
        bitov = r.randint(max(6, b0 - 2), 12) if cela_norma else b1 - 1
        bodov = sum(triedy[u][0] for u in useky)
        w.daj(bitov, 4)
        for x in r.sample(range(1, 1 << bitov), bodov):
            w.daj(x, bitov)

        def jeden(p, useky=useky, triedy=triedy, rozsah=[256, 128, 86, 64][nasobok]):
            p.daj(r.random() < 0.9, 1)
            if not p.v >> p.n - 1:
                return
            for _ in range(2):
                p.daj(r.randrange(rozsah), ilog(rozsah - 1))
            for u in useky:
                rozmer, bitov, hlavna, podtriedy = triedy[u]
                c = kod(p, hlavna) if bitov else 0
                for _ in range(rozmer):
                    k = podtriedy[c & (1 << bitov) - 1]
                    c >>= bitov
                    if k:
                        kod(p, k - 1)

        zapisy.append(jeden)
    # dva zvyšky pre krátky a dva pre dlhý blok: FFmpeg neprijme pásmo za koncom bloku
    w.daj(4 - 1, 6)
    druhy_zvysku = [r.randint(0, 2) for _ in range(4)]
    for i, druh in enumerate(druhy_zvysku):
        w.daj(druh, 16)
        miesta = (1 << [b0, b1][i // 2]) // 2 * (kanalov if druh == 2 and cela_norma else 1)
        # libvorbis ráta pri druhu 2 s úsekmi, ktoré sú násobkom počtu kanálov skupiny; FFmpegu 6.1 zase úseky
        # po 24 niekedy nevyjdú
        usek = 24 * r.randint(1, 2) if cela_norma else 8 * r.randint(1, 4)
        od = usek * r.randint(0, miesta // usek // 2)
        w.daj(od, 24)
        w.daj(od + usek * r.randint(1, max((miesta - od) // usek, 1)) if od < miesta else od, 24)
        w.daj(usek - 1, 24)
        i = r.randrange(3)
        w.daj(triedy_knihy[i][0] - 1, 6)
        w.daj(4 + i, 8)
        masky = [1 << r.randrange(8) | r.getrandbits(1) << r.randrange(8) for _ in range(triedy_knihy[i][0])]
        for m in masky:
            w.daj(m & 7, 3)
            w.daj(m > 7, 1)
            if m > 7:
                w.daj(m >> 3, 5)
        for m in masky:
            for _ in range(m.bit_count()):
                w.daj(r.randint(7, 12), 8)
    w.daj(2 - 1, 6)
    podlahy_kanalov = []
    for i in range(2):
        w.daj(0, 16)
        skupin = r.randint(1, min(kanalov, 3))
        w.daj(skupin > 1, 1)
        if skupin > 1:
            w.daj(skupin - 1, 4)
        # FFmpeg prechádza dvojice so spoločným kanálom odzadu, norma a libvorbis odpredu
        dvojic = r.randint(0, 3 if cela_norma else kanalov // 2) if kanalov > 1 else 0
        zamiesane = r.sample(range(kanalov), kanalov)
        w.daj(dvojic > 0, 1)
        if dvojic:
            w.daj(dvojic - 1, 8)
            for j in range(dvojic):
                for x in r.sample(range(kanalov), 2) if cela_norma else zamiesane[2 * j:2 * j + 2]:
                    w.daj(x, ilog(kanalov - 1))
        w.daj(0, 2)
        clenovia = [0] * kanalov
        if skupin > 1:
            while {clenovia.count(x) for x in range(skupin)} & ({0, 5, 7} if cela_norma else {0, 3, 5, 6, 7}):
                clenovia = [r.randrange(skupin) for _ in range(kanalov)]
            for x in clenovia:
                w.daj(x, 4)
        ktore = [r.randrange(podlah) for _ in range(skupin)]
        for x in ktore:
            w.daj(0, 8)
            w.daj(x, 8)
            w.daj(2 * i + r.randint(0, 1), 8)
        podlahy_kanalov.append([ktore[x] for x in clenovia])
    dlhe = [0, 1] + [r.randint(0, 1) for _ in range(r.randint(0, 3) if cela_norma else 0)]
    w.daj(len(dlhe) - 1, 6)
    for d in dlhe:
        w.daj(d, 1)
        w.daj(0, 32)
        w.daj(d, 8)
    w.daj(1, 1)
    cisla_rezimov = [r.randrange(len(dlhe)) for _ in range(24)]
    rezimy = [dlhe[x] for x in cisla_rezimov]
    pakety, granule, spolu = [], [], 0
    for i, m in enumerate(rezimy):
        p = Zapis()
        p.daj(0, 1)
        p.daj(cisla_rezimov[i], ilog(len(dlhe) - 1))
        if m:
            p.daj(rezimy[i - 1] if i else 1, 1)
            p.daj(rezimy[i + 1] if i + 1 < len(rezimy) else 1, 1)
        for x in podlahy_kanalov[m]:
            zapisy[x](p)
        # zvyšok sú náhodné bity: kódy sú úplné, takže každé niečo znamenajú
        n = kanalov * 25 << [b0, b1][m] - 1
        # pri druhu 0 zahodí libvorbis celý neúplný úsek, norma nechá, čo sa prečítalo
        if cela_norma and 0 not in druhy_zvysku and r.random() < 0.5:
            n = r.randrange(n)
        p.daj(r.getrandbits(n), n)
        pakety.append(p.bajty())
        if i:
            spolu += ((1 << [b0, b1][m]) + (1 << [b0, b1][rezimy[i - 1]])) // 4
        granule.append(spolu)
    return [h1, h2, w.bajty()], pakety, granule


CRC = []
for _i in range(256):
    _c = _i << 24
    for _ in range(8):
        _c = (_c << 1 ^ 0x04C11DB7) & 0xFFFFFFFF if _c >> 31 else _c << 1
    CRC.append(_c)


def ogg(hlavicky, pakety, granule):
    von, poradie = bytearray(), 0
    zoznam = [(hlavicky[0], 0), (hlavicky[1], 0), (hlavicky[2], 0)] + list(zip(pakety, granule))
    for i, (d, g) in enumerate(zoznam):
        segmenty = [255] * (len(d) // 255) + [len(d) % 255]
        for k in range(0, len(segmenty), 255):
            cast = segmenty[k:k + 255]
            koniec = k + 255 >= len(segmenty)
            priznaky = (k > 0) | (i == 0) << 1 | (koniec and i + 1 == len(zoznam)) << 2
            telo = d[k * 255:k * 255 + sum(cast)]
            h = struct.pack("<4sBBqIII", b"OggS", 0, priznaky, g if koniec else -1, 77, poradie, 0)
            s = bytearray(h + bytes([len(cast)]) + bytes(cast) + telo)
            c = 0
            for x in s:
                c = c << 8 & 0xFFFFFFFF ^ CRC[c >> 24 ^ x]
            s[22:26] = struct.pack("<I", c)
            von += s
            poradie += 1
    return bytes(von)


def main():
    program, kam = sys.argv[1], sys.argv[2]
    nahodnych = int(sys.argv[3]) if len(sys.argv) > 3 else 100
    os.makedirs(kam, exist_ok=True)
    zle, najviac, ffmpeg_inak = 0, 0.0, 0

    def zapis(meno, cesta, presna_dlzka, vypis=True, libvorbis=False):
        nonlocal zle, najviac, ffmpeg_inak
        pomer, text = porovnaj(program, cesta, presna_dlzka, libvorbis)
        dobre = pomer is not None and pomer < (HRANICA if vypis else HRANICA_NAHODNE)
        if not dobre and not libvorbis:
            pomer, druhy = porovnaj(program, cesta, presna_dlzka, True)
            if pomer == 0:
                dobre = True
                ffmpeg_inak += 1
                text += f"; libvorbis nás potvrdil ({druhy})"
        zle += not dobre
        najviac = max(najviac, pomer or 0) if vypis else najviac
        if vypis or not dobre:
            print(f"- {'✓' if dobre else '✗'} {meno}: {text}")
        return dobre

    for meno, nastavenie, frekvencia, kanalov in KODERY:
        zdroj = "|".join(ZVUK.format(f=200 + 77 * i, g=1500 + 611 * i, i=i) for i in range(kanalov))
        kodek = ["-c:a", "libvorbis", *nastavenie] if nastavenie else ["-c:a", "vorbis", "-strict", "-2"]
        cesta = os.path.join(kam, f"{meno}.ogg")
        r = spusti("ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i",
                   f"aevalsrc={zdroj}:s={frekvencia}:d=4.321", *kodek, cesta)
        if r.returncode:
            print(f"- ✗ {meno}: kodér {r.stderr[-200:]}")
            zle += 1
            continue
        zapis(meno, cesta, True)
        if meno in ("q4", "k6"):
            for pripona in ("webm", "mkv"):
                druha = os.path.join(kam, f"{meno}.{pripona}")
                spusti("ffmpeg", "-v", "error", "-y", "-i", cesta, "-c", "copy", druha)
                zapis(f"{meno} {pripona}", druha, False)
    cesta = os.path.join(kam, "nahodny.ogg")
    for cela_norma, rozhodca in ((False, "FFmpeg"), (True, "libvorbis")):
        dobrych = 0
        for i in range(nahodnych):
            with open(cesta, "wb") as f:
                f.write(ogg(*nahodny_tok(random.Random(i), cela_norma)))
            dobrych += zapis(f"náhodný tok {i} ({rozhodca})", cesta, True, False, cela_norma)
        print(f"- náhodné toky proti {rozhodca}: {dobrych} z {nahodnych} sedí")
    if len(sys.argv) > 4:
        for f in sorted(os.listdir(sys.argv[4])):
            zapis(f, os.path.join(sys.argv[4], f), False)
    if ffmpeg_inak:
        verzia = spusti("ffmpeg", "-version").stdout.split()[2]
        print(f"- FFmpeg {verzia} dekódoval inak než my a libvorbis: {ffmpeg_inak} tokov")
    print(f"\n**Vorbis: {'v poriadku' if not zle else f'nesedí {zle}'}**, skutočné kodéry najviac {najviac:.1e}")
    sys.exit(zle > 0)


if __name__ == "__main__":
    main()
