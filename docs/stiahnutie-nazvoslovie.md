# Sťahovanie – knižnica a názvoslovie súborov (H480)

**Pre koho:** vlastník a vlákna, ktoré zapájajú sťahovanie (program pre Windows, neskôr krabička).
**Čo:** kam sa uloží stiahnutý film, diel seriálu alebo relácia z archívu TV a ako sa súbor volá. Pravidlá sú
prevzaté z projektu **UNIVERSUM** (knižnica podľa Jellyfin, názvoslovie č. 1 a č. 2) – preberajú sa **pravidlá**,
nie kód (vlastná implementácia v `lyra/stiahnutie/src/kniznica.rs` a `nazvoslovie.rs`).

Schválil vlastník 27. 12. 2026. Všetky príklady sú **vymyslené** tituly.

---

## 1. Priečinky (rovnaké pri oboch názvosloviach)

Pod **priečinkom sťahovania** z Nastavení:

| Čo | Priečinok |
|---|---|
| film | `MOVIES\Názov (rok)\` |
| diel seriálu | `TVSHOWS\Názov (rok)\Season 01\` – vždy dve číslice, **špeciály `Season 00`** |
| relácia z TV archívu, ktorá nie je film ani diel | `TV archív\Názov relácie\` |
| relácia z TV archívu rozpoznaná ako film alebo diel | ako film alebo diel (`MOVIES`, `TVSHOWS`) |

**Názov v priečinku:**

1. **pôvodný názov**, keď je latinkou (s diakritikou aj bez nej): `MOVIES\Lipka & Javor (2020)\`;
2. pôvodný názov nie je latinkou (azbuka, gréčtina, čínština …) → **anglický názov a TMDB ID**:
   `MOVIES\Invented Film (2020) [tmdbid-4242]\` (ako UNIVERSUM `TitleInfo`; Jellyfin titul nájde podľa ID);
3. bez údajov z TMDB alebo Večernice → **meno od poskytovateľa očistené od predpôn a prípon**: „SK | …“,
   „CZ - …“, „[SK] …“, „|EN| …“, „4K …“, „… [4K]“, „… - SK“ (krátke kódy veľkými písmenami a značky kvality;
   „Vymyslený film - Časť 2“ ostane celé). Rok z mena: `Názov (2021)`, `Názov [2021]`, `Názov - 2021`.

Odkiaľ je pôvodný a anglický názov:

- **TMDB** – len s **tokenom TMDB v Nastaveniach**. S TMDB ID od poskytovateľa detail titulu (`/movie/{id}`,
  `/tv/{id}`), inak hľadanie podľa očisteného názvu a roka (`/search/movie`, `/search/tv`). Hľadanie bez roka
  prijme len jednoznačný výsledok (jediný alebo s rovnakým názvom) – radšej meno od poskytovateľa ako cudzí titul.
  **Jedno volanie na titul**, výsledok (aj „nenašlo sa“) sa pamätá v `pamat\tmdb-nazvy.txt` – ďalší diel toho
  istého seriálu už na server nejde. Token sa nikam nezapisuje (ani do pamäte, denníka, chýb).
- **Večernica** – označená relácia nesie druh (film, seriál), sériu a časť, pôvodný názov, rok a TMDB ID; podľa
  nich ide relácia do `MOVIES` alebo `TVSHOWS`.
- **Program EPG** – relácia s epizódou (`S01E05`) je diel seriálu, s kategóriou „film“/„movie“ film.

Údaje titulu (druh, séria, diel, rok, TMDB, pôvodný názov) sa pamätajú v `rozpracovane.txt` a `navrh.txt`
(bez adries a hesiel), takže platia aj po novom spustení.

**Mená priečinkov a súborov sú bezpečné vo Windows:** znaky `< > : " / \ | ? *` a riadiace znaky sa vynechajú,
viac medzier = jedna, bodka a medzera na konci sa odstránia, rezervované mená (CON, PRN, AUX, NUL, COM1–9,
LPT1–9) dostanú `_`, prázdny názov = „Bez názvu“, názov priečinka najviac 100 znakov, meno súboru najviac 200 bajtov.

---

## 2. Meno súboru – názvoslovie č. 2 (bodky, predvolené)

`Nazov.Rok.[Edicia.]Rozlisenie.[Zdroj.]Kodek.Zvuk.Jazyky[-Skupina].mkv`

| Časť | Pravidlo | Príklad |
|---|---|---|
| názov | názov z priečinka bez diakritiky, len písmená a číslice, slová oddelené bodkou s veľkým začiatočným písmenom; `&` → `and`, apostrofy vypustené, ß→ss, æ→ae, œ→oe, ø→o, ł→l, đ→d, þ→th | `Lipka.and.Javor` |
| rok / diel / dátum | film: rok; **diel: `S01E04` bez roka** (séria bez čísla dielu `S01`); relácia z archívu: **dátum vysielania `RRRR.MM.DD`** | `Vecer.S.Brezou.2026.12.24` |
| edícia | len ak je v **pôvodnom mene od servera** (veľkými písmenami, v technickej časti mena): `EXTENDED`, `UNRATED`, `UNCUT`, `REMASTERED`, `THEATRICAL`, `IMAX`, `CRITERION`, `DIRECTORS.CUT`, `PROPER`, `REPACK`, `INTERNAL` | `EXTENDED` |
| rozlíšenie | z obrazu výsledku: `2160p`, `1080p`, `720p`, `576p`, `480p`; orezaný široký obraz podľa šírky (1920×800 = `1080p`) | `1080p` |
| zdroj | **TV archív = `HDTV`**; filmy a seriály z IPTV (VOD) **bez zdroja** | `HDTV` |
| kódek obrazu | `H264`, `HEVC`, `AV1`, `VP9`, `MPEG2` … | `HEVC` |
| zvuk | prvá zvuková stopa výsledku: `AAC2.0`, `DD5.1`, `DDP5.1`, `TrueHD.7.1.Atmos`, `DTS-HD.MA.5.1`, `Opus2.0` – krátke mená s číslom priamo, bodkované mená s bodkou; Atmos podľa mena stopy alebo pôvodného mena | `DDP5.1` |
| jazyky | jazyky zvuku v poradí stôp, **bez komentárov a bez neurčeného jazyka** (`und` – pôvodný zvuk sa vynechá), dvojpísmenové kódy veľkými písmenami, **čeština = `CZ`**; ak žiadny zvuk nie je v preferovanom jazyku, pridajú sa plné titulky prvého preferovaného jazyka, ktorý ich má: `EN.CZ.Sub` | `CZ.SK.EN` |
| skupina | len ak je v pôvodnom mene od servera v tvare scény (`…x264-Skupina`); **nikdy ju nepridávame sami** | `-Skupina` |

Nikdy sa do mena nepíše nič o **poskytovateľovi, účte ani o ORCHIDEI**.

**Príklady:**

- film: `MOVIES\Vymyslený film (2021)\Vymysleny.Film.2021.1080p.H264.DD5.1.CZ.EN.mkv`
- diel: `TVSHOWS\Lipka a Javor (2019)\Season 01\Lipka.A.Javor.S01E04.2160p.HEVC.DDP5.1.EN.SK.Sub.mkv`
- špeciál: `TVSHOWS\Lipka a Javor (2019)\Season 00\Lipka.A.Javor.S00E01.720p.H264.AAC2.0.SK.mkv`
- relácia: `TV archív\Večer s Brezou\Vecer.S.Brezou.2026.12.24.1080p.HDTV.H264.AAC2.0.SK.mkv`
- film z archívu: `MOVIES\Vymyslený film (2021)\Vymysleny.Film.2021.576p.HDTV.MPEG2.DD2.0.SK.mkv`
- nelatinkový titul: `MOVIES\Invented Film (2020) [tmdbid-4242]\Invented.Film.2020.1080p.H264.AAC2.0.EN.mkv`

---

## 3. Meno súboru – názvoslovie č. 1 (Jellyfin)

Prepínač v Nastaveniach: **„Názvoslovie súborov (priečinky ostávajú „Názov (rok)“)“** – OK prepne č. 2 ↔ č. 1.

`{začiatok} - {jazyky} {kvalita} {kódek} {veľkosť}.mkv`

| Časť | Pravidlo |
|---|---|
| začiatok | film: **meno priečinka** `Názov (rok)` (prípadne s `[tmdbid-…]` – verzie filmu sú pri sebe); diel: `Názov S01E04`; relácia: `Názov relácie RRRR-MM-DD` |
| jazyky | jazyky zvuku medzerami (`CZ EN`); bez zvuku v preferovanom jazyku `CZ titulky` |
| kvalita | `4K`, `FHD`, `HD`, `SD` (rovnaké prahy ako rozlíšenie) |
| kódek | ako v č. 2 |
| veľkosť | podľa veľkosti hotového súboru (1 GB = 1024³ B ako vo Windows), prahy UNIVERSUM `SizeClasses`: do 2 GB `SMALL`, do 14 GB `BIG`, do 30 GB `BluRay`, inak `BluRay BIG` – rovnaké pre filmy aj diely |

Príklad: `MOVIES\Vymyslený film (2021)\Vymyslený film (2021) - CZ EN FHD H264 BIG.mkv`

---

## 4. Kedy sa meno určí a čo s rovnakým menom

- Počas sťahovania sa pracuje pod **dočasným menom plánu** (napr. `Vymyslený film (2021).mkv`) priamo
  v priečinku sťahovania; vedľa sú rozpracované `.cast` súbory a stav pokračovania – tie sa **nemenia** (rovnaký
  kontrolný súčet plánu, rozpracované sťahovania pokračujú).
- Po zlúčení a prebalení sa prečíta **hlavička hotového MKV** (stopy výsledku: rozlíšenie, zvuk, jazyky)
  a súbor sa **presunie** do priečinka knižnice (rovnaký disk = premenovanie, inak kópia a zmazanie).
- Rovnaké meno už existuje → `… (2).mkv`, `… (3).mkv` …
- Keď sa presun nepodarí, súbor ostane v priečinku sťahovania pod dočasným menom a pri úlohe je upozornenie.
- Súbor, ktorý sa neprebaľuje (napr. AVI), sa presunie s pôvodnou príponou a menom bez technických častí.

---

## 5. Značky v MKV

- `Info – Title` a `TITLE` bez predpôn poskytovateľa.
- Pôvodný názov: vnorená značka **`ORIGINAL` → `TITLE`**, keď sa líši od `TITLE` (seriál na úrovni 70, inak 50).
- `TMDB` (`movie/…`, `tv/…`) aj z TMDB, keď ho poskytovateľ nedal.
- `DISTRIBUTED_BY` = meno stanice pri archíve (verejný fakt); **meno poskytovateľa nikdy**.

---

## 6. Overiť vo Windows

1. Stiahnuť film, diel a reláciu z archívu → priečinky `MOVIES`, `TVSHOWS\…\Season NN`, `TV archív\…`.
2. Prepnúť názvoslovie v Nastaveniach a stiahnuť znova → meno č. 1; druhé rovnaké stiahnutie → `(2)`.
3. S tokenom TMDB: titul s pôvodným názvom latinkou dostane pôvodný názov, nelatinkový anglický s `[tmdbid-…]`.
4. Jellyfin (knižnica Filmy na `MOVIES`, Seriály na `TVSHOWS`) tituly rozpozná.
