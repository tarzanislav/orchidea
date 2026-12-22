# Aplikácia Orchidea pre Windows 10/11 (H368)

Plán vlastníka H341: aplikácia **Orchidea** pre Android TV, Android 8+ a Windows 10/11 64-bit – **server médií
(S3)** a **živá TV (IPTV)** v jednej aplikácii, **ľavé menu ako na TV**, softvérové dekódovanie. **Windows je prvý
krok, Android po ňom.** Tento dokument je návrh architektúry a stav prvej verzie (22. 12. 2026).

## 1. Balíky – čo je spoločné s TV

```text
aplikacia/windows  orchidea-windows   (vrstva 4) okno WinAPI, trezor DPAPI, %APPDATA%\Orchidea – orchidea.exe
aplikacia/jadro    orchidea-aplikacia (vrstva 4) model aplikácie bez systému okien – spoločný pre Windows a Android
        │
        ├─ orchidea-tv      obrazovky TV: ľavé menu, zadanie adresy S3, párovanie, knižnica S3, pridanie zdroja IPTV
        ├─ orchidea-vzhlad  prvky TV, témy, ikony, stupnica písma · orchidea-pismo plátno a písmo
        ├─ lyra-s3          klient servera médií (párovanie, tokeny, knižnica, obrázky, plán prehrávania)
        ├─ lyra-iptv        IPTV: M3U, Xtream Codes, EPG, obľúbené
        ├─ orchidea-siet    HTTP/1.1, TLS 1.3, autority Mozilla · orchidea-media JSON, kontajnery
        └─ orchidea-formaty PNG (samotest), dekódovanie plagátov
```

Všetko pod `aplikacia/jadro` je vlastný kód bez `unsafe` a bez cudzích knižníc. **Obrazovky sú tie isté ako na
TV** (`orchidea_tv::s3`, `orchidea_tv::iptv`, `orchidea_tv::lave_menu`) – aplikácia je ich hostiteľ ako KLÍČ na
krabičke, len jednoduchší: sieť robí vlastný pracovník, nie správca systému. Navyše má jadro len to, čo TV nemá:
Domov aplikácie (dlaždice Server médií, Živá TV, Nastavenia), informačný panel stavu časti a nastavenia aplikácie.

Na Android pôjde to isté jadro; nový bude len hostiteľ `aplikacia/android` (okno NativeActivity, vstup z ovládača
a dotyku, trezor Android Keystore, priečinok aplikácie).

## 2. Okno a vykresľovanie

Podľa Pohľadu (`pohlad/src/okno_win.rs`): vlastné väzby na user32, gdi32, kernel32; trieda okna, slučka
`GetMessageW`, obraz `SetDIBitsToDevice` z plátna 0xRRGGBB (v pamäti presne 32-bitový DIB, bez prevodu).

- **Rozloženie ako na TV:** obrazovky sa kreslia v bodoch **1920 × 1080** v mierke podľa okna (`plocha.rs`):
  výška okna 1080 px = mierka 1, 4K = 2, 1280 × 720 = 2/3. Iný pomer strán = pruhy vo farbe okolia témy.
  Mierka monitora (Per-Monitor V2, `WM_DPICHANGED`) mení len počet obrazových bodov okna.
- **Chladne:** žiadny časovač v nečinnosti. Pracovné vlákna zobudia okno `PostMessageW(WM_HOTOVE)`. Časovač len
  keď ho jadro chce: pokoj menu 300 ms po pohybe (náhľad časti bez OK – ako TV) a minúta počas párovania
  (odpočet platnosti kódu). Kreslí sa len po zmene.
- **Témy:** Noc (tmavá) ako Domov TV. Výzdoba podľa obdobia a svetlé témy – ďalší krok (výber v nastaveniach).
- **Ďalší krok:** kreslenie len zmenených výrezov (TV to vie – `casti_prekreslenia`), plocha širšia ako 16 : 9
  bez pruhov (H130 `sirka_plochy` – treba obnoviť stupnicu obrazoviek pri zmene šírky okna).

## 3. Ovládanie

| vstup | význam |
|---|---|
| šípky, Enter, Esc | ako ovládač TV: pohyb, OK, Späť |
| Backspace | Späť; pri písaní zmaže znak |
| Page Up/Down, Home/End | o stranu, začiatok/koniec |
| písanie z klávesnice | priamo do poľa (adresa, meno, heslo); **Enter pole potvrdí** aj prázdne |
| kláves Ponuka (Apps), Domov prehliadača | Ponuka, Domov |
| myš | kurzor zameria (menu aj obsah), ľavé tlačidlo otvorí, koliesko posúva, bočné tlačidlo = Späť |

Obrazovky na celú obrazovku (zadanie adresy, párovanie, pridanie zdroja) sú zatiaľ **len z klávesnice** – myš na
klávesnici na obrazovke a vloženie textu (Ctrl+V – dlhé heslá Xtream) sú ďalší krok.

## 4. Prehrávanie (kostra – `prehravanie.rs`)

```text
S3 plán prehrávania ─▶ priamy prúd (HTTP Range) / HLS ─▶ lyra-prud ─▶ orchidea-media (MKV, MP4, MPEG-TS)
IPTV adresa prúdu ─▶ MPEG-TS / HLS ──────────────────────┘                 │
        dekodéry v softvéri: h264-dekoder · hevc-dekoder (Main 8-bit) · aac-dekoder
             │ snímky YUV → RGB (VystupObrazu)                │ PCM (VystupZvuku)
             ▼                                                ▼
     okno: GDI, potom Direct3D 11 (prevod farieb na GPU)    WASAPI (zdieľaný režim, vlastné volania COM)
```

Všetky dekodéry sú vlastné a prenosné (skúšajú sa aj v CI Windows). Nové pre Windows: **výstup zvuku WASAPI**
(`lyra-zvuk` je ALSA – Linux) a výstup obrazu s prevodom YUV → RGB. Hodiny prehrávania zo zvuku ako LÝRA (A7).
Zatiaľ titul zo S3 ukáže oznam „prehrávanie pripravujeme“.

**Hypotézy [H]:** softvérový HEVC 1080p na bežnom PC v reálnom čase (treba zmerať – vlákna, SIMD); 4K a HDR
(Main 10) softvérom pravdepodobne nie – vtedy server prekóduje (plán S3 s profilom schopností zariadenia).

## 5. Prihlásenie na server médií (S3)

1. **Adresa servera** – obrazovka TV `ObrazovkaAdresy` (píše sa rovno z klávesnice). Klient ju prijme → uloží sa
   do trezora (`s3-adresa.bin`). Neplatná sa neuloží (zadanie s chybou).
2. **Párovanie kódom** – `ObrazovkaParovania`: `POST /auth/pair/start` (meno zariadenia „Orchidea – Windows“),
   každý interval servera jedna otázka `POST /auth/pair/poll`; vlastník kód potvrdí v telefóne alebo na webe.
   Tokeny ukladá `lyra_s3::Klient` atomicky do trezora (`s3-tokeny.bin`) **skôr, ako ich použije**.
3. **Knižnica** – `KniznicaS3` (Filmy) vedľa ľavého menu, strany a plagáty z pracovníka.
4. **Odhlásenie** – Nastavenia → Server médií: `POST /auth/logout`, tokeny a adresa preč.

**[H]** platforma pri párovaní `windows` – keď ju server odmietne (400, 422), párovanie sa raz zopakuje
s platformou LÝRY `linux`. Overí sa na skúšobnom pripojení vlastníka.

`https://` s overením servera autoritami Mozilla (ako KLÍČ), `http://` pre domácu sieť.

## 6. IPTV

`PridanieZdroja` z TV, **predvolene zameraný Xtream Codes** (server, meno, heslo, názov), aj M3U. Overenie =
načítanie staníc (`lyra_iptv::Klient::stanice`); zlé meno alebo heslo vráti na pole mena. Zdroj (aj s heslom) do
trezora (`iptv-zdroje.bin`, zápis `ZoznamZdrojov`). Prvá verzia: jeden zdroj, panel s počtom staníc.

**Ďalší krok:** mriežka staníc `orchidea_tv::iptv::ZivaTv` (má vlastné ľavé menu IPTV ako na TV – v aplikácii
nahradí menu aplikácie, Späť sa vráti), program EPG, VOD (filmy a seriály Xtream), správa viacerých zdrojov.

## 7. Nastavenia a tajomstvá

`%APPDATA%\Orchidea` (vo Windows je to ten istý priečinok ako `%APPDATA%\ORCHIDEA` Pohľadu – mená súborov sa
nekrížia):

| súbor | obsah | šifrovanie |
|---|---|---|
| `aplikacia.txt` | jazyk, názvy v menu | nie |
| `s3-adresa.bin` | adresa servera médií | DPAPI |
| `s3-tokeny.bin` | tokeny zariadenia S3 | DPAPI |
| `iptv-zdroje.bin` | zdroje IPTV s heslom | DPAPI |

**DPAPI** (`CryptProtectData`, crypt32 – vlastné volanie WinAPI, `aplikacia/windows/src/dpapi.rs`): kľúč patrí účtu
Windows – iný účet súbor neprečíta; vlastná entropia aplikácie, bez okna s otázkou. Zápis atomický
(nový súbor, `fsync`, premenovanie). Adresa, mená, heslá ani tokeny nejdú do záznamu (`Debug` ich nevypíše) ani do
repozitára.

## 8. Aktualizácie (návrh – ako H350)

Podpísané vydanie GitHubu so stálou značkou (napr. `orchidea-windows-stabilne`): `stav-windows.txt` (verzia =
dátum a čas zostavenia, veľkosť a BLAKE3 `orchidea.exe`) a `stav-windows.podpis` (ECDSA P-256 so SHA-256, verejný
kľúč v programe, súkromný len u vlastníka – `sklenik/korene/src/kanal.rs`). Aplikácia sa raz za 24 h opýta
**len požiadavkou GET** (nič neodosiela), novšiu verziu stiahne vedľa a overí podpis aj BLAKE3; **výmenu urobí
človek** (R269 – antivírus nemá rád program, ktorý prepisuje sám seba): ponuka „Nová verzia – reštartovať“
prepne pri ďalšom štarte. Kým vydanie neexistuje, aplikácia nerobí nič.

## 9. Rozdiely voči TV

- vstup z klávesnice a myši (TV: ovládač CEC/IR), písanie rovno do polí;
- okno ľubovoľnej veľkosti a mierky (TV: celá obrazovka 1080p/4K, orezanie televízora);
- žiadny správca systému: sieť, trezor a nastavenia robí aplikácia sama; tajomstvá v DPAPI (TV: dátový oddiel
  karty s právami 0600);
- jedno ľavé menu aplikácie (Domov · Server médií · Živá TV · Nastavenia); na TV má každá aplikácia vlastné menu
  (S3 Filmy, Seriály, Moje zoznamy …) – tie prídu ako podpoložky alebo ako menu časti;
- zatiaľ bez prehrávania, detailu titulu, hľadania a zoznamov S3, bez mriežky staníc IPTV.

## 10. Skúšky a CI

- `cargo test -p orchidea-aplikacia`: menu a časti, zameranie klávesnicou aj myšou, **prihlásenie S3 párovaním proti
  falošnému serveru** (prenos v pamäti), knižnica, nový štart s tokenmi z trezora, odhlásenie, zlá adresa, zdroj
  Xtream (aj zlé heslo), nastavenia, kroky samotestov z CI.
- Kód okna sa dá skontrolovať aj v Linuxe: `cargo rustc -p orchidea-windows --profile check --bin orchidea --
  --cfg kontrola_win` (aj `cargo clippy … -- --cfg kontrola_win`).
- CI `zostavenie.yml`, úloha **orchidea-windows**: zostavenie na `windows-latest`, štyri samotesty okna
  (`orchidea.exe --samotest …` – menu, adresa a párovanie bez servera s adresou v DPAPI, Xtream, nastavenia pri okne
  1280 × 720), artefakt **`orchidea-windows-x64`** (`orchidea.exe`, `NAVOD.txt`) a snímky `orchidea-windows-snimky`.
