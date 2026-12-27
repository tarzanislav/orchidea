# ORCHIDEA pre Windows (návod)

Program **ORCHIDEA** otvorí vo Windows **okno s tými istými obrazovkami IPTV ako na krabičke ORCHIDEA**
(Živá TV, Filmy, Seriály) a pridá k nim **sťahovanie**: **filmy**, **diely seriálov** (aj celú sezónu) a **relácie
z archívu TV** si vyberieš do **návrhu k stiahnutiu** a odtiaľ stiahneš do súborov vo svojom počítači. Neskôr do
ORCHIDEE pribudne TV program, Kinovňa a LÝRA (celý prehrávač). Služba IPTV musí mať účet **Xtream Codes** (server, meno,
heslo). **Príkazový riadok netreba** – všetko je v okne.

> Prehrávanie v tejto verzii ešte nie je – príde v plnej aplikácii ORCHIDEA pre Windows. Teraz sa sťahuje.

## 1. Kde nájdeš program

1. Otvor vydanie projektu na GitHube: <https://github.com/tarzanislav/orchidea/releases/tag/aktualizacia-zberac>
2. Stiahni súbor **`orchidea-stahovac-windows.zip`**.
3. ZIP rozbaľ (pravé tlačidlo → **Extrahovať všetko**), napríklad do priečinka `Dokumenty\ORCHIDEA`.
4. V priečinku `stahovac-windows-x86_64` je program **`orchidea.exe`**, tento návod (`NAVOD.md`)
   a `verzia.txt`.
5. Windows môže pri prvom spustení ukázať modré okno „Systém Windows ochránil počítač“ – klikni
   **Ďalšie informácie → Spustiť aj tak** (program nie je podpísaný certifikátom).

## 2. Prvé spustenie – pridanie účtu

1. Dvojklik na **`orchidea.exe`** – otvorí sa okno **ORCHIDEA** (žiadne čierne okno). Pri prvom spustení si
   ORCHIDEA sama vytvorí priečinok **Videá\ORCHIDEA**, kam bude sťahovať.
2. Ukáže sa obrazovka **Pridať zdroj** – je zameraný **Xtream Codes**. Stlač **Enter**.
3. Napíš **adresu servera** tak, ako ti ju dal poskytovateľ (napríklad `http://server:8080`) a stlač **Enter**.
   Adresu môžeš aj **vložiť** – skopíruj ju (napríklad z e-mailu) a v okne stlač **Ctrl+V**.
4. Napíš **meno** → **Enter**, potom **heslo** → **Enter** (heslo sa ukazuje ako bodky – je to tak správne).
5. **Názov** môžeš nechať prázdny → **Enter**.
6. Program overí účet. Keď je v poriadku, napíše **„Účet je overený a uložený“** a otvorí **Živú TV**.
   Údaje sa uložia **zašifrované** (Windows ich vie rozšifrovať len pre teba, na tomto počítači). Nabudúce sa už
   nepýta.
7. Ak server účet odmietne, ostaneš na zadávaní – oprav meno alebo heslo a znova **Enter**.

*Tip:* ak máš od poskytovateľa len dlhú adresu zoznamu (`…/get.php?username=…&password=…`), vyber na začiatku
**Zoznam M3U** a vlož ju – program si z nej server, meno a heslo vezme sám.

## 3. Ovládanie – klávesnica ako diaľkový ovládač

| Kláves | Čo robí |
|---|---|
| **šípky** | pohyb (ako šípky na ovládači) |
| **Enter** | OK – vybrať, otvoriť, potvrdiť |
| **Esc** alebo **Backspace** | Späť (pri písaní Backspace maže písmeno) |
| **Home** | späť na Živú TV (z detailu, archívu, Sťahovania) |
| **Page Up / Page Down** | o stranu vyššie / nižšie |
| **Tab** | ☰ ponuka – pridať do Obľúbených, možnosti sťahovania |
| **písmená** | v zozname skok na písmeno; v hľadaní a pri zadávaní písanie |
| **Ctrl+V** | vložiť text (pri zadávaní) |
| **F11** | celá obrazovka zapnúť / vypnúť |
| **myš** | v Živej TV a v ľavom menu: ukázať = zamerať, klik = OK; koliesko posúva |

Okno sa dá zväčšiť ťahaním za okraj – obrazovky sa zväčšia s ním.

## 4. Ľavé menu

**Živá TV · Filmy · Seriály** hore, pod nimi **Hľadať · Obľúbené · História**, dole **Na stiahnutie**
(návrh k stiahnutiu), **Sťahovanie** a **Nastavenia**. Do menu sa dostaneš šípkou **◀** (aj viackrát).

## 5. Ako stiahnuť film

1. V menu **Filmy** → **Enter**. Vľavo sú kategórie, vpravo plagáty.
2. Šípkou **▶** do plagátov, vyber film → **Enter** – otvorí sa **detail** (rok, dĺžka, žáner, popis).
3. Zamerané je tlačidlo **Stiahnuť** → **Enter**.
4. Dole sa ukáže **„Pridané do návrhu k stiahnutiu“**. Ešte sa nesťahuje – môžeš vyberať ďalšie filmy, diely
   a relácie. Stiahneš ich naraz v časti **Na stiahnutie** (pozri bod 8).

## 6. Ako stiahnuť diel alebo celú sezónu

1. V menu **Seriály** → seriál → **Enter** (detail so sezónami a dielmi).
2. **Jeden diel:** vyber diel šípkami ▲ ▼ → **Enter** (diel pôjde do návrhu).
3. **Celá sezóna:** šípkou ▲ hore na sezóny, ▶ na poslednú sezónu a ešte raz **▶** na tlačidlo
   **Stiahnuť sezónu N** → **Enter** (všetky diely pôjdu do návrhu). Sťahujú sa potom **po jednom** (nikdy naraz –
   služba dovolí len jedno spojenie).

**Formát súborov:** relácie a filmy sa uložia ako **MKV** so všetkými zvukovými stopami a titulkami – aj tie,
ktoré server dáva ako MPEG-TS, MKV alebo MP4 (prebalia sa bez prekódovania). Stopy dostanú zrozumiteľné mená (napr.
„Slovenčina – AC-3 5.1“, vynútené titulky „Forced“) a dlhšie záznamy kapitoly každých 5 minút (diely seriálov od
20 minút) – kvôli pretáčaniu. Iné formáty (napr. AVI) sa uložia **bez zmeny**.

**Archív a filmy v tvare HLS (H479):** keď server pošle zoznam HLS so samostatnými zvukovými stopami a titulkami
(tak to robí archív tvojej IPTV), stiahne sa video v najvyššej kvalite, **všetky zvukové stopy** (aj pôvodný zvuk
a zvukový opis pre nevidiacich) a **všetky titulky** – stále len jedným spojením, po kúskoch za sebou – a na konci sa
zlúčia do **jedného MKV**. Stopy, ktoré v návrhu odznačíš, sa vôbec nesťahujú. Prerušené sťahovanie pokračuje od
posledného celého kúska.

## 7. Ako stiahnuť reláciu z archívu TV

1. V **Živej TV** vyber stanicu s ikonou archívu (pri mene stanice) → **Enter**.
2. Otvorí sa **archív stanice**: hore **dni** (Dnes, Včera, …), pod nimi **relácie dňa** s časom.
   Šípkami ◀ ▶ meníš deň, ▲ ▼ reláciu.
3. Na relácii, ktorá už skončila, stlač **Enter** – pridá sa do návrhu (pri relácii sa ukáže **„v sťahovaní“**).
4. Nahráva sa o niekoľko minút **skôr** a **dlhšie** (program nie je presný) a výsledok sa **oreže** na čas relácie.
5. Relácia, ktorá **práve beží**, sa dá stiahnuť až po jej konci; staršia ako archív stanice („mimo archívu“) už nie.

Stanica bez archívu po **Enter** len napíše, že živé vysielanie prehrá až plná aplikácia.

## 8. Na stiahnutie (návrh k stiahnutiu)

V menu **Na stiahnutie** → **Enter**. Je tu všetko, čo si vybral tlačidlom Stiahnuť – skontroluj výber.

- Prvý riadok **Stiahnuť všetko** → **Enter**: všetko pôjde do sťahovania (sťahuje sa po jednom).
- **Enter** na položke → **Stiahnuť teraz** (len táto) alebo **Odobrať zo zoznamu**.
- Uložia sa **všetky zvukové stopy a titulky**. Výber stôp (odznačiť stopu, ktorú nechceš) pribudne v ďalšej verzii.
- Návrh sa pamätá aj po zatvorení okna.

## 9. Obrazovka Sťahovanie

V menu **Sťahovanie** → **Enter**. Pri každej položke je názov, **percentá, MB, rýchlosť a koľko ešte zostáva**
a pásik priebehu. V titulku okna vidno percentá, aj keď si inde.

- **Enter** na položke, ktorá sa sťahuje alebo čaká → možnosti **Pozastaviť** · **Zrušiť sťahovanie**.
- **Enter** na pozastavenej → **Pokračovať** (nadviaže, kde prestalo) · **Zrušiť sťahovanie**.
- **Enter** na **hotovej** → otvorí sa **priečinok v Prieskumníkovi** a súbor je označený. Pri hotovej je aj cesta
  k súboru, dĺžka a **jazyky zvuku a titulkov**. **Tab** → **Odobrať zo zoznamu** (súbor ostane na disku).
- Keď okno zatvoríš počas sťahovania, sťahovanie sa zastaví a **pri ďalšom spustení** je v zozname ako
  **pozastavené** – stačí **Pokračovať**.

## 10. Nastavenia

V menu **Nastavenia** → **Enter** (alebo v Sťahovaní šípkou ▲ na záložky a ▶ na Nastavenia):

| Voľba | Čo to je |
|---|---|
| Priečinok sťahovania | kam sa ukladá – predvolene **Videá\ORCHIDEA**; Enter otvorí výber priečinka |
| Účet IPTV – Xtream Codes | zadať iný server, meno a heslo |
| Ďalšie spôsoby prihlásenia | zoznam M3U a ďalšie – pribudnú čoskoro |
| Služba sledovania – adresa | adresa tvojej služby sledovania pozretého (`https://…`) |
| Služba sledovania – osobný token | token zo služby – vlož ho cez **Ctrl+V**; uloží sa **zašifrovaný**, ORCHIDEA ho hneď overí |
| Token TMDB | token pre údaje a plagáty filmov – uloží sa zašifrovaný (použije sa v ďalšej verzii) |
| TV program | nastavenia pribudnú spolu s TV programom |
| Archív – začať skôr o | o koľko minút skôr začať nahrávať reláciu (0–120) |
| Archív – nahrávať dlhšie o | o koľko minút dlhšie (0–240) |
| Preferované jazyky zvuku | ktorá zvuková stopa bude v súbore prvá, napr. `slk,ces,eng` |
| Sťahovanie – účty na sťahovanie | ďalšie účty IPTV len na sťahovanie – pozri časť **10a** |
| Priečinok výberov z Večernice | kam Večernica ukladá výbery na stiahnutie – predvolene **Videá\ORCHIDEA\Na stiahnutie** (časť **10b**) |
| Obnoviť zoznamy zo servera | zoznamy si program pamätá 12 hodín; toto ich stiahne hneď znova |

Token sa na obrazovke nikdy neukáže (len „uložený (zašifrovaný)“). Prázdne pole token zmaže.

## 10a. Účty na sťahovanie

Služba IPTV väčšinou dovolí **len jedno spojenie naraz**. Keď sťahuješ tým istým účtom, ktorým pozeráš (na
televízore alebo v krabičke), jedno z toho služba preruší. Preto si môžeš pridať **ďalší účet len na sťahovanie**
(aj od iného poskytovateľa, aj viac účtov).

1. **Nastavenia** → riadok **Sťahovanie – účty na sťahovanie** → **Enter**.
2. **Pridať účet na sťahovanie** → **Enter** → **Xtream Codes** → adresa servera, meno, heslo (ako pri prvom
   spustení). Program účet **overí** a uloží **zašifrovaný** (len pre teba, na tomto počítači). Na obrazovke uvidíš
   len meno účtu (**Účet A**, **Účet B** …) a **„aktívny do …“** – nikdy heslo.
3. **Enter** na účte → **Zmeniť údaje** · **Premenovať** · **Posunúť vyššie / nižšie** (poradie) · **Odstrániť**
   (program sa ešte opýta).
4. **Súbežné sťahovania – najviac** (Enter mení 1 až 5, predvolene 2): pri viacerých účtoch sa sťahuje naraz toľko
   súborov, koľko je účtov (každý iným účtom, **každý účet vždy len jedno spojenie**).

Ako to funguje:

- **Bez účtov na sťahovanie** sa sťahuje účtom na pozeranie, po jednom – ako doteraz.
- **S účtami** sa položka sťahuje **prvým účtom v poradí, na ktorom sa nájde**. Účet na tom istom serveri použije
  položku priamo; pri inom poskytovateľovi ju program nájde sám (film podľa názvu a roka, diel podľa seriálu, série
  a čísla, relácia podľa stanice s archívom). Keď sa položka na účte nenájde alebo účet súbor nedá, skúsi sa
  ďalší účet. Keď sa nenájde nikde, v Sťahovaní je pri nej dôvod (napr. „na účte na sťahovanie sa nenašiel“).
- Zoznamy na prezeranie (Živá TV, Filmy, Seriály) sú stále z účtu na pozeranie.
- V Sťahovaní je pri položke napísané, **ktorým účtom** ide (napr. „Účet B“).
- Rozpracované sťahovanie pokračuje **tým istým účtom**. Keď si ho medzitým odstránil alebo zmenil, program ponúkne
  **Pokračovať = začať znova** iným účtom.

## 10b. Výbery z Večernice (Na stiahnutie)

Večernica (TV program) vie relácie označiť **na stiahnutie**. Každý taký výber uloží ako nový súbor do priečinka
**Videá\ORCHIDEA\Na stiahnutie** – ORCHIDEA si ho vytvorí pri prvom spustení. Keď je v priečinku Videá jediný
taký priečinok, Večernica ho ponúkne sama – stačí potvrdiť.

- ORCHIDEA priečinok pozrie **pri spustení**, keď sa vrátiš do jej okna a keď otvoríš **Na stiahnutie**.
- Nové relácie pribudnú do **Na stiahnutie** (ako označené v TV programe): odvysielané hneď, budúce po odvysielaní.
- Tá istá relácia vo viacerých výberoch sa pridá **raz**. Súbory Večernice ORCHIDEA **nemení ani nemaže** – ak ich
  chceš upratať, zmaž ich sám.

## 11. Kde sú súbory

- Stiahnuté filmy a relácie: **Videá\ORCHIDEA** (dá sa zmeniť v Nastaveniach). Relácie a filmy sa uložia ako **MKV**
  so všetkými zvukovými stopami a titulkami (MPEG-TS, MKV, MP4 aj HLS so samostatnými stopami); bez zmeny len iné
  formáty (AVI …).
- Nastavenia programu, denník, obľúbené, zoznamy a obrázky: `%APPDATA%\ORCHIDEA\STAHOVAC` (do Prieskumníka napíš
  `%APPDATA%\ORCHIDEA\STAHOVAC` a Enter). Súbory `ucet.bin`, `ucty-stahovanie\*.bin` a `token-*.bin` sú zašifrované (účty, tokeny); `ucty-stahovanie.txt` má len
  poradie a mená účtov na sťahovanie; `navrh.txt` je návrh k stiahnutiu.

## 12. Šetrnosť k serveru

- Každý účet má **vždy len jedno spojenie**. Bez účtov na sťahovanie sa sťahuje jeden súbor naraz účtom na
  pozeranie – počas sťahovania nepozeraj tú istú službu na televízore (služba by jedno z nich odmietla), alebo si
  pridaj **účet na sťahovanie** (časť 10a).
- Zoznamy (kategórie, filmy, seriály, stanice, program) a obrázky si program pamätá na disku – druhé otvorenie je
  rýchle a bez zbytočných požiadaviek.

## 13. Čo robiť pri chybe

| Program napíše | Čo urobiť |
|---|---|
| Server odmietol prihlásenie | Skontroluj adresu, meno a heslo (Nastavenia → **Účet IPTV**). Over, či predplatné platí. |
| Spojenie so serverom zlyhalo | Skontroluj internet, skús o chvíľu znova. |
| Účet sa práve používa inde | Zastav prehrávanie na televízore alebo v inom prehrávači. |
| Sieť zlyhala aj po niekoľkých pokusoch | V Sťahovaní neskôr **Pokračovať**. |
| Súbor s týmto menom už existuje | Súbor je už stiahnutý – ak ho chceš znova, presuň ho alebo zmaž. |
| Zápis na disk zlyhal | Uvoľni miesto na disku alebo zmeň priečinok v Nastaveniach. |
| Obsah sa nedá uložiť | Server posiela formát, ktorý program ešte nevie – napíš vláknu A. |

Ak niečo nejde: pošli vláknu A **súbor `dennik.txt`** z `%APPDATA%\ORCHIDEA\STAHOVAC`. Sú v ňom len technické
údaje (druh, stav, počet bajtov a stôp) – **žiadne názvy, adresy ani heslá**.
