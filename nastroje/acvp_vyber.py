#!/usr/bin/env python3
"""Malý výber oficiálnych vzorov NIST ACVP pre SLH-DSA-SHA2-128s (H500).

Celé súbory majú vyše 100 MB, v repozitári je preto len výber jednej sady parametrov. Skript ho vyrobí z kópie
repozitára usnistgov/ACVP-Server a s voľbou --over porovná s uloženým – hodnoty sa neprepisujú, len vyberajú.

  git clone --depth 1 --filter=blob:none --sparse https://github.com/usnistgov/ACVP-Server <priečinok>
  cd <priečinok> && git sparse-checkout set gen-val/json-files/SLH-DSA-{keyGen,sigGen,sigVer}-FIPS205
  python3 nastroje/acvp_vyber.py <priečinok> [--over]

Používa len štandardnú knižnicu Pythonu. Návratový kód 0 = v poriadku, 1 = chyba.
"""

import hashlib
import json
import sys
from pathlib import Path

KOREN = Path(__file__).resolve().parent.parent
CIEL = KOREN / "kryptografia" / "tests" / "acvp"
SADA = "SLH-DSA-SHA2-128s"
# tcId vybraných prípadov (čistý režim s kontextom – rozhranie „external“, „pure“)
VYBER = {
    "keyGen": list(range(1, 11)),
    # bez náhody (159–161) a s náhodou (471, 472, 474)
    "sigGen": [159, 160, 161, 471, 472, 474],
    # platné 258, 263; zmenený SIGHT, R, SIGFORS, správa; krátky a dlhý podpis
    "sigVer": [254, 255, 256, 257, 258, 260, 261, 263, 266],
}
POLIA = ("tcId", "testPassed", "skSeed", "skPrf", "pkSeed", "sk", "pk", "additionalRandomness", "message", "context",
         "signature", "reason")


def vyber(zdroj, druh):
    subor = zdroj / "gen-val" / "json-files" / f"SLH-DSA-{druh}-FIPS205" / "internalProjection.json"
    bajty = subor.read_bytes()
    data = json.loads(bajty)
    testy = []
    for g in data["testGroups"]:
        if g["parameterSet"] != SADA or g.get("signatureInterface", "external") != "external":
            continue
        if g.get("preHash", "pure") != "pure":
            continue
        for t in g["tests"]:
            if t["tcId"] in VYBER[druh]:
                testy.append({p: t[p] for p in POLIA if p in t})
    if [t["tcId"] for t in testy] != VYBER[druh]:
        raise SystemExit(f"CHYBA: {druh}: vo vydaní chýbajú vybrané prípady")
    von = {"algorithm": data["algorithm"], "mode": data["mode"], "revision": data["revision"], "parameterSet": SADA,
           "tests": testy}
    text = json.dumps(von, indent=1, ensure_ascii=True) + "\n"
    return text, hashlib.sha256(bajty).hexdigest()


def main():
    if len(sys.argv) < 2:
        print(__doc__)
        return 1
    zdroj, over, chyby = Path(sys.argv[1]), "--over" in sys.argv[2:], 0
    for druh in VYBER:
        text, povod = vyber(zdroj, druh)
        subor = CIEL / f"slh_dsa_sha2_128s_{druh}.json"
        if over:
            zhoda = subor.is_file() and subor.read_text(encoding="utf-8") == text
            chyby += not zhoda
            print(f"{subor.name}: {'sedí' if zhoda else 'NESEDÍ'} s výberom z pôvodného súboru")
        else:
            CIEL.mkdir(parents=True, exist_ok=True)
            subor.write_text(text, encoding="utf-8", newline="\n")
            print(f"{subor.name}: {len(text)} B, SHA-256 {hashlib.sha256(text.encode()).hexdigest()}")
        print(f"  pôvodný súbor internalProjection.json ({druh}): SHA-256 {povod}")
    return 1 if chyby else 0


if __name__ == "__main__":
    sys.exit(main())
