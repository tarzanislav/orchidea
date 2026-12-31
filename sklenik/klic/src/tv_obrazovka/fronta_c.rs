//! **Fronta C (C, 25. 12. 2026) – zapojenie do Domova:** časovač vypnutia (bod 7), ukazovateľ hlasitosti (bod 4),
//! predpoveď počasia (bod 5) a „Čo je nové“ (bod 6; 26. 12. novinky po aktualizácii – po aktualizácii raz oznam
//! „Systém bol aktualizovaný – čo je nové?“, OK otvorí okno noviniek, Späť zavrie, po 20 s zmizne sám). Modely,
//! okná a texty sú v `orchidea_tv` (`casovac`, `predpoved`, `novinky`) a `orchidea_vzhlad::hlasitost`; tu je len to,
//! čo potrebuje obrazovka Domova.
//!
//! **Prekrytie (panel nad tým, čo je na obrazovke):** upozornenie časovača a ukazovateľ hlasitosti sú nepriehľadné
//! panely – pod nimi sa nič nekreslí znova. Pred nakreslením sa obdĺžnik panelu z pamäte obrazovky uloží a po
//! skrytí sa vráti (bod po bode to, čo tam bolo). Keď obrazovka medzitým niečo preniesla (počet prenosov sa zmenil –
//! hodiny, plagát, kláves), obdĺžnik sa uloží znova a panel sa nakreslí znova navrch.
//!
//! **Časovač:** beží u správcu systému (`crate::casovac_vypnutia` – aj počas filmu); Domov drží len voľbu pre riadok
//! v Nastaveniach a ukazuje upozornenie poslednej minúty (OK = ešte 15 minút).
//!
//! **Sprievodca prvým štartom (bod 2) a Pomocník (bod 3)** sú samostatné relácie (vlastná obrazovka a slučka klávesov
//! ako Nastavenia): sprievodca pri prvom štarte pred oknom výberu miesta Počasia ([`prvy_start`]), Pomocník z riadku
//! Nastavení v skupine O systéme ([`pomocnik`]). Obraz, šetrič a iné správy vybavuje [`kluc_relacie`] ako Nastavenia.

use super::{
    KoniecSetrica, KrokObrazu, Obrazovka, PLOCHA, VolbyTv, Vstup, kluc_domova, kraje_obce,
    kresli_domov_s_temou, nt, obdlznik_bodov, prijmi, setric_nad_relaciou, zhasni_relaciu,
};
use crate::chlad::StavObrazu;
use orchidea_tv::casovac::{self, VolbaCasovaca};
use orchidea_tv::domov::Domov;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::nastavenia::NastaveniaSystemu;
use orchidea_tv::novinky::{AkciaNoviniek, OknoNoviniek};
use orchidea_tv::pomocnik::{AkciaPomocnika, Pomocnik};
use orchidea_tv::predpoved::{AkciaPredpovede, OknoPredpovede};
use orchidea_tv::sprievodca::{AkciaSprievodcu, Sprievodca};
use orchidea_tv::{Kluc, Udalost};
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::StupnicaTv;
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

/// Ukazovateľ hlasitosti zmizne po toľkom čase od posledného stlačenia.
pub(super) const HLASITOST_NA: Duration = Duration::from_millis(2000);

/// Voľba časovača, ako ju Domov naposledy poslal správcovi (riadok v Nastaveniach); `CASOVAC_ZRUSENY` ju zmaže.
static VOLBA_CASOVACA: Mutex<Option<VolbaCasovaca>> = Mutex::new(None);

/// Voľba časovača pre riadok v Nastaveniach.
pub(super) fn volba_casovaca() -> Option<VolbaCasovaca> {
    *VOLBA_CASOVACA.lock().unwrap_or_else(|e| e.into_inner())
}

/// Voľba z Nastavení: zapamätať a poslať správcovi systému (časovač beží tam, aj počas filmu; neukladá sa).
pub(super) fn nastav_casovac(v: Option<VolbaCasovaca>) {
    println!("TV nastavenia: časovač vypnutia {v:?}");
    *VOLBA_CASOVACA.lock().unwrap_or_else(|e| e.into_inner()) = v;
    println!("{}", casovac::riadok_volby(v));
}

/// Vlákno vstupu Domova: riadok od správcu systému → správa slučke Domova. `HLASITOST …` sa tu aj vybaví (úroveň
/// pre prehrávač hneď – H73) a slučka dostane [`SpravaC::Hlasitost`] pre ukazovateľ; riadky časovača
/// [`SpravaC::Upozornenie`], [`SpravaC::Zruseny`]. Iný riadok `None`.
pub(super) fn vstup_z_riadku(r: &str) -> Option<Vstup> {
    if crate::hlasitost::riadok_domova(r) {
        return Some(Vstup::FrontaC(SpravaC::Hlasitost));
    }
    sprava_z_riadku(r).map(Vstup::FrontaC)
}

/// H383 (C): „Počasie na Domove“ – počet dní z Nastavení na kartu.
pub(super) fn dni_pocasia(volby: &mut VolbyTv, n: u8) {
    volby.ulozene.dni_pocasia = Some(orchidea_tv::domov::platne_dni_pocasia(n));
    println!("TV nastavenia: počasie {n} dní");
    volby.uloz();
}

/// Okno výberu miesta Počasia a „otvorilo sa samo“ (H337) zo slučky Domova.
pub(super) type OknoMiesta<'a> = (&'a mut Option<orchidea_tv::pocasie::OknoPocasia>, &'a mut bool);

/// Okno výberu miesta ako po OK na Počasí bez údajov (A14); otvoril ho človek (H337: nie samo).
fn vyber_miesta(o: &mut Obrazovka, d: &Domov, v: &Vzhlad, (okno, samo): OknoMiesta) {
    let dva_kroky = d.usporiadanie() == orchidea_tv::domov::Usporiadanie::Riadky;
    let w = orchidea_tv::pocasie::OknoPocasia::nove(kraje_obce(v.jazyk), dva_kroky);
    o.kresli_pocasie(d, v, &w);
    *okno = Some(w);
    *samo = false;
}

/// Správa fronty C pre slučku Domova ([`Vstup::FrontaC`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SpravaC {
    /// hlasitosť sa zmenila (riadok `HLASITOST` vybavilo vlákno vstupu) – ukazovateľ
    Hlasitost,
    /// časovač vypnutia: posledná minúta – sekundy do vypnutia (od správcu systému)
    Upozornenie(u64),
    /// časovač vypnutia skončil alebo sa zrušil (od správcu systému)
    Zruseny,
    /// kláves vybavilo okno alebo upozornenie fronty C ([`FrontaDomova::filtruj_kluc`]) – Domov nerobí nič
    Vybavene,
}

/// Riadok od správcu → správa časovača; iný riadok `None`.
pub(super) fn sprava_z_riadku(r: &str) -> Option<SpravaC> {
    if r.trim() == casovac::RIADOK_ZRUSENY {
        return Some(SpravaC::Zruseny);
    }
    casovac::upozornenie_z_riadku(r).map(SpravaC::Upozornenie)
}

/// Druh panelu prekrytia.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum DruhPrekryvu {
    /// upozornenie časovača – koniec (hodiny Domova), sekundy sa počítajú z neho
    Upozornenie { koniec: Instant },
    /// ukazovateľ hlasitosti (percentá, stlmené) – zmizne v čase `do_`
    Hlasitost { percent: u32, ticho: bool, do_: Instant },
    /// oznam po aktualizácii (bod 6) – `nevidenych` vydaní sa v okne rozbalí; zmizne v čase `do_`
    Novinky { nevidenych: usize, do_: Instant },
}

/// Oznam po aktualizácii zmizne sám po toľkom čase (nenápadný – nič nečaká na odpoveď).
pub(super) const OZNAM_NOVINIEK_NA: Duration = Duration::from_secs(20);

/// Panel nad obrazovkou s uloženým obdĺžnikom pod ním.
pub(super) struct Prekryv {
    druh: DruhPrekryvu,
    /// obdĺžnik v bodoch plátna (bez posunu H130)
    r: (usize, usize, usize, usize),
    /// bajty pamäte obrazovky pod panelom (riadok po riadku)
    pod: Vec<u8>,
    /// počet prenosov obrazovky po nakreslení panelu
    prenosov: u64,
    /// sekundy na paneli upozornenia (prekreslí sa len pri zmene)
    sekundy: u64,
}

impl Prekryv {
    /// Kedy sa má slučka Domova zobudiť (sekundy upozornenia, skrytie hlasitosti); `None` = nič.
    pub(super) fn termin(&self, teraz: Instant) -> Option<Instant> {
        match self.druh {
            DruhPrekryvu::Hlasitost { do_, .. } | DruhPrekryvu::Novinky { do_, .. } => Some(do_),
            DruhPrekryvu::Upozornenie { koniec } => {
                // ďalšia celá sekunda odpočtu (do konca; potom už nič – vypne správca)
                let zostava = koniec.saturating_duration_since(teraz);
                (!zostava.is_zero()).then(|| teraz + Duration::from_nanos(u64::from(zostava.subsec_nanos())))
            }
        }
    }
}

/// Sekundy do konca (nahor, ako na paneli).
fn sekundy(koniec: Instant, teraz: Instant) -> u64 {
    koniec.saturating_duration_since(teraz).as_millis().div_ceil(1000) as u64
}

impl Obrazovka {
    /// Panel `druh` na plátne (len panel; zvyšok plátna sa neprenáša) – plátno, obdĺžnik v bodoch, sekundy.
    fn nakresli_panel(
        &self,
        druh: DruhPrekryvu,
        v: &Vzhlad,
        st: &StupnicaTv,
    ) -> (Kreslic, (usize, usize, usize, usize), u64) {
        let mut k = Kreslic::novy(PLOCHA.0, PLOCHA.1, self.mierka, 0);
        let sirka = st.sirka_plochy;
        let (oblast, sek) = match druh {
            DruhPrekryvu::Upozornenie { koniec } => {
                let s = sekundy(koniec, Instant::now());
                casovac::kresli_upozornenie(&mut k, v, st, sirka, s);
                (casovac::oblast_upozornenia(st, sirka), s)
            }
            DruhPrekryvu::Hlasitost { percent, ticho, .. } => {
                let text = orchidea_tv::texty::text(v.jazyk, "hlasitost.ticho");
                let p = percent.min(100) as u8;
                orchidea_vzhlad::hlasitost::kresli(&mut k, v.tema, st, sirka, p, ticho, text);
                let (x, y, w, h) = orchidea_vzhlad::hlasitost::oblast(st, sirka);
                (orchidea_tv::navigacia::Obdlznik { x, y, w, h }, 0)
            }
            DruhPrekryvu::Novinky { .. } => {
                orchidea_tv::novinky::kresli_oznam(
                    &mut k,
                    v,
                    st,
                    sirka,
                    orchidea_tv::novinky::vydania().first(),
                );
                (orchidea_tv::novinky::oblast_oznamu(st, sirka), 0)
            }
        };
        let r = obdlznik_bodov(oblast, self.mierka, k.p.sirka, k.p.vyska);
        (k, r, sek)
    }

    /// Nakreslí panel `druh` nad tým, čo je na obrazovke (obdĺžnik pod ním sa uloží). `None` = obrazovka nie je
    /// otvorená alebo je šetrič (nič sa nenakreslí).
    pub(super) fn ukaz_prekryv(
        &mut self,
        druh: DruhPrekryvu,
        v: &Vzhlad,
        st: &StupnicaTv,
    ) -> Option<Prekryv> {
        if self.setric {
            return None;
        }
        let (k, r, sekundy) = self.nakresli_panel(druh, v, st);
        let pod = self.citaj_obdlznik(r)?;
        self.prenes_obdlznik(&k.p, r);
        Some(Prekryv { druh, r, pod, prenosov: self.prenosov, sekundy })
    }

    /// Ten istý panel s novým obsahom (sekundy, úroveň hlasitosti) – obdĺžnik pod ním ostáva uložený.
    pub(super) fn zmen_prekryv(&mut self, p: &mut Prekryv, druh: DruhPrekryvu, v: &Vzhlad, st: &StupnicaTv) {
        let (k, r, sekundy) = self.nakresli_panel(druh, v, st);
        if r != p.r || p.prenosov != self.prenosov {
            // iný obdĺžnik (stupnica) alebo nový obraz pod panelom – panel celý znova
            self.skry_prekryv(p);
            p.druh = druh;
            if let Some(n) = self.ukaz_prekryv(druh, v, st) {
                *p = n;
            }
            return;
        }
        self.prenes_obdlznik(&k.p, r);
        p.druh = druh;
        p.sekundy = sekundy;
        p.prenosov = self.prenosov;
    }

    /// Po kroku slučky: obrazovka medzitým preniesla iný obraz → obdĺžnik pod panelom znova uložiť a panel znova
    /// nakresliť; upozornenie pri zmene sekúnd znova. Hlasitosť po čase skryje (`false` = prekrytie skončilo).
    pub(super) fn obnov_prekryv(&mut self, p: &mut Prekryv, v: &Vzhlad, st: &StupnicaTv) -> bool {
        let teraz = Instant::now();
        if let DruhPrekryvu::Hlasitost { do_, .. } | DruhPrekryvu::Novinky { do_, .. } = p.druh
            && teraz >= do_
        {
            self.skry_prekryv(p);
            return false;
        }
        if p.prenosov == self.prenosov {
            if let DruhPrekryvu::Upozornenie { koniec } = p.druh
                && sekundy(koniec, teraz) != p.sekundy
            {
                self.zmen_prekryv(p, p.druh, v, st);
            }
            return true;
        }
        // obraz pod panelom sa zmenil – nový podklad
        match self.ukaz_prekryv(p.druh, v, st) {
            Some(n) => {
                *p = n;
                true
            }
            None => false,
        }
    }

    /// Panel preč – pod ním to, čo tam bolo (len keď obrazovka odvtedy nič nepreniesla; inak je obraz nový).
    pub(super) fn skry_prekryv(&mut self, p: &Prekryv) {
        if p.prenosov == self.prenosov {
            self.zapis_obdlznik(p.r, &p.pod);
        }
    }

    /// Bajty pamäte obrazovky v obdĺžniku `r` (body plátna, posun H130 sa pripočíta).
    fn citaj_obdlznik(&mut self, (x0, y0, x1, y1): (usize, usize, usize, usize)) -> Option<Vec<u8>> {
        let posun = self.posun_x;
        let (pamat, riadok, w, h, _) = self.kms.pamat()?;
        let x1 = x1.min((w as usize).saturating_sub(posun));
        let y1 = y1.min(h as usize);
        let mut v = Vec::with_capacity(x1.saturating_sub(x0) * y1.saturating_sub(y0) * 4);
        for y in y0..y1 {
            let zac = y * riadok + (x0 + posun) * 4;
            v.extend_from_slice(pamat.get(zac..zac + x1.saturating_sub(x0) * 4)?);
        }
        Some(v)
    }

    /// Zapíše bajty uložené [`Obrazovka::citaj_obdlznik`] späť (ten istý obdĺžnik).
    fn zapis_obdlznik(&mut self, (x0, y0, x1, y1): (usize, usize, usize, usize), pod: &[u8]) {
        let posun = self.posun_x;
        let Some((pamat, riadok, w, h, _)) = self.kms.pamat() else { return };
        let x1 = x1.min((w as usize).saturating_sub(posun));
        let y1 = y1.min(h as usize);
        let dlzka = x1.saturating_sub(x0) * 4;
        if dlzka == 0 {
            return;
        }
        for (i, y) in (y0..y1).enumerate() {
            let zac = y * riadok + (x0 + posun) * 4;
            let (Some(ciel), Some(z)) =
                (pamat.get_mut(zac..zac + dlzka), pod.get(i * dlzka..(i + 1) * dlzka))
            else {
                return;
            };
            ciel.copy_from_slice(z);
        }
    }
}

/// Okno nad Domovom (dostáva všetky klávesy, kým je otvorené).
pub(super) enum OknoC {
    /// bod 5: predpoveď počasia (OK na Počasí na Domove)
    Predpoved(OknoPredpovede),
    /// bod 6: „Čo je nové“ – okno noviniek (z oznamu po aktualizácii)
    Novinky(OknoNoviniek),
}

/// Čo má slučka Domova urobiť po klávese.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PoKluci {
    /// kláves nie je pre frontu C – spracuje ho Domov
    Dalej,
    /// vybavené
    Hotovo,
    /// okno zavreté – nakresliť Domov
    Domov,
    /// predpoveď → Zmeniť obec: otvoriť okno výberu miesta (`OknoPocasia`)
    Pocasie,
}

/// Stav fronty C v slučke Domova: panel prekrytia a okno nad Domovom.
#[derive(Default)]
pub(super) struct FrontaDomova {
    prekryv: Option<Prekryv>,
    okno: Option<OknoC>,
    /// počet prenosov obrazovky po nakreslení okna – iný = Domov sa medzitým prekreslil (hodiny, plagáty) a okno
    /// treba nakresliť znova navrch
    prenosov_okna: u64,
}

impl FrontaDomova {
    /// Kláves zo vstupu slučky Domova pre okno alebo upozornenie fronty C: vybavený sa zmení na
    /// [`SpravaC::Vybavene`] (Domov ho už nespracuje), inak ostane. Predpoveď → Zmeniť obec otvorí výber miesta.
    pub(super) fn filtruj_kluc(
        &mut self,
        x: Result<Vstup, std::sync::mpsc::RecvTimeoutError>,
        (o, d, v): (&mut Obrazovka, &Domov, &mut Vzhlad),
        miesto: OknoMiesta,
    ) -> Result<Vstup, std::sync::mpsc::RecvTimeoutError> {
        let Some(k) = kluc_vstupu(&x).filter(|_| self.chce_kluc()) else { return x };
        match self.kluc(k, o, d, v) {
            PoKluci::Dalej => return x,
            PoKluci::Hotovo => {}
            PoKluci::Pocasie => vyber_miesta(o, d, v, miesto),
            PoKluci::Domov => kresli_domov_s_temou(o, d, v),
        }
        Ok(Vstup::FrontaC(SpravaC::Vybavene))
    }

    /// Bod 5: OK na Počasí – s údajmi predpoveď, bez nich výber miesta (A14).
    pub(super) fn pocasie(&mut self, o: &mut Obrazovka, d: &Domov, v: &Vzhlad, miesto: OknoMiesta) {
        if orchidea_tv::predpoved::ma_udaje(d) {
            self.otvor_predpoved(o, d, v);
        } else {
            vyber_miesta(o, d, v, miesto);
        }
    }

    /// Správa fronty C v slučke Domova.
    pub(super) fn sprava(&mut self, s: SpravaC, o: &mut Obrazovka, v: &Vzhlad, st: &StupnicaTv) {
        match s {
            SpravaC::Hlasitost => self.hlasitost(o, v, st),
            SpravaC::Vybavene => {}
            c => self.casovac(c, o, v, st),
        }
    }

    /// Kláves pôjde najprv sem (okno, upozornenie časovača alebo oznam po aktualizácii).
    fn chce_kluc(&self) -> bool {
        self.okno.is_some()
            || self.prekryv.as_ref().is_some_and(|p| {
                matches!(p.druh, DruhPrekryvu::Upozornenie { .. } | DruhPrekryvu::Novinky { .. })
            })
    }

    fn kresli_okno(&mut self, o: &mut Obrazovka, d: &Domov, v: &Vzhlad) {
        let k = match &self.okno {
            Some(OknoC::Predpoved(w)) => orchidea_tv::predpoved::kresli(d, v, o.mierka, w),
            Some(OknoC::Novinky(w)) => orchidea_tv::novinky::kresli_nad_domovom(d, v, o.mierka, w),
            None => return,
        };
        o.meno = "Fronta C";
        o.prenes(&k);
        self.prenosov_okna = o.prenosov;
    }

    /// Bod 5: okno predpovede (len s údajmi – [`FrontaDomova::pocasie`]).
    fn otvor_predpoved(&mut self, o: &mut Obrazovka, d: &Domov, v: &Vzhlad) {
        println!("TV počasie: predpoveď (fronta C bod 5)");
        self.okno = Some(OknoC::Predpoved(OknoPredpovede::nove()));
        self.kresli_okno(o, d, v);
    }

    /// Bod 6: oznam po aktualizácii, keď sú vydania, ktoré človek ešte nevidel – raz: najnovšie vydanie sa zapíše
    /// na kartu hneď, keď sa oznam ukáže (obraz zhasnutý alebo šetrič = neukáže sa, nič sa nezapíše).
    fn oznam_noviniek(&mut self, volby: &mut VolbyTv, o: &mut Obrazovka, v: &Vzhlad, st: &StupnicaTv) {
        let n = orchidea_tv::novinky::nevidene(volby.ulozene.novinky.as_deref()).len();
        if n == 0 || o.obraz() != StavObrazu::Zapnuty {
            return;
        }
        let druh = DruhPrekryvu::Novinky { nevidenych: n, do_: Instant::now() + OZNAM_NOVINIEK_NA };
        self.ukaz(druh, o, v, st);
        if self.prekryv.as_ref().is_some_and(|p| matches!(p.druh, DruhPrekryvu::Novinky { .. })) {
            println!("TV Čo je nové: oznam po aktualizácii – {n} nové vydanie(a) (fronta C bod 6)");
            volby.ulozene.novinky = orchidea_tv::novinky::najnovsie().map(str::to_string);
            volby.uloz();
        }
    }

    /// Kláves (len keď [`FrontaDomova::chce_kluc`]): upozornenie časovača – OK = ešte 15 minút, iný kláves panel
    /// skryje a pôjde ďalej; okno dostane každý kláves.
    fn kluc(&mut self, k: Kluc, o: &mut Obrazovka, d: &Domov, v: &Vzhlad) -> PoKluci {
        if let Some(p) = self.prekryv.take_if(|p| matches!(p.druh, DruhPrekryvu::Upozornenie { .. })) {
            o.skry_prekryv(&p);
            if k == Kluc::Ok {
                println!("{}", casovac::RIADOK_PREDLZ);
                println!("TV časovač: OK na upozornení – ešte {} minút", casovac::PREDLZENIE_MIN);
                return PoKluci::Hotovo;
            }
        }
        // bod 6: oznam po aktualizácii – OK otvorí okno noviniek, Späť ho zavrie, iný kláves ho skryje a ide ďalej
        if let Some(p) = self.prekryv.take_if(|p| matches!(p.druh, DruhPrekryvu::Novinky { .. })) {
            o.skry_prekryv(&p);
            match (k, p.druh) {
                (Kluc::Ok, DruhPrekryvu::Novinky { nevidenych, .. }) => {
                    println!("TV Čo je nové: okno noviniek z oznamu");
                    self.okno = Some(OknoC::Novinky(OknoNoviniek::vsetky(nevidenych)));
                    self.kresli_okno(o, d, v);
                    return PoKluci::Hotovo;
                }
                (Kluc::Spat, _) => return PoKluci::Hotovo,
                _ => {}
            }
        }
        let po = match self.okno.as_mut() {
            None => return PoKluci::Dalej,
            Some(OknoC::Predpoved(w)) => match w.kluc(k) {
                AkciaPredpovede::Nic => PoKluci::Hotovo,
                AkciaPredpovede::Zavriet => PoKluci::Domov,
                AkciaPredpovede::ZmenitObec => PoKluci::Pocasie,
            },
            Some(OknoC::Novinky(w)) => match w.kluc(k) {
                AkciaNoviniek::Nic => PoKluci::Hotovo,
                AkciaNoviniek::Prekresli => {
                    self.kresli_okno(o, d, v);
                    return PoKluci::Hotovo;
                }
                AkciaNoviniek::Zavriet => PoKluci::Domov,
            },
        };
        if po != PoKluci::Hotovo {
            self.okno = None;
        }
        po
    }

    /// Správa časovača od správcu systému: posledná minúta – panel (pri zapnutom obraze); zrušený – voľba preč.
    fn casovac(&mut self, s: SpravaC, o: &mut Obrazovka, v: &Vzhlad, st: &StupnicaTv) {
        let obraz = o.obraz() == StavObrazu::Zapnuty;
        match s {
            SpravaC::Upozornenie(sek) => {
                println!(
                    "TV časovač: upozornenie – vypnutie o {sek} s{}",
                    if obraz { "" } else { " (obraz zhasnutý)" }
                );
                if obraz {
                    let druh =
                        DruhPrekryvu::Upozornenie { koniec: Instant::now() + Duration::from_secs(sek) };
                    self.ukaz(druh, o, v, st);
                }
            }
            SpravaC::Zruseny => {
                *VOLBA_CASOVACA.lock().unwrap_or_else(|e| e.into_inner()) = None;
                if let Some(p) = self.prekryv.take_if(|p| matches!(p.druh, DruhPrekryvu::Upozornenie { .. }))
                {
                    o.skry_prekryv(&p);
                }
            }
            SpravaC::Hlasitost | SpravaC::Vybavene => {}
        }
    }

    /// Bod 4: hlasitosť sa zmenila (riadok `HLASITOST` od správcu) – ukazovateľ na [`HLASITOST_NA`].
    fn hlasitost(&mut self, o: &mut Obrazovka, v: &Vzhlad, st: &StupnicaTv) {
        if o.obraz() != StavObrazu::Zapnuty {
            return;
        }
        let Some((percent, ticho)) = hlasitost_domova() else { return };
        let druh = DruhPrekryvu::Hlasitost { percent, ticho, do_: Instant::now() + HLASITOST_NA };
        self.ukaz(druh, o, v, st);
    }

    /// Panel `druh`: iný panel sa najprv skryje (naraz len jeden); ten istý druh sa len zmení.
    fn ukaz(&mut self, druh: DruhPrekryvu, o: &mut Obrazovka, v: &Vzhlad, st: &StupnicaTv) {
        // H497: OK stlačené skôr, než človek oznam alebo upozornenie videl, ho nepotvrdí (hlasitosť OK neberie)
        let ten_isty = |p: &Prekryv| std::mem::discriminant(&p.druh) == std::mem::discriminant(&druh);
        if !matches!(druh, DruhPrekryvu::Hlasitost { .. }) && !self.prekryv.as_ref().is_some_and(ten_isty) {
            crate::ovladanie::brana::nova_obrazovka();
        }
        match self.prekryv.as_mut() {
            Some(p) if std::mem::discriminant(&p.druh) == std::mem::discriminant(&druh) => {
                o.zmen_prekryv(p, druh, v, st);
            }
            Some(p) => {
                // upozornenie časovača má prednosť pred všetkým, oznam po aktualizácii pred hlasitosťou
                let hlasitost = matches!(druh, DruhPrekryvu::Hlasitost { .. });
                if matches!(p.druh, DruhPrekryvu::Upozornenie { .. })
                    || (hlasitost && matches!(p.druh, DruhPrekryvu::Novinky { .. }))
                {
                    return;
                }
                o.skry_prekryv(p);
                self.prekryv = o.ukaz_prekryv(druh, v, st);
            }
            None => self.prekryv = o.ukaz_prekryv(druh, v, st),
        }
    }

    /// Na začiatku kroku slučky: okno znova navrch, keď sa Domov pod ním prekreslil; panel prekrytia obnoviť.
    pub(super) fn po_kroku(&mut self, o: &mut Obrazovka, d: &Domov, v: &Vzhlad) {
        if o.obraz() != StavObrazu::Zapnuty {
            return;
        }
        if self.okno.is_some() && o.prenosov != self.prenosov_okna {
            self.kresli_okno(o, d, v);
        }
        if let Some(p) = self.prekryv.as_mut()
            && !o.obnov_prekryv(p, v, d.stupnica())
        {
            self.prekryv = None;
        }
    }

    /// Najdlhšie čakanie slučky (sekundy upozornenia, skrytie hlasitosti).
    pub(super) fn cakaj(&self, cakaj: Duration) -> Duration {
        let teraz = Instant::now();
        self.prekryv
            .as_ref()
            .and_then(|p| p.termin(teraz))
            .map_or(cakaj, |t| cakaj.min(t.saturating_duration_since(teraz)))
    }
}

/// Pri štarte Domova – bod 6: raz po aktualizácii oznam „Systém bol aktualizovaný – čo je nové?“ (vydania, ktoré
/// človek ešte nevidel); na úplne novej krabičke (prvý štart – otvorí sa výber miesta Počasia) sa len zapíše
/// najnovšie vydanie. `mozno` = Domov je
/// navrchu (nie S3 hneď po štarte ani okno Počasia).
pub(super) fn na_starte(
    prve_spustenie: bool,
    mozno: bool,
    volby: &mut VolbyTv,
    o: &mut Obrazovka,
    d: &Domov,
    v: &Vzhlad,
) -> FrontaDomova {
    let mut fc = FrontaDomova::default();
    if prve_spustenie && volby.ulozene.novinky.is_none() {
        volby.ulozene.novinky = orchidea_tv::novinky::najnovsie().map(str::to_string);
        volby.uloz();
    } else if mozno && !volby.dlh.neprecitane {
        fc.oznam_noviniek(volby, o, v, d.stupnica());
    }
    fc
}

/// Bod 2: prvý štart (nič uložené – `beh` otvára okno výberu miesta Počasia, A14): najprv sprievodca – veľkosť písma
/// naživo, okraje TV (kalibrácia H208), ovládač v skratke; potom okno výberu miesta ako doteraz (vráti ho). Sprievodca
/// je raz: po ňom je veľkosť písma na karte (`velkost_pisma=`), aj keď ho človek preskočil klávesom Domov. Iné správy
/// zo vstupu (počasie, riadky správcu) dostane slučka Domova po ňom.
pub(super) fn prvy_start(
    (o, d, v, st): (&mut Obrazovka, &mut Domov, &Vzhlad, &mut StupnicaTv),
    volby: &mut VolbyTv,
    (vstup, odosli): (&mpsc::Receiver<Vstup>, &mpsc::Sender<Vstup>),
) -> orchidea_tv::pocasie::OknoPocasia {
    if volby.ulozene.velkost_pisma.is_none() {
        let mut ine = Vec::new();
        sprievodca(o, (d, v, st), volby, vstup, &mut ine);
        for x in ine {
            let _ = odosli.send(x);
        }
    }
    let dva_kroky = d.usporiadanie() == orchidea_tv::domov::Usporiadanie::Riadky;
    let w = orchidea_tv::pocasie::OknoPocasia::nove(kraje_obce(v.jazyk), dva_kroky);
    o.kresli_pocasie(d, v, &w);
    w
}

/// Bod 2: relácia sprievodcu. Na konci (OK v 3. kroku alebo Domov) uloží veľkosť písma a zmenené okraje a pošle
/// Domovu novú stupnicu; pri konci vstupu neuloží nič (sprievodca sa ukáže pri ďalšom štarte).
fn sprievodca(
    o: &mut Obrazovka,
    (d, v, st): (&mut Domov, &Vzhlad, &mut StupnicaTv),
    volby: &mut VolbyTv,
    vstup: &mpsc::Receiver<Vstup>,
    ine: &mut Vec<Vstup>,
) {
    println!("TV sprievodca: prvý štart (fronta C bod 2)");
    let mut s = Sprievodca::novy(volby.velkost(), o.okraje());
    kresli_sprievodcu(o, &s, v, st);
    loop {
        let kresli = |o: &mut Obrazovka| kresli_sprievodcu(o, &s, v, st);
        let Some(k) = kluc_relacie(o, (st, v), vstup, ine, ("Sprievodca", &kresli)) else {
            println!("TV sprievodca: koniec vstupu – nič sa neuložilo");
            return;
        };
        if k == Kluc::Domov {
            println!("TV sprievodca: preskočený (Domov)");
            break;
        }
        match s.kluc(k) {
            AkciaSprievodcu::Nic => {}
            AkciaSprievodcu::Prekresli => kresli_sprievodcu(o, &s, v, st),
            AkciaSprievodcu::VelkostPisma(p) => {
                // naživo – karta sprievodcu v novej veľkosti (Domov ju dostane na konci)
                *st = o.stupnica(p);
                kresli_sprievodcu(o, &s, v, st);
            }
            AkciaSprievodcu::Hotovo => break,
        }
    }
    let p = s.velkost();
    volby.ulozene.velkost_pisma = Some(p);
    if s.okraje_zmenene() {
        nt::nastav_okraje(Some(s.okraje()));
    }
    volby.uloz();
    *st = o.stupnica(p);
    d.udalost(Udalost::Obrazovka(*st));
    o.podklad_pocasia = None;
    println!(
        "TV sprievodca: hotovo – písmo {}, okraje TV {}×{} bodov{}",
        nt::kod_velkosti(p),
        st.okraje.x,
        st.okraje.y,
        if s.okraje_zmenene() { " (kalibrácia)" } else { "" }
    );
}

fn kresli_sprievodcu(o: &mut Obrazovka, s: &Sprievodca, v: &Vzhlad, st: &StupnicaTv) {
    let mut k = Kreslic::novy(st.sirka_plochy, PLOCHA.1, o.mierka, v.tema.okolie);
    s.kresli(&mut k, v, st, st.sirka_plochy);
    o.meno = "Sprievodca";
    o.prenes(&k);
}

/// Bod 3: Pomocník z Nastavení (riadok v skupine O systéme). `true` = Späť – späť do Nastavení (nakreslené znova);
/// `false` = Domov, alebo koniec vstupu (správa `Koniec` je v `ine` – slučka Domova ju dostane po Nastaveniach).
pub(super) fn pomocnik(
    o: &mut Obrazovka,
    (n, v, st): (&NastaveniaSystemu, &Vzhlad, &StupnicaTv),
    vstup: &mpsc::Receiver<Vstup>,
    ine: &mut Vec<Vstup>,
) -> bool {
    println!("TV Pomocník: otvorený (fronta C bod 3)");
    let mut p = Pomocnik::default();
    kresli_pomocnika(o, &mut p, v, st);
    loop {
        let kresli = |o: &mut Obrazovka| kresli_pomocnika(o, &mut { p }, v, st);
        let Some(k) = kluc_relacie(o, (st, v), vstup, ine, ("Pomocník", &kresli)) else { return false };
        match p.kluc(k) {
            AkciaPomocnika::Nic => {}
            AkciaPomocnika::Prekresli => kresli_pomocnika(o, &mut p, v, st),
            AkciaPomocnika::Zavriet if k == Kluc::Domov => {
                println!("TV Pomocník: zavretý – Domov");
                return false;
            }
            AkciaPomocnika::Zavriet => {
                println!("TV Pomocník: zavretý – Nastavenia");
                o.kresli_nastavenia(n, v);
                return true;
            }
        }
    }
}

/// Pomocník na celú obrazovku; posun textu obmedzený dĺžkou témy pri tomto písme.
fn kresli_pomocnika(o: &mut Obrazovka, p: &mut Pomocnik, v: &Vzhlad, st: &StupnicaTv) {
    let mut k = Kreslic::novy(st.sirka_plochy, PLOCHA.1, o.mierka, v.tema.okolie);
    p.obmedz_posun(p.najviac_posun(&k, v.jazyk, st, st.sirka_plochy));
    p.kresli(&mut k, v, st, st.sirka_plochy);
    o.meno = "Pomocník";
    o.prenes(&k);
}

/// Kláves pre reláciu fronty C (sprievodca, Pomocník) – obraz, šetrič a ostatné správy ako v Nastaveniach: kláves pri
/// zhasnutom obraze ho len prebudí (`kresli` nakreslí obrazovku relácie), šetrič nad reláciou, iné správy do `ine`.
/// `None` = koniec vstupu (správa `Koniec` je späť v `ine`).
fn kluc_relacie(
    o: &mut Obrazovka,
    (st, v): (&StupnicaTv, &Vzhlad),
    vstup: &mpsc::Receiver<Vstup>,
    ine: &mut Vec<Vstup>,
    (kde, kresli): (&str, &dyn Fn(&mut Obrazovka)),
) -> Option<Kluc> {
    loop {
        let x = prijmi(vstup).map_err(|_| mpsc::RecvTimeoutError::Disconnected);
        match o.krok_obrazu(&x) {
            KrokObrazu::Spracuj => {}
            KrokObrazu::Nic => continue,
            KrokObrazu::Prebud => {
                kresli(o);
                o.zapni(matches!(x, Ok(Vstup::Tlacidlo(_) | Vstup::Klaves(..))));
                continue;
            }
            KrokObrazu::Setric => {
                match setric_nad_relaciou(o, *st, v, vstup, kde, false) {
                    KoniecSetrica::Prebud { klaves } => {
                        kresli(o);
                        o.zapni(klaves);
                    }
                    KoniecSetrica::Zhasnuty => {}
                    KoniecSetrica::KoniecVstupu => {
                        ine.push(Vstup::Koniec);
                        return None;
                    }
                }
                continue;
            }
            k @ KrokObrazu::Zhasni(_) => {
                zhasni_relaciu(o, k.stav_zhasnutia(), kde);
                continue;
            }
        }
        match x {
            Err(_) | Ok(Vstup::Koniec) => {
                ine.push(Vstup::Koniec);
                return None;
            }
            Ok(Vstup::Obraz(_) | Vstup::Setric) => {}
            Ok(Vstup::Tlacidlo(_) | Vstup::Klaves(..)) => {
                if let Some(k) = kluc_vstupu(&x) {
                    return Some(k);
                }
            }
            Ok(y) => ine.push(y),
        }
    }
}

/// Kláves zo vstupu (ovládač CEC alebo kláves vstupného zariadenia) ako kláves obrazovky.
fn kluc_vstupu(x: &Result<Vstup, std::sync::mpsc::RecvTimeoutError>) -> Option<Kluc> {
    match x {
        Ok(Vstup::Tlacidlo(t)) => kluc_domova(*t),
        Ok(Vstup::Klaves(kod, _)) => crate::ovladac::z_klavesu(*kod).and_then(kluc_domova),
        _ => None,
    }
}

/// Bod 4: úroveň softvérovej hlasitosti po stlačení (percentá, stlmené) – `None` = úroveň Domov nepozná.
pub(super) fn hlasitost_domova() -> Option<(u32, bool)> {
    crate::hlasitost::uroven_domova().map(|h| (h.percent(), h.ticho))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c7_spravy_casovaca_z_riadkov() {
        assert_eq!(sprava_z_riadku("CASOVAC_UPOZORNENIE 60"), Some(SpravaC::Upozornenie(60)));
        assert_eq!(sprava_z_riadku("CASOVAC_ZRUSENY"), Some(SpravaC::Zruseny));
        assert_eq!(sprava_z_riadku("CASOVAC 30"), None, "riadok Domova správcovi nie je správa pre Domov");
        assert_eq!(sprava_z_riadku("OBRAZ zapnuty"), None);
    }

    #[test]
    fn c7_termin_prekryvu() {
        let t0 = Instant::now();
        let p = Prekryv {
            druh: DruhPrekryvu::Upozornenie { koniec: t0 + Duration::from_millis(59_300) },
            r: (0, 0, 0, 0),
            pod: Vec::new(),
            prenosov: 0,
            sekundy: 60,
        };
        assert_eq!(p.termin(t0), Some(t0 + Duration::from_millis(300)), "na ďalšiu celú sekundu");
        assert_eq!(sekundy(t0 + Duration::from_millis(59_300), t0), 60);
        let p = Prekryv {
            druh: DruhPrekryvu::Hlasitost { percent: 50, ticho: false, do_: t0 + HLASITOST_NA },
            ..p
        };
        assert_eq!(p.termin(t0), Some(t0 + HLASITOST_NA));
        // bod 6: oznam po aktualizácii zmizne sám
        let p = Prekryv { druh: DruhPrekryvu::Novinky { nevidenych: 2, do_: t0 + OZNAM_NOVINIEK_NA }, ..p };
        assert_eq!(p.termin(t0), Some(t0 + OZNAM_NOVINIEK_NA));
    }
}
