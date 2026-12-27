# Sťahovanie – pravidlá stôp, mien, príznakov a kapitol (H471)

**Pre koho:** vlastník a vlákna, ktoré zapájajú sťahovanie (program pre Windows, krabička).
**Čo:** ako ORCHIDEA spracuje stiahnutý film, diel alebo reláciu z archívu TV: ktoré **stopy** (obraz, zvuk,
titulky) sa zapíšu, ako sa **zoradia**, ako sa **volajú**, ktorá sa **spustí sama** pri prehrávaní a kde budú
**kapitoly**. Pravidlá sú prevzaté z dvoch vlastníkových projektov – **Kometa** a **UNIVERSUM**.

**Dôležité:** preberajú sa **pravidlá** (čo a prečo), nie kód. ORCHIDEA má vlastnú pôvodnú implementáciu bez
cudzích knižníc (balík `lyra/stiahnutie`). Kometa používa cudzie knižnice (napr. na značky zvukových súborov)
a UNIVERSUM spúšťa cudzie programy (MKVToolNix, FFmpeg) – to sa nepreberá.

---

## 1. Návrh k stiahnutiu – sonda stôp

Pred stiahnutím aplikácia stiahne **prvé 4 – 8 MB** súboru a zavolá **sondu stôp** (`sonda_stop`). Sonda vráti
**všetky stopy** – kodek, jazyk, počet kanálov, rozlíšenie, príznaky a **meno, aké stopa dostane v súbore**.

- **Všetky stopy, ktoré sa dajú zapísať, sú označené.** Vlastník len **odznačí**, čo nechce (zadanie vlastníka
  27. 12.). Odznačené stopy sa do súboru nezapíšu (`VyberStop::Okrem`).
- Stopy, ktoré sa zapísať nedajú (napr. teletext, kým nie je prevod na text), sú v návrhu **neoznačiteľné
  s dôvodom**.
- **MPEG-TS** (VOD `.ts`, archív): tabuľky PAT a PMT a prvé rámce (ISO/IEC 13818-1, ETSI EN 300 468).
- **MKV:** zoznam stôp `Tracks` (RFC 9559) – býva v prvých kB súboru.
- **MP4:** zoznam stôp `moov` (ISO/IEC 14496-12). Keď je `moov` až na konci súboru, sonda povie, **od ktorého
  bajtu** treba stiahnuť koniec (`ChybaSondy::TrebaUdaje`), a aplikácia zavolá sondu znova so začiatkom aj koncom.

**Zmena oproti H467:** súbory **MKV a MP4 sa už neukladajú bez zmeny** – po stiahnutí sa prebalia do MKV, aby výber
stôp, mená, príznaky a kapitoly platili pre **všetky** druhy VOD. Bez zmeny sa ukladajú len iné formáty (AVI …).

---

## 2. Úloha stopy – čo stopa je

| Úloha | Ako sa pozná | Odkiaľ pravidlo |
|---|---|---|
| **Komentár** (zvuk aj titulky) | príznak `FlagCommentary`, rola MP4 `commentary`, slová v mene: *commentary, comments, komentár, komentáre* | UNIVERSUM `src/Universum.Core/Rules/RuleProfile.cs` (`CommentaryKeywords`) |
| **Vynútené titulky** (forced – len cudzia reč a nápisy) | **množstvo** titulkov (pozri nižšie), inak príznak `FlagForced`, `tx3g` príznaky zobrazenia, slová *forced, vynútené, vynucené, nútené, nucené* | UNIVERSUM `docs/PRAVIDLA-TITULKY.md` časť 2, `Rules/ForcedSubtitles.cs`; Kometa `jadro/src/media/prebal/mp4.rs` (príznaky `tx3g`) |
| **Titulky pre nepočujúcich** (SDH) | príznak `FlagHearingImpaired`, typ titulkov DVB 0x20–0x24, slová *SDH, CC, HoH, pre nepočujúcich, pro neslyšící …* | UNIVERSUM `RuleProfile.cs` (`HearingImpairedKeywords`); ETSI EN 300 468 §6.2.41 |
| **Zvuk pre nevidiacich** (opis obrazu) | `audio_type` 3 v MPEG-TS, príznak `FlagVisualImpaired`, slová *pre nevidiacich, audiokomentár, audio description* | ORCHIDEA (UNIVERSUM to nemá); ISO/IEC 13818-1 §2.6.19 |
| **Hlavná** | všetko ostatné | – |

**Vynútené podľa množstva** (UNIVERSUM, vlastník 30. 10. a 9. 12. 2026): titulky s **najviac 15 %** titulkov
(aj bajtov) najväčšej titulkovej stopy rovnakého druhu (text s textom, obrázky s obrázkami) sú vynútené; s **aspoň
polovicou** sú úplné – aj keď majú chybne príznak alebo meno „Forced“. Bez porovnania rozhodne počet titulkov na
minútu filmu (menej ako 1,5 = vynútené, 4 a viac = úplné). V ORCHIDEI sa to dá zistiť **pred stiahnutím pri MP4**
(tabuľky vzoriek); pri MKV a MPEG-TS rozhoduje príznak a meno.

---

## 3. Poradie stôp

Najprv **obraz**, potom **zvuk**, potom **titulky**. V rámci zvuku a titulkov (UNIVERSUM `Rules/UniversumRules.cs`,
metóda `Order`):

1. **komentár vždy nakoniec**,
2. podľa **preferovaných jazykov** v ich poradí (jazyky mimo zoznamu za nimi v poradí zdroja),
3. **vynútené titulky pred úplnými**, úplné pred titulkami pre nepočujúcich (zvuk: bežný pred zvukom pre
   nevidiacich),
4. poradie v zdroji.

Preferované jazyky nastaví aplikácia (`preferovane_jazyky`) – sú to **jazyky dabingu** v poradí. UNIVERSUM má
napevno čeština, potom slovenčina; v ORCHIDEI ich určí vlastník v nastaveniach (návrh: slovenčina, čeština).

---

## 4. Ktorá stopa sa spustí sama – príznaky „naznačenie spúšťania“

Prehrávač podľa príznakov `FlagDefault` (predvolená) a `FlagForced` (vynútená, RFC 9559 §5.1.4.1.5 – .6) vyberie,
čo pustí bez otázky. Pravidlá (UNIVERSUM `Rules/UniversumRules.cs` – `SubtitleTargets`, `docs/PRAVIDLA-TITULKY.md`
časti 3 a 4; Kometa `jadro/src/media/spajac.rs`):

- **Obraz:** predvolený je prvý.
- **Zvuk:** predvolená je **práve jedna** stopa – **prvá bežná po zoradení** (teda v najlepšom preferovanom jazyku).
  Komentár nikdy; zvuk pre nevidiacich len, keď iný nie je.
- **Titulky:**
  - **aktívne vynútené** sú len vynútené titulky v **preferovanom jazyku** (najlepšom podľa poradia) –
    `FlagForced` = 1. Ostatné vynútené (iné jazyky, druhý preferovaný jazyk) majú `FlagForced` = 0, ostanú
    s menom „… – vynútené“;
  - **dabing** (zvuk v preferovanom jazyku): predvolené sú **aktívne vynútené** titulky (pustia sa len pri cudzej
    reči a nápisoch), úplné titulky nie;
  - **cudzí zvuk** (žiadny zvuk v preferovanom jazyku): predvolené sú **úplné titulky** v najlepšom preferovanom
    jazyku (keď nie sú, tak pre nepočujúcich v ňom); aktívne vynútené ostanú vynútené, ale nie predvolené. Keď úplné
    nie sú, predvolené sú aktívne vynútené. Voľba `predvolene_titulky = false` predvolenie úplných titulkov vypne;
  - ostatné titulky: nie predvolené, nie vynútené; príznak pre nepočujúcich ostane.
- **Pôvodný jazyk a dabing** (`FlagOriginal`, Kometa `jadro/src/media/mkv.rs`): prenesie sa zo zdroja (MKV
  `FlagOriginal`, MP4 roly `main`/`dub` podľa ISO/IEC 14496-12 §8.10.4). IPTV ho spravidla nenesie – nevymýšľa sa.

---

## 5. Mená stôp

| Druh | Tvar | Príklad |
|---|---|---|
| Obraz | kodek rozlíšenie | `H.264 1920×1080` |
| Zvuk | Jazyk – kodek rozloženie (+ úloha) | `Slovenčina – AC-3 5.1`, `Angličtina – AAC 2.0 – komentár` |
| Titulky | Jazyk (+ úloha) (formát) | `Slovenčina – vynútené (SRT)`, `Čeština – pre nepočujúcich (DVB)` |

- Jazyk po slovensky podľa kódu ISO 639-2 (aj „slo“ = „slk“ = „sk“); bez jazyka **„Neurčený jazyk“**. Do súboru ide
  `Language` (ISO 639-2/B) aj `LanguageBCP47` (BCP 47 – RFC 5646), RFC 9559 §5.1.4.1.19 – .20.
- Rozloženie z počtu kanálov a basového kanála: 1.0, 2.0, 5.1, 7.1 …
- Voľba `ponechat_mena` nechá meno zo zdroja (MKV, MP4), ak nejaké je. Všeobecné mená nástrojov v MP4
  („SoundHandler“, „VideoHandler“ …) sa nikdy neberú.

**Odchýlka od UNIVERSUM:** UNIVERSUM mená zvuku a titulkov **maže** a vynútené pomenuje „Forced“, pre nepočujúcich
„SDH“; videu dá náhodné meno z 8 znakov (aby v knižnici neboli mená vydaní). ORCHIDEA dáva **zrozumiteľné slovenské
mená** (príklad zo zadania „Slovenčina – AC-3 5.1“) – v ponuke prehrávača je hneď vidieť jazyk, kodek aj úlohu.

---

## 6. Kapitoly – automatické kapitoly

Zadanie vlastníka: pri dlhších filmoch z IPTV pomôžu kapitoly.

- **Zdrojové kapitoly ostanú**, ak ich súbor má aspoň dve (MKV). UNIVERSUM dopĺňa kapitoly len súborom **bez
  kapitol alebo s jedinou kapitolou cez celý film** (`src/Universum.App/Pages/BatchPageViewModel.Chapters.cs`).
- **Automatické kapitoly – rovnomerne každých N minút** (UNIVERSUM `src/Universum.Core/Chapters/Chapter.cs`,
  `ChapterChecks.Every`): od začiatku po koniec, mená **„Kapitola 01“, „Kapitola 02“ …**; **predvolene každých
  5 minút** (UNIVERSUM, dá sa 1 – 240 minút – `kazdych_min`).
  - Kometa automatické kapitoly sama nevyrába – berie ich zo stránky videa (YouTube: od autora, z popisu aj
    automatické, `jadro/src/sluzba/doplnky.rs`). Pre IPTV taký zdroj nie je, preto platí pravidlo UNIVERSUM.
- **ORCHIDEA navyše:**
  - začiatok kapitoly sa **zarovná na najbližšiu kľúčovú snímku** videa – skok na kapitolu začne čistým obrazom;
  - posledná kapitola **kratšia ako 1 minúta** sa nevytvorí (pripojí sa k predošlej); záznam kratší ako dve
    kapitoly nedostane žiadne;
  - **archív TV nahraný s predstihom a presahom** (bez orezania): kapitoly **„Pred reláciou“**, **„Začiatok
    relácie“** a **„Presah“** podľa času relácie z EPG; automatické kapitoly bližšie ako pol kroku k nim sa vynechajú.
- **Úprava pred zápisom** (Kometa `jadro/src/media/mod.rs` – `kapitoly_do`): zoradené, bez rovnakých začiatkov
  a bez tých za koncom; prvá vždy od nuly (úvod kratší ako 1 s sa pripojí, dlhší dostane kapitolu „Úvod“); prázdne
  meno = „Kapitola N“.
- **Zápis** (Kometa `jadro/src/media/mkv.rs`; RFC 9559 §5.1.7): `Chapters` až **za klastrami** (koniec poslednej
  kapitoly = koniec záznamu), jedno vydanie `EditionEntry` s `EditionFlagDefault` 1, každá kapitola `ChapterAtom`
  s `ChapterTimeStart` a `ChapterTimeEnd` (začiatok ďalšej), `ChapterFlagHidden` 0, `ChapterFlagEnabled` 1,
  `ChapterDisplay` s `ChapString` a jazykom aplikácie (`ChapLanguage` „slo“ a `ChapLanguageBCP47` „sk“). SeekHead
  na kapitoly ukazuje.

Kapitoly na **zmenách scén** (podľa obsahu obrazu) sa nerobia – vyžadovali by dekódovanie celého videa, čo krabička
nesmie (chladný systém); rovnomerné kapitoly zarovnané na kľúčové snímky sú lacné.

---

## 7. Spracovanie súborov MKV a MP4

- **MKV → MKV:** kodek a `CodecPrivate` bez zmeny; prenesú sa aj prvky, ktoré ORCHIDEA sama nemení – **`Colour`
  (údaje HDR)**, `BlockAdditionMapping` (Dolby Vision), `OutputSamplingFrequency` (HE-AAC), `CodecDelay`
  a `SeekPreRoll` (Opus). Lacing a odstránená hlavička (`ContentCompAlgo` 3) sa rozbalia; komprimované (zlib)
  a šifrované stopy sa preskočia s dôvodom.
- **MP4 → MKV** (zoznam kodekov Matroska, ISO/IEC 14496-15): H.264, HEVC, AV1 (`avcC`/`hvcC`/`av1C` = `CodecPrivate`),
  VP9, MPEG-4 časť 2, MPEG-2, AAC (`AudioSpecificConfig` z `esds`), AC-3, E-AC-3, MP3, DTS, TrueHD, Opus (`dOps` →
  `OpusHead`, RFC 7845), FLAC; titulky 3GPP (`tx3g`) a WebVTT v MP4 (`wvtt`) → `S_TEXT/UTF8`. Fragmentované MP4
  číta čítačka orchidea-media tiež.
- Bloky stôp sa **preložia podľa času** (okno 2 s), časy začínajú od 0, klaster začína na kľúčovej snímke a body
  posunu (`Cues`) sú na kľúčových snímkach.

---

## 8. Čo sa z Komety a UNIVERSUM nepreberá a prečo

| Pravidlo | Zdroj | Prečo nie |
|---|---|---|
| **Odstránenie titulkov podľa jazyka** (ponechať len CZ, SK, EN, PL, HU, RU a jazyky zvuku) | UNIVERSUM `docs/PRAVIDLA-TITULKY.md` časť 4 | vlastník chce **všetky stopy označené** a odznačí sám |
| Odstránenie prázdnej titulkovej stopy | UNIVERSUM časť 4 | MKV sa zapisuje **živo** – hlavička stôp ide na začiatok skôr, než je známe, či stopa niečo prinesie |
| Jazyk titulkov z textu, jazyk zvuku z reči (whisper.cpp), OCR obrázkových titulkov | UNIVERSUM časť 1, README | cudzie programy a modely; neskôr možno vlastnou cestou (samostatná úloha) |
| Náhodné meno videa, mazanie mien, odstránenie názvu súboru a značiek | UNIVERSUM `UniversumRules.cs` | účel je knižnica pre Jellyfin; ORCHIDEA dáva zrozumiteľné mená, `Title` = názov relácie alebo filmu |
| Úpravy titulkov (FPS, rýchlosť, posun, napasovanie podľa zvuku) | UNIVERSUM časť 5 | iná úloha (prehrávač, editor titulkov) |
| Sťahovanie a preklad titulkov z internetových služieb | UNIVERSUM časť 7, Kometa | mimo sťahovania IPTV; bezplatné zdroje a súhlas vlastníka by sa museli posúdiť zvlášť |
| Značky zvukových súborov cez knižnicu, MP3 cez FFmpeg | Kometa `jadro/src/sluzba/znacky.rs`, README | cudzie knižnice a programy – v ORCHIDEI nesmú byť |

---

## 9. Zvuk – MKA a MP3

- **MKA (Matroska len so zvukom) – hotové:** voľba `len_zvuk` zapíše len zvukové stopy (obraz a titulky sa
  vynechajú); prípona `.mka` je na aplikácii. Kometa robí to isté pri spájaní („MKV/MKA“, `jadro/src/media/spajac.rs`).
- **MP3 – ďalší krok:** keď je zvuková stopa už MP3 (MPEG-1/2 Layer III), dá sa vybrať **bez prekódovania** – rámce
  za sebou a vlastná značka **ID3v2.4** (názov, dátum, obal) na začiatku. Prekódovanie iného zvuku do MP3 by
  vyžadovalo vlastný kodér MP3 – samostatná veľká úloha. Kometa na MP3 používa yt-dlp s FFmpeg, to sa nepreberá.
- **Opus do `.opus`** (Ogg, RFC 3533 a RFC 7845) – Kometa to má vlastným kódom (`jadro/src/media/ogg.rs`); v ORCHIDEI
  možný ďalší krok rovnako ako MP3.

---

## 10. Normy

- **Matroska:** RFC 9559 (stopy §5.1.4, kapitoly §5.1.7, kodeky §12), EBML: RFC 8794.
- **Jazyky:** ISO 639-2 (bibliografické a terminologické kódy), BCP 47 / RFC 5646.
- **MP4:** ISO/IEC 14496-12 (ISO BMFF: `moov`, `trak`, `stbl`, `elng`, `kind`), ISO/IEC 14496-14 (`esds`),
  ISO/IEC 14496-15 (`avcC`, `hvcC`), ISO/IEC 14496-30 (`wvtt`), 3GPP TS 26.245 (`tx3g`), ETSI TS 102 366 príloha F
  (`dac3`, `dec3`), RFC 7845 (Opus).
- **MPEG-TS:** ISO/IEC 13818-1 (PAT, PMT, deskriptor jazyka 0x0A s `audio_type`), ETSI EN 300 468 (deskriptor
  titulkov DVB 0x59), ETSI EN 300 743 (titulky DVB).

---

## 11. Rozhranie pre aplikáciu (krátko)

```rust
// 1. Návrh k stiahnutiu
let sonda = lyra_stiahnutie::sonda_stop(&prve_bajty, dlzka_suboru)?;      // alebo ChybaSondy::TrebaUdaje { od }
for s in &sonda.stopy { /* s.meno, s.jazyk, s.kanalov, s.predvolena, s.vynutena, s.zapisatelna, s.oznacena */ }
// 2. Výber (odznačené stopy podľa StopaZdroja::id)
let mut volby = VolbyStahovania::default();
volby.prebalenie.vyber = VyberStop::Okrem(odznacene_id);
volby.prebalenie.preferovane_jazyky = vec!["slk".into(), "ces".into()];
volby.prebalenie.kapitoly.kazdych_min = 5;                                 // automatické kapitoly
// 3. Sťahovanie ako doteraz – MKV aj MP4 sa po stiahnutí prebalia do MKV
lyra_stiahnutie::stiahni(&mut siet, &plan, &priecinok, &volby, &zrusit, &pauza, &mut udalost)?;
```
