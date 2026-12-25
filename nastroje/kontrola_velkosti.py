#!/usr/bin/env python3
"""Strážca veľkosti kódu (H423, posudok Fable bod 10) – lacná poistka proti ďalšiemu rastu obrích súborov a funkcií.

Pravidlá pre zdrojový kód Rust všetkých balíkov pracovného priestoru (Cargo.toml → members):
  - funkcia smie mať najviac FUNKCIA_NAJVIAC riadkov (od riadka s `fn` po zatváraciu zátvorku),
  - súbor smie mať najviac SUBOR_NAJVIAC riadkov.
Terajšie väčšie funkcie a súbory sú v zozname výnimiek nastroje/velkost_vynimky.txt s dnešnou veľkosťou:
**nesmú narásť, môžu sa zmenšovať.** Keď sa výnimka zmenší, skript to oznámi a hodnotu treba v zozname znížiť
(voľba --zniz to urobí sama – hodnoty len znižuje, nové výnimky nepridá).

Použitie:
  python3 nastroje/kontrola_velkosti.py            # kontrola (kód 1 pri prekročení)
  python3 nastroje/kontrola_velkosti.py --zniz     # zníži hodnoty v zozname podľa zmenšených súborov a funkcií
  python3 nastroje/kontrola_velkosti.py --zapis    # zapíše celý zoznam nanovo z terajšieho stavu (len vedome,
                                                   # napríklad pri zlúčení vetiev – rast tým prijímaš)

Funkcie sa hľadajú po vymazaní komentárov, reťazcov a znakov (zátvorky v nich sa nerátajú; vnorené blokové
komentáre /* /* */ */ sa nerozlišujú – v repozitári nie sú). Funkcia sa označuje
`cesta::meno`; viac funkcií rovnakého mena v jednom súbore zdieľa jednu výnimku (platí najväčšia).
Používa len štandardnú knižnicu Pythonu (3.11+).
"""

import re
import sys
import tomllib
from pathlib import Path

KOREN = Path(__file__).resolve().parent.parent
ZOZNAM = KOREN / "nastroje" / "velkost_vynimky.txt"
FUNKCIA_NAJVIAC = 400
SUBOR_NAJVIAC = 5000

HLAVICKA = f"""# Strážca veľkosti kódu (H423) – výnimky: terajšie funkcie nad {FUNKCIA_NAJVIAC} riadkov a súbory nad {SUBOR_NAJVIAC} riadkov.
# Nesmú narásť, môžu sa zmenšovať (potom hodnotu znížiť: python3 nastroje/kontrola_velkosti.py --zniz).
# Riadok: druh (subor/funkcia), cesta alebo cesta::meno funkcie, najväčší dovolený počet riadkov.
"""


def zdrojove_subory():
    pracovny = tomllib.loads((KOREN / "Cargo.toml").read_text(encoding="utf-8"))
    subory = set()
    for clen in pracovny.get("workspace", {}).get("members", []):
        for s in (KOREN / clen).rglob("*.rs"):
            rel = s.relative_to(KOREN)
            if "target" not in rel.parts:
                subory.add(rel)
    return sorted(subory)


# komentár, surový reťazec, reťazec, bajtový reťazec, znakový literál (životnosť 'a nie je literál – nemá zatvorenie)
NEKOD = re.compile(
    r"//[^\n]*"
    r"|/\*.*?\*/"
    r'|\bb?r(#*)".*?"\1'
    r'|\bb?"(?:\\.|[^"\\])*"'
    r'|"(?:\\.|[^"\\])*"'
    r"|'(?:\\(?:u\{[0-9a-fA-F]+\}|x[0-9a-fA-F]{2}|.)|[^\\'\n])'",
    re.S,
)


def bez_komentarov_a_retazcov(t: str) -> str:
    """Komentáre, reťazce a znakové literály nahradí medzerami (nové riadky ostanú – čísla riadkov sedia)."""
    return NEKOD.sub(lambda m: re.sub(r"[^\n]", " ", m.group(0)), t)


FN = re.compile(r"\bfn\s+([A-Za-z_][A-Za-z0-9_]*)")
SIGNATURA = re.compile(r"[()\[\]{;]")


def funkcie(text: str):
    """(meno, prvý riadok, počet riadkov) každej funkcie s telom."""
    t = bez_komentarov_a_retazcov(text)
    # párovanie zložených zátvoriek naraz pre celý súbor
    par, zasobnik = {}, []
    for m in re.finditer(r"[{}]", t):
        if m.group(0) == "{":
            zasobnik.append(m.start())
        elif zasobnik:
            par[zasobnik.pop()] = m.start()
    vysledok = []
    for m in FN.finditer(t):
        # telo: prvé „{“ mimo () a [] – „;“ tam znamená deklaráciu bez tela (trait, extern)
        hlbka, telo = 0, None
        for z in SIGNATURA.finditer(t, m.end()):
            c = z.group(0)
            if c in "([":
                hlbka += 1
            elif c in ")]":
                hlbka -= 1
            elif hlbka == 0:
                telo = z.start() if c == "{" else None
                break
        if telo is None or telo not in par:
            continue
        od = t.count("\n", 0, m.start()) + 1
        dlzka = t.count("\n", m.start(), par[telo]) + 1
        vysledok.append((m.group(1), od, dlzka))
    return vysledok


def zmeraj():
    """{(druh, kľúč): riadky} pre všetko nad hranicou a {(druh, kľúč): riadky} pre všetko."""
    vsetko = {}
    for rel in zdrojove_subory():
        text = (KOREN / rel).read_text(encoding="utf-8")
        cesta = rel.as_posix()
        vsetko[("subor", cesta)] = text.count("\n") + (0 if text.endswith("\n") or not text else 1)
        for meno, _, dlzka in funkcie(text):
            k = ("funkcia", f"{cesta}::{meno}")
            vsetko[k] = max(vsetko.get(k, 0), dlzka)
    return vsetko


TVARY = {
    "funkcia": {"meno": "funkcia", "narastol": "narástla", "zmensil": "zmenšila", "ho": "ju"},
    "subor": {"meno": "súbor", "narastol": "narástol", "zmensil": "zmenšil", "ho": "ho"},
}


def hranica(druh):
    return FUNKCIA_NAJVIAC if druh == "funkcia" else SUBOR_NAJVIAC


def nacitaj_vynimky():
    vynimky = {}
    if not ZOZNAM.exists():
        return vynimky
    for r in ZOZNAM.read_text(encoding="utf-8").splitlines():
        r = r.strip()
        if not r or r.startswith("#"):
            continue
        druh, kluc, riadky = r.split()
        vynimky[(druh, kluc)] = int(riadky)
    return vynimky


def zapis(vynimky):
    riadky = [HLAVICKA]
    for druh in ("subor", "funkcia"):
        for (d, k), v in sorted(vynimky.items()):
            if d == druh:
                riadky.append(f"{d} {k} {v}\n")
    ZOZNAM.write_text("".join(riadky), encoding="utf-8")


def main(argv):
    vsetko = zmeraj()
    nad = {k: v for k, v in vsetko.items() if v > hranica(k[0])}
    if "--zapis" in argv:
        zapis(nad)
        print(f"Zoznam výnimiek zapísaný: {len(nad)} položiek ({ZOZNAM.relative_to(KOREN)}).")
        return 0
    vynimky = nacitaj_vynimky()
    chyby, mensie = [], {}
    for k, v in sorted(nad.items()):
        druh, kluc = k
        dovolene = vynimky.get(k)
        if dovolene is None:
            t = TVARY[druh]
            chyby.append(f"{kluc}: {t['meno']} má {v} riadkov (najviac {hranica(druh)}) – rozdeľ {t['ho']} na menšie časti")
        elif v > dovolene:
            t = TVARY[druh]
            chyby.append(f"{kluc}: {t['meno']} {t['narastol']} na {v} riadkov (výnimka {dovolene}) – nesmie rásť, "
                         f"rozdeľ {t['ho']}")
    for k, dovolene in sorted(vynimky.items()):
        v = vsetko.get(k, 0)
        if v < dovolene:
            mensie[k] = max(v, 0)
    if "--zniz" in argv:
        for k, v in mensie.items():
            if v > hranica(k[0]):
                vynimky[k] = v
            else:
                del vynimky[k]
        zapis(vynimky)
        print(f"Znížené alebo odstránené výnimky: {len(mensie)}.")
    elif mensie:
        for (druh, kluc), v in mensie.items():
            print(f"POZNÁMKA: {kluc} – {TVARY[druh]['meno']} sa {TVARY[druh]['zmensil']} na {v} riadkov "
                  f"(výnimka {vynimky[(druh, kluc)]}) – "
                  "zníž výnimku: python3 nastroje/kontrola_velkosti.py --zniz")
    if chyby:
        for c in chyby:
            print(f"CHYBA: {c}")
        return 1
    print(f"V poriadku: veľkosť kódu – {sum(1 for k in vsetko if k[0] == 'subor')} súborov, "
          f"{sum(1 for k in vsetko if k[0] == 'funkcia')} mien funkcií; výnimiek {len(vynimky)} "
          f"(funkcia nad {FUNKCIA_NAJVIAC}, súbor nad {SUBOR_NAJVIAC} riadkov nesmie rásť).")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
