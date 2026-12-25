//! **H440 (posudok Fable 25. 12., body 1–4 – menej stlačení na Domove):** pomôcky hostiteľa pre skratky Domova.
//!
//! - **Plagát Kinovne:** OK aj ▶ na Pokračovať v sledovaní hneď pokračuje od uloženej polohy, ▶ na Novo pridané
//!   prehrá od začiatku (detail Kinovne je pod filmom; po filme detail, Späť → Domov); ☰ či Info – detail.
//!   Zamknutý (rodičovský zámok) či chýbajúci titul – len detail ([`titul_plagatu`]).
//! - **▶ a Info** majú na samotnom Domove vlastný kláves ([`kluc_len_domova`]); S3, okno Počasia a ostatné obrazovky
//!   dostávajú ▶ ako OK (`kluc_domova`) a Info nie.
//! - **Číslice na Domove** – Živá TV rovno so stanicou: 1–9 = 1.–9. obľúbená stanica (bez obľúbených, či keď ich je
//!   menej, stanica s tým číslom), 0 = posledná pozeraná ([`automaticky`], [`sprava_iptv`]). Stanica sa vyberie tou
//!   istou cestou ako číslica v Živej TV (hlavička s číslom a menom, panel stanice pri štarte; neznáme číslo –
//!   hlásenie „nie je v zozname“).
//! - **Jedno okno vypnutia:** dlaždica Vypnúť pod správcom systému pošle [`RIADOK_VYPNUT_KRABICKU_DOMOV`] – správca
//!   ukáže tú istú ponuku ako tlačidlo napájania a Nastavenia (`vypnutie::Vypnutie::ziadost_domova`).

use crate::ovladac::Tlacidlo;
use orchidea_tv::{Akcia, Domov, Kluc};

/// Riadok Domova „človek zvolil dlaždicu Vypnúť“ – správca systému ukáže tú istú ponuku ako tlačidlo napájania
/// a Nastavenia → Vypnúť krabičku (Vypnúť = pohotovosť · Reštartovať · Vypnúť obraz · Späť).
pub(super) const RIADOK_VYPNUT_KRABICKU_DOMOV: &str = "VYPNUT_KRABICKU_DOMOV";

/// Tlačidlo ovládača, ktoré má na Domove vlastný kláves – ▶ (aj ⏯) = `Kluc::Prehraj` (plagát Kinovne hneď hrá,
/// inde ako OK), Info = `Kluc::Info` (plagát – detail). Ostatné obrazovky dostanú `kluc_domova` (▶ = OK).
pub(super) fn kluc_len_domova(t: Tlacidlo) -> Option<Kluc> {
    match t {
        Tlacidlo::Prehraj | Tlacidlo::PrehrajPauza => Some(Kluc::Prehraj),
        Tlacidlo::Info => Some(Kluc::Info),
        _ => None,
    }
}

/// Akcia plagátu Kinovne na Domove → (id titulu, `Some(od_zaciatku)` = hneď prehrať, `None` = detail) pre
/// `otvor_s3`; zamknutý či chýbajúci titul len detail. Iná akcia alebo index mimo zoznamu – `None`. Riadok do denníka.
pub(super) fn titul_plagatu(d: &Domov, a: Akcia) -> Option<(String, Option<bool>)> {
    let u = d.udaje();
    let (titul, prehrat, rad) = match a {
        Akcia::Pokracuj(i) => (u.pokracovanie.get(i), None, "Pokračovať"),
        Akcia::PokracujHned(i) => (u.pokracovanie.get(i), Some(false), "Pokračovať"),
        Akcia::OtvorNovinku(i) => (u.novinky.get(i), None, "Novo pridané"),
        Akcia::PrehrajNovinku(i) => (u.novinky.get(i), Some(true), "Novo pridané"),
        _ => return None,
    };
    let t = titul?;
    let prehrat = prehrat.filter(|_| !t.zamknute && t.dostupne);
    let co = match prehrat {
        Some(false) => "pokračovať hneď (H440)",
        Some(true) => "prehrať od začiatku (H440)",
        None => "detail titulu",
    };
    println!("TV Domov: plagát Kinovne ({rad}) – {co}");
    Some((t.id.clone(), prehrat))
}

/// Číslica z Domova pri dlaždici Živej TV (`Akcia::ZivaStanica`); riadok do denníka.
pub(super) fn cislica_zivej(a: Akcia) -> Option<u8> {
    let Akcia::ZivaStanica(c) = a else { return None };
    println!(
        "TV Domov: číslica {c} – Živá TV, {} (H440)",
        if c == 0 { "posledná stanica" } else { "obľúbená stanica" }
    );
    Some(c)
}

/// H253 „Spustiť stanicu automaticky“ pre otvorenie Živej TV z Domova – voľba z karty; **číslica z Domova:** 0 =
/// posledná stanica vždy (automaticky), 1–9 = stanica podľa číslice (automaticky nie – hrala by najprv posledná).
pub(super) fn automaticky(r: &mut crate::iptv::RelaciaIptv, cislica: Option<u8>) {
    let auto = match cislica {
        Some(c) => c == 0,
        None => crate::nastavenia_krabicky::iptv_automaticky_domova(),
    };
    r.nastav_automaticky(auto);
    println!(
        "TV IPTV: otvorené (Živá TV{}{})",
        if auto { ", stanica automaticky" } else { "" },
        cislica.map_or(String::new(), |c| format!(", číslica {c} z Domova (H440)"))
    );
}

/// Správa vlákna IPTV pre reláciu; prvý zoznam staníc po číslici 1–9 z Domova (`cislica`, potom `None`) vyberie
/// obľúbenú stanicu (alebo číslo) ako rozpísané číslo stanice a OK – tá istá cesta ako číslica v Živej TV.
pub(super) fn sprava_iptv(
    r: &mut crate::iptv::RelaciaIptv,
    sprava: crate::iptv::SpravaIptv,
    cislica: &mut Option<u8>,
) -> Vec<crate::iptv::VysledokIptv> {
    let cislo = match (&sprava, *cislica) {
        (crate::iptv::SpravaIptv::Stanice(u), Some(c)) => {
            *cislica = None;
            (c > 0).then(|| stanica_z_cislice_domova(u, c))
        }
        _ => None,
    };
    let mut k = vec![r.sprava(sprava)];
    if let Some((n, ako)) = cislo {
        println!("TV IPTV: číslica z Domova → stanica {n} ({ako}) (H440)");
        let teraz = std::time::Instant::now();
        for c in n.to_string().bytes() {
            k.push(r.cislica(c - b'0', teraz));
        }
        k.push(r.potvrd_cislo());
    }
    k
}

/// Číslo stanice pre číslicu `c` (1–9) z Domova – `c`-tá obľúbená stanica (poradie pridania, ako kategória Obľúbené
/// v Živej TV); bez obľúbených, alebo keď ich je menej, stanica s číslom `c` (ako číslica v Živej TV). Vráti (číslo,
/// odkiaľ – do denníka).
fn stanica_z_cislice_domova(u: &orchidea_tv::iptv::UdajeStanic, c: u8) -> (u32, &'static str) {
    let oblubena =
        usize::from(c).checked_sub(1).and_then(|i| u.oblubene.get(i)).and_then(|&i| u.stanice.get(i));
    match oblubena {
        Some(s) => (s.cislo, "obľúbená"),
        None => (u32::from(c), "číslo stanice"),
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_tv::iptv::{StanicaZoznamu, UdajeStanic};

    /// ▶ (aj ⏯) a Info majú na Domove vlastný kláves (ostatné obrazovky ▶ ako OK, Info nič); číslica z Domova →
    /// obľúbená stanica v poradí pridania, bez nej (či keď ich je menej) stanica s tým číslom.
    #[test]
    fn h440_tlacidla_a_stanica_z_domova() {
        assert_eq!(kluc_len_domova(Tlacidlo::Prehraj), Some(Kluc::Prehraj));
        assert_eq!(kluc_len_domova(Tlacidlo::PrehrajPauza), Some(Kluc::Prehraj));
        assert_eq!(kluc_len_domova(Tlacidlo::Info), Some(Kluc::Info));
        assert_eq!(kluc_len_domova(Tlacidlo::Ok), None);
        assert_eq!(super::super::kluc_domova(Tlacidlo::Prehraj), Some(Kluc::Ok), "inde ▶ ako OK");
        assert_eq!(super::super::kluc_domova(Tlacidlo::Info), None);
        let st = |cislo: u32| StanicaZoznamu {
            cislo,
            meno: format!("S{cislo}"),
            skupina: None,
            logo: false,
            archiv: false,
        };
        let mut u = UdajeStanic { stanice: vec![st(1), st(5), st(12), st(101)], ..Default::default() };
        assert_eq!(stanica_z_cislice_domova(&u, 3), (3, "číslo stanice"), "bez obľúbených");
        u.oblubene = vec![3, 1];
        assert_eq!(stanica_z_cislice_domova(&u, 1), (101, "obľúbená"));
        assert_eq!(stanica_z_cislice_domova(&u, 2), (5, "obľúbená"));
        assert_eq!(stanica_z_cislice_domova(&u, 3), (3, "číslo stanice"), "obľúbených je menej");
        assert_eq!(cislica_zivej(Akcia::ZivaStanica(4)), Some(4));
        assert_eq!(cislica_zivej(Akcia::Nic), None);
    }

    /// Plagát Kinovne: OK/▶ na Pokračovať a ▶ na Novo pridané hrajú hneď, ☰/Info a OK na Novo pridané detail;
    /// zamknutý či chýbajúci titul len detail; iná akcia nič.
    #[test]
    fn h440_titul_plagatu() {
        let mut u = super::super::udaje(orchidea_tv::PocasieDomova::Bez);
        let t = |id: &str| orchidea_tv::udalosti::TitulDomova {
            id: id.into(),
            nazov: id.into(),
            podnazov: None,
            priebeh: Some(0.5),
            zamknute: false,
            dostupne: true,
        };
        u.pokracovanie = vec![t("p0"), orchidea_tv::udalosti::TitulDomova { zamknute: true, ..t("p1") }];
        u.novinky = vec![t("n0"), orchidea_tv::udalosti::TitulDomova { dostupne: false, ..t("n1") }];
        let d = Domov::novy(u);
        assert_eq!(titul_plagatu(&d, Akcia::PokracujHned(0)), Some(("p0".into(), Some(false))));
        assert_eq!(titul_plagatu(&d, Akcia::Pokracuj(0)), Some(("p0".into(), None)));
        assert_eq!(titul_plagatu(&d, Akcia::PrehrajNovinku(0)), Some(("n0".into(), Some(true))));
        assert_eq!(titul_plagatu(&d, Akcia::OtvorNovinku(0)), Some(("n0".into(), None)));
        assert_eq!(titul_plagatu(&d, Akcia::PokracujHned(1)), Some(("p1".into(), None)), "zamknutý");
        assert_eq!(titul_plagatu(&d, Akcia::PrehrajNovinku(1)), Some(("n1".into(), None)), "chýba");
        assert_eq!(titul_plagatu(&d, Akcia::PokracujHned(9)), None);
        assert_eq!(titul_plagatu(&d, Akcia::Nic), None);
    }
}
