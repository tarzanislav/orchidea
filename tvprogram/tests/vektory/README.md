# Skúšobné vzory Večernice

Súbory `*.json` (okrem `zdroj.json`) sú **nezmenené** skúšobné vzory z vlastníkovho projektu Večernica
(`03-data/vektory`, commit v `zdroj.json`), licencia **Apache-2.0**. Sú to len dáta – vstupy a presné výsledky
jadra Večernice s vymyslenými stanicami (Javor, Vltava, Kinosál …) a reláciami. ORCHIDEA ich používa ako zmluvu:
vlastné jadro v Ruste (`tvprogram/src`) musí dať rovnaké výsledky. Do skúšok sa načítajú cez `include_str!`.
Nemeniť – `nastroje/kontrola_zdrojov.py` overuje SHA-256 každého súboru.

**Veľké vzory `velky-program.json` a `velky-vysledky.json` tu nie sú:** dve vymyslené stanice v nich majú mená
zhodné so skutočnými stanicami, ktoré do repozitára ORCHIDEA nepatria. Skúška `vektory_velke.rs` ich číta
z priečinka v premennej `VECERNICA_VEKTORY` (klon Večernice `03-data/vektory`); bez nej sa preskočí.
