# Wi-Fi na X96 Max Plus – prečo je vypnutá, čo by stálo ju zapnúť, návrh (H417)

Stav k 25. 12. 2026. Výskum, nie hotová podpora – **nič z toho ešte nie je v obraze**. Označenie:
**[F]** = overené (náš kód a história repozitára, popis hardvéru a zdrojový kód jadra Linux 6.18, verejný zdroj
s odkazom), **[H]** = domnienka (treba overiť meraním na krabičke). Nadväzuje na H416
(`docs/bluetooth-x96-vyskum.md`, vetva `a-h416-bluetooth`) – čip Wi-Fi a Bluetooth je v X96 ten istý modul.

## Krátko

- **Dnes Wi-Fi nefunguje na žiadnej našej krabičke** – ani na X96, ani na Raspberry Pi. Na X96 je slot Wi-Fi
  v popise hardvéru vypnutý a jadro nemá vôbec nič z Wi-Fi; na RPi je čip vypnutý prekrytím `disable-wifi`. [F]
- **Dôvod bolo rozhodnutie o rozsahu a chlade, nie nájdená chyba**: 22. 11. 2026 (R112, R117) „zatiaľ
  nepodporované – menej tepla, menej rušenia, v plastovej krabičke by len hriala“. Meranie tepla Wi-Fi na X96
  v repozitári nie je. Nesúvisí s problémom zavádzania z karty (H402/H407) – ten prišiel až 24. 12. a týka sa
  U-Bootu, ktorý má vlastný popis hardvéru so zapnutým slotom. [F]
- **Čo už máme:** Zapisovač aj nastavenie krabičky cez sieť vedia uložiť **názov siete a kľúč WPA2** do
  `SKLENIK.TXT` (vlastný výpočet PBKDF2 podľa IEEE 802.11i so skúškami), obrazovka stavu a nastavení vie ukázať
  „Wi-Fi, sieť, sila signálu“. **Chýba všetko medzi tým**: jadro, popis hardvéru, firmvér, vlastný klient
  WPA (4-way handshake) a DHCP na rozhraní Wi-Fi. [F]
- **Pozor dnes:** pole Wi-Fi v Zapisovači sa uloží, ale **nemá žiadny účinok** – rodina ho môže nechať prázdne. [F]
- **Rozsah zapnutia:** stredne veľká práca – **WPA2 ~3 000 – 4 800 riadkov** vlastného kódu, s **WPA3 ~4 200 –
  6 800**; plus jadro, popis hardvéru, firmvér v CI a tepelné skúšky. Pred prácou treba **zistiť čip našich
  krabičiek** (diagnostický štart, časť 6a). [H]
- **Pre rodinu teraz:** sieťový kábel z routera; ak je router ďaleko, **adaptéry cez elektrické rozvody
  (powerline)** alebo **Wi-Fi opakovač / most s portom LAN** a od neho krátky kábel (časť 7). [F]

## 1. Prečo je Wi-Fi vypnutá (otázka 1)

### 1.1 História v repozitári [F]

| Kedy | Commit | Čo sa urobilo | Zdôvodnenie (doslova z kódu) |
|---|---|---|---|
| 22. 11. 2026 | `7e6508b4` (R112) | RPi: `dtoverlay=disable-wifi` (RPi 3, 4, Zero W), `disable-wifi-pi5` + `disable-bt-pi5` (RPi 5) | „Wi-Fi SKLENÍK zatiaľ nepodporuje – čip Wi-Fi ostane bez napájania (menej tepla, menej rušenia)“ (`sklenik/boot/config.txt`) |
| 22. 11. 2026 | `21cc3785` (R117) | X96 Max Plus (oba popisy `meson-sm1-x96-air-gbit.dtb`, `meson-sm1-x96-air.dtb`): `fdtput … /soc/mmc@ffe03000 status disabled` | „Wi-Fi (mmc@ffe03000) bez napájania – zatiaľ ju nepodporujeme a v plastovej krabičke by len hriala (R112)“ (`.github/workflows/sklenik.yml`) |
| 22. 11. 2026 | `21cc3785` (R118) | Tanix TX68: `mmc@4021000` vypnutý, kontrola v `nastroje/kontrola_allwinner.py` | „zatiaľ ju nepodporujeme (R112)“ |
| od R88 | `sklenik/jadro-odroid.config` | `# CONFIG_WLAN is not set`, `# CONFIG_BT is not set` | „zatiaľ nie: Wi-Fi a Bluetooth – menšie a chladnejšie jadro“ |
| 23. 11. 2026 | `cca6d5c2` (R178) | KLÍČ odpája nepoužité radiče kariet – aj slot SDIO, ktorého funkcie nemajú ovládač (`sklenik/klic/src/radice.rs`) | „čip Wi-Fi drží v resete … istota, že sa do krabičky nič nezapíše“ |

`nastroje/kontrola_odroid.py` v CI overuje, že X96 má Wi-Fi vypnutú („Wi-Fi bez napájania (R112)“). [F]

### 1.2 Čo to znamená

- Išlo o **prioritu a chladný systém** v čase, keď sa X96 prvýkrát dostala na kartu: Wi-Fi bez ovládača by
  bola len zbytočne bežiaci radič a čip. [F – texty vyššie]
- **Žiadne meranie** tepla ani spoľahlivosti Wi-Fi na X96 v repozitári nie je; „by len hriala“ je
  predpoklad. [F – hľadané `git log -S "ffe03000"`, `git log --grep R112/R117`, `docs/`, komentáre]
- **„Bez napájania“ je nepresné**: `status = "disabled"` znamená, že Linux slot vôbec nespustí – nespustí ani
  postupnosť zapínania `sdio_pwrseq` (reset GPIOX_6, takt 32 kHz). Napájanie modulu ide z trvalej vetvy
  `vddao_3v3` (v popise nie je samostatný regulátor). Čip je teda pravdepodobne v resete alebo bez taktu, ale
  napájaný. [F – popis hardvéru; H – skutočný stav vývodu GPIOX_6 po zavádzači]
- **Zavádzanie (H402/H407) s tým nesúvisí** – pozri časť 4.2. [F]

## 2. Jadro a popis hardvéru (otázka 2)

### 2.1 Čip – ktorý majú naše krabičky? [F zdroje / H naše krabičky]

Podľa H416 (verejné fóra) sa X96 Max Plus predáva s rôznymi modulmi:

| Variant | SDIO ID | Ovládač v jadre 6.18 | Firmvér | Poznámka |
|---|---|---|---|---|
| Fn-Link 6222B-SRC – **Realtek RTL8822CS** | `024c:c822` | `rtw88_8822cs` (`CONFIG_RTW88_8822CS`, mac80211) – v hlavnom jadre od 6.4 | `rtw88/rtw8822c_fw.bin` (+ voliteľne `rtw8822c_wow_fw.bin`) | autor SDIO podpory skúšal uspanie práve na **X96 Air (SM1)** – [lore.kernel.org, rtw88 SDIO v3](https://lore.kernel.org/linux-wireless/20230320213508.2358213-1-martin.blumenstingl@googlemail.com/) |
| modul AM7256 – **Amlogic W1** (alebo Broadcom/Ampak – zdroje sa nezhodujú) | W1: [H] | **W1: v hlavnom jadre nie je** (len ovládač výrobcu mimo jadra); Broadcom: `brcmfmac` | W1: –; Broadcom: `brcm/brcmfmac…-sdio.bin` + `.txt` | W1 by znamenal neriešiteľné bez cudzieho ovládača [H] |
| **Q2** – Qualcomm/Atheros | `0271:050a` | `ath10k_sdio` (rad AR6005 = QCA6174 SDIO) [H] | `ath10k/QCA6174/…` SDIO varianta [H] | na Amlogic hlásené varovania „unaligned sg offset“ s ath10k – [linux-amlogic 2023-02](https://lists.infradead.org/pipermail/linux-amlogic/2023-February/015416.html) |

- Skúšobné údaje `sklenik/klic/src/radice.rs` majú `024c:c822` (RTL8822CS), ale sú **zostavené ručne**
  (napr. SDIO tam je `mmc0`, hoci Linux mu dáva `mmc2` – alias v `meson-g12-common.dtsi`). Nie je to meranie.
  **[H] – pravdepodobne RTL8822CS, neoverené.**
- Ďalej uvažujem **RTL8822CS**; ostatné varianty len ak ich diagnostika ukáže.

### 2.2 Popis hardvéru (DT) [F]

Pôvodný popis [`meson-sm1-ac2xx.dtsi`](https://github.com/torvalds/linux/blob/v6.18/arch/arm64/boot/dts/amlogic/meson-sm1-ac2xx.dtsi)
(zahŕňa ho `meson-sm1-x96-air(-gbit).dts`) **už má všetko potrebné na zapnutie čipu**:

- `sdio_pwrseq` = `mmc-pwrseq-simple`, `reset-gpios = <&gpio GPIOX_6 GPIO_ACTIVE_LOW>`, `clocks = <&wifi32k>`;
- `wifi32k` = `pwm-clock` 32 768 Hz z `pwm_ef` (PWM_E, `pwm_ef` je `okay`);
- `&sd_emmc_a` (`mmc@ffe03000`): `bus-width = <4>`, `cap-sd-highspeed`, **`sd-uhs-sdr104`, `max-frequency =
  <200000000>`**, `non-removable`, **`keep-power-in-suspend`**, `mmc-pwrseq`, `vmmc-supply = <&vddao_3v3>`,
  `vqmmc-supply = <&vddio_ao1v8>`;
- **chýba `cap-sdio-irq`** a uzol pre čip (rtw88 ho nepotrebuje – SDIO sa rozpozná podľa ID).

Čo by sme pri zapnutí menili (`fdtput` v `sklenik.yml`, rovnako ako dnes):

1. `status = "okay"` namiesto `disabled` – len v novej vetve na skúšku (časť 6b).
2. **`cap-sdio-irq`** – prerušenia SDIO z radiča (ovládač `meson-gx-mmc` ich vie od zmeny
   [„mmc: meson-gx: add SDIO interrupt support“](https://lists.infradead.org/pipermail/linux-arm-kernel/2022-August/769983.html);
   „na použitie treba v DTS nastaviť `cap-sdio-irq`“). Bez nej jadro prerušenie čipu **zisťuje dopytovaním**
   (podľa staršieho kódu `sdio_irq.c` každých ~10 ms) – zbytočné budenie procesora. [F – zmena; H – perióda v 6.18]
   Oprava režimu bez `cap-sdio-irq` je z 2/2023 ([linux-amlogic](https://lists.infradead.org/pipermail/linux-amlogic/2023-February/015416.html)) – v 6.18 by mala byť. [H – overiť v strome 6.18]
3. **Nižší takt**: zrušiť `sd-uhs-sdr104` a dať `max-frequency = <50000000>` (vysoká rýchlosť 50 MHz, 4 bity =
   teoreticky 200 Mbit/s). rtw88 cez SDIO aj tak dáva ~20 – 90 Mbit/s (merania v odkaze vyššie), takže 200 MHz
   len hreje a riskuje chyby CRC ako pri karte (R238). [F – merania autora; H – dopad na teplo]
4. `keep-power-in-suspend` nechať (náš systém neuspáva do RAM, nevadí). [F]

### 2.3 Jadro (`sklenik/jadro-odroid.config`) [F/H]

```
CONFIG_WLAN=y
CONFIG_WLAN_VENDOR_REALTEK=y
CONFIG_RTW88=y
CONFIG_RTW88_8822CS=y
CONFIG_CFG80211=y
CONFIG_MAC80211=y
CONFIG_CFG80211_WEXT=y        # /proc/net/wireless – z neho KLÍČ číta silu signálu (nastavenia_tv.rs)
CONFIG_PWRSEQ_SIMPLE=y        # výslovne (je v defconfig, kontrola CI ho vynúti)
CONFIG_PWM_MESON=y            # takt 32 kHz
CONFIG_COMMON_CLK_PWM=y
# a výslovne VYPNÚŤ ostatných výrobcov Wi-Fi:
# CONFIG_WLAN_VENDOR_ATH is not set, …_BROADCOM, …_MARVELL, …_TI, …_MEDIATEK, …
```

- **Dôležité:** jadro X96 nemá moduly (`# CONFIG_MODULES is not set`) – všetko, čo má `defconfig` ako `=m`,
  sa zabuduje priamo. Po zapnutí `WLAN` by sa do jadra dostali desiatky cudzích ovládačov Wi-Fi (ath10k, brcmfmac,
  mwifiex, wl18xx …) – treba ich výslovne vypnúť. [F – princíp z komentára v `jadro-odroid.config`; H – presný zoznam]
- `CONFIG_RTW88_8822CS` je v hlavnom jadre od 6.4 (séria [rtw88: Add SDIO support](https://lkml.iu.edu/hypermail/linux/kernel/2304.0/04920.html)). [F]
- **Úsporný režim** stanice: rtw88 má „leisure power save“ (LPS), mac80211 ho zapína predvolene
  (`CFG80211_DEFAULT_PS`). [H – overiť v `.config` z CI a meraním]
- **Regulačná databáza** (`regulatory.db` + `regulatory.db.p7s` z wireless-regdb, licencia ISC): bez nej cfg80211
  použije svetovú doménu „00“ – pasívne hľadanie na mnohých kanáloch, pripojenie k routeru ide, ale pomalšie.
  S ňou nastaví KLÍČ krajinu (SK/CZ) cez `NL80211_CMD_REQ_SET_REG`. [H – správanie zabudovaného cfg80211 pri
  načítaní databázy po štarte overiť]

### 2.4 Firmvér – licencia a ako ho dostať do jadra [F/H]

- `WHENCE` v linux-firmware, „Driver: rtw88“: súbory `rtw88/rtw8822b_fw.bin`, `rtw88/rtw8822c_fw.bin`,
  `rtw88/rtw8822c_wow_fw.bin`, „Licence: Redistributable. See LICENCE.rtlwifi_firmware.txt for details.“
  ([zrkadlo WHENCE](https://chromium.googlesource.com/chromiumos/third_party/linux-firmware/+/master/WHENCE)). [F]
- `LICENCE.rtlwifi_firmware.txt` dovoľuje šíriť v binárnej podobe **bez úprav**, s copyrightom a vyhlásením,
  zakazuje spätné inžinierstvo (rozbor v H416, časť 1.5). → **Smie byť na karte ako samostatný súbor
  s licenciou** – presne ako dnes firmvér dekodéra videa (`boot/amlogic/vdec/` + licencia, R174: CI ho stiahne,
  overí SHA-256, KLÍČ ho skopíruje do `/lib/firmware`). [F]
- **Načasovanie:** rtw88 je zabudovaný v jadre, takže pri štarte slot spustí ešte **pred** KLÍČOM – firmvér
  v `/lib/firmware` ešte nie je a rtw88 sa nespustí. Riešenie bez cudzích nástrojov: slot v DT zapnutý, ale
  KLÍČ ho hneď odpojí (to už vie – R178 `radice::odpoj`), skopíruje firmvér a slot pripojí znova (`bind`).
  Alternatíva: firmvér priamo do initramfs (samostatný súbor v archíve). Do jadra (`EXTRA_FIRMWARE`) nie. [H]
- Firmvér je cudzí kód bežiaci v čipe, nie náš systém – rovnaký prístup ako firmvér RPi a dekodéra Amlogic. [F]

## 3. Používateľská časť – WPA2/WPA3 (otázka 3)

### 3.1 Čo máme [F]

- **Vlastného klienta WPA nemáme.** V repozitári nie je nl80211, EAPOL ani wpa_supplicant (`grep -rni
  "wpa\|nl80211\|wlan0"` – len skúšobné údaje a rozpoznanie bezdrôtového rozhrania).
- **RPi Wi-Fi tiež nemá** – `disable-wifi`/`disable-wifi-pi5` v `config.txt`, `brcmfmac` je v jadre RPi len
  modul a SKLENÍK ho nenahráva (`sklenik/jadro-moduly.txt` – len moduly pre hybrid). Nie je čo prevziať.
- Hotové časti, ktoré sa použijú:
  - `sklenik/karta/src/lib.rs` – `wpa_psk()` (PBKDF2-HMAC-SHA1, 4096 opakovaní, IEEE 802.11i H.4, skúšky
    s vektormi normy), **SHA-1**, overenie SSID (1 – 32 bajtov) a hesla (8 – 63 ASCII); `SKLENIK.TXT`:
    `wifi=`, `wifi_psk=` (heslo sa neukladá).
  - Zapisovač: polia **ID_WIFI, ID_HESLO** v „Rozšírené – zápis“ (`sklenik/sadic/src/okno.rs`), príkaz
    `sadic zapis … wifi=… wifi_heslo=…`; do nastavení obrazu pre používateľa (H370) sa Wi-Fi zámerne nepreberá.
  - KLÍČ – nastavenie krabičky cez sieť (`nastavenia_krabicky.rs`): pole „Domáca sieť Wi-Fi – platí od ďalšieho
    štartu“, zapíše `wifi=`/`wifi_psk=`.
  - TV: `Pripojenie::Wifi { siet, signal }` (`tv/src/nastavenia.rs`), `stav_siete()` a `signal_wifi()`
    (`sklenik/klic/src/nastavenia_tv.rs`) – rozozná `wireless`/`phy80211`, číta `/proc/net/wireless`.
  - Sieť: vlastný DHCP, DNS, SNTP (`siet/`), ale `internet.rs` sa viaže **len na káblové rozhranie**.
  - Kryptografia `kryptografia/`: AES-128/256 (aj dešifrovanie bloku), HMAC, SHA-2, P-256 (ECDH).

### 3.2 Čo treba dorobiť (rovnaké pre X96 aj RPi) [F – normy, H – rozsah]

1. **Klient nl80211** (generic netlink): hľadanie sietí (`TRIGGER_SCAN`, `GET_SCAN`), pripojenie
   (`CONNECT` – cfg80211 má vlastný SME pre ovládače mac80211, aj pre rtw88), udalosti, stav stanice, krajina.
2. **Vlastný klient WPA2-PSK** podľa IEEE 802.11-2020, 12.7: RSN IE, **4-way handshake** a skupinový
   handshake (rámce EAPOL-Key cez `CONTROL_PORT_FRAME` alebo zásuvku `ETH_P_PAE`), PRF (HMAC-SHA1), MIC
   (HMAC-SHA1-128), **AES Key Unwrap** (RFC 3394) pre GTK, inštalácia kľúčov `NEW_KEY`, autorizácia stanice.
   Skúšky s vektormi z prílohy J normy. Uložený `wifi_psk` stačí – heslo netreba. rtw88 handshake do čipu
   neprenáša, robí ho program. [H – overiť príznak `4WAY_HANDSHAKE_STA_PSK`]
3. **WPA3-SAE** (voliteľne, neskôr): SAE (12.4) na P-256 – „hunting and pecking“ alebo H2E, **PMF**
   (802.11w, IGTK), AES-CMAC (RFC 4493), KDF-SHA256; pripojenie cez `AUTHENTICATE`/`ASSOCIATE` (nie `CONNECT`).
   **SAE potrebuje heslo, nie PSK** – dnešné pravidlo „heslo sa neukladá, len kľúč WPA“ by WPA3 znemožnilo.
   Väčšina domácich routerov má zmiešaný režim WPA2/WPA3, kde WPA2 stačí. [F – norma; H – trh]
4. **DHCP na Wi-Fi**: `internet.rs` zovšeobecniť na `wlan0` (dnes vyberá len káblové rozhranie); kábel má
   prednosť, Wi-Fi len keď kábel nie je.
5. Opätovné pripojenie po výpadku, výber najsilnejšieho prístupového bodu s rovnakým SSID.

Na RPi sa navyše dá využiť, že `brcmfmac` vie handshake v čipe – ale vlastný klient (bod 2) poslúži obom. [H]

## 4. Teplo, napájanie a zavádzanie (otázka 4)

### 4.1 Teplo a napájanie [H]

- Čip Wi-Fi v pohotovosti s úsporným režimom (LPS) berie málo, pri prenose viac; **čísla pre náš modul
  nemáme – treba zmerať** tepelným pokusom KLÍČA (rovnako ako R110, R191): slot vypnutý / Wi-Fi pripojená
  v pokoji / prehrávanie cez Wi-Fi.
- Zásady pre chladný systém:
  - **Wi-Fi predvolene vypnutá**; KLÍČ zapne slot, len keď je vyplnená sieť a **nie je zapojený kábel**;
    pri kábli slot odpojí (R178).
  - Takt SDIO 50 MHz namiesto 200 MHz (2.2 bod 3), `cap-sdio-irq` (bez dopytovania).
  - Hľadanie sietí len na obrazovke Wi-Fi alebo pri výpadku, nie stále.
  - Strážca (55/65 °C pre TV krabičky) ostáva – Wi-Fi nesmie zmeniť profil.
- Anténa a čip sú v tej istej plastovej krabičke ako S905X3 – dodatočné teplo ide priamo k procesoru. [H]

### 4.2 Riziko pre zavádzanie (H402/H407) [F]

- **U-Boot má vlastný popis hardvéru** (`u-boot.ext`, popis X96 Air, `sklenik/boot/amlogic/x96-uboot.config`),
  v ktorom je slot SDIO **zapnutý** – preto `mmc 0 = Wi-Fi, mmc 1 = karta, mmc 2 = eMMC` („Keep HW order“).
  Úprava Linuxového `.dtb` cez `fdtput` U-Boot nezmení. **Zapnutie Wi-Fi v Linuxe zavádzanie neovplyvní.**
- Naopak: **slot SDIO v popise U-Bootu nikdy nevypínať** – karta by sa stala `mmc 0` a pokazila by sa oprava
  H402/H407 (`skl_skus` číta `mmc 1`).
- V Linuxe sa číslovanie nezmení: `meson-g12-common.dtsi` má aliasy `mmc0 = sd_emmc_b` (karta), `mmc1 = sd_emmc_c`
  (eMMC), `mmc2 = sd_emmc_a` (SDIO).
- Do vnútornej pamäte krabičky sa ani pri Wi-Fi nič nezapisuje – SDIO je iný radič ako eMMC (`ffe07000`), ktorý
  ostáva odpojený (R178).

## 5. Návrh krokov (otázka 5)

### (a) Diagnostický štart – zistiť čip (krabička 02)

**Čo urobíme my (1 malá úloha):** CI zostaví navyše kartu „Wi-Fi diagnostika“, v ktorej popis X96 má
`mmc@ffe03000` = `okay`, `max-frequency = 50 MHz`, bez `sd-uhs-sdr104`. Jadro sa nemení (ovládač Wi-Fi netreba –
jadro čip len **rozpozná podľa ID**), ak už má `PWRSEQ_SIMPLE` a takt z PWM – CI to overí v `.config` [H]. KLÍČ už dnes zapíše `Wi-Fi SDIO výrobca:čip bez ovládača` (R178) a o minútu
slot odpojí; doplníme, aby sa riadok ukázal aj **na obrazovke súpisu periférií** a išiel do záznamu na karte.

**Čo urobí vlastník (až keď bude karta hotová – oznámime):**
1. Zapíše diagnostickú kartu Zapisovačom (ako bežne).
2. Zapne **krabičku 02** z tejto karty (jeden televízor), počká **2 minúty**.
3. Napíše nám text riadku „Wi-Fi SDIO …“ z obrazovky (stačí napr. `024c:c822`).
4. Zapíše späť bežnú kartu.

Nič sa nezapisuje do krabičky; čip sa len rozpozná (čítanie identifikácie). Alternatíva bez karty: nápis
na module po otvorení krabičky. [F – R178 kód; H – že slot bez úprav pwrseq čip naozaj zapne]

### (b) Zapnutie pre RTL8822CS – samostatná vetva na skúšku

Až keď (a) ukáže `024c:c822`:
1. Jadro (2.3), DT (2.2), firmvér + licencia a regulačná databáza v CI (2.4), kontrola CI, že ostatní výrobcovia
   Wi-Fi nie sú v jadre.
2. KLÍČ: firmvér do `/lib/firmware` → pripojenie slotu; slot odpojený, keď Wi-Fi nie je nastavená alebo je
   zapojený kábel.
3. Klient nl80211 + WPA2-PSK (3.2 body 1, 2) so skúškami bajt po bajte; nezávislý rozhodca v CI (napr.
   `hostapd` s `mac80211_hwsim` v QEMU) – len ako rozhodca, nie v obraze.
4. DHCP na `wlan0`.
5. Skúška na krabičke 02: pripojenie, prehrávanie, **tepelný pokus** (slot vypnutý vs. Wi-Fi v pokoji vs.
   prehrávanie), výpadok a obnova.

### (c) Obrazovka Wi-Fi v nastaveniach a v Zapisovači

- **Zapisovač: pole siete aj hesla už existuje** (ID_WIFI, ID_HESLO v „Rozšírené – zápis“) a zapisuje
  `wifi=`/`wifi_psk=` do `SKLENIK.TXT` – overené v kóde. Doplniť len upozornenie, kým Wi-Fi nefunguje
  (napr. „Wi-Fi zatiaľ nefunguje – pripojte sieťový kábel“), aby ho nikto nevypĺňal zbytočne. [F]
- **Nastavenie krabičky cez sieť** (kód z TV): pole „Domáca sieť Wi-Fi“ už existuje. [F]
- **TV – nové:** obrazovka „Wi-Fi“ v nastaveniach: zoznam nájdených sietí so silou signálu, zadanie hesla
  (klávesnica USB/2,4 GHz alebo obrazovková klávesnica – rozloženia rieši `pohlad/src/klavesnica`), stav
  pripojenia; prepínač Wi-Fi zapnutá/vypnutá (predvolene vypnutá). Stav „Wi-Fi, sieť, signál“ už existuje. [F/H]

### (d) Odhad rozsahu [H]

| Časť | Riadky (Rust vrátane skúšok) |
|---|---|
| jadro, DT, firmvér a regdb v CI, kontroly | 150 – 300 (yml, config, Python) |
| KLÍČ: firmvér, slot, zapnutie/vypnutie podľa kábla | 200 – 400 |
| klient nl80211 (generic netlink, hľadanie, pripojenie, udalosti, krajina) | 800 – 1 200 |
| WPA2-PSK: EAPOL-Key, 4-way + skupinový handshake, PRF, AES Key Unwrap, presun SHA-1 do `kryptografia` | 900 – 1 400 |
| DHCP na Wi-Fi, obnova spojenia, výber prístupového bodu | 300 – 500 |
| obrazovka Wi-Fi v TV | 600 – 1 000 |
| upozornenie v Zapisovači | 50 – 100 |
| **spolu WPA2** | **~3 000 – 4 800** |
| WPA3-SAE + PMF + AES-CMAC (neskôr) | +1 200 – 2 000 |

Plus skúšky na krabičke (pravidlo jedného televízora) a tepelné merania. Bluetooth (H416) na tom istom module
RTL8822CS môže ísť v ďalšom kroku – takt 32 kHz zapína ten istý `sdio_pwrseq`.

## 6. Otvorené otázky a rozhodnutia vlastníka

1. **Ktorý čip majú naše X96?** → diagnostický štart (5a).
2. Smie byť na karte **firmvér Wi-Fi Realtek** (a regulačná databáza ISC) ako samostatné súbory s licenciou –
   rovnako ako firmvér dekodéra videa?
3. **WPA3**: stačí WPA2 (aj zmiešaný režim routera), alebo chceme WPA3 – vtedy by sa na kartu muselo ukladať
   **heslo Wi-Fi** (dnes zámerne len kľúč WPA2).
4. Priorita voči ostatnej práci – Wi-Fi je pohodlie, kábel je spoľahlivejší a chladnejší.

## 7. Rýchla pomoc pre rodinu teraz (otázka 6) [F – vlastnosti sietí a nášho systému]

Krabička potrebuje **internet cez sieťový kábel (Ethernet)**; router musí prideľovať adresy automaticky (DHCP
– bežné nastavenie každého domáceho routera). Možnosti od najspoľahlivejšej:

1. **Kábel priamo z routera** (zásuvka LAN na routeri → zásuvka siete na krabičke). Bežný sieťový kábel
   (kategória 5e alebo 6) môže mať až 100 m; dá sa kúpiť aj plochý kábel pod koberec alebo lištu.
2. **Adaptéry cez elektrické rozvody (powerline)** – pár zariadení: jedno do zásuvky pri routeri (káblom do
   routera), druhé do zásuvky pri televízore (káblom do krabičky). Zapojiť **priamo do stennej zásuvky**, nie do
   predlžovačky s prepäťovou ochranou; najlepšie fungujú v tom istom elektrickom okruhu. Rýchlosť závisí od
   rozvodov.
3. **Wi-Fi opakovač, most alebo jednotka mesh s portom LAN** – zariadenie sa pripojí k domácej Wi-Fi a krabička
   k nemu krátkym káblom. Odporúčam režim **most / prístupový bod (bridge)**, nie „router/WISP“ – vtedy je
   krabička v tej istej domácej sieti a funguje aj **nastavenie krabičky cez domácu sieť** z počítača (kód z TV).
4. **Čo nepomôže:** USB adaptér Wi-Fi do krabičky (jadro dnes nemá Wi-Fi vôbec) a vyplnenie Wi-Fi v Zapisovači
   (uloží sa, ale zatiaľ sa nepoužije).

Po zapojení kábla nie je treba nič nastavovať – KLÍČ si adresu vypýta sám a na obrazovke stavu ukáže „kábel“.
