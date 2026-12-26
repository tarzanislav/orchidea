//! Medzery podľa tvaru písmen (kerning) – úprava medzery medzi dvoma znakmi vypočítaná z ťahov, bez ručnej
//! tabuľky. Návrh: projekt TV PROGRAM (Večernica), H461.
//!
//! Medzi znakmi `a` a `b` sa v každom vodorovnom riadku (po 0,05 výšky veľkého písmena) zmeria biela plocha:
//! od pravého okraja ťahov `a` po koniec jeho šírky, rozostup 0,14 a od začiatku `b` po jeho ľavý okraj ťahov.
//! Priemer v pásme písmen (malé po výšku malého písmena, veľké po výšku veľkého) nad 0,19 sa z 60 % uberie,
//! najviac 0,12 – dvojice s veľkou dierou (To, Va, ry, ľa) sa priblížia, rovné ťahy (nn, HH) ostanú. Najbližšie
//! ťahy (aj o dva riadky vyššie a nižšie, nech sa šikmé ťahy nedotknú) ostanú od seba aspoň 0,115.
//! Číslice, medzery a znaky bez ťahov sa nehýbu.

use crate::{Pismo, Znak};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::Mutex;

/// Počet vodorovných riadkov (po 0,05 výšky) na meranie okrajov znaku od −0,3 po 1,05.
const RIADKOV: usize = 27;

/// Pamäť dvojíc: kľúč (a << 32 | b) → úprava medzery. Rýchle miešanie kľúča namiesto štandardného SipHash –
/// dvojica sa hľadá pri každom znaku meraného aj kresleného textu (kľúče nie sú zvonka, odolnosť netreba).
pub(crate) type PamatDvojic = HashMap<u64, f32, BuildHasherDefault<MiesanieKluca>>;

/// Miešanie 64-bitového kľúča násobením nepárnou konštantou (zlatý rez · 2^64) – horné bity závisia od všetkých.
#[derive(Default)]
pub(crate) struct MiesanieKluca(u64);

impl Hasher for MiesanieKluca {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bajty: &[u8]) {
        for &b in bajty {
            self.write_u64(u64::from(b));
        }
    }
    fn write_u64(&mut self, x: u64) {
        self.0 = (self.0 ^ x).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29);
    }
}

/// Najviac dvojíc v pamäti; potom sa pamäť vyprázdni (poistka pri veľmi pestrom texte – inak sa nezmenší).
const NAJVIAC_DVOJIC: usize = 1 << 16;

/// Spoločná pamäť dvojíc celého procesu. Tvary STONKY sú pevné (jediné písmo, `Pismo::stonka`), takže dvojica
/// má v každej inštancii rovnakú hodnotu – nový `Kreslic` (nové písmo pri každom prekreslení oznamu, zadania …)
/// tak dvojice nepočíta znova, len ich raz prevezme. Zámok sa berie len pri prvom výskyte dvojice v inštancii.
static SPOLOCNE: Mutex<Option<Spolocne>> = Mutex::new(None);

/// Ľavý a pravý okraj ťahov znaku v každom riadku.
type Okraje = ([f32; RIADKOV], [f32; RIADKOV]);

#[derive(Default)]
struct Spolocne {
    dvojice: PamatDvojic,
    /// okraje znakov (každý znak sa zmeria raz, hoci je v mnohých dvojiciach)
    okraje: HashMap<char, Okraje>,
}

impl Pismo {
    /// Úprava medzery medzi znakom `a` a nasledujúcim znakom `b` (v jednotkách výšky veľkého písmena, 0 alebo
    /// záporná, najviac −0,12). Bez nasledujúceho znaku, pri číslici, medzere alebo znaku bez ťahov 0.
    pub fn dvojica(&self, a: char, b: Option<char>) -> f32 {
        let Some(b) = b else { return 0.0 };
        if a.is_ascii_digit() || b.is_ascii_digit() || a.is_whitespace() || b.is_whitespace() {
            return 0.0;
        }
        let kluc = (a as u64) << 32 | b as u64;
        if let Some(&d) = self.dvojice.borrow().get(&kluc) {
            return d;
        }
        // okraje sa počítajú až pri prvom výskyte dvojice v procese – vytvorenie písma sa nespomalí
        let d = {
            let mut spolocne = SPOLOCNE.lock().unwrap_or_else(|e| e.into_inner());
            let spolocne = spolocne.get_or_insert_with(Spolocne::default);
            match spolocne.dvojice.get(&kluc) {
                Some(&d) => d,
                None => {
                    let mut okraje_znaku =
                        |c: char| *spolocne.okraje.entry(c).or_insert_with(|| okraje(self.znak(c)));
                    let (l, p) = (okraje_znaku(a), okraje_znaku(b));
                    let d = spocitaj_dvojicu(&l, &p, self.znak(a).sirka, a, b);
                    vloz(&mut spolocne.dvojice, kluc, d);
                    d
                }
            }
        };
        vloz(&mut self.dvojice.borrow_mut(), kluc, d);
        d
    }

    /// Posun pera za znakom `c` v texte, keď za ním nasleduje `dalsi`: [`Pismo::posun`] + [`Pismo::dvojica`].
    /// Každé kreslenie a meranie textu po znakoch musí použiť tento posun, inak nesedí nameraná a nakreslená šírka.
    pub fn posun_v_texte(&self, c: char, dalsi: Option<char>, velkost: f32, hrubka: f32) -> f32 {
        self.posun(c, velkost, hrubka) + self.dvojica(c, dalsi) * velkost
    }

    /// Počet dvojíc v pamäti (na skúšky a meranie).
    pub fn dvojic_v_pamati(&self) -> usize {
        self.dvojice.borrow().len()
    }
}

fn vloz(pamat: &mut PamatDvojic, kluc: u64, d: f32) {
    if pamat.len() >= NAJVIAC_DVOJIC {
        pamat.clear();
    }
    pamat.insert(kluc, d);
}

/// Úprava medzery z okrajov ľavého znaku `l` (šírka `sirka`) a pravého `p`.
fn spocitaj_dvojicu(l: &Okraje, p: &Okraje, sirka: f32, a: char, b: char) -> f32 {
    // znak bez ťahov (napr. nezlomiteľná medzera) – nič sa nepribližuje
    if l.1.iter().all(|&x| x < -8.0) || p.0.iter().all(|&x| x > 8.0) {
        return 0.0;
    }
    let (mut s, mut n, mut naj) = (0.0f32, 0.0f32, f32::MAX);
    let male = |c: char| !c.is_uppercase() && !"bdfhklťďľĺłß".contains(c);
    let po = if male(a) || male(b) { 0.75 } else { 1.05 };
    for i in 0..RIADKOV {
        let y = -0.3 + i as f32 * 0.05;
        for lavy in &p.0[i.saturating_sub(2)..(i + 3).min(RIADKOV)] {
            naj = naj.min(sirka - l.1[i] + 0.14 + lavy);
        }
        if (-0.01..po).contains(&y) {
            s += (sirka - l.1[i]).min(0.16) + 0.14 + p.0[i].min(0.16);
            n += 1.0;
        }
    }
    let biela = s / n;
    -((biela - 0.19) * 0.6).clamp(0.0, 0.12).min((naj - 0.115).max(0.0))
}

/// Ľavý a pravý okraj ťahov znaku v každom riadku (bez hrúbky pera); prázdny riadok = ďaleko (9 / −9).
fn okraje(z: &Znak) -> Okraje {
    let (mut l, mut p) = ([9.0f32; RIADKOV], [-9.0f32; RIADKOV]);
    for t in &z.tahy {
        for w in t.windows(2) {
            for k in 0..=20 {
                let u = k as f32 / 20.0;
                let (x, y) = (w[0][0] + (w[1][0] - w[0][0]) * u, w[0][1] + (w[1][1] - w[0][1]) * u);
                let i = ((y + 0.3) / 0.05 + 0.5).floor();
                if (0.0..RIADKOV as f32).contains(&i) {
                    l[i as usize] = l[i as usize].min(x);
                    p[i as usize] = p[i as usize].max(x);
                }
            }
        }
    }
    (l, p)
}
