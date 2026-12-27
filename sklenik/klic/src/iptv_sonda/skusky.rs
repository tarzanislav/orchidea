//! **H464:** skúšky sondy archívu IPTV s falošným serverom – odpovede API v JSON, MPEG-TS s PMT a jazykmi,
//! HLS s `EXT-X-MEDIA`, presmerovanie, vzorky, zrušenie a značka; navyše skutočné HTTP na 127.0.0.1 (spojenie sa
//! po 256 KB zavrie). V žiadnom riadku nesmie byť meno, heslo, hostiteľ, adresa, token ani meno stanice.
//! Mená staníc sú len vymyslené (Javor 1, Lipka – H475).

use super::rozbor::{self, Obsah, RozborHls};
use super::sonda::{self, Koniec, OdpovedSondy, SietSondy};
use super::{KartaSondy, beh, odtlacok};
use lyra_iptv::PrihlasenieXtream;

// ------------------------------------------------------------------------------------------------- MPEG-TS

fn crc32(d: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in d {
        c ^= (b as u32) << 24;
        for _ in 0..8 {
            c = if c & 0x8000_0000 != 0 { (c << 1) ^ 0x04C1_1DB7 } else { c << 1 };
        }
    }
    c
}

/// Transportný paket 188 B; `pcr` = PCR (90 kHz) a random_access_indicator v adaptačnom poli.
fn paket(pid: u16, pusi: bool, cc: u8, pcr: Option<u64>, data: &[u8]) -> Vec<u8> {
    let mut p = vec![0x47, ((pusi as u8) << 6) | (pid >> 8) as u8, pid as u8];
    let mut af = Vec::new();
    if let Some(b) = pcr {
        af.push(0x50);
        af.extend([
            (b >> 25) as u8,
            (b >> 17) as u8,
            (b >> 9) as u8,
            (b >> 1) as u8,
            ((b & 1) << 7) as u8 | 0x7E,
            0,
        ]);
    }
    let volne = 184 - data.len();
    if volne > 0 {
        let dlzka = volne - 1;
        if af.is_empty() && dlzka > 0 {
            af.push(0);
        }
        af.resize(dlzka, 0xFF);
        p.push(0x30 | (cc & 15));
        p.push(dlzka as u8);
        p.extend(af);
    } else {
        p.push(0x10 | (cc & 15));
    }
    p.extend_from_slice(data);
    assert_eq!(p.len(), 188);
    p
}

fn sekcia(table: u8, id: u16, telo: &[u8]) -> Vec<u8> {
    let dlzka = 5 + telo.len() + 4;
    let mut s = vec![table, 0xB0 | (dlzka >> 8) as u8, dlzka as u8, (id >> 8) as u8, id as u8, 0xC1, 0, 0];
    s.extend_from_slice(telo);
    let c = crc32(&s);
    s.extend(c.to_be_bytes());
    let mut v = vec![0u8];
    v.extend(s);
    v
}

fn pts(t: u64) -> [u8; 5] {
    [
        0x21 | ((t >> 29) & 0x0E) as u8,
        (t >> 22) as u8,
        ((t >> 14) & 0xFE) as u8 | 1,
        (t >> 7) as u8,
        ((t << 1) & 0xFE) as u8 | 1,
    ]
}

/// TS s videom H.264 (PID 0x100, PCR), MPEG audio (slk), AC-3 (eng), titulkami DVB (slk) a teletextom (ces).
fn ts(zaciatok: u64) -> Vec<u8> {
    let mut v = paket(0, true, 0, None, &sekcia(0x00, 1, &[0, 1, 0xF0, 0x00]));
    let mut toky = Vec::new();
    let mut tok = |typ: u8, pid: u16, d: &[u8]| {
        toky.extend([typ, 0xE0 | (pid >> 8) as u8, pid as u8, 0xF0, d.len() as u8]);
        toky.extend_from_slice(d);
    };
    tok(0x1B, 0x100, &[]);
    tok(0x03, 0x101, &[0x0A, 4, b's', b'l', b'k', 0]);
    tok(0x06, 0x102, &[0x6A, 1, 0, 0x0A, 4, b'e', b'n', b'g', 0]);
    tok(0x06, 0x103, &[0x59, 8, b's', b'l', b'k', 0x10, 0, 1, 0, 1]);
    tok(0x06, 0x104, &[0x56, 5, b'c', b'e', b's', 0x09, 0x00]);
    let mut pmt = vec![0xE1, 0x00, 0xF0, 0x00];
    pmt.extend(toky);
    v.extend(paket(0x1000, true, 0, None, &sekcia(0x02, 1, &pmt)));
    for i in 0..40u64 {
        let t = zaciatok + i * 3600;
        let mut pes = vec![0, 0, 1, 0xE0, 0, 0, 0x80, 0x80, 5];
        pes.extend(pts(t));
        let nal: &[u8] = if i % 20 == 0 {
            &[0, 0, 0, 1, 0x65, 0x88, 0x84, 0x21]
        } else {
            &[0, 0, 0, 1, 0x41, 0x9A, 0x22, 0x10]
        };
        pes.extend_from_slice(nal);
        let kluc = i % 20 == 0;
        v.extend(paket(0x100, true, i as u8, kluc.then_some(t.saturating_sub(9000)), &pes));
    }
    v
}

#[test]
fn h464_ts_stopy_jazyky_pcr_a_kluc() {
    let b = ts(900_000);
    assert_eq!(rozbor::rozpoznaj(&b), Obsah::Ts);
    let t = rozbor::rozober_ts(&b).expect("TS");
    assert_eq!(t.stopy, ["video:h264", "zvuk:mpa:slk", "zvuk:ac3:eng", "titulky:dvb:slk", "teletext:ces"]);
    assert_eq!((t.zvukov, t.titulkov), (2, 2));
    assert_eq!((t.pcr, t.pcr_na_videu), (2, Some(true)));
    assert_eq!(t.zaciatok_ns, Some(10_000_000_000));
    assert_eq!(t.kluc_po_ms, Some(0));
    // rozdiel začiatkov aj cez pretečenie 33-bitových hodín
    let modul = ((1i128 << 33) * 1_000_000_000 / 90_000) as i64;
    assert_eq!(rozbor::rozdiel_pts_ns(modul - 1_000_000_000, 2_000_000_000), 3_000_000_000);
}

#[test]
fn h464_rozpoznanie_obsahu() {
    assert_eq!(rozbor::rozpoznaj(b""), Obsah::Prazdne);
    assert_eq!(rozbor::rozpoznaj(b"\xEF\xBB\xBF #EXTM3U\n"), Obsah::Hls);
    assert_eq!(rozbor::rozpoznaj(b"<html>"), Obsah::Html);
    assert_eq!(rozbor::rozpoznaj(b"{\"a\":1}"), Obsah::Json);
    assert_eq!(rozbor::rozpoznaj(&[0x1A, 0x45, 0xDF, 0xA3, 0, 0, 0, 0]), Obsah::Mkv);
    assert_eq!(rozbor::rozpoznaj(b"nic"), Obsah::Ine);
}

const HLAVNY: &str = "#EXTM3U\n\
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"Slovensky\",LANGUAGE=\"sk\",DEFAULT=YES,URI=\"a_sk.m3u8\"\n\
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"English\",LANGUAGE=\"en\",URI=\"a_en.m3u8\"\n\
#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"t\",NAME=\"Slovensky\",LANGUAGE=\"sk\",URI=\"t_sk.m3u8\"\n\
#EXT-X-STREAM-INF:BANDWIDTH=2500000,RESOLUTION=1280x720,AUDIO=\"a\",SUBTITLES=\"t\"\nv720.m3u8\n\
#EXT-X-STREAM-INF:BANDWIDTH=5000000,RESOLUTION=1920x1080,AUDIO=\"a\",SUBTITLES=\"t\"\nv1080.m3u8\n";

const MEDIALNY: &str = "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:10\n#EXT-X-MEDIA-SEQUENCE:5\n\
#EXT-X-PROGRAM-DATE-TIME:2026-12-26T20:00:00Z\n#EXTINF:10.0,\nseg5.ts\n#EXTINF:10.0,\nseg6.ts\n#EXT-X-ENDLIST\n";

#[test]
fn h464_hls_vydania_a_varianty() {
    let h = rozbor::rozober_hls(HLAVNY, "http://lb.example/hlsr/x/index.m3u8").unwrap();
    let RozborHls::Hlavny { variantov, varianty, zvuk, titulky, zvuk_samostatne, prvy_variant } = h else {
        panic!("hlavný zoznam")
    };
    assert_eq!((variantov, zvuk_samostatne), (2, 2));
    assert_eq!(varianty, ["1280x720@2500k", "1920x1080@5000k"]);
    assert_eq!((zvuk, titulky), (vec!["sk".to_string(), "en".into()], vec!["sk".to_string()]));
    assert_eq!(prvy_variant.as_deref(), Some("http://lb.example/hlsr/x/v1080.m3u8"));
    let m = rozbor::rozober_hls(MEDIALNY, "http://lb.example/hlsr/x/v1080.m3u8").unwrap();
    assert_eq!(
        m,
        RozborHls::Medialny {
            segmentov: 2,
            ciel_s: 10,
            trvanie_s: 20,
            koniec: true,
            cas_programu: true,
            sifrovane: false,
            fmp4: false,
            prvy_segment: Some("http://lb.example/hlsr/x/seg5.ts".into()),
        }
    );
}

#[test]
fn h464_casy_a_slova() {
    assert_eq!(rozbor::dni_z_datumu(1970, 1, 1), 0);
    assert_eq!(rozbor::dni_z_datumu(2000, 3, 1), 11_017);
    for z in [-800_000i64, -1, 0, 59, 11_016, 20_813, 2_000_000] {
        let (r, m, d) = rozbor::datum_z_dni(z);
        assert_eq!(rozbor::dni_z_datumu(r, m, d), z);
    }
    let t = rozbor::cas_z_textu("2026-12-26 20:05:00").unwrap();
    assert_eq!(rozbor::text_archivu(t), "2026-12-26:20-05");
    assert_eq!(rozbor::cas_z_textu("2026-02-29 25:00"), None);
    assert_eq!(sonda::druh_cesty("/timeshift/meno/heslo/90/2026-12-26:20-00/11.ts"), "timeshift_ts");
    assert_eq!(sonda::druh_cesty("/x8f/abc/index.m3u8?token=1"), "ine_m3u8");
    assert_eq!(sonda::druh_cesty("/hlsr/abc/"), "hlsr");
    assert_eq!(sonda::slovo("Europe/Bratislava; x\"", 40), "Europe/Bratislavax");
}

/// **H475:** stanica podľa mena zo súboru vzoriek – bez diakritiky a veľkosti písmen, „X 1“ = „X1“, číslo celé.
#[test]
fn h475_je_stanica_podla_mena_zo_suboru() {
    for meno in ["Javor 1 HD", "JAVOR1", "[SK] jávor1 jm", "Javor-1 FHD", "SK: Javor 1"] {
        assert!(sonda::je_stanica(meno, "Javor 1"), "{meno}");
        assert!(sonda::je_stanica(meno, "javor1"), "{meno}");
    }
    for meno in ["Javor 10", "Javor 2", "Javor", "Javorina 1", "Breza 1"] {
        assert!(!sonda::je_stanica(meno, "Javor 1"), "{meno}");
    }
    assert!(!sonda::je_stanica("Javor 1", "Javor 1 HD"), "hľadané slovo navyše");
    assert!(sonda::je_stanica("LIPKA HD", "Lipka") && sonda::je_stanica("Ľipka", "lipka"));
    assert!(sonda::je_stanica("Breza 7 +2", "Breza 7") && !sonda::je_stanica("Breza 77", "Breza 7"));
    assert!(!sonda::je_stanica("Lipka", "") && !sonda::je_stanica("Lipka", " – "));
    assert!(!sonda::je_stanica("", "Lipka"));
}

/// **H475:** súbor vzoriek – bloky stanica, relácia, opis, čas, odkaz; zátvorka pri stanici sa vynechá.
#[test]
fn h475_subor_vzoriek_bloky() {
    let t = "\u{feff}Javor 1 (z Lipky)\r\nRelácia jeden\r\nOpis relácie.\r\n25.12.2026 13:30 – 25.12.2026 15:00\r\n\
             https://dl.example/play/a?utc=1&duration=2\r\n\r\n\
             Lipka\nDruhá\nOpis s číslami 1.2 a 3:4\n31.12.2026 23:30 - 01.01.2027 00:45\nhttps://dl.example/play/b\n\
             https://dl.example/play/c\n\n\
             # poznámka\nhttps://dl.example/play/d\nftp://e\nhttp://zla adresa\n\n\
             Breza 7\nTretia\nOpis\n32.12.2026 10:00 – 32.12.2026 11:00\nhttps://dl.example/play/f\n";
    let v = rozbor::vzorky_suboru(t);
    let mena: Vec<&str> = v.iter().map(|x| x.stanica.as_str()).collect();
    assert_eq!(mena, ["Javor 1", "Lipka", "Lipka", "", "Breza 7"]);
    let odkazy: Vec<&str> = v.iter().map(|x| x.odkaz.rsplit('/').next().unwrap()).collect();
    assert_eq!(odkazy, ["a?utc=1&duration=2", "b", "c", "d", "f"]);
    let zac = rozbor::dni_z_datumu(2026, 12, 25) * 86_400 + 13 * 3600 + 30 * 60;
    assert_eq!(v[0].relacia, Some((zac, zac + 5400)));
    let silvester = rozbor::dni_z_datumu(2026, 12, 31) * 86_400 + 23 * 3600 + 30 * 60;
    assert_eq!(v[1].relacia, Some((silvester, silvester + 75 * 60)), "cez polnoc a rok");
    assert_eq!(v[2].relacia, v[1].relacia, "druhý odkaz tej istej relácie");
    assert_eq!((v[3].relacia, v[4].relacia), (None, None), "bez času / neplatný dátum");
    assert_eq!(rozbor::cas_relacie("25.12.2026 15:00 – 25.12.2026 13:30"), None, "koniec pred začiatkom");
    assert_eq!(rozbor::meno_stanice("  XYZ (z ABC) "), "XYZ");
    assert_eq!(sonda::hladane_stanice(&v), ["Javor 1", "Lipka"]);
    let rovnake =
        rozbor::vzorky_suboru("JAVOR1\nhttps://a/1\n\nJavor 1 (HD)\nhttps://a/2\n\nLipka\nhttps://a/3\n");
    assert_eq!(sonda::hladane_stanice(&rovnake), ["JAVOR1", "Lipka"], "rovnaká stanica inak zapísaná");
}

// ------------------------------------------------------------------------------------------- falošný server

type Pravidlo = (Box<dyn Fn(&str) -> bool>, OdpovedSondy);

#[derive(Default)]
struct Falosny {
    pravidla: Vec<Pravidlo>,
    ziadosti: Vec<String>,
    pauz: u32,
}

impl Falosny {
    fn pridaj(&mut self, f: impl Fn(&str) -> bool + 'static, stav: u16, typ: &str, telo: Vec<u8>) {
        let o = OdpovedSondy { stav, presmerovanie: None, typ: Some(typ.into()), telo };
        self.pravidla.push((Box::new(f), o));
    }

    fn presmeruj(&mut self, f: impl Fn(&str) -> bool + 'static, kam: &str) {
        let o = OdpovedSondy { stav: 302, presmerovanie: Some(kam.into()), typ: None, telo: Vec::new() };
        self.pravidla.push((Box::new(f), o));
    }
}

impl SietSondy for Falosny {
    fn ziskaj(
        &mut self,
        adresa: &str,
        najviac: usize,
        _z: &dyn Fn() -> bool,
    ) -> Result<OdpovedSondy, String> {
        self.ziadosti.push(adresa.to_string());
        let mut o = self
            .pravidla
            .iter()
            .find(|(f, _)| f(adresa))
            .map(|(_, o)| o.clone())
            .unwrap_or(OdpovedSondy { stav: 404, ..Default::default() });
        o.telo.truncate(najviac);
        Ok(o)
    }

    fn pauza(&mut self, _ms: u64) {
        self.pauz += 1;
    }
}

const TERAZ: i64 = 1_798_329_600; // 2026-12-27 00:00 UTC

fn p() -> PrihlasenieXtream {
    PrihlasenieXtream::nove("http://iptv.example:8080", "pouzivatel7", "tajne1")
}

fn falosny() -> Falosny {
    let mut f = Falosny::default();
    let miestny = |t: i64| {
        let (r, m, d) = rozbor::datum_z_dni((t + 3600).div_euclid(86_400));
        let s = (t + 3600).rem_euclid(86_400);
        format!("{r:04}-{m:02}-{d:02} {:02}:{:02}:00", s / 3600, s / 60 % 60)
    };
    let ucet = format!(
        r#"{{"user_info":{{"auth":1,"status":"Active","max_connections":"1","active_cons":"0","is_trial":"0",
        "allowed_output_formats":["m3u8","ts"]}},"server_info":{{"url":"iptv.example","timezone":"Europe/Bratislava",
        "timestamp_now":{TERAZ},"time_now":"{}"}}}}"#,
        miestny(TERAZ)
    );
    f.pridaj(|a| a.ends_with("password=tajne1"), 200, "application/json", ucet.into_bytes());
    // vymyslené mená (H475): „Javor 10“ a „Javor 2“ nie sú stanica A „Javor 1“
    let stanice = r#"[{"stream_id":11,"name":"Javor 1 HD","tv_archive":1,"tv_archive_duration":"7"},
        {"stream_id":12,"name":"[SK] javor1 JM","tv_archive":0,"tv_archive_duration":"0"},
        {"stream_id":21,"name":"LIPKA HD","tv_archive":"1","tv_archive_duration":30},
        {"stream_id":30,"name":"Javor 10","tv_archive":1,"tv_archive_duration":"7"},
        {"stream_id":31,"name":"Javor 2"}]"#;
    f.pridaj(|a| a.contains("action=get_live_streams"), 200, "application/json", stanice.into());
    let mut epg = Vec::new();
    for i in 0..60i64 {
        let zac = TERAZ - 7 * 86_400 + i * 3 * 3600;
        epg.push(format!(
            r#"{{"title":"VGl0dWw=","start":"{}","end":"{}","start_timestamp":"{zac}","stop_timestamp":"{}",
            "has_archive":{}}}"#,
            miestny(zac),
            miestny(zac + 5400),
            zac + 5400,
            (zac < TERAZ) as u8
        ));
    }
    let epg = format!(r#"{{"epg_listings":[{}]}}"#, epg.join(","));
    f.pridaj(|a| a.contains("get_simple_data_table&stream_id=11"), 200, "application/json", epg.into_bytes());
    // relácia najbližšie k „včera“: začiatok TERAZ − 7 d + 48 × 3 h = TERAZ − 1 d → miestne 2026-12-26 01:00
    f.pridaj(
        |a| a.contains("/timeshift/") && a.contains("/2026-12-26:01-00/11.ts"),
        200,
        "video/mp2t",
        ts(900_000),
    );
    let neskor = 900_000 + 300 * 90_000 + 90_000; // o 301 s – server zaokrúhli na segment
    f.pridaj(
        |a| a.contains("/timeshift/") && a.contains("/2026-12-26:01-05/11.ts"),
        200,
        "video/mp2t",
        ts(neskor),
    );
    f.presmeruj(
        |a| a.contains("/timeshift/") && a.ends_with("/11.m3u8"),
        "http://lb.example:8000/hlsr/tok/index.m3u8",
    );
    f.pridaj(|a| a.ends_with("/hlsr/tok/index.m3u8"), 200, "application/vnd.apple.mpegurl", HLAVNY.into());
    f.pridaj(|a| a.ends_with("/hlsr/tok/v1080.m3u8"), 200, "application/vnd.apple.mpegurl", MEDIALNY.into());
    f.pridaj(|a| a.ends_with("/hlsr/tok/seg5.ts"), 200, "video/mp2t", ts(5_000_000));
    // vzorka: ako je a s utc + 30 min, duration − 60 min
    f.pridaj(|a| a.contains("/play/") && a.contains("utc=1798200000&"), 200, "video/mp2t", ts(100_000));
    f.pridaj(
        |a| a.contains("/play/") && a.contains("utc=1798201800&duration=5400"),
        200,
        "video/mp2t",
        ts(100_000 + 1800 * 90_000),
    );
    f
}

const VZORKA: &str = "https://dl.example/play/abc.def_ghi01?utc=1798200000&duration=9000";

/// Súbor vzoriek vlastníka s vymyslenými stanicami: A = Javor 1 (relácia 25. 12. 13:30–15:00 miestneho času,
/// odkaz od 12:00 UTC = 13:00 miestneho – rezerva 30 min), B = Lipka (odkaz servera nepozná – 404).
fn subor() -> String {
    format!(
        "Javor 1 (z Lipky)\r\nRelácia\r\nOpis.\r\n25.12.2026 13:30 – 25.12.2026 15:00\r\n{VZORKA}\r\n\r\n\
         Lipka\r\nIná relácia\r\nOpis.\r\n25.12.2026 20:00 – 25.12.2026 21:00\r\n\
         https://dl.example/play/xyz?utc=1798225200&duration=3600\r\n"
    )
}

fn vzorky() -> Vec<rozbor::VzorkaSuboru> {
    rozbor::vzorky_suboru(&subor())
}

fn bez_tajomstiev(riadky: &[String]) {
    for r in riadky {
        for t in [
            "pouzivatel7",
            "tajne1",
            "example",
            "http",
            "abc.def",
            "Javor",
            "javor",
            "JAVOR",
            "LIPKA",
            "Lipka",
            "Relácia",
            "VGl0",
        ] {
            assert!(!r.contains(t), "tajomstvo „{t}“ v riadku: {r}");
        }
        assert!(r.starts_with("IPTV_SONDA ") && r.chars().count() <= 240, "{r}");
        assert_eq!(crate::cierna_skrinka::cisti(r), *r, "filter čiernej skrinky by riadok zmenil");
    }
}

fn najdi<'a>(riadky: &'a [String], zac: &str) -> &'a str {
    riadky.iter().find(|r| r.starts_with(zac)).unwrap_or_else(|| panic!("chýba {zac}: {riadky:#?}"))
}

#[test]
fn h464_sonda_s_falosnym_serverom() {
    let mut f = falosny();
    let mut riadky = Vec::new();
    let k = sonda::spusti(&mut f, Some(&p()), &vzorky(), TERAZ, &|| false, &mut |r| riadky.push(r));
    assert_eq!(k, Koniec::Hotovo);
    bez_tajomstiev(&riadky);
    let r = |z: &str| najdi(&riadky, z).to_string();
    assert_eq!(
        r("IPTV_SONDA ucet"),
        "IPTV_SONDA ucet prihlaseny=ano stav=active spojeni_najviac=1 spojeni_aktivne=0 skusobny=nie \
         formaty=m3u8,ts pasmo=Europe/Bratislava posun_min=60"
    );
    assert_eq!(r("IPTV_SONDA stanice"), "IPTV_SONDA stanice pocet=5 s_archivom=3 dni=7:2,30:1");
    assert_eq!(
        r("IPTV_SONDA vybrana st=A"),
        "IPTV_SONDA vybrana st=A stream_id=11 archiv_dni=7 kandidatov=2 podla=meno"
    );
    assert_eq!(
        r("IPTV_SONDA vybrana st=B"),
        "IPTV_SONDA vybrana st=B stream_id=21 archiv_dni=30 kandidatov=1 podla=meno"
    );
    let e = r("IPTV_SONDA epg st=A");
    assert!(e.contains("poloziek=60 s_archivom=56") && e.contains("casy=pasmo_servera posun_min=60"), "{e}");
    assert!(e.contains("dozadu_dni=7.0"), "{e}");
    assert!(riadky.iter().any(|x| x.starts_with("IPTV_SONDA chyba krok=epg druh=stav_404")), "EPG B chýba");
    assert_eq!(r("IPTV_SONDA relacia"), "IPTV_SONDA relacia st=A dlzka_min=90 pred_h=24 archiv_epg=ano");
    let s = r("IPTV_SONDA skuska forma=ts posun_s=0");
    assert!(
        s.contains("stav=200 presmerovani=0") && s.contains("typ=video/mp2t") && s.ends_with("obsah=ts"),
        "{s}"
    );
    let t = r("IPTV_SONDA ts forma=ts");
    assert!(t.contains("zvukov=2 titulkov=2 pcr=2 pcr_na_videu=ano kluc_po_ms=0"), "{t}");
    assert!(t.ends_with("stopy=video:h264,zvuk:mpa:slk,zvuk:ac3:eng,titulky:dvb:slk,teletext:ces"), "{t}");
    assert_eq!(
        r("IPTV_SONDA presnost forma=ts"),
        "IPTV_SONDA presnost forma=ts ziadane_s=300 rozdiel_pts_s=301.0 odchylka_s=1.0"
    );
    assert!(r("IPTV_SONDA skuska forma=php").contains("stav=404"));
    let m = r("IPTV_SONDA skuska forma=m3u8 ");
    assert!(m.contains("presmerovani=1 kam=hlsr_m3u8 iny_hostitel=ano") && m.ends_with("obsah=hls"), "{m}");
    let h = r("IPTV_SONDA hls forma=m3u8 druh=hlavny");
    assert!(h.contains("zvuk=2 zvuk_samostatne=2 jazyky_zvuku=sk,en titulky=ano jazyky_titulkov=sk"), "{h}");
    assert!(r("IPTV_SONDA hls forma=m3u8_variant druh=medialny").contains("segmentov=2 ciel_s=10"));
    assert!(r("IPTV_SONDA ts forma=m3u8_variant_segment").contains("zvukov=2"));
    let v = r("IPTV_SONDA vzorka i=1");
    assert_eq!(
        v,
        "IPTV_SONDA vzorka i=1 st=A kam=play parametre=duration,utc dlzka_min=150 pred_h=36 relacia_min=90 \
         posun_zac_min=90"
    );
    assert_eq!(
        r("IPTV_SONDA vzorka i=2"),
        "IPTV_SONDA vzorka i=2 st=B kam=play parametre=duration,utc dlzka_min=60 pred_h=29 relacia_min=60 \
         posun_zac_min=60"
    );
    assert!(r("IPTV_SONDA skuska forma=vzorka2 ").contains("stav=404"));
    assert!(r("IPTV_SONDA skuska forma=vzorka1_orez").contains("posun_s=1800 stav=200"));
    assert_eq!(
        r("IPTV_SONDA presnost forma=vzorka1_orez"),
        "IPTV_SONDA presnost forma=vzorka1_orez ziadane_s=1800 rozdiel_pts_s=1800.0 odchylka_s=0.0"
    );
    assert!(r("IPTV_SONDA hotovo").starts_with("IPTV_SONDA hotovo poziadaviek="));
    // pauza pred každým ďalším prúdom (nie pred variantom a segmentom HLS): ts+5 min, php, m3u8, vzorka, orez,
    // vzorka 2 (1 h – bez orezu)
    assert_eq!(f.pauz, 6);
    // požiadavky na prúd – najviac 256 KB, tie isté štandardné adresy (meno a heslo len v adrese, nie v denníku)
    assert!(f.ziadosti.iter().any(|a| a.contains("/streaming/timeshift.php?username=pouzivatel7&password=tajne1&stream=11&start=2026-12-26:01-00&duration=90")));
}

#[test]
fn h464_obsadeny_ucet_bez_prudov() {
    let mut f = falosny();
    drop(f.pravidla.remove(0));
    f.pridaj(
        |a| a.ends_with("password=tajne1"),
        200,
        "application/json",
        br#"{"user_info":{"auth":1,"max_connections":1,"active_cons":1}}"#.to_vec(),
    );
    let mut riadky = Vec::new();
    let k = sonda::spusti(&mut f, Some(&p()), &vzorky(), TERAZ, &|| false, &mut |r| riadky.push(r));
    assert_eq!(k, Koniec::Hotovo);
    bez_tajomstiev(&riadky);
    assert!(riadky.iter().any(|r| r == "IPTV_SONDA prud preskoceny dovod=ucet_obsadeny"));
    assert!(riadky.iter().any(|r| r == "IPTV_SONDA vzorky preskocene dovod=ucet_obsadeny"));
    assert!(!f.ziadosti.iter().any(|a| a.contains("/timeshift") || a.contains("/play/")), "žiadny prúd");
}

/// **H475:** bez mien v súbore vzoriek je stanica A tá s najdlhším archívom; B sa nehľadá.
#[test]
fn h475_bez_mien_stanica_s_najdlhsim_archivom() {
    let mut f = falosny();
    let mut riadky = Vec::new();
    assert_eq!(
        sonda::spusti(&mut f, Some(&p()), &[], TERAZ, &|| false, &mut |r| riadky.push(r)),
        Koniec::Hotovo
    );
    bez_tajomstiev(&riadky);
    assert_eq!(
        najdi(&riadky, "IPTV_SONDA vybrana st=A"),
        "IPTV_SONDA vybrana st=A stream_id=21 archiv_dni=30 kandidatov=3 podla=archiv"
    );
    assert!(!riadky.iter().any(|r| r.starts_with("IPTV_SONDA vybrana st=B")), "{riadky:#?}");
}

#[derive(Default)]
struct KartaPamat {
    vzorky: Option<String>,
    znacka: Option<String>,
    xtream: bool,
}

impl KartaSondy for KartaPamat {
    fn prihlasenie(&mut self) -> Option<PrihlasenieXtream> {
        self.xtream.then(p)
    }
    fn vzorky(&mut self) -> Option<String> {
        self.vzorky.clone()
    }
    fn znacka(&mut self) -> Option<String> {
        self.znacka.clone()
    }
    fn zapis_znacku(&mut self, t: &str) -> Result<(), String> {
        self.znacka = Some(t.into());
        Ok(())
    }
}

#[test]
fn h464_raz_zrusenie_a_znacka() {
    // vypnutá voľba a bez vzoriek – nič (ani riadok, ani sieť)
    let (mut k, mut f) = (KartaPamat { xtream: true, ..Default::default() }, falosny());
    let mut riadky = Vec::new();
    assert!(beh(&mut k, &mut f, false, TERAZ, &|| false, &mut |r| riadky.push(r)));
    assert!(riadky.is_empty() && f.ziadosti.is_empty() && k.znacka.is_none());
    // len vzorky (bez voľby, bez zdroja Xtream) – zrušenie po 2. požiadavke: prerušená, bez značky
    let mut k = KartaPamat { vzorky: Some(subor()), ..Default::default() };
    let n = std::cell::Cell::new(0);
    let zrus = || {
        n.set(n.get() + 1);
        n.get() > 3
    };
    let mut f = falosny();
    assert!(!beh(&mut k, &mut f, false, TERAZ, &zrus, &mut |r| riadky.push(r)));
    assert!(riadky.last().unwrap().starts_with("IPTV_SONDA prerusena"), "{riadky:#?}");
    assert!(k.znacka.is_none());
    // dokončená sonda zapíše značku, ďalší beh sa preskočí; iný súbor vzoriek = nový beh
    riadky.clear();
    k.xtream = true;
    assert!(beh(&mut k, &mut falosny(), true, TERAZ, &|| false, &mut |r| riadky.push(r)));
    assert_eq!(k.znacka.as_deref(), Some(odtlacok(true, k.vzorky.as_deref()).as_str()));
    bez_tajomstiev(&riadky);
    riadky.clear();
    assert!(beh(&mut k, &mut falosny(), true, TERAZ, &|| false, &mut |r| riadky.push(r)));
    assert_eq!(riadky, ["IPTV_SONDA preskocena dovod=uz_hotova (H464)"]);
    assert_ne!(odtlacok(true, Some("iný")), odtlacok(true, k.vzorky.as_deref()));
    assert_ne!(odtlacok(false, k.vzorky.as_deref()), odtlacok(true, k.vzorky.as_deref()));
}

/// Skutočné HTTP na 127.0.0.1: z dlhého prúdu sa prečíta presne 256 KB, presmerovanie sa vráti (nenasleduje).
#[test]
fn h464_siet_kluca_cita_len_zaciatok() {
    use std::io::{Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        for (i, s) in l.incoming().take(2).enumerate() {
            let mut s = s.unwrap();
            let mut buf = [0u8; 2048];
            let _ = s.read(&mut buf);
            if i == 0 {
                let _ =
                    s.write_all(b"HTTP/1.1 302 Found\r\nLocation: /hlsr/x.ts\r\nContent-Length: 0\r\n\r\n");
            } else {
                let _ =
                    s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: video/mp2t\r\nConnection: close\r\n\r\n");
                let kus = vec![0x47u8; 64 << 10];
                for _ in 0..64 {
                    if s.write_all(&kus).is_err() {
                        break;
                    }
                }
            }
        }
    });
    let mut siet = super::SietKluca(lyra_iptv::PrenosSiete::novy(None));
    let a = format!("http://127.0.0.1:{port}/timeshift/a.ts");
    let o = siet.ziskaj(&a, sonda::BAJTOV_PRUDU, &|| false).unwrap();
    assert_eq!((o.stav, o.presmerovanie.as_deref()), (302, Some("/hlsr/x.ts")));
    let o =
        siet.ziskaj(&format!("http://127.0.0.1:{port}/hlsr/x.ts"), sonda::BAJTOV_PRUDU, &|| false).unwrap();
    assert_eq!((o.stav, o.typ.as_deref(), o.telo.len()), (200, Some("video/mp2t"), sonda::BAJTOV_PRUDU));
    drop(siet);
    server.join().unwrap();
}
