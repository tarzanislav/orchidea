//! **LÝRA – okno merača** (H433, krok L6; návrh `docs/lyra-ladenie-merac-vizualizer.md`, časť 4): ladenie zdroja
//! a po prevode na 432 Hz s ručičkou na stupnici 428 – 452 Hz, spektrum v 19 pásmach po pol oktáve s bodkami
//! maxima, hlasitosť **S** (ITU-R BS.1770, EBU R 128) so značkou cieľa, integrovaná **I**, skutočná špička
//! a zisk vyrovnania. Údaje počíta `lyra-ladenie` (hostiteľ ich sem prenesie v [`UdajeMeraca`]); tu je len model
//! a kreslenie.
//!
//! - **Chladný a pokojný obraz:** stmavené pozadie ako pri hudbe, tlmené farby, nič nebliká; špička nad −1 dBTP má
//!   stálu výraznú farbu z témy (nie blikanie). Hostiteľ obnovuje čísla najviac 5× za sekundu (návrh 4.4).
//! - Merač je **voliteľný** – pri rádiu je predvolený zhasnutý obraz; **OK** prepína pohľady dokola
//!   ([`super::vizualizer::PohladZvuku`]), **Späť** zavrie.
//! - Čísla v češtine a slovenčine s desatinnou čiarkou, v angličtine s bodkou; mínus ako pomlčka „–“ (písmo
//!   STONKA nemá znak U+2212).

use crate::kreslenie::Vzhlad;
use crate::s3::detail::skrat;
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use orchidea_pismo::{DOLE, Farba, HORE, zmiesaj};
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{Rez, StupnicaTv};
use orchidea_vzhlad::prvky_tv::rozstup_riadkov;

const H: f32 = 1080.0;

/// Stupnica ručičky ladenia (Hz).
pub const STUPNICA_HZ: (f64, f64) = (428.0, 452.0);
/// Značky na stupnici: 432 · 435 (francúzska norma 1859) · 440 (ISO 16) · 442 · 443 (orchestre).
pub const ZNACKY_HZ: [f64; 5] = [432.0, 435.0, 440.0, 442.0, 443.0];
/// Počet pásiem spektra (pol oktávy 31,5 Hz – 16 kHz, IEC 61260).
pub const PASIEM: usize = 19;
/// Spodok stĺpcov spektra v okne (dB).
pub const DNO_DB: f32 = -60.0;
/// Špička, nad ktorou má číslo výraznú farbu (dBTP).
pub const VAROVANIE_DBTP: f64 = -1.0;
/// Stupnica „EBU +9“ okolo cieľa: −18 až +9 LU (EBU Tech 3341).
pub const ROZSAH_LU: (f64, f64) = (-18.0, 9.0);
/// Najväčšia výška spektra v okne (body návrhu 1080).
const NAJVYSSIE_SPEKTRUM: f32 = 280.0;
/// Popisy pásiem pod spektrom: (index pásma, text).
const POPISY_PASIEM: [(usize, &str); 5] = [(2, "63"), (6, "250"), (10, "1k"), (14, "4k"), (18, "16k")];

/// Ako istý je údaj ladenia (ako `lyra_ladenie::Istota`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IstotaLadenia {
    /// oba odhady sa zhodujú – číslo
    Presne,
    /// len kruhový priemer – „≈ číslo“
    Priblizne,
    /// bicie, reč, hudba mimo mriežky poltónov – bez čísla
    Neurcene,
}

/// Údaje merača (hostiteľ ich berie z `lyra-ladenie`; `None` = ešte sa meria).
#[derive(Clone, Debug, PartialEq)]
pub struct UdajeMeraca {
    /// ladenie zdroja (a¹ v Hz) a istota
    pub zdroj: Option<(f64, IstotaLadenia)>,
    /// je zapnuté preladenie na 432 Hz
    pub preladenie: bool,
    /// ladenie zmerané na výstupe (samokontrola prevodu)
    pub vystup_hz: Option<f64>,
    /// krátkodobá hlasitosť S (LUFS)
    pub hlasitost_s: Option<f64>,
    /// integrovaná hlasitosť I od začiatku skladby (LUFS)
    pub hlasitost_i: Option<f64>,
    /// skutočná špička (dBTP)
    pub spicka_dbtp: Option<f64>,
    /// koľko ubralo alebo pridalo vyrovnanie hlasitosti (dB)
    pub zisk_db: Option<f64>,
    /// cieľ vyrovnania (LUFS)
    pub ciel_lufs: f64,
    /// hladiny pásiem (dB)
    pub pasma_db: [f32; PASIEM],
    /// bodky maxima (dB)
    pub bodky_db: [f32; PASIEM],
}

impl Default for UdajeMeraca {
    fn default() -> Self {
        UdajeMeraca {
            zdroj: None,
            preladenie: false,
            vystup_hz: None,
            hlasitost_s: None,
            hlasitost_i: None,
            spicka_dbtp: None,
            zisk_db: None,
            ciel_lufs: -18.0,
            pasma_db: [DNO_DB; PASIEM],
            bodky_db: [DNO_DB; PASIEM],
        }
    }
}

/// Čo urobí kláves v okne merača.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrikazMeraca {
    /// ďalší pohľad dokola (merač → stĺpce → krivka → zhasnuté)
    DalsiPohlad,
    Zavriet,
}

/// Číslo na obrazovku: `desatinne` miest, čiarka v cs/sk, bodka v en, mínus „–“ (záporná nula bez znamienka).
pub fn cislo(x: f64, desatinne: usize, j: Jazyk) -> String {
    let s = format!("{:.*}", desatinne, x.abs());
    let s = if j == Jazyk::En { s } else { s.replace('.', ",") };
    if x < 0.0 && s.chars().any(|c| matches!(c, '1'..='9')) { format!("–{s}") } else { s }
}

/// Okno merača.
#[derive(Clone, Debug)]
pub struct OknoMeraca {
    stupnica: StupnicaTv,
    nazov: String,
    kodek: String,
    udaje: UdajeMeraca,
}

impl OknoMeraca {
    /// Okno pre stanicu alebo skladbu `nazov` (napr. ICY titul) a údaj o prúde `kodek` („AAC 160 kb/s“).
    pub fn nove(st: StupnicaTv, nazov: &str, kodek: &str) -> OknoMeraca {
        OknoMeraca {
            stupnica: st,
            nazov: nazov.to_string(),
            kodek: kodek.to_string(),
            udaje: UdajeMeraca::default(),
        }
    }

    pub fn udaje(&self) -> &UdajeMeraca {
        &self.udaje
    }

    /// Nové údaje; vráti, či sa obraz zmenil.
    pub fn nastav_udaje(&mut self, u: UdajeMeraca) -> bool {
        let zmena = self.udaje != u;
        self.udaje = u;
        zmena
    }

    /// Nová skladba alebo stanica; vráti, či sa zmenila.
    pub fn nastav_skladbu(&mut self, nazov: &str, kodek: &str) -> bool {
        let zmena = self.nazov != nazov || self.kodek != kodek;
        self.nazov = nazov.to_string();
        self.kodek = kodek.to_string();
        zmena
    }

    pub fn kluc(&self, k: Kluc) -> Option<PrikazMeraca> {
        match k {
            Kluc::Ok => Some(PrikazMeraca::DalsiPohlad),
            Kluc::Spat => Some(PrikazMeraca::Zavriet),
            _ => None,
        }
    }

    /// Riadok ladenia po častiach (zdroj a po prevode) – ak sa nezmestia do jedného riadku, kreslia sa pod sebou.
    pub fn texty_ladenia(&self, j: Jazyk) -> Vec<String> {
        let u = &self.udaje;
        let hz = |f: f64| cislo(f, 1, j);
        let mut v = vec![match u.zdroj {
            None => texty::text(j, "lyra.merac.ladenie_meria").to_string(),
            Some((_, IstotaLadenia::Neurcene)) => texty::text(j, "lyra.merac.ladenie_neurcene").to_string(),
            Some((f, IstotaLadenia::Priblizne)) => {
                texty::text(j, "lyra.merac.ladenie_priblizne").replace("{hz}", &hz(f))
            }
            Some((f, IstotaLadenia::Presne)) => texty::text(j, "lyra.merac.ladenie").replace("{hz}", &hz(f)),
        }];
        if u.preladenie {
            // druhé číslo je zmerané na výstupe; kým nie je, cieľ prevodu
            let f = u.vystup_hz.unwrap_or(432.0);
            v.push(texty::text(j, "lyra.merac.po_prevode").replace("{hz}", &hz(f)));
        }
        v
    }

    /// Riadok hlasitosti S.
    pub fn text_hlasitosti(&self, j: Jazyk) -> String {
        match self.udaje.hlasitost_s {
            Some(s) => texty::text(j, "lyra.merac.hlasitost").replace("{lufs}", &cislo(s, 1, j)),
            None => texty::text(j, "lyra.merac.hlasitost_meria").to_string(),
        }
    }

    /// Čísla pod stĺpcom hlasitosti: I, špička, zisk (len známe).
    pub fn texty_cisel(&self, j: Jazyk) -> Vec<String> {
        let u = &self.udaje;
        let mut v = Vec::new();
        if let Some(i) = u.hlasitost_i {
            v.push(texty::text(j, "lyra.merac.integrovana").replace("{lufs}", &cislo(i, 1, j)));
        }
        if let Some(p) = u.spicka_dbtp {
            v.push(texty::text(j, "lyra.merac.spicka").replace("{db}", &cislo(p, 1, j)));
        }
        if let Some(z) = u.zisk_db {
            v.push(texty::text(j, "lyra.merac.zisk").replace("{db}", &cislo(z, 1, j)));
        }
        v
    }

    /// Nakreslí okno v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let w_plochy = st.sirka_plochy;
        let pozadie = zmiesaj(0x000000, t.okolie, 110);
        let mut k = Kreslic::novy(w_plochy, H, mierka, pozadie);
        let text = zmiesaj(pozadie, 0xFFFFFF, 215);
        let druhy = zmiesaj(pozadie, 0xFFFFFF, 150);
        let akcent = zmiesaj(pozadie, t.akcent_v_texte, 230);
        let tlmeny = zmiesaj(pozadie, t.akcent_v_texte, 150);
        let stopa = zmiesaj(pozadie, 0xFFFFFF, 40);
        let x = st.okraj_x();
        let sirka = w_plochy - 2.0 * x;
        let vyska = |rez: Rez| rozstup_riadkov(rez);
        let zakladna = |y: f32, rez: Rez| y + HORE * rez.velkost;
        // dole: nápoveda
        let z_napovedy = H - st.okraj_y() + DOLE * st.popis.velkost;
        let napoveda = skrat(&k, texty::text(j, "lyra.napoveda.merac"), sirka, st.popis);
        k.text_v_strede(&napoveda, x, sirka, z_napovedy, st.popis, druhy);
        let dole = z_napovedy - HORE * st.popis.velkost - r(24.0);
        // 1. názov a prúd
        let mut y = st.okraj_y();
        let kodek = skrat(&k, self.kodek.trim(), sirka / 3.0, st.popis);
        let w_kodeku = if kodek.is_empty() { 0.0 } else { k.sirka(&kodek, st.popis) + r(32.0) };
        let nazov = skrat(&k, self.nazov.trim(), sirka - w_kodeku, st.text);
        k.text(&nazov, x, zakladna(y, st.text), st.text, text);
        if !kodek.is_empty() {
            k.text_vpravo(&kodek, x + sirka, zakladna(y, st.text), st.popis, druhy);
        }
        y += vyska(st.text) + r(24.0);
        // 2. ladenie (jeden riadok, inak pod sebou) a znak 432
        let casti = self.texty_ladenia(j);
        let znak = "432";
        let w_znaku = k.sirka(znak, st.popis) + r(24.0);
        let vyhrada = if self.udaje.preladenie { w_znaku + r(24.0) } else { 0.0 };
        let spolu = casti.join(", ");
        let riadky = if k.sirka(&spolu, st.text) <= sirka - vyhrada { vec![spolu] } else { casti };
        for (i, riadok) in riadky.iter().enumerate() {
            let zost = if i == 0 { sirka - vyhrada } else { sirka };
            let s = skrat(&k, riadok, zost, st.text);
            k.text(&s, x, zakladna(y, st.text), st.text, text);
            if i == 0 && self.udaje.preladenie {
                // znak zapnutého prevodu: rámik s textom vpravo od riadku
                let w_riadku = k.sirka(&s, st.text);
                let xz = x + w_riadku + r(24.0);
                let hz = vyska(st.popis);
                let yz = y + (vyska(st.text) - hz) / 2.0;
                k.ram(xz, yz, w_znaku, hz, r(8.0), r(2.0), akcent);
                k.text_v_strede(znak, xz, w_znaku, zakladna(yz, st.popis), st.popis, akcent);
            }
            y += vyska(st.text);
        }
        y += r(16.0);
        // 3. stupnica 428 – 452 Hz s ručičkou
        let (od, po) = STUPNICA_HZ;
        let x_hz = |f: f64| x + ((f.clamp(od, po) - od) / (po - od)) as f32 * sirka;
        let v_rucicky = r(20.0);
        let y_ciary = y + v_rucicky + r(6.0);
        if let Some((f, istota)) = self.udaje.zdroj
            && istota != IstotaLadenia::Neurcene
        {
            let xr = x_hz(f);
            let farba = if istota == IstotaLadenia::Presne { text } else { druhy };
            k.mnohouholnik(&[(xr - r(12.0), y), (xr + r(12.0), y), (xr, y + v_rucicky)], farba);
        }
        if self.udaje.preladenie
            && let Some(f) = self.udaje.vystup_hz
        {
            // malá značka zmeraného výstupu pod čiarou
            let xv = x_hz(f);
            k.mnohouholnik(
                &[(xv, y_ciary + r(4.0)), (xv - r(8.0), y_ciary + r(16.0)), (xv + r(8.0), y_ciary + r(16.0))],
                akcent,
            );
        }
        k.obdlznik(x, y_ciary - r(1.0), sirka, r(2.0), 0.0, druhy);
        let mut f = od;
        while f <= po + 1e-9 {
            let dlha = ZNACKY_HZ.contains(&f) || f == od || f == po;
            let h = if dlha { r(16.0) } else { r(8.0) };
            k.obdlznik(x_hz(f) - r(1.0), y_ciary, r(2.0), h, 0.0, if dlha { druhy } else { stopa });
            f += 1.0;
        }
        // popisy značiek – len tie, ktoré sa neprekryjú s predošlým (442 a 443 sú blízko)
        let z_popisu = zakladna(y_ciary + r(22.0), st.popis);
        let mut koniec = f32::MIN;
        let mut popisy: Vec<f64> = vec![od];
        popisy.extend(ZNACKY_HZ);
        popisy.push(po);
        for (i, &f) in popisy.iter().enumerate() {
            let s = cislo(f, 0, j);
            let w = k.sirka(&s, st.popis);
            let xs = (x_hz(f) - w / 2.0).clamp(x, x + sirka - w);
            let posledny = i + 1 == popisy.len();
            // posledný (452) má prednosť pred blízkou značkou: tá sa vynechá, ak by sa s ním prekryla
            let pred_poslednym = !posledny && {
                let w_p = k.sirka(&cislo(po, 0, j), st.popis);
                xs + w + r(12.0) > x + sirka - w_p
            };
            if xs >= koniec && !pred_poslednym {
                k.text(&s, xs, z_popisu, st.popis, druhy);
                koniec = xs + w + r(12.0);
            }
        }
        y = y_ciary + r(22.0) + vyska(st.popis) + r(32.0);
        // 5. hlasitosť (zdola nahor: čísla, stĺpec, riadok S) – spektrum dostane zvyšok
        let cisla = self.texty_cisel(j);
        // čísla po riadkoch (časti oddelené „ · “; čo sa nezmestí, ide na ďalší riadok)
        let mut riadky_cisel: Vec<Vec<String>> = Vec::new();
        for c in &cisla {
            match riadky_cisel.last_mut() {
                Some(p) if k.sirka(&format!("{} · {c}", p.join(" · ")), st.popis) <= sirka => {
                    p.push(c.clone())
                }
                _ => riadky_cisel.push(vec![c.clone()]),
            }
        }
        let v_stlpca = r(20.0);
        let v_hlasitosti =
            vyska(st.text) + r(12.0) + v_stlpca + r(12.0) + riadky_cisel.len() as f32 * vyska(st.popis);
        let y_hlasitosti = dole - v_hlasitosti;
        // 4. spektrum
        let v_popisov = vyska(st.popis) + r(8.0);
        // najviac NAJVYSSIE_SPEKTRUM bodov (stĺpce menej než štvrtina plochy, pokojný obraz), v strede voľnej výšky
        let volne = y_hlasitosti - r(32.0) - y;
        let v_spektra = volne.min(r(NAJVYSSIE_SPEKTRUM));
        let y = y + (volne - v_spektra) / 2.0;
        let s_popismi = v_spektra - v_popisov >= r(80.0);
        let v_stlpcov = if s_popismi { v_spektra - v_popisov } else { v_spektra };
        if v_stlpcov >= r(24.0) {
            let krok = sirka / PASIEM as f32;
            let w_st = krok * 0.6;
            let dno = y + v_stlpcov;
            let vyska_db = |db: f32| ((db - DNO_DB) / -DNO_DB).clamp(0.0, 1.0) * v_stlpcov;
            for i in 0..PASIEM {
                let xs = x + i as f32 * krok + (krok - w_st) / 2.0;
                k.obdlznik(xs, dno - r(2.0), w_st, r(2.0), 0.0, stopa);
                let h = vyska_db(self.udaje.pasma_db[i]);
                if h > 0.5 {
                    k.obdlznik(xs, dno - h, w_st, h, 0.0, tlmeny);
                }
                let hb = vyska_db(self.udaje.bodky_db[i]);
                if hb > 0.5 {
                    k.obdlznik(xs, dno - hb, w_st, r(4.0).min(hb), 0.0, druhy);
                }
            }
            if s_popismi {
                let z = zakladna(dno + r(8.0), st.popis);
                let mut koniec = f32::MIN;
                for (i, s) in POPISY_PASIEM {
                    let w = k.sirka(s, st.popis);
                    let xs = (x + (i as f32 + 0.5) * krok - w / 2.0).clamp(x, x + sirka - w);
                    if xs >= koniec {
                        k.text(s, xs, z, st.popis, druhy);
                        koniec = xs + w + r(12.0);
                    }
                }
            }
        }
        // 5. hlasitosť
        let mut y = y_hlasitosti;
        let s = skrat(&k, &self.text_hlasitosti(j), sirka, st.text);
        k.text(&s, x, zakladna(y, st.text), st.text, text);
        y += vyska(st.text) + r(12.0);
        let ciel = self.udaje.ciel_lufs;
        let (lo, hi) = (ciel + ROZSAH_LU.0, ciel + ROZSAH_LU.1);
        let x_lufs = |l: f64| x + ((l.clamp(lo, hi) - lo) / (hi - lo)) as f32 * sirka;
        k.obdlznik(x, y, sirka, v_stlpca, r(4.0), stopa);
        if let Some(s) = self.udaje.hlasitost_s {
            let w = x_lufs(s) - x;
            if w > 0.5 {
                k.obdlznik(x, y, w, v_stlpca, r(4.0), tlmeny);
            }
        }
        // značka cieľa
        let xc = x_lufs(ciel);
        k.obdlznik(xc - r(2.0), y - r(6.0), r(4.0), v_stlpca + r(12.0), 0.0, text);
        y += v_stlpca + r(12.0);
        // čísla; špička nad −1 dBTP má stálu výraznú farbu (nebliká)
        let varovanie = self.udaje.spicka_dbtp.is_some_and(|p| p > VAROVANIE_DBTP);
        let text_spicky = self
            .udaje
            .spicka_dbtp
            .map(|p| texty::text(j, "lyra.merac.spicka").replace("{db}", &cislo(p, 1, j)));
        let farba_spicky = vyrazna(pozadie, t.chyba);
        for riadok in &riadky_cisel {
            let z = zakladna(y, st.popis);
            let mut xc = x;
            for (i, cast) in riadok.iter().enumerate() {
                if i > 0 {
                    // oddeľovač ako samostatný znak s medzerami okolo (merané rámiky sa nedotýkajú)
                    let medzera = k.sirka(" ", st.popis);
                    xc = k.text("·", xc + medzera, z, st.popis, druhy) + medzera;
                }
                let farba = if varovanie && text_spicky.as_deref() == Some(cast.as_str()) {
                    farba_spicky
                } else {
                    druhy
                };
                let s = skrat(&k, cast, x + sirka - xc, st.popis);
                xc = k.text(&s, xc, z, st.popis, farba);
            }
            y += vyska(st.popis);
        }
        k
    }
}

/// Výrazná farba varovania na stmavenom pozadí (svetlejšia, aby mala kontrast ako bežný text).
fn vyrazna(pozadie: Farba, chyba: Farba) -> Farba {
    zmiesaj(zmiesaj(pozadie, chyba, 255), 0xFFFFFF, 90)
}
