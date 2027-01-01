//! Domov servera S3 (`GET /home`): bloky v poradí servera – **riadky plagátov** (filmy a seriály na výšku 2 : 3,
//! diely na šírku 16 : 9), **banner** (veľké pozadie s názvom a popisom) a **oznam** (text servera); neznámy druh
//! bloku sa preskočí. Pohyb ovládačom: vľavo a vpravo v riadku (riadok sa posúva), hore a dole medzi riadkami
//! (obrazovka sa posúva nadol, zameraný riadok je celý v bezpečnej ploche); OK otvorí detail.
//!
//! Obrázky: obrazovka si ich pýta ([`DomovS3::potrebne_obrazky`] – viditeľné a najbližšie), hostiteľ ich stiahne,
//! dekóduje ([`super::plagat_z_bajtov`]) a pošle späť ([`UdalostDomovaS3::Obrazok`]); zamknutá položka
//! (rodičovský zámok) sa uloží rovno rozmazaná.

use super::plagat::{Plagat, na_cele_body, na_rozmer, rozmaz};
use super::{AkciaS3, ZiadostObrazka};
use crate::kreslenie::Vzhlad;
use crate::napoveda::{self, Tlacidlo};
use crate::navigacia::Obdlznik;
use crate::s3::kniznica::{pravy, texty_karty};
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use lyra_s3::typy::{Blok, Domov, DruhBloku, DruhPolozky, SuhrnPolozky};
use orchidea_pismo::Platno;
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{
    Rez, StupnicaTv, TV_ZAMERANE_ZVACSENIE, TV_ZAMERANIE_HRUBKA, TV_ZAMERANIE_ODSTUP,
};
use orchidea_vzhlad::prvky_tv::{self, KartaPlagatu, PozadieDomova};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

const H: f32 = 1080.0;

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub enum UdalostDomovaS3 {
    /// nový obsah domova (`GET /home`) – zameranie ostane na tej istej položke, ak ešte je
    Udaje(Box<Domov>),
    /// stiahnutý a dekódovaný obrázok položky `id`
    Obrazok(String, Plagat),
    Kluc(Kluc),
}

/// Druh radu na obrazovke.
#[derive(Debug, Clone, PartialEq)]
enum DruhRadu {
    /// riadok kariet; `na_sirku` = diely (16 : 9)
    Karty {
        na_sirku: bool,
    },
    Banner,
    Oznam(String),
}

/// Rad obrazovky (jeden blok servera).
#[derive(Debug, Clone, PartialEq)]
struct Rad {
    druh: DruhRadu,
    nazov: Option<String>,
    /// nadpis z katalógu textov (záchranné rady, keď server bloky nedal alebo sa nepodarilo ich spárovať)
    kluc_nazvu: Option<&'static str>,
    /// identifikátor bloku pre kartu „Zobraziť všetko“ na konci radu (len rady kariet zo servera)
    vsetko: Option<String>,
    polozky: Vec<String>,
    /// horný a dolný okraj na stránke (s nadpisom a textami pod kartami)
    hore: f32,
    dole: f32,
    /// horný okraj kariet na stránke a rozmer karty
    karty_y: f32,
    karta_w: f32,
    karta_h: f32,
    /// H116: šírka stĺpca karty (plagát v jeho strede, názov v celej šírke) – ako v knižnici
    stlpec_w: f32,
    /// posun riadku doľava (body)
    posun_x: f32,
}

impl Rad {
    /// Krok radu – stĺpec a medzera.
    fn krok(&self, st: &StupnicaTv) -> f32 {
        self.stlpec_w + medzera(st)
    }
}

/// Domov servera S3 – stav a rozloženie.
#[derive(Debug, Clone)]
pub struct DomovS3 {
    /// H62: verzia obrazu – nová pri každej zmene, ktorá môže zmeniť obraz ([`DomovS3::verzia_obrazu`])
    verzia: u64,
    domov: Domov,
    stupnica: StupnicaTv,
    rady: Vec<Rad>,
    /// zameraný rad (len rady s kartami alebo banner) a stĺpec
    zameranie: Option<(usize, usize)>,
    posun_y: f32,
    obrazky: BTreeMap<String, Plagat>,
    /// plagáty kariet pripravené na presný rozmer karty v obrazových bodoch (pôvodné ostávajú – rovnaká položka
    /// môže byť aj v pruhu)
    pripravene: RefCell<BTreeMap<String, Plagat>>,
    /// H57: obrázky bannerov pripravené na rozmer v obrazových bodoch (bez zamerania aj zväčšený) – najviac
    /// [`BANNEROV_V_PAMATI`], najstarší vypadne
    pripravene_bannery: RefCell<Vec<(String, Plagat)>>,
    ziadane: BTreeSet<String>,
    /// **H253 (vlastník 12. 12.: Pokračovať – diel bez obrázka):** diely, ktorých vlastný obrázok prišiel prázdny
    /// (jednofarebný – [`super::je_prazdny`]); ďalšia žiadosť karty len obrázky seriálu
    prazdne_diely: BTreeSet<String>,
    /// **H253:** prišiel prázdny obrázok dielu – hostiteľ si má vypýtať obrázky znova
    znova_ziadosti: bool,
    /// ľavý okraj obsahu (za ľavým menu – `nastav_lavy_okraj`)
    lavy: f32,
    /// zameranie v obsahu (nie v ľavom menu) – [`Self::nastav_aktivny`]
    aktivny: bool,
    /// H57: časti poslednej oblasti `Prekresli` (prázdne = celá oblasť) – [`DomovS3::casti_prekreslenia`]
    casti: Vec<Obdlznik>,
    /// H71: počet zmenených položiek pri poslednej obnove údajov ([`DomovS3::zmien_pri_obnove`])
    zmien: usize,
    /// **H190 D2:** krátke hlásenie vpravo hore (Pridané do Obľúbených …) do ďalšieho klávesu
    hlasenie: Option<&'static str>,
    /// **H215 (bod 6):** riadky Domova z Nastavení S3 – poradie (id bloku, zapnutý); prázdne = poradie servera
    riadky: Vec<(String, bool)>,
}

/// **H394:** rady domova servera, z ktorých berie Domov TV: rad KLÍČa (`lyra_s3::Domov::pridaj_rady_klica`) a rad
/// servera S3 (`core.*` – keď sa bloky servera spárovali, radov KLÍČa niet).
pub const RAD_POKRACOVAT: &str = "orchidea:pokracovat";
pub const RAD_NOVO_FILMY: &str = "orchidea:novo-filmy";
pub const RAD_NOVO_SERIALY: &str = "orchidea:novo-serialy";
pub const RAD_SERVERA_POKRACOVAT: &str = "core.continue";
pub const RAD_SERVERA_NOVE_FILMY: &str = "core.latest_movies";
pub const RAD_SERVERA_NOVE_SERIALY: &str = "core.latest_series";

/// **H394:** najviac titulov v jednom rade Domova TV (ako rad KLÍČa).
pub const NAJVIAC_NA_DOMOVE_TV: usize = lyra_s3::typy::NAJVIAC_V_RADE_KLICA;

/// **H394:** titul Domova TV zo súhrnu položky – film názov a rok; seriál názov a rok (dlaždica celého seriálu);
/// diel ako dlaždica svojho seriálu – názov seriálu a „S02E05“ (označenie dielu ako všade v Kinovni – H253), id
/// zostáva dielu (OK pokračuje v ňom). Priebeh len nepozretého.
pub fn titul_domova_tv(p: &SuhrnPolozky) -> crate::udalosti::TitulDomova {
    let (nazov, podnazov) = match (p.cislo_sezony, p.cislo_dielu) {
        (Some(s), Some(d)) if p.druh == DruhPolozky::Diel => (
            p.serial_nazov.clone().unwrap_or_else(|| super::nazov_polozky(p).to_string()),
            Some(super::kod_dielu(s, d, p.cislo_dielu_do)),
        ),
        // H411: názov, ktorý písmo zobrazí (pôvodný v latinke namiesto nezobraziteľného)
        _ => (super::nazov_polozky(p).to_string(), p.rok.map(|r| r.to_string())),
    };
    crate::udalosti::TitulDomova {
        id: p.id.clone(),
        nazov,
        podnazov,
        priebeh: if p.pouzivatel.pozrete { None } else { p.pouzivatel.priebeh.map(|x| x as f32) },
        zamknute: p.zamknute,
        dostupne: p.dostupne,
    }
}

/// **H394:** kľúč seriálu dielu (id seriálu, inak jeho názov) – jeden seriál je na Domove jedna dlaždica.
fn kluc_serialu(p: &SuhrnPolozky) -> Option<String> {
    if p.druh != DruhPolozky::Diel {
        return None;
    }
    p.serial_id.clone().filter(|s| !s.trim().is_empty()).or_else(|| p.serial_nazov.clone())
}

/// **H394 (vlastník 23. 12. 20:04 a 21:40 – na Domove „odkazy na Kinovnu, ktoré sú rozpozerané … Posledné
/// pridané“; seriál vždy ako celý seriál):** tituly pre rady Domova TV z domova servera `d` (posledný známy – pamäť
/// procesu, po reštarte karta):
///
/// - **Pokračovať v sledovaní** – ten istý zdroj a poradie ako rad Kinovne: rad KLÍČa `orchidea:pokracovat`, inak
///   rad servera `core.continue`, inak prvý rad servera s výlučne rozpozeranými titulmi, inak rozpozerané položky
///   domova pravidlom radu KLÍČa (`lyra_s3::Domov::rozpozerane`). **Seriál je jedna dlaždica** – prvý rozpozeraný diel
///   v poradí radu (plagát seriálu, názov seriálu, „S02E05“), ďalšie diely toho istého seriálu sa vynechajú; OK
///   pokračuje v tom dieli. „Ďalšia epizóda“ je v Kinovni samostatný rad – na Domov nejde.
/// - **Novo pridané** – filmy aj **celé seriály** spolu v poradí pridania ([`lyra_s3::Domov::novo_pridane`] – server
///   radí seriál podľa najnovšieho dielu, neopakuje ho); bez neho (domov z karty spred H394) rady novo pridaných
///   filmov a seriálov striedavo (dátum pridania súhrn nemá – poradie len približné do najbližšej obnovy domova).
///
/// Najviac [`NAJVIAC_NA_DOMOVE_TV`] v každom rade; položky bez súhrnu sa vynechajú.
pub fn tituly_domova_tv(d: &Domov) -> (Vec<crate::udalosti::TitulDomova>, Vec<crate::udalosti::TitulDomova>) {
    let rad =
        |id: &str| d.bloky.iter().find(|b| b.id == id && b.druh == DruhBloku::Riadok).map(|b| &b.polozky);
    let zdroj_pokracovania: Vec<String> = match rad(RAD_POKRACOVAT).or_else(|| rad(RAD_SERVERA_POKRACOVAT)) {
        Some(ids) => ids.clone(),
        None => d
            .bloky
            .iter()
            .find(|b| {
                b.druh == DruhBloku::Riadok
                    && !b.id.starts_with("orchidea:")
                    && d.polozky_bloku(b).next().is_some()
                    && d.polozky_bloku(b).all(lyra_s3::typy::je_rozpozerana)
            })
            .map_or_else(|| d.rozpozerane(), |b| b.polozky.clone()),
    };
    let mut serialy = BTreeSet::new();
    let pokracovat: Vec<_> = zdroj_pokracovania
        .iter()
        .filter_map(|id| d.polozky.get(id))
        .filter(|p| kluc_serialu(p).is_none_or(|k| serialy.insert(k)))
        .take(NAJVIAC_NA_DOMOVE_TV)
        .map(titul_domova_tv)
        .collect();
    let nove: Vec<&String> = if d.novo_pridane.is_empty() {
        let filmy = rad(RAD_NOVO_FILMY).or_else(|| rad(RAD_SERVERA_NOVE_FILMY));
        let serialy = rad(RAD_NOVO_SERIALY).or_else(|| rad(RAD_SERVERA_NOVE_SERIALY));
        let (f, s) = (filmy.map_or(&[][..], |v| v.as_slice()), serialy.map_or(&[][..], |v| v.as_slice()));
        (0..f.len().max(s.len())).flat_map(|i| f.get(i).into_iter().chain(s.get(i))).collect()
    } else {
        d.novo_pridane.iter().collect()
    };
    let mut videne = BTreeSet::new();
    let novinky = nove
        .into_iter()
        .filter_map(|id| d.polozky.get(id))
        .filter(|p| matches!(p.druh, DruhPolozky::Film | DruhPolozky::Serial) && videne.insert(p.id.clone()))
        .take(NAJVIAC_NA_DOMOVE_TV)
        .map(titul_domova_tv)
        .collect();
    (pokracovat, novinky)
}

/// **H394:** žiadosť o plagát titulu `id` pre Domov TV (šírka plagátu Kinovne `sirka` v bodoch): film a seriál vlastný
/// plagát; diel (dlaždica seriálu v Pokračovať) **plagát seriálu**, potom vlastný plagát dielu (seriál bez súhrnu
/// v domove – hneď plagát dielu). Obrázky na šírku (pozadie, záber) nie – karta na výšku by ich zdeformovala. Bez
/// plagátu `None` (náhradná karta s názvom).
pub fn ziadost_plagatu_domova_tv(d: &Domov, id: &str, sirka: f32) -> Option<ZiadostObrazka> {
    let p = d.polozky.get(id)?;
    let serial = (p.druh == DruhPolozky::Diel)
        .then(|| p.serial_id.as_deref().filter(|s| *s != p.id).and_then(|s| d.polozky.get(s)))
        .flatten();
    let kandidati = [serial.map(|s| &s.obrazky.plagat), Some(&p.obrazky.plagat)];
    let mut odkazy: Vec<String> = Vec::new();
    for a in kandidati.into_iter().flatten().flatten() {
        if !a.trim().is_empty() && !odkazy.contains(a) {
            odkazy.push(a.clone());
        }
    }
    let mut odkazy = odkazy.into_iter();
    Some(ZiadostObrazka {
        id: id.to_string(),
        odkaz: odkazy.next()?,
        zalohy: odkazy.collect(),
        sirka: sirka.ceil() as u32,
    })
}

/// **H215:** nadpis z katalógu textov pre rady, ktoré zostaví KLÍČ (`orchidea:…`).
pub fn kluc_radu_domova(id: &str) -> Option<&'static str> {
    match id {
        "orchidea:pokracovat" => Some("s3.domov.pokracovat"),
        "orchidea:dalsi-diel" => Some("s3.domov.dalsi_diel"),
        "orchidea:chcem-vidiet" => Some("s3.domov.chcem_vidiet"),
        "orchidea:novo-filmy" => Some("s3.domov.novo_filmy"),
        "orchidea:novo-serialy" => Some("s3.domov.novo_serialy"),
        _ => None,
    }
}

/// **H222 (nález H221 N1):** blok, ktorý spravuje podokno Domov S3 v Nastaveniach (rad kariet, banner); ostatné
/// (oznam servera) podokno nevidí.
fn spravovany_blok(b: &Blok) -> bool {
    matches!(b.druh, DruhBloku::Riadok | DruhBloku::Banner)
}

/// **H215 (bod 6):** indexy blokov domova v poradí z Nastavení S3. Rady a bannery: najprv uvedené v `volba`
/// (vypnuté preč), potom tie, ktoré voľba nepozná (nové riadky servera), v poradí servera. Prázdna voľba = poradie
/// servera.
///
/// **H222 (nález H221 N1):** bloky, ktoré podokno nespravuje (oznam servera), ostanú **na svojom mieste od
/// začiatku** (to isté poradové číslo ako u servera) – oznam hore ostane hore aj po prvej zmene v podokne, ktoré
/// posiela len rady a bannery. Miesta radov a bannerov sa plnia v poradí voľby; oznam vypnutý vo voľbe
/// (`!id` cez API) sa vynechá.
pub fn poradie_blokov(bloky: &[Blok], volba: &[(String, bool)]) -> Vec<usize> {
    let mut rady: Vec<usize> = volba
        .iter()
        .filter(|(_, zapnuty)| *zapnuty)
        .filter_map(|(id, _)| bloky.iter().position(|b| &b.id == id && spravovany_blok(b)))
        .collect();
    rady.dedup();
    rady.extend(
        (0..bloky.len())
            .filter(|&i| spravovany_blok(&bloky[i]) && !volba.iter().any(|(id, _)| *id == bloky[i].id)),
    );
    let vypnuty = |b: &Blok| volba.iter().any(|(id, zapnuty)| !zapnuty && *id == b.id);
    let mut rady = rady.into_iter();
    let mut v = Vec::with_capacity(bloky.len());
    // miest radov pred terajším blokom u servera a radov už vložených
    let (mut miest, mut vlozenych) = (0, 0);
    for (i, b) in bloky.iter().enumerate() {
        if spravovany_blok(b) {
            miest += 1;
            continue;
        }
        // oznam na svojom mieste: pred ním toľko radov, koľko ich bolo pred ním u servera (keď ich je dosť – vypnuté
        // rady miesto uvoľnia)
        while vlozenych < miest {
            let Some(r) = rady.next() else { break };
            v.push(r);
            vlozenych += 1;
        }
        if !vypnuty(b) {
            v.push(i);
        }
    }
    v.extend(rady);
    v
}

/// **H215:** riadky Domova S3 pre Nastavenia – rady kariet a bannery domova (`d`) v poradí voľby (aj vypnuté),
/// nové bloky na konci zapnuté. Nadpis zo servera; prázdny = obrazovka Nastavení ho vezme z katalógu textov
/// ([`kluc_radu_domova`]), inak id.
pub fn riadky_domova(d: &Domov, volba: &[(String, bool)]) -> Vec<super::RiadokDomova> {
    let riadok = |b: &Blok| matches!(b.druh, DruhBloku::Riadok | DruhBloku::Banner);
    let nadpis = |b: &Blok| b.nazov.clone().filter(|n| !n.trim().is_empty()).unwrap_or_default();
    let mut v: Vec<super::RiadokDomova> = volba
        .iter()
        .filter_map(|(id, zapnuty)| {
            let b = d.bloky.iter().find(|b| &b.id == id && riadok(b))?;
            Some(super::RiadokDomova { id: id.clone(), nadpis: nadpis(b), zapnuty: *zapnuty })
        })
        .collect();
    for b in d.bloky.iter().filter(|b| riadok(b)) {
        if !v.iter().any(|r| r.id == b.id) {
            v.push(super::RiadokDomova { id: b.id.clone(), nadpis: nadpis(b), zapnuty: true });
        }
    }
    v
}

/// H57: najviac toľko pripravených obrázkov bannerov (napr. 2 bannery × bez zamerania a zväčšený).
const BANNEROV_V_PAMATI: usize = 4;

fn medzera(st: &StupnicaTv) -> f32 {
    st.rozmer(18.0)
}

/// H71: blok v kostre domova – (id, druh, nadpis, text, položky s príznakom „diel“).
type KostraBloku = (String, String, Option<String>, Option<String>, Vec<(String, bool)>);

/// H71: položka záchranných radov v kostre – (id, druh, názov, rok).
type ZachrannaPolozka = (String, String, String, Option<u32>);

/// H71: kostra domova – všetko, od čoho závisia rady obrazovky ([`DomovS3::rozloz`]): bloky (id, druh, nadpis,
/// text, položky a či sú diely – karty na šírku) a pri záchranných radoch (žiaden blok s kartami) všetky položky
/// s druhom, názvom a rokom (poradie radov podľa názvu). Rovnaká kostra = tie isté rady s tými istými kartami.
fn kostra_domova(d: &Domov) -> (Vec<KostraBloku>, Vec<ZachrannaPolozka>) {
    let bloky = d
        .bloky
        .iter()
        .map(|b| {
            let polozky = d.polozky_bloku(b).map(|p| (p.id.clone(), p.druh == DruhPolozky::Diel)).collect();
            (b.id.clone(), b.druh.text().to_string(), b.nazov.clone(), b.text.clone(), polozky)
        })
        .collect();
    let zachranne = if d.ma_karty() {
        Vec::new()
    } else {
        d.polozky
            .values()
            .map(|p| (p.id.clone(), p.druh.text().to_string(), p.nazov.clone(), p.rok))
            .collect()
    };
    (bloky, zachranne)
}

impl DomovS3 {
    /// H62 (A 7488953200): verzia obrazu – mení sa pri každej udalosti a nastavení, ktoré môžu zmeniť obraz.
    /// Hostiteľ si pri odchode do zásobníka uloží obraz s verziou; pri návrate s rovnakou verziou ho len prenesie.
    pub fn verzia_obrazu(&self) -> u64 {
        self.verzia
    }

    pub fn novy(domov: Domov, st: StupnicaTv) -> DomovS3 {
        let mut d = DomovS3 {
            verzia: crate::domov::nova_verzia(),
            domov,
            stupnica: st,
            rady: Vec::new(),
            zameranie: None,
            posun_y: 0.0,
            obrazky: BTreeMap::new(),
            pripravene: RefCell::new(BTreeMap::new()),
            pripravene_bannery: RefCell::new(Vec::new()),
            ziadane: BTreeSet::new(),
            prazdne_diely: BTreeSet::new(),
            znova_ziadosti: false,
            lavy: st.okraj_x(),
            aktivny: true,
            casti: Vec::new(),
            zmien: 0,
            hlasenie: None,
            riadky: Vec::new(),
        };
        d.rozloz(None);
        d
    }

    pub fn stupnica(&self) -> &StupnicaTv {
        &self.stupnica
    }

    /// Zameraná položka (identifikátor).
    pub fn zamerana(&self) -> Option<&str> {
        let (r, c) = self.zameranie?;
        self.rady.get(r)?.polozky.get(c).map(|s| s.as_str())
    }

    fn polozka(&self, id: &str) -> Option<&SuhrnPolozky> {
        self.domov.polozky.get(id)
    }

    /// **H190 D2 (bod 4):** zameraný titul (karta radu alebo banner; nie „Zobraziť všetko“) – Ponuka na karte pridá
    /// alebo odoberie Obľúbené bez otvorenia titulu.
    pub fn zamerany_titul(&self) -> Option<&SuhrnPolozky> {
        if !self.aktivny {
            return None;
        }
        self.zamerana().and_then(|id| self.polozka(id))
    }

    /// **H190 D1:** stav Obľúbených titulu `id` sa zmenil (potvrdil server) – karty s ním dostanú alebo stratia ★.
    pub fn nastav_oblubene(&mut self, id: &str, oblubene: bool) -> AkciaS3 {
        match self.domov.polozky.get_mut(id) {
            Some(p) if p.pouzivatel.oblubene != oblubene => p.pouzivatel.oblubene = oblubene,
            _ => return AkciaS3::Nic,
        }
        self.verzia = crate::domov::nova_verzia();
        self.casti.clear();
        let mut oblast: Option<Obdlznik> = None;
        for ri in 0..self.rady.len() {
            for c in 0..self.rady[ri].polozky.len() {
                if self.rady[ri].polozky[c] == id {
                    let o = if self.rady[ri].druh == DruhRadu::Banner {
                        self.pas(ri)
                    } else {
                        self.rozsah(ri, c)
                    };
                    oblast = Some(oblast.map_or(o, |a| a.spoj(&o)));
                }
            }
        }
        oblast.map_or(AkciaS3::Nic, AkciaS3::Prekresli)
    }

    /// **H190 D2:** krátke hlásenie vpravo hore (kľúč textu) do ďalšieho klávesu.
    pub fn ukaz_hlasenie(&mut self, kluc: &'static str) -> AkciaS3 {
        self.verzia = crate::domov::nova_verzia();
        self.casti.clear();
        self.hlasenie = Some(kluc);
        AkciaS3::Prekresli(self.oblast_hlasenia())
    }

    /// **H497:** hlásenie preč (detail, na ktorý sa čakalo, prišiel).
    pub fn zrus_hlasenie(&mut self) {
        if self.hlasenie.take().is_some() {
            self.verzia = crate::domov::nova_verzia();
            self.casti.clear();
        }
    }

    /// **H215 (bod 6):** riadky Domova z Nastavení S3 (poradie, vypnuté) – pri zmene nové rozloženie, zameranie ostane
    /// na tej istej položke, ak je. Vracia, či sa obraz zmenil (vtedy prekresliť celý obsah).
    pub fn nastav_riadky(&mut self, riadky: Vec<(String, bool)>) -> bool {
        if riadky == self.riadky {
            return false;
        }
        self.riadky = riadky;
        self.verzia = crate::domov::nova_verzia();
        self.casti.clear();
        let predtym = self.zamerana().map(String::from);
        self.rozloz(predtym);
        true
    }

    /// **H215:** riadky tohto domova pre Nastavenia S3 (poradie a vypnuté podľa terajšej voľby).
    pub fn riadky_nastaveni(&self) -> Vec<super::RiadokDomova> {
        riadky_domova(&self.domov, &self.riadky)
    }

    /// **H190 D2:** hlásenie na obrazovke (skúšky).
    pub fn hlasenie(&self) -> Option<&'static str> {
        self.hlasenie
    }

    /// **H190 D2:** pás hlásenia – pilulka vpravo hore nad radmi (aj pri posunutom domove).
    fn oblast_hlasenia(&self) -> Obdlznik {
        let st = &self.stupnica;
        let h = st.rozmer(64.0).max(st.text.velkost * 1.6);
        let x0 = self.lavy.max(pravy(st) - st.rozmer(900.0));
        Obdlznik::novy(x0 - 16.0, st.akcia_y() - 16.0, pravy(st) - x0 + 32.0, h + 32.0)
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

    /// **H224:** zameranie je v obsahu ([`Self::nastav_aktivny`]) – verziu obrazu nemení.
    pub fn je_aktivny(&self) -> bool {
        self.aktivny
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
        let id = self.zamerana().map(str::to_string);
        self.rozloz(id);
    }

    /// Rozloží rady na stránku.
    fn rozloz(&mut self, predtym: Option<String>) {
        let lavy = self.lavy;
        let st = self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let text = st.text.velkost;
        let mut y = st.akcia_y() + st.nadpis.velkost + r(40.0);
        let mut rady = Vec::new();
        // H116: plagát aj stĺpec ako v knižnici pri tom istom ľavom okraji (plagát 1 : 1, názov v celom stĺpci)
        let mriezka = crate::s3::kniznica::mriezka_kniznice(&st, lavy);
        let nadpis_radu = |b: &Blok| b.nazov.clone().filter(|n| !n.trim().is_empty());
        // rady, ktoré zostaví KLÍČ, keď sa bloky servera nespárujú (id `orchidea:…` – F 7456956623): nadpis
        // z katalógu textov
        let kluc_radu = |b: &Blok| kluc_radu_domova(&b.id);
        // rad kariet s nadpisom (od servera alebo z katalógu textov)
        let rad_kariet = |nazov: Option<String>,
                          kluc_nazvu: Option<&'static str>,
                          vsetko: Option<String>,
                          polozky: Vec<String>,
                          y: &mut f32| {
            let hore = *y;
            let na_sirku = polozky
                .iter()
                .all(|id| self.domov.polozky.get(id).is_some_and(|p| p.druh == DruhPolozky::Diel));
            // kompaktné karty (zásada vlastníka 6. 12. 16:46 – plocha využitá naplno; väčšie písmo zväčší všetko);
            // plagáty v šírke karty knižnice pri tom istom ľavom okraji (H60 – jeden plagát pre domov, knižnicu
            // aj Moje zoznamy, kreslený 1 : 1), 2 : 3 ako v knižnici
            let (kw, kh, sw) = if na_sirku {
                (r(240.0), r(135.0), r(240.0))
            } else {
                let kw = mriezka.karta_w;
                (kw, (kw * 1.5).floor(), mriezka.stlpec_w)
            };
            if nazov.is_some() || kluc_nazvu.is_some() {
                *y += text + r(24.0);
            }
            // miesto pre zväčšenie a rámik pri zameraní, dva riadky názvu a rok (H116)
            let karty_y = *y + kh * 0.025 + 12.0;
            let pod = prvky_tv::TextyKarty::vyska_pod_kartou(st.nazov_karty(), st.rok_karty(), kh);
            *y = karty_y + kh + pod;
            Rad {
                druh: DruhRadu::Karty { na_sirku },
                nazov,
                kluc_nazvu,
                vsetko,
                polozky,
                hore,
                dole: *y,
                karty_y,
                karta_w: kw,
                karta_h: kh,
                stlpec_w: sw,
                posun_x: 0.0,
            }
        };
        // H215: riadky v poradí z Nastavení S3, vypnuté preč
        let poradie = poradie_blokov(&self.domov.bloky, &self.riadky);
        for b in poradie.iter().map(|&i| &self.domov.bloky[i]) {
            let polozky: Vec<String> = self.domov.polozky_bloku(b).map(|p| p.id.clone()).collect();
            let hore = y;
            match &b.druh {
                DruhBloku::Riadok if !polozky.is_empty() => {
                    rady.push(rad_kariet(nadpis_radu(b), kluc_radu(b), Some(b.id.clone()), polozky, &mut y));
                }
                DruhBloku::Banner if !polozky.is_empty() => {
                    // H208: zväčšený banner (zameranie) aj s rámikom ostane na obrazovke – pri malom okraji akcie
                    // (televízor bez orezania) je o rezervu užší z oboch strán
                    let w = pravy(&st) - lavy;
                    let ram = TV_ZAMERANIE_ODSTUP + TV_ZAMERANIE_HRUBKA;
                    let volne = st.akcia_x() - st.okraje.x as f32;
                    let d =
                        ((w * (TV_ZAMERANE_ZVACSENIE - 1.0) / 2.0 + ram - volne).max(0.0) / 4.0).ceil() * 4.0;
                    let kh = r(300.0).min(H - 2.0 * st.akcia_y() - r(120.0));
                    let karty_y = y + 12.0 + kh * 0.025;
                    y = karty_y + kh + 12.0 + kh * 0.025;
                    rady.push(Rad {
                        druh: DruhRadu::Banner,
                        nazov: nadpis_radu(b),
                        kluc_nazvu: None,
                        vsetko: None,
                        polozky: polozky[..1].to_vec(),
                        hore,
                        dole: y,
                        karty_y,
                        karta_w: w - 2.0 * d,
                        karta_h: kh,
                        stlpec_w: w,
                        posun_x: 0.0,
                    });
                }
                DruhBloku::Oznam => {
                    let Some(t) = b.text.clone().or_else(|| b.nazov.clone()).filter(|t| !t.trim().is_empty())
                    else {
                        continue;
                    };
                    // oznam: najviac dva riadky textu na tmavom paneli
                    let h = r(40.0) + text + prvky_tv::rozstup_riadkov(st.text);
                    y += h;
                    rady.push(Rad {
                        druh: DruhRadu::Oznam(t),
                        nazov: None,
                        kluc_nazvu: None,
                        vsetko: None,
                        polozky: Vec::new(),
                        hore,
                        dole: y,
                        karty_y: hore,
                        karta_w: pravy(&st) - lavy,
                        karta_h: h,
                        stlpec_w: pravy(&st) - lavy,
                        posun_x: 0.0,
                    });
                }
                _ => continue,
            }
            y += r(32.0);
        }
        // záchranné rady (skúška na 02, 6. 12.: server dal 278 položiek, ale žiadny blok sa na ne nenamapoval –
        // obrazovka ostala prázdna): keď niet radu s kartami, všetky položky po druhoch, v radoch podľa názvu
        if !rady.iter().any(|r| !r.polozky.is_empty()) && !self.domov.polozky.is_empty() {
            let mut skupiny: [(&'static str, Vec<&SuhrnPolozky>); 4] = [
                ("s3.kniznica.filmy", Vec::new()),
                ("s3.kniznica.serialy", Vec::new()),
                ("s3.domov.diely", Vec::new()),
                ("s3.domov.ostatne", Vec::new()),
            ];
            for p in self.domov.polozky.values() {
                let i = match p.druh {
                    DruhPolozky::Film => 0,
                    DruhPolozky::Serial => 1,
                    DruhPolozky::Diel => 2,
                    _ => 3,
                };
                skupiny[i].1.push(p);
            }
            for (kluc, mut v) in skupiny {
                if v.is_empty() {
                    continue;
                }
                v.sort_by_cached_key(|p| (p.nazov.to_lowercase(), p.rok, p.id.clone()));
                let polozky = v.into_iter().map(|p| p.id.clone()).collect();
                rady.push(rad_kariet(None, Some(kluc), None, polozky, &mut y));
                y += r(32.0);
            }
        }
        self.rady = rady;
        // zameranie: tá istá položka, inak prvá
        let najdi = |id: &str| {
            self.rady
                .iter()
                .enumerate()
                .find_map(|(ri, rad)| rad.polozky.iter().position(|p| p == id).map(|c| (ri, c)))
        };
        self.zameranie = predtym
            .as_deref()
            .and_then(najdi)
            .or_else(|| self.rady.iter().position(|r| !r.polozky.is_empty()).map(|ri| (ri, 0)));
        if let Some((ri, c)) = self.zameranie {
            self.posun_riadku(ri, c);
        }
        self.posun_y = self.posun_y_pre(self.zameranie.map(|z| z.0));
    }

    /// Počet zamerateľných stĺpcov radu – položky a karta „Zobraziť všetko“ na konci (A 7456077686).
    fn stlpcov(&self, ri: usize) -> usize {
        let r = &self.rady[ri];
        r.polozky.len() + usize::from(r.vsetko.is_some() && !r.polozky.is_empty())
    }

    /// Posun obrazovky nadol pre zameraný rad (postreh vlastníka 7. 12. 20:48): stránka stojí, kým je rad celý
    /// v bezpečnej ploche – presúva sa len zameranie. Rad mimo nej: nad ňou príde hore (na prvej obrazovke posun 0),
    /// pod ňou sa stránka posunie o najmenej celých radov, aby bol celý viditeľný (horný rad je vždy celý).
    fn posun_y_pre(&self, rad: Option<usize>) -> f32 {
        let Some(r) = rad.and_then(|r| self.rady.get(r)) else { return 0.0 };
        let (yh, yd, p) = (self.stupnica.akcia_y(), H - self.stupnica.akcia_y(), self.posun_y);
        if r.hore - p >= yh - 0.5 && r.dole - p <= yd + 0.5 {
            return p;
        }
        if r.dole <= yd + 0.5 {
            return 0.0;
        }
        if r.hore - p < yh {
            return r.hore - yh;
        }
        self.rady
            .iter()
            .map(|q| q.hore - yh)
            .filter(|&n| n > p && r.dole - n <= yd + 0.5)
            .fold(r.hore - yh, f32::min)
    }

    /// Poloha karty stĺpca `c` v rade (na stránke, pred posunom nadol).
    fn karta(&self, ri: usize, c: usize) -> Obdlznik {
        let r = &self.rady[ri];
        let x = self.lavy + c as f32 * r.krok(&self.stupnica) - r.posun_x
            + ((r.stlpec_w - r.karta_w) / 2.0).round();
        Obdlznik::novy(x, r.karty_y, r.karta_w, r.karta_h)
    }

    /// H116: ľavý okraj stĺpca karty `o` radu `ri` (karta je v jeho strede).
    fn stlpec_x(&self, ri: usize, o: Obdlznik) -> f32 {
        let r = &self.rady[ri];
        o.x - ((r.stlpec_w - r.karta_w) / 2.0).round()
    }

    /// Posunie riadok tak, aby bola karta `c` celá v bezpečnej ploche (posun len po celých kartách).
    fn posun_riadku(&mut self, ri: usize, c: usize) -> bool {
        let st = self.stupnica;
        let r = &mut self.rady[ri];
        let (krok, g) = (r.krok(&st), medzera(&st));
        let sirka = pravy(&self.stupnica) - self.lavy;
        let x = c as f32 * krok;
        let stary = r.posun_x;
        if x < r.posun_x {
            r.posun_x = x;
        } else if x + r.stlpec_w > r.posun_x + sirka {
            let kariet = ((sirka + g) / krok).floor().max(1.0);
            r.posun_x = (c as f32 + 1.0 - kariet).max(0.0) * krok;
        }
        r.posun_x != stary
    }

    /// Obdĺžnik na obrazovke (po posune nadol).
    fn na_obrazovke(&self, o: Obdlznik) -> Obdlznik {
        Obdlznik::novy(o.x, o.y - self.posun_y, o.w, o.h)
    }

    /// Rozsah karty na obrazovke – zväčšenie, rámik, tieň a texty pod kartou.
    fn rozsah(&self, ri: usize, c: usize) -> Obdlznik {
        let r = &self.rady[ri];
        if r.druh == DruhRadu::Banner {
            return self.pas(ri);
        }
        let o = self.na_obrazovke(self.karta(ri, c));
        let (x, d) = (self.stlpec_x(ri, o), 56.0);
        Obdlznik::novy(x - d, o.y - d, r.stlpec_w.max(o.w) + 2.0 * d, (r.dole - r.karty_y) + 2.0 * d)
    }

    /// Pás nadpisu radu na obrazovke (H116: názov zameranej karty v ňom už nie je – je celý pod plagátom).
    fn pas_nadpisu(&self, ri: usize) -> Obdlznik {
        let st = &self.stupnica;
        let h = st.text.velkost * (orchidea_pismo::HORE - orchidea_pismo::DOLE);
        Obdlznik::novy(0.0, self.rady[ri].hore - self.posun_y - 16.0, self.stupnica.sirka_plochy, h + 32.0)
    }

    /// Pás radu na obrazovke.
    fn pas(&self, ri: usize) -> Obdlznik {
        let r = &self.rady[ri];
        Obdlznik::novy(0.0, r.hore - self.posun_y - 24.0, self.stupnica.sirka_plochy, r.dole - r.hore + 48.0)
    }

    fn cela(&self) -> AkciaS3 {
        AkciaS3::Prekresli(Obdlznik::novy(0.0, 0.0, self.stupnica.sirka_plochy, H))
    }

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostDomovaS3) -> AkciaS3 {
        self.verzia = crate::domov::nova_verzia();
        self.casti.clear();
        match u {
            UdalostDomovaS3::Udaje(d) => {
                if *d == self.domov {
                    return AkciaS3::Nic;
                }
                let predtym = self.zamerana().map(String::from);
                self.domov = *d;
                self.rozloz(predtym);
                self.cela()
            }
            UdalostDomovaS3::Obrazok(id, p) => {
                // H253: diel, ktorého vlastný obrázok prišiel prázdny (sivý zástupný) – raz znova len s obrázkami
                // seriálu (druhý prázdny sa už prijme – žiadne opakovanie dookola)
                if !self.prazdne_diely.contains(&id)
                    && let Some(s) = self.domov.polozky.get(&id)
                    && s.druh == DruhPolozky::Diel
                    && super::je_prazdny(&p)
                    && !self.odkazy_serialu(s, false).is_empty()
                {
                    self.prazdne_diely.insert(id.clone());
                    self.ziadane.remove(&id);
                    self.znova_ziadosti = true;
                    return AkciaS3::Nic;
                }
                let p = if self.polozka(&id).is_some_and(|s| s.zamknute) { rozmaz(&p) } else { p };
                self.pripravene.borrow_mut().remove(&id);
                self.pripravene_bannery.borrow_mut().retain(|(i, _)| *i != id);
                self.obrazky.insert(id.clone(), p);
                // prekresliť karty s touto položkou (môže byť vo viacerých radoch)
                let mut oblast: Option<Obdlznik> = None;
                for ri in 0..self.rady.len() {
                    for c in 0..self.rady[ri].polozky.len() {
                        if self.rady[ri].polozky[c] == id {
                            let o = if self.rady[ri].druh == DruhRadu::Banner {
                                self.pas(ri)
                            } else {
                                self.rozsah(ri, c)
                            };
                            oblast = Some(oblast.map_or(o, |a| a.spoj(&o)));
                        }
                    }
                }
                oblast.map_or(AkciaS3::Nic, AkciaS3::Prekresli)
            }
            UdalostDomovaS3::Kluc(k) => {
                let a = self.kluc(k);
                // H190 D2: hlásenie do ďalšieho klávesu
                if self.hlasenie.take().is_none() {
                    return a;
                }
                let p = self.oblast_hlasenia();
                match a {
                    AkciaS3::Nic => AkciaS3::Prekresli(p),
                    AkciaS3::Prekresli(o) => {
                        if !self.casti.is_empty() && !self.casti.contains(&p) {
                            self.casti.push(p);
                        }
                        AkciaS3::Prekresli(o.spoj(&p))
                    }
                    a => a,
                }
            }
        }
    }

    /// **H71 (A, 7. 12. 2026 – server médií sa otvorí okamžite):** obnova údajov na pozadí – domov sa ukázal
    /// z pamäte a server poslal čerstvé údaje. Zameranie a posun ostanú. Vráti, čo prekresliť:
    /// - **nič** – obsah rovnaký; adresy obrázkov s novým podpisom (tá istá cesta) sa len prevezmú – obrázky, ktoré
    ///   ešte nie sú, sa ďalej pýtajú s novými adresami;
    /// - **len zmenené karty** ([`Self::casti_prekreslenia`], len na obrazovke) – tie isté rady s tými istými
    ///   položkami (iný názov, priebeh, odznak, nový plagát – ten sa vypýta znova);
    /// - **celú obrazovku** – iné rady (nová alebo chýbajúca položka, iné poradie, iný nadpis).
    pub fn obnov_udaje(&mut self, d: Domov) -> AkciaS3 {
        self.zmien = 0;
        if d == self.domov {
            return AkciaS3::Nic;
        }
        let zmenene = self.zabudni_zmenene_obrazky(&d);
        // zmenené + nové + odobraté položky (do záznamu – „zmien Z“)
        let nove = d.polozky.keys().filter(|id| !self.domov.polozky.contains_key(*id)).count();
        let odobrate = self.domov.polozky.keys().filter(|id| !d.polozky.contains_key(*id)).count();
        self.zmien = zmenene.len() + nove + odobrate;
        if kostra_domova(&d) != kostra_domova(&self.domov) {
            self.zmien = self.zmien.max(1);
            self.verzia = crate::domov::nova_verzia();
            self.casti.clear();
            let predtym = self.zamerana().map(String::from);
            self.domov = d;
            self.rozloz(predtym);
            return self.cela();
        }
        self.domov = d;
        if zmenene.is_empty() {
            return AkciaS3::Nic;
        }
        self.verzia = crate::domov::nova_verzia();
        self.casti.clear();
        let obrazovka = Obdlznik::novy(0.0, 0.0, self.stupnica.sirka_plochy, H);
        let mut oblast: Option<Obdlznik> = None;
        for ri in 0..self.rady.len() {
            for c in 0..self.rady[ri].polozky.len() {
                if !zmenene.contains(&self.rady[ri].polozky[c]) {
                    continue;
                }
                // karta (banner celý pás)
                let kusy = [self.rozsah_bez_nadpisu(ri, c)];
                for o in kusy.into_iter().filter(|o| o.prekryva(&obrazovka)) {
                    if !self.casti.contains(&o) {
                        self.casti.push(o);
                    }
                    oblast = Some(oblast.map_or(o, |a| a.spoj(&o)));
                }
            }
        }
        oblast.map_or(AkciaS3::Nic, AkciaS3::Prekresli)
    }

    /// **H71:** počet zmenených položiek pri poslednej [`Self::obnov_udaje`] (zmenený súhrn okrem podpisu adries,
    /// nové a odobraté); 0 = obsah rovnaký. Iné rady bez zmeny položky (poradie, nadpis) sa rátajú ako 1.
    pub fn zmien_pri_obnove(&self) -> usize {
        self.zmien
    }

    /// H71: položky, ktorých súhrn sa v `d` zmenil (okrem podpisu adries obrázkov); obrázok s inou cestou sa
    /// zabudne (vypýta sa znova).
    fn zabudni_zmenene_obrazky(&mut self, d: &Domov) -> BTreeSet<String> {
        let cesta = |a: &Option<String>| a.as_deref().map(|x| x.split('?').next().unwrap_or(x).to_string());
        let mut zmenene = BTreeSet::new();
        for (id, nova) in &d.polozky {
            let Some(stara) = self.domov.polozky.get(id) else { continue };
            if stara == nova {
                continue;
            }
            let (a, b) = (&stara.obrazky, &nova.obrazky);
            let iny_obrazok =
                [(&a.plagat, &b.plagat), (&a.pozadie, &b.pozadie), (&a.zaber, &b.zaber), (&a.logo, &b.logo)]
                    .iter()
                    .any(|(x, y)| cesta(x) != cesta(y));
            let mut bez_adries = stara.clone();
            bez_adries.obrazky = nova.obrazky.clone();
            if iny_obrazok {
                self.obrazky.remove(id);
                self.pripravene.borrow_mut().remove(id);
                self.pripravene_bannery.borrow_mut().retain(|(i, _)| i != id);
            }
            if iny_obrazok || bez_adries != *nova {
                zmenene.insert(id.clone());
            }
        }
        zmenene
    }

    fn kluc(&mut self, k: Kluc) -> AkciaS3 {
        let Some((ri, c)) = self.zameranie else {
            return if k == Kluc::Spat { AkciaS3::Zavriet } else { AkciaS3::Nic };
        };
        let nove = match k {
            Kluc::Vlavo if c > 0 => Some((ri, c - 1)),
            Kluc::Vpravo if c + 1 < self.stlpcov(ri) => Some((ri, c + 1)),
            Kluc::Hore | Kluc::Dole => {
                let smer: isize = if k == Kluc::Hore { -1 } else { 1 };
                let mut r = ri as isize + smer;
                while r >= 0 && (r as usize) < self.rady.len() && self.rady[r as usize].polozky.is_empty() {
                    r += smer;
                }
                if r < 0 || r as usize >= self.rady.len() {
                    None
                } else {
                    // stĺpec najbližší stredu zameranej karty na obrazovke
                    let r = r as usize;
                    let stred = self.karta(ri, c).x + self.rady[ri].karta_w / 2.0;
                    let n = self.stlpcov(r);
                    let cc = (0..n)
                        .min_by(|&a, &b| {
                            let d =
                                |i: usize| (self.karta(r, i).x + self.rady[r].karta_w / 2.0 - stred).abs();
                            d(a).total_cmp(&d(b))
                        })
                        .unwrap_or(0);
                    Some((r, cc))
                }
            }
            Kluc::Ok => {
                return match self.rady[ri].polozky.get(c) {
                    Some(id) => AkciaS3::Otvor(id.clone()),
                    // karta „Zobraziť všetko“ – celý rad ako mriežka (hostiteľ podľa bloku)
                    None => self.rady[ri].vsetko.clone().map_or(AkciaS3::Nic, AkciaS3::ZobrazVsetko),
                };
            }
            Kluc::Spat => return AkciaS3::Zavriet,
            _ => None,
        };
        let Some((nr, nc)) = nove else { return AkciaS3::Nic };
        let stara = self.rozsah(ri, c);
        self.zameranie = Some((nr, nc));
        let posunuty_riadok = self.posun_riadku(nr, nc);
        let posun_y = self.posun_y_pre(Some(nr));
        if posun_y != self.posun_y {
            self.posun_y = posun_y;
            return self.cela();
        }
        let nova = if posunuty_riadok { self.pas(nr) } else { self.rozsah(nr, nc) };
        // H57: časti – karty (s rezervou na zväčšenie a tieň); H116: pás nadpisu radu už nie (názov zameranej karty
        // je pod plagátom)
        self.casti = vec![self.rozsah_bez_nadpisu(ri, c)];
        let nove = [if posunuty_riadok { self.pas(nr) } else { self.rozsah_bez_nadpisu(nr, nc) }];
        for o in nove {
            if !self.casti.contains(&o) {
                self.casti.push(o);
            }
        }
        AkciaS3::Prekresli(stara.spoj(&nova))
    }

    /// Rozsah karty bez pásu nadpisu (banner = celý pás radu).
    fn rozsah_bez_nadpisu(&self, ri: usize, c: usize) -> Obdlznik {
        let r = &self.rady[ri];
        if r.druh == DruhRadu::Banner {
            return self.pas(ri);
        }
        let o = self.na_obrazovke(self.karta(ri, c));
        let d = 56.0;
        Obdlznik::novy(o.x - d, o.y - d, o.w + 2.0 * d, (r.dole - r.karty_y) + 2.0 * d)
    }

    /// Kam karta stĺpca `c` radu `ri` naozaj kreslí (s textami pod ňou): zameraná so zväčšením a tieňom.
    fn kresba_karty(&self, ri: usize, c: usize, zamerana: bool) -> Obdlznik {
        let r = &self.rady[ri];
        let o = self.na_obrazovke(self.karta(ri, c));
        let (x, d) = (self.stlpec_x(ri, o), if zamerana { 56.0 } else { 4.0 });
        Obdlznik::novy(x - d, o.y - d, r.stlpec_w.max(o.w) + 2.0 * d, (r.dole - r.karty_y) + 2.0 * d)
    }

    /// H57: časti poslednej oblasti `Prekresli` – zmenené body ležia len v nich (pri pohybe stará a nová karta
    /// a pásy nadpisov radov). Prázdne = celá oblasť. Platí do ďalšej udalosti.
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

    /// **H224 (vlastník 11. 12.: diel bez obrázka – „nech tam dá obrázok celého seriálu“):** adresy obrázka karty
    /// položky `p` v poradí skúšania. Vlastný obrázok podľa radu (banner: pozadie, plagát; diely na šírku: záber,
    /// pozadie; inak plagát); **diel** potom obrázky svojho seriálu (súhrn seriálu v údajoch domova – hostiteľ ho
    /// doplní): na šírku najprv pozadie seriálu (obdĺžnik naležato), potom plagát; karta na výšku najprv plagát
    /// seriálu (obraz sa do karty natiahne – plagát sedí tvarom). Nič z toho → náhradná karta.
    fn odkazy_obrazka(&self, druh: &DruhRadu, p: &SuhrnPolozky) -> Vec<String> {
        let o = &p.obrazky;
        // H253: vlastný obrázok dielu prišiel prázdny – len obrázky seriálu
        let mut v: Vec<Option<&String>> = match druh {
            _ if self.prazdne_diely.contains(&p.id) => Vec::new(),
            DruhRadu::Banner => vec![o.pozadie.as_ref(), o.plagat.as_ref()],
            DruhRadu::Karty { na_sirku: true } => vec![o.zaber.as_ref(), o.pozadie.as_ref()],
            _ => vec![o.plagat.as_ref()],
        };
        let serial = self.odkazy_serialu(p, matches!(druh, DruhRadu::Karty { na_sirku: false }));
        let mut odkazy: Vec<String> = Vec::new();
        for a in v.drain(..).flatten().chain(serial.iter()) {
            if !a.trim().is_empty() && !odkazy.contains(a) {
                odkazy.push(a.clone());
            }
        }
        odkazy
    }

    /// **H224, H253:** obrázky seriálu dielu `p` (súhrn seriálu v údajoch domova) – na výšku plagát, potom pozadie,
    /// inak pozadie, potom plagát; nie diel alebo seriál v údajoch nie je → prázdne.
    fn odkazy_serialu(&self, p: &SuhrnPolozky, na_vysku: bool) -> Vec<String> {
        if p.druh != DruhPolozky::Diel {
            return Vec::new();
        }
        let Some(s) = p.serial_id.as_deref().filter(|s| *s != p.id).and_then(|s| self.domov.polozky.get(s))
        else {
            return Vec::new();
        };
        let so = &s.obrazky;
        let v = if na_vysku { [&so.plagat, &so.pozadie] } else { [&so.pozadie, &so.plagat] };
        v.into_iter().flatten().filter(|a| !a.trim().is_empty()).cloned().collect()
    }

    /// **H253:** prišiel prázdny obrázok dielu – obrázky treba vypýtať znova (obrázok seriálu); raz po každom takom.
    pub fn znova_ziadosti(&mut self) -> bool {
        std::mem::take(&mut self.znova_ziadosti)
    }

    /// **H224:** žiadosť o obrázok karty `id` v rade `rad` – prvá adresa a zálohy ([`Self::odkazy_obrazka`]);
    /// položka bez súhrnu alebo bez obrázka → `None` (náhradná karta).
    fn ziadost_obrazka(&self, rad: &Rad, id: &str) -> Option<ZiadostObrazka> {
        let p = self.domov.polozky.get(id)?;
        let mut odkazy = self.odkazy_obrazka(&rad.druh, p).into_iter();
        let odkaz = odkazy.next()?;
        Some(ZiadostObrazka {
            id: id.to_string(),
            odkaz,
            zalohy: odkazy.collect(),
            sirka: rad.karta_w.ceil() as u32,
        })
    }

    /// Obrázky, ktoré ešte chýbajú: karty na obrazovke a dve za okrajom riadku; každý sa pýta raz. `sirka` je
    /// v bodoch – hostiteľ ju vynásobí mierkou obrazovky.
    pub fn potrebne_obrazky(&mut self) -> Vec<ZiadostObrazka> {
        self.verzia = crate::domov::nova_verzia();
        let mut v = Vec::new();
        for ri in 0..self.rady.len() {
            let pas = self.pas(ri);
            if pas.y + pas.h < 0.0 || pas.y > H {
                continue;
            }
            let rad = &self.rady[ri];
            let krok = rad.krok(&self.stupnica);
            let od = (rad.posun_x / krok).floor() as usize;
            let kariet = ((pravy(&self.stupnica) - self.lavy) / krok).ceil() as usize + 2;
            for id in rad.polozky.iter().skip(od).take(kariet) {
                if self.obrazky.contains_key(id) || self.ziadane.contains(id) {
                    continue;
                }
                if let Some(z) = self.ziadost_obrazka(rad, id) {
                    v.push(z);
                }
            }
        }
        for z in &v {
            self.ziadane.insert(z.id.clone());
        }
        v
    }

    /// H42 (A): zabudne, ktoré obrázky si už vypýtala – ďalšie `potrebne_*` vráti **všetky** chýbajúce viditeľné
    /// (a najbližšie) v poradí obrazovky; hostiteľ (služba plagátov KLÍČA) tak dostane celý zoznam s prioritou
    /// a zruší, čo už nie je potrebné. Obrázky, ktoré už má, ostanú.
    pub fn zabudni_ziadosti(&mut self) {
        self.verzia = crate::domov::nova_verzia();
        self.ziadane.clear();
    }

    /// H58 (A): obrázky na **predčítanie** (nižšia priorita, len do pamäte hostiteľa) – v radoch na obrazovke
    /// ďalšie karty za tými z [`Self::potrebne_obrazky`] (o šírku obrazovky), potom prvé karty dvoch radov pod
    /// obrazovkou. H65 (A 7491027490 – ďalšie hostiteľ berie len z karty do RAM): potom druhá šírka obrazovky
    /// a ďalšie dva rady pod. Bez tých, čo už sú alebo sú vypýtané; nič nemení.
    pub fn predcitanie_obrazkov(&self) -> Vec<ZiadostObrazka> {
        let mut v = Vec::new();
        for (faza, rady_pod) in [(1, 1..=2), (2, 3..=4)] {
            self.predcitanie_fazy(&mut v, faza, rady_pod);
        }
        v
    }

    /// Jedna fáza predčítania: v radoch na obrazovke `faza`-tá šírka obrazovky za viditeľnými kartami, z radov
    /// pod obrazovkou tie s poradím `rady_pod` (prvé karty).
    fn predcitanie_fazy(
        &self,
        v: &mut Vec<ZiadostObrazka>,
        faza: usize,
        rady_pod: std::ops::RangeInclusive<usize>,
    ) {
        let mut pod = 0;
        for ri in 0..self.rady.len() {
            let pas = self.pas(ri);
            if pas.y + pas.h < 0.0 {
                continue;
            }
            let rad = &self.rady[ri];
            let krok = rad.krok(&self.stupnica);
            let kariet = ((pravy(&self.stupnica) - self.lavy) / krok).ceil() as usize + 2;
            let (od, n) = if pas.y > H {
                pod += 1;
                if pod > *rady_pod.end() {
                    break;
                }
                if !rady_pod.contains(&pod) {
                    continue;
                }
                ((rad.posun_x / krok).floor() as usize, kariet)
            } else {
                ((rad.posun_x / krok).floor() as usize + faza * kariet, kariet)
            };
            for id in rad.polozky.iter().skip(od).take(n) {
                if self.obrazky.contains_key(id) || self.ziadane.contains(id) {
                    continue;
                }
                if let Some(z) = self.ziadost_obrazka(rad, id) {
                    v.push(z);
                }
            }
        }
    }

    /// Prvky na obrazovke (karty a banner) – pre skúšky a hostiteľa.
    pub fn karty_na_obrazovke(&self) -> Vec<(String, Obdlznik)> {
        let mut v = Vec::new();
        for (ri, r) in self.rady.iter().enumerate() {
            for (c, id) in r.polozky.iter().enumerate() {
                v.push((id.clone(), self.na_obrazovke(self.karta(ri, c))));
            }
        }
        v
    }

    /// **H462 – stav pre robota na meranie:** id radov (blok servera alebo KLÍČa – napr. `core.continue`,
    /// `orchidea:novo-filmy`; banner a oznam `-`), zameraný rad a stĺpec, kariet v zameranom rade a koľko z nich je
    /// celých na obrazovke (vodorovne).
    pub fn stav_pre_robota(&self) -> (Vec<String>, Option<(usize, usize)>, usize, usize) {
        let idy = self.rady.iter().map(|r| r.vsetko.clone().unwrap_or_else(|| "-".into())).collect();
        let (v_rade, viditelnych) = match self.zameranie {
            Some((r, _)) => {
                let n = self.rady[r].polozky.len();
                let vid = (0..n)
                    .filter(|&c| {
                        let o = self.na_obrazovke(self.karta(r, c));
                        o.x >= 0.0 && o.x + o.w <= crate::s3::kniznica::pravy(&self.stupnica) + 1.0
                    })
                    .count();
                (n, vid)
            }
            None => (0, 0),
        };
        (idy, self.zameranie, v_rade, viditelnych)
    }

    /// Zameraný rad a stĺpec.
    pub fn zameranie(&self) -> Option<(usize, usize)> {
        self.zameranie
    }

    /// Obdĺžnik zameranej karty na obrazovke.
    pub fn zamerana_karta(&self) -> Option<Obdlznik> {
        let (r, c) = self.zameranie?;
        Some(self.na_obrazovke(self.karta(r, c)))
    }

    /// Nakreslí obrazovku v mierke `mierka`.
    /// **Fronta C bod 1:** riadok nápovedy domova Kinovne – skrytá skratka ☰ obľúbené na karte (KLÍČ H190 D2)
    /// a Späť (predošlá obrazovka, inak zavrie Kinovňu – KLÍČ R440). Stály (nadpis je len pri obrazovke bez posunu).
    pub fn riadok_napovedy(&self) -> Vec<(Tlacidlo, &'static str)> {
        vec![(Tlacidlo::Ponuka, "napoveda.oblubene"), (Tlacidlo::Spat, "napoveda.spat")]
    }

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
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        prvky_tv::pozadie_domova(k, t, PozadieDomova::Farebne, None, st.okraje);
        let (yh, yd) = (st.akcia_y(), H - st.akcia_y());
        if self.posun_y == 0.0
            && dnu(Obdlznik::novy(0.0, 0.0, self.stupnica.sirka_plochy, yh + st.nadpis.velkost * 1.6))
        {
            let nadpis = texty::text(j, "s3.domov.nadpis");
            k.text(nadpis, self.lavy, yh + st.nadpis.velkost, st.nadpis, t.text);
            // fronta C bod 1: riadok nápovedy vpravo v riadku nadpisu (stály – pri pohybe po kartách sa nemení)
            let x0 = self.lavy + k.sirka(nadpis, st.nadpis) + st.rozmer(48.0);
            let polozky = self.riadok_napovedy();
            napoveda::kresli_pri_nadpise(
                k,
                v,
                st,
                x0,
                pravy(st),
                yh + st.nadpis.velkost,
                st.nadpis,
                &polozky,
            );
        }
        // zameranie na obrazovke – bez neho, keď je zamerané ľavé menu
        let zameranie = if self.aktivny { self.zameranie } else { None };
        // H170 (vlastník 9. 12., bod 23): rady sa kreslia len vpravo od ľavého menu – posunutý rad plagátov
        // nezalezie pod menu (ako mriežka Filmov a Seriálov, ktorá sa vodorovne neposúva)
        let orez = k.orez();
        k.nastav_orez(Some(self.orez_radov(k)));
        for (ri, rad) in self.rady.iter().enumerate() {
            let (hore, dole) = (rad.hore - self.posun_y, rad.dole - self.posun_y);
            if dole < 0.0 || hore > H {
                continue;
            }
            // celý rad v bezpečnej ploche = s textami; rad pod ňou len naznačený (obrázky bez textu, tlmené)
            let cely = hore >= yh - 0.5 && dole <= yd + 0.5;
            if !cely && hore < yh {
                continue;
            }
            match &rad.druh {
                DruhRadu::Oznam(text) => {
                    if cely && dnu(self.pas(ri)) {
                        oznam(k, v, st, text, Obdlznik::novy(self.lavy, hore, rad.karta_w, rad.karta_h));
                    }
                }
                DruhRadu::Banner => {
                    let id = &rad.polozky[0];
                    let o = self.na_obrazovke(self.karta(ri, 0));
                    if dnu(self.pas(ri)) {
                        self.banner(k, v, id, o, cely && zameranie == Some((ri, 0)), !cely);
                    }
                }
                DruhRadu::Karty { .. } => {
                    let nazov = rad.nazov.as_deref().or(rad.kluc_nazvu.map(|kl| texty::text(j, kl)));
                    // nadpis aj pri rade naznačenom pod okrajom, keď sa sám zmestí – je jasné, ku ktorej
                    // kategórii plagáty patria (postreh vlastníka 6. 12. 13:39)
                    let z = hore + st.text.velkost;
                    let nadpis_vidno = z - orchidea_pismo::DOLE * st.text.velkost <= yd + 0.5;
                    // H116 (vlastník 8. 12.: „netreba ho tam písať, názov je na posteri“): v pase nadpisu len nadpis
                    // radu – celý názov zameranej karty je pod plagátom (stĺpec širší ako plagát, dva riadky)
                    if nadpis_vidno
                        && let Some(n) = nazov
                        && dnu(self.pas_nadpisu(ri))
                    {
                        k.text(n, self.lavy, z, st.text, t.text);
                    }
                    for (c, id) in rad.polozky.iter().enumerate() {
                        let o = self.na_obrazovke(self.karta(ri, c));
                        if o.x + o.w < 0.0 || o.x > self.stupnica.sirka_plochy {
                            continue;
                        }
                        // karta za okrajom bezpečnej plochy – len obrázok
                        let cela_karta = o.x >= self.lavy - 0.5 && o.x + o.w <= pravy(&self.stupnica) + 0.5;
                        let z = cely && zameranie == Some((ri, c));
                        if dnu(self.kresba_karty(ri, c, z)) {
                            let texty = texty_karty(st, self.stlpec_x(ri, o), rad.stlpec_w.max(o.w));
                            self.karta_polozky(k, v, j, id, o, texty, z, !(cely && cela_karta));
                        }
                    }
                    if self.stlpcov(ri) > rad.polozky.len() {
                        let c = rad.polozky.len();
                        let o = self.na_obrazovke(self.karta(ri, c));
                        let z = cely && zameranie == Some((ri, c));
                        if o.x + o.w >= 0.0
                            && o.x <= self.stupnica.sirka_plochy
                            && dnu(self.kresba_karty(ri, c, z))
                        {
                            let cela_karta =
                                o.x >= self.lavy - 0.5 && o.x + o.w <= pravy(&self.stupnica) + 0.5;
                            karta_vsetko(k, v, st, o, z, !(cely && cela_karta));
                        }
                    }
                }
            }
        }
        k.nastav_orez(orez);
        // H190 D2: hlásenie – pilulka vpravo hore nad radmi
        if let Some(hl) = self.hlasenie
            && dnu(self.oblast_hlasenia())
        {
            let r = |b: f32| st.rozmer(b);
            let o = self.oblast_hlasenia();
            let (y, h) = (o.y + 16.0, o.h - 32.0);
            let max_w = o.w - 32.0;
            let txt = super::detail::skrat(k, texty::text(j, hl), max_w - 2.0 * r(28.0), st.text);
            let w = k.sirka(&txt, st.text) + 2.0 * r(28.0);
            let x = pravy(st) - w;
            k.obdlznik(x, y, w, h, h / 2.0, t.plocha_vyssia);
            k.text(
                &txt,
                x + r(28.0),
                orchidea_vzhlad::kreslic::zakladna_v_strede(y, h, st.text),
                st.text,
                t.text,
            );
        }
    }

    /// **H170:** orezanie kreslenia radov (obrazové body x0, y0, x1, y1) – od pravého okraja podložky ľavého menu
    /// (ľavý okraj obsahu − r(20), `LaveMenu::sirka`), v rámci orezania hostiteľa.
    fn orez_radov(&self, k: &Kreslic) -> (usize, usize, usize, usize) {
        let x0 = ((self.lavy - self.stupnica.rozmer(20.0)).max(0.0) * k.mierka).floor() as usize;
        let (a0, b0, a1, b1) = k.orez().unwrap_or((0, 0, k.p.sirka, k.p.vyska));
        (a0.max(x0), b0, a1, b1)
    }

    #[allow(clippy::too_many_arguments)]
    fn karta_polozky(
        &self,
        k: &mut Kreslic,
        v: &Vzhlad,
        j: Jazyk,
        id: &str,
        o: Obdlznik,
        texty: prvky_tv::TextyKarty,
        zamerana: bool,
        bez_textu: bool,
    ) {
        let (t, st) = (v.tema, &self.stupnica);
        let Some(p) = self.polozka(id) else { return };
        let stitky = stitky(j, p);
        // karta na celé obrazové body a plagát pripravený na jej rozmer – vnútro sa len kopíruje
        let o = na_cele_body(o, k.mierka);
        let (pw, ph) = ((o.w * k.mierka).round() as usize, (o.h * k.mierka).round() as usize);
        let mut pripravene = self.pripravene.borrow_mut();
        if let Some(pl) = self.obrazky.get(id)
            && pripravene.get(id).is_none_or(|q| (q.w, q.h) != (pw, ph))
        {
            pripravene.insert(id.to_string(), na_rozmer(pl, pw, ph));
        }
        let (nazov, podnazov) = nazov_a_podnazov(k, j, p, texty.w, texty.podnazov);
        let karta = KartaPlagatu {
            obraz: pripravene.get(id).map(|p| p.obrazok()),
            nazov: &nazov,
            podnazov: podnazov.as_deref(),
            priebeh: if p.pouzivatel.pozrete { None } else { p.pouzivatel.priebeh.map(|x| x as f32) },
            stitky: [stitky.first().map(|s| s.as_str()), stitky.get(1).map(|s| s.as_str())],
            tlmena: !p.dostupne,
        };
        prvky_tv::karta_plagatu_v_stlpci(
            k,
            t,
            &karta,
            (o.x, o.y, o.w, o.h),
            st.popis,
            texty,
            zamerana,
            bez_textu,
        );
        // H190 D2: ★ na karte v Obľúbených
        if p.pouzivatel.oblubene {
            super::plagat::hviezda_oblubenych(k, t, st, (o.x, o.y, o.w, o.h), zamerana);
        }
    }

    fn banner(&self, k: &mut Kreslic, v: &Vzhlad, id: &str, o: Obdlznik, zamerany: bool, bez_textu: bool) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let Some(p) = self.polozka(id) else { return };
        let stitky = stitky(j, p);
        let (nazov, podnazov) = nazov_a_podnazov(k, j, p, o.w * 0.55, st.text);
        // H57: banner na celé obrazové body a obrázok pripravený na jeho rozmer (aj zväčšený pri zameraní) – kreslenie
        // ho len skopíruje (zmenšovanie obrázka bolo ~69 % času domova S3, A 7483156962)
        let m = k.mierka;
        let o = na_cele_body(o, m);
        let (_, _, zw, zh) = prvky_tv::zvacseny_na_body(o.x, o.y, o.w, o.h, zamerany, m);
        let (pw, ph) = ((zw * m).round() as usize, (zh * m).round() as usize);
        let mut bannery = self.pripravene_bannery.borrow_mut();
        let i = self.obrazky.get(id).map(|pl| {
            match bannery.iter().position(|(i, q)| i == id && (q.w, q.h) == (pw, ph)) {
                Some(i) => i,
                None => {
                    if bannery.len() >= BANNEROV_V_PAMATI {
                        bannery.remove(0);
                    }
                    bannery.push((id.to_string(), na_rozmer(pl, pw, ph)));
                    bannery.len() - 1
                }
            }
        });
        let b = prvky_tv::Banner {
            obraz: i.map(|i| bannery[i].1.obrazok()),
            nazov: &nazov,
            podnazov: podnazov.as_deref(),
            popis: p.popis.as_deref(),
            stitky: [stitky.first().map(|s| s.as_str()), stitky.get(1).map(|s| s.as_str())],
            tlmeny: !p.dostupne,
        };
        prvky_tv::banner(k, t, &b, o.x, o.y, o.w, o.h, st.nadpis, st.text, zamerany, bez_textu);
    }
}

/// Štítky karty: len stav – zámok a chýbajúci súbor. **H194** (vlastník 10. 12. 17:33 na 02: „DV P8“, „AAC 2.0“,
/// „EAC3 5.1“ ešte na plagátoch filmov a všetkých epizód – „všetko odstrániť, na plagátoch nič“): **žiadne odznaky
/// kvality** servera (zvuk, HDR / DV, rozlíšenie, kodek …) na kartách ani na banneroch – kvalita je len v detaile
/// titulu. (H170 odstránil len rozlíšenie.)
pub(crate) fn stitky(j: Jazyk, p: &SuhrnPolozky) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    if p.zamknute {
        v.push(texty::text(j, "s3.polozka.zamknute").to_string());
    }
    if !p.dostupne {
        v.push(texty::text(j, "s3.polozka.chyba").to_string());
    }
    v
}

/// Názov a podnázov karty. Diel: názov seriálu a „S2 · D3 · názov dielu“ (bez názvu dielu, keď sa nezmestí do
/// šírky `w`); film a seriál: názov a rok.
/// Karta „Zobraziť všetko“ na konci radu: sklenená plocha v tvare karty, ikona mriežky a text v strede; zameraná
/// je o 5 % väčšia, s akcentom a rámikom ako ostatné karty.
fn karta_vsetko(k: &mut Kreslic, v: &Vzhlad, st: &StupnicaTv, o: Obdlznik, zamerana: bool, bez_textu: bool) {
    use orchidea_vzhlad::miery::{R_VELKE, TV_ZAMERANE_ZVACSENIE};
    let (t, j) = (v.tema, v.jazyk);
    let q = if zamerana { TV_ZAMERANE_ZVACSENIE } else { 1.0 };
    let (w, h) = (o.w * q, o.h * q);
    let (x, y) = (o.x - (w - o.w) / 2.0, o.y - (h - o.h) / 2.0);
    if zamerana {
        k.tien(x, y, w, h, R_VELKE, 24.0, t.tien.max(4));
    }
    let vypln =
        if zamerana { orchidea_pismo::zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha_vyssia };
    k.obdlznik(x, y, w, h, R_VELKE, vypln);
    k.lem_svetla(x, y, w, h, R_VELKE, 1.5, 0xFFFFFF, if t.tmava { 60 } else { 150 });
    let s = (w.min(h) * 0.28).min(st.rozmer(72.0));
    let riadky = prvky_tv::dva_riadky_v_sirke(k, texty::text(j, "s3.domov.vsetko"), w - 24.0, st.popis);
    let text_h = riadky.len() as f32 * prvky_tv::rozstup_riadkov(st.popis);
    let y0 = y + (h - s - st.rozmer(16.0) - text_h) / 2.0;
    k.ikona(orchidea_vzhlad::ikony::Ikona::Katalog, x + (w - s) / 2.0, y0, s, t.text);
    if !bez_textu {
        let mut z = y0 + s + st.rozmer(16.0) + st.popis.velkost;
        for r in riadky {
            k.text_v_strede(&r, x, w, z, st.popis, t.text);
            z += prvky_tv::rozstup_riadkov(st.popis);
        }
    }
    if zamerana {
        prvky_tv::zameranie(k, t, x, y, w, h, R_VELKE);
    }
}

pub(crate) fn nazov_a_podnazov(
    k: &Kreslic,
    _j: Jazyk,
    p: &SuhrnPolozky,
    w: f32,
    rez: Rez,
) -> (String, Option<String>) {
    match (p.cislo_sezony, p.cislo_dielu) {
        (Some(s), Some(d)) => {
            // H253: „S01E01“ – [`super::kod_dielu`]
            let diel = super::kod_dielu(s, d, p.cislo_dielu_do);
            match &p.serial_nazov {
                Some(serial) => {
                    let s_nazvom = format!("{diel} · {}", super::nazov_polozky(p));
                    let pn = if k.sirka(&s_nazvom, rez) <= w { s_nazvom } else { diel };
                    (serial.clone(), Some(pn))
                }
                None => (super::nazov_polozky(p).to_string(), Some(diel)),
            }
        }
        // H411: názov, ktorý písmo zobrazí ([`super::nazov_polozky`])
        _ => (super::nazov_polozky(p).to_string(), p.rok.map(|r| r.to_string())),
    }
}

/// Oznam servera: tmavý panel s textom (najviac dva riadky).
fn oznam(k: &mut Kreslic, v: &Vzhlad, st: &StupnicaTv, text: &str, o: Obdlznik) {
    let t = v.tema;
    let r = |b: f32| st.rozmer(b);
    prvky_tv::panel(k, t, o.x, o.y, o.w, o.h, None, st.text);
    let riadky: Vec<String> = prvky_tv::zalom(k, text, o.w - r(64.0), st.text).into_iter().take(2).collect();
    let rozstup = prvky_tv::rozstup_riadkov(st.text);
    let vyska = st.text.velkost + (riadky.len().max(1) - 1) as f32 * rozstup;
    let mut z = o.y + (o.h - vyska) / 2.0 + st.text.velkost;
    for riadok in &riadky {
        k.text(riadok, o.x + r(32.0), z, st.text, t.text);
        z += rozstup;
    }
}
