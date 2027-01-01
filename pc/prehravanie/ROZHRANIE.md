# Rozhranie prehrávania vo Windows – návrh

*Vlákno B, 28. 12. 2026. Časti 2 až 4 odsúhlasili A a C (28. 12. 12:01, ich doplnky sú zapracované); na časť 5 odpovie D.
Stĺpec „Kedy“: **1** = prvá verzia prehrávača, **2** = hneď po nej, **3** = neskôr. Čo z toho už motor vie a ako sa
pripojí k programu, je v časti 6.*

## 1. Kto čo robí

| Časť | Kto | Čo |
|---|---|---|
| zdroj | A, D | z odkazu na stanicu, film alebo skladbu urobí prúd údajov; adresy a heslá ostávajú v motore |
| jadro | `media::prehravanie` (D) | kontajner, dekódovanie zvuku, hodiny zo zvuku, výber snímky – to isté jadro ako na krabičkách |
| výstup | `pc/prehravanie` (B) | zvuk cez WASAPI, dekódovanie grafickou kartou, obraz pod stránkou |
| ovládanie | stránka (C) | posiela príkazy, kreslí ovládanie a textové titulky nad obrazom |

## 2. Príkazy mosta

Rovnaký tvar ako dnešný most: príkaz `{"prikaz":"prehravac","urob":"…"}`, odpoveď `{"ok":…}` alebo `{"chyba":"…"}`.
Bez poľa `urob` vráti stav (časť 3).

| `urob` | Ďalšie polia | Čo sa stane | Kedy |
|---|---|---|---|
| `prehrat` | `co`, nepovinne `od_ms` | začne hrať; predošlé sa ukončí. Bez `od_ms` od uloženého miesta, `0` = od začiatku. Pri relácii sa dá namiesto `od_ms` poslať `od_relacie_ms`, čas od začiatku relácie | 1 |
| `pozastavit`, `pokracovat` | – | pri živej stanici s archívom pokračuje z miesta zastavenia | 1 |
| `zastavit` | – | koniec, obraz zmizne, miesto sa uloží | 1 |
| `posun` | `na_ms` alebo `o_ms` | na presné miesto, alebo o toľko dopredu či dozadu; ukáže prvú snímku **od** tohto času | 1 |
| `krok` | `o` (−250 až 250, okrem 0) | o toľko snímok; najprv pozastaví. Len súbor na disku | hotové |
| `usek` | `od_ms`, `do_ms` | zahrá úsek a pozastaví na jeho poslednej snímke; snímka na hranici patrí tam, kde je jej väčšia časť, ako pri strihu; zruší ho pauza, posun aj krok. Len súbor na disku | hotové |
| `nazivo` | – | späť na živé vysielanie | 1 |
| `stopa` | `druh` (`zvuk`, `titulky`), `id` alebo `null` | iný zvuk, iné titulky, `null` = bez titulkov | 1 |
| `hlasitost` | `hodnota` 0–200 | platí hneď aj uložené nabudúce; nad 100 sa zvuk zosilňuje až o 12 dB a špičky stráži obmedzovač (počuť asi o pol sekundy) | 1 |
| `stlmit` | `ano` | hlasitosť ostáva zapamätaná | 1 |
| `vyrovnanie` | `ano` | tiché dialógy hlasnejšie, výbuchy tichšie; len pri dielach s obrazom. Predvolene vypnuté, voľba platí aj nabudúce | hotové |
| `orezanie` | `ano` | orezať čierne pruhy, ktoré sú súčasťou obrazu. Predvolene vypnuté, voľba platí aj nabudúce | hotové |
| `vystupy` | – | odpoveď `{"vystupy":[{"id","meno","predvoleny"}]}`; pýtať sa pri otvorení ponuky | hotové |
| `vystup` | `id` alebo `null` (predvolený) | kam ide zvuk; prejde z rovnakého miesta, voľba platí aj nabudúce | hotové |
| `plocha` | `kde`: `{x,y,sirka,vyska}`, `"okno"` (celé okno) alebo `null` (skryť); nepovinne `za_ms` | kde v okne je obraz (časť 4) | 1 |
| `cela_obrazovka` | `ano` | celé okno na celú obrazovku a späť | 1 |
| `pomer` | `hodnota`: `povodny`, `vyplnit`, `16:9`, `4:3` | tvar obrazu v jeho ploche; nové dielo začne pôvodným | 1 |
| `udaje` | – | odpoveď pre okno Údaje: aký je obraz, kto dekóduje, počty snímok, kde a prečo obraz niečo vynechal alebo stíchol zvuk | 1 |
| `posun_stopy` | `druh`, `o_ms` | zvuk alebo titulky neskôr (kladné) či skôr; `0` = pôvodne | 2 |
| `verzia` | `id` alebo `null` (sama) | iná kvalita toho istého filmu z rovnakého miesta | 2 |
| `dalsi`, `predosly` | – | diel seriálu po tomto alebo pred ním, od zapamätaného miesta; keď nie je, chyba. Pri hudbe skladba z radu (po štyroch sekundách ide `predosly` na jej začiatok), pri rádiu susedná stanica | 2, hotové |
| `vypnut_o` | `min` (1 až 1440), alebo `po_dieli: true`, alebo `min: null` (zrušiť) | časovač v motore, funguje aj pri skrytej stránke | 2, hotové |
| `rychlost` | `hodnota` 0,5–2 | zvuk bez zmeny výšky | 3 |
| `vlastne_okno` | `ano` | samostatné malé okno, ktoré ostáva navrchu | 3 |

**Titulky sa zapínajú samy** pri otvorení diela a po každej zmene zvuku. Kedy, hovorí nastavenie
`{"prikaz":"nastav","kluc":"titulky_kedy","hodnota":"auto|vzdy|nikdy"}` (je aj v odpovedi `nastavenia`); zmena platí od
ďalšieho diela. `auto` = Keď treba: k zvuku v cudzom jazyku plné titulky, k slovenskému a českému len preklad cudzích
viet. Jazyky idú v poradí z Nastavení. Čo si človek vyberie príkazom `stopa`, platí do ďalšej zmeny zvuku.

`co` je odkaz, ktorý stránka dostala od motora. Nikdy neobsahuje adresu:

```
{"druh":"stanica","kluc":"…"}          {"druh":"relacia","stanica":"…","od":1798450800,"do":1798456200}
{"druh":"film","kluc":"…"}             {"druh":"stiahnute","id":12}
{"druh":"radio","kluc":"…"}            {"druh":"skladba","kluc":"…"}
{"druh":"kn_film","kluc":"…"}          {"druh":"kn_diel","kluc":"…","verzia":"…","zvuk":2,"titulky":"sk"}
```

- `relacia`: `od` a nepovinné `do` v sekundách UTC, ako v archíve staníc. S `do` pozná motor koniec aj bez TV programu.
- `stiahnute.id` = číslo položky vo fronte Na stiahnutie. Keď bol súbor presunutý alebo zmazaný, príde `chyba` a
  `znova` je `false`.
- `kn_film`, `kn_diel` = titul z Kinovny. Nepovinné `verzia` a `zvuk` sú `id` z podrobností titulu, `titulky` je jazyk
  alebo `nikdy`. Miesto, kde divák skončil hoci na inom zariadení, dodá server; `od_ms` ho prepíše. Kým server odpovie,
  je stav `nacitava`. Titulky mimo súboru sa stiahnu, až keď sa majú ukázať.
- `skladba`, `radio` = hudba v počítači a rádiá (H492, `docs/lyra-windows.md`). Skladby púšťa stránka príkazom `ly_prehrat`,
  aby bolo čo hrať potom; prehrávač potom ide po rade **sám, aj bez stránky**. Ako: `Dielo` má `po_konci` a `po_chybe`,
  odkazy tvaru `{"druh":"rad","krok":"dohrala"}`, ktoré si prehrávač po konci pustí. Čo z nich naozaj hrá, povie motor
  v `Dielo::co` a to vidí aj stránka. Prázdny text chyby znamená, že rad sa skončil: stav je `skoncene`, nie `chyba`.
  Časovač `po_dieli` rad zastaví po tejto skladbe.
- **Hudba bez medzery** (H494): prehrávač si ďalšiu skladbu radu pripraví pred koncom hrajúcej. Pre stránku sa nič nemení:
  dostane udalosť, v ktorej je naraz nový `co`, `nazov`, `podnazov`, `trvanie_ms` a `poloha_ms`, presne vtedy, keď skladba
  zaznie; `nacitava` medzi nimi nepríde. Medzi skladbami s rôznou frekvenciou môže byť krátke ticho.
- **Jedno spojenie na účet IPTV:** pred stanicou, reláciou alebo filmom z IPTV pozastaví motor sťahovanie z toho istého
  účtu a po `zastavit` ho obnoví. Robí to front (A); prehrávač si vypýta zdroj a počká na odpoveď.

## 3. Stav

Po každej zmene príde udalosť s poľom `prehravac` a rovnakým obsahom. **Stránka sa nepýta dookola**: polohu si medzi
udalosťami dopočíta sama (`poloha_ms` + čas od prijatia, kým je stav `hra`). Preto program v pokoji nič neberie.

```
{"stav":"nic|nacitava|hra|pozastavene|skoncene|chyba", "pokus":1,
 "co":{…}, "nazov":"…", "podnazov":"…",
 "zivo":true, "poloha_ms":734000, "snimka_od_ms":null, "trvanie_ms":3120000,
 "posun_od_ms":0, "posun_do_ms":734000, "relacia":null,
 "stopy":[{"id":1,"druh":"zvuk","meno":"slovenčina","podrobnosti":"5.1 · Dolby Digital","oznacena":true,"posun_ms":0}],
 "hlasitost":80, "stlmene":false, "vyrovnanie":false, "orezanie":false, "vystup":null,
 "pomer":"povodny", "rychlost":1, "cela_obrazovka":false,
 "obraz":{"sirka":1920,"vyska":1080,"hdr":false}, "pozadu_ms":0, "upozornenie":null,
 "titulky":[{"od_ms":735200,"do_ms":737900,"text":"…","kurziva":false,"poloha":"dole"}],
 "kapitoly":[{"od_ms":0,"nazov":"…"}], "uvod":{"od_ms":61000,"do_ms":95000}, "zaver":null,
 "verzie":[{"id":3,"meno":"Full HD","oznacena":true}],
 "predosly":null, "dalsi":{"nazov":"…"},
 "vypnut_o":{"zostava_min":25,"po_dieli":false}, "vlastne_okno":false,
 "farby":["#2a1b57","#1a6b75"],
 "chyba":{"text":"Stanica teraz nevysiela.","znova":true}}
```

- `cela_obrazovka` hovorí stránke, čo má urobiť Esc: najprv zrušiť celú obrazovku, až potom zatvoriť prehrávač.
- `pozadu_ms` má len živá stanica: o koľko je kvôli pozastaveniu za vysielaním. `upozornenie` = hrá sa, ale niečo chýba
  (napríklad zvukový výstup).
- `snimka_od_ms` = kde sa začína snímka, ktorú pri pozastavení naozaj vidno; inak `null`. **Strih:** „Začína tu“ je
  `snimka_od_ms`, „Končí tu“ (aj s touto snímkou) je `snimka_od_ms` + dĺžka snímky z údajov strihu. Krok pošle stránka
  ako `krok` s `o` 1 alebo −1, nie ako `posun` o 40 ms: ten pri 23,976 snímkach za sekundu občas snímku zopakuje.
  Kroky, ktoré prídu rýchlejšie, ako sa stihnú ukázať, sa sčítajú.
- `vystup` je `id` vybraného výstupu zvuku. Keď nie je v zozname `vystupy`, nie je práve pripojený: hrá predvolený a po
  pripojení sa zvuk sám vráti. Mená výstupov patria len na obrazovku, nie do hlásení o chybe ani do denníka.
- `nacitava` príde aj uprostred hrania, keď zo siete nič nechodí a obraz stojí; potom je zase `hra`.
- Po `skoncene` a `chyba` sú spojenie, zvuk aj karta uvoľnené, stav ostáva. `pokracovat` potom pustí dielo znova: po konci
  od začiatku, po chybe od miesta, kde sa skončilo.
- `relacia` = `{od_ms, do_ms}`: kde v zázname z archívu je samotná relácia; pred ňou a za ňou je kúsok vysielania navyše.
  Inak `null`.
- `trvanie_ms` je `null`, keď sa nedá zistiť. `posun_od_ms` a `posun_do_ms` ohraničujú, kam sa dá posunúť (archív).
- `pokus` = koľký raz sa motor pokúša načítať; od 2 môže stránka napísať, že to skúša znova.
- `stopy` majú rovnaké polia ako vo fronte Na stiahnutie a navyše `posun_ms`; titulky aj `vynutene` (len cudzie reči).
- `kapitoly` sú prázdne, keď ich súbor nemá alebo má len jednu. Na kapitolu sa prejde príkazom `posun` s jej `od_ms`.
- `uvod` a `zaver` sú úseky na preskočenie: ukázať Preskočiť úvod, kým je poloha v úseku, a klik pošle `posun` na jeho
  `do_ms`. Pri titule z Kinovny ich povie server, inak sa poznajú podľa názvu kapitoly (Intro, Opening, Credits…); bez
  toho sú `null`, program si nič nedomýšľa.
- `predosly` a `dalsi` = `null` znamená tlačidlo neukázať. Majú ich len diely seriálov z IPTV a Kinovny; stanice prepína stránka
  sama podľa zoznamu, ktorý má človek pred sebou.
- **Ďalší diel sám:** kartu s odpočtom ukazuje stránka od `zaver.od_ms`, inak na konci dielu, a potom pošle `dalsi`.
  Keď je `vypnut_o.po_dieli` pravda, nesmie ani odpočítavať, ani ďalší diel pustiť.
- `vypnut_o` je `null`, keď časovač nebeží. `zostava_min` sú začaté minúty; po každej príde nový stav. Po uplynutí
  prehrávanie skončí ako po `zastavit` a miesto sa uloží. Minúty platia aj po prechode na iné dielo, `po_dieli` zruší
  `zastavit` alebo ďalšie dielo pustené po konci.
- Polia, ktoré motor ešte nevie, v stave chýbajú; stránka vtedy príslušné ovládanie neukáže.
- `titulky` = textové titulky najbližších sekúnd; stránka ich ukáže podľa polohy. Obrázkové titulky (DVB, PGS) kreslí
  motor priamo do obrazu, v stave nie sú.
- `farby` = dve prevládajúce farby obrazu, najviac raz za sekundu, pre jemné zafarbenie okna.
- `chyba.text` je veta pre človeka. `znova` = má zmysel ponúknuť Skúsiť znova.

## 4. Obraz pod stránkou – čo musí stránka dodržať

1. Kde je obraz, tam musí byť stránka **celá priehľadná** (aj `html` a `body`). Mimo obrazu má vlastné pozadie.
2. `plocha` je v bodoch obrazovky: `getBoundingClientRect()` × `devicePixelRatio`. Posiela sa pri zmene, nie pri každom
   prekreslení. Obraz cez celé okno stačí ohlásiť raz (`"kde":"okno"`), pri zmene veľkosti ho drží motor sám.
3. Zmenšenie do rohu animuje motor: stránka pošle cieľ a `za_ms` (napríklad 220) a svoje ovládanie hýbe rovnako dlho
   krivkou `cubic-bezier(.333, 1, .667, 1)`, ktorá sa s motorom presne zhoduje.
   Keď sa počas pohybu zmení veľkosť okna (F11), motor pokračuje z miesta, kde obraz práve je, k cieľu prepočítanému na
   nové okno: `"okno"` si prepočíta sám, pri obdĺžniku mu stránka pošle nový cieľ a pohyb nezačína odznova.
4. Nad obrazom smie byť čokoľvek polopriehľadné. **Rozmazanie pozadia (`backdrop-filter`) obraz nerozmaže**, lebo
   stránka jeho body nepozná; namiesto neho použiť polopriehľadnú farbu.
5. Obraz nesmie byť v časti, ktorá sa roluje: mešká za ňou o snímku.
6. Zaoblené rohy obrazu si stránka prekryje vlastnou farbou pozadia.

## 5. Zvuk – rozhranie pre LÝRU (D)

Rovnaké volania, aké má dnes `lyra-zvuk` na krabičkách, a rovnaké typy z `media::r5`. Jadro prehrávania sa nemení.

| Volanie | Význam |
|---|---|
| `najdi_vystup(rezim, id) -> VystupZvuku` | vybraný výstup, a keď chýba, predvolený; čo prijme: formáty, frekvencie, kanály, priechod |
| `zariadenia() -> Vec<Zariadenie>` | všetky zapnuté výstupy: `id`, meno, ktorý je predvolený |
| `PrudZvuku::otvor(&VystupZvuku, &NastavenieHdmi)` | otvorí nájdený výstup |
| `zapis_hdmi(&ZvukHdmi, od_ramca) -> ramcov` | neblokuje; 0 = zásobník je plný |
| `rozbehni()` | začne hrať, čo je v zásobníku; zápis sám hranie nespustí, aby sa zvuk nerozbehol s malou zásobou |
| `cakanie() -> Duration` | ako dlho môže vlákno spať, kým treba doplniť (zásobník 0,5 s, dopĺňa sa v polovici) |
| `meranie() -> MeranieZvuku` | odovzdané rámce, oneskorenie a presný čas – z hodín zvukovej karty |
| `pauza(ano)`, `zahod()` | pozastavenie; zahodenie pri posune |
| `hlasitost(0.0–1.0)` | plynulo, bez lupnutia |

**Režimy:** `Zdielany` (predvolený; znejú aj ostatné programy, frekvenciu prevedie Windows) a `Vyhradny` (bitovo presne
a priechod Dolby Digital do zosilňovača; ostatné programy vtedy mlčia). Výhradný sa zapína len v nastaveniach.
Keď sa zmení predvolený výstup (slúchadlá), prúd vráti chybu `ZmenaVystupu` a volajúci ho otvorí znova z rovnakého miesta.

Mimo Windows je balík prázdny, motor LÝRY sa preto na Linuxe skúša s náhradným výstupom, ktorý len počíta rámce.

**Hudba z karty LÝRA** (`Nastavenie.hudba`, typ `prehravac::nadvazanie::Hudba`; opis `docs/lyra-windows.md`):

| Kde | Čo |
|---|---|
| `Hudba.ovladanie` | `lyra_ladenie::hudba::OvladanieHudby`: jedno pre celý program; nesie voľby, odhad hlasitosti, tón A a stĺpce vizualizéra |
| `Hudba.cislo`, `Stav.dielo` | číslo hrajúcej skladby, vždy vyššie než predošlé; zmena znamená, že práve zaznela ďalšia |
| `Stav.ziadost_dalsej` | každé nové číslo = slučka chce vedieť, čo má hrať potom; posiela ju, len keď je `Hudba.nadvazuje` |
| `Prikaz::Dalsia(Option<Nasledujuca>)` | odpoveď. `zdroj` sa otvára z vlákna zvuku, súbor preto treba raz otvoriť vopred; `plati` musí byť rýchle |
| `Prikaz::DalsiaZnova` | rad sa zmenil: čo platí, ostane, inak si slučka vypýta inú |
| `Prikaz::BezDalsej` | po tejto skladbe skončiť |
| `Prikaz::ZvukHudby` | vyrovnanie a 432 Hz počas hrania |
| `odhad::s_odhadom` | zdroj, ktorý pri prvom otvorení odhadne hlasitosť skladby bez značky ReplayGain |

Hudba ide do výstupu v 32 bitoch, aby skladby so 16 a 24 bitmi mohli nadväzovať. Vo výhradnom režime sa nový výstup pred
koncom starého otvoriť nedá; skladba s inou frekvenciou potom začne bežnou cestou.

## 6. Prehrávač v kóde – ako ho pripojiť (A)

Hotové typy v `orchidea-prehravanie` (všetko beží na vlastnom vlákne, volania nečakajú):

```rust
let plocha = Arc::new(Plocha::nova(&grafika, hwnd, Sposob::Kompozicia, (1280, 720))?); // vlákno okna
plocha.nastav_oblast(Some(cele_okno))?;   // znova pri každej zmene okna; tvar obrazu si dopočíta sama
plocha.ukaz(true)?;
let p = Prehravac::spusti(Nastavenie { zdroj, od_ns, povod, hlasitost, vystup, rezim, volby, titulky, grafika, plocha, karta, na_hdr, orezat, hudba }, |stav| …)?;
p.prikaz(Prikaz::Pozastav(true));
```

- **V programe je to zapojené** v `pc/okno/src/prehravac`: `prikazy.rs` (časť 2), `stav.rs` (časť 3), `riadic.rs` (vlákno,
  ktoré diela púšťa, ukončuje a pamätá si miesto) a `obraz.rs` (plocha, karta, prehrávač).
- **`zdroj`** je funkcia, ktorá zakaždým otvorí dielo od začiatku a vráti `Box<dyn Kontajner>`. Číslo, ktoré dostane, je
  stopa zvuku vybraná človekom (stanice majú každý jazyk vo vlastnom prúde). Chyba `NejdeOtvorit` nesie vetu a príznak,
  či má zmysel skúšať to znova. Volá sa aj pri zmene
  zvukového výstupu alebo stopy; predošlý kontajner je vtedy už zavretý, takže spojenie je stále len jedno. Čítanie zo
  siete nesmie čakať: kontajner nad `lyra/prud` vráti „zatiaľ nič“ a slučka to skúsi o 50 ms.
- **`povod`**: `Subor` (na disku, smie sa otvoriť aj druhýkrát), `Siet` (film, relácia z archívu; vždy len jedno
  spojenie) alebo `Zive` (stanica). Pri `Zive` sa posun neurobí. Keď sa spojenie
  preruší alebo 10 sekúnd nič neposiela, slučka zavolá `zdroj` znova po 1, 2, 4, 8 a 15 sekundách, potom skončí chybou;
  `Stav.pokus` je číslo pokusu. `Stav.pozadu_ns` hovorí, o koľko je obraz po pozastavení za vysielaním, a `Nazivo` otvorí
  stanicu nanovo (ak je pozadu aspoň o sekundu).
- **`titulky`** = funkcia, ktorá k stope zvuku vyberie titulky (`TitulkyKZvuku`); `None` = začne sa bez nich. Slučka ju
  zavolá na začiatku a po každej zmene zvuku. Čo si človek vybral sám, platí dovtedy.
- **`Prikaz`**: `Pozastav`, `Posun` (od začiatku), `PosunO`, `Krok` (o snímky), `Usek` (od, do),
  `Nazivo`, `Hlasitost` (`Hlasitost::z_posuvnika` prevedie 0–200), `Vystup`, `Orezat`, `Zvuk` a `Titulky` (index stopy), `PosunZvuku` a
  `PosunTitulkov` (kladné = neskôr), `Stav` (ohlásiť aj bez zmeny), `Koniec`.
- **`Stav`** príde pri každej zmene, nie pri plynutí času: fáza, poloha, trvanie, stopy (`media::stopa::Stopa`),
  zvolené stopy, najbližšie textové titulky (`je_kurzivou`, `je_hore`), upozornenie a počty snímok. Pre okno Údaje:
  `vynechania` (posledných 8 miest: poloha, počet snímok, dôvod slovom cez `dovod.text()`, medzera v ms), `prerusenia`
  (to isté pre zvuk),
  `obraz` (rozmer, bity, HDR), `dekoduje_karta`, `karta_zlyhala` a `praca` (čas po častiach, počet zobudení).
- **HDR10** sa prevádza na bežnú obrazovku podľa jasu, s akým bol film pripravený (z obrazu; bez údaja 1 000 cd/m²).
  Farby hovorí kontajner, a čo neuvádza, to obraz. V `udaje` je to pole
  `obraz: {sirka, vyska, bitov, farby: "bezne|hdr10|hlg", jas, na_hdr}`; kým obraz nebol, `null`. **HLG** (HDR
  z vysielania) sa prevádza rovnako, jas mu dáva norma.
- **Obrazovka so zapnutým HDR** (`Nastavenie.na_hdr`, nastavenie `hdr_obrazovka`, predvolene vypnuté): film v HDR ide
  na ňu bez prevodu na bežný obraz. Čo je jasnejšie, než obrazovka zvládne, sa stíši podľa ITU-R BT.2390; film, ktorý
  zvládne celý, ide bez zmeny. Biela v obrázkových titulkoch má 203 cd/m². Či je HDR zapnuté, sa overuje pri filme
  štyrikrát za sekundu, takže vypnutie HDR aj presun okna na inú obrazovku sa prejavia do ďalšej snímky (pri pauze až
  po pokračovaní). Bežný film sa nemení, na takej obrazovke ho upraví systém. `na_hdr` v `udaje` je jas obrazovky,
  s ktorým sa kreslí, inak `null`.
- **Vyrovnanie hlasitosti** (`lyra/ladenie/src/film.rs`): hlasitosť podľa ITU-R BS.1770 za posledné 3 sekundy sa vedie
  k −18 LUFS, najviac o 12 dB hore a 15 dB dole. Zosilňuje sa pomaly, náhly výbuch sa stíši do pol sekundy, tiché
  pozadie sa nezosilňuje. Kým nie je zapnuté, zvuk úpravou vôbec nejde; zapnuté stojí pod 1 % jedného jadra
  (zmerané 0,4 % stereo, 0,9 % 5.1). Hudba bez obrazu sa ním nevyrovnáva, karta LÝRA má vlastné (`ly_zvuk`).
- **Orezanie čiernych pruhov** (`src/pruhy.rs`): karta dva razy za sekundu nájde najjasnejší bod každého riadka
  a stĺpca. Pruhy na oboch stranách, ktoré šesť sekúnd stoja, sa odrežú; keď sa v nich niečo objaví (scéna cez celú
  obrazovku, titulky), vráti sa celý obraz hneď a ďalší pokus sa robí až po dlhšom čase. Väčší obraz z toho je na
  širokom monitore, pri filme s okrajom dookola a pri `vyplnit`; film 2,40 : 1 na obrazovke 16 : 9 väčší byť nemôže.
  Zmena v pauze sa ukáže až po pokračovaní. `udaje.obraz.orezany` = `{sirka, vyska}` bez pruhov alebo `null`.
- **Súbor z disku zabaľ do `citanie::Dopredu`** (`kontajner::otvor(Dopredu::novy(SuborovyZdroj::otvor(…)?), …)`).
  Ďalšie megabajty potom číta vlákno na pozadí a pomalý disk alebo súbor na inom počítači nezastaví obraz.
- **Do `Cargo.toml` programu patrí** táto časť; bez nej stojí dekodér H.264 asi o dve tretiny viac procesora:

  ```toml
  [profile.release.package.orchidea-h264-dekoder]
  codegen-units = 1
  overflow-checks = false
  ```
- **Stránka nech pri skrytom ovládaní nerobí nič:** žiadny opakovaný časovač ani otázky motoru.
- **Plocha** musí zaniknúť až po prehrávači a na vlákne okna.
- **Grafická karta môže počas filmu zmiznúť** (aktualizácia ovládača, odpojený dok). Prehrávač si obraz vytvorí znova
  sám, zvuk hrá ďalej; program nerobí nič, `Plocha` ostáva tá istá. `grafika` z `Nastavenia` potom už neplatí.
- **`karta: KartaVie`** = čo smie dekódovať grafická karta. Program to nezisťuje podľa značky: na začiatku zavolá mimo
  vlákna okna `windows::skuska_karty::zisti(&subor)` (balík s vlastnosťou `ukazky`). Karta pritom dekóduje desať krátkych
  umelých ukážok a musí dať presne rovnaké snímky. Trvá to len prvýkrát a po výmene karty alebo ovládača, výsledok je
  v súbore, ktorý určí program. Kým výsledok nie je, použiť `KartaVie::default()`, dekóduje procesor.
- **Keď karta pri filme zlyhá,** procesor zopakuje dekódovanie od poslednej kľúčovej snímky a nadviaže na tom istom
  mieste; zvuk sa nepreruší. Dôvod je v `Stav.karta_zlyhala`: program vtedy zmaže súbor s výsledkom, aby sa karta pri
  ďalšom spustení vyskúšala znova. HEVC procesor zatiaľ nevie, hrá potom len zvuk a stav to povie.
- **Výsledok skúšky** je `karta_vie::Skuska`: pre H.264, HEVC a HEVC s 10 bitmi `VPoriadku`, `Nevie`, `InyObraz` alebo
  `Zlyhala`; `vie()` z neho urobí `KartaVie`. Podľa neho sa rozhoduje aj kontrola počítača (časť 7).
- **Obraz, ktorý program nevie,** dielo nezastaví: hrá zvuk a dôvod je v `Stav.upozornenie`.

| Z tabuľky príkazov | Stav |
|---|---|
| `prehrat`, `pozastavit`, `pokracovat`, `zastavit`, `posun`, `stopa`, `hlasitost`, `stlmit`, `vyrovnanie`, `orezanie`, `vystup`, `vystupy`, `cela_obrazovka` | motor vie |
| `plocha` | motor vie: `Plocha::nastav_oblast` hneď, `presun_do(oblast, za_ms)` plynulo |
| `pomer` | motor vie: `Plocha::nastav_tvar`; pri `vyplnit` presah zakryje okraj okna alebo nepriehľadná časť stránky |
| `posun_stopy` | motor vie: zvuk najviac o 2 s, titulky najviac o minútu. Titulky skôr: zo súboru so zoznamom (bežné MKV) ľubovoľne, inak asi o pol sekundy |
| `nazivo` | motor vie; samotné sieťové čítanie stanice je na strane programu (`zdroj`) |
| titulky | motor vie: textové (SRT, ASS, WebVTT, MP4, teletext) posiela stránke, obrázkové (PGS z Blu-ray, VobSub z DVD, DVB z vysielania) kreslí sám. Ponuku robiť cez `prehravac::titulky::popis`, ktorý vynechá, čo motor nevie |
| súbory | MKV (aj staré, prevedené z AVI), WebM, MP4, MOV, TS, M2TS, MPG, VOB, FLV, AVI; hudba MP3, FLAC, M4A, OGG, OPUS, WAV, AIFF |
| obraz | MPEG-2 a MPEG-1 procesorom (1080i asi 7 ms na snímku, zmerané), MPEG-4 časť 2 (DivX od verzie 4, Xvid) procesorom (720p asi 4 ms), VP8 zo starších súborov WebM (1080p asi 12 ms), Motion JPEG zo starých fotoaparátov (720p asi 10 ms), H.264 procesorom, aj prekladaný (1080i, 576i); H.264 a HEVC (8 aj 10 bitov) grafickou kartou overené na skutočnej karte 29. 12. 2026; iní výrobcovia a staršie karty ešte nie |

Najkratší vzor zapojenia je `skuska-prehravania/src/okno.rs`, program používa `pc/okno/src/prehravac`.

## 7. Kontrola počítača

Program po spustení na pozadí zistí, čo by kazilo prehrávanie. **Iba číta**, nič neinštaluje a výsledok ostáva
v počítači. Pravidlá sú v `src/kontrola.rs`, otázky na Windows v `src/windows/kontrola.rs`, program ju má
v `pc/okno/src/kontrola.rs`.

| Príkaz | Čo sa stane |
|---|---|
| `{"prikaz":"kontrola"}` | posledný výsledok |
| `… "urob":"znova"` | nová kontrola aj so skúškou karty (tá sa vynechá, kým sa prehráva); výsledok príde ako udalosť |
| `… "urob":"otvor","id":"…"` | otvorí miesto vo Windows, ktoré patrí k nálezu; s `"inak":true` druhú možnosť |
| `… "urob":"zavri","id":"…"` | na tú istú vec sa program už sám neozve |

Odpoveď aj udalosť `{"kontrola":…}` majú rovnaký tvar:

```
{"bezi":false,"nalezy":[{"id":"grafika-ovladac","nadpis":"…","veta":"…","upozornit":true,"tlacidlo":"…","inak":"…"}]}
```

- **`upozornit: true`** = ukázať samo, jedna veta a tlačidlo. Ostatné nálezy patria len do Nastavení, riadok Kontrola
  počítača s tlačidlom Skontrolovať znova. Prázdny zoznam = všetko potrebné je v poriadku.
- **`tlacidlo`** je text tlačidla alebo `null`; **`inak`** je druhá možnosť, keď Windows nič nenájde (stránka výrobcu
  karty). Adresu stránka nepozná a poslať ju nemôže.
- Po spustení príde udalosť, len keď je na čo upozorniť.

| `id` | Kedy | Samo |
|---|---|---|
| `grafika-ovladac` | kartu obsluhuje základný adaptér Microsoftu alebo nemá ovládač | áno |
| `grafika-porucha` | Windows hlási chybu jedinej karty | áno |
| `grafika-vypnuta` | kartu niekto vypol v Správcovi zariadení | nie |
| `karta-zlyhala` | karta pri skúške na ukážkach zlyhala alebo dala iný obraz | áno |
| `zvuk-porucha` | zvuk nemá kam hrať a zvukové zariadenie hlási chybu | áno |
| `zvuk-vystup` | zvuk nemá kam hrať, napríklad odpojené slúchadlá | nie |
| `obrazovka` | menej ako 50 obnov za sekundu, hoci monitor vie viac | nad 25 obnov |
| `na-dialku`, `setric` | vzdialená plocha, šetrič batérie | nie |

Keď aspoň jedna grafická karta funguje, chyby ostatných sa nehlásia. Karta, ktorá len niečo nevie, nie je porucha.
