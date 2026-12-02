//! Meranie rýchlosti banky filtrov AAC (D4b-3): čas jedného rámca kanála (1024 vzoriek) pre sekvencie okien.
//! Výsledok je tabuľka v Markdowne pre súhrn CI. Podiel „reálneho času“ = čas rámca / 21,33 ms (1024 vzoriek
//! pri 48 kHz) – koľko jedného jadra zaberie jeden kanál.
use orchidea_aac_dekoder::banka::{BankaFiltrov, DLZKA_RAMCA, Imdct, SekvenciaOkien, TvarOkna};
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

fn main() {
    let ramcov = 2000;
    let mut nahoda = Nahoda::zo_semienka(7);
    let mut spektrum = [0.0f32; DLZKA_RAMCA];
    for x in spektrum.iter_mut() {
        *x = nahoda.v_rozsahu(-20000.0, 20000.0) as f32;
    }
    let mut banka = BankaFiltrov::novy();
    let mut vystup = [0.0f32; DLZKA_RAMCA];
    let realny_cas_ns = DLZKA_RAMCA as f64 / 48_000.0 * 1e9;

    println!(
        "| AAC banka filtrov (D4b-3) – {} | ns/rámec | rámcov/s | jadro na kanál 48 kHz |",
        std::env::consts::ARCH
    );
    println!("|---|---|---|---|");
    let riadok = |meno: &str, ns: f64| {
        println!("| {meno} | {ns:.0} | {:.0} | {:.3} % |", 1e9 / ns, 100.0 * ns / realny_cas_ns);
    };
    for (meno, sekvencia, tvar) in [
        ("ONLY_LONG, sínus", SekvenciaOkien::LenDlhe, TvarOkna::Sinus),
        ("ONLY_LONG, KBD", SekvenciaOkien::LenDlhe, TvarOkna::Kbd),
        ("EIGHT_SHORT, KBD", SekvenciaOkien::OsemKratkych, TvarOkna::Kbd),
    ] {
        let ns = meraj(ramcov, || {
            banka.syntetizuj(black_box(&spektrum), sekvencia, tvar, &mut vystup);
            black_box(&vystup);
        });
        riadok(meno, ns);
    }
    let postupnost = [
        SekvenciaOkien::LenDlhe,
        SekvenciaOkien::DlheStart,
        SekvenciaOkien::OsemKratkych,
        SekvenciaOkien::DlheStop,
    ];
    let mut i = 0;
    let ns = meraj(ramcov, || {
        banka.syntetizuj(black_box(&spektrum), postupnost[i % 4], TvarOkna::Kbd, &mut vystup);
        black_box(&vystup);
        i += 1;
    });
    riadok("prechody long → start → 8 short → stop", ns);
    let imdct = Imdct::nova(2 * DLZKA_RAMCA);
    let mut y = vec![0.0f32; 2 * DLZKA_RAMCA];
    let ns = meraj(ramcov, || {
        imdct.transformuj(black_box(&spektrum), &mut y);
        black_box(&y);
    });
    riadok("samotná IMDCT 2048 (bez okna)", ns);
}
