//! **Čo program vie o súboroch s hudbou** a ako si to pamätá: súbor `hudba.txt` v priečinku `pamat`, riadok na
//! súbor. Je tam všetko, čo sa prečítalo, preto ďalšie spustenie otvára len súbory, ktorým sa zmenila veľkosť
//! alebo čas. Súbor, ktorý zmizol, sa pamätá ešte [`PAMATAT_S`]: keď sa vráti alebo sa len presunul, dostane späť
//! svoje číslo, a s ním aj miesto v obľúbených a v zoznamoch.

use crate::pamat::{bez_uniku, unik, vymen};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const SUBOR: &str = "hudba.txt";
/// Zmena tvaru riadkov alebo toho, čo sa zo súborov číta: všetko sa prečíta znova, čísla skladieb ostanú.
const VERZIA: u32 = 1;
/// Zvýšiť, keď `orchidea-media` pribudne formát: znova sa skúsia súbory, ktoré sa predtým prečítať nedali.
pub const VERZIA_FORMATOV: u32 = 1;
/// Ako dlho sa pamätá súbor, ktorý v priečinku už nie je (90 dní).
pub const PAMATAT_S: i64 = 90 * 86_400;

/// Čo sa o skladbe prečítalo zo súboru. Prázdny text a nula = súbor to nehovorí.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Udaje {
    pub nazov: String,
    pub interpret: String,
    pub album: String,
    pub interpret_albumu: String,
    /// oddelené znakom `;`
    pub zanre: String,
    pub rok: u16,
    pub disk: u16,
    pub cislo: u16,
    /// súbor je označený ako výberovka rôznych interpretov
    pub vyberovka: bool,
    pub trvanie_ms: u32,
    /// „FLAC 24/96“, „MP3 320“
    pub kvalita: String,
    /// obrázok je priamo v súbore
    pub obal: bool,
    /// ReplayGain v stotinách dB (skladba, album) a vrcholy v tisícinách; pre vyrovnanie hlasitosti
    pub zosilnenie: [Option<i32>; 4],
}

/// Jeden súbor v priečinku s hudbou.
#[derive(Debug, Clone, PartialEq)]
pub struct Zaznam {
    /// číslo skladby; nemení sa ani po úprave značiek, ani po presunutí
    pub id: u64,
    /// od koreňa priečinka, časti oddelené `/`
    pub cesta: String,
    pub velkost: u64,
    /// čas poslednej zmeny v ms
    pub cas: i64,
    /// kedy pribudol (UTC s)
    pub pridane: i64,
    /// kedy ho program v priečinku nenašiel (UTC s)
    pub chyba_od: Option<i64>,
    /// `None` = súbor sa nedá prečítať
    pub udaje: Option<Udaje>,
}

/// Obrázok obalu položený v priečinku vedľa skladieb.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObrazokPriecinka {
    /// od koreňa, s menom súboru
    pub cesta: String,
    pub velkost: u64,
    pub cas: i64,
}

/// Priečinok, ktorý človek vybral.
#[derive(Debug, Clone, PartialEq)]
pub struct Koren {
    pub cesta: PathBuf,
    pub zaznamy: Vec<Arc<Zaznam>>,
    /// podľa priečinka, v ktorom obrázok je
    pub obrazky: HashMap<String, ObrazokPriecinka>,
    /// priečinok teraz nie je (odpojený disk); záznamy ostávajú, len sa neukazujú
    pub nedostupny: bool,
}

impl Koren {
    pub fn novy(cesta: PathBuf) -> Koren {
        Koren { cesta, zaznamy: Vec::new(), obrazky: HashMap::new(), nedostupny: false }
    }
}

fn cislo<T: std::str::FromStr + Default>(t: Option<&str>) -> T {
    t.and_then(|t| t.parse().ok()).unwrap_or_default()
}

fn zapis_zaznam(t: &mut String, z: &Zaznam) {
    // zápis do reťazca nezlyhá
    let _ = write!(t, "S\t{:x}\t{}\t{}\t{}\t", z.id, z.velkost, z.cas, z.pridane);
    let _ = write!(t, "{}\t{}", z.chyba_od.map(|c| c.to_string()).unwrap_or_default(), unik(&z.cesta));
    if let Some(u) = &z.udaje {
        let _ = write!(t, "\t{}\t{}\t{}\t{}\t", u.rok, u.disk, u.cislo, u.trvanie_ms);
        let _ = write!(t, "{}\t", u8::from(u.vyberovka) | u8::from(u.obal) << 1);
        for (i, x) in u.zosilnenie.iter().enumerate() {
            let _ =
                write!(t, "{}{}", if i > 0 { "," } else { "" }, x.map(|x| x.to_string()).unwrap_or_default());
        }
        for x in [&u.kvalita, &u.nazov, &u.interpret, &u.album, &u.interpret_albumu, &u.zanre] {
            t.push('\t');
            t.push_str(&unik(x));
        }
    }
    t.push('\n');
}

fn citaj_zaznam(r: &str) -> Option<Zaznam> {
    let mut p = r.split('\t');
    let id = u64::from_str_radix(p.next()?, 16).ok()?;
    let (velkost, cas, pridane) = (cislo(p.next()), cislo(p.next()), cislo(p.next()));
    let chyba_od = p.next()?.parse().ok();
    let cesta = bez_uniku(p.next()?);
    let udaje = p.next().map(|rok| {
        let (rok, disk, c, trvanie_ms) =
            (cislo(Some(rok)), cislo(p.next()), cislo(p.next()), cislo(p.next()));
        let priznaky: u8 = cislo(p.next());
        let mut zosilnenie = [None; 4];
        for (z, t) in zosilnenie.iter_mut().zip(p.next().unwrap_or_default().split(',')) {
            *z = t.parse().ok();
        }
        let mut text = || p.next().map(bez_uniku).unwrap_or_default();
        Udaje {
            rok,
            disk,
            cislo: c,
            trvanie_ms,
            vyberovka: priznaky & 1 != 0,
            obal: priznaky & 2 != 0,
            zosilnenie,
            kvalita: text(),
            nazov: text(),
            interpret: text(),
            album: text(),
            interpret_albumu: text(),
            zanre: text(),
        }
    });
    Some(Zaznam { id, cesta, velkost, cas, pridane, chyba_od, udaje })
}

/// Text súboru. Priečinok `K` platí pre všetky riadky až po ďalší.
pub fn text(korene: &[Koren]) -> String {
    let pocet: usize = korene.iter().map(|k| k.zaznamy.len()).sum();
    let mut t = String::with_capacity(200 * pocet + 200);
    let _ = writeln!(t, "ORCHIDEA-HUDBA {VERZIA} {VERZIA_FORMATOV}");
    for k in korene {
        let _ = writeln!(t, "K\t{}", unik(&k.cesta.to_string_lossy()));
        for (p, o) in &k.obrazky {
            let _ = writeln!(t, "O\t{}\t{}\t{}\t{}", unik(p), unik(&o.cesta), o.velkost, o.cas);
        }
        for z in &k.zaznamy {
            zapis_zaznam(&mut t, z);
        }
    }
    t
}

/// Z textu; poškodený riadok sa preskočí. Po zmene verzie sa zmaže čas súboru, takže sa všetko prečíta znova.
pub fn z_textu(t: &str) -> Vec<Koren> {
    let mut riadky = t.lines();
    let hlavicka: Vec<&str> = riadky.next().unwrap_or_default().split(' ').collect();
    let [meno, verzia, formaty] = hlavicka[..] else { return Vec::new() };
    if meno != "ORCHIDEA-HUDBA" {
        return Vec::new();
    }
    let (stara, stare_formaty) = (verzia.parse() != Ok(VERZIA), formaty.parse() != Ok(VERZIA_FORMATOV));
    let mut korene: Vec<Koren> = Vec::new();
    for r in riadky {
        let Some((druh, zvysok)) = r.split_once('\t') else { continue };
        if druh == "K" {
            korene.push(Koren::novy(PathBuf::from(bez_uniku(zvysok))));
            continue;
        }
        let Some(k) = korene.last_mut() else { continue };
        match druh {
            "S" => {
                if let Some(mut z) = citaj_zaznam(zvysok) {
                    if stara || stare_formaty && z.udaje.is_none() {
                        z.cas = 0;
                    }
                    k.zaznamy.push(Arc::new(z));
                }
            }
            "O" => {
                let p: Vec<&str> = zvysok.split('\t').collect();
                if let [priecinok, cesta, velkost, cas] = p[..] {
                    let o = ObrazokPriecinka {
                        cesta: bez_uniku(cesta),
                        velkost: cislo(Some(velkost)),
                        cas: cislo(Some(cas)),
                    };
                    k.obrazky.insert(bez_uniku(priecinok), o);
                }
            }
            _ => {}
        }
    }
    korene
}

pub fn nacitaj(pamat: &Path) -> Vec<Koren> {
    std::fs::read_to_string(pamat.join(SUBOR)).map(|t| z_textu(&t)).unwrap_or_default()
}

pub fn uloz(pamat: &Path, korene: &[Koren]) -> io::Result<()> {
    std::fs::create_dir_all(pamat)?;
    vymen(&pamat.join(SUBOR), &text(korene))
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn zaznam(id: u64, cesta: &str, udaje: Option<Udaje>) -> Arc<Zaznam> {
        Arc::new(Zaznam {
            id,
            cesta: cesta.into(),
            velkost: 9,
            cas: 1234,
            pridane: 77,
            chyba_od: None,
            udaje,
        })
    }

    #[test]
    fn tam_a_spat() {
        let u = Udaje {
            nazov: "Most\tcez\\rieku".into(),
            interpret: "Trio Lampáš".into(),
            zanre: "Jazz;Blues".into(),
            rok: 2023,
            cislo: 3,
            trvanie_ms: 214_000,
            vyberovka: true,
            obal: true,
            kvalita: "FLAC 24/96".into(),
            zosilnenie: [Some(-620), None, Some(988), None],
            ..Udaje::default()
        };
        let mut k = Koren::novy(PathBuf::from("D:\\Hudba"));
        k.zaznamy = vec![zaznam(0xabc, "a/b\tc.flac", Some(u)), zaznam(2, "zly.mp3", None)];
        let o = ObrazokPriecinka { cesta: "a/cover.jpg".into(), velkost: 5, cas: -3 };
        k.obrazky.insert("a".into(), o);
        let mut chybajuci = (*k.zaznamy[1]).clone();
        chybajuci.chyba_od = Some(99);
        k.zaznamy.push(Arc::new(chybajuci));
        let v = vec![k, Koren::novy(PathBuf::from("/mnt/ine"))];
        let t = text(&v);
        assert_eq!(z_textu(&t), v);
        // poškodený riadok nezhodí ostatné
        let zle = t.replacen("S\tabc", "S\tzle", 1) + "S\nX\t1\n";
        assert_eq!(z_textu(&zle)[0].zaznamy.len(), 2);
        assert!(z_textu("").is_empty() && z_textu("iný súbor 1 1\nK\tx").is_empty());
    }

    #[test]
    fn po_zmene_verzie_sa_cita_znova() {
        let mut k = Koren::novy(PathBuf::from("/h"));
        k.zaznamy = vec![zaznam(1, "a.flac", Some(Udaje::default())), zaznam(2, "b.ogg", None)];
        let t = text(&[k]);
        let casy = |t: &str| z_textu(t)[0].zaznamy.iter().map(|z| (z.id, z.cas)).collect::<Vec<_>>();
        let hlavicka = format!("ORCHIDEA-HUDBA {VERZIA} {VERZIA_FORMATOV}");
        let nove_formaty = t.replace(&hlavicka, &format!("ORCHIDEA-HUDBA {VERZIA} 0"));
        assert_eq!(casy(&nove_formaty), [(1, 1234), (2, 0)], "znova len to, čo sa nedalo");
        let nova_verzia = t.replace(&hlavicka, "ORCHIDEA-HUDBA 0 1");
        assert_eq!(casy(&nova_verzia), [(1, 0), (2, 0)]);
    }
}
