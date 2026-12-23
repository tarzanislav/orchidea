# Ikony počasia ORCHIDEA (H383)

Ikony panela Počasie na Domove (TV). Program ich pri zostavení zabuduje (`tv/build.rs`) a zmenší **raz** pre každý
rozmer na obrazovke (`tv/src/ikony_pocasia.rs`), nie pri každom snímku. Kým súbor nie je, ikonu nakreslí kód
(`vzhlad/src/ikony_pocasia.rs` – vektorovo, v štýle ORCHIDEA); náhľad všetkých:
`cargo run --release -p orchidea-vzhlad --example ikony_pocasia /tmp/ikony.png`.

## Súbory

PNG s priehľadnosťou, štvorec, **najviac 256 × 256** (krabička ich drží v programe – väčšie zbytočne zväčšia
program; program aj tak kreslí najviac ~200 bodov), meno presne podľa zoznamu:

| súbor | kód WMO (Open-Meteo) |
|---|---|
| `01-jasno-den.png`, `02-jasno-noc.png` | 0 (deň / noc podľa `is_day`) |
| `03-takmer-jasno-den.png`, `04-takmer-jasno-noc.png` | 1 |
| `05-polojasno-den.png`, `06-polojasno-noc.png` | 2 |
| `07-zamracene.png` | 3 |
| `08-hmla.png` | 45 |
| `09-namraza-hmla.png` | 48 |
| `10-mrholenie.png` | 51, 53, 55 |
| `11-mrznuce-mrholenie.png` | 56, 57 |
| `12-dazd.png` | 61, 63 |
| `13-silny-dazd.png` | 65 |
| `14-mrznuci-dazd.png` | 66, 67 |
| `15-sneh.png` | 71, 73 |
| `16-silne-snezenie.png` | 75 |
| `17-snehove-zrnka.png` | 77 |
| `18-prehanky-den.png`, `19-prehanky-noc.png` | 80, 81 |
| `20-silne-prehanky.png` | 82 |
| `21-snehove-prehanky-den.png`, `22-snehove-prehanky-noc.png` | 85, 86 |
| `23-burka.png` | 95 |
| `24-burka-s-krupobitim.png` | 96, 99 |
| `25-vietor.png`, `26-zrazky.png`, `27-teplomer.png` | pomocné (vietor, zrážky, pocitová teplota) |
| `28-vychod-slnka.png`, `29-zapad-slnka.png` | východ a západ slnka |

Ostatné kódy tabuľky WMO 4677 dostanú ikonu podľa hrubého stavu (jasno, polojasno, zamračené, hmla, dážď, sneh,
búrka). V téme s vysokým kontrastom kreslí ikony vždy kód (farby témy).

**Pôvod súborov:** ikony vytvára vlastník projektu nástrojom na tvorbu obrázkov; do priečinka ich pridá vlastník
alebo vlákno A s jeho súhlasom (ako `grafika/start/start.png`).
