//! H74 (A, 7. 12. 2026): **brána pred hardvérovým dekodérom** – po štarte, posune, nespojitosti prúdu (HLS
//! `EXT-X-DISCONTINUITY`, strata paketov MPEG-TS) a pri novom prehrávači po zmene stopy ide do dekodéra až prvý
//! **bod náhodného prístupu**; všetko pred ním sa zahodí.
//!
//! Postreh vlastníka (02 X96, 7. 12. 21:10): po zmene stopy a po posune „film sa rozštvorčekoval na veľké sivšie
//! plochy“. Dekodér, ktorý dostane obraz P alebo B bez obrazov, na ktoré sa odkazuje, ich nahradí neznámym obsahom –
//! meson-vdec takú snímku vydá bez príznaku chyby (jadro Linux `drivers/staging/media/meson/vdec/codec_h264.c`:
//! pri `ERROR_FLAG` len zápis do ladiaceho záznamu a `amvdec_dst_buf_done_idx`), na obrazovke sú sivé bloky, kým
//! nepríde ďalší obraz IDR.
//!
//! Bod náhodného prístupu (normy):
//! - **H.264** (ITU-T H.264, 7.4.1.2.4 a tabuľka 7-1): obraz IDR (`nal_unit_type` 5); obraz s SEI „recovery point“
//!   (príloha D.2.8, `payloadType` 6); obraz I (`slice_type` 2, 4, 7, 9 – I a SI), ktorý kontajner označil ako
//!   kľúčový (Matroska `SimpleBlock` kľúčový bit, ISO BMFF `stss`/`sample_is_non_sync_sample` 0). Obraz I bez IDR je
//!   **otvorený** prístup: obrazy za ním v poradí dekódovania s **menším časom zobrazenia** (vedúce obrazy otvorenej
//!   skupiny) sa smú odkazovať na obrazy pred ním. Vedúce obrazy bez odkazov (`nal_ref_idc` 0) sa zahodia, s odkazmi
//!   idú do dekodéra (inak medzera vo `frame_num`), ich snímky sa nezobrazia ([`Brana::skryt_pred`]).
//! - **HEVC** (ITU-T H.265, 7.4.2.2, tabuľka 7-1): obrázky IRAP (`nal_unit_type` 16–23: BLA, IDR, CRA). Obrázky
//!   RASL (8, 9) patriace k IRAP, od ktorého sa začalo, sa nedajú dekódovať (8.1.3: `NoRaslOutputFlag` = 1) – zahodia
//!   sa až po ďalší IRAP.
//! - Ostatné toky (AV1, VP9, VP8, MPEG-2): kľúčový paket podľa kontajnera.
//!
//! Sady parametrov: prevodník R5a ich vkladá pred prvý paket po prerušení a pred kľúčové pakety. Keď brána zahodí
//! paket so sadami a prvý pustený paket ich nemá (bod obnovy SEI bez kľúčového bitu), vloží pred neho posledné
//! zahodené sady – dekodér po novom štarte (meson-vdec po posune) by bez nich nevedel nič.
//!
//! Po **novom štarte dekodéra** (otvorenie, posun pri meson-vdec, reštart strážcom) H.264 a HEVC navyše čakajú na
//! bod prístupu **so sadami parametrov** (v pakete alebo odložené zo zahodených) – dekodér bez SPS/PPS obraz
//! nerozoberie (IPTV 7. 12. 21:36: čierna obrazovka so zvukom, `dekodovanych=8 zobrazenych=0`). Po nespojitosti
//! bez reštartu dekodér sady pozná.
//!
//! Poistka: tok bez bodu prístupu (napr. H.264 s postupnou obnovou bez obrazov I a bez SEI) by inak nezačal nikdy –
//! po [`POISTKA_PAKETOV`] zahodených paketoch s obrazom sa brána otvorí na najbližšom obraze.
//!
//! [`StrazObrazu`]: keď po (re)štarte dekodéra a otvorení brány nie je obraz a dekodér [`BEZ_OBRAZU`] nevráti
//! žiadnu snímku, hoci v ňom pakety čakajú, prehrávač dekodér reštartuje a začne od ďalšieho bodu prístupu.
//!
//! **H148 (A, 9. 12. 2026) – čakanie po posune, pokračovaní a štarte stanice** (bod 9 skúšky 8. 12.: „po posune
//! niekedy čierna obrazovka“). Rozbor denníka 02 X96 ([F]): všetky tri dlhé čakania (20:28 pokračovanie 7760 ms,
//! 20:37 posun +10 s 8258 ms, IPTV stanica 52 13 885 ms) mali `zahodenych=0` – brána nezahodila **ani jeden**
//! paket, prvý paket obrazu po zatvorení už bol IDR. Sekundy teda neboli čakanie na kľúčovú snímku, ale na **prvý
//! paket obrazu zo zdroja** (sieť, server S3 prekladá, spájanie samostatného zvuku HLS). Riadok `FILM_BRANA` to
//! odteraz rozlíši: `cakanie_na_udaje_ms` (po prvý paket obrazu), `kluc_po_ms` (mediálny čas od prvého paketu po
//! bod prístupu), `druh` presne podľa normy a `zdroj` bodu prístupu. Navyše:
//! - **druh bodu prístupu** ([`DruhPristupu`]): `idr` (H.264 `nal_unit_type` 5, HEVC IDR_W_RADL/IDR_N_LP),
//!   `cra`, `bla` (HEVC 21, 16–18), `irap` (HEVC rezervované IRAP 22, 23), `recovery` (H.264 SEI recovery point,
//!   D.2.8), `i` (H.264 obraz I – kľúčový podľa kontajnera, alebo po lehote), `kluc` (iné toky), `poistka`;
//! - **obraz I po lehote** ([`LEHOTA_I_NS`]): živý prúd H.264 bez IDR, bez SEI bodu obnovy a bez kľúčového bitu
//!   (MPEG-TS `random_access_indicator`) nečaká na poistku ([`POISTKA_PAKETOV`] ≈ 6–12 s) – po 2 s mediálneho času
//!   sa brána otvorí na prvom obraze I (všetky rezy I/SI, `slice_type` 7 alebo 9; pri `slice_type` 2/4 prvý rez)
//!   ako otvorený prístup (vedúce obrazy skryté ako pri obraze I s kľúčovým bitom). Norma takému obrazu nezaručuje
//!   čistý obraz (P za ním sa smie odkazovať aj pred neho – 8.2.5.3) – krátke chyby sú lepšie ako sekundy čiernej.
//!   HEVC: obrázok I bez IRAP sa z hlavičky rezu nedá rozpoznať bez PPS (`num_extra_slice_header_bits`) – len IRAP.
//!
//! **H152 (nález H150 D4) – poistky obrazu I po lehote** (meson-vdec, 02 X96: sivé/zelené plochy, reštarty dookola):
//! - po lehote sa berie len obraz, ktorého **všetky rezy** sú I/SI (ITU-T H.264, 7.4.3: `slice_type` 2, 4, 7, 9;
//!   pri 7 a 9 norma zaručuje rovnaký typ všetkých rezov obrazu, pri 2 a 4 sa prejdú všetky rezy paketu) – obraz
//!   s rezmi P by mal chýbajúce odkazy hneď v sebe;
//! - keď po otvorení na obraze I po lehote (a pred ďalším skutočným bodom prístupu – IDR, SEI bod obnovy, kľúčový
//!   bit) nasledoval **reštart dekodéra strážcom** alebo **chyba dekodéra** ([`Brana::zlyhanie_dekodera`]), lehota
//!   I sa **vypne do konca prúdu** (stanice, filmu): brána čaká na skutočný bod prístupu (alebo poistku) – inak by
//!   sa otvárala na obraze I a strážca reštartoval dookola, každý raz s novým nahraním firmvéru. Riadok
//!   `FILM_BRANA_LEHOTA_I vypnuta dovod=restart|chyba` a v súhrne `restartov_po_i`, `chyb_po_i`, `i_ciastocnych`,
//!   `lehota_i`.
//!
//! **H158 (nález H157 D1, d1):** chybná snímka sa počíta len v **okne po otvorení** na obraze I ([`OKNO_PO_I_NS`],
//! bez časov [`OKNO_PO_I_OBRAZOV`]) – predtým ju vypla aj jediná chybná snímka kedykoľvek neskôr (02 X96:
//! `chybnych=1` pri každom výpadku siete IPTV) a každá ďalšia nespojitosť potom čakala na poistku (12 s).
//! Reštart strážcom sa počíta ako doteraz (strážca reštartuje len keď od otvorenia ešte nebol obraz na obrazovke).
//! PAFF: obraz I vysielaný ako dve polia v jednom pakete (pole I + pole P) – rozhodujú rezy prvého poľa
//! ([`vsetky_rezy_i`]).

use std::time::{Duration, Instant};

use orchidea_media::r5::TokVidea;

/// Po koľkých zahodených paketoch s obrazom sa brána otvorí aj bez bodu prístupu (≈ 6 s pri 50, 12,5 s pri 24
/// snímkach/s – dlhšia skupina obrazov sa v bežných filmoch a vysielaní nevyskytuje).
pub const POISTKA_PAKETOV: u32 = 300;
/// **H148:** H.264 bez bodu prístupu takto dlho (mediálny čas od prvého zahodeného obrazu, ns) → brána sa otvorí na
/// prvom obraze I (otvorený prístup, druh `i`).
pub const LEHOTA_I_NS: i64 = 2_000_000_000;
/// **H148:** bez časov paketov namiesto [`LEHOTA_I_NS`] počet zahodených obrazov (2 s pri 25 snímkach/s).
pub const LEHOTA_I_PAKETOV: u32 = 50;
/// **H158 (nález H157 D1):** chybná snímka z dekodéra sa za zlyhanie otvorenia na obraze I po lehote počíta len
/// takto dlho po otvorení (mediálny čas paketov poslaných dekodéru) – neskoršia chyba (výpadok siete, poškodený
/// paket) s otvorením nesúvisí. 5 s pokryje oneskorenie dekodéra (fronta niekoľkých snímok) aj niekoľko skupín
/// obrazov za obrazom I.
pub const OKNO_PO_I_NS: i64 = 5_000_000_000;
/// **H158:** bez časov paketov namiesto [`OKNO_PO_I_NS`] počet obrazov poslaných dekodéru (5 s pri 25 snímkach/s).
pub const OKNO_PO_I_OBRAZOV: u32 = 125;
/// Najviac bajtov odložených sád parametrov (bežne pod 1 kB; HEVC so SEI do niekoľko kB).
const NAJVIAC_SAD: usize = 64 << 10;

/// Druh bodu náhodného prístupu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pristup {
    /// H.264 IDR, HEVC IDR – po ňom sa nič neodkazuje dozadu.
    Uzavrety,
    /// H.264 obraz I bez IDR (bod obnovy, kľúčový podľa kontajnera), HEVC CRA a BLA – vedúce obrazy sa môžu
    /// odkazovať na obrazy pred ním.
    Otvoreny,
}

/// **H148:** druh bodu náhodného prístupu podľa normy (slovo do riadku `FILM_BRANA druh=`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhPristupu {
    /// H.264 IDR (`nal_unit_type` 5), HEVC IDR_W_RADL a IDR_N_LP (19, 20)
    Idr,
    /// HEVC CRA_NUT (21)
    Cra,
    /// HEVC BLA_W_LP, BLA_W_RADL, BLA_N_LP (16–18)
    Bla,
    /// HEVC rezervované IRAP (RSV_IRAP_VCL22, 23)
    Irap,
    /// H.264 obraz za SEI „recovery point“ (D.2.8)
    Obnova,
    /// H.264 obraz I bez IDR – kľúčový podľa kontajnera alebo po [`LEHOTA_I_NS`]
    ObrazI,
    /// iné toky – kľúčový paket podľa kontajnera
    Kluc,
}

impl DruhPristupu {
    pub fn slovo(self) -> &'static str {
        match self {
            DruhPristupu::Idr => "idr",
            DruhPristupu::Cra => "cra",
            DruhPristupu::Bla => "bla",
            DruhPristupu::Irap => "irap",
            DruhPristupu::Obnova => "recovery",
            DruhPristupu::ObrazI => "i",
            DruhPristupu::Kluc => "kluc",
        }
    }
}

/// Čo brána z paketu vyčítala (len hlavičky jednotiek NAL a začiatok hlavičky rezu – nič sa nedekóduje).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RozborPaketu {
    /// paket nesie obraz (rez / obrázok VCL)
    pub obraz: bool,
    pub pristup: Option<Pristup>,
    /// H148: druh bodu prístupu (spolu s `pristup`)
    pub druh: Option<DruhPristupu>,
    /// H148: H.264 obraz I (`slice_type` 2, 4, 7, 9 prvého rezu) – aj bez kľúčového bitu a bez SEI
    pub i_obraz: bool,
    /// H.264: obraz bez odkazov (`nal_ref_idc` 0)
    pub bez_odkazov: bool,
    /// HEVC: obrázok RASL (8, 9)
    pub rasl: bool,
    /// paket má sady parametrov pred obrazom (H.264 SPS/PPS, HEVC VPS/SPS/PPS)
    pub sady: bool,
}

/// Jednotky NAL toku Annex B: (začiatok, koniec) obsahu za počiatočným kódom (bez neho). Koniec je pred ďalším
/// počiatočným kódom (nuly `trailing_zero_8bits` pred štvorbajtovým kódom sa odrežú).
struct JednotkyNal<'a> {
    d: &'a [u8],
    p: usize,
}

/// Prvý počiatočný kód `00 00 01` od polohy `od` – poloha bajtu za ním.
fn za_kodom(d: &[u8], od: usize) -> Option<usize> {
    let mut i = od;
    while i + 3 <= d.len() {
        // rýchly skok: tretí bajt kódu je 1 – ak d[i + 2] > 1, kód nezačína ani na i, ani na i + 1
        if d[i + 2] > 1 {
            i += 3;
        } else if d[i + 2] == 1 && d[i] == 0 && d[i + 1] == 0 {
            return Some(i + 3);
        } else {
            i += 1;
        }
    }
    None
}

impl<'a> JednotkyNal<'a> {
    fn nove(d: &'a [u8]) -> JednotkyNal<'a> {
        JednotkyNal { d, p: za_kodom(d, 0).unwrap_or(d.len()) }
    }
}

impl<'a> Iterator for JednotkyNal<'a> {
    type Item = (usize, usize);
    fn next(&mut self) -> Option<(usize, usize)> {
        if self.p >= self.d.len() {
            return None;
        }
        let zaciatok = self.p;
        let (mut koniec, dalsi) = match za_kodom(self.d, zaciatok) {
            Some(z) => (z - 3, z),
            None => (self.d.len(), self.d.len()),
        };
        while koniec > zaciatok && self.d[koniec - 1] == 0 && dalsi < self.d.len() {
            koniec -= 1;
        }
        self.p = dalsi;
        Some((zaciatok, koniec))
    }
}

/// Čítač bitov RBSP priamo z EBSP (vynechá bajt 0x03 za dvoma nulami – emulation_prevention_three_byte, 7.4.1).
struct Bity<'a> {
    d: &'a [u8],
    bajt: usize,
    bit: u8,
    nul: u8,
}

impl<'a> Bity<'a> {
    fn nove(d: &'a [u8]) -> Bity<'a> {
        Bity { d, bajt: 0, bit: 0, nul: 0 }
    }

    fn bit(&mut self) -> Option<u32> {
        if self.bit == 0 {
            // nový bajt: 0x03 za dvoma nulami je vložený bajt – preskočí sa
            if self.nul >= 2 && self.d.get(self.bajt) == Some(&3) {
                self.bajt += 1;
                self.nul = 0;
            }
            let b = *self.d.get(self.bajt)?;
            self.nul = if b == 0 { self.nul + 1 } else { 0 };
        }
        let b = self.d[self.bajt];
        let v = (b >> (7 - self.bit)) & 1;
        self.bit += 1;
        if self.bit == 8 {
            self.bit = 0;
            self.bajt += 1;
        }
        Some(u32::from(v))
    }

    /// ue(v) – Exp-Golomb bez znamienka (9.1); najviac 31 núl.
    fn ue(&mut self) -> Option<u32> {
        let mut nul = 0;
        while self.bit()? == 0 {
            nul += 1;
            if nul > 31 {
                return None;
            }
        }
        let mut v = 0u32;
        for _ in 0..nul {
            v = (v << 1) | self.bit()?;
        }
        Some(((1u64 << nul) - 1 + u64::from(v)) as u32)
    }
}

/// RBSP z EBSP (bez vložených bajtov 0x03) – len pre krátke jednotky (SEI).
fn rbsp(d: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(d.len());
    let mut nul = 0;
    for &b in d {
        if nul >= 2 && b == 3 {
            nul = 0;
            continue;
        }
        nul = if b == 0 { nul + 1 } else { 0 };
        v.push(b);
    }
    v
}

/// SEI H.264 (7.3.2.3) obsahuje správu „recovery point“ (`payloadType` 6, D.2.8)?
fn sei_bod_obnovy(nal: &[u8]) -> bool {
    let r = rbsp(nal.get(1..).unwrap_or_default());
    let mut i = 0;
    // more_rbsp_data: posledný bajt nesie rbsp_stop_one_bit
    while i + 1 < r.len() {
        let mut typ = 0usize;
        while let Some(&b) = r.get(i) {
            typ += b as usize;
            i += 1;
            if b != 0xFF {
                break;
            }
        }
        let mut velkost = 0usize;
        while let Some(&b) = r.get(i) {
            velkost += b as usize;
            i += 1;
            if b != 0xFF {
                break;
            }
        }
        if typ == 6 {
            return true;
        }
        i = i.saturating_add(velkost);
    }
    false
}

/// Rozbor paketu toku `tok` (Annex B) – po prvý obraz (rez); `klucovy` = kľúčový podľa kontajnera.
pub fn rozober(tok: TokVidea, d: &[u8], klucovy: bool) -> RozborPaketu {
    let mut r = RozborPaketu::default();
    match tok {
        TokVidea::H264 => {
            let mut obnova = false;
            for (od, po) in JednotkyNal::nove(d) {
                let n = &d[od..po];
                let Some(&h) = n.first() else { continue };
                let (ref_idc, typ) = ((h >> 5) & 3, h & 0x1F);
                match typ {
                    // SPS, PPS, rozšírenie SPS, podmnožina SPS
                    7 | 8 | 13 | 15 => r.sady = true,
                    6 => obnova |= sei_bod_obnovy(n),
                    5 => {
                        r.obraz = true;
                        r.i_obraz = true;
                        r.pristup = Some(Pristup::Uzavrety);
                        r.druh = Some(DruhPristupu::Idr);
                        return r;
                    }
                    1 => {
                        r.obraz = true;
                        r.bez_odkazov = ref_idc == 0;
                        let mut b = Bity::nove(&n[1..]);
                        // first_mb_in_slice, slice_type (7.3.3); 2, 4 = I, SI (7–9 = všetky rezy obrazu rovnaké)
                        let typ_rezu = b.ue().and_then(|_| b.ue());
                        r.i_obraz = typ_rezu.is_some_and(|t| t % 5 == 2 || t % 5 == 4);
                        if obnova {
                            r.pristup = Some(Pristup::Otvoreny);
                            r.druh = Some(DruhPristupu::Obnova);
                        } else if klucovy && r.i_obraz {
                            r.pristup = Some(Pristup::Otvoreny);
                            r.druh = Some(DruhPristupu::ObrazI);
                        }
                        return r;
                    }
                    _ => {}
                }
            }
        }
        TokVidea::Hevc => {
            for (od, po) in JednotkyNal::nove(d) {
                let n = &d[od..po];
                let Some(&h) = n.first() else { continue };
                let typ = (h >> 1) & 0x3F;
                match typ {
                    32..=34 => r.sady = true,
                    0..=31 => {
                        r.obraz = true;
                        r.rasl = matches!(typ, 8 | 9);
                        (r.pristup, r.druh) = match typ {
                            19 | 20 => (Some(Pristup::Uzavrety), Some(DruhPristupu::Idr)),
                            16..=18 => (Some(Pristup::Otvoreny), Some(DruhPristupu::Bla)),
                            21 => (Some(Pristup::Otvoreny), Some(DruhPristupu::Cra)),
                            22 | 23 => (Some(Pristup::Otvoreny), Some(DruhPristupu::Irap)),
                            _ => (None, None),
                        };
                        r.i_obraz = r.pristup.is_some();
                        return r;
                    }
                    _ => {}
                }
            }
        }
        _ => {
            r.obraz = !d.is_empty();
            r.pristup = klucovy.then_some(Pristup::Uzavrety);
            r.druh = klucovy.then_some(DruhPristupu::Kluc);
        }
    }
    r
}

/// **H152 (nález H150 D4):** H.264 paket nesie obraz, ktorého **všetky rezy** sú I alebo SI (ITU-T H.264, 7.4.3:
/// `slice_type` 2, 4, 7, 9). Pri `slice_type` 7 a 9 prvého rezu to zaručuje norma (ostatné rezy obrazu majú ten
/// istý typ alebo o 5 menší), pri 2 a 4 sa prejdú všetky rezy paketu (paket = celý obraz – PES MPEG-TS, blok
/// Matroska, vzorka ISO BMFF). Rez IDR (`nal_unit_type` 5) je vždy I.
///
/// **H158 (nález H157 d1):** rozhoduje len **prvý obraz** paketu – rez s `first_mb_in_slice` 0 po prvom reze začína
/// ďalší obraz (PAFF: obraz I vysielaný ako pole I a pole P v jednom PES; pole P sa bežne odkazuje na pole I toho
/// istého rámca). Predtým rez P druhého poľa obraz vylúčil a brána čakala na poistku (12 s).
fn vsetky_rezy_i(d: &[u8]) -> bool {
    let mut rezov = 0u32;
    for (od, po) in JednotkyNal::nove(d) {
        let n = &d[od..po];
        let Some(&h) = n.first() else { continue };
        match h & 0x1F {
            5 => rezov += 1,
            1 => {
                let mut b = Bity::nove(&n[1..]);
                let Some(prvy_mb) = b.ue() else { return false };
                if rezov > 0 && prvy_mb == 0 {
                    // ďalší obraz (druhé pole) – prvý mal všetky rezy I
                    return true;
                }
                let Some(t) = b.ue() else { return false };
                if t % 5 != 2 && t % 5 != 4 {
                    return false;
                }
                if rezov == 0 && t >= 5 {
                    return true;
                }
                rezov += 1;
            }
            _ => {}
        }
    }
    rezov > 0
}

/// Sady parametrov z paketu (jednotky NAL aj s počiatočnými kódmi) – na vloženie pred prvý pustený paket; `true`
/// = medzi nimi je sada sekvencie (H.264 SPS, HEVC VPS/SPS) – začína novú skupinu sád.
fn sady_z(tok: TokVidea, d: &[u8]) -> (Vec<u8>, bool) {
    let mut v = Vec::new();
    let mut sekvencia = false;
    for (od, po) in JednotkyNal::nove(d) {
        let Some(&h) = d.get(od) else { continue };
        let (sada, sps) = match tok {
            TokVidea::H264 => (matches!(h & 0x1F, 7 | 8 | 13 | 15), matches!(h & 0x1F, 7 | 15)),
            TokVidea::Hevc => (matches!((h >> 1) & 0x3F, 32..=34), matches!((h >> 1) & 0x3F, 32 | 33)),
            _ => (false, false),
        };
        if sada {
            sekvencia |= sps;
            v.extend_from_slice(&[0, 0, 0, 1]);
            v.extend_from_slice(&d[od..po]);
        }
    }
    (v, sekvencia)
}

/// Počty brány za film (riadok `FILM_BRANA`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StatBrany {
    /// pakety zahodené pred bodom prístupu (štart, posun, nespojitosť)
    pub pred_klucom: u64,
    /// vedúce obrazy zahodené po otvorenom prístupe (H.264 bez odkazov, HEVC RASL)
    pub veducich: u64,
    /// koľkokrát sa brána otvorila na bode prístupu
    pub otvoreni: u64,
    /// koľkokrát ju otvorila poistka (bod prístupu neprišiel)
    pub poistka: u64,
    /// koľkokrát sa pred prvý pustený paket vložili odložené sady parametrov
    pub vlozenych_sad: u64,
    /// body prístupu zahodené po novom štarte dekodéra, lebo sady parametrov ešte neprišli
    pub bez_sad: u64,
    /// snímky vedúcich obrazov s odkazmi, ktoré sa nezobrazili ([`Brana::skryt_pred`])
    pub skrytych: u64,
    /// H148: otvorenia na obraze I po [`LEHOTA_I_NS`] (bez IDR, SEI aj kľúčového bitu)
    pub i_po_lehote: u64,
    /// H152: reštarty dekodéra strážcom po otvorení na obraze I po lehote (pred ďalším skutočným bodom prístupu)
    pub restartov_po_i: u64,
    /// H152: chybné snímky z dekodéra po otvorení na obraze I po lehote (pred ďalším skutočným bodom prístupu)
    pub chyb_po_i: u64,
    /// H152: obrazy I po lehote nepustené, lebo nie všetky ich rezy sú I/SI
    pub i_ciastocnych: u64,
}

/// Brána: zatvorená po štarte, [`Brana::zavri`] a pri pakete s `prerusenie`; otvorí ju bod náhodného prístupu.
#[derive(Debug)]
pub struct Brana {
    tok: TokVidea,
    otvorena: bool,
    /// zahodených paketov s obrazom od zatvorenia (poistka)
    zahodenych: u32,
    /// sady parametrov zo zahodených paketov
    sady: Vec<u8>,
    /// okno vedúcich obrazov po otvorenom prístupe, ktorým sa brána otvorila: čas bodu prístupu (H.264) – platí
    /// po ďalší bod prístupu
    okno_h264: Option<i64>,
    /// HEVC: RASL sa zahadzujú po ďalší IRAP
    okno_rasl: bool,
    /// snímky s časom pred týmto sa nezobrazia (H.264 vedúce obrazy s odkazmi)
    skryt_pred: Option<i64>,
    /// druh posledného otvorenia (do riadku `FILM_BRANA`)
    posledne: Option<&'static str>,
    /// dekodér začína odznova (otvorenie, reštart) – H.264 a HEVC až od bodu prístupu so sadami parametrov
    potrebuje_sady: bool,
    /// H148: čas prvého zahodeného obrazu od zatvorenia (lehota obrazu I)
    prvy_zahodeny: Option<i64>,
    /// H152: brána sa naposledy otvorila na obraze I po lehote a skutočný bod prístupu odvtedy ešte neprešiel
    od_i: bool,
    /// **H158:** okno chybných snímok po otvorení na obraze I – (čas otvorenia, obrazov poslaných odvtedy); `None` =
    /// okno skončilo (alebo brána sa na obraze I neotvorila)
    okno_i: Option<(Option<i64>, u32)>,
    /// H152: po otvorení na obraze I po lehote nasledoval reštart alebo chyba dekodéra – lehota I vypnutá do konca
    /// prúdu (brána čaká na IDR, SEI bod obnovy, kľúčový bit alebo poistku)
    bez_lehoty_i: bool,
    pub stat: StatBrany,
}

impl Brana {
    pub fn nova(tok: TokVidea) -> Brana {
        Brana {
            tok,
            otvorena: false,
            zahodenych: 0,
            sady: Vec::new(),
            okno_h264: None,
            okno_rasl: false,
            skryt_pred: None,
            posledne: None,
            potrebuje_sady: true,
            prvy_zahodeny: None,
            od_i: false,
            okno_i: None,
            bez_lehoty_i: false,
            stat: StatBrany::default(),
        }
    }

    /// Dekodér začne odznova (posun pri meson-vdec, reštart strážcom): zatvorí bránu a ďalší bod prístupu musí mať
    /// sady parametrov (v pakete alebo odložené).
    pub fn novy_dekoder(&mut self) {
        self.zavri();
        self.potrebuje_sady = true;
    }

    /// Zatvorí bránu (posun, nespojitosť): ďalej až od bodu prístupu.
    pub fn zavri(&mut self) {
        self.otvorena = false;
        self.zahodenych = 0;
        self.sady.clear();
        self.okno_h264 = None;
        self.okno_rasl = false;
        self.skryt_pred = None;
        self.prvy_zahodeny = None;
        self.od_i = false;
        self.okno_i = None;
    }

    /// **H152 (nález H150 D4):** dekodér zlyhal – `restart` = strážca ho reštartuje (bez obrazu), inak vrátil chybnú
    /// snímku. Ak sa brána naposledy otvorila na obraze I po lehote a skutočný bod prístupu odvtedy neprešiel,
    /// započíta sa to a lehota I sa vypne do konca prúdu. Volať **pred** [`Brana::novy_dekoder`]. Vráti `true`, keď
    /// sa lehota práve vypla (riadok do denníka).
    ///
    /// **H158 (nález H157 D1):** chybná snímka len v okne po otvorení ([`OKNO_PO_I_NS`] / [`OKNO_PO_I_OBRAZOV`]);
    /// reštart strážcom bez okna – strážca reštartuje, len keď od otvorenia ešte nebol obraz na obrazovke.
    pub fn zlyhanie_dekodera(&mut self, restart: bool) -> bool {
        if !self.od_i || (!restart && self.okno_i.is_none()) {
            return false;
        }
        if restart {
            self.stat.restartov_po_i += 1;
        } else {
            self.stat.chyb_po_i += 1;
        }
        !std::mem::replace(&mut self.bez_lehoty_i, true)
    }

    /// H152: lehota obrazu I je vypnutá (po zlyhaní dekodéra za obrazom I).
    pub fn bez_lehoty_i(&self) -> bool {
        self.bez_lehoty_i
    }

    pub fn otvorena(&self) -> bool {
        self.otvorena
    }

    /// Snímky s časom zobrazenia pred týmto časom (ns) sa nemajú zobraziť – vedúce obrazy otvoreného prístupu.
    #[cfg(test)]
    pub fn skryt_pred(&self) -> Option<i64> {
        self.skryt_pred
    }

    /// Druh posledného otvorenia ([`DruhPristupu::slovo`] alebo `poistka`).
    pub fn posledne(&self) -> Option<&'static str> {
        self.posledne
    }

    fn otvor(&mut self, druh: &'static str) {
        self.otvorena = true;
        self.zahodenych = 0;
        self.posledne = Some(druh);
    }

    /// Posúdi paket pre dekodér: `true` = poslať (pri otvorení môžu pribudnúť sady parametrov na začiatku `data`),
    /// `false` = zahodiť.
    pub fn posud(
        &mut self,
        data: &mut Vec<u8>,
        pts_ns: Option<i64>,
        klucovy: bool,
        prerusenie: bool,
    ) -> bool {
        if prerusenie {
            self.zavri();
        }
        let mut r = rozober(self.tok, data, klucovy);
        if !self.otvorena {
            // H148: H.264 bez bodu prístupu dlhšie ako LEHOTA_I_NS – prvý obraz I ako otvorený prístup; H152: len
            // keď sú I všetky jeho rezy a lehota nie je vypnutá zlyhaním dekodéra po predošlom obraze I
            let po_lehote = r.pristup.is_none()
                && r.i_obraz
                && self.tok == TokVidea::H264
                && !self.bez_lehoty_i
                && self.lehota_i_uplynula(pts_ns)
                && {
                    let vsetky = vsetky_rezy_i(data);
                    if !vsetky {
                        self.stat.i_ciastocnych += 1;
                    }
                    vsetky
                };
            if po_lehote {
                r.pristup = Some(Pristup::Otvoreny);
                r.druh = Some(DruhPristupu::ObrazI);
            }
            let druh = match r.druh {
                Some(d) => d.slovo(),
                None if r.obraz && self.zahodenych >= POISTKA_PAKETOV => "poistka",
                None => {
                    if r.obraz && self.prvy_zahodeny.is_none() {
                        self.prvy_zahodeny = pts_ns.or(Some(i64::MIN));
                    }
                    self.zahod_pred_klucom(&r, data);
                    return false;
                }
            };
            let s_obrazom = matches!(self.tok, TokVidea::H264 | TokVidea::Hevc);
            if s_obrazom && druh != "poistka" && self.potrebuje_sady && !r.sady && self.sady.is_empty() {
                // bod prístupu bez SPS/PPS po novom štarte dekodéra – dekodér by ho nerozobral; čaká sa ďalej
                self.stat.bez_sad += 1;
                if self.prvy_zahodeny.is_none() {
                    self.prvy_zahodeny = pts_ns.or(Some(i64::MIN));
                }
                self.zahod_pred_klucom(&r, data);
                return false;
            }
            if druh == "poistka" {
                self.stat.poistka += 1;
            } else {
                self.stat.otvoreni += 1;
            }
            if po_lehote {
                self.stat.i_po_lehote += 1;
            }
            if !r.sady && !self.sady.is_empty() {
                let mut s = std::mem::take(&mut self.sady);
                s.extend_from_slice(data);
                *data = s;
                self.stat.vlozenych_sad += 1;
                self.potrebuje_sady = false;
            }
            if r.sady {
                self.potrebuje_sady = false;
            }
            self.sady.clear();
            self.otvor(druh);
            self.od_i = po_lehote;
            self.okno_i = po_lehote.then_some((pts_ns, 0));
            if r.pristup == Some(Pristup::Otvoreny) {
                match self.tok {
                    TokVidea::H264 => {
                        self.okno_h264 = pts_ns;
                        self.skryt_pred = pts_ns;
                    }
                    TokVidea::Hevc => self.okno_rasl = true,
                    _ => {}
                }
            }
            return true;
        }
        if r.sady {
            self.potrebuje_sady = false;
        }
        if r.pristup.is_some() {
            // ďalší bod prístupu: vedúce obrazy ďalších skupín majú svoje odkazy dekódované
            self.okno_h264 = None;
            self.okno_rasl = false;
            self.od_i = false;
            self.okno_i = None;
            return true;
        }
        // H158 (nález H157 D1): okno chybných snímok po otvorení na obraze I skončí po OKNO_PO_I_NS mediálneho času
        // (bez časov po OKNO_PO_I_OBRAZOV obrazoch)
        if r.obraz
            && let Some((od, obrazov)) = self.okno_i.as_mut()
        {
            *obrazov = obrazov.saturating_add(1);
            let koniec = match (*od, pts_ns) {
                (Some(a), Some(t)) => t.saturating_sub(a) >= OKNO_PO_I_NS,
                _ => *obrazov >= OKNO_PO_I_OBRAZOV,
            };
            if koniec {
                self.okno_i = None;
            }
        }
        if self.okno_rasl && r.rasl {
            self.stat.veducich += 1;
            return false;
        }
        if let (Some(k), Some(t)) = (self.okno_h264, pts_ns)
            && t < k
            && r.bez_odkazov
        {
            self.stat.veducich += 1;
            return false;
        }
        true
    }

    /// H148: od prvého zahodeného obrazu uplynulo [`LEHOTA_I_NS`] mediálneho času (bez časov: [`LEHOTA_I_PAKETOV`]
    /// zahodených obrazov).
    fn lehota_i_uplynula(&self, pts_ns: Option<i64>) -> bool {
        match (self.prvy_zahodeny, pts_ns) {
            (Some(prvy), Some(t)) if prvy != i64::MIN => t.saturating_sub(prvy) >= LEHOTA_I_NS,
            _ => self.zahodenych >= LEHOTA_I_PAKETOV,
        }
    }

    /// Paket pred bodom prístupu sa zahodí; jeho sady parametrov sa odložia (sada sekvencie začne novú skupinu,
    /// samotné PPS sa pridajú k odloženým).
    fn zahod_pred_klucom(&mut self, r: &RozborPaketu, data: &[u8]) {
        if r.obraz {
            self.zahodenych += 1;
        }
        self.stat.pred_klucom += 1;
        if r.sady {
            let (s, sekvencia) = sady_z(self.tok, data);
            if sekvencia || self.sady.len() + s.len() > NAJVIAC_SAD {
                self.sady.clear();
            }
            if s.len() <= NAJVIAC_SAD {
                self.sady.extend_from_slice(&s);
            }
        }
    }

    /// Snímka s časom zobrazenia `pts_ns` sa nemá zobraziť (vedúci obraz otvoreného prístupu) – započíta ju.
    pub fn skryt(&mut self, pts_ns: i64) -> bool {
        let s = self.skryt_pred.is_some_and(|k| pts_ns < k);
        if s {
            self.stat.skrytych += 1;
        }
        s
    }
}

/// Bez snímky z dekodéra takto dlho (od otvorenia brány alebo poslednej snímky; pakety v ňom čakajú) a bez obrazu
/// od (re)štartu → reštart dekodéra.
pub const BEZ_OBRAZU: Duration = Duration::from_secs(3);
/// Najviac reštartov za sebou bez obrazu (potom sa už len čaká – zlý prúd, sieť).
pub const NAJVIAC_RESTARTOV: u32 = 3;

/// **H148:** odkiaľ je bod prístupu, na ktorom sa brána otvorila (riadok `FILM_BRANA zdroj=`): `index` – posun
/// v súbore podľa indexu kontajnera (Matroska `Cues`, ISO BMFF `stss`), `segment` – posun HLS na začiatok segmentu
/// s cieľom (RFC 8216), `prud` – štart, nespojitosť, reštart dekodéra (bod prístupu priamo z prúdu).
pub const ZDROJ_INDEX: &str = "index";
pub const ZDROJ_SEGMENT: &str = "segment";
pub const ZDROJ_PRUD: &str = "prud";

/// H74: strážca obrazu po (re)štarte dekodéra a dôvody zatvorenia brány (riadok `FILM_BRANA`).
#[derive(Debug)]
pub struct StrazObrazu {
    /// dôvod posledného zatvorenia brány: `start`, `posun`, `nespojitost`, `bez_obrazu`
    dovod: &'static str,
    /// H148: odkiaľ prúd po zatvorení začína ([`ZDROJ_INDEX`], [`ZDROJ_SEGMENT`], [`ZDROJ_PRUD`])
    zdroj: &'static str,
    zatvorena_od: Instant,
    /// H148: prvý paket obrazu po zatvorení (okamih a čas paketu) – čakanie na údaje a mediálny čas po bod prístupu
    prvy_paket: Option<(Instant, Option<i64>)>,
    /// pri zatvorení sa dekodér reštartoval (posun, bez_obrazu)
    restart: bool,
    /// stav počítadiel brány pri zatvorení (zahodené a vložené sady do riadku)
    pred_klucom: u64,
    vlozenych_sad: u64,
    /// od (re)štartu dekodéra ešte nebola snímka na obrazovke
    caka_na_obraz: bool,
    /// posledný pokrok dekodéra (otvorenie brány, snímka) – kým čaká na obraz
    pokrok: Option<Instant>,
    restartov_za_sebou: u32,
    /// reštarty strážcom za film
    pub restartov: u32,
}

impl StrazObrazu {
    pub fn nova(teraz: Instant) -> StrazObrazu {
        StrazObrazu {
            dovod: "start",
            zdroj: ZDROJ_PRUD,
            zatvorena_od: teraz,
            prvy_paket: None,
            restart: false,
            pred_klucom: 0,
            vlozenych_sad: 0,
            caka_na_obraz: true,
            pokrok: None,
            restartov_za_sebou: 0,
            restartov: 0,
        }
    }

    /// Brána sa zatvorila (`restart` = dekodér začína odznova – potom sa čaká na obraz; `zdroj` – H148, odkiaľ
    /// prúd pokračuje).
    pub fn zatvorena(
        &mut self,
        dovod: &'static str,
        zdroj: &'static str,
        restart: bool,
        b: &Brana,
        teraz: Instant,
    ) {
        self.dovod = dovod;
        self.zdroj = zdroj;
        self.zatvorena_od = teraz;
        self.prvy_paket = None;
        self.restart = restart;
        self.pred_klucom = b.stat.pred_klucom;
        self.vlozenych_sad = b.stat.vlozenych_sad;
        if restart {
            self.caka_na_obraz = true;
            self.pokrok = None;
        }
    }

    /// **H148:** paket obrazu zo zdroja, kým je brána zatvorená (volať pred [`Brana::posud`]) – zapamätá sa prvý.
    pub fn paket(&mut self, teraz: Instant, pts_ns: Option<i64>) {
        if self.prvy_paket.is_none() {
            self.prvy_paket = Some((teraz, pts_ns));
        }
    }

    /// Brána sa otvorila na pakete s časom `pts_ns` – vráti riadok `FILM_BRANA` (len čísla a slová).
    ///
    /// `cakanie_na_idr_ms` = od zatvorenia po otvorenie (ako doteraz, spolu s čakaním na údaje); **H148:**
    /// `cakanie_na_udaje_ms` = od zatvorenia po prvý paket obrazu zo zdroja (sieť, server), `kluc_po_ms` = mediálny
    /// čas od prvého paketu po bod prístupu (`-` bez časov), `zdroj` = [`ZDROJ_INDEX`] / [`ZDROJ_SEGMENT`] /
    /// [`ZDROJ_PRUD`]. Čisté čakanie na kľúčovú snímku = `cakanie_na_idr_ms − cakanie_na_udaje_ms`.
    pub fn otvorena(&mut self, b: &Brana, teraz: Instant, pts_ns: Option<i64>) -> String {
        if self.caka_na_obraz {
            self.pokrok = Some(teraz);
        }
        let (prvy, prvy_pts) = self.prvy_paket.unwrap_or((teraz, pts_ns));
        let kluc_po = match (prvy_pts, pts_ns) {
            (Some(a), Some(k)) => (k.saturating_sub(a).max(0) / 1_000_000).to_string(),
            _ => "-".into(),
        };
        format!(
            "FILM_BRANA dovod={} druh={} cakanie_na_idr_ms={} zahodenych={} vlozene_sady={} restart_dekodera={} \
             restartov={} zdroj={} cakanie_na_udaje_ms={} kluc_po_ms={kluc_po}",
            self.dovod,
            b.posledne().unwrap_or("-"),
            teraz.saturating_duration_since(self.zatvorena_od).as_millis(),
            b.stat.pred_klucom.saturating_sub(self.pred_klucom),
            if b.stat.vlozenych_sad > self.vlozenych_sad { "ano" } else { "nie" },
            if self.restart { "ano" } else { "nie" },
            self.restartov,
            self.zdroj,
            prvy.saturating_duration_since(self.zatvorena_od).as_millis(),
        )
    }

    /// Dekodér vrátil snímku.
    pub fn snimka(&mut self, teraz: Instant) {
        if self.pokrok.is_some() {
            self.pokrok = Some(teraz);
        }
    }

    /// Snímka je na obrazovke – strážca do ďalšieho (re)štartu nič nerobí.
    pub fn zobrazena(&mut self) {
        self.caka_na_obraz = false;
        self.pokrok = None;
        self.restartov_za_sebou = 0;
    }

    /// Treba reštart dekodéra? `caka_paketov` = v dekodéri sú pakety bez snímky. Počas pauzy a keď dekodér nič
    /// nemá (sieť nestíha) sa čas nepočíta.
    pub fn treba_restart(&mut self, teraz: Instant, caka_paketov: bool, pauza: bool) -> bool {
        let Some(p) = self.pokrok.filter(|_| self.caka_na_obraz) else { return false };
        if pauza || !caka_paketov {
            self.pokrok = Some(teraz);
            return false;
        }
        if teraz.saturating_duration_since(p) < BEZ_OBRAZU || self.restartov_za_sebou >= NAJVIAC_RESTARTOV {
            return false;
        }
        self.restartov_za_sebou += 1;
        self.restartov += 1;
        true
    }

    /// Riadok `FILM_BRANA_SUHRN` na konci filmu.
    pub fn suhrn(&self, b: &Brana) -> String {
        let s = &b.stat;
        format!(
            "FILM_BRANA_SUHRN pred_klucom={} veducich={} skrytych={} otvoreni={} poistka={} vlozenych_sad={} \
             bez_sad={} restartov={} i_po_lehote={} restartov_po_i={} chyb_po_i={} i_ciastocnych={} lehota_i={}",
            s.pred_klucom,
            s.veducich,
            s.skrytych,
            s.otvoreni,
            s.poistka,
            s.vlozenych_sad,
            s.bez_sad,
            self.restartov,
            s.i_po_lehote,
            s.restartov_po_i,
            s.chyb_po_i,
            s.i_ciastocnych,
            if b.bez_lehoty_i() { "vypnuta" } else { "zapnuta" }
        )
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    const SPS: &[u8] = &[0, 0, 0, 1, 0x67, 0x64, 0x00, 0x28, 0xAC];
    const PPS: &[u8] = &[0, 0, 0, 1, 0x68, 0xEE, 0x3C, 0x80];

    /// Paket H.264: `nal` = bajt hlavičky, `typ_rezu` = slice_type (first_mb_in_slice 0); obsah nesie poradie.
    fn rez(nal: u8, typ_rezu: u32, n: u32) -> Vec<u8> {
        rez_od(nal, 0, typ_rezu, n)
    }

    /// Ako [`rez`], rez začína makroblokom `prvy_mb` (first_mb_in_slice) – ďalší rez toho istého obrazu.
    fn rez_od(nal: u8, prvy_mb: u32, typ_rezu: u32, n: u32) -> Vec<u8> {
        // ue(0) = „1“, ue(k) = (počet núl) 0… 1 (k + 1 binárne)
        let ue = |k: u32| -> Vec<u8> {
            let v = k + 1;
            let bitov = 32 - v.leading_zeros();
            let mut b = vec![0u8; (bitov - 1) as usize];
            for i in (0..bitov).rev() {
                b.push(((v >> i) & 1) as u8);
            }
            b
        };
        let mut bity = ue(prvy_mb);
        bity.extend(ue(typ_rezu));
        bity.push(1);
        while bity.len() % 8 != 0 {
            bity.push(0);
        }
        let mut d = vec![0, 0, 0, 1, nal];
        d.extend(bity.chunks(8).map(|c| c.iter().fold(0u8, |a, &x| (a << 1) | x)));
        d.extend_from_slice(&n.to_be_bytes().map(|b| b | 0x10));
        d
    }

    fn idr(n: u32) -> Vec<u8> {
        [SPS, PPS, &rez(0x65, 7, n)].concat()
    }
    fn p(n: u32) -> Vec<u8> {
        rez(0x41, 5, n)
    }
    fn b_bez(n: u32) -> Vec<u8> {
        rez(0x01, 6, n)
    }
    fn b_ref(n: u32) -> Vec<u8> {
        rez(0x21, 6, n)
    }
    fn i_otv(n: u32) -> Vec<u8> {
        [SPS, PPS, &rez(0x61, 7, n)].concat()
    }
    /// SEI s bodom obnovy (payloadType 6, veľkosť 1) pred rezom P.
    fn p_s_obnovou(n: u32) -> Vec<u8> {
        [&[0, 0, 0, 1, 0x06, 0x06, 0x01, 0x84, 0x80][..], &p(n)].concat()
    }

    #[test]
    fn rozbor_h264_podla_normy() {
        let r = rozober(TokVidea::H264, &idr(0), true);
        assert_eq!(r.pristup, Some(Pristup::Uzavrety));
        assert!(r.obraz && r.sady);
        let r = rozober(TokVidea::H264, &p(1), false);
        assert_eq!((r.pristup, r.bez_odkazov, r.obraz), (None, false, true));
        // obraz P s kľúčovým bitom kontajnera nie je bod prístupu
        assert_eq!(rozober(TokVidea::H264, &p(1), true).pristup, None);
        assert!(rozober(TokVidea::H264, &b_bez(2), false).bez_odkazov);
        assert!(!rozober(TokVidea::H264, &b_ref(2), false).bez_odkazov);
        // obraz I bez IDR: len s kľúčovým bitom alebo s bodom obnovy
        assert_eq!(rozober(TokVidea::H264, &i_otv(3), true).pristup, Some(Pristup::Otvoreny));
        assert_eq!(rozober(TokVidea::H264, &i_otv(3), false).pristup, None);
        assert_eq!(rozober(TokVidea::H264, &p_s_obnovou(4), false).pristup, Some(Pristup::Otvoreny));
        // slice_type 2 (I po rezoch) aj 4 (SI)
        assert_eq!(rozober(TokVidea::H264, &rez(0x41, 2, 5), true).pristup, Some(Pristup::Otvoreny));
        assert_eq!(rozober(TokVidea::H264, &rez(0x41, 4, 5), true).pristup, Some(Pristup::Otvoreny));
        // trojbajtový počiatočný kód, AUD pred rezom
        let d = [&[0, 0, 1, 0x09, 0xF0][..], &[0, 0, 1], &rez(0x65, 7, 9)[4..]].concat();
        assert_eq!(rozober(TokVidea::H264, &d, false).pristup, Some(Pristup::Uzavrety));
        assert_eq!(rozober(TokVidea::H264, &[], true), RozborPaketu::default());
    }

    #[test]
    fn citac_bitov_vynecha_vlozeny_bajt() {
        // 00 00 03 01: RBSP 00 00 01 – ue z bitov „0000 0000 0000 0000 0000 0001“ by bez vynechania bolo iné
        let mut b = Bity::nove(&[0x00, 0x00, 0x03, 0x01, 0x80]);
        for _ in 0..16 {
            assert_eq!(b.bit(), Some(0));
        }
        assert_eq!(b.ue(), Some((1 << 7) - 1 + 64)); // 7 núl, potom 1, potom 1000000
        assert_eq!(rbsp(&[0, 0, 3, 1, 0, 0, 3, 0]), vec![0, 0, 1, 0, 0, 0]);
    }

    /// Falošný prúd: IDR každých `n` obrazov, medzi nimi P (čas = poradie × 40 ms).
    fn prud(n: u32, dlzka: u32) -> Vec<(Vec<u8>, i64, bool)> {
        (0..dlzka)
            .map(|i| if i % n == 0 { (idr(i), i as i64 * 40, true) } else { (p(i), i as i64 * 40, false) })
            .collect()
    }

    #[test]
    fn po_posune_do_stredu_skupiny_nic_pred_idr() {
        let mut b = Brana::nova(TokVidea::H264);
        let s = prud(12, 60);
        // štart: prvý paket je IDR
        for (i, (d, t, k)) in s.iter().take(20).enumerate() {
            let mut d = d.clone();
            assert!(b.posud(&mut d, Some(*t), *k, i == 0), "paket {i}");
        }
        // posun do stredu skupiny (paket 29): do dekodéra až IDR 36
        b.zavri();
        let mut poslane = Vec::new();
        for (i, (d, t, k)) in s.iter().enumerate().skip(29) {
            let mut d = d.clone();
            if b.posud(&mut d, Some(*t), *k, i == 29) {
                poslane.push(i);
            }
        }
        assert_eq!(poslane.first(), Some(&36));
        assert_eq!(poslane.len(), 60 - 36);
        assert_eq!(b.stat.pred_klucom, 7);
        assert_eq!(b.posledne(), Some("idr"));
        assert_eq!(b.skryt_pred(), None);
    }

    #[test]
    fn nespojitost_zatvori_branu() {
        let mut b = Brana::nova(TokVidea::H264);
        assert!(b.posud(&mut idr(0), Some(0), true, true));
        assert!(b.posud(&mut p(1), Some(40), false, false));
        // HLS EXT-X-DISCONTINUITY / strata paketov TS: prvý paket za ňou má `prerusenie`
        assert!(!b.posud(&mut p(2), Some(80), false, true));
        assert!(!b.posud(&mut p(3), Some(120), false, false));
        assert!(b.posud(&mut idr(4), Some(160), true, false));
        assert_eq!(b.stat.otvoreni, 2);
    }

    #[test]
    fn otvorena_skupina_h264_veduce_obrazy() {
        // poradie dekódovania: I(t=120) B-ref(40) B(0) B(80) P(280) B(160) …; I nie je IDR (kľúčový v kontajneri)
        let mut b = Brana::nova(TokVidea::H264);
        assert!(b.posud(&mut i_otv(0), Some(120), true, true));
        assert_eq!(b.skryt_pred(), Some(120));
        assert!(b.posud(&mut b_ref(1), Some(40), false, false), "vedúci s odkazmi ide (frame_num)");
        assert!(!b.posud(&mut b_bez(2), Some(0), false, false), "vedúci bez odkazov nie");
        assert!(!b.posud(&mut b_bez(3), Some(80), false, false));
        assert!(b.posud(&mut p(4), Some(280), false, false));
        assert!(b.posud(&mut b_bez(5), Some(160), false, false), "za kľúčom – nie vedúci");
        assert_eq!(b.stat.veducich, 2);
        // ďalší obraz I: jeho vedúce obrazy majú odkazy dekódované
        assert!(b.posud(&mut i_otv(6), Some(520), true, false));
        assert!(b.posud(&mut b_bez(7), Some(400), false, false));
        assert_eq!(b.skryt_pred(), Some(120), "skrývajú sa len vedúce obrazy prvého prístupu");
        // bod obnovy SEI bez kľúčového bitu otvorí bránu tiež
        b.zavri();
        assert_eq!(b.skryt_pred(), None);
        assert!(!b.posud(&mut p(8), Some(600), false, false));
        assert!(b.posud(&mut p_s_obnovou(9), Some(640), false, false));
        assert_eq!(b.posledne(), Some("recovery"));
    }

    #[test]
    fn hevc_irap_a_rasl() {
        let nal = |typ: u8| vec![0, 0, 0, 1, typ << 1, 0x01, 0xAF];
        let vps = [0, 0, 0, 1, 0x40, 0x01, 0x0C];
        let mut b = Brana::nova(TokVidea::Hevc);
        assert!(!b.posud(&mut nal(1), Some(0), false, true), "TRAIL_R pred IRAP");
        let mut cra = [&vps[..], &nal(21)].concat();
        assert!(b.posud(&mut cra, Some(200), true, false));
        assert!(!b.posud(&mut nal(8), Some(40), false, false), "RASL_N po CRA, od ktorého sa začalo");
        assert!(!b.posud(&mut nal(9), Some(80), false, false), "RASL_R");
        assert!(b.posud(&mut nal(7), Some(120), false, false), "RADL sa dekódovať dá");
        assert!(b.posud(&mut nal(1), Some(240), false, false));
        // ďalší CRA – jeho RASL už odkazy majú
        assert!(b.posud(&mut nal(21), Some(600), true, false));
        assert!(b.posud(&mut nal(8), Some(560), false, false));
        assert_eq!(b.stat.veducich, 2);
        assert_eq!(b.skryt_pred(), None);
        // IDR_W_RADL a IDR_N_LP sú uzavreté, BLA otvorené
        assert_eq!(rozober(TokVidea::Hevc, &nal(19), false).pristup, Some(Pristup::Uzavrety));
        assert_eq!(rozober(TokVidea::Hevc, &nal(20), false).pristup, Some(Pristup::Uzavrety));
        assert_eq!(rozober(TokVidea::Hevc, &nal(16), false).pristup, Some(Pristup::Otvoreny));
        assert_eq!(rozober(TokVidea::Hevc, &nal(1), true).pristup, None, "kľúčový bit nestačí");
    }

    #[test]
    fn ine_toky_podla_kontajnera() {
        let mut b = Brana::nova(TokVidea::Vp9);
        assert!(!b.posud(&mut vec![1, 2, 3], Some(0), false, true));
        assert!(b.posud(&mut vec![4, 5, 6], Some(40), true, false));
        assert!(b.posud(&mut vec![7], Some(80), false, false));
        assert_eq!(b.posledne(), Some("kluc"));
    }

    #[test]
    fn sady_parametrov_zo_zahodeneho_paketu() {
        let mut b = Brana::nova(TokVidea::H264);
        // prvý paket po prerušení nesie sady (R5a), ale je to obraz P – zahodí sa
        let mut prvy = [SPS, PPS, &p(0)].concat();
        assert!(!b.posud(&mut prvy, Some(0), false, true));
        // bod obnovy bez kľúčového bitu sady nemá – brána ich vloží
        let mut d = p_s_obnovou(1);
        let povodny = d.clone();
        assert!(b.posud(&mut d, Some(40), false, false));
        assert_eq!(d, [SPS, PPS, &povodny[..]].concat());
        assert_eq!(b.stat.vlozenych_sad, 1);
        // paket, ktorý sady má, sa nemení
        b.zavri();
        assert!(!b.posud(&mut [SPS, PPS, &p(2)].concat(), Some(80), false, false));
        let mut d = idr(3);
        let povodny = d.clone();
        assert!(b.posud(&mut d, Some(120), true, false));
        assert_eq!(d, povodny);
    }

    /// IPTV (7. 12. 21:36): prúd začal uprostred skupiny a prvé IDR nemalo SPS/PPS – dekodér po štarte až od IDR
    /// so sadami; sady z oddelených paketov (SPS, potom PPS) sa zložia.
    #[test]
    fn po_starte_az_idr_so_sadami() {
        let idr_bez = |n: u32| rez(0x65, 7, n);
        let mut b = Brana::nova(TokVidea::H264);
        assert!(!b.posud(&mut p(0), Some(0), false, true));
        assert!(!b.posud(&mut idr_bez(1), Some(40), true, false), "IDR bez SPS/PPS po štarte nie");
        assert_eq!(b.stat.bez_sad, 1);
        assert!(!b.posud(&mut p(2), Some(80), false, false));
        assert!(b.posud(&mut idr(3), Some(120), true, false), "IDR so sadami áno");
        assert_eq!(b.posledne(), Some("idr"));
        // nespojitosť bez reštartu: dekodér sady pozná – IDR bez nich stačí
        assert!(!b.posud(&mut p(4), Some(160), false, true));
        assert!(b.posud(&mut idr_bez(5), Some(200), true, false));
        // nový dekodér (posun pri meson-vdec): SPS a PPS v samostatných paketoch pred IDR sa vložia obe
        b.novy_dekoder();
        let sps_paket = [SPS, &p(6)].concat();
        let pps_paket = [PPS, &p(7)].concat();
        assert!(!b.posud(&mut sps_paket.clone(), Some(240), false, false));
        assert!(!b.posud(&mut pps_paket.clone(), Some(280), false, false));
        let mut d = idr_bez(8);
        let povodny = d.clone();
        assert!(b.posud(&mut d, Some(320), true, false));
        assert_eq!(d, [SPS, PPS, &povodny[..]].concat());
        // nová SPS začne novú skupinu (staré sady sa nezdvojujú)
        b.novy_dekoder();
        assert!(!b.posud(&mut sps_paket.clone(), Some(360), false, false));
        assert!(!b.posud(&mut sps_paket.clone(), Some(400), false, false));
        let mut d = idr_bez(9);
        assert!(b.posud(&mut d, Some(440), true, false));
        assert_eq!(d, [SPS, &idr_bez(9)[..]].concat());
    }

    #[test]
    fn skryte_veduce_obrazy_sa_rataju() {
        let mut b = Brana::nova(TokVidea::H264);
        assert!(b.posud(&mut i_otv(0), Some(120), true, true));
        assert!(b.skryt(40));
        assert!(!b.skryt(120));
        assert!(!b.skryt(160));
        assert_eq!(b.stat.skrytych, 1);
    }

    #[test]
    fn straz_restartuje_az_po_3_s_bez_snimky() {
        let t0 = Instant::now();
        let t = |ms: u64| t0 + Duration::from_millis(ms);
        let mut b = Brana::nova(TokVidea::H264);
        let mut s = StrazObrazu::nova(t0);
        // pred otvorením brány (čaká sa na IDR) sa nič nereštartuje
        assert!(!s.treba_restart(t(10_000), true, false));
        assert!(b.posud(&mut idr(0), Some(0), true, true));
        let r = s.otvorena(&b, t(500), Some(0));
        assert!(r.starts_with("FILM_BRANA dovod=start druh=idr cakanie_na_idr_ms=500 "), "{r}");
        assert!(r.ends_with(" zdroj=prud cakanie_na_udaje_ms=500 kluc_po_ms=0"), "{r}");
        assert!(r.contains(" restart_dekodera=nie"), "{r}");
        // 8 snímok, potom dekodér stojí (IPTV 21:36: dekodovanych=8 zobrazenych=0)
        s.snimka(t(900));
        assert!(!s.treba_restart(t(3800), true, false));
        // pauza a prázdny dekodér (sieť) sa nepočítajú
        assert!(!s.treba_restart(t(4000), true, true));
        assert!(!s.treba_restart(t(6900), true, false));
        assert!(!s.treba_restart(t(7000), false, false));
        assert!(!s.treba_restart(t(9900), true, false));
        assert!(s.treba_restart(t(10_000), true, false));
        s.zatvorena("bez_obrazu", ZDROJ_PRUD, true, &b, t(10_000));
        b.novy_dekoder();
        s.paket(t(10_100), Some(40));
        assert!(!b.posud(&mut p(1), Some(40), false, false));
        assert!(b.posud(&mut idr(2), Some(80), true, false));
        let r = s.otvorena(&b, t(10_400), Some(80));
        assert!(
            r.contains("dovod=bez_obrazu")
                && r.contains("zahodenych=1")
                && r.contains("restart_dekodera=ano")
        );
        assert!(r.contains(" restartov=1 zdroj=prud cakanie_na_udaje_ms=100 kluc_po_ms=0"), "{r}");
        // obraz je – strážca mlčí
        s.zobrazena();
        assert!(!s.treba_restart(t(60_000), true, false));
        // najviac NAJVIAC_RESTARTOV za sebou
        let mut n = 0;
        for i in 0..10u64 {
            s.zatvorena("posun", ZDROJ_SEGMENT, true, &b, t(100_000 * (i + 1)));
            s.otvorena(&b, t(100_000 * (i + 1)), None);
            if s.treba_restart(t(100_000 * (i + 1) + 3000), true, false) {
                n += 1;
            }
        }
        assert_eq!(n, NAJVIAC_RESTARTOV);
        assert!(s.suhrn(&b).starts_with("FILM_BRANA_SUHRN pred_klucom=1 "));
        assert!(
            s.suhrn(&b)
                .ends_with(" i_po_lehote=0 restartov_po_i=0 chyb_po_i=0 i_ciastocnych=0 lehota_i=zapnuta")
        );
    }

    #[test]
    fn h148_druh_pristupu_podla_normy() {
        let druh = |tok, d: &[u8], k| rozober(tok, d, k).druh.map(DruhPristupu::slovo);
        assert_eq!(druh(TokVidea::H264, &idr(0), true), Some("idr"));
        assert_eq!(druh(TokVidea::H264, &p_s_obnovou(1), false), Some("recovery"));
        assert_eq!(druh(TokVidea::H264, &i_otv(2), true), Some("i"));
        assert_eq!(
            druh(TokVidea::H264, &i_otv(2), false),
            None,
            "obraz I bez kľúčového bitu nie je hneď bod"
        );
        assert!(rozober(TokVidea::H264, &i_otv(2), false).i_obraz);
        assert!(!rozober(TokVidea::H264, &p(3), true).i_obraz);
        let nal = |typ: u8| vec![0, 0, 0, 1, typ << 1, 0x01, 0xAF];
        for (typ, slovo) in
            [(19, "idr"), (20, "idr"), (21, "cra"), (16, "bla"), (17, "bla"), (18, "bla"), (22, "irap")]
        {
            assert_eq!(druh(TokVidea::Hevc, &nal(typ), false), Some(slovo), "HEVC typ {typ}");
        }
        assert_eq!(druh(TokVidea::Hevc, &nal(1), true), None);
        assert_eq!(druh(TokVidea::Vp9, &[1, 2], true), Some("kluc"));
        assert_eq!(druh(TokVidea::Vp9, &[1, 2], false), None);
    }

    /// 25 snímok/s v ns: snímka `i` → čas.
    fn ns25(i: u32) -> i64 {
        i64::from(i) * 40_000_000
    }

    /// Prúd ako vysielanie MPEG-TS: IDR len každých 10 s, medzi nimi obraz I so sadami parametrov a so SEI bodom
    /// obnovy (`s_obnovou`) alebo bez neho každú 1 s, ostatné P; kľúčový bit kontajnera len pri IDR (a pri SEI –
    /// čítačka MPEG-TS ho tak nastaví, `klucova_jednotka`).
    fn vysielanie(s_obnovou: bool, dlzka: u32) -> Vec<(Vec<u8>, i64, bool)> {
        (0..dlzka)
            .map(|i| {
                if i.is_multiple_of(250) {
                    (idr(i), ns25(i), true)
                } else if i.is_multiple_of(25) && s_obnovou {
                    let sei = [0u8, 0, 0, 1, 0x06, 0x06, 0x01, 0x84, 0x80];
                    ([SPS, PPS, &sei[..], &rez(0x61, 7, i)].concat(), ns25(i), true)
                } else if i.is_multiple_of(25) {
                    (i_otv(i), ns25(i), false)
                } else {
                    (p(i), ns25(i), false)
                }
            })
            .collect()
    }

    /// Prvý pustený paket od štartu v polohe `od` (nový dekodér): (index, druh).
    fn prvy_pusteny(s: &[(Vec<u8>, i64, bool)], od: usize) -> Option<(usize, &'static str)> {
        let mut b = Brana::nova(TokVidea::H264);
        for (i, (d, t, k)) in s.iter().enumerate().skip(od) {
            let mut d = d.clone();
            if b.posud(&mut d, Some(*t), *k, i == od) {
                return Some((i, b.posledne().unwrap_or("-")));
            }
        }
        None
    }

    /// **H148 (bod 4 zadania):** stanica s IDR len každých 10 s a obrazmi I s SEI bodom obnovy každú 1 s – štart
    /// kdekoľvek dá prvý obraz do 1 s mediálneho času (bod obnovy, nie IDR o 10 s).
    #[test]
    fn h148_vysielanie_s_bodmi_obnovy_prvy_obraz_do_1_s() {
        let s = vysielanie(true, 600);
        for od in 1..500 {
            let (i, druh) = prvy_pusteny(&s, od).expect("brána sa otvorí");
            let cakanie_ns = s[i].1 - s[od].1;
            assert!(cakanie_ns < 1_000_000_000, "štart v snímke {od}: prvý obraz {i} po {cakanie_ns} ns");
            assert!(matches!(druh, "idr" | "recovery"), "{od}: {druh}");
        }
    }

    /// **H148:** obraz I bez SEI a bez kľúčového bitu – po [`LEHOTA_I_NS`] sa brána otvorí na ňom (druh `i`), nie
    /// až na IDR o 10 s alebo poistke 300 paketov.
    #[test]
    fn h148_obraz_i_po_lehote() {
        let s = vysielanie(false, 600);
        for od in [1usize, 30, 263, 300] {
            let (i, druh) = prvy_pusteny(&s, od).expect("brána sa otvorí");
            let cakanie_ns = s[i].1 - s[od].1;
            let do_idr = s.iter().skip(od).position(|(_, _, k)| *k).map(|x| x + od);
            if do_idr.is_some_and(|x| s[x].1 - s[od].1 <= LEHOTA_I_NS) {
                assert_eq!(druh, "idr", "{od}");
            } else {
                assert_eq!(druh, "i", "{od}");
                assert!(
                    (LEHOTA_I_NS..LEHOTA_I_NS + 1_000_000_000).contains(&cakanie_ns),
                    "{od}: {cakanie_ns}"
                );
            }
        }
        let mut b = Brana::nova(TokVidea::H264);
        for (i, (d, t, k)) in s.iter().enumerate().skip(30).take(80) {
            let _ = b.posud(&mut d.clone(), Some(*t), *k, i == 30);
        }
        assert_eq!((b.stat.i_po_lehote, b.posledne()), (1, Some("i")));
        // bez časov paketov: LEHOTA_I_PAKETOV zahodených obrazov
        let mut b = Brana::nova(TokVidea::H264);
        let mut pusteny = None;
        for (i, (d, _, k)) in s.iter().enumerate().skip(1).take(200) {
            if b.posud(&mut d.clone(), None, *k, i == 1) {
                pusteny = Some(i);
                break;
            }
        }
        assert_eq!(pusteny, Some(75), "prvý obraz I po 50 zahodených (snímky 1–74 bez 25 a 50)");
    }

    /// **H148:** riadok rozlíši čakanie na údaje od čakania na kľúčovú snímku – posun 20:37:01 (02 X96, 8. 12.):
    /// 8258 ms, `zahodenych=0` = prvý paket po 8258 ms už bol IDR.
    #[test]
    fn h148_riadok_cakanie_na_udaje_a_kluc() {
        let t0 = Instant::now();
        let t = |ms: u64| t0 + Duration::from_millis(ms);
        let mut b = Brana::nova(TokVidea::H264);
        let mut s = StrazObrazu::nova(t0);
        assert!(b.posud(&mut idr(0), Some(0), true, true));
        s.otvorena(&b, t(10), Some(0));
        // posun: prvý paket (IDR na začiatku segmentu) príde až po 8258 ms
        s.zatvorena("posun", ZDROJ_SEGMENT, true, &b, t(1000));
        b.novy_dekoder();
        s.paket(t(9258), Some(ns25(500)));
        assert!(b.posud(&mut idr(500), Some(ns25(500)), true, true));
        let r = s.otvorena(&b, t(9258), Some(ns25(500)));
        assert!(r.contains(" druh=idr cakanie_na_idr_ms=8258 zahodenych=0 "), "{r}");
        assert!(r.ends_with(" zdroj=segment cakanie_na_udaje_ms=8258 kluc_po_ms=0"), "{r}");
        // údaje hneď, kľúč o 0,52 s mediálneho času neskôr (13 obrazov P zahodených)
        s.zatvorena("posun", ZDROJ_INDEX, true, &b, t(20_000));
        b.novy_dekoder();
        let mut otvorena = None;
        for (k, i) in (512..600u32).enumerate() {
            let (mut d, kl) = if i.is_multiple_of(25) { (idr(i), true) } else { (p(i), false) };
            s.paket(t(20_005 + k as u64 * 2), Some(ns25(i)));
            if b.posud(&mut d, Some(ns25(i)), kl, k == 0) {
                otvorena = Some(s.otvorena(&b, t(20_005 + k as u64 * 2), Some(ns25(i))));
                break;
            }
        }
        let r = otvorena.unwrap();
        assert!(r.contains(" cakanie_na_idr_ms=31 zahodenych=13 "), "{r}");
        assert!(r.ends_with(" zdroj=index cakanie_na_udaje_ms=5 kluc_po_ms=520"), "{r}");
    }

    /// **H152 (nález H150 D4):** rozbor „všetky rezy I“ podľa 7.4.3.
    #[test]
    fn h152_vsetky_rezy_i_podla_normy() {
        assert!(vsetky_rezy_i(&i_otv(1)));
        assert!(vsetky_rezy_i(&idr(1)));
        assert!(vsetky_rezy_i(&[rez(0x61, 2, 1), rez_od(0x61, 60, 2, 2)].concat()));
        assert!(vsetky_rezy_i(&[rez(0x61, 2, 1), rez_od(0x61, 60, 4, 2)].concat()));
        assert!(!vsetky_rezy_i(&[rez(0x61, 2, 1), rez_od(0x41, 60, 0, 2)].concat()));
        assert!(!vsetky_rezy_i(&[rez(0x61, 2, 1), rez_od(0x41, 60, 5, 2)].concat()));
        assert!(!vsetky_rezy_i(&p(1)));
        assert!(!vsetky_rezy_i(&[SPS, PPS].concat()));
    }

    /// **H152 (nález H150 D4):** po lehote sa obraz I s rezom P nepustí (`i_ciastocnych`) – až obraz so všetkými rezmi
    /// I. Pred H152 sa brána otvorila na prvom (prvý rez I).
    #[test]
    fn h152_po_lehote_len_obraz_so_vsetkymi_rezmi_i() {
        let s: Vec<(Vec<u8>, i64, bool)> = (0..400u32)
            .map(|i| {
                if i.is_multiple_of(250) {
                    (idr(i), ns25(i), true)
                } else if i.is_multiple_of(50) {
                    // obraz I po rezoch: prvý rez I, druhý P
                    ([SPS, PPS, &rez(0x61, 2, i), &rez_od(0x41, 60, 0, i)].concat(), ns25(i), false)
                } else if i.is_multiple_of(25) {
                    // dva rezy I (slice_type 2)
                    ([SPS, PPS, &rez(0x61, 2, i), &rez_od(0x61, 60, 2, i)].concat(), ns25(i), false)
                } else {
                    (p(i), ns25(i), false)
                }
            })
            .collect();
        let mut b = Brana::nova(TokVidea::H264);
        let mut pusteny = None;
        for (i, (d, t, k)) in s.iter().enumerate().skip(1) {
            if b.posud(&mut d.clone(), Some(*t), *k, i == 1) {
                pusteny = Some((i, b.posledne()));
                break;
            }
        }
        // štart v 1: lehota uplynie v 51, prvý obraz I potom je 75 (všetky rezy I); štart v 30: lehota v 80, obraz
        // 100 má rez P (pred H152 sa brána otvorila na ňom), 125 áno
        assert_eq!(pusteny, Some((75, Some("i"))), "75 = prvý obraz I po lehote so všetkými rezmi I");
        let mut b = Brana::nova(TokVidea::H264);
        let mut pusteny = None;
        for (i, (d, t, k)) in s.iter().enumerate().skip(30) {
            if b.posud(&mut d.clone(), Some(*t), *k, i == 30) {
                pusteny = Some((i, b.posledne()));
                break;
            }
        }
        assert_eq!(pusteny, Some((125, Some("i"))), "100 má rez P");
        assert_eq!((b.stat.i_ciastocnych, b.stat.i_po_lehote), (1, 1));
    }

    /// **H152 (nález H150 D4):** reštart dekodéra (alebo chyba) po otvorení na obraze I po lehote vypne lehotu do
    /// konca prúdu – ďalší štart čaká na IDR (nie obraz I o 2 s a reštart o 3 s dookola). Reštart po skutočnom
    /// bode prístupu lehotu nevypne.
    #[test]
    fn h152_restart_po_obraze_i_vypne_lehotu() {
        let s = vysielanie(false, 800);
        let mut b = Brana::nova(TokVidea::H264);
        let mut st = StrazObrazu::nova(Instant::now());
        let mut i = 30;
        while !b.posud(&mut s[i].0.clone(), Some(s[i].1), s[i].2, i == 30) {
            i += 1;
        }
        assert_eq!((i, b.posledne()), (100, Some("i")));
        // strážca: 3 s bez obrazu → reštart
        assert!(b.zlyhanie_dekodera(true), "lehota sa práve vypla");
        assert!(!b.zlyhanie_dekodera(true), "druhý raz už nie");
        b.novy_dekoder();
        let mut j = i + 1;
        while !b.posud(&mut s[j].0.clone(), Some(s[j].1), s[j].2, j == i + 1) {
            j += 1;
        }
        assert_eq!((j, b.posledne()), (250, Some("idr")), "obrazy I 125–225 sa po reštarte nepustia");
        // ani po ďalšom zatvorení (nespojitosť) a ďalšom štarte – do konca prúdu
        let mut k = 260;
        while !b.posud(&mut s[k].0.clone(), Some(s[k].1), s[k].2, k == 260) {
            k += 1;
        }
        assert_eq!((k, b.posledne()), (500, Some("idr")));
        st.restartov = 1;
        let r = st.suhrn(&b);
        assert!(
            r.ends_with(" i_po_lehote=1 restartov_po_i=2 chyb_po_i=0 i_ciastocnych=0 lehota_i=vypnuta"),
            "{r}"
        );
        // chyba dekodéra za obrazom I – to isté; po skutočnom bode prístupu sa nič nepočíta
        let mut b = Brana::nova(TokVidea::H264);
        let mut i = 30;
        while !b.posud(&mut s[i].0.clone(), Some(s[i].1), s[i].2, i == 30) {
            i += 1;
        }
        assert!(b.zlyhanie_dekodera(false));
        assert_eq!((b.stat.chyb_po_i, b.bez_lehoty_i()), (1, true));
        let mut b = Brana::nova(TokVidea::H264);
        for (i, (d, t, k)) in s.iter().enumerate().skip(30).take(230) {
            let _ = b.posud(&mut d.clone(), Some(*t), *k, i == 30);
        }
        assert_eq!(b.stat.i_po_lehote, 1);
        assert!(!b.zlyhanie_dekodera(true), "IDR 250 prešiel – reštart nie je po obraze I");
        assert_eq!((b.stat.restartov_po_i, b.bez_lehoty_i()), (0, false));
    }

    /// **H158 (nález H157 d1):** PAFF – obraz I vysielaný ako dve polia v jednom pakete (PES): pole I (rezy I,
    /// `slice_type` 2) a pole P (`first_mb_in_slice` 0 = nový obraz). Rozhodujú len rezy prvého obrazu (poľa) –
    /// po lehote sa brána otvorí na ňom (druh `i`), nie až poistkou. Rez P v **tom istom** poli (first_mb > 0)
    /// obraz stále vylúči.
    #[test]
    fn h158_paff_pole_i_a_pole_p_v_jednom_pakete() {
        let pole_i = [rez(0x61, 2, 1), rez_od(0x61, 30, 2, 1)].concat();
        assert!(vsetky_rezy_i(&[&pole_i[..], &rez(0x41, 0, 1), &rez_od(0x41, 30, 0, 1)].concat()));
        assert!(vsetky_rezy_i(&[&pole_i[..], &rez(0x41, 5, 1)].concat()));
        assert!(!vsetky_rezy_i(&[rez(0x61, 2, 1), rez_od(0x41, 30, 0, 1), rez(0x41, 0, 1)].concat()));
        assert!(!vsetky_rezy_i(&[rez(0x41, 0, 1), rez(0x61, 2, 1)].concat()));
        let s: Vec<(Vec<u8>, i64, bool)> = (0..400u32)
            .map(|i| {
                let d = if i.is_multiple_of(25) {
                    [SPS, PPS, &rez(0x61, 2, i), &rez_od(0x61, 30, 2, i), &rez(0x41, 0, i)].concat()
                } else {
                    [rez(0x41, 0, i), rez(0x41, 0, i)].concat()
                };
                (d, ns25(i), false)
            })
            .collect();
        let mut b = Brana::nova(TokVidea::H264);
        assert_eq!(otvor_od(&mut b, &s, 30, true), Some((100, "i")), "pred H158 poistka v 330");
        assert_eq!((b.stat.i_ciastocnych, b.stat.i_po_lehote, b.stat.poistka), (0, 1, 0));
    }

    /// Prúd bez IDR, SEI bodu obnovy aj kľúčového bitu: obraz I (so sadami) každú 1 s, ostatné P.
    fn len_obrazy_i(dlzka: u32) -> Vec<(Vec<u8>, i64, bool)> {
        (0..dlzka).map(|i| (if i.is_multiple_of(25) { i_otv(i) } else { p(i) }, ns25(i), false)).collect()
    }

    /// Pustí pakety `od..` (pri `od` prerušenie) s časmi alebo bez nich; vráti prvý pustený (index, druh).
    fn otvor_od(
        b: &mut Brana,
        s: &[(Vec<u8>, i64, bool)],
        od: usize,
        s_casmi: bool,
    ) -> Option<(usize, &'static str)> {
        for (i, (d, t, k)) in s.iter().enumerate().skip(od) {
            if b.posud(&mut d.clone(), s_casmi.then_some(*t), *k, i == od) {
                return Some((i, b.posledne().unwrap_or("-")));
            }
        }
        None
    }

    /// **H158 (nález H157 D1):** chybná snímka **dlho po** otvorení na obraze I (02 X96: `chybnych=1` pri každom
    /// výpadku siete IPTV) lehotu I nevypne – ďalšia nespojitosť sa otvorí o 2 s na obraze I, nie o 12 s poistkou.
    /// V okne po otvorení ([`OKNO_PO_I_NS`], bez časov [`OKNO_PO_I_OBRAZOV`]) ju vypne ako doteraz.
    #[test]
    fn h158_chybna_po_okne_nevypne_lehotu() {
        let s = len_obrazy_i(1300);
        for s_casmi in [true, false] {
            // chyba 20 s po otvorení (mimo okna)
            let mut b = Brana::nova(TokVidea::H264);
            let (i, druh) = otvor_od(&mut b, &s, 30, s_casmi).unwrap();
            assert_eq!(druh, "i");
            for (j, (d, t, k)) in s.iter().enumerate().take(i + 500).skip(i + 1) {
                assert!(b.posud(&mut d.clone(), s_casmi.then_some(*t), *k, false), "{j}");
            }
            assert!(!b.zlyhanie_dekodera(false), "s_casmi={s_casmi}: chyba mimo okna lehotu nevypne");
            assert_eq!((b.stat.chyb_po_i, b.bez_lehoty_i()), (0, false));
            // nespojitosť v 700 → obraz I po lehote (750), nie poistka (1000)
            let (j, druh) = otvor_od(&mut b, &s, 700, s_casmi).unwrap();
            assert_eq!((j, druh), (750, "i"), "s_casmi={s_casmi}");
            // chyba hneď po otvorení (v okne) → lehota vypnutá ako v H152
            assert!(b.posud(&mut s[j + 1].0.clone(), s_casmi.then_some(s[j + 1].1), false, false));
            assert!(b.zlyhanie_dekodera(false), "s_casmi={s_casmi}: chyba v okne");
            assert_eq!((b.stat.chyb_po_i, b.bez_lehoty_i()), (1, true));
            let (k, druh) = otvor_od(&mut b, &s, 900, s_casmi).unwrap();
            assert_eq!((k, druh), (900 + POISTKA_PAKETOV as usize, "poistka"), "s_casmi={s_casmi}");
        }
        // reštart strážcom (od otvorenia ešte žiadny obraz na obrazovke) sa počíta aj po okne mediálneho času
        let mut b = Brana::nova(TokVidea::H264);
        let (i, _) = otvor_od(&mut b, &s, 30, true).unwrap();
        for (d, t, k) in s.iter().take(i + 300).skip(i + 1) {
            assert!(b.posud(&mut d.clone(), Some(*t), *k, false));
        }
        assert!(b.zlyhanie_dekodera(true));
        assert_eq!((b.stat.restartov_po_i, b.bez_lehoty_i()), (1, true));
    }

    #[test]
    fn poistka_bez_bodu_pristupu() {
        let mut b = Brana::nova(TokVidea::H264);
        for i in 0..POISTKA_PAKETOV {
            assert!(!b.posud(&mut p(i), Some(i as i64), false, i == 0));
        }
        assert!(b.posud(&mut p(POISTKA_PAKETOV), None, false, false));
        assert_eq!((b.stat.poistka, b.stat.otvoreni, b.posledne()), (1, 0, Some("poistka")));
    }
}
