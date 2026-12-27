//! **Kreslenie okna PC** (H486) – vzhľad krabičky (téma Okvetie – Noc, prechod do orchideovej fialovej, sklenené
//! panely, plagáty s tieňom, písmo STONKA, ikony ORCHIDEE) v rozložení počítačovej aplikácie. Prvky dizajnového
//! systému (`vzhlad::prvky` – tlačidlá, štítky, bubliny v stavoch bežný / pod myšou / stlačený / zameraný /
//! vypnutý) a typografia pre monitor (`vzhlad::miery` – TEXT, NADPIS …, nie TV). Každý klikateľný prvok sa tu aj
//! zaregistruje ako cieľ myši ([`Ciel`]) – geometria kreslenia a myši je tá istá.

use super::akcie::{DruhFormulara, nazov_akcie};
use super::geometria::{
    self, MEDZERA, OKRAJ, POSUVNIK, RIADOK_PANELU, mriezka, obmedz, skrat, so_stlpcom, uchop, vyska_karty,
    zalom,
};
use super::{
    Akcia, Ciel, Fokus, KAT_OBLUBENE, KurzorPc, Obd, Oblast, Pc, Pohlad, PoleNaObrazovke, PoleTextu, Rol,
    Rozmiestnenie, SEKCIE, SekciaPc, Snimka,
};
use crate::pracovnik::{DetailTitulu, KlucObrazka, ZiadostObrazka};
use crate::rad::StavUlohy;
use crate::riadenie::{Obrazovka, Riadenie, udaje};
use orchidea_pismo::zmiesaj;
use orchidea_tv::iptv::{AkciaStahovania, DruhVod, StavRelacieArchivu};
use orchidea_tv::s3::Plagat;
use orchidea_vzhlad::ikony::Ikona;
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{
    IKONA, NADPIS, NADPIS_VELKY, PODTITUL, POLE, POPIS, R, R_MALE, R_VELKE, Rez, TEXT, TEXT_SILNY, TITUL,
    TLACIDLO, TLACIDLO_MALE, TLACIDLO_REZ,
};
use orchidea_vzhlad::prvky::{self, Druh, Stav};
use orchidea_vzhlad::tema::Tema;

/// Mriežka TV programu: šírka minúty, riadok stanice, stĺpec mien.
pub(super) const BODY_NA_MINUTU: f32 = 4.0;
const RIADOK_TV: f32 = 52.0;
const STLPEC_TV: f32 = 200.0;

/// Riadok stanice v Živej TV.
const RIADOK_STANICE: f32 = 60.0;
/// Hlavička obsahu (nadpis sekcie).
const HLAVICKA: f32 = 64.0;

/// Kreslenie s registráciou cieľov.
struct Kr<'a> {
    k: &'a mut Kreslic,
    t: &'static Tema,
    pc: &'a Pc,
    s: &'a mut Snimka,
    orez: Option<Obd>,
}

impl Kr<'_> {
    fn ciel(&mut self, obd: Obd, akcia: Akcia, kurzor: KurzorPc, bublina: Option<&str>, vypnuty: bool) {
        let obd = match self.orez {
            Some(o) => obd.prienik(&o),
            None => obd,
        };
        if obd.w <= 0.0 || obd.h <= 0.0 {
            return;
        }
        self.s.ciele.push(Ciel { obd, akcia, kurzor, bublina: bublina.map(str::to_string), vypnuty });
    }

    fn nastav_orez(&mut self, o: Option<Obd>) {
        self.orez = o;
        let m = self.k.mierka;
        self.k.nastav_orez(o.map(|o| {
            (
                (o.x * m).floor().max(0.0) as usize,
                (o.y * m).floor().max(0.0) as usize,
                (o.vpravo() * m).ceil().max(0.0) as usize,
                (o.dole() * m).ceil().max(0.0) as usize,
            )
        }));
    }

    /// Orezanie na `o` v rámci terajšieho.
    fn orez_dnu(&mut self, o: Obd) -> Option<Obd> {
        let pred = self.orez;
        let n = pred.map_or(o, |p| o.prienik(&p));
        self.nastav_orez(Some(n));
        pred
    }

    fn stav(&self, a: &Akcia, vypnuty: bool) -> Stav {
        self.pc.stav(a, vypnuty)
    }

    fn sirka_tlacidla(&self, ikona: Option<Ikona>, text: Option<&str>, h: f32) -> f32 {
        let ik = if h >= 32.0 { IKONA } else { 16.0 };
        match (ikona, text) {
            (_, None) => h,
            (None, Some(s)) => self.k.sirka(s, TLACIDLO_REZ) + 32.0,
            (Some(_), Some(s)) => self.k.sirka(s, TLACIDLO_REZ) + ik + 8.0 + 28.0,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn tlacidlo(
        &mut self,
        x: f32,
        y: f32,
        h: f32,
        druh: Druh,
        ikona: Option<Ikona>,
        text: Option<&str>,
        akcia: Akcia,
        vypnuty: bool,
        bublina: Option<&str>,
    ) -> f32 {
        let st = self.stav(&akcia, vypnuty);
        let w = prvky::tlacidlo(self.k, self.t, druh, st, false, x, y, h, ikona, text);
        let kurzor = if vypnuty { KurzorPc::Sipka } else { KurzorPc::Ruka };
        self.ciel(Obd::new(x, y, w, h), akcia, kurzor, bublina, vypnuty);
        w
    }

    /// Tlačidlo zarovnané vpravo ku `x` – vráti jeho ľavý okraj.
    #[allow(clippy::too_many_arguments)]
    fn tlacidlo_vpravo(
        &mut self,
        x: f32,
        y: f32,
        h: f32,
        druh: Druh,
        ikona: Option<Ikona>,
        text: Option<&str>,
        akcia: Akcia,
        vypnuty: bool,
    ) -> f32 {
        let w = self.sirka_tlacidla(ikona, text, h);
        self.tlacidlo(x - w, y, h, druh, ikona, text, akcia, vypnuty, None);
        x - w
    }

    /// Začiarkávacie políčko 20 × 20 bodov.
    fn zaskrt(&mut self, x: f32, y: f32, zapnute: bool, akcia: Akcia, vypnuty: bool) {
        let t = self.t;
        let st = self.stav(&akcia, vypnuty);
        let s = 20.0;
        let vypln = match (zapnute, st) {
            (_, Stav::Vypnuty) => t.prvok,
            (true, Stav::PodMysou) => t.akcent_pod_mysou,
            (true, Stav::Stlaceny) => t.akcent_stlaceny,
            (true, _) => t.akcent,
            (false, Stav::PodMysou | Stav::Stlaceny) => t.prvok_pod_mysou,
            (false, _) => t.prvok,
        };
        self.k.obdlznik(x, y, s, s, 5.0, vypln);
        if !zapnute {
            self.k.ram_dnu(x, y, s, s, 5.0, 1.0, if vypnuty { t.okraj } else { t.okraj_silny });
        } else {
            self.k.ikona(
                Ikona::Fajka,
                x + 2.0,
                y + 2.0,
                16.0,
                if vypnuty { t.text_vypnuty } else { t.akcent_text },
            );
        }
        if st == Stav::Zamerany {
            prvky::zameranie(self.k, t, x, y, s, s, 5.0);
        }
        let kurzor = if vypnuty { KurzorPc::Sipka } else { KurzorPc::Ruka };
        self.ciel(Obd::new(x - 6.0, y - 6.0, s + 12.0, s + 12.0), akcia, kurzor, None, vypnuty);
    }

    /// Oblasť rolovania a jej posuvník (po obsahu – posuvník navrchu).
    fn posuvnik(&mut self, rol: Rol, obd: Obd, obsah: f32, vodorovne: bool) {
        self.s.oblasti.push(Oblast { rol, obd, obsah, vodorovne });
        let stopa = geometria::stopa(obd, vodorovne);
        let okno = if vodorovne { obd.w } else { obd.h };
        let posun = obmedz(self.pc.posun(rol), obsah, okno);
        let Some(u) = uchop(stopa, obsah, posun, vodorovne) else { return };
        let t = self.t;
        let pred = self.orez;
        self.nastav_orez(None);
        self.ciel(stopa, Akcia::StopaPosuvnika(rol), KurzorPc::Sipka, None, false);
        let a = Akcia::Posuvnik(rol);
        let st = self.stav(&a, false);
        let tahany = matches!(self.pc.tahanie, Some(super::Tahanie::Posuvnik { rol: r, .. }) if r == rol);
        let farba = match (st, tahany) {
            (_, true) | (Stav::Stlaceny, _) => t.akcent,
            (Stav::PodMysou, _) => t.text_druhy,
            _ => zmiesaj(t.plocha, t.text_druhy, 140),
        };
        let u2 = u.zmensi(2.0);
        self.k.obdlznik(u2.x, u2.y, u2.w, u2.h, 3.0, farba);
        self.ciel(u, a, KurzorPc::Sipka, None, false);
        self.nastav_orez(pred);
    }

    /// Pole na písanie (kurzor, výber, posun textu, nápoveda v prázdnom poli).
    fn pole(
        &mut self,
        obd: Obd,
        pole: &PoleTextu,
        fokus: Fokus,
        akcia: Akcia,
        napoveda: &str,
        ikona: Option<Ikona>,
    ) {
        let t = self.t;
        let ma_fokus = self.pc.fokus == fokus;
        let st = self.stav(&akcia, false);
        let pod = matches!(st, Stav::PodMysou | Stav::Stlaceny);
        self.k.obdlznik(
            obd.x,
            obd.y,
            obd.w,
            obd.h,
            R_MALE,
            if pod || ma_fokus { t.prvok_pod_mysou } else { t.prvok },
        );
        if ma_fokus {
            self.k.ram_dnu(obd.x, obd.y, obd.w, obd.h, R_MALE, 2.0, t.akcent);
        } else {
            self.k.ram_dnu(obd.x, obd.y, obd.w, obd.h, R_MALE, 1.0, t.okraj_silny);
        }
        let mut x0 = obd.x + 10.0;
        if let Some(i) = ikona {
            self.k.ikona(i, obd.x + 8.0, obd.y + (obd.h - 18.0) / 2.0, 18.0, t.text_druhy);
            x0 += 24.0;
        }
        let vnutro = Obd::new(x0 - 4.0, obd.y + 2.0, (obd.vpravo() - 6.0 - x0).max(1.0), obd.h - 4.0);
        let z = zakladna_v_strede(obd.y, obd.h, TEXT);
        let text = pole.zobrazeny();
        let znaky: Vec<char> = text.chars().collect();
        let mut hranice = Vec::with_capacity(znaky.len() + 1);
        let mut s = String::new();
        hranice.push(0.0);
        for c in &znaky {
            s.push(*c);
            hranice.push(self.k.sirka(&s, TEXT));
        }
        let kurzor_x = hranice.get(pole.kurzor()).copied().unwrap_or(0.0);
        let posun = if ma_fokus { (kurzor_x - vnutro.w + 4.0).max(0.0) } else { 0.0 };
        let pred = self.orez_dnu(vnutro);
        if znaky.is_empty() && !ma_fokus {
            self.k.text(napoveda, x0, z, TEXT, t.text_vypnuty);
        } else if znaky.is_empty() {
            self.k.text(napoveda, x0 + 4.0, z, TEXT, zmiesaj(t.prvok_pod_mysou, t.text_vypnuty, 160));
        }
        if let (Some((a, b)), true) = (pole.vyber(), ma_fokus) {
            let (xa, xb) = (x0 + hranice[a] - posun, x0 + hranice[b] - posun);
            self.k.obdlznik(xa, obd.y + 6.0, xb - xa, obd.h - 12.0, 2.0, zmiesaj(t.prvok, t.akcent, 110));
        }
        self.k.text(&text, x0 - posun, z, TEXT, t.text);
        if ma_fokus {
            self.k.obdlznik(x0 + kurzor_x - posun, obd.y + 7.0, 1.5, obd.h - 14.0, 0.0, t.akcent_v_texte);
        }
        self.nastav_orez(pred);
        let hranice = hranice.iter().map(|h| x0 + h - posun).collect();
        self.s.polia.push(PoleNaObrazovke { fokus, obd, hranice });
        self.ciel(obd, akcia, KurzorPc::Text, None, false);
    }

    /// Sklenený panel (karta).
    fn panel(&mut self, o: Obd, r: f32) {
        let t = self.t;
        self.k.obdlznik_a(o.x, o.y, o.w, o.h, r, t.plocha, 225.0);
        self.k.ram_dnu(o.x, o.y, o.w, o.h, r, 1.0, t.okraj);
    }

    fn text_skrateny(&mut self, s: &str, x: f32, z: f32, w: f32, rez: Rez, f: u32) {
        if w <= 8.0 {
            return;
        }
        let k = &*self.k;
        let s = skrat(s, w, |x| k.sirka(x, rez));
        self.k.text(&s, x, z, rez, f);
    }

    /// Riadok zoznamu: podklad podľa výberu a myši, cieľ.
    fn riadok(&mut self, o: Obd, akcia: Akcia, vybrany: bool) {
        let t = self.t;
        let st = self.stav(&akcia, false);
        let f = match (vybrany, st) {
            (true, _) => Some(zmiesaj(t.plocha, t.akcent, 70)),
            (false, Stav::PodMysou) => Some(t.prvok_pod_mysou),
            (false, Stav::Stlaceny) => Some(t.prvok_stlaceny),
            _ => None,
        };
        if let Some(f) = f {
            self.k.obdlznik(o.x, o.y, o.w, o.h, R, f);
        }
        if vybrany {
            self.k.obdlznik(o.x, o.y + 8.0, 3.0, o.h - 16.0, 1.5, t.akcent);
        }
        if st == Stav::Zamerany {
            prvky::zameranie(self.k, t, o.x, o.y, o.w, o.h, R);
        }
        self.ciel(o, akcia, KurzorPc::Ruka, None, false);
    }

    /// Obrázok vpísaný do obdĺžnika bez orezania (logá staníc).
    fn obrazok_vpisany(&mut self, p: &Plagat, o: Obd) {
        if p.w == 0 || p.h == 0 {
            return;
        }
        let pomer = (o.w / p.w as f32).min(o.h / p.h as f32);
        let (w, h) = (p.w as f32 * pomer, p.h as f32 * pomer);
        self.k.obraz_s_priehladnostou(
            &p.body,
            p.w,
            p.h,
            o.x + (o.w - w) / 2.0,
            o.y + (o.h - h) / 2.0,
            w,
            h,
            0.0,
        );
    }

    /// Plagát alebo náhradná karta s ikonou a názvom.
    fn plagat(&mut self, p: Option<&Plagat>, o: Obd, nazov: &str, ikona: Ikona) {
        let t = self.t;
        match p {
            Some(p) => self.k.obraz(&p.body, p.w, p.h, o.x, o.y, o.w, o.h, R),
            None => {
                self.k.obdlznik_s_prechodom(
                    o.x,
                    o.y,
                    o.w,
                    o.h,
                    R,
                    t.plocha_vyssia,
                    zmiesaj(t.plocha, t.akcent, 40),
                );
                let s = (o.w * 0.28).clamp(20.0, 64.0);
                self.k.ikona(
                    ikona,
                    o.x + (o.w - s) / 2.0,
                    o.y + o.h * 0.3,
                    s,
                    zmiesaj(t.plocha, t.text_druhy, 150),
                );
                let k = &*self.k;
                let riadky = zalom(nazov, o.w - 20.0, 3, |x| k.sirka(x, TEXT_SILNY));
                let mut z = o.y + o.h * 0.3 + s + 28.0;
                for r in riadky {
                    self.k.text_v_strede(&r, o.x, o.w, z, TEXT_SILNY, t.text_druhy);
                    z += 18.0;
                }
            }
        }
    }

    /// Štítky v riadku so zalomením; vráti výšku.
    fn stitky(&mut self, x: f32, y: f32, w: f32, stitky: &[(String, Akcia, bool)]) -> f32 {
        let (mut cx, mut cy) = (x, y);
        let h = 30.0;
        for (text, a, vybrany) in stitky {
            let sw = self.k.sirka(text, TEXT) + 24.0;
            if cx + sw > x + w && cx > x {
                cx = x;
                cy += h + 8.0;
            }
            let st = self.stav(a, false);
            prvky::stitok(self.k, self.t, st, cx, cy, text, *vybrany, h);
            self.ciel(Obd::new(cx, cy, sw, h), a.clone(), KurzorPc::Ruka, None, false);
            cx += sw + 8.0;
        }
        cy + h - y
    }

    fn nadpis(&mut self, o: Obd, nadpis: &str, pod: &str) {
        let t = self.t;
        let x = o.x + OKRAJ;
        let koniec = self.k.text(nadpis, x, o.y + 24.0 + NADPIS_VELKY.velkost, NADPIS_VELKY, t.text);
        if !pod.is_empty() {
            self.text_skrateny(
                pod,
                koniec + 12.0,
                o.y + 24.0 + NADPIS_VELKY.velkost,
                o.vpravo() - koniec - 40.0,
                TEXT,
                t.text_druhy,
            );
        }
    }

    fn sprava_v_strede(&mut self, o: Obd, text: &str, pod: &str) {
        let t = self.t;
        let y = o.y + (o.h / 2.0).min(220.0);
        self.k.text_v_strede(text, o.x, o.w, y, PODTITUL, t.text_druhy);
        if !pod.is_empty() {
            let k = &*self.k;
            let riadky = zalom(pod, (o.w - 80.0).min(640.0), 3, |x| k.sirka(x, TEXT));
            let mut z = y + 30.0;
            for r in riadky {
                self.k.text_v_strede(&r, o.x, o.w, z, TEXT, t.text_vypnuty);
                z += 20.0;
            }
        }
    }
}

/// Veľkosť súboru ako vo Windows (KB, MB, GB).
pub(super) fn velkost(b: u64) -> String {
    let b = b as f64;
    if b >= 1024.0 * 1024.0 * 1024.0 {
        format!("{:.2} GB", b / 1024.0 / 1024.0 / 1024.0).replace('.', ",")
    } else if b >= 1024.0 * 1024.0 {
        format!("{:.1} MB", b / 1024.0 / 1024.0).replace('.', ",")
    } else {
        format!("{:.0} KB", b / 1024.0)
    }
}

impl Riadenie {
    /// Nakreslí celé okno PC.
    pub(super) fn kresli_pc(&self, p: &Pc, k: &mut Kreslic, s: &mut Snimka) {
        let t = orchidea_vzhlad::tema::TEMY[0];
        let (w, h) = (s.w, s.h);
        let mut kr = Kr { k, t, pc: p, s, orez: None };
        kr.k.obdlznik_s_prechodom(0.0, 0.0, w, h, 0.0, t.okolie, zmiesaj(t.okolie, t.akcent, 26));
        let formular = self.pc_formular();
        if formular == Some(DruhFormulara::Prihlasenie(false)) {
            // prvé spustenie: len prihlásenie (bez sekcií)
            self.kresli_formular(&mut kr, w, h, false);
            self.kresli_bublinu(&mut kr, w);
            return;
        }
        let c = geometria::casti(w, h);
        self.kresli_panel(&mut kr, c.panel);
        self.kresli_listu(&mut kr, c.lista);
        self.kresli_obsah(&mut kr, c.obsah);
        self.kresli_stav(&mut kr, c.stav);
        if formular.is_some() {
            self.kresli_formular(&mut kr, w, h, true);
        } else {
            self.kresli_hlasenie(&mut kr, c.obsah);
        }
        self.kresli_ponuku(&mut kr, w, h);
        self.kresli_bublinu(&mut kr, w);
    }

    fn kresli_panel(&self, kr: &mut Kr, o: Obd) {
        let t = kr.t;
        kr.k.obdlznik_a(o.x, o.y, o.w, o.h, 0.0, t.plocha, 205.0);
        kr.k.obdlznik(o.vpravo() - 1.0, o.y, 1.0, o.h, 0.0, t.okraj);
        kr.k.text("ORCHIDEA", o.x + 24.0, o.y + 36.0, NADPIS_VELKY, t.akcent_v_texte);
        kr.k.text("IPTV · sťahovanie", o.x + 24.0, o.y + 56.0, POPIS, t.text_druhy);
        let mut y = o.y + 80.0;
        let bezi =
            self.rad.snimka().iter().filter(|u| matches!(u.stav, StavUlohy::Bezi | StavUlohy::Caka)).count();
        for s in SEKCIE {
            if s == SekciaPc::Navrh {
                kr.k.obdlznik(o.x + 20.0, y + 6.0, o.w - 40.0, 1.0, 0.0, t.okraj);
                y += 14.0;
            }
            let r = Obd::new(o.x + 10.0, y, o.w - 20.0, RIADOK_PANELU);
            let a = Akcia::Sekcia(s);
            let aktivna = kr.pc.sekcia == s;
            let st = kr.stav(&a, false);
            let vypln = match (aktivna, st) {
                (true, _) => Some(zmiesaj(t.plocha, t.akcent, 64)),
                (_, Stav::Stlaceny) => Some(t.prvok_stlaceny),
                (_, Stav::PodMysou) => Some(t.prvok_pod_mysou),
                _ => None,
            };
            if let Some(f) = vypln {
                kr.k.obdlznik(r.x, r.y, r.w, r.h, R, f);
            }
            if aktivna {
                kr.k.obdlznik(r.x, r.y + 10.0, 3.0, r.h - 20.0, 1.5, t.akcent);
            }
            let f = if aktivna { t.akcent_v_texte } else { t.text };
            kr.k.ikona(s.ikona(), r.x + 14.0, r.y + (r.h - IKONA) / 2.0, IKONA, f);
            kr.k.text(
                s.nazov(),
                r.x + 46.0,
                zakladna_v_strede(r.y, r.h, if aktivna { TEXT_SILNY } else { TEXT }),
                if aktivna { TEXT_SILNY } else { TEXT },
                f,
            );
            let pocet = match s {
                SekciaPc::Navrh => self.navrh.len(),
                SekciaPc::Stahovanie => bezi,
                _ => 0,
            };
            if pocet > 0 {
                let n = pocet.to_string();
                let bw = kr.k.sirka(&n, POPIS) + 14.0;
                kr.k.obdlznik(r.vpravo() - bw - 10.0, r.y + 11.0, bw, 18.0, 9.0, t.akcent);
                kr.k.text_v_strede(
                    &n,
                    r.vpravo() - bw - 10.0,
                    bw,
                    r.y + 11.0 + 9.0 + POPIS.velkost / 2.0,
                    POPIS,
                    t.akcent_text,
                );
            }
            if st == Stav::Zamerany {
                prvky::zameranie(kr.k, t, r.x, r.y, r.w, r.h, R);
            }
            kr.ciel(r, a, KurzorPc::Ruka, None, false);
            y += RIADOK_PANELU + 2.0;
        }
        let v = format!("verzia {}", env!("CARGO_PKG_VERSION"));
        kr.k.text(&v, o.x + 24.0, o.dole() - 16.0, POPIS, t.text_vypnuty);
    }

    fn kresli_listu(&self, kr: &mut Kr, o: Obd) {
        let t = kr.t;
        kr.k.obdlznik(o.x, o.dole() - 1.0, o.w, 1.0, 0.0, t.okraj);
        let napoveda = match kr.pc.sekcia {
            SekciaPc::Filmy => "Hľadať filmy … (Enter = hľadať na serveri)",
            SekciaPc::Serialy => "Hľadať seriály … (Enter = hľadať na serveri)",
            SekciaPc::Archiv => "Hľadať stanice s archívom …",
            _ => "Hľadať stanice …",
        };
        let pw = (o.w - 300.0).clamp(160.0, 480.0);
        let pole = Obd::new(o.x + OKRAJ, o.y + (o.h - 36.0) / 2.0, pw, 36.0);
        kr.pole(pole, &kr.pc.hladat.clone(), Fokus::Hladat, Akcia::Hladat, napoveda, Some(Ikona::Hladat));
        if !kr.pc.hladat.je_prazdne() {
            kr.tlacidlo(
                pole.vpravo() - 32.0,
                pole.y + 4.0,
                TLACIDLO_MALE,
                Druh::Ikona,
                Some(Ikona::Zavriet),
                None,
                Akcia::VymazHladanie,
                false,
                Some("Vymazať hľadanie (Esc)"),
            );
        }
        // vpravo: účet (len písmeno, nikdy meno poskytovateľa) a Obnoviť
        let y = o.y + (o.h - TLACIDLO) / 2.0;
        let mut x = o.vpravo() - OKRAJ;
        let ucet_text = if self.ucet.is_some() { "Účet IPTV" } else { "Bez účtu" };
        let uw = kr.k.sirka(ucet_text, TEXT) + 52.0;
        x -= uw;
        let a = Akcia::Ucet;
        let st = kr.stav(&a, false);
        if matches!(st, Stav::PodMysou | Stav::Stlaceny) {
            kr.k.obdlznik(x, y, uw, TLACIDLO, R, t.prvok_pod_mysou);
        }
        let pismeno = self
            .ucet
            .as_ref()
            .and_then(|u| u.meno.chars().next())
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| "?".into());
        kr.k.kruh(x + 18.0, y + TLACIDLO / 2.0, 13.0, t.akcent);
        kr.k.text_v_strede(
            &pismeno,
            x + 5.0,
            26.0,
            zakladna_v_strede(y, TLACIDLO, TEXT_SILNY),
            TEXT_SILNY,
            t.akcent_text,
        );
        kr.k.text(ucet_text, x + 40.0, zakladna_v_strede(y, TLACIDLO, TEXT), TEXT, t.text);
        if st == Stav::Zamerany {
            prvky::zameranie(kr.k, t, x, y, uw, TLACIDLO, R);
        }
        kr.ciel(Obd::new(x, y, uw, TLACIDLO), a, KurzorPc::Ruka, Some("Účet a nastavenia"), false);
        x -= 8.0 + TLACIDLO;
        kr.tlacidlo(
            x,
            y,
            TLACIDLO,
            Druh::Ikona,
            Some(Ikona::Znova),
            None,
            Akcia::Obnovit,
            self.ucet.is_none(),
            Some("Obnoviť zoznamy zo servera (F5)"),
        );
    }

    fn kresli_stav(&self, kr: &mut Kr, o: Obd) {
        let t = kr.t;
        kr.k.obdlznik_a(o.x, o.y, o.w, o.h, 0.0, t.plocha, 235.0);
        kr.k.obdlznik(o.x, o.y, o.w, 1.0, 0.0, t.okraj);
        let u = self.rad.snimka();
        let pocet = |f: fn(&StavUlohy) -> bool| u.iter().filter(|x| f(&x.stav)).count();
        let bezi = pocet(|s| *s == StavUlohy::Bezi);
        let caka = pocet(|s| *s == StavUlohy::Caka);
        let hotove = pocet(|s| *s == StavUlohy::Hotova);
        let mut text = format!("Sťahovanie: {bezi} beží · {caka} čaká · {hotove} hotové");
        if !self.navrh.is_empty() {
            text.push_str(&format!(" · na stiahnutie {}", self.navrh.len()));
        }
        if matches!(self.obrazovka, Obrazovka::Uvod) && !kr.pc.nacitane && self.ucet.is_some() {
            text = format!("Načítavam zoznamy … · {text}");
        }
        let z = zakladna_v_strede(o.y, o.h, POPIS);
        kr.k.text(&text, o.x + 16.0, z, POPIS, t.text_druhy);
        if let Some((_, Some(b))) = kr.pc.volne {
            let v = format!("Voľné miesto: {}", velkost(b));
            kr.k.text_vpravo(&v, o.vpravo() - 16.0, z, POPIS, t.text_druhy);
        }
    }

    fn kresli_obsah(&self, kr: &mut Kr, o: Obd) {
        let p = kr.pc;
        if let Obrazovka::Chyba(_) = &self.obrazovka {
            let text = self.hlasenie.clone().unwrap_or_else(|| "Zoznam staníc sa nepodarilo načítať.".into());
            kr.sprava_v_strede(o, "Pripojenie k IPTV sa nepodarilo", &text);
            let y = o.y + (o.h / 2.0).min(220.0) + 100.0;
            let w1 = kr.sirka_tlacidla(None, Some("Skúsiť znova"), TLACIDLO);
            let w2 = kr.sirka_tlacidla(None, Some("Zmeniť účet"), TLACIDLO);
            let x = o.x + (o.w - w1 - w2 - 12.0) / 2.0;
            kr.tlacidlo(
                x,
                y,
                TLACIDLO,
                Druh::Hlavne,
                None,
                Some("Skúsiť znova"),
                Akcia::Tlacidlo(0),
                false,
                None,
            );
            kr.tlacidlo(
                x + w1 + 12.0,
                y,
                TLACIDLO,
                Druh::Druhe,
                None,
                Some("Zmeniť účet"),
                Akcia::Tlacidlo(1),
                false,
                None,
            );
            return;
        }
        let bez_stanic =
            !p.nacitane && matches!(p.sekcia, SekciaPc::ZivaTv | SekciaPc::Archiv | SekciaPc::TvProgram);
        if bez_stanic && p.pohlad == Pohlad::Zoznam {
            let t = if self.ucet.is_some() {
                "Načítavam zoznam staníc …"
            } else {
                "Najprv sa prihlás k IPTV"
            };
            return kr.sprava_v_strede(o, t, "Filmy a seriály sa dajú prezerať už teraz.");
        }
        match (p.sekcia, p.pohlad) {
            (_, Pohlad::Detail(d, id)) => self.kresli_detail(kr, o, d, id),
            (_, Pohlad::Archiv(i)) if i < self.stanice.len() => self.kresli_archiv(kr, o, i),
            (SekciaPc::ZivaTv | SekciaPc::Archiv, _) => self.kresli_stanice(kr, o),
            (SekciaPc::Filmy | SekciaPc::Serialy, _) => self.kresli_mriezku(kr, o),
            (SekciaPc::Navrh, _) => self.kresli_navrh(kr, o),
            (SekciaPc::Stahovanie, _) => self.kresli_stahovanie(kr, o),
            (SekciaPc::Nastavenia, _) => self.kresli_nastavenia(kr, o),
            (SekciaPc::TvProgram, _) => self.kresli_tv_program(kr, o),
        }
    }

    /// Stĺpec kategórií (Živá TV, Archív, Filmy, Seriály).
    fn kresli_kategorie(&self, kr: &mut Kr, o: Obd) {
        let t = kr.t;
        kr.k.obdlznik_a(o.x, o.y, o.w, o.h, 0.0, t.plocha, 110.0);
        kr.k.obdlznik(o.vpravo() - 1.0, o.y, 1.0, o.h, 0.0, t.okraj);
        kr.k.text("Kategórie", o.x + 20.0, o.y + 30.0, NADPIS, t.text_druhy);
        let kat = self.pc_kategorie(kr.pc.sekcia);
        let vybrana = kr.pc.kategoria().to_string();
        let oblast = Obd::new(o.x, o.y + 44.0, o.w, o.h - 44.0);
        let rh = 36.0;
        let obsah = kat.len() as f32 * rh + 12.0;
        let posun = obmedz(kr.pc.posun(Rol::Kategorie), obsah, oblast.h);
        let pred = kr.orez_dnu(oblast);
        for (i, (meno, kluc)) in kat.iter().enumerate() {
            let y = oblast.y + i as f32 * rh - posun;
            if y + rh < oblast.y || y > oblast.dole() {
                continue;
            }
            let r = Obd::new(o.x + 10.0, y + 2.0, o.w - 20.0 - POSUVNIK, rh - 4.0);
            let a = Akcia::Kategoria(i);
            let vyb = &vybrana == kluc;
            let st = kr.stav(&a, false);
            let (vypln, f) = match (vyb, st) {
                (true, _) => (Some(t.akcent), t.akcent_text),
                (_, Stav::PodMysou) => (Some(t.prvok_pod_mysou), t.text),
                (_, Stav::Stlaceny) => (Some(t.prvok_stlaceny), t.text),
                _ => (None, t.text),
            };
            if let Some(v) = vypln {
                kr.k.obdlznik(r.x, r.y, r.w, r.h, R, v);
            }
            let ikona = match kluc.as_str() {
                KAT_OBLUBENE => Some(Ikona::Hviezda),
                super::KAT_HISTORIA => Some(Ikona::Historia),
                super::KAT_VYSLEDKY => Some(Ikona::Hladat),
                _ => None,
            };
            let mut x = r.x + 12.0;
            if let Some(ik) = ikona {
                kr.k.ikona(ik, x, r.y + (r.h - 16.0) / 2.0, 16.0, f);
                x += 24.0;
            }
            kr.text_skrateny(meno, x, zakladna_v_strede(r.y, r.h, TEXT), r.vpravo() - x - 8.0, TEXT, f);
            if st == Stav::Zamerany {
                prvky::zameranie(kr.k, t, r.x, r.y, r.w, r.h, R);
            }
            kr.ciel(r, a, KurzorPc::Ruka, None, false);
        }
        kr.nastav_orez(pred);
        kr.posuvnik(Rol::Kategorie, oblast, obsah, false);
    }

    fn popis_kategorie(&self, p: &Pc) -> String {
        let k = p.kategoria();
        if !p.hladat.je_prazdne() {
            return format!("· hľadanie „{}“", p.hladat.text());
        }
        self.pc_kategorie(p.sekcia)
            .into_iter()
            .find(|x| x.1 == k)
            .map(|x| format!("· {}", x.0))
            .unwrap_or_default()
    }

    /// Zoznam staníc (Živá TV, Archív): číslo, logo, meno, program teraz, archív, obľúbená.
    fn kresli_stanice(&self, kr: &mut Kr, o: Obd) {
        let t = kr.t;
        let (kat, zoznam) = so_stlpcom(o);
        self.kresli_kategorie(kr, kat);
        let v = self.pc_stanice();
        let pod = format!("{} · {} staníc", self.popis_kategorie(kr.pc), v.len());
        kr.nadpis(zoznam, kr.pc.sekcia.nazov(), &pod);
        let oblast = Obd::new(zoznam.x, zoznam.y + HLAVICKA, zoznam.w, zoznam.h - HLAVICKA);
        if v.is_empty() {
            let text = match kr.pc.kategoria() {
                KAT_OBLUBENE => {
                    "Zatiaľ žiadne obľúbené – pravým tlačidlom na stanicu → Pridať do obľúbených."
                }
                super::KAT_HISTORIA => "Zatiaľ nič – stanice, ktorých archív otvoríš, sa ukážu tu.",
                _ => "Nič sa nenašlo.",
            };
            return kr.sprava_v_strede(oblast, "Žiadne stanice", text);
        }
        let rh = RIADOK_STANICE;
        let obsah = v.len() as f32 * rh + 16.0;
        kr.s.rozmiestnenie = Some(Rozmiestnenie { stlpcov: 1, vyska_riadka: rh, okno: oblast.h });
        let posun = obmedz(kr.pc.posun(Rol::Obsah), obsah, oblast.h);
        let vybrana = kr.pc.vybrana();
        let teraz = self.teraz();
        let pred = kr.orez_dnu(oblast);
        let prvy = (posun / rh).floor() as usize;
        let posledny = (((posun + oblast.h) / rh).ceil() as usize).min(v.len());
        let mierka = kr.k.mierka;
        for (i, &st) in v.iter().enumerate().take(posledny).skip(prvy) {
            let s = &self.stanice[st];
            let y = oblast.y + i as f32 * rh - posun;
            let r = Obd::new(oblast.x + 16.0, y + 2.0, oblast.w - 32.0 - POSUVNIK, rh - 4.0);
            kr.riadok(r, Akcia::Polozka(i), vybrana == Some(i));
            let cislo = s.cislo.unwrap_or(st as u32 + 1).to_string();
            kr.k.cisla_vpravo(&cislo, r.x + 44.0, zakladna_v_strede(r.y, r.h, TEXT), TEXT, t.text_druhy);
            let logo = Obd::new(r.x + 56.0, r.y + 8.0, 64.0, r.h - 16.0);
            kr.k.obdlznik(logo.x, logo.y, logo.w, logo.h, R_MALE, t.prvok);
            match kr.pc.loga.get(&st) {
                Some(l) => kr.obrazok_vpisany(l, logo.zmensi(3.0)),
                None => {
                    let skratka: String = s.meno.chars().filter(|c| c.is_alphanumeric()).take(3).collect();
                    kr.k.text_v_strede(
                        &skratka,
                        logo.x,
                        logo.w,
                        zakladna_v_strede(logo.y, logo.h, POPIS),
                        POPIS,
                        t.text_druhy,
                    );
                    if let Some(a) = &s.logo {
                        kr.s.plagaty.push(ZiadostObrazka {
                            kluc: KlucObrazka::Logo(st),
                            adresa: a.clone(),
                            sirka: (64.0 * mierka).ceil() as usize,
                        });
                    }
                }
            }
            let x = logo.vpravo() + 16.0;
            let vpravo = r.vpravo() - 150.0;
            kr.text_skrateny(&s.meno, x, r.y + 24.0, vpravo - x, TEXT_SILNY, t.text);
            kr.s.program.push((st, s.id));
            if let Some((teraz_r, dalej)) = kr.pc.program.get(&st) {
                let mut riadok = String::new();
                if let Some(rr) = teraz_r {
                    riadok = format!("{} {}", crate::cas::hodiny(rr.zaciatok, self.pasmo_min), rr.nazov);
                    if let Some(kon) = rr.koniec {
                        let podiel = ((teraz - rr.zaciatok) as f32 / (kon - rr.zaciatok).max(1) as f32)
                            .clamp(0.0, 1.0);
                        kr.k.obdlznik(x, r.y + 46.0, 80.0, 3.0, 1.5, t.prvok_stlaceny);
                        kr.k.obdlznik(x, r.y + 46.0, 80.0 * podiel, 3.0, 1.5, t.akcent);
                    }
                }
                if let Some(d) = dalej {
                    riadok.push_str(&format!(
                        "   ·   potom {} {}",
                        crate::cas::hodiny(d.zaciatok, self.pasmo_min),
                        d.nazov
                    ));
                }
                kr.text_skrateny(&riadok, x + 90.0, r.y + 50.0, vpravo - x - 90.0, POPIS, t.text_druhy);
            }
            if s.archiv_dni > 0 {
                let txt = format!("Archív {} d", s.archiv_dni);
                let a = Akcia::OtvoritArchiv(st);
                let sw = kr.k.sirka(&txt, TEXT) + 24.0;
                let sx = r.vpravo() - 48.0 - sw;
                let stv = kr.stav(&a, false);
                prvky::stitok(kr.k, t, stv, sx, r.y + (r.h - 28.0) / 2.0, &txt, false, 28.0);
                kr.ciel(
                    Obd::new(sx, r.y + (r.h - 28.0) / 2.0, sw, 28.0),
                    a,
                    KurzorPc::Ruka,
                    Some("Otvoriť archív stanice"),
                    false,
                );
            }
            let ob = self.oblubene.stanice.contains(&s.id);
            let a = Akcia::OblubenaStanica(st);
            let stv = kr.stav(&a, false);
            let bx = r.vpravo() - 40.0;
            let by = r.y + (r.h - 32.0) / 2.0;
            if matches!(stv, Stav::PodMysou | Stav::Stlaceny) {
                kr.k.obdlznik(bx, by, 32.0, 32.0, R_MALE, t.prvok_pod_mysou);
            }
            let (ik, f) =
                if ob { (Ikona::Hviezda, t.hviezda) } else { (Ikona::HviezdaPrazdna, t.text_druhy) };
            kr.k.ikona(ik, bx + 6.0, by + 6.0, 20.0, f);
            let bub = if ob { "Odobrať z obľúbených" } else { "Pridať do obľúbených" };
            kr.ciel(Obd::new(bx, by, 32.0, 32.0), a, KurzorPc::Ruka, Some(bub), false);
        }
        kr.nastav_orez(pred);
        kr.posuvnik(Rol::Obsah, oblast, obsah, false);
    }

    /// Mriežka plagátov (Filmy, Seriály) – plynulé rolovanie po bodoch.
    fn kresli_mriezku(&self, kr: &mut Kr, o: Obd) {
        let t = kr.t;
        let Some(druh) = kr.pc.sekcia.druh() else { return };
        let (kat, zoznam) = so_stlpcom(o);
        self.kresli_kategorie(kr, kat);
        let (ids, nacitava) = self.pc_tituly();
        let pod = format!("{} · {} titulov", self.popis_kategorie(kr.pc), ids.len());
        kr.nadpis(zoznam, kr.pc.sekcia.nazov(), &pod);
        let oblast = Obd::new(zoznam.x, zoznam.y + HLAVICKA, zoznam.w, zoznam.h - HLAVICKA);
        if ids.is_empty() {
            let (a, b) = if nacitava {
                ("Načítavam …", "")
            } else {
                match kr.pc.kategoria() {
                    KAT_OBLUBENE => (
                        "Žiadne obľúbené",
                        "Pravým tlačidlom na titul → Pridať do obľúbených, alebo hviezdička v detaile.",
                    ),
                    super::KAT_HISTORIA => ("Zatiaľ nič", "Tituly, ktorých detail otvoríš, sa ukážu tu."),
                    _ => ("Nič sa nenašlo", "Skús inú kategóriu alebo hľadanie (Enter hľadá na serveri)."),
                }
            };
            return kr.sprava_v_strede(oblast, a, b);
        }
        let (stlpcov, karta) = mriezka(oblast.w);
        let vk = vyska_karty(karta);
        let rh = vk + MEDZERA;
        let riadkov = ids.len().div_ceil(stlpcov);
        let obsah = riadkov as f32 * rh + OKRAJ;
        kr.s.rozmiestnenie = Some(Rozmiestnenie { stlpcov, vyska_riadka: rh, okno: oblast.h });
        let posun = obmedz(kr.pc.posun(Rol::Obsah), obsah, oblast.h);
        let vybrana = kr.pc.vybrana();
        let pred = kr.orez_dnu(oblast);
        let prvy = ((posun - OKRAJ).max(0.0) / rh).floor() as usize;
        let posledny = (((posun + oblast.h) / rh).ceil() as usize + 1).min(riadkov);
        let mierka = kr.k.mierka;
        let ikona = if druh == DruhVod::Filmy { Ikona::Film } else { Ikona::Serial };
        for r in prvy..posledny {
            for c in 0..stlpcov {
                let i = r * stlpcov + c;
                let Some(&id) = ids.get(i) else { break };
                let Some(titul) = self.tituly.get(&(druh, id)) else { continue };
                let x = oblast.x + OKRAJ + c as f32 * (karta + MEDZERA);
                let y = oblast.y + 8.0 + r as f32 * rh - posun;
                let a = Akcia::Polozka(i);
                let st = kr.stav(&a, false);
                let pod_mysou = matches!(st, Stav::PodMysou | Stav::Stlaceny);
                let dvih = if pod_mysou { 3.0 } else { 0.0 };
                let pl = Obd::new(x, y - dvih, karta, karta * 1.5);
                // tieň len pod kartou pod myšou (zdvihnutá) – plná mriežka bez tieňov sa kreslí rýchlejšie
                if pod_mysou || vybrana == Some(i) {
                    kr.k.tien(pl.x, pl.y, pl.w, pl.h, R, 14.0, t.tien);
                }
                let plagat = kr.pc.plagaty.get(&(druh, id));
                kr.plagat(plagat, pl, titul.meno(), ikona);
                if plagat.is_none()
                    && let Some(adresa) = titul.plagat()
                {
                    kr.s.plagaty.push(ZiadostObrazka {
                        kluc: KlucObrazka::Plagat(druh, id),
                        adresa: adresa.to_string(),
                        sirka: (karta * mierka).ceil() as usize,
                    });
                }
                if vybrana == Some(i) {
                    kr.k.ram(pl.x - 3.0, pl.y - 3.0, pl.w + 6.0, pl.h + 6.0, R + 3.0, 2.5, t.akcent);
                } else if pod_mysou {
                    kr.k.ram(pl.x - 2.0, pl.y - 2.0, pl.w + 4.0, pl.h + 4.0, R + 2.0, 1.5, t.okraj_silny);
                }
                if st == Stav::Zamerany {
                    prvky::zameranie(kr.k, t, pl.x, pl.y, pl.w, pl.h, R);
                }
                if self.oblubene.tituly.contains(&(druh, id)) {
                    kr.k.kruh(pl.vpravo() - 16.0, pl.y + 16.0, 12.0, zmiesaj(t.okolie, t.plocha, 120));
                    kr.k.ikona(Ikona::Hviezda, pl.vpravo() - 24.0, pl.y + 8.0, 16.0, t.hviezda);
                }
                let zt = pl.dole() + dvih + 22.0;
                kr.text_skrateny(
                    titul.meno(),
                    x,
                    zt,
                    karta,
                    TEXT_SILNY,
                    if vybrana == Some(i) { t.akcent_v_texte } else { t.text },
                );
                if let Some(rok) = titul.rok() {
                    kr.k.cisla(&rok.to_string(), x, zt + 18.0, POPIS, t.text_druhy);
                }
                kr.ciel(Obd::new(x, y, karta, vk), a, KurzorPc::Ruka, None, false);
            }
        }
        kr.nastav_orez(pred);
        kr.posuvnik(Rol::Obsah, oblast, obsah, false);
    }

    /// Detail filmu alebo seriálu: plagát, údaje, Stiahnuť, sezóny a diely so začiarknutím.
    fn kresli_detail(&self, kr: &mut Kr, o: Obd, druh: DruhVod, id: u64) {
        let t = kr.t;
        kr.tlacidlo(
            o.x + OKRAJ,
            o.y + 14.0,
            TLACIDLO,
            Druh::Druhe,
            Some(Ikona::Dozadu),
            Some("Späť"),
            Akcia::Spat,
            false,
            Some("Späť na zoznam (Esc)"),
        );
        let oblast = Obd::new(o.x, o.y + 60.0, o.w, o.h - 60.0);
        let posun = kr.pc.posun(Rol::Detail);
        let pred = kr.orez_dnu(oblast);
        let x0 = oblast.x + OKRAJ;
        let y0 = oblast.y + 12.0 - posun;
        let pw = geometria::SIRKA_PLAGATU_DETAILU.min(oblast.w * 0.3);
        let pl = Obd::new(x0, y0, pw, pw * 1.5);
        let titul = self.tituly.get(&(druh, id));
        let detail = self.detail.as_ref().filter(|d| d.0 == druh && d.1 == id).map(|d| &d.2);
        let meno = match detail {
            Some(DetailTitulu::Film(f)) => f.film.meno.clone(),
            Some(DetailTitulu::Serial(s)) => s.serial.clone(),
            None => titul.map(|t| t.meno().to_string()).unwrap_or_default(),
        };
        kr.k.tien(pl.x, pl.y, pl.w, pl.h, R_VELKE, 16.0, t.tien);
        let plagat = kr
            .pc
            .detail_plagat
            .as_ref()
            .filter(|x| x.0 == (druh, id))
            .map(|x| &x.1)
            .or_else(|| kr.pc.plagaty.get(&(druh, id)));
        kr.plagat(plagat, pl, &meno, if druh == DruhVod::Filmy { Ikona::Film } else { Ikona::Serial });
        let x1 = pl.vpravo() + 32.0;
        let w1 = (oblast.vpravo() - OKRAJ - POSUVNIK - x1).max(120.0);
        let k = &*kr.k;
        let mut y = y0 + TITUL.velkost + 4.0;
        for r in zalom(&meno, w1, 2, |x| k.sirka(x, TITUL)) {
            kr.k.text(&r, x1, y, TITUL, t.text);
            y += TITUL.velkost + 12.0;
        }
        // údaje: rok · žáner · dĺžka · hodnotenie
        let mut udaje: Vec<String> = Vec::new();
        let (popis, reziser, herci, jazyky) = match detail {
            Some(DetailTitulu::Film(f)) => {
                if let Some(r) = f.film.rok {
                    udaje.push(r.to_string());
                }
                udaje.extend(f.zaner.clone());
                if let Some(s) = f.trvanie_s.filter(|s| *s > 0) {
                    udaje.push(crate::cas::dlzka(u64::from(s)));
                }
                if let Some(h) = f.hodnotenie.filter(|h| *h > 0.0) {
                    udaje.push(format!("★ {h:.1}").replace('.', ","));
                }
                (f.popis.clone(), f.reziser.clone(), f.herci.clone(), f.jazyky.clone())
            }
            Some(DetailTitulu::Serial(s)) => {
                if let Some(r) = s.info.datum.as_deref().and_then(|d| d.get(..4)) {
                    udaje.push(r.to_string());
                }
                udaje.extend(s.info.zaner.clone());
                udaje.push(format!("{} sezón · {} dielov", s.serie().len(), s.diely.len()));
                if let Some(h) = s.info.hodnotenie.filter(|h| *h > 0.0) {
                    udaje.push(format!("★ {h:.1}").replace('.', ","));
                }
                (s.info.popis.clone(), s.info.reziser.clone(), s.info.herci.clone(), Vec::new())
            }
            None => {
                if let Some(r) = titul.and_then(|t| t.rok()) {
                    udaje.push(r.to_string());
                }
                udaje.push("načítavam podrobnosti …".into());
                (None, None, None, Vec::new())
            }
        };
        kr.text_skrateny(&udaje.join("  ·  "), x1, y, w1, TEXT, t.text_druhy);
        y += 26.0;
        // tlačidlá (zalomia sa, keď sa nezmestia vedľa seba)
        let n_vybranych = kr.pc.diely.len();
        let txt_vybrane = format!("Stiahnuť vybrané ({n_vybranych})");
        let ob = self.oblubene.tituly.contains(&(druh, id));
        type Tl<'a> = (Druh, Ikona, &'a str, Akcia, bool, Option<&'a str>);
        let mut tlacidla: Vec<Tl> = Vec::new();
        match detail {
            Some(DetailTitulu::Film(f)) if self.pc_film_v_navrhu(&f.film) => tlacidla.push((
                Druh::Druhe,
                Ikona::Fajka,
                "V návrhu",
                Akcia::StiahnutTitul,
                true,
                Some("Už je v návrhu k stiahnutiu alebo v sťahovaní"),
            )),
            Some(DetailTitulu::Film(_)) => tlacidla.push((
                Druh::Hlavne,
                Ikona::Ulozit,
                "Stiahnuť",
                Akcia::StiahnutTitul,
                false,
                Some("Pridať do návrhu k stiahnutiu"),
            )),
            Some(DetailTitulu::Serial(_)) => {
                tlacidla.push((
                    Druh::Hlavne,
                    Ikona::Ulozit,
                    &txt_vybrane,
                    Akcia::StiahnutVybrane,
                    n_vybranych == 0,
                    Some("Začiarknuté diely do návrhu k stiahnutiu"),
                ));
                tlacidla.push((
                    Druh::Druhe,
                    Ikona::Fajka,
                    "Vybrať celú sezónu",
                    Akcia::VybratVsetkyDiely,
                    false,
                    None,
                ));
            }
            None => {}
        }
        tlacidla.push((
            Druh::Druhe,
            Ikona::Prehrat,
            "Prehrať",
            Akcia::Prehrat,
            true,
            Some("Prehrávanie príde neskôr (komplexný prehrávač)"),
        ));
        let (ik, txt) = if ob {
            (Ikona::Hviezda, "V obľúbených")
        } else {
            (Ikona::HviezdaPrazdna, "Do obľúbených")
        };
        tlacidla.push((Druh::Druhe, ik, txt, Akcia::Oblubeny, false, None));
        let mut bx = x1;
        for (druh_t, ik, txt, a, vyp, bub) in tlacidla {
            let bw = kr.sirka_tlacidla(Some(ik), Some(txt), TLACIDLO);
            if bx > x1 && bx + bw > x1 + w1 {
                bx = x1;
                y += TLACIDLO + 10.0;
            }
            bx += kr.tlacidlo(bx, y, TLACIDLO, druh_t, Some(ik), Some(txt), a, vyp, bub) + 12.0;
        }
        y += TLACIDLO + 24.0;
        let k = &*kr.k;
        let mut riadky_textu: Vec<(Rez, u32, String)> = Vec::new();
        if let Some(p) = popis.filter(|p| !p.trim().is_empty()) {
            for r in zalom(&p, w1, 10, |x| k.sirka(x, TEXT)) {
                riadky_textu.push((TEXT, t.text, r));
            }
        }
        for (nazov, hodnota) in [("Réžia", reziser), ("Hrajú", herci)] {
            if let Some(h) = hodnota.filter(|h| !h.trim().is_empty()) {
                riadky_textu.push((TEXT_SILNY, t.text_druhy, nazov.to_string()));
                for r in zalom(&h, w1, 3, |x| k.sirka(x, TEXT)) {
                    riadky_textu.push((TEXT, t.text, r));
                }
            }
        }
        if !jazyky.is_empty() {
            riadky_textu.push((TEXT_SILNY, t.text_druhy, "Zvuk".into()));
            riadky_textu.push((TEXT, t.text, jazyky.join(", ")));
        }
        for (rez, f, r) in riadky_textu {
            if rez == TEXT_SILNY {
                y += 8.0;
            }
            kr.k.text(&r, x1, y + rez.velkost, rez, f);
            y += 21.0;
        }
        y = y.max(pl.dole()) + 28.0;
        if let Some(DetailTitulu::Serial(s)) = detail {
            y = self.kresli_diely(kr, s, x0, y, oblast.vpravo() - OKRAJ - POSUVNIK - x0);
        }
        kr.nastav_orez(pred);
        let obsah = y + posun - oblast.y + OKRAJ;
        kr.posuvnik(Rol::Detail, oblast, obsah, false);
    }

    fn kresli_diely(&self, kr: &mut Kr, s: &crate::katalog::Diely, x: f32, mut y: f32, w: f32) -> f32 {
        let t = kr.t;
        let sezona = kr.pc.sezona.or_else(|| s.serie().first().copied());
        let stitky: Vec<(String, Akcia, bool)> = s
            .serie()
            .into_iter()
            .map(|n| (format!("Sezóna {n}"), Akcia::Sezona(n), Some(n) == sezona))
            .collect();
        y += kr.stitky(x, y, w, &stitky) + 16.0;
        for (i, d) in self.pc_diely().iter().enumerate() {
            let r = Obd::new(x, y, w, 48.0);
            let a = Akcia::Diel(i);
            let vyb = kr.pc.diely.contains(&d.id);
            kr.riadok(r, a.clone(), false);
            kr.zaskrt(r.x + 12.0, r.y + 14.0, vyb, a, false);
            let c = d.cislo.map(|c| format!("{c}.")).unwrap_or_default();
            kr.k.cisla(&c, r.x + 44.0, zakladna_v_strede(r.y, r.h, TEXT), TEXT, t.text_druhy);
            let bw = kr.sirka_tlacidla(Some(Ikona::Ulozit), Some("Stiahnuť"), TLACIDLO_MALE);
            kr.text_skrateny(
                &d.meno,
                r.x + 84.0,
                zakladna_v_strede(r.y, r.h, TEXT),
                r.w - 84.0 - bw - 24.0,
                TEXT,
                t.text,
            );
            if self.pc_diel_v_navrhu(&s.serial, d) {
                kr.k.text_vpravo(
                    "v návrhu / sťahuje sa",
                    r.vpravo() - 14.0,
                    zakladna_v_strede(r.y, r.h, POPIS),
                    POPIS,
                    t.akcent_v_texte,
                );
            } else {
                kr.tlacidlo(
                    r.vpravo() - bw - 10.0,
                    r.y + 10.0,
                    TLACIDLO_MALE,
                    Druh::Druhe,
                    Some(Ikona::Ulozit),
                    Some("Stiahnuť"),
                    Akcia::StiahnutDiel(i),
                    false,
                    None,
                );
            }
            y += 50.0;
        }
        y
    }

    /// Archív stanice: dni a relácie so Stiahnuť.
    fn kresli_archiv(&self, kr: &mut Kr, o: Obd, i: usize) {
        let t = kr.t;
        let (u, den) = self.pc_archiv_dna(i);
        let w = kr.tlacidlo(
            o.x + OKRAJ,
            o.y + 14.0,
            TLACIDLO,
            Druh::Druhe,
            Some(Ikona::Dozadu),
            Some("Späť"),
            Akcia::Spat,
            false,
            Some("Späť na zoznam (Esc)"),
        );
        let x = o.x + OKRAJ + w + 16.0;
        let koniec = kr.k.text(&u.stanica, x, o.y + 14.0 + 26.0, NADPIS_VELKY, t.text);
        kr.k.text(
            &format!("archív {} dní · Stiahnuť pridá reláciu do návrhu", u.archiv_dni),
            koniec + 12.0,
            o.y + 40.0,
            TEXT,
            t.text_druhy,
        );
        let oblast = Obd::new(o.x, o.y + 64.0, o.w, o.h - 64.0);
        let posun = kr.pc.posun(Rol::Detail);
        let pred = kr.orez_dnu(oblast);
        let x0 = oblast.x + OKRAJ;
        let sirka = oblast.w - 2.0 * OKRAJ - POSUVNIK;
        let mut y = oblast.y + 8.0 - posun;
        let stitky: Vec<(String, Akcia, bool)> = u
            .dni
            .iter()
            .enumerate()
            .map(|(j, d)| (crate::cas::meno_dna(d.den, u.dnes), Akcia::Den(j), j == den))
            .collect();
        y += kr.stitky(x0, y, sirka, &stitky) + 16.0;
        let relacie = u.dni.get(den).map(|d| d.relacie.as_slice()).unwrap_or_default();
        if u.nacitava {
            kr.k.text("Načítavam program …", x0, y + 30.0, PODTITUL, t.text_druhy);
            y += 60.0;
        } else if relacie.is_empty() {
            kr.k.text("V tento deň nie je v programe nič.", x0, y + 30.0, PODTITUL, t.text_druhy);
            y += 60.0;
        }
        for (j, r) in relacie.iter().enumerate() {
            let ro = Obd::new(x0, y, sirka, 48.0);
            if ro.dole() >= oblast.y && ro.y <= oblast.dole() {
                kr.riadok(ro, Akcia::Relacia(j), kr.pc.archiv_vyber == Some(j));
                let cas = match r.koniec {
                    Some(k) => format!(
                        "{}–{}",
                        crate::cas::hodiny(r.od, self.pasmo_min),
                        crate::cas::hodiny(k, self.pasmo_min)
                    ),
                    None => crate::cas::hodiny(r.od, self.pasmo_min),
                };
                kr.k.cisla(&cas, ro.x + 14.0, zakladna_v_strede(ro.y, ro.h, TEXT), TEXT, t.text_druhy);
                let (stav, farba) = match r.stav {
                    StavRelacieArchivu::Dostupna => ("", t.text),
                    StavRelacieArchivu::VRade => ("v návrhu / sťahuje sa", t.akcent_v_texte),
                    StavRelacieArchivu::Bezi => ("práve beží", t.uspech),
                    StavRelacieArchivu::Buduca => ("ešte nebolo", t.text_vypnuty),
                    StavRelacieArchivu::MimoArchivu => ("mimo archívu", t.text_vypnuty),
                };
                let vpravo = ro.vpravo() - 150.0;
                kr.text_skrateny(
                    &r.nazov,
                    ro.x + 124.0,
                    zakladna_v_strede(ro.y, ro.h, TEXT),
                    vpravo - ro.x - 132.0,
                    TEXT,
                    if r.stav == StavRelacieArchivu::Dostupna { t.text } else { farba },
                );
                if r.stav == StavRelacieArchivu::Dostupna {
                    let bw = kr.sirka_tlacidla(Some(Ikona::Ulozit), Some("Stiahnuť"), TLACIDLO_MALE);
                    kr.tlacidlo(
                        ro.vpravo() - bw - 10.0,
                        ro.y + 10.0,
                        TLACIDLO_MALE,
                        Druh::Druhe,
                        Some(Ikona::Ulozit),
                        Some("Stiahnuť"),
                        Akcia::StiahnutRelaciu(j),
                        false,
                        None,
                    );
                } else {
                    kr.k.text_vpravo(
                        stav,
                        ro.vpravo() - 14.0,
                        zakladna_v_strede(ro.y, ro.h, POPIS),
                        POPIS,
                        farba,
                    );
                }
            }
            y += 50.0;
        }
        kr.nastav_orez(pred);
        kr.posuvnik(Rol::Detail, oblast, y + posun - oblast.y + OKRAJ, false);
    }

    /// Na stiahnutie: položky návrhu so stopami a čakajúce relácie z TV programu.
    fn kresli_navrh(&self, kr: &mut Kr, o: Obd) {
        let t = kr.t;
        let pod = format!("· {} položiek – sťahovanie začne až tlačidlom Stiahnuť", self.navrh.len());
        kr.nadpis(o, "Na stiahnutie", &pod);
        kr.tlacidlo_vpravo(
            o.vpravo() - OKRAJ,
            o.y + 16.0,
            TLACIDLO,
            Druh::Hlavne,
            Some(Ikona::Ulozit),
            Some("Stiahnuť všetko"),
            Akcia::NavrhVsetko,
            self.navrh.is_empty(),
        );
        let oblast = Obd::new(o.x, o.y + HLAVICKA, o.w, o.h - HLAVICKA);
        let (cakajuce, _) = self.cakajuce();
        if self.navrh.is_empty() && cakajuce.is_empty() {
            return kr.sprava_v_strede(oblast, "Návrh je prázdny", "Vo Filmoch, Seriáloch alebo v Archíve stlač Stiahnuť – titul sa pridá sem. V TV programe začiarkni relácie – po odvysielaní sa pridajú samy.");
        }
        let posun = kr.pc.posun(Rol::Obsah);
        let pred = kr.orez_dnu(oblast);
        let x0 = oblast.x + OKRAJ;
        let sirka = oblast.w - 2.0 * OKRAJ - POSUVNIK;
        let mut y = oblast.y + 4.0 - posun;
        let vybrana = kr.pc.vybrana();
        kr.s.rozmiestnenie = Some(Rozmiestnenie { stlpcov: 1, vyska_riadka: 60.0, okno: oblast.h });
        for (i, p) in self.navrh.iter().enumerate() {
            let r = Obd::new(x0, y, sirka, 58.0);
            kr.riadok(r, Akcia::Polozka(i), vybrana == Some(i));
            let ik = match p.zaznam.zdroj {
                crate::rozpracovane::Zdroj::Film { .. } => Ikona::Film,
                crate::rozpracovane::Zdroj::Diel { .. } => Ikona::Serial,
                _ => Ikona::Historia,
            };
            kr.k.ikona(ik, r.x + 14.0, r.y + 19.0, IKONA, t.text_druhy);
            let mut bx = r.vpravo() - 10.0;
            bx = kr.tlacidlo_vpravo(
                bx,
                r.y + 15.0,
                TLACIDLO_MALE,
                Druh::Ikona,
                Some(Ikona::Odstranit),
                None,
                Akcia::NavrhOdobrat(i),
                false,
            ) - 6.0;
            bx = kr.tlacidlo_vpravo(
                bx,
                r.y + 15.0,
                TLACIDLO_MALE,
                Druh::Druhe,
                Some(Ikona::Ulozit),
                Some("Stiahnuť"),
                Akcia::NavrhStiahnut(i),
                false,
            ) - 6.0;
            let otvorene = kr.pc.stopy_otvorene.as_deref() == Some(p.zaznam.kluc().as_str());
            bx = kr.tlacidlo_vpravo(
                bx,
                r.y + 15.0,
                TLACIDLO_MALE,
                Druh::Druhe,
                Some(if otvorene { Ikona::Zbalit } else { Ikona::Rozbalit }),
                Some("Stopy"),
                Akcia::NavrhStopy(i),
                false,
            ) - 12.0;
            kr.text_skrateny(&p.nazov, r.x + 48.0, r.y + 25.0, bx - r.x - 48.0, TEXT_SILNY, t.text);
            let stopy = match &p.stopy {
                Some(v) => format!(" · stopy {} z {}", v.iter().filter(|x| x.oznacena).count(), v.len()),
                None => " · všetky stopy".into(),
            };
            let info = format!("do {}{stopy}", p.zaznam.priecinok.display());
            kr.text_skrateny(&info, r.x + 48.0, r.y + 45.0, bx - r.x - 48.0, POPIS, t.text_druhy);
            y += 60.0;
            if otvorene {
                y = self.kresli_stopy(kr, i, x0 + 48.0, y, sirka - 48.0);
            }
        }
        if !cakajuce.is_empty() {
            y += 16.0;
            kr.k.text(
                "Čaká na odvysielanie (začiarknuté v TV programe)",
                x0,
                y + NADPIS.velkost,
                NADPIS,
                t.text_druhy,
            );
            y += 28.0;
            for (j, c) in cakajuce.iter().enumerate() {
                let r = Obd::new(x0, y, sirka, 44.0);
                kr.k.obdlznik_a(r.x, r.y, r.w, r.h, R, t.plocha, 120.0);
                kr.k.ikona(Ikona::Historia, r.x + 14.0, r.y + 12.0, IKONA, t.text_vypnuty);
                let bx = kr.tlacidlo_vpravo(
                    r.vpravo() - 10.0,
                    r.y + 8.0,
                    TLACIDLO_MALE,
                    Druh::Ikona,
                    Some(Ikona::Odstranit),
                    None,
                    Akcia::CakajucaOdobrat(j),
                    false,
                );
                kr.text_skrateny(
                    &format!("{} · {}", c.nazov, c.kedy),
                    r.x + 48.0,
                    zakladna_v_strede(r.y, r.h, TEXT),
                    bx - r.x - 56.0,
                    TEXT,
                    t.text_druhy,
                );
                y += 48.0;
            }
        }
        kr.nastav_orez(pred);
        kr.posuvnik(Rol::Obsah, oblast, y + posun - oblast.y + OKRAJ, false);
    }

    fn kresli_stopy(&self, kr: &mut Kr, i: usize, x: f32, mut y: f32, w: f32) -> f32 {
        use orchidea_tv::tvprogram::StavSondy;
        let t = kr.t;
        let Some(u) = self.udaje_stop(i) else { return y };
        match &u.stav {
            StavSondy::Caka => {
                kr.k.text("Zisťujem stopy (krátka požiadavka na server) …", x, y + 20.0, TEXT, t.text_druhy);
                return y + 36.0;
            }
            StavSondy::Chyba(e) | StavSondy::Odlozena(e) => {
                let k = &*kr.k;
                for r in zalom(e, w, 3, |s| k.sirka(s, TEXT)) {
                    kr.k.text(&r, x, y + 20.0, TEXT, t.text_druhy);
                    y += 20.0;
                }
                return y + 16.0;
            }
            StavSondy::Hotovo => {}
        }
        for s in &u.stopy {
            let r = Obd::new(x, y, w, 36.0);
            let a = Akcia::Stopa(i, s.id);
            kr.zaskrt(r.x + 8.0, r.y + 8.0, s.oznacena, a, !s.zapisatelna);
            let f = if s.zapisatelna { t.text } else { t.text_vypnuty };
            let koniec = kr.k.text(&s.meno, r.x + 40.0, zakladna_v_strede(r.y, r.h, TEXT), TEXT, f);
            let pod = match &s.dovod {
                Some(d) if !s.zapisatelna => format!("{} · {d}", s.podrobnosti),
                _ => s.podrobnosti.clone(),
            };
            kr.text_skrateny(
                &pod,
                koniec + 12.0,
                zakladna_v_strede(r.y, r.h, POPIS),
                r.vpravo() - koniec - 20.0,
                POPIS,
                t.text_druhy,
            );
            y += 36.0;
        }
        y + 8.0
    }

    /// Sťahovanie: tabuľka úloh (názov, veľkosť, priebeh, rýchlosť, stav) a akcie vybranej úlohy.
    fn kresli_stahovanie(&self, kr: &mut Kr, o: Obd) {
        let t = kr.t;
        let ulohy = self.rad.snimka();
        kr.nadpis(o, "Sťahovanie", &format!("· {} úloh", ulohy.len()));
        let vybrana = kr.pc.uloha.and_then(|id| ulohy.iter().position(|u| u.id == id));
        let akcie = vybrana.map(|i| udaje::polozka_stahovania(&ulohy[i]).akcie).unwrap_or_default();
        let mut bx = o.vpravo() - OKRAJ;
        for a in [
            AkciaStahovania::OtvoritPriecinok,
            AkciaStahovania::Odobrat,
            AkciaStahovania::Zrusit,
            AkciaStahovania::Pokracovat,
            AkciaStahovania::Pozastavit,
        ] {
            let ik = match a {
                AkciaStahovania::Pozastavit => Ikona::Pauza,
                AkciaStahovania::Pokracovat => Ikona::Prehrat,
                AkciaStahovania::Zrusit => Ikona::Zavriet,
                AkciaStahovania::Odobrat => Ikona::Odstranit,
                _ => Ikona::Otvorit,
            };
            let text = match a {
                AkciaStahovania::Odobrat => "Odobrať",
                a => nazov_akcie(a),
            };
            bx = kr.tlacidlo_vpravo(
                bx,
                o.y + 16.0,
                TLACIDLO,
                Druh::Druhe,
                Some(ik),
                Some(text),
                Akcia::Uloha(a),
                !akcie.contains(&a),
            ) - 8.0;
        }
        let tab = Obd::new(o.x + OKRAJ, o.y + HLAVICKA, o.w - 2.0 * OKRAJ, o.h - HLAVICKA);
        if ulohy.is_empty() {
            return kr.sprava_v_strede(
                tab,
                "Zatiaľ sa nič nesťahuje",
                "Sťahovanie spustíš v časti Na stiahnutie (Stiahnuť všetko alebo Stiahnuť pri položke).",
            );
        }
        // stĺpce: názov | veľkosť | priebeh | rýchlosť | stav
        let w = tab.w - POSUVNIK;
        let (sw_vel, sw_pr, sw_ry, sw_st) = (110.0, (w * 0.22).clamp(140.0, 260.0), 100.0, 130.0);
        let x_st = tab.x + w - sw_st;
        let x_ry = x_st - sw_ry;
        let x_pr = x_ry - sw_pr - 12.0;
        let x_vel = x_pr - sw_vel;
        let zh = tab.y + 22.0;
        for (s, x) in [
            ("Názov", tab.x + 14.0),
            ("Veľkosť", x_vel),
            ("Priebeh", x_pr),
            ("Rýchlosť", x_ry),
            ("Stav", x_st),
        ] {
            kr.k.text(s, x, zh, POPIS, t.text_druhy);
        }
        kr.k.obdlznik(tab.x, tab.y + 32.0, tab.w, 1.0, 0.0, t.okraj);
        let oblast = Obd::new(tab.x, tab.y + 36.0, tab.w, tab.h - 36.0);
        let rh = 52.0;
        let obsah = ulohy.len() as f32 * rh + 8.0;
        kr.s.rozmiestnenie = Some(Rozmiestnenie { stlpcov: 1, vyska_riadka: rh, okno: oblast.h });
        let posun = obmedz(kr.pc.posun(Rol::Obsah), obsah, oblast.h);
        let pred = kr.orez_dnu(oblast);
        for (i, u) in ulohy.iter().enumerate() {
            let y = oblast.y + i as f32 * rh - posun;
            if y + rh < oblast.y || y > oblast.dole() {
                continue;
            }
            let r = Obd::new(oblast.x, y + 2.0, w, rh - 4.0);
            kr.riadok(r, Akcia::Polozka(i), vybrana == Some(i));
            let pol = udaje::polozka_stahovania(u);
            kr.text_skrateny(&u.nazov, r.x + 14.0, r.y + 21.0, x_vel - r.x - 28.0, TEXT_SILNY, t.text);
            kr.text_skrateny(&pol.riadok, r.x + 14.0, r.y + 39.0, x_vel - r.x - 28.0, POPIS, t.text_druhy);
            let z = zakladna_v_strede(r.y, r.h, TEXT);
            let vel =
                u.pokrok.celkom.or_else(|| u.hotovy.as_ref().map(|_| u.pokrok.bajtov)).filter(|b| *b > 0);
            let vel = match (vel, u.pokrok.bajtov) {
                (Some(c), _) => velkost(c),
                (None, b) if b > 0 => velkost(b),
                _ => "–".into(),
            };
            kr.k.cisla(&vel, x_vel, z, TEXT, t.text_druhy);
            let podiel = match u.stav {
                StavUlohy::Hotova => Some(1.0),
                _ => u.pokrok.podiel(),
            };
            let bw = sw_pr - 56.0;
            kr.k.obdlznik(x_pr, r.y + r.h / 2.0 - 4.0, bw, 8.0, 4.0, t.prvok_stlaceny);
            if let Some(pd) = podiel {
                let f = if u.stav == StavUlohy::Hotova { t.uspech } else { t.akcent };
                kr.k.obdlznik(x_pr, r.y + r.h / 2.0 - 4.0, (bw * pd).max(8.0), 8.0, 4.0, f);
                kr.k.cisla(
                    &format!("{} %", (pd * 100.0).floor() as u32),
                    x_pr + bw + 8.0,
                    z,
                    POPIS,
                    t.text_druhy,
                );
            }
            if u.stav == StavUlohy::Bezi && u.pokrok.rychlost_bps > 0 {
                kr.k.cisla(&crate::cas::rychlost(u.pokrok.rychlost_bps), x_ry, z, TEXT, t.text_druhy);
            }
            let (st, f) = match &u.stav {
                StavUlohy::Caka => ("Čaká", t.text_druhy),
                StavUlohy::Bezi => ("Sťahuje sa", t.akcent_v_texte),
                StavUlohy::Pozastavena => ("Pozastavené", t.text_druhy),
                StavUlohy::Hotova => ("Hotové", t.uspech),
                StavUlohy::Chyba(_) => ("Chyba", t.chyba),
            };
            kr.k.text(st, x_st, z, TEXT_SILNY, f);
        }
        kr.nastav_orez(pred);
        kr.posuvnik(Rol::Obsah, oblast, obsah, false);
    }

    /// Nastavenia: riadky volieb s tlačidlom (formulár otvorí obrazovka riadenia).
    fn kresli_nastavenia(&self, kr: &mut Kr, o: Obd) {
        use crate::riadenie::udaje::{VOLBY, Volba};
        let t = kr.t;
        kr.nadpis(o, "Nastavenia", "");
        let oblast = Obd::new(o.x, o.y + HLAVICKA, o.w, o.h - HLAVICKA);
        let riadky = udaje::riadky_nastaveni(&self.nastavenia, &self.stav_nastaveni());
        let rh = 64.0;
        let posun = kr.pc.posun(Rol::Obsah);
        let pred = kr.orez_dnu(oblast);
        let x0 = oblast.x + OKRAJ;
        let sirka = (oblast.w - 2.0 * OKRAJ - POSUVNIK).min(980.0);
        let mut y = oblast.y + 4.0 - posun;
        for (i, (r, v)) in riadky.iter().zip(VOLBY).enumerate() {
            if v == Volba::MenoUctu {
                continue;
            }
            let ro = Obd::new(x0, y, sirka, rh - 6.0);
            kr.panel(ro, R);
            let a = Akcia::Nastavenie(i);
            let (tl, vyp) = match v {
                Volba::Priecinok | Volba::NaStiahnutie => ("Zmeniť …", false),
                Volba::Ucet => ("Zmeniť účet …", false),
                Volba::Obnovit => ("Obnoviť", self.ucet.is_none()),
                Volba::Kapitoly | Volba::Nazvoslovie => ("Prepnúť", false),
                Volba::UctyStahovania => ("Spravovať …", false),
                Volba::TvProgram => ("Nastaviť …", false),
                Volba::InePrihlasenie => ("Čoskoro", true),
                _ => ("Zmeniť …", false),
            };
            let bx = kr.tlacidlo_vpravo(
                ro.vpravo() - 12.0,
                ro.y + (ro.h - TLACIDLO) / 2.0,
                TLACIDLO,
                Druh::Druhe,
                None,
                Some(tl),
                a,
                vyp,
            );
            kr.text_skrateny(&r.nazov, ro.x + 18.0, ro.y + 24.0, bx - ro.x - 30.0, TEXT_SILNY, t.text);
            // účet: nikdy adresa ani meno poskytovateľa
            let hodnota = if v == Volba::Ucet {
                if self.ucet.is_some() {
                    "prihlásený (Xtream Codes)".to_string()
                } else {
                    "neprihlásený".to_string()
                }
            } else {
                r.hodnota.clone()
            };
            kr.text_skrateny(&hodnota, ro.x + 18.0, ro.y + 44.0, bx - ro.x - 30.0, TEXT, t.text_druhy);
            y += rh;
        }
        kr.nastav_orez(pred);
        kr.posuvnik(Rol::Obsah, oblast, y + posun - oblast.y + OKRAJ, false);
    }

    /// TV program: mriežka (stanice × čas) alebo zoznam jednej stanice; dni a prepínač zobrazenia.
    fn kresli_tv_program(&self, kr: &mut Kr, o: Obd) {
        if kr.pc.tv_mriezka {
            return self.kresli_tv_mriezku(kr, o);
        }
        self.kresli_tv_zoznam(kr, o);
    }

    /// Dni a prepínač Mriežka / Stanica; vráti výšku riadka štítkov.
    fn tv_stitky(&self, kr: &mut Kr, x: f32, y: f32, w: f32) -> f32 {
        let mut st: Vec<(String, Akcia, bool)> = [(-1, "Včera"), (0, "Dnes"), (1, "Zajtra"), (2, "Pozajtra")]
            .into_iter()
            .map(|(d, n)| (n.to_string(), Akcia::TvDen(d), kr.pc.tv_den == d))
            .collect();
        st.push(("Mriežka".into(), Akcia::TvRezim(true), kr.pc.tv_mriezka));
        st.push(("Jedna stanica".into(), Akcia::TvRezim(false), !kr.pc.tv_mriezka));
        kr.stitky(x, y, w, &st)
    }

    /// Mriežka TV programu: riadky staníc, vodorovne čas dňa (Shift+koliesko), relácie so začiarknutím.
    fn kresli_tv_mriezku(&self, kr: &mut Kr, o: Obd) {
        let t = kr.t;
        kr.nadpis(o, "TV program", "· klik na reláciu = stiahnuť po odvysielaní (stanice s archívom)");
        let hs = self.tv_stitky(kr, o.x + OKRAJ, o.y + HLAVICKA, o.w - 2.0 * OKRAJ);
        let mr =
            Obd::new(o.x + OKRAJ, o.y + HLAVICKA + hs + 14.0, o.w - 2.0 * OKRAJ, o.h - HLAVICKA - hs - 14.0);
        let hlavicka_casu = 30.0;
        let casy = Obd::new(
            mr.x + STLPEC_TV,
            mr.y + hlavicka_casu,
            mr.w - STLPEC_TV - POSUVNIK,
            mr.h - hlavicka_casu - POSUVNIK,
        );
        let riadky = Obd::new(mr.x, casy.y, mr.w, casy.h);
        let n = self.stanice.len();
        let obsah_y = n as f32 * RIADOK_TV + 8.0;
        let obsah_x = 24.0 * 60.0 * BODY_NA_MINUTU;
        let py = obmedz(kr.pc.posun(Rol::TvStanice), obsah_y, riadky.h);
        let px = obmedz(kr.pc.posun(Rol::TvProgram), obsah_x, casy.w);
        let teraz = self.teraz();
        let dnes = crate::cas::den_miestne(teraz, self.pasmo_min);
        let zaciatok = crate::cas::zaciatok_dna(dnes + kr.pc.tv_den, self.pasmo_min);
        let x_casu = |cas: i64| casy.x + (cas - zaciatok) as f32 / 60.0 * BODY_NA_MINUTU - px;
        // hodiny v hlavičke
        let pred = kr.orez_dnu(Obd::new(casy.x, mr.y, casy.w, mr.h));
        for hod in 0..=24 {
            let x = x_casu(zaciatok + hod * 3600);
            if x < casy.x - 60.0 || x > casy.vpravo() {
                continue;
            }
            kr.k.obdlznik(x, mr.y + 20.0, 1.0, mr.h - 20.0 - POSUVNIK, 0.0, zmiesaj(t.okolie, t.okraj, 160));
            kr.k.cisla(&format!("{hod:02}:00"), x + 6.0, mr.y + 18.0, POPIS, t.text_druhy);
        }
        kr.nastav_orez(pred);
        let prvy = (py / RIADOK_TV).floor() as usize;
        let posledny = (((py + riadky.h) / RIADOK_TV).ceil() as usize + 1).min(n);
        let pred = kr.orez_dnu(riadky);
        for i in prvy..posledny {
            let s = &self.stanice[i];
            let y = riadky.y + i as f32 * RIADOK_TV - py;
            let kluc = format!("x{}", s.id);
            kr.s.tv_program.push((kluc.clone(), s.id));
            kr.k.obdlznik(mr.x, y + RIADOK_TV - 1.0, mr.w - POSUVNIK, 1.0, 0.0, t.okraj);
            // relácie
            let pred_b = kr.orez_dnu(Obd::new(casy.x, riadky.y, casy.w, riadky.h));
            match self.program_tv.get(&kluc) {
                Some(v) => {
                    for r in v.iter().filter(|r| r.do_ > zaciatok && r.od < zaciatok + 86_400) {
                        let (x0, x1) = (x_casu(r.od).max(casy.x - 2.0), x_casu(r.do_));
                        if x1 < casy.x || x0 > casy.vpravo() || x1 - x0 < 2.0 {
                            continue;
                        }
                        let b = Obd::new(x0 + 1.0, y + 4.0, x1 - x0 - 2.0, RIADOK_TV - 9.0);
                        let a = Akcia::TvBunka(i, r.od);
                        let ozn = self.oznacene.je_oznacena(&kluc, r.od);
                        let bezi = r.od <= teraz && teraz < r.do_;
                        let st = kr.stav(&a, false);
                        let vypln = match (ozn, st) {
                            (true, Stav::PodMysou | Stav::Stlaceny) => t.akcent_pod_mysou,
                            (true, _) => t.akcent,
                            (false, Stav::PodMysou | Stav::Stlaceny) => t.prvok_stlaceny,
                            (false, _) if bezi => t.prvok_pod_mysou,
                            _ => t.prvok,
                        };
                        kr.k.obdlznik(b.x, b.y, b.w, b.h, R_MALE, vypln);
                        let f = if ozn { t.akcent_text } else { t.text };
                        let f2 = if ozn { t.akcent_text } else { t.text_druhy };
                        let tx = b.x.max(casy.x) + 8.0;
                        let tw = b.vpravo() - tx - 6.0;
                        let cas = crate::cas::hodiny(r.od, self.pasmo_min);
                        kr.text_skrateny(&r.nazov, tx, b.y + 18.0, tw, TEXT_SILNY, f);
                        kr.text_skrateny(&cas, tx, b.y + 36.0, tw, POPIS, f2);
                        if st == Stav::Zamerany {
                            prvky::zameranie(kr.k, t, b.x, b.y, b.w, b.h, R_MALE);
                        }
                        let bub = if s.archiv_dni == 0 {
                            Some("Stanica nemá archív – nedá sa stiahnuť")
                        } else {
                            None
                        };
                        kr.ciel(b, a, KurzorPc::Ruka, bub, false);
                    }
                }
                None => {
                    kr.k.text("načítavam …", casy.x + 12.0, y + RIADOK_TV / 2.0 + 5.0, POPIS, t.text_vypnuty);
                }
            }
            kr.nastav_orez(pred_b);
            // meno stanice (navrchu)
            kr.k.obdlznik(mr.x, y, STLPEC_TV - 8.0, RIADOK_TV - 1.0, 0.0, t.plocha);
            let f = if s.archiv_dni > 0 { t.text } else { t.text_druhy };
            kr.text_skrateny(&s.meno, mr.x + 10.0, y + 22.0, STLPEC_TV - 24.0, TEXT_SILNY, f);
            if s.archiv_dni > 0 {
                kr.k.text(&format!("archív {} d", s.archiv_dni), mr.x + 10.0, y + 40.0, POPIS, t.text_druhy);
            }
        }
        kr.nastav_orez(pred);
        // čiara „teraz“
        let xt = x_casu(teraz);
        if xt >= casy.x && xt <= casy.vpravo() {
            kr.k.obdlznik(xt - 1.0, mr.y + 20.0, 2.0, mr.h - 20.0 - POSUVNIK, 1.0, t.chyba);
        }
        kr.posuvnik(Rol::TvStanice, Obd::new(riadky.x, riadky.y, riadky.w, riadky.h), obsah_y, false);
        kr.posuvnik(Rol::TvProgram, Obd::new(casy.x, casy.y, casy.w, casy.h + POSUVNIK), obsah_x, true);
    }

    /// TV program – jedna stanica: stanice vľavo, relácie dňa so začiarknutím.
    fn kresli_tv_zoznam(&self, kr: &mut Kr, o: Obd) {
        let t = kr.t;
        let (lavy, pravy) = so_stlpcom(o);
        // stanice
        kr.k.obdlznik_a(lavy.x, lavy.y, lavy.w, lavy.h, 0.0, t.plocha, 110.0);
        kr.k.text("Stanice", lavy.x + 20.0, lavy.y + 30.0, NADPIS, t.text_druhy);
        let ob = Obd::new(lavy.x, lavy.y + 44.0, lavy.w, lavy.h - 44.0);
        let rh = 36.0;
        let obsah = self.stanice.len() as f32 * rh + 12.0;
        let posun = obmedz(kr.pc.posun(Rol::TvStanice), obsah, ob.h);
        let pred = kr.orez_dnu(ob);
        for (i, s) in self.stanice.iter().enumerate() {
            let y = ob.y + i as f32 * rh - posun;
            if y + rh < ob.y || y > ob.dole() {
                continue;
            }
            let r = Obd::new(lavy.x + 10.0, y + 2.0, lavy.w - 20.0 - POSUVNIK, rh - 4.0);
            let vyb = kr.pc.tv_stanica == i;
            kr.riadok(r, Akcia::TvStanica(i), vyb);
            kr.text_skrateny(
                &s.meno,
                r.x + 12.0,
                zakladna_v_strede(r.y, r.h, TEXT),
                r.w - 20.0,
                TEXT,
                if vyb { t.akcent_v_texte } else { t.text },
            );
        }
        kr.nastav_orez(pred);
        kr.posuvnik(Rol::TvStanice, ob, obsah, false);
        // program
        let meno = self.stanice.get(kr.pc.tv_stanica).map(|s| s.meno.clone()).unwrap_or_default();
        kr.nadpis(pravy, &meno, "· začiarknuté relácie sa po odvysielaní pridajú do Na stiahnutie");
        let x0 = pravy.x + OKRAJ;
        let hs = self.tv_stitky(kr, x0, pravy.y + HLAVICKA, pravy.w - 2.0 * OKRAJ);
        let oblast =
            Obd::new(pravy.x, pravy.y + HLAVICKA + hs + 12.0, pravy.w, pravy.h - HLAVICKA - hs - 12.0);
        let Some(s) = self.stanice.get(kr.pc.tv_stanica) else { return };
        let kluc = format!("x{}", s.id);
        if !self.program_tv.contains_key(&kluc) {
            return kr.sprava_v_strede(oblast, "Načítavam program …", "");
        }
        let relacie = self.pc_relacie_tv();
        if relacie.is_empty() {
            return kr.sprava_v_strede(oblast, "Na tento deň program nie je", "");
        }
        let rh = 48.0;
        let obsah = relacie.len() as f32 * rh + 8.0;
        let posun = obmedz(kr.pc.posun(Rol::TvProgram), obsah, oblast.h);
        let teraz = self.teraz();
        let pred = kr.orez_dnu(oblast);
        let sirka = oblast.w - 2.0 * OKRAJ - POSUVNIK;
        for (j, r) in relacie.iter().enumerate() {
            let y = oblast.y + j as f32 * rh - posun;
            if y + rh < oblast.y || y > oblast.dole() {
                continue;
            }
            let ro = Obd::new(x0, y + 2.0, sirka, rh - 4.0);
            let a = Akcia::TvRelacia(j);
            kr.riadok(ro, a.clone(), false);
            let ozn = self.oznacene.je_oznacena(&kluc, r.od);
            let mozno = s.archiv_dni > 0;
            kr.zaskrt(ro.x + 12.0, ro.y + (ro.h - 20.0) / 2.0, ozn, a, !mozno);
            let cas = format!(
                "{}–{}",
                crate::cas::hodiny(r.od, self.pasmo_min),
                crate::cas::hodiny(r.do_, self.pasmo_min)
            );
            kr.k.cisla(&cas, ro.x + 44.0, zakladna_v_strede(ro.y, ro.h, TEXT), TEXT, t.text_druhy);
            let bezi = r.od <= teraz && teraz < r.do_;
            let mut nazov = r.nazov.clone();
            if let Some(p) = &r.podnazov {
                nazov.push_str(&format!(" – {p}"));
            }
            kr.text_skrateny(
                &nazov,
                ro.x + 160.0,
                zakladna_v_strede(ro.y, ro.h, TEXT),
                ro.w - 260.0,
                if bezi { TEXT_SILNY } else { TEXT },
                t.text,
            );
            if bezi {
                kr.k.text_vpravo(
                    "práve beží",
                    ro.vpravo() - 14.0,
                    zakladna_v_strede(ro.y, ro.h, POPIS),
                    POPIS,
                    t.uspech,
                );
            }
        }
        kr.nastav_orez(pred);
        kr.posuvnik(Rol::TvProgram, oblast, obsah, false);
    }

    /// Hlásenie dole nad stavovým riadkom (zavrie ho × alebo ďalší klik).
    fn kresli_hlasenie(&self, kr: &mut Kr, o: Obd) {
        let Some(text) = &self.hlasenie else { return };
        let t = kr.t;
        let w = (o.w - 2.0 * OKRAJ).min(760.0);
        let k = &*kr.k;
        let riadky = zalom(text, w - 80.0, 3, |s| k.sirka(s, TEXT));
        let h = riadky.len() as f32 * 20.0 + 28.0;
        let r = Obd::new(o.x + (o.w - w) / 2.0, o.dole() - h - 16.0, w, h);
        kr.k.tien(r.x, r.y, r.w, r.h, R_VELKE, 14.0, t.tien);
        kr.k.obdlznik(r.x, r.y, r.w, r.h, R_VELKE, t.plocha_vyssia);
        kr.k.ram_dnu(r.x, r.y, r.w, r.h, R_VELKE, 1.0, t.okraj_silny);
        kr.k.obdlznik(r.x, r.y + 10.0, 3.0, r.h - 20.0, 1.5, t.akcent);
        let mut z = r.y + 14.0 + TEXT.velkost;
        for ri in &riadky {
            kr.k.text(ri, r.x + 20.0, z, TEXT, t.text);
            z += 20.0;
        }
        kr.ciel(r, Akcia::ZavrietHlasenie, KurzorPc::Sipka, None, false);
        kr.tlacidlo(
            r.vpravo() - 40.0,
            r.y + (r.h - TLACIDLO_MALE) / 2.0,
            TLACIDLO_MALE,
            Druh::Ikona,
            Some(Ikona::Zavriet),
            None,
            Akcia::ZavrietHlasenie,
            false,
            Some("Zavrieť"),
        );
    }

    /// Formulár (prihlásenie, voľba, účet na sťahovanie, zoznam volieb, potvrdenie) – v strede okna.
    fn kresli_formular(&self, kr: &mut Kr, w: f32, h: f32, clona: bool) {
        let Some(druh) = self.pc_formular() else { return };
        let t = kr.t;
        if clona {
            kr.k.obdlznik_a(0.0, 0.0, w, h, 0.0, 0x000000, 140.0);
        }
        kr.ciel(Obd::new(0.0, 0.0, w, h), Akcia::Clona, KurzorPc::Sipka, None, false);
        let fw = (w - 48.0).min(560.0);
        let x = (w - fw) / 2.0;
        let k = &*kr.k;
        let (nadpis, navod): (String, String) = match (&self.obrazovka, druh) {
            (_, DruhFormulara::Prihlasenie(_)) => (
                "Prihlásenie do IPTV".into(),
                "Xtream Codes: adresa servera, meno a heslo od poskytovateľa. Heslo sa uloží zašifrované len pre teba (Windows).".into(),
            ),
            (_, DruhFormulara::UcetStahovania) => (
                "Účet na sťahovanie".into(),
                "Xtream Codes (server, meno, heslo) – overí sa a uloží zašifrovane. Sťahovanie ním neruší pozeranie.".into(),
            ),
            (Obrazovka::Zadanie(z, _), _) => (
                orchidea_tv::texty::text(orchidea_tv::texty::Jazyk::Sk, z.pole().nadpis).to_string(),
                z.pole().navod.map(|n| orchidea_tv::texty::text(orchidea_tv::texty::Jazyk::Sk, n).to_string()).unwrap_or_default(),
            ),
            (Obrazovka::VolbyTv(_), _) => ("Nastavenia TV programu".into(), "Klikni na voľbu – zmení sa hneď.".into()),
            (Obrazovka::Ucty(_, None), _) => ("Účty na sťahovanie".into(), "Klikni na riadok: pridať účet, súbežné sťahovania alebo možnosti účtu.".into()),
            (Obrazovka::Ucty(_, Some(i)), _) => (
                self.ucty.ucty.get(*i).map(|u| u.meno.clone()).unwrap_or_default(),
                "Možnosti účtu na sťahovanie.".into(),
            ),
            (Obrazovka::Odstranit(_, i), _) => (
                format!("Odstrániť {}?", self.ucty.ucty.get(*i).map(|u| u.meno.as_str()).unwrap_or("účet")),
                "Účet sa zmaže z tohto počítača. Sťahovanie ním rozpracované sa ponúkne začať znova iným účtom.".into(),
            ),
            _ => (String::new(), String::new()),
        };
        let navod_r = zalom(&navod, fw - 56.0, 4, |s| k.sirka(s, TEXT));
        let riadky_zoznamu: Vec<(String, String)> = match &self.obrazovka {
            Obrazovka::VolbyTv(o) | Obrazovka::Ucty(o, _) => o.riadky().to_vec(),
            _ => Vec::new(),
        };
        let polia = kr.pc.formular.polia.clone();
        let menovky: &[&str] = match druh {
            DruhFormulara::Prihlasenie(_) | DruhFormulara::UcetStahovania => {
                &["Server (napr. http://adresa:port)", "Meno", "Heslo"]
            }
            _ => &[""],
        };
        let vyska_zoznamu = (riadky_zoznamu.len() as f32 * 58.0).min(h * 0.55);
        let (chyba, farba_chyby) = match &self.obrazovka {
            Obrazovka::Zadanie(z, _) if z.ukazuje_chybu() => {
                (Some("Hodnota sa nedá uložiť – skontroluj ju.".to_string()), t.chyba)
            }
            _ => (self.hlasenie.clone(), t.akcent_v_texte),
        };
        let chyba_r = chyba.map(|c| zalom(&c, fw - 56.0, 3, |s| k.sirka(s, TEXT))).unwrap_or_default();
        let fh = 28.0
            + 30.0
            + navod_r.len() as f32 * 20.0
            + 16.0
            + polia.len() as f32 * (if menovky[0].is_empty() { 52.0 } else { 74.0 })
            + vyska_zoznamu
            + chyba_r.len() as f32 * 20.0
            + 16.0
            + TLACIDLO
            + 28.0;
        let fh = fh.min(h - 24.0);
        let y = ((h - fh) / 2.0).max(12.0);
        kr.k.tien(x, y, fw, fh, R_VELKE, 24.0, t.tien);
        kr.k.obdlznik(x, y, fw, fh, R_VELKE, t.plocha_vyssia);
        kr.k.ram_dnu(x, y, fw, fh, R_VELKE, 1.0, t.okraj);
        if !clona {
            kr.k.text("ORCHIDEA", x, y - 20.0, NADPIS_VELKY, t.akcent_v_texte);
        }
        let x0 = x + 28.0;
        let wi = fw - 56.0;
        let mut cy = y + 28.0;
        kr.k.text(&nadpis, x0, cy + NADPIS_VELKY.velkost, NADPIS_VELKY, t.text);
        cy += 34.0;
        for r in &navod_r {
            kr.k.text(r, x0, cy + TEXT.velkost, TEXT, t.text_druhy);
            cy += 20.0;
        }
        cy += 12.0;
        for (i, pole) in polia.iter().enumerate() {
            if let Some(m) = menovky.get(i).filter(|m| !m.is_empty()) {
                kr.k.text(m, x0, cy + POPIS.velkost, POPIS, t.text_druhy);
                cy += 22.0;
            }
            let napoveda = if pole.skryte { "heslo" } else { "" };
            kr.pole(Obd::new(x0, cy, wi, 40.0), pole, Fokus::Formular(i), Akcia::Pole(i), napoveda, None);
            cy += 52.0;
        }
        if !riadky_zoznamu.is_empty() {
            let ob = Obd::new(x0 - 8.0, cy, wi + 16.0, vyska_zoznamu);
            let obsah = riadky_zoznamu.len() as f32 * 58.0;
            let posun = obmedz(kr.pc.posun(Rol::Formular), obsah, ob.h);
            let pred = kr.orez_dnu(ob);
            for (i, (a, b)) in riadky_zoznamu.iter().enumerate() {
                let r = Obd::new(x0 - 8.0, cy + i as f32 * 58.0 - posun, wi + 16.0 - POSUVNIK, 54.0);
                kr.riadok(r, Akcia::Riadok(i), false);
                kr.text_skrateny(a, r.x + 14.0, r.y + 22.0, r.w - 28.0, TEXT_SILNY, t.text);
                kr.text_skrateny(b, r.x + 14.0, r.y + 41.0, r.w - 28.0, POPIS, t.text_druhy);
            }
            kr.nastav_orez(pred);
            kr.posuvnik(Rol::Formular, ob, obsah, false);
            cy += vyska_zoznamu;
        }
        for r in &chyba_r {
            kr.k.text(r, x0, cy + TEXT.velkost, TEXT, farba_chyby);
            cy += 20.0;
        }
        // tlačidlá vpravo dole
        let by = y + fh - 28.0 - TLACIDLO;
        let mut bx = x + fw - 28.0;
        let (hlavne, druhe): (Option<String>, Option<&str>) = match druh {
            DruhFormulara::Prihlasenie(zmena) => (
                Some(if self.overovany { "Overujem …".into() } else { "Prihlásiť".into() }),
                zmena.then_some("Zrušiť"),
            ),
            DruhFormulara::UcetStahovania => (
                Some(if self.overovany_stahovania.is_some() {
                    "Overujem …".into()
                } else {
                    "Overiť a uložiť".into()
                }),
                Some("Zrušiť"),
            ),
            DruhFormulara::Hodnota => (Some("Uložiť".into()), Some("Zrušiť")),
            DruhFormulara::Zoznam => (None, Some("Zavrieť")),
            DruhFormulara::Potvrdenie => (Some("Odstrániť".into()), Some("Ponechať")),
        };
        if let Some(d) = druhe {
            bx = kr.tlacidlo_vpravo(bx, by, TLACIDLO, Druh::Druhe, None, Some(d), Akcia::Tlacidlo(1), false)
                - 12.0;
        }
        if let Some(hl) = hlavne {
            let overuje = self.overovany || self.overovany_stahovania.is_some();
            kr.tlacidlo_vpravo(
                bx,
                by,
                TLACIDLO,
                Druh::Hlavne,
                None,
                Some(&hl),
                Akcia::Tlacidlo(0),
                overuje && druh != DruhFormulara::Hodnota,
            );
        }
        let _ = POLE;
    }

    fn kresli_ponuku(&self, kr: &mut Kr, w: f32, h: f32) {
        let Some(p) = kr.pc.ponuka.clone() else { return };
        let t = kr.t;
        let pw = p.polozky.iter().map(|(s, _)| kr.k.sirka(s, TEXT)).fold(140.0, f32::max) + 40.0;
        let ph = p.polozky.len() as f32 * 34.0 + 12.0;
        let x = p.x.min(w - pw - 4.0).max(4.0);
        let y = if p.y + ph > h - 4.0 { (p.y - ph).max(4.0) } else { p.y };
        kr.k.tien(x, y, pw, ph, R, 12.0, t.tien);
        kr.k.obdlznik(x, y, pw, ph, R, t.plocha_vyssia);
        kr.k.ram_dnu(x, y, pw, ph, R, 1.0, t.okraj_silny);
        for (j, (s, _)) in p.polozky.iter().enumerate() {
            let r = Obd::new(x + 6.0, y + 6.0 + j as f32 * 34.0, pw - 12.0, 34.0);
            let a = Akcia::Ponuka(j);
            let st = kr.stav(&a, false);
            if matches!(st, Stav::PodMysou | Stav::Stlaceny) {
                kr.k.obdlznik(
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    R_MALE,
                    if st == Stav::Stlaceny { t.prvok_stlaceny } else { t.prvok_pod_mysou },
                );
            }
            kr.k.text(s, r.x + 14.0, zakladna_v_strede(r.y, r.h, TEXT), TEXT, t.text);
            kr.ciel(r, a, KurzorPc::Ruka, None, false);
        }
    }

    fn kresli_bublinu(&self, kr: &mut Kr, w: f32) {
        if !kr.pc.bublina {
            return;
        }
        let Some(a) = kr.pc.pod_mysou.clone() else { return };
        let Some(c) = kr.s.ciele.iter().rev().find(|c| c.akcia == a).cloned() else { return };
        let Some(text) = c.bublina else { return };
        let bw = kr.k.sirka(&text, TEXT) + 20.0;
        let cx = (c.obd.x + c.obd.w / 2.0).clamp(bw / 2.0 + 4.0, w - bw / 2.0 - 4.0);
        let y = if c.obd.y > 40.0 { c.obd.y - 6.0 } else { c.obd.dole() + 34.0 };
        prvky::bublina(kr.k, kr.t, cx, y, &text, None);
    }
}
