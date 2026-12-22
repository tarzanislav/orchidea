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
(H356 – `aktualizacia/` je na 1., zavádzacom oddiele): **10 min po vypnutí obrazu**, **v noci 3–5 h**, alebo po
**3 dňoch čakania** kedykoľvek mimo filmu. Reštartuje sa **len keď sa nepozerá** (televízor v pohotovosti alebo
vypnutý obraz, alebo noc 3–5 h; vždy bez filmu a 10 min bez klávesu). Nová verzia je na skúške: potvrdí ju posudok
zdravia a 15 min behu, inak (H356: **4 pokusy**, pád, nezdravá) sa krabička sama vráti na poslednú potvrdenú
verziu alebo KLÍČ z karty a **túto verziu už nikdy nenainštaluje**. U-Boot ani 1. oddiel sa touto cestou nikdy
nemenia; jadro a popis hardvéru Amlogic (X96, C4) len podľa časti **H361** nižšie.

**Pokus (H356):** ráta sa len **teplý reštart** – pád, strážny časovač, reštart skúšky bez potvrdenia – a zlý
posudok zdravia (ten verziu vráti hneď). Štart po **vypnutí prúdu** počas skúšky sa neráta (najviac 6-krát po sebe):
štartér to pozná podľa záznamníka pádov (pstore/ramoops – pamäť prežije teplý reštart, vypnutie prúdu nie). Doska
bez záznamníka: každý štart je pokus. Krabičky vlastníka so zberačom: bez zmeny (2 pokusy).

**Núdzová cesta (H356):** keď overenie certifikátu GitHubu zlyhá **3 dni po sebe** (zlé hodiny, staré koreňové
autority), krabička stiahne stav a súbory **bez overenia certifikátu**. Obsah chráni ďalej podpis ECDSA a BLAKE3,
staršiu verziu nepustí čas zostavenia. V denníku riadok `AKTUALIZACIA_NUDZA tls=…`. Každá ďalšia kontrola skúša
najprv bežné overenie.

Počty dní (odklad teplom, čakanie na okno, zlyhané overenie) sú v malom súbore `aktualizacia/kanal.txt` na kľúči –
prežijú vypnutie; nový štart = nový deň. Zmazanie súboru = od nuly.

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

## Jadro a popis hardvéru Amlogic – X96 a C4 (H361)

Ten istý podpísaný stav môže niesť aj **balík jadra** `zavadzanie-aarch64`: jadro `amlogic/Image`, popisy hardvéru
`dtb/amlogic/*.dtb` a nastavenia extlinux (riadok jadra APPEND). Riadky majú predponu `zavadzanie ` (`zavadzanie
druh=zavadzanie`, `zavadzanie subor=amlogic/Image …`) – staršie KLÍČE ich preskočia. Súbory vydania:
`zavadzanie-aarch64--amlogic--Image`, `zavadzanie-aarch64--dtb--amlogic--meson-sm1-x96-air-gbit.dtb`… Súbory RPi
kanál nenesie (**RPi ostáva na H33**, v denníku RPi žiadny riadok H361). Kód: `sklenik/klic/src/jadro_amlogic.rs`
(sada A/B – cesta H262), `sklenik/korene/src/kanal.rs` (stav), skript U-Bootu `sklenik/boot/amlogic/jadro.cmd`.

**Kam:** do **neaktívnej sady A/B na 2. oddiele** (`jadro/a` alebo `jadro/b`, stav `jadro/stav.txt`, počítadlo
`jadro/pokus.txt`). **1. oddiel ani `u-boot.ext` sa na diaľku nikdy nemenia** – jadro zo Zapisovača na 1. oddiele je
vždy poistka.

**Kedy sa zapíše** (všetko musí platiť):

- krabička je X96 alebo C4 a na 1. oddiele je `amlogic/jadro.scr` (háčik H262);
- **KLÍČ nič nové nemá** (stav nenesie novšiu verziu KLÍČA, alebo tá tu zlyhala) a KLÍČ nie je na skúške – nikdy
  dve skúšky naraz (kým je jadro na skúške alebo čaká na reštart, nová verzia KLÍČA počká);
- **podpis** stavu sedí a každý súbor sedí veľkosťou aj **BLAKE3** (zlé → nič sa nezapíše, riadok `ODMIETNUTÉ`);
- **nikdy staršie jadro:** známy čas zostavenia, nie starší ako aktívna sada (rovnaký len pri tej istej verzii),
  ako skúšaná sada ani **ako bežiaci KLÍČ** (preto nástroj berie jadro z toho istého behu CI ako KLÍČ);
- mimo filmu a pod prahom tepla (ako KLÍČ), **len v okne zápisu** (10 min po vypnutí obrazu, noc 3–5 h, po 3 dňoch
  čakania);
- na 2. oddiele je miesto pre sadu **a 64 MB navyše** (inak `nezmestí sa`, nič sa nezapíše);
- **súlad so sieťou (H359):** sada dostane **ten istý popis hardvéru**, s akým krabička štartuje z 1. oddielu
  (`x96.conf`: `FDTDIR` = gbit, `FDT …/meson-sm1-x96-air.dtb` = 100 Mb/s; C4 vždy `meson-sm1-odroid-c4.dtb`). U-Boot
  ho číta zo `skl_fdt_a|b` v `jadro/stav.txt`. **Starší `amlogic/jadro.scr`** (obraz spred H361) vie len gbit – na
  X96 so sieťou 100 Mb/s sa vtedy jadro **nemení** (riadok `… zavádzač … starší ako H361 …`; pomôže nový obraz zo
  Zapisovača). Kým H359 práve prepína (beží iný popis ako má `x96.conf`), jadro počká.

**Skúška a potvrdenie:** reštart do skúšky **len keď sa nepozerá** (TV v pohotovosti alebo vypnutý obraz, noc
3–5 h; nikdy počas filmu, 10 min bez klávesu). U-Boot zvýši počítadlo (`jadro/pokus.txt`), spustí strážny časovač
60 s a štartuje novú sadu (`sklenik.jadro=a|b` v `/proc/cmdline`). Sada sa **potvrdí**, keď platí všetko:
**posudok zdravia** (H328 – hlavná slučka beží, Domov beží, ak bežal pred reštartom), **15 min behu** a **sieť
(linka a adresa IP), ak fungovala pred reštartom do skúšky**. Potom je aktívna, predošlá sada sa zmaže.

**Návrat:**

- **nezdravá** (Domov nenabehol alebo padá) → skúška sa hneď zruší, reštart, U-Boot spustí predošlú sadu (alebo
  jadro z 1. oddielu); verzia sa už nikdy neskúsi;
- **nepotvrdená do 15 min** (napr. bez siete) → reštart, keď sa nepozerá → U-Boot **2. pokus**; ani ten nie →
  predošlá sada; verzia zlyhaná, už nikdy znova;
- **zamrznutie** → strážny časovač (60 s v U-Boote, potom jadro) → ďalší pokus, po 2 pokusoch predošlá sada;
- po 3 zlyhaných verziách bez jedinej úspešnej sa jadro po sieti už neskúša (zavádzač zrejme H262 nepozná).

**Pozor – rozdiel oproti KLÍČU (H356):** U-Boot nerozlíši vypnutie prúdu od pádu – **vypnutie prúdu počas skúšky
jadra je pokus** (2 pokusy, nie 4). Dobré jadro sa tak môže zapísať ako zlyhané; krabička ostane na predošlom.

### Ako vydať jadro

1. Z vydania **`aktualizacia-klic`** stiahni **z toho istého behu** `aktualizacia-klic-aarch64.tar.gz` aj
   `aktualizacia-zavadzanie-aarch64.tar.gz` a rozbaľ ich (priečinky `klic-aarch64` a `zavadzanie-aarch64`).
2. Na svojom počítači:
   `orchidea-zberac --kanal-vydanie <tajný súbor> <priečinok klic-aarch64> <výstup> skuska --zavadzanie
   <priečinok zavadzanie-aarch64>` (pre stabilný kanál namiesto `skuska` napíš `stabilny`). Nástroj vyberie len
   súbory Amlogic (jadro, 3 popisy hardvéru, 2 nastavenia extlinux), overí BLAKE3 a **odmietne jadro staršie ako
   KLÍČ** toho istého vydania. Vypíše `H361: stav nesie aj jadro Amlogic …`.
3. Na GitHube nahraj **najprv** súbory `klic-aarch64--…` a `zavadzanie-aarch64--…`, **nakoniec**
   `stav-pouzivatel.txt` a `stav-pouzivatel.podpis`.

Bez `--zavadzanie` stav jadro nenesie (nástroj to vypíše) – krabičky jadro nemenia. `--kanal-nastavenia` riadky
jadra zachová.

### Postup skúšky jadra na 02 (X96) a C4 – pred vydaním rodine (2 týždne)

Predpoklad: krabička v obraze u používateľa (`rezim=pouzivatel`) s `kanal_pouzivatel=skuska` v `SKLENIK.TXT`.
Denník: riadky `jadro Amlogic (H262)`, `jadro Amlogic (H361)`, `aktualizácie (H361)`. Stav sady: súbor
`jadro/stav.txt` na **2. oddiele** kľúča (`skl_aktivne`, `skl_fdt_a|b`, `verzia`, `cas`, `zlyhane`). Zápis aj reštart
prídu až keď sa nepozerá – **vypni televízor a počkaj 10 min**. Rýchlejšia kontrola = reštart krabičky.

1. **Dobré jadro (02):** vydaj KLÍČ + jadro z toho istého behu do `pouzivatel-skuska`. Ak je KLÍČ novší, najprv
   prebehne jeho skúška (R264) – jadro príde až v ďalšom kole. Čakaj: `aktualizácie (H361): jadro Amlogic – jadro
   … zapísané a overené do sady A`, potom `reštart do nového jadra (1. reštart; Domov …, sieť funguje)`, po štarte
   `beží nové jadro zo sady A … potvrdí ho posudok zdravia, 15 min behu a sieť`, `posudok zdravia nového jadra –
   zdravé` a po 15 min `sada A potvrdená`. V `jadro/stav.txt`: `skl_aktivne=a`,
   `skl_fdt_a=amlogic/meson-sm1-x96-air-gbit.dtb`. Na 1. oddiele sa nič nezmenilo (dátumy súborov).
2. **Zlý podpis:** v `stav-pouzivatel.txt` vo vydaní zmeň jeden znak v riadku `zavadzanie …` a nahraj bez nového
   podpisu. Čakaj: `ODMIETNUTÉ – podpis stavu kanála ✗` (KLÍČ aj jadro); `jadro/` sa nezmení.
3. **Zlý BLAKE3:** správny stav aj podpis, ale súbor `zavadzanie-aarch64--amlogic--Image` z inej verzie. Čakaj:
   `ODMIETNUTÉ – jadro …: … BLAKE3 …; nič sa nezapísalo`.
4. **Bez siete → 2. pokus:** po reštarte do skúšky vytiahni sieťový kábel na viac ako 15 min. Čakaj: `nové jadro sa
   po 15 min nepotvrdilo (sieť …)`, po vypnutí TV reštart (U-Boot `pokus 2 z 2`); kábel vráť – potvrdí sa.
5. **Návrat po 2 pokusoch:** počas skúšky (do 15 min po reštarte) **dvakrát vytiahni prúd** (pokus 1 a 2). Pri treťom
   štarte U-Boot spustí predošlé jadro; denník `aktualizácia jadra zlyhala – návrat (… 2 pokus(y) …)`, v
   `jadro/stav.txt` `zlyhane=<verzia>`. Táto verzia sa už nikdy nezapíše.
6. **Film:** v okne zápisu pusti film – `prerušené (film alebo teplo)`, nič sa nezapíše ani nereštartuje.
7. **Plný 2. oddiel:** nechaj na 2. oddiele menej ako veľkosť sady + 64 MB – `nezmestí sa`, nič sa nezapíše.
8. **C4:** krok 1 (nastavenie `extlinux/extlinux.conf`, `skl_fdt_*=amlogic/meson-sm1-odroid-c4.dtb`). Cesta so
   zberačom (dnešný H262) ostáva: po novej verzii KLÍČA od zberača riadok `… zapísaná a overená do sady … popis
   dtb/amlogic/meson-sm1-odroid-c4.dtb` a potvrdenie odpoveďou zberača ako doteraz.
9. **RPi (kontrola):** RPi v režime používateľa s tým istým vydaním – žiadny riadok H361, nič sa nezapisuje.

X96 so sieťou **100 Mb/s** je overená len skúškami (`h361_h359_sulad`); na 02 (gbit) by popis 100 Mb/s vzal sieť.

## Ako vrátiť

- **Zastaviť kanál:** zmaž `stav-pouzivatel.txt` (alebo celé vydanie) – krabičky ďalej nerobia nič.
- **Zlá verzia:** krabička sa vráti sama (skúška R264). Staršiu verziu **nemožno vydať znova** (krabička berie len
  novší čas zostavenia) – oprava = nové zostavenie (napr. revert v `main`) a nové vydanie podľa bodov 1–3.
- **Na krabičke ručne:** zmazanie priečinka `aktualizacia` na spúšťacom USB kľúči = beží KLÍČ zapísaný Zapisovačom.
- **Jadro (H361):** vydaj stav bez `--zavadzanie` – krabičky jadro ďalej nemenia (aktívna sada ostáva). Na krabičke
  ručne: zmaž `jadro/stav.txt` na **2. oddiele** kľúča = U-Boot štartuje jadro z 1. oddielu (Zapisovač).
- **Vypnúť na jednej krabičke:** riadok `aktualizacie_pouzivatel=nie` v `SKLENIK.TXT` (Zapisovač ho nemení).
