//! **H424 – texty aplikácie LÝRA – Moje médiá** (čeština, slovenčina, angličtina) v tvare rozhrania R9 – časť
//! katalógu [`crate::texty`] vo vlastnom súbore (aplikácia v nových súboroch; [`crate::texty::text`] hľadá kľúč aj
//! tu). Prvý úsek kľúča je vždy `lyra`.
//!
//! Tlačidlá ovládača sa v nápovede píšu slovom ako inde (`Ponuka` = tri čiarky), nie znakom.

/// Katalóg: kľúč, čeština, slovenčina, angličtina.
pub(crate) const KATALOG: &[(&str, &str, &str, &str)] = &[
    // záložky v ľavom menu (poradie rozhodnutia vlastníka 25. 12.: Rádiá · Hudba · Videá · Fotky · Hry; Priečinky
    // navyše na konci)
    ("lyra.zalozka.radia", "Rádia", "Rádiá", "Radio"),
    ("lyra.zalozka.hudba", "Hudba", "Hudba", "Music"),
    ("lyra.zalozka.videa", "Videa", "Videá", "Videos"),
    ("lyra.zalozka.fotky", "Fotky", "Fotky", "Photos"),
    ("lyra.zalozka.hry", "Hry", "Hry", "Games"),
    ("lyra.zalozka.priecinky", "Složky", "Priečinky", "Folders"),
    // miesta (rad nad obsahom): druh, za ním podrobnosť od hostiteľa (výrobca a veľkosť)
    ("lyra.miesto.usb", "USB", "USB", "USB"),
    ("lyra.miesto.karta", "Karta", "Karta", "SD card"),
    ("lyra.miesto.krabicka", "V krabičce", "V krabičke", "On this box"),
    ("lyra.miesto.s_podrobnostou", "{druh} · {podrobnost}", "{druh} · {podrobnost}", "{druh} · {podrobnost}"),
    // zoradenie
    ("lyra.zoradenie.nazov", "Podle názvu", "Podľa názvu", "By name"),
    ("lyra.zoradenie.datum", "Nejnovější", "Najnovšie", "Newest first"),
    // stav obsahu
    ("lyra.nacitavam", "Načítám…", "Načítavam…", "Loading…"),
    ("lyra.prehladavam", "Prohledávám zařízení…", "Prehľadávam zariadenie…", "Looking through the device…"),
    (
        "lyra.prazdne.hudba",
        "Na tomto zařízení není žádná hudba.",
        "Na tomto zariadení nie je žiadna hudba.",
        "There is no music on this device.",
    ),
    (
        "lyra.prazdne.videa",
        "Na tomto zařízení nejsou žádná videa.",
        "Na tomto zariadení nie sú žiadne videá.",
        "There are no videos on this device.",
    ),
    (
        "lyra.prazdne.fotky",
        "Na tomto zařízení nejsou žádné fotky.",
        "Na tomto zariadení nie sú žiadne fotky.",
        "There are no photos on this device.",
    ),
    (
        "lyra.prazdne.priecinky",
        "Tato složka je prázdná.",
        "Tento priečinok je prázdny.",
        "This folder is empty.",
    ),
    // záložka bez zariadenia (Rádiá, Hry), kým jej hostiteľ nedal obsah
    ("lyra.prazdne.zatial", "Zatím tu nic není.", "Zatiaľ tu nič nie je.", "There is nothing here yet."),
    (
        "lyra.prazdne.rada",
        "Krabička přehraje videa MKV, MP4, MOV a TS, hudbu MP3, FLAC, M4A, OGG a OPUS a fotky JPEG, PNG a WebP.",
        "Krabička prehrá videá MKV, MP4, MOV a TS, hudbu MP3, FLAC, M4A, OGG a OPUS a fotky JPEG, PNG a WebP.",
        "The box plays MKV, MP4, MOV and TS videos, MP3, FLAC, M4A, OGG and OPUS music and JPEG, PNG and WebP photos.",
    ),
    (
        "lyra.chyba.necitatelne",
        "Zařízení se nedá přečíst. Vytáhněte ho a zasuňte znovu.",
        "Zariadenie sa nedá prečítať. Vytiahnite ho a zasuňte znova.",
        "The device cannot be read. Unplug it and plug it in again.",
    ),
    (
        "lyra.chyba.odpojene",
        "Zařízení bylo odpojeno.",
        "Zariadenie bolo odpojené.",
        "The device was removed.",
    ),
    // bez zariadenia
    ("lyra.bez_zdroja.nadpis", "Žádné zařízení s médii", "Žiadne zariadenie s médiami", "No media device"),
    (
        "lyra.bez_zdroja.text",
        "Zasuňte do krabičky USB klíč nebo disk s fotkami, videi či hudbou. Objeví se tady sám během několika sekund.",
        "Zasuňte do krabičky USB kľúč alebo disk s fotkami, videami či hudbou. Objaví sa tu sám do niekoľkých sekúnd.",
        "Plug a USB stick or drive with photos, videos or music into the box. It shows up here by itself within a few seconds.",
    ),
    ("lyra.bez_zdroja.znova", "Hledat znovu", "Hľadať znova", "Look again"),
    // oprava 26. 12.: bez zariadenia ukázať cestu k Rádiám (zariadenie nepotrebujú)
    ("lyra.napoveda.bez_zariadenia", "Rádia · Zpět", "Rádiá · Späť", "Radios · Back"),
    // nápoveda (jeden riadok dole)
    (
        "lyra.napoveda.zoznam",
        "OK – otevřít · Nabídka – řazení · Zpět",
        "OK – otvoriť · Ponuka – zoradenie · Späť",
        "OK – open · Menu – sort order · Back",
    ),
    (
        "lyra.napoveda.fotka",
        "OK – prezentace · šipky – další fotka · Zpět",
        "OK – prezentácia · šípky – ďalšia fotka · Späť",
        "OK – slideshow · arrows – next photo · Back",
    ),
    (
        "lyra.napoveda.prezentacia",
        "Prezentace běží · OK – zastavit",
        "Prezentácia beží · OK – zastaviť",
        "Slideshow is running · OK – stop",
    ),
    (
        "lyra.napoveda.hudba",
        "OK – pauza · šipky – další skladba · Zpět – zastavit",
        "OK – pauza · šípky – ďalšia skladba · Späť – zastaviť",
        "OK – pause · arrows – next track · Back – stop",
    ),
    (
        "lyra.napoveda.radio",
        "OK – pauza · šipky nebo CH – další stanice · 1–9 – oblíbené · Nabídka – oblíbená · Zpět – zastavit",
        "OK – pauza · šípky alebo CH – ďalšia stanica · 1–9 – obľúbené · Ponuka – obľúbená · Späť – zastaviť",
        "OK – pause · arrows or CH – next station · 1–9 – favourites · Menu – favourite · Back – stop",
    ),
    // H433 – okno merača (ladenie, hlasitosť; mínus a čísla dopĺňa kód)
    (
        "lyra.napoveda.merac",
        "OK – další pohled · Zpět – zavřít",
        "OK – ďalší pohľad · Späť – zavrieť",
        "OK – next view · Back – close",
    ),
    ("lyra.merac.ladenie", "Ladění: {hz} Hz", "Ladenie: {hz} Hz", "Tuning: {hz} Hz"),
    ("lyra.merac.ladenie_priblizne", "Ladění: ≈ {hz} Hz", "Ladenie: ≈ {hz} Hz", "Tuning: ≈ {hz} Hz"),
    ("lyra.merac.ladenie_neurcene", "Ladění: nelze určit", "Ladenie: nedá sa určiť", "Tuning: cannot tell"),
    ("lyra.merac.ladenie_meria", "Ladění: měřím…", "Ladenie: meriam…", "Tuning: measuring…"),
    ("lyra.merac.po_prevode", "po převodu {hz} Hz", "po prevode {hz} Hz", "after conversion {hz} Hz"),
    (
        "lyra.merac.hlasitost",
        "Hlasitost S: {lufs} LUFS",
        "Hlasitosť S: {lufs} LUFS",
        "Loudness S: {lufs} LUFS",
    ),
    ("lyra.merac.hlasitost_meria", "Hlasitost S: měřím…", "Hlasitosť S: meriam…", "Loudness S: measuring…"),
    ("lyra.merac.integrovana", "I {lufs} LUFS", "I {lufs} LUFS", "I {lufs} LUFS"),
    ("lyra.merac.spicka", "špička {db} dBTP", "špička {db} dBTP", "peak {db} dBTP"),
    ("lyra.merac.zisk", "zisk {db} dB", "zisk {db} dB", "gain {db} dB"),
    // poradie zameranej položky v zozname a fotky na celej obrazovke
    ("lyra.poradie", "{i} / {n}", "{i} / {n}", "{i} / {n}"),
    // fotka na celej obrazovke
    (
        "lyra.fotka.chyba",
        "Tuto fotku se nepodařilo zobrazit.",
        "Túto fotku sa nepodarilo zobraziť.",
        "This photo could not be shown.",
    ),
    (
        "lyra.fotka.velka",
        "Tato fotka je na paměť krabičky příliš velká.",
        "Táto fotka je na pamäť krabičky priveľká.",
        "This photo is too large for the box's memory.",
    ),
    // hudba
    ("lyra.hudba.hra", "Hraje", "Hrá", "Playing"),
    ("lyra.hudba.pauza", "Pozastaveno", "Pozastavené", "Paused"),
    ("lyra.hudba.otvara", "Otevírám…", "Otváram…", "Opening…"),
    (
        "lyra.hudba.obraz_zhasne",
        "Obraz za chvíli zhasne, hudba hraje dál.",
        "Obraz o chvíľu zhasne, hudba hrá ďalej.",
        "The picture goes dark in a moment; the music keeps playing.",
    ),
    // rádiá (H430): skupiny staníc ako priečinky, druhý údaj riadku stanice, obrazovka prehrávania
    ("lyra.radia.oblubene", "Oblíbené", "Obľúbené", "Favourites"),
    // H433 – prepínač ladenia (hudba aj rádiá LÝRY; predvolene 440 Hz)
    ("lyra.radia.ladenie_vyp", "Ladění 432 Hz: vypnuto", "Ladenie 432 Hz: vypnuté", "432 Hz tuning: off"),
    ("lyra.radia.ladenie_zap", "Ladění 432 Hz: zapnuto", "Ladenie 432 Hz: zapnuté", "432 Hz tuning: on"),
    (
        "lyra.radia.ladenie_popis",
        "hudba i rádia · OK – změnit",
        "hudba aj rádiá · OK – zmeniť",
        "music and radio · OK – change",
    ),
    ("lyra.radia.temy", "Témata", "Témy", "Topics"),
    ("lyra.radia.skupina.sk", "Slovensko", "Slovensko", "Slovakia"),
    ("lyra.radia.skupina.cz", "Česko", "Česko", "Czechia"),
    ("lyra.radia.skupina.vazna", "Vážná hudba", "Vážna hudba", "Classical"),
    ("lyra.radia.skupina.jazz", "Jazz", "Jazz", "Jazz"),
    ("lyra.radia.skupina.relax", "Relaxace", "Relax", "Chill-out"),
    ("lyra.radia.skupina.detske", "Pro děti", "Pre deti", "For children"),
    ("lyra.radia.skupina.spravy", "Zprávy a mluvené slovo", "Správy a hovorené slovo", "News and talk"),
    ("lyra.radia.skupina.vesmir", "Vesmír", "Vesmír", "Space"),
    ("lyra.radia.skupina.svet", "Hudba světa", "Hudba sveta", "World music"),
    ("lyra.radia.skupina.pop", "Pop a rock", "Pop a rock", "Pop and rock"),
    (
        "lyra.radia.popis",
        "{format} · kvalita {n} z 5",
        "{format} · kvalita {n} z 5",
        "{format} · quality {n} of 5",
    ),
    ("lyra.radia.naposledy", "naposledy", "naposledy", "last played"),
    ("lyra.radia.oblubena", "oblíbená", "obľúbená", "favourite"),
    // hlásenia (okno s tlačidlom OK) – nikdy ticho
    ("lyra.hlasenie.ok", "OK", "OK", "OK"),
    (
        "lyra.hlasenie.video.nadpis",
        "Video se nedá přehrát",
        "Video sa nedá prehrať",
        "The video cannot be played",
    ),
    (
        "lyra.hlasenie.video.text",
        "Tento druh videa krabička neumí ({format}). Přehraje videa H.264 a HEVC v souborech MKV, MP4, MOV a TS.",
        "Tento druh videa krabička nevie ({format}). Prehrá videá H.264 a HEVC v súboroch MKV, MP4, MOV a TS.",
        "The box cannot play this kind of video ({format}). It plays H.264 and HEVC video in MKV, MP4, MOV and TS files.",
    ),
    (
        "lyra.hlasenie.video.text_bez",
        "Tento soubor krabička neumí přehrát. Přehraje videa H.264 a HEVC v souborech MKV, MP4, MOV a TS.",
        "Tento súbor krabička nevie prehrať. Prehrá videá H.264 a HEVC v súboroch MKV, MP4, MOV a TS.",
        "The box cannot play this file. It plays H.264 and HEVC video in MKV, MP4, MOV and TS files.",
    ),
    (
        "lyra.hlasenie.zvuk.nadpis",
        "Skladba se nedá přehrát",
        "Skladba sa nedá prehrať",
        "The track cannot be played",
    ),
    (
        "lyra.hlasenie.zvuk.text",
        "Tento druh zvuku krabička neumí ({format}). Přehraje MP3, FLAC, AAC (M4A), Opus a AC-3.",
        "Tento druh zvuku krabička nevie ({format}). Prehrá MP3, FLAC, AAC (M4A), Opus a AC-3.",
        "The box cannot play this kind of audio ({format}). It plays MP3, FLAC, AAC (M4A), Opus and AC-3.",
    ),
    (
        "lyra.hlasenie.zvuk.text_bez",
        "Tento soubor krabička neumí přehrát. Přehraje MP3, FLAC, AAC (M4A), Opus a AC-3.",
        "Tento súbor krabička nevie prehrať. Prehrá MP3, FLAC, AAC (M4A), Opus a AC-3.",
        "The box cannot play this file. It plays MP3, FLAC, AAC (M4A), Opus and AC-3.",
    ),
    (
        "lyra.hlasenie.subor.nadpis",
        "Soubor se nedá přečíst",
        "Súbor sa nedá prečítať",
        "The file cannot be read",
    ),
    (
        "lyra.hlasenie.subor.text",
        "Soubor je poškozený, nebo bylo zařízení odpojeno. Zkuste zařízení vytáhnout a zasunout znovu.",
        "Súbor je poškodený, alebo bolo zariadenie odpojené. Skúste zariadenie vytiahnuť a zasunúť znova.",
        "The file is damaged or the device was removed. Try unplugging the device and plugging it in again.",
    ),
    (
        "lyra.hlasenie.prehravanie.nadpis",
        "Přehrávání se nepodařilo",
        "Prehrávanie sa nepodarilo",
        "Playback failed",
    ),
    (
        "lyra.hlasenie.prehravanie.text",
        "Soubor se nepodařilo přehrát až do konce. Může být poškozený nebo neúplný.",
        "Súbor sa nepodarilo prehrať až do konca. Môže byť poškodený alebo neúplný.",
        "The file could not be played to the end. It may be damaged or incomplete.",
    ),
    ("lyra.hlasenie.velky.nadpis", "Soubor je příliš velký", "Súbor je priveľký", "The file is too large"),
    (
        "lyra.hlasenie.velky.text",
        "Tento soubor je na paměť krabičky příliš velký. Zkuste ho přehrát z USB klíče.",
        "Tento súbor je na pamäť krabičky priveľký. Skúste ho prehrať z USB kľúča.",
        "This file is too large for the box's memory. Try playing it from a USB stick.",
    ),
    (
        "lyra.hlasenie.odpojene.nadpis",
        "Zařízení bylo odpojeno",
        "Zariadenie bolo odpojené",
        "The device was removed",
    ),
    (
        "lyra.hlasenie.odpojene.text",
        "Zařízení, ze kterého jste přehrávali, už není připojené.",
        "Zariadenie, z ktorého ste prehrávali, už nie je pripojené.",
        "The device you were playing from is no longer connected.",
    ),
    (
        "lyra.hlasenie.teplo.nadpis",
        "Krabička je příliš teplá",
        "Krabička je príliš teplá",
        "The box is too warm",
    ),
    (
        "lyra.hlasenie.teplo.text",
        "Video 4K krabičku příliš zahřívalo, proto se zastavilo. Nechte ji chvíli vychladnout – místo, kde jste skončili, si pamatuje.",
        "Video 4K krabičku príliš zohrievalo, preto sa zastavilo. Nechajte ju chvíľu vychladnúť – miesto, kde ste skončili, si pamätá.",
        "The 4K video was heating the box too much, so it was stopped. Let the box cool down for a while – it remembers where you stopped.",
    ),
    (
        "lyra.hlasenie.stanica.nadpis",
        "Stanice teď nehraje",
        "Stanica teraz nehrá",
        "The station is not playing",
    ),
    (
        "lyra.hlasenie.stanica.text",
        "Stanici se nepodařilo naladit. Možná právě nevysílá nebo změnila adresu, případně nefunguje připojení k internetu. Zkuste jinou stanici.",
        "Stanicu sa nepodarilo naladiť. Možno práve nevysiela alebo zmenila adresu, prípadne nefunguje pripojenie na internet. Skúste inú stanicu.",
        "The station could not be tuned. It may be off the air, it may have changed its address, or the internet connection is down. Try another station.",
    ),
];

#[cfg(test)]
mod skusky {
    use super::KATALOG;

    /// Katalóg je úplný vo všetkých troch jazykoch, kľúče sú v tvare R9 s prvým úsekom `lyra`, žiadny kľúč nie je
    /// dvakrát (ani v hlavnom katalógu – [`crate::texty::text`] by vrátil ten prvý) a parametre sú rovnaké.
    #[test]
    fn katalog_lyry_je_uplny() {
        for (i, (k, cs, sk, en)) in KATALOG.iter().enumerate() {
            assert!(!cs.trim().is_empty() && !sk.trim().is_empty() && !en.trim().is_empty(), "{k}");
            assert!(
                k.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_'),
                "{k}"
            );
            assert!(k.starts_with("lyra."), "{k}: prvý úsek je obrazovka");
            assert!(KATALOG[i + 1..].iter().all(|(d, ..)| d != k), "{k} dvakrát");
            let par = |s: &str| {
                let mut v: Vec<String> =
                    s.split('{').skip(1).filter_map(|p| p.split('}').next()).map(String::from).collect();
                v.sort();
                v
            };
            assert!(par(cs) == par(sk) && par(cs) == par(en), "{k}: parametre sa líšia");
            for j in crate::texty::Jazyk::VSETKY {
                assert_ne!(crate::texty::text(j, k), "?", "{k}");
            }
        }
    }

    /// Každý znak textov je v písme (chýbajúci by sa nakreslil ako „?“).
    #[test]
    fn kazdy_znak_katalogu_lyry_je_v_pisme() {
        let p = orchidea_pismo::Pismo::stonka();
        let mut chyby = Vec::new();
        for (k, cs, sk, en) in KATALOG {
            for t in [cs, sk, en] {
                let mut v_param = false;
                for c in t.chars() {
                    match c {
                        '{' => v_param = true,
                        '}' => v_param = false,
                        c if !v_param && !c.is_whitespace() && !p.ma(c) => {
                            chyby.push(format!("{k}: „{c}“ (U+{:04X})", c as u32));
                        }
                        _ => {}
                    }
                }
            }
        }
        assert!(chyby.is_empty(), "{}", chyby.join("\n"));
    }

    /// Každý kľúč `lyra.…` napísaný v kóde aplikácie je v katalógu a každý kľúč katalógu sa v kóde používa.
    #[test]
    fn kazdy_kluc_z_kodu_lyry_je_v_katalogu() {
        let zdroje = [
            include_str!("media.rs"),
            include_str!("fotka.rs"),
            include_str!("hudba.rs"),
            include_str!("radia.rs"),
            include_str!("merac.rs"),
        ];
        let mut pouzite = std::collections::BTreeSet::new();
        for z in zdroje {
            for cast in z.split('"').skip(1).step_by(2) {
                if cast.starts_with("lyra.")
                    && cast.chars().all(|c| c.is_ascii_lowercase() || c == '.' || c == '_')
                {
                    assert!(KATALOG.iter().any(|(k, ..)| *k == cast), "kľúč {cast} chýba v katalógu");
                    pouzite.insert(cast.to_string());
                }
            }
        }
        assert!(pouzite.len() >= 20, "málo kľúčov v kóde: {}", pouzite.len());
        for (k, ..) in KATALOG {
            assert!(pouzite.contains(*k), "kľúč {k} sa v kóde nepoužíva");
        }
    }
}
