//! Skúšky plánu sťahovania (H467): okno archívu, kontrola archívu, posun servera, poradie kandidátov, VOD podľa
//! prípony a bezpečné meno súboru. Len vymyslené hodnoty a 127.0.0.1.

use lyra_iptv::{DielXtream, FilmXtream, PrihlasenieXtream, Relacia};
use lyra_stiahnutie::plan::{NAJDLHSIE_MENO_BAJTOV, NAJDLHSIE_MENO_ZNAKOV, datum_mena};
use lyra_stiahnutie::{
    ChybaPlanu, DruhStiahnutia, Forma, Spracovanie, VolbyArchivu, bezpecne_meno, plan_archivu, plan_dielu,
    plan_filmu,
};

fn prihlasenie() -> PrihlasenieXtream {
    PrihlasenieXtream::nove("http://127.0.0.1:8080", "skusobny", "heslo123")
}

/// 26. 12. 2026 20:00:00 UTC
const T0: i64 = 1_798_315_200;

fn relacia(zaciatok: i64, koniec: Option<i64>) -> Relacia {
    Relacia {
        kanal: "k1".into(),
        zaciatok,
        koniec,
        nazov: "Večerná relácia: diel 2/3".into(),
        podnazov: None,
        popis: None,
        kategorie: Vec::new(),
        epizoda: None,
        ikona: None,
        archiv: true,
    }
}

#[test]
fn okno_archivu_a_orezanie() {
    // relácia 20:15:30 – 21:00, predstih 5 min a presah 10 min (predvolené), teraz o deň neskôr
    let r = relacia(T0 + 930, Some(T0 + 3600));
    let p = plan_archivu(&prihlasenie(), 42, 3, &r, T0 + 86_400, &VolbyArchivu::default()).unwrap();
    assert_eq!(p.druh, DruhStiahnutia::Archiv);
    assert_eq!(p.spracovanie, Spracovanie::Prebalenie);
    let o = p.okno.unwrap();
    // 20:10:30 → nadol na 20:10:00; koniec 21:10 → 60 minút
    assert_eq!(o.zaciatok, T0 + 600);
    assert_eq!(o.dlzka_min, 60);
    assert_eq!(o.koniec, T0 + 4200);
    assert_eq!(o.start, o.zaciatok, "bez posunu servera");
    let rez = p.orezanie.unwrap();
    assert_eq!(rez.zaciatok_s, 330.0);
    assert_eq!(rez.koniec_s, 330.0 + 2670.0, "koniec od začiatku záznamu = predstih + dĺžka relácie");
    assert!(p.kandidati[0].adresa.odkaz().contains("/60/2026-12-26:20-10/42.ts"));
    assert_eq!(p.meno_suboru, "Večerná relácia diel 2 3 2026-12-26 20-15.mkv");
    assert_eq!(p.datum_unix_s, Some(T0 + 930));
    assert_eq!(p.kluc, format!("archiv:42:{}", T0 + 930));

    // vlastné okno: bez predstihu, presah 2 min
    let v = VolbyArchivu { predstih_s: 0, presah_s: 120, ..VolbyArchivu::default() };
    let r = relacia(T0, Some(T0 + 1800));
    let p = plan_archivu(&prihlasenie(), 42, 3, &r, T0 + 86_400, &v).unwrap();
    let o = p.okno.unwrap();
    assert_eq!((o.zaciatok, o.dlzka_min), (T0, 32));
    assert_eq!(p.orezanie.unwrap().zaciatok_s, 0.0);

    // relácia práve skončila: presah sa skráti na „teraz“
    let p = plan_archivu(&prihlasenie(), 42, 3, &r, T0 + 1860, &v).unwrap();
    assert_eq!(p.okno.unwrap().dlzka_min, 31);
}

#[test]
fn archiv_kontroly() {
    let p = prihlasenie();
    let v = VolbyArchivu::default();
    let r = relacia(T0, Some(T0 + 3600));
    assert_eq!(plan_archivu(&p, 1, 0, &r, T0 + 7200, &v), Err(ChybaPlanu::BezArchivu));
    assert_eq!(plan_archivu(&p, 1, 2, &r, T0 - 60, &v), Err(ChybaPlanu::Nevysielana));
    assert_eq!(plan_archivu(&p, 1, 2, &r, T0 + 600, &v), Err(ChybaPlanu::Bezi { do_konca_s: 3000 }));
    assert_eq!(plan_archivu(&p, 1, 2, &r, T0 + 2 * 86_400 + 1, &v), Err(ChybaPlanu::MimoArchivu));
    assert_eq!(plan_archivu(&p, 1, 2, &relacia(T0, None), T0 + 7200, &v), Err(ChybaPlanu::BezKonca));
    assert_eq!(plan_archivu(&p, 1, 2, &relacia(T0, Some(T0)), T0 + 7200, &v), Err(ChybaPlanu::BezKonca));
    // tesne na hrane archívu: predstih by bol pred začiatkom archívu → okno začne pri archíve
    let teraz = T0 + 2 * 86_400 - 90;
    let pl = plan_archivu(&p, 1, 2, &r, teraz, &v).unwrap();
    let o = pl.okno.unwrap();
    assert!(o.zaciatok >= teraz - 2 * 86_400 && o.zaciatok <= T0, "{o:?}");
    assert_eq!(o.zaciatok % 60, 0);
    assert!(ChybaPlanu::MimoArchivu.to_string().contains("archív"));
}

#[test]
fn posun_servera() {
    // server žije v pásme UTC+1: start v adrese je o 60 minút neskôr, okno (UTC) ostáva
    let v = VolbyArchivu { posun_servera_min: 60, pasmo_mena_min: 60, ..VolbyArchivu::default() };
    let r = relacia(T0 + 900, Some(T0 + 3600));
    let p = plan_archivu(&prihlasenie(), 7, 1, &r, T0 + 7200, &v).unwrap();
    let o = p.okno.unwrap();
    assert_eq!(o.zaciatok, T0 + 600);
    assert_eq!(o.start, T0 + 600 + 3600);
    for k in &p.kandidati {
        assert!(k.adresa.odkaz().contains("2026-12-26:21-10"), "{}", k.adresa.na_zobrazenie());
    }
    assert!(p.meno_suboru.ends_with("2026-12-26 21-15.mkv"), "{}", p.meno_suboru);
    // záporný posun cez polnoc
    let v = VolbyArchivu { posun_servera_min: -21 * 60, ..VolbyArchivu::default() };
    let p = plan_archivu(&prihlasenie(), 7, 1, &r, T0 + 7200, &v).unwrap();
    assert!(p.kandidati[1].adresa.odkaz().contains("start=2026-12-25:23-10"));
}

#[test]
fn poradie_kandidatov_a_sukromie() {
    let r = relacia(T0, Some(T0 + 1800));
    let p = plan_archivu(&prihlasenie(), 42, 1, &r, T0 + 3600, &VolbyArchivu::default()).unwrap();
    let formy: Vec<Forma> = p.kandidati.iter().map(|k| k.forma).collect();
    assert_eq!(formy, [Forma::Ts, Forma::Php, Forma::M3u8]);
    let a: Vec<&str> = p.kandidati.iter().map(|k| k.adresa.odkaz()).collect();
    assert!(
        a[0].starts_with("http://127.0.0.1:8080/timeshift/skusobny/heslo123/45/") && a[0].ends_with("/42.ts")
    );
    assert!(
        a[1].starts_with("http://127.0.0.1:8080/streaming/timeshift.php?username=skusobny&password=heslo123")
    );
    assert!(a[1].contains("&stream=42&") && a[1].ends_with("&duration=45"));
    assert!(a[2].ends_with("/42.m3u8"));
    let ladenie = format!("{p:?}");
    assert!(!ladenie.contains("heslo123") && !ladenie.contains("skusobny"), "{ladenie}");
    assert!(!p.hlavicka().contains("heslo123") && !p.hlavicka().contains("127.0.0.1"));
}

#[test]
fn vod_podla_pripony() {
    let pr = prihlasenie();
    let mut f = FilmXtream {
        id: 501,
        cislo: None,
        meno: "Film: Návrat".into(),
        plagat: None,
        kategorie: Vec::new(),
        hodnotenie: None,
        hodnotenie_5: None,
        pridane: None,
        pripona: Some("ts".into()),
        rok: Some(1999),
        tmdb: None,
    };
    let p = plan_filmu(&pr, &f);
    assert_eq!(
        (p.druh, p.kandidati[0].forma, p.spracovanie),
        (DruhStiahnutia::Vod, Forma::Ts, Spracovanie::Prebalenie)
    );
    assert_eq!(p.meno_suboru, "Film Návrat (1999).mkv");
    assert_eq!(p.kluc, "vod:film:501");
    assert!(p.orezanie.is_none());
    f.pripona = Some("mp4".into());
    let p = plan_filmu(&pr, &f);
    // H471: MP4 a MKV sa prebalia do MKV
    assert_eq!((p.kandidati[0].forma, p.spracovanie), (Forma::Subor, Spracovanie::Prebalenie));
    assert_eq!(p.meno_suboru, "Film Návrat (1999).mkv");
    f.pripona = Some("mkv".into());
    assert_eq!(plan_filmu(&pr, &f).spracovanie, Spracovanie::Prebalenie);
    f.pripona = Some("avi".into());
    let p = plan_filmu(&pr, &f);
    assert_eq!(p.spracovanie, Spracovanie::PrebalenieNeskor);
    assert_eq!(p.meno_suboru, "Film Návrat (1999).avi", "súbor bez zmeny si nechá príponu");
    f.pripona = Some("m3u8".into());
    assert_eq!(plan_filmu(&pr, &f).kandidati[0].forma, Forma::M3u8);
    let d = DielXtream {
        id: "9001".into(),
        sezona: 1,
        cislo: Some(5),
        meno: "Búrka".into(),
        pripona: Some("mkv".into()),
        popis: None,
        obrazok: None,
        datum: None,
        trvanie_s: None,
        hodnotenie: None,
        pridane: None,
    };
    let p = plan_dielu(&pr, "Seriál", &d);
    assert_eq!(p.meno_suboru, "Seriál S01E05 Búrka.mkv");
    assert_eq!(p.kluc, "vod:diel:9001");
    assert!(!format!("{p:?}").contains("heslo123"));
}

#[test]
fn meno_suboru() {
    assert_eq!(bezpecne_meno("CON", "mkv"), "CON_.mkv");
    assert_eq!(bezpecne_meno("con", "mkv"), "con_.mkv");
    assert_eq!(bezpecne_meno("Lpt9", "mkv"), "Lpt9_.mkv");
    assert_eq!(bezpecne_meno("COM1.film", "mkv"), "COM1.film_.mkv");
    assert_eq!(bezpecne_meno("NUL.", "mkv"), "NUL_.mkv");
    assert_eq!(bezpecne_meno("COM10", "mkv"), "COM10.mkv", "COM10 nie je rezervované");
    assert_eq!(bezpecne_meno("CONCERT", "mkv"), "CONCERT.mkv");
    assert_eq!(bezpecne_meno("a<b>c:d\"e/f\\g|h?i*j", "mkv"), "a b c d e f g h i j.mkv");
    assert_eq!(bezpecne_meno("riadok\nďalší\t\u{7}koniec", "mkv"), "riadok ďalší koniec.mkv");
    assert_eq!(bezpecne_meno("Koniec...  ", "mkv"), "Koniec.mkv");
    assert_eq!(bezpecne_meno("  ..skryté", "mkv"), "skryté.mkv");
    assert_eq!(
        bezpecne_meno("Ťažké ľúbostné príbehy – Žilina", "mkv"),
        "Ťažké ľúbostné príbehy – Žilina.mkv"
    );
    assert_eq!(bezpecne_meno("???", "mkv"), "zaznam.mkv");
    assert_eq!(bezpecne_meno("", ""), "zaznam");
    let dlhe = "Žltý kôň ".repeat(40);
    let m = bezpecne_meno(&dlhe, "mkv");
    assert!(m.chars().count() <= NAJDLHSIE_MENO_ZNAKOV && m.len() <= NAJDLHSIE_MENO_BAJTOV, "{m}");
    assert!(m.ends_with(".mkv") && !m.contains(" .mkv"), "{m}");
    let siroke = "語".repeat(200);
    let m = bezpecne_meno(&siroke, "mkv");
    assert!(m.len() <= NAJDLHSIE_MENO_BAJTOV, "{} bajtov", m.len());
    assert_eq!(datum_mena(T0 + 59), "2026-12-26 20-00");
}
