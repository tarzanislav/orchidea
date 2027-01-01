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
//! - **Zapnutie** ([`Stav`]): zariadenie vyžaduje podpis **natrvalo od chvíle, keď samo raz overilo platný podpis**
//!   skutočnými kľúčmi. Dovtedy berie balíky ako pred H505 a výsledok overenia len píše do denníka – chyba v kľúčoch ani
//!   v overení tak nikdy neodreže zariadenie od opráv. Značka je v dvoch kópiách; poškodená značka = podpis je povinný.
//! - **Vek** ([`over_vek`]): podpísaný starší balík sa neprijme. Porovnáva sa čas zostavenia s bežiacim programom
//!   a s najvyšším časom, aký už zariadenie z podpísaného balíka prijalo (v [`Stav`]). Návratu po zlyhaní sa to netýka –
//!   ten ide z karty.

use crate::aktualizacia::{self as balik, Balik, Chyba};
use orchidea_kryptografia::dvojpodpis::{self, VerejneKluce};
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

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

/// Popis balíka po posúdení podpisu ([`posud`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Posudeny {
    pub balik: Balik,
    /// `None` = podpis platí. `Some(dôvod)` = podpis chýba alebo neplatí a zariadenie ho ešte nevyžaduje.
    pub bez_podpisu: Option<String>,
}

/// Posúdi popis balíka `druh`-`arch` s podpisom `podpis` (`None` = balík ho nemá). Platný podpis sa prijme vždy; iný
/// balík len vtedy, keď zariadenie podpis ešte nevyžaduje (`povinny` = [`Stav::povinny`]).
pub fn posud(
    popis: &[u8],
    podpis: Option<&[u8]>,
    povinny: bool,
    kluce: &VerejneKluce<'_>,
    druh: &str,
    arch: &str,
) -> Result<Posudeny, Chyba> {
    let chyba = match podpis.map(|p| over_popis(popis, p, kluce, druh, arch)) {
        Some(Ok(balik)) => return Ok(Posudeny { balik, bez_podpisu: None }),
        Some(Err(e)) => Chyba::Odmietnuty(e),
        None => Chyba::BezPodpisu,
    };
    if povinny {
        return Err(chyba);
    }
    let text = std::str::from_utf8(popis).map_err(|_| Chyba::Ina("popis nie je text".into()))?;
    let b = Balik::z_textu(text)?;
    if b.druh != druh || b.arch != arch {
        return Err(Chyba::Ina(format!("iný balík ({}-{} {}), nie {druh}-{arch}", b.druh, b.arch, b.verzia)));
    }
    Ok(Posudeny { balik: b, bez_podpisu: Some(chyba.to_string()) })
}

/// Súbory stavu – dve kópie vedľa balíkov (krabička `aktualizacia/` na karte, server a PC `_aktualizacia`).
pub const SUBORY_STAVU: [&str; 2] = ["podpis-stav-1.txt", "podpis-stav-2.txt"];

/// **Stav podpisov zariadenia:** či už podpis vyžaduje a najvyšší čas zostavenia prijatý z podpísaného balíka.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stav {
    /// Zariadenie už samo overilo platný podpis – odvtedy ho vyžaduje.
    pub povinny: bool,
    /// `<druh>-<arch>` → čas zostavenia
    casy: BTreeMap<String, u64>,
}

impl Stav {
    /// Najvyšší prijatý čas zostavenia balíka `druh`-`arch` (0 = neznámy).
    pub fn najvyssi(&self, druh: &str, arch: &str) -> u64 {
        self.casy.get(&format!("{druh}-{arch}")).copied().unwrap_or(0)
    }

    /// Balík `b` **s platným podpisom** sa prijal: podpis je odteraz povinný a čas nikdy neklesne.
    pub fn prijmi(&mut self, b: &Balik) {
        self.prijmi_cas(&b.druh, &b.arch, b.cas);
    }

    /// [`Stav::prijmi`] pre podpísanú vec, ktorá nie je balík (obraz karty, H508).
    pub fn prijmi_cas(&mut self, druh: &str, arch: &str, cas: u64) {
        self.povinny = true;
        let c = self.casy.entry(format!("{druh}-{arch}")).or_default();
        *c = cas.max(*c);
    }

    fn riadky(&self) -> String {
        self.casy.iter().map(|(k, c)| format!("{k}={c}\n")).collect()
    }

    fn do_textu(&self) -> String {
        let r = self.riadky();
        format!(
            "# ORCHIDEA – podpis aktualizácií je povinný; najvyššie prijaté časy zostavenia (H505). Nemeniť.\n\
             {r}kontrola={}\n",
            balik::hex(&balik::odtlacok(r.as_bytes()))
        )
    }

    fn z_textu(t: &str) -> Option<BTreeMap<String, u64>> {
        let mut s = Stav::default();
        let mut kontrola = None;
        for r in t.lines().filter(|r| !r.starts_with('#')) {
            match r.split_once('=')? {
                ("kontrola", k) => kontrola = Some(k.to_string()),
                (k, c) => drop(s.casy.insert(k.to_string(), c.parse().ok()?)),
            }
        }
        (kontrola? == balik::hex(&balik::odtlacok(s.riadky().as_bytes()))).then_some(s.casy)
    }

    /// Stav z oboch kópií (`None` = súbor nie je): stačí jedna, aj poškodená, a podpis je povinný; časy sú najvyššie
    /// z dobrých kópií.
    fn z_kopii(kopie: &[Option<Vec<u8>>]) -> Stav {
        let mut s = Stav { povinny: kopie.iter().any(Option::is_some), ..Stav::default() };
        for casy in kopie.iter().flatten().filter_map(|k| Stav::z_textu(std::str::from_utf8(k).ok()?)) {
            for (k, c) in casy {
                let x = s.casy.entry(k).or_default();
                *x = c.max(*x);
            }
        }
        s
    }

    /// Prečíta stav z priečinka; kópia, ktorá sa nedá prečítať, sa berie ako poškodená (podpis je povinný).
    pub fn citaj(d: &Path) -> Stav {
        Stav::z_kopii(&SUBORY_STAVU.map(|s| match std::fs::read(d.join(s)) {
            Ok(b) => Some(b),
            Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => None,
            Err(_) => Some(Vec::new()),
        }))
    }

    /// Zapíše obe kópie, každú cez premenovanie. Nezmenené kópie sa neprepisujú; nezapnutý stav sa nezapisuje.
    pub fn zapis(&self, d: &Path) -> io::Result<()> {
        if !self.povinny {
            return Ok(());
        }
        let t = self.do_textu();
        for s in SUBORY_STAVU {
            let p = d.join(s);
            if std::fs::read(&p).is_ok_and(|b| b == t.as_bytes()) {
                continue;
            }
            let novy = d.join(format!("{s}.novy"));
            let mut f = std::fs::File::create(&novy)?;
            io::Write::write_all(&mut f, t.as_bytes())?;
            f.sync_all()?;
            drop(f);
            std::fs::rename(&novy, &p)?;
        }
        Ok(())
    }

    /// Veta o stave do denníka.
    pub fn veta(&self) -> &'static str {
        if self.povinny {
            "podpis aktualizácií (H505): povinný – prijme sa len balík podpísaný vydavateľom"
        } else {
            "podpis aktualizácií (H505): čakám na prvý platný podpis, potom bude povinný"
        }
    }
}

/// Je overený balík `b` dosť nový? Novší ako bežiaci program (`bezi_cas`; 0 = vývojové zostavenie alebo sa
/// neporovnáva) a nie starší ako najvyšší už prijatý čas (`najvyssi`; 0 = neznámy). Rovnaký ako prijatý je v poriadku –
/// je to tá istá verzia, napr. po prerušenom sťahovaní.
pub fn over_vek(b: &Balik, bezi_cas: u64, najvyssi: u64) -> Result<(), String> {
    if bezi_cas > 0 && b.cas <= bezi_cas {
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

    /// Skutočný podpis vydavateľa (`tests/vzory/podpis-vydavatela/`) prejde kľúčmi v programe – dôkaz, že verejné kľúče
    /// v `kanal.rs` patria k tajným kľúčom vlastníka. Vzorka je podpis textu, ktorý nie je balíkom.
    #[test]
    #[cfg_attr(
        not(vzorka_podpisu),
        ignore = "CHÝBA VZORKA skutočného podpisu vydavateľa (korene/tests/vzory/podpis-vydavatela/popis.txt, popis.podpis)"
    )]
    fn h505_skutocny_podpis_vydavatela() {
        #[cfg(vzorka_podpisu)]
        {
            let popis = include_bytes!("../tests/vzory/podpis-vydavatela/popis.txt");
            let podpis = include_bytes!("../tests/vzory/podpis-vydavatela/popis.podpis");
            assert_eq!(over(popis, podpis, crate::kanal::VEREJNY_KLUC), Ok(()));
            let mut iny = popis.to_vec();
            iny[0] ^= 1;
            assert!(over(&iny, podpis, crate::kanal::VEREJNY_KLUC).is_err());
        }
        #[cfg(not(vzorka_podpisu))]
        panic!("vzorka skutočného podpisu vydavateľa v repozitári nie je");
    }

    /// Kým zariadenie podpis nevyžaduje, prijme balík ako doteraz a povie prečo; potom už len podpísaný.
    #[test]
    fn h505_posudok_pred_zapnutim_a_po_nom() {
        let p = podpis(KONTEXT, POPIS);
        let iny = podpis(KONTEXT, "iny popis");
        let pos = |podpis: Option<&str>, povinny: bool| {
            posud(POPIS.as_bytes(), podpis.map(str::as_bytes), povinny, &SKUSOBNE_KLUCE, "klic", "aarch64")
        };
        for povinny in [false, true] {
            assert_eq!(pos(Some(&p), povinny).unwrap().bez_podpisu, None);
        }
        assert_eq!(pos(None, false).unwrap().bez_podpisu.as_deref(), Some(CHYBA_BEZ_PODPISU));
        assert!(pos(Some(&iny), false).unwrap().bez_podpisu.unwrap().contains("neplatí"));
        assert_eq!(pos(None, true), Err(Chyba::BezPodpisu));
        assert!(matches!(pos(Some(&iny), true), Err(Chyba::Odmietnuty(_))));
        // cudzí balík nikdy
        let cudzi = posud(POPIS.as_bytes(), None, false, &SKUSOBNE_KLUCE, "zberac", "aarch64");
        assert!(matches!(cudzi, Err(Chyba::Ina(_))));
    }

    /// Značka: chýba = ešte nezapnuté, poškodená = povinný; časy nikdy neklesnú a prežijú stratu jednej kópie.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn h505_stav_v_dvoch_kopiach() {
        let d = std::env::temp_dir().join(format!("orchidea-h505-stav-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(Stav::citaj(&d), Stav::default(), "priečinok nie je");
        std::fs::create_dir_all(&d).unwrap();
        Stav::default().zapis(&d).unwrap();
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0, "nezapnutý stav sa nezapisuje");
        assert!(Stav::default().veta().contains("čakám na prvý"));
        let b = |druh: &str, cas: u64| Balik {
            druh: druh.into(),
            arch: "aarch64".into(),
            cas,
            ..Balik::default()
        };
        let mut s = Stav::default();
        s.prijmi(&b("klic", 50));
        s.prijmi(&b("zavadzanie", 70));
        s.prijmi(&b("klic", 40));
        s.zapis(&d).unwrap();
        let c = Stav::citaj(&d);
        assert_eq!(c, s);
        assert!(c.povinny && c.veta().contains("povinný"));
        assert_eq!((c.najvyssi("klic", "aarch64"), c.najvyssi("zavadzanie", "aarch64")), (50, 70));
        assert_eq!(c.najvyssi("klic", "arm"), 0);
        // jedna kópia chýba alebo je poškodená – nič sa nestratí a ďalší zápis ju opraví
        std::fs::remove_file(d.join(SUBORY_STAVU[0])).unwrap();
        assert_eq!(Stav::citaj(&d), s);
        std::fs::write(d.join(SUBORY_STAVU[0]), "klic-aarch64=9\nkontrola=00\n").unwrap();
        assert_eq!(Stav::citaj(&d), s);
        s.zapis(&d).unwrap();
        std::fs::remove_file(d.join(SUBORY_STAVU[1])).unwrap();
        assert_eq!(Stav::citaj(&d), s, "prvá kópia sa opravila");
        // obe poškodené: podpis ostáva povinný, časy sú neznáme
        for (k, text) in [(0, &b""[..]), (1, &[0xff, 0][..])] {
            std::fs::write(d.join(SUBORY_STAVU[k]), text).unwrap();
        }
        assert_eq!(Stav::citaj(&d), Stav { povinny: true, ..Stav::default() });
        let _ = std::fs::remove_dir_all(&d);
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
