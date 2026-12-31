//! **H477 (A, 27. 12. 2026) – texty otázok „Vyrobiť nový kľúč ORCHIDEA“ na Domove** (presunuté z `otazka.rs` –
//! klon karty H318, H327). Cesta: výpis obsahu cieľa len čítaním (`kluc_vypis`) → kód 4 náhodnými číslicami
//! (`kluc_kod`, číslice ovládača idú ako odpoveď `cislica0` … `cislica9`) → odpočet 10 s (`kluc_odpocet`) →
//! kontrola (`klon_overuje`) → kopírovanie (`klon_kopiruje`) → hotovo s pokynmi (`klon_hotovo`). Predvolené je
//! vždy Zrušiť. Mená súborov a menovky z výpisu sú len na TV (do denníka nejdú).

use super::{Obsah, gb, t};
use crate::otazka::PrijataOtazka;
use orchidea_tv::texty::Jazyk;

fn zrusit(j: Jazyk) -> (&'static str, String) {
    ("zrusit", t(j, "Zrušiť", "Zrušit", "Cancel"))
}

/// Model a veľkosť cieľa: „SanDisk Ultra, 32,0 GB“.
fn ciel(o: &PrijataOtazka, j: Jazyk) -> String {
    let model = o
        .pole("model")
        .filter(|m| !m.is_empty())
        .map_or_else(|| t(j, "disk", "disk", "drive"), str::to_string);
    format!("{model}, {}", gb(j, o.cislo("bajtov").unwrap_or(0)))
}

/// Riadok jedného oddielu výpisu: „Oddiel 1: FAT32 „FOTKY“, 32,0 GB – 812 súborov (9,0 GB): DCIM, Fotky“.
fn oddiel(o: &PrijataOtazka, j: Jazyk, i: usize) -> Option<String> {
    let k = |p: &str| format!("o{i}_{p}");
    let druh = o.pole(&k("druh"))?;
    let druh =
        if druh == "iný" { t(j, "iný systém", "jiný systém", "other system") } else { druh.to_string() };
    let mut r = t(j, "Oddiel ", "Oddíl ", "Partition ") + &format!("{i}: {druh}");
    if let Some(m) = o.pole(&k("menovka")).filter(|m| !m.is_empty()) {
        r += &format!(" „{m}“");
    }
    r += &format!(", {}", gb(j, o.cislo(&k("bajtov")).unwrap_or(0)));
    if let Some(n) = o.cislo(&k("suborov")) {
        r += &format!(" – {n} {}", t(j, "súborov", "souborů", "files"));
        r += &format!(" ({})", gb(j, o.cislo(&k("obsadene")).unwrap_or(0)));
    }
    if let Some(p) = o.pole(&k("polozky")).filter(|p| !p.is_empty()) {
        r += ": ";
        r += &p.split('/').collect::<Vec<_>>().join(", ");
    }
    Some(r)
}

/// **Výpis obsahu cieľa** (len čítanie) – predvolené Zrušiť, Ďalej vedie ku kódu.
pub(super) fn vypis(o: &PrijataOtazka, j: Jazyk) -> Obsah {
    let mut odseky = vec![t(j, "Cieľový disk: ", "Cílový disk: ", "Target drive: ") + &ciel(o, j) + "."];
    if o.cislo("prazdny") == Some(1) {
        odseky.push(t(j, "Disk je prázdny.", "Disk je prázdný.", "The drive is empty."));
    } else if o.cislo("gpt") == Some(1) {
        odseky.push(t(
            j,
            "Disk má tabuľku oddielov GPT (z iného počítača) – jeho obsah nevypisujem.",
            "Disk má tabulku oddílů GPT (z jiného počítače) – jeho obsah nevypisuji.",
            "The drive has a GPT partition table (from another computer) – its contents are not listed.",
        ));
    } else {
        odseky.push(t(j, "Na disku je:", "Na disku je:", "On the drive:"));
        odseky.extend((1..=4).filter_map(|i| oddiel(o, j, i)));
    }
    if o.cislo("orchidea") == Some(1) {
        odseky.push(t(
            j,
            "Na disku je už systém ORCHIDEA (staršia kópia?).",
            "Na disku už je systém ORCHIDEA (starší kopie?).",
            "The drive already holds an ORCHIDEA system (an older copy?).",
        ));
    }
    if o.cislo("uplny") == Some(0) && o.cislo("prazdny") != Some(1) {
        odseky.push(t(
            j,
            "Súbory sa nepodarilo prečítať celé.",
            "Soubory se nepodařilo přečíst celé.",
            "The files could not be read completely.",
        ));
    }
    odseky.push(t(
        j,
        "Všetko na tomto disku sa zmaže a nahradí kópiou systému so všetkými nastaveniami (IPTV, Kinovna, počasie, \
         obľúbené).",
        "Vše na tomto disku se smaže a nahradí kopií systému se všemi nastaveními (IPTV, Kinovna, počasí, \
         oblíbené).",
        "Everything on this drive will be erased and replaced with a copy of the system with all settings (IPTV, \
         Kinovna, weather, favourites).",
    ));
    odseky.push(t(
        j,
        "Zatiaľ sa na disk nič nezapísalo – len sa prečítal.",
        "Zatím se na disk nic nezapsalo – jen se přečetl.",
        "Nothing has been written yet – the drive was only read.",
    ));
    Obsah {
        nadpis: t(j, "Vyrobiť nový kľúč ORCHIDEA", "Vyrobit nový klíč ORCHIDEA", "Make a new ORCHIDEA key"),
        odseky,
        tlacidla: vec![zrusit(j), ("pokracovat", t(j, "Ďalej", "Dále", "Next"))],
        // H477: predvolené Zrušiť
        zamerane: 0,
        priebeh: None,
    }
}

/// **Potvrdenie kódom**: 4 náhodné číslice na ovládači; jediné tlačidlo Zrušiť.
pub(super) fn kod(o: &PrijataOtazka, j: Jazyk) -> Obsah {
    let kod: Vec<String> = o.pole("kod").unwrap_or("").chars().map(String::from).collect();
    let zadane = o.cislo("zadane").unwrap_or(0) as usize;
    let stav: Vec<&str> = (0..kod.len()).map(|i| if i < zadane { "●" } else { "_" }).collect();
    let mut odseky = vec![
        t(j, "Disk ", "Disk ", "The drive ")
            + &ciel(o, j)
            + &t(j, " sa celý zmaže.", " se celý smaže.", " will be erased completely."),
        t(
            j,
            "Na ovládači stlačte číslice:  ",
            "Na ovladači stiskněte číslice:  ",
            "Press these digits on the remote:  ",
        ) + &kod.join(" "),
        t(j, "Zadané:  ", "Zadáno:  ", "Entered:  ") + &stav.join(" "),
    ];
    if o.cislo("zlych").unwrap_or(0) > 0 {
        odseky.push(t(
            j,
            "Kód nesedel – platí nový kód vyššie.",
            "Kód neseděl – platí nový kód výše.",
            "The code did not match – use the new code above.",
        ));
    }
    odseky.push(t(j, "Zrušiť = nič sa nestane.", "Zrušit = nic se nestane.", "Cancel = nothing happens."));
    Obsah {
        nadpis: t(j, "Potvrďte kódom", "Potvrďte kódem", "Confirm with the code"),
        odseky,
        tlacidla: vec![zrusit(j)],
        zamerane: 0,
        priebeh: None,
    }
}

/// **Odpočet 10 s** pred prvým zápisom – Zrušiť ešte nič nezapísal.
pub(super) fn odpocet(o: &PrijataOtazka, j: Jazyk) -> Obsah {
    let n = o.cislo("zostava").unwrap_or(0);
    Obsah {
        nadpis: t(j, "Začínam o ", "Začínám za ", "Starting in ") + &format!("{n} s"),
        odseky: vec![
            t(j, "Disk ", "Disk ", "The drive ")
                + &ciel(o, j)
                + &t(
                    j,
                    " sa o chvíľu zmaže a vznikne z neho nový kľúč ORCHIDEA.",
                    " se za chvíli smaže a vznikne z něj nový klíč ORCHIDEA.",
                    " will be erased in a moment and become a new ORCHIDEA key.",
                ),
            t(
                j,
                "Ešte môžete zrušiť – zatiaľ sa nič nezapísalo.",
                "Ještě můžete zrušit – zatím se nic nezapsalo.",
                "You can still cancel – nothing has been written yet.",
            ),
        ],
        tlacidla: vec![zrusit(j)],
        zamerane: 0,
        priebeh: Some(((10u64.saturating_sub(n)) * 100).min(1000) as u16),
    }
}

/// Kontrola nového kľúča po potvrdení (zapisovateľnosť, rýchlosť, skutočná kapacita) – potom hneď kópia.
pub(super) fn overuje(o: &PrijataOtazka, j: Jazyk) -> Obsah {
    Obsah {
        nadpis: t(j, "Kontrolujem nový kľúč…", "Kontroluji nový klíč…", "Checking the new key…"),
        odseky: vec![
            ciel(o, j) + ".",
            t(
                j,
                "Skúšam skutočnú kapacitu, rýchlosť a zápis. Potom hneď začne kopírovanie.",
                "Zkouším skutečnou kapacitu, rychlost a zápis. Pak hned začne kopírování.",
                "Testing real capacity, speed and writing. Copying starts right after.",
            ),
        ],
        tlacidla: vec![("zrusit", t(j, "Zastaviť", "Zastavit", "Stop"))],
        zamerane: 0,
        priebeh: Some(o.cislo("priebeh").unwrap_or(0).min(1000) as u16),
    }
}

pub(super) fn vysledok(o: &PrijataOtazka, j: Jazyk, model: &str) -> Obsah {
    let hlasena = o.cislo("bajtov").unwrap_or(0);
    let skutocne = o.cislo("skutocne").unwrap_or(hlasena);
    let potrebne = gb(j, o.cislo("potrebne").unwrap_or(0));
    // H477: výsledok sa ukazuje len pri nevhodnom disku (vhodný sa po potvrdení kódom kopíruje hneď)
    let dovod = o.pole("dovod").unwrap_or("-");
    let preco = match dovod {
        "falosna" => {
            t(
                j,
                "Falošná kapacita: disk hlási ",
                "Falešná kapacita: disk hlásí ",
                "Fake capacity: the drive reports ",
            ) + &gb(j, hlasena)
                + &t(
                    j,
                    ", ale spoľahlivo uloží len ",
                    ", ale spolehlivě uloží jen ",
                    " but reliably stores only ",
                )
                + &gb(j, skutocne)
                + &t(j, ". Údaje by sa stratili.", ". Data by se ztratila.", ". Data would be lost.")
        }
        "len_citanie" => t(
            j,
            "Na disk sa nedá zapisovať (je len na čítanie – skontrolujte prepínač na karte).",
            "Na disk nelze zapisovat (je jen pro čtení – zkontrolujte přepínač na kartě).",
            "The drive cannot be written (read-only – check the lock switch on the card).",
        ),
        "chybne_miesta" => t(j, "Disk má chybné miesta.", "Disk má vadná místa.", "The drive has bad spots."),
        "maly" => t(
            j,
            "Disk je príliš malý – treba aspoň 8 GB.",
            "Disk je příliš malý – je třeba aspoň 8 GB.",
            "The drive is too small – at least 8 GB is needed.",
        ),
        "nezmesti" => {
            t(j, "Údaje (", "Data (", "The data (")
                + &potrebne
                + &t(j, ") sa na disk nezmestia.", ") se na disk nevejdou.", ") do not fit on the drive.")
        }
        _ => t(
            j,
            "Zápis na disk zlyhal – disk je pravdepodobne pokazený.",
            "Zápis na disk selhal – disk je pravděpodobně vadný.",
            "Writing to the drive failed – it is probably faulty.",
        ),
    };
    Obsah {
        nadpis: t(
            j,
            "Tento disk sa na kópiu nehodí",
            "Tento disk se na kopii nehodí",
            "This drive is not suitable",
        ),
        odseky: vec![
            format!("{model}."),
            preco,
            t(
                j,
                "Disk sa nezmenil. Vytiahnite ho a pripojte iný (aspoň 8 GB, najlepšie značkový).",
                "Disk se nezměnil. Vytáhněte ho a připojte jiný (aspoň 8 GB, nejlépe značkový).",
                "The drive was not changed. Unplug it and connect another one (8 GB or more, a known brand).",
            ),
        ],
        tlacidla: vec![("zavri", t(j, "Zavrieť", "Zavřít", "Close"))],
        zamerane: 0,
        priebeh: None,
    }
}

pub(super) fn kopiruje(o: &PrijataOtazka, j: Jazyk) -> Obsah {
    let faza = match o.pole("faza").unwrap_or("") {
        "prvy" => t(j, "1. oddiel – systém", "1. oddíl – systém", "Partition 1 – system"),
        "druhy" => t(
            j,
            "2. oddiel – nastavenia a údaje",
            "2. oddíl – nastavení a data",
            "Partition 2 – settings and data",
        ),
        "kontrola" => t(
            j,
            "Kontrolujem kópiu (kontrolný súčet)",
            "Kontroluji kopii (kontrolní součet)",
            "Verifying the copy (checksum)",
        ),
        "zavadzac" => t(j, "Zavádzač", "Zavaděč", "Boot loader"),
        "tabulka" => t(j, "Dokončujem", "Dokončuji", "Finishing"),
        _ => t(j, "Pripravujem disk", "Připravuji disk", "Preparing the drive"),
    };
    let promile = o.cislo("priebeh").unwrap_or(0).min(1000);
    let zostava = o.cislo("zostava_s").unwrap_or(0);
    let mut stav = format!("{} %", promile / 10);
    if zostava > 0 {
        stav += &t(j, " – zostáva asi ", " – zbývá asi ", " – about ");
        stav += &format!("{} min", zostava.div_ceil(60));
        stav += &t(j, "", "", " left");
    }
    let nadpis = match o.pole("pauza") {
        Some("teplo") => t(
            j,
            "Pauza – krabička sa ochladzuje",
            "Pauza – krabička se ochlazuje",
            "Paused – the box is cooling down",
        ),
        Some("kluc") => t(
            j,
            "Pauza – disk sa ochladzuje",
            "Pauza – disk se ochlazuje",
            "Paused – the drive is cooling down",
        ),
        _ => t(j, "Kopírujem systém…", "Kopíruji systém…", "Copying the system…"),
    };
    let teplota = o.pole("teplota").filter(|x| *x != "-").map_or(String::new(), |x| {
        t(j, "Teplota krabičky ", "Teplota krabičky ", "Box temperature ") + x + " °C."
    });
    Obsah {
        nadpis,
        odseky: vec![
            format!("{faza}: {stav}"),
            teplota,
            t(
                j,
                "Disk nevyťahujte a krabičku nevypínajte. Film ani aktualizácia teraz nepôjdu.",
                "Disk nevytahujte a krabičku nevypínejte. Film ani aktualizace teď nepůjdou.",
                "Do not unplug the drive or switch the box off. Films and updates wait.",
            ),
        ],
        tlacidla: vec![("zastavit", t(j, "Zastaviť", "Zastavit", "Stop"))],
        zamerane: 0,
        priebeh: Some(promile as u16),
    }
}

/// Hotovo – **H477:** pokyny pre kľúč: Vypnúť → odpojiť napájanie → nový kľúč do USB 2.0 → zapojiť; starý ako záloha.
pub(super) fn hotovo(o: &PrijataOtazka, j: Jazyk, kluc: bool) -> Obsah {
    let vynechane = o.cislo("vynechane").unwrap_or(0);
    let mut odseky = vec![
        t(
            j,
            "Kópia je hotová a overená spätným čítaním (",
            "Kopie je hotová a ověřená zpětným čtením (",
            "The copy is done and verified by reading it back (",
        ) + &format!("{} ", o.cislo("suborov").unwrap_or(0))
            + &t(j, "súborov, ", "souborů, ", "files, ")
            + &gb(j, o.cislo("bajtov").unwrap_or(0))
            + ").",
        if vynechane > 0 {
            format!("{vynechane} ")
                + &t(
                    j,
                    "poškodených súborov sa preskočilo.",
                    "poškozených souborů bylo přeskočeno.",
                    "damaged files were skipped.",
                )
        } else {
            String::new()
        },
    ];
    if kluc {
        odseky.extend([
            t(j, "1. Vypnite krabičku.", "1. Vypněte krabičku.", "1. Turn the box off."),
            t(
                j,
                "2. Odpojte napájanie (vytiahnite napájací kábel).",
                "2. Odpojte napájení (vytáhněte napájecí kabel).",
                "2. Disconnect the power (unplug the power cable).",
            ),
            t(
                j,
                "3. Starý kľúč vytiahnite a nový zasuňte do USB 2.0 – tam, kde bol starý.",
                "3. Starý klíč vytáhněte a nový zasuňte do USB 2.0 – tam, kde byl starý.",
                "3. Remove the old key and put the new one into USB 2.0 – where the old one was.",
            ),
            t(
                j,
                "4. Zapojte napájanie – krabička naštartuje z nového kľúča.",
                "4. Zapojte napájení – krabička naběhne z nového klíče.",
                "4. Connect the power – the box starts from the new key.",
            ),
            t(
                j,
                "Starý kľúč si odložte ako zálohu.",
                "Starý klíč si uschovejte jako zálohu.",
                "Keep the old key as a backup.",
            ),
        ]);
    } else {
        odseky.extend([
            t(
                j,
                "1. Vypnite krabičku a odpojte napájanie.",
                "1. Vypněte krabičku a odpojte napájení.",
                "1. Turn the box off and disconnect the power.",
            ),
            t(
                j,
                "2. Vytiahnite starú kartu a dajte na jej miesto novú kópiu.",
                "2. Vytáhněte starou kartu a dejte na její místo novou kopii.",
                "2. Remove the old card and put the new copy in its place.",
            ),
            t(
                j,
                "3. Zapojte napájanie. Starú kartu si odložte ako zálohu.",
                "3. Zapojte napájení. Starou kartu si uschovejte jako zálohu.",
                "3. Connect the power. Keep the old card as a backup.",
            ),
        ]);
    }
    let nadpis = if kluc {
        t(j, "Nový kľúč ORCHIDEA je hotový", "Nový klíč ORCHIDEA je hotový", "The new ORCHIDEA key is ready")
    } else {
        t(j, "Hotovo – vymeňte kartu", "Hotovo – vyměňte kartu", "Done – replace the card")
    };
    Obsah { nadpis, odseky, tlacidla: vec![("ok", "OK".to_string())], zamerane: 0, priebeh: None }
}

pub(super) fn chyba(o: &PrijataOtazka, j: Jazyk) -> Obsah {
    let dovod = o.pole("dovod").unwrap_or("");
    let sprava = o.pole("sprava").unwrap_or("");
    let preco = match dovod {
        "odpojeny" => t(
            j,
            "Disk bol vytiahnutý alebo vymenený.",
            "Disk byl vytažen nebo vyměněn.",
            "The drive was unplugged or replaced.",
        ),
        "zmena" => t(
            j,
            "Kým bola otázka na obrazovke, zmenili sa pripojené disky. Pre istotu som skončil.",
            "Zatímco byla otázka na obrazovce, změnily se připojené disky. Pro jistotu jsem skončil.",
            "The connected drives changed while the question was on screen. Stopped to be safe.",
        ),
        "zastaveny" => {
            t(j, "Kopírovanie bolo zastavené.", "Kopírování bylo zastaveno.", "Copying was stopped.")
        }
        "overenie" => {
            t(j, "Kontrola disku zlyhala: ", "Kontrola disku selhala: ", "The drive check failed: ") + sprava
        }
        _ => sprava.to_string(),
    };
    let zaver = match dovod {
        "zmena" => t(j, "Nič sa nezapísalo.", "Nic se nezapsalo.", "Nothing was written."),
        "overenie" => t(
            j,
            "Kópia sa nezačala. Skúste iný kľúč (8–256 GB, najlepšie značkový).",
            "Kopie se nezačala. Zkuste jiný klíč (8–256 GB, nejlépe značkový).",
            "The copy did not start. Try another key (8–256 GB, a known brand).",
        ),
        _ => t(
            j,
            "Nový disk je označený ako neplatný – nepoužívajte ho. Skúsiť znova: Nastavenia → Systém → Vyrobiť nový \
             kľúč ORCHIDEA.",
            "Nový disk je označen jako neplatný – nepoužívejte ho. Zkusit znovu: Nastavení → Systém → Vyrobit nový \
             klíč ORCHIDEA.",
            "The new drive is marked invalid – do not use it. To try again: Settings → System → Make a new ORCHIDEA \
             key.",
        ),
    };
    Obsah {
        nadpis: t(j, "Nový kľúč sa nepodaril", "Nový klíč se nepodařil", "The new key failed"),
        odseky: vec![preco, zaver],
        tlacidla: vec![("ok", "OK".to_string())],
        zamerane: 0,
        priebeh: None,
    }
}

/// Tlačidlo z Nastavení, ale nový kľúč sa nedá ponúknuť (žiadny vhodný disk, viac diskov, nečitateľný disk,
/// neznámy spúšťací disk).
pub(super) fn ziadny(o: &PrijataOtazka, j: Jazyk) -> Obsah {
    let preco = match o.pole("dovod").unwrap_or("") {
        "viac" => t(
            j,
            "Na USB je pripojených viac diskov, ktoré by sa dali prepísať. Nechajte pripojený len nový kľúč a skúste to znova.",
            "Na USB je připojeno více disků, které by šlo přepsat. Nechte připojený jen nový klíč a zkuste to znovu.",
            "More than one USB drive that could be overwritten is connected. Leave only the new key and try again.",
        ),
        "spustaci" => t(
            j,
            "Nedá sa zistiť, z ktorého disku krabička beží, preto sa nič nekopíruje.",
            "Nedá se zjistit, ze kterého disku krabička běží, proto se nic nekopíruje.",
            "The box cannot tell which drive it runs from, so nothing is copied.",
        ),
        "necitatelny" => t(
            j,
            "Nový kľúč sa nedá prečítať – nedá sa ukázať, čo je na ňom, preto sa nič nekopíruje. Skúste iný kľúč.",
            "Nový klíč nelze přečíst – nedá se ukázat, co je na něm, proto se nic nekopíruje. Zkuste jiný klíč.",
            "The new key cannot be read – its contents cannot be shown, so nothing is copied. Try another key.",
        ),
        _ => t(
            j,
            "Nenašiel som vhodný kľúč. Zasuňte nový USB kľúč 8–256 GB (do modrého USB 3, ak ho krabička má) a skúste to znova.",
            "Nenašel jsem vhodný klíč. Zasuňte nový USB klíč 8–256 GB (do modrého USB 3, pokud ho krabička má) a zkuste to znovu.",
            "No suitable key found. Plug in a new 8–256 GB USB key (into the blue USB 3 port if the box has one) and try again.",
        ),
    };
    Obsah {
        nadpis: t(j, "Vyrobiť nový kľúč ORCHIDEA", "Vyrobit nový klíč ORCHIDEA", "Make a new ORCHIDEA key"),
        odseky: vec![preco, t(j, "Nič sa nezmenilo.", "Nic se nezměnilo.", "Nothing was changed.")],
        tlacidla: vec![("ok", "OK".to_string())],
        zamerane: 0,
        priebeh: None,
    }
}
