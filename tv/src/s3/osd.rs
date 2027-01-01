//! Ovládanie prehrávania na obrazovke (OSD) pre film zo servera médií S3.
//!
//! Panel dole: názov a podnázov, časová os (uplynulý čas, zvyšok, posun ovládačom), tlačidlá O 10 s späť,
//! Prehrať/Pozastaviť, O 10 s dopredu, prípadne Preskočiť úvod (zhrnutie) a Ďalší diel podľa plánu servera, Zvuk
//! a Titulky so zoznamom stôp vpravo nad panelom.
//!
//! **H421 (posudok Fable 25. 12., bod 4 – zmena zvuku 6 stlačení, titulkov 7):** okno **Zvuk a titulky** – dva
//! stĺpce vedľa seba (zvukové stopy, titulky), otvorí ho ▲ (pri skrytom OSD aj na časovej osi), žlté tlačidlo
//! ([`UdalostOsd::ZvukATitulky`]), tlačidlo Titulky ([`UdalostOsd::Titulky`] – stĺpec titulkov) a tlačidlo zvuku
//! ([`UdalostOsd::DalsiZvuk`] – rovno ďalšia stopa ako pri živej stanici, okno na chvíľu ukáže, ktorá hrá). Zvuk =
//! ▲ ▼ OK (3 stlačenia), titulky = ▲ ▶ ▼ OK (4). ◀ ▶ prechádzajú medzi stĺpcami, OK vyberie a zavrie, Späť zavrie;
//! okno otvorené pri skrytom OSD sa zavrie celé (film bez panela). Info ([`UdalostOsd::Info`]) ukáže alebo skryje
//! panel s názvom a časom – to robil ▲ pri skrytom OSD predtým.
//!
//! **H504:** pod zvukovými stopami je v tom istom okne riadok **Vyrovnať zvuk** – OK prepína Vypnuté ·
//! Automaticky · Vždy, okno ostane otvorené a zmenu hneď počuť. Riadok je, len keď zvuk dekóduje krabička
//! ([`OsdS3::nastav_vyrovnanie`]).
//!
//! **Chladný systém:** OSD nemá vlastný časovač. Hostiteľ posiela stav prehrávača ([`UdalostOsd::Stav`]) a čas
//! ([`UdalostOsd::Cas`]); OSD sa samo skryje 5 s po poslednom klávese (nie pri pauze ani pri otvorenom zozname)
//! a pri behu prekreslí len riadok času, keď sa zmení zobrazená sekunda.
//!
//! **Výstup pre rovinu OSD nad videom:** [`OsdS3::argb`] – body ARGB s predvynásobenou priehľadnosťou
//! (pre-multiplied, predvolený spôsob miešania rovín DRM). Priehľadnosť sa zistí z dvoch kreslení – nad čiernym
//! a nad bielym podkladom – takže sedí aj pre vyhladené hrany písma a prechody clony. Prehrávače (H84, H85, H87)
//! kreslia do trvalej [`RovinaArgb`] len zmenený výrez (veľkú zmenu po pásoch – [`RovinaArgb::prekresli_cast`]);
//! [`OsdS3::argb`] a [`argb_roviny`] (celá rovina naraz) ostávajú pre skúšky – produkčný kód ich nevolá.

use super::AkciaS3;
use super::detail::skrat;
use super::meno_stopy;
use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use lyra_ladenie::vyrovnanie_filmu::Rezim;
use lyra_s3::typy::{DruhUseku, Hratelnost, Plan, Usek};
use orchidea_pismo::zmiesaj;
use orchidea_vzhlad::ikony::Ikona;
use orchidea_vzhlad::kreslic::{Kreslic, SmerPrechodu, zakladna_v_strede};
use orchidea_vzhlad::miery::{R_VELKE, StupnicaTv, TV_ZAMERANIE_HRUBKA, TV_ZAMERANIE_ODSTUP};
use orchidea_vzhlad::prvky_tv;

const W: f32 = 1920.0;
const H: f32 = 1080.0;
/// Po koľkých milisekundách bez klávesu sa OSD skryje (počas prehrávania).
pub const SKRYTIE_MS: u64 = 5_000;
/// Krok posunu šípkou.
pub const KROK_MS: u64 = 10_000;
/// **H215 (vlastník 10. 12. 18:59, 11. 12. 09:10):** odpočet ďalšieho dielu – pevne 10 s.
pub const ODPOCET_MS: u64 = 10_000;

/// **H215:** odpočet ďalšieho dielu (Seriály: Inteligentne).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OdpocetOsd {
    /// ešte nezačal (pred záverečnými titulkami či posledných 10 s)
    Caka,
    /// beží – OSD ukazuje „Ďalší diel o N s“
    Bezi,
    /// zrušený tlačidlom Späť (alebo Stop) – do konca dielu už nie
    Zruseny,
    /// dobehol (príkaz Ďalší diel odišiel)
    Hotovy,
    /// **H222:** namiesto odpočtu otázka „Pozeráš ešte?“ (OK = Pokračovať, Späť = Skončiť); bez odpovede ostane do
    /// konca dielu a ďalší diel sám nepôjde
    Otazka,
}
/// Krytie panelu nad videom v tmavej téme (235 z 255): film presvitá len jemne a text má kontrast nad bielym aj
/// čiernym obrazom. Svetlé témy majú panel plný – sivý text by nad tmavým filmom kontrast stratil.
fn krytie_panelu(t: &orchidea_vzhlad::tema::Tema) -> f32 {
    if t.tmava { 235.0 } else { 255.0 }
}

/// Príkaz pre prehrávač.
#[derive(Debug, Clone, PartialEq)]
pub enum PrikazOsd {
    PauzaPrepni,
    /// posun na mediálny čas (ms)
    Posun(u64),
    /// zvuková stopa – index prúdu pre nový plán (`PlanZiadost::zvukovy_prud`)
    Zvuk(Option<u32>),
    /// titulky – identifikátor pre nový plán (`PlanZiadost::titulky`); `None` = vypnuté
    Titulky(Option<String>),
    /// **H504:** vyrovnanie hlasitosti
    Vyrovnanie(Rezim),
    DalsiDiel,
    /// **H478:** predchádzajúci diel seriálu (hostiteľ ho pozná z detailu v pamäti)
    PredoslyDiel,
    /// ukončiť prehrávanie (Späť pri skrytom OSD)
    Koniec,
}

/// Odozva na udalosť: príkaz prehrávaču a oblasť roviny OSD na prekreslenie (body 1920 × 1080).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OdozvaOsd {
    pub prikaz: Option<PrikazOsd>,
    pub prekresli: Option<Obdlznik>,
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub enum UdalostOsd {
    Kluc(Kluc),
    /// stav prehrávača – môže chodiť často, OSD prekreslí len zmenu
    Stav {
        poloha_ms: u64,
        dlzka_ms: u64,
        pauza: bool,
    },
    /// monotónny čas v ms (pre samoskrytie)
    Cas(u64),
    /// **H421:** žlté tlačidlo – okno Zvuk a titulky (otvorí, otvorené zavrie)
    ZvukATitulky,
    /// **H421:** tlačidlo zvuku (CEC Sound Select, `KEY_SOUND`, `KEY_LANGUAGE`) – ďalšia zvuková stopa hneď (ako pri
    /// živej stanici); okno Zvuk a titulky ju na chvíľu ukáže (samo sa skryje). Pri jednej stope len okno.
    DalsiZvuk,
    /// **H421:** tlačidlo Titulky (CEC Sub Picture, `KEY_SUBTITLE`) – okno Zvuk a titulky so zameraním na titulky
    /// (otvorené na titulkoch zavrie)
    Titulky,
    /// **H421:** tlačidlo Info (CEC Display Information, `KEY_INFO`) – panel s názvom a časom ukáže, ukázané OSD skryje
    Info,
}

/// Tlačidlá panelu v poradí zľava.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TlacidloOsd {
    Preskocit,
    /// **H478:** „Predchádzajúci diel“ – len keď ho úloha pozná ([`UdajeOsd::predosly_diel`])
    PredoslyDiel,
    DalsiDiel,
    Spat10,
    PrehratPauza,
    Dopredu10,
    Kapitoly,
    Zvuk,
    Titulky,
}

/// Časť OSD so zameraním.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZonaOsd {
    Os,
    Tlacidla,
    Kapitoly,
    Zvuk,
    Titulky,
    /// **H421:** okno Zvuk a titulky (dva stĺpce)
    ZvukTitulky,
}

/// Kapitola filmu (z kontajnera MKV/MP4 alebo zo servera).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct KapitolaOsd {
    pub od_ms: u64,
    /// názov kapitoly; bez neho „Kapitola N“
    pub nazov: Option<String>,
}

/// Zvuková stopa v ponuke OSD (len hrateľné).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StopaZvukuOsd {
    /// index prúdu pre nový plán (`PlanZiadost::zvukovy_prud`)
    pub prud: Option<u32>,
    /// meno stopy zo servera (prázdne = žiadne)
    pub nazov: Option<String>,
    /// jazyk ISO 639 (`slk`, `en` …)
    pub jazyk: Option<String>,
    pub kodek: Option<String>,
    pub kanaly: Option<u32>,
    pub komentar: bool,
}

/// Titulky v ponuke OSD.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StopaTitulkovOsd {
    /// identifikátor pre nový plán (`PlanZiadost::titulky`)
    pub id: String,
    pub nazov: Option<String>,
    pub jazyk: Option<String>,
    pub sdh: bool,
    pub vynutene: bool,
}

/// Všetko, čo OSD potrebuje – bez plánu servera, aby ho mohol zostaviť aj samostatný proces prehrávača z úlohy.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct UdajeOsd {
    /// názov filmu či seriálu
    pub nazov: String,
    /// napr. „S2 · D3 · Prvý sneh“
    pub podnazov: Option<String>,
    pub dlzka_ms: u64,
    /// poloha na začiatku (pokračovanie)
    pub poloha_ms: u64,
    /// úseky plánu (úvod, zhrnutie …) – Preskočiť
    pub useky: Vec<Usek>,
    pub dalsi_diel: bool,
    /// **H215:** ďalší diel sám po odpočte 10 s na konci dielu (Seriály: Inteligentne)
    pub dalsi_automaticky: bool,
    /// **H222:** namiesto odpočtu otázka „Pozeráš ešte?“ (5. diel za sebou bez klávesu); kláves počas dielu ju zruší
    pub pozeras_este: bool,
    /// **H478:** hostiteľ pozná predchádzajúci diel – tlačidlo „Predchádzajúci diel“ vedľa „Ďalší diel“
    pub predosly_diel: bool,
    pub zvuk: Vec<StopaZvukuOsd>,
    /// index v `zvuk`
    pub zvuk_vybrany: Option<usize>,
    pub titulky: Vec<StopaTitulkovOsd>,
    /// index v `titulky`; `None` = vypnuté
    pub titulky_vybrane: Option<usize>,
    /// kapitoly v poradí začiatku (prázdne = film bez kapitol)
    pub kapitoly: Vec<KapitolaOsd>,
}

impl UdajeOsd {
    /// Údaje z plánu servera: nehrateľné zvukové stopy sa vynechajú, prázdne mená sa zahodia.
    pub fn z_planu(nazov: String, podnazov: Option<String>, plan: &Plan) -> UdajeOsd {
        let zvuk: Vec<StopaZvukuOsd> = plan
            .moznosti_zvuku
            .iter()
            .filter(|m| m.hratelnost != Hratelnost::Nie)
            .map(|m| StopaZvukuOsd {
                prud: m.prud,
                nazov: m.nazov.clone(),
                jazyk: m.jazyk.clone(),
                kodek: m.kodek.clone(),
                kanaly: m.kanaly,
                komentar: m.komentar,
            })
            .collect();
        let vybrany_prud = plan.zvuk.as_ref().and_then(|z| z.zdrojovy_prud);
        let zvuk_vybrany = zvuk.iter().position(|z| z.prud.is_some() && z.prud == vybrany_prud);
        UdajeOsd {
            nazov,
            podnazov,
            dlzka_ms: plan.dlzka_ms.unwrap_or(0),
            poloha_ms: plan.pokracovat_ms.unwrap_or(0),
            useky: plan.useky.clone(),
            dalsi_diel: plan.dalsia_polozka.is_some(),
            dalsi_automaticky: false,
            pozeras_este: false,
            predosly_diel: false,
            zvuk,
            zvuk_vybrany,
            titulky: plan
                .titulky
                .iter()
                .map(|t| StopaTitulkovOsd {
                    id: t.id.clone(),
                    nazov: t.nazov.clone(),
                    jazyk: t.jazyk.clone(),
                    sdh: t.sdh,
                    vynutene: t.vynutene,
                })
                .collect(),
            titulky_vybrane: plan.titulky.iter().position(|t| t.vybrane),
            kapitoly: Vec::new(),
        }
    }
}

fn neprazdne(t: Option<String>) -> Option<String> {
    t.filter(|n| !n.trim().is_empty())
}

/// Rozloženie panelu (body).
#[derive(Debug, Clone, PartialEq)]
struct Rozlozenie {
    panel: Obdlznik,
    p: f32,
    /// účarie názvu a podnázvu
    nazov: f32,
    podnazov: Option<f32>,
    /// riadok času: horný okraj a výška
    os_y: f32,
    os_h: f32,
    tlacidla_y: f32,
    tlacidla_h: f32,
    /// ktoré tlačidlá majú text: 0 = všetky, 1 = len Preskočiť a Ďalší diel (v jednom rade aj v dvoch)
    text_len_vlavo: bool,
    /// Preskočiť a Ďalší diel v samostatnom rade nad ostatnými (pri veľkom písme sa jeden rad nezmestí)
    dva_rady: bool,
    rad_a_y: f32,
    /// **H451:** tlačidlo zvuku ukazuje jazyk a druh hrajúcej stopy („Zvuk: Čeština · stereo“) – len keď sa rad
    /// s takým textom zmestí; inak „Zvuk“ ako doteraz
    zvuk_s_popisom: bool,
}

/// H87: rozloženie riadkov zoznamu stôp (body): panel, okraj, účarie nadpisu, horný okraj prvého riadku, výška
/// riadku, prvý viditeľný riadok a počet viditeľných.
struct RiadkyZoznamu {
    o: Obdlznik,
    p: f32,
    zn: f32,
    hore: f32,
    vyska_riadku: f32,
    od: usize,
    pocet: usize,
}

/// OSD prehrávača.
#[derive(Debug, Clone)]
pub struct OsdS3 {
    stupnica: StupnicaTv,
    roz: Rozlozenie,
    nazov: String,
    podnazov: Option<String>,
    zvuk: Vec<StopaZvukuOsd>,
    zvuk_vybrany: Option<usize>,
    titulky: Vec<StopaTitulkovOsd>,
    /// index v zozname titulkov (0 = vypnuté, i + 1 = titulky i)
    titulky_vybrane: usize,
    useky: Vec<Usek>,
    kapitoly: Vec<KapitolaOsd>,
    dalsi: bool,
    /// H478: tlačidlo Predchádzajúci diel
    predosly: bool,
    /// **H215:** odpočet ďalšieho dielu – `None` = vypnutý (Seriály: Vypnuté alebo bez ďalšieho dielu)
    odpocet: Option<OdpocetOsd>,
    /// **H222:** na začiatku odpočtu otázka „Pozeráš ešte?“ namiesto neho ([`OsdS3::klaves_pouzivatela`] ju zruší)
    otazka: bool,
    poloha_ms: u64,
    dlzka_ms: u64,
    pauza: bool,
    viditelne: bool,
    zona: ZonaOsd,
    tlacidlo: TlacidloOsd,
    ciel_ms: Option<u64>,
    riadok: usize,
    cas_ms: u64,
    aktivita_ms: u64,
    /// **H194:** rozlíšenie hrajúceho videa („1080p“) – malým písmom naľavo od tlačidiel prehrávania
    obraz: Option<String>,
    /// H194: rozmer, z ktorého je `obraz` (hostiteľ volá v každom kole – bez novej pamäte, kým sa nezmení)
    obraz_rozmer: Option<(u32, u32)>,
    /// **H421:** okno Zvuk a titulky – zameraný stĺpec (`true` = titulky), zameraný riadok v stĺpci zvuku
    /// a titulkov (0 = Vypnuté), kam po zatvorení (`None` = skryť OSD – otvorené pri skrytom) a či sa samo skryje
    /// (otvorené tlačidlom zvuku, kým sa v ňom nestlačí šípka)
    zt_titulky: bool,
    zt_zvuk: usize,
    zt_tit: usize,
    zt_navrat: Option<ZonaOsd>,
    zt_kratko: bool,
    /// **H451:** krátka hláška namiesto názvu (kľúč textu a monotónny čas v ms, do ktorého platí) – napr. prepnutie
    /// zvuku sa nepodarilo
    hlaska: Option<(&'static str, u64)>,
    /// **H504:** vyrovnanie hlasitosti; `None` = riadok v okne nie je
    vyrovnanie: Option<Rezim>,
}

/// **H421:** rozloženie okna Zvuk a titulky (body): panel, okraj, účarie nadpisov stĺpcov, horný okraj prvého
/// riadku, výška riadku, počet viditeľných riadkov, stĺpce (titulky?, x, šírka) a účarie nápovedy.
struct OknoZt {
    o: Obdlznik,
    p: f32,
    zn: f32,
    hore: f32,
    vyska_riadku: f32,
    vidno: usize,
    stlpce: Vec<(bool, f32, f32)>,
    napoveda: f32,
}

/// **H421:** farba bodky pred nápovedou okna Zvuk a titulky – žlté tlačidlo ovládača.
const ZLTA: u32 = 0xF2C230;

/// **H451:** ako dlho je hláška namiesto názvu ([`OsdS3::ukaz_hlasku`]).
const HLASKA_MS: u64 = 5_000;

/// **H194 (vlastník 10. 12. 17:35, 17:50 na 02):** rozlíšenie videa ako sa píše v rozhraní – trieda podľa šírky
/// alebo výšky obrazu s rezervou 10 % (film 1920 × 1072 alebo širokouhlý 1920 × 800 je „1080p“, 3840 × 1600
/// „2160p“), menšie podľa počtu riadkov („576p“). `None` = rozmer nie je známy.
pub fn text_rozlisenia(sirka: u32, vyska: u32) -> Option<String> {
    if sirka == 0 || vyska == 0 {
        return None;
    }
    const TRIEDY: [(u64, u64, &str); 5] = [
        (7680, 4320, "4320p"),
        (3840, 2160, "2160p"),
        (2560, 1440, "1440p"),
        (1920, 1080, "1080p"),
        (1280, 720, "720p"),
    ];
    let (w, h) = (u64::from(sirka) * 10, u64::from(vyska) * 10);
    Some(
        TRIEDY
            .iter()
            .find(|(tw, th, _)| w >= tw * 9 || h >= th * 9)
            .map_or_else(|| format!("{vyska}p"), |t| t.2.to_string()),
    )
}

/// Čas „h:mm:ss“ (pri dlhom filme) alebo „m:ss“.
pub fn cas_text(ms: u64, s_hodinami: bool) -> String {
    let s = ms / 1000;
    if s_hodinami {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// Kodek zvuku ako sa píše v rozhraní (AC-3 podľa normy ATSC A/52).
fn meno_kodeku(k: &str) -> String {
    match k.to_ascii_lowercase().as_str() {
        "ac3" | "ac-3" => "AC-3".into(),
        "eac3" | "e-ac-3" => "E-AC-3".into(),
        "truehd" => "TrueHD".into(),
        "opus" => "Opus".into(),
        "vorbis" => "Vorbis".into(),
        _ => k.to_uppercase(),
    }
}

fn kanaly_text(n: u32) -> String {
    match n {
        1 => "1.0".into(),
        2 => "2.0".into(),
        6 => "5.1".into(),
        8 => "7.1".into(),
        n => format!("{n} k."),
    }
}

/// **H451:** krátky druh zvuku pre tlačidlo – kanály ako sa hovorí („mono“, „stereo“, „5.1“) a kodek len pri
/// priestorových formátoch (AC-3, E-AC-3, DTS, TrueHD): „stereo“, „E-AC-3 5.1“. `None` = nevedno nič.
fn kratky_druh_zvuku(z: &StopaZvukuOsd) -> Option<String> {
    let kanaly = z.kanaly.map(|n| match n {
        1 => "mono".to_string(),
        2 => "stereo".to_string(),
        n => kanaly_text(n),
    });
    let kodek = z
        .kodek
        .as_deref()
        .map(meno_kodeku)
        .filter(|k| matches!(k.as_str(), "AC-3" | "E-AC-3" | "DTS" | "TrueHD"));
    match (kodek, kanaly) {
        (Some(k), Some(c)) => Some(format!("{k} {c}")),
        (k, c) => k.or(c),
    }
}

impl OsdS3 {
    /// Nové OSD (skryté) pre plán servera; `nazov` a `podnazov` (napr. „S2 · D3 · Prvý sneh“) dodá hostiteľ.
    pub fn nove(st: StupnicaTv, nazov: String, podnazov: Option<String>, plan: &Plan) -> OsdS3 {
        Self::z_udajov(st, UdajeOsd::z_planu(nazov, podnazov, plan))
    }

    /// Nové OSD (skryté) z údajov – pre proces prehrávača, ktorý plán servera nemá.
    pub fn z_udajov(st: StupnicaTv, u: UdajeOsd) -> OsdS3 {
        let zvuk: Vec<StopaZvukuOsd> =
            u.zvuk.into_iter().map(|z| StopaZvukuOsd { nazov: neprazdne(z.nazov), ..z }).collect();
        let zvuk_vybrany = u.zvuk_vybrany.filter(|&i| i < zvuk.len());
        let titulky: Vec<StopaTitulkovOsd> =
            u.titulky.into_iter().map(|t| StopaTitulkovOsd { nazov: neprazdne(t.nazov), ..t }).collect();
        let titulky_vybrane = u.titulky_vybrane.filter(|&i| i < titulky.len()).map_or(0, |i| i + 1);
        let mut o = OsdS3 {
            stupnica: st,
            roz: Rozlozenie {
                panel: Obdlznik::novy(0.0, 0.0, 0.0, 0.0),
                p: 0.0,
                nazov: 0.0,
                podnazov: None,
                os_y: 0.0,
                os_h: 0.0,
                tlacidla_y: 0.0,
                tlacidla_h: 0.0,
                text_len_vlavo: false,
                zvuk_s_popisom: false,
                dva_rady: false,
                rad_a_y: 0.0,
            },
            nazov: u.nazov,
            podnazov: u.podnazov,
            zvuk,
            zvuk_vybrany,
            titulky,
            titulky_vybrane,
            useky: u.useky,
            kapitoly: {
                let mut k: Vec<KapitolaOsd> =
                    u.kapitoly.into_iter().map(|k| KapitolaOsd { nazov: neprazdne(k.nazov), ..k }).collect();
                k.sort_by_key(|k| k.od_ms);
                k
            },
            dalsi: u.dalsi_diel,
            predosly: u.predosly_diel,
            odpocet: (u.dalsi_diel && u.dalsi_automaticky).then_some(OdpocetOsd::Caka),
            otazka: u.pozeras_este,
            poloha_ms: u.poloha_ms,
            dlzka_ms: u.dlzka_ms,
            pauza: false,
            viditelne: false,
            zona: ZonaOsd::Tlacidla,
            tlacidlo: TlacidloOsd::PrehratPauza,
            ciel_ms: None,
            riadok: 0,
            cas_ms: 0,
            aktivita_ms: 0,
            obraz: None,
            obraz_rozmer: None,
            zt_titulky: false,
            zt_zvuk: 0,
            zt_tit: 0,
            zt_navrat: None,
            zt_kratko: false,
            hlaska: None,
            vyrovnanie: None,
        };
        o.rozloz();
        o
    }

    pub fn viditelne(&self) -> bool {
        self.viditelne
    }

    /// **H215:** stav odpočtu ďalšieho dielu (`None` = vypnutý).
    pub fn odpocet(&self) -> Option<OdpocetOsd> {
        self.odpocet
    }

    /// **H215:** zruší bežiaci (alebo čakajúci) odpočet – Stop či Domov počas dielu; ďalší diel potom sám nepôjde.
    /// H222: aj otázku „Pozeráš ešte?“.
    pub fn zrus_odpocet(&mut self) {
        if matches!(self.odpocet, Some(OdpocetOsd::Caka | OdpocetOsd::Bezi | OdpocetOsd::Otazka)) {
            self.odpocet = Some(OdpocetOsd::Zruseny);
        }
    }

    /// **H222:** používateľ stlačil kláves (ovládač, hlasitosť, tlačidlá prehrávania) – je pri televízore: na konci
    /// dielu odpočet ako inak, nie otázka. Už ukázanú otázku nezmení (odpovedá sa OK alebo Späť).
    pub fn klaves_pouzivatela(&mut self) {
        self.otazka = false;
    }

    /// **H222:** ukáže sa na konci dielu otázka „Pozeráš ešte?“ (ešte nebol kláves)?
    pub fn caka_otazka(&self) -> bool {
        self.otazka && matches!(self.odpocet, Some(OdpocetOsd::Caka | OdpocetOsd::Bezi))
    }

    /// **H215:** poloha (ms), od ktorej beží odpočet: začiatok záverečných titulkov (úsek plánu), najneskôr 10 s pred
    /// koncom; bez dĺžky `None`. Nález H221 N2: úsek záverečných titulkov v prvých dvoch tretinách dielu (zle označený
    /// na serveri) sa neberie – inak by odpočet začal uprostred dielu.
    fn zaciatok_odpoctu(&self) -> Option<u64> {
        if self.dlzka_ms == 0 {
            return None;
        }
        let koniec = self.dlzka_ms.saturating_sub(ODPOCET_MS);
        let najskor = self.dlzka_ms / 3 * 2;
        let zaver = self
            .useky
            .iter()
            .filter(|u| u.druh == DruhUseku::Zaver && u.od_ms >= najskor)
            .map(|u| u.od_ms)
            .min();
        Some(zaver.map_or(koniec, |z| z.min(koniec)))
    }

    /// **H215:** zostávajúce sekundy odpočtu (zaokrúhlené nahor), kým beží.
    pub fn odpocet_s(&self) -> Option<u64> {
        if self.odpocet != Some(OdpocetOsd::Bezi) {
            return None;
        }
        let ciel = self.zaciatok_odpoctu()? + ODPOCET_MS;
        Some(ciel.saturating_sub(self.poloha_ms).div_ceil(1000))
    }

    /// **H215:** odpočet podľa polohy: začne (OSD sa ukáže so zameraním na Ďalší diel), dobehne (príkaz Ďalší diel),
    /// po posune pred začiatok čaká znova. `None` = nič sa nemení.
    fn krok_odpoctu(&mut self) -> Option<OdozvaOsd> {
        let stav = self.odpocet?;
        let zaciatok = self.zaciatok_odpoctu()?;
        match stav {
            // H222: 5. diel za sebou bez klávesu – namiesto odpočtu otázka (OSD sa ukáže a ostane)
            OdpocetOsd::Caka
                if self.otazka && self.poloha_ms >= zaciatok && self.poloha_ms < zaciatok + ODPOCET_MS =>
            {
                self.odpocet = Some(OdpocetOsd::Otazka);
                self.zobraz(ZonaOsd::Tlacidla);
                self.zona = ZonaOsd::Tlacidla;
                self.ciel_ms = None;
                Some(OdozvaOsd { prikaz: None, prekresli: Self::cela() })
            }
            OdpocetOsd::Caka if self.poloha_ms >= zaciatok && self.poloha_ms < zaciatok + ODPOCET_MS => {
                self.odpocet = Some(OdpocetOsd::Bezi);
                // skryté OSD sa ukáže (oblasť pozadia); už viditeľné (aj so zoznamom stôp) – celá rovina
                let o = self.zobraz(ZonaOsd::Tlacidla).or_else(Self::cela);
                self.zona = ZonaOsd::Tlacidla;
                self.tlacidlo = TlacidloOsd::DalsiDiel;
                self.ciel_ms = None;
                Some(OdozvaOsd { prikaz: None, prekresli: o })
            }
            OdpocetOsd::Bezi if self.poloha_ms < zaciatok => {
                self.odpocet = Some(OdpocetOsd::Caka);
                Some(OdozvaOsd { prikaz: None, prekresli: Some(self.oblast_panelu()) })
            }
            OdpocetOsd::Bezi if self.poloha_ms >= zaciatok + ODPOCET_MS => {
                self.odpocet = Some(OdpocetOsd::Hotovy);
                Some(OdozvaOsd { prikaz: Some(PrikazOsd::DalsiDiel), prekresli: Some(self.oblast_panelu()) })
            }
            // H222: posun späť pred záver – otázka preč (pri ďalšom príchode podľa klávesov odpočet či otázka)
            OdpocetOsd::Otazka if self.poloha_ms < zaciatok => {
                self.odpocet = Some(OdpocetOsd::Caka);
                Some(OdozvaOsd { prikaz: None, prekresli: Self::cela() })
            }
            _ => None,
        }
    }

    /// **H193:** stopy titulkov v ponuke (automatika titulkov po zmene zvuku v prehrávači).
    pub fn stopy_titulkov(&self) -> &[StopaTitulkovOsd] {
        &self.titulky
    }

    /// **H193:** titulky vybrané prehrávačom (automatika po zmene zvuku) – len značka vybranej stopy v zozname
    /// (zoznam je pri zmene zvuku zatvorený – nič sa neprekresľuje); `None` alebo neznáme id = vypnuté.
    pub fn nastav_titulky(&mut self, id: Option<&str>) {
        self.titulky_vybrane =
            id.and_then(|id| self.titulky.iter().position(|t| t.id == id)).map_or(0, |i| i + 1);
    }

    /// **H449 (skúška 25. 12., 02 X96):** zoznam zvuku doplnený neskôr – OSD vzniklo skôr, ako sa zvukové vydanie
    /// HLS rozbehlo, a tlačidlo zvuku by chýbalo celý film. Doplní sa len prázdny zoznam (vybraný riadok ostane, ak ho
    /// človek už zmenil, nikdy sa neprepíše); vráti, či sa zoznam zmenil (rozloženie sa prepočíta).
    pub fn dopln_zvuk(&mut self, zvuk: Vec<StopaZvukuOsd>, vybrany: Option<usize>) -> bool {
        if !self.zvuk.is_empty() || zvuk.is_empty() {
            return false;
        }
        self.zvuk = zvuk.into_iter().map(|z| StopaZvukuOsd { nazov: neprazdne(z.nazov), ..z }).collect();
        self.zvuk_vybrany = vybrany.filter(|&i| i < self.zvuk.len());
        self.rozloz();
        true
    }

    /// **H450:** titulky doplnené neskôr (vydania titulkov HLS filmu IPTV, keď OSD vzniklo skôr, ako ich kontajner
    /// poznal) – pridajú sa na koniec zoznamu len stopy s novým id; vybraný riadok ostane (človekova voľba sa nikdy
    /// neprepíše). Vráti, či sa zoznam zmenil (rozloženie sa prepočíta – tlačidlo Titulky sa môže objaviť).
    pub fn dopln_titulky(&mut self, titulky: Vec<StopaTitulkovOsd>) -> bool {
        let pred = self.titulky.len();
        for t in titulky {
            if !self.titulky.iter().any(|x| x.id == t.id) {
                self.titulky.push(StopaTitulkovOsd { nazov: neprazdne(t.nazov), ..t });
            }
        }
        if self.titulky.len() == pred {
            return false;
        }
        self.rozloz();
        true
    }

    /// **H408:** zvuk, ktorý naozaj hrá, keď sa prepnutie v prehrávači nepodarilo (zvukové vydanie HLS sa neotvorilo) –
    /// len značka vybranej stopy v zozname; neznámy prúd = bez zmeny.
    pub fn nastav_zvuk(&mut self, prud: Option<u32>) {
        if let Some(i) = self.zvuk.iter().position(|z| z.prud.is_some() && z.prud == prud) {
            self.zvuk_vybrany = Some(i);
        }
    }

    /// **H451:** skutočný kodek a kanály hrajúcej stopy `prud` (napr. po prepnutí na vydanie HLS s iným kodekom –
    /// zoznam vydaní kodek neuvádza); vráti oblasť na prekreslenie, keď sa niečo zmenilo a OSD je vidieť.
    pub fn oprav_zvuk(
        &mut self,
        prud: Option<u32>,
        kodek: Option<String>,
        kanaly: Option<u32>,
    ) -> Option<Obdlznik> {
        let z = self.zvuk.iter_mut().find(|z| z.prud.is_some() && z.prud == prud)?;
        if z.kodek == kodek && z.kanaly == kanaly {
            return None;
        }
        z.kodek = kodek;
        z.kanaly = kanaly;
        self.rozloz();
        (self.viditelne && !self.je_okno()).then(|| self.oblast_panelu())
    }

    /// **H451 (vlastník 25. 12.: prepnutie jazyka niekedy nič neurobilo a nebolo vidieť prečo):** krátka hláška
    /// (kľúč katalógu textov, napr. `s3.osd.zvuk_neprepnuty`) na [`HLASKA_MS`] namiesto názvu; skryté OSD sa ukáže.
    /// Vráti oblasť na prekreslenie.
    pub fn ukaz_hlasku(&mut self, kluc: &'static str) -> Option<Obdlznik> {
        self.hlaska = Some((kluc, self.cas_ms.saturating_add(HLASKA_MS)));
        if self.je_okno() {
            return None;
        }
        self.zobraz(ZonaOsd::Tlacidla).or_else(|| self.viditelne.then(|| self.oblast_panelu()))
    }

    /// H451: hláška, ktorá práve platí (kľúč textu).
    pub fn hlaska(&self) -> Option<&'static str> {
        self.hlaska.filter(|(_, do_ms)| self.cas_ms < *do_ms).map(|(k, _)| k)
    }

    /// **H451:** text tlačidla zvuku s jazykom a druhom stopy `i` – „Zvuk: Čeština · stereo“, „Zvuk: Čeština ·
    /// E-AC-3 5.1“, bez druhu „Zvuk: Čeština“; `None` = jazyk nevedno.
    fn popis_tlacidla_zvuku(&self, j: Jazyk, i: usize) -> Option<String> {
        let z = self.zvuk.get(i)?;
        let jazyk = meno_stopy(j, z.jazyk.as_deref(), None)?;
        Some(match kratky_druh_zvuku(z) {
            Some(d) => texty::text_s(j, "s3.osd.zvuk_hra", &[("jazyk", &jazyk), ("druh", &d)]),
            None => texty::text_s(j, "s3.osd.zvuk_hra_jazyk", &[("jazyk", &jazyk)]),
        })
    }

    pub fn zameranie(&self) -> (ZonaOsd, TlacidloOsd) {
        (self.zona, self.tlacidlo)
    }

    /// Cieľ posunu na časovej osi (počas výberu šípkami).
    pub fn ciel_ms(&self) -> Option<u64> {
        self.ciel_ms
    }

    /// **H194:** rozmer hrajúceho videa (body; `None` = neznámy) – OSD ukáže rozlíšenie („1080p“) malým písmom
    /// naľavo od tlačidiel prehrávania. Hostiteľ volá v každom kole; oblasť na prekreslenie len pri zmene textu
    /// a viditeľnom dolnom paneli (chladný systém).
    pub fn nastav_obraz(&mut self, rozmer: Option<(u32, u32)>) -> Option<Obdlznik> {
        if rozmer == self.obraz_rozmer {
            return None;
        }
        self.obraz_rozmer = rozmer;
        let novy = rozmer.and_then(|(w, h)| text_rozlisenia(w, h));
        if novy == self.obraz {
            return None;
        }
        self.obraz = novy;
        (self.viditelne && !self.je_okno()).then(|| self.oblast_panelu())
    }

    /// Rozlíšenie hrajúceho videa v OSD („1080p“), ak je známe.
    pub fn rozlisenie(&self) -> Option<&str> {
        self.obraz.as_deref()
    }

    /// **H119 – pretáčanie hostiteľa** (◀ ▶ pri skrytom OSD alebo na časovej osi a ⏪ ⏩: zberač prehrávača so
    /// zrýchľovaním, film medzitým hrá ďalej; podržaný kláves = súvislé kroky). `Some(cieľ)` (ms) = OSD sa ukáže
    /// (alebo ostane) so zameraním na časovej osi a ukáže zbieraný cieľ – bod na osi a bublinu s časom ako pri výbere
    /// šípkami; samoskrytie čaká. `None` = posun sa vykonal alebo zrušil – cieľ zmizne, os ukazuje polohu filmu.
    /// Otvorený zoznam stôp ostáva (cieľ sa v ňom neukazuje). Vráti oblasť na prekreslenie. Vzhľad sa nemení.
    pub fn pretacanie(&mut self, ciel_ms: Option<u64>) -> Option<Obdlznik> {
        let Some(c) = ciel_ms else {
            let bol = self.ciel_ms.take().is_some();
            return (bol && self.viditelne && !self.je_okno()).then(|| self.oblast_panelu());
        };
        self.aktivita_ms = self.cas_ms;
        if self.je_okno() {
            return None;
        }
        if !self.viditelne {
            let o = self.zobraz(ZonaOsd::Os);
            self.ciel_ms = Some(c);
            return o;
        }
        let zmena = self.zona != ZonaOsd::Os || self.ciel_ms != Some(c);
        self.zona = ZonaOsd::Os;
        self.ciel_ms = Some(c);
        zmena.then(|| self.oblast_panelu())
    }

    /// Je otvorený zoznam (kapitoly, zvuk, titulky)?
    fn je_zoznam(&self) -> bool {
        matches!(self.zona, ZonaOsd::Zvuk | ZonaOsd::Titulky | ZonaOsd::Kapitoly)
    }

    /// **H421:** je otvorený zoznam alebo okno Zvuk a titulky (namiesto dolného panela)?
    fn je_okno(&self) -> bool {
        self.je_zoznam() || self.zona == ZonaOsd::ZvukTitulky
    }

    /// **H421:** má film čo vyberať v okne Zvuk a titulky (aspoň dve zvukové stopy alebo titulky)?
    pub fn ma_zvuk_a_titulky(&self) -> bool {
        self.zvuk.len() >= 2 || !self.titulky.is_empty() || self.vyrovnanie.is_some()
    }

    /// **H504:** terajšia voľba vyrovnania hlasitosti; `None` = nedá sa (zvuk ide do televízora nedekódovaný). Vráti
    /// oblasť na prekreslenie, keď je okno otvorené a voľba sa zmenila.
    pub fn nastav_vyrovnanie(&mut self, r: Option<Rezim>) -> Option<Obdlznik> {
        if self.vyrovnanie == r {
            return None;
        }
        let pred = self.oblast_obrazu();
        self.vyrovnanie = r;
        self.zt_zvuk = self.zt_zvuk.min(self.riadkov_zvuku().saturating_sub(1));
        let okno = self.viditelne && self.zona == ZonaOsd::ZvukTitulky;
        okno.then(|| self.prechod(pred)).flatten()
    }

    /// Riadky stĺpca zvuku v okne Zvuk a titulky: stopy a pod nimi Vyrovnať zvuk.
    fn riadkov_zvuku(&self) -> usize {
        self.zvuk.len() + usize::from(self.vyrovnanie.is_some())
    }

    /// **H421:** riadok zameraný v otvorenom zozname (zvuk, titulky, kapitoly) – riadok denníka `FILM_OSD`.
    pub fn riadok_zoznamu(&self) -> usize {
        self.riadok
    }

    /// **H421:** zameranie v okne Zvuk a titulky – stĺpec (`true` = titulky) a riadok v ňom (titulky: 0 = Vypnuté).
    pub fn zameranie_zt(&self) -> (bool, usize) {
        (self.zt_titulky, if self.zt_titulky { self.zt_tit } else { self.zt_zvuk })
    }

    /// **H421:** oblasť toho, čo OSD práve ukazuje (dolný panel s clonou, zoznam alebo okno); `None` = skryté.
    fn oblast_obrazu(&self) -> Option<Obdlznik> {
        if !self.viditelne {
            return None;
        }
        match self.zona {
            ZonaOsd::ZvukTitulky => Some(self.oblast_okna_zt()),
            _ if self.je_zoznam() => Some(self.oblast_panela_zoznamu()),
            _ => self.oblast_pozadia(),
        }
    }

    /// **H421:** spojenie oblasti `pred` (čo zmizlo) s tým, čo OSD ukazuje teraz.
    fn prechod(&self, pred: Option<Obdlznik>) -> Option<Obdlznik> {
        match (pred, self.oblast_obrazu()) {
            (Some(a), Some(b)) => Some(a.spoj(&b)),
            (a, b) => a.or(b),
        }
    }

    /// **H421:** otvorí okno Zvuk a titulky so zameraním na stĺpec titulkov (`titulky`) alebo zvuku – pri prvom
    /// otvorení na vybranej stope; `kratko` = samo sa skryje ako panel (tlačidlo zvuku). Vráti oblasť na prekreslenie.
    fn otvor_zt(&mut self, titulky: bool, kratko: bool) -> Option<Obdlznik> {
        let pred = self.oblast_obrazu();
        self.aktivita_ms = self.cas_ms;
        if !self.viditelne || self.zona != ZonaOsd::ZvukTitulky {
            self.zt_navrat = self.viditelne.then_some(self.zona);
            self.zt_zvuk = self.zvuk_vybrany.unwrap_or(0);
            self.zt_tit = self.titulky_vybrane;
            self.zt_kratko = kratko;
        } else {
            // už otvorené: tlačidlo zvuku ho neskracuje, šípky v ňom áno (zt_kratko = false)
            self.zt_kratko &= kratko;
        }
        self.viditelne = true;
        self.zona = ZonaOsd::ZvukTitulky;
        self.zt_titulky = (titulky && !self.titulky.is_empty()) || self.riadkov_zvuku() == 0;
        self.prechod(pred)
    }

    /// **H421:** zavrie okno Zvuk a titulky – späť tam, odkiaľ sa otvorilo (časová os, pás tlačidiel, zoznam), alebo
    /// skryje OSD (otvorené pri skrytom).
    fn zavri_zt(&mut self) -> Option<Obdlznik> {
        let pred = self.oblast_obrazu();
        match self.zt_navrat.take() {
            Some(z) => self.zona = z,
            None => {
                self.viditelne = false;
                self.zona = ZonaOsd::Os;
                self.ciel_ms = None;
            }
        }
        self.zt_kratko = false;
        self.prechod(pred)
    }

    /// **H421:** udalosť tlačidla okna Zvuk a titulky (žlté, zvuk, Titulky, Info).
    fn tlacidlo_zt(&mut self, u: UdalostOsd) -> OdozvaOsd {
        let nic = OdozvaOsd::default();
        // H222: otázka „Pozeráš ešte?“ – odpovedá sa OK či Späť
        if self.odpocet == Some(OdpocetOsd::Otazka) {
            return nic;
        }
        let otvorene = self.viditelne && self.zona == ZonaOsd::ZvukTitulky;
        let zavri = |o: &mut Self| OdozvaOsd { prikaz: None, prekresli: o.zavri_zt() };
        match u {
            UdalostOsd::ZvukATitulky if otvorene => zavri(self),
            UdalostOsd::ZvukATitulky if self.ma_zvuk_a_titulky() => {
                OdozvaOsd { prikaz: None, prekresli: self.otvor_zt(false, false) }
            }
            UdalostOsd::Titulky if otvorene && self.zt_titulky && !self.titulky.is_empty() => zavri(self),
            UdalostOsd::Titulky if !self.titulky.is_empty() => {
                OdozvaOsd { prikaz: None, prekresli: self.otvor_zt(true, false) }
            }
            UdalostOsd::DalsiZvuk if self.zvuk.len() >= 2 => {
                let i = self.zvuk_vybrany.map_or(0, |i| (i + 1) % self.zvuk.len());
                self.zvuk_vybrany = Some(i);
                let mut prekresli = self.otvor_zt(false, true);
                self.zt_zvuk = i;
                // nová značka a zameranie v okne (aj keď už bolo otvorené)
                prekresli = Some(prekresli.map_or(self.oblast_okna_zt(), |o| o.spoj(&self.oblast_okna_zt())));
                OdozvaOsd { prikaz: Some(PrikazOsd::Zvuk(self.zvuk[i].prud)), prekresli }
            }
            UdalostOsd::DalsiZvuk if self.ma_zvuk_a_titulky() || !self.zvuk.is_empty() => {
                OdozvaOsd { prikaz: None, prekresli: self.otvor_zt(false, true) }
            }
            UdalostOsd::Info if self.viditelne => {
                let pred = self.oblast_obrazu();
                self.viditelne = false;
                self.zona = ZonaOsd::Os;
                self.ciel_ms = None;
                self.zt_kratko = false;
                OdozvaOsd { prikaz: None, prekresli: pred.or_else(Self::cela) }
            }
            UdalostOsd::Info => OdozvaOsd { prikaz: None, prekresli: self.zobraz(ZonaOsd::Os) },
            _ => nic,
        }
    }

    fn pocet_v_zozname(&self) -> usize {
        match self.zona {
            ZonaOsd::Zvuk => self.zvuk.len(),
            ZonaOsd::Kapitoly => self.kapitoly.len(),
            _ => self.titulky.len() + 1,
        }
    }

    /// Kapitola, v ktorej je poloha filmu.
    pub fn aktualna_kapitola(&self) -> Option<usize> {
        self.kapitoly.iter().rposition(|k| k.od_ms <= self.poloha_ms)
    }

    fn rozloz(&mut self) {
        let st = self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let p = r(32.0);
        // od vrchu panelu: názov, podnázov, riadok času, tlačidlá (diakritika nad veľkými písmenami: HORE)
        let nazov = p + (orchidea_pismo::HORE - 1.0) * st.text.velkost + st.text.velkost;
        let podnazov = self.podnazov.as_ref().map(|_| {
            nazov - orchidea_pismo::DOLE * st.text.velkost + r(8.0) + orchidea_pismo::HORE * st.popis.velkost
        });
        let spodok_textu = podnazov.map_or(nazov - orchidea_pismo::DOLE * st.text.velkost, |z| {
            z - orchidea_pismo::DOLE * st.popis.velkost
        });
        let os_y = spodok_textu + r(24.0);
        let os_h = st.text.velkost;
        let tlacidla_h = r(72.0);
        // rad tlačidiel (všetky, ktoré plán môže ukázať) – rozhodne najdlhší text z troch jazykov, aby ovládanie
        // nezáviselo od jazyka
        let vsetky = self.mozne_tlacidla();
        let sirka_s = |popis: bool, text: &dyn Fn(TlacidloOsd) -> bool| -> f32 {
            vsetky.iter().map(|&t| self.sirka_tlacidla(t, text(t), popis) + r(20.0)).sum::<f32>() - r(20.0)
        };
        let miesto = W - 2.0 * st.okraj_x() - 2.0 * p;
        // H451: tlačidlo zvuku s jazykom a druhom stopy, len keď sa celý rad s textami zmestí
        let zvuk_s_popisom = vsetky.contains(&TlacidloOsd::Zvuk) && sirka_s(true, &|_| true) <= miesto;
        let sirka = |text: &dyn Fn(TlacidloOsd) -> bool| sirka_s(zvuk_s_popisom, text);
        let vlavo = |t: TlacidloOsd| {
            matches!(t, TlacidloOsd::Preskocit | TlacidloOsd::PredoslyDiel | TlacidloOsd::DalsiDiel)
        };
        let (text_len_vlavo, dva_rady) = if sirka(&|_| true) <= miesto {
            (false, false)
        } else if sirka(&|t| vlavo(t)) <= miesto || !vsetky.iter().any(|&t| vlavo(t)) {
            (true, false)
        } else {
            (true, true)
        };
        let rad_a_y = os_y + os_h + r(28.0);
        let tlacidla_y = if dva_rady { rad_a_y + tlacidla_h + r(20.0) } else { rad_a_y };
        let h = tlacidla_y + tlacidla_h + p;
        let y0 = H - st.okraj_y() - h;
        self.roz = Rozlozenie {
            panel: Obdlznik::novy(st.okraj_x(), y0, W - 2.0 * st.okraj_x(), h),
            p,
            nazov: y0 + nazov,
            podnazov: podnazov.map(|z| y0 + z),
            os_y: y0 + os_y,
            os_h,
            tlacidla_y: y0 + tlacidla_y,
            tlacidla_h,
            text_len_vlavo,
            dva_rady,
            rad_a_y: y0 + rad_a_y,
            zvuk_s_popisom,
        };
    }

    /// Tlačidlá, ktoré sa počas filmu môžu ukázať (Preskočiť len pri úseku úvodu či zhrnutia v pláne).
    fn mozne_tlacidla(&self) -> Vec<TlacidloOsd> {
        let mut v = Vec::new();
        if self
            .useky
            .iter()
            .any(|u| matches!(u.druh, DruhUseku::Uvod | DruhUseku::Zhrnutie) && u.do_ms.is_some())
        {
            v.push(TlacidloOsd::Preskocit);
        }
        if self.predosly {
            v.push(TlacidloOsd::PredoslyDiel);
        }
        if self.dalsi {
            v.push(TlacidloOsd::DalsiDiel);
        }
        v.extend([TlacidloOsd::Spat10, TlacidloOsd::PrehratPauza, TlacidloOsd::Dopredu10]);
        if self.kapitoly.len() >= 2 {
            v.push(TlacidloOsd::Kapitoly);
        }
        if self.zvuk.len() >= 2 {
            v.push(TlacidloOsd::Zvuk);
        }
        if !self.titulky.is_empty() {
            v.push(TlacidloOsd::Titulky);
        }
        v
    }

    /// Kľúče textov tlačidla (Preskočiť má dva – úvod a zhrnutie).
    fn kluce_textu(tl: TlacidloOsd) -> &'static [&'static str] {
        match tl {
            TlacidloOsd::Preskocit => &["s3.osd.preskocit_uvod", "s3.osd.preskocit_zhrnutie"],
            TlacidloOsd::DalsiDiel => &["s3.osd.dalsi_diel"],
            TlacidloOsd::PredoslyDiel => &["s3.osd.predosly_diel"],
            TlacidloOsd::Kapitoly => &["s3.osd.kapitoly"],
            TlacidloOsd::Zvuk => &["s3.osd.zvuk"],
            TlacidloOsd::Titulky => &["s3.osd.titulky"],
            _ => &[],
        }
    }

    /// Šírka tlačidla s najdlhším textom v ktoromkoľvek jazyku (alebo len ikony). **H451:** `popis_zvuku` – tlačidlo
    /// zvuku s jazykom a druhom stopy (najdlhší zo všetkých stôp a jazykov – rozloženie sa pri zmene stopy nemení).
    fn sirka_tlacidla(&self, tl: TlacidloOsd, s_textom: bool, popis_zvuku: bool) -> f32 {
        let st = &self.stupnica;
        let h = st.rozmer(72.0);
        let kluce = Self::kluce_textu(tl);
        if !s_textom || kluce.is_empty() {
            return h;
        }
        let m = Kreslic::novy(1.0, 1.0, 1.0, 0);
        let mut text = kluce
            .iter()
            .flat_map(|kl| Jazyk::VSETKY.map(|j| m.sirka(texty::text(j, kl), st.text)))
            .fold(0.0, f32::max);
        if tl == TlacidloOsd::Zvuk && popis_zvuku {
            for j in Jazyk::VSETKY {
                for i in 0..self.zvuk.len() {
                    if let Some(p) = self.popis_tlacidla_zvuku(j, i) {
                        text = text.max(m.sirka(&p, st.text));
                    }
                }
            }
        }
        // H215: tlačidlo s odpočtom („Ďalší diel o 10 s“)
        if tl == TlacidloOsd::DalsiDiel && self.odpocet.is_some() {
            text = Jazyk::VSETKY
                .map(|j| m.sirka(&texty::text_s(j, "s3.osd.dalsi_diel_o", &[("s", "10")]), st.text))
                .into_iter()
                .fold(text, f32::max);
        }
        st.rozmer(24.0) + h * 0.45 + st.rozmer(12.0) + text + st.rozmer(28.0)
    }

    /// Tlačidlá v dvoch radoch: Preskočiť a Ďalší diel sú v hornom (0), ostatné v dolnom (1).
    fn rad(&self, tl: TlacidloOsd) -> usize {
        usize::from(
            !(self.roz.dva_rady
                && matches!(tl, TlacidloOsd::Preskocit | TlacidloOsd::PredoslyDiel | TlacidloOsd::DalsiDiel)),
        )
    }

    /// Sú tlačidlá v dvoch radoch (veľké písmo)?
    pub fn dva_rady(&self) -> bool {
        self.roz.dva_rady
    }

    /// Úsek, ktorý sa dá preskočiť (úvod, zhrnutie), ak v ňom práve sme.
    fn usek_na_preskocenie(&self) -> Option<&Usek> {
        self.useky.iter().find(|u| {
            matches!(u.druh, DruhUseku::Uvod | DruhUseku::Zhrnutie)
                && u.do_ms.is_some_and(|d| self.poloha_ms >= u.od_ms && self.poloha_ms < d)
        })
    }

    /// Tlačidlá v poradí zľava (závisí od polohy – Preskočiť len v úvode či zhrnutí).
    pub fn tlacidla(&self) -> Vec<TlacidloOsd> {
        let mut v = Vec::new();
        if self.usek_na_preskocenie().is_some() {
            v.push(TlacidloOsd::Preskocit);
        }
        if self.predosly {
            v.push(TlacidloOsd::PredoslyDiel);
        }
        if self.dalsi {
            v.push(TlacidloOsd::DalsiDiel);
        }
        v.extend([TlacidloOsd::Spat10, TlacidloOsd::PrehratPauza, TlacidloOsd::Dopredu10]);
        if self.kapitoly.len() >= 2 {
            v.push(TlacidloOsd::Kapitoly);
        }
        if self.zvuk.len() >= 2 {
            v.push(TlacidloOsd::Zvuk);
        }
        if !self.titulky.is_empty() {
            v.push(TlacidloOsd::Titulky);
        }
        v
    }

    fn cela() -> Option<Obdlznik> {
        Some(Obdlznik::novy(0.0, 0.0, W, H))
    }

    /// Oblasť panelu s rámikom zamerania (bublina času je vnútri panelu).
    fn oblast_panelu(&self) -> Obdlznik {
        let pn = self.roz.panel;
        Obdlznik::novy(pn.x - 8.0, pn.y - 8.0, pn.w + 16.0, pn.h + 16.0)
    }

    /// Riadok času (čísla, os, bod polohy) – pri behu sa prekreslí len on.
    fn oblast_casu(&self) -> Obdlznik {
        let ro = &self.roz;
        let o = self.stupnica.rozmer(24.0) + 8.0;
        Obdlznik::novy(ro.panel.x, ro.os_y - o, ro.panel.w, ro.os_h + 2.0 * o)
    }

    /// Zoznam stôp vpravo (body).
    /// Panel zoznamu stôp: výška podľa počtu položiek, pri spodnom okraji (tam, kde bolo tlačidlo).
    fn obdlznik_zoznamu(&self) -> Obdlznik {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let o = self.oblast_zoznamu();
        let p = r(24.0);
        let n = self.pocet_v_zozname();
        let hlavicka = p + (orchidea_pismo::HORE - orchidea_pismo::DOLE) * st.nadpis.velkost + r(24.0);
        let vyska_riadku = (orchidea_pismo::HORE - orchidea_pismo::DOLE) * st.text.velkost + r(28.0);
        let h = (hlavicka + n as f32 * vyska_riadku + p).min(H - 2.0 * st.okraj_y());
        Obdlznik::novy(o.x + 8.0, H - st.okraj_y() - h, o.w - 16.0, h)
    }

    fn oblast_zoznamu(&self) -> Obdlznik {
        let st = &self.stupnica;
        let w = st.rozmer(720.0).min(W - 2.0 * st.okraj_x());
        Obdlznik::novy(
            W - st.okraj_x() - w - 8.0,
            st.okraj_y() - 8.0,
            w + 16.0,
            H - 2.0 * st.okraj_y() + 16.0,
        )
    }

    /// H87: oblasť panela zoznamu stôp s okrajom (vyhladený okraj tvaru) – pri otvorení a zatvorení zoznamu sa
    /// prekreslí len ona (a oblasť dolného panela), nie celá rovina.
    fn oblast_panela_zoznamu(&self) -> Obdlznik {
        let o = self.obdlznik_zoznamu();
        Obdlznik::novy(o.x - 8.0, o.y - 8.0, o.w + 16.0, o.h + 16.0)
    }

    /// H87: rozloženie riadkov zoznamu stôp – to isté, čo kreslí [`OsdS3::kresli_zoznam`] (ten ho používa).
    fn riadky_zoznamu(&self) -> RiadkyZoznamu {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let o = self.obdlznik_zoznamu();
        let (y, h) = (o.y, o.h);
        let p = r(24.0);
        let vyska_riadku = (orchidea_pismo::HORE - orchidea_pismo::DOLE) * st.text.velkost + r(28.0);
        let zn = y + p + orchidea_pismo::HORE * st.nadpis.velkost;
        let hore = zn - orchidea_pismo::DOLE * st.nadpis.velkost + r(24.0);
        let vidno = (((y + h - p - hore) / vyska_riadku + 1e-3).floor() as usize).max(1);
        let n = self.pocet_v_zozname();
        let pocet = n.min(vidno);
        let od = self.riadok.saturating_sub(pocet.saturating_sub(1)).min(n - pocet);
        RiadkyZoznamu { o, p, zn, hore, vyska_riadku, od, pocet }
    }

    /// H87: oblasť riadku `i` zoznamu (zvýraznenie, rámik zamerania a vyhladený okraj); `None` = riadok nevidno.
    fn oblast_riadku(&self, z: &RiadkyZoznamu, i: usize) -> Option<Obdlznik> {
        if i < z.od || i >= z.od + z.pocet {
            return None;
        }
        let ry = z.hore + (i - z.od) as f32 * z.vyska_riadku;
        let rh = z.vyska_riadku - self.stupnica.rozmer(8.0);
        let (rx, rw) = (z.o.x + z.p / 2.0, z.o.w - z.p);
        // rámik zamerania leží von z riadku (odstup + hrúbka), +4 body na vyhladenie
        let m = TV_ZAMERANIE_ODSTUP + TV_ZAMERANIE_HRUBKA + 4.0;
        Some(Obdlznik::novy(rx - m, ry - m, rw + 2.0 * m, rh + 2.0 * m))
    }

    /// H87: oblasť všetkých viditeľných riadkov zoznamu (posun zoznamu, zmena kapitoly).
    fn oblast_riadkov(&self) -> Obdlznik {
        let z = self.riadky_zoznamu();
        let prvy = self.oblast_riadku(&z, z.od);
        let posledny = self.oblast_riadku(&z, z.od + z.pocet.saturating_sub(1));
        match (prvy, posledny) {
            (Some(a), Some(b)) => a.spoj(&b),
            _ => self.oblast_panela_zoznamu(),
        }
    }

    /// H87: zameranie v zozname sa presunulo zo `stary` na terajší riadok – oblasť týchto dvoch riadkov; keď sa
    /// zoznam posunul (iný prvý viditeľný riadok), všetky riadky.
    fn oblast_presunu(&self, od_pred: usize, stary: usize) -> Obdlznik {
        let z = self.riadky_zoznamu();
        if z.od != od_pred {
            return self.oblast_riadkov();
        }
        match (self.oblast_riadku(&z, stary), self.oblast_riadku(&z, self.riadok)) {
            (Some(a), Some(b)) => a.spoj(&b),
            _ => self.oblast_riadkov(),
        }
    }

    /// H87: otvorenie alebo zatvorenie zoznamu – oblasť toho, čo zmizne (`pred`), spojená s tým, čo sa ukáže
    /// (dolný panel s clonou alebo panel zoznamu).
    fn oblast_prechodu(&self, pred: Option<Obdlznik>) -> Option<Obdlznik> {
        let po = self.oblast_obrazu();
        match (pred, po) {
            (Some(a), Some(b)) => Some(a.spoj(&b)),
            _ => Self::cela(),
        }
    }

    /// Ukáže skryté OSD so zameraním na `zona` (časová os alebo pás tlačidiel na Prehrať/Pozastaviť).
    ///
    /// **H421:** ▲ pri skrytom OSD otvorí okno Zvuk a titulky (film bez stôp na výber – časovú os ako doteraz);
    /// panel bez akcie ukáže ▼, Ponuka a Info.
    ///
    /// **H119 (vlastník 8. 12. na 02, bod 10: „◀ ▶ hneď na časovú os a pretáčať, OK = pauza/prehrať, ▼ = pás
    /// nástrojov“):** OSD otvorené klávesom OK, ▲, ◀ ▶ má zameranie na **časovej osi** (◀ ▶ potom pretáča, OK =
    /// Prehrať/Pozastaviť); ▼ a Ponuka otvoria **pás tlačidiel** (Zvuk, Titulky, Kapitoly …). Predtým vždy pás
    /// tlačidiel – ◀ ▶ po OK chodili po tlačidlách namiesto pretáčania.
    fn zobraz(&mut self, zona: ZonaOsd) -> Option<Obdlznik> {
        self.aktivita_ms = self.cas_ms;
        if self.viditelne {
            return None;
        }
        self.viditelne = true;
        self.zona = zona;
        self.tlacidlo = TlacidloOsd::PrehratPauza;
        self.ciel_ms = None;
        // H84: panel OSD kreslí len v oblasti svojho pozadia (clona a panel) – nie celá rovina
        self.oblast_pozadia().or_else(Self::cela)
    }

    fn skry(&mut self) -> Option<Obdlznik> {
        if !self.viditelne {
            return None;
        }
        let oblast = self.oblast_obrazu().or_else(Self::cela);
        if self.zona == ZonaOsd::ZvukTitulky {
            // H421: okno Zvuk a titulky (tlačidlo zvuku) sa skrylo samo – nabudúce OSD od časovej osi
            self.zona = ZonaOsd::Os;
            self.zt_kratko = false;
        }
        self.viditelne = false;
        self.ciel_ms = None;
        oblast
    }

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostOsd) -> OdozvaOsd {
        match u {
            UdalostOsd::Cas(t) => {
                self.cas_ms = t;
                // H451: hláška vypršala – názov späť
                if self.hlaska.is_some_and(|(_, do_ms)| t >= do_ms) {
                    self.hlaska = None;
                    if self.viditelne && !self.je_okno() {
                        return OdozvaOsd { prikaz: None, prekresli: Some(self.oblast_panelu()) };
                    }
                }
                // H421: okno Zvuk a titulky z tlačidla zvuku sa skryje samo (kým sa v ňom nestlačí šípka)
                let caka = self.pauza
                    || self.ciel_ms.is_some()
                    || (self.je_okno() && !(self.zona == ZonaOsd::ZvukTitulky && self.zt_kratko))
                    || matches!(self.odpocet, Some(OdpocetOsd::Bezi | OdpocetOsd::Otazka));
                if self.viditelne && !caka && t.saturating_sub(self.aktivita_ms) >= SKRYTIE_MS {
                    return OdozvaOsd { prikaz: None, prekresli: self.skry() };
                }
                OdozvaOsd::default()
            }
            UdalostOsd::Stav { poloha_ms, dlzka_ms, pauza } => {
                let tlacidla_pred = self.tlacidla();
                let sekunda_pred = (self.poloha_ms / 1000, self.dlzka_ms / 1000);
                let pauza_pred = self.pauza;
                let kapitoly_pred = (self.aktualna_kapitola(), self.dlzka_ms >= 3_600_000);
                // H215: sekunda odpočtu pred zmenou polohy (tlačidlo Ďalší diel sa prekreslí pri každej novej)
                let odpocet_pred = self.odpocet_s();
                self.poloha_ms = poloha_ms;
                self.dlzka_ms = dlzka_ms;
                self.pauza = pauza;
                // H215: odpočet ďalšieho dielu (začiatok, koniec, posun späť)
                if let Some(o) = self.krok_odpoctu() {
                    return o;
                }
                // H222: otázka stojí – obraz OSD sa nemení (bez riadku času, chladný systém)
                if !self.viditelne || self.odpocet == Some(OdpocetOsd::Otazka) {
                    return OdozvaOsd::default();
                }
                // H215: iná sekunda odpočtu – tlačidlo Ďalší diel (text) v paneli
                if self.odpocet_s() != odpocet_pred && !self.je_okno() {
                    return OdozvaOsd { prikaz: None, prekresli: Some(self.oblast_panelu()) };
                }
                if self.je_okno() {
                    // H87: v otvorenom zozname kapitol ide plný kruh s polohou filmu a zápis času s dĺžkou – len
                    // riadky (doteraz ostal starý stav na obrazovke až do ďalšieho klávesu)
                    let kapitoly = (self.aktualna_kapitola(), self.dlzka_ms >= 3_600_000);
                    if self.zona == ZonaOsd::Kapitoly && kapitoly != kapitoly_pred {
                        return OdozvaOsd { prikaz: None, prekresli: Some(self.oblast_riadkov()) };
                    }
                    return OdozvaOsd::default();
                }
                let tlacidla = self.tlacidla();
                if tlacidla != tlacidla_pred || pauza != pauza_pred {
                    if !tlacidla.contains(&self.tlacidlo) {
                        self.tlacidlo = TlacidloOsd::PrehratPauza;
                    }
                    return OdozvaOsd { prikaz: None, prekresli: Some(self.oblast_panelu()) };
                }
                if (poloha_ms / 1000, dlzka_ms / 1000) != sekunda_pred {
                    return OdozvaOsd { prikaz: None, prekresli: Some(self.oblast_casu()) };
                }
                OdozvaOsd::default()
            }
            UdalostOsd::Kluc(k) => self.kluc(k),
            u @ (UdalostOsd::ZvukATitulky
            | UdalostOsd::DalsiZvuk
            | UdalostOsd::Titulky
            | UdalostOsd::Info) => self.tlacidlo_zt(u),
        }
    }

    fn posun_o(&self, dopredu: bool) -> u64 {
        if dopredu {
            (self.poloha_ms + KROK_MS).min(self.dlzka_ms.saturating_sub(1000).max(self.poloha_ms))
        } else {
            self.poloha_ms.saturating_sub(KROK_MS)
        }
    }

    fn kluc(&mut self, k: Kluc) -> OdozvaOsd {
        let panel = Some(self.oblast_panelu());
        // H222: otázka „Pozeráš ešte?“ – OK = Pokračovať (ďalší diel hneď), Späť = Skončiť (film končí); ostatné
        // šípky nič (Stop, Domov, pauza a pretáčanie idú prehrávaču ako inak – ovládač nie je zablokovaný)
        if self.odpocet == Some(OdpocetOsd::Otazka) {
            self.aktivita_ms = self.cas_ms;
            return match k {
                Kluc::Ok => {
                    self.odpocet = Some(OdpocetOsd::Hotovy);
                    OdozvaOsd { prikaz: Some(PrikazOsd::DalsiDiel), prekresli: Self::cela() }
                }
                Kluc::Spat => {
                    self.odpocet = Some(OdpocetOsd::Zruseny);
                    self.skry();
                    OdozvaOsd { prikaz: Some(PrikazOsd::Koniec), prekresli: Self::cela() }
                }
                _ => OdozvaOsd::default(),
            };
        }
        // H215: Späť počas odpočtu ho zruší (OSD sa potom skryje ako inak); OK na Ďalší diel = hneď
        if k == Kluc::Spat && self.odpocet == Some(OdpocetOsd::Bezi) {
            self.odpocet = Some(OdpocetOsd::Zruseny);
        }
        if !self.viditelne {
            return match k {
                Kluc::Spat => OdozvaOsd { prikaz: Some(PrikazOsd::Koniec), prekresli: None },
                Kluc::Ok => {
                    OdozvaOsd { prikaz: Some(PrikazOsd::PauzaPrepni), prekresli: self.zobraz(ZonaOsd::Os) }
                }
                Kluc::Vlavo | Kluc::Vpravo => {
                    let ciel = self.posun_o(k == Kluc::Vpravo);
                    OdozvaOsd { prikaz: Some(PrikazOsd::Posun(ciel)), prekresli: self.zobraz(ZonaOsd::Os) }
                }
                // H421: ▲ = okno Zvuk a titulky (bez stôp na výber časová os ako doteraz)
                Kluc::Hore if self.ma_zvuk_a_titulky() => {
                    OdozvaOsd { prikaz: None, prekresli: self.otvor_zt(false, false) }
                }
                Kluc::Hore => OdozvaOsd { prikaz: None, prekresli: self.zobraz(ZonaOsd::Os) },
                Kluc::Dole | Kluc::Ponuka => {
                    OdozvaOsd { prikaz: None, prekresli: self.zobraz(ZonaOsd::Tlacidla) }
                }
                _ => OdozvaOsd::default(),
            };
        }
        self.aktivita_ms = self.cas_ms;
        let nic = OdozvaOsd::default();
        match self.zona {
            ZonaOsd::ZvukTitulky => self.kluc_zt(k),
            ZonaOsd::Zvuk | ZonaOsd::Titulky | ZonaOsd::Kapitoly => {
                let n = self.pocet_v_zozname();
                // H87: pred zmenou – prvý viditeľný riadok, zameraný riadok a panel zoznamu
                let (od_pred, stary) = (self.riadky_zoznamu().od, self.riadok);
                let zoznam = Some(self.oblast_panela_zoznamu());
                match k {
                    Kluc::Hore if self.riadok > 0 => self.riadok -= 1,
                    Kluc::Dole if self.riadok + 1 < n => self.riadok += 1,
                    Kluc::Hore | Kluc::Dole => return nic,
                    Kluc::Ok => {
                        let prikaz = match self.zona {
                            ZonaOsd::Zvuk => {
                                self.zvuk_vybrany = Some(self.riadok);
                                PrikazOsd::Zvuk(self.zvuk[self.riadok].prud)
                            }
                            ZonaOsd::Kapitoly => PrikazOsd::Posun(self.kapitoly[self.riadok].od_ms),
                            _ => {
                                self.titulky_vybrane = self.riadok;
                                PrikazOsd::Titulky(
                                    self.riadok.checked_sub(1).map(|i| self.titulky[i].id.clone()),
                                )
                            }
                        };
                        self.zona = ZonaOsd::Tlacidla;
                        // H87: panel zoznamu zmizne, dolný panel sa vráti – nie celá rovina
                        return OdozvaOsd { prikaz: Some(prikaz), prekresli: self.oblast_prechodu(zoznam) };
                    }
                    Kluc::Spat | Kluc::Vlavo => {
                        self.zona = ZonaOsd::Tlacidla;
                        return OdozvaOsd { prikaz: None, prekresli: self.oblast_prechodu(zoznam) };
                    }
                    _ => return nic,
                }
                // H87: pohyb v zozname – len dva zmenené riadky (pri posune zoznamu všetky riadky)
                OdozvaOsd { prikaz: None, prekresli: Some(self.oblast_presunu(od_pred, stary)) }
            }
            ZonaOsd::Os => {
                match k {
                    Kluc::Vlavo | Kluc::Vpravo => {
                        let z = self.ciel_ms.unwrap_or(self.poloha_ms);
                        self.ciel_ms = Some(if k == Kluc::Vpravo {
                            (z + KROK_MS).min(self.dlzka_ms.saturating_sub(1000).max(z))
                        } else {
                            z.saturating_sub(KROK_MS)
                        });
                    }
                    Kluc::Ok => {
                        let prikaz = match self.ciel_ms.take() {
                            Some(c) => PrikazOsd::Posun(c),
                            None => PrikazOsd::PauzaPrepni,
                        };
                        return OdozvaOsd { prikaz: Some(prikaz), prekresli: panel };
                    }
                    Kluc::Dole => {
                        self.ciel_ms = None;
                        self.zona = ZonaOsd::Tlacidla;
                    }
                    // H421: ▲ nad časovou osou = okno Zvuk a titulky (zatvorenie sa vráti na os)
                    Kluc::Hore if self.ma_zvuk_a_titulky() => {
                        self.ciel_ms = None;
                        return OdozvaOsd { prikaz: None, prekresli: self.otvor_zt(false, false) };
                    }
                    Kluc::Spat => {
                        if self.ciel_ms.take().is_none() {
                            return OdozvaOsd { prikaz: None, prekresli: self.skry() };
                        }
                    }
                    _ => return nic,
                }
                OdozvaOsd { prikaz: None, prekresli: panel }
            }
            ZonaOsd::Tlacidla => {
                let vsetky = self.tlacidla();
                let rad = self.rad(self.tlacidlo);
                let tl: Vec<TlacidloOsd> = vsetky.iter().copied().filter(|&t| self.rad(t) == rad).collect();
                let i = tl.iter().position(|t| *t == self.tlacidlo).unwrap_or(0);
                match k {
                    Kluc::Vlavo if i > 0 => self.tlacidlo = tl[i - 1],
                    Kluc::Vpravo if i + 1 < tl.len() => self.tlacidlo = tl[i + 1],
                    Kluc::Vlavo | Kluc::Vpravo => return nic,
                    Kluc::Hore => match vsetky.iter().find(|&&t| self.rad(t) < rad) {
                        Some(&t) => self.tlacidlo = t,
                        None => self.zona = ZonaOsd::Os,
                    },
                    Kluc::Dole if rad == 0 => self.tlacidlo = TlacidloOsd::PrehratPauza,
                    Kluc::Spat => return OdozvaOsd { prikaz: None, prekresli: self.skry() },
                    Kluc::Ok => {
                        let prikaz = match self.tlacidlo {
                            TlacidloOsd::Preskocit => {
                                self.usek_na_preskocenie().and_then(|u| u.do_ms).map(PrikazOsd::Posun)
                            }
                            TlacidloOsd::DalsiDiel => {
                                if self.odpocet.is_some() {
                                    self.odpocet = Some(OdpocetOsd::Hotovy);
                                }
                                Some(PrikazOsd::DalsiDiel)
                            }
                            TlacidloOsd::PredoslyDiel => Some(PrikazOsd::PredoslyDiel),
                            TlacidloOsd::Spat10 => Some(PrikazOsd::Posun(self.posun_o(false))),
                            TlacidloOsd::Dopredu10 => Some(PrikazOsd::Posun(self.posun_o(true))),
                            TlacidloOsd::PrehratPauza => Some(PrikazOsd::PauzaPrepni),
                            // H87: otvorenie zoznamu – dolný panel s clonou zmizne a ukáže sa panel zoznamu; prekreslí
                            // sa len ich spoločná oblasť, nie celá rovina
                            TlacidloOsd::Zvuk => {
                                let pred = self.oblast_pozadia();
                                self.zona = ZonaOsd::Zvuk;
                                self.riadok = self.zvuk_vybrany.unwrap_or(0);
                                return OdozvaOsd { prikaz: None, prekresli: self.oblast_prechodu(pred) };
                            }
                            TlacidloOsd::Titulky => {
                                let pred = self.oblast_pozadia();
                                self.zona = ZonaOsd::Titulky;
                                self.riadok = self.titulky_vybrane;
                                return OdozvaOsd { prikaz: None, prekresli: self.oblast_prechodu(pred) };
                            }
                            TlacidloOsd::Kapitoly => {
                                let pred = self.oblast_pozadia();
                                self.zona = ZonaOsd::Kapitoly;
                                self.riadok = self.aktualna_kapitola().unwrap_or(0);
                                return OdozvaOsd { prikaz: None, prekresli: self.oblast_prechodu(pred) };
                            }
                        };
                        return OdozvaOsd { prikaz, prekresli: panel };
                    }
                    _ => return nic,
                }
                OdozvaOsd { prikaz: None, prekresli: panel }
            }
        }
    }

    /// **H421:** kláves v okne Zvuk a titulky: ▲ ▼ v stĺpci, ◀ ▶ medzi stĺpcami (◀ v prvom zavrie ako v zoznamoch),
    /// OK vyberie a zavrie, Späť zavrie. Šípka zruší samoskrytie (okno z tlačidla zvuku ostane).
    fn kluc_zt(&mut self, k: Kluc) -> OdozvaOsd {
        let nic = OdozvaOsd::default();
        let okno = Some(self.oblast_okna_zt());
        let (n_zvuk, n_tit) =
            (self.riadkov_zvuku(), if self.titulky.is_empty() { 0 } else { self.titulky.len() + 1 });
        match k {
            Kluc::Hore | Kluc::Dole => {
                self.zt_kratko = false;
                let (r, n) =
                    if self.zt_titulky { (&mut self.zt_tit, n_tit) } else { (&mut self.zt_zvuk, n_zvuk) };
                match k {
                    Kluc::Hore if *r > 0 => *r -= 1,
                    Kluc::Dole if *r + 1 < n => *r += 1,
                    _ => return nic,
                }
            }
            Kluc::Vpravo if !self.zt_titulky && n_tit > 0 => {
                self.zt_kratko = false;
                self.zt_titulky = true;
            }
            Kluc::Vlavo if self.zt_titulky && n_zvuk > 0 => {
                self.zt_kratko = false;
                self.zt_titulky = false;
            }
            Kluc::Vlavo | Kluc::Spat => return OdozvaOsd { prikaz: None, prekresli: self.zavri_zt() },
            Kluc::Ok if !self.zt_titulky && self.zt_zvuk >= self.zvuk.len() => {
                let Some(v) = &mut self.vyrovnanie else { return nic };
                *v = v.dalsi();
                self.zt_kratko = false;
                return OdozvaOsd { prikaz: Some(PrikazOsd::Vyrovnanie(*v)), prekresli: okno };
            }
            Kluc::Ok => {
                let prikaz = if self.zt_titulky {
                    self.titulky_vybrane = self.zt_tit;
                    PrikazOsd::Titulky(self.zt_tit.checked_sub(1).map(|i| self.titulky[i].id.clone()))
                } else {
                    self.zvuk_vybrany = Some(self.zt_zvuk);
                    PrikazOsd::Zvuk(self.zvuk[self.zt_zvuk].prud)
                };
                return OdozvaOsd { prikaz: Some(prikaz), prekresli: self.zavri_zt() };
            }
            _ => return nic,
        }
        OdozvaOsd { prikaz: None, prekresli: okno }
    }

    /// **H421:** rozloženie okna Zvuk a titulky – vpravo dole ako zoznam stôp, stĺpec zvuku (ak sú stopy) a titulkov
    /// (ak sú); výška podľa dlhšieho stĺpca, najviac výška bezpečnej plochy (dlhý stĺpec sa posúva).
    fn okno_zt(&self) -> OknoZt {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let p = r(24.0);
        let mut druhy = Vec::new();
        if self.riadkov_zvuku() > 0 {
            druhy.push(false);
        }
        if !self.titulky.is_empty() {
            druhy.push(true);
        }
        let c = druhy.len().max(1) as f32;
        let w = (c * r(640.0) + (c + 1.0) * p).min(W - 2.0 * st.okraj_x());
        let sirka_stlpca = (w - (c + 1.0) * p) / c;
        let n =
            self.riadkov_zvuku().max(if self.titulky.is_empty() { 0 } else { self.titulky.len() + 1 }).max(1);
        let hlavicka = p + (orchidea_pismo::HORE - orchidea_pismo::DOLE) * st.nadpis.velkost + r(24.0);
        let vyska_riadku = (orchidea_pismo::HORE - orchidea_pismo::DOLE) * st.text.velkost + r(28.0);
        let napoveda_h = (orchidea_pismo::HORE - orchidea_pismo::DOLE) * st.popis.velkost + r(16.0);
        let h = (hlavicka + n as f32 * vyska_riadku + napoveda_h + p).min(H - 2.0 * st.okraj_y());
        let o = Obdlznik::novy(W - st.okraj_x() - w, H - st.okraj_y() - h, w, h);
        let zn = o.y + p + orchidea_pismo::HORE * st.nadpis.velkost;
        let hore = zn - orchidea_pismo::DOLE * st.nadpis.velkost + r(24.0);
        let napoveda = o.y + o.h - p + orchidea_pismo::DOLE * st.popis.velkost;
        let dno_riadkov = napoveda - orchidea_pismo::HORE * st.popis.velkost - r(16.0);
        let vidno = (((dno_riadkov - hore) / vyska_riadku + 1e-3).floor() as usize).max(1);
        let stlpce = druhy
            .iter()
            .enumerate()
            .map(|(i, &t)| (t, o.x + p + i as f32 * (sirka_stlpca + p), sirka_stlpca))
            .collect();
        OknoZt { o, p, zn, hore, vyska_riadku, vidno, stlpce, napoveda }
    }

    /// **H421:** oblasť okna Zvuk a titulky s okrajom (vyhladený tvar a rámik zamerania).
    fn oblast_okna_zt(&self) -> Obdlznik {
        let o = self.okno_zt().o;
        Obdlznik::novy(o.x - 8.0, o.y - 8.0, o.w + 16.0, o.h + 16.0)
    }

    /// **H421:** nakreslí okno Zvuk a titulky: nadpisy stĺpcov, riadky stôp (prepínač pri vybranej, zameranie len
    /// v zameranom stĺpci) a riadok nápovedy so žltou bodkou.
    fn kresli_okno_zt(&self, k: &mut Kreslic, v: &Vzhlad) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let z = self.okno_zt();
        k.obdlznik_a(z.o.x, z.o.y, z.o.w, z.o.h, R_VELKE, t.okolie, krytie_panelu(t));
        for &(tit, x, w) in &z.stlpce {
            let nadpis = texty::text(j, if tit { "s3.osd.titulky" } else { "s3.osd.zvuk" });
            k.text(&skrat(k, nadpis, w, st.nadpis), x, z.zn, st.nadpis, t.text);
            let (n, zamerany, vybrany) = if tit {
                (self.titulky.len() + 1, self.zt_tit, self.titulky_vybrane)
            } else {
                (self.riadkov_zvuku(), self.zt_zvuk, self.zvuk_vybrany.unwrap_or(usize::MAX))
            };
            let pocet = n.min(z.vidno);
            let od = zamerany.saturating_sub(pocet.saturating_sub(1)).min(n - pocet);
            for i in od..od + pocet {
                let ry = z.hore + (i - od) as f32 * z.vyska_riadku;
                let rh = z.vyska_riadku - r(8.0);
                let (text, druh, zapnuty) = match self.vyrovnanie {
                    _ if tit => (self.text_titulkov(j, i), None, vybrany == i),
                    // H504: plný kruh = zapnuté (aj automaticky)
                    Some(r) if i == self.zvuk.len() => (
                        texty::text(j, "s3.osd.vyrovnanie").to_string(),
                        Some(
                            match r {
                                // celé slovo by na užšom stĺpci skrátilo názov riadka
                                Rezim::Automaticky => texty::text(j, "s3.osd.vyrovnanie.automaticky"),
                                r => texty::text(j, crate::nastavenia::kluc_vyrovnania(r)),
                            }
                            .to_string(),
                        ),
                        r != Rezim::Vypnute,
                    ),
                    _ => (self.text_zvuku(j, i), self.druh_zvuku(i), vybrany == i),
                };
                let ma_zameranie = tit == self.zt_titulky && i == zamerany;
                self.kresli_riadok(k, v, (x, ry, w, rh), &text, druh, zapnuty, ma_zameranie);
            }
        }
        // nápoveda: žltá bodka (žlté tlačidlo) a text
        let rb = (st.popis.velkost * 0.3).round();
        let stred = z.napoveda - orchidea_pismo::HORE * st.popis.velkost * 0.4;
        let x0 = z.o.x + z.p;
        k.kruh(x0 + rb, stred, rb, ZLTA);
        let tx = x0 + 2.0 * rb + r(12.0);
        let napoveda = texty::text(j, "s3.osd.napoveda_zt");
        let w = z.o.x + z.o.w - z.p - tx;
        k.text(&skrat(k, napoveda, w, st.popis), tx, z.napoveda, st.popis, t.text_druhy);
    }

    /// Riadok zoznamu stôp (zoznam aj okno Zvuk a titulky): zvýraznenie a rámik zameraného, prepínač (plný kruh pri
    /// vybranej stope, obrys pri ostatných), text skrátený na šírku a druh zvuku malým písmom za ním (H194).
    #[allow(clippy::too_many_arguments)]
    fn kresli_riadok(
        &self,
        k: &mut Kreslic,
        v: &Vzhlad,
        (rx, ry, rw, rh): (f32, f32, f32, f32),
        text: &str,
        druh: Option<String>,
        vybrany: bool,
        zamerany: bool,
    ) {
        let (t, st) = (v.tema, &self.stupnica);
        let r = |b: f32| st.rozmer(b);
        let p = r(24.0);
        if zamerany {
            k.obdlznik(rx, ry, rw, rh, r(12.0), zmiesaj(t.plocha_vyssia, t.akcent, 70));
        }
        let rk = (st.text.velkost * 0.42).round();
        let (cx, cy) = (rx + p / 2.0 + rk, ry + rh / 2.0);
        if vybrany {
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
        let zt = zakladna_v_strede(ry, rh, st.text);
        let koniec = rx + rw - p / 2.0;
        let wd = druh.as_ref().map_or(0.0, |d| r(16.0) + k.sirka(d, st.popis));
        let skrateny = skrat(k, text, (koniec - tx - wd).max(0.0), st.text);
        k.text(&skrateny, tx, zt, st.text, t.text);
        if let Some(d) = druh {
            let x = tx + k.sirka(&skrateny, st.text) + r(16.0);
            if x + k.sirka(&d, st.popis) <= koniec + 0.5 {
                k.text(&d, x, zt, st.popis, if zamerany { t.text } else { t.text_druhy });
            }
        }
        if zamerany {
            prvky_tv::zameranie(k, t, rx, ry, rw, rh, r(12.0));
        }
    }

    // ------------------------------------------------------------------------------------- kreslenie

    /// Text zvukovej stopy: meno (alebo jazyk) a komentár; druh zvuku (kodek a kanály) zvlášť –
    /// [`OsdS3::druh_zvuku`].
    fn text_zvuku(&self, j: Jazyk, i: usize) -> String {
        let z = &self.zvuk[i];
        // H168: meno jazyka v jazyku obrazovky, názov stopy len ako doplnok (bod 12)
        let mut t = meno_stopy(j, z.jazyk.as_deref(), z.nazov.as_deref())
            .unwrap_or_else(|| texty::text_s(j, "s3.osd.stopa", &[("n", &(i + 1).to_string())]));
        if z.komentar {
            t = format!("{t} · {}", texty::text(j, "s3.osd.komentar"));
        }
        t
    }

    /// **H194 (vlastník 10. 12. 17:50 na 02):** druh zvuku stopy `i` – kodek a kanály („AAC 2.0“, „E-AC-3 5.1“,
    /// „DTS 5.1“); v zozname zvuku malým písmom za menom stopy. `None` = server ich neuviedol.
    pub fn druh_zvuku(&self, i: usize) -> Option<String> {
        let z = self.zvuk.get(i)?;
        let technika: Vec<String> =
            z.kodek.iter().map(|k| meno_kodeku(k)).chain(z.kanaly.map(kanaly_text)).collect();
        (!technika.is_empty()).then(|| technika.join(" "))
    }

    /// Text titulkov (0 = vypnuté).
    fn text_titulkov(&self, j: Jazyk, i: usize) -> String {
        let Some(t) = i.checked_sub(1).map(|i| &self.titulky[i]) else {
            return texty::text(j, "s3.osd.vypnute").to_string();
        };
        let mut s = meno_stopy(j, t.jazyk.as_deref(), t.nazov.as_deref())
            .unwrap_or_else(|| texty::text_s(j, "s3.osd.stopa", &[("n", &i.to_string())]));
        if t.sdh {
            s.push_str(" (SDH)");
        }
        if t.vynutene {
            s = format!("{s} · {}", texty::text(j, "s3.osd.vynutene"));
        }
        s
    }

    /// Text kapitoly: „N. názov · čas“ alebo „Kapitola N · čas“.
    fn text_kapitoly(&self, j: Jazyk, i: usize) -> String {
        let k = &self.kapitoly[i];
        let cas = cas_text(k.od_ms, self.dlzka_ms >= 3_600_000);
        match &k.nazov {
            Some(n) => format!("{}. {n} · {cas}", i + 1),
            None => {
                format!("{} · {cas}", texty::text_s(j, "s3.osd.kapitola", &[("n", &(i + 1).to_string())]))
            }
        }
    }

    /// Nakreslí OSD nad podklad farby `pod` (skúšky, návrh).
    pub fn kresli(&self, v: &Vzhlad, mierka: f32, pod: u32) -> Kreslic {
        let mut k = Kreslic::novy(W, H, mierka, pod);
        self.kresli_do(&mut k, v);
        k
    }

    /// Body ARGB roviny OSD s predvynásobenou priehľadnosťou (skryté OSD = celá rovina priehľadná).
    pub fn argb(&self, v: &Vzhlad, mierka: f32) -> Vec<u32> {
        argb_roviny(mierka, |k| self.kresli_do(k, v))
    }

    /// Horný okraj toho, čo OSD práve zakrýva (panel alebo zoznam stôp) – titulky idú nad neho; `None` = skryté.
    pub fn horny_okraj(&self) -> Option<f32> {
        if !self.viditelne {
            return None;
        }
        Some(match self.zona {
            ZonaOsd::Zvuk | ZonaOsd::Titulky | ZonaOsd::Kapitoly => self.obdlznik_zoznamu().y,
            ZonaOsd::ZvukTitulky => self.okno_zt().o.y,
            _ => self.roz.panel.y,
        })
    }

    /// Nakreslí OSD do kresliča (nad obsah, ktorý v ňom už je – napr. snímku filmu v návrhu).
    pub fn kresli_do(&self, k: &mut Kreslic, v: &Vzhlad) {
        self.kresli_pozadie(k, v);
        self.kresli_popredie(k, v);
    }

    /// H84: oblasť pozadia OSD (clona a panel) v bodoch – kým je OSD zobrazené, pozadie sa nemení, hostiteľ ho môže
    /// držať nakreslené a prekresľovať len popredie ([`RovinaArgb::prekresli_s_pozadim`]). `None` = OSD bez pozadia
    /// (skryté alebo zoznam stôp).
    pub fn oblast_pozadia(&self) -> Option<Obdlznik> {
        if !self.viditelne || self.je_okno() {
            return None;
        }
        // clona siaha od panela nahor o prechod; +2 body – vyhladený okraj tvaru siaha bod za obdĺžnik
        let y = self.roz.panel.y - self.stupnica.rozmer(220.0) - 2.0;
        Some(Obdlznik::novy(-2.0, y, W + 4.0, H - y + 2.0))
    }

    /// H84: pozadie OSD – jemné stmavenie spodku obrazu a panel (prvá časť [`OsdS3::kresli_do`]).
    pub fn kresli_pozadie(&self, k: &mut Kreslic, v: &Vzhlad) {
        if self.oblast_pozadia().is_none() {
            return;
        }
        let t = v.tema;
        let pn = self.roz.panel;
        let prechod = self.stupnica.rozmer(220.0);
        k.clona_s_prechodom(0.0, pn.y, W, H - pn.y, 0x000000, 110, prechod, SmerPrechodu::Nahor);
        k.obdlznik_a(pn.x, pn.y, pn.w, pn.h, R_VELKE, t.okolie, krytie_panelu(t));
    }

    /// H84: popredie OSD – názov, riadok času a tlačidlá, alebo zoznam stôp (druhá časť [`OsdS3::kresli_do`]).
    pub fn kresli_popredie(&self, k: &mut Kreslic, v: &Vzhlad) {
        if !self.viditelne {
            return;
        }
        let (t, st) = (v.tema, &self.stupnica);
        if self.zona == ZonaOsd::ZvukTitulky {
            self.kresli_okno_zt(k, v);
            return;
        }
        if self.je_zoznam() {
            self.kresli_zoznam(k, v);
            return;
        }
        let ro = &self.roz;
        let pn = ro.panel;
        let (x0, x1) = (pn.x + ro.p, pn.x + pn.w - ro.p);
        if self.odpocet == Some(OdpocetOsd::Otazka) {
            self.kresli_otazku(k, v, x0, x1);
            return;
        }
        // názov (pri posune na osi ho nahradí bublina s časom)
        if self.ciel_ms.is_none() {
            // H451: hláška (napr. prepnutie zvuku sa nepodarilo) na chvíľu namiesto názvu
            let nazov = self.hlaska().map_or(self.nazov.as_str(), |kl| texty::text(v.jazyk, kl));
            k.text(&skrat(k, nazov, x1 - x0, st.text), x0, ro.nazov, st.text, t.text);
            if let (Some(z), Some(pn_)) = (ro.podnazov, &self.podnazov) {
                k.text(&skrat(k, pn_, x1 - x0, st.popis), x0, z, st.popis, t.text_druhy);
            }
        }
        self.kresli_os(k, v, x0, x1);
        self.kresli_tlacidla(k, v, x0, x1);
    }

    /// **H222:** otázka „Pozeráš ešte?“ v paneli OSD – otázka namiesto názvu, pod ňou názov a diel, v rade tlačidiel
    /// dve voľby: Pokračovať (OK, zamerané) a Skončiť (Späť). Bez riadku času – obraz OSD stojí, kým nepríde
    /// odpoveď alebo koniec dielu.
    fn kresli_otazku(&self, k: &mut Kreslic, v: &Vzhlad, x0: f32, x1: f32) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let ro = &self.roz;
        let otazka = texty::text(j, "s3.osd.pozeras_este");
        k.text(&skrat(k, otazka, x1 - x0, st.text), x0, ro.nazov, st.text, t.text);
        if let (Some(z), Some(pod)) = (ro.podnazov, &self.podnazov) {
            let diel =
                if self.nazov.trim().is_empty() { pod.clone() } else { format!("{} · {pod}", self.nazov) };
            k.text(&skrat(k, &diel, x1 - x0, st.popis), x0, z, st.popis, t.text_druhy);
        }
        let h = ro.tlacidla_h;
        let s_ikony = h * 0.45;
        let mut x = x0;
        for (kluc, ikona, zamerane) in
            [("s3.osd.pokracovat", Some(Ikona::Dalsia), true), ("s3.osd.skoncit", None, false)]
        {
            let p = texty::text(j, kluc);
            let tx = if ikona.is_some() { x + r(24.0) + s_ikony + r(12.0) } else { x + r(28.0) };
            let plna = tx - x + k.sirka(p, st.text) + r(28.0);
            let w = plna.min(x1 - x);
            if w <= h {
                break;
            }
            // skráti sa, len keď by tlačidlo presiahlo panel
            let text = if w < plna { skrat(k, p, w - (tx - x) - r(28.0), st.text) } else { p.to_string() };
            let y = ro.rad_a_y;
            let fill = if zamerane { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha_vyssia };
            k.obdlznik(x, y, w, h, h / 2.0, fill);
            if let Some(i) = ikona {
                k.ikona(i, x + r(24.0), y + (h - s_ikony) / 2.0, s_ikony, t.text);
            }
            k.text(&text, tx, zakladna_v_strede(y, h, st.text), st.text, t.text);
            if zamerane {
                prvky_tv::zameranie(k, t, x, y, w, h, h / 2.0);
            }
            x += w + r(20.0);
        }
    }

    fn kresli_os(&self, k: &mut Kreslic, v: &Vzhlad, x0: f32, x1: f32) {
        let (t, st) = (v.tema, &self.stupnica);
        let r = |b: f32| st.rozmer(b);
        let ro = &self.roz;
        let s_hodinami = self.dlzka_ms >= 3_600_000;
        let vzor = if s_hodinami { "0:00:00" } else { "00:00" };
        let wt = k.sirka_cisel(&format!("–{vzor}"), st.text);
        let z = ro.os_y + ro.os_h;
        // zobrazuje sa celá sekunda – riadok času sa mení raz za sekundu
        let poloha = self.poloha_ms / 1000 * 1000;
        k.cisla(&cas_text(poloha, s_hodinami), x0, z, st.text, t.text);
        // H395: dĺžka neznáma (film IPTV zo servera bez dĺžky, kontajner bez trvania) – zvyšok sa neukazuje („–00:00“)
        if self.dlzka_ms > 0 {
            let zvysok =
                format!("–{}", cas_text((self.dlzka_ms / 1000 * 1000).saturating_sub(poloha), s_hodinami));
            k.cisla_vpravo(&zvysok, x1, z, st.text, t.text_druhy);
        }
        let (bx0, bx1) = (x0 + wt + r(40.0), x1 - wt - r(40.0));
        let hb = r(8.0);
        let by = ro.os_y + ro.os_h / 2.0 - hb / 2.0;
        let podiel = |ms: u64| {
            if self.dlzka_ms == 0 { 0.0 } else { (ms as f32 / self.dlzka_ms as f32).clamp(0.0, 1.0) }
        };
        k.obdlznik(bx0, by, bx1 - bx0, hb, hb / 2.0, zmiesaj(t.plocha_vyssia, t.text, 40));
        let xp = bx0 + (bx1 - bx0) * podiel(poloha);
        k.obdlznik(bx0, by, (xp - bx0).max(hb), hb, hb / 2.0, t.text);
        // začiatky kapitol: medzera v osi (farba panelu)
        let medzera = r(4.0).max(2.0);
        for kap in self.kapitoly.iter().filter(|k| k.od_ms > 0 && k.od_ms < self.dlzka_ms) {
            let x = bx0 + (bx1 - bx0) * podiel(kap.od_ms);
            k.obdlznik(x - medzera / 2.0, by - 1.0, medzera, hb + 2.0, 0.0, t.okolie);
        }
        if self.zona == ZonaOsd::Os {
            let xc = bx0 + (bx1 - bx0) * podiel(self.ciel_ms.unwrap_or(poloha));
            k.kruh(xc, by + hb / 2.0, r(14.0), t.text);
            if let Some(c) = self.ciel_ms {
                // bublina s cieľovým časom nad osou
                let s = cas_text(c, s_hodinami);
                let bw = k.sirka_cisel(&s, st.text) + r(32.0);
                let bh = st.text.velkost + r(24.0);
                let bx = (xc - bw / 2.0).clamp(x0, x1 - bw);
                let byy = ro.os_y - r(20.0) - bh;
                k.obdlznik(bx, byy, bw, bh, bh / 2.0, t.plocha_vyssia);
                k.cisla(&s, bx + r(16.0), zakladna_v_strede(byy, bh, st.text), st.text, t.text);
            }
            let o = r(16.0);
            prvky_tv::zameranie(
                k,
                t,
                bx0 - o,
                ro.os_y - o / 2.0,
                bx1 - bx0 + 2.0 * o,
                ro.os_h + o,
                (ro.os_h + o) / 2.0,
            );
        }
    }

    /// Tlačidlá s polohou (body) a textom podľa rozloženia; text v jazyku `j`.
    fn polohy_tlacidiel(
        &self,
        k: &Kreslic,
        j: Jazyk,
        x0: f32,
        x1: f32,
    ) -> Vec<(TlacidloOsd, Obdlznik, Option<String>)> {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let ro = &self.roz;
        let h = ro.tlacidla_h;
        let s_ikony = h * 0.45;
        let g = r(20.0);
        let vlavo = |t: TlacidloOsd| {
            matches!(t, TlacidloOsd::Preskocit | TlacidloOsd::PredoslyDiel | TlacidloOsd::DalsiDiel)
        };
        let rozmery: Vec<(TlacidloOsd, f32, Option<String>)> = self
            .tlacidla()
            .into_iter()
            .map(|tl| {
                let kluc = match tl {
                    TlacidloOsd::Preskocit => match self.usek_na_preskocenie().map(|u| &u.druh) {
                        Some(DruhUseku::Zhrnutie) => Some("s3.osd.preskocit_zhrnutie"),
                        _ => Some("s3.osd.preskocit_uvod"),
                    },
                    _ => Self::kluce_textu(tl).first().copied(),
                };
                match kluc.filter(|_| !ro.text_len_vlavo || vlavo(tl)) {
                    Some(kl) => {
                        // H215: počas odpočtu „Ďalší diel o N s“; H451: zvuk s jazykom a druhom hrajúcej stopy
                        let zvuk = (tl == TlacidloOsd::Zvuk && ro.zvuk_s_popisom)
                            .then(|| self.zvuk_vybrany.and_then(|i| self.popis_tlacidla_zvuku(j, i)))
                            .flatten();
                        let p = match self.odpocet_s().filter(|_| tl == TlacidloOsd::DalsiDiel) {
                            Some(n) => texty::text_s(j, "s3.osd.dalsi_diel_o", &[("s", &n.to_string())]),
                            None => zvuk.unwrap_or_else(|| texty::text(j, kl).to_string()),
                        };
                        (tl, r(24.0) + s_ikony + r(12.0) + k.sirka(&p, st.text) + r(28.0), Some(p))
                    }
                    None => (tl, h, None),
                }
            })
            .collect();
        let suma =
            |f: &dyn Fn(TlacidloOsd) -> bool| rozmery.iter().filter(|r| f(r.0)).map(|r| r.1 + g).sum::<f32>();
        let stred =
            suma(&|t| matches!(t, TlacidloOsd::Spat10 | TlacidloOsd::PrehratPauza | TlacidloOsd::Dopredu10))
                - g;
        let vpravo = suma(&|t| matches!(t, TlacidloOsd::Zvuk | TlacidloOsd::Titulky | TlacidloOsd::Kapitoly));
        let vlavo_w = if ro.dva_rady { 0.0 } else { suma(&vlavo) };
        // ľavá skupina od ľavého okraja (pri dvoch radoch v hornom), prehrávanie v strede, zvuk a titulky vpravo;
        // stred sa posunie, keby sa prekrýval so skupinami po stranách
        let mut xs = ((W - stred) / 2.0).max(x0 + vlavo_w).min(x1 - vpravo - stred);
        let mut xl = x0;
        let mut xr = x1 - vpravo + g;
        rozmery
            .into_iter()
            .map(|(tl, w, popis)| {
                let pole = if vlavo(tl) {
                    &mut xl
                } else if matches!(tl, TlacidloOsd::Zvuk | TlacidloOsd::Titulky | TlacidloOsd::Kapitoly) {
                    &mut xr
                } else {
                    &mut xs
                };
                let x = *pole;
                *pole += w + g;
                let y = if self.rad(tl) == 0 { ro.rad_a_y } else { ro.tlacidla_y };
                (tl, Obdlznik::novy(x, y, w, h), popis)
            })
            .collect()
    }

    /// **H194:** rozlíšenie videa malým písmom naľavo od tlačidiel prehrávania (O 10 s späť, Prehrať/Pozastaviť,
    /// O 10 s dopredu) v ich rade, zvisle v strede tlačidla: (x, účarie, text). `None` = rozmer neznámy alebo by
    /// zasiahlo do ľavej skupiny (Preskočiť, Ďalší diel) či za okraj panelu.
    fn poloha_rozlisenia(
        &self,
        k: &Kreslic,
        polohy: &[(TlacidloOsd, Obdlznik, Option<String>)],
        x0: f32,
    ) -> Option<(f32, f32, String)> {
        let st = &self.stupnica;
        let text = self.obraz.clone()?;
        let prvy = polohy.iter().find(|(tl, _, _)| *tl == TlacidloOsd::Spat10)?.1;
        let medzera = st.rozmer(20.0);
        let vlavo = polohy
            .iter()
            .filter(|(tl, o, _)| {
                matches!(tl, TlacidloOsd::Preskocit | TlacidloOsd::PredoslyDiel | TlacidloOsd::DalsiDiel)
                    && (o.y - prvy.y).abs() < 0.5
            })
            .map(|(_, o, _)| o.x + o.w)
            .fold(x0, f32::max);
        let x = prvy.x - medzera - k.sirka(&text, st.popis);
        let hranica = if vlavo > x0 { vlavo + medzera } else { x0 };
        (x >= hranica).then(|| (x, zakladna_v_strede(prvy.y, prvy.h, st.popis), text))
    }

    fn kresli_tlacidla(&self, k: &mut Kreslic, v: &Vzhlad, x0: f32, x1: f32) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let h = self.roz.tlacidla_h;
        let s_ikony = h * 0.45;
        let polohy = self.polohy_tlacidiel(k, j, x0, x1);
        if let Some((x, z, text)) = self.poloha_rozlisenia(k, &polohy, x0) {
            k.text(&text, x, z, st.popis, t.text_druhy);
        }
        for (tl, o, popis) in polohy {
            let (x, y, w) = (o.x, o.y, o.w);
            let zamerane = self.zona == ZonaOsd::Tlacidla && self.tlacidlo == tl;
            let fill = if zamerane { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha_vyssia };
            k.obdlznik(x, y, w, h, h / 2.0, fill);
            let ikona = match tl {
                TlacidloOsd::Preskocit | TlacidloOsd::DalsiDiel => Ikona::Dalsia,
                TlacidloOsd::PredoslyDiel => Ikona::Predosla,
                TlacidloOsd::Spat10 => Ikona::Spat10,
                TlacidloOsd::Dopredu10 => Ikona::Dopredu10,
                TlacidloOsd::PrehratPauza if self.pauza => Ikona::Prehrat,
                TlacidloOsd::PrehratPauza => Ikona::Pauza,
                TlacidloOsd::Zvuk => Ikona::ZvukovaStopa,
                TlacidloOsd::Titulky => Ikona::Titulky,
                TlacidloOsd::Kapitoly => Ikona::Zoznam,
            };
            match popis {
                Some(p) => {
                    k.ikona(ikona, x + r(24.0), y + (h - s_ikony) / 2.0, s_ikony, t.text);
                    k.text(
                        &p,
                        x + r(24.0) + s_ikony + r(12.0),
                        zakladna_v_strede(y, h, st.text),
                        st.text,
                        t.text,
                    );
                }
                None => k.ikona(ikona, x + (w - s_ikony) / 2.0, y + (h - s_ikony) / 2.0, s_ikony, t.text),
            }
            if zamerane {
                prvky_tv::zameranie(k, t, x, y, w, h, h / 2.0);
            }
        }
    }

    /// Zoznam zvukových stôp alebo titulkov – panel vpravo cez celú výšku bezpečnej plochy (dolný panel je
    /// medzitým skrytý, film vľavo ostáva vidieť).
    fn kresli_zoznam(&self, k: &mut Kreslic, v: &Vzhlad) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let polozky: Vec<String> = match self.zona {
            ZonaOsd::Zvuk => (0..self.zvuk.len()).map(|i| self.text_zvuku(j, i)).collect(),
            ZonaOsd::Kapitoly => (0..self.kapitoly.len()).map(|i| self.text_kapitoly(j, i)).collect(),
            _ => (0..=self.titulky.len()).map(|i| self.text_titulkov(j, i)).collect(),
        };
        let vybrany = match self.zona {
            ZonaOsd::Zvuk => self.zvuk_vybrany,
            ZonaOsd::Kapitoly => self.aktualna_kapitola(),
            _ => Some(self.titulky_vybrane),
        };
        // H87: rozloženie riadkov spoločné s oblasťami prekreslenia (pohyb v zozname)
        let RiadkyZoznamu { o, p, zn, hore, vyska_riadku, od, pocet } = self.riadky_zoznamu();
        let (x, y, w, h) = (o.x, o.y, o.w, o.h);
        k.obdlznik_a(x, y, w, h, R_VELKE, t.okolie, krytie_panelu(t));
        let nadpis = texty::text(
            j,
            match self.zona {
                ZonaOsd::Zvuk => "s3.osd.zvuk",
                ZonaOsd::Kapitoly => "s3.osd.kapitoly",
                _ => "s3.osd.titulky",
            },
        );
        k.text(&skrat(k, nadpis, w - 2.0 * p, st.nadpis), x + p, zn, st.nadpis, t.text);
        for (i, text) in polozky.iter().enumerate().skip(od).take(pocet) {
            let ry = hore + (i - od) as f32 * vyska_riadku;
            let rh = vyska_riadku - r(8.0);
            // H194: druh zvuku („AAC 2.0“) malým písmom za menom stopy – meno sa skráti skôr ako on
            let druh = (self.zona == ZonaOsd::Zvuk).then(|| self.druh_zvuku(i)).flatten();
            let riadok = (x + p / 2.0, ry, w - p, rh);
            self.kresli_riadok(k, v, riadok, text, druh, vybrany == Some(i), self.riadok == i);
        }
    }
}

/// Body ARGB roviny nad videom s predvynásobenou priehľadnosťou (predvolené miešanie rovín DRM) z toho, čo
/// nakreslí `kresli` (titulky, OSD …): priehľadnosť sa zistí z dvoch kreslení – nad čiernym a nad bielym podkladom –
/// takže sedí aj pre vyhladené hrany písma, polopriehľadné panely a prechody clony.
pub fn argb_roviny(mierka: f32, kresli: impl Fn(&mut Kreslic)) -> Vec<u32> {
    let mut cierne = Kreslic::novy(W, H, mierka, 0x000000);
    kresli(&mut cierne);
    let mut biele = Kreslic::novy(W, H, mierka, 0xFFFFFF);
    kresli(&mut biele);
    cierne.p.body.iter().zip(&biele.p.body).map(|(&c, &b)| bod_argb(c, b)).collect()
}

/// Bod ARGB s predvynásobenou priehľadnosťou z bodu nakresleného nad čiernym (`c`) a nad bielym (`b`) podkladom.
#[inline]
fn bod_argb(c: u32, b: u32) -> u32 {
    // nad bielou je bod svetlejší o (1 − α)·255 v každej zložke
    let d = |s: u32| ((b >> s) & 0xFF) as i32 - ((c >> s) & 0xFF) as i32;
    let rozdiel = d(0).max(d(8)).max(d(16));
    let a = (255 - rozdiel.clamp(0, 255)) as u32;
    a << 24 | (c & 0x00FF_FFFF)
}

/// H84: rovina ARGB nad videom (OSD, titulky) s trvalou pamäťou – prekreslí len zmenený výrez.
///
/// To isté ako [`argb_roviny`] (bod po bode rovnaké – skúšky `h84_*`), ale bez novej pamäte pri každom kreslení:
/// dva kresliče (nad čiernym a nad bielym podkladom) aj bajty pre rovinu ostávajú a s nimi aj pamäť znakov písma.
/// Kreslí sa len výrez ([`Kreslic::nastav_orez`]): výrez sa vráti na podklad a kreslenie mení len body v ňom.
/// Pozadie, ktoré sa nemení (clona a panel OSD), sa nakreslí raz a potom sa len kopíruje
/// ([`RovinaArgb::prekresli_s_pozadim`]). Pamäť: 3 × šírka × výška × 4 B (24 MB pri 1080p) a pozadie (pri OSD
/// ~8 MB) – drží ju hostiteľ, kým je film otvorený.
pub struct RovinaArgb {
    cierne: Kreslic,
    biele: Kreslic,
    /// body ARGB celej roviny ako bajty v poradí pamäte (little-endian `u32`) – rovno pre rovinu DRM (ARGB8888)
    bajty: Vec<u8>,
    /// odložené pozadie ([`RovinaArgb::prekresli_s_pozadim`])
    pozadie: Option<Pozadie>,
}

/// H84: pozadie pre [`RovinaArgb::prekresli_s_pozadim`] – oblasť v bodoch (zároveň kľúč) a jeho kreslenie.
pub type PozadieRoviny<'a> = (Obdlznik, &'a dyn Fn(&mut Kreslic));

/// H84: odložené pozadie roviny – oblasť (v bodoch, zároveň kľúč), jej výrez (x0, y0, x1, y1 v obrazových bodoch)
/// a body pozadia nakresleného nad čiernym a nad bielym podkladom.
struct Pozadie {
    oblast: Obdlznik,
    vyrez: (usize, usize, usize, usize),
    cierne: Vec<u32>,
    biele: Vec<u32>,
    /// H87: ktoré riadky výrezu sú už nakreslené (pozadie sa kreslí po pásoch, až keď ho pás potrebuje)
    hotove: Vec<bool>,
}

/// H87: výsledok [`RovinaArgb::prekresli_cast`] – nakreslený pás a zvyšok výrezu (x, y, šírka, výška v obrazových
/// bodoch); zvyšok `None` = výrez je celý nakreslený.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CastRoviny {
    pub nakreslene: Option<(usize, usize, usize, usize)>,
    pub zvysok: Option<(usize, usize, usize, usize)>,
}

impl std::fmt::Debug for RovinaArgb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RovinaArgb").field("rozmer", &self.rozmer()).finish_non_exhaustive()
    }
}

impl RovinaArgb {
    /// Rovina 1920 × 1080 bodov návrhu v mierke `mierka` (1 = 1080p), celá priehľadná.
    pub fn nova(mierka: f32) -> RovinaArgb {
        let cierne = Kreslic::novy(W, H, mierka, 0x000000);
        let biele = Kreslic::novy(W, H, mierka, 0xFFFFFF);
        let bajty = vec![0u8; cierne.p.body.len() * 4];
        RovinaArgb { cierne, biele, bajty, pozadie: None }
    }

    /// Rozmer v obrazových bodoch (šírka, výška).
    pub fn rozmer(&self) -> (usize, usize) {
        (self.cierne.p.sirka, self.cierne.p.vyska)
    }

    /// Výrez v obrazových bodoch (x, y, šírka, výška) pre obdĺžnik v bodoch návrhu (zaokrúhlený navonok, orezaný na
    /// rovinu).
    pub fn vyrez(&self, o: Obdlznik) -> (usize, usize, usize, usize) {
        let m = self.cierne.mierka;
        let (w, h) = self.rozmer();
        let x0 = ((o.x * m).floor().max(0.0) as usize).min(w);
        let y0 = ((o.y * m).floor().max(0.0) as usize).min(h);
        let x1 = (((o.x + o.w) * m).ceil().max(0.0) as usize).clamp(x0, w);
        let y1 = (((o.y + o.h) * m).ceil().max(0.0) as usize).clamp(y0, h);
        (x0, y0, x1 - x0, y1 - y0)
    }

    /// Prekreslí výrez `(x, y, šírka, výška)` v obrazových bodoch tým, čo nakreslí `kresli` (to isté, čo by
    /// nakreslilo celú rovinu); body mimo výrezu ostanú. Kreslenie nesmie závisieť od obsahu plátna (orezanie).
    pub fn prekresli(&mut self, vyrez: (usize, usize, usize, usize), kresli: impl Fn(&mut Kreslic)) {
        self.prekresli_s_pozadim(vyrez, None, kresli);
    }

    /// Ako [`RovinaArgb::prekresli`], ale s pozadím, ktoré sa nemení (clona a panel OSD): `pozadie` = (jeho oblasť
    /// v bodoch, kreslenie pozadia), `popredie` = kreslenie všetkého nad ním. Pozadie sa nakreslí raz a odloží
    /// (kľúčom je oblasť – pri inej sa nakreslí znova a prekreslí sa aj celá oblasť); vo výreze sa potom len
    /// skopíruje a kreslí sa len popredie. Bod po bode rovnaké ako `prekresli` s kreslením pozadia a potom popredia,
    /// ak pozadie mimo svojej oblasti nič nemení. Pri inom vzhľade treba pozadie zabudnúť
    /// ([`RovinaArgb::zabudni_pozadie`]).
    pub fn prekresli_s_pozadim(
        &mut self,
        vyrez: (usize, usize, usize, usize),
        pozadie: Option<PozadieRoviny<'_>>,
        popredie: impl Fn(&mut Kreslic),
    ) {
        let _ = self.prekresli_cast(vyrez, usize::MAX, pozadie, popredie);
    }

    /// H87: ako [`RovinaArgb::prekresli_s_pozadim`], ale nakreslí len horný pás výrezu – najviac `riadkov`
    /// obrazových riadkov – a vráti zvyšok na ďalšie kolo slučky. Hostiteľ tak veľkú zmenu (otvorenie zoznamu stôp,
    /// prvé zobrazenie OSD) rozloží do viacerých kôl a jedno kolo neprekročí čas obnovenia displeja. Pozadie sa
    /// kreslí tiež po pásoch – len riadky, ktoré pás potrebuje a ešte nie sú odložené; pri novom pozadí sa zvyšok
    /// rozšíri o celú jeho oblasť (ako pri `prekresli_s_pozadim`). Výsledok po všetkých pásoch je bod po bode rovnaký
    /// ako jedno prekreslenie celého výrezu, ak sa medzitým zmenené oblasti pridajú k zvyšku.
    pub fn prekresli_cast(
        &mut self,
        (x, y, w, h): (usize, usize, usize, usize),
        riadkov: usize,
        pozadie: Option<PozadieRoviny<'_>>,
        popredie: impl Fn(&mut Kreslic),
    ) -> CastRoviny {
        let (sw, sv) = self.rozmer();
        let (mut x0, mut y0) = (x.min(sw), y.min(sv));
        let (mut x1, mut y1) = (x.saturating_add(w).min(sw), y.saturating_add(h).min(sv));
        if x0 >= x1 || y0 >= y1 {
            return CastRoviny::default();
        }
        if let Some((oblast, _)) = pozadie
            && self.pozadie.as_ref().is_none_or(|p| p.oblast != oblast)
        {
            // nové pozadie: zatiaľ nič nie je nakreslené (riadky sa nakreslia, keď ich pás potrebuje) a prekreslí
            // sa celá jeho oblasť
            let (px, py, pw, ph) = self.vyrez(oblast);
            let v = (px, py, px + pw, py + ph);
            let mut p = self.pozadie.take().unwrap_or(Pozadie {
                oblast,
                vyrez: v,
                cierne: Vec::new(),
                biele: Vec::new(),
                hotove: Vec::new(),
            });
            (p.oblast, p.vyrez) = (oblast, v);
            for odlozene in [&mut p.cierne, &mut p.biele] {
                odlozene.clear();
                odlozene.resize(pw * ph, 0);
            }
            p.hotove.clear();
            p.hotove.resize(ph, false);
            self.pozadie = Some(p);
            if pw > 0 && ph > 0 {
                (x0, y0, x1, y1) = (x0.min(v.0), y0.min(v.1), x1.max(v.2), y1.max(v.3));
            }
        }
        let y1p = y1.min(y0.saturating_add(riadkov.max(1)));
        let RovinaArgb { cierne, biele, bajty, pozadie: odlozene_pozadie } = self;
        let odlozene = odlozene_pozadie.as_mut().filter(|_| pozadie.is_some());
        if let (Some(p), Some((_, kresli_pozadie))) = (odlozene, pozadie) {
            // riadky pozadia v páse, ktoré ešte nie sú odložené – po súvislých úsekoch, celá šírka oblasti
            let (vx0, vy0, vx1, vy1) = p.vyrez;
            let pw = vx1 - vx0;
            let (a, b) = (y0.max(vy0), y1p.min(vy1));
            let mut r = a;
            while r < b {
                if p.hotove[r - vy0] {
                    r += 1;
                    continue;
                }
                let zac = r;
                while r < b && !p.hotove[r - vy0] {
                    r += 1;
                }
                for (k, pod, odl) in
                    [(&mut *cierne, 0x000000, &mut p.cierne), (&mut *biele, 0xFFFFFF, &mut p.biele)]
                {
                    k.p.vypln(vx0 as i32, zac as i32, pw as i32, (r - zac) as i32, pod);
                    k.nastav_orez(Some((vx0, zac, vx1, r)));
                    kresli_pozadie(k);
                    k.nastav_orez(None);
                    for rr in zac..r {
                        let z = (rr - vy0) * pw;
                        odl[z..z + pw].copy_from_slice(&k.p.body[rr * sw + vx0..rr * sw + vx1]);
                    }
                }
                p.hotove[zac - vy0..r - vy0].fill(true);
            }
        }
        let odlozene = odlozene_pozadie.as_ref().filter(|_| pozadie.is_some());
        for (k, pod, je_cierne) in [(&mut *cierne, 0x000000, true), (&mut *biele, 0xFFFFFF, false)] {
            for r in y0..y1p {
                let riadok = &mut k.p.body[r * sw..(r + 1) * sw];
                riadok[x0..x1].fill(pod);
                // výrez × oblasť pozadia: odložené pozadie
                if let Some(p) = odlozene.filter(|p| r >= p.vyrez.1 && r < p.vyrez.3) {
                    let (a, b) = (x0.max(p.vyrez.0), x1.min(p.vyrez.2));
                    if a < b {
                        let z = (r - p.vyrez.1) * (p.vyrez.2 - p.vyrez.0) - p.vyrez.0;
                        let zdroj = if je_cierne { &p.cierne } else { &p.biele };
                        riadok[a..b].copy_from_slice(&zdroj[z + a..z + b]);
                    }
                }
            }
            k.nastav_orez(Some((x0, y0, x1, y1p)));
            popredie(k);
            k.nastav_orez(None);
        }
        for r in y0..y1p {
            let (c, b) = (&cierne.p.body[r * sw..], &biele.p.body[r * sw..]);
            let ciel = &mut bajty[(r * sw + x0) * 4..(r * sw + x1) * 4];
            for ((d, &c), &b) in ciel.chunks_exact_mut(4).zip(&c[x0..x1]).zip(&b[x0..x1]) {
                d.copy_from_slice(&bod_argb(c, b).to_le_bytes());
            }
        }
        CastRoviny {
            nakreslene: Some((x0, y0, x1 - x0, y1p - y0)),
            zvysok: (y1p < y1).then(|| (x0, y1p, x1 - x0, y1 - y1p)),
        }
    }

    /// Zabudne odložené pozadie (iný vzhľad – téma, veľkosť písma).
    pub fn zabudni_pozadie(&mut self) {
        self.pozadie = None;
    }

    /// Body ARGB celej roviny ako bajty (riadok šírka × 4 B) – pre `Kms::zobraz_osd`.
    pub fn bajty(&self) -> &[u8] {
        &self.bajty
    }

    /// Bod ARGB (x, y) – skúšky.
    pub fn bod(&self, x: usize, y: usize) -> u32 {
        let i = (y * self.rozmer().0 + x) * 4;
        u32::from_le_bytes([self.bajty[i], self.bajty[i + 1], self.bajty[i + 2], self.bajty[i + 3]])
    }
}

/// Spojí odozvu OSD s akciou obrazoviek S3 (pre hostiteľa, ktorý ich spracúva spolu).
impl From<OdozvaOsd> for AkciaS3 {
    fn from(o: OdozvaOsd) -> AkciaS3 {
        o.prekresli.map_or(AkciaS3::Nic, AkciaS3::Prekresli)
    }
}
