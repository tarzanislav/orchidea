//! **Automat „Vyrobiť nový kľúč ORCHIDEA“ v procese 1** (H318, prepracované **H477**, 27. 12. 2026 – vlastník
//! 25. 12. 21:54–22:57; riziko H326 č. 2: klon sa ponúkal sám pri každom zasunutom disku USB).
//!
//! **Bezpečná cesta (H477):**
//!
//! 1. **Nikdy sa neponúka sám** – nový disk USB sa len zapíše do denníka. Jediný začiatok je tlačidlo v Nastaveniach →
//!    Systém ([`Automat::z_nastaveni`], len od človeka – brána človeka, Hýfa nič nespustí).
//! 2. **Výpis obsahu cieľa – len čítanie** (`kluc_vypis`, [`super::vypis`]): čo je na disku (oddiely, druhy, súbory),
//!    predvolené **Zrušiť**.
//! 3. **Potvrdenie 4 náhodnými číslicami** na ovládači (`kluc_kod`): kód je na TV, číslice sa zadávajú tlačidlami
//!    0–9; jediné tlačidlo panelu je Zrušiť. Tri zlé kódy = koniec. Robot (Hýfa) číslice nezadá.
//! 4. **Odpočet 10 s** (`kluc_odpocet`) – Zrušiť ešte stále nič nezapísal.
//! 5. Až potom prvý zápis: šetrné overenie (zapisovateľnosť, rýchlosť, falošná kapacita – obsah sa vráti) a hneď klon
//!    so spätným čítaním. **Pred potvrdením kódom ani bajt zápisu** (do H476 „Overiť disk“ zapisoval skôr).
//! 6. **Zmena diskov počas otázok = koniec bez zápisu; vytiahnutie alebo výmena cieľa počas zápisu = stop** (disk
//!    ostane neplatný – sektor 0 nulový). Výmenu za rovnaký model odhalí aj odtlačok ([`super::vypis::odtlacok`]).
//!
//! Automat je čistý (čas a náhoda zvonka) – skúšky bez vlákien a diskov.

use super::vypis::{self, Vypis};
use super::{Disk, Faza, Overenie, Pauza, SEKTOR, Vylucenie, Vysledok, gb, nevhodny, odhad_s};
use crate::otazka::Otazka;
use std::time::{Duration, Instant};

/// Otázka bez odpovede sa po tomto čase zavrie.
pub const LEHOTA_OTAZKY: Duration = Duration::from_secs(10 * 60);
/// Výsledok (hotovo, chyba) ostane na obrazovke najviac toľko.
pub const LEHOTA_VYSLEDKU: Duration = Duration::from_secs(30 * 60);
/// **H477:** odpočet po správnom kóde pred prvým zápisom.
pub const ODPOCET: Duration = Duration::from_secs(10);
/// **H477:** počet číslic potvrdzovacieho kódu.
pub const CISLIC_KODU: usize = 4;
/// **H477:** po toľkých zlých kódoch sa otázka zavrie.
pub const NAJVIAC_ZLYCH: u32 = 3;
/// Predpona odpovede s číslicou (`cislica0` … `cislica9`).
pub const VOLBA_CISLICA: &str = "cislica";
/// Otázka sa Domovu zopakuje (napr. po obnove Domova poistkou) …
const OPAKOVANIE: Duration = Duration::from_secs(15);
/// … priebeh najčastejšie raz za …
const PRIEBEH_KAZDYCH: Duration = Duration::from_secs(2);
/// … odpočet raz za sekundu (s rezervou na nepresné prebudenie slučky).
const ODPOCET_KAZDYCH: Duration = Duration::from_millis(900);

/// Správa vlákna klonu.
#[derive(Debug, Clone, PartialEq)]
pub enum Sprava {
    Priebeh {
        faza: Faza,
        promile: u16,
        teplota: Option<f64>,
        pauza: Option<Pauza>,
    },
    /// šetrné overenie hotové: (overenie, bajtov údajov zdroja) alebo chyba
    Overene(Result<(Overenie, u64), String>),
    /// klon hotový (trvanie s) alebo chyba
    Hotovo(Result<(Vysledok, u64), String>),
}

/// Príkaz pre vlákno klonu (vykoná ho proces 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Prikaz {
    Overit(Disk),
    Klonovat(Disk),
    Zrus,
}

/// Výstup automatu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Vystup {
    /// riadok pre Domov (`OTAZKA …`, `OTAZKA_ZAVRI …`)
    Domovu(String),
    /// riadok denníka a zberaču (`KLON …`) – len štruktúra, nikdy mená súborov
    Dennik(String),
    Prikaz(Prikaz),
}

/// Na čo krabička spúšťa: karta (01, RPi) alebo USB kľúč (02) – texty na konci.
pub fn nosic(spustaci: Option<&str>) -> &'static str {
    if spustaci.is_some_and(|s| s.trim_start_matches("/dev/").starts_with("sd")) { "kluc" } else { "karta" }
}

#[derive(Debug, Clone)]
enum Stav {
    Nic,
    /// výpis obsahu cieľa (len čítanie)
    Vypis {
        disk: Disk,
    },
    /// potvrdenie náhodným kódom
    Kod {
        disk: Disk,
        kod: [u8; CISLIC_KODU],
        zadane: Vec<u8>,
        zlych: u32,
    },
    /// odpočet pred prvým zápisom
    Odpocet {
        disk: Disk,
        koniec: Instant,
    },
    Overuje {
        disk: Disk,
        promile: u16,
    },
    Kopiruje {
        disk: Disk,
        promile: u16,
        faza: Faza,
        teplota: Option<f64>,
        pauza: Option<Pauza>,
        od: Instant,
    },
    Koniec,
}

impl Stav {
    fn disk(&self) -> Option<&Disk> {
        match self {
            Stav::Vypis { disk, .. }
            | Stav::Kod { disk, .. }
            | Stav::Odpocet { disk, .. }
            | Stav::Overuje { disk, .. }
            | Stav::Kopiruje { disk, .. } => Some(disk),
            Stav::Nic | Stav::Koniec => None,
        }
    }
}

/// Automat klonu v procese 1 – čistý, čas a náhoda zvonka.
#[derive(Debug)]
pub struct Automat {
    stav: Stav,
    id: u64,
    /// otázka na obrazovke a kedy odišla
    otazka: Option<(Otazka, Instant)>,
    /// od kedy čaká otázka alebo výsledok
    od: Instant,
    /// mená diskov z posledného prehľadu
    zname: Option<Vec<String>>,
    spustaci: Option<String>,
    /// stav generátora náhodných číslic (xorshift64)
    nahoda: u64,
}

impl Automat {
    pub fn novy(spustaci: Option<&str>, teraz: Instant) -> Automat {
        Automat {
            stav: Stav::Nic,
            id: 0,
            otazka: None,
            od: teraz,
            zname: None,
            spustaci: spustaci.map(|s| s.trim_start_matches("/dev/").to_string()),
            nahoda: 0x2545_F491_4F6C_DD1D,
        }
    }

    /// Semeno náhodných číslic kódu (proces 1: čas a číslo procesu).
    pub fn so_semenom(mut self, s: u64) -> Automat {
        self.nahoda = s | 1;
        self
    }

    fn novy_kod(&mut self) -> [u8; CISLIC_KODU] {
        let mut k = [0u8; CISLIC_KODU];
        for c in &mut k {
            self.nahoda ^= self.nahoda << 13;
            self.nahoda ^= self.nahoda >> 7;
            self.nahoda ^= self.nahoda << 17;
            *c = (self.nahoda % 10) as u8;
        }
        k
    }

    /// Je klon v behu (otázka, overenie, kopírovanie, výsledok na obrazovke)? Vtedy je to činnosť človeka.
    pub fn aktivny(&self) -> bool {
        !matches!(self.stav, Stav::Nic)
    }

    /// Zapisuje sa / overuje sa disk – aktualizácia nesmie sťahovať ani reštartovať.
    pub fn pracuje(&self) -> bool {
        matches!(self.stav, Stav::Overuje { .. } | Stav::Kopiruje { .. })
    }

    pub fn spustaci(&self) -> Option<&str> {
        self.spustaci.as_deref()
    }

    fn otazka(&mut self, o: Otazka, teraz: Instant, v: &mut Vec<Vystup>) {
        v.push(Vystup::Domovu(o.riadok()));
        self.otazka = Some((o, teraz));
    }

    fn nova_otazka(&mut self, druh: &'static str) -> Otazka {
        self.id += 1;
        Otazka::nova(self.id, druh)
    }

    fn zavri(&mut self, teraz: Instant, v: &mut Vec<Vystup>) {
        if let Some((o, _)) = self.otazka.take() {
            v.push(Vystup::Domovu(crate::otazka::riadok_zavri(o.id)));
        }
        self.stav = Stav::Nic;
        self.od = teraz;
    }

    fn koniec(&mut self, o: Otazka, teraz: Instant, v: &mut Vec<Vystup>) {
        self.stav = Stav::Koniec;
        self.od = teraz;
        self.otazka(o, teraz, v);
    }

    fn otazka_kodu(&mut self, disk: &Disk, kod: &[u8], zadane: usize, zlych: u32) -> Otazka {
        let kod: String = kod.iter().map(|c| char::from(b'0' + c)).collect();
        self.nova_otazka("kluc_kod")
            .s("model", &disk.popis)
            .s("bajtov", disk.bajtov)
            .s("kod", kod)
            .s("zadane", zadane)
            .s("zlych", zlych)
            .s("cislice", 1)
    }

    /// Prehľad diskov po udalosti jadra (pripojenie, odpojenie). **H477:** nový disk sa nikdy neponúka – len riadok
    /// denníka; počas otázok každá zmena diskov otázku zavrie bez zápisu, počas zápisu vytiahnutie cieľa = stop.
    pub fn disky(&mut self, d: Vec<(Disk, Result<(), Vylucenie>)>, teraz: Instant) -> Vec<Vystup> {
        let mut v = Vec::new();
        let mena: Vec<String> = d.iter().map(|(x, _)| x.meno.clone()).collect();
        let Some(zname) = self.zname.replace(mena.clone()) else {
            return v;
        };
        let ciel_tu =
            |c: &Disk| d.iter().any(|(x, _)| x.meno == c.meno && x.bajtov == c.bajtov && x.popis == c.popis);
        if let Some(disk) = self.stav.disk().cloned() {
            let zmena = zname != mena;
            if self.pracuje() && !ciel_tu(&disk) {
                v.push(Vystup::Dennik(format!(
                    "KLON odpojený alebo vymenený disk {} – zápis zastavený, disk je neplatný",
                    disk.meno
                )));
                v.push(Vystup::Prikaz(Prikaz::Zrus));
                let o = self.nova_otazka("klon_chyba").s("dovod", "odpojeny");
                self.koniec(o, teraz, &mut v);
            } else if !self.pracuje() && (zmena || !ciel_tu(&disk)) {
                v.push(Vystup::Dennik(format!(
                    "KLON zmena pripojených diskov počas otázky ({} → {}) – zavreté, nič sa nezapísalo",
                    zname.len(),
                    mena.len()
                )));
                let o = self.nova_otazka("klon_chyba").s("dovod", "zmena");
                self.koniec(o, teraz, &mut v);
            }
        }
        for (disk, posudok) in d {
            if zname.contains(&disk.meno) {
                continue;
            }
            v.push(Vystup::Dennik(format!(
                "KLON nový disk {} {} – {} (nový kľúč len tlačidlom v Nastaveniach → Systém)",
                disk.meno,
                gb(disk.bajtov),
                match posudok {
                    Ok(()) => "mohol by byť cieľ",
                    Err(e) => e.slovo(),
                }
            )));
        }
        v
    }

    /// **Tlačidlo „Vyrobiť nový kľúč ORCHIDEA“** v Nastaveniach → Systém. `d` = čerstvý prehľad diskov s posudkom,
    /// `vypis` = výpis obsahu jediného vhodného disku (len čítanie; `None` = nedal sa prečítať). Ponuka vznikne,
    /// len keď je vhodný **práve jeden** disk. `od_cloveka` = žiadosť prešla bránou človeka.
    pub fn z_nastaveni(
        &mut self,
        d: Vec<(Disk, Result<(), Vylucenie>)>,
        vypis: Option<Vypis>,
        od_cloveka: bool,
        teraz: Instant,
    ) -> Vec<Vystup> {
        let mut v = Vec::new();
        if !od_cloveka {
            v.push(Vystup::Dennik("KLON žiadosť z Nastavení bez klávesu človeka (robot?) – zahodená".into()));
            return v;
        }
        if !matches!(self.stav, Stav::Nic) {
            v.push(Vystup::Dennik(
                "KLON žiadosť z Nastavení – nový kľúč sa už vyrába alebo čaká na odpoveď".into(),
            ));
            return v;
        }
        self.zname = Some(d.iter().map(|(x, _)| x.meno.clone()).collect());
        let mut vhodne: Vec<Disk> = d.into_iter().filter(|(_, p)| p.is_ok()).map(|(x, _)| x).collect();
        let dovod = match (self.spustaci.is_some(), vhodne.len(), &vypis) {
            (false, _, _) => Some("spustaci"),
            (true, 0, _) => Some("ziadny"),
            (true, 1, None) => Some("necitatelny"),
            (true, 1, Some(_)) => None,
            (true, _, _) => Some("viac"),
        };
        if let Some(dovod) = dovod {
            v.push(Vystup::Dennik(format!(
                "KLON žiadosť z Nastavení – nič sa neponúka ({dovod}, vhodných diskov {})",
                vhodne.len()
            )));
            let o = self.nova_otazka("klon_ziadny").s("dovod", dovod);
            self.koniec(o, teraz, &mut v);
            return v;
        }
        let (Some(mut disk), Some(vypis)) = (vhodne.pop(), vypis) else { return v };
        disk.odtlacok = Some(vypis.odtlacok);
        v.push(Vystup::Dennik(format!(
            "KLON žiadosť z Nastavení – disk {} {} ({}), výpis len čítaním: {}",
            disk.meno,
            gb(disk.bajtov),
            if disk.popis.is_empty() { "bez mena" } else { &disk.popis },
            vypis.riadok_dennika()
        )));
        let o = self
            .nova_otazka("kluc_vypis")
            .s("model", &disk.popis)
            .s("bajtov", disk.bajtov)
            .s("nosic", nosic(self.spustaci.as_deref()));
        let o = vypis::do_otazky(o, &vypis);
        self.stav = Stav::Vypis { disk };
        self.od = teraz;
        self.otazka(o, teraz, &mut v);
        v
    }

    /// Odpoveď Domova. `od_cloveka` = prešla bránou človeka (Hýfa nič nespustí ani nezadá číslicu).
    pub fn odpoved(&mut self, id: u64, volba: &str, od_cloveka: bool, teraz: Instant) -> Vec<Vystup> {
        let mut v = Vec::new();
        if self.otazka.as_ref().is_none_or(|(o, _)| o.id != id) {
            return v;
        }
        let zrusit = matches!(volba, "nie" | "zrusit" | "zastavit" | "ok" | "zavri" | crate::otazka::SPAT);
        if !zrusit && !od_cloveka {
            v.push(Vystup::Dennik(format!("KLON odpoveď „{volba}“ bez klávesu človeka (robot?) – zahodená")));
            return v;
        }
        let cislica =
            volba.strip_prefix(VOLBA_CISLICA).and_then(|c| c.parse::<u8>().ok()).filter(|c| *c < 10);
        match (self.stav.clone(), volba) {
            (Stav::Vypis { disk, .. }, "pokracovat") => {
                let kod = self.novy_kod();
                v.push(Vystup::Dennik(format!(
                    "KLON výpis prečítaný – potvrdenie kódom pre disk {}",
                    disk.meno
                )));
                let o = self.otazka_kodu(&disk, &kod, 0, 0);
                self.stav = Stav::Kod { disk, kod, zadane: Vec::new(), zlych: 0 };
                self.od = teraz;
                self.otazka(o, teraz, &mut v);
            }
            (Stav::Kod { disk, kod, mut zadane, zlych }, _) if cislica.is_some() => {
                zadane.extend(cislica);
                if zadane.len() < CISLIC_KODU {
                    let o = self.otazka.as_ref().map(|(o, _)| o.id).unwrap_or(id);
                    let kod_t: String = kod.iter().map(|c| char::from(b'0' + c)).collect();
                    let n = Otazka::nova(o, "kluc_kod")
                        .s("model", &disk.popis)
                        .s("bajtov", disk.bajtov)
                        .s("kod", kod_t)
                        .s("zadane", zadane.len())
                        .s("zlych", zlych)
                        .s("cislice", 1);
                    self.stav = Stav::Kod { disk, kod, zadane, zlych };
                    self.otazka(n, teraz, &mut v);
                } else if zadane[..] == kod[..] {
                    v.push(Vystup::Dennik(format!(
                        "KLON potvrdené kódom – odpočet {} s pred prvým zápisom na {}",
                        ODPOCET.as_secs(),
                        disk.meno
                    )));
                    let o = self
                        .nova_otazka("kluc_odpocet")
                        .s("model", &disk.popis)
                        .s("bajtov", disk.bajtov)
                        .s("zostava", ODPOCET.as_secs());
                    self.stav = Stav::Odpocet { disk, koniec: teraz + ODPOCET };
                    self.od = teraz;
                    self.otazka(o, teraz, &mut v);
                } else if zlych + 1 >= NAJVIAC_ZLYCH {
                    v.push(Vystup::Dennik(format!(
                        "KLON {NAJVIAC_ZLYCH}× zlý kód – zavreté, disk {} sa nezmenil",
                        disk.meno
                    )));
                    self.zavri(teraz, &mut v);
                } else {
                    let kod = self.novy_kod();
                    v.push(Vystup::Dennik(format!("KLON zlý kód ({}. raz) – nový kód", zlych + 1)));
                    let o = self.otazka_kodu(&disk, &kod, 0, zlych + 1);
                    self.stav = Stav::Kod { disk, kod, zadane: Vec::new(), zlych: zlych + 1 };
                    self.otazka(o, teraz, &mut v);
                }
            }
            (Stav::Vypis { disk, .. } | Stav::Kod { disk, .. } | Stav::Odpocet { disk, .. }, _) if zrusit => {
                v.push(Vystup::Dennik(format!(
                    "KLON zrušené pred zápisom ({volba}) – disk {} sa nezmenil",
                    disk.meno
                )));
                self.zavri(teraz, &mut v);
            }
            (Stav::Overuje { .. }, "zrusit" | "zastavit" | crate::otazka::SPAT) => {
                v.push(Vystup::Prikaz(Prikaz::Zrus));
                v.push(Vystup::Dennik("KLON overenie zastavené človekom – obsah disku sa vracia".into()));
                self.zavri(teraz, &mut v);
            }
            (Stav::Kopiruje { .. }, "zastavit") => {
                v.push(Vystup::Prikaz(Prikaz::Zrus));
                v.push(Vystup::Dennik("KLON zastavený človekom – disk ostane neplatný".into()));
            }
            (Stav::Koniec, _) => self.zavri(teraz, &mut v),
            _ => {}
        }
        v
    }

    /// Správa vlákna.
    pub fn sprava(&mut self, s: Sprava, teraz: Instant) -> Vec<Vystup> {
        let mut v = Vec::new();
        match (self.stav.clone(), s) {
            (Stav::Overuje { disk, .. }, Sprava::Priebeh { promile, .. }) => {
                self.stav = Stav::Overuje { disk, promile };
            }
            (Stav::Overuje { disk, .. }, Sprava::Overene(Ok((o, potrebne)))) => {
                let dovod = nevhodny(&o, potrebne);
                v.push(Vystup::Dennik(format!(
                    "KLON overenie {}: kapacita {} (skutočná {}{}) zápis {:.1} MB/s čítanie {:.1} MB/s \
                     zapisovatelny={} zlych={} údajov {} – {}",
                    disk.meno,
                    gb(o.hlasena),
                    gb(o.skutocna),
                    if o.falosna { ", FALOŠNÁ" } else { "" },
                    o.zapis_mbs,
                    o.citanie_mbs,
                    o.zapis,
                    o.zlych,
                    gb(potrebne),
                    dovod.unwrap_or("vhodný – kopírujem")
                )));
                match dovod {
                    // H477: potvrdené už kódom – vhodný disk sa kopíruje hneď
                    None => {
                        v.push(Vystup::Prikaz(Prikaz::Klonovat(disk.clone())));
                        let o2 = self
                            .nova_otazka("klon_kopiruje")
                            .s("faza", Faza::Priprava.slovo())
                            .s("priebeh", 0)
                            .s("odhad_s", odhad_s(&o, potrebne));
                        self.stav = Stav::Kopiruje {
                            disk,
                            promile: 0,
                            faza: Faza::Priprava,
                            teplota: None,
                            pauza: None,
                            od: teraz,
                        };
                        self.od = teraz;
                        self.otazka(o2, teraz, &mut v);
                    }
                    Some(dovod) => {
                        let ot = self
                            .nova_otazka("klon_vysledok")
                            .s("model", &disk.popis)
                            .s("bajtov", o.hlasena)
                            .s("skutocne", o.skutocna)
                            .s("zapis", (o.zapis_mbs * 10.0).round() as u64)
                            .s("citanie", (o.citanie_mbs * 10.0).round() as u64)
                            .s("potrebne", potrebne)
                            .s("dovod", dovod);
                        self.koniec(ot, teraz, &mut v);
                    }
                }
            }
            (Stav::Overuje { disk, .. }, Sprava::Overene(Err(e))) => {
                v.push(Vystup::Dennik(format!("KLON overenie {} zlyhalo: {e}", disk.meno)));
                let o = self.nova_otazka("klon_chyba").s("dovod", "overenie").s("sprava", e);
                self.koniec(o, teraz, &mut v);
            }
            (
                Stav::Kopiruje { disk, od, pauza: predtym, .. },
                Sprava::Priebeh { faza, promile, teplota, pauza },
            ) => {
                if pauza != predtym {
                    v.push(Vystup::Dennik(match pauza {
                        Some(p) => format!(
                            "KLON pauza ({}) pri {:.0} %, teplota {}",
                            p.slovo(),
                            f64::from(promile) / 10.0,
                            teplota.map_or("?".into(), |t| format!("{t:.1} °C"))
                        ),
                        None => "KLON pokračuje po pauze".into(),
                    }));
                }
                self.stav = Stav::Kopiruje { disk, promile, faza, teplota, pauza, od };
            }
            (Stav::Kopiruje { disk, od, .. }, Sprava::Hotovo(Ok((r, trvanie_s)))) => {
                v.push(Vystup::Dennik(format!(
                    "KLON hotovo na {} ({}): {} súborov, {}, CRC-32 overené spätným čítaním (súčet {:08X}), \
                     oddiel 2 = {}, {} s{}",
                    disk.meno,
                    disk.popis,
                    r.suborov,
                    gb(r.bajtov),
                    r.sucet,
                    gb(u64::from(r.plan.p2.dlzka) * SEKTOR),
                    trvanie_s.max(teraz.duration_since(od).as_secs()),
                    if r.vynechane.is_empty() {
                        String::new()
                    } else {
                        format!(", vynechané poškodené: {}", r.vynechane.len())
                    }
                )));
                let o = self
                    .nova_otazka("klon_hotovo")
                    .s("suborov", r.suborov)
                    .s("bajtov", r.bajtov)
                    .s("vynechane", r.vynechane.len())
                    .s("nosic", nosic(self.spustaci.as_deref()));
                self.koniec(o, teraz, &mut v);
            }
            (Stav::Kopiruje { disk, .. }, Sprava::Hotovo(Err(e))) => {
                v.push(Vystup::Dennik(format!(
                    "KLON na {} sa nedokončil: {e} – disk je neplatný",
                    disk.meno
                )));
                let dovod =
                    if e.contains("prerušené") || e.contains("zrušené") { "zastaveny" } else { "zapis" };
                let o = self.nova_otazka("klon_chyba").s("dovod", dovod).s("sprava", e);
                self.koniec(o, teraz, &mut v);
            }
            _ => {}
        }
        v
    }

    /// Krok hlavnej slučky: koniec odpočtu (prvý zápis), lehoty, opakovanie otázky a priebeh pre Domov.
    /// `_domov_moze` sa už nepoužíva (H477: nič sa neponúka samo) – ostáva kvôli volaniu z hlavnej slučky.
    pub fn krok(&mut self, teraz: Instant, _domov_moze: bool) -> Vec<Vystup> {
        let mut v = Vec::new();
        if let Stav::Odpocet { disk, koniec } = self.stav.clone()
            && teraz >= koniec
        {
            v.push(Vystup::Dennik(format!(
                "KLON odpočet skončil – prvý zápis na {}: šetrné overenie, potom kópia",
                disk.meno
            )));
            v.push(Vystup::Prikaz(Prikaz::Overit(disk.clone())));
            let o = self
                .nova_otazka("klon_overuje")
                .s("model", &disk.popis)
                .s("bajtov", disk.bajtov)
                .s("priebeh", 0);
            self.stav = Stav::Overuje { disk, promile: 0 };
            self.od = teraz;
            self.otazka(o, teraz, &mut v);
            return v;
        }
        let caka_na_cloveka = matches!(self.stav, Stav::Vypis { .. } | Stav::Kod { .. });
        if caka_na_cloveka && teraz.duration_since(self.od) >= LEHOTA_OTAZKY {
            v.push(Vystup::Dennik("KLON otázka bez odpovede 10 min – zavretá, disk sa nezmenil".into()));
            self.zavri(teraz, &mut v);
            return v;
        }
        if matches!(self.stav, Stav::Koniec) && teraz.duration_since(self.od) >= LEHOTA_VYSLEDKU {
            self.zavri(teraz, &mut v);
            return v;
        }
        if let Some((stara, kedy)) = self.otazka.clone() {
            let nova = self.otazka_priebehu(&stara, teraz);
            let kazdych =
                if matches!(self.stav, Stav::Odpocet { .. }) { ODPOCET_KAZDYCH } else { PRIEBEH_KAZDYCH };
            match nova {
                Some(n) if n != stara && teraz.duration_since(kedy) >= kazdych => {
                    self.otazka(n, teraz, &mut v)
                }
                _ if teraz.duration_since(kedy) >= OPAKOVANIE => {
                    let o = nova.unwrap_or(stara);
                    self.otazka(o, teraz, &mut v);
                }
                _ => {}
            }
        }
        v
    }

    /// Otázka s aktuálnym priebehom (odpočet, overenie, kopírovanie) – to isté `id` a druh; inak `None`.
    fn otazka_priebehu(&self, stara: &Otazka, teraz: Instant) -> Option<Otazka> {
        let o = Otazka::nova(stara.id, stara.druh);
        match &self.stav {
            Stav::Odpocet { disk, koniec } => {
                let zostava = koniec.saturating_duration_since(teraz).as_millis().div_ceil(1000) as u64;
                Some(o.s("model", &disk.popis).s("bajtov", disk.bajtov).s("zostava", zostava))
            }
            Stav::Overuje { disk, promile } => {
                Some(o.s("model", &disk.popis).s("bajtov", disk.bajtov).s("priebeh", promile))
            }
            Stav::Kopiruje { promile, faza, teplota, pauza, od, .. } => {
                let ubehlo = teraz.duration_since(*od).as_secs();
                let p = u64::from((*promile).min(1000));
                let zostava = if p >= 20 { ubehlo * (1000 - p) / p } else { 0 };
                Some(
                    o.s("faza", faza.slovo())
                        .s("priebeh", p)
                        .s("zostava_s", zostava)
                        .s("teplota", teplota.map_or("-".into(), |t| format!("{t:.0}")))
                        .s("pauza", pauza.map_or("-", Pauza::slovo)),
                )
            }
            _ => None,
        }
    }

    /// Kedy sa má hlavná slučka prebudiť (odpočet, priebeh, opakovanie, lehoty).
    pub fn termin(&self, teraz: Instant) -> Option<Instant> {
        match self.stav {
            Stav::Nic => None,
            Stav::Odpocet { .. } => Some(teraz + Duration::from_secs(1)),
            Stav::Overuje { .. } | Stav::Kopiruje { .. } => Some(teraz + PRIEBEH_KAZDYCH),
            _ => Some(teraz + OPAKOVANIE),
        }
    }
}
