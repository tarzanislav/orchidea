# Hudobná hra Klaviatúra v LÝRE (H435) – návrh a plán

**Stav:** návrh, nič sa neprogramuje (25. 12. 2026). **Vlákno:** A (koordinácia), realizácia neskôr vo vlákne D (médiá, LÝRA).
**Zadanie vlastníka (25. 12., 5:00 – 5:04):** hra ako na edulo.eu („Vianočná klaviatúra“), ale prepracovanejšia; viac
žánrov (Vianoce, folklór, cigánske, rap …); grafika v štýle padajúcich nôt z videí, ešte lepšia; **viac štýlov
na výber**; cieľové skupiny **ZŠ 2. stupeň (10 – 15 r.), SŠ a špeciálne školy** (nie škôlkari); režim pre triedu
(vlastník je učiteľ); miesto: **LÝRA → záložka Hry → kategória Hudba**, skratka z LÝRA → Hudba.

Značky: **[F]** = zmeraný alebo overený fakt (so zdrojom), **[H]** = hypotéza / odhad, treba overiť meraním.

---

## 0. Zhrnutie v piatich bodoch

1. **Klaviatúra** je hra v sekcii **Hry v LÝRE** (spoločný herný rámec z H436). Hrá sa **USB klávesnicou ako
   klavírom** (presné, rýchle) alebo **ovládačom** (pomalšie; preto režim „nota čaká“ a kalibrácia oneskorenia).
2. **Šesť obrazových štýlov** na výber – padajúce noty (Dážď nôt), notová osnova (Partitúra), svietiaci kláves
   (Maják), dráha v perspektíve (Diaľnica), značky a tvary (Znaky), karaoke riadok (Spevník).
3. **Tri profily:** ZŠ 2. stupeň, SŠ, Špeciálna škola + **režim pre triedu** (učiteľ riadi, trieda sleduje TV).
   Učebné prvky sedia s učivom hudobnej výchovy SR aj ČR (kap. 9).
4. **Len voľné skladby:** ľudové piesne a diela autorov zomrelých pred viac než 70 rokmi, **vždy vo vlastnej
   úprave**, alebo vlastné pôvodné motívy a beaty. Navrhnutých **36 skladieb** (kap. 6).
5. **Chladný systém:** kreslí procesor (Mali-G31 ostáva uspaný), **30 snímok/s** predvolene, ťahy len v pásme
   hry, vlastná syntéza zvuku – odhad **pod 15 % jedného jadra** [H]. Prvý krok: voľný klavír + 5 skladieb +
   2 štýly (kap. 13).

---

## 1. Predloha a čo z nej (ne)berieme

Predloha (podľa opisu stránky edulo.eu): veľká klaviatúra, každý tón má farbu a značku, režimy *Voľný klavír*
a *Zahraj pieseň* (najprv vypočuť, potom padajú značky a značka čaká na ťuknutie), pieseň po častiach, stromček sa
rozsvecuje, bez textu.

- **Berieme len princíp** (farba + značka na tón, „nota čaká“, pieseň po častiach, odmena postupným rozsvietením).
- **Neberieme nič** z grafiky, kódu, textov ani zvukov predlohy ani z cudzích videí či programov s padajúcimi
  notami. Všetky obrázky, tvary, farby, zvuky a kód sú vlastné (zásada projektu).
- **Posun oproti predlohe:** cieľová skupina 10 – 18 rokov a špeciálne školy → skutočný rytmus, presnosť, mená
  tónov, notový zápis, akordy, žánre; zároveň plne prístupný režim bez časového tlaku.

---

## 2. Kam patrí – LÝRA, záložka Hry (rozhodnuté vlastníkom 5:04)

- **LÝRA → Hry → Hudba → Klaviatúra.** Žiadna nová dlaždica na Domove (posudok Fable varuje pred duplicitami;
  rovnako ako Rádiá sú len v LÝRE).
- **Skratka:** LÝRA → Hudba → položka „Zahrať si (Klaviatúra)“ otvorí tú istú hru – **nie kópiu**, len odkaz na
  tú istú obrazovku Hier.
- **Čo patrí do spoločného herného rámca (H436)** a Klaviatúra ho len používa:

| Do spoločného rámca (H436) | Ostáva v Klaviatúre |
|---|---|
| Obrazovky: výber hry, výber obsahu, nastavenia, pauza, výsledok | Hudobný stroj: syntéza, nástroje, ladenie |
| **Profily** ZŠ 2. st. / SŠ / Špeciálna škola (obťažnosť, tempo, pomôcky) | Šesť obrazových štýlov nôt (kap. 4) |
| **Skóre, hviezdičky, séria, rebríček** (len v krabičke, prezývky, vymazanie jedným tlačidlom) | Hodnotenie presnosti v čase (okná ±ms) |
| **Režim pre triedu** (učiteľ ovláda, telefón ako ovládací panel – H429) | Formát skladieb a knižnica skladieb |
| Prístupnosť: veľké písmo, kontrast, tvary namiesto farieb, **bezpečné svetlo** (kap. 10), ovládanie jedným tlačidlom | Kalibrácia oneskorenia zvuku a obrazu |
| Vstup: ovládač, USB klávesnica, (telefón) – jednotné udalosti | Mapovanie klávesnice na klavír |
| Tepelný rozpočet hry (snímky/s podľa `teplo::okolie`) | Témy pozadia podľa žánru |
| Pochvaly bez trestu, zvuky rozhrania bez prekvapení | |

Odporúčanie: rámec navrhnúť tak, aby **hodnotenie presnosti v čase** (perfektne/dobre/vedľa) bolo tiež
v rámci – využije ho aj rytmická alebo kvízová hra na čas (H436).

---

## 3. Ovládanie

### 3.1 USB klávesnica ako klavír (odporúčaný spôsob pre ZŠ 2. st. a SŠ)
- **Dva rady kláves** ako v hudobných programoch: rad **A S D F G H J K L** = biele klávesy (C D E F G A H c d),
  rad **W E · T Z U · O P** = čierne klávesy (Cis Dis · Fis Gis B · cis dis). Rozloženie slovenskej/českej
  klávesnice (QWERTZ: Z a Y sú prehodené) rieši vrstva `pohlad::klavesnica` podľa evdev kódu – **fyzická poloha
  klávesu, nie písmeno** [F: `pohlad/src/klavesnica/mod.rs` prekladá evdev kód].
- **Posun oktávy:** šípky ◀ ▶ alebo − / +. Voliteľne druhý manuál (rad Y X C V … / Q 2 3 …) pre dve ruky.
- USB HID klávesnica sa číta zvyčajne v intervale 1 – 10 ms [H: podľa intervalu z deskriptora zariadenia; zmerať].
- **Hudobná klávesnica (MIDI cez USB)** – neskôr; USB MIDI je trieda zariadenia so štandardnou správou Note On/Off,
  vlastný ovládač by bol malý [H]. Nie je v prvom kroku.

### 3.2 Ovládač z gauča
- **◀ ▶** výber klávesu, **OK** zahrá; **číslice 1 – 8** = stupnica C – c priamo (0 = pauza/opakovať);
  **farebné tlačidlá** = 4 akordy (napr. C, F, G, Ami) pre sprievod.
- **Dôležité obmedzenie [F/H]:** infračervený ovládač s protokolom NEC posiela celú správu ~**67,5 ms**
  (úvod 9 ms + medzera 4,5 ms + 32 bitov) a jadro ju spozná až po prijatí; opakovanie pri držaní je po ~108 ms.
  Ak ovládač X96 používa NEC (overiť **[H]**), znamená to **stále oneskorenie ~70 ms** a **neisté uvoľnenie
  klávesu**. Preto:
  - pri ovládači sa **dlhé noty „drž“ nehodnotia** podľa uvoľnenia, len podľa stlačenia;
  - stále oneskorenie sa **odčíta kalibráciou** (kap. 7.3) – pri NEC má každá správa rovnakú dĺžku (16 jednotiek
    a 16 núl), takže oneskorenie je stále a dá sa presne odčítať [H];
  - **ovládanie jedným tlačidlom** (kap. 8.3) je na ovládači ideálne.

### 3.3 Telefón (nápad, nie prvý krok)
- Stránka spoločníka v domácej sieti (H429) by mohla ukázať **učiteľský panel** (výber skladby, tempo, štart,
  odkrytie mien tónov). Telefón ako klávesnica pre hráča **neodporúčam** – Wi-Fi pridá premenlivé oneskorenie
  (desiatky ms) [H].

---

## 4. Šesť obrazových štýlov (prepínateľných v nastaveniach hry)

Spoločné pre všetky: tón má **farbu aj tvar** (pre farboslepých), mená tónov voliteľne, pozadie podľa témy (kap. 5),
nič nebliká (kap. 10). Pri každom: skupina, výkon/teplo (odhad [H]), prístupnosť.

### 4.1 Padajúce noty (Dážď nôt) – „piano roll“, hlavný štýl
- Zhora padajú **farebné pásy so zaoblenými rohmi; dĺžka pásu = trvanie noty**, šírka = šírka klávesu (čierne
  užšie). Keď pás dopadne na klaviatúru, kláves sa **rozžiari** (mäkká žiara z vopred pripraveného prechodu –
  nie rozmazávanie v každej snímke) a vyletí **niekoľko čiastočiek** (do 48 naraz).
- **Farby podľa voľby:** podľa ruky (pravá/ľavá), podľa hlasu (melódia/sprievod) alebo podľa tónu (12 farieb +
  12 tvarov). Na páse vždy **malý tvar** (kruh, štvorec, trojuholník …) a voliteľne meno tónu (C, D, E …).
- Vodorovná **čiara zásahu** tesne nad klaviatúrou; pred dopadom „tieň“ pásu na klávese (príprava).
- **Skupina:** ZŠ 2. st., SŠ. Špeciálna škola – s režimom „nota čaká“ a pomalým tempom.
- **Výkon:** stredný – pohybuje sa celé pásmo nôt (~60 % obrazovky). Trik: pásy sa posúvajú rovnomerne, takže
  pásmo sa môže **posunúť kopírovaním o Δy** a dokresliť len nový pruh hore (pozadie pásma je preto jednoliate,
  čo aj zlepšuje kontrast) [H]. Ešte lacnejšie: vysoký obrazový buffer a **posun začiatku čítania roviny KMS**
  (bez kopírovania) – závisí od roviny prekrytia na S905X3 [H, preskúmať].
- **Prístupnosť:** dobrá s tvarmi; pre slabozrakých široké pásy (zúžená klaviatúra, kap. 8.3).

### 4.2 Notová osnova s čiarou prehrávania (Partitúra) – učebný štýl
- Päťlinajková osnova (husľový kľúč, pri dvoch rukách aj basový), noty idú **sprava doľava** k zvislej čiare
  prehrávania; pod osnovou **akordové značky** (C, Ami, G7). Malá klaviatúra dole ukazuje, kde nota leží.
- Zápis podľa zvyklostí SR/ČR: **H** (nie B), **B** = H znížené, oktávy **c1, c2** (jednočiarkovaná …).
- **Skupina:** SŠ, ZŠ 2. st. na hodine HV (čítanie nôt – kap. 9).
- **Výkon:** nízky – posun len v páse osnovy (~25 % obrazovky); verzia „stránka“ (osnova stojí, posúva sa len čiara)
  je **najlacnejšia** [H].
- **Prístupnosť:** stredná (drobné prvky) – zväčšenie osnovy 1,5× / 2×, menej taktov na obrazovke.

### 4.3 Svietiaci kláves (Maják) – bez padania
- Nič nepadá; **rozsvieti sa kláves**, ktorý treba stlačiť (pokojná žiara + veľký tvar nad ním), ďalší kláves
  slabšie ako „nasleduje“. Čaká, kým hráč stlačí.
- **Skupina:** **špeciálna škola**, začiatočníci, ovládanie jedným tlačidlom.
- **Výkon:** **najnižší** – prekreslí sa len pri zmene (pri čakaní 0 snímok/s).
- **Prístupnosť:** najlepšia – žiadny pohyb, žiadny časový tlak, veľké prvky.

### 4.4 Dráha v perspektíve (Diaľnica) – rytmický štýl
- 4 – 6 dráh v perspektíve, značky letia **k hráčovi**; každá dráha = jeden úder (kopák, virbel, hi-hat, tlesk)
  alebo akord. Pre 25 klávesov klavíra by bola z gauča **nečitateľná** – preto **len pre rytmus, bicie a rap**.
- **Skupina:** SŠ, ZŠ 2. st. (rap/hip-hop, rock).
- **Výkon:** **najvyšší** – zmena mierky každej značky v každej snímke; obmedziť na 30 snímok/s a ~40 značiek [H].
- **Prístupnosť:** slabšia (rýchly pohyb do hĺbky) – v profile Špeciálna škola **vypnutý**.

### 4.5 Značky a tvary (Znaky) – najbližšie predlohe, ale vlastné
- Nad každým klávesom **vlastný symbol a farba**; zhora pomaly klesajú tie isté symboly (bez dĺžky noty). Sady
  symbolov podľa témy: geometrické tvary (všade), vianočné (hviezda, zvonček, sviečka …), folklórne ornamenty,
  hudobné (huslička, bubon …). Všetky nakreslené vlastnými vektormi vo `vzhlad`.
- **Skupina:** špeciálna škola, ZŠ 2. st. – úvod do hry.
- **Výkon:** nízky (málo prvkov, malé pásmo).
- **Prístupnosť:** veľmi dobrá – tvar nesie význam, farba len pomáha.

### 4.6 Karaoke riadok (Spevník)
- Riadok dole: **mená tónov** (C D E …) alebo solmizácia (do re mi), pod nimi **slabiky textu** – **len pri textoch
  vo verejnom vlastníctve** (ľudový text, básnik zomrelý pred 70+ rokmi); aktuálna slabika sa zvýrazní.
  Kombinuje sa s ľubovoľným štýlom 4.1 – 4.5.
- **Skupina:** ZŠ 2. st., režim pre triedu (spoločný spev s klavírom), rap (rytmizácia textu – kap. 6.6).
- **Výkon:** nízky. **Prístupnosť:** veľké písmo podľa stupnice TV.

**Predvolené štýly:** ZŠ 2. st. → Dážď nôt; SŠ → Dážď nôt (+ Partitúra na prepnutie); Špeciálna škola → Maják.

---

## 5. Témy pozadia podľa žánru

Pozadie sa nakreslí **raz** pri spustení skladby (statická vrstva); hýbu sa len noty a žiara.

| Žáner / téma | Pozadie (vlastné kresby) | Paleta |
|---|---|---|
| Vianoce | stromček, ktorý sa po častiach piesne rozsvecuje; sneh (pomaly, 1 – 2 px za snímku, alebo stojí) | tmavomodrá, zlatá |
| Folklór SK/CZ | ornamenty (vlastné, inšpirované výšivkou – nie kópia konkrétnej predlohy), drevený rám | červená, biela, čierna |
| Rómska a cigánska hudba | ohnisko, husle a cimbal ako siluety, teplé svetlo | jantárová, vínová |
| Klasika | koncertná sála, opona, svietniky | slonovinová, tmavočervená |
| Jazz/blues | nočný klub, neónové obrysy (bez blikania) | fialová, modrá |
| Rap/hip-hop | betónová stena s vlastnými „grafitmi“, reproduktory pulzujú **jemne** (pod hranicou zábleskov) | čierna, žltá, tyrkys |
| Rock/pop | pódium, reflektory (stále lúče, bez stroboskopu) | oranžová, čierna |
| Detské/ľudové (špeciálna škola) | pokojná lúka, veľké tvary | pastelové, vysoký kontrast nôt |

Témy používajú existujúci systém vzhľadu (`orchidea_vzhlad::tema`, výzdoba podľa obdobia – `tv/src/vianoce.rs`)
[F: v repozitári existuje `Vyzdoba` a vianočné obdobie]. **Pásmo nôt má vždy jednoliate tmavé pozadie** (kontrast
a lacný posun), téma je okolo neho.

---

## 6. Skladby – 36 návrhov (len voľné diela, vždy vlastná úprava)

### 6.1 Pravidlá autorského práva
- **Ochrana trvá 70 rokov po smrti autora** (EÚ, smernica 2006/116/ES; v SR zákon č. 185/2015 Z. z., v ČR
  č. 121/2000 Sb.) [F – všeobecne platné pravidlo EÚ; presné paragrafy overiť pred vydaním].
- **Ľudová melódia je voľná, ale konkrétna novodobá úprava, harmonizácia alebo preklad textu chránené byť môžu**
  (spracovanie je samostatné dielo) [F – princíp; konkrétne zbierky treba overiť]. Preto:
  - **každú úpravu robíme sami** z melódie (noty, akordy, sprievod) – nikdy neprepisujeme cudziu úpravu, zbierku
    ani nahrávku;
  - **texty** len ľudové alebo od autorov zomrelých pred 70+ rokmi; **preklady** (napr. slovenský text Tichej noci)
    nepoužívame, kým nie je overený prekladateľ → hra je predvolene **bez textu** (ako predloha);
  - pri každej skladbe v súbore pole **pôvod** a **prečo je voľná** (kap. 11).
- **Pozor – príklady chránených diel, ktoré sa zdajú ľudové:** „Gelem, gelem“ (rómska hymna; text Jarko Jovanović,
  †1985) → **nie**; úpravy ľudových piesní z rozhlasu a televízie, „House of the Rising Sun“ v známej úprave → **nie**.
- **Zákon o ľudovej tvorbe** (folklór ako zvláštny predmet ochrany) – v SR overiť, či zákon 185/2015 kladie na
  ľudovú tvorbu podmienky (napr. neskresľovanie) **[H – overiť]**.

### 6.2 Zoznam (profil: Z = ZŠ 2. st., S = SŠ, Š = špeciálna škola)

**Vianoce (koledy)**

| # | Skladba | Pôvod | Prečo voľná | Profil |
|---|---|---|---|---|
| 1 | Tichá noc | F. X. Gruber (†1863), J. Mohr (†1848) | autori zomreli pred 70+ r.; bez slovenského textu | Z S Š |
| 2 | Narodil sa Kristus Pán | stará česko-slovenská koleda (15. st.) | ľudová/starobylá | Z S Š |
| 3 | Nesiem vám noviny | slovenská ľudová | ľudová | Z Š |
| 4 | Pásli ovce valasi | slovenská ľudová | ľudová | Z Š |
| 5 | Půjdem spolu do Betléma | česká ľudová | ľudová | Z Š |
| 6 | Adeste fideles (Poďte, veriaci) | J. F. Wade (†1786) | autor zomrel pred 70+ r. | S |
| 7 | Jingle Bells | J. L. Pierpont (†1893) | autor zomrel pred 70+ r. | Z S |

**Folklór SK/CZ (pomalá úprava aj rýchla „čardášová“/rocková úprava)**

| # | Skladba | Pôvod | Prečo voľná | Profil |
|---|---|---|---|---|
| 8 | Tancuj, tancuj, vykrúcaj | slovenská ľudová | ľudová | Z S Š |
| 9 | Na kráľovej holi | slovenská ľudová | ľudová | Z S |
| 10 | Kopala studienku | slovenská ľudová | ľudová | Z Š |
| 11 | Kohútik jarabý | slovenská ľudová | ľudová | Š |
| 12 | Prší, prší | slovenská ľudová | ľudová | Š |
| 13 | Šla Nanynka do zelí | česká ľudová | ľudová | Z Š |
| 14 | Pec nám spadla | česká ľudová | ľudová | Š |

**Cigánska a rómska hudba**

| # | Skladba | Pôvod | Prečo voľná | Profil |
|---|---|---|---|---|
| 15 | Csárdás (Čardáš) | V. Monti (†1922) | autor zomrel pred 70+ r. | S |
| 16 | Uhorský tanec č. 5 | J. Brahms (†1897), predloha B. Kéler (†1882) | obaja zomreli pred 70+ r. | S |
| 17 | Uhorská rapsódia č. 2 (téma) | F. Liszt (†1886) | autor zomrel pred 70+ r. | S |
| 18 | Rómska ľudová pieseň – výber | z overenej ľudovej zbierky (každá jednotlivo) | **[H] overiť pôvod každej** | Z S |
| 19 | Vlastný motív „Cigánska stupnica“ | vlastná skladba (harmonická mollová so zvýšenou 4.) | vlastné dielo | Z S |

**Klasika**

| # | Skladba | Pôvod | Prečo voľná | Profil |
|---|---|---|---|---|
| 20 | Óda na radosť (9. symfónia) | L. van Beethoven (†1827) | 70+ r. | Z S Š |
| 21 | Pre Elišku (Für Elise) | L. van Beethoven | 70+ r. | Z S |
| 22 | Turecký pochod | W. A. Mozart (†1791) | 70+ r. | S |
| 23 | Malá nočná hudba (téma) | W. A. Mozart | 70+ r. | Z S |
| 24 | Menuet G dur | Ch. Petzold (†1733), Notový zošit A. M. Bachovej | 70+ r. | Z S |
| 25 | V sieni kráľa hôr | E. Grieg (†1907) | 70+ r. | Z S |
| 26 | Largo (Z Nového sveta) | A. Dvořák (†1904) | 70+ r. | S |
| 27 | Vltava (téma) | B. Smetana (†1884) | 70+ r. | Z S |
| 28 | Kankán | J. Offenbach (†1880) | 70+ r. | Z S |
| 29 | Kánon D (postup akordov) | J. Pachelbel (†1706) | 70+ r. | Z S |

**Jazz / blues / ragtime**

| # | Skladba | Pôvod | Prečo voľná | Profil |
|---|---|---|---|---|
| 30 | The Entertainer | S. Joplin (†1917) | 70+ r. | S |
| 31 | Maple Leaf Rag | S. Joplin | 70+ r. | S |
| 32 | 12-taktové blues – vlastné motívy | forma je voľná, motívy vlastné | vlastné dielo | Z S |

**Rap / hip-hop, rock / pop** (vlastné beaty; melódie z voľných diel vo vlastnej úprave)

| # | Skladba | Pôvod | Prečo voľná | Profil |
|---|---|---|---|---|
| 33 | Beat „Boom-bap 90“ + rytmizácia slabík | vlastný beat | vlastné dielo | Z S |
| 34 | Beat „Trap 140“ (polovičné tempo) | vlastný beat | vlastné dielo | S |
| 35 | Óda na radosť / Kánon D v hip-hop úprave | Beethoven, Pachelbel + vlastný beat | 70+ r. + vlastná úprava | Z S |
| 36 | Greensleeves / V sieni kráľa hôr – rock | anonym (16. st.), Grieg + vlastná úprava | 70+ r. + vlastná úprava | S |

### 6.3 Rap ako učebná hra – rytmizácia textu
Rap sa „hrá“ na Diaľnici (bicie) alebo ako **rytmizácia slabík**: na vlastný beat sa zobrazujú slabiky básne
v rytme (Spevník) a hráč ťuká rytmus. Texty len **voľné**: P. O. Hviezdoslav (†1921), J. Botto (†1881),
A. Sládkovič (†1872); K. H. Mácha (†1836), K. J. Erben (†1870). Priamo zodpovedá slovenskému učivu
„rytmizovanie nonsensových a básnických textov“ (kap. 9) [F].

---

## 7. Zvuk

### 7.1 Vlastný syntezátor (bez vzoriek z cudzích nahrávok)
| Nástroj | Metóda | Publikácia |
|---|---|---|
| Klavír | **aditívna syntéza** s neharmonickosťou tuhej struny f_n = n·f0·√(1 + B·n²), dvojstupňový útlm, úder podľa sily | H. Fletcher, *JASA* 36 (1964) – frekvencie tuhej struny klavíra |
| Gitara, cimbal, harfa | **Karplus–Strong** (oneskorovacia linka + priemerovanie) s rozšíreniami (ladenie zlomkovým oneskorením, tlmenie) | K. Karplus, A. Strong, *Computer Music Journal* 7(2), 1983; D. Jaffe, J. O. Smith, tamže |
| Elektrické piano, zvonce, syntezátor | **FM syntéza** (2 – 4 operátory) | J. Chowning, *J. Audio Eng. Soc.* 21(7), 1973 |
| Akordeón, organ | aditívna/subtraktívna, **dva jazýčky jemne rozladené** (chvenie „musette“) | vlastný návrh podľa akustiky jazýčka [H] |
| Syntezátorové basy, leady (rap, pop) | **subtraktívna** – oscilátory s obmedzeným pásmom (PolyBLEP) + filter | V. Välimäki, A. Huovilainen, *IEEE Signal Processing Magazine*, 2007 |
| Bicie | syntéza: kopák = sínus s klesajúcou výškou, virbel/hi-hat = šum + filter + obálka | vlastný návrh [H] |

- Polyfónia 16 hlasov, vzorkovanie 48 kHz (ako výstup HDMI), na konci **obmedzovač** (žiadne orezanie).
- **Ladenie:** rovnomerne temperované s voliteľným a1 = **440 Hz** (predvolené) alebo **432 Hz** (prepínač ako v H433).
  V syntéze je preladenie **presné a bez straty kvality** (mení sa len výpočet frekvencie, žiadne prevzorkovanie
  nahrávky). Bez akýchkoľvek zdravotných tvrdení – posúdenie patrí do H433.
- **Pre SŠ (učebné):** prepínač rovnomerné ↔ **čisté ladenie** – žiak počuje rozdiel tercie (pekná ukážka fyziky
  zvuku).

### 7.2 Hlasitosť
- Každý nástroj a sprievod sa **vopred** (nástrojom v CI) nastaví na rovnakú hlasitosť meranú podľa **ITU-R BS.1770**,
  cieľ **EBU R128: −23 LUFS, skutočná špička ≤ −1 dBTP**, aby prepnutie nástroja či skladby „neskočilo“ a hra bola
  rovnako hlasná ako ostatná LÝRA [F – normy; zladenie s LÝROU overiť].

### 7.3 Oneskorenie (latencia) – čo je realistické
- **Ideál pre hudobníka:** do **10 ms** s kolísaním do **1 ms** (Wessel & Wright, *Problems and Prospects for
  Intimate Musical Control of Computers*, NIME 2001 / CMJ 2002) [F]. **Cez HDMI do televízora je to
  nedosiahnuteľné** – televízor sám pridáva spracovanie zvuku a obrazu.
- **Rozpočet (odhad [H]):**

| Časť | USB klávesnica | Ovládač IR |
|---|---|---|
| vstup | 1 – 10 ms | ~70 ms (NEC) |
| výpočet + buffer ALSA (perióda 10 ms × 2 – 3) | 20 – 30 ms | 20 – 30 ms |
| televízor (zvuk cez HDMI) | 10 – 30 ms v hernom režime, 50 – 150 ms bežne | rovnako |
| **spolu** | **~30 – 70 ms** (herný režim) | **~100 – 250 ms** |

- **Cieľ < 50 ms je realistický len s USB klávesnicou a televízorom v hernom režime.** Pomôže:
  - **ALLM** (automatický režim nízkej latencie) – zdroj pošle televízoru signál a ten sa prepne do režimu s nízkym
    oneskorením; vypne sa, keď hra skončí [F: hdmi.org, ALLM]. Či to vie náš výstup HDMI na S905X3 a televízory
    používateľov – **[H] preskúmať** (vlákno B/C).
  - **Kalibrácia v hre** (raz za televízor, uloží sa): (a) obraz – ťukni v rytme blikajúcej (pomaly, bezpečne)
    čiarky; (b) zvuk – ťukni v rytme kliknutí. Hodnotenie a poloha padajúcich nôt sa posunú o zmerané hodnoty.
    Poloha nôt sa počíta z **hodín zvuku** (`PrudZvuku::meranie`), nie z časovača obrazu.
  - **Režimy „nota čaká“ a Maják** sú na oneskorenie necitlivé.
- **Chladný systém:** filmy používajú periódu 20 – 250 ms a buffer 0,4 – 1 s (málo prebúdzaní) [F: `lyra/zvuk`].
  Hra potrebuje **periódu ~10 ms (100 prerušení/s)** – **len počas hry**, po odchode z hry sa vráti nastavenie
  filmov. Kratšia perióda (5 ms) len ako voľba „Najnižšie oneskorenie“ [H: zmerať vplyv na teplo].

---

## 8. Profily, režimy a obťažnosť

### 8.1 Režimy hry
| Režim | Opis | Profily |
|---|---|---|
| **Voľná hra** | hranie na zvolený nástroj, voliteľne s rytmikou (metronóm, beat žánru) | všetky |
| **Zahraj skladbu – nota čaká** | nota čaká na správny kláves; bez časového tlaku | Š, Z (nácvik) |
| **Zahraj skladbu – v rytme** | presnosť: **Perfektne / Dobre / Vedľa**, séria, skóre, hviezdičky | Z, S |
| **Počúvaj a opakuj** | krabička zahrá motív (2 – 8 tónov), hráč zopakuje – sluchová analýza | všetky (dĺžka podľa profilu) |
| **Sprievod** | hráč hrá melódiu, krabička doplní basy a akordy v štýle žánru (podľa akordových značiek skladby) | Z, S |
| **Pozeraj ako video** | krabička sama prehrá skladbu s padajúcimi notami (ukážka, hodina HV, „šetrič“) | všetky |
| **Po častiach** | skladba rozdelená na časti (A, B, refrén); časť sa opakuje, kým sa nepodarí; potom spojenie | všetky |

### 8.2 Profily (súčasť spoločného rámca H436)
| | ZŠ 2. stupeň (10 – 15 r.) | SŠ | Špeciálna škola |
|---|---|---|---|
| Predvolený štýl | Dážď nôt + Znaky | Dážď nôt / Partitúra | Maják |
| Tempo | 60 – 100 % | 80 – 120 % | **20 – 100 %, nastaviteľné po 10 %** |
| Okná presnosti* | Perfektne ±60 ms, Dobre ±120 ms | Perfektne ±40 ms, Dobre ±90 ms | **bez hodnotenia času** |
| Pomôcky | mená tónov (C D E …), tvary | mená tónov voliteľne, **akordy, notová osnova** | tvary + farby, veľký kláves |
| Klaviatúra | 2 oktávy | 2 – 4 oktávy, dve ruky | **zúžená: 5 – 8 veľkých klávesov** |
| Skladby | koledy, folklór, klasika, rap (ľahké) | všetko, rýchle úpravy, Joplin, Monti | ľudové detské, koledy, Óda na radosť |
| Odmena | hviezdičky, séria | skóre, séria, rebríček | **len pochvala**, nikdy „chyba“ |
| Úrovne | Ľahká, Stredná | Stredná, Majster | jedna, bez tlaku |

\* po odčítaní kalibrácie; s ovládačom IR sa okná automaticky rozšíria o 50 % [H – doladiť meraním s deťmi].

### 8.3 Prístupnosť pre špeciálne školy
- **Bez časového tlaku** (nota čaká), **nastaviteľné tempo** od 20 %.
- **Veľké a kontrastné prvky**; zúžená klaviatúra (napr. len C D E F G, každý kláves 1/5 šírky obrazovky).
- **Farba + tvar** pre každý tón (12 dobre rozlíšiteľných farieb pre všetky typy farbosleposti neexistuje – preto
  tvar nesie význam vždy) [F – princíp WCAG 1.4.1 „farba nie je jediný prostriedok“].
- **Ovládanie jedným tlačidlom:** každé stlačenie OK (alebo ľubovoľného klávesu, veľkého tlačidla na USB) zahrá
  **ďalší tón piesne** v správnej výške; hráč určuje rytmus. Funguje aj pre motoricky obmedzených žiakov.
- **Žiadne blikanie** (kap. 10), **zvuk bez prekvapení** (žiadny „buzzer“ pri chybe, mäkké náhrady; nastaviteľná
  hlasitosť rozhrania oddelene od hudby).
- **Pochvala bez trestu:** chybný kláves zahrá tichšie a nota ostane čakať; na konci vždy pozitívne zhrnutie.
- **Predvídateľnosť:** rovnaké poradie obrazoviek, žiadne nečakané animácie; voliteľný „pokojný“ vzhľad (bez častíc).

### 8.4 Režim pre triedu (učiteľ)
- **Učiteľ ovláda** ovládačom alebo telefónom (učiteľský panel cez stránku v domácej sieti – H429): výber skladby,
  tempo, štart/pauza, **odkrytie/skrytie mien tónov**, opakovanie úseku.
- **Trieda sleduje TV:** veľké zobrazenie, štýl Partitúra alebo Dážď nôt; **Spevník** na spoločný spev.
- **Hudobný diktát:** krabička zahrá motív, žiaci píšu mená tónov na papier, učiteľ potom odkryje riešenie.
- **Súťaž družstiev:** dve družstvá striedavo (jedna USB klávesnica alebo dve), skóre družstiev – žiadne mená žiakov.
- **Súkromie:** rebríček len v krabičke, **prezývky alebo čísla družstiev**, nič sa neodosiela, vymazanie jedným
  tlačidlom (zásada „údaje von len so súhlasom“).
- Nápad „Triedny režim“ z posudku Fable 25. 12. – **tento dokument v repozitári nie je a v tejto relácii som ho
  nemohol prečítať**; zladenie urobí H436 (spoločný rámec).

---

## 9. Súlad s učivom hudobnej výchovy (SR, ČR)

**Slovensko** – Štátny vzdelávací program, Hudobná výchova, 3. cyklus (podľa bežného členenia 6. – 9. ročník –
priradenie ročníkov **[H]**), zdroj: [minedu.sk – Hudobná výchova, vzdelávací štandard](https://www.minedu.sk/data/att/8a4/28437.203643.pdf) [F]:
- výkonový štandard „**hrať na hudobnom nástroji v primeranom tempe, s dynamikou**“ → režim v rytme, sila úderu na
  USB/MIDI klávesnici;
- „**aktívne a vedome používať hudobné písmo**“; obsah „**hra podľa grafickej partitúry, klasickej notácie
  a akordických značiek**“ → štýly Znaky (grafická partitúra), **Partitúra** (klasická notácia), akordy;
- „**rytmizovanie nonsensových a básnických textov, rytmický viachlas**“ → rap s rytmizáciou básní (6.3), Diaľnica;
- „**inštrumentálne sprievody k piesňam**“ → režim Sprievod, akordy na farebných tlačidlách;
- slovenské a regionálne ľudové piesne, **štýlové znaky ľudovej, klasickej a populárnej hudby** → žánre a témy.

**Česko** – RVP ZV, Hudební výchova, 2. stupeň, zdroj: [RVP ZV (NPI ČR)](https://digitalizace.rvp.cz/files/k5-rvp-zv-se-zmenami.pdf) [F]:
- HV-9-1-03 „**vytváří a volí jednoduché doprovody, provádí jednoduché hudební improvizace**“ → Sprievod, Voľná hra;
- učivo „**nástrojová reprodukce melodií (motivků, témat, písní, jednoduchých skladeb)**“ a „**orientace v notovém
  záznamu**“ → Zahraj skladbu, Počúvaj a opakuj, Partitúra;
- **minimálna úroveň pre žiakov s podpornými opatreniami:** „**doprovází písně pomocí ostinata**“,
  „**interpretuje vybrané lidové a umělé písně**“ → v profile Špeciálna škola **režim Ostinato** (hráč opakuje
  jednoduchý vzor 1 – 2 tónov, krabička hrá pieseň) a ovládanie jedným tlačidlom.
- Modelový ŠVP NPI ČR 2025 (Hudební, taneční a dramatická výchova, 2. st.) zdôrazňuje rozvoj **rytmických schopností**,
  **tvořivý poslech** a „respektuje individuální … rozvoj každého žáka“ ([revize.rvp.cz](https://revize.rvp.cz/files/2025-tradicni-hud-tan-dram-vychova-2st.pdf)) [F].

Pre SŠ (gymnázium – hudobná výchova/umenie a kultúra) som osnovy neoveroval **[H]**; obsah SŠ (akordy, čisté
ladenie, štýlové obdobia, jazz) je rozšírenie ZŠ.

---

## 10. Bezpečné svetlo (epilepsia) – záväzné pre celý herný rámec

- **WCAG 2.3.1:** nič nesmie **blikať viac ako 3× za sekundu**, alebo záblesky musia byť pod hranicou. Záblesk =
  dvojica opačných zmien relatívneho jasu o **≥ 10 %** maxima (tmavší stav pod 0,80); hranica plochy = **25 %
  zorného poľa 10°**; zvlášť prísne pre **sýto červené** záblesky [F: [W3C – Understanding SC 2.3.1](https://www.w3.org/WAI/WCAG22/Understanding/three-flashes-or-below-threshold.html)].
  Pre televízny obraz (SDR/HDR) W3C odkazuje na **ITU-R BT.1702** [F].
- **Dôsledky pre Klaviatúru:**
  - žiara klávesu je **malá plocha** (jeden kláves ≪ 25 % poľa 10°) a **nábeh/útlm ≥ 150 ms** (nie skok jasu);
  - pri rýchlych skladbách (> 3 zásahy/s) sa žiara **nezhasína medzi zásahmi**, len mierne pulzuje (zmena jasu < 10 %);
  - **nikdy záblesk celej obrazovky**, žiadny stroboskop, žiadne sýtočervené záblesky (červená len ako stála farba);
  - reproduktory/pulz v téme rap a jazz: amplitúda jasu < 10 %;
  - kontrolu robí **vlastný nástroj v CI**: prejde vykreslené snímky ukážkovej skladby a spočíta záblesky podľa
    definície WCAG na každej ploche [H – návrh nástroja].
- V profile Špeciálna škola navyše **bez častíc** a **bez pohybu pozadia**.

---

## 11. Formát skladieb – odporúčanie

**Odporúčam: podmnožinu textovej notácie ABC 2.1** ([abcnotation.com, norma v2.1](https://abcnotation.com/wiki/abc:standard:v2.1))
ako zdrojový formát + **vlastný prevod zo SMF (MIDI 1.0)** len ako nástroj na PC/v CI.

- **Prečo ABC:** je to otvorená textová norma, **učiteľ ju vie čítať aj upraviť** v Poznámkovom bloku, má
  hlasy (V:), akordové značky ("C"), slabiky textu (w:), takt (M:), tempo (Q:), tóninu (K:). Vlastný parser
  podmnožiny je malý [H: ~1 500 riadkov Rust].
- **Naše doplnky** ako komentáre ABC (iné programy ich ignorujú):
  `%%orchidea-povod`, `%%orchidea-volne` (prečo je voľná), `%%orchidea-profil Z S Š`, `%%orchidea-cast A`,
  `%%orchidea-ruka P/L`, `%%orchidea-tema vianoce`, `%%orchidea-styl rap`.
- **SMF (Standard MIDI File)** ako hlavný formát **neodporúčam**: binárny, učiteľ ho neupraví, a súbory MIDI
  z internetu sú takmer vždy **cudzie úpravy** (riziko autorských práv). Prevod SMF → ABC ako nástroj (formát 0 a 1,
  Note On/Off, tempo, takt) príde neskôr pre vlastné nahrávky z MIDI klávesnice.
- **Kontroly v CI:** každá skladba má vyplnený pôvod a dôvod voľnosti, rozsah tónov sedí s profilom, žiadny text bez
  overeného autora.
- **Editor:** neskôr (krok 5) – nahrávanie z USB klávesnice do ABC priamo v hre, prípadne úprava na telefóne.

Príklad (ilustračný, vlastný zápis začiatku ľudovej piesne bez textu):
```
X:1
T:Tancuj, tancuj, vykrúcaj
%%orchidea-povod slovenská ľudová pieseň, vlastná úprava ORCHIDEA
%%orchidea-volne ľudová melódia; úprava vlastná
%%orchidea-profil Z S Š
M:2/4
L:1/8
Q:1/4=100
K:G
V:P
"G" d B d B | "D" c A c A | ...
```

---

## 12. Výkon a teplo (S905X3: 4× Cortex-A55, Mali-G31 MP2)

**Zásada:** kreslí **procesor** do plátna (ako Domov – `tv/src/kreslenie.rs`), grafický čip Mali (ovládač Panfrost)
ostáva **uspaný** (`runtime_status = suspended` – sleduje `domov_pokoj::citaj_gpu`) [F: kód v repozitári].
Prebudenie GPU pre jednoduché 2D tvary by stálo viac energie, než ušetrí [H]. GPU až vtedy, keď meranie ukáže
procesor nad ~25 % jedného jadra.

| Opatrenie | Prečo |
|---|---|
| **30 snímok/s predvolene**, 60 len voľba „Plynulé“, keď tepelný rozpočet dovolí; pri zahriatí 60 → 30 → 20 | posun pásov pri 30 snímkach so stálym rytmom snímok je plynulý; teplo ×½ |
| Statická vrstva (pozadie, klaviatúra) nakreslená **raz** | prekresľuje sa len pásmo nôt a žiara |
| Posun pásma **kopírovaním o Δy** (alebo posunom roviny KMS) | netreba prekresľovať všetky pásy |
| Žiara a čiastočky z **vopred pripravených obrázkov** (sprite), do 48 čiastočiek | žiadne rozmazávanie v každej snímke |
| Pásmo nôt voliteľne v **960×540** so zväčšením 2× (celé číslo) | 4× menej pixelov; ostré hrany pásov ostanú pekné [H – posúdiť oko] |
| Maják a Partitúra-stránka: **0 snímok/s pri čakaní** | prekreslí sa len pri zmene |
| Syntéza: 16 hlasov, Karplus–Strong a FM sú lacné | — |
| Perióda zvuku 10 ms **len počas hry** | mimo hry späť na nastavenie filmov |
| Napojenie na `teplo::okolie` (tepelný rozpočet) | rámec H436 zníži snímky a vypne čiastočky |

**Odhad záťaže [H – zmerať na krabičke č. 1 pri jednom TV]:**
- Dážď nôt 1080p, 30 snímok/s: posun ~1 920×650×4 B ≈ 5 MB za snímku ≈ **150 MB/s** kopírovania + dokreslenie
  pruhu a žiary → **~5 – 10 % jedného jadra**;
- Diaľnica: **~10 – 15 %** (mierka každej značky);
- Maják, Partitúra-stránka, Znaky: **pod 3 %**;
- syntéza 16 hlasov 48 kHz: **~2 – 5 %**;
- **spolu pod ~15 % jedného jadra** – oveľa menej ako softvérové dekódovanie videa; krabička by sa nemala ohrievať
  viac ako pri pozeraní obrázkov.

Meranie (budúca skúška): teplota čipu a takt pred hrou, po 10 a 30 min Dážď nôt 30/60 snímok/s, záťaž procesora,
stav GPU, počet prerušení zvukovej karty – zápis do `ZBER_MERANI` (nič nemazať).

---

## 13. Odhad rozsahu po krokoch

Rozsah v riadkoch vlastného kódu je odhad **[H]**; každý krok končí skúškou na krabičke č. 1.

| Krok | Obsah | Odhad |
|---|---|---|
| **1 – základ** | spoločný rámec (s H436): obrazovky, profily, vstup; **Voľná hra** – klavír (aditívny), 2 oktávy, USB klávesnica + ovládač; **Maják** a **Dážď nôt** (30 snímok/s); **nota čaká** + **v rytme** (1 úroveň); kalibrácia oneskorenia; bezpečné svetlo; formát ABC (podmnožina); **5 skladieb**: Tichá noc, Narodil sa Kristus Pán, Tancuj, tancuj, Óda na radosť, Kánon D | ~6 – 8 tis. riadkov, **Extra** |
| **2 – učebné** | **Partitúra**, mená tónov, akordy, **Počúvaj a opakuj**, **Po častiach**, Znaky, Spevník, rebríček, 15 skladieb | ~4 – 5 tis. |
| **3 – žánre a nástroje** | Karplus–Strong (gitara, cimbal), FM, akordeón, bicie; témy pozadia; **Diaľnica** + rap (rytmizácia textov); 30 skladieb | ~5 – 6 tis. |
| **4 – trieda a sprievod** | **Sprievod** v štýle žánru, **režim pre triedu** (učiteľský panel cez H429), súťaž družstiev, diktát, ostinato; 36+ skladieb, rýchle úpravy | ~4 tis. |
| **5 – tvorba** | nahrávanie a jednoduchý editor, prevod SMF → ABC (nástroj), USB MIDI klávesnica, čisté ladenie | ~3 tis. |

Poradie podľa hodnoty: krok 1 je hrateľný sám osebe (doma aj v triede); krok 2 prináša najviac pre hodiny HV.

---

## 14. Otvorené otázky (pre vlastníka, v súhrne)

1. **Prvých 5 skladieb** – súhlas so zoznamom v kroku 1 (3 vianočné/ľudové, 2 klasika)? [Odporúčané: áno.]
2. **Bez textov** predvolene (pre istotu autorských práv), texty len pri overených voľných? [Odporúčané: áno.]
3. **USB klávesnica** – má ju kamarát/škola k dispozícii? (S ovládačom sa hrá, ale v rytme menej presne.)
4. **Rómske ľudové piesne** – overíme každú jednotlivo z verejných zbierok; dovtedy Monti, Brahms, Liszt + vlastné
   motívy. [Odporúčané: áno.]

---

## 15. Zdroje

- W3C, *Understanding SC 2.3.1 Three Flashes or Below Threshold* (WCAG 2.2) – https://www.w3.org/WAI/WCAG22/Understanding/three-flashes-or-below-threshold.html
- ITU-R BT.1702 (citované cez W3C) – záblesky v televíznom obraze.
- HDMI Licensing, *Auto Low Latency Mode (ALLM)* – https://hdmi.org/spec21sub/autolowlatencymode
- D. Wessel, M. Wright, *Problems and Prospects for Intimate Musical Control of Computers*, NIME 2001 / CMJ 26(3) 2002 – https://arxiv.org/pdf/2010.01570
- K. Karplus, A. Strong, *Digital Synthesis of Plucked-String and Drum Timbres*, Computer Music Journal 7(2), 1983; prehľad J. O. Smith – https://ccrma.stanford.edu/~jos/pasp/Karplus_Strong_Algorithms.html
- J. Chowning, *The Synthesis of Complex Audio Spectra by Means of Frequency Modulation*, JAES 21(7), 1973.
- H. Fletcher, *Normal Vibration Frequencies of a Stiff Piano String*, JASA 36(1), 1964.
- V. Välimäki, A. Huovilainen, *Antialiasing Oscillators in Subtractive Synthesis*, IEEE Signal Processing Magazine 24(2), 2007.
- EBU R128 (−23 LUFS), ITU-R BS.1770 (meranie hlasitosti).
- MMA/AMEI, MIDI 1.0 a Standard MIDI Files; C. Walshaw, ABC notation standard v2.1 – https://abcnotation.com/wiki/abc:standard:v2.1 (stránku sa z tejto relácie nepodarilo otvoriť – overiť) [H]
- MŠVVaŠ SR, Štátny vzdelávací program – Hudobná výchova (štandard pre cykly) – https://www.minedu.sk/data/att/8a4/28437.203643.pdf
- MŠMT/NPI ČR, RVP ZV (Hudební výchova, 2. stupeň) – https://digitalizace.rvp.cz/files/k5-rvp-zv-se-zmenami.pdf
- NPI ČR, modelový ŠVP Hudební, taneční a dramatická výchova 2. st. (2025) – https://revize.rvp.cz/files/2025-tradicni-hud-tan-dram-vychova-2st.pdf
- Smernica 2006/116/ES (doba ochrany 70 rokov po smrti autora); zákon SR č. 185/2015 Z. z.; zákon ČR č. 121/2000 Sb.
