//! **H424 – LÝRA – Moje médiá: posledné miesto a pamäť polohy videí** na karte krabičky
//! (`ORCHIDEA/NASTAVENIA/LYRA/stav-1`, `-2` – dva sloty ako ostatné nastavenia, nikdy vo vnútornej pamäti).
//!
//! - **Posledné miesto:** záložka, zoradenie, voľba ľavého menu, zariadenie a pre každú záložku posledný priečinok
//!   a položka – LÝRA sa otvorí tam, kde ju človek zavrel.
//! - **Pamäť polohy videí** je **len pre LÝRU** (oddelene od servera médií aj od IPTV – rozhodnutie vlastníka
//!   25. 12.): video dlhšie ako [`NAJKRATSIE_VIDEO_MS`], zastavené po prvej minúte a pred záverom, sa nabudúce
//!   otvorí o [`NAVRAT_MS`] skôr; dopozerané sa zabudne. Najviac [`NAJVIAC_POLOH`] videí (najstaršie vypadnú).
//!
//! **Súkromie:** na kartu nejdú mená súborov ani priečinkov – len odtlačky (FNV-1a, 64 bitov) cesty a kľúča súboru
//! (meno, veľkosť, čas zmeny); do denníka len počty. Súbor na inom kľúči či po premenovaní priečinka polohu
//! nestratí (kľúč je z mena, veľkosti a času súboru, nie z cesty).

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use orchidea_tv::lyra::{Zalozka, Zoradenie};

use crate::s3::{MiestoS3, OddielKarty, Otvorene};

/// Priečinok nastavení LÝRY (`ORCHIDEA/NASTAVENIA/LYRA/`).
pub const PRIECINOK: &str = "LYRA";
const SLOT: &str = "stav";
const HLAVICKA: &str = "LYRA 1";
/// Najviac zapamätaných polôh.
pub const NAJVIAC_POLOH: usize = 300;
/// Kratšie video sa vždy hrá od začiatku.
pub const NAJKRATSIE_VIDEO_MS: u64 = 5 * 60 * 1000;
/// Poloha v prvej minúte sa nepamätá.
pub const ZACIATOK_MS: u64 = 60 * 1000;
/// Pokračuje sa o toľko skôr, ako sa skončilo (divák sa zorientuje).
pub const NAVRAT_MS: u64 = 5000;

/// Odtlačok FNV-1a (64 bitov) – nie kryptografický; stačí na rozlíšenie súborov a ciest jednej domácnosti.
pub fn odtlacok(bajty: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bajty {
        h = (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Odtlačok cesty vzhľadom na koreň zariadenia.
pub fn odtlacok_cesty(cesta: &Path) -> u64 {
    odtlacok(cesta.as_os_str().as_encoded_bytes())
}

/// Kľúč súboru pre pamäť polohy: meno súboru (bez priečinkov), veľkosť a čas zmeny.
pub fn kluc_suboru(cesta: &Path, velkost: u64, zmeneny: i64) -> u64 {
    let meno = cesta.file_name().map(|m| m.as_encoded_bytes().to_vec()).unwrap_or_default();
    let mut b = meno;
    b.push(0);
    b.extend_from_slice(&velkost.to_le_bytes());
    b.extend_from_slice(&zmeneny.to_le_bytes());
    odtlacok(&b)
}

/// Zapamätaná poloha jedného videa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Poloha {
    pub kluc: u64,
    pub ms: u64,
    /// dĺžka videa (0 = neznáma)
    pub dlzka_ms: u64,
    /// kedy sa zapísala (s od 1. 1. 1970) – najstaršie vypadnú prvé
    pub cas: i64,
}

/// Stav LÝRY na karte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StavLyry {
    pub zalozka: Zalozka,
    pub zoradenie: Zoradenie,
    pub menu_rozbalene: bool,
    /// H436: profil hráča pre všetky hry záložky Hry (predvolene Základ)
    pub profil_hier: orchidea_tv::hry::profil::Profil,
    /// odtlačok totožnosti posledného zariadenia
    pub miesto: Option<u64>,
    /// posledný otvorený priečinok záložky (odtlačok cesty)
    pub priecinky: BTreeMap<Zalozka, u64>,
    /// posledná položka záložky (odtlačok cesty súboru alebo priečinka)
    pub polozky: BTreeMap<Zalozka, u64>,
    pub polohy: Vec<Poloha>,
}

impl Default for StavLyry {
    fn default() -> StavLyry {
        StavLyry {
            // prvé otvorenie: Fotky – to, čo má na kľúči každý
            zalozka: Zalozka::Fotky,
            zoradenie: Zoradenie::Nazov,
            menu_rozbalene: true,
            profil_hier: orchidea_tv::hry::profil::Profil::Zaklad,
            miesto: None,
            priecinky: BTreeMap::new(),
            polozky: BTreeMap::new(),
            polohy: Vec::new(),
        }
    }
}

impl StavLyry {
    /// Text slotu (riadky `kľúč=hodnota`, polohy `poloha=<kľúč> <ms> <dĺžka> <čas>`; čísla odtlačkov šestnástkovo).
    pub fn text(&self) -> String {
        let mut t = format!(
            "{HLAVICKA}\nzalozka={}\nzoradenie={}\nmenu={}\n",
            self.zalozka.kod(),
            self.zoradenie.kod(),
            u8::from(self.menu_rozbalene)
        );
        if self.profil_hier != orchidea_tv::hry::profil::Profil::Zaklad {
            t.push_str(&format!("profil_hier={}\n", self.profil_hier.kod()));
        }
        if let Some(m) = self.miesto {
            t.push_str(&format!("miesto={m:016x}\n"));
        }
        for (z, o) in &self.priecinky {
            t.push_str(&format!("priecinok.{}={o:016x}\n", z.kod()));
        }
        for (z, o) in &self.polozky {
            t.push_str(&format!("polozka.{}={o:016x}\n", z.kod()));
        }
        for p in &self.polohy {
            t.push_str(&format!("poloha={:016x} {} {} {}\n", p.kluc, p.ms, p.dlzka_ms, p.cas));
        }
        t
    }

    /// Stav z textu slotu; neznáme riadky sa preskočia (novšia verzia), iná hlavička alebo prázdny text = `None`.
    pub fn z_textu(t: &str) -> Option<StavLyry> {
        let mut riadky = t.lines();
        if riadky.next().map(str::trim) != Some(HLAVICKA) {
            return None;
        }
        let hex = |h: &str| u64::from_str_radix(h.trim(), 16).ok();
        let mut s = StavLyry::default();
        for r in riadky {
            let Some((k, h)) = r.split_once('=') else { continue };
            match k.trim() {
                "zalozka" => s.zalozka = Zalozka::z_kodu(h.trim()).unwrap_or(s.zalozka),
                "zoradenie" => s.zoradenie = Zoradenie::z_kodu(h.trim()).unwrap_or(s.zoradenie),
                "menu" => s.menu_rozbalene = h.trim() != "0",
                "profil_hier" => {
                    s.profil_hier =
                        orchidea_tv::hry::profil::Profil::z_kodu(h.trim()).unwrap_or(s.profil_hier)
                }
                "miesto" => s.miesto = hex(h),
                "poloha" => {
                    let mut c = h.split_whitespace();
                    let p = (|| {
                        Some(Poloha {
                            kluc: hex(c.next()?)?,
                            ms: c.next()?.parse().ok()?,
                            dlzka_ms: c.next()?.parse().ok()?,
                            cas: c.next()?.parse().ok()?,
                        })
                    })();
                    if let Some(p) =
                        p.filter(|p| s.polohy.len() < NAJVIAC_POLOH && s.poloha(p.kluc).is_none())
                    {
                        s.polohy.push(p);
                    }
                }
                k => {
                    let Some((druh, zalozka)) = k.split_once('.') else { continue };
                    if let (Some(z), Some(o)) = (Zalozka::z_kodu(zalozka.trim()), hex(h)) {
                        match druh {
                            "priecinok" => {
                                s.priecinky.insert(z, o);
                            }
                            "polozka" => {
                                s.polozky.insert(z, o);
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        Some(s)
    }

    /// Zapamätaná poloha videa.
    pub fn poloha(&self, kluc: u64) -> Option<&Poloha> {
        self.polohy.iter().find(|p| p.kluc == kluc)
    }

    /// Odkiaľ video pokračuje (ms): zapamätaná poloha mínus [`NAVRAT_MS`]; `None` = od začiatku.
    pub fn pokracovat_ms(&self, kluc: u64) -> Option<u64> {
        self.poloha(kluc).map(|p| p.ms.saturating_sub(NAVRAT_MS)).filter(|ms| *ms > 0)
    }

    /// Pozretá časť videa 0–1 (pásik v zozname); bez známej dĺžky `None`.
    pub fn priebeh(&self, kluc: u64) -> Option<f32> {
        let p = self.poloha(kluc)?;
        (p.dlzka_ms > 0).then(|| (p.ms as f32 / p.dlzka_ms as f32).clamp(0.0, 1.0))
    }

    /// Po prehrávaní: video `kluc` skončilo na `ms` z `dlzka_ms` (`None` = dĺžka neznáma). Zapamätá polohu, alebo
    /// ju zabudne (krátke video, prvá minúta, záver – posledných 5 % a aspoň minúta). `true` = stav sa zmenil.
    pub fn po_prehravani(&mut self, kluc: u64, ms: u64, dlzka_ms: Option<u64>, teraz: i64) -> bool {
        let dlzka = dlzka_ms.unwrap_or(0);
        let zaver = dlzka.saturating_sub((dlzka / 20).max(ZACIATOK_MS));
        let pamatat = ms >= ZACIATOK_MS && (dlzka == 0 || (dlzka >= NAJKRATSIE_VIDEO_MS && ms < zaver));
        let bola = self.polohy.iter().position(|p| p.kluc == kluc);
        if !pamatat {
            return match bola {
                Some(i) => {
                    self.polohy.remove(i);
                    true
                }
                None => false,
            };
        }
        let nova = Poloha { kluc, ms, dlzka_ms: dlzka, cas: teraz };
        match bola {
            Some(i) if self.polohy[i] == nova => return false,
            Some(i) => self.polohy[i] = nova,
            None => self.polohy.push(nova),
        }
        if self.polohy.len() > NAJVIAC_POLOH {
            // najstaršie preč
            self.polohy.sort_by_key(|p| std::cmp::Reverse(p.cas));
            self.polohy.truncate(NAJVIAC_POLOH);
        }
        true
    }
}

/// Karta krabičky s nastaveniami LÝRY.
pub struct KartaLyry(pub OddielKarty);

impl MiestoS3 for KartaLyry {
    fn otvor(&self) -> io::Result<Otvorene> {
        crate::nastavenia_oddiel::otvor(&self.0, PRIECINOK)
    }
}

/// Karta na disku `disk` (disk s nastavením ORCHIDEA – [`crate::s3::disk_karty`]); `None` = oddiely sa nenašli
/// (stav sa nepamätá).
pub fn karta_disku(disk: &str) -> Option<KartaLyry> {
    OddielKarty::spustacieho_disku(disk).ok().map(KartaLyry)
}

/// Stav z karty; nič uložené alebo nečitateľné = predvolený.
pub fn nacitaj<M: MiestoS3>(m: &M) -> io::Result<StavLyry> {
    let o = m.otvor()?;
    let obsah = crate::s3::citaj_slot(o.priecinok(), SLOT)?;
    Ok(obsah.and_then(|b| StavLyry::z_textu(&String::from_utf8_lossy(&b))).unwrap_or_default())
}

/// Uloží stav (do staršieho slotu, `fsync`).
pub fn uloz<M: MiestoS3>(m: &M, s: &StavLyry) -> io::Result<()> {
    let o = m.otvor()?;
    crate::s3::zapis_slot(o.priecinok(), SLOT, s.text().as_bytes()).map(|_| ())
}

#[cfg(test)]
mod skusky {
    use super::*;

    const MIN: u64 = 60_000;

    #[test]
    fn h424_stav_tam_a_spat_bez_mien() {
        let mut s = StavLyry {
            zalozka: Zalozka::Videa,
            zoradenie: Zoradenie::Datum,
            menu_rozbalene: false,
            miesto: Some(odtlacok(b"usb:SanDisk:61000000:2:60900000")),
            ..StavLyry::default()
        };
        s.priecinky.insert(Zalozka::Fotky, odtlacok_cesty(Path::new("Dovolenka 2026/Chorvátsko")));
        s.polozky.insert(Zalozka::Videa, odtlacok_cesty(Path::new("Filmy/Rodinná kronika.mkv")));
        let k = kluc_suboru(Path::new("Filmy/Rodinná kronika.mkv"), 1_234_567_890, 1_766_000_000);
        assert!(s.po_prehravani(k, 42 * MIN, Some(90 * MIN), 1_766_600_000));
        let t = s.text();
        // na karte nie sú mená súborov, priečinkov ani zariadenia
        for meno in ["Dovolenka", "Chorv", "kronika", "Filmy", "SanDisk"] {
            assert!(!t.contains(meno), "{t}");
        }
        assert_eq!(StavLyry::z_textu(&t).as_ref(), Some(&s));
        // neznáme riadky a poškodené polohy sa preskočia; iná hlavička = nič
        let s2 =
            StavLyry::z_textu(&format!("{t}novinka=1\npoloha=zle\npoloha=12 x y z\nradio.x=1\n")).unwrap();
        assert_eq!(s2, s);
        assert_eq!(StavLyry::z_textu("LYRA 2\nzalozka=videa\n"), None);
        assert_eq!(StavLyry::z_textu(""), None);
        // kľúč súboru nezávisí od priečinka, závisí od mena, veľkosti a času
        assert_eq!(k, kluc_suboru(Path::new("Inde/Rodinná kronika.mkv"), 1_234_567_890, 1_766_000_000));
        assert_ne!(k, kluc_suboru(Path::new("Filmy/Rodinná kronika.mkv"), 1_234_567_891, 1_766_000_000));
        assert_ne!(k, kluc_suboru(Path::new("Filmy/Rodinná kronika.mkv"), 1_234_567_890, 1_766_000_001));
        assert_ne!(k, kluc_suboru(Path::new("Filmy/Iná kronika.mkv"), 1_234_567_890, 1_766_000_000));
    }

    #[test]
    fn h424_pamat_polohy_pravidla() {
        let mut s = StavLyry::default();
        // prvá minúta sa nepamätá
        assert!(!s.po_prehravani(1, 30_000, Some(90 * MIN), 10));
        assert_eq!(s.pokracovat_ms(1), None);
        // uprostred: pamätá sa, pokračuje o 5 s skôr, pásik 50 %
        assert!(s.po_prehravani(1, 45 * MIN, Some(90 * MIN), 11));
        assert_eq!(s.pokracovat_ms(1), Some(45 * MIN - NAVRAT_MS));
        assert_eq!(s.priebeh(1), Some(0.5));
        // rovnaká poloha znova = bez zmeny (nič sa nezapisuje)
        assert!(!s.po_prehravani(1, 45 * MIN, Some(90 * MIN), 11));
        // záver (posledných 5 %, aspoň minúta) = dopozerané – zabudnúť
        assert!(s.po_prehravani(1, 86 * MIN, Some(90 * MIN), 12));
        assert_eq!((s.pokracovat_ms(1), s.priebeh(1)), (None, None));
        // krátke video (pod 5 min) vždy od začiatku
        assert!(!s.po_prehravani(2, 2 * MIN, Some(4 * MIN), 13));
        // dĺžka neznáma: pamätá sa po prvej minúte, pásik nie
        assert!(s.po_prehravani(3, 10 * MIN, None, 14));
        assert_eq!((s.pokracovat_ms(3), s.priebeh(3)), (Some(10 * MIN - NAVRAT_MS), None));
        // návrat na začiatok (pretočené späť) polohu zabudne
        assert!(s.po_prehravani(3, 5_000, None, 15));
        assert_eq!(s.poloha(3), None);
        // 20-minútové video: záver je posledná minúta
        assert!(s.po_prehravani(4, 18 * MIN + 30_000, Some(20 * MIN), 16));
        assert!(s.po_prehravani(4, 19 * MIN + 1, Some(20 * MIN), 17));
        assert_eq!(s.poloha(4), None);
    }

    #[test]
    fn h424_poloh_najviac_a_najstarsie_vypadnu() {
        let mut s = StavLyry::default();
        for i in 0..NAJVIAC_POLOH as u64 + 20 {
            assert!(s.po_prehravani(i, 10 * MIN, Some(60 * MIN), i as i64));
        }
        assert_eq!(s.polohy.len(), NAJVIAC_POLOH);
        assert_eq!(s.poloha(0), None, "najstaršia vypadla");
        assert!(s.poloha(NAJVIAC_POLOH as u64 + 19).is_some());
        // text s viac polohami, ako je limit, sa prečíta po limit a bez dvojitých kľúčov
        let mut t = s.text();
        for _ in 0..3 {
            t.push_str("poloha=00000000000000ff 600000 3600000 5\n");
        }
        assert_eq!(StavLyry::z_textu(&t).unwrap().polohy.len(), NAJVIAC_POLOH);
    }

    #[test]
    fn h424_stav_na_karte() {
        let d = std::env::temp_dir().join(format!("lyra-stav-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let m = crate::s3::Priecinok(d.clone());
        assert_eq!(nacitaj(&m).unwrap(), StavLyry::default(), "nič uložené = predvolený");
        let mut s = StavLyry { zalozka: Zalozka::Hudba, ..StavLyry::default() };
        s.po_prehravani(7, 20 * MIN, Some(100 * MIN), 99);
        uloz(&m, &s).unwrap();
        assert_eq!(nacitaj(&m).unwrap(), s);
        s.zoradenie = Zoradenie::Datum;
        uloz(&m, &s).unwrap();
        assert_eq!(nacitaj(&m).unwrap(), s, "druhý slot");
        let _ = std::fs::remove_dir_all(&d);
    }
}
