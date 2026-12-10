//! H57 (A, 7. 12. 2026): pás ľavého menu našich aplikácií (server médií S3, doplnky LÝRY) na uloženom obsahu.
//!
//! Pri pohybe v zameranom ľavom menu sa obsah obrazovky nemení – hostiteľ si pri celom kreslení uloží obsah pod
//! pásom menu (`LaveMenu::oblast` – vždy od ľavého horného rohu) a pri pohybe kreslí len pás (H53, doplnky).
//! H57: navyše drží v pamäti **podložky menu s tieňom** nad obsahom (C 1235af3 – `kresli_podlozky`,
//! `kresli_polozky`, `kluc_podloziek`) – pri pohybe sa skopíruje obsah s podložkami a nakreslia sa len položky.
//! Tieň (rozmazanie) je pri kreslení obrazoviek najdrahší (callgrind 7. 12.: Živá TV na x86 – `Kreslic::tien`
//! ~49 % kreslenia). Výsledok je bod po bode rovnaký ako celé kreslenie (skúšky v `s3.rs` a `doplnky_tv.rs`).

use orchidea_pismo::Platno;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::lave_menu::LaveMenu;
use orchidea_tv::navigacia::Obdlznik;
use orchidea_vzhlad::kreslic::Kreslic;

/// Pás menu `o` (body 1920 × 1080) v bodoch plátna `sirka × vyska` v mierke `m` – zaokrúhlený von, orezaný na
/// plátno. `None` = nezačína v ľavom hornom rohu (pás by sa nedal kresliť na vlastné plátno).
pub fn pas(o: Obdlznik, m: f32, sirka: usize, vyska: usize) -> Option<(usize, usize)> {
    let x0 = (o.x * m).floor().max(0.0) as usize;
    let y0 = (o.y * m).floor().max(0.0) as usize;
    let x1 = (((o.x + o.w) * m).ceil().max(0.0) as usize).min(sirka);
    let y1 = (((o.y + o.h) * m).ceil().max(0.0) as usize).min(vyska);
    (x0 == 0 && y0 == 0 && x1 > 0 && y1 > 0).then_some((x1, y1))
}

/// H174: kľúč podložiek v pamäti – `LaveMenu::kluc_podloziek` a meno témy.
type KlucPodloziek = ((bool, bool, bool), &'static str);

/// Pás ľavého menu v bodoch plátna: obsah obrazovky bez menu, obsah s podložkami menu (podľa kľúča podložiek) a
/// plátno pásu, na ktoré sa pri pohybe v menu kreslí. Len pás, nie celá obrazovka – menej kopírovania a pamäte;
/// plátno ostáva (aj pamäť znakov písma).
#[derive(Debug)]
pub struct PasMenu {
    /// pás `[0, sirka) × [0, vyska)` v bodoch plátna; `plna` = rozmer celej obrazovky v bodoch
    sirka: usize,
    vyska: usize,
    plna: (usize, usize),
    /// obsah obrazovky (bez menu) v páse, body po riadkoch
    obsah: Vec<u32>,
    /// H57: obsah s podložkami menu a kľúč podložiek (`LaveMenu::kluc_podloziek`, H174: a meno témy – vianočná
    /// téma má iné pozadie), pre ktorý platí
    podlozky: Option<(KlucPodloziek, Vec<u32>)>,
    k: Kreslic,
    /// H57: koľkokrát sa podložky kreslili (skúšky – podložky z pamäte)
    #[cfg(test)]
    pub kreslenia_podloziek: usize,
}

impl PasMenu {
    /// Obsah pod pásom menu `o` z celej obrazovky `k` (pred kreslením menu); `stary` = plátno pásu na znovupoužitie.
    /// `None` = pás sa nedá (nezačína v rohu, iný rozmer plátna).
    pub fn z_obrazovky(k: &Kreslic, o: Obdlznik, stary: Option<PasMenu>) -> Option<PasMenu> {
        let plna = (k.p.sirka, k.p.vyska);
        let (sirka, vyska) = pas(o, k.mierka, plna.0, plna.1)?;
        let mut p = match stary {
            Some(p) if (p.sirka, p.vyska, p.plna) == (sirka, vyska, plna) && p.k.mierka == k.mierka => p,
            _ => {
                let m = k.mierka;
                let kp = Kreslic::novy(sirka as f32 / m, vyska as f32 / m, m, 0);
                if (kp.p.sirka, kp.p.vyska) != (sirka, vyska) {
                    return None;
                }
                PasMenu {
                    sirka,
                    vyska,
                    plna,
                    obsah: Vec::with_capacity(sirka * vyska),
                    podlozky: None,
                    k: kp,
                    #[cfg(test)]
                    kreslenia_podloziek: 0,
                }
            }
        };
        p.obsah.clear();
        for y in 0..vyska {
            p.obsah.extend_from_slice(&k.p.body[y * plna.0..y * plna.0 + sirka]);
        }
        // nový obsah – podložky nad ním znova (pri prvom pohybe)
        p.podlozky = None;
        Some(p)
    }

    /// Menu `menu` na uloženom obsahu – obraz pásu a jeho ľavý horný bod v bodoch plátna, bod po bode rovnaký ako
    /// ten istý kus celého kreslenia (obsah + `kresli_na`). Podložky sa kreslia len pri zmene ich kľúča, inak sa
    /// skopírujú z pamäte a kreslia sa len položky. `None` = pás menu má iný rozmer (treba celé kreslenie).
    pub fn kresli<T: Copy + Eq + std::fmt::Debug>(
        &mut self,
        menu: &LaveMenu<T>,
        v: &Vzhlad,
    ) -> Option<(&Platno, usize, usize)> {
        if pas(menu.oblast(), self.k.mierka, self.plna.0, self.plna.1) != Some((self.sirka, self.vyska)) {
            return None;
        }
        let kluc = (menu.kluc_podloziek(), v.tema.meno);
        match &self.podlozky {
            Some((kl, body)) if *kl == kluc => self.k.p.body.copy_from_slice(body),
            _ => {
                self.k.p.body.copy_from_slice(&self.obsah);
                menu.kresli_podlozky(&mut self.k, v);
                #[cfg(test)]
                {
                    self.kreslenia_podloziek += 1;
                }
                let mut body = self.podlozky.take().map(|(_, b)| b).unwrap_or_default();
                body.clear();
                body.extend_from_slice(&self.k.p.body);
                self.podlozky = Some((kluc, body));
            }
        }
        menu.kresli_polozky(&mut self.k, v);
        Some((&self.k.p, 0, 0))
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn pas_v_rohu_h57() {
        // 720p: 300 bodov → 200, zaokrúhlené von
        assert_eq!(pas(Obdlznik::novy(0.0, 0.0, 301.0, 1080.0), 2.0 / 3.0, 1280, 720), Some((201, 720)));
        assert_eq!(pas(Obdlznik::novy(0.0, 0.0, 400.0, 1080.0), 1.0, 1920, 1080), Some((400, 1080)));
        // za okrajom orezané
        assert_eq!(pas(Obdlznik::novy(0.0, 0.0, 2000.0, 1200.0), 1.0, 1920, 1080), Some((1920, 1080)));
        // nezačína v rohu alebo prázdny
        assert_eq!(pas(Obdlznik::novy(10.0, 0.0, 400.0, 1080.0), 1.0, 1920, 1080), None);
        assert_eq!(pas(Obdlznik::novy(0.0, 0.0, 0.0, 1080.0), 1.0, 1920, 1080), None);
    }
}
