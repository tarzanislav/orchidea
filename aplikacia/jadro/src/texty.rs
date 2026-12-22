//! Texty aplikácie Orchidea v troch jazykoch (čeština predvolená ako na TV, slovenčina, angličtina). Texty obrazoviek
//! TV (ľavé menu, párovanie, knižnica S3, pridanie zdroja IPTV) sú v katalógu `orchidea_tv::texty`; tu sú len texty
//! obrazoviek, ktoré má aplikácia navyše (Domov aplikácie, informačné panely, nastavenia aplikácie).

use orchidea_lokalizacia::Jazyk;

/// (kľúč, čeština, slovenčina, angličtina)
const KATALOG: &[(&str, &str, &str, &str)] = &[
    ("app.nazov", "Orchidea", "Orchidea", "Orchidea"),
    ("domov.vitaj", "Vítejte v Orchideji", "Vitajte v Orchidei", "Welcome to Orchidea"),
    (
        "domov.navod",
        "Filmy a seriály ze serveru médií a živá televize. Šipky a Enter, nebo myš.",
        "Filmy a seriály zo servera médií a živá televízia. Šípky a Enter, alebo myš.",
        "Movies and shows from your media server and live TV. Arrow keys and Enter, or the mouse.",
    ),
    ("domov.s3", "Server médií", "Server médií", "Media server"),
    ("domov.iptv", "Živá TV", "Živá TV", "Live TV"),
    ("domov.nastavenia", "Nastavení", "Nastavenia", "Settings"),
    ("s3.nenastaveny.nadpis", "Server médií", "Server médií", "Media server"),
    (
        "s3.nenastaveny.text",
        "Server médií zatím není nastaven. Zadejte jeho adresu – pak televizor (tento počítač) spárujete kódem.",
        "Server médií zatiaľ nie je nastavený. Zadajte jeho adresu – potom tento počítač spárujete kódom.",
        "No media server is set up yet. Enter its address, then pair this computer with a code.",
    ),
    ("s3.nenastaveny.tlacidlo", "Zadat adresu", "Zadať adresu", "Enter address"),
    (
        "s3.pripajam",
        "Připojuji se k serveru médií…",
        "Pripájam sa k serveru médií…",
        "Connecting to the media server…",
    ),
    (
        "s3.nesparovane.text",
        "Tento počítač ještě není se serverem spárován. Kód potvrdíte v telefonu nebo na webu serveru.",
        "Tento počítač ešte nie je so serverom spárovaný. Kód potvrdíte v telefóne alebo na webe servera.",
        "This computer is not paired with the server yet. Confirm the code on your phone or the server's website.",
    ),
    ("s3.nesparovane.tlacidlo", "Spárovat", "Spárovať", "Pair"),
    (
        "s3.chyba.text",
        "Server médií neodpovídá. Zkontrolujte síť a adresu serveru.",
        "Server médií neodpovedá. Skontrolujte sieť a adresu servera.",
        "The media server is not responding. Check the network and the server address.",
    ),
    ("s3.chyba.tlacidlo", "Zkusit znovu", "Skúsiť znova", "Try again"),
    ("iptv.bez_zdroja.nadpis", "Živá TV (IPTV)", "Živá TV (IPTV)", "Live TV (IPTV)"),
    (
        "iptv.bez_zdroja.text",
        "Přidejte zdroj IPTV – nejčastěji Xtream Codes (server, jméno a heslo od poskytovatele), nebo seznam M3U.",
        "Pridajte zdroj IPTV – najčastejšie Xtream Codes (server, meno a heslo od poskytovateľa), alebo zoznam M3U.",
        "Add an IPTV source – usually Xtream Codes (server, user name and password from your provider), or an M3U list.",
    ),
    ("iptv.bez_zdroja.tlacidlo", "Přidat zdroj", "Pridať zdroj", "Add source"),
    ("iptv.zdroj.nadpis", "Živá TV – {menovka}", "Živá TV – {menovka}", "Live TV – {menovka}"),
    (
        "iptv.zdroj.stanic",
        "Stanic ve zdroji: {pocet}",
        "Staníc v zdroji: {pocet}",
        "Channels in the source: {pocet}",
    ),
    (
        "iptv.zdroj.nacitavam",
        "Načítám seznam stanic…",
        "Načítavam zoznam staníc…",
        "Loading the channel list…",
    ),
    (
        "iptv.zdroj.chyba",
        "Seznam stanic se nepodařilo načíst.",
        "Zoznam staníc sa nepodarilo načítať.",
        "The channel list could not be loaded.",
    ),
    (
        "iptv.zdroj.dalsi_krok",
        "Mřížka stanic a přehrávání přijdou v dalším kroku.",
        "Mriežka staníc a prehrávanie prídu v ďalšom kroku.",
        "The channel grid and playback come in the next step.",
    ),
    ("iptv.zdroj.tlacidlo", "Načíst znovu", "Načítať znova", "Reload"),
    ("nastavenia.nadpis", "Nastavení aplikace", "Nastavenia aplikácie", "App settings"),
    ("nastavenia.jazyk", "Jazyk", "Jazyk", "Language"),
    ("nastavenia.menu", "Názvy v levém menu", "Názvy v ľavom menu", "Names in the left menu"),
    ("nastavenia.ano", "Ano", "Áno", "Yes"),
    ("nastavenia.nie", "Ne", "Nie", "No"),
    ("nastavenia.s3", "Server médií", "Server médií", "Media server"),
    ("nastavenia.s3_zabudni", "Odhlásit a zapomenout", "Odhlásiť a zabudnúť", "Sign out and forget"),
    ("nastavenia.nenastavene", "nenastaveno", "nenastavené", "not set"),
    ("nastavenia.iptv", "Zdroj IPTV", "Zdroj IPTV", "IPTV source"),
    ("nastavenia.iptv_odober", "Odebrat", "Odobrať", "Remove"),
    ("nastavenia.verzia", "Verze", "Verzia", "Version"),
    (
        "nastavenia.ulozenie",
        "Hesla a tokeny jsou šifrované pro tento účet Windows (DPAPI).",
        "Heslá a tokeny sú šifrované pre tento účet Windows (DPAPI).",
        "Passwords and tokens are encrypted for this Windows account (DPAPI).",
    ),
    ("prehravanie.nadpis", "Přehrávání", "Prehrávanie", "Playback"),
    (
        "prehravanie.text",
        "Detail titulu a přehrávání ve Windows připravujeme – softwarové dekódování H.264, HEVC a AAC přijde v dalším kroku.",
        "Detail titulu a prehrávanie vo Windows pripravujeme – softvérové dekódovanie H.264, HEVC a AAC príde v ďalšom kroku.",
        "Title details and playback on Windows are on the way – software decoding of H.264, HEVC and AAC comes next.",
    ),
    ("info.ok", "OK", "OK", "OK"),
];

/// Text kľúča v jazyku `j`; neznámy kľúč sa vráti, ako je (skúška stráži, že sa to nestane).
pub fn text(j: Jazyk, kluc: &str) -> &str {
    match KATALOG.iter().find(|(k, ..)| *k == kluc) {
        Some((_, cs, sk, en)) => match j {
            Jazyk::Cs => cs,
            Jazyk::Sk => sk,
            Jazyk::En => en,
        },
        None => kluc,
    }
}

/// Text s parametrami `{meno}`.
pub fn text_s(j: Jazyk, kluc: &str, parametre: &[(&str, &str)]) -> String {
    let mut t = text(j, kluc).to_string();
    for (m, h) in parametre {
        t = t.replace(&format!("{{{m}}}"), h);
    }
    t
}

/// Je kľúč v katalógu (skúšky).
pub fn je_v_katalogu(kluc: &str) -> bool {
    KATALOG.iter().any(|(k, ..)| *k == kluc)
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn katalog_uplny_a_bez_dvojic() {
        for (i, (k, cs, sk, en)) in KATALOG.iter().enumerate() {
            assert!(!cs.is_empty() && !sk.is_empty() && !en.is_empty(), "{k}: prázdny preklad");
            assert!(KATALOG[i + 1..].iter().all(|(d, ..)| d != k), "{k}: kľúč dvakrát");
            // parametre rovnaké vo všetkých jazykoch
            fn par(t: &str) -> Vec<&str> {
                t.split('{').skip(1).filter_map(|c| c.split('}').next()).collect()
            }
            assert_eq!(par(cs), par(sk), "{k}");
            assert_eq!(par(cs), par(en), "{k}");
        }
        assert_eq!(text_s(Jazyk::Sk, "iptv.zdroj.stanic", &[("pocet", "12")]), "Staníc v zdroji: 12");
        assert_eq!(text(Jazyk::Cs, "nic.take"), "nic.take");
    }

    /// Každý kľúč textu, ktorý kód aplikácie používa (reťazec „časť.meno“), je v katalógu aplikácie alebo TV.
    #[test]
    fn pouzite_kluce_su_v_katalogu() {
        // kľúče z katalógu TV (ľavé menu – `obrazovky::menu`)
        const TV: [&str; 4] = ["menu.domov", "s3.domov.nadpis", "menu.ziva_tv", "menu.nastavenia"];
        let zdroje = [
            include_str!("aplikacia.rs"),
            include_str!("obrazovky.rs"),
            include_str!("s3.rs"),
            include_str!("iptv.rs"),
        ];
        let mut chyby = Vec::new();
        let mut pocet = 0;
        for z in zdroje {
            for (i, c) in z.split('"').enumerate() {
                let kluc = i % 2 == 1
                    && c.contains('.')
                    && c.chars()
                        .all(|z| z.is_ascii_lowercase() || z.is_ascii_digit() || z == '_' || z == '.')
                    && !c.starts_with('.')
                    && !c.ends_with('.')
                    && ![".txt", ".bin", ".png", ".rs"].iter().any(|p| c.ends_with(p));
                if !kluc {
                    continue;
                }
                pocet += 1;
                if !je_v_katalogu(c) && !TV.contains(&c) {
                    chyby.push(c.to_string());
                }
            }
        }
        assert!(chyby.is_empty(), "kľúče mimo katalógu: {chyby:?}");
        assert!(pocet > 30, "skúška kľúče nenašla ({pocet})");
        for k in TV {
            assert_ne!(orchidea_tv::texty::text(Jazyk::Sk, k), "?");
        }
    }
}
