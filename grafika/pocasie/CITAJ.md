# Ikony počasia ORCHIDEA

29 ikon počasia v štýle „Nočná orchidea v hlbokom modrom tichu“ (perlová biela, ľadová modrá, jemné zlato).

- **Pôvod:** ikony navrhol vlastník projektu pomocou generátora obrázkov ChatGPT (23. 12. 2026) podľa zadania vlákna A.
  Vlastník dal súhlas uložiť ich do repozitára (23. 12. 2026 14:46).
- **Formát v repozitári:** PNG 512 × 512, priehľadné pozadie (zmenšené z originálu 1024 × 1024, filter Lanczos).
  Originály sú u vlastníka.
- `00-prehlad.jpg` – náhľad celej sady na pozadí #0B1630.

| Súbor | Zobrazuje | Kódy WMO (Open-Meteo) |
|---|---|---|
| 01-jasno-den / 02-jasno-noc | jasno | 0 |
| 03-takmer-jasno-den / 04-takmer-jasno-noc | takmer jasno | 1 |
| 05-polojasno-den / 06-polojasno-noc | polojasno | 2 |
| 07-zamracene | zamračené | 3 |
| 08-hmla / 09-namraza-hmla | hmla, námrazová hmla | 45, 48 |
| 10-mrholenie / 11-mrznuce-mrholenie | mrholenie, mrznúce mrholenie | 51, 53, 55 / 56, 57 |
| 12-dazd / 13-silny-dazd / 14-mrznuci-dazd | dážď, silný dážď, mrznúci dážď | 61, 63 / 65 / 66, 67 |
| 15-sneh / 16-silne-snezenie / 17-snehove-zrnka | sneženie, silné sneženie, snehové zrnká | 71, 73 / 75 / 77 |
| 18-prehanky-den / 19-prehanky-noc / 20-silne-prehanky | prehánky | 80, 81 / 82 |
| 21-snehove-prehanky-den / 22-snehove-prehanky-noc | snehové prehánky | 85, 86 |
| 23-burka / 24-burka-s-krupobitim | búrka, búrka s krupobitím | 95 / 96, 99 |
| 25-vietor, 26-zrazky, 27-teplomer, 28-vychod-slnka, 29-zapad-slnka | pomocné ikony | – |

## Ako ich používa program (vlákno C, H383)

- Pri zostavení ich zabuduje `tv/build.rs` (súbory `NN-meno.png`, NN = 01–29 podľa tabuľky; iné súbory, napríklad
  `00-prehlad.jpg`, nie). Program každú ikonu dekóduje a zmenší **raz** pre rozmer na obrazovke (Lanczos v lineárnom
  svetle – `tv/src/ikony_pocasia.rs`), nie pri každom snímku (chladný systém).
- Kód WMO → ikona: `vzhlad/src/ikony_pocasia.rs` (`IkonaPocasia::z_wmo`, deň a noc podľa `is_day`); ostatné kódy
  tabuľky WMO 4677 podľa hrubého stavu (jasno, polojasno, zamračené, hmla, dážď, sneh, búrka).
- **Záloha:** keď súbor chýba alebo sa nedá prečítať, ikonu nakreslí kód (vektorovo, v rovnakých farbách); v téme
  s vysokým kontrastom vždy kód (farby témy). Náhľad ikon kódom:
  `cargo run --release -p orchidea-vzhlad --example ikony_pocasia /tmp/ikony.png`.
- Nový súbor musí mať presné meno zo zoznamu (skúška `h383_mena_zabudovanych_suborov`); väčší ako 512 × 512 netreba –
  na Domove sa kreslí najviac ~130 bodov (pri 4K ~260).
