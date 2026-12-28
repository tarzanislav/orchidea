#!/usr/bin/env python3
"""Čitatelia verejných stránok staníc z projektu Večernica (len štandardná knižnica Pythonu).

    python3 nastroje/vecernica.py cesta/k/vecernica     prevezme súbory znova
    python3 nastroje/vecernica.py                        overí, že ich nikto ručne nezmenil

Súbory sa preberajú bajt po bajte. Keď stanica prerobí stránku, opraví sa čitateľ vo Večernici a tu sa len prevezme.
"""
import hashlib
import sys
from pathlib import Path

CIEL = Path(__file__).resolve().parent.parent / "src" / "vecernica"
ODTLACKY = CIEL / "odtlacky.txt"
SUBORY = [
    "03-data/schema/program.ts",
    "04-jadro/src/hladanie/slovnik.ts",
    "04-jadro/src/hladanie/text.ts",
    "04-jadro/src/program/krajiny.ts",
    "04-jadro/src/program/temy.ts",
    "04-jadro/src/zdroje/stranky.ts",
]


def odtlacok(b):
    return hashlib.sha256(b.replace(b"\r\n", b"\n")).hexdigest()


def main():
    if len(sys.argv) > 1:
        zdroj = Path(sys.argv[1])
        riadky = []
        for s in SUBORY:
            b = (zdroj / s).read_bytes().replace(b"\r\n", b"\n")
            (CIEL / s).parent.mkdir(parents=True, exist_ok=True)
            (CIEL / s).write_bytes(b)
            riadky.append(f"{odtlacok(b)}  {s}\n")
        ODTLACKY.write_text("".join(riadky), encoding="utf-8", newline="\n")
        print(f"Prevzaté súbory: {len(SUBORY)}")
        return 0
    zle = [
        s
        for h, s in (r.split("  ") for r in ODTLACKY.read_text(encoding="utf-8").splitlines())
        if odtlacok((CIEL / s).read_bytes()) != h
    ]
    print("\n".join(f"zmenený súbor: {s}" for s in zle) or "Čitatelia z Večernice sú nezmenení.")
    return bool(zle)


if __name__ == "__main__":
    sys.exit(main())
