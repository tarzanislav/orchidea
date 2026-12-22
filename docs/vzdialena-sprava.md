# Vzdialená správa krabičiek mimo LAN (H363)

Krabička s obrazom **u používateľa** (`rezim=pouzivatel`, H340 – mimo LAN vlastníka, bez zberača) si raz za 24 h
sťahuje podpísaný stav kanála H350 (`stav-pouzivatel.txt` + `stav-pouzivatel.podpis`, vydanie GitHubu
`pouzivatel-stabilne` alebo `pouzivatel-skuska`). Okrem balíka (H350) a nastavení hlásení (H360) môže stav niesť
**príkazy vzdialenej správy** – vlastník tak vie jednej krabičke (alebo všetkým) zmeniť nastavenia, vrátiť ich na
predvolené, reštartovať Domov či krabičku alebo si vyžiadať hlásenie hneď.

Kód: `sklenik/korene/src/sprava.rs` (formát, biely zoznam, rozhodnutie, vybavené príkazy),
`sklenik/klic/src/vzdialena_sprava.rs` (krabička), `sklenik/zberac/src/main.rs` (`--kanal-prikaz`).

## Riadok príkazu

```text
pre <pseudonym|*> prikaz <meno> [kľúč=hodnota …] id=<číslo> plati_do=<sekundy od 1970>
```

- **Pseudonym** – 16 šestnástkových znakov z čiernej skrinky (H357), ten istý, ktorý vlastník vidí v hláseniach H360
  (`ZBER_MERANI\_externe\RRRR-MM\<pseudonym>\…`, riadok `pseudonym=` v súhrne). `*` = všetky krabičky kanála.
  Príkaz pre inú krabičku sa ticho preskočí.
- **`id`** – jednorazové číslo; nástroj dáva rastúce (aspoň čas vydania v sekundách).
- **`plati_do`** – po tomto čase sa príkaz nevykoná (výsledok `vyprsal`); najviac 31 dní dopredu (inak
  `odmietnuty_platnost`). Nástroj dáva 7 dní (`plati_dni=1…31`).

Staršie KLÍČE (H350, H360) riadky príkazov preskočia – obraz pre kamaráta (23. 12.) ich ignoruje, nič sa nepokazí.

## Príkazy (biely zoznam – nič iné)

| Príkaz | Čo urobí | Kedy |
|---|---|---|
| `nastav k=v …` | zmení jednotlivé kľúče (ostatné ostávajú) | hneď |
| `nahraj_nastavenia k=v …` | **úplná** sada prekryvu – kľúč, ktorý chýba, má hodnotu zo SKLENIK.TXT, inak predvolenú; kľúče Domova sa len zapíšu | hneď |
| `reset_nastaveni` | zmaže prekryv a vráti voľby Domova a TV na predvolené (potom reštart Domova) | hneď |
| `restart_domova` | reštart Domova (obraz Domova z pamäte, nie pád) | **len mimo filmu** – inak počká |
| `restart_krabicky` | riadený reštart krabičky (H196, najviac 3 za hodinu) | **len mimo filmu, v okne nečinnosti** (10 min bez klávesu a obraz vypnutý alebo noc 3–5 h – ako reštart do novej verzie) – inak počká |
| `odosli_hlasenie_teraz` | súhrn H360 hneď (bez intervalu) | len so súhlasom `hlasenia_von`; počas filmu počká |

Čakajúci príkaz krabička skúša každú minútu až do `plati_do`. Každý príkaz sa vykoná **raz**.

### Kľúče (biely zoznam a medze)

| Kľúč | Hodnoty | Kam sa zapíše | Platí |
|---|---|---|---|
| `setric_po_min` | 1, 3, 5, 10, 15, 30, 60 | voľby Domova (DOMOV/nastavenia) – používateľ ich môže na TV zmeniť | po reštarte Domova (automaticky, mimo filmu) |
| `s3_po_starte` | ano / nie | voľby Domova | po reštarte Domova (automaticky) |
| `zhasni_min` | 0–1440 (0 = nikdy) | prekryv SKLENIK.TXT `zhasni=` | po `restart_krabicky` |
| `vypni_min` | 0–1440 (0 = nikdy) | prekryv SKLENIK.TXT `vypni=` | po `restart_krabicky` |
| `obnova_filmu` | podla_filmu / 60 / 50 | prekryv SKLENIK.TXT (H351) | ďalší film |
| `zvuk_bez_restartu` | ano / nie | prekryv novinky H349 | ďalší film |
| `siet_rychlost` | auto / 100 / 1000 | prekryv SKLENIK.TXT (H347) | po `restart_krabicky` |
| `hlasenia_*`, `meranie_podrobne_dni` | ako H360 (`docs/hlasenia-pouzivatel.md`) | prekryv – **prednosť** pred spoločnými nastaveniami kanála H360 | hneď |

**Prekryv** je súbor `ORCHIDEA/HLASENIA/SPRAVA.TXT` na 2. oddiele kľúča (kópia `/run/sklenik/sprava-nastavenia.txt`
pre Domov a prehrávač). **SKLENIK.TXT sa nikdy nemení** (Wi-Fi, meno, súhlas – údaje používateľa). Prekryv platí len
v režime používateľa. Zmazanie súboru na kľúči = predvolené.

### `reset_nastaveni` nikdy nezmaže

- **IPTV** (zoznam staníc a pamäť IPTV), **párovanie S3** (slot `verejne-parovanie`, tokeny), **obec** (slot
  `pocasie` – poloha počasia), **súhlas s hláseniami** (`hlasenia_von` na TV aj v SKLENIK.TXT);
- ani nastavenia hlásení H360 (`NASTAVENIA.TXT` – spoločné pre kanál) a SKLENIK.TXT.

Reset prepíše len slot `nastavenia` Domova (jazyk a kalendár mien potom platia zo SKLENIK.TXT od Zapisovača; rozlíšenie
Full HD; šetrič predvolený pre používateľa) a zmaže prekryv. Skúška `h363_reset_nezmaze_chranene`.

## Výsledok

- Denník a čierna skrinka: `SPRAVA_PRIKAZ id=<id> prikaz=<meno> vysledok=<slovo> (H363)`; odložený príkaz raz
  `… počká – beží film …`.
- Najbližší súhrn H360 (sekcia `[prikazy]`): `prikaz id=<id> meno=<meno> vysledok=<slovo>` – všetky vybavené od
  posledného súhrnu. S `odosli_hlasenie_teraz` príde súhrn do pár minút po vykonaní.
- Slová výsledku: `ok`, `vyprsal`, `odmietnuty_platnost`, `chyba_prekryv_<druh>`, `chyba_domov_<druh>`,
  `chyba_zapisu` (reštart krabičky sa nevykonal, lebo sa nedal zapísať výsledok).
- Vybavené príkazy sú v `ORCHIDEA/HLASENIA/PRIKAZY.TXT` (riadky `id= plati_do= cas= prikaz= vysledok=` a `hranica=`).

## Postup vlastníka (PC, vlákno A)

1. Pseudonym krabičky nájdeš v `ZBER_MERANI\_externe\RRRR-MM\<pseudonym>\` alebo v súhrne (`pseudonym=`).
2. Vo výstupnom priečinku maj posledný `stav-pouzivatel.txt` (z `--kanal-vydanie` / `--kanal-nastavenia` /
   predošlého `--kanal-prikaz`) – balík, nastavenia aj ostatné platné príkazy ostanú.
3. Príklady (príkazový riadok, `<tajný>` = `…\KLUCE\kanal-pouzivatel-tajny.txt`):
   ```text
   orchidea-zberac --kanal-prikaz <tajný> 0123456789abcdef nastav zhasni_min=10 vypni_min=60 <výstup>
   orchidea-zberac --kanal-prikaz <tajný> 0123456789abcdef restart_krabicky <výstup>
   orchidea-zberac --kanal-prikaz <tajný> 0123456789abcdef reset_nastaveni plati_dni=3 <výstup>
   orchidea-zberac --kanal-prikaz <tajný> * odosli_hlasenie_teraz <výstup> skuska
   orchidea-zberac --kanal-prikaz <tajný> 0123456789abcdef nahraj_nastavenia @nastavenia.txt <výstup>
   ```
   Súbor pre `@` má riadky `kľúč=hodnota` (komentáre `#`). Nástroj overí biely zoznam, medze a podpis.
4. Nahraj `stav-pouzivatel.txt` a `stav-pouzivatel.podpis` do vydania so značkou `pouzivatel-stabilne` (alebo
   `pouzivatel-skuska` – krabička 02). Krabička príkaz vykoná pri najbližšej kontrole kanála (do 24 h).
5. Vypršané príkazy nástroj pri ďalšom príkaze zo stavu vyhodí; `--kanal-vydanie` platné príkazy prenesie.

## Bezpečnosť

- **Žiadny nový otvorený port ani spojenie** – krabička nič nepočúva; príkazy prídu len v stave kanála, ktorý si
  aj tak sťahuje (GET, overený TLS). Výsledky idú cestou hlásení H360 (len so súhlasom).
- **Len podpis vlastníka:** ECDSA P-256 so SHA-256 nad `"ORCHIDEA kanal pouzivatel v1\n" ‖ stav` – ten istý
  kľúč ako kanál H350 (súkromný len na PC vlastníka). Zlý, chýbajúci alebo cudzí podpis = **žiadny** príkaz;
  zmena jediného znaku (napr. pseudonymu) podpis pokazí. Stav iného kanála (`kanal=`) neplatí.
- **Prehratie starého príkazu je odmietnuté:** id sa po vykonaní zapíše na 2. oddiel; prečistené záznamy zdvihnú
  `hranica=` – každé id pod ňou je vybavené aj po zmazaní záznamu a aj so zlými hodinami. Navyše `plati_do`
  (najviac 31 dní) a bez platných hodín (SNTP) sa nič nevykoná.
- **Pseudonym inej krabičky → nič.** Krabička bez platného pseudonymu prijme len `*`.
- **Biely zoznam príkazov a kľúčov s medzami** – žiadne skripty, súbory, cesty ani SKLENIK.TXT; chránené údaje nie
  sú v zozname kľúčov vôbec (skúška `h363_biely_zoznam`).
- **Reštart nikdy počas filmu**; reštart krabičky len v okne nečinnosti a len keď je výsledok zapísaný (inak by sa
  po štarte opakoval). Strop riadených reštartov H198 (3 za hodinu) platí aj tu.
- Prekryv sa pri čítaní znova overí (biely zoznam a medze) – pokazený súbor na kľúči nič nepovolí.

## Hypotézy [H] a otvorené

- [H] Domov, ktorý práve ukladá voľbu na TV v tej istej chvíli, môže zmenu kľúča Domova prepísať (Domov sa reštartuje
  hneď mimo filmu, okno je krátke). Prekryv to netýka.
- `zhasni_min`, `vypni_min`, `siet_rychlost` platia až po reštarte krabičky – vlastník pošle aj `restart_krabicky`.
- Skúška na 02 (`kanal_pouzivatel=skuska`) po Vianociach: `nastav zhasni_min=…` + `restart_krabicky`, potom
  `reset_nastaveni`; v denníku `SPRAVA_PRIKAZ … vysledok=ok` a v súhrne `[prikazy]`.
