//! Skúšobné video s presne známym obrazom (R165) – vlastný generátor tokov H.264 a HEVC.
//!
//! Hardvérový dekodér sa dá overiť len tak, že sa mu dá tok, ktorého výsledok vieme **na bod presne**. Bežné
//! video to nedovolí (kompresia so stratou – výsledok závisí od dekodéra). Preto KLÍČ skladá vlastné toky,
//! v ktorých je každý blok **PCM** – nekomprimované vzorky priamo v toku (H.264 makrobloky I_PCM, HEVC
//! kódovacie jednotky s pcm_flag). Dekodér ich musí vrátiť bit po bite; každá odchýlka je chyba dekodéra
//! alebo ovládača a jej poloha (riadok, stĺpec, rovina) ukáže, kde.
//!
//! * **H.264** – entropické kódovanie CAVLC: I_PCM je len číslo typu makrobloku (ue 25) a zarovnanie.
//! * **HEVC** – rez je vždy CABAC (aritmetické kódovanie): pre každú jednotku 16 × 16 sa zakóduje
//!   `part_mode` (jeden binárny symbol s kontextom), `pcm_flag` (ukončovací symbol a vyprázdnenie kódera),
//!   zarovnanie, vzorky a znovuspustenie kódera – presne podľa ITU-T H.265, kap. 9.3.
//!
//! Vzor obrazu mení každý bod inak (vodorovne, zvisle aj po snímkach), takže zámena riadkov, rovín, poradia
//! snímok alebo posun o bod sa nedá skryť.
//!
//! Všetko je vlastný kód bez cudzích knižníc; generátor sa v CI overuje porovnaním s nezávislým dekodérom.

/// Obraz 4:2:0 v troch rovinách (Y, Cb, Cr) bez zarovnania riadkov.
#[derive(Debug, Clone, PartialEq)]
pub struct Obraz {
    pub sirka: usize,
    pub vyska: usize,
    pub y: Vec<u8>,
    pub cb: Vec<u8>,
    pub cr: Vec<u8>,
}

/// Vzorový obraz snímky `n` – každý bod, riadok, rovina a snímka má inú hodnotu (aj nulu a 255, aby sa
/// v toku objavili postupnosti, ktoré treba chrániť pred zámenou so štartovacím kódom 00 00 01).
pub fn vzor(sirka: usize, vyska: usize, n: usize) -> Obraz {
    let mut y = Vec::with_capacity(sirka * vyska);
    for r in 0..vyska {
        for s in 0..sirka {
            // pomalý vodorovný a zvislý prechod + jemná šachovnica + posun po snímkach
            let v = (s * 3 + r * 5 + n * 17 + ((s ^ r) & 4) * 9) & 0xFF;
            y.push(if (s / 16 + r / 16 + n).is_multiple_of(7) { 0 } else { v as u8 });
        }
    }
    let (cs, cv) = (sirka / 2, vyska / 2);
    let mut cb = Vec::with_capacity(cs * cv);
    let mut cr = Vec::with_capacity(cs * cv);
    for r in 0..cv {
        for s in 0..cs {
            cb.push(((s * 7 + r * 2 + n * 29 + 40) & 0xFF) as u8);
            cr.push(((255 + s + r * 11 + n * 13) & 0xFF) as u8);
        }
    }
    Obraz { sirka, vyska, y, cb, cr }
}

/// Odchýlka bodu: (rovina, riadok, stĺpec, čakané, dekódované).
pub type Odchylka = (&'static str, usize, usize, u8, u8);

/// Prvá odchýlka dekódovanej snímky od vzoru a počet chýb.
pub fn porovnaj(cakany: &Obraz, y: &[u8], cb: &[u8], cr: &[u8]) -> (usize, Option<Odchylka>) {
    let mut chyb = 0;
    let mut prva = None;
    for (meno, ocakavane, dekodovane, sirka) in [
        ("Y", &cakany.y, y, cakany.sirka),
        ("Cb", &cakany.cb, cb, cakany.sirka / 2),
        ("Cr", &cakany.cr, cr, cakany.sirka / 2),
    ] {
        for (i, (a, b)) in ocakavane.iter().zip(dekodovane).enumerate() {
            if a != b {
                chyb += 1;
                prva.get_or_insert((meno, i / sirka, i % sirka, *a, *b));
            }
        }
        chyb += ocakavane.len().saturating_sub(dekodovane.len());
    }
    (chyb, prva)
}

/// R237: riadky v rámci bloku (0..vyska_bloku), ktoré sú chybné aspoň v polovici radov blokov – napr. „12–15“
/// ukáže, že dekodér zle zapisuje spodok každého radu makroblokov; „žiadne“ = chyby nie sú viazané na riadok bloku.
/// **H310:** odlišné body po riadkoch v rámci bloku (riadok obrazu mod `vyska_bloku`) a najväčší a priemerný rozdiel
/// odlišných bodov – „body po riadkoch MB Y 0/0/…/812/790“. Na skutočnom obraze (nie PCM) chyba nemusí zasiahnuť
/// polovicu radov blokov ([`chybne_riadky_bloku`] by dal „žiadne“); počty po riadkoch ukážu aj slabý vzor, napr.
/// spodné 3–4 riadky radu makroblokov, ktoré mení odblokovanie vodorovnej hrany pod nimi (norma 8.7.2: p0–p2).
pub fn rozdiely_po_riadkoch_bloku(
    ziadane: &[u8],
    skutocne: &[u8],
    sirka: usize,
    vyska_bloku: usize,
) -> String {
    if sirka == 0 || vyska_bloku == 0 {
        return "-".into();
    }
    let mut pocty = vec![0usize; vyska_bloku];
    let (mut najviac, mut sucet, mut n) = (0u8, 0u64, 0u64);
    for (i, (&a, &b)) in ziadane.iter().zip(skutocne).enumerate() {
        if a != b {
            pocty[(i / sirka) % vyska_bloku] += 1;
            let d = a.abs_diff(b);
            najviac = najviac.max(d);
            sucet += u64::from(d);
            n += 1;
        }
    }
    let po: Vec<String> = pocty.iter().map(|x| x.to_string()).collect();
    format!(
        "body po riadkoch bloku {}; rozdiel najviac {najviac}, priemer {:.1}",
        po.join("/"),
        if n > 0 { sucet as f64 / n as f64 } else { 0.0 }
    )
}

pub fn chybne_riadky_bloku(ziadane: &[u8], skutocne: &[u8], sirka: usize, vyska_bloku: usize) -> String {
    if sirka == 0 || vyska_bloku == 0 {
        return "žiadne".into();
    }
    let riadkov = ziadane.len().min(skutocne.len()) / sirka;
    let mut zle = vec![0usize; vyska_bloku];
    let mut vsetky = vec![0usize; vyska_bloku];
    for r in 0..riadkov {
        vsetky[r % vyska_bloku] += 1;
        if ziadane[r * sirka..(r + 1) * sirka] != skutocne[r * sirka..(r + 1) * sirka] {
            zle[r % vyska_bloku] += 1;
        }
    }
    let k: Vec<usize> = (0..vyska_bloku).filter(|&k| vsetky[k] > 0 && zle[k] * 2 >= vsetky[k]).collect();
    if k.is_empty() {
        return "žiadne".into();
    }
    // súvislé úseky ako „a–b“
    let mut casti = Vec::new();
    let mut i = 0;
    while i < k.len() {
        let mut j = i;
        while j + 1 < k.len() && k[j + 1] == k[j] + 1 {
            j += 1;
        }
        casti.push(if i == j { k[i].to_string() } else { format!("{}–{}", k[i], k[j]) });
        i = j + 1;
    }
    casti.join(",")
}

/// R237: odkiaľ je chybný riadok jasu – presne zhodný riadok niektorej čakanej snímky („s2 r12“ = 2. snímka,
/// riadok 12; stará snímka = zápis do iného bufra, iný riadok = posunutý zápis), stála hodnota, alebo „?“.
pub fn povod_riadku(cakane: &[Obraz], riadok: &[u8]) -> String {
    if riadok.is_empty() {
        return "?".into();
    }
    for (k, o) in cakane.iter().enumerate() {
        if o.sirka != riadok.len() {
            continue;
        }
        if let Some(m) = o.y.chunks(o.sirka).position(|r| r == riadok) {
            return format!("s{} r{m}", k + 1);
        }
    }
    if riadok.iter().all(|&b| b == riadok[0]) {
        return format!("všade {}", riadok[0]);
    }
    "?".into()
}

/// R242: na koniec posledného prístupového bloku jednotka NAL „koniec toku“ (typ 11). Dekodér SM1 pri
/// V4L2_DEC_CMD_STOP posledné 2 snímky z vyrovnávacej pamäte obrazov neodovzdá (6 z 8) – overí, či ich vydá
/// po výslovnom konci toku (ak áno, ovládač ho môže pri vyprázdnení pridať sám, ako HEVC prúdu B).
pub fn s_koncom_toku(mut toky: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
    if let Some(posledny) = toky.last_mut() {
        posledny.extend(nal(&[0x0B], &[]));
    }
    toky
}

/// Zapisovač bitov (najvyšší bit bajtu prvý) s kódmi Exp-Golomb.
#[derive(Default)]
struct Bity {
    data: Vec<u8>,
    /// koľko bitov posledného bajtu je obsadených (0 = zarovnané)
    obsadene: u32,
}

impl Bity {
    fn bit(&mut self, b: u32) {
        if self.obsadene == 0 {
            self.data.push(0);
        }
        if b & 1 != 0 {
            *self.data.last_mut().expect("bajt") |= 0x80 >> self.obsadene;
        }
        self.obsadene = (self.obsadene + 1) % 8;
    }

    fn u(&mut self, n: u32, v: u64) {
        for i in (0..n).rev() {
            self.bit((v >> i) as u32 & 1);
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

    fn zarovnane(&self) -> bool {
        self.obsadene == 0
    }

    fn nuly_do_zarovnania(&mut self) {
        while !self.zarovnane() {
            self.bit(0);
        }
    }

    /// rbsp_trailing_bits: bit 1 a nuly do konca bajtu
    fn koniec(&mut self) {
        self.bit(1);
        self.nuly_do_zarovnania();
    }

    fn bajty(&mut self, b: &[u8]) {
        debug_assert!(self.zarovnane());
        self.data.extend_from_slice(b);
    }
}

/// Jednotka NAL so štartovacím kódom: hlavička + RBSP s ochranou proti emulácii (00 00 0x → 00 00 03 0x).
fn nal(hlavicka: &[u8], rbsp: &[u8]) -> Vec<u8> {
    let mut v = vec![0, 0, 0, 1];
    v.extend_from_slice(hlavicka);
    let mut nuly = 0;
    for &b in rbsp {
        if nuly >= 2 && b <= 3 {
            v.push(3);
            nuly = 0;
        }
        v.push(b);
        nuly = if b == 0 { nuly + 1 } else { 0 };
    }
    v
}

fn bloky(o: &Obraz, x: usize, y: usize, velkost: usize, ciel: &mut Vec<u8>) {
    for r in 0..velkost {
        ciel.extend_from_slice(&o.y[(y + r) * o.sirka + x..][..velkost]);
    }
    let (cx, cy, cv, cs) = (x / 2, y / 2, velkost / 2, o.sirka / 2);
    for rovina in [&o.cb, &o.cr] {
        for r in 0..cv {
            ciel.extend_from_slice(&rovina[(cy + r) * cs + cx..][..cv]);
        }
    }
}

/// SPS a PPS H.264 (Constrained Baseline, CAVLC, QP 26, 25 snímok/s, okamžitý výstup snímky).
fn h264_sps_pps(sirka: usize, vyska: usize) -> (Bity, Bity) {
    let mut sps = Bity::default();
    sps.u(8, 66); // Baseline
    sps.u(8, 0xC0); // constraint_set0/1 – Constrained Baseline
    sps.u(8, 40); // úroveň 4.0
    sps.ue(0); // seq_parameter_set_id
    sps.ue(0); // log2_max_frame_num_minus4
    sps.ue(2); // pic_order_cnt_type
    sps.ue(1); // max_num_ref_frames
    sps.u(1, 0); // gaps_in_frame_num_value_allowed_flag
    sps.ue((sirka / 16 - 1) as u64);
    sps.ue((vyska / 16 - 1) as u64);
    sps.u(1, 1); // frame_mbs_only_flag
    sps.u(1, 1); // direct_8x8_inference_flag
    sps.u(1, 0); // frame_cropping_flag
    sps.u(1, 1); // vui_parameters_present_flag
    sps.u(4, 0); // aspect_ratio, overscan, video_signal_type, chroma_loc – nie
    sps.u(1, 1); // timing_info_present_flag
    sps.u(32, 1); // num_units_in_tick
    sps.u(32, 50); // time_scale → 25 snímok/s
    sps.u(1, 1); // fixed_frame_rate_flag
    sps.u(2, 0); // nal/vcl_hrd_parameters_present_flag
    sps.u(1, 0); // pic_struct_present_flag
    sps.u(1, 1); // bitstream_restriction_flag
    sps.u(1, 1); // motion_vectors_over_pic_boundaries_flag
    sps.ue(0); // max_bytes_per_pic_denom
    sps.ue(0); // max_bits_per_mb_denom
    sps.ue(15); // log2_max_mv_length_horizontal
    sps.ue(15); // log2_max_mv_length_vertical
    sps.ue(0); // max_num_reorder_frames – snímka von hneď
    sps.ue(1); // max_dec_frame_buffering
    sps.koniec();

    let mut pps = Bity::default();
    pps.ue(0); // pic_parameter_set_id
    pps.ue(0); // seq_parameter_set_id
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
    (sps, pps)
}

/// Tok H.264 (Annex B) zo snímok – po jednej prístupovej jednotke na snímku (prvá má aj SPS a PPS). Každá
/// snímka je IDR, všetky makrobloky I_PCM. Rozmery musia byť násobkom 16.
pub fn h264_pcm(snimky: &[Obraz]) -> Vec<Vec<u8>> {
    h264_pcm_odblokovanie(snimky, false)
}

/// R239: tie isté bloky PCM, len s **zapnutým odblokovaním** (disable_deblocking_filter_idc = 0, posuny 0).
/// Pri I_PCM je QP 0 (norma 8.7.2.2) → α = 0 → filter nezmení ani jeden bod, výstup musí byť presne vstup.
/// Líši sa teda len príznak filtra – na SM1 overí hypotézu, že chybné spodné 4 riadky každého radu makroblokov
/// (26. 11.: aj pri vypnutom filtri, žiadny z registrových pokusov R237 nepomohol) spôsobuje práve vypnutý filter:
/// skutočné videá ho majú takmer vždy zapnutý.
pub fn h264_pcm_odblokovanie(snimky: &[Obraz], odblokovanie: bool) -> Vec<Vec<u8>> {
    h264_pcm_rezy(snimky, if odblokovanie { 0 } else { 1 }, 1)
}

/// **H310 (pruhy a kocky filmu H.264 1080p na 02, 16. a 17. 12.):** tie isté bloky PCM, obraz rozdelený na `rezov`
/// rezov po celých radoch makroblokov, každý rez s `disable_deblocking_filter_idc` = `idc` (posuny 0): 0 = filter aj
/// cez hranu rezu, 1 = vypnutý, 2 = zapnutý, ale nie cez hranu rezu (norma 7.4.3, 8.7). Pri I_PCM je QP 0 → α = 0
/// (8.7.2.2), filter nezmení ani bod – výstup musí byť presne vstup pri každom `idc`. Overí na SM1, či chyba spodných
/// 4 riadkov radu makroblokov (R242, len pri vypnutom filtri) nastane aj na hrane rezu (idc 2 – filter nad hranou rezu
/// nebeží) alebo pri viacerých rezoch vôbec (vysielanie, Blu-ray a niektoré kodéry delia obraz na rezy).
/// `rezov` = 1 a `idc` 0 alebo 1 dáva bajt po bajte to isté ako [`h264_pcm_odblokovanie`] pred H310 (jeden rez).
pub fn h264_pcm_rezy(snimky: &[Obraz], idc: u32, rezov: usize) -> Vec<Vec<u8>> {
    let (sirka, vyska) = (snimky[0].sirka, snimky[0].vyska);
    assert!(sirka % 16 == 0 && vyska % 16 == 0 && idc <= 2 && rezov >= 1);
    let (sps, pps) = h264_sps_pps(sirka, vyska);
    let (sirka_mb, vyska_mb) = (sirka / 16, vyska / 16);
    // radov makroblokov na rez (posledný rez môže byť kratší)
    let radov = vyska_mb.div_ceil(rezov.min(vyska_mb));

    snimky
        .iter()
        .enumerate()
        .map(|(n, o)| {
            let mut au = Vec::new();
            if n == 0 {
                au.extend(nal(&[0x67], &sps.data));
                au.extend(nal(&[0x68], &pps.data));
            }
            let mut vzorky = Vec::with_capacity(384);
            for prvy_rad in (0..vyska_mb).step_by(radov) {
                let mut rez = Bity::default();
                rez.ue((prvy_rad * sirka_mb) as u64); // first_mb_in_slice
                rez.ue(7); // slice_type I (všetky rezy snímky)
                rez.ue(0); // pic_parameter_set_id
                rez.u(4, 0); // frame_num
                rez.ue((n % 2) as u64); // idr_pic_id – susedné IDR sa líšia, rezy jednej snímky rovnaké (7.4.3)
                rez.u(1, 0); // no_output_of_prior_pics_flag
                rez.u(1, 0); // long_term_reference_flag
                rez.se(0); // slice_qp_delta
                rez.ue(u64::from(idc)); // disable_deblocking_filter_idc
                if idc != 1 {
                    rez.se(0); // slice_alpha_c0_offset_div2
                    rez.se(0); // slice_beta_offset_div2
                }
                for my in (prvy_rad * 16..((prvy_rad + radov) * 16).min(vyska)).step_by(16) {
                    for mx in (0..sirka).step_by(16) {
                        rez.ue(25); // mb_type I_PCM
                        rez.nuly_do_zarovnania(); // pcm_alignment_zero_bit
                        vzorky.clear();
                        bloky(o, mx, my, 16, &mut vzorky);
                        rez.bajty(&vzorky);
                    }
                }
                rez.koniec();
                au.extend(nal(&[0x65], &rez.data));
            }
            au
        })
        .collect::<Vec<_>>()
        .s_koncom_h264()
}

/// **H310:** čakané snímky skutočného toku H.264 (Annex B) z vlastného dekodéra B – prísne rozhranie, jedno vlákno,
/// poradie zobrazenia, orezaný obraz. B je v CI bitovo zhodný s FFmpeg (h264.yml, H61), takže na krabičke dá čakaný
/// obraz **bod po bode** (doteraz len odtlačky radov makroblokov od FFmpeg): skúška hardvéru potom ukáže, ktoré riadky
/// v makrobloku sú zlé, o koľko a či chyba rastie cez referencie zo snímky na snímku.
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
pub fn h264_sw_obrazy(tok: &[u8]) -> Result<Vec<Obraz>, String> {
    fn vydaj(d: &mut orchidea_h264_dekoder::Dekoder, v: &mut Vec<Obraz>) {
        while let Some(o) = d.obraz() {
            let (w, h) = (o.sirka_okna(), o.vyska_okna());
            let mut b = Vec::with_capacity(w * h * 3 / 2);
            o.zapis_yuv(&mut b);
            let (ny, nc) = (w * h, (w / 2) * (h / 2));
            if b.len() >= ny + 2 * nc {
                let cr = b.split_off(ny + nc);
                let cb = b.split_off(ny);
                v.push(Obraz { sirka: w, vyska: h, y: b, cb, cr: cr[..nc].to_vec() });
            }
        }
    }
    let mut d = orchidea_h264_dekoder::Dekoder::novy();
    let mut v = Vec::new();
    for (i, j) in orchidea_hevc::jednotky_annex_b(tok).into_iter().enumerate() {
        d.spracuj(j).map_err(|e| format!("B: jednotka NAL {i}: {e}"))?;
        vydaj(&mut d, &mut v);
    }
    d.dokonci_tok().map_err(|e| format!("B: koniec toku: {e}"))?;
    vydaj(&mut d, &mut v);
    Ok(v)
}

/// R202: koniec toku H.264 – end_of_seq a end_of_stream: dekodér dostane štartovací kód za posledným rezom a
/// vie, že posledná snímka je celá (inak ju parser drží a čaká na ďalšie dáta).
trait KoniecToku {
    fn s_koncom_h264(self) -> Self;
    fn s_koncom_hevc(self) -> Self;
}

impl KoniecToku for Vec<Vec<u8>> {
    fn s_koncom_h264(mut self) -> Self {
        if let Some(posledna) = self.last_mut() {
            posledna.extend_from_slice(&[0, 0, 0, 1, 0x0A, 0, 0, 0, 1, 0x0B]);
        }
        self
    }

    fn s_koncom_hevc(mut self) -> Self {
        // EOS_NUT (36) a EOB_NUT (37): ovládač pri EOS vydá všetky snímky (sklenik_hevc.c), EOB ukončí EOS
        if let Some(posledna) = self.last_mut() {
            posledna.extend_from_slice(&KONIEC_HEVC);
        }
        self
    }
}

/// EOS_NUT a EOB_NUT so štartovacími kódmi – koniec toku HEVC, ktorý dáva [`KoniecToku::s_koncom_hevc`].
const KONIEC_HEVC: [u8; 12] = [0, 0, 0, 1, 0x48, 0x01, 0, 0, 0, 1, 0x4A, 0x01];

/// **H319:** prístupové jednotky skutočného toku HEVC (x265) s koncom toku (EOS, EOB) za poslednou – ako vlastné toky.
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
pub fn hevc_s_koncom(toky: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
    toky.s_koncom_hevc()
}

/// **H319:** jednotky vlastného toku HEVC bez konca toku (EOS, EOB) – na posielanie dookola (dlhý tok nad 4 GiB):
/// každé kolo začína IDR so sadami parametrov, koniec toku dá až ovládač po príkaze STOP.
pub fn hevc_bez_konca(mut toky: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
    if let Some(posledna) = toky.last_mut()
        && posledna.ends_with(&KONIEC_HEVC)
    {
        posledna.truncate(posledna.len() - KONIEC_HEVC.len());
    }
    toky
}

/// R202: koeficient DC jasu bloku Intra 16×16 (CAVLC, jediný koeficient na pozícii 0), −8 až 8.
/// R255: pre nC (ITU-T H.264 9.2.1): 0 ≤ nC < 2 tabuľka 9-5 prvý stĺpec, nC ≥ 8 pevná dĺžka 6
/// bitov (TotalCoeff − 1 a TrailingOnes; „000011“ = žiadny koeficient). Iné nC tok R255 nepotrebuje (susedia sú
/// len Intra 16×16 bez AC – nN 0 – alebo I_PCM – nN 16).
fn dc_koeficient_nc(b: &mut Bity, c: i32, nc: u32) {
    assert!(!(2..8).contains(&nc), "nC {nc}");
    let pevna = nc >= 8;
    match c.unsigned_abs() {
        0 if pevna => b.u(6, 0b000011),
        0 => b.u(1, 1), // coeff_token: TotalCoeff 0
        1 => {
            if pevna {
                b.u(6, 0b000001); // TotalCoeff 1 (0000), TrailingOnes 1 (01)
            } else {
                b.u(2, 0b01); // coeff_token: TotalCoeff 1, TrailingOnes 1
            }
            b.u(1, u64::from(c < 0)); // trailing_ones_sign_flag
            b.u(1, 1); // total_zeros 0
        }
        a => {
            assert!(a <= 8);
            if pevna {
                b.u(6, 0b000000); // TotalCoeff 1, TrailingOnes 0
            } else {
                b.u(6, 0b000101); // coeff_token: TotalCoeff 1, TrailingOnes 0
            }
            // levelCode bez úpravy o 2 (prvá úroveň pri TrailingOnes < 3), suffixLength 0 → len level_prefix
            let kod = if c > 0 { 2 * c - 2 } else { -2 * c - 1 } - 2;
            b.u(kod as u32, 0);
            b.u(1, 1);
            b.u(1, 1); // total_zeros 0
        }
    }
}

/// R202: o koľko zmení bod koeficient DC `c` bloku Intra 16×16 pri QP 26 (ITU-T H.264 8.5.10 a 8.5.12):
/// Hadamard rozloží c do všetkých 16 blokov, dcY = (c·208 + 2) >> 2, potom (dcY + 32) >> 6 v každom bode.
fn posun_dc(c: i32) -> i32 {
    (((c * 208 + 2) >> 2) + 32) >> 6
}

/// R202: tok H.264 **bez PCM** – makrobloky Intra 16×16 s predikciou DC a jediným koeficientom DC (každý blok
/// inej jasnosti), farba bez zvyšku (128). Overí bežnú cestu dekodéra (predikcia, CAVLC, Hadamard,
/// inverzná transformácia) – dekodér hlavného jadra I_PCM nevie (0/8), tento tok ukáže, či vie aspoň toto.
/// Vráti toky a čakané obrazy (bit po bite, overuje FFmpeg v CI).
pub fn h264_dc(sirka: usize, vyska: usize, pocet: usize) -> (Vec<Vec<u8>>, Vec<Obraz>) {
    h264_dc_z(sirka, vyska, &(0..pocet).collect::<Vec<_>>(), false)
}

/// R249 (návrh B, 27. 11.): tok Intra 16×16 DC so snímkami s obsahom `obsah[i]` (rovnaké číslo = rovnaký obraz)
/// a voliteľne so SPS a PPS v samostatnej jednotke pred prvou snímkou. Rozlíši, či je na SM1 zlá vždy prvá
/// dekódovaná snímka, prvá po SPS, alebo prvá v buffri spolu so SPS a PPS.
pub fn h264_dc_z(
    sirka: usize,
    vyska: usize,
    obsah: &[usize],
    sps_zvlast: bool,
) -> (Vec<Vec<u8>>, Vec<Obraz>) {
    h264_dc_pcm(sirka, vyska, obsah, sps_zvlast, &|_, _| false)
}

/// R255 (návrh A, B súhlasí – #21): tok Intra 16×16 DC, v ktorom sú niektoré rady makroblokov I_PCM podľa
/// `pcm(poradie_snimky, rad_mb)`. Makroblok PCM má jednotný jas (28–227) a farbu 128; susedný blok DC ho
/// predikuje ako každého suseda. Rozlíši dve hypotézy o zlom prvom rade MB prvého obrazu na SM1:
/// (a) 1. obraz celý PCM, ďalšie DC – stačí, aby dekodér „prešiel“ jedným obrazom;
/// (b) 1. rad MB v PCM – chyba je v ceste Intra 16×16 horného radu pri prvom obraze.
/// Filter zapnutý s posunmi −12: pri hranách PCM–DC qPav = 13 → indexA 1 → α = 0, nič sa nezmení.
pub fn h264_dc_pcm(
    sirka: usize,
    vyska: usize,
    obsah: &[usize],
    sps_zvlast: bool,
    pcm: &dyn Fn(usize, usize) -> bool,
) -> (Vec<Vec<u8>>, Vec<Obraz>) {
    assert!(sirka.is_multiple_of(16) && vyska.is_multiple_of(16));
    let (sps, pps) = h264_sps_pps(sirka, vyska);
    let (sx, sy) = (sirka / 16, vyska / 16);
    let mut toky = Vec::new();
    let mut cakane = Vec::new();
    if sps_zvlast {
        let mut au = nal(&[0x67], &sps.data);
        au.extend(nal(&[0x68], &pps.data));
        toky.push(au);
    }
    for (poradie, &n) in obsah.iter().enumerate() {
        let mut au = Vec::new();
        if poradie == 0 && !sps_zvlast {
            au.extend(nal(&[0x67], &sps.data));
            au.extend(nal(&[0x68], &pps.data));
        }
        let mut rez = Bity::default();
        rez.ue(0); // first_mb_in_slice
        rez.ue(7); // slice_type I
        rez.ue(0); // pic_parameter_set_id
        rez.u(4, 0); // frame_num
        rez.ue((poradie % 2) as u64); // idr_pic_id – po sebe idúce IDR sa líšia (norma 7.4.3)
        rez.u(1, 0); // no_output_of_prior_pics_flag
        rez.u(1, 0); // long_term_reference_flag
        rez.se(0); // slice_qp_delta – QP 26
        // R242: filter zapnutý, posuny −12 → indexA = indexB = 26 − 12 = 14 < 16 → α = β = 0, filter nezmení nič
        // (norma 8.7.2.2, tabuľka 8-16). Vypnutý filter (idc 1) dekodér SM1 nezvláda – Odroid 27. 11.: s filtrom
        // bloky PCM presne, bez neho spodné 4 riadky každého radu makroblokov zlé.
        rez.ue(0); // disable_deblocking_filter_idc – filter zapnutý
        rez.se(-6); // slice_alpha_c0_offset_div2
        rez.se(-6); // slice_beta_offset_div2
        let mut jas = vec![0i32; sx * sy];
        for my in 0..sy {
            let rad_pcm = pcm(poradie, my);
            for mx in 0..sx {
                if rad_pcm {
                    let v = ((mx * 11 + my * 13 + n * 5) % 200 + 28) as u8;
                    rez.ue(25); // mb_type I_PCM
                    rez.nuly_do_zarovnania(); // pcm_alignment_zero_bit
                    let mut vzorky = vec![v; 256];
                    vzorky.extend_from_slice(&[128; 128]);
                    rez.bajty(&vzorky);
                    jas[my * sx + mx] = i32::from(v);
                    continue;
                }
                // nC (9.2.1): sused I_PCM má nN 16, Intra 16×16 bez AC 0; obaja → (nA + nB + 1) >> 1
                let n_radu = |y: usize| if pcm(poradie, y) { 16u32 } else { 0 };
                let na = (mx > 0).then(|| n_radu(my));
                let nb = (my > 0).then(|| n_radu(my - 1));
                let nc = match (na, nb) {
                    (Some(a), Some(b)) => (a + b + 1) >> 1,
                    (Some(x), None) | (None, Some(x)) => x,
                    (None, None) => 0,
                };
                let c = ((mx * 3 + my * 5 + n * 7) % 17) as i32 - 8;
                rez.ue(3); // mb_type I_16x16_2_0_0 – predikcia DC, bez AC a farby
                rez.ue(0); // intra_chroma_pred_mode DC
                rez.se(0); // mb_qp_delta
                dc_koeficient_nc(&mut rez, c, nc);
                let hore = (my > 0).then(|| jas[(my - 1) * sx + mx]);
                let vlavo = (mx > 0).then(|| jas[my * sx + mx - 1]);
                let pred = match (hore, vlavo) {
                    (Some(h), Some(v)) => (h + v + 1) >> 1,
                    (Some(x), None) | (None, Some(x)) => x,
                    (None, None) => 128,
                };
                jas[my * sx + mx] = (pred + posun_dc(c)).clamp(0, 255);
            }
        }
        rez.koniec();
        au.extend(nal(&[0x65], &rez.data));
        toky.push(au);
        let mut y = vec![0u8; sirka * vyska];
        for (i, b) in y.iter_mut().enumerate() {
            *b = jas[(i / sirka / 16) * sx + (i % sirka) / 16] as u8;
        }
        let farba = vec![128u8; sirka * vyska / 4];
        cakane.push(Obraz { sirka, vyska, y, cb: farba.clone(), cr: farba });
    }
    (toky.s_koncom_h264(), cakane)
}

/// **H323 (posudok H320, časť 4 – „rebrík“):** odblokovací filter vlastného stupňa rebríka.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterRebrika {
    /// `disable_deblocking_filter_idc` = 1
    Vypnuty,
    /// zapnutý s posunmi −12 – α = β = 0, nezmení ani bod (norma 8.7.2.2, tabuľka 8-16)
    BezUcinku,
    /// zapnutý s posunmi 0 – hrany makroblokov Intra 16×16 naozaj mení (bS 3 a 4, QP 26)
    Ucinny,
}

/// **H323 – vlastné stupne rebríka H.264** (jeden nástroj dekodéra navyše na každom stupni; stupeň 1 je
/// [`h264_pcm`]): ľavý stĺpec a horný rad makroblokov sú I_PCM s obsahom vzoru `snimky` (zdroj pre predikciu, QP 0),
/// ostatné makrobloky Intra 16×16 s **vnútornou predikciou** jasu (zvislá, vodorovná, DC, rovinná – striedajú sa) aj
/// farby (DC, vodorovná, zvislá, rovinná), bez AC a bez zvyšku farby.
/// * `zvysky = false` – **bez zvyškov** (Intra16x16DCLevel s TotalCoeff 0): obraz je čistá predikcia;
/// * `zvysky = true` – koeficient DC jasu −8 až 8 (CAVLC, Hadamard, inverzná transformácia; ITU-T H.264 8.5.10);
/// * `filter` – odblokovanie vypnuté, zapnuté bez účinku, alebo účinné (hrany PCM–Intra ostávajú bez zmeny:
///   qPav = 13 → α = 0).
///
/// Čakaný obraz dáva vlastný dekodér B ([`h264_sw_obrazy`]); v CI ho potvrdzuje FFmpeg bit po bite.
/// Rozmery musia byť násobkom 16 a aspoň 32 × 32.
pub fn h264_rebrik(snimky: &[Obraz], zvysky: bool, filter: FilterRebrika) -> Vec<Vec<u8>> {
    h264_rebrik_rezy(snimky, zvysky, filter, 1, false)
}

/// **H331 – stupeň rebríka „8 rezov, idc 2“** (film B z 19. 12.: 8 rezov na snímku, všetky s
/// `disable_deblocking_filter_idc` = 2, pruhy a kocky na 02): ten istý tok ako [`h264_rebrik`], obraz rozdelený na
/// `rezov` rezov po celých radoch makroblokov (ako [`h264_pcm_rezy`]); `bez_hran_rezov` = zapnutý filter má idc 2
/// (hrany rezov sa nefiltrujú) namiesto idc 0. Prvý rad makroblokov rezu nemá suseda hore (7.4.3: iný rez) –
/// predikcia jasu len vodorovná alebo DC, farby DC alebo vodorovná, nC len z ľavého suseda (9.2.1).
/// `rezov` = 1 a `bez_hran_rezov` = false dáva bajt po bajte [`h264_rebrik`] pred H331.
pub fn h264_rebrik_rezy(
    snimky: &[Obraz],
    zvysky: bool,
    filter: FilterRebrika,
    rezov: usize,
    bez_hran_rezov: bool,
) -> Vec<Vec<u8>> {
    let (sirka, vyska) = (snimky[0].sirka, snimky[0].vyska);
    assert!(sirka.is_multiple_of(16) && vyska.is_multiple_of(16) && sirka >= 32 && vyska >= 32 && rezov >= 1);
    let (sps, pps) = h264_sps_pps(sirka, vyska);
    let (sx, sy) = (sirka / 16, vyska / 16);
    // radov makroblokov na rez (posledný rez môže byť kratší)
    let radov = sy.div_ceil(rezov.min(sy));
    let mut toky = Vec::new();
    for (poradie, o) in snimky.iter().enumerate() {
        let mut au = Vec::new();
        if poradie == 0 {
            au.extend(nal(&[0x67], &sps.data));
            au.extend(nal(&[0x68], &pps.data));
        }
        for prvy_rad in (0..sy).step_by(radov) {
            let mut rez = Bity::default();
            rez.ue((prvy_rad * sx) as u64); // first_mb_in_slice
            rez.ue(7); // slice_type I
            rez.ue(0); // pic_parameter_set_id
            rez.u(4, 0); // frame_num
            rez.ue((poradie % 2) as u64); // idr_pic_id
            rez.u(1, 0); // no_output_of_prior_pics_flag
            rez.u(1, 0); // long_term_reference_flag
            rez.se(0); // slice_qp_delta – QP 26
            match filter {
                FilterRebrika::Vypnuty => rez.ue(1),
                FilterRebrika::BezUcinku | FilterRebrika::Ucinny => {
                    let posun = if filter == FilterRebrika::Ucinny { 0 } else { -6 };
                    rez.ue(if bez_hran_rezov { 2 } else { 0 }); // disable_deblocking_filter_idc
                    rez.se(posun); // slice_alpha_c0_offset_div2
                    rez.se(posun); // slice_beta_offset_div2
                }
            }
            for my in prvy_rad..(prvy_rad + radov).min(sy) {
                // sused hore je v inom reze – nie je dostupný (prvý rad rezu; rad 0 je celý I_PCM)
                let bez_hora = my == prvy_rad;
                for mx in 0..sx {
                    if mx == 0 || my == 0 {
                        rez.ue(25); // mb_type I_PCM
                        rez.nuly_do_zarovnania(); // pcm_alignment_zero_bit
                        let mut vzorky = Vec::with_capacity(384);
                        bloky(o, mx * 16, my * 16, 16, &mut vzorky);
                        rez.bajty(&vzorky);
                        continue;
                    }
                    // nC bloku DC (9.2.1): sused I_PCM má nN 16, Intra 16×16 bez AC 0; oba dostupní →
                    // (nA + nB + 1) >> 1, len ľavý → nA
                    let n = |pcm: bool| if pcm { 16u32 } else { 0 };
                    let nc = if bez_hora { n(mx == 1) } else { (n(mx == 1) + n(my == 1) + 1) >> 1 };
                    // mb_type I_16x16_<predikcia>_0_0: 1 + režim predikcie (0 zvislá, 1 vodorovná, 2 DC, 3 rovinná);
                    // bez suseda hore len vodorovná a DC, farba (0 DC, 1 vodorovná, 2 zvislá, 3 rovinná) DC a vodorovná
                    let (jas, farba) = ((mx + 2 * my + poradie) % 4, (mx + my + poradie) % 4);
                    rez.ue(1 + if bez_hora { 1 + jas % 2 } else { jas } as u64);
                    rez.ue(if bez_hora { farba % 2 } else { farba } as u64); // intra_chroma_pred_mode
                    rez.se(0); // mb_qp_delta
                    let c = if zvysky { ((mx * 3 + my * 5 + poradie * 7) % 17) as i32 - 8 } else { 0 };
                    dc_koeficient_nc(&mut rez, c, nc);
                }
            }
            rez.koniec();
            au.extend(nal(&[0x65], &rez.data));
        }
        toky.push(au);
    }
    toky.s_koncom_h264()
}

/// Pravdepodobnostné kódovanie CABAC (ITU-T H.265, kap. 9.3.4.3 a 9.3.5) – len kóder, len to, čo tok PCM
/// potrebuje: binárne symboly s kontextom a ukončovací symbol s vyprázdnením.
struct Cabac {
    bity: Bity,
    low: u32,
    range: u32,
    prvy_bit: bool,
    odlozene: u32,
}

/// rangeTabLps[pStateIdx][qRangeIdx] (Tabuľka 9-46).
const RANGE_LPS: [[u8; 4]; 64] = [
    [128, 176, 208, 240],
    [128, 167, 197, 227],
    [128, 158, 187, 216],
    [123, 150, 178, 205],
    [116, 142, 169, 195],
    [111, 135, 160, 185],
    [105, 128, 152, 175],
    [100, 122, 144, 166],
    [95, 116, 137, 158],
    [90, 110, 130, 150],
    [85, 104, 123, 142],
    [81, 99, 117, 135],
    [77, 94, 111, 128],
    [73, 89, 105, 122],
    [69, 85, 100, 116],
    [66, 80, 95, 110],
    [62, 76, 90, 104],
    [59, 72, 86, 99],
    [56, 69, 81, 94],
    [53, 65, 77, 89],
    [51, 62, 73, 85],
    [48, 59, 69, 80],
    [46, 56, 66, 76],
    [43, 53, 63, 72],
    [41, 50, 59, 69],
    [39, 48, 56, 65],
    [37, 45, 54, 62],
    [35, 43, 51, 59],
    [33, 41, 48, 56],
    [32, 39, 46, 53],
    [30, 37, 43, 50],
    [29, 35, 41, 48],
    [27, 33, 39, 45],
    [26, 31, 37, 43],
    [24, 30, 35, 41],
    [23, 28, 33, 39],
    [22, 27, 32, 37],
    [21, 26, 30, 35],
    [20, 24, 29, 33],
    [19, 23, 27, 31],
    [18, 22, 26, 30],
    [17, 21, 25, 28],
    [16, 20, 23, 27],
    [15, 19, 22, 25],
    [14, 18, 21, 24],
    [14, 17, 20, 23],
    [13, 16, 19, 22],
    [12, 15, 18, 21],
    [12, 14, 17, 20],
    [11, 14, 16, 19],
    [11, 13, 15, 18],
    [10, 12, 15, 17],
    [10, 12, 14, 16],
    [9, 11, 13, 15],
    [9, 11, 12, 14],
    [8, 10, 12, 14],
    [8, 9, 11, 13],
    [7, 9, 11, 12],
    [7, 9, 10, 12],
    [7, 8, 10, 11],
    [6, 8, 9, 11],
    [6, 7, 9, 10],
    [6, 7, 8, 9],
    [2, 2, 2, 2],
];

/// transIdxLps (Tabuľka 9-47); transIdxMps je min(stav + 1, 62).
const PRECHOD_LPS: [u8; 64] = [
    0, 0, 1, 2, 2, 4, 4, 5, 6, 7, 8, 9, 9, 11, 11, 12, 13, 13, 15, 15, 16, 16, 18, 18, 19, 19, 21, 21, 22,
    22, 23, 24, 24, 25, 26, 26, 27, 27, 28, 29, 29, 30, 30, 30, 31, 32, 32, 33, 33, 33, 34, 34, 35, 35, 35,
    36, 36, 36, 37, 37, 37, 38, 38, 63,
];

/// Kontext: (stav pravdepodobnosti, hodnota pravdepodobnejšieho symbolu).
#[derive(Clone, Copy)]
struct Kontext {
    stav: u8,
    mps: u8,
}

impl Kontext {
    /// Počiatočný stav z hodnoty initValue a QP rezu (9.3.2.2).
    fn novy(init: u32, qp: i32) -> Kontext {
        let m = (init >> 4) as i32 * 5 - 45;
        let n = (((init & 15) << 3) as i32) - 16;
        let pre = (((m * qp.clamp(0, 51)) >> 4) + n).clamp(1, 126);
        if pre <= 63 {
            Kontext { stav: (63 - pre) as u8, mps: 0 }
        } else {
            Kontext { stav: (pre - 64) as u8, mps: 1 }
        }
    }
}

impl Cabac {
    fn novy(bity: Bity) -> Cabac {
        Cabac { bity, low: 0, range: 510, prvy_bit: true, odlozene: 0 }
    }

    fn put_bit(&mut self, b: u32) {
        if self.prvy_bit {
            self.prvy_bit = false;
        } else {
            self.bity.bit(b);
        }
        while self.odlozene > 0 {
            self.bity.bit(1 - b);
            self.odlozene -= 1;
        }
    }

    fn renorm(&mut self) {
        while self.range < 256 {
            if self.low < 256 {
                self.put_bit(0);
            } else if self.low >= 512 {
                self.low -= 512;
                self.put_bit(1);
            } else {
                self.low -= 256;
                self.odlozene += 1;
            }
            self.range <<= 1;
            self.low <<= 1;
        }
    }

    fn symbol(&mut self, k: &mut Kontext, b: u8) {
        let lps = RANGE_LPS[k.stav as usize][((self.range >> 6) & 3) as usize] as u32;
        self.range -= lps;
        if b != k.mps {
            self.low += self.range;
            self.range = lps;
            if k.stav == 0 {
                k.mps = 1 - k.mps;
            }
            k.stav = PRECHOD_LPS[k.stav as usize];
        } else {
            k.stav = (k.stav + 1).min(62);
        }
        self.renorm();
    }

    /// Ukončovací symbol (end_of_slice_segment_flag, pcm_flag); pri 1 sa kóder vyprázdni – posledný zapísaný
    /// bit je 1 a čítanie dekodéra skončí presne za ním.
    fn ukoncovaci(&mut self, b: bool) {
        self.range -= 2;
        if b {
            self.low += self.range;
            self.range = 2;
            self.renorm();
            self.put_bit((self.low >> 9) & 1);
            let posledne = ((self.low >> 7) & 3) | 1;
            self.bity.u(2, posledne as u64);
        } else {
            self.renorm();
        }
    }

    /// Znovuspustenie aritmetického kódera po vzorkách PCM (kontexty ostávajú).
    fn znova(&mut self) {
        self.low = 0;
        self.range = 510;
        self.prvy_bit = true;
        self.odlozene = 0;
    }
}

/// profile_tier_level pre profil Main (alebo **Main 10**, H304), úroveň 3.1, jedna časová vrstva.
fn hevc_profil(b: &mut Bity, desat_bitov: bool) {
    b.u(2, 0); // general_profile_space
    b.u(1, 0); // general_tier_flag
    if desat_bitov {
        b.u(5, 2); // general_profile_idc – Main 10
        b.u(32, 0x2000_0000); // kompatibilita len s Main 10
    } else {
        b.u(5, 1); // general_profile_idc – Main
        b.u(32, 0x6000_0000); // kompatibilita s Main a Main 10
    }
    b.u(1, 1); // general_progressive_source_flag
    b.u(1, 0); // general_interlaced_source_flag
    b.u(1, 0); // general_non_packed_constraint_flag
    b.u(1, 1); // general_frame_only_constraint_flag
    b.u(44, 0); // rezervované
    b.u(8, 93); // general_level_idc – 3.1
}

/// Tok HEVC (Annex B) – po jednej prístupovej jednotke na snímku (prvá má aj VPS, SPS a PPS). Každá snímka je
/// IDR, kódovacie jednotky 16 × 16 s pcm_flag. Rozmery musia byť násobkom 16.
pub fn hevc_pcm(snimky: &[Obraz]) -> Vec<Vec<u8>> {
    hevc_gop(snimky, 1, None).0
}

/// Tok HEVC so skupinami snímok (R177): každá `gop`-tá snímka je IDR s blokmi PCM (obraz zo `snimky`), ostatné
/// sú **P-snímky, v ktorých je každá jednotka „preskočená“** (cu_skip_flag, zlučovací kandidát s nulovým
/// pohybom) – dekodér musí skopírovať predošlú snímku cez referenciu. Overí tak celú cestu referencií:
/// sadu RPS, zoznam L0, kompenzáciu pohybu, predikciu vektorov a správu snímok. Vráti toky a čakané obrazy.
/// `snimok_za_s` pridá do SPS časovanie (VUI) – dekodér podľa neho riadi takt.
pub fn hevc_gop(snimky: &[Obraz], gop: usize, snimok_za_s: Option<u32>) -> (Vec<Vec<u8>>, Vec<Obraz>) {
    hevc_gop_hlbka(snimky, gop, snimok_za_s, false)
}

/// **H304:** ten istý tok ako [`hevc_gop`], ale **Main 10** (general_profile_idc 2, bit_depth_luma/chroma_minus8 = 2).
/// Vzorky PCM ostávajú 8-bitové (pcm_sample_bit_depth 8): dekodér ich podľa H.265 (8.4.4.2.7) posunie o 2 bity
/// doľava (10-bitová hodnota = v · 4), takže zmenšenie 10 → 8 bitov (NV12 z dvojitého zápisu dekodéra 02/01) vráti
/// presne pôvodný bod – či obvod zaokrúhľuje alebo odrezáva. Čakané obrazy sú preto tie isté 8-bitové.
pub fn hevc_gop_10(snimky: &[Obraz], gop: usize, snimok_za_s: Option<u32>) -> (Vec<Vec<u8>>, Vec<Obraz>) {
    hevc_gop_hlbka(snimky, gop, snimok_za_s, true)
}

fn hevc_gop_hlbka(
    snimky: &[Obraz],
    gop: usize,
    snimok_za_s: Option<u32>,
    desat_bitov: bool,
) -> (Vec<Vec<u8>>, Vec<Obraz>) {
    let (sirka, vyska) = (snimky[0].sirka, snimky[0].vyska);
    assert!(sirka % 16 == 0 && vyska % 16 == 0);
    let mut vps = Bity::default();
    vps.u(4, 0); // vps_video_parameter_set_id
    vps.u(1, 1); // vps_base_layer_internal_flag
    vps.u(1, 1); // vps_base_layer_available_flag
    vps.u(6, 0); // vps_max_layers_minus1
    vps.u(3, 0); // vps_max_sub_layers_minus1
    vps.u(1, 1); // vps_temporal_id_nesting_flag
    vps.u(16, 0xFFFF);
    hevc_profil(&mut vps, desat_bitov);
    vps.u(1, 1); // vps_sub_layer_ordering_info_present_flag
    vps.ue(1); // vps_max_dec_pic_buffering_minus1
    vps.ue(0); // vps_max_num_reorder_pics
    vps.ue(0); // vps_max_latency_increase_plus1
    vps.u(6, 0); // vps_max_layer_id
    vps.ue(0); // vps_num_layer_sets_minus1
    vps.u(1, 0); // vps_timing_info_present_flag
    vps.u(1, 0); // vps_extension_flag
    vps.koniec();

    let mut sps = Bity::default();
    sps.u(4, 0); // sps_video_parameter_set_id
    sps.u(3, 0); // sps_max_sub_layers_minus1
    sps.u(1, 1); // sps_temporal_id_nesting_flag
    hevc_profil(&mut sps, desat_bitov);
    sps.ue(0); // sps_seq_parameter_set_id
    sps.ue(1); // chroma_format_idc – 4:2:0
    sps.ue(sirka as u64);
    sps.ue(vyska as u64);
    sps.u(1, 0); // conformance_window_flag
    let hlbka_minus8 = if desat_bitov { 2 } else { 0 };
    sps.ue(hlbka_minus8); // bit_depth_luma_minus8
    sps.ue(hlbka_minus8); // bit_depth_chroma_minus8
    sps.ue(4); // log2_max_pic_order_cnt_lsb_minus4
    sps.u(1, 1); // sps_sub_layer_ordering_info_present_flag
    sps.ue(1); // sps_max_dec_pic_buffering_minus1
    sps.ue(0); // sps_max_num_reorder_pics
    sps.ue(0); // sps_max_latency_increase_plus1
    sps.ue(1); // log2_min_luma_coding_block_size_minus3 – 16
    sps.ue(0); // log2_diff_max_min_luma_coding_block_size – CTB 16
    sps.ue(0); // log2_min_luma_transform_block_size_minus2
    sps.ue(2); // log2_diff_max_min_luma_transform_block_size
    sps.ue(0); // max_transform_hierarchy_depth_inter
    sps.ue(0); // max_transform_hierarchy_depth_intra
    sps.u(1, 0); // scaling_list_enabled_flag
    sps.u(1, 0); // amp_enabled_flag
    sps.u(1, 0); // sample_adaptive_offset_enabled_flag
    sps.u(1, 1); // pcm_enabled_flag
    sps.u(4, 7); // pcm_sample_bit_depth_luma_minus1
    sps.u(4, 7); // pcm_sample_bit_depth_chroma_minus1
    sps.ue(1); // log2_min_pcm_luma_coding_block_size_minus3 – 16
    sps.ue(0); // log2_diff_max_min_pcm_luma_coding_block_size
    sps.u(1, 1); // pcm_loop_filter_disabled_flag
    sps.ue(0); // num_short_term_ref_pic_sets
    sps.u(1, 0); // long_term_ref_pics_present_flag
    sps.u(1, 0); // sps_temporal_mvp_enabled_flag
    sps.u(1, 0); // strong_intra_smoothing_enabled_flag
    match snimok_za_s {
        Some(f) => {
            sps.u(1, 1); // vui_parameters_present_flag
            sps.u(4, 0); // aspect_ratio, overscan, video_signal_type, chroma_loc – nie
            sps.u(3, 0); // neutral_chroma_indication, field_seq, frame_field_info
            sps.u(1, 0); // default_display_window_flag
            sps.u(1, 1); // vui_timing_info_present_flag
            sps.u(32, 1); // vui_num_units_in_tick
            sps.u(32, f as u64); // vui_time_scale
            sps.u(1, 0); // vui_poc_proportional_to_timing_flag
            sps.u(1, 0); // vui_hrd_parameters_present_flag
            sps.u(1, 0); // bitstream_restriction_flag
        }
        None => sps.u(1, 0), // vui_parameters_present_flag
    }
    sps.u(1, 0); // sps_extension_present_flag
    sps.koniec();

    let mut pps = Bity::default();
    pps.ue(0); // pps_pic_parameter_set_id
    pps.ue(0); // pps_seq_parameter_set_id
    pps.u(1, 0); // dependent_slice_segments_enabled_flag
    pps.u(1, 0); // output_flag_present_flag
    pps.u(3, 0); // num_extra_slice_header_bits
    pps.u(1, 0); // sign_data_hiding_enabled_flag
    pps.u(1, 0); // cabac_init_present_flag
    pps.ue(0); // num_ref_idx_l0_default_active_minus1
    pps.ue(0); // num_ref_idx_l1_default_active_minus1
    pps.se(0); // init_qp_minus26
    pps.u(1, 0); // constrained_intra_pred_flag
    pps.u(1, 0); // transform_skip_enabled_flag
    pps.u(1, 0); // cu_qp_delta_enabled_flag
    pps.se(0); // pps_cb_qp_offset
    pps.se(0); // pps_cr_qp_offset
    pps.u(1, 0); // pps_slice_chroma_qp_offsets_present_flag
    pps.u(1, 0); // weighted_pred_flag
    pps.u(1, 0); // weighted_bipred_flag
    pps.u(1, 0); // transquant_bypass_enabled_flag
    pps.u(1, 0); // tiles_enabled_flag
    pps.u(1, 0); // entropy_coding_sync_enabled_flag
    pps.u(1, 0); // pps_loop_filter_across_slices_enabled_flag
    pps.u(1, 1); // deblocking_filter_control_present_flag
    pps.u(1, 0); // deblocking_filter_override_enabled_flag
    pps.u(1, 1); // pps_deblocking_filter_disabled_flag
    pps.u(1, 0); // pps_scaling_list_data_present_flag
    pps.u(1, 0); // lists_modification_present_flag
    pps.ue(0); // log2_parallel_merge_level_minus2
    pps.u(1, 0); // slice_segment_header_extension_present_flag
    pps.u(1, 0); // pps_extension_present_flag
    pps.koniec();

    // QP rezu 26; part_mode (rez I, initType 0): initValue 184; cu_skip_flag (rez P, initType 1): 197, 185, 201
    let qp = 26;
    let (sx, sy) = (sirka / 16, vyska / 16);
    let mut toky = Vec::with_capacity(snimky.len());
    let mut cakane = Vec::with_capacity(snimky.len());
    for (n, o) in snimky.iter().enumerate() {
        let mut au = Vec::new();
        if n == 0 {
            au.extend(nal(&[0x40, 0x01], &vps.data));
            au.extend(nal(&[0x42, 0x01], &sps.data));
            au.extend(nal(&[0x44, 0x01], &pps.data));
        }
        let poc = n % gop.max(1);
        let mut rez = Bity::default();
        rez.u(1, 1); // first_slice_segment_in_pic_flag
        if poc == 0 {
            rez.u(1, 0); // no_output_of_prior_pics_flag
            rez.ue(0); // slice_pic_parameter_set_id
            rez.ue(2); // slice_type I
        } else {
            rez.ue(0); // slice_pic_parameter_set_id
            rez.ue(1); // slice_type P
            rez.u(8, poc as u64); // slice_pic_order_cnt_lsb
            rez.u(1, 0); // short_term_ref_pic_set_sps_flag – sada priamo v reze:
            rez.ue(1); // num_negative_pics
            rez.ue(0); // num_positive_pics
            rez.ue(0); // delta_poc_s0_minus1 – predošlá snímka
            rez.u(1, 1); // used_by_curr_pic_s0_flag
            rez.u(1, 0); // num_ref_idx_active_override_flag
            rez.ue(4); // five_minus_max_num_merge_cand – jeden kandidát (merge_idx sa nekóduje)
        }
        rez.se(0); // slice_qp_delta
        rez.koniec(); // byte_alignment(): bit 1 a nuly
        let mut c = Cabac::novy(rez);
        if poc == 0 {
            let mut part_mode = Kontext::novy(184, qp);
            let mut vzorky = Vec::with_capacity(384);
            for i in 0..sx * sy {
                let (x, y) = (i % sx * 16, i / sx * 16);
                c.symbol(&mut part_mode, 1); // PART_2Nx2N
                c.ukoncovaci(true); // pcm_flag
                c.bity.nuly_do_zarovnania(); // pcm_alignment_zero_bit
                vzorky.clear();
                bloky(o, x, y, 16, &mut vzorky);
                c.bity.bajty(&vzorky);
                c.znova();
                c.ukoncovaci(i + 1 == sx * sy); // end_of_slice_segment_flag
            }
            cakane.push(o.clone());
        } else {
            let mut skip = [Kontext::novy(197, qp), Kontext::novy(185, qp), Kontext::novy(201, qp)];
            for i in 0..sx * sy {
                // kontext podľa susedov vľavo a hore (obaja sú preskočení, ak existujú)
                let ctx = usize::from(i % sx > 0) + usize::from(i / sx > 0);
                c.symbol(&mut skip[ctx], 1); // cu_skip_flag
                c.ukoncovaci(i + 1 == sx * sy); // end_of_slice_segment_flag
            }
            cakane.push(cakane[n - 1].clone());
        }
        // posledný bit vyprázdnenia je rbsp_stop_one_bit, ďalej len zarovnanie nulami
        c.bity.nuly_do_zarovnania();
        let hlavicka = if poc == 0 { [0x28, 0x01] } else { [0x02, 0x01] }; // IDR_N_LP / TRAIL_R
        au.extend(nal(&hlavicka, &c.bity.data));
        toky.push(au);
    }
    (toky.s_koncom_hevc(), cakane)
}

/// **H305:** nastavenie skúšobného toku HEVC pre [`hevc_tok`] – veľkosť CTB, hĺbka vzoriek PCM a bitová hĺbka.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NastavenieHevc {
    /// každá `gop`-tá snímka je IDR s PCM, ostatné P s preskočenými jednotkami
    pub gop: usize,
    /// časovanie VUI (snímok za sekundu)
    pub snimok_za_s: Option<u32>,
    /// Main 10 (bit_depth_luma/chroma_minus8 = 2) namiesto Main
    pub desat_bitov: bool,
    /// veľkosť CTB (16, 32 alebo 64); jednotky PCM sú vždy 16 × 16
    pub ctb: usize,
    /// bitov na vzorku PCM (1–8): menej bitov = menší tok (4K IDR s 2 bitmi ≈ 3,1 MB namiesto 12,4 MB)
    pub pcm_bitov: u32,
}

impl NastavenieHevc {
    /// **H305:** 4K ako skutočný film – CTB 64 (jednotky PCM 16 × 16 cez delenie stromu), PCM 2 bity, 24 snímok/s.
    pub fn film_4k(desat_bitov: bool) -> NastavenieHevc {
        NastavenieHevc { gop: 3, snimok_za_s: Some(24), desat_bitov, ctb: 64, pcm_bitov: 2 }
    }
}

/// **H305:** obraz s vzorkami zaokrúhlenými nadol na `bitov` horných bitov – to, čo dekodér vráti z PCM s `bitov`
/// bitmi (H.265 8.4.4.2.7: vzorka PCM · 2^(BitDepth − PcmBitDepth)). Pri 10-bitovom toku a zmenšení na 8 bitov
/// (NV12 dekodéra 02/01, odrezanie aj zaokrúhlenie) vychádza ten istý 8-bitový obraz.
pub fn kvantuj(o: &Obraz, bitov: u32) -> Obraz {
    let maska = !((1u16 << (8 - bitov.clamp(1, 8))) - 1) as u8;
    let m = |v: &Vec<u8>| v.iter().map(|x| x & maska).collect::<Vec<u8>>();
    Obraz { sirka: o.sirka, vyska: o.vyska, y: m(&o.y), cb: m(&o.cb), cr: m(&o.cr) }
}

/// **H305:** level_idc podľa počtu bodov (H.265 tab. A.8: MaxLumaPs) – 3.1, 4.1, inak 5.1 (4K).
fn hevc_uroven(sirka: usize, vyska: usize) -> u64 {
    match sirka * vyska {
        0..=983_040 => 93,
        983_041..=2_228_224 => 123,
        _ => 153,
    }
}

/// **H305:** skúšobný tok HEVC ľubovoľného rozmeru (aj **4K 3840 × 2160**, 8 aj 10 bitov) so stromom kódovania ako
/// skutočný film: CTB 64 (alebo 32, 16) sa delí (split_cu_flag, H.265 7.3.8.4) až na jednotky 16 × 16 s PCM v IDR;
/// v P-snímkach je celá CTB jedna preskočená jednotka (cu_skip_flag, zlúčenie s nulovým pohybom) – na okraji obrazu
/// (2160 nie je násobok 64) sa delí odvodene. Vráti toky a čakané 8-bitové obrazy (vzorky podľa [`kvantuj`]).
/// Rozmery musia byť násobkom 16.
pub fn hevc_tok(snimky: &[Obraz], n: &NastavenieHevc) -> (Vec<Vec<u8>>, Vec<Obraz>) {
    let (sirka, vyska) = (snimky[0].sirka, snimky[0].vyska);
    assert!(sirka % 16 == 0 && vyska % 16 == 0);
    assert!(matches!(n.ctb, 16 | 32 | 64) && (1..=8).contains(&n.pcm_bitov));
    let log2_ctb = n.ctb.trailing_zeros() as u64;
    let uroven = hevc_uroven(sirka, vyska);
    let profil = |b: &mut Bity| {
        b.u(2, 0); // general_profile_space
        b.u(1, 0); // general_tier_flag – Main tier
        if n.desat_bitov {
            b.u(5, 2); // general_profile_idc – Main 10
            b.u(32, 0x2000_0000);
        } else {
            b.u(5, 1); // general_profile_idc – Main
            b.u(32, 0x6000_0000);
        }
        b.u(1, 1); // general_progressive_source_flag
        b.u(1, 0); // general_interlaced_source_flag
        b.u(1, 0); // general_non_packed_constraint_flag
        b.u(1, 1); // general_frame_only_constraint_flag
        b.u(44, 0); // rezervované
        b.u(8, uroven); // general_level_idc
    };
    let mut vps = Bity::default();
    vps.u(4, 0); // vps_video_parameter_set_id
    vps.u(1, 1); // vps_base_layer_internal_flag
    vps.u(1, 1); // vps_base_layer_available_flag
    vps.u(6, 0); // vps_max_layers_minus1
    vps.u(3, 0); // vps_max_sub_layers_minus1
    vps.u(1, 1); // vps_temporal_id_nesting_flag
    vps.u(16, 0xFFFF);
    profil(&mut vps);
    vps.u(1, 1); // vps_sub_layer_ordering_info_present_flag
    vps.ue(1); // vps_max_dec_pic_buffering_minus1
    vps.ue(0); // vps_max_num_reorder_pics
    vps.ue(0); // vps_max_latency_increase_plus1
    vps.u(6, 0); // vps_max_layer_id
    vps.ue(0); // vps_num_layer_sets_minus1
    vps.u(1, 0); // vps_timing_info_present_flag
    vps.u(1, 0); // vps_extension_flag
    vps.koniec();

    let hlbka = if n.desat_bitov { 2 } else { 0 };
    let mut sps = Bity::default();
    sps.u(4, 0); // sps_video_parameter_set_id
    sps.u(3, 0); // sps_max_sub_layers_minus1
    sps.u(1, 1); // sps_temporal_id_nesting_flag
    profil(&mut sps);
    sps.ue(0); // sps_seq_parameter_set_id
    sps.ue(1); // chroma_format_idc – 4:2:0
    sps.ue(sirka as u64);
    sps.ue(vyska as u64);
    sps.u(1, 0); // conformance_window_flag
    sps.ue(hlbka); // bit_depth_luma_minus8
    sps.ue(hlbka); // bit_depth_chroma_minus8
    sps.ue(4); // log2_max_pic_order_cnt_lsb_minus4
    sps.u(1, 1); // sps_sub_layer_ordering_info_present_flag
    sps.ue(1); // sps_max_dec_pic_buffering_minus1
    sps.ue(0); // sps_max_num_reorder_pics
    sps.ue(0); // sps_max_latency_increase_plus1
    sps.ue(1); // log2_min_luma_coding_block_size_minus3 – 16
    sps.ue(log2_ctb - 4); // log2_diff_max_min_luma_coding_block_size – CTB
    sps.ue(0); // log2_min_luma_transform_block_size_minus2
    sps.ue(2); // log2_diff_max_min_luma_transform_block_size
    sps.ue(0); // max_transform_hierarchy_depth_inter
    sps.ue(0); // max_transform_hierarchy_depth_intra
    sps.u(1, 0); // scaling_list_enabled_flag
    sps.u(1, 0); // amp_enabled_flag
    sps.u(1, 0); // sample_adaptive_offset_enabled_flag
    sps.u(1, 1); // pcm_enabled_flag
    sps.u(4, u64::from(n.pcm_bitov - 1)); // pcm_sample_bit_depth_luma_minus1
    sps.u(4, u64::from(n.pcm_bitov - 1)); // pcm_sample_bit_depth_chroma_minus1
    sps.ue(1); // log2_min_pcm_luma_coding_block_size_minus3 – 16
    sps.ue(0); // log2_diff_max_min_pcm_luma_coding_block_size
    sps.u(1, 1); // pcm_loop_filter_disabled_flag
    sps.ue(0); // num_short_term_ref_pic_sets
    sps.u(1, 0); // long_term_ref_pics_present_flag
    sps.u(1, 0); // sps_temporal_mvp_enabled_flag
    sps.u(1, 0); // strong_intra_smoothing_enabled_flag
    match n.snimok_za_s {
        Some(f) => {
            sps.u(1, 1); // vui_parameters_present_flag
            sps.u(4, 0); // aspect_ratio, overscan, video_signal_type, chroma_loc – nie
            sps.u(3, 0); // neutral_chroma_indication, field_seq, frame_field_info
            sps.u(1, 0); // default_display_window_flag
            sps.u(1, 1); // vui_timing_info_present_flag
            sps.u(32, 1); // vui_num_units_in_tick
            sps.u(32, f as u64); // vui_time_scale
            sps.u(1, 0); // vui_poc_proportional_to_timing_flag
            sps.u(1, 0); // vui_hrd_parameters_present_flag
            sps.u(1, 0); // bitstream_restriction_flag
        }
        None => sps.u(1, 0),
    }
    sps.u(1, 0); // sps_extension_present_flag
    sps.koniec();

    let mut pps = Bity::default();
    pps.ue(0); // pps_pic_parameter_set_id
    pps.ue(0); // pps_seq_parameter_set_id
    pps.u(1, 0); // dependent_slice_segments_enabled_flag
    pps.u(1, 0); // output_flag_present_flag
    pps.u(3, 0); // num_extra_slice_header_bits
    pps.u(1, 0); // sign_data_hiding_enabled_flag
    pps.u(1, 0); // cabac_init_present_flag
    pps.ue(0); // num_ref_idx_l0_default_active_minus1
    pps.ue(0); // num_ref_idx_l1_default_active_minus1
    pps.se(0); // init_qp_minus26
    pps.u(1, 0); // constrained_intra_pred_flag
    pps.u(1, 0); // transform_skip_enabled_flag
    pps.u(1, 0); // cu_qp_delta_enabled_flag
    pps.se(0); // pps_cb_qp_offset
    pps.se(0); // pps_cr_qp_offset
    pps.u(1, 0); // pps_slice_chroma_qp_offsets_present_flag
    pps.u(1, 0); // weighted_pred_flag
    pps.u(1, 0); // weighted_bipred_flag
    pps.u(1, 0); // transquant_bypass_enabled_flag
    pps.u(1, 0); // tiles_enabled_flag
    pps.u(1, 0); // entropy_coding_sync_enabled_flag
    pps.u(1, 0); // pps_loop_filter_across_slices_enabled_flag
    pps.u(1, 1); // deblocking_filter_control_present_flag
    pps.u(1, 0); // deblocking_filter_override_enabled_flag
    pps.u(1, 1); // pps_deblocking_filter_disabled_flag
    pps.u(1, 0); // pps_scaling_list_data_present_flag
    pps.u(1, 0); // lists_modification_present_flag
    pps.ue(0); // log2_parallel_merge_level_minus2
    pps.u(1, 0); // slice_segment_header_extension_present_flag
    pps.u(1, 0); // pps_extension_present_flag
    pps.koniec();

    // kontexty (QP rezu 26): split_cu_flag – rez I (initType 0) 139, 141, 157; rez P (initType 1) 107, 139, 126;
    // part_mode (I) 184; cu_skip_flag (P) 197, 185, 201 (H.265 tab. 9-11, 9-13, 9-15)
    let qp = 26;
    let (sx, sy) = (sirka / 16, vyska / 16);
    let (cx, cy) = (sirka.div_ceil(n.ctb), vyska.div_ceil(n.ctb));
    let mut toky = Vec::with_capacity(snimky.len());
    let mut cakane: Vec<Obraz> = Vec::with_capacity(snimky.len());
    for (i, o) in snimky.iter().enumerate() {
        let mut au = Vec::new();
        if i == 0 {
            au.extend(nal(&[0x40, 0x01], &vps.data));
            au.extend(nal(&[0x42, 0x01], &sps.data));
            au.extend(nal(&[0x44, 0x01], &pps.data));
        }
        let poc = i % n.gop.max(1);
        let mut rez = Bity::default();
        rez.u(1, 1); // first_slice_segment_in_pic_flag
        if poc == 0 {
            rez.u(1, 0); // no_output_of_prior_pics_flag
            rez.ue(0); // slice_pic_parameter_set_id
            rez.ue(2); // slice_type I
        } else {
            rez.ue(0); // slice_pic_parameter_set_id
            rez.ue(1); // slice_type P
            rez.u(8, poc as u64); // slice_pic_order_cnt_lsb
            rez.u(1, 0); // short_term_ref_pic_set_sps_flag
            rez.ue(1); // num_negative_pics
            rez.ue(0); // num_positive_pics
            rez.ue(0); // delta_poc_s0_minus1
            rez.u(1, 1); // used_by_curr_pic_s0_flag
            rez.u(1, 0); // num_ref_idx_active_override_flag
            rez.ue(4); // five_minus_max_num_merge_cand
        }
        rez.se(0); // slice_qp_delta
        rez.koniec();
        let mut c = Cabac::novy(rez);
        let intra = poc == 0;
        let kv = kvantuj(o, n.pcm_bitov);
        let mut k = KodovanieCtb {
            split: if intra {
                [Kontext::novy(139, qp), Kontext::novy(141, qp), Kontext::novy(157, qp)]
            } else {
                [Kontext::novy(107, qp), Kontext::novy(139, qp), Kontext::novy(126, qp)]
            },
            part_mode: Kontext::novy(184, qp),
            skip: [Kontext::novy(197, qp), Kontext::novy(185, qp), Kontext::novy(201, qp)],
            hlbka: vec![0; sx * sy],
            sx,
            sirka,
            vyska,
            intra,
            obraz: &kv,
            pcm_bitov: n.pcm_bitov,
            vzorky: Vec::with_capacity(384),
        };
        for j in 0..cx * cy {
            let (x, y) = (j % cx * n.ctb, j / cx * n.ctb);
            k.jednotka(&mut c, x, y, log2_ctb as u32, 0);
            c.ukoncovaci(j + 1 == cx * cy); // end_of_slice_segment_flag
        }
        cakane.push(if intra { kv } else { cakane[i - 1].clone() });
        c.bity.nuly_do_zarovnania();
        let hlavicka = if intra { [0x28, 0x01] } else { [0x02, 0x01] }; // IDR_N_LP / TRAIL_R
        au.extend(nal(&hlavicka, &c.bity.data));
        toky.push(au);
    }
    (toky.s_koncom_hevc(), cakane)
}

/// **H305:** strom kódovania jednej snímky [`hevc_tok`] – kontexty a hĺbka už kódovaných jednotiek (po 16 × 16).
struct KodovanieCtb<'a> {
    split: [Kontext; 3],
    part_mode: Kontext,
    skip: [Kontext; 3],
    /// hĺbka stromu (CtDepth) jednotky na mieste 16 × 16
    hlbka: Vec<u8>,
    sx: usize,
    sirka: usize,
    vyska: usize,
    intra: bool,
    obraz: &'a Obraz,
    pcm_bitov: u32,
    vzorky: Vec<u8>,
}

impl KodovanieCtb<'_> {
    /// coding_quadtree (H.265 7.3.8.4): jednotka `x`, `y` veľkosti 2^`log2`.
    fn jednotka(&mut self, c: &mut Cabac, x: usize, y: usize, log2: u32, hlbka: u8) {
        let velkost = 1usize << log2;
        if log2 > 4 {
            let cela = x + velkost <= self.sirka && y + velkost <= self.vyska;
            // I: delí sa až na PCM 16 × 16; P: celá jednotka preskočená; na okraji obrazu delenie odvodené (bez bitu)
            let delit = !cela || self.intra;
            if cela {
                // ctxInc (9.3.4.2.2): sused vľavo / hore dostupný a hlbší
                let (gx, gy) = (x / 16, y / 16);
                let vlavo = gx > 0 && self.hlbka[gy * self.sx + gx - 1] > hlbka;
                let hore = gy > 0 && self.hlbka[(gy - 1) * self.sx + gx] > hlbka;
                c.symbol(&mut self.split[usize::from(vlavo) + usize::from(hore)], u8::from(delit));
            }
            if delit {
                let pol = velkost / 2;
                for (dx, dy) in [(0, 0), (pol, 0), (0, pol), (pol, pol)] {
                    if x + dx < self.sirka && y + dy < self.vyska {
                        self.jednotka(c, x + dx, y + dy, log2 - 1, hlbka + 1);
                    }
                }
                return;
            }
        }
        // coding_unit (7.3.8.5)
        if self.intra {
            c.symbol(&mut self.part_mode, 1); // PART_2Nx2N
            c.ukoncovaci(true); // pcm_flag
            c.bity.nuly_do_zarovnania(); // pcm_alignment_zero_bit
            self.vzorky.clear();
            bloky(self.obraz, x, y, 16, &mut self.vzorky);
            if self.pcm_bitov == 8 {
                c.bity.bajty(&self.vzorky);
            } else {
                let posun = 8 - self.pcm_bitov;
                for &v in &self.vzorky {
                    c.bity.u(self.pcm_bitov, u64::from(v >> posun));
                }
            }
            c.znova();
        } else {
            // cu_skip_flag – susedia vľavo a hore sú preskočení, ak existujú
            let ctx = usize::from(x > 0) + usize::from(y > 0);
            c.symbol(&mut self.skip[ctx], 1);
        }
        let n = velkost / 16;
        for r in 0..n {
            for s in 0..n {
                let (gx, gy) = (x / 16 + s, y / 16 + r);
                if gx < self.sx && gy * 16 < self.vyska {
                    self.hlbka[gy * self.sx + gx] = hlbka;
                }
            }
        }
    }
}

/// A13 (žiadosť B, #20): prístupové jednotky skutočného toku H.264 v tvare Annex B – jedna jednotka = jeden
/// buffer dekodéra (meson-vdec priraďuje časové značky podľa posunu v toku). Nová jednotka začína oddeľovačom (AUD),
/// SPS, PPS alebo SEI za obrazom, alebo rezom s `first_mb_in_slice` = 0 (H.264 7.4.1.2.3). Štartovacie kódy ostávajú.
/// **H322:** jednotky SEI sa do výstupu nedávajú (dekodér ich nedostane).
pub fn jednotky_h264(tok: &[u8]) -> Vec<Vec<u8>> {
    // začiatky jednotiek NAL (pozícia štartovacieho kódu vrátane prípadnej nuly navyše, pozícia hlavičky NAL)
    let mut nal: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i + 3 <= tok.len() {
        if tok[i] == 0 && tok[i + 1] == 0 && tok[i + 2] == 1 {
            let zac = if i > 0 && tok[i - 1] == 0 { i - 1 } else { i };
            nal.push((zac, i + 3));
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut jednotky: Vec<Vec<u8>> = Vec::new();
    let mut teraz: Vec<u8> = Vec::new();
    let mut ma_obraz = false;
    for (k, &(zac, hlavicka)) in nal.iter().enumerate() {
        let koniec = nal.get(k + 1).map_or(tok.len(), |n| n.0);
        let Some(&h) = tok.get(hlavicka) else { continue };
        let typ = h & 0x1F;
        let rez = typ == 1 || typ == 5;
        // first_mb_in_slice je ue(v) na začiatku hlavičky rezu: hodnota 0 = prvý bit 1
        let prvy_rez = rez && tok.get(hlavicka + 1).is_some_and(|b| b & 0x80 != 0);
        let novy = ma_obraz && (matches!(typ, 6..=9) || prvy_rez);
        if novy {
            jednotky.push(std::mem::take(&mut teraz));
            ma_obraz = false;
        }
        // H322 („H.264 vydanie 2005“): jednotka SEI (typ 6) do dekodéra nejde ani v samomeraní – číta sa z nej len
        // typ (hranica prístupovej jednotky), obsah nie
        if typ == 6 {
            continue;
        }
        // prvá jednotka NAL prístupovej jednotky má štvorbajtový kód (zero_byte, B.1.2) – aj keď pred ňou bola SEI
        if teraz.is_empty() && hlavicka - zac == 3 {
            teraz.push(0);
        }
        teraz.extend_from_slice(&tok[zac..koniec]);
        ma_obraz |= rez;
    }
    if !teraz.is_empty() {
        jednotky.push(teraz);
    }
    jednotky
}

/// A13: toky x264 v priečinku – dvojice (`<meno>.h264`, `<meno>.odtlacky`), zoradené podľa mena.
pub fn toky_x264(priecinok: &std::path::Path) -> Vec<(std::path::PathBuf, std::path::PathBuf)> {
    let mut v: Vec<_> = std::fs::read_dir(priecinok)
        .into_iter()
        .flatten()
        .flatten()
        .map(|z| z.path())
        .filter(|p| p.extension().is_some_and(|e| e == "h264"))
        .map(|p| (p.clone(), p.with_extension("odtlacky")))
        .filter(|(_, o)| o.exists())
        .collect();
    v.sort();
    v
}

/// Odtlačok snímky: SHA-256 celej snímky (Y, Cb, Cr za sebou bez zarovnania – ako `rawvideo yuv420p` z FFmpeg)
/// a 8 bajtov SHA-256 každého radu makroblokov (16 riadkov Y, 8 riadkov Cb a Cr).
#[derive(Debug, Clone, PartialEq)]
pub struct OdtlacokSnimky {
    pub cely: Vec<u8>,
    pub rady: Vec<Vec<u8>>,
}

/// A13: čakané odtlačky snímok skutočného toku – počíta ich CI z dekódovania nezávislým dekodérom (FFmpeg,
/// `nastroje/odtlacky_h264.py`), na doske sa porovnajú s výstupom hardvérového dekodéra.
#[derive(Debug, Clone, PartialEq)]
pub struct OdtlackyToku {
    pub sirka: usize,
    pub vyska: usize,
    pub snimky: Vec<OdtlacokSnimky>,
}

fn hex(t: &str) -> Option<Vec<u8>> {
    if !t.len().is_multiple_of(2) {
        return None;
    }
    (0..t.len()).step_by(2).map(|i| u8::from_str_radix(t.get(i..i + 2)?, 16).ok()).collect()
}

/// Odtlačok dekódovanej snímky (roviny bez zarovnania riadkov).
pub fn odtlacok_snimky(y: &[u8], cb: &[u8], cr: &[u8], sirka: usize, vyska: usize) -> OdtlacokSnimky {
    use orchidea_kryptografia::Odtlacok;
    use orchidea_kryptografia::sha2::Sha256;
    let mut h = Sha256::novy();
    for r in [y, cb, cr] {
        h.pridaj(r);
    }
    let cely = h.hotovo();
    let cs = sirka / 2;
    let rady = (0..vyska.div_ceil(16))
        .map(|r| {
            let mut h = Sha256::novy();
            let (y0, y1) = (r * 16 * sirka, ((r + 1) * 16).min(vyska) * sirka);
            h.pridaj(y.get(y0..y1.min(y.len())).unwrap_or_default());
            let (c0, c1) = (r * 8 * cs, ((r + 1) * 8).min(vyska / 2) * cs);
            for rov in [cb, cr] {
                h.pridaj(rov.get(c0..c1.min(rov.len())).unwrap_or_default());
            }
            h.hotovo()[..8].to_vec()
        })
        .collect();
    OdtlacokSnimky { cely, rady }
}

/// Zoznam čísel ako úseky: [0, 1, 2, 3, 17] → „0–3, 17“.
fn useky(v: &[usize]) -> String {
    let mut t: Vec<String> = Vec::new();
    let mut i = 0;
    while i < v.len() {
        let mut j = i;
        while j + 1 < v.len() && v[j + 1] == v[j] + 1 {
            j += 1;
        }
        t.push(if j > i { format!("{}–{}", v[i], v[j]) } else { v[i].to_string() });
        i = j + 1;
    }
    t.join(", ")
}

impl OdtlackyToku {
    /// Text z CI: riadok `ROZMER <šírka> <výška>`, potom pre každú snímku `<SHA-256 snímky> <8 B radu 0> …` (hex).
    pub fn z_textu(t: &str) -> Option<OdtlackyToku> {
        let mut riadky = t.lines().map(str::trim).filter(|r| !r.is_empty());
        let mut r = riadky.next()?.split_whitespace();
        if r.next()? != "ROZMER" {
            return None;
        }
        let (sirka, vyska) = (r.next()?.parse().ok()?, r.next()?.parse().ok()?);
        let mut snimky = Vec::new();
        for riadok in riadky {
            let mut c = riadok.split_whitespace();
            let cely = hex(c.next()?).filter(|h| h.len() == 32)?;
            let rady: Vec<Vec<u8>> = c.map(|x| hex(x).filter(|h| h.len() == 8)).collect::<Option<_>>()?;
            if rady.len() != usize::div_ceil(vyska, 16) {
                return None;
            }
            snimky.push(OdtlacokSnimky { cely, rady });
        }
        (sirka > 0 && vyska > 0 && !snimky.is_empty()).then_some(OdtlackyToku { sirka, vyska, snimky })
    }

    /// Porovnanie dekódovanej snímky `i`: (presná, (najbližšia snímka, rozdielnych radov), popis chyby).
    pub fn porovnaj_snimku(
        &self,
        i: usize,
        y: &[u8],
        cb: &[u8],
        cr: &[u8],
        podrobne: bool,
    ) -> (bool, (usize, usize), Option<String>) {
        let o = odtlacok_snimky(y, cb, cr, self.sirka, self.vyska);
        let Some(c) = self.snimky.get(i) else { return (false, (i, o.rady.len()), None) };
        if o.cely == c.cely {
            return (true, (i, 0), None);
        }
        let zle: Vec<usize> = (0..c.rady.len()).filter(|&r| o.rady.get(r) != c.rady.get(r)).collect();
        // R225: iná snímka toku presne (poradie výstupu)?
        let najblizsi = self.snimky.iter().position(|s| s.cely == o.cely).map_or((i, zle.len()), |j| (j, 0));
        let chyba = podrobne.then(|| {
            let n = y.len().max(1) as f64;
            let priemer = y.iter().map(|&b| b as f64).sum::<f64>() / n;
            let nuly = y.iter().filter(|&&b| b == 0).count() as f64 / n * 100.0;
            let plne = y.iter().filter(|&&b| b == 255).count() as f64 / n * 100.0;
            format!(
                "snímka {}: odtlačok ≠ FFmpeg ({} z {} radov makroblokov s rozdielom: {}{}; Y priemer {priemer:.0}, \
                 nuly {nuly:.0} %, 255 {plne:.0} %",
                i + 1,
                zle.len(),
                c.rady.len(),
                useky(&zle),
                if najblizsi.1 == 0 && najblizsi.0 != i {
                    format!("; presne zodpovedá snímke {} toku", najblizsi.0 + 1)
                } else {
                    String::new()
                }
            )
        });
        (false, najblizsi, chyba)
    }
}

#[cfg(test)]
mod testy {
    /// H310: rezy po radoch makroblokov a odblokovanie idc 0, 1, 2 – vlastný dekodér B (bitovo zhodný s FFmpeg v CI)
    /// vráti presne vzor; hlavičky rezov (first_mb_in_slice, idc, posuny) sú teda podľa normy.
    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    #[test]
    fn h310_rezy_pcm_vlastny_dekoder() {
        let snimky: Vec<Obraz> = (0..3).map(|n| vzor(64, 80, n)).collect();
        for idc in 0..=2 {
            for rezov in [1, 2, 4, 9] {
                let tok = h264_pcm_rezy(&snimky, idc, rezov).concat();
                let obrazy = h264_sw_obrazy(&tok).unwrap_or_else(|e| panic!("idc {idc}, rezov {rezov}: {e}"));
                assert_eq!(obrazy, snimky, "idc {idc}, rezov {rezov}");
            }
        }
        // 5 radov makroblokov, 4 rezy → rezy po 2 radoch: 3 jednotky NAL rezu v každej snímke
        let rezy = |au: &[u8]| au.windows(4).filter(|w| *w == [0, 0, 1, 0x65]).count();
        let toky = h264_pcm_rezy(&snimky, 2, 4);
        assert_eq!(rezy(&toky[1]), 3);
        assert_eq!(h264_pcm_rezy(&snimky, 0, 1), h264_pcm_odblokovanie(&snimky, true));
        assert_eq!(h264_pcm_rezy(&snimky, 1, 1), h264_pcm(&snimky));
    }

    #[test]
    fn h310_rozdiely_po_riadkoch_bloku() {
        let dobry = vzor(32, 48, 0);
        let mut zly = dobry.y.clone();
        // riadky 13–15 každého radu MB o 3 (odblokovanie vodorovnej hrany), jeden bod v riadku 2 o 40
        for r in (0..48).filter(|r| r % 16 >= 13) {
            zly[r * 32 + 7] = zly[r * 32 + 7].wrapping_add(3);
        }
        zly[2 * 32] = zly[2 * 32].wrapping_add(40);
        assert_eq!(
            rozdiely_po_riadkoch_bloku(&dobry.y, &zly, 32, 16),
            "body po riadkoch bloku 0/0/1/0/0/0/0/0/0/0/0/0/0/3/3/3; rozdiel najviac 40, priemer 6.7"
        );
        assert_eq!(chybne_riadky_bloku(&dobry.y, &zly, 32, 16), "13–15");
    }

    #[test]
    fn r237_povod_chybneho_riadku() {
        let snimky: Vec<Obraz> = (0..3).map(|n| vzor(64, 48, n)).collect();
        // riadok 12 3. snímky v skutočnosti z 2. snímky (zápis do starého bufra)
        let riadok = &snimky[1].y[12 * 64..13 * 64];
        assert_eq!(povod_riadku(&snimky, riadok), "s2 r12");
        assert_eq!(povod_riadku(&snimky, &[0u8; 64]), "všade 0");
        let mut iny = riadok.to_vec();
        iny[3] ^= 0x55;
        assert_eq!(povod_riadku(&snimky, &iny), "?");
    }

    #[test]
    fn r237_chybne_riadky_makroblokov() {
        // 320×240: spodné 4 riadky každého radu makroblokov zlé (ako X96 26. 11.)
        let dobry = vzor(320, 240, 0);
        let mut zly = dobry.y.clone();
        for r in (0..240).filter(|r| r % 16 >= 12) {
            zly[r * 320 + 5] ^= 0x40;
        }
        assert_eq!(chybne_riadky_bloku(&dobry.y, &zly, 320, 16), "12–15");
        assert_eq!(chybne_riadky_bloku(&dobry.y, &dobry.y, 320, 16), "žiadne");
        // jediný chybný riadok obrazu nie je vzorec
        let mut jeden = dobry.y.clone();
        jeden[100 * 320] ^= 1;
        assert_eq!(chybne_riadky_bloku(&dobry.y, &jeden, 320, 16), "žiadne");
        let mut dva = dobry.y.clone();
        for r in (0..240).filter(|r| r % 16 == 0 || r % 16 == 7) {
            dva[r * 320] ^= 1;
        }
        assert_eq!(chybne_riadky_bloku(&dobry.y, &dva, 320, 16), "0,7");
    }

    use super::*;

    /// A13: rozdelenie toku x264 na prístupové jednotky (SPS+PPS+IDR, potom rezy; druhý rez obrazu ostáva v jednotke).
    #[test]
    fn jednotky_h264_ako_x264() {
        let mut t = Vec::new();
        for n in [
            &[0, 0, 0, 1, 0x67, 0x64, 0x00][..],
            &[0, 0, 0, 1, 0x68, 0xEE],
            &[0, 0, 1, 0x06, 0x05],
            &[0, 0, 1, 0x65, 0x88, 0x84],
            &[0, 0, 0, 1, 0x41, 0x9A, 0x01],
            &[0, 0, 1, 0x41, 0x00, 0x5A],
            &[0, 0, 0, 1, 0x09, 0xF0],
            &[0, 0, 1, 0x01, 0x9E, 0x02],
        ] {
            t.extend_from_slice(n);
        }
        let j = jednotky_h264(&t);
        assert_eq!(j.len(), 3, "{j:02x?}");
        assert_eq!(
            j[0],
            [0, 0, 0, 1, 0x67, 0x64, 0x00, 0, 0, 0, 1, 0x68, 0xEE, 0, 0, 1, 0x65, 0x88, 0x84],
            "H322: SEI (typ 6) v jednotke nie je"
        );
        assert_eq!(
            j[1],
            [0, 0, 0, 1, 0x41, 0x9A, 0x01, 0, 0, 1, 0x41, 0x00, 0x5A],
            "2. rez toho istého obrazu"
        );
        assert_eq!(j[2], [0, 0, 0, 1, 0x09, 0xF0, 0, 0, 1, 0x01, 0x9E, 0x02]);
        // okrem SEI sa nič nestratí
        let sei = [0, 0, 1, 0x06, 0x05];
        let i = t.windows(sei.len()).position(|w| w == sei).unwrap();
        t.drain(i..i + sei.len());
        assert_eq!(j.concat(), t, "nič okrem SEI sa nestratí");
        // SEI na začiatku prístupovej jednotky: rez za ňou dostane štvorbajtový kód
        let j = jednotky_h264(&[0, 0, 0, 1, 0x06, 0x01, 0x80, 0, 0, 1, 0x65, 0x88]);
        assert_eq!(j, [vec![0, 0, 0, 1, 0x65, 0x88]]);
    }

    /// A13: odtlačky od CI – presná snímka, chybné rady makroblokov, prehodené poradie.
    #[test]
    fn odtlacky_snimok_a_rady_makroblokov() {
        let (s, v) = (32, 40); // 3 rady makroblokov, posledný neúplný (8 riadkov)
        let a = vzor(s, v, 0);
        let b = vzor(s, v, 1);
        let text = |o: &[&Obraz]| {
            let mut t = format!("ROZMER {s} {v}\n");
            for x in o {
                let h = odtlacok_snimky(&x.y, &x.cb, &x.cr, s, v);
                let hx = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
                t += &format!(
                    "{} {}\n",
                    hx(&h.cely),
                    h.rady.iter().map(|r| hx(r)).collect::<Vec<_>>().join(" ")
                );
            }
            t
        };
        let o = OdtlackyToku::z_textu(&text(&[&a, &b])).expect("text CI");
        assert_eq!((o.sirka, o.vyska, o.snimky.len(), o.snimky[0].rady.len()), (32, 40, 2, 3));
        assert_eq!(o.porovnaj_snimku(0, &a.y, &a.cb, &a.cr, true), (true, (0, 0), None));
        let mut zla = a.clone();
        zla.y[17 * s + 3] ^= 1; // rad makroblokov 1
        zla.cb[18 * 16 + 2] ^= 1; // Cb riadok 18 = rad makroblokov 2 (neúplný)
        let (ok, najbl, chyba) = o.porovnaj_snimku(0, &zla.y, &zla.cb, &zla.cr, true);
        assert_eq!((ok, najbl), (false, (0, 2)));
        assert!(
            chyba
                .as_deref()
                .is_some_and(|c| c
                    .starts_with("snímka 1: odtlačok ≠ FFmpeg (2 z 3 radov makroblokov s rozdielom: 1–2;")),
            "{chyba:?}"
        );
        let (ok, najbl, chyba) = o.porovnaj_snimku(0, &b.y, &b.cb, &b.cr, true);
        assert_eq!((ok, najbl), (false, (1, 0)));
        assert!(chyba.is_some_and(|c| c.contains("presne zodpovedá snímke 2 toku")));
        assert_eq!(useky(&[0, 1, 2, 3, 17, 19, 20]), "0–3, 17, 19–20");
        assert!(OdtlackyToku::z_textu("ROZMER 32 40\nzz\n").is_none());
    }

    #[test]
    fn exp_golomb_a_ochrana_pred_emulaciou() {
        let mut b = Bity::default();
        b.ue(0);
        b.ue(1);
        b.ue(2);
        b.ue(25);
        b.se(-1);
        b.koniec();
        // 1 010 011 000011010 011 1(stop) → 1010 0110 0001 1010 0111 + zarovnanie
        assert_eq!(b.data, vec![0b1010_0110, 0b0001_1010, 0b0111_0000]);
        assert_eq!(
            nal(&[0x65], &[0, 0, 1, 0, 0, 0, 0, 0, 3]),
            vec![0, 0, 0, 1, 0x65, 0, 0, 3, 1, 0, 0, 3, 0, 0, 3, 0, 3]
        );
    }

    #[test]
    fn kontext_part_mode_pre_rez_i() {
        let k = Kontext::novy(184, 26);
        assert_eq!((k.stav, k.mps), (0, 1));
        // initValue 154 je neutrálny (m = 0, n = 64) – stav 0 s MPS 1 pri každom QP
        let k = Kontext::novy(154, 26);
        assert_eq!((k.stav, k.mps), (0, 1));
    }

    #[test]
    fn vzor_je_rozny_pre_body_riadky_a_snimky() {
        let a = vzor(64, 32, 0);
        let b = vzor(64, 32, 1);
        assert_ne!(a.y, b.y);
        assert_ne!(a.cb, b.cb);
        assert_ne!(a.cr, b.cr);
        assert!(a.y.contains(&0) && a.y.iter().any(|&v| v > 200));
        let (chyb, prva) = porovnaj(&a, &a.y, &a.cb, &a.cr);
        assert_eq!((chyb, prva), (0, None));
        let mut y = a.y.clone();
        y[64 * 3 + 5] ^= 1;
        let (chyb, prva) = porovnaj(&a, &y, &a.cb, &a.cr);
        assert_eq!(chyb, 1);
        assert_eq!(prva.map(|p| (p.0, p.1, p.2)), Some(("Y", 3, 5)));
    }

    #[test]
    fn toky_maju_spravnu_stavbu() {
        let snimky: Vec<Obraz> = (0..2).map(|n| vzor(64, 48, n)).collect();
        let h = h264_pcm(&snimky);
        assert_eq!(h.len(), 2);
        assert_eq!(&h[0][..5], &[0, 0, 0, 1, 0x67]);
        let e = hevc_pcm(&snimky);
        assert_eq!(e.len(), 2);
        assert_eq!(&e[0][..6], &[0, 0, 0, 1, 0x40, 0x01]);
        // druhá snímka je len rez (bez VPS/SPS/PPS)
        assert_eq!(&e[1][..6], &[0, 0, 0, 1, 0x28, 0x01]);
        // PCM: aspoň vzorky všetkých bodov (1,5 B na bod)
        assert!(e[1].len() > 64 * 48 * 3 / 2);
    }

    /// Ručné overenie nezávislým dekodérom: `cargo test -p sklenik-klic -- --ignored zapis_skusobne_toky`
    /// zapíše toky a čakané obrazy do adresára z premennej SKLENIK_VIDEO (inak do dočasného adresára).
    #[test]
    #[ignore]
    fn zapis_skusobne_toky() {
        let dir =
            std::env::var("SKLENIK_VIDEO").unwrap_or_else(|_| std::env::temp_dir().display().to_string());
        let snimky: Vec<Obraz> = (0..3).map(|n| vzor(320, 240, n)).collect();
        std::fs::write(format!("{dir}/pcm.h264"), h264_pcm(&snimky).concat()).unwrap();
        std::fs::write(
            format!("{dir}/pcm_filter_koniec.h264"),
            s_koncom_toku(h264_pcm_odblokovanie(&snimky, true)).concat(),
        )
        .unwrap();
        std::fs::write(format!("{dir}/pcm_filter.h264"), h264_pcm_odblokovanie(&snimky, true).concat())
            .unwrap();
        std::fs::write(format!("{dir}/pcm.hevc"), hevc_pcm(&snimky).concat()).unwrap();
        // H310: 4 rezy po radoch makroblokov, odblokovanie cez hranu rezu (idc 0) a bez nej (idc 2) – čakané pcm.yuv
        for idc in [0, 2] {
            std::fs::write(format!("{dir}/pcm_rezy{idc}.h264"), h264_pcm_rezy(&snimky, idc, 4).concat())
                .unwrap();
        }
        let mut yuv = Vec::new();
        for o in &snimky {
            yuv.extend_from_slice(&o.y);
            yuv.extend_from_slice(&o.cb);
            yuv.extend_from_slice(&o.cr);
        }
        std::fs::write(format!("{dir}/pcm.yuv"), yuv).unwrap();
        // R202: H.264 bez PCM – Intra 16×16, predikcia DC a koeficienty DC
        let (toky, cakane) = h264_dc(320, 240, 3);
        std::fs::write(format!("{dir}/dc.h264"), toky.concat()).unwrap();
        let mut yuv = Vec::new();
        for o in &cakane {
            yuv.extend_from_slice(&o.y);
            yuv.extend_from_slice(&o.cb);
            yuv.extend_from_slice(&o.cr);
        }
        std::fs::write(format!("{dir}/dc.yuv"), yuv).unwrap();
        // R249: SPS+PPS zvlášť a prvá snímka dvakrát
        for (meno, obsah, zvlast) in
            [("dc_sps_zvlast", vec![0, 1, 2], true), ("dc_prva_dvakrat", vec![0, 0, 1, 2], false)]
        {
            let (toky, cakane) = h264_dc_z(320, 240, &obsah, zvlast);
            std::fs::write(format!("{dir}/{meno}.h264"), toky.concat()).unwrap();
            let mut yuv = Vec::new();
            for o in &cakane {
                yuv.extend_from_slice(&o.y);
                yuv.extend_from_slice(&o.cb);
                yuv.extend_from_slice(&o.cr);
            }
            std::fs::write(format!("{dir}/{meno}.yuv"), yuv).unwrap();
        }
        // R255: 1. obraz celý PCM, ďalšie DC; 1. rad makroblokov PCM (susedia DC s nC 8 a 16 – kód pevnej dĺžky)
        let prvy_pcm: &dyn Fn(usize, usize) -> bool = &|p, _| p == 0;
        let rad_pcm: &dyn Fn(usize, usize) -> bool = &|_, r| r == 0;
        for (meno, maska) in [("dc_prvy_pcm", prvy_pcm), ("dc_rad_pcm", rad_pcm)] {
            let (toky, cakane) = h264_dc_pcm(320, 240, &[0, 1, 2], false, maska);
            std::fs::write(format!("{dir}/{meno}.h264"), toky.concat()).unwrap();
            let mut yuv = Vec::new();
            for o in &cakane {
                yuv.extend_from_slice(&o.y);
                yuv.extend_from_slice(&o.cb);
                yuv.extend_from_slice(&o.cr);
            }
            std::fs::write(format!("{dir}/{meno}.yuv"), yuv).unwrap();
        }
        // R177: skupiny po 4 snímkach – IDR s PCM a tri P-snímky s preskočenými jednotkami, 25 snímok/s
        let obrazy: Vec<Obraz> = (0..10).map(|n| vzor(320, 240, n)).collect();
        let (toky, cakane) = hevc_gop(&obrazy, 4, Some(25));
        std::fs::write(format!("{dir}/gop.hevc"), toky.concat()).unwrap();
        let mut yuv = Vec::new();
        for o in &cakane {
            yuv.extend_from_slice(&o.y);
            yuv.extend_from_slice(&o.cb);
            yuv.extend_from_slice(&o.cr);
        }
        std::fs::write(format!("{dir}/gop.yuv"), yuv).unwrap();
        // H304: ten istý tok v Main 10 – čakaný obraz 10-bitový (yuv420p10le, bod · 4: PCM 8 b v 10-bitovom toku)
        let (toky, cakane) = hevc_gop_10(&obrazy, 4, Some(25));
        std::fs::write(format!("{dir}/gop10.hevc"), toky.concat()).unwrap();
        let mut yuv = Vec::new();
        for o in &cakane {
            for &v in o.y.iter().chain(&o.cb).chain(&o.cr) {
                yuv.extend_from_slice(&(u16::from(v) << 2).to_le_bytes());
            }
        }
        std::fs::write(format!("{dir}/gop10.yuv"), yuv).unwrap();
    }

    /// H304: tok Main 10 – profil 2 vo VPS aj SPS, bit_depth_minus8 = 2, inak rovnaká stavba a rovnaké čakané obrazy.
    #[test]
    fn h304_tok_main10() {
        let obrazy: Vec<Obraz> = (0..6).map(|n| vzor(64, 48, n)).collect();
        let (t8, c8) = hevc_gop(&obrazy, 4, Some(25));
        let (t10, c10) = hevc_gop_10(&obrazy, 4, Some(25));
        assert_eq!(c8, c10);
        assert_eq!(t8.len(), t10.len());
        // VPS: 00 00 00 01 40 01, 2 B polí, 2 B 0xFFFF, potom profile_tier_level – 1. bajt = space|tier|profile_idc
        assert_eq!(&t10[0][..6], &[0, 0, 0, 1, 0x40, 0x01]);
        assert_eq!((t8[0][10], t10[0][10]), (0x01, 0x02));
        assert_eq!((t8[0][11], t10[0][11]), (0x60, 0x20));
        // P-snímky (len preskočené jednotky) sú v oboch tokoch rovnaké
        assert_eq!(t8[1], t10[1]);
        // SPS: za profile_tier_level (12 B) a sps_seq_parameter_set_id ue(0)=1, chroma ue(1)=010, šírka a výška,
        // conformance 0 a bit_depth_luma_minus8 – rozdiel je len v SPS, VPS a rez IDR sú inak rovnaké dĺžky
        let sps = |t: &[u8]| -> Vec<u8> {
            let z = t.windows(5).position(|w| w == [0, 0, 1, 0x42, 0x01]).unwrap();
            let k = t[z + 5..].windows(3).position(|w| w == [0, 0, 1]).unwrap();
            t[z + 5..z + 5 + k].to_vec()
        };
        let (s8, s10) = (sps(&t8[0]), sps(&t10[0]));
        assert_ne!(s8, s10);
        // 10 bitov: ue(2) = 011 namiesto ue(0) = 1 dvakrát – SPS o 4 bity dlhší (najviac o 1 B)
        assert!(s10.len() >= s8.len() && s10.len() <= s8.len() + 1, "{} {}", s8.len(), s10.len());
    }

    /// **H305:** 4K skúšobné toky pre rozhodcu FFmpeg (CI): `SKLENIK_VIDEO=… cargo test -p sklenik-klic --release --
    /// --ignored zapis_toky_4k` zapíše `gop4k.hevc` (Main, CTB 64, 3840 × 2160) a `gop4k10.hevc` (Main 10) s čakanými
    /// obrazmi `gop4k.yuv` (yuv420p) a `gop4k10.yuv` (yuv420p10le, bod · 4).
    #[test]
    #[ignore]
    fn zapis_toky_4k() {
        let dir =
            std::env::var("SKLENIK_VIDEO").unwrap_or_else(|_| std::env::temp_dir().display().to_string());
        let obrazy: Vec<Obraz> = (0..3).map(|n| vzor(3840, 2160, n)).collect();
        for (meno, desat) in [("gop4k", false), ("gop4k10", true)] {
            let (toky, cakane) = hevc_tok(&obrazy, &NastavenieHevc::film_4k(desat));
            std::fs::write(format!("{dir}/{meno}.hevc"), toky.concat()).unwrap();
            let mut yuv = Vec::new();
            for o in &cakane {
                for &v in o.y.iter().chain(&o.cb).chain(&o.cr) {
                    if desat {
                        yuv.extend_from_slice(&(u16::from(v) << 2).to_le_bytes());
                    } else {
                        yuv.push(v);
                    }
                }
            }
            std::fs::write(format!("{dir}/{meno}.yuv"), yuv).unwrap();
        }
    }

    /// **H319:** tok na posielanie dookola je bez konca toku (EOS, EOB) – inak rovnaký; tok bez konca ostáva.
    #[test]
    fn h319_tok_bez_konca_toku() {
        let obrazy: Vec<Obraz> = (0..3).map(|n| vzor(64, 64, n)).collect();
        let (toky, _) = hevc_gop(&obrazy, 3, None);
        assert!(toky[2].ends_with(&KONIEC_HEVC));
        let bez = hevc_bez_konca(toky.clone());
        assert_eq!(bez[..2], toky[..2]);
        assert_eq!(bez[2], toky[2][..toky[2].len() - KONIEC_HEVC.len()]);
        assert_eq!(hevc_bez_konca(bez.clone()), bez);
        assert!(hevc_bez_konca(Vec::new()).is_empty());
    }

    /// **H305:** strom kódovania – CTB 64 na obraze, ktorý nie je násobkom 64 (okraj delený odvodene), PCM 2 bity
    /// (menší tok), Main 10 a úroveň podľa rozmeru; CTB 16 s PCM 8 b dáva ten istý obraz ako [`hevc_gop`].
    #[test]
    fn h305_tok_hevc_ctb64_a_4k() {
        let obrazy: Vec<Obraz> = (0..4).map(|n| vzor(176, 80, n)).collect();
        let (t16, c16) = hevc_tok(
            &obrazy,
            &NastavenieHevc { gop: 2, snimok_za_s: Some(25), desat_bitov: false, ctb: 16, pcm_bitov: 8 },
        );
        let (tg, cg) = hevc_gop(&obrazy, 2, Some(25));
        assert_eq!(c16, cg);
        assert_eq!(t16, tg, "CTB 16 a PCM 8 b – bajt po bajte ako hevc_gop");
        let n = NastavenieHevc { gop: 2, snimok_za_s: Some(25), desat_bitov: true, ctb: 64, pcm_bitov: 2 };
        let (t, c) = hevc_tok(&obrazy, &n);
        assert_eq!(c[0], kvantuj(&obrazy[0], 2));
        assert_eq!(c[1], c[0], "P-snímka kopíruje referenciu");
        assert!(c[0].y.iter().all(|v| v & 0x3f == 0));
        // PCM 2 b: IDR asi štvrtina toku s 8 b
        assert!(t[2].len() < tg[2].len() / 3, "{} {}", t[2].len(), tg[2].len());
        // VPS: Main 10, úroveň 3.1 pri malom obraze; 4K → 5.1
        assert_eq!(t[0][10], 0x02);
        assert_eq!((hevc_uroven(176, 80), hevc_uroven(1920, 1080), hevc_uroven(3840, 2160)), (93, 123, 153));
        assert_eq!(NastavenieHevc::film_4k(false).ctb, 64);
    }
}
