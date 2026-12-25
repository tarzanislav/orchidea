# Bluetooth na X96 Max Plus a Raspberry Pi – výskum a plán (H416)

Stav k 25. 12. 2026. Výskum, nie hotová podpora – **nič z toho ešte nie je v obraze**. Označenie:
**[F]** = overené (náš kód, popis hardvéru, zdrojový kód jadra Linux 6.18, verejný zdroj s odkazom),
**[H]** = domnienka (treba overiť meraním na krabičke).

## Krátko

- **Dnes funguje bez práce:** klávesnica **USB** a **bezdrôtová klávesnica alebo ovládač s vlastným USB prijímačom
  (2,4 GHz)** – na X96 aj na RPi. Ďalej infračervený ovládač X96 a ovládač televízora cez HDMI-CEC. [F]
- **Bluetooth dnes nemáme vôbec** – v jadre X96 je vypnutý, na RPi je čip Bluetooth vypnutý prekrytím
  `disable-bt` a jadro ho má len ako modul, ktorý SKLENÍK nenahráva. Vlastný zásobník (párovanie) nemáme. [F]
- **Krabičky X96 Max Plus majú rôzne čipy Wi-Fi/Bluetooth** podľa verzie dosky (Realtek RTL8822CS, modul AM7256,
  Qualcomm/Atheros …). Pred akoukoľvek prácou na vstavanom Bluetoothe treba **zistiť, ktorý čip majú naše krabičky**. [F]
- **Bluetooth klávesnica aj Bluetooth ovládač pôjdu tým istým riešením**, ak spravíme obe varianty: klasický
  Bluetooth (HID) aj Bluetooth Low Energy (HOGP). Väčšina ovládačov k TV krabičkám je BLE – samotná „klasická“ časť
  by na ne nestačila. Tlačidlá hlasitosti, Späť a Domov už náš systém pozná. [F/H – podrobne v časti 5]
- **Rozsah:** stredne veľká až veľká práca (odhad 3 500 – 5 500 riadkov vlastného kódu v Ruste + jadro a popis
  hardvéru pre každú verziu dosky). [H]

## 1. Čip Wi-Fi/Bluetooth v X96 Max Plus

### 1.1 Verzie dosky – verejné zdroje [F]

X96 Max Plus sa predáva pod jedným menom s rôznymi doskami a modulmi:

| Verzia / modul | Čip | Zdroj |
|---|---|---|
| X96 Air / X96 Max Plus, modul Fn-Link 6222B-SRC | Realtek **RTL8822CS** (Wi-Fi cez SDIO, Bluetooth cez UART) | [Armbian fórum – x96 air … rtl8822cs](https://forum.armbian.com/topic/14441-x96-air-432-go-and-wireless-driver-for-rtl8822cs/) |
| X96 Max Plus, doska `Q5X3_G24_P02_S` (po r. 2021/2022), tienenie s nápisom **AM7256** | podľa autora „Broadcom/Ampak“ | [Armbian fórum – x96 max plus s905x3 4gb32gb rtl8211f](https://forum.armbian.com/topic/60569-need-help-choosing-the-correct-dtb-for-x96-max-plus-s905x3-4gb32gb-rtl8211f/) |
| X96 Max+ Ultra, modul **AM7256** | ovládač **AML-W1** (Amlogic W1); Wi-Fi ide, **Bluetooth „nie je dostupný ovládač“** | [CoreELEC fórum – no working WiFi or BT, str. 3](https://discourse.coreelec.org/t/new-order-looking-for-users-with-no-working-wifi-or-bt/44761?page=3) |
| X96 Max Plus **Q2** | SDIO ID `0271:050A` (Qualcomm/Atheros; jadro ho volá AR6005), na fóre aj domnienky QCA6174 / RTL8822BS; vo výrobcovom jadre CoreELEC Wi-Fi aj BT fungovali | [CoreELEC – X96 Max Plus Q2 WiFi doesn't work](https://discourse.coreelec.org/t/x96-max-plus-q2-wifi-doesnt-work/14608) |

Zdroje o module AM7256 si **protirečia** (Broadcom vs. Amlogic W1). [F – protirečenie zdrojov]

### 1.2 Čo vieme o našich krabičkách

- Skúšobné údaje v `sklenik/klic/src/radice.rs` (skúška R178) používajú SDIO ID `024c:c822` = Realtek
  **RTL8822CS** (`SDIO_DEVICE_ID_REALTEK_RTW8822CS` v jadre). Kód ale **neuvádza, že je to zmerané** na krabičke
  vlastníka – navyše od R117 je slot Wi-Fi v našom popise hardvéru vypnutý, takže ho náš systém na X96 ani nevidí.
  **[H] – pravdepodobne RTL8822CS, neoverené.**
- Zistiť sa to dá dvoma spôsobmi (časť 7): jednorazový diagnostický štart so zapnutým slotom SDIO (KLÍČ už dnes
  zapíše riadok „Wi-Fi SDIO výrobca:čip bez ovládača“ – R178), alebo pozrieť nápis na module po otvorení krabičky.

### 1.3 Popis hardvéru (DT), ktorý používame [F]

- CI zostavuje `meson-sm1-x96-air-gbit.dtb` (a `meson-sm1-x96-air.dtb`) z jadra 6.18.64
  (`.github/workflows/sklenik.yml`, krok jadra Amlogic) a upravuje ho cez `fdtput`.
- Pôvodný popis [`meson-sm1-ac2xx.dtsi`](https://github.com/torvalds/linux/blob/v6.18/arch/arm64/boot/dts/amlogic/meson-sm1-ac2xx.dtsi)
  má **slot Wi-Fi SDIO** `sd_emmc_a` (`mmc@ffe03000`) s `sdio_pwrseq` (reset Wi-Fi na **GPIOX_6**, takt 32,768 kHz
  `wifi32k` z PWM_E). **Uzol pre Bluetooth (`uart_A` + `bluetooth`) v popise X96 Air vôbec nie je.**
  ([`meson-sm1-x96-air-gbit.dts`](https://github.com/torvalds/linux/blob/v6.18/arch/arm64/boot/dts/amlogic/meson-sm1-x96-air-gbit.dts))
- Naša úprava R117 nastaví `mmc@ffe03000` na `status = "disabled"` (Wi-Fi bez napájania, chladný systém).
- Iné krabičky S905X3/S905X2 v jadre majú Bluetooth vždy rovnako: **`uart_A` (`serial@24000`) so 4 vodičmi
  (TX, RX, CTS, RTS – `uart-has-rtscts`), zapínanie čipu na GPIOX_17**, takt `wifi32k`:
  [`meson-sm1-h96-max.dts`](https://github.com/torvalds/linux/blob/v6.18/arch/arm64/boot/dts/amlogic/meson-sm1-h96-max.dts),
  [`meson-sm1-sei610.dts`](https://github.com/torvalds/linux/blob/v6.18/arch/arm64/boot/dts/amlogic/meson-sm1-sei610.dts)
  (navyše prebúdzanie hostiteľa GPIOX_18),
  [`meson-g12a-x96-max.dts`](https://github.com/torvalds/linux/blob/v6.18/arch/arm64/boot/dts/amlogic/meson-g12a-x96-max.dts).
  **[H]: X96 Max Plus má Bluetooth zapojený rovnako (UART_A, GPIOX_17)** – overiť z výrobcovho popisu hardvéru
  (len čítanie) alebo meraním.

### 1.4 Ako by sa Bluetooth zapol (podľa čipu) [F – jadro 6.18]

| Čip | Pripojenie BT | Ovládač jadra | Popis v DT | Firmvér |
|---|---|---|---|---|
| RTL8822CS | UART, protokol H5 (3-wire) | `hci_uart` + `BT_HCIUART_3WIRE` + `BT_HCIUART_RTL` (`btrtl`) | `compatible = "realtek,rtl8822cs-bt"`, voliteľne `enable-gpios`, `device-wake-gpios`, `host-wake-gpios` ([väzba](https://github.com/torvalds/linux/blob/v6.18/Documentation/devicetree/bindings/net/bluetooth/realtek%2Cbluetooth.yaml)) | `rtl_bt/rtl8822cs_fw.bin` + `rtl_bt/rtl8822cs_config.bin` ([btrtl.c](https://github.com/torvalds/linux/blob/v6.18/drivers/bluetooth/btrtl.c)) |
| Broadcom/Ampak (AP62xx) | UART, protokol H4 | `BT_HCIUART_BCM` | `brcm,bcm43438-bt` a pod. (ako H96 Max) | `brcm/BCM….hcd` |
| Amlogic W155S2/W265 | UART, H4 | `BT_HCIUART_AML` (`hci_aml.c`) | `amlogic,w155s2-bt` – povinné `clocks`, `enable-gpios`, `vddio-supply`, `firmware-name` ([väzba](https://github.com/torvalds/linux/blob/v6.18/Documentation/devicetree/bindings/net/bluetooth/amlogic%2Cw155s2-bt.yaml)) | podľa `firmware-name` |
| Amlogic W1 (AM7256?) | – | **v hlavnom jadre ovládač pre W1 nepoznáme** [H] | – | – |

Poznámky:
- Väzba Realtek **nemá vlastnosť `clocks`** – ak BT v RTL8822CS potrebuje takt 32,768 kHz z PWM_E a slot Wi-Fi
  (ktorý takt dnes zapína cez `sdio_pwrseq`) ostane vypnutý, takt nemusí bežať. **[H] riziko – overiť.**
- Súbor `rtl8822cs_config.bin` z linux-firmware je všeobecný (rýchlosť UART, riadenie toku); niektoré dosky
  potrebujú vlastný. [H]

### 1.5 Licencia firmvéru – smie byť v obraze? [F]

- **Realtek** (`rtl_bt/rtl8822cs_*`): v `WHENCE` linux-firmware „Licence: Redistributable. See
  LICENCE.rtlwifi_firmware.txt“ ([WHENCE – zrkadlo Chromium](https://chromium.googlesource.com/chromiumos/third_party/linux-firmware/+/master/WHENCE)).
  Licencia ([text](https://src.oper.io/linux/linux-firmware.git/tree/LICENCE.rtlwifi_firmware.txt?h=20230117))
  dovoľuje **šíriť v binárnej podobe bez úprav**, ak sa priloží copyright a vyhlásenie; zakazuje spätné
  inžinierstvo. → **Smie byť na karte** ako samostatné súbory s licenciou – rovnako ako dnes firmvér dekodéra
  videa (`amlogic/vdec/` + `licencia.txt`, KLÍČ ho kopíruje do `/lib/firmware`, R174).
- **Broadcom/Cypress (RPi)**: `debian/firmware/broadcom/*` v
  [RPi-Distro/bluez-firmware](https://raw.githubusercontent.com/RPi-Distro/bluez-firmware/bookworm/debian/copyright) –
  licencia Cypress dovoľuje „reproduce and distribute the Software in object code form only, solely for use in
  connection with Cypress integrated circuit products“. Novšie súbory majú licenciu Synaptics. → na RPi smie
  byť (čip je Cypress/Broadcom), samostatne s licenciou.
- Firmvér je cudzí binárny kód bežiaci v čipe, nie náš systém – rovnaký prístup ako pri firmvéri RPi a dekodéra
  Amlogic, ktoré už na karte sú.

## 2. Čo má náš systém dnes

### 2.1 X96 Max Plus a Odroid C4 (jadro 6.18, `sklenik/jadro-odroid.config`) [F]

- `# CONFIG_WLAN is not set`, `# CONFIG_BT is not set` („zatiaľ nie: Wi-Fi a Bluetooth – menšie a chladnejšie
  jadro“), `# CONFIG_MODULES is not set` → **v jadre nie je nič z Bluetoothu** (ani HCI UART, ani HIDP).
- Klávesnica/myš USB: zo spoločného `sklenik/jadro.config` – `CONFIG_USB_HID=y`, `CONFIG_HID_GENERIC=y`,
  `CONFIG_INPUT_EVDEV=y`; USB 2.0/3.0 (`USB_DWC3_MESON_G12A`). `CONFIG_UHID` zapnuté nie je.
- `CONFIG_SERIAL_MESON=y` je (ovládač UART_A by bol k dispozícii), `CONFIG_SERIAL_DEV_BUS` je v predvolenom
  nastavení arm64 zapnuté ([defconfig](https://github.com/torvalds/linux/blob/v6.18/arch/arm64/configs/defconfig)).
- Popis hardvéru: slot Wi-Fi vypnutý (R117), uzol Bluetooth neexistuje (1.3).
- KLÍČ (`radice.rs`, R178) odpája nepoužitý slot SDIO; súpis periférií (`samomeranie.rs`) pozná triedu USB
  `0xE0` „bezdrôtové (Bluetooth)“ – USB adaptér Bluetooth by sa v súpise ukázal.

### 2.2 Raspberry Pi [F]

- `sklenik/boot/config.txt`: `dtoverlay=disable-bt` (RPi 3, 4, Zero W) a `disable-bt-pi5` (RPi 5) – čip Bluetooth
  je bez napájania („menej tepla“).
- Jadro RPi (`bcm2711_defconfig`, jadro 6.12.47 – značka `stable_20250916`): `CONFIG_BT=m`, `BT_HIDP=m`,
  `BT_HCIUART=m` + `BT_HCIUART_BCM=y`, `BT_HCIBTUSB=m`, `UHID=m` – všetko **moduly**; SKLENÍK moduly nenahráva
  (nahrá len vybrané pre hybrid, `sklenik/jadro-moduly.txt`) → Bluetooth sa nikdy nespustí.
- Vstavaný čip: RPi 3 B / Zero W – CYW43438, RPi 3 B+ / 4 / 400 / 5 – CYW43455; BT na UART, popis v DT RPi
  existuje (odstraňuje ho len prekrytie). [F pre prekrytia, typy čipov podľa dokumentácie RPi – H pri Zero 2 W]

### 2.3 Používateľská časť [F]

- `grep -rni bluetooth` v repozitári: okrem komentárov v nastavení jadra a `config.txt` len kód klávesu
  `XF86Bluetooth` v tabuľke XKB (`pohlad/src/klavesnica/tabulky.rs`) a trieda USB v súpise. **Žiadny vlastný
  zásobník Bluetooth, žiadne párovanie, žiadne ukladanie kľúčov.**
- Dobrá správa: KLÍČ číta **všetky** `/dev/input/event*` (`linux.rs`, `Vstupy::otvor`) a nové vstupné
  zariadenie začne sledovať hneď po zmene súpisu periférií. Klávesnica alebo ovládač Bluetooth sa v jadre ukážu
  ako bežné vstupné zariadenie (cez HIDP alebo `uhid`) – **zvyšok systému (Domov, prehrávač, rozloženie
  klávesnice) by fungoval bez zmeny**. [F pre kód KLÍČA, H pre správanie s BT zariadením]

## 3. Vlastná minimálna podpora klávesnice/ovládača cez Bluetooth

Podľa projektových zásad: vlastný kód v Ruste nad rozhraniami jadra Linux (sokety `AF_BLUETOOTH`), žiadne cudzie
knižnice (BlueZ len ako nezávislý rozhodca pri skúškach, ak vôbec). Špecifikácie:
[Bluetooth Core 6.0](https://www.bluetooth.com/specifications/specs/core-specification-6-0/),
[HID Profile 1.1.2](https://files.bluetooth.com/download/hid_v1-1-2) (klasický),
[HID over GATT Profile 1.0](https://www.bluetooth.com/specifications/specs/hid-over-gatt-profile-1-0/) (BLE),
tabuľky použitia USB HID (Consumer page 0x0C).

### 3.1 Čo urobí jadro Linux [F – zdrojový kód 6.18]

- Ovládač radiča (HCI UART/USB), nahranie firmvéru (`btrtl`, `request_firmware`).
- Rozhranie **Management (mgmt)** – `HCI_CHANNEL_CONTROL`
  ([`include/net/bluetooth/mgmt.h`](https://github.com/torvalds/linux/blob/v6.18/include/net/bluetooth/mgmt.h)):
  zapnutie radiča, viditeľnosť/pripojiteľnosť, hľadanie zariadení, `PAIR_DEVICE`, odpovede na heslo
  (`USER_PASSKEY_REPLY`), udalosti `NEW_LINK_KEY` / `PASSKEY_NOTIFY`, nahratie uložených kľúčov
  (`LOAD_LINK_KEYS`, `LOAD_LONG_TERM_KEYS`), automatické pripájanie (`ADD_DEVICE`), parametre skenovania
  (`SET_DEF_SYSTEM_CONFIG`).
- **Bezpečné párovanie**: klasické SSP počíta radič, BLE párovanie (SMP, LE Secure Connections) je v jadre
  (`net/bluetooth/smp.c`). My len odpovieme a kľúče uložíme.
- **L2CAP** sokety (klasické aj LE), **HIDP** (`HIDPCONNADD` – klasická HID klávesnica sa stane vstupným
  zariadením), **UHID** (`/dev/uhid`, `UHID_CREATE2` / `UHID_INPUT2` – vstupné zariadenie z popisu HID od nás).
- Rozbor popisu HID (report descriptor) a preklad na klávesy `KEY_*` robí jadro (`hid-generic`, `hid-input`).

### 3.2 Čo musíme urobiť my

1. **Klient mgmt** – zapnúť radič, hľadať, párovať, prijímať udalosti. [F – rozhranie]
2. **Párovanie na obrazovke**: zoznam nájdených zariadení; pri klávesnici zobraziť **6-miestne heslo**, ktoré
   človek napíše na klávesnici a stlačí Enter (SSP „Passkey Entry“); ovládač bez displeja a klávesov →
   „Just Works“ (bez potvrdzovania). [F – Core, Vol 3 Part C a H]
3. **Uloženie kľúčov** na kartu (link key pre klasický BT, LTK + IRK pre BLE) a ich nahratie do jadra po
   každom štarte. Kľúče sú tajomstvo – nikdy do záznamov ani na GitHub. [F – mgmt]
4. **Klasická klávesnica (HID Profile)**: L2CAP kanály PSM 0x11 (riadenie) a 0x13 (prerušenia). Popis HID
   cez SDP (atribút HIDDescriptorList), alebo jednoduchšie **Boot Protocol** (pevná 8-bajtová správa
   klávesnice – bez SDP). Potom `HIDPCONNADD`. **Opätovné pripojenie** začína klávesnica – náš program musí
   počúvať na PSM 0x11/0x13 a radič musí byť pripojiteľný (page scan). [F – HID Profile, `hidp.h`]
5. **BLE klávesnica/ovládač (HOGP)**: vlastný minimálny klient **ATT/GATT** (L2CAP CID 4): nájsť službu HID
   0x1812, prečítať Report Map 0x2A4B, charakteristiky Report 0x2A4D (+ Report Reference 0x2908), zapnúť
   notifikácie (CCCD 0x2902), vytvoriť zariadenie v `/dev/uhid` a posielať doň notifikácie. Opätovné
   pripojenie: jadro samo (mgmt `ADD_DEVICE`, akcia „automaticky pripojiť“), notifikácie ostávajú pri
   spárovanom zariadení zapnuté (CCCD je pre spárovaného klienta trvalé). [F – HOGP, Core Vol 3 Part F/G]
6. **Nastavenie** „Bluetooth zapnutý/vypnutý“ – predvolene vypnutý (chladný systém); KLÍČ zapne radič, len ak
   je spárované aspoň jedno zariadenie alebo človek práve páruje.

### 3.3 Odhad rozsahu [H]

| Časť | Odhad (riadky Rust vrátane skúšok) |
|---|---|
| klient mgmt + udalosti | 800 – 1 200 |
| klasický HID (L2CAP, Boot Protocol / minimálne SDP, HIDP) | 600 – 900 |
| BLE: minimálny ATT/GATT klient + HOGP → uhid | 1 200 – 1 800 |
| úložisko kľúčov, opätovné pripojenie, nastavenie | 400 – 600 |
| obrazovka párovania v TV (zoznam, heslo) | 500 – 1 000 |
| **spolu** | **~3 500 – 5 500** |

Navyše: jadro (`BT=y`, `BT_HIDP=y`, `UHID=y`, `BT_HCIUART=y` + protokol čipu, `BT_HCIBTUSB=y`) pre X96 aj RPi,
popis hardvéru pre každú verziu dosky X96, balenie firmvéru v CI, skúšky na krabičke (pravidlo jedného
televízora).

### 3.4 Riziká

- **Rôzne čipy X96 Max Plus** (1.1) – riešenie pre jednu verziu nemusí ísť na inej; Amlogic W1 nemá BT
  ovládač v hlavnom jadre. [F]
- **Takt 32 kHz a zapínací GPIO** pre BT pri vypnutom slote Wi-Fi (1.4). [H]
- **Teplo a napájanie**: rádio BT v pokoji je malá záťaž, ale závisí od skenovania. Jadro má predvolene
  page scan 11,25 ms každých 1,28 s (~0,9 %) – v poriadku. **Skenovanie BLE na automatické pripojenie je
  predvolene 30 ms z 60 ms (50 %)** a pri pripájaní 60/60 ms (100 %) –
  [`hci_core.h`](https://github.com/torvalds/linux/blob/v6.18/include/net/bluetooth/hci_core.h),
  [`hci_core.c`](https://github.com/torvalds/linux/blob/v6.18/net/bluetooth/hci_core.c). Treba ho cez
  `SET_DEF_SYSTEM_CONFIG` spomaliť (napr. 11,25 ms / 1,28 s) – cena: prvé stlačenie po dlhej nečinnosti môže
  prísť s oneskorením ~1 s alebo sa stratiť. [F hodnoty, H dopad] Zmerať našimi tepelnými pokusmi.
- **Pohotovosť**: náš systém nepoužíva uspanie do RAM (len úsporné stavy jadier) → udalosti z UART/USB prídu
  bez zvláštneho prebúdzania; radič BT musí ostať napájaný, aby sa zariadenie vedelo znova pripojiť. [H]
- **Bezpečnosť**: „Just Works“ (ovládače) nechráni pred útokom „muž v strede“ pri párovaní; vyžadovať
  Secure Connections, kde to zariadenie vie. Kľúče na karte FAT si môže prečítať každý, kto má kartu. [F/H]
- **Spoľahlivosť lacných čipov a adaptérov** (falošné CSR8510 a pod.). [H]

## 4. Raspberry Pi – to isté v skratke

- Vstavaný Bluetooth by stačilo **nevypínať** (odstrániť `disable-bt` pre vybrané modely), dať
  `BT`, `BT_HCIUART`, `BT_HCIUART_BCM`, `BT_HIDP`, `UHID` priamo do jadra (`=y`, moduly nenahrávame) a pribaliť
  firmvér `brcm/BCM….hcd` s licenciou. Popis hardvéru RPi uzol Bluetooth už má. [F]
- Pozor: na RPi 3/4 vstavaný BT používa plnohodnotný UART PL011; `config.txt` dnes kvôli tomu pri Zero W prepína
  sériovú linku (mini UART by zamkol takt grafického jadra) – pri zapnutí BT treba rozhodnúť, kam pôjde
  sériová konzola. [F – komentár v `config.txt`, H – dopad]
- Používateľská časť (časť 3.2) je **rovnaká pre RPi aj X96** – rozdiel je len v jadre, DT a firmvéri.

## 5. Bude fungovať aj Bluetooth ovládač? (otázka vlastníka)

**Áno, ak spravíme aj BLE časť (HOGP)** – ovládač ide tým istým riešením ako klávesnica:

- Bežné Bluetooth ovládače k TV krabičkám sú väčšinou **Bluetooth Low Energy s profilom HOGP**, menej často
  klasický HID. Klávesnice bývajú oboje. → Ak by sme spravili len klasický HID (menšia práca), **väčšina
  ovládačov by nešla**. [H – bežná prax trhu, nie meranie]
- Tlačidlá ovládača (hlasitosť, Späť, Domov, prehrávanie) posielajú ovládače cez **Consumer Control** (strana
  použitia 0x0C). Jadro ich samo preloží: 0x0E9/0x0EA → `KEY_VOLUMEUP`/`KEY_VOLUMEDOWN`, 0x223 →
  `KEY_HOMEPAGE`, 0x224 → `KEY_BACK`
  ([`hid-input.c`](https://github.com/torvalds/linux/blob/v6.18/drivers/hid/hid-input.c)). [F]
- **Náš systém tieto klávesy už pozná** (`sklenik/klic/src/ovladac.rs`, `z_klavesu`): `KEY_BACK` → Späť,
  `KEY_HOMEPAGE` → Domov, hlasitosť, ticho, šípky, OK (`KEY_ENTER`/`KEY_OK`/`KEY_SELECT`), ⏯, ⏭, ⏮. [F]
- **Hlas** (mikrofón na ovládači) ide cez vlastný kanál výrobcu – netreba, neriešime.
- Niektoré tlačidlá (napr. tlačidlá konkrétnych služieb) môžu ísť cez vlastnú službu výrobcu – tie by nešli. [H]
- Párovanie ovládača: zvyčajne podržaním dvoch tlačidiel (napr. Domov + Späť) prejde do režimu párovania;
  bez hesla („Just Works“).

## 6. Odporúčanie pre vlastníka

| Kedy | Čo | Práca |
|---|---|---|
| **Teraz, bez práce** | Klávesnica **USB**; **bezdrôtová klávesnica alebo ovládač s USB prijímačom 2,4 GHz** (aj „air mouse“ ovládače s USB prijímačom); IR ovládač X96; ovládač televízora cez HDMI-CEC | žiadna [F – jadro má `USB_HID`, `HID_GENERIC`; KLÍČ číta všetky vstupy] |
| **Po menšej práci** | Zistiť čip našich X96 (časť 7) a zapnúť jadro Bluetooth + `btusb` (USB adaptér Bluetooth), zatiaľ bez párovania – samo osebe používateľovi ešte nič nedá | 1 úloha (jadro, CI) |
| **Po strednej práci** | Klasická Bluetooth klávesnica cez **USB adaptér Bluetooth** (rovnaké na X96 aj RPi, bez závislosti od verzie dosky): mgmt, párovanie s heslom, Boot Protocol, kľúče | niekoľko úloh |
| **Po veľkej práci** | BLE (HOGP) → **Bluetooth ovládače** a BLE klávesnice; potom **vstavaný Bluetooth** X96 (podľa čipu: DT, UART, firmvér) a RPi | veľká, viac fáz |

**Moje odporúčanie:** na písanie teraz **klávesnica s USB prijímačom 2,4 GHz** (funguje hneď, aj na X96).
Bluetooth robiť **od USB adaptéra** (jeden čip pre všetky krabičky, jednoduchšie skúšky), najprv klasickú
klávesnicu, potom BLE pre ovládače, a vstavaný čip X96 až keď budeme vedieť, ktorý naše krabičky majú. [H]

Rozloženie klávesnice (SK/EN, prepínanie) je **nezávislé od toho, ako je klávesnica pripojená** – jadro dá
rovnaké kódy klávesov z USB aj Bluetooth, rozloženie rieši `pohlad/src/klavesnica`. [F]

## 7. Otvorené otázky a ďalšie kroky

1. **Ktorý čip majú naše X96 Max Plus?** Návrh: (a) diagnostický štart s dočasne zapnutým slotom SDIO
   (`mmc@ffe03000` → `okay` len pre jeden štart cez zavádzač); KLÍČ zapíše „Wi-Fi SDIO výrobca:čip“ (R178) a slot
   hneď odpojí – nič sa nezapisuje do krabičky; alebo (b) vlastník pozrie nápis na module po otvorení krabičky.
2. **Zapojenie BT na X96 Max Plus** (UART_A? GPIOX_17? prebúdzanie?) – prečítať výrobcov popis hardvéru (len
   čítanie, nič sa do krabičky nezapisuje) alebo zmerať.
3. **Takt 32 kHz pre BT** pri vypnutej Wi-Fi.
4. **Tepelný pokus**: radič BT zapnutý v pokoji, s pomalým skenovaním BLE – rozdiel teploty voči vypnutému.
5. Rozhodnutie vlastníka: smie byť na karte firmvér Bluetooth (Realtek/Cypress) ako samostatné súbory
   s licenciou – rovnako ako dnes firmvér dekodéra videa?
