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
| stav servera | `Klient::stav` – `/health`, `/ready` |
| párovanie kódom (TV) | `parovanie_zacni` → kód na obrazovku; `parovanie_over` / `parovanie_cakaj` (dodrží `interval`, čaká – schválené – 410 prepadol) |
| tokeny | `UlozenieTokenov` (`SuborTokenov` – atomický zápis so súborom 0600, `PametTokenov`); 401 → jedna obnova → jedno zopakovanie |
| profil schopností | `Schopnosti` (staviteľ: dekodéry dodá volajúci) → `schopnosti_uloz` |
| plán prehrávania | `plan(PlanZiadost)` → `Plan` (metóda, podpísaná adresa, zvuk, titulky, úseky, ďalší diel); `adresa_planu` |
| prúdy a médiá | `otvor(url, GET/HEAD, rozsah)` – podpísané adresy bez tokenu, `Range` → 206; `hls_koniec` |
| hlásenie priebehu | `priebeh(Priebeh)` – štart, každých 10 s, pauza, posun, stop; vráti stav pozretia |
| knižnica | `domov` (neznámy druh bloku sa preskočí), `polozky` (filter a kurzor), `polozka` (detail, verzie, prúdy), `deti` |
| obrázky a titulky | `adresa_obrazka(odkaz, šírka)` (`?w=`), `adresa_titulkov(odkaz, posun)` |
| udalosti | `udalosti` → `PrudUdalosti` – prírastkový čítač `text/event-stream` podľa WHATWG HTML |
| chyby | `Chyba` – sieť (s údajom, či požiadavka mohla odísť), problém servera podľa RFC 9457, odhlásené, uloženie |

Čisté časti sú oddelené od siete: `ziadosti` skladá požiadavky, `typy` rozoberá odpovede, `udalosti` číta prúd
udalostí, `schopnosti` skladá profil. Rozbor je dopredu zlučiteľný – neznáme polia sa ignorujú, neznáma hodnota
výčtu ostane ako `Iny(text)`.

## Tokeny – pravidlá

Obnovovací token sa mení pri každom použití a **opätovné použitie starého odhlási celé zariadenie**. Preto:

1. pred odoslaním obnovovacieho tokenu sa trvalo uloží značka „obnova odoslaná“,
2. nová dvojica sa **uloží skôr, ako sa použije** (ak uloženie zlyhá, nič sa neposiela, kým sa neuloží),
3. ten istý obnovovací token sa **nikdy nepošle dvakrát** – ani po páde programu (značka),
4. ak obnova skončí neisto (spojenie spadlo po odoslaní), tokeny sa zabudnú a treba nové párovanie
   (`Chyba::Odhlasene`); ak sa spojenie vôbec nenadviazalo, token platí ďalej.

Tokeny smie mať v rukách len jeden program naraz.

## Skúšky

```
cargo test -p lyra-s3
```

Skúšky bežia proti **vlastnému skúšobnému serveru** (`tests/skusobny_server.rs`, len `std::net`) s pevnými
odpoveďami: párovanie (dvakrát čaká, potom schválené; 410), obnova s meniacimi sa tokenmi, opätovné použitie
→ 401 `refresh_token_reused`, uloženie pred použitím, 401 → obnova → zopakovanie, profil, plán (priamy prúd
s rozsahmi 206 a HLS fMP4), priebeh, domov s neznámym blokom (kúsky „chunked“), knižnica s kurzorom, detail,
deti, prúd udalostí rozdelený medzi čítania a chyba RFC 9457. **Skutočný server sa v CI nikdy nevolá.** Vo
WebAssembly sa skúšky so sieťou nezostavia.

## Hypotézy [H] – overí skúšobné pripojenie vlastníka

- `player` v profile: či server prijme iné meno ako `mpv` (predvolené `mpv`),
- `/health` a `/ready` sú pod predponou `/api/v1` (ako ostatné cesty),
- relatívne podpísané adresy sa riešia podľa RFC 3986 voči `…/api/v1/`; parameter `w` obrázka nie je v podpise,
- mená polí, ktoré popis neuvádza presne: úseky (`type`, `start_ms`, `end_ms`), bloky domova (`title`, `items`,
  `text`), možnosti zvuku (`index`), herci a štáb, externé stopy, odpoveď `children` (pole alebo `items`),
  stav pozretia po hlásení priebehu, telo odhlásenia,
- `subtitles.embedded` = `false` (vložené titulky pošle server ako súbor),
- obnova tokenu, na ktorú server odpovie 429 alebo 503: zatiaľ prísne – token je minutý, treba nové párovanie
  (ak server pri týchto stavoch token nespotrebuje, dá sa poslať znova – rozhodne vlákno A).
