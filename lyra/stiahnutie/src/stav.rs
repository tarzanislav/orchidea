//! **Stav pokračovania** (H467) – malý textový súbor `<meno>.mkv.stav` vedľa výstupu.
//!
//! Riadky `kľúč=hodnota` (prvý riadok je verzia). **Žiadna adresa** – plán sa rozpozná len kontrolným súčtom
//! hlavičky ([`crate::plan::PlanStiahnutia::kontrolny_sucet`]), ktorá adresy neobsahuje. Zápis ide do
//! `<meno>.stav.novy` a potom premenovaním na miesto starého (na Windows aj Linuxe nahradí starý súbor), takže
//! prerušenie počas zápisu nechá platný starý stav.

use std::fs;
use std::io::{self, Write};
use std::path::Path;

/// Prvý riadok súboru stavu.
pub const VERZIA: &str = "ORCHIDEA-STIAHNUTIE 1";

/// Stav sťahovania.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StavPokracovania {
    /// kontrolný súčet hlavičky plánu
    pub plan: u64,
    /// index kandidáta v pláne, ktorý dodáva obsah
    pub kandidat: usize,
    /// bajtov surového súboru, ktoré sú isté (HLS: koniec posledného celého segmentu)
    pub bajtov: u64,
    /// celková dĺžka priameho súboru podľa servera (ak je známa)
    pub celkom: Option<u64>,
    /// HLS: číslo posledného celého segmentu (Media Sequence Number)
    pub segment: Option<u64>,
    /// HLS: počet stiahnutých segmentov
    pub segmentov: u64,
    /// HLS: súčet trvaní stiahnutých segmentov (ms)
    pub trvanie_ms: u64,
    /// HLS: bajtové posuny segmentov s `EXT-X-DISCONTINUITY` (prebaľovač pred nimi vynuluje čítačku)
    pub nespojitosti: Vec<u64>,
    /// sťahovanie skončilo, chýba už len prebalenie / premenovanie
    pub stiahnute: bool,
    /// H479: kandidát priameho súboru (archív `.ts`, `timeshift.php`) presmeroval na zoznam HLS
    pub hls: bool,
    /// H479: `EXT-X-PROGRAM-DATE-TIME` prvého segmentu videa (ms od 1970, UTC) – presné orezanie archívu
    pub pdt_ms: Option<i64>,
    /// H479: odtlačok vybraných stôp HLS (bez adries) – iný výber = začať odznova
    pub odtlacok: u64,
    /// H479: stopy HLS s vydaniami (každá vo vlastnom dočasnom súbore)
    pub stopy: Vec<StavStopyHls>,
}

/// H479: stav jednej stopy HLS s vydaniami (video, zvukové vydanie, titulky) – bez adresy.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StavStopyHls {
    /// ID stopy ([`crate::hls_vydania::ID_VIDEA`] …)
    pub id: u64,
    /// `v` video, `a` zvuk, `t` titulky
    pub druh: char,
    /// `f` fMP4 (inicializácia + segmenty), `w` WebVTT (rámce segmentov), `x` nestiahnuté (nepodporené)
    pub format: char,
    /// posledný celý segment (Media Sequence Number)
    pub segment: Option<u64>,
    pub segmentov: u64,
    /// bajtov dočasného súboru stopy po poslednom celom segmente (aj inicializácia)
    pub bajtov: u64,
    /// súčet trvaní stiahnutých segmentov (ms)
    pub trvanie_ms: u64,
    /// stopa skončila (koniec zoznamu alebo orezania)
    pub hotova: bool,
    /// údaje z hlavného zoznamu (jazyk, meno, príznaky)
    pub popis: crate::hls_vydania::PopisHls,
}

/// Percentové kódovanie znakov `|`, `%`, `,`, `=` a riadiacich znakov (mená vydaní do riadku stavu).
fn koduj(s: &str) -> String {
    let mut v = String::new();
    for c in s.chars() {
        if matches!(c, '|' | '%' | ',' | '=') || c.is_control() {
            for b in c.to_string().bytes() {
                v.push_str(&format!("%{b:02X}"));
            }
        } else {
            v.push(c);
        }
    }
    v
}

fn dekoduj(s: &str) -> String {
    let b = s.as_bytes();
    let mut v = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && let Some(x) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            v.push(x);
            i += 3;
            continue;
        }
        v.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&v).into_owned()
}

impl StavStopyHls {
    /// Riadok `stopa=id|druh|format|segment|segmentov|bajtov|trvanie_ms|hotova|jazyk|meno|priznaky|kanalov`.
    pub fn riadok(&self) -> String {
        let p = &self.popis;
        let priznaky: String = [
            (p.povodna, 'o'),
            (p.predvolena, 'd'),
            (p.automaticka, 'a'),
            (p.vynutena, 'f'),
            (p.pre_nepocujucich, 'h'),
            (p.pre_nevidiacich, 'v'),
        ]
        .iter()
        .filter(|x| x.0)
        .map(|x| x.1)
        .collect();
        let vol = |v: Option<u64>| v.map_or("-".to_string(), |v| v.to_string());
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.id,
            self.druh,
            self.format,
            vol(self.segment),
            self.segmentov,
            self.bajtov,
            self.trvanie_ms,
            u8::from(self.hotova),
            p.jazyk.as_deref().map_or("-".to_string(), koduj),
            p.meno.as_deref().map_or("-".to_string(), |m| format!("+{}", koduj(m))),
            if priznaky.is_empty() { "-".into() } else { priznaky },
            vol(p.kanalov.map(u64::from)),
        )
    }

    pub fn z_riadku(r: &str) -> Option<StavStopyHls> {
        let c: Vec<&str> = r.split('|').collect();
        if c.len() != 12 {
            return None;
        }
        let vol = |v: &str| if v == "-" { Some(None) } else { v.parse::<u64>().ok().map(Some) };
        let priz = c[10];
        Some(StavStopyHls {
            id: c[0].parse().ok()?,
            druh: c[1].chars().next()?,
            format: c[2].chars().next()?,
            segment: vol(c[3])?,
            segmentov: c[4].parse().ok()?,
            bajtov: c[5].parse().ok()?,
            trvanie_ms: c[6].parse().ok()?,
            hotova: c[7] == "1",
            popis: crate::hls_vydania::PopisHls {
                jazyk: (c[8] != "-").then(|| dekoduj(c[8])),
                meno: c[9].strip_prefix('+').map(dekoduj),
                povodna: priz.contains('o'),
                predvolena: priz.contains('d'),
                automaticka: priz.contains('a'),
                vynutena: priz.contains('f'),
                pre_nepocujucich: priz.contains('h'),
                pre_nevidiacich: priz.contains('v'),
                kanalov: vol(c[11])?.and_then(|k| u8::try_from(k).ok()),
            },
        })
    }
}

impl StavPokracovania {
    pub fn novy(plan: u64) -> StavPokracovania {
        StavPokracovania { plan, ..StavPokracovania::default() }
    }

    /// Text súboru.
    pub fn text(&self, druh: &str, forma: &str) -> String {
        let volitelne = |v: Option<u64>| v.map_or("-".to_string(), |v| v.to_string());
        let nesp: Vec<String> = self.nespojitosti.iter().map(u64::to_string).collect();
        format!(
            "{VERZIA}\nplan={:016x}\ndruh={druh}\nforma={forma}\nkandidat={}\nbajtov={}\ncelkom={}\nsegment={}\n\
             segmentov={}\ntrvanie_ms={}\nnespojitosti={}\nstiahnute={}\nhls={}\npdt_ms={}\nodtlacok={:016x}\n{}",
            self.plan,
            self.kandidat,
            self.bajtov,
            volitelne(self.celkom),
            volitelne(self.segment),
            self.segmentov,
            self.trvanie_ms,
            if nesp.is_empty() { "-".to_string() } else { nesp.join(",") },
            u8::from(self.stiahnute),
            u8::from(self.hls),
            self.pdt_ms.map_or("-".to_string(), |v| v.to_string()),
            self.odtlacok,
            self.stopy.iter().map(|s| format!("stopa={}\n", s.riadok())).collect::<String>()
        )
    }

    /// Rozbor textu; zlá verzia alebo chýbajúci plán → `None` (začne sa odznova). Neznáme riadky sa ignorujú.
    pub fn z_textu(t: &str) -> Option<StavPokracovania> {
        let mut riadky = t.lines();
        if riadky.next()?.trim() != VERZIA {
            return None;
        }
        let mut s = StavPokracovania::default();
        let mut plan = None;
        let volitelne = |v: &str| if v == "-" { Some(None) } else { v.parse().ok().map(Some) };
        for r in riadky {
            let Some((k, v)) = r.split_once('=') else { continue };
            let v = v.trim();
            match k.trim() {
                "plan" => plan = u64::from_str_radix(v, 16).ok(),
                "kandidat" => s.kandidat = v.parse().ok()?,
                "bajtov" => s.bajtov = v.parse().ok()?,
                "celkom" => s.celkom = volitelne(v)?,
                "segment" => s.segment = volitelne(v)?,
                "segmentov" => s.segmentov = v.parse().ok()?,
                "trvanie_ms" => s.trvanie_ms = v.parse().ok()?,
                "nespojitosti" if v != "-" => {
                    s.nespojitosti = v.split(',').map(|x| x.trim().parse().ok()).collect::<Option<_>>()?;
                }
                "stiahnute" => s.stiahnute = v == "1",
                "hls" => s.hls = v == "1",
                "pdt_ms" if v != "-" => s.pdt_ms = Some(v.parse().ok()?),
                "odtlacok" => s.odtlacok = u64::from_str_radix(v, 16).ok()?,
                "stopa" => s.stopy.push(StavStopyHls::z_riadku(v)?),
                _ => {}
            }
        }
        s.plan = plan?;
        Some(s)
    }

    /// Načíta stav zo súboru; chýbajúci alebo nečitateľný súbor → `None`.
    pub fn nacitaj(cesta: &Path) -> Option<StavPokracovania> {
        StavPokracovania::z_textu(&fs::read_to_string(cesta).ok()?)
    }

    /// Uloží stav: dočasný súbor a premenovanie.
    pub fn uloz(&self, cesta: &Path, druh: &str, forma: &str) -> io::Result<()> {
        let mut docasny = cesta.as_os_str().to_owned();
        docasny.push(".novy");
        let docasny = std::path::PathBuf::from(docasny);
        {
            let mut f = fs::File::create(&docasny)?;
            f.write_all(self.text(druh, forma).as_bytes())?;
            f.sync_all()?;
        }
        fs::rename(&docasny, cesta)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn tam_a_spat() {
        let s = StavPokracovania {
            plan: 0xdead_beef_0123_4567,
            kandidat: 2,
            bajtov: 1_234_567,
            celkom: None,
            segment: Some(17),
            segmentov: 18,
            trvanie_ms: 36_000,
            nespojitosti: vec![188, 376_000],
            stiahnute: true,
            hls: true,
            pdt_ms: Some(1_798_300_000_123),
            odtlacok: 0xabc,
            stopy: vec![
                StavStopyHls {
                    id: 1,
                    druh: 'v',
                    format: 'f',
                    segment: Some(3),
                    segmentov: 4,
                    bajtov: 99,
                    ..Default::default()
                },
                StavStopyHls {
                    id: 102,
                    druh: 'a',
                    format: 'f',
                    hotova: true,
                    popis: crate::hls_vydania::PopisHls {
                        jazyk: None,
                        meno: Some("Pôvodný | zvuk, 100%".into()),
                        povodna: true,
                        kanalov: Some(2),
                        ..Default::default()
                    },
                    ..Default::default()
                },
            ],
        };
        let t = s.text("hls", "m3u8");
        assert!(t.starts_with(VERZIA));
        assert!(!t.contains("http"), "stav nesmie mať adresu");
        assert_eq!(StavPokracovania::z_textu(&t), Some(s));
        assert_eq!(StavPokracovania::z_textu("INÁ VERZIA\nplan=1\n"), None);
        assert_eq!(StavPokracovania::z_textu(&format!("{VERZIA}\nbajtov=5\n")), None, "bez plánu");
        assert_eq!(StavPokracovania::z_textu(&format!("{VERZIA}\nplan=a\nbajtov=x\n")), None);
    }
}
