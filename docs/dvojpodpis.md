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
| `ORCHIDEA balik zberaca v2` | `popis.txt` balíka (zatiaľ vypnuté) |
| `ORCHIDEA windows v2` | programy pre Windows (pripravené) |
| `ORCHIDEA zmena klucov kanala v1` | `stav-pouzivatel.txt`, ktorý mení kľúče – len záložná sada (pripravené, sada je prázdna) |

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

## Výmena kľúčov aktualizáciou (H506)

Program verí len sade kľúčov, s ktorou bol zostavený. Novú sadu preto prinesie aktualizácia a od jej spustenia platí len nová.
Štartér z karty podpis nekontroluje (overuje odtlačky súborov, ktoré už prešli podpisom), takže výmena naštartovaniu nebráni.

**Čo ukázali skúšky** (`sklenik/klic/src/aktualizacia_pouzivatel/vymena_klucov.rs`, celá krabička v dočasnom priečinku, skúšobné kľúče):

| Situácia | Ktorá sada platí | Dostane sa krabička na novú verziu? |
|---|---|---|
| Prechodná verzia podpísaná starou sadou, nesie novú | po reštarte nová, stará už nie | áno |
| Výpadok prúdu pri zápise (v ktoromkoľvek súbore, pred zápisom stavu) | stará | áno, pri ďalšej kontrole |
| Výpadok prúdu po zápise, počas skúšky, po potvrdení | nová | áno |
| Návrat na potvrdenú verziu s **novou** sadou | nová | áno |
| Návrat na potvrdenú verziu so **starou** sadou | stará | **len keď je vydanie podpísané aj starou sadou** (alebo záložnou) |
| Návrat na pôvodný program z karty so **starou** sadou | stará | **len keď je terajšie vydanie podpísané aj starou sadou** (alebo záložnou). Staršie prechodné vydanie nestačí, krabička už prijala novšie |
| Návrat na program z karty bez podpisu, ktorý pozná | stará | nie – kartu treba prepísať novým obrazom |

**Postup výmeny.** Obidve konštanty v `sklenik/korene/src/kanal.rs` sa menia **naraz**: `VEREJNY_KLUC` aj meno súboru podpisu `PODPIS`
(napr. `stav-pouzivatel-2.podpis`). Každá sada tak má vlastný súbor podpisu a jedno vydanie môže niesť oba. Skúška
`h506_sada_a_subor_podpisu` zmenu len jednej z nich zastaví.

1. Nová sada, záloha, doplniť `VEREJNY_KLUC` a `PODPIS`, zostaviť.
2. Vydanie podpísať **starou aj novou** sadou, každou do jej súboru. Staré programy čítajú svoj súbor, nové svoj.
3. Oba podpisy dávať na **každé** ďalšie vydanie, kým je v používaní karta, ktorej pôvodný program pozná starú sadu. Takú kartu vyradí
   až prepísanie novým obrazom, nie aktualizácia.
4. Až potom starú sadu prestať používať.

Nástroj vydania (`--kanal-vydanie`) zatiaľ podpisuje jednou sadou; druhý podpis doň treba doplniť pred prvou výmenou.

### Záložná sada

Voliteľná druhá dvojica `ZALOZNY_KLUC` (**dnes prázdna**) je na stratu alebo únik hlavnej. Jej podpis platí, len keď:

- hlavná sada podpis nespozná a záložná sedí vo vlastnom kontexte,
- stav nesie práve jeden riadok `nove_kluce=<P-384> <SLH-DSA>` a žiadne nastavenia na diaľku,
- nová sada nemá ani jeden kľúč spoločný s terajšou ani so záložnou,
- stiahnutý program tieto kľúče naozaj nesie (inak by krabička ostala na starej sade),
- platí všetko, čo pri hlavnej sade: procesor, novší čas zostavenia, nie staršie ako už prijaté, nie verzia, ktorá tu zlyhala.

Podpis záložnou sadou patrí do súboru podpisu, ktorý čítajú programy so stratenou sadou. Tajná časť patrí **mimo počítača**, na ktorom
je hlavná: kto má záložnú sadu, môže kľúče vymeniť. Obmedzenie na výmenu bráni omylu a bežnému používaniu, nenahrádza uloženie.

**Prázdna záložná sada nemení nič:** rovnaké posudky, rovnaké požiadavky na sieť, rovnaké texty v denníku.

**Porovnané možnosti:**

| | A – podpis v tom istom súbore, vlastný kontext (**zvolené**) | B – samostatné osvedčenie o výmene kľúčov |
|---|---|---|
| čo krabička sťahuje | to isté ako dnes | ďalší súbor pri každej kontrole |
| kde je platná sada | vždy v programe | v súbore na karte, mimo programu |
| výpadok prúdu, návrat | rieši terajší zápis a štartér | treba ďalší zápis, kópie a pravidlá pre návrat |
| návrat na program z karty | rovnaké pravidlo ako pri hlavnej sade | stará sada a osvedčenie by sa mohli rozísť |
| kód navyše | posudok stavu a kontrola programu | rozbor, uloženie, obnova, poradie osvedčení |

## Kľúče na počítači vlastníka

Tajné kľúče sú **len na počítači vlastníka** v priečinku `KLUCE` (vedľa `ZBER_MERANI`), nikdy v repozitári, e-maile ani cloude.

**Skripty:** `KLUCE-VYTVORIT.bat`, `KLUCE-ZALOHA.bat` a `KLUCE-OBNOVA.bat` ukladá do priečinka `KLUCE` sám zberač na PC pri každom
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
