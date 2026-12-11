# lyra-s3 – klient domáceho mediálneho servera S3

Balík `lyra-s3` je **vlastný klient domáceho mediálneho servera S3** (server s priamym prehrávaním) pre
prehrávač LÝRA. Je napísaný podľa popisu rozhrania servera vlastnými slovami – bez cudzích knižníc a bez
prevzatého kódu. Sieť zabezpečuje `orchidea-siet` (HTTP/1.1, TLS 1.3) a JSON `orchidea_media::json` (RFC 8259).

**Adresa servera nie je nikde napísaná.** Zadá ju volajúci (vlastník ju zadá raz, uloží sa vedľa tokenov) a
`Debug` ju nevypíše. Tokeny tiež nie. Do zberača meraní a do záznamov idú len čísla, nikdy adresa, tokeny ani
mená titulov.

Vrstva 2 (schopnosť) – balík môže použiť prehrávač (`lyra-mpv`), obrazovka TV (`orchidea-tv`) aj správca
systému KLÍČ.

## Čo vie (fáza S3-1)

| Časť | Rozhranie |
|---|---|
| stav servera | `Klient::stav` – `/health`, `/ready` v koreni servera (bez `/api/v1`) |
| párovanie kódom (TV) | `parovanie_zacni` → kód na obrazovku; `parovanie_over` / `parovanie_cakaj` (dodrží `interval`, čaká – schválené – 410 prepadol) |
| tokeny | `UlozenieTokenov` (`SuborTokenov` – atomický zápis so súborom 0600, `PametTokenov`); 401 → jedna obnova → jedno zopakovanie; H93: obnova **vopred** podľa `expires_in` / `exp` z JWT (`nastav_hodiny`, `obnova_vopred`); `odhlas` (204) |
| profil schopností | `Schopnosti` (staviteľ: dekodéry dodá volajúci) → `schopnosti_uloz` |
| plán prehrávania | `plan(PlanZiadost)` → `Plan` (metóda, podpísaná adresa, zvuk, titulky, úseky, ďalší diel, `zdroj_pokracovania` = `resume_source`); `adresa_planu` |
| prúdy a médiá | `otvor(url, GET/HEAD, rozsah)` – podpísané adresy bez tokenu, `Range` → 206; `hls_koniec` |
| hlásenie priebehu | `priebeh(Priebeh)` – štart, každých 10 s, pauza, posun, stop; vráti `UdajePouzivatela` (tvar `user_data`) |
| domov | `domov` – bloky sú voľné objekty: `id`, `type` a odhad nadpisu, položiek a textu, celý objekt v `Blok::surovy`; neznámy druh v `nezname_bloky`; `rozlozenie_domova`, `rozlozenie_domova_uloz` (`{id, title, hidden}`) |
| knižnica | `polozky` (filter a kurzor), `polozka` (detail, verzie, prúdy, externé stopy, obsadenie), `deti` (holé pole) |
| **H172** zoznamy a označenia | `zoznamy` (`GET /me/lists` – obľúbené, chcem vidieť, vlastné, zdieľané; `ZoznamServera` – `Debug` bez mien a bez mena synchronizovanej služby), `zoznam` (`GET /lists/{id}` – všetky tituly v poradí), `zoznam_novy` (`POST /me/lists` – neopakuje sa), `zoznam_uprav` (`PATCH`), `zoznam_zmaz`, `zoznam_polozka` (`PUT/DELETE …/items/{id}`), `zoznam_poradie`; `oblubene`, `chcem_vidiet` (`PUT/DELETE /items/{id}/favorite`, `…/watchlist`); `user_data` aj `started` a `lists`; `SuhrnPolozky::pozrety` (seriál = začatý a bez nepozretých dielov); `zanre_s_poctom` (`GET /genres?kind=` s `count`) |
| **H172** kandidáti náhodného výberu | `kandidati` (čisté): `kombinacie` – viac hodnôt filtra rozloží na dotazy s **jednou** hodnotou na parameter (server viac nevie), najviac 12; jazyk vždy ako ISO 639-2/B (`kod_jazyka`: región preč, `cs`/`ces`/`cze` = jeden dotaz); filter bez platnej hodnoty = chyba `NeplatnaHodnota` (nikdy dotaz bez filtra – server by neznámy jazyk potichu vynechal); `ZberKandidatov` – najprv prvá strana každej kombinácie, potom ďalšie, rozpočet `max(5, 60 / kombinácií)` strán × 200, zjednotenie dostupných titulov, `Debug` len počty; `Klient::zber_krok` → `KrokZberu::{Strana, Vyradena, Hotovo}` (400 vyradí hneď, 5xx/404/410/nečitateľné po 3 pokusoch, ostatné kombinácie prednostne), `Err` = skúsiť neskôr (429/503 podľa `opakovat_po`, 408, sieť, tokeny); `vyber_navrhy` – nevidené náhodne (postupnosť SplitMix64), potom najdávnejšie videné |
| **H212** externé označenia | `Oznacenia` (TMDB, IMDb – `Debug` bez hodnôt), `rozober_oznacenia` (priame `tmdb_id`, `imdb_id` aj vnorené `external_ids`, `provider_ids`, `ids` – objekt, pole objektov `{source, id}`, pole textov `tmdb:…`, adresy); `zoznam_s_oznaceniami` (`GET /lists/{id}`), `oznacenia_polozky` (`GET /items/{id}`); **H214** `polozky_s_oznaceniami` (`GET /items` – strana knižnice s označeniami zo súhrnu – párovanie verejných tematických zoznamov s knižnicou); `PoliaOznaceni` – mená kľúčov s označeniami a počty (riadok denníka, nikdy hodnoty) |
| obrázky a titulky | `adresa_obrazka(odkaz, šírka)` (`?w=`); H147: `nastavenie_servera` (`GET /setup` bez tokenu – `image_widths`) → `SirkyServera::Nastavene`, výber `obrazky::vyber_sirku` (najmenšia ≥ potrebnej, inak najväčšia) a `vyber_sirku_pozadia` (~1280, najviac 1920), `obrazok` (náhľad, pri 403/422/400 originál); H93 záloha pre starší server: `over_sirky` (sondovanie – 422); `adresa_titulkov(odkaz, posun)` |
| udalosti | `udalosti` → `PrudUdalosti` – prírastkový čítač `text/event-stream` podľa WHATWG HTML |
| prepojené služby | rozšírenia servera podľa identifikátora skupiny (mená dáva server): `sluzby` (schéma, hodnoty, tajomstvá ako surový JSON, `poradie_poli`), prepojenie účtu kódom `sluzba_prepoj_zacni` → `sluzba_prepoj_cakaj` / `sluzba_prepoj_over`, `sluzba_prepojenie`, `sluzba_odpoj`; nastavenia tokenom `sluzba_nastav`, `sluzba_over` |
| chyby | `Chyba` – sieť (s údajom, či požiadavka mohla odísť), problém servera podľa RFC 9457, odhlásené, uloženie |

Čisté časti sú oddelené od siete: `ziadosti` skladá požiadavky, `typy` rozoberá odpovede, `udalosti` číta prúd
udalostí, `schopnosti` skladá profil. Rozbor je dopredu zlučiteľný – neznáme polia sa ignorujú, neznáma hodnota
výčtu ostane ako `Iny(text)`.

## Tokeny – pravidlá

Obnovovací token sa mení pri každom použití a **opätovné použitie starého odhlási celé zariadenie**. Preto:

1. pred odoslaním obnovovacieho tokenu sa trvalo uloží značka „obnova odoslaná“,
2. nová dvojica sa **uloží skôr, ako sa použije** (ak uloženie zlyhá, nič sa neposiela, kým sa neuloží),
3. spojenie sa nenadviazalo, alebo server odpovedal **429, 503 alebo iným 5xx s `Retry-After`** (požiadavku
   nespracoval) → starý token platí ďalej; ďalšia obnova sa odloží podľa `Retry-After`, inak 5 s, 10 s …
   najviac 5 min (`Chyba::Odlozene`),
4. odpoveď sa stratila (spojenie spadlo po odoslaní) alebo je neistá (iné 5xx) → token je minutý alebo neznámy:
   **nikdy sa nepošle znova** (ani po páde programu – značka), tokeny sa zabudnú a treba nové párovanie
   (`Chyba::Odhlasene`),
5. server token odmietol (4xx, napr. 401 `refresh_token_reused`) → tokeny sa zabudnú.

**H93 – obnova vopred:** keď sa dá zistiť, dokedy prístupový token platí, obnoví sa pred požiadavkou, ak do konca
ostáva menej ako 60 s (najviac štvrtina celej platnosti) alebo je už po platnosti – bez zbytočnej odpovede 401,
druhého spojenia a zopakovania. Token prijatý v tomto behu ide podľa monotónnych hodín (`expires_in`, inak
`exp − iat`), token z úložiska podľa `exp` z tela JWT (bez overenia podpisu – len odhad; rozhoduje server) voči
hodinám volajúceho (KLÍČ: čas zo siete). Bez času platnosti ako doteraz. Tie isté pravidlá 1–5; najviac jedna
obnova na požiadavku; obnova vopred, ktorá nejde (sieť, 429/503, odklad), token zachová.

**H153, H156 – viac klientov nad tými istými tokenmi naraz** (dve vlákna jedného procesu alebo viac procesov
nad tým istým úložiskom; v KLÍČi má tokeny len proces Domova `klic --tv` – prehrávač S3 ide cez podpísané adresy,
tokeny nemá): obnova
ide pod **výhradným zámkom úložiska** (`UlozenieTokenov::zamkni` – `SuborTokenov` a KLÍČ: `flock` na vedľajšom
súbore zámku, `PametTokenov`: zámok zdieľaný kópiami). Pod zámkom klient úložisko **znova prečíta**:

6. tá istá dvojica alebo **nečitateľné úložisko** (chyba čítania; KLÍČ: oba sloty poškodené → `InvalidData`) →
   obnova tokenom v pamäti a nová dvojica sa uloží (karta sa zahojí); ak dvojicu naozaj odvolal server, odpovie
   401 a tokeny sa zabudnú podľa pravidla 5. **H163:** **zámerne prázdne** úložisko (`nacitaj` → `Ok(None)` –
   tokeny zmazali nastavenia: iný server, odpojenie) ≠ poškodené → tokeny v pamäti sa zabudnú **bez odoslania**
   a nič sa neuloží späť (`DovodOdhlasenia::Zmazane`) – inak by obnovovací token starého servera dostal nový server;
   kto tokeny maže mimo klienta, maže ich pod tým istým zámkom (KLÍČ `s3::zabudni`),
7. **novšia** dvojica iného klienta (`generacia` – každá nová dvojica zo servera o 1 vyššia, zapisuje sa pri každom
   uložení, súbor bez poľa = 0; pri rovnosti `iat`, potom `exp` prístupového tokenu JWT) → prevezme sa **bez
   požiadavky** na server; **staršia alebo rovnako stará** sa nikdy neprevezme (jej obnovovací token je minutý),
8. **značka** „obnova odoslaná“ iného klienta (pád uprostred obnovy) → token sa nepošle, tokeny sa zabudnú, treba
   nové párovanie,
9. nová dvojica sa uloží **pred** uvoľnením zámku – ďalší klient ju po ňom už prečíta,
10. pri odmietnutí tokenu (napr. `refresh_token_reused`) sa úložisko pred zabudnutím prečíta ešte raz – novšia
    dvojica iného klienta sa prevezme.

Na zámok sa čaká najviac **20 s** (`CAKANIE_NA_ZAMOK`), potom chyba `TimedOut`: obnova sa nepošle, požiadavka ide
so starým tokenom a pri jej 401 sa už druhýkrát nečaká; tokeny ostanú. Systém bez zámkov súborov (Android,
WebAssembly) → bez zámku (`ZamokTokenov::ziadny`) – tam smie mať tokeny v rukách len jeden klient; súbežný zápis
`SuborTokenov` aj tak nikdy nenechá polovicu ani nezlyhá (jedinečný dočasný súbor, vyhrá posledný).
Prečo klient tokeny zabudol, povie `Klient::dovod_odhlasenia` (riadok záznamu: pád uprostred obnovy – značka,
stratená odpoveď, server odmietol s kódom – len `[a-z0-9_.-]`, najviac 48 znakov, inak „iný kód“ – alebo tokeny
zmazané v nastaveniach); trvanie poslednej obnovy pod zámkom `Klient::trvanie_obnovy`. Schválené párovanie sa
ukladá tiež pod zámkom a dostane generáciu vyššiu aj ako dvojica v úložisku. KLÍČ pri konci procesu Domova počká
na dobeh bežiacej obnovy (najviac 2,5 s) a zámok drží do konca procesu. `SuborTokenov` pri prvom čítaní alebo zápise
zmaže zvyšky `.novy-<pid>-<číslo>` po páde (len tohto mena v tom istom priečinku; starší ako 1 min, alebo na Linuxe
proces už nežije – rozpísaný súbor živého procesu nikdy).

## Skúšky

```
cargo test -p lyra-s3
```

Skúšky bežia proti **vlastnému skúšobnému serveru** (`tests/skusobny_server.rs`, len `std::net`) s pevnými
odpoveďami: párovanie (dvakrát čaká, potom schválené; 410), obnova s meniacimi sa tokenmi, opätovné použitie
→ 401 `refresh_token_reused`, preťažený server (429, 503, 5xx s `Retry-After` – token platí, odklad) a stratená
alebo neistá odpoveď (token sa už nepošle), uloženie pred použitím, 401 → obnova → zopakovanie, odhlásenie 204,
profil, plán (priamy prúd s rozsahmi 206 a HLS fMP4), priebeh, domov s voľnými blokmi a neznámym blokom (kúsky
„chunked“), rozloženie domova, knižnica s kurzorom, detail, deti, prúd udalostí rozdelený medzi čítania a chyba
RFC 9457 a prepojené služby (prepojenie účtu kódom – čaká, prepojené, zamietnuté, prepadnuté; nastavenia tokenom
s overením), H93 tokeny JWT (obnova vopred podľa `exp` aj monotónnych hodín, preťaženie pri obnove vopred) a
obrázky, ktoré vracajú 422 pre nepovolené šírky (zoznam v odpovedi, bez zoznamu, žiadne). **Skutočný server sa
v CI nikdy nevolá.** Vo
WebAssembly sa skúšky so sieťou nezostavia.

## Hypotézy [H] – overí skúšobné pripojenie vlastníka

- `player` v profile: či server prijme iné meno ako `mpv` (predvolené `mpv`),
- relatívne podpísané adresy sa riešia podľa RFC 3986 voči `…/api/v1/`; parameter `w` obrázka nie je v podpise
  (8. 12. na 02: `w 160 → 422`, `originál → 200` s tým istým podpisom – 422 je overenie šírky, nie podpisu; keby
  server vrátil 403, `obrazok` vezme originál); ktoré šírky server berie, povie `GET /setup` (`image_widths`, H147),
  starší server bez neho – sondovanie `over_sirky` (H93),
- polia blokov domova okrem `id` a `type` (preto odhad a celý objekt v `Blok::surovy`),
- obal rozloženia domova: `GET` prijme holé pole aj `{"blocks": […]}`, `PUT` posiela `{"blocks": […]}`,
- `subtitles.embedded` = `false` (vložené titulky pošle server ako súbor).
- **H212:** súhrn titulu v zozname (`GET /lists/{id}`) nesie TMDB a IMDb? (detail áno – \[F\] denník 02:
  `tmdb_id:n`, `imdb_id:t`, `external_ids:[5]`; tvar prvkov `external_ids` ešte nie je známy) – odpovie riadok
  `S3: verejné zoznamy – označenia zo servera: …` pri prvom výťahu na 02.
- filtre knižnice `hdr` a `atmos` sa posielajú ako `true`/`false`,
- `x-order` prepojenej služby: zoznam kľúčov pri schéme alebo číslo pri vlastnosti (berú sa obe podoby),
- `PUT /me/integrations/{skupina}` vráti skupinu (prázdne telo sa prijme ako „bez skupiny“).
