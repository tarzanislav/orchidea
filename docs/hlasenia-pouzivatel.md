# Hlásenia chýb a meranie z krabičky u používateľa (H360, tvar OH2 – H499, vlastné relé – H501)

Krabička s obrazom **u používateľa** (`rezim=pouzivatel`, H340 – napr. kľúč pre rodinu kamaráta, mimo LAN vlastníka,
bez zberača) posiela vlastníkovi **šifrované** technické údaje o poruchách – **len keď súhlas dal človek na
krabičke** (H364: otázka pri prvom štarte alebo Nastavenia → Hlásenia chýb). Hlásenia sú **predvolene vypnuté**.
**Nikdy názvy filmov ani staníc.** Hlásenia sa nikde nenazývajú „anonymné“ – autor vie, čia krabička je.

## Súhlas – otázka pri prvom štarte (H364, vlastník + nezávislý poradca 22. 12. 2026)

1. **Zapisovač** (obraz „Pre používateľa“): pole **„Pri prvom štarte sa opýtať na hlásenia chýb“** – **H389:**
   v okne, ktoré „Pre používateľa“ otvorí, **predvolene zaškrtnuté** (krabička sa pri prvom štarte raz opýta;
   pred H389 bolo na hlavnej záložke predvolene nezaškrtnuté) → `hlasenia_von=ano` v `SKLENIK.TXT`. **Tento
   riadok súhlas nedáva** – len zapne otázku; hlásenia ostávajú vypnuté, kým človek na krabičke nepovie „Áno“.
   Vlastník súhlas nikdy nedáva. Pri „Zapísať“ ostáva hodnota z obrazu (okno ju nemení).
2. **Úplne prvý štart** krabičky (PID 1, `rezim=pouzivatel`, `hlasenia_von=ano`, na krabičke ešte nikto
   neodpovedal): Domov **raz** ukáže otázku (najskôr 20 s po štarte, mimo filmu, nie cez iný panel – poistka
   horúčavy, bez siete, klon, oprava karty; keď ju iný panel prekryje, vráti sa po ňom):

   > **Posielať hlásenia o poruchách?**
   > Krabička môže autorovi ORCHIDEE posielať technické údaje o poruchách: teploty, pády, verziu systému
   > a technické údaje o prehrávaní. Nikdy názvy filmov ani staníc.
   > Dá sa to kedykoľvek vypnúť v Nastaveniach → Hlásenia chýb.
   >
   > [**Nie, ďakujem**] (predvolene zamerané) [Áno, posielať]

   Odpovedá **člen domácnosti, ktorý krabičku inštaluje** (kamarát) – rodina pri krabičke potom nič nerobí.
3. **Áno / Nie** – Domov uloží voľbu na kľúč (`hlasenia_von=ano|nie` v slote `ORCHIDEA/NASTAVENIA/DOMOV/nastavenia`,
   ako Nastavenia), správca systému zruší pamäť súhlasu – **platí hneď**. Pri ďalšom štarte sa už nepýta.
   Denník: `HLASENIA_SUHLAS id=… odpoved=ano|nie … (H364)`.
4. **Späť** – nič sa neuloží, nič sa neposiela; v tomto behu sa už nepýta, **pri ďalšom štarte znova**.
5. `hlasenia_von=nie` alebo bez riadku – **žiadna otázka, nič sa neposiela** (kým niekto hlásenia sám nezapne
   v Nastaveniach na TV).
6. **Nastavenia → Hlásenia chýb** (len obraz u používateľa): „zapnuté – technické údaje o krabičke; nikdy názvy
   filmov ani staníc“ / „vypnuté“. Zmena platí hneď (Domov pošle správcovi `HLASENIA_VON_ZMENA`).
7. **Zapisovač „Zachovať nastavenia“** odpoveď z TV **neprenesie** – pri prepísaní kľúča sa z nastavení Domova
   vyberie len riadok `hlasenia_von=` (ostatné voľby na TV ostanú); krabička sa opýta znova, ak to Zapisovač zapol.

Pri štarte je v denníku riadok `HLASENIA_SUHLAS zapisovac=ano|nie|- na_krabicke=ano|nie|- otazka=ano|nie (H364)`.
32-bitové dosky (bez Domova) sa nepýtajú a neposielajú nič.

Kód: `sklenik/korene/src/hlasenia.rs` (texty, rozbor odpovedí) a `sklenik/korene/src/hlasenia/` (`rele.rs` – vlastné relé,
`surove.rs` – ukladanie a ochrana pred zahltením, `oh2.rs` – tvar správy,
`kluc.rs` – kľúč krabičky, `kluce_pc.rs` – kľúče na PC, `pc.rs` – čítanie na PC, `oh1.rs` – staré správy, len čítanie),
`sklenik/klic/src/hlasenia_von.rs` (krabička), `sklenik/klic/src/hlasenia_von/kluc.rs` (kľúč a číslo správy na karte), `…/cesty.rs` (relé a záložná cesta),
`sklenik/sadic/src/kluc_hlaseni.rs` (Zapisovač), `sklenik/klic/src/cierna_skrinka.rs` (počítadlá a podrobné meranie – H357), `sklenik/zberac/src/hlasenia.rs`
(server, PC a `--kluc-krabicky`), `sklenik/zberac/src/rele.rs` (relé na PC), `sklenik/korene/src/kanal.rs` (nastavenia na diaľku).

## Tok správ

```text
hlavná   krabička ──POST──▶ vlastné relé https://<relé>/<téma2> ◀──GET (15 min)── PC vlastníka ── prečíta (K)
záložná  krabička ──POST──▶ ntfy.sh/<téma> ◀──GET (15 min)── server zberača 07 ──synchronizácia──▶ PC ── prečíta (K)
```

Na obe cesty ide **ten istý riadok OH2** – relé aj server vidia len šifru. Bez nastaveného relé ide všetko záložnou
cestou ako predtým.

Všetko ide **len odchádzajúcim spojením** (domácnosť vlastníka nemá verejnú IP ani otvorené porty).

1. **Krabička** zostaví text, zašifruje ho a pošle najprv na vlastné relé (ak ho má na karte), inak alebo pri neúspechu
   `POST https://ntfy.sh/<téma>` (overený TLS – autority Mozilla,
   pole `X-Firebase: no`). Správa ≤ 4 096 B. Bez siete čaká vo fronte v pamäti (najviac 24), ďalší pokus najskôr
   o 5 min. Vo fronte je text; riadok OH2 vznikne tesne pred prvým pokusom a pri opakovaní ide presne ten istý.
2. **Relé** (ntfy.sh, bez účtu) drží správy ~12 h.
3. **Server zberača (07)** raz za 15 min stiahne nové (`GET …/<téma>/json?poll=1&since=<posledné id>`) a uloží ich
   **zašifrované** do `MERANIA/_externe/RRRR-MM/<pseudonym>/SIFRA_RRRR-MM-DD.txt` (riadok `<id> <čas> <správa>`,
   len pripisuje). Nič nedešifruje – kľúče nemá, kontroluje len tvar. Stropy pozri
   [Zahltenie](#zahltenie); smeti bez tvaru hlásenia zahodí.
4. **Synchronizácia** prenesie `SIFRA_…` na PC do `ZBER_MERANI\_externe\…` ako ostatné merania (v `ZBER_MERANI` sa
   nič nemaže). Dešifrované súbory a stavové súbory sa nesynchronizujú (nikdy na server).
5. **PC zberač** raz za 5 min prečíta nové riadky do čitateľných
   `ZBER_MERANI\_externe\RRRR-MM\<pseudonym>\HLASENIA_RRRR-MM-DD.txt` (pripisuje, nemaže). Do okna a denníka len
   počty: `hlásenia mimo LAN (H360): prečítané N (kritických K), nečitateľné zahodené M`. Čo sa stane so správou:

   | Správa | PC |
   |---|---|
   | kľúč krabičky na PC ešte nie je | surová ostane a prečíta sa hneď po prevzatí kľúča; v okne raz riadok, ktorá krabička čaká |
   | tá istá správa prijatá znova (rovnaká značka) | ticho sa vynechá |
   | nižšie číslo s inou značkou | uloží sa s poznámkou, do `_prehlad.txt` jeden riadok – nie je to poplach |
   | nesedí značka alebo tvar | zahodí sa a ráta |

## Vlastné relé – hlavná cesta (H501)

**Adresa relé nie je v kóde, v obraze ani v repozitári** – je len na PC vlastníka a na kartách.

### Na PC vlastníka

| Súbor v `KLUCE` | Čo v ňom je | Tajné |
|---|---|---|
| `rele.txt` | `adresa=https://<relé>` a `tema=…`; keď téma chýba, zberač ju vytvorí a doplní | nie |
| `rele-citaci.txt` | čítací kľúč relé (43 znakov) | **áno** |
| `rele-registracny.txt` | registračný kľúč relé (43 znakov) | **áno** |
| `rele-zapisane.txt` | ktoré krabičky sú už zapísané (vedie zberač) | nie |

Zberač na PC (nie server 07) krátko po štarte a potom raz za 15 min:
1. **zapíše na relé nové krabičky** z `KLUCE\krabicky` – pseudonym, odtlačok kľúča pre relé a tému. Hneď sa to dá príkazom
   `orchidea-zberac --rele-zapis` (odpoveď je jedna veta). Výmenu kľúča krabičky zberač nikdy nežiada sám;
2. **prečíta nové správy** do `RELE_RRRR-MM-DD.txt` vedľa `SIFRA_…` (na server sa neprenášajú). Posledné id zapíše až po
   uložení. Tá istá správa z oboch ciest je v `HLASENIA_…` raz.

Keď relé odpovie 429 (minutý denný limit účtu) alebo 404 (nesedí kľúč či adresa), zberač to napíše raz do okna.

### Na karte

`SKLENIK.TXT`: `hlasenia_rele2=https://<relé>` a `hlasenia_tema2=<téma>`. Zapisovač ich doplní z `KLUCE\rele.txt` na každú
kartu pre používateľa, aj pri „Zachovať nastavenia“; bez toho súboru kartu nemení. Platia len spolu a len keď sú obe
platné (https, bez cesty a portu, nie `ntfy.sh`; téma 24–64 znakov). Na diaľku sa nemenia. Do kariet, ktoré Zapisovač
nezapisoval, sa dajú dopísať ručne.

### Čo robí krabička podľa odpovede

| Odpoveď relé | Krabička |
|---|---|
| 200 | hotovo |
| 400, 403, 413 | túto správu na relé už neposiela, pošle ju záložnou cestou a pokračuje ďalšou |
| 404, 503, iný stav, presmerovanie, bez spojenia | záložná cesta hneď; relé skúsi s ďalšou správou najskôr o hodinu |
| 429 | to isté, čaká podľa `Retry-After` (1 min až 24 h) |

Kľúč pre relé (`Authorization`) ide **len na relé**, nikdy na `ntfy.sh` ani za presmerovaním. Keď nejde relé ani záložná
cesta pre chýbajúce spojenie, je bez siete krabička – relé sa neodkladá. Správa, ktorú relé odmietlo a záložná cesta práve
nejde, počká hodinu na konci frontu a ostatné nezdrží.

Do denníka a čiernej skrinky ide len zmena cesty: `HLASENIA_CESTA cesta=rele|zaloha|ziadna rele_stav=… rele=N zaloha=N
odmietnute=N (H360)`.

## Zahltenie

Tému na `ntfy.sh` môže poznať aj cudzí človek. Pravosť správy overí až PC (značka), server vidí len tvar a pseudonym.
PC preto do `ZBER_MERANI\_hlasenia-krabicky.txt` pripisuje pseudonymy svojich krabičiek a synchronizácia ich dá serveru.

| Strop | Server 07 (`ntfy.sh`) | PC (relé) |
|---|---|---|
| známa krabička | 48 správ za hodinu a rovný diel z 5 000 za deň (najmenej 240) | 1000 za hodinu aj deň (relé má vlastný denný strop) |
| známa krabička nad stropom (H503) | odloží sa; rovný diel z 20 MB za deň | – |
| všetky neznáme pseudonymy spolu | 100 za deň, najviac 20 nových priečinkov | to isté |
| server ešte nemá zoznam krabičiek | neznáme 200 za deň (ako predtým) | – |

- **Známa krabička nad stropom (H503):** server správy nezahodí, ale odloží do `ODLOZENE_RRRR-MM-DD.txt` vedľa `SIFRA_…`.
  Synchronizácia ich prenesie a PC pravé spozná podľa značky, ostatné len spočíta.
- **Stropy nie sú spoločné (H503):** miesto jednej krabičky nevezmú správy s iným pseudonymom.
- Čo sa nezmestí ani medzi odložené, a neznáme nad stropom, sa neuloží, len spočíta. Počty idú do denníka hneď pri prvej a potom najviac raz za 6 h; do prehľadu nič.
- Odpoveď dlhšia ako 4 MB sa číta po častiach od poslednej správy, takže smeti nezastavia čítanie skutočných správ.
- **Čo to nezaručí:** aj odložené majú strop. Správa zo záložnej cesty sa pri dlhom silnom zahltení môže stratiť. Hlavnej cesty
  sa to netýka (relé pustí len kľúč krabičky) a ďalší súhrn nesie počítadlá aspoň 7 dní.

## Čo krabička posiela

**Súhrn** pokrýva **celé obdobie od predošlého súhrnu** (H398) – denný najviac **3 správy**, týždenný a mesačný
najviac **8 správ**, každá ≤ 4 096 B (limit relé; text ≤ 3 016 B). Denný súhrn za dlhší čas
(krabička bola vypnutá alebo bez siete viac ako 36 h) dostane 8 správ ako týždenný. Obsah:
- verzia, model, čip siete a rýchlosť linky, kritický bod jadra;
- prvý štart, deň od prvého štartu, interval, posledný súhrn, posledná kritická udalosť, kritické správy dnes a nad
  limit, čas nastavení na diaľku;
- **počítadlá čiernej skrinky všetkých dní od posledného súhrnu** (aspoň posledných 7, najviac 31 – čierna
  skrinka drží mesiac, H397): teploty min/max, čas nad 78 °C, poistka, brzda, pády Domova a KLÍČA, reštarty,
  aktualizácie, chyby prehrávača, výpadky linky, štarty, dĺžka behu;
- **zhrnutie podrobného merania** od posledného súhrnu (prvých 14 dní): hodinové teploty čipu/DDR (min-max),
  hodiny podľa rýchlosti linky, filmy (počet, ok/chyba, najviac `vynechanych_promile`, prepnutia zvuku – jeden súčet
  za celé obdobie) a každý film (kodek, rozlíšenie, fps, obnova, ‰, prepnutia zvuku, trvanie, výsledok) – **H364:
  bez dátumu a času začiatku, trvanie zaokrúhlené na 10 min** (na kľúči sa začiatok drží len na hodinu kvôli výberu
  „od posledného súhrnu“);
- **všetky dôležité riadky denníka od posledného súhrnu** (prečistené filtrom súkromia H357; čierna skrinka ich
  drží 1000).

Keď sa všetko nezmestí, vyberá sa podľa prednosti: súčty podrobného merania (teploty), riadky s **chybami, pádmi,
teplom, reštartmi a vypnutiami**, jednotlivé filmy, ostatné riadky (štart, sieť, aktualizácie) – v skupine striedavo
od začiatku a od konca obdobia (prvý výskyt poruchy aj posledný stav), v texte chronologicky. Zvyšok len počtom:
`vynechane=N prednostne=… ostatne=… filmy=… druhy=start_faza:57,siet:4 – vynechaných N riadkov, sú na karte
(čierna skrinka)`. Celý súbor `SKRINKA.TXT` sa **neodosiela** nikdy – je len na kľúči.

Bez siete sa nový súhrn zaradí namiesto neodoslaného staršieho a pokryje aj jeho obdobie (kým krabička beží).

**Kritická správa** (hneď): pád KLÍČA alebo Domova, zamrznutie (strážny časovač), poistka horúčavy, brzda Stop,
riadené vypnutie horúčavou, návrat aktualizácie, odmietnutá alebo zlyhaná aktualizácia, prepnutie sieťového popisu
X96 (H359), chyba úložiska (`I/O error`, len na čítanie, chyba FAT, zápis čiernej skrinky), opakované zlyhanie
prehrávania (3× `FILM_CHYBA` za 30 min). Limity: najmenej 10 min medzi správami (udalosti sa medzitým zbierajú
do jednej), najviac 12 za deň (UTC) – nad limit len počet do súhrnu.

**Nikdy:** tituly, názvy staníc, mená súborov, adresy URL, IP, MAC, mená, obec, SSID, adresa servera S3, údaje IPTV,
čas pozerania filmu. Film sa zapisuje len z overených technických polí (kodek `a-z0-9`, rozmer `ŠxV`, čísla);
riadky denníka idú cez `cisti`.

## Frekvencia súhrnu (H398, vlastník 23. 12. 2026: „prvé 2 týždne každý deň, potom raz za týždeň a potom raz za mesiac“)

| Deň od prvého štartu | Súhrn | Najviac správ |
|---|---|---|
| **0–13** (spolu s podrobným meraním) | **denne** | 3 |
| **14–41** | raz za **7 dní** (napr. dni 20, 27, 34, 41) | 8 |
| od **42.** | raz za **30 dní** (napr. dni 71, 101, …) | 8 |
| po kritickej udalosti | **denne 7 dní**, potom späť podľa veku krabičky (týždenne alebo mesačne) | 3 (prvý za dlhšie obdobie 8) |

Príklad: kritická udalosť v deň 50 → súhrny v dni 50–56 denne, ďalší v deň 86 (raz za 30 dní). Kritická udalosť
fázu neposúva – ráta sa vždy od prvého štartu. (H360 do 23. 12. mal: 14 dní denne, potom raz za 3 dni, po
pokojnom týždni raz za 7 dní.)

Prvý súhrn najskôr 30 min po štarte; náhodný posun ±2 h; počas filmu počká (najviac 4 h). Plán sa ráta od
posledného súhrnu uloženého v čiernej skrinke – reštart neznamená nový súhrn. Kritické idú vždy hneď.

## Nastavenia na diaľku (bez novej verzie, len odchádzajúcim spojením)

Krabička si raz za 24 h sťahuje podpísaný stav kanála H350 (`stav-pouzivatel.txt` + `.podpis`). Stav môže niesť
riadky `nastav <kľúč>=<hodnota>` a `nastavenia_cas=<s>`. Krabička ich prijme **len z overeného podpisu, len z
bieleho zoznamu a v medziach, len novšie ako uložené** – aj keď stav nenesie novú verziu. Uloží ich na 2. oddiel
(`ORCHIDEA/HLASENIA/NASTAVENIA.TXT`; nie SKLENIK.TXT – údaje používateľa sa nemenia). Každé vydanie nastavení je
**úplné** – kľúč, ktorý chýba, má predvolenú hodnotu. Zmazanie súboru na kľúči = predvolené.

| Kľúč | Medze | Predvolené | Význam |
|---|---|---|---|
| `hlasenia_suhrn_dni` | 0–31 | 0 | pevný interval súhrnu (0 = automaticky podľa tabuľky vyššie) – má prednosť pred všetkým |
| `hlasenia_denne_dni` | 0–60 | 14 | denný súhrn prvých N dní |
| `hlasenia_po_kritickej_dni` | 0–30 | 7 | denný súhrn N dní po kritickej (aj tak najmenej 3 dni) |
| `hlasenia_pokoj_dni` | 1–7 | 7 | interval po dennom období (týždenný) |
| `hlasenia_tyzden_po_dni` | 1–60 | 28 | koľko dní po dennom období trvá týždenný interval (14 + 28 → mesačne od 42. dňa) |
| `hlasenia_dlhy_dni` | 1–31 | 30 | dlhý (mesačný) interval |
| `hlasenia_kriticke_najviac_den` | 0–48 | 12 | najviac kritických správ za deň |
| `hlasenia_kriticke_odstup_min` | 5–240 | 10 | najmenej minút medzi kritickými správami |
| `meranie_podrobne_dni` | 0–60 | 14 | podrobné meranie prvých N dní |
| `hlasenia_pozastavit` | ano/nie | nie | pozastaví odosielanie (nikdy nezapne hlásenia, ktoré používateľ vypol) |
| `hlasenia_tema` | 24–64 znakov `A-Za-z0-9_-` | téma v kóde | nová téma relé (napr. keď je stará zaspamovaná) |
| `hlasenia_rele` | `https://host` | `https://ntfy.sh` | iné relé ntfy (bez cesty) |

**Postup (vlákno A / vlastník, na PC vlastníka):**
1. Súbor nastavení, napr. `nastavenia.txt`:
   ```text
   hlasenia_suhrn_dni=3
   hlasenia_kriticke_najviac_den=6
   ```
2. `orchidea-zberac --kanal-nastavenia <priečinok KLUCE> nastavenia.txt <výstupný priečinok> [stabilny|skuska]`
   – keď vo výstupe už je `stav-pouzivatel.txt` (z `--kanal-vydanie`), balík ostane a nahradia sa len nastavenia;
   inak vznikne stav len s nastaveniami. Nástroj overí medze a podpis (verejným kľúčom v programe).
3. Do vydania `pouzivatel-stabilne` (alebo `pouzivatel-skuska`) nahraj `stav-pouzivatel.txt` a
   `stav-pouzivatel.podpis` (nahradia staré). Krabička ich prevezme pri najbližšej kontrole (do 24 h).

`--kanal-vydanie` nastavenia zo staršieho stavu vo výstupnom priečinku zachová.

**Nová téma:** okrem `nastav hlasenia_tema=…` daj vlastníkovi do `ZBER_MERANI` súbor `_hlasenia-temy.txt`
(riadky `tema=<téma>`, voliteľne pred nimi `rele=https://…`) – synchronizácia ho prenesie na server 07 a ten
sťahuje aj nové témy (popri predvolenej).

## Kľúč krabičky

Každá krabička má **vlastný kľúč** `K` (32 náhodných bajtov) a k nemu **pseudonym** (8 náhodných bajtov, nie MAC ani
sériové číslo). Pozná ich len krabička a PC vlastníka. Server ani relé kľúč nemajú.

- **Na karte:** 2. oddiel, `ORCHIDEA/HLASENIA/KLUC.TXT` (verzia, pseudonym, kľúč, kontrolný súčet) a vedľa neho
  `POCITADLO.TXT` (číslo poslednej správy). Poškodený kľúč je chyba – krabička neposiela nič a do denníka to raz
  napíše; nový si ticho nevytvorí.
- **Na PC:** `<priečinok nad ZBER_MERANI>\KLUCE\krabicky\<pseudonym>.kluc`, chránený Windows (DPAPI) – otvorí ho len
  ten istý používateľ na tom istom počítači. Nikdy nie v `ZBER_MERANI` (synchronizuje sa na server). Uložený kľúč sa
  neprepíše iným.

**Ako kľúč vznikne – vlastník nekliká nič navyše:**

| Situácia | Kľúč |
|---|---|
| Zapisovač na PC so zberačom zapisuje **novú kartu pre používateľa** | nový – najprv chránene na PC, potom na kartu |
| Zapisovač prepisuje kartu so **„Zachovať nastavenia“** | ostane z karty a prevezme sa aj na PC; v zálohe karty je len chránený |
| Kartu zapísal niekto na PC bez zberača alebo cez Zápis obrazu | krabička si vytvorí vlastný, keď na nej človek zapne hlásenia |
| Krabička bez kľúča, hlásenia zapnuté | krabička si vytvorí vlastný; bez súhlasu nič nevznikne |

**Prevzatie kľúča z karty** (len keď si ho vytvorila krabička – PC vtedy hlási, že jej správy čakajú):
1. Kartu alebo kľúč krabičky vlož do počítača so zberačom.
2. V príkazovom riadku v priečinku zberača spusti `orchidea-zberac --kluc-krabicky E:` (písmeno ktoréhokoľvek oddielu
   karty). Karta sa len číta.
3. Odpoveď je jedna veta, napríklad „Kľúč krabičky … je uložený na tomto počítači – jej hlásenia sa prečítajú do
   5 minút.“ Čakajúce správy sa dočítajú samy.

**Staré správy OH1** (do 31. 12. 2026) PC stále prečíta svojím `KLUCE\hlasenia-tajny.txt`; krabička ich už neposiela.
Kontrola, že súbor patrí k nim: `ORCHIDEA_H360_TAJNY=<cesta> cargo test -p sklenik-korene h360_tajny`.

## Tvar správy OH2 (H499)

```text
OH2 <pseudonym: 16 malých šestnástkových> <base64url bez „=“: S (16 B) ‖ šifra ‖ značka (16 B)>
```

- Celý riadok len ASCII, 76 až 4 096 B, bez nového riadka na konci; text 1 až 3 016 B.
- `S` – 16 nových náhodných bajtov pre každú správu. HKDF-SHA-256 (RFC 5869) z `K` so soľou `ORCHIDEA hlasenia v2` a
  info `sprava ‖ S` dá 44 B: kľúč AES-256 (32 B) a nonce (12 B) – každá správa má vlastný kľúč.
- AES-256-GCM (SP 800-38D), pridané údaje `OH2 <pseudonym>`. Vnútro: počítadlo (8 B, najvyšší bajt prvý) ‖ text UTF-8.
- Počítadlo = väčšie z (posledné + 1, čas UTC v sekundách); na kartu sa uloží **skôr**, než správa odíde.
- Pôvod dokazuje značka GCM – `K` poznajú len krabička a PC vlastníka.
- Kľúč pre relé: `K_rele` = HKDF z `K` s tou istou soľou a info `rele` (32 B), v `Authorization: Bearer` ako base64url. Relé
  má uložený len jeho odtlačok SHA-256; `K` sa z neho získať nedá.

**Skúšobné vzory** (dobré aj zlé, aj pre relé): `sklenik/korene/tests/vzory/oh2.json`. Počíta ich nezávisle
`python3 nastroje/vzory_oh2.py` (Python `cryptography`; bez voľby porovná súbor, `--zapis` ho zapíše). Kľúč `00 01 … 1f`
vo vzoroch je **verejný skúšobný** – program ho ako kľúč krabičky odmietne.

## Bezpečnosť a súkromie

- **V obraze je len téma, žiadny kľúč.** Smeti na téme PC zahodí a ráta ([Zahltenie](#zahltenie)).
- **Kto má v ruke kartu krabičky, má aj jej kľúč** – len tejto jednej; ostatných krabičiek sa to netýka.
- **Nikto nezistí vlastníka:** v obraze nie je nič o ňom (žiadna adresa, meno, účet); téma je náhodný reťazec.
- **Prevádzkovateľ relé** vidí len šifru, pseudonym, čas a IP domácnosti, ktorá posiela – a IP siete vlastníka, z
  ktorej server 07 sťahuje (obsah nikdy). Iný odberateľ témy IP odosielateľa nevidí.
- Rodina na krabičke nič nevidí a nemusí nič robiť (otázku pri prvom štarte zodpovie kamarát pri inštalácii); súhlas
  sa dá na TV kedykoľvek vypnúť – vtedy sa nič neodosiela a fronta sa zahodí. Podrobné meranie ostáva len v čiernej
  skrinke na kľúči.

## Overené fakty o relé ([F] docs.ntfy.sh, 22. 12. 2026) a hypotézy [H]

- [F] Správa najviac **4 096 B**, väčšia sa pošle ako príloha → krabička drží ≤ 4 096 B.
- [F] ntfy.sh drží správy v cache **12 h**; `poll=1` vráti cache a zavrie spojenie; `since=` berie trvanie, čas
  Unix, id správy alebo `all`.
- [F] Limity ntfy.sh na návštevníka (IP): 60 požiadaviek naraz, dopĺňa sa 1 za 5 s; **250 správ za deň**.
  Krabička pošle najviac ~23 správ za deň (12 kritických + súhrn ≤ 8 častí, denné súhrny môžu padnúť dva na jeden
  deň UTC); server 96 požiadaviek poll za deň. Súhrn nezdieľa denný limit kritických (12) – inak by deň s
  12 kritickými zablokoval práve súhrn, ktorý ich vysvetľuje; súhrn má vlastné medze (najskôr ~22 h po
  predošlom, ≤ 8 správ). Krabička posiela najviac 4 správy za minútu (8-dielny súhrn ide 2 minúty).
- [F] `X-Firebase: no` – správa sa nepreposiela do Firebase.
- [H] Pri neznámom alebo vypršanom `since=<id>` relé vráti celú cache – server duplicitné id neuloží dvakrát.
- [H] Keď server 07 nebeží dlhšie než 12 h, správy z toho času sa stratia – ďalší súhrn nesie počítadlá aspoň
  posledných 7 dní; obdobie strateného súhrnu sa už neopakuje (je na karte v čiernej skrinke).

## Skúška na krabičke 02 (pred vydaním rodine)

0. **Relé:** `KLUCE\rele.txt` a oba kľúče na PC, nový zberač na PC aj serveri 07, kartu zapísať Zapisovačom (alebo doplniť
   dva riadky do `SKLENIK.TXT` a prevziať kľúč `--kluc-krabicky`). `orchidea-zberac --rele-zapis` má povedať, že sú zapísané
   všetky krabičky. Po prvej správe je v denníku krabičky `HLASENIA_CESTA cesta=rele rele_stav=200`.

1. Kľúč s `rezim=pouzivatel`, `hlasenia_von=ano` (Zapisovač: „Pri prvom štarte sa opýtať na hlásenia chýb“),
   `kanal_pouzivatel=skuska`. Po štarte v denníku `HLASENIA_SUHLAS zapisovac=ano na_krabicke=- otazka=ano (H364)`,
   o ~20 s na TV otázka „Posielať hlásenia o poruchách?“ (zamerané „Nie, ďakujem“). **Späť** → reštart → otázka
   znova. **Áno, posielať** → `HLASENIA_SUHLAS … odpoved=ano` a `hlásenia (H360): zapnuté – šifrovaný súhrn …` (až
   keď je čo poslať, najneskôr o 30 min); ďalší štart bez otázky (`na_krabicke=ano otazka=nie`).
2. O 30–31 min: prvý súhrn na relé; server 07 do 15 min: `hlásenia mimo LAN (H360): uložené zašifrované N`;
   po synchronizácii PC do 5 min: `prečítané N` (kľúč karty zapísanej Zapisovačom už na PC je; inak `--kluc-krabicky`). Súbor `ZBER_MERANI\_externe\RRRR-MM\<pseudonym>\HLASENIA_…txt`.
3. Kritická: napr. vytiahnuť sieťový kábel nestačí (nie je kritická); vyvolať pád Domova (H302) → správa
   `druh=kriticke udalost=pad_domova` do ~1 min (bez siete po návrate siete, najskôr o 5 min).
4. Vypnúť „Hlásenia chýb“ v Nastaveniach TV → `TV (H364): voľba hlásení chýb v Nastaveniach – platí hneď` a pred
   ďalším odoslaním `hlásenia (H360): vypnuté …`, nič sa neposiela.
5. Nastavenia na diaľku do skúšobného kanála (`--kanal-nastavenia … skuska`) → po kontrole kanála
   `hlásenia (H360): nastavenia na diaľku prijaté …` a súbor `ORCHIDEA/HLASENIA/NASTAVENIA.TXT` na 2. oddiele.
