//! Spoločný čítač skúšobných vektorov **Wycheproof (C2SP)** – úloha A12-W, 4. 12. 2026.
//!
//! Používajú ho skúšky troch balíkov (súbory zahrnie každá skúška sama cez `include_str!` – bez prístupu k súborom,
//! aby skúšky bežali rovnako aj vo WASI): `kryptografia/tests/wycheproof.rs`, `siet/tests/wycheproof.rs`
//! a `sklenik/korene/tests/wycheproof.rs`. JSON číta vlastný `orchidea_media::json` (RFC 8259).
//!
//! Pravidlo vyhodnotenia: `valid` musí prejsť, `invalid` musí zlyhať, `acceptable` rozhoduje skúška pre každý
//! príznak zvlášť a výsledok musí byť vždy rovnaký (rozhodnutie je zapísané pri skúške). Nesúlad sa nezahodí:
//! všetky nesúlady jedného súboru sa vypíšu spolu a skúška zlyhá. Vektor, ktorý naše rozhranie nevie ani
//! vyjadriť (napr. IV inej dĺžky ako 96 bitov), sa preskočí s dôvodom a počtom.

#![allow(dead_code)]

use orchidea_media::json;
pub use orchidea_media::json::Json;

/// Výsledok, ktorý vektor očakáva (pole `result`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ocakavane {
    Platny,
    Neplatny,
    Prijatelny,
}

/// Jeden vektor spolu so svojou skupinou (kľúč, parametre).
#[derive(Debug)]
pub struct Vektor<'a> {
    pub skupina: &'a Json,
    pub test: &'a Json,
    pub id: u64,
    pub ocakavane: Ocakavane,
    pub priznaky: Vec<String>,
}

impl Vektor<'_> {
    /// Bajty z poľa vektora v šestnástkovom zápise.
    pub fn hex(&self, pole: &str) -> Vec<u8> {
        hex(&text(self.test, pole))
    }

    /// Celé číslo z poľa vektora.
    pub fn cislo(&self, pole: &str) -> u64 {
        self.test
            .kluc(pole)
            .and_then(Json::cele)
            .unwrap_or_else(|| panic!("tcId {}: chýba číslo {pole}", self.id))
    }

    pub fn ma_priznak(&self, p: &str) -> bool {
        self.priznaky.iter().any(|x| x == p)
    }

    /// Krátky opis do hlásenia o nesúlade.
    pub fn popis(&self) -> String {
        let komentar = self.test.kluc("comment").and_then(Json::text).unwrap_or_default();
        format!("tcId {} ({:?}, {:?}, „{komentar}“)", self.id, self.ocakavane, self.priznaky)
    }
}

/// Text z poľa objektu (pole musí byť).
pub fn text(o: &Json, pole: &str) -> String {
    o.kluc(pole).and_then(Json::text).unwrap_or_else(|| panic!("chýba pole {pole}"))
}

/// Celé číslo z poľa objektu (pole musí byť).
pub fn cislo(o: &Json, pole: &str) -> u64 {
    o.kluc(pole).and_then(Json::cele).unwrap_or_else(|| panic!("chýba číslo {pole}"))
}

/// Prísny prevod šestnástkového zápisu na bajty (dáta sú overené – zlý znak je chyba čítača, nie vektora).
pub fn hex(t: &str) -> Vec<u8> {
    assert!(t.len().is_multiple_of(2), "nepárny počet šestnástkových číslic");
    let cislica = |c: u8| match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        b'A'..=b'F' => c - b'A' + 10,
        _ => panic!("neplatná šestnástková číslica {c:#x}"),
    };
    t.as_bytes().chunks(2).map(|d| (cislica(d[0]) << 4) | cislica(d[1])).collect()
}

/// Celé nezáporné číslo BigInt Wycheproof (dvojkový doplnok, veľký endian) ako bajty bez úvodných núl.
pub fn kladne_cislo(t: &str) -> Vec<u8> {
    let b = hex(t);
    assert!(b.first().is_none_or(|&x| x < 0x80), "záporné číslo");
    let prve = b.iter().position(|&x| x != 0).unwrap_or(b.len());
    b[prve..].to_vec()
}

/// Načítaný súbor vektorov.
#[derive(Debug)]
pub struct Subor {
    pub meno: &'static str,
    koren: Json,
}

impl Subor {
    /// Rozloží súbor a overí hlavičku: algoritmus, schéma a počet vektorov (`numberOfTests` = súčet v skupinách).
    pub fn nacitaj(meno: &'static str, obsah: &str, algoritmus: &str, schema: &str) -> Subor {
        let koren = json::rozober(obsah.as_bytes()).unwrap_or_else(|e| panic!("{meno}: JSON: {e:?}"));
        assert_eq!(text(&koren, "algorithm"), algoritmus, "{meno}: algoritmus");
        assert_eq!(text(&koren, "schema"), schema, "{meno}: schéma");
        let s = Subor { meno, koren };
        assert_eq!(cislo(&s.koren, "numberOfTests") as usize, s.vektory().len(), "{meno}: počet vektorov");
        s
    }

    pub fn skupiny(&self) -> Vec<&Json> {
        self.koren.kluc("testGroups").map(Json::prvky).unwrap_or_default()
    }

    /// Všetky vektory v poradí súboru.
    pub fn vektory(&self) -> Vec<Vektor<'_>> {
        self.po_skupinach().into_iter().flat_map(|(_, v)| v).collect()
    }

    /// Vektory po skupinách – spoločný kľúč skupiny sa pripraví raz.
    pub fn po_skupinach(&self) -> Vec<(&Json, Vec<Vektor<'_>>)> {
        let mut vysledok = Vec::new();
        for skupina in self.skupiny() {
            let mut v = Vec::new();
            for test in skupina.kluc("tests").map(Json::prvky).unwrap_or_default() {
                let id = cislo(test, "tcId");
                let ocakavane = match text(test, "result").as_str() {
                    "valid" => Ocakavane::Platny,
                    "invalid" => Ocakavane::Neplatny,
                    "acceptable" => Ocakavane::Prijatelny,
                    iny => panic!("{}: tcId {id}: neznámy výsledok {iny}", self.meno),
                };
                let priznaky = test
                    .kluc("flags")
                    .map(Json::prvky)
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(Json::text)
                    .collect();
                v.push(Vektor { skupina, test, id, ocakavane, priznaky });
            }
            vysledok.push((skupina, v));
        }
        vysledok
    }
}

/// Počty vyhodnotených vektorov jedného súboru a zoznam nesúladov.
#[derive(Debug)]
pub struct Pocty {
    meno: &'static str,
    /// [platné, neplatné, prijateľné] – (zhoda, spolu)
    vysledky: [(usize, usize); 3],
    preskocene: Vec<(String, usize)>,
    nesulady: Vec<String>,
}

impl Pocty {
    pub fn novy(s: &Subor) -> Pocty {
        Pocty { meno: s.meno, vysledky: [(0, 0); 3], preskocene: Vec::new(), nesulady: Vec::new() }
    }

    fn index(o: Ocakavane) -> usize {
        match o {
            Ocakavane::Platny => 0,
            Ocakavane::Neplatny => 1,
            Ocakavane::Prijatelny => 2,
        }
    }

    /// Vyhodnotí vektor: `prijate` = naše rozhranie vstup prijalo a výsledok sedí s očakávaným výstupom.
    /// `valid` musí byť prijatý, `invalid` odmietnutý, `acceptable` podľa rozhodnutia skúšky (`prijatelny_prijat`).
    pub fn vyhodnot(&mut self, v: &Vektor, prijate: bool, prijatelny_prijat: bool, podrobnosti: &str) {
        let ocakavane_prijatie = match v.ocakavane {
            Ocakavane::Platny => true,
            Ocakavane::Neplatny => false,
            Ocakavane::Prijatelny => prijatelny_prijat,
        };
        self.zhoda(v, prijate == ocakavane_prijatie, podrobnosti);
    }

    /// Zapíše vektor so zhodou alebo nesúladom (pre skúšky, ktoré porovnávajú viac vecí naraz).
    pub fn zhoda(&mut self, v: &Vektor, zhoda: bool, podrobnosti: &str) {
        let i = Pocty::index(v.ocakavane);
        self.vysledky[i].1 += 1;
        if zhoda {
            self.vysledky[i].0 += 1;
        } else {
            self.nesulady.push(format!("{}: {} – {podrobnosti}", self.meno, v.popis()));
        }
    }

    /// Vektor sa nedá vyjadriť naším rozhraním (dôvod sa započíta).
    pub fn preskoc(&mut self, dovod: &str) {
        match self.preskocene.iter_mut().find(|(d, _)| d == dovod) {
            Some((_, n)) => *n += 1,
            None => self.preskocene.push((dovod.to_string(), 1)),
        }
    }

    /// Vypíše riadok s počtami (`WYCHEPROOF …`) a zlyhá pri nesúlade alebo pri nezapočítanom vektore.
    pub fn hotovo(self, s: &Subor) {
        let [p, n, a] = self.vysledky;
        let preskocene: usize = self.preskocene.iter().map(|(_, n)| n).sum();
        let dovody: Vec<String> = self.preskocene.iter().map(|(d, n)| format!("{n}× {d}")).collect();
        println!(
            "WYCHEPROOF {}: platné {}/{}, neplatné {}/{}, prijateľné {}/{}, preskočené {}{}",
            self.meno,
            p.0,
            p.1,
            n.0,
            n.1,
            a.0,
            a.1,
            preskocene,
            if dovody.is_empty() { String::new() } else { format!(" ({})", dovody.join("; ")) }
        );
        assert!(self.nesulady.is_empty(), "{} nesúladov:\n{}", self.nesulady.len(), self.nesulady.join("\n"));
        assert_eq!(
            p.1 + n.1 + a.1 + preskocene,
            s.vektory().len(),
            "{}: každý vektor sa musí započítať",
            self.meno
        );
    }
}
