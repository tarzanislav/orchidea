//! Údaje grafov z meraní krabičiek (kreslí ich okno zberača a program ORCHIDEA pre Windows, každý po svojom):
//! 1. **teplota posledného dokončeného merania** – krivka každej krabičky (minúty, °C),
//! 2. **najvyššia teplota v čase** – bod za každé dokončené meranie posledných [`DNI`] dní,
//! 3. **výkon HEVC 1080p (4 vlákna)** podľa verzie – na osi x popis verzie (`prehlad::popis_verzie`),
//! 4. **aktivita** – merania za deň po krabičkách a potvrdené aktualizácie.

use crate::cas::Cas;
use crate::prehlad::{Den, RozborZaznamu, popis_verzie, poradie};

/// Dni grafov „v čase“ (dnes a 13 dní pred ním).
pub const DNI: usize = 14;
/// Najviac verzií na osi grafu výkonu.
pub const NAJVIAC_VERZII: usize = 12;

/// Jeden rad (čiara) – krabička.
#[derive(Debug, Clone, PartialEq)]
pub struct Rad {
    pub cislo: u32,
    /// „NN Názov“
    pub meno: String,
    pub body: Vec<(f64, f64)>,
}

/// Údaje všetkých grafov.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Udaje {
    /// x = minúty od začiatku merania, y = °C
    pub krivky: Vec<Rad>,
    /// x = dni od začiatku obdobia (0–14, zlomok = čas dňa), y = °C
    pub najvyssie: Vec<Rad>,
    /// popisy verzií na osi x grafu výkonu (najstaršia vľavo)
    pub verzie: Vec<String>,
    /// x = index verzie, y = obr./s
    pub hevc: Vec<Rad>,
    /// dni obdobia (posledný = dnes)
    pub dni: Vec<Den>,
    /// x = index dňa, y = počet meraní
    pub merania: Vec<Rad>,
    /// potvrdené aktualizácie za deň
    pub aktualizacie: Vec<u32>,
}

/// Meranie zariadenia, ako ho vidia grafy.
#[derive(Debug, Clone, PartialEq)]
pub struct MeranieGrafu {
    pub zaciatok: Cas,
    pub verzia: String,
    pub hotove: bool,
    /// rozbor hlavného záznamu (len dokončené meranie so záznamom)
    pub rozbor: Option<RozborZaznamu>,
}

/// Krabička s meraniami (najstaršie prvé).
#[derive(Debug, Clone, PartialEq)]
pub struct ZariadenieGrafu {
    pub cislo: u32,
    pub meno: String,
    pub merania: Vec<MeranieGrafu>,
}

fn cislo_dna(d: Den) -> i64 {
    crate::cas::dni_od_1970(d.0, d.1, d.2)
}

fn den_z_cisla(n: i64) -> Den {
    let c = crate::cas::z_unix((n.max(0) * 86_400) as u64);
    (c.0, c.1, c.2)
}

/// Údaje grafov z meraní krabičiek, dnešného dňa a časov potvrdených aktualizácií.
pub fn zostav(zariadenia: &[ZariadenieGrafu], dnes: Den, potvrdene: &[Cas]) -> Udaje {
    let zaciatok = cislo_dna(dnes) - (DNI as i64 - 1);
    let mut u = Udaje {
        dni: (0..DNI as i64).map(|i| den_z_cisla(zaciatok + i)).collect(),
        aktualizacie: vec![0; DNI],
        ..Udaje::default()
    };
    // deň v období (index) a poloha v dňoch
    let v_obdobi = |c: Cas| {
        let d = crate::cas::dni_od_1970(c.0, c.1, c.2) - zaciatok;
        (0..DNI as i64).contains(&d).then(|| (d as usize, (poradie(c) - zaciatok * 86_400) as f64 / 86_400.0))
    };
    for c in potvrdene {
        if let Some((i, _)) = v_obdobi(*c) {
            u.aktualizacie[i] += 1;
        }
    }
    let mut hevc: Vec<(i64, String, u32, f64)> = Vec::new();
    for z in zariadenia {
        let hotove: Vec<&MeranieGrafu> = z.merania.iter().filter(|m| m.hotove).collect();
        let rad = |body: Vec<(f64, f64)>| Rad { cislo: z.cislo, meno: z.meno.clone(), body };
        // 1: krivka posledného dokončeného merania so záznamom
        if let Some(r) = hotove.iter().rev().find_map(|m| m.rozbor.as_ref()).filter(|r| !r.krivka.is_empty())
        {
            u.krivky.push(rad(r.krivka.iter().map(|&(s, c)| (f64::from(s) / 60.0, c)).collect()));
        }
        // 2: najvyššia teplota každého dokončeného merania v období
        let body: Vec<(f64, f64)> = hotove
            .iter()
            .filter_map(|m| Some((v_obdobi(m.zaciatok)?.1, m.rozbor.as_ref()?.najvyssia?)))
            .collect();
        if !body.is_empty() {
            u.najvyssie.push(rad(body));
        }
        // 3: výkon podľa verzie
        for m in &hotove {
            if let Some(v) = m.rozbor.as_ref().and_then(|r| r.hevc_1080) {
                hevc.push((poradie(m.zaciatok), m.verzia.clone(), z.cislo, v));
            }
        }
        // 4: merania za deň (aj nedokončené)
        let mut pocty = [0u32; DNI];
        for m in &z.merania {
            if let Some((i, _)) = v_obdobi(m.zaciatok) {
                pocty[i] += 1;
            }
        }
        if pocty.iter().any(|&n| n > 0) {
            u.merania.push(rad(pocty.iter().enumerate().map(|(i, &n)| (i as f64, f64::from(n))).collect()));
        }
    }
    // verzie podľa prvého merania, posledných NAJVIAC_VERZII
    hevc.sort_by_key(|x| x.0);
    let mut verzie: Vec<String> = Vec::new();
    for (_, v, _, _) in &hevc {
        if !verzie.contains(v) {
            verzie.push(v.clone());
        }
    }
    let verzie: Vec<String> = verzie.split_off(verzie.len().saturating_sub(NAJVIAC_VERZII));
    for z in zariadenia {
        let body: Vec<(f64, f64)> = verzie
            .iter()
            .enumerate()
            .filter_map(|(i, v)| {
                // posledné meranie tej verzie
                hevc.iter().rev().find(|x| x.2 == z.cislo && &x.1 == v).map(|x| (i as f64, x.3))
            })
            .collect();
        if !body.is_empty() {
            u.hevc.push(Rad { cislo: z.cislo, meno: z.meno.clone(), body });
        }
    }
    u.verzie = verzie.iter().map(|v| popis_verzie(v)).collect();
    u
}
