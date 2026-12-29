//! Kontrola prípravy pre hardvérový dekodér: `h264_priprava tok.264 …`.
//!
//! 1. Poradie zobrazenia musí byť rovnaké ako zo softvérového dekodéra (ten je bitovo overený na tokoch normy).
//! 2. Zoznamy referencií každého rezu sa poskladajú odznova **len z údajov, ktoré dostane karta** (8.2.4 podľa normy,
//!    napísané nezávisle od `SpravaObrazov`), a porovnajú sa so zoznamami, s ktorými dekóduje softvér.
//!
//! Výsledok toku: `ZHODA`; `MIMO` = mimo rozsahu aj pre softvér (4:2:2, 10 bitov, profil SP); `SOFTVÉR` = grafická
//! karta ho nevie (skupiny rezov, FMO) a príprava ho správne odmietla, prehrá ho softvér; `NEZHODA` = chyba.

use orchidea_h264::hw::{ObrazHw, PripravaHw, RezHw, UdalostHw};
use orchidea_h264::rez::UpravaZoznamu;
use orchidea_h264::{StavReferencie, TypRezu};
use orchidea_h264_dekoder::Dekoder;
use orchidea_hevc::nal::jednotky_annex_b;
use orchidea_jadro::Chyba;
use std::collections::HashMap;

/// Položka zoznamu: snímka, pole, číslo obrazu (PicNum alebo LongTermPicNum), dlhodobá.
type P = (u32, Option<usize>, i64, bool);

/// 8.2.4.2.5: polia zo zoznamu snímok striedavo podľa parity, od parity aktuálneho poľa.
fn striedaj(r: &[&StavReferencie], p: usize, cislo: impl Fn(&StavReferencie, usize) -> i64) -> Vec<P> {
    let rad = |q: usize| r.iter().filter(move |s| s.polia[q]).map(move |s| (*s, q)).collect::<Vec<_>>();
    let (rovnake, opacne) = (rad(p), rad(1 - p));
    let mut v = Vec::new();
    let n = rovnake.len().min(opacne.len());
    for i in 0..n {
        v.push(rovnake[i]);
        v.push(opacne[i]);
    }
    v.extend(&rovnake[n..]);
    v.extend(&opacne[n..]);
    v.into_iter().map(|(s, q)| (s.id, Some(q), cislo(s, q), s.dlhodoba)).collect()
}

fn zoznamy(o: &ObrazHw, r: &RezHw) -> [Vec<Option<P>>; 2] {
    let max = i64::from(o.sps.max_frame_num());
    let fn_akt = i64::from(o.frame_num);
    let obal = |s: &StavReferencie| {
        let f = i64::from(s.cislo);
        if s.dlhodoba || f <= fn_akt { f } else { f - max }
    };
    let poc = |s: &StavReferencie| s.poc[0].min(s.poc[1]);
    let (mut kr, mut dl): (Vec<&StavReferencie>, Vec<&StavReferencie>) =
        o.referencie.iter().partition(|s| !s.dlhodoba);
    if o.pole.is_none() {
        kr.retain(|s| s.polia == [true, true]);
        dl.retain(|s| s.polia == [true, true]);
    }
    dl.sort_by_key(|s| s.cislo);
    let b = r.hlavicka.typ == TypRezu::B;
    let akt = match o.pole {
        Some(p) => o.poc[p],
        None => o.poc[0].min(o.poc[1]),
    };
    let poradia: [Vec<&StavReferencie>; 2] = if b {
        kr.retain(|s| !s.neexistuje);
        // pole: prvé pole tej istej snímky má POC najviac rovný aktuálnemu, patrí medzi predošlé
        let pred = |s: &StavReferencie| if o.pole.is_some() { poc(s) <= akt } else { poc(s) < akt };
        let mut a: Vec<_> = kr.iter().copied().filter(|s| pred(s)).collect();
        let mut c: Vec<_> = kr.iter().copied().filter(|s| !pred(s)).collect();
        a.sort_by_key(|s| -i64::from(poc(s)));
        c.sort_by_key(|s| poc(s));
        [a.iter().chain(&c).copied().collect(), c.iter().chain(&a).copied().collect()]
    } else {
        kr.sort_by_key(|s| -obal(s));
        [kr, Vec::new()]
    };
    let mut vysledok = [Vec::new(), Vec::new()];
    let mut povodne: [Vec<P>; 2] = [Vec::new(), Vec::new()];
    for l in 0..=usize::from(b) {
        povodne[l] = match o.pole {
            None => poradia[l].iter().chain(&dl).map(|s| (s.id, None, obal(s), s.dlhodoba)).collect(),
            Some(p) => {
                // 8-29 až 8-32: číslo poľa rovnakej parity je nepárne
                let cislo = |s: &StavReferencie, q: usize| 2 * obal(s) + i64::from(q == p);
                let mut v = striedaj(&poradia[l], p, cislo);
                v.extend(striedaj(&dl, p, cislo));
                v
            }
        };
    }
    if b && povodne[1].len() > 1 && povodne[0] == povodne[1] {
        povodne[1].swap(0, 1);
    }
    let (akt_cislo, max_cislo) = if o.pole.is_some() { (2 * fn_akt + 1, 2 * max) } else { (fn_akt, max) };
    for l in 0..=usize::from(b) {
        let n = r.hlavicka.referencii[l] as usize;
        let vsetky = povodne[l].clone();
        // najsť sa musí aj obraz, ktorý sa do počiatočného zoznamu B nedostal (neexistujúca snímka)
        let mut z: Vec<Option<P>> = povodne[l].iter().copied().map(Some).collect();
        z.resize(n, None);
        let mut pred = akt_cislo;
        for (i, u) in r.hlavicka.upravy[l].iter().enumerate() {
            let (hladane, dlhe) = match *u {
                UpravaZoznamu::Odcitaj(d) | UpravaZoznamu::Pripocitaj(d) => {
                    let d = i64::from(d) + 1;
                    pred += if matches!(u, UpravaZoznamu::Odcitaj(_)) { -d } else { d };
                    pred = pred.rem_euclid(max_cislo);
                    (if pred > akt_cislo { pred - max_cislo } else { pred }, false)
                }
                UpravaZoznamu::Dlhodoby(c) => (i64::from(c), true),
            };
            let Some(x) = vsetky.iter().copied().find(|x| x.2 == hladane && x.3 == dlhe) else { continue };
            if i < n {
                z.insert(i, Some(x));
                let mut k = 0;
                z.retain(|y| {
                    k += 1;
                    k - 1 <= i || y.is_none_or(|y| (y.0, y.1) != (x.0, x.1))
                });
                z.resize(n, None);
            }
        }
        vysledok[l] = z;
    }
    vysledok
}

#[derive(Default)]
struct Pocty {
    obrazov: usize,
    poli: usize,
    rezov: usize,
    zoznamov: usize,
    zle: usize,
}

fn over(o: &ObrazHw, p: &mut Pocty) {
    p.obrazov += 1;
    p.poli += usize::from(o.pole.is_some());
    for r in &o.rezy {
        p.rezov += 1;
        if !r.hlavicka.typ.medzi() {
            continue;
        }
        let nase = zoznamy(o, r).map(|z| z.into_iter().map(|x| x.map(|x| (x.0, x.1))).collect::<Vec<_>>());
        let ma =
            r.zoznamy.clone().map(|z| z.into_iter().map(|x| x.map(|x| (x.id, x.parita))).collect::<Vec<_>>());
        p.zoznamov += 1;
        if nase != ma {
            p.zle += 1;
            if p.zle <= 3 {
                eprintln!(
                    "  paket {} {:?} pole {:?} frame_num {} poc {:?}\n    karta {nase:?}\n    softvér {ma:?}\n    {:?}",
                    o.id_paketu, r.hlavicka.typ, o.pole, o.frame_num, o.poc, o.referencie
                );
            }
        }
    }
}

fn main() {
    let mut chyb = 0;
    for subor in std::env::args().skip(1) {
        let tok = std::fs::read(&subor).expect("vstup");
        let nal = jednotky_annex_b(&tok);
        let mut sw = Dekoder::na_prehravanie();
        let mut poradie_sw = Vec::new();
        for (i, n) in nal.iter().enumerate() {
            poradie_sw.extend(sw.nal_s_id(n, i as u64).iter().map(|o| o.id_paketu()));
        }
        poradie_sw.extend(sw.koniec().iter().map(|o| o.id_paketu()));
        let mut hw = PripravaHw::nova();
        let (mut p, mut u, mut pakety, mut poradie) =
            (Pocty::default(), Vec::new(), HashMap::new(), Vec::new());
        let (mut mimo, mut odmietnute) = (0, 0);
        for i in 0..=nal.len() {
            if let Some(n) = nal.get(i) {
                let e = hw.nal(n, i as u64, &mut u);
                mimo += usize::from(e.is_err());
                // rez (typy 1 až 5) alebo sekvenčná sada, ktorú príprava odmietla vedome
                let typ = n.first().map_or(0, |b| b & 31);
                odmietnute +=
                    usize::from(matches!(typ, 1..=5 | 7) && matches!(e, Err(Chyba::MimoRozsahu(_))));
            } else {
                hw.koniec(&mut u);
            }
            for x in u.drain(..) {
                match x {
                    UdalostHw::Dekoduj(o) => {
                        if !o.druhe_pole {
                            pakety.insert(o.id, o.id_paketu);
                        }
                        over(&o, &mut p);
                    }
                    UdalostHw::Vystup(id) => poradie.push(pakety.get(&id).copied()),
                    UdalostHw::Vytvor(_) => {}
                    UdalostHw::Uvolni(id) => {
                        pakety.remove(&id);
                    }
                }
            }
        }
        let rovnake = poradie == poradie_sw;
        let ok = rovnake && p.zle == 0 && !poradie.is_empty() && pakety.is_empty();
        let vysledok = match (ok, odmietnute > 0, poradie_sw.is_empty()) {
            (true, false, _) => "ZHODA",
            (_, true, true) if poradie.is_empty() => "MIMO",
            (_, true, false) if p.zle == 0 => "SOFTVÉR",
            _ => "NEZHODA",
        };
        chyb += usize::from(vysledok == "NEZHODA");
        println!(
            "{} {} · obrazov {} (polí {}) · rezov {} · zoznamov {} (iných {}) · poradie {} ({} snímok, softvér {}) · chýb {mimo}",
            vysledok,
            subor.rsplit('/').next().unwrap_or_default(),
            p.obrazov,
            p.poli,
            p.rezov,
            p.zoznamov,
            p.zle,
            if rovnake { "rovnaké" } else { "INÉ" },
            poradie.len(),
            poradie_sw.len(),
        );
        if !rovnake
            && let Some(i) =
                (0..poradie.len().max(poradie_sw.len())).find(|&i| poradie.get(i) != poradie_sw.get(i))
        {
            eprintln!("  prvý rozdiel na mieste {i}: {:?} / softvér {:?}", poradie.get(i), poradie_sw.get(i));
        }
    }
    std::process::exit(i32::from(chyb > 0));
}
