//! **H212 (11. 12. 2026) – verejné tematické zoznamy na zberači** (krok 1: výťah z krabičky vlastníka – balík
//! a formát v [`sklenik_korene::verejne`]). Krabička vlastníka (prepínač `vytah_verejnych_zoznamov=ano`) raz za deň
//! pošle žiadosťou `verejne-zoznamy` balík súborov; zberač, ktorý krabičkám práve odpovedá (server, alebo PC, keď
//! server nebeží), ich zapíše do `MERANIA\_verejne-zoznamy\<MENO>.TXT`:
//!
//! - **nový súbor pridá, zmenený prepíše** (dočasný `….TXT.tmp` – synchronizácia ho vynechá – a premenovanie:
//!   výpadok nechá predošlý celý), súbor s rovnakým **telom** (riadky titulov bez hlavičky s dátumom) nechá tak –
//!   dátum v hlavičke potom ukazuje posledný výťah so zmenou. **Nič sa nemaže** (zoznam, ktorý vo výťahu chýba,
//!   ostane ako bol).
//! - **Synchronizácia s PC** ([`crate::synchronizacia`]): súbory sa prepisujú, nielen rastú – preto ich server dáva
//!   len zberaču na PC, ktorý to vie (pole `prepisovane=1` v žiadosti o zoznam), s odtlačkom celého súboru; PC si
//!   zmenený súbor stiahne celý a nahradí ním svoj (nikdy opačne). Starý PC ich nevidí – žiadne kópie
//!   `.zo-servera` ani riadky každú minútu (H167 K1).
//! - **Súkromie:** do okna a denníka zberača len počty – nikdy mená zoznamov ani názvy titulov.

use std::io::Write;
use std::path::Path;

use sklenik_korene::verejne as kv;

/// Výsledok prijatia balíka – len počty.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Prijate {
    pub suborov: usize,
    /// nové alebo prepísané (iné telo)
    pub zmenenych: usize,
    pub titulov: usize,
    pub bez_id: usize,
}

impl Prijate {
    /// Odpoveď krabičke (bajty za značkou `+`).
    pub fn odpoved(&self) -> String {
        format!(
            "ok suborov={} zmenenych={} titulov={} bez_id={}",
            self.suborov, self.zmenenych, self.titulov, self.bez_id
        )
    }

    /// Riadok do okna bez mien: „súborov 3 (zmenených 1), titulov 120, bez id 4“.
    pub fn popis(&self) -> String {
        format!(
            "súborov {} (zmenených {}), titulov {}, bez id {}",
            self.suborov, self.zmenenych, self.titulov, self.bez_id
        )
    }
}

/// Zapíše súbor atomicky: dočasný `<cesta>.tmp` s `fsync`, potom premenovanie (prepíše predošlý).
fn zapis_atomicky(cesta: &Path, d: &[u8]) -> std::io::Result<()> {
    let mut docasna = cesta.as_os_str().to_owned();
    docasna.push(".tmp");
    let docasna = std::path::PathBuf::from(docasna);
    let r = std::fs::File::create(&docasna).and_then(|mut f| {
        f.write_all(d)?;
        f.sync_all()
    });
    if let Err(e) = r.and_then(|_| std::fs::rename(&docasna, cesta)) {
        let _ = std::fs::remove_file(&docasna);
        return Err(e);
    }
    Ok(())
}

/// **Prijme balík** od krabičky: overí ho ([`kv::Balik::z_bajtov`]) a súbory zapíše do `koren/_verejne-zoznamy/`
/// – nový pridá, iné telo prepíše, rovnaké telo nechá. Chyba = text bez mien.
pub fn prijmi(koren: &Path, obsah: &[u8]) -> Result<Prijate, String> {
    let b = kv::Balik::z_bajtov(obsah).map_err(str::to_string)?;
    let d = koren.join(kv::PRIECINOK);
    std::fs::create_dir_all(&d)
        .map_err(|e| format!("priečinok {} sa nedá vytvoriť ({:?})", kv::PRIECINOK, e.kind()))?;
    let mut p = Prijate::default();
    for s in &b.subory {
        p.suborov += 1;
        p.titulov += kv::titulov(&s.text);
        p.bez_id += kv::bez_id(&s.text);
        let cesta = d.join(format!("{}{}", s.meno, kv::PRIPONA));
        let rovnake = std::fs::read(&cesta)
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
            .is_some_and(|t| kv::telo(&t) == kv::telo(&s.text));
        if rovnake {
            continue;
        }
        zapis_atomicky(&cesta, s.text.as_bytes())
            .map_err(|e| format!("súbor zoznamu sa nedá zapísať ({:?})", e.kind()))?;
        p.zmenenych += 1;
    }
    Ok(p)
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn docasny(meno: &str) -> std::path::PathBuf {
        let n =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let d = std::env::temp_dir().join(format!("orchidea-zberac-verejne-{meno}-{n}"));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn text(den: u32, riadky: &[&str]) -> String {
        let mut t = format!(
            "# Zima – odporúčania ORCHIDEA (výťah {den}. 12. 2026, titulov {}, bez id 0)\r\n",
            riadky.len()
        );
        for r in riadky {
            t += r;
            t += "\r\n";
        }
        t
    }

    /// Nový súbor sa pridá, rovnaké telo s iným dátumom sa neprepíše, iné telo sa prepíše; iné súbory v priečinku
    /// ostanú (nič sa nemaže); zlý balík sa odmietne bez zápisu.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI v CI nemá dočasný priečinok (temp_dir)")]
    fn h212_prijmi_prida_prepise_nic_nemaze() {
        let k = docasny("prijmi");
        let d = k.join(kv::PRIECINOK);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("STARY.TXT"), "# starý zoznam\r\n").unwrap();
        let f = "film | tmdb:771 | imdb:tt0099785 | Sám doma | 1990";
        let s = "serial | tmdb:- | imdb:- | Vymyslený seriál | -";
        let balik = |den, riadky: &[&str]| {
            kv::Balik { subory: vec![kv::Subor { meno: "ZIMA".into(), text: text(den, riadky) }] }.do_bajtov()
        };
        let p = prijmi(&k, &balik(11, &[f, s])).unwrap();
        assert_eq!(p, Prijate { suborov: 1, zmenenych: 1, titulov: 2, bez_id: 1 });
        assert_eq!(p.odpoved(), "ok suborov=1 zmenenych=1 titulov=2 bez_id=1");
        assert_eq!(std::fs::read_to_string(d.join("ZIMA.TXT")).unwrap(), text(11, &[f, s]));
        // ďalší deň to isté telo – súbor ostane (dátum 11.)
        assert_eq!(prijmi(&k, &balik(12, &[f, s])).unwrap().zmenenych, 0);
        assert_eq!(std::fs::read_to_string(d.join("ZIMA.TXT")).unwrap(), text(11, &[f, s]));
        // zmena – prepíše
        assert_eq!(prijmi(&k, &balik(13, &[f])).unwrap().zmenenych, 1);
        assert_eq!(std::fs::read_to_string(d.join("ZIMA.TXT")).unwrap(), text(13, &[f]));
        assert!(d.join("STARY.TXT").exists(), "nič sa nemaže");
        assert!(!d.join("ZIMA.TXT.tmp").exists());
        assert_eq!(prijmi(&k, b"OVZ1\x00\x03../\x00\x00\x00\x00"), Err("neplatné meno súboru".into()));
        assert!(!p.popis().contains("ZIMA"));
        let _ = std::fs::remove_dir_all(&k);
    }
}
