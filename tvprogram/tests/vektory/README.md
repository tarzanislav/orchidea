# Skúšobné vzory Večernice

Súbory `*.json` (okrem `zdroj.json`) sú **nezmenené** skúšobné vzory z vlastníkovho projektu Večernica
(`03-data/vektory`, **verzia vzorov 2** – pracovná verzia balíka podkladov z 27. 12. 2026; pôvod v `zdroj.json`),
licencia **Apache-2.0**. Sú to len dáta – vstupy a presné výsledky jadra Večernice **len s vymyslenými stanicami**
(Javor, Dolina, Čajka, Lipka, Breza 7 …) a reláciami. ORCHIDEA ich používa ako zmluvu: vlastné jadro v Ruste
(`tvprogram/src`) musí dať rovnaké výsledky. Do skúšok sa načítajú cez `include_str!` – aj veľké vzory
`velky-program.json` a `velky-vysledky.json`. Nemeniť – `nastroje/kontrola_zdrojov.py` overuje SHA-256 každého súboru.
Skutočný katalóg staníc (`stanice.json`) do repozitára **nepatrí** – zariadenie si ho načíta za behu.
