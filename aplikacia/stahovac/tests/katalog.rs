//! Katalóg Xtream a sieť aplikácie proti skúšobnému serveru na 127.0.0.1 (vymyslené odpovede): overenie účtu,
//! zoznamy, vyrovnávacia pamäť (druhé čítanie bez požiadavky), heslo nie je v súboroch pamäte, sťahovanie
//! s pokračovaním cez `SietOrchidea` a vždy najviac jedno spojenie.

mod skusobny;

use lyra_iptv::xtream::DruhObsahu;
use orchidea_stahovac::katalog::Katalog;
use orchidea_stahovac::siet::SietOrchidea;
use orchidea_stahovac::ucet::Ucet;
use skusobny::{HESLO, MENO, Odpoved, Server, T, den, sluzba};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

fn priecinok(meno: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("orchidea-stahovac-{meno}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn hodiny() -> i64 {
    T
}

fn katalog(s: &Server, pamat: &std::path::Path) -> Katalog {
    let u = Ucet::novy(&s.adresa(), MENO, HESLO).unwrap();
    let mut k = Katalog::novy(&u, pamat);
    k.hodiny = hodiny;
    k
}

#[test]
fn ucet_zoznamy_a_pamat() {
    let s = Server::spusti(sluzba);
    let d = priecinok("katalog");
    let mut k = katalog(&s, &d);
    let st = k.over_ucet().unwrap();
    assert_eq!(st.aktivny_do, Some(1_830_211_200));
    assert!(!st.obsadeny);
    assert_eq!(st.posun_servera_min, Some(60));

    let kat = k.kategorie(DruhObsahu::Filmy).unwrap();
    assert_eq!(kat.len(), 2);
    let filmy = k.filmy(Some("10")).unwrap();
    assert_eq!(filmy.iter().map(|f| f.id).collect::<Vec<_>>(), [501, 502]);
    assert_eq!(filmy[0].rok, Some(2001));
    let f = k.film(&filmy[0]).unwrap();
    assert_eq!((f.trvanie_s, f.jazyky.clone()), (Some(5400), vec!["slo".to_string()]));
    let ser = k.serialy(Some("20")).unwrap();
    let diely = k.diely(&ser[0]).unwrap();
    assert_eq!(diely.serie(), [1, 2]);
    assert_eq!(diely.diely.len(), 3);
    let st = k.stanice_s_archivom().unwrap();
    assert_eq!(st.len(), 1, "len stanice s archívom");
    assert_eq!((st[0].id, st[0].archiv_dni), (42, 3));
    let prog = k.program(42).unwrap();
    assert_eq!(prog.len(), 3);
    assert_eq!(prog[0].nazov, "Večerná relácia", "Base64 z programu");
    assert_eq!(prog[0].zaciatok, den(2026, 12, 25) + 19 * 3600);
    let po_prvom = s.poziadavky().len();
    assert_eq!(k.poziadaviek as usize, po_prvom);

    // druhé čítanie (aj nový katalóg – pamäť je na disku) bez požiadavky na server
    let mut k2 = katalog(&s, &d);
    assert_eq!(k2.kategorie(DruhObsahu::Filmy).unwrap(), kat);
    assert_eq!(k2.filmy(Some("10")).unwrap(), filmy);
    assert_eq!(k2.film(&filmy[0]).unwrap(), f);
    assert_eq!(k2.diely(&ser[0]).unwrap(), diely);
    assert_eq!(k2.stanice_s_archivom().unwrap(), st);
    assert_eq!(k2.program(42).unwrap().len(), 3);
    assert_eq!(s.poziadavky().len(), po_prvom, "všetko z vyrovnávacej pamäte");
    assert_eq!(k2.poziadaviek, 0);

    // na príkaz sa zoznam obnoví zo servera
    k2.obnov_vsetko();
    k2.kategorie(DruhObsahu::Filmy).unwrap();
    assert_eq!(s.poziadavky().len(), po_prvom + 1);

    // heslo ani meno účtu nie sú v žiadnom súbore pamäte (služba ich posiela v odpovedi účtu a v direct_source)
    for e in std::fs::read_dir(&d).unwrap() {
        let t = std::fs::read_to_string(e.unwrap().path()).unwrap();
        assert!(!t.contains(HESLO), "heslo v pamäti");
        assert!(!t.contains(MENO), "meno účtu v pamäti");
    }
    assert_eq!(s.naraz_najviac.load(Ordering::SeqCst), 1, "vždy len jedno spojenie");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn odmietnute_prihlasenie() {
    let s = Server::spusti(sluzba);
    let d = priecinok("odmietnute");
    let u = Ucet::novy(&s.adresa(), MENO, "zle-heslo").unwrap();
    let e = Katalog::novy(&u, &d).over_ucet().unwrap_err();
    assert!(matches!(e, lyra_iptv::Chyba::Prihlasenie(_)));
    assert!(!format!("{e} {e:?}").contains("zle-heslo"));
}

#[test]
fn stiahnutie_s_pokracovanim_cez_siet_aplikacie() {
    let obsah: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    let o2 = obsah.clone();
    let s = Server::spusti(move |p, poradie| {
        assert!(p.cesta.starts_with(&format!("/movie/{MENO}/{HESLO}/")));
        match (poradie, p.range.as_deref()) {
            // prvá odpoveď sa preruší v polovici
            (0, None) => {
                Odpoved { stav: 200, telo: o2.clone(), odrezat_po: Some(120_000), ..Odpoved::default() }
            }
            (_, Some(r)) => {
                let od: usize = r.trim_start_matches("bytes=").trim_end_matches('-').parse().unwrap();
                Odpoved { stav: 206, telo: o2[od..].to_vec(), ..Odpoved::default() }
                    .s("Content-Range", &format!("bytes {od}-{}/{}", o2.len() - 1, o2.len()))
            }
            _ => Odpoved { stav: 500, ..Odpoved::default() },
        }
    });
    let d = priecinok("stiahnutie");
    std::fs::create_dir_all(&d).unwrap();
    let u = Ucet::novy(&s.adresa(), MENO, HESLO).unwrap();
    // H471: MKV a MP4 sa po stiahnutí prebaľujú – surové skúšobné bajty len ako formát, ktorý ostáva bez zmeny (AVI)
    let f = orchidea_stahovac::rozpracovane::film(502, "Druhý film", None, Some("avi".into()));
    let plan = lyra_stiahnutie::plan_filmu(&u.prihlasenie(), &f);
    let volby = lyra_stiahnutie::VolbyStahovania { pauza_po_preruseni_ms: 10, ..Default::default() };
    let (zrus, pauza) = (AtomicBool::new(false), AtomicBool::new(false));
    let mut udalosti = Vec::new();
    let h = lyra_stiahnutie::stiahni(&mut SietOrchidea::nova(), &plan, &d, &volby, &zrus, &pauza, &mut |u| {
        udalosti.push(format!("{u:?}"))
    })
    .unwrap();
    assert_eq!(std::fs::read(&h.subor).unwrap(), obsah);
    assert_eq!(h.subor.file_name().unwrap(), "Druhý film.avi");
    let p = s.poziadavky();
    assert_eq!(p.len(), 2);
    assert_eq!(p[1].range.as_deref(), Some("bytes=120000-"), "pokračovanie od prerušenia");
    assert_eq!(s.naraz_najviac.load(Ordering::SeqCst), 1);
    assert!(!udalosti.join("\n").contains(HESLO), "udalosti bez hesla");
    assert!(!h.zhrnutie.riadok().contains("film"), "riadok denníka bez názvu");
    let _ = std::fs::remove_dir_all(&d);
}
