# ORCHIDEA – sťahovač IPTV pre Windows (návod)

Program stiahne z tvojej služby IPTV (účet **Xtream Codes**) **filmy**, **diely seriálov** a **relácie z archívu
TV** do súborov vo tvojom počítači. Ovláda sa len **číslom a klávesom Enter**.

## 1. Kde nájdeš program

- Súbor **`orchidea-stahovac.exe`** je vo vydaní projektu na GitHube v súbore
  **`orchidea-stahovac-windows.zip`** (vydanie *aktualizacia-zberac*):
  <https://github.com/tarzanislav/orchidea/releases/tag/aktualizacia-zberac>
- ZIP rozbaľ napríklad do priečinka `Dokumenty\ORCHIDEA`. V priečinku `stahovac-windows-x86_64` je
  `orchidea-stahovac.exe`, tento návod (`NAVOD.md`) a `verzia.txt`.
- Windows môže pri prvom spustení ukázať modré okno „Systém Windows ochránil počítač“ – klikni
  **Ďalšie informácie → Spustiť aj tak** (program nie je podpísaný certifikátom).

## 2. Prvé spustenie

1. Dvojklik na **`orchidea-stahovac.exe`** – otvorí sa čierne okno (konzola).
2. Program sa opýta:
   - **adresu servera** – tak, ako ti ju dal poskytovateľ (napríklad `http://server:8080`),
   - **meno**,
   - **heslo** – pri písaní sa **nezobrazuje** (je to tak správne), na konci stlač Enter.
3. Program overí účet a napíše **„Účet je aktívny do …“**.
4. Údaje sa uložia **zašifrované** (Windows ich vie rozšifrovať len pre teba, na tomto počítači). Nabudúce sa už
   nepýta.

## 3. Hlavná ponuka

```
1  Filmy
2  Seriály
3  Archív TV
4  Hľadať
5  Rozpracované sťahovania (pokračovať)
6  Nastavenia
0  Koniec
```

V každom zozname: **číslo + Enter** = vybrať, **Enter** = ďalšia strana (po 20), **-** = predošlá strana,
**písmená + Enter** = hľadať v zozname (napríklad `noc`), **\*** = zrušiť hľadanie, **0** = späť.

## 4. Ako stiahnuť film

1. **1 Filmy** → vyber **kategóriu** → vyber **film**.
2. Zobrazí sa rok, dĺžka a jazyky zvuku (ak ich služba uvádza) a meno súboru.
3. **1 Stiahnuť**. Riadok ukazuje percentá, MB, rýchlosť a koľko ešte zostáva.
4. Na konci program napíše, **kde je súbor**, aké má **zvukové stopy a titulky** a ktoré stopy preskočil.

**Seriál:** 2 Seriály → kategória → seriál → séria → diel. Písmeno **V** + Enter stiahne **celú sériu** – diel po
dieli (nikdy naraz, služba dovolí len jedno spojenie).

## 5. Ako stiahnuť reláciu z archívu TV

1. **3 Archív TV** – ukážu sa len stanice, ktoré majú archív (pri stanici je počet dní).
2. Vyber **deň** (dnes, včera, …) a potom **reláciu** (čas a názov).
3. Program ukáže, odkiaľ pokiaľ sa bude nahrávať: o niekoľko minút **skôr** a **dlhšie** (program EPG nie je
   presný) a výsledok sa **oreže** na čas relácie. **1 Stiahnuť**.
4. Relácia, ktorá **ešte beží**, sa dá stiahnuť až po jej konci; staršia ako archív stanice už nie.

## 6. Kde sú súbory

- Filmy a relácie: **`Videá\ORCHIDEA`** (presne `%USERPROFILE%\Videos\ORCHIDEA`). Zmeniť: **6 Nastavenia → 1**.
- Relácie a filmy sa uložia ako **MKV** so všetkými zvukovými stopami a titulkami – aj tie, ktoré server dáva ako
  MPEG-TS, MKV alebo MP4 (prebalia sa bez prekódovania). Stopy dostanú zrozumiteľné mená (napr. „Slovenčina –
  AC-3 5.1“) a dlhšie záznamy kapitoly každých 5 minút. Iné formáty (napr. AVI) sa uložia **bez zmeny**.
- Nastavenia programu, denník a zoznamy: `%APPDATA%\ORCHIDEA\STAHOVAC` (do Prieskumníka napíš
  `%APPDATA%\ORCHIDEA\STAHOVAC` a Enter). Súbor `ucet.bin` je zašifrovaný účet.

## 7. Prerušenie a pokračovanie

- **Ctrl+C** počas sťahovania sťahovanie **zastaví** – stiahnutá časť ostane.
- Pokračovať: **5 Rozpracované sťahovania** → vyber položku → **1 Pokračovať**. Pokračuje sa tam, kde sa skončilo.
- Rovnako po výpadku internetu alebo po zatvorení okna.

## 8. Šetrnosť k serveru

- Program má na server **vždy len jedno spojenie** – počas sťahovania nepozeraj tú istú službu na televízore
  (služba by jedno z nich odmietla).
- Zoznamy (kategórie, filmy, seriály, stanice, program) si program pamätá **12 hodín**. Ak na serveri pribudlo
  niečo nové: **6 Nastavenia → 5 Obnoviť zoznamy zo servera teraz**.

## 9. Čo robiť pri chybe

| Program napíše | Čo urobiť |
|---|---|
| Server odmietol prihlásenie | Skontroluj adresu, meno a heslo: **6 Nastavenia → 6 Zmeniť účet**. Over, či predplatné platí. |
| Spojenie so serverom zlyhalo | Skontroluj internet, skús o chvíľu znova. |
| Pozor: účet sa práve používa inde | Zastav prehrávanie na televízore alebo v inom prehrávači. |
| Sieť zlyhala aj po niekoľkých pokusoch | Skús neskôr cez **5 Rozpracované sťahovania**. |
| Súbor s týmto menom už existuje | Súbor je už stiahnutý – ak ho chceš znova, presuň ho alebo zmaž. |
| Zápis na disk zlyhal | Uvoľni miesto na disku alebo zmeň priečinok v Nastaveniach. |
| Obsah sa nedá uložiť | Server posiela formát, ktorý program ešte nevie – napíš vláknu A. |

Ak niečo nejde: pošli vláknu A **súbor `dennik.txt`** z `%APPDATA%\ORCHIDEA\STAHOVAC`. Sú v ňom len technické
údaje (druh, stav, počet bajtov a stôp) – **žiadne názvy, adresy ani heslá**.
