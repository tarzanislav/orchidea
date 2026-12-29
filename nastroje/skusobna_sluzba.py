# SPDX-License-Identifier: Apache-2.0
"""Vymyslená služba Xtream na 127.0.0.1 pre samotest prehrávača v CI: film a dva diely po častiach a stanice, ktoré posielajú
prúd tak rýchlo, ako hrá. Žiadny skutočný poskytovateľ, stanica ani film. Vypíše každú požiadavku a stráži, koľko
prúdov si program pýta naraz (účet smie mať jeden).

    python skusobna_sluzba.py <film.mkv> <vysielanie.ts> <port> <výpis>
"""
import json
import os
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlsplit

FILM, VYSIELANIE, PORT, VYPIS = sys.argv[1], sys.argv[2], int(sys.argv[3]), sys.argv[4]
MENO, HESLO = "skusobny", "TajneHeslo9"
TRVANIE_S = 60.0  # dĺžka súboru s vysielaním
VOPRED_S = 2.0  # koľko pošle hneď po pripojení

zamok = threading.Lock()
prudov = najviac = 0
zaciatok = time.monotonic()


def zapis(t):
    with zamok, open(VYPIS, "a", encoding="utf-8") as f:
        f.write(f"{time.monotonic() - zaciatok:7.2f} s  {t}\n")


def zoznam(akcia):
    if akcia is None:
        ucet = {"username": MENO, "password": HESLO, "auth": 1, "status": "Active", "exp_date": "1990000000",
                "max_connections": "1", "active_cons": "0", "allowed_output_formats": ["ts"]}
        cas = {"timezone": "Europe/Bratislava", "timestamp_now": int(time.time())}
        return {"user_info": ucet, "server_info": cas}
    if akcia == "get_live_categories":
        return [{"category_id": "1", "category_name": "Vymyslené stanice"}]
    if akcia == "get_live_streams":
        return [{"stream_id": 42 + i, "num": i + 1, "name": n, "category_id": "1", "tv_archive": 0}
                for i, n in enumerate(["Orbis Jeden", "Orbis Dva"])]
    if akcia == "get_vod_categories":
        return [{"category_id": "10", "category_name": "Vymyslené filmy"}]
    if akcia == "get_vod_streams":
        return [{"stream_id": 1001, "name": "Lipová ulica", "year": "1999", "container_extension": "mkv",
                 "category_id": "10"}]
    if akcia == "get_series_categories":
        return [{"category_id": "20", "category_name": "Vymyslené seriály"}]
    if akcia == "get_series":
        return [{"series_id": 77, "name": "Linka", "releaseDate": "2001-01-01", "category_id": "20"}]
    if akcia == "get_series_info":
        diely = [{"id": str(9001 + i), "episode_num": i + 1, "title": m, "season": 1, "container_extension": "mkv",
                  "info": {"duration_secs": 100}} for i, m in enumerate(["Prvá jazda", "Druhá jazda"])]
        return {"info": {"name": "Linka", "category_id": "20"}, "seasons": [], "episodes": {"1": diely}}
    return []


class Sluzba(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *_):
        pass

    def hlava(self, stav, dlzka, **navyse):
        self.send_response(stav)
        self.send_header("Connection", "close")
        if dlzka is not None:
            self.send_header("Content-Length", str(dlzka))
        for k, v in navyse.items():
            self.send_header(k.replace("_", "-"), v)
        self.end_headers()
        self.close_connection = True

    def do_GET(self):
        global prudov, najviac
        u = urlsplit(self.path)
        meno = u.path.rsplit("/", 1)[-1]
        if u.path == "/player_api.php":
            akcia = parse_qs(u.query).get("action", [None])[0]
            zapis(f"zoznam {akcia}")
            t = json.dumps(zoznam(akcia)).encode()
            self.hlava(200, len(t), Content_Type="application/json")
            self.wfile.write(t)
            return
        if meno not in ("1001.mkv", "9001.mkv", "9002.mkv", "42.ts", "43.ts"):
            zapis(f"404 {meno}")
            self.hlava(404, 0)
            return
        # prúd, ktorý klient práve zavrel, má chvíľu na koniec, inak by sa rátal ako súbežný
        for _ in range(60):
            if not prudov:
                break
            time.sleep(0.01)
        with zamok:
            prudov += 1
            teraz, najviac = prudov, max(najviac, prudov)
        zapis(f"prúd {meno} {self.headers.get('Range', '')} naraz {teraz}, najviac {najviac}")
        poslane = 0
        try:
            poslane = self.film() if meno.endswith(".mkv") else self.stanica()
        except OSError:
            pass
        finally:
            with zamok:
                prudov -= 1
            zapis(f"koniec {meno} {poslane}")

    def film(self):
        dlzka = os.path.getsize(FILM)
        od, po = 0, dlzka - 1
        r = self.headers.get("Range")
        if r:
            a, _, b = r.removeprefix("bytes=").partition("-")
            od, po = int(a), min(int(b or po), po)
            self.hlava(206, po - od + 1, Content_Range=f"bytes {od}-{po}/{dlzka}", Accept_Ranges="bytes")
        else:
            self.hlava(200, dlzka, Accept_Ranges="bytes")
        with open(FILM, "rb") as f:
            f.seek(od)
            while od <= po:
                b = f.read(min(1 << 16, po - od + 1))
                self.wfile.write(b)
                od += len(b)
        return od

    def stanica(self):
        self.hlava(200, None, Content_Type="video/mp2t")
        rychlost = os.path.getsize(VYSIELANIE) / TRVANIE_S
        od, poslane = time.monotonic(), 0
        with open(VYSIELANIE, "rb") as f:
            while b := f.read(188 * 64):
                self.wfile.write(b)
                poslane += len(b)
                cakaj = poslane / rychlost - VOPRED_S - (time.monotonic() - od)
                if cakaj > 0:
                    time.sleep(cakaj)
        return poslane


ThreadingHTTPServer.daemon_threads = True
ThreadingHTTPServer(("127.0.0.1", PORT), Sluzba).serve_forever()
