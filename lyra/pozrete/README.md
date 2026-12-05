# lyra-pozrete – klient služby sledovania pozretého

Balík `lyra-pozrete` je **vlastný klient služby sledovania pozretého** (verejná služba s rozhraním podobným
Trakt) pre prehrávač LÝRA. Je napísaný podľa opisu rozhrania vlastnými slovami – bez cudzích knižníc a bez
prevzatého kódu. Sieť zabezpečuje `orchidea-siet` (HTTP/1.1, TLS 1.3), JSON `orchidea_media::json` (RFC 8259).

Pre obsah **mimo servera S3** (karta, USB, IPTV a Xtream VOD, sieťové priečinky) hlási LÝRA pozreté priamo
službe; obsah zo servera S3 sleduje server S3 sám.

**Adresa služby ani token nie sú nikde napísané.** Adresu aj osobný token zadá vlastník v okne zberača na PC
(„Sledovanie pozretého…“) a zberač ich prenesie cez server na krabičky (rovnako pôjde aj iná služba s podobným
rozhraním) – nikdy nie ovládačom, nikdy do chatu.
`Debug` ani chyby ich nevypíšu, tajné texty z odpovedí sa zo surového JSON odstránia. Do zberača meraní ide len
súhrn číslami („sledovanie: odoslané N, čaká M“) – nikdy tituly ani token.

Vrstva 2 (schopnosť) – balík môže použiť prehrávač (`lyra-prud`, `lyra-mpv`), obrazovka TV (`orchidea-tv`) aj
správca systému KLÍČ.

## Čo vie

| Časť | Rozhranie (`Klient`) |
|---|---|
| stav a účet | `zdravie` (`/health` v koreni), `ja` (overenie tokenu, 401 → `Chyba::neprihlasene`), `uprav_ja` (PATCH), `profil`, `odhlas` (zruší aj token) |
| tokeny rozhrania | `tokeny`, `token_vytvor` (tajný text len raz, `Debug` ho nevypíše – len so súhlasom vlastníka), `token_zrus` |
| katalóg | `vyhladaj_id` (TMDb, IMDb → tituly služby), `hladaj_filmy`, `hladaj_serialy`, `objav` (trendy, populárne, nové), `film`, `serial` (so sezónami), `sezona` (diely), `import_tmdb`, `zanre`, `filtruj` |
| prehrávanie | `scrobble` (start, pause, stop, clear; percentá 0–100 s jedným desatinným miestom), `scrobble_vnutorne`, `miesto_vnutorne` |
| pozreté | `pozrete`, `zrus_pozrete` (film, seriál, sezóna, diel), `sync_pozrete`, `sync_nepozrete` (po dávkach – počty pridaných, odobratých, nenájdených), `pozrete_vnutorne`, `zrus_pozrete_vnutorne` |
| stav a postup | `stav` (film, seriál s počtom dielov, diel), `postup_serialu`, `stav_filmu_vnutorne`, `postup_serialu_vnutorne` |
| sledovanie | `historia`, `historia_cela`, `rozpozerane` (filmy, diely, seriály), `dalsie_diely` („Ďalší diel“), `statistiky`, `kalendar` („Čoskoro“) |
| zbierky | `chcem_vidiet` (+ `_pridaj`, `_odober`, `_stav`), `oblubene` (+ `_pridaj`, `_odober`, `_stav`), `hodnotenia`, `hodnot` (1–10, mimo rozsah sa nič nepošle), `hodnotenie_zrus`, `hodnotenie_stav` |
| vlastné zoznamy | `zoznamy`, `zoznam` (strana), `zoznam_cely` (koniec podľa `item_count`), `zoznam_vytvor`, `zoznam_uprav`, `zoznam_zmaz`, `zoznam_kopiruj`, `zoznam_pridaj`, `zoznam_odober`, `zoznam_poradie` |
| stránkovanie | `Strana` (`limit`, `offset`, `extended=full`), stropy koncových bodov (`STROP_*` – `limit` sa obmedzí v klientovi), `vsetky` / `vsetky_strany` (koniec pri kratšej strane) |
| fronta na karte | `Fronta` (čistá logika), `TrvalaFronta` s `UlozenieFronty` (`PametFronty`, `SuborFronty` – dva striedané sloty s CRC-32, bez premenovania (FAT), práva 0600), `Klient::nahlas`, `Klient::odosli_frontu` |
| rozpoznanie titulu | `rozpoznaj(meno súboru)` → názov, rok, sezóna, diel, identifikátory zo značiek `{tmdb-…}` |

**Identifikátory sú zameniteľné:** `Identifikatory` (vlastné id služby, `tmdb`, `imdb`, `tvdb`, `trakt` – posielajú
sa len zadané; `tmdb` príde ako číslo aj text). Cieľ (`Ciel`) je film, seriál, sezóna alebo diel.

Čisté časti sú oddelené od siete: `ziadosti` skladá požiadavky, `typy` rozoberá odpovede, `fronta` drží hlásenia,
`rozpoznanie` číta mená súborov. **Rozbor je zhovievavý** – mená polí v odpovediach opis rozhrania neuvádza,
známe polia sa odhadujú z bežných mien, neznáme sa ignorujú a celý objekt ostáva v poli `surovy`.

## Šetrné správanie

- **jedna požiadavka naraz** (`&mut self`, jedno spojenie na požiadavku); počas prehrávania sa nehlási každých
  pár sekúnd – len start, pause, stop (chladná krabička, šetrná sieť),
- **429:** čaká podľa `Retry-After` (sekundy aj dátum HTTP), inak 2 s, 4 s, 8 s …; najviac 3 opakovania; dlhší
  odstup ako 60 s nečaká – vráti chybu a do uplynutia nič neposiela (`Chyba::Odlozene`),
- **chyba siete:** raz zopakuje len čítanie a idempotentné zmeny (GET, PUT, DELETE); prehrávanie s rovnakým telom
  len vtedy, keď spojenie zlyhalo **pred** odoslaním; POST a PATCH nikdy samy,
- **stropy stránkovania** (predvolené / najviac): história 100/200, „chcem vidieť“ 50/500, hodnotenia 50/100,
  rozpozerané 20/100, ďalší diel 12/500, položky zoznamu 500/500, hľadanie zoznamov 30/50; ostatné opatrne 20/50.

## Fronta – pravidlá

Keď sieť nejde (alebo služba žiada odstup či nový token), hlásenie čaká vo fronte na karte a odošle sa neskôr
v poradí. **Starší zápis nič neprepíše:**

1. novší `start`/`pause` toho istého titulu nahradí čakajúci `start`/`pause` (platí posledné miesto),
2. `stop` (aj `clear`) nahradí čakajúce `start`/`pause` toho titulu; čakajúce `stop` ostanú (dopozerania),
3. zrušenie pozretého odstráni čakajúce označenie pozretého toho titulu,
4. `start` starší ako 60 s sa pošle ako `pause` (služba nesmie ukázať „práve sa prehráva“),
5. odmietnuté službou (4xx) sa zahodí; neisté (spojenie spadlo po odoslaní `stop` alebo pozretého) sa znova
   neposiela – mohlo by pridať druhé pozretie,
6. fronta je obmedzená (500); pri preplnení sa zahodí najstaršie priebežné hlásenie, až potom najstarší záznam.

## Rozpoznanie titulu z mena súboru

`Názov (2019).mkv`, `Názov.2019.1080p.x265.mkv`, `Názov.S01E02.…`, `Názov - 1x02 - …`, bodky a podčiarkovníky,
značky vydania sa zahodia. **Opatrne:** bez roku, dielu ani identifikátora, viac dielov naraz, balík sezóny,
číslovanie bez sezóny a mená z fotoaparátu → nič. Výsledok sa overí v katalógu a hlási sa len pri jednoznačnej
zhode.

## Skúšky

```
cargo test -p lyra-pozrete
```

Skúšky bežia proti **vlastnému skúšobnému serveru** (`tests/skusobny_server.rs`, len `std::net`): stav v koreni,
overenie tokenu a 401, zmena účtu, profil, odhlásenie, tokeny rozhrania (tajomstvo sa nevypíše), katalóg
(preklad id, hľadanie, objavovanie, titul, sezóna, import, žánre, filter), prehrávanie všetkými akciami s kontrolou
percent aj podľa vnútorného id, pozreté pre všetky druhy cieľa, hromadné označenie s počtami a dávkami, stav,
postup, ďalší diel, štatistiky, história so stránkovaním (kratšia posledná strana, strop `limit`), rozpozerané,
kalendár, „chcem vidieť“, obľúbené, hodnotenia, vlastné zoznamy (vytvorenie, poradie, odobratie, zmena, kópia,
zmazanie, stránkovanie podľa `item_count`), 429 s `Retry-After` a fronta pri výpadku siete (súbor, reštart,
odoslanie v poradí). **Skutočná služba sa v CI nikdy nevolá.** Vo WebAssembly sa skúšky so sieťou nezostavia.

## Hypotézy [H] – overí skúšobné pripojenie vlastníka

- mená polí v odpovediach (stav, história, rozpozerané, zoznamy, štatistiky, tokeny) – odhad, celý objekt v `surovy`,
- kľúč vlastného id služby v objekte identifikátorov: `id` (číslice sa posielajú ako číslo),
- postup a `progress` v odpovediach v percentách (0–100),
- telo pridania do zoznamu (cieľ ako pri ostatných požiadavkách), `media_id` ako číslo, telo poradia
  (`media_type`, `media_id`, `position`),
- otázka stavu v „chcem vidieť“, obľúbených a hodnoteniach (`type`, identifikátory, `season`, `number`),
- `rating` v tele `PUT /ratings`, parametre filtra katalógu `genre`, `year`, `sort`, telo `POST /progress`,
- strop stránkovania pri hľadaní, objavovaní, filtri, obľúbených a kalendári (klient opatrne 50) a veľkosť dávky
  hromadného označenia (100).
