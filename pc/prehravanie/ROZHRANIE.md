# Rozhranie prehrávania vo Windows – návrh

*Vlákno B, 28. 12. 2026. Návrh na pripomienky: A (most a zdroje), C (stránka), D (zvuk a rad skladieb). Programovať sa
začne po ich odpovedi; do repozitára patrí preto, aby bol jeden platný text.*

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

| `urob` | Ďalšie polia | Čo sa stane |
|---|---|---|
| `prehrat` | `co`, nepovinne `od_ms` | začne hrať; predošlé sa ukončí. Bez `od_ms` od uloženého miesta, `0` = od začiatku |
| `pozastavit`, `pokracovat` | – | pri živej stanici s archívom pokračuje z miesta zastavenia |
| `zastavit` | – | koniec, obraz zmizne, miesto sa uloží |
| `posun` | `na_ms` alebo `o_ms` | na presné miesto, alebo o toľko dopredu či dozadu |
| `nazivo` | – | späť na živé vysielanie |
| `stopa` | `druh` (`zvuk`, `titulky`), `id` alebo `null` | iný zvuk, iné titulky, `null` = bez titulkov |
| `hlasitost` | `hodnota` 0–100 | platí hneď aj uložené nabudúce |
| `stlmit` | `ano` | hlasitosť ostáva zapamätaná |
| `dalsi`, `predosly` | – | podľa radu; keď rad nie je, chyba |
| `plocha` | `kde`: `{x,y,sirka,vyska}`, `"okno"` (celé okno) alebo `null` (skryť); nepovinne `za_ms` | kde v okne je obraz (časť 4) |
| `cela_obrazovka` | `ano` | celé okno na celú obrazovku a späť |

`co` je odkaz, ktorý stránka dostala od motora. Nikdy neobsahuje adresu:

```
{"druh":"stanica","kluc":"…"}          {"druh":"relacia","stanica":"…","od":1798450800}
{"druh":"film","kluc":"…"}             {"druh":"stiahnute","id":12}
{"druh":"radio","kluc":"…"}            {"druh":"skladba","kluc":"…"}
```

## 3. Stav

Po každej zmene príde udalosť s poľom `prehravac` a rovnakým obsahom. **Stránka sa nepýta dookola**: polohu si medzi
udalosťami dopočíta sama (`poloha_ms` + čas od prijatia, kým je stav `hra`). Preto program v pokoji nič neberie.

```
{"stav":"nic|nacitava|hra|pozastavene|skoncene|chyba",
 "co":{…}, "nazov":"…", "podnazov":"…",
 "zivo":true, "poloha_ms":734000, "trvanie_ms":3120000,
 "posun_od_ms":0, "posun_do_ms":734000,
 "stopy":[{"id":1,"druh":"zvuk","meno":"slovenčina","podrobnosti":"5.1 · Dolby Digital","oznacena":true}],
 "hlasitost":80, "stlmene":false,
 "obraz":{"sirka":1920,"vyska":1080,"hdr":false},
 "titulky":[{"od_ms":735200,"do_ms":737900,"text":"…","poloha":"dole"}],
 "farby":["#2a1b57","#1a6b75"],
 "chyba":{"text":"Stanica teraz nevysiela.","znova":true}}
```

- `trvanie_ms` je `null`, keď sa nedá zistiť. `posun_od_ms` a `posun_do_ms` ohraničujú, kam sa dá posunúť (archív).
- `stopy` majú rovnaké polia ako vo fronte Na stiahnutie.
- `titulky` = textové titulky najbližších sekúnd; stránka ich ukáže podľa polohy. Obrázkové titulky (DVB, PGS) kreslí
  motor priamo do obrazu, v stave nie sú.
- `farby` = dve prevládajúce farby obrazu, najviac raz za sekundu, pre jemné zafarbenie okna.
- `chyba.text` je veta pre človeka. `znova` = má zmysel ponúknuť Skúsiť znova.

## 4. Obraz pod stránkou – čo musí stránka dodržať

1. Kde je obraz, tam musí byť stránka **celá priehľadná** (aj `html` a `body`). Mimo obrazu má vlastné pozadie.
2. `plocha` je v bodoch obrazovky: `getBoundingClientRect()` × `devicePixelRatio`. Posiela sa pri zmene, nie pri každom
   prekreslení. Obraz cez celé okno stačí ohlásiť raz (`"kde":"okno"`), pri zmene veľkosti ho drží motor sám.
3. Zmenšenie do rohu animuje motor: stránka pošle cieľ a `za_ms` (napríklad 220) a svoje ovládanie hýbe rovnako dlho.
4. Nad obrazom smie byť čokoľvek polopriehľadné. **Rozmazanie pozadia (`backdrop-filter`) obraz nerozmaže**, lebo
   stránka jeho body nepozná; namiesto neho použiť polopriehľadnú farbu.
5. Obraz nesmie byť v časti, ktorá sa roluje: mešká za ňou o snímku.
6. Zaoblené rohy obrazu si stránka prekryje vlastnou farbou pozadia.

## 5. Zvuk – rozhranie pre LÝRU (D)

Rovnaké volania, aké má dnes `lyra-zvuk` na krabičkách, a rovnaké typy z `media::r5`. Jadro prehrávania sa nemení.

| Volanie | Význam |
|---|---|
| `najdi_vystup(rezim) -> VystupZvuku` | čo výstup prijme: formáty, frekvencie, kanály, priechod |
| `PrudZvuku::otvor(&NastavenieHdmi, rezim)` | otvorí predvolený výstup Windows |
| `zapis_hdmi(&ZvukHdmi, od_ramca) -> ramcov` | neblokuje; 0 = zásobník je plný |
| `cakanie() -> Duration` | ako dlho môže vlákno spať, kým treba doplniť (zásobník 0,5 s, dopĺňa sa v polovici) |
| `meranie() -> MeranieZvuku` | odovzdané rámce, oneskorenie a presný čas – z hodín zvukovej karty |
| `pauza(ano)`, `zahod()` | pozastavenie; zahodenie pri posune |
| `hlasitost(0.0–1.0)` | plynulo, bez lupnutia |

**Režimy:** `Zdielany` (predvolený; znejú aj ostatné programy, frekvenciu prevedie Windows) a `Vyhradny` (bitovo presne
a priechod Dolby Digital do zosilňovača; ostatné programy vtedy mlčia). Výhradný sa zapína len v nastaveniach.
Keď sa zmení predvolený výstup (slúchadlá), prúd vráti chybu `ZmenaVystupu` a volajúci ho otvorí znova z rovnakého miesta.

Mimo Windows je balík prázdny, motor LÝRY sa preto na Linuxe skúša s náhradným výstupom, ktorý len počíta rámce.
