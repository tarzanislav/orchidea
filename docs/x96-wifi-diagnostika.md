# X96 Max Plus – diagnostika čipu Wi-Fi (H419)

**Vetva na skúšku `a-h419-wifi-diag` – NEZLUČOVAŤ.** Nadväzuje na výskum H417 (`docs/wifi-x96-vyskum.md`, vetva
`a-h417-wifi`) a H416 (`docs/bluetooth-x96-vyskum.md`, vetva `a-h416-bluetooth`).

## Čo chceme zistiť

Ktorý čip Wi-Fi/BT je v krabičke X96 Max Plus. Fóra uvádzajú viac variantov (hypotézy, nie zmerané):
Realtek RTL8822CS (`024c:c822`), Amlogic W1, Broadcom/Ampak (`02d0:…`), Qualcomm „Q2“ (`0271:050a`).
Čip sa ozve na zbernici SDIO aj **bez ovládača Wi-Fi** – jadro z neho prečíta výrobcu a čip (CIS karty).

## Čo je na tejto vetve inak

| Časť | Bežné vetvy | H419 |
|---|---|---|
| Linuxový popis hardvéru X96 (`meson-sm1-x96-air*.dtb`) | slot SDIO `mmc@ffe03000` vypnutý (R117, `fdtput … status disabled`) | slot **zapnutý**; CI overí `mmc-pwrseq`, `sdio-pwrseq` (reset GPIOX_6) a takt `wifi32k` (PWM_E 32 kHz) |
| Popis hardvéru U-Bootu | nezmenený | **nezmenený** (mmc 0 = SDIO v U-Boote, H402/H407) – zavádzanie je rovnaké |
| Jadro S905X3 | bez Wi-Fi a BT | stále bez Wi-Fi a BT (CI to stráži); výslovne `CONFIG_PWRSEQ_SIMPLE=y`, `CONFIG_COMMON_CLK_PWM=y` (boli predvolene) |
| KLÍČ | R178 odpojí slot bez ovládača | 45 s po štarte zapíše čip, potom R178 slot odpojí ako doteraz |

KLÍČ (`radice::wifi_sdio`) číta `/sys/bus/platform/devices/ffe03000.mmc/mmc_host/mmcN/mmcN:RRRR/vendor` a `device`
(ak chýbajú, z prvej funkcie `…/mmcN:RRRR:1/`). Výsledok:

- riadok denníka, zberača a čiernej skrinky so značkou `WIFI_SDIO`, napr.
  `WIFI_SDIO (H419) Wi-Fi SDIO výrobca:čip 024c:c822 (Realtek RTL8822CS)`,
  alebo `WIFI_SDIO (H419) SDIO: žiadne zariadenie` (čip neodpovedal),
  alebo `WIFI_SDIO (H419) SDIO: radič sa nespustil` (ovládač radiča čaká na takt alebo reset);
- **obrazovka Stav krabičky** (Domov → Systém → Stav krabičky): riadok **Čip Wi-Fi** hneď pod Doskou;
- záznam samomerania (`MERANIA`): riadok `čip Wi-Fi (H419): …`.

Značka `WIFI_SDIO` je v čiernej skrinke naliehavá – zapíše sa do 1 minúty (nie až o 10 min).

## Ako to vyskúša vlastník

1. Otvorte beh CI tejto vetvy:
   https://github.com/tarzanislav/orchidea/actions/workflows/sklenik.yml?query=branch%3Aa-h419-wifi-diag
   – najnovší zelený beh → dole **Artifacts** → stiahnite **`sklenik-rpi`**.
2. Obraz zo ZIP zapíšte na **náhradný USB kľúč** (nie na ten bežný – ten si odložte).
3. Krabička **02**, **bez karty microSD**, zapojený len tento USB kľúč, sieťový kábel a HDMI.
4. Zapnite a nechajte bežať **3 minúty** (čip sa zapíše 45 s po štarte, čierna skrinka do ďalšej minúty).
5. Pozrite výsledok (stačí jedno):
   - **Domov → Systém → Stav krabičky** → riadok **Čip Wi-Fi**; alebo
   - kľúč vložte do počítača, 2. oddiel, súbor `ORCHIDEA/CIERNA_SKRINKA/SKRINKA.TXT` – riadok s `WIFI_SDIO`
     (čierna skrinka beží len v režime používateľa `rezim=pouzivatel`; inak platí obrazovka alebo `MERANIA`).
6. Napíšte do chatu text riadka (napr. `024c:c822 (Realtek RTL8822CS)`). Fotku obrazovky netreba.
7. Krabičku vypnite a vráťte **bežný kľúč**.

## Riziká

- **Teplo:** slot SDIO a čip bežia najviac ~1 minútu po štarte (bez ovládača Wi-Fi nič nevysiela), potom ich R178
  odpojí (čip v resete, takt zastavený). Pri 3-minútovej skúške zanedbateľné.
- **Zavádzanie:** nezmenené – U-Boot a jeho popis hardvéru sú tie isté; mení sa len popis pre Linux.
- **Čísla radičov v Linuxe:** popis X96 nemá pevné aliasy `mmcN`, so zapnutým slotom SDIO sa môžu posunúť
  (napr. eMMC Androidu `mmcblk1` → `mmcblk2`). KLÍČ disky hľadá podľa typu a pripojenia, nie podľa čísla; skúška je
  z USB kľúča bez karty. Do eMMC sa nič nezapisuje (R178 ju aj tak odpojí).
- **Bežná krabička:** vydania (obraz-skusobny, aktualizacia-klic) robí CI len z `main` – táto vetva sa do krabičiek
  nedostane.
