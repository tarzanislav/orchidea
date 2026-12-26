# Aplikácia ORCHIDEA pre Windows a Android – návrh (H463, vlákno A, 26. 12. 2026)

**Stav: návrh, nič nie je naprogramované.** Značky: **[F]** = fakt overený v kóde vetvy `a-aktualizacia-g`
(f26484e8), **[H]** = hypotéza alebo odhad, ktorý treba overiť.

## 0. Rozhodnutia vlastníka (26. 12. 2026, 22:16 – 22:19)

- **Jedna aplikácia, jeden Domov** (ako na krabičke): **klient servera S3 (Kinovňa)** a **IPTV prehrávač** spolu,
  nie dve oddelené aplikácie. Pracovný názov aplikácie **„ORCHIDEA“**.
- **Prehrávač médií (LÝRA) sa ako aplikácia teraz nezapája** (rádiá, hudba, Moje médiá, hry, 432 Hz) – spojí sa
  neskôr ako univerzálny prehrávač. Jadro prehrávania (kontajnery, hodiny, synchronizácia, sieťové prúdy) sa
  použije **len vnútorne ako motor prehrávania filmov a staníc**, bez obrazoviek a funkcií LÝRY.
- **Rovnaká šetrnosť k serveru S3 ako krabička** – ten istý kód, presunutý do spoločného balíka, nie kópia (časť 3).
- **Jednotný systém v domácej sieti**: krabičky (X96, RPi), Windows a Android s tým istým účtom si vymieňajú
  knižnicu aj plagáty; **poradie je pevné – najprv domáca sieť, až potom server** (časť 6).
- Windows najprv, potom Android.

## 1. Čo sa dá použiť z repozitára

| Balík | Čo dáva aplikácii | Platforma dnes | Stav pre aplikáciu |
|---|---|---|---|
| `lyra/s3` (10,6 k riadkov) | klient servera S3: párovanie kódom, tokeny, profil schopností, domov, knižnica, detail, plán prehrávania, priebeh, udalosti; `#![forbid(unsafe_code)]` | neutrálny **[F]** | použiť priamo; `PLATFORMA = "linux"` **[F]** treba podľa cieľa (windows / android) |
| `lyra/iptv` (5,4 k) | M3U, Xtream Codes, XMLTV (program), zdroje, obľúbené | neutrálny **[F]** | použiť priamo |
| `lyra/prud` (24,5 k) | HTTP Range so zotavením, HLS s posunom, živé prúdy, kontajner vo vlákne, titulky z HLS a zo súboru, plán S3 → úloha | neutrálny **[F]** | použiť priamo (motor) |
| `media` (49 k) | kontajnery MKV/MP4/TS, **jadro prehrávania `Prehravanie` (R5d)** a **hodiny zo zvuku** – stroj bez vlákien riadený udalosťami (paket, snímka, obnova displeja, miesto vo zvuku, meranie) | neutrálny „nič zo systému“ **[F]** | použiť priamo – udalosti sa mapujú 1:1 na Media Foundation / MediaCodec a WASAPI / AAudio |
| `tv` (80 k, z toho obrazovky S3 + IPTV 26 k) | Domov (Mozaika), **obrazovky Kinovne** (párovanie, domov servera, knižnica, detail, OSD prehrávača, nastavenia, tematické, náhodný výber, titulky PGS), **obrazovky IPTV** (živá, VOD, seriály, detail, správa zdrojov), klávesnica na obrazovke, priestorová navigácia; kreslí do plátna `Platno` 1920 × 1080 | neutrálny **[F]**; skúšky bežia aj vo Windows (matica CI) **[F]** | použiť priamo; Domov obmedziť na Kinovňu, IPTV, Nastavenia |
| `pismo`, `vzhlad`, `formaty` | písmo, prvky TV, ikony, témy; JPEG, PNG, WebP (plagáty), QR | neutrálne **[F]** | použiť priamo |
| `siet`, `kryptografia` | DNS, mDNS (otázka A), HTTP/1.1, TLS 1.3 + 1.2, X.509 s koreňmi Mozilla, ECDSA/RSA overenie, AES, ChaCha20-Poly1305, HKDF | std zásuvky, vetva `cfg(windows)` v `http.rs` **[F]** | použiť priamo |
| `pohlad` – okno Windows | vlastné väzby user32/gdi32/shell32, DPI, celá obrazovka, kurzor, slučka `GetMessageW` bez časovača, `%APPDATA%\ORCHIDEA\` **[F]** | Windows + Wayland **[F]** | vyňať okno do spoločného modulu (nie kopírovať) |
| `gpu` | vlastné väzby COM na **Direct3D 12** a DXGI (načítanie DLL za behu), preklad do HLSL, Vulkan | **[F]** | vzor väzieb COM; výpočty nie sú potrebné |
| `sklenik/kreslenie` | snímka NV12 do rámca cez OpenGL ES 2.0, farby BT.601/709; funkcie GL dodá hostiteľ | **[F]** | Android: skladanie videa a OSD (EGL) |
| `sklenik/korene` | `aktualizacia` (balíky, BLAKE3), `kniznica_s3` (2. fáza – knižnica po častiach cez zberač, osolený kľúč účtu), `zber` (hľadanie cez `ff02::1`, rámce AEAD kľúčom domácnosti), `zip` | **[F]** | protokol suseda (časť 6), aktualizácie |
| `sklenik/zberac` | samoaktualizácia .exe (R264), **podpis balíkov ECDSA P-256 (H328, pripravené)**, program s oknom (podsystém GUI) **[F]** | Windows **[F]** | vzor balenia a aktualizácií |
| ORCHIDEA Zapisovač (`sklenik/sadic`) | .exe sa dnes stavia priamo `cargo build --release` na `windows-latest` – bez inštalátora **[F]** | Windows | rovnaký spôsob balenia |
| `h264`, `hevc` | rozbor SPS/PPS/hlavičiek rezov (pre bezstavové dekodéry RPi 4/5) **[F]** | neutrálne | len pre voliteľnú cestu D3D12 Video (časť 2) |

**Čo je dnes zamknuté v správcovi systému (KLÍČ) – len 64-bitový Linux [F]:** celá „logika“ Kinovne a IPTV na
krabičke: `s3.rs` (28 k riadkov, ~15 k kódu + 174 skúšok – relácia `RelaciaS3`, vlákno S3, úložisko na karte),
`s3_strazca.rs` (strážca požiadaviek H460), `s3_kniznica.rs` + `s3/kniznica_vlakna.rs` (uložená knižnica),
`s3_poziadavky_den.rs` (denný súhrn H462), `s3_pamat`, `s3_detail`, `s3_nahodny`, `s3_tematicke`, `s3_parovanie`,
`s3_krajiny`, `s3_verejne`, `plagaty.rs` (10 k – služba plagátov), `register_titulov`, `tempo`, `iptv.rs` (7 k) –
spolu ~66 k riadkov. Väzby na Linux: `std::os::unix`, `crate::sys`, karta FAT s dvoma slotmi, `/run`, KMS
a samostatný proces prehrávača `klic --prehraj --s3` **[F]**. Toto je hlavná práca – **presun do spoločného
balíka**, nie nové písanie.

**CI dnes [F]:** skúšky celého pracovného priestoru na Linux x86-64/ARM64, **Windows x86-64** (D3D12 cez WARP) a
macOS; okno prehliadača a editora fotografií (Pohľad) má samotest vo Windows so snímkou; ORCHIDEA Zapisovač a
zberač sa stavajú a skúšajú vo Windows; **Android**: celý pracovný priestor sa preloží pre `aarch64-linux-android`
a `x86_64-linux-android` (NDK, API 30) a skúšky bežia v emulátore API 34 – **žiadna aplikácia (APK) sa dnes
nestavia**.

## 2. Čo chýba

| Oblasť | Windows | Android |
|---|---|---|
| okno a kreslenie UI | okno z `pohlad`; plátno 1920 × 1080 → zmenšenie na okno (StretchDIBits; neskôr D3D11) | **NativeActivity bez „glue“ kódu** – vlastné spätné volania `ANativeActivity_onCreate`, `ALooper`, `ANativeWindow_lock` (Java nie je, `hasCode=false`) |
| vstup | klávesnica → klávesy ovládača (`tv::Kluc`), myš: zásah do obdĺžnikov navigácie (už existujú), koliesko; ovládač XInput neskôr | `AInputQueue`: D-pad diaľkového ovládača Android TV, dotyk (ťuk = zameranie + OK, ťah = posun), Späť; písanie klávesnicou na obrazovke z `tv` (systémová IME netreba) |
| **video dekódovanie hardvérom cez systém** | **Media Foundation** (MFT H.264, HEVC, MPEG-2) so správcom zariadenia D3D11 – snímky NV12 na GPU; vlastné väzby COM | **MediaCodec cez NDK** (`libmediandk.so`, API 21+) |
| zobrazenie snímok | swap chain DXGI + **D3D11 Video Processor**: video NV12 a OSD (BGRA s alfou) ako dva vstupy jedného `VideoProcessorBlt` – bez vlastného shadera **[H]** | MediaCodec → `AImageReader` (API 26) → `AHardwareBuffer` → EGLImage → GLES (skladanie s OSD, vzor `sklenik/kreslenie`) |
| zvuk | **WASAPI** zdieľaný režim, udalosťou riadený; `IAudioClock` → `MeranieZvuku` pre hodiny | **AAudio** (API 26+, `libaaudio.so` za behu); `AAudioStream_getTimestamp` → hodiny |
| balenie | prenosný `orchidea.exe` (podsystém GUI, ikona); **MSIX nie** (vyžaduje dôveryhodný podpis) | **vlastný nástroj APK**: binárny AndroidManifest (AXML), minimálny `resources.arsc` (meno, ikona, banner Android TV), zip (`korene::zip`), zarovnanie, **podpis APK v2** (ECDSA P-256 – treba doplniť **podpisovanie** RFC 6979, dnes je v `kryptografia` len overenie **[F]**); `apksigner` len ako rozhodca v CI |
| podpis a inštalácia mimo obchodu | bez certifikátu: SmartScreen „Viac informácií → Spustiť aj tak“; bezplatná možnosť: program podpisovania pre otvorený kód **[H]** | „Inštalovať neznáme aplikácie“; Android TV z USB alebo cez `adb` |
| nastavenia a prihlásenia | `%APPDATA%\ORCHIDEA\aplikacia\` (ako Pohľad), tokeny zašifrované **DPAPI** (`CryptProtectData`, systém) | vnútorný priečinok aplikácie (`internalDataPath`, súkromný pre aplikáciu) |
| aktualizácie | balík z vydania GitHub + `popis.txt` (BLAKE3) + **podpis ECDSA (H328)**, výmena .exe ako zberač (R264) | stiahnutie + overenie podpisu, inštalácia cez `PackageInstaller` (JNI, oprávnenie `REQUEST_INSTALL_PACKAGES`); v 1. verzii ručne |

**Mimo prvej verzie [H]:** 4K HDR (HDR10 v swap chaine), priechod zvuku do AV prijímača, telefón na výšku
(obrazovky `tv` sú na šírku 1920 × 1080 – v 1. verzii aplikácia len na šírku), PiP.

**Voliteľná cesta Windows (neskôr):** **D3D12 Video Decode** – bezstavové dekódovanie na GPU s vlastným rozborom
(`h264`, `hevc` – ako pri RPi 4/5). Výhoda: HEVC aj bez rozšírenia zo Store. Licenčne treba rozhodnutie vlastníka
(obdoba R214) **[H]**.

## 3. Šetrnosť k serveru S3 – ten istý kód ako krabička

Nový spoločný balík **`kinovna`** (klient servera S3 – relácia, strážca, uložená knižnica, plagáty) a **`iptv-relacia`**
(meno pracovné). KLÍČ aj aplikácia ho používajú rovnako; krabička tak nestratí nič zo svojich skúšok.

- **Spoločný strážca požiadaviek** (`s3_strazca` → `kinovna::strazca`): stropy `/items` podľa účelu
  (pozadie / človek / prvé načítanie / denný strop), **odstup po 429/503 pre všetky `/items`** (dvojnásobok, rešpekt
  k `Retry-After`), nad strop sa nič nepošle (`Odlozene`) **[F – dnešné správanie krabičky]**.
- **Uložená knižnica na disku** (`s3_kniznica`): celý zoznam **raz**, potom **1 strana noviniek denne**, úplná
  kontrola najviac raz za čas a len v noci (aplikácia: len keď beží a je nečinná – noc nemusí prísť).
- **Hľadanie, mriežka, filtre, Moje zoznamy, Náhodný výber – z pamäte**, bez siete.
- **Žiadne detaily vopred, žiadne sťahovanie na pozadí** okrem kroku knižnice vyššie; **plagáty raz** – disková
  pamäť (zmenšený náhľad servera), potom z pamäte.
- **Denný súhrn požiadaviek** (`S3_POZIADAVKY`, `S3_POZIADAVKY_DEN`) v **denníku aplikácie** (len počty).
- Úložisko je jediné miesto, ktoré sa líši: rozhranie `Uloziste` (sloty) – na krabičke karta FAT s dvoma slotmi
  a CRC (R429), v aplikácii súbor + atomické premenovanie.
- Profil schopností hlási **len to, čo systém na tom zariadení naozaj dekóduje** (zistené za behu – `MFTEnumEx` /
  `MediaCodecList` cez NDK), rovnaká zásada ako R430.

## 4. Licencie, súkromie, pravidlá

- **H.264, HEVC, AAC len cez systém/hardvér** (Media Foundation, MediaCodec) – licenciu kryje systém alebo výrobca
  **[H – právne neoverené]**. Vlastné softvérové dekodéry HEVC/H.264 (výnimka R214) a vlastný AAC **sa do
  aplikácie nezostavujú**, kým vlastník nerozhodne inak.
- **HEVC vo Windows**: dekodér MF je súčasť „HEVC Video Extensions“ – na mnohých PC predinštalovaný výrobcom,
  inak v Store (platený) **[H]**. Bez neho profil HEVC nehlási → film HEVC sa ukáže ako neprehrateľný s vysvetlením.
- Vlastné dekodéry s voľnými formátmi (FLAC, Opus, MP3, MP2, PCM) a AC-3 (patenty vypršali **[H]**) môžu ostať;
  E-AC-3 **[H]** posúdiť. V rozhraní sa nepoužíva meno Dolby.
- **Kódex pôvodného kódu (CONTRIBUTING, trieda B):** rozhrania OS (Win32, COM, NDK) sú dovolené; žiadne cudzie
  knižnice ani glue kód NDK; cudzie nástroje (`apksigner`, emulátor) len ako rozhodca v CI.
- **Kinovňa: minimum požiadaviek** – časť 3; **IPTV: žiadne mená poskytovateľov** nikde (kód, dokumenty, denník).
- **Súkromie:** aplikácia **nič neodosiela** okrem požiadaviek na server S3 a zdroj IPTV, ktoré zadal používateľ;
  adresy, tokeny a heslá nikdy v denníku (`Debug` ich skrýva už dnes **[F]**); žiadna telemetria. Hlásenia zberaču
  len s kľúčom domácnosti a so súhlasom.
- **X96: APK sa do Androidu X96 neinštaluje** – do vnútornej pamäte X96 sa nezapisuje nič okrem poradia zavádzania.

## 5. Jeden kód pre krabičku, Windows aj Android – vrstva platformy

**Áno, rozumne sa dá** **[H]**. Už dnes sú neutrálne protokoly, kontajnery, jadro prehrávania aj obrazovky
**[F]**; chýba len spoločný hostiteľ a tenké vrstvy platformy:

```text
            obrazovky tv (Domov, Kinovňa, IPTV, OSD)  ── kreslia do Platno 1920×1080
                              ▲ Akcia / Udalost
     hostiteľ (NOVÝ, spoločný): slučka udalostí, relácie kinovna + iptv-relacia, plagáty, sused v LAN
                              │ rozhrania (traity)
  ┌───────────────┬───────────┴───────────┬──────────────────┬──────────────┐
  Okno+Vstup      DekoderVidea             VystupObrazu       VystupZvuku    Uloziste
  KMS+CEC/IR      V4L2 | softvér (R214)    KMS dmabuf         ALSA           karta FAT
  Win32           Media Foundation         D3D11 swap chain   WASAPI         %APPDATA% + DPAPI
  NativeActivity  MediaCodec (NDK)         EGL/GLES           AAudio         internalDataPath
                              ▼
          motor: media::Prehravanie + hodiny + lyra_prud (prúdy, HLS, titulky)
```

- Krabička: prehrávač ostáva samostatný proces (chladný systém, KMS); aplikácia: vlákno – riadky `S3_PRIEBEH`,
  `S3_ZMENA`, `S3_DALSI` idú kanálom namiesto štandardného vstupu (ten istý protokol).
- Postup presunu: najprv čisté časti (strážca, knižnica, súhrn – už dnes „bez siete, karty a hodín“ **[F]**),
  potom relácia a plagáty; po každom kroku musia prejsť skúšky KLÍČA.

## 6. Domáca sieť: knižnica a plagáty od suseda (spoločné s 3. fázou krabičiek)

- **Poradie je pevné:** knižnica, novinky, plagát a detail (ak ho sused má čerstvý) → **najprv susedia v LAN**
  s rovnakým účtom a zberač, **krátke čakanie (~2 s)**, **až potom server S3**. Kto stiahne zo servera, rozdá
  ostatným. Plán prehrávania, priebeh a tokeny **vždy len so serverom** – tokeny sa nikdy nezdieľajú.
- **Objavenie:** rozšírenie overeného hľadania zberača (`ff02::1`, `HLADAM`/`SOM`, **[F]** funguje na krabičkách aj
  vo Windows) o druh „sused“; DNS-SD `_orchidea._tcp` vlastným kódom ako doplnok neskôr (mDNS dnes vie len otázku
  A **[F]**).
- **Len rovnaký účet:** kľúč knižnice = osolený odtlačok servera + účtu (`korene::kniznica_s3::osolene` **[F]**),
  rámce **AEAD kľúčom domácnosti** (`korene::zber` **[F]**) – cudzí bez kľúča nič neprečíta ani nepošle.
  Aplikácia dostane kľúč domácnosti jednorazovo kódom QR zo zberača alebo z krabičky (bez kľúča funguje sama).
- **Prenos po častiach** v tvare 2. fázy zberača (`kniznica_s3`: `od=`, `dalej=`, `celkom=`, časť 1 MiB);
  **plagáty podľa id s odtlačkom BLAKE3**; čerstvosť rozhoduje príjemca.
- **Chladne:** sused odpovedá len na žiadosť, nič nevysiela naprázdno. **Bez siete a bez zberača funguje každý sám.**
- Android: príjem multicastu vyžaduje `MulticastLock` (JNI) **[H]**; odpovede preto unicastom.

## 7. Plán po krokoch a odhad

Kalibrácia: 1 väčšia úloha pomocníka (~50–60 min práce so skúškami) ≈ **1–2 % týždňa** pri sviatočnom bonuse 2×;
**po 3. 1. 2027 dvojnásobok (2–4 %)**. Všetky čísla sú **[H]**, neistota ±50 %; koordinácia a zlúčenia vo vlákne A
pridajú ~15 %.

| # | Krok | Hodiny pomocníkov | % týždňa do 3. 1. | % po 3. 1. | Riziká |
|---|---|---|---|---|---|
| **S1** | balík `kinovna`: strážca, uložená knižnica, denný súhrn, pamäť; rozhranie `Uloziste`; KLÍČ prepojený | 2 | 2–4 | 4–8 | regresia krabičky (stráži 174 skúšok S3) |
| **S2** | relácia S3 (párovanie, domov, knižnica, detail, prehrať, priebeh, tematické, náhodný, krajiny) do `kinovna` | 5 | 5–10 | 10–20 | najväčší presun, previazanosť s `nastavenia_krabicky`, `posledna_sanca` |
| **S3** | jadro služby plagátov (priorita viditeľných, RAM + disk) do spoločného balíka | 3 | 3–6 | 6–12 | vlákna a karta v `plagaty.rs` |
| **S4** | relácia IPTV (`iptv.rs`) do `iptv-relacia` | 3 | 3–6 | 6–12 | väzby na S3 a plagáty |
| **W1** | okno Windows, vstup (klávesy, myš), Domov (Kinovňa, IPTV, Nastavenia), úložisko DPAPI, denník | 3 | 3–6 | 6–12 | mierka DPI, celá obrazovka |
| **W2** | spoločný hostiteľ + Kinovňa vo Windows → **cieľ M1a: spárovať, knižnica s plagátmi** | 2 | 2–4 | 4–8 | – |
| **W3** | video: Media Foundation (H.264, HEVC s rozšírením), D3D11 swap chain, Video Processor + OSD | 6 | 6–12 | 12–24 | COM ručne, ovládače GPU, HEVC bez rozšírenia |
| **W4** | zvuk WASAPI, hodiny, synchronizácia, OSD, titulky, priebeh, ďalší diel → **cieľ M1: film hrá** | 4 | 4–8 | 8–16 | plynulosť 23,976 Hz na 60 Hz monitore |
| **W5** | IPTV vo Windows: živá TV, VOD, seriály, program, prepínanie staníc → **cieľ M2** | 3 | 3–6 | 6–12 | MPEG-2 v niektorých staniciach (MFT **[H]**) |
| **W6** | balenie .exe (ikona, GUI), aktualizácie s podpisom, CI job (samotest okna, skúšobný server S3 a IPTV), návod | 3 | 3–6 | 6–12 | SmartScreen, kľúč podpisu |
| **A1** | NativeActivity bez glue, vstup (D-pad, dotyk, Späť), kreslenie UI, úložisko | 4 | 4–8 | 8–16 | rôzne verzie Androidu TV |
| **A2** | vlastný nástroj APK (AXML, arsc, zip, zarovnanie, podpis v2 + podpisovanie ECDSA) + CI (apksigner rozhodca, emulátor) | 5 | 5–10 | 10–20 | binárne formáty bez dokumentácie v jednom mieste |
| **A3** | video MediaCodec + AImageReader + EGL/GLES skladanie s OSD | 6 | 6–12 | 12–24 | rozdiely výrobcov kodekov, API 26+ |
| **A4** | zvuk AAudio + hodiny | 2 | 2–4 | 4–8 | oneskorenie výstupu HDMI |
| **A5** | doladenie TV a telefónu (na šírku), MulticastLock, aktualizácie cez PackageInstaller (JNI) → **cieľ M3** | 3 | 3–6 | 6–12 | JNI je jediná „Java“ časť |
| **L1** | protokol suseda v `korene`: hľadanie, AEAD, osolený kľúč, časti, plagáty podľa id + BLAKE3, detail | 4 | 4–8 | 8–16 | IPv6 miestnej linky na Wi-Fi |
| **L2** | poradie LAN → server v knižnici, novinkách, plagátoch, detaile (spoločné pre krabičky aj aplikáciu) | 3 | 3–6 | 6–12 | čakanie nesmie spomaliť UI |
| **L3** | odpovedanie susedom v KLÍČI a v aplikácii, kľúč domácnosti do aplikácie kódom QR | 3 | 3–6 | 6–12 | súkromie, chlad krabičky |

**Súčty [H]:**

| Časť | Hodiny | % do 3. 1. | % po 3. 1. |
|---|---|---|---|
| spoločný presun S1–S4 | 13 | 13–26 | 26–52 |
| **cieľ M1 – Windows prehrá film z Kinovne** (S1–S3 + W1–W4) | 25 | 25–50 | 50–100 |
| Windows celé (S1–S4 + W1–W6) | 34 | 34–68 | 68–136 |
| Android (A1–A5) | 20 | 20–40 | 40–80 |
| domáca sieť (L1–L3), zároveň 3. fáza krabičiek | 10 | 10–20 | 20–40 |
| **všetko** | **64** (+15 % koordinácia ≈ 74) | **~74–148** | **~148–296** |

Prakticky: M1 sa dá stihnúť do 3. 1. len ak vlákno A nerobí nič iné; reálne rozložiť na **4–6 týždňov** popri
krabičkách. Úspora: L1–L3 sú zároveň plánovaná 3. fáza krabičiek, S1–S4 zjednodušia KLÍČ.

## 8. Otázky pre vlastníka (v súhrne)

1. Kľúč podpisu aktualizácií a APK: na tvojom PC (ako kľúče kanála) alebo ako tajomstvo v GitHub? (Odporúčanie: PC.)
2. HEVC vo Windows bez rozšírenia: stačí hlásiť „neprehrateľné“, alebo neskôr cesta D3D12 Video (rozhodnutie ako R214)?
3. Android: stačí v 1. verzii len na šírku (TV aj telefón)?
4. Kľúč plagátov TMDB do aplikácie: zo zberača / od suseda v LAN, alebo zadať v Nastaveniach?
