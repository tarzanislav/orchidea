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
sedia. Stiahne ju mimo filmu a tepla, reštartuje sa **len keď sa nepozerá** (televízor v pohotovosti alebo vypnutý
obraz, alebo noc 3–5 h; vždy bez filmu a 10 min bez klávesu). Nová verzia je na skúške: potvrdí ju posudok zdravia
a 15 min behu, inak (2 pokusy, pád, nezdravá) sa krabička sama vráti na poslednú potvrdenú verziu alebo KLÍČ
z karty a **túto verziu už nikdy nenainštaluje**. Jadro, popis hardvéru ani U-Boot sa touto cestou nemenia.

## Ako vrátiť

- **Zastaviť kanál:** zmaž `stav-pouzivatel.txt` (alebo celé vydanie) – krabičky ďalej nerobia nič.
- **Zlá verzia:** krabička sa vráti sama (skúška R264). Staršiu verziu **nemožno vydať znova** (krabička berie len
  novší čas zostavenia) – oprava = nové zostavenie (napr. revert v `main`) a nové vydanie podľa bodov 1–3.
- **Na krabičke ručne:** zmazanie priečinka `aktualizacia` na spúšťacom USB kľúči = beží KLÍČ zapísaný Zapisovačom.
- **Vypnúť na jednej krabičke:** riadok `aktualizacie_pouzivatel=nie` v `SKLENIK.TXT` (Zapisovač ho nemení).
