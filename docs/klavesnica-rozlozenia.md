# Rozloženie fyzickej klávesnice (H414) – slovenské, české, anglické

**Čo to je:** vrstva prekladu klávesov pre USB klávesnicu pripojenú ku krabičke (RPi aj X96). Klávesnica posiela
kódy klávesov jadra Linux (evdev, udalosti `EV_KEY`); vrstva ich podľa zvoleného rozloženia preloží na
**napísaný znak** alebo **akciu**.

**Kde je:** balík `orchidea-lokalizacia`, modul `klavesnica` (`lokalizacia/src/klavesnica/`). Balík už používa
KLÍČ (správca systému, ktorý číta evdev) aj obrazovka TV (`tv`), takže netreba novú závislosť. Vlastný kód bez
cudzích knižníc a bez `unsafe`; tabuľky sú napísané podľa verejných opisov rozložení (slovenská norma
rozloženia STN 01 7020, česká ČSN 36 9050, bežné americké rozloženie) – nič nie je prevzaté zo súborov iných
projektov.

## Čo vie

| Rozloženie | Rad číslic (bez Shiftu) | Ďalšie písmená | Mŕtve klávesy |
|---|---|---|---|
| **slovenské QWERTZ** (`sk`) | `+ ľ š č ť ž ý á í é` | `ú ä ô ň`, `§` | ´ a ˇ (kláves vpravo od `=`), cez AltGr ¨ ^ ° ˘ ˛ ˙ ˝ ¸ |
| **české QWERTZ** (`cz`) | `+ ě š č ř ž ý á í é` | `ú ů`, `§`, `)` | ´ a ˇ, ¨ (kláves nad Enter), cez AltGr ako SK |
| **anglické US QWERTY** (`en`) | `1 2 3 4 5 6 7 8 9 0` | – | žiadne |

- **Shift** – veľké písmená; na rade číslic SK/CZ číslice.
- **Caps Lock** – veľké písmená; na rade číslic SK/CZ veľké `Ľ Š Č …` (Shift tam dá číslicu); Caps Lock + Shift
  na písmene = malé písmeno.
- **AltGr** (pravý Alt; na klávesnici bez neho ľavý Ctrl + ľavý Alt) – `@` (V), `{ }` (B, N), `[ ]` (F, G),
  `\ |` (Q, W), `€` (E), `#` (X), `&` (C), `< >` (čiarka, bodka), `$` (ô/ů), `~` (1), `` ` `` (7); na
  slovenskej klávesnici apostrof `'` = AltGr + P, na českej Shift + kláves nad Enter.
- **Mŕtve klávesy:** znamienko + písmeno = zložený znak (ˇ + c = č, ´ + a = á, ˇ + L = Ľ); znamienko + medzera =
  samotné znamienko; znamienko + iný znak = oba znaky (´ + 1 = ´1); to isté znamienko dvakrát = znamienko.
  Backspace alebo Esc čakajúce znamienko len zruší.
- **Akcie:** Backspace, Delete, Enter (aj na klávesnici čísel), Esc, Tab, Shift + Tab, šípky, Home, End,
  Page Up / Page Down.
- **Klávesnica čísel:** číslice a `/ * - +`; desatinný kláves dá čiarku (SK, CZ) alebo bodku (EN).
- **Prepnutie rozloženia:** **ľavý Alt + ľavý Shift** → ďalšie rozloženie zo zoznamu povolených (dookola).
- Ctrl + písmeno a ľavý Alt + písmeno nepíšu (skratky – zatiaľ žiadne).

Skúšky (`cargo test -p orchidea-lokalizacia klavesnica`) prejdú celý rad písmen a číslic každého rozloženia,
Shift, Caps Lock, každé znamienko so všetkými písmenami (malé aj veľké), AltGr, prepínanie a overia, že každé
rozloženie napíše celú svoju abecedu a všetky tlačiteľné znaky ASCII.

## Rozhranie (pre pripojenie)

```rust
use orchidea_lokalizacia::klavesnica::{Klavesnica, Rozlozenie, Udalost, Akcia};

let mut kl = Klavesnica::new(&Rozlozenie::predvolene(jazyk)); // SK → [sk, en], CZ → [cz, en], EN → [en]
// pre každú udalosť EV_KEY (kód, hodnota 0/1/2) z /dev/input/event*:
match kl.spracuj(kod, hodnota) {
    Some(Udalost::Znak(c)) => { /* vložiť znak do poľa */ }
    Some(Udalost::DvaZnaky(a, b)) => { /* vložiť oba */ }
    Some(Udalost::Mrtvy(m)) => { /* nepovinné: ukázať m.znak() ako nápovedu pri kurzore */ }
    Some(Udalost::Akcia(a)) => { /* Backspace, Enter, šípky … */ }
    Some(Udalost::PrepniRozlozenie(r)) => { /* uložiť r, krátko ukázať r.skratka() */ }
    None => {}
}
```

Ďalšie: `kl.rozlozenie()`, `kl.nastav_rozlozenie(r)`, `kl.dalsie_rozlozenie()`, `kl.caps_lock()`,
`kl.cakajuci_mrtvy()`, `kl.zrus()` (odpojenie klávesnice / strata zamerania), `Rozlozenie::klaves(kod)`
(úrovne klávesu – na popisy), `Mrtvy::zloz(c)` (to isté skladanie pre obrazovkovú klávesnicu),
`Rozlozenie::zoznam_z_textu("sk,en")` a `zoznam_na_text` (nastavenie), `nazov(jazyk)` a `skratka()`.

## Návrh ďalšieho kroku (pripojenie – úloha pre koordinátora / H411; urobené v H420, pozri nižšie)

1. **KLÍČ (správca systému):** pri čítaní evdev klávesnice (nie diaľkového ovládača) držať jednu `Klavesnica`
   na zariadenie; keď je zameranie v poli s textom, `Udalost::Znak` / `DvaZnaky` poslať obrazovke ako
   `Kluc::Znak(c)` (už existuje v `tv/src/udalosti.rs`), `Akcia::Backspace` ako `Kluc::Zmaz`, šípky, Enter,
   Esc, Home/End ako doterajšie klávesy (`Hore`, `Ok`, `Spat`, `Zaciatok`, `Koniec` …). Mimo poľa s textom
   ostáva doterajšia navigácia.
2. **Nastavenie „Rozloženie klávesnice“** (Nastavenia → Jazyk): zoznam povolených rozložení so zaškrtnutím
   a poradím, na karte riadok `klavesnica=sk,en` (prvé = predvolené). Ak riadok chýba, použije sa
   `Rozlozenie::predvolene(jazyk)`. Pri zmene jazyka prostredia sa zoznam nemení, ak ho používateľ nastavil.
3. **Obrazovková klávesnica (H411):** kláves **🌐** prepne na ďalšie rozloženie (`dalsie_rozlozenie`), na
   **medzerníku** skratka jazyka (`SK`, `CZ`, `EN`) – rovnaký stav ako fyzická klávesnica, aby sa nerozchádzali.
   Popisy klávesov sa dajú zobraziť z `Rozlozenie::klaves(kod)`, mŕtve klávesy skladať cez `Mrtvy::zloz`.
   Dlhé podržanie písmena na obrazovkovej klávesnici (ponuka á ä …) je samostatná vec obrazovkovej klávesnice.
4. Krátke ohlásenie po prepnutí (Alt + Shift): na 1 s skratka rozloženia v rohu poľa.

## Pripojenie (H420 – hotové)

- **KLÍČ** (`sys::DavkaVstupu`) sleduje zo všetkých udalostí `EV_KEY` (stlačenie aj pustenie) stav modifikátorov
  a Caps Locku (`Modifikatory` – jeden bajt: ľavý/pravý Shift, ľavý/pravý Ctrl, ľavý Alt, AltGr, Caps Lock) a
  posiela ho Domovu **s každým stlačením**: riadok `KLAVES <kód> <stav>` (bez modifikátorov ako doteraz
  `KLAVES <kód>`). Stav je ten **pred** stlačením. Keďže ide v správe, nezasekne sa (Shift pustený na inej
  obrazovke alebo počas kreslenia) a poradie stlačení a pustení v jednej dávke ostane správne. Starší spôsob
  (KLÍČ pred znakom zopakoval Shift) je preč.
- **Domov** pri písaní do poľa (`VstupZnakov::klaves`) zavolá `Klavesnica::stlac(kód, stav)` – nastaví
  modifikátory a spracuje stlačenie. Znak → `Kluc::Znak`, Backspace → `Kluc::Zmaz`, Enter → OK, Esc → Späť, šípky,
  Home/End, Page Up/Down; mŕtvy kláves čaká (nič sa nenapíše); ľavý Alt + ľavý Shift → `Kluc::Rozlozenie`
  (obrazovková klávesnica sa prekreslí). Desatinný kláves klávesnice čísel píše vždy bodku (adresy IP). Tlačidlá
  ovládača IR (Späť, OK, číslice ako v SMS) a klávesy mimo poľa ostali bez zmeny; skok na písmeno v zoznamoch
  berie písmeno zo zvoleného rozloženia (Z/Y na SK a CZ).
- **Spoločný stav** – `orchidea_tv::klavesnica` (vo vlákne Domova): povolené rozloženia a aktívne. Fyzická klávesnica
  (Alt + Shift) aj obrazovková (kláves 🌐) prepínajú to isté.
- **Nastavenia → Jazyk a oblasť → Rozloženie klávesnice:** Slovenské + anglické, České + anglické, Anglické,
  Slovenské, České, Slovenské + české + anglické, České + slovenské + anglické (zoznam z karty, ktorý medzi nimi
  nie je, sa ukáže ako ďalšia voľba). Bez voľby podľa jazyka rozhrania (sk → SK, EN; cs → CZ, EN; en → EN). Na
  karte riadok `klavesnica=sk,en` v slote nastavení `DOMOV/nastavenia-1|2` (dva sloty s CRC – rovnaký zápis ako
  ostatné voľby TV). Platí hneď.
- **Obrazovková klávesnica Kinovne (Hľadať):** v dolnom rade kláves **🌐** (vlastná kresba zemegule) – ďalšie
  rozloženie; medzerník (2 stĺpce) ukazuje skratku **SK / CZ / EN**; písmená QWERTZ pri SK a CZ, QWERTY pri EN.
- **Zadanie textu** (`tv::zadanie` – mená zoznamov, hľadanie staníc a filmov IPTV, doplnky): textová klávesnica
  QWERTZ/QWERTY podľa zvoleného rozloženia (Z a Y vymenené); adresa ostáva QWERTY. Celá klávesnica Kinovne
  (diakritika „áč“, 🌐) tam zatiaľ nie je – iné rozloženie panelu (5 radov, kláves Hotovo), samostatná úloha.

## Overiť na skutočnej klávesnici (hypotézy, nie merania)

- Polohy symbolov s AltGr sa medzi systémami trochu líšia; tabuľka je podľa najbežnejšieho opisu. Ak vlastník
  na svojej klávesnici nájde iné miesto (napr. `'`, `<`, `*`), stačí zmeniť riadok v `tabulky.rs`.
- Klávesnice bez 102. klávesu (vľavo od Y) – symboly `& *` (SK), `\ |` (CZ) sú aj cez AltGr.
