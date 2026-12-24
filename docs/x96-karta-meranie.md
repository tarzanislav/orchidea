# X96 Max Plus – meranie karty microSD v slote (H407)

Náš zavádzač U-Boot (`u-boot.ext`) na krabičke X96 Max Plus doteraz nenačítal systém z karty v slote. Od H407 skúša
kartu **päťkrát, od najopatrnejšieho nastavenia** (25 MHz s fázou taktu 180° ako pôvodný zavádzač a Linux). Aby sme
bez sériovej konzoly videli, **čo presne karta znesie**, má U-Boot **servisný háčik (servisné meranie)**: ak na USB
kľúči nájde súbor `orchidea-servis.txt`, kartu v 7 nastaveniach prečíta a výsledok zapíše na ten istý USB kľúč do
súboru `orchidea-vysledok.txt`.

**Čo sa zapisuje:** len súbor `orchidea-vysledok.txt` na USB kľúč. Na kartu ani do vnútornej pamäte krabičky
(eMMC, Android) sa nič nezapisuje – karta sa len číta. Z USB kľúča U-Boot prevezme len premennú `skl_servis`.

## Čo treba

- **Prázdny USB kľúč** naformátovaný ako **FAT32** (nie kľúč so systémom ORCHIDEA – ten by sa spustil namiesto karty).
- **Karta v slote s novým obrazom** (zostava CI po H407). Dôležité: pôvodný zavádzač krabičky spúšťa `u-boot.ext`
  **z karty**, ak ju prečíta – preto musí byť **nový `u-boot.ext` aj na karte**. Starý `u-boot.ext` servisný súbor
  nehľadá a nič nezapíše.

## Postup (vlastník)

1. **Na počítači:** zapíš na kartu nový obraz ORCHIDEA (ako doteraz).
2. Na počítači otvor **prvý oddiel karty** (vo Windows sa ukáže ako jednotka) a skopíruj **do koreňa USB kľúča**
   tieto 3 súbory:
   - `s905_autoscript` (koreň karty),
   - `u-boot.ext` (koreň karty),
   - `amlogic/orchidea-servis.txt` (priečinok `amlogic` na karte) – na kľúč **do koreňa**, nie do priečinka.
   Servisný súbor je aj na GitHube:
   https://github.com/tarzanislav/orchidea/blob/main/sklenik/boot/amlogic/orchidea-servis.txt
   (tlačidlo „Download raw file“; ak ho otvoríš v Poznámkovom bloku, konce riadkov Windows nevadia).
3. Kartu a USB kľúč bezpečne odpoj. **Kartu zasuň do slotu** krabičky X96, **USB kľúč do USB portu**.
4. Zapni krabičku a televízor prepni na vstup krabičky.
5. **Počkaj 4 minúty.** Ak sa medzitým spustí ORCHIDEA z karty, je to dobrý výsledok – nechaj ju bežať aspoň do
   konca 4 minút.
6. Vypni krabičku (vytiahni napájanie), vyber **USB kľúč**, na počítači otvor `orchidea-vysledok.txt` a jeho
   **text** prines (skopíruj) do chatu vlákna A. Napíš aj, či sa ORCHIDEA spustila a čo bolo na televízore.
7. Po meraní **zmaž `orchidea-servis.txt` z USB kľúča** (inak by sa meranie opakovalo pri každom štarte s týmto kľúčom).

Ak súbor `orchidea-vysledok.txt` na kľúči **nie je**: náš U-Boot nebežal (pôvodný zavádzač ho nespustil), alebo
nevidel USB kľúč – skús druhý USB port a zopakuj kroky 3–6.

## Výklad výsledkov

Súbor má riadky `meno=hodnota`:

| Riadok | Význam |
|---|---|
| `dg_ver` | verzia merania (`3-H407`) |
| `dg_krok` | posledný dokončený krok; `start-z-karty` = meranie hotové a U-Boot skúšal štart z karty. Ak ostal na `t1` … `t7`, U-Boot sa pri **nasledujúcom** nastavení zasekol |
| `dg_maly` | malý súbor `extlinux/x96.conf` po spustení karty v základnom režime: `ok-<veľkosť šestnástkovo>`, `zle` = čítanie zlyhalo, `karta-sa-nespustila` = karta neodpovedala už pri spustení |
| `dg_t1` … `dg_t7` | nastavenie a výsledok: `<takt>-<fáza>:<1. čítanie>-<2. čítanie>-reg-<register hodín>`; čítanie = celé jadro `amlogic/Image` (`ok` / `zle`); `karta-sa-nespustila` = spustenie karty zlyhalo |
| `dg_r1` … `dg_r3` | registre oneskorenia a doladenia radiča karty (delay1, delay2, adjust) tak, ako ich nechal pôvodný zavádzač |
| `dg_r4` | register nastavenia radiča (cfg) |
| `dg_pokusy` | pokusy o štart z karty v poradí `režim-register`; posledný pred štartom ORCHIDEA je ten, ktorý zabral; `koniec` = nezabral žiadny |

Nastavenia merania (od najopatrnejšieho):

| | takt | fáza | register |
|---|---|---|---|
| t1 | 25 MHz | 180° | 268 |
| t2 | 12 MHz | 180° | 202 |
| t3 | 16 MHz | 180° | 27f |
| t4 | 25 MHz | 270° (pôvodné nastavenie ovládača U-Boot) | 368 |
| t5 | 12 MHz | 270° | 302 |
| t6 | 40 MHz (rýchly režim) | 180° | 259 |
| t7 | 40 MHz (rýchly režim) | 270° (pôvodné nastavenie ovládača U-Boot) | 359 |

Pokusy o štart v `dg_pokusy`: `0-268` = 25 MHz/180°, `0-202` = 12 MHz/180°, `0-` = 25 MHz/270°, `2-259` = 40 MHz/180°,
`2-` = 40 MHz/270°.

**Ako čítať:** ak sú `ok-ok` len pri fáze 180°, potvrdzuje sa hypotéza H407 (fáza taktu 270° nášho U-Bootu); ak sú
`zle` aj pri 12 MHz, príčina je inde (napájanie karty, piny, oneskorenia `dg_r1`–`dg_r3`) – výsledok posúdi vlákno A.

Technické podrobnosti: `sklenik/boot/amlogic/x96-uboot.config` (príkaz štartu), `sklenik/boot/amlogic/orchidea-servis.txt`
(meranie), skúška v simulátore U-Bootu `nastroje/x96_piesok.py` (CI).

## Variant na skúšku: fáza 180° už pri spúšťaní karty (H412, vetva `a-h412-karta180`)

**Prečo:** popis hardvéru nášho U-Bootu dáva radiču karty `amlogic,meson-sm1-mmc` a ovládač preto používa fázu
taktu **270° už pri spúšťaní karty** (`mmc dev`) – skôr, než pokusy H407 zapíšu register hodín. Pôvodný zavádzač
aj Linux používajú 180°. Variant mení **len radič karty** (`mmc@ffe05000`) na `amlogic,meson-axg-mmc` – rovnaký
ovládač, jediný rozdiel je fáza 180° vo všetkých krokoch. Radiče eMMC a SDIO (Wi-Fi) ostávajú bez zmeny; do
vnútornej pamäte krabičky sa nezapisuje nič. Zmena: `sklenik/boot/amlogic/x96-u-boot.dtsi`; CI overí
v dekompilovanom popise z `u-boot.ext`, že radič karty má `axg` a ostatné dva `sm1`.

**Hypotéza (nezmerané):** ak karta zlyhávala pre fázu 270° pri spúšťaní, s týmto variantom sa ORCHIDEA spustí
z karty už pri 1. pokuse (25 MHz). V tomto variante sú aj pokusy „bez zápisu“ (3. a 5.) a meranie t4 a t7 pri
fáze 180° – v servisnom výsledku sa to prejaví v registri hodín (`reg-…`): bity 8–9 = fáza (2 = 180°, 3 = 270°),
teda pri t4 namiesto `…368` hodnota `…268`.

**Postup (vlastník, krabička 02):**

1. Na GitHube otvor zostavy CI vetvy `a-h412-karta180`:
   https://github.com/tarzanislav/orchidea/actions/workflows/sklenik.yml?query=branch%3Aa-h412-karta180
   a v poslednej úspešnej zostave dole v časti **Artifacts** stiahni **`sklenik-rpi`** (obraz karty; na vetve sa
   nevydáva ako „obraz-skusobny“ – to je len pre `main`). V súhrne zostavy má byť riadok „H412 (skúška) … ✅“.
2. Zapíš obraz na kartu, kartu zasuň do slotu krabičky 02 a zapni ju (bez USB kľúča so systémom).
3. Počkaj 4 minúty a napíš do chatu vlákna A, či sa ORCHIDEA spustila z karty a čo bolo na televízore.
4. Ak sa nespustila, urob s touto kartou servisné meranie podľa postupu vyššie (súbory `u-boot.ext`
   a `s905_autoscript` skopíruj z tejto karty) a prines `orchidea-vysledok.txt`.

Vetva sa **nezlučuje**, kým vlastník po meraní nerozhodne.
