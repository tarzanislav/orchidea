//! **H376 (A, 23. 12. 2026) – vypnutie krabičky pre rodinu: tlačidlo napájania na ovládači a „Vypnúť krabičku“
//! v Nastaveniach.**
//!
//! Doteraz tlačidlo napájania ovládača krabičky (`KEY_POWER` 116, mapa `rc-x96max`) nerobilo nič navyše – bolo len
//! „činnosťou“ (prebudilo obraz) a Domov ho nepoznal (`ovladac::z_klavesu(116)` = `None`). Celú krabičku vedel
//! vypnúť len správca systému sám (tvrdá brzda ≥ 105 °C – `aktualizacia::riadene_vypnutie`, R184 po dlhom teste).
//!
//! Teraz (len správca systému – proces 1; Domov len ukazuje otázky H318):
//!
//! - **Tlačidlo napájania pri zapnutom obraze** → ponuka [`DRUH_PONUKY`]: *Vypnúť krabičku* / *Len vypnúť obraz*
//!   (predvolené – vratné, to isté ako Domov → Vypnúť: obraz zhasne a televízor podľa `cec=` do pohotovosti) /
//!   *Späť*. Pri vypnutom alebo čiernom obraze tlačidlo obraz len prebudí (ako doteraz – nič sa nepýta). Počas filmu
//!   najprv kláves Domov (film sa zastaví – Domov ukáže otázku až na domovskej obrazovke).
//! - **Nastavenia → Vypnúť krabičku** (riadok `VYPNUT_KRABICKU` od Domova) → rovno potvrdenie.
//! - **Potvrdenie** [`DRUH_POTVRD`]: predvolené *Nie*; *Vypnúť krabičku* platí len od človeka (brána H318 – Hýfa
//!   krabičku nevypne). Bez odpovede sa ponuka aj potvrdenie po [`BEZ_ODPOVEDE`] zavrú.
//! - **Bezpečné vypnutie** (`aktualizacia::vypnutie_pouzivatelom`, vo vlákne): riadok `VYPNUTIE dovod=pouzivatel`
//!   do čiernej skrinky a jej zápis; zámok aktualizácie a zápisu na kartu – **zápis aktualizácie (H350/H356) sa
//!   dokončí, nový nezačne** (kým sa čaká, na TV „Dokončujem aktualizáciu…“ – [`DRUH_CAKA`]); médium na 2. oddiele sa
//!   dopíše; na TV „Vypínam krabičku…“ ([`DRUH_VYPINA`]); televízor do pohotovosti (CEC, len pri `cec=` Všetko);
//!   sync, odpojenie oddielov ([`oddiely_na_odpojenie`]), `sys::vypni(false)` (PSCI SYSTEM_OFF); keď vypnutie
//!   zlyhá, núdzové cez sysrq a na TV [`DRUH_ZLYHALO`].
//!
//! **Zapnutie po vypnutí [F z repozitára]:** X96 Max Plus nemá vlastný vypínač; po vytiahnutí a zapojení zdroja
//! štartuje pôvodný zavádzač krabičky a ten podľa uloženého poradia (aml_autoscript – karta, USB, Android) spustí
//! ORCHIDEU. Či krabičku po softvérovom vypnutí zobudí tlačidlo napájania ovládača, závisí od firmvéru výrobcu
//! (BL30/BL31 – hlavné jadro Linux prebúdzanie IR neprogramuje) – **nezmerané [H]**. Preto texty hovoria len to, čo
//! platí vždy: znova zapnete vytiahnutím napájacieho kábla a jeho zapojením.

use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

/// Kód tlačidla napájania jadra (`KEY_POWER`, `include/uapi/linux/input-event-codes.h`).
pub const KEY_POWER: u16 = 116;
/// Ponuka po tlačidle napájania.
pub const DRUH_PONUKY: &str = "vypnutie_ponuka";
/// Potvrdenie vypnutia krabičky (predvolené Nie).
pub const DRUH_POTVRD: &str = "vypnutie_potvrd";
/// Čaká sa na dokončenie zápisu aktualizácie.
pub const DRUH_CAKA: &str = "vypnutie_aktualizacia";
/// Krabička sa vypína.
pub const DRUH_VYPINA: &str = "vypnutie_vypina";
/// Vypnutie zlyhalo – vytiahnuť napájanie.
pub const DRUH_ZLYHALO: &str = "vypnutie_zlyhalo";
/// Slovo tlačidla: vypnúť krabičku (ponuka → potvrdenie).
pub const VOLBA_KRABICKA: &str = "krabicka";
/// Slovo tlačidla: len vypnúť obraz.
pub const VOLBA_OBRAZ: &str = "obraz";
/// Slovo tlačidla: potvrdené vypnutie.
pub const VOLBA_VYPNUT: &str = "vypnut";
/// Slovo tlačidla: nie.
pub const VOLBA_NIE: &str = "nie";
/// Ponuka a potvrdenie bez odpovede sa zavrú.
pub const BEZ_ODPOVEDE: Duration = Duration::from_secs(90);
/// Prvé id otázok vypnutia (iné rozsahy: horúčava 2,0 mld., bez siete 2,1 mld., hlásenia 2,2 mld.).
pub const ID_OTAZKY: u64 = 2_300_000_000;
/// Riadok do denníka a čiernej skrinky pred vypnutím (`cierna_skrinka::DOLEZITE` ho pozná).
pub const RIADOK_SKRINKY: &str = "VYPNUTIE dovod=pouzivatel";
/// Ako dlho ostane „Vypínam krabičku…“ na TV, kým televízor dostane pohotovosť (CEC) a krabička sa vypne.
pub const UKAZ_VYPINAM: Duration = Duration::from_secs(3);

/// Fáza vlákna vypínania (`aktualizacia::vypnutie_pouzivatelom`) – hlavná slučka podľa nej mení panel na TV.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Faza {
    /// nič sa nevypína
    Nic = 0,
    /// čaká na koniec zápisu aktualizácie (zámok karty)
    CakaNaAktualizaciu = 1,
    /// zámky sú, médium dopísané – „Vypínam krabičku…“
    Vypina = 2,
    /// televízor do pohotovosti (CEC) – o chvíľu sync, odpojenie oddielov, vypnutie
    UspiTv = 3,
    /// vypnutie zlyhalo
    Zlyhalo = 4,
}

static FAZA: AtomicU8 = AtomicU8::new(Faza::Nic as u8);

/// Nastaví fázu vypínania (vlákno vypínania).
pub fn nastav_fazu(f: Faza) {
    FAZA.store(f as u8, Ordering::SeqCst);
}

/// Fáza vypínania (hlavná slučka).
pub fn faza() -> Faza {
    match FAZA.load(Ordering::SeqCst) {
        1 => Faza::CakaNaAktualizaciu,
        2 => Faza::Vypina,
        3 => Faza::UspiTv,
        4 => Faza::Zlyhalo,
        _ => Faza::Nic,
    }
}

/// Čo má hlavná slučka urobiť.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Vystup {
    /// riadok pre Domov (`OTAZKA …`, `OTAZKA_ZAVRI …`)
    Domovu(String),
    /// riadok do denníka
    Dennik(String),
    /// kláves Domov pre Domov – zastaví film, otázka sa ukáže na domovskej obrazovke
    KlavesDomov,
    /// len vypnúť obraz (ako Domov → Vypnúť: vypnutý obraz, televízor podľa `cec=`)
    VypniObraz,
    /// spustiť bezpečné vypnutie krabičky (`aktualizacia::vypnutie_pouzivatelom`)
    Vypni,
    /// televízor do pohotovosti (CEC) pred vypnutím
    UspiTv,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stav {
    Nic,
    Ponuka { id: u64, od: Instant },
    Potvrd { id: u64, od: Instant },
    Vypina { id: u64, faza: Faza },
}

/// Automat otázok vypnutia (čistá logika – skúša sa všade).
#[derive(Debug)]
pub struct Vypnutie {
    stav: Stav,
    dalsie_id: u64,
}

impl Default for Vypnutie {
    fn default() -> Self {
        Vypnutie { stav: Stav::Nic, dalsie_id: ID_OTAZKY }
    }
}

fn otazka(id: u64, druh: &'static str) -> Vystup {
    Vystup::Domovu(crate::otazka::Otazka::nova(id, druh).riadok())
}

fn zavri(id: u64) -> Vystup {
    Vystup::Domovu(crate::otazka::riadok_zavri(id))
}

impl Vypnutie {
    fn nove_id(&mut self) -> u64 {
        self.dalsie_id += 1;
        self.dalsie_id
    }

    /// Prebieha vypínanie (po potvrdení) – krabička je v činnosti (obraz nezhasne, nič nové sa nespúšťa).
    pub fn vypina(&self) -> bool {
        matches!(self.stav, Stav::Vypina { .. })
    }

    /// Je otvorená ponuka alebo potvrdenie.
    pub fn pyta_sa(&self) -> bool {
        matches!(self.stav, Stav::Ponuka { .. } | Stav::Potvrd { .. })
    }

    /// Kedy treba ďalší krok (lehota odpovede; počas vypínania často – panel a CEC načas).
    pub fn termin(&self, teraz: Instant) -> Option<Instant> {
        match self.stav {
            Stav::Nic => None,
            Stav::Ponuka { od, .. } | Stav::Potvrd { od, .. } => Some(od + BEZ_ODPOVEDE),
            Stav::Vypina { .. } => Some(teraz + Duration::from_millis(250)),
        }
    }

    /// Tlačidlo napájania (stlačenie, nie podržanie). `obraz_zapnuty` = obraz bol pred stlačením zapnutý (inak ho
    /// tlačidlo len prebudí); `domov_moze` = Domov beží a smie ukázať otázku (bez hybridu, sťahovania, reštartu);
    /// `film` = Domov práve prehráva.
    pub fn tlacidlo_napajania(
        &mut self,
        obraz_zapnuty: bool,
        domov_moze: bool,
        film: bool,
        teraz: Instant,
    ) -> Vec<Vystup> {
        if !matches!(self.stav, Stav::Nic) {
            // ponuka už je (alebo sa vypína) – druhé stlačenie nič
            return Vec::new();
        }
        if !obraz_zapnuty {
            return vec![Vystup::Dennik(
                "TLACIDLO_NAPAJANIA obraz=nezapnuty – len prebudí obraz (H376)".into(),
            )];
        }
        if !domov_moze {
            return vec![Vystup::Dennik(
                "TLACIDLO_NAPAJANIA – Domov teraz nemôže ukázať ponuku, nič (H376)".into(),
            )];
        }
        let id = self.nove_id();
        self.stav = Stav::Ponuka { id, od: teraz };
        let mut v = Vec::new();
        if film {
            v.push(Vystup::KlavesDomov);
        }
        v.push(otazka(id, DRUH_PONUKY));
        v.push(Vystup::Dennik(format!(
            "VYPNUTIE tlacidlo=napajanie ponuka id={id}{} (H376)",
            if film { " film=stop" } else { "" }
        )));
        v
    }

    /// Nastavenia → Vypnúť krabičku: rovno potvrdenie (predvolené Nie).
    pub fn z_nastaveni(&mut self, domov_moze: bool, teraz: Instant) -> Vec<Vystup> {
        let mut v = Vec::new();
        match self.stav {
            Stav::Vypina { .. } => return v,
            Stav::Ponuka { id, .. } | Stav::Potvrd { id, .. } => v.push(zavri(id)),
            Stav::Nic => {}
        }
        if !domov_moze {
            self.stav = Stav::Nic;
            v.push(Vystup::Dennik(
                "VYPNUTIE z Nastavení – Domov teraz nemôže ukázať otázku, nič (H376)".into(),
            ));
            return v;
        }
        let id = self.nove_id();
        self.stav = Stav::Potvrd { id, od: teraz };
        v.push(otazka(id, DRUH_POTVRD));
        v.push(Vystup::Dennik(format!("VYPNUTIE z Nastavení – potvrdenie id={id} (H376)")));
        v
    }

    /// Odpovede Domova (`ODPOVED id=… volba=…`); `od_cloveka` = brána človeka H318 (Hýfa nič nepotvrdí).
    pub fn odpovede(&mut self, odpovede: &[String], od_cloveka: bool, teraz: Instant) -> Vec<Vystup> {
        let mut v = Vec::new();
        for (id, slovo) in odpovede.iter().filter_map(|r| crate::otazka::odpoved_z_riadku(r)) {
            match self.stav {
                Stav::Ponuka { id: moje, .. } if id == moje => {
                    v.push(zavri(id));
                    match slovo.as_str() {
                        VOLBA_KRABICKA => {
                            let nove = self.nove_id();
                            self.stav = Stav::Potvrd { id: nove, od: teraz };
                            v.push(otazka(nove, DRUH_POTVRD));
                            v.push(Vystup::Dennik(format!(
                                "VYPNUTIE ponuka: krabička – potvrdenie id={nove} (H376)"
                            )));
                        }
                        VOLBA_OBRAZ => {
                            self.stav = Stav::Nic;
                            v.push(Vystup::VypniObraz);
                            v.push(Vystup::Dennik("VYPNUTIE ponuka: len obraz (H376)".into()));
                        }
                        _ => {
                            self.stav = Stav::Nic;
                            v.push(Vystup::Dennik("VYPNUTIE ponuka: späť (H376)".into()));
                        }
                    }
                }
                Stav::Potvrd { id: moje, .. } if id == moje => {
                    if slovo == VOLBA_VYPNUT && !od_cloveka {
                        // panel ostane – potvrdiť musí človek
                        v.push(Vystup::Dennik(
                            "VYPNUTIE potvrdenie zahodené – nie od človeka (brána H318) (H376)".into(),
                        ));
                        continue;
                    }
                    if slovo == VOLBA_VYPNUT {
                        self.stav = Stav::Vypina { id, faza: Faza::Nic };
                        v.push(Vystup::Dennik(
                            "VYPNUTIE potvrdené človekom – bezpečné vypnutie (H376)".into(),
                        ));
                        v.push(Vystup::Vypni);
                    } else {
                        self.stav = Stav::Nic;
                        v.push(zavri(id));
                        v.push(Vystup::Dennik("VYPNUTIE potvrdenie: nie (H376)".into()));
                    }
                }
                Stav::Vypina { id: moje, faza: Faza::Zlyhalo } if id == moje => {
                    // OK na oznam o zlyhaní – panel preč, krabička beží ďalej
                    self.stav = Stav::Nic;
                    v.push(zavri(id));
                }
                _ => {}
            }
        }
        v
    }

    /// Vypnutie sa nedalo začať (iný reštart už prebieha) – panel preč.
    pub fn nezacalo(&mut self) -> Vec<Vystup> {
        match std::mem::replace(&mut self.stav, Stav::Nic) {
            Stav::Vypina { id, .. } => vec![
                zavri(id),
                Vystup::Dennik("VYPNUTIE nezačalo – prebieha iný reštart alebo vypnutie (H376)".into()),
            ],
            s => {
                self.stav = s;
                Vec::new()
            }
        }
    }

    /// Krok hlavnej slučky: lehota odpovede a panel podľa fázy vlákna vypínania.
    pub fn krok(&mut self, faza: Faza, teraz: Instant) -> Vec<Vystup> {
        match self.stav {
            Stav::Ponuka { id, od } | Stav::Potvrd { id, od } if teraz.duration_since(od) >= BEZ_ODPOVEDE => {
                self.stav = Stav::Nic;
                vec![
                    zavri(id),
                    Vystup::Dennik(format!("VYPNUTIE otázka id={id} bez odpovede – zavretá (H376)")),
                ]
            }
            Stav::Vypina { id, faza: predtym } if faza != predtym => {
                self.stav = Stav::Vypina { id, faza };
                let mut v = Vec::new();
                match faza {
                    Faza::CakaNaAktualizaciu => v.push(otazka(id, DRUH_CAKA)),
                    Faza::Vypina => v.push(otazka(id, DRUH_VYPINA)),
                    Faza::UspiTv => {
                        // z čakania na aktualizáciu rovno sem (fáza Vypina medzi krokmi) – nápis aj tak
                        if predtym != Faza::Vypina {
                            v.push(otazka(id, DRUH_VYPINA));
                        }
                        v.push(Vystup::UspiTv);
                    }
                    Faza::Zlyhalo => {
                        v.push(otazka(id, DRUH_ZLYHALO));
                        v.push(Vystup::Dennik(
                            "VYPNUTIE zlyhalo – na TV oznam: vytiahnuť napájanie (H376)".into(),
                        ));
                    }
                    Faza::Nic => {}
                }
                v
            }
            _ => Vec::new(),
        }
    }
}

/// Oddiely na odpojenie pred vypnutím z `/proc/mounts`: súborové systémy na diskoch (FAT, exFAT, ext2/3/4), nie
/// koreň – v opačnom poradí pripojenia (vnorené skôr). Odpojenie je len pokus: obsadený oddiel (`EBUSY`) ostane,
/// zapísaný je už `sync`-om.
pub fn oddiely_na_odpojenie(mounts: &str) -> Vec<String> {
    let mut v: Vec<String> = mounts
        .lines()
        .filter_map(|r| {
            let mut p = r.split_whitespace();
            let (_zariadenie, ciel, typ) = (p.next()?, p.next()?, p.next()?);
            let disk = matches!(typ, "vfat" | "msdos" | "exfat" | "ext2" | "ext3" | "ext4");
            (disk && ciel != "/").then(|| ciel.replace("\\040", " "))
        })
        .collect();
    v.reverse();
    v
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn odpoved(id: u64, slovo: &str) -> Vec<String> {
        vec![crate::otazka::riadok_odpovede(id, slovo)]
    }

    fn otazky(v: &[Vystup]) -> Vec<(u64, String)> {
        v.iter()
            .filter_map(|x| match x {
                Vystup::Domovu(r) => match crate::otazka::z_riadku(r)? {
                    crate::otazka::RiadokOtazky::Otazka(q) => Some((q.id, q.druh.clone())),
                    crate::otazka::RiadokOtazky::Zavri(id) => Some((id, "zavri".into())),
                },
                _ => None,
            })
            .collect()
    }

    fn id_ponuky(v: &[Vystup], druh: &str) -> u64 {
        otazky(v).into_iter().find(|(_, d)| d == druh).map(|(id, _)| id).expect(druh)
    }

    /// **H376:** tlačidlo napájania – pri vypnutom obraze len prebudí, bez Domova nič, inak ponuka (počas filmu najprv
    /// kláves Domov); druhé stlačenie pri otvorenej ponuke nič; Späť, Len obraz, Vypnúť krabičku → potvrdenie.
    #[test]
    fn h376_ponuka_tlacidla_napajania() {
        let t0 = Instant::now();
        let mut a = Vypnutie::default();
        let v = a.tlacidlo_napajania(false, true, false, t0);
        assert!(matches!(v.as_slice(), [Vystup::Dennik(_)]) && !a.pyta_sa(), "vypnutý obraz – len prebudí");
        let v = a.tlacidlo_napajania(true, false, false, t0);
        assert!(matches!(v.as_slice(), [Vystup::Dennik(_)]) && !a.pyta_sa(), "Domov nemôže – nič");
        // počas filmu: najprv kláves Domov, potom ponuka
        let v = a.tlacidlo_napajania(true, true, true, t0);
        assert_eq!(v[0], Vystup::KlavesDomov);
        let id = id_ponuky(&v, DRUH_PONUKY);
        assert!(a.pyta_sa() && a.tlacidlo_napajania(true, true, false, t0).is_empty(), "druhé stlačenie nič");
        // cudzia odpoveď (iné id) nič
        assert!(a.odpovede(&odpoved(id + 7, VOLBA_KRABICKA), true, t0).is_empty());
        // Späť
        let v = a.odpovede(&odpoved(id, crate::otazka::SPAT), true, t0);
        assert_eq!(otazky(&v), vec![(id, "zavri".to_string())]);
        assert!(!a.pyta_sa());
        // len obraz
        let v = a.tlacidlo_napajania(true, true, false, t0);
        assert!(!v.contains(&Vystup::KlavesDomov), "mimo filmu bez klávesu Domov");
        let id = id_ponuky(&v, DRUH_PONUKY);
        let v = a.odpovede(&odpoved(id, VOLBA_OBRAZ), true, t0);
        assert!(v.contains(&Vystup::VypniObraz) && !v.contains(&Vystup::Vypni) && !a.pyta_sa());
        // krabička → nové potvrdenie (nové id – predvolené tlačidlo nie je zameranie z ponuky)
        let v = a.tlacidlo_napajania(true, true, false, t0);
        let id = id_ponuky(&v, DRUH_PONUKY);
        let v = a.odpovede(&odpoved(id, VOLBA_KRABICKA), true, t0);
        let p = id_ponuky(&v, DRUH_POTVRD);
        assert_ne!(p, id);
        assert_eq!(otazky(&v)[0], (id, "zavri".to_string()), "ponuka sa najprv zavrie");
        assert!(!v.contains(&Vystup::Vypni), "z ponuky nikdy rovno vypnutie");
    }

    /// **H376:** potvrdenie – Nie a Späť zavrú; Vypnúť od robota (Hýfa) sa zahodí a panel ostane; od človeka
    /// spustí vypnutie; bez odpovede sa ponuka aj potvrdenie po [`BEZ_ODPOVEDE`] zavrú.
    #[test]
    fn h376_potvrdenie_a_brana_cloveka() {
        let t0 = Instant::now();
        let mut a = Vypnutie::default();
        let v = a.z_nastaveni(true, t0);
        let id = id_ponuky(&v, DRUH_POTVRD);
        let v = a.odpovede(&odpoved(id, VOLBA_NIE), true, t0);
        assert!(otazky(&v).contains(&(id, "zavri".into())) && !v.contains(&Vystup::Vypni) && !a.pyta_sa());
        let id = id_ponuky(&a.z_nastaveni(true, t0), DRUH_POTVRD);
        assert!(!a.odpovede(&odpoved(id, crate::otazka::SPAT), true, t0).contains(&Vystup::Vypni));
        let id = id_ponuky(&a.z_nastaveni(true, t0), DRUH_POTVRD);
        let v = a.odpovede(&odpoved(id, VOLBA_VYPNUT), false, t0);
        assert!(!v.contains(&Vystup::Vypni) && otazky(&v).is_empty() && a.pyta_sa(), "robot nevypne: {v:?}");
        let v = a.odpovede(&odpoved(id, VOLBA_VYPNUT), true, t0);
        assert!(v.contains(&Vystup::Vypni) && a.vypina() && !a.pyta_sa());
        // počas vypínania tlačidlo ani Nastavenia nič
        assert!(a.tlacidlo_napajania(true, true, false, t0).is_empty());
        assert!(a.z_nastaveni(true, t0).is_empty());
        // lehota odpovede
        let mut b = Vypnutie::default();
        let id = id_ponuky(&b.tlacidlo_napajania(true, true, false, t0), DRUH_PONUKY);
        assert_eq!(b.termin(t0), Some(t0 + BEZ_ODPOVEDE));
        assert!(b.krok(Faza::Nic, t0 + BEZ_ODPOVEDE - Duration::from_secs(1)).is_empty());
        let v = b.krok(Faza::Nic, t0 + BEZ_ODPOVEDE);
        assert!(otazky(&v).contains(&(id, "zavri".into())) && !b.pyta_sa());
        // Nastavenia, keď Domov nemôže: nič
        assert!(!b.z_nastaveni(false, t0).iter().any(|x| matches!(x, Vystup::Domovu(_))));
    }

    /// **H376:** poradie panelov počas vypínania podľa fázy vlákna: (Dokončujem aktualizáciu…) → Vypínam krabičku… →
    /// televízor do pohotovosti → (zlyhalo → oznam s OK, ktoré ho zavrie). Každý krok len raz; nezačaté vypnutie
    /// panel zavrie.
    #[test]
    fn h376_poradie_krokov_vypinania() {
        let t0 = Instant::now();
        let mut a = Vypnutie::default();
        let id = id_ponuky(&a.z_nastaveni(true, t0), DRUH_POTVRD);
        assert!(a.odpovede(&odpoved(id, VOLBA_VYPNUT), true, t0).contains(&Vystup::Vypni));
        assert!(a.termin(t0).is_some_and(|t| t <= t0 + Duration::from_secs(1)), "počas vypínania často");
        assert!(a.krok(Faza::Nic, t0).is_empty());
        assert_eq!(otazky(&a.krok(Faza::CakaNaAktualizaciu, t0)), vec![(id, DRUH_CAKA.to_string())]);
        assert!(a.krok(Faza::CakaNaAktualizaciu, t0).is_empty(), "raz");
        assert_eq!(otazky(&a.krok(Faza::Vypina, t0)), vec![(id, DRUH_VYPINA.to_string())]);
        assert_eq!(a.krok(Faza::UspiTv, t0), vec![Vystup::UspiTv], "nápis už je – len CEC");
        assert!(a.krok(Faza::UspiTv, t0).is_empty(), "CEC raz");
        let v = a.krok(Faza::Zlyhalo, t0);
        assert_eq!(otazky(&v), vec![(id, DRUH_ZLYHALO.to_string())]);
        assert!(a.vypina(), "po zlyhaní sa už nič nové nespúšťa, kým človek nepotvrdí oznam");
        let v = a.odpovede(&odpoved(id, "ok"), false, t0);
        assert_eq!(otazky(&v), vec![(id, "zavri".to_string())]);
        assert!(!a.vypina());
        // z čakania rovno na CEC: nápis Vypínam aj CEC
        let mut b = Vypnutie::default();
        let id = id_ponuky(&b.z_nastaveni(true, t0), DRUH_POTVRD);
        b.odpovede(&odpoved(id, VOLBA_VYPNUT), true, t0);
        b.krok(Faza::CakaNaAktualizaciu, t0);
        let v = b.krok(Faza::UspiTv, t0);
        assert_eq!(otazky(&v), vec![(id, DRUH_VYPINA.to_string())]);
        assert!(v.contains(&Vystup::UspiTv));
        // nezačaté (iný reštart prebieha)
        let mut c = Vypnutie::default();
        let id = id_ponuky(&c.z_nastaveni(true, t0), DRUH_POTVRD);
        c.odpovede(&odpoved(id, VOLBA_VYPNUT), true, t0);
        assert_eq!(otazky(&c.nezacalo()), vec![(id, "zavri".to_string())]);
        assert!(!c.vypina() && c.nezacalo().is_empty());
    }

    /// **H376:** fáza vlákna cez atomické číslo tam aj späť.
    #[test]
    fn h376_faza_vlakna() {
        for f in [Faza::CakaNaAktualizaciu, Faza::Vypina, Faza::UspiTv, Faza::Zlyhalo, Faza::Nic] {
            nastav_fazu(f);
            assert_eq!(faza(), f);
        }
    }

    /// **H376:** odpojenie oddielov – len disky (FAT, exFAT, ext4), nie koreň, nie proc/sys/tmpfs/squashfs/overlay;
    /// vnorené skôr; medzera v mene (`\040`).
    #[test]
    fn h376_oddiely_na_odpojenie() {
        let m = "rootfs / rootfs rw 0 0\n\
                 proc /proc proc rw 0 0\n\
                 tmpfs /run tmpfs rw 0 0\n\
                 /dev/sda1 /mnt/kluc vfat rw 0 0\n\
                 /dev/loop0 /sys squashfs ro 0 0\n\
                 overlay /novy overlay rw 0 0\n\
                 /dev/sda2 /mnt/kluc/data ext4 rw 0 0\n\
                 /dev/sdb1 /mnt/USB\\040disk exfat ro 0 0\n\
                 /dev/mmcblk1p2 / ext4 rw 0 0\n";
        assert_eq!(oddiely_na_odpojenie(m), vec!["/mnt/USB disk", "/mnt/kluc/data", "/mnt/kluc"]);
        assert!(oddiely_na_odpojenie("").is_empty());
    }

    /// **H376:** riadok čiernej skrinky je dôležitý (ide do kruhu riadkov na kľúči).
    #[cfg(target_os = "linux")]
    #[test]
    fn h376_riadok_skrinky_dolezity() {
        assert!(crate::cierna_skrinka::je_dolezity(RIADOK_SKRINKY));
        assert_eq!(KEY_POWER, 116);
        assert_eq!(
            crate::ovladac::z_klavesu(KEY_POWER),
            None,
            "Domov tlačidlo napájania nepozná – rieši KLÍČ"
        );
    }
}
