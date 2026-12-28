# Skúšobné vzory šifrovania pre výmenu cez web

`sifrovanie.json` je zmluva medzi ORCHIDEOU, Večernicou a službou „výmena“ (Prometeum). Všetky tajomstvá, mená
a nonce sú vymyslené a verejné, **na skutočné údaje sa nikdy nesmú použiť**. Licencia Apache-2.0.

Hodnoty `tajomstvo`, `sifra`, `domacnost`, `pristup`, `aad`, `nonce`, `znacka` a `*_sha256` sú šestnástkovo. `meno`
a `obal` sú base64url bez `=`.

| Časť | Čo má program urobiť | Kto |
|---|---|---|
| `odvodenie` | z tajomstva vypočítať kód, tri kľúče, hlavičku a odtlačok prístupu | programy; služba odtlačok (`SHA-256` z 32 bajtov `pristup`) |
| `kod_prijat` | z opísaného kódu dostať uvedené tajomstvo | programy |
| `kod_odmietnut` | kód odmietnuť | programy |
| `obaly_prijate` | z obsahu vytvoriť presne taký obal a naspäť ho otvoriť | programy |
| `obaly_odmietnute` | obal odmietnuť | programy |
| `postupnost` | rozhodnúť, čo s ďalším stavom toho istého záznamu | programy |
| `sluzba` | prijať alebo odmietnuť tvar hlavičky `Authorization`, mena, hlavičky `Poradie` a veľkosť | programy aj služba |
| `zapisy` | spracovať zápisy postupne: `prijat` alebo `odmietnut` a poradie, ktoré je potom uložené | služba |

- **Dlhý obsah** (vzor `strop`) je opísaný: `zaciatok`, potom `opakuj` zopakované `pocet`-krát, potom `koniec`. Namiesto
  obalu je uvedený jeho SHA-256.
- **Dôvod odmietnutia:** `tvar` = nedá sa prečítať (začiatok, dĺžka, base64url), `znacka` = zmenený obal, iné meno,
  poradie alebo domácnosť, `obsah` = značka sedí, ale vnútri nie je objekt JSON s poľom `format` doplnený medzerami.
- **Služba nešifruje ani nedešifruje.** Na jej skúšky stačí `odvodenie` (hlavička a odtlačok), `sluzba` a `zapisy`.
  Zápisy sú z dvoch domácností, začína sa s prázdnym úložiskom.
- **Obal ako text aj ako bajty:** `obal` je text, `obal_bajtov` a `obal_sha256` platia pre bajty po dekódovaní. Vzory
  sa teda dajú použiť pri oboch spôsoboch ukladania.
- **Prísne base64url:** nevyužité bity posledného znaku musia byť nulové. Bez toho by jeden obal aj jedno meno mali
  viac zápisov (vzor `druhy-zapis`).
- **Postupnosť:** `novy` = prijať a zapamätať si, `rovnaky` = nič, `starsi` = nechať si svoj novší, `odmietnut` =
  neprijať. Pole `zariadenie` smie pribudnúť, známe sa nesmie zmeniť ani stratiť.
- V zlých obaloch sa nonce zámerne opakuje, aby sa dali porovnať. Program ho pri každom šifrovaní berie nový a náhodný.

**Kontrola bez kódu ORCHIDEY:** `node nastroje/over_vzory_vymeny.mjs [cesta k sifrovanie.json]` – používa len Web Crypto,
teda to isté rozhranie, aké má prehliadač aj Cloudflare Workers.

**Nové vytvorenie:** `cargo run -p orchidea-vymena --example vzory > sifrovanie.json`.
