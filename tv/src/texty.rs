//! Katalóg textov obrazovky TV – čeština (predvolená), slovenčina, angličtina – v tvare rozhrania **R9**
//! (`rozhrania.md`, dohodnuté s A 29. 11. 2026): kľúč = malé písmená bez diakritiky, úseky oddelené bodkou, prvý úsek
//! = obrazovka (`domov.aplikacie`, `pocasie.prve_spustenie.kraj`); `text(Jazyk, kľúč)`, s parametrami
//! `text_s(Jazyk, kľúč, &[("meno", hodnota)])`.
//!
//! `Jazyk`, dátum a čas sú z balíka `orchidea-lokalizacia` (A16); katalóg textov obrazoviek je zatiaľ tu (presun do
//! balíka urobí C neskôr – bude to len zmena cesty). V kreslení sa texty nepíšu napevno, len kľúče; skúška overí, že
//! každý kľúč použitý v kóde balíka je v katalógu vo všetkých troch jazykoch.

use crate::udalosti::{Datum, Meniny};
use orchidea_vzhlad::ikony_aplikacii::Aplikacia;
use orchidea_vzhlad::prvky_tv::StavPocasia;

/// Jazyk prostredia z balíka `orchidea-lokalizacia` (R9; predvolená čeština – vlastník 28. 11. 2026, 15:56).
pub use orchidea_lokalizacia::Jazyk;

/// Katalóg: kľúč, čeština, slovenčina, angličtina.
const KATALOG: &[(&str, &str, &str, &str)] = &[
    // domovská obrazovka TV
    ("domov.aplikacie", "Aplikace", "Aplikácie", "Apps"),
    ("domov.pokracovat", "Pokračovat ve sledování", "Pokračovať v pozeraní", "Continue watching"),
    // H394: rad Domova – novo pridané filmy aj seriály (vlastník 23. 12. 21:40)
    ("domov.novinky", "Nově přidané", "Novo pridané", "Recently added"),
    // H394: prázdny panel Pokračovať (Mozaika) – nič rozpozerané ani novo pridané (server médií nespárovaný)
    (
        "domov.pokracovat_prazdne",
        "Zde se zobrazí rozkoukané a nově přidané filmy a seriály.",
        "Tu sa ukážu rozpozerané a novo pridané filmy a seriály.",
        "Films and series you are watching and new arrivals will appear here.",
    ),
    ("domov.zdroje", "Zdroje", "Zdroje", "Sources"),
    ("domov.system", "Systém", "Systém", "System"),
    ("domov.pridat_modul", "Přidat modul", "Pridať modul", "Add module"),
    ("domov.vypnut_otazka", "Vypnout televizor?", "Vypnúť televízor?", "Turn off the TV?"),
    (
        "domov.vypnut_popis",
        "Obraz se vypne a televizor přejde do pohotovosti. Zapnete ho ovladačem.",
        "Obraz sa vypne a televízor prejde do pohotovosti. Zapnete ho ovládačom.",
        "The picture turns off and the TV goes to standby. Turn it on with the remote.",
    ),
    ("domov.vypnut_ano", "Vypnout", "Vypnúť", "Turn off"),
    ("domov.vypnut_nie", "Zrušit", "Zrušiť", "Cancel"),
    ("domov.meniny", "Svátek: {mena}", "Meniny: {mena}", "Name day: {mena}"),
    // H174: pozdravy vianočného vzhľadu (riadok menín)
    ("sviatok.vianoce", "Veselé Vánoce", "Veselé Vianoce", "Merry Christmas"),
    ("sviatok.novy_rok", "Šťastný nový rok", "Šťastný nový rok", "Happy New Year"),
    ("sviatok.traja_krali", "Tři králové", "Traja králi", "Epiphany"),
    // H201: pozdravy sviatkov (riadok menín, len vo výzdobe sviatku)
    ("sviatok.valentin", "Šťastného Valentýna", "Šťastného Valentína", "Valentine's Day"),
    ("sviatok.mdz", "Den žen", "Deň žien", "Women's Day"),
    ("sviatok.velka_noc", "Veselé Velikonoce", "Veselú Veľkú noc", "Happy Easter"),
    // dátum na Domove (bez roka)
    // mesiac v druhom páde (po čísle dňa)
    // aplikácie a položky Domova
    ("aplikacia.lyra", "LÝRA", "LÝRA", "LÝRA"),
    ("aplikacia.ziva_tv", "Živá TV", "Živá TV", "Live TV"),
    // H161 (vlastník 9. 12. 14:42): podnázov dlaždice Živá TV – druhý riadok pod menom, keď sa zmestí
    ("aplikacia.ziva_tv_podnazov", "IPTV", "IPTV", "IPTV"),
    ("aplikacia.fotografie", "Fotografie", "Fotografie", "Photos"),
    ("aplikacia.subory", "Soubory", "Súbory", "Files"),
    ("aplikacia.web", "Web", "Web", "Web"),
    ("aplikacia.server_medii", "Kinovna", "Kinovna", "Kinovna"),
    ("aplikacia.doplnok", "Doplněk", "Doplnok", "Add-on"),
    // H34 (A): filmy a seriály z doplnkov LÝRY – vstup do prehľadu katalógov z Domova
    ("aplikacia.filmy_serialy", "Filmy a seriály", "Filmy a seriály", "Movies & TV"),
    ("aplikacia.nastavenia", "Nastavení", "Nastavenia", "Settings"),
    ("aplikacia.stav_krabicky", "Stav krabičky", "Stav krabičky", "Box status"),
    ("aplikacia.aktualizacie", "Aktualizace", "Aktualizácie", "Updates"),
    // H242 (vlastník 12. 12. 11:07): „USB zariadenie“ – cez USB aj pevný disk, nielen kľúč (kľúč textu ostáva)
    ("aplikacia.usb_kluc", "USB zařízení", "USB zariadenie", "USB device"),
    // H242: keď sa celý popis v paneli Zdroje nezmestí (veľké písmo, malý televízor)
    ("aplikacia.usb_kluc_kratko", "USB", "USB", "USB"),
    // H409: krátke meno, keď sa celé na Domove nezmestí (panel Systém, Aplikácie) – ikona hovorí zvyšok
    ("aplikacia.stav_krabicky_kratko", "Stav", "Stav", "Status"),
    ("aplikacia.karta", "Karta", "Karta", "SD card"),
    ("aplikacia.domaca_siet", "Domácí síť", "Domáca sieť", "Network"),
    ("aplikacia.stiahnute", "Staženo", "Stiahnuté", "Downloads"),
    // H410: ikona Zdroje v Aplikáciách Domova (podmenu so zdrojmi)
    ("aplikacia.zdroje", "Zdroje", "Zdroje", "Sources"),
    ("aplikacia.vypnut", "Vypnout", "Vypnúť", "Power off"),
    ("aplikacia.vsetky", "Všechny", "Všetky", "All apps"),
    // počasie
    ("pocasie.nadpis", "Počasí", "Počasie", "Weather"),
    (
        "pocasie.nastavit",
        "nastaví se výběrem místa",
        "nastaví sa výberom miesta",
        "set up by choosing a place",
    ),
    ("pocasie.caka", "Čekám na údaje…", "Čakám na údaje…", "Waiting for data…"),
    // H238 (vlastník 12. 12. 11:14): bohatšie počasie na Domove – pocitová teplota, vietor, zrážky
    ("pocasie.pocitovo", "pocitově {t}", "pocitovo {t}", "feels like {t}"),
    ("pocasie.vietor", "vítr {v} km/h", "vietor {v} km/h", "wind {v} km/h"),
    // zrážky za modrou kvapkou (H238 – bez slova, riadok sa zmestí aj na 43″)
    ("pocasie.zrazky", "{mm} mm", "{mm} mm", "{mm} mm"),
    (
        "pocasie.zdroj_kratko",
        "Open-Meteo.com · CC BY 4.0",
        "Open-Meteo.com · CC BY 4.0",
        "Open-Meteo.com · CC BY 4.0",
    ),
    (
        "pocasie.zdroj",
        "Data: Open-Meteo.com (CC BY 4.0)",
        "Údaje: Open-Meteo.com (CC BY 4.0)",
        "Data: Open-Meteo.com (CC BY 4.0)",
    ),
    ("pocasie.stav.jasno", "jasno", "jasno", "clear"),
    ("pocasie.stav.polojasno", "polojasno", "polojasno", "partly cloudy"),
    ("pocasie.stav.zamracene", "zataženo", "zamračené", "cloudy"),
    ("pocasie.stav.hmla", "mlha", "hmla", "fog"),
    ("pocasie.stav.dazd", "déšť", "dážď", "rain"),
    ("pocasie.stav.sneh", "sníh", "sneh", "snow"),
    ("pocasie.stav.burka", "bouřka", "búrka", "thunderstorm"),
    // H383: jemnejší popis podľa kódu WMO (ikona z 29 druhov)
    ("pocasie.ikona.takmer_jasno", "skoro jasno", "takmer jasno", "mainly clear"),
    ("pocasie.ikona.namraza_hmla", "mlha s námrazou", "hmla s námrazou", "freezing fog"),
    ("pocasie.ikona.mrholenie", "mrholení", "mrholenie", "drizzle"),
    ("pocasie.ikona.mrznuce_mrholenie", "mrznoucí mrholení", "mrznúce mrholenie", "freezing drizzle"),
    ("pocasie.ikona.silny_dazd", "silný déšť", "silný dážď", "heavy rain"),
    ("pocasie.ikona.mrznuci_dazd", "mrznoucí déšť", "mrznúci dážď", "freezing rain"),
    ("pocasie.ikona.sneh", "sněžení", "sneženie", "snow"),
    ("pocasie.ikona.silne_snezenie", "husté sněžení", "silné sneženie", "heavy snow"),
    ("pocasie.ikona.snehove_zrnka", "sněhová zrna", "snehové zrná", "snow grains"),
    ("pocasie.ikona.prehanky", "přeháňky", "prehánky", "showers"),
    ("pocasie.ikona.silne_prehanky", "silné přeháňky", "silné prehánky", "heavy showers"),
    ("pocasie.ikona.snehove_prehanky", "sněhové přeháňky", "snehové prehánky", "snow showers"),
    ("pocasie.ikona.burka_krupy", "bouřka s kroupami", "búrka s krupobitím", "thunderstorm with hail"),
    ("pocasie.dnes", "Dnes", "Dnes", "Today"),
    // okno prvého spustenia Počasia
    (
        "pocasie.prve_spustenie.sukromie",
        "Kvůli počasí krabička pošle službě Open-Meteo jen přibližnou polohu obce (asi 10 km), jednou za hodinu, bez \
         označení krabičky. Seznam obcí je v krabičce – při výběru se nic neposílá. Bez místa se počasí nezobrazí; \
         zapnout ho můžeš později v Nastavení.",
        "Pre počasie krabička pošle službe Open-Meteo len približnú polohu obce (asi 10 km), raz za hodinu, bez \
         označenia krabičky. Zoznam obcí je v krabičke – pri výbere sa nič neposiela. Bez miesta sa počasie \
         nezobrazí; zapnúť ho môžeš neskôr v Nastaveniach.",
        "For the weather, the box sends Open-Meteo only the approximate location of the municipality (about 10 km), \
         once an hour, without identifying the box. The list of municipalities is stored in the box – nothing is sent \
         while you choose. Without a place, no weather is shown; you can turn it on later in Settings.",
    ),
    ("pocasie.prve_spustenie.kraj", "Kraj", "Kraj", "Region"),
    ("pocasie.prve_spustenie.obec", "Obec", "Obec", "Municipality"),
    ("pocasie.prve_spustenie.zadat_miesto", "Zadat místo", "Zadať miesto", "Set place"),
    ("pocasie.prve_spustenie.bez_pocasia", "Bez počasí", "Bez počasia", "No weather"),
    // server médií S3 – párovanie (meno ani adresa servera sa nepíšu)
    ("s3.parovanie.nadpis", "Připojit Kinovnu", "Pripojiť Kinovnu", "Connect Kinovna"),
    (
        "s3.parovanie.navod",
        "Na telefonu nebo na webu Kinovny zadejte tento kód. Heslo na televizoru psát nemusíte.",
        "V telefóne alebo na webe Kinovne zadajte tento kód. Heslo na televízore písať nemusíte.",
        "Enter this code on your phone or on the Kinovna website. No password needed on the TV.",
    ),
    (
        "s3.parovanie.plati_min",
        "Kód platí ještě {min} min",
        "Kód platí ešte {min} min",
        "Code valid for {min} more min",
    ),
    (
        "s3.parovanie.plati_menej",
        "Kód platí méně než minutu",
        "Kód platí menej ako minútu",
        "Code valid for less than a minute",
    ),
    ("s3.parovanie.caka", "Čekám na potvrzení…", "Čakám na potvrdenie…", "Waiting for confirmation…"),
    // H193: titulky súborom od servera ešte neprišli (voľba ostáva zapnutá)
    ("s3.titulky.pripravuju", "Titulky se připravují…", "Titulky sa pripravujú…", "Preparing subtitles…"),
    ("s3.parovanie.ziadam_kod", "Žádám server o kód…", "Žiadam server o kód…", "Requesting a code…"),
    (
        "s3.parovanie.chyba",
        "Kinovna neodpovídá. Zkontrolujte, zda je její server zapnutý, jeho adresu a připojení k internetu.",
        "Kinovna neodpovedá. Skontrolujte, či je jej server zapnutý, jeho adresu a pripojenie na internet.",
        "Kinovna is not responding. Check that its server is on, the server address and the internet connection.",
    ),
    ("s3.parovanie.znova", "OK – zkusit znovu", "OK – skúsiť znova", "OK – try again"),
    // H163: tokeny na karte sa nedajú prečítať – nie odhlásenie, nový kód sa nežiada
    (
        "s3.parovanie.karta",
        "Kartu se nepodařilo přečíst – Kinovna počká. Nový kód není potřeba, otevřete ji znovu později.",
        "Kartu sa nepodarilo prečítať – Kinovna počká. Nový kód netreba, otvorte ju znova neskôr.",
        "The card could not be read – Kinovna will wait. No new code is needed; open it again later.",
    ),
    ("s3.spat_zrusit", "Zpět – zrušit", "Späť – zrušiť", "Back – cancel"),
    // server médií S3 – domov a karty položiek
    ("s3.domov.nadpis", "Kinovna", "Kinovna", "Kinovna"),
    ("s3.domov.diely", "Díly", "Diely", "Episodes"),
    ("s3.nav.domov", "Domů", "Domov", "Home"),
    ("s3.nav.odhlasit", "Odhlásit", "Odhlásiť", "Sign out"),
    ("s3.domov.vsetko", "Zobrazit vše", "Zobraziť všetko", "See all"),
    ("s3.domov.pokracovat", "Pokračovat ve sledování", "Pokračovať v sledovaní", "Continue watching"),
    ("s3.domov.dalsi_diel", "Další epizoda", "Ďalšia epizóda", "Next episode"),
    ("s3.domov.chcem_vidiet", "Chci vidět", "Chcem vidieť", "Watchlist"),
    ("s3.domov.novo_filmy", "Nově přidané filmy", "Novo pridané filmy", "Recently added movies"),
    ("s3.domov.novo_serialy", "Nově přidané seriály", "Novo pridané seriály", "Recently added TV shows"),
    // server médií S3 – Moje zoznamy
    ("s3.zoznamy.nadpis", "Moje seznamy", "Moje zoznamy", "My lists"),
    (
        "s3.zoznamy.popis",
        "Oblíbené, chci vidět a vlastní seznamy",
        "Obľúbené, chcem vidieť a vlastné zoznamy",
        "Favourites, watchlist and your own lists",
    ),
    ("s3.zoznamy.novy", "Nový seznam", "Nový zoznam", "New list"),
    (
        "s3.zoznamy.novy_navod",
        "Seznam se uloží na server Kinovny",
        "Zoznam sa uloží na server Kinovne",
        "The list is saved on the Kinovna server",
    ),
    ("s3.zoznamy.meno", "Název seznamu", "Meno zoznamu", "List name"),
    (
        "s3.oblubene.prazdne",
        "Zatím nemáte oblíbené tituly. Přidáte je tlačítkem Nabídka na kartě filmu nebo seriálu.",
        "Zatiaľ nemáte obľúbené tituly. Pridáte ich tlačidlom Ponuka na karte filmu alebo seriálu.",
        "No favourites yet. Add them with the Menu button on a film or series card.",
    ),
    ("s3.zoznamy.vytvorit", "Vytvořit", "Vytvoriť", "Create"),
    (
        "s3.zoznamy.meno_neplatne",
        "Kinovna tento název nepřijala.",
        "Kinovna toto meno neprijala.",
        "Kinovna did not accept this name.",
    ),
    (
        "s3.zoznamy.nevytvoreny",
        "Seznam se nepodařilo vytvořit. Zkuste to znovu.",
        "Zoznam sa nepodarilo vytvoriť. Skúste to znova.",
        "The list could not be created. Please try again.",
    ),
    ("s3.zoznamy.titul_1", "{n} titul", "{n} titul", "{n} title"),
    ("s3.zoznamy.titul_2", "{n} tituly", "{n} tituly", "{n} titles"),
    ("s3.zoznamy.titul_5", "{n} titulů", "{n} titulov", "{n} titles"),
    ("s3.zoznamy.prevzaty", "převzatý", "prevzatý", "imported"),
    ("s3.zoznamy.zdielany", "sdílený", "zdieľaný", "shared"),
    (
        "s3.zoznamy.ziadne",
        "Zatím nemáte žádný seznam.",
        "Zatiaľ nemáte žiadny zoznam.",
        "You have no lists yet.",
    ),
    ("s3.domov.ostatne", "Ostatní", "Ostatné", "Other"),
    ("s3.polozka.zamknute", "zamčeno", "zamknuté", "locked"),
    ("s3.polozka.chyba", "chybí", "chýba", "missing"),
    ("s3.polozka.diel", "S{sezona} · D{diel}", "S{sezona} · D{diel}", "S{sezona} · E{diel}"),
    ("s3.polozka.pozrete", "zhlédnuto", "pozreté", "watched"),
    // server médií S3 – zadanie adresy
    ("s3.adresa.nadpis", "Adresa Kinovny", "Adresa Kinovne", "Kinovna address"),
    (
        "s3.adresa.navod",
        "Napište adresu serveru (v domácí síti nebo na internetu), například http://192.168.1.20.",
        "Napíšte adresu servera (v domácej sieti alebo na internete), napríklad http://192.168.1.20.",
        "Enter the server address (on your home network or on the internet), for example http://192.168.1.20.",
    ),
    (
        "s3.adresa.neplatna",
        "Adresa není platná nebo server neodpovídá.",
        "Adresa nie je platná alebo server neodpovedá.",
        "Invalid address or the server does not respond.",
    ),
    ("s3.adresa.zmazat", "Smazat", "Zmazať", "Delete"),
    ("s3.adresa.hotovo", "Hotovo", "Hotovo", "Done"),
    // server médií S3 – detail položky
    ("s3.detail.prehrat", "Přehrát", "Prehrať", "Play"),
    ("s3.detail.prehrat_diel", "Přehrát {diel}", "Prehrať {diel}", "Play {diel}"),
    ("s3.detail.pokracovat", "Pokračovat", "Pokračovať", "Resume"),
    // H309: okno detailu, keď sa verzia nedá prehrať (tlačidlo vždy zareaguje) – dôvod a ponuka inej verzie
    (
        "s3.nehratelne.nadpis",
        "Tuto verzi zatím nepřehrajeme",
        "Túto verziu zatiaľ neprehráme",
        "This version can't be played yet",
    ),
    (
        "s3.nehratelne.dv5",
        "4K Dolby Vision profil 5 (bez vrstvy HDR10) zatím nepřehrajeme.",
        "4K Dolby Vision profil 5 (bez vrstvy HDR10) zatiaľ neprehráme.",
        "Dolby Vision profile 5 (no HDR10 layer) is not supported yet.",
    ),
    (
        "s3.nehratelne.dv",
        "Dolby Vision bez vrstvy HDR10 zatím nepřehrajeme.",
        "Dolby Vision bez vrstvy HDR10 zatiaľ neprehráme.",
        "Dolby Vision without an HDR10 layer is not supported yet.",
    ),
    (
        "s3.nehratelne.hdr",
        "Obraz HDR této verze krabička zatím nepřehraje.",
        "Obraz HDR tejto verzie krabička zatiaľ neprehrá.",
        "The box can't play the HDR picture of this version yet.",
    ),
    (
        "s3.nehratelne.rozlisenie",
        "Rozlišení této verze je pro krabičku příliš velké.",
        "Rozlíšenie tejto verzie je pre krabičku priveľké.",
        "The resolution of this version is too high for the box.",
    ),
    (
        "s3.nehratelne.hlbka",
        "10bitový obraz krabička zatím nepřehraje.",
        "10-bitový obraz krabička zatiaľ neprehrá.",
        "The box can't play 10-bit video yet.",
    ),
    (
        "s3.nehratelne.kodek",
        "Kodek videa této verze krabička zatím neumí.",
        "Kodek videa tejto verzie krabička zatiaľ nevie.",
        "The box doesn't support the video codec of this version yet.",
    ),
    // H322: H.264 mimo rozsahu dekodéra (ITU-T H.264 (03/2005): Baseline, Main, High, 8 bitov, 4:2:0, SDR)
    (
        "s3.nehratelne.h264",
        "Tato verze H.264 používá pozdější rozšíření normy (např. HDR, 3D, 10 bitů), která krabička nepřehrává.",
        "Táto verzia H.264 používa neskoršie rozšírenia normy (napr. HDR, 3D, 10 bitov), ktoré krabička neprehráva.",
        "This H.264 version uses later extensions of the standard (e.g. HDR, 3D, 10-bit) that the box doesn't play.",
    ),
    (
        "s3.nehratelne.zvuk",
        "Zvuk této verze se nedá přehrát ani převést.",
        "Zvuk tejto verzie sa nedá prehrať ani previesť.",
        "The audio of this version can't be played or converted.",
    ),
    (
        "s3.nehratelne.server",
        "Server tuto verzi pro krabičku nepřipravil.",
        "Server túto verziu pre krabičku nepripravil.",
        "The server didn't prepare this version for the box.",
    ),
    (
        "s3.nehratelne.siet",
        "Server neodpovídá – zkuste to prosím znovu.",
        "Server neodpovedá – skúste to prosím znova.",
        "The server doesn't respond – please try again.",
    ),
    (
        "s3.nehratelne.ina",
        "Film se nepodařilo spustit.",
        "Film sa nepodarilo spustiť.",
        "The film couldn't be started.",
    ),
    (
        "s3.nehratelne.teplo",
        "Krabička je teplá – 4K teď nepustíme, aby se nepřehřála.",
        "Krabička je teplá – 4K teraz nepustíme, aby sa neprehriala.",
        "The box is warm – 4K is paused to keep it from overheating.",
    ),
    // H325: tepelná brzda počas filmu 4K – film zastavený, ponuka verzie FHD od tej istej polohy
    (
        "s3.nehratelne.teplo_film",
        "Krabička se při 4K příliš zahřála – film jsme zastavili, aby se nepřehřála.",
        "Krabička sa pri 4K príliš zohriala – film sme zastavili, aby sa neprehriala.",
        "The box got too warm playing 4K – the film was stopped to keep it from overheating.",
    ),
    (
        "s3.nehratelne.tv_sdr",
        "TV nehlásí HDR a FHD verze není – obraz 4K HDR bude tmavší a bledší.",
        "TV nehlási HDR a verzia FHD nie je – obraz 4K HDR bude tmavší a bledší.",
        "The TV reports no HDR and there is no FHD version – the 4K HDR picture will look darker and duller.",
    ),
    // H325: okno detailu po stlačení Prehrať, kým server pripravuje film (tlačidlo zareaguje hneď)
    ("s3.priprava.nadpis", "Připravuji film…", "Pripravujem film…", "Preparing the film…"),
    (
        "s3.priprava.text",
        "Server připravuje přehrávání. U 4K a při převodu zvuku to může chvíli trvat.",
        "Server pripravuje prehrávanie. Pri 4K a pri prevode zvuku to môže chvíľu trvať.",
        "The server is preparing playback. With 4K or audio conversion this can take a moment.",
    ),
    ("s3.nehratelne.aj_tak", "Přesto přehrát", "Pustiť aj tak", "Play anyway"),
    ("s3.nehratelne.fhd", "Pustit verzi FHD", "Pustiť verziu FHD", "Play the FHD version"),
    ("s3.nehratelne.inu", "Pustit jinou verzi", "Pustiť inú verziu", "Play another version"),
    ("s3.nehratelne.zavriet", "Zavřít", "Zavrieť", "Close"),
    ("s3.detail.pokracovat_diel", "Pokračovat {diel}", "Pokračovať {diel}", "Resume {diel}"),
    (
        "s3.detail.pokracovat_zostava",
        "Pokračovat – zbývá {min} min",
        "Pokračovať – zostáva {min} min",
        "Resume – {min} min left",
    ),
    ("s3.detail.od_zaciatku", "Od začátku", "Od začiatku", "Start over"),
    ("s3.detail.sezona", "Řada {n}", "Sezóna {n}", "Season {n}"),
    ("s3.detail.specialy", "Speciály", "Špeciály", "Specials"),
    ("s3.detail.dlzka_h", "{h} h {m} min", "{h} h {m} min", "{h} h {m} min"),
    ("s3.detail.dlzka_m", "{m} min", "{m} min", "{m} min"),
    ("s3.detail.nacitavam", "Načítám…", "Načítavam…", "Loading…"),
    ("s3.detail.ziadne_diely", "Žádné díly", "Žiadne diely", "No episodes"),
    ("menu.rozbalit", "Zobrazit názvy", "Zobraziť názvy", "Show names"),
    ("menu.zbalit", "Jen ikony", "Len ikony", "Icons only"),
    ("menu.domov", "Domů", "Domov", "Home"),
    ("menu.hladat", "Hledat", "Hľadať", "Search"),
    ("menu.oblubene", "Oblíbené", "Obľúbené", "Favourites"),
    ("menu.historia", "Historie", "História", "History"),
    ("menu.ziva_tv", "Živá TV", "Živá TV", "Live TV"),
    ("menu.filmy", "Filmy", "Filmy", "Movies"),
    ("menu.serialy", "Seriály", "Seriály", "TV shows"),
    ("menu.zoznamy", "Moje seznamy", "Moje zoznamy", "My lists"),
    ("menu.zdroje", "Zdroje", "Zdroje", "Sources"),
    ("menu.nastavenia", "Nastavení", "Nastavenia", "Settings"),
    // H116: krátky názov v ľavom menu Doplnkov (menu o 1/3 užšie – „Spravovať doplnky“ je tlačidlo v hlavičke)
    ("menu.spravovat", "Spravovat", "Spravovať", "Manage"),
    ("menu.kategorie", "Kategorie", "Kategórie", "Categories"),
    ("s3.detail.druh_film", "FILM", "FILM", "MOVIE"),
    ("s3.detail.druh_serial", "SERIÁL", "SERIÁL", "TV SHOW"),
    ("s3.detail.druh_diel", "DÍL", "DIEL", "EPISODE"),
    ("s3.detail.pozrete", "Označit jako zhlédnuté", "Označiť ako pozreté", "Mark as watched"),
    ("s3.detail.nepozrete", "Označit jako nezhlédnuté", "Označiť ako nepozreté", "Mark as unwatched"),
    ("s3.detail.oblubene_pridat", "Přidat do oblíbených", "Pridať do obľúbených", "Add to favorites"),
    ("s3.detail.oblubene_odobrat", "Odebrat z oblíbených", "Odobrať z obľúbených", "Remove from favorites"),
    ("s3.detail.chcem_vidiet", "Chci vidět", "Chcem vidieť", "Add to watchlist"),
    (
        "s3.detail.chcem_vidiet_odobrat",
        "Odebrat z Chci vidět",
        "Odobrať z Chcem vidieť",
        "Remove from watchlist",
    ),
    ("s3.detail.do_zoznamu", "Přidat do seznamu", "Pridať do zoznamu", "Add to list"),
    // Kinovňa – epizódy (vlastník 25. 12. 23:46–23:49): v náhľade dielu
    ("s3.detail.na_serial", "Přejít na seriál", "Prejsť na seriál", "Go to series"),
    ("s3.detail.predosla_epizoda", "Předchozí epizoda", "Predchádzajúca epizóda", "Previous episode"),
    // H207: okno Pridať do zoznamu v detaile
    ("s3.detail.zoznamy_navod", "OK přidá nebo odebere.", "OK pridá alebo odoberie.", "OK adds or removes."),
    ("s3.detail.zoznamy_znova", "Zkusit znovu", "Skúsiť znova", "Try again"),
    ("s3.detail.zoznamy_chyba", "Kinovna neodpovídá.", "Kinovna neodpovedá.", "Kinovna is not responding."),
    ("s3.detail.verzia_auto", "Verze: automaticky", "Verzia: automaticky", "Version: automatic"),
    ("s3.detail.verzia_n", "Verze {n}", "Verzia {n}", "Version {n}"),
    ("s3.detail.zvolena", "zvolená", "zvolená", "selected"),
    ("s3.detail.tvorcovia", "Tvůrci", "Tvorcovia", "Crew"),
    ("s3.detail.herci", "Herci", "Herci", "Cast"),
    ("s3.detail.verzie", "Verze", "Verzie", "Versions"),
    ("s3.detail.rezia", "Režie", "Réžia", "Director"),
    ("s3.detail.scenar", "Scénář", "Scenár", "Writer"),
    ("s3.detail.hudba", "Hudba", "Hudba", "Music"),
    ("s3.detail.kamera", "Kamera", "Kamera", "Cinematography"),
    ("s3.detail.stopy", "Stopy", "Stopy", "Tracks"),
    ("s3.detail.stopy_verzie", "Stopy – {verzia}", "Stopy – {verzia}", "Tracks – {verzia}"),
    ("s3.detail.zvuk", "Zvuk", "Zvuk", "Audio"),
    ("s3.detail.titulky", "Titulky", "Titulky", "Subtitles"),
    ("s3.detail.titulky_vypnute", "Vypnuté", "Vypnuté", "Off"),
    ("s3.detail.stopa_n", "Stopa {n}", "Stopa {n}", "Track {n}"),
    ("s3.detail.komentar", "komentář", "komentár", "commentary"),
    ("s3.detail.vynutene", "vynucené", "vynútené", "forced"),
    ("s3.detail.sdh", "pro neslyšící", "pre nepočujúcich", "SDH"),
    ("s3.detail.zvuk_jazyky", "zvuk {j}", "zvuk {j}", "audio {j}"),
    ("s3.detail.titulky_jazyky", "titulky {j}", "titulky {j}", "subtitles {j}"),
    // server médií S3 – ovládanie prehrávania (OSD)
    ("s3.osd.preskocit_uvod", "Přeskočit úvod", "Preskočiť úvod", "Skip intro"),
    ("s3.osd.preskocit_zhrnutie", "Přeskočit shrnutí", "Preskočiť zhrnutie", "Skip recap"),
    ("s3.osd.dalsi_diel", "Další díl", "Ďalší diel", "Next episode"),
    ("s3.osd.predosly_diel", "Předchozí díl", "Predchádzajúci diel", "Previous episode"),
    // H215: odpočet ďalšieho dielu (Seriály: Inteligentne) – pevne 10 s
    ("s3.osd.dalsi_diel_o", "Další díl za {s} s", "Ďalší diel o {s} s", "Next episode in {s} s"),
    // H222: po 5 dieloch za sebou bez klávesu namiesto odpočtu otázka (Seriály: Inteligentne)
    ("s3.osd.pozeras_este", "Díváš se ještě?", "Pozeráš ešte?", "Are you still watching?"),
    ("s3.osd.pokracovat", "Pokračovat (OK)", "Pokračovať (OK)", "Continue (OK)"),
    ("s3.osd.skoncit", "Skončit (Zpět)", "Skončiť (Späť)", "Stop (Back)"),
    ("s3.osd.zvuk", "Zvuk", "Zvuk", "Audio"),
    // H451: tlačidlo zvuku s jazykom a druhom hrajúcej stopy; hláška, keď sa prepnutie nepodarí
    ("s3.osd.zvuk_hra", "Zvuk: {jazyk} · {druh}", "Zvuk: {jazyk} · {druh}", "Audio: {jazyk} · {druh}"),
    ("s3.osd.zvuk_hra_jazyk", "Zvuk: {jazyk}", "Zvuk: {jazyk}", "Audio: {jazyk}"),
    (
        "s3.osd.zvuk_neprepnuty",
        "Zvuk se nepodařilo přepnout – hraje původní.",
        "Zvuk sa nepodarilo prepnúť – hrá pôvodný.",
        "Could not switch the audio – the original is playing.",
    ),
    ("s3.osd.titulky", "Titulky", "Titulky", "Subtitles"),
    ("s3.osd.vypnute", "Vypnuto", "Vypnuté", "Off"),
    ("s3.osd.vynutene", "Vynucené", "Vynútené", "Forced"),
    ("s3.osd.komentar", "Komentář", "Komentár", "Commentary"),
    ("s3.osd.stopa", "Stopa {n}", "Stopa {n}", "Track {n}"),
    ("s3.osd.kapitoly", "Kapitoly", "Kapitoly", "Chapters"),
    // H421: nápoveda okna Zvuk a titulky – ako sa doň dostať rýchlo (pred textom žltá bodka)
    (
        "s3.osd.napoveda_zt",
        "Rychle sem: šipka nahoru nebo žluté tlačítko · OK – vybrat · Zpět – zavřít",
        "Rýchlo sem: šípka hore alebo žlté tlačidlo · OK – vybrať · Späť – zavrieť",
        "Quick access: Up arrow or yellow button · OK – select · Back – close",
    ),
    ("zadanie.napoveda_adresy", "http://…", "http://…", "http://…"),
    ("zadanie.medzera", "Mezera", "Medzera", "Space"),
    ("iptv.zdroj.nadpis", "Přidat zdroj IPTV", "Pridať zdroj IPTV", "Add IPTV source"),
    (
        "iptv.zdroj.navod",
        "Údaje dostanete od poskytovatele IPTV. Ukládají se jen v krabičce.",
        "Údaje dostanete od poskytovateľa IPTV. Ukladajú sa len v krabičke.",
        "You get the details from your IPTV provider. They are stored only in the box.",
    ),
    ("iptv.zdroj.m3u", "Seznam stanic M3U", "Zoznam staníc M3U", "M3U channel list"),
    ("iptv.zdroj.m3u_popis", "adresa seznamu", "adresa zoznamu", "list address"),
    ("iptv.zdroj.xtream", "Xtream Codes", "Xtream Codes", "Xtream Codes"),
    (
        "iptv.zdroj.xtream_popis",
        "server, jméno a heslo",
        "server, meno a heslo",
        "server, user name and password",
    ),
    ("iptv.zdroj.adresa", "Adresa seznamu M3U", "Adresa zoznamu M3U", "M3U list address"),
    (
        "iptv.zdroj.adresa_navod",
        "Celá adresa od poskytovatele, např. http://server/seznam.m3u.",
        "Celá adresa od poskytovateľa, napr. http://server/zoznam.m3u.",
        "The full address from the provider, e.g. http://server/list.m3u.",
    ),
    ("iptv.zdroj.server", "Server Xtream Codes", "Server Xtream Codes", "Xtream Codes server"),
    (
        "iptv.zdroj.server_navod",
        "Adresa serveru i s portem, např. http://server:8080.",
        "Adresa servera aj s portom, napr. http://server:8080.",
        "Server address with the port, e.g. http://server:8080.",
    ),
    ("iptv.zdroj.meno", "Jméno", "Meno", "User name"),
    (
        "iptv.zdroj.meno_navod",
        "Uživatelské jméno od poskytovatele.",
        "Používateľské meno od poskytovateľa.",
        "The user name from the provider.",
    ),
    ("iptv.zdroj.heslo", "Heslo", "Heslo", "Password"),
    (
        "iptv.zdroj.heslo_navod",
        "Heslo je skryté – vidět je jen naposledy napsaný znak.",
        "Heslo je skryté – vidno len naposledy napísaný znak.",
        "The password is hidden – only the last typed character is shown.",
    ),
    ("iptv.zdroj.nazov", "Název zdroje", "Názov zdroja", "Source name"),
    (
        "iptv.zdroj.nazov_navod",
        "Nepovinné – pod tímto názvem se zdroj ukáže ve Zdrojích.",
        "Nepovinné – pod týmto názvom sa zdroj ukáže v Zdrojoch.",
        "Optional – the source appears under this name in Sources.",
    ),
    ("iptv.zdroj.dalej", "Další", "Ďalej", "Next"),
    ("iptv.zdroj.ulozit", "Uložit", "Uložiť", "Save"),
    ("iptv.zdroj.overujem", "Ověřuji zdroj…", "Overujem zdroj…", "Checking the source…"),
    ("iptv.zdroj.spat_krok", "Zpět – předchozí krok", "Späť – predchádzajúci krok", "Back – previous step"),
    ("iptv.zdroj.spat_upravit", "Zpět – upravit údaje", "Späť – upraviť údaje", "Back – edit details"),
    (
        "iptv.chyba_okno.siet",
        "Stanice zdroje {zdroj} se nepodařilo načíst – server neodpovídá.",
        "Stanice zdroja {zdroj} sa nepodarilo načítať – server neodpovedá.",
        "The channels of {zdroj} could not be loaded – the server does not respond.",
    ),
    (
        "iptv.chyba_okno.siet_rada",
        "Zkontrolujte připojení k síti a zkuste to znovu.",
        "Skontrolujte pripojenie k sieti a skúste to znova.",
        "Check the network connection and try again.",
    ),
    (
        "iptv.chyba_okno.prihlasenie",
        "Server zdroje {zdroj} odmítl jméno nebo heslo.",
        "Server zdroja {zdroj} odmietol meno alebo heslo.",
        "The server of {zdroj} rejected the user name or password.",
    ),
    (
        "iptv.chyba_okno.prihlasenie_rada",
        "Přidejte zdroj znovu se správnými údaji.",
        "Pridajte zdroj znova so správnymi údajmi.",
        "Add the source again with the correct details.",
    ),
    (
        "iptv.chyba_okno.zoznam",
        "Seznam stanic zdroje {zdroj} je prázdný nebo se nedá přečíst.",
        "Zoznam staníc zdroja {zdroj} je prázdny alebo sa nedá prečítať.",
        "The channel list of {zdroj} is empty or cannot be read.",
    ),
    (
        "iptv.chyba_okno.zoznam_rada",
        "Zkuste to později nebo přidejte jiný zdroj.",
        "Skúste to neskôr alebo pridajte iný zdroj.",
        "Try again later or add another source.",
    ),
    ("iptv.chyba_okno.zdroj", "IPTV", "IPTV", "IPTV"),
    ("iptv.chyba_okno.znova", "Zkusit znovu", "Skúsiť znova", "Try again"),
    ("iptv.chyba_okno.pridat", "Přidat zdroj", "Pridať zdroj", "Add source"),
    ("iptv.chyba_okno.spat", "Zpět", "Späť", "Back"),
    ("iptv.vod.filmy", "Filmy", "Filmy", "Movies"),
    ("iptv.vod.serialy", "Seriály", "Seriály", "Series"),
    ("iptv.vod.hladat_film", "Hledat film", "Hľadať film", "Search movies"),
    ("iptv.vod.hladat_serial", "Hledat seriál", "Hľadať seriál", "Search series"),
    (
        "iptv.vod.chyba",
        "Položky se nepodařilo načíst. Zkuste kategorii otevřít znovu.",
        "Položky sa nepodarilo načítať. Skúste kategóriu otvoriť znova.",
        "The items could not be loaded. Try opening the category again.",
    ),
    ("iptv.detail.rezia", "Režie: {meno}", "Réžia: {meno}", "Director: {meno}"),
    ("iptv.detail.herci", "Hrají: {mena}", "Hrajú: {mena}", "Cast: {mena}"),
    // H469: Stiahnuť v detaile filmu a seriálu (aplikácia ORCHIDEA IPTV pre Windows)
    ("iptv.detail.stiahnut", "Stáhnout", "Stiahnuť", "Download"),
    ("iptv.detail.stiahnut_seriu", "Stáhnout sezónu {n}", "Stiahnuť sezónu {n}", "Download season {n}"),
    // H441: pamäť polohy IPTV – okno pokračovania v detaile filmu a dielu
    ("iptv.detail.pokracovat_od", "Pokračovat od {cas}", "Pokračovať od {cas}", "Resume from {cas}"),
    ("iptv.detail.od_zaciatku", "Od začátku", "Od začiatku", "From the beginning"),
    ("iptv.detail.zastavene", "Zastaveno na {cas}", "Zastavené na {cas}", "Stopped at {cas}"),
    (
        "iptv.detail.zastavene_z",
        "Zastaveno na {cas} z {dlzka}",
        "Zastavené na {cas} z {dlzka}",
        "Stopped at {cas} of {dlzka}",
    ),
    ("doplnky.nadpis", "Doplňky", "Doplnky", "Add-ons"),
    (
        "doplnky.navod",
        "Doplňky přidávají katalogy, titulky a odkazy na přehrání. Torrenty se nepřehrávají.",
        "Doplnky pridávajú katalógy, titulky a odkazy na prehratie. Torrenty sa neprehrávajú.",
        "Add-ons provide catalogues, subtitles and playback links. Torrents are not played.",
    ),
    ("doplnky.pridat", "Přidat doplněk", "Pridať doplnok", "Add an add-on"),
    ("doplnky.pridat_kratko", "Přidat", "Pridať", "Add"),
    ("doplnky.ziadne", "Zatím žádné doplňky.", "Zatiaľ žiadne doplnky.", "No add-ons yet."),
    ("doplnky.zapnuty", "Zapnutý", "Zapnutý", "On"),
    ("doplnky.vypnuty", "Vypnutý", "Vypnutý", "Off"),
    ("doplnky.verzia", "verze {v}", "verzia {v}", "version {v}"),
    ("doplnky.p2p", "P2P – nepřehraje se", "P2P – neprehrá sa", "P2P – not played"),
    ("doplnky.dospely", "pro dospělé", "pre dospelých", "adult"),
    ("doplnky.nezabezpeceny", "nezabezpečený (HTTP)", "nezabezpečený (HTTP)", "not secure (HTTP)"),
    ("doplnky.akcia.zapnut", "Zapnout", "Zapnúť", "Turn on"),
    ("doplnky.akcia.vypnut", "Vypnout", "Vypnúť", "Turn off"),
    ("doplnky.akcia.vyssie", "Posunout výš", "Posunúť vyššie", "Move up"),
    ("doplnky.akcia.nizsie", "Posunout níž", "Posunúť nižšie", "Move down"),
    ("doplnky.akcia.obnovit", "Obnovit", "Obnoviť", "Refresh"),
    ("doplnky.akcia.odobrat", "Odebrat", "Odobrať", "Remove"),
    ("doplnky.akcia.zrusit", "Zrušit", "Zrušiť", "Cancel"),
    (
        "doplnky.odobrat_otazka",
        "Odebrat doplněk {meno}?",
        "Odobrať doplnok {meno}?",
        "Remove the add-on {meno}?",
    ),
    ("doplnky.adresa", "Adresa doplňku", "Adresa doplnku", "Add-on address"),
    (
        "doplnky.adresa_navod",
        "Celá adresa končící /manifest.json (https://…).",
        "Celá adresa končiaca /manifest.json (https://…).",
        "The full address ending in /manifest.json (https://…).",
    ),
    ("doplnky.pridavam", "Přidávám doplněk…", "Pridávam doplnok…", "Adding the add-on…"),
    (
        "doplnky.poskodeny",
        "Uložený seznam doplňků je poškozený a nedá se načíst.",
        "Uložený zoznam doplnkov je poškodený a nedá sa načítať.",
        "The saved add-on list is damaged and cannot be loaded.",
    ),
    (
        "doplnky.odznova",
        "Začít znovu (prázdný seznam)",
        "Začať odznova (prázdny zoznam)",
        "Start over (empty list)",
    ),
    (
        "doplnky.chyba.adresa",
        "Adresa musí začínat https:// a končit /manifest.json.",
        "Adresa musí začínať https:// a končiť /manifest.json.",
        "The address must start with https:// and end with /manifest.json.",
    ),
    (
        "doplnky.chyba.siet",
        "Doplněk neodpovídá. Zkontrolujte připojení k síti.",
        "Doplnok neodpovedá. Skontrolujte pripojenie k sieti.",
        "The add-on does not respond. Check the network connection.",
    ),
    (
        "doplnky.chyba.odpoved",
        "Doplněk vrátil neplatnou odpověď.",
        "Doplnok vrátil neplatnú odpoveď.",
        "The add-on returned an invalid response.",
    ),
    (
        "doplnky.chyba.uz",
        "Doplněk už je v seznamu.",
        "Doplnok už je v zozname.",
        "The add-on is already in the list.",
    ),
    (
        "doplnky.chyba.vela",
        "Doplňků je příliš mnoho (nejvýš 64).",
        "Doplnkov je priveľa (najviac 64).",
        "Too many add-ons (at most 64).",
    ),
    (
        "doplnky.chyba.nic",
        "Doplněk nenabízí nic, co LÝRA umí přehrát.",
        "Doplnok neponúka nič, čo LÝRA vie prehrať.",
        "The add-on offers nothing LÝRA can play.",
    ),
    (
        "doplnky.chyba.ulozenie",
        "Seznam doplňků se nepodařilo uložit.",
        "Zoznam doplnkov sa nepodarilo uložiť.",
        "The add-on list could not be saved.",
    ),
    (
        "doplnky.prud.torrent",
        "Torrent – LÝRA nepřehrává",
        "Torrent – LÝRA neprehráva",
        "Torrent – LÝRA does not play",
    ),
    ("doplnky.prud.youtube", "YouTube – nepřehraje se", "YouTube – neprehrá sa", "YouTube – not played"),
    ("doplnky.prud.usenet", "Usenet – nepřehraje se", "Usenet – neprehrá sa", "Usenet – not played"),
    ("doplnky.prud.archiv", "Archiv – nepřehraje se", "Archív – neprehrá sa", "Archive – not played"),
    ("doplnky.prud.inde", "Jen otevřít jinde", "Len otvoriť inde", "Open elsewhere only"),
    (
        "doplnky.prud.protokol",
        "Jiný protokol než HTTP(S)",
        "Iný protokol ako HTTP(S)",
        "Protocol other than HTTP(S)",
    ),
    (
        "doplnky.prud.miestna",
        "Adresa na tomto zařízení",
        "Adresa na tomto zariadení",
        "Address on this device",
    ),
    ("doplnky.prud.neplatna", "Neplatná adresa", "Neplatná adresa", "Invalid address"),
    (
        "doplnky.prud.neznamy",
        "Neznámý způsob přehrání",
        "Neznámy spôsob prehratia",
        "Unknown playback method",
    ),
    ("doplnky.detail.diely", "Díly", "Diely", "Episodes"),
    ("doplnky.prud.bez_mena", "Proud {n}", "Prúd {n}", "Stream {n}"),
    ("doplnky.prud.titulky", "titulky: {n}", "titulky: {n}", "subtitles: {n}"),
    (
        "doplnky.prud.hladam",
        "Hledám další zdroje u doplňků…",
        "Hľadám ďalšie zdroje v doplnkoch…",
        "Looking for more sources in add-ons…",
    ),
    (
        "doplnky.prud.ziadne",
        "Doplňky nenašly žádný zdroj.",
        "Doplnky nenašli žiadny zdroj.",
        "The add-ons found no source.",
    ),
    (
        "doplnky.prud.ziadny_prehratelny",
        "Žádný zdroj se nedá přehrát.",
        "Žiadny zdroj sa nedá prehrať.",
        "None of the sources can be played.",
    ),
    ("doplnky.spravovat", "Spravovat doplňky", "Spravovať doplnky", "Manage add-ons"),
    ("doplnky.vysledky", "Výsledky: {text}", "Výsledky: {text}", "Results: {text}"),
    (
        "doplnky.ziadne_katalogy",
        "Žádný zapnutý doplněk nemá katalog. Doplňky přidáte ve Spravovat doplňky.",
        "Žiadny zapnutý doplnok nemá katalóg. Doplnky pridáte v Spravovať doplnky.",
        "No enabled add-on has a catalogue. Add add-ons in Manage add-ons.",
    ),
    (
        "doplnky.chyba_katalogu",
        "Katalog se nepodařilo načíst.",
        "Katalóg sa nepodarilo načítať.",
        "The catalogue could not be loaded.",
    ),
    ("doplnky.vsetky_zanre", "Všechny žánry", "Všetky žánre", "All genres"),
    ("doplnky.zaner", "Žánr", "Žáner", "Genre"),
    ("doplnky.hladat_nadpis", "Hledat v doplňcích", "Hľadať v doplnkoch", "Search add-ons"),
    ("iptv.stanice.nadpis", "Živá TV", "Živá TV", "Live TV"),
    ("iptv.stanice.zive", "Živě", "Živé", "Live"),
    ("iptv.cislo.nie_je", "Není v seznamu", "Nie je v zozname", "Not in the list"),
    // správa zdrojov IPTV
    ("iptv.sprava.nadpis", "Zdroje IPTV", "Zdroje IPTV", "IPTV sources"),
    ("iptv.sprava.m3u", "Seznam stanic M3U", "Zoznam staníc M3U", "M3U station list"),
    ("iptv.sprava.xtream", "Xtream Codes", "Xtream Codes", "Xtream Codes"),
    ("iptv.sprava.pridat", "Přidat zdroj", "Pridať zdroj", "Add source"),
    // H452: zdroj bez menovky – adresa servera sa na TV neukazuje
    ("iptv.sprava.bez_mena", "Server IPTV", "Server IPTV", "IPTV server"),
    (
        "iptv.sprava.ziadny",
        "Zatím není přidán žádný zdroj. Přidejte seznam stanic M3U nebo server Xtream Codes.",
        "Zatiaľ nie je pridaný žiadny zdroj. Pridajte zoznam staníc M3U alebo server Xtream Codes.",
        "No source has been added yet. Add an M3U station list or an Xtream Codes server.",
    ),
    (
        "iptv.sprava.napoveda",
        "OK – otevřít zdroj · Nabídka – odebrat zdroj",
        "OK – otvoriť zdroj · Ponuka – odobrať zdroj",
        "OK – open source · Menu – remove source",
    ),
    ("iptv.sprava.odobrat_otazka", "Odebrat zdroj {meno}?", "Odobrať zdroj {meno}?", "Remove source {meno}?"),
    (
        "iptv.sprava.odobrat_popis",
        "Heslo a nastavení zdroje se smažou z karty.",
        "Heslo a nastavenia zdroja sa zmažú z karty.",
        "The password and source settings will be deleted from the card.",
    ),
    ("iptv.sprava.odobrat", "Odebrat", "Odobrať", "Remove"),
    ("iptv.sprava.zrusit", "Zrušit", "Zrušiť", "Cancel"),
    // Nastavenia systému
    ("nastavenia.nadpis", "Nastavení systému", "Nastavenia systému", "System settings"),
    ("nastavenia.skupina.jazyk", "Jazyk a oblast", "Jazyk a oblasť", "Language and region"),
    ("nastavenia.skupina.obraz", "Obraz", "Obraz", "Picture"),
    ("nastavenia.skupina.zvuk", "Zvuk", "Zvuk", "Sound"),
    ("nastavenia.skupina.siet", "Síť", "Sieť", "Network"),
    ("nastavenia.skupina.zdroje", "Zdroje", "Zdroje", "Sources"),
    ("nastavenia.skupina.o_systeme", "O systému", "O systéme", "About"),
    ("nastavenia.jazyk", "Jazyk", "Jazyk", "Language"),
    ("nastavenia.kalendar", "Kalendář jmen", "Kalendár mien", "Name days"),
    ("nastavenia.kalendar.cz", "Česká + slovenská", "České + slovenské", "Czech + Slovak"),
    ("nastavenia.kalendar.sk", "Slovenská + česká", "Slovenské + české", "Slovak + Czech"),
    ("nastavenia.kalendar.ziadny", "Nezobrazovat", "Nezobrazovať", "Do not show"),
    ("nastavenia.format", "Formát", "Formát", "Format"),
    // H420: rozloženie klávesnice (USB aj obrazovková) – zoznam povolených, prepína Alt + Shift a kláves 🌐
    ("nastavenia.klavesnica", "Rozložení klávesnice", "Rozloženie klávesnice", "Keyboard layout"),
    ("nastavenia.klavesnica.sk", "slovenské", "slovenské", "Slovak"),
    ("nastavenia.klavesnica.cz", "české", "české", "Czech"),
    ("nastavenia.klavesnica.en", "anglické", "anglické", "English"),
    // H437: obrazovková klávesnica A – Z a písanie číslicami ovládača (T9)
    ("nastavenia.klavesnica_abecedna", "Abecední klávesnice", "Abecedná klávesnica", "Alphabetical keyboard"),
    ("nastavenia.pisanie_cislicami", "Psaní číslicemi", "Písanie číslicami", "Typing with digits"),
    (
        "nastavenia.pisanie_cislicami.viacnasobne",
        "Vícenásobné stisknutí (abc)",
        "Viacnásobné stlačenie (abc)",
        "Multi-tap (abc)",
    ),
    (
        "nastavenia.pisanie_cislicami.prediktivne",
        "Prediktivní podle názvů (T9)",
        "Prediktívne podľa názvov (T9)",
        "Predictive by titles (T9)",
    ),
    ("nastavenia.rezim", "Rozlišení", "Rozlíšenie", "Resolution"),
    ("nastavenia.odporucany", "doporučené", "odporúčané", "recommended"),
    // H49: ostrosť rozhrania pri 4K
    (
        "nastavenia.ostrost_4k",
        "Ostrost rozhraní při 4K",
        "Ostrosť rozhrania pri 4K",
        "Interface sharpness at 4K",
    ),
    ("nastavenia.ostrost.usporna", "Úsporná (1080p)", "Úsporná (1080p)", "Economy (1080p)"),
    ("nastavenia.ostrost.ostra", "Ostrá (4K)", "Ostrá (4K)", "Sharp (4K)"),
    ("nastavenia.velkost_pisma", "Velikost písma", "Veľkosť písma", "Text size"),
    ("nastavenia.pismo.mensie", "Menší", "Menšie", "Smaller"),
    ("nastavenia.pismo.bezne", "Běžné", "Bežné", "Normal"),
    ("nastavenia.pismo.vacsie", "Větší", "Väčšie", "Larger"),
    ("nastavenia.pismo.najvacsie", "Největší", "Najväčšie", "Largest"),
    ("nastavenia.televizor", "Televizor", "Televízor", "TV"),
    ("nastavenia.vystup_zvuku", "Výstup zvuku", "Výstup zvuku", "Sound output"),
    // H239: priestorový zvuk do TV – priechod AC-3 a E-AC-3 (IEC 61937) alebo len stereo; poznámka jeden riadok na 02
    // (riadok sa ukáže len pri televízore, ktorý priechod podľa EDID vie)
    (
        "nastavenia.priestorovy_zvuk",
        "Prostorový zvuk do TV",
        "Priestorový zvuk do TV",
        "Surround sound to TV",
    ),
    ("nastavenia.priestorovy_zvuk.automaticky", "Automaticky", "Automaticky", "Automatic"),
    ("nastavenia.priestorovy_zvuk.stereo", "Jen stereo", "Len stereo", "Stereo only"),
    // H331: výslovný priechod – aj do televízora s 2 reproduktormi (automatika doň posiela stereo)
    ("nastavenia.priestorovy_zvuk.vzdy", "Vždy AC-3 do TV", "Vždy AC-3 do TV", "Always AC-3 to TV"),
    (
        "nastavenia.priestorovy_zvuk.poznamka",
        "Automaticky: 2 reproduktory = stereo.",
        "Automaticky: 2 reproduktory = stereo.",
        "Automatic: 2 speakers = stereo.",
    ),
    // H504: vyrovnanie hlasitosti filmov a televízie (hudba v LÝRE má svoje)
    (
        "nastavenia.vyrovnanie_filmov",
        "Vyrovnání hlasitosti filmů",
        "Vyrovnanie hlasitosti filmov",
        "Film volume levelling",
    ),
    ("nastavenia.vyrovnanie_filmov.automaticky", "Automaticky", "Automaticky", "Automatic"),
    (
        "nastavenia.vyrovnanie_filmov.automaticky_opis",
        "Automaticky – po prvním výbuchu",
        "Automaticky – po prvom výbuchu",
        "Automatic – after the first blast",
    ),
    ("nastavenia.vyrovnanie_filmov.vzdy", "Vždy", "Vždy", "Always"),
    (
        "nastavenia.vyrovnanie_filmov.vzdy_opis",
        "Vždy – od začátku filmu",
        "Vždy – od začiatku filmu",
        "Always – from the start",
    ),
    (
        "nastavenia.vyrovnanie_filmov.poznamka",
        "Zvuk AC-3 přímo do TV se nevyrovnává.",
        "Zvuk AC-3 priamo do TV sa nevyrovnáva.",
        "AC-3 sent to the TV is not levelled.",
    ),
    ("s3.osd.vyrovnanie", "Vyrovnat zvuk", "Vyrovnať zvuk", "Level volume"),
    ("s3.osd.vyrovnanie.automaticky", "Auto", "Auto", "Auto"),
    (
        "s3.osd.hlasitost_tv",
        "Hlasitost nastavíte ovladačem TV",
        "Hlasitosť nastavíte ovládačom TV",
        "Set the volume with the TV remote",
    ),
    ("nastavenia.zvuk.hdmi", "HDMI", "HDMI", "HDMI"),
    ("nastavenia.zvuk.analogovy", "Analogový (jack)", "Analógový (jack)", "Analogue (jack)"),
    ("nastavenia.zvuk.opticky", "Optický (S/PDIF)", "Optický (S/PDIF)", "Optical (S/PDIF)"),
    ("nastavenia.pripojenie", "Připojení", "Pripojenie", "Connection"),
    ("nastavenia.siet.ziadne", "Nepřipojeno", "Nepripojené", "Not connected"),
    ("nastavenia.siet.ethernet", "Kabel (Ethernet)", "Kábel (Ethernet)", "Cable (Ethernet)"),
    ("nastavenia.doplnky", "Doplňky LÝRY", "Doplnky LÝRY", "LÝRA add-ons"),
    ("nastavenia.zdroje_iptv", "Zdroje IPTV", "Zdroje IPTV", "IPTV sources"),
    ("nastavenia.otvorit", "Otevřít", "Otvoriť", "Open"),
    ("nastavenia.verzia", "Verze systému", "Verzia systému", "System version"),
    ("nastavenia.krabicka", "Krabička", "Krabička", "Box"),
    (
        // H477: tlačidlo je jediná cesta k novému kľúču (nič sa neponúka samo pri zasunutí disku)
        "nastavenia.kopia_systemu",
        "Vyrobit nový klíč ORCHIDEA",
        "Vyrobiť nový kľúč ORCHIDEA",
        "Make a new ORCHIDEA key",
    ),
    // H477: hlásenie problému autorovi (kategória, text, fotka z mobilu) – len do zberača vlastníka
    ("nastavenia.nahlasit_problem", "Nahlásit problém", "Nahlásiť problém", "Report a problem"),
    // H376, H382: vypnutí celé krabičky (ne jen obrazu) – nabídku vypnutí ukáže správce systému
    ("nastavenia.vypnut_krabicku", "Vypnout krabičku", "Vypnúť krabičku", "Turn off the box"),
    ("nastavenia.vypnut_krabicku.akcia", "Vypnout", "Vypnúť", "Turn off"),
    // H340: server médií (S3) hneď po štarte – meno dlaždice S3, bez neho „server médií“
    (
        "nastavenia.s3_po_starte",
        "Spustit {meno} hned po startu",
        "Spustiť {meno} hneď po štarte",
        "Start {meno} right after start-up",
    ),
    ("nastavenia.s3_po_starte.server", "Kinovnu", "Kinovnu", "Kinovna"),
    // H383: počet dní predpovede v paneli Počasie na Domove
    ("nastavenia.dni_pocasia", "Počasí na Domově", "Počasie na Domove", "Weather on Home"),
    ("nastavenia.dni_pocasia.3", "3 dny", "3 dni", "3 days"),
    ("nastavenia.dni_pocasia.5", "5 dní", "5 dní", "5 days"),
    ("nastavenia.dni_pocasia.7", "7 dní", "7 dní", "7 days"),
    ("nastavenia.s3_po_starte.vypnute", "Vypnuto", "Vypnuté", "Off"),
    ("nastavenia.s3_po_starte.zapnute", "Zapnuto", "Zapnuté", "On"),
    // H409: kvalita filmov IPTV v Nastaveniach na TV (slot karty IPTV/kvalita – H408)
    ("nastavenia.iptv_kvalita", "Kvalita filmů IPTV", "Kvalita filmov IPTV", "IPTV movie quality"),
    ("nastavenia.iptv_kvalita.fhd", "Full HD (výchozí)", "Full HD (predvolené)", "Full HD (default)"),
    ("nastavenia.iptv_kvalita.uhd", "4K, pokud je k dispozici", "4K, ak je k dispozícii", "4K, if available"),
    ("nastavenia.iptv_kvalita.fhd_kratko", "Full HD", "Full HD", "Full HD"),
    ("nastavenia.iptv_kvalita.uhd_kratko", "4K", "4K", "4K"),
    // H441: „Pamätať polohu IPTV“ (vlastník 25. 12. 4:12) – predvolene zapnuté; tretia položka je úkon
    ("nastavenia.iptv_poloha", "Pamatovat polohu IPTV", "Pamätať polohu IPTV", "Remember IPTV position"),
    ("nastavenia.iptv_poloha.zapnute", "Zapnuto (výchozí)", "Zapnuté (predvolené)", "On (default)"),
    (
        "nastavenia.iptv_poloha.vymazat",
        "Vymazat zapamatované polohy",
        "Vymazať zapamätané polohy",
        "Clear remembered positions",
    ),
    // H422: Základné a Rozšírené nastavenia – posledný riadok Základných a nadpis Rozšírených, skupina Filmy
    // a televízia, voľby riadka „Vždy AC-3 do TV“ v Rozšírených
    ("nastavenia.rozsirene", "Rozšířená nastavení", "Rozšírené nastavenia", "Advanced settings"),
    ("nastavenia.skupina.filmy", "Filmy a televize", "Filmy a televízia", "Films and TV"),
    ("nastavenia.vypnute", "Vypnuto", "Vypnuté", "Off"),
    ("nastavenia.zapnute", "Zapnuto", "Zapnuté", "On"),
    // H357, H364: hlášení chyb (obraz u uživatele) – autor ví, čí krabička je, proto nikde „anonymní“
    ("nastavenia.hlasenia_von", "Hlášení chyb", "Hlásenia chýb", "Error reports"),
    ("nastavenia.hlasenia_von.vypnute", "vypnuto", "vypnuté", "off"),
    (
        "nastavenia.hlasenia_von.zapnute",
        "zapnuto – technické údaje o krabičce; nikdy názvy filmů ani stanic",
        "zapnuté – technické údaje o krabičke; nikdy názvy filmov ani staníc",
        "on – technical data about the box; never film or channel names",
    ),
    ("nastavenia.teplota", "Teplota procesoru", "Teplota procesora", "Processor temperature"),
    (
        "nastavenia.tmdb",
        "Tento produkt používá rozhraní TMDB, ale TMDB ho neschvaluje ani necertifikuje. (This product uses the TMDB API but is not endorsed or certified by TMDB.)",
        "Tento produkt používa rozhranie TMDB, ale TMDB ho neschvaľuje ani necertifikuje. (This product uses the TMDB API but is not endorsed or certified by TMDB.)",
        "This product uses the TMDB API but is not endorsed or certified by TMDB.",
    ),
    // H217: uvedenie zdrojov krajiny pôvodu – Wikidata (CC0) a TMDB (veta podmienok TMDB je v poznámke nad tým –
    // jedna poznámka, aby Nastavenia na 02 ostali v dvoch stĺpcoch)
    (
        "nastavenia.zdroj_krajin",
        "Země původu: Wikidata (CC0) – www.wikidata.org · TMDB – www.themoviedb.org",
        "Krajina pôvodu: Wikidata (CC0) – www.wikidata.org · TMDB – www.themoviedb.org",
        "Country of origin: Wikidata (CC0) – www.wikidata.org · TMDB – www.themoviedb.org",
    ),
    // H68 (A): API tokeny – kľúč TMDB a služba sledovania zadané v krabičke (telefón alebo PC, ovládač, súbor na karte)
    // šetrič obrazovky – rodinný album (vlastník 7. 12.)
    ("nastavenia.skupina.setric", "Spořič obrazovky", "Šetrič obrazovky", "Screen saver"),
    // H174, H201: vzhľad podľa ročného obdobia a sviatku (tradičný pojem, tvorivé meno v zátvorke)
    ("nastavenia.vzhlad", "Vzhled", "Vzhľad", "Look"),
    // H208: okraje obrazu TV (orezanie – overscan) a ich kalibrácia
    ("nastavenia.okraje_tv", "Přizpůsobit okraje TV", "Prispôsobiť okraje TV", "Adjust TV edges"),
    ("nastavenia.okraje.automaticky", "Automaticky", "Automaticky", "Automatic"),
    ("nastavenia.okraje.nadpis", "Okraje obrazu TV", "Okraje obrazu TV", "TV picture edges"),
    (
        "nastavenia.okraje.navod",
        "Posuňte šipkami rámeček přesně na okraj obrazu: musí být vidět celý a mezi ním a okrajem nesmí zůstat mezera.",
        "Posuňte šípkami rámik presne na okraj obrazu: musí byť vidieť celý a medzi ním a okrajom nesmie ostať medzera.",
        "Use the arrows to move the frame exactly to the edge of the picture: it must be fully visible, with no gap to the edge.",
    ),
    (
        "nastavenia.okraje.sipky",
        "Šipka vpravo – širší, vlevo – užší, nahoru – vyšší, dolů – nižší.",
        "Šípka vpravo – širší, vľavo – užší, hore – vyšší, dole – nižší.",
        "Right arrow – wider, left – narrower, up – taller, down – shorter.",
    ),
    (
        "nastavenia.okraje.hodnoty",
        "Okraj: vodorovně {x}, svisle {y} bodů",
        "Okraj: vodorovne {x}, zvisle {y} bodov",
        "Edge: horizontal {x}, vertical {y} points",
    ),
    (
        "nastavenia.okraje.klavesy",
        "OK – uložit · Zpět – zrušit · 0 nebo Menu – automaticky podle TV",
        "OK – uložiť · Späť – zrušiť · 0 alebo Ponuka – automaticky podľa TV",
        "OK – save · Back – cancel · 0 or Menu – automatic from the TV",
    ),
    (
        "nastavenia.vzhlad.automaticky",
        "Automaticky (podle období)",
        "Automaticky (podľa obdobia)",
        "Automatic (by season)",
    ),
    ("nastavenia.vzhlad.automaticky_kratko", "Automaticky", "Automaticky", "Automatic"),
    ("nastavenia.vzhlad.zima", "Zima (Zimní orchidej)", "Zima (Zimná orchidea)", "Winter (Winter orchid)"),
    ("nastavenia.vzhlad.zima_kratko", "Zima", "Zima", "Winter"),
    ("nastavenia.vzhlad.jar", "Jaro (Jarní orchidej)", "Jar (Jarná orchidea)", "Spring (Spring orchid)"),
    ("nastavenia.vzhlad.jar_kratko", "Jaro", "Jar", "Spring"),
    ("nastavenia.vzhlad.leto", "Léto (Letní orchidej)", "Leto (Letná orchidea)", "Summer (Summer orchid)"),
    ("nastavenia.vzhlad.leto_kratko", "Léto", "Leto", "Summer"),
    (
        "nastavenia.vzhlad.jesen",
        "Podzim (Podzimní orchidej)",
        "Jeseň (Jesenná orchidea)",
        "Autumn (Autumn orchid)",
    ),
    ("nastavenia.vzhlad.jesen_kratko", "Podzim", "Jeseň", "Autumn"),
    (
        "nastavenia.vzhlad.vianoce",
        "Vánoce (Vánoční orchidej)",
        "Vianoce (Vianočná orchidea)",
        "Christmas (Christmas orchid)",
    ),
    ("nastavenia.vzhlad.vianoce_kratko", "Vánoce", "Vianoce", "Christmas"),
    // H201 (A, d2): sviatky bez tvorivého mena – Valentín, MDŽ, Veľká noc
    ("nastavenia.vzhlad.valentin", "Valentýn", "Valentín", "Valentine's Day"),
    ("nastavenia.vzhlad.valentin_kratko", "Valentýn", "Valentín", "Valentine's Day"),
    ("nastavenia.vzhlad.mdz", "MDŽ", "MDŽ", "Women's Day"),
    ("nastavenia.vzhlad.mdz_kratko", "MDŽ", "MDŽ", "Women's Day"),
    ("nastavenia.vzhlad.velka_noc", "Velikonoce", "Veľká noc", "Easter"),
    ("nastavenia.vzhlad.velka_noc_kratko", "Velikonoce", "Veľká noc", "Easter"),
    ("nastavenia.vzhlad.bezny", "Běžný (bez ozdob)", "Bežný (bez ozdôb)", "Plain (no decorations)"),
    ("nastavenia.vzhlad.bezny_kratko", "Běžný", "Bežný", "Plain"),
    ("nastavenia.setric.druh", "Spořič", "Šetrič", "Screen saver"),
    ("nastavenia.setric.nocna", "Noční orchidej", "Nočná orchidea", "Night orchid"),
    ("nastavenia.setric.album", "Rodinné album", "Rodinný album", "Family album"),
    // H173 (vlastník 9. 12., bod 44): čierna obrazovka ako voľba šetriča a šetrič hneď na vyskúšanie
    ("nastavenia.setric.cierna", "Černá obrazovka", "Čierna obrazovka", "Black screen"),
    ("nastavenia.setric.ukazka", "Vyzkoušet spořič", "Vyskúšať šetrič", "Try the screen saver"),
    ("nastavenia.setric.spustit", "Spustit", "Spustiť", "Start"),
    ("nastavenia.setric.po", "Zapnout po", "Zapnúť po", "Start after"),
    // H216: aj pozadie filmu a druh pri striedaní – „Obrázok každých“ (aj 2 h – 1 týždeň)
    ("nastavenia.setric.interval", "Obrázek každých", "Obrázok každých", "Picture every"),
    ("nastavenia.setric.h", "{n} h", "{n} h", "{n} h"),
    ("nastavenia.setric.den", "1 den", "1 deň", "1 day"),
    ("nastavenia.setric.tyzden", "1 týden", "1 týždeň", "1 week"),
    // H216 (vlastník 10. 12.): obrázok sa mení spolu so vzhľadom podľa ročného obdobia
    (
        "nastavenia.setric.obdobie",
        "Automaticky podle období",
        "Automaticky podľa obdobia",
        "Automatically by season",
    ),
    // H216 (vlastník 9. 12., bod 41b, d): filmy zo servera médií, striedanie šetričov
    ("nastavenia.setric.filmy", "Filmy z Kinovny", "Filmy z Kinovne", "Films from Kinovna"),
    ("nastavenia.setric.striedat", "Střídat spořiče", "Striedať šetriče", "Rotate screen savers"),
    ("nastavenia.setric.striedaju_sa", "Střídají se", "Striedajú sa", "Rotating"),
    ("nastavenia.setric.kratko.nocna", "Orchidej", "Orchidea", "Orchid"),
    ("nastavenia.setric.kratko.album", "Album", "Album", "Album"),
    ("nastavenia.setric.kratko.filmy", "Filmy", "Filmy", "Films"),
    // H240: šetriče s fotkami z voľných zdrojov (Wikimedia Commons) – balíky zip
    ("nastavenia.setric.fotky_slovensko", "Fotky – Slovensko", "Fotky – Slovensko", "Photos – Slovakia"),
    (
        "nastavenia.setric.fotky_zem",
        "Fotky – Země z vesmíru",
        "Fotky – Zem z vesmíru",
        "Photos – Earth from space",
    ),
    ("nastavenia.setric.kratko.slovensko", "Slovensko", "Slovensko", "Slovakia"),
    ("nastavenia.setric.kratko.zem", "Země", "Zem", "Earth"),
    // H241: šetriče s umením (voľné diela z múzeí a Webu umenia) a súkromný balík do Albumu
    ("nastavenia.setric.maliarstvo", "Světové malířství", "Svetové maliarstvo", "World painting"),
    ("nastavenia.setric.slovenske_umenie", "Slovenské umění", "Slovenské umenie", "Slovak art"),
    ("nastavenia.setric.kratko.maliarstvo", "Malířství", "Maliarstvo", "Painting"),
    ("nastavenia.setric.kratko.umenie", "Slovenské umění", "Slovenské umenie", "Slovak art"),
    ("nastavenia.setric.kratko.vsetky", "Všechny spořiče", "Všetky šetriče", "All screen savers"),
    ("nastavenia.album.sukromne", "Soukromé fotky", "Súkromné fotky", "Private photos"),
    (
        "nastavenia.album.sukromne.import",
        "Importovat soukromý balíček do Alba",
        "Import súkromného balíka do Albumu",
        "Import private package into Album",
    ),
    // H429: fotorámik z mobilu – fotky z telefónu v domácej sieti rovno do Albumu (úkon riadka Súkromné fotky)
    (
        "nastavenia.album.telefon",
        "Poslat fotky a hudbu z telefonu nebo PC",
        "Poslať fotky a hudbu z telefónu alebo PC",
        "Send photos and music from phone or PC",
    ),
    (
        "fotky_tel.nadpis",
        "Poslat fotky, hudbu a videa z telefonu nebo PC",
        "Poslať fotky, hudbu a videá z telefónu alebo PC",
        "Send photos, music and videos from phone or PC",
    ),
    (
        "fotky_tel.krok1",
        "1. Telefon nebo PC připojte do stejné domácí sítě (Wi-Fi) jako krabičku.",
        "1. Telefón alebo PC pripojte do tej istej domácej siete (Wi-Fi) ako krabičku.",
        "1. Connect your phone or PC to the same home network (Wi-Fi) as the box.",
    ),
    (
        "fotky_tel.krok2",
        "2. Fotoaparátem telefonu načtěte kód QR vpravo. Nebo otevřete adresu níže a zadejte kód:",
        "2. Fotoaparátom telefónu načítajte kód QR vpravo. Alebo otvorte adresu nižšie a zadajte kód:",
        "2. Scan the QR code on the right with your phone camera. Or open the address below and enter the code:",
    ),
    (
        "fotky_tel.krok3",
        "3. Vyberte soubory nebo celé složky a zvolte Přenést. Fotky uvidíte ve spořiči Album – vše zůstane jen v krabičce.",
        "3. Vyberte súbory alebo celé priečinky a zvoľte Preniesť. Fotky uvidíte v šetriči Album – všetko ostane len v krabičke.",
        "3. Pick files or whole folders and choose Transfer. Photos appear in the Album screen saver – everything stays in the box.",
    ),
    (
        "fotky_tel.prijate",
        "Přijato: {n} ({velkost})",
        "Prijaté: {n} ({velkost})",
        "Received: {n} ({velkost})",
    ),
    ("fotky_tel.rovnake", "už na kartě: {n}", "už na karte: {n}", "already on the card: {n}"),
    ("fotky_tel.zmazane", "smazáno: {n} ({velkost})", "zmazané: {n} ({velkost})", "deleted: {n} ({velkost})"),
    (
        "fotky_tel.vybrane",
        "Vybráno: {n} souborů, {velkost}",
        "Vybrané: {n} súborov, {velkost}",
        "Selected: {n} files, {velkost}",
    ),
    ("fotky_tel.preskoci", "přeskočí se: {n}", "preskočí sa: {n}", "skipped: {n}"),
    ("fotky_tel.volne", "volné {velkost}", "voľné {velkost}", "free {velkost}"),
    ("fotky_tel.ostane", "zbude {velkost}", "ostane {velkost}", "left {velkost}"),
    ("fotky_tel.nezmesti", "nevejde se celé", "nezmestí sa celé", "does not fit entirely"),
    ("fotky_tel.odmietnute", "nepřijaté: {n}", "neprijaté: {n}", "not accepted: {n}"),
    (
        "fotky_tel.bez_karty",
        // H455 (posudok Fable 25. 12.): bez „2. oddielu“ – technický pojem
        "Na kartě není místo na fotky. Je karta v krabičce? OK – zkusit znovu.",
        "Na karte nie je miesto na fotky. Je karta v krabičke? OK – skúsiť znova.",
        "There is no room for photos on the card. Is the card in the box? OK – try again.",
    ),
    ("nastavenia.setric.baliky", "Balíčky spořiče", "Balíky šetriča", "Screen saver packages"),
    (
        "nastavenia.setric.baliky.import",
        "Importovat balíček z USB",
        "Importovať balík z USB",
        "Import package from USB",
    ),
    (
        "nastavenia.setric.baliky.export",
        "Exportovat spořiče na USB",
        "Exportovať šetriče na USB",
        "Export screen savers to USB",
    ),
    (
        "nastavenia.setric.filmy.poznamka",
        "Pozadí filmů, které krabička už má v paměti (otevřené v Kinovně) – spořič nic nestahuje.",
        "Pozadia filmov, ktoré krabička už má v pamäti (otvorené v Kinovni) – šetrič nič nesťahuje.",
        "Backdrops of films the box already keeps (opened in Kinovna) – nothing is downloaded.",
    ),
    // H191 (krok 1 návrhu H185 §4.4): hodiny a prelínanie v jednom riadku „Na obrázku“
    ("nastavenia.setric.na_obrazku", "Na obrázku", "Na obrázku", "On the picture"),
    ("nastavenia.setric.na_obrazku.hodiny", "Hodiny", "Hodiny", "Clock"),
    (
        "nastavenia.setric.na_obrazku.hodiny_prelinanie",
        "Hodiny a prolínání",
        "Hodiny a prelínanie",
        "Clock and crossfade",
    ),
    ("nastavenia.setric.na_obrazku.bez_hodin", "Bez hodin", "Bez hodín", "No clock"),
    (
        "nastavenia.setric.na_obrazku.bez_hodin_prelinanie",
        "Bez hodin, s prolínáním",
        "Bez hodín, s prelínaním",
        "No clock, with crossfade",
    ),
    ("nastavenia.setric.min", "{n} min", "{n} min", "{n} min"),
    ("nastavenia.setric.s", "{n} s", "{n} s", "{n} s"),
    // H164 (A, kontrola šetriča): poznámka pod riadkami albumu – kam dať fotky
    (
        "nastavenia.setric.album.poznamka",
        "Fotky dejte na kartu do složky ORCHIDEA/ALBUM (2. oddíl, JPEG a PNG, i podsložky). Bez fotek se ukáže Noční orchidej.",
        "Fotky dajte na kartu do priečinka ORCHIDEA/ALBUM (2. oddiel, JPEG a PNG, aj podpriečinky). Bez fotiek sa ukáže Nočná orchidea.",
        "Put photos on the card in the folder ORCHIDEA/ALBUM (2nd partition, JPEG and PNG, subfolders too). Without photos, Night orchid is shown.",
    ),
    ("nastavenia.skupina.api", "API tokeny", "API tokeny", "API tokens"),
    (
        "nastavenia.api.telefon",
        "Zadat nastavení z telefonu nebo PC",
        "Zadať nastavenia z telefónu alebo PC",
        "Enter settings from a phone or PC",
    ),
    ("nastavenia.api.tmdb", "TMDB", "TMDB", "TMDB"),
    ("nastavenia.api.sledovanie", "Služba sledování", "Služba sledovania", "Watch tracking service"),
    (
        "nastavenia.api.poznamka",
        "Tři způsoby: z telefonu nebo PC (řádek výše), soubor API-TOKENY.TXT na kartě (1. oddíl), ORCHIDEA Zapisovač na PC (Nastavení krabičky).",
        "Tri spôsoby: z telefónu alebo PC (riadok vyššie), súbor API-TOKENY.TXT na karte (1. oddiel), ORCHIDEA Zapisovač na PC (Nastavenie krabičky).",
        "Three ways: from a phone or PC (row above), the file API-TOKENY.TXT on the card (1st partition), ORCHIDEA Zapisovač on a PC (Box setup).",
    ),
    ("nastavenia.api.zadany", "zadaný", "zadaný", "set"),
    ("nastavenia.api.nezadany", "nezadaný", "nezadaný", "not set"),
    ("nastavenia.api.zadat", "Zadat ovladačem", "Zadať ovládačom", "Enter with remote"),
    ("nastavenia.api.zmenit", "Změnit ovladačem", "Zmeniť ovládačom", "Change with remote"),
    ("nastavenia.api.odobrat", "Odebrat", "Odobrať", "Remove"),
    ("nastavenia.api.novy_kod", "Nový kód", "Nový kód", "New code"),
    ("nastavenia.api.znova", "Zkusit znovu", "Skúsiť znova", "Try again"),
    ("nastavenia.api.hotovo", "Hotovo", "Hotovo", "Done"),
    ("nastavenia.api.zavriet", "Zavřít", "Zavrieť", "Close"),
    (
        "nastavenia.api.bez_siete",
        "Krabička není připojená do domácí sítě. Připojte ji kabelem nebo přes Wi-Fi a zkuste znovu.",
        "Krabička nie je pripojená do domácej siete. Pripojte ju káblom alebo cez Wi-Fi a skúste znova.",
        "The box is not connected to your home network. Connect it by cable or Wi-Fi and try again.",
    ),
    (
        "nastavenia.api.spustam",
        "Připravuji adresu a kód…",
        "Pripravujem adresu a kód…",
        "Preparing the address and code…",
    ),
    (
        "nastavenia.api.krok1",
        "1. V telefonu nebo PC ve stejné domácí síti otevřete v prohlížeči adresu:",
        "1. V telefóne alebo PC v tej istej domácej sieti otvorte v prehliadači adresu:",
        "1. On a phone or PC on the same home network, open this address in a browser:",
    ),
    (
        "nastavenia.api.krok2",
        "2. Zadejte tento kód a pak tokeny – všechny najednou na jedné stránce:",
        "2. Zadajte tento kód a potom tokeny – všetky naraz na jednej stránke:",
        "2. Enter this code, then the tokens – all at once on one page:",
    ),
    (
        "nastavenia.api.krok1_kratko",
        "1. V prohlížeči v domácí síti otevřete:",
        "1. V prehliadači v domácej sieti otvorte:",
        "1. On your home network, open in a browser:",
    ),
    (
        "nastavenia.api.krok2_kratko",
        "2. Zadejte kód a tokeny:",
        "2. Zadajte kód a tokeny:",
        "2. Enter the code and tokens:",
    ),
    (
        "nastavenia.api.plati_min",
        "Kód platí ještě {min} min, dokud je tato obrazovka otevřená.",
        "Kód platí ešte {min} min, kým je táto obrazovka otvorená.",
        "The code is valid for {min} more min while this screen is open.",
    ),
    (
        "nastavenia.api.plati_menej",
        "Kód platí ještě necelou minutu.",
        "Kód platí ešte necelú minútu.",
        "The code is valid for less than a minute.",
    ),
    ("nastavenia.api.overuje", "Ověřuji a ukládám…", "Overujem a ukladám…", "Checking and saving…"),
    (
        "nastavenia.api.ulozene",
        "Uloženo. Stránku v telefonu můžete zavřít.",
        "Uložené. Stránku v telefóne môžete zavrieť.",
        "Saved. You can close the page on your phone.",
    ),
    (
        "nastavenia.api.zly_kod",
        "Nesprávný kód – zbývá pokusů: {n}",
        "Nesprávny kód – zostáva pokusov: {n}",
        "Wrong code – attempts left: {n}",
    ),
    (
        "nastavenia.api.vyprsal",
        "Kód vypršel. OK – nový kód.",
        "Kód vypršal. OK – nový kód.",
        "The code has expired. OK – new code.",
    ),
    (
        "nastavenia.api.zablokovane",
        "Příliš mnoho nesprávných kódů. OK – nový kód.",
        "Priveľa nesprávnych kódov. OK – nový kód.",
        "Too many wrong codes. OK – new code.",
    ),
    ("nastavenia.api.tmdb_kluc", "Klíč TMDB", "Kľúč TMDB", "TMDB key"),
    (
        "nastavenia.api.tmdb_navod",
        "Klíč API (32 znaků) nebo token pro čtení ze stránky themoviedb.org – Nastavení – API.",
        "Kľúč API (32 znakov) alebo token na čítanie zo stránky themoviedb.org – Nastavenia – API.",
        "API key (32 characters) or read access token from themoviedb.org – Settings – API.",
    ),
    (
        "nastavenia.api.adresa",
        "Adresa služby sledování",
        "Adresa služby sledovania",
        "Tracking service address",
    ),
    (
        "nastavenia.api.adresa_navod",
        "Adresa, kterou vám dala služba (https:// nemusíte psát).",
        "Adresa, ktorú vám dala služba (https:// nemusíte písať).",
        "The address your service gave you (https:// is optional).",
    ),
    ("nastavenia.api.token", "Osobní token", "Osobný token", "Personal token"),
    (
        "nastavenia.api.token_navod",
        "Token si vytvoříte na stránce služby. Pohodlnější je zadat ho z telefonu nebo PC.",
        "Token si vytvoríte na stránke služby. Pohodlnejšie je zadať ho z telefónu alebo PC.",
        "Create the token on the service's website. It's easier to enter it from a phone or PC.",
    ),
    (
        "nastavenia.api.chyba.tmdb_tvar",
        "Klíč TMDB nemá správný tvar.",
        "Kľúč TMDB nemá správny tvar.",
        "The TMDB key has the wrong format.",
    ),
    (
        "nastavenia.api.chyba.adresa_tvar",
        "Adresa služby není správná.",
        "Adresa služby nie je správna.",
        "The service address is not valid.",
    ),
    (
        "nastavenia.api.chyba.token_tvar",
        "Token nemá správný tvar.",
        "Token nemá správny tvar.",
        "The token has the wrong format.",
    ),
    (
        "nastavenia.api.chyba.neplatne",
        "Služba ho odmítla – neplatí.",
        "Služba ho odmietla – neplatí.",
        "The service rejected it – not valid.",
    ),
    (
        "nastavenia.api.chyba.ulozenie",
        "Uložení se nepodařilo (karta).",
        "Uloženie sa nepodarilo (karta).",
        "Saving failed (card).",
    ),
    (
        "nastavenia.potvrdenie.otazka",
        "Ponechat toto rozlišení?",
        "Ponechať toto rozlíšenie?",
        "Keep this resolution?",
    ),
    (
        "nastavenia.potvrdenie.popis",
        "Když nic nestisknete, za {s}\u{a0}s se vrátí původní rozlišení.",
        "Ak nič nestlačíte, o {s}\u{a0}s sa vráti pôvodné rozlíšenie.",
        "If you press nothing, the previous resolution returns in {s}\u{a0}s.",
    ),
    ("nastavenia.potvrdenie.ponechat", "Ponechat", "Ponechať", "Keep"),
    ("nastavenia.potvrdenie.vratit", "Vrátit", "Vrátiť", "Revert"),
    ("iptv.stanice.hladat", "Hledat", "Hľadať", "Search"),
    ("iptv.stanice.vysledky", "Výsledky", "Výsledky", "Results"),
    ("iptv.stanice.oblubene", "Oblíbené", "Obľúbené", "Favourites"),
    ("iptv.stanice.vsetky", "Všechny", "Všetky", "All"),
    (
        "iptv.stanice.ziadne_oblubene",
        "Zatím žádné oblíbené stanice – přidáte je tlačítkem Nabídka (tři čárky) na stanici.",
        "Zatiaľ žiadne obľúbené stanice – pridáte ich tlačidlom Ponuka (tri čiarky) na stanici.",
        "No favourite channels yet – add them with the Menu button (three lines) on a channel.",
    ),
    (
        "iptv.stanice.ziadna_historia",
        "Zatím jste nesledovali žádnou stanici.",
        "Zatiaľ ste nepozerali žiadnu stanicu.",
        "You haven't watched any channel yet.",
    ),
    ("iptv.stanice.nic", "Nic se nenašlo.", "Nič sa nenašlo.", "Nothing found."),
    ("iptv.stanice.hladam", "Hledám…", "Hľadám…", "Searching…"),
    ("iptv.stanice.dalej", "Dále {cas} · {nazov}", "Ďalej {cas} · {nazov}", "Next {cas} · {nazov}"),
    ("iptv.stanice.teraz", "Teď {cas} · {nazov}", "Teraz {cas} · {nazov}", "Now {cas} · {nazov}"),
    // Živá TV – prepínač zobrazenia (vlastník 7. 12. 21:15)
    ("iptv.ziva.mriezka", "Mřížka", "Mriežka", "Grid"),
    ("iptv.ziva.riadky", "Řádky", "Riadky", "List"),
    ("iptv.stanice.bez_programu", "Bez programu", "Bez programu", "No programme guide"),
    (
        "iptv.stanice.napoveda",
        "OK – přehrát · Nabídka – oblíbená · CH +/- – strana · Zpět – zavřít",
        "OK – prehrať · Ponuka – obľúbená · CH +/- – strana · Späť – zavrieť",
        "OK – play · Menu – favourite · CH +/- – page · Back – close",
    ),
    ("iptv.stanice.hladat_nadpis", "Hledat stanici", "Hľadať stanicu", "Search channels"),
    (
        "iptv.stanice.hladat_navod",
        "Stačí část jména, na diakritice nezáleží.",
        "Stačí časť mena, na diakritike nezáleží.",
        "Part of the name is enough; accents do not matter.",
    ),
    (
        "iptv.chyba.adresa",
        "Adresa není platná nebo server neodpovídá.",
        "Adresa nie je platná alebo server neodpovedá.",
        "The address is not valid or the server does not respond.",
    ),
    (
        "iptv.chyba.prihlasenie",
        "Server odmítl jméno nebo heslo.",
        "Server odmietol meno alebo heslo.",
        "The server rejected the user name or password.",
    ),
    (
        "iptv.chyba.zoznam",
        "Seznam stanic se nepodařilo přečíst.",
        "Zoznam staníc sa nepodarilo prečítať.",
        "The channel list could not be read.",
    ),
    ("s3.osd.kapitola", "Kapitola {n}", "Kapitola {n}", "Chapter {n}"),
    // server médií S3 – prepojenie účtu služby kódom (meno služby dodá server)
    ("s3.prepojenie.nadpis", "Propojit účet služby", "Prepojiť účet služby", "Link service account"),
    (
        "s3.prepojenie.navod",
        "Otevřete v telefonu adresu nebo kód QR a zadejte kód:",
        "Otvorte v telefóne adresu alebo kód QR a zadajte kód:",
        "Open the address or QR code on your phone and enter the code:",
    ),
    ("s3.prepojenie.qr", "Načtěte telefonem", "Načítajte telefónom", "Scan with your phone"),
    (
        "s3.prepojenie.prepojene",
        "Propojeno s účtem {ucet}.",
        "Prepojené s účtom {ucet}.",
        "Linked to account {ucet}.",
    ),
    ("s3.prepojenie.prepojene_bez", "Účet je propojený.", "Účet je prepojený.", "The account is linked."),
    ("s3.prepojenie.hotovo", "OK – hotovo", "OK – hotovo", "OK – done"),
    (
        "s3.prepojenie.odmietnute",
        "Propojení bylo odmítnuto.",
        "Prepojenie bolo odmietnuté.",
        "Linking was declined.",
    ),
    ("s3.prepojenie.novy_kod", "OK – nový kód", "OK – nový kód", "OK – new code"),
    // server médií S3 – nastavenia
    ("s3.nastavenia.nadpis", "Nastavení", "Nastavenia", "Settings"),
    ("s3.nastavenia.prehravanie", "Přehrávání", "Prehrávanie", "Playback"),
    ("s3.nastavenia.sluzby", "Propojené služby", "Prepojené služby", "Linked services"),
    ("s3.nastavenia.jazyk_zvuku", "Jazyk zvuku", "Jazyk zvuku", "Audio language"),
    ("s3.nastavenia.jazyk_titulkov", "Jazyk titulků", "Jazyk titulkov", "Subtitle language"),
    ("s3.nastavenia.velkost_titulkov", "Velikost titulků", "Veľkosť titulkov", "Subtitle size"),
    ("s3.nastavenia.male", "Malé", "Malé", "Small"),
    ("s3.nastavenia.stredne", "Střední", "Stredné", "Medium"),
    ("s3.nastavenia.velke", "Velké", "Veľké", "Large"),
    ("s3.nastavenia.povodny", "Původní", "Pôvodný", "Original"),
    // H193 (vlastník 10. 12. 18:51): predvolená voľba jazyka zvuku a titulkov
    ("s3.nastavenia.inteligentny", "Inteligentní výběr", "Inteligentný výber", "Smart choice"),
    (
        "s3.nastavenia.inteligentny_popis",
        "Zvuk CZ, SK, EN; k cizímu zvuku titulky CZ/SK",
        "Zvuk CZ, SK, EN; k cudziemu zvuku titulky CZ/SK",
        "Audio CZ, SK, EN; CZ/SK subtitles for foreign audio",
    ),
    ("s3.nastavenia.prepojena", "Propojeno", "Prepojené", "Linked"),
    ("s3.nastavenia.neprepojena", "Nepropojeno", "Neprepojené", "Not linked"),
    ("s3.nastavenia.na_webe", "Na webu serveru", "Na webe servera", "On the server's website"),
    // H194: ostatné rozšírenia servera (bez prepojenia kódom) sa v TV neukazujú
    (
        "s3.nastavenia.dalsie_na_webe",
        "Další služby serveru nastavíte na webu serveru",
        "Ďalšie služby servera nastavíte na webe servera",
        "Set up other server services on the server's website",
    ),
    ("s3.nastavenia.adresa", "Adresa serveru", "Adresa servera", "Server address"),
    ("s3.nastavenia.odhlasit", "Odhlásit televizor", "Odhlásiť televízor", "Sign out this TV"),
    ("s3.nastavenia.zrusit", "Zrušit", "Zrušiť", "Cancel"),
    (
        "s3.nastavenia.odhlasit_otazka",
        "Odhlásit televizor z Kinovny? Pro další přehrávání ho bude třeba znovu spárovat kódem.",
        "Odhlásiť televízor z Kinovne? Na ďalšie prehrávanie ho bude treba znova spárovať kódom.",
        "Sign this TV out of Kinovna? You will need to pair it again with a code to play.",
    ),
    // H215 (vlastník 10. 12. 18:59, 11. 12. 09:10): verzia filmu, seriály a riadky Domova S3 – predvolene inteligentne
    ("s3.nastavenia.verzia", "Verze filmu", "Verzia filmu", "Film version"),
    ("s3.nastavenia.verzia_inteligentna", "Inteligentní", "Inteligentná", "Smart"),
    ("s3.nastavenia.verzia_fhd", "FHD", "FHD", "FHD"),
    ("s3.nastavenia.verzia_hd", "HD", "HD", "HD"),
    ("s3.nastavenia.verzia_4k", "4K", "4K", "4K"),
    (
        "s3.nastavenia.verzia_popis",
        "Dabing CZ, SK, pak FHD, HD, nižší, 4K",
        "Dabing CZ, SK, potom FHD, HD, nižšia, 4K",
        "CZ, SK dub, then FHD, HD, lower, 4K",
    ),
    (
        "s3.nastavenia.verzia_popis_pevna",
        "Zvolené rozlišení, jinak nejbližší",
        "Zvolené rozlíšenie, inak najbližšie",
        "Chosen resolution, otherwise the nearest",
    ),
    ("s3.nastavenia.serialy", "Seriály", "Seriály", "Series"),
    ("s3.nastavenia.serialy_inteligentne", "Inteligentně", "Inteligentne", "Smart"),
    ("s3.nastavenia.serialy_bez_prestavky", "Bez přestávky", "Bez prestávky", "Non-stop"),
    ("s3.nastavenia.serialy_vypnute", "Vypnuto", "Vypnuté", "Off"),
    (
        "s3.nastavenia.serialy_popis",
        "Další díl sám po 10 s, po 5 dílech otázka",
        "Ďalší diel sám po 10 s, po 5 dieloch otázka",
        "Next episode in 10 s, asks after 5 episodes",
    ),
    (
        "s3.nastavenia.serialy_popis_bez_prestavky",
        "Další díl sám po 10 s i celou noc",
        "Ďalší diel sám po 10 s aj celú noc",
        "Next episode in 10 s, all night long",
    ),
    (
        "s3.nastavenia.serialy_popis_vypnute",
        "Další díl jen tlačítkem, stopy podle výběru výše",
        "Ďalší diel len tlačidlom, stopy podľa výberu vyššie",
        "Next episode by button, tracks as chosen above",
    ),
    // H238 (vlastník 11. 12.): „Domov S3“ → „<meno S3 z dlaždice> – menu“, bez mena „S3 – menu“
    ("s3.nastavenia.domov", "S3 – menu", "S3 – menu", "S3 – menu"),
    ("s3.nastavenia.domov_menu", "{meno} – menu", "{meno} – menu", "{meno} – menu"),
    // H238: stĺpce Moje zoznamy
    ("s3.nastavenia.zoznamy", "Moje seznamy", "Moje zoznamy", "My lists"),
    ("s3.nastavenia.zoznamy_3", "3 sloupce", "3 stĺpce", "3 columns"),
    ("s3.nastavenia.zoznamy_4", "4 sloupce", "4 stĺpce", "4 columns"),
    ("s3.nastavenia.domov_hodnota", "{zap} z {vsetky}", "{zap} z {vsetky}", "{zap} of {vsetky}"),
    (
        "s3.nastavenia.domov_popis",
        "Řádky Domova zapnout, vypnout a seřadit",
        "Riadky Domova zapnúť, vypnúť a zoradiť",
        "Turn Home rows on or off and reorder them",
    ),
    (
        "s3.nastavenia.domov_napoveda",
        "OK: zapnout či vypnout · Vpravo: přesunout šipkami, OK pustí",
        "OK: zapnúť či vypnúť · Vpravo: presunúť šípkami, OK pustí",
        "OK: on or off · Right: move with the arrows, OK drops",
    ),
    // H206 (vlastník 10. 12. 19:34–19:42): tematické zoznamy – blok v ľavom menu S3 a Nastavenia S3
    ("s3.tematicke.nadpis", "Tematické seznamy", "Tematické zoznamy", "Themed lists"),
    (
        "s3.tematicke.popis",
        "Doporučení podle období a svátku v menu",
        "Odporúčania podľa obdobia a sviatku v menu",
        "Picks by season and holiday in the menu",
    ),
    ("s3.tematicke.zapnute", "Zapnuto · v menu {pocet}", "Zapnuté · v menu {pocet}", "On · {pocet} in menu"),
    ("s3.tematicke.vypnute", "Vypnuto", "Vypnuté", "Off"),
    ("s3.tematicke.blok", "Zobrazit v levém menu", "Zobraziť v ľavom menu", "Show in the left menu"),
    ("s3.tematicke.teraz", "v menu", "v menu", "in menu"),
    ("s3.tematicke.mimo", "mimo období", "mimo obdobia", "out of season"),
    ("s3.tematicke.bez_zoznamu", "není v knihovně", "nie je v knižnici", "not in library"),
    ("s3.tematicke.bez_terminov", "bez termínů", "bez termínov", "no dates"),
    // H214: verejný zoznam v období – krabička jeho tituly v knižnici ešte hľadá
    ("s3.tematicke.hlada", "hledá se v knihovně", "hľadá sa v knižnici", "searching library"),
    (
        "s3.tematicke.subor",
        "Seznamy přicházejí s aktualizací systému; ukážou se jen tituly z vaší knihovny",
        "Zoznamy prichádzajú s aktualizáciou systému; ukážu sa len tituly z vašej knižnice",
        "Lists come with system updates; only titles from your library are shown",
    ),
    // server médií S3 – knižnica a hľadanie
    // knižnica – zoradenie, filtre, náhodný výber (postreh vlastníka 7. 12.; H121 – „Filtre:“, pomlčka)
    ("s3.kniznica.t.pridane_nove", "Přidané – nejnovější", "Pridané – najnovšie", "Added – newest"),
    ("s3.kniznica.t.pridane_stare", "Přidané – nejstarší", "Pridané – najstaršie", "Added – oldest"),
    ("s3.kniznica.t.rok_nove", "Rok – nejnovější", "Rok – najnovšie", "Year – newest"),
    ("s3.kniznica.t.rok_stare", "Rok – nejstarší", "Rok – najstaršie", "Year – oldest"),
    ("s3.kniznica.t.nazov_az", "Název – A–Z", "Názov – A–Z", "Title – A–Z"),
    ("s3.kniznica.t.nazov_za", "Název – Z–A", "Názov – Z–A", "Title – Z–A"),
    ("s3.kniznica.t.hodnotenie_naj", "Hodnocení – nejvyšší", "Hodnotenie – najvyššie", "Rating – highest"),
    ("s3.kniznica.t.hodnotenie_slabe", "Hodnocení – nejnižší", "Hodnotenie – najnižšie", "Rating – lowest"),
    ("s3.kniznica.filtre", "Filtry", "Filtre", "Filters"),
    ("s3.kniznica.filtre_nadpis", "Filtry:", "Filtre:", "Filters:"),
    ("s3.nahodny.nadpis", "Filtry náhodného výběru", "Filtre náhodného výberu", "Random pick filters"),
    ("s3.nahodny.vybrat", "Vybrat náhodný titul", "Vybrať náhodný titul", "Pick a random title"),
    // H172: obrazovka Náhodný výber
    ("s3.nahodny.zobrazit", "Zobrazit návrhy", "Zobraziť návrhy", "Show suggestions"),
    ("s3.oblubene.pridane", "Přidáno do Oblíbených", "Pridané do Obľúbených", "Added to Favourites"),
    ("s3.oblubene.odobrate", "Odebráno z Oblíbených", "Odobraté z Obľúbených", "Removed from Favourites"),
    // H248 (vlastník 12. 12. 11:43): Obľúbené – Vymazať všetko (potvrdenie, priebeh, výsledok)
    ("s3.oblubene.vymazat_vsetko", "Smazat vše", "Vymazať všetko", "Clear all"),
    (
        "s3.oblubene.vymazat_otazka",
        "Smazat všechny oblíbené? ({n})",
        "Vymazať všetky obľúbené? ({n})",
        "Clear all favourites? ({n})",
    ),
    ("s3.oblubene.vymazat_navod", "Nelze vrátit zpět.", "Nedá sa to vrátiť.", "This cannot be undone."),
    ("s3.oblubene.nie", "Ne", "Nie", "No"),
    ("s3.oblubene.ano", "Ano", "Áno", "Yes"),
    ("s3.oblubene.mazem", "Mažu {i} z {n}…", "Mažem {i} z {n}…", "Removing {i} of {n}…"),
    ("s3.oblubene.zastavujem", "Zastavuji… ({i} z {n})", "Zastavujem… ({i} z {n})", "Stopping… ({i} of {n})"),
    (
        "s3.oblubene.mazem_spat",
        "Zpět – zastavit (smazané zůstanou smazané)",
        "Späť – zastaviť (vymazané ostanú vymazané)",
        "Back – stop (removed titles stay removed)",
    ),
    (
        "s3.oblubene.vymazane",
        "Smazáno z Oblíbených: {n}",
        "Vymazané z Obľúbených: {n}",
        "Removed from Favourites: {n}",
    ),
    ("s3.oblubene.nepodarilo", "{n} se nepodařilo", "{n} sa nepodarilo", "{n} failed"),
    ("s3.oblubene.zastavene", "Zastaveno", "Zastavené", "Stopped"),
    (
        "s3.oblubene.vymazat_nenacitane",
        "Oblíbené se nepodařilo načíst ze serveru",
        "Obľúbené sa nepodarilo načítať zo servera",
        "Could not load favourites from the server",
    ),
    // H194: označenie ukázané hneď server odmietol – stav späť
    (
        "s3.oznacenie.chyba",
        "Nepodařilo se – zkuste znovu",
        "Nepodarilo sa – skúste znova",
        "Failed – try again",
    ),
    // H172b: Vymazať filtre a Moje filtre (šablóny filtrov Náhodného výberu)
    ("s3.nahodny.vymazat", "Vymazat filtry", "Vymazať filtre", "Clear filters"),
    (
        "s3.nahodny.vymazane",
        "Filtry jsou vymazané. Zvolte Filtry, Moje filtry nebo Další návrhy.",
        "Filtre sú vymazané. Zvoľte Filtre, Moje filtre alebo Ďalšie návrhy.",
        "Filters cleared. Choose Filters, My filters or More suggestions.",
    ),
    ("s3.sablony.tlacidlo", "Moje filtry", "Moje filtre", "My filters"),
    ("s3.sablony.tlacidlo_meno", "Moje filtry:", "Moje filtre:", "My filters:"),
    ("s3.sablony.nadpis", "Moje filtry", "Moje filtre", "My filters"),
    (
        "s3.sablony.ulozit_sucasne",
        "+ Uložit současné filtry",
        "+ Uložiť súčasné filtre",
        "+ Save current filters",
    ),
    ("s3.sablony.upravit", "Upravit šablony…", "Upraviť šablóny…", "Edit templates…"),
    ("s3.sablony.upravit_nadpis", "Upravit šablony", "Upraviť šablóny", "Edit templates"),
    ("s3.sablony.premenovat", "Přejmenovat", "Premenovať", "Rename"),
    ("s3.sablony.zmazat", "Smazat", "Zmazať", "Delete"),
    ("s3.sablony.meno_nadpis", "Název šablony filtrů", "Meno šablóny filtrov", "Filter template name"),
    (
        "s3.sablony.navod",
        "Uloží se na kartě krabičky pro toto konto Kinovny",
        "Uloží sa na karte krabičky pre toto konto Kinovne",
        "Saved on the box card for this Kinovna account",
    ),
    ("s3.sablony.meno", "Název šablony", "Meno šablóny", "Template name"),
    ("s3.sablony.ulozit", "Uložit", "Uložiť", "Save"),
    (
        "s3.sablony.meno_existuje",
        "Šablona s tímto názvem už existuje.",
        "Šablóna s týmto menom už existuje.",
        "A template with this name already exists.",
    ),
    (
        "s3.sablony.plne",
        "Víc šablon se nevejde – smažte některou.",
        "Viac šablón sa nezmestí – niektorú zmažte.",
        "No room for more templates – delete one.",
    ),
    // H200 (nálezy H204): potvrdenie zmazania, nenačítané šablóny, neuložená zmena, súbor na USB kľúči
    ("s3.sablony.naozaj_zmazat", "Opravdu smazat", "Naozaj zmazať", "Really delete"),
    ("s3.sablony.zrusit", "Zrušit", "Zrušiť", "Cancel"),
    (
        "s3.sablony.nacitavam",
        "Šablony se načítají – zkuste to za chvíli",
        "Šablóny sa načítavajú – skúste o chvíľu",
        "Templates are loading – try again shortly",
    ),
    (
        "s3.sablony.nenacitane",
        "Šablony se nepodařilo načíst – zkuste znovu",
        "Šablóny sa nepodarilo načítať – skúste znova",
        "Could not load templates – try again",
    ),
    (
        "s3.sablony.neulozene",
        "Změna šablon se neuložila",
        "Zmena šablón sa neuložila",
        "Template change not saved",
    ),
    (
        "s3.sablony.subor_ulozeny_usb",
        "Šablony jsou v souboru MOJE-FILTRE.TXT na USB klíči",
        "Šablóny sú v súbore MOJE-FILTRE.TXT na USB kľúči",
        "Templates saved to MOJE-FILTRE.TXT on the USB stick",
    ),
    (
        "s3.sablony.subor_nie_je_usb",
        "Soubor MOJE-FILTRE.TXT na USB klíči není",
        "Súbor MOJE-FILTRE.TXT na USB kľúči nie je",
        "MOJE-FILTRE.TXT is not on the USB stick",
    ),
    // H200: súbor MOJE-FILTRE.TXT na 1. oddiele karty (USB kľúča) – export a import šablón filtrov
    (
        "s3.sablony.do_suboru",
        "Uložit do MOJE-FILTRE.TXT",
        "Uložiť do MOJE-FILTRE.TXT",
        "Save to MOJE-FILTRE.TXT",
    ),
    (
        "s3.sablony.zo_suboru",
        "Načíst z MOJE-FILTRE.TXT",
        "Načítať z MOJE-FILTRE.TXT",
        "Load from MOJE-FILTRE.TXT",
    ),
    (
        "s3.sablony.subor_ulozeny",
        "Šablony jsou v souboru MOJE-FILTRE.TXT na kartě",
        "Šablóny sú v súbore MOJE-FILTRE.TXT na karte",
        "Templates saved to MOJE-FILTRE.TXT on the card",
    ),
    (
        "s3.sablony.subor_nacitany",
        "Šablony načteny ze souboru MOJE-FILTRE.TXT",
        "Šablóny načítané zo súboru MOJE-FILTRE.TXT",
        "Templates loaded from MOJE-FILTRE.TXT",
    ),
    (
        "s3.sablony.subor_bez_novych",
        "V souboru MOJE-FILTRE.TXT nejsou nové šablony",
        "V súbore MOJE-FILTRE.TXT nie sú nové šablóny",
        "No new templates in MOJE-FILTRE.TXT",
    ),
    (
        "s3.sablony.subor_nie_je",
        "Soubor MOJE-FILTRE.TXT na kartě není",
        "Súbor MOJE-FILTRE.TXT na karte nie je",
        "MOJE-FILTRE.TXT is not on the card",
    ),
    (
        "s3.sablony.subor_nezapisany",
        "Soubor MOJE-FILTRE.TXT se nepodařilo zapsat",
        "Súbor MOJE-FILTRE.TXT sa nepodarilo zapísať",
        "Could not write MOJE-FILTRE.TXT",
    ),
    (
        "s3.sablony.subor_necitatelny",
        "Soubor MOJE-FILTRE.TXT se nepodařilo přečíst",
        "Súbor MOJE-FILTRE.TXT sa nepodarilo prečítať",
        "Could not read MOJE-FILTRE.TXT",
    ),
    ("s3.nahodny.dalsie", "Další návrhy", "Ďalšie návrhy", "More suggestions"),
    ("s3.nahodny.druh", "Druh", "Druh", "Type"),
    ("s3.nahodny.vsetko", "Vše", "Všetko", "All"),
    ("s3.nahodny.film", "Film", "Film", "Movie"),
    ("s3.nahodny.serial", "Seriál", "Seriál", "TV show"),
    ("s3.nahodny.pocet", "Počet návrhů", "Počet návrhov", "Number of suggestions"),
    ("s3.nahodny.ziadny_filter", "žádný filtr", "žiadny filter", "no filter"),
    ("s3.nahodny.vsetky_zrusit", "Vše (zrušit výběr)", "Všetky (zrušiť výber)", "All (clear selection)"),
    ("s3.nahodny.hladam", "Hledám…", "Hľadám…", "Searching…"),
    // H209 D2: poznámka v zozname Krajina pôvodu, kým tituly krajinu nemajú
    (
        "s3.nahodny.krajina_poznamka",
        "Země původu se zatím zjišťuje – zkuste to za chvíli.",
        "Krajina pôvodu sa zatiaľ zisťuje – skúste o chvíľu.",
        "The country of origin is still being looked up – try again shortly.",
    ),
    // H207: filter Krajina pôvodu, ale titulom krajinu server neposiela
    (
        "s3.nahodny.krajina_bez_udajov",
        "Země původu titulů se zatím zjišťuje – filtr země zatím nic nenajde.",
        "Krajina pôvodu titulov sa zatiaľ zisťuje – filter krajiny zatiaľ nič nenájde.",
        "The country of origin is still being looked up – the country filter finds nothing yet.",
    ),
    // H224: filter Krajina pôvodu – krajiny titulov sa ešte dopĺňajú (zberač), koľko ich už má
    (
        "s3.nahodny.krajiny_doplnaju",
        "Země původu titulů se ještě doplňují – zatím ji má {n} z {z} titulů. Zkuste to za chvíli.",
        "Krajiny pôvodu titulov sa ešte dopĺňajú – zatiaľ ju má {n} z {z} titulov. Skúste o chvíľu.",
        "Countries of origin are still being filled in – {n} of {z} titles have one so far. Try again shortly.",
    ),
    (
        "s3.nahodny.nic",
        "Pro tyto filtry se nic nenašlo. Upravte filtry.",
        "Pre tieto filtre sa nič nenašlo. Upravte filtre.",
        "Nothing found for these filters. Adjust the filters.",
    ),
    (
        "s3.nahodny.prilis_vela",
        "Příliš mnoho kombinací filtrů – zužte je.",
        "Príliš veľa kombinácií filtrov – zúžte ich.",
        "Too many filter combinations – narrow them down.",
    ),
    ("s3.kniznica.nahodne", "Náhodný výběr", "Náhodný výber", "Random pick"),
    (
        "s3.kniznica.nahodne_nic",
        "Nic se nenašlo – zkuste jiné filtry.",
        "Nič sa nenašlo – skúste iné filtre.",
        "Nothing found – try other filters.",
    ),
    ("s3.kniznica.f.zaner", "Žánr", "Žáner", "Genre"),
    ("s3.kniznica.f.krajina", "Země původu", "Krajina pôvodu", "Country of origin"),
    ("s3.kniznica.f.jazyk_zvuku", "Jazyk zvuku", "Jazyk zvuku", "Audio language"),
    ("s3.kniznica.f.jazyk_titulkov", "Jazyk titulků", "Jazyk titulkov", "Subtitle language"),
    // H411: jazyk, v ktorom bol titul natočený (TMDB original_language, Wikidata P364) – nie zvuková stopa
    ("s3.kniznica.f.jazyk_originalu", "Jazyk originálu", "Jazyk originálu", "Original language"),
    ("s3.kniznica.f.vsetky", "Vše", "Všetky", "All"),
    ("s3.kniznica.filmy", "Filmy", "Filmy", "Movies"),
    ("s3.kniznica.serialy", "Seriály", "Seriály", "TV shows"),
    ("s3.kniznica.hladat", "Hledat", "Hľadať", "Search"),
    ("s3.kniznica.nazov", "Název filmu nebo seriálu", "Názov filmu alebo seriálu", "Movie or show title"),
    ("s3.kniznica.medzera", "Mezera", "Medzera", "Space"),
    (
        "s3.kniznica.napiste",
        "Napište název – výsledky se ukážou zde.",
        "Napíšte názov – výsledky sa ukážu tu.",
        "Type a title – results appear here.",
    ),
    // H207: tlačidlo Hľadať (hlavička a kláves na klávesnici hľadania)
    ("s3.kniznica.hladat_tlacidlo", "Hledat", "Hľadať", "Search"),
    ("s3.kniznica.nic", "Nic se nenašlo.", "Nič sa nenašlo.", "Nothing found."),
    (
        "s3.kniznica.chyba",
        "Kinovna neodpovídá. Zkuste to znovu.",
        "Kinovna neodpovedá. Skúste to znova.",
        "Kinovna is not responding. Try again.",
    ),
    // H202 (vlastník 10. 12. 19:59): obľúbené živé stanice a obľúbené filmy a seriály zvlášť; H452 (25. 12.): v menu
    // jedna položka Obľúbené (`menu.oblubene`), v stĺpci záložky Filmy · Seriály · TV
    ("iptv.oblubene.tv", "TV", "TV", "TV"),
    ("iptv.vod.oblubene_filmy", "Oblíbené filmy", "Obľúbené filmy", "Favourite movies"),
    ("iptv.vod.oblubene_serialy", "Oblíbené seriály", "Obľúbené seriály", "Favourite shows"),
    (
        "iptv.vod.ziadne_oblubene",
        "Zatím žádné oblíbené – přidáte je tlačítkem Nabídka (tři čárky) na plakátu.",
        "Zatiaľ žiadne obľúbené – pridáte ich tlačidlom Ponuka (tri čiarky) na plagáte.",
        "No favourites yet – add them with the Menu button (three lines) on a poster.",
    ),
    // H202 (vlastník 10. 12. 20:03): stanica, ktorá vysiela len niekedy – server žiadosť odmietol
    (
        "iptv.stanica.nevysiela",
        "Stanice teď nevysílá",
        "Stanica teraz nevysiela",
        "Channel is not broadcasting now",
    ),
    // H202: detail filmu IPTV – ☰ (Ponuka) pridá do Obľúbených filmov a seriálov alebo odoberie
    (
        "iptv.detail.ponuka_pridat",
        "Nabídka (tři čárky): přidat do Oblíbených",
        "Ponuka (tri čiarky): pridať do Obľúbených",
        "Menu (three lines): add to favourites",
    ),
    (
        "iptv.detail.ponuka_odobrat",
        "V Oblíbených – Nabídka (tři čárky) odebere",
        "V Obľúbených – Ponuka (tri čiarky) odoberie",
        "In favourites – Menu (three lines) removes",
    ),
    // H202: zoznam ostáva, kým sa stanica otvára (prehrávač si obrazovku vypýta až s obrazom)
    ("iptv.stanica.spusta", "Spouští se…", "Spúšťa sa…", "Starting…"),
    // H205 D1: prehrávač nedostal obrazovku (stanica sa nespustila)
    (
        "iptv.stanica.nespustila",
        "Stanice se nespustila – zkuste znovu",
        "Stanica sa nespustila – skúste znova",
        "Channel did not start – try again",
    ),
    // H418: stanica sa nespustila a účet Xtream má obsadené všetky spojenia (active_cons >= max_connections)
    (
        "iptv.ucet.obsadeny",
        "Účet IPTV se právě používá na jiném zařízení (povoleno: {n}). Ukončete sledování jinde a zkuste znovu.",
        "Účet IPTV sa práve používa na inom zariadení (povolené: {n}). Ukončite sledovanie inde a skúste znova.",
        "The IPTV account is in use on another device right now (allowed: {n}). Stop watching elsewhere and try again.",
    ),
    // H202: ☰ počas vysielania – prehrávaná stanica do Obľúbených staníc alebo z nich (panel stanice)
    (
        "iptv.stanica.pridana",
        "Přidána do Oblíbených stanic",
        "Pridaná do Obľúbených staníc",
        "Added to favourite channels",
    ),
    (
        "iptv.stanica.odobrata",
        "Odebrána z Oblíbených stanic",
        "Odobratá z Obľúbených staníc",
        "Removed from favourite channels",
    ),
    // H242 (vlastník 12. 12. 11:07): obrazovka Stav krabičky – štatistiky a graf teploty a vyťaženia
    ("stav.nadpis", "Stav krabičky", "Stav krabičky", "Box status"),
    ("stav.krabicka", "Krabička", "Krabička", "Box"),
    ("stav.doska", "Deska", "Doska", "Board"),
    ("stav.verzia", "Verze systému", "Verzia systému", "System version"),
    ("stav.od_startu", "Od spuštění", "Od štartu", "Uptime"),
    ("stav.teplota", "Teplota", "Teplota", "Temperature"),
    ("stav.teplota_ciel", "{t} · cíl {c}", "{t} · cieľ {c}", "{t} · target {c}"),
    ("stav.procesor", "Procesor", "Procesor", "Processor"),
    ("stav.pamat", "Paměť RAM", "Pamäť RAM", "Memory (RAM)"),
    ("stav.karta", "Karta", "Karta", "Card"),
    ("stav.usb", "USB zařízení", "USB zariadenie", "USB device"),
    ("stav.volne", "volno {v}", "voľné {v}", "{v} free"),
    ("stav.z", "{a} z {b}", "{a} z {b}", "{a} of {b}"),
    ("stav.siet", "Síť", "Sieť", "Network"),
    ("stav.siet.kabel", "kabel", "kábel", "cable"),
    ("stav.siet.wifi", "Wi-Fi", "Wi-Fi", "Wi-Fi"),
    ("stav.siet.pripojene", "připojeno", "pripojené", "connected"),
    ("stav.siet.nepripojene", "nepřipojeno", "nepripojené", "not connected"),
    ("stav.obraz", "Obraz HDMI", "Obraz HDMI", "HDMI picture"),
    ("stav.obraz.tv", "TV {palcov} palců", "TV {palcov} palcov", "{palcov}-inch TV"),
    ("stav.zvuk", "Zvuk", "Zvuk", "Sound"),
    (
        "stav.zvuk.auto",
        "automaticky (i přímý přenos)",
        "automaticky (aj priechod)",
        "automatic (incl. passthrough)",
    ),
    ("stav.zvuk.stereo", "stereo", "stereo", "stereo"),
    ("stav.zvuk.bez_priechodu", "bez přímého přenosu", "bez priechodu", "no passthrough"),
    ("stav.aktualizacia", "Poslední aktualizace", "Posledná aktualizácia", "Last update"),
    (
        "stav.aktualizacia.ziadna",
        "zatím žádná (systém z karty)",
        "zatiaľ žiadna (systém z karty)",
        "none yet (system from card)",
    ),
    ("stav.aktualizacia.potvrdena", "{v} (potvrzená)", "{v} (potvrdená)", "{v} (confirmed)"),
    // H453 (vlastník 25. 12. 15:07): ručná kontrola aktualizácie – tlačidlo a výsledok jednou vetou
    ("stav.kontrola.tlacidlo", "Zkontrolovat teď", "Skontrolovať teraz", "Check now"),
    ("stav.kontrola", "Kontrola", "Kontrola", "Check"),
    ("stav.kontrola.bezi", "Kontroluji…", "Kontrolujem…", "Checking…"),
    ("stav.kontrola.nic", "Systém je aktuální.", "Systém je aktuálny.", "The system is up to date."),
    (
        "stav.kontrola.nie_je",
        "Nová verze zatím není – systém je aktuální.",
        "Nová verzia zatiaľ nie je – systém je aktuálny.",
        "No new version yet – the system is up to date.",
    ),
    (
        "stav.kontrola.pripravena",
        "Nová verze je připravená – nainstaluje se, až se nebude nic sledovat.",
        "Nová verzia je pripravená – nainštaluje sa, keď sa nebude nič pozerať.",
        "A new version is ready – it installs when nobody is watching.",
    ),
    (
        "stav.kontrola.caka_na_okno",
        "Je nová verze – stáhne se, až se nebude nic sledovat.",
        "Je nová verzia – stiahne sa, keď sa nebude nič pozerať.",
        "A new version is available – it downloads when nobody is watching.",
    ),
    (
        "stav.kontrola.odmietnuta",
        "Nabízená verze neprošla kontrolou – nic se nemění.",
        "Ponúknutá verzia neprešla kontrolou – nič sa nemení.",
        "The offered version failed the check – nothing changes.",
    ),
    (
        "stav.kontrola.zlyhala",
        "Nová verze zde dříve nefungovala – zůstává tato.",
        "Nová verzia tu predtým nefungovala – ostáva táto.",
        "The new version failed here before – this one stays.",
    ),
    (
        "stav.kontrola.chyba_siete",
        "Server se nepodařilo zastihnout – zkuste to později.",
        "Server sa nepodarilo zastihnúť – skúste to neskôr.",
        "The server could not be reached – try again later.",
    ),
    (
        "stav.kontrola.prerusena",
        "Kontrola se přerušila – krabička to zkusí sama později.",
        "Kontrola sa prerušila – krabička to skúsi sama neskôr.",
        "The check was interrupted – the box will try again later.",
    ),
    (
        "stav.kontrola.teplo",
        "Krabička je teď teplá – zkontroluje to sama později.",
        "Krabička je teraz teplá – skontroluje to sama neskôr.",
        "The box is warm right now – it will check later by itself.",
    ),
    (
        "stav.kontrola.vypnute",
        "Kontrola aktualizací není na této krabičce zapnutá.",
        "Kontrola aktualizácií nie je na tejto krabičke zapnutá.",
        "Update checks are not switched on for this box.",
    ),
    (
        "stav.kontrola.ine",
        // H455 (posudok Fable 25. 12.): bez „denníka“ – rodina ho nevidí
        "Kontrola skončila. Zkuste to později.",
        "Kontrola skončila. Skúste to neskôr.",
        "The check finished. Try again later.",
    ),
    // H487 (vlastník 28. 12. 11:08: „človek nevie, či ho nechať pol hodiny len tak ležať“): overenie beží na pozadí
    (
        "stav.aktualizacia.skuska",
        "{v} – ověřuje se sama na pozadí, krabičku normálně používejte",
        "{v} – overuje sa sama na pozadí, krabičku normálne používajte",
        "{v} – checks itself in the background, use the box as usual",
    ),
    // H470 (vlastník 27. 12. 9:33: „treba tam doplniť tlačidlo nainštalovať, a nie čakať ako čakateľ na dôchodok“)
    ("stav.instalacia.tlacidlo", "Nainstalovat teď", "Nainštalovať teraz", "Install now"),
    (
        "stav.instalacia.stiahnut",
        "Stáhnout a nainstalovat",
        "Stiahnuť a nainštalovať",
        "Download and install",
    ),
    (
        "stav.instalacia.nadpis",
        "Nainstalovat novou verzi?",
        "Nainštalovať novú verziu?",
        "Install the new version?",
    ),
    (
        "stav.instalacia.text",
        "Krabička se restartuje a naběhne v nové verzi (asi 1 min). Pokračovat?",
        "Krabička sa reštartuje a nabehne v novej verzii (asi 1 min). Pokračovať?",
        "The box restarts and comes back in the new version (about 1 min). Continue?",
    ),
    ("stav.instalacia.ano", "Ano", "Áno", "Yes"),
    ("stav.instalacia.zrusit", "Zrušit", "Zrušiť", "Cancel"),
    (
        "stav.instalacia.bezi",
        "Připravuji instalaci…",
        "Pripravujem inštaláciu…",
        "Preparing the installation…",
    ),
    (
        "stav.kontrola.stiahnuta",
        "Nová verze je stažená – nainstaluje se při nejbližší příležitosti nebo hned tlačítkem Nainstalovat teď.",
        "Nová verzia je stiahnutá – nainštaluje sa pri najbližšej príležitosti alebo hneď tlačidlom Nainštalovať teraz.",
        "A new version is downloaded – it installs at the next opportunity or right away with Install now.",
    ),
    (
        "stav.kontrola.instaluje",
        "Instaluji – krabička se za chvíli restartuje a naběhne v nové verzi.",
        "Inštalujem – krabička sa o chvíľu reštartuje a nabehne v novej verzii.",
        "Installing – the box restarts in a moment and comes back in the new version.",
    ),
    (
        "stav.kontrola.caka_na_restart",
        "Krabička teď dokončuje jiný restart – novou verzi nainstaluje hned potom.",
        "Krabička teraz dokončuje iný reštart – novú verziu nainštaluje hneď potom.",
        "The box is finishing another restart – it installs the new version right after.",
    ),
    ("stav.graf.teplota", "Teplota procesoru", "Teplota procesora", "Processor temperature"),
    ("stav.graf.vytazenie", "Vytížení procesoru", "Vyťaženie procesora", "Processor load"),
    ("stav.graf.teraz", "teď", "teraz", "now"),
    ("stav.graf.pred_h", "před {h} h", "pred {h} h", "{h} h ago"),
    ("stav.graf.pred_min", "před {min} min", "pred {min} min", "{min} min ago"),
    ("stav.graf.bez_udajov", "Zatím bez údajů", "Zatiaľ bez údajov", "No data yet"),
    // H242: dlaždica S2 bez aplikácie na karte – čo treba urobiť (meno aplikácie nikdy)
    ("oznam.s2.nadpis", "Aplikace není na kartě", "Aplikácia nie je na karte", "App is not on the card"),
    (
        "oznam.s2.text",
        "Aplikace z této dlaždice ještě není na kartě krabičky. Při zápisu karty zvolte v Zapisovači Připravit \
         hybrid – po novém spuštění krabičky ji dlaždice otevře.",
        "Aplikácia z tejto dlaždice ešte nie je na karte krabičky. Pri zápise karty zvoľte v Zapisovači Pripraviť \
         hybrid – po novom štarte krabičky ju dlaždica otvorí.",
        "The app on this tile is not on the box's card yet. When writing the card, choose Prepare hybrid in the \
         Writer – after the box restarts, the tile will open it.",
    ),
    // H410 (posudok Fable 25. 12.): dlaždice, ktoré ešte nič neotvárajú, nie sú tiché – krátky oznam
    ("oznam.vsetky.nadpis", "Všechny aplikace", "Všetky aplikácie", "All apps"),
    (
        "oznam.vsetky.text",
        "Na Domově jsou teď všechny aplikace, které krabička má. Seznam dalších aplikací přibude spolu s nimi.",
        "Na Domove sú teraz všetky aplikácie, ktoré krabička má. Zoznam ďalších aplikácií pribudne spolu s nimi.",
        "Home now shows every app the box has. A list of more apps will come together with them.",
    ),
    ("oznam.modul.nadpis", "Přidat modul", "Pridať modul", "Add module"),
    (
        "oznam.modul.text",
        "Moduly – další aplikace pro krabičku – půjde přidat v některé z dalších verzí systému.",
        "Moduly – ďalšie aplikácie pre krabičku – sa budú dať pridať v niektorej z ďalších verzií systému.",
        "Modules – more apps for the box – can be added in a future version of the system.",
    ),
    // H455 (posudok Fable 25. 12.): Zdroje → USB bez filmu – oznam namiesto ticha
    ("oznam.usb.nadpis", "Filmy z USB", "Filmy z USB", "Films from USB"),
    (
        "oznam.usb.text",
        "Na USB zařízení nejsou filmy. Připojte USB klíč nebo disk s filmy (i ve složce Filmy) a zkuste to znovu.",
        "Na USB zariadení nie sú filmy. Pripojte USB kľúč alebo disk s filmami (aj v priečinku Filmy) a skúste znova.",
        "There are no films on the USB device. Connect a USB stick or disk with films (also in the Filmy folder) \
         and try again.",
    ),
    ("oznam.ok", "OK", "OK", "OK"),
    // fronta C bod 4: ukazovateľ hlasitosti (`vzhlad::hlasitost`) – stlmené
    ("hlasitost.ticho", "ztlumeno", "stlmené", "muted"),
];

/// Text pre kľúč `kluc` v jazyku `j`; chýbajúci kľúč = „?“ (skúška to nepustí do repozitára).
pub fn text(j: Jazyk, kluc: &str) -> &'static str {
    // H424: texty aplikácie LÝRA – Moje médiá sú vo vlastnom súbore (`lyra/texty.rs`)
    // fronta C bod 1: texty riadku nápovedy (`napoveda.rs`); bod 5: okno predpovede počasia (`predpoved.rs`); bod 7:
    // časovač vypnutia (`casovac.rs`); bod 6: Čo je nové (`novinky.rs`)
    match KATALOG
        .iter()
        .chain(crate::lyra::texty::KATALOG)
        .chain(crate::napoveda::KATALOG)
        .chain(crate::predpoved::KATALOG)
        .chain(crate::casovac::KATALOG)
        .chain(crate::novinky::KATALOG)
        .chain(crate::sprievodca::KATALOG)
        .chain(crate::pomocnik::KATALOG)
        .chain(crate::program_vecer::KATALOG)
        // H469: sťahovanie a archív stanice (aplikácia ORCHIDEA IPTV pre Windows)
        .chain(crate::iptv::stahovanie::KATALOG)
        .chain(crate::tvprogram::KATALOG)
        // H436: texty hier sú vo vlastnom súbore (`hry/texty.rs`)
        .chain(crate::hry::texty::KATALOG)
        .find(|(k, ..)| *k == kluc)
    {
        Some((_, cs, sk, en)) => match j {
            Jazyk::Cs => cs,
            Jazyk::Sk => sk,
            Jazyk::En => en,
        },
        None => {
            debug_assert!(false, "chýba kľúč textu {kluc}");
            "?"
        }
    }
}

/// Text s parametrami: `{meno}` sa nahradí hodnotou.
pub fn text_s(j: Jazyk, kluc: &str, parametre: &[(&str, &str)]) -> String {
    let mut s = text(j, kluc).to_string();
    for (meno, hodnota) in parametre {
        s = s.replace(&format!("{{{meno}}}"), hodnota);
    }
    s
}

/// Kľúč mena aplikácie alebo položky na Domove.
pub fn kluc_aplikacie(a: Aplikacia) -> &'static str {
    match a {
        Aplikacia::Lyra => "aplikacia.lyra",
        Aplikacia::ZivaTv => "aplikacia.ziva_tv",
        Aplikacia::Fotografie => "aplikacia.fotografie",
        Aplikacia::Subory => "aplikacia.subory",
        Aplikacia::WebovyPrehliadac => "aplikacia.web",
        Aplikacia::MedialnyServer => "aplikacia.server_medii",
        Aplikacia::Doplnok => "aplikacia.doplnok",
        Aplikacia::FilmySerialy => "aplikacia.filmy_serialy",
        Aplikacia::Nastavenia => "aplikacia.nastavenia",
        Aplikacia::StavKrabicky => "aplikacia.stav_krabicky",
        Aplikacia::Aktualizacie => "aplikacia.aktualizacie",
        Aplikacia::UsbKluc => "aplikacia.usb_kluc",
        Aplikacia::Karta => "aplikacia.karta",
        Aplikacia::DomacaSiet => "aplikacia.domaca_siet",
        Aplikacia::Stiahnute => "aplikacia.stiahnute",
        Aplikacia::Zdroje => "aplikacia.zdroje",
        Aplikacia::Vypnut => "aplikacia.vypnut",
        Aplikacia::VsetkyAplikacie => "aplikacia.vsetky",
    }
}

/// Meno aplikácie alebo položky na Domove.
pub fn aplikacia(j: Jazyk, a: Aplikacia) -> &'static str {
    text(j, kluc_aplikacie(a))
}

/// **H409:** krátke meno aplikácie na Domove, keď sa celé nezmestí (panel Systém, jeden riadok pod ikonou v paneli
/// Aplikácie) – ikona hovorí zvyšok; `None` = len skrátenie „…“.
pub fn aplikacia_kratko(j: Jazyk, a: Aplikacia) -> Option<&'static str> {
    match a {
        Aplikacia::StavKrabicky => Some(text(j, "aplikacia.stav_krabicky_kratko")),
        _ => None,
    }
}

/// H161: podnázov dlaždice aplikácie na Domove (druhý riadok pod menom) – zatiaľ len Živá TV („IPTV“).
pub fn podnazov_aplikacie(j: Jazyk, a: Aplikacia) -> Option<&'static str> {
    match a {
        Aplikacia::ZivaTv => Some(text(j, "aplikacia.ziva_tv_podnazov")),
        _ => None,
    }
}

/// Stav počasia slovom.
pub fn stav_pocasia(j: Jazyk, s: StavPocasia) -> &'static str {
    text(
        j,
        match s {
            StavPocasia::Jasno => "pocasie.stav.jasno",
            StavPocasia::Polojasno => "pocasie.stav.polojasno",
            StavPocasia::Zamracene => "pocasie.stav.zamracene",
            StavPocasia::Hmla => "pocasie.stav.hmla",
            StavPocasia::Dazd => "pocasie.stav.dazd",
            StavPocasia::Sneh => "pocasie.stav.sneh",
            StavPocasia::Burka => "pocasie.stav.burka",
        },
    )
}

/// **H383:** popis počasia podľa ikony (kód WMO) – jemnejší ako [`stav_pocasia`]; pomocné ikony (vietor, zrážky …)
/// nemajú popis počasia – prázdny text.
pub fn popis_ikony(j: Jazyk, i: orchidea_vzhlad::ikony_pocasia::IkonaPocasia) -> &'static str {
    use orchidea_vzhlad::ikony_pocasia::IkonaPocasia::*;
    let k = match i {
        JasnoDen | JasnoNoc => "pocasie.stav.jasno",
        TakmerJasnoDen | TakmerJasnoNoc => "pocasie.ikona.takmer_jasno",
        PolojasnoDen | PolojasnoNoc => "pocasie.stav.polojasno",
        Zamracene => "pocasie.stav.zamracene",
        Hmla => "pocasie.stav.hmla",
        NamrazaHmla => "pocasie.ikona.namraza_hmla",
        Mrholenie => "pocasie.ikona.mrholenie",
        MrznuceMrholenie => "pocasie.ikona.mrznuce_mrholenie",
        Dazd => "pocasie.stav.dazd",
        SilnyDazd => "pocasie.ikona.silny_dazd",
        MrznuciDazd => "pocasie.ikona.mrznuci_dazd",
        Sneh => "pocasie.ikona.sneh",
        SilneSnezenie => "pocasie.ikona.silne_snezenie",
        SnehoveZrnka => "pocasie.ikona.snehove_zrnka",
        PrehankyDen | PrehankyNoc => "pocasie.ikona.prehanky",
        SilnePrehanky => "pocasie.ikona.silne_prehanky",
        SnehovePrehankyDen | SnehovePrehankyNoc => "pocasie.ikona.snehove_prehanky",
        Burka => "pocasie.stav.burka",
        BurkaSKrupobitim => "pocasie.ikona.burka_krupy",
        Vietor | Zrazky | Teplomer | VychodSlnka | ZapadSlnka => return "",
    };
    text(j, k)
}

/// Skratka dňa v týždni (1 = pondelok … 7 = nedeľa): „po“, „Mon“ (z balíka `orchidea-lokalizacia`).
pub fn den_kratko(j: Jazyk, den_v_tyzdni: u8) -> &'static str {
    orchidea_lokalizacia::datum::nazov_dna_kratko(den_v_tyzdni, j)
}

/// Dátum na Domove bez roka: „pondělí 30. listopadu“, „pondelok 30. novembra“, „Monday 30 November“ (z balíka
/// `orchidea-lokalizacia`; deň v týždni sa počíta z dátumu).
pub fn datum(j: Jazyk, d: Datum) -> String {
    orchidea_lokalizacia::datum_bez_roka(i32::from(d.rok), d.mesiac, d.den, j)
}

/// Riadok menín: prvá skupina bez krajiny, ďalšie s krajinou („Svátek: Ondřej · SK Ondrej, Andrej“). Poradie
/// skupín určí systém (kalendár mien, lokalizácia), mená sú v pôvodnom tvare aj v angličtine; `None`, ak nie sú
/// žiadne mená.
pub fn meniny(j: Jazyk, m: &[Meniny]) -> Option<String> {
    let mut casti = m.iter().filter(|s| !s.mena.is_empty());
    let prva = casti.next()?;
    let mut mena = prva.mena.join(", ");
    for c in casti {
        mena.push_str(&format!(" · {} {}", c.krajina, c.mena.join(", ")));
    }
    Some(text_s(j, "domov.meniny", &[("mena", &mena)]))
}

/// Celé číslo so znamienkom mínus (U+2212, písmo STONKA ho má od 5. 12. 2026) namiesto spojovníka.
fn so_znamienkom(c: i16) -> String {
    if c < 0 { format!("\u{2212}{}", c.unsigned_abs()) } else { c.to_string() }
}

/// Teplota „2 °C“, „−3 °C“ (medzi číslom a °C nedeliteľná medzera, riadok sa tam nezalomí).
pub fn teplota(c: i16) -> String {
    format!("{}\u{a0}°C", so_znamienkom(c))
}

/// **H238:** stupne bez jednotky „4°“, „−3°“ (hodiny a dni predpovede na Domove).
pub fn stupne(c: i16) -> String {
    format!("{}°", so_znamienkom(c))
}

/// Predpoveď „4°/−1°“.
pub fn teploty(max: i16, min: i16) -> String {
    format!("{}°/{}°", so_znamienkom(max), so_znamienkom(min))
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn katalog_je_uplny_a_kluce_v_tvare_r9() {
        for (i, (k, cs, sk, en)) in KATALOG.iter().enumerate() {
            assert!(!cs.trim().is_empty() && !sk.trim().is_empty() && !en.trim().is_empty(), "{k}");
            assert!(
                k.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_'),
                "{k}"
            );
            assert!(k.contains('.'), "{k}: prvý úsek je obrazovka");
            assert!(KATALOG[i + 1..].iter().all(|(d, ..)| d != k), "{k} dvakrát");
            // parametre sú vo všetkých jazykoch rovnaké
            let par = |s: &str| {
                let mut v: Vec<String> =
                    s.split('{').skip(1).filter_map(|p| p.split('}').next()).map(String::from).collect();
                v.sort();
                v
            };
            assert!(par(cs) == par(sk) && par(cs) == par(en), "{k}: parametre sa líšia");
        }
    }

    /// Každý znak textov katalógu je v písme (chýbajúci by sa nakreslil ako „?“ – napr. „±“ v nápovede IPTV).
    #[test]
    fn kazdy_znak_katalogu_je_v_pisme() {
        let p = orchidea_pismo::Pismo::stonka();
        let mut chyby = Vec::new();
        for (k, cs, sk, en) in KATALOG {
            for t in [cs, sk, en] {
                // bez parametrov {meno}
                let mut bez = String::new();
                let mut v_param = false;
                for c in t.chars() {
                    match c {
                        '{' => v_param = true,
                        '}' => v_param = false,
                        c if !v_param => bez.push(c),
                        _ => {}
                    }
                }
                for c in bez.chars().filter(|c| !p.ma(*c) && !c.is_whitespace()) {
                    chyby.push(format!("{k}: „{c}“ (U+{:04X})", c as u32));
                }
            }
        }
        assert!(chyby.is_empty(), "{}", chyby.join("\n"));
    }

    /// Každý kľúč napísaný v kóde balíka (reťazec v tvare kľúča) je v katalógu.
    #[test]
    fn kazdy_kluc_z_kodu_je_v_katalogu() {
        let zdroje = [
            include_str!("kreslenie.rs"),
            include_str!("domov.rs"),
            include_str!("pocasie.rs"),
            include_str!("lave_menu.rs"),
            include_str!("stlpec_kategorii.rs"),
            include_str!("s3/parovanie.rs"),
            include_str!("s3/domov.rs"),
            include_str!("s3/zoznamy.rs"),
            include_str!("s3/navigacia.rs"),
            include_str!("s3/detail.rs"),
            include_str!("s3/adresa.rs"),
            include_str!("s3/osd.rs"),
            include_str!("s3/kniznica.rs"),
            include_str!("s3/prepojenie.rs"),
            include_str!("s3/nastavenia.rs"),
            include_str!("zadanie.rs"),
            include_str!("iptv/zdroj.rs"),
            include_str!("iptv/stanice.rs"),
            include_str!("iptv/ziva.rs"),
            include_str!("iptv/chyba.rs"),
            include_str!("iptv/vod.rs"),
            include_str!("iptv/detail.rs"),
            include_str!("iptv/cislo.rs"),
            include_str!("nastavenia.rs"),
            include_str!("api_tokeny.rs"),
            include_str!("iptv/sprava.rs"),
            include_str!("doplnky/sprava.rs"),
            include_str!("doplnky/prudy.rs"),
            include_str!("doplnky/prehlad.rs"),
            include_str!("doplnky/detail.rs"),
            include_str!("stav_krabicky.rs"),
            include_str!("oznam.rs"),
        ];
        let mut pocet = 0;
        for z in zdroje {
            for cast in z.split('"').skip(1).step_by(2) {
                let kluc_tvar = cast.contains('.')
                    && cast.chars().all(|c| c.is_ascii_lowercase() || c == '.' || c == '_')
                    && [
                        "domov.",
                        "pocasie.",
                        "aplikacia.",
                        "s3.",
                        "zadanie.",
                        "iptv.",
                        "doplnky.",
                        "nastavenia.",
                        "stav.",
                        "oznam.",
                    ]
                    .iter()
                    .any(|p| cast.starts_with(p));
                if kluc_tvar {
                    pocet += 1;
                    assert!(KATALOG.iter().any(|(k, ..)| *k == cast), "kľúč {cast} chýba v katalógu");
                }
            }
        }
        assert!(pocet >= 10, "málo kľúčov v kóde: {pocet}");
        for a in orchidea_vzhlad::ikony_aplikacii::VSETKY {
            assert_ne!(aplikacia(Jazyk::Cs, a), "?");
            // slovenské mená aplikácií sú tie isté ako v návrhu (vzhlad)
            assert_eq!(aplikacia(Jazyk::Sk, a), a.meno());
        }
        for s in StavPocasia::VSETKY {
            assert_ne!(stav_pocasia(Jazyk::En, s), "?");
        }
    }

    #[test]
    fn datum_a_meniny() {
        let d = Datum { rok: 2026, mesiac: 11, den: 30, den_v_tyzdni: 1 };
        assert_eq!(datum(Jazyk::Cs, d), "pondělí 30. listopadu");
        assert_eq!(datum(Jazyk::Sk, d), "pondelok 30. novembra");
        assert_eq!(datum(Jazyk::En, d), "Monday 30 November");
        let m = |k: &str, v: &[&str]| Meniny {
            krajina: k.into(),
            mena: v.iter().map(|s| s.to_string()).collect(),
        };
        let cs = [m("CZ", &["Ondřej"]), m("SK", &["Ondrej", "Andrej"])];
        assert_eq!(meniny(Jazyk::Cs, &cs).unwrap(), "Svátek: Ondřej · SK Ondrej, Andrej");
        assert_eq!(meniny(Jazyk::En, &cs).unwrap(), "Name day: Ondřej · SK Ondrej, Andrej");
        assert_eq!(meniny(Jazyk::Sk, &[]), None);
        assert_eq!(den_kratko(Jazyk::Cs, 2), "út");
        assert_eq!(teploty(4, -1), "4°/\u{2212}1°");
        assert_eq!(teplota(-3), "\u{2212}3\u{a0}°C");
    }
}
