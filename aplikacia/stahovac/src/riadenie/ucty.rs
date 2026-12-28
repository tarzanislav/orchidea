//! **Účty na sťahovanie v riadení** (H476) – Nastavenia → Sťahovanie → „Účty na sťahovanie“: zoznam účtov
//! (pridať, zmeniť údaje, premenovať, poradie ▲▼, odstrániť s potvrdením) a strop súbežných sťahovaní. Účet sa
//! pridáva tou istou obrazovkou pridania zdroja ako pri prvom spustení (Xtream Codes; ďalšie spôsoby čoskoro),
//! pred uložením sa overí (`player_api.php`, pracovník na pozadí) a uloží zašifrovane ([`crate::ucty_stahovania`]).
//! Na obrazovke je len meno od vlastníka a stav („aktívny do …“) – nikdy server, meno ani heslo.
//!
//! **H476b:** výbery relácií z Večernice ([`crate::na_stiahnutie`]) – kontrola priečinka pri štarte (po načítaní
//! staníc), pri aktivovaní okna, pri otvorení sekcie Na stiahnutie a priebežne; nové relácie sa pridajú k označeným (z TV
//! programu) a prejdú tou istou cestou (plán archívu, sonda a výber stôp; budúce čakajú do odvysielania).
//! Čo sa s nimi deje, sa zapisuje späť pre Večernicu ([`crate::stav_relacii`]); čo sa nedá stiahnuť, sa povie.

use super::udaje::Volba;
use super::{Obrazovka, Riadenie, pole_volby, pridanie};
use crate::katalog::StavUctu;
use crate::rad::UcetRadu;
use crate::rozpracovane::{Podklad, Rozpracovane, Zdroj};
use crate::stav_relacii::{Prevzata, StavRelacie};
use crate::ucet::Ucet;
use crate::ucty_stahovania::{NAJVIAC_SUBEZNE, NAJVIAC_UCTOV, StavOverenia};
use lyra_iptv::Chyba;
use orchidea_tv::Kluc;
use orchidea_tv::iptv::{ChybaZdroja, PrikazZdroja, UdalostZdroja, ZadanyZdroj};
use orchidea_tv::otazka::{Otazka, Volba as VolbaOtazky};
use orchidea_tv::tvprogram::{ObrazovkaVolieb, PrikazVolieb};
use orchidea_tv::udalosti::Mys;
use orchidea_tv::zadanie::ZadanieTextu;
use std::time::{Duration, Instant};

/// Nadpis zoznamu účtov.
const NADPIS: &str = "Účty na sťahovanie";
/// Najčastejšie prezretie priečinka výberov z Večernice a obnova stavu jej relácií.
const ODSTUP_PRIECINKA: Duration = Duration::from_secs(15);
const ODSTUP_STAVU: Duration = Duration::from_secs(2);
/// Dôvody, ktoré človek pozná (odobral ju sám; chyba je pri úlohe v Sťahovaní) – zvlášť sa nehlásia.
const ODOBRATA: &str = "Odobratá v ORCHIDEI.";
const NEPODARILO_SA: &str = "Stiahnutie sa nepodarilo. Viac je v ORCHIDEI.";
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

/// Program zložený z verejných stránok staníc (`program-stanic`, zapíše ho rozhranie).
pub(super) const SUBOR_VEREJNEHO: &str = "program-verejny.json";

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
        self.obnov_stav_vecernice();
        self.zosulad_moje_stanice();
        self.skontroluj_tituly();
        self.obnov_tituly();
        self.krok_vymeny(true);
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
        for r in &v.znova {
            self.stav_vecernice.pridaj_pod_inym_klucom(r);
        }
        // znova poslaná relácia, ktorá sa nedala stiahnuť (alebo ju človek odobral), sa skúsi ešte raz
        let znova = v
            .znova
            .into_iter()
            .filter(|r| matches!(self.stav_vecernice.stav(r), Some(StavRelacie::Nejde(_))));
        let relacie: Vec<_> = v.relacie.into_iter().chain(znova.collect::<Vec<_>>()).collect();
        for mut r in relacie {
            self.stav_vecernice.pridaj(&r);
            let st =
                self.kluc_stanice_vecernice(&r.stanica, r.id_stanice.as_deref(), r.nazov_stanice.as_deref());
            bez_trvaleho |= st.is_none() && r.id_stanice.is_some();
            let znama = st.is_some();
            if let Some(k) = st {
                r.stanica = k;
            }
            pridane += usize::from(self.oznacene.oznac(r) && znama);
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
    pub(super) fn kluc_stanice_vecernice(
        &self,
        stanica: &str,
        trvale: Option<&str>,
        meno: Option<&str>,
    ) -> Option<String> {
        if let Some(t) = trvale
            && let Some((k, _)) = self.trvale.iter().find(|(_, x)| x == t)
        {
            return Some(k.clone());
        }
        if let Some(id) = stanica.strip_prefix('x').and_then(|x| x.parse::<u64>().ok())
            && self.stanice.iter().any(|s| s.id == id)
        {
            return Some(stanica.to_string());
        }
        let meno = crate::prevod::normalizuj(meno?).0;
        let v: Vec<_> =
            self.stanice.iter().filter(|s| crate::prevod::normalizuj(&s.meno).0 == meno).collect();
        (v.len() == 1).then(|| format!("x{}", v[0].id))
    }

    /// Priebežné sledovanie (volá sa pri každom spracovaní): priečinok Večernice najviac raz za
    /// [`ODSTUP_PRIECINKA`], stav relácií najviac raz za [`ODSTUP_STAVU`].
    pub(super) fn sleduj_vecernicu(&mut self) {
        let uz = |k: Option<Instant>, o: Duration| k.is_none_or(|k| k.elapsed() >= o);
        // zmena v priečinku hneď, inak pravidelne (poistka)
        let hned = self.sledovac.vezmi_zmenu() && !self.stanice.is_empty();
        if hned || uz(self.vecernica_kedy, ODSTUP_PRIECINKA) {
            self.vecernica_kedy = Some(Instant::now());
            self.skontroluj_vecernicu();
            self.zosulad_moje_stanice();
            self.skontroluj_tituly();
            let subor = self.nastavenia.na_stiahnutie.join(crate::program_vecernice::SUBOR);
            self.program_vecernice.skontroluj(&subor, &self.zobud);
            // čo už Večernica stiahla, sa druhý raz nesťahuje; s IPTV má program poskytovateľ
            self.program_verejny.skontroluj(&self.priecinok.join("pamat").join(SUBOR_VEREJNEHO), &self.zobud);
            self.verejne_stranky.zapni(self.ucet.is_none() && !self.program_vecernice.cerstvy());
        }
        if hned || uz(self.stav_vecernice_kedy, ODSTUP_STAVU) {
            self.obnov_tituly();
            self.obnov_stav_vecernice();
            self.krok_vymeny(false);
        }
    }

    /// Číslo stanice služby zo spoločného zoznamu (pole `stanica` platí len v programe, ktorý ho zapísal).
    fn cislo_mojej_stanice(&self, s: &crate::moje_stanice::Moja) -> Option<u64> {
        let k = self.kluc_stanice_vecernice("", s.id_stanice.as_deref(), Some(&s.nazov))?;
        k.strip_prefix('x')?.parse().ok()
    }

    /// Moje TV stanice: obľúbené v ORCHIDEI a Môj program vo Večernici sú jeden zoznam, platí posledná zmena.
    pub(super) fn zosulad_moje_stanice(&mut self) {
        use crate::moje_stanice::{Moja, Zmena};
        if self.stanice.is_empty() {
            return;
        }
        let mut m = std::mem::take(&mut self.moje_stanice);
        let najdi = |s: &Moja| self.cislo_mojej_stanice(s);
        let popis = |id: u64| {
            let stanica = format!("x{id}");
            Moja {
                id: Some(id),
                id_stanice: self.trvale.iter().find(|(k, _)| *k == stanica).map(|x| x.1.clone()),
                nazov: self
                    .stanice
                    .iter()
                    .find(|s| s.id == id)
                    .map_or_else(|| stanica.clone(), |s| s.meno.clone()),
                stanica,
            }
        };
        let zmena = m.skontroluj(
            &self.nastavenia.na_stiahnutie,
            &self.priecinok.join("pamat"),
            &self.oblubene.stanice,
            self.teraz(),
            &najdi,
            &popis,
        );
        // stanice, ktoré sa podľa mena nenašli, môže nájsť katalóg trvalých označení
        let treba_katalog = m.zoznam().stanice.iter().any(|s| s.id.is_none() && s.id_stanice.is_some());
        self.moje_stanice = m;
        if treba_katalog && !self.katalog_vyziadany {
            self.katalog_vyziadany = true;
            self.pracovnik.poziadaj(crate::pracovnik::Poziadavka::KatalogStanic);
        }
        if let Some(Zmena::Prevzate { cisla, nenajdene }) = zmena {
            let n = cisla.len();
            self.oblubene.stanice = cisla;
            let _ = self.oblubene.uloz(&self.priecinok);
            let caka = if nenajdene > 0 {
                format!(" V zozname IPTV sa nenašli: {nenajdene}.")
            } else {
                String::new()
            };
            self.hlas(format!("Moje TV stanice sú spoločné s Večernicou, spolu {n}.{caka}"));
        }
    }

    /// Stav relácií z Večernice podľa označených, frontu a sťahovania → súbor `stav-relacii.json`. Čo sa nedá
    /// stiahnuť, sa povie (raz) a ostane vypísané vo fronte.
    pub(super) fn obnov_stav_vecernice(&mut self) {
        self.stav_vecernice_kedy = Some(Instant::now());
        // kým stanice neprišli, nevie sa nič nové
        if self.stanice.is_empty() || self.stav_vecernice.je_prazdny() {
            return;
        }
        let teraz = self.teraz();
        self.stav_vecernice.vycisti(teraz);
        if !self.katalog_vyziadany
            && self.stav_vecernice.relacie().iter().any(|r| {
                r.id_stanice.is_some()
                    && r.stav != StavRelacie::Hotove
                    && self
                        .kluc_stanice_vecernice(
                            &r.stanica,
                            r.id_stanice.as_deref(),
                            r.nazov_stanice.as_deref(),
                        )
                        .is_none()
            })
        {
            self.katalog_vyziadany = true;
            self.pracovnik.poziadaj(crate::pracovnik::Poziadavka::KatalogStanic);
        }
        let ulohy = self.rad.snimka();
        let stavy =
            self.stav_vecernice.relacie().iter().map(|r| self.stav_prevzatej(r, teraz, &ulohy)).collect();
        let nejde: Vec<_> = self.stav_vecernice.nastav(stavy).into_iter().filter(vidna_nedostupna).collect();
        if let Some(r) = nejde.first()
            && let StavRelacie::Nejde(d) = &r.stav
        {
            let dalsie = if nejde.len() > 1 { format!(" Spolu {}.", nejde.len()) } else { String::new() };
            self.hlas(format!("Z Večernice sa nedá stiahnuť: {}. {d}{dalsie}", r.nazov));
        }
        // neúspešný zápis (napríklad súbor práve číta iný program) sa zopakuje pri ďalšom kole
        let _ =
            self.stav_vecernice.uloz(&self.priecinok.join("pamat"), &self.nastavenia.na_stiahnutie, teraz);
    }

    fn stav_prevzatej(&self, r: &Prevzata, teraz: i64, ulohy: &[crate::rad::Uloha]) -> StavRelacie {
        use crate::rad::StavUlohy;
        let hotova = r.stav == StavRelacie::Hotove;
        let k = self.kluc_stanice_vecernice(&r.stanica, r.id_stanice.as_deref(), r.nazov_stanice.as_deref());
        let Some((k, s)) = k.and_then(|k| {
            let id = k.strip_prefix('x')?.parse::<u64>().ok()?;
            Some((k, self.stanice.iter().find(|s| s.id == id)?))
        }) else {
            if hotova {
                return StavRelacie::Hotove;
            }
            // trvalé označenia staníc ešte len prídu (katalóg) – zatiaľ sa nič nemení
            if r.id_stanice.is_some() && !self.katalog_prisiel {
                return r.stav.clone();
            }
            let m = r.nazov_stanice.as_deref().unwrap_or(&r.stanica);
            return StavRelacie::Nejde(format!("Stanica {m} sa v zozname IPTV nenašla."));
        };
        let kluc = format!("archiv:{}:{}", s.id, r.od);
        if let Some(u) = ulohy.iter().find(|u| u.kluc() == kluc) {
            let podiel = u.pokrok.podiel().map_or(0, |p| (p * 100.0) as u8);
            return match &u.stav {
                StavUlohy::Hotova => StavRelacie::Hotove,
                // po piatich percentách, aby sa súbor neprepisoval každú chvíľu
                StavUlohy::Bezi | StavUlohy::Caka => StavRelacie::Stahuje(podiel / 5 * 5),
                StavUlohy::Pozastavena => StavRelacie::Pripravene,
                StavUlohy::Chyba(_) => StavRelacie::Nejde(NEPODARILO_SA.into()),
            };
        }
        if self.navrh.iter().any(|p| p.zaznam.kluc() == kluc) {
            return StavRelacie::Pripravene;
        }
        if hotova {
            return StavRelacie::Hotove;
        }
        if s.archiv_dni == 0 {
            return StavRelacie::Nejde(format!("Stanica {} nemá archív.", s.meno));
        }
        if r.od < teraz - i64::from(s.archiv_dni) * 86_400 {
            return StavRelacie::Nejde(format!(
                "V archíve stanice už nie je, uchováva {} dní.",
                s.archiv_dni
            ));
        }
        if !self.oznacene.je_oznacena(&k, r.od) {
            return StavRelacie::Nejde(ODOBRATA.into());
        }
        StavRelacie::Caka
    }

    /// Relácie z Večernice, ktoré sa nedajú stiahnuť (do frontu, kým ich človek neskryje).
    pub(super) fn nedostupne_z_vecernice(&self) -> impl Iterator<Item = &Prevzata> {
        self.stav_vecernice.relacie().iter().filter(|r| !r.skryta && vidna_nedostupna(r))
    }

    pub(super) fn skry_nedostupnu(&mut self, kluc: &str) -> bool {
        self.zmena = true;
        let ano = self.stav_vecernice.skry(kluc);
        self.obnov_stav_vecernice();
        ano
    }
}

/// O tom, čo človek odobral sám, a o chybe sťahovania (tá je pri úlohe) sa zvlášť nehlási.
fn vidna_nedostupna(r: &Prevzata) -> bool {
    matches!(&r.stav, StavRelacie::Nejde(d) if d != ODOBRATA && d != NEPODARILO_SA)
}
