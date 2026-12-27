//! **Obrazovka TV programu** (H473) – model a ovládanie nezávislé od hostiteľa (krabička aj okno ORCHIDEA pre
//! Windows). Šesť zobrazení podľa Večernice (karty 1–6): **Teraz**, **Prehľad** (časová os, riadok na stanicu),
//! **Stĺpce** (stĺpec na stanicu po častiach dňa), **Témy**, **Zoznam** (Práve beží a každá hodina, dva stĺpce)
//! a **Jedálniček** (zatiaľ len oznam – jadro `zloz_jedalnicek` je v `orchidea-tvprogram`).
//!
//! **Ovládanie** (`ovladanie.json` Večernice): šípky = najbližší prvok v smere ([`orchidea_tvprogram::pohyb`];
//! v Prehľade ◀ ▶ predošlá a ďalšia relácia tej istej stanice a za okrajom sa posunie čas), OK / medzera otvorí
//! detail relácie, Späť zavrie okno (bez okna vráti na kartu zobrazenia, druhé Späť nechá na hostiteľovi), 1 – 6
//! zobrazenia, **žlté / O označí** zameranú reláciu na stiahnutie (ľubovoľne veľa; mimo relácie otvorí návrh).
//! Lišta označených dole je cieľom šípky, až keď v danom smere nič iné nie je.
//!
//! **Označiť sa dá** reláciu stanice s archívom, ktorá už skončila a je ešte v archíve; budúcu alebo bežiacu
//! reláciu stanice s archívom tiež – stiahne sa po odvysielaní. Inak zrozumiteľný dôvod ([`dovod_oznacenia`]).
//!
//! **Chladné:** obrazovka nemá časovač – čas posúva hostiteľ ([`ObrazovkaTvProgramu::nastav_cas`] pri zmene
//! minúty), program dodáva po staniciach na požiadanie ([`ObrazovkaTvProgramu::potrebne_stanice`]).

use std::collections::{HashMap, HashSet};

use orchidea_tvprogram::nastavenia::NastaveniaTvProgramu;
use orchidea_tvprogram::ovladac::Smer;
use orchidea_tvprogram::temy::{TEMY, Tema, je_umelecka_stanica, temy_relacie};
use orchidea_tvprogram::{Druh, OznacenaRelacia, Oznacene, Pasmo, Plocha, Relacia, Zobrazenie, najblizsi};
use orchidea_vzhlad::miery::StupnicaTv;

use super::rozlozenie::{self as rz, Cast, v};
use crate::udalosti::{Kluc, Mys};

/// Výška plochy (body).
pub(super) const H: f32 = 1080.0;
const DEN: i64 = 86_400;
const RANO: i64 = 5 * 3600;

/// Stanica v TV programe (poradie zoznamu poskytovateľa).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StanicaTv {
    /// kľúč stanice (Xtream `x<stream_id>`) – ako `Relacia::stanica`
    pub kluc: String,
    pub meno: String,
    /// dĺžka archívu v dňoch (0 = bez archívu)
    pub archiv_dni: u32,
}

/// Voľby zobrazenia z nastavení TV programu.
#[derive(Debug, Clone, PartialEq)]
pub struct VolbyZobrazenia {
    pub tema: String,
    pub noc: bool,
    pub farby_druhov: bool,
    /// Prehľad: hodín naraz (0 = podľa šírky – 3 h)
    pub hodin: u32,
    pub podrobne: bool,
    pub zvacsenie: f32,
    pub plagaty: bool,
    /// začiatok večera (minúty od polnoci) – plagáty
    pub vecer_od: i64,
}

impl VolbyZobrazenia {
    /// Z nastavení; `minuta_dna` = miestny čas (režim Podľa zariadenia: noc 20:00 – 6:00).
    pub fn z_nastaveni(n: &NastaveniaTvProgramu, minuta_dna: i64) -> VolbyZobrazenia {
        VolbyZobrazenia {
            tema: n.tema_farieb.clone(),
            noc: n.noc(minuta_dna),
            farby_druhov: n.farby_druhov,
            hodin: n.hodin,
            podrobne: n.podrobne,
            zvacsenie: n.zvacsenie(),
            plagaty: n.plagaty,
            vecer_od: n.vecer_od,
        }
    }
}

impl Default for VolbyZobrazenia {
    fn default() -> Self {
        VolbyZobrazenia::z_nastaveni(&NastaveniaTvProgramu::default(), 12 * 60)
    }
}

/// Cieľ zamerania (prvok, na ktorom stojí ovládač).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Ciel {
    /// karta zobrazenia v hlavičke
    Karta(Zobrazenie),
    /// deň (posun od dneška)
    Den(i64),
    /// Prehľad: skok na čas (0 Teraz, 1 20:15, 2 22:00)
    Skok(u8),
    /// Prehľad: koľko hodín naraz (2, 4, 6, 24)
    Hodiny(u32),
    /// Stĺpce: skok na časť dňa
    CastDna(usize),
    /// relácia (stanica, začiatok)
    Relacia { stanica: String, od: i64 },
    /// plagát večera (tá istá relácia môže byť aj v programe pod ním – iný prvok)
    Plagat { stanica: String, od: i64 },
    /// lišta označených
    Lista,
}

impl Ciel {
    /// Relácia cieľa (relácia v programe aj plagát).
    pub fn relacia(&self) -> Option<(&str, i64)> {
        match self {
            Ciel::Relacia { stanica, od } | Ciel::Plagat { stanica, od } => Some((stanica.as_str(), *od)),
            _ => None,
        }
    }
}

/// Čo prvok je (kreslenie).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhPrvku {
    Karta,
    Den,
    Prepinac,
    Plagat,
    KartaBezi,
    KartaDalej,
    Policko,
    Polozka,
    Riadok,
    Titul,
}

/// Prvok obrazovky so zameraním.
#[derive(Debug, Clone, PartialEq)]
pub struct Prvok {
    /// poloha v obsahu (pred posunom)
    pub p: Plocha,
    pub ciel: Ciel,
    pub druh: DruhPrvku,
    /// pevný (hlavička, dni) – neposúva sa
    pub pevny: bool,
    /// posúva sa aj vodorovne (Stĺpce)
    pub vodorovne: bool,
}

/// Ozdoba bez zamerania (mená staníc, nadpisy, časová os).
#[derive(Debug, Clone, PartialEq)]
pub enum Ozdoba {
    /// nadpis úseku alebo témy (x, y, šírka, výška, text)
    Nadpis(Plocha, String),
    /// meno stanice (v Prehľade vľavo, v Teraz nad kartou, v Stĺpcoch hlavička – `vodorovne`)
    Stanica(Plocha, String, bool),
    /// zvislý nápis časti dňa (Stĺpce)
    CastDna(Plocha, String),
    /// časová os Prehľadu: plocha, začiatok a koniec okna
    Os(Plocha, i64, i64),
    /// nápis „Dnes večer“ pri plagátoch
    PlagatyNadpis(Plocha),
    /// oznam v obsahu (prázdny deň, načítavanie, Jedálniček)
    Oznam(Plocha, String),
}

/// Rozvrh obrazovky: prvky so zameraním a ozdoby; obsah sa posúva od `obsah_od` (body obrazovky).
#[derive(Debug, Clone, Default)]
pub struct Rozvrh {
    pub prvky: Vec<Prvok>,
    pub ozdoby: Vec<Ozdoba>,
    pub obsah_od: f32,
    pub vyska_obsahu: f32,
    /// Stĺpce: ľavý okraj posuvných stĺpcov a ich šírka
    pub stlpce_od: f32,
    pub sirka_stlpcov: f32,
}

/// Príkaz pre hostiteľa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrikazTvProgramu {
    /// označené relácie sa zmenili – hostiteľ uloží `vyber-relacii.json` a doplní návrh k stiahnutiu
    Oznacene,
    /// otvoriť Návrh k stiahnutiu
    Navrh,
    /// Späť bez okna na karte zobrazenia – hostiteľ (ľavé menu, predošlá obrazovka)
    Zavriet,
}

/// Odozva na kláves alebo myš.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OdozvaTvProgramu {
    pub prikaz: Option<PrikazTvProgramu>,
    pub prekresli: bool,
}

/// Otvorený detail relácie.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Detail {
    pub stanica: String,
    pub od: i64,
    /// zamerané tlačidlo (0 = Označiť, ak sa dá; posledné = Zavrieť)
    pub tlacidlo: usize,
}

/// Prečo sa relácia nedá označiť (`Ok(true)` = budúca alebo bežiaca – stiahne sa po odvysielaní).
pub fn dovod_oznacenia(r: &Relacia, archiv_dni: u32, teraz: i64) -> Result<bool, String> {
    if archiv_dni == 0 {
        return Err("Stanica nemá archív – túto reláciu sa nedá stiahnuť.".into());
    }
    if r.do_ > teraz {
        return Ok(true);
    }
    if r.od < teraz - i64::from(archiv_dni) * DEN {
        return Err(format!("Relácia je už mimo archívu stanice ({archiv_dni} dní) – stiahnuť sa nedá."));
    }
    Ok(false)
}

/// Obrazovka TV programu.
#[derive(Debug, Clone)]
pub struct ObrazovkaTvProgramu {
    pub(super) st: StupnicaTv,
    pub(super) stanice: Vec<StanicaTv>,
    pub(super) teraz: i64,
    pub(super) pasmo: Pasmo,
    pub(super) volby: VolbyZobrazenia,
    pub(super) program: HashMap<String, Vec<Relacia>>,
    vyziadane: HashSet<String>,
    pub(super) oznacene: Oznacene,
    pub(super) zobrazenie: Zobrazenie,
    pub(super) den: i64,
    /// Prehľad: začiatok okna (UTC)
    pub(super) cas_od: i64,
    pub(super) zameranie: Ciel,
    pub(super) posun_y: f32,
    pub(super) posun_x: f32,
    pub(super) detail: Option<Detail>,
    pub(super) hlasenie: Option<String>,
    /// divák už pohol zamerením (príchod programu ho potom nemení)
    pohnute: bool,
}

impl ObrazovkaTvProgramu {
    /// Nová obrazovka; `posun_s` = posun miestneho času voči UTC, `oznacene` = uložený výber.
    pub fn nova(
        st: StupnicaTv,
        stanice: Vec<StanicaTv>,
        teraz: i64,
        posun_s: i32,
        volby: VolbyZobrazenia,
        zobrazenie: Zobrazenie,
        oznacene: Oznacene,
    ) -> ObrazovkaTvProgramu {
        let mut o = ObrazovkaTvProgramu {
            st,
            stanice,
            teraz,
            pasmo: Pasmo::Pevne(i64::from(posun_s)),
            volby,
            program: HashMap::new(),
            vyziadane: HashSet::new(),
            oznacene,
            zobrazenie,
            den: 0,
            cas_od: 0,
            zameranie: Ciel::Karta(zobrazenie),
            posun_y: 0.0,
            posun_x: 0.0,
            detail: None,
            hlasenie: None,
            pohnute: false,
        };
        o.cas_od = o.zaciatok_okna();
        o.po_otvoreni();
        o
    }

    // ------------------------------------------------------------------------------------ údaje

    pub fn zobrazenie(&self) -> Zobrazenie {
        self.zobrazenie
    }

    pub fn zameranie(&self) -> &Ciel {
        &self.zameranie
    }

    pub fn oznacene(&self) -> &Oznacene {
        &self.oznacene
    }

    pub fn den(&self) -> i64 {
        self.den
    }

    /// Hlásenie (dôvod, prečo sa nedá označiť) – zmizne pri ďalšom klávese.
    pub fn hlasenie(&self) -> Option<&str> {
        self.hlasenie.as_deref()
    }

    /// Otvorený detail: stanica a začiatok relácie.
    pub fn detail(&self) -> Option<(&str, i64)> {
        self.detail.as_ref().map(|d| (d.stanica.as_str(), d.od))
    }

    pub fn stanice(&self) -> &[StanicaTv] {
        &self.stanice
    }

    /// Relácie stanice (zoradené podľa začiatku).
    pub fn relacie(&self, stanica: &str) -> &[Relacia] {
        self.program.get(stanica).map_or(&[], Vec::as_slice)
    }

    /// Program stanice od hostiteľa (nahradí predošlý); zameranie ostane, ak relácia ešte je.
    pub fn pridaj_program(&mut self, stanica: &str, mut relacie: Vec<Relacia>) {
        relacie.sort_by_key(|r| r.od);
        relacie.dedup_by_key(|r| r.od);
        self.program.insert(stanica.to_string(), relacie);
        self.vyziadane.insert(stanica.to_string());
        // kým divák nepohol, zameranie ide na reláciu ako po otvorení zobrazenia (program prichádza postupne)
        if !self.pohnute && self.detail.is_none() {
            self.po_otvoreni();
        }
    }

    /// Nové stanice (zmena zoznamu poskytovateľa) – program ostáva pre tie, ktoré zostali.
    pub fn vymen_stanice(&mut self, stanice: Vec<StanicaTv>) {
        let kluce: HashSet<&str> = stanice.iter().map(|s| s.kluc.as_str()).collect();
        self.program.retain(|k, _| kluce.contains(k.as_str()));
        self.vyziadane.retain(|k| kluce.contains(k.as_str()));
        self.stanice = stanice;
    }

    /// Nový výber označených (hostiteľ ho zmenil – napr. Odobrať v návrhu).
    pub fn nastav_oznacene(&mut self, o: Oznacene) {
        self.oznacene = o;
    }

    /// Čas (zmena minúty) – bez časovača, volá hostiteľ.
    pub fn nastav_cas(&mut self, teraz: i64) -> bool {
        let zmena = teraz / 60 != self.teraz / 60;
        self.teraz = teraz;
        zmena
    }

    /// Nové voľby (nastavenia TV programu).
    pub fn nastav_volby(&mut self, v: VolbyZobrazenia) {
        self.volby = v;
        self.cas_od = self.zaciatok_okna();
        self.drz_v_obraze();
    }

    pub fn volby(&self) -> &VolbyZobrazenia {
        &self.volby
    }

    /// Stanice, ktoré obrazovka ukazuje a ešte nemajú program (hostiteľ ho načíta – po staniciach, šetrne).
    /// Každá sa vráti len raz.
    pub fn potrebne_stanice(&mut self) -> Vec<String> {
        let viditelne = self.viditelne_stanice();
        let v: Vec<String> = viditelne.into_iter().filter(|k| !self.vyziadane.contains(k)).collect();
        self.vyziadane.extend(v.iter().cloned());
        v
    }

    /// Stanica podľa kľúča.
    pub fn stanica(&self, kluc: &str) -> Option<&StanicaTv> {
        self.stanice.iter().find(|s| s.kluc == kluc)
    }

    /// Relácia podľa stanice a začiatku.
    pub fn relacia(&self, stanica: &str, od: i64) -> Option<&Relacia> {
        self.relacie(stanica).iter().find(|r| r.od == od)
    }

    pub(super) fn m(&self) -> f32 {
        rz::mierka(self.st.sirka_plochy, self.volby.zvacsenie)
    }

    pub(super) fn w(&self) -> f32 {
        self.st.sirka_plochy
    }

    // ------------------------------------------------------------------------------------ čas

    /// Začiatok televízneho dňa (5:00 miestne) s posunom `den` od dneška (UTC).
    pub(super) fn zaciatok_dna(&self, den: i64) -> i64 {
        let lok = self.pasmo.miestny(self.teraz) - RANO;
        let d = lok.div_euclid(DEN) + den;
        d * DEN + RANO - (self.pasmo.miestny(self.teraz) - self.teraz)
    }

    /// Hodín naraz v Prehľade.
    pub(super) fn hodin(&self) -> i64 {
        match self.volby.hodin {
            0 => 3,
            h => i64::from(h.min(24)),
        }
    }

    /// Začiatok okna Prehľadu: dnes celá hodina teraz, iný deň 19:00.
    fn zaciatok_okna(&self) -> i64 {
        if self.hodin() >= 24 {
            return self.zaciatok_dna(self.den);
        }
        if self.den == 0 {
            let lok = self.pasmo.miestny(self.teraz);
            return self.teraz - lok.rem_euclid(3600);
        }
        self.zaciatok_dna(self.den) + 14 * 3600
    }

    /// `hh:mm` na hodinách.
    pub fn hhmm(&self, t: i64) -> String {
        orchidea_tvprogram::cas::hhmm(t, self.pasmo)
    }

    /// Názov dňa (včera, dnes, zajtra, „po 28. 12.“).
    pub fn nazov_dna(&self, den: i64) -> String {
        match den {
            -1 => "včera".into(),
            0 => "dnes".into(),
            1 => "zajtra".into(),
            _ => {
                let t = self.zaciatok_dna(den) + 6 * 3600;
                let (_, mes, d) = self.pasmo.datum(t);
                const DNI: [&str; 7] = ["po", "ut", "st", "št", "pi", "so", "ne"];
                let i = (self.pasmo.miestny(t).div_euclid(DEN) + 3).rem_euclid(7) as usize;
                format!("{} {d}. {mes}.", DNI[i])
            }
        }
    }

    /// Dni v riadku dní: od najstaršieho archívu (najviac 7 dní dozadu) po 3 dni dopredu.
    pub(super) fn dni(&self) -> Vec<i64> {
        let archiv = self.stanice.iter().map(|s| s.archiv_dni).max().unwrap_or(0).min(7);
        (-i64::from(archiv).max(-3)..=3).collect()
    }

    /// Relácie stanice v televíznom dni.
    pub(super) fn relacie_dna(&self, stanica: &str) -> Vec<&Relacia> {
        let (od, do_) = (self.zaciatok_dna(self.den), self.zaciatok_dna(self.den) + DEN);
        self.relacie(stanica).iter().filter(|r| r.do_ > od && r.od < do_).collect()
    }

    /// Je relácia označená?
    pub fn je_oznacena(&self, r: &Relacia) -> bool {
        self.oznacene.je_oznacena(&r.stanica, r.od)
    }

    // ------------------------------------------------------------------------------------ rozvrh

    /// Rozvrh aktuálneho zobrazenia (prvky so zameraním a ozdoby).
    pub fn rozvrh(&self) -> Rozvrh {
        let m = self.m();
        let mut r = Rozvrh::default();
        // karty zobrazení (šírka podľa názvu)
        let p = v(rz::PONUKA, m);
        let mut x = p.x;
        for z in Zobrazenie::VSETKY {
            let w = (z.nazov().chars().count() as f32 * 8.6 + 28.0).max(rz::PONUKA.w) * m;
            r.prvky.push(pevny(Plocha::nova(x, p.y, w, p.h), Ciel::Karta(z), DruhPrvku::Karta));
            x += w + 2.0 * m;
        }
        match self.zobrazenie {
            Zobrazenie::Teraz => self.rozvrh_teraz(&mut r, m),
            Zobrazenie::Prehlad => self.rozvrh_prehlad(&mut r, m),
            Zobrazenie::Stlpce => self.rozvrh_stlpce(&mut r, m),
            Zobrazenie::Temy => self.rozvrh_temy(&mut r, m),
            Zobrazenie::Zoznam => self.rozvrh_zoznam(&mut r, m),
            Zobrazenie::Jedalnicek => {
                self.rozvrh_dni(&mut r, m);
                let y = v(rz::USEK, m).y;
                r.obsah_od = y;
                r.ozdoby.push(Ozdoba::Oznam(
                    Plocha::nova(rz::OKRAJ * m, y, self.w() - 2.0 * rz::OKRAJ * m, 60.0 * m),
                    "Jedálniček (chody večera s výmenou) pribudne v ďalšej verzii – jadro je hotové v orchidea-tvprogram."
                        .into(),
                ));
            }
        }
        r
    }

    fn rozvrh_dni(&self, r: &mut Rozvrh, m: f32) {
        let d = v(rz::DNI, m);
        for (i, den) in self.dni().into_iter().enumerate() {
            let p = Plocha::nova(d.x + i as f32 * d.krok_x, d.y, d.w, d.h);
            r.prvky.push(pevny(p, Ciel::Den(den), DruhPrvku::Den));
        }
    }

    /// Stanice, ktoré majú v zobrazení miesto (poradie zoznamu); bez programu sa ukážu, kým sa načítava.
    fn stanice_zobrazenia(&self) -> Vec<&StanicaTv> {
        self.stanice.iter().collect()
    }

    /// Plagáty večera: filmy a seriály, ktoré začínajú večer zvoleného dňa (najviac 5, rôzne názvy, podľa
    /// začiatku); pri menej ako troch sa pás vynechá.
    pub fn plagaty(&self) -> Vec<&Relacia> {
        if !self.volby.plagaty {
            return Vec::new();
        }
        let zaciatok = self.zaciatok_dna(self.den) - RANO + self.volby.vecer_od * 60;
        let mut v: Vec<&Relacia> = self
            .stanice
            .iter()
            .flat_map(|s| self.relacie(&s.kluc))
            .filter(|r| {
                matches!(r.druh, Druh::Film | Druh::Serial)
                    && r.od >= zaciatok - 15 * 60
                    && r.od < zaciatok + 3 * 3600
                    && r.minuty() >= 45.0
            })
            .collect();
        v.sort_by(|a, b| {
            let h = |r: &Relacia| r.hodnotenie.unwrap_or(0.0);
            h(b).partial_cmp(&h(a)).unwrap_or(std::cmp::Ordering::Equal).then(a.od.cmp(&b.od))
        });
        let mut nazvy = HashSet::new();
        v.retain(|r| nazvy.insert(r.nazov.clone()));
        v.truncate(5);
        v.sort_by_key(|r| r.od);
        if v.len() < 3 { Vec::new() } else { v }
    }

    fn rozvrh_plagaty(&self, r: &mut Rozvrh, m: f32, plagat: Cast, nadpis: Cast) -> bool {
        let p = self.plagaty();
        if p.is_empty() {
            return false;
        }
        let c = v(plagat, m);
        let n = v(nadpis, m);
        r.ozdoby.push(Ozdoba::PlagatyNadpis(Plocha::nova(n.x, n.y, n.w, n.h)));
        // rovnaká šírka: päť plagátov na šírku 1104 (od x 144 po pravý okraj)
        let spolu = self.w() - rz::OKRAJ * m - c.x;
        let w = (spolu - (p.len() as f32 - 1.0) * 10.0 * m) / p.len() as f32;
        for (i, x) in p.iter().enumerate() {
            let pl = Plocha::nova(c.x + i as f32 * (w + 10.0 * m), c.y, w, c.h);
            let c = Ciel::Plagat { stanica: x.stanica.clone(), od: x.od };
            r.prvky.push(obsah(pl, c, DruhPrvku::Plagat));
        }
        true
    }

    fn rozvrh_teraz(&self, r: &mut Rozvrh, m: f32) {
        let pl = self.rozvrh_plagaty(r, m, rz::PLAGAT_TERAZ, rz::PLAGATY_NADPIS_TERAZ);
        let k = v(rz::KARTA, m);
        let y0 = if pl { k.y } else { v(rz::PLAGAT_TERAZ, m).y };
        r.obsah_od = v(rz::PLAGAT_TERAZ, m).y;
        let bezi = v(rz::KARTA_BEZI, m);
        let dalej = v(rz::KARTA_DALEJ, m);
        for (i, s) in self.stanice_zobrazenia().into_iter().enumerate() {
            let (x, y) = (k.x + (i % 3) as f32 * k.krok_x, y0 + (i / 3) as f32 * k.krok_y);
            r.ozdoby.push(Ozdoba::Stanica(
                Plocha::nova(x, y, k.w, rz::KARTA_STANICA_H * m),
                s.meno.clone(),
                false,
            ));
            let rel = self.relacie(&s.kluc);
            let i_bezi = rel.iter().position(|x| x.bezi(self.teraz));
            let dalsie_od = i_bezi
                .map_or_else(|| rel.iter().position(|x| x.od > self.teraz).unwrap_or(rel.len()), |i| i + 1);
            if let Some(b) = i_bezi {
                let p = Plocha::nova(x, y + (bezi.y - k.y), k.w, bezi.h);
                r.prvky.push(obsah(p, ciel(&rel[b]), DruhPrvku::KartaBezi));
            } else if !self.vyziadane.contains(&s.kluc) || rel.is_empty() {
                let text = if self.program.contains_key(&s.kluc) {
                    "bez programu"
                } else {
                    "načítavam program …"
                };
                r.ozdoby.push(Ozdoba::Oznam(Plocha::nova(x, y + (bezi.y - k.y), k.w, bezi.h), text.into()));
            }
            for (j, d) in rel.iter().skip(dalsie_od).take(2).enumerate() {
                let p = Plocha::nova(x, y + (dalej.y - k.y) + j as f32 * dalej.krok_y, k.w, dalej.h);
                r.prvky.push(obsah(p, ciel(d), DruhPrvku::KartaDalej));
            }
        }
        let riadkov = self.stanice.len().div_ceil(3) as f32;
        r.vyska_obsahu = y0 + riadkov * k.krok_y - r.obsah_od;
    }

    fn rozvrh_prehlad(&self, r: &mut Rozvrh, m: f32) {
        self.rozvrh_dni(r, m);
        let sk = v(rz::SKOKY, m);
        for i in 0..3u8 {
            let p = Plocha::nova(sk.x + f32::from(i) * sk.krok_x, sk.y, sk.w, sk.h);
            r.prvky.push(pevny(p, Ciel::Skok(i), DruhPrvku::Prepinac));
        }
        let ho = v(rz::HODINY, m);
        for (i, h) in [2u32, 4, 6, 24].into_iter().enumerate() {
            let p = Plocha::nova(ho.x + i as f32 * ho.krok_x, ho.y, ho.w, ho.h);
            r.prvky.push(pevny(p, Ciel::Hodiny(h), DruhPrvku::Prepinac));
        }
        r.obsah_od = v(rz::PLAGAT_PREHLAD, m).y;
        let pl = self.rozvrh_plagaty(r, m, rz::PLAGAT_PREHLAD, rz::PLAGATY_NADPIS_PREHLAD);
        let os = v(rz::CASOVA_OS, m);
        let posun = if pl { 0.0 } else { os.y - r.obsah_od };
        let (od, do_) = (self.cas_od, self.cas_od + self.hodin() * 3600);
        r.ozdoby.push(Ozdoba::Os(Plocha::nova(os.x, os.y - posun, os.w, os.h), od, do_));
        let riadok = v(rz::RIADOK_STANICE, m);
        let meno = v(rz::MENO_STANICE, m);
        let pol = v(rz::POLICKO, m);
        let na_x = |t: i64| os.x + (t - od) as f32 / (do_ - od) as f32 * os.w;
        for (i, s) in self.stanice_zobrazenia().into_iter().enumerate() {
            let y = riadok.y - posun + i as f32 * riadok.krok_y;
            r.ozdoby.push(Ozdoba::Stanica(
                Plocha::nova(meno.x, meno.y - riadok.y + y, meno.w, meno.h),
                s.meno.clone(),
                false,
            ));
            let mut nic = true;
            for x in self.relacie(&s.kluc).iter().filter(|x| x.do_ > od && x.od < do_) {
                let (x0, x1) = (na_x(x.od.max(od)), na_x(x.do_.min(do_)));
                let p = Plocha::nova(x0, y + (pol.y - riadok.y), (x1 - x0 - 2.0 * m).max(1.0), pol.h);
                r.prvky.push(obsah(p, ciel(x), DruhPrvku::Policko));
                nic = false;
            }
            if nic {
                let text = if self.program.contains_key(&s.kluc) { "" } else { "načítavam program …" };
                if !text.is_empty() {
                    r.ozdoby.push(Ozdoba::Oznam(Plocha::nova(os.x, y, os.w, riadok.h), text.into()));
                }
            }
        }
        r.vyska_obsahu = riadok.y - posun + self.stanice.len() as f32 * riadok.krok_y - r.obsah_od;
    }

    /// Časti dňa Stĺpcov: názov a začiatok v hodinách od polnoci (posledná do 5:00 ďalšieho dňa).
    pub(super) const CASTI_DNA: [(&'static str, i64); 7] = [
        ("Ráno", 5),
        ("Dopoludnie", 9),
        ("Popoludnie", 12),
        ("Podvečer", 17),
        ("Večer", 20),
        ("Neskoro večer", 22),
        ("V noci", 24),
    ];

    fn rozvrh_stlpce(&self, r: &mut Rozvrh, m: f32) {
        self.rozvrh_dni(r, m);
        let ca = v(rz::CASTI, m);
        let mut cx = ca.x;
        for (i, (n, _)) in Self::CASTI_DNA.iter().enumerate() {
            let w = (n.chars().count() as f32 * 8.6 + 28.0).max(rz::CASTI.w) * m;
            r.prvky.push(pevny(Plocha::nova(cx, ca.y, w, ca.h), Ciel::CastDna(i), DruhPrvku::Prepinac));
            cx += w + 6.0 * m;
        }
        let st = v(rz::STANICA_STLPCA, m);
        let cd = v(rz::CAST_DNA, m);
        let po = v(rz::POLOZKA, m);
        r.obsah_od = po.y - 4.0 * m;
        r.stlpce_od = st.x;
        let stanice = self.stanice_zobrazenia();
        r.sirka_stlpcov = stanice.len() as f32 * st.krok_x;
        for (i, s) in stanice.iter().enumerate() {
            let p = Plocha::nova(st.x + i as f32 * st.krok_x, st.y, st.w, st.h);
            r.ozdoby.push(Ozdoba::Stanica(p, s.meno.clone(), true));
        }
        let den0 = self.zaciatok_dna(self.den) - RANO;
        let krok = if self.volby.podrobne { po.krok_y + 22.0 * m } else { po.krok_y };
        let mut y = po.y;
        for (ci, (nazov, h)) in Self::CASTI_DNA.iter().enumerate() {
            let (od, do_) = (den0 + h * 3600, den0 + Self::CASTI_DNA.get(ci + 1).map_or(29, |x| x.1) * 3600);
            let mut najviac = 0;
            for (i, s) in stanice.iter().enumerate() {
                let v: Vec<&Relacia> =
                    self.relacie(&s.kluc).iter().filter(|x| x.od >= od && x.od < do_).collect();
                for (j, x) in v.iter().enumerate() {
                    let p =
                        Plocha::nova(po.x + i as f32 * st.krok_x, y + j as f32 * krok, po.w, krok - 6.0 * m);
                    r.prvky.push(Prvok {
                        p,
                        ciel: ciel(x),
                        druh: DruhPrvku::Polozka,
                        pevny: false,
                        vodorovne: true,
                    });
                }
                najviac = najviac.max(v.len());
            }
            let vyska = (najviac.max(1) as f32 * krok).max(cd.h * 0.5);
            r.ozdoby.push(Ozdoba::CastDna(Plocha::nova(cd.x, y - 4.0 * m, cd.w, vyska), (*nazov).into()));
            y += vyska + 8.0 * m;
        }
        r.vyska_obsahu = y - r.obsah_od;
    }

    fn rozvrh_temy(&self, r: &mut Rozvrh, m: f32) {
        self.rozvrh_dni(r, m);
        let t = v(rz::TEMA, m);
        let ti = v(rz::TITUL, m);
        r.obsah_od = t.y;
        // tituly dňa podľa tém (titul raz – prvé vysielanie)
        let mut podla: Vec<(Tema, Vec<&Relacia>)> = TEMY.iter().map(|x| (x.0, Vec::new())).collect();
        for s in &self.stanice {
            let umelecka = je_umelecka_stanica(&s.meno);
            for x in self.relacie_dna(&s.kluc) {
                for tema in temy_relacie(x, umelecka) {
                    if let Some(p) = podla.iter_mut().find(|p| p.0 == tema)
                        && !p.1.iter().any(|y| y.nazov == x.nazov)
                    {
                        p.1.push(x);
                    }
                }
            }
        }
        podla.retain(|p| !p.1.is_empty());
        if podla.is_empty() {
            r.ozdoby.push(Ozdoba::Oznam(
                Plocha::nova(t.x, t.y, t.w * 2.0, 60.0 * m),
                "Program na tento deň ešte nie je.".into(),
            ));
        }
        let mut riadok_y = t.y;
        for (i, (tema, rel)) in podla.iter_mut().enumerate() {
            rel.sort_by_key(|x| x.od);
            let x0 = t.x + (i % 3) as f32 * t.krok_x;
            if i % 3 == 0 && i > 0 {
                riadok_y += (ti.y - t.y) + 8.0 * ti.krok_y + 30.0 * m;
            }
            r.ozdoby.push(Ozdoba::Nadpis(Plocha::nova(x0, riadok_y, t.w, ti.y - t.y), tema.nazov().into()));
            for (j, x) in rel.iter().take(8).enumerate() {
                let p =
                    Plocha::nova(x0, riadok_y + (ti.y - t.y) + j as f32 * ti.krok_y, ti.w, ti.h - 4.0 * m);
                r.prvky.push(obsah(p, ciel(x), DruhPrvku::Titul));
            }
        }
        r.vyska_obsahu = riadok_y + (ti.y - t.y) + 8.0 * ti.krok_y - r.obsah_od;
    }

    fn rozvrh_zoznam(&self, r: &mut Rozvrh, m: f32) {
        self.rozvrh_dni(r, m);
        let u = v(rz::USEK, m);
        let ri = v(rz::RIADOK, m);
        r.obsah_od = u.y;
        let (den_od, den_do) = (self.zaciatok_dna(self.den), self.zaciatok_dna(self.den) + DEN);
        let mut vsetky: Vec<&Relacia> = self
            .stanice
            .iter()
            .flat_map(|s| self.relacie(&s.kluc))
            .filter(|x| x.od < den_do && x.do_ > den_od)
            .collect();
        vsetky.sort_by(|a, b| a.od.cmp(&b.od).then_with(|| a.stanica.cmp(&b.stanica)));
        // úseky: dnes najprv skončené po hodinách, potom Práve beží a ďalšie hodiny; iný deň po hodinách
        let mut useky: Vec<(String, Vec<&Relacia>)> = Vec::new();
        let dnes = self.den == 0;
        let bezi: Vec<&Relacia> =
            if dnes { vsetky.iter().copied().filter(|x| x.bezi(self.teraz)).collect() } else { Vec::new() };
        for x in vsetky.iter().copied().filter(|x| x.od >= den_od && !(dnes && x.bezi(self.teraz))) {
            if dnes && x.od >= self.teraz && !bezi.is_empty() && !useky.iter().any(|u| u.0 == "Práve beží")
            {
                useky.push(("Práve beží".into(), bezi.clone()));
            }
            let hod = format!("{}:00", self.pasmo.hodina(x.od));
            match useky.last_mut() {
                Some(u) if u.0 == hod => u.1.push(x),
                _ => useky.push((hod, vec![x])),
            }
        }
        if !bezi.is_empty() && !useky.iter().any(|u| u.0 == "Práve beží") {
            useky.push(("Práve beží".into(), bezi));
        }
        if useky.is_empty() {
            r.ozdoby.push(Ozdoba::Oznam(
                Plocha::nova(u.x, u.y, u.w, 60.0 * m),
                "Program na tento deň ešte nie je.".into(),
            ));
        }
        let mut y = u.y;
        for (nazov, rel) in useky {
            r.ozdoby.push(Ozdoba::Nadpis(Plocha::nova(u.x, y, u.w, u.h), nazov));
            y += ri.y - u.y;
            for (j, x) in rel.iter().enumerate() {
                let p = Plocha::nova(
                    ri.x + (j % 2) as f32 * ri.krok_x,
                    y + (j / 2) as f32 * ri.krok_y,
                    ri.w,
                    ri.h,
                );
                r.prvky.push(obsah(p, ciel(x), DruhPrvku::Riadok));
            }
            y += rel.len().div_ceil(2) as f32 * ri.krok_y + 12.0 * m;
        }
        r.vyska_obsahu = y - r.obsah_od;
    }

    /// Stanice viditeľné v zobrazení (program sa načíta pre ne).
    fn viditelne_stanice(&self) -> Vec<String> {
        let m = self.m();
        let n = self.stanice.len();
        let (od, do_) = match self.zobrazenie {
            Zobrazenie::Teraz => {
                let k = v(rz::KARTA, m);
                let prvy = ((self.posun_y / k.krok_y).floor().max(0.0) as usize) * 3;
                (prvy, prvy + 3 * ((H / k.krok_y).ceil() as usize + 1))
            }
            Zobrazenie::Prehlad => {
                let ri = v(rz::RIADOK_STANICE, m);
                let posun = (self.posun_y - (v(rz::CASOVA_OS, m).y - v(rz::PLAGAT_PREHLAD, m).y)).max(0.0);
                let prvy = (posun / ri.krok_y).floor() as usize;
                (prvy, prvy + (H / ri.krok_y).ceil() as usize + 1)
            }
            Zobrazenie::Stlpce => {
                let st = v(rz::STANICA_STLPCA, m);
                let prvy = (self.posun_x / st.krok_x).floor().max(0.0) as usize;
                (prvy, prvy + (self.w() / st.krok_x).ceil() as usize + 1)
            }
            // zoznam, témy a jedálniček potrebujú všetky stanice – načítajú sa po dávkach (najviac 40)
            _ => (0, 40),
        };
        self.stanice[od.min(n)..do_.min(n)].iter().map(|s| s.kluc.clone()).collect()
    }

    // ------------------------------------------------------------------------------------ zameranie

    /// Po otvorení zobrazenia: Teraz relácia, ktorá beží na prvej stanici; inde prvá relácia (podľa času teraz).
    fn po_otvoreni(&mut self) {
        self.posun_y = 0.0;
        self.posun_x = 0.0;
        let r = self.rozvrh();
        let cielove =
            r.prvky.iter().filter(|p| matches!(p.ciel, Ciel::Relacia { .. }) && p.druh != DruhPrvku::Plagat);
        let prvy = match self.zobrazenie {
            Zobrazenie::Teraz => cielove.clone().find(|p| p.druh == DruhPrvku::KartaBezi),
            _ => cielove.clone().find(|p| match &p.ciel {
                Ciel::Relacia { stanica, od } => {
                    self.relacia(stanica, *od).is_some_and(|x| self.den != 0 || x.do_ > self.teraz)
                }
                _ => false,
            }),
        }
        .or_else(|| cielove.clone().next());
        self.zameranie = prvy.map_or(Ciel::Karta(self.zobrazenie), |p| p.ciel.clone());
        self.drz_v_obraze();
    }

    /// Poloha prvku na obrazovke (po posune).
    pub fn na_obrazovke(&self, p: &Prvok) -> Plocha {
        let mut q = p.p;
        if !p.pevny {
            q.y -= self.posun_y;
        }
        if p.vodorovne {
            q.x -= self.posun_x;
        }
        q
    }

    /// Posun, aby zameraný prvok bol celý vidno.
    fn drz_v_obraze(&mut self) {
        let r = self.rozvrh();
        let m = self.m();
        let dole = H - rz::OKRAJ * m - if self.oznacene.is_empty() { 0.0 } else { 70.0 * m };
        let Some(p) = r.prvky.iter().find(|p| p.ciel == self.zameranie) else { return };
        if !p.pevny {
            let viditelna = (dole - r.obsah_od).max(1.0);
            if p.p.y - self.posun_y < r.obsah_od {
                self.posun_y = p.p.y - r.obsah_od;
            } else if p.p.y + p.p.h - self.posun_y > dole {
                self.posun_y = p.p.y + p.p.h - dole;
            }
            if p.p.h > viditelna {
                self.posun_y = p.p.y - r.obsah_od;
            }
            self.posun_y = self.posun_y.max(0.0);
        }
        if p.vodorovne {
            let (lavy, pravy) = (r.stlpce_od, self.w() - rz::OKRAJ * m);
            if p.p.x - self.posun_x < lavy {
                self.posun_x = p.p.x - lavy;
            } else if p.p.x + p.p.w - self.posun_x > pravy {
                self.posun_x = p.p.x + p.p.w - pravy;
            }
            self.posun_x = self.posun_x.max(0.0);
        }
    }

    fn prepni_zobrazenie(&mut self, z: Zobrazenie) {
        self.zobrazenie = z;
        self.cas_od = self.zaciatok_okna();
        self.po_otvoreni();
    }

    /// Relácia zamerania.
    pub fn zamerana_relacia(&self) -> Option<&Relacia> {
        self.zameranie.relacia().and_then(|(s, od)| self.relacia(s, od))
    }

    /// Prehľad ◀ ▶: predošlá alebo ďalšia relácia tej istej stanice; za okrajom sa posunie čas.
    fn pohyb_prehladu(&mut self, smer: Smer) -> bool {
        let Some(r) = self.zamerana_relacia().cloned() else { return false };
        let rel = self.relacie(&r.stanica);
        let Some(i) = rel.iter().position(|x| x.od == r.od) else { return false };
        let j = match smer {
            Smer::Vlavo if i > 0 => i - 1,
            Smer::Vpravo if i + 1 < rel.len() => i + 1,
            _ => {
                // za okrajom programu stanice – posun času o hodinu
                self.cas_od += if smer == Smer::Vlavo { -3600 } else { 3600 };
                return true;
            }
        };
        let ciel_r = rel[j].clone();
        let okno = self.hodin() * 3600;
        if ciel_r.do_ <= self.cas_od || ciel_r.od >= self.cas_od + okno {
            // relácia mimo okna – posun tak, aby bola uprostred
            let stred = ciel_r.od + (ciel_r.do_ - ciel_r.od).min(okno) / 2;
            self.cas_od = stred - okno / 2;
            self.cas_od -= self.pasmo.miestny(self.cas_od).rem_euclid(900);
        }
        self.zameranie = ciel(&ciel_r);
        true
    }

    /// Kláves.
    pub fn kluc(&mut self, k: Kluc) -> OdozvaTvProgramu {
        let zmena = OdozvaTvProgramu { prikaz: None, prekresli: true };
        let had_hlasenie = self.hlasenie.take().is_some();
        if self.detail.is_some() {
            return self.kluc_detailu(k);
        }
        if matches!(
            k,
            Kluc::Hore
                | Kluc::Dole
                | Kluc::Vlavo
                | Kluc::Vpravo
                | Kluc::Ok
                | Kluc::StranaHore
                | Kluc::StranaDole
        ) {
            self.pohnute = true;
        }
        match k {
            Kluc::Znak(c @ '1'..='6') => {
                self.pohnute = true;
                if let Some(z) = Zobrazenie::z_cisla(c as u8 - b'0') {
                    self.prepni_zobrazenie(z);
                }
                zmena
            }
            Kluc::Cislica(n @ 1..=6) => {
                self.pohnute = true;
                if let Some(z) = Zobrazenie::z_cisla(n) {
                    self.prepni_zobrazenie(z);
                }
                zmena
            }
            Kluc::Znak('o' | 'O') => self.oznac_zamerane(),
            Kluc::Ok | Kluc::Znak(' ') => self.ok(),
            Kluc::Spat => {
                if matches!(self.zameranie, Ciel::Karta(_)) {
                    return OdozvaTvProgramu {
                        prikaz: Some(PrikazTvProgramu::Zavriet),
                        prekresli: had_hlasenie,
                    };
                }
                self.zameranie = Ciel::Karta(self.zobrazenie);
                zmena
            }
            Kluc::Hore | Kluc::Dole | Kluc::Vlavo | Kluc::Vpravo => {
                let smer = match k {
                    Kluc::Hore => Smer::Hore,
                    Kluc::Dole => Smer::Dole,
                    Kluc::Vlavo => Smer::Vlavo,
                    _ => Smer::Vpravo,
                };
                if self.posun(smer) || had_hlasenie { zmena } else { OdozvaTvProgramu::default() }
            }
            Kluc::StranaDole | Kluc::StranaHore => {
                let smer = if k == Kluc::StranaDole { Smer::Dole } else { Smer::Hore };
                let mut pohol = false;
                for _ in 0..6 {
                    pohol |= self.posun(smer);
                }
                if pohol { zmena } else { OdozvaTvProgramu::default() }
            }
            _ if had_hlasenie => zmena,
            _ => OdozvaTvProgramu::default(),
        }
    }

    /// Šípka: pohyb zamerania; `false` = nikam.
    fn posun(&mut self, smer: Smer) -> bool {
        if self.zameranie == Ciel::Lista {
            if smer == Smer::Hore {
                // späť na posledný viditeľný prvok obsahu
                let r = self.rozvrh();
                let dole = H - 100.0 * self.m();
                if let Some(p) = r.prvky.iter().rev().find(|p| !p.pevny && self.na_obrazovke(p).y < dole) {
                    self.zameranie = p.ciel.clone();
                    return true;
                }
            }
            return false;
        }
        if self.zobrazenie == Zobrazenie::Prehlad
            && matches!(smer, Smer::Vlavo | Smer::Vpravo)
            && self.zameranie.relacia().is_some()
            && self.pohyb_prehladu(smer)
        {
            self.drz_v_obraze();
            return true;
        }
        let r = self.rozvrh();
        let plochy: Vec<Plocha> = r.prvky.iter().map(|p| self.plocha_pohybu(p)).collect();
        let Some(z) = r.prvky.iter().position(|p| p.ciel == self.zameranie) else {
            // zameranie stratené (nový program) – prvá relácia alebo karta
            self.zameranie = r
                .prvky
                .iter()
                .find(|p| matches!(p.ciel, Ciel::Relacia { .. }))
                .map_or(Ciel::Karta(self.zobrazenie), |p| p.ciel.clone());
            return true;
        };
        match najblizsi(&plochy, z, smer) {
            Some(i) => {
                self.zameranie = r.prvky[i].ciel.clone();
                self.drz_v_obraze();
                true
            }
            None if smer == Smer::Dole && !self.oznacene.is_empty() => {
                self.zameranie = Ciel::Lista;
                true
            }
            None => false,
        }
    }

    /// Plocha na pohyb: pevné prvky v obraze, obsah v súradniciach obsahu posunutých pod pevnú časť (aby boli
    /// v priestore pod hlavičkou aj po posune).
    fn plocha_pohybu(&self, p: &Prvok) -> Plocha {
        if p.pevny {
            return p.p;
        }
        let mut q = p.p;
        if p.vodorovne {
            q.x -= self.posun_x;
        }
        q
    }

    fn ok(&mut self) -> OdozvaTvProgramu {
        let zmena = OdozvaTvProgramu { prikaz: None, prekresli: true };
        match self.zameranie.clone() {
            Ciel::Karta(z) => {
                if z != self.zobrazenie {
                    self.prepni_zobrazenie(z);
                }
                zmena
            }
            Ciel::Den(d) => {
                self.den = d;
                self.cas_od = self.zaciatok_okna();
                let z = self.zameranie.clone();
                self.po_otvoreni();
                self.zameranie = z;
                zmena
            }
            Ciel::Skok(i) => {
                self.cas_od = match i {
                    0 => {
                        self.den = 0;
                        self.teraz - self.pasmo.miestny(self.teraz).rem_euclid(3600)
                    }
                    1 => self.zaciatok_dna(self.den) - RANO + 20 * 3600,
                    _ => self.zaciatok_dna(self.den) - RANO + 22 * 3600,
                };
                zmena
            }
            Ciel::Hodiny(h) => {
                self.volby.hodin = if self.volby.hodin == h { 0 } else { h };
                self.cas_od = self.zaciatok_okna();
                zmena
            }
            Ciel::CastDna(i) => {
                let r = self.rozvrh();
                let ciel = r.ozdoby.iter().filter_map(|o| match o {
                    Ozdoba::CastDna(p, _) => Some(p.y),
                    _ => None,
                });
                if let Some(y) = ciel.clone().nth(i) {
                    self.posun_y = (y - r.obsah_od).max(0.0);
                    if let Some(p) = r.prvky.iter().find(|p| p.druh == DruhPrvku::Polozka && p.p.y >= y) {
                        self.zameranie = p.ciel.clone();
                    }
                }
                zmena
            }
            Ciel::Relacia { stanica, od } | Ciel::Plagat { stanica, od } => {
                let oznacit = self.relacia(&stanica, od).is_some_and(|r| {
                    self.stanica(&r.stanica)
                        .is_some_and(|s| dovod_oznacenia(r, s.archiv_dni, self.teraz).is_ok())
                });
                self.detail = Some(Detail { stanica, od, tlacidlo: usize::from(!oznacit) });
                zmena
            }
            Ciel::Lista => OdozvaTvProgramu { prikaz: Some(PrikazTvProgramu::Navrh), prekresli: true },
        }
    }

    /// Označí alebo odznačí reláciu (žlté / O); mimo relácie otvorí návrh.
    fn oznac_zamerane(&mut self) -> OdozvaTvProgramu {
        match self.zamerana_relacia().cloned() {
            Some(r) => self.prepni_oznacenie(&r),
            None => OdozvaTvProgramu { prikaz: Some(PrikazTvProgramu::Navrh), prekresli: true },
        }
    }

    /// Prepne označenie relácie (aj z detailu); nedá sa → hlásenie s dôvodom.
    pub fn prepni_oznacenie(&mut self, r: &Relacia) -> OdozvaTvProgramu {
        if self.oznacene.odznac(&r.stanica, r.od) {
            return OdozvaTvProgramu { prikaz: Some(PrikazTvProgramu::Oznacene), prekresli: true };
        }
        let s = self.stanica(&r.stanica).cloned();
        match s.as_ref().map_or(Err("Stanica už nie je v zozname.".to_string()), |s| {
            dovod_oznacenia(r, s.archiv_dni, self.teraz)
        }) {
            Ok(_) => {
                self.oznacene.oznac(OznacenaRelacia::z_relacie(r, s.as_ref().map(|s| s.meno.as_str())));
                OdozvaTvProgramu { prikaz: Some(PrikazTvProgramu::Oznacene), prekresli: true }
            }
            Err(d) => {
                self.hlasenie = Some(d);
                OdozvaTvProgramu { prikaz: None, prekresli: true }
            }
        }
    }

    /// Tlačidlá detailu: (text, označiť?) – Označiť / Zrušiť označenie (ak sa dá) a Zavrieť.
    pub(super) fn tlacidla_detailu(&self) -> Vec<(String, bool)> {
        let Some(d) = &self.detail else { return Vec::new() };
        let mut v = Vec::new();
        if let Some(r) = self.relacia(&d.stanica, d.od) {
            let dni = self.stanica(&r.stanica).map_or(0, |s| s.archiv_dni);
            if self.je_oznacena(r) {
                v.push(("Zrušiť označenie".to_string(), true));
            } else if let Ok(buduca) = dovod_oznacenia(r, dni, self.teraz) {
                let t = if buduca {
                    "Označiť – stiahne sa po odvysielaní"
                } else {
                    "Označiť na stiahnutie"
                };
                v.push((t.to_string(), true));
            }
        }
        v.push(("Zavrieť".to_string(), false));
        v
    }

    fn kluc_detailu(&mut self, k: Kluc) -> OdozvaTvProgramu {
        let zmena = OdozvaTvProgramu { prikaz: None, prekresli: true };
        let t = self.tlacidla_detailu();
        let Some(d) = self.detail.as_mut() else { return OdozvaTvProgramu::default() };
        match k {
            Kluc::Vlavo if d.tlacidlo > 0 => d.tlacidlo -= 1,
            Kluc::Vpravo if d.tlacidlo + 1 < t.len() => d.tlacidlo += 1,
            Kluc::Spat => self.detail = None,
            Kluc::Znak('o' | 'O') => return self.oznac_v_detaile(),
            Kluc::Ok | Kluc::Znak(' ') => {
                let i = d.tlacidlo.min(t.len().saturating_sub(1));
                if t.get(i).is_some_and(|x| x.1) {
                    return self.oznac_v_detaile();
                }
                self.detail = None;
            }
            _ => return OdozvaTvProgramu::default(),
        }
        zmena
    }

    fn oznac_v_detaile(&mut self) -> OdozvaTvProgramu {
        let Some(d) = &self.detail else { return OdozvaTvProgramu::default() };
        let Some(r) = self.relacia(&d.stanica, d.od).cloned() else { return OdozvaTvProgramu::default() };
        let o = self.prepni_oznacenie(&r);
        if let Some(d) = self.detail.as_mut() {
            d.tlacidlo = 0;
        }
        o
    }

    /// Myš: pohyb = zameranie, klik = OK (relácia → detail), koliesko = posun stránky.
    pub fn mys(&mut self, m: Mys) -> OdozvaTvProgramu {
        match m {
            Mys::Koliesko { riadky } => {
                let krok = 60.0 * self.m();
                let r = self.rozvrh();
                let najviac = (r.vyska_obsahu - (H - r.obsah_od) * 0.6).max(0.0);
                let novy = (self.posun_y + riadky as f32 * krok).clamp(0.0, najviac);
                let zmena = novy != self.posun_y;
                self.posun_y = novy;
                OdozvaTvProgramu { prikaz: None, prekresli: zmena }
            }
            Mys::Pohyb { x, y } | Mys::Stlacenie { x, y } => {
                let klik = matches!(m, Mys::Stlacenie { .. });
                if self.detail.is_some() {
                    if !klik {
                        return OdozvaTvProgramu::default();
                    }
                    return match self.tlacidlo_detailu_na(x, y) {
                        Some(i) => {
                            if let Some(d) = self.detail.as_mut() {
                                d.tlacidlo = i;
                            }
                            self.kluc_detailu(Kluc::Ok)
                        }
                        None if !self.okno_detailu().obsahuje(x, y) => {
                            self.detail = None;
                            OdozvaTvProgramu { prikaz: None, prekresli: true }
                        }
                        None => OdozvaTvProgramu::default(),
                    };
                }
                if self.lista().is_some_and(|l| l.obsahuje(x, y)) {
                    self.zameranie = Ciel::Lista;
                    if klik {
                        return self.ok();
                    }
                    return OdozvaTvProgramu { prikaz: None, prekresli: true };
                }
                let r = self.rozvrh();
                let Some(p) = r.prvky.iter().rev().find(|p| {
                    let q = self.na_obrazovke(p);
                    q.obsahuje(x, y) && (p.pevny || y >= r.obsah_od)
                }) else {
                    return OdozvaTvProgramu::default();
                };
                let novy = p.ciel.clone();
                let zmena = novy != self.zameranie;
                self.pohnute = true;
                self.zameranie = novy;
                if klik {
                    return self.ok();
                }
                OdozvaTvProgramu { prikaz: None, prekresli: zmena }
            }
            Mys::Pustenie { .. } => OdozvaTvProgramu::default(),
        }
    }

    /// Lišta označených (body obrazovky), kým je niečo označené.
    pub fn lista(&self) -> Option<Plocha> {
        (!self.oznacene.is_empty()).then(|| {
            let l = v(rz::LISTA, self.m());
            Plocha::nova(l.x, l.y.min(H - l.h - 16.0), l.w, l.h)
        })
    }

    /// Okno detailu (body obrazovky).
    pub fn okno_detailu(&self) -> Plocha {
        let o = v(rz::OKNO_DETAIL, self.m());
        Plocha::nova((self.w() - o.w) / 2.0, o.y.min((H - o.h).max(0.0) / 2.0), o.w, o.h.min(H))
    }

    /// Tlačidlá detailu (body obrazovky).
    pub fn tlacidla_detailu_plochy(&self) -> Vec<Plocha> {
        let m = self.m();
        let o = self.okno_detailu();
        let a = v(rz::AKCIE_DETAILU, m);
        let y = o.y + o.h - 26.0 * m - a.h;
        let mut x = o.x + 26.0 * m;
        self.tlacidla_detailu()
            .iter()
            .map(|(t, _)| {
                let w = (t.chars().count() as f32 * 8.2 + 28.0) * m;
                let p = Plocha::nova(x, y, w, a.h);
                x += w + 8.0 * m;
                p
            })
            .collect()
    }

    fn tlacidlo_detailu_na(&self, x: f32, y: f32) -> Option<usize> {
        self.tlacidla_detailu_plochy().iter().position(|p| p.obsahuje(x, y))
    }
}

fn ciel(r: &Relacia) -> Ciel {
    Ciel::Relacia { stanica: r.stanica.clone(), od: r.od }
}

fn pevny(p: Plocha, ciel: Ciel, druh: DruhPrvku) -> Prvok {
    Prvok { p, ciel, druh, pevny: true, vodorovne: false }
}

fn obsah(p: Plocha, ciel: Ciel, druh: DruhPrvku) -> Prvok {
    Prvok { p, ciel, druh, pevny: false, vodorovne: false }
}
