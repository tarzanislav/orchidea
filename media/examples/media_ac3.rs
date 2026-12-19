//! Dekódovanie AC-3 (L9) – nástroj rozhodcu `media/nastroje/over_ac3.py`.
//!
//! - `media_ac3 <súbor.ac3> [výstup.f32]` – elementárny tok AC-3: nájde rámce podľa synchronizačného slova
//!   a veľkosti (tabuľka 5.18), každý dekóduje a voliteľne zapíše prekladané f32 LE (kanály v spoločnom poradí).
//!   Na stdout `AC3 …` (pokrytie nástrojov), `ZVUK kanalov= frekvencia= vzoriek=` a `VYSLEDOK ramcov= chyb=`.
//!   Prepínače pred súborom: `--bez-ditheru` zakáže dither, `--bez-dynrng` dynamický rozsah (§7.7.1 – voľba
//!   poslucháča), `--bloky` vypíše `BLOK <n> …` (príznaky a parametre každého bloku) pred riadkom `AC3`.
//!   `--stereo` (H124): zmiešanie na stereo pred IMDCT (`DekoderAc3::dekoduj_ramec_stereo`) koeficientmi
//!   `hdmi::zmiesanie_stereo` podľa rozloženia rámca – výstup 2 kanály; na stdout aj `ZMIESANIE l,p l,p …`
//!   (koeficienty kanálov prvého rámca v spoločnom poradí – rozhodca nimi zmieša dekódovanie všetkých kanálov).
//!   `--stereo-tok` (H332): to isté úrovňami miešania z BSI rámca (`ac3::koeficienty_stereo_toku` – ako prehrávač);
//!   pri oboch aj riadok `UROVNE stred= zadne= dialnorm= compr=` (BSI prvého rámca).
//! - `media_ac3 --uprav <vstup.ac3> <výstup.ac3> [--dither 0|1] [--blksw-kazdy N [--blksw-spolu] |
//!   --blksw-zoznam blok:kanál,… | --blksw-pridaj blok:kanál,…]` – prepíše bity
//!   dithflag a blksw v rámcoch a prepočíta crc1 a crc2 (A/52 §7.10.1); na stdout `BLKSW <blok> <kanál>` pre každý
//!   krátky blok (číslovanie blokov od začiatku toku). `--blksw-zoznam` nastaví krátke len uvedené bloky,
//!   `--blksw-pridaj` ich pridá k pôvodným. Zmena týchto bitov nemení dĺžku ani polohu
//!   ostatných polí, preto vznikne platný tok s inými nástrojmi – rozhodca ho dekóduje rovnako ako my.
//! - **H228 – E-AC-3** (`.eac3`, bsid 16): pakety = nezávislý rámec podtoku 0 a jeho závislé podtoky, dekóduje
//!   `ac3::dekoder::Ac3Dekoder` (ten istý ako v prehrávači); `--kanalov N` = výstup N kanálov (8 = 7.1 so závislými
//!   podtokmi, inak len podtok 0 – A/52 príloha E §3.8.2). `--uprav` pri E-AC-3 **vloží** bity: `--dither 0|1`
//!   zapne dithflage a vloží dithflag každému kanálu v každom bloku, `--blksw-kazdy N [--blksw-spolu]` zapne
//!   blkswe a vloží blksw; rámec sa predĺži na celé slová (výplň pred auxdata), frmsiz a CRC sa prepočítajú.
//! - **H234 – len rozbor rozhodcu pri AHT** (nikdy nie výstup prehrávača): `--rozhodca-vq4` dekóduje AHT hebap 4
//!   ako rozhodca FFmpeg (riadok tabuľky E4.4 posunutý o jeden – odchýlka rozhodcu od normy), `--oznac-aht0` dá do
//!   košov AHT bez bitov značku (rozhodca tam pridáva šum aj pri dithflag = 0) – `over_eac3.py` tie koše vynechá.
use orchidea_media::ac3::dekoder::Ac3Dekoder;
use orchidea_media::ac3::{DekoderAc3, Hlavicka, crc16};
use orchidea_media::paket::Paket;
use orchidea_media::stopa::ParametreZvuku;
use orchidea_media::zvuk::{BlokZvuku, DekoderZvuku, RozlozenieKanalov, VzorkyZvuku};
use std::io::Write;

fn ramce(d: &[u8]) -> Vec<(usize, Hlavicka)> {
    let mut v = Vec::new();
    let mut i = 0;
    while i + 7 <= d.len() {
        match Hlavicka::z_bajtov(&d[i..]) {
            Some(h) if i + h.dlzka <= d.len() => {
                v.push((i, h));
                i += h.dlzka;
            }
            Some(_) if v.last().is_some_and(|&(z, h): &(usize, Hlavicka)| z + h.dlzka == i) => {
                // hlavička hneď za posledným rámcom, ale rámec presahuje koniec súboru (skrátený súbor)
                eprintln!("posledný rámec je neúplný (súbor je skrátený)");
                break;
            }
            _ => i += 1,
        }
    }
    v
}

fn main() {
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    if a.first().map(String::as_str) == Some("--uprav") {
        uprav(&a[1..]);
        return;
    }
    let mut bez_ditheru = false;
    let mut bez_dynrng = false;
    let mut bloky = false;
    let mut podla_toku = false;
    let mut stereo = false;
    let mut kanalov_vystupu = 0usize;
    let mut rozbor = Rozbor::default();
    while let Some(p) = a.first().filter(|p| p.starts_with("--")).cloned() {
        match p.as_str() {
            "--kanalov" => {
                kanalov_vystupu = a[1].parse().expect("počet kanálov");
                a.remove(0);
            }
            "--stereo" => stereo = true,
            "--stereo-tok" => (stereo, podla_toku) = (true, true),
            "--bez-ditheru" => bez_ditheru = true,
            "--bez-dynrng" => bez_dynrng = true,
            "--bloky" => bloky = true,
            "--rozhodca-vq4" => rozbor.vq4 = true,
            "--oznac-aht0" => rozbor.aht0 = true,
            x => panic!("neznámy prepínač {x}"),
        }
        a.remove(0);
    }
    let d = std::fs::read(&a[0]).expect("súbor");
    let mut von = a.get(1).map(|c| std::io::BufWriter::new(std::fs::File::create(c).expect("výstup")));
    if ramce(&d).first().is_some_and(|(_, h)| h.eac3.is_some()) {
        let stereo = if podla_toku {
            Stereo::PodlaToku
        } else if stereo {
            Stereo::Pevne
        } else {
            Stereo::Nie
        };
        eac3(&d, von.as_mut(), bez_ditheru, bez_dynrng, bloky, stereo, kanalov_vystupu, rozbor);
        return;
    }
    let mut dek = DekoderAc3::novy();
    dek.bez_ditheru = bez_ditheru;
    dek.dynrng = !bez_dynrng;
    dek.miesanie_podla_toku = podla_toku;
    if bloky {
        dek.zaznam = Some(Vec::new());
    }
    let (mut ramcov, mut chyb, mut vzoriek, mut kanalov, mut frekvencia) = (0, 0, 0usize, 0, 0);
    let mut zmiesane = vec![0f32; 2 * 1536];
    let mut koeficienty_vypisane = false;
    for (i, h) in ramce(&d) {
        ramcov += 1;
        let vysledok = if stereo {
            let k = orchidea_media::hdmi::zmiesanie_stereo(h.rozlozenie());
            let k32: Vec<[f32; 2]> = k.iter().map(|x| [x[0] as f32, x[1] as f32]).collect();
            let v = dek
                .dekoduj_ramec_stereo(&d[i..i + h.dlzka], &k32, &mut zmiesane)
                .map(|_| vec![zmiesane[..1536].to_vec(), zmiesane[1536..].to_vec()]);
            if !koeficienty_vypisane && v.is_ok() {
                vypis_zmiesania(&dek);
                koeficienty_vypisane = true;
            }
            v
        } else {
            dek.dekoduj_ramec(&d[i..i + h.dlzka])
        };
        match vysledok {
            Ok(k) => {
                kanalov = k.len();
                frekvencia = h.frekvencia;
                vzoriek += 1536;
                if let Some(v) = von.as_mut() {
                    let mut b = Vec::with_capacity(1536 * k.len() * 4);
                    for t in 0..1536 {
                        for kanal in &k {
                            b.extend_from_slice(&kanal[t].to_le_bytes());
                        }
                    }
                    v.write_all(&b).expect("zápis");
                }
            }
            Err(e) => {
                chyb += 1;
                eprintln!("rámec {ramcov}: {e}");
            }
        }
    }
    vypis(&mut dek, None);
    println!("ZVUK kanalov={kanalov} frekvencia={frekvencia} vzoriek={vzoriek}");
    println!("VYSLEDOK ramcov={ramcov} chyb={chyb}");
}

/// H332: riadky `ZMIESANIE l,p l,p …` (koeficienty, ktorými sa zmiešal posledný rámec – kanály v spoločnom poradí)
/// a `UROVNE stred= zadne= dialnorm= compr=` (BSI posledného rámca).
fn vypis_zmiesania(dek: &DekoderAc3) {
    let t: Vec<String> = dek.posledne_zmiesanie().iter().map(|x| format!("{},{}", x[0], x[1])).collect();
    println!("ZMIESANIE {}", t.join(" "));
    let u = dek.urovne_miesania();
    println!(
        "UROVNE stred={} zadne={} dialnorm={} compr={}",
        u.stred,
        u.zadne,
        u.dialnorm,
        u.compr.map_or("-".into(), |c| c.to_string())
    );
}

/// H332: zmiešanie na stereo v nástroji – `--stereo` pevnými koeficientmi `hdmi::zmiesanie_stereo`, `--stereo-tok`
/// úrovňami z BSI rámca (ako prehrávač).
#[derive(Clone, Copy, PartialEq)]
enum Stereo {
    Nie,
    Pevne,
    PodlaToku,
}

/// Záznam blokov a riadok `AC3 …` (pokrytie nástrojov).
fn vypis(dek: &mut DekoderAc3, zavislych: Option<u64>) {
    for (i, r) in dek.zaznam.take().unwrap_or_default().iter().enumerate() {
        println!("BLOK {i} {r}");
    }
    let s = dek.statistika();
    println!(
        "AC3 ramcov={} blokov={} kratke={} vazba={} fazove={} rematrix={} d15={} d25={} d45={} opakovane={} delta={} \
         dither={} dynrng={} preskok={} lfe={} nulove={} chyby_crc={}",
        s.ramcov,
        s.blokov,
        s.kratke,
        s.vazba,
        s.fazove_priznaky,
        s.rematrix,
        s.d15,
        s.d25,
        s.d45,
        s.opakovane_exponenty,
        s.delta,
        s.dither,
        s.dynrng,
        s.preskok,
        s.lfe,
        s.nulove_rozdelenie,
        s.chyby_crc
    );
    let zavisle = zavislych.unwrap_or(s.zavisle);
    println!("EAC3 ramcov={} zavisle={zavisle} spx={} aht={} ecpl={}", s.eac3, s.spx, s.aht, s.ecpl);
}

/// H228: pakety E-AC-3 – (začiatok, dĺžka) nezávislého rámca podtoku 0 so závislými podtokmi; iné programy sa
/// preskočia.
fn pakety_eac3(d: &[u8]) -> Vec<(usize, usize, Hlavicka)> {
    let mut v: Vec<(usize, usize, Hlavicka)> = Vec::new();
    let mut program0 = false;
    for (z, h) in ramce(d) {
        let e = h.eac3.expect("E-AC-3");
        if !e.zavisly() {
            program0 = e.substreamid == 0;
            if program0 {
                v.push((z, h.dlzka, h));
            }
        } else if program0
            && let Some(p) = v.last_mut()
            && p.0 + p.1 == z
        {
            p.1 += h.dlzka;
        }
    }
    v
}

/// H234: voľby len pre rozbor rozhodcu (`over_eac3.py`) – výstup prehrávača ich nikdy nepoužíva.
#[derive(Clone, Copy, Default)]
struct Rozbor {
    /// `--rozhodca-vq4`: AHT hebap 4 ako u rozhodcu ([`DekoderAc3::odchylka_vq4_rozhodcu`]).
    vq4: bool,
    /// `--oznac-aht0`: značka v košoch AHT bez bitov ([`DekoderAc3::oznac_aht_bez_bitov`]).
    aht0: bool,
}

/// H228: dekódovanie E-AC-3 cez `Ac3Dekoder` (prehrávač) – výstup prekladané f32 LE v spoločnom poradí.
#[allow(clippy::too_many_arguments)]
fn eac3(
    d: &[u8],
    von: Option<&mut std::io::BufWriter<std::fs::File>>,
    bez_ditheru: bool,
    bez_dynrng: bool,
    bloky: bool,
    stereo: Stereo,
    kanalov_vystupu: usize,
    rozbor: Rozbor,
) {
    let pakety = pakety_eac3(d);
    let Some(&(_, _, h0)) = pakety.first() else {
        println!("VYSLEDOK ramcov=0 chyb=1");
        return;
    };
    let rozlozenie = if kanalov_vystupu > 0 {
        RozlozenieKanalov::predvolene(kanalov_vystupu as u8).expect("rozloženie")
    } else {
        h0.rozlozenie()
    };
    let parametre = ParametreZvuku {
        frekvencia: h0.frekvencia,
        kanalov: rozlozenie.kanalov() as u8,
        rozlozenie,
        bitov: None,
    };
    let mut dek = Ac3Dekoder::novy(parametre).expect("dekodér");
    dek.volby(bez_ditheru, !bez_dynrng);
    dek.dekoder_ac3().odchylka_vq4_rozhodcu = rozbor.vq4;
    dek.dekoder_ac3().oznac_aht_bez_bitov = rozbor.aht0;
    if bloky {
        dek.dekoder_ac3().zaznam = Some(Vec::new());
    }
    let podla_toku = stereo == Stereo::PodlaToku;
    let stereo = stereo != Stereo::Nie;
    if stereo {
        let k = orchidea_media::hdmi::zmiesanie_stereo(rozlozenie);
        assert!(dek.zmiesavaj_na_stereo(&k), "zmiešanie na stereo");
        dek.dekoder_ac3().miesanie_podla_toku = podla_toku;
    }
    let mut koeficienty_vypisane = !stereo;
    let (mut ramcov, mut chyb, mut vzoriek, mut kanalov) = (0, 0, 0usize, 0);
    let mut von = von;
    let mut blok = BlokZvuku::f32(h0.frekvencia, rozlozenie);
    for (z, n, h) in pakety {
        ramcov += 1;
        let paket = Paket { data: d[z..z + n].to_vec(), ..Default::default() };
        match dek.dekoduj(&paket, &mut blok) {
            Ok(()) => {
                if !koeficienty_vypisane {
                    vypis_zmiesania(dek.dekoder_ac3());
                    koeficienty_vypisane = true;
                }
                let k = blok.kanalov();
                kanalov = k;
                vzoriek += blok.ramcov;
                if let (Some(v), VzorkyZvuku::F32(data)) = (von.as_mut(), &blok.vzorky) {
                    let mut b = Vec::with_capacity(blok.ramcov * k * 4);
                    for t in 0..blok.ramcov {
                        for c in 0..k {
                            b.extend_from_slice(&data[c * blok.ramcov + t].to_le_bytes());
                        }
                    }
                    v.write_all(&b).expect("zápis");
                }
            }
            Err(e) => {
                chyb += 1;
                eprintln!("rámec {ramcov} ({} blokov): {e}", h.blokov());
                // výpadok rámca: ticho rovnakej dĺžky (dĺžka výstupu ostáva ako u rozhodcu)
                let k = if stereo { 2 } else { rozlozenie.kanalov() as usize };
                vzoriek += h.vzoriek();
                if let Some(v) = von.as_mut() {
                    v.write_all(&vec![0u8; h.vzoriek() * k * 4]).expect("zápis");
                }
            }
        }
    }
    // závislé podtoky programu 0 v súbore (dekódujú sa len pri výstupe nad 5.1 – vlastnými dekodérmi)
    let mut program0 = false;
    let mut zavislych = 0u64;
    for (_, h) in ramce(d) {
        let e = h.eac3.expect("E-AC-3");
        if !e.zavisly() {
            program0 = e.substreamid == 0;
        } else if program0 {
            zavislych += 1;
        }
    }
    vypis(dek.dekoder_ac3(), Some(zavislych));
    println!("ZVUK kanalov={kanalov} frekvencia={} vzoriek={vzoriek}", h0.frekvencia);
    println!("VYSLEDOK ramcov={ramcov} chyb={chyb}");
}

/// H228: `--uprav` pre E-AC-3 – vloží (alebo prepíše) dithflag a blksw a prepočíta frmsiz a CRC.
fn uprav_eac3(
    d: &[u8],
    dither: Option<bool>,
    blksw_kazdy: usize,
    spolu: bool,
    zoznam: &[(usize, usize)],
    pridaj: bool,
) -> Vec<u8> {
    let mut von = Vec::with_capacity(d.len() + d.len() / 8);
    let mut dek = DekoderAc3::novy();
    dek.kontrola_crc = false;
    let mut zaklad = 0usize; // číslo prvého bloku skupiny podtoku 0
    let mut blokov_skupiny = 0usize;
    for (zac, h) in ramce(d) {
        let e = h.eac3.expect("E-AC-3");
        if !e.zavisly() && e.substreamid == 0 {
            zaklad += blokov_skupiny;
            blokov_skupiny = e.blokov;
        }
        let ramec = &d[zac..zac + h.dlzka];
        let p = dek.polohy_eac3(ramec).expect("rozbor rámca E-AC-3");
        let bit = |i: usize| ramec[i >> 3] & (0x80 >> (i & 7)) != 0;
        let blkswe = bit(p.blkswe);
        let dithflage = bit(p.dithflage);
        let nove_blkswe = blkswe || blksw_kazdy > 0 || !zoznam.is_empty();
        let nove_dithflage = dithflage || dither.is_some();
        let mut bity: Vec<bool> = Vec::with_capacity(h.dlzka * 8 + 64);
        let koniec_blokov = p.koniec;
        let mut i = 0;
        let kopiruj_po = |bity: &mut Vec<bool>, i: &mut usize, po: usize| {
            while *i < po {
                bity.push(bit(*i));
                *i += 1;
            }
        };
        kopiruj_po(&mut bity, &mut i, p.blkswe);
        bity.push(nove_blkswe);
        bity.push(nove_dithflage);
        i += 2;
        for (blk, &zb) in p.bloky.iter().enumerate() {
            kopiruj_po(&mut bity, &mut i, zb);
            let blok_celkom = zaklad + blk;
            for ch in 0..p.kanalov {
                let povodny = blkswe && bit(i + ch);
                let kratky = if !zoznam.is_empty() {
                    zoznam.contains(&(blok_celkom, ch)) || (pridaj && povodny)
                } else if blksw_kazdy > 0 {
                    if spolu {
                        (blok_celkom + 2).is_multiple_of(blksw_kazdy)
                    } else {
                        (blok_celkom + ch).is_multiple_of(blksw_kazdy)
                    }
                } else {
                    povodny
                };
                if nove_blkswe {
                    bity.push(kratky);
                }
                if kratky && !e.zavisly() && e.substreamid == 0 {
                    println!("BLKSW {blok_celkom} {ch}");
                }
            }
            if blkswe {
                i += p.kanalov;
            }
            for ch in 0..p.kanalov {
                let povodny = !dithflage || bit(i + ch);
                if nove_dithflage {
                    bity.push(dither.unwrap_or(povodny));
                }
            }
            if dithflage {
                i += p.kanalov;
            }
        }
        kopiruj_po(&mut bity, &mut i, koniec_blokov);
        // výplň na celé 16-bitové slová pred zvyšok rámca (auxdata, encinfo, crc2 – merané od konca rámca)
        let zvysok = h.dlzka * 8 - koniec_blokov;
        while !(bity.len() + zvysok).is_multiple_of(16) {
            bity.push(false);
        }
        kopiruj_po(&mut bity, &mut i, h.dlzka * 8);
        let mut r = vec![0u8; bity.len() / 8];
        for (k, &b) in bity.iter().enumerate() {
            if b {
                r[k >> 3] |= 0x80 >> (k & 7);
            }
        }
        let frmsiz = r.len() / 2 - 1;
        assert!(frmsiz < 2048, "rámec po úprave je dlhší ako 4096 B");
        r[2] = (r[2] & 0xF8) | (frmsiz >> 8) as u8;
        r[3] = frmsiz as u8;
        let n = r.len();
        let c = crc16(&r[2..n - 2]);
        r[n - 2..].copy_from_slice(&c.to_be_bytes());
        assert_eq!(crc16(&r[2..]), 0);
        von.extend_from_slice(&r);
    }
    von
}

/// Prepis dithflag a blksw a nové CRC.
fn uprav(a: &[String]) {
    let mut d = std::fs::read(&a[0]).expect("vstup");
    let mut dither: Option<bool> = None;
    let mut blksw_kazdy = 0usize;
    let mut spolu = false;
    let mut zoznam: Vec<(usize, usize)> = Vec::new();
    let mut pridaj = false;
    let mut i = 2;
    while i < a.len() {
        match a[i].as_str() {
            "--dither" => dither = Some(a[i + 1] == "1"),
            "--blksw-kazdy" => blksw_kazdy = a[i + 1].parse().expect("číslo"),
            "--blksw-pridaj" => {
                pridaj = true;
                zoznam = a[i + 1]
                    .split(',')
                    .map(|p| {
                        let (b, k) = p.split_once(':').expect("blok:kanál");
                        (b.parse().expect("blok"), k.parse().expect("kanál"))
                    })
                    .collect()
            }
            "--blksw-zoznam" => {
                zoznam = a[i + 1]
                    .split(',')
                    .map(|p| {
                        let (b, k) = p.split_once(':').expect("blok:kanál");
                        (b.parse().expect("blok"), k.parse().expect("kanál"))
                    })
                    .collect()
            }
            "--blksw-spolu" => {
                spolu = true;
                i -= 1;
            }
            x => panic!("neznámy prepínač {x}"),
        }
        i += 2;
    }
    if ramce(&d).first().is_some_and(|(_, h)| h.eac3.is_some()) {
        std::fs::write(&a[1], uprav_eac3(&d, dither, blksw_kazdy, spolu, &zoznam, pridaj)).expect("výstup");
        return;
    }
    let mut dek = DekoderAc3::novy();
    let mut pocitadlo = 0usize;
    for (r, (zac, h)) in ramce(&d.clone()).into_iter().enumerate() {
        let ramec = &mut d[zac..zac + h.dlzka];
        let polohy = dek.polohy_priznakov(ramec).expect("rozbor rámca");
        for (blk, (blksw, dith)) in polohy.iter().enumerate() {
            let blok_celkom = r * 6 + blk;
            for (ch, &p) in blksw.iter().enumerate() {
                if !zoznam.is_empty() {
                    let povodny = ramec[p >> 3] & (0x80 >> (p & 7)) != 0;
                    let kratky = zoznam.contains(&(blok_celkom, ch)) || (pridaj && povodny);
                    nastav_bit(ramec, p, kratky);
                    if kratky {
                        println!("BLKSW {blok_celkom} {ch}");
                    }
                } else if blksw_kazdy > 0 {
                    pocitadlo += 1;
                    // spolu: všetky kanály bloku rovnako; inak každý kanál zvlášť (posunutý vzor)
                    let kratky = if spolu {
                        (blok_celkom + 2).is_multiple_of(blksw_kazdy)
                    } else {
                        (pocitadlo + blk + ch).is_multiple_of(blksw_kazdy)
                    };
                    nastav_bit(ramec, p, kratky);
                    if kratky {
                        println!("BLKSW {blok_celkom} {ch}");
                    }
                }
            }
            if let Some(v) = dither {
                for &p in dith {
                    nastav_bit(ramec, p, v);
                }
            }
        }
        // crc2: posledné slovo tak, aby CRC celého rámca bez synchronizačného slova bolo 0; crc1 podobne pre 5/8
        let slov = h.dlzka / 2;
        let pat = ((slov >> 1) + (slov >> 3)) * 2;
        nastav_crc1(ramec, pat);
        let n = ramec.len();
        ramec[n - 2] = 0;
        ramec[n - 1] = 0;
        let c = crc16(&ramec[2..n - 2]);
        ramec[n - 2..].copy_from_slice(&c.to_be_bytes());
        assert_eq!(crc16(&ramec[2..]), 0);
        assert_eq!(crc16(&ramec[2..pat]), 0);
    }
    std::fs::write(&a[1], d).expect("výstup");
}

fn nastav_bit(d: &mut [u8], poloha: usize, hodnota: bool) {
    let maska = 0x80u8 >> (poloha & 7);
    if hodnota {
        d[poloha >> 3] |= maska;
    } else {
        d[poloha >> 3] &= !maska;
    }
}

/// crc1 (slovo 1) tak, aby CRC bajtov 2 … 5/8 bolo nulové: CRC je lineárne v bitoch crc1 – riešenie sústavy
/// 16 × 16 nad GF(2) z vplyvu každého bitu crc1.
fn nastav_crc1(ramec: &mut [u8], pat: usize) {
    ramec[2] = 0;
    ramec[3] = 0;
    let ciel = crc16(&ramec[2..pat]);
    let mut stlpce = [0u16; 16];
    let mut nuly = vec![0u8; pat - 2];
    for (bit, s) in stlpce.iter_mut().enumerate() {
        nuly[0] = 0;
        nuly[1] = 0;
        let v = 0x8000u16 >> bit;
        nuly[..2].copy_from_slice(&v.to_be_bytes());
        *s = crc16(&nuly);
    }
    // hľadá sa x s Σ x_i · stlpce[i] = ciel (Gaussova eliminácia)
    let mut riadky: Vec<(u16, u16)> = stlpce.iter().enumerate().map(|(i, &s)| (s, 0x8000u16 >> i)).collect();
    let mut vysledok = 0u16;
    let mut zvysok = ciel;
    for bit in (0..16).rev() {
        let m = 1u16 << bit;
        if let Some(p) = riadky.iter().position(|r| r.0 & m != 0) {
            let pivot = riadky.remove(p);
            for r in riadky.iter_mut() {
                if r.0 & m != 0 {
                    r.0 ^= pivot.0;
                    r.1 ^= pivot.1;
                }
            }
            if zvysok & m != 0 {
                zvysok ^= pivot.0;
                vysledok ^= pivot.1;
            }
        }
    }
    assert_eq!(zvysok, 0, "crc1 bez riešenia");
    ramec[2..4].copy_from_slice(&vysledok.to_be_bytes());
}
