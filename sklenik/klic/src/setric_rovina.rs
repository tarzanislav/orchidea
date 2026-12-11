//! **H145 (A, 9. 12. 2026) – šetrič Domova na menšej rovine** (rozhodnutie vlastníka 9. 12. 08:53: „Šetrič na menšej
//! rovine 960×540 – súhlasím“; **Domov ostáva v plných farbách** – XRGB8888 1920 × 1080, nemení sa).
//!
//! Meranie H137 [F, kód + denník 02 X96]: hlavná rovina 1920 × 1080 XRGB8888 pri 50 Hz číta z pamäte DDR ~415 MB/s
//! stále – aj počas šetriča (10.–40. min pokoja: Nočná orchidea H94, rodinný album H89). Šetrič sa preto kreslí do
//! **menšieho buffra** – 960 × 540 RGB565 (polovičné rozlíšenie, 16 bitov) – a obvod obrazu ho zväčší na celý
//! režim za letu (zväčšovač roviny OSD, bez práce procesora): 960 × 540 × 2 B × 50 Hz ≈ 52 MB/s (8× menej).
//!
//! - **výber buffra** ([`poradie_rovin`], čistá funkcia): len ovládače, o ktorých z kódu jadra vieme, že zväčšenie
//!   hlavnej roviny a RGB565 dovolia (`meson-drm` – `meson_plane.c`: zväčšenie najviac 5×, `supported_drm_formats`
//!   s DRM_FORMAT_RGB565; `vc4-drm` – `vc4_plane.c`: mierka 1 až INT_MAX, `hvs_formats` s DRM_FORMAT_RGB565);
//!   poradie 960 × 540 RGB565 (52 MB/s) → 960 × 540 XRGB8888 (104 MB/s) → 1920 × 1080 RGB565 bez zväčšenia
//!   (207 MB/s); každý sa najprv **vyskúša nanečisto** (TEST_ONLY, `Kms::priprav_setric`) – prvý prijatý platí;
//!   iný ovládač alebo nič prijaté = šetrič ako doteraz na buffri Domova (radšej bezpečne);
//! - **len rovina, žiadna zmena režimu** – televízor nezabliká; buffer Domova ostáva celý čas na svojom mieste,
//!   návrat = jedno atómové nastavenie roviny späť (`Kms::skry_setric`), Domov sa medzitým nakreslí do svojho buffra
//!   (na obrazovke sa ukáže celý naraz);
//! - **kreslenie v menšej mierke** ([`mierka`]: Domov 1 → šetrič 0,5) – plátno šetriča 960 × 540 (4× menej bodov),
//!   fotka albumu sa zmenší na 960 × 540 už pri načítaní (vlákno albumu – raz, nie pri každom snímku prelínania);
//! - **RGB565 s usporiadaným rozptýlením 4 × 4** ([`bod_rgb565`], Bayerova matica – B. E. Bayer, „An optimum method
//!   for two-level rendition of continuous-tone pictures“, IEEE ICC 1973): 5/6/5 bitov by v plynulých prechodoch
//!   fotiek a v tlmenom kvete Nočnej orchidey urobilo pásy; prah sa mení po bodoch v štvorci 4 × 4, takže priemer
//!   plochy ostane farbou plátna; vzor je pevný (nehýbe sa medzi snímkami prelínania – nebliká ako rozptyľovanie
//!   chyby);
//! - **riadky denníka** `SETRIC zaciatok …` (pri prvom obraze šetriča) a `SETRIC koniec …` (návrat do Domova,
//!   čierny alebo vypnutý obraz) – rovina, zväčšenie, tok z pamäte, dôvod zálohy, čas návratu. `DOMOV_POKOJ rovina=`
//!   (H137, z `debugfs`) ukáže počas šetriča novú rovinu sama (rozmer a formát buffra na rovine).

use crate::chlad::StavObrazu;
use crate::kms::{Kreslenie, RGB565, zvacsenie_roviny};

/// Ovládače, o ktorých z kódu jadra vieme, že hlavnú rovinu zväčšia a RGB565 prijmú (inak šetrič ako doteraz).
pub const ZNAME_OVLADACE: [&str; 2] = ["meson-drm", "vc4-drm"];

/// **H145:** poradie pokusov o buffer šetriča pre buffer Domova `hlavna` (body) na režime `rezim` (body): od
/// najmenšieho toku z pamäte – polovičné rozlíšenie RGB565, polovičné XRGB8888, plné RGB565 (bez ďalšieho
/// zväčšenia). Polovičné len pri buffri Domova od 1600 × 900 (pri 720p by bolo písmo šetriča príliš hrubé – ako
/// `Kreslenie::chladne`). Každý kandidát musí mať formát v zozname roviny (`formaty`) a zväčšenie, ktoré ovládač
/// podľa kódu jadra dovolí ([`zvacsenie_roviny`]). Chyba = dôvod zálohy (`ovladac_neznamy`, `bez_formatu`).
pub fn poradie_rovin(
    ovladac: Option<&str>,
    formaty: &[u32],
    hlavna: (u32, u32),
    rezim: (u32, u32),
) -> Result<Vec<Kreslenie>, &'static str> {
    let Some(o) = ovladac.filter(|o| ZNAME_OVLADACE.contains(o)) else { return Err("ovladac_neznamy") };
    let polovica = (hlavna.0 >= 1600 && hlavna.1 >= 900).then_some((hlavna.0 / 2, hlavna.1 / 2));
    let mut v: Vec<Kreslenie> = Vec::new();
    for (rozmer, bitov) in [(polovica, 16), (polovica, 32), (Some(hlavna), 16)] {
        let Some((sirka, vyska)) = rozmer else { continue };
        let k = Kreslenie { sirka, vyska, bitov };
        if formaty.contains(&k.format())
            && zvacsenie_roviny(o, (sirka, vyska), rezim) == Some(true)
            && !v.contains(&k)
        {
            v.push(k);
        }
    }
    if v.is_empty() { Err("bez_formatu") } else { Ok(v) }
}

/// **Rozhodnutie A (H227):** najväčší buffer šetriča Filmy – aj pri 4K (chladný systém).
pub const NAJVIAC_PLNEJ: (u32, u32) = (1920, 1080);

/// **H225 – šetrič Filmy v plnom rozlíšení obrazovky** (skúška vlastníka 11. 12. na 02: „prvý obrázok absolútne
/// strašne nekvalitný … ako keby sa zväčšil z miniminimini obrázka“ – pozadie 960 × 540 RGB565 zväčšené obvodom
/// obrazu 2×): buffer šetriča **rozmeru režimu**, potom rozmeru buffra Domova – **najviac [`NAJVIAC_PLNEJ`]**
/// (rozhodnutie A, H227: pri 4K 1920 × 1080 zväčšený obvodom obrazu 2× ako Domov 4K Úsporná – 3840 × 2160 RGB565
/// by čítal ~830 MB/s); vždy RGB565 s rozptýlením 4 × 4 – z pamäte DDR číta polovicu toho, čo
/// XRGB8888 (1080p pri 50 Hz 207 MB/s namiesto 415 MB/s – chladnejšie), obrázok sa mení raz za interval. Nič
/// prijaté = šetrič v buffri Domova (XRGB8888 v plnom rozlíšení rozhrania). Nočná orchidea a Album ostávajú na
/// [`poradie_rovin`].
pub fn poradie_rovin_plnych(
    ovladac: Option<&str>,
    formaty: &[u32],
    hlavna: (u32, u32),
    rezim: (u32, u32),
) -> Result<Vec<Kreslenie>, &'static str> {
    let Some(o) = ovladac.filter(|o| ZNAME_OVLADACE.contains(o)) else { return Err("ovladac_neznamy") };
    // väčší rozmer na polovicu (celočíselné zväčšenie obvodom obrazu), kým sa nezmestí do NAJVIAC_PLNEJ
    let najviac = |(mut w, mut h): (u32, u32)| {
        while w > NAJVIAC_PLNEJ.0 || h > NAJVIAC_PLNEJ.1 {
            (w, h) = (w / 2, h / 2);
        }
        (w, h)
    };
    let mut v: Vec<Kreslenie> = Vec::new();
    for (sirka, vyska) in [najviac(rezim), najviac(hlavna)] {
        let k = Kreslenie { sirka, vyska, bitov: 16 };
        if sirka > 0
            && formaty.contains(&k.format())
            && zvacsenie_roviny(o, (sirka, vyska), rezim) == Some(true)
            && !v.contains(&k)
        {
            v.push(k);
        }
    }
    if v.is_empty() { Err("bez_formatu") } else { Ok(v) }
}

/// **H145:** prvý kandidát, ktorý ovládač prijme nanečisto (`skus` – `Kms::priprav_setric`). Vráti vybraný buffer
/// (`None` = šetrič ako doteraz na buffri Domova), dôvod zálohy pre riadok (`-` = prvá voľba; inak odmietnuté
/// kandidáty `960x540:RG16_odmietnuta,…` alebo dôvod z [`poradie_rovin`]) a chyby jadra po kandidátoch (do
/// samostatného riadku – v kľúči `dovod_zaloha` nesmú byť medzery).
pub fn vyber(
    kandidati: Result<Vec<Kreslenie>, &'static str>,
    mut skus: impl FnMut(Kreslenie) -> Result<(), String>,
) -> (Option<Kreslenie>, String, Vec<(Kreslenie, String)>) {
    let kandidati = match kandidati {
        Ok(k) => k,
        Err(d) => return (None, d.to_string(), Vec::new()),
    };
    let mut odmietnute = Vec::new();
    for k in kandidati {
        match skus(k) {
            Ok(()) => {
                let dovod =
                    if odmietnute.is_empty() { "-".to_string() } else { dovod_odmietnutych(&odmietnute) };
                return (Some(k), dovod, odmietnute);
            }
            Err(e) => odmietnute.push((k, e)),
        }
    }
    (None, dovod_odmietnutych(&odmietnute), odmietnute)
}

fn dovod_odmietnutych(odmietnute: &[(Kreslenie, String)]) -> String {
    let casti: Vec<String> =
        odmietnute.iter().map(|(k, _)| format!("{}_odmietnuta", rozmer_formatu(*k))).collect();
    casti.join(",")
}

/// Mierka kreslenia šetriča: mierka Domova × výška buffra šetriča / výška buffra Domova (1080p: 1 → 0,5; 4K
/// Ostrá: 2 → 1). Plátno šetriča je potom presne rozmeru buffra šetriča (na šírku v strede pri ploche 21 : 9).
pub fn mierka(mierka_domova: f32, hlavna_vyska: u32, setric: Kreslenie) -> f32 {
    mierka_domova * setric.vyska as f32 / hlavna_vyska.max(1) as f32
}

/// Štyri znaky formátu (fourcc): `RG16`, `XR24`.
pub fn fourcc(f: u32) -> String {
    String::from_utf8_lossy(&f.to_le_bytes()).into_owned()
}

/// `960x540:RG16`.
pub fn rozmer_formatu(k: Kreslenie) -> String {
    format!("{}x{}:{}", k.sirka, k.vyska, fourcc(k.format()))
}

/// `rovina=960x540:RG16 skalovanie=ano mbs=52` – buffer `k` na režime `rezim` pri obnove `obnova` (Hz); tok
/// z pamäte DDR = šírka × výška × bajty na bod × obnova (ako `DOMOV_POKOJ rovina=`).
pub fn popis_roviny(k: Kreslenie, rezim: (u32, u32), obnova: f64) -> String {
    let skalovanie = if (k.sirka, k.vyska) != rezim { "ano" } else { "nie" };
    format!("rovina={} skalovanie={skalovanie} mbs={:.0}", rozmer_formatu(k), k.citanie_mb_s(obnova))
}

// ---------------------------------------------------------------------------------------------------------------
// RGB565 s usporiadaným rozptýlením (Bayer 4 × 4)
// ---------------------------------------------------------------------------------------------------------------

/// Bayerova matica 4 × 4 (poradie prahov 0–15; B. E. Bayer, IEEE ICC 1973).
pub const BAYER4: [[u32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// Prah bodu v 1/255 kroku kvantovania: (2B + 1) · 255 / 32 = (B + ½) / 16 kroku – stredy 16 rovnakých dielov,
/// najmenší 7, najväčší 247 (biela 255 ostane bielou, čierna 0 čiernou).
pub const fn prah(b: u32) -> u32 {
    (2 * b + 1) * 255 / 32
}

/// Prah obyčajného zaokrúhlenia (bez rozptýlenia – referencia v skúškach).
#[cfg(test)]
pub const PRAH_ZAOKRUHLENIA: u32 = 127;

/// Kanál 0–255 na `uroven + 1` úrovní (31 – 5 bitov, 63 – 6 bitov): ⌊(v · úroveň + prah) / 255⌋.
pub fn kanal(v: u32, uroven: u32, prah: u32) -> u32 {
    (v * uroven + prah) / 255
}

/// Bod 0xRRGGBB na RGB565 s prahom `prah` (rovnaký pre tri kanály – bod svetlejší alebo tmavší, farba sa nekazí).
pub fn bod_rgb565(farba: u32, prah: u32) -> u16 {
    let r = kanal((farba >> 16) & 0xFF, 31, prah);
    let g = kanal((farba >> 8) & 0xFF, 63, prah);
    let b = kanal(farba & 0xFF, 31, prah);
    ((r << 11) | (g << 5) | b) as u16
}

/// RGB565 späť na 0xRRGGBB (rozšírenie bitov ako v obvode obrazu: horné bity sa zopakujú v dolných) – referencia
/// v skúškach.
#[cfg(test)]
pub fn rgb565_na_farbu(b: u16) -> u32 {
    let (r, g, m) = (u32::from(b >> 11) & 31, u32::from(b >> 5) & 63, u32::from(b) & 31);
    let (r, g, m) = ((r << 3) | (r >> 2), (g << 2) | (g >> 4), (m << 3) | (m >> 2));
    (r << 16) | (g << 8) | m
}

/// **H145:** plátno šetriča (0xRRGGBB, `sirka × vyska`) do buffra šetriča (`w × h` bodov, `riadok` bajtov na riadok,
/// formát `format`): plátno v strede na šírku (pásy po bokoch a riadky pod plátnom čierne – plocha 21 : 9),
/// RGB565 s rozptýlením 4 × 4 (prah podľa bodu buffra – [`BAYER4`], [`prah`]), XRGB8888 bez zmeny.
#[allow(clippy::too_many_arguments)]
pub fn prenes(
    body: &[u32],
    sirka: usize,
    vyska: usize,
    pamat: &mut [u8],
    riadok: usize,
    w: usize,
    h: usize,
    format: u32,
) {
    let bajtov = if format == RGB565 { 2 } else { 4 };
    let sirka = sirka.min(w);
    let posun = (w - sirka) / 2;
    for y in 0..h {
        let zac = y * riadok;
        let Some(r) = pamat.get_mut(zac..zac + w * bajtov) else { return };
        let zdroj = (y < vyska).then(|| body.get(y * sirka..y * sirka + sirka)).flatten();
        let Some(zdroj) = zdroj.filter(|z| z.len() == sirka) else {
            r.fill(0);
            continue;
        };
        r[..posun * bajtov].fill(0);
        r[(posun + sirka) * bajtov..].fill(0);
        let ciel = &mut r[posun * bajtov..(posun + sirka) * bajtov];
        if format == RGB565 {
            let riadok_prahov = &BAYER4[y & 3];
            for (i, (b, &z)) in ciel.chunks_exact_mut(2).zip(zdroj).enumerate() {
                let p = prah(riadok_prahov[(posun + i) & 3]);
                b.copy_from_slice(&bod_rgb565(z, p).to_le_bytes());
            }
        } else {
            for (b, &z) in ciel.chunks_exact_mut(4).zip(zdroj) {
                b.copy_from_slice(&z.to_le_bytes());
            }
        }
    }
}

/// **H145, záloha:** buffer šetriča sa naostro na rovinu nedostal (nanečisto prešiel) – plátno šetriča zväčšené
/// `n`-krát opakovaním bodov do buffra Domova (XRGB8888, `w × h`), v strede na šírku. Šetrič potom vyzerá ako na
/// menšej rovine (obvod obrazu by zväčšil podobne), len pamäť sa číta ako doteraz.
#[allow(clippy::too_many_arguments)]
pub fn prenes_zvacsene(
    body: &[u32],
    sirka: usize,
    vyska: usize,
    n: usize,
    pamat: &mut [u8],
    riadok: usize,
    w: usize,
    h: usize,
) {
    let n = n.max(1);
    let siroke = (sirka * n).min(w);
    let posun = (w - siroke) / 2;
    for y in 0..h {
        let zac = y * riadok;
        let Some(r) = pamat.get_mut(zac..zac + w * 4) else { return };
        let zy = y / n;
        if zy >= vyska || body.len() < (zy + 1) * sirka {
            r.fill(0);
            continue;
        }
        r[..posun * 4].fill(0);
        r[(posun + siroke) * 4..].fill(0);
        let zdroj = &body[zy * sirka..(zy + 1) * sirka];
        for (x, b) in r[posun * 4..(posun + siroke) * 4].chunks_exact_mut(4).enumerate() {
            b.copy_from_slice(&zdroj[x / n].to_le_bytes());
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Stav šetriča na obrazovke a riadky denníka
// ---------------------------------------------------------------------------------------------------------------

/// **H145:** ako sa šetrič skončil (riadok `SETRIC koniec … navrat=`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Navrat {
    /// rovina späť na buffer Domova bez ALLOW_MODESET
    BezModesetu,
    /// jadro rovinu bez ALLOW_MODESET neprijalo – s ním
    SModesetom,
    /// čierny obraz (rovina vypnutá alebo malý čierny buffer)
    Cierny,
    /// vypnutý obraz (CRTC vypnuté)
    Vypnuty,
    /// šetrič bol v buffri Domova (záloha alebo iný ovládač) – rovina sa nemenila
    TaIstaRovina,
    /// návrat roviny zlyhal (Domov ju vráti zapnutím obrazu so zmenou režimu)
    Chyba,
}

impl Navrat {
    pub fn slovo(self) -> &'static str {
        match self {
            Navrat::BezModesetu => "bez_modesetu",
            Navrat::SModesetom => "s_modesetom",
            Navrat::Cierny => "cierny",
            Navrat::Vypnuty => "vypnuty",
            Navrat::TaIstaRovina => "ta_ista_rovina",
            Navrat::Chyba => "chyba",
        }
    }
}

/// **H145:** ako sa šetrič skončil podľa výsledku `Kms::skry_setric` (`None` = chyba – buffer šetriča ostal na
/// rovine; `Some(Some(modeset))` = rovina sa vracala na buffer Domova; `Some(None)` = rovina šetrič už neukazovala)
/// a stavu obrazu po ňom: čierny a vypnutý obraz rovinu vymenili sami (`Kms::stav_obrazu`), pri zapnutom bol šetrič
/// v buffri Domova (záloha, iný ovládač) alebo sa menšia rovina ešte neukázala (album bez fotky).
pub fn navrat(skry: Option<Option<bool>>, stav: StavObrazu) -> Navrat {
    match (skry, stav) {
        (None, _) => Navrat::Chyba,
        (Some(Some(false)), _) => Navrat::BezModesetu,
        (Some(Some(true)), _) => Navrat::SModesetom,
        (Some(None), StavObrazu::Cierny) => Navrat::Cierny,
        (Some(None), StavObrazu::Vypnuty) => Navrat::Vypnuty,
        (Some(None), StavObrazu::Zapnuty) => Navrat::TaIstaRovina,
    }
}

/// **H145:** šetrič Domova na obrazovke – buffer šetriča, mierka kreslenia, dôvod zálohy a riadky denníka.
#[derive(Debug, Clone, PartialEq)]
pub struct RovinaSetrica {
    /// buffer šetriča na menšej rovine (pripravený nanečisto); `None` = šetrič v buffri Domova ako doteraz
    pub mensia: Option<Kreslenie>,
    /// buffer Domova (hlavná rovina)
    pub hlavna: Kreslenie,
    /// režim obrazu (body) a jeho obnova (Hz)
    pub rezim: (u32, u32),
    pub obnova: f64,
    /// mierka kreslenia šetriča
    pub mierka: f32,
    /// záloha: menšia rovina sa naostro nenastavila – plátno šetriča ide do buffra Domova zväčšené `nasobok`-krát
    pub zalozna: bool,
    pub nasobok: usize,
    /// menšia rovina je na obrazovke
    pub na_rovine: bool,
    /// dôvod zálohy (`-` = prvá voľba)
    pub dovod: String,
    /// riadok začiatku je už v denníku (zapíše sa pri prvom obraze šetriča – album čaká na fotku)
    pub ohlaseny: bool,
    pub od: std::time::Instant,
    /// **H225:** buffer v plnom rozlíšení obrazovky (šetrič Filmy – [`poradie_rovin_plnych`])
    pub plne: bool,
}

impl RovinaSetrica {
    /// Šetrič na buffri `mensia` (alebo `None` – v buffri Domova) pri Domove `hlavna` v mierke `mierka_domova`.
    pub fn nova(
        mensia: Option<Kreslenie>,
        hlavna: Kreslenie,
        rezim: (u32, u32),
        obnova: f64,
        mierka_domova: f32,
        dovod: String,
    ) -> RovinaSetrica {
        RovinaSetrica {
            mensia,
            hlavna,
            rezim,
            obnova,
            mierka: mensia.map_or(mierka_domova, |k| mierka(mierka_domova, hlavna.vyska, k)),
            zalozna: false,
            nasobok: 1,
            na_rovine: false,
            dovod,
            ohlaseny: false,
            od: std::time::Instant::now(),
            plne: false,
        }
    }

    /// Plátno šetriča ide na menšiu rovinu (nie do buffra Domova).
    pub fn na_mensej(&self) -> bool {
        self.mensia.is_some() && !self.zalozna
    }

    /// Menšia rovina sa naostro nenastavila – ďalej do buffra Domova zväčšené (mierka kreslenia ostáva – fotky
    /// albumu sú už zmenšené); `dovod` sa pridá k dôvodu zálohy.
    pub fn zaloha(&mut self, dovod: &str) {
        self.zalozna = true;
        if let Some(k) = self.mensia {
            self.nasobok = (self.hlavna.vyska / k.vyska.max(1)).max(1) as usize;
        }
        self.dovod = if self.dovod == "-" { dovod.to_string() } else { format!("{},{dovod}", self.dovod) };
    }

    /// Buffer, ktorý počas šetriča ukazuje rovina (menšia rovina, inak buffer Domova).
    pub fn na_obrazovke(&self) -> Kreslenie {
        match self.mensia {
            Some(k) if self.na_mensej() => k,
            _ => self.hlavna,
        }
    }

    /// `SETRIC zaciatok rovina=960x540:RG16 skalovanie=ano mbs=52 dovod_zaloha=- commit_ms=18` (záloha
    /// zväčšením navyše `kreslenie=960x540`).
    pub fn riadok_zaciatku(&self, commit_ms: Option<u64>) -> String {
        let mut t = format!(
            "SETRIC zaciatok {} dovod_zaloha={}",
            popis_roviny(self.na_obrazovke(), self.rezim, self.obnova),
            self.dovod
        );
        if let Some(k) = self.mensia.filter(|_| self.zalozna) {
            t += &format!(" kreslenie={}x{}", k.sirka, k.vyska);
        }
        if let Some(ms) = commit_ms {
            t += &format!(" commit_ms={ms}");
        }
        t
    }

    /// `SETRIC koniec rovina=1920x1080:XR24 skalovanie=nie mbs=415 setric=960x540:RG16 navrat=bez_modesetu
    /// navrat_ms=17 trvanie_min=14 dovod_zaloha=-` – rovina po šetriči (čierny: `rovina=cierna mbs=0`, vypnutý:
    /// `rovina=vypnuta mbs=0`, chyba: rovina šetriča ostáva).
    pub fn riadok_konca(&self, navrat: Navrat, navrat_ms: u64) -> String {
        let po = match navrat {
            Navrat::Cierny => "rovina=cierna mbs=0".to_string(),
            Navrat::Vypnuty => "rovina=vypnuta mbs=0".to_string(),
            Navrat::Chyba => popis_roviny(self.na_obrazovke(), self.rezim, self.obnova),
            _ => popis_roviny(self.hlavna, self.rezim, self.obnova),
        };
        format!(
            "SETRIC koniec {po} setric={} navrat={} navrat_ms={navrat_ms} trvanie_min={} dovod_zaloha={}",
            rozmer_formatu(self.na_obrazovke()),
            navrat.slovo(),
            self.od.elapsed().as_secs() / 60,
            self.dovod
        )
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::kms::XRGB8888;

    const FORMATY_MESON: [u32; 6] = [
        u32::from_le_bytes(*b"AR24"),
        u32::from_le_bytes(*b"AB24"),
        XRGB8888,
        u32::from_le_bytes(*b"XB24"),
        u32::from_le_bytes(*b"RG24"),
        RGB565,
    ];

    fn k(sirka: u32, vyska: u32, bitov: u32) -> Kreslenie {
        Kreslenie { sirka, vyska, bitov }
    }

    /// Výber buffra šetriča: 1080p na meson aj vc4 960 × 540 RGB565 → XRGB8888 → plné RGB565; neznámy ovládač
    /// a ovládač bez formátu = doteraz; 720p bez polovice; 21 : 9 a 4K Úsporná (5× zväčšenie meson).
    #[test]
    fn h145_vyber_formatu_a_rozmeru() {
        let fhd = (1920, 1080);
        let poradie = vec![k(960, 540, 16), k(960, 540, 32), k(1920, 1080, 16)];
        assert_eq!(poradie_rovin(Some("meson-drm"), &FORMATY_MESON, fhd, fhd), Ok(poradie.clone()));
        assert_eq!(poradie_rovin(Some("vc4-drm"), &[XRGB8888, RGB565], fhd, fhd), Ok(poradie));
        // radšej bezpečne: neznámy ovládač (aj neznámy názov) – šetrič ako doteraz
        assert_eq!(poradie_rovin(None, &FORMATY_MESON, fhd, fhd), Err("ovladac_neznamy"));
        assert_eq!(poradie_rovin(Some("vkms"), &FORMATY_MESON, fhd, fhd), Err("ovladac_neznamy"));
        // rovina bez RGB565 – len polovičné XRGB8888
        assert_eq!(poradie_rovin(Some("meson-drm"), &[XRGB8888], fhd, fhd), Ok(vec![k(960, 540, 32)]));
        assert_eq!(poradie_rovin(Some("meson-drm"), &[], fhd, fhd), Err("bez_formatu"));
        // 720p: písmo v polovici príliš hrubé – len RGB565 v plnom rozlíšení
        assert_eq!(
            poradie_rovin(Some("meson-drm"), &FORMATY_MESON, (1280, 720), (1280, 720)),
            Ok(vec![k(1280, 720, 16)])
        );
        // široký televízor 2560 × 1080 (H135) – 1280 × 540
        let w = (2560, 1080);
        assert_eq!(poradie_rovin(Some("meson-drm"), &FORMATY_MESON, w, w).unwrap()[0], k(1280, 540, 16));
        // 4K Úsporná (Domov 1920 × 1080 zväčšený na 3840 × 2160): 960 × 540 → 4× (meson dovolí najviac 5×)
        let uhd = (3840, 2160);
        assert_eq!(poradie_rovin(Some("meson-drm"), &FORMATY_MESON, fhd, uhd).unwrap()[0], k(960, 540, 16));
        // tok z pamäte: 52 < 104 < 207 < 415 MB/s pri 50 Hz
        let mbs: Vec<f64> = [k(960, 540, 16), k(960, 540, 32), k(1920, 1080, 16), k(1920, 1080, 32)]
            .map(|x| x.citanie_mb_s(50.0))
            .to_vec();
        assert_eq!(mbs.iter().map(|m| m.round() as u32).collect::<Vec<_>>(), vec![52, 104, 207, 415]);
    }

    /// Prvý kandidát prijatý nanečisto platí; odmietnuté idú do dôvodu zálohy; nič prijaté = doteraz.
    #[test]
    fn h145_vyber_podla_skusky_nanecisto() {
        let kandidati = || Ok(vec![k(960, 540, 16), k(960, 540, 32), k(1920, 1080, 16)]);
        let (v, d, o) = vyber(kandidati(), |_| Ok(()));
        assert_eq!((v, d.as_str(), o.len()), (Some(k(960, 540, 16)), "-", 0));
        let (v, d, o) =
            vyber(
                kandidati(),
                |x| if x.bitov == 16 && x.sirka == 960 { Err("EINVAL".into()) } else { Ok(()) },
            );
        assert_eq!((v, d.as_str()), (Some(k(960, 540, 32)), "960x540:RG16_odmietnuta"));
        assert_eq!(o, vec![(k(960, 540, 16), "EINVAL".to_string())]);
        let (v, d, _) = vyber(kandidati(), |_| Err("x".into()));
        assert_eq!(v, None);
        assert_eq!(d, "960x540:RG16_odmietnuta,960x540:XR24_odmietnuta,1920x1080:RG16_odmietnuta");
        let mut skusane = 0;
        let (v, d, _) = vyber(Err("ovladac_neznamy"), |_| {
            skusane += 1;
            Ok(())
        });
        assert_eq!((v, d.as_str(), skusane), (None, "ovladac_neznamy", 0), "bez kandidátov sa jadro nepýta");
    }

    /// **H225:** šetrič Filmy v plnom rozlíšení – 1080p 1920 × 1080 RGB565 (207 MB/s pri 50 Hz, polovica XRGB8888),
    /// mierka plátna 1 (pozadie bodom na bod); 4K (Úsporná aj Ostrá) – rozhodnutie A (H227): najviac 1920 × 1080
    /// (mierka plátna 1); neznámy ovládač – buffer Domova; bez RGB565 – buffer Domova.
    #[test]
    fn h225_rovina_filmov_v_plnom_rozliseni() {
        let fhd = (1920, 1080);
        let uhd = (3840, 2160);
        let p = poradie_rovin_plnych(Some("meson-drm"), &FORMATY_MESON, fhd, fhd).unwrap();
        assert_eq!(p, vec![k(1920, 1080, 16)]);
        assert_eq!(mierka(1.0, 1080, p[0]), 1.0);
        assert_eq!(k(1920, 1080, 16).citanie_mb_s(50.0).round(), 207.0);
        assert_eq!(k(1920, 1080, 32).citanie_mb_s(50.0).round(), 415.0);
        // rozhodnutie A (H227): pri 4K najviac 1920 × 1080 (zväčšený 2× ako Domov 4K Úsporná), mierka plátna 1
        let p = poradie_rovin_plnych(Some("meson-drm"), &FORMATY_MESON, fhd, uhd).unwrap();
        assert_eq!(p, vec![k(1920, 1080, 16)]);
        assert_eq!(mierka(1.0, 1080, p[0]), 1.0);
        // 4K Ostrá (Domov 3840 × 2160, mierka 2) – tiež 1920 × 1080, plátno v mierke 1
        let p = poradie_rovin_plnych(Some("vc4-drm"), &FORMATY_MESON, uhd, uhd).unwrap();
        assert_eq!(p, vec![k(1920, 1080, 16)]);
        assert_eq!(mierka(2.0, 2160, p[0]), 1.0);
        assert_eq!(poradie_rovin_plnych(Some("iny"), &FORMATY_MESON, fhd, fhd), Err("ovladac_neznamy"));
        assert_eq!(poradie_rovin_plnych(Some("meson-drm"), &[XRGB8888], fhd, fhd), Err("bez_formatu"));
    }

    /// **H225 – meranie (PC):** čas prenosu plátna šetriča do buffra – pred (960 × 540 RGB565) a po (1920 × 1080
    /// RGB565, pre porovnanie XRGB8888); spúšťa sa ručne (`--ignored --nocapture`).
    #[test]
    #[ignore]
    fn h225_meranie_prenosu() {
        let skus = |w: usize, h: usize, format: u32| {
            let body: Vec<u32> =
                (0..w * h).map(|i| (i as u32).wrapping_mul(2_654_435_761) & 0xFF_FFFF).collect();
            let b = if format == RGB565 { 2 } else { 4 };
            let mut pamat = vec![0u8; w * h * b];
            let t = std::time::Instant::now();
            for _ in 0..10 {
                prenes(&body, w, h, &mut pamat, w * b, w, h, format);
            }
            t.elapsed().as_secs_f64() * 100.0
        };
        println!("H225 prenos 960x540 RG16 {:.2} ms", skus(960, 540, RGB565));
        println!("H225 prenos 1920x1080 RG16 {:.2} ms", skus(1920, 1080, RGB565));
        println!("H225 prenos 1920x1080 XR24 {:.2} ms", skus(1920, 1080, XRGB8888));
    }

    /// Mierka a rozmer plátna šetriča: Domov 1080p (mierka 1) → 0,5 = 960 × 540; 4K Ostrá (mierka 2) → 1.
    #[test]
    fn h145_mierka_platna_setrica() {
        let m = mierka(1.0, 1080, k(960, 540, 16));
        assert_eq!(m, 0.5);
        assert_eq!(((1920.0 * m).round(), (1080.0 * m).round()), (960.0, 540.0));
        assert_eq!(mierka(2.0, 2160, k(1920, 1080, 16)), 1.0);
        assert_eq!(mierka(1.0, 1080, k(1920, 1080, 16)), 1.0, "plné RGB565 – mierka Domova");
    }

    /// Rozptýlenie: prahy v strede 16 dielov; biela a čierna presne; priemer štvorca 4 × 4 = farba plátna (±½ kroku
    /// / 16) pre každú hodnotu 0–255 v kanáloch 5 aj 6 bitov – obyčajné zaokrúhlenie robí schody (pásy).
    #[test]
    fn h145_rozptylenie_zachova_priemer() {
        let prahy: Vec<u32> = (0..16).map(prah).collect();
        assert_eq!((prahy[0], prahy[8], prahy[15]), (7, 135, 247));
        assert_eq!(bod_rgb565(0xFFFFFF, prah(15)), 0xFFFF);
        assert_eq!(bod_rgb565(0x000000, prah(0)), 0x0000);
        for (uroven, bitov) in [(31u32, 5), (63, 6)] {
            let mut najhorsie_r = 0.0f64;
            let mut najhorsie_z = 0.0f64;
            for v in 0..=255u32 {
                let ciel = f64::from(v) * f64::from(uroven) / 255.0;
                let priemer = (0..16).map(|b| f64::from(kanal(v, uroven, prah(b)))).sum::<f64>() / 16.0;
                najhorsie_r = najhorsie_r.max((priemer - ciel).abs());
                najhorsie_z = najhorsie_z.max((f64::from(kanal(v, uroven, PRAH_ZAOKRUHLENIA)) - ciel).abs());
            }
            assert!(najhorsie_r <= 1.0 / 32.0 + 1e-9, "{bitov} bitov: priemer rozptýlenia {najhorsie_r}");
            assert!(najhorsie_z > 0.45, "{bitov} bitov: zaokrúhlenie robí schody ({najhorsie_z})");
        }
        // ručný príklad: červená 4 → 4 · 31 / 255 = 0,486 úrovne – v štvorci 4 × 4 je úroveň 1 práve 8 bodov (B ≥ 8)
        let jednotky = (0..16).filter(|&b| kanal(4, 31, prah(b)) == 1).count();
        assert_eq!(jednotky, 8);
        assert_eq!(rgb565_na_farbu(0xFFFF), 0xFFFFFF);
        assert_eq!(rgb565_na_farbu(bod_rgb565(0x9A9EA6, PRAH_ZAOKRUHLENIA)), 0x9C9EA5, "tlmená sivá hodín");
    }

    /// Prenos plátna do buffra RGB565 v porovnaní s referenciou: plynulý prechod (fotka, pozadie albumu) – priemer
    /// každého štvorca 4 × 4 po rozšírení späť na 8 bitov sa líši od plátna o menej ako pri zaokrúhlení a nemá
    /// schody; pásy po bokoch (21 : 9) čierne; malý buffer s riadkom väčším ako šírka.
    #[test]
    fn h145_prenos_rgb565_proti_referencii() {
        // prechod 64 × 8: červená 0→63, zelená 0→126, modrá stála 37 (nie je presná v 5 bitoch)
        let (sw, sh) = (64usize, 8usize);
        let platno: Vec<u32> =
            (0..sw * sh).map(|i| ((i % sw) as u32) << 16 | (2 * (i % sw) as u32) << 8 | 37).collect();
        let (w, riadok) = (72usize, 160usize);
        let mut pamat = vec![0xAAu8; riadok * sh];
        prenes(&platno, sw, sh, &mut pamat, riadok, w, sh, RGB565);
        let bod = |x: usize, y: usize| {
            u16::from_le_bytes([pamat[y * riadok + 2 * x], pamat[y * riadok + 2 * x + 1]])
        };
        // pásy 4 + 4 body čierne, výplň riadku za šírkou buffra nedotknutá
        for y in 0..sh {
            for x in (0..4).chain(68..72) {
                assert_eq!(bod(x, y), 0, "pás ({x}, {y})");
            }
            assert_eq!(pamat[y * riadok + 2 * w], 0xAA);
        }
        // referencia: priemer kanála v štvorci 4 × 4 po rozšírení na 8 bitov – rozptýlenie (d) a obyčajné
        // zaokrúhlenie (z) proti plátnu (p); najväčšia odchýlka po kanáloch (červená, zelená, modrá)
        let kanal8 = |f: u32, s: u32| f64::from((f >> s) & 0xFF);
        let mut najviac_d = [0.0f64; 3];
        let mut najviac_z = [0.0f64; 3];
        for bx in 0..sw / 4 {
            for by in 0..sh / 4 {
                for (i, s) in [16u32, 8, 0].into_iter().enumerate() {
                    let (mut d, mut z, mut p) = (0.0, 0.0, 0.0);
                    for y in by * 4..by * 4 + 4 {
                        for x in bx * 4..bx * 4 + 4 {
                            let f = platno[y * sw + x];
                            p += kanal8(f, s);
                            d += kanal8(rgb565_na_farbu(bod(x + 4, y)), s);
                            z += kanal8(rgb565_na_farbu(bod_rgb565(f, PRAH_ZAOKRUHLENIA)), s);
                        }
                    }
                    najviac_d[i] = najviac_d[i].max((d - p).abs() / 16.0);
                    najviac_z[i] = najviac_z[i].max((z - p).abs() / 16.0);
                }
            }
        }
        for i in 0..3 {
            assert!(najviac_d[i] <= 2.0, "kanál {i}: rozptýlenie {najviac_d:?}");
        }
        // modrá 37: 5 bitov má po rozšírení 33 alebo 41 – zaokrúhlenie dá všade 33 (o 4 tmavšie, pás), rozptýlenie
        // v štvorci obe hodnoty s priemerom 37
        assert!(najviac_z[2] >= 3.5 && najviac_d[2] <= 0.5, "modrá: {najviac_z:?} {najviac_d:?}");
        let modre: std::collections::BTreeSet<u32> =
            (4..20).map(|x| rgb565_na_farbu(bod(x, 0)) & 0xFF).collect();
        assert_eq!(modre.into_iter().collect::<Vec<_>>(), vec![33, 41]);
        // XRGB8888 bez zmeny (záložný buffer 960 × 540 XR24)
        let mut p32 = vec![0u8; 4 * w * sh];
        prenes(&platno, sw, sh, &mut p32, 4 * w, w, sh, XRGB8888);
        assert_eq!(&p32[4 * 4..4 * 5], &platno[0].to_le_bytes());
        assert_eq!(&p32[(3 * w + 4 + 63) * 4..(3 * w + 4 + 64) * 4], &platno[3 * sw + 63].to_le_bytes());
    }

    /// Záloha zväčšením: každý bod plátna 2 × 2 v buffri Domova, v strede, okolie čierne.
    #[test]
    fn h145_zaloha_zvacsenim() {
        let platno = vec![0x112233, 0x445566, 0x778899, 0xAABBCC];
        let (w, h) = (6usize, 5usize);
        let mut pamat = vec![0xEEu8; 4 * w * h];
        prenes_zvacsene(&platno, 2, 2, 2, &mut pamat, 4 * w, w, h);
        let bod = |x: usize, y: usize| {
            u32::from_le_bytes(pamat[(y * w + x) * 4..(y * w + x) * 4 + 4].try_into().unwrap())
        };
        let ocakavane = [
            [0, 0x112233, 0x112233, 0x445566, 0x445566, 0],
            [0, 0x112233, 0x112233, 0x445566, 0x445566, 0],
            [0, 0x778899, 0x778899, 0xAABBCC, 0xAABBCC, 0],
            [0, 0x778899, 0x778899, 0xAABBCC, 0xAABBCC, 0],
            [0; 6],
        ];
        for (y, r) in ocakavane.iter().enumerate() {
            for (x, &f) in r.iter().enumerate() {
                assert_eq!(bod(x, y), f, "({x}, {y})");
            }
        }
    }

    /// Fotka albumu sa zmenší na plátno šetriča už pri načítaní (vlákno albumu, raz): 4000 × 3000 → 720 × 540,
    /// na výšku → 304 × 540; zmenšenie plošné v lineárnom svetle – šachovnica čiernej a bielej dá sivú 50 % svetla
    /// (sRGB ≈ 188), nie 128 (referencia: sRGB IEC 61966-2-1 pre 0,5 → 0,7354 · 255 = 187,5).
    #[test]
    fn h145_fotka_albumu_na_mensie_platno() {
        use crate::setric_album::{rozmer_na_obrazovku, zmensi_na_obrazovku};
        assert_eq!(rozmer_na_obrazovku(4000, 3000, 960, 540), (720, 540));
        assert_eq!(rozmer_na_obrazovku(1080, 1920, 960, 540), (304, 540));
        assert_eq!(rozmer_na_obrazovku(1920, 1080, 960, 540), (960, 540));
        let (w, h) = (1920usize, 1080usize);
        let body = (0..w * h).map(|i| if (i % w + i / w) % 2 == 0 { 0xFFFFFF } else { 0 }).collect();
        let p = zmensi_na_obrazovku(&orchidea_tv::s3::Plagat { body, w, h }, 960, 540);
        assert_eq!((p.w, p.h), (960, 540));
        for &b in p.body.iter().step_by(4099) {
            for s in [16u32, 8, 0] {
                let c = (b >> s) & 0xFF;
                assert!((186..=189).contains(&c), "kanál {s}: {c}");
            }
        }
    }

    /// Návrat do Domova: rovina späť bez zmeny režimu (alebo s ňou, keď ju jadro bez nej odmietne), čierny a vypnutý
    /// obraz rovinu vymenili sami, šetrič v buffri Domova – tá istá rovina, chyba – rovina šetriča ostala.
    #[test]
    fn h145_navrat_do_domova() {
        use StavObrazu::*;
        assert_eq!(navrat(Some(Some(false)), Zapnuty), Navrat::BezModesetu);
        assert_eq!(navrat(Some(Some(true)), Zapnuty), Navrat::SModesetom);
        assert_eq!(navrat(Some(None), Cierny), Navrat::Cierny);
        assert_eq!(navrat(Some(None), Vypnuty), Navrat::Vypnuty);
        assert_eq!(navrat(Some(None), Zapnuty), Navrat::TaIstaRovina);
        assert_eq!(navrat(None, Zapnuty), Navrat::Chyba);
        let r = RovinaSetrica::nova(
            Some(k(960, 540, 16)),
            k(1920, 1080, 32),
            (1920, 1080),
            50.0,
            1.0,
            "-".into(),
        );
        assert!(
            r.riadok_konca(Navrat::Chyba, 5).starts_with("SETRIC koniec rovina=960x540:RG16 skalovanie=ano")
        );
        assert!(
            r.riadok_konca(Navrat::Vypnuty, 5)
                .contains("rovina=vypnuta mbs=0 setric=960x540:RG16 navrat=vypnuty")
        );
        assert!(r.riadok_konca(Navrat::SModesetom, 5).contains("navrat=s_modesetom"));
    }

    /// Riadky denníka: začiatok na menšej rovine, záloha zväčšením, šetrič ako doteraz, koniec návratom a čiernym.
    #[test]
    fn h145_riadky_dennika() {
        let fhd = (1920, 1080);
        let hlavna = k(1920, 1080, 32);
        let mut r = RovinaSetrica::nova(Some(k(960, 540, 16)), hlavna, fhd, 50.0, 1.0, "-".into());
        assert_eq!(r.mierka, 0.5);
        assert!(r.na_mensej());
        assert_eq!(
            r.riadok_zaciatku(Some(18)),
            "SETRIC zaciatok rovina=960x540:RG16 skalovanie=ano mbs=52 dovod_zaloha=- commit_ms=18"
        );
        let koniec = r.riadok_konca(Navrat::BezModesetu, 17);
        assert_eq!(
            koniec,
            "SETRIC koniec rovina=1920x1080:XR24 skalovanie=nie mbs=415 setric=960x540:RG16 navrat=bez_modesetu \
             navrat_ms=17 trvanie_min=0 dovod_zaloha=-"
        );
        assert!(
            r.riadok_konca(Navrat::Cierny, 3)
                .starts_with("SETRIC koniec rovina=cierna mbs=0 setric=960x540:RG16")
        );
        // záloha: naostro odmietnutá – zväčšenie 2× do buffra Domova, mierka ostáva 0,5
        r.zaloha("naostro_odmietnuta");
        assert_eq!((r.zalozna, r.nasobok, r.mierka, r.na_mensej()), (true, 2, 0.5, false));
        assert_eq!(
            r.riadok_zaciatku(None),
            "SETRIC zaciatok rovina=1920x1080:XR24 skalovanie=nie mbs=415 dovod_zaloha=naostro_odmietnuta \
             kreslenie=960x540"
        );
        // iný ovládač – šetrič ako doteraz
        let d = RovinaSetrica::nova(None, hlavna, fhd, 50.0, 1.0, "ovladac_neznamy".into());
        assert_eq!(d.mierka, 1.0);
        assert_eq!(
            d.riadok_zaciatku(None),
            "SETRIC zaciatok rovina=1920x1080:XR24 skalovanie=nie mbs=415 dovod_zaloha=ovladac_neznamy"
        );
        assert!(
            d.riadok_konca(Navrat::TaIstaRovina, 0).contains("setric=1920x1080:XR24 navrat=ta_ista_rovina")
        );
    }
}
