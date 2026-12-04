# lyra-iptv – IPTV pre LÝRU

Balík `lyra-iptv` je **vlastná vrstva IPTV** prehrávača LÝRA (úloha I1; vlastník: IPTV a Xtream v LÝRE,
4. 12. 2026): zdroje M3U a služby Xtream (živé stanice, filmy, seriály), program EPG (krátky program Xtream
a XMLTV), obľúbené a posledná stanica. Napísaný podľa noriem (RFC 8216, RFC 3986, RFC 8259, RFC 9110, RFC 1952,
W3C XML 1.0) a opisu formátu XMLTV vlastnými slovami – bez cudzích knižníc a bez prevzatého kódu. Rozhranie
Xtream nemá normu ani verejnú špecifikáciu – mená polí sú **zaužívaná prax** a nejasné body sú označené **[H]**.

Vrstva 2 (schopnosť) – balík môže použiť obrazovka TV (`orchidea-tv`), správca systému KLÍČ aj prehrávač.
Súbory `orchidea-media` (vlákno D) sa nemenia: tu sa používajú `m3u`, `xtream` (prihlásenie, kategórie, živé
stanice), `odkaz` a `json`; filmy, seriály a program sú v tomto balíku.

**Heslo nikdy do záznamu.** `Debug` zdroja, adresy prúdu (`TajnaAdresa`) aj texty chýb skryjú meno účtu a heslo
(`odkaz::bez_hesla`); do zberača meraní nejde ani adresa s heslom.

## Čo vie

| Časť | Rozhranie |
|---|---|
| zdroje | `Zdroj::m3u(adresa, epg)`, `Zdroj::xtream(server, meno, heslo)`, `Zdroj::xtream_z_adresy` (adresa `get.php`) → `ZoznamZdrojov::pridaj` (stály `id` `z1`, `z2` …) |
| uloženie | `UlozenieZdrojov` (záznamy `Zaznam::Zdroje` a `Zaznam::Stav` – KLÍČ ich uloží do slotov na karte ako R429), `PametZdrojov`; text JSON s verziou: `ZoznamZdrojov::zapis` / `rozober`, `StavIptv::zapis` / `rozober` |
| obľúbené | `StavIptv::prepni_oblubenu`, `nastav_poslednu`, `odober_zdroj`; kľúč `KlucStanice` (Xtream `x<stream_id>`, M3U `n:<meno>`) |
| stanice | `Klient::stanice(&ZdrojIptv)` → `ZoznamIptv` (skupiny s počtami, číslo, meno, logo, `epg_id`, archív, `TajnaAdresa`, `User-Agent`, `Referer`); `v_skupine`, `hladaj` (bez diakritiky), `podla_cisla`, `podla_kluca`, `oblubene` |
| Xtream | `xtream_ucet`, `xtream_kategorie(DruhObsahu)`, `xtream_zive`, `xtream_filmy`, `xtream_film`, `xtream_serialy`, `xtream_serial`, `xtream_kratke_epg`; adresy `adresa_zivej`, `adresa_filmu`, `adresa_dielu`, `adresa_xmltv` |
| program | `Klient::program(adresa, &FiltrProgramu)`, `Klient::program_zdroja(&ZoznamIptv, …)` → `Program` (`teraz_a_dalej`, `v_okne`, `relacie`); `rozober_program` (prúd, aj gzip), `CitacProgramu` (po kúskoch) |
| XML | `xml::CitacXml` – prúdový čítač XML 1.0 (udalosti začiatok, koniec, text) |
| sieť | `Prenos` (v skúškach pamäťový), `PrenosSiete` (vlastné HTTP/1.1 a TLS 1.3); presmerovania najviac 5, nikdy z `https` na `http` |

## Pamäť programu XMLTV

Súbor (50–200 MB) sa číta prúdom: v čítači XML čaká najviac jedna neúplná značka alebo text (limit 1 MiB),
ukladajú sa len žiadané stanice v okne (predvolene teraz −2 h … +24 h), texty sú skrátené (názov 300 B, popis
2000 B) a celé uložené relácie majú limit (300 000 relácií, odhad 64 MiB – čo sa nezmestí, vynechá sa a
`Program::skrateny` to povie). Zbalený `.xml.gz` je v pamäti zbalený (najviac 64 MiB; program 200 MB má zbalený bežne 10–20 MB) a rozbaľuje sa po kúskoch
s oknom 32 KiB vlastným dekodérom DEFLATE (`orchidea_formaty::deflate::gzip_rozbal_prudom`).

## Skúšky

```
cargo test -p lyra-iptv
```

Skúšky bežia proti **pamäťovému skúšobnému prenosu** (`tests/skusobny_prenos.rs` – vymyslená služba
`iptv.example`: M3U za presmerovaním, HLS, stránka HTML, zníženie z `https`, slučka, 404; Xtream – prihlásenie aj
odmietnuté, kategórie, živé, filmy, detail filmu, seriály, detail seriálu, krátky program, XMLTV gzip; telá po
7 B) a malému serveru na 127.0.0.1 cez skutočný `PrenosSiete` (`tests/siet.rs`, chunked, gzip). Program XMLTV
(`tests/program.rs`): ≈ 60 MB vyrábaných postupne po kúskoch náhodnej dĺžky s ohraničenou pamäťou, pásma, gzip,
limity, zlé časy a zlé XML. Fuzzer (`tests/fuzz.rs`): náhodné a pokazené vstupy do všetkých rozborov. **Skutočná
služba sa nikdy nevolá.**

## Hypotézy [H] – overí skúšobné pripojenie vlastníka

- texty krátkeho programu (`title`, `description`) sú Base64; obyčajný text sa prijme tiež,
- `start`/`end` krátkeho programu bez `start_timestamp` sa berie ako UTC (služba ho píše v pásme servera),
- `episodes` v `get_series_info`: objekt podľa sezón, pole polí alebo pole dielov,
- `info` a `movie_data` môžu byť prázdne pole `[]`; `backdrop_path` pole alebo text,
- stupnica `rating` (bežne 0–10), polia `year`, `tmdb` / `tmdb_id`,
- prípona filmu bez `container_extension` je `mp4`,
- odpoveď 401/403 = odmietnuté prihlásenie (väčšina služieb odpovie 200 s `auth` = 0),
- `User-Agent` `ORCHIDEA/0.1` služby prijmú (dá sa zmeniť `Klient::user_agent`),
- kľúč stanice M3U podľa mena (premenovaná stanica stratí obľúbenosť),
- pásmo XMLTV menom (`BST`) sa nečíta – relácia sa vynechá.
