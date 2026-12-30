# LÝRA vo Windows – hudba a rádiá (H492)

Motor karty LÝRA v programe pre Windows. Pre stránku ho opisujú typy `Ly…` v `pc/rozhranie/src/program/most.ts`,
vymyslené údaje sú v `pc/rozhranie/nastroje/skusobna-lyra.mjs`. Pravidlá krabičiek sú v `lyra-moje-media.md`.

**Stav 31. 12. 2026:** knižnica, rad, obľúbené, zoznamy, rádiá a napojenie na prehrávač sú hotové a pokryté skúškami na
Linuxe. **Vo Windows to ešte nikto nespustil a nepočul.** Chýba všetko zo zvuku okrem samotného hrania (nižšie).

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
| `riadenie/lyra.rs` | príkazy `ly_*`; `lyra/tvar.rs` tvar odpovedí, `lyra/radia.rs` zoznam rádií, `lyra/hra.rs` dielo pre prehrávač |

Mimo motora: `pc/okno/src/prehravac/riadic.rs` (po konci pustí ďalšiu z radu), `pc/okno/src/main.rs` (výber priečinka
s hudbou, spustenie radu), `lyra/prud/src/zivy.rs` (hlásenie názvu skladby z rádia). `media/`, `lyra/radia`
a `pc/prehravanie` sa nemenili, v poslednom len opis `ROZHRANIE.md`.

## Ako to funguje

- **Čítanie.** Nič nebeží, kým človek kartu neotvorí. Potom sa ukáže uložená knižnica a na pozadí sa porovnajú mená,
  veľkosti a časy súborov; otvoria sa len nové a zmenené. Kým sa číta, knižnica sa priebežne dopĺňa. Otvorená karta
  kontrolu zopakuje najskôr po desiatich minútach. Súbory človeka sa len čítajú.
- **Číslo skladby** dostane súbor, keď ho program uvidí prvý raz, a nechá si ho po úprave značiek aj po presunutí
  (rovnaká veľkosť a čas). Súbor, ktorý zmizol, sa pamätá 90 dní, preto obľúbené a zoznamy prežijú aj odpojený disk.
- **Nový formát** v `media/` (Vorbis, WAV, AIFF od vlákna B): pridať kodek do `citanie::vieme` a zvýšiť
  `index::VERZIA_FORMATOV`. Súbory, ktoré sa predtým prečítať nedali, sa skúsia znova samy. Pri zmene toho, čo sa zo
  súborov číta, zvýšiť `VERZIA`.
- **Knižnica sa po zostavení nemení**, nová ju nahradí celú. Príkazy preto nečakajú na disk ani na zámok.
- **Rad drží program.** `ly_prehrat` naplní rad a pošle oknu `ZiadostOkna::Prehraj`. Prehrávač si dielo vypýta cez
  `Hostitel::otvor`; skladba má odkazy na suseda, na pokračovanie po konci a po chybe. Čo hrá naozaj, sa rozhodne až pri
  otvorení, lebo rad sa medzitým mohol zmeniť.
- **Súkromie.** Názvy, mená, cesty a adresy idú len na obrazovku. `Debug` typov knižnice ich neukáže; na to je skúška
  `vypisy_su_bez_nazvov` a `radia_a_sukromie`.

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

## Čo ostáva vláknu D

1. **Vypočuť vo Windows:** skladby FLAC, MP3, M4A a Opus, prechod na ďalšiu, Predošlá a Ďalšia, koniec radu, odpojený
   disk, rádio MP3, AAC a HLS, názov skladby z rádia.
2. **Bez medzery medzi skladbami albumu.** Dnes sa po konci otvára nové dielo aj nový zvukový výstup, takže medzera je.
   `RadSkladieb::potom` hovorí, čo príde; prehrávač to potrebuje otvoriť vopred a pustiť do toho istého výstupu.
3. **Vyrovnanie hlasitosti a 432 Hz.** Voľby sú uložené (`Nastavenia::lyra`), prehrávač ich ešte neberie. ReplayGain je
   v `Udaje::zosilnenie` (stotiny dB, vrchol v tisícinách); bez neho treba merať (`lyra/ladenie/src/hlasitost.rs`).
4. **Nameraný tón A** (`ton_a` v `ly_hra` je zatiaľ `null`) a **vizualizér** (`ly_vizualizer` nič nerobí). Hodnoty majú ísť
   udalosťou `{"vizualizer":[48 čísel]}`; stránka ju už prijíma.
5. **Nové súbory hneď.** Dnes sa ukážu po ďalšej kontrole. Vo Windows sa dá čakať na zmenu priečinka bez záťaže
   (`ReadDirectoryChangesW`).
6. **Presný výstup** (zvuk do karty bez úprav) z Nastavení.
7. ALAC a iné formáty, ktoré prehrávač nevie, sú medzi preskočenými; stránka ukazuje len ich počet.
