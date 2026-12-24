//! Domovská obrazovka TV (Domov): rozloženie prvkov, zameranie a odozva na udalosti.
//!
//! Dve usporiadania podľa stupnice TV: **mozaika dlaždíc (Mozaika)** pri menšom a bežnom písme (mierka do 1,2;
//! rozloženie ako v návrhu `varianty/domov_2.png`) a **po radoch** pri väčšom a najväčšom písme – hlavička (hodiny,
//! dátum, meniny, počasie) a skupiny Aplikácie, Pokračovať, Zdroje, Systém v mriežke so zalomením; obrazovka sa
//! posunie nadol, keď zameraný rad nie je celý v bezpečnej ploche.

use crate::navigacia::{self, Obdlznik, Smer};
use crate::s3::plagat::{Plagat, na_rozmer, rozmaz};
use crate::udalosti::{Akcia, DruhZdroja, Kluc, TitulDomova, UdajeDomova, Udalost};
use orchidea_vzhlad::ikony_aplikacii::Aplikacia;
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{
    self, Rez, StupnicaTv, TV_ZAMERANE_ZVACSENIE, TV_ZAMERANIE_HRUBKA, TV_ZAMERANIE_ODSTUP,
};
use orchidea_vzhlad::prvky_tv::{Obrazok, rez_hodin, rozstup_riadkov};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};

/// H36: počítadlo verzií obsahu Domova (údaje, stupnica) – kreslenie podľa nej vie, kedy uložené kusy obrazu neplatia.
static VERZIE: AtomicU64 = AtomicU64::new(1);

pub(crate) fn nova_verzia() -> u64 {
    VERZIE.fetch_add(1, Ordering::Relaxed)
}

/// Prvok Domova, na ktorý sa dá zamerať.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrvokDomova {
    Aplikacia(Aplikacia),
    PridatModul,
    Pocasie,
    /// **H394:** plagát `i` radu „Pokračovať v sledovaní“ (`UdajeDomova::pokracovanie`)
    Pokracovat(usize),
    /// **H394:** plagát `i` radu „Novo pridané“ – film alebo celý seriál (`UdajeDomova::novinky`)
    Novinka(usize),
    Zdroj(DruhZdroja),
    /// Nastavenia, Stav krabičky, Aktualizácie, Vypnúť
    System(Aplikacia),
}

impl PrvokDomova {
    /// **H394:** plagát Kinovne (Pokračovať v sledovaní, Novo pridané)?
    pub fn je_plagat(&self) -> bool {
        matches!(self, PrvokDomova::Pokracovat(_) | PrvokDomova::Novinka(_))
    }
}

/// **H394:** titul plagátu `p` v údajoch `u` (iný prvok alebo index mimo zoznamu → `None`).
pub fn titul(u: &UdajeDomova, p: PrvokDomova) -> Option<&TitulDomova> {
    match p {
        PrvokDomova::Pokracovat(i) => u.pokracovanie.get(i),
        PrvokDomova::Novinka(i) => u.novinky.get(i),
        _ => None,
    }
}

/// **H404 (vlastník 24. 12. 10:24–10:30, skúška na X96 pri písme Bežné: „zmenšiť ikony na 1/3 alebo 2/4 alebo na
/// polovicu a texty s názvom a 2 rady pod sebou“):** plagát na Domove najviac polovica plagátu mriežky Kinovne…
pub const POMER_PLAGATU: f32 = 0.5;
/// …a najmenej tretina (dolná hranica vlastníka – plagát ešte čitateľný z gauča na 3 m). Medzi nimi taký, aby sa
/// v paneli Mozaiky oba rady s nadpismi a názvami zmestili naraz ([`rady_mozaiky`]).
pub const NAJMENSI_POMER_PLAGATU: f32 = 1.0 / 3.0;

/// **H394:** nadpisy skupín plagátov – „Pokračovať v sledovaní“ ako rad Kinovne, „Novo pridané“ (filmy aj
/// seriály – vlastník 23. 12. 21:40).
pub const NADPIS_POKRACOVANIA: &str = "s3.domov.pokracovat";
pub const NADPIS_NOVINIEK: &str = "domov.novinky";

/// **H404:** rez názvu pod plagátom v Mozaike – ako pod plagátom v mriežke Kinovne (`StupnicaTv::nazov_karty`, pri
/// bežnom písme 16 bodov – do H404 popis 24). Vlastník 24. 12.: názvy „primerane menšie, približne polovica, ale
/// čitateľné“ – 16 bodov je najmenší názov, ktorý vlastník pri Kinovni schválil (H116, „zmenšiť o 1/3“); polovica
/// (12) by na 3 m čitateľná nebola. Po radoch (väčšie písmo) ostáva popis ([`RadPlagatov::rez_nazvu`]).
pub fn rez_nazvu(st: &StupnicaTv) -> Rez {
    st.nazov_karty()
}

/// **H404:** rez roku či dielu pod názvom v Mozaike – ako v Kinovni (`StupnicaTv::rok_karty`, pri bežnom písme 14
/// bodov).
pub fn rez_podnazvu(st: &StupnicaTv) -> Rez {
    st.rok_karty()
}

/// **H394:** miesto nad plagátom a pod ním pre zväčšenie pri zameraní a rámik zamerania.
fn rezerva_zamerania(kh: f32) -> f32 {
    kh * (TV_ZAMERANE_ZVACSENIE - 1.0) / 2.0 + TV_ZAMERANIE_ODSTUP + TV_ZAMERANIE_HRUBKA
}

/// **H394:** výška pod plagátom (od jeho spodnej hrany) po dolný ťah posledného textu – zameraný plagát má texty
/// o 8 bodov nižšie (`prvky_tv::karta_plagatu_v_stlpci`); `riadkov` riadkov názvu a podnázov (rok, diel). Bez
/// textov len zväčšenie a rámik. **H404:** názov rezom `n`, podnázov rezom `p` (do H404 oba popis).
pub fn vyska_pod_plagatom((n, p): (Rez, Rez), kh: f32, riadkov: u8, podnazov: bool) -> f32 {
    if riadkov == 0 {
        return rezerva_zamerania(kh);
    }
    let rs = rozstup_riadkov(n);
    let dole =
        if podnazov { rs - orchidea_pismo::DOLE * p.velkost } else { -orchidea_pismo::DOLE * n.velkost };
    28.0 + n.velkost + (riadkov - 1) as f32 * rs + dole
}

/// **H404:** plagát Domova šírky `kw` bodov pri reze názvu `nazov` – (šírka, výška, šírka stĺpca). Výška 3 : 2 ako
/// v Kinovni; stĺpec aspoň taký široký ako plagát a krátky názov (`nasobok` × veľkosť rezu názvu), aby sa pod
/// malým plagátom dal názov prečítať – v Mozaike jeden riadok názvu ([`STLPEC_MOZAIKY`]), po radoch dva
/// ([`STLPEC_RIADKOV`]).
fn karta_domova(kw: f32, nazov: Rez, nasobok: f32) -> (f32, f32, f32) {
    let kh = (kw * 1.5).floor();
    (kw, kh, kw.max((nasobok * nazov.velkost).round()))
}

/// **H404:** šírka stĺpca v Mozaike – 7 × rez názvu (asi 9 znakov v jednom riadku: „Ohnivá kr…“); pri bežnom písme
/// 112 bodov, celých plagátov v rade 8.
const STLPEC_MOZAIKY: f32 = 7.0;
/// **H404:** šírka stĺpca po radoch – 5 × rez názvu (dva riadky názvu).
const STLPEC_RIADKOV: f32 = 5.0;

/// **H404:** najväčšia a najmenšia šírka plagátu Domova (body) – polovica a tretina plagátu Kinovne.
fn hranice_plagatu(st: &StupnicaTv) -> (f32, f32) {
    let kw = crate::s3::kniznica::plagat_kinovne(st).0;
    ((kw * POMER_PLAGATU).floor(), (kw * NAJMENSI_POMER_PLAGATU).ceil())
}

/// **H394:** najširší nadpis `kluc` zo všetkých jazykov v reze `rez` – rozloženie nezávisí od jazyka.
fn sirka_nadpisu(kluc: &str, rez: Rez) -> f32 {
    let k = Kreslic::novy(1.0, 1.0, 1.0, 0);
    crate::texty::Jazyk::VSETKY
        .iter()
        .map(|j| k.sirka(crate::texty::text(*j, kluc), rez))
        .fold(0.0, f32::max)
        .ceil()
}

/// **H394 (vlastník 23. 12. 20:04 – „pekné maličké ikonky, veľkosť taká istá ako keď vojdem do Kinovny, takže ich
/// tam vojde dosť“):** rad malých plagátov Kinovne na Domove. Rad sa posúva po celých plagátoch (zameraný plagát je
/// vždy celý), ďalší plagát vykukuje spoza okraja – bez posuvníka (návrh Domova).
///
/// **H404 (vlastník 24. 12. 10:24–10:30 na X96 pri písme Bežné):** plagáty veľkosti Kinovne boli na Domove príliš
/// veľké a „Novo pridané“ za „Pokračovať v sledovaní“ v tom istom rade vpravo vlastník nenašiel. Preto **každá
/// skupina má vlastný rad s vlastným nadpisom a posunom** – v Mozaike dva rady pod sebou v paneli Pokračovať (hore
/// Pokračovať v sledovaní, pod ním Novo pridané – oba vidno naraz), po radoch (väčšie písmo) rad pod nadpisom
/// skupiny. Plagát najviac polovica plagátu Kinovne ([`POMER_PLAGATU`], najmenej tretina), názov a rok či diel pod
/// ním v Mozaike rezmi mriežky Kinovne ([`rez_nazvu`], [`rez_podnazvu`]), po radoch popisom.
#[derive(Debug, Clone, PartialEq)]
pub struct RadPlagatov {
    /// skupina radu: kľúč nadpisu (R9) a index prvej položky v `polozky` (H404: v každom rade práve jedna)
    pub skupiny: Vec<(&'static str, usize)>,
    /// položky radu v poradí (`Pokracovat`, `Novinka`)
    pub polozky: Vec<PrvokDomova>,
    /// ľavý okraj stĺpca položky na stránke pri posune 0 (body)
    pub x: Vec<f32>,
    /// horná hrana plagátov na stránke (po radoch pred posunom obrazovky nadol)
    pub y: f32,
    pub karta_w: f32,
    pub karta_h: f32,
    pub stlpec_w: f32,
    /// celé položky ležia medzi `od` a `po` (body); vykukujúca končí na `orez_po`
    pub od: f32,
    pub po: f32,
    pub orez_po: f32,
    /// riadky názvu pod plagátom (0–2) a podnázov (rok, označenie dielu)
    pub riadkov_nazvu: u8,
    pub podnazov: bool,
    /// **H404:** rez názvu a rez podnázvu – Mozaika rezy mriežky Kinovne ([`rez_nazvu`], [`rez_podnazvu`]), po
    /// radoch popis (väčšie písmo – väčšie texty ako do H404; menšie by na svetlom pozadí bez panela nemali kontrast
    /// veľkého textu)
    pub rez_nazvu: Rez,
    pub rez_podnazvu: Rez,
    /// Mozaika: nadpis radu nad jeho plagátmi (základná čiara, vľavo na `od`); po radoch `None` – nadpis má
    /// skupina Domova
    pub zaklad_nadpisov: Option<f32>,
    /// Mozaika: najširší nadpis radu zo všetkých jazykov (body); po radoch 0
    pub sirky_nadpisov: Vec<f32>,
    /// prvá viditeľná položka (posun radu po celých položkách)
    pub posun: usize,
    /// rad v `RozlozenieRiadkov::riadky` (po radoch), pri Mozaike 0
    pub rad: usize,
}

impl RadPlagatov {
    /// **H404:** rad skupiny `kluc` s položkami `prvky` od ľavého okraja `od`, plagát `karta` = (šírka, výška, šírka
    /// stĺpca) z [`karta_domova`], texty pod ním rezmi `rezy` (názov, podnázov); `nadpis` – Mozaika (nadpis radu
    /// nad plagátmi, jeho šírka pre skúšky).
    fn novy(
        (kluc, prvky): (&'static str, Vec<PrvokDomova>),
        (kw, kh, sw): (f32, f32, f32),
        rezy: (Rez, Rez),
        st: &StupnicaTv,
        od: f32,
        nadpis: bool,
    ) -> Self {
        let krok = sw + crate::s3::kniznica::medzera(st);
        let x: Vec<f32> = (0..prvky.len()).map(|i| od + i as f32 * krok).collect();
        RadPlagatov {
            skupiny: vec![(kluc, 0)],
            polozky: prvky,
            x,
            y: 0.0,
            karta_w: kw,
            karta_h: kh,
            stlpec_w: sw,
            od,
            po: od,
            orez_po: od,
            riadkov_nazvu: 2,
            podnazov: true,
            rez_nazvu: rezy.0,
            rez_podnazvu: rezy.1,
            zaklad_nadpisov: None,
            sirky_nadpisov: vec![if nadpis { sirka_nadpisu(kluc, st.text) } else { 0.0 }],
            posun: 0,
            rad: 0,
        }
    }

    /// Posun radu doľava (body) pri prvej viditeľnej položke `posun`.
    pub fn odsun(&self) -> f32 {
        self.x.get(self.posun).map_or(0.0, |x| x - self.x[0])
    }

    /// Ľavý okraj stĺpca položky `i` na stránke pri terajšom posune radu.
    pub fn stlpec_x(&self, i: usize) -> f32 {
        self.x[i] - self.odsun()
    }

    /// Plagát položky `i` (na stránke; stĺpec na celé body, plagát v jeho strede).
    pub fn karta(&self, i: usize) -> Obdlznik {
        let x = self.stlpec_x(i) + ((self.stlpec_w - self.karta_w) / 2.0).round();
        Obdlznik::novy(x, self.y, self.karta_w, self.karta_h)
    }

    /// Položka `i` je celá vo viditeľnej šírke (dá sa zamerať, má texty).
    pub fn cela(&self, i: usize) -> bool {
        let x = self.stlpec_x(i);
        i >= self.posun && x >= self.od - 0.5 && x + self.stlpec_w <= self.po + 0.5
    }

    /// Položka `i` sa kreslí – celá alebo vykukujúca spoza pravého okraja.
    pub fn kresli_sa(&self, i: usize) -> bool {
        i >= self.posun && self.stlpec_x(i) < self.orez_po
    }

    /// Najväčší posun, pri ktorom je posledná položka ešte celá (ďalej sa rad neposúva).
    fn najvacsi_posun(&self) -> usize {
        let Some(&posledny) = self.x.last() else { return 0 };
        (0..self.x.len())
            .find(|&p| posledny + self.stlpec_w - (self.x[p] - self.x[0]) <= self.po + 0.5)
            .unwrap_or(self.x.len() - 1)
    }

    /// Posun radu, pri ktorom je položka `i` celá – terajší, ak už je, inak najmenšia zmena (po celých položkách).
    fn posun_pre(&self, i: usize) -> usize {
        if self.cela(i) {
            return self.posun;
        }
        if i < self.posun || self.stlpec_x(i) < self.od {
            return i;
        }
        let treba = self.x[i] + self.stlpec_w - self.po + self.x[0] - 0.5;
        // H404: v rade je jedna skupina – nadpis stojí vľavo nad radom, plagáty sa pod ním len posúvajú (do H404
        // sa rad s dvoma skupinami posúval tak, aby pod nadpisom neostal zvyšok predošlej skupiny)
        (self.posun..=i).find(|&p| self.x[p] >= treba).unwrap_or(i)
    }

    /// Výška textov pod plagátom ([`vyska_pod_plagatom`]).
    pub fn vyska_pod(&self) -> f32 {
        vyska_pod_plagatom(
            (self.rez_nazvu, self.rez_podnazvu),
            self.karta_h,
            self.riadkov_nazvu,
            self.podnazov,
        )
    }

    /// Index položky `p` v rade.
    pub fn index(&self, p: PrvokDomova) -> Option<usize> {
        self.polozky.iter().position(|q| *q == p)
    }

    /// Kľúč radu pre jeho posun (prvá skupina).
    fn kluc(&self) -> &'static str {
        self.skupiny.first().map_or("", |s| s.0)
    }
}

const W: f32 = 1920.0;
const H: f32 = 1080.0;
/// Panely Mozaiky: Aplikácie, Dnes, Počasie, Pokračovať, Zdroje, Systém (`vzhlad::miery::panely_mozaiky`) –
/// H208: na hranici plochy akcie stupnice `st` (orezanie televízora).
pub fn panely(st: &StupnicaTv) -> [Obdlznik; 6] {
    miery::panely_mozaiky(st).map(|(x, y, w, h)| Obdlznik::novy(x, y, w, h))
}

/// **H208:** roh ozdoby Domova (výzdoba témy – `vzhlad::ozdoby::ozdoba_domova`): pravý horný roh panela
/// Aplikácie; ozdoby siahajú najviac 20 bodov nad roh (rozsah kreslenia 40) – pri malom okraji (televízor bez
/// orezania) je roh o 4 body nižšie, aby bola ozdoba celá v obraze s odstupom 8 bodov od okraja viditeľného obrazu
/// (nižšie nie – zasiahla by do ikony Živej TV pod ňou).
pub fn roh_ozdoby(st: &StupnicaTv) -> (f32, f32) {
    let ap = panely(st)[0];
    (ap.x + ap.w, ap.y.max(st.okraje.y as f32 + 28.0))
}

/// Veľkosť ikony aplikácie na Domove (body).
pub const IKONA_APLIKACIE: f32 = 128.0;

/// Ikona aplikácie č. `i` (0–7, dva rady po štyroch) v paneli Aplikácie a šírka jej bunky (pre popis). Rozostup
/// radov 100 bodov (pôvodne 88): pod menom sa zmestí podnázov „IPTV“ Živej TV aj na TV 43″ pri bežnom písme
/// (vlastník 9. 12., H161) bez dotyku rámika zameranej dlaždice pod ňou.
pub fn bunka_aplikacie(st: &StupnicaTv, i: usize) -> (Obdlznik, f32) {
    let ap = panely(st)[0];
    let bunka = (ap.w - 64.0) / 4.0;
    let (r, c) = (i / 4, i % 4);
    let x = ap.x + 32.0 + c as f32 * bunka + (bunka - IKONA_APLIKACIE) / 2.0;
    let y = ap.y + 92.0 + r as f32 * (IKONA_APLIKACIE + 100.0);
    (Obdlznik::novy(x, y, IKONA_APLIKACIE, IKONA_APLIKACIE), bunka)
}

/// **H409:** voľný okraj textov vnútri panela Mozaiky (body) – text nesmie siahať bližšie k okraju panela.
pub const OKRAJ_TEXTU_PANELA: f32 = 12.0;

/// **H409 (H404 na náhľade pri písme Väčšie: „Stav krabičky“ pod okrajom panela Aplikácie):** popis ikony
/// aplikácie č. `i` v Mozaike smie mať dva riadky, len keď je aj druhý riadok (pod zameranou ikonou – nižšie, aj
/// s dolnými ťahmi písma) v paneli Aplikácie s okrajom [`OKRAJ_TEXTU_PANELA`]; inak jeden riadok (kreslenie
/// skráti meno – `kreslenie::popis_aplikacie`).
pub fn dva_riadky_popisu(st: &StupnicaTv, i: usize) -> bool {
    let ap = panely(st)[0];
    let (o, _) = bunka_aplikacie(st, i);
    let rez = st.popis;
    let zakladna = orchidea_vzhlad::prvky_tv::zakladna_popisu(o.y, o.w, rez, true, 1);
    zakladna - orchidea_pismo::DOLE * rez.velkost <= ap.y + ap.h - OKRAJ_TEXTU_PANELA
}

/// **H394:** skupiny plagátov Kinovne z údajov – Pokračovať v sledovaní, Novo pridané (prázdne sa vynechajú).
fn skupiny_kinovne(u: &UdajeDomova) -> Vec<(&'static str, Vec<PrvokDomova>)> {
    [
        (NADPIS_POKRACOVANIA, (0..u.pokracovanie.len()).map(PrvokDomova::Pokracovat).collect::<Vec<_>>()),
        (NADPIS_NOVINIEK, (0..u.novinky.len()).map(PrvokDomova::Novinka).collect()),
    ]
    .into_iter()
    .filter(|(_, p)| !p.is_empty())
    .collect()
}

/// **H404:** medzera medzi dolným ťahom textov horného radu a nadpisom dolného radu v Mozaike (body pri mierke
/// rozloženia; `StupnicaTv::rozmer`).
const MEDZERA_RADOV: f32 = 16.0;

/// **H404:** dva rady v paneli `p` (Mozaika) pri plagáte výšky `kh` a textoch pod ním (`riadkov`, `podnazov`) –
/// pre každý rad (základná čiara nadpisu, horná hrana plagátov) a dolný ťah textov dolného radu. Nadpis rezom textu
/// 32 bodov pod hornou hranou panela (ako nadpisy ostatných panelov); plagát pod nadpisom tak, že sa zväčšenie
/// a rámik zamerania nedotknú dolného ťahu nadpisu; nadpis dolného radu [`MEDZERA_RADOV`] pod textami horného
/// (zameraného – texty o 8 bodov nižšie).
fn rady_v_paneli(
    st: &StupnicaTv,
    p: Obdlznik,
    kh: f32,
    riadkov: u8,
    podnazov: bool,
) -> ([(f32, f32); 2], f32) {
    let t = st.text.velkost;
    let pod_nadpisom = |zaklad: f32| (zaklad - orchidea_pismo::DOLE * t + 4.0 + rezerva_zamerania(kh)).ceil();
    let vyska = kh + vyska_pod_plagatom((rez_nazvu(st), rez_podnazvu(st)), kh, riadkov, podnazov);
    let z1 = p.y + 32.0 + t;
    let y1 = pod_nadpisom(z1);
    let z2 = y1 + vyska + st.rozmer(MEDZERA_RADOV) + t;
    let y2 = pod_nadpisom(z2);
    ([(z1, y1), (z2, y2)], y2 + vyska)
}

/// **H404:** plagát a texty pod ním v paneli Pokračovať (Mozaika) – (šírka plagátu, riadkov názvu, podnázov). Panel
/// má pevnú výšku a oba rady sa v ňom majú zmestiť naraz (vlastník 24. 12.): dva riadky názvu len pri plagáte na
/// polovicu Kinovne; inak jeden riadok názvu s rokom či dielom a plagát najväčší, aký sa zmestí (polovica až
/// tretina Kinovne); potom bez roku; nakoniec bez textov (veľké orezanie televízora).
fn plagat_mozaiky(st: &StupnicaTv, p: Obdlznik) -> (f32, u8, bool) {
    let (najviac, najmenej) = hranice_plagatu(st);
    let dno = p.y + p.h - 16.0;
    let zmesti = |kw: f32, n: u8, s: bool| {
        rady_v_paneli(st, p, karta_domova(kw, rez_nazvu(st), STLPEC_MOZAIKY).1, n, s).1 <= dno
    };
    if zmesti(najviac, 2, true) {
        return (najviac, 2, true);
    }
    let najvacsi = |n: u8, s: bool, od: f32| {
        let mut kw = najviac;
        while kw >= od.max(1.0) {
            if zmesti(kw, n, s) {
                return Some(kw);
            }
            kw -= 1.0;
        }
        None
    };
    for (n, s) in [(1, true), (1, false)] {
        if let Some(kw) = najvacsi(n, s, najmenej) {
            return (kw, n, s);
        }
    }
    (najvacsi(0, false, 1.0).unwrap_or(najmenej), 0, false)
}

/// **H404:** rady plagátov v paneli Pokračovať (Mozaika) – hore „Pokračovať v sledovaní“, pod ním „Novo pridané“,
/// každý s nadpisom nad plagátmi a vlastným posunom (pri Domov::rozloz). Prázdna skupina sa vynechá – druhá ostane
/// hore v tom istom (menšom) rozmere, aby sa plagáty pri zmene titulov nezväčšovali a nepreskakovali. Bez
/// rozpozeraných aj novo pridaných prázdny zoznam (panel ukáže len nadpis a výzvu).
pub fn rady_mozaiky(u: &UdajeDomova, st: &StupnicaTv) -> Vec<RadPlagatov> {
    let skupiny = skupiny_kinovne(u);
    if skupiny.is_empty() {
        return Vec::new();
    }
    let p = panely(st)[3];
    let (kw, n, s) = plagat_mozaiky(st, p);
    let karta = karta_domova(kw, rez_nazvu(st), STLPEC_MOZAIKY);
    let (polohy, _) = rady_v_paneli(st, p, karta.1, n, s);
    skupiny
        .into_iter()
        .zip(polohy)
        .map(|(skupina, (zaklad, y))| {
            let rezy = (rez_nazvu(st), rez_podnazvu(st));
            let mut r = RadPlagatov::novy(skupina, karta, rezy, st, p.x + 32.0, true);
            r.po = p.x + p.w - 32.0;
            r.orez_po = p.x + p.w - 12.0;
            r.zaklad_nadpisov = Some(zaklad);
            r.y = y;
            (r.riadkov_nazvu, r.podnazov) = (n, s);
            r
        })
        .collect()
}

/// Položka č. `i` (mriežka 2 × 2, ikona 44 bodov s popisom vpravo) v paneli `panel` (Zdroje, Systém).
/// Položka `i` v paneli (dva stĺpce, druhý `stlpec` bodov od prvého). Rozostup radov 60 bodov: rámik zameranej
/// položky (odstup a hrúbka) sa nedotkne položky pod ňou (vlastník 6. 12. na 02).
fn polozka_v_paneli(panel: Obdlznik, i: usize, stlpec: f32) -> Obdlznik {
    let (r, c) = (i / 2, i % 2);
    Obdlznik::novy(panel.x + 32.0 + c as f32 * stlpec, panel.y + 76.0 + r as f32 * 60.0, 260.0, 44.0)
}

/// Šírka rozsahu položky s popisom vpravo (Zdroje, Systém): ikona, popis a rámik pri zameraní – po susednú bunku.
pub const SIRKA_POLOZKY_VEDLA: f32 = 340.0;

/// **H409:** najväčšia šírka popisu položky s ikonou vľavo (Zdroje, Systém) `o` v paneli `panel`, keď v jej rade
/// vpravo začína ďalšia položka na `dalsia_x` (ľavý okraj ikony). Popis začína 14 bodov za ikonou; rámik zameranej
/// položky siaha 12 bodov za popis (`prvky_tv::polozka_vedla`). Platí najmenšie z: rozsah položky (H242 –
/// [`SIRKA_POLOZKY_VEDLA`] bez rámika), okraj panela s okrajom textu [`OKRAJ_TEXTU_PANELA`] (H404: „Stav krabičky“
/// pri písme Väčšie siahal za panel Systém) a rámik susednej položky (jej rámik začína 6 bodov pred ikonou; medzi
/// rámikmi 4 body).
pub fn sirka_popisu_vedla(panel: Obdlznik, o: Obdlznik, dalsia_x: Option<f32>) -> f32 {
    let zaciatok = o.x + o.h + 14.0;
    let rozsah = SIRKA_POLOZKY_VEDLA - 16.0 - o.h - 14.0 - 20.0;
    let do_panela = panel.x + panel.w - OKRAJ_TEXTU_PANELA - zaciatok;
    let po_susedu = dalsia_x.map_or(f32::INFINITY, |x| x - 6.0 - 4.0 - 12.0 - zaciatok);
    rozsah.min(do_panela).min(po_susedu).max(0.0)
}

/// Zdroj č. `i` z `DruhZdroja::VSETKY` v paneli Zdroje (USB zariadenie, Karta / Stiahnuté). Druhý stĺpec je ďalej
/// vpravo, aby sa rámik zameranej položky nedotkol susednej ikony (vlastník 6. 12. na 02).
pub fn polozka_zdroja(st: &StupnicaTv, i: usize) -> Obdlznik {
    polozka_v_paneli(panely(st)[4], i, 340.0)
}

/// Položky Systému: Nastavenia, Stav krabičky, Aktualizácie.
pub const POLOZKY_SYSTEMU: [Aplikacia; 3] =
    [Aplikacia::Nastavenia, Aplikacia::StavKrabicky, Aplikacia::Aktualizacie];

/// Položka Systému č. `i`.
pub fn polozka_systemu(st: &StupnicaTv, i: usize) -> Obdlznik {
    polozka_v_paneli(panely(st)[5], i, 292.0)
}

/// **H409:** najväčšia šírka popisu položky Systému č. `i` – v paneli a pred susednou položkou vpravo
/// ([`sirka_popisu_vedla`]); dlhší popis kreslenie skráti.
pub fn sirka_popisu_systemu(st: &StupnicaTv, i: usize) -> f32 {
    let dalsia = (i.is_multiple_of(2) && i + 1 < POLOZKY_SYSTEMU.len()).then(|| polozka_systemu(st, i + 1).x);
    sirka_popisu_vedla(panely(st)[5], polozka_systemu(st, i), dalsia)
}

/// **H409:** najväčšia šírka popisu zdroja č. `i` (USB zariadenie, Karta / Stiahnuté) – v paneli Zdroje a pred
/// susednou položkou vpravo ([`sirka_popisu_vedla`]).
pub fn sirka_popisu_zdroja(st: &StupnicaTv, i: usize) -> f32 {
    let dalsia =
        (i.is_multiple_of(2) && i + 1 < DruhZdroja::VSETKY.len()).then(|| polozka_zdroja(st, i + 1).x);
    sirka_popisu_vedla(panely(st)[4], polozka_zdroja(st, i), dalsia)
}

/// Vypnúť – samostatne vpravo hore v paneli Systém (ďaleko od Aktualizácií); obsah sa zarovná vpravo.
pub fn tlacidlo_vypnut(st: &StupnicaTv) -> Obdlznik {
    let sy = panely(st)[5];
    Obdlznik::novy(sy.x + sy.w - 32.0 - 200.0, sy.y + 26.0, 200.0, 40.0)
}

/// Prvky Domova a ich polohy pre údaje `u` (bežná veľkosť písma) a stupnicu `st` (H208: orezanie televízora);
/// **H394:** z radov plagátov `rady` len celé plagáty (vykukujúci sa nezameriava – rad sa posunie šípkou); H404:
/// v Mozaike dva rady pod sebou ([`rady_mozaiky`]).
pub fn rozlozenie(u: &UdajeDomova, st: &StupnicaTv, rady: &[RadPlagatov]) -> Vec<(PrvokDomova, Obdlznik)> {
    let mut v = Vec::new();
    // Aplikácie: 2 rady po 4 bunkách – najviac 6 aplikácií, potom „Všetky“ a „Pridať modul“
    let mut bunky: Vec<PrvokDomova> =
        u.aplikacie.iter().take(6).map(|a| PrvokDomova::Aplikacia(*a)).collect();
    bunky.push(PrvokDomova::Aplikacia(Aplikacia::VsetkyAplikacie));
    bunky.push(PrvokDomova::PridatModul);
    for (i, p) in bunky.into_iter().enumerate() {
        v.push((p, bunka_aplikacie(st, i).0));
    }
    v.push((PrvokDomova::Pocasie, panely(st)[2]));
    for r in rady {
        for (i, p) in r.polozky.iter().enumerate().filter(|(i, _)| r.cela(*i)) {
            v.push((*p, r.karta(i)));
        }
    }
    // Zdroje 2 + 1 (len pripojené sa dajú otvoriť – nepripojené sú tlmené a preskočia sa)
    for (i, d) in DruhZdroja::VSETKY.iter().enumerate() {
        if u.zdroje.iter().any(|(z, pripojeny)| z == d && *pripojeny) {
            v.push((PrvokDomova::Zdroj(*d), polozka_zdroja(st, i)));
        }
    }
    for (i, a) in POLOZKY_SYSTEMU.iter().enumerate() {
        v.push((PrvokDomova::System(*a), polozka_systemu(st, i)));
    }
    v.push((PrvokDomova::System(Aplikacia::Vypnut), tlacidlo_vypnut(st)));
    v
}

/// Usporiadanie Domova.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Usporiadanie {
    /// mozaika dlaždíc (menšie a bežné písmo)
    Mozaika,
    /// po radoch (väčšie a najväčšie písmo)
    Riadky,
}

/// Nad touto mierkou stupnice sa Domov usporiada po radoch.
pub const MIERKA_RIADKOV: f32 = 1.2;

/// **H208 (D1 kontroly H211):** najväčšie zvislé orezanie televízora (body), pri ktorom sa Mozaika ešte zmestí –
/// panely majú pevné výšky (Aplikácie 528, Dnes ~124 – H238, do H238 248 –, karty Pokračovať 300); pri väčšom (od 48 bodov) by karty
/// a položky vypadli z panelov, preto sa Domov usporiada po radoch (posúvajú sa – zmestia sa vždy). 32 bodov je
/// rovnaká rezerva ako do H208 (panely na 56 bodoch).
pub const OREZANIE_MOZAIKY: u16 = 32;

impl Usporiadanie {
    pub fn pre(st: &StupnicaTv) -> Usporiadanie {
        if st.mierka > MIERKA_RIADKOV || st.okraje.y > OREZANIE_MOZAIKY {
            Usporiadanie::Riadky
        } else {
            Usporiadanie::Mozaika
        }
    }
}

/// Rozloženie po radoch – polohy na celej „stránke“ (pred posunom obrazovky nadol), body 1920 × 1080.
#[derive(Debug, Clone, PartialEq)]
pub struct RozlozenieRiadkov {
    /// základné čiary hodín, dátumu, menín a riadku s obcou a zdrojom počasia
    pub zaklad_hodin: f32,
    pub zaklad_datumu: f32,
    pub zaklad_menin: f32,
    pub zaklad_zdroja: f32,
    /// blok počasia v hlavičke (prvok Počasie)
    pub pocasie: Obdlznik,
    /// nadpisy skupín: kľúč textu (R9), základná čiara, rad
    pub nadpisy: Vec<(&'static str, f32, usize)>,
    /// šírka bunky ikony (popis pod ikonou)
    pub bunka: f32,
    /// rady: horný a dolný okraj (s nadpisom a popismi; rad 0 = hlavička)
    pub riadky: Vec<(f32, f32)>,
    /// prvky na zameranie: prvok, poloha, rad
    pub prvky: Vec<(PrvokDomova, Obdlznik, usize)>,
    /// všetky zdroje vrátane nepripojených (kreslia sa tlmene): druh, poloha, rad
    pub zdroje: Vec<(DruhZdroja, Obdlznik, usize)>,
    /// **H394:** rady plagátov Kinovne (Pokračovať v sledovaní, Novo pridané) – každý pod nadpisom svojej
    /// skupiny, polohy na stránke
    pub plagaty: Vec<RadPlagatov>,
}

/// Stavba rozloženia po radoch – skupina s nadpisom a radmi prvkov pod sebou.
struct Stavba {
    st: StupnicaTv,
    nadpisy: Vec<(&'static str, f32, usize)>,
    riadky: Vec<(f32, f32)>,
    prvky: Vec<(PrvokDomova, Obdlznik, usize)>,
    zdroje: Vec<(DruhZdroja, Obdlznik, usize)>,
    y: f32,
}

impl Stavba {
    /// Skupina: nadpis nad prvým radom, rady prvkov (y v obdĺžnikoch sa doplní); `nad` a `pod` – miesto nad prvkom
    /// (zväčšenie pri zameraní) a pod ním (popisy, rámik). Vráti hornú hranu prvkov prvého radu (H394).
    fn skupina(
        &mut self,
        nadpis: &'static str,
        rady: Vec<Vec<(PrvokDomova, bool, Obdlznik)>>,
        nad: f32,
        pod: f32,
    ) -> f32 {
        let r = |b: f32| self.st.rozmer(b);
        let mut prvy = self.y;
        for (i, rad) in rady.into_iter().enumerate() {
            let cislo = self.riadky.len();
            let horny = self.y;
            if i == 0 {
                self.nadpisy.push((nadpis, self.y + self.st.text.velkost, cislo));
                self.y += self.st.text.velkost + r(28.0);
            }
            let iy = self.y + nad;
            if i == 0 {
                prvy = iy;
            }
            let mut vyska: f32 = 0.0;
            for (p, zameratelny, o) in rad {
                let o = Obdlznik::novy(o.x, iy, o.w, o.h);
                vyska = vyska.max(o.h);
                if let PrvokDomova::Zdroj(d) = p {
                    self.zdroje.push((d, o, cislo));
                }
                if zameratelny {
                    self.prvky.push((p, o, cislo));
                }
            }
            self.y = iy + vyska + pod;
            self.riadky.push((horny, self.y));
            self.y += r(32.0);
        }
        self.y += r(16.0);
        prvy
    }
}

/// Rozloženie po radoch pre údaje `u` a stupnicu `st`; **H394:** `posun(kľúč skupiny)` = prvá viditeľná položka
/// radu plagátov tej skupiny.
pub fn rozlozenie_riadkov(
    u: &UdajeDomova,
    st: &StupnicaTv,
    posun: &dyn Fn(&'static str) -> usize,
) -> RozlozenieRiadkov {
    let r = |b: f32| st.rozmer(b);
    let (xl, xp, yh) = (st.okraj_x(), W - st.okraj_x(), st.okraj_y());
    let hodiny = rez_hodin(st, 1.5);
    let zaklad_hodin = yh + r(8.0) + hodiny.velkost;
    let sirka_hodin = Kreslic::novy(1.0, 1.0, 1.0, 0).sirka_cisel("00:00", hodiny);
    let px = xl + sirka_hodin + r(48.0);
    let ph = (hodiny.velkost + r(16.0)).max(st.nadpis.velkost + st.popis.velkost + r(40.0));
    let pocasie = Obdlznik::novy(px, yh, xp - px, ph);
    let zaklad_datumu = (yh + ph).max(zaklad_hodin) + r(24.0) + st.text.velkost;
    let zaklad_menin = zaklad_datumu + r(16.0) + st.popis.velkost;
    let zaklad_zdroja = zaklad_menin + r(16.0) + st.popis.velkost;
    let mut z = Stavba {
        st: *st,
        nadpisy: Vec::new(),
        riadky: vec![(yh, zaklad_zdroja + r(12.0))],
        prvky: vec![(PrvokDomova::Pocasie, pocasie, 0)],
        zdroje: Vec::new(),
        y: zaklad_zdroja + r(12.0) + r(40.0),
    };
    let bunka = r(208.0);
    let v_rade = (((xp - xl) / bunka).floor() as usize).max(1);
    // Aplikácie: najviac 6, potom „Všetky“ a „Pridať modul“
    let mut aplikacie: Vec<(PrvokDomova, bool)> =
        u.aplikacie.iter().take(6).map(|a| (PrvokDomova::Aplikacia(*a), true)).collect();
    aplikacie.push((PrvokDomova::Aplikacia(Aplikacia::VsetkyAplikacie), true));
    aplikacie.push((PrvokDomova::PridatModul, true));
    let ikony = |polozky: &[(PrvokDomova, bool)], s: f32| -> Vec<Vec<(PrvokDomova, bool, Obdlznik)>> {
        polozky
            .chunks(v_rade)
            .map(|rad| {
                rad.iter()
                    .enumerate()
                    .map(|(c, (p, ok))| {
                        (*p, *ok, Obdlznik::novy(xl + c as f32 * bunka + (bunka - s) / 2.0, 0.0, s, s))
                    })
                    .collect()
            })
            .collect()
    };
    // pod ikonou dva riadky popisu (zameraná ikona má popis nižšie – pod rámikom)
    let popisy = 28.0 + 2.0 * st.popis.velkost + 12.0 + 0.4 * st.popis.velkost;
    z.skupina("domov.aplikacie", ikony(&aplikacie, r(144.0)), 8.0, popisy);
    // H394: Pokračovať v sledovaní a Novo pridané – každá skupina jeden rad malých plagátov (do H394 karty 16 : 9
    // Pokračovať, ktoré KLÍČ nikdy nenaplnil); rad sa posúva vodorovne, ďalší plagát vykukuje
    // H404 (vlastník 24. 12.): aj po radoch plagát na polovicu Kinovne ako v Mozaike – rad je nižší, menej
    // posúvania obrazovky, oba rady skôr naraz na obrazovke; s väčším písmom rastie (mierka) ako Kinovňa. Názov
    // a rok ostávajú rezom popisu – kto zvolil väčšie písmo, chce väčšie texty, a texty tu ležia priamo na pozadí
    // (bez panela; skúšky kontrastu). Výška tu nie je obmedzená – vždy dva riadky názvu a rok či diel.
    let mut plagaty = Vec::new();
    let karta = karta_domova(hranice_plagatu(st).0, st.popis, STLPEC_RIADKOV);
    for (kluc, prvky) in skupiny_kinovne(u) {
        let mut rp = RadPlagatov::novy((kluc, prvky), karta, (st.popis, st.popis), st, xl, false);
        rp.po = xp;
        rp.orez_po = W;
        rp.posun = posun(kluc).min(rp.najvacsi_posun());
        let rezerva = rezerva_zamerania(rp.karta_h) + 4.0;
        let pod = rp.vyska_pod() + 12.0;
        let rad: Vec<(PrvokDomova, bool, Obdlznik)> = (0..rp.polozky.len())
            .filter(|&i| rp.cela(i))
            .map(|i| (rp.polozky[i], true, rp.karta(i)))
            .collect();
        rp.rad = z.riadky.len();
        rp.y = z.skupina(kluc, vec![rad], rezerva, pod);
        plagaty.push(rp);
    }
    let zdroje: Vec<(PrvokDomova, bool)> = DruhZdroja::VSETKY
        .iter()
        .map(|d| (PrvokDomova::Zdroj(*d), u.zdroje.iter().any(|(q, p)| q == d && *p)))
        .collect();
    z.skupina("domov.zdroje", ikony(&zdroje, r(96.0)), 8.0, popisy);
    let mut system: Vec<(PrvokDomova, bool)> =
        POLOZKY_SYSTEMU.iter().map(|a| (PrvokDomova::System(*a), true)).collect();
    system.push((PrvokDomova::System(Aplikacia::Vypnut), true));
    z.skupina("domov.system", ikony(&system, r(96.0)), 8.0, popisy);
    let Stavba { nadpisy, riadky, prvky, zdroje, .. } = z;
    RozlozenieRiadkov {
        zaklad_hodin,
        zaklad_datumu,
        zaklad_menin,
        zaklad_zdroja,
        pocasie,
        nadpisy,
        bunka,
        riadky,
        prvky,
        zdroje,
        plagaty,
    }
}

/// Stav Domova: údaje, rozloženie a zameranie.
/// Vlastná dlaždica aplikácie: meno a ikona z karty vlastníka (`nastav_dlazdicu`).
#[derive(Debug, Clone)]
struct VlastnaDlazdica {
    aplikacia: Aplikacia,
    meno: Option<String>,
    ikona: Option<std::sync::Arc<orchidea_formaty::obraz::Obraz>>,
    /// pripravený štvorec (strana v obrazových bodoch, body) pre terajšie rozloženie
    stvorec: Option<(usize, Vec<u32>)>,
}

/// Poradie aplikácií na Domove: **LÝRA → server médií → doplnok vlastníka (S2) → Živá TV → Web** na začiatku,
/// ostatné v poradí od hostiteľa – jediné miesto je `vzhlad::ikony_aplikacii::PORADIE_DOMOVA` (vlastník 12. 12.
/// 11:07, H242 – nahrádza 9. 12. 14:42 H161; skôr LÝRA → server médií → doplnok, 6. 12., A 7455405194).
fn poradie_aplikacii(v: &mut Vec<Aplikacia>) {
    orchidea_vzhlad::ikony_aplikacii::zorad_pre_domov(v);
}

#[derive(Debug, Clone)]
pub struct Domov {
    udaje: UdajeDomova,
    /// vlastné mená a ikony dlaždíc (z karty vlastníka)
    dlazdice: Vec<VlastnaDlazdica>,
    stupnica: StupnicaTv,
    riadky: Option<RozlozenieRiadkov>,
    /// polohy na obrazovke (po posune nadol)
    prvky: Vec<(PrvokDomova, Obdlznik)>,
    /// polohy na stránke a číslo radu (pri Mozaike rad 0)
    strana: Vec<(Obdlznik, usize)>,
    posun: f32,
    zameranie: usize,
    /// otvorené okno „Vypnúť?“; `true` = zameraný Vypnúť (predvolene Zrušiť)
    potvrdenie: Option<bool>,
    /// H36: verzia obsahu – nová pri každej zmene údajov (okrem času, dátumu a počasia) alebo stupnice
    /// ([`Domov::verzia`]); verzia počasia zvlášť ([`Domov::verzia_pocasia`])
    verzia: u64,
    verzia_pocasia: u64,
    /// **H383:** počet dní predpovede v paneli Počasie (Nastavenia → Počasie → Počet dní: 3, 5 alebo 7)
    dni_pocasia: u8,
    /// **H394:** rady plagátov Kinovne v terajšom rozložení – jeden na skupinu (H404 aj v Mozaike; do H404 tam jeden)
    rady: Vec<RadPlagatov>,
    /// **H394:** posun radov plagátov (prvá viditeľná položka) podľa kľúča prvej skupiny radu
    posuny: Vec<(&'static str, usize)>,
    /// **H394:** plagáty titulov (id položky → obraz z pamäte plagátov hostiteľa); zamknuté rozmazané
    plagaty: BTreeMap<String, Plagat>,
    /// **H394:** plagáty pripravené na rozmer karty v obrazových bodoch (kreslenie ich len kopíruje)
    pripravene: RefCell<BTreeMap<String, Plagat>>,
    /// **H394:** plagáty, o ktoré už hostiteľ požiadal ([`Domov::chybajuce_plagaty`])
    ziadane: BTreeSet<String>,
    /// **H394:** počítadlo prijatých plagátov ([`Domov::verzia_plagatov`])
    verzia_plagatov: u64,
}

/// **H383:** povolené počty dní predpovede (Nastavenia → Počasie → Počet dní); prvý je predvolený.
pub const DNI_POCASIA: [u8; 3] = [3, 5, 7];

/// **H383:** počet dní z karty či voľby – len 3, 5 alebo 7, inak predvolené 3.
pub fn platne_dni_pocasia(n: u8) -> u8 {
    if DNI_POCASIA.contains(&n) { n } else { DNI_POCASIA[0] }
}

/// Rozsah ikony s popisom pod ňou (bunka `bunka`, rez popisu `popis`): zväčšenie pri zameraní, rámik, tieň zdvihnutej
/// ikony a dva riadky popisu (pod zameranou ikonou nižšie).
fn rozsah_ikony(o: Obdlznik, bunka: f32, popis: f32) -> Obdlznik {
    let x = o.x + o.w / 2.0 - bunka / 2.0 - 4.0;
    let h = 24.0 + o.w + 28.0 + 2.0 * popis + 12.0 + 0.4 * popis + 24.0;
    Obdlznik::novy(x, o.y - 24.0, bunka + 8.0, h)
}

impl Domov {
    /// Domov s údajmi `u` pri bežnom písme (referenčná stupnica); zameranie na prvom prvku (Mozaika – prvá
    /// aplikácia, po radoch Počasie v hlavičke). **H394:** plagáty Kinovne zameranie po štarte nikdy nedostanú.
    pub fn novy(u: UdajeDomova) -> Domov {
        Domov::so_stupnicou(u, StupnicaTv::REFERENCNA)
    }

    /// Domov so stupnicou TV `st` (z EDID a voľby „veľkosť písma“) – nad mierkou 1,2 usporiadanie po radoch.
    pub fn so_stupnicou(mut u: UdajeDomova, st: StupnicaTv) -> Domov {
        poradie_aplikacii(&mut u.aplikacie);
        let mut d = Domov {
            udaje: u,
            dlazdice: Vec::new(),
            stupnica: st,
            riadky: None,
            prvky: Vec::new(),
            strana: Vec::new(),
            posun: 0.0,
            zameranie: 0,
            potvrdenie: None,
            verzia: nova_verzia(),
            verzia_pocasia: nova_verzia(),
            dni_pocasia: DNI_POCASIA[0],
            rady: Vec::new(),
            posuny: Vec::new(),
            plagaty: BTreeMap::new(),
            pripravene: RefCell::new(BTreeMap::new()),
            ziadane: BTreeSet::new(),
            verzia_plagatov: 0,
        };
        d.rozloz(None);
        d
    }

    /// Nové rozloženie (údaje, stupnica); zameranie ostane na prvku `predtym`, ak ešte je.
    fn rozloz(&mut self, predtym: Option<PrvokDomova>) {
        self.rozloz_s(predtym, false);
    }

    /// **H394:** posun radu plagátov s kľúčom `kluc` (prvá viditeľná položka).
    fn posun_radu(&self, kluc: &str) -> usize {
        self.posuny.iter().find(|(k, _)| *k == kluc).map_or(0, |x| x.1)
    }

    fn nastav_posun_radu(&mut self, kluc: &'static str, posun: usize) {
        self.posuny.retain(|(k, _)| *k != kluc);
        if posun > 0 {
            self.posuny.push((kluc, posun));
        }
    }

    /// Nové rozloženie; **H394:** `zachovaj_posun` – obrazovka po radoch ostane posunutá ako doteraz (posun radu
    /// plagátov vodorovne nemení výšky radov). Plagát `predtym`, ktorý by po zmene údajov bol mimo viditeľnej šírky,
    /// rad posunie k sebe – zameranie ostane na ňom.
    fn rozloz_s(&mut self, predtym: Option<PrvokDomova>, zachovaj_posun: bool) {
        for _ in 0..2 {
            let polozky: Vec<(PrvokDomova, Obdlznik, usize)> = match Usporiadanie::pre(&self.stupnica) {
                Usporiadanie::Mozaika => {
                    self.riadky = None;
                    // H404: každý rad má vlastný posun (kľúč jeho skupiny)
                    let rady: Vec<RadPlagatov> = rady_mozaiky(&self.udaje, &self.stupnica)
                        .into_iter()
                        .map(|mut r| {
                            r.posun = self.posun_radu(r.kluc()).min(r.najvacsi_posun());
                            r
                        })
                        .collect();
                    let v = rozlozenie(&self.udaje, &self.stupnica, &rady)
                        .into_iter()
                        .map(|(p, o)| (p, o, 0))
                        .collect();
                    self.rady = rady;
                    v
                }
                Usporiadanie::Riadky => {
                    let posuny = self.posuny.clone();
                    let posun = |k: &'static str| posuny.iter().find(|(q, _)| *q == k).map_or(0, |x| x.1);
                    let r = rozlozenie_riadkov(&self.udaje, &self.stupnica, &posun);
                    let v = r.prvky.clone();
                    self.rady = r.plagaty.clone();
                    self.riadky = Some(r);
                    v
                }
            };
            // plagát mimo viditeľnej šírky (zmena údajov, stupnice) – rad k nemu, rozložiť znova
            let skryty = predtym.filter(|p| p.je_plagat()).and_then(|p| {
                let r = self.rady.iter().find(|r| r.index(p).is_some())?;
                let i = r.index(p)?;
                (!r.cela(i)).then(|| (r.kluc(), r.posun_pre(i)))
            });
            if let Some((kluc, posun)) = skryty {
                self.nastav_posun_radu(kluc, posun);
                continue;
            }
            self.strana = polozky.iter().map(|(_, o, r)| (*o, *r)).collect();
            self.prvky = polozky.iter().map(|(p, o, _)| (*p, *o)).collect();
            break;
        }
        // posuny radov, ktoré už nie sú, preč
        let kluce: Vec<&'static str> = self.rady.iter().map(|r| r.kluc()).collect();
        self.posuny.retain(|(k, _)| kluce.contains(k));
        for r in &self.rady {
            if r.posun != self.posun_radu(r.kluc()) {
                let (k, p) = (r.kluc(), r.posun);
                self.posuny.retain(|(q, _)| *q != k);
                if p > 0 {
                    self.posuny.push((k, p));
                }
            }
        }
        self.zameranie = predtym
            .and_then(|p| self.prvky.iter().position(|(q, _)| *q == p))
            .unwrap_or_else(|| self.predvolene());
        if !zachovaj_posun {
            self.posun = 0.0;
        }
        self.posun = self.posun_pre(self.zameranie);
        self.premietni();
        self.priprav_dlazdice();
    }

    /// Vlastné meno a ikona dlaždice aplikácie `a` z karty vlastníka (KLÍČ ich prečíta; do záznamu nejdú). `meno`
    /// sa očistí od riadiacich znakov a skráti (`dlazdica::NAJDLHSIE_MENO`); `ikona` = bajty PNG alebo JPEG
    /// ľubovoľnej veľkosti – nečitateľná ikona alebo `None` = naša ikona. Obe `None` = späť na naše meno a ikonu.
    pub fn nastav_dlazdicu(&mut self, a: Aplikacia, meno: Option<&str>, ikona: Option<&[u8]>) -> Akcia {
        let meno = meno.and_then(crate::dlazdica::ocisti_meno);
        let ikona = ikona.and_then(crate::dlazdica::nacitaj).map(std::sync::Arc::new);
        self.dlazdice.retain(|d| d.aplikacia != a);
        if meno.is_some() || ikona.is_some() {
            self.dlazdice.push(VlastnaDlazdica { aplikacia: a, meno, ikona, stvorec: None });
        }
        self.priprav_dlazdice();
        // H36: iné meno alebo ikona = nové kusy (uložené kusy so starou dlaždicou neplatia)
        self.verzia = nova_verzia();
        Akcia::Prekresli(Obdlznik::novy(0.0, 0.0, W, H))
    }

    /// Štvorce vlastných ikon pre rozmer dlaždíc v terajšom rozložení (2 × body, zameraná je o 5 % väčšia).
    fn priprav_dlazdice(&mut self) {
        for d in &mut self.dlazdice {
            let Some(ikona) = &d.ikona else { continue };
            let Some((_, o)) = self.prvky.iter().find(|(p, _)| *p == PrvokDomova::Aplikacia(d.aplikacia))
            else {
                continue;
            };
            let px = (o.w * miery::TV_ZAMERANE_ZVACSENIE * 2.0).ceil() as usize;
            if d.stvorec.as_ref().is_some_and(|(n, _)| *n == px) {
                continue;
            }
            d.stvorec = crate::dlazdica::stvorec(ikona, px).map(|b| (px, b));
        }
    }

    /// Meno dlaždice aplikácie `a` (vlastné z karty, inak z katalógu textov).
    pub fn meno_aplikacie(&self, j: crate::texty::Jazyk, a: Aplikacia) -> &str {
        self.vlastne_meno(a).unwrap_or_else(|| crate::texty::aplikacia(j, a))
    }

    /// Vlastné meno dlaždice `a` z karty vlastníka (kreslí sa v jednom riadku, dlhé sa skráti „…“).
    pub fn vlastne_meno(&self, a: Aplikacia) -> Option<&str> {
        self.dlazdice.iter().find(|d| d.aplikacia == a).and_then(|d| d.meno.as_deref())
    }

    /// Vlastný štvorec ikony dlaždice `a` (pripravený pre terajšie rozloženie).
    pub fn ikona_aplikacie(&self, a: Aplikacia) -> Option<orchidea_vzhlad::prvky_tv::Obrazok<'_>> {
        let d = self.dlazdice.iter().find(|d| d.aplikacia == a)?;
        let (n, body) = d.stvorec.as_ref()?;
        Some(orchidea_vzhlad::prvky_tv::Obrazok { body, w: *n, h: *n })
    }

    /// Posun obrazovky nadol pre zameranie `i`: terajší posun, keď je rad zameraného prvku celý v bezpečnej ploche;
    /// inak **len o toľko, aby bol celý viditeľný** (pri pohybe nadol rad dole, nahor rad hore) a nikdy za koniec
    /// obsahu – rady nad zameraným ostanú na obrazovke. (Skôr sa zameraný rad dával hore a pod ním ostávalo
    /// prázdne pozadie – vlastník 5. 12. na 05 pri písme Väčšie: „obrazovky bez grafiky, len modré pozadie“.)
    fn posun_pre(&self, i: usize) -> f32 {
        let Some(r) = &self.riadky else { return 0.0 };
        let (horny, dolny) = r.riadky[self.strana[i].1];
        let koniec = r.riadky.last().map_or(0.0, |x| x.1);
        let najviac = (koniec - (H - self.stupnica.okraj_y())).max(0.0);
        let mut p = self.posun;
        if dolny - p > H - self.stupnica.okraj_y() {
            p = dolny - (H - self.stupnica.okraj_y());
        }
        if horny - p < self.stupnica.okraj_y() {
            p = horny - self.stupnica.okraj_y();
        }
        p.clamp(0.0, najviac)
    }

    fn premietni(&mut self) {
        for (i, (o, _)) in self.strana.iter().enumerate() {
            self.prvky[i].1 = Obdlznik::novy(o.x, o.y - self.posun, o.w, o.h);
        }
    }

    /// Usporiadanie (Mozaika alebo po radoch).
    pub fn usporiadanie(&self) -> Usporiadanie {
        Usporiadanie::pre(&self.stupnica)
    }

    pub fn stupnica(&self) -> &StupnicaTv {
        &self.stupnica
    }

    /// Rozloženie po radoch (len pri väčšom písme).
    pub fn rozlozenie_riadkov(&self) -> Option<&RozlozenieRiadkov> {
        self.riadky.as_ref()
    }

    /// Posun obrazovky nadol (body; pri Mozaike 0).
    pub fn posun(&self) -> f32 {
        self.posun
    }

    /// Predvolený prvok (štart, kláves Domov): prvý prvok – Mozaika prvá aplikácia, po radoch Počasie v hlavičke.
    /// **H394:** nikdy plagát Kinovne (do H394 prvá karta Pokračovať, ktorú KLÍČ nikdy nenaplnil – zameranie po
    /// štarte ostáva tam, kde bolo; KLÍČ ho potom dá na dlaždicu S3 – H236).
    fn predvolene(&self) -> usize {
        self.prvky.iter().position(|(p, _)| !p.je_plagat()).unwrap_or(0)
    }

    /// **H394:** rady plagátov Kinovne v terajšom rozložení (kreslenie, skúšky).
    pub fn rady_plagatov(&self) -> &[RadPlagatov] {
        &self.rady
    }

    /// **H394:** rad a index položky plagátu `p` v ňom.
    pub fn plagat_v_rade(&self, p: PrvokDomova) -> Option<(usize, usize)> {
        self.rady.iter().enumerate().find_map(|(r, rad)| rad.index(p).map(|i| (r, i)))
    }

    /// **H394:** šírka plagátu Kinovne v bodoch (= mriežka Kinovne) – hostiteľ podľa nej žiada plagáty (× mierka).
    /// **H404:** Domov kreslí plagát menší ([`POMER_PLAGATU`]) a zmenší si ho sám raz ([`Self::s_plagatom`]); žiada
    /// sa ďalej šírka Kinovne – tá istá položka pamäte plagátov ako v Kinovni (Kinovňa po Domove nedostane malý
    /// plagát, ktorý by musela zväčšiť).
    pub fn sirka_plagatu(&self) -> f32 {
        crate::s3::kniznica::plagat_kinovne(&self.stupnica).0
    }

    /// **H394:** rozsah plagátu položky `i` radu `r` na obrazovke – zväčšenie, rámik, tieň zameraného a texty pod
    /// ním (aj zameraného – o 8 bodov nižšie).
    pub fn rozsah_plagatu(&self, r: usize, i: usize) -> Obdlznik {
        let rad = &self.rady[r];
        let o = rad.karta(i);
        let y = o.y - if self.riadky.is_some() { self.posun } else { 0.0 };
        let sx = rad.stlpec_x(i);
        let x0 = (sx - 8.0).min(o.x - 32.0);
        let x1 = (sx + rad.stlpec_w + 8.0).max(o.x + o.w + 32.0);
        let dno = (o.h + rad.vyska_pod() + 12.0).max(o.h + 32.0);
        Obdlznik::novy(x0, y - 32.0, x1 - x0, dno + 32.0)
    }

    /// **H394:** počítadlo prijatých plagátov – mení sa s každým plagátom (verzia obsahu nie); hostiteľ podľa neho
    /// vie, že obraz Domova v pamäti (kreslený, keď Domov nebol na obrazovke) nemá nový plagát.
    pub fn verzia_plagatov(&self) -> u64 {
        self.verzia_plagatov
    }

    /// **H394:** plagát titulu `id` (obraz od hostiteľa), ak je.
    pub fn plagat(&self, id: &str) -> Option<&Plagat> {
        self.plagaty.get(id)
    }

    /// **H394:** plagát titulu `id` pripravený na rozmer `w × h` obrazových bodov pre kreslenie `f` (pripraví sa raz,
    /// potom sa len kopíruje); bez plagátu `f(None)`.
    pub fn s_plagatom<R>(&self, id: &str, w: usize, h: usize, f: impl FnOnce(Option<Obrazok<'_>>) -> R) -> R {
        let Some(p) = self.plagaty.get(id) else { return f(None) };
        // plagát od služby má zvyčajne presne rozmer karty – bez kópie
        if (p.w, p.h) == (w, h) {
            return f(Some(p.obrazok()));
        }
        let mut pripravene = self.pripravene.borrow_mut();
        if pripravene.get(id).is_none_or(|q| (q.w, q.h) != (w, h)) {
            pripravene.insert(id.to_string(), na_rozmer(p, w, h));
        }
        f(pripravene.get(id).map(|p| p.obrazok()))
    }

    /// **H394:** obrazovka ukazuje titul `id` (celý alebo vykukujúci plagát) – oblasť na prekreslenie.
    fn oblast_titulu(&self, id: &str) -> Option<Obdlznik> {
        let mut oblast: Option<Obdlznik> = None;
        for (r, rad) in self.rady.iter().enumerate() {
            for (i, p) in rad.polozky.iter().enumerate() {
                if rad.kresli_sa(i) && titul(&self.udaje, *p).is_some_and(|t| t.id == id) {
                    let o = self.rozsah_plagatu(r, i);
                    oblast = Some(oblast.map_or(o, |a| a.spoj(&o)));
                }
            }
        }
        oblast
    }

    /// **H394:** plagát titulu `id` od hostiteľa (pamäť plagátov – RAM, karta, sieť cez existujúcu službu). Titul,
    /// ktorý Domov nemá, a obrázok na šírku (pozadie, nie plagát) sa ignorujú (`Akcia::Nic`); zamknutý titul sa
    /// rozmaže ako v Kinovni. Prekreslí sa len plagát, ak je na obrazovke.
    pub fn nastav_plagat(&mut self, id: &str, p: Plagat) -> Akcia {
        let titul = self.udaje.pokracovanie.iter().chain(&self.udaje.novinky).find(|t| t.id == id);
        let Some(zamknute) = titul.map(|t| t.zamknute) else { return Akcia::Nic };
        if p.w == 0 || p.h == 0 || p.w > p.h {
            return Akcia::Nic;
        }
        let mut p = if zamknute { rozmaz(&p) } else { p };
        // plagát je 0xRRGGBB (alfa zložená pri dekódovaní); horný bajt by skladanie z kusov (H36) bralo ako značku
        // nezapísaného bodu – pre istotu preč
        if p.body.iter().any(|b| b >> 24 != 0) {
            p.body.iter_mut().for_each(|b| *b &= 0xFF_FFFF);
        }
        self.ziadane.remove(id);
        self.pripravene.borrow_mut().remove(id);
        self.plagaty.insert(id.to_string(), p);
        self.verzia_plagatov += 1;
        // H36: verzia obsahu ostáva (ostatné uložené kusy platia) – kľúč kusu plagátu má aj to, či plagát je
        // (`kreslenie::kluc_kusu`); prekreslí sa len plagát
        self.oblast_titulu(id).map_or(Akcia::Nic, Akcia::Prekresli)
    }

    /// **H394:** chýbajúce plagáty (id titulov) – na obrazovke a najviac dva za pravým okrajom každého radu; každý len
    /// raz (do [`Self::zabudni_ziadosti_plagatov`]). Hostiteľ ich vezme z pamäte plagátov alebo vypýta.
    pub fn chybajuce_plagaty(&mut self) -> Vec<String> {
        let mut v = Vec::new();
        for rad in &self.rady {
            let mut za = 0;
            for (i, p) in rad.polozky.iter().enumerate().skip(rad.posun) {
                if !rad.kresli_sa(i) {
                    za += 1;
                    if za > 2 {
                        break;
                    }
                }
                let Some(t) = titul(&self.udaje, *p) else { continue };
                if !self.plagaty.contains_key(&t.id) && !self.ziadane.contains(&t.id) && !v.contains(&t.id) {
                    v.push(t.id.clone());
                }
            }
        }
        self.ziadane.extend(v.iter().cloned());
        v
    }

    /// **H394:** zabudne vypýtané plagáty – ďalšie [`Self::chybajuce_plagaty`] vráti všetky chýbajúce (služba
    /// plagátov zrušila čakajúce, napr. pri zatvorení Kinovne).
    pub fn zabudni_ziadosti_plagatov(&mut self) {
        self.ziadane.clear();
    }

    /// **H394:** nové rady Kinovne (rozpozerané, novo pridané) – pri vstupe na Domov a po filme (nie neustále). Rovnaké =
    /// `Akcia::Nic`; inak nové rozloženie (zameranie ostane na tom istom prvku, ak ešte je), plagáty titulov, ktoré
    /// už na Domove nie sú, preč, a celá obrazovka.
    pub fn nastav_kinovnu(&mut self, pokracovanie: Vec<TitulDomova>, novinky: Vec<TitulDomova>) -> Akcia {
        if pokracovanie == self.udaje.pokracovanie && novinky == self.udaje.novinky {
            return Akcia::Nic;
        }
        let predtym = self.zamerany();
        self.udaje.pokracovanie = pokracovanie;
        self.udaje.novinky = novinky;
        self.po_zmene_kinovne();
        self.verzia = nova_verzia();
        self.rozloz(Some(predtym));
        Akcia::Prekresli(Obdlznik::novy(0.0, 0.0, W, H))
    }

    /// **H394:** po zmene titulov – plagáty a žiadosti titulov, ktoré na Domove už nie sú, preč; plagát titulu, ktorý
    /// sa zamkol, sa rozmaže.
    fn po_zmene_kinovne(&mut self) {
        let tituly: BTreeMap<&str, bool> = self
            .udaje
            .pokracovanie
            .iter()
            .chain(&self.udaje.novinky)
            .map(|t| (t.id.as_str(), t.zamknute))
            .collect();
        self.plagaty.retain(|id, _| tituly.contains_key(id.as_str()));
        self.pripravene.borrow_mut().retain(|id, _| tituly.contains_key(id.as_str()));
        self.ziadane.retain(|id| tituly.contains_key(id.as_str()));
    }

    /// **H394:** šípka vľavo či vpravo na plagáte pri okraji radu, za ktorým je ďalší plagát – rad sa posunie (po
    /// celých plagátoch) a zameraný je ďalší plagát; inak `None` (pohyb podľa polohy ako doteraz). Prekreslí sa len
    /// rad (Mozaika panel, po radoch pás radu).
    fn posun_v_rade(&mut self, s: Smer) -> Option<Akcia> {
        let p = self.zamerany();
        let (r, i) = self.plagat_v_rade(p)?;
        let rad = &self.rady[r];
        let j = match s {
            Smer::Vpravo if i + 1 < rad.polozky.len() => i + 1,
            Smer::Vlavo if i > 0 => i - 1,
            _ => return None,
        };
        if rad.cela(j) {
            return None;
        }
        let (kluc, posun, ciel) = (rad.kluc(), rad.posun_pre(j), rad.polozky[j]);
        let pas = self.pas_radu(r);
        self.nastav_posun_radu(kluc, posun);
        self.rozloz_s(Some(ciel), true);
        Some(Akcia::Prekresli(pas))
    }

    /// **H394:** pás radu plagátov `r` na obrazovke – Mozaika celý panel Pokračovať, po radoch pás radu cez celú šírku.
    fn pas_radu(&self, r: usize) -> Obdlznik {
        match &self.riadky {
            None => panely(&self.stupnica)[3],
            Some(rr) => {
                let (h, d) = rr.riadky[self.rady[r].rad];
                Obdlznik::novy(0.0, h - self.posun - 16.0, W, d - h + 32.0)
            }
        }
    }

    /// **H404:** šípka ▲ či ▼ na plagáte, keď je nad ním či pod ním hneď ďalší rad plagátov (Mozaika: Pokračovať
    /// v sledovaní a Novo pridané pod sebou; po radoch rady idúce po sebe) – plagát toho radu, ktorého stred je
    /// najbližšie stredu zameraného (pri rovnosti ľavejší). Podľa polohy by sa z konca krátkeho radu dalo
    /// preskočiť do panela Systém vpravo. Inak `None` (pohyb podľa polohy – z horného radu nahor do Aplikácií).
    fn do_susedneho_radu(&self, s: Smer) -> Option<usize> {
        let (r, _) = self.plagat_v_rade(self.zamerany())?;
        let ciel = match s {
            Smer::Hore => r.checked_sub(1)?,
            Smer::Dole => r + 1,
            Smer::Vlavo | Smer::Vpravo => return None,
        };
        let rad = self.rady.get(ciel)?;
        // po radoch len rady hneď pod sebou (medzi nimi nie je iný rad Domova)
        if self.riadky.is_some() && rad.rad.abs_diff(self.rady[r].rad) != 1 {
            return None;
        }
        let stred = |o: &Obdlznik| o.x + o.w / 2.0;
        let x = stred(&self.prvky[self.zameranie].1);
        self.prvky
            .iter()
            .enumerate()
            .filter(|(_, (p, _))| rad.index(*p).is_some())
            .min_by(|a, b| (stred(&a.1.1) - x).abs().total_cmp(&(stred(&b.1.1) - x).abs()))
            .map(|(i, _)| i)
    }

    /// **H404:** ďalší prvok v smere `s` podľa polohy (`navigacia::dalsi`); ◀▶ z plagátu nikdy do iného radu
    /// plagátov (na konci radu ďalej podľa polohy – napr. do panela Zdroje či Systém), aby sa rady nemiešali.
    fn dalsi_bez_inych_radov(&self, obdlzniky: &[Obdlznik], s: Smer) -> Option<usize> {
        let vodorovne = matches!(s, Smer::Vlavo | Smer::Vpravo);
        let rad = self.plagat_v_rade(self.zamerany()).map(|(r, _)| r).filter(|_| vodorovne);
        let Some(r) = rad else { return navigacia::dalsi(obdlzniky, self.zameranie, s) };
        let kandidati: Vec<usize> = (0..obdlzniky.len())
            .filter(|&j| {
                j == self.zameranie || self.plagat_v_rade(self.prvky[j].0).is_none_or(|(q, _)| q == r)
            })
            .collect();
        let o: Vec<Obdlznik> = kandidati.iter().map(|&j| obdlzniky[j]).collect();
        let a = kandidati.iter().position(|&j| j == self.zameranie)?;
        navigacia::dalsi(&o, a, s).map(|k| kandidati[k])
    }

    /// Bez počasia (pozadie okna prvého spustenia Počasia).
    pub(crate) fn zrus_pocasie(&mut self) {
        self.udaje.pocasie = crate::udalosti::PocasieDomova::Bez;
        self.verzia_pocasia = nova_verzia();
    }

    /// H36: verzia obsahu – rovnaká, kým sa nezmenia údaje (okrem času, dátumu a počasia) ani stupnica; podľa nej
    /// kreslenie pozná, že uložené kusy obrazu ešte platia. Zameranie, posun a minúta ju nemenia.
    pub fn verzia(&self) -> u64 {
        self.verzia
    }

    /// H36: verzia počasia – mení sa len so zmenou počasia (rozloženie od počasia nezávisí).
    pub fn verzia_pocasia(&self) -> u64 {
        self.verzia_pocasia
    }

    /// **H383:** počet dní predpovede v paneli Počasie (3, 5 alebo 7).
    pub fn dni_pocasia(&self) -> u8 {
        self.dni_pocasia
    }

    /// **H383:** nastaví počet dní predpovede (iný ako 3, 5, 7 = 3); vráti, či sa zmenil – vtedy nová verzia
    /// počasia (uložené kusy panela Počasie neplatia).
    pub fn nastav_dni_pocasia(&mut self, n: u8) -> bool {
        let n = platne_dni_pocasia(n);
        if n == self.dni_pocasia {
            return false;
        }
        self.dni_pocasia = n;
        self.verzia_pocasia = nova_verzia();
        true
    }

    pub fn udaje(&self) -> &UdajeDomova {
        &self.udaje
    }

    /// Prvky a ich polohy (kreslenie, skúšky).
    pub fn prvky(&self) -> &[(PrvokDomova, Obdlznik)] {
        &self.prvky
    }

    /// Zameraný prvok.
    pub fn zamerany(&self) -> PrvokDomova {
        self.prvky[self.zameranie].0
    }

    /// Rozsah prvku `i` na obrazovke (body): všetko, čo prvok nakreslí – popis, zväčšenie pri zameraní, rámik, tieň.
    /// Z toho je oblasť `Akcia::Prekresli` aj výber prvkov pri kreslení výrezu (`kreslenie::oblast`).
    pub fn rozsah(&self, i: usize) -> Obdlznik {
        let (p, o) = self.prvky[i];
        let popis = self.stupnica.popis.velkost;
        let rozsir = |o: Obdlznik, d: f32| Obdlznik::novy(o.x - d, o.y - d, o.w + 2.0 * d, o.h + 2.0 * d);
        let riadky = self.riadky.as_ref();
        match (p, riadky) {
            (PrvokDomova::Pocasie, _) => rozsir(o, 24.0),
            // H394: plagát Kinovne – s textami pod ním
            (PrvokDomova::Pokracovat(_) | PrvokDomova::Novinka(_), _) => match self.plagat_v_rade(p) {
                Some((r, i)) => self.rozsah_plagatu(r, i),
                None => rozsir(o, 56.0),
            },
            // po radoch má každá ikona popis pod sebou
            (_, Some(r)) => rozsah_ikony(o, r.bunka, popis),
            (PrvokDomova::Aplikacia(_) | PrvokDomova::PridatModul, None) => {
                rozsah_ikony(o, bunka_aplikacie(&self.stupnica, 0).1, popis)
            }
            // Vypnúť – obsah zarovnaný vpravo, dlhší preklad siaha doľava
            // H394 (CI 24. 12.): rámik zamerania siaha až po koniec textu + 12 a jeho okraj ďalšie body – vpravo 16
            // chýbali 4 stĺpce (188 bodov starého obrazu pri zameraní Vypnúť), preto vpravo 32
            (PrvokDomova::System(Aplikacia::Vypnut), None) => {
                Obdlznik::novy(o.x - 140.0, o.y - 16.0, o.w + 172.0, o.h + 32.0)
            }
            // ikona s popisom vpravo (Zdroje, Systém) – po susednú bunku a rámik okolo popisu
            (PrvokDomova::Zdroj(_) | PrvokDomova::System(_), None) => {
                Obdlznik::novy(o.x - 16.0, o.y - 16.0, SIRKA_POLOZKY_VEDLA, o.h + 32.0)
            }
        }
    }

    /// Zameria prvok `p` (napr. po návrate z aplikácie na jej ikonu); `Akcia::Nic`, ak na Domove nie je.
    pub fn zamer(&mut self, p: PrvokDomova) -> Akcia {
        match self.prvky.iter().position(|(q, _)| *q == p) {
            Some(i) => self.zamer_index(i),
            None => Akcia::Nic,
        }
    }

    fn zamer_index(&mut self, i: usize) -> Akcia {
        if i == self.zameranie {
            return Akcia::Nic;
        }
        let posun = self.posun_pre(i);
        if posun != self.posun {
            // obrazovka sa posunie – prekreslí sa celá
            self.zameranie = i;
            self.posun = posun;
            self.premietni();
            return Akcia::Prekresli(Obdlznik::novy(0.0, 0.0, W, H));
        }
        let oblast = self.rozsah(self.zameranie).spoj(&self.rozsah(i));
        self.zameranie = i;
        Akcia::Prekresli(oblast)
    }

    /// Odozva na udalosť – čo prekresliť alebo čo má systém urobiť.
    pub fn udalost(&mut self, u: Udalost) -> Akcia {
        match u {
            Udalost::Kluc(k) => self.kluc(k),
            Udalost::Minuta(cas, datum) => {
                if cas == self.udaje.cas && datum == self.udaje.datum {
                    return Akcia::Nic;
                }
                // H247: nová hodina – Počasie (H238) ukazuje najbližšie hodiny od terajšej, prekreslí sa s Dnes
                let nova_hodina = (cas.hodina, datum) != (self.udaje.cas.hodina, self.udaje.datum);
                self.udaje.cas = cas;
                self.udaje.datum = datum;
                let hodiny = self.udaje.pocasie.udaje().is_some_and(|p| !p.hodiny.is_empty());
                let pocasie = self.prvky.iter().position(|(p, _)| *p == PrvokDomova::Pocasie);
                match &self.riadky {
                    None => match pocasie.filter(|_| nova_hodina && hodiny) {
                        Some(i) => Akcia::Prekresli(panely(&self.stupnica)[1].spoj(&self.rozsah(i))),
                        None => Akcia::Prekresli(panely(&self.stupnica)[1]),
                    },
                    // po radoch: hlavička, len keď je na obrazovke
                    Some(r) if self.posun == 0.0 => {
                        Akcia::Prekresli(Obdlznik::novy(0.0, 0.0, W, r.riadky[0].1))
                    }
                    Some(_) => Akcia::Nic,
                }
            }
            Udalost::Udaje(mut nove) => {
                poradie_aplikacii(&mut nove.aplikacie);
                if *nove == self.udaje {
                    return Akcia::Nic;
                }
                let predtym = self.zamerany();
                // H36: čo sa zmenilo – čas a dátum majú kusy obrazu v kľúči, počasie má vlastnú verziu
                let mut nove = nove;
                let pocasie_ine = nove.pocasie != self.udaje.pocasie;
                // H62 (A, 7. 12. 2026): porovnanie bez času, dátumu a počasia – nové údaje dočasne s nimi zo starých
                // (výmena medzi novými a starými dávala obom stranám skrížené hodnoty, takže každá iná minúta alebo
                // nové počasie zmenili verziu a zahodili všetky uložené kusy)
                let (cas, datum) = (nove.cas, nove.datum);
                (nove.cas, nove.datum) = (self.udaje.cas, self.udaje.datum);
                let pocasie = std::mem::replace(&mut nove.pocasie, self.udaje.pocasie.clone());
                let ostatne_ine = *nove != self.udaje;
                (nove.cas, nove.datum, nove.pocasie) = (cas, datum, pocasie);
                if ostatne_ine {
                    self.verzia = nova_verzia();
                }
                if pocasie_ine {
                    self.verzia_pocasia = nova_verzia();
                }
                let ina_kinovna =
                    nove.pokracovanie != self.udaje.pokracovanie || nove.novinky != self.udaje.novinky;
                self.udaje = *nove;
                if ina_kinovna {
                    self.po_zmene_kinovne();
                }
                self.rozloz(Some(predtym));
                Akcia::Prekresli(Obdlznik::novy(0.0, 0.0, W, H))
            }
            Udalost::Obrazovka(st) => {
                if st == self.stupnica {
                    return Akcia::Nic;
                }
                let predtym = self.zamerany();
                self.stupnica = st;
                self.verzia = nova_verzia();
                self.rozloz(Some(predtym));
                Akcia::Prekresli(Obdlznik::novy(0.0, 0.0, W, H))
            }
        }
    }

    /// Otvorené okno „Vypnúť?“ – `Some(true)`, keď je zameraný Vypnúť.
    pub fn potvrdenie_vypnutia(&self) -> Option<bool> {
        self.potvrdenie
    }

    fn kluc(&mut self, k: Kluc) -> Akcia {
        // okno „Vypnúť?“: vľavo a vpravo medzi Vypnúť a Zrušiť, OK, Späť alebo Domov zavrie
        if let Some(ano) = self.potvrdenie {
            let cela = Akcia::Prekresli(Obdlznik::novy(0.0, 0.0, W, H));
            return match k {
                Kluc::Vlavo | Kluc::Vpravo => {
                    self.potvrdenie = Some(!ano);
                    cela
                }
                Kluc::Ok => {
                    self.potvrdenie = None;
                    if ano { Akcia::Vypnut } else { cela }
                }
                Kluc::Spat | Kluc::Domov => {
                    self.potvrdenie = None;
                    cela
                }
                _ => Akcia::Nic,
            };
        }
        let obdlzniky: Vec<Obdlznik> = self.prvky.iter().map(|(_, o)| *o).collect();
        let smer = match k {
            Kluc::Hore => Some(Smer::Hore),
            Kluc::Dole => Some(Smer::Dole),
            Kluc::Vlavo => Some(Smer::Vlavo),
            Kluc::Vpravo => Some(Smer::Vpravo),
            _ => None,
        };
        if let Some(s) = smer {
            // H394: na okraji radu plagátov s ďalším plagátom za ním sa rad posunie
            if let Some(a) = self.posun_v_rade(s) {
                return a;
            }
            // H404: ▲▼ z plagátu do susedného radu plagátov (Mozaika: dva rady pod sebou)
            if let Some(i) = self.do_susedneho_radu(s) {
                return self.zamer_index(i);
            }
            return match self.dalsi_bez_inych_radov(&obdlzniky, s) {
                Some(i) => self.zamer_index(i),
                None => Akcia::Nic,
            };
        }
        match k {
            Kluc::Ok => match self.zamerany() {
                PrvokDomova::Aplikacia(Aplikacia::VsetkyAplikacie) => Akcia::VsetkyAplikacie,
                PrvokDomova::Aplikacia(a) => Akcia::Spusti(a),
                PrvokDomova::PridatModul => Akcia::PridatModul,
                PrvokDomova::Pocasie => Akcia::Pocasie,
                PrvokDomova::Pokracovat(i) => Akcia::Pokracuj(i),
                PrvokDomova::Novinka(i) => Akcia::OtvorNovinku(i),
                PrvokDomova::Zdroj(d) => Akcia::OtvorZdroj(d),
                PrvokDomova::System(Aplikacia::Vypnut) => {
                    self.potvrdenie = Some(false);
                    Akcia::Prekresli(Obdlznik::novy(0.0, 0.0, W, H))
                }
                PrvokDomova::System(a) => Akcia::Spusti(a),
            },
            Kluc::Domov => {
                // H394: rady plagátov späť na začiatok (Domov = od začiatku)
                if !self.posuny.is_empty() {
                    self.posuny.clear();
                    self.rozloz_s(None, false);
                    return Akcia::Prekresli(Obdlznik::novy(0.0, 0.0, W, H));
                }
                let p = self.predvolene();
                self.zamer_index(p)
            }
            _ => Akcia::Nic,
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::udalosti::{Cas, Datum, Meniny};

    /// H394: vymyslený titul Kinovne
    fn t(id: &str, n: &str, priebeh: Option<f32>) -> TitulDomova {
        TitulDomova {
            id: id.into(),
            nazov: n.into(),
            podnazov: Some("2024".into()),
            priebeh,
            zamknute: false,
            dostupne: true,
        }
    }

    fn udaje() -> UdajeDomova {
        UdajeDomova {
            cas: Cas { hodina: 20, minuta: 45 },
            datum: Datum { rok: 2026, mesiac: 11, den: 30, den_v_tyzdni: 1 },
            meniny: vec![Meniny { krajina: "SK".into(), mena: vec!["Ondrej".into(), "Andrej".into()] }],
            pocasie: crate::udalosti::PocasieDomova::Bez,
            pokracovanie: vec![
                t("p1", "Svetlo nad jazerom", Some(0.5)),
                t("p2", "Mestá v daždi", Some(0.3)),
                t("p3", "Polárna noc", Some(0.8)),
            ],
            novinky: (1..=12).map(|i| t(&format!("n{i}"), &format!("Novinka {i}"), None)).collect(),
            zdroje: DruhZdroja::VSETKY.iter().map(|d| (*d, true)).collect(),
            aplikacie: vec![
                Aplikacia::Lyra,
                Aplikacia::ZivaTv,
                Aplikacia::Fotografie,
                Aplikacia::MedialnyServer,
                Aplikacia::WebovyPrehliadac,
                Aplikacia::Subory,
            ],
        }
    }

    fn index(d: &Domov, p: PrvokDomova) -> usize {
        d.prvky().iter().position(|(q, _)| *q == p).unwrap()
    }

    fn stlac(d: &mut Domov, k: Kluc) -> Akcia {
        d.udalost(Udalost::Kluc(k))
    }

    #[test]
    fn kazdy_prvok_je_dosiahnutelny_sipkami() {
        use orchidea_vzhlad::miery::{MeraniaObrazovky, VelkostPisma};
        for v in VelkostPisma::VSETKY {
            let d = Domov::so_stupnicou(udaje(), StupnicaTv::pre(&MeraniaObrazovky::z_edid(111, 62, v)));
            let o: Vec<Obdlznik> = d.prvky().iter().map(|(_, o)| *o).collect();
            let mut videny = vec![false; o.len()];
            let mut front = vec![d.zameranie];
            videny[d.zameranie] = true;
            while let Some(i) = front.pop() {
                for s in [Smer::Hore, Smer::Dole, Smer::Vlavo, Smer::Vpravo] {
                    if let Some(j) = navigacia::dalsi(&o, i, s)
                        && !videny[j]
                    {
                        videny[j] = true;
                        front.push(j);
                    }
                }
            }
            let nedosiahnute: Vec<_> =
                d.prvky().iter().zip(&videny).filter(|(_, v)| !**v).map(|(p, _)| p.0).collect();
            assert!(nedosiahnute.is_empty(), "{}: nedosiahnuteľné: {nedosiahnute:?}", v.text());
        }
    }

    #[test]
    fn po_radoch_kazdy_prvok_dosiahnutelny_a_posun_obrazovky() {
        use orchidea_vzhlad::miery::{MeraniaObrazovky, VelkostPisma};
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(111, 62, VelkostPisma::Najvacsie));
        let mut d = Domov::so_stupnicou(udaje(), st);
        assert_eq!(d.usporiadanie(), Usporiadanie::Riadky);
        // H394: zameranie po štarte na Počasí v hlavičke (nie na plagáte); prvý plagát – jeho rad je celý na obrazovke
        assert_eq!(d.zamerany(), PrvokDomova::Pocasie);
        d.zamer(PrvokDomova::Pokracovat(0));
        let o = d.prvky()[d.zameranie].1;
        assert!(o.y >= st.okraj_y() && o.y + o.h <= H - st.okraj_y(), "{o:?}");
        d.zamer(PrvokDomova::Pocasie);
        assert_eq!(d.posun(), 0.0);
        // šípkou nadol sa dá prejsť až na Vypnúť; obrazovka sa cestou posunie a zameraný prvok je vždy celý viditeľný
        let mut videne = vec![d.zamerany()];
        for _ in 0..40 {
            let a = stlac(&mut d, Kluc::Dole);
            let o = d.prvky()[d.zameranie].1;
            assert!(o.y >= st.okraj_y() && o.y + o.h <= H - st.okraj_y(), "{:?} {o:?}", d.zamerany());
            if a == Akcia::Nic {
                break;
            }
            videne.push(d.zamerany());
        }
        assert!(d.posun() > 0.0, "obrazovka sa neposunula");
        assert!(videne.iter().any(|p| matches!(p, PrvokDomova::System(_))), "{videne:?}");
        // nahor späť na Počasie v hlavičke – posun 0
        for _ in 0..40 {
            if stlac(&mut d, Kluc::Hore) == Akcia::Nic {
                break;
            }
        }
        assert_eq!(d.zamerany(), PrvokDomova::Pocasie);
        assert_eq!(d.posun(), 0.0);
        // zmena stupnice na bežné písmo – Mozaika, zameranie ostane
        d.zamer(PrvokDomova::Aplikacia(Aplikacia::Fotografie));
        assert!(matches!(d.udalost(Udalost::Obrazovka(StupnicaTv::REFERENCNA)), Akcia::Prekresli(_)));
        assert_eq!(d.usporiadanie(), Usporiadanie::Mozaika);
        assert_eq!(d.zamerany(), PrvokDomova::Aplikacia(Aplikacia::Fotografie));
    }

    #[test]
    fn pohyb_zamerania_podla_rozlozenia() {
        let mut d = Domov::novy(udaje());
        // H394: po štarte prvá aplikácia (nie plagát Kinovne)
        assert_eq!(d.zamerany(), PrvokDomova::Aplikacia(Aplikacia::Lyra));
        // z plagátu hore do Aplikácií, potom doprava v rade
        d.zamer(PrvokDomova::Pokracovat(0));
        stlac(&mut d, Kluc::Hore);
        assert!(matches!(d.zamerany(), PrvokDomova::Aplikacia(_) | PrvokDomova::PridatModul));
        // poradie LÝRA → server médií → … (rozhodnutie vlastníka 6. 12.)
        d.zameranie = index(&d, PrvokDomova::Aplikacia(Aplikacia::Lyra));
        stlac(&mut d, Kluc::Vpravo);
        assert_eq!(d.zamerany(), PrvokDomova::Aplikacia(Aplikacia::MedialnyServer));
        stlac(&mut d, Kluc::Dole);
        assert_eq!(d.zamerany(), PrvokDomova::Aplikacia(Aplikacia::Subory));
        // z poslednej aplikácie v rade doprava na Počasie (pravý stĺpec; H161: Web pred Fotografiami)
        d.zameranie = index(&d, PrvokDomova::Aplikacia(Aplikacia::WebovyPrehliadac));
        stlac(&mut d, Kluc::Vpravo);
        assert_eq!(d.zamerany(), PrvokDomova::Pocasie);
        // Vypnúť nie je susedom Aktualizácií (kritika A) – z Aktualizácií doprava ide na Stav krabičky alebo nič
        d.zameranie = index(&d, PrvokDomova::System(Aplikacia::Aktualizacie));
        stlac(&mut d, Kluc::Vpravo);
        assert_ne!(d.zamerany(), PrvokDomova::System(Aplikacia::Vypnut));
    }

    #[test]
    fn ok_vrati_akciu_a_domov_vrati_zameranie() {
        let mut d = Domov::novy(udaje());
        d.zamer(PrvokDomova::Pokracovat(0));
        assert_eq!(stlac(&mut d, Kluc::Ok), Akcia::Pokracuj(0));
        d.zamer(PrvokDomova::Novinka(0));
        assert_eq!(stlac(&mut d, Kluc::Ok), Akcia::OtvorNovinku(0));
        d.zameranie = index(&d, PrvokDomova::Aplikacia(Aplikacia::Lyra));
        assert_eq!(stlac(&mut d, Kluc::Ok), Akcia::Spusti(Aplikacia::Lyra));
        d.zameranie = index(&d, PrvokDomova::Aplikacia(Aplikacia::VsetkyAplikacie));
        assert_eq!(stlac(&mut d, Kluc::Ok), Akcia::VsetkyAplikacie);
        // Vypnúť: najprv okno s predvoleným Zrušiť – dvojité OK nič nevypne, Späť zavrie, až Vypnúť + OK vypne
        d.zameranie = index(&d, PrvokDomova::System(Aplikacia::Vypnut));
        let cela = Akcia::Prekresli(Obdlznik::novy(0.0, 0.0, W, H));
        assert_eq!(stlac(&mut d, Kluc::Ok), cela);
        assert_eq!(d.potvrdenie_vypnutia(), Some(false));
        assert_eq!(stlac(&mut d, Kluc::Ok), cela);
        assert_eq!(d.potvrdenie_vypnutia(), None);
        stlac(&mut d, Kluc::Ok);
        assert_eq!(stlac(&mut d, Kluc::Spat), cela);
        assert_eq!(d.potvrdenie_vypnutia(), None);
        stlac(&mut d, Kluc::Ok);
        assert_eq!(stlac(&mut d, Kluc::Hore), Akcia::Nic, "šípky hore a dole okno ignoruje");
        stlac(&mut d, Kluc::Vlavo);
        assert_eq!(d.potvrdenie_vypnutia(), Some(true));
        assert_eq!(stlac(&mut d, Kluc::Ok), Akcia::Vypnut);
        assert_eq!(d.potvrdenie_vypnutia(), None);
        d.zameranie = index(&d, PrvokDomova::Pocasie);
        assert_eq!(stlac(&mut d, Kluc::Ok), Akcia::Pocasie);
        assert!(matches!(stlac(&mut d, Kluc::Domov), Akcia::Prekresli(_)));
        assert_eq!(d.zamerany(), PrvokDomova::Aplikacia(Aplikacia::Lyra));
        assert_eq!(stlac(&mut d, Kluc::Domov), Akcia::Nic);
        assert_eq!(stlac(&mut d, Kluc::Spat), Akcia::Nic);
    }

    #[test]
    fn chladny_system_prekresli_len_co_sa_zmenilo() {
        let mut d = Domov::novy(udaje());
        let (c, dt) = (d.udaje().cas, d.udaje().datum);
        assert_eq!(d.udalost(Udalost::Minuta(c, dt)), Akcia::Nic);
        assert_eq!(
            d.udalost(Udalost::Minuta(Cas { hodina: 20, minuta: 46 }, dt)),
            Akcia::Prekresli(panely(d.stupnica())[1])
        );
        // pohyb zamerania prekreslí len okolie starého a nového prvku (z plagátu na susedný plagát)
        d.zamer(PrvokDomova::Pokracovat(0));
        match stlac(&mut d, Kluc::Vpravo) {
            Akcia::Prekresli(o) => assert!(o.w * o.h < 0.25 * W * H, "{o:?}"),
            a => panic!("{a:?}"),
        }
        // rovnaké údaje = nič; zmena = celá obrazovka a zameranie ostane na tom istom prvku
        let u = d.udaje().clone();
        let z = d.zamerany();
        assert_eq!(d.udalost(Udalost::Udaje(Box::new(u.clone()))), Akcia::Nic);
        let mut u2 = u;
        u2.zdroje[0].1 = false;
        assert!(matches!(d.udalost(Udalost::Udaje(Box::new(u2))), Akcia::Prekresli(_)));
        assert_eq!(d.zamerany(), z);
    }

    /// H62 (A): údaje, v ktorých sa zmenil len čas, dátum alebo počasie, nemenia verziu obsahu (uložené kusy obrazu
    /// platia ďalej); počasie mení len verziu počasia; iný obsah (zdroj) verziu zmení.
    #[test]
    fn verzia_obsahu_bez_casu_a_pocasia_h62() {
        let mut d = Domov::novy(udaje());
        let (v, vp) = (d.verzia(), d.verzia_pocasia());
        let mut u = d.udaje().clone();
        u.cas = Cas { hodina: 3, minuta: 7 };
        u.datum.den = if u.datum.den == 1 { 2 } else { 1 };
        assert!(matches!(d.udalost(Udalost::Udaje(Box::new(u.clone()))), Akcia::Prekresli(_)));
        assert_eq!((d.verzia(), d.verzia_pocasia()), (v, vp), "čas a dátum");
        assert_eq!((d.udaje().cas, d.udaje().datum), (u.cas, u.datum), "nové údaje platia");
        u.pocasie = crate::udalosti::PocasieDomova::Caka("Obec".into());
        let _ = d.udalost(Udalost::Udaje(Box::new(u.clone())));
        assert_eq!(d.verzia(), v, "počasie");
        assert_ne!(d.verzia_pocasia(), vp, "počasie má vlastnú verziu");
        assert_eq!(d.udaje().pocasie, u.pocasie);
        u.zdroje[0].1 = !u.zdroje[0].1;
        let _ = d.udalost(Udalost::Udaje(Box::new(u)));
        assert_ne!(d.verzia(), v, "iný obsah");
    }

    /// H34 (A): Filmy a seriály (doplnky LÝRY) ako aplikácia Domova – zoznam ako v `klic --tv`; dosiahnuteľná
    /// šípkami pri každej veľkosti písma, OK ju spustí, meno je v každom jazyku.
    #[test]
    fn filmy_a_serialy_z_domova() {
        use crate::texty::{Jazyk, aplikacia};
        use orchidea_vzhlad::miery::{MeraniaObrazovky, VelkostPisma};
        let mut u = udaje();
        u.aplikacie = vec![
            Aplikacia::Lyra,
            Aplikacia::ZivaTv,
            Aplikacia::FilmySerialy,
            Aplikacia::Nastavenia,
            Aplikacia::StavKrabicky,
        ];
        let filmy = PrvokDomova::Aplikacia(Aplikacia::FilmySerialy);
        for v in VelkostPisma::VSETKY {
            let mut d =
                Domov::so_stupnicou(u.clone(), StupnicaTv::pre(&MeraniaObrazovky::z_edid(111, 62, v)));
            // zo Živej TV doprava (Mozaika aj po radoch – v rade za ňou)
            d.zamer(PrvokDomova::Aplikacia(Aplikacia::ZivaTv));
            stlac(&mut d, Kluc::Vpravo);
            assert_eq!(d.zamerany(), filmy, "{}", v.text());
            assert_eq!(stlac(&mut d, Kluc::Ok), Akcia::Spusti(Aplikacia::FilmySerialy));
        }
        for j in [Jazyk::Cs, Jazyk::Sk, Jazyk::En] {
            assert_ne!(aplikacia(j, Aplikacia::FilmySerialy), "?");
        }
        assert_eq!(aplikacia(Jazyk::Sk, Aplikacia::FilmySerialy), "Filmy a seriály");
    }

    #[test]
    fn nepripojeny_zdroj_a_menej_aplikacii() {
        let mut u = udaje();
        u.zdroje[1].1 = false;
        u.aplikacie.truncate(2);
        let d = Domov::novy(u);
        assert!(!d.prvky().iter().any(|(p, _)| *p == PrvokDomova::Zdroj(DruhZdroja::Karta)));
        assert!(d.prvky().iter().any(|(p, _)| *p == PrvokDomova::Aplikacia(Aplikacia::VsetkyAplikacie)));
        // prvky sú v panely a v bezpečnej ploche
        // H208: v Mozaike na ploche akcie stupnice (bez orezania televízora 32 × 24 bodov)
        let (ax, ay) = (d.stupnica().akcia_x(), d.stupnica().akcia_y());
        for (p, o) in d.prvky() {
            assert!(o.x >= ax && o.x + o.w <= W - ax, "{p:?} {o:?}");
            assert!(o.y >= ay && o.y + o.h <= H - ay, "{p:?} {o:?}");
        }
    }
}
