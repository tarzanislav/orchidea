# ORCHIDEA pre Windows sa aktualizuje sama (H507)

Program raz denne pozrie, či je nová verzia, stiahne ju a nainštaluje, keď ho zavrieš. **Prijme len to, čo podpísal
vlastník dvoma podpismi naraz** (`docs/dvojpodpis.md`). Podpis je povinný od prvej verzie, ktorá sa vie aktualizovať; cesta
bez podpisu neexistuje. Nič sa neodosiela: sú to len dve požiadavky GET na verejné vydanie na GitHube, bez údajov
o počítači a používateľovi.

Kód: `aplikacia/aktualizacia` (motor, strážca), `sklenik/korene/src/vydanie_windows.rs` (tvar vydania),
`pc/okno/src/aktualizacia.rs` (spojenie s oknom), `sklenik/zberac/src/vydanie_windows.rs` (podpis u vlastníka).

## Ako to ide

1. **Kontrola** – prvá minútu a pol po spustení, ďalej raz za deň a na požiadanie. Stiahne sa `stav-windows.txt`: stav aj podpis
   v jednom súbore. Musia platiť oba podpisy v kontexte `ORCHIDEA windows v2`, verzia musí byť novšia ako bežiaca, nie staršia
   ako najvyššia už prijatá a nesmie byť medzi tými, ktoré na tomto počítači nenabehli.
2. **Stiahnutie** – najviac 4 MB/s, vo vlákne s najnižšou prednosťou, len keď sa nič neprehráva (ani pozastavené)
   a nesťahuje. Prerušené sa nadviaže. Celý súbor sa porovná s podpísanou veľkosťou a odtlačkom BLAKE3.
3. **Inštalácia** – po zavretí programu, alebo hneď po „Nainštalovať teraz“. Program skopíruje sám seba do
   `ORCHIDEA-aktualizacia.exe` vo svojom priečinku a spustí ju ako **strážcu**. Ten všetko overí znova vlastným overením,
   inštalátor si zamkne (nikto ho nesmie zmeniť, premenovať ani zmazať) a až potom povie programu, že sa smie zavrieť.
   Inštalátor beží s `/S /UPDATE /D=<priečinok>`: bez otázok, bez práv správcu.
4. **Skúška** – po zavretí sa nová verzia spustí bez okna v prázdnom profile, načíta stránku, potvrdí a skončí; prvé
   skutočné otvorenie aktualizáciu uzavrie. Po „Nainštalovať teraz“ sa otvorí rovno okno.
5. **Návrat** – keď nová verzia spadne, nespustí sa alebo do 3 minút nepotvrdí, že beží, strážca vráti seba ako
   `ORCHIDEA.exe` a **nastavenia spred nej**. Zlá verzia sa už neponúkne. To isté platí, keď sa trikrát otvorí a nikdy
   nenabehne. Čo zapísala nová verzia, ostane odložené v `nastavenia-novsie`.

Kto program otvorí počas inštalácie, dostane ho hneď po nej. Pri vypínaní počítača sa neinštaluje. Otvorené okno zberača
inštaláciu odloží. Program rozbalený zo ZIP sa sám neprepisuje, len povie, že je nová verzia.

## Súbory

| kde | čo |
|---|---|
| `%LOCALAPPDATA%\ORCHIDEA-aktualizacia\zaznam.txt` | vypínač, posledná kontrola, najvyšší prijatý čas, zlyhané verzie, rozrobený krok |
| `…\vydanie.txt`, `…\instalator\` | overené vydanie a jeho inštalátor; ten je v priečinku sám |
| `…\nastavenia-predosle\`, `…\nastavenia-novsie\` | kópie nastavení (bez obrázkov a zoznamov, ktoré sa dajú stiahnuť znova) |
| `%LOCALAPPDATA%\ORCHIDEA\ORCHIDEA-aktualizacia.exe` | predošlá verzia na návrat |

Odinštalovanie ich zmaže, nastavenia používateľa nechá.

## Tvar vydania

Vydanie na GitHube `windows-stabilne` (pre všetkých) a `windows-skuska` (kto si zapne skúšobné verzie). Súbory sú v oboch
rovnaké: `ORCHIDEA-instalator-<verzia>.exe` a `stav-windows.txt`:

```text
vydanie=orchidea-windows-1
verzia=<začiatok odtlačku commitu>
cas=<čas zostavenia, sekundy od 1970>
velkost=<bajty inštalátora>
blake3=<64 malých šestnástkových číslic>
najstarsi=<najstaršia verzia, z ktorej sa dá prejsť priamo; 0 = z každej>
<dvojitý podpis, 10 722 bajtov, podpisuje všetko pred ním>
```

`najstarsi` je na chvíľu, keď sa z veľmi starej verzie už nedá prejsť priamo: program vtedy povie, že treba inštalátor
spustiť ručne. Zadá sa riadkom `najstarsi=` vo `vydanie.txt` z CI.

**Stiahnuť zlú verziu z ponuky:** zmaž vydanie na GitHube. Kto ju má len stiahnutú, zahodí ju pri najbližšej kontrole. Kto ju už
má nainštalovanú, dostane opravu až s novšou verziou – späť na staršiu sa nikdy neprechádza na diaľku.

## Príkazy a stav pre stránku (vlákno C)

Príkaz ide cez `most` ako ostatné, odpoveď je `{"ok":<stav>}` alebo `{"chyba":"<veta pre človeka>"}`.

| príkaz | čo urobí |
|---|---|
| `{"prikaz":"aktualizacia"}` | vráti stav |
| `… "urob":"skontroluj"` | pozrie hneď (a stiahne, aj keď je vypínač vypnutý) |
| `… "urob":"nainstaluj"` | nainštaluje teraz; program sa o chvíľu sám zavrie a otvorí sa nová verzia. Odpoveď `{"ok":null}` |
| `… "urob":"zapnute","ano":true/false` | vypínač, predvolene zapnuté |
| `… "urob":"skusobne","ano":true/false` | skúšobné verzie, predvolene nie |
| `… "urob":"vrat"` | predošlá verzia; program sa zavrie a otvorí |
| `… "urob":"precitane"` | človek videl `oznam`, už sa neukáže |

Pri každej zmene príde udalosť `{"aktualizacia":<stav>}`. Stav:

| pole | význam |
|---|---|
| `stav` | pozri nižšie |
| `text` | hotová veta pre človeka |
| `zapnute`, `skusobne` | prepínače |
| `cas`, `commit` | táto verzia; človeku ukázať dátum a čas z `cas` |
| `nova_cas` | čas novej verzie alebo `null` |
| `pokrok` | 0 – 100 pri sťahovaní, inak `null` |
| `kontrola_cas` | kedy sa naposledy kontrolovalo, alebo `null` |
| `predosla_cas` | dá sa vrátiť na túto verziu, alebo `null` |
| `oznam` | `null` alebo `{"druh","text"}` – ako skončila posledná aktualizácia |

| `stav` | čo ukázať |
|---|---|
| `nekontrolovane`, `najnovsia`, `kontroluje` | veta a tlačidlo **Skontrolovať** |
| `caka` | veta (čaká, kým sa dohrá a dosťahuje) |
| `stahuje` | veta a ukazovateľ `pokrok` |
| `pripravene` | veta, čas novej verzie a tlačidlo **Nainštalovať teraz** |
| `instaluje` | veta, tlačidlá vypnuté |
| `rucne` | veta a odkaz na stránku vydania |
| `chyba` | veta a tlačidlo **Skúsiť znova** (`skontroluj`) |
| `vyvojova` | veta, nič viac |

**Čo nakresliť:** v Nastaveniach časť „Aktualizácie“ (verzia ako dátum a čas, veta, tlačidlo podľa stavu, ukazovateľ,
prepínače „Aktualizovať samo“ a „Skúšobné verzie“, „Vrátiť predošlú verziu“ len keď je `predosla_cas`); nenápadnú bodku pri
Nastaveniach pri `pripravene`; pásik s `oznam` a krížikom (`precitane`). Cez film nič.

## Vydanie novej verzie – vlastník

Raz vopred: v Nastaveniach ORCHIDEY zapnúť skúšobné verzie, ak ich chceš dostávať ako prvý.

Pri každej verzii: **v priečinku `KLUCE` dvojklik na `PODPISAT-WINDOWS.bat`** a počkať na HOTOVO. Skript tam uloží zberač sám.
Vlákno A predtým napíše do `VYDANIE\VYDANIE.TXT` riadok `commit_windows=<40 číslic>`. Skript stiahne inštalátor len z úspešného
behu CI presne toho commitu, podpíše ho, nahrá do `windows-skuska` a overí, čo je naozaj na GitHube. Vydanie pre všetkých je ten istý
dvojklik: vlákno A pridá riadok `kanal_windows=stabilne` a skript sa opýta Áno/Nie.

Tajné kľúče neopustia počítač vlastníka a v CI nie sú. Zberač nepodpíše iný commit, verziu z budúcnosti ani skúšobnú
zostavu.

## Antivírus a Windows bez plateného certifikátu

**Robíme:** program nespúšťa príkazový riadok, PowerShell ani skripty; nesiaha do registra ani do spúšťania po prihlásení;
inštalátor spúšťa priamo; kópia má zrozumiteľné meno, je vo vlastnom priečinku programu a má rovnaké údaje
vo Vlastnostiach; nič nebeží na pozadí, keď je program zavretý. Keď antivírus kópiu alebo inštalátor zastaví, program
ostane na svojej verzii a povie to; po troch pokusoch to sám prestane skúšať.

**Nedá sa bez certifikátu Authenticode:** odstrániť „Neznámy vydavateľ“ a modré okno SmartScreen pri **prvom ručnom** spustení
stiahnutého inštalátora a zaručiť, že antivírus nový neznámy program nezastaví. Každá verzia je preň nový súbor bez povesti.
Náš podpis chráni používateľa pred podstrčenou verziou, Windows ani antivírus ho však nepoznajú. Bezplatné
možnosti: nahlásenie falošného poplachu výrobcovi antivírusu a žiadosť o certifikát z programu pre otvorený softvér
(rozhodnutie je na jeho prevádzkovateľovi). **Vypnúť antivírus ani vyňať z kontroly celý priečinok programu neradíme.**

## Pred čím to nechráni

- **Program, ktorý už beží pod tým istým používateľom,** môže prepísať aj samotnú ORCHIDEU; zámok a overenie mu prácu sťažia,
  nezastavia ho.
- **Kto ovládne vydania na GitHube,** nevie podstrčiť vlastnú ani staršiu verziu, vie však novú zatajiť.
- **Výpadok prúdu v sekunde, keď inštalátor prepisuje program,** môže nechať program poškodený. Oprava: spustiť
  `ORCHIDEA-aktualizacia.exe` v priečinku programu (predošlá verzia), alebo inštalátor.
- Podpis potvrdzuje, že inštalátor zostavil beh CI daného commitu a vlastník ho schválil. Správnosť samotného commitu
  nepotvrdzuje.

## Skúšky

- `cargo test -p orchidea-aktualizacia` – každé odmietnutie podpisu a súboru, výpadok siete a nadviazanie, výpadok uprostred
  inštalácie, zámena a podstrčený súbor, zablokovaná kópia, návrat; `tests/procesy.rs` to celé prejde so skutočnými procesmi;
- `nastroje/skuska_aktualizacie.ps1` v `orchidea-windows.yml` – vo Windows skutočný inštalátor a skutočné okno: návrat zo zlej
  verzie, inštalácia po zavretí, „Nainštalovať teraz“, odinštalovanie. Používa **verejné skúšobné kľúče**; zostava
  s nimi má v sebe znak, podľa ktorého ju CI aj nástroj vydania odmietnu, a nikam sa nenahráva.
