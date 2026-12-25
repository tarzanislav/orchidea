# H432 – súborový systém dátovej časti kľúča/karty pre veľké súbory (> 4 GB)

**Vlákno A, 25. 12. 2026 – výskum a plán, nič sa neprogramuje.** Podnet vlastníka (25. 12. 4:29): „aby tam na tej
druhej, väčšej časti bol buď NTFS, alebo linuxový žurnálovací systém ext4? – kľúč sa z krabičky aj tak už nebude
vyberať“. 4:32: „do PC je možné doinštalovať softvér na čítanie aj zápis ext4 … ponúkol by sa na inštaláciu –
dalo by sa?“. 4:36: zmena až po odoslaní obrazu kamarátovi, na samostatnej vetve, so skúškou na krabičke – „len či
toto budeme vedieť potom odoslať ako aktualizáciu?“ (časť 9).

Dôvod: filmy stiahnuté z Kinovne (H431), vlastné videá z telefónu/PC (H429), hudba a fotky – **FAT32 nedovolí súbor
nad 4 GB** (najviac 4 GiB − 1 B; fatgen103: dĺžka súboru je 32-bitové číslo).

Značky: **[F]** = overené v kóde repozitára, v norme/špecifikácii, v dokumentácii alebo v stiahnutom zdrojovom
súbore (s odkazom); **[H]** = úsudok, odhad alebo neoverený údaj – treba overiť skúškou.

---

## 0. Zhrnutie (na jednu obrazovku)

1. **Dnes [F]:** 2. oddiel je **FAT32 `ORCHIDEA`** cez celý zvyšok kľúča/karty. Píše doň Zapisovač (priamo do
   sektorov, vlastným kódom KORENÍ) aj KLÍČ (ovládač `vfat` jadra). Je na ňom čierna skrinka, nastavenia, Album,
   hybrid, médiá A18, archív meraní – a na Amlogic **sady jadra H262, ktoré číta aj zapisuje náš U-Boot príkazmi
   `fatload`/`fatwrite`**. Jadrá všetkých dosiek majú **exFAT, NTFS3 aj ext4 zabudované**; F2FS len RPi.
2. **Porovnanie:** NTFS a F2FS pre nás **nie**. Reálne voľby sú **exFAT** a **ext4**.
3. **Odporúčanie – variant C:** 2. oddiel **ostáva FAT32** (menší, napr. 16 GiB – nastavenia, čierna skrinka,
   hybrid, Album, sady jadra; Windows ho číta bez inštalácie) a **nový 3. oddiel ext4 „MEDIA“** cez zvyšok pre
   filmy, videá, hudbu a obrázky.
4. **Koordinátorov smer „exFAT“ – čiastočne vyvrátený:** Windows exFAT číta aj zapisuje a jadro ho má [F]. Ale
   (a) kľúč sa z krabičky nevyberá, médiá pôjdu cez sieť (H429); (b) krabičky sa vypínajú vytiahnutím zdroja (H405)
   a sťahovanie filmu trvá hodiny – rozhoduje **žurnál**, ktorý exFAT nemá; (c) exFAT na 2. oddiele by **rozbil
   aktualizáciu jadra Amlogic H262** (U-Boot exFAT nevie); (d) vlastného kódu by bolo treba viac ako pre C.
5. **Aktualizáciou na diaľku (časť 9): áno, variant C sa dá doručiť ako aktualizácia KLÍČA** – nové jadro netreba
   (ext4 je v jadre X96 aj RPi už dnes). Postup na mieste **bez presúvania dát**: zmenšiť FAT32 za posledný
   použitý klaster a do uvoľneného miesta dať ext4. Každý krok je samostatne bezpečný a po výpadku prúdu
   pokračuje. Podmienka: kým nie je prevod hotový, nesťahovať veľké médiá na 2. oddiel.
6. **ext4 vo Windows:** vstavané `wsl --mount` **USB kľúče ani čítačky kariet nepodporuje** [F]; Ext4Fsd je
   zadarmo, ale cudzí ovládač „ready to be tested“ [F] – nie do produktu. Čierna skrinka ostáva na FAT32. Vlastný
   čítač ext4 v Zapisovači je nepovinná neskoršia fáza.

---

## 1. Ako je to dnes

### 1.1 Rozvrh kľúča/karty [F]

| oddiel | systém | veľkosť | kto ho vytvorí | kód |
|---|---|---|---|---|
| prvé 4 MiB | – | 4 MiB | obraz z CI | zavádzač, sektor 0 s MBR |
| 1. (systémový) | FAT32 `SKLENIK` | 4 GiB (generácia H263; staršie 256 MiB a 1 GiB) | obraz z CI | `sklenik/korene/src/oddiel.rs` – `GENERACIE` |
| 2. (dátový) | **FAT32 `ORCHIDEA`** (server zberača `MERANIA`) | **celý zvyšok** (najmenej 2 GiB) | Zapisovač pri zápise obrazu (R274); KLÍČ sám, ak chýba (server R271, krabičky R279) | `oddiel::vytvor_s`, `oddiel::naformatuj` (fatgen103), `klic/src/oddiel_merani.rs::zaisti_druhy` |

- Zapisovač 2. oddiel **nezapisuje cez Windows**, ale priamo do sektorov (`DiskPrudom` v `sklenik/sadic/src/main.rs`,
  `zip::druhy_oddiel_s_hybridom`): najprv prázdny FAT32 do nepridelenej oblasti, potom súbory
  (`oddiel::zapis_subory` – `HYBRID/`, `_domov`, údaje zo zálohy H263), **až nakoniec** záznam v MBR.
- Zapisovač 2. oddiel **inak neformátuje** – `exfat`, `ntfs`, `ext4`, `f2fs` … sú len vo formátovaní celého disku
  (`sklenik/sadic/src/formatuj.rs`).
- Príprava kľúča H371 pred zápisom **zmaže tabuľku oddielov a vynuluje prvý a posledný 1 MiB disku**
  (`sklenik/sadic/src/priprava.rs`, bod 3) – dôležité pre 5.3.

### 1.2 Kto píše na 2. oddiel [F]

| čo | cesta na 2. oddiele | kód |
|---|---|---|
| **čierna skrinka** (režim používateľa) | `ORCHIDEA/CIERNA_SKRINKA/SKRINKA.TXT` (≤ 512 KiB, atomické prepísanie) | `klic/src/cierna_skrinka.rs` |
| nastavenia aplikácií | `ORCHIDEA/NASTAVENIA/…` | `klic/src/nastavenia_oddiel.rs` (H76) |
| pamäť S3/IPTV, register, plagáty, šetriče, pozadia | `ORCHIDEA/PAMAT/…`, `ORCHIDEA/REGISTER/` | `klic/src/s3.rs` – `OddielKarty::otvor_na_datovom` |
| Album | `ORCHIDEA/ALBUM/` | `album_sukromne.rs`, `setric_album.rs` |
| hybrid + dátový obraz ext4 v súbore | `HYBRID/debian13-arm64.sqfs`, `HYBRID/data.img` (predvolene 1 GiB) | `klic/src/hybrid.rs` |
| **sady jadra Amlogic (H262)** | `jadro/a|b/amlogic/Image`, `jadro/a|b/dtb/…`, `jadro/stav.txt`, `jadro/pokus.txt` | `klic/src/jadro_amlogic.rs`; U-Boot `sklenik/boot/amlogic/jadro.cmd` (**`fatload`** a **`fatwrite`** počítadla pokusov) |
| skúšobné médiá A18 | `ORCHIDEA-MEDIA/<blake3>` | `klic/src/media.rs` |
| archív starých meraní | `MERANIA-ARCHIV/` | `klic/src/archiv_merani.rs` |

Na **1. oddiele**: `SKLENIK.TXT`, `API-TOKENY.TXT`, `HYBRID.TXT`, `POLOHA.TXT`, aktualizácie R264, `MERANIA/`.
Verejný kľúč kanála aktualizácií je **konštanta v programe** (`korene/src/kanal.rs::VEREJNY_KLUC`), nie súbor na
karte.

### 1.3 Pripájanie a kontrola [F]

- Pripája sa **len na chvíľu** (pripojiť – zapísať – `fsync` – odpojiť): `kontrola_karty::pripoj_fat` s typom
  napevno `"vfat"` a voľbami `flush,utf8` (`klic/src/sys.rs`), `s3.rs` s `VOLBY_FAT_S3`.
- **Napevno FAT32 je na ~25 miestach:** `zaznam.rs` (6), `server_zberaca.rs` (3), `archiv_merani.rs`, `media.rs`,
  `jadro_amlogic.rs`, `aktualizacia.rs`, `zavadzanie.rs`, `s3.rs`, `hybrid.rs` (`oddiely_pre_hybrid` – len oddiely
  2–4 so značkou `FAT32   `), `aplikacia_hybridu.rs`, `kontrola_karty.rs`, KORENE `oddiel.rs` (3),
  `zaloha_karty.rs`; plus U-Boot `jadro.cmd`.
- **Kontrola pri štarte** (`klic/src/kontrola_karty.rs`, H322): vlastný `korene/kontrola_fat.rs` +
  `korene/oprava_fat.rs`; sama krabička smie zmazať len značku nečistého odpojenia, opravu len po **otázke na TV**.
- **Hýfa** (`klic/src/hyfa_oprava.rs`, H317) kontroluje 2. oddiel raz denne; exFAT **len ohlási** – vlastná
  kontrola exFAT neexistuje.

### 1.4 Krabičky vlastníka vs. obraz používateľa [F]
Rozvrh je **rovnaký**; líši sa 1. oddiel (`rezim=pouzivatel`, H340/H357) a čierna skrinka (len v režime
používateľa). X96 beží z **USB kľúča** (`sda1/sda2`), Odroid C4 a RPi zo **SD karty**; do eMMC sa nezapisuje
(`druh_disku`, `smie_dostat_oddiel`, H327).

### 1.5 Čo číta PC [F]
- Vlastník čiernu skrinku číta po vložení kľúča do PC – Windows 2. oddiel (FAT32) pripojí s písmenom.
- Zapisovač pri „Zachovať nastavenia“ (H263, `sadic/src/zachovaj.rs`) **číta 2. oddiel priamo zo sektorov**
  (`korene/src/zaloha_karty.rs`) a po zápise ho vráti.

---

## 2. Porovnanie súborových systémov

### 2.1 Tabuľka

| | **FAT32 (dnes)** | **exFAT** | **NTFS (ntfs3)** | **ext4** | **F2FS** |
|---|---|---|---|---|---|
| najväčší súbor | 4 GiB − 1 B [F fatgen103] | prakticky bez limitu (64-bit dĺžka) [F špecifikácia] | bez limitu pre nás [F] | 16 TiB pri bloku 4 KiB [F] | ~3,9 TiB [H] |
| výpadok zdroja | bez žurnálu; 2 kópie FAT; značka nečistého odpojenia | **bez žurnálu**; zvyčajne **1 FAT** (2 len pri TexFAT, ktoré Linux nemá) + bitmapa; príznak VolumeDirty; súčty sád záznamov [F špecifikácia; H správanie ovládača] | žurnál $LogFile, ntfs3 ho prehrá len čiastočne; po výpadku často treba `chkdsk` vo Windows [H] | **žurnál JBD2**, jadro ho **prehrá samo pri pripojení**, `data=ordered` [F dokumentácia jadra] | kontrolné body + dopredné obnovenie [F dokumentácia jadra] |
| atómové premenovanie | nie zaručene | nie zaručene [H] | áno [H] | **áno** (jedna transakcia) [F] | áno [H] |
| opotrebenie flash | FTL lacných kľúčov ladený na FAT [H] | norma SD pre SDXC [H] | MFT + $LogFile – veľa malých zápisov [H] | metadáta 2× (žurnál); pri veľkých súboroch a pripojení len na čítanie zanedbateľné [H] | upratovanie (GC) zapisuje aj v nečinnosti [H] |
| jadro Amlogic/Allwinner 6.18.64 | `=y` [F] | `=y` [F `jadro.config`, overuje CI] | `=y` [F, overuje CI] | `=y` z `arch/arm64/configs/defconfig` [F, stiahnuté 25. 12.]; CI to výslovne nekontroluje | **nie je** v arm64 defconfig [F] |
| jadro RPi (`stable_20250916`) | `=y` [F] | `=y` [F] | `=y` [F] | `=y` v `bcm2711_defconfig` [F]; RPi 1/2/3 32-bit [H] | `=y` v `bcm2711_defconfig` [F] |
| U-Boot X96 (`x96-uboot.config`) | `CMD_FAT`, `FAT_WRITE` [F] | **nie** [F] | nie [F] | `CMD_EXT4` (čítanie), zápis nie [F] | nie [F] |
| Windows bez programov | číta aj píše | **číta aj píše** [F] | číta aj píše | **nečíta** | nečíta |
| výkon na slabom ARM | dobrý; skok vo veľkom súbore cez reťaz FAT [H] | dobrý; súvislý súbor (NoFatChain) = skok bez reťaze [F špecifikácia] | ťažší ovládač [H] | dobrý; rozsahy = skok O(log n) [F] | dobrý, GC na pozadí [H] |
| licencie | verejná špecifikácia | špecifikácia verejná od 2019 [F]; patenty Microsoft bezplatne pre členov OIN [H] | formát neverejný | otvorený formát [H] | otvorený [H] |
| **náš vlastný kód** | KORENE: formát, zápis súborov, čítanie, kontrola, oprava [F] | Zapisovač `exfat.rs`: **formát + zápis súborov do nového zväzku** (súbor > 4 GB v CI cez `fsck.exfat` a nezávislý `nastroje/citaj_exfat.py`) [F]; čítanie, kontrola, oprava **nie** | Zapisovač `ntfs.rs`: formát + zápis do nového zväzku (CI `ntfsfix`, `ntfscat`, `chkdsk`) [F] | Zapisovač `ext.rs`: **len formát** (ext2/3/4, žurnál, rozsahy; bez `64bit`, `flex_bg`, `uninit_bg`, `metadata_csum`); zápis súborov „zatiaľ nie je“; čítanie nie [F]; CI `e2fsck -fn` [F] | Zapisovač `f2fs.rs`: len formát (CI `fsck.f2fs`) [F] |

Zdroje mimo repozitára (25. 12. 2026): Microsoft Learn „Mount a Linux disk in WSL 2“; github.com/bobranten/Ext4Fsd;
Phoronix „NTFS3 … Linux 7.1“; `arch/arm64/configs/defconfig` (torvalds/linux, master);
`arch/arm64/configs/bcm2711_defconfig` (raspberrypi/linux, rpi-6.12.y).

### 2.2 Vyradené
- **NTFS** – v Linuxe 7.1 pribudol nový ovládač NTFS, ntfs3 od Paragonu ostáva a dostáva opravy (aj v kontrole
  prehrávania žurnálu) [F Phoronix]; my sme na 6.18. Po vytiahnutí zdroja ho správne opraví až `chkdsk` vo
  Windows [H] – kľúč sa však nevyberá. **Nie.**
- **F2FS** – Windows nečíta, Amlogic/Allwinner ho v jadre nemajú (= nové jadro), GC proti „chladnému systému“,
  náš kód ho len formátuje. **Nie.**

---

## 3. Tri varianty a odporúčanie

| | **A – exFAT na celom 2. oddiele** | **B – ext4 na celom 2. oddiele** | **C – FAT32 (2.) + ext4 MEDIA (3.)** ⭐ |
|---|---|---|---|
| súbor > 4 GB | áno | áno | áno (na MEDIA) |
| vytiahnutie zdroja počas sťahovania | riziko ako dnes, bez kópie FAT | **žurnál** | **žurnál** na MEDIA; FAT32 pripájaný na chvíľu ako dnes |
| čierna skrinka vo Windows bez inštalácie | áno | **nie** | **áno** |
| médiá vo Windows bez inštalácie | áno | nie | nie – cez sieť (H429), neskôr vlastný čítač v Zapisovači |
| jadro Amlogic po sieti (H262, U-Boot) | **rozbité** – U-Boot exFAT nevie; treba nový U-Boot a presun sád jadra | **rozbité** – U-Boot ext4 len číta, počítadlo pokusov nezapíše | **bez zmeny** |
| zmeny v KLÍČI | ~25 miest, nový **vlastný kontrolór + opravár exFAT**, otázka opravy pre exFAT | ~25 miest | **nový malý modul** MEDIA; 25 miest FAT32 bez zmeny |
| zmeny v KORENIACH | exFAT: vytvorenie, zápis, **čítanie** (H263), kontrola – nové alebo prenesené | ext4: vytvorenie, **zápis súborov**, **čítanie** – nové | ext4: len vytvorenie (prenos `ext.rs`) + 3. záznam MBR |
| zmeny v Zapisovači | zápis obrazu + H263 na exFAT | zápis obrazu + H263 na ext4 (vlastný zapisovač **aj** čítač ext4) | 2. oddiel s pevnou veľkosťou + MEDIA; **pri prepísaní môžu médiá ostať** (5.3) |
| prevod na diaľku (časť 9) | celé preformátovanie 2. oddielu (záloha všetkého) | celé preformátovanie | **zmenšenie FAT32 bez presunu dát** + nový oddiel |
| odhad práce [H] | veľký | veľký | **stredný** |

**Odporúčanie: variant C.** Dôvody:

1. **Odolnosť tam, kde vzniká riziko** – dlhé zápisy a vytiahnutie zdroja: ext4 metadáta po pripojení obnoví
   jadro samo, bez nášho opravára a bez otázky na TV.
2. **Nič, čo funguje, sa neprerába** – čierna skrinka, nastavenia, „Zachovať nastavenia“, hybrid, Album, sady jadra
   H262, vlastná kontrola FAT32.
3. **Médiá prežijú prepísanie systému** (5.3) a **prevod sa dá doručiť aktualizáciou** bez presúvania dát (časť 9).
4. **Chladne a šetrne:** MEDIA sa pripája **len na čítanie** (prehrávanie), na zápis len počas prenosu.
5. **Vlastný kód:** formátovač ext4 už máme (CI ho overuje `e2fsck`); zvyšok robí jadro.

**Kedy by bol lepší A (exFAT):** keby vlastník chcel kľúč s filmami bežne vyberať a pozerať či plniť vo Windows.
Povedal opak.

### 3.1 exFAT vs. ext4 + vlastný čítač v Zapisovači (otázka koordinátora 4:32)

| | exFAT (A) | ext4 + vlastný čítač v Zapisovači |
|---|---|---|
| prístup z Windows | bez inštalácie, čítanie aj zápis | cez Zapisovač: čítanie a kopírovanie do PC; **zápis z PC** = vlastný zapisovač ext4 so žurnálom – veľká a riziková práca [H] |
| čo dopísať | KORENE exFAT (čítanie, zápis, kontrola, oprava) | čítač ext4 (superblok, skupiny, inódy, rozsahy, priečinky; pri nečistom zväzku prehratie žurnálu v pamäti alebo odmietnutie) [H] |
| odolnosť na krabičke | slabšia | **lepšia** |
| riziko vo Windows | – | oddiel s typom FAT/NTFS a neznámym obsahom vyvolá výzvu „naformátovať“; typ **0x83** Windows nepripojí [H – overiť] |

**Záver:** ext4, v podobe C – vlastný čítač ext4 v Zapisovači nie je podmienkou (čierna skrinka ostáva na FAT32),
len neskoršie pohodlie („Skopírovať médiá z kľúča do PC“).

### 3.2 ext4 vo Windows – čo existuje (len pre informáciu)
- **`wsl --mount`** (vstavané, zadarmo): Windows 11 alebo WSL z Microsoft Store, práva správcu, vždy celý disk;
  **„does not currently support USB/flash drives/SD card readers“** [F Microsoft Learn]. **Pre náš kľúč nie.**
- **Ext4Fsd (bobranten):** zadarmo, GPL-2.0, podpísaný ovládač pre Windows 10/11, čítanie aj zápis vrátane
  `metadata_csum` a `64bit`, žurnál len prehrá; stránka: „ready to be tested“ [F]. Cudzí ovládač s plným prístupom
  na disk – **do produktu nie**, nanajvýš poznámka v návode pre pokročilých.
- Ext2Fsd (roky neudržiavaný), Paragon (platený), cudzie čítačky – **nie**.

---

## 4. Rozvrh (variant C)

| oddiel | systém | veľkosť | typ MBR | menovka |
|---|---|---|---|---|
| 1. | FAT32 | 4 GiB (H263, bez zmeny) | 0x0C | `SKLENIK` |
| 2. | FAT32 | **16 GiB** pri kľúči ≥ 32 GB; menší kľúč – celý zvyšok ako dnes, bez MEDIA [H – na rozhodnutie] | 0x0C | `ORCHIDEA` |
| 3. | **ext4** (žurnál, rozsahy) | zvyšok, zarovnaný na 4 MiB | **0x83** | `MEDIA` |

- **16 GiB [H]:** hybrid ~1,4 GB + `data.img` 1 GiB + plagáty, šetriče, Album, nastavenia, sady jadra (~2 × 40 MB),
  archív meraní – dnes jednotky GB, s rezervou. Album môže neskôr prejsť na MEDIA.
- **Hustota inódov:** `ext.rs` dáva 16 KiB na inód a **nepoužíva `uninit_bg`/`flex_bg`** → zapíše celé tabuľky
  inódov hneď [F]. Pri 100 GB ~1,6 GB metadát [H výpočet: 100 GB ÷ 16 KiB × 256 B] – pomalé a zbytočné
  opotrebenie. Pre MEDIA **256 KiB na inód** (~100 MB) [H] – nový parameter.
- **Priečinky MEDIA** (podnet 4:24–4:29): `Filmy/`, `Videa/`, `Hudba/`, `Obrazky/`, `Fotografie/`, `Stiahnute/`
  (rozpracované `.part`). ext4 ukladá mená v UTF-8 bez obmedzení [F]; mená bez diakritiky s podčiarkovníkom sú
  bezpečnejšie pri prenose cez PC/telefón, zobrazované meno s diakritikou môže byť v opise priečinka [H –
  rozhodnutie H429].
- **Pripojenie [H]:** prehrávanie `ro,noatime,nosuid,nodev,noexec`; prenos
  `rw,noatime,nosuid,nodev,noexec,data=ordered,errors=remount-ro,commit=30`; bez `discard` (prípadne `FITRIM` v
  chladnom čase na SD).

---

## 5. Plán – nové obrazy

### Fáza 0 – rozhodnutie vlastníka
Variant (C / A), veľkosť 2. oddielu, najmenší kľúč pre MEDIA (32 GB?). Poradie podľa 4:36: **až po odoslaní obrazu
kamarátovi**, samostatná vetva, skúška na krabičke vlastníka.

### Fáza 1 – jadro a CI (malé, bez rizika)
1. `sklenik/jadro.config`: výslovne `CONFIG_EXT4_FS=y` s komentárom H432 (dnes len z defconfig).
2. `sklenik.yml`, „Kontrola nastavenia jadra“: `CONFIG_EXT4_FS=y` medzi povinné (ako R122/H242). Jadro sa tým
   **nemení** (už ho má), len sa to stráži.

### Fáza 2 – KORENE + Zapisovač
1. Prenos formátovača ext4 zo `sadic/src/ext.rs` do KORENÍ (spoločný kód Zapisovača aj KLÍČA, ako FAT32 v
   `oddiel.rs`); hustota inódov; menovka `MEDIA`.
2. `oddiel.rs`: 2. oddiel s **pevnou dĺžkou**; `vytvor_media` – ext4 do nepridelenej oblasti, **potom** 3. záznam
   MBR (ako R274/H182: najprv zväzok, potom tabuľka), overenie čítaním; zvyšok sektora 0 bajt po bajte rovnaký.
3. Zapisovač (`main.rs::druhy_oddiel`, `zip::druhy_oddiel_s_hybridom`, `zapis_obrazu.rs`): po 2. oddiele aj MEDIA;
   riadok „médiá: ext4 X GB (vo Windows neviditeľné – plní sa cez krabičku)“.
4. H263: bez zmeny, kontrola miesta počíta s menším 2. oddielom.
5. Server zberača (R271), `zaisti_druhy` (R279): bez zmeny.

### Fáza 3 – KLÍČ
1. Nový modul (napr. `klic/src/media_oddiel.rs`): 3. oddiel **spúšťacieho disku**, nikdy eMMC
   (`smie_dostat_oddiel`), superblok ext4 s menovkou `MEDIA` (cudzí sa nepripojí); `ro`/`rw` podľa časti 4; zámok
   ako `kontrola_karty::ZAPIS`.
2. Pri štarte len čítanie superbloku (`s_state`, počet chýb) → čierna skrinka; pri chybe hlásenie na TV. Žiadna
   vlastná oprava ext4 – jadro prehrá žurnál; pri chybe len na čítanie; krajné riešenie: Zapisovač MEDIA znovu
   naformátuje (len po potvrdení).
3. Veľké súbory (H429, H431): `Stiahnute/meno.part`, `fsync`, **premenovanie** (atómové), `fsync` priečinka; pred
   prenosom voľné miesto (`statvfs`).
4. `oddiely_pre_hybrid`, `hyfa_oprava.rs`, kontrola FAT pri štarte: **bez zmeny** (3. oddiel nie je FAT32) – overiť
   skúškou.
5. Kľúč **bez** MEDIA: súbory do 4 GiB − 1 B na 2. oddiel; väčší film KLÍČ odmietne vetou (a ponúkne prevod –
   časť 9). Delenie na časti < 4 GiB so spájaním v LÝRE [H] – len ak bude treba.

### Fáza 4 – nepovinné: vlastný čítač ext4 v Zapisovači
„Skopírovať médiá z kľúča do PC“ – len čítanie; pri príznaku `needs_recovery` odmietnutie („vložte kľúč do
krabičky, zapnite a riadne vypnite“) alebo prehratie žurnálu len v pamäti.

### 5.3 Médiá pri prepísaní kľúča
H371 **zmaže tabuľku a vynuluje posledný 1 MiB disku** [F `priprava.rs`] – to je koniec MEDIA. Na zachovanie médií
musí Zapisovač rozpoznať náš rozvrh (1. a 2. oddiel s rovnakým začiatkom, 3. = ext4 `MEDIA`), koniec disku
**nevynulovať**, zapísať 1. a 2. oddiel a záznam č. 3 vrátiť nezmenený; voľba „Ponechať médiá na kľúči (X GB)“,
predvolene áno. Inak H371 ako dnes – a okno výslovne povie, že médiá sa zmažú.

---

## 6. Skúšky a CI (nezávislí rozhodcovia)

| čo | kde | rozhodca |
|---|---|---|
| rozvrh 1+2+3 na riedkom obraze 64 GB | KORENE, `sklenik.yml` | `sfdisk`, `fsck.fat -n` (p1, p2), **`e2fsck -fn`** (p3) |
| jadro behúňa: p3 ext4, súbor 5 GB, odpojenie | `sklenik.yml` (slučka s oddielmi ako H322) | `e2fsck -fn`, `sha256sum` |
| výpadok počas zápisu | qemu s KLÍČOM alebo `dm-flakey` | jadro prehrá žurnál; `e2fsck -fn` bez chýb; `.part` ostane, cieľ nie |
| Windows: p2 s písmenom a čistým `chkdsk`, p3 typ 131 **bez písmena** | `zostavenie.yml` (virtuálny disk ako H263) | `Get-Partition`, `Get-Volume`, `chkdsk` |
| prepísanie s „Ponechať médiá“ | `zostavenie.yml` + Linux | odtlačok súboru na p3 pred a po |
| U-Boot H262 po zmene rozvrhu | simulátor U-Bootu (sandbox) v `sklenik.yml` – doplniť kľúč s 3 oddielmi | `fatload` sady jadra z p2, `fatwrite` počítadla |
| prevod na mieste (časť 9) | KORENE + slučka s oddielmi | `fsck.fat -n` p2, `e2fsck -fn` p3, odtlačky súborov p2 pred/po, **výpadok po každom kroku** |

---

## 7. Riziká
1. **Prepísanie kľúča zmaže médiá** (H371) – riešenie 5.3.
2. **Windows a neznámy oddiel:** Správa diskov ukáže oddiel bez písmena; človek ho môže „inicializovať“. Typ 0x83
   výzvu na formátovanie zrejme nevyvolá [H] – overiť na Windows 10 a 11.
3. **Výpadok počas zápisu:** metadáta chráni žurnál; posledné sekundy (`commit`) sa môžu stratiť – `.part` +
   premenovanie + pokračovanie sťahovania.
4. **Formátovač ext4 bez `metadata_csum`:** horšie odhalenie poškodenia; doplnenie (CRC32c, vlastný kód) – samostatná
   úloha [H].
5. **Pevná veľkosť 2. oddielu** môže časom nestačiť – rezerva 16 GiB.
6. **Opotrebenie a teplo:** MEDIA na zápis len počas prenosu; veľké prenosy v chladnom čase podľa Hýfy [H].
7. **Prepis sektora 0 pri prevode na mieste** (časť 9) – jediný 512 B zápis; pri prerušení presne počas neho by kľúč
   nemusel naštartovať (oprava len Zapisovačom). Rovnaké riziko má už dnes R279 (KLÍČ dopĺňa záznam 2. oddielu) [F].

---

## 8. Vedľajší nález [F]
`klic/src/tv_obrazovka/stav_krabicky.rs::miesto_usb` pripája cudzí oddiel ext4 len na čítanie **bez `noload`**
(`sys::pripoj` bez volieb). Jadro tak pri nečistom žurnále cudzieho disku žurnál prehrá a **na cudzí disk
zapíše** – v rozpore s H327 (`tv_obrazovka.rs` a `setric_fotky_commons.rs` `noload` používajú). Oprava: voľby
`VOLBY_EXT4_CITANIE` – jednoriadková úloha pre vlákno, ktoré drží `stav_krabicky.rs`.

---

## 9. Dá sa zmena doručiť aktualizáciou na diaľku? (otázka vlastníka 4:36)

**Krátko: áno – variant C ako aktualizácia KLÍČA, bez nového jadra a bez vyberania kľúča.** Varianty A a B by na
diaľku boli výrazne horšie (celé preformátovanie 2. oddielu a na X96 rozbitá aktualizácia jadra H262).

### 9.1 Čo dnes vie kanál aktualizácií [F]
- Kanál u používateľa (H350, `korene/src/kanal.rs`, `docs/kanal-pouzivatel.md`) inštaluje **len druh `klic`**
  (programy a systém v pamäti). **Jadro, popis hardvéru ani U-Boot touto cestou nemení.**
- Jadro po sieti existuje len cez zberač: RPi H33 (tryboot, `klic/src/zavadzanie.rs`) a Amlogic H262 (náš U-Boot +
  `amlogic/jadro.scr`, sady jadra na **2. oddiele FAT32**, `klic/src/jadro_amlogic.rs`) – balík
  `zavadzanie-aarch64`. Kanál používateľa ho dnes **nenesie**.

### 9.2 (1) Čo má súčasné jadro v obraze zabudované – bez novej verzie jadra
| | X96 / Odroid C4 (Amlogic, 6.18.64) | Allwinner | RPi |
|---|---|---|---|
| exFAT | `=y` [F, CI overuje] | `=y` [F] | `=y` [F, CI overuje] |
| NTFS3 | `=y` [F, CI overuje] | `=y` [F] | `=y` [F, CI overuje] |
| **ext4** | **`=y`** [F: postup v CI = `make defconfig` (arm64 defconfig má `CONFIG_EXT4_FS=y`) + `jadro.config` + `jadro-odroid.config`, ktoré ext4 nevypínajú; `CONFIG_MODULES` vypnuté → všetko zabudované] | `=y` [F, rovnako] | `=y` (`bcm2711_defconfig`) [F]; ostatné modely [H] |
| F2FS | **nie** | nie | `=y` (RPi 4/5) [F] |

**Potvrdenie na živej krabičke [H → F]:** `cat /proc/filesystems` na krabičke 02 (alebo riadok do čiernej
skrinky v ďalšej verzii KLÍČA – hybrid to už kontroluje funkciou `hybrid.rs::over_jadro`). **Do úvahy teda prichádzajú
exFAT, NTFS3 a ext4 – F2FS nie.**

### 9.3 (2) Bezpečný prevod na mieste z KLÍČA (variant C)

**Hlavná myšlienka – žiadne presúvanie ani preformátovanie dát:** FAT32 sa dá **zmenšiť**, ak sú všetky klastre
za novým koncom voľné. Linux `vfat` prideľuje klastre postupne od miesta zapamätaného v FSInfo a Zapisovač zapisuje
súbory súvisle od začiatku [F `oddiel::zapis_subory`; H pre `vfat` pri dlhom používaní], takže na mladom kľúči
s pár GB dát je koniec 2. oddielu prázdny. Nová dĺžka 2. oddielu = **väčšie z (16 GiB, posledný použitý klaster +
rezerva)**, zarovnané na 4 MiB.

**Kroky (každý zanechá platný disk; stav sa zapisuje do `PREVOD-H432.TXT` na 1. oddiel – atomicky, nový súbor +
premenovanie):**

| krok | čo | ak vypadne prúd počas/po kroku |
|---|---|---|
| 0 | podmienky: kľúč/karta (nie eMMC), ≥ 32 GB, 2. oddiel = náš FAT32, nebeží film ani hybrid, teplota pod prahom, **súhlas človeka na TV** (H318 – brána človeka) | nič sa nezmenilo |
| 1 | **záloha malých dát** na 1. oddiel `ZALOHA-H432/` s BLAKE3: `ORCHIDEA/NASTAVENIA`, `PAMAT/S3`, `PAMAT/IPTV`, `REGISTER`, čierna skrinka, `jadro/stav.txt` (spolu rádovo MB) – zoznam podľa `zaloha_karty::rozhodni` [H veľkosť]; overenie čítaním | záloha ostane, krok sa zopakuje |
| 2 | odpojiť všetky pripojenia 2. oddielu, otvoriť **výlučne** (`O_EXCL`, ako `oprav_potvrdeny`), zámok `ZAPIS`; **úplná kontrola** `oprava_fat::analyzuj` – pri akejkoľvek chybe **stop** (len hlásenie) | nič sa nezmenilo |
| 3 | výpočet posledného použitého klastra; ak je za limitom → **odklad** s hlásením („na kľúči je priveľa dát – prevod cez Zapisovač“) | nič sa nezmenilo |
| 4 | **zmenšenie FAT32:** záložný zavádzací sektor (sektor 6) s novým počtom sektorov, potom hlavný (sektor 0), FSInfo (presný počet voľných); overenie čítaním. FAT ostáva väčšia, než treba – podľa fatgen103 prípustné [H – overiť `fsck.fat -n`] | zväzok menší než oddiel = platné; pri poškodenom hlavnom sektore ho obnoví zo záložného vlastný kód |
| 5 | **zmenšenie záznamu 2. oddielu v MBR** (jeden sektor, zvyšok bajt po bajte rovnaký); overenie | za 2. oddielom nepridelené miesto = platné |
| 6 | **ext4 MEDIA** do nepridelenej oblasti (formátovač z KORENÍ – metadáta, ~100 MB pri 256 KiB/inód) | neviditeľný zväzok bez záznamu – krok sa zopakuje |
| 7 | **3. záznam MBR** (typ 0x83); overenie; ohlásenie jadru (BLKPG, ako R271) | hotovo alebo zopakovať 7 |
| 8 | prvé pripojenie ext4 (jadro), vytvorenie priečinkov; kontrola, že zálohované súbory na 2. oddiele sedia s BLAKE3 → záloha na 1. oddiele sa **ponechá 30 dní**, potom zmaže (nič sa nestratí) | KLÍČ pri štarte podľa `PREVOD-H432.TXT` pokračuje |

- **Stavový stroj:** pri každom štarte KLÍČ najprv prečíta `PREVOD-H432.TXT`; nedokončený krok overí čítaním (čo je
  už na disku) a pokračuje. Kroky 4–7 trvajú sekundy (okrem 6 – desiatky sekúnd na USB 2) [H].
- **Veľké médiá:** nič sa nepresúva, takže fotky a hudba na 2. oddiele **ostanú**. Ak ich je toľko, že siahajú za
  limit (krok 3), prevod sa **odloží** – nikdy sa nič nemaže. (Neskôr ich KLÍČ môže presunúť na MEDIA.)
- **Dá sa kód Zapisovača použiť na krabičke?** Áno, po prenose do KORENÍ: `ext.rs` je čistý Rust bez cudzích
  knižníc, závisí len od rozhrania `Ciel` Zapisovača [F] – v KORENIACH sa nahradí `Read + Write + Seek` ako
  `oddiel::naformatuj`. Zmenšenie FAT32 je nový malý kód nad existujúcim `kontrola_fat`/`oprava_fat`.
- **Čo sa nemení:** 1. oddiel (okrem malej zálohy a stavu), sady jadra H262 (ostávajú na 2. oddiele), U-Boot.

### 9.4 (3) Nové jadro aktualizáciou?
- **Pre variant C netreba** – ext4 je v jadre už dnes.
- Keby bolo treba (napr. F2FS): RPi cez H33, Amlogic cez H262 – obe len cez **zberač**; kanál používateľa nesie len
  `klic`. Doplniť druh `zavadzanie` do kanála (H350) je samostatná, citlivá úloha (štart zo sady na 2. oddiele, U-Boot
  musí mať háčik `jadro.scr`) [H].
- Varianty A/B by na X96 **rozbili H262**: U-Boot (`x96-uboot.config`) exFAT nemá a ext4 vie len čítať, počítadlo
  pokusov `jadro/pokus.txt` by nezapísal [F]. Nový U-Boot sa na diaľku nevymieňa [F] – ďalší dôvod pre C.

### 9.5 (4) Odporúčané poradie
1. **Teraz:** obraz kamarátovi bez zmeny (rozhodnutie vlastníka 4:36). Do prevodu **nezapínať** sťahovanie
   z Kinovne ani prenos médií na kľúče bez MEDIA – 2. oddiel tak ostane malý a prevod bude vždy možný.
2. **Vetva H432:** fáza 1 (CI stráži ext4) → fáza 2 (nové obrazy s MEDIA) → skúška na krabičke vlastníka (02 X96).
3. **Prevod na mieste (9.3)** najprv v CI so simulovaným výpadkom po každom kroku, potom na **kópii kľúča**
   vlastníka, potom na jeho krabičke.
4. **Rodina kamaráta:** aktualizácia KLÍČA s prevodom, **so súhlasom na TV**, **čím skôr** – kým majú málo
   vlastných dát (menej klastrov na konci, menšia záloha). Až potom pre nich zapnúť sťahovanie a prenos médií.
5. Kľúče, kde prevod nejde (staré generácie s malým kľúčom, plný 2. oddiel): Zapisovač so „Zachovať nastavenia“
   (H263).
