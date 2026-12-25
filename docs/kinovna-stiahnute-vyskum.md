# Kinovňa (S3) – sťahovanie filmov na pozeranie bez internetu (H431, výskum a plán)

**Zadanie vlastníka (25. 12. 2026, 4:26):** „stiahnem niečo z Kinovne – treba zistiť, či sa dá – na offline
pozeranie, s tým, že tam, kde budem, nebude internet.“
**Doplnenie vlastníka (4:30):** z Kinovne sa sťahovať dá – v oficiálnom grafickom rozhraní je voľba stiahnutia
**pri samotnom streame (verzii)**, každý zvlášť.

**Stav:** výskum a plán, **nič sa neprogramuje**. Označenie: **[F]** = fakt (kód v repozitári, skúšobný server,
zmerané údaje v dokumentoch), **[F-V]** = fakt od vlastníka (to, čo vidí v oficiálnom rozhraní), **[H]** = hypotéza
(treba overiť na skutočnom serveri alebo krabičke). Meno oficiálnej aplikácie servera sa nikde nepíše – stačí
Kinovňa / S3.

## Krátka odpoveď

- **Server sťahovanie pozná [F-V] a klient má adresu [F]:** plán prehrávania (`POST /playback/plan`) vracia pole
  `download_url` – podpísanú adresu **pôvodného súboru**, ktorá sa číta po rozsahoch (HTTP `Range`). LÝRA ju už
  používa (H223 – vložené titulky číta priamo zo súboru aj pri HLS). Plán sa pýta pre konkrétnu verziu
  (`media_file_id`), takže **adresa je na verziu** – presne ako voľba „stiahnuť“ pri každom streame v oficiálnom
  rozhraní [H – že je to tá istá adresa, overí sonda K0].
- **Oprávnenie účtu:** v kóde klienta nie je pole typu „sťahovanie povolené“; verejnú dokumentáciu tohto servera sa
  vyhľadávaním nájsť nepodarilo (rozhranie sa nezhoduje s Jellyfin, Plex ani Emby). Keďže oficiálne rozhranie voľbu
  vlastníkovi ukazuje [F-V], účet ju má; ako ju server oznamuje (pole, alebo len prítomnosť `download_url`), zistí
  **sonda K0**.
- **Najväčšia prekážka [F]:** dátový 2. oddiel karty/kľúča so systémom je dnes **FAT32 → najviac 4 GiB − 1 B na
  súbor**. Film 1080p z webu (4–10 GB) a 4K (15–80 GB) sa doň ako jeden súbor nezmestí. Riešenia (kap. 3.3):
  **iný súborový systém 2. oddielu** (exFAT, ext4 alebo NTFS – Zapisovač ich vie naformátovať vlastným kódom [F]),
  **kúsky** (súbor po častiach, LÝRA ich číta ako jeden) alebo **samostatný USB disk**.
- **Menšiu (prekódovanú) verziu server nedá [F]:** server obraz nikdy neprekóduje (`unsupported` = „server video
  neprekóduje“); mení len kontajner (remux) alebo zvuk. Výber kvality = výber z **verzií**, ktoré server má (napr.
  4K HDR a 1080p), každá s presnou veľkosťou (`versions[].size`).

## 1. Čo vie server S3 (z klienta `lyra/s3/`, `sklenik/klic/src/s3.rs`)

| Otázka | Stav | Podrobnosť |
|---|---|---|
| stiahnutie pri verzii | **[F-V]** | oficiálne rozhranie: voľba stiahnutia pri každom streame (verzii) zvlášť |
| adresa pôvodného súboru | **[F]** | `Plan::url_stiahnutia` = `download_url` (`lyra/s3/src/typy.rs`); skúšobný server ju dáva ako `/api/v1/stream/x?dl=1&sig=…`; KLÍČ ju posiela prehrávaču ako `S3_SUBOR` (H223, `prehravac_s3.rs`, `s3.rs::adresa_suboru`) – zatiaľ len pri HLS a len na titulky |
| plán pre konkrétnu verziu | **[F]** | `PlanZiadost::subor` = `media_file_id`; bez neho preferovaná verzia (`preferred_version_id`) |
| priamy prúd s rozsahmi | **[F]** | metóda `direct` = súbor bez zmeny, HTTP s rozsahmi (206); `Klient::otvor(url, GET/HEAD, rozsah)`; `Accept-Ranges` sa zapisuje do denníka (H381) |
| prekódovaná menšia verzia | **[F] nie** | `MetodaPrehravania`: `direct`, `remux` (HLS fMP4), `audio_transcode`, `unsupported` – obraz server nikdy neprekóduje; rozhranie „prekódovať na stiahnutie“ klient nepozná |
| verzie (streamy) a ich opis | **[F]** | `GET /items/{id}` → `versions[]`: `id`, `label` („4K HDR“), `container`, `duration_ms`, `size` (bajty), `bitrate`, `badges`, `hdr_formats`, `resolution_class`, `status` (`ok`/`missing`/`unreachable`), `audio_languages`, `subtitle_languages`, `streams[]` (kodek, profil, rozlíšenie, bitová hĺbka, HDR, profil DV, kanály, rozloženie kanálov, jazyk, názov, predvolená, vynútená, SDH, komentár, priestorový zvuk), `external_tracks[]` (externé titulky alebo zvuk). Z toho vzniká riadok typu „18,4 GB · MKV · DD+ 5.1“ |
| oprávnenie v účte | **[H]** | `GET /me` (`Pouzivatel`) klient rozoberá len `id`, `display_name`, `language`, `role`, `owner_id`, `disabled`, `access_until`; ostatné polia ignoruje, takže prípadné pole oprávnenia dnes nevidíme |
| výber stôp pri stiahnutí | **[H]** | v klientovi nič také nie je; pôvodný súbor má **všetky** vložené stopy. Či oficiálne rozhranie ponúka stiahnuť len vybrané stopy (server by musel súbor skladať), overí K0 a vlastník v rozhraní |
| platnosť podpísanej adresy | **[F]/[H]** | podpísané adresy majú `exp` a `sig` (skúšobný server); skutočnú dĺžku platnosti nevieme [H] – dlhé sťahovanie (hodiny) bude potrebovať **nový plán** = novú adresu (ako `S3_NOVA_ADRESA` pri HLS) |
| obmedzenie rýchlosti, súbežnosti | **[H]** | klient pozná 429/503 s `Retry-After` a odklad (pravidlo tokenov č. 3); limit sťahovania sa nikde neuvádza |
| externé titulky | **[F]** | `external_tracks[]` (druh `subtitle`), adresa cez plán (`subtitles[].url`) a `Klient::adresa_titulkov` |
| plagáty a metaúdaje | **[F]** | `adresa_obrazka(odkaz, šírka)`, šírky z `GET /setup` (`image_widths`), originál bez `w`; detail (`polozka_s_tvarom` vráti aj surový JSON) – názov, rok, popis, žánre, herci, dĺžka, veková hranica |
| poloha pozerania | **[F]** | `PUT /playback/progress` (štart, každých 10 s, pauza, posun, stop); polohu pozretú bez siete by sa dalo poslať po návrate do siete [H – či server prijme hlásenie bez živého plánu] |

**Pravidlo (návrh, záväzné):** tlačidlo „Stiahnuť“ sa ukáže **len pri verzii, pre ktorú server v pláne dá
`download_url`** (a ak K0 nájde pole oprávnenia, keď je povolené). Adresa priameho prúdu (`url` pri `direct`) sa na
sťahovanie **nikdy nepoužije**, aj keď by technicky fungovala – to by obchádzalo rozhodnutie servera.

## 2. Čo už v systéme je

| Časť | Stav | Kde |
|---|---|---|
| **verzie v detaile filmu** | **[F]** | `tv/src/s3/detail.rs`: panely verzií (rozlíšenie, dĺžka, veľkosť, kontajner, zvuk, titulky), vpravo tlačidlá **Prehrať** a **Stopy**; okno **Verzia** („Automaticky“ + verzie) a okno **Stopy** (zvuk, titulky) |
| zdroj **Stiahnuté** na Domove | **[F] vždy sivý** | `tv/src/udalosti.rs` – `DruhZdroja::VSETKY = [UsbKluc, Karta, Stiahnute]`; KLÍČ v `tv_obrazovka.rs::udaje()` posiela `zdroje: [(UsbKluc, usb), (Karta, false), (DomacaSiet, true)]` – **Stiahnuté v zozname vôbec nie je**, preto ho Domov kreslí tlmene a nedá sa otvoriť (Karta tiež – vždy `false`) |
| prečo vznikol | **[F]** | ikona a zdroj sú z konceptov Domova 28. 11. 2026 (commit `bfcfc408`, C4 `a878e1b5`) – návrh rozhrania; funkcia za ním nikdy nebola, umiestnenie na disku nebolo určené |
| prehrávanie súboru z USB | **[F] základ** | `filmy_na_usb()` – kľúč sa pripojí **len na čítanie** (FAT, exFAT, NTFS, ext4 s `noload`, H327), hľadá filmy v koreni a v `Filmy/`, **prehrá prvý** (`prehraj_film(&f[0])`); výber súborov rieši LÝRA – Moje médiá (H424, Fable, na GitHube ešte nie je) |
| externé titulky pri súbore | **[F] chýba** | miestny prehrávač (`prehravac.rs`) titulky vedľa súboru nehľadá; pri S3 ich dodáva hostiteľ |
| pamäť polohy pri súbore | **[F] chýba** | pri S3 ju drží server; pri súboroch len hlásenie službe sledovania (H17, `pozrete.rs`) – miestna poloha „pokračovať“ nie je |
| čítanie po rozsahoch | **[F]** | `lyra/prud` (`ZdrojRozsahu`, `rozsah.rs`, `titulky_suboru.rs`) – vlastná vrstva, na ktorú sa dá postaviť aj čítanie z kúskov |
| sťahovanie v pokoji s teplom | **[F] vzor** | H225 `pokoj_pre_originaly`: film nehrá, ≥ 2 min bez klávesu, teplota pod `cieľ + 10 °C` (X96 v Domove 61–70 °C 11. 12., cieľ 55 °C) |
| šetrenie USB a siete | **[F] vzor** | `chlad.rs` (R159): USB úložisko spí medzi zápismi, gigabit len pri veľkom prenose |
| dátový oddiel | **[F]** | `sklenik/korene/src/oddiel.rs`, `nastavenia_oddiel.rs` (H76): 2. oddiel **FAT32** (menovka `ORCHIDEA`, na serveri zberača `MERANIA`), `ORCHIDEA/PAMAT/…`, `ORCHIDEA/NASTAVENIA/…`; `OddielKarty::otvor_na_datovom`; zápis atomicky (dočasný súbor, `fsync`, premenovanie) |
| súborové systémy v jadre | **[F]** | `CONFIG_EXFAT_FS=y`, `CONFIG_NTFS3_FS=y`, `CONFIG_VFAT_FS=y` v `sklenik/jadro.config`, `jadro-odroid.config`, `jadro-allwinner.config`; ext4 je v predvolenom nastavení výrobcu (USB ho už pripája) [H – overiť pri každom jadre] |
| formátovanie vlastným kódom | **[F]** | Zapisovač `sklenik/sadic/src/formatuj.rs`: NTFS, FAT32, exFAT, ext4/3/2, F2FS, HFS+, UDF, XFS (moduly `ntfs.rs`, `exfat.rs`, `ext.rs`, `f2fs.rs` …) |
| rýchlosti X96 | **[F]/[H]** | karta v slote X96 ide opatrne (H407 – od 25 MHz, teoreticky ~12 MB/s); Wi-Fi rtw88 cez SDIO ~20–90 Mbit/s (`docs/wifi-x96-vyskum.md`) |

## 3. Návrh

### 3.1 Tlačidlo pri verzii (ako v oficiálnom rozhraní)

- V **paneli každej verzie** v detaile filmu a dielu pribudne k tlačidlám **Prehrať · Stopy** tretie:
  **„Stiahnuť“** s veľkosťou, napr. `Stiahnuť · 18,4 GB`. Zobrazí sa len pri verzii, ktorá má `download_url`.
- Tlačidlo **„Stiahnuť na pozeranie bez internetu“** aj v okne **Verzia** (pri každom riadku verzie) – pre ovládač je
  to kratšia cesta; pri seriáli **„Stiahnuť sériu“** (diel po dieli, tá istá trieda kvality).
- Po stlačení okno **pred stiahnutím**:

```
Stiahnuť na pozeranie bez internetu
  Verzia:    1080p · 18,4 GB · MKV · DD+ 5.1          ← z versions[]
  Zvuk:      slovenčina DD+ 5.1 (predvolený) ▸         ← z okna Stopy – čo sa pustí bez siete
  Titulky:   čeština (vynútené) ▸                      ← externé titulky sa stiahnu vedľa filmu
  Kam:       Karta – dátový oddiel · voľné 41,2 GB
  Ostane:    22,8 GB (rezerva 2 GB je dodržaná)
  Čas:       asi 1 h 40 min (podľa poslednej rýchlosti siete)
        [ Stiahnuť ]   [ Zrušiť ]
```

- **Zvuk a titulky:** pôvodný súbor obsahuje všetky vložené stopy [F]; voľba v okne určí, čo sa pustí bez siete
  (zapíše sa do `udaje.json`) a ktoré **externé** titulky (`external_tracks`) sa stiahnu. Ak server dovolí stiahnuť
  len vybrané stopy (menší súbor) [H – K0], ponúkne sa „Len vybraný zvuk a titulky (menší súbor)“.
- **Len verzie, ktoré krabička prehrá sama [F – dôležité]:** bez servera nie je remux ani prekódovanie zvuku. Pri
  otvorení okna sa vypýta plán pre danú verziu (`media_file_id`) s profilom krabičky: `direct` = v poriadku;
  `audio_transcode` = upozornenie „zvuk XY krabička bez servera neprehrá – vyber inú zvukovú stopu“ (podľa
  `audio_options[].playable`); `unsupported` = tlačidlo sa neukáže (s vysvetlením). Pri `remux` (len kontajner) [H]
  overiť, či miestny prehrávač kontajner pôvodného súboru zvládne (MKV a MP4 áno).

### 3.2 Prehľad miesta (pred sťahovaním)

- Voľné miesto: `statvfs` cieľa. **Rezerva** na dátovom oddiele systému: `max(2 GiB, 5 %)` – sú tam nastavenia a
  pamäť plagátov, ktoré nesmú zlyhať pre plný disk. Na samostatnom disku 1 % (najmenej 256 MiB).
- Nezmestí sa → tlačidlo Stiahnuť neaktívne a vysvetlenie (koľko chýba, ktoré stiahnuté sa dá zmazať a koľko uvoľní).
- **Do vnútornej pamäte X96 nikdy [F – zásada].** Na 1. oddiel karty nikdy. Len `ORCHIDEA/STIAHNUTE/` na dátovom
  oddiele alebo na USB disku, ktorý vlastník výslovne zvolí.

### 3.3 Veľké súbory – súborový systém 2. oddielu

FAT32 dovolí najviac 4 GiB − 1 B na súbor [F – norma FAT, fatgen103]. Vlastník navrhol (4:30) dať na väčší
2. oddiel **NTFS alebo ext4**, lebo kartu z krabičky aj tak vyberať nebude. Porovnanie:

| Možnosť | Veľké súbory | Výpadok prúdu | Čítanie v PC (Windows) | Vlastný kód | Čo by sa menilo |
|---|---|---|---|---|---|
| **FAT32 + kúsky** (dnes) | kúsky po 2 GiB, LÝRA ich číta ako jeden súbor | bez denníka; chráni `.cast` + premenovanie | áno (film zložiť `copy /b`) | čítač kúskov v `lyra/prud` (nové) | nič na karte |
| **exFAT** | áno (16 EiB) | bez denníka (len záložná bitmapa) | áno, priamo | Zapisovač `exfat.rs` [F], jadro [F] | Zapisovač, server zberača (R271 robí FAT32 sám), KORENE (`kontrola_fat`, zápis pamäte z Windows `domov_karta.rs` – dnes FAT32) |
| **ext4** | áno | **denník – najodolnejší** | nie (Windows ho bez doplnku nevidí) | Zapisovač `ext.rs` [F]; jadro [H – overiť zapnutie vo všetkých troch] | to isté ako exFAT + **Zapisovač už nezapíše nastavenia na 2. oddiel z PC** (len cez domácu sieť, kód z TV) |
| **NTFS** | áno | denník (`ntfs3` ho pri pripojení neprehráva – nečisté odpojenie vie skončiť „len na čítanie“) [H] | áno | Zapisovač `ntfs.rs` [F], jadro `ntfs3` [F] | to isté ako exFAT; zložitejší a menej odskúšaný zápis v Linuxe |

**Odporúčanie [H – rozhodne vlastník s vláknom A]:**

1. **Hneď (bez zmeny karty):** FAT32 + **kúsky** – funguje na každej dnešnej karte, nič sa neformátuje.
2. **Pre nové karty:** 2. oddiel **ext4**, ak kartu naozaj nikto nevyberá (denník = najmenej poškodení pri výpadku
   prúdu, čo je pri TV krabičke bežné); inak **exFAT** (zostane čitateľný vo Windows). Obe znamenajú samostatnú
   úlohu: Zapisovač, server zberača, KORENE a zálohu/obnovu 2. oddielu pri prepísaní karty (H263 „Zachovať
   nastavenia“). Bežiace karty sa nemenia – nová len pri novom zápise karty.
3. NTFS neodporúčam ako systém krabičky: výhoda je len Windows, ktorú má aj exFAT, a zápis v Linuxe je
   najkrehkejší.

### 3.4 Uloženie

```
ORCHIDEA/STIAHNUTE/
  Pelisky_1999/                 ← bezpečné meno priečinka
    .nazov                      ← pekné meno v UTF-8: „Pelíšky (1999)“
    film.mkv                    ← jeden súbor (exFAT, ext4, NTFS, alebo FAT32 pod 4 GiB)
    film.mkv.001 … .00N         ← kúsky (FAT32 nad 4 GiB), každý 2 GiB, posledný menší
    titulky/sk.srt, cs_vynutene.srt
    plagat.jpg, pozadie.jpg
    udaje.json                  ← metaúdaje na pozeranie bez siete
    stav.txt                    ← priebeh sťahovania a poloha pozerania (2 sloty s CRC – spôsob R429)
  Priatelia/
    .nazov                      ← „Priatelia“
    S01E03_Ten_s_palcom/ …
```

- **Bezpečné meno (vlastník chce bez diakritiky, s podčiarkovníkmi):** prepis znakov SK/CZ (á→a, č→c, ľ→l, ô→o,
  ř→r, ů→u …), ostatné neznáme znaky a zakázané znaky FAT (`" * / : < > ? \ |`) → `_`, viac `_` za sebou → jeden,
  bez bodky a medzery na konci, najviac 64 znakov, rok na konci; zhoda mien → `_2`, `_3`. Obrazovka vždy ukazuje meno
  z `.nazov` (s diakritikou).
- `udaje.json`: názov, rok, popis, žánre, dĺžka, veková hranica, prví herci, zvukové stopy a titulky (jazyk, kodek,
  vynútené), zvolený zvuk a titulky, verzia (štítok, veľkosť), kúsky a ich odtlačky SHA-256, identifikátor položky a
  verzie na serveri (na neskoršie poslanie polohy). **Žiadne tokeny, podpísané adresy ani adresa servera.**
- **Kúsky:** LÝRA dostane nový zdroj „súbor z kúskov“ – súvislé čítanie a posun cez hranicu kúskov (vlastná vrstva
  nad `ZdrojRozsahu` v `lyra/prud`). Kúsok 2 GiB (nie 4 GiB − 1 B) – jednoduché zarovnanie, menšia strata pri chybe.

### 3.5 Sťahovanie na pozadí (chladne)

- **Vlákno v procese Domova (`klic --tv`)** – len ten má tokeny [F]; vypýta plán (podpísaná adresa) a sťahuje
  vlastným HTTP (`orchidea-siet`), presne ako prehrávač S3.
- **Kedy:** film nehrá, ≥ 2 min bez klávesu, teplota pod prahom strážcu tepla (vzor H225: `cieľ + 10 °C`) –
  s hysteréziou (zastaví pri `cieľ + 12 °C`, pokračuje pod `cieľ + 8 °C`) [H – prahy overiť meraním]. Obraz počas
  sťahovania môže zhasnúť (chlad R158) – sťahuje sa ďalej. Spustenie filmu sťahovanie pozastaví.
- **Jedno sťahovanie naraz**, rad čakajúcich; voliteľný strop rýchlosti (šetrnosť k serveru prevádzkovateľa a
  k Wi-Fi – Wi-Fi X96 hreje, H346) [H]. Pri 429/503 odklad podľa `Retry-After`.
- **Zápis po blokoch 4 MiB**, `fsync` každých 64 MiB – menej zápisov, menej tepla; medzi blokmi úložisko môže
  spať (R159).
- **Pokračovanie po prerušení:** `stav.txt` drží počet hotových bajtov, `ETag`/`Last-Modified` a hotové kúsky.
  Pokračuje sa `Range: bytes=N-` s `If-Range` (RFC 9110 §13.1.5). Odpoveď 200 namiesto 206 = súbor sa na serveri
  zmenil → začať odznova (vlastník dostane správu). Adresa prepadla (403/401/410) → nový plán, nová adresa
  [H – aký kód server vráti].
- **Celistvosť:** dĺžka = `Content-Length` celku = `versions[].size`; ten istý `ETag` počas celého sťahovania;
  SHA-256 každého kúsku sa počíta pri zápise (vlastná `kryptografia::sha2`) a **overí sa čítaním** v pokoji (tie
  isté podmienky tepla); hotový film musí mať čitateľný koniec kontajnera (Matroska `Cues` / MP4 `moov`). Až potom je
  titul „hotový“ (rozpracovaný kúsok má príponu `.cast`, hotový sa premenuje).
- **Denník:** len čísla (bajty, %, rýchlosť, teplota, kód chyby) – **nikdy názov titulu, meno priečinka ani adresa**
  (pravidlá `docs/hlasenia-pouzivatel.md`).

### 3.6 Pozeranie bez siete

- **Domov → Zdroje → Stiahnuté**: zdroj je aktívny, keď je v `ORCHIDEA/STIAHNUTE/` aspoň jeden hotový titul (KLÍČ
  pridá `(DruhZdroja::Stiahnute, true)` do `UdajeDomova::zdroje`). Otvorí mriežku plagátov z `plagat.jpg` s menami
  z `.nazov`; pri rozpracovanom percentá.
- **Aj v LÝRE** (Moje médiá, H424): sekcia „Stiahnuté z Kinovne“ – tá istá zbierka (jeden zoznam, dve cesty).
  **Kinovňa bez siete** (dnes ukáže chybu servera) ponúkne „Bez internetu – stiahnuté tituly“; v detaile filmu,
  ktorý je stiahnutý, bude pri verzii „Stiahnuté – prehrať bez siete“.
- Prehrávanie miestnym prehrávačom: kúsky ako jeden súbor, **externé titulky z `titulky/`** (nové – miestny
  prehrávač ich dnes nemá), zvuk a titulky podľa voľby z okna Stiahnuť, inak podľa poradia jazykov Domova (H83).
- **Miestna pamäť polohy** v `stav.txt` (pokračovať od…). Po návrate do siete sa poloha a „pozreté“ pošlú serveru
  (`PUT /playback/progress`, fronta ako `FrontaNaKarte` v H17) [H – či server hlásenie bez plánu prijme; ak nie,
  len miestne].

### 3.7 Mazanie a platnosť

- **Zmazať titul** (s potvrdením „Zmazať Pelíšky (1999)? Uvoľní sa 18,4 GB“), **zmazať sériu**, **zmazať všetko
  stiahnuté** (dvojité potvrdenie). Maže sa **len vnútri `ORCHIDEA/STIAHNUTE/`** – nikdy mimo neho.
- Rozpracované sťahovanie: „Zrušiť a zmazať“.
- **Platnosť:** klient dnes žiadne také pole nepozná [F]. Ak K0 nájde pole (napr. lehotu stiahnutia) alebo účet má
  `access_until` [F – pole existuje], LÝRA ho dodrží: po uplynutí titul ukáže „platnosť skončila“ a ponúkne zmazanie
  [H – rozsah podľa toho, čo server povie].

### 3.8 Súkromie

- Navyše sa **nič neodosiela** – len požiadavky, ktoré pošle aj prehrávanie (plán, súbor, obrázky, titulky,
  priebeh).
- Na karte/kľúči pri filmoch **žiadne tokeny, podpísané adresy ani adresa servera**; tokeny ostávajú v slotoch S3.
- Názvy titulov sú len na médiu (`.nazov`, `udaje.json`) – nikdy v denníku, zberači ani hláseniach.

## 4. Právna a licenčná stránka (vecne)

- Vlastník má od prevádzkovateľa servera dovolenie používať oficiálnu aplikáciu a tá stiahnutie ponúka [F-V].
  LÝRA sťahuje **len to, čo server sám ponúkne** (`download_url` pri verzii) – žiadne obchádzanie cez adresu
  priameho prúdu ani zachytávanie HLS.
- Stiahnutý súbor je **na súkromné pozeranie vlastníka**; krabička ho nikam neposiela ani nezdieľa (nie je
  v domácej sieti ani na stránke nastavení).
- Bez DRM: klient žiadnu ochranu obsahu nerieši [F], nič sa neobchádza.
- Kód je vlastný (HTTP, rozsahy, SHA-256, kúsky); nič cudzie sa nepridáva.
- Nejde o právne posúdenie – čo z knižnice sa smie stiahnuť, určuje prevádzkovateľ servera.

## 5. Rozsah po krokoch a riziká

### Kroky (odhad)

| Krok | Čo | Kto / úroveň | Odhad |
|---|---|---|---|
| **K0 sonda** | na skutočnom serveri bez sťahovania: mená polí v `GET /me`, `GET /items/{id}` (verzie) a v pláne pre každú verziu (ako H212 – len mená kľúčov, nikdy hodnoty); či `download_url` je pri každej verzii; `HEAD` na `download_url` – stav, `Accept-Ranges`, `Content-Length` vs `size`, `ETag`; zvyšná platnosť adresy (len sekundy); súborový systém 2. oddielu a USB | A, Medium | 1 relácia + 1 skúška vlastníka |
| **K1 jadro (čisté)** | `bezpecny_nazov`, rozloženie priečinka, `stav.txt` (2 sloty CRC), plán miesta s rezervou, čítač kúskov nad `ZdrojRozsahu`, sťahovač s `Range`/`If-Range`; skúšky so skúšobným serverom (206, 200 namiesto 206, zmenený `ETag`, prepadnutá adresa → nový plán, 429) | A/D, Extra | 2 relácie |
| **K2 KLÍČ** | vlákno sťahovania v procese Domova, brány pokoja a tepla, zápis na dátový oddiel (už sa pripája na zápis); USB disk na zápis – nové, len na výslovnú voľbu vlastníka; denník len s číslami | A, Extra | 2 relácie |
| **K3 obrazovky** | tlačidlo Stiahnuť v paneli verzie a v okne Verzia, okno pred stiahnutím (verzia, zvuk, titulky, miesto, čas), rad sťahovania, mazanie (návrh C) | C + A, Extra | 1–2 relácie |
| **K4 pozeranie bez siete** | zdroj Stiahnuté aktívny, mriežka, miestny prehrávač s kúskami a externými titulkami, miestna poloha; LÝRA – Moje médiá (spolu s H424); Kinovňa bez siete | D + A, Extra | 2 relácie |
| **K5 poloha späť na server** | fronta hlásení po návrate do siete | A, Medium | 1 relácia |
| **K6 skúška na krabičke** | jeden film 1080p pod 4 GiB a jeden nad 4 GiB (kúsky), prerušenie (vytiahnuť sieť), teplo počas sťahovania, pozeranie bez siete – jeden televízor | vlastník + A | 1 skúška |
| (samostatne) **2. oddiel ext4/exFAT** | Zapisovač, server zberača, KORENE, záloha a obnova 2. oddielu – len pre nové karty | A, Extra | 2–3 relácie |

Spolu **≈ 9–11 relácií** (bez zmeny súborového systému). Ako prvé dáva zmysel **K0**.

### Riziká

| Riziko | Stav | Čo s tým |
|---|---|---|
| server dá `download_url` inak, než čakáme (iné pole, iná cesta) | [H] | K0; oficiálne rozhranie sťahovanie má [F-V], takže cesta existuje |
| **FAT32: najviac 4 GiB − 1 B na súbor** | [F] 2. oddiel je FAT32 | kúsky po 2 GiB hneď; pre nové karty ext4 alebo exFAT (kap. 3.3) |
| veľkosť 4K (15–80 GB) a čas | [H] bežné veľkosti | presná veľkosť zo `size`; pri 25 Mbit/s je 4 GB ≈ 21 min, 20 GB ≈ 1 h 47 min, 60 GB ≈ 5 h 20 min; pri 90 Mbit/s 6 min, 30 min, 1 h 29 min; odporúčať verziu 1080p a kábel |
| pomalá karta v X96 (opatrný takt, H407) | [F] | veľké filmy radšej na USB disk; karta je záloha |
| opotrebenie karty so systémom | [H] | bloky 4 MiB, málo `fsync`; rezerva miesta |
| teplo (Wi-Fi + zápis) | [F] X96 v Domove 61–70 °C | brány H225, hysteréza, strop rýchlosti, kábel namiesto Wi-Fi |
| prepadnutá podpísaná adresa počas hodín sťahovania | [H] | nový plán a pokračovanie od bajtu N |
| súbor sa na serveri zmení (nová verzia) | [H] | `If-Range` + `ETag`; 200 → odznova |
| výpadok prúdu (FAT/exFAT bez denníka) | [F] | rozpracovaný `.cast`, hotový sa premenuje; `stav.txt` v dvoch slotoch s CRC; po štarte kontrola dĺžky; ext4 by pomohol najviac |
| USB kľúč dnes zámerne len na čítanie | [F] H327 | zápis len na disk, ktorý vlastník zvolí ako cieľ sťahovania; cudzí ext4 sa na zápis nepripája |
| verzia hrá len cez server (prekódovaný zvuk) | [F] `audio_transcode` | ponúknuť len `direct` (príp. iný zvuk); upozorniť pred sťahovaním |
| zaťaženie servera prevádzkovateľa | [H] | jedno sťahovanie naraz, strop rýchlosti, radšej v noci |
| plný dátový oddiel → nastavenia nejdú | [F] dátový oddiel nesie nastavenia | rezerva `max(2 GiB, 5 %)` sa nikdy nepoužije |

## 6. Otázky na vlastníka (v jednom súhrne)

1. **Kam sťahovať:** stačí karta (dátový oddiel – dnes FAT32 → kúsky), alebo máš **USB disk/kľúč** len na stiahnuté
   filmy?
2. **Súborový systém 2. oddielu pre nové karty:** ext4 (najodolnejší, ale Windows ho nevidí a nastavenia na kartu sa
   z PC zapíšu len cez domácu sieť), alebo exFAT (Windows áno, bez denníka)?
3. **Kvalita:** predvoliť **1080p** (menšie, rýchlejšie) a 4K len na požiadanie?
4. **Oficiálne rozhranie:** pri stiahnutí sa dá vybrať aj zvuková stopa/titulky (menší súbor), alebo sa stiahne celý
   stream? (Pomôže K0.)
5. Súhlasíš so **sondou K0** na skutočnom serveri (nič nesťahuje, do denníka len mená polí a čísla)?

# **Úroveň: Medium** (sonda K0); **Extra** pre K1–K4
