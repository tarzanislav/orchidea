# ORCHIDEA – symbol krásy

> **Slobodný a mierový projekt.** Licencia [Apache-2.0](LICENSE) · [Mierová charta](MIEROVA-CHARTA.md) ·
> [Peace Charter](PEACE-CHARTER.md)

ORCHIDEA je integrovaná suita na profesionálnu prácu s obrazom, fotografiou, kresbou, vektorom, sadzbou, videom,
zvukom, hudbou, pohybom a diskami. Spája ich jedna gramatika a jedno jadro, nie lepidlo medzi programami.

- **Potenciál, nie predpis.** Program nikomu nepredpisuje cieľ ani postup. Profily (vzdelávací, vedecký, dizajnový,
  reklamný a ďalšie) sú len voliteľné dáta.
- **Profesionálna presnosť.** Platí zmluva kvality: žiadne tiché zníženie kvality.
- **Vlastný pôvodný kód.** Cudzí kód len výnimočne, malý, so slobodnou permisívnou licenciou, oddelený a
  nahraditeľný. Pravidlá sú v [CONTRIBUTING.md](CONTRIBUTING.md) a v registri [zdroje.json](zdroje.json).
- **Na každom zariadení.** Windows, Linux, Android, macOS, iOS a web. Prácu možno dokončiť na inom zariadení.
- **Bez kont, bez telemetrie, bez kreditov.** Umelá inteligencia MYKORÍZA beží lokálne a zadarmo. Technické hlásenia chýb
  posiela krabička len vtedy, keď ich na nej zapne človek z domácnosti (Mierová charta, bod 6).
- **LÝRA** je samostatný prehrávač hudby, videa a animácií vrátane interaktívnych.
- **Dve základné zásady na každom systéme** (Windows, Linux, Android, macOS, iOS, web, ORCHIDEA OS): **chladný systém** –
  každá práca má známu cenu v energii a teple a robí sa tou najchladnejšou cestou bez straty kvality; **pôvodnosť** –
  vlastný, silný a rýchly kód a vlastné riešenia, žiadne kopírovanie cudzích.
- **Pojmy:** najprv tradičný pojem z IT a vedy, tvorivý názov v zátvorke – napr. správca systému (KLÍČ),
  profil hardvéru (PÔDA), tepelný regulátor (strážca); mená produktov ORCHIDEA, ORCHIDEA OS, ORCHIDEA Zapisovač, LÝRA.

## Prehľad – ORCHIDEA OS na TV krabičkách (stav 25. 12. 2026)

**ORCHIDEA OS** je vlastný operačný systém pre **TV krabičky X96 Max Plus** a **Raspberry Pi**, ovládaný
diaľkovým ovládačom. Na krabičke X96 beží z USB kľúča – Android v krabičke ostáva nedotknutý a do jej vnútornej
pamäte sa nezapisuje nič okrem poradia zavádzania. Návod pre domácnosť: [po slovensky](docs/navod-pouzivatel-sk.md), [po česky](docs/navod-pouzivatel-cs.md).

| Časť | Čo robí | Balíky |
|---|---|---|
| domovská obrazovka (Domov) | rady aplikácií a plagátov, počasie, hodiny, nastavenia – všetko diaľkovým ovládačom | `tv`, `vzhlad`, `lokalizacia` |
| **Živá TV** (IPTV) | živé stanice, filmy a seriály zo zdrojov M3U a Xtream, program EPG (krátke EPG a XMLTV), obľúbené a posledná stanica | `lyra/iptv` |
| **Kinovňa** | klient domáceho servera médií – knižnica filmov a seriálov s plagátmi, pokračovanie v pozeraní, pozreté | `lyra/s3`, `lyra/pozrete` |
| prehrávač médií **LÝRA** | kontajnery a kodeky zvuku a obrazu vlastným kódom, hardvérové dekódovanie (V4L2), softvérové dekodéry HEVC a H.264, zvuk cez HDMI | `media`, `aac-dekoder`, `hevc-dekoder`, `h264-dekoder`, `lyra/*` |
| správca systému (KLÍČ) | prvý proces systému: štart, periférie, sieť, tepelný regulátor, aktualizácie, obrazovka TV | `sklenik/klic` |
| **ORCHIDEA Zapisovač** | program pre Windows: zapíše a overí obraz systému na USB kľúč alebo kartu, pripraví nastavenie krabičky | `sklenik/sadic` |
| zberač meraní | prijíma výsledky meraní krabičiek ORCHIDEA OS v domácej sieti a ukladá ich | `sklenik/zberac` |
| spoločné pomôcky | jedna overená implementácia CRC-32, Base64 a prepočtu dátumu pre všetky balíky (H423) | `pomocky` |

**Zásady:**

- **Vlastný pôvodný kód** podľa noriem a vedeckých publikácií, žiadne cudzie knižnice ani skopírovaný kód. Cudzie
  programy (napríklad FFmpeg) slúžia len ako nezávislý rozhodca v CI – výsledky sa s nimi porovnávajú bit po bite.
- **Chladný systém** – krabička sa nesmie prehrievať: každá práca sa robí najchladnejšou cestou bez straty kvality
  (hardvérové dekódovanie, žiadna zbytočná práca), tepelný regulátor stráži teplotu.
- **Súkromie** – bez kont a bez telemetrie; prihlasovacie údaje k službám ostávajú v obraze a na krabičke, technické
  hlásenia odchádzajú len vtedy, keď ich na krabičke zapne človek z domácnosti.
- **Strážcovia v CI** – smer závislostí medzi vrstvami a neutralita jadra (`nastroje/kontrola_vrstiev.py`), pojmy
  (`nastroje/kontrola_pojmov.py`), register zdrojov (`nastroje/kontrola_zdrojov.py`) a veľkosť súborov a funkcií
  (`nastroje/kontrola_velkosti.py` – veľké súbory a funkcie nesmú ďalej rásť).

## Stav

**Etapa E0 je hotová** – jadro, motor Neurón a GPU vrstva, všetko vlastným kódom bez cudzích knižníc:

| Balík | Vrstva | Obsah |
|---|---|---|
| `jadro` | 1 – gramatika | Signál, Štruktúra, Vlastnosť, Operácia, Parameter, Graf, Odkaz, Výber, Zmena, Výstup, Zobrazenie, Nástroj; denník; deterministická matematika; BLAKE3; vyhodnotenie len potrebnej oblasti |
| `gpu` | 2 – schopnosť | jazyk kernelov, prekladače do SPIR-V, HLSL, MSL a WGSL; zariadenia Vulkan, Direct3D 12, Metal; vektorový vykonávač na procesore (SIMD + všetky jadrá) a referenčný interpret |
| `neuron` | 2 – schopnosť | výpočtový motor MYKORÍZY: tenzor ako signál, presné a rýchle jadrá, 8-bitové a trojhodnotové váhy, učenie |
| `zariadenie` | 2 – schopnosť | profil hardvéru (PÔDA): čip, jadrá, inštrukcie, pamäť, napájanie – spoločný pre plánovač ORCHIDEE aj správcu systému ORCHIDEA OS |
| `teplo` | 2 – schopnosť | tepelný model: odhad teploty okolia a vlastného ohrevu, prostredie, tepelný rozpočet – základ zákona Z14 (cena práce v teple) |
| `dlazdice` | 2 – schopnosť | **E1:** obraz na zdieľaných dlaždiciach s kopírovaním pri zápise a odtlačkami (R70), pyramída náhľadu s obnovou len zmenenej časti (R71); bitovo rovnaké pri každej veľkosti dlaždice |
| `hevc` | 2 – schopnosť | rozbor syntaxe HEVC (H.265): jednotky NAL, VPS, SPS, PPS, matice kvantovania, sady referencií, VUI, rozšírenia rozsahu, odtlačky SEI – základ prehrávania HEVC priamo na Raspberry Pi (R214); overené skúšobnými tokmi normy a tokmi x265 |
| `media` | 2 – schopnosť | kodeky a kontajnery (Médiá) – základ prehrávača médií LÝRA: presná časová základňa, stopy a pakety, čítačky **Matroska/WebM**, **MP4/MOV** vrátane fragmentovaných a **MPEG-TS/M2TS** (každý paket bit po bite ako ffprobe) a súborov **FLAC**, dekodéry **PCM** a **FLAC** (RFC 9639 – MD5 zhodné so STREAMINFO na celej sade IETF), rozhranie R5 pre ORCHIDEA OS (pakety videa priamo do buffera hardvérového dekodéra; zvuk pre HDMI – priechod AC-3/E-AC-3 podľa IEC 61937 a bitovo presné PCM v poradí CTA-861, bit po bite ako FFmpeg), **hodiny prehrávania zo zvuku** a výber snímky pre displej (simulácia 4 h: chyba hodín < 2 ms, udalosti ±2 od teórie, kadencia 3:2 bez chyby), dekodér **Opus** – SILK, CELT, hybrid, prechody s nadbytočnými rámcami a viac prúdov 5.1/7.1 (konečný stav rozsahového dekodéra zhodný s libopus na každom pakete, CELT 137–139 dB SNR, bezmedzerovo ako FFmpeg; **skúšobné vektory RFC 8251: konečný stav zhodný na 20 075/20 075 paketoch**), dekodér **MP3** (vrstva III MPEG-1 podľa textu normy – plná presnosť ISO/IEC 11172-4 proti FFmpeg, RMS ≈ 1,4·10⁻⁷; **skúšobné toky ISO 11/11 do 1 LSB**; súbory .mp3 bezmedzerovo podľa Xing/LAME, MP3 v MKV/MP4/TS dĺžkou presne ako FFmpeg); ďalej MP2, MPEG-2 LSF, AC-3 |

Skúšky prechádzajú na Linuxe (x86-64, ARM64), Windows, macOS, Androide a vo WebAssembly s bitovo rovnakými
výsledkami; násobenie matíc na GPU (Vulkan, Direct3D 12, Metal) je bitovo rovnaké ako na procesore.
ORCHIDEA je pre **všetky zariadenia od Raspberry Pi 1** – CI overuje aj profil slabého zariadenia (4 jadrá, 1 GB,
bez GPU), 32-bitový ARMv7 a ARMv6 (Raspberry Pi 1 a Zero). Model efektívnosti **FOTOSYNTÉZA**: rýchlosť bez straty kvality odstránením práce,
ktorá výsledok nemení. **Prebieha E1 – prehliadač a editor fotografií (Pohľad):** dlaždice a pyramída náhľadu hotové,
ďalej obrazové formáty s fuzzerom.

```
cargo test --workspace                                   # všetky skúšky
cargo run --release -p orchidea-neuron --example meranie  # meranie výkonu
cargo run -p orchidea-gpu --example zariadenia            # dostupné výpočtové zariadenia
cargo run --release -p orchidea-gpu --example vektor      # interpret vs. vektorový vykonávač
cargo run --release -p orchidea-dlazdice --example dlazdice # dlaždice, história a pyramída náhľadu (4K)
```

## ORCHIDEA OS – vlastný systém pre Raspberry Pi, Odroid C4 a TV krabičky

Heslo: **Chladný systém.** Oficiálne jadro Raspberry Pi s vlastným nastavením a nad ním všetko vlastné.
**Jedna univerzálna karta** štartuje na RPi 1, 2, 3, 4, 5, Zero, Zero W a Zero 2 W – firmvér každého modelu si
nájde svoje jadro a svoj systém; klávesnica, myš, USB a Ethernet fungujú hneď po štarte.
*Od 16. 12. 2026 do Vianoc je 32-bit (ARMv6 – RPi 1, Zero, Zero W; ARMv7 – RPi 2) v CI zmrazený: kód ostáva,
karta je len pre 64-bitové modely, 32-bit sa skúša raz za týždeň. Prepínač `.github/orchidea-32bit.txt`; posledný
stav so zelenou 32-bitovou kartou je commit `d3dfc9fb`.*

| Balík | Obsah |
|---|---|
| `sklenik/klic` | správca systému (KLÍČ) – prvý proces systému; grafická stavová obrazovka (sk/cs/en), meno zariadenia zo Zapisovača, inventár periférií (SÚPIS) a zapnutie siete; tepelný regulátor (strážca) drží Raspberry Pi chladné aj bez chladiča (cieľ 60 °C, strop 70 °C na RPi 3), ventilátor zapne až vtedy, keď treba |
| `sklenik/sadic` | **ORCHIDEA Zapisovač** (`orchidea-zapisovac.exe`) pre Windows 11: **dvojklik otvorí okno** (obraz → karta → nastavenie → Zapísať), obraz vezme aj priamo zo stiahnutého ZIP; zapíše a overí kartu, pripraví meno, Wi-Fi a jazyk, zálohuje a obnovuje; ponúkne len SD karty a USB disky, nikdy disk so systémom; záložka **Nastavenie krabičky (Setup)** – API tokeny a ďalšie nastavenia na kartu (`API-TOKENY.TXT`) alebo cez domácu sieť do zapnutej krabičky (kód z TV); okno **po česky, slovensky aj anglicky** podľa jazyka Windows, jazyk sa dá prepnúť v hlavičke (zapamätá sa) |
| `sklenik/karta` | spoločný kód karty: oddiel FAT32 a nastavenie `SKLENIK.TXT` (meno, Wi-Fi, jazyk) – Zapisovač ho zapíše, správca systému prečíta |
| `sklenik/korene` | zabezpečené spojenie zariadení (KORENE) – sieť ORCHIDEE; zatiaľ vlastná kryptografia X25519 a ChaCha20-Poly1305 overená testovacími vektormi RFC 7748 a RFC 8439 |
| `pismo` | vlastné ťahové písmo (STONKA) s diakritikou (slovenčina, čeština), ľubovoľná veľkosť, vyhladené kreslenie |
| `sklenik/jadro.config`, `sklenik/boot` | nastavenie jadra a zavádzania podľa modelu (systém beží z pamäte, karta sa takmer nepoužíva) |

Obraz systému `orchidea-obraz.img` a program `orchidea-zapisovac.exe` zostavuje CI. Pri každej zmene sa overí výber jadra a systému za každý
model a karta sa naštartuje v emulovanom RPi Zero, RPi 2 a RPi 3 (jadro pre RPi 5 na procesore Cortex-A76).
ORCHIDEA OS a ORCHIDEA zdieľajú balíky `zariadenie` a `teplo` (R204) – jeden profil hardvéru a jeden tepelný model.
Prvý oddiel karty má od 4. 12. 2026 1 GiB (A19; staršie karty s 256 MiB sa nemenia); obraz končí za posledným
použitým klastrom – voľné klastre sa na kartu nezapisujú, karta musí mať aspoň 2 GB.

Najjednoduchšie: stiahnuť obraz `orchidea-obraz.zip` (vydanie
[obraz-skusobny](https://github.com/tarzanislav/orchidea/releases/tag/obraz-skusobny) alebo posledné stabilné
[obraz-…](https://github.com/tarzanislav/orchidea/releases/latest)) a program z artefaktu CI
`orchidea-zapisovac-windows`, spustiť `orchidea-zapisovac.exe` dvojklikom a stlačiť Zapísať.
V termináli:

```
orchidea-zapisovac zoznam                           # disky, na ktoré sa smie zapisovať
orchidea-zapisovac zapis orchidea-obraz.zip 3 meno=pi1 wifi=Domov wifi_heslo=… jazyk=sk
```

### Mená balíkov na stiahnutie (A H442, od 25. 12. 2026)

Všetko, čo si človek stiahne z GitHubu, má predponu `orchidea-` a slovenské slovo. Vnútorné mená v kóde
(priečinky `sklenik/…`, balíky Rust, cieľ `sadic`) sa nemenia.

| Čo to je | Artefakt CI / súbor vo vydaní | Staré meno |
|---|---|---|
| obraz systému ORCHIDEA OS (karta, USB kľúč) | artefakt `orchidea-obraz` (`obraz/orchidea-obraz.img`), vo vydaniach `orchidea-obraz.zip` | predtým `sklenik-rpi`, `sklenik-rpi.zip` |
| obraz s hybridom (Debian) | `orchidea-obraz-hybrid` | predtým `sklenik-rpi-hybrid` |
| obraz pre Tanix TX68 (Allwinner) | `orchidea-obraz-allwinner` | predtým `sklenik-allwinner` |
| ORCHIDEA Zapisovač + Zápis obrazu + zberač meraní | `orchidea-zapisovac-windows` (`orchidea-zapisovac.exe`, `orchidea-zapis.exe`, `orchidea-zberac.exe`) | predtým `sadic-windows-x64` (`sadic.exe`) |
| ORCHIDEA Zápis obrazu (jednoduchý zapisovač) | `orchidea-zapis-windows` | predtým `zapis-obrazu-windows-x64` |
| aktualizácia systému krabičiek (medzi úlohami CI) | `orchidea-aktualizacia-aarch64` | predtým `aktualizacia-klic-aarch64` |

Vydania, ktoré sťahujú krabičky a zberač meraní samy, ostávajú pod pôvodnými značkami a menami súborov
(`aktualizacia-klic` s `aktualizacia-klic-aarch64.tar.gz`, `aktualizacia-zberac` s
`aktualizacia-zberac-windows.tar.gz`) – inak by ich krabičky v domácnostiach nenašli.

## Kópie repozitára

- hlavné miesto: GitHub `tarzanislav/orchidea`
- zrkadlo: Codeberg `tarzanislav/orchidea` (automatická kópia pri každej zmene)

## English

ORCHIDEA is a free and peaceful integrated suite for professional work with images, photos, painting, vector,
layout, video, audio, music, motion and discs, built on its own original code. Licensed under Apache-2.0 and
guided by the [Peace Charter](PEACE-CHARTER.md).
