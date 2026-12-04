//! Katalóg textov obrazovky TV – čeština (predvolená), slovenčina, angličtina – v tvare rozhrania **R9**
//! (`rozhrania.md`, dohodnuté s A 29. 11. 2026): kľúč = malé písmená bez diakritiky, úseky oddelené bodkou, prvý úsek
//! = obrazovka (`domov.aplikacie`, `pocasie.prve_spustenie.kraj`); `text(Jazyk, kľúč)`, s parametrami
//! `text_s(Jazyk, kľúč, &[("meno", hodnota)])`.
//!
//! **Dočasne tu**, kým nebude balík `lokalizacia` (A16) – presun bude len zmena cesty. V kreslení sa texty nepíšu
//! napevno, len kľúče; skúška overí, že každý kľúč použitý v kóde balíka je v katalógu vo všetkých troch jazykoch.

use crate::udalosti::{Datum, Meniny};
use orchidea_vzhlad::ikony_aplikacii::Aplikacia;
use orchidea_vzhlad::prvky_tv::StavPocasia;

/// Jazyk prostredia (predvolená čeština – vlastník 28. 11. 2026, 15:56).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Jazyk {
    #[default]
    Cs,
    Sk,
    En,
}

#[allow(non_upper_case_globals)]
impl Jazyk {
    pub const VSETKY: [Jazyk; 3] = [Jazyk::Cs, Jazyk::Sk, Jazyk::En];
    /// Prechodné mená z prvej verzie (používa KLÍČ) – po presune do balíka `lokalizacia` sa odstránia.
    pub const Cestina: Jazyk = Jazyk::Cs;
    pub const Slovencina: Jazyk = Jazyk::Sk;
    pub const Anglictina: Jazyk = Jazyk::En;

    /// Kód jazyka podľa ISO 639-1.
    pub fn kod(self) -> &'static str {
        match self {
            Jazyk::Cs => "cs",
            Jazyk::Sk => "sk",
            Jazyk::En => "en",
        }
    }
}

/// Katalóg: kľúč, čeština, slovenčina, angličtina.
const KATALOG: &[(&str, &str, &str, &str)] = &[
    // domovská obrazovka TV
    ("domov.aplikacie", "Aplikace", "Aplikácie", "Apps"),
    ("domov.pokracovat", "Pokračovat ve sledování", "Pokračovať v pozeraní", "Continue watching"),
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
    // dátum na Domove (bez roka)
    (
        "datum.domov",
        "{den_tyzdna} {den}. {mesiac}",
        "{den_tyzdna} {den}. {mesiac}",
        "{den_tyzdna} {den} {mesiac}",
    ),
    ("datum.den.1", "pondělí", "pondelok", "Monday"),
    ("datum.den.2", "úterý", "utorok", "Tuesday"),
    ("datum.den.3", "středa", "streda", "Wednesday"),
    ("datum.den.4", "čtvrtek", "štvrtok", "Thursday"),
    ("datum.den.5", "pátek", "piatok", "Friday"),
    ("datum.den.6", "sobota", "sobota", "Saturday"),
    ("datum.den.7", "neděle", "nedeľa", "Sunday"),
    ("datum.den_kratko.1", "po", "po", "Mon"),
    ("datum.den_kratko.2", "út", "ut", "Tue"),
    ("datum.den_kratko.3", "st", "st", "Wed"),
    ("datum.den_kratko.4", "čt", "št", "Thu"),
    ("datum.den_kratko.5", "pá", "pi", "Fri"),
    ("datum.den_kratko.6", "so", "so", "Sat"),
    ("datum.den_kratko.7", "ne", "ne", "Sun"),
    // mesiac v druhom páde (po čísle dňa)
    ("datum.mesiac.1", "ledna", "januára", "January"),
    ("datum.mesiac.2", "února", "februára", "February"),
    ("datum.mesiac.3", "března", "marca", "March"),
    ("datum.mesiac.4", "dubna", "apríla", "April"),
    ("datum.mesiac.5", "května", "mája", "May"),
    ("datum.mesiac.6", "června", "júna", "June"),
    ("datum.mesiac.7", "července", "júla", "July"),
    ("datum.mesiac.8", "srpna", "augusta", "August"),
    ("datum.mesiac.9", "září", "septembra", "September"),
    ("datum.mesiac.10", "října", "októbra", "October"),
    ("datum.mesiac.11", "listopadu", "novembra", "November"),
    ("datum.mesiac.12", "prosince", "decembra", "December"),
    // aplikácie a položky Domova
    ("aplikacia.lyra", "LÝRA", "LÝRA", "LÝRA"),
    ("aplikacia.ziva_tv", "Živá TV", "Živá TV", "Live TV"),
    ("aplikacia.fotografie", "Fotografie", "Fotografie", "Photos"),
    ("aplikacia.subory", "Soubory", "Súbory", "Files"),
    ("aplikacia.web", "Web", "Web", "Web"),
    ("aplikacia.server_medii", "Server médií", "Server médií", "Media server"),
    ("aplikacia.doplnok", "Doplněk", "Doplnok", "Add-on"),
    ("aplikacia.nastavenia", "Nastavení", "Nastavenia", "Settings"),
    ("aplikacia.stav_krabicky", "Stav krabičky", "Stav krabičky", "Box status"),
    ("aplikacia.aktualizacie", "Aktualizace", "Aktualizácie", "Updates"),
    ("aplikacia.usb_kluc", "USB klíč", "USB kľúč", "USB stick"),
    ("aplikacia.karta", "Karta", "Karta", "SD card"),
    ("aplikacia.domaca_siet", "Domácí síť", "Domáca sieť", "Network"),
    ("aplikacia.stiahnute", "Staženo", "Stiahnuté", "Downloads"),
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
    ("s3.parovanie.nadpis", "Připojit server médií", "Pripojiť server médií", "Connect media server"),
    (
        "s3.parovanie.navod",
        "Na telefonu nebo na webu serveru médií zadejte tento kód. Heslo na televizoru psát nemusíte.",
        "V telefóne alebo na webe servera médií zadajte tento kód. Heslo na televízore písať nemusíte.",
        "Enter this code on your phone or on the media server's website. No password needed on the TV.",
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
    ("s3.parovanie.ziadam_kod", "Žádám server o kód…", "Žiadam server o kód…", "Requesting a code…"),
    (
        "s3.parovanie.chyba",
        "Server médií neodpovídá. Zkontrolujte, zda je zapnutý a ve stejné síti.",
        "Server médií neodpovedá. Skontrolujte, či je zapnutý a v rovnakej sieti.",
        "The media server is not responding. Check that it is on and on the same network.",
    ),
    ("s3.parovanie.znova", "OK – zkusit znovu", "OK – skúsiť znova", "OK – try again"),
    ("s3.spat_zrusit", "Zpět – zrušit", "Späť – zrušiť", "Back – cancel"),
    // server médií S3 – domov a karty položiek
    ("s3.domov.nadpis", "Server médií", "Server médií", "Media server"),
    ("s3.polozka.zamknute", "zamčeno", "zamknuté", "locked"),
    ("s3.polozka.chyba", "chybí", "chýba", "missing"),
    ("s3.polozka.diel", "S{sezona} · D{diel}", "S{sezona} · D{diel}", "S{sezona} · E{diel}"),
    ("s3.polozka.pozrete", "zhlédnuto", "pozreté", "watched"),
    // server médií S3 – zadanie adresy
    ("s3.adresa.nadpis", "Adresa serveru médií", "Adresa servera médií", "Media server address"),
    (
        "s3.adresa.navod",
        "Napište adresu serveru v domácí síti, například http://192.168.1.20.",
        "Napíšte adresu servera v domácej sieti, napríklad http://192.168.1.20.",
        "Enter the server address on your home network, for example http://192.168.1.20.",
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
    // server médií S3 – ovládanie prehrávania (OSD)
    ("s3.osd.preskocit_uvod", "Přeskočit úvod", "Preskočiť úvod", "Skip intro"),
    ("s3.osd.preskocit_zhrnutie", "Přeskočit shrnutí", "Preskočiť zhrnutie", "Skip recap"),
    ("s3.osd.dalsi_diel", "Další díl", "Ďalší diel", "Next episode"),
    ("s3.osd.zvuk", "Zvuk", "Zvuk", "Audio"),
    ("s3.osd.titulky", "Titulky", "Titulky", "Subtitles"),
    ("s3.osd.vypnute", "Vypnuto", "Vypnuté", "Off"),
    ("s3.osd.vynutene", "Vynucené", "Vynútené", "Forced"),
    ("s3.osd.komentar", "Komentář", "Komentár", "Commentary"),
    ("s3.osd.stopa", "Stopa {n}", "Stopa {n}", "Track {n}"),
    ("s3.osd.kapitoly", "Kapitoly", "Kapitoly", "Chapters"),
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
    ("iptv.stanice.nadpis", "Živá TV", "Živá TV", "Live TV"),
    ("iptv.stanice.hladat", "Hledat", "Hľadať", "Search"),
    ("iptv.stanice.vysledky", "Výsledky", "Výsledky", "Results"),
    ("iptv.stanice.oblubene", "Oblíbené", "Obľúbené", "Favourites"),
    ("iptv.stanice.vsetky", "Všechny", "Všetky", "All"),
    (
        "iptv.stanice.ziadne_oblubene",
        "Zatím žádné oblíbené – přidáte je tlačítkem Nabídka.",
        "Zatiaľ žiadne obľúbené – pridáte ich tlačidlom Ponuka.",
        "No favourites yet – add them with the Menu button.",
    ),
    ("iptv.stanice.nic", "Nic se nenašlo.", "Nič sa nenašlo.", "Nothing found."),
    ("iptv.stanice.hladam", "Hledám…", "Hľadám…", "Searching…"),
    ("iptv.stanice.dalej", "Dále {cas} · {nazov}", "Ďalej {cas} · {nazov}", "Next {cas} · {nazov}"),
    ("iptv.stanice.bez_programu", "Bez programu", "Bez programu", "No programme guide"),
    (
        "iptv.stanice.napoveda",
        "OK – přehrát · Nabídka – oblíbená · Zpět – zavřít",
        "OK – prehrať · Ponuka – obľúbená · Späť – zavrieť",
        "OK – play · Menu – favourite · Back – close",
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
    ("s3.nastavenia.prepojena", "Propojeno", "Prepojené", "Linked"),
    ("s3.nastavenia.neprepojena", "Nepropojeno", "Neprepojené", "Not linked"),
    ("s3.nastavenia.na_webe", "Na webu serveru", "Na webe servera", "On the server's website"),
    ("s3.nastavenia.adresa", "Adresa serveru", "Adresa servera", "Server address"),
    ("s3.nastavenia.odhlasit", "Odhlásit televizor", "Odhlásiť televízor", "Sign out this TV"),
    ("s3.nastavenia.zrusit", "Zrušit", "Zrušiť", "Cancel"),
    (
        "s3.nastavenia.odhlasit_otazka",
        "Odhlásit televizor ze serveru médií? Pro další přehrávání ho bude třeba znovu spárovat kódem.",
        "Odhlásiť televízor zo servera médií? Na ďalšie prehrávanie ho bude treba znova spárovať kódom.",
        "Sign this TV out of the media server? You will need to pair it again with a code to play.",
    ),
    // server médií S3 – knižnica a hľadanie
    ("s3.kniznica.filmy", "Filmy", "Filmy", "Movies"),
    ("s3.kniznica.serialy", "Seriály", "Seriály", "TV shows"),
    ("s3.kniznica.hladat", "Hledat", "Hľadať", "Search"),
    ("s3.kniznica.podla_nazvu", "Podle názvu", "Podľa názvu", "By title"),
    ("s3.kniznica.pridane", "Nově přidané", "Novo pridané", "Recently added"),
    ("s3.kniznica.podla_roku", "Podle roku", "Podľa roku", "By year"),
    ("s3.kniznica.podla_hodnotenia", "Podle hodnocení", "Podľa hodnotenia", "By rating"),
    ("s3.kniznica.nazov", "Název filmu nebo seriálu", "Názov filmu alebo seriálu", "Movie or show title"),
    ("s3.kniznica.medzera", "Mezera", "Medzera", "Space"),
    (
        "s3.kniznica.napiste",
        "Napište název – výsledky se ukážou zde.",
        "Napíšte názov – výsledky sa ukážu tu.",
        "Type a title – results appear here.",
    ),
    ("s3.kniznica.nic", "Nic se nenašlo.", "Nič sa nenašlo.", "Nothing found."),
    (
        "s3.kniznica.chyba",
        "Server médií neodpovídá. Zkuste to znovu.",
        "Server médií neodpovedá. Skúste to znova.",
        "The media server is not responding. Try again.",
    ),
];

/// Text pre kľúč `kluc` v jazyku `j`; chýbajúci kľúč = „?“ (skúška to nepustí do repozitára).
pub fn text(j: Jazyk, kluc: &str) -> &'static str {
    match KATALOG.iter().find(|(k, ..)| *k == kluc) {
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
        Aplikacia::Nastavenia => "aplikacia.nastavenia",
        Aplikacia::StavKrabicky => "aplikacia.stav_krabicky",
        Aplikacia::Aktualizacie => "aplikacia.aktualizacie",
        Aplikacia::UsbKluc => "aplikacia.usb_kluc",
        Aplikacia::Karta => "aplikacia.karta",
        Aplikacia::DomacaSiet => "aplikacia.domaca_siet",
        Aplikacia::Stiahnute => "aplikacia.stiahnute",
        Aplikacia::Vypnut => "aplikacia.vypnut",
        Aplikacia::VsetkyAplikacie => "aplikacia.vsetky",
    }
}

/// Meno aplikácie alebo položky na Domove.
pub fn aplikacia(j: Jazyk, a: Aplikacia) -> &'static str {
    text(j, kluc_aplikacie(a))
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

const DNI: [&str; 7] =
    ["datum.den.1", "datum.den.2", "datum.den.3", "datum.den.4", "datum.den.5", "datum.den.6", "datum.den.7"];
const DNI_KRATKO: [&str; 7] = [
    "datum.den_kratko.1",
    "datum.den_kratko.2",
    "datum.den_kratko.3",
    "datum.den_kratko.4",
    "datum.den_kratko.5",
    "datum.den_kratko.6",
    "datum.den_kratko.7",
];
const MESIACE: [&str; 12] = [
    "datum.mesiac.1",
    "datum.mesiac.2",
    "datum.mesiac.3",
    "datum.mesiac.4",
    "datum.mesiac.5",
    "datum.mesiac.6",
    "datum.mesiac.7",
    "datum.mesiac.8",
    "datum.mesiac.9",
    "datum.mesiac.10",
    "datum.mesiac.11",
    "datum.mesiac.12",
];

fn den_index(d: u8) -> usize {
    (d.clamp(1, 7) - 1) as usize
}

/// Skratka dňa v týždni (1 = pondelok … 7 = nedeľa).
pub fn den_kratko(j: Jazyk, den_v_tyzdni: u8) -> &'static str {
    text(j, DNI_KRATKO[den_index(den_v_tyzdni)])
}

/// Dátum na Domove bez roka: „pondělí 30. listopadu“, „pondelok 30. novembra“, „Monday 30 November“.
pub fn datum(j: Jazyk, d: Datum) -> String {
    let den = d.den.to_string();
    let mesiac = text(j, MESIACE[(d.mesiac.clamp(1, 12) - 1) as usize]);
    let den_tyzdna = text(j, DNI[den_index(d.den_v_tyzdni)]);
    text_s(j, "datum.domov", &[("den_tyzdna", den_tyzdna), ("den", &den), ("mesiac", mesiac)])
}

/// Riadok menín: prvá skupina bez krajiny, ďalšie s krajinou („Svátek: Ondřej · SK Ondrej, Andrej“). Poradie
/// a anglické podoby mien určí systém (kalendár mien, lokalizácia); `None`, ak nie sú žiadne mená.
pub fn meniny(j: Jazyk, m: &[Meniny]) -> Option<String> {
    let mut casti = m.iter().filter(|s| !s.mena.is_empty());
    let prva = casti.next()?;
    let mut mena = prva.mena.join(", ");
    for c in casti {
        mena.push_str(&format!(" · {} {}", c.krajina, c.mena.join(", ")));
    }
    Some(text_s(j, "domov.meniny", &[("mena", &mena)]))
}

/// Teplota „2 °C“ (spojovník namiesto znamienka mínus, kým ho písmo STONKA nemá – úloha C3).
pub fn teplota(c: i16) -> String {
    format!("{c} °C")
}

/// Predpoveď „4°/1°“.
pub fn teploty(max: i16, min: i16) -> String {
    format!("{max}°/{min}°")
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

    /// Každý kľúč napísaný v kóde balíka (reťazec v tvare kľúča) je v katalógu.
    #[test]
    fn kazdy_kluc_z_kodu_je_v_katalogu() {
        let zdroje = [
            include_str!("kreslenie.rs"),
            include_str!("domov.rs"),
            include_str!("pocasie.rs"),
            include_str!("s3/parovanie.rs"),
            include_str!("s3/domov.rs"),
            include_str!("s3/detail.rs"),
            include_str!("s3/adresa.rs"),
            include_str!("s3/osd.rs"),
            include_str!("s3/kniznica.rs"),
            include_str!("s3/prepojenie.rs"),
            include_str!("s3/nastavenia.rs"),
            include_str!("zadanie.rs"),
            include_str!("iptv/zdroj.rs"),
            include_str!("iptv/stanice.rs"),
        ];
        let mut pocet = 0;
        for z in zdroje {
            for cast in z.split('"').skip(1).step_by(2) {
                let kluc_tvar = cast.contains('.')
                    && cast.chars().all(|c| c.is_ascii_lowercase() || c == '.' || c == '_')
                    && ["domov.", "pocasie.", "aplikacia.", "datum.", "s3.", "zadanie.", "iptv."]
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
        assert_eq!(meniny(Jazyk::En, &[m("", &["Andrew (Ondřej)"])]).unwrap(), "Name day: Andrew (Ondřej)");
        assert_eq!(meniny(Jazyk::Sk, &[]), None);
        assert_eq!(den_kratko(Jazyk::Cs, 2), "út");
        assert_eq!(teploty(4, -1), "4°/-1°");
        assert_eq!(Jazyk::Cestina, Jazyk::Cs);
    }
}
