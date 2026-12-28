# Čitatelia verejných stránok staníc

Program staníc, ktorý ORCHIDEA ukáže aj bez IPTV. Každý čitateľ pozná stránku jednej stanice a vyberie z nej čas,
názov a krátky opis. Stránku stiahne program divákovi do jeho počítača, raz za deň. **Stiahnutý program do
repozitára nepatrí.** Čítajú sa len stránky, ktorým to pravidlá pre roboty ani podmienky stanice nezakazujú.

**Pôvod:** projekt [Večernica](https://github.com/tarzanislav/vecernica) toho istého autora, licencia Apache-2.0.
Súbory v `03-data` a `04-jadro` okrem `04-jadro/src/program/stanice.ts` sú prevzaté bez zmeny a ručne sa nemenia:

    python3 nastroje/vecernica.py cesta/k/vecernica

`04-jadro/src/program/stanice.ts` je napísaný pre ORCHIDEU. Trvalé označenie stanice doplní motor.
