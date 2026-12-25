# LÝRA – internetové rádiá a hudba z internetu (H430, výskum a plán)

**Úloha:** vlastník 25. 12. 4:15–4:19 – „nájsť rádiá a hudbu, ktoré by sa dali používať ako zdroje z internetu,
nielen lokálne“; poradie záujmu **1. CZ/SK rádiá, 2. tematické rádiá** (relax, vážna hudba, jazz, príroda,
detské…); **celosvetový prehľad**, vedecké a „kozmické“ zdroje; **vlastný spôsob hodnotenia** staníc; všetko
**v jednom prehľadnom celku v LÝRE**. Toto je **výskum a plán – nič sa neprogramovalo**, nič sa nezostavovalo.

**Značky:** **[F]** = overený fakt (zdroj s odkazom alebo miesto v kóde), **[H]** = hypotéza, odhad alebo návrh,
ktorý treba overiť. Webové zdroje boli čítané 25. 12. 2026 (niektoré stránky len z uloženej kópie – je to pri
nich uvedené). Adresy prúdov uvedené nižšie sú **príklady zo zdrojov**, nie overené spojením z krabičky
(z pracovného stroja sa k adresárom rádií nedalo pripojiť).

---

## 0. Zhrnutie na jednu obrazovku

1. **Prehrať internetové rádio vieme už dnes takmer celé** [F, kód]: živý prúd HTTP/HTTPS so spätným tlakom,
   oddelenie metaúdajov ICY (názov skladby), dekodéry **MP3, AAC aj HE-AAC v1/v2, Opus, FLAC**, kontajnery
   MP3, ADTS, Ogg (Opus, FLAC), MPEG-TS, HLS (TS, fMP4, „Packed Audio“). **Chýba:** obrazovka „Rádiá“
   v LÝRE, zobrazenie názvu skladby, **živý FLAC bez Ogg**, **Vorbis**, metaúdaje ID3 v `emsg` (HLS fMP4),
   zoznamy `.pls`, vyrovnanie hlasitosti medzi stanicami.
2. **Adresár staníc:** komunitná databáza **Radio Browser** – údaje sú **voľné dielo** (public domain), API bez
   kľúča, hľadanie podľa krajiny, jazyka, žánru, obľúbenosti a technických údajov [F]. Je to najlepší
   bezplatný základ pre celý svet.
3. **CZ/SK:** Český rozhlas dáva **MP3 128 kb/s a AAC 160/64 kb/s pre každú stanicu, 4 stanice aj bezstratovo
   FLAC** (Vltava, D-dur, Jazz, Wave) [F]. STVR (Slovenský rozhlas) má 10 staníc vrátane Rádia Junior
   a Rádia Litera; Devín ide ako MP3 256 kb/s cez Icecast [F, sekundárny zdroj].
4. **Tematické kanály robia verejnoprávne rozhlasy po celom svete** – vzor pre našu časť „Témy“: Radio France
   (9 kanálov FIP, 10 kanálov France Musique), SRG (Radio Swiss Classic / Jazz / Pop – **bez reklamy**), ČRo
   (D-dur, Jazz, Wave, Pohoda, Junior), čínske CNR-4 (klasická hudba), kórejské KBS Classic FM, izraelské Kan
   Kol HaMusica [F].
5. **Hudba zadarmo legálne:** Jamendo (len nekomerčne, bezplatný kľúč, CC licencie, povinné uvedenie autora
   a odkaz na skladbu), ccMixter (API bez kľúča), Internet Archive, Musopen (verejné dielo, ale neoverované).
   **Vesmír:** NASA „Sounds from Beyond“ (WAV, NASA obsah spravidla bez autorských práv v USA), space-audio.org
   (CC BY 4.0), ESA (CC BY-SA 3.0 IGO), SomaFM **Mission Control** (ambient + hlasy NASA) [F].
6. **Návrh:** jedno miesto = **LÝRA**, záložka **Rádiá** prvá; vo vnútri **Obľúbené · Slovensko · Česko ·
   Témy · Svet · Hľadať**. Posledné rádio = **2 stlačenia** (OK na dlaždici, OK na stanici). Počas hrania
   **statický stmavený obraz** (nič sa neprekresľuje – najchladnejšie; HDMI sa nesmie vypnúť, inak zmĺkne
   zvuk v televízore [H]).
7. **Hodnotenie staníc** (časť 6): skóre 0–100 z **technickej kvality** (kodek, tok, dostupnosť), **odozvy**
   (hlasy, kliknutia – v rámci krajiny/témy), **kurátorstva** (verejnoprávne, bez reklamy, čistá hudba vs.
   moderovanie) a **vlastného merania** krabičky (len lokálne). Kurátorský zoznam **týždenne** zostaví server
   zberača (krabička č. 7) ako pri krajinách pôvodu titulov.
8. **Súkromie:** krabička **nikomu neposiela, čo kto počúva**: počítadlo kliknutí a hlasovanie Radio Browser
   nevoláme; adresár sa sťahuje hromadne na serveri zberača raz za týždeň, krabičky sa pýtajú len zberača
   v domácej sieti.
9. **Ladenie 432 Hz** (doplnok vlastníka 4:36, časť 10): stanice a hudba v ladení 432 Hz existujú (napr.
   „432Hz Radio“, Francúzsko), ale **ladenie nahrávky nikto nezaručuje** → LÝRA ho zmeria sama. Navrhujem
   voľbu **„Ladenie 432 Hz“**: prevod ľubovoľného rádia alebo hudby v reálnom čase (−31,77 centu), tempo sa
   nemení (fázový vokodér), odhad pár percent výkonu jedného jadra. **Vedecky [F]:** norma ISO 16 (A = 440 Hz)
   platí; pred 19. storočím nebolo jedno „historické“ ladenie; štúdie o účinkoch 432 Hz sú len malé
   pilotné štúdie so **slabými dôkazmi**.

---

## 1. Čo vie náš kód dnes (otázka 4)

| Časť | Stav | Kde v kóde |
|---|---|---|
| Živý prúd HTTP bez dĺžky, okno so spätným tlakom, opätovné pripojenie 0,5 → 4 s, donekonečna po prvom pripojení | **hotové** [F] | `lyra/prud/src/zivy.rs`, `media/src/zivy.rs` |
| HTTPS (vlastné TLS 1.3 a 1.2, overenie servera) | **hotové** [F] | `lyra/prud/src/http.rs`, `siet/src/tls.rs`, `siet/src/tls12.rs` |
| Stavový riadok `ICY 200 OK`, `icy-name` v ISO 8859-1 | **hotové** [F] | `siet/src/http.rs` (skúška „staré rádio“) |
| Metaúdaje ICY (`Icy-MetaData: 1`, `icy-metaint`, `StreamTitle`) | **hotové v jadre** [F]; obrazovka TV ich **nezobrazuje** (`nazov_skladby` používa len skúška) | `media/src/icy.rs`, `ZivyPrud::nazov_skladby` |
| Rozpoznanie živého formátu: MPEG-TS, MP3, MP4, Ogg, ADTS, AC-3 | **hotové** [F] | `media/src/kontajner.rs::otvor_zivy` |
| **Živý FLAC bez Ogg** (`fLaC` ako prúd – napr. ČRo `.flac`) | **chýba** – vráti „živý prúd vo formáte FLAC zatiaľ nie je podporovaný“ [F] | tamže (súbor FLAC ide, živý nie) |
| Dekodér **MPEG audio** vrstvy I, II, III vrátane MPEG-2 LSF a MPEG 2.5 | **hotové** [F] (ISO/IEC 11172-3, presnosť podľa 11172-4) | `media/src/mpa/` |
| Dekodér **AAC** LC, HE-AAC (SBR), HE-AAC v2 (PS), LATM | **hotové** [F] | `aac-dekoder/`, `media/src/aac.rs` |
| Dekodér **Opus** (RFC 6716, RFC 8251) | **hotové** [F] | `media/src/opus/` |
| Dekodér **FLAC** (aj FLAC v Ogg) | **hotové** [F] | `media/src/flac.rs`, `media/src/ogg.rs` |
| Dekodér **Vorbis** | **chýba** – Ogg Vorbis sa rozpozná, ale nedekóduje [F] | `media/src/ogg.rs` (koment. „media Vorbis nedekóduje“), `zvuk.rs::vlastny_dekoder` |
| HLS: TS, fMP4 (`EXT-X-MAP`), Packed Audio s časom ID3 | **hotové** [F] | `media/src/hls.rs`, `lyra/prud/src/hls.rs` (H122) |
| Metaúdaje ID3 v rámcoch `emsg` (HLS fMP4 – napr. SomaFM HLS) | **chýba** (žiadny výskyt `emsg`) [F] | – |
| MPEG-DASH | **chýba** [F] – pre rádiá zatiaľ netreba [H] | – |
| Zoznam `.m3u` / `.m3u8` | **hotové** [F] | `media/src/m3u.rs` |
| Zoznam `.pls` | **chýba** [F] – obídeme cez `url_resolved` z Radio Browser [H] | – |
| Obrazovka „Rádiá“, obľúbené, pamäť poslednej stanice | **chýba** [F] (v `tv/src` nie je nič o rádiách) | – |
| Čierny šetrič (nič sa nekreslí) | **hotové** ako šetrič H173 [F] | `tv/src/nastavenia.rs` `DruhSetrica::Cierna` |
| Balíky voľných diel sťahované v pokoji (šetriče), zberač ako sprostredkovateľ dát | **hotové** [F] – vzor pre zvuky vesmíru a týždenné dáta rádií | `sklenik/korene/src/setrice.rs`, `sklenik/zberac/src/krajiny.rs` |

**Rozsah toho, čo chýba (podľa noriem):**

- **Živý FLAC** – rámce FLAC (RFC 9639) za hlavičkou `fLaC` + STREAMINFO; dekodér aj čítačka súboru existujú,
  treba len živú čítačku (hľadanie synchronizácie rámca po výpadku). Malé [H: 0,5–1 deň].
- **Vorbis** – špecifikácia Vorbis I (Xiph.Org): hlavičky, kódová kniha, podlaha typ 1 (typ 0 zriedka),
  zvyšky, spätná MDCT (MDCT už máme v Opus/AC-3), okná. Stredné [H: 4–6 dní s dôkazom proti nezávislému
  rozhodcovi]. **Nízka priorita:** Vorbis vysiela málo staníc (wiki Xiph uvádza 43 živých prúdov, väčšinou
  univerzitné a komunitné) [F – [wiki.xiph.org/VorbisStreams](https://wiki.xiph.org/VorbisStreams)];
  zvukové súbory na Internet Archive a Wikimedia Commons sú však často `.ogg` Vorbis [H].
- **`emsg` ID3** – v fMP4 (ISO/IEC 23009-1 udalosti, ID3 podľa „Timed Metadata in CMAF“) [H: 0,5 dňa].
- **`.pls`** – jednoduchý textový formát `[playlist]`, `File1=` [H: 2 hodiny].

---

## 2. Adresáre staníc (otázka 1)

### 2.1 Radio Browser – odporúčaný základ

- **Licencia dát [F]:** „The collected data (station names, tags, links to streams and homepages, language,
  country, state) is public domain.“ – [api.radio-browser.info](https://api.radio-browser.info). API je
  otvorený softvér, **bez kľúča**.
- **Výber servera (zrkadlá) [F]:** DNS dotaz na `all.api.radio-browser.info` → zoznam IP → spätný preklad
  (PTR) každej adresy na meno servera; `/json/servers` použiť len vtedy, keď klient nevie DNS –
  [docs.radio-browser.info](https://docs.radio-browser.info/). Napr. SearXNG takto robí a zoznam drží
  24 h ([zdroj](https://docs.searxng.org/_modules/searx/engines/radio_browser.html)). Náš preklad mien
  (`siet/src/dns.rs`) vie A/AAAA; PTR treba overiť [H].
- **User-Agent [F]:** posielať opisný v tvare `meno/verzia` (autor podľa neho kontaktuje vývojárov a vidí, kto
  službu používa). **Návrh:** `ORCHIDEA-LYRA/<dátum vydania>` – bez mena krabičky, bez údajov o domácnosti.
- **Hľadanie [F]:** `/json/stations/search` s parametrami `countrycode` (ISO 3166-1 alpha-2, napr. `SK`,
  `CZ`), `language`, `tag`, `tagList` (všetky musia sedieť), `codec`, `bitrateMin/Max`, `is_https`,
  `order` (napr. `votes`, `clickcount`), `reverse`, `offset`, `limit`, `hidebroken`. Ďalej
  `/json/stations/bycountrycodeexact/SK`, `/json/tags`, `/json/languages`, `/json/countries`,
  `/json/stations/topvote`, `/json/stations/topclick`, `/json/checks/<stationuuid>` (história kontrol).
- **Polia stanice [F]:** `stationuuid`, `name`, `url`, **`url_resolved`** (po rozbalení zoznamov
  a presmerovaní), `homepage`, `favicon` (PNG/JPG), `tags`, `countrycode`, `languagecodes`, `votes` (len
  rastie), `codec`, `bitrate`, `hls`, **`lastcheckok`** (väčšinový hlas testovacích serverov vo viacerých
  krajinách), `lastchecktime`, `lastcheckoktime`, `clickcount` (kliknutia za 24 h), `clicktrend` (zmena za
  2 dni), `ssl_error`, `geo_lat/long`. Servery kontrolujú každú stanicu **aspoň raz denne** [F].
- **Počítadlo kliknutí a hlasy [F]:** `/json/url/<stationuuid>` zvýši počet kliknutí (z jednej IP raz denne
  na stanicu); `/json/vote/<stationuuid>` – jeden hlas z IP na stanicu za 10 min.
  **Návrh [H]: nevolať ani jedno** – prezradilo by to verejnej službe, čo sa v domácnosti počúva (IP
  + stanica + čas). Dokumentácia ich neoznačuje za povinné.
- **Frekvencia dotazov:** dokumentácia žiadny limit neuvádza [F – nič také na stránke]. **Vlastné šetrné
  pravidlo [H]:** len server zberača, **raz týždenne** v pokoji, najviac 1 dotaz za 2 s, jedno spojenie,
  pri 429/5xx počkať podľa `Retry-After` (ako `krajiny.rs`). Celý svet ≈ desiatky tisíc staníc → stiahnuť
  po krajinách a top zoznamoch, nie po jednej stanici.

### 2.2 Iné adresáre

| Adresár | Podmienky | Hodnotenie |
|---|---|---|
| **Icecast Directory** (dir.xiph.org) | verejný zoznam serverov Icecast, ktoré sa samy ohlásia | doplnok; bez kurátorstva a bez hodnotení [H] |
| **TuneIn, radio.net, Online Radio Box, myTuner, Streema** | komerčné služby; obsah ich adresárov **nie je voľne použiteľný** [H] | **nepoužiť** ako zdroj dát |
| **Radio Garden** | neverejné rozhranie [H] | **nepoužiť** |
| **Radio France Open API** | prístup na žiadosť, 1 000 dotazov denne, **nie je určené pre aplikácie, ktoré združujú živé prúdy** [F – [data.gouv.fr](https://www.data.gouv.fr/dataservices/api-radio-france)] | **nepoužiť** (sme presne ten prípad); prúdy RF len ako adresy z Radio Browser |
| **Weby samotných rozhlasov** (STVR, ČRo, SRG…) | oficiálne zoznamy prúdov | najspoľahlivejšie pre kurátorský zoznam CZ/SK [H] |

---

## 3. Slovenské a české rádiá (otázka 2, priorita 1)

### 3.1 Český rozhlas

- **Formáty [F]:** každá z 12 celoštátnych/internetových staníc má **MP3 128 kb/s, AAC 160 kb/s a AAC
  64 kb/s**; **FLAC** (bezstratovo) majú **Vltava, D-dur, Jazz, Radio Wave** –
  [hiresaudio.online/czech-radio](https://www.hiresaudio.online/czech-radio/). Vzor adries:
  `https://rozhlas.stream/<slug>_high.aac`, `…_low.aac`, `<slug>.mp3`; slugy `radiozurnal`, `dvojka`,
  `vltava`, `plus`, `ddur`, `jazz`, `radio_wave`, `pohoda`, `radio_junior`, `radiozurnal_sport`,
  `radio_prague_int`. FLAC na serveri CESNET (`amp.cesnet.cz:8443/cro-d-dur.flac` …).
- **Regionálne stanice [F]:** 25 staníc spolu s regiónmi (Brno, Ostrava, Plzeň …), každá MP3 a AAC+ vysoký
  a nízky tok; niektoré aj **Ogg** – [publicradiofan.com](https://www.publicradiofan.com/cgibin/source.pl?sourceid=84).
  Či je Ogg Vorbis alebo Opus, zdroj neuvádza [H].
- **Čo z toho hráme dnes:** MP3 a AAC (ADTS) **áno**; FLAC prúd **nie** (živý FLAC chýba, časť 1); Ogg –
  áno, ak je Opus [H].
- **Témy ČRo:** D-dur = vážna hudba, Jazz = jazz, Wave = alternatíva, Pohoda = staršie hity pre
  seniorov [H – podľa názvov a programových profilov], Junior = deti.
- **Podmienky:** nenašiel som verejné podmienky pre priame prúdy; prúdy sú verejne publikované a uvedené
  v otvorených adresároch [F]. **Osobné počúvanie** cez priamu adresu je bežná prax [H]. Neskôr možno
  vlastníkovi navrhnúť krátky dopyt na ČRo [H].

### 3.2 STVR – Slovenský rozhlas

- **Stanice [F]** ([stvr.sk/radio/radia](https://www.stvr.sk/radio/radia)): **Rádio Slovensko, Rádio Devín,
  Rádio FM, Rádio Patria, Rádio Regina Západ / Stred / Východ, Rádio Slovakia International, Rádio Junior,
  Rádio Litera**; navyše národnostné vysielanie Patria NEV.
- **Formáty:** Devín – **MP3 256 kb/s cez Icecast** [F – sekundárne, údaj pochádza z Radio Browser:
  [radio.dubbeh.net](https://radio.dubbeh.net/stations/radio-devin-9563)]. STVR prevádzkuje vlastný server
  Icecast `icecast.stv.livebox.sk` [F – existencia; zoznam bodov pripojenia sa nepodarilo prečítať –
  stránka presmerúva HTTPS → HTTP]. Ostatné stanice pravdepodobne rovnako MP3/AAC cez Icecast [H].
- **Audio STVR** – nová bezplatná platforma bez reklamy (20. 8. 2026), živé vysielanie aj archív (>1 milión
  minút, 345 relácií, rozprávky) [F – [enrsi.stvr.sk](https://enrsi.stvr.sk/articles/news/457622/stvr-launches-new-free-audio-platform)].
  Formáty ani verejné API nie sú uvedené [F]. **Archív relácií a rozprávok** je zaujímavý pre časť „Hudba
  a slovo“ neskôr [H].

### 3.3 Súkromné CZ/SK stanice

Obľúbené súkromné stanice (napr. Expres, Europa 2, Fun rádio, Jemné melódie, Evropa 2, Impuls, Frekvence 1)
**vezmeme z Radio Browser podľa krajiny a hlasov** a overíme sondou zberača (časť 6) [H]. Sú to stanice
s reklamou – v skóre kurátorstva dostanú menej bodov, ale v časti „Slovensko/Česko“ budú (vlastník ich
pozná a počúva) [H].

---

## 4. Celosvetový prehľad (rozšírenie vlastníka 4:17)

**Ako to robia inde – spoločné vzory [F z príkladov nižšie, zovšeobecnenie H]:**

1. **Tematické kanály verejnoprávnych rozhlasov** – jeden rozhlas, veľa úzkych kanálov bez moderovania alebo
   s minimom slova (FIP, France Musique, SRG, ČRo, CNR, KBS).
2. **Geografické obmedzenia rastú** – BBC, NHK, radiko; voľne celosvetovo ostávajú hlavne európske
   verejnoprávne a nezávislé internetové stanice.
3. **Formáty:** stále prevláda **MP3 a AAC/HE-AAC cez Icecast**, k tomu pribúda HLS; Opus a DASH sú zriedkavé
   (prehľad verejnoprávnych prúdov na fóre [rundfunkforum.de](https://www.rundfunkforum.de/viewtopic.php?p=1520453)
   – SRG, Polskie Radio, DR, Yle: MP3/AAC/HE-AAC, HLS, ešte aj WMA a RTMP; Opus ani DASH nie) [F].

### 4.1 Európa

| Zdroj | Čo ponúka | Formát | Podmienky / poznámky |
|---|---|---|---|
| **Radio France** – FIP, France Musique | **FIP:** hlavný + Electro, Groove, Jazz, Nouveautés, Pop, Reggae, Rock, World; **France Musique:** hlavný + Baroque, Classique Plus, Concerts, Easy Classique, Labo, La Contemporaine, La Jazz, Ocora Monde, Opéra [F] | AAC „hifi“ 48 kHz, MP3 midfi/lofi, HLS; `https://icecast.radiofrance.fr/<meno>-hifi.aac?id=radiofrance` [F – [GitHub JV-conseil](https://github.com/JV-conseil-Internet-Consulting/Radio-France-Flux-HD-AAC)] | verejné prúdy; ich API nie pre agregátory [F]. **Najlepší vzor tematických kanálov.** |
| **SRG SSR** – Radio Swiss Classic / Jazz / Pop | 3 hudobné kanály, **bez reklamy**, „dezentne moderované“ [F – [radioswissclassic.ch](https://radioswissclassic.ch/en/about-us)] | **AAC+ 192 a 96 kb/s, MP3 128 kb/s**, `http://stream.srg-ssr.ch/srgssr/rsc_de/aac/192` … [F – [broadcast.ch PDF](https://www.broadcast.ch/fileadmin/kundendaten/Dokumente/Internet_Streaming/links_for_streaming_internetradio_de_fr_it_01.pdf)]; aj HLS [F – rundfunkforum] | oficiálny zoznam prúdov, „môže sa zmeniť bez upozornenia“ [F] |
| **BBC** | mimo UK od jari 2025 **len World Service, Radio 4 a podcasty** [F – [Cambridge Audio](https://www.cambridgeaudio.com/usa/es/faqs/changes-bbc-radio-availability-outside-uk)] | HLS/DASH [H] | do zoznamu len World Service a Radio 4 [H] |
| **Deutschlandradio, ARD** (BR-Klassik, NDR Kultur, WDR 3 …) | správy, kultúra, klasika | MP3/AAC, historicky aj Ogg (Deutschlandradio na wiki Xiph) [F/H] | verejné prúdy [H] |
| **ORF** (Ö1, FM4), **Polskie Radio** (Dwójka, Chopin), **NPO Klassiek, Yle Klassinen, DR** | klasika, kultúra | Polskie Radio: MP3, AAC, HE-AAC, **aj WMA** (nehráme) [F – rundfunkforum] | verejné [H] |
| **Rusko** (štátne VGTRK – Radio Rossii, Orfej, Majak) | – | – | Rada EÚ pozastavila vysielanie viacerých ruských štátnych médií: máj 2024 Voice of Europe, RIA Novosti, Izvestija, Rossijskaja gazeta [F – [EK](https://finance.ec.europa.eu/news/eu-adopts-sanctions-against-russias-disinformation-and-war-propaganda-2024-05-17_en)]; február 2025 ďalších 8 [F – [EEAS](https://www.eeas.europa.eu/delegations/ukraine/three-years-russia%E2%80%99s-full-scale-invasion-and-war-aggression-against-ukraine-eu-adopts-its-16th_en)]. Či sa zákaz týka aj internetu, zdroje neuvádzajú [F]. **Návrh [H]: médiá zo sankčného zoznamu EÚ do kurátorského výberu nedávať a vo vyhľadávaní ich skryť** (otázka pre vlastníka). |

### 4.2 Ázia a Ďaleký východ

| Zdroj | Fakty | Dostupnosť z Európy |
|---|---|---|
| **NHK – らじる★らじる (Radiru)** | R1, R2, NHK-FM; od 1. 9. 2011 | **„海外からの聴取は不可“ – z cudziny nie** [F – [Impress Watch 2011](https://internet.watch.impress.co.jp/docs/link/478008.html)]; dnešný stav [H] – pravdepodobne stále obmedzené; medzinárodné NHK WORLD-JAPAN [H] |
| **radiko** (súkromné rádiá Japonska) | oblasť sa určuje **podľa IP adresy**; „Premium“ za 385 jenov mesačne zruší obmedzenie oblasti v rámci Japonska [F – [pixiv](https://dic.pixiv.net/a/radiko)] | nie [H] |
| **JCBA / SimulRadio** (japonské komunitné FM) | **bez regionálneho obmedzenia, „kdekoľvek na svete“** [F – tamže] | **áno** – zaujímavé pre „Svet → Japonsko“ |
| **CNR – China National Radio** | 17 kanálov, okrem iného **CNR-3 音乐之声 (pop)**, **CNR-4 经典音乐广播 (klasická, etnická a retro hudba)**, CNR-10 pre starších [F – [Wikipedia](https://en.wikipedia.org/wiki/China_National_Radio)]; aplikácia 云听 (Yunting) [F – existencia v App Store] | priame prúdy a ich stálosť [H] – overiť sondou |
| **KBS** (Kórea) | **KBS Classic FM** – klasika, Lied, tradičná kórejská hudba [F – [Wikipedia](https://en.wikipedia.org/wiki/KBS_Classic_FM)] | [H] – overiť sondou |
| **Prasar Bharati – All India Radio** | **viac ako 240** služieb AIR živo v aplikácii NewsOnAir; poslucháči v **85+ krajinách** (2021) [F – [tlačová správa](https://prasarbharati.gov.in/wp-content/uploads/2024/04/NOA-PressRelease-23-Aug.pdf)] | áno [F – podľa krajín poslucháčov] |

### 4.3 Blízky východ

- **Kan Kol HaMusica** (Izrael, verejnoprávna klasika) – **MP3 192 kb/s, online, 711 hlasov** v Radio Browser
  [F – [radiohear.com](https://radiohear.com/station/kan-kol-hamusica-il)].
- Arabské verejnoprávne a medzinárodné stanice (Qatar Radio, Al Jazeera, IRIB, Radio Monte Carlo Doualiya)
  sú v Radio Browser bohato zastúpené [H] – výber podľa skóre (časť 6).

### 4.4 Afrika

- **SABC** (Juhoafrická republika) – streamovacia platforma SABC+ [F – existencia,
  [sabcnews.com](https://sabcnews.com/sabcnews/sabc-launches-streaming-app-sabc-plus)]; rádiá v nej a podmienky [H].
- Afrika je v otvorených adresároch zastúpená slabšie [H] – v „Svet“ ukázať najlepšie podľa skóre na krajinu,
  nech nezmiznú pod európskymi stanicami (časť 6.3 – normovanie po krajinách).

### 4.5 Latinská Amerika

- **Nacional Clásica** (Argentína, verejnoprávna) – **MP3 160 kb/s, online, 873 hlasov** [F –
  [radiohear.com](https://radiohear.com/station/nacional-clasica-fm-96-7-ar)].
- Rádio Cultura (Brazília), Radio Educación a Radio UNAM (Mexiko) – kultúrne a klasické [H].

### 4.6 Nezávislé internetové stanice (bez reklamy, podporované poslucháčmi)

| Stanica | Fakty | Formáty |
|---|---|---|
| **SomaFM** (San Francisco) | podporovaná výlučne darmi poslucháčov; ~47 kanálov (Groove Salad, Drone Zone, Deep Space One, Mission Control …) [F – [Wikipedia](https://en.wikipedia.org/wiki/Soma_FM)] | Icecast MP3/AAC [F – napr. Mission Control MP3 128 kb/s]; **HLS: FLAC (~1,1 Mb/s), AAC 320/128, HE-AAC 64**, metaúdaje ID3 v `emsg` [F – [hls.somafm.com](https://hls.somafm.com)] |
| **Radio Paradise** | podporovaná poslucháčmi; FLAC v ich aplikáciách, štandardné prúdy **320k a 192k**, zoznam prúdov 32k–320k [F – [apps.radioparadise.com](https://apps.radioparadise.com/rp3.php)] | MP3/AAC [H], FLAC len v ich aplikáciách [F] |

Podmienky použitia prúdov SomaFM a Radio Paradise v cudzích prehrávačoch som v zdrojoch nenašiel [F];
obe sú v otvorených adresároch a v desiatkach aplikácií [F – App Store, Mopidy], osobné počúvanie [H] v poriadku.
**Návrh:** v LÝRE pri nich zobraziť „Podporované poslucháčmi – somafm.com“ (férovosť) [H].

---

## 5. Hudba z internetu a zvuky vesmíru (otázka 3 + „kozmické zdroje“)

### 5.1 Hudba s jasnou licenciou

| Zdroj | Podmienky [F] | Kľúč | Formáty | Návrh |
|---|---|---|---|---|
| **Jamendo** | **zadarmo len nekomerčne**; povinné uvedenie autora a Jamenda, **odkaz z každej skladby** na jej stránku; aplikácia nesmie byť navrhnutá na ukladanie obsahu ani offline prístup; kľúč je osobný, nezdieľať – [podmienky API](https://devportal.jamendo.com/api_terms_of_use) | **áno** – bezplatný `client_id` (účet vlastníka, kľúč **nie v repozitári** – v nastavení zberača ako TMDB token) | `mp31` (96 kb/s), `mp32` (VBR), `ogg`, `flac`; filtre licencií `ccsa/ccnd/ccnc`, `featured`, poradie `popularity_week/month/total`, značky AND/OR – [tracks](https://developer.jamendo.com/v3.0/tracks) | **áno**, záložka Hudba → „Voľná hudba“; prehrávať `mp32` (MP3 vieme); rádiá Jamendo nepoužiť – ich prúd je podľa dokumentácie **pokazený** [F – [radios/stream](https://developer.jamendo.com/v3.0/radios/stream)] |
| **ccMixter** | API bez zmienky o kľúči; filter licencií `by, nc, sa, nod, byncsa, byncnd, pd…`; výstup `json`, `m3u` – [query-api](https://ccmixter.org/query-api) | nie | MP3 [H] | doplnok (remixy, inštrumentálky) |
| **Internet Archive** | `advancedsearch.php`, výstup JSON, stránkovanie do 10 000 výsledkov, hlbšie `services/search/v1/scrape` – [archive.org](https://archive.org/help/aboutsearch.htm); limity automatického prístupu na stránke pravidiel neuvedené [F] | nie | MP3 VBR, Ogg Vorbis, FLAC [H] | áno, ale **len položky s licenciou CC0/PD/CC BY(-SA)** a radšej kurátorské zbierky (netlabely, 78 rpm) [H] |
| **Musopen** | cieľ: verejné dielo; **nahrávajúci len vyhlási, že je to verejné dielo, Musopen to neoveruje**; nahrávka môže mať vlastné práva oddelene od skladby; neobmedzené sťahovanie a bezstratovo len v platenom členstve (55 $/rok) – [FAQ](https://musopen.org/faq/) | účet | MP3/FLAC [H] | opatrne; nahrávky Musopen sú aj na Wikimedia Commons [H] – **lepšie cez Commons** (zdroj už používame pre šetriče) |
| **Free Music Archive** | od 2019 vlastní Tribe of Noise, CC licencie, API sa nespomína [F – [Wikipedia](https://en.wikipedia.org/wiki/Free_Music_Archive)] | – | – | **teraz nie** (žiadne verejné API [H]) |

### 5.2 Vesmír („kozmické“ zdroje)

| Zdroj | Podmienky | Formát | Návrh |
|---|---|---|---|
| **NASA – Sounds from Beyond** (Perseverance: vietor na Marse, Ingenuity; InSight: otrasy Marsu; Juno: rádiové vlny Ganymedu) | obsah NASA **spravidla nepodlieha autorským právam v USA**; uviesť NASA ako zdroj; nenaznačovať podporu NASA; logá nie – [NASA](https://nasa.gov/nasa-brand-center/images-and-media), [Sounds from Beyond](https://www.nasa.gov/sounds-from-beyond/) [F] | **WAV** [F] | balík **„Zvuky vesmíru“** na kartu (ako balíky šetričov) – PCM vieme |
| **space-audio.org** (Univ. of Iowa + NASA – zvuky z meraní sond) | **CC BY 4.0**; citácia „Original space audio recordings provided courtesy of NASA and The University of Iowa“ [F – [citation](https://space.physics.uiowa.edu/space-audio/citation.html)] | [H] | do toho istého balíka |
| **ESA** (Rosetta – „spievajúca kométa“, pristátie Philae) | **CC BY-SA 3.0 IGO**, len kde to ESA výslovne uvedie; uviesť zdroj a odkaz na licenciu [F – [ESA](https://www.esa.int/Services/Creative_Commons_Attribution-ShareAlike_3.0_IGO_CC_BY-SA_3.0_IGO_licence)] | [H] (SoundCloud ESA) | áno, licenciu už kód šetričov pozná |
| **Chandra – A Universe of Sound** (~33 sonifikácií: Sgr A*, Krabia hmlovina, Pilieri stvorenia…) | stránka **neuvádza podmienky** [F – [chandra](https://chandra.harvard.edu/sound/listen.html)] | MP3/MP4 [H] | až po overení licencie (NASA guidelines asi platia [H]) |
| **SomaFM Mission Control** (živý prúd) | ambient + hlasy NASA, archív Apolla; kanál od júla 2009 [F – [hearingvoices](https://hearingvoices.com/2011/12/mission-control-somafm)] | MP3 128 kb/s [F] | **áno – téma „Vesmír“**, spolu s Deep Space One a Drone Zone |
| **LiveMeteors.com** (živé ozveny meteorov) | len vlastná stránka a YouTube, žiadna priama adresa prúdu, podmienky neuvedené [F – [livemeteors.com](https://livemeteors.com/)] | – | **nie** (nie je to otvorený prúd) |
| **Third Rock Radio** (rock s NASA) | stránka NASA z 2017/2023, či ešte vysiela, sa nedá potvrdiť [F – [nasa.gov](https://www.nasa.gov/general/third-rock-radio)] | – | len ak ho sonda nájde živý [H] |

### 5.3 Vedecké zdroje, ktoré ovplyvnia návrh

- **Spánok:** prehľad Cochrane (2022): počúvanie hudby **zlepšuje subjektívnu kvalitu spánku** (stredná istota
  dôkazov, ~1 smerodajná odchýlka, 10 štúdií, 708 účastníkov); denné sedenia **25–60 min** [F –
  [PubMed 36000763](https://pubmed.ncbi.nlm.nih.gov/36000763/)]. → **Časovač spánku 30 / 45 / 60 min
  s pomalým stlmením** v téme „Relax a spánok“.
- **Stres:** de Witte a kol. (2020), *Health Psychology Review* – systematický prehľad a dve metaanalýzy vplyvu
  hudby na stres [F – existencia [PubMed 31167611](https://pubmed.ncbi.nlm.nih.gov/31167611/)]; konkrétne
  výsledky som neprečítal (stránka nedostupná) [H].
- **Odporúčanie hudby:** Schedl a kol. (2018), *IJMIR* – výzvy odporúčacích systémov: potreby a zámery
  poslucháča, nielen interakcie [F – [arXiv 1710.03208](https://arxiv.org/abs/1710.03208v1)]. → Odporúčanie
  v LÝRE **len lokálne** (čo počúva táto krabička), bez profilu v cloude.
- **Hlasitosť:** EBU R 128 s2 – prúdy majú ísť nezmenené na **−23 LUFS**, prechodne −20 až −16 LUFS [F –
  [EBU](https://knowledgehub.ebu.ch/files/live/sites/tech/files/shared/r/r128s2.pdf)]. Stanice sa teda líšia
  o 7 a viac LU (verejnoprávne tichšie, komerčné hlasnejšie) [H]. → **Vlastný merač hlasitosti podľa
  ITU-R BS.1770** v krabičke a vyrovnanie na stanicu (pamäť zisku na stanicu, len lokálne).

---

## 6. Vlastný spôsob hodnotenia staníc (rozšírenie vlastníka 4:18)

### 6.1 Signály dostupné zadarmo

| Skupina | Signál | Zdroj | Poznámka |
|---|---|---|---|
| **Technika (T)** | kodek, tok | Radio Browser `codec`, `bitrate` [F]; overí sonda | tok porovnávať podľa kodeku |
| | dostupnosť | `lastcheckok`, `lastcheckoktime`, `/json/checks` [F]; **vlastná sonda zberača** | podiel úspešných sond za 4 týždne |
| | HTTPS bez chyby | `ssl_error` [F] | |
| | hrateľnosť u nás | náš zoznam dekodérov | Vorbis/WMA = zatiaľ nehrateľné |
| **Odozva (P)** | hlasy | `votes` (nikdy neklesá) [F] | dlhodobá obľúbenosť |
| | kliknutia, trend | `clickcount` (24 h), `clicktrend` [F] | súčasná obľúbenosť |
| | ocenenia | ručne (napr. Prix Europa, Prix Italia, Křišťálová Lupa) [H] | kurátor |
| **Obsah (K)** | verejnoprávne / nezávislé / komerčné | ručne + doména (stvr.sk, rozhlas.cz, srgssr.ch…) [H] | |
| | reklama | ručne (napr. Swiss Classic „bez reklamy“ [F]) | |
| | slovo vs. hudba | ručne: „čistá hudba“, „dezentne moderované“, „hovorené slovo“ | podľa témy (správy chcú slovo) |
| **Vlastné (V)** | čas počúvania, obľúbené, preskočenia | **len v krabičke** | nikdy von |

### 6.2 Výpočet skóre (návrh, [H])

Každá zložka 0–100:

- **T = 40 % kvalita kodeku a toku + 40 % dostupnosť + 10 % HTTPS + 10 % rýchly štart.**
  Kvalita podľa ekvivalentu (približné pásma [H]): FLAC = 100; AAC-LC ≥ 160 / MP3 ≥ 256 = 90; AAC-LC 128 /
  HE-AAC ≥ 64 / MP3 192 = 80; MP3 128 / HE-AAC 48 = 65; MP3 96 / HE-AAC 32 = 45; menej = 20.
  Dostupnosť = podiel úspešných sond × 100. Rýchly štart = prvý zvuk do 2 s (100), do 5 s (60), inak 20.
- **P = percentil v rámci krajiny a témy** z `log(1 + votes)` (60 %) a `log(1 + clickcount)` (40 %);
  `clicktrend` > 0 pridá najviac +5. **Percentil v rámci krajiny/témy**, nie globálne – inak by svet zaplavili
  americké a nemecké stanice a africké by nebolo vidieť.
- **K = kurátor:** verejnoprávne alebo nezávislé bez reklamy 100, komerčné s mierou reklamy 60, neznáme 50;
  ± 10 podľa zhody slova a témy (téma „Vážna hudba“ chce čistú hudbu, „Správy“ slovo); ocenenie +10.
- **Skóre = 0,40·T + 0,30·P + 0,30·K.** V krabičke navyše **osobné poradie**: skóre + 20 za obľúbenú, + až 15
  podľa času počúvania (len lokálne; mení poradie, nie verejné skóre).

**Prahy (stanica sa do kurátorského výberu nedostane, keď):** `lastcheckok = 0` dlhšie ako 7 dní;
dostupnosť < 90 % za 4 týždne; tok pod MP3 96 / HE-AAC 32; kodek nehráme; je na sankčnom zozname EÚ;
duplikát (rovnaká stanica v nižšej kvalite – necháme najlepší prúd a záložný).
**Zobrazenie:** 1–5 bodiek kvality (napr. ●●●●○) pri stanici + „FLAC“, „bez reklamy“, „čistá hudba“.

### 6.3 Šetrné overovanie (sonda)

- **Kde:** server zberača (krabička č. 7), **raz týždenne v pokoji** – rovnaké pravidlá ako hľadanie krajín
  (`krajiny.rs`: nikto nepozerá, procesor nie je teplý) [F – vzor v kóde].
- **Čo:** pripojí sa k prúdu, prečíta hlavičky (`icy-br`, `content-type`), **najviac 10 s / 256 kB**,
  rozpozná kontajner a kodek **našimi čítačkami** (bez dekódovania celej skladby), zmeria čas do prvého
  rámca a skutočný tok; zavrie. Výsledok: riadok `uuid|dátum|ok|kodek|tok|štart_ms`. Kurátorský výber
  (~300–500 staníc) × 10 s ≈ 1–1,5 h raz týždenne, jedno spojenie naraz [H].
- **Krabička počas hrania** si zapisuje **len lokálne** (pamäť staníc): výpadky, skutočný tok, hlasitosť
  (LUFS). Nič sa neposiela – ani zberaču [H, návrh]. Ak vlastník bude chcieť, zberač môže dostať **len
  súhrn bez mena stanice** (počet výpadkov za týždeň) – otázka nie je nutná teraz.

### 6.4 Kurátorský zoznam a týždenné dátové vydanie

1. **Zberač raz týždenne** stiahne z Radio Browser: všetky stanice `SK`, `CZ`; top podľa hlasov pre ~60
   krajín; top pre značky tém (`classical`, `jazz`, `ambient`, `chillout`, `relax`, `nature`, `kids`,
   `news`, `space` …) – ≈ 40–80 dotazov [H].
2. Pridá **ručný kurátorský súbor** z repozitára (`lyra/radia/KURATOR.TXT` [H]): oficiálne prúdy STVR, ČRo,
   SRG, Radio France, SomaFM…, vlajky „verejnoprávne“, „bez reklamy“, „čistá hudba“, téma, záložný prúd.
3. Sondy (6.3) → skóre (6.2) → **`RADIA.TXT`** (textový súbor, jeden riadok na stanicu: uuid, meno, krajina,
   témy, prúd, záložný prúd, kodek, tok, skóre, vlajky, adresa loga) + odtlačok BLAKE3.
4. Krabičky ho dostanú od zberača v domácej sieti (ako aktualizácie a krajiny). **Zabudovaný štartovací
   zoznam** (~60 staníc CZ/SK + témy) je v systéme, aby rádiá fungovali aj bez zberača.
5. Logá (`favicon`) sťahuje zberač, zmenší a pošle v balíku – krabička nechodí na cudzie servery po obrázky [H].
6. **Voliteľne (otázka 5):** zverejniť týždenné vydanie aj na GitHube – údaje Radio Browser sú voľné dielo [F],
   ale zverejnenie je krok von a patrí k nemu súhlas vlastníka.

---

## 7. Návrh do LÝRY (otázka 5 + rozhodnutie koordinátora 4:19)

### 7.1 Jedno miesto

- **Domov:** dlaždica **LÝRA** s podtitulom „Rádiá, hudba, fotky, videá“, **bez samostatnej ikony Rádiá**
  (posudok Fable – žiadne duplicity).
- **LÝRA – záložky:** **Rádiá · Hudba · Videá · Fotky**. Rádiá sú prvé, keď nie je pripojený USB; LÝRA sa
  otvorí na **poslednej záložke** so zameraním na **poslednú stanicu**.
- **Záložka Rádiá** – vľavo stĺpec častí (ako `stlpec_kategorii.rs`), vpravo mriežka staníc:

| Časť | Obsah |
|---|---|
| **Obľúbené** | stanice označené vlastníkom, očíslované 1–9 (číslica na ovládači = stanica) |
| **Slovensko** | STVR (10) + súkromné podľa skóre |
| **Česko** | ČRo celoštátne + regionálne (25) + súkromné |
| **Témy** | Relax a spánok · Vážna hudba · Jazz · Príroda a ticho · Detské · Správy a slovo · Vesmír · Svetová hudba · Pop a rock · Staré hity · **Ladenie 432 Hz** (časť 10) |
| **Svet** | Európa · Ázia · Blízky východ · Afrika · Amerika · Oceánia → krajina → stanice podľa skóre |
| **Hľadať** | klávesnica na obrazovke (rozloženia H414, diakritika) – hľadá v `RADIA.TXT` lokálne; „hľadať na internete“ len cez zberač |

- **Dlaždica stanice:** logo (alebo značka s farbou a iniciálami), meno, vlajka krajiny, téma, bodky kvality,
  pri hraní **názov skladby z ICY** (alebo z ID3 v HLS).

### 7.2 Počet stlačení k bežným cieľom [H, návrh]

| Cieľ | Stlačenia | Postup |
|---|---|---|
| **Posledné rádio** (z Domova, zameranie na LÝRE) | **2** | OK na dlaždici LÝRA → OK na stanici (zameraná) |
| Ďalšia/predošlá stanica počas hrania | **1** | CH+ / CH− (`StranaHore/Dole`) v rámci aktuálnej časti |
| Obľúbená č. 1–9 počas hrania alebo v Rádiách | **1** | číslica na ovládači |
| Obľúbená z Domova | **3** | OK (LÝRA) → číslica → (hrá) … alebo OK, ↓ k nej, OK |
| Stanica zo Slovenska/Česka | **4–6** | OK (LÝRA) → ← (stĺpec) → ↓ (Slovensko) → → (mriežka) → ↓… → OK |
| Téma „Vážna hudba“, najlepšia stanica | **5** | OK → ← → ↓↓↓ (Témy) → → (téma) → OK |
| Pridať/odobrať obľúbenú | **2** | dlho OK alebo Menu → „Obľúbená“ |
| Zhasnúť obraz hneď | **1** | Menu počas hrania → stmavenie (inak samo po 20 s bez stlačenia) |

### 7.3 Hranie a chladný systém

- **Stmavený obraz:** po 20 s bez stlačenia sa obraz stmaví na **statickú** obrazovku (meno stanice, skladba,
  hodiny – tlmené, posun o pár bodov raz za minútu proti vypáleniu) a **ďalej sa nekreslí**; zmena skladby
  prekreslí len pás textu. Voliteľne úplne čierna (ako šetrič `Cierna`). **HDMI výstup nevypínať** –
  zvuk do televízora ide cez HDMI; vypnutím signálu by zmĺkol [H – overiť na TV vlastníka].
  Zníženie podsvietenia TV cez CEC norma nepozná [H].
- **Spotreba:** dekódovanie MP3/AAC 128 kb/s je zlomok výkonu jadra [H – zmerať v režime rádia teplotu
  a záťaž proti nečinnosti; očakávanie: < 3 % jedného jadra].
- **Časovač spánku** 30/45/60 min so stlmením (časť 5.3) a **ráno budík rádiom** neskôr [H].
- **Vyrovnanie hlasitosti** medzi stanicami (BS.1770, pamäť zisku na stanicu).
- **Pamäť:** posledná stanica, posledná časť, hlasitosť na stanicu; **obnova po výpadku** už je (H75).

### 7.4 Súkromie

- Krabička **nevolá** počítadlo kliknutí ani hlasovanie Radio Browser; **nehľadá priamo na internete**
  (hľadanie v miestnom `RADIA.TXT`; „na internete“ prejde cez zberač bez identifikácie krabičky).
- Pri hraní sa krabička pripája **priamo k serveru stanice** – to je nevyhnutné (stanica vidí IP domácnosti,
  ako pri každom rádiu). Žiadne iné tretie strany (logá cez zberač).
- Do denníka len počty, **nie mená staníc ani skladieb** (ako pri šetričoch).
- User-Agent bez mena krabičky; hlavičky `Referer`/súbory cookie sa neposielajú [H – overiť `KlientHttp`].

### 7.5 Odhad rozsahu po krokoch [H]

| Krok | Obsah | Odhad |
|---|---|---|
| **R1** | formát `RADIA.TXT`, zabudovaný štartovací zoznam (~60 staníc CZ/SK + témy), ručný `KURATOR.TXT` | 1 deň |
| **R2** | záložka Rádiá v LÝRE: stĺpec častí, mriežka, obľúbené, posledná stanica, počty stlačení podľa 7.2 | 2–3 dni |
| **R3** | hranie: prepojenie `ZivyPrud`, názov skladby z ICY na obrazovke, CH+/−, číslice, stmavený statický obraz | 1–2 dni |
| **R4** | živý FLAC, `.pls`, `emsg` ID3 (SomaFM HLS) | 1–2 dni |
| **R5** | merač hlasitosti BS.1770 a vyrovnanie; časovač spánku | 1–2 dni |
| **R6** | zberač: týždenné stiahnutie Radio Browser, sonda, skóre, logá, rozoslanie krabičkám | 2–3 dni |
| **R7** | Hudba z internetu: Jamendo (kľúč vlastníka), ccMixter, Internet Archive (len jasné licencie) | 3–4 dni |
| **R8** | balík „Zvuky vesmíru“ (NASA WAV, space-audio.org, ESA) cez mechanizmus balíkov šetričov | 1 deň |
| **R9** | dekodér Vorbis (Vorbis I, dôkaz proti rozhodcovi) – až keď bude treba | 4–6 dní |
| **R10** | Ladenie 432 Hz: meranie ladenia, prevod v reálnom čase (fázový vokodér + prevzorkovanie 55 : 54), téma „432 Hz“ (časť 10) | 3–5 dní |

**Spolu R1–R6 (rádiá): ~8–13 dní práce pomocníkov; s hudbou a vesmírom ~12–18 dní** [H].

---

## 8. Odporúčaný prvý balík pre LÝRU (štartovací zoznam)

Všetko **MP3 alebo AAC** (hráme dnes), FLAC až po R4. Stálosť adries overí prvá sonda [H].

| Časť | Stanice |
|---|---|
| **Slovensko** | Rádio Slovensko, Devín, Rádio FM, Regina Západ / Stred / Východ, Patria, Junior, Litera, RSI (STVR – oficiálne prúdy Icecast); + 4–6 najobľúbenejších súkromných podľa hlasov |
| **Česko** | ČRo Radiožurnál, Dvojka, Vltava, Plus, D-dur, Jazz, Wave, Pohoda, Junior, Radiožurnál Sport (AAC 160, záložne MP3 128) + regionálne (AAC 64) |
| **Vážna hudba** | ČRo D-dur, ČRo Vltava, Rádio Devín, Radio Swiss Classic (AAC 192), France Musique (Baroque, Easy Classique, Opéra), Kan Kol HaMusica, Nacional Clásica |
| **Jazz** | ČRo Jazz, Radio Swiss Jazz, FIP Jazz, France Musique La Jazz |
| **Relax a spánok** | SomaFM Groove Salad, Drone Zone; Radio Swiss Classic (bez reklamy) |
| **Príroda a ticho** | ambient bez slova (SomaFM Drone Zone) + balík zvukov prírody z Commons (R8, ak sa nájdu voľné nahrávky) [H] |
| **Detské** | Rádio Junior (STVR), ČRo Junior |
| **Správy a slovo** | Rádio Slovensko, ČRo Radiožurnál, ČRo Plus, Rádio Litera, BBC World Service |
| **Vesmír** | SomaFM Mission Control, Deep Space One; balík „Zvuky vesmíru“ (NASA, space-audio.org, ESA) |
| **Svetová hudba** | FIP World, France Musique Ocora Monde, FIP (hlavný) |
| **Pop a rock** | Radio Swiss Pop, FIP Pop/Rock + najlepšie podľa skóre |
| **Svet** | po 3–5 najlepších na krajinu podľa skóre z týždenného vydania (od R6) |

---

## 9. Otázky pre vlastníka (v jednom súhrne)

1. **Zberač a Radio Browser:** smie server zberača raz týždenne sťahovať verejný adresár staníc (len verejné
   údaje, nič o počúvaní)? Návrh: **áno**.
2. **Počítadlo kliknutí a hlasovanie:** nevolať (súkromie). Návrh: **nevolať**.
3. **Jamendo:** chceš „Voľnú hudbu“ z Jamenda? Potrebný je bezplatný kľúč na tvoj účet (len nekomerčné
   použitie). Návrh: **áno, neskôr (R7)**.
4. **Ruské štátne médiá zo sankčného zoznamu EÚ:** do výberu nedávať a vo vyhľadávaní skryť. Návrh: **áno**.
5. **Týždenné dátové vydanie rádií na GitHube** (verejne) alebo len v domácej sieti cez zberač?
   Návrh: **zatiaľ len domáca sieť**.
6. **Ladenie 432 Hz:** má byť voľba v LÝRE **globálna** (všetko hrá v 432 Hz) alebo **na stanicu/tému**?
   Návrh: **prepínač v Nastaveniach LÝRY + rýchla voľba v Menu počas hrania**, predvolene vypnuté.

---

## 10. Ladenie 432 Hz (doplnok vlastníka 4:36)

### 10.1 Historický kontext (vecne)

| Kedy | Čo | Zdroj |
|---|---|---|
| pred 19. stor. | ladenie sa medzi mestami líšilo **o niekoľko poltónov**; dnešné barokové súbory hrajú často **A = 415 Hz**, „Chorton“ (organy) ≈ 460–470 Hz | [F – [Concert pitch](https://en.wikipedia.org/wiki/Concert_pitch), [A440](https://en.wikipedia.org/wiki/A440_(pitch_standard))] |
| 16. 2. 1859 | francúzska vláda zákonom určila **A = 435 Hz** („diapason normal“) po protestoch spevákov proti stúpajúcemu ladeniu | [F – Concert pitch] |
| 1885 | konferencia vo Viedni rozšírila 435 Hz na Taliansko, Rakúsko, Uhorsko, Rusko a ďalšie | [F – Concert pitch] |
| 19. stor. | **Verdi navrhoval mierne znížiť francúzske ladenie**; s jeho menom spája „Verdiho ladenie“ **432 Hz** Schillerov inštitút (pytagorejský pomer 27 : 16) | [F – Concert pitch] |
| – | „vedecké ladenie“ C = 256 Hz → A ≈ 430–454 Hz podľa temperovania; nikdy sa široko nepoužívalo | [F – Concert pitch] |
| máj 1939 | medzinárodná konferencia v Londýne (Broadcasting House) – **A = 440 Hz** | [F – A440] |
| 1955 → 1975 | ISO odporúčanie R 16 (1955), norma **ISO 16:1975** „Acoustics – Standard tuning frequency“: A = **440 Hz**, ladiace nástroje s presnosťou **0,5 Hz**; naposledy potvrdená **2022** | [F – [ISO 16](https://www.iso.org/standard/3601.html), A440] |

**Poctivé zhrnutie:** „historicky overené“ jedno ladenie 432 Hz neexistovalo – pred normami sa ladilo veľmi
rôzne a prvá štátna norma (1859) bola 435 Hz. 432 Hz je jeden z návrhov 19. storočia, dnes ho propagujú
hlavne nadšenci [F – Concert pitch: na internete sú pri 432 Hz aj nepodložené liečivé tvrdenia a konšpirácie
o „nacistickom 440 Hz“]. **Ako osobná voľba** (mäkší, nižší zvuk) je to úplne legitímne a LÝRA ju môže ponúknuť.

### 10.2 Čo hovoria vedecké zdroje

| Štúdia | Návrh, vzorka | Zistenia | Sila dôkazov |
|---|---|---|---|
| **Calamassi a Pomponi 2019**, *Explore* 15(4):283–290 | dvojito zaslepená skrížená pilotná štúdia, filmová hudba 440 vs. 432 Hz v dvoch dňoch | po 432 Hz **mierne nižšia srdcová frekvencia** a tlak, vyššia spokojnosť | **nízka** – „veľmi malá vzorka a bez náhodného rozdelenia“ [F – [PsyPost](https://www.psypost.org/can-tuning-music-to-432hz-really-heal-you-scientists-explain-the-viral-trend/)] |
| **Calamassi a kol. 2022**, *Acta Biomedica* 93(S2):e2022149 | náhodná trojramenná pilotná štúdia, 54 zdravotníkov (83 meraní), 10 min prestávka: 440 Hz / 432 Hz / bez hudby | úzkosť (STAI) **klesla vo všetkých troch skupinách**, najviac pri 432 Hz (34 → 29); len pri 432 Hz pokles dychovej frekvencie (−2,7/min) a systolického tlaku (−3,8 mmHg); **srdcová frekvencia sa nezmenila v žiadnej skupine**; produktivita a spokojnosť 440 vs. 432 **bez rozdielu** | **nízka** – autori sami: malá vzorka, jedno pracovisko, preferencie hudby nezisťované [F – [PMC9534204](https://pmc.ncbi.nlm.nih.gov/articles/PMC9534204), [PubMed](https://pubmed.ncbi.nlm.nih.gov/35545982/)]; ďalej [H – moje čítanie]: rozdiel **medzi** skupinami 432 a 440 nie je ukázaný, hudbu zložil spoluautor |
| Calamassi a kol. 2020 (spánok pri poranení miechy), Aravena a kol. 2020 (stres a kortizol pri trhaní zubov) | pilotné / malé štúdie | priaznivé pre 432 Hz | [F – len citované v PMC9534204]; obsah som nečítal [H] |
| Prehľad pre verejnosť (PsyPost) | – | „málo vedeckej podpory pre to, že konkrétne frekvencie majú magický účinok“; nižšie tóny pôsobia pokojnejšie, ale **na to netreba práve 432 Hz** | [F – PsyPost] |

**Záver [H, opatrne]:** hudba ako taká preukázateľne pomáha (spánok – Cochrane, časť 5.3); špecifický prínos
432 Hz oproti 440 Hz zatiaľ **nie je preukázaný** – dôkazy sú malé pilotné štúdie jednej výskumnej skupiny.
V LÝRE preto **bez zdravotných tvrdení**: voľba sa bude volať „Ladenie 432 Hz“ s popisom „nižšie, mäkšie
ladenie (A = 432 Hz namiesto 440 Hz)“.

### 10.3 Rádiá a zdroje hudby v 432 Hz

| Zdroj | Fakty | Formát / podmienky | Hodnotenie |
|---|---|---|---|
| **432Hz Radio** (Francúzsko, len online) | funk, inštrumentálna, jazz, lounge, world; zadarmo bez účtu [F – [Streema](https://streema.com/radios/432Hz_Radio), [Online Radio Box](https://onlineradiobox.com/fr/432hz/)] | formát neuvedený [F]; podmienky [H] | kandidát – overiť sondou a **zmerať ladenie** |
| Ďalšie názvy v adresároch: „Radio Musicavera“, „Disco 432Hz“, „Sanfte Naturklänge mit 432Hz Musik“, „Musik und Klangtherapie“ | len výpisy v komerčných adresároch (myTuner, TuneIn) [F – existencia výpisu] | [H] | kandidáti, ak sú aj v Radio Browser |
| **Radio Browser** – značka `432hz` / `432 hz` | [H] – dotaz `tag=432hz` v týždennom vydaní | MP3/AAC [H] | hlavný zdroj kandidátov |
| **Jamendo** – značka `432hz` | [H] | CC licencie, nekomerčne (časť 5.1) | „Voľná hudba → 432 Hz“ |
| **Internet Archive** – položky „432 Hz“ | [H] | **len jasné licencie** | opatrne |

**Dôležité [H]:** veľa „432 Hz“ nahrávok na internete je len digitálne posunutá kópia nahrávky v 440 Hz
(neraz bez práv). Preto: (1) z voľných zdrojov len s jasnou licenciou, (2) **LÝRA ladenie zmeria**
(10.4) a v zozname ukáže „zmerané 432 Hz“ alebo „deklarované, nezmerané“ – to nikto iný nerobí.

### 10.4 Návrh: voľba „Ladenie 432 Hz“ v LÝRE

**Výpočet [F – aritmetika]:** posun výšky = 1200 · log₂(432/440) = **−31,77 centu**; pomer 440/432 = **55/54**
(≈ 1,0185).

**Dva prípady – podľa toho, či smie hudba spomaliť:**

| Zdroj | Spôsob | Prečo |
|---|---|---|
| **Súbory** (Moja hudba, Jamendo) | **len prevzorkovanie** (pomer 54 : 55) – hudba hrá o 1,8 % pomalšie, 4-min. skladba trvá o 4,4 s dlhšie | najjednoduchšie, **bez artefaktov**, takmer nulová záťaž; tempo −1,8 % ucho bežne nepostrehne [H] |
| **Živé rádio** (aj HLS) | **zmena výšky bez zmeny tempa**: časová zmena mierky (TSM) o 55/54 + prevzorkovanie 54 : 55 | pomalšie hranie by **pridávalo ~1,1 s oneskorenia za minútu** (66 s za hodinu) – server Icecast pomalého klienta odpojí, HLS segmenty zo zoznamu vypadnú [H] |

**Metóda TSM podľa publikácií:**
- **WSOLA** (Verhelst a Roelands 1993) – v časovej oblasti, lacná; rámec ~50 ms, tolerancia ~25 ms; pri
  viachlasnej hudbe však „kolíše“ (warbling) [F – [Driedger a Müller 2016, *Applied Sciences* 6(2):57](https://mdpi.com/2076-3417/6/2/57)].
- **Fázový vokodér** (STFT, šírenie fáz každej zložky) – zachová periodicitu všetkých zložiek, slabšie
  na údery [F – tamže]; zlepšenie **zamknutím fáz** (Laroche a Dolson 1999, IEEE Trans. Speech Audio Process.)
  [H – citácia z pamäti, overiť].
- **Hybrid**: rozdelenie na harmonickú a úderovú zložku, každá svojou metódou → „podstatne menej
  artefaktov“ [F – Driedger a Müller].
- **Návrh [H]:** fázový vokodér so zamknutím fáz (hudba je väčšinou harmonická); pri pomere len 1,85 % sú
  artefakty malé. Hybrid až podľa posluchu vlastníka. **Vlastný kód:** FFT už máme (`aac-dekoder/src/banka/fft.rs`),
  polyfázový prevzorkovač s oknom Kaiser tiež (`media/src/opus/prevzorkovanie.rs` – zatiaľ len celočíselné
  pomery, doplniť 54 : 55).

**Náročnosť, teplo, oneskorenie [H – odhad, zmerať]:**

| | X96 (S905X3, 4× Cortex-A55) | Raspberry Pi |
|---|---|---|
| Fázový vokodér, FFT 2048, krok 512, 48 kHz stereo | ≈ 94 rámcov/s/kanál × (FFT + spätná FFT) ≈ **45 MFLOP/s** + fázy ≈ **2–5 % jedného jadra** | menej (rýchlejšie jadrá) |
| Prevzorkovanie 54 : 55 (FIR ~32 odbočiek/fázu) | ≈ 3 M násobení/s – **zanedbateľné** | zanedbateľné |
| Teplo | v rámci šumu merania – rádio s **nekresliacou** obrazovkou ostáva najchladnejší režim | – |
| Oneskorenie | okno 2048 vzoriek ≈ 43 ms + krok ≈ **50 ms** – pri rádiu nevadí | – |

- **Videá zatiaľ nie** – pri filme by sa musel zvuk zosúladiť s obrazom (oneskorenie hodín) [H]; voľba platí
  pre Rádiá a Hudbu.
- **Meranie ladenia** (vlastný nápad [H]): spektrálne vrcholy → odchýlka od mriežky 440 Hz v centoch → histogram
  mod 100 centov → najčastejšia hodnota (≈ −32 centov = 432 Hz, ≈ 0 = 440 Hz, ≈ −102 = 415 Hz…). Krabička
  meria pár sekúnd pri hraní, výsledok len lokálne; zberač ním môže označiť stanice „naozaj 432 Hz“.
  **Ochrana pred dvojitým posunom:** keď je zdroj už v 432 Hz, prevod sa vynechá (inak by vyšlo ≈ 424 Hz).
- **Ovládanie:** prepínač v Nastaveniach LÝRY „Ladenie 432 Hz“ + rýchla voľba v Menu počas hrania (1 stlačenie
  Menu + OK); na obrazovke hrania malý štítok „432 Hz“. Predvolene vypnuté (otázka 6).
- **Dôkaz správnosti:** sínus 440 Hz → výstup 432,0 Hz ± 0,05 Hz (presnejšie ako tolerancia ISO 16 – 0,5 Hz);
  dĺžka výstupu = dĺžka vstupu (tempo); posluch vlastníka.

---

## Zdroje (výber)

- Radio Browser: [api.radio-browser.info](https://api.radio-browser.info), [docs.radio-browser.info](https://docs.radio-browser.info/)
- Český rozhlas: [hiresaudio.online/czech-radio](https://www.hiresaudio.online/czech-radio/), [publicradiofan.com](https://www.publicradiofan.com/cgibin/source.pl?sourceid=84)
- STVR: [stvr.sk/radio/radia](https://www.stvr.sk/radio/radia), [Audio STVR](https://enrsi.stvr.sk/articles/news/457622/stvr-launches-new-free-audio-platform)
- Radio France: [Radio-France-Flux-HD-AAC](https://github.com/JV-conseil-Internet-Consulting/Radio-France-Flux-HD-AAC), [API na data.gouv.fr](https://www.data.gouv.fr/dataservices/api-radio-france)
- SRG: [broadcast.ch – prúdy](https://www.broadcast.ch/fileadmin/kundendaten/Dokumente/Internet_Streaming/links_for_streaming_internetradio_de_fr_it_01.pdf), [Radio Swiss Classic](https://radioswissclassic.ch/en/about-us)
- BBC mimo UK: [Cambridge Audio FAQ](https://www.cambridgeaudio.com/usa/es/faqs/changes-bbc-radio-availability-outside-uk)
- Japonsko: [Impress Watch – Radiru](https://internet.watch.impress.co.jp/docs/link/478008.html), [pixiv – radiko](https://dic.pixiv.net/a/radiko)
- Čína, Kórea, India: [CNR](https://en.wikipedia.org/wiki/China_National_Radio), [KBS Classic FM](https://en.wikipedia.org/wiki/KBS_Classic_FM), [NewsOnAir](https://prasarbharati.gov.in/wp-content/uploads/2024/04/NOA-PressRelease-23-Aug.pdf)
- SomaFM, Radio Paradise: [Wikipedia](https://en.wikipedia.org/wiki/Soma_FM), [hls.somafm.com](https://hls.somafm.com), [Radio Paradise](https://apps.radioparadise.com/rp3.php)
- Hudba: [Jamendo podmienky](https://devportal.jamendo.com/api_terms_of_use), [Jamendo tracks](https://developer.jamendo.com/v3.0/tracks), [ccMixter](https://ccmixter.org/query-api), [Internet Archive](https://archive.org/help/aboutsearch.htm), [Musopen FAQ](https://musopen.org/faq/)
- Vesmír: [NASA pravidlá](https://nasa.gov/nasa-brand-center/images-and-media), [Sounds from Beyond](https://www.nasa.gov/sounds-from-beyond/), [space-audio.org](https://space.physics.uiowa.edu/space-audio/citation.html), [ESA CC BY-SA 3.0 IGO](https://www.esa.int/Services/Creative_Commons_Attribution-ShareAlike_3.0_IGO_CC_BY-SA_3.0_IGO_licence), [Chandra](https://chandra.harvard.edu/sound/listen.html)
- Veda: [Cochrane – hudba a nespavosť](https://pubmed.ncbi.nlm.nih.gov/36000763/), [de Witte 2020](https://pubmed.ncbi.nlm.nih.gov/31167611/), [Schedl 2018](https://arxiv.org/abs/1710.03208v1), [EBU R 128 s2](https://knowledgehub.ebu.ch/files/live/sites/tech/files/shared/r/r128s2.pdf)
- Ladenie 432 Hz: [ISO 16:1975](https://www.iso.org/standard/3601.html), [Concert pitch](https://en.wikipedia.org/wiki/Concert_pitch), [A440](https://en.wikipedia.org/wiki/A440_(pitch_standard)), [Calamassi 2022 (PMC)](https://pmc.ncbi.nlm.nih.gov/articles/PMC9534204), [PsyPost](https://www.psypost.org/can-tuning-music-to-432hz-really-heal-you-scientists-explain-the-viral-trend/), [Driedger a Müller 2016](https://mdpi.com/2076-3417/6/2/57), [432Hz Radio](https://streema.com/radios/432Hz_Radio)
- Sankcie EÚ: [EK 17. 5. 2024](https://finance.ec.europa.eu/news/eu-adopts-sanctions-against-russias-disinformation-and-war-propaganda-2024-05-17_en), [EEAS – 16. balík](https://www.eeas.europa.eu/delegations/ukraine/three-years-russia%E2%80%99s-full-scale-invasion-and-war-aggression-against-ukraine-eu-adopts-its-16th_en)
