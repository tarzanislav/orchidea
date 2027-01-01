//! **H505 – podpis balíka aktualizácie pre domáce krabičky, server zberača a zberač na PC.** Jedno overenie pre všetky tri
//! miesta: server po stiahnutí z GitHubu, zberač na PC pred vlastnou výmenou, krabička pred zápisom na kartu. Každé si
//! overuje samo.
//!
//! - **Čo sa podpisuje:** presné bajty `popis.txt` – druh, procesor, verzia, čas zostavenia a odtlačok BLAKE3 každého
//!   súboru; podpis popisu tak kryje celý balík. Podpis je dvojitý (ECDSA P-384 a SLH-DSA, [`dvojpodpis`], platia len
//!   oba) v kontexte [`KONTEXT`].
//! - **Čím sa overuje:** jediné verejné kľúče v programe – [`crate::kanal::VEREJNY_KLUC`]. Program dáva vždy ten; skúšky
//!   dávajú skúšobný pár. Bez kľúčov neplatí nič.
//! - **Súbor [`SUBOR`]** leží vedľa `popis.txt`, v popise nie je. Zo servera sa pýta ako kus súboru `popis.podpis`
//!   ([`crate::aktualizacia::stiahni_popis`]): zberač spred H505 ho nepozná a odpovie chybou, balík potom podpis nemá.
//! - **Vek** ([`over_vek`]): podpísaný starší balík sa neprijme. Porovnáva sa čas zostavenia s bežiacim programom
//!   a s najvyšším časom, aký už zariadenie prijalo. Návratu po zlyhaní sa to netýka – ten ide z karty.

use crate::aktualizacia::Balik;
use orchidea_kryptografia::dvojpodpis::{self, VerejneKluce};

/// Súbor podpisu v priečinku balíka.
pub const SUBOR: &str = "popis.podpis";
/// Kontext dvojitého podpisu (podpis kanála používateľa ani programov pre Windows tu neplatí).
pub const KONTEXT: &str = dvojpodpis::KONTEXT_BALIK;
/// Pole správy `podpis=1`: krabička alebo zberač na PC vyžaduje podpísaný balík. Server mu iný neponúkne.
pub const POLE: &str = "podpis";
/// Veta o chýbajúcom podpise (jedna pre všetky miesta).
pub const CHYBA_BEZ_PODPISU: &str = "balík nemá podpis vydavateľa";

/// Overí podpis (bajty súboru [`SUBOR`]) presných bajtov popisu.
pub fn over(popis: &[u8], podpis: &[u8], kluce: &VerejneKluce<'_>) -> Result<(), String> {
    let text = std::str::from_utf8(podpis).map_err(|_| "podpis vydavateľa nie je text".to_string())?;
    dvojpodpis::over(kluce, KONTEXT, popis, text).map_err(|e| format!("podpis vydavateľa neplatí – {e}"))
}

/// Overí podpis popisu a až potom ho prečíta; balík musí byť `druh`-`arch` a mať známy čas zostavenia.
pub fn over_popis(
    popis: &[u8],
    podpis: &[u8],
    kluce: &VerejneKluce<'_>,
    druh: &str,
    arch: &str,
) -> Result<Balik, String> {
    over(popis, podpis, kluce)?;
    let text = std::str::from_utf8(popis).map_err(|_| "popis nie je text".to_string())?;
    let b = Balik::z_textu(text).map_err(|e| format!("popis: {e}"))?;
    if b.druh != druh || b.arch != arch {
        return Err(format!("podpísaný je iný balík ({}-{}), nie {druh}-{arch}", b.druh, b.arch));
    }
    if b.cas == 0 {
        return Err(format!("podpísaný balík {} nemá čas zostavenia", b.verzia));
    }
    Ok(b)
}

/// Je overený balík `b` dosť nový? Novší ako bežiaci program (`bezi_cas`; 0 = vývojové zostavenie alebo sa
/// neporovnáva) a nie starší ako najvyšší už prijatý čas (`najvyssi`; 0 = neznámy). Rovnaký ako prijatý je v poriadku –
/// je to tá istá verzia, napr. po prerušenom sťahovaní.
pub fn over_vek(b: &Balik, bezi_cas: u64, najvyssi: u64) -> Result<(), String> {
    if b.cas <= bezi_cas {
        return Err(format!(
            "verzia {} (čas zostavenia {}) nie je novšia ako bežiaca (čas {bezi_cas})",
            b.verzia, b.cas
        ));
    }
    if b.cas < najvyssi {
        return Err(format!(
            "verzia {} (čas zostavenia {}) je staršia ako už prijatá (čas {najvyssi})",
            b.verzia, b.cas
        ));
    }
    Ok(())
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_kryptografia::dvojpodpis::{NAHODA_KLUCOV_B, SKUSOBNE_KLUCE, SKUSOBNE_SEMENO, TajneKluce};

    const POPIS: &str = "# ORCHIDEA – balík aktualizácie (R264)\ndruh=klic\narch=aarch64\nverzia=abc1234\n\
                         cas=1797600000\nsubor=init 3 6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85\n";

    fn podpis(kontext: &str, t: &str) -> String {
        TajneKluce::z_nahody(&SKUSOBNE_SEMENO).podpis(kontext, t.as_bytes(), &[0; 16]).unwrap()
    }

    /// Platí len podpis presne tohto popisu, oboma kľúčmi a v kontexte balíka.
    #[test]
    fn h505_podpis_popisu() {
        let p = podpis(KONTEXT, POPIS);
        let (popis, podpisany) = (POPIS.as_bytes(), p.as_bytes());
        assert_eq!(
            over_popis(popis, podpisany, &SKUSOBNE_KLUCE, "klic", "aarch64").unwrap().verzia,
            "abc1234"
        );
        // zmenený súbor, verzia alebo čas
        for iny in [
            POPIS.replace("6437b3", "6437b4"),
            POPIS.replace("abc1234", "abc1235"),
            POPIS.replace("1797600000", "1797600001"),
            format!("{POPIS}\n"),
        ] {
            assert!(over(iny.as_bytes(), podpisany, &SKUSOBNE_KLUCE).unwrap_err().contains("nesedí"));
        }
        // iný účel, pokazený, prázdny, nie text
        let kanal = podpis(dvojpodpis::KONTEXT_KANAL, POPIS);
        for zly in [kanal.as_bytes(), &podpisany[1..], b"", &[0xff, 0xfe]] {
            assert!(over(popis, zly, &SKUSOBNE_KLUCE).is_err());
        }
        // iný vydavateľ, len jeden z kľúčov správny, bez kľúčov, skutočné kľúče v programe
        let (p2, s2) = TajneKluce::z_nahody(&[3; NAHODA_KLUCOV_B]).verejne();
        for k in [
            VerejneKluce { p384: &p2, slhdsa: &s2 },
            VerejneKluce { p384: &p2, ..SKUSOBNE_KLUCE },
            VerejneKluce { slhdsa: &s2, ..SKUSOBNE_KLUCE },
            VerejneKluce { p384: "", slhdsa: "" },
            *crate::kanal::VEREJNY_KLUC,
        ] {
            assert!(over(popis, podpisany, &k).is_err());
        }
        // správny podpis, ale iný balík, než sa čaká
        for (d, a) in [("zberac", "aarch64"), ("klic", "windows-x86_64")] {
            let e = over_popis(popis, podpisany, &SKUSOBNE_KLUCE, d, a).unwrap_err();
            assert!(e.contains("iný balík"), "{e}");
        }
        // bez času zostavenia sa vek nedá posúdiť
        let bez = POPIS.replace("cas=1797600000\n", "");
        let p = podpis(KONTEXT, &bez);
        let e = over_popis(bez.as_bytes(), p.as_bytes(), &SKUSOBNE_KLUCE, "klic", "aarch64").unwrap_err();
        assert!(e.contains("čas zostavenia"), "{e}");
    }

    #[test]
    fn h505_vek_balika() {
        let b = Balik { verzia: "abc1234".into(), cas: 1000, ..Balik::default() };
        assert!(over_vek(&b, 999, 0).is_ok());
        assert!(over_vek(&b, 0, 1000).is_ok(), "tá istá verzia po prerušení");
        assert!(over_vek(&b, 1000, 0).unwrap_err().contains("nie je novšia"));
        assert!(over_vek(&b, 500, 1001).unwrap_err().contains("staršia ako už prijatá"));
    }
}
