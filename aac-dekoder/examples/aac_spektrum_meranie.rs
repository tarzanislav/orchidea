//! Meranie rýchlosti nástrojov spektra AAC (D4b-2): čas jedného rámca (1024 koeficientov) pre inverznú
//! kvantizáciu, M/S a intenzitu, PNS a TNS. Hranice pásiem sú syntetické (šírky 4, 8, 16 … – tabuľky
//! prídu z N2203), na rýchlosť to vplyv nemá. Výsledok je tabuľka v Markdowne pre súhrn CI; podiel
//! „reálneho času“ = čas rámca / 21,33 ms (1024 vzoriek pri 48 kHz).
use orchidea_aac_dekoder::banka::DLZKA_RAMCA;
use orchidea_aac_dekoder::spektrum::{
    FilterTns, GeneratorSumu, LimityTns, MsMaska, OknoTns, Pasmo, Rozlozenie, SkupinyOkien, dopln_sum,
    dopln_sum_par, inverzne_kvantuj, stereo, tns,
};
use orchidea_jadro::nahoda::Nahoda;
use std::hint::black_box;
use std::time::Instant;

/// Najlepší z 5 pokusov, každý `ramcov` volaní – ns na volanie.
fn meraj(ramcov: usize, mut f: impl FnMut()) -> f64 {
    let mut najlepsi = f64::MAX;
    for _ in 0..5 {
        let t = Instant::now();
        for _ in 0..ramcov {
            f();
        }
        najlepsi = najlepsi.min(t.elapsed().as_secs_f64() * 1e9 / ramcov as f64);
    }
    najlepsi
}

/// Syntetické hranice pásiem do `dlzka` (šírka sa zdvojnásobí po každých 8 hraniciach).
fn hranice(dlzka: u16) -> Vec<u16> {
    let mut h = vec![0u16];
    let mut sirka = 4u16;
    while *h.last().unwrap() < dlzka {
        h.push((*h.last().unwrap() + sirka).min(dlzka));
        if h.len() % 8 == 0 {
            sirka *= 2;
        }
    }
    h
}

/// Filter TNS daného rádu s 4-bitovými indexmi 3, −2, 1, −1, 2, 0, … (dvojkový doplnok).
fn filter(rad: u8, dlzka: u8) -> FilterTns {
    let mut f = FilterTns { dlzka, rad, ..FilterTns::default() };
    let indexy = [3i8, -2, 1, -1, 2, 0];
    for (c, i) in f.koeficienty.iter_mut().zip(indexy.iter().cycle()) {
        *c = (*i as u8) & 15;
    }
    f
}

fn main() {
    let ramcov = 2000;
    let mut nahoda = Nahoda::zo_semienka(8);
    let realny_cas_ns = DLZKA_RAMCA as f64 / 48_000.0 * 1e9;
    let hd = hranice(1024);
    let hk = hranice(128);
    let dlhe = Rozlozenie::dlhe(&hd, hd.len() - 1).unwrap();
    let kratke = Rozlozenie::nove(SkupinyOkien::kratke(&[3, 1, 4]).unwrap(), &hk, hk.len() - 1).unwrap();

    let mut q = [0i32; DLZKA_RAMCA];
    for v in q.iter_mut() {
        *v = (nahoda.normalne() * 6.0) as i32;
    }
    let normalne = |rozlozenie: &Rozlozenie<'_>, nahoda: &mut Nahoda| -> Vec<Pasmo> {
        (0..rozlozenie.pocet_udajov())
            .map(|_| Pasmo::Normalne { sf: 90 + nahoda.mensie_ako(40) as i16 })
            .collect()
    };
    let pasma_d = normalne(&dlhe, &mut nahoda);
    let pasma_k = normalne(&kratke, &mut nahoda);
    // pravý kanál páru: dolná polovica pásiem M/S, horná intenzita
    let pasiem = dlhe.pocet_pasiem();
    let prave: Vec<Pasmo> =
        (0..pasiem)
            .map(|b| {
                if b < pasiem / 2 {
                    pasma_d[b]
                } else {
                    Pasmo::Intenzita { poloha: 3, protifaza: b % 2 == 0 }
                }
            })
            .collect();
    let sum: Vec<Pasmo> = (0..pasiem).map(|b| Pasmo::Sum { energia: 100 + b as i16 }).collect();
    let ms: Vec<bool> = (0..pasiem).map(|b| b % 3 != 0).collect();

    let (mut l, mut p) = ([0.0f32; DLZKA_RAMCA], [0.0f32; DLZKA_RAMCA]);
    let (mut gl, mut gp) = (GeneratorSumu::pre_kanal(0), GeneratorSumu::pre_kanal(1));
    let jeden = |f: FilterTns| OknoTns {
        rozlisenie: 4,
        pocet_filtrov: 1,
        filtre: [f, FilterTns::default(), FilterTns::default()],
    };
    let okno_dlhe = [jeden(filter(12, 40))];
    let okna_kratke = [jeden(filter(7, 18)); 8];
    let num_swb_d = dlhe.pocet_pasiem_okna();
    let num_swb_k = kratke.pocet_pasiem_okna();

    println!(
        "| AAC nástroje spektra (D4b-2) – {} | ns/rámec | rámcov/s | jadro na kanál 48 kHz |",
        std::env::consts::ARCH
    );
    println!("|---|---|---|---|");
    let riadok = |meno: &str, ns: f64| {
        println!("| {meno} | {ns:.0} | {:.0} | {:.3} % |", 1e9 / ns, 100.0 * ns / realny_cas_ns);
    };
    let ns = meraj(ramcov, || {
        inverzne_kvantuj(black_box(&q), &dlhe, &pasma_d, &mut l).unwrap();
        black_box(&l);
    });
    riadok("inverzná kvantizácia, dlhé okno", ns);
    let ns = meraj(ramcov, || {
        inverzne_kvantuj(black_box(&q), &kratke, &pasma_k, &mut l).unwrap();
        black_box(&l);
    });
    riadok("inverzná kvantizácia, 8 krátkych (3 skupiny)", ns);
    // vstup sa pred každým volaním obnoví (opakované M/S a TNS na mieste by hodnoty rozkmitali)
    let (mut l0, mut p0) = ([0.0f32; DLZKA_RAMCA], [0.0f32; DLZKA_RAMCA]);
    inverzne_kvantuj(&q, &dlhe, &pasma_d, &mut l0).unwrap();
    inverzne_kvantuj(&q, &dlhe, &prave, &mut p0).unwrap();
    let ns = meraj(ramcov, || {
        l.copy_from_slice(&l0);
        p.copy_from_slice(&p0);
        stereo(&mut l, &mut p, &dlhe, &pasma_d, &prave, MsMaska::Pasma(&ms)).unwrap();
        black_box((&l, &p));
    });
    riadok("M/S + intenzita (pár, s obnovením vstupu)", ns);
    let ns = meraj(ramcov, || {
        dopln_sum(&mut l, &dlhe, &sum, &mut gl).unwrap();
        black_box(&l);
    });
    riadok("PNS, celé spektrum šum", ns);
    let ns = meraj(ramcov, || {
        l.copy_from_slice(&l0);
        tns(&mut l, &dlhe, LimityTns::lc_dlhe(num_swb_d as u16), &okno_dlhe).unwrap();
        black_box(&l);
    });
    riadok("TNS dlhé okno, rád 12, 1024 čiar (s obnovením vstupu)", ns);
    let ns = meraj(ramcov, || {
        l.copy_from_slice(&l0);
        tns(&mut l, &kratke, LimityTns::lc_kratke(num_swb_k as u16), &okna_kratke).unwrap();
        black_box(&l);
    });
    riadok("TNS 8 krátkych, rád 7 (s obnovením vstupu)", ns);
    let ns = meraj(ramcov, || {
        inverzne_kvantuj(black_box(&q), &dlhe, &pasma_d, &mut l).unwrap();
        inverzne_kvantuj(black_box(&q), &dlhe, &prave, &mut p).unwrap();
        dopln_sum_par(&mut l, &mut p, &dlhe, &pasma_d, &prave, MsMaska::Pasma(&ms), &mut gl, &mut gp)
            .unwrap();
        stereo(&mut l, &mut p, &dlhe, &pasma_d, &prave, MsMaska::Pasma(&ms)).unwrap();
        tns(&mut l, &dlhe, LimityTns::lc_dlhe(num_swb_d as u16), &okno_dlhe).unwrap();
        tns(&mut p, &dlhe, LimityTns::lc_dlhe(num_swb_d as u16), &okno_dlhe).unwrap();
        black_box((&l, &p));
    });
    riadok("celý reťazec páru (2 × kvantizácia, PNS, stereo, 2 × TNS)", ns);
}
