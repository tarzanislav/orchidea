# Rozhranie ORCHIDEY (druhý produkt)

Rozhranie multimediálneho balíka ORCHIDEA pre silnejšie zostavy – najprv Windows, potom Linux a Android, neskôr
ďalšie. Je napísané raz (Svelte, TypeScript, CSS) a pobeží v okne programu aj v prehliadači.

**Stav: klikací návrh na schválenie.** Údaje v `src/lib/udaje.ts` sú vymyslené (filmy, stanice, hudba aj rádiá),
obrázky kreslí `src/lib/scena.ts`. Prehrávanie, účty ani sťahovanie ešte nie sú pripojené k motoru.

**Obrazovky na schválenie** sú v `src/lib/obrazovky.ts` (číslo, názov, na čo sa pozrieť). Žltá lišta nad oknom
(`src/komponenty/Sprievodca.svelte`) medzi nimi prechádza a adresa `#obrazovka-5` otvorí priamo piatu. Ani jedno
z toho nepatrí do skutočného programu v `src/program/`.

**Jeden vzhľad pre návrh aj program:** kostra okna (`src/komponenty/Kostra`, `Vrch`, `Bok`, `Karty`, `Okna`) je
spoločná a nevie, odkiaľ údaje sú. Návrh jej dáva vymyslené (`src/navrh/kostra.svelte.ts`), program skutočné
(`src/program/kostra.svelte.ts`). Vzhľad sa mení len v spoločných súboroch.
Rovnako sú spoločné Filmy, Seriály a podrobnosti (`PlagatKarta`, `Mriezka`, `Pokracovat`, `Pismena`, `DetailTitulu`, `Diely`,
`Tvorcovia`, `PrazdneMiesto`); ostatné stránky pribudnú. TV program je v `src/komponenty/program`
(stránka `ProgramTv`, zobrazenia Stĺpce, Témy, Zoznam a Tipy, karta relácie, Zostaviť; Živá TV je `ZivaTv`, Obľúbené a História `MojeTv`, Na zhliadnutie `PozrietTv`); údaje mu dáva `src/navrh/program.svelte.ts`
alebo `src/program/tv.svelte.ts`. Na porovnanie vedľa seba spusti skúšobný most s `8099 navrh`. Ďalšie možnosti: `vela` (3000 staníc) a `bez` (bez IPTV).

**Skutočný program bez motora:** `npm run program && node nastroje/skusobny-most.mjs` ukáže `src/program/` na
`http://127.0.0.1:8099/` s vymyslenými stanicami, filmami a seriálmi. Tvar príkazov `vod_*` je v `src/program/most.ts`.

**Kinovna a LÝRA:** spoločné časti sú v `src/komponenty/kinovna` a `src/komponenty/lyra`. Program má stav karty v
`kn.svelte.ts` a `ly.svelte.ts`, obsah stránok v `knStrany.svelte.ts` a `lyStrany.svelte.ts`. Dlhé zoznamy berie po
stranách trieda `Strany`, obrázky `SkladObrazkov`, prepínače typu hviezdička idú cez `Odlozene` (pošle sa až posledný stav).
Skúšobný most vie navyše `bezkn` (Kinovna nie je pripojená) a `bezhudby` (LÝRA bez priečinka).

Prehrávač je v `src/komponenty/prehravac/`: ovládanie cez celé okno, lišta dole, obraz v rohu a bočné panely kreslia
model `ModelPrehravaca`. Čo v modeli chýba, to sa neukáže; mŕtve tlačidlo tak nevznikne. Návrh ho skladá
v `src/navrh/prehravac.svelte.ts`, program v `src/program/prehravac.svelte.ts` zo stavu motora (`hra.svelte.ts`).
Prehrať čokoľvek: `hra.pust(co, { nazov })`.

Obraz kreslí motor **pod** stránkou. Kde má byť, hlási jediné miesto, `src/program/obraz.svelte.ts` (celé okno, panel
Živej TV, roh, editor orezania), a na tom mieste sa stránka vyreže (`src/komponenty/vyrez.ts`, `Kostra`). Nová stránka
s obrazom si pridá miesto tam, sama príkaz `plocha` neposiela.

**Okno zberača meraní** (`src/zberac/`, `zberac.html`) je druhé okno toho istého programu (`ORCHIDEA.exe --zberac`)
s vlastnou hlavičkou a kartami podľa schváleného návrhu. Zostavuje ho `vite.zberac.config.ts`, spoločné má farby, písma
a tlačidlá okna; údaje mu dáva `aplikacia/zberac-okno`. Na počítači, kde zberač nie je nastavený, sa nikde neponúka.
Skúšanie s vymyslenými údajmi: `cargo run -p orchidea-zberac-okno --features ukazky --example zberac_server` a adresa
`http://127.0.0.1:8792/zberac.html?scena=bezny` (tiež `pokoj`, `prazdne`, `bezspojenia`, `nebezi`).

## Pravidlá

- Mená súborov sa nesmú líšiť len veľkosťou písmen (`Ziva.svelte` a `ziva.svelte.ts`): Windows ich nerozlíši. Stráži to
  `npm run slova`.
- Rozhranie je len klient motora: žiadne heslá, tokeny, adresy zdrojov ani dáta videa a zvuku v JavaScripte.
- Väčšina kódu je vlastná. Cudzí prvok (Tauri, Svelte…) smie pribudnúť, keď je zmysluplný, bezplatný a má otvorenú
  licenciu (vlastník 28. 12. 2026); zapíše sa sem aj s dôvodom. Krabičky ostávajú len z vlastného kódu.
- **Jeden jazyk vo všetkých moduloch:** slová a zápis veličín sú len v `src/lib/slovnik.ts`, moduly a ich ponuky len
  v `src/lib/moduly.ts`. Druhé slovo pre ten istý úkon zachytí `npm run slova`. Názvy sú tradičné, nie tvorivé.
- Navrchu je najviac päť modulov; ďalšie patria dovnútra Tvorby alebo existujúceho modulu.
- Žiadna závislosť od obrazoviek televíznych krabičiek (`tv`, `sklenik`) ani od pojmov diaľkového ovládača.
- Automatický výber je rovnaký ako na krabičkách: zvuk čeština, slovenčina, angličtina, pôvodný; titulky len k cudziemu
  zvuku (Nastavenia: keď treba, vždy, nikdy; pravidlo je v `aplikacia/stahovac/src/prehravanie/titulky.rs`); filtre Kinovne sú žáner, krajina pôvodu, jazyk zvuku, titulkov a originálu.
- **Môj program** je jediný vlastný zoznam staníc; hviezdička v Živej TV mení ten istý zoznam.
- Označovanie relácií je spoločné pre Stĺpce, Témy aj Zoznam (`src/lib/oznacovanie.svelte.ts`). Témy, Zoznam
  a označovanie sú vlastný kód podľa spôsobu ovládania vlastníkovho projektu Večernica.
- Vypínače sú na jednom mieste (`src/stranky/CoZobrazit.svelte`); čo je vypnuté, nesmie pracovať ani na pozadí.
- Obraz videa nesmie byť v časti, ktorá sa roluje, a nad ním sa nepoužíva `backdrop-filter` (kreslí ho motor pod stránkou).
- Všetky farby sú v `src/styly/tokeny.css`: vzhľad je päť čísel, deň aj noc sa z nich počítajú.
- Priebeh sťahovania je kvet, ktorý sa otvára (`src/komponenty/Kvet.svelte`) – jediná ozdoba programu.

## Spustenie

```
npm ci --ignore-scripts
npm run dev      # vývoj v prehliadači
npm run check    # kontrola typov
npm run slova    # rovnaké slová a jednotky vo všetkých moduloch
npm run build    # výsledok v dist/
```

Písma Red Hat Display a Red Hat Text sú pod licenciou SIL OFL 1.1.
