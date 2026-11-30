//! Skúšky živého prúdu (D5): MPEG-TS po náhodných kúskoch cez [`ZivyZdroj`] musí dať **tie isté pakety bit po
//! bite** ako ten istý prúd čítaný zo súboru; okno ostane malé (uvoľňovanie, spätný tlak) a jadro prehrávania
//! pri nedostatku údajov neskončí.

mod spolocne;

use orchidea_media::prehravanie::{Prehravanie, VolbyPrehravania};
use orchidea_media::r5::SchopnostiHdmi;
use orchidea_media::ts::Ts;
use orchidea_media::zivy::ZivyZdroj;
use orchidea_media::{Kontajner, Limity, Paket, PametovyZdroj, Posun, kontajner};
use spolocne::ts::typicky;

/// Jednoduchý generátor dĺžok kúskov (pevné semienko – skúška je opakovateľná).
struct Lcg(u64);
impl Lcg {
    fn dalsi(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

fn zo_suboru(d: &[u8]) -> Vec<Paket> {
    let mut m = Ts::otvor(PametovyZdroj::novy(d.to_vec()), Limity::default()).unwrap();
    std::iter::from_fn(|| m.dalsi_paket().unwrap()).collect()
}

/// Pošle prúd po kúskoch 1 … `najviac_kus` B do okna `okno` B; po každom kúsku prečíta všetko dostupné.
fn zivo(d: &[u8], okno: usize, najviac_kus: u64, semienko: u64) -> (Vec<Paket>, usize, u64) {
    let z = ZivyZdroj::novy(okno);
    let mut r = Lcg(semienko);
    let mut odoslane = 0usize;
    // otvoriť, keď je v okne 32 KiB (v skúške; KLÍČ ≈ 1 MiB)
    while odoslane < d.len() && z.v_okne() < 32 << 10 {
        let k = (1 + r.dalsi(najviac_kus) as usize).min(d.len() - odoslane);
        odoslane += z.pridaj(&d[odoslane..odoslane + k]);
    }
    let mut m = kontajner::otvor_zivy(z.clone(), Limity::default()).unwrap();
    assert_eq!(m.trvanie_ns(), None);
    let mut pakety = Vec::new();
    let mut najviac_v_okne = 0;
    let mut cakani = 0u64;
    loop {
        while let Some(p) = m.dalsi_paket().unwrap() {
            pakety.push(p);
        }
        if !m.caka_na_udaje() {
            break; // koniec prúdu
        }
        cakani += 1;
        if odoslane == d.len() {
            z.ukonci();
            continue;
        }
        // spätný tlak: pošle sa len toľko, koľko sa zmestí
        let k = (1 + r.dalsi(najviac_kus) as usize).min(d.len() - odoslane).min(z.volne());
        assert!(k > 0, "okno plné, hoci čítačka čaká – uvoľňovanie nefunguje");
        odoslane += z.pridaj(&d[odoslane..odoslane + k]);
        najviac_v_okne = najviac_v_okne.max(z.v_okne());
    }
    assert!(m.posun(0, Posun::KlucovyPred).is_err(), "živý prúd sa neposúva");
    (pakety, najviac_v_okne, cakani)
}

#[test]
fn zivy_ts_po_kuskoch_ako_subor() {
    let (d, _) = typicky(188, 20, 126_000);
    let ocakavane = zo_suboru(&d);
    assert!(ocakavane.len() > 1000);
    for (najviac_kus, semienko) in [(1u64, 1u64), (187, 2), (1000, 3), (6000, 4), (70_000, 5)] {
        let (pakety, v_okne, cakani) = zivo(&d, 64 << 10, najviac_kus, semienko);
        assert_eq!(pakety.len(), ocakavane.len(), "kúsky do {najviac_kus} B");
        for (i, (a, b)) in pakety.iter().zip(&ocakavane).enumerate() {
            assert_eq!(a, b, "paket {i}, kúsky do {najviac_kus} B");
        }
        assert!(v_okne <= 64 << 10, "okno {v_okne}");
        assert!(cakani > 0);
    }
}

#[test]
fn zivy_m2ts_a_kratky_prud() {
    // M2TS (192 B) a prúd, ktorý skončí skôr, ako sa okno naplní
    let (d, _) = typicky(192, 3, 126_000);
    let (pakety, _, _) = zivo(&d, 1 << 20, 4000, 7);
    assert_eq!(pakety, zo_suboru(&d));
}

#[test]
fn jadro_prehravania_na_zivom_prude_neskonci() {
    let (d, _) = typicky(188, 6, 126_000);
    let z = ZivyZdroj::novy(1 << 20);
    let polovica = d.len() / 2;
    assert_eq!(z.pridaj(&d[..polovica]), polovica);
    let k = kontajner::otvor_zivy(z.clone(), Limity::default()).unwrap();
    // zvuk AAC sa nedekóduje (D4) – prehráva sa len obraz
    let mut p = Prehravanie::otvor(k, &SchopnostiHdmi::default(), &VolbyPrehravania::default()).unwrap();
    assert_eq!(p.info().trvanie_ns, None);
    let mut prvych = 0;
    while p.dalsi_paket_videa().unwrap().is_some() {
        prvych += 1;
    }
    let s = p.stav(0);
    assert!(s.caka_na_udaje && !s.koniec_videa, "polovica prúdu nie je koniec: {s:?}");
    assert!(prvych > 0);
    // zvyšok prúdu príde, prúd skončí
    assert_eq!(z.pridaj(&d[polovica..]), d.len() - polovica);
    z.ukonci();
    let mut vsetkych = prvych;
    while p.dalsi_paket_videa().unwrap().is_some() {
        vsetkych += 1;
    }
    let s = p.stav(0);
    assert!(!s.caka_na_udaje && s.koniec_videa, "{s:?}");
    assert_eq!(vsetkych, 150, "6 s × 25 snímok");
}
