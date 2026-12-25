# LÝRA – Moje médiá (H424)

**Čo to je:** aplikácia prehrávača (LÝRA) na **vlastné fotky, videá a hudbu** – z USB kľúča či disku, z pamäťovej
karty a z krabičky samotnej (rodinný album a priečinky nahraté z telefónu alebo počítača). Otvára ju dlaždica
**LÝRA** na domovskej obrazovke (Domov). Vznikla podľa posudku z 25. 12. (časť 8): dlaždica bola prvá na Domove a
nerobila nič, hoci dekodéry aj prehliadač fotiek v kóde boli.

**Stav:** prvý funkčný krok – miesta, Videá, Fotky, Hudba a Priečinky. Všetko je preložené a pokryté skúškami na
počítači; **na krabičke to ešte nikto nevidel** (pozri „Čo je overené a čo nie“).

## Ako sa to ovláda

```
┌ ľavé menu ┐ ┌ rad miest ──────────────────────────────┬ zoradenie ┐
│ Rádiá     │ │ USB · kľúč 32 GB   Karta   V krabičke    │ Podľa názvu│
│ Hudba     │ ├──────────────────────────────────────────┴───────────┤
│ Videá     │ │ cesta (priečinok › priečinok)                  20 / 42 │
│ Fotky     │ │                                                        │
│ Hry       │ │   fotky v mriežke s náhľadmi, ostatné v zozname        │
│───────────│ │                                                        │
│ Priečinky │ │ meno zameranej fotky · dátum         nápoveda tlačidiel│
└───────────┘ └────────────────────────────────────────────────────────┘
```

- **Vľavo záložky** v spoločnom ľavom menu našich aplikácií, v poradí rozhodnutia vlastníka z 25. 12.:
  **Rádiá · Hudba · Videá · Fotky · Hry** a oddelene **Priečinky** (zariadenie tak, ako je uložené). Dnes sa
  ponúkajú Hudba, Videá, Fotky a Priečinky; **Rádiá a Hry pridajú samostatné úlohy** (pozri nižšie).
- **Hore rad miest:** USB zariadenia, karta, „V krabičke“ a tlačidlo zoradenia (podľa názvu / najnovšie).
- **LÝRA sa otvorí tam, kde ju človek zavrel:** posledná záložka, zariadenie, priečinok a položka. Zameranie je
  hneď v obsahu.
- **Šípky** v obsahu; **◀ na ľavom okraji** = záložky (prepnú sa pohybom po krátkom pokoji, bez OK – ako inde;
  ▶ alebo OK prepne hneď); **▲ z prvého radu** = rad miest (miesto sa otvorí až cez OK – prechod ponad zariadenie
  ho nezačne prehľadávať); **Späť** = o priečinok vyššie, z koreňa zavrieť; **Ponuka** = zoradenie;
  **Prehrať** na priečinku = prehrať celý (hudba, prezentácia fotiek); skok na písmeno, strana a prvá či posledná
  položka ako v ostatných zoznamoch.
- **Záložky Hudba, Videá a Fotky ukazujú albumy** – priečinky, ktoré priamo obsahujú súbory daného druhu, bez
  ohľadu na to, ako hlboko sú (strom je sploštený: album → súbory). Jediný album sa ukáže rovno ako zoznam.
  Rovnaké mená albumov sa rozlíšia cestou („2024 › Leto“).
- **Zasunuté zariadenie sa objaví samo** do pár sekúnd (pridá sa, až keď ho krabička dvakrát po sebe vidí
  rovnako – jadro medzitým dočíta tabuľku oddielov); keď človek nie je vnútri priečinka, hneď sa aj otvorí.

### Video

- Hrá ho **ten istý prehrávač s tým istým panelom** ako film zo siete: pretáčanie, voľba zvuku a titulkov, kapitoly.
- **Titulky** vložené v súbore ponúkne prehrávač sám; navyše sa berú **súbory vedľa videa** – `Film.srt`,
  `Film.sk.srt`, `Film.cze.vtt`, `Film - EN.srt` (SubRip, WebVTT, ASS/SSA, PGS `.sup`). Prvé sú zapnuté hneď
  (jazyk prostredia má prednosť). Staré české a slovenské titulky vo Windows-1250 sa prevedú, aby diakritika bola
  správne.
- **Pamäť polohy je len LÝRY** – so serverom médií ani s IPTV sa nemieša (rozhodnutie vlastníka). Video dlhšie ako
  5 minút, zastavené po prvej minúte a pred záverom, pokračuje nabudúce o 5 s skôr; dopozerané sa zabudne. V
  zozname je pri rozpozeranom videu pásik. Najviac 300 videí (najstaršie vypadnú).
- Pred spustením sa súbor **vopred pozrie** (len hlavičky): čo krabička nevie (AVI, MPEG-2, VP9 …), povie okno s
  hlásením – obraz nezhasne nadarmo.

### Fotky

- **Mriežka s náhľadmi**, OK = fotka na celej obrazovke (natočená podľa údajov fotoaparátu), ◀ ▶ listovanie (ďalšia
  fotka je pripravená vopred), **OK = prezentácia** (6 s na fotku, jeden prechod albumom; Späť ju zastaví). Bežiacu
  prezentáciu šetrič obrazovky nepreruší; vypnutie obrazu pri nečinnosti áno.
- Pod fotkou je riadok s poradím, menom a dátumom súboru a s nápovedou (pri veľkom písme v dvoch riadkoch); počas
  prezentácie je obrazovka čistá.
- Formáty: JPEG, PNG, WebP, TIFF, JPEG XL. HEIC, GIF a BMP sa v zozname ukážu, ale krabička ich zatiaľ nezobrazí
  (povie to).

### Hudba

- Skladby priečinka **jedna za druhou**; pokojná **stmavená obrazovka**, ktorá po 20 s **zhasne úplne** (hudba hrá
  ďalej – najchladnejší režim, obrazovka sa nevypaľuje). Hocijaký kláves ju rozsvieti.
- **OK** pauza, **◀ ▶** predošlá a ďalšia skladba, **podržaná šípka** pretáča o 10 s, **Späť** zastaví. Tlačidlá
  ⏯ ⏭ ⏮ ⏹ fungujú aj pri zhasnutej obrazovke.
- Formáty: MP3, FLAC, AAC (M4A), Opus, AC-3. WAV, WMA a APE krabička zatiaľ neprehrá (povie to). Skladba, ktorá sa
  nedá prehrať, sa v rade preskočí; vybranú skladbu oznámi okno.

### Nikdy ticho

Bez zariadenia výzva s tlačidlom „Hľadať znova“, prázdne zariadenie (s tým, čo krabička prehrá), nečitateľné
zariadenie, odpojenie počas prehliadania, nepodporovaný formát, poškodený súbor, priveľká fotka či skladba,
zastavenie videa 4K pre teplo – všetko má text pre laika v češtine, slovenčine a angličtine.

## Odkiaľ LÝRA berie médiá

| Miesto | Čo to je | Ako sa číta |
|---|---|---|
| **USB** | každý oddiel aspoň 32 MiB na zariadení `sd*` okrem nosiča systému | pripojí sa **len na čítanie** (FAT, exFAT, NTFS, ext4 s `noload`), až keď ho človek otvorí |
| **Karta** | pamäťová karta v otvore krabičky (`mmcblk*` typu SD), ak z nej krabička nebeží | ako USB |
| **V krabičke** | priečinky na **dátovom oddiele nosiča systému** | cez zámok karty, pripojenie len na čas čítania |

**Vnútorná pamäť krabičky (eMMC) sa nikdy neponúkne ani nepripojí.** Na cudzie zariadenia sa nezapisuje nič.

### Médiá v krabičke – pre nahrávanie z telefónu a počítača (H429)

Jediné miesto v kóde: tabuľka `KNIZNICA_KRABICKY` v `sklenik/klic/src/tv_obrazovka/lyra_media/zdroje.rs`.

| Priečinok na dátovom oddiele | Druh | Ako sa ukáže |
|---|---|---|
| `ORCHIDEA/ALBUM/` | fotky | súbory priamo v ňom = album **„Rodinný album“** (ten istý priečinok ako šetrič – rodinný album); podpriečinky = ďalšie albumy |
| `ORCHIDEA/FOTKY/<priečinok>/` | fotky | každý podpriečinok = album |
| `ORCHIDEA/HUDBA/<priečinok>/` | hudba | každý podpriečinok = album |

- **Pekný názov albumu:** súbor **`.nazov`** v priečinku (UTF-8, prvý neprázdny riadok, najviac 80 znakov). Priečinok
  sa na karte volá bezpečne (`moje_najlepsie`), na obrazovke je „Moje najlepšie“. Bez `.nazov` sa ukáže meno
  priečinka. Platí na každom zariadení, nielen v krabičke.
- **Pekné mená súborov:** súbor **`.nazvy`** v priečinku, ako ho zapisuje nahrávanie (H429) – riadok na súbor, polia
  oddelené tabulátorom: `meno_na_disku⇥veľkosť⇥odtlačok⇥pôvodné_meno⇥titul`. Na obrazovke je **titul** skladby
  („Interpret – Názov“), inak **pôvodné meno** bez prípony, inak meno na disku. Zlý riadok sa preskočí; zoradenie
  podľa názvu ide podľa mena na obrazovke. (Čítačka `pekne_mena` v `zdroje.rs`.)
- Položky s menom začínajúcim bodkou (`.nazov`, `.nazvy`, `.kos`, `.prijem` …) sa nikdy neukážu.
- Miesto „V krabičke“ sa v rade ukáže, **len keď v ňom nejaké médiá sú**.
- Prehľad sa robí **pri otvorení LÝRY** – čo sa nahrá, kým je LÝRA otvorená, uvidí človek po jej zavretí a otvorení.
- Hudba z krabičky sa pred prehraním **skopíruje do pamäte** (karta nemusí byť pripojená celú skladbu); skladba nad
  64 MiB alebo nad osminu voľnej pamäte sa neprehrá (hlásenie).
- **Videá z krabičky sa zatiaľ neponúkajú** – ani priečinok `ORCHIDEA/VIDEA/`, do ktorého ich nahrávanie (H429)
  ukladá. Dôvod: prehrávač potrebuje súbor pripojený celý film, ale dátový oddiel nosiča systému sa pripája len na
  chvíľu a pod zámkom (počas filmu by čakalo ukladanie nastavení, šetrič aj všetko ostatné, čo kartu potrebuje).
  Rozhodnutie patrí časti kódu, ktorá kartu spravuje – pozri „Čo ostáva“. **Dovtedy video nahraté z telefónu v LÝRE
  nevidno**; z USB kľúča a z karty v otvore videá hrajú.
- Keď H429 umiestnenie zmení, stačí upraviť tabuľku (cesta, druh, meno albumu priamych súborov).
- **Spojenie s H429 po zlúčení vetiev:** LÝRA číta ten istý formát vlastnou čítačkou (vetva H429 v čase tejto práce
  nebola v základe). Po zlúčení (aktualizácia C, H439) berie `zdroje.rs` mená `.nazov` a `.nazvy` z
  `sklenik/klic/src/albumy.rs` (`SUBOR_NAZVU`, `SUBOR_NAZVOV`); korene sa dajú vziať odtiaľ tiež; mazanie z LÝRY by volalo
  `albumy::suhrn_mazania` a `albumy::zmaz` (dnes LÝRA nič nemaže). `ORCHIDEA/STIAHNUTE/` LÝRA nečíta (vyhradené).

### Čo si LÝRA pamätá

Malý súbor na karte ORCHIDEA: `ORCHIDEA/NASTAVENIA/LYRA/stav-1` a `-2` (dva sloty ako ostatné nastavenia). **Bez
mien:** posledná záložka, zoradenie, voľba menu a **odtlačky** (FNV-1a, 64 bitov) zariadenia, priečinkov, položiek
a videí s polohou. Poloha videa nezávisí od priečinka ani od zariadenia (kľúč je z mena, veľkosti a času súboru).
Zapisuje sa po videu a pri zavretí LÝRY, len keď sa niečo zmenilo.

## Chladný systém

- **Mimo otvorenej LÝRY nebeží nič** – žiadne vlákno, časovač ani pripojené zariadenie.
- Po zariadeniach sa pozerá raz za 3 s, len pri otvorenej LÝRE a svietiacom obraze, a číta sa len `sysfs` (zo
  zariadení nič).
- Zariadenie sa prejde **raz** (len mená, veľkosti a časy; najviac 20 000 súborov, 4 000 priečinkov, hĺbka 8).
- **Náhľady fotiek:** najprv **rýchly** – malý obrázok, ktorý fotoaparát uložil do súboru (stačí naň začiatok
  súboru a pár milisekúnd). **Ostrý** náhľad (jediná práca, ktorá zohrieva) sa robí až 0,4 s po poslednom klávese a
  podľa **tepelného strážcu**: pod jeho cieľom plynule, do 10 °C nad ním jeden za 1,5 s, vyššie stoja. Pripravujú
  sa len viditeľné fotky; v pamäti ich je najviac 96.
- Jedno vlákno práce s nízkou prioritou; počas videa a hudby náhľady stoja.
- Obrazovka nemá animácie ani bežiaci čas; po klávese sa prekreslí len to, čo sa zmenilo.

## Súkromie

Do denníka idú len **počty a časy** – nikdy mená súborov, priečinkov ani zariadení. Úloha prehrávača nesie cestu
len vnútri krabičky (štandardným vstupom), výpis úlohy ju neukazuje.

## Miesto pre Rádiá a Hry (bez prestavby)

Obrazovka s oboma záložkami už ráta (`Zalozka::Radia`, `Zalozka::Hry` – v skúškach aj v náhľadoch):

1. **Záložky sú údaj** – ktoré obrazovka ponúka, povie hostiteľ (`MojeMedia::nove(…, &zalozky, …)`); poradie je
   vždy Rádiá · Hudba · Videá · Fotky · Hry · Priečinky.
2. **Nepotrebujú zariadenie** (`Zalozka::zo_zariadenia`) – fungujú aj bez USB kľúča; žiadosť o obsah má miesto
   `MIESTO_BEZ_ZARIADENIA`, rad miest a zoradenie sa pri nich nekreslia.
3. **Obsah je zoznam od hostiteľa:** skupiny (obľúbené, krajiny, žánre; kategórie hier) ako priečinky, stanice a
   hry ako položky (`DruhPolozky::Stanica`, `DruhPolozky::Hra`); OK vráti `Prikaz::Otvor`.
4. Úloha, ktorá ich pridá, urobí: zoznam staníc či hier v hostiteľovi, spustenie po `Prikaz::Otvor`, vlastnú
   ikonu a nápovedu. Ak bude chcieť skupiny v rade nad obsahom (namiesto priečinkov), rad je vlastný kód obrazovky
   – stačí doň pridať prvky. Dlaždicu Rádiá na Domove môže mať aj tak (otvorí LÝRU na záložke Rádiá).

## Kde je čo v kóde

| Súbor | Čo robí |
|---|---|
| `tv/src/lyra/media.rs` | hlavná obrazovka (model: udalosť dnu, „čo prekresliť“ a príkaz von) |
| `tv/src/lyra/fotka.rs`, `hudba.rs` | fotka na celej obrazovke s prezentáciou; obrazovka hudby |
| `tv/src/lyra/texty.rs` | texty (čeština, slovenčina, angličtina) |
| `tv/tests/lyra_media.rs` | skúšky obrazoviek; `tv/examples/navrh_lyry/` kreslí náhľady |
| `sklenik/klic/src/tv_obrazovka/lyra_media.rs` | relácia v správcovi systému (KLÍČ): slučka, video, fotky, hudba |
| `…/lyra_media/zdroje.rs` | zariadenia zo `sysfs`, prehľad súborov, albumy, médiá v krabičke |
| `…/lyra_media/praca.rs` | vlákno práce: pripojenie, prehľad, náhľady, fotky, kópia skladby |
| `…/lyra_media/obrazky.rs` | náhľad z údajov fotoaparátu, natočenie, príprava fotky |
| `…/lyra_media/titulky.rs` | titulky zo súboru vedľa videa, prevod z Windows-1250 |
| `…/lyra_media/stav.rs` | posledné miesto a pamäť polohy na karte |
| `lyra/prud/src/subor.rs` | miestny súbor v prehrávači (adresa úlohy `subor:<cesta>`) |

Zásah do existujúceho kódu je malý: jedna vetva `Akcia::Spusti(Aplikacia::Lyra)` a riadok `mod` v
`tv_obrazovka.rs`, vetva adresy `subor:` v `lyra/prud/src/s3.rs`, napojenie textov v `tv/src/texty.rs` a jedna
podmienka v `prehravac.rs` (prehrávač zvuku s adresou súboru smie nechať obrazovku hostiteľovi, ako rádio IPTV).

## Čo je overené a čo nie

**Overené skúškami na počítači:** modely obrazoviek (ovládanie, dosiahnuteľnosť každého prvku šípkami, text v
bezpečnej ploche pri každej veľkosti písma, veľkosti televízora, režime a jazyku, čiastočné kreslenie rovnaké ako
celé, prázdne stavy), prehľad zariadenia a albumy, zariadenia zo `sysfs` (nosič systému a eMMC sa neponúknu),
stav a pamäť polohy, náhľad z údajov fotoaparátu a natočenie, titulky vedľa videa a prevod znakovej sady, adresa
miestneho súboru v prehrávači, poradie práce a pravidlo tepla.

**Neoverené – treba skúšku na krabičke:**

1. pripojenie skutočných zariadení (FAT, exFAT, NTFS; disk, ktorý sa roztáča) a čas prehľadu veľkého disku;
2. video zo súboru v prehrávači (štart, pretáčanie, titulky zo súboru, návrat do zoznamu, pamäť polohy);
3. hudba: prehrávač bez obrazovky pri držanej obrazovke relácie, prechod medzi skladbami, zhasnutie a rozsvietenie;
4. rýchlosť a teplota pri náhľadoch (koľko trvá ostrý náhľad 12 Mpx fotky, či pravidlo tepla stačí);
5. správanie pri vytiahnutí kľúča počas prehrávania a prehliadania;
6. médiá v krabičke na skutočnej karte (zámok karty spolu so šetričom a ukladaním nastavení).

## Čo ostáva (ďalšie kroky)

- **Rádiá** (výskum H430) a **Hry** (H435, H436) – záložky sú pripravené.
- **Pamäť náhľadov na karte.** Náhľady sú dnes len v pamäti (rýchly z fotoaparátu je okamžitý; ostrý sa po
  opätovnom otvorení robí znova). Návrh: `ORCHIDEA/PAMAT/LYRA/` na dátovom oddiele nosiča systému (nikdy na cudzom
  kľúči, nikdy v eMMC), kľúč = odtlačok mena, veľkosti a času súboru, limit veľkosti s vyhadzovaním najstarších –
  ako pamäť plagátov. Urobiť až po zmeraní na krabičke, či to treba.
- **Náhľady videí** – zatiaľ ikona (náhľad by znamenal dekódovať snímku; len pri nečinnosti a v chlade).
- **Videá z krabičky (`ORCHIDEA/VIDEA/`)** – treba rozhodnúť, ako držať dátový oddiel pripojený počas filmu:
  (a) správca karty s počítadlom – oddiel ostane pripojený len na čítanie, kým ho niekto potrebuje, a na krátky zápis
  sa prepne; (b) druhé pripojenie toho istého oddielu len pre prehrávač (jadro ho dovolí len s rovnakým režimom
  zápisu, takže značka „neodpojené čisto“ by na karte svietila celý film); (c) kópia do pamäte – len pre krátke
  zábery. Odporúčanie: (a), ako samostatná úloha so skúškou na krabičke. V LÝRE potom stačí riadok v tabuľke
  `KNIZNICA_KRABICKY` a cesta pre prehrávač.
- Súvislé prehrávanie priečinka videí; **mená skladieb a obaly zo značiek** súboru na cudzích zariadeniach (v
  krabičke titul dodá `.nazvy`; čítačka značiek v kóde je), náhodné poradie a opakovanie.
- **HEIC, GIF, BMP; WAV; AVI a staršie kodeky videa** – chýbajú dekodéry či čítačky.
- **Domov → Zdroje → USB kľúč** dnes prehrá „prvý film na kľúči“; mohlo by otvoriť LÝRU na Videách (jedna vetva
  v `tv_obrazovka.rs`; Domov patrí úlohe H410 – rozhodnutie vlastníka).
- **Nastavenia LÝRY** (dĺžka fotky v prezentácii, po koľkých sekundách zhasne obrazovka hudby), myš.
- **Dátum snímania** z údajov fotoaparátu v riadku pod fotkou (dnes dátum súboru) a zoradenie podľa neho.
- **Celý dátový oddiel nosiča systému ako miesto** – dnes sa z neho berú len priečinky z tabuľky vyššie (čo si
  človek na kľúč so systémom nakopíruje inam, LÝRA neukáže). Rozhodnutie spolu s H429.
- **Domáca sieť** ako ďalšie miesto (zdieľané priečinky).
- Výsledky vlákna práce dnes slučka vyzdvihuje sama (každých 40 ms, len kým sa pracuje); vlastná správa v kanáli
  slučky by to nahradila budením (zásah do `tv_obrazovka.rs` – vedome odložené).
