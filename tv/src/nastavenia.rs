//! **Nastavenia systému** TV krabičky (A #22 7439640333): **Jazyk a oblasť** (jazyk prostredia, kalendár mien,
//! ukážka formátu dátumu a čísel), **Obraz** (režim – rozlíšenie a obnovovanie zo zoznamu od hostiteľa, veľkosť
//! písma, televízor), **Zvuk** (výstup), **Sieť** (pripojenie a adresa – len informácia), **Zdroje** (doplnky LÝRY,
//! zdroje IPTV – otvoria ich obrazovky) a **O systéme** (verzia, krabička, teplota procesora).
//!
//! Obrazovka nič neukladá: vráti príkaz ([`PrikazSystemu`]), hostiteľ (KLÍČ) ho uloží na kartu alebo vykoná (režim
//! obrazu cez KMS, výstup zvuku) a pošle nové údaje ([`UdalostSystemu::Udaje`]); zmenu veľkosti písma oznámi novou
//! stupnicou ([`UdalostSystemu::Stupnica`]), zmenu jazyka novým `Vzhlad` pri kreslení.
//!
//! Pohyb ako v nastaveniach servera médií S3: hore a dole po riadkoch (nadpisy skupín sa preskakujú, obrazovka sa
//! posúva), OK otvorí výber vpravo (šípky, OK vyberie, Späť alebo ◀ zavrie) alebo otvorí obrazovku zdroja; riadky
//! s informáciou sa dajú zamerať (aby sa k nim dalo posunúť), OK na nich nič nerobí. Späť zavrie nastavenia.
//!
//! **Potvrdenie rozlíšenia** (A #22 7440591009): po zmene režimu hostiteľ pošle [`UdalostSystemu::PotvrdRezim`]
//! s počtom sekúnd do návratu (každú sekundu nové číslo – obrazovka nemá časovač) a obrazovka ukáže okno
//! „Ponechať toto rozlíšenie?“ – **predvolene je zamerané Vrátiť** (pri čiernej obrazovke náhodné OK nesmie
//! potvrdiť; A 7441147745), ◀▶ prepína; OK na Ponechať vráti [`PrikazSystemu::PonechajRezim`], OK na Vrátiť alebo
//! Späť [`PrikazSystemu::VratRezim`]; keď čas vyprší, vráti režim hostiteľ a okno zavrie (`PotvrdRezim(None)`).
//!
//! **API tokeny** (H68, vlákno A – vlastník 7. 12. 19:06): skupina s riadkami **Zadať z telefónu alebo PC** (otvorí
//! obrazovku spárovania – [`crate::api_tokeny::ObrazovkaSparovania`]), **TMDB** a **služba sledovania** (meno z karty
//! od hostiteľa, inak „Služba sledovania“) so stavom „zadaný (…posledné 4 znaky)“ / „nezadaný“; OK otvorí výber
//! Zadať ovládačom / Odobrať. Pod skupinou poznámka o troch spôsoboch zadania (telefón alebo PC, súbor na karte,
//! zberač). Celý kľúč ani token obrazovka nikdy nemá – len masku od hostiteľa.
//!
//! **Ostrosť rozhrania pri 4K** (H49, vlastník 6. 12. 16:47 – rozhranie dynamické pre FHD aj 4K): riadok v skupine
//! Obraz, len keď ho hostiteľ ponúkne ([`UdajeSystemu::ostrost_4k`] – doska zvládne 4K a televízor ho ponúka).
//! **Úsporná (1080p)** – rozhranie sa kreslí v 1920 × 1080 a na 3840 × 2160 ho zväčší obvod obrazu (4× menej bodov
//! na kreslenie aj čítanie z pamäte – chladnejšie); **Ostrá (4K)** – kreslí sa v plnom rozlíšení (mierka 2).

use crate::api_tokeny::DruhApi;
use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::s3::detail::skrat;
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use orchidea_lokalizacia::{KalendarMien, cislo, datum_cislami};
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{R_VELKE, StupnicaTv, TV_OKRAJ_X, TV_OKRAJ_Y, VelkostPisma};
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova, rozstup_riadkov};

const W: f32 = 1920.0;
const H: f32 = 1080.0;

/// Režim obrazu, ktorý televízor ponúka (z EDID; zoznam zostaví hostiteľ).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RezimObrazu {
    pub sirka: u16,
    pub vyska: u16,
    /// obnovovanie v tisícinách Hz (60 000 = 60 Hz, 59 940 = 59,94 Hz)
    pub obnovovanie_mhz: u32,
    /// odporúčaný režim televízora (prvý podrobný časovač EDID)
    pub odporucany: bool,
}

/// H49: ako ostro sa kreslí rozhranie v režime 4K (3840 × 2160).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OstrostRozhrania {
    /// rozhranie v 1920 × 1080, zväčší ho obvod obrazu (predvolené – chladný systém)
    #[default]
    Usporna,
    /// rozhranie v plnom rozlíšení režimu
    Ostra,
}

impl OstrostRozhrania {
    pub const VSETKY: [OstrostRozhrania; 2] = [OstrostRozhrania::Usporna, OstrostRozhrania::Ostra];

    fn kluc(self) -> &'static str {
        match self {
            OstrostRozhrania::Usporna => "nastavenia.ostrost.usporna",
            OstrostRozhrania::Ostra => "nastavenia.ostrost.ostra",
        }
    }
}

/// Druh výstupu zvuku.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhVystupu {
    Hdmi,
    Analogovy,
    Opticky,
}

/// Výstup zvuku, ktorý krabička má.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VystupZvuku {
    pub druh: DruhVystupu,
    /// doplnok od hostiteľa (napríklad meno televízora z EDID); prázdne = len druh
    pub meno: String,
}

/// Pripojenie do siete (len informácia).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Pripojenie {
    #[default]
    Ziadne,
    Ethernet {
        rychlost_mbit: Option<u32>,
    },
    Wifi {
        siet: String,
        /// sila signálu 0–100 %
        signal: Option<u8>,
    },
}

/// Druh šetriča obrazovky.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DruhSetrica {
    /// čierna plocha, tlmený kvet, hodiny, dátum a meniny
    #[default]
    NocnaOrchidea,
    /// fotky rodiny z karty (`ORCHIDEA/ALBUM/`, tv::album)
    Album,
}

/// Nastavenia šetriča obrazovky (A uloží na kartu, `/api/nastavenia` a Setup; vlastník 7. 12.).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NastaveniaSetrica {
    pub druh: DruhSetrica,
    /// po koľkých minútach nečinnosti
    pub po_min: u16,
    /// fotka albumu každých … sekúnd
    pub interval_s: u16,
    /// krátke prelínanie fotiek (predvolene vypnuté – chladný systém)
    pub prelinanie: bool,
    /// hodiny a dátum fotky na albume
    pub hodiny: bool,
}

impl Default for NastaveniaSetrica {
    fn default() -> Self {
        NastaveniaSetrica {
            druh: DruhSetrica::NocnaOrchidea,
            po_min: 10,
            interval_s: 30,
            prelinanie: false,
            hodiny: true,
        }
    }
}

/// Voľby „Zapnúť po“ (min) a „Fotka každých“ (s).
pub const SETRIC_PO_MIN: [u16; 5] = [5, 10, 15, 30, 60];
pub const SETRIC_INTERVAL_S: [u16; 5] = [10, 30, 60, 300, 900];

/// Údaje nastavení od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub struct UdajeSystemu {
    pub jazyk: Jazyk,
    /// uložená voľba; `None` = predvolená pre jazyk (`KalendarMien::zvoleny`)
    pub kalendar_mien: Option<KalendarMien>,
    pub velkost_pisma: VelkostPisma,
    pub rezimy: Vec<RezimObrazu>,
    /// poradie aktuálneho režimu v `rezimy`
    pub rezim: usize,
    /// H49: ostrosť rozhrania pri 4K; `None` = riadok sa neukáže (doska alebo televízor 4K nemá)
    pub ostrost_4k: Option<OstrostRozhrania>,
    /// meno televízora z EDID
    pub televizor: Option<String>,
    pub vystupy_zvuku: Vec<VystupZvuku>,
    pub vystup_zvuku: usize,
    pub pripojenie: Pripojenie,
    /// adresa krabičky v domácej sieti (len na obrazovke, nezapisuje sa)
    pub adresa_ip: Option<String>,
    /// verzia systému (dátum a čas zostavenia, skrátený hash)
    pub verzia: String,
    /// krabička podľa čísla („05 X96“)
    pub krabicka: String,
    pub teplota_c: Option<f32>,
    /// H68: kľúč TMDB – maska od hostiteľa („…abcd“); `None` = nezadaný
    pub api_tmdb: Option<String>,
    /// H68: služba sledovania – maska tokenu; `None` = nenastavená
    pub api_sledovanie: Option<String>,
    /// H68: meno služby sledovania z karty (`SLEDOVANIE/APLIKACIA.TXT`); `None` = „Služba sledovania“
    pub meno_sledovania: Option<String>,
    /// šetrič obrazovky (vlastník 7. 12. – rodinný album)
    pub setric: NastaveniaSetrica,
}

impl Default for UdajeSystemu {
    fn default() -> Self {
        UdajeSystemu {
            jazyk: Jazyk::default(),
            kalendar_mien: None,
            velkost_pisma: VelkostPisma::Bezne,
            rezimy: Vec::new(),
            rezim: 0,
            ostrost_4k: None,
            televizor: None,
            vystupy_zvuku: Vec::new(),
            vystup_zvuku: 0,
            pripojenie: Pripojenie::Ziadne,
            adresa_ip: None,
            verzia: String::new(),
            krabicka: String::new(),
            teplota_c: None,
            api_tmdb: None,
            api_sledovanie: None,
            meno_sledovania: None,
            setric: NastaveniaSetrica::default(),
        }
    }
}

/// Príkaz pre hostiteľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrikazSystemu {
    Jazyk(Jazyk),
    KalendarMien(KalendarMien),
    VelkostPisma(VelkostPisma),
    /// poradie režimu v `UdajeSystemu::rezimy`
    Rezim(usize),
    /// H49: ostrosť rozhrania pri 4K
    Ostrost4k(OstrostRozhrania),
    /// poradie výstupu v `UdajeSystemu::vystupy_zvuku`
    VystupZvuku(usize),
    /// otvoriť správu doplnkov LÝRY
    Doplnky,
    /// otvoriť zdroje IPTV
    ZdrojeIptv,
    /// otvoriť nastavenia servera médií (adresa, odhlásenie, jazyky; bez adresy jej zadanie – F 7456956623)
    ServerMedii,
    /// H68: zadať z telefónu alebo PC (obrazovka spárovania)
    ApiSparovanie,
    /// H68: zadať (zmeniť) token ovládačom
    ApiZadaj(DruhApi),
    /// H68: odobrať token
    ApiOdober(DruhApi),
    /// nové rozlíšenie ponechať (potvrdené v čase)
    PonechajRezim,
    /// vrátiť predchádzajúce rozlíšenie
    VratRezim,
    /// nové nastavenia šetriča obrazovky (celé – hostiteľ ich uloží)
    Setric(NastaveniaSetrica),
    Zavriet,
}

/// Odozva na udalosť.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct OdozvaSystemu {
    pub prikaz: Option<PrikazSystemu>,
    pub prekresli: Option<Obdlznik>,
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub enum UdalostSystemu {
    Udaje(Box<UdajeSystemu>),
    /// nová stupnica (zmena veľkosti písma alebo televízora)
    Stupnica(StupnicaTv),
    /// potvrdenie nového rozlíšenia: `Some(s)` = otvoriť okno alebo obnoviť odpočet, `None` = zavrieť
    PotvrdRezim(Option<u32>),
    Kluc(Kluc),
}

/// Riadok zoznamu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RiadokSystemu {
    Jazyk,
    KalendarMien,
    Format,
    Rezim,
    /// H49: ostrosť rozhrania pri 4K
    Ostrost4k,
    VelkostPisma,
    Televizor,
    VystupZvuku,
    Pripojenie,
    AdresaIp,
    Doplnky,
    ZdrojeIptv,
    ServerMedii,
    Verzia,
    Krabicka,
    Teplota,
    /// H68: zadať z telefónu alebo PC
    ApiTelefon,
    /// H68: kľúč TMDB
    ApiTmdb,
    /// H68: služba sledovania
    ApiSledovanie,
    /// šetrič obrazovky: druh, po koľkých minútach, interval fotiek, prelínanie, hodiny
    SetricDruh,
    SetricPo,
    SetricInterval,
    SetricPrelinanie,
    SetricHodiny,
}

impl RiadokSystemu {
    fn kluc(self) -> &'static str {
        match self {
            RiadokSystemu::Jazyk => "nastavenia.jazyk",
            RiadokSystemu::KalendarMien => "nastavenia.kalendar",
            RiadokSystemu::Format => "nastavenia.format",
            RiadokSystemu::Rezim => "nastavenia.rezim",
            RiadokSystemu::Ostrost4k => "nastavenia.ostrost_4k",
            RiadokSystemu::VelkostPisma => "nastavenia.velkost_pisma",
            RiadokSystemu::Televizor => "nastavenia.televizor",
            RiadokSystemu::VystupZvuku => "nastavenia.vystup_zvuku",
            RiadokSystemu::Pripojenie => "nastavenia.pripojenie",
            RiadokSystemu::AdresaIp => "nastavenia.adresa_ip",
            RiadokSystemu::Doplnky => "nastavenia.doplnky",
            RiadokSystemu::ZdrojeIptv => "nastavenia.zdroje_iptv",
            RiadokSystemu::ServerMedii => "aplikacia.server_medii",
            RiadokSystemu::Verzia => "nastavenia.verzia",
            RiadokSystemu::Krabicka => "nastavenia.krabicka",
            RiadokSystemu::Teplota => "nastavenia.teplota",
            RiadokSystemu::ApiTelefon => "nastavenia.api.telefon",
            RiadokSystemu::ApiTmdb => "nastavenia.api.tmdb",
            RiadokSystemu::ApiSledovanie => "nastavenia.api.sledovanie",
            RiadokSystemu::SetricDruh => "nastavenia.setric.druh",
            RiadokSystemu::SetricPo => "nastavenia.setric.po",
            RiadokSystemu::SetricInterval => "nastavenia.setric.interval",
            RiadokSystemu::SetricPrelinanie => "nastavenia.setric.prelinanie",
            RiadokSystemu::SetricHodiny => "nastavenia.setric.hodiny",
        }
    }
}

/// Najviac riadkov poznámky pod skupinou.
const RIADKOV_POZNAMKY: usize = 4;

/// Prvok na obrazovke: nadpis skupiny alebo riadok.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Prvok {
    Nadpis(&'static str),
    Riadok(RiadokSystemu),
    /// Poznámka pod skupinou (nedá sa zamerať) – kľúč textu; napr. uvedenie zdroja údajov o filmoch.
    Poznamka(&'static str),
}

/// Čo je otvorené nad zoznamom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OknoSystemu {
    Ziadne,
    /// výber hodnoty riadku; zameraná možnosť
    Vyber(RiadokSystemu, usize),
    /// potvrdenie rozlíšenia: sekundy do návratu, `true` = zamerané Ponechať
    PotvrdenieRezimu(u32, bool),
}

/// Obrazovka Nastavenia systému.
#[derive(Debug, Clone)]
pub struct NastaveniaSystemu {
    stupnica: StupnicaTv,
    udaje: UdajeSystemu,
    prvky: Vec<Prvok>,
    /// index zameraného prvku (vždy riadok)
    zamerany: usize,
    okno: OknoSystemu,
    posun_y: f32,
}

/// Text voľby veľkosti písma (vzdialenosť diváka v zátvorke).
fn text_velkosti(j: Jazyk, v: VelkostPisma) -> String {
    let kl = match v {
        VelkostPisma::Mensie => "nastavenia.pismo.mensie",
        VelkostPisma::Bezne => "nastavenia.pismo.bezne",
        VelkostPisma::Vacsie => "nastavenia.pismo.vacsie",
        VelkostPisma::Najvacsie => "nastavenia.pismo.najvacsie",
    };
    format!("{} ({}\u{a0}m)", texty::text(j, kl), cislo(v.vzdialenost_m() as f64, 0, j))
}

fn text_kalendara(j: Jazyk, k: KalendarMien) -> &'static str {
    texty::text(
        j,
        match k {
            KalendarMien::CeskePrednostne => "nastavenia.kalendar.cz",
            KalendarMien::SlovenskePrednostne => "nastavenia.kalendar.sk",
            KalendarMien::Ziadny => "nastavenia.kalendar.ziadny",
        },
    )
}

/// „1920 × 1080 · 60 Hz“, pri neceločíselnom obnovovaní dve desatinné miesta.
fn text_rezimu(j: Jazyk, r: &RezimObrazu) -> String {
    let hz = r.obnovovanie_mhz as f64 / 1000.0;
    let hz = if r.obnovovanie_mhz.is_multiple_of(1000) { cislo(hz, 0, j) } else { cislo(hz, 2, j) };
    let t = format!("{}\u{a0}×\u{a0}{} · {hz}\u{a0}Hz", r.sirka, r.vyska);
    if r.odporucany { format!("{t} ({})", texty::text(j, "nastavenia.odporucany")) } else { t }
}

fn text_vystupu(j: Jazyk, v: &VystupZvuku) -> String {
    let druh = texty::text(
        j,
        match v.druh {
            DruhVystupu::Hdmi => "nastavenia.zvuk.hdmi",
            DruhVystupu::Analogovy => "nastavenia.zvuk.analogovy",
            DruhVystupu::Opticky => "nastavenia.zvuk.opticky",
        },
    );
    if v.meno.is_empty() { druh.to_string() } else { format!("{druh} · {}", v.meno) }
}

impl NastaveniaSystemu {
    pub fn nove(st: StupnicaTv, u: UdajeSystemu) -> NastaveniaSystemu {
        let mut n = NastaveniaSystemu {
            stupnica: st,
            udaje: u,
            prvky: Vec::new(),
            zamerany: 0,
            okno: OknoSystemu::Ziadne,
            posun_y: 0.0,
        };
        n.zostav(None);
        n
    }

    pub fn zameranie(&self) -> Option<RiadokSystemu> {
        match self.prvky.get(self.zamerany) {
            Some(Prvok::Riadok(r)) => Some(*r),
            _ => None,
        }
    }

    pub fn okno(&self) -> OknoSystemu {
        self.okno
    }

    pub fn udaje(&self) -> &UdajeSystemu {
        &self.udaje
    }

    /// Riadky v poradí na obrazovke.
    pub fn riadky(&self) -> Vec<RiadokSystemu> {
        self.prvky
            .iter()
            .filter_map(|p| match p {
                Prvok::Riadok(r) => Some(*r),
                Prvok::Nadpis(_) | Prvok::Poznamka(_) => None,
            })
            .collect()
    }

    fn zostav(&mut self, predtym: Option<RiadokSystemu>) {
        use RiadokSystemu as R;
        let u = &self.udaje;
        let mut p = vec![
            Prvok::Nadpis("nastavenia.skupina.jazyk"),
            Prvok::Riadok(R::Jazyk),
            Prvok::Riadok(R::KalendarMien),
            Prvok::Riadok(R::Format),
            Prvok::Nadpis("nastavenia.skupina.obraz"),
        ];
        if !u.rezimy.is_empty() {
            p.push(Prvok::Riadok(R::Rezim));
        }
        if u.ostrost_4k.is_some() {
            p.push(Prvok::Riadok(R::Ostrost4k));
        }
        p.push(Prvok::Riadok(R::VelkostPisma));
        if u.televizor.is_some() {
            p.push(Prvok::Riadok(R::Televizor));
        }
        if !u.vystupy_zvuku.is_empty() {
            p.push(Prvok::Nadpis("nastavenia.skupina.zvuk"));
            p.push(Prvok::Riadok(R::VystupZvuku));
        }
        // šetrič obrazovky (vlastník 7. 12. – rodinný album): pri albume aj interval, prelínanie a hodiny
        p.push(Prvok::Nadpis("nastavenia.skupina.setric"));
        p.push(Prvok::Riadok(R::SetricDruh));
        p.push(Prvok::Riadok(R::SetricPo));
        if u.setric.druh == DruhSetrica::Album {
            p.extend([
                Prvok::Riadok(R::SetricInterval),
                Prvok::Riadok(R::SetricPrelinanie),
                Prvok::Riadok(R::SetricHodiny),
                // H164 (A, kontrola šetriča): kam dať fotky – bez nich sa ukáže Nočná orchidea
                Prvok::Poznamka("nastavenia.setric.album.poznamka"),
            ]);
        }
        p.push(Prvok::Nadpis("nastavenia.skupina.siet"));
        p.push(Prvok::Riadok(R::Pripojenie));
        if u.adresa_ip.is_some() {
            p.push(Prvok::Riadok(R::AdresaIp));
        }
        p.extend([
            Prvok::Nadpis("nastavenia.skupina.zdroje"),
            Prvok::Riadok(R::ServerMedii),
            Prvok::Riadok(R::Doplnky),
            Prvok::Riadok(R::ZdrojeIptv),
            // H68: API tokeny – zadanie z telefónu alebo PC, TMDB, služba sledovania; poznámka o troch spôsoboch
            Prvok::Nadpis("nastavenia.skupina.api"),
            Prvok::Riadok(R::ApiTelefon),
            Prvok::Riadok(R::ApiTmdb),
            Prvok::Riadok(R::ApiSledovanie),
            Prvok::Poznamka("nastavenia.api.poznamka"),
            Prvok::Nadpis("nastavenia.skupina.o_systeme"),
            Prvok::Riadok(R::Verzia),
            Prvok::Riadok(R::Krabicka),
        ]);
        if u.teplota_c.is_some() {
            p.push(Prvok::Riadok(R::Teplota));
        }
        // H64 (A 7488953200): podmienky TMDB – veta o použití rozhrania (plagáty a údaje o filmoch)
        p.push(Prvok::Poznamka("nastavenia.tmdb"));
        self.prvky = p;
        self.zamerany = predtym
            .and_then(|r| self.prvky.iter().position(|x| *x == Prvok::Riadok(r)))
            .or_else(|| self.prvky.iter().position(|x| matches!(x, Prvok::Riadok(_))))
            .unwrap_or(0);
        if let OknoSystemu::Vyber(r, _) = self.okno
            && !self.prvky.contains(&Prvok::Riadok(r))
        {
            self.okno = OknoSystemu::Ziadne;
        }
        self.posun();
    }

    // ------------------------------------------------------------------------------------------ rozloženie

    fn vyska_riadku(&self) -> f32 {
        let st = &self.stupnica;
        st.rozmer(80.0).max((HORE - DOLE) * st.text.velkost + st.rozmer(24.0))
    }

    fn vyska_nadpisu(&self) -> f32 {
        let st = &self.stupnica;
        (HORE - DOLE) * st.popis.velkost + st.rozmer(40.0)
    }

    /// Poznámka: najviac [`RIADKOV_POZNAMKY`] riadkov popisu pod sebou.
    fn vyska_poznamky(&self) -> f32 {
        let st = &self.stupnica;
        st.rozmer(16.0) + RIADKOV_POZNAMKY as f32 * rozstup_riadkov(st.popis)
    }

    /// H41: riadkov na obrazovke (strana pri CH± / Page Up / Page Down) – bez nadpisov skupín, najmenej 1.
    fn riadkov_na_obrazovke(&self) -> usize {
        let vyska = H - TV_OKRAJ_Y - 8.0 - self.hore();
        ((vyska / (self.vyska_riadku() + self.stupnica.rozmer(8.0))).floor() as usize).max(1)
    }

    /// H41: možností výberu na obrazovke (rovnaký výpočet ako kreslenie výberu).
    fn vidno_vyberu(&self) -> usize {
        let (st, o) = (&self.stupnica, self.oblast_vyberu());
        let rh = (HORE - DOLE) * st.text.velkost + st.rozmer(24.0);
        (((o.h - 16.0 - 2.0 * st.rozmer(24.0)) / rh).floor() as usize).max(1)
    }

    /// Horný okraj zoznamu (pod nadpisom obrazovky).
    fn hore(&self) -> f32 {
        TV_OKRAJ_Y + (HORE - DOLE) * self.stupnica.nadpis.velkost + self.stupnica.rozmer(24.0)
    }

    /// Šírka zoznamu (vľavo; vpravo ostane miesto pre výber – režim obrazu s „odporúčané“ sa doň zmestí).
    fn sirka(&self) -> f32 {
        self.stupnica.rozmer(900.0).min(W - 2.0 * TV_OKRAJ_X)
    }

    fn prvok(&self, i: usize) -> Obdlznik {
        let mut y = self.hore();
        for (j, p) in self.prvky.iter().enumerate() {
            let h = match p {
                Prvok::Nadpis(_) => self.vyska_nadpisu(),
                Prvok::Riadok(_) => self.vyska_riadku(),
                Prvok::Poznamka(_) => self.vyska_poznamky(),
            };
            if j == i {
                return Obdlznik::novy(TV_OKRAJ_X, y, self.sirka(), h);
            }
            y += h + match p {
                Prvok::Riadok(_) => self.stupnica.rozmer(8.0),
                Prvok::Nadpis(_) | Prvok::Poznamka(_) => 0.0,
            };
        }
        Obdlznik::novy(TV_OKRAJ_X, y, self.sirka(), 0.0)
    }

    fn na_obrazovke(&self, i: usize) -> Obdlznik {
        let o = self.prvok(i);
        Obdlznik::novy(o.x, o.y - self.posun_y, o.w, o.h)
    }

    /// Posun, aby bol zameraný riadok (s nadpisom skupiny nad ním, ak je) celý v bezpečnej ploche.
    fn posun(&mut self) {
        let o = self.prvok(self.zamerany);
        let hore = if self.zamerany > 0 && matches!(self.prvky[self.zamerany - 1], Prvok::Nadpis(_)) {
            self.prvok(self.zamerany - 1).y
        } else {
            o.y
        };
        let dole = H - TV_OKRAJ_Y - 8.0;
        // poznámky hneď pod zameraným riadkom (posledným v zozname) sa ukážu s ním, ak sa zmestia
        let mut spodok = o.y + o.h;
        for i in self.zamerany + 1..self.prvky.len() {
            if !matches!(self.prvky[i], Prvok::Poznamka(_)) {
                break;
            }
            let p = self.prvok(i);
            if p.y + p.h - hore <= dole - self.hore() {
                spodok = p.y + p.h;
            }
        }
        if hore - self.posun_y < self.hore() {
            self.posun_y = (hore - self.hore()).max(0.0);
        } else if spodok - self.posun_y > dole {
            self.posun_y = spodok - dole;
        }
    }

    /// Možnosti výberu riadku (texty) a vybraná; prázdne = riadok nemá výber.
    fn moznosti(&self, j: Jazyk, r: RiadokSystemu) -> (Vec<String>, usize) {
        let u = &self.udaje;
        match r {
            RiadokSystemu::Jazyk => (
                Jazyk::VSETKY.iter().map(|x| x.nazov().to_string()).collect(),
                Jazyk::VSETKY.iter().position(|x| *x == u.jazyk).unwrap_or(0),
            ),
            RiadokSystemu::KalendarMien => {
                let k = KalendarMien::zvoleny(u.kalendar_mien, u.jazyk);
                (
                    KalendarMien::VSETKY.iter().map(|x| text_kalendara(j, *x).to_string()).collect(),
                    KalendarMien::VSETKY.iter().position(|x| *x == k).unwrap_or(0),
                )
            }
            RiadokSystemu::VelkostPisma => (
                VelkostPisma::VSETKY.iter().map(|v| text_velkosti(j, *v)).collect(),
                VelkostPisma::VSETKY.iter().position(|v| *v == u.velkost_pisma).unwrap_or(1),
            ),
            RiadokSystemu::Rezim => {
                (u.rezimy.iter().map(|r| text_rezimu(j, r)).collect(), u.rezim.min(u.rezimy.len().max(1) - 1))
            }
            RiadokSystemu::Ostrost4k => match u.ostrost_4k {
                Some(o) => (
                    OstrostRozhrania::VSETKY.iter().map(|x| texty::text(j, x.kluc()).to_string()).collect(),
                    OstrostRozhrania::VSETKY.iter().position(|x| *x == o).unwrap_or(0),
                ),
                None => (Vec::new(), 0),
            },
            RiadokSystemu::VystupZvuku if u.vystupy_zvuku.len() > 1 => (
                u.vystupy_zvuku.iter().map(|v| text_vystupu(j, v)).collect(),
                u.vystup_zvuku.min(u.vystupy_zvuku.len() - 1),
            ),
            RiadokSystemu::SetricDruh => (
                ["nastavenia.setric.nocna", "nastavenia.setric.album"]
                    .map(|k| texty::text(j, k).to_string())
                    .to_vec(),
                usize::from(u.setric.druh == DruhSetrica::Album),
            ),
            RiadokSystemu::SetricPo => (
                SETRIC_PO_MIN
                    .iter()
                    .map(|m| texty::text_s(j, "nastavenia.setric.min", &[("n", &m.to_string())]))
                    .collect(),
                SETRIC_PO_MIN.iter().position(|&m| m == u.setric.po_min).unwrap_or(1),
            ),
            RiadokSystemu::SetricInterval => (
                SETRIC_INTERVAL_S
                    .iter()
                    .map(|&sek| {
                        if sek < 60 {
                            texty::text_s(j, "nastavenia.setric.s", &[("n", &sek.to_string())])
                        } else {
                            texty::text_s(j, "nastavenia.setric.min", &[("n", &(sek / 60).to_string())])
                        }
                    })
                    .collect(),
                SETRIC_INTERVAL_S.iter().position(|&x| x == u.setric.interval_s).unwrap_or(1),
            ),
            RiadokSystemu::SetricPrelinanie | RiadokSystemu::SetricHodiny => {
                let zap =
                    if r == RiadokSystemu::SetricPrelinanie { u.setric.prelinanie } else { u.setric.hodiny };
                (
                    ["nastavenia.setric.zapnute", "nastavenia.setric.vypnute"]
                        .map(|k| texty::text(j, k).to_string())
                        .to_vec(),
                    usize::from(!zap),
                )
            }
            // H68: úkony (nie voľby) – žiadna vybraná (`usize::MAX`), Odobrať len pri zadanom
            RiadokSystemu::ApiTmdb | RiadokSystemu::ApiSledovanie => {
                let zadany = if r == RiadokSystemu::ApiTmdb { &u.api_tmdb } else { &u.api_sledovanie };
                let mut m = vec![
                    texty::text(
                        j,
                        if zadany.is_some() { "nastavenia.api.zmenit" } else { "nastavenia.api.zadat" },
                    )
                    .to_string(),
                ];
                if zadany.is_some() {
                    m.push(texty::text(j, "nastavenia.api.odobrat").to_string());
                }
                (m, usize::MAX)
            }
            _ => (Vec::new(), 0),
        }
    }

    /// Hodnota riadku vpravo.
    fn hodnota(&self, j: Jazyk, r: RiadokSystemu) -> Option<String> {
        let u = &self.udaje;
        if r == RiadokSystemu::Rezim {
            // v riadku bez „odporúčané“ (to je vo výbere) – hodnota sa zmestí aj pri väčšom písme
            return u.rezimy.get(u.rezim).map(|x| text_rezimu(j, &RezimObrazu { odporucany: false, ..*x }));
        }
        let (m, i) = self.moznosti(j, r);
        if let Some(h) = m.into_iter().nth(i) {
            return Some(h);
        }
        match r {
            RiadokSystemu::Format => {
                Some(format!("{} · {}", datum_cislami(2026, 12, 24, j), cislo(1234.5, 1, j)))
            }
            RiadokSystemu::Televizor => u.televizor.clone(),
            RiadokSystemu::VystupZvuku => u.vystupy_zvuku.first().map(|v| text_vystupu(j, v)),
            RiadokSystemu::Pripojenie => Some(match &u.pripojenie {
                Pripojenie::Ziadne => texty::text(j, "nastavenia.siet.ziadne").to_string(),
                Pripojenie::Ethernet { rychlost_mbit: None } => {
                    texty::text(j, "nastavenia.siet.ethernet").to_string()
                }
                Pripojenie::Ethernet { rychlost_mbit: Some(m) } => {
                    format!(
                        "{} · {}\u{a0}Mbit/s",
                        texty::text(j, "nastavenia.siet.ethernet"),
                        cislo(*m as f64, 0, j)
                    )
                }
                Pripojenie::Wifi { siet, signal } => match signal {
                    Some(s) => format!("Wi-Fi · {siet} · {}\u{a0}%", (*s).min(100)),
                    None => format!("Wi-Fi · {siet}"),
                },
            }),
            RiadokSystemu::AdresaIp => u.adresa_ip.clone(),
            RiadokSystemu::Verzia => Some(u.verzia.clone()).filter(|v| !v.is_empty()),
            RiadokSystemu::Krabicka => Some(u.krabicka.clone()).filter(|v| !v.is_empty()),
            RiadokSystemu::Teplota => u.teplota_c.map(|t| format!("{}\u{a0}°C", cislo(t as f64, 0, j))),
            RiadokSystemu::ApiTmdb => Some(crate::api_tokeny::text_stavu(j, u.api_tmdb.as_deref())),
            RiadokSystemu::ApiSledovanie => {
                Some(crate::api_tokeny::text_stavu(j, u.api_sledovanie.as_deref()))
            }
            _ => None,
        }
    }

    /// H68: meno riadka – služba sledovania s menom z karty, ostatné z katalógu.
    fn nazov(&self, j: Jazyk, r: RiadokSystemu) -> &str {
        match (r, &self.udaje.meno_sledovania) {
            (RiadokSystemu::ApiSledovanie, Some(m)) if !m.trim().is_empty() => m.as_str(),
            _ => texty::text(j, r.kluc()),
        }
    }

    /// Riadok má výber vpravo.
    fn ma_vyber(&self, r: RiadokSystemu) -> bool {
        !self.moznosti(Jazyk::Sk, r).0.is_empty()
    }

    fn oblast_vyberu(&self) -> Obdlznik {
        let x = TV_OKRAJ_X + self.sirka() + self.stupnica.rozmer(32.0);
        let w = (W - TV_OKRAJ_X - x).max(self.stupnica.rozmer(400.0));
        let x = (W - TV_OKRAJ_X - w).min(x);
        Obdlznik::novy(x - 8.0, TV_OKRAJ_Y - 8.0, w + 16.0, H - 2.0 * TV_OKRAJ_Y + 16.0)
    }

    fn cela() -> Option<Obdlznik> {
        Some(Obdlznik::novy(0.0, 0.0, W, H))
    }

    // ------------------------------------------------------------------------------------------ udalosti

    pub fn udalost(&mut self, u: UdalostSystemu) -> OdozvaSystemu {
        match u {
            UdalostSystemu::Udaje(u) => {
                let predtym = self.zameranie();
                self.udaje = *u;
                self.zostav(predtym);
                OdozvaSystemu { prikaz: None, prekresli: Self::cela() }
            }
            UdalostSystemu::Stupnica(st) => {
                let predtym = self.zameranie();
                self.stupnica = st;
                self.posun_y = 0.0;
                self.zostav(predtym);
                OdozvaSystemu { prikaz: None, prekresli: Self::cela() }
            }
            UdalostSystemu::PotvrdRezim(Some(s)) => {
                // predvolene Vrátiť – náhodné OK pri čiernej obrazovke nepotvrdí
                let ponechat = match self.okno {
                    OknoSystemu::PotvrdenieRezimu(_, p) => p,
                    _ => false,
                };
                let bolo = matches!(self.okno, OknoSystemu::PotvrdenieRezimu(..));
                self.okno = OknoSystemu::PotvrdenieRezimu(s, ponechat);
                // otvorenie prekreslí všetko (stmavenie), odpočet len okno
                OdozvaSystemu {
                    prikaz: None,
                    prekresli: if bolo { Some(self.oblast_potvrdenia()) } else { Self::cela() },
                }
            }
            UdalostSystemu::PotvrdRezim(None) => {
                if !matches!(self.okno, OknoSystemu::PotvrdenieRezimu(..)) {
                    return OdozvaSystemu::default();
                }
                self.okno = OknoSystemu::Ziadne;
                OdozvaSystemu { prikaz: None, prekresli: Self::cela() }
            }
            UdalostSystemu::Kluc(k) => self.kluc(k),
        }
    }

    /// Rozmer okna potvrdenia (šírka, výška) a riadky textu.
    fn rozmer_potvrdenia(&self, k: &Kreslic, j: Jazyk, s: u32) -> (f32, f32, Vec<String>) {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let w = r(1000.0).min(W - 2.0 * TV_OKRAJ_X);
        let p = r(48.0);
        let mut riadky =
            prvky_tv::zalom(k, texty::text(j, "nastavenia.potvrdenie.otazka"), w - 2.0 * p, st.nadpis);
        let n_nadpis = riadky.len();
        let popis = texty::text_s(j, "nastavenia.potvrdenie.popis", &[("s", &s.to_string())]);
        riadky.extend(prvky_tv::zalom(k, &popis, w - 2.0 * p, st.text));
        let th = r(72.0).max((HORE - DOLE) * st.text.velkost + r(16.0));
        let h = 2.0 * p
            + n_nadpis as f32 * prvky_tv::rozstup_riadkov(st.nadpis)
            + (riadky.len() - n_nadpis) as f32 * prvky_tv::rozstup_riadkov(st.text)
            + r(16.0)
            + r(32.0)
            + th;
        (w, h.min(H - 2.0 * TV_OKRAJ_Y), riadky)
    }

    /// Oblasť okna potvrdenia (s rezervou na rámik zamerania) – pri odpočte sa prekreslí len ona. Výška sa počíta
    /// pre najdlhší text odpočtu (dve číslice), aby sa oblasť medzi sekundami nemenila.
    fn oblast_potvrdenia(&self) -> Obdlznik {
        let k = Kreslic::novy(1.0, 1.0, 1.0, 0);
        let h = Jazyk::VSETKY.iter().map(|j| self.rozmer_potvrdenia(&k, *j, 88).1).fold(0.0, f32::max);
        let w = self.stupnica.rozmer(1000.0).min(W - 2.0 * TV_OKRAJ_X);
        let d = 16.0;
        Obdlznik::novy((W - w) / 2.0 - d, (H - h) / 2.0 - d, w + 2.0 * d, h + 2.0 * d)
    }

    fn vyber(&mut self, r: RiadokSystemu, i: usize) -> PrikazSystemu {
        let u = &mut self.udaje;
        match r {
            RiadokSystemu::Jazyk => {
                u.jazyk = Jazyk::VSETKY[i.min(2)];
                PrikazSystemu::Jazyk(u.jazyk)
            }
            RiadokSystemu::KalendarMien => {
                let k = KalendarMien::VSETKY[i.min(2)];
                u.kalendar_mien = Some(k);
                PrikazSystemu::KalendarMien(k)
            }
            RiadokSystemu::VelkostPisma => {
                u.velkost_pisma = VelkostPisma::VSETKY[i.min(3)];
                PrikazSystemu::VelkostPisma(u.velkost_pisma)
            }
            RiadokSystemu::Rezim => {
                u.rezim = i;
                PrikazSystemu::Rezim(i)
            }
            RiadokSystemu::Ostrost4k => {
                let o = OstrostRozhrania::VSETKY[i.min(1)];
                u.ostrost_4k = Some(o);
                PrikazSystemu::Ostrost4k(o)
            }
            RiadokSystemu::SetricDruh
            | RiadokSystemu::SetricPo
            | RiadokSystemu::SetricInterval
            | RiadokSystemu::SetricPrelinanie
            | RiadokSystemu::SetricHodiny => {
                let n = &mut u.setric;
                match r {
                    RiadokSystemu::SetricDruh => {
                        n.druh = if i == 1 { DruhSetrica::Album } else { DruhSetrica::NocnaOrchidea }
                    }
                    RiadokSystemu::SetricPo => n.po_min = SETRIC_PO_MIN[i.min(SETRIC_PO_MIN.len() - 1)],
                    RiadokSystemu::SetricInterval => {
                        n.interval_s = SETRIC_INTERVAL_S[i.min(SETRIC_INTERVAL_S.len() - 1)]
                    }
                    RiadokSystemu::SetricPrelinanie => n.prelinanie = i == 0,
                    _ => n.hodiny = i == 0,
                }
                let nove = *n;
                // pri albume pribudnú riadky (interval, prelínanie, hodiny)
                if r == RiadokSystemu::SetricDruh {
                    self.zostav(Some(r));
                }
                PrikazSystemu::Setric(nove)
            }
            // H68: Zadať (Zmeniť) ovládačom / Odobrať
            RiadokSystemu::ApiTmdb | RiadokSystemu::ApiSledovanie => {
                let d = if r == RiadokSystemu::ApiTmdb { DruhApi::Tmdb } else { DruhApi::Sledovanie };
                if i == 0 { PrikazSystemu::ApiZadaj(d) } else { PrikazSystemu::ApiOdober(d) }
            }
            _ => {
                u.vystup_zvuku = i;
                PrikazSystemu::VystupZvuku(i)
            }
        }
    }

    fn kluc(&mut self, k: Kluc) -> OdozvaSystemu {
        let nic = OdozvaSystemu::default();
        if let OknoSystemu::PotvrdenieRezimu(s, ponechat) = self.okno {
            return match k {
                Kluc::Vlavo | Kluc::Vpravo => {
                    self.okno = OknoSystemu::PotvrdenieRezimu(s, !ponechat);
                    OdozvaSystemu { prikaz: None, prekresli: Some(self.oblast_potvrdenia()) }
                }
                Kluc::Ok | Kluc::Spat => {
                    self.okno = OknoSystemu::Ziadne;
                    let prikaz = if k == Kluc::Ok && ponechat {
                        PrikazSystemu::PonechajRezim
                    } else {
                        PrikazSystemu::VratRezim
                    };
                    OdozvaSystemu { prikaz: Some(prikaz), prekresli: Self::cela() }
                }
                _ => nic,
            };
        }
        if let OknoSystemu::Vyber(r, i) = self.okno {
            let n = self.moznosti(Jazyk::Sk, r).0.len();
            match k {
                Kluc::Hore if i > 0 => self.okno = OknoSystemu::Vyber(r, i - 1),
                Kluc::Dole if i + 1 < n => self.okno = OknoSystemu::Vyber(r, i + 1),
                // skok na písmeno vo výbere (mená v jazyku obrazovky) – `tv::zoznam`
                k if crate::zoznam::je_skok(k) => {
                    let (m, _) = self.moznosti(self.udaje.jazyk, r);
                    match crate::zoznam::skok(m.iter().map(|x| x.as_str()), i, k) {
                        Some(n) if n != i => self.okno = OknoSystemu::Vyber(r, n),
                        _ => return nic,
                    }
                }
                // H41: o stranu (CH±, Page Up / Page Down), prvá / posledná (Home / End) – `tv::zoznam`
                k if crate::zoznam::je_presun(k) => match crate::zoznam::presun(k, i, n, self.vidno_vyberu())
                {
                    Some(n) if n != i => self.okno = OknoSystemu::Vyber(r, n),
                    _ => return nic,
                },
                Kluc::Ok => {
                    let prikaz = self.vyber(r, i);
                    self.okno = OknoSystemu::Ziadne;
                    return OdozvaSystemu { prikaz: Some(prikaz), prekresli: Self::cela() };
                }
                Kluc::Spat | Kluc::Vlavo => {
                    self.okno = OknoSystemu::Ziadne;
                    return OdozvaSystemu { prikaz: None, prekresli: Self::cela() };
                }
                _ => return nic,
            }
            return OdozvaSystemu { prikaz: None, prekresli: Some(self.oblast_vyberu()) };
        }
        let stary = (self.zamerany, self.posun_y);
        match k {
            Kluc::Hore | Kluc::Dole => {
                let smer: isize = if k == Kluc::Hore { -1 } else { 1 };
                let mut i = self.zamerany as isize + smer;
                while i >= 0 && (i as usize) < self.prvky.len() {
                    if matches!(self.prvky[i as usize], Prvok::Riadok(_)) {
                        self.zamerany = i as usize;
                        break;
                    }
                    i += smer;
                }
                self.posun();
            }
            Kluc::Ok => {
                let Some(r) = self.zameranie() else { return nic };
                return match r {
                    RiadokSystemu::Doplnky => {
                        OdozvaSystemu { prikaz: Some(PrikazSystemu::Doplnky), prekresli: None }
                    }
                    RiadokSystemu::ZdrojeIptv => {
                        OdozvaSystemu { prikaz: Some(PrikazSystemu::ZdrojeIptv), prekresli: None }
                    }
                    RiadokSystemu::ServerMedii => {
                        OdozvaSystemu { prikaz: Some(PrikazSystemu::ServerMedii), prekresli: None }
                    }
                    RiadokSystemu::ApiTelefon => {
                        OdozvaSystemu { prikaz: Some(PrikazSystemu::ApiSparovanie), prekresli: None }
                    }
                    r if self.ma_vyber(r) => {
                        let (m, i) = self.moznosti(Jazyk::Sk, r);
                        // H68: úkony nemajú vybranú – zameraný prvý
                        let i = if i < m.len() { i } else { 0 };
                        self.okno = OknoSystemu::Vyber(r, i);
                        // riadok stratí rámik a dostane zvýraznenie, vpravo sa otvorí výber
                        let o = self.na_obrazovke(self.zamerany);
                        let riadok = Obdlznik::novy(o.x - 12.0, o.y - 12.0, o.w + 24.0, o.h + 24.0);
                        OdozvaSystemu { prikaz: None, prekresli: Some(riadok.spoj(&self.oblast_vyberu())) }
                    }
                    _ => nic,
                };
            }
            Kluc::Spat => return OdozvaSystemu { prikaz: Some(PrikazSystemu::Zavriet), prekresli: None },
            // H41: o stranu (CH±, Page Up / Page Down) a prvý / posledný riadok (Home / End) – nadpisy skupín sa
            // preskočia (`tv::zoznam`)
            k if crate::zoznam::je_presun(k) => {
                let riadky: Vec<usize> =
                    (0..self.prvky.len()).filter(|&i| matches!(self.prvky[i], Prvok::Riadok(_))).collect();
                let od = riadky.iter().position(|&i| i == self.zamerany).unwrap_or(0);
                let n = crate::zoznam::presun(k, od, riadky.len(), self.riadkov_na_obrazovke());
                let Some(n) = n else { return nic };
                self.zamerany = riadky[n];
                self.posun();
            }
            // skok na písmeno podľa mena riadka (Jazyk, Kalendár mien, …) – `tv::zoznam`
            k if crate::zoznam::je_skok(k) => {
                let j = self.udaje.jazyk;
                let riadky: Vec<(usize, &str)> = self
                    .prvky
                    .iter()
                    .enumerate()
                    .filter_map(|(i, p)| match p {
                        Prvok::Riadok(r) => Some((i, self.nazov(j, *r))),
                        Prvok::Nadpis(_) | Prvok::Poznamka(_) => None,
                    })
                    .collect();
                let od = riadky.iter().position(|(i, _)| *i == self.zamerany).unwrap_or(0);
                let Some(n) = crate::zoznam::skok(riadky.iter().map(|x| x.1), od, k) else { return nic };
                self.zamerany = riadky[n].0;
                self.posun();
            }
            _ => return nic,
        }
        if (self.zamerany, self.posun_y) == stary {
            return nic;
        }
        if self.posun_y != stary.1 {
            return OdozvaSystemu { prikaz: None, prekresli: Self::cela() };
        }
        let a = self.na_obrazovke(stary.0);
        let b = self.na_obrazovke(self.zamerany);
        let d = 12.0;
        let o = a.spoj(&b);
        OdozvaSystemu {
            prikaz: None,
            prekresli: Some(Obdlznik::novy(o.x - d, o.y - d, o.w + 2.0 * d, o.h + 2.0 * d)),
        }
    }

    // ------------------------------------------------------------------------------------------ kreslenie

    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let mut k = Kreslic::novy(W, H, mierka, t.okolie);
        prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None);
        k.text(
            texty::text(j, "nastavenia.nadpis"),
            TV_OKRAJ_X,
            TV_OKRAJ_Y + HORE * st.nadpis.velkost,
            st.nadpis,
            t.text,
        );
        let hore = self.hore();
        let sirka = self.sirka();
        let p = r(28.0);
        for (i, prvok) in self.prvky.iter().enumerate() {
            let o = self.na_obrazovke(i);
            // len celé prvky v bezpečnej ploche pod nadpisom
            if o.y < hore - 0.5 || o.y + o.h > H - TV_OKRAJ_Y + 0.5 {
                continue;
            }
            match prvok {
                Prvok::Nadpis(kl) => {
                    // nadpis skupiny len s jej prvým riadkom (nie osamotený dole)
                    let dalsi = self.na_obrazovke(i + 1);
                    if dalsi.y + dalsi.h > H - TV_OKRAJ_Y + 0.5 {
                        continue;
                    }
                    let z = o.y + o.h - r(12.0) + DOLE * st.popis.velkost;
                    k.text(&skrat(&k, texty::text(j, kl), sirka, st.popis), o.x, z, st.popis, t.text_druhy);
                }
                Prvok::Poznamka(kl) => {
                    let mut z = o.y + r(16.0) + HORE * st.popis.velkost;
                    for riadok in
                        prvky_tv::zalom(&k, texty::text(j, kl), sirka, st.popis).iter().take(RIADKOV_POZNAMKY)
                    {
                        k.text(riadok, o.x, z, st.popis, t.text_druhy);
                        z += rozstup_riadkov(st.popis);
                    }
                }
                Prvok::Riadok(rd) => {
                    let zamerany = i == self.zamerany && self.okno == OknoSystemu::Ziadne;
                    let vybrany = matches!(self.okno, OknoSystemu::Vyber(x, _) if x == *rd);
                    let fill = if zamerany {
                        zmiesaj(t.plocha_vyssia, t.akcent, 70)
                    } else if vybrany {
                        zmiesaj(t.plocha_vyssia, t.akcent, 30)
                    } else {
                        t.plocha_vyssia
                    };
                    k.obdlznik(o.x, o.y, o.w, o.h, R_VELKE, fill);
                    let nazov = self.nazov(j, *rd);
                    let z = zakladna_v_strede(o.y, o.h, st.text);
                    // odkaz na inú obrazovku má vpravo „Otvoriť“, hodnota dostane najviac 55 % šírky
                    let hodnota = match rd {
                        RiadokSystemu::Doplnky
                        | RiadokSystemu::ZdrojeIptv
                        | RiadokSystemu::ServerMedii
                        | RiadokSystemu::ApiTelefon => Some(texty::text(j, "nastavenia.otvorit").to_string()),
                        _ => self.hodnota(j, *rd).map(|h| skrat(&k, &h, (o.w - 2.0 * p) * 0.55, st.text)),
                    };
                    let w_h = hodnota.as_ref().map_or(0.0, |h| k.sirka(h, st.text) + r(24.0));
                    k.text(&skrat(&k, nazov, o.w - 2.0 * p - w_h, st.text), o.x + p, z, st.text, t.text);
                    if let Some(h) = hodnota {
                        // na ploche riadku má sivý text malý kontrast – hodnota v plnej farbe textu
                        k.text_vpravo(&h, o.x + o.w - p, z, st.text, t.text);
                    }
                    if zamerany {
                        prvky_tv::zameranie(&mut k, t, o.x, o.y, o.w, o.h, R_VELKE);
                    }
                }
            }
        }
        // posuvník vpravo od zoznamu – zoznam pokračuje (vlastník 5. 12.)
        let dole = H - TV_OKRAJ_Y - 8.0;
        let koniec = self.prvky.len().checked_sub(1).map_or(hore, |i| {
            let o = self.prvok(i);
            o.y + o.h
        });
        prvky_tv::posuvnik(
            &mut k,
            t,
            TV_OKRAJ_X + sirka + r(16.0),
            hore,
            r(prvky_tv::SIRKA_POSUVNIKA),
            dole - hore,
            self.posun_y,
            dole - hore,
            koniec - hore,
        );
        match self.okno {
            OknoSystemu::Vyber(rd, zam) => self.kresli_vyber(&mut k, v, rd, zam),
            OknoSystemu::PotvrdenieRezimu(s, ponechat) => self.kresli_potvrdenie(&mut k, v, s, ponechat),
            OknoSystemu::Ziadne => {}
        }
        k
    }

    fn kresli_potvrdenie(&self, k: &mut Kreslic, v: &Vzhlad, s: u32, ponechat: bool) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        k.obdlznik_a(0.0, 0.0, W, H, 0.0, 0x000000, 140.0);
        let (w, h, riadky) = self.rozmer_potvrdenia(k, j, s);
        let n_nadpis =
            prvky_tv::zalom(k, texty::text(j, "nastavenia.potvrdenie.otazka"), w - 2.0 * r(48.0), st.nadpis)
                .len();
        let p = r(48.0);
        let (x, y) = ((W - w) / 2.0, (H - h) / 2.0);
        // nepriehľadný panel – sklo nad stmaveným obrazom by text stlmilo
        k.obdlznik(x, y, w, h, R_VELKE, t.plocha);
        k.ram_dnu(x, y, w, h, R_VELKE, 2.0, t.okraj_silny);
        let mut z = y + p;
        for (i, riadok) in riadky.iter().enumerate() {
            let rez = if i < n_nadpis { st.nadpis } else { st.text };
            k.text(riadok, x + p, z + HORE * rez.velkost, rez, t.text);
            z += prvky_tv::rozstup_riadkov(rez);
            if i + 1 == n_nadpis {
                // medzera medzi otázkou a vysvetlením
                z += r(16.0);
            }
        }
        let th = r(72.0).max((HORE - DOLE) * st.text.velkost + r(16.0));
        let ty = y + h - p - th;
        let mut tx = x + p;
        for (i, kl) in ["nastavenia.potvrdenie.ponechat", "nastavenia.potvrdenie.vratit"].iter().enumerate() {
            let s = texty::text(j, kl);
            let tw = k.sirka(s, st.text) + r(64.0);
            let zamerany = (i == 0) == ponechat;
            let fill = if zamerany { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha_vyssia };
            k.obdlznik(tx, ty, tw, th, th / 2.0, fill);
            k.text_v_strede(s, tx, tw, zakladna_v_strede(ty, th, st.text), st.text, t.text);
            if zamerany {
                prvky_tv::zameranie(k, t, tx, ty, tw, th, th / 2.0);
            }
            tx += tw + r(24.0);
        }
    }

    fn kresli_vyber(&self, k: &mut Kreslic, v: &Vzhlad, rd: RiadokSystemu, zam: usize) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let (moznosti, vybrana) = self.moznosti(j, rd);
        if moznosti.is_empty() {
            return;
        }
        let o = self.oblast_vyberu();
        let (x, y0, w, h) = (o.x + 8.0, o.y + 8.0, o.w - 16.0, o.h - 16.0);
        let p = r(24.0);
        let rh = (HORE - DOLE) * st.text.velkost + r(24.0);
        let vidno = self.vidno_vyberu();
        let n = moznosti.len();
        let pocet = n.min(vidno);
        let od = zam.saturating_sub(pocet - 1).min(n - pocet);
        let vyska = pocet as f32 * rh + 2.0 * p;
        let y = y0 + (h - vyska).max(0.0) / 2.0;
        k.obdlznik(x, y, w, vyska, R_VELKE, t.okolie);
        k.ram_dnu(x, y, w, vyska, R_VELKE, 2.0, t.okraj_silny);
        let vyber = zmiesaj(t.plocha_vyssia, t.akcent, 70);
        for (i, text) in moznosti.iter().enumerate().skip(od).take(pocet) {
            let ry = y + p + (i - od) as f32 * rh;
            let (rx, rw) = (x + p / 2.0, w - p);
            let zamerany = i == zam;
            if zamerany {
                k.obdlznik(rx, ry, rw, rh - r(6.0), r(12.0), vyber);
            }
            let rk = (st.text.velkost * 0.42).round();
            let (cx, cy) = (rx + p / 2.0 + rk, ry + (rh - r(6.0)) / 2.0);
            if i == vybrana {
                k.kruh(cx, cy, rk, t.text);
            } else {
                let hr = r(4.0).max(3.0);
                k.ram(
                    cx - rk + hr / 2.0,
                    cy - rk + hr / 2.0,
                    2.0 * rk - hr,
                    2.0 * rk - hr,
                    rk - hr / 2.0,
                    hr,
                    t.text,
                );
            }
            let tx = cx + rk + r(16.0);
            k.text(
                &skrat(k, text, rx + rw - p / 2.0 - tx, st.text),
                tx,
                zakladna_v_strede(ry, rh - r(6.0), st.text),
                st.text,
                t.text,
            );
            if zamerany {
                prvky_tv::zameranie(k, t, rx, ry, rw, rh - r(6.0), r(12.0));
            }
        }
    }
}
