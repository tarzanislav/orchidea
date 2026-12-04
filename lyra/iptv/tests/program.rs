//! Program XMLTV prúdom: veľký súbor (≈ 60 MB, vyrábaný postupne – nikdy nie je v pamäti celý) po kúskoch
//! náhodnej dĺžky s ohraničenou pamäťou, okno a filter staníc, časové pásma, gzip, chýbajúci koniec, zlé časy,
//! limity a poškodené XML (chyba, nie pád).

use std::io::{self, Read};

use lyra_iptv::{Chyba, CitacProgramu, FiltrProgramu, LimityProgramu, Program, rozober_program};
use orchidea_jadro::nahoda::Nahoda;

/// 1. 12. 2026 00:00 UTC.
const T0: i64 = 1_796_083_200;
const HODINA: i64 = 3600;

/// Dátum (rok, mesiac, deň) zo dní od 1. 1. 1970 – nezávisle od kódu knižnice (algoritmus „civil from days“).
fn datum(dni: i64) -> (i64, i64, i64) {
    let z = dni + 719_468;
    let era = z.div_euclid(146_097);
    let de = z - era * 146_097;
    let re = (de - de / 1460 + de / 36_524 - de / 146_096) / 365;
    let dr = de - (365 * re + re / 4 - re / 100);
    let mp = (5 * dr + 2) / 153;
    let d = dr - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (re + era * 400 + i64::from(m <= 2), m, d)
}

/// Čas XMLTV z času UTC v pásme `posun_min`.
fn cas(t: i64, posun_min: i64) -> String {
    let m = t + posun_min * 60;
    let ((r, mes, den), s) = (datum(m.div_euclid(86_400)), m.rem_euclid(86_400));
    let znamienko = if posun_min < 0 { '-' } else { '+' };
    let p = posun_min.abs();
    format!(
        "{r}{mes:02}{den:02}{:02}{:02}{:02} {znamienko}{:02}{:02}",
        s / 3600,
        s % 3600 / 60,
        s % 60,
        p / 60,
        p % 60
    )
}

/// Program XMLTV vyrábaný po častiach: `kanalov` staníc, hodinové relácie 7 dní od T0.
struct Generator {
    kanalov: usize,
    dalsi: usize,
    buf: Vec<u8>,
    poloha: usize,
    hotovo: bool,
    vyrobenych: u64,
}

impl Generator {
    fn novy(kanalov: usize) -> Generator {
        let mut g = Generator { kanalov, dalsi: 0, buf: Vec::new(), poloha: 0, hotovo: false, vyrobenych: 0 };
        g.buf.extend_from_slice(
            b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE tv SYSTEM \"xmltv.dtd\">\n<tv>\n",
        );
        for k in 0..kanalov {
            g.buf.extend_from_slice(
                format!("<channel id=\"k{k}.sk\"><display-name>Stanica {k}</display-name></channel>\n")
                    .as_bytes(),
            );
        }
        g
    }

    fn dalsia_cast(&mut self) {
        self.buf.clear();
        self.poloha = 0;
        if self.dalsi >= self.kanalov {
            if !self.hotovo {
                self.buf.extend_from_slice(b"</tv>\n");
                self.hotovo = true;
            }
            return;
        }
        let k = self.dalsi;
        self.dalsi += 1;
        // párne stanice v pásme +01:00, nepárne −05:00 – po prevode na UTC rovnaké časy
        let posun = if k.is_multiple_of(2) { 60 } else { -300 };
        for h in 0..7 * 24 {
            let z = T0 + h * HODINA;
            self.buf.extend_from_slice(
                format!(
                    "<programme start=\"{}\" stop=\"{}\" channel=\"k{k}.sk\"><title lang=\"sk\">Relácia {h} &amp; {k}</title>\
<desc lang=\"sk\">Popis relácie číslo {h} na stanici {k}, aby bol súbor taký veľký ako skutočný program – \
{}</desc><category>Spravodajstvo</category></programme>\n",
                    cas(z, posun),
                    cas(z + HODINA, posun),
                    "text ".repeat(20)
                )
                .as_bytes(),
            );
        }
    }
}

impl Read for Generator {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        if self.poloha == self.buf.len() {
            self.dalsia_cast();
            if self.buf.is_empty() {
                return Ok(0);
            }
        }
        let n = b.len().min(self.buf.len() - self.poloha);
        b[..n].copy_from_slice(&self.buf[self.poloha..self.poloha + n]);
        self.poloha += n;
        self.vyrobenych += n as u64;
        Ok(n)
    }
}

fn filter_okolo(teraz: i64, kanaly: impl IntoIterator<Item = usize>) -> FiltrProgramu {
    FiltrProgramu::okolo(teraz).len_kanaly(kanaly.into_iter().map(|k| format!("k{k}.sk")))
}

#[test]
fn velky_program_prudom_s_ohranicenou_pamatou() {
    let teraz = T0 + 72 * HODINA + 30 * 60;
    let mut g = Generator::novy(1200);
    let mut c = CitacProgramu::novy(filter_okolo(teraz, (0..1200).step_by(60)), LimityProgramu::default());
    let mut n = Nahoda::zo_semienka(4122026);
    let mut b = vec![0u8; 70_000];
    let mut najviac_cakajucich = 0;
    loop {
        let dlzka = 1 + n.mensie_ako(65_536) as usize;
        let k = g.read(&mut b[..dlzka]).unwrap();
        if k == 0 {
            break;
        }
        c.pridaj(&b[..k]).unwrap();
        najviac_cakajucich = najviac_cakajucich.max(c.cakajucich());
    }
    assert!(g.vyrobenych > 50_000_000, "súbor má {} B", g.vyrobenych);
    assert!(najviac_cakajucich < 70_000, "čakajúcich najviac {najviac_cakajucich} B");
    let pamat = c.pamat();
    let p = c.dokonci().unwrap();
    // okno teraz −2 h … +24 h: relácie so začiatkom 70 h … 96 h = 27 na stanicu, 20 staníc
    assert_eq!((p.kanaly.len(), p.pocet_relacii(), p.skrateny, p.chybnych), (20, 540, false, 0));
    assert!(pamat < 1_000_000, "uložené relácie {pamat} B");
    for k in [0, 60, 1140] {
        let id = format!("k{k}.sk");
        let r = p.relacie(&id);
        assert_eq!((r.len(), r[0].zaciatok), (27, T0 + 70 * HODINA), "{id}");
        let (t, d) = p.teraz_a_dalej(&id, teraz);
        assert_eq!(t.unwrap().nazov, format!("Relácia 72 & {k}"));
        assert_eq!(d.unwrap().zaciatok, T0 + 73 * HODINA);
        assert_eq!(t.unwrap().kategorie, ["Spravodajstvo"]);
    }
    assert!(p.relacie("k1.sk").is_empty(), "nežiadaná stanica");
}

#[test]
fn gzip_rovnako_ako_xml() {
    let teraz = T0 + 30 * HODINA;
    let mut xml = Vec::new();
    Generator::novy(120).read_to_end(&mut xml).unwrap();
    let mut gz = vec![0x1F, 0x8B, 8, 0x08, 0, 0, 0, 0, 0, 3];
    gz.extend_from_slice(b"epg.xml\0");
    gz.extend(orchidea_formaty::deflate::zbal(&xml, 6));
    gz.extend(orchidea_formaty::kontrola::crc32(&xml).to_le_bytes());
    gz.extend((xml.len() as u32).to_le_bytes());
    assert!(gz.len() * 5 < xml.len());
    let f = filter_okolo(teraz, 0..120);
    let a = rozober_program(&mut &xml[..], f.clone(), LimityProgramu::default()).unwrap();
    let b = rozober_program(&mut &gz[..], f.clone(), LimityProgramu::default()).unwrap();
    assert_eq!(a, b);
    // okno 28 h … 54 h (teraz presne na celej hodine): začiatky 28 h … 53 h = 26 na stanicu
    assert_eq!(a.pocet_relacii(), 120 * 26);
    // limity: rozbalené XML, zbalený súbor, počet relácií, pamäť relácií
    let l = LimityProgramu { bajtov_xml: 1_000_000, ..LimityProgramu::default() };
    assert!(matches!(rozober_program(&mut &gz[..], f.clone(), l), Err(Chyba::Limit(_))));
    assert!(matches!(rozober_program(&mut &xml[..], f.clone(), l), Err(Chyba::Limit(_))));
    let l = LimityProgramu { bajtov_gzip: 1000, ..LimityProgramu::default() };
    assert!(matches!(rozober_program(&mut &gz[..], f.clone(), l), Err(Chyba::Limit(_))));
    let l = LimityProgramu { relacii: 100, ..LimityProgramu::default() };
    let p = rozober_program(&mut &gz[..], f.clone(), l).unwrap();
    assert!(p.skrateny && p.pocet_relacii() <= 100);
    let l = LimityProgramu { bajtov_relacii: 50_000, ..LimityProgramu::default() };
    let p = rozober_program(&mut &gz[..], f.clone(), l).unwrap();
    assert!(p.skrateny && p.pocet_relacii() < 120 * 26);
    // poškodený a skrátený gzip
    let mut zly = gz.clone();
    let k = zly.len() / 2;
    zly[k] ^= 0x55;
    assert!(rozober_program(&mut &zly[..], f.clone(), LimityProgramu::default()).is_err());
    assert!(rozober_program(&mut &gz[..gz.len() - 9], f, LimityProgramu::default()).is_err());
}

fn program(xml: &str, filter: FiltrProgramu) -> Result<Program, Chyba> {
    rozober_program(&mut xml.as_bytes(), filter, LimityProgramu::default())
}

#[test]
fn koniec_z_dalsej_okno_a_zle_casy() {
    let teraz = T0 + 10 * HODINA;
    let x = format!(
        "<tv>\
<programme start=\"{a}\" channel=\"a\"><title>Bez konca 1</title></programme>\
<programme start=\"{b}\" stop=\"{c}\" channel=\"a\"><title>S koncom</title><episode-num system=\"onscreen\">S02E07</episode-num><episode-num system=\"xmltv_ns\">0.0.</episode-num></programme>\
<programme start=\"{d}\" channel=\"a\"><title>Posledná</title><sub-title lang=\"en\">Part</sub-title><sub-title lang=\"cs\">Část</sub-title></programme>\
<programme start=\"{stara}\" stop=\"{stara_koniec}\" channel=\"a\"><title>Stará</title></programme>\
<programme start=\"{buduca}\" channel=\"a\"><title>Budúca</title></programme>\
<programme start=\"zlý čas\" channel=\"a\"><title>Zlá</title></programme>\
<programme start=\"20261201100000 BST\" channel=\"a\"><title>Pásmo menom</title></programme>\
<programme channel=\"a\"><title>Bez začiatku</title></programme>\
<programme start=\"{b}\" stop=\"{c}\"><title>Bez stanice</title></programme>\
</tv>",
        a = cas(teraz - HODINA, 0),
        b = cas(teraz, 0),
        c = cas(teraz + HODINA, 0),
        d = cas(teraz + 2 * HODINA, 0),
        stara = cas(teraz - 5 * HODINA, 0),
        stara_koniec = cas(teraz - 4 * HODINA, 0),
        buduca = cas(teraz + 30 * HODINA, 0),
    );
    let p = program(&x, FiltrProgramu::okolo(teraz)).unwrap();
    let r = p.relacie("a");
    assert_eq!(
        r.iter().map(|x| x.nazov.as_str()).collect::<Vec<_>>(),
        ["Bez konca 1", "S koncom", "Posledná"]
    );
    assert_eq!(r[0].koniec, Some(teraz), "koniec = začiatok ďalšej");
    assert_eq!((r[1].epizoda.as_deref(), r[2].koniec), (Some("S02E07"), None));
    assert_eq!(r[2].podnazov.as_deref(), Some("Část"), "čeština pred angličtinou");
    assert_eq!(p.chybnych, 3, "zlý čas, pásmo menom, bez začiatku");
    let (t, d) = p.teraz_a_dalej("a", teraz + 60);
    assert_eq!((t.unwrap().nazov.as_str(), d.unwrap().nazov.as_str()), ("S koncom", "Posledná"));
    // bez popisov a len vybrané jazyky
    let mut f = FiltrProgramu::okolo(teraz);
    f.popisy = false;
    f.jazyky = vec!["en".into()];
    let p = program(&x, f).unwrap();
    assert_eq!(p.relacie("a")[2].podnazov.as_deref(), Some("Part"));
}

#[test]
fn zle_xml_je_chyba() {
    let f = FiltrProgramu::okolo(T0);
    for (x, co) in [
        ("<html><body>chyba</body></html>", "nie je XMLTV"),
        ("<tv><programme></tv>", "nespárované značky"),
        ("<tv>", "neukončený"),
        ("", "prázdny"),
        ("<tv><channel id=\"a\" id=\"b\"/></tv>", "atribút dvakrát"),
        ("<tv>&bogus;</tv>", "neznáma entita"),
    ] {
        let e = program(x, f.clone()).unwrap_err();
        assert!(matches!(e, Chyba::Xml { .. } | Chyba::Odpoved(_)), "{co}: {e:?}");
    }
    // ISO-8859-1 a neplatné UTF-8
    let mut x = b"<?xml version='1.0' encoding='ISO-8859-1'?><tv><channel id='a'><display-name>\xC8T</display-name></channel></tv>".to_vec();
    let p = rozober_program(&mut &x[..], f.clone(), LimityProgramu::default()).unwrap();
    assert_eq!(p.kanaly[0].meno.as_deref(), Some("ÈT"));
    x = b"<tv><channel id='a'><display-name>\xC8T</display-name></channel></tv>".to_vec();
    let p = rozober_program(&mut &x[..], f, LimityProgramu::default()).unwrap();
    assert_eq!((p.kanaly[0].meno.as_deref(), p.nahradenych), (Some("\u{FFFD}T"), 1));
}
