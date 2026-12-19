//! **H331 (A, 19. 12. 2026) – obchádzky dvoch chýb hardvérového dekodéra H.264 na SM1** (S905X3: 02 a 01 X96 Max
//! Plus, Odroid C4; ovládač meson-vdec s mikrokódom `g12a_h264.bin`). Obe sa robia **v toku pred dekodérom** – bez
//! práce procesora navyše pri bežnom filme a bez zásahu do jadra (chladný systém).
//!
//! # Čo je zmerané [F]
//!
//! 1. **Prvý obraz po spustení dekodéra má zlý jas**, keď sa nezačína makroblokmi I_PCM (R249 27. 11. na X96 aj
//!    Odroide: tá istá snímka dvakrát → 1. kópia zlá, 2. presná; R255: 1. obraz celý I_PCM alebo len jeho horný rad
//!    makroblokov I_PCM → všetko presné). Farba je presná. Obrazy P a B chybu dedia až po ďalší obraz I:
//!    - film od začiatku (19. 12., trikrát z troch): 93–110 sivých snímok, potom ~3 s takmer biela, kocky, a po
//!      prvej skupine obrazov (`kluc_kazdych=2-240`, teda až 10 s) normálny obraz;
//!    - rebrík H323 (18. 12.): toky x264 majú jediný obraz IDR → zlé všetky riadky všetkých snímok, farba presná
//!      (`body_c=0`); vlastné stupne rebríka sa začínajú radom I_PCM → prvá snímka presná.
//! 2. **Kde sa horná hrana radu makroblokov nefiltruje, sú spodné 4 riadky jasu (2 farby) radu nad ňou zlé**
//!    (R242, H310, rebrík H323): pri `disable_deblocking_filter_idc` = 1 v každom rade makroblokov, pri idc = 2
//!    v rade nad každou hranou rezu. Film B (8 rezov na snímku, všetky idc 2, len snímky P) má preto 7 pruhov
//!    a kocky, ktoré z nich rastú do ďalšieho IDR. S filtrom cez všetky hrany (idc 0) je hardvér bit po bite presný
//!    (stupne 4a a 4 rebríka).
//!
//! Odblokovanie v obvode nastavuje **mikrokód** podľa hlavičky rezu – kodek hlavného jadra (`codec_h264.c`) ani
//! vlastný `sklenik_h264.c` nezapisujú ani jeden register odblokovania [F, kód]; pokusy s registrami R237 chybu
//! nezmenili. Oprava v jadre teda nie je kam siahnuť – ostáva tok.
//!
//! # Obchádzky
//!
//! - **Rozbehová snímka** ([`Obchadzka::rozbeh`]): pred prvý obraz IDR po každom spustení dekodéra (štart, posun,
//!   reštart strážcom) ide jedna vlastná snímka IDR s rozmerom filmu – horný rad makroblokov I_PCM (čierna), ostatné
//!   Intra 16×16 so zvislou predikciou bez zvyškov, vlastná sada PPS (CAVLC) s voľným číslom. Chybu prvého obrazu
//!   „spotrebuje“ ona (I_PCM ju znesie), film sa začne čistý. Jej snímku prehrávač zahodí (značka [`ROZBEH_ID`]).
//! - **Prepis hlavičky rezu** ([`Obchadzka::paket`]): idc 2 → idc 0 (posuny α a β ostávajú), idc 1 → idc 0
//!   s posunmi −6 (najslabší filter; pri QP pod 28 nezmení ani bod – tabuľka 8-16). Hardvér potom filtruje všetky
//!   hrany a pruhy nevzniknú. Údaje rezu sa **nemenia ani neposúvajú voči hranici bajtu**: pri CABAC sa začínajú
//!   na hranici bajtu (zarovnanie jednotkami, 7.3.4), pri CAVLC by posun o 2 bity pokazil makrobloky I_PCM
//!   (`pcm_alignment_zero_bit`), preto rez prejde na **kópiu svojej PPS s iným číslom** – dĺžka kódu čísla PPS
//!   vyrovná zmenu dĺžky polí filtra na násobok 8 bitov (číslo 0 má 1 bit, 1–2 tri bity, 3–6 päť bitov …). **Nie je to bitovo presné:** pri idc 2 sa navyše vyhladia hrany rezov (najviac 3 body
//!   po oboch stranách hrany), pri idc 1 a QP od 28 všetky hrany blokov; odchýlka sa nesie snímkami P do ďalšieho
//!   IDR. Proti dnešným pruhom (4 celkom zlé riadky zo 16) je to o rády menšia chyba – veľkosť meria skúška
//!   `h331_prepis_idc2_chyba_je_mala` a na krabičke rebrík (stupeň `8rezov_idc2_prepis` musí byť bit po bite zhodný
//!   s vlastným dekodérom B na prepísanom toku).
//!
//! Riadky denníka:
//! ```text
//! FILM_H264_ROZBEH poradie=<n> bajtov=<n> pps=<id> mb=<š>x<v> (H331)            – prvé 3 za film
//! FILM_H264_PREPIS prvy idc=<1|2> rezov_v_jednotke=<n> entropia=<cabac|cavlc> (H331)   – pri prvom prepísanom reze
//! FILM_H264_OBCHADZKA rozbehov=<n> bez_rozbehu=<n>:<dôvod> rezov=<n> idc1=<n> idc2=<n> prepisanych=<n>
//!   neprepisanych=<n>:<dôvod> (H331)
//! ```

use orchidea_h264::nal::typ;
use orchidea_h264::parametre::TypPoc;
use orchidea_h264::{HlavickaNal, HlavickaRezu, Sady, Sps};

/// Značka (časová značka buffra) rozbehovej snímky – pakety filmu majú čísla od 1 (`PaketVidea::id`).
pub const ROZBEH_ID: u64 = 0;

/// Rozbehová snímka pred prvým IDR po spustení dekodéra (chyba 1). Vypína sa aj záznamom samomerania
/// ([`vypnuta_samomeranim`]).
pub const ROZBEH: bool = true;
/// Prepis `disable_deblocking_filter_idc` 1 a 2 na 0 (chyba 2).
pub const PREPIS_IDC: bool = true;

/// Najväčší obraz, pre ktorý sa rozbehová snímka píše (makrobloky): 4096 × 2304.
const NAJVIAC_MB: u32 = 256 * 144;

/// Zapisovač bitov RBSP (najvyšší bit prvý).
#[derive(Default)]
struct Zapis {
    data: Vec<u8>,
    bitov: usize,
}

impl Zapis {
    fn bit(&mut self, b: bool) {
        if self.bitov.is_multiple_of(8) {
            self.data.push(0);
        }
        if b {
            *self.data.last_mut().expect("bajt") |= 0x80 >> (self.bitov % 8);
        }
        self.bitov += 1;
    }

    fn u(&mut self, n: u32, v: u64) {
        for i in (0..n).rev() {
            self.bit((v >> i) & 1 == 1);
        }
    }

    fn ue(&mut self, v: u64) {
        let x = v + 1;
        let n = 64 - x.leading_zeros();
        self.u(n - 1, 0);
        self.u(n, x);
    }

    fn se(&mut self, v: i64) {
        self.ue(if v > 0 { (2 * v - 1) as u64 } else { (-2 * v) as u64 });
    }

    fn zarovnaj(&mut self, b: bool) {
        while !self.bitov.is_multiple_of(8) {
            self.bit(b);
        }
    }

    /// rbsp_trailing_bits (7.3.2.11)
    fn koniec(&mut self) {
        self.bit(true);
        self.zarovnaj(false);
    }

    fn bajty(&mut self, b: &[u8]) {
        debug_assert!(self.bitov.is_multiple_of(8));
        self.data.extend_from_slice(b);
        self.bitov += 8 * b.len();
    }

    /// Bity `od..po` zo `zdroj` (poradie bitov ako v toku); celé bajty zdroja idú naraz s posunom.
    fn bity_z(&mut self, zdroj: &[u8], od: usize, po: usize) {
        let bit = |i: usize| zdroj[i / 8] & (0x80 >> (i % 8)) != 0;
        let mut i = od;
        while i < po && !i.is_multiple_of(8) {
            self.bit(bit(i));
            i += 1;
        }
        let posun = self.bitov % 8;
        if posun == 0 {
            let n = (po - i) / 8;
            self.bajty(&zdroj[i / 8..i / 8 + n]);
            i += 8 * n;
        } else {
            while i + 8 <= po {
                let b = zdroj[i / 8];
                *self.data.last_mut().expect("bajt") |= b >> posun;
                self.data.push(b << (8 - posun));
                self.bitov += 8;
                i += 8;
            }
        }
        while i < po {
            self.bit(bit(i));
            i += 1;
        }
    }
}

/// Dĺžka kódu ue(v) v bitoch (9.1).
fn dlzka_ue(v: u64) -> usize {
    2 * (64 - (v + 1).leading_zeros() as usize) - 1
}

fn dlzka_se(v: i64) -> usize {
    dlzka_ue(if v > 0 { (2 * v - 1) as u64 } else { (-2 * v) as u64 })
}

/// ue(v) na bitovej polohe `od` (kontrola polohy poľa pred prepisom); `None` = mimo údajov.
fn citaj_ue(rbsp: &[u8], od: usize) -> Option<u64> {
    let bit = |i: usize| rbsp.get(i / 8).map(|b| b & (0x80 >> (i % 8)) != 0);
    let mut nul = 0;
    while !bit(od + nul)? {
        nul += 1;
        if nul > 31 {
            return None;
        }
    }
    let mut v = 1u64;
    for i in 0..nul {
        v = (v << 1) | u64::from(bit(od + nul + 1 + i)?);
    }
    Some(v - 1)
}

/// Jednotka NAL so štartovacím kódom: hlavička + RBSP s ochranou proti emulácii (7.4.1: 00 00 0x → 00 00 03 0x).
fn nal(hlavicka: u8, rbsp: &[u8], ciel: &mut Vec<u8>) {
    ciel.extend_from_slice(&[0, 0, 0, 1, hlavicka]);
    let mut nuly = 0;
    for &b in rbsp {
        if nuly >= 2 && b <= 3 {
            ciel.push(3);
            nuly = 0;
        }
        ciel.push(b);
        nuly = if b == 0 { nuly + 1 } else { 0 };
    }
}

/// Prečo sa rez neprepísal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BezPrepisu {
    /// hlavička rezu sa nedala rozobrať (chýba sada, poškodený rez)
    Hlavicka,
    /// skupiny rezov (FMO) – za poľami filtra je ešte `slice_group_change_cycle`
    SkupinyRezov,
    /// poloha poľa nesedí s rozborom (poistka – rez ostáva bez zmeny)
    Poloha,
    /// CAVLC: nie je voľné číslo PPS, ktorého kód by zmenu dĺžky hlavičky vyrovnal na celé bajty
    Zarovnanie,
}

impl BezPrepisu {
    fn slovo(self) -> &'static str {
        match self {
            BezPrepisu::Hlavicka => "hlavicka",
            BezPrepisu::SkupinyRezov => "skupiny_rezov",
            BezPrepisu::Poloha => "poloha",
            BezPrepisu::Zarovnanie => "zarovnanie",
        }
    }
}

/// Koľko bajtov rezu stačí na rozbor hlavičky (bežná má desiatky bajtov; dlhšia sa číta znova z celej jednotky).
const HLAVICKA_NAJPRV: usize = 192;

/// Prepísaný rez: pôvodné idc, či je rez CABAC a nová jednotka NAL so štartovacím kódom.
pub struct PrepisanyRez {
    pub idc: u32,
    pub cabac: bool,
    pub jednotka: Vec<u8>,
}

/// Prepíše jeden rez (jednotka NAL typu 1 alebo 5 bez štartovacieho kódu): `disable_deblocking_filter_idc` 2 → 0
/// (posuny ostávajú), 1 → 0 s posunmi −6. `Ok(None)` = rez má idc 0 (alebo PPS filter neriadi) – bez zmeny.
/// **CAVLC:** údaje rezu sa nesmú posunúť voči hranici bajtu (I_PCM – `pcm_alignment_zero_bit`), preto rez
/// prejde na kópiu svojej PPS: `klon(číslo PPS, zmena dĺžky polí filtra v bitoch)` vráti číslo kópie, ktorého kód
/// zmenu vyrovná na násobok 8 bitov (`None` = také voľné číslo nie je → [`BezPrepisu::Zarovnanie`]). CABAC kópiu
/// nepotrebuje – údaje sa začínajú na hranici bajtu.
pub fn prepis_rez(
    jednotka: &[u8],
    sady: &Sady,
    klon: &mut dyn FnMut(u32, i64) -> Option<u32>,
) -> Result<Option<PrepisanyRez>, BezPrepisu> {
    let h = HlavickaNal::citaj(jednotka).map_err(|_| BezPrepisu::Hlavicka)?;
    // najprv len začiatok jednotky – film bez idc 1 a 2 sa nekopíruje (chladný systém)
    let zaciatok = orchidea_hevc::rbsp(&jednotka[1..jednotka.len().min(1 + HLAVICKA_NAJPRV)]);
    let hr = match HlavickaRezu::citaj(&zaciatok, h, sady) {
        Ok(hr) => hr,
        Err(_) if jednotka.len() > 1 + HLAVICKA_NAJPRV => {
            HlavickaRezu::citaj(&orchidea_hevc::rbsp(&jednotka[1..]), h, sady)
                .map_err(|_| BezPrepisu::Hlavicka)?
        }
        Err(_) => return Err(BezPrepisu::Hlavicka),
    };
    let (_, pps) = sady.pre_rez(hr.pps_id).map_err(|_| BezPrepisu::Hlavicka)?;
    if !pps.riadenie_odblokovania || hr.odblokovanie == 0 {
        return Ok(None);
    }
    if pps.skupiny_rezov.is_some() {
        return Err(BezPrepisu::SkupinyRezov);
    }
    let rbsp = orchidea_hevc::rbsp(&jednotka[1..]);
    // polia filtra sú posledné v hlavičke (7.3.3): idc, pri idc ≠ 1 posuny α a β
    let stare = dlzka_ue(u64::from(hr.odblokovanie))
        + if hr.odblokovanie != 1 {
            dlzka_se(i64::from(hr.alfa_div2)) + dlzka_se(i64::from(hr.beta_div2))
        } else {
            0
        };
    let poloha = hr.bit_dat.checked_sub(stare).ok_or(BezPrepisu::Poloha)?;
    if citaj_ue(&rbsp, poloha) != Some(u64::from(hr.odblokovanie)) {
        return Err(BezPrepisu::Poloha);
    }
    let (alfa, beta) =
        if hr.odblokovanie == 2 { (i64::from(hr.alfa_div2), i64::from(hr.beta_div2)) } else { (-6, -6) };
    let nove = dlzka_ue(0) + dlzka_se(alfa) + dlzka_se(beta);
    // poloha čísla PPS: za first_mb_in_slice a slice_type (7.3.3)
    let typ_rezu = citaj_ue(&rbsp, dlzka_ue(u64::from(hr.prvy_mb))).ok_or(BezPrepisu::Poloha)?;
    let pps_od = dlzka_ue(u64::from(hr.prvy_mb)) + dlzka_ue(typ_rezu);
    let pps_po = pps_od + dlzka_ue(u64::from(hr.pps_id));
    if citaj_ue(&rbsp, pps_od) != Some(u64::from(hr.pps_id)) || pps_po > poloha {
        return Err(BezPrepisu::Poloha);
    }
    let pps_id = if pps.cabac {
        hr.pps_id
    } else {
        klon(hr.pps_id, nove as i64 - stare as i64).ok_or(BezPrepisu::Zarovnanie)?
    };
    let mut z = Zapis { data: Vec::with_capacity(rbsp.len() + 4), bitov: 0 };
    z.bity_z(&rbsp, 0, pps_od);
    z.ue(u64::from(pps_id));
    z.bity_z(&rbsp, pps_po, poloha);
    z.ue(0);
    z.se(alfa);
    z.se(beta);
    if pps.cabac {
        // cabac_alignment_one_bit do hranice bajtu, údaje rezu potom bajt po bajte (7.3.4)
        z.zarovnaj(true);
        // nulové bajty na konci (cabac_zero_words, 7.3.2.8 – len výplň) sa neprenášajú: RBSP sa nekončí nulou
        let udaje = rbsp.get(hr.bit_dat.div_ceil(8)..).ok_or(BezPrepisu::Poloha)?;
        let koniec = udaje.iter().rposition(|&b| b != 0).ok_or(BezPrepisu::Poloha)? + 1;
        z.bajty(&udaje[..koniec]);
    } else {
        // CAVLC: hlavička sa zmenila o celé bajty – údaje rezu idú bez posunu voči hranici bajtu až po zarážku
        // rbsp_trailing_bits (posledná jednotka v RBSP), potom nuly
        if (z.bitov as i64 - hr.bit_dat as i64).rem_euclid(8) != 0 {
            return Err(BezPrepisu::Zarovnanie);
        }
        let zarazka = zarazka_rbsp(&rbsp).filter(|&b| b >= hr.bit_dat).ok_or(BezPrepisu::Poloha)?;
        z.bity_z(&rbsp, hr.bit_dat, zarazka + 1);
        z.zarovnaj(false);
    }
    let mut von = Vec::with_capacity(z.data.len() + z.data.len() / 64 + 8);
    nal(jednotka[0], &z.data, &mut von);
    Ok(Some(PrepisanyRez { idc: hr.odblokovanie, cabac: pps.cabac, jednotka: von }))
}

/// Bitová poloha zarážky `rbsp_trailing_bits` (posledný bit 1 v RBSP).
fn zarazka_rbsp(rbsp: &[u8]) -> Option<usize> {
    let posledny = rbsp.iter().rposition(|&b| b != 0)?;
    Some(8 * posledny + 7 - rbsp[posledny].trailing_zeros() as usize)
}

/// Kópia sady PPS (RBSP bez hlavičky NAL) s iným číslom – všetko ostatné bit po bite (7.3.2.2: číslo je prvé pole).
/// Vráti jednotku NAL so štartovacím kódom.
pub fn klon_pps(rbsp: &[u8], povodne: u32, nove: u32) -> Option<Vec<u8>> {
    if citaj_ue(rbsp, 0) != Some(u64::from(povodne)) {
        return None;
    }
    let zarazka = zarazka_rbsp(rbsp)?;
    let mut z = Zapis::default();
    z.ue(u64::from(nove));
    z.bity_z(rbsp, dlzka_ue(u64::from(povodne)), zarazka + 1);
    z.zarovnaj(false);
    let mut von = Vec::with_capacity(z.data.len() + 8);
    nal(0x68, &z.data, &mut von);
    Some(von)
}

/// Prečo rozbehová snímka nešla.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BezRozbehu {
    /// jednotka nie je obraz IDR (obraz I otvorenej skupiny – medzera vo `frame_num` by mikrokód miatla)
    NieIdr,
    /// sady filmu nie sú známe alebo sa hlavička prvého rezu nedala rozobrať
    Sady,
    /// polia alebo MBAFF, iný formát farby ako 4:2:0, iná hĺbka ako 8 bitov
    Format,
    /// všetkých 256 čísel PPS je obsadených
    BezVolnejPps,
    /// samomeranie na tejto krabičke ukázalo, že rozbehová snímka nepomáha ([`vypnuta_samomeranim`])
    Samomeranie,
}

impl BezRozbehu {
    fn slovo(self) -> &'static str {
        match self {
            BezRozbehu::NieIdr => "nie_idr",
            BezRozbehu::Sady => "sady",
            BezRozbehu::Format => "format",
            BezRozbehu::BezVolnejPps => "bez_volnej_pps",
            BezRozbehu::Samomeranie => "samomeranie",
        }
    }
}

/// **Rozbehová snímka** pre sadu `sps` (jej jednotka NAL `sps_nal` bez štartovacieho kódu ide pred ňu) s vlastnou
/// PPS číslo `pps_id`: jedna prístupová jednotka Annex B – SPS filmu, PPS (CAVLC, filter riadený rezom), rez IDR.
/// Horný rad makroblokov I_PCM (jas 16, farba 128), ostatné Intra 16×16 so zvislou predikciou jasu, DC predikciou
/// farby a bez zvyškov → celá snímka čierna. Filter zapnutý s posunmi −6 pri QP 26: α = β = 0, nezmení ani bod
/// (tabuľka 8-16) – vypnutý filter (idc 1) by na SM1 kazil spodné riadky radov. `idr_id` sa má líšiť od
/// `idr_pic_id` nasledujúceho IDR filmu (7.4.3).
pub fn rozbehova_jednotka(
    sps: &Sps,
    sps_nal: &[u8],
    pps_id: u32,
    idr_id: u32,
) -> Result<Vec<u8>, BezRozbehu> {
    let (sx, sy) = (sps.sirka_mb, sps.vyska_mb());
    if !sps.len_snimky
        || sps.mbaff
        || sps.chroma_format_idc != 1
        || sps.oddelene_roviny_farby
        || sps.bity_jasu != 8
        || sps.bity_farby != 8
        || sx == 0
        || sy < 2
        || sx * sy > NAJVIAC_MB
    {
        return Err(BezRozbehu::Format);
    }
    let mut au = Vec::with_capacity(sx as usize * 400 + sps_nal.len() + 64);
    au.extend_from_slice(&[0, 0, 0, 1]);
    au.extend_from_slice(sps_nal);

    let mut pps = Zapis::default();
    pps.ue(u64::from(pps_id)); // pic_parameter_set_id
    pps.ue(u64::from(sps.id)); // seq_parameter_set_id
    pps.u(1, 0); // entropy_coding_mode_flag – CAVLC
    pps.u(1, 0); // bottom_field_pic_order_in_frame_present_flag
    pps.ue(0); // num_slice_groups_minus1
    pps.ue(0); // num_ref_idx_l0_default_active_minus1
    pps.ue(0); // num_ref_idx_l1_default_active_minus1
    pps.u(1, 0); // weighted_pred_flag
    pps.u(2, 0); // weighted_bipred_idc
    pps.se(0); // pic_init_qp_minus26
    pps.se(0); // pic_init_qs_minus26
    pps.se(0); // chroma_qp_index_offset
    pps.u(1, 1); // deblocking_filter_control_present_flag
    pps.u(1, 0); // constrained_intra_pred_flag
    pps.u(1, 0); // redundant_pic_cnt_present_flag
    pps.koniec();
    nal(0x68, &pps.data, &mut au);

    let mut r = Zapis::default();
    r.ue(0); // first_mb_in_slice
    r.ue(7); // slice_type I (všetky rezy obrazu)
    r.ue(u64::from(pps_id));
    r.u(sps.log2_max_frame_num, 0); // frame_num (IDR: 0)
    r.ue(u64::from(idr_id)); // idr_pic_id
    match &sps.poc {
        TypPoc::Lsb { log2_max_lsb } => r.u(*log2_max_lsb, 0), // pic_order_cnt_lsb
        TypPoc::Cyklus { vzdy_nula, .. } => {
            if !vzdy_nula {
                r.se(0); // delta_pic_order_cnt[0]
            }
        }
        TypPoc::Dekodovanie => {}
    }
    r.u(1, 0); // no_output_of_prior_pics_flag
    r.u(1, 0); // long_term_reference_flag
    r.se(0); // slice_qp_delta – QP 26
    r.ue(0); // disable_deblocking_filter_idc – filter zapnutý
    r.se(-6); // slice_alpha_c0_offset_div2
    r.se(-6); // slice_beta_offset_div2
    let mut pcm = [16u8; 384];
    pcm[256..].fill(128);
    for my in 0..sy {
        for _ in 0..sx {
            if my == 0 {
                r.ue(25); // mb_type I_PCM
                r.zarovnaj(false); // pcm_alignment_zero_bit
                r.bajty(&pcm);
                continue;
            }
            r.ue(1); // mb_type I_16x16_0_0_0 – zvislá predikcia, bez AC a bez zvyšku farby
            r.ue(0); // intra_chroma_pred_mode DC
            r.se(0); // mb_qp_delta
            // Intra16x16DCLevel bez koeficientov; nC (9.2.1): sused I_PCM má 16, Intra 16×16 bez AC 0, oba →
            // (nA + nB + 1) >> 1. Pod radom PCM je nC 16 (ľavý okraj) alebo 8 – kód pevnej dĺžky „0000 11“;
            // nižšie nC 0 – kód „1“ (tabuľka 9-5)
            if my == 1 {
                r.u(6, 0b000011);
            } else {
                r.u(1, 1);
            }
        }
    }
    r.koniec();
    nal(0x65, &r.data, &mut au);
    Ok(au)
}

/// Slot v priečinku `DOMOV/` na karte (`s3::zapis_slot`), ktorým samomeranie rozbehovú snímku na tejto krabičke
/// vypne alebo potvrdí: rebrík (`REBRIK_H264_ROZBEH`) zmeral, či s ňou tok x264 **je** bit po bite presný
/// (`pomaha`), alebo nie (`nepomaha` – prehrávač ju potom neposiela). Bez záznamu sa posiela.
pub const SLOT: &str = "h264-rozbeh";

/// Zapíše výsledok rebríka (len keď sa zmenil – karta sa nezapisuje zbytočne). `Ok(true)` = zapísané.
pub fn zapis_vysledok<M: crate::s3::MiestoS3>(m: &M, pomaha: bool) -> std::io::Result<bool> {
    let o = m.otvor()?;
    let novy: &[u8] = if pomaha { b"pomaha\n" } else { b"nepomaha\n" };
    let stary = crate::s3::citaj_slot(o.priecinok(), SLOT)?;
    // bez záznamu sa rozbehová snímka posiela – „pomaha“ netreba zapisovať
    if stary.as_deref() == Some(novy) || (pomaha && stary.is_none()) {
        return Ok(false);
    }
    crate::s3::zapis_slot(o.priecinok(), SLOT, novy).map(|_| true)
}

/// Vyplo samomeranie rozbehovú snímku na tejto krabičke? (karta nejde alebo záznam nie je = nie)
pub fn vypnuta_samomeranim<M: crate::s3::MiestoS3>(m: &M) -> bool {
    m.otvor()
        .and_then(|o| crate::s3::citaj_slot(o.priecinok(), SLOT))
        .is_ok_and(|z| z.as_deref() == Some(b"nepomaha\n".as_slice()))
}

/// Rozbehová jednotka, číslo jej PPS a rozmer obrazu v makroblokoch.
type Rozbehova = (Vec<u8>, u32, (u32, u32));

/// Stav obchádzok jedného filmu (stanice).
pub struct Obchadzka {
    sady: Sady,
    /// jednotky NAL sád SPS podľa čísla (bez štartovacieho kódu) – idú pred rozbehovú snímku
    sps_nal: std::collections::HashMap<u32, Vec<u8>>,
    /// RBSP sád PPS filmu podľa čísla – z nich sa robia kópie pre rezy CAVLC
    pps_rbsp: std::collections::HashMap<u32, Vec<u8>>,
    /// kópie PPS pre rezy CAVLC: (číslo PPS filmu, zmena dĺžky hlavičky mod 8) → číslo kópie
    klony: std::collections::BTreeMap<(u32, u8), u32>,
    rozbeh: bool,
    prepis: bool,
    /// dekodér sa práve spustil – pred najbližší IDR patrí rozbehová snímka
    rozbeh_treba: bool,
    rozbeh_samomeranie: bool,
    pub rozbehov: u32,
    bez_rozbehu: u32,
    dovod_bez_rozbehu: Option<BezRozbehu>,
    pub rezov: u64,
    pub idc1: u64,
    pub idc2: u64,
    pub prepisanych: u64,
    neprepisanych: u64,
    dovod_neprepisu: Option<BezPrepisu>,
    hlaseny_prepis: bool,
}

impl Obchadzka {
    /// `rozbeh`, `prepis` – ktoré obchádzky sú zapnuté (prehrávač: [`ROZBEH`], [`PREPIS_IDC`]).
    pub fn nova(rozbeh: bool, prepis: bool) -> Obchadzka {
        Obchadzka {
            sady: Sady::nove(),
            sps_nal: std::collections::HashMap::new(),
            pps_rbsp: std::collections::HashMap::new(),
            klony: std::collections::BTreeMap::new(),
            rozbeh,
            prepis,
            rozbeh_treba: true,
            rozbeh_samomeranie: false,
            rozbehov: 0,
            bez_rozbehu: 0,
            dovod_bez_rozbehu: None,
            rezov: 0,
            idc1: 0,
            idc2: 0,
            prepisanych: 0,
            neprepisanych: 0,
            dovod_neprepisu: None,
            hlaseny_prepis: false,
        }
    }

    /// Rozbehovú snímku vyplo samomeranie tejto krabičky ([`vypnuta_samomeranim`]) – do súhrnu s dôvodom.
    pub fn bez_rozbehu_podla_samomerania(mut self) -> Obchadzka {
        self.rozbeh = false;
        self.rozbeh_samomeranie = true;
        self
    }

    /// Dekodér sa spustil znova (posun, reštart strážcom) – pred najbližší IDR znova rozbehová snímka.
    pub fn novy_dekoder(&mut self) {
        self.rozbeh_treba = true;
    }

    /// Paket videa (prístupová jednotka Annex B) pred dekodérom: zapamätá sady a prepíše rezy s idc 1 a 2.
    /// Vráti riadok denníka pri prvom prepísanom reze.
    pub fn paket(&mut self, au: &mut Vec<u8>) -> Option<String> {
        let mut novy: Option<Vec<u8>> = None;
        let (mut prepisane, mut prvy) = (0u32, None);
        for j in orchidea_hevc::jednotky_annex_b(au) {
            let Ok(h) = HlavickaNal::citaj(j) else { continue };
            // jednotky pred touto (nová kópia PPS), náhrada tejto (prepísaný rez) a za ňou (kópie tejto PPS)
            let (mut pred, mut nahrada, mut za) = (Vec::new(), None, Vec::new());
            match h.typ {
                typ::SPS | typ::PPS => {
                    let r = orchidea_hevc::rbsp(&j[1..]);
                    if self.sady.pridaj(&h, &r).is_ok() {
                        if h.typ == typ::SPS {
                            if let Ok(s) = Sps::citaj(&r) {
                                self.sps_nal.insert(s.id, j.to_vec());
                            }
                        } else if let Some(id) = citaj_ue(&r, 0).map(|i| i as u32) {
                            // film poslal vlastnú PPS s číslom našej kópie → kópia neplatí (rez si nájde iné číslo)
                            self.klony.retain(|_, k| *k != id);
                            // kópie tejto PPS hneď za ňu – dekodér po novom spustení nepozná nič
                            for (&(_, _), &k) in self.klony.iter().filter(|(kluc, _)| kluc.0 == id) {
                                za.extend(klon_pps(&r, id, k).unwrap_or_default());
                            }
                            self.pps_rbsp.insert(id, r);
                        }
                    }
                }
                _ if h.je_rez() => {
                    self.rezov += 1;
                    if self.prepis {
                        let (sady, klony, pps_rbsp) = (&self.sady, &mut self.klony, &self.pps_rbsp);
                        let mut klon = |pps: u32, zmena: i64| -> Option<u32> {
                            let kluc = (pps, zmena.rem_euclid(8) as u8);
                            if let Some(&k) = klony.get(&kluc) {
                                return Some(k);
                            }
                            // najnižšie voľné číslo, ktorého kód zmenu dĺžky vyrovná na celé bajty
                            let dlzka = dlzka_ue(u64::from(pps)) as i64;
                            let k = (0..=255u32).find(|&k| {
                                sady.pps(k).is_none()
                                    && !klony.values().any(|&x| x == k)
                                    && (dlzka_ue(u64::from(k)) as i64 - dlzka + zmena).rem_euclid(8) == 0
                            })?;
                            pred.extend(klon_pps(pps_rbsp.get(&pps)?, pps, k)?);
                            klony.insert(kluc, k);
                            Some(k)
                        };
                        let vysledok = prepis_rez(j, sady, &mut klon);
                        // nová kópia PPS patrí aj medzi známe sady (hlavičku prepísaného rezu číta rozbeh)
                        for k in orchidea_hevc::jednotky_annex_b(&pred) {
                            if let Ok(hk) = HlavickaNal::citaj(k) {
                                let _ = self.sady.pridaj(&hk, &orchidea_hevc::rbsp(&k[1..]));
                            }
                        }
                        match vysledok {
                            Ok(Some(p)) => {
                                if p.idc == 1 {
                                    self.idc1 += 1;
                                } else {
                                    self.idc2 += 1;
                                }
                                self.prepisanych += 1;
                                prepisane += 1;
                                prvy.get_or_insert((p.idc, p.cabac));
                                nahrada = Some(p.jednotka);
                            }
                            Ok(None) => {}
                            Err(e) => {
                                self.neprepisanych += 1;
                                self.dovod_neprepisu.get_or_insert(e);
                            }
                        }
                    }
                }
                _ => {}
            }
            // prvá zmena: do novej jednotky najprv všetko pred touto jednotkou NAL (so štartovacími kódmi)
            if novy.is_none() && (!pred.is_empty() || nahrada.is_some() || !za.is_empty()) {
                let zaciatok = j.as_ptr() as usize - au.as_ptr() as usize;
                let kod = if zaciatok >= 4 && au[zaciatok - 4] == 0 { 4 } else { 3 };
                let mut v = Vec::with_capacity(au.len() + 64);
                v.extend_from_slice(&au[..zaciatok - kod]);
                novy = Some(v);
            }
            if let Some(v) = novy.as_mut() {
                v.extend_from_slice(&pred);
                match nahrada {
                    Some(n) => v.extend_from_slice(&n),
                    None => {
                        v.extend_from_slice(&[0, 0, 0, 1]);
                        v.extend_from_slice(j);
                    }
                }
                v.extend_from_slice(&za);
            }
        }
        if let Some(v) = novy {
            *au = v;
        }
        let (idc, cabac) = prvy?;
        (!std::mem::replace(&mut self.hlaseny_prepis, true)).then(|| {
            format!(
                "FILM_H264_PREPIS prvy idc={idc} rezov_v_jednotke={prepisane} entropia={} (H331)",
                if cabac { "cabac" } else { "cavlc" }
            )
        })
    }

    /// Rozbehová snímka pred jednotku `au`, ak sa dekodér práve spustil a `au` je obraz IDR. Volá sa pre jednotku,
    /// ktorú brána pustila do dekodéra ako prvú (po [`Obchadzka::paket`] – sady z nej sú už známe). Vráti jednotku
    /// a riadok denníka (prvé tri za film).
    pub fn rozbeh(&mut self, au: &[u8]) -> Option<(Vec<u8>, Option<String>)> {
        if !std::mem::replace(&mut self.rozbeh_treba, false) {
            return None;
        }
        if !self.rozbeh {
            if self.rozbeh_samomeranie {
                self.bez_rozbehu += 1;
                self.dovod_bez_rozbehu.get_or_insert(BezRozbehu::Samomeranie);
            }
            return None;
        }
        match self.rozbehova(au) {
            Ok((j, pps, mb)) => {
                self.rozbehov += 1;
                let riadok = (self.rozbehov <= 3).then(|| {
                    format!(
                        "FILM_H264_ROZBEH poradie={} bajtov={} pps={pps} mb={}x{} (H331)",
                        self.rozbehov,
                        j.len(),
                        mb.0,
                        mb.1
                    )
                });
                Some((j, riadok))
            }
            Err(e) => {
                self.bez_rozbehu += 1;
                self.dovod_bez_rozbehu.get_or_insert(e);
                None
            }
        }
    }

    fn rozbehova(&self, au: &[u8]) -> Result<Rozbehova, BezRozbehu> {
        let prvy_rez = orchidea_hevc::jednotky_annex_b(au)
            .into_iter()
            .find(|j| HlavickaNal::citaj(j).is_ok_and(|h| h.je_rez()))
            .ok_or(BezRozbehu::NieIdr)?;
        let h = HlavickaNal::citaj(prvy_rez).map_err(|_| BezRozbehu::Sady)?;
        if !h.je_idr() {
            return Err(BezRozbehu::NieIdr);
        }
        // hlavička rezu je na začiatku – stačí prvých pár bajtov (IDR filmu má stovky kilobajtov)
        let r = orchidea_hevc::rbsp(&prvy_rez[1..prvy_rez.len().min(96)]);
        let hr = HlavickaRezu::citaj(&r, h, &self.sady).map_err(|_| BezRozbehu::Sady)?;
        let (sps, _) = self.sady.pre_rez(hr.pps_id).map_err(|_| BezRozbehu::Sady)?;
        let sps_nal = self.sps_nal.get(&sps.id).ok_or(BezRozbehu::Sady)?;
        // najnižšie voľné číslo PPS: keby film neskôr poslal vlastnú PPS s tým istým číslom, len ju nahradí –
        // rozbehová snímka je vtedy dávno dekódovaná
        let pps_id = (0..=255u32)
            .find(|&i| self.sady.pps(i).is_none() && !self.klony.values().any(|&k| k == i))
            .ok_or(BezRozbehu::BezVolnejPps)?;
        let idr_id = if hr.idr_id == 0 { 1 } else { hr.idr_id - 1 };
        let j = rozbehova_jednotka(sps, sps_nal, pps_id, idr_id)?;
        Ok((j, pps_id, (sps.sirka_mb, sps.vyska_mb())))
    }

    /// Súhrn za film; `None` = nič sa nestalo (žiadny rozbeh, žiadny rez s idc 1 alebo 2).
    pub fn riadok(&self) -> Option<String> {
        if self.rozbehov == 0 && self.bez_rozbehu == 0 && self.prepisanych == 0 && self.neprepisanych == 0 {
            return None;
        }
        Some(format!(
            "FILM_H264_OBCHADZKA rozbehov={} bez_rozbehu={}:{} rezov={} idc1={} idc2={} prepisanych={} \
             neprepisanych={}:{} (H331)",
            self.rozbehov,
            self.bez_rozbehu,
            self.dovod_bez_rozbehu.map_or("-", BezRozbehu::slovo),
            self.rezov,
            self.idc1,
            self.idc2,
            self.prepisanych,
            self.neprepisanych,
            self.dovod_neprepisu.map_or("-", BezPrepisu::slovo),
        ))
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::video::{self, FilterRebrika, Obraz};

    const ROZMER: (usize, usize) = (320, 256);

    fn vzory() -> Vec<Obraz> {
        (0..3).map(|n| video::vzor(ROZMER.0, ROZMER.1, n)).collect()
    }

    /// Porovnanie tokov bez výpisu megabajtov: pri rozdiele len jednotka a poloha prvého iného bajtu.
    fn zhodne(a: &[Vec<u8>], b: &[Vec<u8>], co: &str) {
        assert_eq!(a.len(), b.len(), "{co}: počet jednotiek");
        for (i, (x, y)) in a.iter().zip(b).enumerate() {
            if x != y {
                let p = x.iter().zip(y).position(|(p, q)| p != q).unwrap_or(x.len().min(y.len()));
                let okolo = |v: &[u8]| v[p.saturating_sub(4)..(p + 6).min(v.len())].to_vec();
                panic!(
                    "{co}: jednotka {i}, bajt {p} z {}/{}: {:?} ≠ {:?}",
                    x.len(),
                    y.len(),
                    okolo(x),
                    okolo(y)
                );
            }
        }
    }

    fn prepis(toky: &[Vec<u8>]) -> (Vec<Vec<u8>>, Obchadzka, Vec<Option<String>>) {
        let mut o = Obchadzka::nova(false, true);
        let mut riadky = Vec::new();
        let von = toky
            .iter()
            .map(|t| {
                let mut t = t.clone();
                riadky.push(o.paket(&mut t));
                t
            })
            .collect();
        (von, o, riadky)
    }

    fn typy(au: &[u8]) -> Vec<u8> {
        orchidea_hevc::jednotky_annex_b(au).iter().map(|j| j[0] & 0x1F).collect()
    }

    fn dekoduj(toky: &[Vec<u8>]) -> Vec<Obraz> {
        video::h264_sw_obrazy(&toky.concat()).unwrap()
    }

    /// Prepis idc 2 → 0 a idc 1 → 0 s posunmi −6 pri CAVLC: rez prejde na kópiu PPS s číslom, ktorého kód vyrovná
    /// zmenu hlavičky na celé bajty – údaje rezu (aj makrobloky I_PCM) ostanú na svojom mieste voči hranici bajtu.
    /// B dekóduje prepísaný tok bit po bite ako tok, ktorý generátor zapíše priamo s idc 0. Rezy s idc 0 sa nemenia.
    #[test]
    fn h331_prepis_idc_cavlc_s_kopiou_pps() {
        let o = vzory();
        let idc2 = video::h264_rebrik_rezy(&o, true, FilterRebrika::Ucinny, 8, true);
        let idc0 = video::h264_rebrik_rezy(&o, true, FilterRebrika::Ucinny, 8, false);
        assert!(idc2 != idc0);
        let (von, stav, riadky) = prepis(&idc2);
        assert!(dekoduj(&von) == dekoduj(&idc0), "idc 2 → 0: obraz ako tok priamo s idc 0");
        assert_eq!((stav.rezov, stav.idc2, stav.idc1, stav.prepisanych), (24, 24, 0, 24));
        assert_eq!(
            riadky[0].as_deref(),
            Some("FILM_H264_PREPIS prvy idc=2 rezov_v_jednotke=8 entropia=cavlc (H331)")
        );
        assert_eq!(riadky[1..], [None, None], "hlási sa len prvý prepis");
        assert_eq!(
            stav.riadok().unwrap(),
            "FILM_H264_OBCHADZKA rozbehov=0 bez_rozbehu=0:- rezov=24 idc1=0 idc2=24 prepisanych=24 \
             neprepisanych=0:- (H331)"
        );
        // kópia PPS (číslo 1: kód o 2 bity dlhší vyrovná idc „011“ → „1“) raz, pred prvým rezom; rezy rovnako dlhé
        let mut t = vec![typ::SPS, typ::PPS, typ::PPS];
        t.extend([typ::IDR; 8]);
        assert_eq!(typy(&von[0]), t);
        assert_eq!(typy(&von[1]), [typ::IDR; 8], "ďalšie jednotky bez sád");
        let dlzky = |au: &[u8]| -> Vec<usize> {
            orchidea_hevc::jednotky_annex_b(au)
                .iter()
                .filter(|j| j[0] & 0x1F == typ::IDR)
                .map(|j| j.len())
                .collect()
        };
        assert_eq!(dlzky(&von[0]), dlzky(&idc2[0]), "údaje rezu sa neposunuli");
        let kopia = orchidea_hevc::jednotky_annex_b(&von[0])[2].to_vec();
        assert_eq!(citaj_ue(&orchidea_hevc::rbsp(&kopia[1..]), 0), Some(1));
        // film pošle sady znova (kľúčový paket, posun) → kópia ide hneď za PPS filmu
        let mut ob = Obchadzka::nova(false, true);
        let mut a = idc2[0].clone();
        ob.paket(&mut a);
        let mut znova: Vec<u8> = Vec::new();
        for j in orchidea_hevc::jednotky_annex_b(&idc2[0]).iter().take(2) {
            znova.extend_from_slice(&[0, 0, 0, 1]);
            znova.extend_from_slice(j);
        }
        znova.extend_from_slice(&idc2[1]);
        ob.paket(&mut znova);
        assert_eq!(typy(&znova)[..4], [typ::SPS, typ::PPS, typ::PPS, typ::IDR]);
        // film pošle vlastnú PPS s číslom našej kópie → rezy prejdú na iné číslo (2 má rovnako dlhý kód)
        let mut cudzia = klon_pps(&orchidea_hevc::rbsp(&kopia[1..]), 1, 1).unwrap();
        cudzia.extend_from_slice(&idc2[2]);
        ob.paket(&mut cudzia);
        assert_eq!(typy(&cudzia)[..3], [typ::PPS, typ::PPS, typ::IDR], "nová kópia pred prvým rezom");
        let nova = orchidea_hevc::jednotky_annex_b(&cudzia)[1].to_vec();
        assert_eq!(citaj_ue(&orchidea_hevc::rbsp(&nova[1..]), 0), Some(2));
        // idc 1 → idc 0 s posunmi −6 = obraz toku „filter bez účinku“ (jeden rez aj 8 rezov); kópia má číslo 3
        // (hlavička dlhšia o 12 bitov, kód čísla o 4 → spolu 2 bajty)
        for rezov in [1, 8] {
            let idc1 = video::h264_rebrik_rezy(&o, true, FilterRebrika::Vypnuty, rezov, false);
            let bez = video::h264_rebrik_rezy(&o, true, FilterRebrika::BezUcinku, rezov, false);
            let (von, stav, _) = prepis(&idc1);
            assert!(dekoduj(&von) == dekoduj(&bez), "idc 1 → 0 s posunmi −6, rezov {rezov}");
            assert_eq!((stav.idc1, stav.idc2), (3 * rezov as u64, 0));
            let kopia = orchidea_hevc::jednotky_annex_b(&von[0])[2].to_vec();
            assert_eq!(citaj_ue(&orchidea_hevc::rbsp(&kopia[1..]), 0), Some(3));
            assert_eq!(dlzky(&von[1]), dlzky(&idc1[1]).iter().map(|d| d + 2).collect::<Vec<_>>());
        }
        // tok s idc 0 ostáva bez zmeny a bez riadkov
        let (von, stav, riadky) = prepis(&idc0);
        zhodne(&von, &idc0, "tok s idc 0 bez zmeny");
        assert!(riadky.iter().all(Option::is_none) && stav.riadok().is_none());
        // vypnutý prepis nemení nič
        let mut vypnuty = Obchadzka::nova(false, false);
        let mut t = idc2[0].clone();
        assert_eq!(vypnuty.paket(&mut t), None);
        assert!(t == idc2[0]);
        // bloky PCM (zarovnané na bajty) s idc 2 aj s vypnutým filtrom: po prepise presne vzor
        for idc in [1, 2] {
            let (von, _, _) = prepis(&video::h264_pcm_rezy(&o, idc, 4));
            assert!(dekoduj(&von) == o, "PCM idc {idc} → 0");
        }
    }

    /// Kópia PPS: len iné číslo, ostatné bity rovnaké (aj pri dlhšom kóde čísla); zlé pôvodné číslo → nič.
    #[test]
    fn h331_kopia_pps() {
        let (toky, _) = video::h264_dc(64, 48, 1);
        let pps = orchidea_hevc::rbsp(&orchidea_hevc::jednotky_annex_b(&toky[0])[1][1..]);
        for nove in [1u32, 3, 7, 200] {
            let k = klon_pps(&pps, 0, nove).unwrap();
            let r = orchidea_hevc::rbsp(&orchidea_hevc::jednotky_annex_b(&k)[0][1..]);
            assert_eq!(citaj_ue(&r, 0), Some(u64::from(nove)));
            // späť na číslo 0 dá pôvodnú sadu bit po bite
            let spat = klon_pps(&r, nove, 0).unwrap();
            assert_eq!(orchidea_hevc::rbsp(&orchidea_hevc::jednotky_annex_b(&spat)[0][1..]), pps);
        }
        assert!(klon_pps(&pps, 5, 1).is_none());
        assert_eq!(
            (dlzka_ue(0), dlzka_ue(1), dlzka_ue(2), dlzka_ue(3), dlzka_ue(6), dlzka_ue(7)),
            (1, 3, 3, 5, 5, 7)
        );
        assert_eq!((dlzka_se(0), dlzka_se(-6), dlzka_se(1)), (1, 7, 3));
    }

    /// Veľkosť chyby prepisu idc 2 → 0: obraz sa od presného (idc 2) líši **len v 3 riadkoch nad a pod hranou rezu**
    /// (norma 8.7.2: filter mení p0–p2 a q0–q2) a prepísaný tok dekóduje B rovnako ako tok s idc 0. Dnešná chyba
    /// hardvéru sú 4 celé riadky nad každou hranou s rozdielom do 255.
    #[test]
    fn h331_prepis_idc2_chyba_je_mala() {
        let o = vzory();
        let idc2 = video::h264_rebrik_rezy(&o, true, FilterRebrika::Ucinny, 8, true);
        let presne = video::h264_sw_obrazy(&idc2.concat()).unwrap();
        let (von, _, _) = prepis(&idc2);
        let po = video::h264_sw_obrazy(&von.concat()).unwrap();
        assert_eq!(po.len(), 3);
        // 16 radov makroblokov, 8 rezov po 2 radoch → hrany rezov na riadkoch 32, 64, …
        let (mut inych, mut najviac) = (0usize, 0u8);
        for (a, b) in presne.iter().zip(&po) {
            for (i, (&x, &y)) in a.y.iter().zip(&b.y).enumerate() {
                if x != y {
                    let r = i / ROZMER.0;
                    let k_hrane = (r + 3) % 32;
                    assert!(r >= 29 && k_hrane < 6, "bod mimo okolia hrany rezu: riadok {r}");
                    inych += 1;
                    najviac = najviac.max(x.abs_diff(y));
                }
            }
            for (ca, cb) in [(&a.cb, &b.cb), (&a.cr, &b.cr)] {
                for (i, (&x, &y)) in ca.iter().zip(cb.iter()).enumerate() {
                    let r = i / (ROZMER.0 / 2);
                    assert!(x == y || (r + 2) % 16 < 4, "farba mimo okolia hrany rezu: riadok {r}");
                }
            }
        }
        let bodov = 3 * ROZMER.0 * ROZMER.1;
        println!("H331_PREPIS idc2→0: iných bodov jasu {inych} z {bodov}, najväčší rozdiel {najviac}");
        assert!(inych > 0, "filter cez hranu rezu obraz mení (inak by skúška nič nemerala)");
        assert!(inych * 100 < bodov * 15, "najviac 6 z 32 riadkov");
    }

    /// Rozbehová snímka: jedna prístupová jednotka so SPS filmu, vlastnou PPS s voľným číslom a rezom IDR; B ju
    /// dekóduje ako čiernu snímku a tok za ňou dekóduje bit po bite rovnako ako bez nej. Posiela sa raz po každom
    /// spustení dekodéra a len pred obraz IDR.
    #[test]
    fn h331_rozbehova_snimka() {
        let o = vzory();
        let toky = video::h264_rebrik(&o, true, FilterRebrika::Ucinny);
        let bez = video::h264_sw_obrazy(&toky.concat()).unwrap();
        let mut ob = Obchadzka::nova(true, true);
        let mut prva = toky[0].clone();
        ob.paket(&mut prva);
        let (rozbeh, riadok) = ob.rozbeh(&prva).expect("prvý IDR po spustení dekodéra");
        assert_eq!(
            riadok.unwrap(),
            format!("FILM_H264_ROZBEH poradie=1 bajtov={} pps=1 mb=20x16 (H331)", rozbeh.len())
        );
        // rad I_PCM (20 × 384 B) a pár bitov na ostatné makrobloky
        assert!((7680..9000).contains(&rozbeh.len()), "{}", rozbeh.len());
        let typy: Vec<u8> = orchidea_hevc::jednotky_annex_b(&rozbeh).iter().map(|j| j[0] & 0x1F).collect();
        assert_eq!(typy, [typ::SPS, typ::PPS, typ::IDR]);
        assert!(ob.rozbeh(&prva).is_none(), "len raz po spustení dekodéra");
        let mut cely = rozbeh.clone();
        cely.extend(toky.concat());
        let s_rozbehom = video::h264_sw_obrazy(&cely).unwrap();
        assert_eq!(s_rozbehom.len(), bez.len() + 1);
        let cierna = &s_rozbehom[0];
        assert_eq!((cierna.sirka, cierna.vyska), ROZMER);
        assert!(cierna.y.iter().all(|&b| b == 16) && cierna.cb.iter().chain(&cierna.cr).all(|&b| b == 128));
        assert!(s_rozbehom[1..] == bez[..], "film za rozbehovou snímkou bit po bite ako bez nej");
        // po posune (nový dekodér) znova; idr_pic_id sa líši od nasledujúceho IDR (7.4.3)
        ob.novy_dekoder();
        let mut druha = toky[1].clone();
        ob.paket(&mut druha);
        let (rozbeh2, _) = ob.rozbeh(&druha).expect("IDR po posune");
        assert!(rozbeh2 != rozbeh, "iné idr_pic_id (nasledujúci IDR má 1, prvý 0)");
        // brána po novom dekodéri pustí paket so sadami – SPS a PPS filmu pred druhou snímkou
        let mut po_posune = rozbeh2;
        for j in orchidea_hevc::jednotky_annex_b(&toky[0]).iter().take(2) {
            po_posune.extend_from_slice(&[0, 0, 0, 1]);
            po_posune.extend_from_slice(j);
        }
        po_posune.extend_from_slice(&toky[1]);
        let d = video::h264_sw_obrazy(&po_posune).unwrap();
        assert!(d.len() == 2 && d[1] == bez[1]);
        assert_eq!(ob.rozbehov, 2);
        // jednotka bez IDR (obraz P/I otvorenej skupiny) rozbehovú snímku nedostane – s dôvodom v súhrne
        ob.novy_dekoder();
        let mut nie_idr = vec![0, 0, 0, 1, 0x41, 0x9A, 0x00];
        ob.paket(&mut nie_idr);
        assert!(ob.rozbeh(&nie_idr).is_none());
        assert!(ob.riadok().unwrap().contains("rozbehov=2 bez_rozbehu=1:nie_idr "), "{:?}", ob.riadok());
        // neznáme sady → bez rozbehu; vypnutá samomeraním → dôvod samomeranie
        let mut bez_sad = Obchadzka::nova(true, false);
        let len_rez: Vec<u8> = orchidea_hevc::jednotky_annex_b(&toky[0])
            .iter()
            .filter(|j| j[0] & 0x1F == typ::IDR)
            .flat_map(|j| [&[0, 0, 0, 1][..], j].concat())
            .collect();
        assert!(bez_sad.rozbeh(&len_rez).is_none());
        assert!(bez_sad.riadok().unwrap().contains("bez_rozbehu=1:sady "));
        let mut vypnuta = Obchadzka::nova(true, false).bez_rozbehu_podla_samomerania();
        vypnuta.paket(&mut toky[0].clone());
        assert!(vypnuta.rozbeh(&toky[0]).is_none());
        assert!(vypnuta.riadok().unwrap().contains("rozbehov=0 bez_rozbehu=1:samomeranie "));
    }

    /// Rozbehová snímka pre rôzne sady SPS: typ poradia obrazov 0 a 2, dlhšie `frame_num`, obraz 1920 × 1088; polia
    /// (PAFF/MBAFF) a iný formát ako 8 bitov 4:2:0 ju nedostanú.
    #[test]
    fn h331_rozbehova_snimka_podla_sps() {
        let (toky, _) = video::h264_dc(1920, 1088, 1);
        let sps_nal = orchidea_hevc::jednotky_annex_b(&toky[0])[0].to_vec();
        let sps = Sps::citaj(&orchidea_hevc::rbsp(&sps_nal[1..])).unwrap();
        assert_eq!((sps.sirka_mb, sps.vyska_mb()), (120, 68));
        let j = rozbehova_jednotka(&sps, &sps_nal, 3, 7).unwrap();
        assert!(j.len() < 60_000, "1080p: rad PCM 46 kB + ostatné makrobloky ({} B)", j.len());
        let d = video::h264_sw_obrazy(&j).unwrap();
        assert_eq!((d.len(), d[0].sirka, d[0].vyska), (1, 1920, 1088));
        assert!(d[0].y.iter().all(|&b| b == 16));
        // typ poradia 0 (pic_order_cnt_lsb) a 9-bitové frame_num: hlavička rezu má polia navyše – B ju prečíta
        let lsb = Sps { poc: TypPoc::Lsb { log2_max_lsb: 6 }, log2_max_frame_num: 9, ..sps.clone() };
        let a = rozbehova_jednotka(&lsb, &sps_nal, 3, 7).unwrap();
        assert!((1..=2).contains(&(a.len() - j.len())), "o 5 + 6 bitov dlhšia hlavička rezu");
        let d = video::h264_sw_obrazy(&a);
        assert!(
            d.is_err(),
            "sada z toku má typ poradia 2 – s upravenou sa hlavička nezhoduje (kontrola skúšky)"
        );
        for zly in [
            Sps { len_snimky: false, ..sps.clone() },
            Sps { chroma_format_idc: 2, ..sps.clone() },
            Sps { bity_jasu: 10, ..sps.clone() },
        ] {
            assert_eq!(rozbehova_jednotka(&zly, &sps_nal, 3, 7), Err(BezRozbehu::Format));
        }
    }

    /// Záznam samomerania na karte: „nepomaha“ rozbehovú snímku v prehrávači vypne, „pomaha“ ju vráti; bez záznamu
    /// sa posiela a „pomaha“ sa zbytočne nezapisuje.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn h331_zaznam_samomerania() {
        let d = std::env::temp_dir().join(format!("orchidea-h331-rozbeh-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let m = crate::s3::Priecinok(d.clone());
        assert!(!vypnuta_samomeranim(&m), "bez záznamu sa posiela");
        assert!(!zapis_vysledok(&m, true).unwrap(), "pomaha bez záznamu sa nezapisuje");
        assert!(zapis_vysledok(&m, false).unwrap());
        assert!(vypnuta_samomeranim(&m));
        assert!(!zapis_vysledok(&m, false).unwrap(), "bez zmeny sa nezapisuje");
        assert!(zapis_vysledok(&m, true).unwrap());
        assert!(!vypnuta_samomeranim(&m));
        let _ = std::fs::remove_dir_all(&d);
    }
}
