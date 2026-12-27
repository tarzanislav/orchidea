//! **H328 – posudok zdravia skúšanej verzie** (mapa rizík H326, bod 4): novú verziu po sieti (R264) potvrdí
//! krabička až vtedy, keď **naozaj funguje** – nie už vtedy, keď „zberač odpovedá“ (verzia s čiernou obrazovkou
//! alebo s Domovom, ktorý padá, sa dovtedy potvrdila a predošlá dobrá verzia sa z karty zmazala).
//!
//! Posudok beží v hlavnej slučke KLÍČA od štartu skúšanej verzie, bez Hýfy (Hýfa pridáva vlastný posudok tepla
//! a chýb karty – H317, `hyfa_aktualizacia.rs`; platia oba):
//!
//! - **zdravá** najskôr po [`NAJSKOR_S`] behu hlavnej slučky (počas nich beží aj samomeranie – pád KLÍČA je
//!   reštart, teda nepotvrdený pokus), keď na krabičke s Domovom **Domov beží súvisle aspoň
//!   [`DOMOV_STABILNE_S`]**. Domov pri štarte otvára obrazovku a nastavuje režim; keď sa to nepodarí, skončí –
//!   bežiaci Domov teda znamená aj **obraz**;
//! - **nezdravá**, keď Domov smel bežať [`DOMOV_NEBEZI_S`] a ani raz nenabehol, alebo spadol
//!   [`NAJVIAC_PADOV_DOMOVA`]-krát. KLÍČ vtedy verziu označí ako zlyhanú a reštartuje – štartér spustí
//!   **predošlú potvrdenú verziu** (inak KLÍČ z karty);
//! - najneskôr po [`NAJNESKOR_S`] (R264 čaká na potvrdenie 15 min) rozhodne podľa toho, čo vie: bez dôkazu chyby
//!   je verzia zdravá. Domov, ktorý v tom čase bežať nesmel (meranie alebo hybrid drží obrazovku), sa neposudzuje.
//!
//! **Domov sa vyžaduje, len keď je to spravodlivé:** krabička ho má (`domov=ano` na TV), **pred aktualizáciou
//! preukázateľne bežal** (stav „pred“ zapísaný na kartu tesne pred reštartom – `aktualizacia.rs`) a televízor je
//! práve pripojený (HDMI). Inak by krabička bez obrazovky, s odpojeným alebo vypnutým televízorom vracala každú
//! verziu – aj tú, ktorá chybu opravuje. Bez týchto dôkazov rozhoduje beh hlavnej slučky.
//!
//! **Pády Domova sa rátajú, len kým sa Domov vyžaduje (H330):** pád v čase, keď televízor pripojený nebol (krabička
//! sa práve prenáša z náhradného adaptéra HDMI k televízoru, Domov bez obrazovky skončí), nie je chybou novej verzie.
//! Bez toho by stačilo zasunúť kábel HDMI počas posudku a dobrá verzia by sa vrátila pre pády spred zasunutia.
//!
//! **H482 (audit Fable aktualizácie H) – tichý štart** (`crate::tichy_start` – nová verzia nabehla v pohotovosti
//! alebo s vypnutým obrazom): H470 tu Domov nevyžadoval vôbec, takže sa po tichom reštarte potvrdila každá verzia
//! a návrat na predošlú nemohol prísť. Teraz sa pri tichom štarte ([`Vstup::tichy`]) Domov vyžaduje **bez podmienky
//! HDMI a obrazu** – proces Domova beží aj v pohotovosti: musí bežať súvisle [`DOMOV_STABILNE_S`] a nespadnúť
//! [`NAJVIAC_PADOV_DOMOVA_TICHY`]-krát (pred reštartom bežal v tej istej pohotovosti – stav „pred“). Keď tichý štart
//! zruší človek, platí bežný posudok (s HDMI).
//!
//! Paniky vlákien verziu nevracajú (staršia chyba by tak zastavila každú ďalšiu verziu vrátane svojej opravy) –
//! idú do riadku potvrdenia a zberač ich na skúšobnej krabičke ráta ako chybu postupného nasadenia.

/// Prepínač posudku: `false` = potvrdenie ako pred H328 (odpoveď zberača).
pub const ZAPNUTY: bool = true;
/// Zdravá najskôr po toľkých sekundách behu hlavnej slučky.
pub const NAJSKOR_S: f64 = 300.0;
/// Rozhodnutie najneskôr (R264 reštartuje nepotvrdenú verziu po 15 min).
pub const NAJNESKOR_S: f64 = 600.0;
/// Domov musí bežať súvisle aspoň toľko sekúnd.
pub const DOMOV_STABILNE_S: f64 = 120.0;
/// Domov smel bežať toľko sekúnd a ani raz nenabehol → nezdravá.
pub const DOMOV_NEBEZI_S: f64 = 240.0;
/// Toľko pádov Domova počas posudku → nezdravá.
pub const NAJVIAC_PADOV_DOMOVA: u32 = 2;
/// **H482:** pri tichom štarte (bez podmienky HDMI) toľko pádov Domova → nezdravá.
pub const NAJVIAC_PADOV_DOMOVA_TICHY: u32 = 3;

/// Vstup jedného kroku hlavnej slučky.
#[derive(Debug, Clone, Default)]
pub struct Vstup {
    pub dt_s: f64,
    /// Domov sa vyžaduje: krabička ho má (`domov=ano` na TV), pred aktualizáciou bežal a televízor je pripojený
    pub domov_ocakavany: bool,
    /// Domov práve smie držať obrazovku (nie meranie, film skúšky ani hybrid)
    pub domov_smie: bool,
    /// proces Domova beží a obrazovka patrí jemu
    pub domov_bezi: bool,
    /// pády Domova od štartu KLÍČA
    pub pady_domova: u32,
    /// paniky vlákien KLÍČA od štartu
    pub paniky: u32,
    /// **H482:** tichý štart (`tichy_start::tichy_pre_posudok`) – Domov sa vyžaduje bez HDMI, pádov smie byť menej
    /// ako [`NAJVIAC_PADOV_DOMOVA_TICHY`]
    pub tichy: bool,
}

/// **H482:** vyžaduje sa Domov? Krabička s TV (`tv`) a Domovom (`domov`), Domov pred aktualizáciou bežal
/// (`bezal_pred`) a televízor je pripojený (`hdmi`) – **pri tichom štarte (`tichy`) bez podmienky HDMI** (proces Domova
/// beží aj v pohotovosti).
pub fn ocakavany_domov(tv: bool, domov: bool, bezal_pred: bool, hdmi: bool, tichy: bool) -> bool {
    tv && domov && bezal_pred && (hdmi || tichy)
}

/// Výsledok posudku.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Posudok {
    /// Zdravá – dôkazy (do riadku potvrdenia).
    Zdrava(String),
    /// Nezdravá – dôvod (návrat k predošlej verzii).
    Nezdrava(String),
}

/// Posudzovateľ medzi krokmi.
#[derive(Debug, Clone, Default)]
pub struct Posudzovatel {
    beh_s: f64,
    /// ako dlho Domov smel bežať
    smel_s: f64,
    /// ako dlho Domov beží súvisle (0 = nebeží)
    bezi_s: f64,
    bezal: bool,
    hotovo: bool,
    /// pády Domova pri predošlom kroku (od štartu KLÍČA)
    pady_naposledy: u32,
    /// pády Domova, ktoré pribudli v kroku, keď sa Domov vyžadoval – len tie rozhodujú (H330)
    pady_ratane: u32,
}

impl Posudzovatel {
    pub fn novy() -> Posudzovatel {
        Posudzovatel::default()
    }

    /// Jeden krok; `Some` práve raz – keď je rozhodnuté.
    pub fn krok(&mut self, v: &Vstup) -> Option<Posudok> {
        if self.hotovo {
            return None;
        }
        // dlhý krok (zdržaná slučka) sa neráta celý – čas zdravia má byť čas, keď slučka naozaj bežala
        let dt = v.dt_s.clamp(0.0, 30.0);
        self.beh_s += dt;
        if v.domov_ocakavany && v.domov_smie {
            self.smel_s += dt;
        }
        if v.domov_bezi {
            self.bezi_s += dt;
            self.bezal = true;
        } else {
            self.bezi_s = 0.0;
        }
        // H330: pád sa ráta, len keď sa Domov práve vyžaduje (televízor pripojený, pred aktualizáciou bežal)
        let pribudlo = v.pady_domova.saturating_sub(self.pady_naposledy);
        self.pady_naposledy = v.pady_domova;
        if v.domov_ocakavany {
            self.pady_ratane = self.pady_ratane.saturating_add(pribudlo);
        }
        let pady = self.pady_ratane;
        let udaje = format!(
            "beh_s:{:.0},domov:{},pady_domova:{}{},paniky:{}",
            self.beh_s,
            if !v.domov_ocakavany {
                "nema"
            } else if v.domov_bezi {
                "bezi"
            } else if self.bezal {
                "bezal"
            } else {
                "nebezi"
            },
            pady,
            // pády mimo času, keď sa Domov vyžadoval (bez televízora) – len na vedomie
            if v.pady_domova > pady {
                format!(",pady_bez_tv:{}", v.pady_domova - pady)
            } else {
                String::new()
            },
            v.paniky
        );
        let najviac_padov = if v.tichy { NAJVIAC_PADOV_DOMOVA_TICHY } else { NAJVIAC_PADOV_DOMOVA };
        let nezdrava = if v.domov_ocakavany && pady >= najviac_padov {
            Some("domov_pada")
        } else if v.domov_ocakavany && !self.bezal && self.smel_s >= DOMOV_NEBEZI_S {
            Some("domov_nebezi")
        } else {
            None
        };
        if let Some(d) = nezdrava {
            self.hotovo = true;
            return Some(Posudok::Nezdrava(format!("{d} ({udaje})")));
        }
        // Domov, ktorý smel bežať, musí bežať súvisle; ktorý nesmel (meranie drží obrazovku), sa neposudzuje
        let domov_ok = !v.domov_ocakavany || self.bezi_s >= DOMOV_STABILNE_S || self.smel_s == 0.0;
        if (self.beh_s >= NAJSKOR_S && domov_ok) || self.beh_s >= NAJNESKOR_S {
            self.hotovo = true;
            // v poslednej chvíli bez stabilného Domova: spadol raz a práve nebeží – dôkaz chyby je, zdravie nie
            if v.domov_ocakavany && self.smel_s > 0.0 && !v.domov_bezi && pady > 0 {
                return Some(Posudok::Nezdrava(format!("domov_po_pade_nebezi ({udaje})")));
            }
            return Some(Posudok::Zdrava(udaje));
        }
        None
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn tv() -> Vstup {
        Vstup { dt_s: 10.0, domov_ocakavany: true, domov_smie: true, domov_bezi: true, ..Vstup::default() }
    }

    /// Kroky po 10 s až do rozhodnutia; vráti (posudok, sekundy behu).
    fn az_do_konca(p: &mut Posudzovatel, v: &dyn Fn(f64) -> Vstup) -> (Posudok, f64) {
        for i in 1..=200 {
            let t = i as f64 * 10.0;
            if let Some(x) = p.krok(&v(t)) {
                return (x, t);
            }
        }
        panic!("posudok nerozhodol do 2000 s");
    }

    #[test]
    fn zdrava_krabicka_s_domovom_po_5_min() {
        let (p, t) = az_do_konca(&mut Posudzovatel::novy(), &|_| tv());
        assert!(matches!(&p, Posudok::Zdrava(u) if u.contains("domov:bezi")), "{p:?}");
        assert_eq!(t, NAJSKOR_S);
        // krabička bez Domova (meracia, server): stačí beh hlavnej slučky
        let (p, t) = az_do_konca(&mut Posudzovatel::novy(), &|_| Vstup { dt_s: 10.0, ..Vstup::default() });
        assert!(matches!(&p, Posudok::Zdrava(u) if u.contains("domov:nema")), "{p:?}");
        assert_eq!(t, NAJSKOR_S);
    }

    #[test]
    fn domov_ktory_nenabehne_alebo_pada_vrati_verziu() {
        // čierna obrazovka: Domov smie bežať, a nebeží
        let (p, t) = az_do_konca(&mut Posudzovatel::novy(), &|_| Vstup { domov_bezi: false, ..tv() });
        assert!(matches!(&p, Posudok::Nezdrava(d) if d.starts_with("domov_nebezi")), "{p:?}");
        assert_eq!(t, DOMOV_NEBEZI_S);
        // Domov padá: druhý pád = nezdravá hneď
        let (p, t) = az_do_konca(&mut Posudzovatel::novy(), &|t| Vstup {
            domov_bezi: t < 40.0,
            pady_domova: if t < 40.0 {
                0
            } else if t < 90.0 {
                1
            } else {
                2
            },
            ..tv()
        });
        assert!(matches!(&p, Posudok::Nezdrava(d) if d.starts_with("domov_pada")), "{p:?}");
        assert_eq!(t, 90.0);
        // jeden pád a potom Domov beží stabilne: zdravá, až keď beží súvisle 2 min (aj po 5. minúte)
        let (p, t) = az_do_konca(&mut Posudzovatel::novy(), &|t| Vstup {
            domov_bezi: !(250.0..=280.0).contains(&t),
            pady_domova: u32::from(t >= 250.0),
            ..tv()
        });
        assert!(matches!(&p, Posudok::Zdrava(u) if u.contains("pady_domova:1")), "{p:?}");
        assert_eq!(t, 280.0 + DOMOV_STABILNE_S);
        // spadol a do 10. minúty už nenabehol (pauza po páde): nezdravá
        let (p, t) = az_do_konca(&mut Posudzovatel::novy(), &|t| Vstup {
            domov_bezi: t < 200.0,
            pady_domova: u32::from(t >= 200.0),
            ..tv()
        });
        assert!(matches!(&p, Posudok::Nezdrava(d) if d.starts_with("domov_po_pade_nebezi")), "{p:?}");
        assert_eq!(t, NAJNESKOR_S);
    }

    /// **H330:** krabička sa po aktualizácii prenáša k televízoru – kým kábel HDMI nie je zasunutý, Domov bez
    /// obrazovky padá. Tie pády sa nerátajú: po zasunutí kábla sa verzia nevráti a potvrdí sa, keď Domov beží.
    #[test]
    fn pady_bez_televizora_verziu_nevratia() {
        // do 100. s bez televízora (Domov spadol 3×), potom televízor a Domov beží
        let (p, t) = az_do_konca(&mut Posudzovatel::novy(), &|t| Vstup {
            domov_ocakavany: t >= 100.0,
            domov_bezi: t >= 110.0,
            pady_domova: if t < 30.0 {
                0
            } else if t < 60.0 {
                1
            } else if t < 90.0 {
                2
            } else {
                3
            },
            ..tv()
        });
        assert!(
            matches!(&p, Posudok::Zdrava(u) if u.contains("pady_domova:0,pady_bez_tv:3")),
            "pády spred zasunutia kábla sa nerátajú: {p:?}"
        );
        assert_eq!(t, NAJSKOR_S);
        // pády po zasunutí kábla sa rátajú ďalej: dva = nezdravá
        let (p, _) = az_do_konca(&mut Posudzovatel::novy(), &|t| Vstup {
            domov_ocakavany: t >= 100.0,
            domov_bezi: false,
            pady_domova: if t < 120.0 {
                3
            } else if t < 150.0 {
                4
            } else {
                5
            },
            ..tv()
        });
        assert!(matches!(&p, Posudok::Nezdrava(d) if d.starts_with("domov_pada")), "{p:?}");
        // televízor celý čas odpojený: Domov padá, verzia je zdravá po 5 min behu (nevyžaduje sa)
        let (p, t) = az_do_konca(&mut Posudzovatel::novy(), &|t| Vstup {
            domov_ocakavany: false,
            domov_bezi: false,
            pady_domova: (t / 20.0) as u32,
            ..tv()
        });
        assert!(matches!(&p, Posudok::Zdrava(u) if u.contains("domov:nema")), "{p:?}");
        assert_eq!(t, NAJSKOR_S);
    }

    /// **H482 (audit Fable):** tichý štart – Domov sa vyžaduje (bez HDMI): beží súvisle 2 min → zdravá; nenabehne →
    /// nezdravá (návrat); spadne 3× → nezdravá, 2× a potom beží → zdravá. Bez Domova pred reštartom rozhoduje beh.
    #[test]
    fn h482_tichy_start_vyzaduje_domov() {
        let tichy = || Vstup { tichy: true, ..tv() };
        let (p, t) = az_do_konca(&mut Posudzovatel::novy(), &|_| tichy());
        assert!(matches!(&p, Posudok::Zdrava(u) if u.contains("domov:bezi")), "{p:?}");
        assert_eq!(t, NAJSKOR_S);
        // Domov v pohotovosti nenabehol – nezdravá (H470 by verziu potvrdil)
        let (p, t) = az_do_konca(&mut Posudzovatel::novy(), &|_| Vstup { domov_bezi: false, ..tichy() });
        assert!(matches!(&p, Posudok::Nezdrava(d) if d.starts_with("domov_nebezi")), "{p:?}");
        assert_eq!(t, DOMOV_NEBEZI_S);
        let pady = |t: f64| (t / 40.0) as u32;
        // 3 pády – nezdravá
        let (p, t) = az_do_konca(&mut Posudzovatel::novy(), &|t| Vstup {
            domov_bezi: t % 40.0 != 0.0,
            pady_domova: pady(t),
            ..tichy()
        });
        assert!(matches!(&p, Posudok::Nezdrava(d) if d.starts_with("domov_pada")), "{p:?}");
        assert_eq!(t, 120.0);
        // 2 pády a potom beží súvisle – pri tichom štarte zdravá (bežný štart by pri 2 pádoch vrátil)
        let dva =
            |t: f64| Vstup { domov_bezi: !(t == 40.0 || t == 80.0), pady_domova: pady(t).min(2), ..tichy() };
        let (p, _) = az_do_konca(&mut Posudzovatel::novy(), &dva);
        assert!(matches!(&p, Posudok::Zdrava(u) if u.contains("pady_domova:2")), "{p:?}");
        let (p, _) = az_do_konca(&mut Posudzovatel::novy(), &|t| Vstup { tichy: false, ..dva(t) });
        assert!(matches!(&p, Posudok::Nezdrava(_)), "bežný štart: 2 pády = návrat {p:?}");
        // pred reštartom Domov nebežal (domov_ocakavany = nie) – rozhoduje beh hlavnej slučky
        let (p, _) = az_do_konca(&mut Posudzovatel::novy(), &|_| Vstup {
            domov_ocakavany: false,
            domov_bezi: false,
            ..tichy()
        });
        assert!(matches!(&p, Posudok::Zdrava(u) if u.contains("domov:nema")), "{p:?}");
        assert!(ocakavany_domov(true, true, true, false, true), "tichý štart bez HDMI – Domov sa vyžaduje");
        assert!(!ocakavany_domov(true, true, true, false, false), "bežný štart bez HDMI – nie");
        assert!(ocakavany_domov(true, true, true, true, false));
        assert!(!ocakavany_domov(true, true, false, true, true), "Domov pred reštartom nebežal");
        assert!(!ocakavany_domov(false, true, true, true, true), "krabička bez TV");
    }

    #[test]
    fn domov_ktory_nesmie_bezat_sa_neposudzuje() {
        // meranie drží obrazovku celý čas (krabička bez odkladu merania): zdravá po 5 min behu
        let (p, t) = az_do_konca(&mut Posudzovatel::novy(), &|_| Vstup {
            domov_smie: false,
            domov_bezi: false,
            ..tv()
        });
        assert!(matches!(&p, Posudok::Zdrava(u) if u.contains("domov:nebezi")), "{p:?}");
        assert_eq!(t, NAJSKOR_S);
        // Domov smel až od 250. s (film skúšky) a nabehol v 480. s: v 5. minúte ešte zdravá nie je (smel a nebeží),
        // nezdravá tiež nie (nebeží menej ako 4 min) – zdravá, až keď beží súvisle 2 min
        let (p, t) = az_do_konca(&mut Posudzovatel::novy(), &|t| Vstup {
            domov_smie: t > 250.0,
            domov_bezi: t >= 480.0,
            ..tv()
        });
        assert!(matches!(p, Posudok::Zdrava(_)), "{p:?}");
        assert_eq!(t, 590.0);
        // paniky vlákien verziu nevracajú, sú v údajoch
        let (p, _) = az_do_konca(&mut Posudzovatel::novy(), &|_| Vstup { paniky: 3, ..tv() });
        assert!(matches!(&p, Posudok::Zdrava(u) if u.contains("paniky:3")), "{p:?}");
        // rozhodnutie príde práve raz; zdržaná slučka (krok 5 min) sa ráta najviac ako 30 s
        let mut z = Posudzovatel::novy();
        assert_eq!(z.krok(&Vstup { dt_s: 300.0, ..tv() }), None);
        let _ = az_do_konca(&mut z, &|_| tv());
        assert_eq!(z.krok(&tv()), None);
    }
}
