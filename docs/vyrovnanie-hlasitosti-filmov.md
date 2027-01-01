# Vyrovnanie hlasitosti filmov na krabičkách

Tichá reč sa zosilní a výbuch stíši, takže sa film dá pozerať večer bez ovládača v ruke. Platí pre filmy, seriály,
IPTV aj archív. Hudba v LÝRE má vlastné vyrovnanie a táto voľba sa jej netýka.

## Voľba

**Nastavenia → Zvuk → Vyrovnanie hlasitosti filmov**, počas filmu aj **▲ (okno Zvuk a titulky) → Vyrovnať zvuk**.
Prepnutie platí hneď.

| Voľba | Čo robí |
|---|---|
| **Vypnuté** (predvolené) | zvuk ide ďalej bez zmeny |
| **Automaticky** | zvuk sa len meria; pri prvom veľkom výkyve sa vyrovnanie plynule zapne a ostane do konca filmu. Nabudúce je pri tom istom filme zapnuté od začiatku |
| **Vždy** | od začiatku každého filmu |

Keď ide AC-3 alebo E-AC-3 priamo do televízora, krabička zvuk nedekóduje a vyrovnať ho nemôže. Nastavenia to povedia
jednou vetou a okno prehrávača voľbu neponúkne. Živá televízia okno Zvuk a titulky nemá, platí v nej voľba z Nastavení.

## Kedy sa Automaticky zapne

Nič sa neskenuje ani nesťahuje vopred. Meria sa hlasitosť podľa ITU-R BS.1770 a EBU Tech 3341, prahy sú vlastné
(`lyra/ladenie/src/vykyv.rs`):

- **Základ** je obvyklá hlasitosť reči: medián trojsekundovej hlasitosti za posledné dve minúty bez ticha.
- **Veľký výkyv** je aspoň 15 LU nad základom a nad −15 LUFS, spolu aspoň pol sekundy z jednej sekundy. Stačí jeden.
- **Menší výkyv** je aspoň 10 LU nad základom a nad −20 LUFS a do 15 s sa skončí. Treba tri za desať minút.

Jediné klepnutie je prikrátke, hudba titulkov pridlhá. Veľmi hlasná hudba hneď po tichej reči vyrovnanie zapnúť môže.

## Poistky

- **Plynulosť:** pri zapnutí uprostred filmu sa zisk mení najviac o 12 dB za sekundu, pri zásahu tepla o 3 dB za
  sekundu. Špičky stráži obmedzovač (−1 dBTP).
- **Obraz a zvuk:** obmedzovač zvuk oneskorí o 5 ms. Hodiny prehrávania s tým počítajú a dorovnajú sa spojito.
- **Teplo:** vyrovnanie aj meranie sa vypne 1 °C pred teplotou, pri ktorej strážca začne film brzdiť, a vráti sa po
  vychladnutí o 3 °C. Strážca teplotu zverejňuje raz za 30 s.
- **Záťaž:** keby úprava sama brala viac než 15 % jadra, vypne sa do konca filmu.

## Súkromie a záznam

Na karte je len voľba a najviac 200 jednosmerných odtlačkov filmov (slot `DOMOV/vyrovnanie-filmov`). Odtlačky ani názvy
nejdú do denníka, hlásení ani k zberaču. Raz za film je v denníku riadok bez názvu, len keď sa vyrovnávalo alebo meralo:

`FILM_VYROVNANIE rezim=automaticky zaplo_s=1312 zisk_min=-9.8 zisk_max=11.4 procesor_promile=14 teplo=0 pretazenie=nie`

(`zaplo_s` = miesto filmu, na ktorom sa vyrovnanie zaplo; `-` = nezaplo sa.)

## Záťaž

`cargo run --release -p lyra-ladenie --example zataz_filmu`, jedno jadro servera x86 (1. 1. 2027), tisíciny jadra:

| Zvuk | Vypnuté | Len meranie | Vyrovnávanie |
|---|---|---|---|
| 2.0 | 0 | 0,3 | 1,1 |
| 5.1 | 0 | 0,9 | 2,2 |

Na krabičke to zatiaľ zmerané nie je; skutočnú hodnotu ukáže `procesor_promile`.
