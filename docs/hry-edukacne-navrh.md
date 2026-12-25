# Hry – návrh sekcie edukačných hier pre TV (H436)

Vlákno A, 25. 12. 2026. Podnet vlastníka (25. 12. 5:03): *„porozmýšľaj nad nejakými edukačnými hrami, sekcia hier
by tak mohla byť pekná“*. **Rozhodnutie vlastníka (5:04): Hry sú súčasťou prehrávača LÝRA** – záložky LÝRY
Rádiá · Hudba · Videá · Fotky · **Hry**, nie samostatná dlaždica na Domove.

Toto je **návrh a plán, nie kód**. Nič sa nezostavovalo. Značky: **[F]** = overený fakt (v repozitári alebo
v uvedenom zdroji), **[H]** = hypotéza alebo návrh, ktorý treba overiť alebo schváliť.

Cieľové skupiny: **ZŠ 2. stupeň** (11–15 rokov), **stredná škola**, **špeciálne školy**, rodina doma.
Súvisiace úlohy: H435 (hudobná hra Klaviatúra – padajúce noty), H429 (stránka krabičky – prenos z telefónu cez QR),
H430 (vesmírne zvuky), H421 (farebné tlačidlá ovládača), posudok Fable 25. 12. (Triedny režim, varovanie pred
duplicitami).

---

## 0. Zhrnutie v piatich bodoch

1. **15 nových hier + Klaviatúra (H435)** v siedmich kategóriách. Väčšina je postavená na tom istom „kvízovom
   jadre“ (otázka → odpoveď → vyhodnotenie), takže každá ďalšia hra je lacná.
2. **Pre triedu (triedny režim)**: učiteľ napíše vlastné otázky do obyčajného textového súboru (alebo na stránke
   krabičky), krabička ich ukazuje na TV, žiaci odpovedajú **telefónom alebo školským PC cez QR kód v miestnej
   sieti** – bez účtov, bez internetu, len prezývky, **nič sa o žiakoch neukladá**. Náhradný režim bez telefónov:
   tímy a učiteľ boduje farebnými tlačidlami.
3. **Miesto: LÝRA › Hry** – navrchu „Pokračovať“ (posledná hra) a „Obľúbené“, pod tým kategórie. Žiadna nová
   dlaždica na Domove (posudok Fable – bez duplicít).
4. **Spoločný herný rámec**: obrazovky, ovládanie (šípky/OK, číslice 1–4, farebné tlačidlá A–D), časovač, ktorý
   sa dá vypnúť, skóre, krátke zvuky, prístupnosť (bez blikania – WCAG 2.3.1, nastaviteľný čas – WCAG 2.2.1,
   farba nikdy nie je jediná informácia – WCAG 1.4.1) a **chladné vykresľovanie** (len po udalosti).
5. **Prvý balík**: rámec + **Kyberbezpečnosť** + **Rýchlopočty** + **Kde leží obec?** + **Robot na mriežke**.
   Údaje pre prvý balík systém už má alebo nie sú potrebné.

---

## 1. Čo systém už má – podklad pre hry

| Čo | Kde | Stav |
|---|---|---|
| Krajiny ISO 3166-1 (249 kódov + bývalé), mená cs/sk/en | `lokalizacia/src/krajiny.rs` | **[F]** |
| Kraje a obce SK a CZ so súradnicami (0,1° ≈ 10 km): SK 2 927 obcí v 8 krajoch, CZ 6 258 obcí v 14 krajoch; Wikidata (CC0) | `sklenik/klic/data/obce-sk-cz.tsv` (stĺpce `krajina kraj obec sirka dlzka`) | **[F]** |
| Kalendár mien cs/sk | `lokalizacia/src/meniny.rs` | **[F]** |
| Ročné obdobia a sviatky | `lokalizacia/src/kalendar.rs` | **[F]** |
| Kodér QR (ISO/IEC 18004, vlastný) | `formaty/src/qr.rs` | **[F]** |
| Otázka s tlačidlami na obrazovke | `tv/src/otazka.rs` | **[F]** |
| Zadanie textu ovládačom (klávesnica na obrazovke, USB klávesnica, SMS písanie číslicami) | `tv/src/zadanie.rs` | **[F]** |
| Téma Vysoký kontrast (text ≥ 7 : 1, WCAG AAA), farby symbolov ≥ 3 : 1 | `vzhlad/src/tema.rs`, `vzhlad/src/prvky_tv.rs` | **[F]** |
| Priestorový pohyb zamerania (funguje pri každej veľkosti písma) | `tv/src/navigacia.rs` | **[F]** |
| Klávesy ovládača: šípky, OK, Späť, Domov, Ponuka, CH+/CH−, číslice 0–9, znak, Zmaž | `tv/src/udalosti.rs` (`Kluc`) | **[F]**; farebné tlačidlá zatiaľ v `Kluc` nie sú – rieši H421 **[F]** |
| Miestny server HTTP v krabičke (stránka pre telefón) | v produkčnom kóde zatiaľ nie je (TcpListener len v skúškach) | **[F]** – pripravuje H429 |
| Hlavné mestá, vlajky, mapové obrysy | nie sú | **[F]** – treba doplniť (kap. 7) |
| Wi-Fi na X96 | vypnutá (R112), krabička je na kábli | **[F]** `docs/wifi-x96-vyskum.md` – dôležité pre triedny režim |
| Vesmírne zvuky | H430 (súbežne) | **[H]** |

---

## 2. Návrh hier

Spoločné pre všetky: ovládanie šípky + OK; odpovede A–D aj **číslicami 1–4** a **farebnými tlačidlami**
(červená A, zelená B, žltá C, modrá D – poradie na bežných ovládačoch **[H]**, H421 overí); každá odpoveď má aj
**písmeno a tvar** (A ●, B ▲, C ■, D ◆), aby farba nebola jedinou informáciou (WCAG 1.4.1, farbosleposť).
Profily obťažnosti (kap. 4.3): **Pokojné tempo · Základ · Pokročilé · Expert**.

Teplo: **N** = nízke (statická obrazovka, prekreslí sa len po stlačení), **S** = stredné (krátke prechody,
pruh času ≤ 2× za sekundu), **V** = vysoké (súvislý pohyb – len Klaviatúra).

### Prehľad

| # | Hra | Kategória | Skupiny | Predmet | Teplo | Údaje |
|---|---|---|---|---|---|---|
| 0 | Klaviatúra (H435) | Hudba | všetky | hudobná výchova | V | H435 |
| 1 | Hudobný sluch – intervaly a rytmus | Hudba | ZŠ2, SŠ, špec. | hudobná výchova | N–S | vlastný syntetizátor |
| 2 | Krajiny sveta – vlajky a hlavné mestá | Zemepis | ZŠ2, SŠ | geografia | N | krajiny [F] + nové |
| 3 | Kde leží obec? (mapa SK a CZ) | Zemepis | ZŠ2, SŠ, špec. (kraje) | geografia, vlastiveda | N | obce [F] |
| 4 | Rýchlopočty | Matematika | všetky | matematika | N–S | netreba |
| 5 | Zlomky a percentá | Matematika | ZŠ2, špec. | matematika | N | netreba |
| 6 | Odhadni! (číselná os, vzdialenosti) | Matematika | všetky | matematika, geografia | N | obce [F] |
| 7 | Pravopis – i/y, vybrané (vyjmenovaná) slová | Jazyky | ZŠ2, špec. | slovenčina / čeština | N | vlastné zoznamy |
| 8 | Slovné hry – Hádaj slovo, Osemsmerovka | Jazyky | všetky | jazyk, cudzí jazyk | N | vlastné + obce, mená |
| 9 | Pexeso s témami | Logika / pamäť | všetky (najmä špec.) | podľa témy | N | z ostatných hier |
| 10 | Hlavolamy – Sudoku, Mosty | Logika | ZŠ2, SŠ | matematika, informatika | N | generátor |
| 11 | Robot na mriežke (algoritmy) | Informatika | všetky | informatika | N–S | úrovne vlastné |
| 12 | Kyberbezpečnosť – Odhaľ podvod | Informatika | ZŠ2, SŠ, špec. | informatika | N | vlastné scenáre |
| 13 | Vesmír – planéty, Mesiac, zvuky | Veda | všetky | fyzika, geografia | N | fakty + H430 |
| 14 | Dopravné značky | Bezpečnosť | ZŠ2, špec. | dopravná výchova | N | vlastné kresby |
| 15 | Prvá pomoc – správny postup | Bezpečnosť | ZŠ2, SŠ, špec. | biológia, prierezová téma | N | odborná kontrola |

### 2.0 Klaviatúra (H435)
Navrhuje H435 (padajúce noty, viac štýlov, profily, režim pre triedu). Tu len: patrí do kategórie **Hudba**,
používa herný rámec (skóre, profily, rebríček, zámok) a ako jediná hra má súvislý pohyb – má vlastný strop
snímok a automatickú pauzu (kap. 5.6).

### 2.1 Hudobný sluch – intervaly a rytmus
- **Princíp:** krabička zahrá dva tóny (interval) alebo krátky rytmus; žiak vyberie odpoveď (vyšší/nižší,
  „rovnaké/rôzne“, názov intervalu, ktorý zápis rytmu zaznel). Vyššie úrovne: akord dur/mol, opakuj rytmus
  tlačidlom OK (hodnotí sa presnosť v milisekundách).
- **Ovládanie:** A–D; pri rytme OK v takte; Ponuka = zahrať znova.
- **Žiak sa naučí:** rozlíšiť výšku tónu, intervaly (malá/veľká tercia, kvinta, oktáva), dur/mol, rytmické
  hodnoty.
- **Špeciálne školy:** úroveň „vyšší – nižší“ s obrázkom (vták hore, medveď dole), bez času.
- **Prepojenie s Klaviatúrou:** ten istý vlastný syntetizátor tónov (H435), tón možno ukázať aj na klaviatúre.
- **Teplo:** N (zvuk je lacný, obrazovka statická); rytmická úloha S (krátky záblesk taktu – **nie blikanie**,
  ≤ 2 zmeny za sekundu, kap. 5.5).

### 2.2 Krajiny sveta – vlajky a hlavné mestá
- **Princíp:** kvíz – vlajka → krajina, krajina → hlavné mesto, krajina → svetadiel; úroveň Expert: napíš
  meno (klávesnica na obrazovke / USB).
- **Žiak sa naučí:** politická mapa sveta, hlavné mestá, svetadiely; v angličtine aj cudzojazyčné mená krajín.
- **Údaje:** mená a kódy **[F]** máme; **hlavné mestá a svetadiely** – nová dátová sada z Wikidata (CC0, vlastnosti
  P36 hlavné mesto, P30 svetadiel) rovnakým postupom ako obce (nástroj v CI, krabička nič nesťahuje) **[H]**.
  **Vlajky** – vlastné vektorové kresby podľa opisu (pruhy, kríže, kruhy, hviezdy); prvá várka ~80 jednoduchých
  vlajok, zložité štátne znaky zjednodušené alebo až neskôr **[H]**.
- **Teplo:** N.

### 2.3 Kde leží obec? (mapa Slovenska a Česka)
- **Princíp:** na TV je obrys SK alebo CZ s krajmi; hra napíše obec, žiak posúva zameriavač šípkami
  (krok sa zmenšuje – hrubý/jemný posun, OK potvrdí). Body podľa vzdialenosti v km (výpočet podľa veľkej
  kružnice, „haversine“). Ľahšie: vyber kraj (A–D) alebo klikni na kraj. Varianty: „krajské mestá“, „obce
  môjho kraja“, „rieky a pohoria“ (neskôr, nové údaje).
- **Žiak sa naučí:** kraje, krajské a okresné mestá, orientácia na mape, odhad vzdialenosti.
- **Údaje:** obce a kraje so súradnicami **[F]** (presnosť 0,1° ≈ 10 km – na hru stačí). **Obrys krajov**
  dvoma cestami **[H]**: (a) **odvodiť vlastným algoritmom z bodov obcí** (Voronoiho rozdelenie bodov podľa kraja
  orezané obálkou – žiadny nový zdroj, hranice budú približné), alebo (b) Natural Earth (verejné vlastníctvo,
  admin-1) – nový zdroj, treba súhlas vlastníka a zápis do `zdroje.json`. Odporúčam (a) pre prvý balík.
- **Špeciálne školy:** len kraje (8/14 veľkých plôch), krajské mestá, veľké písmo.
- **Teplo:** N (mapa je statické pozadie; prekreslí sa len okolie zameriavača).

### 2.4 Rýchlopočty
- **Princíp:** príklady (sčítanie až mocniny, násobilka, delenie so zvyškom, zaokrúhľovanie, poradie operácií,
  záporné čísla); odpoveď výberom A–D alebo napísaním číslicami ovládača. Režimy: „10 príkladov“, „na čas
  60 s“ (vypínateľné), „séria bez chyby“.
- **Žiak sa naučí:** pamäťové počítanie, automatizácia násobilky, odhad výsledku.
- **Generátor** – vlastný, s nastaviteľným rozsahom; zlé možnosti A–D sú „typické chyby“ (zabudnutý prenos,
  zámena operácie), aby kvíz učil, nie len hádal.
- **Špeciálne školy:** rozsah do 20/100, obrázkové počítadlo (bodky v desiatkach), bez času, bez mínusových
  bodov.
- **Teplo:** N; pri hre na čas S (pruh času).

### 2.5 Zlomky a percentá
- **Princíp:** porovnaj zlomky (koláč/obdĺžnik rozdelený na diely), krátenie, zlomok ↔ desatinné číslo ↔
  percento, „koľko je 30 % z 80“, zľavy v obchode.
- **Žiak sa naučí:** predstava zlomku, ekvivalentné zlomky, percentá v živote (zľava, DPH).
- **Teplo:** N (koláče sú jednoduché vektorové tvary).

### 2.6 Odhadni! (číselná os a vzdialenosti)
- **Princíp:** ukáž na číselnej osi, kde leží číslo (0–1, 0–100, 0–1 000 000, zlomky); odhadni vzdialenosť
  dvoch obcí vzdušnou čiarou (z našich súradníc); odhadni počet bodiek. Body podľa odchýlky v %.
- **Žiak sa naučí:** zmysel pre veľkosť čísel, mierka, odhad (na hodinách často chýba).
- **Teplo:** N.

### 2.7 Pravopis – i/y, vybrané (vyjmenované) slová
- **Princíp:** slovo alebo veta s medzerou („b_strý“, „m_slieť“) → vyber i/í/y/ý; úroveň Expert: celá veta
  (diktát čítaním – bez hlasu, žiak vidí vetu len chvíľu, potom ju opravuje). Česká verzia: vyjmenovaná
  slova, ě/je, s/z, mě/mně.
- **Žiak sa naučí:** vybrané slová a príbuzné slová, koncovky podľa vzorov (Pokročilé).
- **Obsah:** vlastné zoznamy a vlastné vety (nie z učebníc); kontrola podľa Pravidiel slovenského pravopisu
  (JÚĽŠ SAV) a Internetovej jazykovej príručky (ÚJČ AV ČR) – obe bezplatne online **[H – zdroje na overenie]**.
- **Špeciálne školy:** dve možnosti namiesto štyroch, obrázok k slovu, po chybe nápoveda (učenie bez chyby).
- **Teplo:** N.

### 2.8 Slovné hry – Hádaj slovo, Osemsmerovka
- **Hádaj slovo** (pravidlá ako „šibenica“, ale **nenásilne** – topí sa snehuliak / praskajú balóny):
  písmená cez klávesnicu na obrazovke, číslice ako SMS alebo USB klávesnicu. Témy: krajiny, obce kraja,
  mená z kalendára mien (údaje máme **[F]**), odborné pojmy z informatiky, anglické slovíčka.
- **Osemsmerovka:** mriežka písmen s diakritikou (vlastné písmo ju má **[F]**), hľadanie šípkami – OK na prvom
  a poslednom písmene. Tajnička na konci.
- **Žiak sa naučí:** pravopis, slovná zásoba, pozornosť; cudzí jazyk (slovíčka cs/sk/en – texty v troch
  jazykoch systém už používa).
- **Teplo:** N.

### 2.9 Pexeso s témami
- **Princíp:** otáčanie dvojíc; témy z ostatných hier: vlajka – krajina, značka – význam, slovo – preklad,
  planéta – údaj, zlomok – percento, nástroj – zvuk. Hra pre 1–4 hráčov (striedanie, farba hráča + meno).
- **Žiak sa naučí:** pamäť, spájanie pojmov; vhodné **najmä pre špeciálne školy** (4–8 dvojíc, veľké karty,
  bez času).
- **Pozor:** otočenie karty bez animácie alebo krátky prechod ≤ 300 ms (voľba „bez pohybu“).
- **Teplo:** N.

### 2.10 Hlavolamy – Sudoku a Mosty
- **Sudoku** 4×4, 6×6, 9×9; **Mosty** (ostrovy s číslom, spoj mostami – logika a grafy). Vlastný generátor
  s overením jednoznačnosti riešenia; nápoveda „ďalší logický krok“ s vysvetlením.
- **Žiak sa naučí:** logické vyvodzovanie, systematické skúšanie; Mosty = základ grafov (vrcholy, hrany,
  súvislosť).
- **Teplo:** N (generovanie hádanky je krátky výpočet raz za hru; 9×9 vopred pripravené balíky, aby sa slabá
  krabička nezahrievala **[H]**).

### 2.11 Robot na mriežke (základy algoritmov a programovania)
- **Princíp:** robot na mriežke má dôjsť k cieľu (zobrať predmety, obísť prekážky). Žiak skladá **program
  z príkazov** – ▲ krok, ◀ ▶ otoč, **opakuj N×**, neskôr **ak je pred tebou stena**, **procedúra**. Spusti →
  robot vykoná krok za krokom (pomaly, dá sa krokovať tlačidlom OK) → hľadanie a oprava chyby. Úrovne
  „nájdi chybu v hotovom programe“ a „najkratší program“ (počet príkazov).
- **Ovládanie:** šípky vkladajú príkazy, číslice = počet opakovaní, Zmaž, OK = spusti / ďalší krok.
- **Žiak sa naučí:** postupnosť, cyklus, podmienka, procedúra, ladenie, porovnanie riešení.
- **Súlad s osnovami:** ŠVP SR – okruh „Postupy, riešenie problémov, algoritmické myslenie“ (výkonový štandard
  napr. „Dokáže zapisovať a interpretovať postupy do formálneho zápisu“ a „Dokáže porovnať čas trvania rôznych
  riešení problému“) **[F – podľa školského vzdelávacieho programu zverejneného školou, zdroj nižšie]**;
  RVP ZV ČR – okruh „Algoritmizace a programování“, očakávané výstupy I-9-2-01 (vysvetlí postup), I-9-2-02
  (rozdelí problém na časti), I-9-2-03 (vyberie vhodný algoritmus), I-9-2-06 (overí správnosť, nájde a opraví
  chybu) **[F]**.
- **Inšpirácia (nič neprevzaté):** úlohy súťaže Bobor / iBobor (SK) a Bobřík informatiky (CZ) – úlohy majú
  vlastnú licenciu, **nepreberáme ich**, robíme vlastné.
- **Špeciálne školy:** len ▲ ◀ ▶, krátke dráhy, robot ukazuje „kam pôjde“ ešte pred spustením.
- **Teplo:** N–S (pohyb robota je krokový, nie plynulý; jeden krok = prekreslenie dvoch políčok).

### 2.12 Kyberbezpečnosť – Odhaľ podvod
- **Princíp:** tri hry v jednej:
  1. **Odhaľ podvod (phishing):** na TV je vymyslený e-mail, SMS alebo stránka; žiak šípkami označí
     podozrivé miesta (adresa odosielateľa, odkaz, naliehanie „do 24 hodín“, príloha .exe, pravopis, žiadosť
     o heslo). Body za každé nájdené miesto, vysvetlenie ku každému.
  2. **Silné heslo:** porovnaj dvojice hesiel – ktoré je bezpečnejšie a prečo (dĺžka, náhodné slová, opakované
     heslo, správca hesiel, dvojfaktorové overenie). Rady podľa NIST SP 800-63B (dĺžka pred zložitosťou, bez
     povinnej pravidelnej zmeny) **[F – norma; konkrétne znenie rád overí vlastník]**.
  3. **Súkromie a spam:** kvíz – čo zverejniť a čo nie, poloha na fotke, nastavenie súkromia, spam,
     antivírus, podvodné výhry, ransomvér, etika (autorské právo, kyberšikana – čo robiť a komu povedať).
- **Dôležité:** len **vymyslené firmy a mená** (žiadne skutočné banky ani kuriéri), odkazy nikam nevedú.
- **Žiak sa naučí:** rozpoznať podvod, zásady hesiel a súkromia, kam hlásiť (SK: národné centrum SK-CERT;
  CZ: NÚKIB) **[H – overiť aktuálne kontakty pred vydaním]**.
- **Súlad:** ŠVP SR – okruh „Informačná spoločnosť“: „Riziká technológií, vírusy, antivírusové programy. Zásady
  bezpečnosti.“, výkonový štandard „pozná spôsoby bezpečnosti na internete a ochrany počítača“ **[F – školský
  vzdelávací program, zdroj nižšie]**; RVP ZV ČR – okruh „Digitální technologie“, učivo „bezpečná práce
  s hesly a správce hesel“, výstup I-9-4-05 („minimalizoval riziko ztráty či zneužití dat“) **[F]**. Na SŠ
  rovnaké témy hlbšie – profil Expert.
- **Špeciálne školy:** úroveň „Smiem / nesmiem“ (dve veľké tlačidlá), krátke vety, obrázky.
- **Pre triedu:** ten istý obsah ide aj do triedneho režimu (kap. 3) a ako formát **Milionár** (stúpajúca
  náročnosť, pomoc 50 : 50).
- **Teplo:** N.

### 2.13 Vesmír – planéty, Mesiac, zvuky
- **Princíp:** zoraď planéty (od Slnka, podľa veľkosti, hmotnosti), „koľko by si vážil na Marse“, fáza Mesiaca
  dnes (systém fázu počíta – **[H]**, podľa zadania úlohy), **„Čo počuješ?“** – vesmírne zvuky z H430 (pozor:
  väčšina „vesmírnych zvukov“ sú **prevody meraní na zvuk** – hra to musí povedať pravdivo).
- **Žiak sa naučí:** slnečná sústava, gravitácia, mierka vzdialeností (Odhadni! na osi v miliónoch km).
- **Údaje:** fakty o planétach (napr. NASA Planetary Fact Sheet – verejné vlastníctvo USA) – fakty prepíšeme
  vlastnými slovami **[H]**.
- **Teplo:** N.

### 2.14 Dopravné značky
- **Princíp:** značka → význam; situácia na križovatke (kto má prednosť – schematický obrázok zhora); pre
  cyklistu a chodca.
- **Žiak sa naučí:** dopravná výchova (na ZŠ 2. st. prierezovo, príprava na cyklistický preukaz).
- **Údaje:** vlastné vektorové kresby podľa vyhlášky (SK: vyhláška MV SR č. 30/2020 Z. z.; CZ: vyhláška
  č. 294/2015 Sb.) – obe bezplatne na slov-lex.sk / e-sbirka.cz **[H – čísla vyhlášok overiť]**. Kreslíme sami.
- **Špeciálne školy:** najčastejších 20 značiek, tvar a farba + slovo.
- **Teplo:** N.

### 2.15 Prvá pomoc – správny postup
- **Princíp:** zoraď kroky (bezpečnosť → reakcia → volanie 112/155 → dýchanie → stláčanie hrudníka), kvíz
  situácií (krvácanie, popálenie, bezvedomie, dusenie), „čo poviem operátorovi“.
- **Žiak sa naučí:** postup podľa platných odporúčaní (Európska rada pre resuscitáciu – ERC).
- **Pravidlo:** obsah **pred vydaním skontroluje odborník** (zdravotník, lektor Červeného kríža) – bez kontroly
  sa hra nezverejní. Odporúčania ERC sa periodicky menia – vždy overiť aktuálnu verziu **[H]**.
- **Teplo:** N.

---

## 3. Pre triedu – triedny režim

### 3.1 Ako to vyzerá v triede
1. Učiteľ v LÝRE › Hry › **Pre triedu** vyberie sadu otázok a stlačí **Začať**.
2. Na TV sa ukáže **QR kód**, adresa (pre PC bez fotoaparátu) a **4-ciferný kód relácie**.
3. Žiaci načítajú QR telefónom (alebo otvoria adresu na školskom PC), napíšu **prezývku** → na TV pribúdajú
   prezývky a počet pripojených.
4. Učiteľ stlačí OK → otázka na TV; na telefóne **len 4 veľké tlačidlá** (A ● červená, B ▲ zelená, C ■ žltá,
   D ◆ modrá) – text otázky je na TV, aby sa pozeralo spolu dopredu.
5. Po čase (alebo keď odpovedia všetci / učiteľ stlačí OK): na TV **graf odpovedí** a správna odpoveď
   s vysvetlením; na telefóne „správne / nesprávne“ a vlastné body.
6. Po niekoľkých otázkach **poradie top 5** (len prezývky); úplné poradie si každý vidí na svojom telefóne
   (hodí sa, keď v triede nie je veľká obrazovka – žiak vidí stav na svojom zariadení).
7. **Koniec** → všetko sa zahodí (kap. 3.4).

Formáty: **Kvíz** (A–D), **Pravda / nepravda**, **Odhad čísla** (najbližší vyhráva), **Poradie** (zoraď 4
položky), **Milionár** (stúpajúca náročnosť, jednorazová pomoc 50 : 50), **Tímy** (žiaci v 2–4 tímoch, tím =
farba).

### 3.2 Odkiaľ sú otázky
- **Textový súbor na karte** `ORCHIDEA/HRY/KVIZY/*.txt` (UTF-8) – napíše sa v Poznámkovom bloku na hocijakom PC,
  bez špeciálneho programu. Návrh formátu **[H]**:

  ```
  # Kyberbezpečnosť – heslá
  ? Ktoré heslo je najbezpečnejšie?
  - 12345678
  + Tri-slony-pijú-čaj-pri-mori
  - Heslo2026
  - meno a dátum narodenia
  ! Dlhá veta z náhodných slov sa ťažko uhádne a ľahko zapamätá.
  * cas 30

  ? Banka vás e-mailom žiada o heslo. Je to v poriadku?
  = nepravda
  ! Banka nikdy nežiada heslo e-mailom ani telefonicky.
  ```
  `?` otázka, `+` správna, `-` nesprávna možnosť, `=` pravda/nepravda alebo číslo pri odhade, `!` vysvetlenie,
  `*` voľby (čas, body). Chyba v súbore → TV ukáže číslo riadka a čo je zle, ostatné otázky fungujú.
- **Zapisovač na PC** (projektový nástroj) – voliteľne ten istý formát s náhľadom **[H]**.
- **Stránka krabičky** (H429) – učiteľ otvorí na PC alebo telefóne adresu krabičky, po zadaní **učiteľského PIN**
  píše otázky do formulára; uloží sa do toho istého súboru na kartu **[H]**.
- **Hotové sady** v krabičke: obsah hier z kap. 2 (kyberbezpečnosť, zemepis, pravopis…) sa dá spustiť aj v
  triednom režime.
- Import z cudzích služieb nerobíme (formáty a podmienky sa menia, údaje by išli von).

### 3.3 Technika (zjednodušene)
- Krabička spustí **malý vlastný server HTTP iba v miestnej sieti** (ten istý, ktorý stavia H429 pre fotky
  a hudbu) – len počas triednej relácie; po skončení sa zavrie **[H]**.
- **Stránka pre telefón** je jedna malá stránka (HTML + vlastný krátky skript), **žiadne cudzie súbory, písma ani
  sledovanie, žiadne súbory cookie**; funguje v každom prehliadači (telefón, tablet, PC).
- Odpovede: telefón posiela krátke správy (napr. `POST /odpoved` s číslom otázky a voľbou), stav si pýta
  pravidelne raz za 1–2 s (jednoduché dopytovanie; WebSocket až keby bolo treba) **[H]**.
- Kód relácie v QR adrese + náhodný žetón hráča (vlastný generátor z balíka `kryptografia`) – cudzí sa nepripojí
  bez QR alebo kódu.
- Krabička prijíma len adresy zo súkromných rozsahov (RFC 1918, IPv6 ULA / link-local), najviac ~40 hráčov
  (čísla podľa merania **[H]**), obmedzenie počtu požiadaviek.
- V názve a texte stránky pre žiakov **nepoužívať slovo „hra“** (len názov aktivity, napr. „Kvíz – heslá“) –
  školské filtre môžu stránky označené ako hra blokovať **[H]**.
- Spojenie je obyčajné HTTP v miestnej sieti (nie HTTPS) – posiela sa len prezývka a A–D, nič citlivé.
  Na stránke to bude napísané **[H – vlastník rozhodne, či stačí]**.

**Problém siete v škole [F/H]:** X96 nemá zapnutú Wi-Fi – je na kábli **[F]**. Telefóny musia byť v tej istej
sieti. Školské Wi-Fi často oddeľuje zariadenia (izolácia klientov, sieť pre hostí) – vtedy sa telefón ku
krabičke nedostane **[H]**. Možnosti:
1. Krabička a telefóny v tej istej školskej sieti (overiť so správcom siete školy).
2. **Vlastný malý cestovný smerovač (router)** – krabička káblom, žiaci cez jeho Wi-Fi (jednoduchý krok:
   kúpiť, zapojiť, žiaci sa pripoja; internet netreba). Je to nákup zariadenia – rozhodne vlastník.
3. Neskôr: Raspberry Pi ako vlastný prístupový bod Wi-Fi (dnes SKLENÍK Wi-Fi na RPi vypína **[F]**) – ďaleká
  budúcnosť.
4. **Bez telefónov** (vždy funguje): režim **Tímy** – učiteľ dá otázku, tímy odpovedajú nahlas alebo kartičkou
   A–D, **učiteľ boduje farebnými tlačidlami** (červená = tím 1 …) alebo číslicami. Toto je v prvom balíku.

### 3.4 Súkromie a GDPR pri žiakoch
- **Bez účtov, bez e-mailov, bez mien** – len prezývka (najviac 12 znakov), ktorú si žiak vymyslí. Učiteľ vopred
  povie: „nepíšte skutočné meno“. Aj prezývka môže byť osobný údaj, ak sa dá priradiť k žiakovi – preto:
- **Všetko len v operačnej pamäti krabičky počas relácie.** Na kartu, do záznamov ani do zberu meraní
  (ZBER_MERANI) sa **nezapíše žiadna prezývka ani odpoveď konkrétneho žiaka**. Koniec relácie (alebo vypnutie)
  = údaje sú preč.
- Voliteľne (predvolene **vypnuté**) súhrn pre učiteľa **bez prezývok**: „otázka 3 – 62 % správne, najčastejšia
  chyba B“ – súhrnné čísla nie sú osobné údaje **[H]**.
- Nič nejde na internet – stránka nemá cudzie zdroje, krabička nič neposiela von.
- Učiteľ môže prezývku z TV **vyradiť** (nevhodná prezývka) ovládačom; voliteľný zoznam zakázaných slov.
- Záznamy (log) krabičky: len počty („relácia: 18 hráčov, 10 otázok“), nikdy prezývky – rovnaká zásada ako
  `Debug` bez textu poľa v `tv/src/zadanie.rs` **[F – existujúca zásada]**.
- Text pre rodičov / školu (krátke vyhlásenie, čo sa spracúva) pripravíme spolu s vlastníkom **[H]**; či škola
  potrebuje vlastný záznam o spracúvaní, posúdi škola (zodpovedná osoba) – nie sme právnici.

---

## 4. Štruktúra sekcie Hry v LÝRE

### 4.1 Miesto
**LÝRA › záložka Hry** (rozhodnutie vlastníka 5:04). Na Domove **žiadna nová dlaždica**. Jediná výnimka na
zváženie **[H]**: posledná rozohraná hra môže byť v existujúcom paneli **Pokračovať** na Domove ako jedna
položka (rovnaký mechanizmus ako film) – nie je to duplicita, ale skratka. Rozhodne vlastník.

### 4.2 Rozloženie záložky Hry
```
LÝRA:  Rádiá · Hudba · Videá · Fotky · [Hry]
┌──────────────────────────────────────────────────────────────┐
│ Pokračovať:  [Kde leží obec? – Žilinský kraj, 7/10]          │  ← posledná hra (1 OK = pokračuje)
│ Obľúbené:    [Robot]  [Rýchlopočty]  [Kyberbezpečnosť]  [+]  │  ← vlastný výber (Ponuka = pridať/odobrať)
│ Pre triedu:  [Spustiť kvíz]  [Tímy]  [Moje sady otázok]      │
│ Hudba · Jazyky · Matematika · Zemepis · Logika ·             │  ← kategórie (stĺpec kategórií ako inde)
│ Informatika · Veda a bezpečnosť                              │
└──────────────────────────────────────────────────────────────┘
```
- Kategórie: **Hudba** (Klaviatúra, Sluch) · **Jazyky** (Pravopis, Slovné hry) · **Matematika** (Rýchlopočty,
  Zlomky, Odhadni!) · **Zemepis** (Krajiny, Kde leží obec?) · **Logika** (Hlavolamy, Pexeso) · **Informatika**
  (Robot, Kyberbezpečnosť) · **Veda a bezpečnosť** (Vesmír, Dopravné značky, Prvá pomoc) · **Pre triedu**.
- Karta hry: názov, ikona (vlastná kresba), krátky opis, osobný rekord, profil.
- Hľadanie číslicami ako v ostatných zoznamoch (2 = a b c …) **[F – existujúce správanie zoznamov]**.

### 4.3 Profily obťažnosti
Neutrálne mená, **bez nápisu „špeciálna škola“ na obrazovke** (nestigmatizovať):

| Profil | Pre koho (odporúčanie) | Čo mení |
|---|---|---|
| **Pokojné tempo** | špeciálne školy, mladší, začiatočníci | bez času, 2–3 možnosti, veľké písmo, nápoveda po chybe, žiadne mínusové body, krátke vety |
| **Základ** | ZŠ 2. stupeň | 4 možnosti, čas voliteľný, bežné písmo |
| **Pokročilé** | ZŠ 8.–9. roč., SŠ | písanie odpovede, kratší čas, ťažšie úrovne |
| **Expert** | SŠ, súťaživí | všetko + séria bez chyby, rebríček |

Profil si vyberie hráč alebo ho **zamkne učiteľ/rodič**. Súlad so ŠVP pre žiakov s mentálnym postihnutím
(SK varianty A/B/C) a s RVP ZV s podpornými opatreniami / RVP ZŠ speciální (CZ) overí vlastník ako učiteľ **[H]**.

### 4.4 Učiteľský / rodičovský zámok
- **PIN (4 číslice)** v Nastaveniach (dnes systém zámok nemá **[F]**). Zamyká: zmenu profilu, mazanie rebríčka,
  **spustenie triedneho režimu** (otvorenie servera v sieti), úpravu sád otázok na stránke krabičky.
- Rodič navyše **pripomienka času** („hráš 45 minút – daj si prestávku“), nie tvrdé vypnutie **[H]**.

### 4.5 Rebríček – len miestny
- Hráči doma: **profily hráčov** = prezývka + vybraná ikona (orchidea, planéta…) – bez veku a mien.
- Rebríček top 10 na hru a profil v súbore na karte `ORCHIDEA/HRY/rebricek.txt` – nikdy na internet.
- Mazanie rebríčka a hráča (pod zámkom). V triednom režime sa **nezapisuje nič** (kap. 3.4).
- Okrem poradia aj **osobný pokrok** („dnes o 3 správne viac ako minule“) – motivuje aj slabších.

---

## 5. Spoločný herný rámec

Cieľ: nová kvízová hra = **dátový súbor + pár desiatok riadkov**, nie nová obrazovka.

### 5.1 Umiestnenie v kóde [H]
Nový modul `tv/src/hry/` (model + kreslenie ako ostatné obrazovky TV, nezávislé od hostiteľa) a hry ako
podmoduly; spoločné kúsky:
- `ramec` – stav hry: **Úvod → Kolo → Vyhodnotenie kola → Výsledok**, pauza, ukončenie Späť (s otázkou „Naozaj
  skončiť?“ – existuje `otazka.rs`).
- `kviz` – typy úloh: výber A–D, pravda/nepravda, číslo/odhad, poradie, napíš slovo, ukáž na ploche
  (mapa, os, mriežka). Jedno kreslenie pre všetky kvízové hry.
- `casovac` – čas kola: **vypnutý / normálny / ×2 / ×3** (WCAG 2.2.1); hostiteľ posiela tik len vtedy, keď
  časovač beží; pri pauze nič.
- `skore` – body, séria, osobný rekord, miestny rebríček.
- `zvuky` – 5 krátkych vlastných zvukov (správne, nesprávne, koniec, tik posledných 3 s, výhra) z vlastného
  syntetizátora (spoločný s H435); hlasitosť a **vypnutie zvukov**; žiadne posmešné zvuky pri chybe.
- `obsah` – čítanie sád otázok (formát kap. 3.2) aj vstavaných sád; chyby s číslom riadka.
- `pristupnost` – profil, veľkosť písma (existujúca stupnica), téma Vysoký kontrast **[F – existuje]**,
  „bez pohybu“, ovládanie jedným tlačidlom.
- `trieda` – relácia triedneho režimu (pamäť, prezývky, žetóny) – oddelené od siete; sieť rieši hostiteľ
  s balíkom `siet` (rovnaký vzor ako LÝRA S3: knižnica obrazoviek nerobí sieť) **[F – vzor z `tv/src/s3/mod.rs`]**.

### 5.2 Obrazovky (rovnaké pre všetky hry)
Úvod hry (pravidlá 3 vetami, voľba profilu, Štart) · Kolo (úloha hore, odpovede dole, body a pruh času
v rohu) · Vyhodnotenie (správne/nesprávne + **prečo**) · Výsledok (body, rekord, „Znova“, „Iná úroveň“, „Späť“).

### 5.3 Ovládanie
| Kláves | Význam vo všetkých hrách |
|---|---|
| šípky + OK | pohyb a výber (vždy funguje všetko len s nimi) |
| 1–4 / farebné A–D | priamy výber odpovede |
| Späť | pauza → ponuka (Pokračovať / Skončiť) |
| Ponuka | nápoveda / zahrať znova (zvuk) |
| CH+ / CH− | ďalšia / predošlá strana (v zoznamoch) |
| USB klávesnica, myš | písanie, klik (myš už obrazovky vedia čiastočne **[F]**) |
| telefón | v triednom režime; neskôr „spoločník v telefóne“ |

**Ovládanie jedným tlačidlom (switch access) [H]:** zameranie samo pomaly prechádza odpoveďami (rýchlosť
nastaviteľná, 1–4 s), OK vyberie – pre žiakov s telesným postihnutím; prechod je posun rámika, nie blikanie.

### 5.4 Skóre a motivácia
Body za správnosť, bonus za sériu (len Základ a vyššie), žiadne mínusové body v Pokojnom tempe; vysvetlenie po
každej odpovedi (učí aj chyba); hviezdičky za úroveň (1–3) namiesto známky.

### 5.5 Prístupnosť (záväzné pravidlá)
- **WCAG 2.3.1 – najviac 3 záblesky za sekundu**, radšej žiadne: žiadne blikanie, stroboskop, rýchle striedanie
  farieb; zvýraznenie správnej odpovede = trvalý rámik a ikona ✓.
- **WCAG 2.2.1** – čas sa dá vypnúť alebo predĺžiť (kap. 5.1).
- **WCAG 1.4.1** – farba nikdy sama: A ● / B ▲ / C ■ / D ◆ + písmeno.
- **WCAG 1.4.3 / 1.4.11** – kontrast textu ≥ 4,5 : 1 (v téme Vysoký kontrast 7 : 1), prvkov ≥ 3 : 1 **[F – témy
  to už spĺňajú]**.
- **WCAG 2.3.3 (AAA)** – voľba „bez pohybu“: žiadne prechody a animácie.
- Jednoduchý jazyk v Pokojnom tempe, krátke vety, obrázok pri slove.
- Čítanie nahlas (syntéza reči) systém nemá – **[H]** neskôr; zatiaľ zvukové nahrávky len pri hudobných hrách.

### 5.6 Chladné vykresľovanie (teplo)
- Ako zvyšok TV: **bez časovača v nečinnosti, prekreslí sa len zmenená oblasť** **[F – zásada `tv/src/lib.rs`]**.
- Pruh času: aktualizácia ≤ 2× za sekundu, len malý obdĺžnik.
- Pohyb robota, otočenie karty: krokovo, ≤ 300 ms, potom ticho.
- Klaviatúra (jediná súvislá animácia): strop snímok (napr. 30 za sekundu **[H]**), prekresľuje len pás s notami,
  **automatická pauza** po 30 s bez stlačenia, a meranie teploty počas hry (H435).
- Hra v nečinnosti 5 min → statická pauza; potom bežne šetrič obrazovky.
- **Kritérium prijatia [H]:** obrazovka hry v nečinnosti zaťaží procesor ako Domov v nečinnosti; počas
  kvízovej hry nárast teploty krabičky v rámci bežného prehliadania menu (zmerať zberom meraní na jednej
  krabičke, jeden televízor).
- Generovanie hádaniek (Sudoku 9×9, mapy krajov) **vopred** v CI alebo raz pri prvom spustení, uložiť na kartu.

---

## 6. Poradie a odhad rozsahu

Veľkosti: **S** ≈ 1 menšia úloha pomocníka, **M** ≈ 2–3, **L** ≈ 4+ (hrubý odhad **[H]**).

| Balík | Obsah | Rozsah | Závislosti |
|---|---|---|---|
| **1** | **Herný rámec** (5.1–5.6) + záložka Hry v LÝRE (Pokračovať, Obľúbené, kategórie) | L | farebné tlačidlá H421 (nie nutné – ide aj 1–4) |
| 1 | **Kyberbezpečnosť – Odhaľ podvod** (+ formát sád otázok zo súboru, tímy bez telefónov) | M | obsah: vlastník skontroluje otázky |
| 1 | **Rýchlopočty** | S | – |
| 1 | **Kde leží obec?** (kraje odvodené z bodov obcí) | M | údaje obcí [F] |
| 1 | **Robot na mriežke** | M | – |
| 2 | **Triedny režim s telefónmi** (QR, prezývky, graf, Milionár) | L | server H429, sieť v škole (3.3) |
| 2 | Pexeso, Pravopis | S + M | – |
| 3 | Krajiny – vlajky a hlavné mestá | M | nová sada (Wikidata CC0), kresby vlajok |
| 3 | Hlavolamy, Slovné hry, Odhadni!, Zlomky | M + M + S + S | – |
| 4 | Hudobný sluch (s Klaviatúrou H435), Vesmír (H430) | M + S | H435, H430 |
| 4 | Dopravné značky, Prvá pomoc | M + S | kresby; **odborná kontrola** prvej pomoci |

Prečo práve prvý balík: všetky štyri hry **nepotrebujú nové údaje ani sieť**, pokrývajú štyri predmety
(informatika, matematika, geografia, informatika/algoritmy), Kyberbezpečnosť a tímový režim sa dajú hneď použiť
na hodine a overia kvízové jadro, na ktorom stojí polovica ďalších hier.

Skúšky (pri programovaní): model každej hry testami (generátor príkladov – správny výsledok, jednoznačnosť
Sudoku, rozbor súboru otázok s chybami), dosiahnuteľnosť každého prvku zamerania (ako `tv/tests/domov.rs`),
meranie času kreslenia a teploty na jednej krabičke.

---

## 7. Údaje, licencie, zásady projektu

- **Vlastný kód, žiadne cudzie knižnice** – generátory, kreslenie máp, vlajok, značiek, zvukov vlastné.
- **Nové dátové sady** len bezplatné a s jasnou licenciou, sťahuje ich CI, krabička nič: hlavné mestá
  a svetadiely (Wikidata, CC0) **[H]**; obrys krajov – najprv vlastný výpočet z bodov obcí, Natural Earth
  (verejné vlastníctvo) len so súhlasom **[H]**. Každý nový zdroj do `zdroje.json`.
- **Obsah (otázky, vety, scenáre) píšeme vlastnými slovami**; fakty overujeme z bezplatných zdrojov (pravopisné
  príručky, vyhlášky, NASA, ERC); nič nekopírujeme z učebníc ani súťaží.
- **Súkromie**: nič von, žiadne údaje o žiakoch, prezývky len v pamäti (kap. 3.4).
- **Obrázky a snímky obrazovky od vlastníka** sa nikde neukladajú – platí aj pre vstavané sady otázok
  **[F – zásada projektu]**. Obrázky v hrách sú len vlastné vektorové kresby.

### Zdroje použité v návrhu
- RVP ZV ČR, Informatika (revízia 2021): <https://digitalizace.rvp.cz/files/informatika-2021.pdf> –
  okruhy Data, informace a modelování; Algoritmizace a programování; Informační systémy; Digitální technologie;
  výstupy I-9-2-01, -02, -03, -05, -06, I-9-4-05.
- Učebné osnovy informatiky pre 2. stupeň ZŠ podľa ŠVP (zverejnený školský vzdelávací program jednej ZŠ):
  <https://zsmargecany.edupage.org/files/UO_INF_5_9_SVP.pdf> – okruhy „Informácie okolo nás“, „Komunikácia
  prostredníctvom IKT“, „Postupy, riešenie problémov, algoritmické myslenie“, „Princípy fungovania IKT“,
  „Informačná spoločnosť“. **[H]** Aktuálne znenie štátneho programu (inovovaný ŠVP / nový ŠVP podľa reformy
  cyklov) môže okruhy pomenovať inak – overí vlastník ako učiteľ informatiky.
- WCAG 2.2 (W3C) – kritériá 1.4.1, 1.4.3, 1.4.11, 2.2.1, 2.3.1, 2.3.3.
- NIST SP 800-63B (digitálna identita – pravidlá hesiel).

---

## 8. Otázky pre vlastníka (všetky naraz)

1. **Prvý balík** – súhlasíte s výberom Kyberbezpečnosť + Rýchlopočty + Kde leží obec? + Robot (+ rámec
   a tímový režim bez telefónov)? Alebo chcete niektorú inú hru skôr?
2. **Panel Pokračovať na Domove** – smie tam byť posledná rozohraná hra (jedna položka), alebo hry len v LÝRE?
3. **Sieť v škole** – sú v škole telefóny a PC žiakov v tej istej sieti ako by bola krabička? Ak nie, je
   prijateľný nákup malého cestovného smerovača (router) pre triedny režim?
4. **Obsah na kontrolu** – otázky z kyberbezpečnosti a informatiky by ste skontrolovali vy; kto skontroluje
   prvú pomoc (školský zdravotník, lektor)?
5. **Nové údaje** – súhlasíte s novou sadou hlavných miest z Wikidata (CC0)? Natural Earth (obrysy) zatiaľ
   nepotrebujeme.
6. **Formát súboru s otázkami** (kap. 3.2) – vyhovuje písanie v Poznámkovom bloku, alebo radšej len cez stránku
   krabičky / Zapisovač?
