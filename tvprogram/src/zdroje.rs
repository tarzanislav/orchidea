//! **Zdroje programu** – prevod programu EPG z `lyra-iptv` do modelu TV programu. Rozbor súborov a odpovedí sa
//! neopakuje: XMLTV číta prúdom [`lyra_iptv::xmltv`] (okno, len žiadané stanice, gzip), krátky program Xtream
//! (`get_short_epg`) aj tabuľku programu (`get_simple_data_table` – rovnaký tvar `{"epg_listings": [...]}`)
//! rozloží [`lyra_iptv::xtream::rozober_kratke_epg`]. Tu sa z relácie EPG urobí relácia modelu:
//!
//! - **stanica** = kľúč stanice zo zoznamu IPTV ([`lyra_iptv::KlucStanice::stanica`] – Xtream `x<stream_id>`,
//!   M3U `n:<meno>`), aby sa z označenej relácie dal urobiť plán archívu; párovanie podľa `tvg-id` / `epg_channel_id`,
//! - **druh a žánre** z kategórií ([`crate::slovnik`]), **séria a časť** z epizódy (`S01E05`, `S1 E5`, `E5`),
//!   Keď služba kategórie ani epizódu neposiela (Xtream), z názvu a opisu ([`crate::rozpoznanie`]),
//! - **krajina, rok, biografia, umenie, rozprávka** zo začiatku opisu ([`crate::temy::dopln_z_textu`]),
//! - relácia bez konca sa vynechá (model potrebuje koniec; čítač XMLTV ho doplní začiatkom ďalšej relácie).

use lyra_iptv::xmltv::{Program as ProgramEpg, Relacia as RelaciaEpg};
use lyra_iptv::{StanicaIptv, ZoznamIptv};

use crate::model::{Program, Relacia, Stanica};
use crate::slovnik::{najdi_druh, najdi_zanre};
use crate::temy::dopln_z_textu;

/// Séria a časť z textu epizódy (`S01E05`, `S1 E5`, `s2e10`, `E5`); čo nesedí, `(None, None)`.
pub fn seria_a_cast(epizoda: &str) -> (Option<u32>, Option<u32>) {
    let t = epizoda.to_ascii_uppercase();
    let cislo_za = |zn: char| -> Option<u32> {
        let i = t.find(zn)?;
        let c: String = t[i + 1..].trim_start().chars().take_while(char::is_ascii_digit).collect();
        c.parse().ok()
    };
    let cast = cislo_za('E');
    let seria = cislo_za('S').filter(|_| cast.is_some());
    (seria, cast)
}

/// Relácia modelu z relácie EPG na stanici `stanica` (bez konca → `None`).
pub fn z_relacie_epg(r: &RelaciaEpg, stanica: &str) -> Option<Relacia> {
    let koniec = r.koniec.filter(|&k| k > r.zaciatok)?;
    let (seria, cast) = r.epizoda.as_deref().map_or((None, None), seria_a_cast);
    let minuty = (koniec - r.zaciatok) as f64 / 60.0;
    let druh = najdi_druh(&r.kategorie, minuty, cast.is_some());
    let mut v =
        Relacia::nova(format!("{stanica}@{}", r.zaciatok), stanica, r.zaciatok, koniec, r.nazov.trim(), druh);
    v.podnazov = r.podnazov.clone().filter(|x| !x.is_empty());
    v.opis = r.popis.clone().filter(|x| !x.is_empty());
    v.zanre = najdi_zanre(&r.kategorie);
    v.seria = seria;
    v.cast = cast;
    if r.kategorie.is_empty() && r.epizoda.is_none() {
        // Xtream: kategórie ani epizódu neposiela, sú v texte
        crate::rozpoznanie::dopln_z_nazvu_a_opisu(&mut v);
    }
    dopln_z_textu(&mut v);
    Some(v)
}

/// Opak pre plán archívu: relácia EPG zo stanice s identifikátorom programu `kanal`.
pub fn do_relacie_epg(r: &Relacia, kanal: &str) -> RelaciaEpg {
    RelaciaEpg {
        kanal: kanal.to_string(),
        zaciatok: r.od,
        koniec: Some(r.do_),
        nazov: r.nazov.clone(),
        podnazov: r.podnazov.clone(),
        popis: r.opis.clone(),
        kategorie: Vec::new(),
        epizoda: r.cast.map(|c| match r.seria {
            Some(s) => format!("S{s:02}E{c:02}"),
            None => format!("E{c:02}"),
        }),
        ikona: None,
        archiv: false,
    }
}

/// Stanica modelu zo stanice IPTV (poradie 1 – je vo vlastnom zozname diváka).
pub fn stanica_iptv(s: &StanicaIptv) -> Stanica {
    Stanica { id: s.kluc.stanica.clone(), nazov: s.meno.clone(), krajina: None, poradie: 1 }
}

/// Program staníc zoznamu IPTV z programu EPG (XMLTV alebo zlúčený krátky program): stanica sa páruje podľa
/// identifikátora programu (`tvg-id`, `epg_channel_id`); stanice bez neho alebo bez relácií ostanú bez programu.
pub fn z_programu_epg(epg: &ProgramEpg, zoznam: &ZoznamIptv) -> Program {
    let mut p = Program::default();
    for s in &zoznam.stanice {
        p.stanice.push(stanica_iptv(s));
        let Some(kanal) = s.epg_id.as_deref().filter(|k| !k.is_empty()) else { continue };
        p.relacie.extend(epg.relacie(kanal).iter().filter_map(|r| z_relacie_epg(r, &s.kluc.stanica)));
    }
    p
}

/// Program priamo zo staníc v súbore XMLTV (bez zoznamu IPTV): stanica = `<channel id>`.
pub fn z_xmltv(epg: &ProgramEpg) -> Program {
    let mut p = Program::default();
    for k in &epg.kanaly {
        p.stanice.push(Stanica {
            id: k.id.clone(),
            nazov: k.meno.clone().unwrap_or_else(|| k.id.clone()),
            krajina: None,
            poradie: 4,
        });
        p.relacie.extend(epg.relacie(&k.id).iter().filter_map(|r| z_relacie_epg(r, &k.id)));
    }
    p
}

/// Relácie jednej stanice z krátkeho programu Xtream alebo tabuľky programu (`rozober_kratke_epg`).
pub fn z_kratkeho_epg(stanica: &StanicaIptv, relacie: &[RelaciaEpg]) -> Vec<Relacia> {
    relacie.iter().filter_map(|r| z_relacie_epg(r, &stanica.kluc.stanica)).collect()
}
