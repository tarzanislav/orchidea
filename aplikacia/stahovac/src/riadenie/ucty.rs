//! **Účty na sťahovanie v riadení** (H476) – Nastavenia → Sťahovanie → „Účty na sťahovanie“: zoznam účtov
//! (pridať, zmeniť údaje, premenovať, poradie ▲▼, odstrániť s potvrdením) a strop súbežných sťahovaní. Účet sa
//! pridáva tou istou obrazovkou pridania zdroja ako pri prvom spustení (Xtream Codes; ďalšie spôsoby čoskoro),
//! pred uložením sa overí (`player_api.php`, pracovník na pozadí) a uloží zašifrovane ([`crate::ucty_stahovania`]).
//! Na obrazovke je len meno od vlastníka a stav („aktívny do …“) – nikdy server, meno ani heslo.
//!
//! **H476b:** výbery relácií z Večernice ([`crate::na_stiahnutie`]) – kontrola priečinka pri štarte (po načítaní
//! staníc), pri aktivovaní okna a pri otvorení sekcie Na stiahnutie; nové relácie sa pridajú k označeným (z TV
//! programu) a prejdú tou istou cestou (plán archívu, sonda a výber stôp; budúce čakajú do odvysielania).

use super::udaje::Volba;
use super::{Obrazovka, Riadenie, pole_volby, pridanie};
use crate::katalog::StavUctu;
use crate::rad::UcetRadu;
use crate::rozpracovane::{Podklad, Rozpracovane, Zdroj};
use crate::ucet::Ucet;
use crate::ucty_stahovania::{NAJVIAC_SUBEZNE, NAJVIAC_UCTOV, StavOverenia};
use lyra_iptv::Chyba;
use orchidea_tv::Kluc;
use orchidea_tv::iptv::{ChybaZdroja, PrikazZdroja, UdalostZdroja, ZadanyZdroj};
use orchidea_tv::otazka::{Otazka, Volba as VolbaOtazky};
use orchidea_tv::tvprogram::{ObrazovkaVolieb, PrikazVolieb};
use orchidea_tv::udalosti::Mys;
use orchidea_tv::zadanie::ZadanieTextu;

/// Nadpis zoznamu účtov.
const NADPIS: &str = "Účty na sťahovanie";
/// Riadky zoznamu pred účtami (pridať, strop súbežných).
const PRED_UCTAMI: usize = 2;
/// Voľby jedného účtu.
const AKCIE: [&str; 5] = ["Zmeniť údaje", "Premenovať", "Posunúť vyššie ▲", "Posunúť nižšie ▼", "Odstrániť"];

/// Dátum `d. m. rrrr` (UTC) – platnosť účtu.
fn datum(t: i64) -> String {
    let (r, m, d) = orchidea_pomocky::datum::datum_z_dni(t.div_euclid(86_400));
    format!("{d}. {m}. {r}")
}

/// Stav účtu na obrazovku (bez servera, mena a hesla).
pub fn text_stavu(s: &StavOverenia) -> String {
    match s {
        StavOverenia::Neovereny => "neoverený".into(),
        StavOverenia::Aktivny(Some(d)) => format!("aktívny do {}", datum(*d)),
        StavOverenia::Aktivny(None) => "aktívny".into(),
        StavOverenia::Chyba(e) => format!("chyba overenia: {e}"),
    }
}

impl Riadenie {
    /// Účty na sťahovanie pre rad (v poradí) – a účet na pozeranie; strop z nastavení.
    pub(super) fn nastav_ucty_radu(&self) {
        let v: Vec<UcetRadu> = self
            .ucty
            .ucty
            .iter()
            .map(|u| UcetRadu { id: u.id, meno: u.meno.clone(), ucet: u.ucet.clone() })
            .collect();
        self.rad.nastav_ucty(self.ucet.clone(), v, self.nastavenia.subezne);
    }

    /// Hodnota riadku „Účty na sťahovanie“ v Nastaveniach.
    pub(super) fn suhrn_uctov(&self) -> String {
        match self.ucty.ucty.len() {
            0 => "žiadne – sťahuje sa účtom na pozeranie (OK – pridať)".into(),
            n => format!(
                "{} · súbežne najviac {}",
                self.ucty.ucty.iter().map(|u| u.meno.as_str()).collect::<Vec<_>>().join(", "),
                self.nastavenia.subezne.min(n as u32)
            ),
        }
    }

    fn riadky_uctov(&self) -> Vec<(String, String)> {
        let mut v = vec![
            (
                "Pridať účet na sťahovanie".to_string(),
                "Xtream Codes · ďalšie spôsoby prihlásenia čoskoro".into(),
            ),
            (
                "Súbežné sťahovania – najviac".to_string(),
                format!("{} (každé iným účtom; OK – zmeniť 1 až {NAJVIAC_SUBEZNE})", self.nastavenia.subezne),
            ),
        ];
        for (i, u) in self.ucty.ucty.iter().enumerate() {
            v.push((format!("{}. {}", i + 1, u.meno), format!("{} · OK – možnosti", text_stavu(&u.stav))));
        }
        if self.ucty.ucty.is_empty() {
            v.push(("Bez účtov na sťahovanie".into(), "sťahuje sa účtom na pozeranie, po jednom".into()));
        }
        v
    }

    fn riadky_akcii(&self, i: usize) -> Vec<(String, String)> {
        let Some(u) = self.ucty.ucty.get(i) else { return Vec::new() };
        let hodnoty = [
            "server, meno a heslo (overí sa)".to_string(),
            u.meno.clone(),
            format!("{}. v poradí", i + 1),
            format!("{}. v poradí", i + 1),
            "s potvrdením".into(),
        ];
        AKCIE.iter().zip(hodnoty).map(|(a, h)| (a.to_string(), h)).collect()
    }

    /// Otvorí zoznam účtov na sťahovanie.
    pub(super) fn otvor_ucty(&mut self) {
        let o = ObrazovkaVolieb::nova(self.st, NADPIS, self.riadky_uctov());
        self.otvor(Obrazovka::Ucty(Box::new(o), None));
    }

    /// Obnoví riadky zoznamu (alebo volieb účtu) po zmene.
    fn obnov_ucty(&mut self) {
        let riadky = match &self.obrazovka {
            Obrazovka::Ucty(_, None) => self.riadky_uctov(),
            Obrazovka::Ucty(_, Some(i)) => self.riadky_akcii(*i),
            _ => return,
        };
        if let Obrazovka::Ucty(o, _) = &mut self.obrazovka {
            o.vymen_riadky(riadky);
        }
        self.zmena = true;
    }

    /// Zoznam účtov po zmene: uložiť, rad, obrazovky.
    fn po_zmene_uctov(&mut self) {
        if let Err(e) = self.ucty.uloz(&self.priecinok) {
            self.hlas(format!("Zoznam účtov sa nepodarilo uložiť ({e})."));
        }
        self.nastav_ucty_radu();
        self.obnov_ucty();
        self.obnov_zoznam_pod();
        self.obnov_stahovanie();
    }

    /// Kláves na obrazovkách účtov (zoznam, potvrdenie odstránenia, pridanie).
    pub(super) fn kluc_uctov(&mut self, k: Kluc) {
        match &mut self.obrazovka {
            Obrazovka::Ucty(o, vyber) => {
                let vyber = *vyber;
                let (p, prekresli) = o.kluc(k);
                self.zmena |= prekresli;
                if let Some(p) = p {
                    self.prikaz_uctov(p, vyber);
                }
            }
            Obrazovka::Odstranit(o, i) => {
                let i = *i;
                let v = o.kluc(k);
                self.zmena = true;
                match v {
                    VolbaOtazky::Tlacidlo(0) => self.odstran_ucet(i),
                    VolbaOtazky::Tlacidlo(_) | VolbaOtazky::Spat => self.spat_obrazovka(),
                    _ => {}
                }
            }
            Obrazovka::PridanieStahovania(z, kam) => {
                let kam = *kam;
                let o = z.udalost(UdalostZdroja::Kluc(k));
                self.zmena |= o.prekresli.is_some();
                match o.prikaz {
                    Some(PrikazZdroja::Uloz(zadany)) => self.uloz_zdroj_stahovania(zadany, kam),
                    Some(PrikazZdroja::ZrusOverenie) => self.overovany_stahovania = None,
                    Some(PrikazZdroja::Zavriet) => self.spat_obrazovka(),
                    None => {}
                }
            }
            _ => {}
        }
    }

    /// Potvrdené odstránenie účtu na sťahovanie `i` (otázka na TV aj v okne PC – H486).
    pub(super) fn odstran_ucet(&mut self, i: usize) {
        let meno = self.ucty.ucty.get(i).map(|u| u.meno.clone()).unwrap_or_default();
        let r = self.ucty.odstran(&self.priecinok, &self.ulozisko_uctov, i);
        // potvrdenie a voľby účtu preč – späť na zoznam
        self.spat_obrazovka();
        self.spat_obrazovka();
        match r {
            Ok(()) => self.hlas(format!("{meno} je odstránený.")),
            Err(e) => self.hlas(format!("{meno}: súbor sa nepodarilo zmazať ({e}).")),
        }
        self.po_zmene_uctov();
    }

    /// Myš na zozname účtov.
    pub(super) fn mys_uctov(&mut self, m: Mys) -> bool {
        if let Obrazovka::Ucty(o, vyber) = &mut self.obrazovka {
            let vyber = *vyber;
            let (p, prekresli) = o.mys(m);
            self.zmena |= prekresli;
            if let Some(p) = p {
                self.prikaz_uctov(p, vyber);
            }
        }
        self.zmena
    }

    pub(super) fn prikaz_uctov(&mut self, p: PrikazVolieb, vyber: Option<usize>) {
        let i = match p {
            PrikazVolieb::Zavriet => return self.spat_obrazovka(),
            PrikazVolieb::Zmen(i) => i,
        };
        match (vyber, i) {
            (None, 0) => {
                if self.ucty.ucty.len() >= NAJVIAC_UCTOV {
                    return self.hlas(format!("Najviac {NAJVIAC_UCTOV} účtov na sťahovanie."));
                }
                self.otvor_pridanie_stahovania(None);
            }
            (None, 1) => {
                self.nastavenia.subezne = self.nastavenia.subezne % NAJVIAC_SUBEZNE + 1;
                self.uloz_nastavenia();
                self.po_zmene_uctov();
            }
            (None, i) if i - PRED_UCTAMI < self.ucty.ucty.len() => {
                let o = ObrazovkaVolieb::nova(self.st, &self.ucty.ucty[i - PRED_UCTAMI].meno, Vec::new());
                self.otvor(Obrazovka::Ucty(Box::new(o), Some(i - PRED_UCTAMI)));
                self.obnov_ucty();
            }
            (Some(u), 0) => self.otvor_pridanie_stahovania(Some(u)),
            (Some(u), 1) => {
                self.ucet_v_uprave = Some(u);
                let p = self.ucty.ucty.get(u).map(|x| x.meno.clone()).unwrap_or_default();
                let z = ZadanieTextu::nove(self.st, pole_volby(Volba::MenoUctu), Some(&p)).s_najdlhsou(40);
                self.otvor(Obrazovka::Zadanie(Box::new(z), Volba::MenoUctu));
            }
            (Some(u), 2 | 3) => {
                let novy = self.ucty.posun(u, i == 2);
                if let Obrazovka::Ucty(_, vyber) = &mut self.obrazovka {
                    *vyber = Some(novy);
                }
                self.po_zmene_uctov();
            }
            (Some(u), 4) => {
                let meno = self.ucty.ucty.get(u).map(|x| x.meno.clone()).unwrap_or_default();
                let o = Otazka::nova(
                    self.st,
                    format!("Odstrániť {meno}?"),
                    vec![
                        "Účet sa zmaže z tohto počítača. Sťahovanie ním rozpracované sa ponúkne začať znova iným účtom."
                            .into(),
                    ],
                    vec!["Odstrániť".into(), "Ponechať".into()],
                    1,
                );
                self.otvor(Obrazovka::Odstranit(Box::new(o), u));
            }
            _ => {}
        }
    }

    /// Zoznam účtov pod voľbami účtu (v zásobníku Späť) – po zmene poradia alebo mena.
    fn obnov_zoznam_pod(&mut self) {
        let r = self.riadky_uctov();
        if let Some(Obrazovka::Ucty(o, None)) = self.spat.last_mut() {
            o.vymen_riadky(r);
        }
    }

    fn otvor_pridanie_stahovania(&mut self, kam: Option<usize>) {
        self.overovany_stahovania = None;
        self.otvor(Obrazovka::PridanieStahovania(Box::new(pridanie(self.st)), kam));
        self.hlas(
            "Účet len na sťahovanie: Xtream Codes (server, meno, heslo) – overí sa a uloží zašifrovane.",
        );
    }

    pub(super) fn uloz_zdroj_stahovania(&mut self, z: ZadanyZdroj, kam: Option<usize>) {
        let ucet = match &z {
            ZadanyZdroj::Xtream { server, meno, heslo, .. } => Ucet::novy(server, meno, heslo).ok(),
            ZadanyZdroj::M3u { adresa, .. } => lyra_iptv::Zdroj::xtream_z_adresy(adresa)
                .and_then(|x| x.prihlasenie())
                .and_then(|p| Ucet::novy(&p.server, &p.meno, &p.heslo).ok()),
        };
        let chyba = |r: &mut Riadenie, ch: ChybaZdroja, t: &str| {
            if let Obrazovka::PridanieStahovania(p, _) = &mut r.obrazovka {
                p.udalost(UdalostZdroja::Chyba(ch));
            }
            r.hlas(t.to_string());
        };
        let Some(u) = ucet else {
            return chyba(self, ChybaZdroja::Adresa, "Zadaj Xtream Codes (server, meno, heslo).");
        };
        if self.ucet.as_ref().is_some_and(|p| p.odtlacok() == u.odtlacok()) {
            return chyba(
                self,
                ChybaZdroja::Prihlasenie,
                "To je účet na pozeranie – na sťahovanie zadaj iný účet (inak by sťahovanie rušilo pozeranie).",
            );
        }
        if self.ucty.obsahuje(u.odtlacok(), kam) {
            return chyba(self, ChybaZdroja::Prihlasenie, "Tento účet už je medzi účtami na sťahovanie.");
        }
        self.overovany_stahovania = Some(kam);
        self.pracovnik.poziadaj(crate::pracovnik::Poziadavka::OverStahovanie(u));
    }

    /// Výsledok overenia účtu na sťahovanie: platný sa uloží (zašifrovane) a obrazovka sa vráti na zoznam.
    pub(super) fn overenie_stahovania(&mut self, u: Ucet, r: Result<StavUctu, Chyba>) {
        let Some(kam) = self.overovany_stahovania.take() else { return };
        if !matches!(self.obrazovka, Obrazovka::PridanieStahovania(..)) {
            return;
        }
        match r {
            Ok(st) => match self.ucty.uloz_ucet(
                &self.priecinok,
                &self.ulozisko_uctov,
                kam,
                u,
                StavOverenia::Aktivny(st.aktivny_do),
            ) {
                Ok(i) => {
                    self.spat_obrazovka();
                    let meno = self.ucty.ucty[i].meno.clone();
                    let obsadeny = if st.obsadeny { " Účet sa práve používa inde." } else { "" };
                    self.hlas(format!("{meno} je overený a uložený (zašifrovaný len pre teba).{obsadeny}"));
                    self.po_zmene_uctov();
                }
                Err(e) => {
                    if let Obrazovka::PridanieStahovania(p, _) = &mut self.obrazovka {
                        p.udalost(UdalostZdroja::Chyba(ChybaZdroja::Adresa));
                    }
                    self.hlas(format!("Účet je overený, no nepodarilo sa ho uložiť ({e})."));
                }
            },
            Err(e) => {
                let ch = match e {
                    Chyba::Prihlasenie(_) => ChybaZdroja::Prihlasenie,
                    _ => ChybaZdroja::Adresa,
                };
                if let Obrazovka::PridanieStahovania(p, _) = &mut self.obrazovka {
                    p.udalost(UdalostZdroja::Chyba(ch));
                }
                self.hlas(crate::rozhranie::text_chyby(&e));
            }
        }
    }

    /// Nové meno účtu (zadanie).
    pub(super) fn uloz_meno_uctu(&mut self, t: &str) -> Option<&'static str> {
        let t = t.trim();
        if t.is_empty() || t.chars().count() > 40 {
            return Some("stiahnutie.nastavenie.chyba_mena");
        }
        if let Some(u) = self.ucet_v_uprave.take().and_then(|i| self.ucty.ucty.get_mut(i)) {
            u.meno = t.to_string();
        }
        None
    }

    /// Po zadaní mena: späť na voľby účtu a obnoviť zoznamy.
    pub(super) fn po_mene_uctu(&mut self) {
        self.spat_obrazovka();
        if let Obrazovka::Ucty(o, Some(i)) = &mut self.obrazovka
            && let Some(u) = self.ucty.ucty.get(*i)
        {
            **o = ObrazovkaVolieb::nova(self.st, &u.meno, Vec::new());
        }
        self.po_zmene_uctov();
    }

    /// Podklad na prevod relácie archívu (meno a `epg_channel_id` stanice účtu na pozeranie).
    pub(super) fn s_podkladom(&self, mut z: Rozpracovane) -> Rozpracovane {
        if let Zdroj::Archiv { stream_id, .. } = z.zdroj
            && z.podklad.stanica.is_none()
            && let Some(s) = self.stanice.iter().find(|s| s.id == stream_id)
        {
            z.podklad = Podklad { stanica: Some(s.meno.clone()), epg: s.epg_id.clone() };
        }
        z
    }

    /// Stanice prišli: podklad aj rozpracovaným v rade (z minula – stanice ešte neboli).
    pub(super) fn dopln_podklady(&self) {
        let st = &self.stanice;
        self.rad.dopln_podklady(&|id| {
            st.iter()
                .find(|s| s.id == id)
                .map(|s| Podklad { stanica: Some(s.meno.clone()), epg: s.epg_id.clone() })
        });
    }

    // ----------------------------------------------------------------------- H476b: výbery z Večernice

    /// **H476b:** okno sa aktivovalo – skontroluje priečinok výberov z Večernice; `true` = prekresliť.
    pub fn aktivovane(&mut self) -> bool {
        self.skontroluj_vecernicu();
        self.zmena
    }

    /// **H476b:** nové výbery z Večernice → označené relácie (z TV programu) → návrh. Len keď sú známe stanice
    /// (kľúč stanice sa určí podľa trvalého označenia, kľúča služby alebo mena stanice).
    pub(super) fn skontroluj_vecernicu(&mut self) {
        if self.stanice.is_empty() {
            return;
        }
        let v = self.vecernica.skontroluj(&self.nastavenia.na_stiahnutie);
        if let Some((m, e)) = v.odmietnute.first()
            && self.vecernica_hlasene.insert(m.clone())
        {
            self.hlas(format!("Výber z Večernice {m} sa nedá prečítať ({e})."));
        }
        if v.suborov == 0 {
            return;
        }
        let mut pridane = 0;
        let mut bez_trvaleho = false;
        for mut r in v.relacie {
            let st = self.kluc_stanice_vecernice(&r);
            bez_trvaleho |= st.is_none() && r.id_stanice.is_some();
            if let Some(k) = st {
                r.stanica = k;
            }
            pridane += usize::from(self.oznacene.oznac(r));
        }
        if bez_trvaleho && !self.katalog_vyziadany {
            // trvalé označenia staníc (katalóg Večernice) presunú relácie na stanice služby, keď prídu
            self.katalog_vyziadany = true;
            self.pracovnik.poziadaj(crate::pracovnik::Poziadavka::KatalogStanic);
        }
        if let Err(e) = self.vecernica.uloz(&self.priecinok.join("pamat")) {
            self.hlas(format!("Spracované výbery z Večernice sa nepodarilo uložiť ({e})."));
        }
        self.uloz_oznacene();
        self.synchronizuj_navrh();
        if pridane > 0 {
            self.hlas(format!(
                "Z Večernice: {pridane} relácií na stiahnutie – sú v časti Na stiahnutie (budúce čakajú do odvysielania)."
            ));
        }
        self.obnov_stahovanie();
    }

    /// Kľúč stanice služby pre reláciu z Večernice: trvalé označenie, kľúč služby (`x42`), meno stanice.
    fn kluc_stanice_vecernice(&self, r: &orchidea_tvprogram::oznacene::OznacenaRelacia) -> Option<String> {
        if let Some(t) = &r.id_stanice
            && let Some((k, _)) = self.trvale.iter().find(|(_, x)| x == t)
        {
            return Some(k.clone());
        }
        if let Some(id) = r.stanica.strip_prefix('x').and_then(|x| x.parse::<u64>().ok())
            && self.stanice.iter().any(|s| s.id == id)
        {
            return Some(r.stanica.clone());
        }
        let meno = crate::prevod::normalizuj(r.nazov_stanice.as_deref()?).0;
        let v: Vec<_> =
            self.stanice.iter().filter(|s| crate::prevod::normalizuj(&s.meno).0 == meno).collect();
        (v.len() == 1).then(|| format!("x{}", v[0].id))
    }
}
