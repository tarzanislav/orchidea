#!/usr/bin/env python3
"""Dvojitý podpis aktualizácií (H500) – krížová skúška s nezávislým programom OpenSSL oboma smermi.

1. Náš podpis (verejný skúšobný kľúč) overí OpenSSL – zvlášť ECDSA P-384, zvlášť SLH-DSA-SHA2-128s; zmenený nie.
2. OpenSSL vyrobí nové kľúče a podpíše; dvojicu overí náš program; s jedným zmeneným podpisom ju musí odmietnuť.
3. Uložené vzory (kryptografia/tests/dvojpodpis/*.json) overí OpenSSL.

  python3 nastroje/dvojpodpis_rozhodca.py <náš program> [--libcrypto <cesta>] [--uloz-vzory]

Náš program je príklad `dvojpodpis` balíka orchidea-kryptografia (cargo build --release -p orchidea-kryptografia
--example dvojpodpis). OpenSSL sa volá cez knižnicu libcrypto (treba 3.5 alebo novšiu – SLH-DSA); v CI ju má obraz
python:3.13-slim-trixie. OpenSSL je len rozhodca, nie súčasť výrobku. Kód 0 = v poriadku, 1 = nesúlad.
"""

import base64
import ctypes
import json
import subprocess
import sys
import tempfile
from pathlib import Path

VZORY = Path(__file__).resolve().parent.parent / "kryptografia" / "tests" / "dvojpodpis"
ALG = "ecdsa-p384-sha384+slh-dsa-sha2-128s"
KONTEXTY = ("ORCHIDEA kanal pouzivatel v2", "ORCHIDEA balik zberaca v2", "ORCHIDEA windows v2")
SPRAVY = (b"", b"kanal=pouzivatel-stabilne\nverzia=abc1234\ncas=1798700000\n", bytes(range(256)) * 40)
# SubjectPublicKeyInfo (RFC 5480): id-ecPublicKey, secp384r1, BIT STRING 04 ‖ X ‖ Y
SPKI_P384 = bytes.fromhex("3076301006072a8648ce3d020106052b81040022036200")


class Param(ctypes.Structure):
    """OSSL_PARAM z verejného rozhrania OpenSSL 3."""
    _fields_ = [("key", ctypes.c_char_p), ("data_type", ctypes.c_uint), ("data", ctypes.c_void_p),
                ("data_size", ctypes.c_size_t), ("return_size", ctypes.c_size_t)]


class OpenSSL:
    def __init__(self, cesta):
        self.k = ctypes.CDLL(cesta)
        for meno in ("EVP_PKEY_Q_keygen", "EVP_PKEY_new_raw_public_key_ex", "d2i_PUBKEY", "EVP_MD_CTX_new"):
            getattr(self.k, meno).restype = ctypes.c_void_p
        self.k.OpenSSL_version.restype = ctypes.c_char_p
        self.verzia = self.k.OpenSSL_version(0).decode()
        self.k.OPENSSL_version_major.restype = self.k.OPENSSL_version_minor.restype = ctypes.c_uint
        if (self.k.OPENSSL_version_major(), self.k.OPENSSL_version_minor()) < (3, 5):
            raise SystemExit(f"CHYBA: {self.verzia} nevie SLH-DSA (treba 3.5 alebo novší)")

    def _ma(self, vysledok, co):
        if not vysledok:
            raise SystemExit(f"CHYBA: OpenSSL: {co}")
        return ctypes.c_void_p(vysledok) if isinstance(vysledok, int) and vysledok > 1 else vysledok

    def nove_kluce(self):
        p = self._ma(self.k.EVP_PKEY_Q_keygen(None, None, b"EC", ctypes.c_char_p(b"P-384")), "kľúč P-384")
        s = self._ma(self.k.EVP_PKEY_Q_keygen(None, None, b"SLH-DSA-SHA2-128s"), "kľúč SLH-DSA")
        return p, s

    def verejny(self, kluc):
        buf, n = ctypes.create_string_buffer(256), ctypes.c_size_t()
        self._ma(self.k.EVP_PKEY_get_octet_string_param(kluc, b"pub", buf, ctypes.c_size_t(256), ctypes.byref(n)),
                 "verejný kľúč")
        return buf.raw[:n.value]

    def kluc_p384(self, bod):
        der = SPKI_P384 + bod
        p = ctypes.c_char_p(der)
        return self._ma(self.k.d2i_PUBKEY(None, ctypes.byref(p), ctypes.c_long(len(der))), "bod P-384")

    def kluc_slhdsa(self, pk):
        return self._ma(self.k.EVP_PKEY_new_raw_public_key_ex(None, b"SLH-DSA-SHA2-128s", None, pk,
                                                              ctypes.c_size_t(len(pk))), "kľúč SLH-DSA")

    def _zaciatok(self, funkcia, kluc, odtlacok, kontext):
        ctx = self._ma(self.k.EVP_MD_CTX_new(), "kontext")
        parametre = (Param * 2)()
        if kontext is not None:
            self._kontext = ctypes.create_string_buffer(kontext, len(kontext))
            parametre[0] = Param(b"context-string", 5, ctypes.cast(self._kontext, ctypes.c_void_p), len(kontext),
                                 ctypes.c_size_t(-1).value)
        self._ma(funkcia(ctx, None, odtlacok, None, None, kluc, ctypes.byref(parametre)) == 1, "začiatok podpisu")
        return ctx

    def podpis(self, kluc, odtlacok, kontext, sprava):
        ctx = self._zaciatok(self.k.EVP_DigestSignInit_ex, kluc, odtlacok, kontext)
        n = ctypes.c_size_t(10000)
        buf = ctypes.create_string_buffer(n.value)
        self._ma(self.k.EVP_DigestSign(ctx, buf, ctypes.byref(n), sprava, ctypes.c_size_t(len(sprava))) == 1, "podpis")
        return buf.raw[:n.value]

    def over(self, kluc, odtlacok, kontext, sprava, podpis):
        ctx = self._zaciatok(self.k.EVP_DigestVerifyInit_ex, kluc, odtlacok, kontext)
        return self.k.EVP_DigestVerify(ctx, podpis, ctypes.c_size_t(len(podpis)), sprava,
                                       ctypes.c_size_t(len(sprava))) == 1


def z_der(der):
    """SEQUENCE { INTEGER r, INTEGER s } → r ‖ s po 48 bajtoch (tvar kratší ako 128 bajtov)."""
    assert der[0] == 0x30 and der[1] == len(der) - 2 and der[2] == 2
    r = der[4:4 + der[3]]
    s = der[4 + der[3] + 2:]
    return b"".join(int.from_bytes(x, "big").to_bytes(48, "big") for x in (r, s))


def do_der(rs):
    casti = b""
    for x in (rs[:48], rs[48:]):
        x = x.lstrip(b"\0") or b"\0"
        x = b"\0" + x if x[0] & 0x80 else x
        casti += bytes((2, len(x))) + x
    return bytes((0x30, len(casti))) + casti


def text(rs, slh):
    return f"alg={ALG}\np384={rs.hex()}\nslhdsa={base64.b64encode(slh).decode()}\n"


def rozober(t):
    r = dict(x.split("=", 1) for x in t.splitlines())
    assert r["alg"] == ALG
    return bytes.fromhex(r["p384"]), base64.b64decode(r["slhdsa"], validate=True)


def openssl_overi(o, p384, slhdsa, kontext, sprava, podpis):
    """(ECDSA sedí, SLH-DSA sedí) podľa OpenSSL nad B = kontext ‖ 0x0A ‖ správa."""
    k = kontext.encode()
    b = k + b"\n" + sprava
    rs, slh = rozober(podpis)
    return (o.over(o.kluc_p384(bytes.fromhex(p384)), b"SHA384", None, b, do_der(rs)),
            o.over(o.kluc_slhdsa(bytes.fromhex(slhdsa)), None, k, b, slh))


def zmen(b, i):
    b = bytearray(b)
    b[i] ^= 1
    return bytes(b)


def main():
    a = sys.argv[1:]
    uloz = "--uloz-vzory" in a
    a = [x for x in a if x != "--uloz-vzory"]
    libcrypto = "libcrypto.so.3"
    if "--libcrypto" in a:
        i = a.index("--libcrypto")
        libcrypto = a[i + 1]
        del a[i:i + 2]
    if len(a) != 1:
        print(__doc__)
        return 1
    program = str(Path(a[0]).resolve())
    o = OpenSSL(libcrypto)
    print(f"rozhodca: {o.verzia}")
    chyby = pocet = 0

    def cakaj(co, je, ma):
        nonlocal chyby, pocet
        pocet += 1
        if je != ma:
            chyby += 1
            print(f"CHYBA: {co}: {je}, čaká sa {ma}")

    with tempfile.TemporaryDirectory() as d:
        sprava_s, podpis_s = Path(d) / "sprava", Path(d) / "podpis"

        def nase_overenie(p384, slhdsa, kontext, sprava, podpis):
            sprava_s.write_bytes(sprava)
            podpis_s.write_text(podpis, newline="\n")
            r = subprocess.run([program, "over", p384, slhdsa, kontext, sprava_s, podpis_s], capture_output=True)
            return r.returncode == 0

        for i, (kontext, sprava) in enumerate(zip(KONTEXTY, SPRAVY)):
            # náš podpis → OpenSSL
            sprava_s.write_bytes(sprava)
            r = subprocess.run([program, "podpis", kontext, sprava_s, podpis_s], capture_output=True, text=True, check=True)
            kluce = dict(x.split("=") for x in r.stdout.split())
            t = podpis_s.read_text()
            nas = (kluce["p384"], kluce["slhdsa"], kontext)
            rs, slh = rozober(t)
            cakaj(f"náš podpis {i}", openssl_overi(o, *nas, sprava, t), (True, True))
            cakaj(f"náš podpis {i}, iná správa", openssl_overi(o, *nas, sprava + b"x", t), (False, False))
            cakaj(f"náš podpis {i}, zmenené", openssl_overi(o, *nas, sprava, text(zmen(rs, 95), zmen(slh, 7855))),
                  (False, False))
            # podpis OpenSSL → my
            kp, ks = o.nove_kluce()
            k = kontext.encode()
            b = k + b"\n" + sprava
            rs2, slh2 = z_der(o.podpis(kp, b"SHA384", None, b)), o.podpis(ks, None, k, b)
            cudzi = (o.verejny(kp).hex(), o.verejny(ks).hex(), kontext)
            t2 = text(rs2, slh2)
            cakaj(f"podpis OpenSSL {i}", nase_overenie(*cudzi, sprava, t2), True)
            cakaj(f"podpis OpenSSL {i}, zmenený ECDSA", nase_overenie(*cudzi, sprava, text(zmen(rs2, 0), slh2)), False)
            cakaj(f"podpis OpenSSL {i}, zmenený SLH-DSA", nase_overenie(*cudzi, sprava, text(rs2, zmen(slh2, 99))), False)
            cakaj(f"podpis OpenSSL {i}, iný kontext", nase_overenie(*cudzi[:2], KONTEXTY[i - 1], sprava, t2), False)
            if uloz and i == 1:
                VZORY.mkdir(parents=True, exist_ok=True)
                for meno, (p, s, kon), podpis in (("orchidea", nas, t), ("openssl", cudzi, t2)):
                    v = {"povod": meno, "kontext": kon, "sprava_hex": sprava.hex(), "p384": p, "slhdsa": s,
                         "podpis": podpis}
                    (VZORY / f"{meno}.json").write_text(json.dumps(v, indent=1, ensure_ascii=False) + "\n",
                                                        encoding="utf-8", newline="\n")
    vzory = sorted(VZORY.glob("*.json"))
    for s in vzory:
        v = json.loads(s.read_text(encoding="utf-8"))
        cakaj(f"vzor {s.name}", openssl_overi(o, v["p384"], v["slhdsa"], v["kontext"], bytes.fromhex(v["sprava_hex"]),
                                              v["podpis"]), (True, True))
    cakaj("počet uložených vzorov", len(vzory), 2)
    print(f"DVOJPODPIS: {pocet - chyby} z {pocet} krížových skúšok sedí")
    return 1 if chyby else 0


if __name__ == "__main__":
    sys.exit(main())
