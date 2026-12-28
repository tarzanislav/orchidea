//! **Čo sa vo fronte „Na stiahnutie“ samo neoznačí** (vlastník 28. 12. 2026): jazyky mimo Nastavení, zvukový opis pre
//! nevidiacich a stopy, ktoré divák pri danej stanici dal vynechávať vždy. Označiť sa dajú pri každej relácii ručne.
//!
//! Stopa sa pozná podľa druhu, mena jazyka, úlohy a mena v zdroji ([`znak`]), nie podľa čísla: to sa medzi reláciami
//! mení. Kodek a kanály do znaku nepatria, stanica ich mení tiež.

use crate::pamat::{riadok_textom, riadok_z_textu};
use lyra_stiahnutie::pravidla::normalizuj;
use lyra_stiahnutie::sonda::{SondaStop, StopaZdroja};
use lyra_stiahnutie::{DruhMkv, jazyky};
use std::path::Path;

const SUBOR: &str = "vynechane-stopy.txt";

/// Znak stopy; rovnaké stopy tej istej relácie rozlíši poradie (`#2`).
pub fn znak(s: &SondaStop, id: u64) -> Option<String> {
    let zaklad = |x: &StopaZdroja| {
        let druh = match x.druh? {
            DruhMkv::Zvuk => "zvuk",
            DruhMkv::Titulky => "titulky",
            DruhMkv::Video => return None,
        };
        // „Slovenčina – AAC 2.0 – zvukový opis“, „Slovenčina (SRT)“, „Forced“
        let zaciatok = if x.vynutena { &x.meno_jazyka } else { &x.meno };
        let jazyk = zaciatok.split(['–', '(']).next().map(normalizuj).unwrap_or_default();
        let uloha = match () {
            () if x.pre_nevidiacich => "opis",
            () if x.pre_nepocujucich => "nepocujuci",
            () if x.komentar => "komentar",
            () if x.vynutena => "vynutene",
            () => "",
        };
        Some(format!("{druh}|{jazyk}|{uloha}|{}", normalizuj(x.meno_zdroja.as_deref().unwrap_or(""))))
    };
    let i = s.stopy.iter().position(|x| x.id == id)?;
    let z = zaklad(&s.stopy[i])?;
    let pred = s.stopy[..i].iter().filter(|x| zaklad(x).as_ref() == Some(&z)).count();
    Some(if pred == 0 { z } else { format!("{z}#{}", pred + 1) })
}

/// Stopa, ktorá sa na stanici vynecháva vždy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vynechana {
    /// kľúč stanice v IPTV (`x42`) a jej trvalé označenie, keď ho pozná – to platí aj pre HD a iné verzie stanice
    pub stanica: String,
    pub trvale: Option<String>,
    pub znak: String,
    /// na obrazovku
    pub nazov_stanice: String,
    pub meno: String,
}

impl Vynechana {
    fn plati(&self, stanica: &str, trvale: Option<&str>) -> bool {
        self.stanica == stanica || (self.trvale.is_some() && self.trvale.as_deref() == trvale)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Vynechane(Vec<Vynechana>);

impl Vynechane {
    pub fn nacitaj(pamat: &Path) -> Vynechane {
        let t = std::fs::read_to_string(pamat.join(SUBOR)).unwrap_or_default();
        let v = t.lines().filter(|r| !r.starts_with('#')).filter_map(|r| {
            let [stanica, trvale, znak, nazov_stanice, meno] =
                <[String; 5]>::try_from(riadok_z_textu(r)).ok()?;
            Some(Vynechana {
                stanica,
                trvale: Some(trvale).filter(|t| !t.is_empty()),
                znak,
                nazov_stanice,
                meno,
            })
        });
        Vynechane(v.collect())
    }

    fn uloz(&self, pamat: &Path) -> std::io::Result<()> {
        let mut t = String::from("# ORCHIDEA: stopy, ktoré sa na stanici vynechávajú vždy\n");
        for x in &self.0 {
            t.push_str(&riadok_textom(&[
                x.stanica.clone(),
                x.trvale.clone().unwrap_or_default(),
                x.znak.clone(),
                x.nazov_stanice.clone(),
                x.meno.clone(),
            ]));
            t.push('\n');
        }
        std::fs::create_dir_all(pamat)?;
        let nove = pamat.join(format!("{SUBOR}.nove"));
        std::fs::write(&nove, t)?;
        std::fs::rename(&nove, pamat.join(SUBOR))
    }

    pub fn pridaj(&mut self, pamat: &Path, x: Vynechana) -> std::io::Result<()> {
        self.0.retain(|y| !(y.znak == x.znak && y.plati(&x.stanica, x.trvale.as_deref())));
        self.0.push(x);
        self.uloz(pamat)
    }

    /// Stopa sa na stanici bude opäť označovať sama.
    pub fn odober(
        &mut self,
        pamat: &Path,
        stanica: &str,
        trvale: Option<&str>,
        znak: &str,
    ) -> std::io::Result<()> {
        self.0.retain(|y| !(y.znak == znak && y.plati(stanica, trvale)));
        self.uloz(pamat)
    }

    pub fn vsetky(&self) -> &[Vynechana] {
        &self.0
    }

    /// Znaky vynechaných stôp stanice.
    pub fn stanice(&self, stanica: &str, trvale: Option<&str>) -> Vec<String> {
        self.0.iter().filter(|x| x.plati(stanica, trvale)).map(|x| x.znak.clone()).collect()
    }
}

/// Pravidlá výberu pre jednu položku; použije ich front aj sťahovanie, ktoré začalo skôr, než sa stopy zistili.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Predvyber {
    pub jazyky: Vec<String>,
    pub len_moje_zvuk: bool,
    pub len_moje_titulky: bool,
    /// označovať aj zvukový opis pre nevidiacich
    pub zvukovy_opis: bool,
    pub vynechane: Vec<String>,
}

impl Predvyber {
    /// Označené stopy. Stopa bez určeného jazyka ostáva a zvuk sa nikdy nevypne celý – radšej stopa navyše ako
    /// film bez zvuku.
    pub fn oznacene(&self, s: &SondaStop) -> Vec<u64> {
        let moja = |x: &StopaZdroja| {
            let j = x.jazyk.as_deref().map(|j| j.split('-').next().unwrap_or(j));
            jazyky::neurceny(j) || j.is_some_and(|j| self.jazyky.iter().any(|m| jazyky::rovnaky(m, j)))
        };
        let chcem = |x: &StopaZdroja| {
            let opis = x.pre_nevidiacich && !self.zvukovy_opis;
            !opis && !znak(s, x.id).is_some_and(|z| self.vynechane.contains(&z))
        };
        let zvuky: Vec<&StopaZdroja> =
            s.stopy.iter().filter(|x| x.druh == Some(DruhMkv::Zvuk) && x.zapisatelna).collect();
        // od najprísnejšieho pravidla po žiadne: prvé, po ktorom ostane aspoň jeden zvuk
        let pravidla: [&dyn Fn(&StopaZdroja) -> bool; 3] =
            [&|x| chcem(x) && (!self.len_moje_zvuk || moja(x)), &chcem, &|_| true];
        let pravidlo = pravidla.into_iter().find(|p| zvuky.iter().any(|x| p(x)));
        s.stopy
            .iter()
            .filter(|x| match x.druh {
                Some(DruhMkv::Zvuk) => pravidlo.is_none_or(|p| p(x)),
                Some(DruhMkv::Titulky) => chcem(x) && (!self.len_moje_titulky || moja(x)),
                _ => true,
            })
            .map(|x| x.id)
            .collect()
    }

    /// Výber pre sťahovanie, ktoré začína bez výberu z frontu.
    pub fn vyber(&self, s: &SondaStop) -> lyra_stiahnutie::VyberStop {
        let ano = self.oznacene(s);
        let nie: Vec<u64> = s.stopy.iter().map(|x| x.id).filter(|id| !ano.contains(id)).collect();
        if nie.is_empty() {
            lyra_stiahnutie::VyberStop::Vsetky
        } else {
            lyra_stiahnutie::VyberStop::Okrem(nie)
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Relácia tak, ako ju dá poskytovateľ: dabing, pôvodný zvuk, zvukový opis a titulky.
    fn relacia(opis: &str) -> SondaStop {
        let v = |typ: &str, jazyk: &str, meno: &str, a: &str| {
            format!(
                "#EXT-X-MEDIA:TYPE={typ},GROUP-ID=\"{typ}\",NAME=\"{meno}\",LANGUAGE=\"{jazyk}\",URI=\"{a}\"\n"
            )
        };
        let t = format!(
            "#EXTM3U\n{}{}{}{}#EXT-X-STREAM-INF:BANDWIDTH=5000000,CODECS=\"hvc1.1,mp4a.40.2\",AUDIO=\"AUDIO\",SUBTITLES=\"SUBTITLES\"\nv.m3u8\n",
            v("AUDIO", "sk", "Slovensky", "a"),
            v("AUDIO", "org", "Povodny", "b"),
            opis,
            v("SUBTITLES", "sk", "Slovenske", "t"),
        );
        lyra_stiahnutie::sonda_stop(t.as_bytes(), Some(t.len() as u64)).unwrap()
    }

    const QAD: &str = "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"AUDIO\",NAME=\"Opis\",LANGUAGE=\"qad\",URI=\"c\"\n";

    fn mena(s: &SondaStop, p: &Predvyber) -> Vec<String> {
        let v = p.oznacene(s);
        let zvuk = |x: &&StopaZdroja| x.druh != Some(DruhMkv::Video) && v.contains(&x.id);
        s.stopy.iter().filter(zvuk).map(|x| x.meno.split(" (").next().unwrap().to_string()).collect()
    }

    #[test]
    fn zvukovy_opis_sa_sam_neoznaci() {
        // ten istý opis pod rôznymi menami
        let podla_mena = |m: &str| {
            format!("#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"AUDIO\",NAME=\"{m}\",LANGUAGE=\"cs\",URI=\"c\"\n")
        };
        for opis in [
            QAD.to_string(),
            podla_mena("Čeština - audiopopis"),
            podla_mena("Komentář pro nevidomé"),
            podla_mena("Zvukový popis"),
            podla_mena("CZ AD"),
        ] {
            let s = relacia(&opis);
            let v = mena(&s, &Predvyber::default());
            assert_eq!(v.len(), 3, "{opis}: {v:?}");
            assert!(!v.iter().any(|m| m.contains("opis")), "{v:?}");
            assert_eq!(mena(&s, &Predvyber { zvukovy_opis: true, ..Predvyber::default() }).len(), 4);
        }
        // samotný zvukový opis: film bez zvuku nebude
        let mut s = relacia(QAD);
        s.stopy.retain(|x| x.druh != Some(DruhMkv::Zvuk) || x.pre_nevidiacich);
        assert_eq!(mena(&s, &Predvyber::default()).len(), 2);
    }

    #[test]
    fn vynechana_plati_pre_stanicu_a_prezije_restart() {
        let d = std::env::temp_dir().join(format!("orchidea-vynechane-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let s = relacia(QAD);
        let povodny = s.stopy.iter().find(|x| x.meno.starts_with("Pôvodný")).unwrap();
        let z = znak(&s, povodny.id).unwrap();
        let mut v = Vynechane::default();
        let x = Vynechana {
            stanica: "x42".into(),
            trvale: Some("sk.javor".into()),
            znak: z.clone(),
            nazov_stanice: "Javor".into(),
            meno: "Pôvodný zvuk".into(),
        };
        v.pridaj(&d, x.clone()).unwrap();
        v.pridaj(&d, x).unwrap();
        let v = Vynechane::nacitaj(&d);
        assert_eq!(v.vsetky().len(), 1);
        // iné číslo stopy a iná verzia tej istej stanice
        let mut ina = relacia("");
        for x in &mut ina.stopy {
            x.id += 100;
        }
        let p = |stanica, trvale| Predvyber { vynechane: v.stanice(stanica, trvale), ..Predvyber::default() };
        assert_eq!(mena(&ina, &p("x43", Some("sk.javor"))).len(), 2);
        assert_eq!(mena(&ina, &p("x42", None)).len(), 2);
        assert_eq!(mena(&ina, &p("x44", Some("sk.lipa"))).len(), 3, "inej stanice sa netýka");
        // rovnaké stopy odlíši poradie, vynechá sa len jedna
        let mut dve = relacia("");
        let mut kopia = dve.stopy[1].clone();
        kopia.id = 900;
        dve.stopy.insert(2, kopia);
        let (a, b) = (znak(&dve, dve.stopy[1].id).unwrap(), znak(&dve, 900).unwrap());
        assert_eq!(b, format!("{a}#2"));
        let mut v = v;
        v.odober(&d, "x43", Some("sk.javor"), &z).unwrap();
        assert!(Vynechane::nacitaj(&d).vsetky().is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn len_moje_jazyky() {
        let s = relacia(
            "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"AUDIO\",NAME=\"Anglicky\",LANGUAGE=\"en\",URI=\"c\"\n",
        );
        let p = |zvuk| Predvyber { jazyky: vec!["ces".into()], len_moje_zvuk: zvuk, ..Predvyber::default() };
        assert_eq!(mena(&s, &p(false)).len(), 4);
        let v = mena(&s, &p(true));
        assert_eq!(v.len(), 2, "pôvodný zvuk bez určeného jazyka a titulky: {v:?}");
    }
}
