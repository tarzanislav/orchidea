#!/usr/bin/env python3
"""Skúšky nástroja `rozbor_skusky.py` (H144) – len štandardná knižnica (unittest).

1. Syntetické riadky každého druhu (aj nové z noci 8./9. 12.: FILM_CPU, FILM_CHLAD, FILM_SPANOK, FILM_DRZANIE,
   FILM_ZACIATOK_OBRAZU, DOMOV_POKOJ, CEC_CISLICA, IPTV_UPOZORNENIE, PLAGATY, prvá snímka po prepnutí stanice …)
   v tvare podľa kódu, ktorý ich píše (`sklenik/klic/src`, `lyra/prud`, `lyra/iptv`).
   H160: riadky z 9. 12. – SETRIC (H145), `zmiesanie=` (H146), náhľady S3 a vlákna plagátov (H147/H149), FILM_BRANA
   s čakaním na údaje, FILM_BRANA_LEHOTA_I, FILM_BRANA_SUHRN (H148/H152), tokeny S3, dôvody odhlásenia a TV PANIKA
   (H153/H156), titulky S3 (H154), FILM_CHLAD a strážca „ďalší film rovnakého druhu“ (H133/H139/H141), FILM_SPANOK
   zdroj= a FILM_DRZANIE snimka=kopia (H136/H141) a časť „Kľúčové otázky skúšky 9. 12.“ (áno / nie / nevieme).
   H176: riadky z 10. 12. – FILM_START, FILM_CISTY_ZACIATOK, `hore=` (biely pásik hore), strážca „zvýšenie
   nepomohlo“, FILM_CHLAD osd_vyn/strop_ucinku a kľúčové otázky 10–12 (H171/H176).
2. Súkromie: vo výstupe nikdy adresa, token, meno titulu či súboru ani id krabičky (MAC) či id titulkov.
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

MAC = "46-00-00-00-00-02"
MAC_INA = "02-00-00-00-00-03"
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
    # H408: výber zvuku pri štarte filmu (nie súhrn zvuku z konca filmu)
    r("10:01:02", TV + "FILM_ZVUK vyber=stopa ponuknutych=2 vybrate=1 jazyk=cs dovod=plan neotvorenych=0 kodek=AC-3 "
                       "kanaly=6 vystup=lpcm6 segmenty=- hra=ano"),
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
    r("10:12:31", TV + "FILM_POSUN ciel_ms=660000 od_ms=600000 stlaceni=11 snimok_znova=12 sposob=kluc "
                       "kluc_ms=660480 blizko=ano"),
    r("10:12:33", TV + "FILM_POSUN_UDAJE ciel_ms=660000 pokus=0 cakanie_ms=1800"),
    # H148: posun s kópiou snímky, brána s čakaním na údaje a druhom/zdrojom bodu prístupu
    r("10:12:35", TV + "FILM_POSUN ciel_ms=680000 od_ms=670000 stlaceni=1 snimok_znova=12 kopia_ms=14"),
    r("10:12:36", TV + "FILM_BRANA dovod=posun druh=idr cakanie_na_idr_ms=1210 zahodenych=0 vlozene_sady=nie "
                       "restart_dekodera=ano restartov=0 zdroj=segment cakanie_na_udaje_ms=1200 kluc_po_ms=0"),
    r("10:12:36", TV + "FILM_POSUN_OBRAZ po_ms=1650"),
    # H195: čistý obraz po posune (sivé skryté pod kópiou) a strážca slučky prehrávača
    r("10:12:37", TV + "FILM_POSUN_CISTY skrytych=2 ms=1284 dovod=cista citanie_us=900/2400/3 "
                       "vzorky=60/114/114/2,85/114/114/0,16/70/180/9"),
    r("10:12:38", TV + "FILM_ZASEKNUTIE etapa=dekoder_odznova bez_pokroku_ms=3004 stav=stoji"),
    r("10:12:39", TV + "FILM_POSUN ciel_ms=690000 od_ms=680000 stlaceni=1 snimok_znova=12 kopia_ms=15 sposob=kluc "
                       "kluc_ms=- blizko=-"),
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
    r("10:30:00", TV + "FILM_ZVUK vyber=stopa ponuknutych=1 vybrate=1 jazyk=- dovod=prve neotvorenych=0 kodek=- "
                       "kanaly=- vystup=- segmenty=- hra=nie chyba=stopa_DTS:_dekodér_zvuku_DTS_ešte_nie_je"),
    r("10:30:05", TV + "prehrávač: panic – thread 'main' panicked at src/prehravac.rs:10:5 /home/x/Tajny_Titul.mkv"),
    r("10:30:06", TV + "FILM_CHYBA dekodér: Invalid argument (os error 22)"),
    r("10:30:06", TV + vysledok(6.0, "-", 0, 0, 0, "61.0-61.0", stav="chyba")),
    r("10:31:00", "znova sa spustila 54 s po predošlej správe bez ohláseného reštartu – pád, strážny časovač alebo "
                  "kolísanie napájania? (A3b)"),
    # mimo okna
    r("12:00:00", TV + vysledok(5.0, 999, 1, 1, 0, "50.0-50.0")),
]


def pokoj(obraz, teplota, rovina="1920x1080:XR24@50=415MBs"):
    return (f"DOMOV_POKOJ obraz={obraz} teplota={teplota} ({teplota}-{teplota}) takt=1000/1000 jadra=1/4 park=ano "
            f"cpu_pct=0.8 klic_ms=80 domov_ms=9 prebudeni_s=3.0 slucka_s=0.25 siet=spi gpu=suspended vpu=666 "
            f"rovina={rovina} okno_s=60")


def chlad(teplota, rozhodnutie, dno_jadier, rozbeh, hladovanie):
    return (f"FILM_CHLAD teplota={teplota} sklon=+0.30 ustali=64.0 o10min=64.5 tau_s=840 uroven=0/3 dno=0 "
            f"strop_mhz=1000 jadra={dno_jadier} regulator=0/23 nudza=nie rozhodnutie={rozhodnutie} "
            f"dno_jadier={dno_jadier} rozbeh_vyn={rozbeh} hladovanie_vyn={hladovanie} merane_mhz=cpu:1000,vdec:667")


SUHRN_BRANY = ("FILM_BRANA_SUHRN pred_klucom={pk} veducich=0 skrytych=0 otvoreni={ot} poistka=0 vlozenych_sad=0 "
               "bez_sad=0 restartov={re} i_po_lehote={i} restartov_po_i={ri} chyb_po_i=0 i_ciastocnych={ic} "
               "lehota_i={li}")
EMB = "emb_01a23daa6bac719ca8484d7cb7edf7e6_3"

# H160: riadky KLÍČa, ktoré pribudli 9. 12. (tvar podľa kódu, ktorý ich píše) – okno 18:00–20:00
SYNTETICKY_9DEC = [
    # Domov v pokoji a šetrič na menšej rovine (H145) – teplota pred a počas
    r("18:00:00", pokoj("domov", "57.4")),
    r("18:10:00", pokoj("domov", "57.8")),
    r("18:15:00", DOMOV + "SETRIC zaciatok rovina=960x540:RG16 skalovanie=ano mbs=52 dovod_zaloha=- commit_ms=18"),
    r("18:25:00", pokoj("setric", "56.1", "960x540:RG16@50=52MBs")),
    r("18:35:00", pokoj("setric", "55.2", "960x540:RG16@50=52MBs")),
    r("18:44:00", DOMOV + "SETRIC koniec rovina=1920x1080:XR24 skalovanie=nie mbs=415 setric=960x540:RG16 "
                          "navrat=bez_modesetu navrat_ms=17 trvanie_min=29 dovod_zaloha=-"),
    # S3: náhľady, plagáty (H147/H149), tokeny pod zámkom (H153/H156)
    r("18:45:00", TV + "S3: náhľady – šírky 3 (160–780)"),
    r("18:45:01", TV + "plagáty: RAM 64 MiB (3 % z 3,8 GiB pamäte; ≈ 300 plagátov 240 × 360), logá 8 MiB; vlakien=3 "
                       "(jadrá prítomné 4, zapnuté 1)"),
    r("18:45:05", "PLAGATY nacitanych=30 z_pamate=0 z_karty=0 zo_siete=30 loga=0 cakanie_ms_p50/p95=300/900 "
                  "dekod_ms_p50/p95=40/90 chyb=0 nahlad=ano"),
    r("18:46:00", DOMOV + "S3: čakám na zámok tokenov (iný proces) – najviac 20 s"),
    r("18:46:01", TV + "S3: token obnovený (zdroj=karta_iny_klient)"),
    r("18:46:02", DOMOV + "TV S3: skúška spojenia – vlákno S3 už beží (otvorené skôr), predohrev dostane ono"),
    r("18:47:00", TV + "S3: token obnovený vopred (platil ešte 45 s)"),
    r("18:47:00", TV + "S3: token obnovený (zdroj=server)"),
    # titulky S3 (H154) – id stopy sa nesmie objaviť vo výstupe
    r("18:50:00", TV + f"S3: titulky {EMB} – 40 kB za 820 ms"),
    r("18:50:05", TV + f"S3: titulky {EMB} – už sa sťahujú, bez druhého sťahovania"),
    r("18:50:06", TV + "S3: titulky ext_c – 2 sťahovania bežia, spustia sa po uvoľnení miesta"),
    r("18:50:07", TV + "S3: titulky ext_b – server neodpovedal za 8 s, ešte raz o 2 s"),
    r("18:50:10", TV + "S3: titulky ext_c – miesto voľné, sťahujú sa"),
    r("18:50:11", TV + "S3: titulky ext_c – 12 kB za 1500 ms"),
    r("18:50:12", TV + "S3: titulky pre prehrávač (SuborTitulkov(ext_c, 12288 B))"),
    # film S3: zmiešanie pred bankou (H146), teplý štart, rozbeh a hladovanie (H139), spánok zo siete (H141),
    # posuny s kópiou a čakanie na údaje vs. kľúč (H148)
    r("19:00:00", TV + "S3: film – prehrávač spustený (UlohaS3(HLS, dĺžka Some(6814176) ms, pokračovať Some(1200000) "
                       "ms, posun prúdu Some(1200000) ms, 0 úsekov, ďalší diel false, 2 stôp zvuku, 2 titulkov))"),
    r("19:00:01", TV + "FILM_OBRAZOVKA karta_ms=- modeset=nie commit_ms=-"),
    r("19:00:02", TV + FILM_S3 + " zmiesanie=pred_bankou"),
    r("19:00:02", "strážca: chladné prehrávanie – strop 1000 MHz, jadrá 2 (začiatok filmu, meson-vdec, úroveň 0/3, "
                  "teplá krabička 61.2 °C, na dne 1 jadro až po úseku bez vynechaných snímok)"),
    r("19:00:03", TV + "FILM_BRANA dovod=start druh=idr cakanie_na_idr_ms=900 zahodenych=0 vlozene_sady=nie "
                       "restart_dekodera=nie restartov=0 zdroj=segment cakanie_na_udaje_ms=850 kluc_po_ms=0"),
    r("19:00:15", TV + "FILM_ZACIATOK_OBRAZU hlavna=vypnuta roviny=video:zpos=0/hlavna:zpos=1 farba=1/1/1/obm "
                       "vzorky=0:16/90/230/22,500:16/91/231/22,1000:16/90/230/22"),
    r("19:00:32", TV + teplo(30, "61.2-63.0", 704, 720, 9, 771, zvuk=1100, jadier="2/4")),
    r("19:01:02", TV + chlad("63.0", "rozbeh", 2, 1, 0)),
    r("19:01:02", TV + teplo(30, "63.0-64.1", 712, 720, 9, 771, zvuk=1150, jadier="2/4")),
    r("19:01:02", "strážca: chladné prehrávanie – strop 1000 MHz, jadrá 2 (hladovanie siete (bez dát 12) a "
                  "vynechaných 9 na dne – druhé jadro, takt ostáva)"),
    r("19:01:32", TV + teplo(30, "64.1-66.2", 720, 720, 0, 780, zvuk=1050, jadier="2/4")),
    r("19:02:02", TV + chlad("66.2", "hladovanie_2_jadra", 2, 1, 2)),
    r("19:02:02", "strážca: chladné prehrávanie – strop 1000 MHz, jadrá 1 (úsek na dne bez vynechaných snímok, "
                  "procesor 30 % – na dne 1 jadro)"),
    r("19:02:10", TV + "S3_PRIEBEH udalost=pause poloha_ms=1320000"),
    r("19:02:32", TV + teplo(30, "65.0-65.8", 100, 100, 0, 600, pauza="ano", zvuk=0, kol=120, cpu=0)),
    r("19:03:02", TV + teplo(30, "64.0-65.0", 0, 0, 0, 1500, pauza="ano", zvuk=0, kol=120, cpu=0)),
    r("19:03:10", TV + "FILM_SPANOK uspany=ano po_ms=60000 kopia_ms=- osd=nie hlavna=- zdroj=siet"),
    r("19:03:32", TV + teplo(30, "63.0-64.0", 0, 0, 0, 1500, pauza="ano", zvuk=0, kol=120, cpu=0)),
    r("19:04:45", TV + "FILM_SPANOK prebudenie=pokracuj spal_ms=95000 zdroj=siet"),
    r("19:04:46", TV + "FILM_SPANOK obnova_ms=1650"),
    r("19:05:00", TV + "FILM_POSUN ciel_ms=1300000 od_ms=1200000 stlaceni=3 snimok_znova=12 kopia_ms=16"),
    r("19:05:02", TV + "FILM_BRANA dovod=posun druh=idr cakanie_na_idr_ms=2400 zahodenych=40 vlozene_sady=nie "
                       "restart_dekodera=ano restartov=0 zdroj=segment cakanie_na_udaje_ms=600 kluc_po_ms=1800"),
    r("19:05:02", TV + "FILM_POSUN_OBRAZ po_ms=2450"),
    r("19:05:10", TV + "FILM_POSUN ciel_ms=1400000 od_ms=1300000 stlaceni=1 snimok_znova=12 kopia_ms=12"),
    r("19:05:11", TV + "FILM_BRANA dovod=posun druh=cra cakanie_na_idr_ms=700 zahodenych=0 vlozene_sady=nie "
                       "restart_dekodera=ano restartov=0 zdroj=segment cakanie_na_udaje_ms=650 kluc_po_ms=40"),
    r("19:05:11", TV + "FILM_POSUN_OBRAZ po_ms=760"),
    r("19:06:00", TV + SUHRN_BRANY.format(pk=40, ot=3, re=0, i=0, ri=0, ic=0, li="zapnuta")),
    r("19:06:00", TV + "FILM_TEPLO cast=celok cas_s=358 teplota=61.2-66.2 takt_mhz=1000/1000/1000 strop_mhz=1000/1908 "
                       "jadier=1/4 strazca=ano cpu_pct=12 dekodovanych=2236 zobrazenych=2236 vynechanych=18 "
                       "bez_snimky=5000 chladne=1/3"),
    r("19:06:00", TV + "FILM_ZVUK zariadenie=pcmC0D0p nastavenie=32_bitov ramcov=100000 podteceni=0 "
                       "oneskorenie_ms=1000 ramcov_spolu=200000 pauza_zariadenia=ano pauz_zariadenim=1 "
                       "pauz_programom=0 chyb_pauzy=0 zaseknuti=0 obmedzenych=0 zmiesanie=pred_bankou"),
    r("19:06:00", TV + "FILM_DRZANIE upratanie snimka=kopia"),
    r("19:06:01", TV + vysledok(358.0, 900, 2236, 2236, 18, "61.2-64.0")),
    r("19:06:01", "strážca: chladné prehrávanie – strop 1908 MHz, jadrá 4 (koniec filmu – normál)"),
    # IPTV: obraz I po lehote, reštart strážcom → lehota I vypnutá (H152); ďalšia stanica rovnakého druhu (H141)
    r("19:20:00", TV + "IPTV: stanica 61 (HLS)"),
    r("19:20:01", TV + "FILM_OBRAZOVKA karta_ms=- modeset=nie commit_ms=-"),
    r("19:20:01", TV + FILM_PRUD + " zmiesanie=-"),
    r("19:20:01", "strážca: chladné prehrávanie – strop 1000 MHz, jadrá 2 (začiatok filmu, meson-vdec, úroveň 0/3)"),
    r("19:20:04", TV + "FILM_BRANA dovod=start druh=i cakanie_na_idr_ms=2600 zahodenych=120 vlozene_sady=nie "
                       "restart_dekodera=nie restartov=0 zdroj=prud cakanie_na_udaje_ms=300 kluc_po_ms=2000"),
    r("19:20:08", TV + "FILM_BRANA dovod=bez_obrazu restart_dekodera=ano dekodovanych=8 drzanych=0 v_dekoderi=20 "
                       "stav=?"),
    r("19:20:08", TV + "FILM_BRANA_LEHOTA_I vypnuta dovod=restart"),
    r("19:20:10", TV + "FILM_BRANA dovod=bez_obrazu druh=idr cakanie_na_idr_ms=1500 zahodenych=60 vlozene_sady=nie "
                       "restart_dekodera=ano restartov=1 zdroj=prud cakanie_na_udaje_ms=0 kluc_po_ms=1500"),
    r("19:20:12", TV + SUHRN_BRANY.format(pk=180, ot=2, re=1, i=1, ri=1, ic=2, li="vypnuta")),
    r("19:20:12", TV + vysledok(11.0, 9800, 50, 60, 0, "60.0-60.4")),
    r("19:20:12", TV + "FILM_DRZANIE upratanie snimka=dekoder"),
    r("19:20:12", "strážca: chladné prehrávanie – strop 1908 MHz, jadrá 4 (koniec filmu – normál)"),
    r("19:20:13", TV + "IPTV: prepnutie stanice ďalšia (Hore, ovládač IR / klávesnica) – bez zastavenia prehrávača"),
    r("19:20:13", TV + "IPTV: stanica 62 (HLS)"),
    r("19:20:14", TV + "FILM_OBRAZOVKA karta_ms=- modeset=nie commit_ms=-"),
    r("19:20:14", TV + FILM_PRUD + " zmiesanie=po_banke"),
    r("19:20:14", "strážca: chladné prehrávanie – strop 1000 MHz, jadrá 2 (ďalší film rovnakého druhu po konci "
                  "predošlého, meson-vdec – naučené ostáva, úroveň 0/3, dno 0, rozbeh na 2 jadrách)"),
    r("19:20:30", TV + vysledok(16.0, 1250, 400, 400, 0, "60.4-60.6")),
    r("19:20:30", "strážca: chladné prehrávanie – strop 1908 MHz, jadrá 4 (koniec filmu – normál)"),
    # panika vlákna S3 a nové párovanie (H156) – musí byť jasne vidieť
    r("19:40:00", DOMOV + "TV PANIKA vlákno s3 – sklenik/klic/src/s3.rs:2101"),
    r("19:40:00", TV + "S3: vlákno S3 skončilo po chybe (panika) – ďalšie otvorenie S3 spustí nové"),
    r("19:40:01", DOMOV + "TV S3: vlákno S3 skončilo (panika) – spúšťam nové"),
    r("19:41:00", TV + "S3: server odmietol obnovovací token (refresh_token_reused) – treba nové párovanie"),
    r("19:41:01", TV + "S3: priebeh – chyba (odhlásené – treba nové párovanie)"),
    r("19:45:00", TV + "S3: párovanie schválené"),
    r("19:46:00", DOMOV + "S3: koniec procesu – obnova tokenu po 2 s ešte beží, proces končí (na karte môže ostať "
                          "značka – po štarte nové párovanie)"),
    # druhý šetrič: záloha (naostro odmietnutá) a koniec čiernym obrazom
    r("19:50:00", DOMOV + "SETRIC zaciatok rovina=1920x1080:XR24 skalovanie=nie mbs=415 "
                          "dovod_zaloha=naostro_odmietnuta kreslenie=960x540"),
    r("19:55:00", DOMOV + "SETRIC koniec rovina=cierna mbs=0 setric=1920x1080:XR24 navrat=cierny navrat_ms=3 "
                          "trvanie_min=5 dovod_zaloha=naostro_odmietnuta"),
]

# H160: druhá vzorka – záporné odpovede kľúčových otázok (kópia zlyhala, obnova po spánku > 2 s, návrat šetriča so
# zmenou režimu, titulky vynechané, náhľady odmietnuté 403, OSD nad videom, CEC číslice)
SYNTETICKY_NIE = [
    r("20:00:00", TV + "FILM_OBRAZOVKA karta_ms=- modeset=nie commit_ms=-"),
    r("20:00:00", TV + FILM_S3),
    r("20:00:05", TV + "FILM_ZACIATOK_OBRAZU hlavna=vypnuta roviny=- farba=1/1/1/obm "
                       "vzorky=0:16/90/230/22o,500:16/90/230/22o,1000:16/90/230/22"),
    r("20:01:00", TV + "FILM_SPANOK uspany=ano po_ms=10000 kopia_ms=17 osd=nie hlavna=vypnuta zdroj=subor"),
    r("20:02:00", TV + "FILM_SPANOK prebudenie=posun spal_ms=60000 zdroj=subor"),
    r("20:02:03", TV + "FILM_SPANOK obnova_ms=2600"),
    r("20:02:10", TV + "FILM_POSUN_KOPIA chyba=zlý_rozmer"),
    r("20:02:10", TV + "FILM_POSUN ciel_ms=90000 od_ms=60000 stlaceni=1 snimok_znova=12 kopia_ms=-"),
    r("20:03:00", TV + vysledok(180.0, 1000, 100, 100, 0, "55.0-58.0")),
    r("20:04:00", TV + "S3: titulky ext_9 – priveľa sťahovaní naraz, vynechané"),
    r("20:04:01", TV + "plagáty: S3 – zmenšené zo servera nejdú (HTTP 403 – bez podrobností, jednoznačné) – ďalej len "
                       "originály; 403 – podpis servera kryje aj w [H]; karta si to pamätá 7 dní"),
    r("20:05:00", DOMOV + "SETRIC zaciatok rovina=960x540:RG16 skalovanie=ano mbs=52 dovod_zaloha=- commit_ms=20"),
    r("20:15:00", DOMOV + "SETRIC koniec rovina=1920x1080:XR24 skalovanie=nie mbs=415 setric=960x540:RG16 "
                          "navrat=s_modesetom navrat_ms=410 trvanie_min=10 dovod_zaloha=-"),
    r("20:16:00", "CEC_CISLICA opakovanie cislica=2 od_predosleho_ms=420 od_prveho_ms=420 poradie=1 (bez Released – "
                  "ide ako nové stlačenie)"),
    r("20:16:01", "CEC_CISLICA opakovanie cislica=2 od_predosleho_ms=240 od_prveho_ms=660 poradie=2 (bez Released – "
                  "ide ako nové stlačenie)"),
    r("20:16:02", "CEC_CISLICA opakovanie cislica=2 od_predosleho_ms=250 od_prveho_ms=910 poradie=3 (bez Released – "
                  "ide ako nové stlačenie)"),
]


# H176: riadky KLÍČa z 10. 12. (H171/H176) – rozpis štartu, čistý začiatok stanice, biely pásik hore, strážca
# „zvýšenie nepomohlo“ a FILM_CHLAD osd_vyn/strop_ucinku (tvar podľa `prehravac.rs`, `zaciatok_obrazu.rs`,
# `strazca.rs`) – okno 21:00–22:00
CHLAD_H171 = ("FILM_CHLAD teplota=62.0 sklon=+0.10 ustali=63.0 o10min=62.5 tau_s=840 uroven={u}/3 dno=0 "
              "strop_mhz=1200 jadra=2 regulator=0/23 nudza=nie rozhodnutie={roz} dno_jadier=2 rozbeh_vyn=0 "
              "hladovanie_vyn=0 osd_vyn={osd} strop_ucinku={su} merane_mhz=cpu:1000,vdec:667")
SYNTETICKY_10DEC = [
    # stanica 1: sivé skryté pod snímkou predošlej (čistá), biely pásik v snímke dekodéra
    r("21:00:00", TV + "IPTV: stanica 23 (HLS)"),
    r("21:00:01", TV + FILM_PRUD + " zmiesanie=-"),
    r("21:00:01", "strážca: chladné prehrávanie – strop 1000 MHz, jadrá 2 (začiatok filmu, meson-vdec, úroveň 0/3)"),
    r("21:00:04", TV + "FILM_CISTY_ZACIATOK skrytych=25 ms=2518 dovod=cista citanie_us=1200/23700/26 prva_ms=1500 "
                       "vzorky=84/84/84/0"),
    r("21:00:04", TV + "FILM_START otvorene_ms=850 dekoder_ms=900 zdroj_ms=1400 dekodovana_ms=1500 obraz_ms=2600 "
                       "sive=25"),
    r("21:00:13", TV + "FILM_ZACIATOK_OBRAZU hlavna=vypnuta roviny=- farba=1/1/1/obm "
                       "vzorky=0:120/128/136/1,500:16/60/230/22,1000:16/62/230/22 hore=128,235,235"),
    r("21:00:31", TV + teplo(30, "61.0-62.0", 1400, 1500, 30, 10, jadier="2/4")),
    r("21:00:31", "strážca: chladné prehrávanie – strop 1200 MHz, jadrá 2 (zhoršenie: vynechaných 30, úroveň 1/3)"),
    r("21:01:01", TV + CHLAD_H171.format(u=1, roz="overuje", osd=1, su="-")),
    r("21:01:31", TV + CHLAD_H171.format(u=1, roz="overuje", osd=1, su="-")),
    r("21:02:01", "strážca: chladné prehrávanie – strop 1000 MHz, jadrá 2 (zvýšenie nepomohlo – vynechaných pred 30, "
                  "po 64 za 2 úseky, takt najviac 1000 MHz (strop pred 1000 MHz) – späť na úroveň 0/3, pre "
                  "vynechané snímky v tomto filme už nie vyššie)"),
    r("21:02:01", TV + CHLAD_H171.format(u=0, roz="zvysenie_nepomohlo", osd=2, su=1)),
    r("21:02:30", TV + vysledok(150.0, 2600, 7000, 7100, 100, "61.0-62.5")),
    r("21:02:30", "strážca: chladné prehrávanie – strop 1908 MHz, jadrá 4 (koniec filmu – normál)"),
    # stanica 2: sivé aj po lehote 5 s (ukázané), bez pásika
    r("21:03:00", TV + "IPTV: stanica 24 (HLS)"),
    r("21:03:01", TV + FILM_PRUD + " zmiesanie=-"),
    r("21:03:06", TV + "FILM_CISTY_ZACIATOK skrytych=2 ms=5000 dovod=lehota citanie_us=800/2400/3"),
    r("21:03:06", TV + "FILM_START otvorene_ms=700 dekoder_ms=760 zdroj_ms=- dekodovana_ms=1200 obraz_ms=5000 "
                       "sive=2"),
    r("21:03:15", TV + "FILM_ZACIATOK_OBRAZU hlavna=vypnuta roviny=- farba=1/1/1/obm "
                       "vzorky=0:16/90/230/22,500:16/91/231/22 hore=60,61"),
    r("21:04:00", TV + vysledok(60.0, 5000, 2900, 3000, 0, "60.0-61.0")),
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
        # H195
        self.assertIn("z 600 s na 660 s (skok 60 s), stlačení 11, na kľúč 660480 ms (do 1 s od cieľa)", t)
        self.assertIn("čistý obraz po posune: skrytých sivých 2, otvorené po 1284 ms (cista), vzorky y5/y50/y95/sýtosť "
                      "60/114/114/2,85/114/114/0,16/70/180/9", t)
        self.assertIn("ZASEKNUTIE slučky – časť dekoder_odznova, bez pokroku 3004 ms, stav stoji", t)
        self.assertIn("z 680 s na 690 s (skok 10 s), stlačení 1, kópia snímky 15 ms, na kľúč (čas kľúča neznámy", t)

    def test_zvuk(self):
        t = self.text
        self.assertIn("| 1 | S3 | 100 | 5000 | 2 | 0 | 1 | 512 | 3184 |", t)
        # H408: výber zvuku pri štarte je zvlášť – súhrn zvuku filmu 1 je z konca filmu, film bez zvuku je vymenovaný
        self.assertEqual(self.r.filmy[0].vyber_zvuku["vybrate"], "1")
        self.assertEqual(self.r.filmy[0].zvuk["ramcov"], "100")
        self.assertIsNone(self.r.filmy[-1].zvuk)
        self.assertIn("- výber zvuku pri štarte (H408, `FILM_ZVUK vyber=`): 2 filmov; bez zvuku 1 (film 5: "
                      "vyber=stopa dovod=prve chyba=stopa_DTS:_dekodér_zvuku_DTS_ešte_nie_je)", t)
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
                      "suspended | 666 | 1920x1080:XR24@50=415MBs |", t)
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


class NoveRiadky9dec(unittest.TestCase):
    """H160: riadky KLÍČa z 9. 12. (H145–H156) a kľúčové otázky skúšky – kladné odpovede."""

    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.subor = zapis(cls.tmp.name, SYNTETICKY_9DEC)
        cls.text, cls.r = rs.rozober(str(cls.subor), "02", "18:00", "20:00", "2026-12-09")
        cls.otazky = cls.text[cls.text.index("## Kľúčové otázky skúšky 9. 12."):]

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def test_setric_h145(self):
        t = self.text
        self.assertEqual([d for _, d, _ in self.r.setric], ["zaciatok", "koniec", "zaciatok", "koniec"])
        # trvanie, rovina šetriča, návrat bez modesetu, teplota pred (posledná a rozsah 30 min) a počas
        self.assertIn("| 18:15:00 | 18:44:00 | 29 | 960x540:RG16 (52 MB/s) | - | bez_modesetu | 17 | 57,8 "
                      "(57,4–57,8, 2×) | 55,2–56,1 (2×) |", t)
        self.assertIn("| 19:50:00 | 19:55:00 | 5 | 1920x1080:XR24 (415 MB/s) | naostro_odmietnuta | cierny | 3 "
                      "| – | – |", t)
        self.assertIn("- návrat do Domova: bez_modesetu 1×, cierny 1×", t)
        self.assertIn("- DOMOV_POKOJ podľa obrazu: domov 2× teplota p50 57,4 °C (57,4–57,8), rovina "
                      "1920x1080:XR24@50=415MBs; setric 2× teplota p50 55,2 °C (55,2–56,1), rovina "
                      "960x540:RG16@50=52MBs", t)

    def test_zmiesanie_h146(self):
        self.assertIn("zmiešanie na stereo pred_bankou (H146)", self.text)
        self.assertIn("- zmiešanie na stereo (H146, `zmiesanie=`): - 1× (filmy 2); po_banke 1× (filmy 3); "
                      "pred_bankou 1× (filmy 1), dekod_zvuku_ms za 30 s p50 1100", self.text)
        self.assertEqual(rs.zmiesanie_filmu(self.r.filmy[0]), "pred_bankou")

    def test_nahlady_plagaty_h147(self):
        t = self.text
        self.assertIn("- náhľady S3 18:45:00: šírky 3 (160–780)", t)
        self.assertIn("náhľad S3 ano", t)
        self.assertIn("- služba plagátov 18:45:01: vlákien 3 (jadrá prítomné 4, zapnuté 1)", t)
        self.assertIn("- PLAGATY s poľom nahlad (H147): 1×, nahlad=ano 1×", t)

    def test_brana_h148_h152(self):
        t = self.text
        # čakanie na údaje vs. čisté čakanie na kľúč (spolu − údaje) podľa dôvodu
        self.assertIn("| start | 2 | 2 | 900 / 2600 / 2600 | 300 / 850 / 850 | 50 / 2300 / 2300 | 0 / 2000 | idr 1, "
                      "i 1 | segment 1, prud 1 |", t)
        self.assertIn("| posun | 2 | 2 | 700 / 2400 / 2400 | 600 / 650 / 650 | 50 / 1800 / 1800 | 40 / 1800 | idr 1, "
                      "cra 1 | segment 2 |", t)
        self.assertIn("- posun: z čakania spolu 3100 ms je na údaje 40 %, na kľúč 60 %", t)
        self.assertIn("- posuny FILM_POSUN 2×: s kópiou snímky 2× (kópia p50/p95/max 12 / 16 / 16 ms), "
                      "kopia_ms=- 0×", t)
        self.assertIn("FILM_POSUN_OBRAZ 2× (nová snímka po p50/p95/max 760 / 2450 / 2450 ms); "
                      "FILM_POSUN_KOPIA chyba 0×", t)
        self.assertIn("- FILM_BRANA druh bodu prístupu: idr 3×, cra 1×, i 1× (i = obraz I po 2 s bez IDR – H148)", t)
        self.assertIn("- FILM_BRANA_SUHRN (H152) za 2 filmov: obraz I po lehote 1 (filmy 2), reštartov po I 1, chýb "
                      "po I 0, I čiastočných 2, poistka 0; lehota I vypnutá v 1 filmoch (2)", t)
        self.assertIn("- FILM_BRANA_LEHOTA_I vypnuta: 1× – 19:20:08 film 2 dôvod restart", t)
        self.assertIn("FILM_BRANA_SUHRN: otvorení 3, poistka 0, reštartov 0; obraz I po lehote 0", t)

    def test_tokeny_parovanie_panika_h153_h156(self):
        t = self.text
        # nové párovanie jasne – hneď v súhrne hore, v upozorneniach a v časti S3
        hore = t[:t.index("## 1.")]
        self.assertIn("**POZOR – S3: treba nové párovanie** (2×, prvé 19:41:00: server odmietol obnovovací token "
                      "(refresh_token_reused))", hore)
        self.assertIn("- **S3 – treba nové párovanie: 2×** (dôvod 1×, následky 1×)", t)
        self.assertIn("  - 19:41:01 následok: priebeh", t)
        self.assertIn("- token obnovený: zdroj karta_iny_klient 1×, server 1×; vopred 1×; čakanie na zámok tokenov "
                      "(iný proces) 1×; skúška spojenia – vlákno S3 už bežalo 1×", t)
        self.assertIn("- párovanie schválené: 19:45:00", t)
        self.assertIn("obnova tokenu po 2 s ešte bežala – na karte môže ostať značka", t)
        self.assertIn("  - 19:40:00 PANIKA vlákno s3 – s3.rs:2101", t)
        self.assertIn("- S3 – panika vlákna S3: 2×", t)
        self.assertIn("vlákno S3 skončilo po panike – spúšťam nové", t)
        # dôvody H156 (pád uprostred obnovy ≠ stratená odpoveď ≠ server odmietol)
        r = rs.Rozbor()
        for i, x in enumerate(("S3: pád uprostred obnovy tokenu – značka na karte (nová dvojica sa neuložila) – treba "
                               "nové párovanie",
                               "S3: odpoveď na obnovu tokenu sa stratila alebo je neistá – token sa už nepošle, treba "
                               "nové párovanie",
                               "S3: server odmietol obnovovací token (bez kódu) – treba nové párovanie")):
            r.riadok(f"2026-12-09 10:00:0{i}", x)
        self.assertEqual([d for _, d in r.s3_odhlasenie],
                         ["pád uprostred obnovy tokenu (značka na karte)",
                          "odpoveď na obnovu tokenu sa stratila alebo je neistá",
                          "server odmietol obnovovací token (bez_kódu)"])

    def test_nahodny_vyber_h181_d2(self):
        """H181 d2: riadky Náhodného výberu (H172) – čas návrhov podľa zásobníka, zber na pozadí."""
        r = rs.Rozbor()
        for i, x in enumerate((
            "S3: náhodný výber – druh=vsetko žánrov=0 krajín=0 zvuk=0 titulky=0 počet=10 · kombinácií 1 · zásobník "
            "server · kandidátov 200 (nevidených 200) · návrhov 10 · za 606 ms (strán 1)",
            "S3: náhodný výber – druh=film žánrov=2 krajín=0 zvuk=1 titulky=0 počet=10 · kombinácií 2 · zásobník RAM "
            "· kandidátov 380 (nevidených 370) · návrhov 10 · za 0 ms (strán 3, hotovo) · chyba (sieť)",
            "S3: náhodný výber – zásobník hotový: kandidátov 1000, strán 9, vyradených kombinácií 0 (posledná "
            "strana za 310 ms)",
            "S3: náhodný výber – zber na pozadí: chyba (sieť), odklad 10 s",
            "S3: náhodný výber – zber na pozadí čaká, krabička je teplá",
        )):
            r.riadok(f"2026-12-10 10:00:0{i}", x)
        self.assertEqual([(d, ms) for _, d, ms in r.s3_casy], [
            ("náhodný výber – zásobník server", 606),
            ("náhodný výber – zásobník RAM", 0),
            ("náhodný výber – zásobník hotový (posledná strana na pozadí)", 310),
            ("náhodný výber – zber na pozadí: chyba", None),
            ("náhodný výber – zber na pozadí: teplo", None),
        ])

    def test_titulky_h154(self):
        t = self.text
        self.assertIn("- titulky S3 (H154): 7 riadkov, stôp 3: stiahnuté 2×, už sa sťahujú (bez druhého) 1×, čaká na "
                      "miesto 1×, server neodpovedal – opakuje 1×, miesto voľné – spustené 1×, pre prehrávač 1×", t)
        self.assertIn("  - stiahnuté za p50/p95/max 820 / 1500 / 1500 ms (12–40 kB)", t)
        self.assertIn("  - 18:50:07 server neodpovedal – opakuje (za 8 s)", t)

    def test_strazca_chlad_h133_h139_h141(self):
        t = self.text
        self.assertIn("- strážca – zmeny podľa druhu: koniec – normál 3×, hladovanie siete – druhé jadro 1×, začiatok "
                      "filmu 1×, začiatok filmu – teplá krabička 1×, úsek na dne bez vynechaných – 1 jadro 1×, ďalší "
                      "film rovnakého druhu – rozbeh na 2 jadrách 1×", t)
        self.assertIn("  - ďalší film rovnakého druhu (H141 – naučené ostáva): 1× – 19:20:14 film 3", t)
        self.assertIn("- FILM_CHLAD 2×: rozhodnutia hladovanie_2_jadra 1×, rozbeh 1×; dno jadier 2–2; úsekov s "
                      "vynechanými vysvetlených rozbehom najviac 1 (film 1), hladovaním siete najviac 2 (film 1)", t)
        self.assertIn("rozhodnutie hladovanie_2_jadra, dno jadier 2, úsekov s vynechanými – rozbeh 1, hladovanie 2", t)
        self.assertIn("- FILM_CHLAD rozhodnutia: rozbeh 1×, hladovanie_2_jadra 1×", t)
        self.assertEqual(rs.druh_zmeny_strazcu("ďalší film rovnakého druhu bez konca predošlého, meson-vdec – naučené "
                                               "ostáva, úroveň 0/3, dno 0"), "ďalší film rovnakého druhu")

    def test_spanok_drzanie_h136_h141(self):
        t = self.text
        self.assertIn("uspaný po 60000 ms, kópia - ms, OSD nie, hlavná -, zdroj siet", t)
        self.assertIn("prebudenie pokracuj, spal 95000 ms, zdroj siet", t)
        self.assertIn("upratanie – na rovine ostala snímka: kopia (kópia po spánku dekodéra – H141)", t)

    def test_klucove_otazky_ano(self):
        q = self.otazky
        self.assertTrue(self.text.rstrip().endswith(q.rstrip()), "časť je na konci súhrnu")
        for riadok in (
            "- Posun bez čiernej (kópia snímky)? → **áno** – 2 z 2 posunov s kópiou (p50 12 ms), nová snímka po "
            "p50/max 760/2450 ms, chyba kópie 0×",
            "- Pauza > 60 s → spánok a obnova < 2 s? → **áno** – uspaný 1× (po p50 60000 ms, zdroj siet), obnova "
            "p50/max 1650/1650 ms",
            "- Teplota filmu max? → **66,2 °C** – film 1 (19:00:01, S3); strop 65 °C prekročený v 1 filmoch",
            "- Šetrič bez bliknutia (navrat=bez_modesetu)? → **áno** – bez_modesetu 1× (návrat p50 17 ms), "
            "ta_ista_rovina 0× z 2 koncov",
            "- Náhľady S3 áno? → **áno** – PLAGATY nahlad=ano 1× z 1; server šírky 3 (160–780)",
            "- Token obnovený bez odhlásenia? → **nie** – treba nové párovanie 2× (od 19:41:00: server odmietol "
            "obnovovací token (refresh_token_reused))",
            "- Prepínanie titulkov bez „vynechané“? → **áno** – stiahnuté 2×, už sa sťahujú 1×, čakali na miesto 1×, "
            "chyba/server neodpovedal 1×, vynechané 0×",
            "- Sivý nádych (FILM_ZACIATOK_OBRAZU, H127)? → **nie z krabičky** – obraz z krabičky v poriadku 1×",
            "- CEC číslice – časy opakovaní (p50)? → **nevieme** – CEC_CISLICA v denníku servera nie je",
        ):
            self.assertIn(riadok, q)
        self.assertIn("robí ho televízor; podľa zdroja: S3 – v poriadku 1×", q)
        self.assertEqual(q.count("\n- "), 12)

    def test_sukromie_novych(self):
        t = self.text
        self.assertIsNone(MAC_VZOR.search(t))
        for zakazane in ("emb_", EMB[4:20], "ext_c", "ext_b", "sklenik/", "/src/", "http"):
            self.assertNotIn(zakazane, t)


class KlucoveOtazkyNie(unittest.TestCase):
    """H160: záporné odpovede – kópia pri posune zlyhala, obnova po spánku ≥ 2 s, šetrič so zmenou režimu, titulky
    vynechané, náhľady odmietnuté, OSD nad videom; CEC číslice p50."""

    def test_klucove_otazky_nie(self):
        with tempfile.TemporaryDirectory() as d:
            p = zapis(d, SYNTETICKY_NIE)
            text, _ = rs.rozober(str(p), "02", "20:00", "21:00", "2026-12-09")
        q = text[text.index("## Kľúčové otázky skúšky 9. 12."):]
        for riadok in (
            "- Posun bez čiernej (kópia snímky)? → **nie** – FILM_POSUN_KOPIA chyba 1× (po posune čierna)",
            "- Pauza > 60 s → spánok a obnova < 2 s? → **nie** – uspaný 1× (po p50 10000 ms, zdroj subor), obnova "
            "p50/max 2600/2600 ms – obnova ≥ 2 s 1×",
            "- Teplota filmu max? → **58,0 °C** – film 1 (20:00:00, S3); strop 65 °C neprekročený",
            "- Šetrič bez bliknutia (navrat=bez_modesetu)? → **nie** – návrat s_modesetom 1× z 1",
            "- Náhľady S3 áno? → **nie** – zmenšené zo servera nejdú 1× (HTTP 403 – bez podrobností, jednoznačné)",
            "- Token obnovený bez odhlásenia? → **nevieme** – obnova tokenu v okne nebola",
            "- Prepínanie titulkov bez „vynechané“? → **nie** – vynechané 1×",
            "- Sivý nádych (FILM_ZACIATOK_OBRAZU, H127)? → **áno – rovina OSD** – OSD nad videom pri začiatku 1× z 1",
            "- CEC číslice – časy opakovaní (p50)? → **p50 250 ms** – 3 opakovaní, od predošlého 240–420 ms, s "
            "poradím ≥ 2 (podržanie) 2×",
        ):
            self.assertIn(riadok, q)
        self.assertNotIn("ext_9", text)
        self.assertIn("kópia snímky pri posune zlyhala (zlý_rozmer) – čierna", text)

    def test_bez_novych_riadkov_nevieme(self):
        """Okno bez filmov a bez nových riadkov – každá otázka „nevieme“ (nie chyba)."""
        with tempfile.TemporaryDirectory() as d:
            p = zapis(d, [r("10:00:05", pokoj("domov", "57.0"))])
            text, _ = rs.rozober(str(p), "02", "10:00", "11:00", "2026-12-09")
        q = text[text.index("## Kľúčové otázky skúšky 9. 12."):]
        self.assertEqual(q.count("→ **nevieme**"), 12, q)


class NoveRiadky10dec(unittest.TestCase):
    """H176: riadky KLÍČa z 10. 12. (H171/H176) a kľúčové otázky 10–12."""

    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.subor = zapis(cls.tmp.name, SYNTETICKY_10DEC)
        cls.text, cls.r = rs.rozober(str(cls.subor), "02", "21:00", "22:00", "2026-12-09")
        cls.otazky = cls.text[cls.text.index("## Kľúčové otázky skúšky 9. 12."):]

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def test_start_a_cisty_zaciatok(self):
        t = self.text
        self.assertEqual(len(self.r.film_start), 2)
        self.assertEqual(len(self.r.cisty_zaciatok), 2)
        self.assertIn("- FILM_START 2× (p50/max ms od začiatku): otvorené 700/850, dekodér 760/900, zmena zdroja "
                      "1400/1400, prvá dekódovaná 1200/1500, prvý obraz 2600/5000; sivé skryté spolu 27 (najviac 25)",
                      t)
        self.assertIn("- FILM_CISTY_ZACIATOK 2×: dôvod cista 1×, lehota 1×; skrytých sivých spolu 27 (najviac 25); "
                      "skrývanie p50/max 2518/5000 ms; čítanie dmabuf najviac 1200 µs, priemer 900 µs (29 čítaní); "
                      "prvá snímka p50/max 1500/1500 ms, čistý obraz o p50/max 1018/1018 ms neskôr", t)
        self.assertIn("  - lehota (sivé ukázané po 5 s od začiatku stanice): 1× – 21:03:06 film 2", t)

    def test_hore_pasik(self):
        t = self.text
        self.assertIn("| 128,235,235 (pásik 2/3) |", t)
        self.assertIn("| 60,61 |", t)
        vz = rs.vzorky_obrazu("0:16/60/230/22,500:chyba(x),1000:16/200/235/30")
        self.assertEqual(rs.pasik_hore(vz, "235,-,235"), (1, 2, "235,-,235"))
        self.assertIsNone(rs.pasik_hore(vz, None))

    def test_strazca_nepomohlo_a_chlad(self):
        t = self.text
        self.assertEqual(rs.druh_zmeny_strazcu("zvýšenie nepomohlo – vynechaných pred 30, po 64 za 2 úseky"),
                         "zvýšenie nepomohlo – späť (H171)")
        self.assertEqual(len(self.r.nepomohlo), 1)
        self.assertIn("- zvýšenie nepomohlo (H171/H176 – úroveň späť): 1× – 21:02:01 film 1: zvýšenie nepomohlo – "
                      "vynechaných pred 30, po 64 za 2 úseky, takt najviac 1000 MHz (strop pred 1000 …", t)
        self.assertIn("- FILM_CHLAD 3×: rozhodnutia overuje 2×, zvysenie_nepomohlo 1×", t)
        self.assertIn("úsekov s vynechanými vysvetlených kolom OSD najviac 2 (film 1); strop účinku (zvýšenie "
                      "nepomohlo) film 1 úroveň 1", t)
        self.assertIn("rozhodnutie zvysenie_nepomohlo, dno jadier 2, úsekov s vynechanými – rozbeh 0, hladovanie 0, "
                      "OSD 2, strop účinku 1", t)

    def test_klucove_otazky_10_az_12(self):
        q = self.otazky
        for riadok in (
            "- Prepnutie stanice bez sivej/kockatej snímky (H171 čistý začiatok)? → **nie – lehota** – sivé ukázané "
            "po lehote 5 s 1× z 2 (21:03:06 film 2); skrytých sivých spolu 27; prvý obraz p50/max 2600/5000 ms "
            "(FILM_START 2×)",
            "- Biely pásik hore v snímke dekodéra (hore=, H171)? → **áno – dekodér** – pásik v aspoň polovici vzoriek "
            "1× z 2 (21:00:13 film 1 2/3)",
            "- Strážca – zbytočné zvýšenie vrátené (H171/H176)? → **áno** – zvýšenie nepomohlo 1× (úroveň späť): "
            "21:02:01 film 1; zhoršení spolu 1",
        ):
            self.assertIn(riadok, q)
        self.assertEqual(q.count("\n- "), 12)

    def test_klucove_otazky_cista_a_bez_pasika(self):
        riadky = [x for x in SYNTETICKY_10DEC if "21:03" not in x and "21:04" not in x and "hore=128" not in x]
        riadky.append(r("21:00:13", TV + "FILM_ZACIATOK_OBRAZU hlavna=vypnuta roviny=- farba=1/1/1/obm "
                                         "vzorky=0:16/90/230/22,500:16/91/231/22 hore=60,61"))
        with tempfile.TemporaryDirectory() as d:
            p = zapis(d, riadky)
            text, _ = rs.rozober(str(p), "02", "21:00", "22:00", "2026-12-09")
        q = text[text.index("## Kľúčové otázky skúšky 9. 12."):]
        self.assertIn("- Prepnutie stanice bez sivej/kockatej snímky (H171 čistý začiatok)? → **áno** – 1 začiatkov, "
                      "sivé snímky dekodéra skryté spolu 25, lehota 0×; prvý obraz p50/max 2600/2600 ms", q)
        self.assertIn("- Biely pásik hore v snímke dekodéra (hore=, H171)? → **nie v snímke** – 1 začiatkov bez "
                      "pásika v snímke dekodéra", q)

    def test_sukromie_10dec(self):
        self.assertIsNone(MAC_VZOR.search(self.text))
        for zakazane in ("http", "sklenik/", "/src/"):
            self.assertNotIn(zakazane, self.text)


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
            vzorka = SYNTETICKY + SYNTETICKY_9DEC  # H160: aj riadky z 9. 12.
            ine = [x.replace("02 X96 Max Plus", f"0{k} Krabička") for k in range(3, 9) for x in vzorka]
            blok = "\n".join(vzorka + ine) + "\n"
            with open(p, "w", encoding="utf-8") as f:
                for _ in range(40_000_000 // len(blok.encode()) + 1):
                    f.write(blok)
            self.assertGreater(p.stat().st_size, 40_000_000)
            t0 = time.monotonic()
            text, rr = rs.rozober(str(p), "02", "10:00", "11:00", "2026-12-09")
            trvanie = time.monotonic() - t0
            self.assertLess(trvanie, 8.0, f"{trvanie:.1f} s")
            self.assertGreater(len(rr.filmy), 500)
            self.assertIsNone(MAC_VZOR.search(text))
            # H160: okno s novými riadkami (šetrič, tokeny, titulky, brána) – rovnako rýchlo
            t0 = time.monotonic()
            text, rr = rs.rozober(str(p), "02", "18:00", "20:00", "2026-12-09")
            trvanie = time.monotonic() - t0
            self.assertLess(trvanie, 8.0, f"{trvanie:.1f} s")
            self.assertGreater(len(rr.setric), 500)
            self.assertIsNone(MAC_VZOR.search(text))
            self.assertNotIn("emb_", text)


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
        # „zvuk sa pripojil po 2,7–5,3 s“ v sérii po zmene jazyka (filmová stanica)
        self.assertEqual(max(prip), 5280)
        self.assertIn("séria 21:28:46–21:30:50 (film 30): 23× zvuk nejde", self.text)

    def test_siet_a_s3(self):
        self.assertIn("S3: sieť nedostupná 10×", self.text)
        self.assertIn("otvorenie z pamäte: 2×, p50/p95/max 16 / 293 / 293 ms", self.text)
        self.assertIn("S3 token: 4× (platil ešte: 0 s, 0 s, 28 s, 0 s)", self.text)

    def test_klucove_otazky_8dec(self):
        """H160 na skutočnom denníku (verzia 32dfcba – pred H136, H145, H147, H148): dlhé pauzy bez spánku, teplota nad
        stropom, náhľady HTTP 422 (fakt 7./8. 12.), riadky TV TV (logá staníc) sa už rozoberú."""
        q = self.text[self.text.index("## Kľúčové otázky skúšky 9. 12."):]
        self.assertIn("- Pauza > 60 s → spánok a obnova < 2 s? → **nie** – pauza > 60 s 2× (S3_PRIEBEH, najdlhšia "
                      "243 s), FILM_SPANOK žiadny", q)
        self.assertIn("- Teplota filmu max? → **70,3 °C**", q)
        self.assertIn("- Posun bez čiernej (kópia snímky)? → **nevieme** – 8 posunov bez poľa kopia_ms (verzia pred "
                      "H148)", q)
        # dva riadky rozhodnutia o náhľadoch (HTTP 422), nie súhrn dávky `…; zmenšené zo servera nejdú 3 (…)`
        self.assertIn("- Náhľady S3 áno? → **nie** – zmenšené zo servera nejdú 2× (HTTP 422", q)
        self.assertIn("- Šetrič bez bliknutia (navrat=bez_modesetu)? → **nevieme**", q)
        self.assertIn("- Token obnovený bez odhlásenia? → **áno** – riadok zdroj= nie je (verzia pred H153); vopred "
                      "4×", q)
        self.assertIn("- dĺžka pauz S3 (S3_PRIEBEH pause → ďalšia udalosť): 10×", self.text)
        self.assertIn("- logá staníc: dávok 6, zo siete 80", self.text)
        self.assertIn("| posun | 7 | 0 | 181 / 8258 / 8258 |", self.text)


if __name__ == "__main__":
    unittest.main(verbosity=2)
