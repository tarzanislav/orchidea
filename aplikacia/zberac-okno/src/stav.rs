//! **Pravidlá stavu** (schválený návrh 30. 12. 2026): červená je len to, čo vlastník vie a má vyriešiť, vždy s presným
//! krokom. Čo sa rieši samo, je „Na vedomie“; technické chyby sú len v Denníku. Vypnutá krabička nie je chyba.

use crate::slova::{HODINA, Miestny, ako_dlho, cislo, o_kedy, trvanie};
use crate::udalosti::{Krabica, Pokus, StavPokusu, Vypnutie, co_hra, od_kedy};
use sklenik_merania::beh::Meranie;
use sklenik_merania::farby::{CIEL_C, STROP_C};
use sklenik_merania::prehlad::miestny;
use sklenik_merania::spojenia::TICHO;
use sklenik_merania::zoznam::Zariadenie;

/// Teplota staršia ako toto už nie je „teraz“ (v pokoji ju krabička posiela asi raz za 10 min).
const TEPLOTA_PLATI: i64 = TICHO.as_secs() as i64;
/// Prehrávanie sa hlási každých 30 s; bez správy dlhšie ako toto už nehrá.
const HRA_PLATI: i64 = 5 * 60;
/// Sťahovanie a inštalácia bez ďalšej správy dlhšie ako toto sa už nepovažuje za prebiehajúcu.
const AKTUALIZACIA_PLATI: i64 = 45 * 60;
const MERANIE_PLATI: i64 = 2 * HODINA;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stav {
    Ok,
    Pracuje,
    Pozor,
    Zasah,
    Vypnuta,
    Neozyva,
}

impl Stav {
    /// Meno stavu na stránke.
    pub fn kod(self) -> &'static str {
        match self {
            Stav::Ok => "ok",
            Stav::Pracuje => "pracuje",
            Stav::Pozor => "pozor",
            Stav::Zasah => "zasah",
            Stav::Vypnuta => "vypnuta",
            Stav::Neozyva => "neozyva",
        }
    }

    fn slovo(self) -> &'static str {
        match self {
            Stav::Ok => "V poriadku",
            Stav::Pracuje => "Pracuje",
            Stav::Pozor => "Pozor",
            Stav::Zasah => "Treba zásah",
            Stav::Vypnuta => "Vypnutá",
            Stav::Neozyva => "Neozýva sa",
        }
    }
}

/// Prečo krabička potrebuje zásah vlastníka.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Zasah {
    Prehrieva(f64),
    /// sama sa vypla pre teplotu
    VyplaSa,
    /// nová verzia sa na kartu nezmestí
    PlnaKarta,
}

/// Čo krabička práve robí.
#[derive(Debug, Clone, PartialEq)]
pub enum Cinnost {
    Pokoj,
    Hra { co: &'static str, s: f64, robot: bool },
    Meria(Miestny),
    CakaNaChlad(Miestny),
    Aktualizuje(String),
}

/// Kedy sa krabička naposledy ozvala a či ju zberač považuje za spojenú.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Kontakt {
    pub posledny: Option<Miestny>,
    pub zije: bool,
}

/// Krabička pre okno.
#[derive(Debug, Clone, PartialEq)]
pub struct Krabicka {
    pub c: u32,
    pub nazov: String,
    /// čím sa líši od rovnakej („plastová krabička“, „server zberača“)
    pub popis: Option<String>,
    pub server: bool,
    pub stav: Stav,
    /// slovo stavu na dlaždici
    pub slovo: &'static str,
    pub zasah: Option<Zasah>,
    pub tep: Option<f64>,
    pub co: String,
    pub posledna: Option<Miestny>,
    /// ohlásila vypnutie (nie značka vlastníka)
    pub vypnuta_od: Option<Miestny>,
    pub nepouzivana: bool,
    pub cinnost: Cinnost,
    pub verzia: Option<String>,
}

impl Krabicka {
    pub fn meno(&self) -> String {
        format!("{:02} {}", self.c, self.nazov)
    }

    pub fn zije(&self) -> bool {
        !matches!(self.stav, Stav::Vypnuta | Stav::Neozyva)
    }
}

/// Názov zo zoznamu zariadení → (typ, čím sa líši): „RPi 3 B+ kovový chladič“, „Server zberača (RPi 3 B+)“.
pub fn rozdel_nazov(t: &str) -> (String, Option<String>) {
    const TYPY: [&str; 14] = [
        "RPi 3 B+",
        "RPi 3 A+",
        "RPi 3 B",
        "RPi 3B+",
        "RPi 400",
        "RPi 4",
        "RPi 500",
        "RPi 5",
        "RPi Zero 2 W",
        "ODROID C4",
        "ODROID C5",
        "X96 Max Plus",
        "X96 Max+",
        "Tanix TX68",
    ];
    let t = t.trim();
    if let Some((popis, typ)) = t.strip_suffix(')').and_then(|x| x.split_once(" (")) {
        return if TYPY.contains(&typ) {
            (typ.into(), Some(male_prve(popis)))
        } else {
            (popis.into(), Some(typ.into()))
        };
    }
    TYPY.iter()
        .find_map(|typ| {
            let z = t.strip_prefix(typ)?.strip_prefix(' ')?.trim_start_matches([',', '–', '-', ' ']);
            (!z.is_empty()).then(|| ((*typ).to_string(), Some(z.to_string())))
        })
        .unwrap_or_else(|| (t.into(), None))
}

fn male_prve(t: &str) -> String {
    let mut z = t.chars();
    z.next().map_or(String::new(), |a| a.to_lowercase().chain(z).collect())
}

/// Čo krabička robí v čase `teraz` podľa posledných správ.
pub fn cinnost(k: &Krabica, pokus: Option<&Pokus>, teraz: Miestny) -> Cinnost {
    if let Some(p) = pokus.filter(|p| {
        matches!(p.stav, StavPokusu::Stahuje | StavPokusu::Pripraveny) && teraz - p.kedy <= AKTUALIZACIA_PLATI
    }) {
        return Cinnost::Aktualizuje(p.na.clone());
    }
    if let (Some(h), Some(p)) = (k.hra, &k.beh.prehravanie)
        && teraz - h <= HRA_PLATI
    {
        return Cinnost::Hra { co: co_hra(p), s: p.cas_s.unwrap_or(0.0), robot: k.robot };
    }
    match &k.beh.meranie {
        Some((c, m)) => {
            let od = crate::slova::z_casu(*c);
            match m {
                _ if teraz - od > MERANIE_PLATI => Cinnost::Pokoj,
                Meranie::Spustene => Cinnost::Meria(od),
                Meranie::CakaNaChlad => Cinnost::CakaNaChlad(od),
                _ => Cinnost::Pokoj,
            }
        }
        None => Cinnost::Pokoj,
    }
}

/// Stav jednej krabičky. `nepouzivana` je značka vlastníka, ktorá ešte platí.
pub fn krabicka(
    z: &Zariadenie,
    k: &Krabica,
    pokus: Option<&Pokus>,
    kontakt: Kontakt,
    nepouzivana: bool,
    teraz: Miestny,
) -> Krabicka {
    let server = crate::udalosti::je_server(&z.nazov);
    let (nazov, popis) = rozdel_nazov(&z.nazov);
    let cinnost = if kontakt.zije { cinnost(k, pokus, teraz) } else { Cinnost::Pokoj };
    let tep = k.teplota.filter(|t| kontakt.zije && teraz - t.0 <= TEPLOTA_PLATI).map(|t| t.1);
    let vypnutie = k.vypnutie;
    let mut zasah = None;
    let (stav, slovo) = if nepouzivana {
        (Stav::Vypnuta, Stav::Vypnuta.slovo())
    } else if !kontakt.zije {
        match vypnutie {
            Some((_, Vypnutie::Teplo)) => {
                zasah = Some(Zasah::VyplaSa);
                (Stav::Zasah, "Vypla sa pre teplotu")
            }
            Some((_, Vypnutie::Clovek)) => (Stav::Vypnuta, Stav::Vypnuta.slovo()),
            None => (Stav::Neozyva, Stav::Neozyva.slovo()),
        }
    } else if let Some(t) = tep.filter(|t| *t > STROP_C) {
        zasah = Some(Zasah::Prehrieva(t));
        (Stav::Zasah, "Prehrieva sa")
    } else if k.karta_plna.is_some() {
        zasah = Some(Zasah::PlnaKarta);
        (Stav::Zasah, "Plná karta")
    } else if tep.is_some_and(|t| t > CIEL_C) {
        (Stav::Pozor, "Teplá")
    } else {
        match (&cinnost, vypnutie) {
            (Cinnost::Aktualizuje(_), _) => (Stav::Pracuje, "Aktualizuje sa"),
            (Cinnost::Meria(_), _) => (Stav::Pracuje, "Meria sa"),
            // v pohotovosti sa krabička ďalej ozýva, človek ju však vypol
            (_, Some((_, Vypnutie::Clovek))) => (Stav::Vypnuta, Stav::Vypnuta.slovo()),
            _ => (Stav::Ok, Stav::Ok.slovo()),
        }
    };
    let vypnuta_od = vypnutie.filter(|_| stav == Stav::Vypnuta && !nepouzivana).map(|v| v.0);
    let tep = tep.filter(|_| !matches!(stav, Stav::Vypnuta | Stav::Neozyva));
    let co = match stav {
        Stav::Vypnuta if nepouzivana => "Označená ako nepoužívaná".into(),
        Stav::Vypnuta => vypnuta_od.map_or(String::new(), |v| format!("Vypnutá {}", od_kedy(v, teraz))),
        Stav::Neozyva => match kontakt.posledny {
            Some(p) if server => format!("Naposledy odpovedal {}", o_kedy(p, teraz)),
            Some(p) => format!("Naposledy sa ozvala {}", o_kedy(p, teraz)),
            None => "Zatiaľ sa neozvala".into(),
        },
        _ => popis_cinnosti(&cinnost, server, vypnutie.is_some(), teraz),
    };
    Krabicka {
        c: z.cislo,
        nazov,
        popis,
        server,
        stav,
        slovo,
        zasah,
        tep,
        co,
        posledna: kontakt.posledny,
        vypnuta_od,
        nepouzivana,
        cinnost,
        verzia: k.verzia.as_ref().map(|v| v.1.clone()),
    }
}

fn popis_cinnosti(c: &Cinnost, server: bool, vypla_sa: bool, teraz: Miestny) -> String {
    match c {
        Cinnost::Aktualizuje(v) => format!("Aktualizuje sa na verziu {{{v}}}"),
        Cinnost::Hra { co, s, robot: true } => format!("Robot skúša {} · {}", skusa(co), trvanie(*s)),
        Cinnost::Hra { co, s, .. } => format!("Prehráva {} · {}", prehrava(co), trvanie(*s)),
        Cinnost::Meria(od) => format!("Meria sa {}", od_kedy(*od, teraz)),
        Cinnost::CakaNaChlad(_) => "Meranie čaká, kým vychladne".into(),
        Cinnost::Pokoj if vypla_sa => "Vypla sa, aby sa neprehriala".into(),
        Cinnost::Pokoj if server => "Zbiera údaje od krabičiek".into(),
        Cinnost::Pokoj => "Pripravená, nič neprehráva".into(),
    }
}

/// 4. pád: „Prehráva živú televíziu“.
fn prehrava(co: &str) -> &str {
    if co == "živá televízia" { "živú televíziu" } else { co }
}

fn skusa(co: &str) -> &str {
    prehrava(co)
}

// ---------------------------------------------------------------- úlohy

/// Tlačidlo úlohy: text a čo má stránka urobiť.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tlacidlo {
    pub text: String,
    pub urob: Ukon,
    pub hlavne: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ukon {
    OtvorKrabicku(u32),
    NepouzivamKrabicku(u32),
    NainstalujZberac,
    SpustiZberac,
}

/// Riadok v „Treba urobiť“ alebo „Na vedomie“; `**…**` v texte je zvýraznené.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Uloha {
    pub nadpis: String,
    pub text: String,
    pub tlacidla: Vec<Tlacidlo>,
}

fn tl(text: impl Into<String>, urob: Ukon, hlavne: bool) -> Tlacidlo {
    Tlacidlo { text: text.into(), urob, hlavne }
}

/// Čo je so serverom zberača a so zberačom na tomto počítači.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Okolie {
    /// server neodpovedá od
    pub server_mlci: Option<Miestny>,
    pub server_c: Option<u32>,
    /// zberač na tomto počítači nebeží; údaje sú z času
    pub zberac_nebezi: Option<Option<Miestny>>,
    /// dá sa spustiť z okna
    pub zberac_sa_da_spustit: bool,
    /// pripravená verzia zberača (text dátumu) a dokedy sa nainštaluje sama
    pub nova_verzia: Option<(String, Option<Miestny>)>,
}

/// (Treba urobiť, Na vedomie)
pub fn ulohy(krabicky: &[Krabicka], o: &Okolie, teraz: Miestny) -> (Vec<Uloha>, Vec<Uloha>) {
    let (mut treba, mut vediet) = (Vec::new(), Vec::new());
    if let Some(od) = o.zberac_nebezi {
        let z_kedy =
            od.map_or(String::new(), |k| format!(" Posledné prišli {}.", crate::slova::o_kedy(k, teraz)));
        let tlacidla = if o.zberac_sa_da_spustit {
            vec![tl("Spustiť zberač", Ukon::SpustiZberac, true)]
        } else {
            vec![]
        };
        treba.push(Uloha {
            nadpis: "Zberač na tomto počítači nebeží".into(),
            text: format!(
                "Nové údaje sem neprichádzajú.{z_kedy} **Čo urobiť:** {}.",
                if o.zberac_sa_da_spustit {
                    "klikni na Spustiť zberač"
                } else {
                    "spusti program ORCHIDEA zberač meraní"
                }
            ),
            tlacidla,
        });
    }
    if let Some(od) = o.server_mlci {
        let cislo = o.server_c.map_or(String::new(), |c| format!(" ({c:02})"));
        let ktora = o.server_c.map_or("krabička so serverom".into(), |c| format!("krabička {c:02}"));
        vediet.push(Uloha {
            nadpis: format!("Server zberača{cislo} neodpovedá {}", od_kedy(od, teraz)),
            text: format!(
                "Tento počítač ho zatiaľ zastupuje a krabičky posielajú údaje sem, takže sa nič nestratí. **Ak to trvá \
                 dlhšie ako hodinu:** skontroluj, či {ktora} svieti a má zapojený sieťový kábel."
            ),
            tlacidla: o.server_c.map(|c| tl(format!("Otvoriť krabičku {c:02}"), Ukon::OtvorKrabicku(c), false)).into_iter().collect(),
        });
    }
    for k in krabicky {
        let otvor = |hlavne| {
            tl(if hlavne { "Otvoriť krabičku" } else { "Otvoriť" }, Ukon::OtvorKrabicku(k.c), hlavne)
        };
        match (k.stav, k.zasah) {
            (_, Some(Zasah::Prehrieva(t))) => treba.push(Uloha {
                nadpis: format!("{} sa prehrieva – {} °C", k.meno(), cislo(t, 0)),
                text: "Strop je 70 °C. Krabička si sama znížila výkon, aby sa nepoškodila. **Čo urobiť:** skontroluj, či \
                       má voľné vetracie otvory a či neleží na teplom mieste. Potom nechaj prebehnúť nové meranie."
                    .into(),
                tlacidla: vec![otvor(true)],
            }),
            (_, Some(Zasah::VyplaSa)) => treba.push(Uloha {
                nadpis: format!("{} sa vypla, aby sa neprehriala", k.meno()),
                text: "**Čo urobiť:** nechaj ju vychladnúť, uvoľni jej vetracie otvory a potom odpoj a znova zapoj \
                       napájanie."
                    .into(),
                tlacidla: vec![otvor(true)],
            }),
            (_, Some(Zasah::PlnaKarta)) => treba.push(Uloha {
                nadpis: format!("{} nemá na karte miesto na novú verziu", k.meno()),
                text: "Funguje ďalej, ostáva však pri staršej verzii. **Čo urobiť:** zapíš jej kartu nanovo v programe \
                       ORCHIDEA Zapisovač a zaškrtni Zachovať nastavenia."
                    .into(),
                tlacidla: vec![otvor(true)],
            }),
            (Stav::Neozyva, _) if !k.server => vediet.push(Uloha {
                nadpis: k.posledna.map_or_else(
                    || format!("{} sa zatiaľ neozvala", k.meno()),
                    |p| format!("{} sa {} neozýva", k.meno(), ako_dlho(p, teraz)),
                ),
                text: "Ak si ju vypol, je to v poriadku. Ak má byť zapnutá, skontroluj napájanie a sieťový kábel.".into(),
                tlacidla: vec![tl("Je vypnutá zámerne", Ukon::NepouzivamKrabicku(k.c), false), otvor(false)],
            }),
            (Stav::Pozor, _) => vediet.push(Uloha {
                nadpis: format!("{} je teplá – {} °C", k.meno(), cislo(k.tep.unwrap_or(0.0), 0)),
                text: "Je nad cieľom 60 °C, ale pod stropom 70 °C. Výkon si upravuje sama.".into(),
                tlacidla: vec![otvor(false)],
            }),
            _ => {}
        }
    }
    if let Some((v, dokedy)) = &o.nova_verzia {
        let dokedy = dokedy
            .filter(|d| *d > teraz)
            .map_or(String::new(), |d| format!(", najneskôr {}", o_kedy_buduce(d, teraz)));
        vediet.push(Uloha {
            nadpis: format!("Nová verzia zberača {v} je pripravená"),
            text: format!("Nainštaluje sa sama, keď s počítačom nepracuješ{dokedy}."),
            tlacidla: vec![tl("Nainštalovať teraz", Ukon::NainstalujZberac, false)],
        });
    }
    (treba, vediet)
}

fn o_kedy_buduce(d: Miestny, teraz: Miestny) -> String {
    let h = crate::slova::hodiny(d);
    if crate::slova::den(d) == crate::slova::den(teraz) { format!("o {h}") } else { format!("zajtra o {h}") }
}

/// Miestny čas teraz.
pub fn teraz(unix_s: u64) -> Miestny {
    crate::slova::z_casu(miestny(unix_s))
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::udalosti::Zbierka;
    use sklenik_merania::zoznam::citaj;

    const ZOZNAM: &str = "1 | 00:1e:06:00:00:01 | ODROID C4\n3 | b8:27:eb:00:00:03 | RPi 3 B+ kovový chladič\n\
                          7 | b8:27:eb:00:00:07 | Server zberača (RPi 4)\n";
    const K1: &str = "01 ODROID C4 (00-1e-06-00-00-01)";
    const K3: &str = "03 RPi 3 B+ kovový chladič (b8-27-eb-00-00-03)";

    fn cas(t: &str) -> Miestny {
        crate::slova::z_casu(sklenik_merania::prehlad::cas_z_textu(t).unwrap())
    }

    /// Stav krabičky `c` po riadkoch denníka servera, posledný kontakt podľa denníka.
    fn po(riadky: &[(&str, &str, &str)], c: u32, teraz: &str) -> Krabicka {
        let mut z = Zbierka::default();
        z.nastav_zoznam(citaj(ZOZNAM));
        let t: String = riadky.iter().map(|(k, kto, h)| format!("2026-12-30 {k}  {kto}: {h}\n")).collect();
        z.pridaj(&t, "", 0);
        let teraz = cas(&format!("2026-12-30 {teraz}"));
        let k = z.krabice.get(&c).cloned().unwrap_or_default();
        let kontakt = Kontakt {
            posledny: k.posledna,
            zije: k.posledna.is_some_and(|p| teraz - p < TICHO.as_secs() as i64),
        };
        let zar = z.zoznam.iter().find(|x| x.cislo == c).cloned().unwrap();
        krabicka(&zar, &k, z.pokusy.iter().rev().find(|p| p.c == c), kontakt, false, teraz)
    }

    #[test]
    fn nazov_a_cim_sa_lisi() {
        let n = |t: &str| rozdel_nazov(t);
        assert_eq!(n("RPi 3 B+ kovový chladič"), ("RPi 3 B+".into(), Some("kovový chladič".into())));
        assert_eq!(n("Server zberača (RPi 4)"), ("RPi 4".into(), Some("server zberača".into())));
        assert_eq!(n("RPi 400"), ("RPi 400".into(), None));
        assert_eq!(n("Obývačka"), ("Obývačka".into(), None));
        assert_eq!(n("Obývačka (hore)"), ("Obývačka".into(), Some("hore".into())));
    }

    #[test]
    fn teplota_rozhoduje_o_farbe() {
        let s = |t: &str| {
            po(
                &[("14:30:00", K1, &format!("DOMOV_POKOJ obraz=domov teplota={t} (40.0-41.0) x=1"))],
                1,
                "14:32:00",
            )
        };
        assert_eq!((s("46.0").stav, s("46.0").tep), (Stav::Ok, Some(46.0)));
        assert_eq!((s("60.0").stav, s("60.1").stav, s("60.1").slovo), (Stav::Ok, Stav::Pozor, "Teplá"));
        assert_eq!((s("70.0").stav, s("72.0").stav), (Stav::Pozor, Stav::Zasah));
        assert_eq!(s("72.0").zasah, Some(Zasah::Prehrieva(72.0)));
        // stará teplota nie je „teraz“
        let k = po(
            &[
                ("13:00:00", K1, "DOMOV_POKOJ obraz=domov teplota=72.0 x=1"),
                ("14:30:00", K1, "kontrola karty – ok"),
            ],
            1,
            "14:32:00",
        );
        assert_eq!((k.stav, k.tep), (Stav::Ok, None));
    }

    #[test]
    fn ticho_bez_ohlasenia_a_vypnutie() {
        let k = po(&[("13:50:00", K3, "DOMOV_POKOJ obraz=domov teplota=49.0 x=1")], 3, "14:32:00");
        assert_eq!((k.stav, k.tep, k.co.as_str()), (Stav::Neozyva, None, "Naposledy sa ozvala o 13:50"));
        let r = [(
            "13:50:00",
            K3,
            "POHOTOVOST zacatok dovod=pouzivatel ako=ponuka tv_ukazoval_krabicku=ano (H382)",
        )];
        let k = po(&r, 3, "14:32:00");
        assert_eq!((k.stav, k.co.as_str()), (Stav::Vypnuta, "Vypnutá od 13:50"));
        assert!(ulohy(std::slice::from_ref(&k), &Okolie::default(), 0).1.is_empty(), "vypnutá nie je úloha");
        // v pohotovosti sa ozýva ďalej, stále je vypnutá; po prebudení nie
        let mut r = r.to_vec();
        r.push(("14:20:00", K3, "DOMOV_POKOJ obraz=vypnuty teplota=40.0 x=1"));
        assert_eq!(po(&r, 3, "14:32:00").stav, Stav::Vypnuta);
        r.push(("14:25:00", K3, "POHOTOVOST koniec dovod=ovladac (H382)"));
        assert_eq!(po(&r, 3, "14:32:00").stav, Stav::Ok);
    }

    #[test]
    fn vypnutie_teplom_a_plna_karta_su_ulohy() {
        let k = po(&[("13:50:00", K1, "riadené vypnutie krabičky (H357): horúčava 105 °C")], 1, "14:32:00");
        assert_eq!((k.stav, k.zasah), (Stav::Zasah, Some(Zasah::VyplaSa)));
        let r = [("14:20:00", K1, "aktualizácia abc1234 zlyhala: No space left on device (os error 28)")];
        let k = po(&r, 1, "14:32:00");
        assert_eq!((k.stav, k.zasah), (Stav::Zasah, Some(Zasah::PlnaKarta)));
        let (treba, vediet) = ulohy(&[k], &Okolie::default(), 0);
        assert_eq!((treba.len(), vediet.len()), (1, 0));
        assert!(treba[0].text.contains("**Čo urobiť:**"), "každá úloha má krok");
        // obyčajná chyba aktualizácie úloha nie je
        let r = [("14:20:00", K1, "aktualizácia abc1234 zlyhala: spojenie prerušené")];
        assert_eq!(po(&r, 1, "14:32:00").stav, Stav::Ok);
    }

    #[test]
    fn co_prave_robi() {
        let film = [
            ("13:20:00", K1, "TV (A8): TV FILM verzia=1 subor=s3 dekoder=hw fps=24.000"),
            (
                "13:20:01",
                K1,
                "TV (A8): TV FILM_TEPLO cast=usek cas_s=4320 teplota=50.0-57.0 dekodovanych=10 zobrazenych=10 vynechanych=0",
            ),
            (
                "14:31:30",
                K1,
                "TV (A8): TV FILM_TEPLO cast=usek cas_s=30 teplota=55.0-57.0 dekodovanych=10 zobrazenych=10 vynechanych=0",
            ),
        ];
        let k = po(&film, 1, "14:32:00");
        assert_eq!(
            (k.stav, k.tep, k.co.as_str()),
            (Stav::Ok, Some(57.0), "Prehráva film z Kinovne · 1 h 12 min")
        );
        let robot = [("13:19:30", K1, "HYFA scenar=s3_film krok=prehraj"), film[0], film[1], film[2]];
        assert_eq!(po(&robot, 1, "14:32:00").co, "Robot skúša film z Kinovne · 1 h 12 min");
        let k = po(&[("14:30:00", K1, "sťahuje aktualizáciu abc1234")], 1, "14:32:00");
        assert_eq!(
            (k.stav, k.slovo, k.co.as_str()),
            (Stav::Pracuje, "Aktualizuje sa", "Aktualizuje sa na verziu {abc1234}")
        );
        let k =
            po(&[("14:10:00", K1, "meranie spustené pri nečinnosti (11 min bez klávesu)")], 1, "14:32:00");
        assert_eq!((k.stav, k.co.as_str()), (Stav::Pracuje, "Meria sa od 14:10"));
        let k =
            po(&[("14:31:00", K1, "aktualizácia abc1234 potvrdená (beží, zberač odpovedá)")], 1, "14:32:00");
        assert_eq!(
            (k.stav, k.co.as_str(), k.verzia.as_deref()),
            (Stav::Ok, "Pripravená, nič neprehráva", Some("abc1234"))
        );
    }

    #[test]
    fn ulohy_servera_a_zberaca() {
        let teraz = cas("2026-12-30 14:32");
        let o = Okolie {
            server_mlci: Some(cas("2026-12-30 13:48")),
            server_c: Some(7),
            nova_verzia: Some(("30. 12. 14:20".into(), Some(cas("2026-12-30 20:20")))),
            ..Okolie::default()
        };
        let (treba, vediet) = ulohy(&[], &o, teraz);
        assert!(treba.is_empty());
        assert_eq!(vediet[0].nadpis, "Server zberača (07) neodpovedá od 13:48");
        assert_eq!(vediet[1].text, "Nainštaluje sa sama, keď s počítačom nepracuješ, najneskôr o 20:20.");
        let o = Okolie {
            zberac_nebezi: Some(Some(cas("2026-12-30 13:48"))),
            zberac_sa_da_spustit: true,
            ..Okolie::default()
        };
        let (treba, _) = ulohy(&[], &o, teraz);
        assert_eq!(treba[0].tlacidla[0].urob, Ukon::SpustiZberac);
        assert!(treba[0].text.contains("Posledné prišli o 13:48."), "{}", treba[0].text);
    }
}
