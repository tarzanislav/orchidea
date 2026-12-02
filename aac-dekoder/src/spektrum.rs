//! **Nástroje spektra AAC** (D4b-2, vzorcové časti): inverzná kvantizácia so škálovacími faktormi, stereo
//! M/S (súčet a rozdiel), intenzitné stereo, náhrada šumom (PNS) a filter tvarovania šumu v čase (TNS).
//! Pracuje len s už dekódovanými hodnotami – bitový tok, Huffman a syntax (`ics_info`, `section_data`,
//! škálovacie faktory, `tns_data`) sú v iných moduloch (prúd D).
//!
//! **Tabuľky sú parametre**: hranice pásiem (`swb_offset`), počet pásiem okna (`num_swb`) a `TNS_MAX_BANDS`
//! závisia od vzorkovacej frekvencie a prídu z generátora tabuliek (N2203, iný pomocník). Tu sa nič také
//! nezapisuje natvrdo.
//!
//! # Rozloženie spektra
//! Rovnaké ako v [`banka`](crate::banka): dlhé okno má 1024 koeficientov; pri EIGHT_SHORT je okno `w`
//! v `spektrum[128·w … 128·w + 127]` (poradie po oknách – syntax ho vráti z prekladania v toku).
//! Okná sa delia na **skupiny** ([`SkupinyOkien`]); údaje o pásmach (kniha, škálovací faktor, maska M/S) sú
//! v plochom poli `[skupina · krok + pásmo]` – `krok` je `max_sfb` alebo pevná šírka poľa syntaxe (napr. 51
//! pre polia `8 × 51`, [`Rozlozenie::s_krokom`]). Pásmo `sfb` skupiny `g` tvoria v každom okne skupiny
//! koeficienty `swb_offset[sfb] … swb_offset[sfb + 1] − 1`. Nad `max_sfb` je spektrum nulové.
//!
//! **Zo syntaxe** (prúd D, #20 7348032076): `Rozlozenie::nove(SkupinyOkien::pre_sekvenciu(sekvencia,
//! dĺžky skupín)?, swb_offset, max_sfb)?.s_krokom(51)?`, knihy a škálovacie faktory `8 × 51` →
//! [`pasma_z_knih`], kvanty `[i32; 1024]` po oknách → [`inverzne_kvantuj`].
//!
//! # Poradie krokov dekodéra (jeden rámec) \[H\]
//! 1. [`inverzne_kvantuj`] – každý kanál (pásma šumu a intenzity ostanú nulové),
//! 2. [`dopln_sum`] (SCE) alebo [`dopln_sum_par`] (CPE) – PNS,
//! 3. [`stereo()`] – M/S a potom intenzitné stereo (len CPE so spoločným oknom),
//! 4. [`tns()`] – každý kanál,
//! 5. [`BankaFiltrov::syntetizuj`](crate::banka::BankaFiltrov::syntetizuj).
//!
//! Poradie krokov 2 a 3 vyplýva z toho, že intenzitné pásmo pravého kanála preberá ľavé pásmo, ktoré môže
//! byť šum; M/S sa pásiem šumu a intenzity netýka. Presné poradie overí N2203 \[H\].
//!
//! # Zdroje (len voľné; zdrojový kód iných dekodérov sa neotvára)
//! - **3GPP TS 26.403** (kodér): §5.6.2 kvantovanie `q = sgn(x)·⌊(|x|/2^(g/4))^(3/4) + 0,4054⌋`
//!   (MAGIC_NUMBER 0,4054) a inverzné `x = sgn(q)·|q|^(4/3)·2^(g/4)`; §5.5.2 M/S `M = (L + R)/2`,
//!   `S = (L − R)/2`; §5.5.1 TNS kodéra – koeficienty PARCOR (4 bity dlhé okno, 3 bity krátke), mriežkový
//!   (lattice) filter, Levinson–Durbin.
//! - **ITU-R BS.1196** – krok škálovacieho faktora 1,5 dB (= `2^(1/4)` v amplitúde).
//! - **Herre, Johnston** (AES 101, 1996) a **Herre** (AES 17, 1999, tutoriál) – TNS: inverzný (all-pole)
//!   filter predikcie po frekvencii pred bankou syntézy, smer nahor aj nadol, viac filtrov na oddelených
//!   úsekoch.
//! - **US 6,766,293** (náhrada šumom): kniha 13, **celková** (nie priemerná) energia pásma v mieste
//!   škálovacieho faktora s krokom 1,5 dB, pri M/S v oboch kanáloch **ten istý vektor šumu**.
//! - Kvantovanie koeficientov odrazu cez arkussínus a prevod PARCOR → LPC (Levinson „step-up“) – známe
//!   z kódovania reči LPC (Makhoul, Proc. IEEE 1975; Viswanathan a Makhoul, IEEE Trans. ASSP 1975).
//! - Herre–Brandenburg–Lederer (intenzitné stereo, AES 96, 1994), Herre–Schulz (PNS, AES 104, 1998)
//!   a Johnston–Ferreira (M/S, ICASSP 1992): voľný text som nenašiel – z nich je len princíp.
//!
//! # Hypotézy \[H\] – overiť podľa N2203 / konformančných tokov
//! Každá konštanta alebo pravidlo, ktoré voľné zdroje nepotvrdili, má v dokumentácii značku **\[H\]**:
//! posun škálovacieho faktora 100 ([`POSUN_SF`]), hranica 8191 ([`MAX_KVANT`]), mierka intenzity
//! `0,5^(¼·poloha)`, knihy 14/15 a obrátenie znamienka cez `ms_used`, posun energie šumu ([`POSUN_SUMU`]),
//! normovanie šumu po oknách, vzorec PARCOR s arkussínusom, `coef_compress`, smer TNS, poradie úsekov TNS,
//! najväčšie rády 12/7 a počty filtrov 3/1.

pub mod kvantovanie;
#[cfg(test)]
mod skusky;
pub mod stereo;
pub mod sum;
pub mod tns;

pub use kvantovanie::{MAX_KVANT, POSUN_SF, inverzne_kvantuj};
pub use stereo::{MsMaska, intenzitne_stereo, ms_stereo, stereo};
pub use sum::{GeneratorSumu, POSUN_SUMU, dopln_sum, dopln_sum_par};
pub use tns::{FilterTns, LimityTns, OknoTns, tns};

use crate::banka::{DLZKA_RAMCA, KRATKE_OKNO, POCET_KRATKYCH, SekvenciaOkien};
use core::fmt;
use core::ops::Range;
use orchidea_jadro::matematika;

/// Kniha (codebook) NOISE_HCB – pásmo nahradené šumom (US 6,766,293, „preferred embodiment“).
pub const KNIHA_SUM: u8 = 13;
/// Kniha INTENSITY_HCB2 – intenzitné pásmo v protifáze \[H\].
pub const KNIHA_INTENZITA_PROTIFAZA: u8 = 14;
/// Kniha INTENSITY_HCB – intenzitné pásmo vo fáze \[H\].
pub const KNIHA_INTENZITA: u8 = 15;

/// Chyba nástrojov spektra (zlé údaje zo syntaxe alebo poškodený tok). Po chybe je obsah spektra
/// nedefinovaný – dekodér má rámec stlmiť.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChybaSpektra {
    /// Hranice pásiem nerastú, chýbajú alebo presahujú dĺžku okna.
    ZleHranice,
    /// Dĺžky skupín okien nie sú 1 + … = 8 (krátke okná).
    ZleSkupiny,
    /// `max_sfb` je väčšie ako počet pásiem tabuľky alebo krok poľa je menší ako `max_sfb`.
    ZleMaxSfb {
        /// `max_sfb` z toku.
        max_sfb: usize,
        /// Počet pásiem tabuľky (`num_swb`) alebo krok poľa.
        hranica: usize,
    },
    /// Rezervovaná kniha (12) alebo číslo knihy nad 15.
    ZlaKniha(u8),
    /// Pole údajov o pásmach je kratšie, ako treba (`(skupiny − 1) · krok + max_sfb`, alebo počet okien TNS).
    KratkePole {
        /// Potrebná dĺžka.
        ocakavane: usize,
        /// Skutočná dĺžka.
        skutocne: usize,
    },
    /// Kvantovaná hodnota je väčšia ako [`MAX_KVANT`].
    VelkyKvant(i32),
    /// `ms_mask_present` = 3 (rezervované) \[H\].
    ZlaMsMaska,
    /// Rozlíšenie koeficientov TNS nie je 3 ani 4 bity.
    TnsRozlisenie(u8),
    /// Rád filtra TNS je väčší ako dovolené maximum.
    TnsRad {
        /// Rád z toku.
        rad: u8,
        /// Najväčší dovolený rád.
        max: u8,
    },
    /// Viac filtrov TNS v okne, ako je dovolené.
    TnsFiltrov(u8),
    /// Koeficient TNS má viac bitov, ako dovoľuje `coef_res` a `coef_compress`.
    TnsKoeficient(u8),
}

impl fmt::Display for ChybaSpektra {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ChybaSpektra::ZleHranice => write!(f, "AAC: zlé hranice pásiem"),
            ChybaSpektra::ZleSkupiny => write!(f, "AAC: zlé skupiny okien"),
            ChybaSpektra::ZleMaxSfb { max_sfb, hranica } => {
                write!(f, "AAC: max_sfb {max_sfb} je nad {hranica}")
            }
            ChybaSpektra::ZlaKniha(k) => write!(f, "AAC: rezervovaná kniha {k}"),
            ChybaSpektra::KratkePole { ocakavane, skutocne } => {
                write!(f, "AAC: krátke pole údajov ({skutocne} namiesto {ocakavane})")
            }
            ChybaSpektra::VelkyKvant(q) => write!(f, "AAC: kvantovaná hodnota {q} je mimo ±{MAX_KVANT}"),
            ChybaSpektra::ZlaMsMaska => write!(f, "AAC: rezervovaná hodnota ms_mask_present"),
            ChybaSpektra::TnsRozlisenie(r) => write!(f, "AAC: rozlíšenie TNS {r} bitov"),
            ChybaSpektra::TnsRad { rad, max } => write!(f, "AAC: rád TNS {rad} je väčší ako {max}"),
            ChybaSpektra::TnsFiltrov(n) => write!(f, "AAC: priveľa filtrov TNS ({n})"),
            ChybaSpektra::TnsKoeficient(c) => write!(f, "AAC: koeficient TNS {c} má priveľa bitov"),
        }
    }
}

impl std::error::Error for ChybaSpektra {}

/// Skupiny okien rámca: počet skupín a počet okien v každej skupine (vyplní syntax z `ics_info`).
/// Dlhé sekvencie majú jednu skupinu s jedným oknom dĺžky 1024, EIGHT_SHORT 1 až 8 skupín s okien 128.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SkupinyOkien {
    pocet: u8,
    dlzky: [u8; POCET_KRATKYCH],
    kratke: bool,
}

impl Default for SkupinyOkien {
    fn default() -> SkupinyOkien {
        SkupinyOkien::dlhe()
    }
}

impl SkupinyOkien {
    /// Dlhá sekvencia (ONLY_LONG, LONG_START, LONG_STOP): jedna skupina, jedno okno.
    pub const fn dlhe() -> SkupinyOkien {
        SkupinyOkien { pocet: 1, dlzky: [1, 0, 0, 0, 0, 0, 0, 0], kratke: false }
    }

    /// EIGHT_SHORT so skupinami daných dĺžok (každá ≥ 1, spolu 8 okien).
    pub fn kratke(dlzky: &[u8]) -> Result<SkupinyOkien, ChybaSpektra> {
        if dlzky.is_empty()
            || dlzky.len() > POCET_KRATKYCH
            || dlzky.contains(&0)
            || dlzky.iter().map(|&d| d as usize).sum::<usize>() != POCET_KRATKYCH
        {
            return Err(ChybaSpektra::ZleSkupiny);
        }
        let mut s = SkupinyOkien { pocet: dlzky.len() as u8, dlzky: [0; POCET_KRATKYCH], kratke: true };
        s.dlzky[..dlzky.len()].copy_from_slice(dlzky);
        Ok(s)
    }

    /// Podľa sekvencie okien: EIGHT_SHORT → [`SkupinyOkien::kratke`] s `dlzky`, inak
    /// [`SkupinyOkien::dlhe`] (`dlzky` sa vtedy nečítajú).
    pub fn pre_sekvenciu(sekvencia: SekvenciaOkien, dlzky: &[u8]) -> Result<SkupinyOkien, ChybaSpektra> {
        if sekvencia == SekvenciaOkien::OsemKratkych {
            SkupinyOkien::kratke(dlzky)
        } else {
            Ok(SkupinyOkien::dlhe())
        }
    }

    /// EIGHT_SHORT bez zoskupenia: 8 skupín po jednom okne.
    pub const fn osem_samostatnych() -> SkupinyOkien {
        SkupinyOkien { pocet: 8, dlzky: [1; POCET_KRATKYCH], kratke: true }
    }

    /// Počet skupín.
    pub fn pocet(&self) -> usize {
        self.pocet as usize
    }

    /// Počty okien v skupinách.
    pub fn dlzky(&self) -> &[u8] {
        &self.dlzky[..self.pocet as usize]
    }

    /// Ide o sekvenciu EIGHT_SHORT?
    pub fn su_kratke(&self) -> bool {
        self.kratke
    }

    /// Počet koeficientov jedného okna (1024 alebo 128).
    pub fn dlzka_okna(&self) -> usize {
        if self.kratke { KRATKE_OKNO } else { DLZKA_RAMCA }
    }

    /// Počet okien rámca (1 alebo 8).
    pub fn pocet_okien(&self) -> usize {
        if self.kratke { POCET_KRATKYCH } else { 1 }
    }
}

/// Rozloženie spektra jedného kanála: skupiny okien, tabuľka `swb_offset` (pre dĺžku okna podľa skupín,
/// `num_swb + 1` hodnôt), `max_sfb` a krok polí údajov o pásmach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rozlozenie<'a> {
    skupiny: SkupinyOkien,
    tabulka: &'a [u16],
    max_sfb: usize,
    krok: usize,
}

impl<'a> Rozlozenie<'a> {
    /// Overí tabuľku (aspoň jedna hodnota, neklesá, posledná nepresahuje dĺžku okna) a `max_sfb ≤ num_swb`.
    /// Krok polí údajov je `max_sfb` (zmení ho [`Rozlozenie::s_krokom`]).
    pub fn nove(
        skupiny: SkupinyOkien,
        swb_offset: &'a [u16],
        max_sfb: usize,
    ) -> Result<Rozlozenie<'a>, ChybaSpektra> {
        let posledna = *swb_offset.last().ok_or(ChybaSpektra::ZleHranice)?;
        if swb_offset.windows(2).any(|d| d[1] < d[0]) || posledna as usize > skupiny.dlzka_okna() {
            return Err(ChybaSpektra::ZleHranice);
        }
        let num_swb = swb_offset.len() - 1;
        if max_sfb > num_swb {
            return Err(ChybaSpektra::ZleMaxSfb { max_sfb, hranica: num_swb });
        }
        Ok(Rozlozenie { skupiny, tabulka: swb_offset, max_sfb, krok: max_sfb })
    }

    /// Dlhé okno s tabuľkou `swb_offset` a `max_sfb`.
    pub fn dlhe(swb_offset: &'a [u16], max_sfb: usize) -> Result<Rozlozenie<'a>, ChybaSpektra> {
        Rozlozenie::nove(SkupinyOkien::dlhe(), swb_offset, max_sfb)
    }

    /// Polia údajov o pásmach majú krok `krok ≥ max_sfb` na skupinu (napr. 51 pri poliach `8 × 51`).
    pub fn s_krokom(self, krok: usize) -> Result<Rozlozenie<'a>, ChybaSpektra> {
        if krok < self.max_sfb {
            return Err(ChybaSpektra::ZleMaxSfb { max_sfb: self.max_sfb, hranica: krok });
        }
        Ok(Rozlozenie { krok, ..self })
    }

    /// Skupiny okien.
    pub fn skupiny(&self) -> SkupinyOkien {
        self.skupiny
    }

    /// Hranice kódovaných pásiem `swb_offset[0 ..= max_sfb]`.
    pub fn hranice(&self) -> &'a [u16] {
        &self.tabulka[..=self.max_sfb]
    }

    /// Celá tabuľka `swb_offset` (`num_swb + 1` hodnôt).
    pub fn tabulka(&self) -> &'a [u16] {
        self.tabulka
    }

    /// Počet kódovaných pásiem (`max_sfb`).
    pub fn pocet_pasiem(&self) -> usize {
        self.max_sfb
    }

    /// Počet pásiem okna pri tejto vzorkovacej frekvencii (`num_swb`).
    pub fn pocet_pasiem_okna(&self) -> usize {
        self.tabulka.len() - 1
    }

    /// Krok polí údajov o pásmach (prvky na skupinu).
    pub fn krok(&self) -> usize {
        self.krok
    }

    /// Najmenšia dĺžka polí údajov o pásmach: `(skupiny − 1) · krok + max_sfb` (0 pri `max_sfb = 0`).
    pub fn pocet_udajov(&self) -> usize {
        if self.max_sfb == 0 { 0 } else { (self.skupiny.pocet() - 1) * self.krok + self.max_sfb }
    }

    /// Overí, že pole údajov o pásmach má aspoň [`Rozlozenie::pocet_udajov`] prvkov.
    pub(crate) fn over_dlzku(&self, dlzka: usize) -> Result<(), ChybaSpektra> {
        let ocakavane = self.pocet_udajov();
        if dlzka < ocakavane { Err(ChybaSpektra::KratkePole { ocakavane, skutocne: dlzka }) } else { Ok(()) }
    }

    /// Index údaju pásma `sfb` skupiny `g`: `g · krok + sfb`.
    pub fn index(&self, g: usize, sfb: usize) -> usize {
        g * self.krok + sfb
    }

    /// Prejde všetky pásma všetkých okien: `f(index údaju, rozsah koeficientov)`.
    /// Poradie: skupina, okno v skupine, pásmo.
    pub(crate) fn pre_kazde(&self, mut f: impl FnMut(usize, Range<usize>)) {
        let dlzka = self.skupiny.dlzka_okna();
        let mut okno = 0;
        for (g, &n) in self.skupiny.dlzky().iter().enumerate() {
            for _ in 0..n {
                let zaklad = okno * dlzka;
                for (sfb, d) in self.hranice().windows(2).enumerate() {
                    f(self.index(g, sfb), zaklad + d[0] as usize..zaklad + d[1] as usize);
                }
                okno += 1;
            }
        }
    }
}

/// Druhy pásiem z polí syntaxe: `knihy[i]` a `hodnoty[i]` (škálovací faktor, poloha intenzity alebo
/// energia šumu) pre `i = g · krok + sfb`, `sfb < max_sfb` → `pasma[i]` ([`Pasmo::z_knihy`]). Ostatné
/// prvky `pasma` sa nemenia. Chyba pri knihe 12 alebo nad 15 v kódovanom pásme.
pub fn pasma_z_knih(
    rozlozenie: &Rozlozenie<'_>,
    knihy: &[u8],
    hodnoty: &[i16],
    pasma: &mut [Pasmo],
) -> Result<(), ChybaSpektra> {
    rozlozenie.over_dlzku(knihy.len())?;
    rozlozenie.over_dlzku(hodnoty.len())?;
    rozlozenie.over_dlzku(pasma.len())?;
    for g in 0..rozlozenie.skupiny().pocet() {
        for sfb in 0..rozlozenie.pocet_pasiem() {
            let i = rozlozenie.index(g, sfb);
            pasma[i] = Pasmo::z_knihy(knihy[i], hodnoty[i]).ok_or(ChybaSpektra::ZlaKniha(knihy[i]))?;
        }
    }
    Ok(())
}

/// Druh pásma jedného kanála (z knihy v `section_data` a hodnoty z `scale_factor_data`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Pasmo {
    /// ZERO_HCB (kniha 0) – nulové pásmo.
    #[default]
    Nulove,
    /// Knihy 1–11 – kvantované spektrum so škálovacím faktorom `sf` (bez posunu [`POSUN_SF`]).
    Normalne {
        /// Škálovací faktor pásma.
        sf: i16,
    },
    /// Intenzitné pásmo pravého kanála: pravé = ľavé · `±0,5^(¼·poloha)` \[H\].
    Intenzita {
        /// `is_position` pásma.
        poloha: i16,
        /// Kniha INTENSITY_HCB2 (14) – protifáza \[H\].
        protifaza: bool,
    },
    /// Náhrada šumom (PNS): energia pásma v krokoch 1,5 dB.
    Sum {
        /// Hodnota energie zo syntaxe (bez posunu [`POSUN_SUMU`]).
        energia: i16,
    },
}

impl Pasmo {
    /// Z čísla knihy a hodnoty z `scale_factor_data` (škálovací faktor, poloha intenzity alebo energia
    /// šumu). Kniha 12 (rezervovaná) a čísla nad 15 vrátia `None`. Čísla 14 a 15 sú \[H\].
    pub fn z_knihy(kniha: u8, hodnota: i16) -> Option<Pasmo> {
        match kniha {
            0 => Some(Pasmo::Nulove),
            1..=11 => Some(Pasmo::Normalne { sf: hodnota }),
            KNIHA_SUM => Some(Pasmo::Sum { energia: hodnota }),
            KNIHA_INTENZITA_PROTIFAZA => Some(Pasmo::Intenzita { poloha: hodnota, protifaza: true }),
            KNIHA_INTENZITA => Some(Pasmo::Intenzita { poloha: hodnota, protifaza: false }),
            _ => None,
        }
    }

    /// Je to pásmo šumu?
    pub fn je_sum(&self) -> bool {
        matches!(self, Pasmo::Sum { .. })
    }

    /// Je to intenzitné pásmo?
    pub fn je_intenzita(&self) -> bool {
        matches!(self, Pasmo::Intenzita { .. })
    }
}

/// `2^(1/4)`, `2^(1/2)`, `2^(3/4)` – zlomková časť mocniny (√2 je v IEEE 754 presne zaokrúhlená).
fn stvrtiny() -> [f64; 4] {
    let s2 = matematika::odmocnina(2.0);
    let s4 = matematika::odmocnina(s2);
    [1.0, s4, s2, s2 * s4]
}

/// `2^(n/4)` v `f64`: `2^⌊n/4⌋` presne (mocnina dvoch) krát `2^((n mod 4)/4)`. Mimo rozsahu `f64` dá
/// 0 alebo +∞ (nie pád).
pub fn mocnina_stvrtiny_f64(n: i32) -> f64 {
    let e = n.div_euclid(4);
    let r = n.rem_euclid(4) as usize;
    // mocnina() počíta celé exponenty do ±1024 presne násobením; ďalej sa výsledok aj tak pretečie
    let e = e.clamp(-1100, 1100);
    stvrtiny()[r] * matematika::mocnina(2.0, e as f64)
}

/// `2^(n/4)` v `f32` (jedno zaokrúhlenie z `f64`; mimo rozsahu 0 alebo +∞).
pub fn mocnina_stvrtiny(n: i32) -> f32 {
    mocnina_stvrtiny_f64(n) as f32
}
