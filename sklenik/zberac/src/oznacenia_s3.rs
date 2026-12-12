//! **H252 – spoločná pamäť označení S3 (strana zberača)** – protokol v [`sklenik_korene::oznacenia_s3`]. Krabičky
//! s tým istým serverom S3 posielajú výsledky detailov (id položky → TMDB, IMDb; bez adresy servera, len jeho
//! odtlačok) a dostanú výsledky ostatných – žiadna položka sa nepýta dvakrát.
//!
//! - **Súbor len pribúda** (`MERANIA/_krajiny/OZNACENIA-S3.TXT`, CRLF, `fsync`) – píše **len server**; PC zrkadlo ho
//!   dostane synchronizáciou a z neho len odpovedá. Nič sa nemaže ani neprepisuje; riadok sa pridá len pre novú
//!   položku alebo keď prinesie číslo, ktoré pamäť ešte nemala.
//! - Do okna len počty.

use std::collections::HashMap;
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use sklenik_korene::krajiny as kk;
use sklenik_korene::oznacenia_s3 as ko;

/// Pamäť: (kľúč servera, id) → (TMDB, IMDb) a koľko bajtov súboru je prečítaných.
struct Pamat {
    koren: PathBuf,
    zname: HashMap<(String, String), (Option<u64>, Option<String>)>,
    precitane: u64,
}

impl Pamat {
    fn subor(&self) -> PathBuf {
        self.koren.join(kk::PRIECINOK).join(ko::SUBOR)
    }

    /// Dočíta nové celé riadky (kratší súbor = celý znova).
    fn obnov(&mut self) {
        let Ok(mut f) = std::fs::File::open(self.subor()) else { return };
        let Ok(dlzka) = f.metadata().map(|m| m.len()) else { return };
        if dlzka < self.precitane {
            self.zname.clear();
            self.precitane = 0;
        }
        if dlzka == self.precitane || f.seek(std::io::SeekFrom::Start(self.precitane)).is_err() {
            return;
        }
        let mut d = Vec::new();
        if f.take(dlzka - self.precitane).read_to_end(&mut d).is_err() {
            return;
        }
        let Some(koniec) = d.iter().rposition(|&b| b == b'\n') else { return };
        for r in String::from_utf8_lossy(&d[..=koniec]).lines() {
            if let Some((k, o)) = ko::z_riadku_suboru(r) {
                let z = self.zname.entry((k.to_string(), o.id.clone())).or_insert((None, None));
                z.0 = z.0.or(o.tmdb);
                if z.1.is_none() {
                    z.1 = o.imdb;
                }
            }
        }
        self.precitane += koniec as u64 + 1;
    }

    /// Nové alebo doplňujúce výsledky (oproti pamäti) – tie sa pripíšu.
    fn nove<'a>(&self, kluc: &str, v: &'a [ko::OznacenieS3]) -> Vec<&'a ko::OznacenieS3> {
        let mut videne = std::collections::HashSet::new();
        v.iter()
            .filter(|o| videne.insert(o.id.as_str()))
            .filter(|o| match self.zname.get(&(kluc.to_string(), o.id.clone())) {
                None => true,
                Some((t, i)) => (t.is_none() && o.tmdb.is_some()) || (i.is_none() && o.imdb.is_some()),
            })
            .collect()
    }

    fn zapis(&mut self, kluc: &str, v: &[&ko::OznacenieS3], datum: &str) -> std::io::Result<()> {
        if v.is_empty() {
            return Ok(());
        }
        std::fs::create_dir_all(self.koren.join(kk::PRIECINOK))?;
        let mut t = String::new();
        for o in v {
            t += ko::riadok_suboru(kluc, o, datum).trim_end();
            t += "\r\n";
        }
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(self.subor())?;
        f.write_all(t.as_bytes())?;
        f.sync_all()?;
        self.obnov();
        Ok(())
    }
}

static STAV: Mutex<Option<Pamat>> = Mutex::new(None);

/// Počty pre okno.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Pocty {
    pub prijate: usize,
    pub zapisane: usize,
    pub poslane: usize,
}

impl Pocty {
    pub fn popis(&self) -> String {
        format!("prijaté {}, nové {}, poslané {}", self.prijate, self.zapisane, self.poslane)
    }
}

/// **Odpoveď krabičke** (`ziadost=oznacenia-s3`): nové výsledky pripíše (len `server`), vráti riadky kľúča od `od`.
pub fn odpoved_krabicke(koren: &Path, obsah: &[u8], server: bool) -> Result<(Vec<u8>, Pocty), String> {
    let z = ko::ziadost_z_bajtov(obsah).map_err(str::to_string)?;
    let mut g = STAV.lock().unwrap_or_else(|e| e.into_inner());
    if g.as_ref().is_none_or(|p| p.koren != koren) {
        *g = Some(Pamat { koren: koren.to_path_buf(), zname: HashMap::new(), precitane: 0 });
    }
    let p = g.as_mut().expect("pamäť práve vznikla");
    p.obnov();
    let mut pocty = Pocty { prijate: z.nove.len(), ..Pocty::default() };
    if server {
        let nove = p.nove(&z.kluc, &z.nove);
        pocty.zapisane = nove.len();
        p.zapis(&z.kluc, &nove, &kk::datum(kk::dnes())).map_err(|e| format!("zápis pamäte označení: {e}"))?;
    }
    let mut obsah_suboru = Vec::new();
    if let Ok(f) = std::fs::File::open(p.subor()) {
        let _ = f.take(p.precitane).read_to_end(&mut obsah_suboru);
    }
    drop(g);
    let (dalej, v) = ko::odpoved_zo_suboru(&obsah_suboru, &z.kluc, z.od);
    pocty.poslane = v.len();
    Ok((ko::odpoved_do_bajtov(dalej, &v), pocty))
}

#[cfg(test)]
mod skusky {
    use super::*;
    use sklenik_korene::krajiny::Druh;

    #[cfg_attr(target_family = "wasm", ignore = "WASI v CI nemá dočasný priečinok (temp_dir)")]
    #[test]
    fn h252_dve_krabicky_si_delia_vysledky() {
        let koren = std::env::temp_dir().join(format!("h252-oznacenia-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&koren);
        let kluc = ko::kluc_servera("https://s3.doma");
        let o = |id: &str, t: Option<u64>| ko::OznacenieS3 {
            id: id.into(),
            druh: Druh::Film,
            tmdb: t,
            imdb: None,
        };
        // krabička A pošle dva výsledky
        let za = ko::Ziadost { kluc: kluc.clone(), od: 0, nove: vec![o("a", Some(1)), o("b", None)] };
        let (d, p) = odpoved_krabicke(&koren, &ko::ziadost_do_bajtov(&za), true).unwrap();
        assert_eq!((p.zapisane, p.poslane), (2, 2));
        let (od_a, _) = ko::odpoved_z_bajtov(&d).unwrap();
        // krabička B: pošle „b“ znova s číslom a „c“ – „b“ doplní, dostane všetko
        let zb = ko::Ziadost {
            kluc: kluc.clone(),
            od: 0,
            nove: vec![o("b", Some(2)), o("c", None), o("a", Some(1))],
        };
        let (d, p) = odpoved_krabicke(&koren, &ko::ziadost_do_bajtov(&zb), true).unwrap();
        assert_eq!(p.zapisane, 2, "a je známe, b doplnené, c nové");
        let (_, v) = ko::odpoved_z_bajtov(&d).unwrap();
        assert_eq!(v.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["a", "b", "b", "c"]);
        // A pokračuje od svojho posunu – len nové
        let (_, v) = ko::odpoved_z_bajtov(
            &odpoved_krabicke(
                &koren,
                &ko::ziadost_do_bajtov(&ko::Ziadost { kluc: kluc.clone(), od: od_a, nove: vec![] }),
                true,
            )
            .unwrap()
            .0,
        )
        .unwrap();
        assert_eq!(v.len(), 2);
        // PC zrkadlo (nie server) nepíše
        let zc = ko::Ziadost { kluc, od: 0, nove: vec![o("d", Some(4))] };
        assert_eq!(odpoved_krabicke(&koren, &ko::ziadost_do_bajtov(&zc), false).unwrap().1.zapisane, 0);
        let t = std::fs::read_to_string(koren.join(kk::PRIECINOK).join(ko::SUBOR)).unwrap();
        assert_eq!(t.lines().count(), 4);
        assert!(!t.contains("|d|"));
        let _ = std::fs::remove_dir_all(&koren);
    }
}
