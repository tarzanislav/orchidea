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

mod kluc;

/// Bez riadku od správcu systému tak dlho sa panel zavrie sám (KLÍČ otázku opakuje každých 15 s).
const BEZ_SPRAVY: Duration = Duration::from_secs(15 * 60);

/// **H443:** otázka hlásení chýb pri prvom štarte sa ukáže sama 2 s po prvom obraze Domova – kláves, ktorý človek
/// stlačil tesne pred ňou (práve niečo robil na Domove), ju nesmie odpovedať omylom (áno/nie sa ukladá natrvalo).
/// Toľko po otvorení panelu sa klávesy neberú (len pre tento druh; panely, ktoré otvára človek, bez zmeny).
const OCHRANA_KLAVESU: Duration = Duration::from_millis(800);

/// **H497 (V1):** po odoslaní odpovede (tlačidlo je na paneli stlačené) sa ďalšie klávesy neberú, kým správca systému
/// nepošle ďalší stav alebo `OTAZKA_ZAVRI` – druhé OK nič nepotvrdí. Keby odpoveď nevybavil, po tomto čase panel
/// znova reaguje (pri ďalšom klávese, bez časovača).
const CAKANIE_NA_SPRAVCU: Duration = Duration::from_secs(3);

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

/// Obsah panelu pre otázku; neznámy druh `None` (panel sa neukáže, Domov odpovie `spat`).
pub(super) fn obsah(o: &PrijataOtazka, j: Jazyk) -> Option<Obsah> {
    let model = o
        .pole("model")
        .filter(|m| !m.is_empty())
        .map_or_else(|| t(j, "disk", "disk", "drive"), str::to_string);
    let kluc = o.pole("nosic") == Some("kluc");
    let tlacidlo = |slovo: &'static str, sk: &str, cs: &str, en: &str| (slovo, t(j, sk, cs, en));
    let mut x = match o.druh.as_str() {
        // H477: Vyrobiť nový kľúč ORCHIDEA – výpis, kód, odpočet, kontrola, kopírovanie, hotovo (`otazka/kluc.rs`)
        "kluc_vypis" => kluc::vypis(o, j),
        "kluc_kod" => kluc::kod(o, j),
        "kluc_odpocet" => kluc::odpocet(o, j),
        "klon_overuje" => kluc::overuje(o, j),
        "klon_vysledok" => kluc::vysledok(o, j, &model),
        "klon_kopiruje" => kluc::kopiruje(o, j),
        "klon_hotovo" => kluc::hotovo(o, j, kluc),
        "klon_chyba" => kluc::chyba(o, j),
        "klon_ziadny" => kluc::ziadny(o, j),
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

/// **H477:** číslica 0–9 z ovládača (`Cislica`) alebo z USB klávesnice (`Znak`).
fn cislica(k: orchidea_tv::udalosti::Kluc) -> Option<u8> {
    use orchidea_tv::udalosti::Kluc;
    match k {
        Kluc::Cislica(c) if c < 10 => Some(c),
        Kluc::Znak(z) => z.to_digit(10).map(|c| c as u8),
        _ => None,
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
    // H497: kedy odišla odpoveď, na ktorú správca ešte nereagoval
    let mut odoslana: Option<Instant> = None;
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
                    odoslana = None;
                    if n.id != aktualna.id {
                        println!("TV otázka {} (id {})", n.druh, n.id);
                        crate::ovladanie::brana::nova_obrazovka(); // OK stlačené pre starú otázku novú neodpovie
                        p = panel(st, &x);
                        otvorena = Instant::now();
                        ochrana_ohlasena = false;
                    } else if x != obsah_teraz {
                        // ten istý stav (priebeh, opakovanie): zameranie ostáva
                        p.nadpis = x.nadpis.clone();
                        p.text = x.odseky.clone();
                        p.priebeh = x.priebeh;
                        p.nastav_tlacidla(x.tlacidla.iter().map(|(_, t)| t.clone()).collect(), x.zamerane);
                    } else if p.odoslane() {
                        p.zrus_odoslane();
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
                if odoslana.is_some_and(|t| t.elapsed() < CAKANIE_NA_SPRAVCU) {
                    continue;
                }
                odoslana = None;
                p.zrus_odoslane();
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
                // H477: číslice ovládača (aj klávesnice) pri otázke s kódom – odpoveď `cislica<N>` správcovi systému
                if aktualna.pole("cislice") == Some("1")
                    && let Some(c) = cislica(k)
                {
                    println!(
                        "{}",
                        crate::otazka::riadok_odpovede(
                            aktualna.id,
                            &format!("{}{c}", crate::klon::VOLBA_CISLICA)
                        )
                    );
                    continue;
                }
                match p.kluc(k) {
                    Volba::Pohyb => o.prenes(&p.kresli(v, o.mierka)),
                    // H497: odpoveď najprv odíde (správca ju vybavuje), potom sa ukáže stlačené tlačidlo
                    Volba::Tlacidlo(i) => {
                        if let Some((slovo, _)) = obsah_teraz.tlacidla.get(i) {
                            pri_odpovedi(&aktualna, slovo);
                            println!("{}", crate::otazka::riadok_odpovede(aktualna.id, slovo));
                            odoslana = Some(Instant::now());
                            p.odosli(Some(i));
                            o.prenes(&p.kresli(v, o.mierka));
                        }
                    }
                    Volba::Spat => {
                        println!("{}", crate::otazka::riadok_odpovede(aktualna.id, crate::otazka::SPAT));
                        odoslana = Some(Instant::now());
                        p.odosli(None);
                        o.prenes(&p.kresli(v, o.mierka));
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

    /// **H477:** každý druh „Vyrobiť nový kľúč ORCHIDEA“ má texty vo všetkých jazykoch, tlačidlá so slovami, ktoré
    /// KLÍČ pozná, predvolené Zrušiť a bez prázdnych odsekov; výpis ukáže obsah disku, kód a odpočet.
    #[test]
    fn h477_texty_noveho_kluca_vo_vsetkych_jazykoch() {
        let otazky = [
            OtazkaKlica::nova(1, "kluc_vypis")
                .s("model", "SanDisk Ultra")
                .s("bajtov", 32_000_000_000u64)
                .s("nosic", "kluc")
                .s("oddielov", 1)
                .s("prazdny", 0)
                .s("uplny", 1)
                .s("o1_druh", "FAT32")
                .s("o1_bajtov", 32_000_000_000u64)
                .s("o1_menovka", "FOTKY")
                .s("o1_suborov", 812)
                .s("o1_obsadene", 9_000_000_000u64)
                .s("o1_polozky", "DCIM/Leto 2026"),
            OtazkaKlica::nova(2, "kluc_kod")
                .s("model", "x")
                .s("bajtov", 16_000_000_000u64)
                .s("kod", "4816")
                .s("zadane", 2)
                .s("zlych", 1)
                .s("cislice", 1),
            OtazkaKlica::nova(3, "kluc_odpocet").s("model", "x").s("bajtov", 1).s("zostava", 7),
            OtazkaKlica::nova(4, "klon_overuje").s("model", "x").s("bajtov", 1).s("priebeh", 420),
            OtazkaKlica::nova(5, "klon_vysledok")
                .s("bajtov", 64_000_000_000u64)
                .s("skutocne", 7_900_000_000u64)
                .s("dovod", "falosna"),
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
            OtazkaKlica::nova(9, "klon_chyba").s("dovod", "zmena"),
            OtazkaKlica::nova(11, "klon_ziadny").s("dovod", "ziadny"),
            OtazkaKlica::nova(12, "klon_ziadny").s("dovod", "viac"),
            OtazkaKlica::nova(13, "klon_ziadny").s("dovod", "spustaci"),
            OtazkaKlica::nova(14, "klon_ziadny").s("dovod", "necitatelny"),
            OtazkaKlica::nova(15, "kluc_vypis").s("model", "x").s("bajtov", 8_000_000_000u64).s("prazdny", 1),
            OtazkaKlica::nova(16, "klon_hotovo").s("nosic", "kluc"),
        ];
        let slova = ["zrusit", "pokracovat", "zavri", "zastavit", "ok"];
        for j in [Jazyk::Sk, Jazyk::Cs, Jazyk::En] {
            for q in &otazky {
                let x = obsah(&prijata(q.clone()), j).unwrap();
                assert!(!x.nadpis.is_empty() && !x.odseky.is_empty() && !x.tlacidla.is_empty(), "{q:?}");
                assert!(x.odseky.iter().all(|o| !o.is_empty()));
                assert!(x.tlacidla.iter().all(|(s, _)| slova.contains(s)), "{:?}", x.tlacidla);
                assert!(x.zamerane < x.tlacidla.len());
                // H477: predvolené tlačidlo nikdy nič nezapíše
                assert_ne!(x.tlacidla[x.zamerane].0, "pokracovat", "{q:?}");
            }
        }
        let sk = |q: &OtazkaKlica| obsah(&prijata(q.clone()), Jazyk::Sk).unwrap();
        let v = sk(&otazky[0]);
        assert_eq!(v.nadpis, "Vyrobiť nový kľúč ORCHIDEA");
        assert!(v.odseky[0].contains("SanDisk Ultra, 32,0 GB"));
        assert!(
            v.odseky.iter().any(|o| o.contains("Oddiel 1: FAT32 „FOTKY“")
                && o.contains("812 súborov")
                && o.contains("DCIM, Leto 2026")),
            "{:?}",
            v.odseky
        );
        assert_eq!(v.tlacidla.iter().map(|x| x.0).collect::<Vec<_>>(), ["zrusit", "pokracovat"]);
        let k = sk(&otazky[1]);
        assert!(k.odseky[1].ends_with("4 8 1 6") && k.odseky[2].ends_with("● ● _ _"), "{:?}", k.odseky);
        assert!(k.odseky.iter().any(|o| o.contains("nesedel")));
        assert_eq!(k.tlacidla.len(), 1, "pri kóde len Zrušiť");
        assert_eq!(sk(&otazky[2]).nadpis, "Začínam o 7 s");
        assert_eq!(sk(&otazky[3]).priebeh, Some(420));
        assert!(sk(&otazky[4]).odseky[1].contains("7,9 GB"));
        let p = sk(&otazky[5]);
        assert!(p.nadpis.contains("ochladzuje"));
        assert!(p.odseky[0].contains("51 %") && p.odseky[0].contains("3 min"));
        assert_eq!(sk(&otazky[6]).nadpis, "Hotovo – vymeňte kartu");
        assert!(sk(&otazky[8]).odseky[1].contains("Nič sa nezapísalo"));
        assert!(sk(&otazky[10]).odseky[0].contains("viac diskov"));
        assert!(sk(&otazky[13]).odseky.iter().any(|o| o == "Disk je prázdny."));
        let h = sk(&otazky[14]);
        assert_eq!(h.nadpis, "Nový kľúč ORCHIDEA je hotový");
        assert!(
            h.odseky.iter().any(|o| o.contains("USB 2.0")) && h.odseky.iter().any(|o| o.contains("zálohu"))
        );
        assert!(obsah(&prijata(OtazkaKlica::nova(10, "neznamy")), Jazyk::Sk).is_none());
        assert_eq!(cislica(orchidea_tv::udalosti::Kluc::Cislica(7)), Some(7));
        assert_eq!(cislica(orchidea_tv::udalosti::Kluc::Znak('3')), Some(3));
        assert_eq!(cislica(orchidea_tv::udalosti::Kluc::Znak('a')), None);
        assert_eq!(cislica(orchidea_tv::udalosti::Kluc::Ok), None);
    }
}
