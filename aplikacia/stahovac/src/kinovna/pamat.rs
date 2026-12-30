//! **Uložené odpovede servera Kinovny** (podrobnosti titulu, série a diely, prehľad): čo si človek raz otvoril, sa
//! nabudúce ukáže z disku. Adresy obrázkov sú bez podpisu ([`bez_podpisu`]), adresa servera ani tokeny v nich nie sú.

use crate::pracovnik::uprac_subory;
use lyra_s3::tituly::bez_podpisu;
use orchidea_media::json::{self, Json};
use std::path::{Path, PathBuf};

pub const PRIECINOK: &str = "kinovna";
/// Pri strope odídu najstaršie.
const NAJVIAC_BAJTOV: u64 = 40 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Druh {
    Podrobnosti,
    /// série seriálu alebo diely série
    Deti,
    Prehlad,
}

#[derive(Debug)]
pub struct Pamat {
    priecinok: PathBuf,
}

impl Pamat {
    pub fn nova(pamat: &Path) -> Pamat {
        let p = Pamat { priecinok: pamat.join(PRIECINOK) };
        uprac_subory(&p.priecinok, NAJVIAC_BAJTOV);
        p
    }

    fn subor(&self, d: Druh, id: &str) -> PathBuf {
        let znak = match d {
            Druh::Podrobnosti => 'p',
            Druh::Deti => 'd',
            Druh::Prehlad => 'h',
        };
        self.priecinok.join(format!("{znak}{:016x}.json", lyra_stiahnutie::plan::fnv1a(id.as_bytes())))
    }

    /// Kedy sa uložila (UTC s) a odpoveď.
    pub fn nacitaj(&self, d: Druh, id: &str) -> Option<(i64, Json)> {
        let b = std::fs::read(self.subor(d, id)).ok()?;
        let j = json::rozober(&b).ok()?;
        if j.kluc("id")?.text()? != id {
            return None;
        }
        Some((j.kluc("kedy")?.cele_so_znamienkom()?, j.kluc("telo")?.clone()))
    }

    pub fn uloz(&self, d: Druh, id: &str, kedy: i64, telo: &Json) {
        let j = Json::Objekt(vec![
            ("id".into(), id.into()),
            ("kedy".into(), kedy.into()),
            ("telo".into(), bez_podpisov(telo)),
        ]);
        // bez miesta na disku sa odpoveď nabudúce vypýta znova
        let _ = std::fs::create_dir_all(&self.priecinok);
        let _ = crate::pamat::vymen(&self.subor(d, id), &j.zapis());
    }

    pub fn zabudni(&self, d: Druh, id: &str) {
        let _ = std::fs::remove_file(self.subor(d, id));
    }

    pub fn vymaz(&self) {
        let _ = std::fs::remove_dir_all(&self.priecinok);
    }
}

/// Odpoveď, v ktorej relatívne adresy nemajú podpis ani účet a úplné adresy chýbajú.
fn bez_podpisov(j: &Json) -> Json {
    match j {
        Json::Objekt(o) => Json::Objekt(o.iter().map(|(k, v)| (k.clone(), bez_podpisov(v))).collect()),
        Json::Pole(p) => Json::Pole(p.iter().map(bez_podpisov).collect()),
        Json::Text(t) if t.starts_with('/') => bez_podpisu(t).map_or(Json::Null, Json::Text),
        Json::Text(t) if t.starts_with("http://") || t.starts_with("https://") => Json::Null,
        _ => j.clone(),
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn ulozena_odpoved_bez_podpisu() {
        let d = std::env::temp_dir().join(format!("orchidea-kinovna-pamat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let p = Pamat::nova(&d);
        let telo = json::rozober(
            br#"{"id":"a/b","images":{"poster":"/api/v1/images/p?uid=u&sig=tajne"},"x":"https://server.example/y","n":[1,"/a"]}"#,
        )
        .unwrap();
        p.uloz(Druh::Deti, "a/b", 7, &telo);
        let (kedy, j) = p.nacitaj(Druh::Deti, "a/b").unwrap();
        assert_eq!(kedy, 7);
        assert_eq!(j.zapis(), r#"{"id":"a/b","images":{"poster":"/api/v1/images/p"},"x":null,"n":[1,"/a"]}"#);
        assert!(p.nacitaj(Druh::Podrobnosti, "a/b").is_none() && p.nacitaj(Druh::Deti, "a").is_none());
        p.vymaz();
        assert!(!p.priecinok.exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
