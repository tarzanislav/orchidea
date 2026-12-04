//! Fuzzer (náhodné a pokazené vstupy) – rozbory nikdy nespadnú: čítač XML a programu XMLTV (aj zbalený gzip),
//! odpovede Xtream (filmy, seriály, krátky program), uložené nastavenia, čas XMLTV a text programu. Výsledky sa
//! neporovnávajú – dôležité je, že každý zlý vstup je chyba, nie pád.

use lyra_iptv::xml::{CitacXml, Udalost};
use lyra_iptv::xtream::{
    rozober_detail_filmu, rozober_detail_serialu, rozober_filmy, rozober_kratke_epg, rozober_serialy,
    text_programu,
};
use lyra_iptv::{FiltrProgramu, LimityProgramu, StavIptv, ZoznamZdrojov, cas_xmltv, rozober_program};
use orchidea_jadro::nahoda::Nahoda;

const XMLTV: &str = "<?xml version=\"1.0\"?><!DOCTYPE tv [<!ENTITY a \"b\">]><tv>\
<channel id=\"a\"><display-name lang=\"sk\">A &amp; B</display-name><icon src=\"x\"/></channel>\
<programme start=\"20261204190000 +0100\" stop=\"20261204200000 +0100\" channel=\"a\"><title>T&#x10D;</title>\
<desc><![CDATA[<p>]]></desc><episode-num system=\"xmltv_ns\">1.2.</episode-num><category>C</category></programme>\
<!-- poznámka --><?pi x?></tv>";

const JSONY: [&str; 6] = [
    r#"[{"stream_id":1,"name":"F","rating":"7","added":"1","category_ids":[1,"2"],"container_extension":"mkv"}]"#,
    r#"{"info":{"duration":"01:02:03","backdrop_path":["a"]},"movie_data":{"stream_id":"5"}}"#,
    r#"[{"series_id":"3","name":"S","backdrop_path":"x","last_modified":"9"}]"#,
    r#"{"seasons":[{"season_number":"1"}],"info":{},"episodes":{"1":[{"id":"7","season":"1","info":{"duration_secs":"5"}}]}}"#,
    r#"{"epg_listings":[{"title":"QQ==","start_timestamp":"5","stop_timestamp":"9","start":"2026-01-01 00:00:00"}]}"#,
    r#"{"format":"orchidea-iptv-zdroje","verzia":1,"zdroje":[{"id":"z1","menovka":"a","druh":"m3u","adresa":"http://iptv.example/a"}]}"#,
];

fn pokaz(n: &mut Nahoda, d: &[u8]) -> Vec<u8> {
    let mut v = d.to_vec();
    for _ in 0..1 + n.mensie_ako(4) {
        if v.is_empty() {
            break;
        }
        let i = n.mensie_ako(v.len() as u64) as usize;
        match n.mensie_ako(4) {
            0 => v[i] = n.dalsie() as u8,
            1 => {
                v.remove(i);
            }
            2 => v.insert(i, b"<>&;\"'/]!?-x\xC3\x00"[n.mensie_ako(14) as usize]),
            _ => v.truncate(i),
        }
    }
    v
}

fn vsetky_rozbory(n: &mut Nahoda, d: &[u8]) {
    let f = FiltrProgramu::okolo(1_796_410_800);
    let _ = rozober_program(&mut &d[..], f.clone(), LimityProgramu::default());
    // XML po náhodných kúskoch
    let mut c = CitacXml::novy();
    let mut hlbka = 0usize;
    let mut g = |u: Udalost<'_>| {
        match u {
            Udalost::Zaciatok { .. } => hlbka += 1,
            Udalost::Koniec { .. } => hlbka -= 1,
            Udalost::Text(_) => {}
        }
        Ok(())
    };
    let mut i = 0;
    let mut ok = true;
    while i < d.len() && ok {
        let k = (1 + n.mensie_ako(40) as usize).min(d.len() - i);
        ok = c.pridaj(&d[i..i + k], &mut g).is_ok();
        i += k;
    }
    if ok {
        let _ = c.dokonci();
    }
    let _ = rozober_filmy(d);
    let _ = rozober_detail_filmu(d, 1);
    let _ = rozober_serialy(d);
    let _ = rozober_detail_serialu(d, 1);
    let _ = rozober_kratke_epg(d);
    let _ = ZoznamZdrojov::rozober(d);
    let _ = StavIptv::rozober(d);
    let t = String::from_utf8_lossy(d);
    let _ = cas_xmltv(&t);
    let _ = text_programu(&t);
}

#[test]
fn nahodne_bajty_nikdy_nespadnu() {
    let mut n = Nahoda::zo_semienka(20_261_204);
    for _ in 0..3000 {
        let dlzka = n.mensie_ako(300) as usize;
        let mut d: Vec<u8> = (0..dlzka).map(|_| n.dalsie() as u8).collect();
        if n.mensie_ako(4) == 0 {
            // začiatok gzip – cesta rozbaľovania
            d.splice(0..0, [0x1F, 0x8B, 8, 0]);
        }
        vsetky_rozbory(&mut n, &d);
    }
}

#[test]
fn pokazene_platne_vstupy_nikdy_nespadnu() {
    let mut n = Nahoda::zo_semienka(4_122_026);
    let mut gz = vec![0x1F, 0x8B, 8, 0, 0, 0, 0, 0, 0, 3];
    gz.extend(orchidea_formaty::deflate::zbal(XMLTV.as_bytes(), 6));
    gz.extend(orchidea_formaty::kontrola::crc32(XMLTV.as_bytes()).to_le_bytes());
    gz.extend((XMLTV.len() as u32).to_le_bytes());
    let mut vzory: Vec<Vec<u8>> = vec![XMLTV.as_bytes().to_vec(), gz];
    vzory.extend(JSONY.iter().map(|j| j.as_bytes().to_vec()));
    // platné vstupy prejdú
    let p =
        rozober_program(&mut &vzory[1][..], FiltrProgramu::okolo(1_796_410_800), LimityProgramu::default())
            .unwrap();
    assert_eq!(p.pocet_relacii(), 1);
    for _ in 0..4000 {
        let v = &vzory[n.mensie_ako(vzory.len() as u64) as usize];
        let d = pokaz(&mut n, v);
        vsetky_rozbory(&mut n, &d);
    }
}
