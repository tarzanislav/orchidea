//! **Sprievod** (režim hry, kap. 8.1 návrhu): hráč hrá melódiu, krabička doplní **bas a akordy** podľa akordových
//! značiek skladby. Prvý štýl je základný klavírny sprievod podľa taktu (vlastný, jednoduchý – ako ho učiteľ hrá na
//! hodine): na prvú dobu bas, na ďalšie doby akord; v 4/4 na tretiu dobu kvinta v base.
//!
//! | takt | doby |
//! |---|---|
//! | 2/4, 2/2 | bas – akord |
//! | 3/4 | bas – akord – akord (valčík) |
//! | 4/4 | bas – akord – kvinta – akord |
//! | 6/8, 9/8, 12/8 | bas – akord na každú bodkovanú štvrťovú dobu |
//!
//! Bas je v oktáve C – H (MIDI 36–47), akord v najbližšej polohe okolo c (MIDI 48–59) – pod melódiou z c¹ nahor.
//! Štýly žánrov (rap, rock, čardáš …) prídu so spoločným herným rámcom (H436).

use crate::abc::{Nota, Skladba, TIKOV_NA_STVRTOVU};
use crate::akordy::citaj_akord;

/// Spodok basu a akordu (MIDI).
const BAS: u8 = 36;
const AKORD: u8 = 48;

/// Dĺžka doby v tikoch podľa taktu (zložené takty 6/8, 9/8, 12/8 = bodkovaná štvrťová).
pub fn dlzka_doby(takt: (u32, u32)) -> u32 {
    let (c, m) = takt;
    let zakladna = 4 * TIKOV_NA_STVRTOVU / m.max(1);
    if m == 8 && c % 3 == 0 && c > 3 { 3 * zakladna } else { zakladna }
}

/// Noty sprievodu skladby (bez melódie), zoradené podľa času.
pub fn sprievod(s: &Skladba) -> Vec<Nota> {
    let doba = dlzka_doby(s.takt);
    let takt = s.dlzka_taktu();
    if doba == 0 || takt == 0 {
        return Vec::new();
    }
    let dob_v_takte = (takt / doba).max(1);
    // fáza taktu: prvá taktová čiara po predtaktí (bez čiar začína takt na začiatku)
    let faza = s.ciary.first().map_or(0, |&c| c % takt);
    let mut noty = Vec::new();
    for (i, (zaciatok, znacka)) in s.akordy.iter().enumerate() {
        let Some(a) = citaj_akord(znacka) else { continue };
        let koniec = s.akordy.get(i + 1).map_or(s.dlzka, |(t, _)| *t).min(s.dlzka);
        // od začiatku akordu po doby taktu; akord v polovici doby zaznie hneď a trvá po ďalšiu dobu
        let mut t = *zaciatok;
        while t < koniec {
            let v_takte = (i64::from(t) - i64::from(faza)).rem_euclid(i64::from(takt)) as u32;
            let poradie = (v_takte / doba) % dob_v_takte;
            let dalsia = t + (doba - v_takte % doba);
            let dlzka = dalsia.min(koniec) - t;
            let kvinta = dob_v_takte == 4 && poradie == 2;
            if poradie == 0 || kvinta {
                let pc = if kvinta { (a.koren + 7) % 12 } else { a.bas };
                noty.push(Nota { zaciatok: t, dlzka, nota: BAS + pc });
            } else {
                // najbližšia poloha: tóny akordu v oktáve od c
                let mut tony: Vec<u8> = a.tony().into_iter().map(|pc| AKORD + pc).collect();
                tony.sort_unstable();
                for n in tony {
                    noty.push(Nota { zaciatok: t, dlzka, nota: n });
                }
            }
            t = dalsia;
        }
    }
    noty.sort_by_key(|n| (n.zaciatok, n.nota));
    noty
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::abc::citaj;

    #[test]
    fn doby_podla_taktu() {
        assert_eq!(dlzka_doby((4, 4)), 480);
        assert_eq!(dlzka_doby((3, 4)), 480);
        assert_eq!(dlzka_doby((2, 2)), 960);
        assert_eq!(dlzka_doby((6, 8)), 720);
        assert_eq!(dlzka_doby((3, 8)), 240);
    }

    #[test]
    fn valcik_pochod_a_zlozeny_takt() {
        // 3/4: bas – akord – akord
        let s = citaj("M:3/4\nL:1/4\nK:C\n\"C\"E G c | \"G7\"B, D G |\n").unwrap();
        let v = sprievod(&s);
        assert_eq!(v[0], Nota { zaciatok: 0, dlzka: 480, nota: 36 });
        assert_eq!(v.iter().filter(|n| n.zaciatok == 480).map(|n| n.nota).collect::<Vec<_>>(), [48, 52, 55]);
        assert_eq!(v.iter().find(|n| n.zaciatok == 1440).unwrap().nota, 43, "G7: bas g");
        assert_eq!(
            v.iter().filter(|n| n.zaciatok == 1920).map(|n| n.nota).collect::<Vec<_>>(),
            [50, 53, 55, 59],
            "G7: d f g h"
        );
        // 4/4: bas – akord – kvinta – akord; C/E má bas e
        let s = citaj("M:4/4\nL:1/4\nK:C\n\"C/E\"c c c c |\n").unwrap();
        let basy: Vec<(u32, u8)> =
            sprievod(&s).iter().filter(|n| n.nota < 48).map(|n| (n.zaciatok, n.nota)).collect();
        assert_eq!(basy, [(0, 40), (960, 43)]);
        // 6/8: dve doby po bodkovanej štvrťovej
        let s = citaj("M:6/8\nL:1/8\nK:C\n\"F\"A3 c3 |\n").unwrap();
        let v = sprievod(&s);
        assert_eq!(v[0], Nota { zaciatok: 0, dlzka: 720, nota: 41 });
        assert!(v[1..].iter().all(|n| n.zaciatok == 720 && n.dlzka == 720));
    }

    #[test]
    fn vstavane_skladby_maju_sprievod_pod_melodiou() {
        for (meno, text) in crate::SKLADBY {
            let s = citaj(text).unwrap();
            let v = sprievod(&s);
            assert!(v.len() >= s.dlzka as usize / dlzka_doby(s.takt) as usize, "{meno}: každá doba");
            assert!(v.iter().all(|n| n.zaciatok + n.dlzka <= s.dlzka), "{meno}: v dĺžke skladby");
            let najvyssi = v.iter().map(|n| n.nota).max().unwrap();
            assert!(najvyssi < s.rozsah().unwrap().0.max(60), "{meno}: sprievod pod melódiou ({najvyssi})");
        }
    }
}
