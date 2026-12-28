//! Skúšky H479 – archív IPTV v tvare HLS s fMP4 a samostatnými vydaniami (ako sonda archívu 27. 12.): kandidát
//! `.ts` presmeruje na hlavný zoznam s 2 variantmi videa (vyberie sa vyšší), 3 zvukovými vydaniami (cs, org =
//! pôvodný zvuk, qad = zvukový opis) a titulkami WebVTT; fMP4 inicializácia + segmenty každej stopy; výsledok
//! jeden MKV (1 video, 3 zvuky s jazykmi, menami a príznakmi, titulky s časmi), odznačený zvuk chýba, prerušenie
//! a pokračovanie, najviac 1 spojenie naraz, orezanie podľa `EXT-X-PROGRAM-DATE-TIME`.
// WASI v CI nemá sieťové zásuvky ani dočasný priečinok.
#![cfg(not(target_family = "wasm"))]

mod fmp4;
mod skusobny_server;
mod spolocne;
mod zdroje;

use lyra_iptv::{PrihlasenieXtream, Relacia};
use lyra_stiahnutie::citanie;
use lyra_stiahnutie::{
    PlanStiahnutia, StavStopy, Udalost, VolbyArchivu, VolbyPrebalenia, VolbyStahovania, VyberStop,
    plan_archivu, sonda_stop, stiahni,
};
use skusobny_server::{Klient, Odpoved, Server};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use zdroje::{avcc, ramec_avc, zaznam_avc1, zaznam_mp4a};

/// Začiatok osi médií (tfdt) – 1 h ako pri prekódovaní.
const OS_S: u64 = 3600;
/// Segmenty po 10 s; zoznam má 5 segmentov (posledný je za koncom relácie – nesťahuje sa).
const SEGMENTOV: u64 = 5;
/// Začiatok okna archívu (UTC, celá minúta).
const OKNO: i64 = 1_798_315_200;

fn priecinok(meno: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("orchidea-h479-{meno}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

/// Dátum ISO 8601 pre `EXT-X-PROGRAM-DATE-TIME`.
fn iso(t: i64) -> String {
    let z = lyra_stiahnutie::znacky::datum_utc(t);
    format!("{}T{}.000Z", &z[..10], &z[11..])
}

fn hlavny() -> String {
    "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-INDEPENDENT-SEGMENTS\n\
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"zvuk\",NAME=\"Česky\",LANGUAGE=\"cs\",DEFAULT=YES,AUTOSELECT=YES,CHANNELS=\"2\",URI=\"a_cs.m3u8\"\n\
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"zvuk\",NAME=\"Originál\",LANGUAGE=\"org\",AUTOSELECT=YES,CHANNELS=\"2\",URI=\"a_org.m3u8\"\n\
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"zvuk\",NAME=\"Pro nevidomé\",LANGUAGE=\"qad\",CHARACTERISTICS=\"public.accessibility.describes-video\",CHANNELS=\"2\",URI=\"a_qad.m3u8\"\n\
#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"tit\",NAME=\"Česky\",LANGUAGE=\"cs\",AUTOSELECT=YES,URI=\"t_cs.m3u8\"\n\
#EXT-X-STREAM-INF:BANDWIDTH=1768000,CODECS=\"avc1.42c01e,mp4a.40.2\",RESOLUTION=320x240,AUDIO=\"zvuk\",SUBTITLES=\"tit\"\n\
v1.m3u8\n\
#EXT-X-STREAM-INF:BANDWIDTH=7653000,CODECS=\"avc1.42c01e,mp4a.40.2\",RESOLUTION=320x240,AUDIO=\"zvuk\",SUBTITLES=\"tit\"\n\
v2.m3u8\n"
        .into()
}

/// Mediálny zoznam stopy `meno` (fMP4 alebo WebVTT); prvý segment má čas programu `pdt`.
fn medialny(meno: &str, fmp4: bool, pdt: i64) -> String {
    let mut t =
        String::from("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:10\n#EXT-X-MEDIA-SEQUENCE:100\n");
    t.push_str("#EXT-X-PLAYLIST-TYPE:VOD\n");
    if fmp4 {
        t.push_str(&format!("#EXT-X-MAP:URI=\"{meno}_init.mp4\"\n"));
    }
    for i in 0..SEGMENTOV {
        if i == 0 {
            t.push_str(&format!("#EXT-X-PROGRAM-DATE-TIME:{}\n", iso(pdt)));
        }
        let pripona = if fmp4 { "m4s" } else { "vtt" };
        t.push_str(&format!("#EXTINF:10.000,\n{meno}_{i}.{pripona}?token=tajne\n"));
    }
    t.push_str("#EXT-X-ENDLIST\n");
    t
}

fn init_videa() -> Vec<u8> {
    let avc = avcc(&spolocne::sps_h264(), &spolocne::pps_h264());
    fmp4::init(1, *b"vide", 12_800, *b"und", &zaznam_avc1(320, 240, &avc))
}

/// Segment videa i: 250 snímok po 512 tikoch (25 snímok/s), kľúčová každú sekundu; údaje nesú číslo snímky.
fn segment_videa(i: u64) -> Vec<u8> {
    let vz: Vec<(Vec<u8>, u32, bool)> = (0..250)
        .map(|k| {
            let n = (i * 250 + k) as usize;
            (ramec_avc(n.is_multiple_of(25), n), 512, n.is_multiple_of(25))
        })
        .collect();
    fmp4::segment(1, i as u32 + 1, (OS_S + i * 10) * 12_800, &vz)
}

fn init_zvuku(jazyk: [u8; 3]) -> Vec<u8> {
    fmp4::init(1, *b"soun", 48_000, jazyk, &zaznam_mp4a(2, 48_000, &[0x11, 0x90]))
}

/// Segment zvuku i: 500 rámcov po 960 tikoch (48 kHz); vzor odlíši vydanie.
fn segment_zvuku(i: u64, vzor: u8) -> Vec<u8> {
    let vz: Vec<(Vec<u8>, u32, bool)> =
        (0..500).map(|k| (vec![0x21, vzor, (k % 251) as u8, i as u8], 960, true)).collect();
    fmp4::segment(1, i as u32 + 1, (OS_S + i * 10) * 48_000, &vz)
}

/// Segment WebVTT i s mapou na os médií (MPEGTS = začiatok osi v 90 kHz); tága „Titulok 1“ presahuje do
/// ďalšieho segmentu (je v oboch – zapíše sa raz).
fn segment_vtt(i: u64) -> Vec<u8> {
    let mut t = format!("WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:{},LOCAL:00:00:00.000\n\n", OS_S * 90_000);
    let tagy: [(u64, u64, &str); 3] =
        [(5, 7, "Pred reláciou"), (16, 21, "Titulok <i>1</i>"), (26, 28, "Titulok 2")];
    for (od, do_, text) in tagy {
        if od < (i + 1) * 10 && do_ > i * 10 {
            t.push_str(&format!("00:00:{od:02}.000 --> 00:00:{do_:02}.000\n{text}\n\n"));
        }
    }
    t.into_bytes()
}

/// Server archívu: kandidát `.ts` presmeruje (iný „hostiteľ“ = cesta /cdn) na hlavný zoznam.
fn server(pdt: i64) -> Server {
    Server::spusti(move |p, _| {
        let c = p.cesta.split('?').next().unwrap_or("").to_string();
        if c.starts_with("/timeshift/") || c.starts_with("/streaming/") {
            return Odpoved::stav(302).s("Location", "/cdn/hlavny.m3u8?token=tajne");
        }
        let meno = c.trim_start_matches("/cdn/");
        let ok = |d: Vec<u8>| Odpoved::ok(d);
        match meno {
            "hlavny.m3u8" => ok(hlavny().into_bytes()),
            "v1.m3u8" => ok(medialny("v1", true, pdt).into_bytes()),
            "v2.m3u8" => ok(medialny("v2", true, pdt).into_bytes()),
            "a_cs.m3u8" => ok(medialny("cs", true, pdt).into_bytes()),
            "a_org.m3u8" => ok(medialny("org", true, pdt).into_bytes()),
            "a_qad.m3u8" => ok(medialny("qad", true, pdt).into_bytes()),
            "t_cs.m3u8" => ok(medialny("tcs", false, pdt).into_bytes()),
            "v2_init.mp4" | "v1_init.mp4" => ok(init_videa()),
            "cs_init.mp4" => ok(init_zvuku(*b"ces")),
            "org_init.mp4" => ok(init_zvuku(*b"und")),
            "qad_init.mp4" => ok(init_zvuku(*b"und")),
            m => {
                let (stopa, i) = m.split_once('_').unwrap_or(("", ""));
                let i: u64 = i.split('.').next().unwrap_or("x").parse().unwrap_or(99);
                match stopa {
                    "v2" | "v1" if i < SEGMENTOV => ok(segment_videa(i)),
                    "cs" if i < SEGMENTOV => ok(segment_zvuku(i, 1)),
                    "org" if i < SEGMENTOV => ok(segment_zvuku(i, 2)),
                    "qad" if i < SEGMENTOV => ok(segment_zvuku(i, 3)),
                    "tcs" if i < SEGMENTOV => ok(segment_vtt(i)),
                    _ => Odpoved::stav(404),
                }
            }
        }
    })
}

/// Plán archívu: relácia 10 s po začiatku okna, 20 s dlhá (predstih 10 s, presah 10 s).
fn plan(s: &Server) -> PlanStiahnutia {
    let p = PrihlasenieXtream::nove(&s.zaklad(), "skusobny", "heslo123");
    let r = Relacia {
        kanal: "k".into(),
        zaciatok: OKNO + 10,
        koniec: Some(OKNO + 30),
        nazov: "Vymyslená relácia".into(),
        podnazov: None,
        popis: None,
        kategorie: Vec::new(),
        epizoda: None,
        ikona: None,
        archiv: true,
    };
    let v = VolbyArchivu { predstih_s: 10, presah_s: 10, posun_servera_min: 0, pasmo_mena_min: 0 };
    plan_archivu(&p, 42, 7, &r, OKNO + 7200, &v).unwrap()
}

fn volby(vyber: VyberStop) -> VolbyStahovania {
    VolbyStahovania {
        prebalenie: VolbyPrebalenia { zrno_uid: Some(479), vyber, ..VolbyPrebalenia::default() },
        ..VolbyStahovania::default()
    }
}

fn subory(p: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(p)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn spusti(
    k: &mut Klient,
    plan: &PlanStiahnutia,
    kam: &Path,
    v: &VolbyStahovania,
    zrus_po_segmentoch: Option<u64>,
) -> Result<lyra_stiahnutie::Hotove, lyra_stiahnutie::ChybaStiahnutia> {
    let zrusit = AtomicBool::new(false);
    let pauza = AtomicBool::new(false);
    stiahni(k, plan, kam, v, &zrusit, &pauza, &mut |u| {
        if let (Some(n), Udalost::Pokrok { segment, .. }) = (zrus_po_segmentoch, u)
            && *segment >= n
        {
            zrusit.store(true, Ordering::SeqCst);
        }
    })
}

#[test]
fn archiv_hls_fmp4_vsetky_vydania_do_jedneho_mkv() {
    // server dáva obsah o 5 s skôr, než žiada plán – PROGRAM-DATE-TIME orezanie posunie
    let s = server(OKNO - 5);
    let kam = priecinok("vsetko");
    let plan = plan(&s);
    let v = volby(VyberStop::Vsetky);
    let mut k = Klient::novy();
    // prerušenie v polovici (po 9 segmentoch), potom pokračovanie
    let e = spusti(&mut k, &plan, &kam, &v, Some(9)).expect_err("zrušené");
    assert_eq!(e.druh, lyra_stiahnutie::DruhChyby::Zrusene);
    let stav = std::fs::read_to_string(kam.join(format!("{}.stav", plan.meno_suboru))).unwrap();
    assert!(
        !stav.contains("token") && !stav.contains("heslo") && !stav.contains("127.0.0.1"),
        "stav bez adries"
    );
    assert!(stav.contains("stopa=101|a|f|"), "{stav}");
    s.pockaj_ticho();
    let h = spusti(&mut k, &plan, &kam, &v, None).expect("pokračovanie");
    assert_eq!(subory(&kam), std::slice::from_ref(&plan.meno_suboru), "dočasné súbory zmazané");
    assert_eq!(s.najviac_naraz(), 1, "vždy jedno spojenie");
    let poz: Vec<String> = s.poziadavky().iter().map(|p| p.cesta.clone()).collect();
    assert!(!poz.iter().any(|c| c.starts_with("/cdn/v1")), "nižší variant sa nesťahuje");
    for stopa in ["v2", "cs", "org", "qad", "tcs"] {
        let n0 = poz.iter().filter(|c| c.starts_with(&format!("/cdn/{stopa}_0."))).count();
        assert_eq!(n0, 1, "{stopa}: prvý segment len raz (pokračovanie)");
        assert!(!poz.iter().any(|c| c.starts_with(&format!("/cdn/{stopa}_4."))), "{stopa}: za koncom nie");
    }
    let init = poz.iter().filter(|c| c.ends_with("_init.mp4")).count();
    assert_eq!(init, 4, "inicializácia každej fMP4 stopy raz");
    // striedanie po čase: po segmente videa 0 idú zvuky a titulky 0, až potom video 1
    let i_v1 = poz.iter().position(|c| c.starts_with("/cdn/v2_1.")).unwrap();
    for stopa in ["cs", "org", "qad", "tcs"] {
        let i = poz.iter().position(|c| c.starts_with(&format!("/cdn/{stopa}_0."))).unwrap();
        assert!(i < i_v1, "{stopa}_0 pred v2_1");
    }
    assert_eq!(h.zhrnutie.stop_zvuku, 3);
    assert_eq!(h.zhrnutie.stop_titulkov, 1);
    assert!(h.zhrnutie.riadok().ends_with("posun_pdt_s=5 pouzity=1"), "{}", h.zhrnutie.riadok());
    let d = std::fs::read(&h.subor).unwrap();
    let r = citanie::rozober(&d).unwrap();
    let mena: Vec<&str> = r.stopy.iter().map(|t| t.meno.as_deref().unwrap_or("")).collect();
    assert_eq!(
        mena,
        [
            "H.264 320×240",
            "Čeština – AAC 2.0",
            "Pôvodný zvuk – AAC 2.0",
            "Čeština – AAC 2.0 – zvukový opis",
            "Čeština (SRT)"
        ]
    );
    let jazyky: Vec<&str> = r.stopy.iter().map(|t| t.jazyk.as_deref().unwrap_or("")).collect();
    assert_eq!(jazyky, ["und", "cze", "und", "cze", "cze"]);
    assert_eq!(r.stopy[2].povodna, Some(true), "pôvodný zvuk = FlagOriginal");
    assert!(r.stopy[3].pre_nevidiacich, "zvukový opis = FlagVisualImpaired");
    assert!(r.stopy[1].predvolena && !r.stopy[2].predvolena && !r.stopy[3].predvolena);
    assert!(r.stopy.iter().all(|t| t.zapnuta), "FlagEnabled");
    // orezanie: relácia 15–35 s osi (posun PDT 5 s) → prvá snímka 375, ~20 s
    let video: Vec<_> = r.bloky.iter().filter(|b| b.stopa == 1).collect();
    assert_eq!(video[0].cas_ms, 0);
    assert_eq!(&d[video[0].od..video[0].po], &ramec_avc(true, 375)[..]);
    let trvanie = r.trvanie.unwrap() * r.mierka_ns as f64 / 1e6;
    assert!((19_900.0..=20_100.0).contains(&trvanie), "trvanie {trvanie}");
    for z in 2..=4 {
        let b: Vec<_> = r.bloky.iter().filter(|b| b.stopa == z).collect();
        assert!(b.len() > 900 && b[0].cas_ms == 0, "zvuk {z}: {} blokov", b.len());
    }
    // titulky: 16 s a 26 s osi → 1 s a 11 s záznamu; tága pred reláciou nie, presahujúca raz
    let t: Vec<_> = r.bloky.iter().filter(|b| b.stopa == 5).collect();
    let casy: Vec<(i64, Option<u64>)> = t.iter().map(|b| (b.cas_ms, b.trvanie)).collect();
    assert_eq!(casy, [(1000, Some(5000)), (11_000, Some(2000))]);
    assert_eq!(&d[t[0].od..t[0].po], "Titulok <i>1</i>".as_bytes());
    // kapitoly (záznam 20 s je kratší ako dve kapitoly po 5 min – žiadne) a značky titulu
    assert!(d.windows(10).any(|w| w == b"Vymyslen\xC3\xA1"), "TITLE v Tags");
    assert!(d.windows(13).any(|w| w == b"DATE_RECORDED"));
    let _ = std::fs::remove_dir_all(&kam);
}

/// Stopy sa ohlásia hneď na začiatku (bez ďalšej požiadavky) a šetrné tempo medzi segmentmi čaká.
#[test]
fn stopy_na_zaciatku_a_setrne_tempo() {
    let s = server(OKNO);
    let beh = |tempo: Option<u32>, vyber: VyberStop, meno: &str| {
        let kam = priecinok(meno);
        let mut k = Klient::novy();
        let mut stopy = Vec::new();
        let v = VolbyStahovania { tempo, ..volby(vyber) };
        let nie = AtomicBool::new(false);
        stiahni(&mut k, &plan(&s), &kam, &v, &nie, &nie, &mut |u| {
            if let Udalost::Stopy(x) = u {
                stopy.push(x.iter().map(|t| t.meno.clone()).collect::<Vec<_>>());
            }
        })
        .unwrap();
        let _ = std::fs::remove_dir_all(&kam);
        (k.cakane_ms, k.casy.len(), stopy)
    };
    let (cakane, poziadaviek, stopy) = beh(None, VyberStop::Vsetky, "naplno");
    assert_eq!(cakane, 0);
    assert_eq!(stopy.len(), 1, "raz za beh");
    assert_eq!(stopy[0].len(), 5, "obraz, 3 zvuky, titulky: {stopy:?}");
    // 4 segmenty po 10 s: od prvého pribudne 30 s obsahu, pri dvojnásobku pozerania aspoň 15 s
    let (cakane, rovnako, _) = beh(Some(2), VyberStop::Vsetky, "tempo");
    assert_eq!((cakane, rovnako), (15_000, poziadaviek));
    // odznačená stopa sa neohlási
    let (_, _, stopy) = beh(None, VyberStop::Okrem(vec![102]), "vyber");
    assert_eq!(stopy[0].len(), 4);
}

/// Server začne archív o hodinu skôr: s overením času sa nič nestiahne a hostiteľ sa dozvie rozdiel; zvyšky pokusu
/// z iného času sa pri správnom zozname zahodia.
#[test]
fn iny_cas_archivu_sa_zisti_pred_stahovanim() {
    let zly = server(OKNO - 3600);
    let kam = priecinok("cas");
    let mut v = volby(VyberStop::Vsetky);
    let mut k = Klient::novy();
    // bez overenia (starší pokus) ostanú po prerušení segmenty zo zlého času
    let e = spusti(&mut k, &plan(&zly), &kam, &v, Some(9)).expect_err("zrušené");
    assert_eq!(e.druh, lyra_stiahnutie::DruhChyby::Zrusene);
    zly.pockaj_ticho();
    let segmentov = |s: &Server| s.poziadavky().iter().filter(|p| p.cesta.ends_with(".m4s")).count();
    let pred = segmentov(&zly);
    v.over_cas_servera = true;
    let e = spusti(&mut k, &plan(&zly), &kam, &v, None).expect_err("iný čas");
    assert_eq!(e.druh, lyra_stiahnutie::DruhChyby::CasServera);
    assert_eq!(e.zhrnutie.posun_pdt, Some((3600, false)));
    assert_eq!(segmentov(&zly), pred, "žiadny segment sa nestiahol");
    assert!(subory(&kam).is_empty(), "nič nezostalo: {:?}", subory(&kam));
    // správny čas (po oprave posunu)
    let dobry = server(OKNO - 5);
    let e = spusti(&mut k, &plan(&zly), &kam, &volby(VyberStop::Vsetky), Some(9)).expect_err("zrušené");
    assert_eq!(e.druh, lyra_stiahnutie::DruhChyby::Zrusene);
    let h = spusti(&mut k, &plan(&dobry), &kam, &v, None).expect("správny čas");
    assert_eq!(h.zhrnutie.posun_pdt, Some((5, true)));
    let prvych = dobry.poziadavky().iter().filter(|p| p.cesta.starts_with("/cdn/v2_0.")).count();
    assert_eq!(prvych, 1, "segmenty zo zlého času sa nepoužijú");
    let _ = std::fs::remove_dir_all(&kam);
}

#[test]
fn odznaceny_zvuk_chyba_a_nestahuje_sa() {
    let s = server(OKNO);
    let kam = priecinok("odznaceny");
    let plan = plan(&s);
    let mut k = Klient::novy();
    let h = spusti(&mut k, &plan, &kam, &volby(VyberStop::Okrem(vec![103])), None).expect("sťahovanie");
    let poz: Vec<String> = s.poziadavky().iter().map(|p| p.cesta.clone()).collect();
    assert!(!poz.iter().any(|c| c.contains("qad")), "odznačené vydanie sa nesťahuje");
    let r = citanie::rozober(&std::fs::read(&h.subor).unwrap()).unwrap();
    assert_eq!(r.stopy.len(), 4);
    assert!(!r.stopy.iter().any(|t| t.pre_nevidiacich));
    assert!(h.zhrnutie.riadok().ends_with("posun_pdt_s=0 pouzity=1"));
    assert!(h.stopy.iter().all(|z| matches!(z.stav, StavStopy::Zapisana { .. })));
    let _ = std::fs::remove_dir_all(&kam);
}

#[test]
fn sonda_hlavneho_zoznamu_bez_segmentov() {
    let s = sonda_stop(hlavny().as_bytes(), None).unwrap();
    let ids: Vec<u64> = s.stopy.iter().map(|x| x.id).collect();
    assert_eq!(ids, [1, 101, 102, 103, 201]);
    assert!(s.stopy[2].meno.starts_with("Pôvodný zvuk"));
    assert!(s.stopy[3].pre_nevidiacich && s.stopy[3].meno.ends_with("zvukový opis"));
    assert_eq!(s.stopy[4].jazyk.as_deref(), Some("cs"));
}

/// Nezávislý rozhodca ffprobe (ak je v systéme): 5 stôp, jazyky a mená.
#[test]
#[ignore]
fn rozhodca_ffprobe() {
    let s = server(OKNO);
    let kam = priecinok("ffprobe");
    let plan = plan(&s);
    let mut k = Klient::novy();
    let h = spusti(&mut k, &plan, &kam, &volby(VyberStop::Vsetky), None).expect("sťahovanie");
    let Ok(o) = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type:stream_tags=language,title",
            "-of",
            "csv=p=0",
        ])
        .arg(&h.subor)
        .output()
    else {
        eprintln!("ffprobe nie je – preskočené");
        return;
    };
    let t = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(t.lines().count(), 5, "{t}");
    assert!(t.contains("Pôvodný zvuk"));
    let _ = std::fs::remove_dir_all(&kam);
}
