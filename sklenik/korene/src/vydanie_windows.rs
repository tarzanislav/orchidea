//! **H507 – podpísané vydanie programu ORCHIDEA pre Windows.** Spoločné pre nástroj vydania na počítači vlastníka
//! (`orchidea-zberac --windows-vydanie`) a pre program, ktorý sa aktualizuje sám (`aplikacia/aktualizacia`).
//!
//! **Súbor vydania** [`SUBOR`] je jeden a nesie stav aj podpis, aby sa nikdy nedal stiahnuť nový stav so starým podpisom:
//!
//! ```text
//! vydanie=orchidea-windows-1
//! kanal=<skuska alebo stabilne>
//! verzia=<začiatok odtlačku commitu, 7 až 40 malých šestnástkových číslic>
//! cas=<čas zostavenia, sekundy od 1970>
//! velkost=<bajty inštalátora>
//! blake3=<64 malých šestnástkových číslic>
//! najstarsi=<najstarší čas zostavenia, z ktorého sa dá prejsť priamo; 0 = z každého>
//! <dvojitý podpis, presne dvojpodpis::TEXT_B bajtov – docs/dvojpodpis.md>
//! ```
//!
//! Riadky sú v tomto poradí, každý ukončený jedným 0x0A. Za nimi smú byť ďalšie riadky `kľúč=hodnota` (novšie vydania);
//! sú podpísané tiež a staršie programy ich preskočia. Podpisujú sa všetky bajty pred podpisom v kontexte [`KONTEXT`].
//!
//! **Kanál je podpísaný:** skúšobné vydanie program na stabilnom kanáli odmietne, aj keby ho tam niekto nahral. Overená
//! skúšobná verzia sa pre všetkých podpisuje znova, s kanálom `stabilne`.
//!
//! Meno inštalátora vo vydaní sa skladá z overenej verzie ([`instalator`]), zo súboru sa žiadne meno ani cesta neberie.

use crate::aktualizacia::{hex, odtlacok};
use orchidea_kryptografia::dvojpodpis::{self, TajneKluce, VerejneKluce};

/// Kontext dvojitého podpisu (podpis kanála krabičiek ani balíka zberača tu neplatí).
pub const KONTEXT: &str = dvojpodpis::KONTEXT_WINDOWS;
/// Súbor vydania: stav a za ním podpis.
pub const SUBOR: &str = "stav-windows.txt";
/// Značka vydania pre všetkých.
pub const ZNACKA: &str = "windows-stabilne";
/// Značka skúšobného vydania.
pub const ZNACKA_SKUSKA: &str = "windows-skuska";
/// Najväčší súbor vydania (ochrana pamäte).
pub const NAJVIAC_STAV_B: usize = 64 << 10;
/// Najväčší inštalátor.
pub const NAJVIAC_INSTALATOR_B: u64 = 400 << 20;
/// Text, ktorý má v sebe každý program zostavený na skúšku so skúšobnými kľúčmi. Taký sa nikdy nepodpíše.
pub const ZNAK_SKUSOBNEJ_ZOSTAVY: &str = "ORCHIDEA_SKUSOBNA_ZOSTAVA_NEVYDAVAT";

const TVAR: &str = "orchidea-windows-1";

/// Jedno vydanie programu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vydanie {
    /// len pre tých, čo si zapli skúšobné verzie
    pub skuska: bool,
    pub verzia: String,
    /// čas zostavenia (sekundy od 1970)
    pub cas: u64,
    pub velkost: u64,
    pub blake3: [u8; 32],
    /// najstarší program, ktorý smie prejsť priamo
    pub najstarsi: u64,
}

/// Meno inštalátora vo vydaní. Každá verzia má vlastné, takže počas nahrávania sa starý s novým nepomieša.
pub fn instalator(verzia: &str) -> String {
    format!("ORCHIDEA-instalator-{verzia}.exe")
}

/// Hodnota podpísaného riadku `kanal=`.
pub fn kanal(skuska: bool) -> &'static str {
    if skuska { "skuska" } else { "stabilne" }
}

/// Opak [`kanal`]; iné slovo nie je kanál.
pub fn je_skuska(kanal: &str) -> Option<bool> {
    [true, false].into_iter().find(|s| self::kanal(*s) == kanal)
}

/// Značka vydania podľa voľby človeka.
pub fn znacka(skuska: bool) -> &'static str {
    if skuska { ZNACKA_SKUSKA } else { ZNACKA }
}

/// Verzia je začiatok odtlačku commitu.
pub fn platna_verzia(v: &str) -> bool {
    (7..=40).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Celé číslo v jedinom zápise (bez znamienka, medzier a núl na začiatku).
fn cislo(t: &str) -> Option<u64> {
    let n: u64 = t.parse().ok()?;
    (n.to_string() == t).then_some(n)
}

impl Vydanie {
    /// Vydanie pre inštalátor `data`.
    pub fn nove(
        skuska: bool,
        verzia: &str,
        cas: u64,
        najstarsi: u64,
        data: &[u8],
    ) -> Result<Vydanie, String> {
        let v = Vydanie {
            skuska,
            verzia: verzia.into(),
            cas,
            velkost: data.len() as u64,
            blake3: odtlacok(data),
            najstarsi,
        };
        Vydanie::z_textu(&v.do_textu())
    }

    pub fn do_textu(&self) -> String {
        format!(
            "vydanie={TVAR}\nkanal={}\nverzia={}\ncas={}\nvelkost={}\nblake3={}\nnajstarsi={}\n",
            kanal(self.skuska),
            self.verzia,
            self.cas,
            self.velkost,
            hex(&self.blake3),
            self.najstarsi
        )
    }

    /// Prísny rozbor stavu; volať až po overení podpisu.
    pub fn z_textu(t: &str) -> Result<Vydanie, String> {
        const POLIA: [&str; 7] = ["vydanie", "kanal", "verzia", "cas", "velkost", "blake3", "najstarsi"];
        let telo = t.strip_suffix('\n').ok_or("stav vydania nie je celý")?;
        let mut hodnoty = [""; 7];
        for (i, r) in telo.split('\n').enumerate() {
            let (k, h) = r.split_once('=').ok_or("stav vydania má riadok bez „=“")?;
            match POLIA.iter().position(|p| *p == k) {
                Some(p) if p == i => hodnoty[i] = h,
                None if i >= POLIA.len() => {}
                _ => return Err(format!("stav vydania: nečakaný riadok {}", i + 1)),
            }
        }
        let [tvar, kanal, verzia, cas, velkost, blake3, najstarsi] = hodnoty;
        if tvar != TVAR {
            return Err("stav vydania má iný tvar".into());
        }
        if !platna_verzia(verzia) {
            return Err("stav vydania: neplatná verzia".into());
        }
        let malymi = blake3.len() == 64 && !blake3.bytes().any(|b| b.is_ascii_uppercase());
        let v = Vydanie {
            skuska: je_skuska(kanal).ok_or("stav vydania: neznámy kanál")?,
            verzia: verzia.into(),
            cas: cislo(cas).filter(|c| *c > 0).ok_or("stav vydania: neplatný čas")?,
            velkost: cislo(velkost)
                .filter(|v| (1..=NAJVIAC_INSTALATOR_B).contains(v))
                .ok_or("stav vydania: neplatná veľkosť")?,
            blake3: crate::aktualizacia::z_hex(blake3)
                .filter(|_| malymi)
                .ok_or("stav vydania: neplatný odtlačok")?,
            najstarsi: cislo(najstarsi).ok_or("stav vydania: neplatné najstarsi")?,
        };
        if v.najstarsi > v.cas {
            return Err("stav vydania: najstarsi je novší ako vydanie".into());
        }
        Ok(v)
    }

    /// Sedí inštalátor s vydaním?
    pub fn sedi(&self, velkost: u64, blake3: &[u8; 32]) -> bool {
        velkost == self.velkost && blake3 == &self.blake3
    }
}

/// Podpíše vydanie; výsledok je obsah súboru [`SUBOR`]. `None` – hotový podpis neprešiel vlastným overením.
pub fn podpis(tajne: &TajneKluce, v: &Vydanie, nahoda: &[u8; 16]) -> Option<String> {
    let stav = v.do_textu();
    let p = tajne.podpis(KONTEXT, stav.as_bytes(), nahoda)?;
    Some(stav + &p)
}

/// Overí **oba podpisy** súboru vydania a až potom ho prečíta.
pub fn over(subor: &[u8], kluce: &VerejneKluce<'_>) -> Result<Vydanie, String> {
    if subor.len() > NAJVIAC_STAV_B {
        return Err("súbor vydania je priveľký".into());
    }
    let hranica = subor.len().checked_sub(dvojpodpis::TEXT_B).filter(|n| *n > 0);
    let (stav, podpis) = subor.split_at(hranica.ok_or("súbor vydania nie je celý")?);
    let podpis = std::str::from_utf8(podpis).map_err(|_| "podpis vydania nie je text")?;
    dvojpodpis::over(kluce, KONTEXT, stav, podpis).map_err(|e| format!("podpis vydania neplatí – {e}"))?;
    Vydanie::z_textu(std::str::from_utf8(stav).map_err(|_| "stav vydania nie je text")?)
}

/// Program, pre ktorý sa vydanie posudzuje.
#[derive(Debug, Clone, Copy)]
pub struct Program<'a> {
    /// čas zostavenia bežiaceho programu
    pub cas: u64,
    /// berie skúšobné verzie?
    pub skuska: bool,
    /// najvyšší čas, aký už tento počítač na tomto kanáli prijal
    pub najvyssi: u64,
    /// časy zostavenia verzií, ktoré tu nenabehli alebo ich človek vrátil
    pub zlyhane: &'a [u64],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Posudok {
    /// novšia verzia, smie sa stiahnuť a nainštalovať
    Nova(Vydanie),
    /// novšia verzia, na ktorú sa z tejto nedá prejsť priamo
    Rucne(Vydanie),
    /// platný podpis, ale nič nové (dôvod do skúšok a dokumentácie)
    Nic(&'static str),
    /// podpis alebo tvar neplatí, nič sa nepoužije
    Odmietnute(String),
}

/// Posúdi stiahnutý súbor vydania. Prijme len verziu novšiu ako bežiacu a nie staršiu ako najvyššiu už prijatú.
pub fn posud(subor: &[u8], kluce: &VerejneKluce<'_>, p: &Program<'_>) -> Posudok {
    let v = match over(subor, kluce) {
        Ok(v) => v,
        Err(e) => return Posudok::Odmietnute(e),
    };
    if v.skuska && !p.skuska {
        Posudok::Odmietnute("skúšobné vydanie na stabilnom kanáli".into())
    } else if p.cas == 0 {
        Posudok::Nic("vývojové zostavenie bez času")
    } else if v.cas <= p.cas {
        Posudok::Nic("nie je novšia ako bežiaca")
    } else if v.cas < p.najvyssi {
        Posudok::Nic("je staršia ako už prijatá")
    } else if p.zlyhane.contains(&v.cas) {
        Posudok::Nic("na tomto počítači nenabehla")
    } else if p.cas < v.najstarsi {
        Posudok::Rucne(v)
    } else {
        Posudok::Nova(v)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_kryptografia::dvojpodpis::{KONTEXT_BALIK, KONTEXT_KANAL, SKUSOBNE_KLUCE, SKUSOBNE_SEMENO};

    const DATA: &[u8] = b"MZ skusobny instalator";

    fn vydanie(cas: u64, najstarsi: u64) -> Vydanie {
        Vydanie::nove(false, "abc1234", cas, najstarsi, DATA).unwrap()
    }

    fn tajne() -> TajneKluce {
        TajneKluce::z_nahody(&SKUSOBNE_SEMENO)
    }

    #[test]
    fn h507_rozbor_stavu() {
        let v = vydanie(2000, 0);
        let t = v.do_textu();
        assert_eq!(Vydanie::z_textu(&t).unwrap(), v);
        assert_eq!(Vydanie::z_textu(&format!("{t}navyse=1\n")).unwrap(), v, "novšie pole sa preskočí");
        assert!(v.sedi(DATA.len() as u64, &odtlacok(DATA)) && !v.sedi(1, &odtlacok(DATA)));
        assert!(!v.sedi(DATA.len() as u64, &odtlacok(b"ine")));
        let zle = [
            t.trim_end().to_string(),
            t.replace('\n', "\r\n"),
            format!("\u{feff}{t}"),
            format!("{t}\n"),
            format!("{t}cas=9999\n"),
            format!("{t}{t}"),
            t.replace("windows-1", "windows-2"),
            t.replace("kanal=stabilne", "kanal=ine"),
            t.replace("kanal=stabilne\n", ""),
            t.replace("kanal=stabilne", "kanal=stabilne\nkanal=skuska"),
            t.replace("cas=2000", "cas=0"),
            t.replace("cas=2000", "cas=02000"),
            t.replace("cas=2000", "cas=+2000"),
            t.replace("cas=2000\n", ""),
            t.replace("verzia=abc1234", "verzia=../../x"),
            t.replace("verzia=abc1234", "verzia=ABC1234"),
            t.replace("verzia=abc1234", "verzia=abc12"),
            t.replace("velkost=22", "velkost=0"),
            t.replace("velkost=22", &format!("velkost={}", NAJVIAC_INSTALATOR_B + 1)),
            t.replace("najstarsi=0", "najstarsi=3000"),
            t.replace("blake3=", "blake3=0"),
            t.to_uppercase(),
        ];
        for z in zle {
            assert!(z != t && Vydanie::z_textu(&z).is_err(), "{z}");
        }
    }

    /// Jeden podpis je drahý (pol sekundy), preto sú všetky odmietnutia podpisu v jednej skúške.
    #[test]
    fn h507_podpis_a_vek() {
        let (k, v) = (tajne(), vydanie(2000, 1500));
        let s = podpis(&k, &v, &[3; 16]).unwrap().into_bytes();
        let p = Program { cas: 1800, skuska: false, najvyssi: 0, zlyhane: &[] };
        let pos = |s: &[u8], p: &Program<'_>| posud(s, &SKUSOBNE_KLUCE, p);
        assert_eq!(pos(&s, &p), Posudok::Nova(v.clone()));
        assert_eq!(
            pos(&s, &Program { najvyssi: 2000, ..p }),
            Posudok::Nova(v.clone()),
            "prijatá, neinštalovaná"
        );
        for iny in [
            Program { cas: 2000, ..p },
            Program { cas: 2001, ..p },
            Program { cas: 0, ..p },
            Program { najvyssi: 2001, ..p },
            Program { zlyhane: &[1, 2000], ..p },
        ] {
            assert!(matches!(pos(&s, &iny), Posudok::Nic(_)), "{iny:?}");
        }
        assert_eq!(pos(&s, &Program { cas: 1499, ..p }), Posudok::Rucne(v.clone()));

        // stabilné vydanie dostane aj ten, kto berie skúšobné; skúšobné na stabilnom kanáli nikdy
        assert_eq!(pos(&s, &Program { skuska: true, ..p }), Posudok::Nova(v.clone()));
        let sk = Vydanie { skuska: true, ..v.clone() };
        let ssk = podpis(&k, &sk, &[3; 16]).unwrap().into_bytes();
        assert_eq!(pos(&ssk, &Program { skuska: true, ..p }), Posudok::Nova(sk));
        assert!(matches!(pos(&ssk, &p), Posudok::Odmietnute(e) if e.contains("skúšobné")));

        let odmietne = |s: &[u8]| assert!(matches!(pos(s, &p), Posudok::Odmietnute(_)));
        let n = s.len() - dvojpodpis::TEXT_B;
        // zmena stavu, každého z podpisov, orezanie, predĺženie, chýbajúci podpis
        for i in [n - 2, n + 60, s.len() - 100] {
            let mut z = s.clone();
            z[i] = if z[i] == b'1' { b'2' } else { b'1' };
            odmietne(&z);
        }
        odmietne(&s[..s.len() - 1]);
        odmietne(&s[1..]);
        odmietne(&s[..n]);
        odmietne(&s[n..]);
        odmietne(b"");
        odmietne(&[&s[..], b"\n"].concat());
        odmietne(&vec![b'a'; NAJVIAC_STAV_B + 1]);
        // iný účel podpisu a iné (aj prázdne) kľúče
        let stav = v.do_textu();
        for kontext in [KONTEXT_KANAL, KONTEXT_BALIK] {
            let iny = k.podpis(kontext, stav.as_bytes(), &[3; 16]).unwrap();
            odmietne((stav.clone() + &iny).as_bytes());
        }
        assert!(matches!(posud(&s, crate::kanal::VEREJNY_KLUC, &p), Posudok::Odmietnute(_)));
        let prazdne = VerejneKluce { p384: "", slhdsa: "" };
        assert!(matches!(posud(&s, &prazdne, &p), Posudok::Odmietnute(_)));
    }

    #[test]
    fn h507_mena() {
        assert_eq!(instalator("abc1234"), "ORCHIDEA-instalator-abc1234.exe");
        assert_eq!((znacka(false), znacka(true)), (ZNACKA, ZNACKA_SKUSKA));
        assert_eq!(
            (je_skuska("skuska"), je_skuska("stabilne"), je_skuska("")),
            (Some(true), Some(false), None)
        );
    }
}
