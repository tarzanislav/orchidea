//! Detail položky servera S3 (`GET /items/{id}`) – návrh podľa vlastníka (6. 12., A 7456082025).
//!
//! **Hlavná časť (hero):** pozadie (`backdrop`) cez celú obrazovku, stmavené (pod textom slabšie, vpravo
//! výraznejšie, nadol zaniká), **vľavo plagát** s tieňom a lemom svetla (hĺbka ako Domov). Vpravo od plagátu štítok
//! druhu (**FILM** / **SERIÁL** / **DIEL**), veľký názov, riadok údajov (★ hodnotenie · rok · dĺžka · veková
//! hranica), žánre a pôvodný názov, **štítky kvality** (rozlíšenie, HDR, zvuk ako „DD+ 5.1“, jazyky zvuku
//! a titulkov, odznaky servera), opis deja a **tlačidlá**: Prehrať (akcentové), Od začiatku, výber verzie
//! („Automaticky“) a okrúhle Pozreté · Obľúbené · Chcem vidieť · Do zoznamu (meno zameraného pod radom).
//!
//! **Pod ním:** sezóny a diely (seriál), **tvorcovia** (réžia, scenár, hudba, kamera – stĺpce), **herci** (rad
//! fotiek 2 : 3 s menom a postavou) a **verzie** (panely s rozlíšením, dĺžkou, veľkosťou, kontajnerom, zvukom
//! a titulkami, vpravo Prehrať a Stopy). Okno **Stopy** vyberie zvukovú stopu a titulky pred prehraním.
//!
//! **H238 (vlastník 11. 12.):** detail na **jednu obrazovku** – písmo a rozmery stránky polovičné
//! ([`stupnica_detailu`]), hlavný plagát vľavo veľký, **tvorcovia v stĺpci pod tlačidlami** (vedľa plagátu), fotky
//! hercov vo veľkosti plagátov Domova S3, karty dielov ako diely na Domove S3. Keď sa stránka nezmestí, skráti sa opis
//! (najmenej dôležitý); až keď nestačí ani to (najväčšie písmo), stránka sa posúva. Okná (Verzia, Stopy, Pridať do
//! zoznamu) ostávajú v plnej stupnici.
//!
//! Rozloženie nezávisí od jazyka (šírka tlačidla = najširší text zo všetkých jazykov), takže prepnutie jazyka
//! nič neposunie. Pozadie s obrázkom sa skladá raz a pamätá (chladný systém).
//!
//! Údaje si obrazovka pýta: [`DetailS3::potrebne_deti`] (sezóny seriálu, diely vybranej sezóny) a
//! [`DetailS3::potrebne_obrazky`] (pozadie, plagát `id#plagat`, zábery dielov, fotky hercov `id#herec#i`);
//! hostiteľ ich pošle späť ([`UdalostDetailuS3::Deti`], [`UdalostDetailuS3::Obrazok`]).

use super::plagat::{Plagat, rozmaz};
use super::{AkciaS3, Oznacenie, StopaTitulkov, ZiadostObrazka, meno_stopy};
use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::texty::{self, Jazyk};
use crate::udalosti::{Kluc, Mys};
use lyra_s3::typy::{DetailPolozky, DruhPolozky, DruhPrudu, Osoba, StavVerzie, SuhrnPolozky, Verzia};
use orchidea_pismo::zmiesaj;
use orchidea_vzhlad::ikony::Ikona;
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{R_VELKE, Rez, StupnicaTv};
use orchidea_vzhlad::prvky_tv::{self, KartaPlagatu, Obrazok, PozadieDomova, rozstup_riadkov};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

const W: f32 = 1920.0;
const H: f32 = 1080.0;
/// Najviac riadkov opisu deja (seriál má pod tlačidlami ešte sezóny a diely).
const RIADKOV_POPISU: usize = 4;
const RIADKOV_POPISU_SERIALU: usize = 3;
/// Najviac stĺpcov tvorcov.
const STLPCOV_TVORCOV: usize = 4;
/// Viditeľnosť pozadia pod textom a vpravo (zvyšok je téma – kontrast textu nezávisí od obrázka).
const POZADIE_VLAVO: f32 = 0.15;
const POZADIE_VPRAVO: f32 = 0.45;
/// **H238** (vlastník 11. 12.: „keď vojdem do filmu, je tam obrovský text – text zmenši minimálne o polovicu …
/// vo vnútri filmu musí byť vidieť na jednej obrazovke všetko, aby som nemusel rolovať dole“): písmo a rozmery
/// rozloženia detailu sú polovičné oproti stupnici ostatných obrazoviek ([`stupnica_detailu`]). Hlavný plagát
/// vľavo ostáva veľký, karty hercov majú veľkosť plagátov Domova S3 (knižnica Filmy, Seriály) a karty dielov veľkosť
/// dielov na Domove S3 – podľa plnej stupnice.
pub const PISMO_DETAILU: f32 = 0.5;
/// **H238:** najmenšia výška tlačidla detailu (body 1080p) – pri menšom písme aj s polovičnou stupnicou tlačidlo
/// s rámikom zamerania ostane zreteľné (aj pri 720p).
pub const NAJMENSIE_TLACIDLO: f32 = 36.0;

/// **H238:** stupnica detailu – rezy (popis, text, nadpis, titul) a mierka rozloženia × [`PISMO_DETAILU`] (veľkosť
/// na celé 2 body); šírka plochy a okraje televízora (H208) ostávajú.
pub fn stupnica_detailu(st: &StupnicaTv) -> StupnicaTv {
    let pol = |r: Rez| Rez {
        meno: r.meno,
        velkost: (r.velkost * PISMO_DETAILU / 2.0).round() * 2.0,
        hrubka: r.hrubka * PISMO_DETAILU,
    };
    StupnicaTv {
        mierka: st.mierka * PISMO_DETAILU,
        popis: pol(st.popis),
        text: pol(st.text),
        nadpis: pol(st.nadpis),
        titul: pol(st.titul),
        ..*st
    }
}

/// **H253 (vlastník 12. 12. skúška 16:22–17:40):** rez `r` zväčšený `f`-krát (veľkosť na celé body, hrúbka ťahu
/// s druhou odmocninou – písmo nie je tučnejšie, len väčšie).
fn zvacseny(r: Rez, f: f32) -> Rez {
    Rez { meno: r.meno, velkost: (r.velkost * f).round(), hrubka: r.hrubka * f.sqrt() }
}

/// **H253:** tučný rez (žánre a pôvodný názov v riadku údajov) – tá istá veľkosť, hrúbka ťahu × 1,45.
fn tucny(r: Rez) -> Rez {
    Rez { meno: r.meno, velkost: r.velkost, hrubka: r.hrubka * 1.45 }
}

/// **H253:** zväčšenie riadku štítkov (rozlíšenie, zvuk s jazykom, titulky) – „jemne“; **13. 12.** (vlastník po
/// skúške 11:46: „názov, riadok s hodnotením, rozlíšením, jazykmi aj titulkami, text o filme, Prehrať a ikonky vedľa
/// zväčšiť trochu – Filmy aj Seriály“) ešte × 1,15.
const ZVACSENIE_STITKOV: f32 = 1.35;
/// **H253:** zväčšenie opisu filmu – „trochu“; 13. 12. ešte × 1,15.
const ZVACSENIE_OPISU: f32 = 1.32;
/// **H253:** zväčšenie riadku tlačidiel (Pokračovať · Od začiatku · Verzia · okrúhle ikony); 13. 12. ešte × 1,15.
const ZVACSENIE_TLACIDIEL: f32 = 1.38;
/// **H253:** zväčšenie textov verzií (jazyky zvuku a titulky ostávajú všetky) – „jemne“; 13. 12. (vlastník: „texty
/// vo verziách zväčši“) ešte × 1,15.
const ZVACSENIE_VERZII: f32 = 1.32;
/// **13. 12.:** zväčšenie názvu (aj v dvoch riadkoch) a riadku údajov (hodnotenie · trvanie · vek · žánre).
const ZVACSENIE_TITULU: f32 = 1.15;
const ZVACSENIE_UDAJOV: f32 = 1.15;
/// **H253:** fotky hercov o tretinu menšie (2/3 plagátu Domova S3).
const ZMENSENIE_HERCOV: f32 = 2.0 / 3.0;

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub enum UdalostDetailuS3 {
    /// detail položky (aj obnovený po prehrávaní alebo po označení – zameranie ostane)
    Udaje(Box<DetailPolozky>),
    /// deti položky `rodič` (`GET /items/{id}/children`): sezóny seriálu alebo diely sezóny
    Deti(String, Vec<SuhrnPolozky>),
    /// stiahnutý a dekódovaný obrázok podľa [`ZiadostObrazka::id`]
    Obrazok(String, Plagat),
    Kluc(Kluc),
    /// myš (H39): pohyb zameria prvok pod kurzorom, stlačenie = OK, koliesko = iná časť stránky
    Mys(Mys),
    /// **H207:** zoznamy pre okno **Pridať do zoznamu** titulu `titul` (odpoveď na [`AkciaS3::DoZoznamu`]);
    /// `None` = server neodpovedal (v okne hlásenie a Skúsiť znova)
    Zoznamy {
        titul: String,
        zoznamy: Option<Vec<ZoznamOkna>>,
    },
    /// **H309 (vlastník 17. 12.: „tlačidlo pri 4K nerobí nič“):** Prehrať verzie titulu `titul` nešlo – okno
    /// s dôvodom (`dovod` = kľúč textu `s3.nehratelne.*`) a ponukou verzie `nahrada` (id verzie, napr. FHD), ak je.
    Nehratelne {
        titul: String,
        dovod: &'static str,
        nahrada: Option<String>,
    },
    /// **H325 (vlastník 17. 12.: „TV nič neukázala“):** Prehrať titulu `titul` čaká na server (`ano`) – okno
    /// „Pripravujem film…“, kým nepríde film alebo [`UdalostDetailuS3::Nehratelne`]; `ano = false` okno zavrie.
    Pripravuje {
        titul: String,
        ano: bool,
    },
    /// **H207:** výsledok pridania (`pridane`) či odobratia titulu `titul` v zozname `zoznam` – `ok = false` =
    /// server odmietol: ✓ späť a hlásenie v okne; `ok = true` aj pre titul pridaný do práve vytvoreného zoznamu
    VZozname {
        titul: String,
        zoznam: String,
        pridane: bool,
        ok: bool,
    },
}

/// **H207 (vlastník 10. 12. 18:27):** zoznam v okne **Pridať do zoznamu** – Obľúbené, Chcem vidieť a vlastné
/// zoznamy používateľa, ktoré smie meniť (od hostiteľa). Zdieľané od iných a prevzaté zo služby sledovania sú len na
/// čítanie – v okne nie sú. **Súkromie:** `Debug` bez mena (mená zoznamov nikdy do denníka).
#[derive(Clone, PartialEq, Eq)]
pub struct ZoznamOkna {
    /// id zoznamu na serveri (ako v `user_data.lists` titulu)
    pub id: String,
    /// meno na obrazovke (Obľúbené a Chcem vidieť v jazyku rozhrania – dá hostiteľ)
    pub meno: String,
    pub druh: super::zoznamy::DruhZoznamu,
}

impl std::fmt::Debug for ZoznamOkna {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ZoznamOkna({}, {:?}, meno {} znakov)", self.id, self.druh, self.meno.chars().count())
    }
}

/// **H207:** riadok okna Pridať do zoznamu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RiadokOkna {
    /// zoznam (index v zoznamoch okna)
    Zoznam(usize),
    /// „+ Nový zoznam“ (na konci)
    Novy,
    /// server neodpovedal – „Skúsiť znova“
    Znova,
}

/// Časť obrazovky so zameraním.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zona {
    Tlacidla,
    Sezony,
    Diely,
    Tvorcovia,
    Herci,
    /// poradie = 2 × panel + tlačidlo (0 = Prehrať, 1 = Stopy)
    Verzie,
}

/// H238: tvorcovia sú v stĺpci pod tlačidlami – hneď za nimi.
const PORADIE_ZON: [Zona; 6] =
    [Zona::Tlacidla, Zona::Tvorcovia, Zona::Sezony, Zona::Diely, Zona::Herci, Zona::Verzie];
/// **13. 12.** (vlastník: „pri filmoch presunúť fotografie hercov pod verzie“): s verziami sú herci až pod nimi.
const PORADIE_ZON_VERZIE_HORE: [Zona; 6] =
    [Zona::Tlacidla, Zona::Tvorcovia, Zona::Sezony, Zona::Diely, Zona::Verzie, Zona::Herci];

/// Druh tlačidla hlavnej časti.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DruhTlacidla {
    Prehrat,
    OdZaciatku,
    Verzia,
    Pozrete,
    Oblubene,
    ChcemVidiet,
    DoZoznamu,
    /// **Kinovňa – epizódy (vlastník 25. 12. 23:46–23:49, C):** v náhľade dielu „Prejsť na seriál“ – detail seriálu
    /// so sériami a dielmi (o úroveň vyššie)
    Serial,
    /// **Kinovňa – epizódy (C):** v náhľade dielu „Predchádzajúca epizóda“ – náhľad predošlého dielu (aj z
    /// predošlej série); detail si ho nájde v deťoch seriálu ([`DetailS3::potrebne_deti`])
    Predosly,
}

/// **Kinovňa – „Predchádzajúca epizóda“ (C):** deti seriálu, ktoré náhľad dielu načítal na hľadanie predošlého dielu
/// (sezóny, potom diely aktuálnej a prípadne predošlej sezóny) – len po stlačení tlačidla (minimum požiadaviek na
/// server), každé raz.
#[derive(Debug, Clone, Default)]
struct HladaniePredosleho {
    /// tlačidlo stlačené, predošlý diel sa ešte neotvoril
    hladam: bool,
    sezony: Option<Vec<SuhrnPolozky>>,
    diely: BTreeMap<String, Vec<SuhrnPolozky>>,
}

/// Výsledok hľadania predošlého dielu.
#[derive(Debug, PartialEq, Eq)]
enum Predosly {
    /// predošlý diel (identifikátor)
    Diel(String),
    /// predošlý diel nie je (prvý diel prvej série, špeciály …)
    Ziadny,
    /// treba deti tejto položky (seriál alebo sezóna)
    Treba(String),
}

/// **Kinovňa – Predchádzajúca epizóda (C):** z dielov pred aktuálnym (zoradených) najbližší dostupný, inak
/// najbližší (diel bez súboru sa dá aspoň pozrieť v náhľade).
fn najblizsi(pred: &[&SuhrnPolozky]) -> Option<String> {
    pred.iter().rev().find(|d| d.dostupne).or(pred.last()).map(|d| d.id.clone())
}

impl DruhTlacidla {
    fn okruhle(self) -> bool {
        matches!(
            self,
            DruhTlacidla::Pozrete
                | DruhTlacidla::Oblubene
                | DruhTlacidla::ChcemVidiet
                | DruhTlacidla::DoZoznamu
        )
    }
}

/// Otvorené okno nad detailom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OknoDetailu {
    Ziadne,
    /// výber verzie: kurzor (0 = Automaticky, i + 1 = verzia i)
    Verzia(usize),
    /// stopy verzie `verzia`: stĺpec (0 = zvuk, 1 = titulky) a kurzor v ňom
    Stopy {
        verzia: usize,
        stlpec: usize,
        kurzor: usize,
    },
    /// **H207:** Pridať do zoznamu – kurzor (riadok)
    Zoznamy(usize),
    /// **H309:** verzia sa nedá prehrať – kurzor na voľbe (Pustiť verziu FHD, Zavrieť)
    Nehratelne(usize),
    /// **H325:** Prehrať čaká na server – okno „Pripravujem film…“ bez volieb (Späť ho skryje)
    Pripravuje,
}

/// Stĺpec tvorcov: meno úlohy (kľúč textu alebo text zo servera) a mená.
#[derive(Debug, Clone, PartialEq)]
struct Tvorca {
    kluc: Option<&'static str>,
    uloha: String,
    mena: Vec<String>,
}

/// Rozloženie na stránke (body, pred posunom nadol).
#[derive(Debug, Clone, Default, PartialEq)]
struct Rozlozenie {
    plagat: Obdlznik,
    stlpec_x: f32,
    stlpec_w: f32,
    /// štítok druhu: horný okraj a výška
    druh_y: f32,
    druh_h: f32,
    /// riadok nad názvom (diel: seriál · S2 · D3) – účarie
    nadtitul: Option<f32>,
    titul: Vec<(String, f32, Rez)>,
    udaje: f32,
    /// žánre · pôvodný názov – účarie
    zanre: Option<f32>,
    /// horný okraj riadku štítkov kvality
    stitky: Option<f32>,
    popis: Vec<(String, f32)>,
    tlacidla: Vec<Obdlznik>,
    tlacidla_y: f32,
    tlacidla_dole: f32,
    /// účarie mena zameraného okrúhleho tlačidla
    napoveda: Option<f32>,
    hero_dole: f32,
    sezony_y: f32,
    sezony_h: f32,
    karty_y: f32,
    karta_w: f32,
    karta_h: f32,
    diely_dole: f32,
    /// H238: ľavý okraj tvorcov (stĺpec vedľa plagátu)
    tvorcovia_x: f32,
    tvorcovia_nadpis: f32,
    tvorcovia_y: f32,
    tvorcovia_h: f32,
    tvorca_w: f32,
    herci_nadpis: f32,
    herci_y: f32,
    herec_w: f32,
    herec_h: f32,
    herci_dole: f32,
    verzie_nadpis: f32,
    verzie_y: f32,
    verzia_h: f32,
    verzie_dole: f32,
    /// šírky tlačidiel panela verzie (Prehrať, Stopy)
    verzia_tl: [f32; 2],
    dole: f32,
}

/// Od čoho závisí zložené pozadie.
#[derive(Debug, Clone, Copy, PartialEq)]
struct KlucPozadia {
    tema: &'static str,
    pozadie: PozadieDomova,
    mierka: f32,
    verzia: u32,
    yb: f32,
    /// H208: ozdoby rámu pri okraji viditeľného obrazu
    okraje: orchidea_vzhlad::miery::OkrajeTv,
}

/// Detail položky servera S3 – stav a rozloženie.
#[derive(Debug, Clone)]
pub struct DetailS3 {
    /// H62: verzia obrazu – nová pri každej zmene, ktorá môže zmeniť obraz ([`DetailS3::verzia_obrazu`])
    verzia: u64,
    detail: Box<DetailPolozky>,
    /// H238: stupnica detailu ([`stupnica_detailu`] – polovičné písmo a rozmery)
    stupnica: StupnicaTv,
    /// H238: stupnica ostatných obrazoviek – hlavný plagát, karty hercov a dielov
    plna: StupnicaTv,
    roz: Rozlozenie,
    druhy: Vec<DruhTlacidla>,
    tvorcovia: Vec<Tvorca>,
    sezony: Option<Vec<SuhrnPolozky>>,
    diely: BTreeMap<String, Vec<SuhrnPolozky>>,
    zona: Zona,
    tlacidlo: usize,
    sezona: usize,
    diel: usize,
    tvorca: usize,
    herec: usize,
    verzia_kurzor: usize,
    posun_tabov: f32,
    posun_dielov: f32,
    posun_hercov: f32,
    posun_y: f32,
    okno: OknoDetailu,
    /// zvolená verzia (poradie vo `verzie`); `None` = automaticky
    zvolena_verzia: Option<usize>,
    /// zvolené stopy podľa poradia verzie: (zvuk, titulky) – poradie v zozname okna Stopy
    stopy: BTreeMap<usize, (Option<usize>, Option<usize>)>,
    pozadie: Option<Plagat>,
    plagat: Option<Plagat>,
    verzia_pozadia: u32,
    obrazky: BTreeMap<String, Plagat>,
    ziadane: BTreeSet<String>,
    /// **H253:** diely, ktorých vlastný obrázok prišiel prázdny (jednofarebný – [`super::je_prazdny`]) – karta
    /// ukáže spoločný obrázok seriálu ako diel bez obrázka
    prazdne_diely: BTreeSet<String>,
    /// **H253:** prišiel prázdny obrázok dielu – hostiteľ si má vypýtať obrázky znova (záloha seriálu)
    znova_ziadosti: bool,
    ziadane_deti: BTreeSet<String>,
    /// **Kinovňa – Predchádzajúca epizóda (C):** hľadanie predošlého dielu (po prvom stlačení) a či vyšlo naprázdno
    predosly: Option<HladaniePredosleho>,
    bez_predosleho: bool,
    zlozene: RefCell<Option<(KlucPozadia, Vec<u32>)>>,
    /// **H207:** zoznamy okna Pridať do zoznamu (`None` = ešte neprišli) a či server neodpovedal
    zoznamy_okna: Option<Vec<ZoznamOkna>>,
    zoznamy_chyba: bool,
    /// **H207:** prvý riadok okna na obrazovke (dlhý zoznam sa posúva)
    prvy_v_okne: usize,
    /// **H207:** hlásenie v okne do ďalšieho klávesu (kľúč textu – server zmenu odmietol)
    hlasenie_okna: Option<&'static str>,
    /// **H207:** zmeny vlastných zoznamov ukázané hneď, ešte nepotvrdené (id zoznamu, titul v ňom) – nové údaje
    /// detailu zo servera ich neprepíšu
    cakajuce_zoznamy: Vec<(String, bool)>,
    /// **H207 (nález H209 D1):** stav zoznamu potvrdený serverom pred prvou čakajúcou zmenou (id zoznamu, titul
    /// v ňom) – chyba poslednej čakajúcej zmeny vráti tento stav (rýchle OK, OK – ako ★ v H199 D2)
    potvrdene_zoznamy: Vec<(String, bool)>,
    /// **H309:** okno „Túto verziu zatiaľ neprehráme“ – kľúč textu dôvodu a index náhradnej verzie
    nehratelne: Option<(&'static str, Option<usize>)>,
}

fn hladko(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    v * v * (3.0 - 2.0 * v)
}

/// Text skrátený výpustkou, aby sa zmestil do šírky `w`.
pub(crate) fn skrat(k: &Kreslic, t: &str, w: f32, rez: Rez) -> String {
    if k.sirka(t, rez) <= w {
        return t.to_string();
    }
    let mut c: Vec<char> = t.chars().collect();
    while !c.is_empty() {
        c.pop();
        while c.last() == Some(&' ') {
            c.pop();
        }
        let s: String = c.iter().collect::<String>() + "…";
        if k.sirka(&s, rez) <= w {
            return s;
        }
    }
    "…".into()
}

/// Účarie riadku s rezom `rez` pod riadkom s účarím `pred` a rezom `rez_pred`, s medzerou `medzera` medzi
/// dolným ťahom predošlého a diakritikou ďalšieho.
fn pod(pred: f32, rez_pred: Rez, medzera: f32, rez: Rez) -> f32 {
    pred - orchidea_pismo::DOLE * rez_pred.velkost
        + medzera
        + (orchidea_pismo::HORE - 1.0) * rez.velkost
        + rez.velkost
}

/// Dolný okraj riadku (dolný ťah) s účarím `z`.
fn spodok(z: f32, rez: Rez) -> f32 {
    z - orchidea_pismo::DOLE * rez.velkost
}

/// Účarie prvého riadku pod okrajom `y` s medzerou `medzera`.
fn prvy_pod(y: f32, medzera: f32, rez: Rez) -> f32 {
    y + medzera + orchidea_pismo::HORE * rez.velkost
}

/// Výrez obrázka v pomere `w : h` zo stredu (plagát a fotky hercov sú na výšku 2 : 3).
fn vyrez(p: &Plagat, w: f32, h: f32) -> Plagat {
    if p.w == 0 || p.h == 0 {
        return p.clone();
    }
    let ciel = w / h;
    let (mut x0, mut y0, mut vw, mut vh) = (0, 0, p.w, p.h);
    if (p.w as f32 / p.h as f32) > ciel {
        vw = ((p.h as f32 * ciel).round() as usize).clamp(1, p.w);
        x0 = (p.w - vw) / 2;
    } else {
        vh = ((p.w as f32 / ciel).round() as usize).clamp(1, p.h);
        y0 = (p.h - vh) / 2;
    }
    let mut body = Vec::with_capacity(vw * vh);
    for y in y0..y0 + vh {
        body.extend_from_slice(&p.body[y * p.w + x0..y * p.w + x0 + vw]);
    }
    Plagat { body, w: vw, h: vh }
}

/// Krátke meno kodeku zvuku (ako na obaloch): eac3 → DD+, dts → DTS …
fn kodek_zvuku(kodek: Option<&str>, profil: Option<&str>, priestorovy: Option<&str>) -> Option<String> {
    let k = kodek?.to_ascii_lowercase();
    let mut s = match k.as_str() {
        "eac3" | "e-ac-3" => "DD+".to_string(),
        "ac3" | "ac-3" => "DD".to_string(),
        "truehd" | "mlp" => "TrueHD".to_string(),
        "dts" => match profil.map(str::to_ascii_lowercase) {
            Some(p) if p.contains("ma") => "DTS-HD MA".to_string(),
            Some(p) if p.contains("hd") => "DTS-HD".to_string(),
            Some(p) if p.contains("x") => "DTS:X".to_string(),
            _ => "DTS".to_string(),
        },
        "aac" => "AAC".to_string(),
        "flac" => "FLAC".to_string(),
        "opus" => "Opus".to_string(),
        "mp3" => "MP3".to_string(),
        "pcm_s16le" | "pcm_s24le" | "pcm" => "PCM".to_string(),
        iny => iny.to_uppercase(),
    };
    if priestorovy.is_some_and(|p| p.to_ascii_lowercase().contains("atmos")) {
        s.push_str(" Atmos");
    }
    Some(s)
}

/// Kanály ako na obaloch: 6 → 5.1, 8 → 7.1.
fn kanaly(n: u32) -> String {
    match n {
        1 => "1.0".into(),
        2 => "2.0".into(),
        3 => "2.1".into(),
        6 => "5.1".into(),
        7 => "6.1".into(),
        8 => "7.1".into(),
        n => n.to_string(),
    }
}

/// Dvojpísmenový kód jazyka veľkými písmenami (slk → SK).
fn kod_jazyka(kod: &str) -> String {
    let k = kod.to_ascii_lowercase();
    let dvoj = match k.as_str() {
        "slk" | "slo" => "sk",
        "ces" | "cze" => "cs",
        "eng" => "en",
        "deu" | "ger" => "de",
        "pol" => "pl",
        "hun" => "hu",
        "ita" => "it",
        "fra" | "fre" => "fr",
        "spa" => "es",
        "nld" | "dut" => "nl",
        "rus" => "ru",
        "ukr" => "uk",
        "jpn" => "ja",
        iny => iny,
    };
    dvoj.to_uppercase()
}

/// Rozlíšenie verzie: 4K, 1080p, 720p, SD.
fn rozlisenie(v: &Verzia) -> Option<String> {
    if let Some(t) = v.trieda_rozlisenia.as_deref().filter(|t| !t.trim().is_empty()) {
        let t = t.to_ascii_lowercase();
        return Some(match t.as_str() {
            "4k" | "2160p" | "uhd" => "4K".into(),
            "8k" | "4320p" => "8K".into(),
            "sd" | "480p" | "576p" => "SD".into(),
            iny => iny.to_string(),
        });
    }
    let vyska = v.prudy.iter().find(|p| p.druh == DruhPrudu::Video).and_then(|p| p.vyska)?;
    Some(match vyska {
        v if v >= 2000 => "4K".into(),
        v if v >= 1000 => "1080p".into(),
        v if v >= 700 => "720p".into(),
        _ => "SD".into(),
    })
}

/// **H168 (vlastník 9. 12., bod 14):** „Verzia: automaticky“ pri viacerých verziách – **FHD (1080)**, ak nie je,
/// **HD (720)**, potom najbližšia nižšia; 4K (a vyššie) len keď inej niet (zvoliť ju môže vlastník v okne Verzia).
/// Medzi rovnako veľkými: bez HDR pred HDR (tone mapping prehrávač nemá), 8 b pred 10 b, preferovaná servera, poradie.
/// Len verzie v poriadku; jedna verzia (alebo žiadna v poriadku) = `None` (rozhodne server ako doteraz).
/// Trieda: `resolution_class` servera, inak rozmer videa – šírka rozhoduje (1920 × 800 je FHD), inak výška.
/// Bez schopností krabičky (obrazovka detailu) – [`poradie_verzii`] s `None`.
/// **H215:** podľa voľby verzie v Nastaveniach S3 ([`super::volba_verzie`] – Inteligentná, FHD, HD, 4K).
pub fn verzia_automaticky(d: &DetailPolozky) -> Option<usize> {
    if d.verzie.len() < 2 {
        return None;
    }
    poradie_verzii_volby(d, None, &JAZYKY_DABINGU, super::nastavenia::volba_verzie()).first().copied()
}

/// **H215:** rad rozlíšenia verzie: 3 = 4K a vyššie, 2 = FHD, 1 = HD, 0 = nižšie; `None` = nevedno. Trieda
/// servera (`resolution_class`), inak rozmer videa – šírka rozhoduje (1920 × 800 je FHD), inak výška.
fn rad_rozlisenia(v: &Verzia) -> Option<u8> {
    if let Some(t) = v.trieda_rozlisenia.as_deref().map(|t| t.trim().to_ascii_lowercase()) {
        match t.as_str() {
            "4k" | "2160p" | "uhd" | "8k" | "4320p" => return Some(3),
            "1080p" | "1080i" | "fhd" | "fullhd" | "1440p" | "2k" => return Some(2),
            "720p" | "hd" => return Some(1),
            "sd" | "576p" | "576i" | "480p" | "480i" => return Some(0),
            _ => {}
        }
    }
    let video = v.prudy.iter().find(|p| p.druh == DruhPrudu::Video)?;
    Some(match (video.sirka, video.vyska) {
        (Some(w), _) if w >= 3000 => 3,
        (Some(w), _) if w >= 1700 => 2,
        (Some(w), _) if w >= 1200 => 1,
        (Some(_), _) => 0,
        (None, Some(h)) if h >= 2000 => 3,
        (None, Some(h)) if h >= 1000 => 2,
        (None, Some(h)) if h >= 700 => 1,
        (None, Some(_)) => 0,
        (None, None) => return None,
    })
}

/// **H215 (vlastník 10. 12. 18:59 – bod 2 „Verzia filmu“):** poradie verzií podľa voľby. Inteligentná =
/// [`poradie_verzii_jazykov`] (dabing CZ → SK, FHD → HD → nižšia → 4K, hrateľné na krabičke). FHD, HD, 4K = pevná
/// prednosť rozlíšenia: najprv hrateľné, potom najbližšie zvolenému rozlíšeniu (pri rovnakej vzdialenosti pred 4K
/// nižšie – chladná krabička, inak vyššie), medzi rovnakými poradie Inteligentnej (dabing, bez HDR, 8 b …).
pub fn poradie_verzii_volby(
    d: &DetailPolozky,
    s: Option<&lyra_s3::Schopnosti>,
    jazyky: &[&str],
    volba: super::VolbaVerzie,
) -> Vec<usize> {
    use super::VolbaVerzie as V;
    let mut v = poradie_verzii_jazykov(d, s, jazyky);
    let ciel: u8 = match volba {
        V::Inteligentna => return v,
        V::Fhd => 2,
        V::Hd => 1,
        V::Uhd => 3,
    };
    let nehratelna = |i: usize| s.is_some_and(|s| !verzia_hratelna(&d.verzie[i], s));
    // stabilné zoradenie – pri zhode ostáva poradie Inteligentnej
    v.sort_by_key(|&i| {
        let r = rad_rozlisenia(&d.verzie[i]);
        let vzdialenost = r.map_or(9, |r| r.abs_diff(ciel));
        (nehratelna(i), vzdialenost, r == Some(3), std::cmp::Reverse(r))
    });
    v
}

/// **H168 (kontrola H178 D2 – 10-bitový obraz):** verzia sa dá na krabičke prehrať podľa jej schopností (profil
/// S3): kodek videa, ktorý dekóduje, bitová hĺbka a rozmery najviac jej, HDR len keď ho zobrazí. Verzia bez údajov
/// o videu = áno (rozhodne server). Denník 02 9. 12. 21:26: `metóda unsupported, dôvody: bit_depth:10`.
pub fn verzia_hratelna(v: &Verzia, s: &lyra_s3::Schopnosti) -> bool {
    dovod_nehratelnej(v, s).is_none()
}

/// **H309:** prečo sa verzia na krabičke nedá prehrať (kľúč textu `s3.nehratelne.*` pre okno detailu), `None` =
/// dá sa (aj verzia bez údajov o videu – rozhodne server). **Dolby Vision** (`dv_profile`): profil, ktorý krabička
/// hlási natívne, áno; **profil 5** nemá základnú vrstvu (IPTPQc2) – nie; ostatné (7, 8.x) majú základnú vrstvu
/// HDR10 / HLG / SDR – áno, keď krabička hlási HDR (server ju pošle ako HDR10, `dv_bl_compat`). HDR10, HDR10+, HLG
/// – áno, keď krabička hlási HDR.
pub fn dovod_nehratelnej(v: &Verzia, s: &lyra_s3::Schopnosti) -> Option<&'static str> {
    let p = v.prudy.iter().find(|p| p.druh == DruhPrudu::Video)?;
    let kodek = p.kodek.as_deref().map(|k| k.trim().to_ascii_lowercase())?;
    let kodek = match kodek.as_str() {
        "avc" | "avc1" | "h.264" => "h264".to_string(),
        "h265" | "h.265" | "hvc1" | "hev1" => "hevc".to_string(),
        _ => kodek,
    };
    let Some(x) = s.video.iter().find(|x| x.kodek.eq_ignore_ascii_case(&kodek)) else {
        return Some("s3.nehratelne.kodek");
    };
    if p.bitova_hlbka.unwrap_or(8) > x.max_bitova_hlbka {
        return Some("s3.nehratelne.hlbka");
    }
    if p.sirka.is_some_and(|w| w > x.max_sirka.max(1)) || p.vyska.is_some_and(|h| h > x.max_vyska.max(1)) {
        return Some("s3.nehratelne.rozlisenie");
    }
    let formaty = || v.hdr.iter().chain(p.hdr.iter()).map(|h| h.trim().to_ascii_lowercase());
    // H322: H.264 len v rozsahu dekodéra ITU-T H.264 (03/2005) – profil Baseline, Main, High a obraz SDR (HDR, 3D
    // a 10 bitov sú neskoršie doplnky normy); bitovú hĺbku rozhodla kontrola vyššie
    if kodek == "h264" && (p.profil.as_deref().is_some_and(h264_profil_mimo) || formaty().any(|h| h != "sdr"))
    {
        return Some("s3.nehratelne.h264");
    }
    let dv = p.dv_profil.is_some() || formaty().any(|h| matches!(h.as_str(), "dv" | "dovi" | "dolby vision"));
    if p.dv_profil.is_some_and(|d| x.dv_profily.contains(&d)) {
        return None;
    }
    if p.dv_profil == Some(5) {
        return Some("s3.nehratelne.dv5");
    }
    let hdr = dv || formaty().any(|h| h != "sdr");
    (hdr && x.hdr.is_empty()).then_some(if dv { "s3.nehratelne.dv" } else { "s3.nehratelne.hdr" })
}

/// **H322:** meno profilu H.264 zo servera (ako ffprobe: „High 10“, „High 4:2:2“, „Stereo High“ …; aj „High@L4.1“)
/// je mimo rozsahu dekodéra ITU-T H.264 (03/2005) – Baseline, Main, High (a Extended – rozhodne prehrávač podľa
/// príznakov SPS). Neznáme meno = nie (rozhodne prehrávač podľa SPS).
fn h264_profil_mimo(meno: &str) -> bool {
    let m = meno.split('@').next().unwrap_or("").trim().to_ascii_lowercase();
    let m = m.strip_prefix("avc").map_or(m.as_str(), str::trim);
    if let Ok(idc) = m.parse::<u8>() {
        return !matches!(idc, 66 | 77 | 88 | 100);
    }
    ["10", "4:2:2", "422", "4:4:4", "444", "multiview", "stereo", "scalable", "mvc", "svc"]
        .iter()
        .any(|x| m.contains(x))
}

/// **H194:** predvolené jazyky dabingu pre „Verzia: automaticky“ – čeština, potom slovenčina (poradie jazykov
/// zvuku krabičky cs → sk → en → pôvodný).
pub const JAZYKY_DABINGU: [&str; 2] = ["cs", "sk"];

/// **H168:** verzie v poriadku v poradí „Verzia: automaticky“ (bod 14 – FHD, HD, nižšia, 4K), so schopnosťami
/// krabičky `s` (KLÍČ) najprv tie, ktoré sa dajú prehrať ([`verzia_hratelna`]; D2 – 10-bitová FHD až za HD 8 b).
/// KLÍČ pri plánie `unsupported` skúsi ďalšiu v poradí. **H194:** medzi hrateľnými najprv dabing CZ, potom SK
/// ([`JAZYKY_DABINGU`], [`poradie_verzii_jazykov`]).
pub fn poradie_verzii(d: &DetailPolozky, s: Option<&lyra_s3::Schopnosti>) -> Vec<usize> {
    poradie_verzii_jazykov(d, s, &JAZYKY_DABINGU)
}

/// **H194 (rozhodnutie vlastníka 10. 12. 17:35 na 02):** „Verzia: automaticky“ najprv hľadá **zvuk v jazyku
/// dabingu** – `jazyky` v poradí jazykov zvuku krabičky (predvolene CZ, potom SK; kód ISO 639-1); medzi verziami
/// s rovnakým najlepším jazykom ostáva poradie H168: hrateľné na krabičke (pred všetkým), FHD → HD → nižšia → 4K,
/// bez HDR, 8 b, preferovaná servera, poradie servera. Jazyk verzie: zvukové prúdy bez komentárov (kód, inak meno
/// jazyka v názve stopy) a súhrn servera `audio_languages`. Ručne zvolená verzia sa sem nedostane (KLÍČ ju pošle
/// v pláne tak, ako je).
pub fn poradie_verzii_jazykov(
    d: &DetailPolozky,
    s: Option<&lyra_s3::Schopnosti>,
    jazyky: &[&str],
) -> Vec<usize> {
    let jazyk_dabingu = |v: &Verzia| -> usize {
        let prudy = v.prudy.iter().filter(|p| p.druh == DruhPrudu::Zvuk && !p.komentar).filter_map(|p| {
            p.jazyk
                .as_deref()
                .and_then(super::jazyky::kod_639_1)
                .or_else(|| super::jazyky::jazyk_z_nazvu(p.nazov.as_deref()))
        });
        let suhrn = v.jazyky_zvuku.iter().filter_map(|k| super::jazyky::kod_639_1(k));
        prudy
            .chain(suhrn)
            .filter_map(|k| jazyky.iter().position(|j| j.eq_ignore_ascii_case(k)))
            .min()
            .unwrap_or(jazyky.len())
    };
    // 0 = FHD, 1 = HD, 2 = nižšia (menšie číslo = bližšie k HD), 3 = 4K a vyššie, 4 = nevedno
    let trieda = |v: &Verzia| -> (u8, u32) {
        let z_textu = v.trieda_rozlisenia.as_deref().map(|t| t.trim().to_ascii_lowercase()).and_then(|t| {
            Some(match t.as_str() {
                "4k" | "2160p" | "uhd" | "8k" | "4320p" | "1440p" | "2k" => (3, 0),
                "1080p" | "1080i" | "fhd" | "fullhd" => (0, 0),
                "720p" | "hd" => (1, 0),
                "sd" | "576p" | "576i" | "480p" | "480i" => (2, 1000 - 576),
                _ => return None,
            })
        });
        if let Some(t) = z_textu {
            return t;
        }
        let video = v.prudy.iter().find(|p| p.druh == DruhPrudu::Video);
        match (video.and_then(|p| p.sirka), video.and_then(|p| p.vyska)) {
            (Some(w), _) if w >= 3000 => (3, 0),
            (Some(w), _) if w >= 1700 => (0, 0),
            (Some(w), _) if w >= 1200 => (1, 0),
            (Some(w), _) => (2, 1200u32.saturating_sub(w)),
            (None, Some(h)) if h >= 2000 => (3, 0),
            (None, Some(h)) if h >= 1000 => (0, 0),
            (None, Some(h)) if h >= 700 => (1, 0),
            (None, Some(h)) => (2, 700u32.saturating_sub(h)),
            (None, None) => (4, 0),
        }
    };
    let hdr = |v: &Verzia| {
        !v.hdr.is_empty()
            || v.prudy
                .iter()
                .any(|p| p.druh == DruhPrudu::Video && (!p.hdr.is_empty() || p.dv_profil.is_some()))
    };
    let hlbka = |v: &Verzia| {
        v.prudy.iter().find(|p| p.druh == DruhPrudu::Video).and_then(|p| p.bitova_hlbka).unwrap_or(8) > 8
    };
    let preferovana = |v: &Verzia| d.preferovana_verzia.as_deref() != Some(v.id.as_str());
    let nehratelna = |v: &Verzia| s.is_some_and(|s| !verzia_hratelna(v, s));
    let mut v: Vec<usize> =
        (0..d.verzie.len()).filter(|&i| d.verzie[i].stav == StavVerzie::VPoriadku).collect();
    v.sort_by_key(|&i| {
        let x = &d.verzie[i];
        (nehratelna(x), jazyk_dabingu(x), trieda(x), hdr(x), hlbka(x), preferovana(x), i)
    });
    v
}

/// HDR verzie skrátene (HDR10, DV …), bez opakovania.
fn hdr(v: &Verzia) -> Vec<String> {
    let mut z: Vec<String> = v.hdr.clone();
    if let Some(p) = v.prudy.iter().find(|p| p.druh == DruhPrudu::Video) {
        z.extend(p.hdr.iter().cloned());
        if p.dv_profil.is_some() {
            z.push("DV".into());
        }
    }
    let mut out: Vec<String> = Vec::new();
    for h in z {
        let h = match h.to_ascii_lowercase().as_str() {
            "dolby vision" | "dolby_vision" | "dovi" | "dv" => "DV".to_string(),
            "hdr10plus" | "hdr10+" => "HDR10+".to_string(),
            "hdr10" => "HDR10".to_string(),
            "hlg" => "HLG".to_string(),
            "hdr" => "HDR".to_string(),
            _ => h,
        };
        if !out.contains(&h) {
            out.push(h);
        }
    }
    // H309 (rozhodnutie vlastníka 17. 12. 21:57 – cesta bez rizika): Dolby Vision krabička nehrá ani nehlási; zo
    // zdroja DV hrá základnú vrstvu ako HDR10 (profil 7, 8.1) – neutrálne „HDR10 (DV)“, profil 5 len „DV 5“
    if let Some(i) = out.iter().position(|h| h == "DV") {
        let p5 = v.prudy.iter().any(|p| p.druh == DruhPrudu::Video && p.dv_profil == Some(5));
        out[i] = if p5 { "DV 5".into() } else { "HDR10 (DV)".into() };
        out.retain(|h| h != "HDR10");
    }
    out
}

/// Hlavná zvuková stopa verzie skrátene (DD+ 5.1).
fn hlavny_zvuk(v: &Verzia) -> Option<String> {
    let zvuky: Vec<_> = v.prudy.iter().filter(|p| p.druh == DruhPrudu::Zvuk && !p.komentar).collect();
    let p = zvuky.iter().find(|p| p.predvoleny).or(zvuky.first())?;
    let k = kodek_zvuku(p.kodek.as_deref(), p.profil.as_deref(), p.priestorovy.as_deref())?;
    Some(match p.kanaly {
        Some(n) => format!("{k} {}", kanaly(n)),
        None => k,
    })
}

/// Zvukové stopy verzie skrátene pre ponuku verzie: „CS DTS 5.1, EN DD“ (bez komentárov, každá raz,
/// najviac [`ZVUKOV_V_PONUKE`], potom „+N“); bez prúdov len kódy jazykov zo servera.
fn zvuky_verzie(v: &Verzia) -> String {
    let mut z: Vec<String> = Vec::new();
    for p in v.prudy.iter().filter(|p| p.druh == DruhPrudu::Zvuk && !p.komentar) {
        let mut c: Vec<String> = Vec::new();
        if let Some(k) = p.jazyk.as_deref().map(kod_jazyka).filter(|k| !k.is_empty() && k != "UND") {
            c.push(k);
        }
        if let Some(k) = kodek_zvuku(p.kodek.as_deref(), p.profil.as_deref(), p.priestorovy.as_deref()) {
            c.push(match p.kanaly {
                Some(n) => format!("{k} {}", kanaly(n)),
                None => k,
            });
        }
        let s = c.join(" ");
        if !s.is_empty() && !z.contains(&s) {
            z.push(s);
        }
    }
    if z.is_empty() {
        z = jazyky(v, DruhPrudu::Zvuk);
    }
    if z.len() > ZVUKOV_V_PONUKE {
        let navyse = z.len() - ZVUKOV_V_PONUKE;
        z.truncate(ZVUKOV_V_PONUKE);
        z.push(format!("+{navyse}"));
    }
    z.join(", ")
}

/// Koľko zvukových stôp sa vypíše pri verzii v ponuke (ďalšie ako „+N“).
const ZVUKOV_V_PONUKE: usize = 4;

/// Jazyky zvuku a titulkov verzie (kódy), zo zoznamov servera alebo z prúdov.
fn jazyky(v: &Verzia, druh: DruhPrudu) -> Vec<String> {
    let zo_servera = if druh == DruhPrudu::Zvuk { &v.jazyky_zvuku } else { &v.jazyky_titulkov };
    let mut z: Vec<String> = Vec::new();
    let mut pridaj = |j: &str| {
        let k = kod_jazyka(j);
        if !k.is_empty() && k != "UND" && !z.contains(&k) {
            z.push(k);
        }
    };
    if !zo_servera.is_empty() {
        zo_servera.iter().for_each(|j| pridaj(j));
    } else {
        v.prudy.iter().filter(|p| p.druh == druh).filter_map(|p| p.jazyk.as_deref()).for_each(&mut pridaj);
        v.externe.iter().filter(|e| e.druh == druh).filter_map(|e| e.jazyk.as_deref()).for_each(&mut pridaj);
    }
    z
}

/// Veľkosť súboru: „18,4 GB“ (desatinná čiarka podľa jazyka).
fn velkost(j: Jazyk, b: u64) -> String {
    let (h, j_) = if b >= 1_000_000_000 { (b as f64 / 1e9, "GB") } else { (b as f64 / 1e6, "MB") };
    let s = format!("{h:.1} {j_}");
    if j == Jazyk::En { s } else { s.replace('.', ",") }
}

/// Dĺžka „1 h 52 min“ / „47 min“.
fn dlzka_text(j: Jazyk, m: u32) -> String {
    if m >= 60 {
        texty::text_s(j, "s3.detail.dlzka_h", &[("h", &(m / 60).to_string()), ("m", &(m % 60).to_string())])
    } else {
        texty::text_s(j, "s3.detail.dlzka_m", &[("m", &m.to_string())])
    }
}

/// Položka okna Stopy.
#[derive(Debug, Clone, PartialEq)]
enum StopaOkna {
    Zvuk(u32),
    TitulkyVypnute,
    Titulky(StopaTitulkov),
}

impl DetailS3 {
    /// H62 (A 7488953200): verzia obrazu – mení sa pri každej udalosti a nastavení, ktoré môžu zmeniť obraz.
    /// Hostiteľ si pri odchode do zásobníka uloží obraz s verziou; pri návrate s rovnakou verziou ho len prenesie.
    pub fn verzia_obrazu(&self) -> u64 {
        self.verzia
    }

    pub fn novy(detail: DetailPolozky, st: StupnicaTv) -> DetailS3 {
        let mut d = DetailS3 {
            verzia: crate::domov::nova_verzia(),
            detail: Box::new(detail),
            stupnica: stupnica_detailu(&st),
            plna: st,
            roz: Rozlozenie::default(),
            druhy: Vec::new(),
            tvorcovia: Vec::new(),
            sezony: None,
            diely: BTreeMap::new(),
            zona: Zona::Tlacidla,
            tlacidlo: 0,
            sezona: 0,
            diel: 0,
            tvorca: 0,
            herec: 0,
            verzia_kurzor: 0,
            posun_tabov: 0.0,
            posun_dielov: 0.0,
            posun_hercov: 0.0,
            posun_y: 0.0,
            okno: OknoDetailu::Ziadne,
            zvolena_verzia: None,
            stopy: BTreeMap::new(),
            pozadie: None,
            plagat: None,
            verzia_pozadia: 0,
            obrazky: BTreeMap::new(),
            ziadane: BTreeSet::new(),
            prazdne_diely: BTreeSet::new(),
            znova_ziadosti: false,
            ziadane_deti: BTreeSet::new(),
            predosly: None,
            bez_predosleho: false,
            zlozene: RefCell::new(None),
            zoznamy_okna: None,
            zoznamy_chyba: false,
            prvy_v_okne: 0,
            hlasenie_okna: None,
            cakajuce_zoznamy: Vec::new(),
            potvrdene_zoznamy: Vec::new(),
            nehratelne: None,
        };
        d.rozloz();
        d
    }

    /// **H117 – detail hneď po OK:** z toho, čo už je v pamäti (súhrn karty domova či knižnice); polia zo servera
    /// (žánre, dĺžka, štáb, herci, verzie a stopy) doplní [`UdalostDetailuS3::Udaje`] s tým istým id – zameranie
    /// ostane. Vzhľad ten istý ako [`DetailS3::novy`].
    pub fn zo_suhrnu(suhrn: SuhrnPolozky, st: StupnicaTv) -> DetailS3 {
        DetailS3::novy(DetailPolozky::zo_suhrnu(suhrn), st)
    }

    /// H117: id zobrazenej položky.
    pub fn id(&self) -> &str {
        &self.detail.suhrn.id
    }

    /// H238: stupnica, ktorou sa detail kreslí ([`stupnica_detailu`] stupnice z [`DetailS3::novy`]).
    pub fn stupnica(&self) -> &StupnicaTv {
        &self.stupnica
    }

    /// **H238:** posun stránky nadol (body) – 0 = celý detail na jednej obrazovke.
    pub fn posun_stranky(&self) -> f32 {
        self.posun_y
    }

    /// **H238:** dolný okraj obsahu stránky (body pred posunom) – skúšky „na jednu obrazovku“.
    pub fn spodok_stranky(&self) -> f32 {
        self.roz.dole - self.stupnica.rozmer(24.0)
    }

    /// Otvorené okno (výber verzie, stopy).
    pub fn okno(&self) -> OknoDetailu {
        self.okno
    }

    /// Detail seriálu (H169: „Prehrať“ seriálu – diel vyberie KLÍČ).
    pub fn je_serial(&self) -> bool {
        self.detail.suhrn.druh == DruhPolozky::Serial
    }

    fn ma_verzie(&self) -> bool {
        !self.je_serial() && !self.detail.verzie.is_empty()
    }

    /// Zameraná časť a poradie v nej; `None`, keď niet čo zamerať.
    pub fn zameranie(&self) -> Option<(Zona, usize)> {
        let i = match self.zona {
            Zona::Tlacidla => self.tlacidlo,
            Zona::Sezony => self.sezona,
            Zona::Diely => self.diel,
            Zona::Tvorcovia => self.tvorca,
            Zona::Herci => self.herec,
            Zona::Verzie => self.verzia_kurzor,
        };
        (i < self.pocet(self.zona)).then_some((self.zona, i))
    }

    fn pocet(&self, z: Zona) -> usize {
        match z {
            Zona::Tlacidla => self.druhy.len(),
            Zona::Sezony => self.sezony.as_ref().map_or(0, |s| s.len()),
            Zona::Diely => self.diely_sezony().len(),
            Zona::Tvorcovia => self.tvorcovia.len(),
            Zona::Herci => self.detail.herci.len(),
            Zona::Verzie => {
                if self.ma_verzie() {
                    2 * self.detail.verzie.len()
                } else {
                    0
                }
            }
        }
    }

    /// Identifikátor vybranej sezóny (seriál, keď sú sezóny načítané).
    pub fn vybrana_sezona(&self) -> Option<&str> {
        self.sezony.as_ref()?.get(self.sezona).map(|s| s.id.as_str())
    }

    /// Diely vybranej sezóny (prázdne, kým neprišli).
    fn diely_sezony(&self) -> &[SuhrnPolozky] {
        self.sezony
            .as_ref()
            .and_then(|s| s.get(self.sezona))
            .and_then(|s| self.diely.get(&s.id))
            .map_or(&[], |v| v.as_slice())
    }

    // ------------------------------------------------------------------------------------- údaje

    fn da_sa_pokracovat(&self) -> bool {
        let u = &self.detail.suhrn.pouzivatel;
        !u.pozrete && u.priebeh.is_some_and(|p| p > 0.0 && p < 1.0)
    }

    /// Verzia, ktorej údaje ukazuje hlavná časť: zvolená, inak preferovaná, inak prvá.
    fn verzia_hlavna(&self) -> Option<&Verzia> {
        let d = &self.detail;
        self.zvolena_verzia
            .and_then(|i| d.verzie.get(i))
            // H168 (bod 14): automaticky = FHD, HD, nižšia (4K len zvolená)
            .or_else(|| verzia_automaticky(d).and_then(|i| d.verzie.get(i)))
            .or_else(|| d.preferovana_verzia.as_ref().and_then(|id| d.verzie.iter().find(|v| &v.id == id)))
            .or_else(|| d.verzie.first())
    }

    /// Zostávajúce minúty (zaokrúhlené nahor), ak sa dajú zistiť.
    pub fn zostava_min(&self) -> Option<u64> {
        let d = &self.detail;
        let u = &d.suhrn.pouzivatel;
        let dlzka_ms =
            self.verzia_hlavna().and_then(|v| v.dlzka_ms).or(d.dlzka_min.map(|m| m as u64 * 60_000))?;
        let zostava = match (u.pozicia_ms, u.priebeh) {
            (Some(p), _) => dlzka_ms.saturating_sub(p),
            (None, Some(pr)) => (dlzka_ms as f64 * (1.0 - pr)) as u64,
            _ => return None,
        };
        Some(zostava.div_ceil(60_000)).filter(|&m| m > 0)
    }

    /// Dĺžka titulu v minútach (server alebo verzia) – aj pre robota na meranie (H462: štvrtina filmu).
    pub fn dlzka_min(&self) -> Option<u32> {
        let d = &self.detail;
        d.dlzka_min
            .or_else(|| {
                self.verzia_hlavna().and_then(|v| v.dlzka_ms).map(|ms| ((ms + 30_000) / 60_000) as u32)
            })
            .filter(|&m| m > 0)
    }

    /// Diel v načítaných sezónach.
    fn najdi_diel(&self, id: &str) -> Option<&SuhrnPolozky> {
        self.diely.values().flatten().find(|d| d.id == id)
    }

    /// **Kinovňa – Predchádzajúca epizóda (C):** tlačidlo má zmysel – nie pri prvom dieli prvej série ani prvom
    /// špeciáli (bez čísel rozhodne až hľadanie) a nie po hľadaní, ktoré predošlý diel nenašlo.
    fn ma_predosly(&self) -> bool {
        let s = &self.detail.suhrn;
        !self.bez_predosleho
            && !(s.cislo_dielu.is_some_and(|d| d <= 1) && s.cislo_sezony.is_none_or(|z| z <= 1))
    }

    /// **Kinovňa – Predchádzajúca epizóda (C):** predošlý diel z načítaných detí seriálu – v aktuálnej sezóne diel
    /// pred týmto (najbližší dostupný, inak najbližší), inak posledný diel predošlej sezóny (špeciály – sezóna 0 –
    /// sa s riadnymi sériami nemiešajú); čo ešte chýba, vráti ako [`Predosly::Treba`].
    fn najdi_predosly(&self) -> Predosly {
        let s = &self.detail.suhrn;
        let (Some(serial), Some(h)) = (s.serial_id.clone(), self.predosly.as_ref()) else {
            return Predosly::Ziadny;
        };
        let Some(sezony) = &h.sezony else { return Predosly::Treba(serial) };
        let sezona = match s.cislo_sezony {
            Some(c) => sezony.iter().find(|z| z.cislo_sezony == Some(c)),
            None if sezony.len() == 1 => sezony.first(),
            None => None,
        };
        let Some(sezona) = sezona else { return Predosly::Ziadny };
        let Some(diely) = h.diely.get(&sezona.id) else { return Predosly::Treba(sezona.id.clone()) };
        let mut zoradene: Vec<&SuhrnPolozky> = diely.iter().collect();
        zoradene.sort_by_key(|d| (d.cislo_dielu.unwrap_or(u32::MAX), d.nazov.clone()));
        let pred: Vec<&SuhrnPolozky> = match zoradene.iter().position(|d| d.id == s.id) {
            Some(i) => zoradene[..i].to_vec(),
            None => match s.cislo_dielu {
                Some(c) => {
                    zoradene.iter().copied().filter(|d| d.cislo_dielu.is_some_and(|x| x < c)).collect()
                }
                None => Vec::new(),
            },
        };
        if let Some(d) = najblizsi(&pred) {
            return Predosly::Diel(d);
        }
        let n = sezona.cislo_sezony.unwrap_or(0);
        let predosla = sezony
            .iter()
            .filter(|z| z.cislo_sezony.is_some_and(|c| c > 0 && c < n))
            .max_by_key(|z| z.cislo_sezony);
        let Some(predosla) = predosla else { return Predosly::Ziadny };
        let Some(diely) = h.diely.get(&predosla.id) else { return Predosly::Treba(predosla.id.clone()) };
        let mut zoradene: Vec<&SuhrnPolozky> = diely.iter().collect();
        zoradene.sort_by_key(|d| (d.cislo_dielu.unwrap_or(u32::MAX), d.nazov.clone()));
        najblizsi(&zoradene).map_or(Predosly::Ziadny, Predosly::Diel)
    }

    /// **Kinovňa – Predchádzajúca epizóda (C):** po stlačení alebo po deťoch – predošlý diel otvoriť (nový náhľad
    /// nad týmto), keď nie je, tlačidlo skryť (zameranie ostane na susednom), inak čakať na deti.
    fn po_detoch_predosleho(&mut self) -> AkciaS3 {
        if !self.predosly.as_ref().is_some_and(|h| h.hladam) {
            return AkciaS3::Nic;
        }
        match self.najdi_predosly() {
            Predosly::Diel(id) => {
                if let Some(h) = self.predosly.as_mut() {
                    h.hladam = false;
                }
                AkciaS3::Otvor(id)
            }
            Predosly::Ziadny => {
                self.predosly = None;
                self.bez_predosleho = true;
                let zamerany = self.druhy.get(self.tlacidlo).copied();
                self.rozloz();
                self.tlacidlo = zamerany
                    .and_then(|z| self.druhy.iter().position(|d| *d == z))
                    .unwrap_or(self.tlacidlo)
                    .min(self.druhy.len().saturating_sub(1));
                Self::cela()
            }
            Predosly::Treba(_) => AkciaS3::Nic,
        }
    }

    /// Tlačidlá hlavnej časti (poradie zodpovedá `roz.tlacidla`).
    fn zostav_druhy(&self) -> Vec<DruhTlacidla> {
        let s = &self.detail.suhrn;
        let mut v = Vec::new();
        if self.je_serial() {
            v.push(DruhTlacidla::Prehrat);
        } else if s.dostupne {
            v.push(DruhTlacidla::Prehrat);
            if self.da_sa_pokracovat() {
                v.push(DruhTlacidla::OdZaciatku);
            }
            if self.detail.verzie.len() > 1 {
                v.push(DruhTlacidla::Verzia);
            }
        }
        // Kinovňa – epizódy (C): v náhľade dielu cesta k seriálu a k predošlému dielu
        if s.druh == DruhPolozky::Diel && s.serial_id.is_some() {
            v.push(DruhTlacidla::Serial);
            if self.ma_predosly() {
                v.push(DruhTlacidla::Predosly);
            }
        }
        v.extend([
            DruhTlacidla::Pozrete,
            DruhTlacidla::Oblubene,
            DruhTlacidla::ChcemVidiet,
            DruhTlacidla::DoZoznamu,
        ]);
        v
    }

    /// Text tlačidla (okrúhle: meno pod radom).
    fn text_tlacidla(&self, j: Jazyk, d: DruhTlacidla) -> String {
        let s = &self.detail.suhrn;
        let u = &s.pouzivatel;
        match d {
            DruhTlacidla::Prehrat if self.je_serial() => {
                let ciel = self.detail.dalsia_polozka.clone().unwrap_or_else(|| s.id.clone());
                match self.najdi_diel(&ciel) {
                    Some(d) => {
                        let oznacenie = oznacenie_dielu(j, d).unwrap_or_default();
                        let rozpozerany =
                            !d.pouzivatel.pozrete && d.pouzivatel.priebeh.is_some_and(|p| p > 0.0);
                        let kluc =
                            if rozpozerany { "s3.detail.pokracovat_diel" } else { "s3.detail.prehrat_diel" };
                        texty::text_s(j, kluc, &[("diel", &oznacenie)])
                    }
                    None => texty::text(j, "s3.detail.prehrat").to_string(),
                }
            }
            DruhTlacidla::Prehrat if self.da_sa_pokracovat() => match self.zostava_min() {
                Some(m) => texty::text_s(j, "s3.detail.pokracovat_zostava", &[("min", &m.to_string())]),
                None => texty::text(j, "s3.detail.pokracovat").to_string(),
            },
            DruhTlacidla::Prehrat => texty::text(j, "s3.detail.prehrat").to_string(),
            DruhTlacidla::OdZaciatku => texty::text(j, "s3.detail.od_zaciatku").to_string(),
            DruhTlacidla::Verzia => self.meno_volby_verzie(j, self.zvolena_verzia),
            DruhTlacidla::Pozrete => {
                texty::text(j, if u.pozrete { "s3.detail.nepozrete" } else { "s3.detail.pozrete" })
                    .to_string()
            }
            DruhTlacidla::Oblubene => texty::text(
                j,
                if u.oblubene { "s3.detail.oblubene_odobrat" } else { "s3.detail.oblubene_pridat" },
            )
            .to_string(),
            DruhTlacidla::ChcemVidiet => texty::text(
                j,
                if u.na_neskor { "s3.detail.chcem_vidiet_odobrat" } else { "s3.detail.chcem_vidiet" },
            )
            .to_string(),
            DruhTlacidla::DoZoznamu => texty::text(j, "s3.detail.do_zoznamu").to_string(),
            DruhTlacidla::Serial => texty::text(j, "s3.detail.na_serial").to_string(),
            DruhTlacidla::Predosly => texty::text(j, "s3.detail.predosla_epizoda").to_string(),
        }
    }

    /// Všetky texty, ktoré tlačidlo môže mať (pre šírku nezávislú od jazyka a stavu).
    fn mozne_texty(&self, d: DruhTlacidla) -> Vec<String> {
        let mut v = Vec::new();
        for j in Jazyk::VSETKY {
            v.push(self.text_tlacidla(j, d));
            if d == DruhTlacidla::Prehrat && self.je_serial() {
                // diel sa dozvie až s dielmi sezóny – šírka pre najdlhšie označenie
                for kl in ["s3.detail.pokracovat_diel", "s3.detail.prehrat_diel"] {
                    let diel = super::kod_dielu(00, 00, Some(99));
                    v.push(texty::text_s(j, kl, &[("diel", &diel)]));
                }
            }
            if d == DruhTlacidla::Verzia {
                for i in 0..self.detail.verzie.len() {
                    v.push(self.meno_volby_verzie(j, Some(i)));
                }
            }
        }
        v
    }

    fn ikona_tlacidla(&self, d: DruhTlacidla) -> Ikona {
        let u = &self.detail.suhrn.pouzivatel;
        match d {
            DruhTlacidla::Prehrat => Ikona::Prehrat,
            DruhTlacidla::OdZaciatku => Ikona::Vratit,
            DruhTlacidla::Verzia => Ikona::Film,
            DruhTlacidla::Pozrete => Ikona::Fajka,
            DruhTlacidla::Oblubene => {
                if u.oblubene {
                    Ikona::Hviezda
                } else {
                    Ikona::HviezdaPrazdna
                }
            }
            // H194 (vlastník 10. 12. 18:26 na 02 – Chcem vidieť nemal viditeľný stav): v zozname vyplnená záložka
            // (ako plná hviezda pri Obľúbených)
            DruhTlacidla::ChcemVidiet => {
                if u.na_neskor {
                    Ikona::ZalozkaPlna
                } else {
                    Ikona::Zalozka
                }
            }
            DruhTlacidla::DoZoznamu => Ikona::Plus,
            DruhTlacidla::Serial => Ikona::Serial,
            DruhTlacidla::Predosly => Ikona::Predosla,
        }
    }

    /// Okrúhle tlačidlo je zapnuté (pozreté, obľúbené, chcem vidieť).
    fn zapnute(&self, d: DruhTlacidla) -> bool {
        let u = &self.detail.suhrn.pouzivatel;
        match d {
            DruhTlacidla::Pozrete => u.pozrete,
            DruhTlacidla::Oblubene => u.oblubene,
            DruhTlacidla::ChcemVidiet => u.na_neskor,
            _ => false,
        }
    }

    /// Meno voľby v okne verzie: `None` = Automaticky.
    fn meno_volby_verzie(&self, j: Jazyk, i: Option<usize>) -> String {
        match i.and_then(|i| self.detail.verzie.get(i).map(|v| (i, v))) {
            None => texty::text(j, "s3.detail.verzia_auto").to_string(),
            Some((i, v)) => self.meno_verzie(j, i, v),
        }
    }

    /// Voľby okna verzie (postreh vlastníka 6. 12. 16:30): Automaticky, potom pri každej verzii
    /// „1080p – CS DTS 5.1, EN DD“ a pod tým titulky („titulky CS, EN“) ako v časti Verzie.
    fn volby_verzie(&self, j: Jazyk) -> Vec<(String, Option<String>)> {
        let mut z = vec![(self.meno_volby_verzie(j, None), None)];
        for (i, ver) in self.detail.verzie.iter().enumerate() {
            let meno = self.meno_verzie(j, i, ver);
            let zv = zvuky_verzie(ver);
            let prvy = if zv.is_empty() { meno } else { format!("{meno} – {zv}") };
            let ti = jazyky(ver, DruhPrudu::Titulky);
            let druhy = (!ti.is_empty())
                .then(|| texty::text_s(j, "s3.detail.titulky_jazyky", &[("j", &ti.join(", "))]));
            z.push((prvy, druhy));
        }
        z
    }

    /// Výška riadka v okne volieb – s druhým riadkom (popis) vyšší. **H238:** okná (Verzia, Stopy, Pridať do
    /// zoznamu) sú v plnej stupnici – polovičné je len písmo stránky detailu.
    fn vyska_volby(&self, s_popisom: bool) -> f32 {
        let st = &self.plna;
        if s_popisom {
            (orchidea_pismo::HORE - orchidea_pismo::DOLE) * (st.text.velkost + st.popis.velkost)
                + st.rozmer(8.0)
                + st.rozmer(28.0)
        } else {
            st.text.velkost + st.rozmer(32.0)
        }
    }

    fn meno_verzie(&self, j: Jazyk, i: usize, v: &Verzia) -> String {
        if let Some(s) = v.stitok.as_deref().filter(|s| !s.trim().is_empty()) {
            return s.to_string();
        }
        let mut c: Vec<String> = rozlisenie(v).into_iter().collect();
        c.extend(hdr(v));
        if c.is_empty() {
            texty::text_s(j, "s3.detail.verzia_n", &[("n", &(i + 1).to_string())])
        } else {
            c.join(" ")
        }
    }

    /// Tvorcovia podľa úlohy (réžia, scenár, hudba, kamera, ostatné úlohy v poradí servera), najviac 4 stĺpce.
    fn zostav_tvorcov(&self) -> Vec<Tvorca> {
        let mut z: Vec<Tvorca> = Vec::new();
        let kategoria = |o: &Osoba| -> Option<(Option<&'static str>, String)> {
            let u = o.uloha.as_deref()?.trim();
            if u.is_empty() {
                return None;
            }
            let l = u.to_ascii_lowercase();
            let kluc = match l.as_str() {
                "director" | "directing" => Some("s3.detail.rezia"),
                "screenplay" | "writer" | "writing" | "teleplay" | "story" | "author" => {
                    Some("s3.detail.scenar")
                }
                "original music composer" | "composer" | "music" | "sound" => Some("s3.detail.hudba"),
                "director of photography" | "cinematography" | "camera" | "photography" => {
                    Some("s3.detail.kamera")
                }
                _ => None,
            };
            Some((kluc, u.to_string()))
        };
        let mut pridaj = |kluc: Option<&'static str>, uloha: String, meno: &str| {
            let i =
                match z.iter().position(|t| if kluc.is_some() { t.kluc == kluc } else { t.uloha == uloha }) {
                    Some(i) => i,
                    None => {
                        z.push(Tvorca { kluc, uloha, mena: Vec::new() });
                        z.len() - 1
                    }
                };
            if !z[i].mena.iter().any(|m| m == meno) {
                z[i].mena.push(meno.to_string());
            }
        };
        // známe úlohy najprv v pevnom poradí, potom ostatné
        for kl in ["s3.detail.rezia", "s3.detail.scenar", "s3.detail.hudba", "s3.detail.kamera"] {
            for o in &self.detail.stab {
                if let Some((Some(k), u)) = kategoria(o)
                    && k == kl
                {
                    pridaj(Some(k), u, &o.meno);
                }
            }
        }
        for o in &self.detail.stab {
            if let Some((None, u)) = kategoria(o) {
                pridaj(None, u, &o.meno);
            }
        }
        z.truncate(STLPCOV_TVORCOV);
        z
    }

    /// Štítky kvality: (ikona, text).
    fn stitky_kvality(&self, j: Jazyk) -> Vec<(Option<Ikona>, String)> {
        let s = &self.detail.suhrn;
        let mut v: Vec<(Option<Ikona>, String)> = Vec::new();
        if s.zamknute {
            v.push((None, texty::text(j, "s3.polozka.zamknute").to_string()));
        }
        if !s.dostupne {
            v.push((None, texty::text(j, "s3.polozka.chyba").to_string()));
        }
        if let Some(ver) = self.verzia_hlavna() {
            if let Some(r) = rozlisenie(ver) {
                v.push((None, r));
            }
            for h in hdr(ver) {
                v.push((None, h));
            }
            if let Some(z) = hlavny_zvuk(ver) {
                v.push((None, z));
            }
        }
        for o in &s.odznaky {
            let ol = o.to_ascii_lowercase();
            // „HDR“ zo servera je už v „HDR10“, „Atmos“ v „DD+ Atmos“
            let uz =
                v.iter().any(|(_, x)| x.split_whitespace().any(|w| w.to_ascii_lowercase().starts_with(&ol)));
            if !uz {
                v.push((None, o.clone()));
            }
        }
        if let Some(ver) = self.verzia_hlavna() {
            let zv = jazyky(ver, DruhPrudu::Zvuk);
            if !zv.is_empty() {
                v.push((Some(Ikona::ZvukovaStopa), zv.join(" · ")));
            }
            let ti = jazyky(ver, DruhPrudu::Titulky);
            if !ti.is_empty() {
                v.push((Some(Ikona::Titulky), ti.join(" · ")));
            }
        }
        v
    }

    /// Položky okna Stopy pre verziu `i`: (zvuk, titulky) – text a stopa.
    fn stopy_verzie(&self, j: Jazyk, i: usize) -> [Vec<(String, StopaOkna)>; 2] {
        let Some(v) = self.detail.verzie.get(i) else { return [Vec::new(), Vec::new()] };
        let mut zvuk = Vec::new();
        for (n, p) in v.prudy.iter().filter(|p| p.druh == DruhPrudu::Zvuk).enumerate() {
            // H168: meno jazyka v jazyku obrazovky, názov stopy len ako doplnok (bod 12)
            let mut c =
                vec![meno_stopy(j, p.jazyk.as_deref(), p.nazov.as_deref()).unwrap_or_else(|| {
                    texty::text_s(j, "s3.detail.stopa_n", &[("n", &(n + 1).to_string())])
                })];
            if let Some(k) = kodek_zvuku(p.kodek.as_deref(), p.profil.as_deref(), p.priestorovy.as_deref()) {
                c.push(match p.kanaly {
                    Some(n) => format!("{k} {}", kanaly(n)),
                    None => k,
                });
            }
            if p.komentar {
                c.push(texty::text(j, "s3.detail.komentar").to_string());
            }
            zvuk.push((c.join(" · "), StopaOkna::Zvuk(p.index.unwrap_or(n as u32))));
        }
        let mut titulky =
            vec![(texty::text(j, "s3.detail.titulky_vypnute").to_string(), StopaOkna::TitulkyVypnute)];
        let popis_titulkov =
            |jazyk: Option<&str>, vynutene: bool, sdh: bool, nazov: Option<&str>, n: usize| {
                let mut c = vec![meno_stopy(j, jazyk, nazov).unwrap_or_else(|| {
                    texty::text_s(j, "s3.detail.stopa_n", &[("n", &(n + 1).to_string())])
                })];
                if vynutene {
                    c.push(texty::text(j, "s3.detail.vynutene").to_string());
                }
                if sdh {
                    c.push(texty::text(j, "s3.detail.sdh").to_string());
                }
                c.join(" · ")
            };
        for (n, p) in v.prudy.iter().filter(|p| p.druh == DruhPrudu::Titulky).enumerate() {
            let t = popis_titulkov(p.jazyk.as_deref(), p.vynuteny, p.sdh, p.nazov.as_deref(), n);
            titulky.push((t, StopaOkna::Titulky(StopaTitulkov::Prud(p.index.unwrap_or(n as u32)))));
        }
        for (n, e) in v.externe.iter().filter(|e| e.druh == DruhPrudu::Titulky).enumerate() {
            let Some(id) = e.id.clone() else { continue };
            let t = popis_titulkov(e.jazyk.as_deref(), e.vynutena, false, e.nazov.as_deref(), n);
            titulky.push((t, StopaOkna::Titulky(StopaTitulkov::Externa(id))));
        }
        [zvuk, titulky]
    }

    /// Prehrať: bez voľby `Prehraj`, so zvolenou verziou alebo stopami `PrehrajVolbu`.
    fn prehraj(&self, id: &str, od_zaciatku: bool, verzia: Option<usize>) -> AkciaS3 {
        let Some(vi) = verzia else {
            return AkciaS3::Prehraj { id: id.to_string(), od_zaciatku };
        };
        let Some(v) = self.detail.verzie.get(vi) else {
            return AkciaS3::Prehraj { id: id.to_string(), od_zaciatku };
        };
        let [zv, ti] = self.stopy_verzie(Jazyk::Sk, vi);
        let (z, t) = self.stopy.get(&vi).copied().unwrap_or((None, None));
        let zvuk = z.and_then(|i| zv.get(i)).and_then(|(_, s)| match s {
            StopaOkna::Zvuk(n) => Some(*n),
            _ => None,
        });
        let titulky = t.and_then(|i| ti.get(i)).map(|(_, s)| match s {
            StopaOkna::Titulky(st) => st.clone(),
            _ => StopaTitulkov::Vypnute,
        });
        AkciaS3::PrehrajVolbu { id: id.to_string(), od_zaciatku, verzia: Some(v.id.clone()), zvuk, titulky }
    }

    // ------------------------------------------------------------------------------------- rozloženie

    /// Rozloží stránku (polohy nezávisia od jazyka: šírka tlačidla je najširší text zo všetkých jazykov).
    ///
    /// Malý televízor alebo veľké písmo: bez plagátu, keď by stĺpec textu bol príliš úzky, a menej riadkov
    /// opisu, kým sa názov aj tlačidlá nezmestia na prvú obrazovku.
    fn rozloz(&mut self) {
        self.druhy = self.zostav_druhy();
        self.tvorcovia = self.zostav_tvorcov();
        let r = |b: f32| self.stupnica.rozmer(b);
        let pw = Self::sirka_plagatu(&self.plna);
        let s_plagatom = W - 2.0 * self.stupnica.okraj_x() - pw - r(48.0) >= r(900.0);
        let mut riadkov = if self.je_serial() { RIADKOV_POPISU_SERIALU } else { RIADKOV_POPISU };
        let dno = H - self.stupnica.okraj_y();
        // H238: obsah stránky (bez dolného okraja rozloženia) – celý na jednej obrazovke bez posúvania
        let koniec = |ro: &Rozlozenie| ro.dole - r(24.0);
        let tlacidla =
            |ro: &Rozlozenie| ro.napoveda.map_or(ro.tlacidla_dole, |n| spodok(n, self.stupnica.popis));
        let mut ro = self.rozloz_s(s_plagatom, riadkov);
        // H238: najmenej dôležitý je opis – skráti sa, kým stránka nie je na jednej obrazovke; keď sa nezmestí ani
        // bez neho (najväčšie písmo), ostane z neho prvý riadok a stránka sa posúva (do H238 celý opis ešte raz pod
        // hlavnou časťou). Tlačidlá sú vždy na prvej obrazovke.
        let zmesti = koniec(&self.rozloz_s(s_plagatom, 0)) <= dno;
        let najmenej = if zmesti { 0 } else { 1 };
        while riadkov > najmenej && koniec(&ro) > dno {
            riadkov -= 1;
            ro = self.rozloz_s(s_plagatom, riadkov);
        }
        while riadkov > 0 && tlacidla(&ro) > dno {
            riadkov -= 1;
            ro = self.rozloz_s(s_plagatom, riadkov);
        }
        self.roz = ro;
        self.posun_y = self.posun_y_pre(self.zona);
    }

    /// **13. 12.:** rez riadku údajov (hodnotenie · trvanie · vek · žánre · pôvodný názov).
    fn rez_udajov(&self) -> Rez {
        zvacseny(self.stupnica.text, ZVACSENIE_UDAJOV)
    }

    /// **H253:** rezy detailu – štítky kvality, opis, tlačidlá, verzie (text, popis) a mená hercov.
    fn rez_stitkov(&self) -> Rez {
        zvacseny(self.stupnica.popis, ZVACSENIE_STITKOV)
    }
    fn rez_opisu(&self) -> Rez {
        zvacseny(self.stupnica.text, ZVACSENIE_OPISU)
    }
    fn rez_tlacidiel(&self) -> Rez {
        zvacseny(self.stupnica.text, ZVACSENIE_TLACIDIEL)
    }
    fn rezy_verzii(&self) -> (Rez, Rez) {
        (zvacseny(self.stupnica.text, ZVACSENIE_VERZII), zvacseny(self.stupnica.popis, ZVACSENIE_VERZII))
    }
    /// Mená hercov: najmenší povolený rez obrazoviek TV (popis – skúška `rezimy_obrazovky` nič menšie nepustí);
    /// pod o tretinu užšou fotkou sa meno zalomí do dvoch riadkov (`karta_plagatu`).
    fn rez_mien_hercov(&self) -> Rez {
        self.stupnica.popis
    }

    /// **H253 (vlastník 12. 12.: „Mimo systém (2025)“):** názov filmu s rokom v zátvorke hneď za ním; seriál a diel
    /// bez roku v názve.
    fn nazov_s_rokom(&self) -> String {
        let s = &self.detail.suhrn;
        match s.rok {
            // H411: názov, ktorý písmo zobrazí ([`super::nazov_polozky`])
            Some(r) if s.druh == DruhPolozky::Film => format!("{} ({r})", super::nazov_polozky(s)),
            _ => super::nazov_polozky(s).to_string(),
        }
    }

    /// Šírka plagátu (2 : 3): najviac 62 % výšky bezpečnej plochy a štvrtina šírky.
    fn sirka_plagatu(st: &StupnicaTv) -> f32 {
        st.rozmer(300.0).min((H - 2.0 * st.okraj_y()) * 0.62 / 1.5).min(W * 0.24)
    }

    /// **H238** (vlastník 11. 12.: „stačila by veľkosť posterov na úvodnej obrazovke Domov, Film, Seriál“): šírka
    /// karty herca = plagát Domova S3 a knižnice (mriežka pri ľavom menu S3 bez názvov) v stupnici `st`.
    fn sirka_karty_domova(st: &StupnicaTv) -> f32 {
        super::kniznica::plagat_kinovne(st).0
    }

    fn rozloz_s(&self, s_plagatom: bool, riadkov: usize) -> Rozlozenie {
        let st = self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let m = Kreslic::novy(1.0, 1.0, 1.0, 0);
        let s = self.detail.suhrn.clone();
        let mut ro = Rozlozenie::default();
        // H238: plagát vľavo ostáva veľký (plná stupnica)
        let pw = if s_plagatom { Self::sirka_plagatu(&self.plna) } else { 0.0 };
        ro.plagat = Obdlznik::novy(st.okraj_x(), st.okraj_y() + r(8.0), pw, pw * 1.5);
        ro.stlpec_x = if s_plagatom { st.okraj_x() + pw + r(48.0) } else { st.okraj_x() };
        ro.stlpec_w = (W - st.okraj_x() - ro.stlpec_x).min(self.plna.rozmer(1180.0));
        let sw = ro.stlpec_w;
        // štítok druhu
        ro.druh_y = st.okraj_y() + r(8.0);
        ro.druh_h = st.popis.velkost + r(14.0);
        let mut dole = ro.druh_y + ro.druh_h;
        let mut z;
        let mut rez;
        if s.druh == DruhPolozky::Diel && (s.serial_nazov.is_some() || s.cislo_dielu.is_some()) {
            z = prvy_pod(dole, r(14.0), st.text);
            rez = st.text;
            ro.nadtitul = Some(z);
        } else {
            z = dole;
            rez = st.popis;
        }
        // H253: film s rokom v zátvorke za názvom
        let nazov = self.nazov_s_rokom();
        let (r_titul, r_nadpis) =
            (zvacseny(st.titul, ZVACSENIE_TITULU), zvacseny(st.nadpis, ZVACSENIE_TITULU));
        let titul: Vec<(String, Rez)> = if m.sirka(&nazov, r_titul) <= sw {
            vec![(nazov.clone(), r_titul)]
        } else {
            let mut v = prvky_tv::dva_riadky(&m, &nazov, sw, r_nadpis);
            v.truncate(2);
            v.into_iter().map(|t| (skrat(&m, &t, sw, r_nadpis), r_nadpis)).collect()
        };
        for (i, (t, rz)) in titul.into_iter().enumerate() {
            z = if i == 0 {
                if ro.nadtitul.is_some() { pod(z, rez, r(4.0), rz) } else { prvy_pod(z, r(10.0), rz) }
            } else {
                pod(z, rez, rz.hrubka, rz)
            };
            rez = rz;
            ro.titul.push((t, z, rz));
        }
        let ru = self.rez_udajov();
        z = pod(z, rez, r(16.0), ru);
        rez = ru;
        ro.udaje = z;
        // H253: žánre a pôvodný názov sú v riadku údajov (vlastník 12. 12.: jeden riadok hodnotenie · trvanie · vek
        // · žánre · pôvodný názov) – samostatný riadok žánrov už nie je
        ro.zanre = None;
        dole = spodok(z, rez);
        // H253: štítky kvality jemne väčšie
        let rs = self.rez_stitkov();
        if !self.stitky_kvality(Jazyk::Sk).is_empty() {
            let y = dole + r(20.0);
            ro.stitky = Some(y);
            dole = y + rs.velkost + r(16.0);
        }
        // H253: opis trochu väčší
        let rp = self.rez_opisu();
        if let Some(p) = s.popis.as_deref().filter(|p| !p.trim().is_empty() && riadkov > 0) {
            let mut riadky = prvky_tv::zalom(&m, p, sw, rp);
            let n = riadkov;
            if riadky.len() > n {
                riadky.truncate(n);
                let posledny = riadky[n - 1].clone() + "…";
                riadky[n - 1] = skrat(&m, &posledny, sw, rp);
            }
            let mut y = prvy_pod(dole, r(22.0), rp);
            for t in riadky {
                ro.popis.push((t, y));
                y += rozstup_riadkov(rp);
            }
            dole = spodok(y - rozstup_riadkov(rp), rp);
        }
        // tlačidlá: s textom (šírka = najširší text zo všetkých jazykov), okrúhle; zalomenie do riadkov; H253: väčšie
        let rt = self.rez_tlacidiel();
        let h = (rt.velkost + r(40.0)).max(NAJMENSIE_TLACIDLO);
        let s_ikony = rt.velkost * 1.25;
        ro.tlacidla_y = dole + r(32.0);
        let (mut x, mut y) = (ro.stlpec_x, ro.tlacidla_y);
        // 13. 12.: väčšie tlačidlá sa zmestia do riadku až po pravý okraj bezpečnej plochy (stĺpec textu je užší
        // kvôli čitateľnosti, riadok tlačidiel sa číta po kúskoch)
        let koniec = W - st.okraj_x();
        for d in self.druhy.clone() {
            let w = if d.okruhle() {
                h
            } else {
                let tw = self.mozne_texty(d).iter().map(|t| m.sirka(t, rt)).fold(0.0, f32::max);
                (r(28.0) + s_ikony + r(14.0) + tw + r(32.0)).min(sw)
            };
            if x > ro.stlpec_x && x + w > koniec {
                x = ro.stlpec_x;
                y += h + r(20.0);
            }
            ro.tlacidla.push(Obdlznik::novy(x, y, w, h));
            x += w + if d.okruhle() { r(16.0) } else { r(20.0) };
        }
        ro.tlacidla_dole = y + h;
        dole = ro.tlacidla_dole;
        if self.druhy.iter().any(|d| d.okruhle()) {
            let z = prvy_pod(dole, r(10.0), st.popis);
            ro.napoveda = Some(z);
            dole = spodok(z, st.popis);
        }
        // H238: tvorcovia v stĺpci pod tlačidlami (vedľa veľkého plagátu je miesto) – úloha a dve mená v stĺpcoch
        if !self.tvorcovia.is_empty() {
            ro.tvorcovia_x = ro.stlpec_x;
            ro.tvorcovia_nadpis = prvy_pod(dole, r(28.0), st.text);
            ro.tvorcovia_y = spodok(ro.tvorcovia_nadpis, st.text) + r(16.0);
            let g = self.medzera();
            ro.tvorca_w =
                ((sw - (STLPCOV_TVORCOV - 1) as f32 * g) / STLPCOV_TVORCOV as f32).floor().max(r(200.0));
            // úloha + dve mená
            ro.tvorcovia_h = r(16.0) + orchidea_pismo::HORE * st.popis.velkost
                - orchidea_pismo::DOLE * st.popis.velkost
                + r(8.0)
                + orchidea_pismo::HORE * st.text.velkost
                + rozstup_riadkov(st.text)
                - orchidea_pismo::DOLE * st.text.velkost
                + r(16.0);
            dole = ro.tvorcovia_y + ro.tvorcovia_h;
        }
        ro.hero_dole = dole.max(ro.plagat.y + ro.plagat.h) + r(24.0);
        let mut dole = ro.hero_dole;
        let pod_kartou =
            |kh: f32| 28.0 + kh * 0.03 + 1.35 * st.popis.velkost + 2.0 * rozstup_riadkov(st.popis) + 4.0;
        // seriál: sezóny a diely
        if self.je_serial() {
            ro.sezony_y = dole + r(12.0);
            // H238: záložka sezóny vysoká ako tlačidlo (polovičné písmo – nižšia by sa ovládačom ťažko trafila okom)
            ro.sezony_h = (st.text.velkost + r(40.0)).max(NAJMENSIE_TLACIDLO);
            // H238: karta dielu ako diel na Domove S3 (plná stupnica)
            ro.karta_w = self.plna.rozmer(240.0);
            ro.karta_h = self.plna.rozmer(135.0);
            ro.karty_y = ro.sezony_y + ro.sezony_h + r(20.0) + ro.karta_h * 0.025 + 12.0;
            ro.diely_dole = ro.karty_y + ro.karta_h + pod_kartou(ro.karta_h);
            dole = ro.diely_dole;
        }
        // nadpis časti: účarie a prvý riadok obsahu pod ním
        let nadpis = |dole: f32| prvy_pod(dole, r(36.0), st.text);
        let herci = |ro: &mut Rozlozenie, dole: f32| -> f32 {
            if self.detail.herci.is_empty() {
                return dole;
            }
            ro.herci_nadpis = nadpis(dole);
            // H238: fotka herca ako plagát Domova S3; H253: o tretinu menšia, mená menším písmom
            ro.herec_w = (Self::sirka_karty_domova(&self.plna) * ZMENSENIE_HERCOV).floor();
            ro.herec_h = (ro.herec_w * 1.5).floor();
            ro.herci_y = spodok(ro.herci_nadpis, st.text) + r(20.0) + ro.herec_h * 0.025 + 12.0;
            let rh = self.rez_mien_hercov();
            ro.herci_dole = ro.herci_y
                + ro.herec_h
                + (28.0 + ro.herec_h * 0.03 + 1.35 * rh.velkost + 2.0 * rozstup_riadkov(rh) + 4.0);
            ro.herci_dole
        };
        let verzie = |ro: &mut Rozlozenie, dole: f32| -> f32 {
            if !self.ma_verzie() {
                return dole;
            }
            ro.verzie_nadpis = nadpis(dole);
            ro.verzie_y = spodok(ro.verzie_nadpis, st.text) + r(20.0);
            // H253: texty verzií jemne väčšie
            let (vt, vp) = self.rezy_verzii();
            let riadky = orchidea_pismo::HORE * vt.velkost - orchidea_pismo::DOLE * vt.velkost
                + r(8.0)
                + orchidea_pismo::HORE * vp.velkost
                - orchidea_pismo::DOLE * vp.velkost;
            let hv = (vt.velkost + r(32.0)).max(NAJMENSIE_TLACIDLO);
            ro.verzia_h = (riadky + r(36.0)).max(hv + r(24.0));
            ro.verzie_dole =
                ro.verzie_y + self.detail.verzie.len() as f32 * (ro.verzia_h + r(16.0)) - r(16.0);
            let tw =
                |kl: &str| Jazyk::VSETKY.iter().map(|j| m.sirka(texty::text(*j, kl), vt)).fold(0.0, f32::max);
            let si = vt.velkost * 1.25;
            ro.verzia_tl = [
                r(24.0) + si + r(12.0) + tw("s3.detail.prehrat") + r(28.0),
                r(24.0) + si + r(12.0) + tw("s3.detail.stopy") + r(28.0),
            ];
            ro.verzie_dole
        };
        // 13. 12. (vlastník: „pri filmoch presunúť fotografie hercov pod verzie“): s verziami najprv verzie
        if self.ma_verzie() {
            dole = verzie(&mut ro, dole);
            dole = herci(&mut ro, dole);
        } else {
            dole = herci(&mut ro, dole);
            dole = verzie(&mut ro, dole);
        }
        ro.dole = dole + r(24.0);
        ro
    }

    /// Posun stránky, aby zóna `z` bola celá viditeľná (posledná zóna ukáže aj koniec stránky); horný okraj
    /// zóny nikdy nezmizne nad obrazovkou.
    fn posun_y_pre(&self, z: Zona) -> f32 {
        let dno = H - self.stupnica.okraj_y();
        // H238: celá stránka na jednej obrazovke – nikdy sa neposúva (ani o okraj zamerania)
        if self.spodok_stranky() <= dno {
            return 0.0;
        }
        let ro = &self.roz;
        let nad = self.stupnica.text.velkost * orchidea_pismo::HORE + 8.0;
        let (hore, dole) = match z {
            Zona::Tlacidla => (
                ro.tlacidla_y - 16.0,
                ro.napoveda.map_or(ro.tlacidla_dole, |n| spodok(n, self.stupnica.popis)) + 12.0,
            ),
            Zona::Sezony | Zona::Diely => (ro.sezony_y - 16.0, ro.diely_dole),
            Zona::Tvorcovia => (ro.tvorcovia_nadpis - nad, ro.tvorcovia_y + ro.tvorcovia_h + 12.0),
            Zona::Herci => (ro.herci_nadpis - nad, ro.herci_dole),
            Zona::Verzie => {
                let i = self.verzia_kurzor / 2;
                let y = ro.verzie_y + i as f32 * (ro.verzia_h + self.stupnica.rozmer(16.0));
                let hore = if i == 0 { ro.verzie_nadpis - nad } else { y - 16.0 };
                (hore, y + ro.verzia_h + 12.0)
            }
        };
        // H238: sezóny a diely seriálu majú miesto na stránke aj kým nie sú načítané – tlačidlá nie sú posledné
        let je = |q: Zona| self.pocet(q) > 0 || (self.je_serial() && matches!(q, Zona::Sezony | Zona::Diely));
        let posledna = self.poradie_zon().iter().rev().find(|&&q| je(q)) == Some(&z);
        // H238: posledná zóna ukáže koniec obsahu (bez dolného okraja rozloženia – stránka na jednu obrazovku sa
        // neposunie o pár bodov)
        let dole = if posledna { dole.max(self.spodok_stranky()) } else { dole };
        (dole - dno).max(0.0).min((hore - self.stupnica.okraj_y()).max(0.0))
    }

    // ------------------------------------------------------------------------------------- polohy

    fn sirka_tabu(&self) -> f32 {
        self.stupnica.rozmer(220.0)
    }

    fn medzera(&self) -> f32 {
        self.stupnica.rozmer(24.0)
    }

    fn krok_tabov(&self) -> f32 {
        self.sirka_tabu() + self.stupnica.rozmer(16.0)
    }

    fn krok_dielov(&self) -> f32 {
        self.roz.karta_w + self.medzera()
    }

    fn krok_hercov(&self) -> f32 {
        self.roz.herec_w + self.medzera()
    }

    /// Tlačidlo hlavnej časti `i` na obrazovke.
    fn tlacidlo_obd(&self, i: usize) -> Obdlznik {
        let o = self.roz.tlacidla[i];
        Obdlznik::novy(o.x, o.y - self.posun_y, o.w, o.h)
    }

    /// Záložka sezóny `i` na obrazovke.
    fn tab(&self, i: usize) -> Obdlznik {
        let g = self.stupnica.rozmer(16.0);
        let x = self.stupnica.okraj_x() + i as f32 * (self.sirka_tabu() + g) - self.posun_tabov;
        Obdlznik::novy(x, self.roz.sezony_y - self.posun_y, self.sirka_tabu(), self.roz.sezony_h)
    }

    /// Karta dielu `c` na obrazovke.
    fn karta(&self, c: usize) -> Obdlznik {
        let ro = &self.roz;
        let x = self.stupnica.okraj_x() + c as f32 * self.krok_dielov() - self.posun_dielov;
        Obdlznik::novy(x, ro.karty_y - self.posun_y, ro.karta_w, ro.karta_h)
    }

    /// Stĺpec tvorcu `i` na obrazovke.
    fn tvorca_obd(&self, i: usize) -> Obdlznik {
        let ro = &self.roz;
        let x = ro.tvorcovia_x + i as f32 * (ro.tvorca_w + self.medzera());
        Obdlznik::novy(x, ro.tvorcovia_y - self.posun_y, ro.tvorca_w, ro.tvorcovia_h)
    }

    /// Fotka herca `i` na obrazovke.
    fn herec_obd(&self, i: usize) -> Obdlznik {
        let ro = &self.roz;
        let x = self.stupnica.okraj_x() + i as f32 * self.krok_hercov() - self.posun_hercov;
        Obdlznik::novy(x, ro.herci_y - self.posun_y, ro.herec_w, ro.herec_h)
    }

    /// Panel verzie `i` na obrazovke.
    fn panel_verzie(&self, i: usize) -> Obdlznik {
        let ro = &self.roz;
        let y = ro.verzie_y + i as f32 * (ro.verzia_h + self.stupnica.rozmer(16.0)) - self.posun_y;
        Obdlznik::novy(self.stupnica.okraj_x(), y, W - 2.0 * self.stupnica.okraj_x(), ro.verzia_h)
    }

    /// Tlačidlo `b` (0 = Prehrať, 1 = Stopy) v paneli verzie `i`.
    fn tlacidlo_verzie(&self, i: usize, b: usize) -> Obdlznik {
        let p = self.panel_verzie(i);
        let r = |v: f32| self.stupnica.rozmer(v);
        let h = (self.rezy_verzii().0.velkost + r(32.0)).max(NAJMENSIE_TLACIDLO);
        let [w0, w1] = self.roz.verzia_tl;
        let x1 = p.x + p.w - r(20.0) - w1;
        let x0 = x1 - r(16.0) - w0;
        let y = p.y + (p.h - h) / 2.0;
        if b == 0 { Obdlznik::novy(x0, y, w0, h) } else { Obdlznik::novy(x1, y, w1, h) }
    }

    /// Zameraný prvok (tlačidlo, záložka, karta, stĺpec, fotka, tlačidlo verzie) – pre skúšky, myš a hostiteľa.
    pub fn zamerany_prvok(&self) -> Option<Obdlznik> {
        Some(match self.zameranie()? {
            (Zona::Tlacidla, i) => self.tlacidlo_obd(i),
            (Zona::Sezony, i) => self.tab(i),
            (Zona::Diely, c) => self.karta(c),
            (Zona::Tvorcovia, i) => self.tvorca_obd(i),
            (Zona::Herci, i) => self.herec_obd(i),
            (Zona::Verzie, i) => self.tlacidlo_verzie(i / 2, i % 2),
        })
    }

    /// Posun radu, aby bol prvok `i` (šírky `w`, krok `krok`) celý v bezpečnej ploche.
    fn posun_radu(&self, posun: f32, i: usize, w: f32, krok: f32) -> f32 {
        let sirka = W - 2.0 * self.stupnica.okraj_x();
        let x = i as f32 * krok;
        if x < posun {
            x
        } else if x + w > posun + sirka {
            let vidno = ((sirka + krok - w) / krok).floor().max(1.0);
            (i as f32 + 1.0 - vidno).max(0.0) * krok
        } else {
            posun
        }
    }

    /// Pás zóny na obrazovke (celá šírka, s miestom pre zväčšenie a rámik).
    fn pas(&self, z: Zona) -> Obdlznik {
        let ro = &self.roz;
        let (y0, y1) = match z {
            Zona::Tlacidla => (
                ro.tlacidla_y - 32.0,
                ro.napoveda.map_or(ro.tlacidla_dole, |n| spodok(n, self.stupnica.popis)) + 32.0,
            ),
            Zona::Sezony | Zona::Diely => (ro.sezony_y - 32.0, ro.diely_dole + 32.0),
            Zona::Tvorcovia => (ro.tvorcovia_y - 32.0, ro.tvorcovia_y + ro.tvorcovia_h + 32.0),
            Zona::Herci => (ro.herci_y - ro.herec_h * 0.05 - 40.0, ro.herci_dole + 32.0),
            Zona::Verzie => (ro.verzie_y - 32.0, ro.verzie_dole + 32.0),
        };
        Obdlznik::novy(0.0, y0 - self.posun_y, W, y1 - y0)
    }

    fn cela() -> AkciaS3 {
        AkciaS3::Prekresli(Obdlznik::novy(0.0, 0.0, W, H))
    }

    // ------------------------------------------------------------------------------------- udalosti

    /// Odozva na udalosť.
    /// **H190:** titul je v Obľúbených (tlačidlo Obľúbené – skúšky).
    pub fn oblubene(&self) -> bool {
        self.detail.suhrn.pouzivatel.oblubene
    }

    /// **H190 D1:** stav Obľúbených titulu `id` sa zmenil inde (Ponuka na karte, potvrdil server) – tlačidlo
    /// Obľúbené ukáže nový stav. Vráti, či sa zmenil (hostiteľ prekreslí, ak je detail na obrazovke).
    pub fn nastav_oblubene(&mut self, id: &str, oblubene: bool) -> bool {
        let u = &mut self.detail.suhrn.pouzivatel;
        if self.detail.suhrn.id != id || u.oblubene == oblubene {
            return false;
        }
        u.oblubene = oblubene;
        self.verzia = crate::domov::nova_verzia();
        true
    }

    /// **H194:** stav okrúhleho tlačidla (Obľúbené, Chcem vidieť) titulu `id` nastavený zvonka – server označenie
    /// odmietol a stav ukázaný hneď sa vracia. Pozreté nie (mení aj tlačidlá). Vráti, či sa zmenil.
    pub fn nastav_oznacenie(&mut self, id: &str, co: Oznacenie, z: bool) -> bool {
        let u = &mut self.detail.suhrn.pouzivatel;
        let pole = match co {
            Oznacenie::Oblubene => &mut u.oblubene,
            Oznacenie::ChcemVidiet => &mut u.na_neskor,
            Oznacenie::Pozrete => return false,
        };
        if self.detail.suhrn.id != id || *pole == z {
            return false;
        }
        *pole = z;
        self.verzia = crate::domov::nova_verzia();
        true
    }

    /// **H194:** titul je v Chcem vidieť (skúšky).
    pub fn chcem_vidiet(&self) -> bool {
        self.detail.suhrn.pouzivatel.na_neskor
    }

    pub fn udalost(&mut self, u: UdalostDetailuS3) -> AkciaS3 {
        self.verzia = crate::domov::nova_verzia();
        match u {
            UdalostDetailuS3::Udaje(d) => {
                if *d == *self.detail {
                    return AkciaS3::Nic;
                }
                if d.suhrn.id != self.detail.suhrn.id {
                    *self = DetailS3::novy(*d, self.plna);
                } else {
                    let zamerany = self.druhy.get(self.tlacidlo).copied();
                    self.detail = d;
                    // H207: zmeny zoznamov ukázané hneď platia, kým ich hostiteľ nepotvrdí
                    for (z, v) in self.cakajuce_zoznamy.clone() {
                        self.nastav_v_zozname(&z, v);
                    }
                    self.rozloz();
                    // zameranie ostane na tom istom tlačidle (Pozreté po prehratí a pod.)
                    if let Some(i) = zamerany.and_then(|z| self.druhy.iter().position(|d| *d == z)) {
                        self.tlacidlo = i;
                    }
                    self.tlacidlo = self.tlacidlo.min(self.druhy.len().saturating_sub(1));
                    self.posun_y = self.posun_y_pre(self.zona);
                }
                Self::cela()
            }
            UdalostDetailuS3::Deti(rodic, mut deti) => self.deti(rodic, &mut deti),
            UdalostDetailuS3::Obrazok(id, p) => self.obrazok(id, p),
            UdalostDetailuS3::Kluc(k) => {
                if self.okno != OknoDetailu::Ziadne {
                    return self.kluc_okna(k);
                }
                // H209 d3: hlásenie pod tlačidlami (zmena zoznamu zlyhala po zatvorení okna) do ďalšieho klávesu
                let hlasenie = self.hlasenie_okna.take().is_some();
                match self.kluc(k) {
                    AkciaS3::Nic if hlasenie => AkciaS3::Prekresli(self.pas(Zona::Tlacidla)),
                    a => a,
                }
            }
            UdalostDetailuS3::Mys(m) => self.mys(m),
            // H309: tlačidlo Prehrať vždy zareaguje – okno s dôvodom a ponukou inej verzie (FHD)
            UdalostDetailuS3::Nehratelne { titul, dovod, nahrada } => {
                if titul != self.detail.suhrn.id {
                    return AkciaS3::Nic;
                }
                let n = nahrada.and_then(|id| self.detail.verzie.iter().position(|v| v.id == id));
                self.nehratelne = Some((dovod, n));
                self.okno = OknoDetailu::Nehratelne(0);
                Self::cela()
            }
            // H325: po stlačení Prehrať hneď okno „Pripravujem film…“ – server môže odpovedať aj desiatky sekúnd
            UdalostDetailuS3::Pripravuje { titul, ano } => {
                if titul != self.detail.suhrn.id {
                    return AkciaS3::Nic;
                }
                match (ano, self.okno) {
                    (true, OknoDetailu::Ziadne) => self.okno = OknoDetailu::Pripravuje,
                    (false, OknoDetailu::Pripravuje) => self.okno = OknoDetailu::Ziadne,
                    _ => return AkciaS3::Nic,
                }
                Self::cela()
            }
            UdalostDetailuS3::Zoznamy { titul, zoznamy } => {
                if titul != self.detail.suhrn.id {
                    return AkciaS3::Nic;
                }
                // H209 d8: kurzor ostane na tom istom zozname (podľa id), aj keď zoznam pribudol či zmizol
                let pred = match (self.okno, &self.zoznamy_okna) {
                    (OknoDetailu::Zoznamy(c), Some(z)) => match self.riadky_okna().get(c) {
                        Some(RiadokOkna::Zoznam(i)) => z.get(*i).map(|x| (x.druh, x.id.clone())),
                        _ => None,
                    },
                    _ => None,
                };
                // chyba pri obnove už ukázaných zoznamov: zoznamy ostanú (stav ✓ je z detailu titulu)
                match zoznamy {
                    Some(z) => {
                        self.zoznamy_okna = Some(z);
                        self.zoznamy_chyba = false;
                    }
                    None => self.zoznamy_chyba = self.zoznamy_okna.is_none(),
                }
                if let OknoDetailu::Zoznamy(c) = self.okno {
                    let n = self.riadky_okna().len();
                    let c = pred
                        .and_then(|(d, id)| {
                            self.zoznamy_okna.as_ref()?.iter().position(|x| x.druh == d && x.id == id)
                        })
                        .unwrap_or(c);
                    self.okno = OknoDetailu::Zoznamy(c.min(n.saturating_sub(1)));
                    self.uprav_posun_okna();
                    return Self::cela();
                }
                AkciaS3::Nic
            }
            UdalostDetailuS3::VZozname { titul, zoznam, pridane, ok } => {
                if titul != self.detail.suhrn.id {
                    return AkciaS3::Nic;
                }
                // prvé čakajúce pre zoznam je vybavené (poradie príkazov = poradie odpovedí)
                if let Some(i) = self.cakajuce_zoznamy.iter().position(|(z, v)| *z == zoznam && *v == pridane)
                {
                    self.cakajuce_zoznamy.remove(i);
                }
                // H209 D1: stav potvrdený serverom – úspech ho prepíše, chyba ho nechá (nie `!pridane`)
                let potvrdeny = match self.potvrdene_zoznamy.iter_mut().find(|(z, _)| *z == zoznam) {
                    Some(x) => {
                        if ok {
                            x.1 = pridane;
                        }
                        x.1
                    }
                    None => {
                        let v = if ok { pridane } else { !pridane };
                        self.potvrdene_zoznamy.push((zoznam.clone(), v));
                        v
                    }
                };
                // ďalšia čakajúca zmena toho istého zoznamu (rýchle OK, OK) má prednosť
                let novy =
                    self.cakajuce_zoznamy.iter().rev().find(|(z, _)| *z == zoznam).map_or(potvrdeny, |x| x.1);
                if !self.cakajuce_zoznamy.iter().any(|(z, _)| *z == zoznam) {
                    self.potvrdene_zoznamy.retain(|(z, _)| *z != zoznam);
                }
                self.nastav_v_zozname(&zoznam, novy);
                if !ok {
                    // H209 d3: aj po zatvorení okna – pod tlačidlami do ďalšieho klávesu
                    self.hlasenie_okna = Some("s3.oznacenie.chyba");
                }
                if self.okno == OknoDetailu::Ziadne && ok {
                    return AkciaS3::Nic;
                }
                Self::cela()
            }
        }
    }

    /// **H207:** titul je v zozname `zoznam` (vlastný zoznam – `user_data.lists`).
    pub fn v_zozname(&self, zoznam: &str) -> bool {
        self.detail.suhrn.pouzivatel.zoznamy.iter().any(|z| z == zoznam)
    }

    /// **H207:** nastaví, či je titul vo vlastnom zozname `zoznam` (len stav na obrazovke).
    fn nastav_v_zozname(&mut self, zoznam: &str, v: bool) {
        let z = &mut self.detail.suhrn.pouzivatel.zoznamy;
        match (z.iter().position(|x| x == zoznam), v) {
            (None, true) => z.push(zoznam.to_string()),
            (Some(i), false) => {
                z.remove(i);
            }
            _ => {}
        }
    }

    /// **H207:** je titul v zozname okna (Obľúbené a Chcem vidieť podľa ich tlačidiel).
    fn v_zozname_okna(&self, z: &ZoznamOkna) -> bool {
        let u = &self.detail.suhrn.pouzivatel;
        match z.druh {
            super::zoznamy::DruhZoznamu::Oblubene => u.oblubene,
            super::zoznamy::DruhZoznamu::ChcemVidiet => u.na_neskor,
            super::zoznamy::DruhZoznamu::Vlastny => self.v_zozname(&z.id),
        }
    }

    /// **H207:** riadky okna Pridať do zoznamu: zoznamy a „+ Nový zoznam“; kým neprišli, nič; chyba = Skúsiť znova.
    fn riadky_okna(&self) -> Vec<RiadokOkna> {
        if self.zoznamy_chyba {
            return vec![RiadokOkna::Znova];
        }
        match &self.zoznamy_okna {
            None => Vec::new(),
            Some(z) => (0..z.len()).map(RiadokOkna::Zoznam).chain([RiadokOkna::Novy]).collect(),
        }
    }

    /// **H207:** zoznamy okna Pridať do zoznamu (skúšky): (meno, titul v ňom).
    pub fn zoznamy_okna(&self) -> Option<Vec<(String, bool)>> {
        let z = self.zoznamy_okna.as_ref()?;
        Some(z.iter().map(|x| (x.meno.clone(), self.v_zozname_okna(x))).collect())
    }

    /// **H207:** hlásenie v okne Pridať do zoznamu (skúšky).
    pub fn hlasenie_okna(&self) -> Option<&'static str> {
        self.hlasenie_okna
    }

    /// **H207:** hostiteľ ukáže hlásenie v otvorenom okne Pridať do zoznamu (server odmietol Obľúbené či Chcem
    /// vidieť prepnuté v okne) – do ďalšieho klávesu. Vráti, či je okno otvorené (prekresliť).
    pub fn ukaz_hlasenie_okna(&mut self, kluc: &'static str) -> bool {
        if !matches!(self.okno, OknoDetailu::Zoznamy(_)) {
            return false;
        }
        self.verzia = crate::domov::nova_verzia();
        self.hlasenie_okna = Some(kluc);
        true
    }

    /// **A247 (vlastník 12. 12. 11:41: prázdne náhľady dielov seriálu):** kľúč spoločného záložného obrázka dielov
    /// bez vlastného záberu aj pozadia – obrázok seriálu sa stiahne a dekóduje raz, nie pre každý diel (chlad).
    fn kluc_zalohy_dielov(&self) -> String {
        format!("{}#diel-bez-obrazka", self.detail.suhrn.id)
    }

    /// **A247:** adresy obrázka seriálu pre kartu dielu v poradí skúšania – pozadie na šírku (karta dielu je na
    /// šírku), potom plagát; prázdne a opakované vynechané.
    fn odkazy_serialu(&self) -> Vec<String> {
        let o = &self.detail.suhrn.obrazky;
        let mut v: Vec<String> = Vec::new();
        for a in [o.pozadie.as_ref(), o.zaber.as_ref(), o.plagat.as_ref()].into_iter().flatten() {
            if !a.trim().is_empty() && !v.contains(a) {
                v.push(a.clone());
            }
        }
        v
    }

    /// **A247:** diel nemá vlastný obrázok (záber ani pozadie) – karta ukáže spoločný obrázok seriálu.
    fn diel_bez_obrazka(d: &SuhrnPolozky) -> bool {
        let prazdne = |a: &Option<String>| a.as_deref().is_none_or(|a| a.trim().is_empty());
        prazdne(&d.obrazky.zaber) && prazdne(&d.obrazky.pozadie)
    }

    fn obrazok(&mut self, id: String, p: Plagat) -> AkciaS3 {
        if id == self.kluc_zalohy_dielov() {
            let p = if self.detail.suhrn.zamknute { rozmaz(&p) } else { p };
            self.obrazky.insert(id, p);
            return AkciaS3::Prekresli(self.pas(Zona::Diely));
        }
        let s = &self.detail.suhrn;
        let zamknute = s.zamknute;
        if id == s.id {
            self.pozadie = Some(if zamknute { rozmaz(&p) } else { p });
            self.verzia_pozadia += 1;
            return Self::cela();
        }
        if id == format!("{}#plagat", s.id) {
            let v = vyrez(&p, 2.0, 3.0);
            self.plagat = Some(if zamknute { rozmaz(&v) } else { v });
            let o = self.roz.plagat;
            return AkciaS3::Prekresli(Obdlznik::novy(
                o.x - 40.0,
                o.y - self.posun_y - 40.0,
                o.w + 80.0,
                o.h + 80.0,
            ));
        }
        if let Some(i) = id.strip_prefix(&format!("{}#herec#", s.id)).and_then(|i| i.parse::<usize>().ok()) {
            if i >= self.detail.herci.len() {
                return AkciaS3::Nic;
            }
            self.obrazky.insert(id, vyrez(&p, 2.0, 3.0));
            return AkciaS3::Prekresli(self.pas(Zona::Herci));
        }
        let Some(zamknute) = self.najdi_diel(&id).map(|d| d.zamknute) else { return AkciaS3::Nic };
        // H253 (vlastník 12. 12.: diel stále bez obrázka): adresa záberu vrátila prázdny (sivý) obrázok – karta ukáže
        // spoločný obrázok seriálu (hostiteľ si ho vypýta – [`Self::znova_ziadosti`])
        if self.je_serial() && super::je_prazdny(&p) {
            self.obrazky.remove(&id);
            self.prazdne_diely.insert(id.clone());
            self.znova_ziadosti = true;
            return AkciaS3::Prekresli(self.pas(Zona::Diely));
        }
        self.obrazky.insert(id.clone(), if zamknute { rozmaz(&p) } else { p });
        match self.diely_sezony().iter().position(|d| d.id == id) {
            Some(_) => AkciaS3::Prekresli(self.pas(Zona::Diely)),
            None => AkciaS3::Nic,
        }
    }

    fn deti(&mut self, rodic: String, deti: &mut Vec<SuhrnPolozky>) -> AkciaS3 {
        // Kinovňa – Predchádzajúca epizóda (C): náhľad dielu dostáva len deti, ktoré si vypýtal pri hľadaní
        if !self.je_serial() {
            let serial = self.detail.suhrn.serial_id.clone();
            let Some(h) = self.predosly.as_mut() else { return AkciaS3::Nic };
            if serial.as_deref() == Some(rodic.as_str()) {
                h.sezony = Some(std::mem::take(deti));
            } else if h.sezony.as_ref().is_some_and(|z| z.iter().any(|x| x.id == rodic)) {
                h.diely.insert(rodic, std::mem::take(deti));
            } else {
                return AkciaS3::Nic;
            }
            return self.po_detoch_predosleho();
        }
        if rodic == self.detail.suhrn.id {
            if !self.je_serial() {
                return AkciaS3::Nic;
            }
            // sezóny: 1, 2, … a špeciály (0) na koniec
            deti.sort_by_key(|s| match s.cislo_sezony {
                Some(0) => (1, 0),
                Some(n) => (0, n),
                None => (2, 0),
            });
            let zvolena = self.sezony.as_ref().and_then(|s| s.get(self.sezona)).map(|s| s.id.clone());
            self.sezona = zvolena
                .and_then(|id| deti.iter().position(|s| s.id == id))
                .or_else(|| deti.iter().position(|s| s.pouzivatel.nepozretych.is_some_and(|n| n > 0)))
                .unwrap_or(0);
            self.sezony = Some(std::mem::take(deti));
            self.posun_tabov = self.posun_radu(0.0, self.sezona, self.sirka_tabu(), self.krok_tabov());
            return Self::cela();
        }
        let je_sezona = self.sezony.as_ref().is_some_and(|s| s.iter().any(|s| s.id == rodic));
        if !je_sezona {
            return AkciaS3::Nic;
        }
        deti.sort_by_key(|d| (d.cislo_dielu.unwrap_or(u32::MAX), d.nazov.clone()));
        self.diely.insert(rodic, std::mem::take(deti));
        // tlačidlo seriálu môže teraz poznať diel (Pokračovať S2 · D3)
        Self::cela()
    }

    /// Ďalšia (`dole`) alebo predošlá zóna s obsahom.
    fn susedna_zona(&self, z: Zona, dole: bool) -> Option<Zona> {
        let poradie = self.poradie_zon();
        let i = poradie.iter().position(|q| *q == z)?;
        if dole {
            poradie[i + 1..].iter().copied().find(|q| self.pocet(*q) > 0)
        } else {
            poradie[..i].iter().rev().copied().find(|q| self.pocet(*q) > 0)
        }
    }

    /// Poradie zón zhora nadol – s verziami (film, diel) sú herci pod verziami (13. 12.).
    fn poradie_zon(&self) -> [Zona; 6] {
        if self.ma_verzie() { PORADIE_ZON_VERZIE_HORE } else { PORADIE_ZON }
    }

    /// Tlačidlo v susednom riadku tlačidiel (zalomené) najbližšie vodorovne.
    fn tlacidlo_v_riadku(&self, i: usize, dole: bool) -> Option<usize> {
        let t = &self.roz.tlacidla;
        let o = t[i];
        let cx = o.x + o.w / 2.0;
        let y = t
            .iter()
            .map(|q| q.y)
            .filter(|&y| if dole { y > o.y + 1.0 } else { y < o.y - 1.0 })
            .fold(None, |a: Option<f32>, y| Some(a.map_or(y, |a| if dole { a.min(y) } else { a.max(y) })))?;
        t.iter()
            .enumerate()
            .filter(|(_, q)| (q.y - y).abs() < 1.0)
            .min_by(|a, b| {
                let da = (a.1.x + a.1.w / 2.0 - cx).abs();
                let db = (b.1.x + b.1.w / 2.0 - cx).abs();
                da.total_cmp(&db)
            })
            .map(|(j, _)| j)
    }

    fn kluc(&mut self, k: Kluc) -> AkciaS3 {
        let Some((zona, i)) = self.zameranie() else {
            return if k == Kluc::Spat { AkciaS3::Zavriet } else { AkciaS3::Nic };
        };
        let vodorovne = |i: usize, n: usize, k: Kluc| -> Option<usize> {
            if k == Kluc::Vlavo { i.checked_sub(1) } else { Some(i + 1).filter(|&x| x < n) }
        };
        match (zona, k) {
            (Zona::Tlacidla, Kluc::Spat) => AkciaS3::Zavriet,
            (_, Kluc::Spat) => self.do_zony(Zona::Tlacidla).unwrap_or(AkciaS3::Zavriet),
            (Zona::Tlacidla, Kluc::Vlavo | Kluc::Vpravo) => match vodorovne(i, self.druhy.len(), k) {
                Some(x) => {
                    self.tlacidlo = x;
                    AkciaS3::Prekresli(self.pas(Zona::Tlacidla))
                }
                None => AkciaS3::Nic,
            },
            (Zona::Tlacidla, Kluc::Ok) => self.stlac_tlacidlo(i),
            (Zona::Tlacidla, Kluc::Dole) => match self.tlacidlo_v_riadku(i, true) {
                Some(x) => {
                    self.tlacidlo = x;
                    AkciaS3::Prekresli(self.pas(Zona::Tlacidla))
                }
                None => self.do_susednej(Zona::Tlacidla, true),
            },
            (Zona::Tlacidla, Kluc::Hore) => match self.tlacidlo_v_riadku(i, false) {
                Some(x) => {
                    self.tlacidlo = x;
                    AkciaS3::Prekresli(self.pas(Zona::Tlacidla))
                }
                None => AkciaS3::Nic,
            },
            (Zona::Sezony, Kluc::Ok) => self.do_zony(Zona::Diely).unwrap_or(AkciaS3::Nic),
            (Zona::Sezony, Kluc::Vlavo | Kluc::Vpravo) => {
                let Some(x) = vodorovne(i, self.pocet(Zona::Sezony), k) else { return AkciaS3::Nic };
                self.sezona = x;
                self.diel = 0;
                self.posun_dielov = 0.0;
                self.posun_tabov = self.posun_radu(self.posun_tabov, x, self.sirka_tabu(), self.krok_tabov());
                AkciaS3::Prekresli(self.pas(Zona::Sezony))
            }
            (Zona::Diely, Kluc::Vlavo | Kluc::Vpravo) => {
                let Some(x) = vodorovne(i, self.pocet(Zona::Diely), k) else { return AkciaS3::Nic };
                self.diel = x;
                self.posun_dielov =
                    self.posun_radu(self.posun_dielov, x, self.roz.karta_w, self.krok_dielov());
                AkciaS3::Prekresli(self.pas(Zona::Diely))
            }
            // H41: v rade dielov o stranu (CH±, Page Up / Page Down – karty na obrazovke) a prvý / posledný diel
            // (Home / End) – `tv::zoznam`
            (Zona::Diely, k) if crate::zoznam::je_presun(k) => {
                let n = self.diely_sezony().len();
                let (w, krok) = (self.roz.karta_w, self.krok_dielov());
                let vidno = ((W - 2.0 * self.stupnica.okraj_x() + krok - w) / krok).floor().max(1.0) as usize;
                let Some(x) = crate::zoznam::presun(k, i, n, vidno).filter(|&x| x != i) else {
                    return AkciaS3::Nic;
                };
                self.diel = x;
                self.posun_dielov = self.posun_radu(self.posun_dielov, x, w, krok);
                AkciaS3::Prekresli(self.pas(Zona::Diely))
            }
            // H41 aj v rade hercov
            (Zona::Herci, k) if crate::zoznam::je_presun(k) => {
                let n = self.pocet(Zona::Herci);
                let (w, krok) = (self.roz.herec_w, self.krok_hercov());
                let vidno = ((W - 2.0 * self.stupnica.okraj_x() + krok - w) / krok).floor().max(1.0) as usize;
                let Some(x) = crate::zoznam::presun(k, i, n, vidno).filter(|&x| x != i) else {
                    return AkciaS3::Nic;
                };
                self.herec = x;
                self.posun_hercov = self.posun_radu(self.posun_hercov, x, w, krok);
                AkciaS3::Prekresli(self.pas(Zona::Herci))
            }
            (Zona::Diely, Kluc::Ok) => {
                let d = &self.diely_sezony()[i];
                if d.dostupne {
                    AkciaS3::Prehraj { id: d.id.clone(), od_zaciatku: false }
                } else {
                    AkciaS3::Nic
                }
            }
            (Zona::Tvorcovia, Kluc::Vlavo | Kluc::Vpravo) => {
                let Some(x) = vodorovne(i, self.pocet(Zona::Tvorcovia), k) else { return AkciaS3::Nic };
                self.tvorca = x;
                AkciaS3::Prekresli(self.pas(Zona::Tvorcovia))
            }
            (Zona::Herci, Kluc::Vlavo | Kluc::Vpravo) => {
                let Some(x) = vodorovne(i, self.pocet(Zona::Herci), k) else { return AkciaS3::Nic };
                self.herec = x;
                self.posun_hercov =
                    self.posun_radu(self.posun_hercov, x, self.roz.herec_w, self.krok_hercov());
                AkciaS3::Prekresli(self.pas(Zona::Herci))
            }
            (Zona::Verzie, Kluc::Vlavo | Kluc::Vpravo) => {
                let b = i % 2;
                let nove = if k == Kluc::Vlavo { b.checked_sub(1) } else { Some(b + 1).filter(|&x| x < 2) };
                let Some(nb) = nove else { return AkciaS3::Nic };
                self.verzia_kurzor = i - b + nb;
                AkciaS3::Prekresli(self.pas(Zona::Verzie))
            }
            (Zona::Verzie, Kluc::Dole) if i / 2 + 1 < self.detail.verzie.len() => self.verzia_na(i + 2),
            (Zona::Verzie, Kluc::Hore) if i >= 2 => self.verzia_na(i - 2),
            (Zona::Verzie, Kluc::Ok) => {
                let vi = i / 2;
                let v = &self.detail.verzie[vi];
                if v.stav != StavVerzie::VPoriadku {
                    return AkciaS3::Nic;
                }
                if i % 2 == 0 {
                    let id = self.detail.suhrn.id.clone();
                    self.prehraj(&id, false, Some(vi))
                } else {
                    self.okno = OknoDetailu::Stopy { verzia: vi, stlpec: 0, kurzor: 0 };
                    let [zv, _] = self.stopy_verzie(Jazyk::Sk, vi);
                    if zv.is_empty() {
                        self.okno = OknoDetailu::Stopy { verzia: vi, stlpec: 1, kurzor: 0 };
                    }
                    Self::cela()
                }
            }
            (z, Kluc::Dole) => self.do_susednej(z, true),
            (z, Kluc::Hore) => self.do_susednej(z, false),
            _ => AkciaS3::Nic,
        }
    }

    /// Kurzor na tlačidlo verzie `i` (posun stránky, ak treba).
    fn verzia_na(&mut self, i: usize) -> AkciaS3 {
        self.verzia_kurzor = i;
        let p = self.posun_y_pre(Zona::Verzie);
        if p != self.posun_y {
            self.posun_y = p;
            return Self::cela();
        }
        AkciaS3::Prekresli(self.pas(Zona::Verzie))
    }

    fn do_susednej(&mut self, z: Zona, dole: bool) -> AkciaS3 {
        match self.susedna_zona(z, dole) {
            Some(n) => self.do_zony(n).unwrap_or(AkciaS3::Nic),
            None => AkciaS3::Nic,
        }
    }

    /// OK na tlačidle hlavnej časti.
    fn stlac_tlacidlo(&mut self, i: usize) -> AkciaS3 {
        let s = self.detail.suhrn.clone();
        match self.druhy[i] {
            DruhTlacidla::Prehrat if self.je_serial() => {
                let ciel = self.detail.dalsia_polozka.clone().unwrap_or_else(|| s.id.clone());
                AkciaS3::Prehraj { id: ciel, od_zaciatku: false }
            }
            DruhTlacidla::Prehrat => self.prehraj(&s.id, false, self.volba_prehratia()),
            DruhTlacidla::OdZaciatku => self.prehraj(&s.id, true, self.volba_prehratia()),
            DruhTlacidla::Verzia => {
                self.okno = OknoDetailu::Verzia(self.zvolena_verzia.map_or(0, |v| v + 1));
                Self::cela()
            }
            d @ (DruhTlacidla::Pozrete | DruhTlacidla::Oblubene | DruhTlacidla::ChcemVidiet) => {
                let u = &mut self.detail.suhrn.pouzivatel;
                let (co, pole) = match d {
                    DruhTlacidla::Pozrete => (Oznacenie::Pozrete, &mut u.pozrete),
                    DruhTlacidla::Oblubene => (Oznacenie::Oblubene, &mut u.oblubene),
                    _ => (Oznacenie::ChcemVidiet, &mut u.na_neskor),
                };
                // hneď ukázať nový stav; server ho potvrdí novými údajmi (UdalostDetailuS3::Udaje)
                *pole = !*pole;
                let zapnut = *pole;
                if co == Oznacenie::Pozrete {
                    // pozreté mení aj Pokračovať / Od začiatku
                    let zamerany = self.druhy[i];
                    self.rozloz();
                    self.tlacidlo = self.druhy.iter().position(|d| *d == zamerany).unwrap_or(0);
                    return AkciaS3::Oznac { id: s.id, co, zapnut };
                }
                AkciaS3::Oznac { id: s.id, co, zapnut }
            }
            // Kinovňa – epizódy (C): seriál o úroveň vyššie (nový detail nad týmto – Späť sa vráti na diel)
            DruhTlacidla::Serial => s.serial_id.map_or(AkciaS3::Nic, AkciaS3::Otvor),
            // Kinovňa – epizódy (C): predošlý diel z detí seriálu; čo chýba, vypýta hostiteľ (potrebne_deti) a
            // náhľad predošlého dielu sa otvorí, keď prídu ([`Self::po_detoch_predosleho`]); opakované stlačenie po
            // chybe siete vypýta chýbajúce deti znova
            DruhTlacidla::Predosly => {
                let h = self.predosly.get_or_insert_with(HladaniePredosleho::default);
                h.hladam = true;
                if let Predosly::Treba(id) = self.najdi_predosly() {
                    self.ziadane_deti.remove(&id);
                }
                self.po_detoch_predosleho()
            }
            // H207: okno so zoznamami používateľa – zoznamy (aj obnovu) dá hostiteľ; doterajšie ostanú do odpovede
            DruhTlacidla::DoZoznamu => {
                self.okno = OknoDetailu::Zoznamy(0);
                self.prvy_v_okne = 0;
                self.hlasenie_okna = None;
                self.zoznamy_chyba = false;
                AkciaS3::DoZoznamu(s.id)
            }
        }
    }

    /// **H207:** OK na riadku `c` okna Pridať do zoznamu – ✓ prepne hneď, server na pozadí (ako ★ – H194).
    fn ok_v_okne(&mut self, c: usize) -> AkciaS3 {
        let id = self.detail.suhrn.id.clone();
        match self.riadky_okna().get(c).copied() {
            None => AkciaS3::Nic,
            Some(RiadokOkna::Znova) => {
                self.zoznamy_chyba = false;
                self.zoznamy_okna = None;
                AkciaS3::DoZoznamu(id)
            }
            Some(RiadokOkna::Novy) => AkciaS3::NovyZoznamPreTitul(id),
            Some(RiadokOkna::Zoznam(i)) => {
                let Some(z) = self.zoznamy_okna.as_ref().and_then(|z| z.get(i)).cloned() else {
                    return AkciaS3::Nic;
                };
                let zapnut = !self.v_zozname_okna(&z);
                let u = &mut self.detail.suhrn.pouzivatel;
                match z.druh {
                    super::zoznamy::DruhZoznamu::Oblubene => {
                        u.oblubene = zapnut;
                        AkciaS3::Oznac { id, co: Oznacenie::Oblubene, zapnut }
                    }
                    super::zoznamy::DruhZoznamu::ChcemVidiet => {
                        u.na_neskor = zapnut;
                        AkciaS3::Oznac { id, co: Oznacenie::ChcemVidiet, zapnut }
                    }
                    super::zoznamy::DruhZoznamu::Vlastny => {
                        // H209 D1: stav pred prvou čakajúcou zmenou je potvrdený serverom
                        if !self.cakajuce_zoznamy.iter().any(|(x, _)| *x == z.id)
                            && !self.potvrdene_zoznamy.iter().any(|(x, _)| *x == z.id)
                        {
                            self.potvrdene_zoznamy.push((z.id.clone(), !zapnut));
                        }
                        self.nastav_v_zozname(&z.id, zapnut);
                        self.cakajuce_zoznamy.push((z.id.clone(), zapnut));
                        AkciaS3::ZoznamPolozka { zoznam: z.id, id, pridat: zapnut }
                    }
                }
            }
        }
    }

    /// **H207:** prvý riadok okna Pridať do zoznamu tak, aby bol kurzor na obrazovke.
    fn uprav_posun_okna(&mut self) {
        let OknoDetailu::Zoznamy(c) = self.okno else { return };
        let vidno = self.geometria_okna().3.max(1);
        if c < self.prvy_v_okne {
            self.prvy_v_okne = c;
        } else if c >= self.prvy_v_okne + vidno {
            self.prvy_v_okne = c + 1 - vidno;
        }
        let n = self.riadky_okna().len();
        self.prvy_v_okne = self.prvy_v_okne.min(n.saturating_sub(vidno));
    }

    /// **H207:** okno Pridať do zoznamu: (okno, horný okraj prvého riadku, výška riadku s medzerou, riadkov na
    /// obrazovke). Šírka pevná, výška podľa počtu riadkov (najviac po okraje obrazovky).
    fn geometria_okna(&self) -> (Obdlznik, f32, f32, usize) {
        let st = &self.plna;
        let r = |b: f32| st.rozmer(b);
        let p = r(32.0);
        let w = r(760.0).min(W - 2.0 * st.okraj_x());
        // nadpis a návod (hlásenie či chyba servera namiesto návodu – okno neskáče)
        let hlavicka = (orchidea_pismo::HORE - orchidea_pismo::DOLE) * st.nadpis.velkost
            + r(12.0)
            + (orchidea_pismo::HORE - orchidea_pismo::DOLE) * st.popis.velkost
            + r(24.0);
        let rh = self.vyska_volby(false) + r(6.0);
        let najviac = ((H - 2.0 * st.okraj_y() - 2.0 * p - hlavicka + r(6.0)) / rh).floor().max(1.0) as usize;
        let n = self.riadky_okna().len().max(1);
        let vidno = n.min(najviac);
        let h = 2.0 * p + hlavicka + vidno as f32 * rh - r(6.0);
        let o = Obdlznik::novy((W - w) / 2.0, ((H - h) / 2.0).max(st.okraj_y()), w, h);
        (o, o.y + p + hlavicka, rh, vidno)
    }

    /// **H207:** riadok okna pod bodom (myš).
    fn riadok_okna_na(&self, x: f32, y: f32) -> Option<usize> {
        let (o, y0, rh, vidno) = self.geometria_okna();
        let p = self.plna.rozmer(32.0);
        if x < o.x + p || x >= o.x + o.w - p || y < y0 {
            return None;
        }
        let i = ((y - y0) / rh).floor() as usize;
        let c = self.prvy_v_okne + i;
        (i < vidno && c < self.riadky_okna().len()).then_some(c)
    }

    /// Verzia pre Prehrať v hlavnej časti: zvolená, alebo preferovaná so zvolenými stopami.
    fn volba_prehratia(&self) -> Option<usize> {
        if self.zvolena_verzia.is_some() {
            return self.zvolena_verzia;
        }
        let d = &self.detail;
        // H168 (bod 14): stopy zvolené pre automatickú verziu (FHD, HD, nižšia); bez volieb Prehrať bez verzie –
        // automatickú verziu vyberie hostiteľ (KLÍČ) aj pre diely seriálu a Prehrať mimo detailu
        if let Some(a) = verzia_automaticky(d).filter(|a| self.stopy.contains_key(a)) {
            return Some(a);
        }
        let pref = d
            .preferovana_verzia
            .as_ref()
            .and_then(|id| d.verzie.iter().position(|v| &v.id == id))
            .or((!d.verzie.is_empty()).then_some(0))?;
        self.stopy.contains_key(&pref).then_some(pref)
    }

    /// Presun zamerania do zóny `z` (ak v nej niečo je); `None` = nedá sa.
    fn do_zony(&mut self, z: Zona) -> Option<AkciaS3> {
        if self.pocet(z) == 0 {
            return None;
        }
        let stara = self.zona;
        self.zona = z;
        if z == Zona::Verzie {
            self.verzia_kurzor = self.verzia_kurzor.min(self.pocet(z) - 1);
        }
        let posun = self.posun_y_pre(z);
        if posun != self.posun_y {
            self.posun_y = posun;
            return Some(Self::cela());
        }
        Some(AkciaS3::Prekresli(self.pas(stara).spoj(&self.pas(z))))
    }

    /// **H309:** voľby okna Nehrateľné: (text, náhradná verzia) – „Pustiť verziu FHD“ (alebo inú), potom Zavrieť.
    fn volby_nehratelne(&self, j: Jazyk) -> Vec<(String, Option<usize>)> {
        let mut z = Vec::new();
        if let Some((_, Some(i))) = self.nehratelne
            && let Some(v) = self.detail.verzie.get(i)
        {
            let kluc = match self.nehratelne {
                Some(("s3.nehratelne.tv_sdr", _)) => "s3.nehratelne.aj_tak",
                _ if rad_rozlisenia(v) == Some(2) => "s3.nehratelne.fhd",
                _ => "s3.nehratelne.inu",
            };
            z.push((format!("{} – {}", texty::text(j, kluc), self.meno_verzie(j, i, v)), Some(i)));
        }
        z.push((texty::text(j, "s3.nehratelne.zavriet").to_string(), None));
        z
    }

    /// **H309:** dôvod v okne Nehrateľné (kľúč textu), ak je okno otvorené – pre skúšky a hostiteľa.
    pub fn nehratelne(&self) -> Option<&'static str> {
        matches!(self.okno, OknoDetailu::Nehratelne(_)).then_some(self.nehratelne.map(|x| x.0)).flatten()
    }

    /// Kláves v otvorenom okne.
    fn kluc_okna(&mut self, k: Kluc) -> AkciaS3 {
        match self.okno {
            OknoDetailu::Ziadne => AkciaS3::Nic,
            // H325: čakanie na server – Späť okno skryje (žiadosť beží ďalej), iné klávesy nič
            OknoDetailu::Pripravuje => match k {
                Kluc::Spat => {
                    self.okno = OknoDetailu::Ziadne;
                    Self::cela()
                }
                _ => AkciaS3::Nic,
            },
            OknoDetailu::Nehratelne(c) => {
                let volby = self.volby_nehratelne(Jazyk::Sk);
                match k {
                    Kluc::Hore if c > 0 => self.okno = OknoDetailu::Nehratelne(c - 1),
                    Kluc::Dole if c + 1 < volby.len() => self.okno = OknoDetailu::Nehratelne(c + 1),
                    Kluc::Ok => {
                        self.okno = OknoDetailu::Ziadne;
                        if let Some(Some(i)) = volby.get(c).map(|x| x.1) {
                            self.nehratelne = None;
                            let id = self.detail.suhrn.id.clone();
                            return self.prehraj(&id, false, Some(i));
                        }
                        self.nehratelne = None;
                    }
                    Kluc::Spat => {
                        self.okno = OknoDetailu::Ziadne;
                        self.nehratelne = None;
                    }
                    _ => return AkciaS3::Nic,
                }
                Self::cela()
            }
            OknoDetailu::Verzia(c) => {
                let n = self.detail.verzie.len() + 1;
                match k {
                    Kluc::Hore if c > 0 => self.okno = OknoDetailu::Verzia(c - 1),
                    Kluc::Dole if c + 1 < n => self.okno = OknoDetailu::Verzia(c + 1),
                    Kluc::Ok => {
                        self.zvolena_verzia = c.checked_sub(1);
                        self.okno = OknoDetailu::Ziadne;
                        // štítky kvality ukazujú zvolenú verziu
                        let zamerany = self.druhy[self.tlacidlo];
                        self.rozloz();
                        // H168 (vlastník 9. 12., bod 16): po výbere verzie zameranie na Prehrať (aj „Pokračovať“)
                        self.tlacidlo = self
                            .druhy
                            .iter()
                            .position(|d| *d == DruhTlacidla::Prehrat)
                            .or_else(|| self.druhy.iter().position(|d| *d == zamerany))
                            .unwrap_or(0);
                        self.zona = Zona::Tlacidla;
                    }
                    Kluc::Spat => self.okno = OknoDetailu::Ziadne,
                    _ => return AkciaS3::Nic,
                }
                Self::cela()
            }
            OknoDetailu::Stopy { verzia, stlpec, kurzor } => {
                let stopy = self.stopy_verzie(Jazyk::Sk, verzia);
                let n = stopy[stlpec].len();
                match k {
                    Kluc::Hore if kurzor > 0 => {
                        self.okno = OknoDetailu::Stopy { verzia, stlpec, kurzor: kurzor - 1 }
                    }
                    Kluc::Dole if kurzor + 1 < n => {
                        self.okno = OknoDetailu::Stopy { verzia, stlpec, kurzor: kurzor + 1 }
                    }
                    Kluc::Vlavo if stlpec == 1 && !stopy[0].is_empty() => {
                        let kurzor = self.stopy.get(&verzia).and_then(|v| v.0).unwrap_or(0);
                        self.okno = OknoDetailu::Stopy { verzia, stlpec: 0, kurzor }
                    }
                    Kluc::Vpravo if stlpec == 0 => {
                        let kurzor = self.stopy.get(&verzia).and_then(|v| v.1).unwrap_or(0);
                        self.okno = OknoDetailu::Stopy { verzia, stlpec: 1, kurzor }
                    }
                    Kluc::Ok if kurzor < n => {
                        let e = self.stopy.entry(verzia).or_insert((None, None));
                        if stlpec == 0 {
                            e.0 = Some(kurzor);
                        } else {
                            e.1 = Some(kurzor);
                        }
                    }
                    Kluc::Spat => self.okno = OknoDetailu::Ziadne,
                    _ => return AkciaS3::Nic,
                }
                Self::cela()
            }
            // H207: Pridať do zoznamu – šípky, strana a kraj (CH±, Home/End), písmeno skočí na zoznam, OK prepne ✓
            OknoDetailu::Zoznamy(c) => {
                let riadky = self.riadky_okna();
                let n = riadky.len();
                let predtym = self.hlasenie_okna.take();
                let novy = match k {
                    Kluc::Spat => {
                        self.okno = OknoDetailu::Ziadne;
                        return Self::cela();
                    }
                    Kluc::Ok => return self.ok_v_okne(c),
                    Kluc::Hore => c.checked_sub(1),
                    Kluc::Dole => Some(c + 1).filter(|&x| x < n),
                    k if crate::zoznam::je_presun(k) => {
                        crate::zoznam::presun(k, c, n, self.geometria_okna().3)
                    }
                    k if crate::zoznam::je_skok(k) => {
                        let mena: Vec<String> = riadky
                            .iter()
                            .map(|r| match r {
                                RiadokOkna::Zoznam(i) => {
                                    self.zoznamy_okna.as_ref().map(|z| z[*i].meno.clone()).unwrap_or_default()
                                }
                                _ => String::new(),
                            })
                            .collect();
                        crate::zoznam::skok(mena.iter().map(String::as_str), c, k)
                    }
                    _ => None,
                };
                match novy.filter(|&x| x != c) {
                    Some(x) => {
                        self.okno = OknoDetailu::Zoznamy(x);
                        self.uprav_posun_okna();
                        Self::cela()
                    }
                    None if predtym.is_some() => Self::cela(),
                    None => AkciaS3::Nic,
                }
            }
        }
    }

    /// Prvok pod bodom (x, y) na obrazovke: zóna a poradie.
    fn prvok_na(&self, x: f32, y: f32) -> Option<(Zona, usize)> {
        let v = |o: Obdlznik| x >= o.x && x < o.x + o.w && y >= o.y && y < o.y + o.h;
        for z in self.poradie_zon() {
            for i in 0..self.pocet(z) {
                let o = match z {
                    Zona::Tlacidla => self.tlacidlo_obd(i),
                    Zona::Sezony => self.tab(i),
                    Zona::Diely => self.karta(i),
                    Zona::Tvorcovia => self.tvorca_obd(i),
                    Zona::Herci => self.herec_obd(i),
                    Zona::Verzie => self.tlacidlo_verzie(i / 2, i % 2),
                };
                if v(o)
                    && o.x >= self.stupnica.okraj_x() - 1.0
                    && o.x + o.w <= W - self.stupnica.okraj_x() + 1.0
                {
                    return Some((z, i));
                }
            }
        }
        None
    }

    /// Zameria prvok `(z, i)` bez posunu stránky (myš ukazuje na viditeľný prvok).
    fn zameraj(&mut self, z: Zona, i: usize) -> bool {
        if self.zameranie() == Some((z, i)) {
            return false;
        }
        self.zona = z;
        match z {
            Zona::Tlacidla => self.tlacidlo = i,
            Zona::Sezony => self.sezona = i,
            Zona::Diely => self.diel = i,
            Zona::Tvorcovia => self.tvorca = i,
            Zona::Herci => self.herec = i,
            Zona::Verzie => self.verzia_kurzor = i,
        }
        true
    }

    fn mys(&mut self, m: Mys) -> AkciaS3 {
        // H207: Pridať do zoznamu – kurzor nad riadkom = zameranie, klik = OK
        if let OknoDetailu::Zoznamy(c) = self.okno {
            return match m {
                Mys::Pohyb { x, y } => match self.riadok_okna_na(x, y) {
                    Some(i) if i != c => {
                        self.okno = OknoDetailu::Zoznamy(i);
                        Self::cela()
                    }
                    _ => AkciaS3::Nic,
                },
                Mys::Stlacenie { x, y } => match self.riadok_okna_na(x, y) {
                    Some(i) => {
                        self.okno = OknoDetailu::Zoznamy(i);
                        match self.ok_v_okne(i) {
                            AkciaS3::Nic => Self::cela(),
                            a => a,
                        }
                    }
                    None => AkciaS3::Nic,
                },
                Mys::Koliesko { riadky } if riadky != 0 => {
                    self.kluc_okna(if riadky > 0 { Kluc::Dole } else { Kluc::Hore })
                }
                _ => AkciaS3::Nic,
            };
        }
        if self.okno != OknoDetailu::Ziadne {
            return match m {
                Mys::Koliesko { riadky } if riadky != 0 => {
                    self.kluc_okna(if riadky > 0 { Kluc::Dole } else { Kluc::Hore })
                }
                _ => AkciaS3::Nic,
            };
        }
        match m {
            Mys::Pohyb { x, y } => match self.prvok_na(x, y) {
                Some((z, i)) if z != Zona::Sezony => {
                    if self.zameraj(z, i) {
                        Self::cela()
                    } else {
                        AkciaS3::Nic
                    }
                }
                _ => AkciaS3::Nic,
            },
            Mys::Stlacenie { x, y } => match self.prvok_na(x, y) {
                Some((z, i)) => {
                    let zmena = self.zameraj(z, i);
                    match self.kluc(Kluc::Ok) {
                        AkciaS3::Nic if zmena => Self::cela(),
                        a => a,
                    }
                }
                None => AkciaS3::Nic,
            },
            Mys::Pustenie { .. } => AkciaS3::Nic,
            Mys::Koliesko { riadky } if riadky != 0 => {
                let z = self.zona;
                match self.susedna_zona(z, riadky > 0) {
                    Some(n) => self.do_zony(n).unwrap_or(AkciaS3::Nic),
                    None => AkciaS3::Nic,
                }
            }
            Mys::Koliesko { .. } => AkciaS3::Nic,
        }
    }

    /// H42 (A): zabudne, ktoré obrázky si už vypýtala (deti nie) – ďalšie `potrebne_*` vráti **všetky** chýbajúce viditeľné
    /// (a najbližšie) v poradí obrazovky; hostiteľ (služba plagátov KLÍČA) tak dostane celý zoznam s prioritou
    /// a zruší, čo už nie je potrebné. Obrázky, ktoré už má, ostanú.
    pub fn zabudni_ziadosti(&mut self) {
        self.verzia = crate::domov::nova_verzia();
        self.ziadane.clear();
    }

    /// **H253:** prišiel prázdny obrázok dielu – obrázky treba vypýtať znova (záloha seriálu); raz po každom takom.
    pub fn znova_ziadosti(&mut self) -> bool {
        std::mem::take(&mut self.znova_ziadosti)
    }

    /// **Pamäť (vlastník 13. 12.):** zahodí obrázky (pozadie, plagát, zábery dielov, fotky hercov) a zložené pozadie
    /// stránky – hostiteľ to robí pri detaile hlboko v zásobníku Späť (pozadie aj zložené pozadie majú celú šírku
    /// obrazovky: pri 1080p spolu ≈ 17 MB, pri 4K ≈ 66 MB). Údaje, sezóny, diely, zameranie a posuny ostávajú; po
    /// návrate si obrazovka obrázky vypýta znova cez [`Self::potrebne_obrazky`]. Bez obrázkov nič nemení.
    pub fn uvolni_obrazky(&mut self) {
        if self.bajty_obrazkov() == 0 {
            return;
        }
        self.pozadie = None;
        self.plagat = None;
        self.obrazky.clear();
        *self.zlozene.get_mut() = None;
        self.ziadane.clear();
        self.verzia_pozadia += 1;
        self.verzia = crate::domov::nova_verzia();
    }

    /// Bajty obrázkov v pamäti obrazovky (obrázky a zložené pozadie) – pre hostiteľa a skúšky.
    pub fn bajty_obrazkov(&self) -> usize {
        let p = |p: &Plagat| p.body.len() * 4;
        self.pozadie.as_ref().map_or(0, p)
            + self.plagat.as_ref().map_or(0, p)
            + self.obrazky.values().map(p).sum::<usize>()
            + self.zlozene.borrow().as_ref().map_or(0, |(_, b)| b.len() * 4)
    }

    /// Obrázky, ktoré ešte chýbajú (pozadie, plagát, zábery viditeľných dielov, fotky hercov); každý raz.
    pub fn potrebne_obrazky(&mut self) -> Vec<ZiadostObrazka> {
        self.verzia = crate::domov::nova_verzia();
        let mut v = Vec::new();
        let s = &self.detail.suhrn;
        let o = &s.obrazky;
        if self.pozadie.is_none() && !self.ziadane.contains(&s.id) {
            let odkaz = match s.druh {
                DruhPolozky::Diel => o.zaber.clone().or_else(|| o.pozadie.clone()),
                _ => o.pozadie.clone(),
            };
            if let Some(odkaz) = odkaz.or_else(|| o.plagat.clone()) {
                v.push(ZiadostObrazka { id: s.id.clone(), odkaz, zalohy: Vec::new(), sirka: W as u32 });
            }
        }
        let id_plagatu = format!("{}#plagat", s.id);
        if self.plagat.is_none() && self.roz.plagat.w > 0.0 && !self.ziadane.contains(&id_plagatu) {
            let odkaz =
                o.plagat.clone().or_else(|| if s.druh == DruhPolozky::Diel { o.zaber.clone() } else { None });
            if let Some(odkaz) = odkaz {
                v.push(ZiadostObrazka {
                    id: id_plagatu,
                    odkaz,
                    zalohy: Vec::new(),
                    sirka: self.roz.plagat.w.ceil() as u32,
                });
            }
        }
        let krok = self.krok_dielov();
        if krok > 0.0 {
            let od = (self.posun_dielov / krok).floor() as usize;
            let kariet = ((W - 2.0 * self.stupnica.okraj_x()) / krok).ceil() as usize + 2;
            // A247: diel bez vlastného obrázka → spoločný obrázok seriálu (raz); diel s vlastným → obrázok seriálu ako
            // záloha, keď sa vlastný nestiahne či nedekóduje (služba skúša adresy v poradí – H224)
            let serial = if self.je_serial() { self.odkazy_serialu() } else { Vec::new() };
            let kluc_zalohy = self.kluc_zalohy_dielov();
            let sirka = self.roz.karta_w.ceil() as u32;
            for d in self.diely_sezony().iter().skip(od).take(kariet) {
                // H253: aj diel, ktorého záber prišiel prázdny
                if Self::diel_bez_obrazka(d) || self.prazdne_diely.contains(&d.id) {
                    if !serial.is_empty()
                        && !self.obrazky.contains_key(&kluc_zalohy)
                        && !self.ziadane.contains(&kluc_zalohy)
                        && !v.iter().any(|z: &ZiadostObrazka| z.id == kluc_zalohy)
                    {
                        v.push(ZiadostObrazka {
                            id: kluc_zalohy.clone(),
                            odkaz: serial[0].clone(),
                            zalohy: serial[1..].to_vec(),
                            sirka,
                        });
                    }
                    continue;
                }
                if self.obrazky.contains_key(&d.id) || self.ziadane.contains(&d.id) {
                    continue;
                }
                if let Some(odkaz) = d.obrazky.zaber.clone().or_else(|| d.obrazky.pozadie.clone()) {
                    let zalohy = serial.iter().filter(|a| **a != odkaz).cloned().collect();
                    v.push(ZiadostObrazka { id: d.id.clone(), odkaz, zalohy, sirka });
                }
            }
        }
        let krok = self.krok_hercov();
        if krok > 0.0 && !self.detail.herci.is_empty() {
            let od = (self.posun_hercov / krok).floor() as usize;
            let kariet = ((W - 2.0 * self.stupnica.okraj_x()) / krok).ceil() as usize + 2;
            for (i, h) in self.detail.herci.iter().enumerate().skip(od).take(kariet) {
                let id = format!("{}#herec#{i}", s.id);
                if self.obrazky.contains_key(&id) || self.ziadane.contains(&id) {
                    continue;
                }
                if let Some(odkaz) = h.obrazok.clone() {
                    v.push(ZiadostObrazka {
                        id,
                        odkaz,
                        zalohy: Vec::new(),
                        sirka: self.roz.herec_w.ceil() as u32,
                    });
                }
            }
        }
        for z in &v {
            self.ziadane.insert(z.id.clone());
        }
        v
    }

    /// Deti, ktoré treba načítať (`GET /items/{id}/children`): sezóny seriálu, potom diely vybranej sezóny; každé raz.
    pub fn potrebne_deti(&mut self) -> Vec<String> {
        self.verzia = crate::domov::nova_verzia();
        if !self.je_serial() {
            // Kinovňa – Predchádzajúca epizóda (C): len po stlačení tlačidla
            return match self.predosly.as_ref().filter(|h| h.hladam).map(|_| self.najdi_predosly()) {
                Some(Predosly::Treba(id)) if self.ziadane_deti.insert(id.clone()) => vec![id],
                _ => Vec::new(),
            };
        }
        let id = match &self.sezony {
            None => self.detail.suhrn.id.clone(),
            Some(s) => match s.get(self.sezona) {
                Some(sez) if !self.diely.contains_key(&sez.id) => sez.id.clone(),
                _ => return Vec::new(),
            },
        };
        if self.ziadane_deti.insert(id.clone()) { vec![id] } else { Vec::new() }
    }

    // ------------------------------------------------------------------------------------- kreslenie

    /// Pozadie stránky s obrázkom cez celú šírku (stmavené, nadol zaniká) – zložené raz a zapamätané.
    fn podklad(&self, k: &mut Kreslic, v: &Vzhlad, mierka: f32) {
        let yb = self.roz.hero_dole - self.posun_y;
        let kluc = KlucPozadia {
            tema: v.tema.meno,
            pozadie: v.pozadie,
            mierka,
            verzia: self.verzia_pozadia,
            yb,
            okraje: self.stupnica.okraje,
        };
        if let Some((kl, body)) = self.zlozene.borrow().as_ref()
            && *kl == kluc
            && body.len() == k.p.body.len()
        {
            k.p.body.copy_from_slice(body);
            return;
        }
        prvky_tv::pozadie_domova(k, v.tema, v.pozadie, None, self.stupnica.okraje);
        if let Some(p) = &self.pozadie {
            let x0 = self.roz.stlpec_x + self.roz.stlpec_w * 0.4;
            pozadie_s_maskou(k, p.obrazok(), x0, W, yb, self.plna.rozmer(320.0));
        }
        *self.zlozene.borrow_mut() = Some((kluc, k.p.body.clone()));
    }

    /// Nakreslí obrazovku v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let mut k = Kreslic::novy(W, H, mierka, t.okolie);
        self.podklad(&mut k, v, mierka);
        let ro = &self.roz;
        let py = self.posun_y;
        let (yh, yd) = (st.okraj_y() - 0.5, H - st.okraj_y() + 0.5);
        let vidno = |z: f32, rez: Rez| {
            z - rez.velkost - py >= yh
                && z - rez.velkost * orchidea_pismo::DOLE.abs() - py <= yd
                && spodok(z, rez) - py <= yd
        };
        let vidno_obd = |y: f32, h: f32| y - py >= yh && y + h - py <= yd;
        let s = &self.detail.suhrn;
        let x = ro.stlpec_x;
        let sw = ro.stlpec_w;
        // plagát
        let pl = ro.plagat;
        if pl.w > 0.0 && vidno_obd(pl.y, pl.h) {
            let y = pl.y - py;
            k.tien(pl.x, y, pl.w, pl.h, R_VELKE, 28.0, t.tien.max(5));
            match &self.plagat {
                Some(p) => k.obraz(&p.body, p.w, p.h, pl.x, y, pl.w, pl.h, R_VELKE),
                None => {
                    k.obdlznik_s_prechodom(
                        pl.x,
                        y,
                        pl.w,
                        pl.h,
                        R_VELKE,
                        zmiesaj(t.plocha_vyssia, t.akcent, 30),
                        t.plocha,
                    );
                    let s_ik = pl.w * 0.3;
                    k.ikona(
                        Ikona::Film,
                        pl.x + (pl.w - s_ik) / 2.0,
                        y + (pl.h - s_ik) / 2.0,
                        s_ik,
                        t.text_druhy,
                    );
                }
            }
            k.lem_svetla(pl.x, y, pl.w, pl.h, R_VELKE, 1.5, 0xFFFFFF, if t.tmava { 70 } else { 150 });
        }
        // štítok druhu
        if vidno_obd(ro.druh_y, ro.druh_h) {
            let kl = match s.druh {
                DruhPolozky::Serial => "s3.detail.druh_serial",
                DruhPolozky::Diel => "s3.detail.druh_diel",
                _ => "s3.detail.druh_film",
            };
            let txt = texty::text(j, kl);
            let w = k.sirka(txt, st.popis) + r(28.0);
            let y = ro.druh_y - py;
            k.obdlznik(x, y, w, ro.druh_h, ro.druh_h / 2.0, t.akcent);
            k.text(txt, x + r(14.0), zakladna_v_strede(y, ro.druh_h, st.popis), st.popis, t.akcent_text);
        }
        if let Some(z) = ro.nadtitul
            && vidno(z, st.text)
        {
            let mut casti = Vec::new();
            if let Some(n) = &s.serial_nazov {
                casti.push(n.clone());
            }
            if let Some(o) = oznacenie_dielu(j, s) {
                casti.push(o);
            }
            k.text(&skrat(&k, &casti.join(" · "), sw, st.text), x, z - py, st.text, t.text_druhy);
        }
        for (txt, z, rez) in &ro.titul {
            if vidno(*z, *rez) {
                k.text(txt, x, z - py, *rez, t.text);
            }
        }
        if vidno(ro.udaje, self.rez_udajov()) {
            self.udaje(&mut k, v, ro.udaje - py);
        }
        if let Some(z) = ro.zanre
            && vidno(z, st.popis)
        {
            let mut c: Vec<String> = Vec::new();
            if !self.detail.zanre.is_empty() {
                c.push(self.detail.zanre.join(", "));
            }
            // H411: pôvodný názov len zobraziteľný (nie „??? ??“) a iný ako názov na obrazovke
            if let Some(p) = super::povodny_nazov_riadku(s) {
                c.push(p.to_string());
            }
            let txt = skrat(&k, &c.join(" · "), sw, st.popis);
            k.text(&txt, x, z - py, st.popis, t.text_druhy);
        }
        if let Some(y) = ro.stitky
            && vidno_obd(y, self.rez_stitkov().velkost + r(16.0))
        {
            self.stitky(&mut k, v, y - py);
        }
        let rp = self.rez_opisu();
        for (txt, z) in &ro.popis {
            if vidno(*z, rp) {
                k.text(txt, x, z - py, rp, t.text);
            }
        }
        self.tlacidla(&mut k, v);
        if self.je_serial() {
            self.sezony_a_diely(&mut k, v);
        }
        self.tvorcovia(&mut k, v);
        self.herci(&mut k, v);
        self.verzie(&mut k, v);
        if !matches!(self.okno, OknoDetailu::Ziadne | OknoDetailu::Pripravuje)
            && let Some(m) = k.merania.as_mut()
        {
            // stránka pod oknom je zakrytá clonou – merajú sa len texty okna
            m.clear();
        }
        match self.okno {
            OknoDetailu::Ziadne => {}
            OknoDetailu::Verzia(c) => self.okno_verzie(&mut k, v, c),
            OknoDetailu::Stopy { verzia, stlpec, kurzor } => {
                self.okno_stop(&mut k, v, verzia, stlpec, kurzor)
            }
            OknoDetailu::Zoznamy(c) => self.okno_zoznamov(&mut k, v, c),
            OknoDetailu::Nehratelne(c) => self.okno_nehratelne(&mut k, v, c),
            // H387 (vlastník 23. 12. 14:29: „odstráňte text pred spustením filmu – Připravuji, už to netreba, iba ak
            // by bola nejaká chyba“): čakanie na server sa nekreslí – stav ostáva (ďalšie Prehrať sa nepošle, Späť ho
            // zruší), chyba príde ako okno s dôvodom (Nehratelne)
            OknoDetailu::Pripravuje => {}
        }
        k
    }

    /// **H309:** okno „Túto verziu zatiaľ neprehráme“ – nadpis, dôvod (najviac dva riadky) a voľby.
    fn okno_nehratelne(&self, k: &mut Kreslic, v: &Vzhlad, c: usize) {
        let Some((dovod, _)) = self.nehratelne else { return };
        let volby: Vec<(String, Option<String>)> =
            self.volby_nehratelne(v.jazyk).into_iter().map(|(t, _)| (t, None)).collect();
        self.okno_textu(k, v, "s3.nehratelne.nadpis", dovod, &volby, c);
    }

    /// Okno s nadpisom, textom (po slovách do šírky okna, najviac dva riadky) a voľbami (H309); **H325:** bez
    /// volieb len nadpis a text („Pripravujem film…“).
    fn okno_textu(
        &self,
        k: &mut Kreslic,
        v: &Vzhlad,
        nadpis: &'static str,
        text: &'static str,
        volby: &[(String, Option<String>)],
        c: usize,
    ) {
        let (t, st, j) = (v.tema, &self.plna, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let nadpis = texty::text(j, nadpis);
        let text = texty::text(j, text);
        let p = r(32.0);
        let w = (W * 0.5).max(k.sirka(nadpis, st.nadpis) + 2.0 * p).min(W - 2.0 * st.okraj_x());
        // text po slovách do riadkov šírky okna (najviac dva)
        let mut riadky: Vec<String> = Vec::new();
        for slovo in text.split(' ') {
            match riadky.last_mut() {
                Some(r0) if k.sirka(&format!("{r0} {slovo}"), st.text) <= w - 2.0 * p => {
                    r0.push(' ');
                    r0.push_str(slovo);
                }
                _ => riadky.push(slovo.to_string()),
            }
        }
        riadky.truncate(2);
        let vyska_textu = riadky.len() as f32 * (st.text.velkost * 1.3);
        let h_volieb = if volby.is_empty() {
            0.0
        } else {
            r(24.0) + volby.len() as f32 * (self.vyska_volby(false) + r(6.0))
        };
        let h = 2.0 * p + st.nadpis.velkost * 1.4 + r(16.0) + vyska_textu + h_volieb;
        let x = (W - w) / 2.0;
        let y = ((H - h) / 2.0).max(st.okraj_y());
        k.clona(0.0, 0.0, W, H, 0x000000, 150);
        k.tien(x, y, w, h, R_VELKE, 32.0, t.tien.max(6));
        k.obdlznik(x, y, w, h, R_VELKE, t.plocha_vyssia);
        k.lem_svetla(x, y, w, h, R_VELKE, 1.5, 0xFFFFFF, if t.tmava { 60 } else { 150 });
        let z = prvy_pod(y, p, st.nadpis) - (orchidea_pismo::HORE - 1.0) * st.nadpis.velkost;
        k.text(&skrat(k, nadpis, w - 2.0 * p, st.nadpis), x + p, z, st.nadpis, t.text);
        let mut zr = pod(z, st.nadpis, r(16.0), st.text);
        for riadok in &riadky {
            k.text(&skrat(k, riadok, w - 2.0 * p, st.text), x + p, zr, st.text, t.text_druhy);
            zr += st.text.velkost * 1.3;
        }
        if volby.is_empty() {
            return;
        }
        let yy = spodok(zr - st.text.velkost * 1.3, st.text) + r(24.0);
        self.zoznam_volieb(k, v, x + p, yy, w - 2.0 * p, volby, None, Some(c));
    }

    /// **H207:** okno Pridať do zoznamu – nadpis, návod (alebo hlásenie), riadky s ✓ pri zoznamoch, v ktorých titul
    /// je, a na konci „+ Nový zoznam“; kým zoznamy neprišli „Načítavam…“.
    fn okno_zoznamov(&self, k: &mut Kreslic, v: &Vzhlad, c: usize) {
        let (t, st, j) = (v.tema, &self.plna, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let (o, y0, rh, vidno) = self.geometria_okna();
        let p = r(32.0);
        k.clona(0.0, 0.0, W, H, 0x000000, 130);
        k.tien(o.x, o.y, o.w, o.h, R_VELKE, 28.0, t.tien.max(6));
        k.obdlznik(o.x, o.y, o.w, o.h, R_VELKE, t.plocha_vyssia);
        k.lem_svetla(o.x, o.y, o.w, o.h, R_VELKE, 1.5, 0xFFFFFF, if t.tmava { 60 } else { 150 });
        let tw = o.w - 2.0 * p;
        let z = prvy_pod(o.y, p, st.nadpis) - (orchidea_pismo::HORE - 1.0) * st.nadpis.velkost;
        let nadpis = texty::text(j, "s3.detail.do_zoznamu");
        k.text(&skrat(k, nadpis, tw, st.nadpis), o.x + p, z, st.nadpis, t.text);
        let zn = pod(z, st.nadpis, r(12.0), st.popis);
        let (navod, farba) = match (self.hlasenie_okna, self.zoznamy_chyba) {
            (Some(h), _) => (texty::text(j, h), t.text),
            (None, true) => (texty::text(j, "s3.detail.zoznamy_chyba"), t.text),
            (None, false) => (texty::text(j, "s3.detail.zoznamy_navod"), t.text_druhy),
        };
        k.text(&skrat(k, navod, tw, st.popis), o.x + p, zn, st.popis, farba);
        let riadky = self.riadky_okna();
        if riadky.is_empty() {
            let txt = texty::text(j, "s3.detail.nacitavam");
            k.text(txt, o.x + p, zakladna_v_strede(y0, rh - r(6.0), st.text), st.text, t.text_druhy);
            return;
        }
        let si = st.text.velkost * 1.1;
        let zaobl = (st.text.velkost + r(32.0)) / 2.0;
        for (n, riadok) in riadky.iter().enumerate().skip(self.prvy_v_okne).take(vidno) {
            let yy = y0 + (n - self.prvy_v_okne) as f32 * rh;
            let h = rh - r(6.0);
            let zam = n == c;
            if zam {
                k.obdlznik(o.x + p, yy, tw, h, zaobl, zmiesaj(t.plocha_vyssia, t.akcent, 70));
            }
            let (txt, fajka) = match riadok {
                RiadokOkna::Zoznam(i) => {
                    let z = &self.zoznamy_okna.as_ref().expect("riadok zoznamu")[*i];
                    (z.meno.clone(), self.v_zozname_okna(z))
                }
                RiadokOkna::Novy => (format!("+ {}", texty::text(j, "s3.zoznamy.novy")), false),
                RiadokOkna::Znova => (texty::text(j, "s3.detail.zoznamy_znova").to_string(), false),
            };
            if fajka {
                k.ikona(Ikona::Fajka, o.x + p + r(20.0), yy + (h - si) / 2.0, si, t.text);
            }
            let tx = o.x + p + r(20.0) + si + r(14.0);
            let txw = o.x + o.w - p - r(20.0) - tx;
            k.text(&skrat(k, &txt, txw, st.text), tx, zakladna_v_strede(yy, h, st.text), st.text, t.text);
            if zam {
                prvky_tv::zameranie(k, t, o.x + p, yy, tw, h, zaobl);
            }
        }
        // posuvník – dlhý zoznam (viac riadkov ako na obrazovke)
        if riadky.len() > vidno {
            let vy = y0;
            let vh = vidno as f32 * rh - r(6.0);
            let pw = r(4.0);
            let px = o.x + o.w - p / 2.0 - pw / 2.0;
            k.obdlznik(px, vy, pw, vh, pw / 2.0, zmiesaj(t.plocha_vyssia, t.text_druhy, 40));
            let cast = vidno as f32 / riadky.len() as f32;
            let od = self.prvy_v_okne as f32 / riadky.len() as f32;
            k.obdlznik(px, vy + od * vh, pw, (cast * vh).max(r(16.0)), pw / 2.0, t.text_druhy);
        }
    }

    /// Nadpis časti (Tvorcovia, Herci, Verzie) s účarím `z` na stránke.
    fn nadpis_casti(&self, k: &mut Kreslic, v: &Vzhlad, kluc: &str, x: f32, z: f32) {
        let st = &self.stupnica;
        let z = z - self.posun_y;
        if z - st.text.velkost >= st.okraj_y() - 0.5 && spodok(z, st.text) <= H - st.okraj_y() + 0.5 {
            k.text(texty::text(v.jazyk, kluc), x, z, st.text, v.tema.text);
        }
    }

    /// Tlačidlá hlavnej časti a meno zameraného okrúhleho pod nimi.
    fn tlacidla(&self, k: &mut Kreslic, v: &Vzhlad) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let (yh, yd) = (st.okraj_y() - 0.5, H - st.okraj_y() + 0.5);
        // H253: väčšie tlačidlá
        let rt = self.rez_tlacidiel();
        let s_ikony = rt.velkost * 1.25;
        let zam = self.zameranie();
        for (i, d) in self.druhy.iter().enumerate() {
            let o = self.tlacidlo_obd(i);
            if o.y < yh || o.y + o.h > yd {
                continue;
            }
            let zamerane = zam == Some((Zona::Tlacidla, i));
            if d.okruhle() {
                let zap = self.zapnute(*d);
                let fill = if zap {
                    zmiesaj(t.plocha_vyssia, t.akcent, 70)
                } else if zamerane {
                    zmiesaj(t.plocha_vyssia, t.akcent, 35)
                } else {
                    t.plocha_vyssia
                };
                k.obdlznik(o.x, o.y, o.w, o.h, o.h / 2.0, fill);
                if zap {
                    // zapnuté aj tvarom: vnútorný krúžok
                    k.ram_dnu(o.x + 4.0, o.y + 4.0, o.w - 8.0, o.h - 8.0, (o.h - 8.0) / 2.0, 2.0, t.text);
                }
                // 13. 12. (vlastník: „ikonky vedľa Prehrať zväčšiť trochu“): ikona 0,5 → 0,6 tlačidla
                let si = o.h * 0.6;
                k.ikona(self.ikona_tlacidla(*d), o.x + (o.w - si) / 2.0, o.y + (o.h - si) / 2.0, si, t.text);
            } else {
                let hlavne = *d == DruhTlacidla::Prehrat;
                let (fill, ft) = if hlavne {
                    (t.akcent, t.akcent_text)
                } else if zamerane {
                    (zmiesaj(t.plocha_vyssia, t.akcent, 70), t.text)
                } else {
                    (t.plocha_vyssia, t.text)
                };
                k.obdlznik(o.x, o.y, o.w, o.h, o.h / 2.0, fill);
                k.ikona(self.ikona_tlacidla(*d), o.x + r(28.0), o.y + (o.h - s_ikony) / 2.0, s_ikony, ft);
                let txt = self.text_tlacidla(j, *d);
                let tw = o.w - r(28.0) - s_ikony - r(14.0) - r(24.0);
                k.text(
                    &skrat(k, &txt, tw, rt),
                    o.x + r(28.0) + s_ikony + r(14.0),
                    zakladna_v_strede(o.y, o.h, rt),
                    rt,
                    ft,
                );
            }
            if zamerane {
                prvky_tv::zameranie(k, t, o.x, o.y, o.w, o.h, o.h / 2.0);
            }
        }
        // meno zameraného okrúhleho tlačidla
        if let (Some(z), Some((Zona::Tlacidla, i))) = (self.roz.napoveda, zam)
            && self.druhy[i].okruhle()
        {
            let z = z - self.posun_y;
            if z - st.popis.velkost >= yh && spodok(z, st.popis) <= yd {
                // H209 d3: hlásenie (zmena zoznamu zlyhala po zatvorení okna) namiesto mena tlačidla
                let txt = match (self.okno, self.hlasenie_okna) {
                    (OknoDetailu::Ziadne, Some(h)) => texty::text(j, h).to_string(),
                    _ => self.text_tlacidla(j, self.druhy[i]),
                };
                let o = self.tlacidlo_obd(i);
                let tw = k.sirka(&txt, st.popis);
                let x = (o.x + o.w / 2.0 - tw / 2.0)
                    .min(self.roz.stlpec_x + self.roz.stlpec_w - tw)
                    .max(self.roz.stlpec_x);
                k.text(&skrat(k, &txt, self.roz.stlpec_w, st.popis), x, z, st.popis, t.text);
            }
        }
    }

    /// Riadok údajov: ★ hodnotenie · (rok seriálu) · dĺžka · veková hranica · **žánre** · **pôvodný názov** (len to,
    /// čo sa zmestí do stĺpca; H253).
    fn udaje(&self, k: &mut Kreslic, v: &Vzhlad, z: f32) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        // 13. 12.: riadok údajov väčší
        let ru = self.rez_udajov();
        let d = &self.detail;
        let koniec = self.roz.stlpec_x + self.roz.stlpec_w;
        let mut x = self.roz.stlpec_x;
        let bodka = " · ";
        let mut prve = true;
        if let Some(h) = d.suhrn.hodnotenie.filter(|h| *h > 0.0) {
            let cislo = format!("{h:.1}");
            let cislo = if j == Jazyk::En { cislo } else { cislo.replace('.', ",") };
            let s_ikony = ru.velkost * 1.2;
            let medzera = st.rozmer(8.0);
            k.ikona(Ikona::Hviezda, x, z - ru.velkost / 2.0 - s_ikony / 2.0, s_ikony, t.hviezda);
            let w = k.sirka(&cislo, ru);
            k.text(&cislo, x + s_ikony + medzera, z, ru, t.text);
            // + 1 obrazový bod: pri 720p presahuje vyhladený posledný ťah šírku textu a ďalší kus by ležal na ňom
            x += s_ikony + medzera + w + 1.0 / k.mierka;
            prve = false;
        }
        let mut casti: Vec<String> = Vec::new();
        // H253: rok filmu je v zátvorke za názvom ([`Self::nazov_s_rokom`]) – v riadku len pri seriáli a dieli
        if let Some(r) = d.suhrn.rok
            && d.suhrn.druh != DruhPolozky::Film
        {
            casti.push(r.to_string());
        }
        if let Some(m) = self.dlzka_min() {
            casti.push(dlzka_text(j, m));
        }
        if let Some(vh) = d.vekova_hranica.as_ref().filter(|v| !v.trim().is_empty()) {
            casti.push(vh.clone());
        }
        // rok · dĺžka · veková hranica jedným textom (rovnaká farba) – kusy kreslené zvlášť by sa pri 720p dotýkali
        let mut txt = String::new();
        for c in casti {
            let dalsi = if prve && txt.is_empty() { c } else { format!("{txt}{bodka}{c}") };
            if x + k.sirka(&dalsi, ru) > koniec {
                break;
            }
            txt = dalsi;
        }
        if !txt.is_empty() {
            k.text(&txt, x, z, ru, t.text_druhy);
            // + 1 obrazový bod ako za hodnotením (vyhladený posledný ťah pri 720p)
            x += k.sirka(&txt, ru) + 1.0 / k.mierka;
            prve = false;
        }
        // H253 (vlastník 12. 12.: jeden riadok hodnotenie · trvanie · vek · žánre · pôvodný názov): žánre a pôvodný
        // názov tučne za bodkou; čo sa do stĺpca nezmestí celé, skráti sa (žánre) alebo vynechá (pôvodný názov)
        let tucne = tucny(ru);
        let mut dalsie: Vec<String> = Vec::new();
        if !d.zanre.is_empty() {
            dalsie.push(d.zanre.join(", "));
        }
        let s = &d.suhrn;
        // H411: pôvodný názov len zobraziteľný (nie „??? ??“) a iný ako názov na obrazovke
        if let Some(p) = super::povodny_nazov_riadku(s) {
            dalsie.push(p.to_string());
        }
        for (i, c) in dalsie.into_iter().enumerate() {
            let pred = if prve { "" } else { bodka };
            let wb = k.sirka(pred, ru);
            let zvysok = koniec - x - wb;
            let c = if k.sirka(&c, tucne) <= zvysok {
                c
            } else if i == 0 && zvysok > ru.velkost * 4.0 {
                skrat(k, &c, zvysok, tucne)
            } else {
                break;
            };
            if !pred.is_empty() {
                k.text(pred, x, z, ru, t.text_druhy);
            }
            k.text(&c, x + wb, z, tucne, t.text);
            x += wb + k.sirka(&c, tucne) + 1.0 / k.mierka;
            prve = false;
        }
    }

    /// Štítky kvality (rozlíšenie, HDR, zvuk, odznaky, jazyky), kým sa zmestia do stĺpca.
    fn stitky(&self, k: &mut Kreslic, v: &Vzhlad, y: f32) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        // H253: jemne väčšie
        let rs = self.rez_stitkov();
        let h = rs.velkost + r(16.0);
        let koniec = self.roz.stlpec_x + self.roz.stlpec_w;
        let mut x = self.roz.stlpec_x;
        let si = rs.velkost * 1.15;
        for (ik, s) in self.stitky_kvality(j) {
            let w_ik = if ik.is_some() { si + r(8.0) } else { 0.0 };
            let w = k.sirka(&s, rs) + r(28.0) + w_ik;
            if x + w > koniec {
                break;
            }
            k.obdlznik(x, y, w, h, h / 2.0, t.plocha_vyssia);
            k.lem_svetla(x, y, w, h, h / 2.0, 1.0, 0xFFFFFF, if t.tmava { 40 } else { 120 });
            if let Some(ik) = ik {
                k.ikona(ik, x + r(12.0), y + (h - si) / 2.0, si, t.text_druhy);
            }
            k.text(&s, x + r(14.0) + w_ik, zakladna_v_strede(y, h, rs), rs, t.text);
            x += w + r(12.0);
        }
    }

    /// Záložky sezón a karty dielov vybranej sezóny.
    fn sezony_a_diely(&self, k: &mut Kreslic, v: &Vzhlad) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let ro = &self.roz;
        let (yh, yd) = (st.okraj_y() - 0.5, H - st.okraj_y() + 0.5);
        let (xl, xp) = (st.okraj_x() - 0.5, W - st.okraj_x() + 0.5);
        let zam = self.zameranie();
        let Some(sezony) = &self.sezony else {
            self.stav_dielov(k, v, "s3.detail.nacitavam");
            return;
        };
        for (i, s) in sezony.iter().enumerate() {
            let o = self.tab(i);
            if o.x < xl || o.x + o.w > xp || o.y < yh || o.y + o.h > yd {
                continue;
            }
            let zvolena = i == self.sezona;
            let nazov = match s.cislo_sezony {
                Some(0) => texty::text(j, "s3.detail.specialy").to_string(),
                Some(n) => texty::text_s(j, "s3.detail.sezona", &[("n", &n.to_string())]),
                None => s.nazov.clone(),
            };
            let nazov = skrat(k, &nazov, o.w - st.rozmer(24.0), st.popis);
            if zvolena {
                k.obdlznik(o.x, o.y, o.w, o.h, o.h / 2.0, zmiesaj(t.plocha_vyssia, t.akcent, 70));
            }
            let farba = if zvolena { t.text } else { t.text_druhy };
            k.text_v_strede(&nazov, o.x, o.w, zakladna_v_strede(o.y, o.h, st.popis), st.popis, farba);
            if zam == Some((Zona::Sezony, i)) {
                prvky_tv::zameranie(k, t, o.x, o.y, o.w, o.h, o.h / 2.0);
            }
        }
        let diely = self.diely_sezony();
        let nacitane = sezony.get(self.sezona).is_some_and(|s| self.diely.contains_key(&s.id));
        if !nacitane {
            self.stav_dielov(k, v, "s3.detail.nacitavam");
            return;
        }
        if diely.is_empty() {
            self.stav_dielov(k, v, "s3.detail.ziadne_diely");
            return;
        }
        let (dh, dd) = (ro.karty_y - self.posun_y, ro.diely_dole - self.posun_y);
        let cely_rad = dh - ro.karta_h * 0.025 - 12.0 >= yh && dd <= yd;
        let ciastocne = dh + ro.karta_h > yh && dh - ro.karta_h * 0.025 - 12.0 < yd;
        if !ciastocne {
            return;
        }
        for (c, d) in diely.iter().enumerate() {
            let o = self.karta(c);
            if o.x + o.w < 0.0 || o.x > W {
                continue;
            }
            let cela = cely_rad && o.x >= xl && o.x + o.w <= xp;
            let mut stitky: Vec<String> = Vec::new();
            if d.zamknute {
                stitky.push(texty::text(j, "s3.polozka.zamknute").to_string());
            }
            if !d.dostupne {
                stitky.push(texty::text(j, "s3.polozka.chyba").to_string());
            }
            let cislo = match (d.cislo_dielu, d.cislo_dielu_do) {
                (Some(a), Some(b)) if b > a => format!("{a}–{b}. "),
                (Some(a), _) => format!("{a}. "),
                _ => String::new(),
            };
            let nazov = format!("{cislo}{}", d.nazov);
            let karta = KartaPlagatu {
                // A247: diel bez vlastného obrázka – spoločný obrázok seriálu; H253: aj diel, ktorého vlastný
                // obrázok ešte nie je (nestiahol sa, prišiel prázdny), keď spoločný obrázok seriálu už je
                obraz: self
                    .obrazky
                    .get(&d.id)
                    .or_else(|| self.obrazky.get(&self.kluc_zalohy_dielov()))
                    .map(|p| p.obrazok()),
                nazov: &nazov,
                podnazov: d.pouzivatel.pozrete.then(|| texty::text(j, "s3.polozka.pozrete")),
                priebeh: if d.pouzivatel.pozrete { None } else { d.pouzivatel.priebeh.map(|p| p as f32) },
                stitky: [stitky.first().map(|s| s.as_str()), stitky.get(1).map(|s| s.as_str())],
                tlmena: !d.dostupne,
            };
            let z = zam == Some((Zona::Diely, c));
            if !cely_rad && o.y < yh {
                continue;
            }
            prvky_tv::karta_plagatu(k, t, &karta, o.x, o.y, o.w, o.h, st.popis, z, !cela);
        }
    }

    /// Text v mieste dielov (načítavam, žiadne diely).
    fn stav_dielov(&self, k: &mut Kreslic, v: &Vzhlad, kluc: &str) {
        let (t, st) = (v.tema, &self.stupnica);
        let z = self.roz.karty_y - self.posun_y + self.roz.karta_h / 2.0 + st.text.velkost / 2.0;
        if z - st.text.velkost >= st.okraj_y() && spodok(z, st.text) <= H - st.okraj_y() {
            k.text(texty::text(v.jazyk, kluc), st.okraj_x(), z, st.text, t.text_druhy);
        }
    }

    /// Tvorcovia: úloha veľkými písmenami, pod ňou najviac dve mená.
    fn tvorcovia(&self, k: &mut Kreslic, v: &Vzhlad) {
        if self.tvorcovia.is_empty() {
            return;
        }
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        self.nadpis_casti(k, v, "s3.detail.tvorcovia", self.roz.tvorcovia_x, self.roz.tvorcovia_nadpis);
        let zam = self.zameranie();
        for (i, tv) in self.tvorcovia.iter().enumerate() {
            let o = self.tvorca_obd(i);
            // pod okrajom len naznačené (bez textu) – vidno, že stránka pokračuje
            if o.y < st.okraj_y() - 0.5 || o.y > H - st.okraj_y() - st.rozmer(24.0) {
                continue;
            }
            let cely = o.y + o.h <= H - st.okraj_y() + 0.5;
            let zamerany = cely && zam == Some((Zona::Tvorcovia, i));
            k.obdlznik(
                o.x,
                o.y,
                o.w,
                o.h,
                R_VELKE,
                if zamerany { zmiesaj(t.plocha, t.akcent, 30) } else { t.plocha },
            );
            k.lem_svetla(o.x, o.y, o.w, o.h, R_VELKE, 1.0, 0xFFFFFF, if t.tmava { 40 } else { 120 });
            // riadky, ktoré sú celé v bezpečnej ploche (stĺpec pod okrajom je len naznačený)
            let dno = H - st.okraj_y() + 0.5;
            let p = r(16.0);
            let uloha =
                tv.kluc.map_or_else(|| tv.uloha.clone(), |kl| texty::text(j, kl).to_string()).to_uppercase();
            let z1 = prvy_pod(o.y, p, st.popis) - (orchidea_pismo::HORE - 1.0) * st.popis.velkost;
            if spodok(z1, st.popis) <= dno {
                k.text(&skrat(k, &uloha, o.w - 2.0 * p, st.popis), o.x + p, z1, st.popis, t.text_druhy);
            }
            let mut z = pod(z1, st.popis, r(8.0), st.text);
            for m in tv.mena.iter().take(2) {
                if spodok(z, st.text) <= dno {
                    k.text(&skrat(k, m, o.w - 2.0 * p, st.text), o.x + p, z, st.text, t.text);
                }
                z += rozstup_riadkov(st.text);
            }
            if zamerany {
                prvky_tv::zameranie(k, t, o.x, o.y, o.w, o.h, R_VELKE);
            }
        }
    }

    /// Herci: fotky 2 : 3, pod nimi meno a postava.
    fn herci(&self, k: &mut Kreslic, v: &Vzhlad) {
        if self.detail.herci.is_empty() {
            return;
        }
        let (t, st) = (v.tema, &self.stupnica);
        let ro = &self.roz;
        self.nadpis_casti(k, v, "s3.detail.herci", st.okraj_x(), ro.herci_nadpis);
        let (yh, yd) = (st.okraj_y() - 0.5, H - st.okraj_y() + 0.5);
        let (xl, xp) = (st.okraj_x() - 0.5, W - st.okraj_x() + 0.5);
        let (dh, dd) = (ro.herci_y - self.posun_y, ro.herci_dole - self.posun_y);
        let cely_rad = dh - ro.herec_h * 0.025 - 12.0 >= yh && dd <= yd;
        if !cely_rad && (dh < yh || dh + ro.herec_h > yd) {
            return;
        }
        let zam = self.zameranie();
        let id = &self.detail.suhrn.id;
        for (i, h) in self.detail.herci.iter().enumerate() {
            let o = self.herec_obd(i);
            if o.x + o.w < 0.0 || o.x > W {
                continue;
            }
            let cela = cely_rad && o.x >= xl && o.x + o.w <= xp;
            let foto = self.obrazky.get(&format!("{id}#herec#{i}"));
            let karta = KartaPlagatu {
                obraz: foto.map(|p| p.obrazok()),
                nazov: &h.meno,
                podnazov: h.uloha.as_deref().filter(|u| !u.trim().is_empty()),
                priebeh: None,
                stitky: [None, None],
                tlmena: false,
            };
            prvky_tv::karta_plagatu(
                k,
                t,
                &karta,
                o.x,
                o.y,
                o.w,
                o.h,
                self.rez_mien_hercov(),
                zam == Some((Zona::Herci, i)),
                !cela,
            );
        }
    }

    /// Verzie: panel s údajmi, vpravo Prehrať a Stopy.
    fn verzie(&self, k: &mut Kreslic, v: &Vzhlad) {
        if !self.ma_verzie() {
            return;
        }
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        self.nadpis_casti(k, v, "s3.detail.verzie", st.okraj_x(), self.roz.verzie_nadpis);
        let zam = self.zameranie();
        // H253: texty verzií jemne väčšie
        let (vt, vp) = self.rezy_verzii();
        let s_ikony = vt.velkost * 1.25;
        for (i, ver) in self.detail.verzie.iter().enumerate() {
            let p = self.panel_verzie(i);
            if p.y < st.okraj_y() - 0.5 || p.y + p.h > H - st.okraj_y() + 0.5 {
                continue;
            }
            let ok = ver.stav == StavVerzie::VPoriadku;
            k.obdlznik(p.x, p.y, p.w, p.h, R_VELKE, t.plocha);
            k.lem_svetla(p.x, p.y, p.w, p.h, R_VELKE, 1.0, 0xFFFFFF, if t.tmava { 40 } else { 120 });
            let b0 = self.tlacidlo_verzie(i, 0);
            let tw = b0.x - p.x - r(48.0);
            // prvý riadok: meno · dĺžka · veľkosť · kontajner (· chýba)
            let mut c = vec![self.meno_verzie(j, i, ver)];
            if let Some(ms) = ver.dlzka_ms.filter(|&m| m > 0) {
                c.push(dlzka_text(j, ((ms + 30_000) / 60_000) as u32));
            }
            if let Some(b) = ver.velkost.filter(|&b| b > 0) {
                c.push(velkost(j, b));
            }
            if let Some(kn) = ver.kontajner.as_deref().filter(|k| !k.trim().is_empty()) {
                c.push(kn.to_uppercase());
            }
            if !ok {
                c.push(texty::text(j, "s3.polozka.chyba").to_string());
            }
            if self.zvolena_verzia == Some(i) {
                c.push(texty::text(j, "s3.detail.zvolena").to_string());
            }
            let riadky_h = orchidea_pismo::HORE * vt.velkost - orchidea_pismo::DOLE * vt.velkost
                + r(8.0)
                + orchidea_pismo::HORE * vp.velkost
                - orchidea_pismo::DOLE * vp.velkost;
            let y0 = p.y + (p.h - riadky_h) / 2.0;
            let z1 = y0 + orchidea_pismo::HORE * vt.velkost;
            k.text(
                &skrat(k, &c.join(" · "), tw, vt),
                p.x + r(24.0),
                z1,
                vt,
                if ok { t.text } else { t.text_druhy },
            );
            // druhý riadok: zvuk a titulky
            let mut d: Vec<String> = Vec::new();
            if let Some(z) = hlavny_zvuk(ver) {
                d.push(z);
            }
            let zv = jazyky(ver, DruhPrudu::Zvuk);
            if !zv.is_empty() {
                d.push(texty::text_s(j, "s3.detail.zvuk_jazyky", &[("j", &zv.join(", "))]));
            }
            let ti = jazyky(ver, DruhPrudu::Titulky);
            if !ti.is_empty() {
                d.push(texty::text_s(j, "s3.detail.titulky_jazyky", &[("j", &ti.join(", "))]));
            }
            let mut hd = hdr(ver);
            hd.retain(|h| !c[0].contains(h.as_str()));
            d.extend(hd);
            if !d.is_empty() {
                let z2 = pod(z1, vt, r(8.0), vp);
                k.text(&skrat(k, &d.join(" · "), tw, vp), p.x + r(24.0), z2, vp, t.text_druhy);
            }
            for b in 0..2 {
                let o = self.tlacidlo_verzie(i, b);
                let zamerane = zam == Some((Zona::Verzie, 2 * i + b));
                let fill = if zamerane { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha_vyssia };
                k.obdlznik(o.x, o.y, o.w, o.h, o.h / 2.0, fill);
                let (ik, kl) = if b == 0 {
                    (Ikona::Prehrat, "s3.detail.prehrat")
                } else {
                    (Ikona::ZvukovaStopa, "s3.detail.stopy")
                };
                let ft = if ok { t.text } else { t.text_druhy };
                k.ikona(ik, o.x + r(24.0), o.y + (o.h - s_ikony) / 2.0, s_ikony, ft);
                k.text(
                    texty::text(j, kl),
                    o.x + r(24.0) + s_ikony + r(12.0),
                    zakladna_v_strede(o.y, o.h, vt),
                    vt,
                    ft,
                );
                if zamerane {
                    prvky_tv::zameranie(k, t, o.x, o.y, o.w, o.h, o.h / 2.0);
                }
            }
        }
    }

    /// Okno so zoznamom volieb (výber verzie, stĺpec stôp): panel, riadky, zvolená s fajkou, kurzor s rámikom.
    #[allow(clippy::too_many_arguments)]
    fn zoznam_volieb(
        &self,
        k: &mut Kreslic,
        v: &Vzhlad,
        x: f32,
        y: f32,
        w: f32,
        polozky: &[(String, Option<String>)],
        zvolena: Option<usize>,
        kurzor: Option<usize>,
    ) -> f32 {
        let (t, st) = (v.tema, &self.plna);
        let r = |b: f32| st.rozmer(b);
        let si = st.text.velkost * 1.1;
        let mut yy = y;
        for (i, (p, popis)) in polozky.iter().enumerate() {
            let rh = self.vyska_volby(popis.is_some());
            if yy + rh > H - st.okraj_y() {
                break;
            }
            let zam = kurzor == Some(i);
            let zaobl = (st.text.velkost + r(32.0)) / 2.0;
            if zam {
                k.obdlznik(x, yy, w, rh, zaobl, zmiesaj(t.plocha_vyssia, t.akcent, 70));
            }
            if zvolena == Some(i) {
                k.ikona(Ikona::Fajka, x + r(20.0), yy + (rh - si) / 2.0, si, t.text);
            }
            let tx = x + r(20.0) + si + r(14.0);
            let tw = x + w - tx - r(20.0);
            match popis {
                None => {
                    k.text(
                        &skrat(k, p, tw, st.text),
                        tx,
                        zakladna_v_strede(yy, rh, st.text),
                        st.text,
                        t.text,
                    );
                }
                Some(d) => {
                    let z1 = yy + r(14.0) + orchidea_pismo::HORE * st.text.velkost;
                    k.text(&skrat(k, p, tw, st.text), tx, z1, st.text, t.text);
                    let z2 = pod(z1, st.text, r(8.0), st.popis);
                    // na zameranom riadku (akcentová plocha) plnou farbou – druhá mala málo kontrastu
                    let f = if zam { t.text } else { t.text_druhy };
                    k.text(&skrat(k, d, tw, st.popis), tx, z2, st.popis, f);
                }
            }
            if zam {
                prvky_tv::zameranie(k, t, x, yy, w, rh, zaobl);
            }
            yy += rh + r(6.0);
        }
        yy
    }

    fn okno_verzie(&self, k: &mut Kreslic, v: &Vzhlad, c: usize) {
        let (t, st, j) = (v.tema, &self.plna, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let polozky = self.volby_verzie(j);
        let si = st.text.velkost * 1.1;
        let w = polozky
            .iter()
            .map(|(p, d)| k.sirka(p, st.text).max(d.as_deref().map_or(0.0, |d| k.sirka(d, st.popis))))
            .fold(0.0, f32::max)
            + si
            + r(74.0)
            + 2.0 * r(24.0);
        let w = w.min(W - 2.0 * st.okraj_x());
        let h = polozky.iter().map(|(_, d)| self.vyska_volby(d.is_some()) + r(6.0)).sum::<f32>() - r(6.0)
            + 2.0 * r(24.0);
        let i = self.druhy.iter().position(|d| *d == DruhTlacidla::Verzia).unwrap_or(0);
        let o = self.tlacidlo_obd(i);
        let x = o.x.min(W - st.okraj_x() - w).max(st.okraj_x());
        let y = if o.y + o.h + r(12.0) + h <= H - st.okraj_y() {
            o.y + o.h + r(12.0)
        } else {
            (o.y - r(12.0) - h).max(st.okraj_y())
        };
        k.clona(0.0, 0.0, W, H, 0x000000, 110);
        k.tien(x, y, w, h, R_VELKE, 28.0, t.tien.max(6));
        k.obdlznik(x, y, w, h, R_VELKE, t.plocha_vyssia);
        k.lem_svetla(x, y, w, h, R_VELKE, 1.5, 0xFFFFFF, if t.tmava { 60 } else { 150 });
        let zvolena = Some(self.zvolena_verzia.map_or(0, |v| v + 1));
        self.zoznam_volieb(k, v, x + r(24.0), y + r(24.0), w - 2.0 * r(24.0), &polozky, zvolena, Some(c));
    }

    fn okno_stop(&self, k: &mut Kreslic, v: &Vzhlad, verzia: usize, stlpec: usize, kurzor: usize) {
        let (t, st, j) = (v.tema, &self.plna, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let stopy = self.stopy_verzie(j, verzia);
        let (zv, ti) = self.stopy.get(&verzia).copied().unwrap_or((None, None));
        // predvolené: predvolený zvuk zo súboru, titulky vypnuté (rozhodne server)
        let zvolene = [zv.or(Some(0)).filter(|_| !stopy[0].is_empty()), ti.or(Some(0))];
        let x = st.okraj_x() + r(80.0);
        let w = W - 2.0 * x;
        let y = st.okraj_y() + r(40.0);
        let h = H - 2.0 * y;
        k.clona(0.0, 0.0, W, H, 0x000000, 150);
        k.tien(x, y, w, h, R_VELKE, 32.0, t.tien.max(6));
        k.obdlznik(x, y, w, h, R_VELKE, t.plocha_vyssia);
        k.lem_svetla(x, y, w, h, R_VELKE, 1.5, 0xFFFFFF, if t.tmava { 60 } else { 150 });
        let p = r(32.0);
        let meno =
            self.detail.verzie.get(verzia).map(|ver| self.meno_verzie(j, verzia, ver)).unwrap_or_default();
        let nadpis = texty::text_s(j, "s3.detail.stopy_verzie", &[("verzia", &meno)]);
        let z = prvy_pod(y, p, st.nadpis) - (orchidea_pismo::HORE - 1.0) * st.nadpis.velkost;
        k.text(&skrat(k, &nadpis, w - 2.0 * p, st.nadpis), x + p, z, st.nadpis, t.text);
        let sw = (w - 3.0 * p) / 2.0;
        let zs = pod(z, st.nadpis, r(24.0), st.text);
        for (s, kl) in ["s3.detail.zvuk", "s3.detail.titulky"].iter().enumerate() {
            let sx = x + p + s as f32 * (sw + p);
            k.text(texty::text(j, kl), sx, zs, st.text, t.text_druhy);
            let yy = spodok(zs, st.text) + r(16.0);
            let pol: Vec<(String, Option<String>)> =
                stopy[s].iter().map(|(t, _)| (t.clone(), None)).collect();
            let kur = (s == stlpec).then_some(kurzor);
            self.zoznam_volieb(k, v, sx, yy, sw, &pol, zvolene[s], kur);
        }
    }
}

/// „S02E03“ (dvojdiel „S01E05–E06“), ak má položka čísla sezóny a dielu (H253 – [`super::kod_dielu`]).
fn oznacenie_dielu(_j: Jazyk, p: &SuhrnPolozky) -> Option<String> {
    Some(super::kod_dielu(p.cislo_sezony?, p.cislo_dielu?, p.cislo_dielu_do))
}

/// Obrázok na celú obrazovku (vyplní ju, stred ostane v strede) zmiešaný do plátna s krytím: `POZADIE_VLAVO`
/// vľavo od `x0`, plynulo do `POZADIE_VPRAVO` pri `x1`; 0 pod `yb`, plné nad `yb − fy` (body). Bilineárne
/// vzorkovanie.
fn pozadie_s_maskou(k: &mut Kreslic, o: Obrazok, x0: f32, x1: f32, yb: f32, fy: f32) {
    if o.w == 0 || o.h == 0 {
        return;
    }
    let m = k.mierka;
    let (pw, ph) = (k.p.sirka, k.p.vyska);
    let s = (pw as f32 / o.w as f32).max(ph as f32 / o.h as f32);
    let (ox, oy) = ((pw as f32 - o.w as f32 * s) / 2.0, (ph as f32 - o.h as f32 * s) / 2.0);
    let y1 = ((yb * m).ceil().max(0.0) as usize).min(ph);
    let vzorka = |x: usize, y: usize| o.body[y.min(o.h - 1) * o.w + x.min(o.w - 1)];
    let ax: Vec<f32> = (0..pw)
        .map(|px| {
            let u = hladko(((px as f32 + 0.5) / m - x0) / (x1 - x0).max(1.0));
            POZADIE_VLAVO + (POZADIE_VPRAVO - POZADIE_VLAVO) * u
        })
        .collect();
    for py in 0..y1 {
        let ay = hladko((yb - (py as f32 + 0.5) / m) / fy);
        if ay <= 0.0 {
            continue;
        }
        let sy = ((py as f32 + 0.5 - oy) / s - 0.5).clamp(0.0, o.h as f32 - 1.0);
        let (iy, fyy) = (sy as usize, sy.fract());
        for (px, &axp) in ax.iter().enumerate() {
            let a = ay * axp;
            if a <= 0.0 {
                continue;
            }
            let sx = ((px as f32 + 0.5 - ox) / s - 0.5).clamp(0.0, o.w as f32 - 1.0);
            let (ix, fxx) = (sx as usize, sx.fract());
            let hore = zmiesaj(vzorka(ix, iy), vzorka(ix + 1, iy), (fxx * 255.0).round() as u8);
            let dole = zmiesaj(vzorka(ix, iy + 1), vzorka(ix + 1, iy + 1), (fxx * 255.0).round() as u8);
            let f = zmiesaj(hore, dole, (fyy * 255.0).round() as u8);
            let i = py * pw + px;
            k.p.body[i] = zmiesaj(k.p.body[i], f, (a * 255.0).round() as u8);
        }
    }
}
