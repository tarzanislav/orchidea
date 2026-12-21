//! **H275 (A, 15. 12. 2026) – strážca siete.** 02 X96 Max Plus 15. 12. o 21:33:38 (tretie otvorenie zvuku filmu za
//! 96 s): sieť prestala fungovať pre zberač aj pre Domov (S3 len z pamäte, film sa nespustil), obraz a ovládač žili,
//! strážny časovač nereštartoval (hlavná slučka KLÍČA žila) – vlastník vytiahol napájanie a záznamník pádov sa stratil.
//! [H] Najpravdepodobnejšie zaseknutý príjem ovládača Ethernetu stmmac: kruh RX ostane bez bufferov, keď ich jadro pri
//! nedostatku pamäte nedoplní, karta potom nedá prerušenie a ovládač už nikdy nepríde – v jadre 6.18.64 oprava nie je
//! (správa H275).
//!
//! Strážca vzorkuje sieť každých [`KROK_S`] s (spojenie, počty paketov, posledná odpoveď zberača, film) a čistý automat
//! [`Strazca::krok`] rozhodne: zberač bez odozvy aspoň 10 min **a** príjem stojí aspoň 5 min (v domácej sieti stále
//! chodia vysielania ARP, IPv6, mDNS) alebo odosielanie stojí 15 min → najprv sonda brány (otázka DNS – odpovie brána,
//! sieť žije a len počítač so zberačom je vypnutý), potom oprava (rozhranie dole a hore – ovládač nanovo pripraví kruh
//! RX ako pri vlastnom resete) a až keď ani tá do 3 min nepomôže, riadený reštart (H196) s dôkazom v záznamníku pádov
//! (`/dev/pmsg0`, teplý reštart – záznamník prežije). Najviac jeden reštart strážcom za 6 h (`MERANIA/RESTARTY.TXT`),
//! nikdy počas filmu, nikdy bez spojenia (vytiahnutý kábel rieši R170) a len keď sieť v tomto štarte už fungovala
//! (zberač aspoň raz odpovedal) – vypnutý router alebo počítač tak reštarty dookola nespôsobí.
//!
//! **H308 (Hýfa – strážca siete krabičky):** strážca najprv určí **príčinu** ([`Pricina`]: kábel/linka, adresa
//! z DHCP, nedostupný zberač, zaseknutý príjem) a opravuje **postupne** ([`Stupen`]): rozhranie dole a hore (adaptér
//! znova zapne) → obnova DHCP (overenie prenájmu) → reštart siete (rozhranie dole, 5 s, hore a DHCP odznova) → až
//! keď nič iné nepomohlo, riadený reštart krabičky – nikdy počas filmu, nikdy pri príčine „kábel“ alebo „adresa
//! z DHCP“ (router – reštart krabičky nepomôže) a najviac raz za 30 min (H347: zrušené – 24 h aj s Hýfou) pri zapnutej
//! Hýfe, inak raz za 6 h. Každý krok je riadok `STAV_SIETE`/`STRAZCA_SIETE … pricina=… stupen=…`.
//!
//! **H347 (vlastník 21. 12.: „krabička sa nesmie reštartovať zakaždým, keď niečo zlyhá“; „najprv sa overí, či funguje
//! samotný adaptér, a potom konektivita“; chyba siete je len výpadok internetu alebo odpojený kábel):**
//! - `pricina=kabel` len pri skutočnej strate spojenia (`carrier` = 0), ktorú nespôsobila krabička sama (prepnutie
//!   rýchlosti, vypnutie EEE, oprava – [`Vzorka::vlastna_zmena`]);
//! - pri kábli, adrese z DHCP (router), zberači (server) nič nereštartuje – len hlási; pri adrese len obnova DHCP;
//! - oprava adaptéra (rozhranie dole a hore) najviac [`NAJVIAC_OPRAV_ADAPTERA`]× za [`OKNO_OPRAV_ADAPTERA_S`];
//! - reštart krabičky **len pri potvrdenej chybe adaptéra** (príjem stojí, brána neodpovedá, opravy nepomohli),
//!   **nikdy počas filmu** (čaká na koniec – H343 „najviac 10 min“ zrušené) a najviac raz za 24 h
//!   ([`ODSTUP_RESTARTOV_S`], aj s Hýfou).

/// Ako často sa sieť vzorkuje (s).
pub const KROK_S: u64 = 15;
/// Zberač bez odozvy aspoň takto dlho (s) – prvá podmienka zaseknutej siete.
pub const ZBERAC_BEZ_ODOZVY_S: f64 = 600.0;
/// Počet prijatých paketov sa nezmenil aspoň takto dlho (s).
pub const RX_STOJI_S: f64 = 300.0;
/// Počet odoslaných paketov sa nezmenil aspoň takto dlho (s) – zberač skúša znova najneskôr o 10 min a hľadanie na
/// `ff02::1` vždy odošle paket, takže stojace odosielanie znamená zaseknutý vysielač.
pub const TX_STOJI_S: f64 = 900.0;
/// Najskôr takto dlho po štarte (s).
pub const NAJSKOR_PO_STARTE_S: f64 = 600.0;
/// Sonda brány – výsledok najneskôr po tomto čase (s), inak „neodpovedala“.
pub const SONDA_NAJVIAC_S: f64 = 30.0;
/// Po oprave (rozhranie dole a hore) sa toľko (s) čaká na príjem alebo odpoveď zberača.
pub const PO_OPRAVE_S: f64 = 180.0;
/// Súhrn počas podozrivej siete najviac raz za toľko (s).
pub const SUHRN_KAZDYCH_S: f64 = 600.0;
/// Reštart strážcom siete najviac raz za 24 h (podľa riadkov so [`ZNACKA_RESTARTU`] v `MERANIA/RESTARTY.TXT`).
/// **H347:** predtým 6 h (s Hýfou 30 min) – vlastník 21. 12.: krabička sa nesmie reštartovať zakaždým, keď niečo
/// zlyhá; platí aj s Hýfou.
pub const ODSTUP_RESTARTOV_S: u64 = 24 * 3600;
/// **H347:** oprava adaptéra (rozhranie dole a hore – stupeň 1 a 3) najviac toľkokrát za [`OKNO_OPRAV_ADAPTERA_S`].
pub const NAJVIAC_OPRAV_ADAPTERA: usize = 2;
/// **H347:** okno pre [`NAJVIAC_OPRAV_ADAPTERA`] (s).
pub const OKNO_OPRAV_ADAPTERA_S: f64 = 24.0 * 3600.0;
/// **H308:** sieť fungovala (adresa z DHCP bola), kábel je, ale adresa nie je aspoň toľko (s) → oprava.
pub const BEZ_ADRESY_S: f64 = 300.0;
/// Odmietnutý alebo nevykonaný reštart – strážca sa znova pozrie až po tomto čase (s).
pub const ZNOVA_PO_ODMIETNUTI_S: f64 = 1800.0;
/// Hodiny pred týmto časom (sekundy od 1. 1. 1970 – 1. 12. 2025) nie sú nastavené zo siete (ako H198).
pub const PLATNE_HODINY_OD: u64 = 1_764_547_200;
/// Značka dôvodu riadeného reštartu v `RESTARTY.TXT` – podľa nej sa hľadá posledný reštart strážcu.
pub const ZNACKA_RESTARTU: &str = "strážca siete (H275)";
/// Prvý riadok dôkazu v záznamníku pádov.
pub const ZACIATOK: &str = "STRAZCA_SIETE zaciatok";
/// Posledný riadok dôkazu v záznamníku pádov.
pub const KONIEC: &str = "STRAZCA_SIETE koniec";
/// Predpona riadkov dôkazu medzi [`ZACIATOK`] a [`KONIEC`].
pub const RIADOK: &str = "SIET| ";
/// Riadok tesne pred riadeným reštartom (výklad predošlého štartu, R238).
pub const ZNACKA_PRED_RESTARTOM: &str = "STRAZCA_SIETE restart";
/// Najdlhší text riadku dôkazu (znaky) – záznamník pádov po štarte orezáva riadky na 200 znakov (R216).
pub const NAJDLHSI: usize = 180;

/// Jedna vzorka siete (časy v sekundách od štartu jadra).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vzorka {
    pub cas_s: f64,
    /// Rozhranie zapnuté (IFF_UP) a čip siete neuspal správca systému (R170/R191).
    pub siet_bdie: bool,
    /// Kábel so spojením (`carrier` = 1).
    pub spojenie: bool,
    pub rx: u64,
    pub tx: u64,
    /// Posledná odpoveď zberača (`None` – v tomto štarte ešte nebola).
    pub zberac_ok_s: Option<f64>,
    /// Od kedy zberač neodpovedá (prvé zlyhanie po poslednej odpovedi; `None` – nezlyháva).
    pub zberac_chyba_od_s: Option<f64>,
    /// Beží film alebo hybrid – reštart počká.
    pub aktivita: bool,
    /// **H308:** krabička má adresu z DHCP (platný prenájom).
    pub adresa: bool,
    /// **H347:** krabička sama zmenila linku pred menej ako minútou (rýchlosť, EEE, periférie) – strata spojenia vtedy
    /// nie je „kábel“.
    pub vlastna_zmena: bool,
}

/// Čo má urobiť vykonávateľ (vlákno strážcu).
#[derive(Debug, Clone, PartialEq)]
pub enum Cin {
    Nic,
    /// Riadok len do denníka (záznamník pádov, konzola) – súhrn počas podozrivej siete.
    Suhrn(String),
    /// Riadok do denníka aj zberaču.
    Hlasenie(String),
    /// Sonda brány; výsledok vráť cez [`Strazca::sonda`].
    Sonda,
    /// Dôkaz do záznamníka pádov a oprava (rozhranie dole a hore); text = dôvod.
    Oprav(String),
    /// **H308:** 2. stupeň – obnova DHCP (overenie prenájmu); text = dôvod.
    ObnovDhcp(String),
    /// **H308:** 3. stupeň – reštart siete (rozhranie dole, 5 s, hore, DHCP odznova); text = dôvod.
    RestartSiete(String),
    /// Sieť po oprave znova funguje; text = riadok pre denník aj zberač.
    Obnovena(String),
    /// Dôkaz do záznamníka pádov a riadený reštart (ak ho dovolí [`smie_restart`]); text = dôvod.
    Restart(String),
}

/// **H308:** príčina výpadku siete krabičky.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pricina {
    /// kábel alebo linka bez spojenia (`carrier` = 0), ktorú nespôsobila krabička sama – len hlásenie (H347)
    Kabel,
    /// spojenie je, adresa z DHCP nie (router, server DHCP)
    Adresa,
    /// brána odpovedá, len zberač nie (počítač vypnutý) – bez zásahu
    Zberac,
    /// príjem alebo odosielanie stojí a brána neodpovedá (zaseknutý ovládač – H275)
    Linka,
}

impl Pricina {
    pub fn kod(self) -> &'static str {
        match self {
            Pricina::Kabel => "kabel",
            Pricina::Adresa => "adresa_dhcp",
            Pricina::Zberac => "zberac",
            Pricina::Linka => "linka_prijem",
        }
    }
}

/// **H308:** stupeň opravy (rebríček – ďalší až keď predošlý do [`PO_OPRAVE_S`] nepomohol).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stupen {
    Rozhranie = 1,
    Dhcp = 2,
    Siet = 3,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Faza {
    Dobre,
    Sonda {
        od_s: f64,
    },
    /// Po oprave – `prvy_rx`: počet prijatých paketov pri prvej vzorke so spojením po oprave (ovládač ho pri
    /// otvorení môže vynulovať, preto sa neporovnáva s hodnotou pred opravou).
    PoOprave {
        od_s: f64,
        prvy_rx: Option<u64>,
        stupen: Stupen,
    },
    Restart {
        od_s: f64,
        prvy_rx: Option<u64>,
    },
    Vykonany {
        od_s: f64,
    },
}

/// Čistý automat strážcu siete – skúša sa na každom systéme.
#[derive(Debug, Clone)]
pub struct Strazca {
    /// Sieť v tomto štarte už fungovala (zberač aspoň raz odpovedal).
    fungovala: bool,
    /// (posledná hodnota, kedy sa naposledy zmenila alebo kedy začalo spojenie)
    rx: Option<(u64, f64)>,
    tx: Option<(u64, f64)>,
    faza: Faza,
    dovod: String,
    posledny_suhrn_s: Option<f64>,
    blokovane_do_s: f64,
    /// **H347:** časy opráv adaptéra (rozhranie dole a hore) – najviac [`NAJVIAC_OPRAV_ADAPTERA`] za
    /// [`OKNO_OPRAV_ADAPTERA_S`]
    opravy_adaptera: Vec<f64>,
    oprav: u32,
    /// H308: príčina posledného zásahu
    pricina: Pricina,
    /// H308: od kedy je spojenie bez adresy z DHCP (po tom, čo adresa už bola)
    bez_adresy_od_s: Option<f64>,
    mala_adresu: bool,
    /// H308: kábel bez spojenia ohlásený (raz za výpadok)
    kabel_hlaseny: bool,
}

impl Default for Strazca {
    fn default() -> Self {
        Strazca::novy()
    }
}

/// Sleduje zmenu počítadla počas spojenia; bez spojenia sa zabudne (po spojení sa meria odznova).
fn sleduj(stav: &mut Option<(u64, f64)>, linka: bool, hodnota: u64, cas_s: f64) {
    if !linka {
        *stav = None;
        return;
    }
    match stav {
        Some((h, _)) if *h == hodnota => {}
        _ => *stav = Some((hodnota, cas_s)),
    }
}

fn minut(s: f64) -> String {
    format!("{:.0} min", s / 60.0)
}

impl Strazca {
    pub fn novy() -> Strazca {
        Strazca {
            fungovala: false,
            rx: None,
            tx: None,
            faza: Faza::Dobre,
            dovod: String::new(),
            posledny_suhrn_s: None,
            blokovane_do_s: 0.0,
            opravy_adaptera: Vec::new(),
            oprav: 0,
            pricina: Pricina::Linka,
            bez_adresy_od_s: None,
            mala_adresu: false,
            kabel_hlaseny: false,
        }
    }

    /// **H347:** smie ešte opraviť adaptér (rozhranie dole a hore)? Najviac [`NAJVIAC_OPRAV_ADAPTERA`] za
    /// [`OKNO_OPRAV_ADAPTERA_S`].
    fn smie_opravit_adapter(&mut self, cas_s: f64) -> bool {
        self.opravy_adaptera.retain(|t| cas_s - t < OKNO_OPRAV_ADAPTERA_S);
        self.opravy_adaptera.len() < NAJVIAC_OPRAV_ADAPTERA
    }

    fn stoji(&self, cas_s: f64) -> (f64, f64) {
        (self.rx.map_or(0.0, |(_, t)| cas_s - t), self.tx.map_or(0.0, |(_, t)| cas_s - t))
    }

    /// Jeden riadok stavu pre dôkaz a súhrny.
    pub fn popis(&self, v: &Vzorka) -> String {
        let (rx, tx) = self.stoji(v.cas_s);
        format!(
            "fáza {} · príjem stojí {rx:.0} s · odosielanie stojí {tx:.0} s · zberač {} · opráv {} · adresa {} · \
             príčina {}",
            match self.faza {
                Faza::Dobre => "dobre",
                Faza::Sonda { .. } => "sonda",
                Faza::PoOprave { stupen: Stupen::Rozhranie, .. } => "po oprave (rozhranie)",
                Faza::PoOprave { stupen: Stupen::Dhcp, .. } => "po oprave (DHCP)",
                Faza::PoOprave { stupen: Stupen::Siet, .. } => "po oprave (reštart siete)",
                Faza::Restart { .. } => "reštart",
                Faza::Vykonany { .. } => "reštart odovzdaný",
            },
            match (v.zberac_chyba_od_s, v.zberac_ok_s) {
                (Some(t), _) => format!("bez odozvy {:.0} s", v.cas_s - t),
                (None, Some(t)) => format!("odpovedal pred {:.0} s", v.cas_s - t),
                (None, None) => "v tomto štarte ešte neodpovedal".into(),
            },
            self.oprav,
            if v.adresa { "áno" } else { "nie" },
            self.pricina.kod()
        )
    }

    fn suhrn(&mut self, cas_s: f64, text: String) -> Cin {
        if self.posledny_suhrn_s.is_some_and(|t| cas_s - t < SUHRN_KAZDYCH_S) {
            return Cin::Nic;
        }
        self.posledny_suhrn_s = Some(cas_s);
        Cin::Suhrn(text)
    }

    /// Vzorka → čo robiť. Volá sa každých [`KROK_S`] s.
    pub fn krok(&mut self, v: &Vzorka) -> Cin {
        if v.zberac_ok_s.is_some() {
            self.fungovala = true;
        }
        let linka = v.siet_bdie && v.spojenie;
        sleduj(&mut self.rx, linka, v.rx, v.cas_s);
        sleduj(&mut self.tx, linka, v.tx, v.cas_s);
        if v.adresa {
            self.mala_adresu = true;
            self.bez_adresy_od_s = None;
        } else if linka && self.mala_adresu {
            self.bez_adresy_od_s.get_or_insert(v.cas_s);
        } else {
            self.bez_adresy_od_s = None;
        }
        match self.faza {
            Faza::Dobre => self.dobre(v, linka),
            Faza::Sonda { od_s } if v.cas_s - od_s >= SONDA_NAJVIAC_S => self.sonda(false, v.cas_s),
            Faza::Sonda { .. } => Cin::Nic,
            Faza::PoOprave { od_s, prvy_rx, stupen } => {
                if let Some(c) = self.obnova(v, linka, od_s, prvy_rx) {
                    return c;
                }
                let prvy_rx = if linka && prvy_rx.is_none() { Some(v.rx) } else { prvy_rx };
                self.faza = Faza::PoOprave { od_s, prvy_rx, stupen };
                if v.cas_s - od_s < PO_OPRAVE_S {
                    return Cin::Nic;
                }
                if !linka {
                    // oprava vrátila rozhranie bez spojenia – kábel alebo čip siete; R170 ho skúša znova, reštart nie
                    self.faza = Faza::Dobre;
                    self.blokovane_do_s = v.cas_s + ZNOVA_PO_ODMIETNUTI_S;
                    self.pricina = Pricina::Kabel;
                    return Cin::Hlasenie(format!(
                        "STRAZCA_SIETE po oprave bez spojenia ({:.0} s) pricina=kabel – kábel alebo čip siete; reštart \
                         nie (H347)",
                        v.cas_s - od_s
                    ));
                }
                // H308: rebríček – ďalší stupeň, až potom reštart krabičky. H347: pri adrese z DHCP (router) len
                // obnova DHCP; reštart siete (adaptér dole a hore) len kým to dovolí strop opráv adaptéra
                let dalsi = match stupen {
                    Stupen::Rozhranie => Some(Stupen::Dhcp),
                    Stupen::Dhcp if self.pricina == Pricina::Adresa => None,
                    Stupen::Dhcp if self.smie_opravit_adapter(v.cas_s) => Some(Stupen::Siet),
                    Stupen::Dhcp | Stupen::Siet => None,
                };
                self.dovod =
                    format!("{} · stupeň {} nepomohol za {:.0} s", self.dovod, stupen as u8, v.cas_s - od_s);
                if let Some(d) = dalsi {
                    self.faza = Faza::PoOprave { od_s: v.cas_s, prvy_rx: None, stupen: d };
                    self.oprav += 1;
                    if d == Stupen::Siet {
                        self.opravy_adaptera.push(v.cas_s);
                    }
                    let t = format!("{} · pricina={} stupen={}", self.dovod, self.pricina.kod(), d as u8);
                    return match d {
                        Stupen::Dhcp => Cin::ObnovDhcp(t),
                        _ => Cin::RestartSiete(t),
                    };
                }
                if self.pricina == Pricina::Adresa {
                    // router alebo server DHCP – reštart krabičky by nepomohol (a pri vypnutom routri by sa opakoval)
                    self.faza = Faza::Dobre;
                    self.blokovane_do_s = v.cas_s + ZNOVA_PO_ODMIETNUTI_S;
                    return Cin::Hlasenie(format!(
                        "STRAZCA_SIETE pricina=adresa_dhcp – obnova DHCP nepomohla ({}); reštart krabičky ani \
                         adaptéra nie (router alebo server DHCP), znova o {}",
                        self.dovod,
                        minut(ZNOVA_PO_ODMIETNUTI_S)
                    ));
                }
                self.dovod = format!("{} · nič iné nepomohlo", self.dovod);
                self.faza = Faza::Restart { od_s: v.cas_s, prvy_rx };
                self.restart_alebo_cakaj(v)
            }
            Faza::Restart { od_s, prvy_rx } => {
                if let Some(c) = self.obnova(v, linka, od_s, prvy_rx) {
                    return c;
                }
                if !linka {
                    self.faza = Faza::Dobre;
                    self.blokovane_do_s = v.cas_s + ZNOVA_PO_ODMIETNUTI_S;
                    return Cin::Hlasenie(
                        "STRAZCA_SIETE reštart zrušený – spojenie zmizlo (kábel); len hlásenie (H347)"
                            .to_string(),
                    );
                }
                let prvy_rx = prvy_rx.or(Some(v.rx));
                self.faza = Faza::Restart { od_s, prvy_rx };
                self.restart_alebo_cakaj(v)
            }
            Faza::Vykonany { od_s } if v.cas_s - od_s >= ZNOVA_PO_ODMIETNUTI_S => {
                self.faza = Faza::Dobre;
                self.blokovane_do_s = v.cas_s;
                Cin::Hlasenie(format!(
                    "STRAZCA_SIETE reštart sa do {} nevykonal – strážca sleduje sieť znova",
                    minut(v.cas_s - od_s)
                ))
            }
            Faza::Vykonany { .. } => Cin::Nic,
        }
    }

    fn dobre(&mut self, v: &Vzorka, linka: bool) -> Cin {
        // H308: kábel alebo linka bez spojenia – príčina do denníka (raz za výpadok); zásah nie. H347: len skutočná
        // strata spojenia – vlastnú zmenu linky (rýchlosť, EEE) krabička nehlási ako kábel
        if v.siet_bdie && !v.spojenie && v.vlastna_zmena {
            return Cin::Nic;
        }
        if v.siet_bdie && !v.spojenie && (self.fungovala || self.mala_adresu) {
            if !self.kabel_hlaseny {
                self.kabel_hlaseny = true;
                self.pricina = Pricina::Kabel;
                return Cin::Hlasenie(
                    "STRAZCA_SIETE pricina=kabel – kábel alebo linka bez spojenia; oprava ani reštart nie, len hlásenie \
                     (H347)"
                        .into(),
                );
            }
            return Cin::Nic;
        }
        if linka && self.kabel_hlaseny {
            self.kabel_hlaseny = false;
            return Cin::Hlasenie("STAV_SIETE pricina=kabel udalost=spojenie_znova (H308)".into());
        }
        if !self.fungovala || !linka || v.cas_s < NAJSKOR_PO_STARTE_S || v.cas_s < self.blokovane_do_s {
            return Cin::Nic;
        }
        // H308: spojenie je, adresa z DHCP nie (a predtým bola) – rebríček od rozhrania, reštart krabičky nie
        if let Some(od) = self.bez_adresy_od_s.filter(|od| v.cas_s - od >= BEZ_ADRESY_S) {
            // H347: router alebo server DHCP – len obnova DHCP (adaptér funguje: spojenie je, príjem beží)
            self.pricina = Pricina::Adresa;
            self.dovod = format!("bez adresy z DHCP {} pri spojení", minut(v.cas_s - od));
            self.faza = Faza::PoOprave { od_s: v.cas_s, prvy_rx: None, stupen: Stupen::Dhcp };
            self.oprav += 1;
            return Cin::ObnovDhcp(format!("{} · pricina=adresa_dhcp stupen=2", self.dovod));
        }
        let (rx_stoji, tx_stoji) = self.stoji(v.cas_s);
        let ticho = v.zberac_chyba_od_s.map_or(0.0, |t| (v.cas_s - t).max(0.0));
        let zberac = ticho >= ZBERAC_BEZ_ODOZVY_S;
        let prijem = rx_stoji >= RX_STOJI_S;
        let odosielanie = tx_stoji >= TX_STOJI_S;
        let opis = format!(
            "zberač bez odozvy {} · príjem stojí {rx_stoji:.0} s · odosielanie stojí {tx_stoji:.0} s",
            minut(ticho)
        );
        if zberac && (prijem || odosielanie) {
            // H347: najprv sonda (konektivita), potom adaptér – ani opakovaná porucha nejde rovno na reštart
            self.pricina = Pricina::Linka;
            self.dovod = opis;
            self.faza = Faza::Sonda { od_s: v.cas_s };
            return Cin::Sonda;
        }
        // samotný vypnutý počítač so zberačom nie je porucha siete – súhrn len pri stojacom príjme alebo odosielaní
        if prijem || odosielanie {
            return self.suhrn(v.cas_s, format!("STRAZCA_SIETE stav: {opis} – zatiaľ bez zásahu"));
        }
        Cin::Nic
    }

    /// Výsledok sondy brány (`odpovedala` – prišla odpoveď alebo aspoň rástol príjem).
    pub fn sonda(&mut self, odpovedala: bool, cas_s: f64) -> Cin {
        if !matches!(self.faza, Faza::Sonda { .. }) {
            return Cin::Nic;
        }
        if odpovedala {
            self.faza = Faza::Dobre;
            self.blokovane_do_s = cas_s + RX_STOJI_S;
            self.pricina = Pricina::Zberac;
            let t = format!(
                "STRAZCA_SIETE sonda: brána odpovedala pricina=zberac – príjem funguje, zberač je len nedostupný ({}); \
                 bez zásahu",
                self.dovod
            );
            return self.suhrn(cas_s, t);
        }
        self.oprav += 1;
        if !self.smie_opravit_adapter(cas_s) {
            // H347: strop opráv adaptéra – len obnova DHCP, potom (pri potvrdenej chybe) reštart v pokoji
            self.faza = Faza::PoOprave { od_s: cas_s, prvy_rx: None, stupen: Stupen::Dhcp };
            return Cin::ObnovDhcp(format!(
                "{} · brána neodpovedala · oprav adaptéra už {NAJVIAC_OPRAV_ADAPTERA} za 24 h · pricina=linka_prijem \
                 stupen=2",
                self.dovod
            ));
        }
        self.opravy_adaptera.push(cas_s);
        self.faza = Faza::PoOprave { od_s: cas_s, prvy_rx: None, stupen: Stupen::Rozhranie };
        Cin::Oprav(format!("{} · brána neodpovedala · pricina=linka_prijem stupen=1", self.dovod))
    }

    /// Reštart vykonávateľ neurobil (strop 6 h, strop H198) – strážca sa pozrie znova o [`ZNOVA_PO_ODMIETNUTI_S`].
    pub fn restart_odmietnuty(&mut self, cas_s: f64) {
        self.faza = Faza::Dobre;
        self.blokovane_do_s = cas_s + ZNOVA_PO_ODMIETNUTI_S;
    }

    fn obnova(&mut self, v: &Vzorka, linka: bool, od_s: f64, prvy_rx: Option<u64>) -> Option<Cin> {
        // H308: pri príčine „adresa z DHCP“ príjem beží stále (vysielania) a zberač odpovedá cez IPv6 miestnej
        // linky – obnova = adresa je späť
        let zberac = self.pricina != Pricina::Adresa && v.zberac_ok_s.is_some_and(|t| t > od_s);
        let prijem = if self.pricina == Pricina::Adresa {
            v.adresa
        } else {
            linka && prvy_rx.is_some_and(|r| r != v.rx)
        };
        if !(zberac || prijem) {
            return None;
        }
        self.faza = Faza::Dobre;
        self.posledny_suhrn_s = None;
        Some(Cin::Obnovena(format!(
            "STRAZCA_SIETE sieť znova funguje {:.0} s po oprave č. {} ({}) pricina={} – dôvod bol: {}",
            v.cas_s - od_s,
            self.oprav,
            if zberac {
                "zberač odpovedá"
            } else if self.pricina == Pricina::Adresa {
                "adresa z DHCP je späť"
            } else {
                "príjem znova beží"
            },
            self.pricina.kod(),
            self.dovod
        )))
    }

    /// Reštart krabičky – len pri potvrdenej chybe adaptéra (príčina „linka“) a **nikdy počas filmu** (H347: čaká na
    /// koniec filmu, akokoľvek dlho; H343 „najviac 10 min“ zrušené).
    fn restart_alebo_cakaj(&mut self, v: &Vzorka) -> Cin {
        if self.pricina != Pricina::Linka {
            self.faza = Faza::Dobre;
            self.blokovane_do_s = v.cas_s + ZNOVA_PO_ODMIETNUTI_S;
            return Cin::Hlasenie(format!(
                "STRAZCA_SIETE pricina={} – reštart krabičky nie, len hlásenie (H347): {}",
                self.pricina.kod(),
                self.dovod
            ));
        }
        if v.aktivita {
            let t = format!("STRAZCA_SIETE reštart čaká na koniec filmu – {}", self.dovod);
            return self.suhrn(v.cas_s, t);
        }
        self.faza = Faza::Vykonany { od_s: v.cas_s };
        Cin::Restart(self.dovod.clone())
    }
}

/// Čas posledného reštartu strážcu siete z `RESTARTY.TXT` (riadky `<sekundy> <dôvod>`) – posledný riadok so
/// [`ZNACKA_RESTARTU`] v poradí súboru (hodiny mohli byť pri zápise nenastavené).
pub fn posledny_restart_strazcu(restarty: &str) -> Option<u64> {
    restarty
        .lines()
        .filter(|r| r.contains(ZNACKA_RESTARTU))
        .filter_map(|r| r.split_whitespace().next()?.parse::<u64>().ok())
        .next_back()
}

/// Smie strážca reštartovať? Najviac raz za `odstup_s` ([`ODSTUP_RESTARTOV_S`] – H347: 24 h aj s Hýfou): s nastavenými
/// hodinami podľa času posledného reštartu, bez nich (alebo pri čase z nenastavených hodín) až po `odstup_s` behu
/// tohto štartu.
pub fn smie_restart(posledny_s: Option<u64>, teraz_s: u64, uptime_s: f64, odstup_s: u64) -> bool {
    let Some(p) = posledny_s else { return true };
    if teraz_s >= PLATNE_HODINY_OD && p >= PLATNE_HODINY_OD && p <= teraz_s {
        return teraz_s - p >= odstup_s;
    }
    uptime_s >= odstup_s as f64
}

/// Čas pre riadky záznamníka pádov (ako `linux::hlas`): `h:mm:ss` od štartu.
pub fn cas_pmsg(s: u64) -> String {
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// Text riadku záznamníka pádov za časom `[h:mm:ss] ` (iný riadok celý).
pub fn obsah_pmsg(r: &str) -> &str {
    match r.strip_prefix('[').and_then(|z| z.split_once("] ")) {
        Some((cas, text)) if cas.bytes().all(|b| b.is_ascii_digit() || b == b':') => text,
        _ => r,
    }
}

/// Riadok rozdelený na kúsky najviac `najviac` znakov (na hranici znakov UTF-8).
fn kusky(r: &str, najviac: usize) -> Vec<String> {
    let znaky: Vec<char> = r.chars().collect();
    znaky.chunks(najviac.max(1)).map(|k| k.iter().collect()).collect()
}

/// Položky `k=v` zbalené do riadkov najviac [`NAJDLHSI`] znakov, každý s predponou `nadpis`.
pub fn zbal(nadpis: &str, polozky: &[String]) -> Vec<String> {
    let mut v = Vec::new();
    let mut r = nadpis.to_string();
    for p in polozky {
        if r.chars().count() + 1 + p.chars().count() > NAJDLHSI && r != nadpis {
            v.push(std::mem::replace(&mut r, nadpis.to_string()));
        }
        r.push(' ');
        r.push_str(p);
    }
    if r != nadpis || v.is_empty() {
        v.push(r);
    }
    v
}

/// Blok dôkazu pre záznamník pádov: [`ZACIATOK`] s hlavičkou, riadky s predponou [`RIADOK`] (viacriadkový text sa
/// rozdelí, dlhý sa rozdelí po [`NAJDLHSI`] znakoch, prázdne riadky vypadnú) a [`KONIEC`] s počtom riadkov. Všetky
/// riadky začínajú časom `[h:mm:ss] ` ako riadky KLÍČA – zapíše sa jedným zápisom.
pub fn blok(cas: &str, hlavicka: &str, riadky: &[String]) -> String {
    let mut telo = Vec::new();
    for r in riadky {
        for c in r.lines().map(str::trim_end).filter(|c| !c.trim().is_empty()) {
            telo.extend(kusky(c, NAJDLHSI));
        }
    }
    let mut t = String::new();
    for h in kusky(&format!("{ZACIATOK} {hlavicka}"), NAJDLHSI + RIADOK.len()).into_iter().take(1) {
        t += &format!("[{cas}] {h}\n");
    }
    for r in &telo {
        t += &format!("[{cas}] {RIADOK}{r}\n");
    }
    t += &format!("[{cas}] {KONIEC} riadkov={}\n", telo.len());
    t
}

/// Je text riadku (za časom) časťou bloku dôkazu?
pub fn je_riadok_bloku(obsah: &str) -> bool {
    obsah.starts_with(ZACIATOK) || obsah.starts_with(RIADOK) || obsah.starts_with(KONIEC)
}

/// Indexy riadkov záznamníka pádov, ktoré patria do blokov dôkazu (od [`ZACIATOK`] po [`KONIEC`], blok bez konca
/// po ďalší začiatok alebo koniec súboru) – najviac `najviac`, prednosť majú novšie bloky (zo staršieho, ktorý sa
/// nezmestí, začiatok). Riadky, ktoré len citujú blok (napr. „predošlý štart: …“), sa nerátajú – značka musí byť
/// hneď za časom.
pub fn riadky_blokov(vsetky: &[&str], najviac: usize) -> Vec<usize> {
    let mut bloky: Vec<(usize, usize)> = Vec::new();
    let mut zaciatok: Option<usize> = None;
    for (i, r) in vsetky.iter().enumerate() {
        let o = obsah_pmsg(r);
        if o.starts_with(ZACIATOK) {
            if let Some(z) = zaciatok {
                bloky.push((z, i - 1));
            }
            zaciatok = Some(i);
        } else if o.starts_with(KONIEC)
            && let Some(z) = zaciatok.take()
        {
            bloky.push((z, i));
        }
    }
    if let Some(z) = zaciatok {
        bloky.push((z, vsetky.len() - 1));
    }
    let mut v = Vec::new();
    let mut zostava = najviac;
    for &(z, k) in bloky.iter().rev() {
        if zostava == 0 {
            break;
        }
        let n = (k - z + 1).min(zostava);
        v.extend(z..z + n);
        zostava -= n;
    }
    v.sort_unstable();
    v
}

/// Riadky dôkazu pre zberač: zlúčené po skupinách najviac `najviac_znakov` (oddeľovač ` ¦ `), každá s poradím
/// „(k/n)“ za nadpisom – jeden riadok prehľadu zberača na skupinu, rad zberača (64 správ) sa nezahltí.
pub fn skupiny_pre_zberac(nadpis: &str, riadky: &[String], najviac_znakov: usize) -> Vec<String> {
    let mut skupiny: Vec<String> = Vec::new();
    let mut s = String::new();
    for r in riadky.iter().map(|r| r.trim()).filter(|r| !r.is_empty()) {
        if !s.is_empty() && s.chars().count() + 3 + r.chars().count() > najviac_znakov {
            skupiny.push(std::mem::take(&mut s));
        }
        if !s.is_empty() {
            s.push_str(" ¦ ");
        }
        s.push_str(r);
    }
    if !s.is_empty() {
        skupiny.push(s);
    }
    let n = skupiny.len();
    skupiny.into_iter().enumerate().map(|(i, s)| format!("{nadpis} ({}/{n}): {s}", i + 1)).collect()
}

#[cfg(target_os = "linux")]
mod beh {
    //! Vykonávateľ na Linuxe: vlákno so vzorkami, sonda brány, dôkaz do `/dev/pmsg0`, oprava a riadený reštart.
    use super::*;
    use crate::linux::hlas;
    use crate::sys;
    use std::collections::VecDeque;
    use std::fs;
    use std::io::{Read, Write};
    use std::os::unix::fs::OpenOptionsExt;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    static AKTIVITA: AtomicBool = AtomicBool::new(false);
    static SPI: AtomicBool = AtomicBool::new(false);
    /// H347: KLÍČ zmenil linku pred menej ako minútou (rýchlosť, EEE, periférie)
    static VLASTNA_ZMENA: AtomicBool = AtomicBool::new(false);
    static SPUSTENY: AtomicBool = AtomicBool::new(false);
    /// H308: Hýfa zapnutá (odklad jej riadkov pred reštartom); H347: odstup reštartov je 24 h aj s ňou
    static HYFA: AtomicBool = AtomicBool::new(false);
    /// Riadky bloku dôkazu z predošlého štartu (záznamník pádov) – zberaču, keď sa zapne.
    static PREDOSLY: Mutex<Vec<String>> = Mutex::new(Vec::new());
    /// Dôkaz pred poslednou opravou – zberaču, keď sa sieť obnoví.
    static DUKAZ_OPRAVY: Mutex<Vec<String>> = Mutex::new(Vec::new());
    /// Najviac znakov jednej správy zberaču s riadkami dôkazu.
    const SKUPINA_ZNAKOV: usize = 1500;
    /// Koľko posledných riadkov jadra ide do dôkazu.
    const RIADKOV_JADRA: usize = 60;

    /// Stav z hlavnej slučky KLÍČA (každý krok strážcu): film alebo hybrid beží, čip siete uspal správca (R170/R191).
    pub fn nastav_stav(aktivita: bool, spi: bool, hyfa: bool) {
        AKTIVITA.store(aktivita, Ordering::Relaxed);
        SPI.store(spi, Ordering::Relaxed);
        HYFA.store(hyfa, Ordering::Relaxed);
    }

    /// **H347:** vlastná zmena linky v hlavnej slučke (minútu) – strata spojenia vtedy nie je „kábel“.
    pub fn nastav_vlastnu_zmenu(ano: bool) {
        VLASTNA_ZMENA.store(ano, Ordering::Relaxed);
    }

    fn odstup_restartov() -> u64 {
        ODSTUP_RESTARTOV_S
    }

    /// Spustí vlákno strážcu (raz za štart; proces 1, nie v skúške ani na serveri zberača).
    pub fn spusti() {
        if SPUSTENY.swap(true, Ordering::SeqCst) {
            return;
        }
        match std::thread::Builder::new().name("strazca-siete".into()).spawn(vlakno) {
            Ok(_) => hlas(&format!(
                "strážca siete (H275, H308, H347): zapnutý – zberač bez odozvy {} min a príjem stojí {} min → sonda \
                 brány, oprava adaptéra (najviac {}× za 24 h), obnova DHCP, reštart siete, až potom riadený reštart \
                 (len pri chybe adaptéra, najviac raz za {} h, nikdy počas filmu); kábel, router ({} min bez adresy – \
                 len obnova DHCP) a zberač len hlási",
                ZBERAC_BEZ_ODOZVY_S as u64 / 60,
                RX_STOJI_S as u64 / 60,
                NAJVIAC_OPRAV_ADAPTERA,
                ODSTUP_RESTARTOV_S / 3600,
                BEZ_ADRESY_S as u64 / 60
            )),
            Err(e) => hlas(&format!("strážca siete (H275): vlákno sa nespustilo ({e})")),
        }
    }

    /// Po štarte: riadky bloku dôkazu z predošlého štartu (výstup `predosly_start` – „pmsg-ramoops-0: [čas] …“).
    pub fn zapamataj_predosly(predosly: &[String]) {
        let riadky: Vec<String> = predosly
            .iter()
            .filter(|r| r.starts_with("pmsg"))
            .filter_map(|r| r.split_once(": ").map(|(_, t)| t))
            .filter(|t| je_riadok_bloku(obsah_pmsg(t)))
            .map(str::to_string)
            .collect();
        if !riadky.is_empty()
            && let Ok(mut p) = PREDOSLY.lock()
        {
            *p = riadky;
        }
    }

    /// Keď je zberač zapnutý: blok dôkazu z predošlého štartu zberaču (raz).
    pub fn posli_predosly_zberacu() {
        let riadky = std::mem::take(&mut *crate::posledna_sanca::zamkni(&PREDOSLY));
        for s in skupiny_pre_zberac("STRAZCA_SIETE dôkaz z predošlého štartu", &riadky, SKUPINA_ZNAKOV) {
            crate::zber::hlasenie(&s);
        }
    }

    fn uptime_s() -> f64 {
        fs::read_to_string("/proc/uptime")
            .ok()
            .and_then(|t| t.split_whitespace().next()?.parse::<f64>().ok())
            .unwrap_or_else(|| sys::monotonny_ns() as f64 / 1e9)
    }

    fn teraz_s() -> u64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
    }

    fn citaj(cesta: &str) -> Option<String> {
        fs::read_to_string(cesta).ok().map(|s| s.trim().to_string())
    }

    fn vlakno() {
        let mut s = Strazca::novy();
        loop {
            std::thread::sleep(Duration::from_secs(KROK_S));
            let Some((meno, _, _)) = crate::internet::kablove_rozhranie() else { continue };
            let v = vzorka(&meno);
            let c = s.krok(&v);
            vykonaj(c, &mut s, &meno, &v);
        }
    }

    fn vzorka(meno: &str) -> Vzorka {
        let z = format!("/sys/class/net/{meno}");
        let pocet = |f: &str| citaj(&format!("{z}/statistics/{f}")).and_then(|t| t.parse::<u64>().ok());
        let hore = citaj(&format!("{z}/flags"))
            .and_then(|t| u32::from_str_radix(t.trim_start_matches("0x"), 16).ok())
            .is_some_and(|f| f & 1 != 0);
        let (rx, tx) = (pocet("rx_packets"), pocet("tx_packets"));
        let teraz = uptime_s();
        let (ok, chyba) = crate::zber::spojenie();
        let na_cas = |i: Instant| teraz - i.elapsed().as_secs_f64();
        Vzorka {
            cas_s: teraz,
            // bez počítadiel sa nič nerozhoduje (ako uspaný čip)
            siet_bdie: hore && !SPI.load(Ordering::Relaxed) && rx.is_some() && tx.is_some(),
            spojenie: citaj(&format!("{z}/carrier")).as_deref() == Some("1"),
            rx: rx.unwrap_or(0),
            tx: tx.unwrap_or(0),
            zberac_ok_s: ok.map(na_cas),
            zberac_chyba_od_s: chyba.map(na_cas),
            aktivita: AKTIVITA.load(Ordering::Relaxed),
            adresa: crate::internet::ma_adresu(),
            vlastna_zmena: VLASTNA_ZMENA.load(Ordering::Relaxed),
        }
    }

    fn hlas_aj_zberacu(t: &str) {
        hlas(t);
        crate::zber::hlasenie(t);
    }

    fn vykonaj(c: Cin, s: &mut Strazca, meno: &str, v: &Vzorka) {
        match c {
            Cin::Nic => {}
            Cin::Suhrn(t) => hlas(&t),
            Cin::Hlasenie(t) => hlas_aj_zberacu(&t),
            Cin::Sonda => {
                let (odpovedala, popis) = sonda_brany(meno);
                hlas(&format!("STRAZCA_SIETE sonda brány: {popis}"));
                let c = s.sonda(odpovedala, uptime_s());
                if c != Cin::Sonda {
                    vykonaj(c, s, meno, v);
                }
            }
            Cin::Oprav(dovod) => {
                let riadky = dukaz(meno, s, v);
                zapis_blok(&format!("faza=oprava rozhranie={meno} dovod={dovod}"), &riadky);
                {
                    let mut d = crate::posledna_sanca::zamkni(&DUKAZ_OPRAVY);
                    *d = riadky;
                }
                hlas_aj_zberacu(&format!(
                    "STRAZCA_SIETE oprava: rozhranie {meno} dole a hore (ovládač nanovo pripraví príjem) – {dovod}"
                ));
                let dole = sys::nastav_rozhranie(meno, false);
                std::thread::sleep(Duration::from_secs(2));
                let mut hore = sys::nastav_rozhranie(meno, true);
                if hore.is_err() {
                    std::thread::sleep(Duration::from_secs(3));
                    hore = sys::nastav_rozhranie(meno, true);
                }
                hlas(&format!(
                    "STRAZCA_SIETE oprava hotová: dole {} · hore {}",
                    dole.map_or_else(|e| format!("chyba {e}"), |_| "ok".into()),
                    hore.map_or_else(|e| format!("chyba {e}"), |_| "ok".into())
                ));
                // zberač nečaká na koniec svojej pauzy (až 10 min) – skúsi poslať hneď
                crate::zber::skus_hned();
            }
            Cin::ObnovDhcp(dovod) => {
                hlas_aj_zberacu(&format!(
                    "STRAZCA_SIETE oprava stupen=2: obnova DHCP (overenie prenájmu) – {dovod}"
                ));
                crate::internet::obnov_dhcp(false);
                crate::zber::skus_hned();
            }
            Cin::RestartSiete(dovod) => {
                hlas_aj_zberacu(&format!(
                    "STRAZCA_SIETE oprava stupen=3: reštart siete – rozhranie {meno} dole, 5 s, hore a DHCP odznova – \
                     {dovod}"
                ));
                let dole = sys::nastav_rozhranie(meno, false);
                std::thread::sleep(Duration::from_secs(5));
                let mut hore = sys::nastav_rozhranie(meno, true);
                if hore.is_err() {
                    std::thread::sleep(Duration::from_secs(3));
                    hore = sys::nastav_rozhranie(meno, true);
                }
                crate::internet::obnov_dhcp(true);
                hlas(&format!(
                    "STRAZCA_SIETE reštart siete hotový: dole {} · hore {}",
                    dole.map_or_else(|e| format!("chyba {e}"), |_| "ok".into()),
                    hore.map_or_else(|e| format!("chyba {e}"), |_| "ok".into())
                ));
                crate::zber::skus_hned();
            }
            Cin::Obnovena(t) => {
                hlas_aj_zberacu(&t);
                let riadky = std::mem::take(&mut *crate::posledna_sanca::zamkni(&DUKAZ_OPRAVY));
                for g in skupiny_pre_zberac("STRAZCA_SIETE dôkaz pred opravou", &riadky, SKUPINA_ZNAKOV) {
                    crate::zber::hlasenie(&g);
                }
            }
            Cin::Restart(dovod) => {
                let riadky = dukaz(meno, s, v);
                zapis_blok(&format!("faza=restart rozhranie={meno} dovod={dovod}"), &riadky);
                let restarty = crate::aktualizacia::restarty_na_karte().unwrap_or_default();
                let posledny = posledny_restart_strazcu(&restarty);
                let odstup = odstup_restartov();
                if !smie_restart(posledny, teraz_s(), uptime_s(), odstup) {
                    hlas_aj_zberacu(&format!(
                        "STRAZCA_SIETE reštart NEVYKONANÝ – strážca siete reštartoval pred menej ako {} min ({dovod})",
                        odstup / 60
                    ));
                    s.restart_odmietnuty(uptime_s());
                    return;
                }
                // H308: odložené riadky Hýfy (výpadok zberača) na kartu – po štarte odídu zberaču
                #[cfg(target_pointer_width = "64")]
                if HYFA.load(Ordering::Relaxed) {
                    hlas(&crate::hyfa::odklad_na_kartu());
                }
                hlas(&format!("{ZNACKA_PRED_RESTARTOM}: {dovod}"));
                crate::aktualizacia::riadeny_restart(&format!("{ZNACKA_RESTARTU}: {dovod}"));
            }
        }
    }

    /// Blok dôkazu do záznamníka pádov jedným zápisom (prežije teplý reštart).
    fn zapis_blok(hlavicka: &str, riadky: &[String]) {
        let t = blok(&cas_pmsg(uptime_s() as u64), hlavicka, riadky);
        match fs::OpenOptions::new().write(true).open("/dev/pmsg0") {
            Ok(mut p) => {
                let _ = p.write_all(t.as_bytes());
            }
            Err(e) => hlas(&format!("STRAZCA_SIETE dôkaz sa do záznamníka pádov nezapísal ({e})")),
        }
        hlas(&format!("STRAZCA_SIETE dôkaz: {} riadkov v záznamníku pádov ({hlavicka})", riadky.len()));
    }

    /// Sonda brány z prenájmu DHCP: otázka DNS na port 53 – odpoveď alebo aspoň rast príjmu (odpoveď ARP) do 3 s
    /// znamená, že príjem funguje. Bez brány „neodpovedala“.
    fn sonda_brany(meno: &str) -> (bool, String) {
        let rx = || {
            citaj(&format!("/sys/class/net/{meno}/statistics/rx_packets")).and_then(|t| t.parse::<u64>().ok())
        };
        let Some(brana) = crate::internet::brana() else {
            return (false, "brána neznáma (bez prenájmu DHCP) – sonda sa nedá".into());
        };
        let pred = rx();
        let id = (sys::monotonny_ns() as u64 & 0xffff) as u16;
        let otazka =
            orchidea_siet::dns::otazka(id, crate::internet::SERVER_CASU, orchidea_siet::dns::Typ::A, false);
        let (odoslane, odpoved) = match (std::net::UdpSocket::bind("0.0.0.0:0"), otazka) {
            (Ok(u), Ok(q)) => {
                let _ = u.set_read_timeout(Some(Duration::from_secs(3)));
                let odoslane = u.send_to(&q, (brana, orchidea_siet::dns::PORT)).is_ok();
                let mut b = [0u8; 512];
                (odoslane, odoslane && u.recv_from(&mut b).is_ok())
            }
            _ => (false, false),
        };
        let rastie = matches!((pred, rx()), (Some(a), Some(b)) if a != b);
        (
            odpoved || rastie,
            format!(
                "brána {brana}: otázka {} · odpoveď {} · príjem {}",
                if odoslane { "odoslaná" } else { "NEODOSLANÁ" },
                if odpoved { "áno" } else { "nie" },
                if rastie { "rástol" } else { "stál" }
            ),
        )
    }

    /// Text záznamu `/dev/kmsg` (`úroveň,poradie,čas_us,príznaky;text`) → `[čas] <úroveň> text`; riadky KLÍČA nie (sú
    /// v záznamníku pádov celé).
    pub(super) fn riadok_kmsg(zaznam: &str) -> Option<String> {
        let (hlavicka, text) = zaznam.split_once(';')?;
        let mut h = hlavicka.split(',');
        let uroven = h.next()?.trim().parse::<u32>().ok()? & 7;
        let cas_us = h.nth(1)?.parse::<u64>().ok()?;
        let text = crate::linux::bez_escape(text.lines().next()?.trim_end());
        if text.starts_with("KLÍČ") {
            return None;
        }
        Some(format!("[{:>10.3}] <{uroven}> {text}", cas_us as f64 / 1e6))
    }

    /// Posledných `kolko` riadkov jadra (celý kruh `/dev/kmsg`, bez čakania).
    fn koniec_jadra(kolko: usize) -> Vec<String> {
        let Ok(mut f) = fs::OpenOptions::new().read(true).custom_flags(0o4000).open("/dev/kmsg") else {
            return vec!["/dev/kmsg sa nedá otvoriť".into()];
        };
        let mut v: VecDeque<String> = VecDeque::new();
        let mut buf = vec![0u8; 8192];
        for _ in 0..50_000 {
            match f.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if let Some(r) = riadok_kmsg(&String::from_utf8_lossy(&buf[..n])) {
                        if v.len() >= kolko {
                            v.pop_front();
                        }
                        v.push_back(r);
                    }
                }
                // EPIPE: záznam medzitým prepísaný – ďalší
                Err(e) if e.raw_os_error() == Some(32) => continue,
                Err(_) => break,
            }
        }
        v.into()
    }

    /// Dôkaz: stav rozhrania a počítadlá (aj ovládača – ethtool), softirq siete, jadrá a prerušenia (Ethernet,
    /// zvuk, HDMI, IPI), pamäť (aj rozdrobenie a priame uvoľňovanie), teploty, procesy (prehrávač, Domov, stav D)
    /// a posledných 60 riadkov jadra.
    fn dukaz(meno: &str, s: &Strazca, v: &Vzorka) -> Vec<String> {
        let z = format!("/sys/class/net/{meno}");
        let mut r = Vec::new();
        r.push(format!("strážca: {}", s.popis(v)));
        let polia: Vec<String> =
            ["operstate", "carrier", "carrier_changes", "speed", "duplex", "flags", "mtu"]
                .iter()
                .map(|p| format!("{p}={}", citaj(&format!("{z}/{p}")).unwrap_or_else(|| "?".into())))
                .collect();
        r.extend(zbal(&format!("siet {meno}:"), &polia));
        let mut stat: Vec<(String, String)> = fs::read_dir(format!("{z}/statistics"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let k = e.file_name().to_string_lossy().to_string();
                let h = citaj(&e.path().to_string_lossy())?;
                (h != "0").then_some((k, h))
            })
            .collect();
        stat.sort();
        r.extend(zbal("statistiky:", &stat.iter().map(|(k, h)| format!("{k}={h}")).collect::<Vec<_>>()));
        match sys::ethtool_statistiky(meno) {
            Ok((ovladac, p)) => {
                let nenulove: Vec<String> =
                    p.iter().filter(|(_, h)| *h != 0).map(|(k, h)| format!("{k}={h}")).collect();
                r.extend(zbal(&format!("ethtool {ovladac}:"), &nenulove));
            }
            Err(e) => r.push(format!("ethtool: {e}")),
        }
        // softirq siete po jadrách: spracované, zahodené, prerušené pre nedostatok času (hex v /proc)
        if let Some(t) = citaj("/proc/net/softnet_stat") {
            let p: Vec<String> = t
                .lines()
                .enumerate()
                .map(|(i, l)| {
                    let c: Vec<u64> =
                        l.split_whitespace().map(|x| u64::from_str_radix(x, 16).unwrap_or(0)).collect();
                    let jadro = if c.len() >= 13 { c[12] as usize } else { i };
                    format!(
                        "cpu{jadro}={}/{}/{}",
                        c.first().unwrap_or(&0),
                        c.get(1).unwrap_or(&0),
                        c.get(2).unwrap_or(&0)
                    )
                })
                .collect();
            r.extend(zbal("softnet spracované/zahodené/stlačené:", &p));
        }
        let prerusenia = citaj("/proc/interrupts").unwrap_or_default();
        let mut irq_siete: Option<String> = None;
        let mut riadky_prer = Vec::new();
        for l in prerusenia.lines() {
            let m = l.to_lowercase();
            let prvy = l.split_whitespace().next().unwrap_or("");
            let siet = m.contains(meno) || m.contains("stmmac") || m.contains("ethernet");
            if l.trim_start().starts_with("CPU")
                || prvy.starts_with("IPI")
                || siet
                || ["audio", "hdmi", "fifo", "frddr", "tdm", "vdec"].iter().any(|k| m.contains(k))
            {
                riadky_prer.push(l.split_whitespace().collect::<Vec<_>>().join(" "));
            }
            if siet && irq_siete.is_none() {
                irq_siete = Some(prvy.trim_end_matches(':').to_string());
            }
        }
        let afinita = irq_siete.as_ref().map_or_else(
            || "prerušenie siete nenájdené".into(),
            |n| {
                format!(
                    "prerušenie siete {n}: effective={} smp={}",
                    citaj(&format!("/proc/irq/{n}/effective_affinity_list")).unwrap_or_else(|| "?".into()),
                    citaj(&format!("/proc/irq/{n}/smp_affinity_list")).unwrap_or_else(|| "?".into())
                )
            },
        );
        r.push(format!(
            "jadrá online={} offline={} · {afinita}",
            citaj("/sys/devices/system/cpu/online").unwrap_or_else(|| "?".into()),
            citaj("/sys/devices/system/cpu/offline").unwrap_or_default()
        ));
        r.extend(riadky_prer.into_iter().map(|l| format!("prer {l}")));
        let meminfo = citaj("/proc/meminfo").unwrap_or_default();
        let pamat: Vec<String> = meminfo
            .lines()
            .filter_map(|l| {
                let (k, h) = l.split_once(':')?;
                [
                    "MemTotal",
                    "MemFree",
                    "MemAvailable",
                    "Buffers",
                    "Cached",
                    "Shmem",
                    "Slab",
                    "SUnreclaim",
                    "SwapTotal",
                    "SwapFree",
                    "CmaTotal",
                    "CmaFree",
                ]
                .contains(&k)
                .then(|| format!("{k}={}", h.trim().trim_end_matches(" kB")))
            })
            .collect();
        r.extend(zbal("pamäť kB:", &pamat));
        if let Some(b) = citaj("/proc/buddyinfo") {
            r.extend(
                b.lines().map(|l| format!("buddy {}", l.split_whitespace().collect::<Vec<_>>().join(" "))),
            );
        }
        let vmstat: Vec<String> = citaj("/proc/vmstat")
            .unwrap_or_default()
            .lines()
            .filter(|l| {
                l.starts_with("allocstall")
                    || l.starts_with("compact_stall")
                    || l.starts_with("compact_fail")
                    || l.starts_with("oom_kill")
                    || l.starts_with("pageoutrun")
                    || l.starts_with("min_free")
            })
            .map(|l| l.replace(' ', "="))
            .collect();
        r.extend(zbal("vmstat:", &vmstat));
        r.push(format!(
            "min_free_kbytes={}",
            citaj("/proc/sys/vm/min_free_kbytes").unwrap_or_else(|| "?".into())
        ));
        let teploty: Vec<String> = fs::read_dir("/sys/class/thermal")
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                let t = citaj(&p.join("temp").to_string_lossy())?.parse::<f64>().ok()?;
                Some(format!("{}={:.1}", citaj(&p.join("type").to_string_lossy())?, t / 1000.0))
            })
            .collect();
        r.extend(zbal("teplota °C:", &teploty));
        r.push(procesy());
        r.extend(koniec_jadra(RIADKOV_JADRA).into_iter().map(|l| format!("jadro {l}")));
        r
    }

    /// Procesy KLÍČA (prehrávač `--prehraj`, Domov `--tv`) a procesy v stave D (zaseknuté volanie jadra).
    fn procesy() -> String {
        let (mut prehravac, mut domov) = (0u32, 0u32);
        let mut v_stave_d = Vec::new();
        for e in fs::read_dir("/proc").into_iter().flatten().flatten() {
            let pid = e.file_name().to_string_lossy().to_string();
            if !pid.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            let prikaz = fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
            let prikaz = String::from_utf8_lossy(&prikaz).replace('\0', " ");
            prehravac += u32::from(prikaz.contains("--prehraj"));
            domov += u32::from(prikaz.contains("--tv"));
            if let Some(stat) = citaj(&format!("/proc/{pid}/stat"))
                && let (Some(a), Some(b)) = (stat.find('('), stat.rfind(')'))
                && stat[b + 1..].trim_start().starts_with('D')
                && v_stave_d.len() < 10
            {
                v_stave_d.push(format!("{pid}({})", &stat[a + 1..b]));
            }
        }
        format!(
            "procesy: prehrávač {prehravac} · Domov {domov} · v stave D: {}",
            if v_stave_d.is_empty() { "žiadny".into() } else { v_stave_d.join(" ") }
        )
    }
}

#[cfg(target_os = "linux")]
pub use beh::{nastav_stav, nastav_vlastnu_zmenu, posli_predosly_zberacu, spusti, zapamataj_predosly};

#[cfg(test)]
mod skusky {
    use super::*;

    /// Vzorka so spojením: čas, prijaté a odoslané pakety, posledná odpoveď zberača a začiatok jeho zlyhaní.
    fn vz(cas_s: f64, rx: u64, tx: u64, ok: Option<f64>, chyba: Option<f64>) -> Vzorka {
        Vzorka {
            cas_s,
            siet_bdie: true,
            spojenie: true,
            rx,
            tx,
            zberac_ok_s: ok,
            zberac_chyba_od_s: chyba,
            aktivita: false,
            adresa: true,
            vlastna_zmena: false,
        }
    }

    /// Pustí automat od `od` po `do_` s krokom 15 s; vráti všetky činy okrem `Nic` (čas, čin). Pri sonde sa
    /// zastaví – jej výsledok dodá skúška cez [`Strazca::sonda`].
    fn bez(s: &mut Strazca, od: f64, do_: f64, f: impl Fn(f64) -> Vzorka) -> Vec<(f64, Cin)> {
        let mut v = Vec::new();
        let mut t = od;
        while t <= do_ {
            let c = s.krok(&f(t));
            if c != Cin::Nic {
                let sonda = c == Cin::Sonda;
                v.push((t, c));
                if sonda {
                    break;
                }
            }
            t += KROK_S as f64;
        }
        v
    }

    /// **H275 (02 X96 15. 12. 21:33:38):** zberač odpovedal do 1200 s, potom príjem stojí (počítadlo rx sa nemení),
    /// odosielanie beží (zberač skúša) → po 10 min ticha zberača sonda, brána neodpovedá → oprava; po oprave príjem
    /// stojí ďalej → po 3 min reštart (nie skôr).
    #[test]
    fn h275_zaseknuty_prijem_sonda_oprava_restart() {
        let mut s = Strazca::novy();
        let f = |t: f64| {
            if t <= 1200.0 {
                vz(t, t as u64 * 10, t as u64 * 10, Some(t), None)
            } else {
                vz(t, 12_000, t as u64 * 3, Some(1200.0), Some(1215.0))
            }
        };
        let cin = bez(&mut s, 615.0, 2400.0, f);
        // príjem stojí od 1200 s → súhrn po 5 min; sonda až po 10 min ticha zberača (1215 + 600)
        assert!(
            matches!(&cin[0], (t, Cin::Suhrn(x)) if *t >= 1500.0 && x.contains("zatiaľ bez zásahu")),
            "{cin:?}"
        );
        let (t_sondy, c) = cin.last().expect("sonda").clone();
        assert_eq!(c, Cin::Sonda);
        assert!((1815.0..=1830.0).contains(&t_sondy), "sonda v {t_sondy}");
        let c = s.sonda(false, t_sondy);
        assert!(
            matches!(&c, Cin::Oprav(d) if d.contains("brána neodpovedala") && d.contains("príjem stojí"))
        );
        // po oprave: príjem stojí aj naďalej (ovládač vynuloval počítadlo – stále 0)
        let po =
            bez(&mut s, t_sondy + 15.0, t_sondy + 800.0, |t| vz(t, 0, t as u64, Some(1200.0), Some(1215.0)));
        // H308: rebríček – obnova DHCP, reštart siete, až potom reštart krabičky
        let (t_dhcp, c) = po.iter().find(|(_, c)| matches!(c, Cin::ObnovDhcp(_))).expect("DHCP").clone();
        assert!(t_dhcp - t_sondy >= PO_OPRAVE_S);
        assert!(matches!(&c, Cin::ObnovDhcp(d) if d.contains("pricina=linka_prijem stupen=2")), "{c:?}");
        let (t_siet, _) =
            po.iter().find(|(_, c)| matches!(c, Cin::RestartSiete(_))).expect("reštart siete").clone();
        assert!(t_siet - t_dhcp >= PO_OPRAVE_S);
        let (t_restartu, c) = po.iter().find(|(_, c)| matches!(c, Cin::Restart(_))).expect("reštart").clone();
        assert!(t_restartu - t_siet >= PO_OPRAVE_S, "reštart najskôr 3 min po reštarte siete ({t_restartu})");
        assert!(
            matches!(c, Cin::Restart(d) if d.contains("stupeň 3 nepomohol") && d.contains("nič iné nepomohlo"))
        );
        // po odovzdaní reštartu ticho
        assert!(
            bez(&mut s, t_restartu + 15.0, t_restartu + 600.0, |t| vz(t, 0, t as u64, None, Some(1215.0)))
                .is_empty()
        );
    }

    /// Oprava pomohla: príjem po nej znova rastie → obnovená, žiadny reštart. **H347:** tá istá porucha znova (aj do
    /// 30 min) ide cez sondu a opravu adaptéra, nie rovno na reštart; adaptér najviac 2× za 24 h – potom len obnova
    /// DHCP.
    #[test]
    fn h275_oprava_pomohla_a_opakovanie() {
        let mut s = Strazca::novy();
        let _ = bez(&mut s, 0.0, 700.0, |t| vz(t, t as u64, t as u64, Some(t), None));
        let cin = bez(&mut s, 715.0, 2000.0, |t| vz(t, 700, t as u64, Some(700.0), Some(715.0)));
        let t = cin.iter().find(|(_, c)| *c == Cin::Sonda).expect("sonda").0;
        assert!(matches!(s.sonda(false, t), Cin::Oprav(_)));
        // prvá vzorka po oprave určí základ (napr. vynulované počítadlo 3), ďalšia s inou hodnotou = príjem beží
        assert_eq!(s.krok(&vz(t + 15.0, 3, 5, Some(700.0), Some(715.0))), Cin::Nic);
        let c = s.krok(&vz(t + 30.0, 9, 7, Some(700.0), Some(715.0)));
        assert!(matches!(&c, Cin::Obnovena(x) if x.contains("príjem znova beží")), "{c:?}");
        // zberač odpovedá, potom znova ticho a stojací príjem – do 30 min od opravy: znova sonda, nie reštart
        let t2 = t + 45.0;
        let _ = bez(&mut s, t2, t2 + 60.0, |x| vz(x, x as u64, x as u64, Some(x), None));
        let cin =
            bez(&mut s, t2 + 75.0, t2 + 1000.0, |x| vz(x, 50, x as u64, Some(t2 + 60.0), Some(t2 + 75.0)));
        assert!(!cin.iter().any(|(_, c)| matches!(c, Cin::Restart(_))), "{cin:?}");
        let t3 = cin.iter().find(|(_, c)| *c == Cin::Sonda).expect("sonda znova").0;
        // druhá oprava adaptéra ešte smie, pomôže
        assert!(matches!(s.sonda(false, t3), Cin::Oprav(_)));
        assert_eq!(s.krok(&vz(t3 + 15.0, 3, 5, Some(700.0), Some(715.0))), Cin::Nic);
        assert!(matches!(s.krok(&vz(t3 + 30.0, 9, 7, Some(700.0), Some(715.0))), Cin::Obnovena(_)));
        // tretia porucha v ten deň: adaptér už nie (2× za 24 h) – len obnova DHCP
        let t4 = t3 + 45.0;
        let _ = bez(&mut s, t4, t4 + 60.0, |x| vz(x, x as u64, x as u64, Some(x), None));
        let cin =
            bez(&mut s, t4 + 75.0, t4 + 1000.0, |x| vz(x, 50, x as u64, Some(t4 + 60.0), Some(t4 + 75.0)));
        let t5 = cin.iter().find(|(_, c)| *c == Cin::Sonda).expect("sonda tretí raz").0;
        assert!(
            matches!(s.sonda(false, t5), Cin::ObnovDhcp(ref d) if d.contains("oprav adaptéra už 2")),
            "strop opráv adaptéra"
        );
        // DHCP nepomohlo → reštart siete (adaptér) nie, rovno reštart krabičky (potvrdená chyba adaptéra, pokoj)
        let po = bez(&mut s, t5 + 15.0, t5 + 400.0, |x| vz(x, 0, x as u64, Some(700.0), Some(715.0)));
        assert!(!po.iter().any(|(_, c)| matches!(c, Cin::RestartSiete(_) | Cin::Oprav(_))), "{po:?}");
        assert!(po.iter().any(|(_, c)| matches!(c, Cin::Restart(_))), "{po:?}");
    }

    /// Obnova po oprave odpoveďou zberača (počítadlo by sa aj nemuselo zmeniť medzi vzorkami).
    #[test]
    fn h275_obnova_zberacom() {
        let mut s = Strazca::novy();
        let _ = bez(&mut s, 0.0, 700.0, |t| vz(t, t as u64, t as u64, Some(t), None));
        let cin = bez(&mut s, 715.0, 1400.0, |t| vz(t, 700, 700, Some(700.0), Some(715.0)));
        let t = cin.iter().find(|(_, c)| *c == Cin::Sonda).expect("sonda (stojí aj odosielanie)").0;
        assert!(matches!(s.sonda(false, t), Cin::Oprav(_)));
        let c = s.krok(&vz(t + 15.0, 700, 700, Some(t + 10.0), None));
        assert!(matches!(&c, Cin::Obnovena(x) if x.contains("zberač odpovedá")));
    }

    /// Vypnutý router aj počítač (spojenie so switchom ostáva): sonda nepomôže, oprava tiež nie → jeden reštart;
    /// v novom štarte zberač neodpovedal → strážca nič nerobí (žiadne reštarty dookola).
    #[test]
    fn h275_router_aj_pocitac_vypnute_bez_slucky() {
        let mut s = Strazca::novy();
        // nový štart: zberač ani raz neodpovedal, sieť je ticho hodiny
        let cin = bez(&mut s, 0.0, 20_000.0, |t| vz(t, 40, 90 + (t as u64 / 600), None, Some(30.0)));
        assert!(cin.is_empty(), "sieť v tomto štarte nefungovala – nič: {cin:?}");
    }

    /// Vypnutý počítač so zberačom, router beží (príjem rastie) – nikdy nič, ani súhrn.
    #[test]
    fn h275_pocitac_vypnuty_router_bezi() {
        let mut s = Strazca::novy();
        let _ = bez(&mut s, 0.0, 700.0, |t| vz(t, t as u64, t as u64, Some(t), None));
        let cin = bez(&mut s, 715.0, 30_000.0, |t| vz(t, t as u64 * 2, t as u64, Some(700.0), Some(715.0)));
        assert!(cin.is_empty(), "{cin:?}");
    }

    /// Tichá sieť (príjem stojí) s vypnutým počítačom, ale brána na sondu odpovie → bez zásahu, sonda najskôr znova
    /// o 5 min, súhrn najviac raz za 10 min.
    #[test]
    fn h275_sonda_odpovedala() {
        let mut s = Strazca::novy();
        let _ = bez(&mut s, 0.0, 700.0, |t| vz(t, t as u64, t as u64, Some(t), None));
        let mut rx = 700u64;
        let mut sond = 0;
        let mut suhrnov = 0;
        let mut t = 715.0;
        while t < 7000.0 {
            match s.krok(&vz(t, rx, t as u64, Some(700.0), Some(715.0))) {
                Cin::Sonda => {
                    sond += 1;
                    rx += 1; // odpoveď brány
                    match s.sonda(true, t) {
                        Cin::Suhrn(x) => {
                            assert!(x.contains("brána odpovedala"));
                            suhrnov += 1;
                        }
                        Cin::Nic => {}
                        c => panic!("{c:?}"),
                    }
                }
                Cin::Nic | Cin::Suhrn(_) => {}
                c => panic!("bez opravy a reštartu: {c:?}"),
            }
            t += 15.0;
        }
        assert!(sond >= 2, "sonda sa opakuje ({sond})");
        assert!(suhrnov <= ((7000.0 - 715.0) / SUHRN_KAZDYCH_S) as usize + 1);
    }

    /// Vytiahnutý kábel (bez spojenia) alebo čip siete uspaný správcom (R191) – nikdy nič.
    #[test]
    fn h275_kabel_vytiahnuty_alebo_cip_spi() {
        for (bdie, spojenie) in [(true, false), (false, true), (false, false)] {
            let mut s = Strazca::novy();
            let _ = bez(&mut s, 0.0, 700.0, |t| vz(t, t as u64, t as u64, Some(t), None));
            let cin = bez(&mut s, 715.0, 20_000.0, |t| Vzorka {
                siet_bdie: bdie,
                spojenie,
                ..vz(t, 700, 700, Some(700.0), Some(715.0))
            });
            if bdie && !spojenie {
                // H308: príčina „kábel“ do denníka raz za výpadok – oprava ani reštart nie
                assert!(
                    matches!(&cin[..], [(_, Cin::Hlasenie(x))] if x.contains("pricina=kabel")),
                    "bdie {bdie} spojenie {spojenie}: {cin:?}"
                );
            } else {
                assert!(cin.is_empty(), "bdie {bdie} spojenie {spojenie}: {cin:?}");
            }
        }
    }

    /// H308: spojenie je, adresa z DHCP zmizla – po 5 min obnova DHCP; **H347:** adaptér ani krabička sa
    /// nereštartujú (router), len hlásenie; keď sa adresa vráti, „obnovená“ s príčinou.
    #[test]
    fn h308_bez_adresy_rebricek_bez_restartu() {
        let mut s = Strazca::novy();
        let _ = bez(&mut s, 0.0, 700.0, |t| vz(t, t as u64, t as u64, Some(t), None));
        // príjem beží (vysielania), zberač odpovedá (IPv6 miestnej linky), len adresa IPv4 nie je
        let bez_adresy = |t: f64| Vzorka { adresa: false, ..vz(t, t as u64, t as u64, Some(t), None) };
        let cin = bez(&mut s, 715.0, 2400.0, bez_adresy);
        let kroky: Vec<&Cin> = cin.iter().map(|(_, c)| c).collect();
        assert!(
            matches!(kroky[0], Cin::ObnovDhcp(d) if d.contains("pricina=adresa_dhcp stupen=2")),
            "{cin:?}"
        );
        assert!(cin[0].0 - 715.0 >= BEZ_ADRESY_S);
        assert!(
            matches!(kroky[1], Cin::Hlasenie(x) if x.contains("reštart krabičky ani adaptéra nie")),
            "{cin:?}"
        );
        assert!(
            !cin.iter().any(|(_, c)| matches!(c, Cin::Restart(_) | Cin::Oprav(_) | Cin::RestartSiete(_))),
            "{cin:?}"
        );
        // znova: po obnove DHCP sa adresa vráti
        let mut s = Strazca::novy();
        let _ = bez(&mut s, 0.0, 700.0, |t| vz(t, t as u64, t as u64, Some(t), None));
        let cin = bez(&mut s, 715.0, 1100.0, bez_adresy);
        assert!(matches!(cin.last(), Some((_, Cin::ObnovDhcp(_)))), "{cin:?}");
        let c = s.krok(&vz(1200.0, 1200, 1200, Some(1100.0), None));
        assert!(
            matches!(c, Cin::Obnovena(ref x) if x.contains("pricina=adresa_dhcp") && x.contains("adresa z DHCP je späť")),
            "{c:?}"
        );
    }

    /// Film beží – reštart počká (súhrn najviac raz za 10 min), **H347:** akokoľvek dlho (H343 „najviac 10 min“
    /// zrušené); po filme sa vykoná.
    #[test]
    fn h275_film_odklada_restart() {
        let mut s = Strazca::novy();
        let _ = bez(&mut s, 0.0, 700.0, |t| vz(t, t as u64, t as u64, Some(t), None));
        let cin = bez(&mut s, 715.0, 1400.0, |t| vz(t, 700, t as u64, Some(700.0), Some(715.0)));
        let t = cin.iter().find(|(_, c)| *c == Cin::Sonda).expect("sonda").0;
        assert!(matches!(s.sonda(false, t), Cin::Oprav(_)));
        let film = |x: f64| Vzorka { aktivita: true, ..vz(x, 0, x as u64, Some(700.0), Some(715.0)) };
        let cin = bez(&mut s, t + 15.0, t + 4.0 * 3600.0, film);
        assert!(!cin.iter().any(|(_, c)| matches!(c, Cin::Restart(_))), "počas filmu nikdy: {cin:?}");
        assert!(cin.iter().any(|(_, c)| matches!(c, Cin::Suhrn(x) if x.contains("čaká na koniec filmu"))));
        // film skončil – reštart hneď
        let t2 = t + 4.0 * 3600.0 + 15.0;
        let c = s.krok(&vz(t2, 0, t2 as u64, Some(700.0), Some(715.0)));
        assert!(matches!(c, Cin::Restart(ref d) if d.contains("nič iné nepomohlo")), "{c:?}");
    }

    /// **H347:** reštart krabičky len pri potvrdenej chybe adaptéra – pri inej príčine len hlásenie.
    #[test]
    fn h347_restart_len_pri_chybe_adaptera() {
        let mut s = Strazca::novy();
        s.dovod = "skúška".into();
        s.pricina = Pricina::Zberac;
        let v = vz(100.0, 0, 100, Some(1.0), Some(2.0));
        assert!(
            matches!(s.restart_alebo_cakaj(&v), Cin::Hlasenie(ref d) if d.contains("pricina=zberac") && d.contains("len hlásenie"))
        );
        assert_eq!(s.faza, Faza::Dobre);
        s.pricina = Pricina::Linka;
        assert!(matches!(s.restart_alebo_cakaj(&v), Cin::Restart(_)));
    }

    /// **H347:** vlastná zmena linky (prepnutie rýchlosti, vypnutie EEE) – strata spojenia nie je „kábel“.
    #[test]
    fn h347_vlastna_zmena_nie_je_kabel() {
        let mut s = Strazca::novy();
        let _ = bez(&mut s, 0.0, 700.0, |t| vz(t, t as u64, t as u64, Some(t), None));
        let vlastna =
            |t: f64| Vzorka { spojenie: false, vlastna_zmena: true, ..vz(t, 700, 700, Some(700.0), None) };
        assert!(bez(&mut s, 715.0, 760.0, vlastna).is_empty());
        // spojenie späť – žiadne „spojenie znova“, lebo kábel hlásený nebol
        assert!(bez(&mut s, 775.0, 800.0, |t| vz(t, t as u64, t as u64, Some(t), None)).is_empty());
        // skutočné vytiahnutie kábla – hlásenie raz
        let kabel = |t: f64| Vzorka { spojenie: false, ..vz(t, 800, 800, Some(800.0), None) };
        let cin = bez(&mut s, 815.0, 2000.0, kabel);
        assert!(matches!(&cin[..], [(_, Cin::Hlasenie(x))] if x.contains("pricina=kabel")), "{cin:?}");
    }

    /// Reštart odmietnutý (strop 24 h) – strážca sa pozrie znova až o 30 min.
    #[test]
    fn h275_odmietnuty_restart() {
        let mut s = Strazca::novy();
        let _ = bez(&mut s, 0.0, 700.0, |t| vz(t, t as u64, t as u64, Some(t), None));
        let cin = bez(&mut s, 715.0, 1400.0, |t| vz(t, 700, t as u64, Some(700.0), Some(715.0)));
        let t = cin.iter().find(|(_, c)| *c == Cin::Sonda).expect("sonda").0;
        assert!(matches!(s.sonda(false, t), Cin::Oprav(_)));
        let po = bez(&mut s, t + 15.0, t + 800.0, |x| vz(x, 0, x as u64, Some(700.0), Some(715.0)));
        let tr = po.iter().find(|(_, c)| matches!(c, Cin::Restart(_))).expect("reštart").0;
        s.restart_odmietnuty(tr);
        let ticho = bez(&mut s, tr + 15.0, tr + ZNOVA_PO_ODMIETNUTI_S - 15.0, |x| {
            vz(x, 0, x as u64, Some(700.0), Some(715.0))
        });
        assert!(ticho.is_empty(), "{ticho:?}");
    }

    /// Strop reštartov: najviac raz za 24 h (H347, predtým 6 h); bez platných hodín podľa času behu.
    #[test]
    fn h275_strop_restartov() {
        let t = 1_765_800_000u64;
        let subor = format!(
            "{} riadený reštart krabičky (H196): opustený prehrávač\r\n{} riadený reštart krabičky (H196): {ZNACKA_RESTARTU}: sieť\r\n{} iný\r\n",
            t - 9000,
            t - 7200,
            t - 60
        );
        assert_eq!(posledny_restart_strazcu(&subor), Some(t - 7200));
        assert_eq!(posledny_restart_strazcu("1 iný\r\n"), None);
        assert!(smie_restart(None, t, 0.0, ODSTUP_RESTARTOV_S));
        assert_eq!(ODSTUP_RESTARTOV_S, 24 * 3600);
        assert!(!smie_restart(Some(t - 7200), t, 99_999.0, ODSTUP_RESTARTOV_S), "pred 2 h – nie");
        assert!(!smie_restart(Some(t - 6 * 3600), t, 0.0, ODSTUP_RESTARTOV_S), "pred 6 h – H347 nie");
        assert!(smie_restart(Some(t - 24 * 3600), t, 0.0, ODSTUP_RESTARTOV_S), "pred 24 h – áno");
        // hodiny nenastavené (pri zápise alebo teraz) – rozhodne čas behu tohto štartu
        assert!(!smie_restart(Some(500), t, 3600.0, ODSTUP_RESTARTOV_S));
        assert!(smie_restart(Some(500), t, 24.0 * 3600.0, ODSTUP_RESTARTOV_S));
        assert!(!smie_restart(Some(t - 100), 900, 100.0, ODSTUP_RESTARTOV_S));
        assert!(!smie_restart(Some(t + 500), t, 10.0, ODSTUP_RESTARTOV_S), "čas z budúcnosti – podľa behu");
    }

    /// Blok dôkazu: značky, predpona, dĺžka riadkov (≤ 200 aj s časom – R216 oreže na 200), viac riadkov z jedného
    /// textu, počet; výber blokov zo záznamníka pádov (len značka hneď za časom, novší blok má prednosť).
    #[test]
    fn h275_blok_dukazu_a_vyber() {
        let dlhy = "x".repeat(400);
        let b = blok(
            "0:42:10",
            "faza=restart dovod=sieť stojí",
            &[
                "siet eth0: operstate=up".into(),
                format!("jadro [  1.000] <6> {dlhy}"),
                "a\n\nb".into(),
                "   ".into(),
            ],
        );
        let r: Vec<&str> = b.lines().collect();
        assert!(r[0].starts_with("[0:42:10] STRAZCA_SIETE zaciatok faza=restart"));
        assert!(r.last().unwrap().starts_with(&format!("[0:42:10] {KONIEC} riadkov=")));
        assert!(r.iter().all(|x| x.chars().count() <= 200), "{r:?}");
        assert!(r[1..r.len() - 1].iter().all(|x| obsah_pmsg(x).starts_with(RIADOK)));
        let telo = r.len() - 2;
        assert_eq!(r.last().unwrap(), &format!("[0:42:10] {KONIEC} riadkov={telo}"));
        assert_eq!(telo, 1 + 3 + 2, "dlhý riadok na 3 kúsky, „a\\n\\nb“ na 2");
        // záznamník pádov: riadky KLÍČA, starší blok, citácia bloku z predošlého štartu, novší blok bez konca
        let mut vsetky: Vec<String> = vec!["[0:00:01] štart".into()];
        vsetky.extend(blok("0:10:00", "faza=oprava", &["p1".into(), "p2".into()]).lines().map(String::from));
        vsetky.push("[0:10:05]   predošlý štart: pmsg-ramoops-0: [0:42:10] STRAZCA_SIETE zaciatok x".into());
        vsetky.push("[0:20:00] STRAZCA_SIETE zaciatok faza=restart".into());
        vsetky.push("[0:20:00] SIET| r1".into());
        vsetky.push("[0:20:00] SIET| r2".into());
        let v: Vec<&str> = vsetky.iter().map(String::as_str).collect();
        assert_eq!(riadky_blokov(&v, 100), vec![1, 2, 3, 4, 6, 7, 8]);
        assert_eq!(riadky_blokov(&v, 4), vec![1, 6, 7, 8], "novší blok celý, zo staršieho začiatok");
        assert!(riadky_blokov(&["[0:00:01] nič"], 10).is_empty());
        assert_eq!(obsah_pmsg("[1:02:03] SIET| a"), "SIET| a");
        assert_eq!(obsah_pmsg("bez času"), "bez času");
        assert!(je_riadok_bloku("STRAZCA_SIETE koniec riadkov=3") && !je_riadok_bloku("KLÍČ: x"));
    }

    /// Zbalenie položiek do riadkov a skupiny pre zberač.
    #[test]
    fn h275_zbal_a_skupiny() {
        let p: Vec<String> = (0..60).map(|i| format!("pocitadlo_{i}={}", i * 1000)).collect();
        let z = zbal("ethtool st_gmac:", &p);
        assert!(
            z.len() > 1
                && z.iter().all(|r| r.starts_with("ethtool st_gmac:") && r.chars().count() <= NAJDLHSI)
        );
        assert_eq!(z.join(" ").matches("pocitadlo_").count(), 60);
        assert_eq!(zbal("prázdne:", &[]), vec!["prázdne:".to_string()]);
        let riadky: Vec<String> =
            (0..40).map(|i| format!("[0:42:10] SIET| riadok {i} {}", "y".repeat(80))).collect();
        let s = skupiny_pre_zberac("STRAZCA_SIETE dôkaz", &riadky, 1500);
        assert!(s.len() >= 3);
        assert!(s[0].starts_with(&format!("STRAZCA_SIETE dôkaz (1/{}): ", s.len())));
        assert_eq!(s.iter().map(|x| x.matches("SIET| riadok").count()).sum::<usize>(), 40);
        assert!(skupiny_pre_zberac("x", &[], 1500).is_empty());
    }

    /// Text záznamu jadra (`/dev/kmsg`) – úroveň, čas, diakritika z `\xNN`; riadky KLÍČA vynechané.
    #[cfg(target_os = "linux")]
    #[test]
    fn h275_riadok_jadra() {
        let r = beh::riadok_kmsg(
            "4,812,2034567890,-;meson8b-dwmac ff3f0000.ethernet eth0: Link is Down\n SUBSYSTEM=net",
        );
        assert_eq!(r.as_deref(), Some("[  2034.568] <4> meson8b-dwmac ff3f0000.ethernet eth0: Link is Down"));
        assert_eq!(beh::riadok_kmsg("6,9,100,-;KL\\xc3\\x8d\\xc4\\x8c: zberač"), None);
        assert!(beh::riadok_kmsg("bez bodkočiarky").is_none());
    }
}
