#!/usr/bin/env python3
"""Skúšky nástroja `rozbor_skusky.py` (H144) – len štandardná knižnica (unittest).

1. Syntetické riadky každého druhu (aj nové z noci 8./9. 12.: FILM_CPU, FILM_CHLAD, FILM_SPANOK, FILM_DRZANIE,
   FILM_ZACIATOK_OBRAZU, DOMOV_POKOJ, CEC_CISLICA, IPTV_UPOZORNENIE, PLAGATY, prvá snímka po prepnutí stanice …)
   v tvare podľa kódu, ktorý ich píše (`sklenik/klic/src`, `lyra/prud`, `lyra/iptv`).
2. Súkromie: vo výstupe nikdy adresa, token, meno titulu či súboru ani id krabičky (MAC).
3. Beh na vzorovom denníku 8. 12. 19:55–21:32 (ak je k dispozícii; cesta v premennej `DENNIK_SERVERA`, inak
   `/mnt/user-data/uploads/ZBER_MERANI/_dennik-servera.txt`) a porovnanie s faktami skúšky 8. 12.
4. Výkon: denník desiatok MB do pár sekúnd. Nástroj nič nezapisuje.

Spustenie: python3 nastroje/skusky_rozbor_skusky.py
"""

import importlib.util
import os
import re
import tempfile
import time
import unittest
from pathlib import Path

TU = Path(__file__).resolve().parent
_spec = importlib.util.spec_from_file_location("rozbor_skusky", TU / "rozbor_skusky.py")
rs = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(rs)

VZOR = Path(os.environ.get("DENNIK_SERVERA", "/mnt/user-data/uploads/ZBER_MERANI/_dennik-servera.txt"))

MAC = "46-27-29-f7-03-ef"
MAC_INA = "b8-27-eb-a6-04-16"
TV = "TV (A8): TV "
DOMOV = "TV (A8): "  # riadky, ktoré Domov píše bez „TV “ (println IPTV_UPOZORNENIE)
MAC_VZOR = re.compile(r"[0-9a-fA-F]{2}(?:[-:][0-9a-fA-F]{2}){5}")


def r(cas, text, krabicka="02 X96 Max Plus", mac=MAC, den="2026-12-09"):
    return f"{den} {cas}  {krabicka} ({mac}): {text}"


def teplo(cas_s, teplota, zobr, dek, vyn, bez, pauza="nie", zvuk=3600, takt="1000/1000/1000", jadier="1/4", kol=2029,
          cpu=14):
    return (f"FILM_TEPLO cast=usek cas_s={cas_s} teplota={teplota} takt_mhz={takt} strop_mhz=1000/1908 "
            f"jadier={jadier} strazca=ano cpu_pct={cpu} hlavne_pct={cpu} system_pct=17 cpu_ms=3490/790 demux_ms=2 "
            f"demux_najviac_ms=0 bez_udajov=0 dekod_zvuku_ms={zvuk} zmiesanie_ms=97 blokov_zvuku=937 kol={kol} "
            f"praca_ms=4396 kolo_najviac_ms=7 osd_ms=36 osd_najviac_ms=0 posunov=0 dekodovanych={dek} "
            f"zobrazenych={zobr} vynechanych={vyn} bez_snimky={bez} pauza={pauza} zahodenych=0 zahodenych_posun=0 "
            f"zahodenych_plna=0 zahodenych_dvojitych=0 zahodenych_neznamych=0 zahodenych_brana=0 chladne=1/3")


def vysledok(cas_s, prvy, zobr, dek, vyn, teplota, stav="ok", takt="1000/1000/1000"):
    return (f"FILM_VYSLEDOK cas_s={cas_s} prvy_obraz_ms={prvy} paketov=900 dekodovanych={dek} zobrazenych={zobr} "
            f"vynechanych={vyn} opakovanych=0 skratenych=0 odchylka_ms=0.0/10.0 chybnych=0 zmien_zdroja=1 "
            f"teplota={teplota} zahodenych=0 obnoveni=800 bez_snimky=2 dvojitych=0 neznamych=0 preskocenych=0 "
            f"priklady=- neprijatych=0 poradie_od=0 takt_mhz={takt} strazca=ano cpu_pct=8 stav={stav}")


FILM_S3 = ("FILM verzia=1 subor=s3 kontajner=MP4 tok=H264 video=1920x800 fps=? dekoder=meson-vdec "
           "rezim=1920x1080@50.000 ciel=0,140,1920x800 monotonne=ano zvuk=pcmC0D0p(X96AIR):ZmiesanieNaStereo:"
           "32_bitov_·_48000_Hz_·_2_k._·_buffer_48000_rámcov_(1000_ms),_perióda_960")
FILM_PRUD = ("FILM verzia=1 subor=prud kontajner=MPEG-TS tok=H264 video=1280x720 fps=50.000 dekoder=meson-vdec "
             "rezim=1920x1080@50.000 ciel=0,0,1920x1080 monotonne=ano zvuk=pcmC0D0p(X96AIR):Pcm:32_bitov")
FILM_SUBOR = ("FILM verzia=1 subor=Tajny_Titul_Filmu_2024.mkv kontajner=Matroska tok=HEVC video=3840x2160 "
              "fps=23.976 dekoder=meson-vdec rezim=1920x1080@23.976 ciel=0,0,1920x1080 monotonne=ano zvuk=nie")

SYNTETICKY = [
    # verzia pred oknom a iná krabička (nesmie sa započítať)
    r("08:00:00", "reštart do verzie bc597b5 – krabička nečinná (meranie dobehlo, nebeží hybrid, film ani človek)"),
    r("09:59:00", "spustila sa bez ohláseného reštartu, predošlá správa pred 11 min – vypnutá, výpadok napájania "
                  "alebo pád? (A3b)"),
    r("10:00:01", TV + FILM_S3, krabicka="03 RPi 3 B+ kovový chladič", mac=MAC_INA),
    # Domov v pokoji, odozva, S3
    r("10:00:05", "DOMOV_POKOJ obraz=domov teplota=57.4 (57.2-57.6) takt=1000/1000 jadra=1/4 park=ano cpu_pct=1.0 "
                  "klic_ms=90 domov_ms=10 prebudeni_s=3.0 slucka_s=0.25 siet=zap gpu=suspended vpu=666 "
                  "rovina=1920x1080:XR24@50=415MBs okno_s=60"),
    r("10:00:10", TV + "vstup (Domov): kláves → obraz 12 ms (čítanie 0 ms, kreslenie 10 ms, prenos 2 ms)"),
    r("10:00:11", TV + "vstup (Domov): kláves → obraz 4 ms (čítanie 0 ms, kreslenie 3 ms, prenos 1 ms)"),
    r("10:00:12", TV + "vstup (S3): kláves → obraz 746 ms (čítanie 0 ms, kreslenie 742 ms, prenos 3 ms) · údaje po "
                       "596 ms"),
    r("10:00:13", TV + "S3: otvorenie z pamäte 16 ms · obnova zo servera 1400 ms · zmien 2"),
    r("10:00:14", TV + "S3: detail z pamäte 80 ms · doplnené zo servera 480 ms (zo súhrnu karty, zmena, plagát z RAM)"),
    r("10:00:15", "PLAGATY nacitanych=30 z_pamate=9 z_karty=9 zo_siete=21 loga=0 cakanie_ms_p50/p95=1600/4600 "
                  "dekod_ms_p50/p95=137/442 chyb=2"),
    r("10:00:16", TV + "S3: token obnovený vopred (platil ešte 120 s)"),
    # film S3 s pauzou, spánkom dekodéra a posunmi
    r("10:01:00", TV + "S3: film – prehrávač spustený (UlohaS3(HLS, dĺžka Some(6814176) ms, "
                       "pokračovať Some(542321) ms, "
                       "posun prúdu Some(542321) ms, 0 úsekov, ďalší diel false, 2 stôp zvuku, 2 titulkov))"),
    r("10:01:01", TV + "FILM_OBRAZOVKA karta_ms=- modeset=nie commit_ms=-"),
    r("10:01:02", TV + FILM_S3),
    r("10:01:02", "strážca: chladné prehrávanie – strop 1200 MHz, jadrá 2 (začiatok filmu, meson-vdec, úroveň 1/3)"),
    r("10:01:03", TV + "FILM_BRANA dovod=start druh=idr cakanie_na_idr_ms=0 zahodenych=0 vlozene_sady=nie "
                       "restart_dekodera=nie restartov=0"),
    r("10:01:15", TV + "FILM_ZACIATOK_OBRAZU hlavna=vypnuta roviny=video:zpos=0/hlavna:zpos=1 farba=1/1/1/obm "
                       "vzorky=0:120/128/136/1,500:120/128/136/1o,1000:120/128/136/1,2000:16/90/230/22,"
                       "3000:16/90/230/22,5000:16/90/230/22,8000:16/90/230/22,12000:16/90/230/22"),
    r("10:01:32", TV + teplo(30, "56.0-58.7", 704, 720, 7, 771, takt="1000/1093/1200", jadier="2/4")),
    r("10:01:32", "strážca: chladné prehrávanie – strop 1500 MHz, jadrá 2 (zhoršenie: vynechaných 7, úroveň 2/3)"),
    r("10:02:02", TV + teplo(30, "58.0-59.0", 720, 720, 0, 780)),
    r("10:02:02", TV + "FILM_CPU cas_s=60 takt_mhz=1000 cpu_ms=5400 zvuk_ms=1100 prevod_ms=90 demux_ms=4 osd_ms=40 "
                       "vlakna=klic-prehr:3200:900/prud-hls:1500:700/titulky:20:5"),
    r("10:02:03", "FILM_CHLAD teplota=63.1 sklon=+0.42 ustali=66.0 o10min=65.2 tau_s=840 uroven=0/3 dno=0 "
                  "strop_mhz=1000 jadra=1 regulator=0/23 nudza=nie rozhodnutie=predpoved dno_jadier=1 rozbeh_vyn=0 "
                  "hladovanie_vyn=0 merane_mhz=cpu:1000,vdec:667,hevcf:0,vpu:666"),
    r("10:02:10", TV + "S3_PRIEBEH udalost=pause poloha_ms=600000"),
    r("10:02:20", TV + "FILM_SPANOK uspany=ano po_ms=10000 kopia_ms=18 osd=nie hlavna=priehladna zdroj=siet"),
    r("10:02:32", TV + teplo(30, "58.5-59.2", 260, 260, 0, 30, pauza="ano", zvuk=900, kol=120, cpu=0)),
    r("10:03:02", TV + "FILM_CHLAD teplota=62.0 sklon=-0.20 ustali=60.0 o10min=60.5 tau_s=840 uroven=0/3 dno=0 "
                       "strop_mhz=1000 jadra=1 regulator=0/23 nudza=nie rozhodnutie=pauza dno_jadier=1 rozbeh_vyn=0 "
                       "hladovanie_vyn=0 merane_mhz=cpu:1000,vdec:0,hevcf:0,vpu:500"),
    r("10:12:20", TV + "FILM_SPANOK prebudenie=pokracuj spal_ms=600000 zdroj=siet"),
    r("10:12:21", TV + "FILM_SPANOK obnova_ms=1400"),
    r("10:12:22", TV + "FILM_POSUN ciel_ms=600000 od_ms=600000 stlaceni=0 snimok_znova=12"),
    r("10:12:23", TV + "FILM_BRANA dovod=posun druh=idr cakanie_na_idr_ms=181 zahodenych=0 vlozene_sady=nie "
                       "restart_dekodera=ano restartov=0"),
    r("10:12:30", TV + "FILM_PRETACANIE stlaceni=11 ciel_ms=660000 poloha_filmu_ms=600000"),
    r("10:12:31", TV + "FILM_POSUN ciel_ms=660000 od_ms=600000 stlaceni=11 snimok_znova=12"),
    r("10:12:33", TV + "FILM_POSUN_UDAJE ciel_ms=660000 pokus=0 cakanie_ms=1800"),
    # H148: posun s kópiou snímky, brána s čakaním na údaje a druhom/zdrojom bodu prístupu
    r("10:12:35", TV + "FILM_POSUN ciel_ms=680000 od_ms=670000 stlaceni=1 snimok_znova=12 kopia_ms=14"),
    r("10:12:36", TV + "FILM_BRANA dovod=posun druh=idr cakanie_na_idr_ms=1210 zahodenych=0 vlozene_sady=nie "
                       "restart_dekodera=ano restartov=0 zdroj=segment cakanie_na_udaje_ms=1200 kluc_po_ms=0"),
    r("10:12:36", TV + "FILM_POSUN_OBRAZ po_ms=1650"),
    r("10:12:40", TV + "FILM_POSUN_ZLYHAL ciel_ms=700000 pokus=0 cakanie_ms=6000 riesenie=novy_plan"),
    r("10:12:41", TV + "FILM_SPANOK uspany=nie dovod=kopia_na_rovinu"),
    r("10:12:45", TV + "FILM_ZVUK_HLADUJE ms=512 cas_ms=663017 diera=nie"),
    r("10:12:48", TV + "FILM_ZVUK_OBNOVENY po_ms=3184 zahodene_ms=1942 stalo_ms=1250 odchylka_ms=-15"),
    r("10:13:00", TV + "FILM_TEPLO cast=celok cas_s=118 teplota=56.0-59.2 takt_mhz=1000/1040/1500 "
                       "strop_mhz=1000/1908 jadier=1/4 strazca=ano cpu_pct=12 dekodovanych=2000 zobrazenych=1950 "
                       "vynechanych=7 bez_snimky=1600 chladne=0/3"),
    r("10:13:00", TV + "FILM_ZVUK zariadenie=pcmC0D0p nastavenie=32_bitov ramcov=100 podteceni=2 oneskorenie_ms=1000 "
                       "ramcov_spolu=5000 pauza_zariadenia=ano pauz_zariadenim=2 pauz_programom=0 chyb_pauzy=0 "
                       "zaseknuti=0 obmedzenych=0"),
    r("10:13:01", TV + "FILM_SIET opakovani=1 dns_z_pamate=1 dns_zastarane=0 dns_chyb=0 dns_vlastny=0 dns_c=0 "
                       "dns_spolocne=1 spojeni_nove=1 spojeni_znova=40 tls_chacha=0 tls_aes=1 aes_hw=1"),
    r("10:13:01", TV + vysledok(119.5, 1302, 1950, 2000, 7, "56.1-59.0", takt="1000/1040/1500")),
    r("10:13:01", "strážca: chladné prehrávanie – strop 1908 MHz, jadrá 4 (koniec filmu – normál)"),
    r("10:13:02", TV + "S3: priebeh – chyba (sieť nedostupná)"),
    # IPTV: stanica 61 zo zoznamu, potom šípkou na 62 (bez čiernej), chyba otvárania 63
    r("10:20:00", TV + "IPTV: stanica 61 (HLS)"),
    r("10:20:00", TV + "IPTV: prehrávač spustený (UlohaPrudu(HLS, hlavičky []))"),
    r("10:20:01", TV + "HLS: zvukových vydaní 3 (jazyky en,hu,cs), vybraté cs"),
    r("10:20:02", TV + "FILM_OBRAZOVKA karta_ms=366 modeset=ano dovod=iny_rezim commit_ms=180"),
    r("10:20:02", TV + FILM_PRUD),
    r("10:20:04", DOMOV + "IPTV_UPOZORNENIE zoznam: telo bez close_notify (TLS, do konca spojenia) – prijaté, môže byť "
                          "skrátené pocet=10"),
    r("10:20:05", TV + "HLS: zvuk nejde 1000 ms – obraz ide sám"),
    r("10:20:08", TV + "HLS: zvuk sa pripojil po 2700 ms"),
    r("10:20:09", TV + "HLS: časy zvuku a obrazu sa líšia o 100 s – zvuk posunutý na začiatok obrazu"),
    r("10:20:10", TV + "IPTV: zvuk – prepínam na hu (2/3)"),
    r("10:20:10", TV + "HLS: zvuk prepnutý na hu (2/3), segment 12785, od 24746 ms"),
    r("10:20:11", TV + "HLS: nový zvuk má inú časovú os – posunutý na začiatok segmentu"),
    r("10:20:12", TV + "IPTV: prepnutie stanice ďalšia (Hore, ovládač IR / klávesnica) – bez zastavenia prehrávača"),
    r("10:20:12", TV + "IPTV: stanica 62 (HLS)"),
    r("10:20:13", TV + "FILM_ZACIATOK_OBRAZU hlavna=priehladna roviny=video:zpos=0/hlavna:zpos=1 farba=2/2/2/? "
                       "vzorky=0:16/60/200/9,500:17/61/201/10"),
    r("10:20:13", TV + vysledok(11.2, 1803, 500, 510, 1, "60.0-60.4")),
    r("10:20:13", TV + "FILM_DRZANIE upratanie snimka=dekoder"),
    r("10:20:13", "strážca: chladné prehrávanie – strop 1908 MHz, jadrá 4 (koniec filmu – normál)"),
    r("10:20:14", TV + "HLS: zvukových vydaní 1 (jazyky cs), vybraté cs"),
    r("10:20:14", TV + "HLS_ZVUK_PRED_OBRAZOM zahodenych=650 zvuk_ms=1000 obraz_ms=14870 rozdiel_ms=13870"),
    r("10:20:14", TV + "FILM_OBRAZOVKA karta_ms=- modeset=nie commit_ms=-"),
    r("10:20:14", TV + FILM_PRUD),
    r("10:20:15", TV + "IPTV: prepnutie stanice – prvá snímka 640 ms (stará snímka držaná)"),
    r("10:20:25", TV + "FILM_ZACIATOK_OBRAZU hlavna=ostava roviny=- farba=2/2/2/? "
                       "vzorky=0:16/90/230/22,500:16/90/230/22o,1000:chyba(Permission_denied_(os_error_13))"),
    r("10:20:30", TV + "IPTV: OK počas vysielania – zoznam staníc (H70)"),
    r("10:20:30", TV + vysledok(16.0, 1250, 400, 400, 0, "60.4-60.6")),
    r("10:20:31", TV + "FILM_DRZANIE vyprsalo druh=stanica ms=3000 vypnute=ano"),
    r("10:21:00", TV + "IPTV: stanica 63 (HLS)"),
    r("10:21:12", TV + "FILM_CHYBA prúd: HTTP 403 z https://server.example.net/live/meno/heslo/123.ts token=abcd1234 "
                       "(192.168.1.20:8080) „Tajný titul“"),
    r("10:21:12", TV + "FILM_SIET opakovani=4 dns_z_pamate=4 dns_zastarane=0 dns_chyb=0 dns_vlastny=0 dns_c=0 "
                       "dns_spolocne=1 spojeni_nove=0 spojeni_znova=0 tls_chacha=0 tls_aes=0 aes_hw=1"),
    r("10:21:12", TV + vysledok(12.0, "-", 0, 0, 0, "61.2-60.3", stav="chyba")),
    r("10:21:20", TV + "IPTV: pamäť staníc uložená (29 KiB, 160 ms)"),
    r("10:21:30", TV + "IPTV: VOD – Filmy"),
    r("10:21:30", TV + "vstup (IPTV): kláves → obraz 319 ms (čítanie 0 ms, kreslenie 312 ms, prenos 7 ms)"),
    r("10:21:31", TV + "IPTV: VOD kategórie z pamäte karty – 29 filmov, 32 seriálov, 41 ms; obnova zo siete"),
    r("10:21:32", "TV vstup (CEC): stlačenie → správca systému 5 ms (čakanie v jadre)"),
    r("10:21:21", TV + "IPTV: stanica číslo 11"),
    r("10:21:22", "CEC_CISLICA opakovanie cislica=1 od_predosleho_ms=250 od_prveho_ms=250 poradie=1 (bez Released – "
                  "ide ako nové stlačenie)"),
    r("10:21:23", "KLÍČ: CEC_CISLICA opakovanie cislica=1 od_predosleho_ms=300 od_prveho_ms=550 poradie=2 (bez "
                  "Released – ide ako nové stlačenie)"),
    # súbor s menom titulu (meno sa nesmie objaviť), pád prehrávača
    r("10:30:00", TV + "FILM_OBRAZOVKA karta_ms=330 modeset=ano dovod=iny_rezim commit_ms=150"),
    r("10:30:00", TV + FILM_SUBOR),
    r("10:30:05", TV + "prehrávač: panic – thread 'main' panicked at src/prehravac.rs:10:5 /home/x/Tajny_Titul.mkv"),
    r("10:30:06", TV + "FILM_CHYBA dekodér: Invalid argument (os error 22)"),
    r("10:30:06", TV + vysledok(6.0, "-", 0, 0, 0, "61.0-61.0", stav="chyba")),
    r("10:31:00", "znova sa spustila 54 s po predošlej správe bez ohláseného reštartu – pád, strážny časovač alebo "
                  "kolísanie napájania? (A3b)"),
    # mimo okna
    r("12:00:00", TV + vysledok(5.0, 999, 1, 1, 0, "50.0-50.0")),
]


def zapis(priecinok, riadky, meno="_dennik-servera.txt"):
    p = Path(priecinok) / meno
    p.write_text("\n".join(riadky) + "\n", encoding="utf-8")
    return p


class SynteticketRiadky(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.subor = zapis(cls.tmp.name, SYNTETICKY)
        cls.text, cls.r = rs.rozober(str(cls.subor), "02", "10:00", "11:00", "2026-12-09")

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def test_filmy_v_poradi_a_zdroje(self):
        f = self.r.filmy
        self.assertEqual([x.nazov_zdroja() for x in f], ["S3", "IPTV st. 61", "IPTV st. 62", "IPTV st. 63", "súbor"])
        self.assertEqual(f[0].plan_od_s, 542)
        self.assertEqual(f[2].ako, "šípka")
        self.assertEqual(f[1].vysledok["prvy_obraz_ms"], "1803")
        self.assertEqual(f[3].film, None, "stanica 63 sa neotvorila – bez riadka FILM")
        self.assertEqual(f[3].chyby[0][0][11:], "10:21:12")
        self.assertIn("| 1 | 10:01:01 | S3 | H264 | 1920x800 | – | 1302 | 119,5 | ok | 56,0–59,2 | 1000/1040/1500 |",
                      self.text)
        self.assertNotIn("999", self.text, "riadok mimo okna")
        self.assertIn("- verzia KLÍČa pred oknom: bc597b5", self.text)

    def test_ina_krabicka_sa_nepocita(self):
        self.assertEqual(len(self.r.filmy), 5)
        self.assertNotIn("03 RPi", self.text)

    def test_teplota_takt_strazca_useky(self):
        f = self.r.filmy[0]
        self.assertEqual(f.teplota(), (56.0, 59.2))
        self.assertEqual(len(f.useky), 3)
        self.assertEqual([s[1:3] for s in f.strazca], [(1200, 2), (1500, 2), (1908, 4)])
        self.assertIn("krivka (max. úsekov po 30 s): 58,7 → 59,0 → 59,2", self.text)
        self.assertIn("(zhoršenie: vynechaných 7, úroveň 2/3)", self.text)
        self.assertIn("| 0:31 | 56,0–58,7 | 1093/1200 | 2 | 704/720 | 7 | 771 |  | 3600 | 14 (14) | 2029 |", self.text)
        self.assertIn("| 1:31 | 58,5–59,2 | 1000/1000 | 1 | 260/260 | 0 | 30 | 1 | 900 | 0 (0) | 120 |", self.text)
        self.assertIn("úseky s pauzou: 1; kôl 120–120, cpu % 0–0", self.text)
        self.assertIn("FILM_SIET: spojení nové 1, znova 40; TLS chacha 0, aes 1 (aes_hw 1); opakovaní 1", self.text)
        self.assertIn("dekod_zvuku_ms za 30 s (bez pauzy): 3600–3600", self.text)

    def test_cpu_chlad_merane(self):
        self.assertIn("FILM_CPU (1×, cpu_ms spolu 5400): klic-prehr 3200 ms (jadro 900) 59 %, prud-hls 1500 ms",
                      self.text)
        self.assertIn("FILM_CHLAD (2×, posledný 10:03:02): teplota 62.0, sklon -0.20 °C/min", self.text)
        self.assertIn("merane_mhz: cpu 1000, vdec 0–667, hevcf 0, vpu 500–666", self.text)

    def test_pauza_spanok_drzanie_posuny(self):
        t = self.text
        self.assertIn("film 1: S3_PRIEBEH pause 1×, úsekov s pauza=ano 1", t)
        self.assertIn("uspaný po 10000 ms, kópia 18 ms, OSD nie, hlavná priehladna, zdroj siet", t)
        self.assertIn("prebudenie pokracuj, spal 600000 ms, zdroj siet", t)
        self.assertIn("obnova 1400 ms (prebudenie → prvá nová snímka)", t)
        self.assertIn("NEUSPANÝ – dôvod kopia_na_rovinu", t)
        self.assertIn("lehota vypršala – druh stanica, 3000 ms, vypnuté ano", t)
        self.assertIn("upratanie – na rovine ostala snímka: dekoder", t)
        self.assertIn("návrat na to isté miesto (pauza)", t)
        self.assertIn("z 600 s na 660 s (skok 60 s), stlačení 11", t)
        self.assertIn("prvé údaje po 1800 ms (pokus 0)", t)
        self.assertIn("ZLYHAL – čakanie 6000 ms, pokus 0, riešenie novy_plan", t)
        self.assertIn("pretáčanie držaním – stlačení 11", t)
        self.assertIn("čakanie na IDR 181 ms", t)
        self.assertIn("zahodených 0 – prvý paket už bol kľúč (čakanie = údaje, nie kľúč)", t)
        self.assertIn("z 670 s na 680 s (skok 10 s), stlačení 1, kópia snímky 14 ms", t)
        self.assertIn("z toho na údaje 1200 ms, kľúč po 0 ms média, druh idr, zdroj segment", t)
        self.assertIn("nová snímka po 1650 ms (dovtedy kópia poslednej, nie čierna – H148)", t)

    def test_zvuk(self):
        t = self.text
        self.assertIn("| 1 | S3 | 100 | 5000 | 2 | 0 | 1 | 512 | 3184 |", t)
        self.assertIn("`HLS: zvuk nejde` 1×, `zvuk sa pripojil` 1×", t)
        self.assertIn("`časy zvuku a obrazu sa líšia`: 1× (o 100 s)", t)
        self.assertIn("`nový zvuk má inú časovú os`: 1×", t)
        self.assertIn("`HLS_ZVUK_PRED_OBRAZOM` (H148, zvuk pred prvým obrazom zahodený): 1×, rozdiel p50/p95/max ms "
                      "13870", t)
        self.assertIn("po 3184 ms, zahodené 1942 ms, stálo 1250 ms, odchýlka -15 ms", t)
        # riadok HLS otvárajúcej sa stanice patrí jej, nie predošlej
        self.assertIn("10:20:01 film 2: vydaní 3 (en,hu,cs), vybraté cs", t)
        self.assertIn("10:20:14 film 3: vydaní 1 (cs), vybraté cs", t)
        self.assertIn("10:20:10 film 2: HLS prepnutý na hu (2/3), od 24746 ms", t)

    def test_obraz_h127(self):
        z = self.r.zaciatky_obrazu
        self.assertEqual(len(z), 3)
        v = [rs.vyhodnot_zaciatok(p.get("hlavna"), rs.vzorky_obrazu(s)) for _, _, p, s in z]
        self.assertTrue(v[0].startswith("DEKODÉR – sivé prvé snímky (do 1000 ms, normálne od 2000 ms)"), v[0])
        self.assertIn("OSD nad videom pri začiatku (500 ms)", v[0])
        self.assertIn("TELEVÍZOR", v[1])
        self.assertIn("chyba", v[2])
        self.assertIn("modeset áno 2×", self.text)
        # pravidlá: čierna snímka nie je sivá, sivá scéna celý čas – bez záveru
        cierna = rs.vzorky_obrazu("0:16/16/17/0,500:16/90/230/22")
        self.assertIn("TELEVÍZOR", rs.vyhodnot_zaciatok("vypnuta", cierna))
        siva = rs.vzorky_obrazu("0:120/128/136/1,12000:118/126/134/2")
        self.assertIn("bez záveru", rs.vyhodnot_zaciatok("vypnuta", siva))
        self.assertEqual(rs.vyhodnot_zaciatok("vypnuta", []), "bez vzoriek")

    def test_iptv(self):
        t = self.text
        self.assertIn("`prepnutie stanice – prvá snímka` (stará snímka držaná): 1×, p50/p95/max 640 / 640 / 640 ms", t)
        self.assertIn("IPTV_UPOZORNENIE: zoznam 1× (pocet do 10)", t)
        self.assertIn("pamäť staníc uložená (29 KiB, 160 ms)", t)
        self.assertIn("stanica číslom: 10:21:21 → 11", t)
        self.assertIn("VOD časy (ms, p50/p95/max): Filmy 1× 319 / 319 / 319; kategórie z karty 1× 41 / 41 / 41", t)
        self.assertIn("| CEC | stlačenie → KLÍČ | 1 | 5 / 5 / 5 |", t)
        self.assertIn("| 10:21:22 | 1 | 250 | 250 | 1 |", t)
        self.assertIn("| 10:21:23 | 1 | 300 | 550 | 2 |", t)
        self.assertIn("bez prvého obrazu: 1× (10:21:00 IPTV st. 63)", t)

    def test_domov(self):
        t = self.text
        self.assertIn("| 10:00:05 | domov | 57.4 (57.2-57.6) | 1000/1000 | 1/4 | ano | 1.0 | 3.0 | 0.25 | zap | "
                      "suspended "
                      "| 666 | 1920x1080:XR24@50=415MBs |", t)
        self.assertIn("| Domov | kláves | 2 | 4 / 12 / 12 |", t)
        self.assertIn("detail z pamäte: 1×", t)
        self.assertIn("detail doplnený zo servera: 1×, p50/p95/max 480 / 480 / 480 ms", t)
        self.assertIn("PLAGATY 10:00:15: načítaných 30, zo siete 21, čakanie p50/p95 1600/4600 ms", t)
        self.assertIn("S3 token: 1× (platil ešte: 120 s)", t)
        self.assertIn("S3: sieť nedostupná 1× (10:13:02)", t)

    def test_upozornenia(self):
        t = self.text
        self.assertIn("FILM_CHYBA: 2×", t)
        self.assertIn("dekodér: Invalid argument (os error 22)", t)
        self.assertIn("pády (panic): 1", t)
        self.assertIn("neohlásené reštarty (A3b): 1", t)
        self.assertIn("10:31:00 spustila sa bez ohláseného reštartu, 54 s po predošlej správe", t)
        self.assertIn("strážca – zhoršenie: 1×", t)
        self.assertIn("FILM_SIET opakovania po chybe siete: film 1: 1, film 4: 4", t)

    def test_sukromie(self):
        t = self.text
        self.assertIsNone(MAC_VZOR.search(t), "id krabičky (MAC) vo výstupe")
        for zakazane in ("http", "example", "192.168", "heslo/", "abcd1234", "Tajn", "Titul", ".mkv", "/home"):
            self.assertNotIn(zakazane, t)
        self.assertIn("<adresa>", t)
        self.assertEqual(rs.bezpecny_text("x emb_01a23daa6bac719ca8484d7cb7edf7e6_4 y"), "x <id> y")
        self.assertEqual(rs.bezpecny_text("spojenie [fe80::1]:443 zlyhalo"), "spojenie <adresa> zlyhalo")
        self.assertEqual(rs.bezpecny_text("token=eyJhbGciOi"), "token=<skryté>")

    def test_nic_nezapisuje(self):
        pred = sorted(p.name for p in Path(self.tmp.name).iterdir())
        mtime = self.subor.stat().st_mtime_ns
        rs.rozober(str(self.subor), "02", "10:00")
        self.assertEqual(sorted(p.name for p in Path(self.tmp.name).iterdir()), pred)
        self.assertEqual(self.subor.stat().st_mtime_ns, mtime)


class OknoAParametre(unittest.TestCase):
    def test_okno_cez_polnoc_a_predvoleny_den(self):
        with tempfile.TemporaryDirectory() as d:
            riadky = [
                r("23:50:00", TV + vysledok(5.0, 1111, 1, 1, 0, "50.0-50.0"), den="2026-12-08"),
                r("00:10:00", TV + vysledok(5.0, 2222, 1, 1, 0, "50.0-50.0"), den="2026-12-09"),
                r("00:40:00", TV + vysledok(5.0, 3333, 1, 1, 0, "50.0-50.0"), den="2026-12-09"),
            ]
            p = zapis(d, riadky)
            text, rr = rs.rozober(str(p), "02", "23:30", "00:30", "2026-12-08")
            self.assertEqual([f.vysledok["prvy_obraz_ms"] for f in rr.filmy], ["1111", "2222"])
            # bez --den: posledný deň so záznamom v okne (23:30–00:30 začína 8. 12.)
            text, rr = rs.rozober(str(p), "02", "23:30", "00:30")
            self.assertIn("2026-12-08 23:30–00:30", text)
            # bez --do: do konca dňa
            text, rr = rs.rozober(str(p), "02", "00:00")
            self.assertEqual([f.vysledok["prvy_obraz_ms"] for f in rr.filmy], ["2222", "3333"])

    def test_prikazovy_riadok(self):
        with tempfile.TemporaryDirectory() as d:
            p = zapis(d, SYNTETICKY)
            with self.assertRaises(SystemExit):
                rs.main(["--od", "25:00", "--krabicka", "02", "--subor", str(p)])
            with self.assertRaises(SystemExit):
                rs.main(["--od", "10:00", "--krabicka", "x", "--subor", str(p)])
            with self.assertRaises(SystemExit):
                rs.main(["--od", "10:00", "--krabicka", "02", "--subor", str(Path(d) / "nie.txt")])

    def test_vykon_desiatky_mb(self):
        """~40 MB denníka do pár sekúnd: 6 iných krabičiek (rýchlo preskočené) a krabička 02 celý čas v okne."""
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "_dennik-servera.txt"
            ine = [x.replace("02 X96 Max Plus", f"0{k} Krabička") for k in range(3, 9) for x in SYNTETICKY]
            blok = "\n".join(SYNTETICKY + ine) + "\n"
            with open(p, "w", encoding="utf-8") as f:
                for _ in range(40_000_000 // len(blok.encode()) + 1):
                    f.write(blok)
            self.assertGreater(p.stat().st_size, 40_000_000)
            t0 = time.monotonic()
            text, rr = rs.rozober(str(p), "02", "10:00", "11:00", "2026-12-09")
            trvanie = time.monotonic() - t0
            self.assertLess(trvanie, 8.0, f"{trvanie:.1f} s")
            self.assertGreater(len(rr.filmy), 1000)
            self.assertIsNone(MAC_VZOR.search(text))


@unittest.skipUnless(VZOR.is_file(), f"vzorový denník {VZOR} nie je")
class VzorovyDennik8dec(unittest.TestCase):
    """Skúška vlastníka 8. 12. 19:55–21:32 na 02 X96 (verzia 32dfcba) – fakty z /home/claude/skuska-8-12.md časť 2."""

    @classmethod
    def setUpClass(cls):
        pred = VZOR.stat().st_mtime_ns
        cls.text, cls.r = rs.rozober(str(VZOR), "02", "19:55", "21:32", "2026-12-08")
        assert VZOR.stat().st_mtime_ns == pred

    def test_beh_bez_chyby_a_sukromie(self):
        self.assertTrue(self.text.startswith("# Rozbor skúšky – krabička 02, 2026-12-08 19:55–21:32"))
        self.assertIsNone(MAC_VZOR.search(self.text))
        self.assertNotIn("emb_", self.text)
        self.assertNotIn("http", self.text)
        self.assertIn("verzia KLÍČa pred oknom: 32dfcba", self.text)

    def test_filmy_s3_a_teplota(self):
        f = self.r.filmy
        s3 = [x for x in f if x.zdroj == "S3"]
        self.assertEqual(len(s3), 4)
        self.assertEqual(len(f), 30)
        # „Teplota 02 počas filmu 56 → 66 °C“: prvý film S3 od 56,0 °C, druhý (po Stop a Pokračovať) do 66,5 °C
        self.assertEqual(s3[0].teplota()[0], 56.0)
        self.assertEqual(s3[1].teplota()[1], 66.5)
        # takt na dne 1000 MHz, 1 jadro
        self.assertTrue(all(x.takt().startswith("1000/") for x in s3))
        self.assertEqual(s3[0].vysledok["prvy_obraz_ms"], "1416")
        # „ramcov=733504 (15 s zvuku za 323 s) a v 2. filme ramcov=0“
        self.assertEqual(s3[0].zvuk["ramcov"], "733504")
        self.assertEqual(s3[1].zvuk["ramcov"], "0")
        # „Posun počas pauzy o +320 s → žiadna snímka až do Stop“
        self.assertIn("z 134 s na 454 s (skok 320 s)", self.text)

    def test_iptv_prvy_obraz(self):
        iptv = [x for x in self.r.filmy if x.zdroj == "IPTV"]
        prve = [int(x.vysledok["prvy_obraz_ms"]) for x in iptv if x.vysledok and x.vysledok["prvy_obraz_ms"] != "-"]
        self.assertEqual((min(prve), max(prve), len(prve)), (1150, 3145, 22))
        # „prvy_obraz_ms 1302–2388 (14 prepnutí)“ = séria 21:25–21:28 (50p stanice 60–67)
        seria = [int(x.vysledok["prvy_obraz_ms"]) for x in iptv
                 if x.zaciatok >= "2026-12-08 21:25:00" and x.vysledok and x.vysledok["prvy_obraz_ms"] != "-"]
        self.assertEqual((min(seria), max(seria)), (1302, 2388))
        self.assertIn("FILM_BRANA start – čakanie na IDR: 0–13885 ms", self.text)

    def test_zvuk_hls(self):
        nejde = [x for x in self.r.zvuk_hls if x[2] == "nejde"]
        prip = [x[3] for x in self.r.zvuk_hls if x[2] == "pripojil"]
        self.assertEqual(len(nejde), 34)
        # „zvuk sa pripojil po 2,7–5,3 s“ v sérii po zmene jazyka (Cinemax)
        self.assertEqual(max(prip), 5280)
        self.assertIn("séria 21:28:46–21:30:50 (film 30): 23× zvuk nejde", self.text)

    def test_siet_a_s3(self):
        self.assertIn("S3: sieť nedostupná 10×", self.text)
        self.assertIn("otvorenie z pamäte: 2×, p50/p95/max 16 / 293 / 293 ms", self.text)
        self.assertIn("S3 token: 4× (platil ešte: 0 s, 0 s, 28 s, 0 s)", self.text)


if __name__ == "__main__":
    unittest.main(verbosity=2)
