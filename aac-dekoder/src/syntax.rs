//! **Syntax AAC-LC** (D4b-1): `raw_data_block`, prvky SCE/CPE/LFE, `ics_info`, `section_data`,
//! `scale_factor_data`, `pulse_data`, `tns_data`, `spectral_data`; preskočenie DSE, FIL a PCE.
//!
//! Podľa opisu verejného návrhu MPEG **N2203** (= ISO/IEC JTC1/SC29 N2603, FCD 14496-3, 1998) vlastnými
//! slovami (vlákno A, 4. 12. 2026) – tabuľky syntaxe 1-15 až 1-36, dekódovanie kap. 2.3 a 3.x. Huffmanove knihy
//! a pásma sú v [`tabulky`](crate::tabulky) (P3). Poznámky z textu:
//! - **`ics_info`** je v N2203 poškodená: pri dlhých oknách sa za `max_sfb` číta **jeden** bit
//!   (`predictor_data_present`) a musí byť 0; druhý bit pre `common_window` z FCD sa nečíta \[H – overí
//!   rozhodca na tokoch\].
//! - `gain_control_data_present` musí byť 0 (len profil SSR), `pulse_data` len pri dlhých oknách.
//! - CCE (kanál väzby) zatiaľ nie – `MimoRozsahu` (v bežných tokoch LC sa takmer nevyskytuje \[H\]).
//! - Energia šumu (PNS) sa ukladá v doméne škálovacieho faktora bez posunu (prvá hodnota 9 bitov − 256 od
//!   `global_gain`); posun 90 podľa textu alebo 100 ([`POSUN_SUMU`](crate::spektrum::POSUN_SUMU)) rozhodne
//!   rozhodca v CI.
//!
//! Spektrum sa ukladá **po oknách** (`128·w + k`), z prekladaného poradia skupín v toku.

use orchidea_jadro::{Chyba, Vysledok};

use crate::banka::{DLZKA_RAMCA, KRATKE_OKNO, SekvenciaOkien, TvarOkna};
use crate::bity::Bity;
use crate::spektrum::tns::{FilterTns, MAX_FILTROV, OknoTns};
use crate::spektrum::{KNIHA_INTENZITA, KNIHA_INTENZITA_PROTIFAZA, KNIHA_SUM, SkupinyOkien};
use crate::tabulky::{
    self, BITY_DLZKY_SEKCIE_DLHE, BITY_DLZKY_SEKCIE_KRATKE, BITY_KNIHY_SEKCIE, BITY_TNS_DLHE,
    BITY_TNS_KRATKE, KNIHA_VYHRADENA, dekoduj_rozdiel_sf, kniha_spektra, swb_offset,
};

/// Krok polí údajov o pásmach na skupinu (najviac pásiem dlhého okna – 51 pri 32 kHz).
pub const KROK: usize = 51;
/// Najviac skupín okien (8 krátkych okien).
pub const SKUPIN: usize = 8;

fn poskodene(co: &str) -> Chyba {
    Chyba::PoskodeneData(format!("AAC: {co}"))
}

fn mimo(co: &str) -> Chyba {
    Chyba::MimoRozsahu(format!("AAC: {co} zatiaľ nie"))
}

/// `ics_info`: okná, tvar, `max_sfb` a skupiny krátkych okien.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct IcsInfo {
    pub sekvencia: SekvenciaOkien,
    pub tvar: TvarOkna,
    pub max_sfb: usize,
    /// dĺžky skupín (krátke okná), inak `[1]`
    pub dlzky_skupin: [u8; SKUPIN],
    pub pocet_skupin: usize,
}

impl IcsInfo {
    pub fn kratke(&self) -> bool {
        self.sekvencia == SekvenciaOkien::OsemKratkych
    }

    pub fn skupiny(&self) -> Vysledok<SkupinyOkien> {
        if self.kratke() {
            SkupinyOkien::kratke(&self.dlzky_skupin[..self.pocet_skupin])
                .map_err(|e| poskodene(&e.to_string()))
        } else {
            Ok(SkupinyOkien::dlhe())
        }
    }

    /// Hranice pásiem okna pre frekvenciu (`None` = frekvencia bez tabuľky v zdroji).
    pub fn hranice(&self, index_frekvencie: u8) -> Vysledok<&'static [u16]> {
        swb_offset(index_frekvencie, self.kratke())
            .ok_or_else(|| mimo(&format!("vzorkovacia frekvencia s indexom {index_frekvencie}")))
    }
}

/// Hranice pásiem dlhého a krátkeho okna (`swb_offset`), z ktorých syntax berie počet koeficientov sekcií
/// a horné `max_sfb`. Bežne podľa indexu frekvencie ([`Pasma::pre_index`]); **háčik merania** (H22): príklad
/// `zmeraj_pasma` dosadí kandidátne hranice zvonka a hľadá tie, s ktorými každý rámec konformančného toku
/// sedí do posledného bitu – inak syntax od vzorkovacej frekvencie nezávisí.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pasma<'a> {
    /// `swb_offset_long_window` (dlhé okno, štart, stop): `num_swb + 1` hraníc od 0
    pub dlhe: &'a [u16],
    /// `swb_offset_short_window` (EIGHT_SHORT)
    pub kratke: &'a [u16],
}

impl Pasma<'static> {
    /// Tabuľky podľa `sampling_frequency_index`; `MimoRozsahu`, ak tabuľka v zdroji nie je.
    pub fn pre_index(index_frekvencie: u8) -> Vysledok<Pasma<'static>> {
        match (swb_offset(index_frekvencie, false), swb_offset(index_frekvencie, true)) {
            (Some(dlhe), Some(kratke)) => Ok(Pasma { dlhe, kratke }),
            _ => Err(mimo(&format!("vzorkovacia frekvencia s indexom {index_frekvencie}"))),
        }
    }
}

impl<'a> Pasma<'a> {
    /// Hranice pre okno: `kratke` = EIGHT_SHORT_SEQUENCE, inak dlhé okno.
    pub fn okna(&self, kratke: bool) -> &'a [u16] {
        if kratke { self.kratke } else { self.dlhe }
    }
}

/// `ics_info` (N2203 tab. 1-25, opis kap. 7).
pub fn citaj_ics_info(b: &mut Bity, index_frekvencie: u8) -> Vysledok<IcsInfo> {
    citaj_ics_info_s(b, &Pasma::pre_index(index_frekvencie)?)
}

/// `ics_info` s hranicami pásiem zvonka (pozri [`Pasma`]); z nich len horná hranica `max_sfb` (`num_swb`).
pub fn citaj_ics_info_s(b: &mut Bity, pasma: &Pasma<'_>) -> Vysledok<IcsInfo> {
    let _vyhradeny = b.bit()?;
    let sekvencia = SekvenciaOkien::z_bitov(b.citaj(2)? as u8);
    let tvar = TvarOkna::z_bitu(b.citaj(1)? as u8);
    let mut i = IcsInfo { sekvencia, tvar, ..IcsInfo::default() };
    let pocet_pasiem = pasma.okna(i.kratke()).len().saturating_sub(1);
    if i.kratke() {
        i.max_sfb = b.citaj(4)? as usize;
        let zoskupenie = b.citaj(7)?;
        // bit 6 − w: 1 = okno w + 1 pribudne do poslednej skupiny, 0 = nová skupina
        i.dlzky_skupin[0] = 1;
        i.pocet_skupin = 1;
        for w in 0..7 {
            if zoskupenie & (1 << (6 - w)) != 0 {
                i.dlzky_skupin[i.pocet_skupin - 1] += 1;
            } else {
                i.dlzky_skupin[i.pocet_skupin] = 1;
                i.pocet_skupin += 1;
            }
        }
    } else {
        i.max_sfb = b.citaj(6)? as usize;
        i.dlzky_skupin[0] = 1;
        i.pocet_skupin = 1;
        if b.bit()? {
            return Err(mimo("predikcia (profil Main) alebo LTP"));
        }
    }
    if i.max_sfb > pocet_pasiem {
        return Err(poskodene(&format!("max_sfb {} > {pocet_pasiem} pásiem", i.max_sfb)));
    }
    Ok(i)
}

/// Údaje jedného kanála (`individual_channel_stream`).
#[derive(Debug, Clone)]
pub struct Kanal {
    pub global_gain: u8,
    pub ics: IcsInfo,
    /// kniha pásma `[g · KROK + sfb]`
    pub knihy: [u8; SKUPIN * KROK],
    /// škálovací faktor, poloha intenzity alebo energia šumu `[g · KROK + sfb]`
    pub hodnoty: [i16; SKUPIN * KROK],
    /// TNS po oknách (`None` = bez TNS)
    pub tns: Option<[OknoTns; SKUPIN]>,
    /// kvanty po oknách (`128·w + k`)
    pub kvanty: [i32; DLZKA_RAMCA],
    /// rámec mal `pulse_data`
    pub pulzy: bool,
}

impl Default for Kanal {
    fn default() -> Kanal {
        Kanal {
            global_gain: 0,
            ics: IcsInfo::default(),
            knihy: [0; SKUPIN * KROK],
            hodnoty: [0; SKUPIN * KROK],
            tns: None,
            kvanty: [0; DLZKA_RAMCA],
            pulzy: false,
        }
    }
}

/// `section_data` (tab. 1-27, opis kap. 9).
fn citaj_sekcie(b: &mut Bity, ics: &IcsInfo, k: &mut Kanal) -> Vysledok<()> {
    let bity_dlzky = if ics.kratke() { BITY_DLZKY_SEKCIE_KRATKE } else { BITY_DLZKY_SEKCIE_DLHE };
    let unik = (1u32 << bity_dlzky) - 1;
    for g in 0..ics.pocet_skupin {
        let mut sfb = 0;
        while sfb < ics.max_sfb {
            let kniha = b.citaj(BITY_KNIHY_SEKCIE)? as u8;
            if kniha == KNIHA_VYHRADENA {
                return Err(poskodene("vyhradená kniha 12"));
            }
            let mut dlzka = 0usize;
            loop {
                let p = b.citaj(bity_dlzky)?;
                dlzka += p as usize;
                if p != unik {
                    break;
                }
            }
            if dlzka == 0 || sfb + dlzka > ics.max_sfb {
                return Err(poskodene("sekcia presahuje max_sfb"));
            }
            k.knihy[g * KROK + sfb..g * KROK + sfb + dlzka].fill(kniha);
            sfb += dlzka;
        }
    }
    Ok(())
}

/// `scale_factor_data` (tab. 1-28, opis kap. 10): tri oddelené reťazce rozdielov.
fn citaj_skalovacie_faktory(b: &mut Bity, ics: &IcsInfo, k: &mut Kanal) -> Vysledok<()> {
    let mut sf = i32::from(k.global_gain);
    let mut poloha = 0i32;
    let mut energia = i32::from(k.global_gain);
    let mut prvy_sum = true;
    for g in 0..ics.pocet_skupin {
        for sfb in 0..ics.max_sfb {
            let i = g * KROK + sfb;
            let v = match k.knihy[i] {
                0 => 0,
                KNIHA_INTENZITA | KNIHA_INTENZITA_PROTIFAZA => {
                    poloha += dekoduj_rozdiel_sf(b)?;
                    poloha
                }
                KNIHA_SUM => {
                    if prvy_sum {
                        prvy_sum = false;
                        energia += b.citaj(tabulky::BITY_PCM_SUMU)? as i32 - tabulky::POSUN_PCM_SUMU;
                    } else {
                        energia += dekoduj_rozdiel_sf(b)?;
                    }
                    energia
                }
                _ => {
                    sf += dekoduj_rozdiel_sf(b)?;
                    if !(0..=255).contains(&sf) {
                        return Err(poskodene(&format!("škálovací faktor {sf}")));
                    }
                    sf
                }
            };
            k.hodnoty[i] = i16::try_from(v).map_err(|_| poskodene("hodnota pásma mimo rozsah"))?;
        }
    }
    Ok(())
}

/// Pulzy (tab. 1-32, kap. 11): `(pulse_start_sfb, [(posun, veľkosť)])`.
type Pulzy = (usize, [(u8, u8); 4], usize);

fn citaj_pulzy(b: &mut Bity) -> Vysledok<Pulzy> {
    let pocet = b.citaj(2)? as usize + 1;
    let start = b.citaj(6)? as usize;
    let mut p = [(0u8, 0u8); 4];
    for x in p.iter_mut().take(pocet) {
        *x = (b.citaj(5)? as u8, b.citaj(4)? as u8);
    }
    Ok((start, p, pocet))
}

/// `tns_data` (tab. 1-29, kap. 12).
fn citaj_tns(b: &mut Bity, ics: &IcsInfo) -> Vysledok<[OknoTns; SKUPIN]> {
    let bity = if ics.kratke() { BITY_TNS_KRATKE } else { BITY_TNS_DLHE };
    let okien = if ics.kratke() { 8 } else { 1 };
    let mut okna = [OknoTns::default(); SKUPIN];
    for okno in okna.iter_mut().take(okien) {
        let n = b.citaj(bity.pocet_filtrov)? as usize;
        if n > MAX_FILTROV {
            return Err(poskodene("priveľa filtrov TNS"));
        }
        okno.pocet_filtrov = n as u8;
        if n == 0 {
            continue;
        }
        let coef_res = b.citaj(1)? as u8;
        okno.rozlisenie = OknoTns::rozlisenie_z_bitu(coef_res);
        for f in okno.filtre.iter_mut().take(n) {
            *f = FilterTns {
                dlzka: b.citaj(bity.dlzka)? as u8,
                rad: b.citaj(bity.rad)? as u8,
                ..FilterTns::default()
            };
            if f.rad == 0 {
                continue;
            }
            f.nadol = b.bit()?;
            f.kompresia = b.bit()?;
            let bitov = u32::from(okno.rozlisenie) - u32::from(f.kompresia);
            for c in f.koeficienty.iter_mut().take(f.rad as usize) {
                *c = b.citaj(bitov)? as u8;
            }
        }
    }
    Ok(okna)
}

/// `spectral_data` (tab. 1-31, kap. 13): n-tice v prekladanom poradí skupiny → kvanty po oknách.
fn citaj_spektrum(b: &mut Bity, ics: &IcsInfo, hranice: &[u16], k: &mut Kanal) -> Vysledok<()> {
    k.kvanty.fill(0);
    let mut prvy_okno = 0usize;
    let mut skupina = [0i32; DLZKA_RAMCA];
    for g in 0..ics.pocet_skupin {
        let dlzka_skupiny = ics.dlzky_skupin[g] as usize;
        // posuny pásiem v prekladanom poradí skupiny (šírka pásma × počet okien)
        let mut sfb = 0;
        let mut zaciatok_pasma = 0usize;
        while sfb < ics.max_sfb {
            let kniha = k.knihy[g * KROK + sfb];
            let mut koniec = sfb;
            while koniec < ics.max_sfb && k.knihy[g * KROK + koniec] == kniha {
                koniec += 1;
            }
            let sirka = |s: usize| (hranice[s + 1] - hranice[s]) as usize * dlzka_skupiny;
            let dlzka: usize = (sfb..koniec).map(sirka).sum();
            if let Some(kn) = kniha_spektra(kniha) {
                let rozmer = kn.rozmer as usize;
                let mut i = zaciatok_pasma;
                while i < zaciatok_pasma + dlzka {
                    let n = kn.citaj_ntici(b)?;
                    skupina[i..i + rozmer].copy_from_slice(&n[..rozmer]);
                    i += rozmer;
                }
            } else {
                skupina[zaciatok_pasma..zaciatok_pasma + dlzka].fill(0);
            }
            zaciatok_pasma += dlzka;
            sfb = koniec;
        }
        // prekladané → po oknách: pásmo sfb, okno win skupiny
        let mut z = 0usize;
        for sfb in 0..ics.max_sfb {
            let (od, sirka) = (hranice[sfb] as usize, (hranice[sfb + 1] - hranice[sfb]) as usize);
            for win in 0..dlzka_skupiny {
                let w = prvy_okno + win;
                let ciel = if ics.kratke() { w * KRATKE_OKNO + od } else { od };
                k.kvanty[ciel..ciel + sirka].copy_from_slice(&skupina[z..z + sirka]);
                z += sirka;
            }
        }
        prvy_okno += dlzka_skupiny;
    }
    Ok(())
}

/// `individual_channel_stream(common_window, 0)` (tab. 1-26, kap. 8). `spolocne` = `ics_info` z CPE.
pub fn citaj_kanal(
    b: &mut Bity,
    spolocne: Option<&IcsInfo>,
    index_frekvencie: u8,
    k: &mut Kanal,
) -> Vysledok<()> {
    citaj_kanal_s(b, spolocne, &Pasma::pre_index(index_frekvencie)?, k)
}

/// Časť `individual_channel_stream` pred `spectral_data`: `global_gain`, `ics_info`, sekcie, škálovacie faktory,
/// pulzy, TNS a bit `gain_control_data_present`. Od hraníc pásiem závisí len kontrola `max_sfb`.
fn hlava_kanala(
    b: &mut Bity,
    spolocne: Option<&IcsInfo>,
    pasma: &Pasma<'_>,
    k: &mut Kanal,
) -> Vysledok<Option<Pulzy>> {
    k.global_gain = b.citaj(8)? as u8;
    k.ics = match spolocne {
        Some(i) => *i,
        None => citaj_ics_info_s(b, pasma)?,
    };
    let ics = k.ics;
    k.knihy.fill(0);
    k.hodnoty.fill(0);
    citaj_sekcie(b, &ics, k)?;
    citaj_skalovacie_faktory(b, &ics, k)?;
    let pulzy = if b.bit()? {
        if ics.kratke() {
            return Err(poskodene("pulzy pri krátkych oknách"));
        }
        Some(citaj_pulzy(b)?)
    } else {
        None
    };
    k.tns = if b.bit()? { Some(citaj_tns(b, &ics)?) } else { None };
    if b.bit()? {
        return Err(mimo("gain_control_data (profil SSR)"));
    }
    Ok(pulzy)
}

/// Len časť kanála pred `spectral_data` (pozri [`citaj_kanal_s`]) – **háčik merania** (H22): z kníh sekcií
/// v `k.knihy` príklad `zmeraj_pasma` zistí, ktoré hranice pásiem rámec potrebuje, skôr než ich dosadí.
pub fn citaj_hlavu_kanala(
    b: &mut Bity,
    spolocne: Option<&IcsInfo>,
    pasma: &Pasma<'_>,
    k: &mut Kanal,
) -> Vysledok<()> {
    hlava_kanala(b, spolocne, pasma, k).map(|_| ())
}

/// `individual_channel_stream` s hranicami pásiem zvonka (pozri [`Pasma`]) – inak rovnaké ako [`citaj_kanal`].
pub fn citaj_kanal_s(
    b: &mut Bity,
    spolocne: Option<&IcsInfo>,
    pasma: &Pasma<'_>,
    k: &mut Kanal,
) -> Vysledok<()> {
    let pulzy = hlava_kanala(b, spolocne, pasma, k)?;
    let ics = k.ics;
    let hranice = pasma.okna(ics.kratke());
    // spoločné `ics_info` z CPE mohlo prejsť kontrolou s inými hranicami (len pri háčiku merania)
    if hranice.len() <= ics.max_sfb {
        return Err(poskodene(&format!(
            "max_sfb {} > {} pásiem",
            ics.max_sfb,
            hranice.len().saturating_sub(1)
        )));
    }
    citaj_spektrum(b, &ics, hranice, k)?;
    k.pulzy = pulzy.is_some();
    // pulzy na celočíselných kvantoch pred inverznou kvantizáciou (len dlhé okno)
    if let Some((start, p, pocet)) = pulzy {
        let mut i = *hranice.get(start).ok_or_else(|| poskodene("pulse_start_sfb mimo pásiem"))? as usize;
        for &(posun, velkost) in p.iter().take(pocet) {
            i += posun as usize;
            let q = k.kvanty.get_mut(i).ok_or_else(|| poskodene("pulz mimo spektra"))?;
            if *q > 0 {
                *q += i32::from(velkost);
            } else {
                *q -= i32::from(velkost);
            }
        }
    }
    Ok(())
}

/// `ms_mask_present` a `ms_used` (CPE so spoločným oknom).
pub fn citaj_ms(b: &mut Bity, ics: &IcsInfo, ms_used: &mut [bool; SKUPIN * KROK]) -> Vysledok<u8> {
    let pritomne = b.citaj(2)? as u8;
    ms_used.fill(false);
    match pritomne {
        1 => {
            for g in 0..ics.pocet_skupin {
                for sfb in 0..ics.max_sfb {
                    ms_used[g * KROK + sfb] = b.bit()?;
                }
            }
        }
        3 => return Err(poskodene("ms_mask_present = 3")),
        _ => {}
    }
    Ok(pritomne)
}

/// Preskočí `data_stream_element` (tab. 1-35); zarovnanie je voči začiatku bloku (= začiatok čítačky).
pub fn preskoc_dse(b: &mut Bity) -> Vysledok<()> {
    b.preskoc(4)?;
    let zarovnat = b.bit()?;
    let mut n = b.citaj(8)? as usize;
    if n == 255 {
        n += b.citaj(8)? as usize;
    }
    if zarovnat {
        b.zarovnaj();
    }
    b.preskoc(8 * n)
}

/// Preskočí `fill_element` (tab. 1-36): počet 4 bity, pri 15 navyše `esc_count` (počet = 15 + esc − 1).
pub fn preskoc_fil(b: &mut Bity) -> Vysledok<()> {
    let mut n = b.citaj(4)? as usize;
    if n == 15 {
        n += b.citaj(8)? as usize;
        n -= 1;
    }
    b.preskoc(8 * n)
}

/// Cieľ kanála väzby: prvok (SCE alebo CPE so značkou) a index zoznamu ziskov pre jeho ľavý (alebo jediný) a
/// pravý kanál; `None` = kanál sa neviaže.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CielVazby {
    pub cpe: bool,
    pub znacka: u8,
    pub zoznam_l: Option<usize>,
    pub zoznam_r: Option<usize>,
}

/// Hlavička `coupling_channel_element` (tab. 1-33) pred vloženým kanálom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HlavickaVazby {
    pub znacka: u8,
    /// `ind_sw_cce_flag`: nezávisle prepínaný – pripočíta sa v časovej oblasti po banke filtrov
    pub nezavisla: bool,
    pub ciele: Vec<CielVazby>,
    /// počet zoznamov ziskov (ciele + CPE s `cc_l = cc_r = 1`)
    pub zoznamov: usize,
    /// `cc_domain`: 0 = pred TNS cieľa, 1 = po TNS
    pub po_tns: bool,
    /// `gain_element_sign`: najnižší bit zisku nesie znamienko
    pub znamienko: bool,
    /// `gain_element_scale` 0–3
    pub mierka: u8,
}

/// Hlavička kanála väzby (tab. 1-33, kap. 16): ciele a ich zoznamy ziskov. Zoznamy sa číslujú v poradí cieľov:
/// SCE jeden, CPE s `cc_l = cc_r = 1` dva (ľavý, pravý), inak jeden – pre ľavý, pravý alebo pri `0, 0` spoločný.
pub fn citaj_hlavicku_vazby(b: &mut Bity) -> Vysledok<HlavickaVazby> {
    let znacka = b.citaj(4)? as u8;
    let nezavisla = b.bit()?;
    let pocet = b.citaj(3)? as usize + 1;
    let mut ciele = Vec::with_capacity(pocet);
    let mut zoznam = 0usize;
    for _ in 0..pocet {
        let cpe = b.bit()?;
        let znacka = b.citaj(4)? as u8;
        let (l, r) = if cpe { (b.bit()?, b.bit()?) } else { (true, false) };
        let (zoznam_l, zoznam_r) = match (cpe, l, r) {
            (true, true, true) => {
                zoznam += 2;
                (Some(zoznam - 2), Some(zoznam - 1))
            }
            (true, false, false) => {
                zoznam += 1;
                (Some(zoznam - 1), Some(zoznam - 1))
            }
            _ => {
                zoznam += 1;
                (l.then_some(zoznam - 1), r.then_some(zoznam - 1))
            }
        };
        ciele.push(CielVazby { cpe, znacka, zoznam_l, zoznam_r });
    }
    let po_tns = b.bit()?;
    let znamienko = b.bit()?;
    let mierka = b.citaj(2)? as u8;
    Ok(HlavickaVazby { znacka, nezavisla, ciele, zoznamov: zoznam, po_tns, znamienko, mierka })
}

/// Zisky kanála väzby za vloženým kanálom `k` (tab. 1-33): `zisky[c][g · KROK + sfb]` lineárne. Zoznam 0 sa
/// neprenáša (zisk 1). Pri nezávislej väzbe alebo `common_gain_element_present` je zisk jeden pre celý zoznam,
/// inak rozdiely po pásmach s knihou ≠ 0 (DPCM od 0). Pri `gain_element_sign` nesie najnižší bit súčtu
/// znamienko; zisk = znamienko · `cc_scale`^(−hodnota) (`tabulky::EXPONENT_MIERKY_CCE`). **Záporný exponent je
/// zmeraný** na konformančných tokoch ISO al07 (4. 12.: RMS 5 LSB proti 319 LSB s kladným, ako ho uvádzajú naše
/// poznámky k N2203 kap. 16); znamienko zo súčtu, nie z rozdielu (5 proti 23 LSB). Pri závislej väzbe je zisk
/// v pásmach s knihou 0 (a nad `max_sfb`) nulový vo všetkých zoznamoch.
pub fn citaj_zisky_vazby(b: &mut Bity, h: &HlavickaVazby, k: &Kanal) -> Vysledok<Vec<[f32; SKUPIN * KROK]>> {
    let exponent = -tabulky::EXPONENT_MIERKY_CCE[h.mierka as usize & 3];
    let zisk = |a: i32| -> f32 {
        let (znamienko, hodnota) = if h.znamienko { (1 - 2 * (a & 1), a >> 1) } else { (1, a) };
        znamienko as f32 * (exponent * f64::from(hodnota)).exp2() as f32
    };
    let mut zisky = vec![[1.0f32; SKUPIN * KROK]; h.zoznamov.max(1)];
    for zoznam in zisky.iter_mut().skip(1) {
        let spolocny = h.nezavisla || b.bit()?;
        if spolocny {
            zoznam.fill(zisk(dekoduj_rozdiel_sf(b)?));
            continue;
        }
        let mut a = 0i32;
        for g in 0..k.ics.pocet_skupin {
            for sfb in 0..k.ics.max_sfb {
                let i = g * KROK + sfb;
                if k.knihy[i] != 0 {
                    a += dekoduj_rozdiel_sf(b)?;
                    zoznam[i] = zisk(a);
                } else {
                    zoznam[i] = 0.0;
                }
            }
        }
    }
    if !h.nezavisla {
        // závislá väzba len v pásmach s knihou ≠ 0 (zisky sú definované len tam) – aj pri zozname 0 a spoločnom
        // zisku; inak by sa k cieľu pridal aj dozvuk vlastného TNS kanála väzby v pásmach bez kníh. Zmerané na
        // tokoch ISO al07 (5. 12.): chyba kanála so ziskom 1 bola presne v takom pásme (≈ 15 kHz pri 48 kHz).
        for g in 0..k.ics.pocet_skupin {
            for sfb in 0..KROK {
                let i = g * KROK + sfb;
                if sfb >= k.ics.max_sfb || k.knihy[i] == 0 {
                    for zoznam in zisky.iter_mut() {
                        zoznam[i] = 0.0;
                    }
                }
            }
        }
    }
    Ok(zisky)
}

/// Preskočí `program_config_element` (tab. 1-15); rozloženie sa berie podľa poradia prvkov.
pub fn preskoc_pce(b: &mut Bity) -> Vysledok<()> {
    crate::konfiguracia::citaj_pce(b).map(|_| ())
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Zapisovač bitov pre skúšky.
    #[derive(Default)]
    struct Z {
        v: Vec<u8>,
        n: usize,
    }

    impl Z {
        fn pis(&mut self, h: u32, bitov: u32) -> &mut Z {
            for i in (0..bitov).rev() {
                if self.n.is_multiple_of(8) {
                    self.v.push(0);
                }
                if (h >> i) & 1 == 1 {
                    *self.v.last_mut().unwrap() |= 0x80 >> (self.n % 8);
                }
                self.n += 1;
            }
            self
        }
    }

    /// CCE: číslovanie zoznamov ziskov podľa cieľov a zisky (spoločný a po pásmach so znamienkom v bite).
    #[test]
    fn vazba_ciele_a_zisky() {
        // značka 3, závislá, 2 ciele: CPE 0 (cc_l = cc_r = 1) a SCE 2; po TNS, znamienko, mierka 3 (krok 2)
        let mut z = Z::default();
        z.pis(3, 4).pis(0, 1).pis(1, 3).pis(1, 1).pis(0, 4).pis(0b11, 2).pis(0, 1).pis(2, 4);
        z.pis(1, 1).pis(1, 1).pis(3, 2);
        // zoznam 1: spoločný zisk, rozdiel +2 (1100) → hodnota 1, znamienko + → 2^−1 = 0,5
        // zoznam 2: po pásmach, pásmo 0 rozdiel −1 (100) → hodnota −1, znamienko − → −2; pásmo 1 kniha 0
        z.pis(1, 1).pis(0b1100, 4).pis(0, 1).pis(0b100, 3);
        let mut b = Bity::nove(&z.v);
        let h = citaj_hlavicku_vazby(&mut b).unwrap();
        assert_eq!(
            (h.znacka, h.nezavisla, h.zoznamov, h.po_tns, h.znamienko, h.mierka),
            (3, false, 3, true, true, 3)
        );
        assert_eq!(
            h.ciele,
            vec![
                CielVazby { cpe: true, znacka: 0, zoznam_l: Some(0), zoznam_r: Some(1) },
                CielVazby { cpe: false, znacka: 2, zoznam_l: Some(2), zoznam_r: None },
            ]
        );
        let mut k = Kanal {
            global_gain: 100,
            ics: IcsInfo { max_sfb: 2, pocet_skupin: 1, ..IcsInfo::default() },
            knihy: [0; SKUPIN * KROK],
            hodnoty: [0; SKUPIN * KROK],
            tns: None,
            kvanty: [0; DLZKA_RAMCA],
            pulzy: false,
        };
        k.knihy[0] = 1;
        let zisky = citaj_zisky_vazby(&mut b, &h, &k).unwrap();
        assert_eq!(zisky.len(), 3);
        // závislá väzba: len pásmo 0 má knihu ≠ 0 – v ostatných pásmach je zisk 0 v každom zozname
        assert_eq!((zisky[0][0], zisky[0][1]), (1.0, 0.0));
        assert_eq!((zisky[1][0], zisky[1][1]), (0.5, 0.0));
        assert_eq!((zisky[2][0], zisky[2][1]), (-2.0, 0.0));
        // CPE s cc_l = 1, cc_r = 0 → jeden zoznam len pre ľavý kanál; s 0, 0 → spoločný pre oba
        let mut z = Z::default();
        z.pis(0, 4).pis(1, 1).pis(1, 3).pis(1, 1).pis(1, 4).pis(0b10, 2).pis(1, 1).pis(5, 4).pis(0b00, 2);
        z.pis(0, 1).pis(0, 1).pis(0, 2);
        let h = citaj_hlavicku_vazby(&mut Bity::nove(&z.v)).unwrap();
        assert!(h.nezavisla && h.zoznamov == 2);
        assert_eq!((h.ciele[0].zoznam_l, h.ciele[0].zoznam_r), (Some(0), None));
        assert_eq!((h.ciele[1].zoznam_l, h.ciele[1].zoznam_r), (Some(1), Some(1)));
    }

    #[test]
    fn ics_info_zoskupenie_a_predikcia() {
        // EIGHT_SHORT, max_sfb 14, zoskupenie 0b1011000 → skupiny 2, 1, 2, 1, 1, 1? (bity 6..0 = okná 1..7)
        let mut z = Z::default();
        z.pis(0, 1).pis(2, 2).pis(1, 1).pis(14, 4).pis(0b101_1000, 7);
        let i = citaj_ics_info(&mut Bity::nove(&z.v), 3).unwrap();
        assert!(i.kratke() && i.tvar == TvarOkna::Kbd && i.max_sfb == 14);
        assert_eq!(&i.dlzky_skupin[..i.pocet_skupin], &[2, 3, 1, 1, 1]);
        assert_eq!(i.dlzky_skupin[..i.pocet_skupin].iter().map(|&d| d as u32).sum::<u32>(), 8);
        // dlhé okno: max_sfb a jeden bit predikcie (1 = nepodporované)
        let mut z = Z::default();
        z.pis(0, 1).pis(0, 2).pis(0, 1).pis(49, 6).pis(1, 1);
        assert!(matches!(citaj_ics_info(&mut Bity::nove(&z.v), 3), Err(Chyba::MimoRozsahu(_))));
        let mut z = Z::default();
        z.pis(0, 1).pis(0, 2).pis(0, 1).pis(50, 6).pis(0, 1);
        assert!(
            matches!(citaj_ics_info(&mut Bity::nove(&z.v), 3), Err(Chyba::PoskodeneData(_))),
            "max_sfb > 49"
        );
        assert!(
            matches!(citaj_ics_info(&mut Bity::nove(&[0, 0, 0]), 12), Err(Chyba::MimoRozsahu(_))),
            "7350 Hz (index 12) nemá tabuľku"
        );
    }

    #[test]
    fn preskocenie_fil_dse_pce() {
        let mut z = Z::default();
        // FIL: count 15 + esc 3 → 17 bajtov
        z.pis(15, 4).pis(3, 8);
        for _ in 0..17 {
            z.pis(0xAA, 8);
        }
        z.pis(0b101, 3);
        let mut b = Bity::nove(&z.v);
        preskoc_fil(&mut b).unwrap();
        assert_eq!(b.citaj(3).unwrap(), 0b101);
        // DSE so zarovnaním
        let mut z = Z::default();
        z.pis(0, 4).pis(1, 1).pis(2, 8).pis(0, 3).pis(0x1122, 16).pis(0b11, 2);
        let mut b = Bity::nove(&z.v);
        preskoc_dse(&mut b).unwrap();
        assert_eq!(b.citaj(2).unwrap(), 0b11);
    }
}
