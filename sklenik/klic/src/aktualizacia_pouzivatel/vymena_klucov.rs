//! **H506 – skúšky výmeny podpisových kľúčov aktualizáciou.** Celá krabička v dočasnom priečinku: skutočný klient
//! ([`kolo`]), zápis na kartu a štartér cesty R264 a záznam prijatých časov ([`navrat`]); každý program verí len sade
//! kľúčov, s ktorou bol „zostavený“. Len skúšobné kľúče. Závery a postup: `docs/dvojpodpis.md`, časť Výmena kľúčov.
//!
//! Napodobnené: potvrdenie verzie (zápis `dobra=` do stavu karty) a reštart. Výpadok prúdu je karta v stave, v akom ju
//! nechá prerušený zápis.
#![cfg(not(target_family = "wasm"))] // dočasný priečinok

use super::*;
use crate::aktualizacia::{Stav as StavKarty, priprav_z_kanala_do, starter_v_priecinku};
use orchidea_kryptografia::dvojpodpis::NAHODA_KLUCOV_B;
use sklenik_korene::aktualizacia::{self as balik, Balik, Subor};
use sklenik_korene::kanal::{TajneKluce, VerejneKluce};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

/// Sada kľúčov vydavateľa. `podpis` – meno súboru podpisu, ktorý program s touto sadou číta ([`kanal::PODPIS`]
/// v jeho zostave; pri výmene sady sa mení spolu s ňou).
struct Sada {
    tajne: TajneKluce,
    verejne: VerejneKluce<'static>,
    podpis: &'static str,
}

/// Stará a nová hlavná sada, tretia hlavná a záložná.
struct Sady {
    stara: Sada,
    nova: Sada,
    tretia: Sada,
    zaloha: Sada,
}

fn sady() -> &'static Sady {
    static S: OnceLock<Sady> = OnceLock::new();
    S.get_or_init(|| {
        let sada = |i: u8, podpis| {
            let tajne = TajneKluce::z_nahody(&[i; NAHODA_KLUCOV_B]);
            let (p, s) = tajne.verejne();
            Sada { tajne, verejne: VerejneKluce { p384: p.leak(), slhdsa: s.leak() }, podpis }
        };
        Sady {
            stara: sada(21, kanal::PODPIS),
            nova: sada(22, "stav-pouzivatel-2.podpis"),
            tretia: sada(23, "stav-pouzivatel-3.podpis"),
            zaloha: sada(24, ""),
        }
    })
}

/// Program: verzia, čas zostavenia, hlavná sada a či pozná aj záložnú.
#[derive(Clone, Copy)]
struct Program {
    verzia: &'static str,
    cas: u64,
    sada: &'static Sada,
    zaloha: bool,
}

fn program(verzia: &'static str, cas: u64, sada: &'static Sada) -> Program {
    Program { verzia, cas, sada, zaloha: false }
}

impl Program {
    fn so_zalohou(self) -> Program {
        Program { zaloha: true, ..self }
    }

    fn kluce(&self) -> Kluce<'static> {
        let k = Kluce::len_hlavne(&self.sada.verejne);
        if self.zaloha { Kluce { zalozne: sady().zaloha.verejne, ..k } } else { k }
    }

    /// Súbory balíka; verejné kľúče sú v programe ako text.
    fn subory(&self) -> Vec<(&'static str, Vec<u8>)> {
        let v = &self.sada.verejne;
        let init = format!("KLIC {}\0{}\0{}\0", self.verzia, v.p384, v.slhdsa).into_bytes();
        vec![
            ("init", init),
            ("usr/bin/hevc_meranie", vec![7; 3000]),
            ("usr/share/orchidea/media.txt", vec![8; 50]),
        ]
    }

    fn balik(&self) -> Balik {
        let subor = |(c, d): &(&str, Vec<u8>)| Subor {
            cesta: c.to_string(),
            velkost: d.len() as u64,
            odtlacok: balik::odtlacok(d),
        };
        Balik {
            druh: "klic".into(),
            arch: crate::aktualizacia::arch().into(),
            verzia: self.verzia.into(),
            cas: self.cas,
            subory: self.subory().iter().map(subor).collect(),
        }
    }
}

/// Vydanie na GitHube: súbory pod menami, 404 pre ostatné; počíta požiadavky.
#[derive(Default)]
struct Vydanie {
    subory: HashMap<String, Vec<u8>>,
    ziadosti: Vec<String>,
}

impl Zdroj for Vydanie {
    fn ziskaj(&mut self, subor: &str, _najviac: usize) -> Result<Option<Vec<u8>>, String> {
        self.ziadosti.push(subor.to_string());
        Ok(self.subory.get(subor).cloned())
    }
}

/// Vydanie programu `p` so stavom `stav` a podpismi (meno súboru, text).
fn vydanie_s(p: &Program, stav: &str, podpisy: &[(&str, String)]) -> Vydanie {
    let mut v = Vydanie::default();
    for (c, d) in p.subory() {
        v.subory.insert(kanal::subor_vydania("klic", crate::aktualizacia::arch(), c), d);
    }
    v.subory.insert(kanal::STAV.into(), stav.into());
    v.subory.extend(podpisy.iter().map(|(m, t)| (m.to_string(), t.clone().into_bytes())));
    v
}

/// Bežné vydanie podpísané sadami `podpisali` – každá do svojho súboru.
fn vydanie(p: &Program, podpisali: &[&Sada]) -> Vydanie {
    let stav = kanal::stav_z_popisu(&p.balik());
    let podpis = |s: &&Sada| (s.podpis, kanal::podpis(&s.tajne, stav.as_bytes(), &[1; 16]).unwrap());
    vydanie_s(p, &stav, &podpisali.iter().map(podpis).collect::<Vec<_>>())
}

/// Podpis stavu `stav` záložnou sadou do súboru, ktorý čítajú programy so sadou `pre`.
fn zalozny(stav: &str, pre: &Sada) -> (&'static str, String) {
    (pre.podpis, kanal::podpis_zmeny(&sady().zaloha.tajne, stav.as_bytes(), &[1; 16]).unwrap())
}

/// Krabička: karta (priečinok aktualizácie a záznam prijatých časov) a program, ktorý práve beží.
struct Skrinka {
    koren: PathBuf,
    /// všetky programy, ktoré sa na krabičku môžu dostať; prvý je program z karty
    programy: Vec<Program>,
    bezi: Program,
}

impl Skrinka {
    fn nova(programy: &[Program]) -> Skrinka {
        static CISLO: AtomicU32 = AtomicU32::new(0);
        let meno = format!("orchidea-h506-{}-{}", std::process::id(), CISLO.fetch_add(1, Ordering::Relaxed));
        let koren = std::env::temp_dir().join(meno);
        let _ = std::fs::remove_dir_all(&koren);
        std::fs::create_dir_all(koren.join("prijate")).unwrap();
        Skrinka { koren, programy: programy.to_vec(), bezi: programy[0] }
    }

    fn karta(&self) -> PathBuf {
        self.koren.join("aktualizacia")
    }

    fn stav(&self) -> StavKarty {
        StavKarty::z_textu(&std::fs::read_to_string(self.karta().join("stav.txt")).unwrap())
    }

    fn zapis_stav(&self, s: &StavKarty) {
        std::fs::write(self.karta().join("stav.txt"), s.do_textu()).unwrap();
    }

    /// Zapnutie: štartér vyberie verziu z karty, inak beží program z karty. Vráti režim.
    fn start(&mut self) -> String {
        let rezim = starter_v_priecinku(&self.karta(), &self.koren.join("pamat")).unwrap_or("karta".into());
        let verzia = rezim.split(' ').nth(1).unwrap_or(self.programy[0].verzia);
        self.bezi = *self.programy.iter().find(|p| p.verzia == verzia).unwrap();
        rezim
    }

    /// Kontrola kanála bežiacim programom (jeho kľúče, jeho súbor podpisu). Záznam prijatých časov je vždy z karty.
    fn kontrola(&self, v: &mut Vydanie) -> Vysledok {
        /// Program číta podpis pod menom zo svojej zostavy ([`kanal::PODPIS`]).
        struct Premenuj<'a>(&'a mut Vydanie, &'static str);
        impl Zdroj for Premenuj<'_> {
            fn ziskaj(&mut self, subor: &str, najviac: usize) -> Result<Option<Vec<u8>>, String> {
                self.0.ziskaj(if subor == kanal::PODPIS { self.1 } else { subor }, najviac)
            }
        }
        let prijate = self.koren.join("prijate");
        let mut zaznam = navrat::Zaznam::default();
        zaznam.nacitaj(&mut || navrat::citaj_z(&prijate));
        let krabicka = Krabicka {
            arch: crate::aktualizacia::arch(),
            verzia: self.bezi.verzia,
            cas: self.bezi.cas,
            najvyssi_cas: zaznam.najvyssie.zostavenie,
            zlyhane: &[],
        };
        kolo(
            &mut Premenuj(v, self.bezi.sada.podpis),
            &self.bezi.kluce(),
            &krabicka,
            &mut |n| zaznam.prijmi(n, &mut |n| navrat::zapis_do(&prijate, n)),
            &mut || true,
            &mut || true,
            &mut |v, stiahni| priprav_z_kanala_do(&self.karta(), v, stiahni),
        )
    }

    /// Posudok zdravia uznal bežiacu verziu: potvrdená, skúška sa skončila.
    fn potvrd(&self) {
        let s = self.stav();
        assert_eq!(s.skusana.as_deref(), Some(self.bezi.verzia));
        self.zapis_stav(&StavKarty { dobra: s.skusana, zlyhane: s.zlyhane, ..StavKarty::default() });
    }

    /// Kontrola, reštart do novej verzie a jej potvrdenie.
    fn aktualizuj(&mut self, v: &mut Vydanie, verzia: &str) {
        assert_eq!(self.kontrola(v), Vysledok::Pripravena(verzia.into()));
        assert_eq!(self.start(), format!("skuska {verzia} 1"));
        self.potvrd();
    }
}

impl Drop for Skrinka {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.koren);
    }
}

fn odmietnute(v: Vysledok, preco: &str) {
    assert!(matches!(&v, Vysledok::Odmietnute(e) if e.contains(preco)), "čaká sa „{preco}“, je {v:?}");
}

/// Programy skúšok: z karty (stará sada), prechodný a dva ďalšie s novou sadou.
fn rad() -> [Program; 4] {
    let s = sady();
    [
        program("karta00", 1000, &s.stara),
        program("prech01", 2000, &s.nova),
        program("nova002", 3000, &s.nova),
        program("nova003", 4000, &s.nova),
    ]
}

/// Verzia podpísaná starou sadou prinesie novú; potom platí len nová.
#[test]
fn h506_po_vymene_plati_len_nova_sada() {
    let (s, p) = (sady(), rad());
    let mut k = Skrinka::nova(&p);
    // stará sada verziu podpísanú len novou neprijme
    odmietnute(k.kontrola(&mut vydanie(&p[1], &[&s.nova])), "nemá podpis");
    k.aktualizuj(&mut vydanie(&p[1], &[&s.stara]), "prech01");
    // beží nová sada: podpis starej neplatí, ani keby bol v súbore, ktorý číta nová
    odmietnute(k.kontrola(&mut vydanie(&p[2], &[&s.stara])), "nemá podpis");
    let stav = kanal::stav_z_popisu(&p[2].balik());
    let stary = kanal::podpis(&s.stara.tajne, stav.as_bytes(), &[1; 16]).unwrap();
    odmietnute(k.kontrola(&mut vydanie_s(&p[2], &stav, &[(s.nova.podpis, stary)])), "✗");
    // podpis novej platí, aj vedľa podpisu starej
    k.aktualizuj(&mut vydanie(&p[2], &[&s.nova]), "nova002");
    k.aktualizuj(&mut vydanie(&p[3], &[&s.stara, &s.nova]), "nova003");
    assert_eq!(k.start(), "dobra nova003");
    // prechodné vydanie s oboma podpismi: nový program ho spozná ako svoje, nehlási chybu
    let mut k = Skrinka::nova(&p);
    let mut v = vydanie(&p[1], &[&s.stara, &s.nova]);
    k.aktualizuj(&mut v, "prech01");
    assert!(matches!(k.kontrola(&mut v), Vysledok::Nic(_)));
}

/// Výpadok prúdu v ktorejkoľvek chvíli výmeny: krabička vždy naštartuje s jednou celou sadou a výmenu dokončí.
#[test]
fn h506_vypadok_prudu_pocas_vymeny() {
    let (s, p) = (sady(), rad());
    let mut v = vydanie(&p[1], &[&s.stara, &s.nova]);
    // hotový zápis – z neho sa skladá karta po prerušení
    let vzor = Skrinka::nova(&p);
    assert_eq!(vzor.kontrola(&mut v), Vysledok::Pripravena("prech01".into()));
    let subory = p[1].subory();
    // prerušenie pri i-tom súbore (v polovici), po všetkých súboroch a po popise, vždy pred zápisom stavu
    for i in 0..=subory.len() + 1 {
        let mut k = Skrinka::nova(&p);
        for (j, (c, d)) in subory.iter().enumerate().take(i + 1) {
            let c = k.karta().join("prech01").join(c);
            std::fs::create_dir_all(c.parent().unwrap()).unwrap();
            std::fs::write(c, if j == i { &d[..d.len() / 2] } else { &d[..] }).unwrap();
        }
        if i > subory.len() {
            let popis = vzor.karta().join("prech01").join(balik::POPIS);
            std::fs::copy(popis, k.karta().join("prech01").join(balik::POPIS)).unwrap();
            std::fs::write(k.karta().join("stav.novy"), "dobra=\nskus").unwrap();
        }
        assert_eq!(k.start(), "karta", "prerušenie {i}");
        k.aktualizuj(&mut v, "prech01");
        k.aktualizuj(&mut vydanie(&p[2], &[&s.nova]), "nova002");
    }
    // po zápise: pred reštartom, počas skúšky (ešte nepotvrdená) a po potvrdení
    let mut k = Skrinka::nova(&p);
    assert_eq!(k.kontrola(&mut v), Vysledok::Pripravena("prech01".into()));
    assert_eq!(k.start(), "skuska prech01 1");
    assert_eq!(k.start(), "skuska prech01 2");
    k.potvrd();
    assert_eq!(k.start(), "dobra prech01");
    // poškodený súbor overenej verzie: beží program z karty, nie napoly vymenený
    std::fs::write(k.karta().join("prech01/init"), b"KL").unwrap();
    assert_eq!(k.start(), "karta");
}

/// Skúšaná verzia spadne do vyčerpania pokusov → predošlá potvrdená. Podľa toho, ktorú sadu má:
/// stará – dostane sa ďalej, len kým vydania podpisuje aj stará sada (alebo záložná); nová – bez zmeny.
#[test]
fn h506_navrat_na_potvrdenu_verziu() {
    let (s, r) = (sady(), rad());
    let dobra = program("stara01", 1500, &s.stara);
    let p = [r[0], dobra, r[1], r[2], r[3]];
    let spadne = |k: &mut Skrinka, v: &mut Vydanie, verzia: &str, predosla: &str| {
        assert_eq!(k.kontrola(v), Vysledok::Pripravena(verzia.into()));
        // verzia z kanála má na krabičke 4 pokusy (v skúškach ich zápis nenastaví)
        k.zapis_stav(&StavKarty { najviac: 4, ..k.stav() });
        for pokus in 1..=4 {
            assert_eq!(k.start(), format!("skuska {verzia} {pokus}"));
        }
        assert_eq!(k.start(), format!("dobra {predosla}"));
    };
    // predošlá má starú sadu
    let mut k = Skrinka::nova(&p);
    k.aktualizuj(&mut vydanie(&dobra, &[&s.stara]), "stara01");
    spadne(&mut k, &mut vydanie(&r[1], &[&s.stara]), "prech01", "stara01");
    assert_eq!(k.kontrola(&mut vydanie(&r[1], &[&s.stara])), Vysledok::Zlyhala("prech01".into()));
    odmietnute(k.kontrola(&mut vydanie(&r[2], &[&s.nova])), "nemá podpis");
    k.aktualizuj(&mut vydanie(&r[2], &[&s.stara, &s.nova]), "nova002");
    // predošlá už má novú sadu
    let mut k = Skrinka::nova(&p);
    k.aktualizuj(&mut vydanie(&r[1], &[&s.stara]), "prech01");
    spadne(&mut k, &mut vydanie(&r[2], &[&s.nova]), "nova002", "prech01");
    k.aktualizuj(&mut vydanie(&r[3], &[&s.nova]), "nova003");
}

/// Karta stratila priečinok aktualizácie → pôvodný program, ktorý pozná len starú sadu. Záznam prijatých časov ostal.
#[test]
fn h506_navrat_na_program_z_karty() {
    let (s, p) = (sady(), rad());
    let mut k = Skrinka::nova(&p);
    k.aktualizuj(&mut vydanie(&p[1], &[&s.stara]), "prech01");
    k.aktualizuj(&mut vydanie(&p[2], &[&s.nova]), "nova002");
    std::fs::remove_dir_all(k.karta()).unwrap();
    assert_eq!(k.start(), "karta");
    // staršie prechodné vydanie nepomôže – krabička už prijala novšie
    odmietnute(k.kontrola(&mut vydanie(&p[1], &[&s.stara])), "staršia ako už prijatá");
    // vydanie len s novým podpisom starý program neprijme
    odmietnute(k.kontrola(&mut vydanie(&p[2], &[&s.nova])), "nemá podpis");
    // terajšie vydanie podpísané aj starou sadou ho vráti naraz, bez prechodnej verzie
    k.aktualizuj(&mut vydanie(&p[2], &[&s.stara, &s.nova]), "nova002");
    k.aktualizuj(&mut vydanie(&p[3], &[&s.nova]), "nova003");
}

/// Hlavná sada sa stratila: vydanie podpísané záložnou prinesie novú hlavnú. Krabičke s novou sadou stačí jej podpis.
#[test]
fn h506_zalozna_sada_vymeni_kluce() {
    let s = sady();
    let p = rad().map(Program::so_zalohou);
    let stav = kanal::stav_zmeny_klucov(&p[1].balik(), &s.nova.verejne);
    let novy = kanal::podpis(&s.nova.tajne, stav.as_bytes(), &[1; 16]).unwrap();
    let mut v = vydanie_s(&p[1], &stav, &[zalozny(&stav, &s.stara), (s.nova.podpis, novy)]);
    // program bez záložnej sady ten istý podpis odmietne
    odmietnute(Skrinka::nova(&rad()).kontrola(&mut v), "✗");
    let mut k = Skrinka::nova(&p);
    k.aktualizuj(&mut v, "prech01");
    assert!(matches!(k.kontrola(&mut v), Vysledok::Nic(_)));
    k.aktualizuj(&mut vydanie(&p[2], &[&s.nova]), "nova002");
    // návrat na program z karty: pomôže novšie vydanie, tiež so záložným podpisom
    std::fs::remove_dir_all(k.karta()).unwrap();
    assert_eq!(k.start(), "karta");
    odmietnute(k.kontrola(&mut v), "staršia ako už prijatá");
    let stav = kanal::stav_zmeny_klucov(&p[2].balik(), &s.nova.verejne);
    k.aktualizuj(&mut vydanie_s(&p[2], &stav, &[zalozny(&stav, &s.stara)]), "nova002");
}

/// Záložná sada na nič iné než výmenu kľúčov neplatí a staršia výmena sa nedá zopakovať.
#[test]
fn h506_zalozna_sada_len_na_vymenu() {
    let s = sady();
    let p = rad().map(Program::so_zalohou);
    let k = Skrinka::nova(&p);
    let skus = |p: &Program, stav: &str| {
        let mut v = vydanie_s(p, stav, &[zalozny(stav, &s.stara)]);
        k.kontrola(&mut v)
    };
    let (b, dobry) = (p[1].balik(), kanal::stav_zmeny_klucov(&p[1].balik(), &s.nova.verejne));
    // bežné vydanie, dva riadky s kľúčmi, nezmysel namiesto kľúča
    odmietnute(skus(&p[1], &kanal::stav_z_popisu(&b)), "nemení kľúče");
    let riadok = dobry.lines().last().unwrap();
    odmietnute(skus(&p[1], &format!("{dobry}{riadok}\n")), "práve jeden riadok");
    let velke = VerejneKluce { slhdsa: &s.nova.verejne.slhdsa.to_uppercase(), ..s.nova.verejne };
    odmietnute(skus(&p[1], &kanal::stav_zmeny_klucov(&b, &velke)), "SLH-DSA");
    // nastavenia na diaľku, samotné ani pribalené
    let n = kanal::NastaveniaKanala { cas: 5, ..Default::default() };
    odmietnute(skus(&p[1], &kanal::stav_s_nastaveniami(Some(&dobry), &n)), "nie na nastavenia");
    let len_nastavenia = kanal::stav_s_nastaveniami(None, &n);
    odmietnute(skus(&p[1], &len_nastavenia), "nie na nastavenia");
    let podpis = zalozny(&len_nastavenia, &s.stara).1;
    assert!(kanal::nastavenia_zo_stavu(len_nastavenia.as_bytes(), Some(&podpis), &s.stara.verejne).is_err());
    // nová sada so spoločnou polovicou (terajšia, záložná) alebo záložná ako hlavná
    for spolocna in [s.stara.verejne, s.zaloha.verejne] {
        for nove in [
            VerejneKluce { p384: spolocna.p384, ..s.nova.verejne },
            VerejneKluce { slhdsa: spolocna.slhdsa, ..s.nova.verejne },
        ] {
            odmietnute(skus(&p[1], &kanal::stav_zmeny_klucov(&b, &nove)), "spoločný kľúč");
        }
    }
    odmietnute(skus(&p[1], &kanal::stav_zmeny_klucov(&b, &s.zaloha.verejne)), "spoločný kľúč");
    // program v balíku sľúbené kľúče nemá (zostavený bez výmeny)
    let bez = program("omyl001", 2500, &s.stara);
    odmietnute(skus(&bez, &kanal::stav_zmeny_klucov(&bez.balik(), &s.nova.verejne)), "nemá v programe kľúče");
    // podpis záložnou sadou v kontexte bežného vydania
    let bezny = kanal::podpis(&s.zaloha.tajne, dobry.as_bytes(), &[1; 16]).unwrap();
    odmietnute(k.kontrola(&mut vydanie_s(&p[1], &dobry, &[(s.stara.podpis, bezny)])), "✗");
    assert!(!k.karta().exists(), "na karte nesmie byť nič");

    // krabička prešla na novú a potom na tretiu sadu: výmena na novú sa nedá zopakovať
    let treti = program("treti01", 5000, &s.tretia).so_zalohou();
    let mut k = Skrinka::nova(&[p[0], p[1], treti]);
    k.aktualizuj(&mut vydanie_s(&p[1], &dobry, &[zalozny(&dobry, &s.stara)]), "prech01");
    k.aktualizuj(&mut vydanie(&treti, &[&s.nova]), "treti01");
    let mut stare = vydanie_s(&p[1], &dobry, &[zalozny(&dobry, &s.tretia)]);
    assert!(matches!(k.kontrola(&mut stare), Vysledok::Nic(_)));
    assert_eq!(k.start(), "dobra treti01");
}

/// Prázdna záložná sada nič nemení: rovnaký posudok, rovnaké požiadavky a v programe naozaj je prázdna.
#[test]
fn h506_prazdna_zalozna_sada_nic_nemeni() {
    let (s, p) = (sady(), rad());
    let k = Krabicka {
        arch: crate::aktualizacia::arch(),
        verzia: "karta00",
        cas: 1000,
        najvyssi_cas: 0,
        zlyhane: &[],
    };
    let zmena = kanal::stav_zmeny_klucov(&p[1].balik(), &s.nova.verejne);
    let bezny = kanal::stav_z_popisu(&p[1].balik());
    let dobry = kanal::podpis(&s.stara.tajne, bezny.as_bytes(), &[1; 16]).unwrap();
    let (prazdna, hlavna) = (Kluce::len_hlavne(&s.stara.verejne), &s.stara.verejne);
    for (stav, podpis) in [
        (&bezny, Some(dobry.as_str())),
        (&bezny, None),
        (&bezny, Some("nezmysel")),
        (&zmena, Some(zalozny(&zmena, &s.stara).1.as_str())),
        (&zmena, Some(dobry.as_str())),
    ] {
        let r = kanal::posud_s(stav.as_bytes(), podpis, &prazdna, &k);
        assert_eq!(r, kanal::posud(stav.as_bytes(), podpis, hlavna, &k));
        assert!(!matches!(r, Posudok::ZmenaKlucov(..)));
    }
    // ani vyplnená záložná nepridá požiadavku – číta sa stav, jeden podpis a súbory
    for zaloha in [false, true] {
        let skrinka = Skrinka::nova(&[Program { zaloha, ..p[0] }]);
        let mut v = vydanie(&p[1], &[&s.stara]);
        assert_eq!(skrinka.kontrola(&mut v), Vysledok::Pripravena("prech01".into()));
        assert_eq!(v.ziadosti[..2], [kanal::STAV, kanal::PODPIS]);
        assert_eq!(v.ziadosti.len(), 2 + p[1].subory().len());
    }
    assert!(!kanal::ZALOZNY_KLUC.nastavene() && kanal::KLUCE.hlavne == *kanal::VEREJNY_KLUC);
}
