# LÝRA vo Windows – hudba a rádiá (H492, zvuk H494)

Motor karty LÝRA v programe pre Windows. Pre stránku ho opisujú typy `Ly…` v `pc/rozhranie/src/program/most.ts`,
vymyslené údaje sú v `pc/rozhranie/nastroje/skusobna-lyra.mjs`. Pravidlá krabičiek sú v `lyra-moje-media.md`.

**Stav 31. 12. 2026:** knižnica, rad, obľúbené, zoznamy, rádiá, skladby bez medzery, vyrovnanie hlasitosti, 432 Hz, tón A,
vizualizér a sledovanie priečinkov sú hotové a pokryté skúškami na Linuxe. **Vo Windows to ešte nikto nespustil
a nepočul**; časti len pre Windows (výstup zvuku, sledovanie priečinkov) prešli iba kontrolou typov.

## Kde je čo

| Súbor (`aplikacia/stahovac/src/…`) | Čo robí |
|---|---|
| `hudba.rs` | vstup do hudby: priečinky, kedy čítať, hotová knižnica, obaly |
| `hudba/vlakno.rs` | vlákno na pozadí: čo sa v priečinkoch zmenilo, prečíta, zostaví knižnicu, uloží |
| `hudba/priecinky.rs`, `citanie.rs` | súbory v priečinku; značky, trvanie a kvalita jedného súboru |
| `hudba/index.rs` | uložené údaje súborov `pamat/hudba.txt` |
| `hudba/albumy.rs` | zoskupenie do albumov |
| `hudba/kniznica.rs` | hotová knižnica v pamäti: radenie, hľadanie, žánre, interpreti |
| `hudba/obaly.rs` | zmenšené obaly v `pamat/hudba-obaly` (najviac 200 MB) |
| `hudba/text.rs` | slovenská abeceda, porovnávanie bez diakritiky, Windows-1250 v starých MP3 |
| `hudba/rad.rs` | rad skladieb, čistá logika bez zvuku |
| `hudba/moje.rs` | obľúbené, naposledy hrané, zoznamy, vlastné rádiá: `lyra.txt` v priečinku programu |
| `hudba/radio.rs` | otvorenie rádia (priamy prúd, HLS, `.m3u`, `.pls`) a overenie adresy od človeka |
| `hudba/sledovanie.rs` | vo Windows povie, že do priečinka niečo pribudlo |
| `riadenie/lyra.rs` | príkazy `ly_*`; `lyra/tvar.rs` tvar odpovedí, `lyra/radia.rs` zoznam rádií, `lyra/hra.rs` dielo pre prehrávač |

Zvuk je mimo motora:

| Súbor | Čo robí |
|---|---|
| `lyra/ladenie/src/hudba.rs` | úprava zvuku: zisk skladby, 432 Hz, obmedzovač, tón A; prežije prechod na ďalšiu skladbu |
| `lyra/ladenie/src/spektrum.rs` | 48 stĺpcov vizualizéra s časom, kedy majú zaznieť |
| `pc/prehravanie/src/prehravac/nadvazanie.rs` | ďalšia skladba v tom istom výstupe, prepnutie stavu na hranici |
| `pc/prehravanie/src/odhad.rs` | hlasitosť skladby, ktorá ju nemá v značkách, odhadnutá pred hraním |
| `pc/okno/src/prehravac/hudba.rs` | príprava ďalšej skladby s motorom, vlákno vizualizéra |
| `media/src/mp4.rs`, `mpa_subor.rs` | presný koniec skladby v M4A a v MP3 po posune |

Ďalej `pc/okno/src/prehravac/riadic.rs` (vlákno prehrávača), `pc/okno/src/main.rs` (výber priečinka s hudbou, žiadosti
motora) a `lyra/prud/src/zivy.rs` (hlásenie názvu skladby z rádia).

## Ako to funguje

- **Čítanie.** Nič nebeží, kým človek kartu neotvorí. Potom sa ukáže uložená knižnica a na pozadí sa porovnajú mená,
  veľkosti a časy súborov; otvoria sa len nové a zmenené. Kým sa číta, knižnica sa priebežne dopĺňa. Otvorená karta
  kontrolu zopakuje najskôr po desiatich minútach. Súbory človeka sa len čítajú.
- **Číslo skladby** dostane súbor, keď ho program uvidí prvý raz, a nechá si ho po úprave značiek aj po presunutí
  (rovnaká veľkosť a čas). Súbor, ktorý zmizol, sa pamätá 90 dní, preto obľúbené a zoznamy prežijú aj odpojený disk.
- **Nový formát** v `media/` (Vorbis, WAV, AIFF od vlákna B): pridať kodek do `citanie::vieme` a zvýšiť
  `index::VERZIA_FORMATOV`. Súbory, ktoré sa predtým prečítať nedali, sa skúsia znova samy. Pri zmene toho, čo sa zo
  súborov číta, zvýšiť `VERZIA`.
- **Nové súbory** (Windows): kým je karta otvorená a pol hodiny potom, systém ohlási zmenu v priečinku a po dvoch sekundách
  pokoja sa priečinky skontrolujú. Vlákno dovtedy spí. Keď do priečinka niečo zapisuje stále, kontroluje sa najviac raz za
  minútu. Sledujú sa len pevné disky; na sieťovom, vymeniteľnom a na Linuxe ostáva kontrola po desiatich minútach.
- **Knižnica sa po zostavení nemení**, nová ju nahradí celú. Príkazy preto nečakajú na disk ani na zámok.
- **Rad drží program.** `ly_prehrat` naplní rad a pošle oknu `ZiadostOkna::Prehraj`. Prehrávač si dielo vypýta cez
  `Hostitel::otvor`; skladba má odkazy na suseda, na pokračovanie po konci a po chybe. Čo hrá naozaj, sa rozhodne až pri
  otvorení, lebo rad sa medzitým mohol zmeniť.
- **Zmena radu a pripravená skladba.** Motor pri každej zmene toho, čo má po hrajúcej nasledovať (posun, zaradenie, odobratie,
  náhodné poradie, opakovanie), zvýši číslo v `Platnost`. Prehrávač ho overuje pred každým krokom, takže stará pripravená
  skladba neplatí hneď, nie až keď príde správa `ZiadostOkna::ZmenaRadu`. Rad sa posunie, až keď ďalšia naozaj zaznie
  (`"krok":"dohrala"` s jej číslom `k`).
- **Súkromie.** Názvy, mená, cesty a adresy idú len na obrazovku. `Debug` typov knižnice ich neukáže; na to je skúška
  `vypisy_su_bez_nazvov` a `radia_a_sukromie`.

## Zvuk

- **Bez medzery.** Pätnásť sekúnd pred koncom si slučka vypýta ďalšiu skladbu. Súbor sa na pozadí otvorí (roztočí sa disk,
  odhadne sa hlasitosť) a po poslednej vzorke hrajúcej ide do toho istého výstupu hneď prvá vzorka ďalšej. Výplň kodéra sa
  vynechá: MP3 podľa značky LAME/Info, M4A podľa `iTunSMPB`, `stts` alebo zoznamu úprav, Opus podľa pre-skip a konca; FLAC ju
  nemá. Názov, dĺžka a poloha sa prepnú v jednej udalosti, keď ďalšia zaznie.
- **Iná frekvencia alebo počet reproduktorov:** nový výstup sa otvorí a naplní vopred a pustí sa, keď starý dohráva.
  Prevzorkovať na frekvenciu predošlej skladby by medzeru odstránilo celkom, ale zvyšok radu by potom hral prevzorkovaný;
  v jednom albume býva frekvencia rovnaká.
- **Vyrovnanie hlasitosti** (`ly_zvuk.vyrovnat`, predvolene zapnuté, cieľ −18 LUFS). Skladba má **jeden zisk od začiatku do
  konca**: zo značky ReplayGain (album, keď je pred ňou alebo za ňou v rade jej sused z albumu; inak skladba), bez značky
  z odhadu: dvanásť miest po dve sekundy z celej skladby. Zosilní sa najviac o 12 dB a len po rezervu špičky.
  Rádio a skladba, ktorú sa odhadnúť nepodarilo, sa merajú za behu integrovanou hlasitosťou BS.1770: prvých desať sekúnd sa
  zisk hľadá, potom sa mení najviac o 0,5 dB za sekundu a len keď je vedľa aspoň o 1 dB. Špičky stráži obmedzovač −1 dBTP.
  Filmy majú vlastné `vyrovnanie` v príkazoch prehrávača, tieto dve voľby o sebe nevedia.
- **432 Hz** (`ly_zvuk.ladenie`, predvolene vypnuté): výška × 54/55, tempo ostáva. Pri zapnutí počas hrania zaznie štvrť
  sekundy dvakrát, pri vypnutí sa štvrť sekundy preskočí; zvuky sa prelínajú 40 ms.
- **Tón A** (`ton_a` v `ly_hra`) sa meria z pôvodného zvuku, teda aj pri zapnutom ladení ukazuje ladenie nahrávky. Prvý údaj
  je po ôsmich sekundách, po dvadsiatich (pri neistom výsledku po štyridsiatich) sa meranie skončí. `null` ostane aj pri
  hudbe, z ktorej sa ladenie určiť nedá.
- **Vizualizér.** Stránka pošle `ly_vizualizer` s `"ano":true`, keď ho ukáže, a **s `false`, keď zmizne z obrazovky, okno sa
  skryje alebo stránka končí**; motor sám nezistí, že ho nikto nevidí. Potom chodia udalosti `{"vizualizer":[48 čísel]}`
  najviac tridsaťkrát za sekundu a len kým hudba hrá. Prvé prídu asi po pol sekunde, lebo zvuk v zásobníku ešte stĺpce
  nemá. Bez vizualizéra sa nepočíta nič a jeho vlákno neexistuje alebo spí.

## Namerané

Linux, dve jadrá, 20 000 vymyslených skladieb (2,5 GB), `cargo test -- --ignored --nocapture velka_kniznica` a
`--test lyra`:

| Čo | Čas |
|---|---|
| prvé čítanie zo studeného disku SSD | 5,3 s, prvé skladby vidno po 1,2 s |
| ďalšie spustenie | knižnica po 0,20 s, priečinky skontrolované po 0,24 s |
| hľadanie | 1 až 6 ms |
| strana skladieb, albumov, radu | 0,5 až 3,5 ms |
| zapnutie a vypnutie náhodného poradia | do 14 ms |
| 24 nových obalov | 0,14 s |
| pamäť programu | o 21 MB viac |

Na pevnom disku a so skutočnými súbormi to nikto nemeral; čas tam určí hlavne disk.

**Medzera medzi dvoma súbormi jedného tónu** (`media/tests/bez_medzery.rs`, celou cestou `pc/okno` skúška
`rad_bez_medzier`):

| Formát | Vzoriek navyše alebo chýba | Odchýlka fázy na spoji |
|---|---|---|
| FLAC | 0 | 0,0001 rad |
| MP3 (LAME) | 0 | 0,13 rad |
| M4A (AAC) | 0, pred opravou 763 a 877 | 0,22 rad |
| Opus | 0 | 0,12 rad |
| 44,1 → 48 kHz | nový výstup, v skúške 2 ms ticha | – |

Odchýlka pri stratových formátoch je skreslenie kodéra na kraji súboru: rovnakú dá aj FFmpeg. Vo Windows závisí medzera pri
inej frekvencii od toho, ako rýchlo sa rozbehne zvuková karta.

**Podiel jedného jadra** pri hraní skladby (Linux, `zataz_hrania`; bez zvukového systému Windows). Vlákno sa vo všetkých
prípadoch zobudí štyrikrát za sekundu.

| | FLAC | MP3 256 | M4A 256 | Opus 160 |
|---|---|---|---|---|
| ako doteraz, bez úpravy | 0,23 % | 0,31 % | 0,29 % | 0,57 % |
| všetko vypnuté | 0,27 % | 0,32 % | 0,30 % | 0,59 % |
| vyrovnanie (predvolené) | 0,37 % | 0,42 % | 0,41 % | 0,70 % |
| vyrovnanie a vizualizér | 0,46 % | 0,51 % | 0,49 % | 0,79 % |
| vyrovnanie a 432 Hz | 1,9 % | 2,0 % | 2,0 % | 2,4 % |
| odhad hlasitosti, raz za skladbu | 90 ms | 75 ms | 72 ms | 150 ms |

Odhad sa na štyroch skladbách líšil od merania FFmpegu (`ebur128`) najviac o 0,2 LU, na vymyslených s hlasným refrénom
o 0,7 LU. Prvú skladbu, na ktorú človek klikne, zdrží najviac o 0,3 s; z pomalého disku sa dopočíta počas hrania. FLAC bez
tabuľky `SEEKTABLE` sa pri odhade číta takmer celý, lebo miesta sa v ňom hľadajú delením intervalu.

## Čo ostáva vláknu D

1. **Vypočuť vo Windows.** Album naživo alebo zmes (FLAC, potom MP3 a M4A) s okom na prechode: nesmie byť ticho, cvaknutie
   ani zopakovaný kúsok. Skladby zo starých MP3 bez značiek za sebou: rovnako nahlas a bez plynulého stišovania. 432 Hz
   zapnúť a vypnúť počas hrania. Dve skladby s inou frekvenciou. Presunúť ďalšiu skladbu v rade tesne pred koncom
   hrajúcej. Rádio MP3, AAC a HLS. Odpojiť slúchadlá počas hrania.
2. **Nové súbory:** pri otvorenej karte skopírovať album do priečinka; má sa ukázať do niekoľkých sekúnd po dokopírovaní.
3. **Presný výstup** (zvuk do karty bez úprav) z Nastavení.
4. ALAC a iné formáty, ktoré prehrávač nevie, sú medzi preskočenými; stránka ukazuje len ich počet.
5. Odhad hlasitosti by sa dal pamätať v `pamat/hudba.txt`, potom by sa robil len raz za život súboru.
