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

## Ako vrátiť

- **Zastaviť kanál:** zmaž `stav-pouzivatel.txt` (alebo celé vydanie) – krabičky ďalej nerobia nič.
- **Zlá verzia:** krabička sa vráti sama (skúška R264). Staršiu verziu **nemožno vydať znova** (krabička berie len
  novší čas zostavenia) – oprava = nové zostavenie (napr. revert v `main`) a nové vydanie podľa bodov 1–3.
- **Na krabičke ručne:** zmazanie priečinka `aktualizacia` na spúšťacom USB kľúči = beží KLÍČ zapísaný Zapisovačom.
- **Vypnúť na jednej krabičke:** riadok `aktualizacie_pouzivatel=nie` v `SKLENIK.TXT` (Zapisovač ho nemení).
