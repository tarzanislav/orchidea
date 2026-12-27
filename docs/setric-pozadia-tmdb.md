# Pozadia šetriča Filmy z TMDB (H484)

Vlastník 27. 12. 2026: *„postupne zozbiera obrázky pre šetrič, nech začne najnovšími a nech to zosynchronizuje do
jedného adresára u mňa v PC, ktorý sa bude distribuovať do krabičiek alebo do súkromného img“*, *„nech je program
šetrný k TMDB, nech nás nebloknú“*, *„krabička sama nesťahuje obrázky do šetričov … ja pribalím všetko“* (17:50).

## Tok údajov

```text
krabička (H460) ──uložená knižnica S3──▶ zberač: MERANIA\_kniznica-s3\  (zberač na server Kinovne NIKDY nechodí)
krabičky (H252) ──označenia S3 (TMDB id)─▶ zberač: MERANIA\_krajiny\OZNACENIA-S3.TXT

server zberača (RPi č. 7) ──TMDB, 1 požiadavka / 4 s──▶ MERANIA\_setric-pozadia\
        tmdb-<f|s>-<TMDB id>-<súbor TMDB>.jpg   (bez prekódovania)
        ZOZNAM.TXT   (súbor|druh|tmdb|id položky S3|rok|názov|pôvodný názov|dátum|SHA-256|cesta TMDB|bajtov|knižnica)
        POKUSY.TXT   (dátum|zdroj|druh|id položky S3|tmdb|výsledok – bez názvov, len pribúda)
                │ synchronizácia: len server → PC (PC priečinok nikdy nenahráva)
                ▼
PC vlastníka: rovnaký priečinok MERANIA\_setric-pozadia\
                │ Zapisovač – „Pre používateľa“ → „Pribaliť údaje z PC“
                ▼
kľúč (súkromný obraz): 2. oddiel ORCHIDEA/PAMAT/POZADIA-TMDB/  ──▶ šetrič Filmy (H483)
krabička v domácej sieti: ten istý priečinok dopĺňa zo zberača (index bez názvov, 1 obrázok / 20 s)
```

- **Sťahuje len server zberača** (`sklenik/zberac/src/pozadia_tmdb.rs`). Zberač na PC von nič neposiela. Krabička
  si obrázky šetriča sama nesťahuje (vlastný zber H483 je predvolene vypnutý).
- **Tituly** z uložených knižníc S3 (všetky súbory `_kniznica-s3\*.txt`), TMDB id z knižnice alebo z pamäte označení
  (párovanie podľa id položky a druhu; rôzne čísla pre to isté id = nepoužiť). Bez TMDB id **jedno hľadanie**
  `/3/search/movie|tv` podľa názvu a roka (pôvodný názov len keď sa líši).
- **Poradie: najnovšie najprv** – rok vydania zostupne, pri rovnosti poradie pridania do knižnice; bez roka na
  koniec; rovnaký titul z dvoch knižníc raz.
- **Výber pozadia:** `/3/movie|tv/{id}/images?include_image_language=null` – len pozadia bez textu, pomer 16 : 9,
  šírka aspoň 1280, podľa hodnotenia, hlasov a šírky. Veľkosť `original` do šírky 1920, inak `w1280` (4K JPEG
  krabička X96 nedekóduje). 200 najnovších titulov dostane dve pozadia, ostatné jedno.

## Šetrnosť k TMDB (strážca tempa)

| pravidlo | hodnota |
|---|---|
| požiadavky (API aj obrázok) | najviac 1 za 4 s, jedno spojenie naraz (jedno vlákno) |
| titulov za deň | najviac 800 (počty v `POKUSY.TXT` – platia aj po reštarte) |
| titul | najviac 1 za 10 s; **znova najskôr o 30 dní** (aj „nenašlo sa“, aj „bez pozadia“) |
| 429 | `Retry-After` (najviac 6 h), bez neho 15 min; **3× 429 za hodinu → pauza 6 h**; titul sa nezapamätá |
| 401 | stop, kým sa kľúč nezmení |
| 5xx, chyba siete | ústup 5 min, 10, 20, 40, najviac 1 h |
| kedy | len v pokoji (2 min bez merania a prehrávania krabičiek), procesor servera pod 70 °C, mimo okna domácnosti a meraní internetu (rozvrh H335 ako šetriče H240) |
| hlavička | `User-Agent: ORCHIDEA-zberac/<verzia> (https://github.com/tarzanislav/orchidea)` – bez osobných údajov |
| denník | raz za hodinu len počty a kódy odpovedí (`tmdb dnes titulov 120/800, odpovede 200×300 404×2`) |

**Viac zdrojov:** rozhranie `ZdrojPozadi` (`sklenik/zberac/src/pozadia_zdroje.rs`) – meno, limity (tempo, denný
strop, ústupy), či titul vie (TMDB/IMDb id, hľadanie), odtlačok kľúča. Pre titul sa vyberie zdroj, ktorý ho vie, nie
je v ústupe a má **dnes najviac voľného limitu**. Dnes je zapojený len TMDB; miesto je pripravené pre fanart.tv
(osobný kľúč), službu sledovania (Histra) – až po posudku licencií. **Kinovňa na serveri zberača nikdy.** Každý zdroj
smie len na svoje adresy (TMDB: `api.themoviedb.org/3/`, `image.tmdb.org/t/p/`).

**Kľúč TMDB:** `tmdb_token=` v `%APPDATA%\ORCHIDEA\KLUCE-ZBERACA.TXT` (PC ho pošle serveru), inak pole **Kľúč TMDB**
v okne zberača (token v4 aj kľúč API v3). Token ide v poli `Authorization: Bearer`, kľúč v3 len v parametri
`api_key` adresy API (obrázky bez kľúča). Nikdy do denníka, chyby ani súboru.

## Limity a mazanie (podmienky TMDB)

- **Podmienky TMDB dovoľujú držať obsah najviac 6 mesiacov.** Obrázok starší ako **120 dní od stiahnutia** sa zmaže
  na serveri, na PC (po synchronizácii) aj na krabičke (KLÍČ, `pozadia_zo_zberaca::uprac` – deň stiahnutia nesie
  ZOZNAM.TXT, aj na kľúči pribalenom u kamaráta). Titul potom príde znova na rad (obnova).
- **Výnimka z pravidla „v priečinku meraní sa nič nemaže“ platí len pre obrázky `tmdb-*.jpg` priečinka
  `_setric-pozadia`.** Mazanie overí meno obrázka a priečinok; merania, `POKUSY.TXT` ani nič iné sa nemaže.
- **Limit priečinka** 10 GB (`pozadia_gb=` v `KLUCE-ZBERACA.TXT`, 1–2000). Pri plnom priečinku idú preč obrázky
  **najstarších titulov** (nie najstarších stiahnutí) a starší titul sa vôbec nesťahuje (žiadne sťahovanie dookola).
  Plný disk (zápis zlyhal) → ďalší pokus o 6 h. Voľné miesto karty servera zberač nemeria (hypotéza: 10 GB sa na
  kartu servera zmestí – ak nie, znížiť `pozadia_gb`).

## Súkromie

- Názvy titulov sú len v `ZOZNAM.TXT` (súkromný priečinok domácnosti) a na súkromnom kľúči. **Nikdy na GitHub, do
  vydaní, denníka ani okna zberača** – tam len počty a veľkosti.
- Krabičke ide index **bez názvov** (súbor, druh, TMDB id, id položky S3, cesta TMDB, bajty, SHA-256, deň).
- Protokol krabička ↔ zberač (`sklenik/korene/src/pozadia_tmdb.rs`, žiadosť `pozadia-tmdb`) ide kanálom zberača
  (kľúč domácnosti) – **len domáca sieť**. Kľúč TMDB krabička kvôli tomu nedostane.

## Zapisovač (súkromný obraz)

„Pre používateľa“ → voľba **Pribaliť údaje z PC (zoznamy, krajiny, šetriče, pozadia filmov)** pribalí z
`_setric-pozadia` priečinka meraní (len čítanie) **najnovšie tituly najprv** všetky celé (veľkosť, začiatok JPEG)
a čerstvé (nie tie, ktorým o týždeň vyprší 120 dní) obrázky, najviac 3 GB a 10 000 súborov, do
`ORCHIDEA/PAMAT/POZADIA-TMDB/` na 2. oddiel s vlastným `ZOZNAM.TXT`. Pri ďalšej príprave sa staré pozadia nahradia.
Len súkromná cesta Zapisovača – oficiálny obraz z CI ich nikdy nemá. **Hypotéza (nezmerané):** na kľúči 8 GB ostane
po systéme a 3 GB pozadí viac ako 2 GB voľných; Zapisovač pri zápise kľúča overuje len rezervu pre jadrá A/B
(`MIESTO_DRUHEHO_B`), nie 2 GB – na menší kľúč obraz s pozadiami nezapisovať.

## Krabička (KLÍČ)

`sklenik/klic/src/pozadia_zo_zberaca.rs` – **zatiaľ nezapojené** (zapojí H483/A):

- proces 1: v `domov_zberaca::po_odpovedi_zberaca` podmienka
  `je_cas(&pozadia_zo_zberaca::DALSIA) && pozadia_zo_zberaca::treba(Path::new(pozadia_zo_zberaca::PRIECINOK_RUN))`
  a vo vlákne `pozadia_zo_zberaca::vybav(&mut crate::zber::poziadaj, crate::zber::identita_spravy(), …)`;
- proces TV (vlákno šetriča Filmy H483): raz za minútu `Klient::krok(run, priečinok pozadí, id položiek knižnice,
  teraz, dnes, smie)` – `smie` = nič nehrá, pokoj, chlad; raz za deň `uprac(priečinok pozadí, dnes)`.

## Atribúcia TMDB

V **O systéme** je veta „Tento produkt používa rozhranie TMDB, ale TMDB ho neschvaľuje ani necertifikuje. (This
product uses the TMDB API but is not endorsed or certified by TMDB.)“ a tá istá veta je v hlavičke `ZOZNAM.TXT`.
**Logo TMDB v O systéme chýba** (podľa h329 ho podmienky vyžadujú) – len poznámka, doplní vlákno C.
