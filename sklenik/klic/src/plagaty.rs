//! **H42 – spoločná rýchla služba plagátov** (vlákno A, 6. 12. 2026) pre obrazovky procesu `klic --tv`: S3 (domov,
//! knižnica, detail), IPTV VOD (mriežka, detail) a doplnky (prehľad katalógov).
//!
//! Vlastník 6. 12. na 02 (X96 Max Plus): plagáty sa načítavali veľmi pomaly, ťažko sa v tom pohybovalo. Meranie
//! na x86 (H42, 2 jadrá, `--release`): originál JPEG 1000 × 1500 → karta 240 bodov `plagat_z_bajtov` **70 ms**
//! (dekódovanie 31 ms bez zmenšenia v DCT – podmienka „2 × cieľ“ – a dva Lanczosy v plávajúcej čiarke), nový
//! overovač `https://` pre každý obrázok IPTV (`Overenie::mozilla`) **46 ms**, celé prekreslenie mriežky po každom
//! plagáte **26 ms** (1080p); všetko po jednom za sebou v jednom vlákne. X96 [H] ≈ 5–8× pomalší.
//!
//! Služba ([`Plagaty`]):
//! - **fronta s prioritou** – relácia pošle **celý zoznam** chýbajúcich plagátov obrazovky (C `potrebne_*` po
//!   `zabudni_ziadosti` – viditeľné karty a najbližší rad, v poradí obrazovky); nový zoznam skupiny nahradí starý:
//!   čo už nie je potrebné, sa zruší (nestiahne), poradie sa zmení podľa posunu. Rozbehnuté sťahovanie dobehne.
//! - **súbežne** [`VLAKIEN`] spojenia; každé vlákno má vlastný sťahovač (overovač `https://` raz za hodinu, nie pre
//!   každý obrázok). **H54:** spojenia sú trvalé (keep-alive, bazén procesu `orchidea_siet::bazen`) – ďalší plagát
//!   z toho istého servera ide po tom istom spojení bez nového TCP a bez novej výmeny TLS; riadok dávky v zázname
//!   hovorí `spojenia nové X, znova Y`. **H56:** a sadu, ktorú servery pri nových spojeniach zvolili, s cestou AES
//!   (`TLS chacha X, aes Y (AES hw|soft)` – AES-GCM na doske bez inštrukcií AES ide softvérom v bitových rezoch).
//! - **dekódovanie priamo na veľkosť karty** ([`dekoduj`]): JPEG zmenšený už v DCT (1/2, 1/4, 1/8 – najmenší, ktorý
//!   je ešte aspoň veľkosti karty), potom jedno **plošné priemerovanie** v lineárnom svetle (celé čísla a tabuľky).
//! - **pamäť** dekódovaných plagátov v RAM (LRU, [`NAJVIAC_RAM`]) a **na karte** (`PLAGATY/` – zmenšené JPEG,
//!   meno = odtlačok adresy bez podpisu, nikdy adresa; [`NAJVIAC_KARTA`], mažú sa najstaršie). Karta sa pripojí
//!   na dávku čítaní alebo zápisov naraz (nie pre každý plagát).
//! - **chladne:** vlákna s nízkou prioritou spia na podmienke – bez žiadosti nič nerobia; zápis na kartu až keď je
//!   fronta prázdna (alebo po 12 plagátoch).
//! - **súkromie:** adresy plagátov ani serverov nikdy do záznamu ani `Debug` – len počty a časy
//!   (`TV plagáty: 24 ks (sieť 10, karta 4, pamäť 10), priemer 180 ms, najdlhšie 400 ms; spojenia nové 3, znova 7`).
//!
//! **H45 – logá staníc IPTV** (druh [`Druh::Logo`], 6. 12. 2026): vlastník má Xtream s 356 stanicami a chce mriežku
//! staníc s logom a rýchly pohyb; logá išli po starom (vo vlákne IPTV po jednom, jeden klient na dávku – a program
//! teraz/ďalej čakal za nimi). Logo (PNG/JPEG/WebP, často malé, často s priehľadnosťou) sa zmestí do obdĺžnika
//! karty alebo riadka (pomer strán, bez orezania, nezväčšuje sa), **alfa ostane** – priemerovanie v lineárnom svetle
//! s premultiplikovanou alfou, výsledok: farba zložená na čiernu a **priehľadnosť v hornom bajte**
//! (`orchidea_tv::s3::na_podklad` ho zloží na podklad obrazovky). Vlastná pamäť RAM ([`NAJVIAC_RAM_LOG`]) a vlastný
//! diel karty ([`NAJVIAC_KARTA_LOG`], PNG s alfou) – logá sa menia zriedka a plagáty ich nevytlačia.
//!
//! **H58 – plagáty rýchlo** (vlákno A, 7. 12. 2026; vlastník: „veľmi dlho načítava postery“). Denník 6. 12.
//! (02 aj 05): `S3: obrázky – zmenšené zo servera nejdú, beriem originály` – server S3 zmenšený obrázok (`?w=`)
//! nedal, a služba (H42) potom pri **každom** plagáte skúšala najprv zmenšený a až potom originál (stovky kB až
//! MB cez TLS). Preto:
//! - **rozpis času** v riadku dávky ([`Rozpis`]): fronta, DNS, TCP, TLS, server (odoslanie → hlavička), prenos
//!   (a priemerné kB), dekódovanie, zmenšenie, karta, doručenie, zápis – priemer a najdlhšie, len čísla;
//! - **prvá adresa skupiny, ktorá nejde** (zmenšený obrázok servera), sa po [`PRAH_PRVEJ`] zlyhaniach po sebe
//!   (a úspechu ďalšej adresy) **preskakuje**; do záznamu raz dôvod – len kód HTTP alebo druh (`HTTP 404`,
//!   `formát WebP`), nikdy adresa;
//! - **TMDB v menšej veľkosti** ([`tmdb_mensia`]): adresa obrázkového servera TMDB (IPTV VOD, doplnky) s veľkosťou
//!   väčšou, ako karta potrebuje (`original`, `w600_and_h900_bestv2` …), sa najprv skúsi v najmenšej štandardnej
//!   veľkosti, ktorá ešte stačí (`w154`, `w185`, `w342`, `w500`, `w780`), potom pôvodná;
//! - **predčítanie** ([`Plagaty::predcitaj`]): susedné rady a ďalšia strana s nižšou prioritou – až keď nie je
//!   žiadny viditeľný, len keď krabička nie je teplá; výsledok len do pamäte (RAM, karta), doručí sa hneď, keď ho
//!   obrazovka zažiada;
//! - **chladne:** súbežných vlákien najviac jadrá − 1 (≤ [`VLAKIEN`]); pri teplote na cieli strážcu len jedno;
//! - doručenie pred zápisom na kartu (kódovanie JPEG pre kartu už nebrzdí obrazovku).
//!
//! **H60 – plagáty „ako formula 1“** (vlákno A, 7. 12. 2026; vlastník: „načo 3× stačí raz … čím menej zbytočných
//! krokov pri získavaní informácií a pri ich premietaní do Orchidei a S3“):
//! - **jeden kľúč titulu** ([`Ziadost::titul`] – [`titul_tmdb`], [`titul_imdb`]): ten istý film z IPTV, Mojich
//!   zoznamov, doplnkov (a S3 cez register titulov) má jeden plagát v RAM aj na karte – stiahne sa raz; obrázok TMDB
//!   bez titulu má kľúč podľa súboru, nie podľa veľkosti v adrese ([`kluc_obrazka`]);
//! - **iná šírka bez siete**: ten istý obrázok už v pamäti (RAM, karta) v inej šírke – širší sa zmenší, o málo užší
//!   (≥ 85 %) sa použije; domov, knižnica, Moje zoznamy a IPTV majú karty rôznej šírky a originál zo servera
//!   (stovky kB) sa kvôli tomu už nesťahuje znova;
//! - **zmenšenie servera, ktoré nejde, sa vie po prvom jednoznačnom zlyhaní** (kód HTTP 4xx okrem 408/429 alebo
//!   formát, ktorý nevieme, a ďalšia adresa šla) – nie po troch; rozhodnutie platí **na karte 7 dní** (`STAV.TXT`),
//!   po novom štarte sa už neskúša; dočasné chyby (sieť, 5xx) ďalej po [`PRAH_PRVEJ`];
//! - **kde:** spoločný priečinok 2. oddielu karty `ORCHIDEA/PAMAT/PLAGATY/` (16 podpriečinkov `0`–`f` – FAT32 má
//!   v jednom priečinku najviac 65 536 položiek), limity v percentách veľkosti oddielu (H63 nižšie; pevné 1 GiB
//!   plagátov, 64 MiB log a aspoň 2 GiB voľných už len ako záloha, kým veľkosť nie je známa); bez 2. oddielu ako
//!   doteraz (`PLAGATY/` na 1. oddiele, 64 + 16 MiB, aspoň 32 MiB voľných). Starý `PLAGATY/` na 1. oddiele sa po
//!   prechode raz zmaže (malý oddiel – na 03 bolo voľných 66 MB);
//! - **mazanie:** najmenej nedávno použité (čas použitia na karte – obnoví sa najviac raz za deň, zápis po dávkach)
//!   a navyše všetko **nepoužité 120 dní**; kontrola pri zápise a **raz za deň pri nečinnosti** (keď je fronta
//!   prázdna – bez časovača a bez vlákna naprázdno); vek sa posudzuje len s časom zo siete;
//! - **nezahlcovať:** obrázkový server TMDB cez spoločné tempo procesu ([`crate::tempo`] – najviac 8/s), server,
//!   ktorý odpovie 429 alebo 503, dostane odstup podľa `Retry-After` (inak 30 s → 10 min) – jeho plagáty sa medzitým
//!   **odložia** (nie zlyhanie: skúsia sa, až ich obrazovka znova zažiada – žiadne opakovanie v slučke); predčítanie
//!   najviac [`NAJVIAC_PREDCITANIA`] kusov s nižšou prioritou.
//!
//! **H63 – limity pamäte na 2. oddiele v percentách podľa veľkosti karty** (vlákno A, 7. 12. 2026; vlastník: karty
//! majú 16–256 GB, limity nech sú v percentách; rozhodnutie o číslach nechal na A) – [`limity_datoveho`]:
//! - plagáty a logá **spolu najviac 5 % veľkosti 2. oddielu**, ale aspoň 256 MiB a najviac 8 GiB; logá z toho
//!   najviac 1/16 (zvyšok plagáty);
//! - na 2. oddiele vždy **aspoň 10 % jeho veľkosti voľných** (najmenej 1 GiB, najviac 8 GiB) – je na ňom aj dátový
//!   obraz hybridu a archív meraní;
//! - nepoužité 120 dní sa maže, pri nedostatku miesta najmenej nedávno použité (ako H60);
//! - veľkosť oddielu (`f_frsize × f_blocks`) príde z **toho istého `statvfs`** ako voľné miesto pri zápise a údržbe
//!   ([`crate::sys::velkost_a_volne`]) – nič navyše; kým nie je známa (prvé čítanie z karty, 32-bitový systém, chyba),
//!   platia pevné limity H60 ako záloha. 16 GB karta: 762 MiB a aspoň 1525 MiB voľných; 128 GB: 6103 MiB a 8 GiB;
//!   256 GB: 8 GiB a 8 GiB;
//! - riadok údržby ukáže limit, ktorý platí: `…, voľné 9536 MiB; limit 762 MiB (5 % z 14,9 GiB), voľné aspoň
//!   1525 MiB (10 %)` (pri hranici `…, najviac 8 GiB` / `…, aspoň 256 MiB`);
//! - 1. oddiel (staršie karty bez 2. oddielu) ako doteraz: 64 + 16 MiB, aspoň 32 MiB voľných;
//! - **štatistika veku zásahov z karty** (vlastník 7. 12. 16:35: „koľko dní stačí – tých 120 dní podľa mňa úplne
//!   stačí, ak nie, nanovo sa stiahne“): plagát nájdený na karte sa započíta podľa dní od posledného použitia (čas
//!   v indexe pred obnovou, len s časom zo siete) do košov ≤ 1, ≤ 7, ≤ 30, ≤ 60, ≤ 120 d (navyše „nad 120 d“, ak
//!   údržba ešte nebola); **znova stiahnuté po zmazaní** = stiahnuté zo siete, hoci bolo (v niektorej šírke) zmazané
//!   pre vek za posledných 30 dní (`ZMAZANE.TXT` – len mená súborov, odtlačky, najviac [`NAJVIAC_ZMAZANYCH`]; píše
//!   sa len pri údržbe). Počty od predošlej údržby sú v `STAV.TXT` (zapíšu sa s najbližším zápisom na kartu – bez
//!   pripojenia navyše), v riadku údržby raz za deň a potom od nuly: `…; zásahy z karty podľa veku: ≤1 d A, ≤7 d B,
//!   ≤30 d C, ≤60 d D, ≤120 d E; znova stiahnuté po zmazaní F`.
//!
//! **H64 – malé plagáty z TMDB len v jazykoch CZ/SK/EN** (vlákno A, 7. 12. 2026; vlastník: „určite brať menší …
//! pozor, aby sa nebrali postery z jazykových verzií RU, Čína a iné … chcem regulérne názvy CZ/SK/EN“; „ak film je
//! v japončine, čínštine … hľadať poster, kde je názov v EN, ak nie je, až potom v originálnom jazyku“; „plagát bez
//! textu nechceme vôbec“):
//! - **kľúč TMDB vlastníka** (bezplatný) zadá vlastník v okne zberača (Sledovanie pozretého…) – na krabičku ide
//!   v nastavení služby sledovania ([`crate::pozrete::kluc_tmdb`]); bez kľúča všetko ako pred H64;
//! - titul so známym TMDB id (S3 cez register titulov, Moje zoznamy, IPTV VOD, doplnky) dostane **iný kľúč pamäte**
//!   ([`TITUL_JAZYK`] – plagáty spred H64 mohli byť v inom jazyku) a plagát sa vyberie **podľa jazyka**
//!   ([`vyber_plagatu`]): **cs → sk → en → pôvodný jazyk titulu**; bez textu ani iný jazyk **nikdy**;
//! - **najviac jedna otázka na API na titul** (dve len pri titule, ktorého jediný vhodný plagát je v pôvodnom jazyku
//!   mimo cs/sk/en): výsledok (cesta súboru TMDB a jazyk, alebo „žiadny“ s dňom) ide do **registra titulov**
//!   ([`PamatVyberu`] – `TITULY.TXT` na karte), potom už len obrázkový server v najmenšej postačujúcej šírke (`w154`,
//!   `w185`, `w342` …) a karta – aj po reštarte;
//! - API len pre tituly **na obrazovke** (predčítanie sa nepýta), tempo procesu **≤ 4/s** ([`crate::tempo`]), 429 →
//!   `Retry-After` pre celý proces; súbežné vlákna s tým istým titulom počkajú na jednu otázku;
//! - **náhrada:** TMDB nemá vhodný plagát → adresy aplikácie ako doteraz (S3 – `folder.jpg` vlastníka, ostatné –
//!   plagát poskytovateľa); vybraný plagát TMDB má pred sebou len vlastné adresy aplikácie (nie neoverené adresy
//!   TMDB); API teraz nejde → adresy aplikácie len do RAM (nabudúce sa spýta znova); kľúč odmietnutý (401) → do
//!   nového kľúča ako pred H64;
//! - **súkromie:** kľúč TMDB ani adresy API nikdy do záznamu ani `Debug` – v riadku dávky len počty
//!   (`jazyk TMDB: otázky API 3 – cs 1, sk 0, en 1, originál 0, bez vhodného 1; z registra 12`).
//!
//! **H65 – plagáty okamžite** (vlákno A, 7. 12. 2026; vlastník: „zobrazovanie posterov treba urýchliť na čo
//! maximálnejšiu mieru … rýchlu a chladnú krabičku, ak je to z karty rýchlejšie, treba postupne používať kartu“):
//! - **RAM podľa krabičky** ([`limity_ram`]): plagáty **3 % pamäte** (`MemTotal` z `/proc/meminfo`), aspoň 32 MiB
//!   (1 GB krabička – ako doteraz), najviac 256 MiB; logá 1/8 z toho (8–32 MiB). Plagát 240 × 360 v RAM je
//!   345 600 B: 1 GB → 32 MiB ≈ 97 plagátov, 4 GB (`MemTotal` ≈ 3,8 GB) → ≈ 110 MiB ≈ 330 plagátov, 8 GB → ≈ 235
//!   MiB ≈ 710 plagátov. Riadok pri štarte: `plagáty: RAM 110 MiB (3 % z 3,7 GiB pamäte; ≈ 333 plagátov 240 × 360),
//!   logá 13 MiB`. Hybrid (S2) potrebuje RAM – Domov pred ním skončí (proces `klic --tv` aj s touto pamäťou);
//! - **z karty do RAM vopred** ([`Plagaty::predcitaj`] – zoznam obrazovky H58 nad [`NAJVIAC_PREDCITANIA`]): susedné
//!   rady a strana dole, ktoré sú **na karte**, sa načítajú do RAM v tvare pre obrazovku (dekódované, šírka karty),
//!   **len pri pokoji** (žiadny kláves [`POKOJ_VOPRED`]) a **chlade** (pod cieľom strážcu − 3 °C), keď nič iné
//!   nebeží; jedno vlákno, nízka priorita, najviac [`VOPRED_NARAZ`] na jedno pripojenie karty; kláves alebo viditeľná
//!   žiadosť ho preruší (pokračuje po ďalšom pokoji); nikdy zo siete; najviac štvrtina pamäte RAM;
//! - **po štarte Domova** ([`po_starte_domova`]): po prvom obraze a [`ROZOHRIATIE_PO`] pokoja raz z karty do RAM
//!   plagáty **úvodu obrazoviek** (prvé plagáty po otvorení S3 – domov, IPTV, doplnkov: [`otvorena`], zapamätané
//!   v `STAV.TXT`) a potom najnovšie použité podľa času použitia v indexe karty – najviac polovica RAM; aj zoznam
//!   súborov karty sa tak načíta pred prvým otvorením S3. Súbor sa v RAM drží pod menom súboru, žiadosť s tým menom
//!   ho prevezme bez čakania;
//! - riadok dávky: `plagáty: N ks (z RAM a, z karty b (z toho vopred c), zo siete d)` – „vopred“ = doručené hneď
//!   z RAM, lebo sa z karty načítali vopred (H58 aj H65); `; z karty vopred do RAM K` a čas v rozpise (`vopred`).
//!
//! **H72 – posledný riadok a riadky denníka** (vlákno A, 7. 12. 2026; vlastník na 02: „v poslednom riadku sa
//! nenačítali, až keď som stlačil nejaké tlačidlo“; denník 20:36–20:56 bez jediného riadku dávky):
//! - posledný riadok: knižnica S3 (Filmy, Seriály, Moje zoznamy) kreslí a pýta aj naznačený rad pod celými, ale
//!   doručený plagát toho radu neprekreslil – oprava v C (`KniznicaS3`, udalosť obrázka), skúška hostiteľa S3 so
//!   službou plagátov (`s3::h72_plagat_kniznice_prekresli_bez_klavesu`);
//! - **riadok dávky v teple:** predčítanie zahodené v teple po poslednom konci práce dávku skončí (predtým riadok
//!   čakal na prácu, ktorá v teple neprišla); riadok aj **priebežne** ([`RIADOK_PRIEBEZNE`] – pri ďalšom zozname
//!   obrazovky alebo konci práce, bez časovača) a **pri zatvorení obrazovky** ([`zatvorena`]) s počtom, čo ešte beží
//!   a čaká; navyše `predčítanie zahodené v teple N`, `teplota najviac X °C`, `chyby vlákna (panika) N`;
//! - **rozohriatie po štarte Domova sa v teple odloží** (riadok raz s teplotou), nezahodí – 02 po skúške filmu
//!   (52–53 °C) ho stratil bez riadku; beží pri ďalšej práci, keď krabička vychladne;
//! - **panika** pri jednej práci vlákno nezastaví (úlohy vlákna → zlyhanie, nie večné „beží“; riadok do záznamu);
//! - zmenšený obrázok servera, ktorý nejde (4xx), má v dôvode aj **opis problému** RFC 9457 ([`opis_problemu`] –
//!   kód a polia, bez adries); rozhodnutie spred H72 len s kódom sa raz overí znova.
//!
//! **H78 – plagáty z karty okamžite** (vlákno A, 8. 12. 2026; vlastník: „zobrazovanie plagátov treba urýchliť na
//! maximum, všetko tomu podriadiť – krabička rýchla a chladná; z karty je to rýchlejšie ako z internetu“; analýza
//! H72 body 1 a 3):
//! - **z karty po jednom a mimo zámku karty** ([`citaj_z_karty`], [`dekoduj_z_karty`]): pod zámkom karty
//!   (`kontrola_karty::ZAPIS`) sa už len **čítajú bajty** dávky (do 16 × ~17 kB); dekódovanie a zmenšenie ide mimo
//!   zámku a **každý plagát sa doručí hneď** v poradí obrazovky (viditeľný prvý). Predtým sa pod zámkom aj dekódovalo
//!   a doručovalo sa až po celej dávke – prvý plagát čakal na všetky (02 [H] 0,3–0,5 s; teraz [H] 30–60 ms). Mimo
//!   tepla zvyšok dávky dekódujú aj ostatné voľné vlákna ([`Stav::z_karty`], pred frontou); v teple (tepelná brána
//!   H72) vlákno dávky dekóduje samo po jednom – záťaž CPU ako doteraz;
//! - **oddiel karty držaný počas obrazovky** ([`DrzanaKarta`]): prvá viditeľná dávka obrazovky oddiel podrží (bind
//!   a hneď lenivé odpojenie, otvorený priečinok) – ďalšie dávky aj z karty do RAM vopred čítajú **bez zámku karty
//!   a bez pripájania** a vyrovnávacia pamäť priečinkov FAT ostáva. Uvoľní sa po [`DRZANIE_NECINNOST`] bez čítania,
//!   pri zatvorení obrazovky, filme, chybe karty a na konci procesu; zápisy ďalej len pod zámkom (a `syncfs` pred
//!   jeho pustením);
//! - riadok dávky: v rozpise `karta` (čítanie), `zámok karty` (na dávku), `dekódovanie mimo zámku`, `prvý z karty`
//!   (od začiatku dávky po prvý doručený) a `karta držaná – dávky bez pripojenia N, pripojení M`.
//!
//! **H147 – náhľady servera S3** (9. 12. 2026): šírky náhľadov `?w=` dáva server (`GET /setup`, [`crate::s3`]);
//! adresa náhľadu ide pred originál. Kľúč pamäte je bez `w` a podpisu ([`kluc_adresy`]) – plagát, ktorý už je
//! v RAM alebo na karte (aj zmenšený z originálu), sa po zapnutí náhľadov znova nesťahuje. Riadok `PLAGATY` má pole
//! `nahlad=ano|nie` (aspoň jeden obrázok S3 dávky prišiel zo siete ako náhľad); náhľad odmietnutý kódom 403
//! (originál s tým istým podpisom prišiel – podpis zrejme kryje aj `w` **\[H\]**) → originály a riadok s dôvodom.
//!
//! **H149 – zápis na kartu jedným vláknom** (kontrola H149 9. 12. 2026 [F skúška]: pri nečinnosti zapisovali všetky
//! vlákna naraz, aj počas filmu – ďalšia obrazovka čakala na koniec dávky): najviac jedno vlákno kóduje a zapisuje
//! ([`StavKarty::zapis_bezi`], dávka pod zámkom stavu), počas filmu nič (po návrate obrazovky), kódovanie pri
//! nečinnosti ustúpi viditeľnému plagátu; pri konci procesu Domova zvyšok na kartu najviac 2 s
//! ([`dopis_pri_konci`]); vlákna služby z prítomných jadier (aj zaparkovaných – [`pocet_vlakien`]).

mod karta_znova;
use karta_znova::vypni_kartu;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use orchidea_formaty::obraz::{Limity, Model, Obraz, Vzorky};
use orchidea_media::json::Json;
use orchidea_tv::s3::Plagat;
use sklenik_korene::plagaty_doma as pd;
use sklenik_korene::sledovanie::Tajne;

use crate::register_titulov::PlagatTitulu;
use crate::s3::MiestoS3;

/// Súbežné sťahovania (a dekódovania) – 3 zo 4 jadier X96; jedno ostáva slučke obrazovky.
pub const VLAKIEN: usize = 3;
/// Najviac bajtov dekódovaných plagátov v RAM.
pub const NAJVIAC_RAM: usize = 32 << 20;
/// Najviac bajtov plagátov na karte (`PLAGATY/`).
pub const NAJVIAC_KARTA: u64 = 64 << 20;
/// Priečinok pamäte plagátov na oddiele karty (vedľa `S3/`, `IPTV/`).
pub const PRIECINOK_PLAGATOV: &str = "PLAGATY";
/// Pole `Accept` žiadosti o plagát: JPEG prednostne, PNG a WebP ako náhrada (iné formáty služba nečíta).
pub(crate) const PRIJIMA_OBRAZKY: &str = "image/jpeg, image/png;q=0.9, image/webp;q=0.8";
/// Najväčší stiahnutý obrázok (originál plagátu má stovky kB až jednotky MB).
const NAJVIAC_BAJTOV: usize = 8 << 20;
/// Zápis na kartu po toľkých nových plagátoch, aj keď fronta ešte nie je prázdna.
const ZAPIS_PO: usize = 12;
/// **H142:** najviac stiahnutých obrázkov čakajúcich na kódovanie pre kartu – až potom ich kóduje a zapisuje vlákno,
/// ktoré práve doručilo ([`zapis_po`]); inak len pri nečinnosti (fronta prázdna, nič nebeží), po [`ZAPIS_PO`] na jedno
/// otvorenie karty.
const ZAPIS_PO_NAJVIAC: usize = 64;
/// Najviac čítaní z karty počas jedného pripojenia.
const CITANI_NARAZ: usize = 16;
/// Kvalita zmenšeného JPEG na karte (90 – takmer nerozoznateľný; 240 × 360 ≈ 20 kB).
const KVALITA_KARTY: u8 = 90;
/// H45: najviac bajtov dekódovaných log v RAM (vlastná pamäť – plagáty ich nevytlačia; logo riadka ≈ 20 kB).
pub const NAJVIAC_RAM_LOG: usize = 8 << 20;
/// H45: najviac bajtov log na karte (PNG s alfou, ≈ 5–15 kB – stovky staníc).
pub const NAJVIAC_KARTA_LOG: u64 = 16 << 20;
/// H45: najväčší stiahnutý súbor loga.
const NAJVIAC_BAJTOV_LOGA: usize = 1 << 20;
/// H58: po toľkých zlyhaniach prvej adresy skupiny po sebe (a úspechu ďalšej) sa prvá adresa preskakuje. H60: len
/// pri dočasných chybách (sieť, 5xx, 408, 429); jednoznačné (4xx, formát) stačí raz.
pub const PRAH_PRVEJ: u32 = 3;
/// H58: najviac predčítaných plagátov jednej skupiny. H60: 24 → 12 (vlastník: predčítanie nesmie zahlcovať – len
/// pár kusov, ≈ jeden rad navyše; 240 × 360 ≈ 340 kB v RAM).
pub const NAJVIAC_PREDCITANIA: usize = 12;
/// H60: spoločný priečinok 2. oddielu karty – vyrovnávacia pamäť plagátov a log (dá sa kedykoľvek zmazať).
pub const PRIECINOK_NA_DATOVOM: &str = "ORCHIDEA/PAMAT/PLAGATY";
/// H60: na 2. oddiele najviac 1 GiB plagátov (≈ 40 000 po 25 kB). H63: len záloha, kým veľkosť oddielu nie je
/// známa ([`limity_datoveho`]).
pub const NAJVIAC_KARTA_DATOVY: u64 = 1 << 30;
/// H60: na 2. oddiele najviac 64 MiB log. H63: len záloha (ako [`NAJVIAC_KARTA_DATOVY`]).
pub const NAJVIAC_KARTA_LOG_DATOVY: u64 = 64 << 20;
/// H60: na 2. oddiele ostane vždy aspoň toľko voľných bajtov (archív meraní, dátový obraz hybridu). H63: len záloha
/// (ako [`NAJVIAC_KARTA_DATOVY`]).
pub const VOLNE_ASPON_DATOVY: u64 = 2 << 30;
/// H63: plagáty a logá na 2. oddiele spolu najviac toľko percent veľkosti oddielu …
pub const PAMAT_PERCENT: u64 = 5;
/// H63: … ale aspoň toľko bajtov (malý oddiel) …
pub const PAMAT_ASPON: u64 = 256 << 20;
/// H63: … a najviac toľko bajtov (veľká karta).
pub const PAMAT_NAJVIAC: u64 = 8 << 30;
/// H63: logá z pamäte 2. oddielu najviac 1/16 (zvyšok plagáty).
pub const LOGA_DIEL: u64 = 16;
/// H63: na 2. oddiele ostane vždy aspoň toľko percent jeho veľkosti voľných (dátový obraz hybridu, archív meraní) …
pub const VOLNE_PERCENT: u64 = 10;
/// H63: … najmenej toľko bajtov …
pub const VOLNE_NAJMENEJ: u64 = 1 << 30;
/// H63: … a najviac toľko bajtov.
pub const VOLNE_NAJVIAC: u64 = 8 << 30;
/// H60: na 1. oddiele (karta bez 2. oddielu) ostane vždy aspoň toľko voľných bajtov.
pub const VOLNE_ASPON_PRVY: u64 = 32 << 20;
/// H60: plagát (logo) nepoužitý dlhšie sa pri údržbe zmaže.
pub const NEPOUZITY_NAJDLHSIE: Duration = Duration::from_secs(120 * 86_400);
/// H60: čas použitia súboru na karte sa obnoví najviac raz za tento čas (zápis do priečinka len zriedka).
const OBNOVA_POUZITIA: Duration = Duration::from_secs(86_400);
/// H60: údržba karty (staré, limit, voľné miesto) najviac raz za tento čas – keď služba nemá prácu.
const UDRZBA_PO: Duration = Duration::from_secs(86_400);
/// H63: koše štatistiky veku zásahov z karty – dni od posledného použitia (≤ 1, ≤ 7 …); navyše kôš „nad 120 d“.
pub const KOSE_VEKU_DNI: [u64; 5] = [1, 7, 30, 60, 120];
/// H63: meno zmazané pre vek sa pamätá toľko (počet „znova stiahnuté po zmazaní“).
const ZMAZANE_PAMATAJ: Duration = Duration::from_secs(30 * 86_400);
/// H63: najviac mien v zozname zmazaných pre vek (najnovšie ostanú; ≈ 40 B na meno).
const NAJVIAC_ZMAZANYCH: usize = 2048;
/// H63: zoznam zmazaných pre vek (mená súborov – odtlačky, nikdy adresy) v priečinku plagátov.
const SUBOR_ZMAZANYCH: &str = "ZMAZANE.TXT";
/// H63: prvý riadok zoznamu zmazaných.
const HLAVICKA_ZMAZANYCH: &str = "ORCHIDEA plagaty zmazane 1";
/// H60: rozhodnutie „zmenšené zo servera nejdú“ platí na karte toľko – potom jeden nový pokus (server sa mohol
/// zmeniť).
pub const PLATNOST_PRVEJ: Duration = Duration::from_secs(7 * 86_400);
/// H60: súbor stavu služby v priečinku plagátov (index ho nečíta, limit ho nemaže).
const SUBOR_STAVU: &str = "STAV.TXT";
/// H60: prvý riadok súboru stavu.
const HLAVICKA_STAVU: &str = "ORCHIDEA plagaty 1";
/// H60: najviac rôznych šírok kariet v stave (rozmery obrazoviek – zopár).
const NAJVIAC_SIRIEK: usize = 32;
/// H60: o málo užší plagát toho istého obrázka sa použije, ak má aspoň toľko promile šírky karty (kreslič ho zväčší
/// najviac o 18 % – na TV z gauča nepostrehnuteľné \[H\]).
const UZSI_ASPON_PROMILE: usize = 850;
/// H60: odstup servera plagátov dlhší ako toto sa nečaká – plagát sa odloží.
const NAJDLHSIE_CAKANIE_TEMPA: Duration = Duration::from_secs(2);
/// H58: predčítanie len pod cieľom strážcu o toľko °C (krabička nie je teplá).
const PREDCITANIE_POD_CIELOM: f64 = 3.0;
/// H58: teplota sa číta najviac raz za tento čas (súbor jadra, len keď je práca).
const OBNOVA_TEPLOTY: Duration = Duration::from_secs(2);
/// H65: plagáty v RAM – toľko percent pamäte krabičky (`MemTotal`) …
pub const RAM_PERCENT: u64 = 3;
/// H65: … aspoň (1 GB krabička – ako pred H65) …
pub const RAM_ASPON: usize = NAJVIAC_RAM;
/// H65: … a najviac.
pub const RAM_NAJVIAC: usize = 256 << 20;
/// H65: logá v RAM – diel limitu plagátov (aspoň [`NAJVIAC_RAM_LOG`], najviac [`RAM_LOG_NAJVIAC`]).
pub const RAM_LOG_DIEL: usize = 8;
/// H65: logá v RAM najviac.
pub const RAM_LOG_NAJVIAC: usize = 32 << 20;
/// H65: plagát 240 × 360 v RAM (body po 4 B) – na odhad počtu plagátov v limite.
pub const PLAGAT_BAJTOV: usize = 240 * 360 * 4;
/// H65: z karty do RAM vopred až toľko po poslednom klávese ovládača (pokoj).
pub const POKOJ_VOPRED: Duration = Duration::from_millis(1500);
/// H65: najviac súborov z karty vopred na jedno pripojenie karty (potom sa podmienky overia znova).
pub const VOPRED_NARAZ: usize = 16;
/// H65: vopred zo zoznamu obrazovky najviac štvrtina RAM plagátov (v plagátoch 240 × 360), aspoň 8, najviac 48.
const VOPRED_ZOZNAM: (usize, usize, usize) = (4, 8, 48);
/// H65: rozohriatie po štarte Domova najviac polovica RAM plagátov (v plagátoch 240 × 360), aspoň 16, najviac 256.
const VOPRED_ROZOHRIATIE: (usize, usize, usize) = (2, 16, 256);
/// H65: rozohriatie po štarte Domova – po prvom obraze a toľko pokoja (žiadny kláves).
pub const ROZOHRIATIE_PO: Duration = Duration::from_secs(5);
/// H65: rozohriatie len súbory karty najviac takéto (plagát 240 × 360 ≈ 20 kB; pás/pozadie Full HD ≈ 300 kB) – nie
/// obrovské obrázky, ktoré by zabrali RAM mnohých plagátov.
const ROZOHRIATIE_SUBOR_NAJVIAC: u64 = 512 << 10;
/// H65: úvod obrazovky – plagáty viditeľných žiadostí počas toľkých sekúnd od prvého zoznamu po otvorení.
const UVOD_OKNO: Duration = Duration::from_secs(5);
/// H65: najviac súborov v úvode jednej skupiny (≈ prvé tri rady S3 domova).
const UVOD_NAJVIAC: usize = 48;
/// H65: najviac skupín s úvodom v stave (S3, IPTV, doplnky …).
const UVOD_SKUPIN: usize = 8;
/// H72: riadok dávky aj počas prechádzania – najviac raz za toľko (keď dávka ešte neskončila); pri zatvorení
/// obrazovky hneď ([`Plagaty::zatvorena`]).
pub const RIADOK_PRIEBEZNE: Duration = Duration::from_secs(30);
/// **H72:** logo, ktoré server nemá (HTTP 404, 410), sa nepýta znova toľko – zapamätá sa aj na karte (`STAV.TXT`,
/// len odtlačok adresy).
pub const NEEXISTUJE_PLATI: Duration = Duration::from_secs(7 * 86_400);
/// H72: najviac zapamätaných chýbajúcich log.
const NAJVIAC_NEEXISTUJUCICH: usize = 4096;
/// **H72:** logo po dočasnej chybe (sieť, 5xx, 408) sa skúsi znova, keď ho obrazovka zažiada – najskôr po tomto čase
/// (bez časovača; predtým sa v tomto behu nepýtalo nikdy).
pub const DOCASNA_ZNOVA: Duration = Duration::from_secs(60);

/// H45: druh obrázka služby.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Druh {
    /// plagát: šírka zo žiadosti, výška podľa pomeru strán; alfa zložená na čiernu; na karte JPEG
    Plagat,
    /// logo: zmestí sa do `sirka × vyska` (pomer strán, bez orezania, nezväčšuje sa); alfa zachovaná (priehľadnosť
    /// v hornom bajte bodu, farba zložená na čiernu – [`dekoduj_logo`]); na karte PNG
    Logo { vyska: usize },
}

impl Druh {
    fn je_logo(self) -> bool {
        matches!(self, Druh::Logo { .. })
    }
}

/// Najviac bajtov dekódovaných obrázkov druhu v RAM a na karte.
#[derive(Debug, Clone, Copy)]
struct LimityPamate {
    ram: usize,
    karta: u64,
    ram_log: usize,
    karta_log: u64,
    /// H60: na oddiele ostane vždy aspoň toľko voľných bajtov (0 = nesleduje sa)
    volne_aspon: u64,
}

/// Skupina žiadostí (relácia, prípadne jej časť) – nový zoznam skupiny nahradí jej starý.
pub type Skupina = &'static str;
/// Doručenie plagátu: kľúč relácie (id položky) a plagát. Volá sa z vlákien služby.
pub type Dorucenie = Arc<dyn Fn(&str, Plagat) + Send + Sync>;

/// Žiadosť o plagát.
#[derive(Clone, Default)]
pub struct Ziadost {
    /// kľúč relácie (id položky) – vráti sa s plagátom
    pub kluc: String,
    /// adresy v poradí skúšania (napr. zmenšená zo servera, potom originál) – nikdy do záznamu
    pub adresy: Vec<String>,
    /// šírka plagátu v pixeloch (výška podľa pomeru strán; nikdy sa nezväčšuje)
    pub sirka: usize,
    /// kontrola každej adresy aj po presmerovaní (doplnky: nie miestna sieť); `None` = každá
    pub povolena: Option<fn(&str) -> bool>,
    /// **H60:** spoločný kľúč titulu ([`titul_tmdb`], [`titul_imdb`]) – ten istý film z rôznych aplikácií má jeden
    /// plagát v pamäti aj na karte; `None` = podľa adresy. Len pre plagát titulu (nie pozadie, záber, logo).
    pub titul: Option<String>,
}

impl std::fmt::Debug for Ziadost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Ziadost({} adries, šírka {}, titul {})",
            self.adresy.len(),
            self.sirka,
            self.titul.is_some()
        )
    }
}

impl Ziadost {
    /// Kľúč pamäte: prvá adresa bez podpisu a parametrov veľkosti + šírka. Podpis (`sig`, `uid` …) sa môže meniť,
    /// obrázok nie.
    #[cfg(test)]
    fn pamat(&self) -> String {
        self.pamat_druhu(Druh::Plagat)
    }

    /// H60: totožnosť obrázka – titul (plagát), inak adresa bez podpisu (TMDB bez veľkosti, [`kluc_obrazka`]).
    fn obraz(&self, druh: Druh) -> String {
        match (&self.titul, druh) {
            (Some(t), Druh::Plagat) => t.clone(),
            _ => kluc_obrazka(self.prva_adresa()),
        }
    }

    fn prva_adresa(&self) -> &str {
        self.adresy.first().map_or("", |a| a.as_str())
    }

    /// Kľúč pamäte druhu (logo: obdĺžnik `šírka × výška`).
    fn pamat_druhu(&self, druh: Druh) -> String {
        kluc_pamate(&self.obraz(druh), druh, self.sirka)
    }

    /// H60: kľúč spred H60 (súbory na karte z predošlej verzie – prečítajú sa, nestiahnu znova).
    fn stara_pamat(&self, druh: Druh) -> String {
        kluc_pamate(&kluc_adresy(self.prva_adresa()), druh, self.sirka)
    }

    /// H60: kľúč zlyhania – kľúč pamäte a adresa (titul, ktorého adresa v jednej aplikácii nejde, sa v inej
    /// s inou adresou skúsi).
    fn zlyhanie(&self, druh: Druh) -> String {
        format!("{}|{}", self.pamat_druhu(druh), kluc_adresy(self.prva_adresa()))
    }
}

/// Kľúč pamäte: obrázok a šírka (logo: obdĺžnik).
fn kluc_pamate(obraz: &str, druh: Druh, sirka: usize) -> String {
    match druh {
        Druh::Plagat => format!("{obraz}#{sirka}"),
        Druh::Logo { vyska } => format!("{obraz}#L{sirka}x{vyska}"),
    }
}

/// **H60:** spoločný kľúč titulu podľa TMDB – `tmdb:film:603`, `tmdb:tv:1399` (TMDB má pre filmy a seriály
/// oddelené čísla). Iný text ako kladné číslo → `None`.
pub fn titul_tmdb(serial: bool, id: &str) -> Option<String> {
    let id = id.trim();
    let platne = !id.is_empty() && id.len() <= 12 && id.bytes().all(|b| b.is_ascii_digit());
    let n: u64 = if platne { id.parse().ok()? } else { return None };
    (n > 0).then(|| format!("tmdb:{}:{n}", if serial { "tv" } else { "film" }))
}

/// **H60:** spoločný kľúč titulu podľa IMDb – `imdb:tt0133093` (čísla IMDb sú jedinečné pre filmy aj seriály).
/// Iný tvar (aj diel `tt…:1:2`) → `None`.
pub fn titul_imdb(id: &str) -> Option<String> {
    let c = id.trim().strip_prefix("tt")?;
    ((5..=12).contains(&c.len()) && c.bytes().all(|b| b.is_ascii_digit())).then(|| format!("imdb:tt{c}"))
}

/// **H60:** kľúč obrázka podľa adresy – bez podpisu ([`kluc_adresy`]); obrázok TMDB podľa súboru bez veľkosti
/// (`original/abc.jpg`, `w342/abc.jpg` aj `http://` je ten istý obrázok `tmdb-obrazok:abc.jpg`).
pub fn kluc_obrazka(adresa: &str) -> String {
    let zvysok = adresa.strip_prefix(TMDB).or_else(|| adresa.strip_prefix("http://image.tmdb.org/t/p/"));
    if let Some((_, subor)) = zvysok.and_then(|z| z.split_once('/'))
        && !subor.is_empty()
        && !subor.contains(['/', '?', '#'])
    {
        return format!("tmdb-obrazok:{subor}");
    }
    kluc_adresy(adresa)
}

/// H60: odtlačok servera adresy (schéma, meno, port – malými písmenami) – do stavu na karte namiesto adresy.
fn odtlacok_servera(adresa: &str) -> u64 {
    let (schema, zvysok) = adresa.split_once("://").unwrap_or(("", adresa));
    let server = zvysok.split(['/', '?', '#']).next().unwrap_or("");
    let server = server.rsplit('@').next().unwrap_or(server);
    format!("{schema}://{server}")
        .to_ascii_lowercase()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01B3))
}

/// H60: adresa je z obrázkového servera TMDB (spoločné tempo).
fn je_tmdb(adresa: &str) -> bool {
    adresa.starts_with(TMDB) || adresa.starts_with("http://image.tmdb.org/")
}

/// Adresa bez parametrov podpisu a veľkosti (pre kľúč pamäte).
pub fn kluc_adresy(adresa: &str) -> String {
    const BEZ: [&str; 9] = ["sig", "signature", "uid", "exp", "expires", "token", "w", "h", "width"];
    let Some((cesta, dotaz)) = adresa.split_once('?') else { return adresa.to_string() };
    let ponechane: Vec<&str> = dotaz
        .split('&')
        .filter(|p| !BEZ.iter().any(|b| p.split('=').next().is_some_and(|m| m.eq_ignore_ascii_case(b))))
        .collect();
    if ponechane.is_empty() { cesta.to_string() } else { format!("{cesta}?{}", ponechane.join("&")) }
}

/// Odtlačok kľúča pamäte (FNV-1a 64 b, dvakrát s iným základom) – meno súboru na karte bez adresy.
#[cfg(test)]
fn odtlacok(kluc: &str) -> String {
    odtlacok_druhu(kluc, Druh::Plagat)
}

/// Meno súboru na karte podľa druhu: plagát `.jpg`, logo `.png` (alfa).
fn odtlacok_druhu(kluc: &str, druh: Druh) -> String {
    let fnv =
        |zaklad: u64| kluc.bytes().fold(zaklad, |h, b| (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01B3));
    let pripona = if druh.je_logo() { "png" } else { "jpg" };
    format!("{:016x}{:08x}.{pripona}", fnv(0xcbf2_9ce4_8422_2325), fnv(0x84222325_cbf29ce4) as u32)
}

/// **H216:** úloha šetriča (len na hľadanie súboru na karte – nikdy do fronty).
fn uloha_setrica(z: Ziadost) -> Uloha {
    let pamat = z.pamat_druhu(Druh::Plagat);
    Uloha {
        skupina: "setric",
        z,
        druh: Druh::Plagat,
        pamat,
        od: Instant::now(),
        predcitanie: true,
        vopred: false,
    }
}

/// Súbor na karte je logo (`.png`).
fn je_logo_na_karte(meno: &str) -> bool {
    meno.ends_with(".png")
}

// ------------------------------------------------------------------------------ Dekódovanie na veľkosť karty

fn limity() -> Limity {
    Limity { pixelov: 50_000_000, bajtov: 256 << 20, metadat: 8 << 20 }
}

/// Dekóduje obrázok (JPEG, PNG, WebP …) a zmenší ho na šírku `sirka` pixelov (pomer strán ostane, nezväčšuje
/// sa). JPEG sa zmenší už pri dekódovaní (DCT 1/2–1/8 – najviac, aby bol ešte aspoň veľkosti karty), potom jedno
/// plošné priemerovanie v lineárnom svetle. Alfa sa zloží na čiernu (ako `plagat_z_bajtov`). `None` = nepoznaný
/// alebo poškodený súbor.
pub fn dekoduj(data: &[u8], sirka: usize) -> Option<Plagat> {
    dekoduj_s_casmi(data, sirka).map(|(p, _)| p)
}

/// H58: [`dekoduj`] s časmi – (dekódovanie vrátane zmenšenia v DCT a prevodu do sRGB, plošné zmenšenie).
fn dekoduj_s_casmi(data: &[u8], sirka: usize) -> Option<(Plagat, (Duration, Duration))> {
    let t = Instant::now();
    let p = dekoduj_body(data, sirka)?;
    let dekodovanie = t.elapsed();
    let t = Instant::now();
    let p = if sirka.max(1) >= p.w { p } else { zmensi_plosne(&p, sirka.max(1)) };
    Some((p, (dekodovanie, t.elapsed())))
}

/// Dekódovanie (JPEG a WebP už zmenšené pri dekódovaní) do bodov 0xRRGGBB – bez plošného zmenšenia.
fn dekoduj_body(data: &[u8], sirka: usize) -> Option<Plagat> {
    use orchidea_formaty::{Format, jpeg};
    let sirka = sirka.max(1);
    let o = match orchidea_formaty::rozpoznaj(data) {
        Some(Format::Jpeg) => {
            let hl = jpeg::citaj_hlavicku(data).ok()?;
            let vyska = vyska_pre(hl.sirka, hl.vyska, sirka);
            let mierka = [8, 4, 2, 1]
                .into_iter()
                .find(|&m| hl.sirka / m >= sirka.min(hl.sirka) && hl.vyska / m >= vyska.min(hl.vyska))
                .unwrap_or(1);
            jpeg::citaj_zmensene(data, &limity(), mierka).ok()?
        }
        // H46: WebP – farba zmenšená priamo z rovín Y, U, V (dekódovanie VP8 sa zmenšiť nedá)
        Some(Format::Webp) => {
            let p = orchidea_formaty::webp::citaj_popis(data, &limity()).ok()?;
            let vyska = vyska_pre(p.sirka, p.vyska, sirka);
            let mierka = [8, 4, 2, 1]
                .into_iter()
                .find(|&m| p.sirka / m >= sirka.min(p.sirka) && p.vyska / m >= vyska.min(p.vyska))
                .unwrap_or(1);
            orchidea_formaty::webp::citaj_zmensene(data, &limity(), mierka).ok()?
        }
        _ => orchidea_formaty::citaj(data, &limity()).ok()?,
    };
    let o = orchidea_formaty::nahlad::na_zobrazenie(o).ok()?;
    na_body(&o)
}

/// Obrázkový server TMDB (bezplatný; aj v `s3.rs` – Moje zoznamy).
const TMDB: &str = "https://image.tmdb.org/t/p/";
/// H58: štandardné šírky plagátov TMDB (konfigurácia TMDB `poster_sizes`, okrem `original`).
const TMDB_SIRKY: [usize; 6] = [92, 154, 185, 342, 500, 780];

/// H58: adresa obrázka TMDB v najmenšej štandardnej šírke, ktorá ešte stačí na `sirka` bodov – len keď je menšia
/// ako šírka v adrese (`original`, `w780`, `w600_and_h900_bestv2` …); inak `None`. Karta širšia ako `w780` →
/// `None` (ostane pôvodná adresa).
pub fn tmdb_mensia(adresa: &str, sirka: usize) -> Option<String> {
    let zvysok = adresa.strip_prefix(TMDB)?;
    let (velkost, subor) = zvysok.split_once('/')?;
    if subor.is_empty() || subor.contains('/') || subor.contains('?') {
        return None;
    }
    // šírka v adrese: `original` = neznáma (veľká), `w342`, `w600_and_h900_bestv2` → 600
    let terajsia = match velkost {
        "original" => usize::MAX,
        v => {
            let c = v.strip_prefix('w')?;
            let cislice = c.bytes().take_while(u8::is_ascii_digit).count();
            c[..cislice].parse::<usize>().ok()?
        }
    };
    let nova = TMDB_SIRKY.into_iter().find(|&w| w >= sirka)?;
    (nova < terajsia).then(|| format!("{TMDB}w{nova}/{subor}"))
}

/// Výška pri šírke `sirka` (nezväčšuje sa).
fn vyska_pre(w: usize, h: usize, sirka: usize) -> usize {
    if sirka >= w { h } else { ((h as f64 * sirka as f64 / w as f64).round() as usize).max(1) }
}

/// 8-bitové sRGB (sivá, RGB, s alfou alebo bez) → 0xRRGGBB; alfa sa zloží na čiernu (H89: aj šetrič – album).
pub(crate) fn na_body(o: &Obraz) -> Option<Plagat> {
    let Vzorky::U8(v) = &o.vzorky else { return None };
    let k = o.kanaly();
    let farebnych = if o.alfa { k - 1 } else { k };
    let body = v
        .chunks_exact(k)
        .map(|p| {
            let a = if o.alfa { p[k - 1] as u32 } else { 255 };
            let (r, g, b) = match (o.model, farebnych) {
                (Model::Siva, _) | (_, 1) => (p[0], p[0], p[0]),
                _ => (p[0], p[1], p[2]),
            };
            let s = |c: u8| (c as u32 * a + 127) / 255;
            (s(r) << 16) | (s(g) << 8) | s(b)
        })
        .collect();
    Some(Plagat { body, w: o.sirka, h: o.vyska })
}

/// sRGB (8 b) → lineárne svetlo 0–65535 (IEC 61966-2-1).
fn tabulka_linearna() -> &'static [u16; 256] {
    static T: OnceLock<[u16; 256]> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = [0u16; 256];
        for (i, x) in t.iter_mut().enumerate() {
            let c = i as f64 / 255.0;
            let l = if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
            *x = (l * 65535.0).round() as u16;
        }
        t
    })
}

/// Lineárne svetlo (12 b – 4096 stupňov) → sRGB 8 b.
fn tabulka_srgb() -> &'static [u8; 4096] {
    static T: OnceLock<[u8; 4096]> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = [0u8; 4096];
        for (i, x) in t.iter_mut().enumerate() {
            let l = (i as f64 + 0.5) / 4096.0;
            let c = if l <= 0.003_130_8 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 };
            *x = (c * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        t
    })
}

/// Váhy plošného priemerovania jednej osi: pre každý výstupný bod prvý vstupný index a váhy (súčet 65536) – podiel
/// plochy vstupného bodu, ktorú výstupný bod pokrýva.
fn vahy_plochy(vstup: usize, vystup: usize) -> Vec<(usize, Vec<u32>)> {
    let krok = vstup as f64 / vystup as f64;
    (0..vystup)
        .map(|x| {
            let (od, po) = (x as f64 * krok, (x as f64 + 1.0) * krok);
            let (i0, i1) = (od.floor() as usize, (po.ceil() as usize).min(vstup));
            let mut w: Vec<u32> = (i0..i1)
                .map(|i| {
                    let pokryva = (po.min(i as f64 + 1.0) - od.max(i as f64)).max(0.0);
                    (pokryva / krok * 65536.0).round() as u32
                })
                .collect();
            // zaokrúhlenie: súčet presne 65536 (jednofarebná plocha ostane presne)
            let s: u32 = w.iter().sum();
            if let Some(m) = w.iter_mut().max() {
                *m = (*m + 65536).saturating_sub(s);
            }
            (i0, w)
        })
        .collect()
}

/// Zmenší plagát na šírku `sirka` plošným priemerovaním v lineárnom svetle (oddeliteľne: riadky, potom stĺpce).
/// Menší plagát sa nezväčšuje.
pub fn zmensi_plosne(p: &Plagat, sirka: usize) -> Plagat {
    if sirka >= p.w || p.w == 0 || p.h == 0 {
        return p.clone();
    }
    let (w, h) = (sirka.max(1), vyska_pre(p.w, p.h, sirka));
    let lin = tabulka_linearna();
    let srgb = tabulka_srgb();
    // vodorovne: lineárne 0–65535 → súčty s váhou /65536
    let vx = vahy_plochy(p.w, w);
    let mut medzi = vec![[0u32; 3]; w * p.h];
    for y in 0..p.h {
        let riadok = &p.body[y * p.w..(y + 1) * p.w];
        for (x, (od, vahy)) in vx.iter().enumerate() {
            let mut s = [0u64; 3];
            for (j, &v) in vahy.iter().enumerate() {
                let b = riadok[od + j];
                s[0] += v as u64 * lin[((b >> 16) & 0xFF) as usize] as u64;
                s[1] += v as u64 * lin[((b >> 8) & 0xFF) as usize] as u64;
                s[2] += v as u64 * lin[(b & 0xFF) as usize] as u64;
            }
            medzi[y * w + x] = s.map(|c| (c >> 16) as u32);
        }
    }
    // zvislo a späť do sRGB (12-bitový index tabuľky)
    let vy = vahy_plochy(p.h, h);
    let mut body = vec![0u32; w * h];
    for (y, (od, vahy)) in vy.iter().enumerate() {
        for x in 0..w {
            let mut s = [0u64; 3];
            for (j, &v) in vahy.iter().enumerate() {
                for (sc, &mc) in s.iter_mut().zip(&medzi[(od + j) * w + x]) {
                    *sc += v as u64 * mc as u64;
                }
            }
            let k = |c: u64| srgb[((c >> 16) >> 4).min(4095) as usize] as u32;
            body[y * w + x] = (k(s[0]) << 16) | (k(s[1]) << 8) | k(s[2]);
        }
    }
    Plagat { body, w, h }
}

/// Plagát → zmenšený JPEG pre kartu.
fn na_jpeg(p: &Plagat) -> Option<Vec<u8>> {
    let v: Vec<u8> = p.body.iter().flat_map(|b| [(b >> 16) as u8, (b >> 8) as u8, *b as u8]).collect();
    let o = Obraz::novy(p.w, p.h, Model::Rgb, false, Vzorky::U8(v)).ok()?;
    let n = orchidea_formaty::jpeg::NastavenieJpeg { kvalita: KVALITA_KARTY, ..Default::default() };
    orchidea_formaty::jpeg::zapis(&o, &n).ok()
}

// -------------------------------------------------------------------------------- H45: logá s priehľadnosťou

/// Rozmer loga `w × h`, ktoré sa zmestí do `sirka × vyska` (pomer strán, bez orezania; menšie sa nezväčšuje).
fn rozmer_loga(w: usize, h: usize, sirka: usize, vyska: usize) -> (usize, usize) {
    if w <= sirka && h <= vyska {
        return (w, h);
    }
    let m = (sirka as f64 / w as f64).min(vyska as f64 / h as f64);
    (((w as f64 * m).round() as usize).clamp(1, sirka), ((h as f64 * m).round() as usize).clamp(1, vyska))
}

/// Dekóduje logo (PNG, JPEG, WebP …) a zmenší ho, aby sa zmestilo do `sirka × vyska` (pomer strán ostane, bez
/// orezania, nezväčšuje sa). **Alfa ostane:** bod je `(255 − α) << 24 | farba`, farba je zložená na čiernu
/// v lineárnom svetle (nepriehľadné logo má horný bajt 0 – ako každý plagát). Zmenšenie je plošné priemerovanie
/// v lineárnom svetle s premultiplikovanou alfou (priehľadný okraj nestmaví ani nezafarbí hranu loga). JPEG sa
/// zmenší už pri dekódovaní (DCT). `None` = nepoznaný alebo poškodený súbor.
pub fn dekoduj_logo(data: &[u8], sirka: usize, vyska: usize) -> Option<Plagat> {
    use orchidea_formaty::{Format, jpeg};
    let (sirka, vyska) = (sirka.max(1), vyska.max(1));
    // rozmer z pôvodného obrázka (zmenšenie v DCT zaokrúhľuje nahor – pomer strán podľa originálu)
    let (o, ciel) = match orchidea_formaty::rozpoznaj(data) {
        Some(Format::Jpeg) => {
            let hl = jpeg::citaj_hlavicku(data).ok()?;
            let (tw, th) = rozmer_loga(hl.sirka, hl.vyska, sirka, vyska);
            let mierka =
                [8, 4, 2, 1].into_iter().find(|&m| hl.sirka / m >= tw && hl.vyska / m >= th).unwrap_or(1);
            (jpeg::citaj_zmensene(data, &limity(), mierka).ok()?, Some((tw, th)))
        }
        _ => (orchidea_formaty::citaj(data, &limity()).ok()?, None),
    };
    let o = orchidea_formaty::nahlad::na_zobrazenie(o).ok()?;
    if o.sirka == 0 || o.vyska == 0 {
        return None;
    }
    let (w, h) = match ciel {
        // natočenie podľa Exif môže vymeniť strany
        Some((tw, th)) if tw <= o.sirka && th <= o.vyska && (tw >= th) == (o.sirka >= o.vyska) => (tw, th),
        _ => rozmer_loga(o.sirka, o.vyska, sirka, vyska),
    };
    zmensi_s_alfou(&o, w, h)
}

/// 8-bitové sRGB (sivá, RGB, s alfou alebo bez) → `w × h` plošným priemerovaním v lineárnom svetle s premultiplikovanou
/// alfou; bod `(255 − α) << 24 | farba zložená na čiernu`.
fn zmensi_s_alfou(o: &Obraz, w: usize, h: usize) -> Option<Plagat> {
    let Vzorky::U8(v) = &o.vzorky else { return None };
    let k = o.kanaly();
    let farebnych = if o.alfa { k - 1 } else { k };
    let lin = tabulka_linearna();
    let (ow, oh) = (o.sirka, o.vyska);
    // premultiplikované lineárne (0–65535) a alfa (0–65535)
    let vstup: Vec<[u32; 4]> = v
        .chunks_exact(k)
        .map(|p| {
            let a = if o.alfa { p[k - 1] as u32 } else { 255 };
            let (r, g, b) = match (o.model, farebnych) {
                (Model::Siva, _) | (_, 1) => (p[0], p[0], p[0]),
                _ => (p[0], p[1], p[2]),
            };
            let l = |c: u8| (lin[c as usize] as u32 * a + 127) / 255;
            [l(r), l(g), l(b), a * 257]
        })
        .collect();
    Some(zmensi_premultiplikovane(&vstup, ow, oh, w, h))
}

/// **H142:** logo v RAM (bod `(255 − α) << 24 | farba zložená na čiernu` – [`dekoduj_logo`]) zmenšené do obdĺžnika
/// `sirka × vyska` (pomer strán, bez orezania, nezväčšuje sa) bez siete a bez dekódovania – ten istý výpočet ako
/// [`zmensi_s_alfou`] (farba bodu je už premultiplikovaná, alfa v hornom bajte). IPTV pýta logá v obdĺžniku podľa
/// pohľadu (mriežka 2 : 1, riadky 16 : 9) a rozloženia obrazovky – každá zmena bola doteraz nové sťahovanie.
pub fn zmensi_logo(p: &Plagat, sirka: usize, vyska: usize) -> Plagat {
    let (w, h) = rozmer_loga(p.w, p.h, sirka.max(1), vyska.max(1));
    if (w, h) == (p.w, p.h) || p.body.len() != p.w * p.h {
        return p.clone();
    }
    let lin = tabulka_linearna();
    let vstup: Vec<[u32; 4]> = p
        .body
        .iter()
        .map(|&b| {
            let l = |c: u32| lin[(c & 0xFF) as usize] as u32;
            [l(b >> 16), l(b >> 8), l(b), (255 - (b >> 24)) * 257]
        })
        .collect();
    zmensi_premultiplikovane(&vstup, p.w, p.h, w, h)
}

/// H45/H142: premultiplikované lineárne body `[r, g, b, α]` (0–65535) `ow × oh` → logo `w × h` plošným priemerovaním;
/// bod `(255 − α) << 24 | farba zložená na čiernu` (sRGB).
fn zmensi_premultiplikovane(vstup: &[[u32; 4]], ow: usize, oh: usize, w: usize, h: usize) -> Plagat {
    let srgb = tabulka_srgb();
    // vodorovne
    let vx = vahy_plochy(ow, w);
    let mut medzi = vec![[0u32; 4]; w * oh];
    for y in 0..oh {
        let riadok = &vstup[y * ow..(y + 1) * ow];
        for (x, (od, vahy)) in vx.iter().enumerate() {
            let mut s = [0u64; 4];
            for (j, &vh) in vahy.iter().enumerate() {
                for (sc, &c) in s.iter_mut().zip(&riadok[od + j]) {
                    *sc += vh as u64 * c as u64;
                }
            }
            medzi[y * w + x] = s.map(|c| ((c + 32768) >> 16) as u32);
        }
    }
    // zvislo a späť do sRGB
    let vy = vahy_plochy(oh, h);
    let mut body = vec![0u32; w * h];
    for (y, (od, vahy)) in vy.iter().enumerate() {
        for x in 0..w {
            let mut s = [0u64; 4];
            for (j, &vh) in vahy.iter().enumerate() {
                for (sc, &c) in s.iter_mut().zip(&medzi[(od + j) * w + x]) {
                    *sc += vh as u64 * c as u64;
                }
            }
            let s = s.map(|c| ((c + 32768) >> 16) as u32);
            let a = ((s[3] + 128) / 257).min(255);
            let f = |c: u32| if a == 0 { 0 } else { srgb[(c >> 4).min(4095) as usize] as u32 };
            body[y * w + x] = ((255 - a) << 24) | (f(s[0]) << 16) | (f(s[1]) << 8) | f(s[2]);
        }
    }
    Plagat { body, w, h }
}

/// Logo → PNG pre kartu (s alfou len vtedy, keď je niekde priehľadné; farba späť bez premultiplikácie).
fn logo_na_png(p: &Plagat) -> Option<Vec<u8>> {
    let alfa = p.body.iter().any(|b| b >> 24 != 0);
    let lin = tabulka_linearna();
    let srgb = tabulka_srgb();
    let v: Vec<u8> = p
        .body
        .iter()
        .flat_map(|&b| {
            let a = 255 - (b >> 24);
            let c = |x: u32| match a {
                0 => 0,
                255 => x as u8,
                _ => srgb[((lin[x as usize] as u32 * 255 / a) >> 4).min(4095) as usize],
            };
            let px = [c((b >> 16) & 0xFF), c((b >> 8) & 0xFF), c(b & 0xFF), a as u8];
            px.into_iter().take(if alfa { 4 } else { 3 })
        })
        .collect();
    let o = Obraz::novy(p.w, p.h, Model::Rgb, alfa, Vzorky::U8(v)).ok()?;
    orchidea_formaty::png::zapis(&o, &Default::default()).ok()
}

/// Dekódovanie podľa druhu.
fn dekoduj_druh(data: &[u8], druh: Druh, sirka: usize) -> Option<Plagat> {
    match druh {
        Druh::Plagat => dekoduj(data, sirka),
        Druh::Logo { vyska } => dekoduj_logo(data, sirka, vyska),
    }
}

/// H58: dekódovanie podľa druhu s časmi (dekódovanie, zmenšenie); logo – zmenšenie je v dekódovaní.
fn dekoduj_druh_s_casmi(data: &[u8], druh: Druh, sirka: usize) -> Option<(Plagat, (Duration, Duration))> {
    match druh {
        Druh::Plagat => dekoduj_s_casmi(data, sirka),
        Druh::Logo { vyska } => {
            let t = Instant::now();
            dekoduj_logo(data, sirka, vyska).map(|p| (p, (t.elapsed(), Duration::ZERO)))
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// H64: výber plagátu podľa jazyka (API TMDB)
// ---------------------------------------------------------------------------------------------------------------

/// H64: API TMDB v3 (bezplatné – kľúč vlastníka).
const API_TMDB: &str = "https://api.themoviedb.org/3";
/// H64: predpona kľúča titulu, ktorého plagát sa vyberá podľa jazyka (`tmdb-jazyk:film:603`) – iný kľúč pamäte ako
/// `tmdb:` ([`titul_tmdb`]): plagáty spred H64 v RAM a na karte mohli byť v inom jazyku, nepoužijú sa.
pub const TITUL_JAZYK: &str = "tmdb-jazyk:";
/// H64: jazyky plagátu v poradí; za nimi už len pôvodný jazyk titulu. Bez textu (`null`) ani iný jazyk nikdy.
pub const JAZYKY_PLAGATU: [&str; 3] = ["cs", "sk", "en"];
/// H64: najväčšia odpoveď API (detail s plagátmi troch jazykov má desiatky kB).
const NAJVIAC_BAJTOV_API: usize = 2 << 20;
/// H64: „žiadny vhodný plagát“ platí toľko dní – potom jedna nová otázka (plagát môže pribudnúť).
pub const ZIADNY_PLATI_DNI: u64 = 30;
/// H64: pomer strán plagátu 2:3 (šírka / výška) s toleranciou – od, do.
const POMER_OD: f64 = 0.64;
const POMER_DO: f64 = 0.69;

/// H64: titul s výberom plagátu podľa jazyka (`tmdb-jazyk:film:603`) → (seriál, id TMDB).
pub fn titul_jazyk(t: &str) -> Option<(bool, u64)> {
    let (druh, id) = t.strip_prefix(TITUL_JAZYK)?.split_once(':')?;
    let platne = !id.is_empty() && id.len() <= 12 && id.bytes().all(|b| b.is_ascii_digit());
    let id: u64 = if platne { id.parse().ok().filter(|&i| i > 0)? } else { return None };
    match druh {
        "film" => Some((false, id)),
        "tv" => Some((true, id)),
        _ => None,
    }
}

/// H64: titul TMDB (`tmdb:film:603`) → titul s výberom jazyka (`tmdb-jazyk:film:603`); iné (IMDb, bez titulu) ostanú.
fn s_jazykom(mut z: Ziadost) -> Ziadost {
    if let Some(x) = z.titul.as_deref().and_then(|t| t.strip_prefix("tmdb:")) {
        z.titul = Some(format!("{TITUL_JAZYK}{x}"));
    }
    z
}

/// H64: odtlačok kľúča TMDB (FNV-1a) – len na porovnanie „ten istý kľúč“, nikdy do záznamu.
fn odtlacok_kluca(k: &str) -> u64 {
    k.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01B3))
}

/// H64: plagát zo zoznamu API TMDB (`posters`).
#[derive(Debug, Clone, PartialEq)]
pub struct PlagatApi {
    /// cesta súboru na obrázkovom serveri (`/abc.jpg`)
    pub cesta: String,
    /// ISO 639-1 malými písmenami; `None` = bez textu
    pub jazyk: Option<String>,
    pub sirka: u64,
    pub vyska: u64,
    /// priemerné hodnotenie a počet hlasov (TMDB)
    pub hodnotenie: f64,
    pub hlasov: u64,
}

impl PlagatApi {
    /// Pomer strán 2:3 (šírka / výška ≈ 0,667).
    fn pomer_2_3(&self) -> bool {
        self.vyska > 0 && (POMER_OD..=POMER_DO).contains(&(self.sirka as f64 / self.vyska as f64))
    }
}

/// H64: plagáty z odpovede API – `posters` (`/images`) alebo `images.posters` (detail s `append_to_response=images`).
/// Cesta mimo tvaru `/meno.jpg` sa vynechá.
pub fn plagaty_z_json(j: &Json) -> Vec<PlagatApi> {
    let zoznam = j.kluc("posters").or_else(|| j.kluc("images").and_then(|i| i.kluc("posters")));
    zoznam
        .map(Json::prvky)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|p| {
            let cesta = p.kluc("file_path")?.neprazdny_text()?;
            crate::register_titulov::je_cesta_tmdb(&cesta).then(|| PlagatApi {
                cesta,
                jazyk: p.kluc("iso_639_1").and_then(Json::neprazdny_text).map(|j| j.to_ascii_lowercase()),
                sirka: p.kluc("width").and_then(Json::cele).unwrap_or(0),
                vyska: p.kluc("height").and_then(Json::cele).unwrap_or(0),
                hodnotenie: p.kluc("vote_average").and_then(Json::desatinne).unwrap_or(0.0),
                hlasov: p.kluc("vote_count").and_then(Json::cele).unwrap_or(0),
            })
        })
        .collect()
}

/// **H64: výber plagátu podľa jazyka** – poradie **cs → sk → en → pôvodný jazyk titulu** (`original`); plagát bez
/// textu (`null`) ani iný jazyk **nikdy** (vlastník 7. 12.: „regulérne názvy CZ/SK/EN“, film v písme mimo latinky
/// najprv EN a až potom originál, „plagát bez textu nechceme vôbec“). V rámci jazyka pomer 2:3 pred iným, potom
/// vyššie hodnotenie, viac hlasov, väčšia šírka. `None` = žiadny vhodný.
pub fn vyber_plagatu<'a>(plagaty: &'a [PlagatApi], original: Option<&str>) -> Option<&'a PlagatApi> {
    let original = original.filter(|o| crate::register_titulov::je_jazyk(o));
    JAZYKY_PLAGATU.into_iter().chain(original).find_map(|jazyk| {
        plagaty.iter().filter(|p| p.jazyk.as_deref() == Some(jazyk)).max_by(|a, b| {
            a.pomer_2_3()
                .cmp(&b.pomer_2_3())
                .then(a.hodnotenie.total_cmp(&b.hodnotenie))
                .then(a.hlasov.cmp(&b.hlasov))
                .then(a.sirka.cmp(&b.sirka))
                .then(b.cesta.cmp(&a.cesta))
        })
    })
}

/// H64: adresa API a hodnota poľa `Authorization` (token na čítanie v4); kľúč API v3 ide parametrom `api_key`.
/// `detail` = detail titulu s plagátmi (aj pôvodný jazyk titulu), inak len plagáty. Adresa aj pole nesú kľúč – nikdy
/// do záznamu.
fn ziadost_api(t: (bool, u64), jazyky: &[String], detail: bool, kluc: &str) -> (String, Option<String>) {
    let druh = if t.0 { "tv" } else { "movie" };
    let jazyky = jazyky.join(",");
    let mut a = if detail {
        format!("{API_TMDB}/{druh}/{}?append_to_response=images&include_image_language={jazyky}", t.1)
    } else {
        format!("{API_TMDB}/{druh}/{}/images?include_image_language={jazyky}", t.1)
    };
    if sklenik_korene::sledovanie::je_token_tmdb(kluc) {
        return (a, Some(format!("Bearer {kluc}")));
    }
    a += "&api_key=";
    a += kluc;
    (a, None)
}

/// H64: adresa plagátu TMDB `cesta` v najmenšej štandardnej šírke, ktorá stačí na `sirka` bodov (inak `original`).
fn adresa_plagatu_tmdb(cesta: &str, sirka: usize) -> String {
    match TMDB_SIRKY.into_iter().find(|&w| w >= sirka) {
        Some(w) => format!("{TMDB}w{w}{cesta}"),
        None => format!("{TMDB}original{cesta}"),
    }
}

/// **H64:** výber plagátu podľa jazyka – kľúč TMDB vlastníka a pamäť výberu (register titulov).
pub struct VyberJazyka {
    /// kľúč TMDB (zberač → nastavenie služby sledovania → proces TV); `None` = plagáty ako pred H64
    pub kluc: Box<dyn Fn() -> Option<Tajne> + Send + Sync>,
    /// pamäť výberu – v prevádzke register titulov ([`PamatRegistra`])
    pub pamat: Box<dyn PamatVyberu>,
}

impl std::fmt::Debug for VyberJazyka {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("VyberJazyka")
    }
}

/// **H64:** pamäť výberu plagátu titulu TMDB (v prevádzke register titulov na karte – prežije reštart).
pub trait PamatVyberu: Send + Sync {
    /// výber a pôvodný jazyk titulu (`None` = nepozná)
    fn daj(&self, serial: bool, id: u64) -> (Option<PlagatTitulu>, Option<String>);
    /// zapamätá výber (a pôvodný jazyk) titulu
    fn zapamataj(&self, serial: bool, id: u64, plagat: PlagatTitulu, jazyk: Option<String>);
    /// súbor vybraného plagátu na serveri TMDB už nie je – nabudúce sa spýta znova
    fn zabudni(&self, serial: bool, id: u64);
    /// uloží zmeny (na kartu) – riadok do záznamu (len počty)
    fn uloz(&self) -> Option<String>;
}

/// **H64:** pamäť výberu v registri titulov procesu (2. oddiel karty, `ORCHIDEA/REGISTER/TITULY.TXT`; bez 2. oddielu
/// len v pamäti procesu).
#[derive(Debug)]
pub struct PamatRegistra;

impl PamatVyberu for PamatRegistra {
    fn daj(&self, serial: bool, id: u64) -> (Option<PlagatTitulu>, Option<String>) {
        crate::register_titulov::plagat_titulu(serial, id)
    }

    fn zapamataj(&self, serial: bool, id: u64, plagat: PlagatTitulu, jazyk: Option<String>) {
        crate::register_titulov::zapamataj_plagat(serial, id, plagat, jazyk);
    }

    fn zabudni(&self, serial: bool, id: u64) {
        crate::register_titulov::zabudni_plagat(serial, id);
    }

    fn uloz(&self) -> Option<String> {
        match crate::register_titulov::uloz() {
            Ok(Some(n)) => {
                Some(format!("plagáty: register titulov uložený ({n} titulov) – výber plagátov podľa jazyka"))
            }
            Ok(None) => None,
            Err(e) => Some(format!("plagáty: register titulov sa nedá uložiť ({:?})", e.kind())),
        }
    }
}

// ------------------------------------------------------------------------------------------------ Sťahovanie

/// Sťahovač jedného vlákna služby. Chyba je len druh (bez adresy). `povolena` sa skúsi na každú adresu, aj po
/// presmerovaní.
pub trait Stahovac {
    fn stiahni(
        &mut self,
        adresa: &str,
        najviac: usize,
        povolena: Option<fn(&str) -> bool>,
    ) -> Result<Vec<u8>, &'static str>;

    /// H54: spojenia od posledného volania – (nové, znovu použité z bazéna); potom od nuly.
    fn spojenia(&mut self) -> (usize, usize) {
        (0, 0)
    }

    /// H56: nové spojenia TLS od posledného volania podľa sady, ktorú zvolil server – (ChaCha20-Poly1305,
    /// AES-GCM); potom od nuly.
    fn sady_tls(&mut self) -> (usize, usize) {
        (0, 0)
    }

    /// H58: časti času posledného [`Stahovac::stiahni`] (aj cez presmerovania) a stav HTTP poslednej odpovede.
    fn casy(&mut self) -> CasySiete {
        CasySiete::default()
    }

    /// **H72:** opis problému poslednej chybovej odpovede 4xx ([`opis_problemu`]); potom `None`.
    fn problem(&mut self) -> Option<String> {
        None
    }

    /// **H64:** `GET` na API (JSON) s poľami hlavičky, bez presmerovaní – adresa a polia nesú kľúč, nikdy do
    /// záznamu; stav HTTP a `Retry-After` v [`Stahovac::casy`]. Bez API → chyba.
    fn ziadaj_api(
        &mut self,
        _adresa: &str,
        _polia: &[(&str, &str)],
        _najviac: usize,
    ) -> Result<Vec<u8>, &'static str> {
        Err("API")
    }
}

/// H58: časti času sťahovania jedného obrázka – len čísla (do riadku dávky).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CasySiete {
    /// preklad mena (len pri novom spojení)
    pub dns: Duration,
    /// nadviazanie TCP (len pri novom spojení)
    pub tcp: Duration,
    /// výmena TLS (len pri novom spojení `https://`)
    pub tls: Duration,
    /// od odoslania požiadavky po hlavičku odpovede (cesta a práca servera)
    pub server: Duration,
    /// čítanie tela (pri `https://` aj dešifrovanie)
    pub prenos: Duration,
    /// bajty tela
    pub bajtov: usize,
    /// stav HTTP poslednej odpovede (0 = bez odpovede)
    pub stav: u16,
    /// H60: `Retry-After` chybovej odpovede (429, 503) – odstup servera
    pub opakovat_po: Option<Duration>,
}

/// Vytvorí sťahovač pre vlákno služby (v prevádzke [`StahovacSiete`], v skúškach server v pamäti).
pub type VytvorStahovac = Arc<dyn Fn() -> Box<dyn Stahovac> + Send + Sync>;

/// Sťahovanie cez sieť KLÍČA: mená prekladá systém (a `.local` mDNS), `https://` s overením servera zoznamom
/// autorít Mozilla a **časom zo siete** (R435) – overovač sa vytvorí raz a obnoví po hodine, nie pre každý obrázok.
#[derive(Default)]
pub struct StahovacSiete {
    overenie: Option<(orchidea_siet::x509::Overenie, Instant)>,
    /// H54: (nové, znovu použité) spojenia od posledného [`Stahovac::spojenia`]
    spojenia: (usize, usize),
    /// H56: nové spojenia TLS (ChaCha20, AES-GCM) od posledného [`Stahovac::sady_tls`]
    sady: (usize, usize),
    /// H58: časti času posledného sťahovania
    casy: CasySiete,
    /// H72: opis problému poslednej chybovej odpovede 4xx (RFC 9457 – kód a polia, bez adries)
    problem: Option<String>,
}

/// Najviac presmerovaní pri plagáte.
const PRESMEROVANI: usize = 3;
/// H54: najväčší zvyšok tela presmerovania alebo chybovej stránky, ktorý sa dočíta, aby spojenie ostalo v bazéne.
const ZVYSOK_TELA: u64 = 16 << 10;
/// H72: najväčšie telo chybovej odpovede 4xx, ktoré sa číta kvôli opisu problému (RFC 9457).
const PROBLEM_NAJVIAC: usize = 8 << 10;

/// **H72:** opis problému chybovej odpovede (RFC 9457 – `code`, `errors[].field` a `message`, inak `title`) na dôvod
/// v zázname – len krátke texty bez adries (nič s `/`, `?`, `=`, `&`, `://`); `None` = nič použiteľné. Server S3
/// 7. 12. na 02 odmietol zmenšený plagát (`?w=`) kódom 422 – bez tela nevieme prečo.
pub fn opis_problemu(stav: u16, telo: &[u8]) -> Option<String> {
    let bezpecny = |t: &str| {
        !t.trim().is_empty()
            && t.len() <= 100
            && !t.chars().any(|c| c.is_control() || matches!(c, '/' | '?' | '=' | '&' | '\\' | '<' | '>'))
    };
    let p = lyra_s3::typy::rozober_problem(stav, telo);
    let mut casti: Vec<String> = p.kod.iter().filter(|k| bezpecny(k)).cloned().collect();
    for c in p.chyby.iter().take(3) {
        let t = if c.sprava.is_empty() { c.pole.clone() } else { format!("{}: {}", c.pole, c.sprava) };
        if bezpecny(&t) {
            casti.push(t.trim().to_string());
        }
    }
    if casti.is_empty()
        && let Some(n) = p.nazov.filter(|n| bezpecny(n))
    {
        casti.push(n.trim().to_string());
    }
    (!casti.is_empty()).then(|| casti.join(", ").chars().take(160).collect())
}

impl StahovacSiete {
    /// `GET` s poľami hlavičky a najviac `presmerovani` presmerovaniami (H64: API – žiadne, kľúč v poli
    /// `Authorization` nesmie ísť inému serveru).
    fn ziadaj(
        &mut self,
        adresa: &str,
        polia: &[(&str, &str)],
        najviac: usize,
        povolena: Option<fn(&str) -> bool>,
        presmerovani: usize,
    ) -> Result<Vec<u8>, &'static str> {
        use orchidea_siet::dns::ChybaPrekladu;
        use orchidea_siet::http;
        self.casy = CasySiete::default();
        self.problem = None;
        let mut url = http::Url::rozober(adresa).map_err(|_| "adresa")?;
        // H58: čas prekladu mena (volá sa len pri novom spojení)
        let dns = std::cell::Cell::new(Duration::ZERO);
        let mut preloz = |meno: &str| {
            let t = Instant::now();
            let r = http::preloz_systemom(meno)
                .map_err(|e| http::Chyba::Preklad(ChybaPrekladu::Zlyhanie(e.to_string())));
            dns.set(dns.get() + t.elapsed());
            r
        };
        // H115: po presmerovaní na iný pôvod bez prihlasovacích polí (Authorization – API dnes presmerovania nemá)
        let auth = crate::s3_strazca::token_obrazka(&url); // H460: obrázok S3 bez podpisu (súhrn z karty) – token
        let mut polia = polia.to_vec();
        polia.extend(auth.as_deref().map(|a| ("Authorization", a)));
        for _ in 0..=presmerovani {
            if povolena.is_some_and(|f| !f(&url.to_string())) {
                return Err("adresa");
            }
            if url.zabezpecene
                && self.overenie.as_ref().is_none_or(|(_, od)| od.elapsed() > Duration::from_secs(3600))
            {
                let t = crate::s3::cakaj_na_cas().ok_or("bez času zo siete")?;
                self.overenie = Some((orchidea_siet::x509::Overenie::mozilla(t).0, Instant::now()));
            }
            let n = http::Nastavenie {
                cakanie: Duration::from_secs(10),
                necinnost: Duration::from_secs(15),
                presmerovani: 0,
                overenie: self.overenie.as_ref().map(|(o, _)| o as &dyn orchidea_siet::tls::Overovac),
            };
            // H54: spojenie z bazéna procesu (ten istý server – bez nového TCP a výmeny TLS)
            let _ = http::casy_spojenia();
            let (t, dns_pred) = (Instant::now(), dns.get());
            crate::s3_strazca::cudzia_pred(&url.cesta).map_err(|_| "sieť")?; // H460 D7: odstup S3 aj pre plagáty
            let r = orchidea_siet::bazen::ziadaj(
                orchidea_siet::bazen::spolocny(),
                http::Metoda::Get,
                &url,
                &polia,
                None,
                &mut preloz,
                &n,
            );
            // H58: rozpis – TCP a TLS nového spojenia (siet), zvyšok po hlavičku je server
            let (tcp, tls) = http::casy_spojenia();
            let dns_teraz = dns.get() - dns_pred;
            self.casy.dns += dns_teraz;
            self.casy.tcp += tcp;
            self.casy.tls += tls;
            self.casy.server += t.elapsed().saturating_sub(dns_teraz + tcp + tls);
            let mut o = r.map_err(|_| "sieť")?;
            self.casy.stav = o.hlavicka.stav;
            let ra = crate::tempo::retry_after(o.hlavicka.pole("retry-after"));
            crate::s3_strazca::cudzia_po(&url.cesta, o.hlavicka.stav, ra);
            if o.znova {
                self.spojenia.1 += 1;
            } else {
                self.spojenia.0 += 1;
                // H56: sada nového spojenia TLS
                match o.sada {
                    Some(s) if s.je_chacha() => self.sady.0 += 1,
                    Some(_) => self.sady.1 += 1,
                    None => {}
                }
            }
            match (o.hlavicka.stav, o.hlavicka.pole("location")) {
                (200..=299, _) => {
                    let t = Instant::now();
                    let r = o.telo.cele(najviac).map_err(|_| "sieť");
                    self.casy.prenos += t.elapsed();
                    self.casy.bajtov += r.as_ref().map_or(0, Vec::len);
                    return r;
                }
                (301 | 302 | 303 | 307 | 308, Some(kam)) => {
                    let novy = url.spoj(kam).map_err(|_| "adresa")?;
                    // nikdy zo zabezpečeného na nezabezpečené
                    if url.zabezpecene && !novy.zabezpecene {
                        return Err("presmerovanie");
                    }
                    http::polia_po_presmerovani(&mut polia, &url, &novy);
                    url = novy;
                    o.telo.zahod_zvysok(ZVYSOK_TELA);
                }
                _ => {
                    // H60: odstup, o ktorý server žiada (429, 503)
                    self.casy.opakovat_po = crate::tempo::retry_after(o.hlavicka.pole("retry-after"));
                    // H72: chyba klienta (4xx okrem 404) – prečo (RFC 9457), bez adries
                    let stav = o.hlavicka.stav;
                    if (400..500).contains(&stav) && stav != 404 {
                        match o.telo.cele(PROBLEM_NAJVIAC) {
                            Ok(b) => self.problem = opis_problemu(stav, &b),
                            Err(_) => {
                                o.telo.zahod_zvysok(ZVYSOK_TELA);
                            }
                        }
                    } else {
                        o.telo.zahod_zvysok(ZVYSOK_TELA);
                    }
                    return Err("HTTP");
                }
            }
        }
        Err("presmerovanie")
    }
}

impl Stahovac for StahovacSiete {
    fn stiahni(
        &mut self,
        adresa: &str,
        najviac: usize,
        povolena: Option<fn(&str) -> bool>,
    ) -> Result<Vec<u8>, &'static str> {
        // JPEG najprv (RFC 9110 12.5.1): server, ktorý vie ten istý obrázok dať aj ako WebP/AVIF, pošle JPEG – ten sa
        // zmenší už pri dekódovaní (DCT 1/2–1/8, H42/H58), WebP/AVIF by sa dekódoval celý
        self.ziadaj(adresa, &[("Accept", PRIJIMA_OBRAZKY)], najviac, povolena, PRESMEROVANI)
    }

    fn ziadaj_api(
        &mut self,
        adresa: &str,
        polia: &[(&str, &str)],
        najviac: usize,
    ) -> Result<Vec<u8>, &'static str> {
        let mut p = vec![("Accept", "application/json")];
        p.extend_from_slice(polia);
        self.ziadaj(adresa, &p, najviac, None, 0)
    }

    fn spojenia(&mut self) -> (usize, usize) {
        std::mem::take(&mut self.spojenia)
    }

    fn sady_tls(&mut self) -> (usize, usize) {
        std::mem::take(&mut self.sady)
    }

    fn casy(&mut self) -> CasySiete {
        std::mem::take(&mut self.casy)
    }

    fn problem(&mut self) -> Option<String> {
        self.problem.take()
    }
}

// ---------------------------------------------------------------------------------------------------- Služba

/// Úloha vo fronte.
struct Uloha {
    skupina: Skupina,
    z: Ziadost,
    druh: Druh,
    pamat: String,
    od: Instant,
    /// H58: predčítanie – bez čakateľa, výsledok len do pamäte
    predcitanie: bool,
    /// H65: z karty do RAM vopred (len karta, pri pokoji a chlade – [`vopred_z_karty`]); vždy aj `predcitanie`
    vopred: bool,
}

impl Uloha {
    /// Meno súboru na karte.
    fn meno(&self) -> String {
        odtlacok_druhu(&self.pamat, self.druh)
    }
}

/// H65: z karty do RAM vopred – zoznam obrazovky (susedné rady, strana dole) alebo súbor karty (rozohriatie po
/// štarte Domova – v RAM pod menom súboru, [`kluc_suboru`]).
enum Vopred {
    Uloha(Uloha),
    Subor(String),
}

/// H65: kľúč RAM súboru karty načítaného vopred bez žiadosti (meno súboru – odtlačok; kľúč pamäte sa z neho
/// zistiť nedá). Kľúč pamäte nikdy nezačína `@`.
fn kluc_suboru(meno: &str) -> String {
    format!("@{meno}")
}

/// Čakateľ na plagát, ktorý sa práve sťahuje.
type Cakatel = (Skupina, String, Instant);

/// Pamäť dekódovaných plagátov v RAM (LRU podľa poradia použitia).
#[derive(Default)]
struct PamatRam {
    mapa: HashMap<String, (Plagat, u64)>,
    bajtov: usize,
    takt: u64,
    /// H65: kľúče načítané z karty vopred a ešte nedoručené (riadok dávky: „z karty – z toho vopred“)
    vopred: HashSet<String>,
    /// H65: počet súborov karty pod menom súboru ([`kluc_suboru`]) – bez nich sa meno súboru pri žiadosti nepočíta
    subory: usize,
}

impl PamatRam {
    fn daj(&mut self, k: &str) -> Option<Plagat> {
        self.takt += 1;
        let t = self.takt;
        self.mapa.get_mut(k).map(|(p, kedy)| {
            *kedy = t;
            p.clone()
        })
    }

    /// H65: [`PamatRam::daj`] a či bol z karty načítaný vopred (prvé doručenie – potom už bežne z RAM).
    fn daj_povod(&mut self, k: &str) -> Option<(Plagat, bool)> {
        let p = self.daj(k)?;
        Some((p, self.vopred.remove(k)))
    }

    /// H65: vyberie z pamäte (súbor karty prevezme kľúč pamäte žiadosti).
    fn vezmi(&mut self, k: &str) -> Option<Plagat> {
        let (p, _) = self.mapa.remove(k)?;
        self.bajtov -= p.body.len() * 4;
        self.vopred.remove(k);
        self.subory -= usize::from(k.starts_with('@'));
        Some(p)
    }

    /// H65: vloží plagát načítaný z karty vopred (LRU ako [`PamatRam::vloz`]).
    fn vloz_vopred(&mut self, k: String, p: Plagat, limit: usize) {
        self.vloz(k.clone(), p, limit);
        if self.mapa.contains_key(&k) {
            self.vopred.insert(k);
        }
    }

    /// H65: súbor karty načítaný vopred (pod menom súboru)?
    fn ma_subor(&self, meno: &str) -> bool {
        self.subory > 0 && self.mapa.contains_key(&kluc_suboru(meno))
    }

    /// Je v pamäti (bez zmeny poradia LRU).
    fn ma(&self, k: &str) -> bool {
        self.mapa.contains_key(k)
    }

    /// H60: kľúč toho istého obrázka (plagát) v inej šírke ([`najlepsia_sirka`]); `None` = nie je.
    fn ina_sirka(&self, obraz: &str, sirka: usize) -> Option<String> {
        let predpona = format!("{obraz}#");
        let kandidati = self.mapa.iter().filter_map(|(k, (p, _))| {
            let w = k.strip_prefix(&predpona)?;
            (!w.is_empty() && w.bytes().all(|b| b.is_ascii_digit())).then_some((p.w, k))
        });
        najlepsia_sirka(kandidati, sirka).cloned()
    }

    /// **H142:** kľúč toho istého loga v inom obdĺžniku ([`najlepsi_box`]); `None` = nie je.
    fn iny_box(&self, obraz: &str, ciel: (usize, usize)) -> Option<String> {
        let predpona = format!("{obraz}#L");
        let kandidati = self.mapa.keys().filter_map(|k| {
            let b = box_z_kluca(k.strip_prefix(&predpona)?)?;
            (b != ciel).then_some((b, k))
        });
        najlepsi_box(kandidati, ciel).cloned()
    }
}

/// H60: z obrázkov s danou šírkou ten, ktorý sa najlepšie hodí na `sirka`: najužší aspoň `sirka` široký (zmenší sa),
/// inak najširší s aspoň [`UZSI_ASPON_PROMILE`] šírky (kreslič ho o málo zväčší).
fn najlepsia_sirka<T>(kandidati: impl Iterator<Item = (usize, T)>, sirka: usize) -> Option<T> {
    let mut sirsi: Option<(usize, T)> = None;
    let mut uzsi: Option<(usize, T)> = None;
    for (w, x) in kandidati {
        if w >= sirka {
            if sirsi.as_ref().is_none_or(|(s, _)| w < *s) {
                sirsi = Some((w, x));
            }
        } else if w * 1000 >= sirka * UZSI_ASPON_PROMILE && uzsi.as_ref().is_none_or(|(s, _)| w > *s) {
            uzsi = Some((w, x));
        }
    }
    sirsi.or(uzsi).map(|(_, x)| x)
}

/// **H142:** z obdĺžnikov log (šírka, výška) ten, z ktorého sa logo pre obdĺžnik `ciel` urobí bez siete: najmenší,
/// ktorý `ciel` pokrýva (obe strany aspoň také – zmenší sa), inak najväčší s oboma stranami aspoň
/// [`UZSI_ASPON_PROMILE`] cieľa (logo o málo menšie, nezväčšuje sa).
fn najlepsi_box<T>(kandidati: impl Iterator<Item = ((usize, usize), T)>, ciel: (usize, usize)) -> Option<T> {
    let mut pokryva: Option<(usize, T)> = None;
    let mut skoro: Option<(usize, T)> = None;
    for ((w, h), x) in kandidati {
        let plocha = w * h;
        if w >= ciel.0 && h >= ciel.1 {
            if pokryva.as_ref().is_none_or(|(p, _)| plocha < *p) {
                pokryva = Some((plocha, x));
            }
        } else if w * 1000 >= ciel.0 * UZSI_ASPON_PROMILE
            && h * 1000 >= ciel.1 * UZSI_ASPON_PROMILE
            && skoro.as_ref().is_none_or(|(p, _)| plocha > *p)
        {
            skoro = Some((plocha, x));
        }
    }
    pokryva.or(skoro).map(|(_, x)| x)
}

/// H142: obdĺžnik loga z kľúča pamäte (`{obraz}#L128x64` bez predpony `{obraz}#L`).
fn box_z_kluca(zvysok: &str) -> Option<(usize, usize)> {
    let (w, h) = zvysok.split_once('x')?;
    let cislo =
        |t: &str| (!t.is_empty() && t.bytes().all(|b| b.is_ascii_digit())).then(|| t.parse().ok()).flatten();
    Some((cislo(w)?, cislo(h)?))
}

impl PamatRam {
    fn vloz(&mut self, k: String, p: Plagat, limit: usize) {
        self.takt += 1;
        self.bajtov += p.body.len() * 4;
        // H65: nový obsah kľúča – pôvod „vopred“ platí len pre [`PamatRam::vloz_vopred`]
        self.vopred.remove(&k);
        let subor = k.starts_with('@');
        match self.mapa.insert(k, (p, self.takt)) {
            Some((s, _)) => self.bajtov -= s.body.len() * 4,
            None => self.subory += usize::from(subor),
        }
        while self.bajtov > limit && self.mapa.len() > 1 {
            let Some(k) = self.mapa.iter().min_by_key(|(_, (_, t))| *t).map(|(k, _)| k.clone()) else {
                break;
            };
            self.vezmi(&k);
        }
    }
}

/// H58: jedna časť rozpisu – súčet, najdlhšie a počet.
#[derive(Default, Clone, Copy)]
struct Cast {
    spolu: Duration,
    najviac: Duration,
    pocet: u32,
}

impl Cast {
    fn pridaj(&mut self, d: Duration) {
        self.spolu += d;
        self.najviac = self.najviac.max(d);
        self.pocet += 1;
    }

    /// `meno priemer/najdlhšie` v ms (zaokrúhlené), `None` bez merania.
    fn text(&self, meno: &str) -> Option<String> {
        let ms = |d: Duration| (d.as_micros() + 500) / 1000;
        (self.pocet > 0).then(|| format!("{meno} {}/{}", ms(self.spolu / self.pocet), ms(self.najviac)))
    }
}

/// **H58: rozpis času dávky** po častiach (priemer/najdlhšie v ms) – čo brzdí, len čísla:
/// - `fronta` – od žiadosti obrazovky po začiatok práce na plagáte (čakanie na voľné vlákno),
/// - `dns`, `tcp`, `tls` – nové spojenie (na jedno stiahnutie; znovu použité spojenie z bazéna = 0),
/// - `server` – od odoslania požiadavky po hlavičku odpovede, `prenos` – telo (pri `https://` aj dešifrovanie)
///   a priemerná veľkosť v kB,
/// - `dekódovanie` (so zmenšením v DCT a prevodom do sRGB), `zmenšenie` (plošné) – obrázky zo siete,
/// - `karta` – čítanie zmenšeného plagátu z karty (H78: len bajty pod zámkom; podiel pripojenia a zoznamu),
/// - `zámok karty` – H78: ako dlho dávka čítania držala kartu (pripojenie, zoznam, čítanie – na dávku),
/// - `dekódovanie mimo zámku` – H78: dekódovanie plagátu z karty (už bez zámku karty),
/// - `prvý z karty` – H78: od začiatku dávky z karty (pred pripojením) po doručenie jej prvého plagátu,
/// - `doručenie` – odovzdanie obrazovke (správa do slučky obrazovky),
/// - `kódovanie` – zmenšený JPEG (logo PNG) pre kartu, už po doručení,
/// - `zápis` – zápis jedného súboru na kartu (dávka, keď je fronta prázdna – môže padnúť do riadku ďalšej dávky),
/// - `vopred` – H65: čítanie a dekódovanie jedného plagátu z karty do RAM vopred (pri pokoji, nikto nečaká).
#[derive(Default)]
struct Rozpis {
    vopred: Cast,
    fronta: Cast,
    dns: Cast,
    tcp: Cast,
    tls: Cast,
    server: Cast,
    prenos: Cast,
    bajtov: u64,
    dekodovanie: Cast,
    zmensenie: Cast,
    karta: Cast,
    /// **H78:** zámok karty na dávku čítania (pripojenie, zoznam, čítanie bajtov), dekódovanie plagátu z karty mimo
    /// zámku, od začiatku dávky po prvý doručený plagát
    zamok_karty: Cast,
    dekodovanie_karty: Cast,
    prvy_z_karty: Cast,
    dorucenie: Cast,
    kodovanie: Cast,
    zapis: Cast,
}

impl Rozpis {
    fn siet(&mut self, c: &CasySiete) {
        self.dns.pridaj(c.dns);
        self.tcp.pridaj(c.tcp);
        self.tls.pridaj(c.tls);
        self.server.pridaj(c.server);
        if c.bajtov > 0 {
            self.prenos.pridaj(c.prenos);
            self.bajtov += c.bajtov as u64;
        }
    }

    fn text(&self) -> Option<String> {
        let casti: Vec<String> = [
            self.fronta.text("fronta"),
            self.dns.text("dns"),
            self.tcp.text("tcp"),
            self.tls.text("tls"),
            self.server.text("server"),
            self.prenos.text("prenos").map(|t| {
                let kb = self.bajtov / u64::from(self.prenos.pocet.max(1)) / 1024;
                format!("{t} ({kb} kB)")
            }),
            self.dekodovanie.text("dekódovanie"),
            self.zmensenie.text("zmenšenie"),
            self.karta.text("karta"),
            // H78: dávka z karty – zámok (len čítanie), dekódovanie mimo zámku, prvý doručený od začiatku dávky
            self.zamok_karty.text("zámok karty"),
            self.dekodovanie_karty.text("dekódovanie mimo zámku"),
            self.prvy_z_karty.text("prvý z karty"),
            self.dorucenie.text("doručenie"),
            self.kodovanie.text("kódovanie"),
            self.zapis.text("zápis"),
            self.vopred.text("vopred"),
        ]
        .into_iter()
        .flatten()
        .collect();
        (!casti.is_empty()).then(|| format!("rozpis ms (priemer/najdlhšie): {}", casti.join(", ")))
    }
}

/// Štatistika jednej dávky (od prvej žiadosti po prázdnu frontu) – do záznamu len počty a časy.
#[derive(Default)]
struct Statistika {
    siet: usize,
    /// H511: zo servera zberača v domácej sieti
    doma: usize,
    karta: usize,
    ram: usize,
    chyby: usize,
    ms_spolu: u128,
    ms_najviac: u128,
    /// z toho logá (H45)
    loga: usize,
    /// H54: spojenia sťahovačov – nové a znovu použité z bazéna
    spojenia_nove: usize,
    spojenia_znova: usize,
    /// H56: nové spojenia TLS podľa sady zvolenej serverom
    tls_chacha: usize,
    tls_aes: usize,
    /// H58: predčítané (len do pamäte)
    predcitane: usize,
    /// H58: prvá adresa (zmenšený obrázok servera) nešla, ďalšia áno – počet a posledný dôvod
    prva_nejde: usize,
    prva_dovod: String,
    /// H58: rozpis času po častiach
    rozpis: Rozpis,
    /// H60: z pamäti (RAM, karta) v inej šírke – bez siete
    ina_sirka: usize,
    /// H60: odložené (server žiada odstup – 429, 503); skúsia sa, keď ich obrazovka znova zažiada
    odlozene: usize,
    /// H64: otázky na API TMDB, výsledky titulov (cs, sk, en, originál), bez vhodného plagátu, API nejde, z registra
    api: usize,
    api_jazyk: [usize; 4],
    api_ziadny: usize,
    api_nejde: usize,
    z_registra: usize,
    /// H65: z toho `karta` doručené hneď z RAM, lebo sa z karty načítali vopred (H58, H65)
    karta_vopred: usize,
    /// H65: z karty do RAM vopred načítané (pri pokoji a chlade; nikto nečakal)
    vopred_nacitane: usize,
    /// H65: vopred zahodené – krabička teplá (pod cieľom strážcu menej ako 3 °C)
    vopred_teplo: usize,
    /// H72: predčítanie (H58, sieť) zahodené – krabička teplá (pod cieľom strážcu menej ako 3 °C)
    predcitanie_teplo: usize,
    /// H72: najvyššia teplota prečítaná počas dávky (°C) – rozhoduje o predčítaní a počte vlákien
    teplota_najviac: Option<f64>,
    /// H72: chyba vlákna (panika) – úloha vynechaná, vlákno pracuje ďalej
    paniky: usize,
    /// **H72 – logá staníc** (riadok `TV IPTV logá: …`): z karty, zo siete, z RAM; čakanie od zoznamu obrazovky po
    /// doručenie (súčet, najdlhšie, počet); chyby 404 (z toho zapamätané – bez žiadosti) a iné
    loga_karta: usize,
    loga_siet: usize,
    loga_ram: usize,
    loga_cakanie: Duration,
    loga_cakanie_max: Duration,
    loga_cakani: usize,
    loga_404: usize,
    loga_404_zname: usize,
    loga_ine: usize,
    /// **H72:** v teple práca CPU po jednom – koľkokrát vlákno čakalo na bránu a ako dlho spolu
    brana_cakani: usize,
    brana_cakanie: Duration,
    /// **H78:** dekódovania z karty, keď vlákno držalo kartu (zámok) – má byť 0
    pod_zamkom: usize,
    /// **H78:** dávky z karty cez držaný oddiel (bez zámku a pripájania) a nové držania (pripojenia na obrazovku)
    z_drzanej: usize,
    drzani: usize,
    /// **H142:** čakanie doručených plagátov (ms od zoznamu obrazovky po doručenie – doručené hneď z RAM v zozname sa
    /// nepridávajú, dopočítajú sa ako 0) a dekódovanie (zo siete aj z karty) – percentily do riadku `PLAGATY`
    cakania_ms: Vec<u32>,
    dekod_ms: Vec<u32>,
    /// **H142:** vlákno zobudené časovačom, hoci práca čakala a mohlo ju vziať (stratené zobudenie – má byť 0)
    zobudene_casom: usize,
    /// **H147:** obrázky S3 zo siete ako náhľad servera (adresa s `w=` – WebP) – pole `nahlad=` riadku `PLAGATY`
    nahlady: usize,
}

/// H142: najviac vzoriek čakania a dekódovania v jednej dávke (percentily – pamäť ohraničená).
const NAJVIAC_VZORIEK: usize = 4096;

/// **H142:** percentil `p` (najbližšie poradie) z `v` a `nul` ďalších núl; `None` bez vzoriek.
fn percentil(v: &[u32], nul: usize, p: usize) -> Option<u32> {
    let n = v.len() + nul;
    if n == 0 {
        return None;
    }
    let poradie = (p * n).div_ceil(100).clamp(1, n);
    Some(if poradie <= nul { 0 } else { v[poradie - nul - 1] })
}

/// H142: `p50/p95` v ms, bez vzoriek `-/-` (`v` zoradené).
fn text_percentilov(v: &[u32], nul: usize) -> String {
    match (percentil(v, nul, 50), percentil(v, nul, 95)) {
        (Some(a), Some(b)) => format!("{a}/{b}"),
        _ => "-/-".to_string(),
    }
}

impl Statistika {
    /// **H142 – krátky riadok dávky (raz za obrazovku)** – len počty a ms, bez adries a mien:
    /// `PLAGATY nacitanych=30 z_pamate=9 z_karty=9 zo_siete=21 loga=0 cakanie_ms_p50/p95=1600/4600
    /// dekod_ms_p50/p95=137/442 chyb=2 nahlad=ano`; `z_pamate` = z RAM a z karty. **H147:** `nahlad=ano` = aspoň
    /// jeden obrázok S3 prišiel zo siete ako náhľad servera (`?w=`, WebP), `nie` = žiadny (originály, alebo nič zo
    /// siete). `None` = nič doručené ani chybné.
    fn riadok_kratky(&self) -> Option<String> {
        let n = self.pocet();
        if n + self.chyby == 0 {
            return None;
        }
        let mut c = self.cakania_ms.clone();
        c.sort_unstable();
        let mut d = self.dekod_ms.clone();
        d.sort_unstable();
        let mut r = format!(
            "PLAGATY nacitanych={n} z_pamate={} z_karty={} zo_siete={} loga={} cakanie_ms_p50/p95={} \
             dekod_ms_p50/p95={} chyb={} nahlad={}",
            self.ram + self.karta,
            self.karta,
            self.siet,
            self.loga,
            text_percentilov(&c, n.saturating_sub(c.len())),
            text_percentilov(&d, 0),
            self.chyby,
            if self.nahlady > 0 { "ano" } else { "nie" }
        );
        if self.zobudene_casom > 0 {
            r += &format!(" zobudene_casom={}", self.zobudene_casom);
        }
        Some(r)
    }

    /// H142: vzorka dekódovania (zo siete aj z karty).
    fn dekodovane(&mut self, d: Duration) {
        if self.dekod_ms.len() < NAJVIAC_VZORIEK {
            self.dekod_ms.push(d.as_millis().min(u32::MAX as u128) as u32);
        }
    }

    /// **H72:** riadok log staníc (len čísla) – `None`, keď dávka nemala logo.
    fn riadok_log(&self) -> Option<String> {
        let chyb = self.loga_404 + self.loga_ine;
        (self.loga_karta + self.loga_siet + self.loga_ram + chyb > 0).then(|| {
            let ms = |d: Duration| d.as_millis();
            let mut r = format!(
                "TV IPTV logá: z karty {}, zo siete {}, čakanie priemer {} ms / max {} ms, chýb {chyb} (404 {}, iné {})",
                self.loga_karta,
                self.loga_siet,
                ms(self.loga_cakanie) / self.loga_cakani.max(1) as u128,
                ms(self.loga_cakanie_max),
                self.loga_404,
                self.loga_ine
            );
            if self.loga_404_zname > 0 {
                r += &format!("; z toho 404 zapamätané (bez žiadosti) {}", self.loga_404_zname);
            }
            if self.loga_ram > 0 {
                r += &format!("; z RAM {}", self.loga_ram);
            }
            r
        })
    }

    fn dorucene(&mut self, od: Instant) {
        let ms = od.elapsed().as_millis();
        self.ms_spolu += ms;
        self.ms_najviac = self.ms_najviac.max(ms);
        // H142: percentily čakania (riadok `PLAGATY`)
        if self.cakania_ms.len() < NAJVIAC_VZORIEK {
            self.cakania_ms.push(ms.min(u32::MAX as u128) as u32);
        }
    }

    fn pocet(&self) -> usize {
        self.siet + self.karta + self.ram + self.doma
    }

    /// H65: dávka len z karty do RAM vopred (nič doručené) – riadok až keď vopred skončí.
    fn len_vopred(&self) -> bool {
        self.pocet() + self.chyby + self.predcitane + self.odlozene + self.api == 0
    }

    /// H72: je čo zapísať (riadok dávky nie je prázdny)?
    fn je_co(&self) -> bool {
        let vopred = self.vopred_nacitane + self.vopred_teplo;
        // H72: aj len zahodené predčítanie v teple a chyba vlákna
        let ine = self.predcitanie_teplo + self.paniky;
        self.pocet() + self.chyby + self.predcitane + self.odlozene + self.api + vopred + ine > 0
    }

    fn riadok(&self) -> Option<String> {
        let n = self.pocet();
        self.je_co().then(|| {
            // H65: odkiaľ – z RAM, z karty (z toho načítané vopred), zo siete; len čísla
            let mut r = format!(
                "plagáty: {n} ks (z RAM {}, z karty {} (z toho vopred {}){}, zo siete {}{}{}), priemer {} ms, \
                 najdlhšie {} ms{}{}",
                self.ram,
                self.karta,
                self.karta_vopred,
                if self.doma > 0 { format!(", zo servera doma {}", self.doma) } else { String::new() },
                self.siet,
                if self.chyby > 0 { format!(", chyby {}", self.chyby) } else { String::new() },
                if self.loga > 0 { format!("; z toho logá {}", self.loga) } else { String::new() },
                self.ms_spolu / n.max(1) as u128,
                self.ms_najviac,
                // H54: účinok trvalých spojení (len počty)
                if self.spojenia_nove + self.spojenia_znova > 0 {
                    format!("; spojenia nové {}, znova {}", self.spojenia_nove, self.spojenia_znova)
                } else {
                    String::new()
                },
                // H56: sady TLS, ktoré zvolili servery, a cesta AES-GCM (inštrukcie procesora alebo softvér)
                if self.tls_chacha + self.tls_aes > 0 {
                    format!(
                        "; TLS chacha {}, aes {} (AES {})",
                        self.tls_chacha,
                        self.tls_aes,
                        if orchidea_kryptografia::aes::Cesta::zistena().hardver() { "hw" } else { "soft" }
                    )
                } else {
                    String::new()
                }
            );
            if self.predcitane > 0 {
                r += &format!("; predčítané {}", self.predcitane);
            }
            // H65: z karty do RAM vopred (pri pokoji a chlade) a zahodené v teple
            if self.vopred_nacitane > 0 {
                r += &format!("; z karty vopred do RAM {}", self.vopred_nacitane);
            }
            if self.vopred_teplo > 0 {
                r += &format!("; vopred zahodené v teple {}", self.vopred_teplo);
            }
            // H72: predčítanie zo siete zahodené v teple, najvyššia teplota dávky, chyby vlákna
            if self.predcitanie_teplo > 0 {
                r += &format!("; predčítanie zahodené v teple {}", self.predcitanie_teplo);
            }
            if let Some(t) = self.teplota_najviac {
                r += &format!("; teplota najviac {} °C", format!("{t:.1}").replace('.', ","));
            }
            if self.paniky > 0 {
                r += &format!("; chyby vlákna (panika) {}", self.paniky);
            }
            if self.pod_zamkom > 0 {
                r += &format!("; dekódovanie z karty pod zámkom {}", self.pod_zamkom);
            }
            // H78: karta držaná počas obrazovky – koľko dávok bez pripájania, koľkokrát sa pripojila
            if self.z_drzanej + self.drzani > 0 {
                r += &format!("; karta držaná – dávky bez pripojenia {}, pripojení {}", self.z_drzanej, self.drzani);
            }
            // H72: v teple sťahovanie súbežne, dekódovanie a kódovanie po jednom
            if self.brana_cakani > 0 {
                r += &format!(
                    "; v teple CPU po jednom – čakalo {}×, priemer {} ms",
                    self.brana_cakani,
                    self.brana_cakanie.as_millis() / self.brana_cakani as u128
                );
            }
            if self.ina_sirka > 0 {
                r += &format!("; z inej šírky {}", self.ina_sirka);
            }
            if self.odlozene > 0 {
                r += &format!("; odložené {} (server žiada odstup)", self.odlozene);
            }
            if self.prva_nejde > 0 {
                r += &format!("; zmenšené zo servera nejdú {} ({})", self.prva_nejde, self.prva_dovod);
            }
            // H64: výber plagátu podľa jazyka – len počty
            if self.api + self.api_nejde + self.z_registra > 0 {
                let [cs, sk, en, orig] = self.api_jazyk;
                r += &format!(
                    "; jazyk TMDB: otázky API {} – cs {cs}, sk {sk}, en {en}, originál {orig}, bez vhodného {}{}; \
                     z registra {}",
                    self.api,
                    self.api_ziadny,
                    if self.api_nejde > 0 { format!("; API nejde {}", self.api_nejde) } else { String::new() },
                    self.z_registra
                );
            }
            if let Some(t) = self.rozpis.text() {
                r += "; ";
                r += &t;
            }
            r
        })
    }
}

/// Stav pamäte na karte.
#[derive(Default)]
struct StavKarty {
    /// **H72:** logá, ktoré server nemá (404, 410): odtlačok adresy ([`kluc_neexistujuceho`]) → kedy; v `STAV.TXT`
    /// [`NEEXISTUJE_PLATI`]
    neexistuju: HashMap<u64, SystemTime>,
    /// H72: nové chýbajúce logo – stav na kartu aj bez súboru na zápis
    neexistuju_zapisat: bool,
    /// súbory na karte: meno → (bajty, čas posledného použitia – H60; na karte čas zmeny súboru); `None` = ešte
    /// nečítané
    index: Option<HashMap<String, (u64, SystemTime)>>,
    /// zmenšené JPEG na zápis (meno, bajty)
    na_zapis: Vec<(String, Vec<u8>)>,
    /// **H72:** stiahnuté obrázky na kódovanie pre kartu (meno, logo, body) – kóduje sa až pri zápise (fronta
    /// prázdna), nie medzi dvoma viditeľnými plagátmi; najviac [`ZAPIS_PO`], potom hneď ako doteraz
    na_kodovanie: Vec<(String, bool, Plagat)>,
    /// **H149 D1:** práve niektoré vlákno kóduje a zapisuje na kartu – najviac jedno naraz ([`vezmi_zapis`],
    /// [`ZapisBezi`]); ostatné medzitým berú viditeľné plagáty
    zapis_bezi: bool,
    /// karta nejde – do konca behu bez nej; H489: zaneprázdnená len do `znova` ([`karta_znova`])
    vypnuta: bool,
    znova: Option<Instant>,
    /// **H152 (nález H150 D3):** koniec procesu – termín [`Plagaty::dopis`]; platí pre každý zápis na kartu (aj
    /// vlákna služby, ktorý práve beží) do konca procesu – žiadny zápis po ňom (SIGTERM / koniec procesu počas
    /// `fs::write` by nechal neúplný súbor)
    termin_konca: Option<Instant>,
    /// **H158 (nález H157 D3):** koniec procesu sa začal ([`Plagaty::dopis`]) – nový zápis na kartu (vlákno služby,
    /// vlákno, ktoré doručilo plagát, údržba) už nezačne, ani pred termínom; zápis, ktorý už beží, zastaví termín
    koniec_procesu: bool,
    /// H152: priemerný zápis jedného súboru na kartu z posledného zápisu (odhad pri termíne – koľko kódovať)
    odhad_zapisu: Option<Duration>,
    /// H60: šírky plagátov, ktoré sú (boli) na karte – na hľadanie toho istého obrázka v inej šírke
    sirky: BTreeSet<usize>,
    /// **H142:** obdĺžniky log (šírka, výška), ktoré sú (boli) na karte – to isté logo v inom obdĺžniku (iný pohľad
    /// IPTV, iné rozloženie po novej verzii) z karty bez siete; v `STAV.TXT` riadok `loga 128x64 96x54`
    boxy_log: BTreeSet<(usize, usize)>,
    /// H60: použité súbory, ktorých čas použitia na karte treba obnoviť (pri ďalšom zápise alebo údržbe)
    pouzite: HashSet<String>,
    /// H60: stav (šírky, prvé adresy) sa zmenil – zapíše sa pri ďalšom pripojení na zápis
    stav_zmeneny: bool,
    /// H60: posledná údržba (zo `STAV.TXT`); `None` = ešte nebola
    udrzba: Option<SystemTime>,
    /// H60: údržba čaká na nečinnosť (prázdnu frontu)
    udrzba_caka: bool,
    /// H60: kedy bola údržba v tomto behu
    udrzba_v_behu: Option<Instant>,
    /// H60: málo miesta na oddiele už hlásené (raz za beh)
    plna_hlasena: bool,
    /// H60: starý `PLAGATY/` na 1. oddiele už vybavený (raz za beh)
    stary_hotovo: bool,
    /// H63: veľkosť oddielu v bajtoch (z toho istého `statvfs` ako voľné miesto pri zápise a údržbe – nič navyše);
    /// `None` = ešte nezistená
    velkost: Option<u64>,
    /// H63: zásahy z karty od predošlej údržby podľa veku (koše [`KOSE_VEKU_DNI`], posledný nad 120 d) – v `STAV.TXT`
    /// (zapíše sa s najbližším zápisom na kartu, bez pripojenia navyše)
    vek_zasahov: [u64; 6],
    /// H63: stiahnuté zo siete znova po zmazaní pre vek (od predošlej údržby)
    znova_stiahnute: u64,
    /// H63: mená súborov zmazaných pre vek za posledných 30 dní → kedy (`ZMAZANE.TXT`, píše sa len pri údržbe)
    zmazane_pre_vek: HashMap<String, SystemTime>,
    /// H63: zoznam zmazaných sa zmenil – zapíše sa pri údržbe
    zmazane_zmenene: bool,
    /// H65: úvod skupín – plagáty viditeľné po otvorení obrazovky (S3 domov …): skupina → (kedy, mená súborov);
    /// v `STAV.TXT` (zapíše sa s najbližším zápisom na kartu), rozohriatie po štarte ich načíta najprv
    uvod: BTreeMap<String, (SystemTime, Vec<String>)>,
    /// **H78:** súbory, ktoré sa po čítaní nedali dekódovať (mimo zámku) – zmažú sa pri najbližšom otvorení karty
    chybne: Vec<String>,
}

/// H63: kôš veku zásahu z karty: index v [`KOSE_VEKU_DNI`] (vek ≤ toľko dní), inak posledný (nad 120 d).
fn kos_veku(vek: Duration) -> usize {
    KOSE_VEKU_DNI.iter().position(|&d| vek <= Duration::from_secs(d * 86_400)).unwrap_or(KOSE_VEKU_DNI.len())
}

/// H63: štatistika veku zásahov do riadka údržby – len čísla.
fn opis_zasahov(kose: &[u64; 6], znova: u64) -> String {
    let mut t = String::from("zásahy z karty podľa veku: ");
    for (i, d) in KOSE_VEKU_DNI.iter().enumerate() {
        t += &format!("{}≤{d} d {}", if i > 0 { ", " } else { "" }, kose[i]);
    }
    if kose[KOSE_VEKU_DNI.len()] > 0 {
        t += &format!(", nad {} d {}", KOSE_VEKU_DNI[KOSE_VEKU_DNI.len() - 1], kose[KOSE_VEKU_DNI.len()]);
    }
    t + &format!("; znova stiahnuté po zmazaní {znova}")
}

/// H63: zásah z karty – vek od posledného použitia (čas v indexe pred obnovou) do koša; len s časom zo siete.
fn zasah_z_karty(k: &mut StavKarty, meno: &str, teraz: Option<SystemTime>) {
    let Some(teraz) = teraz else { return };
    if let Some((_, t)) = k.index.as_ref().and_then(|ix| ix.get(meno)) {
        k.vek_zasahov[kos_veku(teraz.duration_since(*t).unwrap_or(Duration::ZERO))] += 1;
        k.stav_zmeneny = true;
    }
}

/// H63: obrázok úlohy stiahnutý zo siete – ak bol (v niektorej šírke) zmazaný pre vek, započíta sa „znova
/// stiahnuté“ (raz). Odtlačky sa počítajú len keď zoznam nie je prázdny.
fn stiahnuty_znova(k: &mut StavKarty, u: &Uloha) {
    if k.zmazane_pre_vek.is_empty() {
        return;
    }
    let mut mena = vec![u.meno()];
    if !u.druh.je_logo() {
        let obraz = u.z.obraz(u.druh);
        mena.extend(k.sirky.iter().map(|&w| odtlacok_druhu(&kluc_pamate(&obraz, u.druh, w), u.druh)));
    }
    let mut bol = false;
    for m in mena {
        bol |= k.zmazane_pre_vek.remove(&m).is_some();
    }
    if bol {
        k.znova_stiahnute += 1;
        k.zmazane_zmenene = true;
        k.stav_zmeneny = true;
    }
}

/// H63: mená zmazané pre vek do zoznamu (čas zo siete); staršie ako [`ZMAZANE_PAMATAJ`] preč, najviac
/// [`NAJVIAC_ZMAZANYCH`] najnovších.
fn pridaj_zmazane(k: &mut StavKarty, mena: &[String], teraz: SystemTime) {
    let pred = k.zmazane_pre_vek.len();
    k.zmazane_pre_vek.retain(|_, t| teraz.duration_since(*t).map_or(true, |d| d <= ZMAZANE_PAMATAJ));
    let mut zmena = k.zmazane_pre_vek.len() != pred;
    for m in mena {
        zmena |= k.zmazane_pre_vek.insert(m.clone(), teraz).is_none();
    }
    if k.zmazane_pre_vek.len() > NAJVIAC_ZMAZANYCH {
        let mut podla_casu: Vec<(SystemTime, String)> =
            k.zmazane_pre_vek.iter().map(|(m, t)| (*t, m.clone())).collect();
        podla_casu.sort();
        for (_, m) in &podla_casu[..podla_casu.len() - NAJVIAC_ZMAZANYCH] {
            k.zmazane_pre_vek.remove(m);
        }
        zmena = true;
    }
    k.zmazane_zmenene |= zmena;
}

/// H63: prečíta `ZMAZANE.TXT` (iná verzia, cudzie alebo poškodené riadky sa preskočia).
fn citaj_zmazane(p: &Path) -> HashMap<String, SystemTime> {
    let Ok(t) = fs::read_to_string(p) else { return HashMap::new() };
    let mut riadky = t.lines();
    if riadky.next().map(str::trim) != Some(HLAVICKA_ZMAZANYCH) {
        return HashMap::new();
    }
    riadky
        .filter_map(|r| {
            let (m, s) = r.trim().split_once(' ')?;
            let s = s.parse::<u64>().ok()?;
            je_odtlacok(m).then(|| (m.to_string(), SystemTime::UNIX_EPOCH + Duration::from_secs(s)))
        })
        .take(NAJVIAC_ZMAZANYCH)
        .collect()
}

/// H63: text `ZMAZANE.TXT` (mená a čas zmazania, zoradené).
fn text_zmazanych(z: &HashMap<String, SystemTime>) -> String {
    let mut r: Vec<String> = z.iter().map(|(m, t)| format!("{m} {}\n", sekundy(*t))).collect();
    r.sort();
    format!("{HLAVICKA_ZMAZANYCH}\n{}", r.concat())
}

/// H58: prvá adresa skupiny – zlyhaní po sebe (a úspechov ďalšej) a či sa už preskakuje. H60: kedy sa rozhodlo
/// a prečo (do stavu na karte – platí [`PLATNOST_PRVEJ`]).
#[derive(Default, Clone)]
struct PrvaAdresa {
    zlyhani: u32,
    preskocit: bool,
    od: Option<SystemTime>,
    dovod: String,
}

struct Stav {
    fronta: VecDeque<Uloha>,
    /// H58: predčítanie – až po prázdnej fronte, len keď krabička nie je teplá
    predcitanie: VecDeque<Uloha>,
    bezi: HashMap<String, Vec<Cakatel>>,
    zlyhane: HashSet<String>,
    ram: PamatRam,
    /// H45: logá vo vlastnej pamäti (plagáty ich nevytlačia)
    ram_log: PamatRam,
    dorucenie: HashMap<Skupina, Dorucenie>,
    karta: StavKarty,
    stat: Statistika,
    /// vlákna, ktoré práve pracujú (sťahujú, čítajú kartu)
    pracuje: usize,
    /// H58: prvá adresa skupín (zmenšený obrázok servera); H60: kľúč „skupina odtlačok servera“ ([`kluc_prvej`])
    prva: HashMap<String, PrvaAdresa>,
    /// H60: odstup serverov plagátov po 429/503 (odtlačok servera → dokedy, ďalší odstup)
    odstup: HashMap<u64, (Instant, Duration)>,
    /// H58: posledná prečítaná teplota (kedy, °C)
    teplota: Option<(Instant, Option<f64>)>,
    /// H64: tituly, na ktoré sa práve pýta API (súbežné vlákno s tým istým titulom počká – jedna otázka na titul)
    api_bezi: HashSet<(bool, u64)>,
    /// H64: odtlačok kľúča TMDB, ktorý API odmietlo (401) – do nového kľúča plagáty ako pred H64
    api_neplatny: Option<u64>,
    /// H64: výber zapísaný do pamäte výberu – uloží sa na konci dávky
    vyber_zmeneny: bool,
    /// H65: z karty do RAM vopred – len pri pokoji a chlade, keď nič iné nebeží ([`vopred_z_karty`])
    vopred: VecDeque<Vopred>,
    /// H65: rozohriatie po štarte Domova – (nie skôr ako, pokoj od posledného klávesu); `None` = nie je / hotové
    rozohriatie: Option<(Instant, Duration)>,
    /// H65: pokoj (bez klávesu) pred vopred – v prevádzke [`POKOJ_VOPRED`]
    pokoj: Duration,
    /// H65: jedno vlákno čaká s časovačom na pokoj (ostatné bez časovača)
    vopred_budik: bool,
    /// H65: zvyšok RAM (bajty) pre súbory rozohriatia po štarte – polovica limitu plagátov
    rozpocet_rozohriatia: usize,
    /// H65: obrazovku má prehrávač (film) – z karty vopred nič ([`Plagaty::obrazovka`])
    bez_obrazovky: bool,
    /// H65: úvod obrazovky – skupina otvorená ([`Plagaty::otvorena`]) → začiatok okna (prvý zoznam); `None` = ešte
    /// žiadny zoznam
    uvod_zber: HashMap<Skupina, Option<Instant>>,
    /// H65: okno úvodu – v prevádzke [`UVOD_OKNO`]
    uvod_okno: Duration,
    /// H72: začiatok okna riadku dávky (priebežný riadok najviac raz za `riadok_kazdych`)
    riadok_od: Instant,
    /// H72: priebežný riadok dávky – v prevádzke [`RIADOK_PRIEBEZNE`]
    riadok_kazdych: Duration,
    /// H72: rozohriatie po štarte odložené pre teplo – riadok len raz
    rozohriatie_odlozene: bool,
    /// **H72:** logá po dočasnej chybe (kľúč zlyhania → kedy) – znova najskôr po [`DOCASNA_ZNOVA`]
    docasne: HashMap<String, Instant>,
    /// **H72:** krabička na cieli strážcu – práca CPU (dekódovanie, kódovanie) po jednom ([`brana_cpu`])
    cpu_po_jednom: bool,
    /// **H78:** plagáty prečítané z karty, ktoré čakajú na dekódovanie mimo zámku karty – vezme ich ktorékoľvek voľné
    /// vlákno (pred frontou; v teple ich vlákno dávky dekóduje samo po jednom)
    z_karty: VecDeque<ZKarty>,
    /// **H78:** oddiel karty držaný počas obrazovky ([`DrzanaKarta`]) – čítanie bez zámku a bez pripájania
    drzana: Option<Arc<DrzanaKarta>>,
    /// H78: posledné čítanie cez držaný oddiel (uvoľní sa po `drzanie_necinnost` bez čítania)
    drzana_pouzita: Instant,
    /// H78: v prevádzke [`DRZANIE_NECINNOST`]
    drzanie_necinnost: Duration,
    /// H78: uvoľniť hneď (zatvorená obrazovka, film) – urobí to vlákno služby (zápis na kartu nie v slučke obrazovky)
    drzanie_uvolnit: bool,
    /// H78: držanie nejde (pripojenie, `/proc`) – do konca behu ako doteraz (riadok raz)
    drzanie_nejde: bool,
    /// **H88:** vlákna, ktoré už vzali úlohu z fronty, ale ešte si nezostavili dávku karty ([`zacni`]) – kým nejaké
    /// je, ďalšie vlákno z fronty neberie (inak mu vezme nasledujúce plagáty obrazovky a viditeľný prvý ostane sám
    /// v dávke za ostatnými – CI 8. 12.: k0 doručený posledný)
    vybera: usize,
    koniec: bool,
}

/// H58: teplota krabičky pre chladnú prácu služby: pri cieli strážcu bez predčítania; H72: práca CPU po jednom
/// ([`brana_cpu`] – sťahovanie súbežne; predtým len jedno vlákno).
pub struct Teplo {
    /// aktuálna teplota v °C (`None` = nevie sa)
    pub citaj: Box<dyn Fn() -> Option<f64> + Send + Sync>,
    /// cieľ strážcu (`strazca::Profil::ciel`)
    pub ciel: f64,
}

impl Teplo {
    /// Bez merania teploty (skúšky) – bez obmedzenia.
    #[cfg(test)]
    pub fn ziadne() -> Teplo {
        Teplo { citaj: Box::new(|| None), ciel: f64::INFINITY }
    }

    /// Krabička: čidlo jadra (`thermal_zone0`) a cieľ strážcu podľa modelu.
    pub fn krabicky() -> Teplo {
        let model = fs::read_to_string("/proc/device-tree/model").unwrap_or_default();
        Teplo {
            citaj: Box::new(|| crate::nastavenia_tv::teplota(Path::new("/")).map(f64::from)),
            ciel: crate::strazca::Profil::pre_model(&model).ciel,
        }
    }
}

impl Teplo {
    /// **H287:** predchladenie – správca systému drží prácu na pozadí (po filme, pri detaile filmu). Platí len pre
    /// prácu, ktorú nikto nečaká (z karty do RAM vopred, rozohriatie); viditeľné plagáty a predčítanie zo siete
    /// (slúži prehliadaniu) nie. Skúšky bez súboru správcu.
    fn predchladenie(&self) -> bool {
        !cfg!(test) && crate::predchladenie::drzi()
    }
}

impl std::fmt::Debug for Teplo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Teplo(cieľ {} °C)", self.ciel)
    }
}

struct Vnutro {
    stav: Mutex<Stav>,
    zmena: Condvar,
    stahovac: VytvorStahovac,
    karta: Option<Box<dyn MiestoS3 + Send + Sync>>,
    zaznam: Box<dyn Fn(String) + Send + Sync>,
    /// limity RAM a karty; H63: na 2. oddiele karta len záloha, kým veľkosť oddielu nie je známa ([`limity_karty`])
    limity: LimityPamate,
    /// H58: počet vlákien služby a teplota
    vlakien: usize,
    teplo: Teplo,
    /// H60: 2. oddiel – súbory v 16 podpriečinkoch `0`–`f`; H63: limity karty v percentách veľkosti oddielu
    rozdelene: bool,
    /// H60: čas pre vek súborov na karte (v prevádzke len čas zo siete – inak sa vek neposudzuje)
    hodiny: fn() -> Option<SystemTime>,
    /// H63: veľkosť a voľné miesto oddielu (`statvfs`; v skúškach falošný zdroj)
    oddiel: MiestoOddielu,
    /// H60: zmaže starý `PLAGATY/` na 1. oddiele (pri údržbe po prechode na 2. oddiel) – počet zmazaných súborov
    stary: Option<ZmazStary>,
    /// H78: oddiel karty sa drží pripojený počas obrazovky ([`KartaPlagatov::drzat`])
    drzat_pripojene: bool,
    /// H64: výber plagátu podľa jazyka (kľúč TMDB, register) – nastaví sa raz po spustení
    vyber: OnceLock<VyberJazyka>,
    /// H511: server zberača v domácej sieti – pýta sa pred internetom; nastaví sa raz po spustení
    doma: OnceLock<crate::plagaty_doma::Doma>,
    /// H65: začiatok služby, posledný kláves ovládača (ms od začiatku + 1; 0 = ešte žiadny) a počet klávesov – bez
    /// zámku, vlákno tlačidiel ich len zapíše
    od: Instant,
    klaves: AtomicU64,
    klavesov: AtomicU64,
    /// **H72:** brána práce CPU v teple ([`brana_cpu`]); koľko vlákien práve robí prácu CPU a najviac naraz
    cpu: Mutex<()>,
    cpu_bezi: AtomicU64,
    cpu_najviac: AtomicU64,
    /// **H142:** čo práve robí každé vlákno služby a odkedy ([`faza`]) – priebežný riadok dávky ukáže najdlhšie
    /// bežiacu fázu (02 X96 8. 12. 21:02: `ešte beží 1, vo fronte 8` 39 s bez príčiny v riadku)
    fazy: Vec<Mutex<Option<(&'static str, Instant)>>>,
    /// H78 (skúšky): počet dekódovaní z karty ([`dekoduj_z_karty`])
    #[cfg(test)]
    dekodovane_z_karty: AtomicU64,
    /// H142 (skúšky): pomalá karta – oneskorenie zápisu jedného súboru v ms (02 X96 8. 12.: `zápis` ~110 ms na súbor)
    #[cfg(test)]
    zapis_oneskorenie_ms: AtomicU64,
}

thread_local! {
    /// **H142:** poradie vlákna služby (index do [`Vnutro::fazy`]); iné vlákno `usize::MAX`
    static INDEX_VLAKNA: std::cell::Cell<usize> = const { std::cell::Cell::new(usize::MAX) };
}

/// **H142:** fáza práce vlákna služby – pri zániku sa vráti predošlá.
struct Faza<'a> {
    miesto: Option<&'a Mutex<Option<(&'static str, Instant)>>>,
    pred: Option<(&'static str, Instant)>,
}

impl Drop for Faza<'_> {
    fn drop(&mut self) {
        if let Some(m) = self.miesto {
            *m.lock().unwrap_or_else(|e| e.into_inner()) = self.pred;
        }
    }
}

/// **H142:** vlákno služby začína fázu `meno` (sieť, brána CPU, karta, zápis, doručenie …) – do priebežného riadku
/// dávky, ak trvá dlho. Mimo vlákna služby nič. Zámok fázy sa nikdy nedrží so zámkom stavu v opačnom poradí (stav,
/// potom fáza – len pri riadku).
fn faza<'a>(v: &'a Vnutro, meno: &'static str) -> Faza<'a> {
    let miesto = v.fazy.get(INDEX_VLAKNA.with(|c| c.get()));
    let pred = miesto.and_then(|m| {
        let mut g = m.lock().unwrap_or_else(|e| e.into_inner());
        g.replace((meno, Instant::now()))
    });
    Faza { miesto, pred }
}

/// **H142:** najdlhšie bežiaca fáza vlákien služby (meno, ako dlho) – `None` = žiadne vlákno nepracuje.
fn najdlhsia_faza(v: &Vnutro) -> Option<(&'static str, Duration)> {
    v.fazy
        .iter()
        .filter_map(|m| m.lock().unwrap_or_else(|e| e.into_inner()).map(|(f, od)| (f, od.elapsed())))
        .max_by_key(|(_, d)| *d)
}

/// **H72 – tepelná brána len pre prácu CPU** (vlákno A, 7. 12. 2026; denník 02 X96: IPTV pri 57–59 °C, cieľ
/// strážcu 55 °C → celý večer len jedno vlákno služby; rozpis log 21:11: fronta 25,4 s priemer / 38,5 s max, server
/// 33 ms, prenos 2 ms, dekódovanie 160 ms – čas bol čakanie v rade za jedným vláknom, ktoré väčšinu času čakalo na
/// sieť a kartu). Teraz v teple pracujú všetky vlákna (sťahovanie a čítanie karty – čakanie, nie CPU – súbežne), ale
/// dekódovanie a kódovanie (CPU) len **po jednom** – záťaž CPU v teple ostáva najviac ako jedno vlákno doteraz.
/// Mimo tepla brána nečaká. Poradie zámkov: brána, potom stav (nikdy naopak).
struct BranaCpu<'a> {
    v: &'a Vnutro,
    _z: Option<std::sync::MutexGuard<'a, ()>>,
}

impl BranaCpu<'_> {
    /// Vykoná `f` cez bránu (brána sa uvoľní hneď po ňom).
    fn pusti<T>(self, f: impl FnOnce() -> T) -> T {
        f()
    }
}

impl Drop for BranaCpu<'_> {
    fn drop(&mut self) {
        self.v.cpu_bezi.fetch_sub(1, Ordering::SeqCst);
    }
}

/// H72: vstup do brány práce CPU – v teple ([`Stav::cpu_po_jednom`]) čaká, kým ju iné vlákno neuvoľní (bez časovača;
/// čakanie do riadku dávky). Volať bez zámku stavu.
fn brana_cpu(v: &Vnutro) -> BranaCpu<'_> {
    let po_jednom = v.stav().cpu_po_jednom;
    let z = po_jednom.then(|| {
        let t = Instant::now();
        let _f = faza(v, "brána CPU");
        let g = v.cpu.lock().unwrap_or_else(|e| e.into_inner());
        let c = t.elapsed();
        if c >= Duration::from_millis(1) {
            let mut s = v.stav();
            s.stat.brana_cakani += 1;
            s.stat.brana_cakanie += c;
        }
        g
    });
    let n = v.cpu_bezi.fetch_add(1, Ordering::SeqCst) + 1;
    v.cpu_najviac.fetch_max(n, Ordering::SeqCst);
    BranaCpu { v, _z: z }
}

/// H72: odtlačok adresy loga pre zoznam chýbajúcich (bez podpisu – na kartu nikdy adresa).
fn kluc_neexistujuceho(z: &Ziadost) -> u64 {
    odtlacok_kluca(&kluc_obrazka(z.prva_adresa()))
}

/// H60: zmazanie starej pamäte plagátov na inom oddiele – počet zmazaných súborov.
pub type ZmazStary = Box<dyn Fn() -> io::Result<usize> + Send + Sync>;

/// **H60:** miesto pamäte plagátov na karte.
pub struct KartaPlagatov {
    pub miesto: Box<dyn MiestoS3 + Send + Sync>,
    /// spoločný priečinok 2. oddielu ([`PRIECINOK_NA_DATOVOM`]): podpriečinky, limity v percentách veľkosti oddielu
    /// (H63), sledované voľné miesto; `false` = `PLAGATY/` na 1. oddiele ako doteraz
    pub datovy: bool,
    /// zmazanie starého `PLAGATY/` na 1. oddiele (len pri `datovy`)
    pub stary: Option<ZmazStary>,
    /// čas pre vek súborov (v prevádzke [`cas_zo_siete`])
    pub hodiny: fn() -> Option<SystemTime>,
    /// H63: veľkosť a voľné miesto oddielu (v prevádzke [`miesto_oddielu`] – `statvfs`)
    pub oddiel: MiestoOddielu,
    /// **H78:** oddiel karty sa počas obrazovky drží ([`DrzanaKarta`] – bind a lenivé odpojenie) a pred pustením
    /// zámku karty `syncfs`; `false` = obyčajný priečinok (skúšky) – drží sa len cesta
    pub drzat: bool,
}

impl KartaPlagatov {
    /// Starý spôsob (1. oddiel, jeden priečinok, malé limity) – aj skúšky.
    pub fn prvy(miesto: Box<dyn MiestoS3 + Send + Sync>) -> KartaPlagatov {
        KartaPlagatov {
            miesto,
            datovy: false,
            stary: None,
            hodiny: cas_zo_siete,
            oddiel: miesto_oddielu,
            drzat: false,
        }
    }
}

/// H63: (veľkosť oddielu, voľné bajty) pre cestu na pripojenom oddiele; `None` = nevie sa (32-bitový systém, chyba).
pub type MiestoOddielu = fn(&Path) -> Option<(u64, u64)>;

/// H63: veľkosť a voľné miesto oddielu jedným `statvfs` ([`crate::sys::velkost_a_volne`]).
pub fn miesto_oddielu(p: &Path) -> Option<(u64, u64)> {
    crate::sys::velkost_a_volne(&p.to_string_lossy()).ok()
}

/// H60: limity pamäte podľa miesta (2. oddiel / 1. oddiel alebo bez karty). H63: pre 2. oddiel len záloha, kým
/// veľkosť oddielu nie je známa ([`limity_datoveho`]).
fn limity_pre(datovy: bool) -> LimityPamate {
    let (karta, karta_log, volne_aspon) = if datovy {
        (NAJVIAC_KARTA_DATOVY, NAJVIAC_KARTA_LOG_DATOVY, VOLNE_ASPON_DATOVY)
    } else {
        (NAJVIAC_KARTA, NAJVIAC_KARTA_LOG, VOLNE_ASPON_PRVY)
    };
    LimityPamate { ram: NAJVIAC_RAM, karta, ram_log: NAJVIAC_RAM_LOG, karta_log, volne_aspon }
}

/// **H65:** limity RAM (plagáty, logá) podľa pamäte krabičky (`MemTotal` v bajtoch): plagáty [`RAM_PERCENT`] %,
/// aspoň [`RAM_ASPON`] a najviac [`RAM_NAJVIAC`]; logá 1/[`RAM_LOG_DIEL`] z toho, aspoň [`NAJVIAC_RAM_LOG`]
/// a najviac [`RAM_LOG_NAJVIAC`]. `None` (pamäť neznáma) = ako pred H65 ([`NAJVIAC_RAM`], [`NAJVIAC_RAM_LOG`]).
pub fn limity_ram(pamat: Option<u64>) -> (usize, usize) {
    let Some(b) = pamat.filter(|&b| b > 0) else { return (NAJVIAC_RAM, NAJVIAC_RAM_LOG) };
    let ram = (b / 100).saturating_mul(RAM_PERCENT).clamp(RAM_ASPON as u64, RAM_NAJVIAC as u64) as usize;
    (ram, (ram / RAM_LOG_DIEL).clamp(NAJVIAC_RAM_LOG, RAM_LOG_NAJVIAC))
}

/// H65: `MemTotal` z textu `/proc/meminfo` v bajtoch (`None` = riadok chýba alebo je iný).
pub fn pamat_z_meminfo(t: &str) -> Option<u64> {
    t.lines()
        .find_map(|r| r.strip_prefix("MemTotal:")?.trim().strip_suffix("kB")?.trim().parse::<u64>().ok())
        .map(|kb| kb.saturating_mul(1024))
}

/// H65: riadok limitu RAM pri štarte služby – len čísla (pamäť, limit, koľko plagátov 240 × 360 sa zmestí).
fn opis_ram(pamat: Option<u64>) -> String {
    let (ram, log) = limity_ram(pamat);
    let odkial = match pamat.filter(|&b| b > 0) {
        None => "pamäť krabičky neznáma – ako pred H65".to_string(),
        Some(b) => {
            let percenta = (b / 100).saturating_mul(RAM_PERCENT);
            let hranica = if percenta < RAM_ASPON as u64 {
                format!(", aspoň {} MiB", RAM_ASPON >> 20)
            } else if percenta > RAM_NAJVIAC as u64 {
                format!(", najviac {} MiB", RAM_NAJVIAC >> 20)
            } else {
                String::new()
            };
            let desatiny_gib = (b >> 20) * 10 / 1024;
            format!("{RAM_PERCENT} % z {},{} GiB pamäte{hranica}", desatiny_gib / 10, desatiny_gib % 10)
        }
    };
    format!(
        "plagáty: RAM {} MiB ({odkial}; ≈ {} plagátov 240 × 360), logá {} MiB",
        ram >> 20,
        ram / PLAGAT_BAJTOV,
        log >> 20
    )
}

/// H65: najviac plagátov vopred: (diel RAM, aspoň, najviac) v plagátoch 240 × 360 z limitu RAM.
fn najviac_vopred(limit_ram: usize, (diel, aspon, najviac): (usize, usize, usize)) -> usize {
    (limit_ram / diel / PLAGAT_BAJTOV).clamp(aspon, najviac)
}

/// H63: `percent` % z `velkost`, ale v rozsahu `aspon..=najviac`; (bajty, `true` = platí hranica, nie percentá).
fn percenta_v_rozsahu(velkost: u64, percent: u64, aspon: u64, najviac: u64) -> (u64, bool) {
    // pri pretečení (nereálne veľký oddiel) je výsledok aj tak nad hornou hranicou
    let x = velkost.saturating_mul(percent) / 100;
    let y = x.clamp(aspon, najviac);
    (y, y != x)
}

/// **H63 (rozhodnutie vlastníka 7. 12.):** limity karty pre 2. oddiel veľkosti `velkost` bajtov (karty 16–256 GB):
/// plagáty a logá spolu [`PAMAT_PERCENT`] % oddielu ([`PAMAT_ASPON`] až [`PAMAT_NAJVIAC`]), logá z toho 1/[`LOGA_DIEL`];
/// voľných vždy aspoň [`VOLNE_PERCENT`] % oddielu ([`VOLNE_NAJMENEJ`] až [`VOLNE_NAJVIAC`]). RAM ako doteraz.
fn limity_datoveho(velkost: u64) -> LimityPamate {
    let (spolu, _) = percenta_v_rozsahu(velkost, PAMAT_PERCENT, PAMAT_ASPON, PAMAT_NAJVIAC);
    let (volne_aspon, _) = percenta_v_rozsahu(velkost, VOLNE_PERCENT, VOLNE_NAJMENEJ, VOLNE_NAJVIAC);
    let karta_log = spolu / LOGA_DIEL;
    LimityPamate { karta: spolu - karta_log, karta_log, volne_aspon, ..limity_pre(true) }
}

/// H63: opis limitov karty do riadka údržby: 2. oddiel so známou veľkosťou – percentá (a hranica, ak platí namiesto
/// nich); inak pevné limity (1. oddiel, alebo 2. oddiel s neznámou veľkosťou – záloha).
fn opis_limitov(l: &LimityPamate, datovy: bool, velkost: Option<u64>) -> String {
    let spolu = l.karta + l.karta_log;
    let Some(v) = velkost.filter(|_| datovy) else {
        return format!(
            "limit {} MiB ({} + {} MiB{}), voľné aspoň {} MiB",
            spolu >> 20,
            l.karta >> 20,
            l.karta_log >> 20,
            if datovy { " – veľkosť oddielu neznáma" } else { "" },
            l.volne_aspon >> 20
        );
    };
    let hranica = |b: u64| if b >= 1 << 30 { format!("{} GiB", b >> 30) } else { format!("{} MiB", b >> 20) };
    // hranica, ktorá platí namiesto percent
    let hranica_ak =
        |percent: u64, x: u64, aspon: u64, najviac: u64| match percenta_v_rozsahu(v, percent, aspon, najviac)
        {
            (_, false) => String::new(),
            _ if x == aspon => format!(", aspoň {}", hranica(aspon)),
            _ => format!(", najviac {}", hranica(najviac)),
        };
    let desatiny_gib = (v >> 20) * 10 / 1024;
    format!(
        "limit {} MiB ({PAMAT_PERCENT} % z {},{} GiB{}), voľné aspoň {} MiB ({VOLNE_PERCENT} %{})",
        spolu >> 20,
        desatiny_gib / 10,
        desatiny_gib % 10,
        hranica_ak(PAMAT_PERCENT, spolu, PAMAT_ASPON, PAMAT_NAJVIAC),
        l.volne_aspon >> 20,
        hranica_ak(VOLNE_PERCENT, l.volne_aspon, VOLNE_NAJMENEJ, VOLNE_NAJVIAC)
    )
}

/// H60: čas zo siete (R435) – vek súborov na karte sa bez neho neposudzuje (hodiny krabičky po štarte nemusia
/// sedieť).
pub fn cas_zo_siete() -> Option<SystemTime> {
    crate::pozrete::cas_siete().map(|s| SystemTime::UNIX_EPOCH + Duration::from_secs(s))
}

/// Služba plagátov (klon zdieľa tú istú službu).
#[derive(Clone)]
pub struct Plagaty {
    v: Arc<Vnutro>,
}

impl std::fmt::Debug for Plagaty {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = self.v.stav();
        let n = s.ram.mapa.len() + s.ram_log.mapa.len();
        write!(
            f,
            "Plagaty(fronta {}, predčítanie {}, vopred {}, beží {}, v pamäti {n})",
            s.fronta.len(),
            s.predcitanie.len(),
            s.vopred.len(),
            s.bezi.len()
        )
    }
}

/// Spoločná služba procesu `klic --tv` (S3, IPTV a doplnky ju zdieľajú – jedna pamäť, jedna karta).
static SLUZBA: OnceLock<Plagaty> = OnceLock::new();

/// **H142 – zápis na kartu mimo viditeľných plagátov** (02 X96 8. 12.: obrazovka 30 originálov S3 – `kódovanie 28/198,
/// zápis 117/172` v tej istej dávke ako `fronta 3624/8051`): po 12 stiahnutých plagátoch vlákno, ktoré práve doručilo,
/// kódovalo (v teple cez bránu CPU – pred ďalšími viditeľnými) a zapisovalo na kartu (~110 ms súbor, zámok karty)
/// a medzitým nebralo z fronty. Teraz čaká na kódovanie až štvrtina RAM plagátov (240 × 360), aspoň [`ZAPIS_PO`],
/// najviac [`ZAPIS_PO_NAJVIAC`] (02 so 112 MiB: 64 ≈ 22 MiB, 1 GB krabička 24 ≈ 8 MiB) – obrazovka a ďalšia sa
/// zapíšu pri nečinnosti, po [`ZAPIS_PO`] na jedno otvorenie karty (zámok karty krátko, viditeľné medzi tým).
fn zapis_po(limit_ram: usize) -> usize {
    (limit_ram / PLAGAT_BAJTOV / 4).clamp(ZAPIS_PO, ZAPIS_PO_NAJVIAC)
}

/// H58: počet vlákien služby – jadrá − 1 (jedno ostáva slučke obrazovky), najviac [`VLAKIEN`], aspoň 1. **H149 d2:**
/// jadrá **prítomné** (`/sys/devices/system/cpu/present`), nie len zapnuté (`available_parallelism`) – Domov spustený
/// pri zaparkovaných jadrách (R161: po 20 s nečinnosti 1 jadro – návrat z hybridu, poistka H43) mal inak 1 vlákno
/// na celý beh procesu.
pub fn pocet_vlakien() -> usize {
    vlakien_z_jadier(jadra_pritomne().unwrap_or_else(jadra_online))
}

/// H149 d2: vlákna služby z počtu jadier.
fn vlakien_z_jadier(jadier: usize) -> usize {
    jadier.saturating_sub(1).clamp(1, VLAKIEN)
}

/// H149 d2: zapnuté jadrá (bez zaparkovaných).
fn jadra_online() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

/// H149 d2: prítomné jadrá (aj zaparkované) zo `sysfs`; `None` = nedá sa zistiť.
fn jadra_pritomne() -> Option<usize> {
    fs::read_to_string("/sys/devices/system/cpu/present").ok().and_then(|t| pocet_z_rozsahu(&t))
}

/// H149 d2: počet CPU zo zoznamu jadra Linuxu (`0-3`, `0,2-3`, `0`); zlý zápis → `None`.
fn pocet_z_rozsahu(t: &str) -> Option<usize> {
    let mut n = 0usize;
    for c in t.trim().split(',') {
        let (od, po) = match c.split_once('-') {
            Some((a, b)) => (a.trim().parse::<usize>().ok()?, b.trim().parse::<usize>().ok()?),
            None => {
                let a = c.trim().parse::<usize>().ok()?;
                (a, a)
            }
        };
        n += po.checked_sub(od)? + 1;
    }
    (n > 0).then_some(n)
}

/// H149 d2: časť riadku pri štarte služby – `vlakien=3 (jadrá prítomné 4, zapnuté 1)`.
fn opis_vlakien(vlakien: usize, pritomne: Option<usize>, online: usize) -> String {
    let p = pritomne.map_or("?".to_string(), |p| p.to_string());
    format!("vlakien={vlakien} (jadrá prítomné {p}, zapnuté {online})")
}

/// Spustí spoločnú službu procesu (raz; ďalšie volanie nič). `karta` = oddiel karty, `None` = len RAM. H60: s 2.
/// oddielom (FAT32) pamäť v spoločnom priečinku `ORCHIDEA/PAMAT/PLAGATY/` tam, inak `PLAGATY/` ako doteraz.
pub fn spusti_spolocnu(karta: Option<crate::s3::OddielKarty>) {
    SLUZBA.get_or_init(|| {
        let karta = karta.map(|o| {
            if o.ma_datovy() {
                let o2 = o.clone();
                KartaPlagatov {
                    miesto: Box::new(MiestoPlagatov::Datovy(o)),
                    datovy: true,
                    stary: Some(Box::new(move || o2.zmaz_na_prvom(PRIECINOK_PLAGATOV, je_subor_pamate))),
                    hodiny: cas_zo_siete,
                    oddiel: miesto_oddielu,
                    drzat: true,
                }
            } else {
                // H78: aj 1. oddiel sa počas obrazovky drží
                KartaPlagatov { drzat: true, ..KartaPlagatov::prvy(Box::new(MiestoPlagatov::Prvy(o))) }
            }
        });
        // H65: RAM plagátov podľa pamäte krabičky (riadok do záznamu – len čísla)
        let pamat = fs::read_to_string("/proc/meminfo").ok().and_then(|t| pamat_z_meminfo(&t));
        // H149 d2: aj počet vlákien služby (jadrá prítomné, nie len zapnuté)
        let vlakien = pocet_vlakien();
        println!("TV {}; {}", opis_ram(pamat), opis_vlakien(vlakien, jadra_pritomne(), jadra_online()));
        Plagaty::s_kartou(
            vlakien,
            Arc::new(|| Box::new(StahovacSiete::default()) as Box<dyn Stahovac>),
            karta,
            Box::new(|r| println!("TV {r}")),
            Teplo::krabicky(),
            pamat,
        )
        // H64: kľúč TMDB vlastníka (od zberača) a register titulov – plagáty podľa jazyka
        .s_vyberom_jazyka(VyberJazyka {
            kluc: Box::new(crate::pozrete::kluc_tmdb),
            pamat: Box::new(PamatRegistra),
        })
        // H511: pred internetom server zberača v domácej sieti
        .s_domovom(crate::plagaty_doma::Doma::krabicky())
    });
}

/// Spoločná služba, ak beží (v skúškach vlákien nie – tie sťahujú po starom).
pub fn sluzba() -> Option<&'static Plagaty> {
    SLUZBA.get()
}

/// **H149 d1 – koniec procesu Domova** (hybrid, nová verzia, vypnutie): nezapísané plagáty (H142 – až
/// [`ZAPIS_PO_NAJVIAC`] čaká na kódovanie) sa skúsia zapísať na kartu, najviac [`DOPIS_NAJDLHSIE`] (zvyšok sa
/// stratí – nabudúce sa stiahne znova). Riadok do záznamu len ak bolo čo zapísať.
pub fn dopis_pri_konci() {
    if let Some(r) = sluzba().and_then(|sl| sl.dopis(DOPIS_NAJDLHSIE)) {
        println!("TV {r}");
    }
}

/// H149 d1: najdlhší zápis zvyšku pri konci procesu Domova (02 X96: kódovanie ~50 ms + zápis ~110 ms na plagát –
/// ≈ 12 plagátov; viac by zdržalo štart hybridu). **H152 (nález H150 D3):** termín platí aj pre zápis súborov
/// (predtým len pred kódovaním – skúška 2,7 s); po ňom najviac [`DOPIS_DOBEH`] na dobeh zápisu vlákna služby.
const DOPIS_NAJDLHSIE: Duration = Duration::from_secs(2);
/// **H152 (nález H150 D3):** po termíne [`Plagaty::dopis`] najviac takto dlho čakať, kým zápis vlákna služby
/// (zastaví sa pred ďalším súborom) dobehne – spolu s termínom ďaleko pod lehotou konca procesu (5 s, potom SIGTERM).
const DOPIS_DOBEH: Duration = Duration::from_millis(400);
/// **H152:** odhad zápisu jedného súboru na kartu, kým sa nezmeria (02 X96: ~110 ms – skúška H150).
const ODHAD_ZAPISU: Duration = Duration::from_millis(110);

/// **H152:** zápis vlákna služby sa zastaví pred ďalším súborom (termín) – počkať, kým dobehne, najviac do
/// termínu + [`DOPIS_DOBEH`] (H158: aj keď `dopis` nemal čo zapísať).
fn dobeh_zapisu(v: &Vnutro, termin: Instant) {
    let dobeh = termin.max(Instant::now()) + DOPIS_DOBEH;
    while v.stav().karta.zapis_bezi && Instant::now() < dobeh {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// **H117 – plagát detailu S3 z RAM hneď:** najširší plagát obrázka s cestou `cesta` (relatívna adresa servera bez
/// podpisu – [`kluc_adresy`]) alebo s kľúčom titulu `titul`, ktorý je v RAM služby v hocijakej šírke (karta domova či
/// knižnice); `None` = nie je (alebo služba nebeží). Bez siete a bez karty – len pozretie do RAM.
pub fn plagat_z_ram(cesta: &str, titul: Option<&str>) -> Option<Plagat> {
    sluzba()?.najsirsi_v_ram(cesta, titul)
}

/// H117: kľúč obrázka (bez šírky) patrí ceste `cesta` – rovnaký koniec adresy na hranici úseku (`/`).
fn obraz_s_cestou(obraz: &str, cesta: &str) -> bool {
    if cesta.is_empty() || !obraz.ends_with(cesta) {
        return false;
    }
    let pred = &obraz[..obraz.len() - cesta.len()];
    cesta.starts_with('/') || pred.is_empty() || pred.ends_with('/')
}

/// **H65:** kláves ovládača (vlákno tlačidiel procesu TV) – z karty do RAM vopred sa preruší a čaká na pokoj
/// ([`POKOJ_VOPRED`]). Len zápis času bez zámku; služba sa nebudí.
pub fn klaves() {
    if let Some(sl) = sluzba() {
        sl.klaves();
    }
}

/// **H65:** prvý obraz Domova (po štarte krabičky, aj po hybride – nový proces) – po [`ROZOHRIATIE_PO`] pokoja raz
/// z karty do RAM úvod obrazoviek a najnovšie použité plagáty ([`Plagaty::rozohrej`]).
pub fn po_starte_domova() {
    if let Some(sl) = sluzba() {
        sl.rozohrej(Instant::now() + ROZOHRIATIE_PO, ROZOHRIATIE_PO);
    }
}

/// **H71:** pokoj – čas od posledného klávesu ovládača (bez klávesu od spustenia služby); `None` = služba nebeží.
/// Predohrev domova S3 po štarte Domova čaká na [`ROZOHRIATIE_PO`] pokoja ako rozohriatie plagátov.
pub fn pokoj() -> Option<Duration> {
    let v = &sluzba()?.v;
    Some(v.posledny_klaves().map_or_else(|| v.od.elapsed(), |k| k.elapsed()))
}

/// **H65:** Domov má obrazovku (`false` = má ju prehrávač – film): bez obrazovky sa z karty vopred nič nenačítava
/// ([`Plagaty::obrazovka`]).
pub fn obrazovka(ma: bool) {
    if let Some(sl) = sluzba() {
        sl.obrazovka(ma);
    }
}

/// **H65:** obrazovka skupiny sa otvorila (S3, IPTV, doplnky) – jej prvé viditeľné plagáty sú úvod
/// ([`Plagaty::otvorena`]).
pub fn otvorena(skupina: Skupina) {
    if let Some(sl) = sluzba() {
        sl.otvorena(skupina);
    }
}

/// **H72:** obrazovka skupiny sa zatvorila (S3, IPTV, doplnky) – riadok dávky hneď ([`Plagaty::zatvorena`]).
pub fn zatvorena(skupina: Skupina) {
    if let Some(sl) = sluzba() {
        sl.zatvorena(skupina);
    }
}

/// Priečinok pamäte plagátov na oddiele karty (pripojí sa len na čas dávky).
#[derive(Debug, Clone)]
pub enum MiestoPlagatov {
    /// `PLAGATY/` na oddiele, kde už je, inak na prvom pripojiteľnom (pred H60)
    Prvy(crate::s3::OddielKarty),
    /// H60: [`PRIECINOK_NA_DATOVOM`] vždy na 2. oddiele
    Datovy(crate::s3::OddielKarty),
}

impl MiestoS3 for MiestoPlagatov {
    fn otvor(&self) -> io::Result<crate::s3::Otvorene> {
        match self {
            MiestoPlagatov::Prvy(o) => o.otvor_priecinok(PRIECINOK_PLAGATOV),
            MiestoPlagatov::Datovy(o) => o.otvor_na_datovom(PRIECINOK_NA_DATOVOM),
        }
    }
}

/// H60: súbor pamäte plagátov (meno odtlačku `.jpg` / `.png`, alebo stav služby; H63: aj zoznam zmazaných) – len
/// tie sa zo starého miesta mažú.
pub fn je_subor_pamate(meno: &str) -> bool {
    meno == SUBOR_STAVU || meno == SUBOR_ZMAZANYCH || je_odtlacok(meno)
}

/// H63: meno súboru plagátu alebo loga (odtlačok `.jpg` / `.png`).
fn je_odtlacok(meno: &str) -> bool {
    meno.len() == 28
        && (meno.ends_with(".jpg") || meno.ends_with(".png"))
        && meno[..24].bytes().all(|b| b.is_ascii_hexdigit())
}

impl Vnutro {
    fn stav(&self) -> MutexGuard<'_, Stav> {
        self.stav.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn limit_ram(&self, druh: Druh) -> usize {
        if druh.je_logo() { self.limity.ram_log } else { self.limity.ram }
    }

    /// H65: počet klávesov – zmena = kláves medzitým.
    fn znacka_klavesu(&self) -> u64 {
        self.klavesov.load(Ordering::Relaxed)
    }

    /// H65: kedy bol posledný kláves (`None` = ešte žiadny).
    fn posledny_klaves(&self) -> Option<Instant> {
        match self.klaves.load(Ordering::Relaxed) {
            0 => None,
            ms => Some(self.od + Duration::from_millis(ms - 1)),
        }
    }

    /// H58: teplota (najviac raz za [`OBNOVA_TEPLOTY`] – čítanie súboru jadra len pri práci).
    fn teplota(&self, s: &mut Stav) -> Option<f64> {
        match s.teplota {
            Some((kedy, t)) if kedy.elapsed() < OBNOVA_TEPLOTY => t,
            _ => {
                let t = (self.teplo.citaj)();
                s.teplota = Some((Instant::now(), t));
                // H72: najvyššia teplota dávky do riadku (rozhoduje o predčítaní a počte vlákien)
                if let Some(x) = t {
                    s.stat.teplota_najviac = Some(s.stat.teplota_najviac.map_or(x, |m| m.max(x)));
                }
                t
            }
        }
    }
}

impl Stav {
    fn novy() -> Stav {
        Stav {
            fronta: VecDeque::new(),
            predcitanie: VecDeque::new(),
            bezi: HashMap::new(),
            zlyhane: HashSet::new(),
            ram: PamatRam::default(),
            ram_log: PamatRam::default(),
            dorucenie: HashMap::new(),
            karta: StavKarty::default(),
            stat: Statistika::default(),
            pracuje: 0,
            prva: HashMap::new(),
            odstup: HashMap::new(),
            teplota: None,
            api_bezi: HashSet::new(),
            api_neplatny: None,
            vyber_zmeneny: false,
            vopred: VecDeque::new(),
            rozohriatie: None,
            pokoj: POKOJ_VOPRED,
            vopred_budik: false,
            rozpocet_rozohriatia: 0,
            bez_obrazovky: false,
            uvod_zber: HashMap::new(),
            uvod_okno: UVOD_OKNO,
            riadok_od: Instant::now(),
            riadok_kazdych: RIADOK_PRIEBEZNE,
            rozohriatie_odlozene: false,
            docasne: HashMap::new(),
            cpu_po_jednom: false,
            vybera: 0,
            z_karty: VecDeque::new(),
            drzana: None,
            drzana_pouzita: Instant::now(),
            drzanie_necinnost: DRZANIE_NECINNOST,
            drzanie_uvolnit: false,
            drzanie_nejde: false,
            koniec: false,
        }
    }

    /// **H72:** obrázok sa teraz nepýta – zlyhal v tomto behu, logo po dočasnej chybe pred [`DOCASNA_ZNOVA`] alebo
    /// logo, ktoré server nemá (404 – [`NEEXISTUJE_PLATI`], aj z karty).
    fn nejde(&self, z: &Ziadost, druh: Druh) -> bool {
        let k = z.zlyhanie(druh);
        self.zlyhane.contains(&k)
            || self.docasne.get(&k).is_some_and(|t| t.elapsed() < DOCASNA_ZNOVA)
            || (druh.je_logo() && self.karta.neexistuju.contains_key(&kluc_neexistujuceho(z)))
    }

    /// Pamäť RAM druhu.
    fn ram(&mut self, druh: Druh) -> &mut PamatRam {
        if druh.je_logo() { &mut self.ram_log } else { &mut self.ram }
    }
}

/// H65: úvod obrazovky – viditeľné plagáty skupiny počas [`UVOD_OKNO`] od jej prvého zoznamu po otvorení
/// ([`Plagaty::otvorena`]): `Some(true)` = prvý zoznam (nahradí starý úvod), `Some(false)` = ďalší (doplní), `None`
/// = skupina nie je otvorená alebo okno prešlo (zber sa skončí).
fn uvod_okna(s: &mut Stav, skupina: Skupina, teraz: Instant) -> Option<bool> {
    let okno = s.uvod_okno;
    let od = s.uvod_zber.get_mut(skupina)?;
    let prvy = od.is_none();
    let zaciatok = *od.get_or_insert(teraz);
    if teraz.saturating_duration_since(zaciatok) <= okno {
        Some(prvy)
    } else {
        s.uvod_zber.remove(skupina);
        None
    }
}

/// H65: mená súborov úvodu skupiny do stavu karty – prvý zoznam nahradí starý úvod, ďalšie ho doplnia (najviac
/// [`UVOD_NAJVIAC`], najviac [`UVOD_SKUPIN`] skupín); `STAV.TXT` sa zapíše s najbližším zápisom na kartu, len pri
/// zmene (bez pripojenia navyše).
fn pridaj_uvod(v: &Vnutro, s: &mut Stav, skupina: Skupina, mena: Vec<String>, prvy: bool) {
    let k = &mut s.karta;
    let stary = k.uvod.get(skupina);
    let mut novy: Vec<String> =
        if prvy { Vec::new() } else { stary.map(|x| x.1.clone()).unwrap_or_default() };
    for m in mena {
        if novy.len() >= UVOD_NAJVIAC {
            break;
        }
        if !novy.contains(&m) {
            novy.push(m);
        }
    }
    if novy.is_empty() || stary.is_some_and(|x| x.1 == novy) {
        return;
    }
    let kedy = (v.hodiny)().unwrap_or_else(SystemTime::now);
    k.uvod.insert(skupina.to_string(), (kedy, novy));
    while k.uvod.len() > UVOD_SKUPIN {
        let Some(najstarsi) = k.uvod.iter().min_by_key(|(_, (t, _))| *t).map(|(sk, _)| sk.clone()) else {
            break;
        };
        k.uvod.remove(&najstarsi);
    }
    k.stav_zmeneny = true;
}

/// H65: meno skupiny v `STAV.TXT` (len malé písmená, číslice a pomlčka – mená skupín služby).
fn je_meno_skupiny(t: &str) -> bool {
    !t.is_empty()
        && t.len() <= 32
        && t.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// H65: súbory na rozohriatie po štarte: úvod obrazoviek (S3 najprv, potom podľa času), potom ostatné plagáty
/// podľa času použitia v indexe karty (najnovšie najprv) – len tie, ktoré na karte sú a v RAM ešte nie; najviac
/// `najviac`. Vráti (mená, z toho z úvodu).
fn mena_rozohriatia(k: &StavKarty, ram: &PamatRam, najviac: usize) -> (Vec<String>, usize) {
    let Some(ix) = k.index.as_ref() else { return (Vec::new(), 0) };
    let mut uvod: Vec<(&String, &(SystemTime, Vec<String>))> = k.uvod.iter().collect();
    uvod.sort_by_key(|(sk, (t, _))| (sk.as_str() != "s3", std::cmp::Reverse(*t)));
    // už v RAM pod kľúčom pamäte (obrazovka ich medzitým ukázala) – meno súboru z kľúča
    let mut videne: HashSet<String> =
        ram.mapa.keys().filter(|k| !k.starts_with('@')).map(|k| odtlacok_druhu(k, Druh::Plagat)).collect();
    let mut mena = Vec::new();
    let mut pridaj = |m: &String, mena: &mut Vec<String>| {
        let na_karte = ix.get(m).is_some_and(|(n, _)| *n <= ROZOHRIATIE_SUBOR_NAJVIAC);
        if mena.len() < najviac && na_karte && !ram.ma_subor(m) && videne.insert(m.clone()) {
            mena.push(m.clone());
        }
    };
    for (_, (_, u)) in uvod {
        for m in u.iter().filter(|m| m.ends_with(".jpg")) {
            pridaj(m, &mut mena);
        }
    }
    let z_uvodu = mena.len();
    let mut podla_casu: Vec<(&String, SystemTime)> =
        ix.iter().filter(|(m, _)| m.ends_with(".jpg")).map(|(m, (_, t))| (m, *t)).collect();
    podla_casu.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    for (m, _) in podla_casu {
        if mena.len() >= najviac {
            break;
        }
        pridaj(m, &mut mena);
    }
    (mena, z_uvodu)
}

impl Plagaty {
    /// Spustí službu s `vlakien` vláknami (nízka priorita), bez merania teploty. `zaznam` dostane riadky bez
    /// adries. V prevádzke [`spusti_spolocnu`].
    #[cfg(test)]
    pub fn spusti(
        vlakien: usize,
        stahovac: VytvorStahovac,
        karta: Option<Box<dyn MiestoS3 + Send + Sync>>,
        zaznam: Box<dyn Fn(String) + Send + Sync>,
    ) -> Plagaty {
        Self::s_kartou(vlakien, stahovac, karta.map(KartaPlagatov::prvy), zaznam, Teplo::ziadne(), None)
    }

    /// H60: služba s miestom na karte (limity podľa miesta). H65: RAM podľa pamäte krabičky ([`limity_ram`];
    /// `pamat` = `MemTotal` v bajtoch, `None` = ako pred H65).
    fn s_kartou(
        vlakien: usize,
        stahovac: VytvorStahovac,
        karta: Option<KartaPlagatov>,
        zaznam: Box<dyn Fn(String) + Send + Sync>,
        teplo: Teplo,
        pamat: Option<u64>,
    ) -> Plagaty {
        let (ram, ram_log) = limity_ram(pamat);
        let limity = LimityPamate { ram, ram_log, ..limity_pre(karta.as_ref().is_some_and(|k| k.datovy)) };
        Self::s_limitmi(vlakien, stahovac, karta, zaznam, limity, teplo)
    }

    fn s_limitmi(
        vlakien: usize,
        stahovac: VytvorStahovac,
        karta: Option<KartaPlagatov>,
        zaznam: Box<dyn Fn(String) + Send + Sync>,
        limity: LimityPamate,
        teplo: Teplo,
    ) -> Plagaty {
        let vlakien = vlakien.max(1);
        let (karta, rozdelene, hodiny, stary, oddiel, drzat_pripojene) = match karta {
            Some(k) => (Some(k.miesto), k.datovy, k.hodiny, k.stary, k.oddiel, k.drzat),
            None => (
                None,
                false,
                cas_zo_siete as fn() -> Option<SystemTime>,
                None,
                miesto_oddielu as MiestoOddielu,
                false,
            ),
        };
        let v = Arc::new(Vnutro {
            stav: Mutex::new(Stav::novy()),
            zmena: Condvar::new(),
            stahovac,
            karta,
            zaznam,
            limity,
            vlakien,
            teplo,
            rozdelene,
            hodiny,
            stary,
            oddiel,
            drzat_pripojene,
            vyber: OnceLock::new(),
            doma: OnceLock::new(),
            od: Instant::now(),
            klaves: AtomicU64::new(0),
            klavesov: AtomicU64::new(0),
            cpu: Mutex::new(()),
            cpu_bezi: AtomicU64::new(0),
            cpu_najviac: AtomicU64::new(0),
            fazy: (0..vlakien).map(|_| Mutex::new(None)).collect(),
            #[cfg(test)]
            dekodovane_z_karty: AtomicU64::new(0),
            #[cfg(test)]
            zapis_oneskorenie_ms: AtomicU64::new(0),
        });
        for i in 0..vlakien {
            let v = Arc::clone(&v);
            let _ = std::thread::Builder::new().name(format!("plagaty-{i}")).spawn(move || {
                INDEX_VLAKNA.with(|c| c.set(i));
                let _ = crate::sys::nizka_priorita();
                // H58: vlákna služby dekódujú každé svoj obrázok – bez ďalších vlákien na rovinu JPEG
                orchidea_jadro::paralel::v_jednom_vlakne(|| pracuj(&v));
            });
        }
        Plagaty { v }
    }

    /// **H64:** výber plagátu podľa jazyka (kľúč TMDB, pamäť výberu) – raz po spustení (ďalšie volanie nič).
    pub fn s_vyberom_jazyka(self, v: VyberJazyka) -> Plagaty {
        let _ = self.v.vyber.set(v);
        self
    }

    /// **H511:** plagáty najprv zo servera zberača v domácej sieti (raz po spustení).
    pub fn s_domovom(self, d: crate::plagaty_doma::Doma) -> Plagaty {
        let _ = self.v.doma.set(d);
        self
    }

    /// H64: plagáty titulov TMDB sa vyberajú podľa jazyka – kľúč TMDB je a API ho neodmietlo.
    fn jazyk_aktivny(&self, druh: Druh) -> bool {
        let Some(k) = self.v.vyber.get().filter(|_| !druh.je_logo()).and_then(|vj| (vj.kluc)()) else {
            return false;
        };
        self.v.stav().api_neplatny != Some(odtlacok_kluca(k.odhal()))
    }

    /// **H93:** zmenšené obrázky servera adresy `adresa` v skupine sú znova overené (`lyra_s3::Klient::over_sirky`
    /// – iná šírka): staré rozhodnutie „zmenšené zo servera nejdú“ neplatí – ani to, ktoré sa z karty ešte len
    /// načíta (záznam s rovnakým kľúčom ho nepustí); na kartu sa zapíše bez neho.
    pub fn zmensene_overene(&self, skupina: Skupina, adresa: &str) {
        let mut s = self.v.stav();
        let p = s.prva.entry(kluc_prvej(skupina, adresa)).or_default();
        let zmena = p.preskocit;
        *p = PrvaAdresa::default();
        s.karta.stav_zmeneny |= zmena;
    }

    /// Nový zoznam chýbajúcich plagátov skupiny (v poradí priority – viditeľné najprv). Nahradí starý zoznam
    /// skupiny: čo v ňom už nie je, sa zruší; nová skupina ide pred ostatné. Plagát z RAM sa doručí hneď (v tomto
    /// vlákne), rozbehnutý dobehne a doručí sa aj tejto žiadosti.
    pub fn nastav(&self, skupina: Skupina, dorucenie: Dorucenie, ziadosti: Vec<Ziadost>) {
        self.nastav_druh(skupina, dorucenie, Druh::Plagat, ziadosti);
    }

    /// H45: ako [`Plagaty::nastav`], ale pre obrázky druhu `druh` (logá staníc: [`Druh::Logo`] – obdĺžnik
    /// `Ziadost::sirka × vyska`, alfa). Skupina má jeden druh.
    pub fn nastav_druh(&self, skupina: Skupina, dorucenie: Dorucenie, druh: Druh, ziadosti: Vec<Ziadost>) {
        let mut hned = Vec::new();
        // H64: s kľúčom TMDB majú tituly TMDB plagát podľa jazyka (iný kľúč pamäte)
        let jazyk = self.jazyk_aktivny(druh);
        {
            let mut s = self.v.stav();
            karta_znova::skus_zapnut(&mut s.karta);
            s.dorucenie.insert(skupina, dorucenie.clone());
            let ostatne: VecDeque<Uloha> =
                std::mem::take(&mut s.fronta).into_iter().filter(|u| u.skupina != skupina).collect();
            let teraz = Instant::now();
            // H65: úvod obrazovky (prvé viditeľné plagáty po otvorení) – mená súborov pre rozohriatie po štarte
            let uvod =
                if druh.je_logo() || ziadosti.is_empty() { None } else { uvod_okna(&mut s, skupina, teraz) };
            let mut uvod_mena = Vec::new();
            let limit = self.v.limit_ram(druh);
            let mut v_zozname = HashSet::new();
            for z in ziadosti {
                let z = if jazyk { s_jazykom(z) } else { z };
                let pamat = z.pamat_druhu(druh);
                if !v_zozname.insert((pamat.clone(), z.kluc.clone())) || s.nejde(&z, druh) {
                    continue;
                }
                let subor = (uvod.is_some() || s.ram(druh).subory > 0).then(|| odtlacok_druhu(&pamat, druh));
                if uvod.is_some()
                    && let Some(m) = &subor
                {
                    uvod_mena.push(m.clone());
                }
                if let Some((p, vopred)) = s.ram(druh).daj_povod(&pamat) {
                    // H65: načítaný z karty vopred – prvé doručenie sa počíta ako z karty
                    if vopred {
                        s.stat.karta += 1;
                        s.stat.karta_vopred += 1;
                    } else {
                        s.stat.ram += 1;
                    }
                    s.stat.loga += druh.je_logo() as usize;
                    // H72: logo hneď z RAM (bez čakania)
                    s.stat.loga_ram += druh.je_logo() as usize;
                    hned.push((z.kluc, p));
                } else if let Some(p) = subor
                    .as_deref()
                    .filter(|_| s.ram(druh).subory > 0)
                    .and_then(|m| s.ram(druh).vezmi(&kluc_suboru(m)))
                {
                    // H65: súbor karty z rozohriatia po štarte – prevezme kľúč pamäte žiadosti, bez čakania
                    s.ram(druh).vloz(pamat, p.clone(), limit);
                    s.stat.karta += 1;
                    s.stat.karta_vopred += 1;
                    if let Some(m) = &subor {
                        pouzity_subor(&self.v, &mut s.karta, m);
                    }
                    hned.push((z.kluc, p));
                } else if let Some(c) = s.bezi.get_mut(&pamat) {
                    if !c.iter().any(|(sk, k, _)| *sk == skupina && *k == z.kluc) {
                        c.push((skupina, z.kluc, teraz));
                    }
                } else {
                    s.fronta.push_back(Uloha {
                        skupina,
                        z,
                        druh,
                        pamat,
                        od: teraz,
                        predcitanie: false,
                        vopred: false,
                    });
                }
            }
            if let Some(prvy) = uvod {
                pridaj_uvod(&self.v, &mut s, skupina, uvod_mena, prvy);
            }
            s.fronta.extend(ostatne);
            if !s.fronta.is_empty() {
                self.v.zmena.notify_all();
            }
            // H72: riadok dávky aj počas prechádzania (každý zoznam obrazovky – bez časovača)
            riadok_priebezne(&self.v, &mut s);
        }
        for (k, p) in hned {
            dorucenie(&k, p);
        }
    }

    /// **H58: predčítanie** – plagáty (logá), ktoré obrazovka ešte neukazuje (susedné rady, ďalšia strana), v poradí
    /// priority. Idú až po všetkých viditeľných (všetkých skupín) a len keď krabička nie je teplá (pod cieľom
    /// strážcu o [`PREDCITANIE_POD_CIELOM`] °C) – inak sa zahodia. Výsledok len do pamäte (RAM a karta), nedoručuje
    /// sa: keď ho obrazovka zažiada ([`Plagaty::nastav`]), doručí sa hneď z RAM. Nový zoznam skupiny nahradí starý
    /// (čo v ňom nie je, sa nestiahne; rozbehnuté dobehne); najviac [`NAJVIAC_PREDCITANIA`]. Prázdny zoznam =
    /// koniec predčítania skupiny (obrazovka sa zavrela).
    ///
    /// **H65:** ďalšie zo zoznamu (najviac štvrtina RAM – [`VOPRED_ZOZNAM`]), ktoré sú **na karte**, sa načítajú z karty
    /// do RAM vopred – len pri pokoji (bez klávesu [`POKOJ_VOPRED`]) a chlade, keď nič iné nebeží, nikdy zo siete
    /// ([`vopred_z_karty`]); nový zoznam skupiny nahradí jej starý.
    pub fn predcitaj(&self, skupina: Skupina, druh: Druh, ziadosti: Vec<Ziadost>) {
        let jazyk = self.jazyk_aktivny(druh);
        let najviac_vopred = najviac_vopred(self.v.limit_ram(druh), VOPRED_ZOZNAM);
        let mut s = self.v.stav();
        let ostatne: VecDeque<Uloha> =
            std::mem::take(&mut s.predcitanie).into_iter().filter(|u| u.skupina != skupina).collect();
        let ostatne_vopred: VecDeque<Vopred> = std::mem::take(&mut s.vopred)
            .into_iter()
            .filter(|x| !matches!(x, Vopred::Uloha(u) if u.skupina == skupina))
            .collect();
        let s_kartou = self.v.karta.is_some() && !s.karta.vypnuta;
        let teraz = Instant::now();
        let mut v_zozname = HashSet::new();
        let mut nove = Vec::new();
        let mut vopred = Vec::new();
        for z in ziadosti {
            let z = if jazyk { s_jazykom(z) } else { z };
            let pamat = z.pamat_druhu(druh);
            // H60: aj ten istý obrázok v inej šírke v RAM – zmenší sa, až keď ho obrazovka zažiada
            let netreba = s.ram(druh).ma(&pamat)
                || (!druh.je_logo() && s.ram(druh).ina_sirka(&z.obraz(druh), z.sirka).is_some())
                || (s.ram(druh).subory > 0 && s.ram(druh).ma_subor(&odtlacok_druhu(&pamat, druh)))
                || s.bezi.contains_key(&pamat)
                || s.nejde(&z, druh)
                || s.fronta.iter().any(|u| u.pamat == pamat);
            if netreba || !v_zozname.insert(pamat.clone()) {
                continue;
            }
            let u = Uloha { skupina, z, druh, pamat, od: teraz, predcitanie: true, vopred: false };
            if nove.len() < NAJVIAC_PREDCITANIA {
                nove.push(u);
                continue;
            }
            // H65: ďalšie len z karty do RAM (zoznam súborov už známy → len tie, ktoré na karte sú)
            if !s_kartou || vopred.len() >= najviac_vopred {
                break;
            }
            if s.karta.index.as_ref().is_none_or(|ix| na_karte(&u, ix, &s.karta).is_some()) {
                vopred.push(Vopred::Uloha(Uloha { vopred: true, ..u }));
            }
        }
        let je = !nove.is_empty() || !vopred.is_empty();
        s.predcitanie = nove.into_iter().chain(ostatne).collect();
        // H65: zoznam obrazovky pred rozohriatím po štarte (bližšie k tomu, čo sa ukáže)
        s.vopred = vopred.into_iter().chain(ostatne_vopred).collect();
        if je {
            self.v.zmena.notify_all();
        }
    }

    /// **H216 – šetrič „Filmy zo servera médií“:** ktoré žiadosti majú obrázok na karte (tá istá šírka, ten istý
    /// obrázok v inej šírke, meno spred H60) – podľa indexu karty, bez čítania súborov; index sa pri prvom použití
    /// načíta (karta sa pripojí raz za proces). Sieť nikdy. Bez karty (vypnutá, nejde) všetko `false`.
    pub fn na_karte(&self, ziadosti: &[Ziadost]) -> Vec<bool> {
        let v = &*self.v;
        let ulohy: Vec<Uloha> = ziadosti.iter().cloned().map(uloha_setrica).collect();
        let nic = || vec![false; ulohy.len()];
        if v.karta.is_none() || v.stav().karta.vypnuta {
            return nic();
        }
        if v.stav().karta.index.is_none() {
            let Ok(o) = OtvorenaKarta::otvor(v) else { return nic() };
            nacitaj_kartu(v, o.priecinok());
        }
        let s = v.stav();
        let Some(ix) = s.karta.index.as_ref() else { return nic() };
        ulohy.iter().map(|u| na_karte(u, ix, &s.karta).is_some()).collect()
    }

    /// **H216:** bajty obrázka (JPEG zmenšený na šírku karty) **len z karty** – sieť nikdy; RAM nie (tam je
    /// dekódovaný – šetrič si obrázok dekóduje sám rovno na svoje plátno). `None` = na karte nie je alebo karta nejde.
    pub fn z_karty(&self, z: &Ziadost) -> Option<Vec<u8>> {
        let v = &*self.v;
        v.karta.as_ref()?;
        let u = uloha_setrica(z.clone());
        let meno = {
            let s = v.stav();
            if s.karta.vypnuta {
                return None;
            }
            s.karta.index.as_ref().map(|ix| na_karte(&u, ix, &s.karta))
        };
        if meno == Some(None) {
            return None;
        }
        let o = OtvorenaKarta::otvor(v).ok()?;
        let meno = match meno {
            Some(m) => m,
            None => {
                nacitaj_kartu(v, o.priecinok());
                let s = v.stav();
                s.karta.index.as_ref().and_then(|ix| na_karte(&u, ix, &s.karta))
            }
        }?;
        let data = fs::read(cesta(v, o.priecinok(), &meno.0)).ok()?;
        (!data.is_empty()).then_some(data)
    }

    /// **H117:** najširší plagát obrázka (cesta servera alebo kľúč titulu) v RAM v hocijakej šírke ([`plagat_z_ram`]).
    pub fn najsirsi_v_ram(&self, cesta: &str, titul: Option<&str>) -> Option<Plagat> {
        let mut s = self.v.stav();
        let ram = s.ram(Druh::Plagat);
        let mut najsirsi: Option<(usize, &String)> = None;
        for (k, (p, _)) in &ram.mapa {
            let Some((obraz, w)) = k.rsplit_once('#') else { continue };
            if k.starts_with('@') || w.is_empty() || !w.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            let zhoda = titul.is_some_and(|t| obraz == t) || obraz_s_cestou(obraz, cesta);
            if zhoda && najsirsi.is_none_or(|(nw, _)| p.w > nw) {
                najsirsi = Some((p.w, k));
            }
        }
        let k = najsirsi?.1.clone();
        ram.daj(&k)
    }

    /// **H65:** kláves ovládača – z karty do RAM vopred sa preruší (aj rozbehnuté – po ďalšom súbore) a pokračuje
    /// po pokoji. Bez zámku a bez budenia vlákien.
    pub fn klaves(&self) {
        let ms = self.v.od.elapsed().as_millis() as u64 + 1;
        self.v.klaves.store(ms, Ordering::Relaxed);
        self.v.klavesov.fetch_add(1, Ordering::Relaxed);
    }

    /// **H65: rozohriatie po štarte Domova** – raz: nie skôr ako `od` a po `pokoj` bez klávesu (a v chlade, keď nič
    /// iné nebeží) sa z karty do RAM načítajú plagáty úvodu obrazoviek (S3 najprv) a potom najnovšie použité podľa
    /// času použitia v indexe karty – najviac polovica RAM ([`VOPRED_ROZOHRIATIE`]). Prerušiteľné klávesom.
    pub fn rozohrej(&self, od: Instant, pokoj: Duration) {
        if self.v.karta.is_none() {
            return;
        }
        self.v.stav().rozohriatie = Some((od, pokoj));
        self.v.zmena.notify_all();
    }

    /// **H65:** obrazovka skupiny sa otvorila – viditeľné plagáty počas [`UVOD_OKNO`] od jej prvého zoznamu sú jej
    /// úvod (do `STAV.TXT`; rozohriatie po ďalšom štarte ich načíta najprv).
    pub fn otvorena(&self, skupina: Skupina) {
        self.v.stav().uvod_zber.insert(skupina, None);
    }

    /// **H72:** obrazovka skupiny sa zatvorila – riadok dávky hneď, ak v nej niečo je (aj plagáty doručené len z RAM,
    /// pri ktorých žiadne vlákno nepracovalo – na konci dávky by sa nezapísali); dávka, ktorá ešte beží, má v riadku
    /// koľko beží a čaká. Úvod obrazovky (H65) sa skončí.
    pub fn zatvorena(&self, skupina: Skupina) {
        let mut s = self.v.stav();
        s.uvod_zber.remove(skupina);
        // H78: držaný oddiel karty uvoľní vlákno služby (nie slučka obrazovky)
        if s.drzana.is_some() {
            s.drzanie_uvolnit = true;
            self.v.zmena.notify_all();
        }
        if s.stat.je_co() {
            zapis_riadok(&self.v, &mut s, Some(&format!("pri zatvorení {skupina}")));
        }
    }

    /// **H65:** Domov má obrazovku (`false` = film – obrazovku má prehrávač): bez nej sa z karty vopred nič
    /// nenačítava (ani rozbehnuté ďalej) – zoznamy počkajú na návrat obrazovky a ďalší pokoj.
    pub fn obrazovka(&self, ma: bool) {
        let mut s = self.v.stav();
        s.bez_obrazovky = !ma;
        // H78: film – držaný oddiel karty uvoľní vlákno služby
        if !ma && s.drzana.is_some() {
            s.drzanie_uvolnit = true;
        }
        if ma || s.drzanie_uvolnit {
            self.v.zmena.notify_all();
        }
    }

    /// Počet žiadostí vo fronte (skúšky).
    #[cfg(test)]
    fn vo_fronte(&self) -> usize {
        self.v.stav().fronta.len()
    }
}

impl Plagaty {
    /// **H149 d1:** zápis nezapísaných plagátov na kartu pri konci procesu – po dávkach (bežiaci zápis iného vlákna
    /// počká), kódovanie skončí po `limit`; zvyšok sa stratí. `Some(riadok)` = bolo čo zapísať (len počty).
    ///
    /// **H152 (nález H150 D3):** termín platí aj pre zápis súborov a pre zápis vlákna služby, ktorý práve beží
    /// ([`StavKarty::termin_konca`] – do konca procesu); kódovanie nechá čas na zápis zakódovaných
    /// ([`zakoduj_odlozene`]). Po termíne sa najviac [`DOPIS_DOBEH`] čaká, kým zápis vlákna služby dobehne (žiadny
    /// rozpísaný súbor pri konci procesu).
    ///
    /// **H158 (nález H157 D3):** od začiatku `dopis` služba nový zápis nezačne ([`StavKarty::koniec_procesu`] pod
    /// zámkom stavu – predtým až po termíne, a `dopis` často skončí skôr, pri `pred == 0` hneď); na zápis, ktorý už
    /// beží, sa čaká aj pri `pred == 0`.
    pub fn dopis(&self, limit: Duration) -> Option<String> {
        let v = &self.v;
        v.karta.as_ref()?;
        let od = Instant::now();
        let termin = od + limit;
        let pred = {
            let mut s = v.stav();
            s.karta.termin_konca = Some(s.karta.termin_konca.map_or(termin, |t| t.min(termin)));
            s.karta.koniec_procesu = true;
            s.karta.na_kodovanie.len() + s.karta.na_zapis.len()
        };
        if pred == 0 {
            dobeh_zapisu(v, termin);
            return None;
        }
        loop {
            let mut s = v.stav();
            let caka = s.karta.na_kodovanie.len() + s.karta.na_zapis.len();
            if caka == 0 || s.karta.vypnuta {
                break;
            }
            if Instant::now() >= termin {
                break;
            }
            if s.karta.zapis_bezi {
                // zapisuje vlákno služby – počkať (krátko, len pri konci procesu)
                drop(s);
                std::thread::sleep(Duration::from_millis(20));
                continue;
            }
            let (z, k) = vezmi_zapis(&mut s);
            drop(s);
            zapis_na_kartu(v, z, k, Prerusenie::Termin(termin));
            // H152: kolo bez pokroku (do termínu by sa už nestihlo nič) – koniec, nie kolá s otváraním karty
            let s = v.stav();
            if s.karta.na_kodovanie.len() + s.karta.na_zapis.len() >= caka {
                break;
            }
        }
        dobeh_zapisu(v, termin);
        let zostalo = {
            let s = v.stav();
            s.karta.na_kodovanie.len() + s.karta.na_zapis.len()
        };
        Some(format!(
            "plagáty: koniec Domova – na kartu spracovaných {} z {pred}, nezapísaných {zostalo} ({} ms)",
            pred.saturating_sub(zostalo),
            od.elapsed().as_millis()
        ))
    }
}

/// Koniec služby (skúšky): vlákna dobehnú a skončia.
#[cfg(test)]
impl Plagaty {
    fn skonci(&self) {
        self.v.stav().koniec = true;
        self.v.zmena.notify_all();
    }
}

/// Čo má vlákno robiť.
enum Praca {
    Uloha(Uloha),
    /// zápis na kartu: hotové súbory (meno, bajty) a dávka na kódovanie (H149 D1 – vzatá pod zámkom stavu)
    Zapis(Vec<(String, Vec<u8>)>, Vec<(String, bool, Plagat)>),
    /// H60: údržba karty (staré, limity, voľné miesto) – raz za deň, keď služba nemá prácu
    Udrzba,
    /// H65: z karty do RAM vopred (pri pokoji a chlade, keď nič iné nebeží) – [`vopred_z_karty`]
    Vopred,
    /// H65: rozohriatie po štarte Domova (raz) – [`rozohrej_z_karty`]
    Rozohriatie,
    /// **H78:** plagát prečítaný z karty – dekódovanie mimo zámku karty a doručenie ([`dekoduj_z_karty`])
    ZKarty(ZKarty),
}

/// **H78:** dávka čítania z karty – začiatok (pred pripojením oddielu) a či už bol doručený jej prvý plagát
/// (riadok dávky: `prvý z karty`).
struct DavkaKarty {
    od: Instant,
    prvy: std::sync::atomic::AtomicBool,
}

/// **H78:** plagát prečítaný z karty (bajty súboru, pod zámkom karty len čítanie) – dekóduje ho a doručí mimo zámku
/// vlákno, ktoré dávku čítalo, alebo (mimo tepla) ktorékoľvek voľné vlákno služby.
struct ZKarty {
    u: Uloha,
    /// meno súboru na karte; `ina` = ten istý obrázok v inej šírke (H60)
    meno: String,
    ina: bool,
    data: Vec<u8>,
    davka: Arc<DavkaKarty>,
}

thread_local! {
    /// **H78:** koľko otvorení karty (zámok `kontrola_karty::ZAPIS` a pripojený oddiel) drží toto vlákno – dekódovanie
    /// z karty sa započíta „pod zámkom“, ak nie je 0 (má byť vždy 0; riadok dávky a skúšky).
    static KARTA_OTVORENA: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// **H78:** otvorená karta služby ([`MiestoS3::otvor`]) – počíta sa vo vlákne ([`KARTA_OTVORENA`]); pri zániku sa
/// oddiel odpojí a pustí sa zámok karty (ako doteraz `Otvorene`); `true` = na krabičke pred tým `syncfs`.
struct OtvorenaKarta(crate::s3::Otvorene, bool);

impl OtvorenaKarta {
    fn otvor(v: &Vnutro) -> io::Result<OtvorenaKarta> {
        let Some(miesto) = v.karta.as_ref() else {
            return Err(io::Error::new(io::ErrorKind::NotFound, "bez karty"));
        };
        let f = faza(v, "otvorenie karty");
        let o = miesto.otvor()?;
        drop(f);
        KARTA_OTVORENA.with(|c| c.set(c.get() + 1));
        Ok(OtvorenaKarta(o, v.drzat_pripojene))
    }

    fn priecinok(&self) -> &Path {
        self.0.priecinok()
    }
}

impl Drop for OtvorenaKarta {
    fn drop(&mut self) {
        // H78: oddiel môže byť ešte držaný ([`DrzanaKarta`]) – odpojenie bodu S3 by potom nič nezapísalo; zápisy
        // a mazanie tohto otvorenia preto na kartu ešte pod zámkom (bez držania by ich jadro zapísalo pri odpojení)
        if self.1
            && let Ok(f) = fs::File::open(self.0.priecinok())
        {
            let _ = crate::sys::zapis_suborovy_system(&f);
        }
        KARTA_OTVORENA.with(|c| c.set(c.get().saturating_sub(1)));
    }
}

/// **H78:** po koľkých sekundách bez čítania karty sa držaný oddiel ([`DrzanaKarta`]) uvoľní.
pub const DRZANIE_NECINNOST: Duration = Duration::from_secs(30);

/// H78: bod pripojenia na chvíľu – priečinok plagátov sa sem pripojí (bind), otvorí a hneď lenivo odpojí.
const BOD_DRZANIA: &str = "/run/sklenik/plagaty-karta";

/// **H78 – oddiel karty držaný počas obrazovky s plagátmi** (vlastník 8. 12.: „zobrazovanie plagátov urýchliť na
/// maximum … z karty je to rýchlejšie ako z internetu“; analýza H72 bod 3). Doteraz sa oddiel pripájal a odpájal pri
/// každej dávke (mount vfat, výber oddielu, `priprav_koren`, mkdir) a po odpojení jadro zahodilo vyrovnávaciu pamäť
/// priečinkov – ďalšia dávka hľadala mená v priečinkoch FAT (~3 700 súborov, ~370 kB) znova z karty.
///
/// Teraz prvá dávka obrazovky (pod zámkom karty, ako doteraz) pripojí priečinok plagátov ešte raz na vlastný bod
/// (bind), otvorí ho a **hneď lenivo odpojí** (`MNT_DETACH`): v mennom priestore nič neostane, ale súborový systém žije,
/// kým je priečinok otvorený – ďalšie dávky čítajú cez `/proc/self/fd/N` **bez zámku karty a bez pripájania**
/// a vyrovnávacia pamäť jadra ostáva. Zámok karty (`kontrola_karty::ZAPIS`) sa nedrží – S3, nastavenia a kontrola
/// karty nečakajú na obrazovku. Zápisy a mazanie ďalej len pod zámkom cez bod S3 (atomicky ako doteraz) a pred
/// pustením zámku `syncfs` ([`OtvorenaKarta`]). Uvoľní sa po [`DRZANIE_NECINNOST`] bez čítania, pri zatvorení
/// obrazovky, filme, chybe čítania (vytiahnutá karta – potom ako doteraz: pripojenie, chyba, len RAM) a na konci
/// procesu (jadro zatvorí priečinok sám – nič neostane pripojené ani po páde).
struct DrzanaKarta {
    /// koreň priečinka pamäte plagátov: `/proc/self/fd/N` (v skúškach obyčajná cesta)
    koren: PathBuf,
    /// otvorený priečinok na lenivo odpojenom pripojení – drží súborový systém; `None` v skúškach
    _priecinok: Option<fs::File>,
}

/// H78: podrží oddiel otvorenej karty ([`DrzanaKarta`]). Volať pod zámkom karty (`o` žije). Bez pripojenia
/// (skúšky – obyčajný priečinok) len cesta.
fn drz_kartu(v: &Vnutro, o: &OtvorenaKarta) -> io::Result<DrzanaKarta> {
    if !v.drzat_pripojene {
        return Ok(DrzanaKarta { koren: o.priecinok().to_path_buf(), _priecinok: None });
    }
    use std::os::fd::AsRawFd;
    fs::create_dir_all(BOD_DRZANIA)?;
    // zvyšok po páde presne medzi pripojením a odpojením (nemalo by byť nič)
    let _ = crate::sys::odpoj_s(BOD_DRZANIA, true);
    crate::sys::pripoj(&o.priecinok().to_string_lossy(), BOD_DRZANIA, "none", crate::sys::MS_BIND)?;
    let f = fs::File::open(BOD_DRZANIA);
    // vždy hneď lenivo odpojiť – aj keď otvorenie zlyhalo
    let odpojene = crate::sys::odpoj_s(BOD_DRZANIA, true);
    let f = f?;
    odpojene?;
    let koren = PathBuf::from(format!("/proc/self/fd/{}", f.as_raw_fd()));
    if !koren.is_dir() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "/proc/self/fd nejde"));
    }
    Ok(DrzanaKarta { koren, _priecinok: Some(f) })
}

/// H58: ďalšia práca – viditeľné, potom predčítanie (nie v teple), potom zápis na kartu; inak spánok na podmienke
/// (bez časovača – vlákno naprázdno nebeží). V teple (cieľ strážcu) práca CPU po jednom (H72). H60: po zápise
/// údržba karty, ak je čas (rozhodne koniec dávky – [`treba_udrzbu`]). H65: nakoniec z karty do RAM vopred – keď nič
/// iné nebeží ani nečaká, pri pokoji a chlade; kým pokoj nenastal, čaká jedno vlákno s časovačom do konca pokoja
/// (len keď vopred niečo čaká – inak bez časovača).
fn dalsia_praca(v: &Vnutro) -> Option<Praca> {
    let mut s = v.stav();
    loop {
        if s.koniec {
            return None;
        }
        // H78: plagát prečítaný z karty pred všetkým ostatným – len dekódovanie (bajty sú v RAM), viditeľný
        if s.pracuje < v.vlakien
            && let Some(x) = s.z_karty.pop_front()
        {
            s.pracuje += 1;
            return Some(Praca::ZKarty(x));
        }
        let ma_pracu = !s.fronta.is_empty()
            || !s.predcitanie.is_empty()
            || !s.vopred.is_empty()
            || s.rozohriatie.is_some();
        let teplota = if ma_pracu { v.teplota(&mut s) } else { None };
        // H72: na cieli strážcu pracujú všetky vlákna (sťahovanie a karta – čakanie), ale práca CPU po jednom
        // ([`brana_cpu`]); predtým len jedno vlákno – rad log na 02 čakal 25 s
        let horuca = teplota.is_some_and(|t| t >= v.teplo.ciel);
        if ma_pracu {
            s.cpu_po_jednom = horuca;
        }
        let povolenych = v.vlakien;
        let teplo = teplota.is_some_and(|t| t >= v.teplo.ciel - PREDCITANIE_POD_CIELOM);
        // H287: predchladenie – z karty do RAM vopred počká (nezahodí sa – pôjde pri ďalšej práci po uvoľnení)
        let drz_vopred =
            !teplo && (!s.vopred.is_empty() || s.rozohriatie.is_some()) && v.teplo.predchladenie();
        if drz_vopred {
            crate::predchladenie::nahlas_odklad(crate::predchladenie::Druh::Plagaty);
        }
        // H72: zahodené v teple v tomto kroku (predčítanie, vopred)
        let mut zahodene = 0;
        if teplo {
            // H65: chladný systém – v teple ani z karty vopred (obrazovka pošle nový zoznam pri ďalšom pohybe);
            // H72: rozohriatie po štarte sa len odloží
            zahodene += zahod_vopred(v, &mut s, teplota);
        }
        // H88: kým si iné vlákno zostavuje dávku karty ([`zacni`] – zobudí ostatné), z fronty sa neberie
        if s.pracuje < povolenych && s.vybera == 0 {
            // H72: v teple logá (malé, lacné dekódovanie) pred plagátmi – plagáty ich nepredbiehajú
            let i = if horuca { s.fronta.iter().position(|u| u.druh.je_logo()).unwrap_or(0) } else { 0 };
            if let Some(u) = s.fronta.remove(i) {
                s.pracuje += 1;
                s.vybera += 1;
                return Some(Praca::Uloha(u));
            }
            if teplo {
                // chladný systém: v teple sa zo siete nepredčítava (obrazovka pošle nový zoznam pri ďalšom pohybe);
                // H72: počet do riadku dávky. **H194** (vlastník 10. 12. 18:20 na 02 pri 65 °C – prepínanie Filmy ↔
                // Seriály pomalé, „predčítanie zahodené v teple 12“ a potom plagáty zo siete po 1,2 s): predčítanie,
                // ktoré je na karte, ostáva – čítanie karty je lacné a dekódovanie ide v teple bránou CPU po jednom
                // (H72) za viditeľnými; zahodí sa len sieťové
                let pred = std::mem::take(&mut s.predcitanie);
                let karta = s.karta.index.as_ref().filter(|_| v.karta.is_some() && !s.karta.vypnuta);
                let (z_karty, zo_siete): (VecDeque<Uloha>, VecDeque<Uloha>) =
                    pred.into_iter().partition(|x| {
                        s.ram.ma(&x.pamat) || karta.is_some_and(|ix| na_karte(x, ix, &s.karta).is_some())
                    });
                zahodene += zo_siete.len();
                s.stat.predcitanie_teplo += zo_siete.len();
                s.predcitanie = z_karty;
            }
            if let Some(u) = s.predcitanie.pop_front() {
                s.pracuje += 1;
                s.vybera += 1;
                return Some(Praca::Uloha(u));
            }
        }
        // **H72 – príčina chýbajúceho riadku dávky na 02:** predčítanie (a vopred) zahodené v teple **po** poslednom
        // konci práce – nič už nebeží ani nečaká, dávka sa skončila tu. Predtým sa riadok písal len na konci práce
        // vlákna, keď je predčítanie prázdne; v teple (≥ cieľ − 3 °C, na 02 bežne 52–53 °C) obrazovka po každom
        // klávese poslala predčítanie, to pri poslednom konci práce ešte čakalo – riadok sa nezapísal nikdy.
        if zahodene > 0 && s.pracuje == 0 && s.fronta.is_empty() && s.predcitanie.is_empty() {
            s.vyber_zmeneny |= koniec_davky(v, &mut s);
        }
        // H72: aj len nové chýbajúce logá (stav na kartu bez súboru). **H149 D1:** najviac jedno vlákno naraz
        // (zápis sa do `pracuje` nepočíta – predtým pri nečinnosti zapisovali všetky vlákna, každé svojich 12, a ďalšia
        // obrazovka čakala) a počas filmu nie (obrazovku má prehrávač – zapíše sa po návrate, ako vopred H65)
        if (!s.karta.na_zapis.is_empty() || !s.karta.na_kodovanie.is_empty() || s.karta.neexistuju_zapisat)
            && s.pracuje == 0
            && s.fronta.is_empty()
            && !s.karta.zapis_bezi
            && !s.bez_obrazovky
            && !s.karta.koniec_procesu
        {
            s.karta.neexistuju_zapisat = false;
            let (z, k) = vezmi_zapis(&mut s);
            return Some(Praca::Zapis(z, k));
        }
        if s.karta.udrzba_caka
            && s.pracuje == 0
            && s.fronta.is_empty()
            && s.predcitanie.is_empty()
            && !s.karta.koniec_procesu
        {
            s.karta.udrzba_caka = false;
            s.karta.udrzba_v_behu = Some(Instant::now());
            return Some(Praca::Udrzba);
        }
        // H65: z karty do RAM vopred – posledné (nič iné nebeží ani nečaká); H72: v teple nie (rozohriatie čaká bez
        // časovača – skúsi sa pri ďalšej práci, keď vychladne)
        let mut budik = None;
        if s.pracuje == 0 && s.fronta.is_empty() && s.predcitanie.is_empty() && !teplo && !drz_vopred {
            match vopred_praca(v, &mut s) {
                Ok(p) => {
                    s.pracuje += 1;
                    return Some(p);
                }
                Err(t) => budik = t,
            }
        }
        // H78: držaný oddiel karty – uvoľniť po nečinnosti alebo na žiadosť (zatvorená obrazovka, film); inak budík
        // (jedno vlákno s časovačom, raz – potom spánok bez časovača)
        if s.drzana.is_some() {
            let dokedy = s.drzana_pouzita + s.drzanie_necinnost;
            if s.drzanie_uvolnit || Instant::now() >= dokedy {
                let d = s.drzana.take();
                s.drzanie_uvolnit = false;
                drop(s);
                // posledný odkaz: jadro zapíše, čo čaká, a súborový systém odpojí – mimo zámku stavu
                drop(d);
                s = v.stav();
                continue;
            }
            budik = Some(budik.map_or(dokedy, |b: Instant| b.min(dokedy)));
        } else {
            s.drzanie_uvolnit = false;
        }
        s = match budik {
            Some(t) if !s.vopred_budik => {
                s.vopred_budik = true;
                let d = t.saturating_duration_since(Instant::now()) + Duration::from_millis(5);
                let mut g = match v.zmena.wait_timeout(s, d) {
                    Ok((g, _)) => g,
                    Err(e) => e.into_inner().0,
                };
                g.vopred_budik = false;
                g
            }
            // **H142 – poistka proti stratenému zobudeniu** (02 X96 8. 12. 21:02: 8 log IPTV čakalo vo fronte 39 s –
            // `ešte beží 1, vo fronte 8` –, hoci ostatné vlákna nemali čo robiť; príčina nie je istá [H]): kým vo
            // fronte niečo čaká, vlákno spí najviac POISTKA_ZOBUDENIA – len vtedy, nie naprázdno. Ak sa zobudí
            // časovačom a prácu vziať môže, zobudenie sa stratilo – počet do riadku `PLAGATY` (`zobudene_casom=`).
            _ if !s.fronta.is_empty() || !s.z_karty.is_empty() => {
                let (mut g, casovac) = match v.zmena.wait_timeout(s, POISTKA_ZOBUDENIA) {
                    Ok((g, t)) => (g, t.timed_out()),
                    Err(e) => {
                        let (g, t) = e.into_inner();
                        (g, t.timed_out())
                    }
                };
                let mohlo = g.pracuje < v.vlakien
                    && (!g.z_karty.is_empty() || (g.vybera == 0 && !g.fronta.is_empty()));
                if casovac && mohlo {
                    g.stat.zobudene_casom += 1;
                }
                g
            }
            _ => v.zmena.wait(s).unwrap_or_else(|e| e.into_inner()),
        };
    }
}

/// **H142:** najdlhší spánok vlákna služby, kým vo fronte niečo čaká ([`dalsia_praca`] – poistka proti stratenému
/// zobudeniu; bez práce vo fronte vlákno spí bez časovača).
const POISTKA_ZOBUDENIA: Duration = Duration::from_secs(2);

/// H65: v teple sa vopred z karty nenačítava – zoznamy obrazoviek sa zahodia (počet do riadku dávky).
/// **H72:** rozohriatie po štarte Domova sa nezahodí, len **odloží** (raz riadok s teplotou): skúsi sa pri ďalšej
/// práci služby, keď krabička vychladne (bez časovača). Predtým sa v teple zahodilo bez riadku – 02 X96 7. 12.
/// 20:07 po skúške filmu (52,0–53,1 °C) riadok „vopred po štarte Domova“ chýbal, 19:43 pri 51,3–51,7 °C bol.
fn zahod_vopred(v: &Vnutro, s: &mut Stav, teplota: Option<f64>) -> usize {
    let n = s.vopred.len();
    if n > 0 {
        s.vopred.clear();
        s.stat.vopred_teplo += n;
    }
    if s.rozohriatie.is_some() && !std::mem::replace(&mut s.rozohriatie_odlozene, true) {
        let t = teplota.map_or_else(|| "?".to_string(), |t| format!("{t:.1}").replace('.', ","));
        let pod = format!("{:.1}", v.teplo.ciel - PREDCITANIE_POD_CIELOM).replace('.', ",");
        (v.zaznam)(format!(
            "plagáty: vopred po štarte Domova – odložené, krabička teplá ({t} °C; z karty do RAM len pod {pod} °C) – \
             skúsi sa pri ďalšej práci v chlade"
        ));
    }
    n
}

/// H65: z karty do RAM vopred teraz? `Ok` = práca (rozohriatie, potom zoznamy), `Err(Some(t))` = až po pokoji
/// (čas `t`), `Err(None)` = nič. Teplo rozhodol volajúci ([`zahod_vopred`]).
fn vopred_praca(v: &Vnutro, s: &mut Stav) -> Result<Praca, Option<Instant>> {
    // film: obrazovku má prehrávač – nič (bez časovača; návrat obrazovky zobudí)
    if (s.vopred.is_empty() && s.rozohriatie.is_none()) || s.bez_obrazovky {
        return Err(None);
    }
    if v.karta.is_none() || s.karta.vypnuta {
        s.vopred.clear();
        s.rozohriatie = None;
        return Err(None);
    }
    let teraz = Instant::now();
    let klaves = v.posledny_klaves();
    let mut budik = None;
    if let Some((od, pokoj)) = s.rozohriatie {
        let start = klaves.map_or(od, |k| od.max(k + pokoj));
        if teraz >= start {
            s.rozohriatie = None;
            return Ok(Praca::Rozohriatie);
        }
        budik = Some(start);
    }
    if !s.vopred.is_empty() {
        let start = klaves.map_or(teraz, |k| k + s.pokoj);
        if teraz >= start {
            return Ok(Praca::Vopred);
        }
        budik = Some(budik.map_or(start, |b: Instant| b.min(start)));
    }
    Err(budik)
}

/// H60: treba údržbu karty? Karta sa už v tomto behu použila, posledná údržba (podľa `STAV.TXT` a času zo siete)
/// pred viac ako [`UDRZBA_PO`]; bez času zo siete raz za beh.
fn treba_udrzbu(v: &Vnutro, s: &Stav) -> bool {
    if v.karta.is_none() || s.karta.vypnuta || s.karta.index.is_none() || s.karta.udrzba_caka {
        return false;
    }
    if s.karta.udrzba_v_behu.is_some_and(|t| t.elapsed() < UDRZBA_PO) {
        return false;
    }
    match ((v.hodiny)(), s.karta.udrzba) {
        (Some(teraz), Some(posledna)) => teraz.duration_since(posledna).ok().is_none_or(|d| d >= UDRZBA_PO),
        _ => s.karta.udrzba_v_behu.is_none(),
    }
}

/// Práca jedného vlákna služby. **H72:** panika pri jednej práci (poškodený obrázok, chyba v kóde) vlákno
/// nezastaví – úlohy, ktoré vybavovalo, sa uvoľnia (zlyhanie, nie večné „beží“) a počet pracujúcich sa vráti; inak by
/// služba prišla o vlákno a riadok dávky by sa už nikdy nezapísal (výstup chýb procesu TV nikam nejde).
fn pracuj(v: &Vnutro) {
    let mut stahovac: Option<Box<dyn Stahovac>> = None;
    while let Some(p) = dalsia_praca(v) {
        // zápis na kartu a údržba sa medzi pracujúce nepočítajú (bez konca práce)
        let pocita = matches!(p, Praca::Uloha(_) | Praca::Vopred | Praca::Rozohriatie | Praca::ZKarty(_));
        // H142: fáza práce (priebežný riadok dávky – čo beží dlho)
        let f = faza(
            v,
            match &p {
                Praca::Uloha(_) => "úloha",
                Praca::Zapis(..) => "zápis na kartu",
                Praca::Udrzba => "údržba karty",
                Praca::Vopred | Praca::Rozohriatie => "z karty vopred",
                Praca::ZKarty(_) => "z karty",
            },
        );
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| vykonaj(v, p, &mut stahovac)));
        drop(f);
        if let Some(m) = v.fazy.get(INDEX_VLAKNA.with(|c| c.get())) {
            *m.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
        if let Err(e) = r {
            stahovac = None;
            po_panike(v, e.as_ref());
        }
        if pocita {
            koniec_prace(v);
        }
    }
}

/// Jedna práca vlákna (bez konca práce – ten volá [`pracuj`] aj po panike).
fn vykonaj(v: &Vnutro, p: Praca, stahovac: &mut Option<Box<dyn Stahovac>>) {
    let u = match p {
        // H149 D1: pri nečinnosti – kódovanie sa preruší, keď pribudne viditeľný plagát (zvyšok nabudúce)
        Praca::Zapis(z, k) => return zapis_na_kartu(v, z, k, Prerusenie::Fronta),
        Praca::Udrzba => return udrzba(v),
        // H65: z karty do RAM vopred (jedno vlákno, nič iné nebeží)
        Praca::Vopred => return vopred_z_karty(v, None),
        Praca::Rozohriatie => return rozohrej_z_karty(v),
        // H78: plagát dávky iného vlákna – úloha je teraz tohto vlákna (panika ju uvoľní)
        Praca::ZKarty(x) => {
            rozbehnuta(&x.u);
            return dekoduj_z_karty(v, x, stahovac);
        }
        Praca::Uloha(u) => u,
    };
    let Some(dalsie) = zacni(v, &u) else { return };
    // karta (dávka), potom sieť
    let mut ulohy = vec![u];
    ulohy.extend(dalsie);
    // **H78:** pod zámkom karty len čítanie bajtov; dekódovanie a doručenie po jednom mimo zámku – prvý (viditeľný)
    // plagát nečaká na dekódovanie celej dávky. Mimo tepla zvyšok dávky môžu dekódovať aj ostatné voľné vlákna;
    // v teple (H72) a pri jednom vlákne dekóduje toto vlákno po jednom v poradí obrazovky.
    let rozdelit = !v.stav().cpu_po_jednom && v.vlakien > 1;
    // daj ďalšiemu voľnému vláknu (úloha prejde na to vlákno – panika ju uvoľní tam)
    let daj_inym = |x: ZKarty| {
        dobehnuta(&x.u.pamat);
        v.stav().z_karty.push_back(x);
        v.zmena.notify_one();
    };
    // držaný oddiel (bez zámku): každý plagát hneď po prečítaní – prvý dekóduje toto vlákno, ďalšie (mimo tepla)
    // ostatné vlákna, kým toto číta ďalej
    let mut prvy_hned = true;
    let (z_karty, zo_siete) = citaj_z_karty(v, ulohy, &mut |x| {
        if rozdelit && !std::mem::replace(&mut prvy_hned, false) {
            daj_inym(x);
        } else {
            prvy_hned = false;
            dekoduj_z_karty(v, x, stahovac);
        }
    });
    // pod zámkom prečítaná dávka: zvyšok ostatným, prvý toto vlákno
    let mut z_karty = z_karty.into_iter();
    let prvy = z_karty.next();
    if rozdelit {
        z_karty.for_each(&daj_inym);
        if let Some(x) = prvy {
            dekoduj_z_karty(v, x, stahovac);
        }
        // pomoc s ďalšími plagátmi z karty (aj iných dávok), kým nejaké čakajú
        loop {
            let Some(x) = v.stav().z_karty.pop_front() else { break };
            rozbehnuta(&x.u);
            dekoduj_z_karty(v, x, stahovac);
        }
    } else {
        for x in prvy.into_iter().chain(z_karty) {
            dekoduj_z_karty(v, x, stahovac);
        }
    }
    for u in zo_siete {
        stiahni_a_hotovo(v, u, stahovac);
    }
}

/// Plagát zo siete (sťahovač vlákna – trvalé spojenia) a výsledok: hotovo, zlyhanie, odklad.
/// **H512:** meno plagátu titulu Kinovne, ktorý server zberača pozbieral z TMDB ([`pd::meno_titulu`]) – len plagát
/// (nie pozadie ani fotka) a len do šírky, na ktorú stačí.
fn meno_titulu_doma(z: &Ziadost, druh: Druh) -> Option<String> {
    (!druh.je_logo() && z.sirka * UZSI_ASPON_PROMILE <= pd::SIRKA_TITULU * 1000)
        .then(|| z.adresy.iter().find_map(|a| pd::id_z_adresy(a)))
        .flatten()
        .map(pd::meno_titulu)
}

/// **H511 – plagát zo servera zberača v domácej sieti** (pred API TMDB aj každým serverom na internete); `true` =
/// doručený. Mená v poradí: táto šírka, ten istý obrázok v iných šírkach (väčšie najprv), plagát titulu z TMDB.
fn z_domu(v: &Vnutro, u: &Uloha) -> bool {
    let Some(doma) = v.doma.get() else { return false };
    let mut mena = vec![u.meno()];
    {
        let s = v.stav();
        if u.druh.je_logo() {
            if s.karta.neexistuju.contains_key(&kluc_neexistujuceho(&u.z)) {
                return false;
            }
        } else {
            let obraz = u.z.obraz(u.druh);
            let mut sirky: Vec<usize> = s
                .karta
                .sirky
                .iter()
                .copied()
                .filter(|w| *w != u.z.sirka && w * 1000 >= u.z.sirka * UZSI_ASPON_PROMILE)
                .collect();
            // najbližšia väčšia najprv, potom o málo menšie od najväčšej
            sirky.sort_by_key(|&w| if w >= u.z.sirka { (0, w) } else { (1, usize::MAX - w) });
            mena.extend(sirky.into_iter().map(|w| odtlacok_druhu(&kluc_pamate(&obraz, u.druh, w), u.druh)));
        }
    }
    mena.truncate(pd::NAJVIAC_KANDIDATOV - 1);
    mena.extend(meno_titulu_doma(&u.z, u.druh));
    let f = faza(v, "server doma");
    let r = doma.daj(mena);
    drop(f);
    let Some((meno, data)) = r else { return false };
    let Some(p) = brana_cpu(v).pusti(|| dekoduj_druh(&data, u.druh, u.z.sirka)) else { return false };
    hotovo(v, u, Some(p), Zdroj::Doma);
    if v.karta.is_some() {
        let mut s = v.stav();
        if !s.karta.vypnuta && !s.karta.na_zapis.iter().any(|x| x.0 == meno) {
            s.karta.na_zapis.push((meno, data));
        }
        zapis_ak_plno(v, s);
    }
    true
}

fn stiahni_a_hotovo(v: &Vnutro, u: Uloha, stahovac: &mut Option<Box<dyn Stahovac>>) {
    if z_domu(v, &u) {
        return;
    }
    let s = stahovac.get_or_insert_with(|| (v.stahovac)());
    let r = stiahni(v, s.as_mut(), &u);
    // H54: spojenia do riadku dávky; H56: sady TLS nových spojení
    let (nove, znova) = s.spojenia();
    let (chacha, aes) = s.sady_tls();
    if nove + znova + chacha + aes > 0 {
        let mut st = v.stav();
        st.stat.spojenia_nove += nove;
        st.stat.spojenia_znova += znova;
        st.stat.tls_chacha += chacha;
        st.stat.tls_aes += aes;
    }
    match r {
        Vysledok::Plagat(p) => hotovo(v, &u, Some(p), Zdroj::Siet),
        Vysledok::PlagatLenRam(p) => hotovo(v, &u, Some(p), Zdroj::SietLenRam),
        Vysledok::Zlyhanie(ch) => zlyhalo(v, &u, ch),
        Vysledok::Odlozene => odlozene(v, &u),
        Vysledok::Preskocene => preskocene(v, &u),
    }
}

/// **H78:** plagát prečítaný z karty – dekódovanie (práca CPU cez bránu, v teple po jednom) **mimo zámku karty**
/// a hneď doručenie. Súbor, ktorý sa nedá dekódovať, ide z indexu preč (zmaže sa pri ďalšom otvorení karty) a plagát
/// sa stiahne zo siete (ako doteraz).
fn dekoduj_z_karty(v: &Vnutro, x: ZKarty, stahovac: &mut Option<Box<dyn Stahovac>>) {
    let ZKarty { u, meno, ina, data, davka } = x;
    let pod_zamkom = KARTA_OTVORENA.with(|c| c.get()) > 0;
    let t = Instant::now();
    // H142: čas samotného dekódovania (bez čakania na bránu) do percentilov riadku `PLAGATY`
    let (p, dek) = brana_cpu(v).pusti(|| {
        let t = Instant::now();
        (dekoduj_druh(&data, u.druh, u.z.sirka), t.elapsed())
    });
    drop(data);
    {
        let mut s = v.stav();
        s.stat.rozpis.dekodovanie_karty.pridaj(t.elapsed());
        s.stat.dekodovane(dek);
        s.stat.pod_zamkom += pod_zamkom as usize;
        match &p {
            Some(_) => {
                // H63: vek zásahu (čas použitia pred obnovou); H60: čas použitia súboru na karte
                zasah_z_karty(&mut s.karta, &meno, (v.hodiny)());
                pouzity(v, &mut s.karta, &meno);
            }
            None => {
                if let Some(ix) = s.karta.index.as_mut() {
                    ix.remove(&meno);
                }
                s.karta.chybne.push(meno);
            }
        }
    }
    #[cfg(test)]
    v.dekodovane_z_karty.fetch_add(1, Ordering::SeqCst);
    match p {
        Some(p) => {
            hotovo(v, &u, Some(p), if ina { Zdroj::KartaIna } else { Zdroj::Karta });
            if !davka.prvy.swap(true, Ordering::SeqCst) {
                v.stav().stat.rozpis.prvy_z_karty.pridaj(davka.od.elapsed());
            }
        }
        None => stiahni_a_hotovo(v, u, stahovac),
    }
}

thread_local! {
    /// H72: úlohy, ktoré toto vlákno služby práve vybavuje (kľúč pamäte, kľúč zlyhania) – po panike sa uvoľnia.
    static ROZBEHNUTE: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Koniec dávky (nič nebeží ani nečaká): riadok do záznamu, údržba karty, ak je čas (H60 – nečinnosť, raz za deň);
/// `true` = výber plagátov podľa jazyka uložiť do registra na karte (H64 – raz za dávku, mimo zámku).
fn koniec_davky(v: &Vnutro, s: &mut Stav) -> bool {
    zapis_riadok(v, s, None);
    if treba_udrzbu(v, s) {
        s.karta.udrzba_caka = true;
    }
    std::mem::take(&mut s.vyber_zmeneny)
}

/// H72: vlákno začalo vybavovať úlohu (je v `bezi`).
fn rozbehnuta(u: &Uloha) {
    let k = (u.pamat.clone(), u.z.zlyhanie(u.druh));
    ROZBEHNUTE.with(|r| r.borrow_mut().push(k));
}

/// H72: úloha vybavená (hotovo, odložená, preskočená).
fn dobehnuta(pamat: &str) {
    ROZBEHNUTE.with(|r| r.borrow_mut().retain(|(p, _)| p != pamat));
}

/// H72: panika pri práci vlákna – rozbehnuté úlohy vlákna preč z `bezi` (zlyhanie – v tomto behu sa neskúšajú
/// znova, nepadne to isté dookola), počet do riadku dávky a jeden riadok do záznamu: len text paniky (bez adries).
fn po_panike(v: &Vnutro, e: &(dyn std::any::Any + Send)) {
    let rozbehnute = ROZBEHNUTE.with(|r| std::mem::take(&mut *r.borrow_mut()));
    let text =
        e.downcast_ref::<&str>().map(|x| x.to_string()).or_else(|| e.downcast_ref::<String>().cloned());
    let text = match text {
        Some(t) if t.contains("://") || t.contains("http") => "text s adresou – vynechaný".to_string(),
        Some(t) => t.chars().take(160).collect(),
        None => "bez textu".to_string(),
    };
    let mut vynechane = 0;
    {
        let mut s = v.stav();
        s.stat.paniky += 1;
        for (pamat, zlyhanie) in rozbehnute {
            if s.bezi.remove(&pamat).is_some() {
                s.zlyhane.insert(zlyhanie);
                s.stat.chyby += 1;
                vynechane += 1;
            }
        }
    }
    (v.zaznam)(format!(
        "plagáty: chyba vlákna služby (panika: {text}) – vynechané plagáty {vynechane}, vlákno pracuje ďalej"
    ));
}

/// **H72:** riadok dávky do záznamu a nová dávka. `dovod` = dávka ešte neskončila alebo sa obrazovka zatvorila
/// („priebežne“, „pri zatvorení s3“) – navyše koľko ešte beží a čaká (zaseknuté vlákno by bolo vidno).
fn zapis_riadok(v: &Vnutro, s: &mut Stav, dovod: Option<&str>) {
    if s.stat.teplota_najviac.is_none() {
        s.stat.teplota_najviac = s.teplota.and_then(|(_, t)| t);
    }
    if let Some(mut r) = s.stat.riadok() {
        if let Some(d) = dovod {
            r += &format!("; {d}");
            if s.pracuje + s.fronta.len() + s.predcitanie.len() > 0 {
                r += &format!(
                    " – ešte beží {}, vo fronte {}, predčítanie {}",
                    s.pracuje,
                    s.fronta.len(),
                    s.predcitanie.len()
                );
                // H142: čo beží najdlhšie (fáza vlákna), ak aspoň sekundu
                if let Some((f, d)) = najdlhsia_faza(v).filter(|(_, d)| *d >= Duration::from_secs(1)) {
                    r += &format!(", najdlhšie {} ms ({f})", d.as_millis());
                }
            }
        }
        (v.zaznam)(r);
    }
    // H72: logá staníc vlastným riadkom (odkiaľ, čakanie, chyby 404 a iné)
    if let Some(r) = s.stat.riadok_log() {
        (v.zaznam)(r);
    }
    // H142: krátky riadok raz za obrazovku (dávku) – percentily čakania a dekódovania
    if let Some(mut r) = s.stat.riadok_kratky() {
        if let Some(d) = dovod {
            r += &format!(" ({d})");
        }
        (v.zaznam)(r);
    }
    s.stat = Statistika::default();
    s.riadok_od = Instant::now();
}

/// **H72:** dávka ešte neskončila (vlastník prechádza dlhšie, než trvá dávka; zaseknuté vlákno) – riadok najviac raz
/// za [`RIADOK_PRIEBEZNE`]. Prázdna štatistika začne nové okno (riadok nepríde hneď po prvom plagáte po nečinnosti).
fn riadok_priebezne(v: &Vnutro, s: &mut Stav) {
    if !s.stat.je_co() {
        s.riadok_od = Instant::now();
    } else if s.riadok_od.elapsed() >= s.riadok_kazdych {
        zapis_riadok(v, s, Some("priebežne"));
    }
}

/// Koniec práce vlákna: na konci dávky (nič nebeží ani nečaká) riadok do záznamu, údržba karty, ak je čas, a výber
/// podľa jazyka do registra; ďalšie vlákno sa zobudí, ak je práca. H65: dávka len z karty vopred (nič doručené) –
/// riadok až keď vopred skončí (nie po každom pripojení karty).
fn koniec_prace(v: &Vnutro) {
    let mut s = v.stav();
    s.pracuje -= 1;
    let mut ulozit_vyber = false;
    let vopred_caka = !s.vopred.is_empty() && s.stat.len_vopred();
    if s.pracuje == 0
        && s.fronta.is_empty()
        && s.predcitanie.is_empty()
        && s.z_karty.is_empty()
        && !vopred_caka
    {
        ulozit_vyber = koniec_davky(v, &mut s);
    } else {
        // H72: dávka beží dlhšie (prechádzanie) – riadok aj priebežne
        riadok_priebezne(v, &mut s);
    }
    // ďalšie vlákno smie pracovať (teplo), alebo zápis na kartu, alebo údržba; H65: alebo vopred z karty
    if !s.fronta.is_empty()
        || !s.z_karty.is_empty()
        || !s.predcitanie.is_empty()
        || !s.karta.na_zapis.is_empty()
        || !s.karta.na_kodovanie.is_empty()
        || s.karta.udrzba_caka
        || !s.vopred.is_empty()
        || s.rozohriatie.is_some()
    {
        v.zmena.notify_all();
    }
    drop(s);
    if ulozit_vyber && let Some(r) = v.vyber.get().and_then(|vj| vj.pamat.uloz()) {
        (v.zaznam)(r);
    }
}

/// Začiatok úlohy: z RAM hneď (alebo nič pri predčítaní), k rozbehnutej sa pridá čakateľ; H60: ten istý obrázok
/// v inej šírke v RAM sa zmenší (bez siete); inak sa zapíše, že beží, a vráti ďalšie úlohy z fronty, ktoré sú na
/// karte (jedno pripojenie pre všetky). `None` = hotovo.
///
/// **H88:** úloha vzatá z fronty a dávka karty sú pre ostatné vlákná jeden krok – [`dalsia_praca`] iným vláknam
/// z fronty nedá, kým toto vlákno nezostaví dávku (počítadlo `vybera` sa zníži pod tým istým zámkom stavu, pod ktorým
/// sa dávka berie z fronty; čakajúce vlákna sa zobudia a stav uvidia až po nej). Predtým medzi výberom prvého plagátu
/// a dávkou vzali ostatné vlákna nasledujúce plagáty – viditeľný prvý ostal sám v dávke a čakal na kartu za nimi.
fn zacni(v: &Vnutro, u: &Uloha) -> Option<Vec<Uloha>> {
    let mut s = v.stav();
    s.vybera = s.vybera.saturating_sub(1);
    if s.vybera == 0 && !(s.fronta.is_empty() && s.predcitanie.is_empty()) {
        v.zmena.notify_all();
    }
    if u.predcitanie && s.ram(u.druh).ma(&u.pamat) {
        return None;
    }
    if let Some((p, vopred)) = s.ram(u.druh).daj_povod(&u.pamat) {
        // H65: načítaný z karty vopred – prvé doručenie sa počíta ako z karty
        if vopred {
            s.stat.karta += 1;
            s.stat.karta_vopred += 1;
        } else {
            s.stat.ram += 1;
        }
        s.stat.loga += u.druh.je_logo() as usize;
        s.stat.dorucene(u.od);
        let d = s.dorucenie.get(u.skupina).cloned();
        drop(s);
        if let Some(d) = d {
            d(&u.z.kluc, p);
        }
        return None;
    }
    if let Some(c) = s.bezi.get_mut(&u.pamat) {
        if !u.predcitanie {
            c.push((u.skupina, u.z.kluc.clone(), u.od));
        }
        return None;
    }
    // H65: súbor karty z rozohriatia po štarte (v RAM pod menom súboru) – táto šírka, iná šírka, meno spred H60
    let subor = if u.druh.je_logo() || s.ram.subory == 0 {
        None
    } else {
        najdi_subor(u, |m| s.ram.ma_subor(m), &s.karta)
    };
    if let Some((m, ina)) = subor {
        if u.predcitanie {
            return None;
        }
        // tá istá šírka: súbor prevezme kľúč pamäte (v [`hotovo`]); iná: zmenší sa, súbor ostane
        let k = kluc_suboru(&m);
        let p = if ina { s.ram.daj(&k) } else { s.ram.vezmi(&k) };
        if let Some(p) = p {
            s.bezi.insert(u.pamat.clone(), vec![(u.skupina, u.z.kluc.clone(), u.od)]);
            rozbehnuta(u);
            pouzity_subor(v, &mut s.karta, &m);
            drop(s);
            let p = if p.w > u.z.sirka { zmensi_plosne(&p, u.z.sirka) } else { p };
            hotovo(v, u, Some(p), Zdroj::Vopred(ina));
            return None;
        }
    }
    // H142: logo v inom obdĺžniku v RAM – zmenší sa bez siete
    let ina = match u.druh {
        Druh::Logo { vyska } => {
            s.ram_log.iny_box(&u.z.obraz(u.druh), (u.z.sirka, vyska)).and_then(|k| s.ram_log.daj(&k))
        }
        Druh::Plagat => s.ram.ina_sirka(&u.z.obraz(u.druh), u.z.sirka).and_then(|k| s.ram.daj(&k)),
    };
    let cakatelia = if u.predcitanie { Vec::new() } else { vec![(u.skupina, u.z.kluc.clone(), u.od)] };
    s.bezi.insert(u.pamat.clone(), cakatelia);
    rozbehnuta(u);
    if let Some(p) = ina {
        drop(s);
        let p = match u.druh {
            Druh::Logo { vyska } => zmensi_logo(&p, u.z.sirka, vyska),
            Druh::Plagat if p.w > u.z.sirka => zmensi_plosne(&p, u.z.sirka),
            Druh::Plagat => p,
        };
        hotovo(v, u, Some(p), Zdroj::RamIna);
        return None;
    }
    s.stat.rozpis.fronta.pridaj(u.od.elapsed());
    let mut dalsie = Vec::new();
    if let Some(index) = s.karta.index.as_ref().filter(|_| v.karta.is_some()) {
        // H65: čo je už v RAM (aj súbor karty z rozohriatia), sa z karty nečíta – vybaví sa samo bez karty
        let v_ram = |x: &Uloha| {
            !x.druh.je_logo()
                && (s.ram.ma(&x.pamat)
                    || (s.ram.subory > 0 && najdi_subor(x, |m| s.ram.ma_subor(m), &s.karta).is_some()))
        };
        let na_karte_v_fronte: Vec<usize> = s
            .fronta
            .iter()
            .enumerate()
            .filter(|(_, x)| {
                !s.bezi.contains_key(&x.pamat) && !v_ram(x) && na_karte(x, index, &s.karta).is_some()
            })
            .map(|(i, _)| i)
            .take(CITANI_NARAZ - 1)
            .collect();
        for i in na_karte_v_fronte.into_iter().rev() {
            if let Some(x) = s.fronta.remove(i) {
                dalsie.push(x);
            }
        }
        dalsie.reverse();
        for x in &dalsie {
            s.bezi.insert(x.pamat.clone(), vec![(x.skupina, x.z.kluc.clone(), x.od)]);
            rozbehnuta(x);
            s.stat.rozpis.fronta.pridaj(x.od.elapsed());
        }
    }
    Some(dalsie)
}

/// H60: meno súboru úlohy na karte, ak tam je: táto šírka, ten istý obrázok v inej šírke ([`najlepsia_sirka`];
/// `true`), meno spred H60 (H64: nie pri plagáte podľa jazyka).
fn na_karte(u: &Uloha, ix: &HashMap<String, (u64, SystemTime)>, k: &StavKarty) -> Option<(String, bool)> {
    najdi_subor(u, |m| ix.contains_key(m), k)
}

/// H60: meno súboru úlohy, ak je (`je` – v indexe karty; H65: aj súbor karty v RAM z rozohriatia) – táto šírka, ten
/// istý obrázok v inej šírke (`true`), meno spred H60.
fn najdi_subor(u: &Uloha, je: impl Fn(&str) -> bool, k: &StavKarty) -> Option<(String, bool)> {
    let m = u.meno();
    if je(&m) {
        return Some((m, false));
    }
    let obraz = u.z.obraz(u.druh);
    match u.druh {
        Druh::Plagat => {
            let kandidati = k.sirky.iter().filter(|&&w| w != u.z.sirka).filter_map(|&w| {
                let m = odtlacok_druhu(&kluc_pamate(&obraz, u.druh, w), u.druh);
                je(&m).then_some((w, m))
            });
            if let Some(m) = najlepsia_sirka(kandidati, u.z.sirka) {
                return Some((m, true));
            }
            // H512: plagát titulu z TMDB, ktorý prišiel zo servera zberača
            if let Some(m) = meno_titulu_doma(&u.z, u.druh).filter(|m| je(m)) {
                return Some((m, true));
            }
        }
        // H142: to isté logo v inom obdĺžniku (dekóduje sa z PNG karty rovno do obdĺžnika žiadosti)
        Druh::Logo { vyska } => {
            let ciel = (u.z.sirka, vyska);
            let kandidati = k.boxy_log.iter().filter(|&&b| b != ciel).filter_map(|&(w, h)| {
                let m = odtlacok_druhu(&kluc_pamate(&obraz, Druh::Logo { vyska: h }, w), u.druh);
                je(&m).then_some(((w, h), m))
            });
            if let Some(m) = najlepsi_box(kandidati, ciel) {
                return Some((m, true));
            }
        }
    }
    // H64: plagát podľa jazyka nikdy zo súboru podľa adresy spred H60 (jazyk neoverený)
    let stara = u.z.stara_pamat(u.druh);
    if stara != u.pamat && !u.z.titul.as_deref().is_some_and(|t| titul_jazyk(t).is_some()) {
        let m = odtlacok_druhu(&stara, u.druh);
        if je(&m) {
            return Some((m, false));
        }
    }
    None
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Zdroj {
    Karta,
    /// H60: z karty v inej šírke
    KartaIna,
    /// H60: z RAM v inej šírke
    RamIna,
    Siet,
    /// H64: zo siete, ale len do RAM (API TMDB teraz nejde – nabudúce sa jazyk overí)
    SietLenRam,
    /// H511: zo servera zberača v domácej sieti (súbor ide na kartu tak, ako prišiel)
    Doma,
    /// H65: súbor karty načítaný vopred (rozohriatie po štarte) – `true` = v inej šírke
    Vopred(bool),
}

/// H60: výsledok sťahovania.
enum Vysledok {
    Plagat(Plagat),
    /// H64: plagát len do RAM (nie na kartu)
    PlagatLenRam(Plagat),
    /// H64: predčítanie titulu bez výberu jazyka – nič (API len pre tituly na obrazovke)
    Preskocene,
    /// nejde (zapamätá sa – v tomto behu sa neskúša znova); H72: logo podľa druhu chyby ([`zlyhalo`])
    Zlyhanie(Chyba),
    /// server žiada odstup (429, 503) – skúsi sa, až ho obrazovka znova zažiada
    Odlozene,
}

/// **H72:** druh zlyhania obrázka (posledná skúšaná adresa).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Chyba {
    /// server ho nemá (404, 410); `znama` = zapamätané z predošlej odpovede (karta, 7 dní) – bez žiadosti
    Neexistuje { znama: bool },
    /// server ho dá rovnako aj nabudúce (iná chyba 4xx, formát, ktorý nevieme)
    Trvala,
    /// sieť, časový limit, 5xx, 408 – skúsi sa neskôr
    Docasna,
}

/// H58: druh dát (dôvod „formát …“ do záznamu – nikdy obsah ani adresa).
fn druh_dat(b: &[u8]) -> &'static str {
    if let Some(f) = orchidea_formaty::rozpoznaj(b) {
        return f.meno();
    }
    let zaciatok = b.iter().position(|c| !c.is_ascii_whitespace()).map_or(&b[..0], |i| &b[i..]);
    match b.get(4..12) {
        _ if b.starts_with(b"GIF8") => "GIF",
        Some(t) if t.starts_with(b"ftypavi") => "AVIF",
        Some(t) if t.starts_with(b"ftyphei") || t.starts_with(b"ftypmif1") => "HEIF",
        _ if b.is_empty() => "prázdne",
        _ if zaciatok.starts_with(b"<") => "text (HTML/SVG)",
        _ if zaciatok.starts_with(b"{") => "JSON",
        _ => "neznámy",
    }
}

/// H60: kľúč prvej adresy skupiny – skupina a odtlačok servera (zmenšenie je vlastnosť servera). **H93:** zmenšený
/// obrázok servera S3 (parameter `w` v otázke) – odtlačok servera **a šírky**: server môže odmietnuť len niektoré
/// šírky (422 – napr. väčšie pozadie), plagáty v inej šírke idú ďalej zmenšené. Rozhodnutia spred H93 (bez šírky)
/// sa tak už nepoužijú. Zápis na karte ostáva (16 šestnástkových znakov).
fn kluc_prvej(skupina: Skupina, adresa: &str) -> String {
    let server = odtlacok_servera(adresa);
    let w = adresa.split(['#']).next().and_then(|a| a.split_once('?')).and_then(|(_, q)| {
        q.split('&').find_map(|c| c.strip_prefix("w=")).filter(|w| !w.is_empty() && w.len() <= 5)
    });
    let h = w.map_or(server, |w| {
        format!("#w={w}").bytes().fold(server, |h, b| (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01B3))
    });
    format!("{skupina} {h:016x}")
}

/// **H147:** adresa je náhľad servera – parameter `w` v otázke (S3 `?w=`/`&w=`).
fn je_nahlad_servera(adresa: &str) -> bool {
    adresa
        .split('#')
        .next()
        .and_then(|a| a.split_once('?'))
        .is_some_and(|(_, q)| q.split('&').any(|c| c.strip_prefix("w=").is_some_and(|w| !w.is_empty())))
}

/// H60: chyba s kódom HTTP je jednoznačná (server tú adresu nedá ani nabudúce): 4xx okrem 408 a 429.
fn jednoznacny_stav(stav: u16) -> bool {
    (400..500).contains(&stav) && !matches!(stav, 408 | 429)
}

/// **H64:** plán adries plagátu podľa jazyka.
enum PlanJazyka {
    /// bez výberu jazyka (bez kľúča, nie titul TMDB, logo) alebo TMDB nemá plagát v cs/sk/en/originále: adresy
    /// aplikácie ako doteraz (S3 `folder.jpg`, plagát poskytovateľa)
    Doteraz,
    /// overený plagát TMDB v najmenšej postačujúcej šírke, za ním len vlastné adresy aplikácie (nie adresy TMDB –
    /// tie jazyk overený nemajú)
    Tmdb { adresa: String, titul: (bool, u64) },
    /// API teraz nejde (sieť, odstup, kľúč chýba alebo odmietnutý) – adresy aplikácie, ale len do RAM
    Docasne,
    /// predčítanie titulu, ktorého výber ešte nie je – nič (API len pre tituly na obrazovke)
    Preskoc,
}

/// H64: chyba otázky na API.
enum ChybaApi {
    /// kľúč odmietnutý (HTTP 401)
    Neplatny(u16),
    /// sieť, 5xx, 429 (odstup), poškodená odpoveď – nabudúce znova
    Docasne,
}

/// H64: dnešný deň (dni od 1970) podľa hodín služby (čas zo siete); `None` = čas nie je.
fn dnes(v: &Vnutro) -> Option<u64> {
    (v.hodiny)().map(|t| sekundy(t) / 86_400)
}

/// **H64:** plán plagátu titulu s výberom jazyka: pamäť výberu (register) → inak jedna otázka na API (len titul na
/// obrazovke). Súbežné vlákno s tým istým titulom počká, kým prvé dopýta (jedna otázka na titul).
fn plan_jazyka(v: &Vnutro, st: &mut dyn Stahovac, u: &Uloha) -> PlanJazyka {
    let titul = if u.druh.je_logo() { None } else { u.z.titul.as_deref().and_then(titul_jazyk) };
    let (Some(t), Some(vj)) = (titul, v.vyber.get()) else { return PlanJazyka::Doteraz };
    {
        let mut s = v.stav();
        while s.api_bezi.contains(&t) {
            if s.koniec {
                return PlanJazyka::Docasne;
            }
            s = v.zmena.wait(s).unwrap_or_else(|e| e.into_inner());
        }
        s.api_bezi.insert(t);
    }
    let plan = plan_titulu(v, st, u, t, vj);
    v.stav().api_bezi.remove(&t);
    v.zmena.notify_all();
    plan
}

fn plan_titulu(v: &Vnutro, st: &mut dyn Stahovac, u: &Uloha, t: (bool, u64), vj: &VyberJazyka) -> PlanJazyka {
    let (ulozeny, original) = vj.pamat.daj(t.0, t.1);
    match ulozeny {
        Some(PlagatTitulu::Vybrany { cesta, .. }) => {
            v.stav().stat.z_registra += 1;
            return PlanJazyka::Tmdb { adresa: adresa_plagatu_tmdb(&cesta, u.z.sirka), titul: t };
        }
        Some(PlagatTitulu::Ziadny { den }) if dnes(v).is_none_or(|d| d < den + ZIADNY_PLATI_DNI) => {
            v.stav().stat.z_registra += 1;
            return PlanJazyka::Doteraz;
        }
        _ => {}
    }
    if u.predcitanie {
        return PlanJazyka::Preskoc;
    }
    let Some(kluc) = (vj.kluc)() else { return PlanJazyka::Docasne };
    let odtlacok = odtlacok_kluca(kluc.odhal());
    if v.stav().api_neplatny == Some(odtlacok) {
        return PlanJazyka::Docasne;
    }
    match otazka_api(v, st, t, kluc.odhal(), original) {
        Ok((plagat, jazyk)) => {
            {
                let mut s = v.stav();
                match &plagat {
                    PlagatTitulu::Vybrany { jazyk: j, .. } => {
                        s.stat.api_jazyk[JAZYKY_PLAGATU.iter().position(|x| x == j).unwrap_or(3)] += 1
                    }
                    PlagatTitulu::Ziadny { .. } => s.stat.api_ziadny += 1,
                }
                s.vyber_zmeneny = true;
            }
            vj.pamat.zapamataj(t.0, t.1, plagat.clone(), jazyk);
            match plagat {
                PlagatTitulu::Vybrany { cesta, .. } => {
                    PlanJazyka::Tmdb { adresa: adresa_plagatu_tmdb(&cesta, u.z.sirka), titul: t }
                }
                PlagatTitulu::Ziadny { .. } => PlanJazyka::Doteraz,
            }
        }
        Err(ChybaApi::Neplatny(stav)) => {
            let prvy = {
                let mut s = v.stav();
                s.stat.api_nejde += 1;
                s.api_neplatny.replace(odtlacok) != Some(odtlacok)
            };
            if prvy {
                (v.zaznam)(format!(
                    "plagáty: API TMDB kľúč odmietlo (HTTP {stav}) – plagáty ako pred H64, kým zberač neprinesie nový \
                     kľúč"
                ));
            }
            PlanJazyka::Docasne
        }
        Err(ChybaApi::Docasne) => {
            v.stav().stat.api_nejde += 1;
            PlanJazyka::Docasne
        }
    }
}

/// **H64:** otázka(y) na API pre titul: pôvodný jazyk neznámy → detail titulu s plagátmi `cs,sk,en` (jedna otázka:
/// jazyk aj plagáty); známy → len plagáty `cs,sk,en,<originál>`. Keď vhodný je len v pôvodnom jazyku mimo cs/sk/en,
/// ktorý prvá otázka nezahŕňala, druhá otázka len na ten jazyk. Vráti výber a pôvodný jazyk.
fn otazka_api(
    v: &Vnutro,
    st: &mut dyn Stahovac,
    t: (bool, u64),
    kluc: &str,
    original: Option<String>,
) -> Result<(PlagatTitulu, Option<String>), ChybaApi> {
    let den = dnes(v).unwrap_or_else(|| sekundy(SystemTime::now()) / 86_400);
    let ziadny = PlagatTitulu::Ziadny { den };
    let original = original.filter(|o| crate::register_titulov::je_jazyk(o));
    let mut jazyky: Vec<String> = JAZYKY_PLAGATU.iter().map(|j| j.to_string()).collect();
    if let Some(o) = original.as_ref().filter(|o| !jazyky.contains(o)) {
        jazyky.push(o.clone());
    }
    let Some(j) = ziadaj_json(v, st, t, &jazyky, original.is_none(), kluc)? else {
        // TMDB titul nepozná (404)
        return Ok((ziadny, original));
    };
    let original = original.or_else(|| {
        j.kluc("original_language")
            .and_then(Json::neprazdny_text)
            .map(|o| o.to_ascii_lowercase())
            .filter(|o| crate::register_titulov::je_jazyk(o))
    });
    let vybrany = |p: &PlagatApi| PlagatTitulu::Vybrany {
        jazyk: p.jazyk.clone().unwrap_or_default(),
        cesta: p.cesta.clone(),
    };
    if let Some(p) = vyber_plagatu(&plagaty_z_json(&j), original.as_deref()) {
        return Ok((vybrany(p), original));
    }
    match original.as_ref() {
        Some(o) if !jazyky.contains(o) => {
            let plagaty = ziadaj_json(v, st, t, std::slice::from_ref(o), false, kluc)?
                .map(|j| plagaty_z_json(&j))
                .unwrap_or_default();
            let vyber = vyber_plagatu(&plagaty, Some(o)).map_or(ziadny, vybrany);
            Ok((vyber, original))
        }
        _ => Ok((ziadny, original)),
    }
}

/// H64: jedna otázka na API TMDB v tempe procesu (≤ 4/s; odstup po 429/503 pre všetkých). `Ok(None)` = TMDB titul
/// nepozná (404). Do záznamu len kód a odstup – nikdy adresa ani kľúč.
fn ziadaj_json(
    v: &Vnutro,
    st: &mut dyn Stahovac,
    t: (bool, u64),
    jazyky: &[String],
    detail: bool,
    kluc: &str,
) -> Result<Option<Json>, ChybaApi> {
    use crate::tempo::{self, Sluzba};
    if tempo::cakaj(Sluzba::ApiTmdb, NAJDLHSIE_CAKANIE_TEMPA).is_err() {
        return Err(ChybaApi::Docasne);
    }
    let (adresa, autorizacia) = ziadost_api(t, jazyky, detail, kluc);
    let polia: Vec<(&str, &str)> = autorizacia.as_deref().map(|a| ("Authorization", a)).into_iter().collect();
    v.stav().stat.api += 1;
    let r = st.ziadaj_api(&adresa, &polia, NAJVIAC_BAJTOV_API);
    let c = st.casy();
    match c.stav {
        200..=299 => {
            tempo::uspech(Sluzba::ApiTmdb);
            let b = r.map_err(|_| ChybaApi::Docasne)?;
            orchidea_media::json::rozober(&b).map(Some).map_err(|_| ChybaApi::Docasne)
        }
        404 => Ok(None),
        401 => Err(ChybaApi::Neplatny(c.stav)),
        429 | 503 => {
            let d = tempo::odstup(Sluzba::ApiTmdb, c.opakovat_po);
            (v.zaznam)(format!(
                "plagáty: API TMDB žiada odstup (HTTP {}) – {} s bez otázok, plagáty aplikácií len do RAM",
                c.stav,
                d.as_secs()
            ));
            Err(ChybaApi::Docasne)
        }
        _ => Err(ChybaApi::Docasne),
    }
}

/// **H68:** overenie kľúča TMDB jednou otázkou na API (`GET /3/authentication` – overenie kľúča) v tempe procesu,
/// kľúč v3 v `api_key`, token v4 v `Authorization`: `Some(true)` platí, `Some(false)` odmietnutý (401), `None` =
/// nevedno (sieť, odstup, čas zo siete). Do záznamu nič.
pub fn over_kluc_tmdb_api(kluc: &str, st: &mut dyn Stahovac) -> Option<bool> {
    use crate::tempo::{self, Sluzba};
    tempo::cakaj(Sluzba::ApiTmdb, NAJDLHSIE_CAKANIE_TEMPA).ok()?;
    let mut adresa = format!("{API_TMDB}/authentication");
    let autorizacia = if sklenik_korene::sledovanie::je_token_tmdb(kluc) {
        Some(format!("Bearer {kluc}"))
    } else {
        adresa += "?api_key=";
        adresa += kluc;
        None
    };
    let polia: Vec<(&str, &str)> = autorizacia.as_deref().map(|a| ("Authorization", a)).into_iter().collect();
    let r = st.ziadaj_api(&adresa, &polia, 64 << 10);
    let c = st.casy();
    match c.stav {
        200..=299 if r.is_ok() => {
            tempo::uspech(Sluzba::ApiTmdb);
            Some(true)
        }
        401 => Some(false),
        429 | 503 => {
            tempo::odstup(Sluzba::ApiTmdb, c.opakovat_po);
            None
        }
        _ => None,
    }
}

/// Stiahne a dekóduje plagát (logo): adresy v poradí, prvá, ktorá sa stiahne aj dekóduje. **H58:** pred adresou
/// TMDB s väčšou veľkosťou sa skúsi menšia ([`tmdb_mensia`]); prvá adresa skupiny, ktorá nejde (a ďalšia áno), sa
/// preskakuje; časti času do rozpisu. **H60:** jednoznačné zlyhanie prvej stačí raz; obrázky TMDB v spoločnom tempe
/// procesu; server s odstupom (429, 503) sa nežiada – plagát sa odloží. **H64:** titul s výberom jazyka – najprv
/// vybraný plagát TMDB ([`plan_jazyka`]), potom len vlastné adresy aplikácie.
fn stiahni(v: &Vnutro, st: &mut dyn Stahovac, u: &Uloha) -> Vysledok {
    let z = &u.z;
    // H72: logo, ktoré server nemá (zapamätané aj z karty – tá sa načíta až pri prvej práci), sa nepýta
    if u.druh.je_logo() && v.stav().karta.neexistuju.contains_key(&kluc_neexistujuceho(z)) {
        return Vysledok::Zlyhanie(Chyba::Neexistuje { znama: true });
    }
    // H64: plagát podľa jazyka – overený plagát TMDB najprv; neoverené adresy TMDB nie
    let plan = plan_jazyka(v, st, u);
    let zaklad: Vec<&String> = match &plan {
        PlanJazyka::Preskoc => return Vysledok::Preskocene,
        PlanJazyka::Tmdb { .. } => z.adresy.iter().filter(|a| !je_tmdb(a)).collect(),
        PlanJazyka::Doteraz | PlanJazyka::Docasne => z.adresy.iter().collect(),
    };
    let najviac = if u.druh.je_logo() { NAJVIAC_BAJTOV_LOGA } else { NAJVIAC_BAJTOV };
    let kluc = kluc_prvej(u.skupina, zaklad.first().map_or("", |a| a.as_str()));
    let preskocit = zaklad.len() > 1 && v.stav().prva.get(&kluc).is_some_and(|p| p.preskocit);
    // (adresa, je to prvá adresa hostiteľa)
    let mut adresy: Vec<(String, bool)> = Vec::new();
    if let PlanJazyka::Tmdb { adresa, .. } = &plan {
        adresy.push((adresa.clone(), false));
    }
    for (i, a) in zaklad.iter().enumerate() {
        if i == 0 && preskocit {
            continue;
        }
        if !u.druh.je_logo()
            && let Some(m) = tmdb_mensia(a, z.sirka)
        {
            adresy.push((m, false));
        }
        adresy.push(((*a).clone(), i == 0 && zaklad.len() > 1));
    }
    let mut dovod_prvej: Option<(String, bool)> = None;
    let mut odlozit = false;
    // H72: druh chyby poslednej skúšanej adresy (logo: 404 → 7 dní nie, dočasná → neskôr znova)
    let mut chyba = Chyba::Docasna;
    for (poradie, (a, prva)) in adresy.iter().enumerate() {
        let server = odtlacok_servera(a);
        let tmdb = je_tmdb(a);
        // H60: server žiada odstup – nič sa neposiela
        if v.stav().odstup.get(&server).is_some_and(|(kedy, _)| *kedy > Instant::now())
            || (tmdb
                && crate::tempo::cakaj(crate::tempo::Sluzba::ObrazkyTmdb, NAJDLHSIE_CAKANIE_TEMPA).is_err())
        {
            odlozit = true;
            continue;
        }
        let f = faza(v, "sieť");
        let r = st.stiahni(a, najviac, z.povolena);
        drop(f);
        let c = st.casy();
        let problem = st.problem();
        if c != CasySiete::default() {
            v.stav().stat.rozpis.siet(&c);
        }
        if matches!(c.stav, 429 | 503) {
            odstup_servera(v, u.skupina, server, tmdb, c);
            odlozit = true;
            continue;
        }
        if (200..300).contains(&c.stav) {
            v.stav().odstup.remove(&server);
            if tmdb {
                crate::tempo::uspech(crate::tempo::Sluzba::ObrazkyTmdb);
            }
        }
        let r = match r {
            // H72: dekódovanie je práca CPU – v teple po jednom (sťahovanie ostatných vlákien beží ďalej)
            Ok(b) => match brana_cpu(v).pusti(|| dekoduj_druh_s_casmi(&b, u.druh, z.sirka)) {
                Some((p, (dek, zm))) => {
                    let mut s = v.stav();
                    s.stat.rozpis.dekodovanie.pridaj(dek);
                    s.stat.dekodovane(dek);
                    if !u.druh.je_logo() {
                        s.stat.rozpis.zmensenie.pridaj(zm);
                    }
                    Ok(p)
                }
                // formát, ktorý nevieme – server ho dá aj nabudúce
                None => Err((format!("formát {}", druh_dat(&b)), true)),
            },
            // H72: pri 4xx (okrem 404) aj prečo – kód a polia problému (RFC 9457), inak „bez podrobností“
            Err(_) if c.stav != 0 && !(200..300).contains(&c.stav) => {
                let preco = match problem {
                    Some(p) => format!(" – {p}"),
                    None if (400..500).contains(&c.stav) && c.stav != 404 => " – bez podrobností".to_string(),
                    None => String::new(),
                };
                Err((format!("HTTP {}{preco}", c.stav), jednoznacny_stav(c.stav)))
            }
            Err(e) => Err((e.to_string(), false)),
        };
        if let Err((_, jednoznacne)) = &r {
            chyba = match c.stav {
                404 | 410 => Chyba::Neexistuje { znama: false },
                _ if *jednoznacne => Chyba::Trvala,
                _ => Chyba::Docasna,
            };
        }
        // H253 (vlastník 12. 12.: diely seriálu stále bez obrázka): prázdny (jednofarebný) obrázok, za ktorým je
        // ešte iná adresa (originál, obrázok seriálu) – skúsi sa ďalšia; posledný sa prijme
        let r = match r {
            Ok(p) if !u.druh.je_logo() && poradie + 1 < adresy.len() && orchidea_tv::s3::je_prazdny(&p) => {
                Err(("prázdny obrázok".to_string(), false))
            }
            r => r,
        };
        match r {
            Ok(p) => {
                // H147: náhľad servera S3 (`w=`) – pole `nahlad=` riadku `PLAGATY`
                if u.skupina == "s3" && *prva && je_nahlad_servera(a) {
                    v.stav().stat.nahlady += 1;
                }
                prva_adresa(v, u.skupina, kluc, *prva, dovod_prvej);
                // H64: API nejde – plagát aplikácie len do RAM (nabudúce sa jazyk overí)
                return if matches!(plan, PlanJazyka::Docasne) {
                    Vysledok::PlagatLenRam(p)
                } else {
                    Vysledok::Plagat(p)
                };
            }
            // H64: vybraný súbor na serveri TMDB už nie je – register ho zabudne (nabudúce nová otázka)
            Err((_, true)) if poradie == 0 && matches!(plan, PlanJazyka::Tmdb { .. }) => {
                if let (PlanJazyka::Tmdb { titul, .. }, Some(vj)) = (&plan, v.vyber.get()) {
                    vj.pamat.zabudni(titul.0, titul.1);
                    v.stav().vyber_zmeneny = true;
                }
            }
            Err(d) if *prva => dovod_prvej = Some(d),
            Err(_) => {}
        }
    }
    if odlozit { Vysledok::Odlozene } else { Vysledok::Zlyhanie(chyba) }
}

/// H60: server plagátov odpovedal 429 alebo 503 – odstup podľa `Retry-After`, inak 30 s, potom dvojnásobok (najviac
/// 10 min); TMDB aj v spoločnom tempe procesu. Do záznamu skupina, kód a odstup – nikdy adresa.
fn odstup_servera(v: &Vnutro, skupina: Skupina, server: u64, tmdb: bool, c: CasySiete) {
    use crate::tempo::{NAJDLHSI_ODSTUP, PRVY_ODSTUP};
    let mut s = v.stav();
    let (_, posledny) = s.odstup.get(&server).copied().unwrap_or((Instant::now(), Duration::ZERO));
    let d = match c.opakovat_po {
        Some(d) => d.min(NAJDLHSI_ODSTUP),
        None if posledny.is_zero() => PRVY_ODSTUP,
        None => (posledny * 2).min(NAJDLHSI_ODSTUP),
    };
    s.odstup.insert(server, (Instant::now() + d, d));
    drop(s);
    if tmdb {
        crate::tempo::odstup(crate::tempo::Sluzba::ObrazkyTmdb, Some(d));
    }
    (v.zaznam)(format!(
        "plagáty: {skupina} – server plagátov žiada odstup (HTTP {}) – {} s nič, plagáty sa odložia",
        c.stav,
        d.as_secs()
    ));
}

/// H58: výsledok prvej adresy skupiny (zmenšený obrázok servera): prvá šla → od nuly; nešla a ďalšia áno → odteraz
/// sa preskakuje. H60: po **prvom** jednoznačnom zlyhaní (4xx, formát), po dočasných po [`PRAH_PRVEJ`]; rozhodnutie
/// ide na kartu (`STAV.TXT`, platí [`PLATNOST_PRVEJ`]); do záznamu raz dôvod (len kód HTTP alebo druh).
fn prva_adresa(v: &Vnutro, skupina: Skupina, kluc: String, prva_sla: bool, dovod: Option<(String, bool)>) {
    let mut s = v.stav();
    if prva_sla {
        s.prva.entry(kluc).or_default().zlyhani = 0;
        return;
    }
    let Some((d, jednoznacne)) = dovod else { return };
    s.stat.prva_nejde += 1;
    s.stat.prva_dovod.clone_from(&d);
    let od = (v.hodiny)().unwrap_or_else(SystemTime::now);
    let p = s.prva.entry(kluc).or_default();
    p.zlyhani += 1;
    let prah = if jednoznacne { 1 } else { PRAH_PRVEJ };
    if p.zlyhani >= prah && !p.preskocit {
        p.preskocit = true;
        p.od = Some(od);
        p.dovod.clone_from(&d);
        let n = p.zlyhani;
        s.karta.stav_zmeneny = true;
        drop(s);
        // H147: náhľad odmietnutý kódom 403, originál s tým istým podpisom prišiel – podpis zrejme kryje aj `w`
        let podpis = if d.starts_with("HTTP 403") { "; 403 – podpis servera kryje aj w [H]" } else { "" };
        (v.zaznam)(format!(
            "plagáty: {skupina} – zmenšené zo servera nejdú ({d}{}) – ďalej len originály{podpis}{}",
            if jednoznacne { ", jednoznačné".to_string() } else { format!(", {n}× po sebe") },
            if v.karta.is_some() { "; karta si to pamätá 7 dní" } else { "" }
        ));
    }
}

/// Výsledok úlohy: do RAM, všetkým čakateľom, potom (zo siete) kódovanie a zápis na kartu.
fn hotovo(v: &Vnutro, u: &Uloha, p: Option<Plagat>, zdroj: Zdroj) {
    dobehnuta(&u.pamat);
    let mut s = v.stav();
    let cakatelia = s.bezi.remove(&u.pamat).unwrap_or_default();
    let Some(p) = p else {
        s.stat.chyby += 1;
        s.zlyhane.insert(u.z.zlyhanie(u.druh));
        return;
    };
    for (_, _, od) in &cakatelia {
        match zdroj {
            Zdroj::Karta | Zdroj::KartaIna => s.stat.karta += 1,
            Zdroj::Siet | Zdroj::SietLenRam => s.stat.siet += 1,
            Zdroj::Doma => s.stat.doma += 1,
            Zdroj::RamIna => s.stat.ram += 1,
            Zdroj::Vopred(_) => {
                s.stat.karta += 1;
                s.stat.karta_vopred += 1;
            }
        }
        s.stat.loga += u.druh.je_logo() as usize;
        s.stat.dorucene(*od);
        // H72: logá – odkiaľ a ako dlho čakali (od zoznamu obrazovky po doručenie)
        if u.druh.je_logo() {
            match zdroj {
                Zdroj::Siet | Zdroj::SietLenRam => s.stat.loga_siet += 1,
                Zdroj::RamIna => s.stat.loga_ram += 1,
                Zdroj::Karta | Zdroj::KartaIna | Zdroj::Vopred(_) | Zdroj::Doma => s.stat.loga_karta += 1,
            }
            let c = od.elapsed();
            s.stat.loga_cakanie += c;
            s.stat.loga_cakanie_max = s.stat.loga_cakanie_max.max(c);
            s.stat.loga_cakani += 1;
        }
    }
    if matches!(zdroj, Zdroj::KartaIna | Zdroj::RamIna | Zdroj::Vopred(true)) {
        s.stat.ina_sirka += 1;
    }
    // H65: z karty vopred (H58 predčítanie aj H65 vopred) – nikto nečakal; prvé doručenie z RAM sa počíta ako z karty
    let z_karty_vopred =
        u.predcitanie && cakatelia.is_empty() && matches!(zdroj, Zdroj::Karta | Zdroj::KartaIna);
    if u.predcitanie && cakatelia.is_empty() {
        if u.vopred {
            s.stat.vopred_nacitane += 1;
        } else {
            s.stat.predcitane += 1;
        }
    }
    if z_karty_vopred {
        s.ram(u.druh).vloz_vopred(u.pamat.clone(), p.clone(), v.limit_ram(u.druh));
    } else {
        s.ram(u.druh).vloz(u.pamat.clone(), p.clone(), v.limit_ram(u.druh));
    }
    let dorucit: Vec<(Dorucenie, String)> =
        cakatelia.into_iter().filter_map(|(sk, k, _)| s.dorucenie.get(sk).cloned().map(|d| (d, k))).collect();
    drop(s);
    // H58: najprv obrazovke, až potom kódovanie pre kartu
    for (d, k) in dorucit {
        let t = Instant::now();
        let f = faza(v, "doručenie");
        d(&k, p.clone());
        drop(f);
        v.stav().stat.rozpis.dorucenie.pridaj(t.elapsed());
    }
    // H60: na kartu len zo siete (iná šírka sa z karty či RAM zmenší pri každom použití – bez zápisu navyše)
    if zdroj != Zdroj::Siet || v.karta.is_none() {
        return;
    }
    // H72: kódovanie pre kartu (JPEG q90 – x86 9 ms, A55 odhad 50 ms) až pri zápise, keď je fronta prázdna –
    // ďalší viditeľný plagát nečaká; po ZAPIS_PO kódovanie a zápis hneď (pamäť RAM ohraničená)
    let mut s = v.stav();
    stiahnuty_znova(&mut s.karta, u);
    if s.karta.vypnuta {
        return;
    }
    s.karta.na_kodovanie.push((u.meno(), u.druh.je_logo(), p));
    if !u.druh.je_logo() && s.karta.sirky.len() < NAJVIAC_SIRIEK && s.karta.sirky.insert(u.z.sirka) {
        s.karta.stav_zmeneny = true;
    }
    // H142: obdĺžnik loga na karte – to isté logo v inom obdĺžniku sa potom vezme z karty
    if let Druh::Logo { vyska } = u.druh
        && s.karta.boxy_log.len() < NAJVIAC_SIRIEK
        && s.karta.boxy_log.insert((u.z.sirka, vyska))
    {
        s.karta.stav_zmeneny = true;
    }
    zapis_ak_plno(v, s);
}

/// Pamäť ohraničená – zapisuje vlákno, ktoré doručilo (H149 D1: ak už iné nezapisuje); H158 (nález H157 D3): po
/// začiatku konca procesu (dopis) nie.
fn zapis_ak_plno(v: &Vnutro, mut s: MutexGuard<'_, Stav>) {
    if s.karta.na_zapis.len() + s.karta.na_kodovanie.len() >= zapis_po(v.limity.ram)
        && !s.karta.zapis_bezi
        && !s.karta.koniec_procesu
    {
        let (z, k) = vezmi_zapis(&mut s);
        drop(s);
        zapis_na_kartu(v, z, k, Prerusenie::Nie);
    }
}

/// **H149 D1:** dávka zápisu na kartu pod zámkom stavu: hotové súbory a najviac [`ZAPIS_PO`] (najstarších) na
/// kódovanie; odteraz zapisuje toto vlákno ([`StavKarty::zapis_bezi`] – zruší ho [`ZapisBezi`] na konci zápisu, aj
/// po panike).
fn vezmi_zapis(s: &mut Stav) -> (Vec<Subor>, Vec<NaKodovanie>) {
    s.karta.zapis_bezi = true;
    let n = s.karta.na_kodovanie.len().min(ZAPIS_PO);
    (std::mem::take(&mut s.karta.na_zapis), s.karta.na_kodovanie.drain(..n).collect())
}

/// H149 D1: súbor na zápis na kartu (meno, bajty).
type Subor = (String, Vec<u8>);
/// H149 D1: obrázok na kódovanie pre kartu (meno, logo, body).
type NaKodovanie = (String, bool, Plagat);

/// **H149 D1:** koniec zápisu na kartu (aj po panike) – ďalší zápis smie začať.
struct ZapisBezi<'a>(&'a Vnutro);

impl Drop for ZapisBezi<'_> {
    fn drop(&mut self) {
        self.0.stav().karta.zapis_bezi = false;
    }
}

/// **H149 D1:** kedy kódovanie pre kartu prestane a zvyšok vráti na ďalší zápis.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Prerusenie {
    /// nikdy (pamäť ohraničená – zápis musí prebehnúť)
    Nie,
    /// keď vo fronte pribudne plagát (zápis pri nečinnosti – viditeľné majú prednosť)
    Fronta,
    /// po termíne (koniec procesu Domova – [`Plagaty::dopis`])
    Termin(Instant),
}

/// **H72:** zakóduje odložené obrázky pre kartu (JPEG, logá PNG) – práca CPU cez bránu ([`brana_cpu`]); pridá ich
/// k `zapis`. H142: najviac [`ZAPIS_PO`] na jedno otvorenie karty – dávku berie [`vezmi_zapis`] pod zámkom (H149 D1).
/// **H149 D1:** pri [`Prerusenie`] sa zvyšok vráti na začiatok čakajúcich (zapíše sa nabudúce).
fn zakoduj_odlozene(
    v: &Vnutro,
    odlozene: Vec<(String, bool, Plagat)>,
    zapis: &mut Vec<(String, Vec<u8>)>,
    prerusenie: Prerusenie,
    termin: Option<Instant>,
) {
    let mut posledne = Duration::ZERO;
    let mut odlozene = odlozene.into_iter();
    while let Some((meno, logo, p)) = odlozene.next() {
        // H152 (nález H150 D3): pri termíne kódovať len, kým ostáva čas aj na zápis zakódovaných (a tohto)
        let prerusit = match prerusenie {
            Prerusenie::Fronta => !v.stav().fronta.is_empty(),
            Prerusenie::Nie | Prerusenie::Termin(_) => false,
        } || termin.is_some_and(|t| {
            let odhad = v.stav().karta.odhad_zapisu.unwrap_or(ODHAD_ZAPISU);
            Instant::now() + posledne + odhad * (zapis.len() as u32 + 1) >= t
        });
        if prerusit {
            let mut s = v.stav();
            let zvysok: Vec<_> = std::iter::once((meno, logo, p)).chain(odlozene).collect();
            s.karta.na_kodovanie.splice(0..0, zvysok);
            break;
        }
        let brana = brana_cpu(v);
        let t = Instant::now();
        let subor = if logo { logo_na_png(&p) } else { na_jpeg(&p) };
        drop(brana);
        posledne = t.elapsed();
        v.stav().stat.rozpis.kodovanie.pridaj(posledne);
        if let Some(j) = subor {
            zapis.push((meno, j));
        }
    }
}

/// **H72:** obrázok nejde – čakatelia nedostanú nič. Plagát: zlyhanie (v tomto behu sa neskúša znova – ako doteraz).
/// Logo podľa druhu chyby: **404/410** – server ho nemá → zlyhanie a na kartu ([`NEEXISTUJE_PLATI`], len odtlačok
/// adresy); **trvalá** (iná 4xx, formát) → zlyhanie v tomto behu; **dočasná** (sieť, 5xx) → skúsi sa znova, keď ho
/// obrazovka zažiada, najskôr po [`DOCASNA_ZNOVA`]. Na 02 7. 12. zlyhalo 32 log bez rozlíšenia a v behu sa už
/// nepýtali.
fn zlyhalo(v: &Vnutro, u: &Uloha, ch: Chyba) {
    dobehnuta(&u.pamat);
    let mut s = v.stav();
    s.bezi.remove(&u.pamat);
    s.stat.chyby += 1;
    let k = u.z.zlyhanie(u.druh);
    if !u.druh.je_logo() {
        s.zlyhane.insert(k);
        return;
    }
    match ch {
        Chyba::Neexistuje { znama } => {
            s.stat.loga_404 += 1;
            if znama {
                s.stat.loga_404_zname += 1;
            } else if s.karta.neexistuju.len() < NAJVIAC_NEEXISTUJUCICH {
                let teraz = (v.hodiny)().unwrap_or_else(SystemTime::now);
                s.karta.neexistuju.insert(kluc_neexistujuceho(&u.z), teraz);
                if v.karta.is_some() && !s.karta.vypnuta {
                    s.karta.stav_zmeneny = true;
                    s.karta.neexistuju_zapisat = true;
                }
            }
            s.zlyhane.insert(k);
        }
        Chyba::Trvala => {
            s.stat.loga_ine += 1;
            s.zlyhane.insert(k);
        }
        Chyba::Docasna => {
            s.stat.loga_ine += 1;
            if s.docasne.len() >= NAJVIAC_NEEXISTUJUCICH {
                s.docasne.retain(|_, t| t.elapsed() < DOCASNA_ZNOVA);
            }
            s.docasne.insert(k, Instant::now());
        }
    }
}

/// H60: server žiada odstup – čakatelia nedostanú nič, nezapíše sa zlyhanie (obrazovka plagát zažiada znova).
fn odlozene(v: &Vnutro, u: &Uloha) {
    dobehnuta(&u.pamat);
    let mut s = v.stav();
    s.bezi.remove(&u.pamat);
    s.stat.odlozene += 1;
}

/// H64: predčítanie titulu bez výberu jazyka sa nestiahlo; ak ho obrazovka medzitým zažiadala (čakateľ), ide do
/// fronty ako viditeľný – na začiatok (API sa spýta).
fn preskocene(v: &Vnutro, u: &Uloha) {
    dobehnuta(&u.pamat);
    let mut s = v.stav();
    let cakatelia = s.bezi.remove(&u.pamat).unwrap_or_default();
    if cakatelia.is_empty() {
        return;
    }
    for (skupina, kluc, od) in cakatelia.into_iter().rev() {
        let z = Ziadost { kluc, ..u.z.clone() };
        s.fronta.push_front(Uloha {
            skupina,
            z,
            druh: u.druh,
            pamat: u.pamat.clone(),
            od,
            predcitanie: false,
            vopred: false,
        });
    }
    v.zmena.notify_all();
}

/// **H65: z karty do RAM vopred** – jedno pripojenie karty, najviac [`VOPRED_NARAZ`] položiek z fronty vopred
/// (zoznamy obrazoviek, súbory rozohriatia), po jednej: pred každou sa overí, či medzitým neprišiel kláves, viditeľná
/// žiadosť, koniec alebo teplo – vtedy sa prestane (zvyšok ostane vo fronte, pokračuje po ďalšom pokoji). Len čo je
/// na karte (nikdy sieť); dekódované v tvare pre obrazovku (šírka karty), do RAM s pôvodom „vopred“. Súbory
/// rozohriatia len do `rozpocet` bajtov RAM (polovica limitu). `otvorene` = karta už pripojená (rozohriatie).
fn vopred_z_karty(v: &Vnutro, otvorene: Option<&OtvorenaKarta>) {
    if v.karta.is_none() {
        return;
    }
    let znacka = v.znacka_klavesu();
    // H78: oddiel držaný obrazovkou – vopred bez zámku karty a bez pripájania (zoznam súborov už je)
    let drzana = match otvorene {
        None => {
            let s = v.stav();
            s.drzana.clone().filter(|_| s.karta.index.is_some())
        }
        Some(_) => None,
    };
    let vlastne;
    let koren: &Path = match (otvorene, &drzana) {
        (Some(o), _) => o.priecinok(),
        (None, Some(d)) => &d.koren,
        (None, None) => {
            vlastne = match OtvorenaKarta::otvor(v) {
                Ok(o) => o,
                Err(e) => return vypni_kartu(v, &e),
            };
            nacitaj_kartu(v, vlastne.priecinok());
            vlastne.priecinok()
        }
    };
    let limit = v.limit_ram(Druh::Plagat);
    for _ in 0..VOPRED_NARAZ {
        let x = {
            let mut s = v.stav();
            let teplota = v.teplota(&mut s);
            if teplota.is_some_and(|t| t >= v.teplo.ciel - PREDCITANIE_POD_CIELOM) {
                zahod_vopred(v, &mut s, teplota);
            }
            // H287: predchladenie (po filme, detail filmu) – vopred skončí, pokračuje pri ďalšej práci
            if s.koniec
                || !s.fronta.is_empty()
                || v.znacka_klavesu() != znacka
                || s.karta.vypnuta
                || s.bez_obrazovky
                || v.teplo.predchladenie()
            {
                break;
            }
            let Some(x) = s.vopred.pop_front() else { break };
            // čo už je v RAM alebo beží, netreba; inak meno súboru na karte
            let subor = match &x {
                Vopred::Uloha(u) => {
                    let v_ram =
                        s.ram(u.druh).ma(&u.pamat) || (!u.druh.je_logo() && s.ram.ma_subor(&u.meno()));
                    if v_ram || s.bezi.contains_key(&u.pamat) {
                        continue;
                    }
                    let Some(ix) = s.karta.index.as_ref() else { continue };
                    let Some((m, _)) = na_karte(u, ix, &s.karta) else { continue };
                    s.bezi.insert(u.pamat.clone(), Vec::new());
                    rozbehnuta(u);
                    m
                }
                Vopred::Subor(m) => {
                    let na_karte = s.karta.index.as_ref().is_some_and(|ix| ix.contains_key(m));
                    if s.ram.ma_subor(m) || !na_karte || s.rozpocet_rozohriatia == 0 {
                        continue;
                    }
                    m.clone()
                }
            };
            (x, subor)
        };
        let (x, m) = x;
        let t = Instant::now();
        let c = cesta(v, koren, &m);
        let b = fs::read(&c).ok();
        match x {
            Vopred::Uloha(u) => {
                let p = b.and_then(|b| dekoduj_druh(&b, u.druh, u.z.sirka));
                v.stav().stat.rozpis.vopred.pridaj(t.elapsed());
                match p {
                    Some(p) => {
                        // ako H58 (citaj_z_karty): vek zásahu a čas použitia súboru na karte
                        {
                            let mut s = v.stav();
                            zasah_z_karty(&mut s.karta, &m, (v.hodiny)());
                            pouzity(v, &mut s.karta, &m);
                        }
                        let ina = m != u.meno();
                        hotovo(v, &u, Some(p), if ina { Zdroj::KartaIna } else { Zdroj::Karta });
                    }
                    // súbor nejde (zmazaný, poškodený) – nič; čakateľ (obrazovka ho medzitým zažiadala) do fronty
                    None => preskocene(v, &u),
                }
            }
            Vopred::Subor(_) => {
                // prirodzená šírka súboru = šírka karty, pre ktorú sa zapísal (bez ďalšieho zmenšenia)
                let p = b.and_then(|b| dekoduj(&b, usize::MAX));
                let mut s = v.stav();
                s.stat.rozpis.vopred.pridaj(t.elapsed());
                // čas použitia na karte až pri doručení ([`pouzity_subor`]) – rozohriatie samo nič „nepoužije“
                if let Some(p) = p.filter(|p| p.body.len() * 4 <= s.rozpocet_rozohriatia) {
                    s.rozpocet_rozohriatia -= p.body.len() * 4;
                    s.stat.vopred_nacitane += 1;
                    s.ram.vloz(kluc_suboru(&m), p, limit);
                }
            }
        }
    }
}

/// **H65: rozohriatie po štarte Domova** (raz) – pripojí kartu, načíta zoznam súborov (ak ešte nie je – prvé
/// otvorenie S3 ho už nečaká), vyberie úvod obrazoviek a najnovšie použité ([`mena_rozohriatia`]) a v tom istom
/// pripojení začne z karty do RAM vopred ([`vopred_z_karty`]); zvyšok pokračuje po dávkach pri pokoji.
fn rozohrej_z_karty(v: &Vnutro) {
    if v.karta.is_none() {
        return;
    }
    let t = Instant::now();
    let o = match OtvorenaKarta::otvor(v) {
        Ok(o) => o,
        Err(e) => return vypni_kartu(v, &e),
    };
    nacitaj_kartu(v, o.priecinok());
    let limit = v.limit_ram(Druh::Plagat);
    let (n, z_uvodu, suborov) = {
        let mut s = v.stav();
        let (mena, z_uvodu) = mena_rozohriatia(&s.karta, &s.ram, najviac_vopred(limit, VOPRED_ROZOHRIATIE));
        let suborov = s.karta.index.as_ref().map_or(0, HashMap::len);
        s.rozpocet_rozohriatia = limit / VOPRED_ROZOHRIATIE.0;
        let n = mena.len();
        // pred zoznamy obrazoviek nie – tie sú bližšie k tomu, čo sa ukáže
        s.vopred.extend(mena.into_iter().map(Vopred::Subor));
        (n, z_uvodu, suborov)
    };
    (v.zaznam)(format!(
        "plagáty: vopred po štarte Domova – z karty do RAM {n} (úvod obrazoviek {z_uvodu}, podľa času použitia {}), \
         súborov na karte {suborov}, zoznam {} ms",
        n - z_uvodu,
        t.elapsed().as_millis()
    ));
    vopred_z_karty(v, Some(&o));
}

/// Cesta súboru pamäte na karte (H60: na 2. oddiele v podpriečinku podľa prvého znaku mena).
fn cesta(v: &Vnutro, priecinok: &Path, meno: &str) -> PathBuf {
    match meno.get(..1) {
        Some(c) if v.rozdelene => priecinok.join(c).join(meno),
        _ => priecinok.join(meno),
    }
}

/// H60: pri prvom pripojení karty: zoznam súborov a stav služby (šírky, prvé adresy, posledná údržba). H63: aj
/// štatistika zásahov od predošlej údržby a zoznam zmazaných pre vek.
fn nacitaj_kartu(v: &Vnutro, priecinok: &Path) {
    if v.stav().karta.index.is_some() {
        return;
    }
    let ix = citaj_index(priecinok, v.rozdelene);
    let st = citaj_stav(&priecinok.join(SUBOR_STAVU));
    let zmazane = citaj_zmazane(&priecinok.join(SUBOR_ZMAZANYCH));
    let riadky = {
        let mut s = v.stav();
        if s.karta.index.is_some() {
            return;
        }
        s.karta.index = Some(ix);
        s.karta.zmazane_pre_vek = zmazane;
        prijmi_stav(v, &mut s, st)
    };
    for r in riadky {
        (v.zaznam)(r);
    }
}

/// H60: súbor použitý z karty – čas použitia sa v indexe obnoví (a na karte pri ďalšom zápise), najviac raz za deň.
fn pouzity(v: &Vnutro, k: &mut StavKarty, meno: &str) {
    let Some(teraz) = (v.hodiny)() else { return };
    if let Some((_, t)) = k.index.as_mut().and_then(|ix| ix.get_mut(meno))
        && teraz.duration_since(*t).is_ok_and(|d| d >= OBNOVA_POUZITIA)
    {
        *t = teraz;
        k.pouzite.insert(meno.to_string());
    }
}

/// H65: súbor karty z rozohriatia doručený obrazovke – vek zásahu (H63) a čas použitia (H60) ako pri čítaní z karty.
fn pouzity_subor(v: &Vnutro, k: &mut StavKarty, meno: &str) {
    zasah_z_karty(k, meno, (v.hodiny)());
    pouzity(v, k, meno);
}

/// H60: čas použitia na karte (čas zmeny súboru) pre použité súbory – jeden zápis priečinka na súbor a deň.
fn obnov_pouzitie(v: &Vnutro, priecinok: &Path) {
    let pouzite = std::mem::take(&mut v.stav().karta.pouzite);
    let Some(teraz) = (v.hodiny)() else { return };
    for m in pouzite {
        let _ = fs::OpenOptions::new()
            .write(true)
            .open(cesta(v, priecinok, &m))
            .and_then(|f| f.set_modified(teraz));
    }
}

/// Načíta zoznam súborov na karte (raz), potom plagáty úloh, ktoré na karte sú – jedno pripojenie. H58: čas
/// čítania z karty do rozpisu (na plagát). H60: aj ten istý obrázok v inej šírke a meno spred H60.
///
/// **H78:** pod zámkom karty (`kontrola_karty::ZAPIS`, pripojený oddiel) **len čítanie bajtov** (16 × ~17 kB) –
/// vráti prečítané ([`ZKarty`] – dekóduje [`dekoduj_z_karty`] mimo zámku, čas použitia až po dekódovaní) a úlohy,
/// ktoré na karte nie sú alebo sa nedali prečítať (sieť). Predtým sa pod zámkom aj dekódovalo (02 [H] 13–20 ms na
/// plagát) a prvý plagát čakal na celú dávku. Súbory, ktoré sa predtým nedali dekódovať, sa tu zmažú. Viditeľná
/// dávka pri obrazovke oddiel podrží ([`DrzanaKarta`]) – ďalšie dávky čítajú bez zámku a bez pripájania
/// ([`citaj_z_drzanej`]) a každý prečítaný plagát odovzdajú hneď (`hotovy` – dekódovanie a doručenie, kým sa číta
/// ďalší); vrátia potom len to, čo sa prečítalo pod zámkom (po chybe držania).
fn citaj_z_karty(v: &Vnutro, ulohy: Vec<Uloha>, hotovy: &mut dyn FnMut(ZKarty)) -> (Vec<ZKarty>, Vec<Uloha>) {
    if v.karta.is_none() {
        return (Vec::new(), ulohy);
    }
    let (mena, drzana) = {
        let s = v.stav();
        if s.karta.vypnuta {
            return (Vec::new(), ulohy);
        }
        let mena = s
            .karta
            .index
            .as_ref()
            .map(|ix| ulohy.iter().map(|u| na_karte(u, ix, &s.karta)).collect::<Vec<_>>());
        let drzana = if mena.is_some() { s.drzana.clone() } else { None };
        (mena, drzana)
    };
    if mena.as_ref().is_some_and(|m| m.iter().all(Option::is_none)) {
        return (Vec::new(), ulohy);
    }
    let davka = Arc::new(DavkaKarty { od: Instant::now(), prvy: std::sync::atomic::AtomicBool::new(false) });
    if let (Some(d), Some(mena)) = (drzana, mena.as_ref()) {
        return citaj_z_drzanej(v, d, ulohy, mena.clone(), davka, hotovy);
    }
    let viditelna = ulohy.iter().any(|u| !u.predcitanie);
    let t = Instant::now();
    let o = match OtvorenaKarta::otvor(v) {
        Ok(o) => o,
        Err(e) => {
            vypni_kartu(v, &e);
            return (Vec::new(), ulohy);
        }
    };
    let mena = match mena {
        Some(m) => m,
        None => {
            nacitaj_kartu(v, o.priecinok());
            let s = v.stav();
            match s.karta.index.as_ref() {
                Some(ix) => ulohy.iter().map(|u| na_karte(u, ix, &s.karta)).collect(),
                None => ulohy.iter().map(|_| None).collect(),
            }
        }
    };
    zmaz_chybne(v, o.priecinok());
    // pripojenie a zoznam súborov sa rozpočíta na prečítané plagáty
    let mut spolocne = t.elapsed();
    let mut casy = Vec::new();
    let mut chybne = Vec::new();
    let mut precitane = Vec::new();
    let mut zo_siete = Vec::new();
    for (u, m) in ulohy.into_iter().zip(mena) {
        let Some((m, ina)) = m else {
            zo_siete.push(u);
            continue;
        };
        let t = Instant::now();
        let c = cesta(v, o.priecinok(), &m);
        match fs::read(&c) {
            Ok(data) if !data.is_empty() => {
                casy.push(t.elapsed() + std::mem::take(&mut spolocne));
                precitane.push(ZKarty { u, meno: m, ina, data, davka: Arc::clone(&davka) });
            }
            _ => {
                let _ = fs::remove_file(&c);
                chybne.push(m);
                zo_siete.push(u);
            }
        }
    }
    // H78: obrazovka s plagátmi – oddiel podržať pre ďalšie dávky (vytvorí sa pod zámkom, potom bez neho)
    let drzat = {
        let s = v.stav();
        viditelna && !s.bez_obrazovky && !s.drzanie_nejde && s.drzana.is_none() && !s.karta.vypnuta
    };
    let drzana = drzat.then(|| drz_kartu(v, &o));
    let zamok = t.elapsed();
    drop(o);
    let mut s = v.stav();
    s.stat.rozpis.zamok_karty.pridaj(zamok);
    for c in casy {
        s.stat.rozpis.karta.pridaj(c);
    }
    if let Some(x) = s.karta.index.as_mut() {
        for m in chybne {
            x.remove(&m);
        }
    }
    match drzana {
        Some(Ok(d)) if s.drzana.is_none() => {
            s.drzana = Some(Arc::new(d));
            s.drzana_pouzita = Instant::now();
            s.drzanie_uvolnit = false;
            s.stat.drzani += 1;
        }
        Some(Err(e)) if !std::mem::replace(&mut s.drzanie_nejde, true) => {
            drop(s);
            (v.zaznam)(format!(
                "plagáty: karta sa počas obrazovky nedrží ({:?}) – pripojenie pri každej dávke ako doteraz",
                e.kind()
            ));
        }
        _ => {}
    }
    (precitane, zo_siete)
}

/// **H78:** čítanie dávky cez držaný oddiel ([`DrzanaKarta`]) – **bez zámku karty a bez pripájania**. Chýbajúci súbor
/// (zmazaný medzitým) ide do siete ako doteraz; iná chyba (vytiahnutá karta, chyba nosiča) držanie uvoľní a zvyšok
/// dávky sa číta po starom (pripojenie pod zámkom – pri chybe karta vypnutá, len RAM).
fn citaj_z_drzanej(
    v: &Vnutro,
    d: Arc<DrzanaKarta>,
    ulohy: Vec<Uloha>,
    mena: Vec<Option<(String, bool)>>,
    davka: Arc<DavkaKarty>,
    hotovy: &mut dyn FnMut(ZKarty),
) -> (Vec<ZKarty>, Vec<Uloha>) {
    let mut casy = Vec::new();
    let mut chybne = Vec::new();
    let mut zo_siete = Vec::new();
    let mut znova = Vec::new();
    for (u, m) in ulohy.into_iter().zip(mena) {
        let Some((m, ina)) = m else {
            zo_siete.push(u);
            continue;
        };
        if !znova.is_empty() {
            znova.push(u);
            continue;
        }
        let t = Instant::now();
        match fs::read(cesta(v, &d.koren, &m)) {
            Ok(data) if !data.is_empty() => {
                casy.push(t.elapsed());
                // bez zámku – hneď ďalej (dekódovanie a doručenie, kým sa číta ďalší)
                hotovy(ZKarty { u, meno: m, ina, data, davka: Arc::clone(&davka) });
            }
            // zmazaný (údržba, limit) alebo prázdny – zmaže sa pod zámkom pri ďalšom otvorení karty
            Ok(_) => {
                chybne.push(m);
                zo_siete.push(u);
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                chybne.push(m);
                zo_siete.push(u);
            }
            Err(_) => znova.push(u),
        }
    }
    {
        let mut s = v.stav();
        s.drzana_pouzita = Instant::now();
        s.stat.z_drzanej += 1;
        for c in casy {
            s.stat.rozpis.karta.pridaj(c);
        }
        if let Some(x) = s.karta.index.as_mut() {
            for m in &chybne {
                x.remove(m);
            }
        }
        s.karta.chybne.extend(chybne);
        if !znova.is_empty() && s.drzana.as_ref().is_some_and(|x| Arc::ptr_eq(x, &d)) {
            s.drzana = None;
        }
    }
    drop(d);
    if znova.is_empty() {
        return (Vec::new(), zo_siete);
    }
    // H78: chyba karty počas držania – ako doteraz (nové pripojenie pod zámkom; vytiahnutá karta → len RAM)
    let (precitane, z) = citaj_z_karty(v, znova, hotovy);
    zo_siete.extend(z);
    (precitane, zo_siete)
}

/// **H78:** zmaže súbory karty, ktoré sa po čítaní nedali dekódovať (dekódovanie je mimo zámku karty – zmažú sa pri
/// najbližšom otvorení karty).
fn zmaz_chybne(v: &Vnutro, priecinok: &Path) {
    let chybne = std::mem::take(&mut v.stav().karta.chybne);
    for m in chybne {
        let _ = fs::remove_file(cesta(v, priecinok, &m));
    }
}

/// Súbory pamäte plagátov v priečinku (len naše mená – odtlačok `.jpg`, logá `.png`); H60: na 2. oddiele
/// v podpriečinkoch `0`–`f`.
fn citaj_index(p: &Path, rozdelene: bool) -> HashMap<String, (u64, SystemTime)> {
    let mut ix = HashMap::new();
    let mut pridaj = |priecinok: &Path| {
        let Ok(rd) = fs::read_dir(priecinok) else { return };
        for e in rd.flatten() {
            let Ok(m) = e.file_name().into_string() else { continue };
            let Ok(md) = e.metadata() else { continue };
            if md.is_file() && m.len() == 28 && (m.ends_with(".jpg") || je_logo_na_karte(&m)) {
                ix.insert(m, (md.len(), md.modified().unwrap_or(SystemTime::UNIX_EPOCH)));
            }
        }
    };
    if rozdelene {
        for c in "0123456789abcdef".chars() {
            pridaj(&p.join(c.to_string()));
        }
    } else {
        pridaj(p);
    }
    ix
}

/// **H60:** čo zmazať z karty (index už bez toho): (1) nepoužité dlhšie ako [`NEPOUZITY_NAJDLHSIE`] – len s časom
/// zo siete; (2) nad limit druhu (plagáty, logá) najmenej nedávno použité, kým nie je 90 % limitu; (3) pri voľnom
/// mieste pod `volne_aspon` najmenej nedávno použité, kým sa neuvoľní, čo chýba. Vráti (mená, z toho starých).
fn vyber_na_zmazanie(
    ix: &mut HashMap<String, (u64, SystemTime)>,
    limity: &LimityPamate,
    volne: Option<u64>,
    teraz: Option<SystemTime>,
) -> (Vec<String>, usize) {
    let mut zmaz = Vec::new();
    if let Some(teraz) = teraz {
        let stare: Vec<String> = ix
            .iter()
            .filter(|(_, (_, t))| teraz.duration_since(*t).is_ok_and(|d| d > NEPOUZITY_NAJDLHSIE))
            .map(|(m, _)| m.clone())
            .collect();
        for m in &stare {
            ix.remove(m);
        }
        zmaz.extend(stare);
    }
    let starych = zmaz.len();
    let mut podla_veku: Vec<(String, u64, SystemTime)> =
        ix.iter().map(|(m, (n, t))| (m.clone(), *n, *t)).collect();
    podla_veku.sort_by(|a, b| a.2.cmp(&b.2).then_with(|| a.0.cmp(&b.0)));
    for (logo, limit) in [(false, limity.karta), (true, limity.karta_log)] {
        let mut spolu: u64 =
            podla_veku.iter().filter(|(m, _, _)| je_logo_na_karte(m) == logo).map(|x| x.1).sum();
        if spolu <= limit {
            continue;
        }
        for (m, n, _) in podla_veku.iter().filter(|(m, _, _)| je_logo_na_karte(m) == logo) {
            if spolu <= limit / 10 * 9 {
                break;
            }
            spolu -= n;
            ix.remove(m);
            zmaz.push(m.clone());
        }
    }
    if let Some(volne) = volne
        && volne < limity.volne_aspon
    {
        // uvoľniť, čo chýba, a navyše 1/16 rezervy (nie pri každom zápise znova)
        let mut chyba = limity.volne_aspon - volne + limity.volne_aspon / 16;
        for (m, n, _) in &podla_veku {
            if chyba == 0 {
                break;
            }
            if ix.remove(m).is_some() {
                chyba = chyba.saturating_sub(*n);
                zmaz.push(m.clone());
            }
        }
    }
    (zmaz, starych)
}

/// H60: voľné bajty na oddiele priečinka (len keď sa sleduje). H63: z toho istého `statvfs` aj veľkosť oddielu (do
/// stavu – limity 2. oddielu v percentách); vráti (limity karty, voľné bajty).
fn miesto_a_limity(v: &Vnutro, priecinok: &Path) -> (LimityPamate, Option<u64>) {
    let m = if v.limity.volne_aspon > 0 { (v.oddiel)(priecinok) } else { None };
    let mut s = v.stav();
    if let Some((velkost, _)) = m.filter(|&(velkost, _)| velkost > 0) {
        s.karta.velkost = Some(velkost);
    }
    (limity_karty(v, s.karta.velkost), m.map(|(_, volne)| volne))
}

/// H63: limity karty – na 2. oddiele so známou veľkosťou v percentách ([`limity_datoveho`]), inak pevné (záloha).
fn limity_karty(v: &Vnutro, velkost: Option<u64>) -> LimityPamate {
    match velkost {
        Some(b) if v.rozdelene => {
            LimityPamate { ram: v.limity.ram, ram_log: v.limity.ram_log, ..limity_datoveho(b) }
        }
        _ => v.limity,
    }
}

/// Zapíše zmenšené plagáty na kartu (jedno pripojenie) a zmaže najmenej nedávno použité nad limit. H60: pred
/// zápisom voľné miesto (vždy aspoň `volne_aspon`; keď sa nedá uvoľniť, nezapíše sa nič), čas použitia použitých
/// súborov a stav služby, ak sa zmenil. H63: limity 2. oddielu podľa jeho veľkosti ([`miesto_a_limity`]).
fn zapis_na_kartu(
    v: &Vnutro,
    mut zapis: Vec<(String, Vec<u8>)>,
    kodovat: Vec<(String, bool, Plagat)>,
    prerusenie: Prerusenie,
) {
    // H149 D1: koniec zápisu (aj návrat bez karty, chyba, panika) – ďalší zápis smie začať
    let _bezi = ZapisBezi(v);
    if v.karta.is_none() {
        return;
    }
    let _f = faza(v, "zápis na kartu");
    // H152 (nález H150 D3): termín – vlastný (dopis) alebo koniec procesu (aj zápis vlákna služby)
    let termin = termin_zapisu(v, prerusenie);
    // H72: odložené kódovanie (fronta je prázdna alebo ich je ZAPIS_PO)
    zakoduj_odlozene(v, kodovat, &mut zapis, prerusenie, termin);
    if zapis.is_empty() && termin.is_some() {
        // H152: pri termíne nič na zápis – karta sa neotvára
        return;
    }
    let o = match OtvorenaKarta::otvor(v) {
        Ok(o) => o,
        Err(e) => return vypni_kartu(v, &e),
    };
    nacitaj_kartu(v, o.priecinok());
    // H78: pred zápisom (ten istý súbor sa mohol medzitým stiahnuť znova)
    zmaz_chybne(v, o.priecinok());
    obnov_pouzitie(v, o.priecinok());
    let nove: u64 = zapis.iter().map(|(_, b)| b.len() as u64).sum();
    let (limity, volne) = miesto_a_limity(v, o.priecinok());
    let teraz = (v.hodiny)();
    // voľné miesto pred zápisom (s novými súbormi)
    let zmaz = {
        let mut s = v.stav();
        let ix = s.karta.index.get_or_insert_with(HashMap::new);
        let bez_limitu = LimityPamate { karta: u64::MAX, karta_log: u64::MAX, ..limity };
        vyber_na_zmazanie(ix, &bez_limitu, volne.map(|f| f.saturating_sub(nove)), None).0
    };
    let uvolnene = zmaz_subory(v, o.priecinok(), &zmaz);
    let miesta_dost = volne.is_none_or(|f| (f + uvolnene).saturating_sub(nove) >= limity.volne_aspon);
    let mut zapisane = Vec::new();
    let mut chyba = None;
    let mut casy = Vec::new();
    let mut zvysok = Vec::new();
    if miesta_dost {
        let mut najdlhsi = Duration::ZERO;
        let mut subory = zapis.into_iter();
        while let Some((m, b)) = subory.next() {
            // H152 (nález H150 D3): termín aj pri zápise – súbor, ktorý by sa už nestihol, ostane na neskôr
            if termin.is_some_and(|t| Instant::now() + najdlhsi >= t) {
                zvysok = std::iter::once((m, b)).chain(subory).collect();
                break;
            }
            let t = Instant::now();
            let c = cesta(v, o.priecinok(), &m);
            let r = c.parent().map_or(Ok(()), fs::create_dir_all).and_then(|_| fs::write(&c, &b));
            #[cfg(test)]
            std::thread::sleep(Duration::from_millis(v.zapis_oneskorenie_ms.load(Ordering::SeqCst)));
            let d = t.elapsed();
            najdlhsi = najdlhsi.max(d);
            casy.push(d);
            match r {
                Ok(()) => zapisane.push((m, b.len() as u64)),
                Err(e) => {
                    chyba = Some(e);
                    break;
                }
            }
        }
    }
    let mut s = v.stav();
    if !casy.is_empty() {
        s.karta.odhad_zapisu = Some(casy.iter().sum::<Duration>() / casy.len() as u32);
    }
    for c in casy {
        s.stat.rozpis.zapis.pridaj(c);
    }
    if !zvysok.is_empty() {
        s.karta.na_zapis.splice(0..0, zvysok);
    }
    let cas_zapisu = teraz.unwrap_or_else(SystemTime::now);
    let ix = s.karta.index.get_or_insert_with(HashMap::new);
    for (m, n) in zapisane {
        ix.insert(m, (n, cas_zapisu));
    }
    // limit: najmenej nedávno použité preč – plagáty a logá (H45) každé vo svojom diele karty
    let (zmaz, _) = vyber_na_zmazanie(ix, &limity, None, None);
    let plna_prvykrat = !miesta_dost && !std::mem::replace(&mut s.karta.plna_hlasena, true);
    drop(s);
    zmaz_subory(v, o.priecinok(), &zmaz);
    zapis_stav_ak_treba(v, o.priecinok());
    drop(o);
    if plna_prvykrat {
        (v.zaznam)(format!(
            "plagáty: na oddiele je menej ako {} MiB voľných – nové plagáty len v RAM",
            limity.volne_aspon >> 20
        ));
    }
    if let Some(e) = chyba {
        vypni_kartu(v, &e);
    }
}

/// **H152 (nález H150 D3):** termín zápisu na kartu – vlastný ([`Prerusenie::Termin`]) alebo koniec procesu
/// ([`StavKarty::termin_konca`]), skorší z nich.
fn termin_zapisu(v: &Vnutro, prerusenie: Prerusenie) -> Option<Instant> {
    let vlastny = match prerusenie {
        Prerusenie::Termin(t) => Some(t),
        Prerusenie::Nie | Prerusenie::Fronta => None,
    };
    match (vlastny, v.stav().karta.termin_konca) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// H60: zmaže súbory pamäte; vráti uvoľnené bajty.
fn zmaz_subory(v: &Vnutro, priecinok: &Path, mena: &[String]) -> u64 {
    mena.iter()
        .filter_map(|m| {
            let c = cesta(v, priecinok, m);
            let n = fs::metadata(&c).map_or(0, |md| md.len());
            fs::remove_file(&c).ok().map(|_| n)
        })
        .sum()
}

/// **H60: údržba karty** (raz za deň pri nečinnosti): nepoužité 120 dní preč, limit, voľné miesto, čas použitia,
/// stav; po prechode na 2. oddiel raz zmaže starý `PLAGATY/` na 1. oddiele. Jeden riadok do záznamu – len počty;
/// H63: aj limit a voľné miesto, ktoré platia (na 2. oddiele v percentách jeho veľkosti – [`opis_limitov`]),
/// a zásahy z karty podľa veku a znova stiahnuté po zmazaní od predošlej údržby ([`opis_zasahov`]; potom od nuly).
fn udrzba(v: &Vnutro) {
    if v.karta.is_none() {
        return;
    }
    let o = match OtvorenaKarta::otvor(v) {
        Ok(o) => o,
        Err(e) => return vypni_kartu(v, &e),
    };
    nacitaj_kartu(v, o.priecinok());
    obnov_pouzitie(v, o.priecinok());
    let (limity, volne) = miesto_a_limity(v, o.priecinok());
    let teraz = (v.hodiny)();
    let (zmaz, starych, suborov, bajtov, velkost, zasahy, znova, zmazane) = {
        let mut s = v.stav();
        let velkost = s.karta.velkost;
        let ix = s.karta.index.get_or_insert_with(HashMap::new);
        let (z, st) = vyber_na_zmazanie(ix, &limity, volne, teraz);
        let bajtov: u64 = ix.values().map(|(n, _)| n).sum();
        let n = ix.len();
        if let Some(t) = teraz {
            s.karta.udrzba = Some(t);
            s.karta.stav_zmeneny = true;
            // H63: zmazané pre vek do zoznamu (znova stiahnuté po zmazaní)
            pridaj_zmazane(&mut s.karta, &z[..st], t);
        }
        // H63: štatistika zásahov od predošlej údržby do riadka, na karte od nuly
        let zasahy = std::mem::take(&mut s.karta.vek_zasahov);
        let znova = std::mem::take(&mut s.karta.znova_stiahnute);
        s.karta.stav_zmeneny |= zasahy.iter().any(|&n| n > 0) || znova > 0;
        let zmazane =
            std::mem::take(&mut s.karta.zmazane_zmenene).then(|| text_zmazanych(&s.karta.zmazane_pre_vek));
        (z, st, n, bajtov, velkost, zasahy, znova, zmazane)
    };
    zmaz_subory(v, o.priecinok(), &zmaz);
    let volne = if zmaz.is_empty() { volne } else { miesto_a_limity(v, o.priecinok()).1 };
    zapis_stav_ak_treba(v, o.priecinok());
    if let Some(t) = zmazane
        && fs::write(o.priecinok().join(SUBOR_ZMAZANYCH), t).is_err()
    {
        v.stav().karta.zmazane_zmenene = true;
    }
    drop(o);
    let stary = match &v.stary {
        Some(f) if !std::mem::replace(&mut v.stav().karta.stary_hotovo, true) => f().ok(),
        _ => None,
    };
    (v.zaznam)(format!(
        "plagáty: údržba karty – súborov {suborov} ({} MiB), zmazané nepoužité {starych}, nad limit {}{}; {}; {}{}",
        bajtov >> 20,
        zmaz.len() - starych,
        volne.map_or(String::new(), |f| format!(", voľné {} MiB", f >> 20)),
        opis_limitov(&limity, v.rozdelene, velkost),
        opis_zasahov(&zasahy, znova),
        match stary {
            Some(n) if n > 0 => format!("; starý PLAGATY/ na 1. oddiele zmazaný ({n} súborov)"),
            _ => String::new(),
        }
    ));
}

/// H60: obsah súboru stavu (bez adries – servery len odtlačkom).
#[derive(Debug, Default, PartialEq)]
struct StavSuboru {
    udrzba: Option<SystemTime>,
    sirky: BTreeSet<usize>,
    /// H142: obdĺžniky log
    boxy_log: BTreeSet<(usize, usize)>,
    /// (kľúč prvej adresy, kedy, dôvod)
    prva: Vec<(String, SystemTime, String)>,
    /// H63: zásahy z karty podľa veku a znova stiahnuté po zmazaní – od predošlej údržby
    vek_zasahov: [u64; 6],
    znova_stiahnute: u64,
    /// H65: úvod skupín – (skupina, kedy, mená súborov)
    uvod: Vec<(String, SystemTime, Vec<String>)>,
    /// H72: logá, ktoré server nemá – (odtlačok adresy, kedy)
    neexistuju: Vec<(u64, SystemTime)>,
}

fn sekundy(t: SystemTime) -> u64 {
    t.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// H60: prečíta `STAV.TXT` (iná verzia alebo poškodené riadky sa preskočia).
fn citaj_stav(p: &Path) -> StavSuboru {
    let mut st = StavSuboru::default();
    let Ok(t) = fs::read_to_string(p) else { return st };
    let mut riadky = t.lines();
    if riadky.next().map(str::trim) != Some(HLAVICKA_STAVU) {
        return st;
    }
    let cas = |x: &str| x.parse::<u64>().ok().map(|s| SystemTime::UNIX_EPOCH + Duration::from_secs(s));
    for r in riadky {
        let c: Vec<&str> = r.split_whitespace().collect();
        match c.as_slice() {
            ["udrzba", t] => st.udrzba = cas(t),
            ["zasahy", n @ ..] => {
                for (x, n) in st.vek_zasahov.iter_mut().zip(n) {
                    *x = n.parse().unwrap_or(0);
                }
            }
            ["znova", n] => st.znova_stiahnute = n.parse().unwrap_or(0),
            // H65: úvod skupiny – len mená súborov pamäte (odtlačky), nikdy adresy
            ["uvod", skupina, t, mena @ ..] if je_meno_skupiny(skupina) && st.uvod.len() < UVOD_SKUPIN => {
                if let Some(t) = cas(t) {
                    let m: Vec<String> = mena
                        .iter()
                        .filter(|m| je_odtlacok(m))
                        .take(UVOD_NAJVIAC)
                        .map(|m| m.to_string())
                        .collect();
                    if !m.is_empty() {
                        st.uvod.push((skupina.to_string(), t, m));
                    }
                }
            }
            ["sirky", w @ ..] => {
                st.sirky =
                    w.iter().filter_map(|x| x.parse().ok()).filter(|&x| x > 0).take(NAJVIAC_SIRIEK).collect()
            }
            // H142: obdĺžniky log `ŠxV` (staršia verzia riadok nepozná a preskočí ho)
            ["loga", b @ ..] => {
                st.boxy_log = b
                    .iter()
                    .filter_map(|x| box_z_kluca(x))
                    .filter(|&(w, h)| w > 0 && h > 0)
                    .take(NAJVIAC_SIRIEK)
                    .collect()
            }
            // H72: logo, ktoré server nemá – len odtlačok adresy
            ["neexistuje", h, t] if h.len() == 16 && st.neexistuju.len() < NAJVIAC_NEEXISTUJUCICH => {
                if let (Ok(h), Some(t)) = (u64::from_str_radix(h, 16), cas(t)) {
                    st.neexistuju.push((h, t));
                }
            }
            ["prva", skupina, server, t, dovod @ ..]
                if server.len() == 16 && server.bytes().all(|b| b.is_ascii_hexdigit()) =>
            {
                if let Some(t) = cas(t) {
                    st.prva.push((format!("{skupina} {server}"), t, dovod.join(" ")));
                }
            }
            _ => {}
        }
    }
    st
}

/// H60: prevezme stav z karty (šírky, posledná údržba, prvé adresy, ktoré nejdú – len platné); riadky do záznamu.
fn prijmi_stav(v: &Vnutro, s: &mut Stav, st: StavSuboru) -> Vec<String> {
    for w in st.sirky {
        if s.karta.sirky.len() < NAJVIAC_SIRIEK {
            s.karta.sirky.insert(w);
        }
    }
    for b in st.boxy_log {
        if s.karta.boxy_log.len() < NAJVIAC_SIRIEK {
            s.karta.boxy_log.insert(b);
        }
    }
    s.karta.udrzba = s.karta.udrzba.or(st.udrzba);
    for (x, n) in s.karta.vek_zasahov.iter_mut().zip(st.vek_zasahov) {
        *x += n;
    }
    s.karta.znova_stiahnute += st.znova_stiahnute;
    // H65: úvod skupín z karty – ak ho tento beh ešte nezapísal
    for (skupina, kedy, mena) in st.uvod {
        s.karta.uvod.entry(skupina).or_insert((kedy, mena));
    }
    let teraz = (v.hodiny)().unwrap_or_else(SystemTime::now);
    // H72: chýbajúce logá – len platné (7 dní)
    for (h, kedy) in st.neexistuju {
        if teraz.duration_since(kedy).unwrap_or(Duration::ZERO) <= NEEXISTUJE_PLATI
            && s.karta.neexistuju.len() < NAJVIAC_NEEXISTUJUCICH
        {
            s.karta.neexistuju.entry(h).or_insert(kedy);
        }
    }
    let mut riadky = Vec::new();
    for (kluc, od, dovod) in st.prva {
        let vek = teraz.duration_since(od).unwrap_or(Duration::ZERO);
        // H72: rozhodnutie spred H72 len s kódom 4xx (bez opisu problému) sa raz overí znova – dôvod z tela
        // odpovede povie, prečo server zmenšenie odmieta (jedna žiadosť navyše)
        if vek > PLATNOST_PRVEJ || s.prva.contains_key(&kluc) || holy_kod_4xx(&dovod) {
            continue;
        }
        let skupina = kluc.split(' ').next().unwrap_or("").to_string();
        riadky.push(format!(
            "plagáty: {skupina} – zmenšené zo servera nejdú (z karty: {dovod}, pred {} h) – len originály",
            vek.as_secs() / 3600
        ));
        s.prva.insert(kluc, PrvaAdresa { zlyhani: 0, preskocit: true, od: Some(od), dovod });
    }
    riadky
}

/// H72: dôvod spred H72 – len „HTTP 4xx“ (okrem 404) bez opisu problému.
fn holy_kod_4xx(dovod: &str) -> bool {
    dovod
        .strip_prefix("HTTP 4")
        .is_some_and(|k| k.len() == 2 && k.bytes().all(|b| b.is_ascii_digit()) && k != "04")
}

/// H60: text súboru stavu.
fn text_stavu(k: &StavKarty, prva: &HashMap<String, PrvaAdresa>) -> String {
    let mut t = format!("{HLAVICKA_STAVU}\n");
    if let Some(u) = k.udrzba {
        t += &format!("udrzba {}\n", sekundy(u));
    }
    if !k.sirky.is_empty() {
        let w: Vec<String> = k.sirky.iter().map(|w| w.to_string()).collect();
        t += &format!("sirky {}\n", w.join(" "));
    }
    if !k.boxy_log.is_empty() {
        let b: Vec<String> = k.boxy_log.iter().map(|(w, h)| format!("{w}x{h}")).collect();
        t += &format!("loga {}\n", b.join(" "));
    }
    if k.vek_zasahov.iter().any(|&n| n > 0) {
        let n: Vec<String> = k.vek_zasahov.iter().map(|n| n.to_string()).collect();
        t += &format!("zasahy {}\n", n.join(" "));
    }
    if k.znova_stiahnute > 0 {
        t += &format!("znova {}\n", k.znova_stiahnute);
    }
    // H65: úvod skupín (mená súborov – odtlačky)
    for (skupina, (kedy, mena)) in &k.uvod {
        t += &format!("uvod {skupina} {} {}\n", sekundy(*kedy), mena.join(" "));
    }
    // H72: logá, ktoré server nemá (odtlačok adresy, kedy)
    let mut n: Vec<(&u64, &SystemTime)> = k.neexistuju.iter().collect();
    n.sort();
    for (h, kedy) in n {
        t += &format!("neexistuje {h:016x} {}\n", sekundy(*kedy));
    }
    let mut p: Vec<(&String, &PrvaAdresa)> =
        prva.iter().filter(|(_, p)| p.preskocit && p.od.is_some()).collect();
    p.sort_by(|a, b| a.0.cmp(b.0));
    for (kluc, x) in p {
        let dovod: String = x.dovod.chars().filter(|c| !c.is_control()).collect();
        t += &format!("prva {kluc} {} {dovod}\n", x.od.map_or(0, sekundy));
    }
    t
}

/// H60: zapíše `STAV.TXT`, ak sa stav zmenil (karta je pripojená).
fn zapis_stav_ak_treba(v: &Vnutro, priecinok: &Path) {
    let text = {
        let mut s = v.stav();
        if !std::mem::take(&mut s.karta.stav_zmeneny) {
            return;
        }
        text_stavu(&s.karta, &s.prva)
    };
    if fs::write(priecinok.join(SUBOR_STAVU), text).is_err() {
        v.stav().karta.stav_zmeneny = true;
    }
}

#[cfg(test)]
mod skusky {
    mod h489;
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Skúšobný obrázok PNG `w × h` (prechod) – bajty.
    fn png(w: usize, h: usize) -> Vec<u8> {
        let v: Vec<u8> =
            (0..w * h).flat_map(|i| [((i % w) * 255 / w) as u8, ((i / w) * 255 / h) as u8, 90]).collect();
        let o = Obraz::novy(w, h, Model::Rgb, false, Vzorky::U8(v)).unwrap();
        orchidea_formaty::png::zapis(&o, &Default::default()).unwrap()
    }

    fn jpeg(w: usize, h: usize, pruhy: bool) -> Vec<u8> {
        let v: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                let b = if pruhy && (i % w / 7).is_multiple_of(2) { 40 } else { 200 };
                [((i % w) * 255 / w) as u8, ((i / w) * 255 / h) as u8, b]
            })
            .collect();
        let o = Obraz::novy(w, h, Model::Rgb, false, Vzorky::U8(v)).unwrap();
        orchidea_formaty::jpeg::zapis(&o, &Default::default()).unwrap()
    }

    /// Server v pamäti: adresa → obrázok, oneskorenie, počítadlo žiadostí a najviac súbežných.
    #[derive(Default)]
    struct Server {
        obrazky: Mutex<HashMap<String, Vec<u8>>>,
        oneskorenie: Duration,
        ziadosti: Mutex<Vec<String>>,
        naraz: AtomicUsize,
        najviac_naraz: AtomicUsize,
        /// H60: stav chýbajúcej adresy (0 = 404) a `Retry-After`
        stav_chyby: std::sync::atomic::AtomicU16,
        retry_after: Option<Duration>,
        /// H64: falošné API TMDB – titul → (pôvodný jazyk, plagáty (jazyk, cesta, hodnotenie)); žiadosti; stav, ktorým
        /// API odpovie na všetko (0 = normálne)
        api: Mutex<HashMap<(bool, u64), ApiTitul>>,
        api_ziadosti: Mutex<Vec<String>>,
        api_stav: std::sync::atomic::AtomicU16,
    }

    /// H64: titul falošného API – pôvodný jazyk a plagáty (jazyk, cesta, hodnotenie).
    type ApiTitul = (Option<&'static str>, Vec<(Option<&'static str>, &'static str, f64)>);

    /// Sťahovač zo servera v pamäti; H58: časti času (server = oneskorenie, stav 200 alebo 404).
    struct StahovacServera(Arc<Server>, CasySiete);

    impl StahovacServera {
        fn novy(s: Arc<Server>) -> StahovacServera {
            StahovacServera(s, CasySiete::default())
        }
    }

    impl Stahovac for StahovacServera {
        fn stiahni(
            &mut self,
            a: &str,
            _: usize,
            povolena: Option<fn(&str) -> bool>,
        ) -> Result<Vec<u8>, &'static str> {
            let s = &self.0;
            if povolena.is_some_and(|f| !f(a)) {
                return Err("adresa");
            }
            let n = s.naraz.fetch_add(1, Ordering::SeqCst) + 1;
            s.najviac_naraz.fetch_max(n, Ordering::SeqCst);
            s.ziadosti.lock().unwrap().push(a.to_string());
            std::thread::sleep(s.oneskorenie);
            s.naraz.fetch_sub(1, Ordering::SeqCst);
            let r = s.obrazky.lock().unwrap().get(a).cloned().ok_or("HTTP");
            let chyba = match s.stav_chyby.load(Ordering::SeqCst) {
                0 => 404,
                x => x,
            };
            self.1 = CasySiete {
                server: s.oneskorenie,
                bajtov: r.as_ref().map_or(0, Vec::len),
                stav: if r.is_ok() { 200 } else { chyba },
                opakovat_po: if r.is_ok() { None } else { s.retry_after },
                ..Default::default()
            };
            r
        }

        fn casy(&mut self) -> CasySiete {
            std::mem::take(&mut self.1)
        }

        /// H64: falošné API TMDB – kľúč v3 v `api_key` alebo token v4 v `Authorization`, inak 401; plagáty len
        /// v jazykoch `include_image_language` (ako TMDB); detail s `original_language`.
        fn ziadaj_api(&mut self, a: &str, polia: &[(&str, &str)], _: usize) -> Result<Vec<u8>, &'static str> {
            let s = &self.0;
            s.api_ziadosti.lock().unwrap().push(a.to_string());
            let (cesta, dotaz) = a.split_once('?').expect("dotaz");
            let casti: Vec<&str> =
                cesta.strip_prefix("https://api.themoviedb.org/3/").expect("API").split('/').collect();
            let (serial, id, detail) = (casti[0] == "tv", casti[1].parse::<u64>().unwrap(), casti.len() == 2);
            let jazyky: Vec<&str> = dotaz
                .split('&')
                .find_map(|p| p.strip_prefix("include_image_language="))
                .expect("jazyky")
                .split(',')
                .collect();
            let kluc_ok = dotaz.split('&').any(|p| p == format!("api_key={KLUC_V3}"))
                || polia
                    .iter()
                    .any(|(k, v)| *k == "Authorization" && v.strip_prefix("Bearer ") == Some(TOKEN_V4));
            let vynutene = s.api_stav.load(Ordering::SeqCst);
            let titul = s.api.lock().unwrap().get(&(serial, id)).cloned();
            let (stav, telo) = match (vynutene, kluc_ok, titul) {
                (x, _, _) if x != 0 => (x, String::new()),
                (_, false, _) => (401, r#"{"status_code":7}"#.to_string()),
                (_, _, None) => (404, r#"{"status_code":34}"#.to_string()),
                (_, _, Some((original, plagaty))) => {
                    let p: Vec<String> = plagaty
                        .iter()
                        .filter(|(j, _, _)| jazyky.contains(&j.unwrap_or("null")))
                        .map(|(j, c, h)| {
                            format!(
                                r#"{{"aspect_ratio":0.667,"height":1500,"iso_639_1":{},"file_path":"{c}","vote_average":{h},"vote_count":3,"width":1000}}"#,
                                j.map_or("null".to_string(), |j| format!("\"{j}\""))
                            )
                        })
                        .collect();
                    let posters = format!(r#"{{"backdrops":[],"posters":[{}]}}"#, p.join(","));
                    let telo = if detail {
                        format!(
                            r#"{{"id":{id},"original_language":"{}","title":"X","images":{posters}}}"#,
                            original.unwrap_or("")
                        )
                    } else {
                        format!(r#"{{"id":{id},{}"#, &posters[1..])
                    };
                    (200, telo)
                }
            };
            self.1 = CasySiete {
                stav,
                opakovat_po: (stav == 429).then_some(Duration::ZERO),
                bajtov: telo.len(),
                ..Default::default()
            };
            if (200..300).contains(&stav) { Ok(telo.into_bytes()) } else { Err("HTTP") }
        }
    }

    fn server(n: usize, oneskorenie_ms: u64) -> Arc<Server> {
        let s = Server { oneskorenie: Duration::from_millis(oneskorenie_ms), ..Default::default() };
        let b = png(60, 90);
        for i in 0..n {
            s.obrazky.lock().unwrap().insert(format!("http://s/p{i}.png?sig=x{i}"), b.clone());
        }
        Arc::new(s)
    }

    fn sluzba(s: &Arc<Server>, vlakien: usize, karta: Option<&Path>) -> Plagaty {
        let s2 = Arc::clone(s);
        Plagaty::s_limitmi(
            vlakien,
            Arc::new(move || Box::new(StahovacServera::novy(Arc::clone(&s2))) as Box<dyn Stahovac>),
            karta.map(karta_skusky),
            Box::new(|r| assert!(!r.contains("http"), "{r}")),
            limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG),
            Teplo::ziadne(),
        )
    }

    fn limity_skusky(karta: u64, karta_log: u64) -> LimityPamate {
        LimityPamate { ram: NAJVIAC_RAM, karta, ram_log: NAJVIAC_RAM_LOG, karta_log, volne_aspon: 0 }
    }

    /// H60: karta v skúške – obyčajný priečinok, hodiny stroja.
    fn karta_skusky(p: &Path) -> KartaPlagatov {
        KartaPlagatov {
            miesto: Box::new(crate::s3::Priecinok(p.to_path_buf())),
            datovy: false,
            stary: None,
            hodiny: || Some(SystemTime::now()),
            oddiel: miesto_oddielu,
            drzat: false,
        }
    }

    fn z(i: usize) -> Ziadost {
        Ziadost {
            kluc: format!("k{i}"),
            adresy: vec![format!("http://s/p{i}.png?sig=x{i}")],
            sirka: 30,
            povolena: None,
            titul: None,
        }
    }

    /// Doručenia do kanála.
    fn kanal() -> (Dorucenie, std::sync::mpsc::Receiver<(String, Plagat)>) {
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = Mutex::new(tx);
        (Arc::new(move |k: &str, p| tx.lock().unwrap().send((k.to_string(), p)).unwrap()), rx)
    }

    /// Čaká, kým server nedostal prvú žiadosť (vlákna s nízkou prioritou sa pri záťaži stroja rozbehnú neskoro –
    /// pevné čakanie robilo skúšky „rozbehnuté dobehne“ nestále).
    fn cakaj_na_prvu(s: &Server) {
        let od = Instant::now();
        while s.ziadosti.lock().unwrap().is_empty() {
            assert!(od.elapsed() < Duration::from_secs(30), "server nedostal žiadosť");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn prijmi(rx: &std::sync::mpsc::Receiver<(String, Plagat)>, n: usize) -> Vec<String> {
        // lehota len zhora – pri plnej záťaži stroja (súbežné preklady) 5 s nestačilo, skúška bola nestála
        (0..n).map(|_| rx.recv_timeout(Duration::from_secs(30)).expect("plagát").0).collect()
    }

    /// **H511, H512:** plagát zo servera doma – internet sa nepýta, súbor ide na kartu a nabudúce je z karty; čo doma
    /// nie je, ide zo siete ako doteraz. Plagát titulu Kinovne sa nájde podľa id položky.
    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá dočasný priečinok")]
    fn h511_zo_servera_doma_pred_internetom() {
        let dir = priecinok("h511");
        let s = server(3, 0);
        let kinovna = |id: &str| Ziadost {
            kluc: id.into(),
            adresy: vec![format!("http://s/api/v1/images/{id}/poster?w=30&sig=a")],
            ..z(0)
        };
        let jpg = jpeg(60, 90, false);
        let mut ma: HashMap<String, Vec<u8>> = HashMap::new();
        // z0 má doma v inej (väčšej) šírke, film1 z TMDB podľa id
        ma.insert(
            odtlacok_druhu(&kluc_pamate(&z(0).obraz(Druh::Plagat), Druh::Plagat, 40), Druh::Plagat),
            jpg.clone(),
        );
        ma.insert(pd::meno_titulu("film1"), jpg);
        let otazok = Arc::new(AtomicU64::new(0));
        let doma = |ma: HashMap<String, Vec<u8>>, otazok: Arc<AtomicU64>| {
            crate::plagaty_doma::Doma::s_otazkou(Box::new(move |b, _| {
                otazok.fetch_add(1, Ordering::SeqCst);
                let Ok(pd::Ziadost::Daj(m)) = pd::Ziadost::z_bajtov(b) else { panic!("len daj") };
                let o = m.iter().find_map(|m| Some((m.clone(), ma.get(m)?.clone())));
                Ok(o.map_or(pd::Odpoved::Nic, pd::Odpoved::Mam).do_bajtov())
            }))
        };
        let pl = sluzba(&s, 1, Some(&dir)).s_domovom(doma(ma, Arc::clone(&otazok)));
        pl.v.stav().karta.sirky.insert(40);
        let (d, rx) = kanal();
        pl.nastav("a", d, vec![z(0), z(1), kinovna("film1")]);
        let mut k = prijmi(&rx, 3);
        k.sort();
        assert_eq!(k, ["film1", "k0", "k1"]);
        assert_eq!(
            *s.ziadosti.lock().unwrap(),
            ["http://s/p1.png?sig=x1"],
            "z internetu len to, čo doma nie je"
        );
        assert_eq!(otazok.load(Ordering::SeqCst), 3);
        let od = Instant::now();
        while citaj_index(&dir, false).len() < 3 {
            assert!(od.elapsed() < Duration::from_secs(30), "na kartu");
            std::thread::sleep(Duration::from_millis(5));
        }
        pl.skonci();
        // ďalší beh: všetko z karty – ani server doma sa nepýta
        let pl = sluzba(&s, 1, Some(&dir)).s_domovom(doma(HashMap::new(), Arc::clone(&otazok)));
        let (d, rx) = kanal();
        pl.nastav("a", d, vec![kinovna("film1"), z(1)]);
        prijmi(&rx, 2);
        assert_eq!((s.ziadosti.lock().unwrap().len(), otazok.load(Ordering::SeqCst)), (1, 3));
        pl.skonci();
        // pozadie ani veľký plagát sa za plagát titulu nepovažuje
        let pozadie = Ziadost { adresy: vec!["http://s/api/v1/images/film1/backdrop?w=30".into()], ..z(0) };
        assert_eq!(meno_titulu_doma(&pozadie, Druh::Plagat), None);
        assert_eq!(meno_titulu_doma(&Ziadost { sirka: 500, ..kinovna("film1") }, Druh::Plagat), None);
        let _ = fs::remove_dir_all(&dir);
    }

    /// H56: riadok dávky so sadami TLS nových spojení a cestou AES – len počty.
    #[test]
    fn riadok_davky_so_sadami_tls() {
        let s = Statistika { siet: 2, spojenia_nove: 2, tls_chacha: 1, tls_aes: 1, ..Default::default() };
        let r = s.riadok().unwrap();
        assert!(r.contains("; spojenia nové 2, znova 0; TLS chacha 1, aes 1 (AES "), "{r}");
        assert!(r.ends_with("hw)") || r.ends_with("soft)"), "{r}");
        let bez = Statistika { siet: 1, ..Default::default() }.riadok().unwrap();
        assert!(!bez.contains("TLS"), "{bez}");
        // H56 × H58: spojenia; TLS; predčítané; rozpis – v tomto poradí
        let mut s = Statistika { siet: 1, spojenia_nove: 1, tls_aes: 1, predcitane: 2, ..Default::default() };
        s.rozpis.fronta.pridaj(Duration::from_millis(3));
        let r = s.riadok().unwrap();
        let (a, b) =
            (r.find("; TLS chacha 0, aes 1 (AES ").unwrap(), r.find("; predčítané 2; rozpis ms").unwrap());
        assert!(r.find("; spojenia nové 1").unwrap() < a && a < b, "{r}");
        assert!(r.ends_with("rozpis ms (priemer/najdlhšie): fronta 3/3"), "{r}");
    }

    #[test]
    fn kluc_bez_podpisu_a_odtlacok() {
        assert_eq!(kluc_adresy("http://s/api/i/1?uid=u&sig=s&w=240"), "http://s/api/i/1");
        assert_eq!(kluc_adresy("http://s/i/1?tag=3&sig=s"), "http://s/i/1?tag=3");
        assert_eq!(kluc_adresy("http://s/a.jpg"), "http://s/a.jpg");
        let m = odtlacok("http://s/a.jpg#240");
        assert_eq!(m.len(), 28);
        assert!(m[..24].chars().all(|c| c.is_ascii_hexdigit()), "{m}");
        assert_ne!(m, odtlacok("http://s/a.jpg#200"));
        let d = format!("{:?}", z(1));
        assert!(!d.contains("http"), "{d}");
    }

    #[test]
    fn zmensenie_plosne_zachova_farbu_a_pomer() {
        let p = Plagat { body: vec![0x80_40_C0; 100 * 150], w: 100, h: 150 };
        let q = zmensi_plosne(&p, 37);
        assert_eq!((q.w, q.h), (37, 56));
        assert!(q.body.iter().all(|&b| b == 0x80_40_C0), "{:06x}", q.body[0]);
        // nezväčšuje
        assert_eq!(zmensi_plosne(&p, 300).w, 100);
        // šachovnica čierna/biela → priemer v lineárnom svetle ≈ sRGB 188 (nie 128)
        let s = Plagat {
            body: (0..64 * 64).map(|i| if (i % 64 + i / 64) % 2 == 0 { 0 } else { 0xFF_FF_FF }).collect(),
            w: 64,
            h: 64,
        };
        let q = zmensi_plosne(&s, 8);
        let g = q.body[27] & 0xFF;
        assert!((186..=190).contains(&g), "{g}");
    }

    #[test]
    fn dekodovanie_na_velkost_karty() {
        // JPEG 960 × 1440 → 240: zmenšenie v DCT 1/4 (240 × 360) a bez ďalšieho zmenšenia
        let p = dekoduj(&jpeg(960, 1440, true), 240).unwrap();
        assert_eq!((p.w, p.h), (240, 360));
        // JPEG 1000 × 1500 → 240: DCT 1/4 (250 × 375) a plošné zmenšenie
        let p = dekoduj(&jpeg(1000, 1500, true), 240).unwrap();
        assert_eq!((p.w, p.h), (240, 360));
        let p = dekoduj(&jpeg(1000, 1500, false), 240).unwrap();
        // farba ostane (porovnanie s Lanczosom `plagat_z_bajtov` na prechode)
        let l = orchidea_tv::s3::plagat_z_bajtov(&jpeg(1000, 1500, false), 240).unwrap();
        let rozdiel: u64 = p
            .body
            .iter()
            .zip(&l.body)
            .map(|(a, b)| {
                (0..3)
                    .map(|i| ((a >> (8 * i) & 0xFF) as i64 - (b >> (8 * i) & 0xFF) as i64).unsigned_abs())
                    .sum::<u64>()
            })
            .sum::<u64>()
            / (p.body.len() as u64 * 3);
        assert!(rozdiel < 12, "priemerný rozdiel {rozdiel}");
        // malý sa nezväčšuje, PNG a WebP
        let p = dekoduj(&png(120, 180), 240).unwrap();
        assert_eq!((p.w, p.h), (120, 180));
        let w = dekoduj(include_bytes!("../../../formaty/tests/data/bezstratovy_velky.webp"), 80).unwrap();
        assert_eq!((w.w, w.h), (80, 60));
        assert!(dekoduj(b"nie obrazok", 100).is_none());
    }

    #[test]
    fn subezne_a_raz_kazdy() {
        let s = server(12, 60);
        let pl = sluzba(&s, 4, None);
        let (d, rx) = kanal();
        let od = Instant::now();
        pl.nastav("a", d.clone(), (0..12).map(z).collect());
        let mut k = prijmi(&rx, 12);
        let cas = od.elapsed();
        k.sort();
        assert_eq!(k.len(), 12);
        // 12 × 60 ms po jednom = 720 ms; po štyroch ≈ 180 ms
        assert!(cas < Duration::from_millis(500), "{cas:?}");
        assert!((3..=4).contains(&s.najviac_naraz.load(Ordering::SeqCst)));
        // druhýkrát z RAM – bez servera, hneď (v tomto vlákne)
        pl.nastav("a", d, (0..12).map(z).collect());
        assert_eq!(prijmi(&rx, 12).len(), 12);
        assert_eq!(s.ziadosti.lock().unwrap().len(), 12);
        pl.skonci();
    }

    #[test]
    fn priorita_a_zrusenie() {
        let s = server(40, 30);
        let pl = sluzba(&s, 1, None);
        let (d, rx) = kanal();
        // obrazovka: karty 0–19; posun – teraz chýbajú 20–29 (viditeľné) a 0–19 už nie sú potrebné
        pl.nastav("a", d.clone(), (0..20).map(z).collect());
        cakaj_na_prvu(&s);
        pl.nastav("a", d.clone(), (20..30).map(z).collect());
        let k = prijmi(&rx, 11);
        // prvý (k0) už bežal – dobehne; potom nový zoznam v poradí obrazovky
        assert_eq!(k[0], "k0");
        assert_eq!(k[1..], (20..30).map(|i| format!("k{i}")).collect::<Vec<_>>()[..]);
        std::thread::sleep(Duration::from_millis(100));
        assert!(rx.try_recv().is_err(), "zrušené sa nesťahujú");
        assert_eq!(s.ziadosti.lock().unwrap().len(), 11);
        // iná skupina nezruší prvú, ide pred ňu
        pl.nastav("a", d.clone(), (30..34).map(z).collect());
        pl.nastav("b", d.clone(), vec![z(35)]);
        let k = prijmi(&rx, 5);
        assert!(k.iter().position(|x| x == "k35") < k.iter().position(|x| x == "k33"), "{k:?}");
        // prázdny zoznam = zrušiť čakajúce (relácia sa zavrela)
        pl.nastav("a", d.clone(), (40..50).map(z).collect());
        pl.nastav("a", d, Vec::new());
        assert_eq!(pl.vo_fronte(), 0);
        pl.skonci();
    }

    #[test]
    fn chyba_sa_neopakuje_a_druha_adresa() {
        let s = server(2, 0);
        let pl = sluzba(&s, 2, None);
        let (d, rx) = kanal();
        let mut zla = z(9);
        pl.nastav("a", d.clone(), vec![zla.clone()]);
        std::thread::sleep(Duration::from_millis(100));
        pl.nastav("a", d.clone(), vec![zla.clone()]);
        std::thread::sleep(Duration::from_millis(100));
        assert!(rx.try_recv().is_err());
        assert_eq!(s.ziadosti.lock().unwrap().len(), 1, "zlyhaný sa neskúša znova");
        // zmenšená adresa nejde → originál
        zla.kluc = "k1".into();
        zla.adresy = vec!["http://s/p1.png?sig=x1&w=40".into(), "http://s/p1.png?sig=x1".into()];
        zla.sirka = 20;
        pl.nastav("a", d.clone(), vec![zla]);
        assert_eq!(prijmi(&rx, 1), ["k1"]);
        // nepovolená adresa (doplnky: miestna sieť) sa nestiahne
        let n = s.ziadosti.lock().unwrap().len();
        let z0 = Ziadost { povolena: Some(|a: &str| !a.contains("/p0")), ..z(0) };
        pl.nastav("a", d, vec![z0]);
        std::thread::sleep(Duration::from_millis(100));
        assert!(rx.try_recv().is_err());
        assert_eq!(s.ziadosti.lock().unwrap().len(), n);
        pl.skonci();
    }

    #[test]
    fn lru_v_pamati() {
        let mut m = PamatRam::default();
        let p = |n| Plagat { body: vec![0; n], w: n, h: 1 };
        m.vloz("a".into(), p(100), 1000);
        m.vloz("b".into(), p(100), 1000);
        assert!(m.daj("a").is_some());
        m.vloz("c".into(), p(100), 1000);
        // 3 × 400 B > 1000 → preč najdávnejšie použitý (b)
        assert!(m.daj("b").is_none());
        assert!(m.daj("a").is_some() && m.daj("c").is_some());
        assert_eq!(m.bajtov, 800);
    }

    #[test]
    fn pamat_na_karte() {
        let dir = std::env::temp_dir().join(format!("orchidea-plagaty-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let s = server(30, 0);
        {
            let pl = sluzba(&s, 2, Some(&dir));
            let (d, rx) = kanal();
            pl.nastav("a", d, (0..20).map(z).collect());
            prijmi(&rx, 20);
            // zápis až po prázdnej fronte
            let od = Instant::now();
            while citaj_index(&dir, false).len() < 20 && od.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(10));
            }
            pl.skonci();
        }
        let mena = citaj_index(&dir, false);
        assert_eq!(mena.len(), 20);
        // mená bez adresy
        assert!(mena.keys().all(|m| !m.contains("p1") && m.ends_with(".jpg")));
        // nový beh (prázdna RAM): z karty, bez servera
        let pred = s.ziadosti.lock().unwrap().len();
        let pl = sluzba(&s, 2, Some(&dir));
        let (d, rx) = kanal();
        pl.nastav("a", d, (0..20).map(z).collect());
        let k = prijmi(&rx, 20);
        assert_eq!(k.len(), 20);
        assert_eq!(s.ziadosti.lock().unwrap().len(), pred, "z karty, nie zo siete");
        pl.skonci();
        // limit karty: najstaršie preč
        let pl = Plagaty::s_limitmi(
            1,
            {
                let s2 = Arc::clone(&s);
                Arc::new(move || Box::new(StahovacServera::novy(Arc::clone(&s2))) as Box<dyn Stahovac>)
            },
            Some(karta_skusky(&dir)),
            Box::new(|_| {}),
            limity_skusky(mena.values().map(|(n, _)| n).sum::<u64>() + 1000, NAJVIAC_KARTA_LOG),
            Teplo::ziadne(),
        );
        let (d, rx) = kanal();
        pl.nastav("a", d, (20..30).map(z).collect());
        prijmi(&rx, 10);
        let od = Instant::now();
        while od.elapsed() < Duration::from_secs(5) && [20, 30].contains(&citaj_index(&dir, false).len()) {
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_millis(50));
        let ix = citaj_index(&dir, false);
        assert!(ix.len() < 30, "{}", ix.len());
        let n: u64 = ix.values().map(|(n, _)| n).sum();
        assert!(n <= pl.v.limity.karta, "{n}");
        // najstaršie (prvý beh) preč, nové ostali
        assert!((20..30).all(|i| ix.contains_key(&odtlacok(&z(i).pamat()))));
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
    }

    /// H45: skúšobné logo PNG s alfou `w × h`: priehľadné pozadie, nepriehľadný biely obdĺžnik v strede (polovica
    /// šírky a výšky) a polopriehľadný (α 128) červený pás dole.
    pub(crate) fn logo_png(w: usize, h: usize) -> Vec<u8> {
        let v: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                let (x, y) = (i % w, i / w);
                if y >= h * 7 / 8 {
                    [255, 0, 0, 128]
                } else if (w / 4..w * 3 / 4).contains(&x) && (h / 4..h * 3 / 4).contains(&y) {
                    [255, 255, 255, 255]
                } else {
                    [0, 0, 0, 0]
                }
            })
            .collect();
        let o = Obraz::novy(w, h, Model::Rgb, true, Vzorky::U8(v)).unwrap();
        orchidea_formaty::png::zapis(&o, &Default::default()).unwrap()
    }

    /// Priehľadnosť (0 = nepriehľadný) a farba bodu loga.
    fn bod(p: &Plagat, x: usize, y: usize) -> (u32, u32) {
        let b = p.body[y * p.w + x];
        (b >> 24, b & 0xFF_FF_FF)
    }

    #[test]
    fn logo_s_alfou_zmensenie_zachova_priehladnost() {
        // 400 × 200 → obdĺžnik riadka 100 × 56: pomer strán ostane (100 × 50), bez orezania
        let p = dekoduj_logo(&logo_png(400, 200), 100, 56).unwrap();
        assert_eq!((p.w, p.h), (100, 50));
        // roh priehľadný, stred nepriehľadný biely, pás dole polopriehľadný (farba zložená na čiernu v lineárnom
        // svetle: 50 % červenej ≈ sRGB 188)
        assert_eq!(bod(&p, 2, 2).0, 255);
        assert_eq!(bod(&p, 50, 25), (0, 0xFF_FF_FF));
        let (t, f) = bod(&p, 50, 48);
        assert!((126..=128).contains(&t), "{t}");
        assert!((186..=190).contains(&(f >> 16)) && f & 0xFFFF == 0, "{f:06x}");
        // hrana bieleho obdĺžnika (polovica bodu pokrytá): polopriehľadná, ale stále biela – nie stmavená ani
        // zafarbená priehľadným okolím (premultiplikovaná alfa)
        let q = dekoduj_logo(&logo_png(402, 200), 201, 100).unwrap();
        assert_eq!((q.w, q.h), (201, 100));
        let (t, f) = bod(&q, 150, 40);
        assert!((100..=155).contains(&t), "hrana {t}");
        let na_bielej = orchidea_tv::s3::na_podklad(
            &Plagat { body: vec![q.body[40 * 201 + 150]], w: 1, h: 1 },
            0xFF_FF_FF,
        )
        .body[0];
        assert_eq!(na_bielej & 0xFF, 0xFF, "{f:06x} → {na_bielej:06x}");
        // vysoké logo sa zmestí na výšku, malé sa nezväčšuje
        assert_eq!(dekoduj_logo(&logo_png(100, 400), 100, 56).map(|p| (p.w, p.h)), Some((14, 56)));
        assert_eq!(dekoduj_logo(&logo_png(40, 20), 100, 56).map(|p| (p.w, p.h)), Some((40, 20)));
        // JPEG bez alfy: nepriehľadné; zmenšené už v DCT
        let j = dekoduj_logo(&jpeg(800, 450, false), 100, 56).unwrap();
        assert_eq!((j.w, j.h), (100, 56));
        assert!(!orchidea_tv::s3::ma_priehladnost(&j));
        // na kartu PNG s alfou a späť – rovnaký rozmer, priehľadnosť aj farba (± zaokrúhlenie)
        let b = logo_na_png(&p).unwrap();
        assert_eq!(orchidea_formaty::rozpoznaj(&b), Some(orchidea_formaty::Format::Png));
        let r = dekoduj_logo(&b, 100, 56).unwrap();
        assert_eq!((r.w, r.h), (p.w, p.h));
        for (a, c) in p.body.iter().zip(&r.body) {
            for s in [24, 16, 8, 0] {
                let (x, y) = ((a >> s) & 0xFF, (c >> s) & 0xFF);
                assert!(x.abs_diff(y) <= 2, "{a:08x} ≠ {c:08x}");
            }
        }
        // nepriehľadné logo na kartu bez alfy
        let b = logo_na_png(&j).unwrap();
        assert!(!orchidea_tv::s3::ma_priehladnost(&dekoduj_logo(&b, 100, 56).unwrap()));
    }

    /// Server log (PNG s alfou) na `http://s/l{i}.png`.
    fn server_log(n: usize, oneskorenie_ms: u64) -> Arc<Server> {
        let s = Server { oneskorenie: Duration::from_millis(oneskorenie_ms), ..Default::default() };
        let b = logo_png(160, 90);
        for i in 0..n {
            s.obrazky.lock().unwrap().insert(format!("http://s/l{i}.png"), b.clone());
        }
        Arc::new(s)
    }

    fn zl(i: usize) -> Ziadost {
        Ziadost {
            kluc: format!("l{i}"),
            adresy: vec![format!("http://s/l{i}.png")],
            sirka: 64,
            povolena: None,
            titul: None,
        }
    }

    const LOGO: Druh = Druh::Logo { vyska: 36 };

    #[test]
    fn fronta_log_s_prioritou_a_pamat() {
        let s = server_log(40, 20);
        let pl = sluzba(&s, 1, None);
        let (d, rx) = kanal();
        // zoznam staníc: viditeľné 0–11; rýchly posun – teraz viditeľné 20–31, 0–11 už netreba
        pl.nastav_druh("loga", d.clone(), LOGO, (0..12).map(zl).collect());
        cakaj_na_prvu(&s);
        pl.nastav_druh("loga", d.clone(), LOGO, (20..32).map(zl).collect());
        let k = prijmi(&rx, 13);
        assert_eq!(k[0], "l0", "rozbehnuté dobehne");
        assert_eq!(k[1..], (20..32).map(|i| format!("l{i}")).collect::<Vec<_>>()[..]);
        std::thread::sleep(Duration::from_millis(60));
        assert!(rx.try_recv().is_err(), "zrušené logá sa nesťahujú");
        assert_eq!(s.ziadosti.lock().unwrap().len(), 13);
        // logo v obdĺžniku 64 × 36 s alfou
        pl.nastav_druh("loga", d.clone(), LOGO, vec![zl(20)]);
        let (_, p) = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!((p.w, p.h), (64, 36));
        assert!(orchidea_tv::s3::ma_priehladnost(&p));
        // to isté logo ako plagát je iný kľúč pamäte (iná veľkosť aj alfa)
        assert_ne!(zl(1).pamat_druhu(LOGO), zl(1).pamat_druhu(Druh::Plagat));
        assert_ne!(zl(1).pamat_druhu(LOGO), zl(1).pamat_druhu(Druh::Logo { vyska: 37 }));
        // logá vo vlastnej pamäti RAM: plagáty ich nevytlačia
        {
            let st = pl.v.stav();
            assert_eq!(st.ram_log.mapa.len(), 13);
            assert_eq!(st.ram.mapa.len(), 0);
        }
        pl.skonci();
        let s = server(4, 0);
        let pl = Plagaty::s_limitmi(
            1,
            {
                let s2 = Arc::clone(&s);
                Arc::new(move || Box::new(StahovacServera::novy(Arc::clone(&s2))) as Box<dyn Stahovac>)
            },
            None,
            Box::new(|_| {}),
            LimityPamate { ram: 30 * 45 * 4, ..limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG) },
            Teplo::ziadne(),
        );
        let sl = server_log(2, 0);
        s.obrazky.lock().unwrap().extend(sl.obrazky.lock().unwrap().clone());
        let (d, rx) = kanal();
        pl.nastav_druh("loga", d.clone(), LOGO, vec![zl(0), zl(1)]);
        prijmi(&rx, 2);
        pl.nastav("a", d.clone(), (0..4).map(z).collect());
        prijmi(&rx, 4);
        let n = s.ziadosti.lock().unwrap().len();
        pl.nastav_druh("loga", d, LOGO, vec![zl(0), zl(1)]);
        assert_eq!(prijmi(&rx, 2), ["l0", "l1"]);
        assert_eq!(s.ziadosti.lock().unwrap().len(), n, "logá z pamäte RAM, nie zo siete");
        assert_eq!(pl.v.stav().ram.mapa.len(), 1, "plagáty nad limit vytlačili len plagáty");
        pl.skonci();
    }

    #[test]
    fn loga_na_karte_png_a_vlastny_diel() {
        let dir = std::env::temp_dir().join(format!("orchidea-loga-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let s = server_log(10, 0);
        {
            let pl = sluzba(&s, 2, Some(&dir));
            let (d, rx) = kanal();
            pl.nastav_druh("loga", d, LOGO, (0..10).map(zl).collect());
            prijmi(&rx, 10);
            let od = Instant::now();
            while citaj_index(&dir, false).len() < 10 && od.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(10));
            }
            pl.skonci();
        }
        let ix = citaj_index(&dir, false);
        assert_eq!(ix.len(), 10);
        assert!(ix.keys().all(|m| je_logo_na_karte(m) && !m.contains("l1")), "{ix:?}");
        // nový beh: z karty, s alfou, bez servera
        let pred = s.ziadosti.lock().unwrap().len();
        let pl = sluzba(&s, 2, Some(&dir));
        let (d, rx) = kanal();
        pl.nastav_druh("loga", d, LOGO, (0..10).map(zl).collect());
        for _ in 0..10 {
            let (_, p) = rx.recv_timeout(Duration::from_secs(5)).unwrap();
            assert!(orchidea_tv::s3::ma_priehladnost(&p) && (p.w, p.h) == (64, 36));
        }
        assert_eq!(s.ziadosti.lock().unwrap().len(), pred, "z karty, nie zo siete");
        pl.skonci();
        // plagáty nad svoj limit mažú len plagáty – logá ostanú
        let sp = server(6, 0);
        let pl = Plagaty::s_limitmi(
            1,
            {
                let s2 = Arc::clone(&sp);
                Arc::new(move || Box::new(StahovacServera::novy(Arc::clone(&s2))) as Box<dyn Stahovac>)
            },
            Some(karta_skusky(&dir)),
            Box::new(|_| {}),
            limity_skusky(1, NAJVIAC_KARTA_LOG),
            Teplo::ziadne(),
        );
        let (d, rx) = kanal();
        pl.nastav("a", d, (0..6).map(z).collect());
        prijmi(&rx, 6);
        std::thread::sleep(Duration::from_millis(200));
        let ix = citaj_index(&dir, false);
        assert_eq!(ix.keys().filter(|m| je_logo_na_karte(m)).count(), 10, "{ix:?}");
        assert!(ix.keys().filter(|m| !je_logo_na_karte(m)).count() < 6);
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
    }

    /// Meranie (H42, ručne): `PLAGATY_MERANIE=<priečinok s obrázkami> cargo test … meranie_dekodovania -- --ignored
    /// --nocapture` – `plagat_z_bajtov` (Lanczos) proti [`dekoduj`] na kartu 240 bodov.
    #[test]
    #[ignore]
    fn meranie_dekodovania() {
        let Ok(d) = std::env::var("PLAGATY_MERANIE") else { return };
        let mut mena: Vec<_> = fs::read_dir(&d).unwrap().flatten().map(|e| e.path()).collect();
        mena.sort();
        for m in mena {
            let b = fs::read(&m).unwrap();
            let cas = |f: &dyn Fn() -> Option<Plagat>| {
                let od = Instant::now();
                for _ in 0..5 {
                    std::hint::black_box(f());
                }
                od.elapsed().as_secs_f64() * 1000.0 / 5.0
            };
            let stare = cas(&|| orchidea_tv::s3::plagat_z_bajtov(&b, 240));
            let nove = cas(&|| dekoduj(&b, 240));
            let j = cas(&|| {
                dekoduj(&b, 240).and_then(|p| na_jpeg(&p)).map(|_| Plagat { body: Vec::new(), w: 0, h: 0 })
            });
            println!(
                "{:12} {:4} kB → 240: plagat_z_bajtov {stare:6.1} ms, dekoduj {nove:6.1} ms (+ JPEG na kartu {:4.1} ms)",
                m.file_name().unwrap().to_string_lossy(),
                b.len() / 1024,
                j - nove
            );
        }
        // 24 plagátov (originál JPEG 1000 × 1500), server s oneskorením 50 ms: po jednom (doteraz) a služba
        let b = fs::read(Path::new(&d).join("p1000.jpg")).unwrap();
        let s = Arc::new(Server { oneskorenie: Duration::from_millis(50), ..Default::default() });
        for i in 0..24 {
            s.obrazky.lock().unwrap().insert(format!("http://s/p{i}.png?sig=x{i}"), b.clone());
        }
        let od = Instant::now();
        for i in 0..24 {
            let mut st = StahovacServera::novy(Arc::clone(&s));
            let data = st.stiahni(&format!("http://s/p{i}.png?sig=x{i}"), NAJVIAC_BAJTOV, None).unwrap();
            std::hint::black_box(orchidea_tv::s3::plagat_z_bajtov(&data, 240));
        }
        let stare = od.elapsed();
        let pl = sluzba(&s, VLAKIEN, None);
        let (dor, rx) = kanal();
        let od = Instant::now();
        pl.nastav("a", dor, (0..24).map(|i| Ziadost { sirka: 240, ..z(i) }).collect());
        prijmi(&rx, 24);
        println!(
            "24 plagátov JPEG 1000 × 1500, server 50 ms: po jednom {stare:?}, služba ({VLAKIEN} vlákna) {:?}",
            od.elapsed()
        );
        pl.skonci();
    }

    // ------------------------------------------------------------------------------------------------- H58

    /// Služba so zachytenými riadkami záznamu (bez adries) a teplom.
    fn sluzba_so_zaznamom(
        s: &Arc<Server>,
        vlakien: usize,
        teplo: Teplo,
    ) -> (Plagaty, Arc<Mutex<Vec<String>>>) {
        let riadky = Arc::new(Mutex::new(Vec::new()));
        let (s2, r2) = (Arc::clone(s), Arc::clone(&riadky));
        let pl = Plagaty::s_limitmi(
            vlakien,
            Arc::new(move || Box::new(StahovacServera::novy(Arc::clone(&s2))) as Box<dyn Stahovac>),
            None,
            Box::new(move |r| {
                assert!(!r.contains("http") && !r.contains("://"), "{r}");
                r2.lock().unwrap().push(r);
            }),
            limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG),
            teplo,
        );
        (pl, riadky)
    }

    /// Čaká, kým záznam nemá riadok s `text`.
    fn cakaj_riadok(riadky: &Mutex<Vec<String>>, text: &str) -> String {
        let od = Instant::now();
        loop {
            if let Some(r) = riadky.lock().unwrap().iter().find(|r| r.contains(text)) {
                return r.clone();
            }
            assert!(od.elapsed() < Duration::from_secs(30), "{text}: {:?}", riadky.lock().unwrap());
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Čaká, kým server nedostal `n` žiadostí a služba nemá prácu.
    fn cakaj_ziadosti(s: &Server, pl: &Plagaty, n: usize) {
        let od = Instant::now();
        loop {
            let hotovo = s.ziadosti.lock().unwrap().len() >= n && {
                let st = pl.v.stav();
                st.pracuje == 0 && st.fronta.is_empty() && st.predcitanie.is_empty()
            };
            if hotovo {
                return;
            }
            assert!(od.elapsed() < Duration::from_secs(30), "{:?}", s.ziadosti.lock().unwrap());
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn rozpis_casu_v_riadku_davky() {
        let s = Arc::new(Server { oneskorenie: Duration::from_millis(15), ..Default::default() });
        let b = jpeg(400, 600, false);
        for i in 0..6 {
            s.obrazky.lock().unwrap().insert(format!("http://s/p{i}.png?sig=x{i}"), b.clone());
        }
        let (pl, riadky) = sluzba_so_zaznamom(&s, 2, Teplo::ziadne());
        let (d, rx) = kanal();
        pl.nastav("a", d, (0..6).map(|i| Ziadost { sirka: 100, ..z(i) }).collect());
        prijmi(&rx, 6);
        let r = cakaj_riadok(&riadky, "plagáty: 6 ks");
        // len čísla: fronta, server (oneskorenie 15 ms), prenos s kB, dekódovanie, zmenšenie, doručenie
        assert!(r.contains("rozpis ms (priemer/najdlhšie): fronta "), "{r}");
        for cast in ["server 1", "prenos ", "dekódovanie ", "zmenšenie ", "doručenie "] {
            assert!(r.contains(cast), "{cast}: {r}");
        }
        let kb = b.len() / 1024;
        assert!(r.contains(&format!("({kb} kB)")), "{r}");
        // server v pamäti nemá DNS/TCP/TLS – nuly sa nevypisujú ako merania siete? (vypíšu sa 0/0)
        assert!(r.contains("dns 0/0, tcp 0/0, tls 0/0"), "{r}");
        pl.skonci();
    }

    #[test]
    fn prva_adresa_skupiny_ktora_nejde_sa_preskoci() {
        // server nemá zmenšené (`&w=`) – 404; originály áno. Jedno vlákno: poradie je dané.
        let s = server(8, 2);
        let (pl, riadky) = sluzba_so_zaznamom(&s, 1, Teplo::ziadne());
        let (d, rx) = kanal();
        let ziadosti: Vec<Ziadost> = (0..8)
            .map(|i| Ziadost {
                adresy: vec![
                    format!("http://s/p{i}.png?sig=x{i}&w=40"),
                    format!("http://s/p{i}.png?sig=x{i}"),
                ],
                ..z(i)
            })
            .collect();
        pl.nastav("s3", d.clone(), ziadosti.clone());
        assert_eq!(prijmi(&rx, 8).len(), 8);
        // H60: 404 je jednoznačné – stačí raz (nie 3×)
        let zmensene = s.ziadosti.lock().unwrap().iter().filter(|a| a.contains("w=")).count();
        assert_eq!(zmensene, 1, "po prvom jednoznačnom zlyhaní už len originály");
        assert_eq!(s.ziadosti.lock().unwrap().len(), 8 + 1);
        let r = cakaj_riadok(&riadky, "ďalej len originály");
        assert!(r.contains("s3") && r.contains("(HTTP 404, jednoznačné)"), "{r}");
        let r = cakaj_riadok(&riadky, "plagáty: 8 ks");
        assert!(r.contains("zmenšené zo servera nejdú 1 (HTTP 404)"), "{r}");
        // H60: dočasná chyba (500) – až po PRAH_PRVEJ zlyhaniach po sebe
        let s5 = server(8, 2);
        s5.stav_chyby.store(500, Ordering::SeqCst);
        let (pl5, riadky5) = sluzba_so_zaznamom(&s5, 1, Teplo::ziadne());
        let (d5, rx5) = kanal();
        pl5.nastav("s3", d5, ziadosti);
        assert_eq!(prijmi(&rx5, 8).len(), 8);
        let zmensene = s5.ziadosti.lock().unwrap().iter().filter(|a| a.contains("w=")).count();
        assert_eq!(zmensene, PRAH_PRVEJ as usize, "dočasná chyba: po {PRAH_PRVEJ} zlyhaniach");
        let r = cakaj_riadok(&riadky5, "ďalej len originály");
        assert!(r.contains("(HTTP 500, 3× po sebe)"), "{r}");
        pl5.skonci();
        // iná skupina sa skúša od začiatku; prvá adresa, ktorá ide, nuluje počet
        let s2 = server(2, 0);
        s2.obrazky.lock().unwrap().insert("http://s/z.png?w=40".into(), png(40, 60));
        let (pl2, _) = sluzba_so_zaznamom(&s2, 1, Teplo::ziadne());
        let (d2, rx2) = kanal();
        let z0 =
            Ziadost { adresy: vec!["http://s/z.png?w=40".into(), "http://s/p0.png?sig=x0".into()], ..z(0) };
        pl2.nastav("iptv", d2, vec![z0]);
        assert_eq!(prijmi(&rx2, 1), ["k0"]);
        assert_eq!(s2.ziadosti.lock().unwrap().as_slice(), ["http://s/z.png?w=40"]);
        pl.skonci();
        pl2.skonci();
    }

    #[test]
    fn tmdb_v_najmensej_postacujucej_velkosti() {
        let t = |a: &str, w| tmdb_mensia(a, w);
        let o = "https://image.tmdb.org/t/p/original/abc.jpg";
        assert_eq!(t(o, 240).as_deref(), Some("https://image.tmdb.org/t/p/w342/abc.jpg"));
        assert_eq!(t(o, 480).as_deref(), Some("https://image.tmdb.org/t/p/w500/abc.jpg"), "4K – mierka 2");
        assert_eq!(t(o, 150).as_deref(), Some("https://image.tmdb.org/t/p/w154/abc.jpg"));
        let b = "https://image.tmdb.org/t/p/w600_and_h900_bestv2/abc.jpg";
        assert_eq!(t(b, 300).as_deref(), Some("https://image.tmdb.org/t/p/w342/abc.jpg"));
        // už dosť malá, väčšia ako w780, iný server, parametre – bez zmeny
        assert_eq!(t("https://image.tmdb.org/t/p/w342/abc.jpg", 240), None);
        assert_eq!(t("https://image.tmdb.org/t/p/w154/abc.jpg", 240), None, "nezväčšuje");
        assert_eq!(t(o, 900), None);
        assert_eq!(t("https://example.org/t/p/original/abc.jpg", 240), None);
        assert_eq!(t("https://image.tmdb.org/t/p/original/abc.jpg?x=1", 240), None);
        assert_eq!(t("https://image.tmdb.org/t/p/original/", 240), None);
        // služba: najprv menšia, pôvodná sa nestiahne; nejde menšia → pôvodná
        let s = server(0, 0);
        s.obrazky.lock().unwrap().insert("https://image.tmdb.org/t/p/w154/a.jpg".into(), png(154, 231));
        s.obrazky.lock().unwrap().insert(o.into(), png(300, 450));
        let pl = sluzba(&s, 1, None);
        let (d, rx) = kanal();
        let za = |k: &str, a: &str| Ziadost {
            kluc: k.into(),
            adresy: vec![a.into()],
            sirka: 120,
            povolena: None,
            titul: None,
        };
        pl.nastav("iptv", d.clone(), vec![za("a", "https://image.tmdb.org/t/p/original/a.jpg")]);
        let (k, p) = rx.recv_timeout(Duration::from_secs(30)).unwrap();
        assert_eq!((k.as_str(), p.w), ("a", 120));
        assert_eq!(s.ziadosti.lock().unwrap().as_slice(), ["https://image.tmdb.org/t/p/w154/a.jpg"]);
        pl.nastav("iptv", d, vec![za("b", o)]);
        assert_eq!(prijmi(&rx, 1), ["b"]);
        assert_eq!(s.ziadosti.lock().unwrap()[1..], ["https://image.tmdb.org/t/p/w154/abc.jpg", o]);
        pl.skonci();
    }

    #[test]
    fn predcitanie_az_po_viditelnych_a_len_do_pamate() {
        let s = server(30, 10);
        let pl = sluzba(&s, 1, None);
        let (d, rx) = kanal();
        pl.nastav("a", d.clone(), (0..5).map(z).collect());
        pl.predcitaj("a", Druh::Plagat, (10..20).map(z).collect());
        assert_eq!(prijmi(&rx, 5), (0..5).map(|i| format!("k{i}")).collect::<Vec<_>>());
        cakaj_ziadosti(&s, &pl, 15);
        let ziadosti = s.ziadosti.lock().unwrap().clone();
        let poradie: Vec<String> =
            (0..5).chain(10..20).map(|i| format!("http://s/p{i}.png?sig=x{i}")).collect();
        assert_eq!(ziadosti, poradie, "viditeľné najprv, potom predčítanie v poradí");
        assert!(rx.try_recv().is_err(), "predčítané sa nedoručujú");
        // obrazovka sa posunula: predčítané sú v pamäti – doručia sa hneď (v tomto vlákne), bez servera
        pl.nastav("a", d, vec![z(12), z(13)]);
        assert_eq!(
            (rx.try_recv().unwrap().0, rx.try_recv().unwrap().0),
            ("k12".to_string(), "k13".to_string())
        );
        assert_eq!(s.ziadosti.lock().unwrap().len(), 15);
        // už v pamäti, vo fronte alebo zlyhané sa nepredčítava
        pl.predcitaj("a", Druh::Plagat, (10..20).map(z).collect());
        assert_eq!(pl.v.stav().predcitanie.len(), 0);
        pl.skonci();
    }

    #[test]
    fn predcitanie_pri_pohybe_nezastane_a_zrusene_sa_nestiahne() {
        let s = server(40, 60);
        let pl = sluzba(&s, 1, None);
        let (d, rx) = kanal();
        pl.predcitaj("a", Druh::Plagat, (0..10).map(z).collect());
        cakaj_na_prvu(&s);
        // pohyb: viditeľný plagát ide pred predčítanie, predčítanie sa posunie o 5 (5–9 ostáva, 1–4 už netreba)
        pl.nastav("a", d, vec![z(30)]);
        pl.predcitaj("a", Druh::Plagat, (5..15).map(z).collect());
        assert_eq!(prijmi(&rx, 1), ["k30"]);
        cakaj_ziadosti(&s, &pl, 12);
        let ziadosti = s.ziadosti.lock().unwrap().clone();
        let a = |i: usize| format!("http://s/p{i}.png?sig=x{i}");
        // rozbehnutý 0 dobehol, potom viditeľný 30, potom 5–14 – každý raz; zrušené 1–4 nič nestiahli
        let mut cakane = vec![a(0), a(30)];
        cakane.extend((5..15).map(a));
        assert_eq!(ziadosti, cakane);
        // predčítanie inej skupiny nezruší prvú; prázdny zoznam skupiny = koniec
        pl.predcitaj("a", Druh::Plagat, (20..25).map(z).collect());
        pl.predcitaj("b", Druh::Plagat, Vec::new());
        pl.predcitaj("a", Druh::Plagat, Vec::new());
        let n = pl.v.stav().predcitanie.len();
        assert!(n <= 5);
        // najviac NAJVIAC_PREDCITANIA
        pl.skonci();
        let s = server(40, 0);
        let pl = sluzba(&s, 1, None);
        pl.skonci();
        pl.predcitaj("a", Druh::Plagat, (0..40).map(z).collect());
        assert_eq!(pl.v.stav().predcitanie.len(), NAJVIAC_PREDCITANIA);
    }

    /// H58 + **H72:** na cieli strážcu sťahovanie súbežne (čakanie na sieť), dekódovanie a kódovanie (CPU) po jednom;
    /// v teple bez predčítania.
    #[test]
    fn v_teple_jedno_vlakno_a_bez_predcitania() {
        let s = server(12, 40);
        let teplota = Arc::new(Mutex::new(56.0));
        let t2 = Arc::clone(&teplota);
        let teplo = Teplo { citaj: Box::new(move || Some(*t2.lock().unwrap())), ciel: 55.0 };
        let (pl, riadky) = sluzba_so_zaznamom(&s, 3, teplo);
        let (d, rx) = kanal();
        pl.nastav("a", d.clone(), (0..6).map(z).collect());
        pl.predcitaj("a", Druh::Plagat, (6..12).map(z).collect());
        prijmi(&rx, 6);
        cakaj_ziadosti(&s, &pl, 6);
        assert!(s.najviac_naraz.load(Ordering::SeqCst) >= 2, "v teple sťahovanie súbežne");
        assert_eq!(pl.v.cpu_najviac.load(Ordering::SeqCst), 1, "na cieli strážcu práca CPU po jednom");
        assert_eq!(s.ziadosti.lock().unwrap().len(), 6, "v teple sa nepredčítava");
        cakaj_riadok(&riadky, "plagáty: 6 ks");
        // vychladla (o viac ako PREDCITANIE_POD_CIELOM pod cieľ): opäť súbežne aj predčítanie
        *teplota.lock().unwrap() = 45.0;
        pl.v.stav().teplota = None;
        s.najviac_naraz.store(0, Ordering::SeqCst);
        pl.nastav("a", d, (6..9).map(z).collect());
        pl.predcitaj("a", Druh::Plagat, (9..12).map(z).collect());
        prijmi(&rx, 3);
        cakaj_ziadosti(&s, &pl, 12);
        assert!(s.najviac_naraz.load(Ordering::SeqCst) >= 2);
        pl.skonci();
        assert!((1..=VLAKIEN).contains(&pocet_vlakien()));
    }

    /// Miestny server HTTP/1.1 (127.0.0.1) s trvalými spojeniami: `cesta → (stav, telo)`; počíta spojenia.
    fn miestny_server(obsah: HashMap<String, (u16, Vec<u8>)>) -> (u16, Arc<AtomicUsize>) {
        use std::io::{BufRead, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let spojeni = Arc::new(AtomicUsize::new(0));
        let (sp, obsah) = (Arc::clone(&spojeni), Arc::new(obsah));
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                sp.fetch_add(1, Ordering::SeqCst);
                let obsah = Arc::clone(&obsah);
                std::thread::spawn(move || {
                    let mut r = io::BufReader::new(s.try_clone().unwrap());
                    let mut s = s;
                    loop {
                        let mut prvy = String::new();
                        if r.read_line(&mut prvy).unwrap_or(0) == 0 {
                            return;
                        }
                        loop {
                            let mut riadok = String::new();
                            if r.read_line(&mut riadok).unwrap_or(0) == 0 || riadok.trim_end().is_empty() {
                                break;
                            }
                        }
                        let cesta = prvy.split_whitespace().nth(1).unwrap_or("").to_string();
                        let (stav, telo) = obsah.get(&cesta).cloned().unwrap_or((404, b"nie".to_vec()));
                        let h = format!("HTTP/1.1 {stav} X\r\nContent-Length: {}\r\n\r\n", telo.len());
                        if s.write_all(h.as_bytes()).and_then(|_| s.write_all(&telo)).is_err() {
                            return;
                        }
                    }
                });
            }
        });
        (port, spojeni)
    }

    #[test]
    fn stahovac_siete_miestny_server_casy_a_stav() {
        let obr = jpeg(300, 450, false);
        let mut obsah = HashMap::new();
        for i in 0..5 {
            obsah.insert(format!("/p{i}.jpg?sig=s"), (200, obr.clone()));
        }
        let (port, spojeni) = miestny_server(obsah);
        let a = |c: &str| format!("http://127.0.0.1:{port}{c}");
        let mut st = StahovacSiete::default();
        let b = st.stiahni(&a("/p0.jpg?sig=s"), NAJVIAC_BAJTOV, None).unwrap();
        assert_eq!(b, obr);
        let c = st.casy();
        assert_eq!((c.stav, c.bajtov, c.dns), (200, obr.len(), Duration::ZERO), "adresa IP – bez prekladu");
        assert_eq!(c.tls, Duration::ZERO, "http – bez TLS");
        assert!(c.tcp > Duration::ZERO && c.server > Duration::ZERO, "{c:?}");
        assert_eq!(st.casy(), CasySiete::default(), "po prečítaní nuly");
        // to isté spojenie (bazén) – bez TCP; 404 → chyba s kódom
        assert_eq!(st.stiahni(&a("/p1.jpg?sig=s"), NAJVIAC_BAJTOV, None).unwrap().len(), obr.len());
        assert_eq!(st.casy().tcp, Duration::ZERO, "znovu použité spojenie");
        assert_eq!(st.spojenia(), (1, 1));
        assert_eq!(st.stiahni(&a("/p1.jpg?sig=s&w=40"), NAJVIAC_BAJTOV, None), Err("HTTP"));
        assert_eq!(st.casy().stav, 404);
        // celá služba so sieťou: zmenšené (404) → po PRAH_PRVEJ len originály; riadok s rozpisom a dôvodom
        let riadky = Arc::new(Mutex::new(Vec::new()));
        let r2 = Arc::clone(&riadky);
        let pl = Plagaty::s_limitmi(
            1,
            Arc::new(|| Box::new(StahovacSiete::default()) as Box<dyn Stahovac>),
            None,
            Box::new(move |r| {
                assert!(!r.contains("127.0.0.1") && !r.contains("http"), "{r}");
                r2.lock().unwrap().push(r);
            }),
            limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG),
            Teplo::ziadne(),
        );
        let (d, rx) = kanal();
        let ziadosti = (0..5)
            .map(|i| Ziadost {
                kluc: format!("k{i}"),
                adresy: vec![a(&format!("/p{i}.jpg?sig=s&w=120")), a(&format!("/p{i}.jpg?sig=s"))],
                sirka: 100,
                povolena: None,
                titul: None,
            })
            .collect();
        pl.nastav("s3", d, ziadosti);
        assert_eq!(prijmi(&rx, 5).len(), 5);
        let r = cakaj_riadok(&riadky, "plagáty: 5 ks");
        assert!(r.contains("zmenšené zo servera nejdú 1 (HTTP 404)"), "{r}");
        assert!(r.contains("tcp ") && r.contains("server ") && r.contains("prenos "), "{r}");
        cakaj_riadok(&riadky, "ďalej len originály");
        assert!(spojeni.load(Ordering::SeqCst) <= 3, "trvalé spojenia: {}", spojeni.load(Ordering::SeqCst));
        pl.skonci();
    }

    #[test]
    fn druh_dat_bez_obsahu() {
        assert_eq!(druh_dat(&png(4, 4)), "PNG");
        assert_eq!(druh_dat(b"GIF89a..."), "GIF");
        assert_eq!(druh_dat(b"\0\0\0\x1cftypavif\0\0"), "AVIF");
        assert_eq!(druh_dat(b"  <!DOCTYPE html>"), "text (HTML/SVG)");
        assert_eq!(druh_dat(b"{\"chyba\":1}"), "JSON");
        assert_eq!(druh_dat(b""), "prázdne");
        assert_eq!(druh_dat(b"\x01\x02"), "neznámy");
    }

    /// Meranie (H58, ručne, napr. pod `valgrind --tool=callgrind` – počet inštrukcií nezávisí od záťaže stroja):
    /// `PLAGATY_SUBOR=<obrázok> cargo test … meranie_jedneho -- --ignored` – raz [`dekoduj`] na 240 bodov.
    #[test]
    #[ignore]
    fn meranie_jedneho() {
        let Ok(f) = std::env::var("PLAGATY_SUBOR") else { return };
        let b = fs::read(f).unwrap();
        std::hint::black_box(orchidea_jadro::paralel::v_jednom_vlakne(|| dekoduj(&b, 240)));
    }

    /// Meranie (H58, ručne): `PLAGATY_MERANIE=<priečinok> cargo test … meranie_rozpisu -- --ignored --nocapture` –
    /// časti dekódovania plagátu na kartu 240 bodov (najlepší z 15 behov): JPEG so zmenšením v DCT, prevod do sRGB
    /// a body, plošné zmenšenie, kódovanie pre kartu, čítanie z karty.
    #[test]
    #[ignore]
    fn meranie_rozpisu() {
        let Ok(d) = std::env::var("PLAGATY_MERANIE") else { return };
        let mut mena: Vec<_> = fs::read_dir(&d).unwrap().flatten().map(|e| e.path()).collect();
        mena.sort();
        let najlepsi = |f: &mut dyn FnMut()| {
            (0..15)
                .map(|_| {
                    let t = Instant::now();
                    f();
                    t.elapsed().as_secs_f64() * 1000.0
                })
                .fold(f64::MAX, f64::min)
        };
        for m in mena.into_iter().filter(|m| m.extension().is_some_and(|e| e == "jpg")) {
            let b = fs::read(&m).unwrap();
            let body = dekoduj_body(&b, 240).unwrap();
            let p = dekoduj(&b, 240).unwrap();
            let karta = na_jpeg(&p).unwrap();
            let t_body_vlakna = najlepsi(&mut || {
                std::hint::black_box(dekoduj_body(&b, 240));
            });
            let t_body = orchidea_jadro::paralel::v_jednom_vlakne(|| {
                najlepsi(&mut || {
                    std::hint::black_box(dekoduj_body(&b, 240));
                })
            });
            let t_zm = najlepsi(&mut || {
                std::hint::black_box(zmensi_plosne(&body, 240));
            });
            // z dekódovania: len entropické dekódovanie (koeficienty bez IDCT)
            let t_ent = najlepsi(&mut || {
                std::hint::black_box(orchidea_formaty::jpeg::citaj_koeficienty(&b, &limity()).ok());
            });
            let t_jpeg = najlepsi(&mut || {
                std::hint::black_box(na_jpeg(&p));
            });
            let t_karta = najlepsi(&mut || {
                std::hint::black_box(dekoduj(&karta, 240));
            });
            // odtlačok dekódovaných vzoriek pri každej mierke DCT (bitová zhoda pred a po zmene dekodéra)
            let odtlacky: Vec<String> = [1, 2, 4, 8]
                .into_iter()
                .map(|m| {
                    let o = orchidea_formaty::jpeg::citaj_zmensene(&b, &limity(), m).unwrap();
                    let Vzorky::U8(v) = &o.vzorky else { return "?".into() };
                    let h = v
                        .iter()
                        .fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x100_0000_01B3));
                    format!("1/{m} {h:016x}")
                })
                .collect();
            println!("{:14} {}", m.file_name().unwrap().to_string_lossy(), odtlacky.join(", "));
            println!(
                "{:14} {:4} kB → 240: dekódovanie {t_body:5.1} ms ({}×{}; z toho entropia {t_ent:5.1} ms; \
                 s vláknami na rovinu {t_body_vlakna:5.1} ms), \
                 zmenšenie {t_zm:4.1} ms, kódovanie pre kartu {t_jpeg:4.1} ms ({} kB), čítanie z karty {t_karta:4.1} ms",
                m.file_name().unwrap().to_string_lossy(),
                b.len() / 1024,
                body.w,
                body.h,
                karta.len() / 1024
            );
        }
    }

    // ------------------------------------------------------------------------------------------------- H60

    /// Dočasný priečinok skúšky (prázdny).
    fn priecinok(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("orchidea-h60-{meno}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// Služba s kartou, záznamom a hodinami stroja (limity skúšky – bez sledovania voľného miesta).
    fn sluzba_s_kartou(
        s: &Arc<Server>,
        karta: KartaPlagatov,
        limity: LimityPamate,
    ) -> (Plagaty, Arc<Mutex<Vec<String>>>) {
        let riadky = Arc::new(Mutex::new(Vec::new()));
        let (s2, r2) = (Arc::clone(s), Arc::clone(&riadky));
        let pl = Plagaty::s_limitmi(
            1,
            Arc::new(move || Box::new(StahovacServera::novy(Arc::clone(&s2))) as Box<dyn Stahovac>),
            Some(karta),
            Box::new(move |r| {
                assert!(!r.contains("http") && !r.contains("://"), "{r}");
                r2.lock().unwrap().push(r);
            }),
            limity,
            Teplo::ziadne(),
        );
        (pl, riadky)
    }

    #[test]
    fn titul_a_kluc_obrazka() {
        assert_eq!(titul_tmdb(false, "603").as_deref(), Some("tmdb:film:603"));
        assert_eq!(titul_tmdb(true, " 0603 ").as_deref(), Some("tmdb:tv:603"));
        for zle in ["0", "", "abc", "-1", "60 3", "1234567890123"] {
            assert_eq!(titul_tmdb(false, zle), None, "{zle}");
        }
        assert_eq!(titul_imdb("tt0133093").as_deref(), Some("imdb:tt0133093"));
        for zle in ["tt0944947:1:1", "tt12", "0133093", "ttabcde"] {
            assert_eq!(titul_imdb(zle), None, "{zle}");
        }
        // obrázok TMDB: ten istý súbor v ľubovoľnej veľkosti a cez http aj https = jeden kľúč
        let k = kluc_obrazka("https://image.tmdb.org/t/p/original/abc.jpg");
        assert_eq!(k, "tmdb-obrazok:abc.jpg");
        assert_eq!(kluc_obrazka("https://image.tmdb.org/t/p/w342/abc.jpg"), k);
        assert_eq!(kluc_obrazka("http://image.tmdb.org/t/p/w600_and_h900_bestv2/abc.jpg"), k);
        assert_eq!(kluc_obrazka("http://s/api/i/1?uid=u&sig=s&w=240"), "http://s/api/i/1");
        // kľúč pamäte: titul (plagát), logo vždy podľa adresy; zlyhanie aj s adresou
        let z = Ziadost { titul: Some("tmdb:film:603".into()), ..z(1) };
        assert_eq!(z.pamat(), "tmdb:film:603#30");
        assert_eq!(z.pamat_druhu(Druh::Logo { vyska: 9 }), "http://s/p1.png#L30x9");
        assert_eq!(z.stara_pamat(Druh::Plagat), "http://s/p1.png#30");
        assert_eq!(z.zlyhanie(Druh::Plagat), "tmdb:film:603#30|http://s/p1.png");
        // odtlačok servera: cesta, podpis ani veľkosť písmen ho nemenia
        assert_eq!(
            odtlacok_servera("https://S3.example:8443/a?sig=1"),
            odtlacok_servera("https://s3.example:8443/b")
        );
        assert_ne!(odtlacok_servera("https://s3.example/a"), odtlacok_servera("http://s3.example/a"));
        assert!(je_subor_pamate(&odtlacok("x#1")) && je_subor_pamate("STAV.TXT"));
        assert!(!je_subor_pamate("tokeny.json") && !je_subor_pamate("ZBER_MERANI"));
        // najlepšia šírka: najužší širší, inak najširší užší ≥ 85 %
        let k = |v: &[usize], w| najlepsia_sirka(v.iter().map(|&x| (x, x)), w);
        assert_eq!(k(&[120, 240, 180], 170), Some(180));
        assert_eq!(k(&[120, 150, 160], 180), Some(160));
        assert_eq!(k(&[120, 150], 180), None, "150 < 85 % zo 180");
    }

    #[test]
    fn ten_isty_titul_z_troch_zdrojov_jedno_stiahnutie() {
        let s = Arc::new(Server::default());
        s.obrazky.lock().unwrap().insert("https://image.tmdb.org/t/p/w185/a.jpg".into(), png(185, 278));
        s.obrazky.lock().unwrap().insert("http://iptv.example/x.jpg".into(), png(300, 450));
        s.obrazky.lock().unwrap().insert("https://meta.example/603.jpg".into(), png(300, 450));
        s.obrazky.lock().unwrap().insert("https://meta.example/604.jpg".into(), png(300, 450));
        let (pl, riadky) = sluzba_so_zaznamom(&s, 1, Teplo::ziadne());
        let (d, rx) = kanal();
        let titul = titul_tmdb(false, "603");
        let za = |k: &str, a: &str, sirka, titul: &Option<String>| Ziadost {
            kluc: k.into(),
            adresy: vec![a.into()],
            sirka,
            povolena: None,
            titul: titul.clone(),
        };
        // Moje zoznamy (TMDB w342 → stiahne sa w185), potom IPTV a doplnky s inou adresou a užšou kartou
        pl.nastav("s3", d.clone(), vec![za("zoznam", "https://image.tmdb.org/t/p/w342/a.jpg", 180, &titul)]);
        let (k, p) = rx.recv_timeout(Duration::from_secs(30)).unwrap();
        assert_eq!((k.as_str(), p.w), ("zoznam", 180));
        pl.nastav("iptv", d.clone(), vec![za("f1", "http://iptv.example/x.jpg", 170, &titul)]);
        let (k, p) = rx.recv_timeout(Duration::from_secs(30)).unwrap();
        assert_eq!((k.as_str(), p.w), ("f1", 170), "zmenšené z RAM");
        pl.nastav("doplnky", d.clone(), vec![za("tt", "https://meta.example/603.jpg", 160, &titul)]);
        assert_eq!(rx.recv_timeout(Duration::from_secs(30)).unwrap().1.w, 160);
        // o málo širšia karta (200: 180 ≥ 85 %) – ten istý plagát bez siete, nezväčšený
        pl.nastav("doplnky", d.clone(), vec![za("tt2", "https://meta.example/603.jpg", 200, &titul)]);
        assert_eq!(rx.recv_timeout(Duration::from_secs(30)).unwrap().1.w, 180);
        assert_eq!(
            s.ziadosti.lock().unwrap().as_slice(),
            ["https://image.tmdb.org/t/p/w185/a.jpg"],
            "ten istý titul z troch aplikácií = jedno stiahnutie"
        );
        // dávky sa môžu pri záťaži stroja spojiť – stačí, že riadok hovorí o inej šírke
        cakaj_riadok(&riadky, "z inej šírky");
        // adresa titulu v jednej aplikácii nejde (404) – v inej s inou adresou sa titul stiahne
        let t604 = titul_tmdb(false, "604");
        pl.nastav("iptv", d.clone(), vec![za("f2", "http://iptv.example/nie.jpg", 170, &t604)]);
        cakaj_ziadosti(&s, &pl, 2);
        pl.nastav("doplnky", d.clone(), vec![za("t4", "https://meta.example/604.jpg", 170, &t604)]);
        assert_eq!(rx.recv_timeout(Duration::from_secs(30)).unwrap().0, "t4");
        // ten istý obrázok TMDB bez titulu (iná veľkosť v adrese) – tiež bez siete
        let n = s.ziadosti.lock().unwrap().len();
        pl.nastav("iptv", d, vec![za("f3", "https://image.tmdb.org/t/p/original/a.jpg", 180, &None)]);
        cakaj_ziadosti(&s, &pl, n + 1);
        assert_eq!(s.ziadosti.lock().unwrap().last().unwrap(), "https://image.tmdb.org/t/p/w185/a.jpg");
        assert_eq!(rx.recv_timeout(Duration::from_secs(30)).unwrap().0, "f3");
        let (d2, rx2) = kanal();
        pl.nastav("s3", d2, vec![za("z2", "https://image.tmdb.org/t/p/w342/a.jpg", 120, &None)]);
        let (k, p) = rx2.recv_timeout(Duration::from_secs(30)).unwrap();
        assert_eq!((k.as_str(), p.w), ("z2", 120));
        assert_eq!(s.ziadosti.lock().unwrap().len(), n + 1, "tmdb-obrazok:a.jpg už v RAM");
        pl.skonci();
    }

    /// **H117:** plagát detailu S3 z RAM hneď – najširší z hocijakej šírky (karta knižnice), podľa cesty servera bez
    /// podpisu alebo kľúča titulu; bez siete.
    #[test]
    fn plagat_detailu_z_ram_v_hocijakej_sirke_h117() {
        let a = "https://s3.example/api/v1/images/m1/poster?sig=a&exp=9";
        let s = Arc::new(Server::default());
        s.obrazky.lock().unwrap().insert(a.into(), png(300, 450));
        let (pl, _riadky) = sluzba_so_zaznamom(&s, 1, Teplo::ziadne());
        let (d, rx) = kanal();
        let z = |k: &str, sirka| Ziadost {
            kluc: k.into(),
            adresy: vec![a.into()],
            sirka,
            povolena: None,
            titul: None,
        };
        pl.nastav("s3", d.clone(), vec![z("m1", 100)]);
        assert_eq!(rx.recv_timeout(Duration::from_secs(30)).unwrap().1.w, 100);
        pl.nastav("s3", d, vec![z("m1", 120)]);
        assert_eq!(rx.recv_timeout(Duration::from_secs(30)).unwrap().1.w, 120);
        let n = s.ziadosti.lock().unwrap().len();
        assert_eq!(pl.najsirsi_v_ram("/api/v1/images/m1/poster", None).map(|p| p.w), Some(120), "najširší");
        assert!(pl.najsirsi_v_ram("images/m1/poster", None).is_some(), "relatívna cesta servera");
        assert!(pl.najsirsi_v_ram("1/poster", None).is_none(), "len na hranici úseku cesty");
        assert!(pl.najsirsi_v_ram("/api/v1/images/m2/poster", None).is_none());
        assert!(pl.najsirsi_v_ram("", Some("tmdb:film:1")).is_none());
        assert_eq!(s.ziadosti.lock().unwrap().len(), n, "bez siete");
        assert!(obraz_s_cestou("https://h/a/b", "/a/b") && obraz_s_cestou("https://h/a/b", "a/b"));
        assert!(!obraz_s_cestou("https://h/xa/b", "a/b") && !obraz_s_cestou("https://h/a/b", ""));
        pl.skonci();
    }

    #[test]
    fn zmensenie_nejde_pamata_karta_po_novom_starte() {
        let dir = priecinok("prva");
        let s = server(8, 0);
        let ziadosti = |od: usize| -> Vec<Ziadost> {
            (od..od + 4)
                .map(|i| Ziadost {
                    adresy: vec![
                        format!("http://s/p{i}.png?sig=x{i}&w=40"),
                        format!("http://s/p{i}.png?sig=x{i}"),
                    ],
                    ..z(i)
                })
                .collect()
        };
        let (pl, riadky) =
            sluzba_s_kartou(&s, karta_skusky(&dir), limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG));
        let (d, rx) = kanal();
        pl.nastav("s3", d, ziadosti(0));
        prijmi(&rx, 4);
        cakaj_riadok(&riadky, "karta si to pamätá 7 dní");
        let od = Instant::now();
        while !fs::read_to_string(dir.join(SUBOR_STAVU)).unwrap_or_default().contains("prva s3 ") {
            assert!(od.elapsed() < Duration::from_secs(30), "stav sa nezapísal");
            std::thread::sleep(Duration::from_millis(10));
        }
        pl.skonci();
        let stav = fs::read_to_string(dir.join(SUBOR_STAVU)).unwrap();
        assert!(
            stav.starts_with("ORCHIDEA plagaty 1\n")
                && stav.contains(" HTTP 404\n")
                && stav.contains("sirky 30"),
            "{stav}"
        );
        assert!(!stav.contains("http") && !stav.contains("p1"), "bez adries: {stav}");
        assert_eq!(s.ziadosti.lock().unwrap().iter().filter(|a| a.contains("w=")).count(), 1);
        // nový proces (prázdna RAM), tá istá karta: zmenšené sa už neskúša ani raz
        let (pl, riadky) =
            sluzba_s_kartou(&s, karta_skusky(&dir), limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG));
        let (d, rx) = kanal();
        pl.nastav("s3", d, ziadosti(4));
        prijmi(&rx, 4);
        let r = cakaj_riadok(&riadky, "z karty: HTTP 404");
        assert!(r.starts_with("plagáty: s3 – zmenšené zo servera nejdú"), "{r}");
        assert_eq!(
            s.ziadosti.lock().unwrap().iter().filter(|a| a.contains("w=")).count(),
            1,
            "po štarte už nie"
        );
        // staré rozhodnutie (viac ako 7 dní) neplatí – server sa mohol zmeniť
        let mut st = citaj_stav(&dir.join(SUBOR_STAVU));
        assert_eq!(st.prva.len(), 1);
        st.prva[0].1 = SystemTime::now() - PLATNOST_PRVEJ - Duration::from_secs(60);
        let mut novy = Stav::novy();
        assert!(prijmi_stav(&pl.v, &mut novy, st).is_empty());
        assert!(novy.prva.is_empty());
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ina_sirka_z_karty_a_subor_spred_h60() {
        let dir = priecinok("sirka");
        let s = server(8, 0);
        let lim = limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG);
        let (pl, _) = sluzba_s_kartou(&s, karta_skusky(&dir), lim);
        let (d, rx) = kanal();
        pl.nastav("a", d, (0..3).map(|i| Ziadost { sirka: 40, ..z(i) }).collect());
        prijmi(&rx, 3);
        let od = Instant::now();
        while citaj_index(&dir, false).len() < 3
            || !fs::read_to_string(dir.join(SUBOR_STAVU)).is_ok_and(|t| t.contains("sirky 40"))
        {
            assert!(od.elapsed() < Duration::from_secs(30));
            std::thread::sleep(Duration::from_millis(10));
        }
        pl.skonci();
        // súbor spred H60: titul má nový kľúč, ale na karte je pod kľúčom adresy
        let stary = Ziadost { titul: titul_tmdb(false, "9"), ..z(5) };
        fs::write(dir.join(odtlacok(&stary.stara_pamat(Druh::Plagat))), jpeg(30, 45, false)).unwrap();
        let n = s.ziadosti.lock().unwrap().len();
        // nový proces: užšia karta (36) z karty (40), bez siete
        let (pl, riadky) = sluzba_s_kartou(&s, karta_skusky(&dir), lim);
        let (d, rx) = kanal();
        let mut z36: Vec<Ziadost> = (0..3).map(|i| Ziadost { sirka: 36, ..z(i) }).collect();
        z36.push(stary);
        pl.nastav("a", d, z36);
        let mut sirky: Vec<usize> =
            (0..4).map(|_| rx.recv_timeout(Duration::from_secs(30)).unwrap().1.w).collect();
        sirky.sort();
        assert_eq!(sirky, [30, 36, 36, 36]);
        assert_eq!(s.ziadosti.lock().unwrap().len(), n, "z karty, nie zo siete");
        let r = cakaj_riadok(&riadky, "plagáty: 4 ks");
        assert!(r.contains("z karty 4 (z toho vopred 0)") && r.contains("z inej šírky 3"), "{r}");
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn vyber_na_zmazanie_vek_limit_a_volne_miesto() {
        let teraz = SystemTime::now();
        let den = Duration::from_secs(86_400);
        let ix0: HashMap<String, (u64, SystemTime)> = [
            ("a".repeat(24) + ".jpg", (100, teraz - 200 * den)),
            ("b".repeat(24) + ".jpg", (100, teraz - 10 * den)),
            ("c".repeat(24) + ".png", (50, teraz - den)),
            ("d".repeat(24) + ".jpg", (100, teraz)),
        ]
        .into_iter()
        .collect();
        let lim =
            |karta, volne_aspon| LimityPamate { karta, karta_log: 1000, volne_aspon, ..limity_skusky(0, 0) };
        // vek: s časom zo siete preč nepoužité 120 dní; limit 250 potom stačí
        let mut ix = ix0.clone();
        let (z, stare) = vyber_na_zmazanie(&mut ix, &lim(250, 0), None, Some(teraz));
        assert_eq!((z.len(), stare), (1, 1));
        assert!(z[0].starts_with('a') && ix.len() == 3);
        // bez času zo siete sa vek neposudzuje – limit (300 > 250) zmaže najmenej nedávno použitý plagát
        let mut ix = ix0.clone();
        let (z, stare) = vyber_na_zmazanie(&mut ix, &lim(250, 0), None, None);
        assert_eq!((z.len(), stare), (1, 0));
        assert!(z[0].starts_with('a'));
        // málo voľného miesta: uvoľní sa, čo chýba (+ 1/16 rezervy), najmenej nedávno použité najprv – aj logá
        let mut ix = ix0.clone();
        let (z, _) = vyber_na_zmazanie(&mut ix, &lim(10_000, 1600), Some(1450), None);
        assert_eq!(z.iter().map(|m| &m[..1]).collect::<Vec<_>>(), ["a", "b", "c"], "150 + 100 rezerva");
        assert_eq!(ix.len(), 1);
    }

    #[test]
    fn udrzba_pri_necinnosti_a_datovy_oddiel() {
        let dir = priecinok("udrzba");
        let s = server(4, 0);
        // 2. oddiel: podpriečinky 0–f a zmazanie starého PLAGATY/ na 1. oddiele raz
        let volania = Arc::new(AtomicUsize::new(0));
        let v2 = Arc::clone(&volania);
        let karta = KartaPlagatov {
            miesto: Box::new(crate::s3::Priecinok(dir.clone())),
            datovy: true,
            stary: Some(Box::new(move || {
                v2.fetch_add(1, Ordering::SeqCst);
                Ok(7)
            })),
            hodiny: || Some(SystemTime::now()),
            // H63: falošný zdroj – 2. oddiel 16 GB karty, 10 GB voľných
            oddiel: |_| Some((16_000_000_000, 10_000_000_000)),
            drzat: false,
        };
        // starý nepoužitý plagát (200 dní) v podpriečinku
        let stary = odtlacok("stary#30");
        let c = dir.join(&stary[..1]);
        fs::create_dir_all(&c).unwrap();
        let f = fs::File::create(c.join(&stary)).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(200 * 86_400)).unwrap();
        drop(f);
        // H63: pevné limity 2. oddielu (záloha) – po prvom statvfs platia percentá veľkosti oddielu
        let (pl, riadky) = sluzba_s_kartou(&s, karta, limity_pre(true));
        let (d, rx) = kanal();
        pl.nastav("a", d, (0..4).map(z).collect());
        prijmi(&rx, 4);
        let r = cakaj_riadok(&riadky, "údržba karty");
        assert!(
            r.contains("zmazané nepoužité 1")
                && r.contains(
                    ", voľné 9536 MiB; limit 762 MiB (5 % z 14,9 GiB), voľné aspoň 1525 MiB (10 %); "
                )
                && r.ends_with(
                    "; znova stiahnuté po zmazaní 0; starý PLAGATY/ na 1. oddiele zmazaný (7 súborov)"
                ),
            "{r}"
        );
        assert_eq!(pl.v.stav().karta.velkost, Some(16_000_000_000));
        // H63: zmazaný pre vek je v zozname (len meno súboru)
        assert_eq!(
            fs::read_to_string(dir.join(SUBOR_ZMAZANYCH)).unwrap().lines().nth(1).unwrap().split(' ').next(),
            Some(stary.as_str())
        );
        assert!(!c.join(&stary).exists());
        // súbory v podpriečinkoch podľa prvého znaku mena
        let od = Instant::now();
        while citaj_index(&dir, true).len() < 4 {
            assert!(od.elapsed() < Duration::from_secs(30));
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(citaj_index(&dir, true).keys().all(|m| dir.join(&m[..1]).join(m).is_file()));
        assert!(citaj_index(&dir, false).is_empty(), "nič priamo v priečinku");
        // druhá dávka v ten istý deň – údržba ani mazanie starého miesta znova nie
        let (d, rx) = kanal();
        pl.nastav("b", d, (0..4).map(|i| Ziadost { sirka: 20, ..z(i) }).collect());
        prijmi(&rx, 4);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(riadky.lock().unwrap().iter().filter(|r| r.contains("údržba karty")).count(), 1);
        assert_eq!(volania.load(Ordering::SeqCst), 1);
        assert!(fs::read_to_string(dir.join(SUBOR_STAVU)).unwrap().contains("\nudrzba "));
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
    }

    /// H63: limity 2. oddielu v percentách veľkosti (karty 16–256 GB, malý oddiel pod spodnou hranicou), opis do
    /// riadka údržby; 1. oddiel a neznáma veľkosť pevne.
    #[test]
    fn limity_v_percentach_podla_velkosti_karty() {
        let gb = 1_000_000_000u64;
        let pripady = [
            (16 * gb, "limit 762 MiB (5 % z 14,9 GiB), voľné aspoň 1525 MiB (10 %)"),
            (32 * gb, "limit 1525 MiB (5 % z 29,8 GiB), voľné aspoň 3051 MiB (10 %)"),
            (64 * gb, "limit 3051 MiB (5 % z 59,6 GiB), voľné aspoň 6103 MiB (10 %)"),
            (128 * gb, "limit 6103 MiB (5 % z 119,2 GiB), voľné aspoň 8192 MiB (10 %, najviac 8 GiB)"),
            (
                256 * gb,
                "limit 8192 MiB (5 % z 238,4 GiB, najviac 8 GiB), voľné aspoň 8192 MiB (10 %, najviac 8 GiB)",
            ),
            // presne na spodnej hranici plagátov (5 % z 5 GiB = 256 MiB) – ešte percentá
            (5 << 30, "limit 256 MiB (5 % z 5,0 GiB), voľné aspoň 1024 MiB (10 %, aspoň 1 GiB)"),
            // malý oddiel: 5 % < 256 MiB, 10 % < 1 GiB – platia hranice
            (
                2 << 30,
                "limit 256 MiB (5 % z 2,0 GiB, aspoň 256 MiB), voľné aspoň 1024 MiB (10 %, aspoň 1 GiB)",
            ),
            // oddiel menší ako hranica voľného miesta – na kartu sa nezapíše nič (len RAM), nikdy nie plný oddiel
            (
                200 << 20,
                "limit 256 MiB (5 % z 0,1 GiB, aspoň 256 MiB), voľné aspoň 1024 MiB (10 %, aspoň 1 GiB)",
            ),
        ];
        for (velkost, opis) in pripady {
            let l = limity_datoveho(velkost);
            let spolu = (velkost * PAMAT_PERCENT / 100).clamp(PAMAT_ASPON, PAMAT_NAJVIAC);
            assert_eq!(l.karta + l.karta_log, spolu, "{velkost}: plagáty a logá spolu");
            assert_eq!(l.karta_log, spolu / LOGA_DIEL, "{velkost}: logá 1/16");
            assert_eq!(l.volne_aspon, (velkost * VOLNE_PERCENT / 100).clamp(VOLNE_NAJMENEJ, VOLNE_NAJVIAC));
            assert_eq!((l.ram, l.ram_log), (NAJVIAC_RAM, NAJVIAC_RAM_LOG), "RAM ako doteraz");
            assert_eq!(opis_limitov(&l, true, Some(velkost)), opis);
        }
        // 16 GB presne: 800 000 000 B spolu, z toho logá 50 000 000 B
        let l = limity_datoveho(16 * gb);
        assert_eq!((l.karta, l.karta_log, l.volne_aspon), (750_000_000, 50_000_000, 1_600_000_000));
        // 256 GB: 8 GiB spolu – logá 512 MiB, plagáty 7,5 GiB
        let l = limity_datoveho(256 * gb);
        assert_eq!((l.karta, l.karta_log, l.volne_aspon), (15 << 29, 512 << 20, 8 << 30));
        // nereálne veľký oddiel nepretečie
        assert_eq!(limity_datoveho(u64::MAX).karta + limity_datoveho(u64::MAX).karta_log, PAMAT_NAJVIAC);
        // 1. oddiel (veľkosť sa nepoužije) a 2. oddiel s neznámou veľkosťou – pevné limity
        assert_eq!(
            opis_limitov(&limity_pre(false), false, Some(16 * gb)),
            "limit 80 MiB (64 + 16 MiB), voľné aspoň 32 MiB"
        );
        assert_eq!(
            opis_limitov(&limity_pre(true), true, None),
            "limit 1088 MiB (1024 + 64 MiB – veľkosť oddielu neznáma), voľné aspoň 2048 MiB"
        );
    }

    /// H63: pri zápise platí voľné miesto z veľkosti 2. oddielu (10 % zo 16 GB = 1525 MiB, nie pevné 2 GiB); na
    /// 1. oddiele s tým istým zdrojom ako doteraz (aspoň 32 MiB).
    #[test]
    fn volne_miesto_z_velkosti_oddielu_pri_zapise() {
        let s = server(4, 0);
        // 2. oddiel 16 GB, voľných 1,5 GB < 1,6 GB – nezapíše sa nič, riadok s limitom z percent
        let dir = priecinok("h63-datovy");
        let karta = KartaPlagatov {
            miesto: Box::new(crate::s3::Priecinok(dir.clone())),
            datovy: true,
            stary: None,
            hodiny: || Some(SystemTime::now()),
            oddiel: |_| Some((16_000_000_000, 1_500_000_000)),
            drzat: false,
        };
        let (pl, riadky) = sluzba_s_kartou(&s, karta, limity_pre(true));
        let (d, rx) = kanal();
        pl.nastav("a", d, (0..4).map(z).collect());
        prijmi(&rx, 4);
        let r = cakaj_riadok(&riadky, "voľných – nové plagáty len v RAM");
        assert_eq!(r, "plagáty: na oddiele je menej ako 1525 MiB voľných – nové plagáty len v RAM");
        let r = cakaj_riadok(&riadky, "údržba karty");
        assert!(
            r.contains(
                ", voľné 1430 MiB; limit 762 MiB (5 % z 14,9 GiB), voľné aspoň 1525 MiB (10 %); zásahy"
            ),
            "{r}"
        );
        pl.skonci();
        assert!(citaj_index(&dir, true).is_empty(), "na plný oddiel nič");
        let _ = fs::remove_dir_all(&dir);
        // 1. oddiel s tým istým zdrojom: veľkosť sa nepoužije, 1,5 GB voľných stačí (aspoň 32 MiB)
        let dir = priecinok("h63-prvy");
        let karta = KartaPlagatov { oddiel: |_| Some((16_000_000_000, 1_500_000_000)), ..karta_skusky(&dir) };
        let (pl, riadky) = sluzba_s_kartou(&s, karta, limity_pre(false));
        let (d, rx) = kanal();
        pl.nastav("b", d, (0..4).map(|i| Ziadost { sirka: 20, ..z(i) }).collect());
        prijmi(&rx, 4);
        let r = cakaj_riadok(&riadky, "údržba karty");
        assert!(r.contains("; limit 80 MiB (64 + 16 MiB), voľné aspoň 32 MiB; zásahy"), "{r}");
        let od = Instant::now();
        while citaj_index(&dir, false).len() < 4 {
            assert!(od.elapsed() < Duration::from_secs(30), "zápis na 1. oddiel");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(riadky.lock().unwrap().iter().all(|r| !r.contains("len v RAM")));
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
    }

    /// H63: koše veku zásahov z karty, text do riadka údržby, zoznam zmazaných pre vek a počty v `STAV.TXT`.
    #[test]
    fn kose_veku_zasahov_a_zoznam_zmazanych() {
        let d = |dni: u64, s: u64| Duration::from_secs(dni * 86_400 + s);
        for (vek, kos) in [
            (d(0, 0), 0),
            (d(0, 3600), 0),
            (d(1, 0), 0),
            (d(1, 1), 1),
            (d(7, 0), 1),
            (d(7, 1), 2),
            (d(30, 0), 2),
            (d(45, 0), 3),
            (d(60, 0), 3),
            (d(61, 0), 4),
            (d(120, 0), 4),
            (d(120, 1), 5),
            (d(400, 0), 5),
        ] {
            assert_eq!(kos_veku(vek), kos, "{vek:?}");
        }
        assert_eq!(
            opis_zasahov(&[5, 4, 3, 2, 1, 0], 7),
            "zásahy z karty podľa veku: ≤1 d 5, ≤7 d 4, ≤30 d 3, ≤60 d 2, ≤120 d 1; znova stiahnuté po zmazaní 7"
        );
        assert_eq!(
            opis_zasahov(&[0, 0, 0, 0, 0, 2], 0),
            "zásahy z karty podľa veku: ≤1 d 0, ≤7 d 0, ≤30 d 0, ≤60 d 0, ≤120 d 0, nad 120 d 2; znova stiahnuté \
             po zmazaní 0"
        );
        // zásah: vek z času v indexe (pred obnovou); bez času zo siete a mimo indexu nič
        let teraz = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let meno = |i: usize| format!("{i:024x}.jpg");
        let mut k = StavKarty {
            index: Some([(meno(1), (1, teraz - d(10, 0)))].into_iter().collect()),
            ..Default::default()
        };
        zasah_z_karty(&mut k, &meno(1), Some(teraz));
        zasah_z_karty(&mut k, &meno(1), None);
        zasah_z_karty(&mut k, &meno(2), Some(teraz));
        assert_eq!(k.vek_zasahov, [0, 0, 1, 0, 0, 0]);
        // počty prežijú nový štart (STAV.TXT)
        k.znova_stiahnute = 3;
        let st = citaj_stav_z_textu(&text_stavu(&k, &HashMap::new()));
        assert_eq!((st.vek_zasahov, st.znova_stiahnute), ([0, 0, 1, 0, 0, 0], 3));
        // zoznam zmazaných: 30 dní, najviac NAJVIAC_ZMAZANYCH najnovších
        let mut k = StavKarty::default();
        pridaj_zmazane(&mut k, &[meno(1)], teraz - d(31, 0));
        pridaj_zmazane(&mut k, &[meno(2)], teraz);
        assert_eq!(k.zmazane_pre_vek.keys().collect::<Vec<_>>(), [&meno(2)], "starší ako 30 dní preč");
        let vela: Vec<String> = (10..10 + NAJVIAC_ZMAZANYCH).map(meno).collect();
        pridaj_zmazane(&mut k, &vela, teraz + d(0, 1));
        assert_eq!(k.zmazane_pre_vek.len(), NAJVIAC_ZMAZANYCH);
        assert!(!k.zmazane_pre_vek.contains_key(&meno(2)), "najstarší preč");
        // súbor: len mená súborov – cudzie riadky (adresa) sa nenačítajú
        let dir = priecinok("h63-zmazane");
        let p = dir.join(SUBOR_ZMAZANYCH);
        fs::write(&p, text_zmazanych(&k.zmazane_pre_vek) + "http://s/p1.png 1800000000\nzle\n").unwrap();
        assert_eq!(citaj_zmazane(&p), k.zmazane_pre_vek);
        assert!(je_subor_pamate(SUBOR_ZMAZANYCH) && !je_odtlacok(SUBOR_ZMAZANYCH));
        let _ = fs::remove_dir_all(&dir);
    }

    /// `STAV.TXT` z textu (skúšky).
    fn citaj_stav_z_textu(t: &str) -> StavSuboru {
        let dir = priecinok("h63-stav");
        fs::write(dir.join(SUBOR_STAVU), t).unwrap();
        let st = citaj_stav(&dir.join(SUBOR_STAVU));
        let _ = fs::remove_dir_all(&dir);
        st
    }

    /// H63: služba – zásahy z karty podľa veku v riadku údržby (potom od nuly); plagát zmazaný pre vek a po novom
    /// štarte znova stiahnutý sa započíta (zoznam zmazaných na karte).
    #[test]
    fn statistika_veku_a_znova_stiahnute_po_zmazani() {
        let dir = priecinok("h63-vek");
        let s = server(4, 0);
        // na karte: p0 použitý pred 10 dňami, p1 pred 3 dňami, p2 pred 200 dňami (údržba ho zmaže)
        for (i, dni) in [(0, 10), (1, 3), (2, 200)] {
            let p = dir.join(odtlacok(&z(i).pamat()));
            fs::write(&p, jpeg(30, 45, false)).unwrap();
            let f = fs::OpenOptions::new().write(true).open(&p).unwrap();
            f.set_modified(SystemTime::now() - Duration::from_secs(dni * 86_400)).unwrap();
        }
        let (pl, riadky) =
            sluzba_s_kartou(&s, karta_skusky(&dir), limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG));
        let (d, rx) = kanal();
        pl.nastav("a", d, vec![z(0), z(1)]);
        prijmi(&rx, 2);
        let r = cakaj_riadok(&riadky, "údržba karty");
        assert!(
            r.contains("zmazané nepoužité 1")
                && r.contains(
                    "; zásahy z karty podľa veku: ≤1 d 0, ≤7 d 1, ≤30 d 1, ≤60 d 0, ≤120 d 0; znova stiahnuté po \
                     zmazaní 0"
                ),
            "{r}"
        );
        assert!(s.ziadosti.lock().unwrap().is_empty(), "z karty");
        pl.skonci();
        let zmazane = fs::read_to_string(dir.join(SUBOR_ZMAZANYCH)).unwrap();
        assert!(zmazane.contains(&odtlacok(&z(2).pamat())) && !zmazane.contains("http"), "{zmazane}");
        // nový proces o 2 dni: p2 zo siete (znova po zmazaní), p0 z karty (použitý pred 2 dňami)
        let karta = KartaPlagatov {
            hodiny: || Some(SystemTime::now() + Duration::from_secs(2 * 86_400)),
            ..karta_skusky(&dir)
        };
        let (pl, riadky) = sluzba_s_kartou(&s, karta, limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG));
        let (d, rx) = kanal();
        pl.nastav("a", d, vec![z(2), z(0)]);
        prijmi(&rx, 2);
        let r = cakaj_riadok(&riadky, "údržba karty");
        assert!(
            r.contains(
                "; zásahy z karty podľa veku: ≤1 d 0, ≤7 d 1, ≤30 d 0, ≤60 d 0, ≤120 d 0; znova stiahnuté po \
                 zmazaní 1"
            ),
            "{r}"
        );
        assert_eq!(s.ziadosti.lock().unwrap().len(), 1, "len p2");
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn odstup_servera_429_odlozi_bez_opakovania() {
        let s = Arc::new(Server {
            stav_chyby: std::sync::atomic::AtomicU16::new(429),
            retry_after: Some(Duration::from_secs(60)),
            ..Default::default()
        });
        for a in ["http://s/p0.png?sig=x0", "http://t/p0.png"] {
            s.obrazky.lock().unwrap().insert(a.into(), png(60, 90));
        }
        let (pl, riadky) = sluzba_so_zaznamom(&s, 1, Teplo::ziadne());
        let (d, rx) = kanal();
        pl.nastav("iptv", d.clone(), vec![z(9)]);
        let r = cakaj_riadok(&riadky, "žiada odstup");
        assert!(r.contains("(HTTP 429) – 60 s"), "{r}");
        cakaj_riadok(&riadky, "odložené 1 (server žiada odstup)");
        assert_eq!(s.ziadosti.lock().unwrap().len(), 1);
        // ten istý server počas odstupu: nič sa nepošle, ani plagát, ktorý by šiel; ani znova ten istý
        pl.nastav("iptv", d.clone(), vec![z(0), z(9)]);
        std::thread::sleep(Duration::from_millis(100));
        assert!(rx.try_recv().is_err());
        assert_eq!(s.ziadosti.lock().unwrap().len(), 1, "žiadne opakovanie počas odstupu");
        // iný server ide
        pl.nastav("iptv", d, vec![Ziadost { adresy: vec!["http://t/p0.png".into()], ..z(0) }]);
        assert_eq!(prijmi(&rx, 1), ["k0"]);
        pl.skonci();
    }

    // ------------------------------------------------------------------------------------------------ H64

    /// H64: skúšobný kľúč API v3 a token v4 (nie skutočné).
    const KLUC_V3: &str = "0123456789abcdef0123456789abcdef";
    const TOKEN_V4: &str =
        "eyJhbGciOiJIUzI1NiJ9.eyJhdWQiOiJza3VzYmEtc2t1c2thLXNrdXNrYSJ9.podpis_skusky-1234567890";

    fn api_plagat(jazyk: Option<&str>, cesta: &str, hodnotenie: f64) -> PlagatApi {
        PlagatApi {
            cesta: cesta.into(),
            jazyk: jazyk.map(String::from),
            sirka: 1000,
            vyska: 1500,
            hodnotenie,
            hlasov: 3,
        }
    }

    /// H64: poradie cs → sk → en → pôvodný jazyk; bez textu a iný jazyk nikdy (ani s vyšším hodnotením); japonský
    /// film ja + en → en, ja + zh → ja (originál), zh nikdy; v rámci jazyka pomer 2:3, hodnotenie, hlasy.
    #[test]
    fn h64_poradie_jazykov_cs_sk_en_original_nikdy_bez_textu() {
        let p = |v: &[(Option<&str>, &str, f64)]| {
            v.iter().map(|(j, c, h)| api_plagat(*j, c, *h)).collect::<Vec<_>>()
        };
        let vyber = |v: &[PlagatApi], o: Option<&str>| vyber_plagatu(v, o).map(|x| x.cesta.clone());
        let v = p(&[
            (None, "/null.jpg", 9.9),
            (Some("ru"), "/ru.jpg", 9.0),
            (Some("en"), "/en.jpg", 8.0),
            (Some("sk"), "/sk.jpg", 1.0),
            (Some("cs"), "/cs.jpg", 0.5),
        ]);
        assert_eq!(vyber(&v, Some("en")).as_deref(), Some("/cs.jpg"));
        assert_eq!(vyber(&v[..4], Some("en")).as_deref(), Some("/sk.jpg"));
        assert_eq!(vyber(&v[..3], Some("en")).as_deref(), Some("/en.jpg"));
        assert_eq!(vyber(&v[..2], Some("en")), None, "ru pri anglickom filme nikdy");
        assert_eq!(vyber(&v[..1], None), None, "bez textu nikdy");
        assert_eq!(vyber(&v[..2], Some("ru")).as_deref(), Some("/ru.jpg"), "ruský film – originál");
        // japonský film
        let ja =
            p(&[(Some("ja"), "/ja.jpg", 9.0), (Some("en"), "/en.jpg", 1.0), (Some("zh"), "/zh.jpg", 9.5)]);
        assert_eq!(vyber(&ja, Some("ja")).as_deref(), Some("/en.jpg"));
        let bez_en = [ja[0].clone(), ja[2].clone()];
        assert_eq!(vyber(&bez_en, Some("ja")).as_deref(), Some("/ja.jpg"));
        assert_eq!(vyber(&bez_en[1..], Some("ja")), None, "zh nikdy");
        assert_eq!(vyber(&bez_en, None), None, "pôvodný jazyk neznámy – nič");
        assert_eq!(vyber(&bez_en, Some("JAP")), None, "zlý kód jazyka");
        // v rámci jazyka: pomer 2:3 pred hodnotením, potom hodnotenie, potom hlasy
        let mut siroky = api_plagat(Some("cs"), "/siroky.jpg", 9.9);
        siroky.vyska = 1000;
        let cs = vec![siroky, api_plagat(Some("cs"), "/a.jpg", 5.0), api_plagat(Some("cs"), "/b.jpg", 6.0)];
        assert_eq!(vyber(&cs, None).as_deref(), Some("/b.jpg"));
        let mut viac = api_plagat(Some("cs"), "/c.jpg", 6.0);
        viac.hlasov = 10;
        assert_eq!(vyber(&[cs[2].clone(), viac], None).as_deref(), Some("/c.jpg"));
    }

    /// H64: odpoveď API (detail s plagátmi aj samotné plagáty), adresa API (bez `null`; kľúč v3 parametrom, token
    /// v4 v poli), najmenšia postačujúca šírka, kľúč titulu s výberom jazyka.
    #[test]
    fn h64_odpoved_api_adresy_a_kluc_titulu() {
        let detail = br#"{"id":603,"original_language":"en","images":{"backdrops":[],"posters":[
            {"iso_639_1":"cs","file_path":"/a.jpg","width":1000,"height":1500,"vote_average":5.3,"vote_count":2},
            {"iso_639_1":null,"file_path":"/b.jpg","width":500,"height":750,"vote_average":5,"vote_count":1},
            {"iso_639_1":"en","file_path":"../zle.jpg"},{"iso_639_1":"en"}]}}"#;
        let p = plagaty_z_json(&orchidea_media::json::rozober(detail).unwrap());
        assert_eq!(p.len(), 2);
        let a = PlagatApi { hodnotenie: 5.3, hlasov: 2, ..api_plagat(Some("cs"), "/a.jpg", 0.0) };
        assert_eq!(p[0], a);
        assert_eq!(p[1].jazyk, None);
        let j =
            orchidea_media::json::rozober(br#"{"id":1,"posters":[{"iso_639_1":"JA","file_path":"/j.jpg"}]}"#);
        assert_eq!(plagaty_z_json(&j.unwrap())[0].jazyk.as_deref(), Some("ja"));
        let jazyky: Vec<String> = JAZYKY_PLAGATU.iter().map(|j| j.to_string()).collect();
        let (a, pole) = ziadost_api((false, 603), &jazyky, true, KLUC_V3);
        assert_eq!(
            a,
            format!(
                "https://api.themoviedb.org/3/movie/603?append_to_response=images&include_image_language=cs,sk,en\
                 &api_key={KLUC_V3}"
            )
        );
        assert_eq!(pole, None);
        let (a, pole) = ziadost_api((true, 1399), &["ja".to_string()], false, TOKEN_V4);
        assert_eq!(a, "https://api.themoviedb.org/3/tv/1399/images?include_image_language=ja");
        assert_eq!(pole, Some(format!("Bearer {TOKEN_V4}")));
        assert_eq!(adresa_plagatu_tmdb("/a.jpg", 30), "https://image.tmdb.org/t/p/w92/a.jpg");
        assert_eq!(adresa_plagatu_tmdb("/a.jpg", 160), "https://image.tmdb.org/t/p/w185/a.jpg");
        assert_eq!(adresa_plagatu_tmdb("/a.jpg", 240), "https://image.tmdb.org/t/p/w342/a.jpg");
        assert_eq!(adresa_plagatu_tmdb("/a.jpg", 900), "https://image.tmdb.org/t/p/original/a.jpg");
        let zj = s_jazykom(Ziadost { titul: titul_tmdb(false, "603"), ..z(0) });
        assert_eq!(zj.titul.as_deref(), Some("tmdb-jazyk:film:603"));
        assert_ne!(
            zj.pamat(),
            Ziadost { titul: titul_tmdb(false, "603"), ..z(0) }.pamat(),
            "iný kľúč pamäte"
        );
        assert_eq!(titul_jazyk("tmdb-jazyk:film:603"), Some((false, 603)));
        assert_eq!(titul_jazyk("tmdb-jazyk:tv:7"), Some((true, 7)));
        assert_eq!(titul_jazyk("tmdb:film:603"), None);
        assert_eq!(titul_jazyk("tmdb-jazyk:film:0"), None);
        let imdb = s_jazykom(Ziadost { titul: titul_imdb("tt0133093"), ..z(0) });
        assert_eq!(imdb.titul.as_deref(), Some("imdb:tt0133093"));
        assert_eq!(s_jazykom(z(0)).titul, None);
    }

    /// H64: pamäť výberu v skúške – register titulov v súbore (nový objekt = reštart procesu).
    struct PamatSkusky {
        subor: PathBuf,
        r: Mutex<crate::register_titulov::Register>,
    }

    impl PamatSkusky {
        fn nova(subor: &Path) -> Arc<PamatSkusky> {
            let t = fs::read_to_string(subor).unwrap_or_default();
            Arc::new(PamatSkusky {
                subor: subor.to_path_buf(),
                r: Mutex::new(crate::register_titulov::Register::z_textu(&t)),
            })
        }
    }

    impl PamatVyberu for Arc<PamatSkusky> {
        fn daj(&self, serial: bool, id: u64) -> (Option<PlagatTitulu>, Option<String>) {
            self.r.lock().unwrap().plagat_tmdb(serial, id)
        }

        fn zapamataj(&self, serial: bool, id: u64, plagat: PlagatTitulu, jazyk: Option<String>) {
            self.r.lock().unwrap().zapamataj_plagat(serial, id, plagat, jazyk, 20_000);
        }

        fn zabudni(&self, serial: bool, id: u64) {
            self.r.lock().unwrap().zabudni_plagat(serial, id);
        }

        fn uloz(&self) -> Option<String> {
            fs::write(&self.subor, self.r.lock().unwrap().text()).unwrap();
            Some("plagáty: register uložený (skúška)".into())
        }
    }

    /// H64: kľúč TMDB služby v skúške (dá sa zmeniť).
    type KlucSkusky = Arc<Mutex<Option<&'static str>>>;

    /// H64: služba (2 vlákna) s výberom jazyka a záznamom (záznam bez adries – `sluzba_so_zaznamom`).
    fn sluzba_s_jazykom(
        s: &Arc<Server>,
        kluc: &KlucSkusky,
        pamat: Arc<PamatSkusky>,
    ) -> (Plagaty, Arc<Mutex<Vec<String>>>) {
        let (pl, riadky) = sluzba_so_zaznamom(s, 2, Teplo::ziadne());
        let k = Arc::clone(kluc);
        let pl = pl.s_vyberom_jazyka(VyberJazyka {
            kluc: Box::new(move || {
                (*k.lock().unwrap()).and_then(|k| sklenik_korene::sledovanie::over_kluc_tmdb(k).ok())
            }),
            pamat: Box::new(pamat),
        });
        (pl, riadky)
    }

    /// H64: server s obrázkami aplikácie (`http://s/p{i}.png?sig=x{i}` – ako S3) a falošným API TMDB: film 603
    /// (bez textu, ru, en, sk, cs), japonský film 900 (ja, en), japonský 901 (ja, zh, bez textu), seriál 902 (ru,
    /// bez textu – originál anglický); všetky plagáty TMDB aj v šírkach w92 a w154.
    fn server_h64() -> Arc<Server> {
        let s = server(4, 0);
        let b = png(60, 90);
        let tituly: [((bool, u64), ApiTitul); 4] = [
            (
                (false, 603),
                (
                    Some("en"),
                    vec![
                        (None, "/null603.jpg", 9.9),
                        (Some("ru"), "/ru603.jpg", 9.0),
                        (Some("en"), "/en603.jpg", 7.0),
                        (Some("sk"), "/sk603.jpg", 2.0),
                        (Some("cs"), "/cs603.jpg", 1.0),
                    ],
                ),
            ),
            (
                (false, 900),
                (Some("ja"), vec![(Some("ja"), "/ja900.jpg", 9.0), (Some("en"), "/en900.jpg", 1.0)]),
            ),
            (
                (false, 901),
                (
                    Some("ja"),
                    vec![
                        (Some("ja"), "/ja901.jpg", 5.0),
                        (Some("zh"), "/zh901.jpg", 9.0),
                        (None, "/null901.jpg", 9.9),
                    ],
                ),
            ),
            ((true, 902), (Some("en"), vec![(Some("ru"), "/ru902.jpg", 9.0), (None, "/null902.jpg", 9.0)])),
        ];
        for (k, t) in tituly {
            for (_, c, _) in &t.1 {
                for w in ["w92", "w154"] {
                    s.obrazky.lock().unwrap().insert(format!("https://image.tmdb.org/t/p/{w}{c}"), b.clone());
                }
            }
            s.api.lock().unwrap().insert(k, t);
        }
        s
    }

    /// H64: žiadosti obrazovky: S3 titul 603 so známym TMDB id (vlastná adresa S3), IPTV 900 a Moje zoznamy 901
    /// (len neoverená adresa TMDB), S3 seriál 902, S3 film 999 (TMDB ho nepozná) a 603 ešte raz v inej šírke.
    fn ziadosti_h64() -> Vec<Ziadost> {
        let t = |i: usize, serial: bool, id: u64, adresa: &str, sirka: usize| Ziadost {
            kluc: format!("t{i}"),
            adresy: vec![adresa.to_string()],
            sirka,
            povolena: None,
            titul: titul_tmdb(serial, &id.to_string()),
        };
        vec![
            t(0, false, 603, "http://s/p0.png?sig=x0", 30),
            t(1, false, 900, "https://image.tmdb.org/t/p/w600_and_h900_bestv2/ja900.jpg", 30),
            t(2, false, 901, "https://image.tmdb.org/t/p/w342/zh901.jpg", 30),
            t(3, true, 902, "http://s/p3.png?sig=x3", 30),
            t(4, false, 999, "http://s/p2.png?sig=x2", 30),
            t(5, false, 603, "http://s/p0.png?sig=x0", 120),
        ]
    }

    /// **H64:** s kľúčom – plagát podľa jazyka: S3 titul s TMDB id → plagát TMDB `cs` (nie originál S3), japonský
    /// film ja + en → en, ja + zh → ja (dve otázky), bez vhodného → adresa aplikácie (S3); neoverené adresy TMDB sa
    /// nesťahujú; jedna otázka na titul aj pri dvoch šírkach naraz; po reštarte (register) žiadna otázka; bez kľúča
    /// ako pred H64. Kľúč ani adresy nie sú v zázname.
    #[test]
    fn h64_vyber_jazyka_jedna_otazka_na_titul_aj_po_restarte() {
        let dir = priecinok("h64-register");
        fs::create_dir_all(&dir).unwrap();
        let subor = dir.join("TITULY.TXT");
        let s = server_h64();
        let kluc: KlucSkusky = Arc::new(Mutex::new(Some(KLUC_V3)));
        let (pl, riadky) = sluzba_s_jazykom(&s, &kluc, PamatSkusky::nova(&subor));
        let (d, rx) = kanal();
        pl.nastav("s3", d.clone(), ziadosti_h64());
        let mut k = prijmi(&rx, 6);
        k.sort();
        assert_eq!(k, ["t0", "t1", "t2", "t3", "t4", "t5"]);
        let r = cakaj_riadok(&riadky, "jazyk TMDB");
        assert!(
            r.contains("jazyk TMDB: otázky API 6 – cs 1, sk 0, en 1, originál 1, bez vhodného 2; z registra"),
            "{r}"
        );
        cakaj_riadok(&riadky, "register uložený");
        // API: 603, 900, 902 a 999 raz, 901 dvakrát (originál ja mimo cs/sk/en); nikdy `null`
        let api = s.api_ziadosti.lock().unwrap().clone();
        assert_eq!(api.len(), 6, "{api:?}");
        assert_eq!(
            api.iter().filter(|a| a.contains("/movie/603")).count(),
            1,
            "jedna otázka aj pri dvoch šírkach"
        );
        assert!(api.iter().all(|a| !a.contains("null")), "{api:?}");
        assert_eq!(api.iter().filter(|a| a.contains("include_image_language=cs,sk,en&")).count(), 5);
        assert!(api.iter().any(|a| a.contains("/movie/901/images?include_image_language=ja&")), "{api:?}");
        // obrázky: vybrané plagáty TMDB v najmenšej šírke; S3 len pri titule bez vhodného; neoverené TMDB nikdy
        let obr = s.ziadosti.lock().unwrap().clone();
        for a in [
            "https://image.tmdb.org/t/p/w92/cs603.jpg",
            "https://image.tmdb.org/t/p/w154/cs603.jpg",
            "https://image.tmdb.org/t/p/w92/en900.jpg",
            "https://image.tmdb.org/t/p/w92/ja901.jpg",
            "http://s/p3.png?sig=x3",
            "http://s/p2.png?sig=x2",
        ] {
            assert!(obr.iter().any(|x| x == a), "{a}: {obr:?}");
        }
        assert_eq!(obr.len(), 6, "{obr:?}");
        for zle in ["p0.png", "ru", "zh", "null", "ja900", "w600", "w342"] {
            assert!(obr.iter().all(|x| !x.contains(zle)), "{zle}: {obr:?}");
        }
        // register na karte: výber, jazyk, žiadny vhodný
        let t = fs::read_to_string(&subor).unwrap();
        for c in ["\ten\tcs:/cs603.jpg\t", "\tja\ten:/en900.jpg\t", "\tja\tja:/ja901.jpg\t", "\ten\tziadny:"]
        {
            assert!(t.contains(c), "{c}: {t}");
        }
        pl.skonci();
        // reštart: nová služba, register zo súboru – žiadna otázka na API, rovno vybrané plagáty
        let (pl, riadky) = sluzba_s_jazykom(&s, &kluc, PamatSkusky::nova(&subor));
        let (d, rx) = kanal();
        pl.nastav("s3", d, ziadosti_h64());
        assert_eq!(prijmi(&rx, 6).len(), 6);
        let r = cakaj_riadok(&riadky, "jazyk TMDB");
        assert!(
            r.contains("otázky API 0 – cs 0, sk 0, en 0, originál 0, bez vhodného 0; z registra 6"),
            "{r}"
        );
        assert_eq!(s.api_ziadosti.lock().unwrap().len(), 6, "po reštarte bez otázky");
        let obr2 = s.ziadosti.lock().unwrap()[6..].to_vec();
        assert!(obr2.iter().all(|x| obr.contains(x)), "tie isté overené adresy: {obr2:?}");
        pl.skonci();
        // bez kľúča: ako pred H64 – adresy aplikácie (aj neoverené TMDB), bez API
        *kluc.lock().unwrap() = None;
        let (pl, riadky) = sluzba_s_jazykom(&s, &kluc, PamatSkusky::nova(&subor));
        let (d, rx) = kanal();
        pl.nastav("s3", d, ziadosti_h64());
        assert_eq!(prijmi(&rx, 6).len(), 6);
        let r = cakaj_riadok(&riadky, "plagáty:");
        assert!(!r.contains("jazyk TMDB"), "{r}");
        assert_eq!(s.api_ziadosti.lock().unwrap().len(), 6);
        let obr3 = s.ziadosti.lock().unwrap().clone();
        assert!(obr3.iter().any(|x| x == "https://image.tmdb.org/t/p/w92/ja900.jpg"), "{obr3:?}");
        assert!(obr3.iter().any(|x| x == "http://s/p0.png?sig=x0"), "{obr3:?}");
        pl.skonci();
        for r in riadky.lock().unwrap().iter() {
            assert!(!r.contains(KLUC_V3), "{r}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    /// **H64:** predčítanie sa API nepýta (a nič nestiahne), titul na obrazovke áno; token v4 ide v poli
    /// `Authorization`; API žiada odstup (429) → plagát aplikácie len do RAM a nabudúce znova; kľúč odmietnutý (401)
    /// → raz do záznamu a ďalej ako pred H64 (bez otázok), kým nepríde iný kľúč.
    #[test]
    fn h64_predcitanie_bez_api_odstup_a_odmietnuty_kluc() {
        let dir = priecinok("h64-predcitanie");
        fs::create_dir_all(&dir).unwrap();
        let subor = dir.join("TITULY.TXT");
        let s = server_h64();
        let kluc: KlucSkusky = Arc::new(Mutex::new(Some(TOKEN_V4)));
        let (pl, riadky) = sluzba_s_jazykom(&s, &kluc, PamatSkusky::nova(&subor));
        let z0 = ziadosti_h64().remove(0);
        pl.predcitaj("s3", Druh::Plagat, vec![z0.clone()]);
        let od = Instant::now();
        loop {
            let necinna = {
                let st = pl.v.stav();
                st.pracuje == 0 && st.predcitanie.is_empty()
            };
            if necinna {
                break;
            }
            assert!(od.elapsed() < Duration::from_secs(30));
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(50));
        assert!(s.api_ziadosti.lock().unwrap().is_empty() && s.ziadosti.lock().unwrap().is_empty());
        // na obrazovke: otázka s tokenom v4 (nie v adrese)
        let (d, rx) = kanal();
        pl.nastav("s3", d.clone(), vec![z0.clone()]);
        assert_eq!(prijmi(&rx, 1), ["t0"]);
        assert!(
            s.api_ziadosti.lock().unwrap().iter().all(|a| !a.contains(TOKEN_V4) && !a.contains("api_key"))
        );
        assert_eq!(s.ziadosti.lock().unwrap().as_slice(), ["https://image.tmdb.org/t/p/w92/cs603.jpg"]);
        // 429: plagát aplikácie (S3) len do RAM, výber sa nezapíše
        s.api_stav.store(429, Ordering::SeqCst);
        let z3 = ziadosti_h64().remove(3);
        pl.nastav("s3", d.clone(), vec![z3.clone()]);
        assert_eq!(prijmi(&rx, 1), ["t3"]);
        cakaj_riadok(&riadky, "žiada odstup (HTTP 429)");
        cakaj_riadok(&riadky, "API nejde 1");
        assert_eq!(PamatSkusky::nova(&subor).daj(true, 902), (None, None), "nezapísané");
        assert!(s.ziadosti.lock().unwrap().iter().any(|a| a == "http://s/p3.png?sig=x3"));
        // 401: kľúč odmietnutý – raz do záznamu, potom bez otázok (kľúče pamäte ako pred H64)
        s.api_stav.store(0, Ordering::SeqCst);
        *kluc.lock().unwrap() = Some("ffffffffffffffffffffffffffffffff");
        let z4 = ziadosti_h64().remove(4);
        pl.nastav("s3", d.clone(), vec![z4]);
        assert_eq!(prijmi(&rx, 1), ["t4"]);
        cakaj_riadok(&riadky, "API TMDB kľúč odmietlo (HTTP 401)");
        let n = s.api_ziadosti.lock().unwrap().len();
        assert!(!pl.jazyk_aktivny(Druh::Plagat));
        let z1 = ziadosti_h64().remove(1);
        pl.nastav("s3", d.clone(), vec![z1]);
        assert_eq!(prijmi(&rx, 1), ["t1"]);
        assert_eq!(s.api_ziadosti.lock().unwrap().len(), n, "odmietnutý kľúč sa už nepýta");
        // nový kľúč – výber jazyka znova
        *kluc.lock().unwrap() = Some(KLUC_V3);
        assert!(pl.jazyk_aktivny(Druh::Plagat));
        pl.skonci();
        for r in riadky.lock().unwrap().iter() {
            assert!(!r.contains(TOKEN_V4) && !r.contains("ffffffff"), "{r}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    /// H64: syntetický „plagát“ `w × h` (nikdy obrázok vlastníka): hladký prechod, šum (zrno), svetlé a tmavé pásy
    /// ako písmo názvu a ostré hrany – JPEG s kvalitou `q`.
    fn synteticky_plagat(w: usize, h: usize, q: u8) -> Vec<u8> {
        orchidea_formaty::jpeg::zapis(
            &synteticky_obraz(w, h),
            &orchidea_formaty::jpeg::NastavenieJpeg { kvalita: q, ..Default::default() },
        )
        .unwrap()
    }

    /// Syntetický plagát `w × h` (prechody, „písmo“ názvu, šum) – H72: aj na iné nastavenia JPEG.
    fn synteticky_obraz(w: usize, h: usize) -> Obraz {
        let mut x: u64 = 0x2545_f491_4f6c_dd1d;
        let mut sum = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x % 41) as i32 - 20
        };
        let v: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                let (c, r) = (i % w, i / w);
                let (fx, fy) = (c as f64 / w as f64, r as f64 / h as f64);
                let mut px = [
                    (40.0 + 150.0 * fy + 40.0 * (fx * 9.0).sin()) as i32,
                    (30.0 + 90.0 * (1.0 - fy) + 30.0 * (fy * 13.0).cos()) as i32,
                    (70.0 + 120.0 * fx * fy) as i32,
                ];
                // „písmo“ názvu dole a hore: pruhy znakov
                let pismo =
                    (fy > 0.78 && fy < 0.86 || fy > 0.06 && fy < 0.1) && (c * 12 / w).is_multiple_of(2);
                if pismo && c % 9 < 6 && r % 7 < 5 {
                    px = [240, 236, 220];
                }
                let n = sum();
                px.map(|p| (p + n).clamp(0, 255) as u8)
            })
            .collect();
        Obraz::novy(w, h, Model::Rgb, false, Vzorky::U8(v)).unwrap()
    }

    /// H72 (meranie): zväčšenie bilineárne v sRGB na `w × h` (návrh „1/8 a lacné zväčšenie“).
    fn zvacsi_bilinearne(p: &Plagat, w: usize, h: usize) -> Plagat {
        let mut body = Vec::with_capacity(w * h);
        for y in 0..h {
            let sy = ((y as f32 + 0.5) * p.h as f32 / h as f32 - 0.5).clamp(0.0, (p.h - 1) as f32);
            let (y0, fy) = (sy as usize, sy.fract());
            let y1 = (y0 + 1).min(p.h - 1);
            for x in 0..w {
                let sx = ((x as f32 + 0.5) * p.w as f32 / w as f32 - 0.5).clamp(0.0, (p.w - 1) as f32);
                let (x0, fx) = (sx as usize, sx.fract());
                let x1 = (x0 + 1).min(p.w - 1);
                let k = |b: u32, s: u32| ((b >> s) & 0xFF) as f32;
                let mut bod = 0u32;
                for s in [16, 8, 0] {
                    let a = k(p.body[y0 * p.w + x0], s) * (1.0 - fx) + k(p.body[y0 * p.w + x1], s) * fx;
                    let b = k(p.body[y1 * p.w + x0], s) * (1.0 - fx) + k(p.body[y1 * p.w + x1], s) * fx;
                    bod |= ((a * (1.0 - fy) + b * fy).round().clamp(0.0, 255.0) as u32) << s;
                }
                body.push(bod);
            }
        }
        Plagat { body, w, h }
    }

    /// **Meranie H72** (ručne: `cargo test -p sklenik-klic --bin klic h72_meranie_retazca -- --ignored --nocapture`,
    /// hrubý model A55: `taskset -c 0`): originál S3 1000 × 1500 q90 (4:4:4, 4:2:0, 4:2:0 progresívny) → karta 240 –
    /// entropické dekódovanie, dekódovanie so zmenšením v DCT 1/4, plošné zmenšenie, PSNR voči celému dekódovaniu
    /// a plošnému zmenšeniu; návrh 1/8 + bilineárne zväčšenie (čas, PSNR); súbor na karte (JPEG q90 – kódovanie,
    /// čítanie) proti surovým bodom. Najlepší z 15 behov, jedno vlákno.
    #[test]
    #[ignore]
    fn h72_meranie_retazca() {
        use orchidea_formaty::jpeg::{self, NastavenieJpeg, Podvzorkovanie};
        let najlepsi = |f: &mut dyn FnMut()| {
            orchidea_jadro::paralel::v_jednom_vlakne(|| {
                (0..15)
                    .map(|_| {
                        let t = Instant::now();
                        f();
                        t.elapsed()
                    })
                    .min()
                    .unwrap()
            })
        };
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        let o = synteticky_obraz(1000, 1500);
        let mut plagat_420 = None;
        for (meno, pv, progresivny) in [
            ("4:4:4", Podvzorkovanie::S444, false),
            ("4:2:0", Podvzorkovanie::S420, false),
            ("4:2:0 progresívny", Podvzorkovanie::S420, true),
        ] {
            let b =
                jpeg::zapis(&o, &NastavenieJpeg { kvalita: 90, podvzorkovanie: pv, progresivny }).unwrap();
            let cele = jpeg::citaj(&b, &limity()).unwrap();
            let cele = na_body(&orchidea_formaty::nahlad::na_zobrazenie(cele).unwrap()).unwrap();
            let referencia = zmensi_plosne(&cele, 240);
            let entropia = najlepsi(&mut || {
                jpeg::citaj_koeficienty(&b, &limity()).unwrap();
            });
            let mut casti = (Duration::MAX, Duration::MAX);
            let spolu = najlepsi(&mut || {
                let (_, (d, z)) = dekoduj_s_casmi(&b, 240).unwrap();
                casti = (casti.0.min(d), casti.1.min(z));
            });
            let dnes = dekoduj(&b, 240).unwrap();
            let mut osmina = None;
            let t8 = najlepsi(&mut || {
                let m = jpeg::citaj_zmensene(&b, &limity(), 8).unwrap();
                let p = na_body(&orchidea_formaty::nahlad::na_zobrazenie(m).unwrap()).unwrap();
                osmina = Some(zvacsi_bilinearne(&p, referencia.w, referencia.h));
            });
            let osmina = osmina.unwrap();
            println!(
                "originál {meno}: {} kB; entropické dekódovanie {:.1} ms; dnes 1/4 + plošné {:.1} ms (dekódovanie {:.1}, \
                 zmenšenie {:.1}), PSNR {:.1} dB; 1/8 + bilineárne {:.1} ms, PSNR {:.1} dB",
                b.len() / 1024,
                ms(entropia),
                ms(spolu),
                ms(casti.0),
                ms(casti.1),
                psnr(&dnes, &referencia),
                ms(t8),
                psnr(&osmina, &referencia)
            );
            if pv == Podvzorkovanie::S420 && !progresivny {
                plagat_420 = Some(dnes);
            }
        }
        // súbor na karte: JPEG q90 (dnes) proti surovým bodom RGB (čítanie zo súboru v pamäti – bez karty)
        let p = plagat_420.unwrap();
        let kodovanie = najlepsi(&mut || {
            na_jpeg(&p).unwrap();
        });
        let j = na_jpeg(&p).unwrap();
        let citanie = najlepsi(&mut || {
            dekoduj(&j, p.w).unwrap();
        });
        let surove: Vec<u8> =
            p.body.iter().flat_map(|b| [(b >> 16) as u8, (b >> 8) as u8, *b as u8]).collect();
        let z_surovych = najlepsi(&mut || {
            let body: Vec<u32> = surove
                .chunks_exact(3)
                .map(|c| (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32)
                .collect();
            assert_eq!(body.len(), p.body.len());
        });
        println!(
            "karta {} × {}: JPEG q90 {} kB, kódovanie {:.1} ms, čítanie (dekódovanie) {:.2} ms; surové RGB {} kB \
             (RGB565 {} kB), prevod na body {:.2} ms",
            p.w,
            p.h,
            j.len() / 1024,
            ms(kodovanie),
            ms(citanie),
            surove.len() / 1024,
            p.body.len() * 2 / 1024,
            ms(z_surovych)
        );
    }

    /// H64: PSNR (dB) dvoch plagátov rovnakého rozmeru.
    fn psnr(a: &Plagat, b: &Plagat) -> f64 {
        let se: f64 = a
            .body
            .iter()
            .zip(&b.body)
            .map(|(x, y)| {
                (0..3)
                    .map(|i| ((x >> (8 * i) & 0xFF) as f64 - (y >> (8 * i) & 0xFF) as f64).powi(2))
                    .sum::<f64>()
            })
            .sum();
        let mse = se / (a.body.len() as f64 * 3.0);
        if mse == 0.0 { 99.0 } else { 10.0 * (255.0f64 * 255.0 / mse).log10() }
    }

    /// **Meranie H64** (ručne: `cargo test -p sklenik-klic h64_meranie -- --ignored --nocapture`): syntetické
    /// plagáty – (1) zdroj zo siete: originál S3 1000 × 1500 q90 a TMDB w185/w342 – bajty, dekódovanie na kartu 240 a
    /// 160 bodov; (2) súbor na karte pri kvalite 75–90: bajty, kódovanie, čítanie z karty (dekódovanie), PSNR voči
    /// nezakódovanému. Najlepší z 15 behov, jedno vlákno.
    #[test]
    #[ignore]
    fn h64_meranie_kvality_karty() {
        let najlepsi = |f: &mut dyn FnMut()| {
            orchidea_jadro::paralel::v_jednom_vlakne(|| {
                (0..15)
                    .map(|_| {
                        let t = Instant::now();
                        f();
                        t.elapsed().as_secs_f64() * 1000.0
                    })
                    .fold(f64::MAX, f64::min)
            })
        };
        for (meno, w, h, q) in
            [("S3 folder.jpg", 1000, 1500, 90), ("TMDB w342", 342, 513, 85), ("TMDB w185", 185, 278, 85)]
        {
            let b = synteticky_plagat(w, h, q);
            for sirka in [240, 160] {
                let t = najlepsi(&mut || {
                    std::hint::black_box(dekoduj(&b, sirka));
                });
                println!(
                    "zdroj {meno:14} {:4} kB → {sirka}: dekódovanie a zmenšenie {t:5.1} ms",
                    b.len() / 1024
                );
            }
        }
        let p = dekoduj(&synteticky_plagat(342, 513, 85), 240).unwrap();
        for q in [75u8, 80, 85, 90] {
            let n = orchidea_formaty::jpeg::NastavenieJpeg { kvalita: q, ..Default::default() };
            let kod = || {
                let v: Vec<u8> =
                    p.body.iter().flat_map(|b| [(b >> 16) as u8, (b >> 8) as u8, *b as u8]).collect();
                let o = Obraz::novy(p.w, p.h, Model::Rgb, false, Vzorky::U8(v)).unwrap();
                orchidea_formaty::jpeg::zapis(&o, &n).unwrap()
            };
            let karta = kod();
            let t_kod = najlepsi(&mut || {
                std::hint::black_box(kod());
            });
            let t_cit = najlepsi(&mut || {
                std::hint::black_box(dekoduj(&karta, 240));
            });
            let spat = dekoduj(&karta, 240).unwrap();
            println!(
                "karta q{q}: {:5.1} kB, kódovanie {t_kod:4.1} ms, čítanie (dekódovanie) {t_cit:4.1} ms, PSNR {:4.1} dB",
                karta.len() as f64 / 1024.0,
                psnr(&p, &spat)
            );
        }
    }

    // ------------------------------------------------------------------------------------------------- H65

    #[test]
    fn limit_ram_podla_pamate_krabicky() {
        // falošný `/proc/meminfo` – RPi 3 B+ (1 GB), 4 GB (X96 Max Plus, Odroid C4, RPi 400), RPi 5 8 GB, 16 GB
        let mi = |kb: u64| {
            format!("MemTotal:       {kb} kB\nMemFree:          1000 kB\nMemAvailable:    2000 kB\n")
        };
        assert_eq!(pamat_z_meminfo(&mi(927_232)), Some(927_232 * 1024));
        for zle in ["", "MemFree: 1 kB\n", "MemTotal: x kB\n", "MemTotal: 12 MB\n"] {
            assert_eq!(pamat_z_meminfo(zle), None, "{zle}");
        }
        // 1 GB: 3 % = 27 MiB < 32 MiB → 32 MiB a logá 8 MiB (ako pred H65)
        let b1 = pamat_z_meminfo(&mi(927_232));
        assert_eq!(limity_ram(b1), (32 << 20, 8 << 20));
        assert_eq!(
            opis_ram(b1),
            "plagáty: RAM 32 MiB (3 % z 0,8 GiB pamäte, aspoň 32 MiB; ≈ 97 plagátov 240 × 360), logá 8 MiB"
        );
        // 4 GB (MemTotal ≈ 3,9 GB): presne 3 %, logá 1/8
        let b4 = pamat_z_meminfo(&mi(3_884_000)).unwrap();
        let (r4, l4) = limity_ram(Some(b4));
        assert_eq!(r4 as u64, b4 / 100 * 3);
        assert_eq!(l4, r4 / 8);
        assert_eq!(
            opis_ram(Some(b4)),
            "plagáty: RAM 113 MiB (3 % z 3,7 GiB pamäte; ≈ 345 plagátov 240 × 360), logá 14 MiB"
        );
        // 8 GB: ≈ 236 MiB – ešte pod hranicou 256 MiB
        let (r8, l8) = limity_ram(pamat_z_meminfo(&mi(8_052_000)));
        assert_eq!((r8 >> 20, l8 >> 20), (235, 29));
        // 16 GB: najviac 256 MiB, logá najviac 32 MiB
        assert_eq!(limity_ram(Some(16 << 30)), (RAM_NAJVIAC, RAM_LOG_NAJVIAC));
        assert!(opis_ram(Some(16 << 30)).contains("(3 % z 16,0 GiB pamäte, najviac 256 MiB; ≈ 776 plagátov"));
        // pamäť neznáma – ako pred H65
        assert_eq!(limity_ram(None), (NAJVIAC_RAM, NAJVIAC_RAM_LOG));
        assert_eq!(limity_ram(Some(0)), (NAJVIAC_RAM, NAJVIAC_RAM_LOG));
        assert!(opis_ram(None).contains("pamäť krabičky neznáma"));
        // plagát 240 × 360 v RAM; vopred zo zoznamu štvrtina RAM, rozohriatie polovica (v plagátoch)
        assert_eq!(PLAGAT_BAJTOV, 345_600);
        assert_eq!(
            (najviac_vopred(32 << 20, VOPRED_ZOZNAM), najviac_vopred(32 << 20, VOPRED_ROZOHRIATIE)),
            (24, 48)
        );
        assert_eq!((najviac_vopred(r4, VOPRED_ZOZNAM), najviac_vopred(r4, VOPRED_ROZOHRIATIE)), (48, 172));
        assert_eq!(najviac_vopred(RAM_NAJVIAC, VOPRED_ROZOHRIATIE), 256);
        // služba krabičky: limit RAM podľa pamäte (karta – limity karty ako doteraz)
        let s = server(0, 0);
        let s2 = Arc::clone(&s);
        let pl = Plagaty::s_kartou(
            1,
            Arc::new(move || Box::new(StahovacServera::novy(Arc::clone(&s2))) as Box<dyn Stahovac>),
            None,
            Box::new(|_| {}),
            Teplo::ziadne(),
            Some(b4),
        );
        assert_eq!((pl.v.limity.ram, pl.v.limity.ram_log, pl.v.limity.karta), (r4, l4, NAJVIAC_KARTA));
        pl.skonci();
    }

    /// H65: služba s kartou, záznamom a krátkym pokojom (skúška).
    fn sluzba_h65(
        s: &Arc<Server>,
        karta: KartaPlagatov,
        limity: LimityPamate,
        teplo: Teplo,
        pokoj: Duration,
    ) -> (Plagaty, Arc<Mutex<Vec<String>>>) {
        let riadky = Arc::new(Mutex::new(Vec::new()));
        let (s2, r2) = (Arc::clone(s), Arc::clone(&riadky));
        let pl = Plagaty::s_limitmi(
            1,
            Arc::new(move || Box::new(StahovacServera::novy(Arc::clone(&s2))) as Box<dyn Stahovac>),
            Some(karta),
            Box::new(move |r| {
                assert!(!r.contains("http") && !r.contains("://"), "{r}");
                r2.lock().unwrap().push(r);
            }),
            limity,
            teplo,
        );
        pl.v.stav().pokoj = pokoj;
        (pl, riadky)
    }

    /// H65: prvý beh – plagáty `ziadosti` zo siete na kartu (skupina `skupina`, otvorená = úvod).
    fn na_kartu(s: &Arc<Server>, dir: &Path, skupina: Skupina, otvorena: bool, ziadosti: Vec<Ziadost>) {
        let (pl, _) = sluzba_s_kartou(s, karta_skusky(dir), limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG));
        if otvorena {
            pl.otvorena(skupina);
        }
        let n = citaj_index(dir, false).len() + ziadosti.len();
        let (d, rx) = kanal();
        let k = ziadosti.len();
        pl.nastav(skupina, d, ziadosti);
        prijmi(&rx, k);
        // súbory, stav a údržba karty (prvý beh ju má vždy) – ďalší beh už údržbu nepotrebuje
        let od = Instant::now();
        while citaj_index(dir, false).len() < n
            || !fs::read_to_string(dir.join(SUBOR_STAVU)).is_ok_and(|t| t.contains("udrzba "))
            || !pl.v.stav().karta.na_zapis.is_empty()
            || !pl.v.stav().karta.na_kodovanie.is_empty()
        {
            assert!(od.elapsed() < Duration::from_secs(30));
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(50));
        pl.skonci();
    }

    /// H65: čaká, kým z karty vopred nie je hotové (fronta vopred prázdna a nič nebeží).
    fn cakaj_vopred(pl: &Plagaty) {
        let od = Instant::now();
        loop {
            {
                let s = pl.v.stav();
                let hotovo = s.vopred.is_empty()
                    && s.rozohriatie.is_none()
                    && s.pracuje == 0
                    && s.fronta.is_empty()
                    && s.predcitanie.is_empty();
                if hotovo {
                    return;
                }
            }
            assert!(od.elapsed() < Duration::from_secs(30), "{pl:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// H65: plagát žiadosti `i` je v RAM (pod kľúčom pamäte).
    fn v_ram(pl: &Plagaty, i: usize) -> bool {
        pl.v.stav().ram.ma(&z(i).pamat())
    }

    /// H65: všetky doručenia, ktoré už prišli (bez čakania).
    fn hned(rx: &std::sync::mpsc::Receiver<(String, Plagat)>) -> Vec<String> {
        rx.try_iter().map(|(k, _)| k).collect()
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá dočasný priečinok")]
    fn vopred_z_karty_pri_pokoji_len_z_karty_a_potom_hned_z_ram() {
        let dir = priecinok("h65-vopred");
        let s = server(40, 0);
        na_kartu(&s, &dir, "a", false, (0..30).map(z).collect());
        let n = s.ziadosti.lock().unwrap().len();
        let lim = limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG);
        let (pl, riadky) =
            sluzba_h65(&s, karta_skusky(&dir), lim, Teplo::ziadne(), Duration::from_millis(400));
        let (d, rx) = kanal();
        pl.nastav("a", d.clone(), (0..2).map(z).collect());
        prijmi(&rx, 2);
        // susedné rady: prvých 12 ako H58 (karta – inak by šla sieť), ďalšie len z karty (30–39 na karte nie sú)
        pl.klaves();
        pl.predcitaj("a", Druh::Plagat, (2..40).map(z).collect());
        assert_eq!(pl.v.stav().vopred.len(), 16, "len tie, ktoré sú na karte (zoznam súborov už známy)");
        // kým chodia klávesy, z karty vopred nič
        let od = Instant::now();
        while od.elapsed() < Duration::from_millis(600) {
            pl.klaves();
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(pl.v.stav().vopred.len(), 16, "pri klávesoch nič vopred");
        assert!((14..30).all(|i| !v_ram(&pl, i)));
        // pokoj: vopred z karty – všetky, ktoré na karte sú; zo siete nič
        cakaj_vopred(&pl);
        assert!((2..30).all(|i| v_ram(&pl, i)));
        assert!((30..40).all(|i| !v_ram(&pl, i)));
        assert_eq!(s.ziadosti.lock().unwrap().len(), n, "vopred nikdy zo siete");
        let r = cakaj_riadok(&riadky, "z karty vopred do RAM 16");
        assert!(r.contains("vopred ") && r.contains("rozpis ms"), "{r}");
        // obrazovka sa posunula: plagáty z RAM bez čakania (v tomto vlákne), 30 zo siete
        pl.nastav("a", d, (2..31).map(z).collect());
        assert_eq!(hned(&rx), (2..30).map(|i| format!("k{i}")).collect::<Vec<_>>());
        assert_eq!(prijmi(&rx, 1), ["k30"]);
        let r = cakaj_riadok(&riadky, "plagáty: 29 ks");
        assert!(r.contains("(z RAM 0, z karty 28 (z toho vopred 28), zo siete 1)"), "{r}");
        // druhýkrát už bežne z RAM
        let (d2, rx2) = kanal();
        pl.nastav("b", d2, (2..4).map(z).collect());
        assert_eq!(hned(&rx2).len(), 2);
        assert_eq!(pl.v.stav().stat.ram, 2);
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
    }

    /// H65: karta, ktorá pri každom pripojení zavolá háčik (skúška: kláves práve vtedy, keď sa vopred pripojí).
    struct KartaSHacikom(PathBuf, Arc<dyn Fn() + Send + Sync>);

    impl MiestoS3 for KartaSHacikom {
        fn otvor(&self) -> io::Result<crate::s3::Otvorene> {
            (self.1)();
            crate::s3::Priecinok(self.0.clone()).otvor()
        }
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá dočasný priečinok")]
    fn vopred_preruseny_klavesom_a_v_teple_nic() {
        let dir = priecinok("h65-klaves");
        let s = server(30, 0);
        na_kartu(&s, &dir, "a", false, (0..20).map(z).collect());
        let n = s.ziadosti.lock().unwrap().len();
        // háčik: po zapnutí pri najbližšom pripojení stlačí kláves a zapíše, koľko je v RAM
        let sluzba: Arc<Mutex<Option<Plagaty>>> = Arc::new(Mutex::new(None));
        let zapnuty = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let v_ram_pri_pripojeni = Arc::new(Mutex::new(Vec::new()));
        let hacik = {
            let (sluzba, zapnuty, zapis) =
                (Arc::clone(&sluzba), Arc::clone(&zapnuty), Arc::clone(&v_ram_pri_pripojeni));
            Arc::new(move || {
                let Some(pl) = sluzba.lock().unwrap().clone() else { return };
                zapis.lock().unwrap().push(pl.v.stav().ram.mapa.len());
                if zapnuty.swap(false, Ordering::SeqCst) {
                    pl.klaves();
                }
            })
        };
        let karta =
            KartaPlagatov { miesto: Box::new(KartaSHacikom(dir.clone(), hacik)), ..karta_skusky(&dir) };
        let lim = limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG);
        let (pl, riadky) = sluzba_h65(&s, karta, lim, Teplo::ziadne(), Duration::from_millis(300));
        *sluzba.lock().unwrap() = Some(pl.clone());
        // klávesy, kým H58 (prvých 12) nie je hotové; potom háčik a pokoj
        pl.klaves();
        pl.predcitaj("a", Druh::Plagat, (0..20).map(z).collect());
        let od = Instant::now();
        loop {
            pl.klaves();
            {
                let s = pl.v.stav();
                if s.ram.mapa.len() >= 12
                    && s.pracuje == 0
                    && s.predcitanie.is_empty()
                    && !s.karta.udrzba_caka
                {
                    break;
                }
            }
            assert!(od.elapsed() < Duration::from_secs(30), "{pl:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
        cakaj_riadok(&riadky, "predčítané 12");
        pl.klaves();
        assert_eq!(pl.v.stav().vopred.len(), 8);
        let pred = v_ram_pri_pripojeni.lock().unwrap().len();
        zapnuty.store(true, Ordering::SeqCst);
        cakaj_vopred(&pl);
        // 1. pripojenie vopred: kláves – nič neprečítané (v RAM ostalo 12); 2. po ďalšom pokoji všetky
        let pri = v_ram_pri_pripojeni.lock().unwrap()[pred..].to_vec();
        assert_eq!(pri, [12, 12], "prerušené hneď, potom zvyšok");
        assert!((0..20).all(|i| v_ram(&pl, i)));
        assert_eq!(s.ziadosti.lock().unwrap().len(), n);
        pl.skonci();
        // v teple (pod cieľom strážcu menej ako 3 °C): vopred nie, nič zo siete; H194: predčítanie H58 z karty áno
        // (lacné – vlastník 10. 12. 18:20 na 02), predtým ani to
        let teplo = Teplo { citaj: Box::new(|| Some(53.0)), ciel: 55.0 };
        let (pl, riadky) = sluzba_h65(&s, karta_skusky(&dir), lim, teplo, Duration::ZERO);
        let (d, rx) = kanal();
        pl.nastav("a", d.clone(), vec![z(0)]);
        prijmi(&rx, 1);
        cakaj_riadok(&riadky, "plagáty: 1 ks");
        pl.predcitaj("a", Druh::Plagat, (1..20).map(z).collect());
        cakaj_vopred(&pl);
        let v_ram_n = (1..20).filter(|&i| v_ram(&pl, i)).count();
        assert!((1..=12).contains(&v_ram_n), "predčítanie z karty, vopred nie: {v_ram_n}");
        pl.nastav("a", d, vec![z(1)]);
        prijmi(&rx, 1);
        let r = cakaj_riadok(&riadky, "vopred zahodené v teple 7");
        assert!(!r.contains("z karty vopred do RAM"), "{r}");
        assert_eq!(s.ziadosti.lock().unwrap().len(), n);
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá dočasný priečinok")]
    fn vopred_nezahlti_ram() {
        let dir = priecinok("h65-ram");
        let s = server(40, 0);
        na_kartu(&s, &dir, "a", false, (0..40).map(z).collect());
        // RAM na 10 plagátov skúšky (30 × 45): vopred zo zoznamu najviac 8 (spodná hranica), LRU drží limit
        let jeden = 30 * 45 * 4;
        let lim = LimityPamate { ram: 10 * jeden, ..limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG) };
        let (pl, _) = sluzba_h65(&s, karta_skusky(&dir), lim, Teplo::ziadne(), Duration::ZERO);
        let (d, rx) = kanal();
        pl.nastav("a", d, (0..4).map(z).collect());
        prijmi(&rx, 4);
        pl.predcitaj("a", Druh::Plagat, (4..40).map(z).collect());
        assert_eq!(pl.v.stav().vopred.len(), najviac_vopred(lim.ram, VOPRED_ZOZNAM));
        assert_eq!(najviac_vopred(lim.ram, VOPRED_ZOZNAM), 8);
        cakaj_vopred(&pl);
        let st = pl.v.stav();
        assert!(st.ram.bajtov <= lim.ram, "{} > {}", st.ram.bajtov, lim.ram);
        assert_eq!(st.ram.mapa.len(), 10);
        // najnovšie (posledné vopred) ostali, najstaršie (viditeľné spred chvíle) LRU vytlačilo
        assert!(st.ram.ma(&z(23).pamat()) && !st.ram.ma(&z(0).pamat()));
        assert!(st.ram.vopred.len() <= 10);
        drop(st);
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá dočasný priečinok")]
    fn vopred_nie_pocas_filmu() {
        let dir = priecinok("h65-film");
        let s = server(20, 0);
        na_kartu(&s, &dir, "a", false, (0..20).map(z).collect());
        let lim = limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG);
        let (pl, _) = sluzba_h65(&s, karta_skusky(&dir), lim, Teplo::ziadne(), Duration::ZERO);
        // obrazovku má prehrávač: H58 (prvých 12) áno, z karty vopred nič – zoznam počká
        pl.obrazovka(false);
        pl.predcitaj("a", Druh::Plagat, (0..20).map(z).collect());
        let od = Instant::now();
        while {
            let s = pl.v.stav();
            s.ram.mapa.len() < 12 || s.pracuje > 0
        } {
            assert!(od.elapsed() < Duration::from_secs(30));
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(100));
        let st = pl.v.stav();
        assert_eq!((st.ram.mapa.len(), st.vopred.len()), (12, 8));
        drop(st);
        // po filme (obrazovka späť) a pokoji – zvyšok z karty
        pl.obrazovka(true);
        cakaj_vopred(&pl);
        assert!((0..20).all(|i| v_ram(&pl, i)));
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá dočasný priečinok")]
    fn rozohriatie_po_starte_uvod_s3_a_najnovsie() {
        let dir = priecinok("h65-start");
        let s = server(30, 0);
        // prvý beh: S3 otvorené – prvé plagáty (0–9) sú úvod; potom iná obrazovka (10–19) – nie
        na_kartu(&s, &dir, "s3", true, (0..10).map(z).collect());
        na_kartu(&s, &dir, "a", false, (10..20).map(z).collect());
        let st = citaj_stav(&dir.join(SUBOR_STAVU));
        assert_eq!(st.uvod.len(), 1);
        assert_eq!(st.uvod[0].0, "s3");
        assert_eq!(st.uvod[0].2, (0..10).map(|i| odtlacok(&z(i).pamat())).collect::<Vec<_>>());
        let text = fs::read_to_string(dir.join(SUBOR_STAVU)).unwrap();
        assert!(text.contains("uvod s3 ") && !text.contains("http"), "{text}");
        // úvod je starší ako ostatné (čas použitia na karte o deň skôr) – aj tak ide najprv
        let vcera = SystemTime::now() - Duration::from_secs(86_400);
        for i in 0..10 {
            let f = fs::OpenOptions::new().write(true).open(dir.join(odtlacok(&z(i).pamat()))).unwrap();
            f.set_modified(vcera).unwrap();
        }
        // najnovší súbor na karte je obrovský (nad 512 kB) – rozohriatie ho vynechá
        fs::write(dir.join(odtlacok("velky")), vec![0u8; 600 << 10]).unwrap();
        let n = s.ziadosti.lock().unwrap().len();
        // nový štart: RAM na rozohriatie najviac 16 súborov (spodná hranica)
        let lim = LimityPamate { ram: 1 << 20, ..limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG) };
        assert_eq!(najviac_vopred(lim.ram, VOPRED_ROZOHRIATIE), 16);
        let (pl, riadky) =
            sluzba_h65(&s, karta_skusky(&dir), lim, Teplo::ziadne(), Duration::from_millis(20));
        // kláves pred koncom pokoja – rozohriatie počká. H88: kláves **pred** rozohriatím – inak vlákno služby
        // (bez klávesu: hneď od `od`) mohlo začať skôr, ako skúška stlačila kláves (CI AArch64 v emulácii: „ešte nie“)
        let t = Instant::now();
        pl.klaves();
        pl.rozohrej(t, Duration::from_millis(600));
        std::thread::sleep(Duration::from_millis(100));
        let st = pl.v.stav();
        // na veľmi pomalom stroji (kontrola až po konci pokoja) rozhodne poradie nižšie
        if t.elapsed() < Duration::from_millis(550) {
            assert!(st.rozohriatie.is_some() && st.karta.index.is_none(), "ešte nie");
        }
        drop(st);
        let r = cakaj_riadok(&riadky, "vopred po štarte Domova");
        // rozohriatie až po pokoji od klávesu (čas klávesu v ms – 1 ms rezerva)
        assert!(
            t.elapsed() >= Duration::from_millis(599),
            "rozohriatie pred koncom pokoja: {:?}",
            t.elapsed()
        );
        assert!(
            r.contains("z karty do RAM 16 (úvod obrazoviek 10, podľa času použitia 6), súborov na karte 21"),
            "{r}"
        );
        cakaj_vopred(&pl);
        assert_eq!(pl.v.stav().ram.subory, 16);
        // S3 sa otvorí: úvod z RAM bez čakania, bez karty a siete
        let (d, rx) = kanal();
        pl.otvorena("s3");
        pl.nastav("s3", d.clone(), (0..10).map(z).collect());
        assert_eq!(hned(&rx), (0..10).map(|i| format!("k{i}")).collect::<Vec<_>>());
        assert_eq!(pl.v.stav().ram.subory, 6);
        assert!((0..10).all(|i| v_ram(&pl, i)));
        // iná šírka (o málo užšia karta) – zo súboru v RAM cez vlákno, bez karty
        let mut uzsia: Vec<Ziadost> = (10..20).map(|i| Ziadost { sirka: 28, ..z(i) }).collect();
        uzsia.push(z(20));
        pl.nastav("a", d, uzsia);
        let mut k = prijmi(&rx, 11);
        k.sort();
        assert_eq!(k.len(), 11);
        assert_eq!(s.ziadosti.lock().unwrap().len(), n + 1, "4 mimo rozohriatia z karty, zo siete len 20");
        let r = cakaj_riadok(&riadky, "plagáty: 21 ks");
        assert!(r.contains("z karty 20 (z toho vopred 16), zo siete 1"), "{r}");
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stav_s_uvodom_tam_a_spat() {
        let mut k = StavKarty::default();
        let t = SystemTime::UNIX_EPOCH + Duration::from_secs(1_796_000_000);
        let mena: Vec<String> = (0..3).map(|i| odtlacok(&z(i).pamat())).collect();
        k.uvod.insert("s3".into(), (t, mena.clone()));
        k.uvod.insert("iptv".into(), (t, mena[..1].to_vec()));
        let text = text_stavu(&k, &HashMap::new());
        let dir = std::env::temp_dir().join(format!("orchidea-h65-stav-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let p = dir.join(SUBOR_STAVU);
        // cudzie a poškodené riadky sa preskočia
        fs::write(&p, format!("{text}uvod S3 1 {}\nuvod x zle {}\nuvod y 5 http://a\n", mena[0], mena[0]))
            .unwrap();
        let st = citaj_stav(&p);
        assert_eq!(
            st.uvod,
            vec![("iptv".to_string(), t, mena[..1].to_vec()), ("s3".to_string(), t, mena.clone())]
        );
        let _ = fs::remove_dir_all(&dir);
        // úvod: prvý zoznam nahradí, ďalší doplní, bez opakovania; okno prejde – koniec zberu
        let pl = sluzba(&server(0, 0), 1, None);
        let mut s = pl.v.stav();
        s.uvod_zber.insert("s3", None);
        let teraz = Instant::now();
        assert_eq!(uvod_okna(&mut s, "s3", teraz), Some(true));
        pridaj_uvod(&pl.v, &mut s, "s3", mena[..2].to_vec(), true);
        assert_eq!(uvod_okna(&mut s, "s3", teraz + Duration::from_secs(1)), Some(false));
        pridaj_uvod(&pl.v, &mut s, "s3", mena[1..].to_vec(), false);
        assert_eq!(s.karta.uvod["s3"].1, mena);
        assert_eq!(uvod_okna(&mut s, "s3", teraz + UVOD_OKNO + Duration::from_secs(1)), None);
        assert!(s.uvod_zber.is_empty() && uvod_okna(&mut s, "a", teraz).is_none());
        drop(s);
        pl.skonci();
    }

    /// H65: meranie na x86 – plagát 240 × 360 z RAM a z karty (čítanie súboru + dekódovanie), aj celá cesta služby
    /// (`nastav` → doručenie). `cargo test -p sklenik-klic --bin klic meranie_ram_a_karty -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn meranie_ram_a_karty() {
        let dir = priecinok("h65-meranie");
        // súbor na karte ako po stiahnutí: originál 1000 × 1500 → 240 bodov → JPEG q90
        let p = dekoduj(&synteticky_plagat(1000, 1500, 90), 240).unwrap();
        let karta = na_jpeg(&p).unwrap();
        println!(
            "plagát {} × {} v RAM {} kB, na karte {} kB",
            p.w,
            p.h,
            p.body.len() * 4 / 1024,
            karta.len() / 1024
        );
        fs::write(dir.join("p.jpg"), &karta).unwrap();
        let n = 200u32;
        let od = Instant::now();
        for _ in 0..n {
            let b = fs::read(dir.join("p.jpg")).unwrap();
            std::hint::black_box(dekoduj_druh(&b, Druh::Plagat, 240));
        }
        let z_karty = od.elapsed() / n;
        let mut ram = PamatRam::default();
        ram.vloz("p".into(), p.clone(), NAJVIAC_RAM);
        let od = Instant::now();
        for _ in 0..n {
            std::hint::black_box(ram.daj("p"));
        }
        let z_ram = od.elapsed() / n;
        println!("jeden plagát: z karty (čítanie + dekódovanie) {z_karty:?}, z RAM (kópia bodov) {z_ram:?}");
        // celá cesta služby: 24 plagátov obrazovky – z karty (nový beh) a z RAM po vopred
        let s = Arc::new(Server::default());
        for i in 0..24 {
            s.obrazky
                .lock()
                .unwrap()
                .insert(format!("http://s/p{i}.png?sig=x{i}"), synteticky_plagat(1000, 1500, 90));
        }
        let ziadosti = || (0..24).map(|i| Ziadost { sirka: 240, ..z(i) }).collect::<Vec<_>>();
        na_kartu(&s, &dir, "a", false, ziadosti());
        let lim = limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG);
        let (pl, _) = sluzba_h65(&s, karta_skusky(&dir), lim, Teplo::ziadne(), Duration::ZERO);
        let (d, rx) = kanal();
        let od = Instant::now();
        pl.nastav("a", d, ziadosti());
        prijmi(&rx, 24);
        let karta_24 = od.elapsed();
        pl.skonci();
        let (pl, _) = sluzba_h65(&s, karta_skusky(&dir), lim, Teplo::ziadne(), Duration::ZERO);
        let od = Instant::now();
        pl.predcitaj("a", Druh::Plagat, ziadosti());
        cakaj_vopred(&pl);
        let vopred_24 = od.elapsed();
        let (d, rx) = kanal();
        let od = Instant::now();
        pl.nastav("a", d, ziadosti());
        let ram_24 = od.elapsed();
        assert_eq!(hned(&rx).len(), 24);
        println!(
            "24 plagátov obrazovky: z karty {karta_24:?} (nový beh – pripojenie, zoznam súborov, 1 vlákno), \
             z RAM po vopred {ram_24:?} (vopred z karty pri pokoji {vopred_24:?})"
        );
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
    }

    /// **H93:** rozhodnutie „zmenšené nejdú“ pre každú šírku zvlášť (`w`), podpis ho nemení; bez `w` ako doteraz
    /// (len server); po overení šírok sa staré rozhodnutie zabudne a na kartu sa nezapíše.
    #[test]
    fn h93_prva_adresa_podla_sirky() {
        let k = |a: &str| kluc_prvej("s3", a);
        assert_eq!(
            k("https://s/api/v1/images/p1?uid=u&sig=a&w=240"),
            k("https://s/api/v1/images/p9?sig=b&w=240")
        );
        assert_ne!(k("https://s/api/v1/images/p1?sig=a&w=240"), k("https://s/api/v1/images/p1?sig=a&w=1920"));
        assert_ne!(k("https://s/api/v1/images/p1?sig=a&w=240"), k("https://s/api/v1/images/p1?sig=a"));
        assert_eq!(k("https://s/p.jpg?sig=a"), format!("s3 {:016x}", odtlacok_servera("https://s/x")));
        assert_ne!(k("https://s/p?w=240"), k("https://iny/p?w=240"));
        let pl = sluzba(&Arc::new(Server::default()), 1, None);
        let a = "https://s/api/v1/images/p1?sig=a&w=240";
        pl.v.stav().prva.insert(
            k(a),
            PrvaAdresa { zlyhani: 1, preskocit: true, od: Some(SystemTime::now()), dovod: "HTTP 422".into() },
        );
        pl.zmensene_overene("s3", a);
        let s = pl.v.stav();
        assert!(s.prva.get(&k(a)).is_some_and(|p| !p.preskocit && p.zlyhani == 0), "zabudnuté");
        assert!(s.karta.stav_zmeneny);
        assert!(!text_stavu(&s.karta, &s.prva).contains("prva "), "na kartu nie");
        drop(s);
        pl.skonci();
    }

    /// H72: opis problému RFC 9457 – kód a polia, nikdy nič, čo vyzerá ako adresa; holý kód 4xx spred H72.
    #[test]
    fn h72_opis_problemu_bez_adries() {
        let t = br#"{"type":"about:blank","status":422,"code":"validation_failed","title":"Neplatny vstup",
            "errors":[{"field":"w","message":"nepodporovana sirka"},{"field":"sig","message":"/api/v1/images/x?w=1"}]}"#;
        assert_eq!(opis_problemu(422, t).as_deref(), Some("validation_failed, w: nepodporovana sirka"));
        assert_eq!(opis_problemu(422, br#"{"title":"Zly obrazok"}"#).as_deref(), Some("Zly obrazok"));
        assert_eq!(opis_problemu(422, br#"{"title":"pozri https://s/x"}"#), None);
        assert_eq!(opis_problemu(400, b"<html>nie</html>"), None);
        assert!(holy_kod_4xx("HTTP 422") && holy_kod_4xx("HTTP 400"));
        assert!(!holy_kod_4xx("HTTP 404") && !holy_kod_4xx("HTTP 422 – bez podrobností"));
        assert!(!holy_kod_4xx("HTTP 503") && !holy_kod_4xx("formát WebP"));
    }

    /// **H149 D1 (kontrola H149, skúška z prílohy):** pri nečinnosti po obrazovke plagátov (zápis až pri nečinnosti,
    /// H142) zapisuje na kartu **najviac jedno vlákno** z troch (predtým všetky tri, každé svojich 12) a **počas
    /// filmu nič** – ďalšia obrazovka nečaká na koniec dávky zápisu; po návrate obrazovky sa zapíše všetko.
    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá dočasný priečinok")]
    fn h149_zapis_pri_necinnosti_viac_vlakien_a_film() {
        let dir = priecinok("h149-zapis");
        let s = server(44, 0);
        let s2 = Arc::clone(&s);
        let pl = Plagaty::s_limitmi(
            3,
            Arc::new(move || Box::new(StahovacServera::novy(Arc::clone(&s2))) as Box<dyn Stahovac>),
            Some(karta_skusky(&dir)),
            Box::new(|_| {}),
            LimityPamate { ram: 112 << 20, ..limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG) },
            Teplo::ziadne(),
        );
        pl.v.zapis_oneskorenie_ms.store(100, Ordering::SeqCst);
        let (d, rx) = kanal();
        pl.nastav("a", d.clone(), (0..40).map(z).collect());
        prijmi(&rx, 40);
        let v_zapise = || {
            pl.v.fazy.iter().filter(|m| m.lock().unwrap().is_some_and(|(f, _)| f == "zápis na kartu")).count()
        };
        // pokoj: najviac jedno vlákno v zápise
        let mut najviac = 0;
        let od = Instant::now();
        while od.elapsed() < Duration::from_millis(400) {
            najviac = najviac.max(v_zapise());
            std::thread::sleep(Duration::from_millis(2));
        }
        // film: obrazovku má prehrávač – rozbehnutý zápis dobehne, nový nezačne
        pl.obrazovka(false);
        let od = Instant::now();
        while v_zapise() > 0 && od.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(2));
        }
        let na_karte_pred = citaj_index(&dir, false).len();
        let mut pocas_filmu = 0;
        let od = Instant::now();
        while od.elapsed() < Duration::from_millis(400) {
            najviac = najviac.max(v_zapise());
            pocas_filmu = pocas_filmu.max(v_zapise());
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(pocas_filmu, 0, "počas filmu sa nezapisuje");
        assert_eq!(citaj_index(&dir, false).len(), na_karte_pred, "počas filmu nič nové na karte");
        assert!(na_karte_pred < 40, "kým nepríde film, zapíše sa len časť ({na_karte_pred})");
        pl.obrazovka(true);
        // ďalšia obrazovka (nové plagáty zo siete) – nečaká na zápis
        let t = Instant::now();
        pl.nastav("b", d, (40..44).map(z).collect());
        let _ = rx.recv_timeout(Duration::from_secs(30)).expect("plagát");
        let prvy = t.elapsed();
        prijmi(&rx, 3);
        let od = Instant::now();
        while citaj_index(&dir, false).len() < 44 && od.elapsed() < Duration::from_secs(60) {
            najviac = najviac.max(v_zapise());
            std::thread::sleep(Duration::from_millis(10));
        }
        let na_karte = citaj_index(&dir, false).len();
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
        assert!(najviac <= 1, "súbežne v zápise {najviac} vlákien; prvý plagát ďalšej obrazovky po {prvy:?}");
        println!(
            "H149 súbežne v zápise najviac {najviac}, prvý plagát ďalšej obrazovky po {prvy:?}, na karte {na_karte}"
        );
        assert_eq!(na_karte, 44, "po návrate obrazovky sa zapíše všetko");
    }

    /// **H149 d1:** koniec procesu Domova – nezapísané plagáty (zápis až pri nečinnosti, počas filmu nie) sa zapíšu
    /// na kartu, najviac po termín; riadok len s počtami. Bez čakajúcich nič.
    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá dočasný priečinok")]
    fn h149_dopis_pri_konci_domova() {
        let dir = priecinok("h149-dopis");
        let s = server(20, 0);
        let s2 = Arc::clone(&s);
        let pl = Plagaty::s_limitmi(
            2,
            Arc::new(move || Box::new(StahovacServera::novy(Arc::clone(&s2))) as Box<dyn Stahovac>),
            Some(karta_skusky(&dir)),
            Box::new(|_| {}),
            LimityPamate { ram: 112 << 20, ..limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG) },
            Teplo::ziadne(),
        );
        // film – služba nezapisuje sama (všetko čaká na kódovanie)
        pl.obrazovka(false);
        let (d, rx) = kanal();
        pl.nastav("a", d, (0..20).map(z).collect());
        prijmi(&rx, 20);
        cakaj_ziadosti(&s, &pl, 20);
        assert_eq!(citaj_index(&dir, false).len(), 0);
        let r = pl.dopis(Duration::from_secs(20)).unwrap();
        assert!(
            r.starts_with("plagáty: koniec Domova – na kartu spracovaných 20 z 20, nezapísaných 0 ("),
            "{r}"
        );
        assert_eq!(citaj_index(&dir, false).len(), 20);
        assert_eq!(pl.dopis(Duration::from_secs(1)), None, "nič nečaká");
        // termín uplynul – zvyšok ostane (nič sa nezapíše, riadok povie koľko)
        let (d, rx) = kanal();
        let nove: Vec<Ziadost> = (0..3)
            .map(|i| {
                let a = format!("http://s/n{i}.png?sig=n");
                s.obrazky.lock().unwrap().insert(a.clone(), png(60, 90));
                Ziadost { kluc: format!("n{i}"), adresy: vec![a], ..z(0) }
            })
            .collect();
        pl.nastav("b", d, nove);
        prijmi(&rx, 3);
        cakaj_ziadosti(&s, &pl, 23);
        let r = pl.dopis(Duration::ZERO).unwrap();
        assert!(r.contains("spracovaných 0 z 3, nezapísaných 3"), "{r}");
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
    }

    /// **H149 d2:** počet jadier zo zoznamu jadra Linuxu (`present`) a vlákna služby; riadok pri štarte.
    #[test]
    fn h149_vlakna_z_pritomnych_jadier() {
        assert_eq!(pocet_z_rozsahu("0-3\n"), Some(4));
        assert_eq!(pocet_z_rozsahu("0"), Some(1));
        assert_eq!(pocet_z_rozsahu("0,2-3"), Some(3));
        assert_eq!(pocet_z_rozsahu("0-5,7"), Some(7));
        for zly in ["", "x", "3-1", "0-", "-"] {
            assert_eq!(pocet_z_rozsahu(zly), None, "{zly}");
        }
        assert_eq!((vlakien_z_jadier(1), vlakien_z_jadier(4), vlakien_z_jadier(64)), (1, 3, VLAKIEN));
        assert_eq!(opis_vlakien(3, Some(4), 1), "vlakien=3 (jadrá prítomné 4, zapnuté 1)");
        assert_eq!(opis_vlakien(1, None, 1), "vlakien=1 (jadrá prítomné ?, zapnuté 1)");
    }

    /// **H147:** pamäť plagátov – plagát už v RAM (zmenšený z originálu) sa po zapnutí náhľadov servera (adresa
    /// s `w=` pred originálom, iný podpis) **nesťahuje znova** (kľúč pamäte je bez `w` a podpisu); nový plagát ide
    /// cez náhľad – riadok `PLAGATY` s `nahlad=ano`; náhľad odmietnutý kódom 403 → originál a riadok s dôvodom.
    #[test]
    fn h147_pamat_bez_noveho_stiahnutia_nahlad_a_403() {
        let s = server(3, 0);
        s.obrazky.lock().unwrap().insert("http://s/p1.png?sig=x1&w=40".into(), png(40, 60));
        let (pl, riadky) = sluzba_so_zaznamom(&s, 1, Teplo::ziadne());
        let (d, rx) = kanal();
        let s_nahladom = |i: usize, podpis: &str| Ziadost {
            adresy: vec![
                format!("http://s/p{i}.png?sig={podpis}{i}&w=40"),
                format!("http://s/p{i}.png?sig=x{i}"),
            ],
            ..z(i)
        };
        // originál (náhľady ešte nie) – do RAM
        pl.nastav("s3", d.clone(), vec![z(0)]);
        prijmi(&rx, 1);
        cakaj_ziadosti(&s, &pl, 1);
        let r = cakaj_riadok(&riadky, "PLAGATY nacitanych=1");
        assert!(r.contains(" nahlad=nie"), "{r}");
        // náhľady zapnuté: ten istý plagát (iný podpis, `w=`) – z RAM hneď, bez siete
        pl.nastav("s3", d.clone(), vec![s_nahladom(0, "y")]);
        assert_eq!(hned(&rx), ["k0"]);
        assert_eq!(s.ziadosti.lock().unwrap().len(), 1, "bez siete");
        // nový plagát cez náhľad servera
        pl.nastav("s3", d.clone(), vec![s_nahladom(1, "x")]);
        prijmi(&rx, 1);
        cakaj_ziadosti(&s, &pl, 2);
        assert_eq!(s.ziadosti.lock().unwrap()[1], "http://s/p1.png?sig=x1&w=40");
        cakaj_riadok(&riadky, " nahlad=ano");
        // náhľad odmietnutý 403 (podpis kryje aj `w`) – originál a riadok bez adresy
        s.stav_chyby.store(403, Ordering::SeqCst);
        pl.nastav("s3", d, vec![s_nahladom(2, "x")]);
        prijmi(&rx, 1);
        let r = cakaj_riadok(&riadky, "zmenšené zo servera nejdú");
        assert!(
            r.contains("(HTTP 403 – bez podrobností, jednoznačné) – ďalej len originály; 403 – podpis servera kryje aj w"),
            "{r}"
        );
        assert_eq!(s.ziadosti.lock().unwrap().last().map(String::as_str), Some("http://s/p2.png?sig=x2"));
        pl.skonci();
    }

    /// H72: sťahovač, ktorého prvá adresa (zmenšená, `w=`) vráti 422 s opisom problému.
    struct Stahovac422(Arc<Server>, CasySiete, Option<String>);

    impl Stahovac for Stahovac422 {
        fn stiahni(
            &mut self,
            a: &str,
            n: usize,
            p: Option<fn(&str) -> bool>,
        ) -> Result<Vec<u8>, &'static str> {
            if a.contains("w=") {
                self.1 = CasySiete { stav: 422, ..Default::default() };
                self.2 = Some("validation_failed, w: nepodporovana sirka".into());
                return Err("HTTP");
            }
            let mut st = StahovacServera::novy(Arc::clone(&self.0));
            let r = st.stiahni(a, n, p);
            self.1 = st.casy();
            r
        }

        fn casy(&mut self) -> CasySiete {
            std::mem::take(&mut self.1)
        }

        fn problem(&mut self) -> Option<String> {
            self.2.take()
        }
    }

    /// **H72:** zmenšený obrázok servera nejde (422) – riadok povie aj prečo (opis problému z tela odpovede).
    #[test]
    fn h72_prva_adresa_s_opisom_problemu() {
        let s = server(3, 0);
        let riadky = Arc::new(Mutex::new(Vec::new()));
        let (s2, r2) = (Arc::clone(&s), Arc::clone(&riadky));
        let pl = Plagaty::s_limitmi(
            1,
            Arc::new(move || {
                Box::new(Stahovac422(Arc::clone(&s2), CasySiete::default(), None)) as Box<dyn Stahovac>
            }),
            None,
            Box::new(move |r| r2.lock().unwrap().push(r)),
            limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG),
            Teplo::ziadne(),
        );
        let (d, rx) = kanal();
        let ziadost = |i: usize| Ziadost {
            adresy: vec![format!("http://s/p{i}.png?sig=x{i}&w=40"), format!("http://s/p{i}.png?sig=x{i}")],
            ..z(i)
        };
        pl.nastav("a", d, (0..3).map(ziadost).collect());
        prijmi(&rx, 3);
        let r = cakaj_riadok(&riadky, "zmenšené zo servera nejdú");
        assert!(r.contains("(HTTP 422 – validation_failed, w: nepodporovana sirka, jednoznačné)"), "{r}");
        pl.skonci();
    }

    /// **H72:** riadok dávky aj počas prechádzania (dávka ešte beží – s počtom rozbehnutých) a pri zatvorení
    /// obrazovky (aj plagáty len z RAM, pri ktorých žiadne vlákno nepracovalo).
    #[test]
    fn h72_riadok_davky_priebezne_a_pri_zatvoreni() {
        let s = server(6, 150);
        let (pl, riadky) = sluzba_so_zaznamom(&s, 1, Teplo::ziadne());
        pl.v.stav().riadok_kazdych = Duration::from_millis(30);
        let (d, rx) = kanal();
        pl.nastav("a", d.clone(), (0..4).map(z).collect());
        prijmi(&rx, 1);
        std::thread::sleep(Duration::from_millis(40));
        // ďalší zoznam obrazovky (kláves) – dávka beží, riadok priebežne
        pl.nastav("a", d.clone(), (0..4).map(z).collect());
        let r = cakaj_riadok(&riadky, "; priebežne – ešte beží");
        assert!(r.starts_with("plagáty: ") && r.contains(" ks (z RAM"), "{r}");
        prijmi(&rx, 3);
        cakaj_riadok(&riadky, "zo siete");
        cakaj_ziadosti(&s, &pl, 4);
        // druhý zoznam doručil k0 z RAM ešte raz – preč
        hned(&rx);
        // druhé zobrazenie – všetko z RAM (žiadne vlákno) → riadok pri zatvorení obrazovky
        pl.v.stav().riadok_kazdych = RIADOK_PRIEBEZNE;
        let pred = riadky.lock().unwrap().len();
        pl.nastav("a", d, (0..4).map(z).collect());
        assert_eq!(hned(&rx).len(), 4);
        assert_eq!(riadky.lock().unwrap().len(), pred, "z RAM bez vlákna – riadok až pri zatvorení");
        pl.zatvorena("a");
        let r = riadky.lock().unwrap()[pred..].join("\n");
        assert!(r.contains("plagáty: 4 ks (z RAM 4,") && r.contains("; pri zatvorení a\n"), "{r}");
        // H142: krátky riadok – z RAM hneď = čakanie 0
        assert!(
            r.ends_with(
                "\nPLAGATY nacitanych=4 z_pamate=4 z_karty=0 zo_siete=0 loga=0 cakanie_ms_p50/p95=0/0 \
                 dekod_ms_p50/p95=-/- chyb=0 nahlad=nie (pri zatvorení a)"
            ),
            "{r}"
        );
        pl.zatvorena("a");
        assert_eq!(riadky.lock().unwrap().len(), pred + 2, "prázdna dávka – nič");
        pl.skonci();
    }

    /// H72: sťahovač, ktorý pri adrese s `panika` spanikári (poškodený obrázok, chyba v kóde).
    struct StahovacPanika(Arc<Server>);

    impl Stahovac for StahovacPanika {
        fn stiahni(
            &mut self,
            a: &str,
            n: usize,
            p: Option<fn(&str) -> bool>,
        ) -> Result<Vec<u8>, &'static str> {
            assert!(!a.contains("panika"), "skúšobná panika");
            StahovacServera::novy(Arc::clone(&self.0)).stiahni(a, n, p)
        }
    }

    /// **H72:** panika vo vlákne služby vlákno nezastaví – plagát sa vynechá (zlyhanie, nie večné „beží“), ostatné
    /// prídu, riadok dávky sa zapíše (počet pracujúcich sa vrátil) a povie to.
    #[test]
    fn h72_panika_vo_vlakne_sluzbu_nezastavi() {
        let s = server(4, 0);
        let riadky = Arc::new(Mutex::new(Vec::new()));
        let (s2, r2) = (Arc::clone(&s), Arc::clone(&riadky));
        let pl = Plagaty::s_limitmi(
            1,
            Arc::new(move || Box::new(StahovacPanika(Arc::clone(&s2))) as Box<dyn Stahovac>),
            None,
            Box::new(move |r| r2.lock().unwrap().push(r)),
            limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG),
            Teplo::ziadne(),
        );
        let (d, rx) = kanal();
        let zla = Ziadost { adresy: vec!["http://s/panika.png".into()], ..z(9) };
        pl.nastav("a", d.clone(), vec![z(0), zla.clone(), z(1), z(2)]);
        let mut prisli = prijmi(&rx, 3);
        prisli.sort();
        assert_eq!(prisli, ["k0", "k1", "k2"]);
        let r = cakaj_riadok(&riadky, "chyba vlákna služby (panika: skúšobná panika)");
        assert!(r.ends_with("vynechané plagáty 1, vlákno pracuje ďalej"), "{r}");
        let r = cakaj_riadok(&riadky, "plagáty: 3 ks");
        assert!(r.contains("chyby 1") && r.contains("; chyby vlákna (panika) 1"), "{r}");
        // zlyhaný sa v tomto behu nepýta znova (nespanikári dookola), služba pracuje ďalej
        pl.nastav("a", d, vec![zla, z(3)]);
        assert_eq!(prijmi(&rx, 1), ["k3"]);
        assert!(pl.v.stav().bezi.is_empty());
        pl.skonci();
    }

    /// **H72:** rozohriatie po štarte Domova sa v teple nezahodí, len odloží (riadok s teplotou raz) – keď krabička
    /// vychladne, beží pri ďalšej práci služby. Predčítanie v teple ide do riadku dávky aj s teplotou.
    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá dočasný priečinok")]
    fn h72_rozohriatie_v_teple_odlozene_nie_zahodene() {
        let dir = priecinok("h72-teplo");
        let s = server(8, 0);
        na_kartu(&s, &dir, "a", true, (0..4).map(z).collect());
        let teplota = Arc::new(Mutex::new(53.0));
        let t2 = Arc::clone(&teplota);
        let teplo = Teplo { citaj: Box::new(move || Some(*t2.lock().unwrap())), ciel: 55.0 };
        let lim = limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG);
        let (pl, riadky) = sluzba_h65(&s, karta_skusky(&dir), lim, teplo, Duration::ZERO);
        pl.rozohrej(Instant::now(), Duration::ZERO);
        let r = cakaj_riadok(&riadky, "vopred po štarte Domova – odložené, krabička teplá (53,0 °C");
        assert!(r.contains("z karty do RAM len pod 52,0 °C"), "{r}");
        assert!(pl.v.stav().rozohriatie.is_some(), "odložené, nie zahodené");
        // v teple: viditeľný plagát áno, predčítanie nie – v riadku dávky počet a teplota
        let (d, rx) = kanal();
        pl.nastav("a", d.clone(), vec![z(4)]);
        pl.predcitaj("a", Druh::Plagat, (5..8).map(z).collect());
        prijmi(&rx, 1);
        let r = cakaj_riadok(&riadky, "plagáty: 1 ks");
        assert!(r.contains("; teplota najviac 53,0 °C"), "{r}");
        cakaj_riadok(&riadky, "predčítanie zahodené v teple 3");
        assert!(pl.v.stav().rozohriatie.is_some());
        // vychladla – pri ďalšej práci rozohriatie beží (z karty do RAM úvod obrazovky)
        *teplota.lock().unwrap() = 45.0;
        pl.v.stav().teplota = None;
        pl.nastav("a", d, vec![z(5)]);
        prijmi(&rx, 1);
        let r = cakaj_riadok(&riadky, "plagáty: vopred po štarte Domova – z karty do RAM");
        assert!(!r.contains("z karty do RAM 0 "), "{r}");
        cakaj_vopred(&pl);
        assert_eq!(riadky.lock().unwrap().iter().filter(|r| r.contains("odložené")).count(), 1);
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
    }

    /// **H194 (vlastník 10. 12. 18:20 na 02 pri 65 °C):** v teple sa predčítanie **z karty** nezahodí (lacné,
    /// dekódovanie bránou CPU po jednom), zahodí sa len predčítanie **zo siete** – do riadku dávky len to.
    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá dočasný priečinok")]
    fn h194_predcitanie_z_karty_aj_v_teple() {
        let dir = priecinok("h194-teplo");
        let s = server(8, 0);
        na_kartu(&s, &dir, "a", true, (0..4).map(z).collect());
        let pred = s.ziadosti.lock().unwrap().len();
        let teplo = Teplo { citaj: Box::new(|| Some(53.0)), ciel: 55.0 };
        let lim = limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG);
        let (pl, riadky) = sluzba_h65(&s, karta_skusky(&dir), lim, teplo, Duration::ZERO);
        let (d, rx) = kanal();
        pl.nastav("a", d, vec![z(0)]);
        // na karte 1–3, zo siete 6 a 7
        pl.predcitaj("a", Druh::Plagat, [1, 2, 3, 6, 7].into_iter().map(z).collect());
        prijmi(&rx, 1);
        cakaj_riadok(&riadky, "predčítanie zahodené v teple 2");
        assert_eq!(s.ziadosti.lock().unwrap().len(), pred, "v teple zo siete nič");
        // predčítané z karty sú v RAM
        let od = Instant::now();
        while !(1..4).all(|i| v_ram(&pl, i)) {
            assert!(od.elapsed() < Duration::from_secs(20), "predčítanie z karty aj v teple");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!v_ram(&pl, 6) && !v_ram(&pl, 7), "zo siete nie");
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
    }

    /// **H72 – príčina chýbajúceho riadku dávky na 02** (7. 12. 20:36–20:56 ani jeden): v teple (≥ cieľ − 3 °C)
    /// obrazovka po klávese pošle viditeľné aj predčítanie; predčítanie pri poslednom konci práce ešte čaká a zahodí sa
    /// až potom – dávka sa skončí tam a riadok sa zapíše (predtým nikdy).
    #[test]
    fn h72_riadok_davky_v_teple_s_predcitanim() {
        let s = server(6, 60);
        let teplo = Teplo { citaj: Box::new(|| Some(53.0)), ciel: 55.0 };
        let (pl, riadky) = sluzba_so_zaznamom(&s, 1, teplo);
        let (d, rx) = kanal();
        pl.nastav("a", d, (0..2).map(z).collect());
        pl.predcitaj("a", Druh::Plagat, (2..6).map(z).collect());
        prijmi(&rx, 2);
        let r = cakaj_riadok(&riadky, "plagáty: 2 ks");
        assert!(
            r.contains("; predčítanie zahodené v teple 4") && r.contains("; teplota najviac 53,0 °C"),
            "{r}"
        );
        assert_eq!(s.ziadosti.lock().unwrap().len(), 2, "v teple sa nepredčítava");
        pl.skonci();
    }

    /// **H72 – logá staníc** (02 X96 7. 12.: 32 log zlyhalo, v behu sa už nepýtali): 404 sa zapamätá aj na karte
    /// (nový beh sa servera nepýta), dočasná chyba (500) sa skúsi znova, keď ho obrazovka zažiada po
    /// [`DOCASNA_ZNOVA`]; riadok `TV IPTV logá: …` s odkiaľ, čakaním a chybami (404, iné) – bez adries.
    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá dočasný priečinok")]
    fn h72_loga_404_na_karte_docasna_chyba_znova() {
        let dir = priecinok("h72-loga");
        let s = server_log(4, 0);
        let lim = limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG);
        {
            let (pl, riadky) = sluzba_s_kartou(&s, karta_skusky(&dir), lim);
            let (d, rx) = kanal();
            // l4, l5 server nemá (404)
            pl.nastav_druh("loga", d.clone(), LOGO, (0..6).map(zl).collect());
            let mut k = prijmi(&rx, 4);
            k.sort();
            assert_eq!(k, ["l0", "l1", "l2", "l3"]);
            let r = cakaj_riadok(&riadky, "TV IPTV logá:");
            assert!(r.starts_with("TV IPTV logá: z karty 0, zo siete 4, čakanie priemer "), "{r}");
            assert!(r.contains(" ms / max ") && r.contains(", chýb 2 (404 2, iné 0)"), "{r}");
            // dočasná chyba (500): v behu sa nepýta hneď znova, po DOCASNA_ZNOVA áno
            s.stav_chyby.store(500, Ordering::SeqCst);
            pl.nastav_druh("loga", d.clone(), LOGO, vec![zl(6)]);
            cakaj_riadok(&riadky, "(404 0, iné 1)");
            let n = s.ziadosti.lock().unwrap().len();
            pl.nastav_druh("loga", d.clone(), LOGO, (4..7).map(zl).collect());
            std::thread::sleep(Duration::from_millis(50));
            assert_eq!(s.ziadosti.lock().unwrap().len(), n, "404 ani dočasná chyba hneď znova nie");
            for t in pl.v.stav().docasne.values_mut() {
                *t = Instant::now().checked_sub(DOCASNA_ZNOVA + Duration::from_secs(1)).unwrap_or(*t);
            }
            s.obrazky.lock().unwrap().insert("http://s/l6.png".into(), logo_png(160, 90));
            pl.nastav_druh("loga", d, LOGO, (4..7).map(zl).collect());
            assert_eq!(prijmi(&rx, 1), ["l6"]);
            assert_eq!(s.ziadosti.lock().unwrap().len(), n + 1, "len dočasná chyba znova");
            // stav na kartu: dve chýbajúce logá (len odtlačky)
            let od = Instant::now();
            while !fs::read_to_string(dir.join(SUBOR_STAVU))
                .is_ok_and(|t| t.matches("\nneexistuje ").count() == 2)
            {
                assert!(od.elapsed() < Duration::from_secs(30), "STAV.TXT bez chýbajúcich log");
                std::thread::sleep(Duration::from_millis(10));
            }
            pl.skonci();
        }
        let stav = fs::read_to_string(dir.join(SUBOR_STAVU)).unwrap();
        assert!(!stav.contains("l4") && !stav.contains("http"), "{stav}");
        // nový beh: logá z karty, chýbajúce sa servera nepýtajú (7 dní)
        let pred = s.ziadosti.lock().unwrap().len();
        let (pl, riadky) = sluzba_s_kartou(&s, karta_skusky(&dir), lim);
        let (d, rx) = kanal();
        pl.nastav_druh("loga", d, LOGO, (0..6).map(zl).collect());
        prijmi(&rx, 4);
        let r = cakaj_riadok(&riadky, "TV IPTV logá:");
        assert!(r.starts_with("TV IPTV logá: z karty 4, zo siete 0,"), "{r}");
        assert!(r.contains("chýb 2 (404 2, iné 0); z toho 404 zapamätané (bez žiadosti) 2"), "{r}");
        assert_eq!(s.ziadosti.lock().unwrap().len(), pred, "z karty a zapamätané 404 – bez servera");
        pl.skonci();
        // staršie ako 7 dní sa zabudne
        let mut st = citaj_stav(&dir.join(SUBOR_STAVU));
        assert_eq!(st.neexistuju.len(), 2);
        st.neexistuju[0].1 = SystemTime::now() - NEEXISTUJE_PLATI - Duration::from_secs(60);
        let (pl, _) = sluzba_s_kartou(&s, karta_skusky(&dir), lim);
        let mut novy = Stav::novy();
        prijmi_stav(&pl.v, &mut novy, st);
        assert_eq!(novy.karta.neexistuju.len(), 1);
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
    }

    /// **H72:** v teple logá pred plagátmi (plagáty iných obrazoviek ich nepredbiehajú).
    #[test]
    fn h72_v_teple_loga_pred_plagatmi() {
        let s = server(4, 30);
        s.obrazky.lock().unwrap().extend(server_log(4, 0).obrazky.lock().unwrap().clone());
        let teplo = Teplo { citaj: Box::new(|| Some(56.0)), ciel: 55.0 };
        let (pl, _) = sluzba_so_zaznamom(&s, 1, teplo);
        let (d, rx) = kanal();
        // plagáty inej obrazovky prídu po logách (nový zoznam ide inak na začiatok fronty)
        pl.nastav_druh("loga", d.clone(), LOGO, (0..4).map(zl).collect());
        pl.nastav("a", d, (0..4).map(z).collect());
        let k = prijmi(&rx, 8);
        assert!(k[..4].iter().all(|x| x.starts_with('l')), "v teple logá prvé: {k:?}");
        pl.skonci();
    }

    /// **Meranie H72 – logo** (ručne: `cargo test -p sklenik-klic --bin klic h72_meranie_loga -- --ignored
    /// --nocapture`): syntetické logo PNG s alfou (prechod, šum, priehľadný okraj) → obdĺžnik 128 × 72 – časti
    /// dekódovania (PNG, prevod na zobrazenie, zmenšenie s alfou) a kódovanie PNG pre kartu; najlepší z 9, jedno vlákno.
    #[test]
    #[ignore]
    fn h72_meranie_loga() {
        let najlepsi = |f: &mut dyn FnMut()| {
            (0..9)
                .map(|_| {
                    let t = Instant::now();
                    f();
                    t.elapsed()
                })
                .min()
                .unwrap()
        };
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        for (w, h) in [(400, 225), (1000, 562), (2000, 1125)] {
            let mut x: u32 = 0x9e37_79b9;
            let v: Vec<u8> = (0..w * h)
                .flat_map(|i| {
                    x ^= x << 13;
                    x ^= x >> 17;
                    x ^= x << 5;
                    let (px, py) = (i % w, i / w);
                    let a = if px < w / 10 || px > w * 9 / 10 { 0 } else { 255 };
                    let n = (x % 24) as usize;
                    [(px * 255 / w + n).min(255) as u8, (py * 255 / h) as u8, ((px + py) % 256) as u8, a]
                })
                .collect();
            let o = Obraz::novy(w, h, Model::Rgb, true, Vzorky::U8(v)).unwrap();
            let b = orchidea_formaty::png::zapis(&o, &Default::default()).unwrap();
            let png = najlepsi(&mut || {
                orchidea_formaty::citaj(&b, &limity()).unwrap();
            });
            let o = orchidea_formaty::citaj(&b, &limity()).unwrap();
            let zobr = najlepsi(&mut || {
                orchidea_formaty::nahlad::na_zobrazenie(o.clone()).unwrap();
            });
            let z = orchidea_formaty::nahlad::na_zobrazenie(o).unwrap();
            let (tw, th) = rozmer_loga(w, h, 128, 72);
            let zm = najlepsi(&mut || {
                zmensi_s_alfou(&z, tw, th).unwrap();
            });
            let spolu = najlepsi(&mut || {
                dekoduj_logo(&b, 128, 72).unwrap();
            });
            let p = dekoduj_logo(&b, 128, 72).unwrap();
            let kod = najlepsi(&mut || {
                logo_na_png(&p).unwrap();
            });
            println!(
                "logo {w} × {h} PNG {} kB: spolu {:.1} ms (PNG {:.1}, prevod {:.1}, zmenšenie s alfou {:.1}); \
                 PNG pre kartu {:.2} ms",
                b.len() / 1024,
                ms(spolu),
                ms(png),
                ms(zobr),
                ms(zm),
                ms(kod)
            );
        }
    }

    /// H78: služba s kartou (obyčajný priečinok), `vlakien` vláknami a záznamom riadkov.
    fn sluzba_h78(
        s: &Arc<Server>,
        vlakien: usize,
        karta: KartaPlagatov,
    ) -> (Plagaty, Arc<Mutex<Vec<String>>>) {
        let riadky = Arc::new(Mutex::new(Vec::new()));
        let (s2, r2) = (Arc::clone(s), Arc::clone(&riadky));
        let pl = Plagaty::s_limitmi(
            vlakien,
            Arc::new(move || Box::new(StahovacServera::novy(Arc::clone(&s2))) as Box<dyn Stahovac>),
            Some(karta),
            Box::new(move |r| {
                assert!(!r.contains("http") && !r.contains("://"), "{r}");
                r2.lock().unwrap().push(r);
            }),
            limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG),
            Teplo::ziadne(),
        );
        (pl, riadky)
    }

    /// H78: karta s `n` plagátmi (prvý beh zo siete, zápis po prázdnej fronte).
    fn karta_s_plagatmi(s: &Arc<Server>, dir: &Path, n: usize) {
        let pl = sluzba(s, 2, Some(dir));
        let (d, rx) = kanal();
        pl.nastav("a", d, (0..n).map(z).collect());
        prijmi(&rx, n);
        let od = Instant::now();
        while citaj_index(dir, false).len() < n && od.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(10));
        }
        pl.skonci();
        assert_eq!(citaj_index(dir, false).len(), n);
    }

    /// Doručenia so stavom v chvíli doručenia: kľúč, koľko plagátov z karty bolo dekódovaných, otvorenia karty
    /// vlákna (zámok).
    type DorucenieH78 = Arc<Mutex<Vec<(String, u64, u32)>>>;

    fn kanal_h78(pl: &Plagaty) -> (Dorucenie, DorucenieH78) {
        let v2 = Arc::clone(&pl.v);
        let dorucene: DorucenieH78 = Arc::new(Mutex::new(Vec::new()));
        let d2 = Arc::clone(&dorucene);
        let d: Dorucenie = Arc::new(move |k: &str, _p| {
            let zamok = KARTA_OTVORENA.with(|c| c.get());
            d2.lock().unwrap().push((k.to_string(), v2.dekodovane_z_karty.load(Ordering::SeqCst), zamok));
        });
        (d, dorucene)
    }

    fn cakaj_dorucene(d: &DorucenieH78, n: usize) {
        let od = Instant::now();
        while d.lock().unwrap().len() < n {
            assert!(od.elapsed() < Duration::from_secs(30), "doručené {}", d.lock().unwrap().len());
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// **H78:** z karty po jednom: viditeľný (prvý v zozname obrazovky) prvý, každý plagát doručený hneď po svojom
    /// dekódovaní (nie celá dávka naraz), dekódovanie aj doručenie mimo zámku karty; nič zo siete.
    #[test]
    fn h78_z_karty_po_jednom_viditelny_prvy_mimo_zamku() {
        let dir = priecinok("h78-po-jednom");
        let s = server(20, 0);
        karta_s_plagatmi(&s, &dir, 20);
        let pred = s.ziadosti.lock().unwrap().len();
        let (pl, riadky) = sluzba_h78(&s, 1, karta_skusky(&dir));
        let (d, dorucene) = kanal_h78(&pl);
        pl.nastav("a", d, (0..20).map(z).collect());
        cakaj_dorucene(&dorucene, 20);
        let d = dorucene.lock().unwrap().clone();
        // poradie obrazovky (dávka 16 + 4); pri doručení i-teho je dekódovaných práve i + 1 – po jednom
        for (i, (k, dekodovane, zamok)) in d.iter().enumerate() {
            assert_eq!(k, &format!("k{i}"), "{d:?}");
            assert_eq!(*dekodovane, i as u64 + 1, "{d:?}");
            assert_eq!(*zamok, 0, "doručenie pod zámkom karty: {d:?}");
        }
        assert_eq!(s.ziadosti.lock().unwrap().len(), pred, "z karty, nie zo siete");
        let r = cakaj_riadok(&riadky, "plagáty: 20 ks");
        assert!(r.contains("z karty 20"), "{r}");
        for cast in ["karta ", "zámok karty ", "dekódovanie mimo zámku ", "prvý z karty "] {
            assert!(r.contains(cast), "{cast}: {r}");
        }
        assert!(!r.contains("pod zámkom"), "{r}");
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
    }

    /// **H78:** dávku z karty dekódujú aj ostatné voľné vlákna (mimo tepla) – všetky plagáty doručené, každý raz,
    /// nikdy pod zámkom karty; súbor, ktorý sa nedá dekódovať, sa stiahne zo siete a z karty zmaže.
    #[test]
    fn h78_z_karty_viac_vlakien_a_chybny_subor() {
        let dir = priecinok("h78-vlakna");
        let s = server(24, 0);
        karta_s_plagatmi(&s, &dir, 24);
        // poškodený súbor plagátu 5
        let zly = odtlacok(&z(5).pamat());
        fs::write(dir.join(&zly), b"nie je JPEG").unwrap();
        let pred = s.ziadosti.lock().unwrap().len();
        let (pl, riadky) = sluzba_h78(&s, 3, karta_skusky(&dir));
        let (d, dorucene) = kanal_h78(&pl);
        pl.nastav("a", d, (0..24).map(z).collect());
        cakaj_dorucene(&dorucene, 24);
        let r = cakaj_riadok(&riadky, "plagáty: 24 ks");
        let d = dorucene.lock().unwrap().clone();
        let mut k: Vec<String> = d.iter().map(|x| x.0.clone()).collect();
        k.sort();
        k.dedup();
        assert_eq!(k.len(), 24, "{d:?}");
        assert!(d.iter().all(|x| x.2 == 0), "doručenie pod zámkom karty: {d:?}");
        // len poškodený zo siete
        assert_eq!(s.ziadosti.lock().unwrap().len(), pred + 1, "{r}");
        assert!(r.contains("z karty 23") && r.contains("zo siete 1"), "{r}");
        assert!(!r.contains("pod zámkom"), "{r}");
        // poškodený súbor preč (pri ďalšom otvorení karty – zápis stiahnutého ho nahradí platným)
        let od = Instant::now();
        while fs::read(dir.join(&zly)).is_ok_and(|b| b == b"nie je JPEG") {
            assert!(od.elapsed() < Duration::from_secs(30), "poškodený súbor ostal");
            std::thread::sleep(Duration::from_millis(10));
        }
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
    }

    fn cakaj_na(pl: &Plagaty, co: &str, f: impl Fn(&Stav) -> bool) {
        let od = Instant::now();
        while !f(&pl.v.stav()) {
            assert!(od.elapsed() < Duration::from_secs(30), "{co}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// **H78:** oddiel karty sa počas obrazovky drží – ďalšie dávky z karty bez pripájania (a bez zámku karty);
    /// uvoľní sa po nečinnosti, pri zatvorení obrazovky a pri filme; chyba čítania cez držaný oddiel → ako doteraz
    /// (nové pripojenie pod zámkom).
    #[test]
    fn h78_karta_drzana_pocas_obrazovky_a_uvolni_po_necinnosti() {
        let dir = priecinok("h78-drzanie");
        let s = server(40, 0);
        karta_s_plagatmi(&s, &dir, 40);
        let pred = s.ziadosti.lock().unwrap().len();
        let otvorenia = Arc::new(AtomicUsize::new(0));
        let o2 = Arc::clone(&otvorenia);
        let hacik: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            o2.fetch_add(1, Ordering::SeqCst);
        });
        let karta =
            KartaPlagatov { miesto: Box::new(KartaSHacikom(dir.clone(), hacik)), ..karta_skusky(&dir) };
        let (pl, riadky) = sluzba_h78(&s, 1, karta);
        {
            let mut st = pl.v.stav();
            // bez údržby karty (raz za beh – pripojila by kartu navyše); nečinnosť dlhá – skúška ju skráti sama
            st.karta.udrzba_v_behu = Some(Instant::now());
            st.drzanie_necinnost = Duration::from_secs(600);
        }
        let otv = || otvorenia.load(Ordering::SeqCst);
        let (d, dorucene) = kanal_h78(&pl);
        // prvá dávka obrazovky: pripojenie pod zámkom, oddiel ostane držaný
        pl.nastav("a", Arc::clone(&d), (0..10).map(z).collect());
        cakaj_dorucene(&dorucene, 10);
        assert_eq!(otv(), 1);
        cakaj_na(&pl, "držaný oddiel", |st| st.drzana.is_some());
        // ďalšia strana: bez pripojenia
        pl.nastav("a", Arc::clone(&d), (10..20).map(z).collect());
        cakaj_dorucene(&dorucene, 20);
        assert_eq!(otv(), 1, "dávka cez držaný oddiel bez pripojenia");
        // nečinnosť: vlákno s časovačom oddiel uvoľní
        pl.v.stav().drzanie_necinnost = Duration::from_millis(20);
        pl.v.zmena.notify_all();
        cakaj_na(&pl, "uvoľnenie po nečinnosti", |st| st.drzana.is_none());
        pl.v.stav().drzanie_necinnost = Duration::from_secs(600);
        // nová dávka znova pripojí a podrží; zatvorenie obrazovky uvoľní
        pl.nastav("a", Arc::clone(&d), (20..25).map(z).collect());
        cakaj_dorucene(&dorucene, 25);
        assert_eq!(otv(), 2);
        cakaj_na(&pl, "držaný oddiel 2", |st| st.drzana.is_some());
        pl.zatvorena("a");
        cakaj_na(&pl, "uvoľnenie pri zatvorení", |st| st.drzana.is_none());
        // film (obrazovku má prehrávač) uvoľní
        pl.nastav("a", Arc::clone(&d), (25..30).map(z).collect());
        cakaj_dorucene(&dorucene, 30);
        assert_eq!(otv(), 3);
        cakaj_na(&pl, "držaný oddiel 3", |st| st.drzana.is_some());
        pl.obrazovka(false);
        cakaj_na(&pl, "uvoľnenie pri filme", |st| st.drzana.is_none());
        // bez obrazovky sa nedrží
        pl.nastav("a", Arc::clone(&d), (30..33).map(z).collect());
        cakaj_dorucene(&dorucene, 33);
        assert_eq!(otv(), 4);
        assert!(pl.v.stav().drzana.is_none());
        pl.obrazovka(true);
        // chyba čítania cez držaný oddiel (koreň nie je priečinok) → nové pripojenie pod zámkom ako doteraz
        let subor = dir.join("nie-priecinok");
        fs::write(&subor, b"x").unwrap();
        pl.v.stav().drzana = Some(Arc::new(DrzanaKarta { koren: subor, _priecinok: None }));
        pl.nastav("a", Arc::clone(&d), (33..40).map(z).collect());
        cakaj_dorucene(&dorucene, 40);
        assert_eq!(otv(), 5, "po chybe držania nové pripojenie");
        cakaj_na(&pl, "nové držanie po chybe", |st| st.drzana.as_ref().is_some_and(|x| x.koren == dir));
        assert_eq!(s.ziadosti.lock().unwrap().len(), pred, "všetko z karty");
        let d = dorucene.lock().unwrap().clone();
        assert!(d.iter().all(|x| x.2 == 0), "doručenie pod zámkom karty: {d:?}");
        pl.zatvorena("a");
        let r = cakaj_riadok(&riadky, "karta držaná – dávky bez pripojenia");
        assert!(!r.contains("pod zámkom"), "{r}");
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
    }

    /// **H78:** v teple (cieľ strážcu – tepelná brána H72) sa dávka z karty nedelí medzi vlákna: vlákno dávky ju
    /// dekóduje samo po jednom v poradí obrazovky, práca CPU najviac jedna naraz; doručenie mimo zámku karty.
    #[test]
    fn h78_v_teple_z_karty_po_jednom_v_jednom_vlakne() {
        let dir = priecinok("h78-teplo");
        let s = server(20, 0);
        karta_s_plagatmi(&s, &dir, 20);
        let riadky = Arc::new(Mutex::new(Vec::new()));
        let (s2, r2) = (Arc::clone(&s), Arc::clone(&riadky));
        let pl = Plagaty::s_limitmi(
            3,
            Arc::new(move || Box::new(StahovacServera::novy(Arc::clone(&s2))) as Box<dyn Stahovac>),
            Some(karta_skusky(&dir)),
            Box::new(move |r| r2.lock().unwrap().push(r)),
            limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG),
            Teplo { citaj: Box::new(|| Some(60.0)), ciel: 55.0 },
        );
        // zoznam súborov karty už je – jedna dávka 16 a zvyšok
        pl.v.stav().karta.index = Some(citaj_index(&dir, false));
        let (d, dorucene) = kanal_h78(&pl);
        pl.nastav("a", d, (0..20).map(z).collect());
        cakaj_dorucene(&dorucene, 20);
        let d = dorucene.lock().unwrap().clone();
        // dávka (prvých 16) v poradí obrazovky
        let poradie: Vec<usize> =
            d.iter().filter_map(|x| x.0[1..].parse::<usize>().ok()).filter(|&i| i < 16).collect();
        assert_eq!(poradie, (0..16).collect::<Vec<_>>(), "{d:?}");
        assert!(d.iter().all(|x| x.2 == 0), "doručenie pod zámkom karty: {d:?}");
        assert_eq!(pl.v.cpu_najviac.load(Ordering::SeqCst), 1, "v teple práca CPU po jednom");
        assert!(pl.v.stav().z_karty.is_empty());
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
    }

    /// **H78 – ručne, ako root v súkromnom mennom priestore pripojení** (`unshare -m --propagation private <skúšky>
    /// --ignored h78_drzanie_naozaj`): skutočné držanie – bind na [`BOD_DRZANIA`], lenivé odpojenie, čítanie cez
    /// `/proc/self/fd/N`; v zozname pripojení nič neostane; po uvoľnení je priečinok zatvorený.
    #[test]
    #[ignore]
    fn h78_drzanie_naozaj_pripojene() {
        let dir = priecinok("h78-naozaj");
        let s = server(20, 0);
        karta_s_plagatmi(&s, &dir, 20);
        let pred = s.ziadosti.lock().unwrap().len();
        let (pl, riadky) = sluzba_h78(&s, 1, KartaPlagatov { drzat: true, ..karta_skusky(&dir) });
        pl.v.stav().karta.udrzba_v_behu = Some(Instant::now());
        let (d, dorucene) = kanal_h78(&pl);
        pl.nastav("a", Arc::clone(&d), (0..10).map(z).collect());
        cakaj_dorucene(&dorucene, 10);
        cakaj_na(&pl, "držaný oddiel", |st| st.drzana.is_some());
        let koren = pl.v.stav().drzana.as_ref().unwrap().koren.clone();
        assert!(koren.starts_with("/proc/self/fd/"), "{koren:?}");
        let mounts = fs::read_to_string("/proc/self/mountinfo").unwrap();
        assert!(!mounts.contains(BOD_DRZANIA), "bod držania ostal pripojený");
        pl.nastav("a", Arc::clone(&d), (10..20).map(z).collect());
        cakaj_dorucene(&dorucene, 20);
        assert_eq!(s.ziadosti.lock().unwrap().len(), pred, "všetko z karty");
        pl.zatvorena("a");
        cakaj_na(&pl, "uvoľnenie", |st| st.drzana.is_none());
        assert!(!koren.join(odtlacok(&z(0).pamat())).exists(), "priečinok po uvoľnení zatvorený");
        let r = cakaj_riadok(&riadky, "karta držaná");
        println!("H78 naozaj: {koren:?}; {r}");
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
    }

    /// **H78 – meranie (x86, ručne):** prvý plagát z karty – 16 plagátov 240 × 360 (JPEG so šumom, ~ako skutočné
    /// zmenšené plagáty) na karte, nová služba (prázdna RAM, jedno vlákno): čas od zoznamu obrazovky po prvý a po
    /// posledný doručený; pre porovnanie spôsob pred H78 (prečítať a dekódovať celú dávku, až potom doručiť).
    /// `cargo test -p sklenik-klic --bin klic h78_meranie -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn h78_meranie_prvy_z_karty() {
        let dir = priecinok("h78-meranie");
        let mut x: u32 = 12345;
        let mut sum = || {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (x >> 24) as u8
        };
        // 16 pod zámkom (prvá dávka obrazovky) a 16 cez držaný oddiel (ďalšia strana)
        let ziadosti: Vec<Ziadost> = (0..32).map(|i| Ziadost { sirka: 240, ..z(i) }).collect();
        let mut bajtov = 0;
        for zi in &ziadosti {
            let v: Vec<u8> = (0..240 * 360)
                .flat_map(|i| {
                    let (x0, y0) = (i % 240, i / 240);
                    let n = sum() >> 6;
                    [(x0 as u8).wrapping_add(n), (y0 as u8).wrapping_add(n), ((x0 + y0) as u8) ^ n]
                })
                .collect();
            let o = Obraz::novy(240, 360, Model::Rgb, false, Vzorky::U8(v)).unwrap();
            let b = na_jpeg(&na_body(&o).unwrap()).unwrap();
            bajtov += b.len();
            fs::write(dir.join(odtlacok(&zi.pamat())), b).unwrap();
        }
        // pred H78: čítanie a dekódovanie celej dávky, až potom prvé doručenie
        let mena: Vec<PathBuf> = ziadosti[..16].iter().map(|zi| dir.join(odtlacok(&zi.pamat()))).collect();
        let stary: f64 = orchidea_jadro::paralel::v_jednom_vlakne(|| {
            (0..5)
                .map(|_| {
                    let t = Instant::now();
                    for m in &mena {
                        std::hint::black_box(dekoduj(&fs::read(m).unwrap(), 240));
                    }
                    t.elapsed().as_secs_f64() * 1000.0
                })
                .fold(f64::MAX, f64::min)
        });
        // (prvý, posledný) – pod zámkom, cez držaný oddiel
        let mut casy = [(f64::MAX, f64::MAX); 2];
        for _ in 0..5 {
            let s = server(0, 0);
            let (pl, _r) = sluzba_h78(&s, 1, karta_skusky(&dir));
            // zoznam súborov karty už načítaný (ako pri obrazovke po prvej dávke)
            pl.v.stav().karta.index = Some(citaj_index(&dir, false));
            for (i, c) in casy.iter_mut().enumerate() {
                let (d, rx) = kanal();
                let t = Instant::now();
                pl.nastav("a", d, ziadosti[i * 16..(i + 1) * 16].to_vec());
                rx.recv_timeout(Duration::from_secs(30)).unwrap();
                c.0 = c.0.min(t.elapsed().as_secs_f64() * 1000.0);
                for _ in 1..16 {
                    rx.recv_timeout(Duration::from_secs(30)).unwrap();
                }
                c.1 = c.1.min(t.elapsed().as_secs_f64() * 1000.0);
            }
            pl.skonci();
        }
        let [(p1, k1), (p2, k2)] = casy;
        println!(
            "H78 meranie: 16 plagátov 240 × 360 z karty ({} kB priemer): pod zámkom prvý doručený {p1:.1} ms, \
             posledný {k1:.1} ms; cez držaný oddiel prvý {p2:.1} ms, posledný {k2:.1} ms; pred H78 prvý až po celej \
             dávke ≈ {stary:.1} ms",
            bajtov / 32 / 1024
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// **H142:** výber obdĺžnika loga – najmenší pokrývajúci, inak najväčší s oboma stranami ≥ 85 %; obdĺžnik z kľúča.
    #[test]
    fn h142_najlepsi_box_a_kluc() {
        let b = |v: &[(usize, usize)], c| najlepsi_box(v.iter().map(|&x| (x, x)), c);
        assert_eq!(b(&[(128, 64), (200, 100), (96, 54)], (96, 50)), Some((96, 54)));
        assert_eq!(b(&[(128, 64), (200, 100), (96, 54)], (100, 50)), Some((128, 64)));
        assert_eq!(b(&[(200, 100), (64, 36)], (96, 54)), Some((200, 100)));
        // len o málo menší (≥ 85 % oboch strán) – najväčší z nich
        assert_eq!(b(&[(84, 47), (90, 50)], (96, 54)), Some((90, 50)));
        assert_eq!(b(&[(128, 40), (64, 36)], (96, 54)), None);
        assert_eq!(box_z_kluca("128x64"), Some((128, 64)));
        assert_eq!(box_z_kluca("128x"), None);
        assert_eq!(box_z_kluca("1a8x64"), None);
    }

    /// **H142:** logo z RAM zmenšené do menšieho obdĺžnika = logo dekódované rovno do neho (alfa aj farba ostanú).
    #[test]
    fn h142_zmensi_logo_ako_z_originalu() {
        let png = logo_png(160, 90);
        let velke = dekoduj_logo(&png, 128, 72).unwrap();
        let z_ram = zmensi_logo(&velke, 64, 36);
        let priamo = dekoduj_logo(&png, 64, 36).unwrap();
        assert_eq!((z_ram.w, z_ram.h), (priamo.w, priamo.h));
        let rozdiel = z_ram
            .body
            .iter()
            .zip(&priamo.body)
            .map(|(a, b)| {
                (0..4).map(|i| ((a >> (8 * i)) & 0xFF).abs_diff((b >> (8 * i)) & 0xFF)).max().unwrap()
            })
            .max()
            .unwrap();
        assert!(rozdiel <= 40, "najväčší rozdiel zložky {rozdiel}");
        assert!(orchidea_tv::s3::ma_priehladnost(&z_ram));
        // stred biely nepriehľadný, roh priehľadný
        assert_eq!(bod(&z_ram, 32, 16), (0, 0xFF_FF_FF));
        assert_eq!(bod(&z_ram, 1, 1).0, 255);
        // nezväčšuje sa
        let male = zmensi_logo(&priamo, 128, 72);
        assert_eq!((male.w, male.h), (64, 36));
    }

    /// **H142:** to isté logo v inom obdĺžniku (iný pohľad IPTV, iné rozloženie po novej verzii) – z RAM a po novom
    /// behu z karty, bez siete; väčší obdĺžnik, ktorý žiadne uložené nepokrýva, ide zo siete.
    #[test]
    fn h142_logo_z_ineho_obdlznika_ram_a_karta() {
        let dir = priecinok("h142-loga");
        let s = server_log(10, 0);
        let zlb = |i: usize, w: usize| Ziadost { sirka: w, ..zl(i) };
        let pl = sluzba(&s, 2, Some(&dir));
        let (d, rx) = kanal();
        pl.nastav_druh("loga", d.clone(), LOGO, (0..10).map(zl).collect());
        prijmi(&rx, 10);
        assert_eq!(s.ziadosti.lock().unwrap().len(), 10);
        // riadky: menší obdĺžnik – z RAM
        pl.nastav_druh("loga", d, Druh::Logo { vyska: 27 }, (0..10).map(|i| zlb(i, 48)).collect());
        for _ in 0..10 {
            let (_, p) = rx.recv_timeout(Duration::from_secs(30)).unwrap();
            assert_eq!((p.w, p.h), (48, 27));
        }
        assert_eq!(s.ziadosti.lock().unwrap().len(), 10, "z RAM v inom obdĺžniku – bez siete");
        let od = Instant::now();
        while citaj_index(&dir, false).len() < 10 && od.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_millis(100));
        pl.skonci();
        let stav = fs::read_to_string(dir.join(SUBOR_STAVU)).unwrap();
        assert!(stav.lines().any(|r| r == "loga 64x36"), "{stav}");
        // nový beh (nová verzia, iné rozloženie): z karty bez siete; väčší obdĺžnik zo siete
        let (pl, riadky) =
            sluzba_s_kartou(&s, karta_skusky(&dir), limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG));
        let (d, rx) = kanal();
        pl.nastav_druh("loga", d.clone(), Druh::Logo { vyska: 30 }, (0..10).map(|i| zlb(i, 56)).collect());
        for _ in 0..10 {
            let (_, p) = rx.recv_timeout(Duration::from_secs(30)).unwrap();
            assert_eq!((p.w, p.h), (53, 30));
        }
        assert_eq!(s.ziadosti.lock().unwrap().len(), 10, "z karty v inom obdĺžniku – bez siete");
        pl.nastav_druh("loga", d, Druh::Logo { vyska: 72 }, (0..2).map(|i| zlb(i, 128)).collect());
        prijmi(&rx, 2);
        assert_eq!(s.ziadosti.lock().unwrap().len(), 12, "väčší obdĺžnik – zo siete");
        let r = cakaj_riadok(&riadky, "PLAGATY");
        assert!(r.starts_with("PLAGATY nacitanych="), "{r}");
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
    }

    /// **H142:** krátky riadok `PLAGATY` – percentily čakania (doručené hneď z RAM = 0) a dekódovania, len čísla.
    #[test]
    fn h142_kratky_riadok_s_percentilmi() {
        assert_eq!(percentil(&[], 0, 50), None);
        assert_eq!(percentil(&[10, 20, 30, 40], 0, 50), Some(20));
        assert_eq!(percentil(&[10, 20, 30, 40], 0, 95), Some(40));
        assert_eq!(percentil(&[100], 3, 50), Some(0));
        assert_eq!(percentil(&[100], 3, 95), Some(100));
        let mut st = Statistika { siet: 3, karta: 1, ram: 2, chyby: 1, loga: 2, ..Default::default() };
        for ms in [900, 100, 4000, 50] {
            st.cakania_ms.push(ms);
        }
        for d in [140, 260, 90] {
            st.dekodovane(Duration::from_millis(d));
        }
        assert_eq!(
            st.riadok_kratky().unwrap(),
            "PLAGATY nacitanych=6 z_pamate=3 z_karty=1 zo_siete=3 loga=2 cakanie_ms_p50/p95=50/4000 \
             dekod_ms_p50/p95=140/260 chyb=1 nahlad=nie"
        );
        assert!(Statistika::default().riadok_kratky().is_none());
        let bez = Statistika { ram: 2, ..Default::default() }.riadok_kratky().unwrap();
        assert!(bez.ends_with("cakanie_ms_p50/p95=0/0 dekod_ms_p50/p95=-/- chyb=0 nahlad=nie"), "{bez}");
        // H147: aspoň jeden náhľad servera zo siete
        let s = Statistika { siet: 1, nahlady: 1, ..Default::default() }.riadok_kratky().unwrap();
        assert!(s.ends_with(" nahlad=ano"), "{s}");
        assert!(je_nahlad_servera("https://s/api/v1/images/p1?uid=u&sig=x&w=300"));
        assert!(je_nahlad_servera("http://s/i?w=40"));
        assert!(!je_nahlad_servera("http://s/i?sig=x") && !je_nahlad_servera("http://s/w=40"));
        assert!(!je_nahlad_servera("http://s/i?sig=x&w=") && !je_nahlad_servera("http://s/i?ww=3"));
    }

    /// **H142:** stiahnuté plagáty obrazovky sa na kartu kódujú a zapisujú až pri nečinnosti (nie po 12 medzi
    /// viditeľnými) a po 12 na jedno otvorenie karty; RAM 112 MiB → čaká najviac 64.
    #[test]
    fn h142_zapis_na_kartu_az_pri_necinnosti() {
        assert_eq!(zapis_po(32 << 20), 24);
        assert_eq!(zapis_po(112 << 20), ZAPIS_PO_NAJVIAC);
        assert_eq!(zapis_po(1 << 20), ZAPIS_PO);
        let dir = priecinok("h142-zapis");
        let s = server(30, 2);
        let (pl, _riadky) = sluzba_s_kartou(
            &s,
            karta_skusky(&dir),
            LimityPamate { ram: 112 << 20, ..limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG) },
        );
        let (d, rx) = kanal();
        pl.nastav("a", d, (0..30).map(z).collect());
        // pred H142 tu už bolo na karte 12 (vlákno ich po 12. plagáte zakódovalo a zapísalo pred 13.)
        prijmi(&rx, 20);
        assert_eq!(citaj_index(&dir, false).len(), 0, "kým sa doručuje, na kartu sa nepíše");
        prijmi(&rx, 10);
        let od = Instant::now();
        while citaj_index(&dir, false).len() < 30 && od.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(citaj_index(&dir, false).len(), 30, "pri nečinnosti všetko na kartu");
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
    }

    /// **H142:** poistka proti stratenému zobudeniu – vlákno, ktoré zaspalo s prácou vo fronte, ju vezme najneskôr
    /// po [`POISTKA_ZOBUDENIA`] aj bez zobudenia; počet v riadku `PLAGATY` (`zobudene_casom=1`).
    #[test]
    fn h142_poistka_strateneho_zobudenia() {
        let s = server(2, 0);
        let (pl, riadky) = sluzba_so_zaznamom(&s, 1, Teplo::ziadne());
        let (d, rx) = kanal();
        // vlákno „zostavuje dávku“ (H88) – z fronty sa neberie; potom sa to zmení bez zobudenia
        pl.v.stav().vybera = 1;
        pl.nastav("a", d, vec![z(0)]);
        std::thread::sleep(Duration::from_millis(100));
        assert!(rx.try_recv().is_err());
        pl.v.stav().vybera = 0;
        let t = Instant::now();
        rx.recv_timeout(Duration::from_secs(10)).expect("poistka");
        assert!(t.elapsed() <= POISTKA_ZOBUDENIA + Duration::from_secs(1), "{:?}", t.elapsed());
        let r = cakaj_riadok(&riadky, "PLAGATY");
        assert!(r.ends_with(" zobudene_casom=1"), "{r}");
        pl.skonci();
    }

    /// **H142:** priebežný riadok dávky ukáže fázu, ktorá beží dlho (sieť, karta, brána …), bez adries.
    #[test]
    fn h142_priebezny_riadok_s_fazou() {
        let s = server(2, 1500);
        let (pl, riadky) = sluzba_so_zaznamom(&s, 1, Teplo::ziadne());
        let (d, _rx) = kanal();
        pl.nastav("a", d.clone(), vec![z(0)]);
        cakaj_na_prvu(&s);
        std::thread::sleep(Duration::from_millis(1100));
        {
            let mut st = pl.v.stav();
            st.stat.siet = 1;
            st.riadok_kazdych = Duration::ZERO;
        }
        pl.nastav("b", d, vec![z(1)]);
        let r = cakaj_riadok(&riadky, "priebežne");
        assert!(r.contains(" ms (sieť)"), "{r}");
        pl.skonci();
    }

    /// H142: „fotografický“ JPEG `w × h` (prechody a šum xorshift) – veľkosťou ako originály servera S3 na 02
    /// (denník 8. 12.: `prenos … (643 kB)` na plagát).
    fn jpeg_fotka(w: usize, h: usize, sum: u32) -> Vec<u8> {
        let mut x: u32 = 0x9e37_79b9;
        let v: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                let (px, py) = (i % w, i / w);
                let n = (x % sum) as usize;
                [
                    ((px * 200 / w) + n).min(255) as u8,
                    ((py * 180 / h) + n / 2).min(255) as u8,
                    (((px + py) % 256) / 2 + n).min(255) as u8,
                ]
            })
            .collect();
        let o = Obraz::novy(w, h, Model::Rgb, false, Vzorky::U8(v)).unwrap();
        orchidea_formaty::jpeg::zapis(&o, &Default::default()).unwrap()
    }

    /// H142: percentily (p50, p95, max) v ms.
    fn p50_p95_max(mut v: Vec<f64>) -> (f64, f64, f64) {
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let p = |q: usize| v[((q * v.len()).div_ceil(100)).clamp(1, v.len()) - 1];
        (p(50), p(95), *v.last().unwrap())
    }

    /// H142: prijme `n` doručení – čakanie každého v ms od `t`.
    fn prijmi_casy(rx: &std::sync::mpsc::Receiver<(String, Plagat)>, n: usize, t: Instant) -> Vec<f64> {
        (0..n)
            .map(|_| {
                rx.recv_timeout(Duration::from_secs(120)).expect("plagát");
                t.elapsed().as_secs_f64() * 1000.0
            })
            .collect()
    }

    /// **Meranie H142** (ručne: `cargo test -p sklenik-klic --bin klic h142_meranie -- --ignored --nocapture`;
    /// lokálny skúšobný server v pamäti, nič zo skutočnej siete):
    /// 1. dekódovanie originálu ~640 kB (2000 × 3000) na kartu 200 bodov – celé (DCT 1/8), len entropické dekódovanie
    ///    (koeficienty, bez IDCT – podiel Huffmana), plné 1:1;
    /// 2. dve obrazovky S3 po 30 origináloch **v teple** (CPU po jednom), 3 vlákna, sieť ≈ 0,6 × dekódovanie, pomalá
    ///    karta (zápis súboru ≈ 0,45 × dekódovanie – pomer ako na 02 8. 12.: server+prenos ~150 ms, dekódovanie
    ///    ~250 ms, zápis ~110 ms) – p50/p95/max čakania;
    /// 3. logá IPTV: 44 log, mriežka 128 × 64, potom riadky 96 × 54, potom nový beh (karta) a iné rozloženie
    ///    112 × 60 – koľko log zo siete a čakanie.
    #[test]
    #[ignore]
    fn h142_meranie() {
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        let najlepsi = |f: &mut dyn FnMut()| {
            (0..5)
                .map(|_| {
                    let t = Instant::now();
                    f();
                    t.elapsed()
                })
                .min()
                .unwrap()
        };
        // 1. dekódovanie originálu (šum tak, aby mal aspoň ~600 kB – ako originály S3 na 02)
        let orig = [6, 8, 10, 12, 16, 24, 40]
            .into_iter()
            .map(|sum| jpeg_fotka(2000, 3000, sum))
            .find(|b| b.len() >= 600 << 10)
            .unwrap();
        let cele = najlepsi(&mut || {
            dekoduj(&orig, 200).unwrap();
        });
        let entropia = najlepsi(&mut || {
            orchidea_formaty::jpeg::citaj_koeficienty(&orig, &limity()).unwrap();
        });
        let plne = najlepsi(&mut || {
            orchidea_formaty::jpeg::citaj(&orig, &limity()).unwrap();
        });
        let p = dekoduj(&orig, 200).unwrap();
        let karta = na_jpeg(&p).unwrap();
        let z_karty = najlepsi(&mut || {
            dekoduj(&karta, 200).unwrap();
        });
        println!(
            "H142 dekódovanie originálu 2000 × 3000 ({} kB) na 200 bodov: spolu {:.1} ms, z toho entropické \
             (koeficienty) {:.1} ms ({:.0} %); plné 1:1 {:.1} ms; zmenšený z karty ({} kB) {:.2} ms",
            orig.len() / 1024,
            ms(cele),
            ms(entropia),
            100.0 * entropia.as_secs_f64() / cele.as_secs_f64(),
            ms(plne),
            karta.len() / 1024,
            ms(z_karty)
        );
        // 2. dve obrazovky S3 v teple – pevné časy (porovnanie pred/po nezávislé od záťaže stroja): sieť 20 ms, zápis
        // 15 ms na súbor (pomer k dekódovaniu ~25 ms v službe ako na 02: ~120 ms sieť, ~110 ms zápis, ~200 ms dekódovanie)
        let (siet, zapis) = (20u64, 15u64);
        let zo = |i: usize| Ziadost {
            kluc: format!("o{i}"),
            adresy: vec![format!("http://s/o{i}.jpg")],
            sirka: 200,
            povolena: None,
            titul: None,
        };
        for opakovanie in 0..3 {
            let s = Arc::new(Server { oneskorenie: Duration::from_millis(siet), ..Default::default() });
            for i in 0..60 {
                s.obrazky.lock().unwrap().insert(format!("http://s/o{i}.jpg"), orig.clone());
            }
            let dir = priecinok(&format!("h142-meranie-s3-{opakovanie}"));
            let riadky = Arc::new(Mutex::new(Vec::new()));
            let (s2, r2) = (Arc::clone(&s), Arc::clone(&riadky));
            let pl = Plagaty::s_limitmi(
                3,
                Arc::new(move || Box::new(StahovacServera::novy(Arc::clone(&s2))) as Box<dyn Stahovac>),
                Some(karta_skusky(&dir)),
                Box::new(move |r| {
                    assert!(!r.contains("http") && !r.contains("://"), "{r}");
                    r2.lock().unwrap().push(r);
                }),
                LimityPamate { ram: 112 << 20, ..limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG) },
                Teplo { citaj: Box::new(|| Some(60.0)), ciel: 55.0 },
            );
            pl.v.zapis_oneskorenie_ms.store(zapis, Ordering::SeqCst);
            for obrazovka in 0..2 {
                let (d, rx) = kanal();
                let t = Instant::now();
                pl.nastav("s3", d, (obrazovka * 30..obrazovka * 30 + 30).map(zo).collect());
                let (p50, p95, max) = p50_p95_max(prijmi_casy(&rx, 30, t));
                let na_karte = citaj_index(&dir, false).len();
                println!(
                    "H142 S3 [{opakovanie}] obrazovka {} (30 originálov, v teple, sieť {siet} ms, zápis {zapis} ms/súbor): \
                     čakanie p50 {p50:.0} ms, p95 {p95:.0} ms, posledný {max:.0} ms; na karte pri poslednom {na_karte}",
                    obrazovka + 1
                );
            }
            pl.skonci();
            for r in riadky.lock().unwrap().iter().filter(|r| r.starts_with("PLAGATY")) {
                println!("H142 riadok: {r}");
            }
            let _ = fs::remove_dir_all(&dir);
        }
        // 3. logá IPTV – iný obdĺžnik (mriežka, riadky, iné rozloženie po novej verzii)
        let mut x: u32 = 0x1234_5679;
        let (lw, lh) = (400, 225);
        let v: Vec<u8> = (0..lw * lh)
            .flat_map(|i| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                let (px, py) = (i % lw, i / lw);
                let a = if px < lw / 10 || px > lw * 9 / 10 { 0 } else { 255 };
                [(px * 255 / lw + (x % 24) as usize).min(255) as u8, (py * 255 / lh) as u8, 90, a]
            })
            .collect();
        let logo = orchidea_formaty::png::zapis(
            &Obraz::novy(lw, lh, Model::Rgb, true, Vzorky::U8(v)).unwrap(),
            &Default::default(),
        )
        .unwrap();
        let s = Arc::new(Server { oneskorenie: Duration::from_millis(siet / 3 + 1), ..Default::default() });
        for i in 0..44 {
            s.obrazky.lock().unwrap().insert(format!("http://s/l{i}.png"), logo.clone());
        }
        let zlb = |i: usize, w: usize| Ziadost {
            kluc: format!("l{i}"),
            adresy: vec![format!("http://s/l{i}.png")],
            sirka: w,
            povolena: None,
            titul: None,
        };
        let dir = priecinok("h142-meranie-loga");
        let mut pred = 0;
        for (beh, (w, h)) in [(0, (128, 64)), (0, (96, 54)), (1, (112, 60))] {
            let pl = sluzba(&s, 3, Some(&dir));
            let (d, rx) = kanal();
            let t = Instant::now();
            pl.nastav_druh("loga", d, Druh::Logo { vyska: h }, (0..44).map(|i| zlb(i, w)).collect());
            let (p50, p95, max) = p50_p95_max(prijmi_casy(&rx, 44, t));
            let n = s.ziadosti.lock().unwrap().len();
            println!(
                "H142 logá {w} × {h} (beh {beh}, logo {} kB): zo siete {}, čakanie p50 {p50:.0} ms, p95 {p95:.0} \
                 ms, posledné {max:.0} ms",
                logo.len() / 1024,
                n - pred
            );
            pred = n;
            // zápis na kartu (nečinnosť) – potom koniec behu (počet súborov sa 300 ms nezmenil)
            let (od, mut posledny, mut stabilny) = (Instant::now(), 0, Instant::now());
            while od.elapsed() < Duration::from_secs(30) {
                let n = citaj_index(&dir, false).len();
                if n != posledny {
                    (posledny, stabilny) = (n, Instant::now());
                } else if n >= 44 && stabilny.elapsed() > Duration::from_millis(300) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            pl.skonci();
        }
        let _ = fs::remove_dir_all(&dir);
    }

    /// **H152 (nález H150 D3):** `dopis` s termínom 2 s ho neprekročí ani zápisom (40 čakajúcich, zápis 110 ms na
    /// súbor ako 02 X96 – skúška H150: 2,70 s), aj keď práve zapisuje vlákno služby (jeho zápis sa zastaví pred
    /// ďalším súborom a dobehne, kým `dopis` skončí – žiadny rozpísaný súbor pri konci procesu). Nič sa nestratí:
    /// zapísané + čakajúce = 40; po termíne služba na kartu nezapisuje (ani nečinná – žiadne kolá naprázdno).
    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá dočasný priečinok")]
    fn h152_dopis_neprekroci_termin_ani_zapisom() {
        for zapisuje_sluzba in [false, true] {
            let dir = priecinok(if zapisuje_sluzba { "h152-dopis-b" } else { "h152-dopis-a" });
            let s = server(40, 0);
            let s2 = Arc::clone(&s);
            let pl = Plagaty::s_limitmi(
                2,
                Arc::new(move || Box::new(StahovacServera::novy(Arc::clone(&s2))) as Box<dyn Stahovac>),
                Some(karta_skusky(&dir)),
                Box::new(|_| {}),
                LimityPamate { ram: 112 << 20, ..limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG) },
                Teplo::ziadne(),
            );
            pl.v.zapis_oneskorenie_ms.store(110, Ordering::SeqCst);
            pl.obrazovka(false);
            let (d, rx) = kanal();
            pl.nastav("a", d, (0..40).map(z).collect());
            prijmi(&rx, 40);
            cakaj_ziadosti(&s, &pl, 40);
            if zapisuje_sluzba {
                pl.obrazovka(true);
                let od = Instant::now();
                while !pl.v.stav().karta.zapis_bezi && od.elapsed() < Duration::from_secs(5) {
                    std::thread::sleep(Duration::from_millis(2));
                }
                assert!(pl.v.stav().karta.zapis_bezi, "služba zapisuje");
            }
            let t = Instant::now();
            let r = pl.dopis(Duration::from_secs(2)).unwrap();
            let trvalo = t.elapsed();
            println!("H152 dopis (služba zapisuje: {zapisuje_sluzba}) trval {trvalo:?}: {r}");
            // H158 (nález H157 D3): hranica je sľub `dopis` (termín + DOPIS_DOBEH), nie rýchlosť stroja (pod záťažou
            // 1,99 s aj 2,01 s); počet zapísaných podľa stroja – podstatné je, že sa nič nestratí
            assert!(
                trvalo <= Duration::from_secs(2) + DOPIS_DOBEH,
                "služba zapisuje {zapisuje_sluzba}: {trvalo:?} – {r}"
            );
            assert!(!pl.v.stav().karta.zapis_bezi, "služba zapisuje {zapisuje_sluzba}: zápis dobehol");
            let zapisanych = citaj_index(&dir, false).len();
            let caka = {
                let st = pl.v.stav();
                st.karta.na_kodovanie.len() + st.karta.na_zapis.len()
            };
            assert!(zapisanych >= 1, "služba zapisuje {zapisuje_sluzba}: zapísaných {zapisanych} – {r}");
            assert_eq!(zapisanych + caka, 40, "služba zapisuje {zapisuje_sluzba}: {r}");
            // po termíne služba nezapisuje ani pri nečinnosti
            pl.obrazovka(true);
            std::thread::sleep(Duration::from_millis(300));
            assert_eq!(citaj_index(&dir, false).len(), zapisanych, "služba zapisuje {zapisuje_sluzba}");
            assert!(!pl.v.stav().karta.zapis_bezi);
            pl.skonci();
            let _ = fs::remove_dir_all(&dir);
        }
    }

    /// **H158 (nález H157 D3):** po začiatku `dopis` (koniec procesu Domova) služba **nový** zápis na kartu nezačne –
    /// ani keď `dopis` skončil hneď (nič nečakalo, `pred == 0`) a termín ešte neuplynul. Predtým to bránil len
    /// termín: medzi koncom `dopis` a termínom smela služba začať `fs::write` a proces mohol skončiť počas neho.
    /// Termín 600 s – rozhoduje príznak, nie čas stroja.
    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá dočasný priečinok")]
    fn h158_po_zaciatku_dopisu_sluzba_nezacne_zapis() {
        let dir = priecinok("h158-dopis");
        let s = server(10, 0);
        let s2 = Arc::clone(&s);
        let pl = Plagaty::s_limitmi(
            2,
            Arc::new(move || Box::new(StahovacServera::novy(Arc::clone(&s2))) as Box<dyn Stahovac>),
            Some(karta_skusky(&dir)),
            Box::new(|_| {}),
            LimityPamate { ram: 112 << 20, ..limity_skusky(NAJVIAC_KARTA, NAJVIAC_KARTA_LOG) },
            Teplo::ziadne(),
        );
        pl.obrazovka(false);
        assert_eq!(pl.dopis(Duration::from_secs(600)), None, "nič nečaká – bez riadku");
        // plagáty doručené až po začiatku konca procesu (sťahovanie dobehlo) – na kartu už nie
        let (d, rx) = kanal();
        pl.nastav("a", d, (0..10).map(z).collect());
        prijmi(&rx, 10);
        cakaj_ziadosti(&s, &pl, 10);
        pl.obrazovka(true);
        std::thread::sleep(Duration::from_millis(300));
        assert!(!pl.v.stav().karta.zapis_bezi, "zápis nezačal");
        assert_eq!(citaj_index(&dir, false).len(), 0, "po začiatku dopisu nič na kartu");
        let caka = {
            let st = pl.v.stav();
            st.karta.na_kodovanie.len() + st.karta.na_zapis.len()
        };
        assert_eq!(caka, 10, "nič sa nestratilo (zapíše sa nabudúce – stiahne znova)");
        pl.skonci();
        let _ = fs::remove_dir_all(&dir);
    }
}
