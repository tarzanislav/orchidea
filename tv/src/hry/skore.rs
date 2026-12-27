//! **Skóre a miestny rebríček** (H436, kap. 4.5 a 5.4): body za správnosť, bonus za sériu (nie v Pokojnom tempe),
//! žiadne mínusové body, hviezdičky 1–3 namiesto známky, osobný pokrok. Rebríček top 10 na hru a profil je
//! v súbore na karte `ORCHIDEA/HRY/rebricek.txt` – **nikdy na internet**; hráči len prezývkou (bez veku a mien).
//! Súbor číta a zapisuje hostiteľ, tu je len formát (riadok `hra<TAB>profil<TAB>prezývka<TAB>body<TAB>dátum`).
//! V triednom režime sa nezapisuje nič.

use super::profil::Profil;

/// Najviac záznamov rebríčka na hru a profil.
pub const NAJVIAC_V_REBRICKU: usize = 10;
/// Najdlhšia prezývka (znaky).
pub const NAJDLHSIA_PREZYVKA: usize = 16;

/// Skóre jednej hry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Skore {
    pub body: u64,
    pub spravne: u32,
    pub nespravne: u32,
    pub seria: u32,
    pub najdlhsia_seria: u32,
}

impl Skore {
    /// Správna odpoveď za `zaklad` bodov; séria pridá 10 % za každé 3 správne za sebou (najviac +100 %), ak to
    /// profil dovolí. Vráti pridané body.
    pub fn spravne(&mut self, zaklad: u64, profil: Profil) -> u64 {
        self.spravne += 1;
        self.seria += 1;
        self.najdlhsia_seria = self.najdlhsia_seria.max(self.seria);
        let bonus = if profil.bonus_za_seriu() { u64::from((self.seria / 3).min(10)) } else { 0 };
        let pridane = zaklad * (10 + bonus) / 10;
        self.body += pridane;
        pridane
    }

    /// Nesprávna odpoveď – séria sa preruší, body sa neberú (nikdy mínus).
    pub fn nespravne(&mut self) {
        self.nespravne += 1;
        self.seria = 0;
    }

    /// Hviezdičky 0–3 podľa podielu správnych: 3 od 90 %, 2 od 70 %, 1 od 40 %.
    pub fn hviezdicky(&self) -> u8 {
        let n = self.spravne + self.nespravne;
        if n == 0 {
            return 0;
        }
        let p = self.spravne as f64 / n as f64;
        if p >= 0.9 {
            3
        } else if p >= 0.7 {
            2
        } else if p >= 0.4 {
            1
        } else {
            0
        }
    }
}

/// Záznam rebríčka.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Zaznam {
    pub hra: String,
    pub profil: Profil,
    pub prezyvka: String,
    pub body: u64,
    /// dátum „RRRR-MM-DD“ (od hostiteľa)
    pub datum: String,
}

/// Prezývka do rebríčka: bez tabulátorov a koncov riadkov, orezaná, najviac [`NAJDLHSIA_PREZYVKA`] znakov.
pub fn prezyvka(t: &str) -> Option<String> {
    let p: String = t
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(NAJDLHSIA_PREZYVKA)
        .collect();
    (!p.is_empty()).then_some(p)
}

/// Miestny rebríček (všetky hry a profily).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rebricek {
    zaznamy: Vec<Zaznam>,
}

impl Rebricek {
    /// Prečíta súbor; zlé riadky preskočí (súbor mohol upraviť človek), komentáre `#`.
    pub fn citaj(text: &str) -> Rebricek {
        let mut r = Rebricek::default();
        for riadok in text.lines() {
            let riadok = riadok.trim_end_matches('\r');
            if riadok.trim().is_empty() || riadok.starts_with('#') {
                continue;
            }
            let c: Vec<&str> = riadok.split('\t').collect();
            if let [hra, profil, prez, body, datum] = c[..]
                && let (Some(profil), Some(prez), Ok(body)) =
                    (Profil::z_kodu(profil), prezyvka(prez), body.parse())
                && !hra.is_empty()
            {
                r.pridaj(Zaznam {
                    hra: hra.to_string(),
                    profil,
                    prezyvka: prez,
                    body,
                    datum: datum.to_string(),
                });
            }
        }
        r
    }

    /// Text súboru (zoradený podľa hry, profilu a bodov).
    pub fn do_textu(&self) -> String {
        let mut s =
            String::from("# ORCHIDEA – miestny rebríček hier (len v krabičke, nikdy sa neodosiela)\n");
        for z in &self.zaznamy {
            s.push_str(&format!("{}\t{}\t{}\t{}\t{}\n", z.hra, z.profil.kod(), z.prezyvka, z.body, z.datum));
        }
        s
    }

    /// Pridá záznam, ak sa dostane medzi najlepších 10 svojej hry a profilu; vráti poradie od 1 (`None` = nie,
    /// alebo profil rebríček nemá).
    pub fn pridaj(&mut self, z: Zaznam) -> Option<usize> {
        if !z.profil.rebricek() {
            return None;
        }
        let v_skupine = |x: &Zaznam| x.hra == z.hra && x.profil == z.profil;
        // pri rovnosti bodov je nový záznam za staršími
        let poradie = 1 + self.zaznamy.iter().filter(|x| v_skupine(x) && x.body >= z.body).count();
        if poradie > NAJVIAC_V_REBRICKU {
            return None;
        }
        // vložiť za posledný lepší alebo rovnaký záznam skupiny, inak na koniec skupiny / súboru
        let miesto = self
            .zaznamy
            .iter()
            .rposition(|x| v_skupine(x) && x.body >= z.body)
            .map(|i| i + 1)
            .or_else(|| self.zaznamy.iter().position(&v_skupine))
            .unwrap_or_else(|| {
                // nová skupina: zachovať poradie podľa hry a profilu
                self.zaznamy
                    .iter()
                    .position(|x| (x.hra.as_str(), x.profil.kod()) > (z.hra.as_str(), z.profil.kod()))
                    .unwrap_or(self.zaznamy.len())
            });
        let (hra, profil) = (z.hra.clone(), z.profil);
        self.zaznamy.insert(miesto, z);
        // skupina najviac 10 – vypadne posledný
        if let Some(i) = self
            .zaznamy
            .iter()
            .enumerate()
            .filter(|(_, x)| x.hra == hra && x.profil == profil)
            .nth(NAJVIAC_V_REBRICKU)
            .map(|(i, _)| i)
        {
            self.zaznamy.remove(i);
        }
        Some(poradie)
    }

    /// Najlepší záznam hry a profilu (osobný rekord ukazuje hostiteľ podľa prezývky).
    pub fn top(&self, hra: &str, profil: Profil) -> Vec<&Zaznam> {
        self.zaznamy.iter().filter(|z| z.hra == hra && z.profil == profil).collect()
    }

    /// Osobný rekord hráča.
    pub fn rekord(&self, hra: &str, profil: Profil, prez: &str) -> Option<u64> {
        self.top(hra, profil).iter().filter(|z| z.prezyvka == prez).map(|z| z.body).max()
    }

    /// Vymaže všetko (pod zámkom učiteľa/rodiča) alebo jedného hráča.
    pub fn vymaz(&mut self, prez: Option<&str>) {
        match prez {
            Some(p) => self.zaznamy.retain(|z| z.prezyvka != p),
            None => self.zaznamy.clear(),
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn body_seria_hviezdicky() {
        let mut s = Skore::default();
        let body: Vec<u64> = (0..7).map(|_| s.spravne(100, Profil::Zaklad)).collect();
        assert_eq!(body, [100, 100, 110, 110, 110, 120, 120]);
        s.nespravne();
        assert_eq!((s.seria, s.najdlhsia_seria, s.body), (0, 7, 770));
        assert_eq!(s.hviezdicky(), 2, "7 z 8 = 87,5 %");
        let mut p = Skore::default();
        for _ in 0..5 {
            p.spravne(100, Profil::PokojneTempo);
        }
        assert_eq!(p.body, 500, "v Pokojnom tempe bez bonusu");
        assert_eq!(Skore::default().hviezdicky(), 0);
    }

    #[test]
    fn rebricek_top10_subor_a_mazanie() {
        let mut r = Rebricek::default();
        let z = |prez: &str, body: u64| Zaznam {
            hra: "klaviatura".into(),
            profil: Profil::Zaklad,
            prezyvka: prez.into(),
            body,
            datum: "2026-12-25".into(),
        };
        for i in 0..10 {
            assert!(r.pridaj(z(&format!("hrac{i}"), 100 * (i + 1))).is_some());
        }
        assert_eq!(r.pridaj(z("slabsi", 50)), None, "mimo top 10");
        assert_eq!(r.pridaj(z("najlepsi", 5_000)), Some(1));
        assert_eq!(r.top("klaviatura", Profil::Zaklad).len(), NAJVIAC_V_REBRICKU);
        assert_eq!(r.rekord("klaviatura", Profil::Zaklad, "najlepsi"), Some(5_000));
        assert_eq!(
            r.pridaj(Zaznam { profil: Profil::PokojneTempo, ..z("pokojny", 900) }),
            None,
            "bez poradia"
        );
        // súbor tam a späť, zlé riadky preskočí
        let text = r.do_textu() + "zly riadok\nklaviatura\tneznamy\tx\t1\t2026-01-01\n";
        let r2 = Rebricek::citaj(&text);
        assert_eq!(r2, r);
        r.vymaz(Some("najlepsi"));
        assert_eq!(r.rekord("klaviatura", Profil::Zaklad, "najlepsi"), None);
        r.vymaz(None);
        assert!(r.top("klaviatura", Profil::Zaklad).is_empty());
        assert_eq!(prezyvka("  Mi\tša \n"), Some("Miša".into()));
        assert_eq!(prezyvka("\t"), None);
        assert_eq!(prezyvka(&"x".repeat(40)).unwrap().chars().count(), NAJDLHSIA_PREZYVKA);
    }
}
