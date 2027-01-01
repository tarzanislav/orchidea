# Kanál aktualizácií obrazu u používateľa (H350)

Krabička v obraze u používateľa (`rezim=pouzivatel`, H340) nemá zberač. Novú verziu si **raz za 24 h** (prvý raz
10 min po štarte) pozrie sama vo verejnom vydaní GitHubu so značkou **`pouzivatel-stabilne`** – len požiadavkou
GET, nič neodosiela. Kód: `sklenik/korene/src/kanal.rs` (formát, podpis), `sklenik/klic/src/aktualizacia_pouzivatel.rs`
(klient), `sklenik/klic/src/aktualizacia.rs` (zápis na kartu, skúška, návrat – R264).

**Kým vydanie `pouzivatel-stabilne` neexistuje, krabička nerobí nič** (404 → riadok do denníka raz za deň).
Cez Vianoce sa do kanála nič nevydáva.

## Kto podpisuje

Len **vlastník** na svojom počítači. Od H500 je podpis **dvojitý** – ECDSA P-384 a SLH-DSA-SHA2-128s, platia len oba naraz
(tvar, kontext a vzory: `docs/dvojpodpis.md`). Tajné kľúče (`kanal-tajne-kluce.dpapi`) sú **len v priečinku `KLUCE` na jeho
počítači**, chráni ich Windows a zálohu na USB heslo – nikdy v repozitári, e-maile, cloude ani na GitHube. Verejné kľúče sú
konštanta `VEREJNY_KLUC` v `sklenik/korene/src/kanal.rs`. Vydanie podpísané inými kľúčmi krabička odmietne.

**Kým je `VEREJNY_KLUC` prázdny, kanál sa vôbec nespustí** – krabička nič nesťahuje a v denníku je riadok
`aktualizácie (H500): kanál je VYPNUTÝ – tento program ešte nemá verejné kľúče vydavateľa …`. Postup: vlastník spustí
`KLUCE-VYTVORIT.bat` a `KLUCE-ZALOHA.bat` (do `KLUCE` ich uloží zberač), pošle `VEREJNE-KLUCE.TXT` vláknu A, vlákno A doplní `VEREJNY_KLUC` (preklad stráži dĺžky
a odmietne skúšobný kľúč) a nová zostava ide na kartu aj do zberača.

**Kontrola kľúčov v programe (H503):** skúška `h503_verejny_kluc_v_programe` zastaví preklep (veľké číslice, bod mimo krivky).
Odtlačok kľúčov v programe je v súhrne CI, na začiatku denníka zberača, v denníku krabičky
(`aktualizácie (H503): verejné kľúče aktualizácií v tomto programe: odtlačok …`) a vypíše ho
`orchidea-zberac --kluce-odtlacok` – ten ho aj porovná s `VEREJNE-KLUCE.TXT` (**SEDÍ** / **NESEDÍ**). Musí byť rovnaký ako
`odtlacok=` v tom súbore; inak kartu nezapisuj.

Nové kľúče: starý priečinok `KLUCE` odlož (nemaž), spusti `KLUCE-VYTVORIT.bat` a postupuj podľa `docs/dvojpodpis.md`, časť
**Výmena kľúčov aktualizáciou** (H506) – prechodné vydanie podpíše ešte stará sada. Keď sa stará stratila aj so zálohou a program
nemá záložnú sadu, krabičky treba raz prepáliť.

## Ochrana proti staršiemu stavu (H500)

Krabička prijme len verziu s **neskorším časom zostavenia**, ako má bežiaci program, a navyše **nie staršiu, ako už raz prijala**.
Najvyšší prijatý čas zostavenia a najvyšší prijatý čas nastavení (`nastavenia_cas`) si drží na 2. oddiele v dvoch kópiách
(`ORCHIDEA/KANAL/PRIJATE.TXT`, `PRIJATE-2.TXT`, každá s kontrolným odtlačkom), takže platia aj vtedy, keď beží starší program
z karty. Zapisujú sa hneď po overení podpisu a len keď narastú.

- **Záznam chýba, je poškodený, alebo sa karta nedá prečítať:** krabička sa nezastaví – platí aspoň čas bežiaceho programu, dôvod je
  v denníku a záznam vznikne znova pri najbližšom overenom stave. Jedna poškodená kópia nevadí.
- **Pre vydávanie:** oprava zlého vydania je vždy **nová zostava s neskorším časom**. Staršie vydanie krabička, ktorá už videla
  novšie, odmietne riadkom `ODMIETNUTÉ – verzia … je staršia ako už prijatá` – platí to aj pri prechode zo skúšobného kanála
  na stabilný. Balík s časom v budúcnosti nástroj nepodpíše.

## Ako vydať

1. Vyber verziu, ktorá **už beží bez chýb na krabičkách vlastníka** (balík `klic-aarch64` z vydania
   `aktualizacia-klic`: stiahni `aktualizacia-klic-aarch64.tar.gz` a rozbaľ – vznikne priečinok `klic-aarch64`).
2. Na svojom počítači:
   `orchidea-zberac --kanal-vydanie <priečinok KLUCE> <priečinok klic-aarch64> <výstupný priečinok>`
   Nástroj overí balík (BLAKE3 každého súboru), zapíše `stav-pouzivatel.txt`, podpis `stav-pouzivatel.podpis`
   (overí ho verejnými kľúčmi v programe) a súbory balíka pod menami `klic-aarch64--init`,
   `klic-aarch64--usr--bin--…`. Hotový výstup ešte raz prečíta z disku a posúdi ho **presne ako krabička** (podpis,
   veľkosť a BLAKE3 každého súboru pod menom súboru vydania); dve cesty balíka, ktoré by dali rovnaké meno súboru
   vydania, sú chyba. Kedykoľvek neskôr to isté urobí `orchidea-zberac --kanal-over <priečinok>` – aj nad súbormi
   stiahnutými z GitHubu (`nastroje/kanal_github_rozhodca.py stiahni <značka> <priečinok>`).
3. Na GitHube **nové vydanie so všetkými súbormi naraz**: „Draft a new release“ → značka `pouzivatel-stabilne` →
   do poľa na súbory pretiahni **všetky** súbory výstupného priečinka → počkaj, kým sa nahrajú → „Publish release“
   (nie „Save draft“ – koncept krabička nevidí, dostane 404). Súbory sa tak objavia všetky v tom istom okamihu.
   **Ďalšia verzia:** staré vydanie zmaž celé (ikona koša pri vydaní → „Delete this release“) a vytvor nové tým
   istým postupom (značka už existuje – vyber ju zo zoznamu). Krabička, ktorá sa pozrie práve medzi tým, dostane
   404 („vydanie zatiaľ nie je“) a skúsi to o deň – bez hlásenia chyby. Jednotlivé súbory v zverejnenom vydaní
   **nevymieňaj**: GitHub súbor s rovnakým menom neprijme, kým starý nezmažeš [F, dokumentácia GitHubu], a krabička
   by medzitým videla pomiešané vydanie (`ODMIETNUTÉ`, ďalší pokus až o deň).

Krabička nainštaluje len **novšiu** verziu (iná verzia a neskorší čas zostavenia), len keď podpis aj všetky BLAKE3
sedia. Stiahne ju mimo filmu a pod **prahom tepla** (H356: začiatok brzdenia strážcu – X96 u používateľa 78 °C;
po 24 h odkladov teplom aj nad ním pri vypnutom obraze, nikdy nad stropom 82 °C). **Na kľúč zapisuje len v okne**
(H356 – `aktualizacia/` je na 1., zavádzacom oddiele): **10 min po vypnutí obrazu**, **v noci 3–5 h**, alebo po
**3 dňoch čakania** kedykoľvek mimo filmu. Reštartuje sa **len keď sa nepozerá** (televízor v pohotovosti alebo
vypnutý obraz, alebo noc 3–5 h; vždy bez filmu a 10 min bez klávesu). Nová verzia sa **overuje na pozadí a krabička
sa dá hneď normálne používať** (H487): potvrdí ju posudok zdravia (asi 5 min behu), inak (H356: **4 pokusy**, pád, nezdravá) sa krabička sama vráti na poslednú potvrdenú
verziu alebo KLÍČ z karty a **túto verziu už nikdy nenainštaluje**. Jadro, popis hardvéru ani U-Boot sa touto
cestou nemenia.

**Pokus (H356):** ráta sa len **teplý reštart** – pád, strážny časovač, reštart skúšky bez potvrdenia – a zlý
posudok zdravia (ten verziu vráti hneď). Štart po **vypnutí prúdu** počas skúšky sa neráta (najviac 6-krát po sebe):
štartér to pozná podľa záznamníka pádov (pstore/ramoops – pamäť prežije teplý reštart, vypnutie prúdu nie). Doska
bez záznamníka: každý štart je pokus. **Reštart človekom** počas overenia (H487): keď Domov beží bez pádu aspoň 2 min,
verzia sa pred reštartom potvrdí; skôr sa taký reštart neráta ako pokus. Krabičky vlastníka so zberačom: bez zmeny (2 pokusy).

**Núdzová cesta (H356):** keď overenie certifikátu GitHubu zlyhá **3 dni po sebe** (zlé hodiny, staré koreňové
autority), krabička stiahne stav a súbory **bez overenia certifikátu**. Obsah chráni ďalej dvojitý podpis a BLAKE3,
staršiu verziu nepustí čas zostavenia. V denníku riadok `AKTUALIZACIA_NUDZA tls=…`. Každá ďalšia kontrola skúša
najprv bežné overenie.

Počty dní (odklad teplom, čakanie na okno, zlyhané overenie) sú v malom súbore `aktualizacia/kanal.txt` na kľúči –
prežijú vypnutie; nový štart = nový deň. Zmazanie súboru = od nuly.

**Sieť (kontrola 25. 12. 2026):** jedna kontrola s novou verziou je 2 + počet súborov balíka požiadaviek (balík
21. 12.: 18 požiadaviek, 31,5 MB) a každá ide cez dve spojenia HTTPS – `github.com` a úložisko súborov na inom
hostiteľovi. Súbory sa držia v pamäti a na kľúč idú až všetky overené; sťahovanie nevie pokračovať od miesta
prerušenia. Pri **chybe siete** (spojenie, čas vypršal, useknuté telo, odpoveď 5xx) sa ten istý súbor skúsi ešte
dvakrát – po 3 s a po 10 s; až potom kontrola skončí chybou a zopakuje sa o hodinu celá. Časový limit je len na
nečinnosť (30 s bez bajtu) a na spojenie (15 s) – pomalá linka sťahovať smie. Súbor **väčší**, ako hovorí podpísaný
stav, sa nesťahuje vôbec (rozhodne `Content-Length`) a vydanie sa odmietne. Verzie do kľúča 24. 12. vrátane opakovanie
nemajú (jeden výpadok = celá kontrola o hodinu znova).

## Skúšobný kanál (H356)

Riadok **`kanal_pouzivatel=skuska`** v `SKLENIK.TXT` (Zapisovač ho nepíše; predvolené `stabilny`) prepne krabičku na
vydanie **`pouzivatel-skuska`**. Všetko ostatné je rovnaké – tie isté verejné kľúče, ten istý podpísaný stav (riadok
`kanal=pouzivatel-stabilne` sa nemení), takže overenú verziu stačí zo skúšky **preniesť** do `pouzivatel-stabilne`
(nahrať tie isté súbory), nepodpisuje sa znova.

Príprava: `orchidea-zberac --kanal-vydanie <priečinok KLUCE> <priečinok klic-aarch64> <výstup> skuska` (štvrtý argument
`stabilny` alebo nič = stabilný kanál; mení sa len to, akú značku nástroj vypíše).

### Postup skúšky na 02 (pred vydaním rodine)

Na 02 (obraz u používateľa) pridaj do `SKLENIK.TXT` riadok `kanal_pouzivatel=skuska`. Denník: riadky
`aktualizácie (H350)`, `aktualizácia (R264)`, `aktualizácia (H356)`. Po každom kroku na GitHube počkaj na kontrolu
(10 min po štarte, potom raz za 24 h; rýchlejšie = reštart 02). Zápis príde až v okne – **vypni televízor a počkaj
10 min**.

1. **Dobrá verzia:** vydaj novšiu verziu do `pouzivatel-skuska`. Čakaj: `verzia … pripravená`, po vypnutí obrazu
   reštart, `na skúške (pokus 1 …)`, asi po 5 min potvrdenie (H487). Na kľúči `aktualizacia/stav.txt`: `dobra=<verzia>`.
2. **Zlý podpis:** v `stav-pouzivatel.txt` vo vydaní zmeň jeden znak (napr. čas) a nahraj ho bez nového podpisu.
   Čakaj: `ODMIETNUTÉ – podpis stavu kanála ✗`; súbory sa nesťahujú, na kľúči sa nič nezmení.
3. **Zlý BLAKE3:** nahraj správny stav aj podpis, ale jeden súbor `klic-aarch64--…` iný. Čakaj `ODMIETNUTÉ – …`;
   nič sa nezapíše. Text závisí od veľkosti súboru: **rovnako veľký** s iným obsahom → `odtlačok BLAKE3 nesedí`;
   **menší** → `veľkosť … B, stav hovorí … B`; **väčší** → od opravy 25. 12. `veľkosť nesedí so stavom kanála`
   (verzie do kľúča 24. 12. vrátane píšu pri väčšom súbore `telo je väčšie, ako je dovolené – znova o 1 h` – tiež sa
   nič nenainštaluje, len to skúšajú každú hodinu namiesto raz za deň). Súbor z inej verzie má takmer vždy inú
   veľkosť.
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

## Čo presne dáva GitHub (zmerané 25. 12. 2026)

[F] = zmerané (`curl` cez sprostredkovateľa vývojového prostredia, verejné vydanie `aktualizacia-klic`; denníky CI
24. 12.), [H] = hypotéza.

- [F] `https://github.com/tarzanislav/orchidea/releases/download/<značka>/<súbor>` odpovie **302** bez tela. Hlavička
  (cez sprostredkovateľa, ktorý pridáva vlastné polia): 23 riadkov, spolu 6 452 B; najdlhší riadok
  `Content-Security-Policy` **4 204 B**, `Location` 956 B, tri `Set-Cookie`. **Priamo, vlastným klientom v CI
  25. 12. (úloha Internet): 16 polí, 5 767 B, najdlhší riadok 4 203 B, `Location` 947 B.** Klient pred 25. 12. mal
  limit riadku 8 kB (rezerva 2×), od 25. 12. 32 kB; skúška v CI (`siet/tests/github_vydanie.rs`) dĺžku stráži
  a ohlási sa pri 16 kB.
- [F] `Location` vedie na **iného hostiteľa** s podpísanými parametrami a krátkou platnosťou – videné obe podoby:
  `release-assets.githubusercontent.com/github-production-release-asset/<repozitár>/<súbor>?sp=r&sv=…&se=…&sig=…&jwt=…`
  (odpoveď na GET) a `objects.githubusercontent.com/github-production-release-asset-2e65be/…?X-Amz-Algorithm=…&X-Amz-Expires=1800&X-Amz-Signature=…`
  (odpoveď na HEAD). Klient adresu posiela úložisku bajt po bajte, pole `Host` = meno úložiska, cookies GitHubu
  úložisku neposiela (nikdy žiadne neposiela).
- [F] Úložisko odpovie **200** s `Content-Length`, `Content-Type: application/octet-stream`, `Accept-Ranges: bytes`
  (`Server: Windows-Azure-Blob`, `Via: 1.1 varnish`). 15 MB súbor prišiel celý, SHA-256 sedí s údajom API.
- [F] Chýbajúci súbor aj chýbajúce vydanie: **404**, telo `Not Found` (9 B) → krabička: „vydanie zatiaľ nie je“.
  Vydania `pouzivatel-stabilne` ani `pouzivatel-skuska` 25. 12. 2026 na GitHube nie sú (API aj adresa súboru 404).
- [F] Vlastné HTTPS (autority Mozilla) s `github.com` aj s úložiskom funguje: CI 24. 12. – `https://github.com/robots.txt`
  200 a zberač stiahol `aktualizacia-klic-aarch64.tar.gz` cez presmerovanie za 1,8 s (tá istá funkcia
  `http::stiahni_s` s tým istým nastavením, aké má klient kanála: spojenie 15 s, nečinnosť 30 s, 3 presmerovania).
  CI 25. 12. (`github_subor_vydania_cez_presmerovanie`): 302 → `release-assets.githubusercontent.com` → 200,
  15 081 387 B za 0,2 s; chýbajúci súbor aj chýbajúca značka 404.
- [F] Predbežné vydanie („pre-release“) sa sťahuje rovnako (`aktualizacia-klic` je predbežné). Koncept („draft“) nie.
- [F, dokumentácia GitHubu] GitHub pri nahrávaní premenuje súbory so zvláštnymi znakmi; súbor s menom, ktoré vo
  vydaní už je, neprijme, kým starý nezmažeš. [H] Mená súborov vydania kanála (`klic-aarch64--usr--bin--…` – len
  písmená, číslice, bodka, pomlčka, podčiarkovník) ostanú bez zmeny; nástroj to nevie overiť – po zverejnení to
  ukáže zoznam súborov vydania a `kanal_github_rozhodca.py stiahni`.
- [H] Prázdny súbor (0 B) GitHub do vydania nemusí prijať – nástroj naň upozorní; balík 21. 12. žiadny nemá.

## Vydanie jednym dvojklikom – `VYDAT-AKTUALIZACIU.bat` (od 25. 12. 2026, žiadosť vlastníka 18:52)

Relácie Claude nesmú vytvárať vydania na GitHube (REST 403), preto nahráva počítač vlastníka cez oficiálny
**GitHub CLI** (`gh`), prihlásený jeho účtom. Skript `nastroje/windows/VYDAT-AKTUALIZACIU.bat` patrí do priečinka
`RPI\VYDANIE` (tajné kľúče hľadá len v `RPI\KLUCE\kanal-tajne-kluce.dpapi`).

**Jednorazová príprava (raz na PC, asi 5 minút):**

1. Štart → napíš `cmd` → Enter. Do čierneho okna napíš `winget install --id GitHub.cli -e` a Enter; počkaj na
   „Successfully installed“.
2. Okno zatvor a otvor nové (`cmd`). Napíš `gh auth login` a Enter. Na otázky odpovedaj šípkami a Enterom:
   **GitHub.com** → **HTTPS** → „Authenticate Git with your GitHub credentials?“ **Yes** → **Login with a web browser**.
   Program ukáže 8-miestny kód a otvorí prehliadač – kód tam vlož a potvrď („Authorize“).
3. Kontrola: `gh auth status` vypíše „Logged in to github.com account …“.

**Každé vydanie:**

1. Vlákno A zapíše do `RPI\VYDANIE\VYDANIE.TXT` riadok `commit=<hash>` (alebo `beh_karta=` a `beh_zostavenie=`).
2. Vlastník **dvakrát klikne** na `VYDAT-AKTUALIZACIU.bat` (skúšobný kanál `pouzivatel-skuska`). Pre stabilný kanál:
   v príkazovom riadku `VYDAT-AKTUALIZACIU.bat stabilny` – skript sa opýta A/N.
3. Skript sám: nájde behy CI pre commit (karta – len úspešný; zostavenie – zberač), stiahne `aktualizacia-klic-aarch64`
   a `aktualizacia-zberac-windows` (`gh run download`) do nového priečinka `vydanie-DÁTUM-ČAS`, podpíše stiahnutým
   zberačom (`--kanal-vydanie … skuska|stabilny`), overí ako krabička (`--kanal-over`), staré vydanie so značkou zmaže
   (`gh release delete … --cleanup-tag`), vytvorí nové (`gh release create`, pri skúške predbežné) a porovná mená
   a veľkosti súborov na GitHube s diskom. Na konci **HOTOVO** + odkaz, inak **CHYBA** (pred nahratím = na GitHub
   sa nič nedostalo). Na disku nič nemaže; výpis v `zaznam.txt`.
4. Vlastník napíše vláknu A „vydané“.

## Vydanie s pomocou vlákna E – vlastník len podpíše (od 25. 12. 2026)

Kratšia cesta k tomu istému výsledku ako ručný postup nižšie. Tajný kľúč ostáva len na PC vlastníka; na GitHub ide
len podpísaný stav a súbory balíka, a to **až po súhlase vlastníka**.

**Vlákno E pripraví** (keď vlákno A určí verziu, ktorá beží bez chýb na krabičkách vlastníka):

1. stiahne balík `klic-aarch64` z verejného vydania tejto verzie, overí ho (`orchidea-zberac --balik …`, porovnanie
   s `popis.txt`) a cez prepojenie s PC vlastníka ho uloží do nového priečinka
   `ZBER_MERANI\_vydanie\<RRRR-MM-DD verzia kanál>\klic-aarch64`;
2. vedľa neho `VYDANIE.TXT` (riadky `kanal=skuska` alebo `kanal=stabilny`, `verzia=…`) a skript
   `PODPISAT-VYDANIE.bat` (z repozitára `nastroje/windows/`);
3. vlastníkovi (cez vlákno A) pošle meno priečinka a „čo je nové“.

**Vlastník – jeden krok:** v Prieskumníkovi otvorí ten priečinok a **dvakrát klikne** na `PODPISAT-VYDANIE.bat`. Skript nájde
priečinok `KLUCE` vedľa priečinka meraní a `orchidea-zberac.exe` v priečinku meraní, podpíše (`--kanal-vydanie … <kanál>`), hotový priečinok `podpisane`
skontroluje ako krabička (`--kanal-over`) a ukáže **HOTOVO** alebo **CHYBA**. Potom vlastník napíše „podpísané,
nahraj“. Skript nič nemaže ani neprepisuje (ak `podpisane` už je, skončí); výpis zapíše do `podpis-vystup.txt`.

**Vlákno E po súhlase:** súbory z `podpisane` prenesie z PC, nahrá ich do vydania `pouzivatel-skuska`
(predbežné vydanie) alebo `pouzivatel-stabilne` (`gh release create|upload`), overí zvonku
(`kanal_github_rozhodca.py stiahni …` a `orchidea-zberac --kanal-over …`) a výsledok pošle do #20. Prenos overenej
verzie zo skúšky do `pouzivatel-stabilne` = nahrať tie isté súbory, nový podpis netreba (časť „Skúšobný kanál“
vyššie) – vlákno E to urobí tiež až po súhlase vlastníka.

## Prvá skúška naostro – postup pre vlastníka (Windows)

Krabička 02 (X96) s obrazom u používateľa si sama stiahne novú verziu zo skúšobného vydania. Poradie je dôležité:
**najprv celé vydanie na GitHube, až potom zapnúť krabičku.**

**A – vydanie (počítač, asi 10 minút)**

1. **Balík novej verzie.** Na stránke behu zostavenia (odkaz dá vlákno A) celkom dole v časti „Artifacts“ klikni na
   `aktualizacia-klic-aarch64`. Stiahnutý súbor `aktualizacia-klic-aarch64.zip` rozbaľ (pravé tlačidlo →
   „Extrahovať všetko“). Vnútri je priečinok **`klic-aarch64`** (v ňom `popis.txt`, `init`, `usr`).
2. **Príkazový riadok.** V Prieskumníkovi otvor priečinok, kde je `orchidea-zberac.exe` (priečinok meraní), klikni
   do riadku s cestou, napíš `cmd` a stlač Enter.
3. **Kontrola programu.** Napíš `start /wait "" orchidea-zberac.exe --kanal-vydanie` a Enter. Má sa vypísať riadok
   `použitie: orchidea-zberac --kanal-vydanie <priečinok KLUCE> <priečinok balíka> <výstup> [stabilny|skuska]`.
   Ak sa nevypíše (alebo v ňom chýba `[stabilny|skuska]`), program je starý – napíš to vláknu A a nepokračuj.
4. **Podpis.** Jeden riadok (cesty uprav podľa seba; úvodzovky nechaj):
   `start /wait "" orchidea-zberac.exe --kanal-vydanie "<priečinok KLUCE>" "%USERPROFILE%\Downloads\aktualizacia-klic-aarch64\klic-aarch64" "%USERPROFILE%\Downloads\kanal-skuska" skuska`
   Na konci má byť: `vydanie kanála pouzivatel-skuska pripravené v …: verzia … (16 súborov + stav-pouzivatel.txt +
   stav-pouzivatel.podpis) – nahraj ho do vydania so značkou pouzivatel-skuska`. V priečinku `kanal-skuska` je potom
   toľko súborov, koľko hovorí riadok, a dva navyše (stav a podpis) – pri balíku s 16 súbormi spolu 18.
   Chyba `… iný tajný kľúč?` = kľúče nepatria k programu; nič sa nepodpísalo.
5. **Vydanie na GitHube.** Otvor <https://github.com/tarzanislav/orchidea/releases/new> (to isté: Releases →
   „Draft a new release“):
   - „Choose a tag“ → napíš `pouzivatel-skuska` → klikni „Create new tag“ (pod tým, čo si napísal);
   - „Release title“ → `Kanál používateľa – skúška`;
   - do rámčeka na súbory („Attach binaries…“) pretiahni **všetky** súbory z priečinka `kanal-skuska` a počkaj,
     kým pri každom zmizne pruh nahrávania;
   - zaškrtni políčko predbežného vydania („Set as a pre-release“, v návode GitHubu „This is a pre-release“) –
     vydanie sa tak neukáže ako „Latest“ na úvodnej stránke repozitára;
   - klikni **„Publish release“** (nie „Save draft“).
6. **Kontrola.** Na stránke vydania sú pod „Assets“ všetky súbory s rovnakými menami ako v priečinku (a dva odkazy
   „Source code“, ktoré pridáva GitHub sám). Napíš vláknu A „vydané“ – overí vydanie zvonku
   (`kanal_github_rozhodca.py stiahni pouzivatel-skuska …` a `orchidea-zberac --kanal-over …`).

**B – krabička 02 (asi 50 minút, z toho väčšinu len čakáš)**

1. Raz: USB kľúč krabičky 02 do počítača, v `SKLENIK.TXT` pridaj na koniec nový riadok `kanal_pouzivatel=skuska`,
   ulož, kľúč bezpečne odober a vráť do krabičky. (Kľúč musí byť obraz u používateľa – riadok `rezim=pouzivatel`.)
2. Zapni krabičku a počkaj na Domov (asi minútu). **Ak už beží, reštartuj ju** (tlačidlo napájania → Reštartovať):
   na GitHub sa pozrie 10 minút po štarte, inak až o deň od posledného pohľadu.
3. Na ovládači krabičky stlač tlačidlo napájania – na obrazovke je ponuka s označeným **Vypnúť** – potvrď OK.
   Obraz zhasne (pohotovosť). Ovládača sa už nedotýkaj.
4. **Čakaj asi 25 minút.** Krabička sa na GitHub pozrie 10 minút po zapnutí; na kľúč zapisuje až keď je obraz
   zhasnutý aspoň 10 minút, takže verziu stiahne pri druhom pohľade (asi 20 minút po zapnutí), zapíše ju a **sama
   sa reštartuje** – znova sa objaví Domov.
5. Na Domove: Systém → **Stav krabičky**. „Verzia systému“ je nová a „Posledná aktualizácia“ má „overuje sa sama na
   pozadí“. **Krabičku hneď normálne používaj** – film, vypnutie aj reštart sú v poriadku (H487).
6. Asi po 5 minútach (alebo po reštarte) Stav krabičky: „Posledná aktualizácia: … (potvrdená)“ = **hotovo**. Ak je tam znova stará verzia, krabička sa vrátila (nová verzia skúškou neprešla).

**Keď sa do 45 minút od zapnutia sama nereštartuje:** krabičku uspi (bod 3) alebo vypni, kľúč daj do počítača a vláknu A pošli tri
súbory – z 1. oddielu `aktualizacia\stav.txt` a `aktualizacia\kanal.txt` (ak sú), z 2. oddielu
`ORCHIDEA\CIERNA_SKRINKA\SKRINKA.TXT`. Dôležité sú v ňom riadky `aktualizácie (H350): …`:

| riadok | čo znamená |
|---|---|
| `vydanie pouzivatel-skuska zatiaľ nie je (404)` | vydanie nie je zverejnené (koncept), alebo má inú značku |
| `verzia … čaká na okno zápisu na kľúč` | verzia je, obraz ešte nebol zhasnutý 10 minút |
| `verzia … pripravená – reštart, keď sa nepozerá` | stiahnuté, overené a na kľúči; čaká na 10 minút bez ovládača |
| `nič nové – verzia … nie je novšia ako …` | vydaná verzia nie je novšia ako tá v krabičke |
| `ODMIETNUTÉ – podpis stavu kanála ✗` | stav alebo niektorý z dvoch podpisov nesedí (iný kľúč, zmenený súbor) |
| `ODMIETNUTÉ – verzia … je staršia ako už prijatá` | krabička už videla novšie podpísané vydanie (H500) |
| `kanál je VYPNUTÝ – tento program ešte nemá verejné kľúče` | zostava bez verejných kľúčov (H500) |
| `ODMIETNUTÉ – … BLAKE3 nesedí` / `veľkosť …` / `vo vydaní chýba (404)` | súbor vo vydaní je iný alebo chýba |
| `… – znova o 1 h` | chyba siete alebo kľúča (bez internetu, zlý čas, plný kľúč) |

Po `ODMIETNUTÉ` a „nič nové“ sa krabička pozrie znova až o 24 hodín – po oprave vydania ju reštartuj (ďalší pohľad
je 10 minút po štarte).

## Skúšky celej cesty na skutočnom kóde (25. 12. 2026)

- **`cargo test -p sklenik-klic kanal_cela_cesta`** – skutočný klient (`kolo`, `ziskaj_z_adresy` = tá istá funkcia
  ako zdroj `GitHub`, posudok a podpis, zápis cestou R264 do dočasného priečinka, štartér) proti miestnemu serveru
  v skúške, ktorý sa správa ako GitHub: 302 na iného hostiteľa s podpísanou adresou (úložisko inú adresu odmietne
  403), riadok CSP 4,2 kB, `Content-Length`, kúsky, pomalá linka, useknuté telo, slučka presmerovaní; dobrá verzia,
  zlý a chýbajúci podpis, cudzí kľúč, zlý BLAKE3, väčší, menší a chýbajúci súbor, staršia verzia, film uprostred,
  okno zápisu, verzia, ktorá tu zlyhala. Skúšobný pár kľúčov vzniká až za behu.
- **`cargo test -p sklenik-zberac kanal_vydanie`** – nástroj `--kanal-vydanie` a `--kanal-over` (mená súborov
  vydania, posudok krabičky nad výstupom, kolízia mien, cudzí kľúč).
- **`cargo test -p orchidea-siet -- --ignored`** (CI, úloha Internet) – `siet/tests/github_vydanie.rs`:
  `github_subor_vydania_cez_presmerovanie` (skutočný GitHub s nastavením klienta kanála: presmerovanie na úložisko,
  celý súbor, 404, stráž dĺžky hlavičky) a `github_nudzova_cesta_bez_overenia_certifikatu` (to isté núdzovým
  overením H356 – bez autorít a s hodinami v roku 1970).
- **Ručne proti skutočnému GitHubu** (priamy internet): `cargo test -p sklenik-klic -- --ignored --nocapture
  kanal_skutocny_github` (zdroj krabičky vrátane núdzovej cesty) a `ORCHIDEA_KANAL_ADRESA=https://github.com/tarzanislav/orchidea/releases/download/pouzivatel-skuska
  ORCHIDEA_KANAL_ARCH=aarch64 cargo test -p sklenik-klic -- --ignored --nocapture kanal_proti_serveru` (celé kolo
  klienta nanečisto – stiahne a overí, na počítači s iným procesorom nezapisuje).
- **Nácvik bez tajného kľúča vlastníka** (nezávislý rozhodca `nastroje/kanal_github_rozhodca.py`):
  1. kľúče sú **verejné skúšobné** (`docs/dvojpodpis.md`) – nič netreba vytvárať;
  2. `ORCHIDEA_KANAL_BALIK=<priečinok balíka> ORCHIDEA_KANAL_VYSTUP=<von> cargo test -p sklenik-zberac -- --ignored
     --nocapture kanal_nacvik_vydania` (ten istý kód ako `--kanal-vydanie`) – vypíše `ORCHIDEA_KANAL_KLUC=…`;
  3. `python3 nastroje/kanal_github_rozhodca.py server <von>` – vypíše `ORCHIDEA_KANAL_ADRESA=…`;
  4. `ORCHIDEA_KANAL_ADRESA=… ORCHIDEA_KANAL_KLUC=<P-384>,<SLH-DSA> cargo test -p sklenik-klic -- --ignored --nocapture
     kanal_proti_serveru`.
- **Zverejnené vydanie zvonku:** `python3 nastroje/kanal_github_rozhodca.py stiahni pouzivatel-skuska <priečinok>`
  (nezávislý klient) a `orchidea-zberac --kanal-over <priečinok>` (podpis kľúčmi v programe, veľkosti, BLAKE3).
- **Kde ide HTTPS len cez sprostredkovateľa** (vývojové prostredie): `python3 nastroje/kanal_github_rozhodca.py
  tunel --koren <autorita.pem> <autorita.der>` vypíše `ORCHIDEA_KANAL_KOREN=…` a `ORCHIDEA_KANAL_PREKLAD=…`; s nimi
  ide `kanal_proti_serveru` proti skutočnému GitHubu skutočným klientom (TLS končí u sprostredkovateľa, odpovede
  HTTP sú GitHubu).

**Zmerané 25. 12. 2026, ešte s predošlým podpisom** [F]: nástroj (kód `--kanal-vydanie`) podpísal skúšobným kľúčom skutočný balík z 21. 12.
(16 súborov, 31,5 MB) a podpis overil aj nezávislý `openssl dgst -verify`; skutočný klient ho z rozhodcu stiahol
(s `Content-Length` za 0,5 s; po kúskoch pri 3 MB/s za 11 s), zapísal bajt po bajte zhodne a štartér ho vzal na
skúšku; zmenený znak stavu, chýbajúci podpis, bajt v poslednom súbore, súbor o bajt väčší aj menší, chýbajúci súbor,
tá istá verzia a rovnaký či neskorší čas zostavenia skončili odmietnutím alebo „nič nové“ bez zápisu. Funkcia klienta
`ziskaj_z_adresy` stiahla cez sprostredkovateľa zo skutočného GitHubu 15 081 387 B (302 → `release-assets…` → 200)
so SHA-256 zhodným s údajom API a značky `pouzivatel-skuska` aj `pouzivatel-stabilne` dali „vydanie zatiaľ nie je“.

## Nastavenia na diaľku (H360)

Stav kanála môže niesť aj **podpísané nastavenia** (`nastav <kľúč>=<hodnota>`, `nastavenia_cas=<s>`) – frekvencia
hlásení, limity kritických správ, podrobné meranie, téma relé. Krabička ich prijme len z overeného podpisu, z bieleho
zoznamu a v medziach a len novšie ako uložené – **aj keď stav nenesie novú verziu** (stav len s nastaveniami nemá
riadok `druh=` → „nič nové“, nič sa nesťahuje). Staršie KLÍČE (H350) tieto riadky preskočia.

- `orchidea-zberac --kanal-nastavenia <priečinok KLUCE> <súbor nastavení> <výstup> [stabilny|skuska]` – balík zo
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
