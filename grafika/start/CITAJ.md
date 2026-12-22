# Štartovací obrázok ORCHIDEA (H374)

Obrázok, ktorý krabička ukáže hneď po zapnutí, aby domácnosť videla, že sa zapína a nejde o chybu.
Tmavé pozadie (nesvieti v tmavej izbe), kvet orchidey Phalaenopsis, nápis **ORCHIDEA**, pod ním voľné miesto
pre jeden riadok textu a tenký pás priebehu – tie kreslí program (KLÍČ) v jazyku krabičky.

Všetko je **pôvodná grafika projektu** – kvet aj písmená nápisu sú krivky počítané v `kvet.py`
(žiadne cudzie obrázky ani písma).

## Súbory

| súbor | čo je |
|---|---|
| `kvet.py` | generátor SVG (len štandardná knižnica Pythonu): `python3 kvet.py <priečinok>` |
| `orchidea-1-fialova.svg` | jeden veľký realistický fialový kvet, žilkovanie, mäkké svetlo |
| `orchidea-2-vetvicka.svg` | realistická oblúková stonka s tromi bielymi kvetmi, púčikmi a dvoma listami |
| `orchidea-3-stylizovana.svg` | štylizovaný priesvitný kvet so svetlými obrysmi vo farbe témy (akcent `#A77BFF`) |
| `orchidea-4-nocna.svg` | „Nočná orchidea v hlbokom modrom tichu“ – tmavomodré pozadie, tenká stonka s tromi bielymi kvetmi (stredný najväčší) a dvoma púčikmi, mätovozelený široko rozostúpený nápis (H374b) |

Vlastník vyberie jeden variant; SVG sa nemenia ručne – mení sa `kvet.py` a SVG sa vygenerujú znova.

## Miesto pre program (body pri 1920 × 1080, pri 1280 × 720 všetko × 2/3)

| prvok | poloha | odporúčaná farba |
|---|---|---|
| nápis ORCHIDEA (v obrázku) | účiar y = 786, výška písmen 64 | – |
| riadok textu („Pripravujem krabičku…“, „Štartuje…“) | stred y = 872, vodorovne na stred, výška písma ~34 | `#B8AEC8` |
| pás priebehu | y = 932, šírka 560, výška 6, na stred, zaoblený | podklad `#2A2534`, priebeh `#A77BFF` (akcent témy); variant 4: podklad `#18282C`, priebeh `#9EE6B0`, text `#AAC0CC` |

V obdĺžniku x 660 – 1260, y 830 – 960 je vo všetkých štyroch variantoch len tmavé pozadie (jas bodov 10 – 29
z 255, overené po vykreslení), takže program môže riadok textu a pás prekresliť
bez toho, aby poznal obsah obrázka (prekreslí obdĺžnik farbou pozadia z rovnakého miesta obrázka, alebo si
pred kreslením textu odloží pôvodné riadky obrázka). Chladný systém: obrázok sa nakreslí **raz**, potom sa
najviac raz za sekundu prekreslí len pás (bez animácie).

## Súbor pre krabičku – odporúčanie

**PNG 1920 × 1080, RGB 8 bitov, bez priehľadnosti**, meno `start.png`.

- KLÍČ už má vlastný čítač PNG (`orchidea_formaty::png::citaj`) a zmenšovanie (`orchidea_formaty::zmensenie`) –
  netreba nový formát ani kód na rozbaľovanie.
- Vlastné RLE (opakovanie rovnakých bodov) sa sem nehodí: obrázok má jemné prechody, takže rovnaké body
  za sebou takmer nie sú a RLE by bolo väčšie ako surový obraz (1920 × 1080 × 2 B = 4 MB v RGB565). PNG má
  250 – 500 kB.
- Ak je režim obrazovky 1280 × 720 (alebo iný), KLÍČ obrázok raz zmenší `zmensenie::vmesti` (alebo sa pribalí
  aj `start-720.png`). Prevod do RGB565 / XRGB8888 robí KLÍČ ako pri každom inom kreslení (`FormatBodu::preved`).
- **Jeden vymeniteľný súbor:** zobrazovanie nezávisí od obsahu obrázka (len od miesta pre text a pás vyššie),
  takže sa dá kedykoľvek nahradiť iným návrhom s rovnakým rozložením – stačí vymeniť `start.png`.
  Keď súbor chýba alebo je poškodený, KLÍČ ukáže doterajšiu obrazovku (tmavé pozadie a text).

## Ako sa vyrobí `start.png`

```
python3 grafika/start/kvet.py /tmp/start              # SVG zo zdroja
rsvg-convert -w 1920 -h 1080 /tmp/start/orchidea-1-fialova.svg -o start.png
rsvg-convert -w 1280 -h 720  /tmp/start/orchidea-1-fialova.svg -o start-720.png
```

`rsvg-convert` (alebo iný prevodník SVG) je len nástroj v pracovnom prostredí na vykreslenie – do repozitára
ani do systému krabičky sa z neho nič nedostane; výsledok je náš obrázok. Hotový `start.png` sa do repozitára
pridá až po výbere variantu vlastníkom.

## Zvolený štartovací obrázok (22. 12. 2026)

`start.png` (1920×1080, PNG RGB) je štartovací obrázok krabičiek. Predlohu „Nočná orchidea v hlbokom modrom
tichu“ vytvoril vlastník projektu nástrojom na tvorbu obrázkov a 22. 12. 2026 dal súhlas na jej uloženie do
repozitára a použitie pri štarte krabičky. Vlákno A ju len zväčšilo na 1920×1080 (pomer strán zachovaný, orez
okrajov pod 1 bod). Miesto pre text a pás priebehu (x 660–1260, y 830–960) je tmavé (jas 1–5/255, zmerané).
Farby pre program: text `#AAC0CC`, pás podklad `#18282C`, priebeh `#9EE6B0` (ako variant 4).
