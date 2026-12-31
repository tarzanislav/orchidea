#!/usr/bin/env python3
"""H499 – nezávislý rozhodca vzorov tvaru hlásení OH2 (`sklenik/korene/tests/vzory/oh2.json`).

Vzory počíta knižnica `cryptography` (HKDF-SHA-256, AES-256-GCM) a štandardný Python – nie kód ORCHIDEE. Skúška
v Ruste (`sklenik/korene/src/hlasenia/oh2.rs`) ten istý súbor číta a musí dostať to isté bajt po bajte.

Kľúč K = 00 01 … 1f vo vzoroch je VEREJNÝ SKÚŠOBNÝ – v ostrej prevádzke ho program odmietne.

Použitie:
  python3 nastroje/vzory_oh2.py            # prepočíta vzory a porovná ich so súborom (kód 1 pri rozdiele)
  python3 nastroje/vzory_oh2.py --zapis    # zapíše súbor nanovo
"""

import base64
import hashlib
import json
import re
import sys
from pathlib import Path

from cryptography.exceptions import InvalidTag
from cryptography.hazmat.primitives import hashes
from cryptography.hazmat.primitives.ciphers.aead import AESGCM
from cryptography.hazmat.primitives.kdf.hkdf import HKDF

SUBOR = Path(__file__).resolve().parent.parent / "sklenik/korene/tests/vzory/oh2.json"
K = bytes(range(32))
SOL = b"ORCHIDEA hlasenia v2"
P1 = "0123456789abcdef"
P2 = "fedcba9876543210"
NAJVIAC_SPRAVA = 4096
NAJVIAC_TEXT = 3016
# kontrolné hodnoty zo zadania – keby sa zmenil výpočet, skript skončí hneď
K_RELE_HEX = "fb7e33fd2308a933e057e9afc5ee642e0a802d799753af0cae9765d317e3c00a"
K_RELE_URL = "-34z_SMIqTPgV-mvxe5kLgqALXmXU68Mrpdl0xfjwAo"
K_RELE_SHA = "697a4e67ab616b800581c5a463b6e1d98042b63ccfcc74f2047f756fe68c0a54"


def url(b):
    return base64.urlsafe_b64encode(b).rstrip(b"=").decode("ascii")


def odvod(info, dlzka):
    return HKDF(algorithm=hashes.SHA256(), length=dlzka, salt=SOL, info=info).derive(K)


def nahodne_s(meno):
    """S vzoru – pevné, z mena (v prevádzke je vždy nové náhodné)."""
    return hashlib.sha256(b"vzor OH2 " + meno.encode()).digest()[:16]


def zostav(pseudonym, s, pocitadlo, text):
    okm = odvod(b"sprava" + s, 44)
    aad = f"OH2 {pseudonym}".encode("ascii")
    sifra = AESGCM(okm[:32]).encrypt(okm[32:], pocitadlo.to_bytes(8, "big") + text, aad)
    return f"OH2 {pseudonym} {url(s + sifra)}", okm, sifra[-16:]


def rozloz(riadok):
    zaciatok, telo = riadok[:21], riadok[21:]
    return zaciatok, base64.urlsafe_b64decode(telo + "=" * (-len(telo) % 4))


def posud(riadok, videne):
    """Nezávislé posúdenie riadku tak, ako ho má posúdiť počítač: (tvar_ok, výsledok)."""
    m = re.fullmatch(r"OH2 ([0-9a-f]{16}) ([A-Za-z0-9_-]+)", riadok, re.ASCII)
    if not m or not 76 <= len(riadok.encode("utf-8")) <= NAJVIAC_SPRAVA or len(m[2]) % 4 == 1:
        return False, "tvar"
    b = rozloz(riadok)[1]
    if url(b) != m[2]:
        return True, "tvar"
    okm = odvod(b"sprava" + b[:16], 44)
    try:
        vnutro = AESGCM(okm[:32]).decrypt(okm[32:], b[16:], f"OH2 {m[1]}".encode())
    except InvalidTag:
        return True, "znacka"
    pocitadlo = int.from_bytes(vnutro[:8], "big")
    try:
        vnutro[8:].decode("utf-8")
    except UnicodeDecodeError:
        return True, "text"
    if any(z == b[-16:] for _, z in videne):
        return True, "opakovana"
    if any(p >= pocitadlo for p, _ in videne):
        return True, "nizsie_cislo"
    return True, "nova"


def dobry(meno, opis, pseudonym, pocitadlo, text):
    b = text.encode("utf-8")
    s = nahodne_s(meno)
    riadok, okm, znacka = zostav(pseudonym, s, pocitadlo, b)
    return {
        "meno": meno,
        "opis": opis,
        "pseudonym": pseudonym,
        "s": s.hex(),
        "pocitadlo": str(pocitadlo),
        "text": text,
        "text_bajtov": len(b),
        "kluc_spravy": okm[:32].hex(),
        "nonce": okm[32:].hex(),
        "znacka": znacka.hex(),
        "riadok_znakov": len(riadok),
        "riadok": riadok,
    }


def najdlhsi_text():
    """Presne 3 016 bajtov – riadky ako v súhrne, s diakritikou, na konci doplnené bodkami."""
    riadky, i = "hlasenie=1\ndruh=suhrn\n", 0
    while True:
        r = f"den={i:02d} teplota_max={60 + i % 20}.5 štarty={i % 3} výpadky_linky={i % 5} kľúč=v_poriadku\n"
        if len((riadky + r).encode()) > NAJVIAC_TEXT - 1:
            break
        riadky, i = riadky + r, i + 1
    return riadky + "." * (NAJVIAC_TEXT - len(riadky.encode()))


def zostav_vzory():
    k_rele = odvod(b"rele", 32)
    assert k_rele.hex() == K_RELE_HEX and url(k_rele) == K_RELE_URL, "K_rele nesedí so zadaním"
    assert hashlib.sha256(k_rele).hexdigest() == K_RELE_SHA, "SHA-256 z K_rele nesedí so zadaním"

    dobre = [
        dobry("najkratsi", "najkratší možný text (1 bajt) – riadok má 76 znakov", P1, 1798718400, "."),
        dobry(
            "bezny",
            "bežná kritická správa",
            P1,
            1798718401,
            f"hlasenie=1\ndruh=kriticke\nid=a1b2c3d4\npseudonym={P1}\ncas=2026-12-31 12:00:01\ncast=1/1\n"
            "udalost=pad_domova\n",
        ),
        dobry(
            "diakritika",
            "text s diakritikou a znakom mimo základnej roviny Unicode; počítadlo nad 32 bitov",
            P2,
            5_000_000_000,
            "hlasenie=1\ndruh=problem\npopis=Žltý kôň úpel ďábelské ódy – obraz mrzne po ľavej strane „vždy“ 📺\n",
        ),
        dobry("najdlhsi", "najdlhší možný text (3 016 bajtov) – riadok má presne 4 096 znakov", P1, 1798718402,
              najdlhsi_text()),
    ]
    vzor = {d["meno"]: d for d in dobre}
    bezny = vzor["bezny"]["riadok"]

    def zmen(riadok, poloha):
        zaciatok, b = rozloz(riadok)
        b = bytearray(b)
        b[poloha] ^= 1
        return zaciatok + url(bytes(b))

    zle = []

    def zly(meno, opis, riadok, po=()):
        videne = [(int(vzor[m]["pocitadlo"]), bytes.fromhex(vzor[m]["znacka"])) for m in po]
        tvar_ok, vysledok = posud(riadok, videne)
        zle.append({"meno": meno, "opis": opis, "po": list(po), "tvar_ok": tvar_ok, "vysledok": vysledok,
                    "riadok": riadok})

    zly("zmeneny_bit_s", "zmenený jeden bit v S", zmen(bezny, 3))
    zly("zmeneny_bit_sifry", "zmenený jeden bit v šifre", zmen(bezny, 40))
    zly("zmeneny_bit_znacky", "zmenený jeden bit v značke", zmen(bezny, -1))
    zly("iny_pseudonym", "pseudonym v riadku vymenený za iný", bezny.replace(P1, P2, 1))
    zly("velke_hex", "pseudonym veľkými písmenami", bezny.replace(P1, P1.upper(), 1))
    zly("kratky_pseudonym", "pseudonym má 15 znakov", bezny.replace(P1, P1[:15], 1))
    zly("doplnenie", "base64 s doplnením „=“", vzor["najkratsi"]["riadok"] + "=")
    zaciatok, b = rozloz(bezny)
    obycajna = base64.b64encode(b).decode().rstrip("=")
    assert "+" in obycajna or "/" in obycajna, "vzor nemá znak, ktorým sa abecedy líšia"
    zly("obycajna_abeceda", "telo v obyčajnom base64 (znaky „+“ a „/“)", zaciatok + obycajna)
    # nevyužité bity posledného znaku: 41 bajtov = 54 celých znakov a 1 znak so 4 nevyužitými bitmi
    abeceda = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"
    kratky = vzor["najkratsi"]["riadok"]
    zly("nevyuzite_bity", "nenulové nevyužité bity posledného znaku – druhý zápis tej istej správy",
        kratky[:-1] + abeceda[abeceda.index(kratky[-1]) | 1])
    zly("dlhsi_ako_strop", "text 3 017 bajtov – riadok je dlhší ako 4 096 znakov",
        zostav(P1, nahodne_s("dlhsi_ako_strop"), 1798718403, b"." * (NAJVIAC_TEXT + 1))[0])
    zly("prazdny_text", "vo vnútri je len počítadlo, bez textu",
        zostav(P1, nahodne_s("prazdny_text"), 1798718403, b"")[0])
    zly("nie_utf8", "značka sedí, ale text nie je UTF-8",
        zostav(P1, nahodne_s("nie_utf8"), 1798718403, b"hlasenie=1\n\xff\xfe")[0])
    zly("novy_riadok", "nový riadok na konci", bezny + "\n")
    zly("medzera_navyse", "dve medzery pred telom", bezny.replace(f"{P1} ", f"{P1}  ", 1))
    zly("ina_verzia", "iná predpona", bezny.replace("OH2", "OH3", 1))
    zly("bez_tela", "chýba telo", f"OH2 {P1}")
    zly("opakovana", "tá istá správa prijatá druhý raz – ticho vynechať", bezny, po=("bezny",))
    zly("nizsie_cislo", "platná správa s nižším počítadlom, ako už prijaté – uložiť s poznámkou",
        zostav(P1, nahodne_s("nizsie_cislo"), 1798718399, "hlasenie=1\ndruh=suhrn\n".encode())[0],
        po=("najkratsi", "bezny"))

    return {
        "format": "OH2",
        "opis": "Skúšobné vzory tvaru hlásení OH2 (H499). Počíta ich nastroje/vzory_oh2.py (Python cryptography), "
                "nie kód ORCHIDEE.",
        "pozor": "skusobny_kluc je VEREJNÝ SKÚŠOBNÝ kľúč – v ostrej prevádzke ho program odmietne.",
        "tvar": "OH2 <pseudonym: 16 malých hex> <base64url bez =: S(16) || AES-256-GCM(pocitadlo(8, BE) || text) "
                "|| znacka(16)>; pridané údaje = \"OH2 <pseudonym>\"; kľúč(32) || nonce(12) = "
                "HKDF-SHA-256(K, soľ, \"sprava\" || S)",
        "vysledky": {
            "tvar": "nemá tvar OH2 – zahodiť",
            "znacka": "značka nesedí – zahodiť a počítať",
            "text": "značka sedí, text nie je UTF-8 – zahodiť a počítať",
            "opakovana": "rovnaká značka ako už prijatá správa – ticho vynechať",
            "nizsie_cislo": "nižšie alebo rovnaké počítadlo s inou značkou – uložiť s poznámkou",
        },
        "tvar_ok": "čo prijme relé a server bez kľúča (len dĺžka a znaky)",
        "najviac_sprava": NAJVIAC_SPRAVA,
        "najmenej_sprava": 76,
        "najviac_text": NAJVIAC_TEXT,
        "sol": SOL.decode(),
        "skusobny_kluc": K.hex(),
        "k_rele": {"hex": k_rele.hex(), "base64url": url(k_rele), "sha256": hashlib.sha256(k_rele).hexdigest()},
        "dobre": dobre,
        "zle": zle,
    }


def over(v):
    """Dobré vzory musí nezávislé posúdenie prijať a zlé musia mať očakávaný výsledok."""
    for d in v["dobre"]:
        assert posud(d["riadok"], []) == (True, "nova"), d["meno"]
    delky = {d["meno"]: (d["text_bajtov"], d["riadok_znakov"]) for d in v["dobre"]}
    assert delky["najkratsi"] == (1, 76) and delky["najdlhsi"] == (NAJVIAC_TEXT, NAJVIAC_SPRAVA), delky
    ocakavane = {
        "zmeneny_bit_s": (True, "znacka"), "zmeneny_bit_sifry": (True, "znacka"),
        "zmeneny_bit_znacky": (True, "znacka"), "iny_pseudonym": (True, "znacka"),
        "velke_hex": (False, "tvar"), "kratky_pseudonym": (False, "tvar"), "doplnenie": (False, "tvar"),
        "obycajna_abeceda": (False, "tvar"), "nevyuzite_bity": (True, "tvar"),
        "dlhsi_ako_strop": (False, "tvar"), "prazdny_text": (False, "tvar"), "nie_utf8": (True, "text"),
        "novy_riadok": (False, "tvar"), "medzera_navyse": (False, "tvar"), "ina_verzia": (False, "tvar"),
        "bez_tela": (False, "tvar"), "opakovana": (True, "opakovana"), "nizsie_cislo": (True, "nizsie_cislo"),
    }
    assert {z["meno"]: (z["tvar_ok"], z["vysledok"]) for z in v["zle"]} == ocakavane


def main():
    v = zostav_vzory()
    over(v)
    text = json.dumps(v, ensure_ascii=False, indent=1) + "\n"
    if "--zapis" in sys.argv[1:]:
        SUBOR.parent.mkdir(parents=True, exist_ok=True)
        SUBOR.write_text(text, encoding="utf-8", newline="\n")
        print(f"zapísané {SUBOR.name}: {len(v['dobre'])} dobrých, {len(v['zle'])} zlých vzorov")
        return 0
    if not SUBOR.is_file() or SUBOR.read_text(encoding="utf-8") != text:
        print("CHYBA: vzory OH2 v súbore sa líšia od nezávislého výpočtu", file=sys.stderr)
        return 1
    print(f"vzory OH2 sedia: {len(v['dobre'])} dobrých, {len(v['zle'])} zlých")
    return 0


if __name__ == "__main__":
    sys.exit(main())
