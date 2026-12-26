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
             segmentov={}\ntrvanie_ms={}\nnespojitosti={}\nstiahnute={}\n",
            self.plan,
            self.kandidat,
            self.bajtov,
            volitelne(self.celkom),
            volitelne(self.segment),
            self.segmentov,
            self.trvanie_ms,
            if nesp.is_empty() { "-".to_string() } else { nesp.join(",") },
            u8::from(self.stiahnute)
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
