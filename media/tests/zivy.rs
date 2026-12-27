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

/// Dva segmenty s iným základom času za sebou s nespojitosťou (HLS `EXT-X-DISCONTINUITY`, RFC 8216 §4.3.2.3):
/// pred hranicou pakety ako zo súboru, za ňou tie isté pakety posunuté o jednu konštantu tak, že časová os
/// nadviaže na koniec času pred hranicou; prvý paket každej stopy za hranicou nesie `prerusenie`.
#[test]
fn nespojitost_hls_nadviaze_cas() {
    for druhy_start in [900_000_000u64, 9_000, (1 << 33) - 45_000] {
        let (a, _) = typicky(188, 3, 126_000);
        let (b, _) = typicky(188, 3, druhy_start);
        let (pa, pb) = (zo_suboru(&a), zo_suboru(&b));
        let z = ZivyZdroj::novy(1 << 20);
        assert_eq!(z.pridaj(&a), a.len());
        z.nespojitost();
        z.nespojitost(); // dvakrát na tom istom mieste = jedna nespojitosť
        assert_eq!(z.pridaj(&b), b.len());
        z.ukonci();
        let mut m = kontajner::otvor_zivy(z.clone(), Limity::default()).unwrap();
        let vsetky: Vec<Paket> = std::iter::from_fn(|| m.dalsi_paket().unwrap()).collect();
        assert_eq!(vsetky.len(), pa.len() + pb.len(), "štart {druhy_start}");
        let (pred, za) = vsetky.split_at(pa.len());
        assert_eq!(pred, &pa[..], "pred hranicou ako súbor");
        let delta = za[0].pts.unwrap() - pb[0].pts.unwrap();
        for (x, y) in za.iter().zip(&pb) {
            assert_eq!(x.pts.map(|t| t - delta), y.pts, "štart {druhy_start}");
            assert_eq!(x.dts.map(|t| t - delta), y.dts);
            assert_eq!((&x.data, x.stopa, x.klucovy, x.trvanie), (&y.data, y.stopa, y.klucovy, y.trvanie));
        }
        // súvislá os: žiadna stopa necúvne, aspoň jedna nadviaže presne na svoj koniec
        let mut presne = 0;
        for stopa in 0..m.stopy().len() {
            let koniec =
                pred.iter().filter(|p| p.stopa == stopa).filter_map(|p| Some(p.pts? + p.trvanie?)).max();
            let zaciatok = za.iter().filter(|p| p.stopa == stopa).filter_map(|p| p.pts).min();
            if let (Some(k), Some(z)) = (koniec, zaciatok) {
                assert!(z >= k, "stopa {stopa}: začiatok za hranicou {z} < koniec pred ňou {k}");
                presne += (z == k) as u32;
            }
        }
        assert!(presne >= 1, "štart {druhy_start}: žiadna stopa nenadviazala presne");
        for stopa in 0..m.stopy().len() {
            if let Some(p) = za.iter().find(|p| p.stopa == stopa) {
                assert!(p.prerusenie, "stopa {stopa}: prvý paket za hranicou má prerušenie");
            }
        }
    }
}

/// Tri segmenty s dvoma nespojitosťami po náhodných kúskoch cez malé okno (čítačka čaká na údaje):
/// každá stopa má časy rastúce bez cúvania a pakety (obsah, poradie) sú ako zo súborov za sebou.
#[test]
fn dve_nespojitosti_po_kuskoch() {
    let segmenty =
        [typicky(188, 2, 126_000).0, typicky(188, 2, 45_000).0, typicky(188, 2, (1 << 33) - 30_000).0];
    let ocak: Vec<Paket> = segmenty.iter().flat_map(|d| zo_suboru(d)).collect();
    for semienko in [1u64, 2, 3] {
        let mut n = Lcg(semienko);
        let z = ZivyZdroj::novy(64 << 10);
        let (mut seg, mut odoslane) = (0usize, 0usize);
        let mut posli = |z: &ZivyZdroj, n: &mut Lcg| {
            while seg < segmenty.len() && z.volne() > 0 {
                if odoslane == segmenty[seg].len() {
                    seg += 1;
                    odoslane = 0;
                    if seg < segmenty.len() {
                        z.nespojitost();
                    }
                    continue;
                }
                let kus = (1 + n.dalsi(20_000) as usize).min(segmenty[seg].len() - odoslane).min(z.volne());
                odoslane += z.pridaj(&segmenty[seg][odoslane..odoslane + kus]);
                if n.dalsi(3) == 0 {
                    break;
                }
            }
            if seg == segmenty.len() {
                z.ukonci();
            }
        };
        posli(&z, &mut n);
        let mut m = kontajner::otvor_zivy(z.clone(), Limity::default()).unwrap();
        let mut vsetky = Vec::new();
        loop {
            match m.dalsi_paket().unwrap() {
                Some(p) => vsetky.push(p),
                None if m.caka_na_udaje() => posli(&z, &mut n),
                None => break,
            }
        }
        assert_eq!(vsetky.len(), ocak.len(), "semienko {semienko}");
        for (a, b) in vsetky.iter().zip(&ocak) {
            assert_eq!((&a.data, a.stopa, a.klucovy), (&b.data, b.stopa, b.klucovy));
        }
        for stopa in 0..m.stopy().len() {
            let casy: Vec<i64> =
                vsetky.iter().filter(|p| p.stopa == stopa).filter_map(|p| p.dts.or(p.pts)).collect();
            assert!(casy.windows(2).all(|w| w[0] < w[1]), "stopa {stopa}: čas necúva");
        }
    }
}

/// Prúd MPEG-1 vrstvy III 128 kb/s 44,1 kHz (rámce 417/418 B, výplň ako kodér) s náhodným obsahom; voliteľne
/// značka ID3v2 na začiatku a „smetie“ medzi rámcami (strata synchronizácie).
fn mp3_prud(ramcov: usize, id3: bool, smetie: &[usize], semienko: u64) -> Vec<u8> {
    let mut r = Lcg(semienko);
    let mut d = Vec::new();
    if id3 {
        d.extend_from_slice(b"ID3\x04\x00\x00\x00\x00\x00\x14");
        d.extend_from_slice(b"TIT2\x00\x00\x00\x0a\x00\x00\x03Radio 1\x00\x00");
    }
    for k in 0..ramcov {
        if smetie.contains(&k) {
            // smetie aj s falošnými synchronizačnými bajtmi
            for i in 0..(700 + r.dalsi(3000) as usize) {
                d.push(if i % 97 == 0 { 0xFF } else { r.dalsi(256) as u8 });
            }
        }
        let vypln = (k * 3) % 49 >= 48 - 2; // približne ako 128 kb/s pri 44,1 kHz
        let mut ramec = vec![0xFF, 0xFB, 0x90 | if vypln { 2 } else { 0 }, 0x44];
        ramec.extend((4..if vypln { 418 } else { 417 }).map(|_| r.dalsi(256) as u8));
        d.extend(ramec);
    }
    d
}

fn mp3_zo_suboru(d: &[u8]) -> Vec<Paket> {
    let mut m = kontajner::otvor(PametovyZdroj::novy(d.to_vec()), Limity::default()).unwrap();
    std::iter::from_fn(|| m.dalsi_paket().unwrap()).collect()
}

/// Internetové rádio MP3 po kúskoch: tie isté pakety (obsah, čas, prerušenie) ako zo súboru – aj so značkou
/// ID3v2 na začiatku a so stratou synchronizácie (smetie s falošnými 0xFF) na hraniciach aj uprostred kúskov.
#[test]
fn zivy_mp3_po_kuskoch_ako_subor() {
    for (id3, smetie) in [(false, vec![]), (true, vec![]), (true, vec![5, 77, 78, 400])] {
        let d = mp3_prud(600, id3, &smetie, 11);
        let ocakavane = mp3_zo_suboru(&d);
        // rámec 77 medzi dvoma blokmi smetia nemá za sebou platnú hlavičku – neoverí sa a vynechá (aj v súbore)
        let (ramcov, preruseni) = if smetie.is_empty() { (600, 1) } else { (599, 4) };
        assert_eq!(ocakavane.len(), ramcov);
        assert_eq!(ocakavane.iter().filter(|p| p.prerusenie).count(), preruseni, "súbor: prerušenia");
        for (najviac_kus, semienko) in [(1u64, 1u64), (417, 2), (2000, 3), (40_000, 4)] {
            let (pakety, v_okne, _) = zivo(&d, 64 << 10, najviac_kus, semienko);
            assert_eq!(
                pakety.len(),
                ocakavane.len(),
                "ID3 {id3}, smetie {smetie:?}, kúsky do {najviac_kus} B"
            );
            for (i, (a, b)) in pakety.iter().zip(&ocakavane).enumerate() {
                assert_eq!(a, b, "paket {i}, ID3 {id3}, smetie {smetie:?}, kúsky do {najviac_kus} B");
            }
            assert!(v_okne <= 64 << 10);
        }
    }
}

/// Rámec ADTS (MPEG-4, bez CRC, LC, 44,1 kHz, 2 kanály, 1 blok) s náhodným obsahom.
fn adts_ramec(dlzka: usize, r: &mut Lcg) -> Vec<u8> {
    let mut v: Vec<u8> = (0..dlzka).map(|_| r.dalsi(256) as u8).collect();
    v[0] = 0xFF;
    v[1] = 0xF1;
    v[2] = (1 << 6) | (4 << 2);
    v[3] = (2 << 6) | ((dlzka >> 11) as u8 & 3);
    v[4] = (dlzka >> 3) as u8;
    v[5] = ((dlzka as u8 & 7) << 5) | 0x1F;
    v[6] = 0xFC;
    v
}

/// Internetové rádio AAC (ADTS, žiadosť A5 bod 4) po kúskoch: tie isté pakety ako zo súboru – aj so značkou ID3v2
/// a so smetím s falošnými synchronizáciami 0xFF 0xF1 uprostred prúdu.
#[test]
fn zivy_adts_po_kuskoch_ako_subor() {
    for (id3, smetie) in [(false, vec![]), (true, vec![9, 200, 201])] {
        let mut r = Lcg(21);
        let mut d = Vec::new();
        if id3 {
            d.extend_from_slice(b"ID3\x04\x00\x00\x00\x00\x00\x14");
            d.extend_from_slice(b"TIT2\x00\x00\x00\x0a\x00\x00\x03Radio 1\x00\x00");
        }
        for k in 0..500usize {
            if smetie.contains(&k) {
                for i in 0..(500 + r.dalsi(2000) as usize) {
                    d.push(match i % 89 {
                        0 => 0xFF,
                        1 => 0xF1,
                        _ => r.dalsi(256) as u8,
                    });
                }
            }
            let dlzka = 300 + r.dalsi(200) as usize;
            d.extend(adts_ramec(dlzka, &mut r));
        }
        let ocakavane = mp3_zo_suboru(&d);
        assert!(ocakavane.len() >= 498, "súbor: {} rámcov", ocakavane.len());
        assert!(ocakavane.iter().all(|p| p.data[..2] == [0xFF, 0xF1]));
        for (najviac_kus, semienko) in [(1u64, 1u64), (333, 2), (5000, 3)] {
            let (pakety, v_okne, _) = zivo(&d, 64 << 10, najviac_kus, semienko);
            assert_eq!(
                pakety.len(),
                ocakavane.len(),
                "ID3 {id3}, smetie {smetie:?}, kúsky do {najviac_kus} B"
            );
            for (i, (a, b)) in pakety.iter().zip(&ocakavane).enumerate() {
                assert_eq!(a, b, "paket {i}, ID3 {id3}, smetie {smetie:?}, kúsky do {najviac_kus} B");
            }
            assert!(v_okne <= 64 << 10);
        }
    }
}

/// Telo odpovede s metaúdajmi ICY (`icy-metaint`) → oddeľovač → živý zdroj → čítačka MP3: pakety ako zo
/// súboru bez metaúdajov, názvy skladieb v poradí.
#[test]
fn internetove_radio_icy() {
    use orchidea_media::icy::OddelovacIcy;
    let zvuk = mp3_prud(500, false, &[], 12);
    let ocakavane = mp3_zo_suboru(&zvuk);
    let interval = 16_000;
    let mut telo = Vec::new();
    for (k, kus) in zvuk.chunks(interval).enumerate() {
        telo.extend_from_slice(kus);
        if kus.len() == interval {
            let text = match k {
                2 => "StreamTitle='Interpret – Prvá';StreamUrl='';".to_string(),
                6 => "StreamTitle='Druhá';".to_string(),
                _ => String::new(),
            };
            let l = text.len().div_ceil(16);
            telo.push(l as u8);
            telo.extend_from_slice(text.as_bytes());
            telo.extend(std::iter::repeat_n(0u8, 16 * l - text.len()));
        }
    }
    let z = ZivyZdroj::novy(64 << 10);
    let mut icy = OddelovacIcy::novy(interval).unwrap();
    let mut r = Lcg(9);
    let mut prijate = 0;
    let mut posli = |z: &ZivyZdroj, icy: &mut OddelovacIcy| {
        // KLÍČ: zo spojenia najviac toľko, koľko je voľné v okne
        let k = (1 + r.dalsi(5000) as usize).min(telo.len() - prijate).min(z.volne());
        assert_eq!(icy.pridaj(&telo[prijate..prijate + k], z), k);
        prijate += k;
        if prijate == telo.len() {
            z.ukonci();
        }
    };
    while z.v_okne() < 32 << 10 {
        posli(&z, &mut icy);
    }
    let mut m = kontajner::otvor_zivy(z.clone(), Limity::default()).unwrap();
    let (mut pakety, mut nazvy) = (Vec::new(), Vec::new());
    loop {
        match m.dalsi_paket().unwrap() {
            Some(p) => pakety.push(p),
            None if m.caka_na_udaje() => posli(&z, &mut icy),
            None => break,
        }
        if icy.zmena() {
            nazvy.push(icy.nazov().unwrap().to_string());
        }
    }
    assert_eq!(pakety, ocakavane);
    assert_eq!(nazvy, ["Interpret – Prvá", "Druhá"]);
}

/// Segmenty fMP4 (HLS s EXT-X-MAP): inicializácia a fragmenty po kúskoch cez okno 64 KiB – aj keď je jeden `mdat`
/// väčší ako okno (150 kB), pakety sú tie isté ako zo súboru a okno sa nezaplní.
#[test]
fn zivy_fmp4_po_kuskoch_ako_subor() {
    for velkost in [10usize, 30_000] {
        let d = spolocne::mp4::fragmentovany_s(40, velkost);
        let mut m = kontajner::otvor(PametovyZdroj::novy(d.clone()), Limity::default()).unwrap();
        let ocakavane: Vec<Paket> = std::iter::from_fn(|| m.dalsi_paket().unwrap()).collect();
        assert_eq!(ocakavane.len(), 200);
        for (najviac_kus, semienko) in [(1u64, 1u64), (500, 2), (9000, 3), (70_000, 4)] {
            let (pakety, v_okne, _) = zivo(&d, 64 << 10, najviac_kus, semienko);
            assert_eq!(pakety, ocakavane, "vzorky {velkost} B, kúsky do {najviac_kus} B");
            assert!(v_okne <= 64 << 10);
        }
    }
}

/// MP4 s `moov` na začiatku a vzorkami v tabuľkách (rýchly štart) živo po kúskoch: tie isté pakety ako súbor,
/// okno 64 KiB sa nezaplní; `moov` na konci živo nejde (chyba pri otvorení).
#[test]
fn zivy_mp4_s_tabulkami() {
    use spolocne::mp4::{StopaMp4, avc1, subor};
    // 300 snímok po 1,5 – 2,5 kB (mdat ≈ 600 kB, moov malý)
    let v: Vec<(Vec<u8>, u32, i32, bool)> = (0..300u32)
        .map(|k| (vec![(k % 251) as u8; 1500 + (k as usize * 37) % 1000], 512, 0, k % 25 == 0))
        .collect();
    let stopa = |moov_na_konci: bool| {
        subor(
            &[StopaMp4 {
                id: 1,
                video: true,
                mierka: 12800,
                vzorky: v.clone(),
                vzoriek_v_kusku: 5,
                uprava: None,
                zaznam: avc1(),
            }],
            moov_na_konci,
            false,
            false,
        )
    };
    let d = stopa(false);
    assert!(d.len() > 500 << 10, "{}", d.len());
    let mut m = kontajner::otvor(PametovyZdroj::novy(d.clone()), Limity::default()).unwrap();
    let ocakavane: Vec<Paket> = std::iter::from_fn(|| m.dalsi_paket().unwrap()).collect();
    for (najviac_kus, semienko) in [(1u64, 1u64), (3000, 2), (50_000, 3)] {
        let (pakety, v_okne, _) = zivo(&d, 64 << 10, najviac_kus, semienko);
        assert_eq!(pakety, ocakavane, "kúsky do {najviac_kus} B");
        assert!(v_okne <= 64 << 10);
    }
    let na_konci = stopa(true);
    let z = ZivyZdroj::novy(64 << 10);
    z.pridaj(&na_konci[..64 << 10]);
    assert!(kontajner::otvor_zivy(z, Limity::default()).is_err());
}

/// Otvorí živý prúd z `d` (všetko naraz v okne) a prečíta pakety.
fn zivo_naraz(d: &[u8]) -> Vec<Paket> {
    let z = ZivyZdroj::novy(256 << 10);
    assert_eq!(z.pridaj(d), d.len());
    z.ukonci();
    let mut m = kontajner::otvor_zivy(z.clone(), Limity::default()).unwrap();
    std::iter::from_fn(|| m.dalsi_paket().unwrap()).collect()
}

/// Oprava 26. 12. (stanice Icecast s MP3 „nehrá“): rádio Icecast posiela prúd od ľubovoľného bajtu – začiatok uprostred
/// rámca MP3 aj ADTS sa musí nájsť (overený tromi rámcami za sebou) a pakety sú tie isté ako od najbližšieho
/// celého rámca; začiatok rozpozná aj `zivy_zvuk_pripraveny` (skoršie otvorenie rádia).
#[test]
fn zivy_zvuk_zacina_uprostred_ramca() {
    let d = mp3_prud(200, false, &[], 5);
    // hranice rámcov: 417/418 B podľa výplne
    let mut hranice = vec![0usize];
    while *hranice.last().unwrap() < 20_000 {
        let p = *hranice.last().unwrap();
        hranice.push(p + if d[p + 2] & 2 != 0 { 418 } else { 417 });
    }
    for posun in [1usize, 3, 200, 416, 417 + 5, 5_000] {
        let dalsia = *hranice.iter().find(|&&h| h >= posun).unwrap();
        let ocakavane = mp3_zo_suboru(&d[dalsia..]);
        let z = ZivyZdroj::novy(256 << 10);
        z.pridaj(&d[posun..]);
        assert!(kontajner::zivy_zvuk_pripraveny(&z), "MP3 od bajtu {posun}");
        let pakety = zivo_naraz(&d[posun..]);
        assert_eq!(pakety.len(), ocakavane.len(), "MP3 od bajtu {posun}");
        assert!(pakety.iter().zip(&ocakavane).all(|(a, b)| a.data == b.data), "MP3 od bajtu {posun}");
    }
    // ADTS od polovice rámca
    let mut r = Lcg(31);
    let mut a = Vec::new();
    let mut hranice = Vec::new();
    for _ in 0..300 {
        hranice.push(a.len());
        let dlzka = 300 + r.dalsi(200) as usize;
        a.extend(adts_ramec(dlzka, &mut r));
    }
    for posun in [1usize, 150, hranice[3] + 7] {
        let dalsia = *hranice.iter().find(|&&h| h >= posun).unwrap();
        let ocakavane = mp3_zo_suboru(&a[dalsia..]);
        let pakety = zivo_naraz(&a[posun..]);
        assert_eq!(pakety.len(), ocakavane.len(), "ADTS od bajtu {posun}");
        assert!(pakety.iter().zip(&ocakavane).all(|(x, y)| x.data == y.data), "ADTS od bajtu {posun}");
    }
}

/// Oprava 26. 12. (šum na začiatku): falošná synchronizácia v zvyšku rámca, za ktorou ide ešte jedna platná
/// hlavička, živý štart neoklame – dekódovať sa začne až od troch rámcov za sebou.
#[test]
fn zivy_start_neprijme_falosnu_synchronizaciu() {
    let pravy = mp3_prud(100, false, &[], 9);
    // dva „rámce“ 417 B s platnou hlavičkou rovnakého toku a za nimi náhodné bajty (bez tretej hlavičky)
    let mut falosne = Vec::new();
    for _ in 0..2 {
        let mut f = vec![0xFF, 0xFB, 0x90, 0x44];
        f.extend((4..417).map(|i| (i * 7 % 251) as u8 & 0x7F));
        falosne.extend(f);
    }
    falosne.extend((0..123).map(|i| (i * 13 % 127) as u8));
    let d = [falosne.clone(), pravy.clone()].concat();
    let ocakavane = mp3_zo_suboru(&pravy);
    let pakety = zivo_naraz(&d);
    assert_eq!(pakety.len(), ocakavane.len());
    assert!(pakety.iter().zip(&ocakavane).all(|(a, b)| a.data == b.data), "prvý paket je prvý pravý rámec");
    // a samotné rozpoznanie: začiatok zvuku je až za falošnými rámcami
    assert_eq!(kontajner::zaciatok_zvuku(&d).map(|(p, _)| p), Some(falosne.len()));
}
