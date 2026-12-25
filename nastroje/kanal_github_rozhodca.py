#!/usr/bin/env python3
"""Kanál aktualizácií obrazu u používateľa (H350) – nezávislý rozhodca skúšok celej cesty.

Skript nie je súčasť systému (krabička ani zberač ho nepoužívajú). Je to cudzí program v úlohe rozhodcu, podobne
ako `openssl s_server` v skúškach TLS: klient kanála (vlastný kód ORCHIDEE) sa skúša proti nemu. Len štandardná
knižnica Pythonu.

Príkazy:

  server <priečinok> [--znacka pouzivatel-skuska] [--kusy] [--kbps N]
      Miestny server, ktorý sa pri súboroch vydania správa ako GitHub [F, curl 25. 12. 2026]: „github.com“ odpovie
      na `/…/releases/download/<značka>/<súbor>` kódom 302 (hlavička s riadkom Content-Security-Policy 4,2 kB,
      cookies) a adresou úložiska na inom porte (iný pôvod) s podpísanými parametrami; úložisko vydá súbor len na
      presne tú adresu (inak 403) – s Content-Length, alebo po kúskoch (--kusy), prípadne pomaly (--kbps).
      Chýbajúci súbor aj iná značka sú 404. <priečinok> je výstup `orchidea-zberac --kanal-vydanie`; súbory sa čítajú
      pri každej požiadavke (dajú sa medzi kontrolami meniť). Vypíše adresu pre skúšku klienta:
      ORCHIDEA_KANAL_ADRESA=… cargo test -p sklenik-klic -- --ignored --nocapture kanal_proti_serveru

  stiahni <značka> <priečinok> [--repozitar tarzanislav/orchidea] [--zaklad https://github.com]
      Stiahne súbory skutočného vydania kanála z GitHubu (stav, podpis a všetky súbory zo stavu) do priečinka –
      nezávislým klientom (urllib; proxy a autority z prostredia). Potom ich overí vlastný kód:
      orchidea-zberac --kanal-over <priečinok>
      (--zaklad http://127.0.0.1:<port> = to isté proti príkazu `server` tohto skriptu.)

  tunel [--hostitelia github.com,release-assets.githubusercontent.com,objects.githubusercontent.com]
        [--koren <autorita.pem> <autorita.der>]
      Pre prostredia, kde ide HTTPS len cez sprostredkovateľa (premenná HTTPS_PROXY): na adresách 127.0.0.2, .3, …
      port 443 otvorí tunely CONNECT k hostiteľom, aby sa skutočný klient kanála (vlastné TLS, bez podpory proxy)
      dostal k skutočnému GitHubu. Vypíše ORCHIDEA_KANAL_PREKLAD=… pre skúšku `kanal_proti_serveru`; --koren prevedie
      autoritu sprostredkovateľa z PEM do DER (ORCHIDEA_KANAL_KOREN=…).
"""

import argparse
import base64
import itertools
import os
import re
import socket
import ssl
import sys
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

STAV = "stav-pouzivatel.txt"
PODPIS = "stav-pouzivatel.podpis"
# riadok Content-Security-Policy skutočného presmerovania GitHubu má 4 204 B (25. 12. 2026)
CSP = "default-src 'none'; connect-src 'self'" + " uploads.github.com" * 219


def vypis(*casti):
    print(*casti, flush=True)


class Web(BaseHTTPRequestHandler):
    """„github.com“: súbor vydania → 302 na podpísanú adresu úložiska, inak 404."""

    protocol_version = "HTTP/1.1"
    server_version = "github.com"
    sys_version = ""

    def log_message(self, *_):
        pass

    def do_GET(self):
        s = self.server
        m = re.fullmatch(r"/[^/]+/[^/]+/releases/download/([^/?#]+)/([^/?#]+)", self.path)
        if not m or m.group(1) != s.znacka or not os.path.isfile(os.path.join(s.priecinok, m.group(2))):
            telo = b"Not Found"
            self.send_response(404)
            self.send_header("Content-Type", "text/plain; charset=utf-8")
            self.send_header("Cache-Control", "no-cache")
            self.send_header("Content-Length", str(len(telo)))
            self.send_header("Connection", "close")
            self.end_headers()
            self.wfile.write(telo)
            vypis(f"web       {self.path} -> 404")
            return
        meno = m.group(2)
        cislo = next(s.pocitadlo)
        podpis = urllib.parse.quote(base64.b64encode(os.urandom(32)).decode(), safe="")
        adresa = (
            f"/github-production-release-asset/1463407986/87d3f215-726c-4fb2-bcbc-{cislo:012x}"
            f"?sp=r&sv=2018-11-09&sr=b&spr=https&se=2026-12-25T00%3A43%3A07Z"
            f"&rscd=attachment%3B+filename%3D{meno}&rsct=application%2Foctet-stream"
            f"&skoid=96c2d410-5711-43a1-aedd-ab1947aa7ab0&sktid=398a6654-997b-47e9-b12b-9515b896b4de"
            f"&skt=2026-12-24T23%3A35%3A00Z&ske=2026-12-25T00%3A36%3A00Z&sks=b&skv=2018-11-09"
            f"&sig={podpis}&jwt=eyJ0eXAi.eyJpc3MiOiJza3VzYmEifQ.c2t1c29ibnk_LXBvZHBpcw"
            f"&response-content-disposition=attachment%3B%20filename%3D{meno}"
            f"&response-content-type=application%2Foctet-stream"
        )
        s.podpisane[adresa] = meno
        self.send_response(302)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Security-Policy", CSP)
        self.send_header("Location", f"http://127.0.0.1:{s.port_uloziska}{adresa}")
        self.send_header("Cache-Control", "no-cache")
        self.send_header("Set-Cookie", "_gh_sess=skusobna; path=/; secure; httponly; SameSite=Lax")
        self.send_header("Set-Cookie", "_octo=GH1.1.1.1; domain=github.com; path=/; secure; SameSite=Lax")
        self.send_header("Set-Cookie", "logged_in=no; domain=github.com; path=/; secure; HttpOnly; SameSite=Lax")
        self.send_header("Strict-Transport-Security", "max-age=31536000; includeSubdomains; preload")
        self.send_header("Vary", "X-PJAX, X-PJAX-Container, Turbo-Visit, Turbo-Frame, Accept-Encoding, Accept")
        self.send_header("X-Frame-Options", "deny")
        self.send_header("Content-Length", "0")
        self.send_header("Connection", "close")
        self.end_headers()
        vypis(f"web       {self.path} -> 302 (úložisko, podpísaná adresa č. {cislo})")


class Ulozisko(BaseHTTPRequestHandler):
    """Úložisko súborov vydaní: súbor len na presnú podpísanú adresu, ktorú vydal „github.com“."""

    protocol_version = "HTTP/1.1"
    server_version = "Windows-Azure-Blob/1.0 Microsoft-HTTPAPI/2.0"
    sys_version = ""

    def log_message(self, *_):
        pass

    def do_GET(self):
        s = self.server
        meno = s.podpisane.get(self.path)
        cesta = os.path.join(s.priecinok, meno) if meno else None
        if not cesta or not os.path.isfile(cesta):
            telo = b"<Error><Code>AuthenticationFailed</Code></Error>"
            self.send_response(403, "Server failed to authenticate the request.")
            self.send_header("Content-Type", "application/xml")
            self.send_header("Content-Length", str(len(telo)))
            self.send_header("Connection", "close")
            self.end_headers()
            self.wfile.write(telo)
            vypis(f"úložisko  {self.path[:60]}… -> 403")
            return
        with open(cesta, "rb") as f:
            data = f.read()
        if "cookie" in {k.lower() for k in self.headers.keys()}:
            vypis("úložisko  POZOR: klient poslal úložisku cookies GitHubu")
        self.send_response(200)
        self.send_header("Content-Type", "application/octet-stream")
        self.send_header("Content-Disposition", f"attachment; filename={meno}")
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("ETag", '"0x8DF5F8339E642BD"')
        self.send_header("Via", "1.1 varnish")
        self.send_header("X-Cache", "HIT")
        self.send_header("X-Ms-Blob-Type", "BlockBlob")
        self.send_header("Connection", "close")
        kus = 16391
        if s.kusy:
            self.send_header("Transfer-Encoding", "chunked")
        else:
            self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        od = time.monotonic()
        try:
            for i in range(0, len(data), kus):
                cast = data[i : i + kus]
                if s.kusy:
                    self.wfile.write(f"{len(cast):x}\r\n".encode() + cast + b"\r\n")
                else:
                    self.wfile.write(cast)
                self.wfile.flush()
                if s.kbps:
                    time.sleep(len(cast) / (s.kbps * 1024))
            if s.kusy:
                self.wfile.write(b"0\r\n\r\n")
        except OSError as e:
            vypis(f"úložisko  {meno}: klient zavrel spojenie ({e.__class__.__name__})")
            return
        vypis(f"úložisko  {meno} -> 200, {len(data)} B za {time.monotonic() - od:.2f} s")


def prikaz_server(a):
    if not os.path.isfile(os.path.join(a.priecinok, STAV)):
        vypis(f"pozor: v {a.priecinok} nie je {STAV} – klient dostane 404 (ako keď vydanie nie je)")
    web = ThreadingHTTPServer(("127.0.0.1", a.web_port), Web)
    ulozisko = ThreadingHTTPServer(("127.0.0.1", a.ulozisko_port), Ulozisko)
    podpisane = {}
    for s in (web, ulozisko):
        s.priecinok, s.znacka, s.podpisane = a.priecinok, a.znacka, podpisane
        s.kusy, s.kbps, s.pocitadlo = a.kusy, a.kbps, itertools.count(1)
        s.port_uloziska = ulozisko.server_address[1]
    threading.Thread(target=ulozisko.serve_forever, daemon=True).start()
    vypis(f"úložisko na 127.0.0.1:{ulozisko.server_address[1]}, „github.com“ na 127.0.0.1:{web.server_address[1]}")
    vypis(
        f"ORCHIDEA_KANAL_ADRESA=http://127.0.0.1:{web.server_address[1]}"
        f"/tarzanislav/orchidea/releases/download/{a.znacka}"
    )
    try:
        web.serve_forever()
    except KeyboardInterrupt:
        pass


def stiahni_subor(adresa, cesta):
    """Stiahne adresu do súboru; vráti (kód, konečný hostiteľ, bajty) – 404 bez súboru."""
    ziadost = urllib.request.Request(adresa, headers={"User-Agent": "ORCHIDEA-rozhodca/0.1", "Accept": "*/*"})
    try:
        with urllib.request.urlopen(ziadost, timeout=120) as odpoved:
            data = odpoved.read()
            hostitel = urllib.parse.urlparse(odpoved.geturl()).hostname
    except urllib.error.HTTPError as e:
        return e.code, urllib.parse.urlparse(e.geturl() or adresa).hostname, 0
    with open(cesta, "wb") as f:
        f.write(data)
    return 200, hostitel, len(data)


def prikaz_stiahni(a):
    os.makedirs(a.priecinok, exist_ok=True)
    zaklad = f"{a.zaklad.rstrip('/')}/{a.repozitar}/releases/download/{a.znacka}"
    chyby = 0
    for meno in (STAV, PODPIS):
        kod, hostitel, n = stiahni_subor(f"{zaklad}/{meno}", os.path.join(a.priecinok, meno))
        vypis(f"{meno}: {kod} ({hostitel}), {n} B")
        if kod != 200:
            chyby += 1
    if chyby:
        vypis(f"vydanie {a.znacka} nemá stav alebo podpis – krabička ho neprijme (404 na stav = „vydanie nie je“)")
        return 1
    with open(os.path.join(a.priecinok, STAV), encoding="utf-8") as f:
        riadky = [r.strip() for r in f if r.strip() and not r.startswith("#")]
    polia = dict(r.split("=", 1) for r in riadky if "=" in r and not r.startswith("subor="))
    subory = [r[len("subor=") :].split(" ") for r in riadky if r.startswith("subor=")]
    if not subory:
        vypis("stav nenesie balík (len nastavenia na diaľku)")
    spolu = 0
    for cesta, velkost, _odtlacok in subory:
        meno = f"{polia['druh']}-{polia['arch']}--" + cesta.replace("/", "--")
        kod, hostitel, n = stiahni_subor(f"{zaklad}/{meno}", os.path.join(a.priecinok, meno))
        spolu += n
        dobre = kod == 200 and n == int(velkost)
        chyby += 0 if dobre else 1
        vypis(f"{meno}: {kod} ({hostitel}), {n} B{'' if dobre else f' – NESEDÍ (stav hovorí {velkost} B)'}")
    vypis(
        f"vydanie {a.znacka}: verzia {polia.get('verzia', '–')} (čas {polia.get('cas', '–')}), {len(subory)} súborov, "
        f"{spolu} B, chýb {chyby}"
    )
    vypis(f"ďalej (podpis a BLAKE3 vlastným kódom): orchidea-zberac --kanal-over {a.priecinok}")
    return 1 if chyby else 0


def prenos(z, do):
    try:
        while True:
            d = z.recv(65536)
            if not d:
                break
            do.sendall(d)
    except OSError:
        pass
    for s in (z, do):
        try:
            s.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass


def tunel_spojenie(klient, hostitel, proxy):
    try:
        von = socket.create_connection((proxy.hostname, proxy.port or 8080), timeout=30)
        hlavicka = f"CONNECT {hostitel}:443 HTTP/1.1\r\nHost: {hostitel}:443\r\n"
        if proxy.username:
            udaje = f"{urllib.parse.unquote(proxy.username)}:{urllib.parse.unquote(proxy.password or '')}"
            hlavicka += f"Proxy-Authorization: Basic {base64.b64encode(udaje.encode()).decode()}\r\n"
        von.sendall((hlavicka + "\r\n").encode())
        odpoved = b""
        while b"\r\n\r\n" not in odpoved:
            d = von.recv(4096)
            if not d:
                break
            odpoved += d
        prvy = odpoved.split(b"\r\n", 1)[0].decode("latin-1")
        if " 200" not in prvy:
            vypis(f"tunel {hostitel}: sprostredkovateľ odmietol – {prvy}")
            klient.close()
            von.close()
            return
        von.settimeout(None)
        zvysok = odpoved.split(b"\r\n\r\n", 1)[1]
        if zvysok:
            klient.sendall(zvysok)
        threading.Thread(target=prenos, args=(klient, von), daemon=True).start()
        prenos(von, klient)
    except OSError as e:
        vypis(f"tunel {hostitel}: {e}")
        klient.close()


def prikaz_tunel(a):
    proxy = urllib.parse.urlparse(os.environ.get("HTTPS_PROXY") or os.environ.get("https_proxy") or "")
    if not proxy.hostname:
        vypis("HTTPS_PROXY nie je nastavené – tunel netreba (klient sa pripojí priamo)")
        return 1
    if a.koren:
        with open(a.koren[0], encoding="ascii") as f:
            der = ssl.PEM_cert_to_DER_cert(f.read())
        with open(a.koren[1], "wb") as f:
            f.write(der)
        vypis(f"ORCHIDEA_KANAL_KOREN={a.koren[1]}")
    preklad = []
    for i, hostitel in enumerate(a.hostitelia.split(",")):
        adresa = f"127.0.0.{2 + i}"
        server = socket.create_server((adresa, 443))
        preklad.append(f"{hostitel}={adresa}")

        def obsluha(server=server, hostitel=hostitel):
            while True:
                klient, _ = server.accept()
                threading.Thread(target=tunel_spojenie, args=(klient, hostitel, proxy), daemon=True).start()

        threading.Thread(target=obsluha, daemon=True).start()
    vypis("ORCHIDEA_KANAL_PREKLAD=" + ",".join(preklad))
    try:
        while True:
            time.sleep(3600)
    except KeyboardInterrupt:
        pass
    return 0


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    prikazy = p.add_subparsers(dest="prikaz", required=True)
    s = prikazy.add_parser("server")
    s.add_argument("priecinok")
    s.add_argument("--znacka", default="pouzivatel-skuska")
    s.add_argument("--kusy", action="store_true")
    s.add_argument("--kbps", type=float, default=0)
    s.add_argument("--web-port", type=int, default=0)
    s.add_argument("--ulozisko-port", type=int, default=0)
    s.set_defaults(funkcia=prikaz_server)
    d = prikazy.add_parser("stiahni")
    d.add_argument("znacka")
    d.add_argument("priecinok")
    d.add_argument("--repozitar", default="tarzanislav/orchidea")
    d.add_argument("--zaklad", default="https://github.com")
    d.set_defaults(funkcia=prikaz_stiahni)
    t = prikazy.add_parser("tunel")
    t.add_argument(
        "--hostitelia", default="github.com,release-assets.githubusercontent.com,objects.githubusercontent.com"
    )
    t.add_argument("--koren", nargs=2, metavar=("PEM", "DER"))
    t.set_defaults(funkcia=prikaz_tunel)
    a = p.parse_args()
    sys.exit(a.funkcia(a) or 0)


if __name__ == "__main__":
    main()
