//! **TV program v stĺpcoch** (zadanie vlastníka 28. 12.: „mám radšej stĺpcový tvar, nie riadkový“; vzor Večernica):
//! stanice vedľa seba, relácie pod sebou, deň rozdelený na pásy (dopoludnia, popoludní, večer, v noci a „práve
//! beží“), ktoré začínajú na všetkých staniciach v rovnakej výške – dá sa porovnať, čo ide v tom istom čase.
//!
//! - televízny deň je od piatej do piatej; dozadu až [`DNI_DOZADU`] dní (história na disku), dopredu [`DNI_DOPREDU`],
//! - klik na odvysielanú reláciu z archívu stanice = stiahnuť, na budúcu = označiť, že sa má stiahnuť,
//! - program sa pýta len pre stanice, ktoré sú práve vidieť (`Snimka::tv_program`),
//! - posun ostáva pri rovnakom páse, aj keď sa zmení výška pásov nad ním (prišiel program ďalšej stanice, posun na
//!   iné stanice): poloha sa prepočíta z rozloženia predošlej snímky.

use super::*;
use crate::riadenie::pc::PasProgramu;
use orchidea_tvprogram::model::{Druh as DruhRelacie, Relacia};
use std::collections::{HashMap, HashSet};

/// Koľko dní dozadu a dopredu sa dá vybrať.
pub(in crate::riadenie) const DNI_DOZADU: i64 = 30;
const DNI_DOPREDU: i64 = 7;
/// Televízny deň začína o piatej.
const RANO_S: i64 = 5 * 3600;
/// Pás „práve beží“ (pásy 0 – 3 sú odvysielané časti dňa, 5 – 8 tie, čo ešte len prídu).
pub(in crate::riadenie) const PAS_TERAZ: u8 = 4;
/// Pás „večer“ – otvorí sa pri inom dni než dnes.
pub(in crate::riadenie) const PAS_VECER: u8 = 2;
const PASY: [&str; 5] = ["Dopoludnia", "Popoludní", "Večer", "V noci", "Práve beží"];

/// Najmenšia šírka stĺpca stanice, hlavička stanice, hlavička pásu, medzera medzi reláciami.
const STLPEC: f32 = 232.0;
const HLAVA_STANICE: f32 = 52.0;
const HLAVA_PASU: f32 = 30.0;
const MEDZI: f32 = 4.0;
/// Stĺpec času v relácii a výška riadka názvu.
const CAS: f32 = 50.0;
const RIADOK_NAZVU: f32 = 18.0;

/// Meno časti dňa podľa čísla pásu.
fn meno_pasu(pas: u8) -> &'static str {
    PASY[usize::from(if pas > PAS_TERAZ { pas - 5 } else { pas })]
}

/// Televízny deň (číslo miestneho dňa, ktorý sa začal o piatej ráno).
pub(in crate::riadenie) fn televizny_den(t: i64, pasmo_min: i32) -> i64 {
    crate::cas::den_miestne(t - RANO_S, pasmo_min)
}

/// Pás relácie v televíznom dni, ktorý sa začína o polnoci `polnoc` (sekundy UTC miestnej polnoci).
fn pas_relacie(r: &Relacia, polnoc: i64, teraz: i64) -> u8 {
    if r.od <= teraz && teraz < r.do_ {
        return PAS_TERAZ;
    }
    let cast = match (r.od - polnoc) / 3600 {
        ..12 => 0,
        12..17 => 1,
        17..22 => 2,
        _ => 3,
    };
    if r.do_ <= teraz { cast } else { cast + 5 }
}

/// Štítok dňa: `Dnes`, `Včera`, `Zajtra`, inak `so 26. 12.`
fn stitok_dna(den: i64, dnes: i64) -> String {
    const DNI: [&str; 7] = ["po", "ut", "st", "št", "pi", "so", "ne"];
    match den - dnes {
        0 => "Dnes".into(),
        -1 => "Včera".into(),
        1 => "Zajtra".into(),
        _ => {
            let (_, m, d) = orchidea_pomocky::datum::datum_z_dni(den);
            let t = orchidea_pomocky::datum::den_v_tyzdni(den) as usize;
            format!("{} {d}. {m}.", DNI[t - 1])
        }
    }
}

/// Čo sa s reláciou dá urobiť alebo čo sa s ňou deje.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::riadenie) enum StavBunky {
    /// odvysielaná a v archíve stanice – klik ju stiahne
    Stiahnut,
    /// v návrhu, v rade, sťahuje sa, stiahnutá … (text, podiel stiahnutého)
    Uloha(String, Option<f32>),
    /// označená, stiahne sa po odvysielaní
    Oznacena,
    /// ešte len príde alebo práve beží
    Neodvysielana,
    /// stiahnuť sa nedá (dôvod)
    Nedostupna(String),
}

/// Relácia rozložená do stĺpca.
struct Bunka<'a> {
    r: &'a Relacia,
    stav: StavBunky,
    riadky: Vec<String>,
    pod: String,
    h: f32,
}

/// Slovo druhu relácie; druh „zábava“ bez žánru znamená, že ho stanica neuviedla.
pub(in crate::riadenie) fn slovo_druhu(r: &Relacia) -> Option<&'static str> {
    Some(match r.druh {
        DruhRelacie::Film => "film",
        DruhRelacie::Serial => "seriál",
        DruhRelacie::Sport => "šport",
        DruhRelacie::Dokument => "dokument",
        DruhRelacie::Deti => "pre deti",
        DruhRelacie::Spravy => "spravodajstvo",
        DruhRelacie::Kultura => "kultúra",
        DruhRelacie::Zabava if !r.zanre.is_empty() => "zábava",
        DruhRelacie::Zabava => return None,
    })
}

impl Riadenie {
    /// Stav sťahovaní podľa kľúča položky – jeden prechod radu na snímku.
    pub(in crate::riadenie) fn stavy_stahovania(&self) -> HashMap<String, (String, Option<f32>)> {
        let mut v: HashMap<String, (String, Option<f32>)> = self
            .navrh
            .iter()
            .map(|p| (p.zaznam.kluc(), ("v časti Na stiahnutie".to_string(), None)))
            .collect();
        for u in self.rad.snimka() {
            let t = match &u.stav {
                StavUlohy::Caka => "čaká na stiahnutie".into(),
                StavUlohy::Bezi => match u.pokrok.podiel() {
                    Some(p) if p > 0.0 => format!("sťahuje sa {} %", (p * 100.0).floor() as u32),
                    _ => "sťahuje sa".into(),
                },
                StavUlohy::Pozastavena => "sťahovanie pozastavené".into(),
                StavUlohy::Hotova => "stiahnuté".into(),
                StavUlohy::Chyba(_) => "sťahovanie zlyhalo".into(),
            };
            let podiel = matches!(u.stav, StavUlohy::Bezi).then(|| u.pokrok.podiel()).flatten();
            v.insert(u.kluc().to_string(), (t, podiel));
        }
        v
    }

    pub(in crate::riadenie) fn stav_bunky(
        &self,
        st: usize,
        r: &Relacia,
        teraz: i64,
        ulohy: &HashMap<String, (String, Option<f32>)>,
        oznacene: &HashSet<(&str, i64)>,
    ) -> StavBunky {
        let s = &self.stanice[st];
        if let Some((t, p)) = ulohy.get(&format!("archiv:{}:{}", s.id, r.od)) {
            return StavBunky::Uloha(t.clone(), *p);
        }
        if oznacene.contains(&(r.stanica.as_str(), r.od)) {
            return StavBunky::Oznacena;
        }
        if r.do_ > teraz {
            return StavBunky::Neodvysielana;
        }
        match self.pc_dovod_nedostupnosti(st, r, teraz) {
            Some(d) => StavBunky::Nedostupna(d),
            None => StavBunky::Stiahnut,
        }
    }

    /// Dni a časti dňa (dva riadky štítkov); vráti výšku.
    fn tv_stitky(&self, kr: &mut Kr, x: f32, y: f32, w: f32, dnes: i64) -> f32 {
        let vybrany = kr.pc.tv_den;
        let stitok = |d: i64| (stitok_dna(dnes + d, dnes), Akcia::TvDen(d), d == vybrany);
        let sirka = |kr: &Kr, t: &str| kr.k.sirka(t, TEXT) + 32.0;
        // okolo vybraného dňa toľko dní, koľko sa zmestí; Dnes je vždy na začiatku, keď vypadne z výberu
        let mut volne = w - sirka(kr, &stitok(vybrany).0) - sirka(kr, "Dnes");
        let (mut a, mut b) = (vybrany, vybrany);
        loop {
            let pred = (a, b);
            for d in [b + 1, a - 1] {
                let s = sirka(kr, &stitok(d).0);
                if (-DNI_DOZADU..=DNI_DOPREDU).contains(&d) && s <= volne {
                    volne -= s;
                    if d > b { b = d } else { a = d }
                }
            }
            if pred == (a, b) {
                break;
            }
        }
        let mut dni: Vec<(String, Akcia, bool)> = (a..=b).map(stitok).collect();
        if b < 0 {
            dni.push(stitok(0));
        } else if a > 0 {
            dni.insert(0, stitok(0));
        }
        let h = kr.stitky(x, y, w, &dni);
        let mut casti: Vec<(String, Akcia, bool)> = Vec::new();
        if vybrany == 0 {
            casti.push((PASY[4].into(), Akcia::TvPas(PAS_TERAZ), false));
        }
        casti.extend((0..4u8).map(|p| (PASY[usize::from(p)].into(), Akcia::TvPas(p), false)));
        h + 8.0 + kr.stitky(x, y + h + 8.0, w, &casti)
    }

    /// TV program: stĺpec kategórií staníc a stĺpce staníc.
    pub(super) fn kresli_tv_program(&self, kr: &mut Kr, o: Obd) {
        let (kat, o) = so_stlpcom(o);
        self.kresli_kategorie(kr, kat);
        let stanice = self.pc_stanice();
        let teraz = self.teraz();
        let dnes = televizny_den(teraz, self.pasmo_min);
        kr.nadpis(
            o,
            "TV program",
            "· klik na odvysielanú reláciu ju stiahne, na budúcu ju označí na stiahnutie",
        );
        let hs = self.tv_stitky(kr, o.x + OKRAJ, o.y + HLAVICKA, o.w - 2.0 * OKRAJ, dnes);
        let y0 = o.y + HLAVICKA + hs + 12.0;
        let mr = Obd::new(o.x + OKRAJ, y0, o.w - 2.0 * OKRAJ, (o.dole() - y0).max(0.0));
        if stanice.is_empty() {
            let pod = if kr.pc.kategoria() == KAT_OBLUBENE && kr.pc.hladat.je_prazdne() {
                "Zatiaľ žiadne obľúbené – v Živej TV pravým tlačidlom na stanicu → Pridať do obľúbených."
            } else {
                "Nič sa nenašlo."
            };
            return kr.sprava_v_strede(mr, "Žiadne stanice", pod);
        }
        let den = dnes + kr.pc.tv_den;
        let platno = Obd::new(mr.x, mr.y + HLAVA_STANICE, mr.w - POSUVNIK, mr.h - HLAVA_STANICE - POSUVNIK);
        let naraz = (platno.w / STLPEC).floor().max(1.0).min(stanice.len() as f32);
        let w = platno.w / naraz;
        let obsah_x = w * stanice.len() as f32;
        let px = obmedz(kr.pc.posun(Rol::TvStanice), obsah_x, platno.w);
        let prvy = (px / w).floor() as usize;
        let posledny = (((px + platno.w - 0.5) / w).ceil() as usize).min(stanice.len());
        let viditelne: Vec<(f32, usize)> =
            (prvy..posledny).map(|i| (platno.x + i as f32 * w - px, stanice[i])).collect();
        for &(_, st) in &viditelne {
            let id = self.stanice[st].id;
            kr.s.tv_program.push((format!("x{id}"), id));
        }
        let pasy = self.tv_rozloz(kr, &viditelne, den, w, teraz);
        self.kresli_tv_stlpce(kr, &viditelne, &pasy, platno, w, teraz);
        self.kresli_tv_hlavy(kr, &viditelne, Obd::new(mr.x, mr.y, platno.w, HLAVA_STANICE), w);
        kr.posuvnik(
            Rol::TvStanice,
            Obd::new(platno.x, platno.y, platno.w, platno.h + POSUVNIK),
            obsah_x,
            true,
        );
    }

    /// Relácie viditeľných staníc rozložené do pásov: (pás, výška, bunky staníc).
    #[allow(clippy::type_complexity)]
    fn tv_rozloz<'a>(
        &'a self,
        kr: &Kr,
        viditelne: &[(f32, usize)],
        den: i64,
        w: f32,
        teraz: i64,
    ) -> Vec<(u8, f32, Vec<Vec<Bunka<'a>>>)> {
        let polnoc = crate::cas::zaciatok_dna(den, self.pasmo_min);
        let ulohy = self.stavy_stahovania();
        let oznacene: HashSet<(&str, i64)> =
            self.oznacene.relacie().iter().map(|r| (r.stanica.as_str(), r.od)).collect();
        let mut pasy: Vec<(u8, f32, Vec<Vec<Bunka>>)> =
            (0..9u8).map(|p| (p, 0.0, viditelne.iter().map(|_| Vec::new()).collect())).collect();
        for (i, &(_, st)) in viditelne.iter().enumerate() {
            let Some(v) = self.program_tv.get(&format!("x{}", self.stanice[st].id)) else { continue };
            for r in v.iter().filter(|r| televizny_den(r.od, self.pasmo_min) == den) {
                let k = &*kr.k;
                let riadky = zalom(&r.nazov, w - CAS - 32.0, 3, |x| k.sirka(x, TEXT_SILNY));
                let stav = self.stav_bunky(st, r, teraz, &ulohy, &oznacene);
                let pod = match &stav {
                    StavBunky::Uloha(t, _) => t.clone(),
                    StavBunky::Oznacena => "stiahne sa po odvysielaní".into(),
                    _ => {
                        let d = crate::cas::dlzka((r.do_ - r.od).max(0) as u64);
                        slovo_druhu(r).map_or(d.clone(), |s| format!("{s} · {d}"))
                    }
                };
                let h = 12.0 + riadky.len().max(1) as f32 * RIADOK_NAZVU + 20.0;
                pasy[usize::from(pas_relacie(r, polnoc, teraz))].2[i].push(Bunka { r, stav, riadky, pod, h });
            }
        }
        for (_, h, stanice) in &mut pasy {
            let najviac =
                stanice.iter().map(|b| b.iter().map(|b| b.h + MEDZI).sum::<f32>()).fold(0.0, f32::max);
            *h = if najviac > 0.0 { HLAVA_PASU + najviac + 8.0 } else { 0.0 };
        }
        pasy.retain(|p| p.1 > 0.0);
        pasy
    }

    /// Posun v novom rozložení: skok na pás (po otvorení, výbere dňa alebo časti dňa), inak rovnaké miesto v tom istom
    /// páse ako v predošlej snímke.
    fn tv_posun(kr: &Kr, pasy: &[PasProgramu]) -> f32 {
        if let Some(ciel) = kr.pc.tv_skok {
            let presne = pasy.iter().find(|p| p.pas == ciel || (ciel < PAS_TERAZ && p.pas == ciel + 5));
            // „práve beží“ nič nie je (medzera v programe) → najbližšie, čo ešte len príde
            let p = presne.or_else(|| pasy.iter().find(|p| p.pas > PAS_TERAZ)).or(pasy.last());
            return p.map_or(0.0, |p| p.od);
        }
        let posun = kr.pc.posun(Rol::TvProgram);
        let Some(stary) = kr.pc.snimka.tv_pasy.iter().rev().find(|p| p.od <= posun) else { return posun };
        match pasy.iter().find(|p| p.pas == stary.pas) {
            Some(novy) => novy.od + (posun - stary.od).min(novy.h),
            None => posun,
        }
    }

    fn kresli_tv_stlpce(
        &self,
        kr: &mut Kr,
        viditelne: &[(f32, usize)],
        pasy: &[(u8, f32, Vec<Vec<Bunka>>)],
        platno: Obd,
        w: f32,
        teraz: i64,
    ) {
        let t = kr.t;
        let mut rozlozenie = Vec::new();
        let mut obsah = 0.0;
        for (pas, h, _) in pasy {
            rozlozenie.push(PasProgramu { pas: *pas, od: obsah, h: *h });
            obsah += h;
        }
        let posun = obmedz(Self::tv_posun(kr, &rozlozenie), obsah, platno.h);
        kr.s.tv_posun = Some(posun);
        kr.s.tv_pasy.clone_from(&rozlozenie);
        kr.k.obdlznik_a(platno.x, platno.y, platno.w, platno.h, 0.0, t.plocha, 90.0);
        let pred = kr.orez_dnu(platno);
        for (p, (pas, h, stanice)) in rozlozenie.iter().zip(pasy) {
            let y = platno.y + p.od - posun;
            if y + h < platno.y || y > platno.dole() {
                continue;
            }
            if *pas == PAS_TERAZ {
                kr.k.obdlznik_a(platno.x, y, platno.w, *h, 0.0, t.akcent, 26.0);
            }
            for (&(x, st), bunky) in viditelne.iter().zip(stanice) {
                let mut by = y + HLAVA_PASU;
                for b in bunky {
                    if by + b.h > platno.y && by < platno.dole() {
                        self.kresli_tv_bunku(kr, st, b, Obd::new(x + 5.0, by, w - 10.0, b.h), teraz);
                    }
                    by += b.h + MEDZI;
                }
            }
            // hlavička pásu ostáva hore, kým je pás vidieť
            let hy = y.max(platno.y).min(y + h - HLAVA_PASU);
            kr.k.obdlznik(platno.x, hy, platno.w, HLAVA_PASU - 4.0, 0.0, zmiesaj(t.plocha, t.akcent, 24));
            let f = if *pas == PAS_TERAZ { t.akcent_v_texte } else { t.text_druhy };
            kr.k.text(meno_pasu(*pas), platno.x + 12.0, hy + 18.0, TEXT_SILNY, f);
        }
        for (i, &(x, st)) in viditelne.iter().enumerate() {
            if i > 0 {
                kr.k.obdlznik(x, platno.y, 1.0, platno.h, 0.0, t.okraj);
            }
            let kluc = format!("x{}", self.stanice[st].id);
            let text = match self.program_tv.get(&kluc) {
                None => "načítavam …",
                Some(_) if pasy.iter().any(|p| !p.2[i].is_empty()) => continue,
                Some(_) if self.program_tv_znova.contains_key(&kluc) => "server program nedal, skúsim znova",
                Some(_) => "na tento deň nie je program",
            };
            let k = &*kr.k;
            let mut z = platno.y + 60.0;
            for r in zalom(text, w - 24.0, 3, |x| k.sirka(x, TEXT)) {
                kr.k.text_v_strede(&r, x, w, z, TEXT, t.text_vypnuty);
                z += 20.0;
            }
        }
        kr.nastav_orez(pred);
        kr.posuvnik(
            Rol::TvProgram,
            Obd::new(platno.x, platno.y, platno.w + POSUVNIK, platno.h),
            obsah,
            false,
        );
    }

    fn kresli_tv_bunku(&self, kr: &mut Kr, st: usize, b: &Bunka, o: Obd, teraz: i64) {
        let t = kr.t;
        let a = Akcia::TvBunka(st, b.r.od);
        let nejde = matches!(b.stav, StavBunky::Nedostupna(_));
        let stm = kr.stav(&a, nejde);
        let pod_mysou = matches!(stm, Stav::PodMysou | Stav::Stlaceny);
        let zvyraznena = matches!(b.stav, StavBunky::Uloha(..) | StavBunky::Oznacena);
        let vypln = match (zvyraznena, pod_mysou) {
            (true, true) => Some(zmiesaj(t.plocha, t.akcent, 120)),
            (true, false) => Some(zmiesaj(t.plocha, t.akcent, 80)),
            (false, true) => Some(t.prvok_pod_mysou),
            (false, false) if b.r.od <= teraz && teraz < b.r.do_ => Some(t.prvok),
            _ => None,
        };
        if let Some(f) = vypln {
            kr.k.obdlznik(o.x, o.y, o.w, o.h, R_MALE, f);
        }
        if b.r.druh == DruhRelacie::Film {
            kr.k.obdlznik(o.x, o.y + 8.0, 3.0, o.h - 16.0, 1.5, if nejde { t.okraj_silny } else { t.akcent });
        }
        let (f, f2) = if nejde { (t.text_vypnuty, t.text_vypnuty) } else { (t.text, t.text_druhy) };
        let mut z = o.y + 20.0;
        kr.k.cisla(&crate::cas::hodiny(b.r.od, self.pasmo_min), o.x + 8.0, z, TEXT, f2);
        for r in &b.riadky {
            kr.k.text(r, o.x + CAS + 6.0, z, TEXT_SILNY, f);
            z += RIADOK_NAZVU;
        }
        let stiahnut = b.stav == StavBunky::Stiahnut;
        let fp = if zvyraznena { t.akcent_v_texte } else { f2 };
        let vpravo = if stiahnut { 24.0 } else { 6.0 };
        kr.text_skrateny(&b.pod, o.x + CAS + 6.0, z, o.w - CAS - 6.0 - vpravo, POPIS, fp);
        if stiahnut {
            let fi = if pod_mysou { t.akcent_v_texte } else { t.text_vypnuty };
            kr.k.ikona(Ikona::Ulozit, o.vpravo() - 22.0, z - 13.0, 16.0, fi);
        }
        if b.r.od <= teraz && teraz < b.r.do_ {
            let podiel = (teraz - b.r.od) as f32 / (b.r.do_ - b.r.od).max(1) as f32;
            let (x, w) = (o.x + CAS + 6.0, o.w - CAS - 16.0);
            kr.k.obdlznik(x, o.dole() - 6.0, w, 3.0, 1.5, t.prvok_stlaceny);
            kr.k.obdlznik(x, o.dole() - 6.0, w * podiel, 3.0, 1.5, t.akcent);
        }
        if stm == Stav::Zamerany {
            prvky::zameranie(kr.k, t, o.x, o.y, o.w, o.h, R_MALE);
        }
        let bublina = match &b.stav {
            StavBunky::Stiahnut => Some("Pridať do Na stiahnutie"),
            StavBunky::Nedostupna(d) => Some(d.as_str()),
            StavBunky::Oznacena => Some("Klikom označenie zrušíš"),
            StavBunky::Neodvysielana | StavBunky::Uloha(..) => None,
        };
        kr.ciel(o, a, if nejde { KurzorPc::Sipka } else { KurzorPc::Ruka }, bublina, nejde);
    }

    /// Hlavičky staníc (ostávajú hore): logo, meno, dĺžka archívu; klik otvorí archív stanice.
    fn kresli_tv_hlavy(&self, kr: &mut Kr, viditelne: &[(f32, usize)], o: Obd, w: f32) {
        let t = kr.t;
        let mierka = kr.k.mierka;
        kr.k.obdlznik(o.x, o.y, o.w, o.h, 0.0, t.plocha_vyssia);
        let pred = kr.orez_dnu(o);
        for &(x, st) in viditelne {
            let s = &self.stanice[st];
            let h = Obd::new(x, o.y, w, o.h);
            if s.archiv_dni > 0 {
                let a = Akcia::OtvoritArchiv(st);
                if matches!(kr.stav(&a, false), Stav::PodMysou | Stav::Stlaceny) {
                    kr.k.obdlznik(h.x + 2.0, h.y + 2.0, h.w - 4.0, h.h - 4.0, R_MALE, t.prvok_pod_mysou);
                }
                kr.ciel(h, a, KurzorPc::Ruka, Some("Otvoriť archív stanice"), false);
            }
            let logo = Obd::new(x + 8.0, o.y + 10.0, 44.0, o.h - 20.0);
            let mut tx = logo.x;
            if let Some(l) = kr.pc.loga.get(&st) {
                kr.k.obdlznik(logo.x, logo.y, logo.w, logo.h, R_MALE, t.prvok);
                kr.obrazok_vpisany(l, logo.zmensi(3.0));
                tx = logo.vpravo() + 10.0;
            } else if let Some(a) = &s.logo {
                kr.s.plagaty.push(ZiadostObrazka {
                    kluc: KlucObrazka::Logo(st),
                    adresa: a.clone(),
                    sirka: (64.0 * mierka).ceil() as usize,
                });
            }
            kr.text_skrateny(&s.meno, tx, o.y + 23.0, h.vpravo() - tx - 8.0, TEXT_SILNY, t.text);
            let archiv = match s.archiv_dni {
                0 => "bez archívu".to_string(),
                1 => "archív 1 deň".to_string(),
                n @ 2..=4 => format!("archív {n} dni"),
                n => format!("archív {n} dní"),
            };
            kr.text_skrateny(&archiv, tx, o.y + 41.0, h.vpravo() - tx - 8.0, POPIS, t.text_druhy);
        }
        kr.nastav_orez(pred);
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    const H: i64 = 3600;

    fn r(od: i64, do_: i64) -> Relacia {
        Relacia::nova("x", "x1", od, do_, "Vymyslená", DruhRelacie::Zabava)
    }

    #[test]
    fn televizny_den_a_pasy() {
        // 27. 12. 2026 je nedeľa; miestna polnoc v pásme +60 min
        let polnoc = orchidea_pomocky::datum::dni_z_datumu(2026, 12, 27) * 86_400 - H;
        let den = televizny_den(polnoc + 12 * H, 60);
        assert_eq!(televizny_den(polnoc + 5 * H, 60), den);
        assert_eq!(televizny_den(polnoc + 5 * H - 1, 60), den - 1, "pred piatou patrí k predošlému dňu");
        assert_eq!(televizny_den(polnoc + 28 * H, 60), den);
        let teraz = polnoc + 14 * H;
        let pas = |a: i64, b: i64| pas_relacie(&r(polnoc + a * H, polnoc + b * H), polnoc, teraz);
        assert_eq!([pas(6, 7), pas(12, 13), pas(13, 15), pas(15, 16)], [0, 1, PAS_TERAZ, 6]);
        assert_eq!([pas(20, 22), pas(23, 25), pas(26, 28)], [7, 8, 8]);
        assert_eq!(
            [meno_pasu(1), meno_pasu(6), meno_pasu(PAS_TERAZ)],
            ["Popoludní", "Popoludní", "Práve beží"]
        );
        assert_eq!(
            [stitok_dna(den, den), stitok_dna(den - 1, den), stitok_dna(den - 2, den)],
            ["Dnes", "Včera", "pi 25. 12."]
        );
    }

    #[test]
    fn druh_len_ked_ho_stanica_uviedla() {
        assert_eq!(slovo_druhu(&r(0, 1)), None);
        let film = Relacia { druh: DruhRelacie::Film, ..r(0, 1) };
        assert_eq!(slovo_druhu(&film), Some("film"));
    }
}
