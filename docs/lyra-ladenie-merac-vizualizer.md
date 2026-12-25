# LÝRA – preladenie 440 → 432 Hz, merač v okne a vizualizér hudby (H433, výskum a návrh)

**Úloha:** vlastník 25. 12. 4:40 – hudbu preladiť do 432 Hz **„skutočne PROFESIONÁLNE“**, aby zlé preladenie
neuškodilo; do okna **merač**; **vizualizér hudby** ako mal Winamp; overiť **vedecky, zo zdrojov z celého sveta**.
Nadväzuje na `docs/lyra-radia-hudba-vyskum.md`, časť 10. Toto je **výskum a návrh – v ORCHIDEI sa nič
neprogramovalo ani nezostavovalo**.

**Značky:** **[F]** = fakt (zdroj s odkazom, výpočet alebo vlastné meranie – pri meraní je číslo pokusu),
**[H]** = hypotéza, odhad alebo návrh na overenie. Webové zdroje čítané 25. 12. 2026 (časť z uložených kópií).
**Pokusy** (časť 2.4) sú malé výpočty v Pythone s numpy na **umelých signáloch so známou pravdou** – slúžili
len ako rozhodca návrhu, nie sú kódom ORCHIDEY a nie sú v repozitári. **Nie sú to posluchové skúšky** – tie
ostávajú na krabičke s vlastníkom (časť 2.11).

---

## 0. Zhrnutie na jednu obrazovku

1. **Jedna odporúčaná metóda** [F – pokusy, H – posluch]: **fázový vokodér so zamknutím fáz** (identita fáz,
   Laroche a Dolson 1999) **+ prechodový režim pre údery + spoločné otočenie fáz pre oba kanály**, za ním
   **polyfázové prevzorkovanie** (okno Kaiser). Okno Hann **4096 vzoriek (85 ms), krok 1024 (75 % prekrytie)**.
   Všetky stavebné kamene sú z publikácií starých 20 a viac rokov.
2. **Namerané na umelých signáloch** [F – pokusy 1–8]: sínus 440 → **432,00000 Hz**, zvyšok (skreslenie + šum)
   **−119 dB**; akord −55 dB; cudzie čiary pri blízkych tónoch ≤ −52 dBc; bicie v tichu **bez predozveny**
   (−138 dB); rovnaká dĺžka na vzorku; pri pomere 1 je výstup **zhodný so vstupom**. Bežné riešenia vyšli horšie:
   časové lepenie WSOLA −20 až −30 dBc cudzích čiar pri blízkych tónoch, obyčajný fázový vokodér rozmazané údery.
3. **Súbory** (Moja hudba) netreba „vokodérovať“: **samotné prevzorkovanie** je najvernejšie (zvyšok −115 až
   −140 dB), skladba je len o 1,8 % pomalšia (4 min → +4,4 s). **Živé rádio** musí držať krok → vokodér.
4. **Oprava časti 10.4 pôvodného dokumentu** [F – aritmetika]: na zníženie tónu sa časová mierka **skracuje**
   (54/55) a prevzorkovaním sa naťahuje späť (55 výstupných vzoriek na 54 vstupných) – nie naopak.
5. **Presné ladenie:** nahrávky nie sú vždy v 440 Hz – v zbierke 3 336 skladieb (asi 300 CD) bol priemer
   **442,4 Hz** a len ~21 % malo 440 Hz [F – Lerch 2006]. Pevný posun by z 442 Hz urobil 434 Hz. Návrh:
   **zmerať ladenie a pomer nastaviť podľa neho** (432 / zmerané).
6. **„Nepoškodiť“:** zdravotné účinky 432 Hz **nie sú preukázané** – žiadne zdravotné sľuby. Technicky treba
   strážiť **špičky**: po spracovaní hlasnej orezanej nahrávky narástli o **+5,4 dB** (krajný prípad +8,6 dB)
   [F – pokus 4] → vyrovnanie hlasitosti + **obmedzovač skutočnej špičky −1 dBTP** + plynulé prechody.
7. **Merač v okne:** ladenie („Ladenie: 440,3 Hz → 432,0 Hz“, presnosť v pokuse **+1 až +1,5 centu ≈ 0,3 Hz**,
   údaj do 3 s), hlasitosť LUFS + skutočná špička (ITU-R BS.1770, EBU R 128), spektrum v 19 pásmach.
8. **Vizualizér:** kreslený procesorom do **malej roviny** (480 × 270, zväčší ju obvod obrazu) – menej dát
   z pamäte než plný Domov; 5 stupňov od zhasnutého obrazu po „pole tvarov“ ako MilkDrop; bezpečnosť podľa
   **ITU-R BT.1702** (záblesky).
9. **Náročnosť** [H – odhad na zmeranie]: preladenie ≈ **55 Mflop/s ≈ 6–10 % jedného jadra pri 1,0 GHz**
   (3–5 % pri 1,9 GHz), oneskorenie ≈ 115 ms, pamäť < 0,5 MB. **Plán:** L1–L11, preladenie s meračom ladenia
   ≈ 9–12 dní práce pomocníkov, okno merača a vizualizácie ≈ 4–5 dní (časť 6).

---

## 1. Čo presne sa má stať so zvukom

- **Posun** [F – výpočet]: 1200 · log₂(432/440) = **−31,77 centu**, pomer frekvencií **54/55** = 0,98182.
- **Ideál („pravda“):** ako keby hudobníci ladili na 432 Hz a zahrali to isté – **každá frekvencia × 54/55**,
  **časy úderov a tempo bez zmeny**. Formanty hlasu sa posunú s tónom o 1,8 % (to je pri zmene ladenia správne
  a nepočuteľné).
- **Dve cesty:**

| Cesta | Čo robí | Vernosť | Kde |
|---|---|---|---|
| **A – len prevzorkovanie** („pomalšia páska“) | 55 výstupných vzoriek na 54 vstupných; tón × 54/55, **dĺžka × 55/54** | najvyššia – zvyšok −115 až −140 dB [F – pokus 1] | **súbory** |
| **B – zmena výšky bez zmeny tempa** | skrátenie časovej mierky (TSM) na 54/55 + prevzorkovanie 55:54 | veľmi vysoká pri správnej metóde (časť 2) | **živé rádio**, voliteľne súbory |

- **Prečo rádio nemôže ísť cestou A** [F – výpočet + dokumentácia]: pomalšie hranie zaostáva o **66,7 s za
  hodinu**. Server Icecast poslucháča, ktorý zaostane o viac než `queue-size` (predvolene **512 kB**),
  odpojí ([dokumentácia Icecast 2.4](https://svn.xiph.org/websites/icecast.org/docs/icecast-2.4.0/config-file.html))
  – pri 128 kb/s po ~29 min, pri 320 kb/s po ~12 min [F – výpočet]. Dalo by sa prijímať naplno a ukladať si
  rozdiel v pamäti (pár MB), ale časové znamenie by meškalo (možnosť na neskôr, otázka 7).
- **Je zmena tempa o 1,8 % počuť?** [F] Najmenší postrehnuteľný rozdiel tempa je ~6 % pri jednom intervale,
  ~3 % pri šiestich, v najlepšom prípade ~1,5 % (Drake a Botte 1993,
  [Perception & Psychophysics 54:277](https://link.springer.com/article/10.3758/BF03205262)). Pre porovnanie:
  filmy v televízii PAL bežali o **4,16 % rýchlejšie** s tónom vyšším o takmer 71 centov
  ([576i](https://en.wikipedia.org/wiki/576i)) – naša zmena je menej než polovičná. [H] Bez priameho
  porovnania ju poslucháč nezbadá.

---

## 2. Preladenie profesionálne a vedecky

### 2.1 Oprava smeru oproti časti 10.4 [F – aritmetika]

Pôvodný text: „časová zmena mierky (TSM) o 55/54 + prevzorkovanie 54 : 55“. Prevzorkovanie, ktoré **znižuje**
tón, signál **predĺži** (55 vzoriek z 54). Aby dĺžka ostala, časová mierka sa musí najprv **skrátiť**:
**TSM s pomerom α = 54/55** (výstup kratší o 1,82 %), potom prevzorkovanie **55:54**. V reálnom čase to sedí:
vokodér spotrebuje 48 000 vzoriek/s, vydá 47 127, prevzorkovač z nich urobí 48 000.

### 2.2 Prehľad metód (svetová literatúra)

| Metóda | Princíp | Silné stránky | Slabiny | Zdroj (rok) | Patenty |
|---|---|---|---|---|---|
| **Prevzorkovanie** | zmena časovej osi, dolná priepusť sinc × okno | bez artefaktov | mení tempo | Crochiere a Rabiner 1983; Smith a Gossett 1984 [H – citácie z pamäti] | voľné |
| **OLA** | prekladanie okien s iným krokom | lacné; dobré na šum a údery pri krátkom okne | tóny: skoky fáz | Driedger a Müller 2016 (prehľad) [F] | voľné |
| **SOLA / WSOLA** | okno sa posunie tam, kde sa vlna najviac podobá | reč, jeden hlas; pri pomeroch blízko 1 sa veľká časť výstupu kopíruje priamo zo vstupu [F – Dorran 2005] | viachlasná hudba „kolíše“ (warbling), zdvojené údery [F – Driedger a Müller] | Roucos a Wilgus 1985; Verhelst a Roelands 1993 [H – z pamäti] | staré, voľné |
| **PSOLA / PICOLA** | lepenie po periódach hlasu | reč, sólový hlas | nie pre viachlas | Moulines a Charpentier 1990; Morita a Itakura 1986 (Japonsko) [H – z pamäti] | staré |
| **Klasický fázový vokodér** | STFT, každý kanál si drží vlastnú fázu | viachlasná hudba | „fázovosť“ (strata prítomnosti), rozmazané údery [F – L–D 1999] | Flanagan a Golden 1966; Portnoff 1976; Dolson 1986 [H – z pamäti] | voľné |
| **Zamknutie fáz – identita / škálované** | fázu šíri len vrchol, okolie sa otočí s ním | výrazne menej fázovosti; **o polovicu lacnejšie** (arkustangens len pre vrcholy) [F] | údery sa rozmazávajú aj pri pomeroch blízko 1 (klavír stráca „iskru“) [F] | [Laroche a Dolson, IEEE TSAP 7(3):323–332, 1999](https://seniordesign.cs.tcu.edu/1516Ribbit/resources/ImprovedPhaseVocoder.pdf) | US 6 549 884 (podaný 21. 9. 1999) **vypršal 2019** [F – [Google Patents](https://patents.google.com/patent/US6549884)] |
| **Obnovenie fázy pri úderoch** | pri prechodovom jave sa fáza vezme zo vstupu | ostré údery | treba spoľahlivo spoznať úder | Duxbury a kol. 2002 [H – z pamäti]; [Röbel, DAFx-2003](https://dafx.de/paper-archive/details/svqqbE0vLRFuz4BsmGhoDg) (po kanáloch, bez obmedzenia pomeru) [F]; [Ravelli, Sandler, Bello, DAFx-2005](https://dafx.de/paper-archive/details/GlFm60LnGeZI2JQrs-C2mg) (aj stereo) [F] | zverejnené ≥ 20 rokov |
| **Vystrihnutie úderu a vloženie originálu** | úder sa pred úpravou odstráni a potom vráti | ostré údery | – | Nagel a Walther 2009 [H – z pamäti] | **Fraunhofer US 9 230 558, priorita 10. 3. 2008, platí do ~2029** [F – [Google Patents](https://patents.google.com/patent/US9230558B2/en)] → **nepoužiť** |
| **Hybrid HPSS** | harmonická zložka → vokodér (okno 4096), úderová → OLA (okno 256); delenie mediánovými filtrami | pri α = 1,2: hodnotenie 3,85 z 5 (élastique 4,13; vokodér s identitou 2,89; WSOLA 2,44) [F] | spev (ani harmonický, ani úderový) horší než vokodér [F]; potrebuje výhľad do budúcich rámcov [H] | [Driedger, Müller, Ewert, IEEE SPL 2014](https://sebewert.github.io/publications_pdf/2014_DriedgerEM_TimeScaleModification_IEEE-SPL_AuthorVersion.pdf); Fitzgerald 2010; Ono a kol. 2008 (Japonsko) [H – posledné dve z pamäti] | [H] nepreverené |
| **Integrácia gradientu fázy („Phase Vocoder Done Right“)** | fáza sa skladá z derivácií v čase aj vo frekvencii podľa veľkosti (halda) | bez hľadania vrcholov a úderov; pri α = 1,5 hodnotené blízko élastique a IRCAM [F] | čisté tóny menej presné (pokus: sínus −36 dB, viď 2.4); 2× FFT | [Průša a Holighaus (Viedeň; Průša je z Brna)](https://ar5iv.arxiv.org/html/2202.07382) 2017 | [H] nepreverené, novšie než 20 rokov |
| **Nestacionárne okná (SELEBI)** | okno sa pri úderoch skracuje | ostrosť nábehu 74 vs. 61 bodov zo 100 pri 4× natiahnutí [F] | výpočtovo drahé – zníženie náročnosti autori nechávajú na neskôr [F] | [Akaishi, Holighaus, Yatabe, 日本音響学会 2026](https://web.tuat.ac.jp/~yatabe/papers/akaishi_2026_3.pdf) | nové |
| **Sínusové modely, neurónové siete** | rozklad na sínusy + šum; učené modely | veľké pomery | zložité, nedeterministické, drahé – nie pre chladnú krabičku [H] | McAulay a Quatieri 1986; Serra a Smith 1990 [H – z pamäti] | – |

**Čo hovoria prehľady o kvalite** [F]: v súbore 5 280 upravených nahrávok s 42 529 hodnoteniami sa kvalita
všetkých metód zlepšuje, keď sa pomer blíži k 1 (Roberts a Paliwal, JASA 2020,
[arXiv 2006.00848](https://arxiv.org/pdf/2006.00848)); časové metódy sú podľa Laroche a Dolsona dobré pri
pomeroch blízko 1 a jednom hlase, pre viachlasnú hudbu sú na tom horšie
([Dorran, Lawlor, Coyle 2005](https://mural.maynoothuniversity.ie/id/eprint/12736/1/BD_a%20hybrid.pdf)).
Japonská práca upozorňuje, že bežná miera „konzistencie“ rozmazané údery neodhalí, a navrhuje mieru z obálky
signálu ([Akaishi, Yamada, Yatabe 2023](https://web.tuat.ac.jp/~yatabe/papers/akaishi_2023_9.pdf)) – použil som
ju v pokusoch.

### 2.3 Čo znamená „malý posun“ (−31,77 centu) [F – výpočet, pokusy]

- Rámce sa oproti prirodzenej polohe posúvajú len o **19 vzoriek (0,4 ms) na krok**; celé okno „ujde“ o 76 vzoriek
  (1,6 ms). Preto si pri úderoch môžeme dovoliť **miestnu kópiu vlny** (prechodový režim, 2.5) – pri
  bežných pomeroch (1,2–2) by to nešlo. Všeobecné knižnice túto výhodu nevyužívajú.
- Naopak: malý posun **neznamená, že stačí čokoľvek**. WSOLA dalo aj pri 1,8 % pri blízkych tónoch cudzie čiary
  −20 až −30 dBc, na akorde zvyšok −14 dB a údery posunulo až o 10 ms [F – pokus 2].
- Zložky bližšie než ~35 Hz (pri okne 4096; v pokuse 20 Hz nerozlíšené, 40 Hz rozlíšené) vokodér nerozlíši
  a posunie ich **spolu**: rozdiel v Hz ostane, namiesto aby sa zmenšil o 1,8 %. Chyba slabšieho z dvoch tónov je najviac 32 · (1 − 1/r) centu (veľká tercia
  6,6, celý tón 3,5, poltón 1,8 centu) a týka sa len **hlbokých súzvukov** (veľké tercie pod ~130 Hz) [F – výpočet,
  potvrdené pokusom s oknom 2048]. [H] Nepočuteľné; zlepšenie = dlhšie okno pre basy (L3b).

### 2.4 Vlastné merania na umelých signáloch (rozhodca: numpy, 48 kHz, 6 s)

Signály: sínus, akord, tón s vibratom, „klavír“ (ostré nábehy + doznievanie), bicie, zmes, „reč“ (hlasivkové
impulzy + formanty), stereo. „Pravda“ = ten istý signál vyrobený s frekvenciami × 54/55.

**Pokus 1 – prevzorkovač** [F]:

| Návrh (Kaiser) | Zvlnenie 0–20 kHz | Útlm zrkadiel (≥ 28 kHz) | Zvyšok sínusu 1 / 10 / 19 kHz |
|---|---|---|---|
| 32 odbočiek na fázu, 96 dB | 0,15 dB | −98 dB | −104 / −105 / −104 dB |
| **48 odbočiek, 110 dB, medza 23 kHz** | **0,007 dB** | **−112 dB** | **−126 / −137 / −115 dB** |
| 64 odbočiek, 130 dB | 0,0001 dB | −132 dB | −141 / −142 / −141 dB |
| ľubovoľný pomer (442,4 → 432): 128 fáz × 64 odbočiek, lineárna interpolácia koeficientov | – | – | −131 / −108 / −97 dB (pri 256 fázach −131 / −120 / −109) |

Sínus 440 Hz vyšiel na 432,000000 Hz (odchýlka 10⁻⁷ Hz), dĺžka presne 55/54.

**Pokus 2 – metódy zmeny výšky bez zmeny tempa** [F] (menšie číslo = lepšie; „predozvena“ = energia 20 ms pred
úderom voči 20 ms po ňom):

| Metóda | Sínus: zvyšok | Akord 16 zložiek: zvyšok | Blízke tóny (Δ 20 / 40 Hz): cudzia čiara | Vibrato: kolísanie amplitúdy | Bicie v tichu: predozvena | Klavír > 6 kHz (vstup −29,4) | Zmes > 6 kHz (vstup −37,3) |
|---|---|---|---|---|---|---|---|
| klasický vokodér | −61 dB | −50 dB | −46 / −61 dBc | 3,2 dB | −3 dB | −2 dB | −5 dB |
| WSOLA (okno 2048, ±512) | −38 dB | −14 dB | −31 / −21 dBc | 0,005 dB | −183 dB, ale údery posunuté až o 10,8 ms | −14 dB | −34 dB |
| identita fáz (L–D 1999) | −119 dB | −55 dB | −59 / −53 dBc | 0,011 dB | −26 dB | −19 dB | −23 dB |
| identita + obnova fázy nových vrcholov | −119 dB | −55 dB | −59 / −53 dBc | 0,011 dB | −31 dB | −23 dB | −24 dB |
| **NÁVRH: identita + prechodový režim** | **−119 dB** | **−55 dB** | **−59 / −53 dBc** | **0,011 dB** | **−138 dB** | **−27 dB** | **−32 dB** |
| návrh s oknom 2048 | −105 dB | **−6 dB** (nerozlíši tóny 52 Hz od seba) | −58 / −72 dBc | 0,007 dB | −170 dB | −26 dB | −35 dB |
| návrh s oknom 8192 | −127 dB | −63 dB | −67 / −52 dBc | 0,002 dB (ale vibrato rozmazané, SC 0,08) | −105 dB | −29 dB | −34 dB |
| integrácia gradientu fázy (vlastný zápis podľa článku, FFT 2× okno) | −36 dB | – | – | – | – | – | – |

Ďalšie údaje návrhu [F]: frekvencie 55 Hz – 14 kHz presné na 10⁻⁵ centu; zvyšok sínusu je pri hlbokých tónoch
horší (55 Hz −63 dB, 110 Hz −88 dB, 220 Hz −105 dB, od 440 Hz −119 až −128 dB) – hranica rozlíšenia okna;
údery sú stále o ~1,5 ms neskôr (dá sa odpočítať) s rozptylom ±0,2 ms; dĺžka výstupu = dĺžka vstupu; **pri pomere 1 je výstup zhodný so vstupom**
(odchýlka 4·10⁻¹⁶); ustálený šum vyjde o **0,9 dB tichšie** a jeho spektrum po tretinách oktávy sedí na
−0,8 až +0,2 dB, bez čiar na frekvencii rámcov (pokus 8); „reč“: spektrálna konvergencia 0,08.

**Pokus 6 – nezávislý rozhodca** (FFmpeg 6.1 na pracovnom stroji: filter `rubberband` = knižnica Rubber Band
v režime reálneho času, `asetrate` + `atempo` = WSOLA; rovnaké signály a miery) [F]:

| | Sínus | Akord: zvyšok | Bicie: predozvena | Klavír > 6 kHz | Zmes > 6 kHz |
|---|---|---|---|---|---|
| **návrh** | −119 dB | −55 dB | −143 dB | −24 dB | −31 dB |
| Rubber Band, predvolené nastavenie | obálka klesá až o 10,6 dB, okamžitá frekvencia až 391 Hz (opakované výpadky fázy) | – | −22 dB | −10 dB | −16 dB |
| Rubber Band, `pitchq=quality:transients=smooth` | −62 dB | −14 dB | −15 dB | +2 dB | −5 dB |
| FFmpeg `atempo` | −41 dB (najlepšie sediaci sínus) | ≈ −4 dB ¹ | −185 dB, ale údery ±3,4 ms | −14 dB | −36 dB |

¹ `asetrate` berie len celé Hz (47 127), pomer je teda nepatrne iný – údaj je orientačný.

Poctivo: je to porovnanie na **umelých signáloch** a so staršou verziou stroja Rubber Band v FFmpegu –
nehovorí, ako dopadne posluch skutočnej hudby. Ukazuje však, že hotové nástroje nie sú stavané na taký malý
posun a že cieľ „čisté tóny aj ostré údery“ je splniteľný.

**Pokus 3 – stereo** [F]: odchýlka fázy medzi kanálmi (výstup proti vstupu, vážená energiou):

| Spracovanie | Odchýlka medzikanálovej fázy | Zložka v protifáze (3 kHz, amplitúda 0,150) |
|---|---|---|
| kanály nezávisle | **58,9°** (stereo obraz sa rozpadá) | 0,150 |
| spoločné otočenie, referencia Ľ + P | 2,0° | **0,014** (zložka takmer zmizne) |
| spoločné otočenie, hlasnejší kanál | 2,3° | 0,135 |
| **spoločné otočenie, súčin cez kanály** | **1,8°** | **0,150** |

**Pokus 4 – špičky** [F] (zmes zosilnená a tvrdo orezaná na 0 dBFS, ako hlasné nahrávky):

| Vstup | Len prevzorkovanie: vzorková / skutočná špička | Návrh: vzorková / skutočná špička |
|---|---|---|
| bez orezania | +0,4 / +0,4 dB | +0,2 / +0,4 dB |
| +6 dB, orezané 1,2 % vzoriek (vstup má skutočnú špičku +3,1 dBTP) | +1,9 / +2,5 dB | **+5,4 / +5,6 dB** |
| +12 dB, orezaných 17,6 % | +4,4 / +5,3 dB | **+8,6 / +9,1 dB** |
| obdĺžnik 0 dBFS | +2,0 / +2,1 dB | +3,4 / +3,6 dB |

Efektívna hodnota (hlasitosť) sa pritom nemení (−0,1 dB). Príčina: každá zmena fáz „rozbalí“ orezanú vlnu
(o špičkách medzi vzorkami pozri Nielsen a Lund, [AES 109, 2000](https://service-tcgroup.tcelectronic.com/media/Level_paper_AES109.pdf):
sínus 11 025 Hz až +3,0 dB, náhodná postupnosť ~+6 dB [F]).

### 2.5 Odporúčaná metóda – parametre

**Reťaz:** dekodér → **vokodér** (skrátenie α = cieľ / zdroj, predvolene 54/55) → **prevzorkovač** (zdroj / cieľ,
predvolene 55:54) → zisk → obmedzovač (časť 3).

**Vokodér – jeden rámec** (48 kHz; pri 44,1 kHz rovnaké počty vzoriek):

1. **Okno:** Hann, **N = 4096**, krok syntézy **Hs = 1024**; poloha analýzy p_m = zaokrúhli(m · Hs / α),
   krok Δa = p_m − p_{m−1} (1042 alebo 1043 vzoriek). Rovnaké okno pri syntéze, delenie súčtom štvorcov (1,5).
2. Pre každý **kanál FFT** k (jedna frekvenčná zložka): **spoločná amplitúda** A(k) = √(|X_Ľ(k)|² + |X_P(k)|²)
   a **spoločný prírastok fázy** medzi rámcami Δφ(k) = arg [X_Ľ(m,k) · X_Ľ*(m−1,k) + X_P(m,k) · X_P*(m−1,k)]
   – súčet cez ľavý a pravý zvukový kanál nezávisí od fázy medzi nimi (preto vyhral v pokuse 3).
3. **Vrcholy** [L–D 1999]: A(k) väčšie než dvaja susedia vľavo aj vpravo. **Oblasť vrcholu** siaha po
   najslabší kanál medzi susednými vrcholmi.
4. **Ustálený vrchol:** ω = Ω_k + princarg(Δφ − Ω_k · Δa) / Δa; otočenie θ ← θ − ω · (Δa − Hs).
   **Celá oblasť** dostane otočenie svojho vrcholu (identita fáz) – čistý tón tak ostane čistý aj s bočnými lalokmi.
5. **Nový vrchol** (úder alebo nástup tónu): A väčšie než **2× (6 dB)** porovnávacej hodnoty z predošlého rámca
   – tou je amplitúda vrcholu, ak kanál ležal v jeho laloku (±4 kanály; kĺzavý tón tak nie je „nový“), inak
   vlastná amplitúda kanála (úder v údolí medzi tónmi je „nový“).
6. **Prechodový režim** (vlastné spojenie známych postupov; [H] treba overiť posluchom): oblasť nového vrcholu
   dostane θ = 0 (fáza zo vstupu – Duxbury, Röbel) a ďalšie **4 rámce** sa jej kanály otáčajú **stredovou
   frekvenciou kanála**: θ(k) ← θ(k) − Ω_k · (Δa − Hs). To je čistý posun v čase – všetky rámce, v ktorých
   úder leží, ho položia **na to isté miesto**, bez odhadu frekvencie zo šumu. Potom sa oblasť vráti do kroku 4.
7. **Výstup:** Y(k) = X(k) · e^{jθ(k)} pre **ľavý aj pravý zvukový kanál rovnakým θ** → pomer hladín aj rozdiel
   fáz medzi nimi ostáva v každom kanáli FFT zachovaný.
8. **Vlastnosť na skúšku:** pri α = 1 je Δa = Hs, teda θ ≡ 0 a výstup = vstup.

V pokuse výsledok málo závisel od prahu (3–12 dB), šírky laloka (2–8) aj dĺžky držania (2–8 rámcov) [F – pokus,
klavír]. Okno 4096 je kompromis: 2048 nerozlíši súzvuky, 8192 rozmazáva vibrato a reč [F – pokus 2].

**Prevzorkovač:** dolná priepusť sinc × okno Kaiser (β ≈ 12,3 pre 120 dB), **128 fáz × 64 odbočiek**
s lineárnou interpoláciou medzi fázami (ľubovoľný pomer, zvyšok ≤ −97 dB do 19 kHz); medza 23 kHz pri 48 kHz
(pri 44,1 kHz 0,49 · fs [H]). Rozšírenie existujúceho `media/src/opus/prevzorkovanie.rs` (dnes len celé pomery).

**Vlastný kód:** FFT máme (`aac-dekoder/src/banka/fft.rs`, komplexná); treba doplniť reálnu FFT cez polovičnú
komplexnú. Fázy držať modulo 2π, sínusy z `jadro::matematika` – výsledok bitovo rovnaký na všetkých strojoch.

### 2.6 Stereo a fáza medzi kanálmi

Nezávislé spracovanie kanálov mení rozdiel fáz medzi nimi (v pokuse o 59° efektívne) – známy problém, riešený
napr. súčtom a rozdielom kanálov ([Roberts a Paliwal 2018](https://maxwell.ict.griffith.edu.au/spl/publications/papers/icspcs18_roberts_stereotsm.pdf);
Altoè, [Padova 2012](https://thesis.unipd.it/handle/20.500.12608/16470); Bonada 2000) [F]. Náš postup (krok 2
a 7) zachová vzťah kanálov **v každom kanáli FFT**; zmení sa len časový rozdiel o 1,8 % (0,25 ms → 0,255 ms)
[F – pokus 3], čo je hlboko pod rozlíšením sluchu [H]. Viac kanálov (5.1) rovnako – jeden spoločný θ.

### 2.7 Oneskorenie, náročnosť, teplo

| | Hodnota | Pôvod |
|---|---|---|
| **Oneskorenie** | okno 85 ms + krok 21 ms + prevzorkovač 0,7 ms + obmedzovač ~5 ms ≈ **115 ms** | [F – výpočet]; pri rádiu nevadí, film by potreboval posunúť obraz [H] |
| FFT (2 dopredné + 2 spätné reálne dĺžky 4096 na rámec, 46,9 rámca/s) | **23 Mflop/s** (počítané ako 2,5 · N · log₂N) | [F – výpočet] |
| okná, vrcholy, otočenia | ~7 Mflop/s | [H] |
| prevzorkovač (128 násobení na vzorku a kanál) | ~25 Mflop/s (presných 55 fáz bez interpolácie: 12) | [F – výpočet] |
| obmedzovač, váhový filter K, skutočná špička | ~8 Mflop/s | [H] |
| **Spolu** | **≈ 50–63 Mflop/s** | |
| **Podiel jadra Cortex-A55** | **≈ 6–10 % pri 1,0 GHz, 3–5 % pri 1,9 GHz** | [H] – z údajov nižšie |
| Pamäť | < 0,5 MB (okná, spektrá, tabuľka 33 kB) | [F – výpočet] |

Podklady odhadu [F]: Cortex-A55 vykoná najviac 2 skalárne operácie s plávajúcou čiarkou za takt (sčítanie,
násobenie aj násobenie so sčítaním, oneskorenie 4 takty), 128-bitové vektorové 1 za takt
([Arm, Cortex-A55 Software Optimization Guide](https://documentation-service.arm.com/static/5f1fe66bbb903e39c84d7d75));
merania FFT: Cortex-A9 pri 1,2 GHz 511 Mflop/s skalárne a 853–1059 s NEON (reálna FFT 4096), Cortex-A15 pri
2,3 GHz 1816 a 3914 ([pffft](https://chromium.googlesource.com/chromium/src.git/+/lkgr-android-internal/third_party/pffft/README.txt)).
[H] A55 pri 1,0 GHz ≈ 500–600 Mflop/s skalárne. Odhad „2–5 %“ z časti 10.4 bol pre menšie okno a bez
prevzorkovača a obmedzovača.

**Teplo** [F – kód, H – záver]: krabičku v pokoji zohrieva hlavne obraz, nie procesor (`sklenik/klic/src/kms.rs`;
denník 02 X96 13. 12.: 1,5 % procesora pri 1 GHz a predsa 58–60 °C, `takt_obrazu.rs`). Pár percent jedného jadra
navyše by malo byť v šume merania; rozhoduje **zhasnutý obraz**. Zmerať (L9).

### 2.8 Presné ladenie podľa merania [H – návrh]

Nahrávky nemajú jedno ladenie: orchestre v Chicagu a New Yorku 442 Hz, Berlín a Viedeň 443 Hz; v 3 336
skladbách priemer 442,38 Hz, smerodajná odchýlka 2,75 Hz, 95 % v rozsahu 439–448 Hz
([Lerch, ISMIR 2006](https://archives.ismir.net/ismir2006/paper/000115.pdf)) [F]. Návrh: **pomer = zmerané
ladenie / 432** (merač, časť 4.1). Kým meranie nie je spoľahlivé, platí 55/54; zmena pomeru počas skladby
najviac **1 cent za sekundu** (plynulo, nepočuteľne [H]); pri zdroji, ktorý už je v 432 Hz (±6 centov), sa prevod
vynechá. Ľubovoľný pomer zvláda prevzorkovač s interpoláciou (pokus 1).

### 2.9 Patenty a licencie [F – dátumy, H – právny záver]

Patent trvá 20 rokov od podania. Postupy návrhu boli **zverejnené pred rokom 2006**: klasický vokodér (1966,
1976), identita fáz (1999; patent vypršal 2019), obnova fázy pri úderoch (2002, 2003), stereo (2005), okno Kaiser
(1974). **Vyhnúť sa:** vystrihnutiu úderu z časového priebehu a vloženiu originálu (Fraunhofer, platí do ~2029)
– návrh nič nevystrihuje, mení len fázy v STFT. Nepreverené: HPSS-TSM (2014), integrácia gradientu fázy (2017).
Toto nie je právny posudok; pred zverejnením odporúčam krátku rešerš (otázka pre vlákno A).
Cudzie programy (FFmpeg, Rubber Band pod GPL) **len ako rozhodca v skúškach**, nič z nich sa nepreberá.

### 2.10 Hodnotenie kvality – čo sa dá použiť

| Nástroj | Na čo je | Použitie u nás |
|---|---|---|
| **PEAQ** – [ITU-R BS.1387-2 (2023)](https://www.itu.int/rec/R-REC-BS.1387-2-202305-I/en) | objektívny odhad kvality proti referencii | len tam, kde máme časovo zhodnú „pravdu“ (umelé signály); cudzí program ako rozhodca [H] |
| **ViSQOL v3** ([Chinen a kol. 2020](https://arxiv.org/abs/2004.09584)) | podobnosť spektrogramov, režim hudby 48 kHz | to isté [H] |
| **Miera pre zmenu časovej mierky** ([Roberts a Paliwal 2021](https://arxiv.org/abs/2006.06153)) | príznaky PEAQ + 9 vlastných, korelácia s posluchom 0,865 [F] | nemáme vlastnú implementáciu – len inšpirácia |
| **Spektrálna konvergencia, zvyšok po sínusoch, miera obálky** | vlastné jednoduché miery | **hlavné** – pokusy 1–8, prenesú sa do skúšok v Ruste |
| **MUSHRA** – [ITU-R BS.1534-3](https://www.itu.int/dms_pubrec/itu-r/rec/bs/R-REC-BS.1534-3-201510-I!!PDF-E.pdf) | posluch viacerých verzií so skrytou referenciou, panel poslucháčov | máme jedného poslucháča → zjednodušené porovnanie dvojíc naslepo |

### 2.11 Plán overenia (skúšky s prahmi)

| Skúška | Prah (návrh) | Namerané v pokuse |
|---|---|---|
| sínus 440 Hz → 432 Hz | odchýlka **≤ 0,05 Hz** | 0,00001 Hz |
| sínus 1 kHz: skreslenie + šum (zvyšok) | ≤ −90 dB | −126 dB (dvojitá presnosť) |
| akord 16 zložiek: zvyšok, amplitúdy | ≤ −50 dB, ±0,05 dB | −55 dB, −0,005 dB |
| dva blízke tóny: cudzie čiary | ≤ −50 dBc | −52,5 dBc |
| tón s vibratom: kolísanie amplitúdy | ≤ 0,05 dB | 0,011 dB |
| bicie v tichu: predozvena | ≤ −90 dB | −138 dB |
| zmes: predozvena nad 6 kHz | najviac o 8 dB horšia než vstup | o 5,1 dB |
| poloha úderov | rozptyl ≤ 0,5 ms | ±0,2 ms |
| dĺžka; pomer 1 | rovnaký počet vzoriek; výstup = vstup | splnené |
| stereo: fáza medzi kanálmi; zložka v protifáze | ≤ 3°; ±0,1 dB | 1,8°; 0,00 dB |
| hlasitosť pred a po | rozdiel ≤ 0,5 LU | −0,06 až −0,9 dB (šum) |
| špička po obmedzovači (aj orezaný vstup +12 dB) | **≤ −1 dBTP vždy** | – (L4) |
| zapnutie, vypnutie, prepnutie stanice | žiadny skok: obálka plynulá, žiadne NaN | – (L4) |
| 6 hodín v kuse | presnosť ako na začiatku | – (L3) |
| odtlačok BLAKE3 výstupu | rovnaký na x86-64 aj ARM | – (L3) |
| proti rozhodcovi (FFmpeg `rubberband`, `atempo`, `ebur128`) | v každej miere aspoň tak dobré | splnené na umelých signáloch |
| merač ladenia na výstupe | 432,0 ± 0,5 Hz | – (L5) |

**Posluch vlastníka** [H]: 10 krátkych ukážok (kastanety, sólo bicie, klavír, orchester, spev, zbor, organ,
pop, jazz, hovorené slovo – typy ako v Driedger a kol. 2014), vždy dvojica naslepo: preladené vokodérom proti
preladenému len prevzorkovaním. Otázka: „počuješ rozdiel v čistote?“ Treba skutočný televízor so zvukom –
termín určí vlastník.

---

## 3. Bezpečnosť sluchu a pohodlie („nepoškodiť“)

**Poctivo o zdraví** [F – časť 10.2 pôvodného dokumentu]: prínos 432 Hz oproti 440 Hz nie je preukázaný (malé
pilotné štúdie). Samotný posun o 32 centov sluchu neškodí; že by pomáhal, preukázané nie je. **Škodiť alebo obťažovať môže zlé
spracovanie a hlasitosť** – tomu sa dá zabrániť:

| Riziko | Prečo vzniká | Opatrenie |
|---|---|---|
| **Orezanie (tvrdé skreslenie)** | špičky po spracovaní +5,4 až +8,6 dB [F – pokus 4] | výpočty v plávajúcej čiarke; **vyrovnanie hlasitosti** pred výstupom; **obmedzovač skutočnej špičky so stropom −1 dBTP** ([EBU R 128 v5](https://tech-qual.ebu.ch/files/live/sites/tech/files/shared/r/r128v5_0.pdf): špička nesmie prekročiť −1 dBTP [F]) |
| **Skok hlasitosti** medzi stanicami, pri zapnutí | stanice sa líšia o 7 a viac LU [H – časť 5.3 pôv. dok.] | meranie podľa [ITU-R BS.1770-5](https://www.itu.int/rec/R-REC-BS.1770-5-202311-I); cieľ **−18 LUFS** (ReplayGain 2) [H – otázka 3]; zisk nahor len po rezervu špičky; pamäť zisku na stanicu |
| **Cvaknutie** pri zapnutí/vypnutí preladenia, prepnutí stanice, výpadku | skok vo vlne | stlmenie 30 ms → prepnutie → nábeh 30 ms (nie prelínanie – dve ladenia naraz by 30 ms „plávali“); pri dochádzajúcich dátach stlmenie 10 ms |
| **Drsnosť, kolísanie** | modulácia na frekvencii rámcov (46 Hz) – sluch je na moduláciu okolo 70 Hz najcitlivejší (drsnosť), okolo 4 Hz na kolísanie [F – Zwicker a Fastl, podľa [prehľadu](https://community.sw.siemens.com/articles/en_US/Knowledge/sound-modulation-metrics-fluctuation-strength-and-roughness)] | metóda bez lepenia v čase; skúška cudzích čiar ≤ −50 dBc |
| **Rozmazané údery** („bez iskry“) | vokodér [F – L–D 1999] | prechodový režim; skúška predozveny |
| **Ultrazvukové zrkadlá, alias** | slabý prevzorkovač | útlm ≥ 110 dB; skúška sínusmi do 19 kHz |
| **Dvojitý posun** (zdroj už je v 432 Hz) | výsledok ~424 Hz | merač ladenia, prevod sa vynechá |
| **Nezmysly vo výpočte** (NaN z poškodeného rámca) | rekurzívne filtre a fázy si chybu pamätajú | neplatné vzorky → 0 pred reťazou; kontrola v skúškach |
| **Ľudia s absolútnym sluchom** | posunutá hudba im môže prekážať [H]; v populácii vzácne, ale medzi študentmi hudby v Japonsku a Číne desiatky percent [F – [Miyazaki a kol. 2018](https://www.human.niigata-u.ac.jp/~psy/miyazaki/Papers/Miyazaki2018.pdf)] | voľba je **predvolene vypnutá**, zapína sa vedome; štítok „432 Hz“ pri hraní |
| **Príliš hlasné počúvanie** | hlasitosť určuje televízor, krabička ju nemeria | norma WHO–ITU H.870 (80 dB 40 h týždenne, deti 75 dB) platí pre slúchadlá, nie pre televízor [F – [súhrn](https://itu.int/en/ITU-D/Digital-Inclusion/Documents/Safe_listening_standard.pdf)]; my aspoň **nikdy nepridáme hlasitosť** oproti vstupu bez vedomia používateľa |

**Reťaz úprav zvuku (návrh, [H]):** dekodér → oprava neplatných vzoriek → vokodér → prevzorkovač → zisk
(vyrovnanie hlasitosti) → ekvalizér (voliteľný) → **obmedzovač** (výhľad ~5 ms, zisťovanie špičky 4-násobným
prevzorkovaním podľa prílohy 2 normy BS.1770; návrh podľa Giannoulis, Massberg, Reiss,
[JAES 2012](https://aes2.org/publications/elibrary-page/?id=16354)) → prevod na 16/24 bitov → výstup.
Keď je preladenie vypnuté, vokodér ani prevzorkovač v ceste nie sú (zvuk bez zmeny).

**Názov a popis voľby:** „Ladenie 432 Hz – nižšie ladenie (A = 432 Hz namiesto 440 Hz)“. Žiadne tvrdenia o zdraví.

---

## 4. Merač v okne

### 4.1 Merač ladenia

**Metódy z literatúry** [F]:
- **Kruhová štatistika** – odchýlka každého spektrálneho vrcholu od mriežky poltónov (v centoch) sa zobrazí na
  kružnicu (100 centov = celá otáčka), vážený priemer dá ladenie a jeho dĺžka spoľahlivosť; kĺzavý priemer
  s polčasom 0,5–2 s (Dressler a Streich, [ISMIR 2007](https://archives.ismir.net/ismir2007/paper/000357.pdf);
  Fraunhofer Ilmenau a UPF Barcelona). Problémy podľa autorov: silné vibrato, spev, hudba mimo temperovaného ladenia.
- **Histogram odchýlok** po 1 cente (Gómez; Harte a Sandler; Zhu, Kankanhalli, Gao – Singapur) a porovnanie
  troch metód na univerzite v Brescii: len kruhová metóda dala „v priemere nepočuteľnú chybu“ a bola 14× rýchlejšia
  ([Degani, Dalai, Leonardi, Migliorati](https://iris.unibs.it/retrieve/ddc633e2-da4b-4e2e-e053-3705fe0a4c80/DDLM_ISISPA-2013_PUBLISHED.pdf)).
- **Banka rezonančných filtrov** s učením (Lerch 2006) – presnosť ±1 Hz, ustálenie za 3 s a viac.

**Návrh** [H]: použiť vrcholy a okamžité frekvencie, ktoré vokodér aj tak počíta (takmer zadarmo); len
**ustálené vrcholy** v pásme **100–1000 Hz**; viesť **oba** odhady – kruhový priemer a maximum vyhladeného
histogramu (krok 0,5 centu) – s pamäťou na skladbu (nová skladba podľa názvu z ICY = nové meranie).

**Namerané na umelej hudbe** (akordy + melódia + bicie, 12 harmonických, neharmonickosť strún) [F – pokus 5]:

| Podmienka | Kruhový priemer | Histogram | Spoľahlivosť |
|---|---|---|---|
| ladenie 432 / 436 / 440 / 442,4 / 445 Hz, po 3 s | +1,3 až +1,6 centu | **+1,0 až +1,1 centu** | R = 0,92 |
| to isté po 20 s | +1,6 až +1,9 | +1,3 až +1,5 | R = 0,92 |
| pásmo 100–1000 Hz | +1,1 | +1,0 | R = 0,98 |
| bez neharmonickosti / silná neharmonickosť | −0,9 / +5,9 | +0,3 / +2,3 | 0,90 / 0,82 |
| vibrato ±25 centov na všetkých tónoch | +2,3 | −17,8 (zlyhá) | R = 0,41 |
| len bicie; tóny mimo mriežky | – | – | R = 0,04; 0,10 → **„neurčené“** |
| ladenie 415,3 Hz (barok) | číta 440,3 Hz | číta 440,3 Hz | tá istá mriežka poltónov |

Záver [F/H]: typická chyba **~+1 až +1,5 centu (≈ +0,3 Hz)**, údaj do 3 s. Pravidlo zobrazenia: histogram, ak sa
s kruhovým priemerom zhodnú do 3 centov; inak kruhový priemer so znakom „≈“, ak R ≥ 0,3; inak „neurčené“.
**Hranice** [F]: merač nerozlíši ladenia líšiace sa o celý poltón (415 vs. 440 Hz); pri hudbe mimo
rovnomerne temperovaného ladenia (indická klasická hudba, turecký makam – pozri
[Gulati a kol. 2014](https://repositori.upf.edu/handle/10230/25675), [Şentürk a kol. 2013](https://archives.ismir.net/ismir2013/paper/000185.pdf))
má povedať „neurčené“, nie vymýšľať číslo.

**Zobrazenie:** „**Ladenie: 440,3 Hz → 432,0 Hz**“ (zdroj → po prevode; druhé číslo je zmerané na výstupe –
samokontrola) + ručička na stupnici 428–452 Hz so značkami 432 · 435 · 440 · 442 · 443. Zberač môže rovnakým
meraním označiť stanice „zmerané 432 Hz“ (časť 10.3 pôv. dok.).

### 4.2 Hlasitosť a špička [F – normy]

- **ITU-R BS.1770-5 (11/2023):** váhový filter K, stredná hodnota štvorca; brána −70 LUFS a −10 LU pod
  predbežnou hodnotou; skutočná špička 4-násobným prevzorkovaním.
- **EBU Tech 3341 (v4, 11/2023)** – [režim EBU](https://tech.ebu.ch/docs/tech/tech3341.pdf): okamžitá hlasitosť
  **M** (okno 0,4 s), krátkodobá **S** (3 s, obnova aspoň 10× za sekundu), integrovaná **I** (s bránou);
  stupnica „EBU +9“ = −18 až +9 LU.
- **Návrh okna:** stĺpec **S** so značkou cieľa, číslo **I** od začiatku skladby, **skutočná špička** v dBTP
  (červená nad −1 dBTP), malý údaj „zisk −7,2 dB“ (koľko vyrovnanie ubralo).
- Koeficienty filtra K dáva norma pre 48 kHz; pre 44,1 kHz ich treba odvodiť z analógového vzoru [H].

### 4.3 Jednoduchý spektrálny merač [H]

**19 pásiem po pol oktáve** (31,5 Hz – 16 kHz, stredy podľa radu IEC 61260) zo súčtu výkonov kanálov FFT, ktoré
už máme; rýchly nábeh, pokles ~20 dB/s, bodka maxima padajúca po 1 s (ako biele „špičky“ vo Winampe [F –
[prehliadka Webamp](https://www.jordaneldredge.com/a-tour-of-winamp2-js-features/)]).

### 4.4 Rozloženie okna a náročnosť [H]

```
┌──────────────────────────────────────────────────────────────┐
│  ČRo D-dur · Dvořák – Slovanské tance            AAC 160 kb/s │
│  Ladenie: 442,4 Hz → 432,0 Hz   [432]   ▁▂▃▅▆▇▆▅▄▃▃▂▂▁▁▁▁▁▁  │
│  428 ····|····|····▼····|··· 452        (spektrum 19 pásiem)  │
│  Hlasitosť S ████████░░░ −19,1 LUFS   I −18,4   špička −2,3   │
└──────────────────────────────────────────────────────────────┘
```

- Kreslí sa do **malej roviny** (5.4), obnova **5× za sekundu** pre čísla a 12–25× pre stĺpce; prekresľujú sa
  len zmenené pásy.
- Výpočet: filter K ~2 Mflop/s, skutočná špička ~9 Mflop/s (dá sa počítať len nad −6 dBFS), ladenie < 1 Mflop/s,
  pásma zadarmo. Keď je preladenie vypnuté, stačí pre ladenie pár rámcov FFT za sekundu počas prvých ~30 s skladby.
- Merač je **voliteľný** – predvolený stav pri rádiu ostáva **zhasnutý obraz**.

---

## 5. Vizualizér hudby (inšpirácia Winamp)

### 5.1 Čo mal Winamp [F – [Wikipedia: Winamp](https://en.wikipedia.org/wiki/Winamp), [MilkDrop](https://en.wikipedia.org/wiki/MilkDrop), [AVS](https://en.wikipedia.org/wiki/Advanced_Visualization_Studio)]

- **História:** prvé vydanie 21. 4. 1997 (Justin Frankel, Dmitry Boldyrev; Nullsoft), Winamp 2 v septembri 1998,
  kúpa firmou AOL 1999 (80 mil. USD), Winamp 5 v decembri 2003; 60 miliónov používateľov v roku 2001; ohlásený
  koniec 2013, predaj Radionomy 2014; v septembri 2024 zverejnený zdrojový kód pod obmedzujúcou licenciou
  a 16. 10. 2024 celý repozitár zmazaný. **Z toho kódu nič nepreberáme** – inšpirujeme sa len myšlienkami.
- **V hlavnom okne:** malý spektrálny analyzátor a osciloskop [F]; čas, bežiaci názov skladby, tok a frekvencia [H – z pamäti].
- **Ekvalizér:** 10 pásiem (60, 170, 310, 600 Hz, 1, 3, 6, 12, 14, 16 kHz) + predzosilnenie, predvoľby v súbore
  `.eqf` [F – [winamp-eqf](https://app.unpkg.com/winamp-eqf@1.0.0/files/README.md)].
- **Zoznam skladieb**, knižnica médií, vzhľady (skiny; klasické bitmapové a moderné so skriptami), zmenšený
  režim okna, zásuvné moduly (vstup, výstup, vizualizácia, efekty…), ReplayGain, prehrávanie bez medzier.
- **SHOUTcast** – internetové rádiá [F]; z neho pochádzajú metaúdaje ICY, ktoré už vieme čítať [H – z pamäti].
- **AVS** (Advanced Visualization Studio, Frankel, 2000): vizualizácia poskladaná zo zoznamu krokov (kresli –
  pretvor – ostatné), skripty prekladané za behu; zdroj zverejnený 2005 pod licenciou typu BSD.
- **MilkDrop** (Ryan Geiss, 2001; verzia 2 s programami pre grafický čip 2007; zdroj 2.25c pod BSD 2013):
  každá snímka = **predošlá snímka pretvorená sieťou bodov** (priblíženie, otočenie, posun, vlnenie) a stmavená
  („decay“ – odporúčaných 0,98), cez ňu krivka zvuku a tvary; vstupom sú hladiny basov, stredov a výšok
  a ich vyhladené verzie; predvoľby sa plynulo prelínajú
  ([príručka autora predvolieb](https://www.geisswerks.com/milkdrop/milkdrop_preset_authoring.html)) [F].

### 5.2 Čo preniesť do LÝRY (televízor + ovládač)

| Winamp | V LÝRE | Poznámka |
|---|---|---|
| analyzátor + osciloskop v okne | **okno merača** (časť 4) a vizualizácie V1, V2 | prepína jedno tlačidlo dokola (ako klik na okienko) |
| AVS, MilkDrop | vizualizácie V3–V5, vlastné a jednoduché | predvoľby = pár čísel v textovom súbore, nie skripty |
| ekvalizér 10 pásiem + predvoľby | **ekvalizér** s predvoľbami (Plochý, Reč, Klasika, Rock, Basy, Noc…) | ← → pásmo, ↑ ↓ ±1 dB; pamäť na stanicu; za ním obmedzovač |
| ReplayGain | čítanie značiek + vlastné meranie BS.1770 | referencia −18 LUFS, značky `REPLAYGAIN_*`, v Opuse `R128_*` [F – [Hydrogenaudio](https://wiki.hydrogenaudio.org/index.php/ReplayGain)] |
| prelínanie skladieb, bez medzier | prelínanie 0–8 s, albumy bez medzier; stanice: stlmenie–nábeh | |
| zoznam skladieb, „zaradiť“ | fronta, náhodne, opakovať; `.m3u` máme, `.pls` chýba | |
| pamäť poslednej skladby | **„Pokračovať“** – posledná stanica či skladba a poloha | 1 stlačenie z Domova |
| zmenšený režim | úzky pás „práve hrá“ nad inými obrazovkami | lacné prekreslenie |
| klávesové skratky všade | tlačidlá ▶ ⏸ ⏭ ⏮ fungujú na každej obrazovke | |
| vzhľady | farby vizualizácií podľa témy vzhľadu (aj vianočnej) | |
| knižnica médií | index hudby na USB (interpret, album, žáner), obľúbené, história | len miestne |
| SHOUTcast | záložka Rádiá (H430) | |

### 5.3 Návrh vizualizácií – od najchladnejšej

| Stupeň | Čo ukazuje | Kreslenie na snímku (rovina 480 × 270) | Procesor [H] | Poznámka |
|---|---|---|---|---|
| **V0 – zhasnutý obraz** (predvolený) | nič; zvuk hrá ďalej | 0 | 0 | rovina vypnutá, z pamäte sa nečíta nič, televízor má signál [F – `kms.rs`] |
| **V1 – stĺpce** (spektrálny analyzátor) | 19–32 stĺpcov, padajúce bodky | ~50 tis. bodov | < 0,5 % jadra | najbližšie Winampu |
| **V2 – krivka zvuku** (osciloskop) | vlna 480 bodov, voliteľne stereo kruh | ~60 tis. bodov | < 0,5 % | |
| **V3 – kruhové spektrum** | lúče okolo stredu, pomalé otáčanie, uprostred hodiny alebo logo stanice | ~80 tis. bodov | ~0,5 % | |
| **V4 – vodopád** (spektrogram v čase) | história spektra sa posúva, nový stĺpec vpravo | posun 259 kB + 1 stĺpec | ~0,5 % | pokojné, pekné pri vážnej hudbe |
| **V5 – pole tvarov** (po vzore MilkDrop) | predošlá snímka pretvorená sieťou 32 × 18 a stmavená, cez ňu krivka a tvary | 384 × 216 = 83 tis. bodov × ~10–50 operácií | **2–10 % jadra** pri 25 snímkach | až po zmeraní tepla; 15 snímok/s = 2–6 % |

Analýza zvuku pre vizualizácie je zadarmo, keď beží vokodér; inak jedna FFT 2048 na snímku (~1,4 Mflop/s).
**Grafický čip Mali-G31** by V5 zvládol v plnom rozlíšení, ale systém dnes kreslí procesorom do roviny KMS
a ovládač čipu nemáme (hotové ovládače sú cudzí kód) [F – v kóde nie je; H – záver] → **teraz procesorom**.

### 5.4 Chladný systém pri vizualizácii

- **Malá rovina** [F – `setric_rovina.rs`, `kms.rs`]: obvod obrazu Amlogic zväčší rovinu až 5×; šetrič dnes
  používa 960 × 540 v 16 bitoch (52 MB/s čítania z pamäte namiesto 415 MB/s pri Domove v plnom rozlíšení a 50 Hz).
  Vizualizér navrhujem v **480 × 270, 16 bitov** (zväčšenie 4×): ~13 MB/s pri 50 Hz [F – výpočet]. [H] Bude
  chladnejší než svietiaci Domov; „hrubší“ obraz vizualizácii pristane. Zmerať (L9).
- **Snímky za sekundu:** kresliť každú druhú obnovu obrazovky (25 pri 50 Hz, 30 pri 60 Hz), úsporne každú
  štvrtú (12–15). Režim obrazovky 1080p 24/25/30 Hz, ak ho televízor ponúka (polovičný takt bodov) [F – `kms.rs`].
- **Stmievanie po čase:** po 60 s bez stlačenia jas vizualizácie na polovicu; po nastavenom čase (5 / 10 / 30 min,
  predvolene 10) **zhasnutý obraz**. Rádio bez stlačenia začína zhasnuté (návrh H430).
- **Synchronizácia so zvukom:** zvuk, ktorý práve znie, bol spracovaný pred 0,4–1 s (zásobník výstupu
  [F – `lyra/zvuk/src/lib.rs`]) + oneskorenie televízora z EDID [F – `vystup.rs`]. Vizualizér si preto drží
  krátku históriu hladín a berie tú pre čas „teraz − oneskorenie“ (`MeranieZvuku`).
- **Bezpečnosť obrazu – záblesky** [F]: odporúčanie [ITU-R BT.1702-3 (11/2023)](https://www.itu.int/dms_pubrec/itu-r/rec/bt/R-REC-BT.1702-3-202311-I!!PDF-E.pdf)
  nedovoľuje **viac než 3 záblesky za sekundu** na viac než **25 % plochy** (zmena jasu ≥ 20 cd/m² pri tmavšom
  obraze pod 160 cd/m²); prechody do **sýtej červenej** sú rizikové pri akomkoľvek jase; rizikové sú aj blikajúce
  pravidelné pruhy na viac než 25 % plochy. Podobne [WCAG 2.2, kritérium 2.3.1](https://www.w3.org/WAI/WCAG22/Understanding/three-flashes-or-below-threshold.html)
  a japonská správa ministerstva po prípade s kresleným seriálom Pokémon (3 Hz, pravidelné vzory, tmavočervená –
  [総務省](https://www.soumu.go.jp/johotsusintokei/whitepaper/ja/h11/press/japanese/housou/0626j16.htm)).
  **Pravidlá pre naše vizualizácie:** žiadne celoplošné bliknutie na úder; jas celej plochy sa mení najviac
  2× za sekundu (vyhladenie); stĺpce zaberajú ≤ 25 % plochy a majú tlmený jas; žiadna sýta červená v pohybe;
  v skúškach **počítadlo zábleskov** nad vykreslenými snímkami (≤ 3 za sekundu).
- **Vypálenie obrazu (OLED):** nič nestojí na mieste dlhšie než minútu (posun o pár bodov), čísla tlmené.

### 5.5 Ďalšie inšpirácie – stručne [H]

- **Ekvalizér:** 10 vrcholových filtrov druhého rádu za sebou; presnejšie návrhy grafického ekvalizéra pozri
  Välimäki a Reiss, [Applied Sciences 6(5):129, 2016](https://mdpi.com/2076-3417/6/5/129) [F – existencia].
  Záťaž ~9 Mflop/s. Pásma radšej normované oktávy 31,5 Hz – 16 kHz než nepravidelné pásma Winampu.
- **Nočný režim:** mierne zúženie dynamiky, aby ticho bolo počuť a hlasné nerušilo.
- **Časovač spánku** so stlmením (už v H430).

---

## 6. Plán krokov (L = ladenie; odhady práce pomocníkov, [H])

| Krok | Obsah | Odhad |
|---|---|---|
| **L1** | prevzorkovač ľubovoľného pomeru (128 fáz × 64 odbočiek, Kaiser, interpolácia) + skúšky sínusmi, dĺžka | 1 deň |
| **L2** | reálna FFT a spätná z existujúcej komplexnej; skúšky proti priamemu výpočtu | 0,5–1 deň |
| **L3** | vokodér podľa 2.5 (identita fáz, prechodový režim, spoločné otočenie); skúšky 2.11 na umelých signáloch; odtlačok | 3–4 dni |
| **L3b** | voliteľne: dlhšie okno pre basy pod ~350 Hz (hlboké súzvuky), vyrovnanie úbytku šumu 0,9 dB | 1–2 dni, až podľa posluchu |
| **L4** | reťaz úprav zvuku: zisk, obmedzovač skutočnej špičky, plynulé prechody; merač BS.1770 (M, S, I, špička) – spoločné s R5 z H430 | 2–3 dni |
| **L5** | merač ladenia (oba odhady, spoľahlivosť, pamäť na skladbu, ochrana pred dvojitým posunom, presné ladenie) | 1,5–2 dni |
| **L6** | okno merača v LÝRE na malej rovine (ladenie, hlasitosť, špička, 19 pásiem) | 2 dni |
| **L7** | vizualizácie V1–V4, stmievanie, synchronizácia s oneskorením zvuku, počítadlo zábleskov | 2–3 dni |
| **L8** | V5 „pole tvarov“ – až po meraní tepla | 3–4 dni |
| **L9** | meranie na krabičke 02 X96: cena procesora (µs na sekundu obsahu), teplota 15 min so zhasnutým obrazom a s V1/V4, proti stavu bez preladenia; posluch vlastníka (10 ukážok) | 1 deň + čas vlastníka |
| **L10** | ekvalizér s predvoľbami, značky ReplayGain, prelínanie, „Pokračovať“ | 3–4 dni, postupne |
| **L11** | nezávislý rozhodca v CI: FFmpeg `rubberband`, `atempo`, `ebur128` s rovnakými mierami | 0,5–1 deň |

**Preladenie s meračom ladenia (L1–L5, L9, L11): ~9–12 dní.** Okno merača a vizualizácie V1–V4: +4–5 dní;
V5: +3–4; doplnky po vzore Winampu: +3–4. Odhad R10 „3–5 dní“ z H430 počítal len s jednoduchým vokodérom
bez skúšok, obmedzovača a merača.

---

## 7. Otázky pre vlastníka (v jednom súhrne)

1. **Súbory:** predvolene **verné preladenie** (len prevzorkovanie; skladba o 1,8 % pomalšia, 4 min → +4,4 s),
   voľba „zachovať tempo“ zapne vokodér. Rádiá vždy vokodér. Návrh: **áno**.
2. **Presné ladenie podľa merania** (z 442 Hz na presne 432,0 Hz) namiesto pevného posunu. Návrh: **áno, keď je
   meranie spoľahlivé**; inak pevný posun.
3. **Cieľ vyrovnania hlasitosti:** −18 LUFS (ako ReplayGain 2) alebo −23 LUFS (EBU R 128, tichšie)? Návrh: **−18**.
4. **Vizualizér:** predvolene vypnutý (zhasnutý obraz), zapína sa tlačidlom a sám zhasne po 10 min. Návrh: **áno**.
5. **„Pole tvarov“ (V5)** až po zmeraní tepla na krabičke. Návrh: **áno**.
6. **Posluchová skúška** s tebou: 10 ukážok po dvojiciach na skutočnom televízore (~20 min) – po kroku L3. Kedy sa ti hodí?
7. **Rádio s oneskorením** (čisté prevzorkovanie, zaostáva 67 s za hodinu) ako voľba pre čisto hudobné stanice.
   Návrh: **nie teraz**.

---

## 8. Zdroje (podľa krajín a jazykov)

**Zmena výšky a časovej mierky**
- USA / Francúzsko: Laroche a Dolson, [„Improved phase vocoder time-scale modification of audio“, IEEE TSAP 1999](https://seniordesign.cs.tcu.edu/1516Ribbit/resources/ImprovedPhaseVocoder.pdf); [„New phase-vocoder techniques for pitch-shifting…“, WASPAA 1999](https://www.ee.columbia.edu/~dpwe/papers/LaroD99-pvoc.pdf); patent [US 6 549 884](https://patents.google.com/patent/US6549884)
- Nemecko: Driedger a Müller, [prehľad, Applied Sciences 6(2):57, 2016](https://mdpi.com/2076-3417/6/2/57); Driedger, Müller, Ewert, [IEEE SPL 2014](https://sebewert.github.io/publications_pdf/2014_DriedgerEM_TimeScaleModification_IEEE-SPL_AuthorVersion.pdf); Nolte, [„Latenzoptimierte Tonhöhenverschiebung polyphoner Gitarrensignale“, HAW Hamburg 2021](https://reposit.haw-hamburg.de/handle/20.500.12738/15713?locale=en); [PhaVoRIT, RWTH Aachen](https://hci.rwth-aachen.de/phavorit); patent Fraunhofer [US 9 230 558](https://patents.google.com/patent/US9230558B2/en)
- Francúzsko (IRCAM): Röbel, [„A new approach to transient processing in the phase vocoder“, DAFx-2003](https://dafx.de/paper-archive/details/svqqbE0vLRFuz4BsmGhoDg)
- Veľká Británia: Ravelli, Sandler, Bello, [DAFx-2005](https://dafx.de/paper-archive/details/GlFm60LnGeZI2JQrs-C2mg)
- Rakúsko / Česko: Průša a Holighaus, [„Phase Vocoder Done Right“](https://ar5iv.arxiv.org/html/2202.07382)
- Česko: [„Fázové změny zvukového signálu a jejich vliv na vjem“, ČVUT](https://dspace.cvut.cz/handle/10467/89875) (poslechový test slyšitelnosti změn fáze); VUT Brno – [„Zvukový efekt pro změnu výšky tónu“](https://dspace.vut.cz/items/a93a7d2d-55ce-42af-bab0-ebb54730c1b1), [„Přehled a popis vybraných algoritmů pro posun výšky základního tónu“](https://dspace.vut.cz/items/395bb8a4-a76b-4944-8fbc-c42967c626fe) (stránky blokujú automatické čítanie – nečítané). Slovenskú prácu na túto tému som nenašiel.
- Japonsko: Akaishi, Yamada, Yatabe, [日本音響学会 2023](https://web.tuat.ac.jp/~yatabe/papers/akaishi_2023_9.pdf); Akaishi, Holighaus, Yatabe, [日本音響学会 2026](https://web.tuat.ac.jp/~yatabe/papers/akaishi_2026_3.pdf); NHK – zmena rýchlosti reči vo vysielaní, [映像情報メディア学会誌 59(2), 2005](https://www.jstage.jst.go.jp/article/itej1997/59/2/59_2_265/_article/-char/ja)
- Kórea: Lim a Kim, [한국음향학회지 31(7), 2012](https://www.koreascience.or.kr/article/JAKO201233356078260.pdf) (rýchla korelácia pre WSOLA); Park, Oh, Kim, [21(3), 2002](https://koreascience.kr/article/JAKO200211921036950.pdf) (SOLA: cvakanie pri skracovaní, dozvuk pri naťahovaní)
- Bielorusko (po rusky): Azarov, Vaškevič, Lichačov, Petrovskij, [„Изменение основного тона речевого сигнала в реальном масштабе времени“, BGUIR](https://libeldoc.bsuir.by/bitstream/123456789/246/2/%d0%b8%d0%b7%d0%bc%d0%b5%d0%bd%d0%b5%d0%bd%d0%b8%d0%b5.pdf)
- Čína (inžiniersky článok, nie vedecký): [„音频变速不变调的原理“, 2022](https://juejin.cn/post/7129063704829804580) – OLA, WSOLA, knižnice Sonic a SoundTouch
- Taliansko: Altoè, [Università di Padova 2012](https://thesis.unipd.it/handle/20.500.12608/16470)
- Španielsko (Katalánsko): Bonada, [„Audio time-scale modification in the context of professional post-production“, UPF 2002](https://mtg.upf.edu/node/2240)
- Írsko: Dorran, Lawlor, Coyle, [WASPAA 2005](https://mural.maynoothuniversity.ie/id/eprint/12736/1/BD_a%20hybrid.pdf)
- Austrália: Roberts a Paliwal – [súbor s hodnoteniami, JASA 2020](https://arxiv.org/pdf/2006.00848), [objektívna miera](https://arxiv.org/abs/2006.06153), [stereo](https://maxwell.ict.griffith.edu.au/spl/publications/papers/icspcs18_roberts_stereotsm.pdf)
- Poľsko: Kupryjanow a Czyżewski, [„A non-uniform real-time speech time-scale stretching method“, 2011](https://www.scitepress.org/Papers/2011/34563/34563.pdf) (nečítané)

**Ladenie:** Lerch, [ISMIR 2006](https://archives.ismir.net/ismir2006/paper/000115.pdf) (Nemecko); Dressler a Streich, [ISMIR 2007](https://archives.ismir.net/ismir2007/paper/000357.pdf) (Nemecko, Španielsko); Degani a kol., [Brescia](https://iris.unibs.it/retrieve/ddc633e2-da4b-4e2e-e053-3705fe0a4c80/DDLM_ISISPA-2013_PUBLISHED.pdf) (Taliansko); Gulati a kol., [JNMR 2014](https://repositori.upf.edu/handle/10230/25675) (India, Španielsko); Şentürk a kol., [ISMIR 2013](https://archives.ismir.net/ismir2013/paper/000185.pdf) (Turecko)

**Sluch a vnímanie:** Drake a Botte, [1993](https://link.springer.com/article/10.3758/BF03205262) (Francúzsko); Miyazaki a kol., [Music Perception 2018](https://www.human.niigata-u.ac.jp/~psy/miyazaki/Papers/Miyazaki2018.pdf) (Japonsko, Poľsko, Čína, USA); Zwicker a Fastl (Nemecko) – [drsnosť a kolísanie](https://community.sw.siemens.com/articles/en_US/Knowledge/sound-modulation-metrics-fluctuation-strength-and-roughness); [prah rozlíšenia výšky](https://ccrma.stanford.edu/~malcolm/correlograms/text/33%20Frequency%20Difference%20Limen%20Or%20Jnd.html)

**Normy:** [ITU-R BS.1770-5](https://www.itu.int/rec/R-REC-BS.1770-5-202311-I) · [EBU R 128 v5](https://tech-qual.ebu.ch/files/live/sites/tech/files/shared/r/r128v5_0.pdf) · [EBU Tech 3341](https://tech.ebu.ch/docs/tech/tech3341.pdf) · [ITU-R BS.1387-2](https://www.itu.int/rec/R-REC-BS.1387-2-202305-I/en) · [ITU-R BS.1534-3](https://www.itu.int/dms_pubrec/itu-r/rec/bs/R-REC-BS.1534-3-201510-I!!PDF-E.pdf) · [ITU-R BT.1702-3](https://www.itu.int/dms_pubrec/itu-r/rec/bt/R-REC-BT.1702-3-202311-I!!PDF-E.pdf) · [WCAG 2.2 – 2.3.1](https://www.w3.org/WAI/WCAG22/Understanding/three-flashes-or-below-threshold.html) · [WHO–ITU H.870](https://itu.int/en/ITU-D/Digital-Inclusion/Documents/Safe_listening_standard.pdf) · AES77-2023 ([oznam](https://www.aes.org/standards/blog/2023/7/aes77-2023); cieľové hodnoty som neprečítal) · [Nielsen a Lund, AES 109](https://service-tcgroup.tcelectronic.com/media/Level_paper_AES109.pdf) · [Giannoulis, Massberg, Reiss, JAES 2012](https://aes2.org/publications/elibrary-page/?id=16354)

**Procesor a server:** [Cortex-A55 Software Optimization Guide](https://documentation-service.arm.com/static/5f1fe66bbb903e39c84d7d75) · [pffft – merania](https://chromium.googlesource.com/chromium/src.git/+/lkgr-android-internal/third_party/pffft/README.txt) · [Icecast 2.4 – nastavenia](https://svn.xiph.org/websites/icecast.org/docs/icecast-2.4.0/config-file.html)

**Winamp a vizualizácie:** [Winamp](https://en.wikipedia.org/wiki/Winamp) · [MilkDrop](https://en.wikipedia.org/wiki/MilkDrop) · [príručka predvolieb MilkDrop](https://www.geisswerks.com/milkdrop/milkdrop_preset_authoring.html) · [AVS](https://en.wikipedia.org/wiki/Advanced_Visualization_Studio) · [prehliadka Webamp](https://www.jordaneldredge.com/a-tour-of-winamp2-js-features/) · [formát .eqf](https://app.unpkg.com/winamp-eqf@1.0.0/files/README.md) · [ReplayGain](https://wiki.hydrogenaudio.org/index.php/ReplayGain) · [Välimäki a Reiss 2016](https://mdpi.com/2076-3417/6/5/129)

---

## Príloha – pokusné výpočty

Osem malých pokusov (Python 3.13, numpy; ako rozhodca navyše scipy a FFmpeg 6.1), všetko na umelých signáloch,
dvojitá presnosť, behy po desiatkach sekúnd s nízkou prioritou. Skripty sú **mimo repozitára** v pracovnom
priečinku pomocníka (`h433-pokusy`); do repozitára nepatria (numpy je cudzia knižnica). Pri kroku L3 sa tie
isté signály a miery prepíšu do skúšok v Ruste; skripty môžu ostať ako nezávislý rozhodca, ak to vlákno A schváli.

| Pokus | Čo overil |
|---|---|
| 1, 7 | prevzorkovač 55:54 a ľubovoľný pomer |
| 2 | porovnanie metód (klasický vokodér, WSOLA, identita fáz, obnova fázy, návrh, okná 2048–8192, integrácia gradientu fázy) |
| 3 | stereo – štyri spôsoby referencie |
| 4 | nárast špičiek pri orezaných nahrávkach |
| 5 | merač ladenia |
| 6 | porovnanie s FFmpeg `rubberband` a `atempo` |
| 8 | ustálený šum |

**Čo pokusy nepovedia** [H]: ako znie skutočná hudba (posluch, L9); presnosť v 32-bitovej aritmetike (očakávam
zvyšok okolo −110 dB); skutočnú cenu procesora a teplo na krabičke (L9); správanie pri poškodených prúdoch.
