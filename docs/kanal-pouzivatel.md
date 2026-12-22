# Kanál aktualizácií obrazu u používateľa (H350)

Krabička v obraze u používateľa (`rezim=pouzivatel`, H340) nemá zberač. Novú verziu si **raz za 24 h** (prvý raz
10 min po štarte) pozrie sama vo verejnom vydaní GitHubu so značkou **`pouzivatel-stabilne`** – len požiadavkou
GET, nič neodosiela. Kód: `sklenik/korene/src/kanal.rs` (formát, podpis), `sklenik/klic/src/aktualizacia_pouzivatel.rs`
(klient), `sklenik/klic/src/aktualizacia.rs` (zápis na kartu, skúška, návrat – R264).

**Kým vydanie `pouzivatel-stabilne` neexistuje, krabička nerobí nič** (404 → riadok do denníka raz za deň).
Cez Vianoce sa do kanála nič nevydáva.

## Kto podpisuje

Len **vlastník** na svojom počítači. Súkromný kľúč (`kanal-pouzivatel-tajny.txt`) je **len v priečinku kľúčov na
jeho počítači** – nikdy v repozitári, e-maile, cloude ani na GitHube. Verejný kľúč je konštanta `VEREJNY_KLUC`
v `sklenik/korene/src/kanal.rs`. Vydanie podpísané iným kľúčom krabička odmietne.

Nový pár (len keby sa kľúč stratil alebo unikol): `orchidea-zberac --kanal-kluce <priečinok mimo repozitára>` – a
nový verejný kľúč do `VEREJNY_KLUC`. Krabičky so starým kľúčom vtedy treba raz prepáliť (alebo im ešte starým kľúčom
vydať verziu s novým kľúčom).

## Ako vydať

1. Vyber verziu, ktorá **už beží bez chýb na krabičkách vlastníka** (balík `klic-aarch64` z vydania
   `aktualizacia-klic`: stiahni `aktualizacia-klic-aarch64.tar.gz` a rozbaľ – vznikne priečinok `klic-aarch64`).
2. Na svojom počítači:
   `orchidea-zberac --kanal-vydanie <cesta k kanal-pouzivatel-tajny.txt> <priečinok klic-aarch64> <výstupný priečinok>`
   Nástroj overí balík (BLAKE3 každého súboru), zapíše `stav-pouzivatel.txt`, podpis `stav-pouzivatel.podpis`
   (overí ho verejným kľúčom v programe) a súbory balíka pod menami `klic-aarch64--init`,
   `klic-aarch64--usr--bin--…`.
3. Na GitHube: **Releases → vydanie so značkou `pouzivatel-stabilne`** (prvý raz „Draft a new release“, značka
   `pouzivatel-stabilne`, zverejniť – nie koncept). Nahraj **najprv súbory `klic-aarch64--…`, nakoniec
   `stav-pouzivatel.txt` a `stav-pouzivatel.podpis`** (staré súbory s rovnakým menom nahraď). Súbory predošlej
   verzie, ktoré nová nemá, zmaž až potom.

Krabička nainštaluje len **novšiu** verziu (iná verzia a neskorší čas zostavenia), len keď podpis aj všetky BLAKE3
sedia. Stiahne ju mimo filmu a pod **prahom tepla** (H356: začiatok brzdenia strážcu – X96 u používateľa 78 °C;
po 24 h odkladov teplom aj nad ním pri vypnutom obraze, nikdy nad stropom 82 °C). **Na kľúč zapisuje len v okne**
(H356 – pôvodne `aktualizacia/` na 1., zavádzacom oddiele; od H362 na 2. oddiele, okno ostáva ako poistka):
**10 min po vypnutí obrazu**, **v noci 3–5 h**, alebo po
**3 dňoch čakania** kedykoľvek mimo filmu. Reštartuje sa **len keď sa nepozerá** (televízor v pohotovosti alebo
vypnutý obraz, alebo noc 3–5 h; vždy bez filmu a 10 min bez klávesu). Nová verzia je na skúške: potvrdí ju posudok
zdravia a 15 min behu, inak (H356: **4 pokusy**, pád, nezdravá) sa krabička sama vráti na poslednú potvrdenú
verziu alebo KLÍČ z karty a **túto verziu už nikdy nenainštaluje**. Jadro, popis hardvéru ani U-Boot sa touto
cestou nemenia.

**Pokus (H356):** ráta sa len **teplý reštart** – pád, strážny časovač, reštart skúšky bez potvrdenia – a zlý
posudok zdravia (ten verziu vráti hneď). Štart po **vypnutí prúdu** počas skúšky sa neráta (najviac 6-krát po sebe):
štartér to pozná podľa záznamníka pádov (pstore/ramoops – pamäť prežije teplý reštart, vypnutie prúdu nie). Doska
bez záznamníka: každý štart je pokus. Krabičky vlastníka so zberačom: bez zmeny (2 pokusy).

**Núdzová cesta (H356):** keď overenie certifikátu GitHubu zlyhá **3 dni po sebe** (zlé hodiny, staré koreňové
autority), krabička stiahne stav a súbory **bez overenia certifikátu**. Obsah chráni ďalej podpis ECDSA a BLAKE3,
staršiu verziu nepustí čas zostavenia. V denníku riadok `AKTUALIZACIA_NUDZA tls=…`. Každá ďalšia kontrola skúša
najprv bežné overenie.

Počty dní (odklad teplom, čakanie na okno, zlyhané overenie) sú v malom súbore `kanal.txt` v priečinku aktualizácie
na kľúči (`aktualizacia/kanal.txt`, od H362 `ORCHIDEA/AKTUALIZACIA/kanal.txt` na 2. oddiele) – prežijú vypnutie; nový
štart = nový deň. Zmazanie súboru = od nuly.

## Skúšobný kanál (H356)

Riadok **`kanal_pouzivatel=skuska`** v `SKLENIK.TXT` (Zapisovač ho nepíše; predvolené `stabilny`) prepne krabičku na
vydanie **`pouzivatel-skuska`**. Všetko ostatné je rovnaké – ten istý verejný kľúč, ten istý podpísaný stav (riadok
`kanal=pouzivatel-stabilne` sa nemení), takže overenú verziu stačí zo skúšky **preniesť** do `pouzivatel-stabilne`
(nahrať tie isté súbory), nepodpisuje sa znova.

Príprava: `orchidea-zberac --kanal-vydanie <tajný súbor> <priečinok klic-aarch64> <výstup> skuska` (štvrtý argument
`stabilny` alebo nič = stabilný kanál; mení sa len to, akú značku nástroj vypíše).

### Postup skúšky na 02 (pred vydaním rodine)

Na 02 (obraz u používateľa) pridaj do `SKLENIK.TXT` riadok `kanal_pouzivatel=skuska`. Denník: riadky
`aktualizácie (H350)`, `aktualizácia (R264)`, `aktualizácia (H356)`. Po každom kroku na GitHube počkaj na kontrolu
(10 min po štarte, potom raz za 24 h; rýchlejšie = reštart 02). Zápis príde až v okne – **vypni televízor a počkaj
10 min**.

1. **Dobrá verzia:** vydaj novšiu verziu do `pouzivatel-skuska`. Čakaj: `verzia … pripravená`, po vypnutí obrazu
   reštart, `na skúške (pokus 1 …)`, po 15 min potvrdenie. Na kľúči `aktualizacia/stav.txt`: `dobra=<verzia>`.
2. **Zlý podpis:** v `stav-pouzivatel.txt` vo vydaní zmeň jeden znak (napr. čas) a nahraj ho bez nového podpisu.
   Čakaj: `ODMIETNUTÉ – podpis stavu kanála ✗`; súbory sa nesťahujú, na kľúči sa nič nezmení.
3. **Zlý BLAKE3:** nahraj správny stav aj podpis, ale jeden súbor `klic-aarch64--…` iný (napr. z inej verzie).
   Čakaj: `ODMIETNUTÉ – … odtlačok BLAKE3 nesedí`; nič sa nezapíše.
4. **Verzia s úmyselným pádom → návrat:** zostav verziu, ktorá hneď po štarte spadne (alebo zamrzne), a vydaj ju.
   Čakaj 4 pokusy (riadok štartéra `spúšťam … pokus 1 z 4` … `4 z 4`; strážny časovač alebo pád = teplý reštart), potom
   `beží … potvrdená` predošlá verzia a `zlyhane=<verzia>` v `stav.txt`. Táto verzia sa už nikdy nenainštaluje.
5. **Vytiahnutie prúdu pri zápise:** v okne zápisu (10 min po vypnutí TV) vytiahni napájanie počas sťahovania alebo
   zápisu (`verzia … overená a na karte` ešte nie je v denníku). Po zapnutí: 02 štartuje z poslednej potvrdenej
   verzie alebo KLÍČA z karty, napoly zapísaný priečinok sa pri ďalšom zápise zmaže a verzia sa stiahne znova.
   Navyše: vytiahni prúd **počas skúšky** (do 15 min po reštarte) – po zapnutí riadok
   `predošlý štart … skončil vypnutím prúdu – pokus sa neráta` (ak ho nevidíš a namiesto toho `pokus 2`, záznamník
   pádov na 02 vypnutie prúdu nerozlíši – zapíš to do správy; platia aj tak 4 pokusy).
6. **Plný kľúč:** zaplň 1. oddiel kľúča (skopíruj veľký súbor) tak, aby zostalo menej ako veľkosť verzie. Čakaj:
   `verzia … sa nezmestí na kartu` – nič sa nezapíše, 02 beží ďalej (kontrola sa opakuje o hodinu). Súbor zmaž –
   pri ďalšej kontrole sa verzia stiahne a zapíše.

Na konci vráť `kanal_pouzivatel=stabilny` (alebo riadok zmaž) a prenes overenú verziu do `pouzivatel-stabilne`.

## Nastavenia na diaľku (H360)

Stav kanála môže niesť aj **podpísané nastavenia** (`nastav <kľúč>=<hodnota>`, `nastavenia_cas=<s>`) – frekvencia
hlásení, limity kritických správ, podrobné meranie, téma relé. Krabička ich prijme len z overeného podpisu, z bieleho
zoznamu a v medziach a len novšie ako uložené – **aj keď stav nenesie novú verziu** (stav len s nastaveniami nemá
riadok `druh=` → „nič nové“, nič sa nesťahuje). Staršie KLÍČE (H350) tieto riadky preskočia.

- `orchidea-zberac --kanal-nastavenia <tajný súbor> <súbor nastavení> <výstup> [stabilny|skuska]` – balík zo
  staršieho `stav-pouzivatel.txt` vo výstupe ostane, nahradia sa len nastavenia; nahraj `stav-pouzivatel.txt` a
  `.podpis`.
- `--kanal-vydanie` nastavenia zo staršieho stavu vo výstupe zachová.

Kľúče, medze a postup: `docs/hlasenia-pouzivatel.md`.

## Obsah Domova na diaľku (H362)

Krabička mimo LAN nemá zberač, takže meno a ikonu dlaždice S3, pravidlá tematických zoznamov ani šetriče zo
`ZBER_MERANI\_domov` nikdy nedostane. Stav kanála preto môže niesť aj **podpísaný obsah** (riadky `obsah verzia=…`,
`obsah cas=…`, `obsah subor=<cesta> <veľkosť> <BLAKE3>`) a vydanie súbory `obsah--S3--IKONA.PNG` a pod. Kód:
`sklenik/korene/src/obsah.rs` (formát, biely zoznam, atomické prepnutie), `sklenik/klic/src/obsah_kanala.rs` (klient,
Domov).

**Čo smie ísť von (biely zoznam – nič iné):**

| v `_domov` | v obsahu | overenie |
|---|---|---|
| `S3\APLIKACIA.TXT` | meno dlaždice | UTF-8, najviac 4 kB |
| ikona v `S3\` (výber ako pri zberači, H162) | `S3/IKONA.PNG` alebo `IKONA.JPG` | podpis PNG/JPEG a rozmer, najviac 1 MiB, jedna |
| `TEMATICKE-ZOZNAMY.TXT` | pravidlá tematických zoznamov S3 (H206) | UTF-8, najviac 16 kB |
| `SETRICE\BALIKY.TXT` | zoznam balíkov šetričov | rozbor ako zabudovaný `setrice/BALIKY.TXT` |
| `SETRICE\PRAVIDLA.TXT` | stratégia šetričov | len `na_krabicke=`, `vymena_mesacne=` (medze ako `ROZVRH.TXT`) |

Všetko ostatné v `_domov` (aj `_ikony-na-vyber`, miesto domácnosti, IPTV, tokeny…) sa **neprenesie** – nástroj vypíše
len počet, nie mená. Krabička obsah so súborom mimo zoznamu odmietne celý.

**Druhá dlaždica (súkromná aplikácia) do obsahu nikdy nejde (H366):** nástroj jej podpriečinok v `_domov`
neotvorí ani nespočíta a krabička taký súbor odmietne. Na krabičkách mimo LAN ostane jej zabudovaná podoba.

**POZOR – vydanie je verejné:** meno a ikonu S3 v obsahu uvidí každý, kto otvorí vydanie na GitHube. Ak meno
aplikácie nemá byť verejné, nechaj v `_domov` len ikonu (alebo obsah nevydávaj).

**Ako vydať obsah** (len vlastník, ten istý tajný kľúč kanála):

1. Uprav `ZBER_MERANI\_domov` ako pre krabičky v LAN.
2. `orchidea-zberac --kanal-obsah <cesta k kanal-pouzivatel-tajny.txt> <cesta k ZBER_MERANI> <výstupný priečinok>
   [stabilny|skuska]` – rovnaký výstupný priečinok ako pre `--kanal-vydanie` (balík KLÍČA aj nastavenia zo staršieho
   stavu ostanú; `--kanal-vydanie` a `--kanal-nastavenia` zase zachovajú obsah). Nástroj najprv overí podpis
   verejným kľúčom v programe, potom zapíše súbory `obsah--…`, `stav-pouzivatel.txt` a `.podpis` a vypíše zoznam.
   Verzia obsahu = dátum a čas vydania (`2026-12-27-1830`).
3. Na GitHube do vydania `pouzivatel-stabilne` (alebo `pouzivatel-skuska`): **najprv súbory `obsah--…`, nakoniec
   `stav-pouzivatel.txt` a `stav-pouzivatel.podpis`**.

**Na krabičke:** pri kontrole kanála (10 min po štarte, potom raz za 24 h, mimo filmu a pod prahom tepla) overí podpis,
biely zoznam, veľkosť a BLAKE3 každého súboru a jeho obsah; prijme len **novší** čas vydania. Zapíše ho na **2. oddiel**
do `ORCHIDEA/OBSAH/<verzia>/` – celý do `<verzia>.novy`, premenovanie, až potom ukazovateľ (dva sloty `aktualny-1|2`
s BLAKE3): výpadok prúdu nechá predošlý obsah. **Bez reštartu** – Domov dlaždice prekreslí a pravidlá tematických
zoznamov vezme hneď. Denník: `obsah Domova (H362): …`, Domov `TV domov z kanála (H362): …` (len cesty, nič z obsahu).

**Poradie zdrojov:** obsah zo zberača (krabička vlastníka v LAN) > obsah z kanála > zabudovaný (karta `S3/…`, balík
.deb, katalóg). V obraze u používateľa je balík `_domov` na karte len záloha zo Zapisovača (stav pri výrobe obrazu),
preto obsah z kanála má prednosť pred ním. **Údaje používateľa sa nikdy neprepíšu** (IPTV, párovanie S3, obec počasia,
voľby v Nastaveniach, voľby tematických zoznamov) – obsah má vlastný priečinok a je len vrstva pod nimi.

Šetriče (`SETRICE\…`) krabička prijme, overí a uloží; služba šetričov ich zatiaľ nečíta (platí zabudovaný zoznam).

**Zrušiť obsah:** vydaj nový obsah (napr. len ikonu); celkom zrušiť na krabičke = zmazať `ORCHIDEA/OBSAH` na 2. oddiele.

## Priečinok aktualizácie na 2. oddiele (H362)

`aktualizacia/` bol na 1., zavádzacom oddiele kľúča – výpadok prúdu pri zápise mohol poškodiť oddiel, z ktorého sa
štartuje. Od H362 KLÍČ v obraze u používateľa ukladá verzie, `stav.txt`, `kanal.txt` aj `pred.txt` do
**`ORCHIDEA/AKTUALIZACIA/` na 2. oddiele** (náš zväzok FAT32 ORCHIDEA, nikdy vstavaná pamäť):

- **Štartér číta oba oddiely:** najprv `ORCHIDEA/AKTUALIZACIA/stav.txt` na 2. oddiele (len ak patrí tomuto KLÍČU
  z karty – riadok `karta=`), inak `aktualizacia/` na 1. ako doteraz. So stavom na 2. oddiele pripojí 1. oddiel **len na
  čítanie**: potvrdené verzie spred H362 tam ostávajú platné a spustia sa odtiaľ. Pokusy aj potvrdenie sa zapisujú len
  na 2. oddiel.
- **Prvý zápis** prenesie stav z 1. oddielu (potvrdená verzia, zlyhané, malé súbory) na 2. oddiel; 1. oddiel sa
  nezmení.
- **Len keď to štartér vie:** obraz zapísaný pred H362 (aj kľúč rodiny z 23. 12.) má starý štartér, ktorý 2. oddiel
  nečíta – nová verzia to pozná (štartér s H362 jej nastaví premennú `ORCHIDEA_STARTER_ODDIEL2`) a ukladá ďalej na
  1. oddiel. Zavádzací oddiel sa prestane zapisovať až po novom zápise kľúča Zapisovačom s H362.
- **Nová karta** (Zapisovač): stav na 2. oddiele patrí starému KLÍČU z karty (`karta=`) – štartér ho nepoužije a
  KLÍČ ho pri prvom zápise nahradí. Nová karta tak nikdy nespustí staršiu aktualizáciu.
- Krabičky vlastníka (so zberačom) bez zmeny – ich štartér na 2. oddiele stav nenájde.
- Okno zápisu H356 ostáva (poistka – zápis na 2. oddiel nesmie zdržať film ani zohriať krabičku).

## Ako vrátiť

- **Zastaviť kanál:** zmaž `stav-pouzivatel.txt` (alebo celé vydanie) – krabičky ďalej nerobia nič.
- **Zlá verzia:** krabička sa vráti sama (skúška R264). Staršiu verziu **nemožno vydať znova** (krabička berie len
  novší čas zostavenia) – oprava = nové zostavenie (napr. revert v `main`) a nové vydanie podľa bodov 1–3.
- **Na krabičke ručne:** zmazanie priečinka `aktualizacia` na spúšťacom USB kľúči (od H362 aj
  `ORCHIDEA/AKTUALIZACIA` na 2. oddiele) = beží KLÍČ zapísaný Zapisovačom.
- **Vypnúť na jednej krabičke:** riadok `aktualizacie_pouzivatel=nie` v `SKLENIK.TXT` (Zapisovač ho nemení).
