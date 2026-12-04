# lyra-doplnky – klient verejného protokolu doplnkov médií

Balík `lyra-doplnky` je **vlastný klient verejného protokolu doplnkov médií (manifest.json)** pre
prehrávač LÝRA – úloha **D-DOPLNKY**. Je napísaný len podľa verejného popisu protokolu (dokumentácia `docs/*.md`,
zapísaná v `zdroje.json`) vlastnými slovami – bez cudzích knižníc, bez prevzatého kódu a bez čítania zdrojového kódu
iných klientov či doplnkov. Sieť zabezpečuje `orchidea-siet` (HTTP/1.1, TLS 1.3 a 1.2), JSON `orchidea_media::json`
(RFC 8259).

**Rozhodnutie vlastníka zo 4. 12. 2026:** súkromná aplikácia vlastníka S2 je postavená na moduloch a vie používať
doplnky tohto verejného protokolu. S2 je uzavretá a meniť sa nedá – LÝRA preto dostala vlastného klienta toho istého
verejného protokolu (ako pri serveri S3 balík `lyra-s3`). **Torrenty nikdy:** prúdy BitTorrent sa rozoberú, ale
označia ako nepodporované a nikdy sa neprehrajú (chladný systém, zákonnosť).

Vrstva 2 (schopnosť) – balík môže použiť prehrávač (`lyra-prud`, `lyra-mpv`), obrazovka TV (`orchidea-tv`) aj
správca systému KLÍČ.

## Čo vie

| Časť | Rozhranie |
|---|---|
| adresa doplnku | `AdresaDoplnku::rozober` – len `https://…/manifest.json` a `http://…/manifest.json` (domáca sieť), iné schémy a adresy bez `/manifest.json` → `Chyba::Adresa`; `oznacenie` = hostiteľ a odtlačok (SHA-256, 4 B) |
| manifest | `Manifest::z_bajtov` – `id`, `version`, `name`, `description`, zdroje v krátkom aj dlhom zápise (aj jednotné `type`), `types`, `idPrefixes`, katalógy s parametrami (`extra` aj starý `extraSupported`/`extraRequired`), `behaviorHints` (`adult`, `p2p`, `configurable`, `configurationRequired`, `epgProvider`); odchýlky ako `Upozornenie`; `Manifest::json` na uloženie |
| zbierka | `Zbierka` – poradie, zapnuté/vypnuté, `pre_ziadost` (zdroj, typ, predpona), `katalogy_prehladu`, `katalogy_hladania`, `suhrn` (len počty); zápis `LYRA-DOPLNKY 1` cez `UlozenieDoplnkov` (`PametDoplnkov`) |
| požiadavky | `ziadosti::meta`, `prudy`, `titulky` (`videoHash`, `videoSize`, `filename`), `ZiadostKatalogu` (`search`, `genre`, `skip`, `date`, iné) – kontrola podľa `extra`, kódovanie RFC 3986, `dalsia` strana |
| odpovede | katalóg (`metas`, `metasDetailed`, `cacheMaxAge`), podrobnosti s dielmi (séria, epizóda, dátum, vlastné prúdy dielu, program TV), prúdy, titulky |
| prúdy | prehrá sa len `url` s HTTP(S); `infoHash`/`fileIdx` (torrent), `ytId`, `nzbUrl`, archívy, iné protokoly, `externalUrl` („otvoriť inde“) a adresy na toto zariadenie = `Podpora::Nepodporovany`; nápovedy `notWebReady`, `bingeGroup`, `proxyHeaders.request` (len platné polia, hodnoty nikdy do `Debug`), `filename`, `videoSize`, `videoHash`, `countryWhitelist` |
| klient | `Klient` cez `Prenos` (`PrenosSiete`): `pridaj`, `obnov`, `katalog`, `meta`, `prudy`, `titulky`, `meta_zo_zbierky`, `prudy_zo_zbierky`, `titulky_zo_zbierky`, `hladaj`; presmerovania (nie HTTPS → HTTP, nie na toto zariadenie), strop veľkosti odpovedí (`Limity`) |

## Súkromie

- Adresa doplnku môže v ceste niesť nastavenia a tokeny používateľa. `Debug` a chyby ukážu nanajvýš hostiteľa
  a odtlačok; celú adresu dá len `AdresaDoplnku::uplna` – na uloženie zbierky do dátového oddielu krabičky.
- Adresy prúdov a titulkov (podpísané odkazy služieb) a hodnoty `proxyHeaders` sa nevypíšu nikde.
- Do záznamu a zberača meraní len počty (`Zbierka::suhrn`).
- LÝRA doplnkom neposiela udalosti `player` ani `library` (čo človek pozerá). Parametre titulkov (meno súboru,
  odtlačok) prezradia, čo sa pozerá – volajúci ich pošle len so súhlasom.

## Skúšky

```
cargo test -p lyra-doplnky
```

Skúšky bežia proti **falošnému prenosu** s pevnými odpoveďami JSON napísanými podľa popisu protokolu
(`tests/falosny_prenos.rs`, len `doplnok.example`): pridanie a uloženie zbierky, neplatné manifesty, katalóg so
žánrom a stránkami, hľadanie vo všetkých katalógoch, seriál s dielmi, prúdy každého druhu (prehrá sa len HTTP(S)),
titulky s parametrami z prúdu, chyby jedného doplnku, 404, strop veľkosti, presmerovania, obnova manifestu a skúška
náhodnými odpoveďami (`ORCHIDEA_FUZZER`, `ORCHIDEA_FUZZER_SEMIENKO`). **Skutočný doplnok sa v CI nikdy nevolá.**
Skúšky nepotrebujú sieť ani vlákna – bežia aj vo WebAssembly.

## Hypotézy [H] – overí skúška s doplnkami vlastníka

- prázdny zoznam `idPrefixes` = bez obmedzenia; dlhý zápis zdroja bez `types` berie typy manifestu,
- katalógy sa žiadajú podľa zoznamu `catalogs` aj bez zdroja `catalog` v `resources`,
- odpoveď 404 na `catalog`, `meta`, `stream`, `subtitles` = „nič“ (nie chyba),
- poradie parametrov v ceste podľa poradia `extra` v manifeste; viac hodnôt (`optionsLimit` > 1) ako opakované
  `genre=…`; `options` sa nekontrolujú pri `search` a `skip`,
- titulky: `/subtitles/{typ}/{id dielu}/videoHash=…&videoSize=…&filename=….json` podľa
  `defineSubtitlesHandler.md` (starší text `protocol.md` hovorí o odtlačku v `id` – nepoužité); poradie parametrov
  `videoHash`, `videoSize`, `filename`,
- „:“ a „@“ v identifikátore ostávajú v ceste nezakódované (RFC 3986 `pchar`),
- prúd s viacerými určujúcimi poľami: platí prvé z `url`, `ytId`, `infoHash`, `nzbUrl`, archívy, `externalUrl`.
