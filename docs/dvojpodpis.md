# Dvojitý podpis aktualizácií (H500) – spoločný tvar pre všetky projekty

Každá aktualizácia nesie **dva podpisy naraz** nad tými istými bajtmi: **ECDSA P-384 so SHA-384** a **SLH-DSA-SHA2-128s**
(FIPS 205 – stojí len na odtlačku SHA-256, odolný aj proti kvantovému počítaču). **Platí, len ak sedia oba.** Žiadna
cesta s jedným podpisom neexistuje.

Kód: `kryptografia/src/dvojpodpis.rs` (jedna funkcia `over`), `slhdsa.rs`, `p384.rs`, `ec.rs`. Bez cudzích knižníc a bez
závislostí mimo balíka `orchidea-kryptografia` – projekt v Ruste ho prevezme celý, projekt v inom jazyku si postaví
vlastné overenie podľa tohto dokumentu a vzorov.

## Čo sa podpisuje

`B = kontext ‖ 0x0A ‖ správa` (bajty za sebou, nič medzi nimi).

| podpis | vstup |
|---|---|
| ECDSA P-384 (FIPS 186-5) | SHA-384(B); podpis `r ‖ s`, každé 48 bajtov, veľký endian (nie DER) |
| SLH-DSA-SHA2-128s (FIPS 205, čistý režim, algoritmy 22 a 24) | správa = B, kontext normy = ten istý kontext (ASCII bez 0x0A) |

**Kontext** oddeľuje účely – podpis pre jeden účel inde neplatí. Je to 1 až 255 viditeľných znakov ASCII (0x20–0x7E):

| kontext | správa |
|---|---|
| `ORCHIDEA kanal pouzivatel v2` | `stav-pouzivatel.txt` (kanál krabičiek u používateľa) |
| `ORCHIDEA balik zberaca v2` | `popis.txt` balíka pre domáce krabičky, server zberača a PC (H505) |
| `ORCHIDEA obraz karty v2` | výťah z `popis-obrazu.txt` (obraz karty, H508) |
| `ORCHIDEA windows v2` | programy pre Windows (pripravené) |

Iný projekt si zvolí vlastný: `<PROJEKT> <účel> v<číslo>`. **Vlastný projekt = vlastné kľúče**, nie len vlastný kontext.

## Súbor podpisu

Presne tri riadky v tomto poradí, každý ukončený jedným `0x0A` (aj posledný), spolu vždy **10 722 bajtov**:

```text
alg=ecdsa-p384-sha384+slh-dsa-sha2-128s
p384=<192 malých šestnástkových číslic>
slhdsa=<10 476 znakov base64 (RFC 4648, kap. 4, s výplňou) = 7 856 bajtov>
```

**Rozbor je prísny.** Chyba je: chýbajúci, dvojitý, prehodený alebo neznámy riadok, komentár, prázdny riadok, medzera navyše,
CRLF, BOM, veľké číslice, iná dĺžka, base64 s nenulovými nevyužitými bitmi. Jeden podpis má práve jeden zápis.

## Verejné kľúče

Dva texty šestnástkovo malými číslicami: P-384 ako nekomprimovaný bod `04 ‖ X ‖ Y` (194 číslic) a SLH-DSA
`PK.seed ‖ PK.root` (64 číslic). Sú to konštanty v programe. **Prázdny ktorýkoľvek z nich = nič neplatí.**

## Čo musí overenie urobiť

1. Oba verejné kľúče sú vyplnené a majú správny tvar (bod leží na krivke).
2. Prísny rozbor súboru podpisu.
3. Overiť ECDSA nad SHA-384(B) **a** SLH-DSA nad B s kontextom; výsledok je `ano` len pri oboch.
4. Až potom čítať obsah správy.

Podpis nehovorí nič o veku: **ochranu pred starším podpísaným stavom si rieši každý projekt sám** (v kanáli krabičiek čas
zostavenia a záznam najvyššieho prijatého času – `docs/kanal-pouzivatel.md`).

## Vzory

- `kryptografia/tests/dvojpodpis/orchidea.json` – podpísal tento kód **verejným skúšobným kľúčom** (semeno sú bajty 0, 1, 2 …
  103: prvých 56 → P-384 podľa FIPS 186-5 A.2.1, ďalších 48 = SK.seed ‖ SK.prf ‖ PK.seed; náhoda podpisu SLH-DSA samé nuly).
- `kryptografia/tests/dvojpodpis/openssl.json` – podpísal nezávislý OpenSSL 3.6.5.
- Polia: `kontext`, `sprava_hex`, `p384`, `slhdsa`, `podpis` (celý súbor podpisu). Oba musia prejsť. **Musia neprejsť:** zmenený
  bit v ktoromkoľvek z podpisov, `p384` z jedného vzoru so `slhdsa` z druhého, iný kontext, správa o bajt dlhšia, podpis
  skrátený alebo predĺžený, prázdny kľúč, CRLF.
- Jednotlivé podpisy: RFC 6979 A.2.6, Wycheproof (`ecdsa_secp384r1_sha384_test.json`), NIST ACVP
  (`kryptografia/tests/acvp/`).
- Krížová skúška oboma smermi: `nastroje/dvojpodpis_rozhodca.py` (OpenSSL 3.5 alebo novší); beží aj v CI.

Skúšobný kľúč nesmie byť v ostrom programe: `const _: () = assert!(!dvojpodpis::su_skusobne(&VEREJNE_KLUCE));` to stráži už
pri preklade.

## Ceny (zmerané 31. 12. 2026, x86-64, optimalizovaný preklad)

| | čas |
|---|---|
| tvorba kľúčov SLH-DSA | 70 ms |
| podpis SLH-DSA (aj s kontrolou) | 0,52 s |
| overenie SLH-DSA | 0,5 ms |
| podpis ECDSA P-384 (aj s kontrolou) | 2,0 ms |
| overenie ECDSA P-384 | 1,1 ms |
| **overenie celého súboru podpisu (oba)** | **1,7 ms** |

## Kľúče na počítači vlastníka

Tajné kľúče sú **len na počítači vlastníka** v priečinku `KLUCE` (vedľa `ZBER_MERANI`), nikdy v repozitári, e-maile ani cloude.

**Skripty:** `KLUCE-VYTVORIT.bat`, `KLUCE-ZALOHA.bat`, `KLUCE-OBNOVA.bat` a `PODPISAT-DOMACE.bat` ukladá do priečinka `KLUCE` sám zberač na PC pri každom
štarte (H503) – netreba nič sťahovať. Priečinok `KLUCE` musí už existovať; na novom počítači ho vytvor a zberač spusti znova.

**1. Vytvoriť (raz):** v priečinku `KLUCE` dvakrát klikni na **`KLUCE-VYTVORIT.bat`**. Vzniknú dva súbory:

- `kanal-tajne-kluce.dpapi` – tajné kľúče chránené systémom Windows (otvorí ich len ten istý používateľ na tom istom počítači);
- `VEREJNE-KLUCE.TXT` – verejné kľúče; tento súbor sa pošle vláknu A, ktoré ich dá do `VEREJNY_KLUC`
  (`sklenik/korene/src/kanal.rs`).

Existujúce kľúče skript nikdy neprepíše, len ich znova ukáže.

**2. Zálohovať (hneď potom):** zasuň USB kľúč, dvakrát klikni na **`KLUCE-ZALOHA.bat`**, napíš písmeno USB kľúča a dvakrát heslo (aspoň
12 znakov, pri písaní sa nezobrazuje). Program zálohu hneď skúšobne otvorí a porovná. Sú v nej aj kľúče hlásení krabičiek a súbory
relé – **po pridaní ďalšej krabičky urob zálohu znova**. USB kľúč ulož mimo počítača, heslo
na papier na iné miesto. **Bez zálohy alebo bez hesla sa kľúče po poruche počítača nedajú obnoviť** – krabičky by potom
neprijali žiadnu aktualizáciu a museli by sa prepáliť.

**3. Obnoviť (nový počítač, nová inštalácia Windows):** zasuň USB kľúč, dvakrát klikni na **`KLUCE-OBNOVA.bat`** v priečinku
`KLUCE` (vedľa `ZBER_MERANI`), napíš písmeno USB kľúča a heslo zálohy. Vezme najnovšiu zálohu na USB kľúči; inú naň pretiahni myšou.
Iné platné kľúče v priečinku sa neprepíšu. Starý súbor, ktorý tento počítač neotvorí (alebo je nedopísaný), sa premenuje na
`kanal-tajne-kluce.dpapi.neotvoritelny-<čas>` a obnova pokračuje – nič sa nemaže.

V príkazovom riadku **vždy so `start /wait`** – zberač je program s oknom, príkazový riadok naň inak nečaká a heslo by čítali
obaja: `start /wait "" orchidea-zberac.exe --kluce-obnova "E:\ORCHIDEA-ZALOHA\<súbor zálohy>" "<priečinok KLUCE>"`.

**Tvar zálohy** (dá sa otvoriť aj bez tohto programu): AES-256-GCM, kľúč = PBKDF2-HMAC-SHA-256(heslo UTF-8, `sol`, `kroky`),
AAD = riadky `format=` až `odtlacok=` aj s `0x0A`, `data` = šifra ‖ značka 16 B; vnútri `kanal=<48 B tajný kľúč P-384 ‖ 64 B
tajný kľúč SLH-DSA>` šestnástkovo; od H503 aj `krabicka-<pseudonym>=` (text kľúča hlásení každej krabičky z `KLUCE\krabicky`)
a `subor-<meno>=` (`rele.txt`, `rele-citaci.txt`, `rele-registracny.txt`, ak v `KLUCE` sú). Obnova vráti, čo chýba; čo
v priečinku platné je, ostane. Staršia záloha má len `kanal=` a obnoví sa tiež.

## Domáce krabičky, server a PC (H505)

Balík krabičiek (`klic-aarch64`), zavádzacie súbory (`zavadzanie-aarch64`) a zberač so Zapisovačom pre Windows
(`zberac-windows-x86_64`) majú podpísaný `popis.txt`. Popis nesie druh, procesor, verziu, čas zostavenia a odtlačok BLAKE3
každého súboru, takže podpis popisu kryje celý balík. Kód: `sklenik/korene/src/podpis_balika.rs`.

### Čo sa zmení vlastníkovi

**Jeden dvojklik pri každej novej verzii:** keď vlákno A povie, že verzia je hotová, v priečinku `KLUCE` dvakrát klikni na
**`PODPISAT-DOMACE.bat`** a počkaj na **HOTOVO**. Nič iné. Server si verziu vezme do pár minút, potom PC a krabičky.
Kým neklikneš, všetko beží ďalej na terajšej verzii.

Commit je v súbore `VYDANIE.TXT` (riadok `commit=…`; vydania bývajú z rôznych commitov, riadkov preto môže byť viac), píše ho
vlákno A – vedľa skriptu, alebo do priečinka `VYDANIE` vedľa
`KLUCE`. Jednorazová príprava na PC je GitHub CLI (`docs/kanal-pouzivatel.md`, *Vydanie jedným dvojklikom*).

Skript stiahne balíky z behov CI **presne toho commitu**, podpíše ich zberačom, ktorý už na PC je, podpis ešte pred nahratím
skontroluje proti súborom, ktoré sú naozaj vo vydaní, a potom ho k vydaniu pridá. Pri akejkoľvek chybe nenahrá nič. Medzi
zeleným CI a dvojklikom sa nesmie nič posielať na `main`: nové vydanie nahradí staré a skript to povie. Na konci vypíše každé
vydanie, ktoré ostalo **bez podpisu**, a z akého commitu je.

### Cesta podpisu

| kto | kedy overuje | čo urobí bez platného podpisu |
|---|---|---|
| CI | – (tajné kľúče nemá) | vydá balík nepodpísaný |
| server zberača | po stiahnutí z GitHubu, pred zápisom na kartu | čaká, balík nesťahuje; riadok v denníku raz a pripomienka po 6 h |
| zberač na PC | pri prevzatí zo servera a znova pred výmenou seba a Zapisovača (aj ručne vložený balík) | ostáva terajší program |
| krabička | po popise, pred stiahnutím prvého súboru | verzia čaká, beží terajšia |

Podpisy sú samostatné súbory vydaní: `aktualizacia-klic-aarch64.podpis`, `aktualizacia-zavadzanie-aarch64.podpis` (vydanie
`aktualizacia-klic`) a `aktualizacia-zberac-windows.podpis` (vydanie `aktualizacia-zberac`). V priečinku balíka je podpis
`popis.podpis` a krabička aj PC si ho od servera pýtajú ako súbor balíka.

**Odmietnutie** (podpis nesedí, patrí inému balíku, balík je starší, súbor je zmenený) je **jeden riadok** v denníku. Server
si zapamätá dvojicu čísel podpis + balík a nesťahuje ju znova; nový podpis alebo nové vydanie skúsi hneď. Krabička a PC sa na
čakajúcu verziu spýtajú znova o 30 min, len na popis a podpis. Verzia, ktorá čaká, nie je medzi zlyhanými.

### Obraz karty (H508)

Vydanie `obraz-skusobny` má aj `popis-obrazu.podpis`; pridá ho ten istý dvojklik. Podpisuje sa výťah z `popis-obrazu.txt`:
riadky `druh`, `verzia`, `commit`, `cas_commitu`, `subor` a `obraz` (veľkosť a SHA-256 zipu aj obrazu) v tomto poradí, každý
`kľúč=hodnota` ukončený `0x0A`. Riadky `kanal`, `beh` a `overene` podpis nekryje, preto ten istý podpis platí aj pre stabilné
vydanie – postup *Stabilný obraz* ho len skopíruje a bez neho sa nespustí. Kód: `sklenik/korene/src/podpis_obrazu.rs`.

- **Zberač na PC** overí podpis pred sťahovaním zipu a uloží ho vedľa popisu (`popis.podpis`). Keď je podpis na tomto PC už
  povinný, obraz bez neho neuloží. **Pokyn na stiahnutie preto patrí až po podpise.**
- **Zapisovač** pred zápisom ukáže `Podpis vydavateľa: platný / chýba / neplatný`. Overuje obsah presne toho obrazu,
  z ktorého zapisuje. Neplatný nezapíše, pri chýbajúcom len upozorní.
- **Obraz upravený na PC** (pre používateľa, so S2, bez S2) je iný súbor a podpis nemá. Overí sa pôvodný obraz pri príprave.

### Odkedy je podpis povinný

Každé zariadenie vyžaduje podpis **natrvalo od chvíle, keď samo raz overilo platný podpis**. Dovtedy berie balíky ako
predtým a do denníka píše `podpis aktualizácií (H505): čakám na prvý platný podpis …`, potom `… povinný`. Nikto sa tak
neodreže od opráv, ani krabička s novou kartou pri staršom serveri. Značka (`podpis-stav-1.txt`, `podpis-stav-2.txt`) je
v priečinku aktualizácie na karte krabičky a v `_aktualizacia` na serveri a PC; stačí jedna kópia a poškodená platí ako
povinný podpis.

### Staršia verzia a návrat

V značke je aj najvyšší čas zostavenia prijatý z podpísaného balíka. Starší balík sa neprijme, hoci podpis má. **K staršiemu
kódu sa preto vracia novým commitom**, nie starým balíkom. Nástroj nepodpíše balík s časom v budúcnosti.

Návrat krabičky po zlyhaní sa nemení: štartér podpis ani čas neposudzuje, spustí poslednú potvrdenú verziu alebo KLÍČ
z karty.

### Postup prechodu

1. Do repozitára pridať vzorku skutočného podpisu: `sklenik/korene/tests/vzory/podpis-vydavatela/popis.txt` a `popis.podpis`.
   Vyrobí ju `start /wait "" orchidea-zberac.exe --podpis-vzorky "<KLUCE>" "<priečinok>"` (podpíše pevný text, ktorý nie je
   balíkom). Poslúži aj `popis.txt` podpísaného balíka a jeho `.podpis` z vydania. Skúška `h505_skutocny_podpis_vydavatela`
   vzorku overí kľúčmi v programe; kým vzorka nie je, skúška je vynechaná.
2. Vydať prvú verziu s H505. K zariadeniam príde doterajšou cestou.
3. Počkať, kým ju hlási PC, server aj krabičky.
4. Dvojklik `PODPISAT-DOMACE.bat`: server podpis doplní k balíku, ktorý už má, a odvtedy ho vyžaduje.
5. Vydať malú ďalšiu verziu a podpísať ju. Keď prejde cez server, PC a krabičky, podpis je povinný všade.

Zmiešané verzie spolu fungujú: zariadenie, ktoré podpis vyžaduje, pošle `podpis=1` a server mu ponúkne len podpísaný balík;
ostatné dostanú to, čo doteraz.

**Nástroje** (skript ich volá sám): `--domace-podpis <KLUCE> <commit> <priečinok s balíkmi> <výstup>` podpíše všetky balíky
v priečinku alebo žiadny; `--domace-over <priečinok>` posúdi stiahnuté súbory vydania ako server.
