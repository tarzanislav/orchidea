//! **H318 (A, 18. 12. 2026) – otázka správcu systému na Domove** (klon karty; neskôr aj iné zásahy, ktoré prepisujú
//! karty a kľúče len po potvrdení človekom – H317). KLÍČ pošle `OTAZKA id=… druh=… polia…` ([`crate::otazka`]),
//! Domov ukáže panel `orchidea_tv::otazka::Otazka` s textami v svojom jazyku ([`obsah`]) a tlačidlo pošle späť
//! `ODPOVED id=… volba=<slovo>`. Panel nič sám nerozhoduje: ostane otvorený, kým KLÍČ nepošle ďalší stav alebo
//! `OTAZKA_ZAVRI` (bez riadku od KLÍČA 15 min sa zavrie sám). Ostatné vstupy odloží pre Domov.
//!
//! Nový druh otázky = nová vetva v [`obsah`] (nadpis, odseky, tlačidlá so slovami odpovede, zameranie, priebeh).

use super::{
    KoniecSetrica, KrokObrazu, Obrazovka, StavObrazu, Vstup, kluce_vstupu, prijmi_do, setric_nad_relaciou,
    zhasni_relaciu,
};
use crate::otazka::{PrijataOtazka, RiadokOtazky};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::otazka::{Otazka, Volba};
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::miery::StupnicaTv;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Bez riadku od správcu systému tak dlho sa panel zavrie sám (KLÍČ otázku opakuje každých 15 s).
const BEZ_SPRAVY: Duration = Duration::from_secs(15 * 60);

/// **H443:** otázka hlásení chýb pri prvom štarte sa ukáže sama 2 s po prvom obraze Domova – kláves, ktorý človek
/// stlačil tesne pred ňou (práve niečo robil na Domove), ju nesmie odpovedať omylom (áno/nie sa ukladá natrvalo).
/// Toľko po otvorení panelu sa klávesy neberú (len pre tento druh; panely, ktoré otvára človek, bez zmeny).
const OCHRANA_KLAVESU: Duration = Duration::from_millis(800);

/// **H443:** kláves `od_otvorenia` po otvorení panelu druhu `druh` sa nezoberie (ochrana pred omylom).
fn klaves_v_ochrane(druh: &str, od_otvorenia: Duration) -> bool {
    druh == crate::hlasenia_von::DRUH_OTAZKY && od_otvorenia < OCHRANA_KLAVESU
}

/// Obsah panelu: nadpis, odseky, tlačidlá (slovo odpovede, text), zameranie, priebeh (‰).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Obsah {
    pub nadpis: String,
    pub odseky: Vec<String>,
    pub tlacidla: Vec<(&'static str, String)>,
    pub zamerane: usize,
    pub priebeh: Option<u16>,
}

/// Text v jazyku Domova: (slovensky, česky, anglicky).
fn t(j: Jazyk, sk: &str, cs: &str, en: &str) -> String {
    match j {
        Jazyk::Sk => sk,
        Jazyk::Cs => cs,
        Jazyk::En => en,
    }
    .to_string()
}

/// Veľkosť v GB (10⁹ – ako na obale) s jednou desatinou, v češtine a slovenčine s desatinnou čiarkou.
fn gb(j: Jazyk, b: u64) -> String {
    let s = format!("{:.1} GB", b as f64 / 1e9);
    if j == Jazyk::En { s } else { s.replace('.', ",") }
}

/// Desatiny (×10) ako číslo s jednou desatinou.
fn desatiny(j: Jazyk, x: u64) -> String {
    let s = format!("{}.{}", x / 10, x % 10);
    if j == Jazyk::En { s } else { s.replace('.', ",") }
}

/// Obsah panelu pre otázku; neznámy druh `None` (panel sa neukáže, Domov odpovie `spat`).
pub(super) fn obsah(o: &PrijataOtazka, j: Jazyk) -> Option<Obsah> {
    let model = o
        .pole("model")
        .filter(|m| !m.is_empty())
        .map_or_else(|| t(j, "disk", "disk", "drive"), str::to_string);
    let velkost = gb(j, o.cislo("bajtov").unwrap_or(0));
    let kluc = o.pole("nosic") == Some("kluc");
    let tlacidlo = |slovo: &'static str, sk: &str, cs: &str, en: &str| (slovo, t(j, sk, cs, en));
    let mut x = match o.druh.as_str() {
        "klon_najdeny" => Obsah {
            nadpis: t(
                j,
                "Kópia systému na nový disk",
                "Kopie systému na nový disk",
                "Copy the system to a new drive",
            ),
            odseky: vec![
                // H327: z Nastavení (človek o kópiu požiadal) alebo sama pri zasunutí úplne prázdneho disku
                if o.pole("zdroj") == Some("nastavenia") {
                    t(j, "Disk na USB: ", "Disk na USB: ", "USB drive: ")
                } else {
                    t(
                        j,
                        "Našiel som nový prázdny disk na USB: ",
                        "Našel jsem nový prázdný disk na USB: ",
                        "New empty USB drive found: ",
                    )
                } + &format!("{model}, {velkost}."),
                // H327: na disku sú údaje – povedať to hneď, nie až pred zápisom
                if o.cislo("udaje") == Some(1) {
                    t(
                        j,
                        "Pozor: na disku sú údaje. Kópia systému ich všetky zmaže.",
                        "Pozor: na disku jsou data. Kopie systému je všechna smaže.",
                        "Note: the drive holds data. Copying the system will erase all of it.",
                    )
                } else {
                    String::new()
                },
                if kluc {
                    t(
                        j,
                        "Krabička naň môže skopírovať celý systém z tohto USB kľúča – aj nastavenia a údaje.",
                        "Krabička na něj může zkopírovat celý systém z tohoto USB klíče – i nastavení a data.",
                        "The box can copy the whole system from this USB stick to it – settings and data too.",
                    )
                } else {
                    t(
                        j,
                        "Krabička naň môže skopírovať celý systém z tejto karty – aj nastavenia a údaje.",
                        "Krabička na něj může zkopírovat celý systém z této karty – i nastavení a data.",
                        "The box can copy the whole system from this card to it – settings and data too.",
                    )
                },
                t(
                    j,
                    "Najprv disk overí: skutočnú kapacitu, rýchlosť a zápis. Overenie obsah disku nemení.",
                    "Nejdřív disk ověří: skutečnou kapacitu, rychlost a zápis. Ověření obsah disku nemění.",
                    "First the drive is checked: real capacity, speed and writing. The check does not change it.",
                ),
            ],
            tlacidla: vec![
                tlacidlo("overit", "Overiť disk", "Ověřit disk", "Check drive"),
                tlacidlo("nie", "Nie, ďakujem", "Ne, děkuji", "No, thanks"),
            ],
            zamerane: 0,
            priebeh: None,
        },
        "klon_overuje" => Obsah {
            nadpis: t(j, "Overujem disk…", "Ověřuji disk…", "Checking the drive…"),
            odseky: vec![
                format!("{model}, {velkost}."),
                t(
                    j,
                    "Skúšam skutočnú kapacitu, rýchlosť a zápis. Obsah disku ostane.",
                    "Zkouším skutečnou kapacitu, rychlost a zápis. Obsah disku zůstane.",
                    "Testing real capacity, speed and writing. The drive's contents stay.",
                ),
            ],
            tlacidla: vec![tlacidlo("zrusit", "Zrušiť", "Zrušit", "Cancel")],
            zamerane: 0,
            priebeh: Some(o.cislo("priebeh").unwrap_or(0).min(1000) as u16),
        },
        "klon_vysledok" => vysledok(o, j, &model),
        "klon_potvrd" => Obsah {
            nadpis: t(j, "Naozaj zmazať disk?", "Opravdu smazat disk?", "Really erase the drive?"),
            odseky: vec![
                t(j, "Disk: ", "Disk: ", "Drive: ") + &format!("{model}, {velkost}."),
                t(
                    j,
                    "Všetko, čo je teraz na ňom, sa zmaže a nahradí kópiou systému tejto krabičky.",
                    "Vše, co je teď na něm, se smaže a nahradí kopií systému této krabičky.",
                    "Everything on it will be erased and replaced with a copy of this box's system.",
                ),
                t(
                    j,
                    "Ak je to správny disk, vyberte „Zmazať a kopírovať“.",
                    "Pokud je to správný disk, vyberte „Smazat a kopírovat“.",
                    "If this is the right drive, choose “Erase and copy”.",
                ),
            ],
            tlacidla: vec![
                tlacidlo("zrusit", "Zrušiť", "Zrušit", "Cancel"),
                tlacidlo("potvrdzujem", "Zmazať a kopírovať", "Smazat a kopírovat", "Erase and copy"),
            ],
            // nebezpečná voľba nie je predvolená
            zamerane: 0,
            priebeh: None,
        },
        "klon_kopiruje" => kopiruje(o, j),
        "klon_hotovo" => hotovo(o, j, kluc),
        "klon_chyba" => chyba(o, j),
        "klon_ziadny" => ziadny(o, j),
        // H353: poistka horúčavy (režim používateľa) – film pozastavený, krabička musí vychladnúť
        crate::strazca::DRUH_OZNAMU_HORUCAVY => Obsah {
            nadpis: t(j, "Krabička je príliš horúca", "Krabička je příliš horká", "The box is too hot"),
            odseky: vec![
                t(
                    j,
                    "Film je pozastavený. Nechajte krabičku chvíľu vychladnúť a potom film pustite znova.",
                    "Film je pozastavený. Nechte krabičku chvíli vychladnout a pak film pusťte znovu.",
                    "The film is paused. Let the box cool down for a while, then play the film again.",
                ),
                t(
                    j,
                    "Pomôže, keď krabička nestojí na teplom mieste a má okolo seba voľný vzduch.",
                    "Pomůže, když krabička nestojí na teplém místě a má kolem sebe volný vzduch.",
                    "It helps if the box is not in a warm place and has free air around it.",
                ),
            ],
            tlacidla: vec![("ok", "OK".to_string())],
            zamerane: 0,
            priebeh: None,
        },
        // H355: krabička u používateľa 60 s po štarte (alebo po strate siete) bez spojenia – zmizne sám, keď sa sieť objaví
        crate::siet_bez_spojenia::DRUH_OZNAMU => Obsah {
            nadpis: t(
                j,
                "Krabička nemá pripojenie k sieti",
                "Krabička nemá připojení k síti",
                "The box is not connected to the network",
            ),
            odseky: vec![t(
                j,
                "Skontrolujte, či je zapojený sieťový kábel a zapnutý router.",
                "Zkontrolujte, zda je zapojený síťový kabel a zapnutý router.",
                "Check that the network cable is plugged in and the router is switched on.",
            )],
            tlacidla: vec![("ok", "OK".to_string())],
            zamerane: 0,
            priebeh: None,
        },
        // H357: tvrdá brzda (režim používateľa) – film zastavený, krabička chladne; nový film až po chladení
        crate::strazca::DRUH_OZNAMU_CHLADENIA => {
            let m = o.cislo("minut").unwrap_or(10).max(1);
            Obsah {
                nadpis: t(j, "Krabička je príliš horúca", "Krabička je příliš horká", "The box is too hot"),
                odseky: vec![
                    t(
                        j,
                        &format!(
                            "Film je zastavený, aby sa krabička neprehriala. Nový film pôjde pustiť približne o {m} min."
                        ),
                        &format!(
                            "Film je zastavený, aby se krabička nepřehřála. Nový film půjde pustit přibližně za {m} min."
                        ),
                        &format!(
                            "The film was stopped so the box does not overheat. You can play a film again in about {m} min."
                        ),
                    ),
                    t(
                        j,
                        "Pomôže, keď krabička nestojí na teplom mieste a má okolo seba voľný vzduch.",
                        "Pomůže, když krabička nestojí na teplém místě a má kolem sebe volný vzduch.",
                        "It helps if the box is not in a warm place and has free air around it.",
                    ),
                ],
                tlacidla: vec![("ok", "OK".to_string())],
                zamerane: 0,
                priebeh: None,
            }
        }
        // H364: hlásenia chýb – raz pri úplne prvom štarte (obraz u používateľa, Zapisovač otázku zapol); predvolene
        // zamerané „Nie, ďakujem“, Späť nič neuloží. Nikde „anonymné“ – autor vie, čia krabička je.
        // H382: tlačidlo napájania (aj Nastavenia → Vypnúť krabičku) – jedna ponuka, tlačidlá pod sebou, kurzor na
        // Vypnúť (pohotovosť – vratná, preto bez ďalšej otázky); jedna krátka veta, ako krabičku znova zapnúť
        crate::vypnutie::DRUH_PONUKY => Obsah {
            nadpis: t(j, "Vypnúť krabičku?", "Vypnout krabičku?", "Turn off the box?"),
            odseky: vec![t(
                j,
                "Znova ju zapnete ktorýmkoľvek tlačidlom ovládača alebo zapnutím televízora.",
                "Znovu ji zapnete kterýmkoli tlačítkem ovladače nebo zapnutím televizoru.",
                "Any button on the remote, or turning on the TV, turns it on again.",
            )],
            tlacidla: vec![
                tlacidlo(crate::vypnutie::VOLBA_VYPNUT, "Vypnúť", "Vypnout", "Turn off"),
                tlacidlo(crate::vypnutie::VOLBA_RESTART, "Reštartovať", "Restartovat", "Restart"),
                tlacidlo(crate::vypnutie::VOLBA_OBRAZ, "Vypnúť obraz", "Vypnout obraz", "Screen off"),
                tlacidlo(crate::otazka::SPAT, "Späť", "Zpět", "Back"),
            ],
            // H453: z dlaždice Domova kurzor na Späť (ochrana pred omylom), inak na Vypnúť (H382)
            zamerane: if o.pole(crate::vypnutie::POLE_PREDVOLENE) == Some(crate::otazka::SPAT) {
                3
            } else {
                0
            },
            priebeh: None,
        },
        crate::vypnutie::DRUH_RESTARTUJE => Obsah {
            nadpis: t(j, "Reštartujem…", "Restartuji…", "Restarting…"),
            odseky: vec![t(
                j,
                "Krabička sa o chvíľu znova zapne. Napájací kábel nevyťahujte.",
                "Krabička se za chvíli znovu zapne. Napájecí kabel nevytahujte.",
                "The box will start again in a moment. Do not unplug the power cable.",
            )],
            tlacidla: Vec::new(),
            zamerane: 0,
            priebeh: None,
        },
        crate::vypnutie::DRUH_CAKA => Obsah {
            nadpis: t(j, "Dokončujem aktualizáciu…", "Dokončuji aktualizaci…", "Finishing the update…"),
            odseky: vec![t(
                j,
                "Krabička sa potom reštartuje sama. Napájací kábel teraz nevyťahujte.",
                "Krabička se potom restartuje sama. Napájecí kabel teď nevytahujte.",
                "The box will then restart by itself. Do not unplug the power cable now.",
            )],
            tlacidla: Vec::new(),
            zamerane: 0,
            priebeh: None,
        },
        crate::vypnutie::DRUH_ZLYHALO => Obsah {
            nadpis: t(j, "Reštart sa nepodaril", "Restart se nepodařil", "The box could not restart"),
            odseky: vec![t(
                j,
                "Údaje sú uložené. Vytiahnite napájací kábel krabičky zo zásuvky a znova ho zapojte – krabička sa \
                 zapne.",
                "Data jsou uložena. Vytáhněte napájecí kabel krabičky ze zásuvky a znovu ho zapojte – krabička se \
                 zapne.",
                "Your data is saved. Unplug the box's power cable and plug it back in – the box will start.",
            )],
            tlacidla: vec![("ok", "OK".to_string())],
            zamerane: 0,
            priebeh: None,
        },
        crate::hlasenia_von::DRUH_OTAZKY => Obsah {
            nadpis: t(
                j,
                "Posielať hlásenia o poruchách?",
                "Posílat hlášení o poruchách?",
                "Send fault reports?",
            ),
            odseky: vec![
                t(
                    j,
                    "Krabička môže autorovi ORCHIDEE posielať technické údaje o poruchách: teploty, pády, verziu \
                     systému a technické údaje o prehrávaní. Nikdy názvy filmov ani staníc.",
                    "Krabička může autorovi systému ORCHIDEA posílat technické údaje o poruchách: teploty, pády, \
                     verzi systému a technické údaje o přehrávání. Nikdy názvy filmů ani stanic.",
                    "The box can send the author of ORCHIDEA technical data about faults: temperatures, crashes, \
                     system version and technical playback data. Never film or channel names.",
                ),
                t(
                    j,
                    "Dá sa to kedykoľvek vypnúť v Nastaveniach → Hlásenia chýb.",
                    "Dá se to kdykoli vypnout v Nastavení → Hlášení chyb.",
                    "You can switch it off at any time in Settings → Error reports.",
                ),
            ],
            tlacidla: vec![
                tlacidlo(crate::hlasenia_von::VOLBA_NIE, "Nie, ďakujem", "Ne, děkuji", "No, thanks"),
                tlacidlo(crate::hlasenia_von::VOLBA_ANO, "Áno, posielať", "Ano, posílat", "Yes, send"),
            ],
            // súhlas nie je predvolená voľba
            zamerane: 0,
            priebeh: None,
        },
        // H322: kontrola karty pri štarte našla skutočné chyby súborového systému dátovej časti – oprava len po
        // potvrdení človekom (`kontrola_karty::OtazkaOpravy`); systémový oddiel sa nepýta nikdy
        "oprava_karty" => {
            let oddiel = o.cislo("oddiel").unwrap_or(2);
            let zasahov = o.cislo("zasahov").unwrap_or(1).max(1);
            // H418 (audit Fable): nosič podľa poľa `nosic` (karta, USB kľúč) – inak neutrálne „úložisko“
            let n = TextyNosica::podla(o.pole("nosic"));
            Obsah {
                nadpis: t(j, n.nadpis[0], n.nadpis[1], n.nadpis[2]),
                odseky: vec![
                    t(
                        j,
                        &format!(
                            "Kontrola pri štarte našla chyby v zozname súborov dátovej časti {} (",
                            n.genitiv[0]
                        ),
                        &format!(
                            "Kontrola při startu našla chyby v seznamu souborů datové části {} (",
                            n.genitiv[1]
                        ),
                        &format!(
                            "The start-up check found errors in the file list of {} data part (",
                            n.genitiv[2]
                        ),
                    ) + &t(
                        j,
                        &format!("{oddiel}. oddiel, počet opráv: {zasahov})."),
                        &format!("{oddiel}. oddíl, počet oprav: {zasahov})."),
                        &format!("partition {oddiel}, repairs: {zasahov})."),
                    ),
                    t(
                        j,
                        &format!(
                            "Krabička ich vie opatrne opraviť. Obsah súborov nemení a systémovú časť {} neopravuje.",
                            n.genitiv[0]
                        ),
                        &format!(
                            "Krabička je umí opatrně opravit. Obsah souborů nemění a systémovou část {} neopravuje.",
                            n.genitiv[1]
                        ),
                        "The box can repair them carefully. File contents stay and the system part is not touched.",
                    ),
                    t(j, n.rada[0], n.rada[1], n.rada[2]),
                ],
                tlacidla: vec![
                    tlacidlo("nie", "Neopravovať", "Neopravovat", "Don't repair"),
                    tlacidlo("opravit", "Opraviť", "Opravit", "Repair"),
                ],
                // zápis na kartu nie je predvolená voľba
                zamerane: 0,
                priebeh: None,
            }
        }
        _ => return None,
    };
    x.odseky.retain(|o| !o.is_empty());
    Some(x)
}

/// **H418:** texty otázky opravy podľa nosiča (sk, cs, en) – karta, USB kľúč, alebo neutrálne úložisko.
struct TextyNosica {
    nadpis: [&'static str; 3],
    /// „dátovej časti karty“ – druhý pád (v angličtine privlastňovací tvar)
    genitiv: [&'static str; 3],
    /// posledný odsek: chyby na zdravom nosiči nevznikajú samy
    rada: [&'static str; 3],
}

impl TextyNosica {
    fn podla(nosic: Option<&str>) -> TextyNosica {
        match nosic {
            Some("karta") => TextyNosica {
                nadpis: ["Opraviť chyby na karte?", "Opravit chyby na kartě?", "Repair errors on the card?"],
                genitiv: ["karty", "karty", "the card's"],
                rada: [
                    "Bez opravy bude krabička fungovať ďalej. Chyby na zdravej karte nevznikajú samy – zvážte novú \
                     kartu.",
                    "Bez opravy bude krabička fungovat dál. Chyby na zdravé kartě nevznikají samy – zvažte novou \
                     kartu.",
                    "Without the repair the box keeps working. A healthy card does not get such errors by itself – \
                     consider a new card.",
                ],
            },
            Some("kluc") => TextyNosica {
                nadpis: [
                    "Opraviť chyby na USB kľúči?",
                    "Opravit chyby na USB klíči?",
                    "Repair errors on the USB stick?",
                ],
                genitiv: ["USB kľúča", "USB klíče", "the USB stick's"],
                rada: [
                    "Bez opravy bude krabička fungovať ďalej. Chyby na zdravom USB kľúči nevznikajú samy – zvážte \
                     nový kľúč.",
                    "Bez opravy bude krabička fungovat dál. Chyby na zdravém USB klíči nevznikají samy – zvažte \
                     nový klíč.",
                    "Without the repair the box keeps working. A healthy USB stick does not get such errors by \
                     itself – consider a new stick.",
                ],
            },
            _ => TextyNosica {
                nadpis: [
                    "Opraviť chyby na úložisku?",
                    "Opravit chyby na úložišti?",
                    "Repair errors on the storage?",
                ],
                genitiv: ["úložiska", "úložiště", "the storage's"],
                rada: [
                    "Bez opravy bude krabička fungovať ďalej. Chyby na zdravom úložisku nevznikajú samy – zvážte \
                     jeho výmenu.",
                    "Bez opravy bude krabička fungovat dál. Chyby na zdravém úložišti nevznikají samy – zvažte \
                     jeho výměnu.",
                    "Without the repair the box keeps working. Healthy storage does not get such errors by itself – \
                     consider replacing it.",
                ],
            },
        }
    }
}

fn vysledok(o: &PrijataOtazka, j: Jazyk, model: &str) -> Obsah {
    let hlasena = o.cislo("bajtov").unwrap_or(0);
    let skutocne = o.cislo("skutocne").unwrap_or(hlasena);
    let potrebne = gb(j, o.cislo("potrebne").unwrap_or(0));
    let rychlost = format!(
        "{} {} MB/s, {} {} MB/s.",
        t(j, "Zápis", "Zápis", "Write"),
        desatiny(j, o.cislo("zapis").unwrap_or(0)),
        t(j, "čítanie", "čtení", "read"),
        desatiny(j, o.cislo("citanie").unwrap_or(0))
    );
    let dovod = o.pole("dovod").unwrap_or("-");
    if dovod == "-" {
        let min = o.cislo("odhad_s").unwrap_or(0).div_ceil(60).max(1);
        return Obsah {
            nadpis: t(j, "Disk je v poriadku", "Disk je v pořádku", "The drive is fine"),
            odseky: vec![
                format!("{model}: ")
                    + &t(j, "skutočná kapacita ", "skutečná kapacita ", "real capacity ")
                    + &gb(j, skutocne)
                    + ".",
                rychlost,
                t(j, "Kópia: ", "Kopie: ", "Copy: ")
                    + &potrebne
                    + &t(j, " údajov, potrvá asi ", " dat, potrvá asi ", " of data, takes about ")
                    + &format!("{min} min."),
                t(
                    j,
                    "Pozor: všetko, čo je teraz na disku, sa zmaže.",
                    "Pozor: vše, co je teď na disku, se smaže.",
                    "Note: everything now on the drive will be erased.",
                ),
            ],
            tlacidla: vec![
                ("pokracovat", t(j, "Pokračovať", "Pokračovat", "Continue")),
                ("zrusit", t(j, "Zrušiť", "Zrušit", "Cancel")),
            ],
            zamerane: 0,
            priebeh: None,
        };
    }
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

fn kopiruje(o: &PrijataOtazka, j: Jazyk) -> Obsah {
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

fn hotovo(o: &PrijataOtazka, j: Jazyk, kluc: bool) -> Obsah {
    let vynechane = o.cislo("vynechane").unwrap_or(0);
    let co =
        if kluc { t(j, "USB kľúč", "USB klíč", "USB stick") } else { t(j, "kartu", "kartu", "card") };
    Obsah {
        nadpis: t(j, "Hotovo – vymeňte ", "Hotovo – vyměňte ", "Done – replace the ") + &co,
        odseky: vec![
            t(
                j,
                "Kópia je hotová a overená kontrolným súčtom (",
                "Kopie je hotová a ověřená kontrolním součtem (",
                "The copy is done and verified by checksum (",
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
            t(
                j,
                "1. Vypnite krabičku (vytiahnite napájanie).",
                "1. Vypněte krabičku (vytáhněte napájení).",
                "1. Switch the box off (unplug the power).",
            ),
            t(j, "2. Vytiahnite starý ", "2. Vytáhněte starý ", "2. Remove the old ")
                + &if kluc {
                    t(j, "USB kľúč", "USB klíč", "USB stick")
                } else {
                    t(j, "nosič (kartu)", "nosič (kartu)", "card")
                }
                + &t(
                    j,
                    " a dajte na jeho miesto novú kópiu.",
                    " a dejte na jeho místo novou kopii.",
                    " and put the new copy in its place.",
                ),
            t(
                j,
                "3. Zapnite krabičku. Starý si odložte ako zálohu.",
                "3. Zapněte krabičku. Starý si uschovejte jako zálohu.",
                "3. Switch the box on. Keep the old one as a backup.",
            ),
        ],
        tlacidla: vec![("ok", "OK".to_string())],
        zamerane: 0,
        priebeh: None,
    }
}

fn chyba(o: &PrijataOtazka, j: Jazyk) -> Obsah {
    let dovod = o.pole("dovod").unwrap_or("");
    let sprava = o.pole("sprava").unwrap_or("");
    let preco = match dovod {
        "odpojeny" => t(j, "Disk bol odpojený.", "Disk byl odpojen.", "The drive was unplugged."),
        "zastaveny" => {
            t(j, "Kopírovanie bolo zastavené.", "Kopírování bylo zastaveno.", "Copying was stopped.")
        }
        "overenie" => {
            t(j, "Overenie disku zlyhalo: ", "Ověření disku selhalo: ", "The drive check failed: ") + sprava
        }
        _ => sprava.to_string(),
    };
    let zaver = if dovod == "overenie" {
        t(j, "Disk sa nezmenil.", "Disk se nezměnil.", "The drive was not changed.")
    } else {
        t(
            j,
            "Nový disk je označený ako neplatný – nepoužívajte ho. Skúsiť znova: vytiahnite ho a znova pripojte.",
            "Nový disk je označen jako neplatný – nepoužívejte ho. Zkusit znovu: vytáhněte ho a znovu připojte.",
            "The new drive is marked invalid – do not use it. To try again, unplug it and plug it in again.",
        )
    };
    Obsah {
        nadpis: t(j, "Kópia sa nepodarila", "Kopie se nepodařila", "The copy failed"),
        odseky: vec![preco, zaver],
        tlacidla: vec![("ok", "OK".to_string())],
        zamerane: 0,
        priebeh: None,
    }
}

/// H327: žiadosť z Nastavení, ale kópia sa nedá ponúknuť (žiadny vhodný disk, viac diskov, neznámy spúšťací disk).
fn ziadny(o: &PrijataOtazka, j: Jazyk) -> Obsah {
    let preco = match o.pole("dovod").unwrap_or("") {
        "viac" => t(
            j,
            "Na USB je pripojených viac diskov, na ktoré by sa dalo kopírovať. Nechajte pripojený len ten, ktorý sa má prepísať, a skúste to znova.",
            "Na USB je připojeno více disků, na které by šlo kopírovat. Nechte připojený jen ten, který se má přepsat, a zkuste to znovu.",
            "More than one suitable USB drive is connected. Leave only the one to be overwritten and try again.",
        ),
        "spustaci" => t(
            j,
            "Nedá sa zistiť, z ktorého disku krabička beží, preto sa nič nekopíruje.",
            "Nedá se zjistit, ze kterého disku krabička běží, proto se nic nekopíruje.",
            "The box cannot tell which drive it runs from, so nothing is copied.",
        ),
        _ => t(
            j,
            "Nenašiel som vhodný disk. Pripojte na USB disk aspoň 8 GB (nie ten, z ktorého krabička beží) a skúste to znova.",
            "Nenašel jsem vhodný disk. Připojte na USB disk alespoň 8 GB (ne ten, ze kterého krabička běží) a zkuste to znovu.",
            "No suitable drive found. Connect a USB drive of at least 8 GB (not the one the box runs from) and try again.",
        ),
    };
    Obsah {
        nadpis: t(j, "Kópia systému", "Kopie systému", "System copy"),
        odseky: vec![preco, t(j, "Nič sa nezmenilo.", "Nic se nezměnilo.", "Nothing was changed.")],
        tlacidla: vec![("ok", "OK".to_string())],
        zamerane: 0,
        priebeh: None,
    }
}

/// Panel z obsahu.
fn panel(st: StupnicaTv, x: &Obsah) -> Otazka {
    let mut o = Otazka::nova(
        st,
        x.nadpis.clone(),
        x.odseky.clone(),
        x.tlacidla.iter().map(|(_, t)| t.clone()).collect(),
        x.zamerane,
    );
    o.priebeh = x.priebeh;
    o
}

/// **Relácia otázky** nad Domovom. Vráti `true`, ak správca systému zavrel vstup. **H364:** `pri_odpovedi` (otázka,
/// slovo) sa zavolá **pred** riadkom `ODPOVED` pre správcu – Domov tak uloží voľbu (hlásenia chýb) skôr, než ju
/// správca systému prečíta z karty.
pub(super) fn relacia_otazky(
    o: &mut Obrazovka,
    st: StupnicaTv,
    vstup: &mpsc::Receiver<Vstup>,
    v: &Vzhlad,
    prva: PrijataOtazka,
    ine: &mut Vec<Vstup>,
    pri_odpovedi: &mut dyn FnMut(&PrijataOtazka, &str),
) -> bool {
    let Some(x) = obsah(&prva, v.jazyk) else {
        println!("TV otázka {} (id {}): neznámy druh – odpoveď späť", prva.druh, prva.id);
        println!("{}", crate::otazka::riadok_odpovede(prva.id, crate::otazka::SPAT));
        return false;
    };
    o.meno = "Otázka";
    let mut aktualna = prva;
    let mut obsah_teraz = x;
    let mut p = panel(st, &obsah_teraz);
    o.prenes(&p.kresli(v, o.mierka));
    println!("TV otázka {} (id {}): otvorená", aktualna.druh, aktualna.id);
    let meno = o.meno;
    let mut posledna_sprava = Instant::now();
    // H443: kedy sa otvoril panel tejto otázky (ochrana klávesu) a či už bol ignorovaný kláves v denníku
    let mut otvorena = Instant::now();
    let mut ochrana_ohlasena = false;
    loop {
        let cakaj = (posledna_sprava + BEZ_SPRAVY).saturating_duration_since(Instant::now());
        if cakaj.is_zero() {
            println!("TV otázka (id {}): 15 min bez správy – zavretá", aktualna.id);
            return false;
        }
        let prijate = prijmi_do(vstup, cakaj.max(Duration::from_millis(20)));
        if matches!(prijate, Err(mpsc::RecvTimeoutError::Timeout)) {
            continue;
        }
        match o.krok_obrazu(&prijate) {
            KrokObrazu::Spracuj => {}
            KrokObrazu::Nic => continue,
            KrokObrazu::Prebud => {
                o.prenes(&p.kresli(v, o.mierka));
                o.zapni(matches!(prijate, Ok(Vstup::Tlacidlo(_) | Vstup::Klaves(..))));
                continue;
            }
            KrokObrazu::Setric => {
                match setric_nad_relaciou(o, st, v, vstup, "otázka", false) {
                    KoniecSetrica::Prebud { klaves } => {
                        o.meno = meno;
                        o.prenes(&p.kresli(v, o.mierka));
                        o.zapni(klaves);
                    }
                    KoniecSetrica::Zhasnuty => {}
                    KoniecSetrica::KoniecVstupu => return true,
                }
                continue;
            }
            KrokObrazu::Zhasni(s) => {
                zhasni_relaciu(o, s, "otázka");
                continue;
            }
        }
        match prijate {
            Err(_) | Ok(Vstup::Koniec) => return true,
            Ok(Vstup::Obraz(_) | Vstup::Setric) => {}
            Ok(Vstup::Otazka(r)) => match crate::otazka::z_riadku(&r) {
                Some(RiadokOtazky::Zavri(id)) if id == aktualna.id => {
                    println!("TV otázka {} (id {id}): zavretá", aktualna.druh);
                    return false;
                }
                Some(RiadokOtazky::Otazka(n)) => {
                    posledna_sprava = Instant::now();
                    let Some(x) = obsah(&n, v.jazyk) else { continue };
                    if n.id != aktualna.id {
                        println!("TV otázka {} (id {})", n.druh, n.id);
                        p = panel(st, &x);
                        otvorena = Instant::now();
                        ochrana_ohlasena = false;
                    } else if x != obsah_teraz {
                        // ten istý stav (priebeh, opakovanie): zameranie ostáva
                        p.nadpis = x.nadpis.clone();
                        p.text = x.odseky.clone();
                        p.priebeh = x.priebeh;
                        p.nastav_tlacidla(x.tlacidla.iter().map(|(_, t)| t.clone()).collect(), x.zamerane);
                    } else {
                        continue;
                    }
                    aktualna = n;
                    obsah_teraz = x;
                    if o.obraz() == StavObrazu::Zapnuty {
                        o.prenes(&p.kresli(v, o.mierka));
                    }
                }
                _ => {}
            },
            Ok(x @ (Vstup::Tlacidlo(_) | Vstup::Klaves(..))) => {
                let Some(&k) = kluce_vstupu(&x, false, None).first() else { continue };
                if klaves_v_ochrane(&aktualna.druh, otvorena.elapsed()) {
                    if !ochrana_ohlasena {
                        ochrana_ohlasena = true;
                        println!(
                            "TV otázka {} (id {}): kláves {} ms po otvorení nezobratý – ochrana pred omylom {} ms \
                             (H443)",
                            aktualna.druh,
                            aktualna.id,
                            otvorena.elapsed().as_millis(),
                            OCHRANA_KLAVESU.as_millis()
                        );
                    }
                    continue;
                }
                match p.kluc(k) {
                    Volba::Pohyb => o.prenes(&p.kresli(v, o.mierka)),
                    Volba::Tlacidlo(i) => {
                        if let Some((slovo, _)) = obsah_teraz.tlacidla.get(i) {
                            pri_odpovedi(&aktualna, slovo);
                            println!("{}", crate::otazka::riadok_odpovede(aktualna.id, slovo));
                        }
                    }
                    Volba::Spat => {
                        println!("{}", crate::otazka::riadok_odpovede(aktualna.id, crate::otazka::SPAT))
                    }
                    Volba::Nic => {}
                }
            }
            // H380 (čierna skrinka kľúča u používateľa 23. 12.: dve chyby párovania „v tej istej sekunde“ hneď po
            // štarte – otázka hlásení chýb pri prvom štarte, H364): riadky vlákna S3 do denníka hneď, nie až po
            // zavretí otázky (čas riadku v čiernej skrinke je čas prijatia procesom 1)
            Ok(Vstup::S3(crate::s3::SpravaS3::Zaznam(z))) => println!("TV {z}"),
            Ok(x) => ine.push(x),
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::otazka::Otazka as OtazkaKlica;

    fn prijata(o: OtazkaKlica) -> PrijataOtazka {
        match crate::otazka::z_riadku(&o.riadok()) {
            Some(RiadokOtazky::Otazka(p)) => p,
            x => panic!("{x:?}"),
        }
    }

    /// **H322:** otázka opravy karty má texty vo všetkých jazykoch, tlačidlá so slovami, ktoré pozná
    /// `kontrola_karty::OtazkaOpravy`, a predvolené je „Neopravovať“ (zápis na kartu nie je predvolená voľba).
    #[test]
    fn h322_otazka_opravy_karty() {
        for nosic in [None, Some("karta"), Some("kluc")] {
            let mut q = OtazkaKlica::nova(1_000_000_000, "oprava_karty").s("oddiel", 2).s("zasahov", 7);
            if let Some(n) = nosic {
                q = q.s("nosic", n);
            }
            for j in [Jazyk::Sk, Jazyk::Cs, Jazyk::En] {
                let x = obsah(&prijata(q.clone()), j).unwrap();
                assert!(
                    !x.nadpis.is_empty() && x.odseky.len() == 3 && x.odseky.iter().all(|o| !o.is_empty())
                );
                assert_eq!(x.tlacidla.iter().map(|(s, _)| *s).collect::<Vec<_>>(), ["nie", "opravit"]);
                assert_eq!(x.zamerane, 0);
                assert_eq!(x.priebeh, None);
                assert!(x.odseky[0].contains('2') && x.odseky[0].contains('7'), "{:?}", x.odseky);
            }
        }
        // H418: USB kľúč nie je „karta“; bez nosiča neutrálne
        let s_nosicom = |n: Option<&str>, j| {
            let mut q = OtazkaKlica::nova(1_000_000_000, "oprava_karty").s("oddiel", 2).s("zasahov", 1);
            if let Some(n) = n {
                q = q.s("nosic", n);
            }
            let x = obsah(&prijata(q), j).unwrap();
            format!("{} {}", x.nadpis, x.odseky.join(" "))
        };
        let kluc_cs = s_nosicom(Some("kluc"), Jazyk::Cs);
        assert!(kluc_cs.starts_with("Opravit chyby na USB klíči?") && !kluc_cs.contains("kart"), "{kluc_cs}");
        let kluc_sk = s_nosicom(Some("kluc"), Jazyk::Sk);
        assert!(kluc_sk.contains("USB kľúča") && !kluc_sk.contains("kart"), "{kluc_sk}");
        assert!(s_nosicom(Some("karta"), Jazyk::Cs).starts_with("Opravit chyby na kartě?"));
        let nic = s_nosicom(None, Jazyk::Cs);
        assert!(nic.starts_with("Opravit chyby na úložišti?") && !nic.contains("kart"), "{nic}");
        #[cfg(target_os = "linux")]
        assert_eq!(
            (crate::kontrola_karty::DRUH_OTAZKY, crate::kontrola_karty::VOLBA_OPRAVIT),
            ("oprava_karty", "opravit")
        );
    }

    /// **H382:** panely vypnutia – jedna ponuka Vypnúť (predvolené) · Reštartovať · Vypnúť obraz · Späť, texty vo všetkých
    /// jazykoch (čeština podľa krabičky vlastníka: Vypnout · Restartovat · Vypnout obraz · Zpět), celé bez „…“ pri každej
    /// veľkosti písma a televízora (tlačidlá pod sebou); Reštartujem… a Dokončujem aktualizáciu… bez tlačidiel, zlyhanie
    /// s OK. Ponuka nikoho neposiela vytiahnuť kábel zo zásuvky – Vypnúť je pohotovosť.
    #[test]
    fn h382_panely_vypnutia() {
        use crate::vypnutie as v;
        use orchidea_vzhlad::miery::{MeraniaObrazovky, VelkostPisma};
        let tlacidla = |x: &Obsah| x.tlacidla.iter().map(|(s, _)| *s).collect::<Vec<_>>();
        fn texty(x: &Obsah) -> Vec<&str> {
            x.tlacidla.iter().map(|(_, t)| t.as_str()).collect()
        }
        for j in [Jazyk::Sk, Jazyk::Cs, Jazyk::En] {
            let o = |druh| obsah(&prijata(OtazkaKlica::nova(v::ID_OTAZKY + 1, druh)), j).unwrap();
            let ponuka = o(v::DRUH_PONUKY);
            assert_eq!(tlacidla(&ponuka), v::PORADIE_PONUKY, "{j:?}");
            assert_eq!(ponuka.zamerane, 0, "predvolené Vypnúť");
            // H453: z dlaždice Domova predvolené Späť
            let spat = OtazkaKlica::nova(v::ID_OTAZKY + 2, v::DRUH_PONUKY).s(v::POLE_PREDVOLENE, "spat");
            let spat = obsah(&prijata(spat), j).unwrap();
            assert_eq!(spat.tlacidla[spat.zamerane].0, crate::otazka::SPAT, "H453: dlaždica – Späť {j:?}");
            assert_eq!(ponuka.odseky.len(), 1, "jedna krátka veta – netreba čítať");
            assert!(o(v::DRUH_CAKA).tlacidla.is_empty() && o(v::DRUH_RESTARTUJE).tlacidla.is_empty());
            assert_eq!(tlacidla(&o(v::DRUH_ZLYHALO)), ["ok"]);
            for druh in [v::DRUH_PONUKY, v::DRUH_RESTARTUJE, v::DRUH_CAKA, v::DRUH_ZLYHALO] {
                let x = o(druh);
                assert!(!x.nadpis.is_empty() && x.odseky.iter().all(|t| !t.is_empty()), "{druh} {j:?}");
                assert!(x.tlacidla.iter().all(|(_, t)| !t.is_empty()));
            }
            // Vypnúť je pohotovosť – ponuka nikoho neposiela k zásuvke
            assert!(!ponuka.odseky.iter().any(|t| t.contains("zásuvk") || t.contains("unplug")), "{j:?}");
            // celé texty na obrazovke – panel, ako ho Domov kreslí
            for vp in VelkostPisma::VSETKY {
                for (w, h) in [(52, 29), (95, 54), (164, 92)] {
                    let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(w, h, vp));
                    assert!(panel(st, &ponuka).tlacidla_sa_zmestia(), "{j:?} {} {w}×{h}", vp.text());
                    for druh in [v::DRUH_PONUKY, v::DRUH_RESTARTUJE, v::DRUH_CAKA, v::DRUH_ZLYHALO] {
                        assert!(panel(st, &o(druh)).text_sa_zmesti(), "{druh} {j:?} {} {w}×{h}", vp.text());
                    }
                    assert_eq!(panel(st, &ponuka).zamerane(), 0);
                }
            }
        }
        let o = |j, druh| obsah(&prijata(OtazkaKlica::nova(1, druh)), j).unwrap();
        assert_eq!(texty(&o(Jazyk::Sk, v::DRUH_PONUKY)), ["Vypnúť", "Reštartovať", "Vypnúť obraz", "Späť"]);
        assert_eq!(texty(&o(Jazyk::Cs, v::DRUH_PONUKY)), ["Vypnout", "Restartovat", "Vypnout obraz", "Zpět"]);
        assert_eq!(texty(&o(Jazyk::En, v::DRUH_PONUKY)), ["Turn off", "Restart", "Screen off", "Back"]);
        assert_eq!(o(Jazyk::Sk, v::DRUH_RESTARTUJE).nadpis, "Reštartujem…");
        assert_eq!(o(Jazyk::Cs, v::DRUH_RESTARTUJE).nadpis, "Restartuji…");
        assert_eq!(o(Jazyk::Sk, v::DRUH_CAKA).nadpis, "Dokončujem aktualizáciu…");
    }

    /// **H353:** oznam poistky horúčavy – texty vo všetkých jazykoch a jediné tlačidlo OK.
    #[test]
    fn h353_oznam_horucavy() {
        let q = OtazkaKlica::nova(2_000_000_001, crate::strazca::DRUH_OZNAMU_HORUCAVY);
        for j in [Jazyk::Sk, Jazyk::Cs, Jazyk::En] {
            let x = obsah(&prijata(q.clone()), j).unwrap();
            assert!(!x.nadpis.is_empty() && x.odseky.len() == 2 && x.odseky.iter().all(|o| !o.is_empty()));
            assert_eq!(x.tlacidla.iter().map(|(s, _)| *s).collect::<Vec<_>>(), ["ok"]);
        }
        let sk = obsah(&prijata(q), Jazyk::Sk).unwrap();
        assert_eq!(sk.nadpis, "Krabička je príliš horúca");
        assert!(sk.odseky[0].starts_with("Film je pozastavený") && sk.odseky[0].contains("vychladnúť"));
    }

    /// **H355:** oznam „krabička nemá pripojenie k sieti“ – texty vo všetkých jazykoch, jediné tlačidlo OK.
    #[test]
    fn h355_oznam_bez_siete() {
        let q = OtazkaKlica::nova(2_100_000_001, crate::siet_bez_spojenia::DRUH_OZNAMU);
        for j in [Jazyk::Sk, Jazyk::Cs, Jazyk::En] {
            let x = obsah(&prijata(q.clone()), j).unwrap();
            assert!(!x.nadpis.is_empty() && x.odseky.len() == 1 && !x.odseky[0].is_empty());
            assert_eq!(x.tlacidla.iter().map(|(s, _)| *s).collect::<Vec<_>>(), ["ok"]);
        }
        let sk = obsah(&prijata(q), Jazyk::Sk).unwrap();
        assert_eq!(
            format!("{}. {}", sk.nadpis, sk.odseky[0]),
            "Krabička nemá pripojenie k sieti. Skontrolujte, či je zapojený sieťový kábel a zapnutý router."
        );
    }

    /// **H357:** oznam chladenia po tvrdej brzde – minúty z poľa `minut`, texty vo všetkých jazykoch, tlačidlo OK.
    #[test]
    fn h357_oznam_chladenia() {
        let q = OtazkaKlica::nova(2_000_000_003, crate::strazca::DRUH_OZNAMU_CHLADENIA).s("minut", 7);
        for j in [Jazyk::Sk, Jazyk::Cs, Jazyk::En] {
            let x = obsah(&prijata(q.clone()), j).unwrap();
            assert!(x.odseky.len() == 2 && x.odseky[0].contains("7 min"), "{:?}", x.odseky);
            assert_eq!(x.tlacidla.iter().map(|(s, _)| *s).collect::<Vec<_>>(), ["ok"]);
        }
        let sk = obsah(&prijata(q), Jazyk::Sk).unwrap();
        assert!(sk.odseky[0].starts_with("Film je zastavený"));
    }

    /// **H364:** otázka na hlásenia chýb – texty vo všetkých jazykoch bez „anonymné“, tlačidlá „Nie, ďakujem“
    /// (predvolene zamerané) a „Áno, posielať“ so slovami, ktoré pozná `hlasenia_von::volba_suhlasu`.
    #[test]
    fn h364_otazka_hlaseni() {
        use crate::hlasenia_von as hv;
        let q = OtazkaKlica::nova(2_200_000_001, hv::DRUH_OTAZKY);
        for j in [Jazyk::Sk, Jazyk::Cs, Jazyk::En] {
            let x = obsah(&prijata(q.clone()), j).unwrap();
            assert!(!x.nadpis.is_empty() && x.odseky.len() == 2 && x.odseky.iter().all(|o| !o.is_empty()));
            assert_eq!(
                x.tlacidla.iter().map(|(s, _)| *s).collect::<Vec<_>>(),
                [hv::VOLBA_NIE, hv::VOLBA_ANO]
            );
            assert_eq!(x.tlacidla[x.zamerane].0, hv::VOLBA_NIE, "predvolene Nie");
            let vsetko = format!("{} {} {:?}", x.nadpis, x.odseky.join(" "), x.tlacidla).to_lowercase();
            assert!(!vsetko.contains("anonym"), "{j:?}: {vsetko}");
            assert_eq!(hv::volba_suhlasu(hv::DRUH_OTAZKY, x.tlacidla[0].0), Some(false));
            assert_eq!(hv::volba_suhlasu(hv::DRUH_OTAZKY, x.tlacidla[1].0), Some(true));
        }
        let sk = obsah(&prijata(q), Jazyk::Sk).unwrap();
        assert_eq!(sk.nadpis, "Posielať hlásenia o poruchách?");
        assert_eq!(
            sk.odseky,
            [
                "Krabička môže autorovi ORCHIDEE posielať technické údaje o poruchách: teploty, pády, verziu systému \
                 a technické údaje o prehrávaní. Nikdy názvy filmov ani staníc.",
                "Dá sa to kedykoľvek vypnúť v Nastaveniach → Hlásenia chýb."
            ]
        );
        assert_eq!(
            sk.tlacidla.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>(),
            ["Nie, ďakujem", "Áno, posielať"]
        );
        assert_eq!(hv::volba_suhlasu(hv::DRUH_OTAZKY, crate::otazka::SPAT), None, "Späť nič neuloží");
        assert_eq!(hv::volba_suhlasu("oprava_karty", hv::VOLBA_ANO), None, "iný druh nie");
    }

    /// Každý druh klonu má texty vo všetkých jazykoch, tlačidlá so slovami, ktoré KLÍČ pozná, a bez prázdnych odsekov.
    #[test]
    fn h443_ochrana_klavesu_len_pre_otazku_hlaseni() {
        let hv = crate::hlasenia_von::DRUH_OTAZKY;
        assert!(klaves_v_ochrane(hv, Duration::ZERO), "kláves hneď po otvorení – nezobratý");
        assert!(klaves_v_ochrane(hv, Duration::from_millis(799)));
        assert!(!klaves_v_ochrane(hv, OCHRANA_KLAVESU), "po ochrane sa odpovedá normálne");
        assert!(!klaves_v_ochrane(hv, Duration::from_secs(5)));
        // panely, ktoré otvára človek alebo ktoré nič natrvalo neukladajú – bez zmeny
        for druh in [crate::kontrola_karty::DRUH_OTAZKY, crate::strazca::DRUH_OZNAMU_HORUCAVY] {
            assert!(!klaves_v_ochrane(druh, Duration::ZERO), "{druh}");
        }
    }

    #[test]
    fn texty_klonu_vo_vsetkych_jazykoch() {
        let otazky = [
            OtazkaKlica::nova(1, "klon_najdeny")
                .s("model", "SanDisk Ultra")
                .s("bajtov", 32_000_000_000u64)
                .s("nosic", "kluc"),
            OtazkaKlica::nova(2, "klon_overuje").s("model", "x").s("bajtov", 1).s("priebeh", 420),
            OtazkaKlica::nova(3, "klon_vysledok")
                .s("bajtov", 32_000_000_000u64)
                .s("zapis", 153)
                .s("citanie", 401)
                .s("potrebne", 2_500_000_000u64)
                .s("odhad_s", 400)
                .s("dovod", "-"),
            OtazkaKlica::nova(4, "klon_vysledok")
                .s("bajtov", 64_000_000_000u64)
                .s("skutocne", 7_900_000_000u64)
                .s("dovod", "falosna"),
            OtazkaKlica::nova(5, "klon_potvrd").s("model", "Kingston").s("bajtov", 16_000_000_000u64),
            OtazkaKlica::nova(6, "klon_kopiruje")
                .s("faza", "druhy")
                .s("priebeh", 515)
                .s("zostava_s", 125)
                .s("teplota", "63")
                .s("pauza", "teplo"),
            OtazkaKlica::nova(7, "klon_hotovo")
                .s("suborov", 1234)
                .s("bajtov", 2_500_000_000u64)
                .s("vynechane", 0)
                .s("nosic", "karta"),
            OtazkaKlica::nova(8, "klon_chyba").s("dovod", "odpojeny"),
            // H327: žiadosť z Nastavení
            OtazkaKlica::nova(11, "klon_ziadny").s("dovod", "ziadny"),
            OtazkaKlica::nova(12, "klon_ziadny").s("dovod", "viac"),
            OtazkaKlica::nova(13, "klon_ziadny").s("dovod", "spustaci"),
            OtazkaKlica::nova(14, "klon_najdeny")
                .s("model", "Kingston")
                .s("bajtov", 64_000_000_000u64)
                .s("nosic", "karta")
                .s("zdroj", "nastavenia")
                .s("udaje", 1),
        ];
        let slova = ["overit", "nie", "zrusit", "pokracovat", "zavri", "potvrdzujem", "zastavit", "ok"];
        for j in [Jazyk::Sk, Jazyk::Cs, Jazyk::En] {
            for q in &otazky {
                let x = obsah(&prijata(q.clone()), j).unwrap();
                assert!(!x.nadpis.is_empty() && !x.odseky.is_empty() && !x.tlacidla.is_empty(), "{q:?}");
                assert!(x.odseky.iter().all(|o| !o.is_empty()));
                assert!(x.tlacidla.iter().all(|(s, _)| slova.contains(s)), "{:?}", x.tlacidla);
                assert!(x.zamerane < x.tlacidla.len());
            }
        }
        let sk = |q: &OtazkaKlica| obsah(&prijata(q.clone()), Jazyk::Sk).unwrap();
        assert!(sk(&otazky[0]).odseky[0].contains("32,0 GB"));
        assert!(sk(&otazky[0]).odseky[1].contains("USB kľúča"));
        assert_eq!(sk(&otazky[1]).priebeh, Some(420));
        assert!(sk(&otazky[2]).odseky[1].contains("15,3 MB/s"));
        assert!(sk(&otazky[2]).odseky[2].contains("7 min"));
        assert!(sk(&otazky[3]).odseky[1].contains("7,9 GB"));
        // 2. potvrdenie: predvolené „Zrušiť“
        let p = sk(&otazky[4]);
        assert_eq!(p.tlacidla[p.zamerane].0, "zrusit");
        let k = sk(&otazky[5]);
        assert!(k.nadpis.contains("ochladzuje"));
        assert!(k.odseky[0].contains("51 %") && k.odseky[0].contains("3 min"));
        assert_eq!(sk(&otazky[6]).nadpis, "Hotovo – vymeňte kartu");
        let h = obsah(&prijata(OtazkaKlica::nova(9, "klon_hotovo").s("nosic", "kluc")), Jazyk::Sk).unwrap();
        assert_eq!(h.nadpis, "Hotovo – vymeňte USB kľúč");
        assert!(obsah(&prijata(OtazkaKlica::nova(10, "neznamy")), Jazyk::Sk).is_none());
        // H327: sama sa ponúka len kópia na prázdny disk; z Nastavení otázka povie, že údaje sa zmažú
        assert!(sk(&otazky[0]).odseky[0].contains("prázdny"));
        let z = sk(&otazky[11]);
        assert!(z.odseky[0].starts_with("Disk na USB: Kingston"), "{:?}", z.odseky);
        assert!(z.odseky[1].contains("zmaže"), "{:?}", z.odseky);
        assert!(sk(&otazky[9]).odseky[0].contains("viac diskov"));
    }
}
