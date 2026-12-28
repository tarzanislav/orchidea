# ORCHIDEA pre Windows (návod)

Program **ORCHIDEA** je **klasická aplikácia Windows** (H486) vo vzhľade krabičky ORCHIDEA: vľavo panel sekcií
(**Živá TV · Filmy · Seriály · Archív · TV program · Na stiahnutie · Sťahovanie · Nastavenia**), hore pole
**Hľadať**, v strede obsah, dole stavový riadok. Ovláda sa **myšou** (klávesnica je doplnok). **Filmy**, **diely
seriálov** a **relácie z archívu TV** si vyberieš do **návrhu k stiahnutiu** a odtiaľ stiahneš do súborov vo svojom
počítači. Služba IPTV musí mať účet **Xtream Codes** (server, meno, heslo). **Príkazový riadok netreba.**

> Prehrávanie v tejto verzii ešte nie je (tlačidlo **Prehrať** je sivé) – príde s komplexným prehrávačom. Teraz sa
> sťahuje.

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
2. Ukáže sa okienko **Prihlásenie do IPTV** s tromi poliami: **Server**, **Meno**, **Heslo**.
3. Klikni do poľa **Server** a napíš adresu tak, ako ti ju dal poskytovateľ (napríklad `http://server:8080`), alebo
   ju **vlož** (skopíruj ju napríklad z e-mailu a v poli stlač **Ctrl+V**). Ak máš len dlhú adresu zoznamu
   (`…/get.php?username=…&password=…`), vlož ju celú do poľa Server – meno a heslo si program vezme z nej.
4. Klikni do poľa **Meno** (alebo **Tab**) a napíš meno, potom **Heslo** (ukazuje sa ako bodky – je to tak správne;
   heslo sa nedá skopírovať).
5. Klikni na **Prihlásiť** (alebo **Enter**). Program účet overí (na tlačidle je „Overujem …“). Keď je v poriadku,
   napíše **„Účet je overený a uložený“** a otvorí **Živú TV**. Údaje sa uložia **zašifrované** (Windows ich vie
   rozšifrovať len pre teba, na tomto počítači). Nabudúce sa už nepýta.
6. Ak server účet odmietne, okienko ostane a dole je dôvod – oprav meno alebo heslo a znova **Prihlásiť**.

## 3. Ovládanie

**Myš**

| Čo urobíš | Čo sa stane |
|---|---|
| prejdeš myšou | prvok sa len zvýrazní (nič sa nevyberie); nad ikonou sa po chvíli ukáže bublina s popisom |
| **klik** | vyberie sekciu, kategóriu, stanicu, film, riadok; stlačí tlačidlo |
| **dvojklik** | otvorí – film alebo seriál → detail, stanica s archívom → archív, hotové sťahovanie → priečinok |
| **pravé tlačidlo** | ponuka: Stiahnuť, Otvoriť detail / archív, Pridať do obľúbených, Kopírovať názov … |
| **koliesko** | plynulé rolovanie (nad kategóriami roluje kategórie, nad obsahom obsah); **Shift + koliesko** vodorovne |
| **posuvník** vpravo | ťahaním roluješ, klik vedľa úchopu = o stranu |
| pole na písanie | klik = kurzor, ťahanie = výber, dvojklik = slovo |

**Klávesnica**

| Kláves | Čo robí |
|---|---|
| **Tab** / **Shift+Tab** | na ďalší / predošlý prvok (rámik zamerania) |
| **šípky**, **Page Up / Down**, **Home / End** | pohyb vo vybranom zozname alebo mriežke |
| **Enter** | otvorí vybranú položku, stlačí zamerané tlačidlo, potvrdí okienko |
| **Esc** | späť (z detailu, archívu), zavrie okienko alebo ponuku, vymaže hľadanie |
| **Ctrl+F** | do poľa Hľadať |
| **F5** | obnoviť zoznamy zo servera |
| **F11** | celá obrazovka zapnúť / vypnúť |
| v poli | **Ctrl+A** všetko, **Ctrl+C / X / V** kopírovať / vystrihnúť / vložiť, **Shift+šípky** výber, **Backspace / Delete** |

Okno sa dá zväčšiť a zmenšiť ťahaním za okraj alebo tlačidlom Maximalizovať – obsah sa prispôsobí (v mriežke
filmov pribudnú stĺpce). Veľkosť písma sa riadi mierkou Windows (100 %, 125 %, 150 % …).

## 4. Panel sekcií a hľadanie

- **Živá TV** – stanice podľa kategórií (vľavo **Všetky stanice**, **Obľúbené**, **Naposledy pozreté** a kategórie
  služby). Pri stanici je logo, **program teraz** (s pásikom) a **potom**, štítok **Archív N d** a hviezdička
  (obľúbená).
- **Filmy**, **Seriály** – plagáty v mriežke; vľavo kategórie, **Obľúbené**, **Naposledy otvorené**.
- **Archív** – len stanice s archívom.
- **TV program** – stanice vedľa seba v **stĺpcoch**, relácie pod sebou; 30 dní dozadu a 7 dopredu (pozri bod 7).
- **Hľadať** (hore): písaním sa zoznam hneď zúži (stanice, filmy, seriály). Vo Filmoch a Seriáloch **Enter** hľadá aj
  na serveri – výsledky sú vľavo ako kategória **Hľadanie: „…“**.
- Vpravo hore **Obnoviť** (zoznamy zo servera) a **Účet IPTV** (otvorí Nastavenia).
- Dole stavový riadok: koľko sa sťahuje, čaká, je hotové a **voľné miesto** na disku priečinka sťahovania.

## 5. Ako stiahnuť film

1. Klikni na **Filmy**. Vľavo sú kategórie, vpravo plagáty.
2. **Dvojklik** na plagát – otvorí sa **detail** (rok, žáner, dĺžka, hodnotenie, popis, réžia, herci, zvuk).
3. Klikni na **Stiahnuť**. Rýchlejšie: **pravé tlačidlo** na plagát → **Stiahnuť** (bez detailu).
4. Dole sa ukáže **„Pridané do návrhu k stiahnutiu“**. Ešte sa nesťahuje – môžeš vyberať ďalšie filmy, diely
   a relácie. Stiahneš ich naraz v časti **Na stiahnutie** (pozri bod 8). Späť na plagáty: **Späť** alebo **Esc**.

## 6. Ako stiahnuť diel alebo celú sezónu

1. Klikni na **Seriály** → **dvojklik** na seriál (detail so sezónami a dielmi).
2. Pod údajmi sú štítky **Sezóna 1, Sezóna 2 …** – klikni na sezónu.
3. **Jeden diel:** tlačidlo **Stiahnuť** pri dieli.
4. **Viac dielov:** začiarkni políčka pri dieloch (alebo **Vybrať celú sezónu**) a klikni na **Stiahnuť vybrané (N)**.
   Všetky pôjdu do návrhu; sťahujú sa potom **po jednom** (služba dovolí len jedno spojenie).

**Formát súborov:** relácie a filmy sa uložia ako **MKV** so všetkými zvukovými stopami a titulkami – aj tie,
ktoré server dáva ako MPEG-TS, MKV alebo MP4 (prebalia sa bez prekódovania). Stopy dostanú zrozumiteľné mená (napr.
„Slovenčina – AC-3 5.1“, vynútené titulky „Forced“) a dlhšie záznamy kapitoly každých 5 minút (diely seriálov od
20 minút) – kvôli pretáčaniu. Iné formáty (napr. AVI) sa uložia **bez zmeny**.

**Archív a filmy v tvare HLS (H479):** keď server pošle zoznam HLS so samostatnými zvukovými stopami a titulkami
(tak to robí archív tvojej IPTV), stiahne sa video v najvyššej kvalite, **všetky zvukové stopy** (aj pôvodný zvuk
a zvukový opis pre nevidiacich) a **všetky titulky** – stále len jedným spojením, po kúskoch za sebou – a na konci sa
zlúčia do **jedného MKV**. Stopy, ktoré v návrhu odznačíš, sa vôbec nesťahujú. Prerušené sťahovanie pokračuje od
posledného celého kúska.

## 7. Ako stiahnuť reláciu, ktorá sa už vysielala

**Najrýchlejšie z TV programu:**

1. Klikni na **TV program**. Vľavo vyber kategóriu staníc (**Obľúbené** sa otvoria samy, ak nejaké máš), hore **deň**
   a časť dňa (Dopoludnia, Popoludní, Večer, V noci).
2. **Klikni na reláciu**, ktorá sa už vysielala – pridá sa do časti **Na stiahnutie** (ešte sa nesťahuje; ďalší klik ju
   odoberie). Môžeš ich pridať, koľko chceš.
3. V časti **Na stiahnutie** vidíš dĺžku a všetky zvuky a titulky. Nepotrebné odškrtni a daj **Stiahnuť** alebo
   **Stiahnuť všetko**. Priebeh je potom vidieť aj pri relácii v programe („sťahuje sa 43 %“, „stiahnuté“).
4. Klik na **budúcu** alebo bežiacu reláciu ju len označí; po odvysielaní ju nájdeš v časti **Na stiahnutie**.

- Stiahnuť sa dajú relácie s ikonou šípky. **Sivé** sa stiahnuť nedajú: stanica nemá archív alebo relácia už z neho
  vypadla (dôvod ukáže bublina nad reláciou).
- Koliesko posúva program, **Shift + koliesko** stanice.
- **História programu:** čo si raz videl, ostáva uložené natrvalo v počítači (`%APPDATA%\ORCHIDEA\STAHOVAC\historia-programu`),
  nič sa nemaže. Program obľúbených a už otvorených staníc s archívom sa dopĺňa sám, kým je ORCHIDEA zapnutá.
- **Ohľaduplnosť k serveru:** program sa pýta len na stanice, ktoré sú práve na obrazovke, na každú najviac raz za
  12 hodín. Keď server odpovie, že je zaneprázdnený, ORCHIDEA ho nechá 2 minúty až hodinu na pokoji.

**Z archívu stanice:**

1. V **Živej TV** alebo v **Archíve** dvojklik na stanicu so štítkom **Archív N d** (alebo klik na štítok).
2. Otvorí sa **archív stanice**: hore **dni** (dnes, včera, …), pod nimi **relácie dňa** s časom.
3. Pri relácii, ktorá už skončila, klikni na **Stiahnuť** (alebo dvojklik na reláciu) – pridá sa do návrhu (pri relácii
   sa ukáže **„v návrhu / sťahuje sa“**).
4. Nahráva sa o niekoľko minút **skôr** a **dlhšie** (program nie je presný) a výsledok sa **oreže** na čas relácie.
5. Relácia, ktorá **práve beží**, sa dá stiahnuť až po jej konci; staršia ako archív stanice („mimo archívu“) už nie.

Stanica bez archívu po dvojkliku len napíše, že živé vysielanie prehrá až komplexný prehrávač.

## 8. Na stiahnutie (návrh k stiahnutiu)

Klikni na **Na stiahnutie** (číslo pri sekcii = koľko položiek čaká). Je tu všetko, čo si vybral tlačidlom Stiahnuť.

- **Stiahnuť všetko** (vpravo hore): všetko pôjde do sťahovania (sťahuje sa po jednom).
- Pri položke: **Stopy** (rozbalí zvukové stopy a titulky so začiarknutím – odznačené sa nestiahnu), **Stiahnuť**
  (len táto) a kôš (**Odobrať**). Pravé tlačidlo na položke ponúkne to isté.
- Dole sú relácie z TV programu, ktoré **čakajú na odvysielanie**.
- Návrh sa pamätá aj po zatvorení okna.

## 9. Sťahovanie

Klikni na **Sťahovanie**. Tabuľka: **Názov** (pod ním cesta alebo stav), **Veľkosť**, **Priebeh** (pásik a %),
**Rýchlosť**, **Stav**. V titulku okna vidno percentá, aj keď si inde.

- Klikni na riadok a použi tlačidlá hore: **Pozastaviť** · **Pokračovať** (nadviaže, kde prestalo) · **Zrušiť** ·
  **Odobrať** (zo zoznamu, súbor ostane) · **Otvoriť priečinok** (Prieskumník so súborom). Sivé tlačidlo pre
  vybranú položku nejde. To isté ponúkne pravé tlačidlo na riadku; dvojklik na hotovú položku otvorí priečinok.
- Keď okno zatvoríš počas sťahovania, sťahovanie sa zastaví a **pri ďalšom spustení** je v zozname ako
  **pozastavené** – stačí **Pokračovať**.

## 10. Nastavenia

Klikni na **Nastavenia**. Pri každej voľbe je tlačidlo (**Zmeniť …**, **Prepnúť**, **Spravovať …**); hodnota sa
mení v okienku s poľom – **Uložiť** alebo **Zrušiť** (Esc).

| Voľba | Čo to je |
|---|---|
| Priečinok sťahovania | kam sa ukladá – predvolene **Videá\ORCHIDEA**; Zmeniť otvorí výber priečinka Windows |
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

1. **Nastavenia** → riadok **Sťahovanie – účty na sťahovanie** → **Spravovať …**.
2. Klikni na **Pridať účet na sťahovanie** → okienko s poľami Server, Meno, Heslo (ako pri prvom spustení) →
   **Overiť a uložiť**. Program účet **overí** a uloží **zašifrovaný** (len pre teba, na tomto počítači). Na obrazovke uvidíš
   len meno účtu (**Účet A**, **Účet B** …) a **„aktívny do …“** – nikdy heslo.
3. Klik na účet → **Zmeniť údaje** · **Premenovať** · **Posunúť vyššie / nižšie** (poradie) · **Odstrániť**
   (program sa ešte opýta).
4. **Súbežné sťahovania – najviac** (klik mení 1 až 5, predvolene 2): pri viacerých účtoch sa sťahuje naraz toľko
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
