# TV program z Večernice v ORCHIDEI (H472, H473)

Stav k 27. 12. 2026. Balík **`orchidea-tvprogram`** (`tvprogram/`, vrstva 2, prenosný – krabička aj Windows) je
vlastné jadro TV programu v Ruste podľa **skúšobných vzorov** vlastníkovho projektu Večernica (spôsob „vlastný kód
podľa vzorov“, `03-data/ROZHRANIE.md` Večernice). Vzory sú zmluva: kód TypeScript sa neprekladá ani nekopíruje,
skúšky overia, že výsledky sú rovnaké (desatinné čísla na 4 miesta). Obrazovky TV programu a sekciu „Návrh
k stiahnutiu“ robí iný pomocník nad týmto API.

## 1. Čo z Večernice je v ORCHIDEI

| Časť (Večernica) | ORCHIDEA | Vzor | Stav |
|---|---|---|---|
| dátový model (`schema/program.ts`) | `model` – `Stanica`, `Relacia`, `Program`, `Titul`; časy v sekundách | všetky | hotové |
| neutrálny JSON `program-stanic` v1 | `json::citaj_json_programu`, `zapis_json_programu` | `program.json` | hotové, pravidlo verzií |
| XMLTV | čítač `lyra_iptv::xmltv` (prúdom, gzip, okno) + prevod `zdroje::z_xmltv`, `z_programu_epg` | vlastné skúšky | hotové (bez rozšírených polí – časť 2) |
| program Xtream | `zdroje::z_kratkeho_epg` (krátky program aj tabuľka programu – rovnaký tvar) | vlastné skúšky | hotové |
| `spojProgramy` | `spojenie::spoj_programy` | – (vzor chýba) | hotové, vlastné skúšky |
| `pripojStarsie`, `klucDna`, `rozdelNaDni` | `spojenie::pripoj_starsie`, `cas::kluc_dna`, `spojenie::rozdel_na_dni` | `velky-vysledky.json` (dni) | prechádza |
| letný čas (čas na hodinách) | `cas::Pasmo` (SEČ/SELČ, neexistujúci a dvojitý čas ako `Date`) | `velky-*` (víkend 26.–29. 3. 2027) | prechádza |
| časová os (`naPolohu`, `naCas`, `hodiny`) | `cas::Sosovka` | `casova-os.json` | prechádza (`hodiny` bez vzoru) |
| témy, forma, umelecká stanica | `temy::temy_relacie`, `forma`, `je_umelecka_stanica` | `temy.json`, `velky` (12 tém) | prechádza |
| krajina a rok z textov, druh a žánre z kategórií | `krajiny::vyroba_z_opisu`, `najdi_krajiny`, `slovnik::najdi_druh`, `najdi_zanre`, `temy::dopln_z_textu` | `texty.json` (21 opisov, 19 zápisov krajín, 21 kategórií, 7 úvodov) | prechádza |
| produkcia (`jeProdukcia`, CS do 1992 / 1989) | `krajiny::je_produkcia` | `temy.json`, `velky` (SK, CZ, CS, CS-1989) | prechádza |
| párovanie titulov | `parovanie::Index`, `dopln_relaciu` | `parovanie.json` (9 hľadaní) | prechádza |
| odhad reklám | `reklamy::odhad_reklam` | `reklamy.json` | prechádza |
| filter, `sito`, `vyhovuje`, `klucTitulu`, `klucCasti` | `filter` | `poziadavky.json` (30), `velky` (89 požiadaviek, kľúče) | prechádza |
| skladanie večera | `vecer::zloz_vecer` | `vecer.json`, `velky` (6 večerov, 3 × 255 + 255 pripnutých) | prechádza |
| TV jedálniček | `jedalnicek::zloz_jedalnicek` | `jedalnicek.json`, `velky` (255 skladieb, 7 chodov × 8 staníc) | prechádza |
| **nové – označovanie na stiahnutie** | `oznacene::Oznacene` (súbor `vyber-relacii.json`) → `lyra_stiahnutie::plan_archivu` | vlastné skúšky | hotové |
| **nové – nastavenia TV programu** | `nastavenia::NastaveniaTvProgramu` | vlastné skúšky | hotové |
| ovládanie (dohoda 27. 12.) | `ovladac` – `Zobrazenie` 1–6, `Povel`, `povel(Klaves)` | – | hotové |

Vzory sú v `tvprogram/tests/vektory/` – 11 nezmenených súborov (Apache-2.0, pôvod a SHA-256 v `zdroj.json`,
zápis v `zdroje.json`). **Prechádzajú všetky použité vzory** okrem viet (časť 2): skúšky berú hotový filter zo vzoru.

## 2. Čo chýba

- **Rozbor vety** (`veta.ts` – slovenčina a čeština, štítky s pozíciou): v ORCHIDEI zatiaľ nie je. Neoverené
  časti vzorov: `poziadavky.json` – polia `stitky` a prevod `veta → filter`; `velky-vysledky.json` – `vety[].stitky`
  a `vety[].filter` z vety. Filter a výsledky týchto viet prechádzajú (filter sa berie zo vzoru). Obrazovky zatiaľ
  naplnia `Filter` tlačidlami.
- **Stanice a skupiny** (`zaradStanicu`, `zoradStanice`, `skupinyStanice`), **pokrytie**, **odkazy** do archívov
  a databáz titulov, **pozvánka a kalendár**, **zápis XMLTV** – bez vzorov, zatiaľ nie sú. Stanice zo zoznamu IPTV
  majú poradie 1 (sú vo vlastnom zozname diváka).
- **Rozšírené polia XMLTV** (`date`, `country`, `credits`, `star-rating`, `premiere`, `subtitles`, `audio-described`):
  čítač `lyra-iptv` ich zatiaľ neukladá – krajina a rok sa berú zo začiatku opisu. Doplnenie čítača bude ďalší krok
  (s ohľadom na súbežné zmeny v `lyra-stiahnutie`, ktorý typ relácie EPG používa).
- **Videné a „chcem vidieť“** dodá rozhranie `filter::ZoznamyDivaka` – vlastného klienta služby sledovania TV program
  nemá; naplní ho balík `lyra-pozrete` (alebo `MiestneZoznamy` v zariadení).

## 3. Nastavenia TV programu (`NastaveniaTvProgramu`)

Súbor JSON `"format": "nastavenia-tv-programu"`, verzia 1; zlé alebo neznáme hodnoty sa preskočia, vyššia verzia sa
odmietne. Predvolené hodnoty podľa Večernice (`05-rozhranie/src/stav.ts`) a doplnky ORCHIDEE.

| Pole (JSON) | Predvolené | Čo robí |
|---|---|---|
| `zobrazenie` | 2 (Prehľad) | zobrazenie po otvorení: 1 Teraz, 2 Prehľad, 3 Stĺpce, 4 Témy, 5 Zoznam, 6 Jedálniček |
| `lenZhody` | nie | ukazovať len relácie, ktoré vyhovujú požiadavke |
| `skupina` | `vsetky` | skupina staníc: všetky, moje, slovenské, české, filmové, športové, dokumentárne, detské, zahraničné |
| `podrobne` | áno | podrobný zoznam (opis, ľudia) alebo stručný |
| `silaSosovky` | 0,78 | sila časovej šošovky (0 = rovnomerná mriežka, 1 = najsilnejšie priblíženie) |
| `temaFarieb` | `vecernica` | farebná téma: vecernica, ziara, sumrak, les, more, levandula, grafit |
| `svetlo` | `auto` | deň, noc, alebo podľa zariadenia |
| `oblubene` | – | obľúbené stanice |
| `zoznamySledovania` | nie | ukazovať v programe zoznamy služby sledovania (vypnuté = nikdy sa nepýtame) |
| `vecerOd`, `vecerDo`, `povaha` | 19:30, 23:30, najlepší | večer: čas a povaha (najlepší, pokojný, pestrý) |
| `archiv` | áno | uchovať program a mesiac dozadu v zariadení |
| `temyObdobie`, `temyForma`, `temyProdukcia`, `temyCsDo`, `temyTema`, `temyPodtema`, `temyZoradenie` | deň, –, –, 1992, –, –, čas | zobrazenie Témy: obdobie (deň, týždeň, archív), len filmy/seriály, produkcia SK/CZ/CS a hranica československej tvorby, téma a podtéma dokumentov, zoradenie podľa času alebo hodnotenia |
| `jedalnicekRozsah`, `jedalnicekDen`, `jedalnicekTyzden` | deň, 7 chodov, večera + hlavný + dezert | jedálniček: rozsah (večer, deň, týždeň) a chody |
| `upravy` | – | stanica: vypnutá, vlastný názov, posun v hodinách, poradie |
| `odhadReklam` | áno | ORCHIDEA: ukazovať odhad reklám pri filmoch |
| `stlmitVidene` | áno | ORCHIDEA: videné relácie stlmiť |
| `krajinaVyroby` | áno | ORCHIDEA: ukazovať krajinu výroby a rok |
| `znackaOznacenych` | áno | ORCHIDEA: značka označených relácií v programe |

## 4. API pre obrazovky

- **Program**: `Program { stanice, relacie }`, `relacie_stanice(id)`, `v_okne(id, od, do)`; zdroje
  `zdroje::z_programu_epg(&epg, &zoznam_iptv)` (identifikátor stanice = kľúč stanice IPTV, napr. `x42`),
  `json::citaj_json_programu`, spojenie `spoj_programy`, archív `pripoj_starsie`, dni `rozdel_na_dni`.
- **Čas**: `Pasmo::default()` – `polnoc`, `posun_dni`, `cas_dna`, `hodina`; `kluc_dna`; `cas::hhmm`;
  `Sosovka { od, do_, stred, sila }.na_polohu(t)` / `na_cas(x)` / `hodiny(sirka, rozostup, pasmo)`.
- **Filter**: `Filter` (druhy, žánre, text, stanice, príznaky, krajiny, forma, časti dňa, dni, hodnotenie, dĺžka,
  rok), `Kontext { teraz, polnoc, videne, chcem, oblubene_stanice, pasmo }` (`Kontext::so_zoznamami`),
  `sito(&f, &k).vyhovuje(&r)`, `kluc_titulu`, `kluc_casti`, `filter::dni_poziadavky`.
- **Témy a údaje**: `temy_relacie`, `Tema::nazov`, `forma`, `je_produkcia`, `odhad_reklam`, `slovnik::nazov_zanru`,
  `krajiny::nazov_krajiny`, `Index::najdi` + `dopln_relaciu`.
- **Večer a jedálniček**: `zloz_vecer(&relacie, &Zadanie)` → `Vecer { relacie, uzitok, volne }`;
  `zloz_jedalnicek(&relacie, &ZadanieJedalnicka)` → dni × `Jedlo { chod, relacia, body, preco, ine }`.
- **Označovanie** (Návrh k stiahnutiu): `Oznacene::prepni(&r, nazov_stanice)`, `je_oznacena`, `relacie()`, `zapis()`
  / `Oznacene::citaj(text)` (súbor `vyber-relacii.json`), `plan(&stanice_iptv, &prihlasenie, teraz, &VolbyArchivu)`
  → pre každú reláciu `PlanStiahnutia` alebo `ChybaOznacenia` (neznáma stanica, nie je Xtream, chyby `plan_archivu`:
  bez archívu, bez konca, ešte sa nevysielala, beží, mimo archívu).
- **Nastavenia**: `NastaveniaTvProgramu::default()`, `citaj(text)`, `zapis()`.
- **Ovládanie**: `povel(Klaves)` → `Povel::{Presun(smer), Ok, Spat, Zobraz(Zobrazenie), Oznac}`; žlté tlačidlo
  a kláves O označia reláciu, 1–6 prepínajú zobrazenia.

Formát `vyber-relacii.json` (dohoda s Večernicou): `{"format":"vyber-relacii","verzia":1,"relacie":[{"stanica",
"nazovStanice","od","do","nazov","epizoda":{"seria","cast","nazov"},"povodny","rok","druh","tmdb","imdb"}]}`;
povinné `stanica`, `od`, `do`, `nazov`. ORCHIDEA pridáva nepovinné pole `epg` (identifikátor relácie v programe).
**Pravidlo verzií** (pre `program-stanic`, `vyber-relacii` aj nastavenia): nové pole verziu nemení a neznáme polia sa
preskočia; zmena významu alebo zmiznuté pole zvýši verziu; súbor vyššej verzie sa odmietne.

## 5. Čo má Večernica pripraviť pre ORCHIDEU

Večernica 27. 12. potvrdila body 1–6 nižšie; súbory prídu po schválení vlastníkom. **Kým neprídu**, ORCHIDEA
používa to, čo je v repozitári Večernice teraz (`tokeny.css`, `stav.ts`, `ovladac.ts`), a po príchode doplní
čítanie a skúšky.

1. **Dizajnové tokeny v neutrálnom JSON** namiesto CSS: farby pre deň aj noc ako hotové čísla (OKLCH aj sRGB),
   všetkých 7 tém, farby druhov relácií (aj tvar značky), písma (meno, licencia, rezy), veľkosti písma, odstupy,
   zaoblenia, hrúbky čiar. *(pripravujú – bod 1)*
2. **Rozloženie šiestich zobrazení s mierami** pre 1920×1080 a 1280×720 (okraje, výška riadku stanice, šírka
   stĺpca, pásmo času, karta relácie, okno podrobností) a **stavy prvkov** (zameraný, označený, videný, beží,
   vyhovuje požiadavke, stlmený). *(bod 2)*
3. **Mapa ovládania ako súbor** (tlačidlá, kódy kláves, čo robia v ktorom zobrazení a okne). *(bod 3)*
4. **Vzory k výstupu `vyber-relacii`**: vstup (program + označené relácie) a presný výsledný JSON; aj prípady
   s chýbajúcimi poliami a vyššou verziou. *(bod 4)*
5. **Zoznam nastavení s predvolenými hodnotami** – ako tabuľka v časti 3, s rozsahmi hodnôt. *(bod 5)*
6. **Pravidlo verzií** zapísané v dokumentácii (ORCHIDEA ho už dodržiava). *(bod 6)*

Ďalej by pomohlo (nové prosby):

7. **Vzory pre `spojProgramy` a `pripojStarsie`** – dnes ich overuje len počet relácií v dňoch; dva-tri zdroje
   s prekrytím, rovnakou stanicou pod iným menom a archívom.
8. **Služba sledovania**: ORCHIDEA má vlastného klienta; od Večernice treba **len pravidlá párovania titulov
   a kľúče `klucTitulu` a `klucCasti` so vzormi** (zoznam relácií → presné kľúče, vrátane iných písem a diakritiky).
9. **Vzor pre čítanie XMLTV**: malý súbor XMLTV → presný neutrálny JSON (kategórie, `date`, `country`, `credits`,
   `star-rating`, `episode-num`, `premiere`, titulky), aby sa overil prevod v ORCHIDEI.
10. **Vzory pre vety s pozíciami štítkov** sú v repozitári; k nim stručný opis pravidiel `veta.ts` (poradie
    spracovania, zápor, dni a sviatky, časy), aby sa dala napísať vlastná implementácia bez čítania kódu.
11. **Vzory pre stanice a skupiny** (`zaradStanicu`, `skupinyStanice`) a pre `hodiny` časovej osi.
12. **Texty na obrazovku** (názvy chodov, dôvody výberu v jedálničku, popisy štítkov) v jednom súbore, aby sa dali
    preložiť.

## 6. H473 – obrazovky TV programu a Návrh k stiahnutiu (27. 12. 2026)

Body 1–6 z časti 5 prišli (pracovná verzia podkladov z 27. 12. 2026, vzory verzie 2) a sú zapojené:

| Čo | Kde v ORCHIDEI | Overenie |
|---|---|---|
| farby 7 tém (deň, noc) a 8 druhov z `tokeny.json` | `tv/src/tvprogram/tokeny.rs` (len hodnoty) | kreslenie deň/noc |
| miery 6 zobrazení a okien z `rozlozenie.json` (1280 × 720, × 1,5 na 1920 × 1080) | `tv/src/tvprogram/rozlozenie.rs` | `tv/tests/tvprogram_h473.rs` – polohy prvých prvkov pri oboch rozlíšeniach |
| obrazovky Teraz, Prehľad, Stĺpce, Témy, Zoznam; detail relácie, lišta označených | `tv/src/tvprogram/{obrazovka,kreslenie}.rs` | tamže (pohyb, označovanie, myš) |
| pohyb šípkami (`ovladanie.json`, `pohyb.json`) | `tvprogram::pohyb::najblizsi` | `pohyb.json` – všetky smery |
| trvalé označenie staníc (`STANICE.md`) | `tvprogram::stanice` (katalóg sa načíta za behu, pamäť 7 dní) | `parovanie-stanic.json` + vlastný vymyslený katalóg |
| `vyber-relacii` (`idStanice`, `najviacNaraz`) | `tvprogram::oznacene` | `vyber.json` – presný súbor |
| nastavenia (`nastavenia.json`, kľúč rozsahu `mera` aj starší `jednotka`) | `NastaveniaTvProgramu::z_vecernice`, `VOLBY_TV` | `pohyb_a_stanice.rs` |
| veľké vzory (539 relácií) | `tests/vektory_velke.rs` cez `include_str!` | prechádza |

**Aplikácia ORCHIDEA pre Windows:** ľavé menu Živá TV · **TV program** · Filmy · Seriály · … · Na stiahnutie ·
Sťahovanie · Nastavenia. Program sa načíta po staniciach, ktoré sú na obrazovke (pamäť 12 h na disku), katalóg
staníc z verejnej adresy Večernice raz za 7 dní (bez siete uložený). Žlté / O označí reláciu: skončená v archíve
je hneď v návrhu, budúca čaká („stiahne sa po odvysielaní“). V **Návrhu k stiahnutiu** OK na položke spustí krátku
sondu stôp a ukáže všetky stopy zaškrtnuté; odznačená stopa sa nezapíše (`VyberStop::Okrem`); diely seriálov bez
automatických kapitol. Nastavenia: skupina TV program (16 volieb) a Sťahovanie (jazyky dabingu, kapitoly, každých
N minút).

**Ešte chýba:** Jedálniček na obrazovke (len oznam), požiadavka vetou (modul `veta`), skupiny staníc (len Všetky),
kresby tém, váha relácií a plagáty podľa vzorov `vahy.json` a `plagaty.json` (súbory sú v repozitári, vlastné
pravidlá zatiaľ neoverené), XMLTV z účtu (program ide po staniciach cez API), žlté tlačidlo ovládača na krabičke
(KLÍČ ho pošle ako `O`, keď TV program zapne).
