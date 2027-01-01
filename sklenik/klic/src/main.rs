//! # KLÍČ – prvý program systému SKLENÍK
//!
//! Beží ako PID 1 na Raspberry Pi: pripojí systémové súborové systémy, zistí model, spíše periférie a zapne
//! sieť, spustí tepelného strážcu, ukáže stav na obrazovke a sériovej linke a stará sa o procesy. Celý systém beží z pamäte,
//! karta sa po štarte takmer nepoužíva – len samomeranie (R122) na ňu štyrikrát zapíše výsledky skúšky.
//! Na iných systémoch KLÍČ nič nerobí.

#![deny(unsafe_code)]

// na iných systémoch sa strážca len skúša (simuláciou), riadi ho až Linux; H86: chladné prehrávanie číta riadky
// prehrávača, ktorý je len na 64-bitových doskách
#[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
mod strazca;

// stavová obrazovka (rozloženie a formát bodov) – skúša sa na každom systéme
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod obrazovka;

// súpis periférií číta len súbory jadra – skúša sa na každom systéme na vymyslenom strome /sys
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod periferie;

// strážca pravdy – test jadier so známym výsledkom (R100)
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod test_jadier;

// skúška pamäte RAM pri štarte (R120)
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod test_pamate;

// samomeranie (R122) – mená súborov, poradie, krivka teploty, identifikácia; skúša sa na každom systéme
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod samomeranie;

// správca chladu TV krabičiek (R158–R161) – obraz, USB, sieť, tepelný pokus; skúša sa na každom systéme
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod chlad;
// H284 (A, 16. 12. 2026): nočný tepelný pokus (návrh H281) – fázy podľa času dňa, bezpečnosť, výsledok B − A; čistá
// logika sa skúša na každom systéme, zásahy do hardvéru (len pevný zoznam, vždy s návratom) len na Linuxe
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod nocny_pokus;
#[cfg(target_os = "linux")]
mod nocny_zasah;
// H260 (A, 13. 12. 2026): takt obvodu obrazu VPU aj pri zapnutom obraze podľa stavu rovín (Domov 333, šetrič 500 MHz)
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod takt_obrazu;

// merač pamäte a budení (R162, R163)
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod pamat;
// R167, R178: hlboký spánok jadier a nepoužité radiče kariet cez /sys
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod radice;

// skúšobné video s presne známym obrazom (R165) – vlastný generátor tokov H.264 a HEVC
#[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
mod video;

// vlastný ovládač obrazovky cez DRM/KMS (R158 – chladný obraz)
// strážca linky HDMI – stav televízora cez SCDC, oprava zaseknutia, reštart linky (R185)
#[cfg(target_os = "linux")]
mod hdmi;
// vlastný ovládač CEC – televízor a krabička sa dohovoria cez HDMI (R181)
#[cfg(target_os = "linux")]
mod cec;
// H73: tlačidlá hlasitosti – CEC na TV (AV prijímač), náhrada softvérom v prehrávači
#[cfg(target_os = "linux")]
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
mod hlasitost;
#[cfg(target_os = "linux")]
mod kms;
#[cfg(target_os = "linux")]
mod linux;
// H302 (A, 17. 12. 2026): posledná šanca – panika vlákna procesu 1 do denníka jadra a záznamníka pádov
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod posledna_sanca;
// vlastný klient dekodéra videa V4L2 (R165) – rozloženie štruktúr pre 64-bitové jadro
#[cfg(target_os = "linux")]
mod sys;
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod v4l2;
#[cfg(target_os = "linux")]
mod zaznam;

// R215: čítanie a zápis kariet a USB kľúčov mimo hlavnej slučky – zaseknuté úložisko nezastaví strážny časovač
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod uloziska;

// R223: meranie vlastného dekodéra HEVC na zariadení (rozhranie R4)
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod hevc_meranie;
// H319 (posudok H314 K1): hardvérový HEVC na skutočných tokoch x265 – čakaný obraz z vlastného softvérového dekodéra
// (len kde je softvérový dekodér HEVC – 64-bitový Linux, ako prehravac_sw)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod hevc_skutocne;
// A18: skúšobné médiá na 2. oddiele karty (mimo balíka aktualizácie) – hľadanie pre merania a sťahovanie od zberača
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod media;
mod media_meranie;
// H81 (A, 8. 12. 2026): meranie počas prehrávania filmu – takt jadier, zásah strážcu, čas procesora (`FILM_TEPLO`);
// H86: používa ho len prehrávač (64-bitové dosky) – na 32-bitových sa len skúša
#[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
mod meranie_filmu;
// H67 (A, 7. 12. 2026): Domov hneď po zapnutí, meranie (rýchla skúška) až pri nečinnosti – stavový automat a príznak
// prerušenia skúšok na pozadí (skúša sa na každom systéme s falošnými hodinami)
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod odklad_merania;
// H373 (A, 22. 12. 2026): obrazovka štartu (logo ORCHIDEA a text) namiesto čiernej obrazovky a obrazovky merania,
// riadky START_FAZA od jadra po Domov
#[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
mod start_obraz;
// H187 (A, 10. 12. 2026): spúšťací USB kľúč – hlásenie jeho problémov zberaču aj z RAM (O1), neuspávať ho (O2), meranie
// jeho rýchlosti raz za verziu (O3); čisté funkcie so skúškami na vzorových riadkoch jadra
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod usb_kluc;
// H318 (A, 18. 12. 2026): klon karty priamo v krabičke – výber cieľa (len nový disk USB, nikdy eMMC ani spúšťací),
// šetrné overenie, kópia oddielov s kontrolným súčtom, automat otázok pre Domov; čistá logika sa skúša všade
#[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
mod klon;
// H318: otázka na obrazovke TV a odpoveď ovládačom (KLÍČ ↔ Domov) s bránou človeka (Hýfa nič nepotvrdí)
#[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
mod otazka;
// H376, H382: vypnutie krabičky pre rodinu – tlačidlo napájania (jedna ponuka: Vypnúť = pohotovosť, Reštartovať,
// Vypnúť obraz, Späť) a Nastavenia → Vypnúť krabičku; čistý automat sa skúša všade, bezpečný reštart je
// v `aktualizacia::restart_pouzivatelom`
#[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
mod vypnutie;
// fronta C bod 7: časovač vypnutia u správcu systému (Domov pošle voľbu z Nastavení; pohotovosť ako po Vypnúť)
#[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
mod casovac_vypnutia;
// R226: zvuk cez HDMI – vlastný zápis do ALSA, skúšobný tón pri štarte
// R247: záznamy merania pre zberač meraní (LOVEC ZBERAČ) v miestnej sieti
#[cfg(target_os = "linux")]
mod zber;
// H275 (A, 15. 12. 2026): strážca siete – zaseknutá sieť (zberač aj Domov bez siete, KLÍČ žije) sa pozná, opraví
// rozhraním dole a hore a až potom riadený reštart s dôkazom v záznamníku pádov; čistý automat sa skúša všade
/// H309: HDR10 / HLG do televízora podľa EDID (DRM InfoFrame), inak obraz ako SDR – len prehrávač (64-bitový Linux).
#[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
mod hdr_vystup;
/// H287: plánovanie práce podľa tepla (predchladenie) – po filme a pri detaile filmu čaká práca Domova na pozadí.
/// Automat a denník v správcovi systému (všade), brány práce v Domove (len 64-bitový Linux).
#[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
mod predchladenie;
/// H303: gigabit len keď ho film potrebuje (4K) – rozhodnutie pred štartom, poistka počas filmu, súbor v RAM.
#[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
mod siet_4k;
/// H285: úsporný režim Ethernetu (EEE) – zistenie, skrátenie časovača LPI, meranie siete počas filmu.
// H359: automatická voľba sieťového popisu hardvéru X96 (gbit / 100 Mb/s) – čisté časti všade, zápis na Linuxe 64
#[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
mod siet_popis_x96;
// H355: oznam „krabička nemá pripojenie k sieti“ v režime používateľa (Domov len na 64-bitových doskách)
#[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
mod siet_bez_spojenia;
/// H347: pevná linka – rýchlosť dohodnutá raz pri pripojení (plná ponuka čipu alebo `siet_rychlost=100`), EEE vypnuté.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod siet_pevna;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod siet_teplo;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod strazca_siete;
// H343 (A, 21. 12. 2026): strážca života – tep procesu TV, podmienené kŕmenie strážneho časovača, dôvod predošlého
// štartu zberaču
#[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
mod strazca_zivota;
/// H325: tepelná brzda filmu 4K počas prehrávania – číta riadky prehrávača (`FILM_4K`, `FILM_TEPLO`), nad prahom film
/// zastaví a detail ponúkne verziu FHD. Čistá logika (skúša sa všade), používa ju Domov na 64-bitovom Linuxe.
#[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
mod teplo_4k;
// R264: aktualizácia systému v pamäti po sieti (štartér, skúška, návrat)
#[cfg(target_os = "linux")]
mod aktualizacia;
// H350: obraz u používateľa – aktualizácie z podpísaného kanála GitHubu (bez zberača), reštart len keď sa nepozerá
#[cfg(target_os = "linux")]
mod aktualizacia_pouzivatel;
// H470: tichý reštart do novej verzie v pohotovosti (značka v súbore „pred“, štart bez zapnutia televízora)
#[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
mod tichy_start;
// H357: čierna skrinka – trvalý zber chýb na kľúči v režime používateľa (2. oddiel, nič neodosiela)
#[cfg(target_os = "linux")]
mod cierna_skrinka;
// H360: šifrované hlásenia chýb a podrobné meranie z krabičky u používateľa k vlastníkovi (relé ntfy.sh, len so
// súhlasom `hlasenia_von=ano`), nastavenia na diaľku z podpísaného kanála H350
#[cfg(target_os = "linux")]
mod hlasenia_von;
// H33: zavádzacie súbory RPi po sieti (jadro, initramfs, DTB) – skúšobný štart firmvéru (tryboot) a návrat;
// čisté časti (porovnanie, zápis sady, potvrdenie) sa skúšajú na každom systéme na falošnej karte
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod zavadzanie;
// H262: jadro Amlogic (X96 Max Plus, ODROID-C4) po sieti s poistkou – sada A/B na 2. oddiele, počítadlo štartov
// a strážny časovač v našom U-Boote (amlogic/jadro.scr); čisté časti sa skúšajú na falošnej karte
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod jadro_amlogic;
// R268 (A9): internet – adresa z routera (DHCP), preklad mien (DNS), čas zo siete (SNTP)
#[cfg(target_os = "linux")]
mod internet;
#[cfg(target_os = "linux")]
mod server_zberaca;
// R271: druhý oddiel karty servera zberača pre merania
#[cfg(target_os = "linux")]
// H322: otázka opravy na TV len pri Domove (64 bitov)
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
mod kontrola_karty;
#[cfg(target_os = "linux")]
mod oddiel_merani;
// A17: staré merania z 1. oddielu karty na 2. oddiel (miesto pre aktualizácie R264)
#[cfg(target_os = "linux")]
mod archiv_merani;
// R277: dohľad servera zberača – námaha činností raz za minútu
#[cfg(target_os = "linux")]
mod dohlad_servera;
#[cfg(target_os = "linux")]
mod zvuk;
// R230: cesta zvuku na kartách ASoC s prepínačmi (Amlogic)
#[cfg(target_os = "linux")]
mod zvuk_cesta;
// vlastný klient schránky firmvéru Raspberry Pi – takty, napätia, škrtenie VideoCore (R193)
#[cfg(target_os = "linux")]
mod vcio;
// R198: chladný pokoj – nižšie napätie čipu RPi 2/3 len v pokoji, s poistkou
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod pokoj;
// H137: Domov v pokoji – riadok DOMOV_POKOJ (teplota, takt, jadrá, prebudenia, roviny) raz za 60 s; aj 32-bit
// (správca systému ho skladá bez ohľadu na dosku, Domov je len na 64-bitových)
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod domov_pokoj;
// H281 (A, 16. 12. 2026): prehľad úsporných stavov čipu S905X3 pri štarte (len čítanie) – riadok CHLAD_CIP
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod prehlad_cipu;
// H242 (A, 12. 12. 2026): minútová história teploty a vyťaženia pre obrazovku Stav krabičky – plní ju krok strážcu
// (proces 1), Domov ju číta z `/run` len pri otvorenej obrazovke
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod historia_stavu;
// vlákno F (F3, R400–R408): spúšťač hybridného obrazu – cudzia aplikácia v Debiane 13 bez zmeny správcu systému
#[cfg(target_os = "linux")]
mod hybrid;
// H37 (A): dlaždica aplikácie hybridu na Domove – meno a ikona z balíka na karte (vyrovnávacia pamäť `HYBRID/aplikacia`)
#[cfg(target_os = "linux")]
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
mod aplikacia_hybridu;
// H30: modul grafického procesora V3D (RPi 4, 400, 5) – nahratý len počas hybridu, potom uvoľnený
#[cfg(target_os = "linux")]
mod moduly_jadra;
/// S3-6 (vlákno F): strana KLÍČA pre klient servera S3 – úložisko na karte (R429); len 64-bitový Linux (`sys`, práva
/// súborov, profil podľa dekodéra `sklenik_v4l2`, ktorý je len 64-bitový – ako prehrávač A6)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod s3;
// H99: knižnica S3 a Moje zoznamy z pamäte (RAM procesu TV a `ORCHIDEA/PAMAT/S3/`)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod s3_kniznica;
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod s3_pamat;
// H460: strážca požiadaviek na server S3 (strop /items, odstup po 429/503)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod s3_strazca;
// H462: denný súhrn požiadaviek na server S3 (`S3_POZIADAVKY_DEN`, počty v /run a na karte)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod s3_poziadavky_den;
// H117: detail S3 hneď po OK – pamäť detailov a súhrnov, detail vopred, plagát z RAM
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod s3_detail;
// H172: Náhodný výber S3 – pamäť videných návrhov, zásobník kandidátov
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod s3_nahodny;
// H206: tematické zoznamy S3 – pravidlá zo zberača (`_domov`), voľby na karte, blok v ľavom menu
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod s3_tematicke;
// H212 (A, 11. 12. 2026): verejné tematické zoznamy – výťah z krabičky vlastníka (TMDB, IMDb) pre zberač
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod s3_verejne;
// H214 (A, 11. 12. 2026): verejné tematické zoznamy v ľavom menu S3 – párovanie s knižnicou tejto krabičky
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod s3_parovanie;
// H217 (A, 11. 12. 2026): krajina pôvodu titulov S3 zo zberača (čísla IMDb a TMDB) – filter Krajina (H207)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod s3_krajiny;
// H431 K0 (B, 25. 12. 2026): sonda sťahovania z Kinovne – len mená polí a čísla, nič nesťahuje
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod s3_sonda_k0;
// H385 (D, 23. 12. 2026): krajiny pôvodu titulov z Wikidata (CC0) zabudované v systéme – aj bez zberača
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod krajiny_wikidata;
// I4 (vlákno F): IPTV v procese `klic --tv` – zdroje a stav na karte, vlákno klienta `lyra-iptv`
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod iptv;
// H452: menovka zdroja IPTV na obrazovku TV bez adresy servera
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod iptv_menovka;
// H464: jednorazová sonda archívu IPTV (`iptv_sonda=ano` alebo IPTV_VZORKY.TXT) – len čísla a štruktúra
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod iptv_sonda;
// D-DOPLNKY (A, 5. 12. 2026): doplnky médií (verejný protokol, manifest.json) – zbierka na karte (`DOPLNKY/`, dva
// sloty ako S3), klient cez sieť KLÍČA a skúška `klic --doplnky …`; obrazovky urobí C
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod doplnky;
// H31 (A, 6. 12. 2026): doplnky LÝRY v procese `klic --tv` – obrazovky C (správa, prehľad, prúdy), vlákno doplnkov
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod doplnky_tv;
// H57 (A, 7. 12. 2026): pás ľavého menu (S3, doplnky) na uloženom obsahu s podložkami v pamäti
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod pas_menu;
// H42 (A, 6. 12. 2026): spoločná rýchla služba plagátov pre S3, IPTV VOD a doplnky (priorita viditeľných, súbežne,
// dekódovanie na veľkosť karty, pamäť RAM a `PLAGATY/` na karte)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod plagaty;
// H60 (A, 7. 12. 2026): register titulov na 2. oddiele karty (`ORCHIDEA/REGISTER/`) – jeden záznam na film a seriál
// (TMDB, IMDb, id v S3 a v službe sledovania), zdieľaný S3, Mojimi zoznamami, IPTV a doplnkami
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod register_titulov;
// H60 (A, 7. 12. 2026): spoločné tempo požiadaviek na služby s informáciami (služba sledovania 2/s, obrázky TMDB
// 8/s, odstup po 429/503 pre celý proces)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod tempo;
// A8: diaľkový ovládač – tlačidlá CEC a IR (kódy KEY_*) pre Domov a prehrávač
#[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
mod ovladac;
// H497: ovládanie krabičky – stlačenia z prijímača IR a CEC, výkon a budík pri stlačení, súhrn OVLADANIE
#[cfg(target_os = "linux")]
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
mod ovladanie;
// A6: prehrávač filmu – obraz na KMS bez kopírovania (dmabuf z dekodéra V4L2), samostatný proces `klic --prehraj`
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod prehravac;
// H351: úseky plynulosti filmu (každých 10 s) – porovnanie 23,976 Hz a 60 Hz
#[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
mod plynulost;
// D (S3-2): režim `klic --prehraj --s3` – film zo servera médií S3, úloha len zo štandardného vstupu
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod prehravac_s3;
// H50 (A, 7. 12. 2026): softvérový dekodér HEVC v prehrávači filmu (vlákno B) – dosky bez hardvérového HEVC
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod prehravac_sw;
// D (I2): režim `klic --prehraj --prud` – živá stanica IPTV, úloha len zo štandardného vstupu, prepnutie stanice
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod prehravac_prud;
// H74 (A, 7. 12. 2026): brána pred hardvérovým dekodérom (štart, posun, nespojitosť až od bodu prístupu so sadami
// parametrov) a strážca obrazu (3 s bez snímky → reštart dekodéra)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod brana_dekodera;
// H127 (A, 9. 12. 2026): „sivý nádych“ na začiatku filmu a stanice – vzorky prvých snímok a stav rovín do denníka
// (`FILM_ZACIATOK_OBRAZU`)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod zaciatok_obrazu;
// H136 (A, 9. 12. 2026): chladná pauza – ticho slučky prehrávača (budík príkazov namiesto obnovenia displeja) a spánok
// dekodéra meson-vdec (STREAMOFF → vypnuté napájanie a takt obvodu), posledná snímka ako kópia na rovine videa
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod spanok_dekodera;
// H260 (A, 13. 12. 2026): chladný dekodér – takt VDEC_1 podľa filmu (zapnutie H136) s ochranou a pamäťou zlyhaní,
// VPU na plný takt pred filmom
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod takt_dekodera;
// H310 (A, 17. 12. 2026): rozbor toku v prehrávači – hlavičky H.264 (rezy, odblokovanie), snímková frekvencia z časov
// paketov a hlásenia meson-vdec z jadra (pruhy a kocky filmu H.264 na 02)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod rozbor_toku;
// H323 (A, 18. 12. 2026): snímková frekvencia z časov prvých paketov ešte pred voľbou režimu TV (film 25 snímok/s,
// ktorý kontajner hlási ako 24 – trhanie a falošný poplach ochrany taktu VDEC_1)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod fps_paketov;
// H323: „rebrík“ jednosnímkových tokov H.264 v samomeraní – pri ktorom nástroji dekodéra a v ktorých riadkoch
// makrobloku vzniká chyba hardvéru (pruhy na 02)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod rebrik_h264;
// H323: kalibrácia taktu dekodéra VDEC_1 samomeraním (snímky/s pri 250 až 666 MHz) – zatiaľ len meranie
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod kalibracia_vdec1;
// H322 (A, 18. 12. 2026): „H.264 vydanie 2005“ – rozsah dekodéra v prehrávači (SEI preč, tok mimo rozsahu → iná verzia)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod rozsah_h264;
// H331 (A, 19. 12. 2026): obchádzky chýb hardvérového dekodéra H.264 na SM1 v toku – rozbehová snímka pred prvým IDR
// (zlý prvý obraz po spustení dekodéra) a prepis disable_deblocking_filter_idc 1/2 → 0 (pruhy)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod obchadzka_h264;
// H74: pretáčanie klávesmi – stlačenia sa zbierajú, posun raz po krátkom pokoji
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod pretacanie;
// B 25. 12. 2026: súhrn posunov za film (FILM_POSUN_SUHRN – aj do čiernej skrinky)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod suhrn_posunov;
// H195 (A, 10. 12. 2026): strážny časovač slučky prehrávača – kolo, ktoré stojí 3 s, do denníka; po 8 s koniec
// prehrávača (zaseknutie po posune 10. 12. 17:39 na 02)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod strazca_slucky;
// A8: domovská obrazovka TV (Domov) s ovládačom – samostatný proces `klic --tv`
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod tv_obrazovka;
// H27 / H458: meranie odozvy ovládača a pomalý kláves v hľadaní (`HLADANIE_KLAVES_POMALY`)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod odozva_klavesov;
// H497: pokračovanie filmu po pauze – koľko sa film vráti, meranie obrazu a zvuku od stlačenia
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod pokracovanie;
// H301 (A, 17. 12. 2026), H308: AI agent v krabičke Hýfa (z robota používateľa H301) – samostatný proces `hyfa`
// (`argv[0]` = `hyfa`, len `hyfa=ano` / `robot=ano`), klávesy cez Domov ako ovládač TV (CEC), riadky `HYFA …`
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod hyfa;
// H462: robot „typický deň“ – meranie požiadaviek na server S3 (`robot_meranie=ano`), časť Hýfy
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod robot_meranie;
// H317 (A, 18. 12. 2026): servis Hýfy – tepelná rezerva a odomykanie zdrojov so štítom (najprv v tieni)
#[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
mod hyfa_teplo;
// H317: denný súhrn zdravia (`HYFA zdravie`), servis aktualizácií, diagnostika karty a USB kľúča (`HYFA ulozisko`)
#[cfg(target_os = "linux")]
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
mod diagnostika_uloziska;
#[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
mod hyfa_aktualizacia;
#[cfg(target_os = "linux")]
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
mod hyfa_oprava;
#[cfg(target_os = "linux")]
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
mod hyfa_zaloha;
#[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
mod hyfa_zdravie;
#[cfg_attr(not(all(target_os = "linux", target_pointer_width = "64")), allow(dead_code))]
mod zdravie_verzie;
// H229 (A, 12. 12. 2026): automatický výber cesty zvuku filmu podľa EDID – priechod, LPCM s viac kanálmi, stereo
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod cesta_zvuku;
// H504 (A, 1. 1. 2027): vyrovnanie hlasitosti filmov – voľba, pamäť filmov, poistka tepla
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod vyrovnanie_filmov;
// H274 (A, 15. 12. 2026): pokus – priechod AC-3/E-AC-3 cez I2S do vysielača dw-hdmi (02 X96 Max Plus): varianty
// tvaru slova (B, P, C, U, V) a bitu NLPCM po štartoch filmu
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod pokus_priechodu;
// A14 (4. 12. 2026): počasie na Domove – voľba miesta na karte (`DOMOV/`), vlákno otázok na Open-Meteo (HTTPS)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod pocasie_domova;
// H26 (5. 12. 2026): Nastavenia systému na TV (obrazovka C) – voľby na karte (`DOMOV/nastavenia`), údaje pre
// obrazovku, bezpečná zmena rozlíšenia (potvrdenie do 15 s, inak návrat)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod nastavenia_tv;
// H17 (5. 12. 2026): služba sledovania pozretého – nastavenie od zberača (proces 1), karta `SLEDOVANIE/`, fronta
// hlásení a vlákno odosielania v procese `klic --tv`; rozhranie `pozrete::nahlas` pre hostiteľa prehrávača (F/D)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod pozrete;
// H68 (A, 7. 12. 2026): API tokeny zadané v krabičke bez zberača – stránka v domácej sieti (jednorazový kód, JSON API),
// súbor API-TOKENY.TXT na 1. oddiele karty, ovládač v Nastaveniach; uloženie cez vlákno sledovania
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod api_tokeny;
// H162 (A, 9. 12. 2026): meno a ikona dlaždíc S2 a S3 na Domove zo zberača (`_domov` v priečinku meraní na PC) –
// otázka procesu 1, `/run`, karta `DOMOV/zberac-1|2`, prednosť po poliach
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod domov_zberaca;
// H460: uložená knižnica S3 cez zberač – proces 1 (relé) aj súbory výmeny pre vlákno S3
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod kniznica_zberaca;
// H484: pozadia šetriča Filmy pribalené na kľúči a zo zberača v domácej sieti (120 dní TMDB) – zapojí H483/A
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod pozadia_zo_zberaca;
// H511 (A, 1. 1. 2027): plagáty zo servera zberača v domácej sieti pred internetom a odovzdanie serveru
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod plagaty_doma;
// H430 (D): týždenný zoznam rádií LÝRY zo zberača – otázka procesu 1, prijatý zoznam v /run (krok R6)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod radia_zberaca;
// H76 (A, 7. 12. 2026): nastavenia aplikácií (S3, Domov, IPTV, doplnky, služba sledovania) na 2. oddiele karty
// v `ORCHIDEA/NASTAVENIA/` – prechod zo starých priečinkov (`.presunute`), záložná cesta na 1. oddiele
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod nastavenia_oddiel;
// H489 (A, 30. 12. 2026): oddiel karty na čas práce – vlastný bod pripojenia každého procesu, zvyšky po skončených
// procesoch, zaneprázdnená karta (EBUSY) sa skúsi znova
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod karta_pripojenie;
// H79 (A, 8. 12. 2026): ďalšie nastavenia z telefónu alebo PC (stránka H68, Zapisovač H69, API-TOKENY.TXT) – S3,
// IPTV, počasie, doplnky, poradie jazykov, Wi-Fi
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod nastavenia_krabicky;
// H334b (A, 19. 12. 2026): jednotné nastavenie kariet – chýbajúci `domov=ano` a `hyfa=ano` (zapnutá zberačom) sa
// dopíšu do SKLENIK.TXT (vlastník: „všade jednotne, vo výsledku v SKLENIK.TXT“)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod jednotne_nastavenie;
// H89 (A, 8. 12. 2026): šetrič obrazovky – rodinný album (obrazovka C `orchidea_tv::album`): fotky z karty
// `ORCHIDEA/ALBUM/` na pozadí v chlade, zmenšené na rozmer obrazovky, poradie náhodne bez opakovania
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod setric_album;
// H241 (A, 12. 12. 2026): import súkromného balíka zip do Albumu (`ORCHIDEA/ALBUM/sukromne/`) – nikdy von
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod album_sukromne;
// H429: albumy fotiek, hudby a videí na karte (FOTKY, HUDBA, VIDEA, STIAHNUTE) a prenos z telefónu alebo PC
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod albumy;
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod prenos_z_telefonu;
// H477: Nahlásiť problém – stránka pre mobil v domácej sieti, fotka, uloženie na kľúč a doručenie zberaču vlastníka
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod nahlasenie_z_telefonu;
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod problem_hlasenie;
// H216 (A, 11. 12. 2026): šetrič „Filmy zo servera médií“ – pozadia filmov S3 z pamäte plagátov na karte (bez siete)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod setric_filmy;
// H483 (A, 27. 12. 2026): pozadia šetriča Filmy – pribalené na kľúči a od zberača (ZOZNAM.TXT), vlastný zber z TMDB
// len pri `setric_pozadia_sama=ano` (1 titul / 90 s, 100 / deň); zo servera Kinovne nič; vrecko bez opakovania
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod setric_pozadia_tmdb;
// H240 (A, 12. 12. 2026): šetriče s fotkami z voľných zdrojov (Wikimedia Commons) – sťahovanie v pokoji na kartu,
// balíky zip, import a export na USB
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod setric_fotky_commons;
// H145 (A, 9. 12. 2026): šetrič Domova na menšej rovine (960 × 540 RGB565 zväčšený obvodom obrazu, rozptýlenie 4 × 4)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod setric_rovina;

/// Verzia SKLENÍKA (dátum a odtlačok zostavenia z CI) – na obrazovke, aby bolo vidieť, ktorá karta beží.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const VERZIA: &str = match option_env!("SKLENIK_VERZIA") {
    Some(v) => v,
    None => "vývojová",
};

#[cfg(target_os = "linux")]
fn main() {
    // R268: skúška internetu pre CI a ručné overenie – `klic --internet <rozhranie> [--meno <meno>]…`
    let argumenty: Vec<String> = std::env::args().collect();
    if argumenty.iter().any(|a| a == "--internet") {
        std::process::exit(internet::skuska(&argumenty));
    }
    // H55: všetky procesy KLÍČA (proces 1, Domov, prehrávač, pomocníci) prekladajú mená vlastným prekladačom
    // a delia sa o preklady cez spoločnú pamäť v /run (len nastavenie – nič sa neprekladá vopred)
    internet::zapni_vlastny_preklad();
    // vlákno F (R400, R408): pomocné procesy hybridu (spúšťa ich KLÍČ sám cez /proc/self/exe) a skúška
    // `klic --hybrid …` – len ako prvý argument
    match argumenty.get(1).map(String::as_str) {
        Some("--licencie") => {
            print!(
                "Ikona Kinovna: https://github.com/Kinovna/kinovna-sdk\n\n{}",
                domov_zberaca::LICENCIA_IKONY_KINOVNA
            );
            std::process::exit(0)
        }
        Some("--hybrid-pomocnik") => std::process::exit(hybrid::pomocnik()),
        Some("--hybrid-relacia") => std::process::exit(hybrid::relacia()),
        Some("--hybrid-chroot") if std::process::id() != 1 => {
            std::process::exit(hybrid::chroot_a_spusti(&argumenty))
        }
        Some("--hybrid") if std::process::id() != 1 => std::process::exit(hybrid::skuska(&argumenty)),
        #[cfg(target_pointer_width = "64")]
        Some("--s3-skuska") if std::process::id() != 1 => std::process::exit(s3::skuska(&argumenty)),
        // D-DOPLNKY: skúška doplnkov médií – `klic --doplnky zoznam | pridaj | odober | katalogy | hladaj`
        #[cfg(target_pointer_width = "64")]
        Some("--doplnky") if std::process::id() != 1 => std::process::exit(doplnky::prikaz(&argumenty)),
        // A6: prehrávač filmu (KLÍČ ho spúšťa cez /proc/self/exe; aj ručne `klic --prehraj <súbor> [--sekund N]`)
        #[cfg(target_pointer_width = "64")]
        Some("--prehraj") if std::process::id() != 1 => std::process::exit(prehravac::prikaz(&argumenty)),
        #[cfg(target_pointer_width = "64")]
        Some("--tv") if std::process::id() != 1 => std::process::exit(tv_obrazovka::prikaz()),
        // H301, H308: Hýfa (spúšťa ju KLÍČ pri `hyfa=ano` / `robot=ano`; starý argument `--robot` platí ďalej)
        #[cfg(target_pointer_width = "64")]
        Some("--hyfa" | "--robot") if std::process::id() != 1 => std::process::exit(hyfa::prikaz()),
        _ => {}
    }
    // H308: ten istý binárny súbor spustený pod menom `hyfa` (`argv[0]`) je Hýfa
    #[cfg(target_pointer_width = "64")]
    if std::process::id() != 1
        && argumenty.first().is_some_and(|a| std::path::Path::new(a).file_name().is_some_and(|m| m == "hyfa"))
    {
        std::process::exit(hyfa::prikaz());
    }
    linux::spusti();
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("Správca systému (KLÍČ) je prvý program ORCHIDEA OS a beží len na Linuxe.");
}
