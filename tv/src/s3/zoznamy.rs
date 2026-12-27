//! **Moje zoznamy** servera médií (priorita vlastníka 6. 12., A 7455961189): obľúbené, chcem vidieť a vlastné
//! zoznamy (aj prevzaté zo služby sledovania – jej meno sa nepíše; zdieľané vidia všetci používatelia servera).
//!
//! Hore nadpis, pod ním vysvetlenie a vpravo tlačidlo **+ Nový zoznam**; pod tým **mriežka kariet** – sklenený
//! panel s tieňom a svetlým lemom ako na Domove (hĺbka tieňovaním), vľavo dlaždica s ikonou podľa druhu (hviezda –
//! Obľúbené, záložka – Chcem vidieť, zoznam – ostatné), meno zoznamu, počet titulov a vpravo hore štítok
//! „prevzatý“ / „zdieľaný“. Zameraná karta je o 5 % väčšia, s akcentovou výplňou a rámikom. Počet stĺpcov z Nastavení
//! S3 (H238: 3 alebo 4, do H238 podľa stupnice TV 1–5), pri dlhom zozname posuvník.
//!
//! **H238 (vlastník 11. 12.: „veľkosť písma perfektné; ešte jemne zmenši text k počtu titulov … a hlavný nadpis
//! každého zoznamu daj tučne … vošli by aj 4 stĺpce“):** meno zoznamu **tučne**, počet titulov o stupeň menší ako rok
//! pod plagátom ([`POCET_TITULOV`]); stĺpce z Nastavení S3 – **3** (predvolené) alebo **4**
//! ([`ZoznamyS3::nastav_stlpce`]); písmo sa šírke karty prispôsobí samo ([`ZoznamyS3::rezy_karty`]).
//!
//! Ovládač: šípky, OK = otvoriť zoznam (titulov – hostiteľ otvorí knižnicu zoznamu), Späť. **Myš** (KLÍČ, H39):
//! kurzor nad kartou = zameranie, klik = otvoriť, koliesko = posun po radoch, ťahanie posuvníka. Údaje dodá
//! hostiteľ (klient servera – D, relácia – F); obrazovka nemá časovač (chladný systém) a prekreslí len zmenu.

use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::s3::detail::skrat;
use crate::texty::{self, Jazyk};
use crate::udalosti::{Kluc, Mys};
use orchidea_pismo::{DOLE, HORE, Platno, zmiesaj};
use orchidea_vzhlad::ikony::Ikona;
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{Rez, StupnicaTv, TV_ZAMERANE_ZVACSENIE, tucny};
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova, rozstup_riadkov};

const H: f32 = 1080.0;
/// Najmenšia šírka karty zoznamu (bodov × mierka) – užšia by stratila odznaky prevzatý / zdieľaný. **H194**
/// (vlastník 10. 12. 18:18: písmo kariet o polovicu, zoznamov vidieť viac): 520 → 400 – pri bežnom písme na 43″
/// tri stĺpce, pri najväčšom menej.
const KARTA_ZOZNAMU: f32 = 400.0;
/// Dlaždica s ikonou druhu zoznamu (bodov × mierka; predtým 88, do H194 72).
const DLAZDICA: f32 = 48.0;
/// **H194:** vnútorný okraj karty zoznamu (bodov × mierka; do H194 20).
const OKRAJ_KARTY: f32 = 14.0;
/// **H238:** počet titulov („18 titulov“) – × rez roku karty (jemne menší; 14 → 12 bodov pri referencii).
pub const POCET_TITULOV: f32 = 0.85;
/// **H238:** písmo karty sa zmenšuje s užšou kartou (4 stĺpce, veľké písmo) najviac na tento diel – meno ostane
/// aspoň také veľké ako rok pod plagátom (`TV_ROK_KARTY` / `TV_NAZOV_KARTY` = 14 / 16).
const NAJMENSIE_PISMO_KARTY: f32 = 0.875;

/// **H238:** najmenšie písmo obrazovky Moje zoznamy v stupnici `st` – počet titulov na najužšej karte (rok karty ×
/// [`POCET_TITULOV`] × najviac zmenšené písmo karty); skúšky čitateľnosti namiesto roku karty.
pub fn najmensie_pismo(st: &StupnicaTv) -> f32 {
    (st.rok_karty().velkost * NAJMENSIE_PISMO_KARTY * POCET_TITULOV).round()
}

/// Druh zoznamu (ikona na karte).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DruhZoznamu {
    Oblubene,
    ChcemVidiet,
    #[default]
    Vlastny,
}

/// Zoznam (od hostiteľa – z klienta servera).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZoznamTitulov {
    /// identifikátor zoznamu na serveri
    pub id: String,
    pub meno: String,
    /// počet titulov (`None` = server nepovedal)
    pub pocet: Option<u32>,
    pub druh: DruhZoznamu,
    /// prevzatý zo služby sledovania (meno služby sa nepíše)
    pub prevzaty: bool,
    /// zdieľaný – vidia ho všetci používatelia servera
    pub zdielany: bool,
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub enum UdalostZoznamov {
    Kluc(Kluc),
    Mys(Mys),
    /// zoznamy zo servera (nahradia doterajšie)
    Zoznamy(Vec<ZoznamTitulov>),
    /// server neodpovedal
    Chyba,
}

/// **H172 (bod 7):** pole mena nového zoznamu na serveri S3 (spoločné zadanie textu – klávesnica na obrazovke aj USB).
pub const POLE_NOVEHO_ZOZNAMU: crate::zadanie::Pole = crate::zadanie::Pole {
    nadpis: "s3.zoznamy.novy",
    navod: Some("s3.zoznamy.novy_navod"),
    napoveda: Some("s3.zoznamy.meno"),
    klavesnica: crate::zadanie::DruhKlavesnice::Text,
    skryte: false,
    povinne: true,
    udaje: false,
    potvrdit: "s3.zoznamy.vytvorit",
    spat: "s3.spat_zrusit",
};

/// **H172b:** pole mena šablóny filtrov (Moje filtre) – spoločné zadanie textu ako pri novom zozname.
pub const POLE_SABLONY: crate::zadanie::Pole = crate::zadanie::Pole {
    nadpis: "s3.sablony.meno_nadpis",
    navod: Some("s3.sablony.navod"),
    napoveda: Some("s3.sablony.meno"),
    klavesnica: crate::zadanie::DruhKlavesnice::Text,
    skryte: false,
    povinne: true,
    udaje: false,
    potvrdit: "s3.sablony.ulozit",
    spat: "s3.spat_zrusit",
};

/// Príkaz pre hostiteľa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrikazZoznamov {
    /// otvoriť zoznam (tituly) – id zoznamu
    Otvor(String),
    /// vytvoriť nový zoznam (hostiteľ sa spýta na meno)
    Novy,
    /// skúsiť načítať znova (po chybe)
    Znova,
    Zavriet,
}

/// Odozva obrazovky.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OdozvaZoznamov {
    pub prikaz: Option<PrikazZoznamov>,
    pub prekresli: Option<Obdlznik>,
}

/// Zameraný prvok.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZameranieZoznamov {
    /// tlačidlo + Nový zoznam
    Novy,
    /// karta zoznamu (index)
    Karta(usize),
}

/// Prvok na súradniciach (myš).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CielZoznamov {
    Novy,
    Karta(usize),
    Posuvnik,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Rozlozenie {
    /// horný okraj mriežky a jej šírka (bez posuvníka)
    mriezka: Obdlznik,
    stlpcov: usize,
    karta_w: f32,
    karta_h: f32,
    /// medzera medzi kartami
    g: f32,
    tlacidlo: Obdlznik,
    posuvnik: Obdlznik,
}

/// Obrazovka Moje zoznamy.
#[derive(Debug, Clone)]
pub struct ZoznamyS3 {
    /// H62: verzia obrazu – nová pri každej zmene, ktorá môže zmeniť obraz ([`ZoznamyS3::verzia_obrazu`])
    verzia: u64,
    stupnica: StupnicaTv,
    zoznamy: Option<Vec<ZoznamTitulov>>,
    chyba: bool,
    zameranie: ZameranieZoznamov,
    prvy_rad: usize,
    /// ťahanie posuvníka myšou
    tahanie: bool,
    roz: Rozlozenie,
    /// ľavý okraj obsahu (za ľavým menu – `nastav_lavy_okraj`)
    lavy: f32,
    /// zameranie v obsahu (nie v ľavom menu) – [`Self::nastav_aktivny`]
    aktivny: bool,
    /// H57: časti poslednej oblasti `prekresli` (prázdne = celá oblasť) – [`ZoznamyS3::casti_prekreslenia`]
    casti: Vec<Obdlznik>,
    /// **H238:** stĺpce z Nastavení S3 (3 alebo 4)
    stlpce: super::nastavenia::StlpceZoznamov,
}

/// Text bez riadiacich znakov (meno zoznamu od servera).
fn ocisti(t: &str) -> String {
    t.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// „N titulov“ so správnym tvarom (sk, cs: 1 · 2–4 · 5+; en: 1 · iné).
pub(crate) fn text_poctu(j: Jazyk, n: u32) -> String {
    let kl = match (j, n) {
        (_, 1) => "s3.zoznamy.titul_1",
        (Jazyk::En, _) => "s3.zoznamy.titul_5",
        (_, 2..=4) => "s3.zoznamy.titul_2",
        _ => "s3.zoznamy.titul_5",
    };
    texty::text_s(j, kl, &[("n", &orchidea_lokalizacia::cislo(f64::from(n), 0, j))])
}

impl ZoznamyS3 {
    /// H62 (A 7488953200): verzia obrazu – mení sa pri každej udalosti a nastavení, ktoré môžu zmeniť obraz.
    /// Hostiteľ si pri odchode do zásobníka uloží obraz s verziou; pri návrate s rovnakou verziou ho len prenesie.
    pub fn verzia_obrazu(&self) -> u64 {
        self.verzia
    }

    /// Nová obrazovka – zoznamy sa načítavajú (pošle ich hostiteľ).
    pub fn nova(st: StupnicaTv) -> ZoznamyS3 {
        ZoznamyS3 {
            verzia: crate::domov::nova_verzia(),
            stupnica: st,
            zoznamy: None,
            chyba: false,
            zameranie: ZameranieZoznamov::Novy,
            prvy_rad: 0,
            tahanie: false,
            roz: Self::rozloz(&st, st.okraj_x(), Default::default()),
            lavy: st.okraj_x(),
            aktivny: true,
            casti: Vec::new(),
            stlpce: Default::default(),
        }
    }

    /// **H238:** stĺpce mriežky z Nastavení S3 (3 alebo 4) – rozloženie sa prepočíta, zameraný zoznam ostane
    /// viditeľný. Vracia, či sa zmenili (vtedy prekresliť celú obrazovku).
    pub fn nastav_stlpce(&mut self, s: super::nastavenia::StlpceZoznamov) -> bool {
        if s == self.stlpce {
            return false;
        }
        self.verzia = crate::domov::nova_verzia();
        self.stlpce = s;
        self.roz = Self::rozloz(&self.stupnica, self.lavy, s);
        self.prvy_rad = self.prvy_rad.min(self.radov().saturating_sub(1));
        self.posun();
        true
    }

    /// **H238:** počet stĺpcov mriežky (skúšky).
    pub fn stlpcov(&self) -> usize {
        self.roz.stlpcov
    }

    /// Zameranie je v obsahu. Hostiteľ dá `false`, keď je zamerané ľavé menu – obsah sa potom kreslí bez rámika
    /// a akcentovej plochy zamerania (na obrazovke je len jedno zameranie, v menu – žiadosť A 7. 12., H53). Vracia,
    /// či sa stav zmenil (vtedy prekresliť celý obsah).
    pub fn nastav_aktivny(&mut self, aktivny: bool) -> bool {
        self.verzia = crate::domov::nova_verzia();
        let zmena = self.aktivny != aktivny;
        self.aktivny = aktivny;
        zmena
    }

    /// **H194 (vlastník 10. 12. 18:16):** zameranie prišlo z ľavého menu (▶) – do obsahu: z tlačidla + Nový zoznam
    /// na zoznam (prvý v zobrazenom rade); na karte ostáva. Bez zoznamov + Nový zoznam. Vracia, či sa zmenilo.
    pub fn vstup_z_menu(&mut self) -> bool {
        let (n, s) = (self.pocet(), self.roz.stlpcov);
        if self.zameranie != ZameranieZoznamov::Novy || n == 0 {
            return false;
        }
        self.verzia = crate::domov::nova_verzia();
        self.zameranie = ZameranieZoznamov::Karta((self.prvy_rad * s).min(n - 1));
        self.posun();
        true
    }

    /// Ľavý okraj obsahu – za ľavým menu (`LaveMenu::sirka`); predvolene okraj bezpečnej plochy.
    pub fn nastav_lavy_okraj(&mut self, x: f32) {
        // rovnaký okraj: obraz aj verzia ostanú (hostiteľ ho volá po každej zmene obrazovky – F 7490904498)
        let x = x.max(self.stupnica.okraj_x());
        if x == self.lavy {
            return;
        }
        self.verzia = crate::domov::nova_verzia();
        self.lavy = x;
        self.roz = Self::rozloz(&self.stupnica, self.lavy, self.stlpce);
        self.prvy_rad = self.prvy_rad.min(self.radov().saturating_sub(1));
    }

    fn rozloz(st: &StupnicaTv, lavy: f32, volba: super::nastavenia::StlpceZoznamov) -> Rozlozenie {
        let r = |b: f32| st.rozmer(b);
        let nadpis_y = st.akcia_y();
        let nadpis_h = st.nadpis.velkost * (HORE - DOLE);
        let popis_h = rozstup_riadkov(st.text);
        // tlačidlo vpravo hore, na výšku nadpisu
        let th = st.text.velkost * (1.0 - 2.0 * DOLE) + r(24.0);
        let tlacidlo = Obdlznik::novy(
            crate::s3::kniznica::pravy(st),
            nadpis_y + (nadpis_h - th).max(0.0) / 2.0,
            0.0,
            th,
        );
        let y0 = nadpis_y + nadpis_h + r(12.0) + popis_h + r(28.0);
        let pw = r(prvky_tv::SIRKA_POSUVNIKA);
        let sirka = crate::s3::kniznica::pravy(st) - lavy - pw - r(16.0);
        // kompaktné karty (zásada vlastníka 6. 12. 16:46): nižšie (dlaždica 72), medzera 18
        let g = r(18.0);
        // H238: stĺpce z Nastavení S3 (do H238 podľa šírky karty 400 bodov × mierka: 1–5)
        let stlpcov = volba.pocet();
        let karta_w = ((sirka - (stlpcov - 1) as f32 * g) / stlpcov as f32).floor();
        // H194: meno rezom názvu karty a počet rezom roku karty (ako pod plagátom v knižnici – o polovicu menšie
        // ako text a popis do H194); H238: meno tučne, počet menší, oba podľa šírky karty
        let (rez_mena, rez_poctu) = Self::rezy_pre(st, karta_w);
        let karta_h = (r(DLAZDICA) + 2.0 * r(OKRAJ_KARTY)).max(
            rez_mena.velkost * (HORE - DOLE) + r(6.0) + rozstup_riadkov(rez_poctu) + 2.0 * r(OKRAJ_KARTY),
        );
        let mriezka = Obdlznik::novy(lavy, y0, sirka, H - st.akcia_y() - y0);
        let posuvnik = Obdlznik::novy(crate::s3::kniznica::pravy(st) - pw, y0, pw, mriezka.h);
        Rozlozenie { mriezka, stlpcov, karta_w, karta_h, g, tlacidlo, posuvnik }
    }

    /// **H238:** rezy karty šírky `karta_w`: meno – názov karty **tučne**, počet – rok karty × [`POCET_TITULOV`];
    /// karta užšia ako [`KARTA_ZOZNAMU`] (4 stĺpce, veľké písmo) ich zmenší v pomere šírok, najviac na
    /// [`NAJMENSIE_PISMO_KARTY`] (veľkosť na celé body).
    fn rezy_pre(st: &StupnicaTv, karta_w: f32) -> (Rez, Rez) {
        let q = (karta_w / st.rozmer(KARTA_ZOZNAMU)).clamp(NAJMENSIE_PISMO_KARTY, 1.0);
        let v = |r: Rez, k: f32| Rez { meno: r.meno, velkost: (r.velkost * k).round(), hrubka: r.hrubka * k };
        let rok = st.rok_karty();
        (tucny(v(st.nazov_karty(), q)), v(rok, q * POCET_TITULOV))
    }

    /// **H238:** rezy kariet v terajšom rozložení (meno tučne, počet) – skúšky a kreslenie.
    pub fn rezy_karty(&self) -> (Rez, Rez) {
        Self::rezy_pre(&self.stupnica, self.roz.karta_w)
    }

    pub fn stupnica(&self) -> &StupnicaTv {
        &self.stupnica
    }

    pub fn zameranie(&self) -> ZameranieZoznamov {
        self.zameranie
    }

    pub fn zoznamy(&self) -> Option<&[ZoznamTitulov]> {
        self.zoznamy.as_deref()
    }

    fn pocet(&self) -> usize {
        self.zoznamy.as_ref().map_or(0, Vec::len)
    }

    fn radov(&self) -> usize {
        self.pocet().div_ceil(self.roz.stlpcov)
    }

    /// Celých radov na obrazovke (aspoň jeden).
    fn radov_na_obrazovke(&self) -> usize {
        let ro = &self.roz;
        (((ro.mriezka.h + ro.g) / (ro.karta_h + ro.g)).floor() as usize).max(1)
    }

    /// Karta `i` na obrazovke (pri terajšom posune).
    pub fn karta(&self, i: usize) -> Obdlznik {
        let ro = &self.roz;
        let (rad, st) = (i / ro.stlpcov, i % ro.stlpcov);
        let y = ro.mriezka.y + (rad as f32 - self.prvy_rad as f32) * (ro.karta_h + ro.g);
        Obdlznik::novy(ro.mriezka.x + st as f32 * (ro.karta_w + ro.g), y, ro.karta_w, ro.karta_h)
    }

    /// Tlačidlo + Nový zoznam (šírka podľa textu v jazyku `j`).
    fn tlacidlo(&self, k: &Kreslic, j: Jazyk) -> Obdlznik {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let t = self.roz.tlacidlo;
        let w = k.sirka(texty::text(j, "s3.zoznamy.novy"), st.text) + t.h * 0.6 + r(56.0);
        Obdlznik::novy(t.x - w, t.y, w, t.h)
    }

    fn cela(&self) -> Option<Obdlznik> {
        Some(Obdlznik::novy(0.0, 0.0, self.stupnica.sirka_plochy, H))
    }

    fn oblast_mriezky(&self) -> Obdlznik {
        let ro = &self.roz;
        Obdlznik::novy(0.0, ro.mriezka.y - 24.0, self.stupnica.sirka_plochy, H - ro.mriezka.y + 24.0)
    }

    fn oblast_hlavicky(&self) -> Obdlznik {
        Obdlznik::novy(0.0, 0.0, self.stupnica.sirka_plochy, self.roz.mriezka.y)
    }

    /// Posun tak, aby bol zameraný rad celý viditeľný.
    fn posun(&mut self) {
        let ZameranieZoznamov::Karta(i) = self.zameranie else { return };
        let rad = i / self.roz.stlpcov;
        let n = self.radov_na_obrazovke();
        if rad < self.prvy_rad {
            self.prvy_rad = rad;
        } else if rad >= self.prvy_rad + n {
            self.prvy_rad = rad + 1 - n;
        }
    }

    /// Oblasť zmeny medzi stavom (zameranie, prvý rad) pred a po.
    fn zmena(&mut self, pred: (ZameranieZoznamov, usize)) -> Option<Obdlznik> {
        if pred == (self.zameranie, self.prvy_rad) {
            return None;
        }
        if pred.1 != self.prvy_rad {
            return Some(self.oblast_mriezky());
        }
        let o = |z: ZameranieZoznamov| match z {
            ZameranieZoznamov::Novy => self.oblast_hlavicky(),
            ZameranieZoznamov::Karta(i) => self.kresba_karty(i, true),
        };
        let (a, b) = (o(pred.0), o(self.zameranie));
        // H57: dve časti (pri pohybe medzi hlavičkou a kartou ďaleko od seba)
        self.casti = vec![a, b];
        Some(a.spoj(&b))
    }

    /// Kam karta `i` naozaj kreslí: zameraná so zväčšením, rámikom a tieňom (rozsah 30, posun 14), inak tieň
    /// (rozsah 20, posun 8).
    fn kresba_karty(&self, i: usize, zamerana: bool) -> Obdlznik {
        let k = self.karta(i);
        if zamerana {
            let d = k.w * (TV_ZAMERANE_ZVACSENIE - 1.0) / 2.0 + 40.0;
            Obdlznik::novy(k.x - d, k.y - d, k.w + 2.0 * d, k.h + 2.0 * d + 16.0)
        } else {
            let d = 22.0;
            Obdlznik::novy(k.x - d, k.y - d, k.w + 2.0 * d, k.h + 2.0 * d + 10.0)
        }
    }

    /// H57: časti poslednej oblasti `prekresli` – zmenené body ležia len v nich. Prázdne = celá oblasť. Platí do
    /// ďalšej udalosti.
    pub fn casti_prekreslenia(&self) -> &[Obdlznik] {
        &self.casti
    }

    /// H57 (A 7483156962 bod 3): nakreslí len oblasť `o` – výrez bod po bode rovnaký ako ten istý kus z
    /// [`Self::kresli`] (vráti skutočný obdĺžnik na celých obrazových bodoch a obraz).
    pub fn kresli_oblast(&self, v: &Vzhlad, mierka: f32, o: Obdlznik) -> (Obdlznik, Platno) {
        let k = self.kresli_s(v, mierka, Some(&[o]));
        crate::kreslenie::vyrez(&k, o)
    }

    /// H57: nakreslí naraz len časti `casti` a vráti výrez každej (ako [`Self::kresli_oblast`]).
    pub fn kresli_casti(&self, v: &Vzhlad, mierka: f32, casti: &[Obdlznik]) -> Vec<(Obdlznik, Platno)> {
        let k = self.kresli_s(v, mierka, Some(casti));
        casti.iter().map(|&o| crate::kreslenie::vyrez(&k, o)).collect()
    }

    /// Prvok na súradniciach (body 1920 × 1080) – pre myš.
    pub fn na_bode(&self, x: f32, y: f32) -> Option<CielZoznamov> {
        let ro = &self.roz;
        let p = ro.posuvnik;
        if self.radov() > self.radov_na_obrazovke()
            && x >= p.x - 8.0
            && x <= p.x + p.w + 8.0
            && y >= p.y
            && y <= p.y + p.h
        {
            return Some(CielZoznamov::Posuvnik);
        }
        // tlačidlo: šírka podľa textu – odhad v najdlhšom jazyku (bez kresliča)
        let t = ro.tlacidlo;
        if y >= t.y && y <= t.y + t.h && x <= t.x && x >= t.x - self.stupnica.rozmer(520.0) {
            return Some(CielZoznamov::Novy);
        }
        if y < ro.mriezka.y || y > ro.mriezka.y + ro.mriezka.h {
            return None;
        }
        (0..self.pocet())
            .find(|&i| {
                let k = self.karta(i);
                x >= k.x
                    && x <= k.x + k.w
                    && y >= k.y
                    && y <= k.y + k.h
                    && k.y + k.h <= ro.mriezka.y + ro.mriezka.h + 0.5
            })
            .map(CielZoznamov::Karta)
    }

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostZoznamov) -> OdozvaZoznamov {
        self.verzia = crate::domov::nova_verzia();
        self.casti.clear();
        match u {
            UdalostZoznamov::Zoznamy(v) => {
                let v: Vec<ZoznamTitulov> =
                    v.into_iter().map(|z| ZoznamTitulov { meno: ocisti(&z.meno), id: z.id, ..z }).collect();
                // zameranie ostane na tom istom zozname, ak ešte je
                let id = match self.zameranie {
                    ZameranieZoznamov::Karta(i) => {
                        self.zoznamy.as_ref().and_then(|z| z.get(i)).map(|z| z.id.clone())
                    }
                    ZameranieZoznamov::Novy => None,
                };
                self.zameranie = match id.and_then(|id| v.iter().position(|z| z.id == id)) {
                    Some(i) => ZameranieZoznamov::Karta(i),
                    None if !v.is_empty() => ZameranieZoznamov::Karta(0),
                    None => ZameranieZoznamov::Novy,
                };
                self.zoznamy = Some(v);
                self.chyba = false;
                self.prvy_rad = self.prvy_rad.min(self.radov().saturating_sub(1));
                self.posun();
                OdozvaZoznamov { prikaz: None, prekresli: self.cela() }
            }
            UdalostZoznamov::Chyba => {
                self.chyba = true;
                OdozvaZoznamov { prikaz: None, prekresli: self.cela() }
            }
            UdalostZoznamov::Kluc(k) => self.kluc(k),
            UdalostZoznamov::Mys(m) => self.mys(m),
        }
    }

    fn kluc(&mut self, k: Kluc) -> OdozvaZoznamov {
        let pred = (self.zameranie, self.prvy_rad);
        let (n, s) = (self.pocet(), self.roz.stlpcov);
        match (self.zameranie, k) {
            (_, Kluc::Spat) => {
                return OdozvaZoznamov { prikaz: Some(PrikazZoznamov::Zavriet), prekresli: None };
            }
            (ZameranieZoznamov::Novy, Kluc::Ok) => {
                return OdozvaZoznamov { prikaz: Some(PrikazZoznamov::Novy), prekresli: None };
            }
            (_, Kluc::Ok) if self.chyba => {
                return OdozvaZoznamov { prikaz: Some(PrikazZoznamov::Znova), prekresli: None };
            }
            (ZameranieZoznamov::Novy, Kluc::Dole) if n > 0 => {
                self.zameranie = ZameranieZoznamov::Karta(self.prvy_rad * s);
            }
            (ZameranieZoznamov::Karta(i), k) => match k {
                Kluc::Vlavo if i % s > 0 => self.zameranie = ZameranieZoznamov::Karta(i - 1),
                Kluc::Vpravo if i % s + 1 < s && i + 1 < n => {
                    self.zameranie = ZameranieZoznamov::Karta(i + 1)
                }
                Kluc::Hore if i >= s => self.zameranie = ZameranieZoznamov::Karta(i - s),
                Kluc::Hore => {
                    self.zameranie = ZameranieZoznamov::Novy;
                    self.prvy_rad = 0;
                }
                Kluc::Dole if i + s < n => self.zameranie = ZameranieZoznamov::Karta(i + s),
                // posledný neúplný rad: na poslednú kartu
                Kluc::Dole if i / s < (n - 1) / s => self.zameranie = ZameranieZoznamov::Karta(n - 1),
                // o stranu (CH±, Page Up / Page Down – rady na obrazovke × stĺpce), prvý / posledný zoznam
                // (Home / End; H41) – `tv::zoznam`
                k if crate::zoznam::je_presun(k) => {
                    match crate::zoznam::presun(k, i, n, self.radov_na_obrazovke() * s) {
                        Some(ni) => self.zameranie = ZameranieZoznamov::Karta(ni),
                        None => return OdozvaZoznamov::default(),
                    }
                }
                Kluc::Ok => {
                    let id = self.zoznamy.as_ref().map(|z| z[i].id.clone()).unwrap_or_default();
                    return OdozvaZoznamov { prikaz: Some(PrikazZoznamov::Otvor(id)), prekresli: None };
                }
                // skok na písmeno podľa mena zoznamu (`tv::zoznam`)
                k if crate::zoznam::je_skok(k) => {
                    let mena = self.zoznamy.iter().flatten().map(|z| z.meno.as_str());
                    match crate::zoznam::skok(mena, i, k) {
                        Some(ni) => self.zameranie = ZameranieZoznamov::Karta(ni),
                        None => return OdozvaZoznamov::default(),
                    }
                }
                _ => return OdozvaZoznamov::default(),
            },
            _ => return OdozvaZoznamov::default(),
        }
        self.posun();
        OdozvaZoznamov { prikaz: None, prekresli: self.zmena(pred) }
    }

    /// Posun mriežky na rad `rad` (myš: koliesko, posuvník); zameraná karta ostane na obrazovke.
    fn posun_na(&mut self, rad: usize) {
        let najviac = self.radov().saturating_sub(self.radov_na_obrazovke());
        self.prvy_rad = rad.min(najviac);
        if let ZameranieZoznamov::Karta(i) = self.zameranie {
            let s = self.roz.stlpcov;
            let r = i / s;
            let n = self.radov_na_obrazovke();
            let novy = r.clamp(self.prvy_rad, self.prvy_rad + n - 1);
            if novy != r {
                self.zameranie = ZameranieZoznamov::Karta((novy * s + i % s).min(self.pocet() - 1));
            }
        }
    }

    fn mys(&mut self, m: Mys) -> OdozvaZoznamov {
        let pred = (self.zameranie, self.prvy_rad);
        match m {
            Mys::Pohyb { y, .. } if self.tahanie => self.tahaj(y),
            Mys::Pohyb { x, y } => match self.na_bode(x, y) {
                Some(CielZoznamov::Novy) => self.zameranie = ZameranieZoznamov::Novy,
                Some(CielZoznamov::Karta(i)) => self.zameranie = ZameranieZoznamov::Karta(i),
                _ => return OdozvaZoznamov::default(),
            },
            Mys::Stlacenie { x, y } => match self.na_bode(x, y) {
                Some(CielZoznamov::Posuvnik) => {
                    self.tahanie = true;
                    self.tahaj(y);
                }
                Some(CielZoznamov::Novy) => {
                    return OdozvaZoznamov { prikaz: Some(PrikazZoznamov::Novy), prekresli: None };
                }
                Some(CielZoznamov::Karta(i)) => {
                    let id = self.zoznamy.as_ref().map(|z| z[i].id.clone()).unwrap_or_default();
                    self.zameranie = ZameranieZoznamov::Karta(i);
                    return OdozvaZoznamov {
                        prikaz: Some(PrikazZoznamov::Otvor(id)),
                        prekresli: self.zmena(pred),
                    };
                }
                None => return OdozvaZoznamov::default(),
            },
            Mys::Pustenie { .. } => {
                self.tahanie = false;
                return OdozvaZoznamov::default();
            }
            Mys::Koliesko { riadky } => {
                let rad = (self.prvy_rad as i64 + i64::from(riadky)).max(0) as usize;
                self.posun_na(rad);
            }
        }
        OdozvaZoznamov { prikaz: None, prekresli: self.zmena(pred) }
    }

    /// Ťahanie posuvníka: poloha kurzora na dráhe → prvý rad.
    fn tahaj(&mut self, y: f32) {
        let p = self.roz.posuvnik;
        let najviac = self.radov().saturating_sub(self.radov_na_obrazovke());
        let podiel = ((y - p.y) / p.h.max(1.0)).clamp(0.0, 1.0);
        self.posun_na((podiel * najviac as f32).round() as usize);
    }

    /// Nakreslí obrazovku v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        self.kresli_s(v, mierka, None)
    }

    fn kresli_s(&self, v: &Vzhlad, mierka: f32, oblast: Option<&[Obdlznik]>) -> Kreslic {
        let mut k = Kreslic::novy(self.stupnica.sirka_plochy, H, mierka, v.tema.okolie);
        self.kresli_s_do(&mut k, v, oblast);
        k
    }

    /// H57 (A 7483156962 bod 6): nakreslí obrazovku do kresliča `k` (jeho mierka) – plátno a písmo (pamäť znakov) sa
    /// znova použijú, nová pamäť len pri inom rozmere. Bod po bode ako [`Self::kresli`].
    pub fn kresli_do(&self, k: &mut Kreslic, v: &Vzhlad) {
        k.priprav(self.stupnica.sirka_plochy, H, v.tema.okolie);
        self.kresli_s_do(k, v, None);
    }

    /// H57: ako [`Self::kresli_casti`], ale do kresliča `k` (bez novej pamäte).
    pub fn kresli_casti_do(
        &self,
        k: &mut Kreslic,
        v: &Vzhlad,
        casti: &[Obdlznik],
    ) -> Vec<(Obdlznik, Platno)> {
        k.priprav(self.stupnica.sirka_plochy, H, v.tema.okolie);
        self.kresli_s_do(k, v, Some(casti));
        casti.iter().map(|&o| crate::kreslenie::vyrez(k, o)).collect()
    }

    /// `oblast` = kresliť len prvky, ktoré do nej zasahujú (zvyšok plátna je len pozadie).
    fn kresli_s_do(&self, k: &mut Kreslic, v: &Vzhlad, oblast: Option<&[Obdlznik]>) {
        let dnu = |r: Obdlznik| oblast.is_none_or(|o| o.iter().any(|o| o.prekryva(&r)));
        let t = v.tema;
        prvky_tv::pozadie_domova(k, t, PozadieDomova::Farebne, None, self.stupnica.okraje);
        if dnu(self.oblast_hlavicky()) {
            self.kresli_hlavicku(k, v);
        }
        self.kresli_obsah(k, v, &dnu);
    }

    /// Hlavička: nadpis, vysvetlenie, tlačidlo Nový zoznam.
    fn kresli_hlavicku(&self, k: &mut Kreslic, v: &Vzhlad) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        // hlavička: nadpis, vysvetlenie, tlačidlo
        let tl = self.tlacidlo(k, j);
        let sirka_nadpisu = tl.x - r(32.0) - self.lavy;
        let nadpis = skrat(k, texty::text(j, "s3.zoznamy.nadpis"), sirka_nadpisu, st.nadpis);
        k.text(&nadpis, self.lavy, st.akcia_y() + HORE * st.nadpis.velkost, st.nadpis, t.text);
        let zp = st.akcia_y() + st.nadpis.velkost * (HORE - DOLE) + r(12.0) + HORE * st.text.velkost;
        let popis = skrat(
            k,
            texty::text(j, "s3.zoznamy.popis"),
            crate::s3::kniznica::pravy(&self.stupnica) - self.lavy,
            st.text,
        );
        k.text(&popis, self.lavy, zp, st.text, t.text_druhy);
        let zt = self.aktivny && self.zameranie == ZameranieZoznamov::Novy;
        k.obdlznik(
            tl.x,
            tl.y,
            tl.w,
            tl.h,
            r(12.0),
            if zt { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha_vyssia },
        );
        let is = tl.h * 0.5;
        k.ikona(Ikona::Plus, tl.x + r(24.0), tl.y + (tl.h - is) / 2.0, is, t.text);
        k.text(
            texty::text(j, "s3.zoznamy.novy"),
            tl.x + r(24.0) + is + r(12.0),
            zakladna_v_strede(tl.y, tl.h, st.text),
            st.text,
            t.text,
        );
        if zt {
            prvky_tv::zameranie(k, t, tl.x, tl.y, tl.w, tl.h, r(12.0));
        }
    }

    /// Obsah: stav bez kariet alebo karty zoznamov (zameraná navrch) a posuvník – len prvky v oblasti.
    fn kresli_obsah(&self, k: &mut Kreslic, v: &Vzhlad, dnu: &dyn Fn(Obdlznik) -> bool) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let ro = &self.roz;
        // stav bez kariet
        let stav = match &self.zoznamy {
            _ if self.chyba => Some("s3.kniznica.chyba"),
            None => Some("s3.detail.nacitavam"),
            Some(z) if z.is_empty() => Some("s3.zoznamy.ziadne"),
            Some(_) => None,
        };
        if let Some(kl) = stav {
            if !dnu(self.oblast_mriezky()) {
                return;
            }
            let mut y = ro.mriezka.y + HORE * st.text.velkost;
            for riadok in prvky_tv::zalom(k, texty::text(j, kl), ro.mriezka.w, st.text).iter().take(3) {
                k.text(riadok, self.lavy, y, st.text, t.text_druhy);
                y += rozstup_riadkov(st.text);
            }
            return;
        }
        let zoznamy = self.zoznamy.as_deref().unwrap_or_default();
        let n = self.radov_na_obrazovke();
        let od = self.prvy_rad * ro.stlpcov;
        let do_ = ((self.prvy_rad + n) * ro.stlpcov).min(zoznamy.len());
        // najprv nezamerané, zameraná navrch (zväčšená a s tieňom nad susedmi)
        let zamerana = match self.zameranie {
            ZameranieZoznamov::Karta(i) if self.aktivny && (od..do_).contains(&i) => Some(i),
            _ => None,
        };
        for i in (od..do_).filter(|&i| Some(i) != zamerana).chain(zamerana) {
            if dnu(self.kresba_karty(i, Some(i) == zamerana)) {
                self.kresli_kartu(k, v, i, &zoznamy[i], Some(i) == zamerana);
            }
        }
        let vyska = n as f32 * (ro.karta_h + ro.g) - ro.g;
        let p = ro.posuvnik;
        if dnu(Obdlznik::novy(p.x - 4.0, p.y - 4.0, p.w + 8.0, vyska + 8.0)) {
            prvky_tv::posuvnik(
                k,
                t,
                p.x,
                p.y,
                p.w,
                vyska,
                self.prvy_rad as f32,
                n as f32,
                self.radov() as f32,
            );
        }
    }

    fn kresli_kartu(&self, k: &mut Kreslic, v: &Vzhlad, i: usize, z: &ZoznamTitulov, zamerana: bool) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let o = self.karta(i);
        let q = if zamerana { TV_ZAMERANE_ZVACSENIE } else { 1.0 };
        let (w, h) = (o.w * q, o.h * q);
        let (x, y) = (o.x - (w - o.w) / 2.0, o.y - (h - o.h) / 2.0);
        // H194: písmo kariet o polovicu – meno rezom názvu karty, počet a štítok rezom roku karty; H238: meno tučne,
        // počet jemne menší, podľa šírky karty
        let (rez_mena, rez_poctu) = self.rezy_karty();
        // sklenený panel s tieňom pod sebou (hĺbka ako na Domove); zameraný vyššie, s akcentom
        let rk = r(16.0);
        k.tien_mimo(
            x,
            y,
            w,
            h,
            rk,
            if zamerana { 14.0 } else { 8.0 },
            if zamerana { 30.0 } else { 20.0 },
            if t.tmava { 110 } else { 50 },
        );
        let vypln = if zamerana { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha };
        k.obdlznik(x, y, w, h, rk, vypln);
        k.lem_svetla(x, y, w, h, rk, 1.5, 0xFFFFFF, if t.tmava { 60 } else { 150 });
        // dlaždica s ikonou druhu
        let p = r(OKRAJ_KARTY) * q;
        let s = h - 2.0 * p;
        let ikona = match z.druh {
            DruhZoznamu::Oblubene => Ikona::Hviezda,
            DruhZoznamu::ChcemVidiet => Ikona::Zalozka,
            DruhZoznamu::Vlastny => Ikona::Zoznam,
        };
        k.obdlznik_s_prechodom(
            x + p,
            y + p,
            s,
            s,
            s * 0.24,
            zmiesaj(t.plocha_vyssia, t.akcent, 90),
            zmiesaj(t.plocha_vyssia, t.akcent, 40),
        );
        k.lem_svetla(x + p, y + p, s, s, s * 0.24, 1.0, 0xFFFFFF, 90);
        k.ikona(ikona, x + p + s * 0.2, y + p + s * 0.2, s * 0.6, 0xFFFFFF);
        // meno v prvom riadku cez celú šírku; v druhom počet titulov a vpravo štítok (prevzatý / zdieľaný)
        let tx = x + p + s + r(16.0);
        let vpravo = x + w - p;
        // meno a počet zvisle v strede karty
        let vyska_textu = rez_mena.velkost * (HORE - DOLE) + r(6.0) + rez_poctu.velkost * (HORE - DOLE);
        let z1 = y + (h - vyska_textu) / 2.0 + HORE * rez_mena.velkost;
        let meno = skrat(k, &z.meno, vpravo - tx, rez_mena);
        k.text(&meno, tx, z1, rez_mena, t.text);
        let z2 = z1 - DOLE * rez_mena.velkost + r(6.0) + HORE * rez_poctu.velkost;
        let pocet = z.pocet.map(|n| text_poctu(j, n));
        let w_poctu = pocet.as_ref().map_or(0.0, |p| k.sirka(p, rez_poctu));
        let stitok = if z.prevzaty {
            Some(texty::text(j, "s3.zoznamy.prevzaty"))
        } else if z.zdielany {
            Some(texty::text(j, "s3.zoznamy.zdielany"))
        } else {
            None
        };
        let mut koniec_poctu = vpravo;
        if let Some(sk) = stitok {
            let sw = k.sirka(sk, rez_poctu) + r(16.0);
            let sh = rez_poctu.velkost * (1.0 - 2.0 * DOLE) + r(8.0);
            if sw + w_poctu + r(12.0) <= vpravo - tx {
                let sx = vpravo - sw;
                // štítok na výšku veľkých písmen počtu (stred na strede)
                let sy = z2 - rez_poctu.velkost - (sh - rez_poctu.velkost) / 2.0;
                let podklad =
                    if zamerana { t.plocha_vyssia } else { zmiesaj(t.plocha, t.plocha_vyssia, 160) };
                k.obdlznik(sx, sy, sw, sh, sh / 2.0, podklad);
                k.text_v_strede(sk, sx, sw, zakladna_v_strede(sy, sh, rez_poctu), rez_poctu, t.text);
                koniec_poctu = sx - r(12.0);
            }
        }
        if let Some(pc) = pocet {
            let pc = skrat(k, &pc, koniec_poctu - tx, rez_poctu);
            k.text(&pc, tx, z2, rez_poctu, if zamerana { t.text } else { t.text_druhy });
        }
        if zamerana {
            prvky_tv::zameranie(k, t, x, y, w, h, rk);
        }
    }
}
