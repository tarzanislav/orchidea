//! **H500 – ochrana proti návratu k staršiemu podpísanému stavu kanála.**
//!
//! Krabička môže bežať zo staršieho programu, než aký už raz prijala (návrat po neúspešnej skúške, program z karty).
//! Porovnanie s časom bežiaceho programu vtedy nestačí, preto si klient kanála drží [`Najvyssie`] – najvyšší čas
//! zostavenia a najvyšší čas nastavení, aké kedy videl v **overenom** stave – na 2. oddiele karty
//! ([`PRIECINOK`], mimo `aktualizacia/`, ktorú návrat a nové verzie menia).
//!
//! - **Kedy sa zapisuje:** hneď po overení podpisu, ešte pred sťahovaním súborov, a len keď hodnota narástla (alebo
//!   treba opraviť poškodenú kópiu) – pri bežnej dennej kontrole teda vôbec.
//! - **Dve kópie** ([`SUBORY`]), každá s kontrolným odtlačkom a zapísaná atomicky; platí vyššia z dobrých hodnôt.
//! - **Chýba alebo je poškodený** (obe kópie, karta bez 2. oddielu, chyba čítania): krabička sa **nezastaví** – platí
//!   aspoň čas bežiaceho programu, dôvod ide do denníka a záznam vznikne znova pri najbližšom overenom stave. Kým
//!   klient beží, drží si hodnotu aj v pamäti.
//! - Hodnotu môže zvýšiť len stav podpísaný oboma kľúčmi vlastníka. Budúci čas nástroj vydania nepodpíše.

use crate::linux::hlas;
use sklenik_korene::kanal::Najvyssie;
use std::io;
use std::path::Path;

/// Priečinok na 2. oddiele.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub const PRIECINOK: &str = "ORCHIDEA/KANAL";
/// Obe kópie záznamu.
pub const SUBORY: [&str; 2] = ["PRIJATE.TXT", "PRIJATE-2.TXT"];

/// Záznam v pamäti klienta kanála.
#[derive(Debug, Default)]
pub struct Zaznam {
    pub najvyssie: Najvyssie,
    /// Karta sa už podarila prečítať (aj keď záznam nemá).
    nacitany: bool,
    /// Na karte chýba dobrá kópia – doplní sa pri najbližšom overenom stave.
    neuplny: bool,
}

impl Zaznam {
    /// Pred kontrolou kanála: záznam z karty (raz; po chybe čítania znova pri ďalšej kontrole). `citaj` → (hodnoty,
    /// počet dobrých kópií, počet súborov).
    pub fn nacitaj(&mut self, citaj: &mut dyn FnMut() -> io::Result<(Najvyssie, usize, usize)>) {
        if self.nacitany {
            return;
        }
        match citaj() {
            Ok((n, dobre, suborov)) => {
                self.najvyssie = self.najvyssie.spoj(n);
                (self.nacitany, self.neuplny) = (true, dobre < SUBORY.len());
                if suborov > dobre {
                    hlas(&format!(
                        "aktualizácie (H500): záznam prijatých časov – dobrých kópií {dobre} z {suborov}{}",
                        if dobre == 0 {
                            "; platí aspoň čas bežiaceho programu, záznam vznikne znova"
                        } else {
                            ""
                        }
                    ));
                }
            }
            Err(e) => hlas(&format!(
                "aktualizácie (H500): záznam prijatých časov sa nedá prečítať ({e}) – platí aspoň čas bežiaceho programu"
            )),
        }
    }

    /// Overený stav kanála s časmi `nove`: keď hodnota narástla alebo chýba kópia, zapíše obe. Chyba zápisu
    /// aktualizáciu nezastaví (hodnota ostáva v pamäti a zapíše sa pri ďalšej kontrole).
    pub fn prijmi(&mut self, nove: Najvyssie, zapis: &mut dyn FnMut(Najvyssie) -> io::Result<()>) {
        let spolu = self.najvyssie.spoj(nove);
        if spolu == Najvyssie::default() || (spolu == self.najvyssie && !self.neuplny) {
            return;
        }
        self.najvyssie = spolu;
        match zapis(spolu) {
            Ok(()) => {
                self.neuplny = false;
                hlas(&format!(
                    "aktualizácie (H500): najvyšší prijatý čas zostavenia {} a nastavení {} – starší stav už neplatí",
                    spolu.zostavenie, spolu.nastavenia
                ));
            }
            Err(e) => {
                self.neuplny = true;
                hlas(&format!("aktualizácie (H500): záznam prijatých časov sa nedá uložiť ({e})"));
            }
        }
    }
}

/// Záznam z priečinka: (najvyššie hodnoty, počet dobrých kópií, počet súborov). Chýbajúci súbor nie je chyba.
pub fn citaj_z(priecinok: &Path) -> io::Result<(Najvyssie, usize, usize)> {
    let mut kopie = Vec::new();
    for s in SUBORY {
        match std::fs::read(priecinok.join(s)) {
            Ok(b) => kopie.push(Some(String::from_utf8_lossy(&b).into_owned())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    let (n, dobre) = Najvyssie::z_kopii(&kopie);
    Ok((n, dobre, kopie.len()))
}

/// Zapíše obe kópie do priečinka (každú atomicky, jednu po druhej). Hodnota na karte nikdy neklesne.
pub fn zapis_do(priecinok: &Path, n: Najvyssie) -> io::Result<()> {
    let t = citaj_z(priecinok).map_or(n, |(stare, ..)| n.spoj(stare)).do_textu();
    for s in SUBORY {
        crate::nastavenia_oddiel::zapis_atomicky(priecinok, s, t.as_bytes())?;
    }
    Ok(())
}

/// Priečinok záznamu na 2. oddiele spúšťacieho disku.
#[cfg(target_pointer_width = "64")]
fn oddiel() -> io::Result<crate::s3::OddielKarty> {
    let chyba = |t: &str| io::Error::new(io::ErrorKind::NotFound, t.to_string());
    let disk = crate::aktualizacia::spustaci_disk().ok_or_else(|| chyba("spúšťací disk nie je známy"))?;
    let k = crate::s3::OddielKarty::spustacieho_disku(&disk)?;
    if k.ma_datovy() { Ok(k) } else { Err(chyba("karta nemá 2. oddiel")) }
}

/// Záznam z karty ([`citaj_z`]).
#[cfg(target_pointer_width = "64")]
pub fn z_karty() -> io::Result<(Najvyssie, usize, usize)> {
    citaj_z(oddiel()?.otvor_na_datovom_citanie(PRIECINOK)?.priecinok())
}

/// Zápis na kartu ([`zapis_do`]).
#[cfg(target_pointer_width = "64")]
pub fn na_kartu(n: Najvyssie) -> io::Result<()> {
    zapis_do(oddiel()?.otvor_na_datovom(PRIECINOK)?.priecinok(), n)
}

#[cfg(not(target_pointer_width = "64"))]
pub fn z_karty() -> io::Result<(Najvyssie, usize, usize)> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "len 64-bitové dosky"))
}

#[cfg(not(target_pointer_width = "64"))]
pub fn na_kartu(_n: Najvyssie) -> io::Result<()> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "len 64-bitové dosky"))
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn n(zostavenie: u64, nastavenia: u64) -> Najvyssie {
        Najvyssie { zostavenie, nastavenia }
    }

    /// Na karte: dve kópie, prežije poškodenie jednej, hodnota nikdy neklesne, poškodené obe = ako bez záznamu.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h500_zaznam_na_karte() {
        let d = std::env::temp_dir().join(format!("orchidea-h500-navrat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(citaj_z(&d).unwrap(), (n(0, 0), 0, 0), "priečinok ešte nie je");
        std::fs::create_dir_all(&d).unwrap();
        zapis_do(&d, n(3000, 50)).unwrap();
        assert_eq!(citaj_z(&d).unwrap(), (n(3000, 50), 2, 2));
        zapis_do(&d, n(2000, 60)).unwrap();
        assert_eq!(citaj_z(&d).unwrap(), (n(3000, 60), 2, 2), "neklesne");
        std::fs::write(d.join(SUBORY[0]), b"zostavenie=1\n").unwrap();
        assert_eq!(citaj_z(&d).unwrap(), (n(3000, 60), 1, 2));
        zapis_do(&d, n(0, 0)).unwrap();
        assert_eq!(citaj_z(&d).unwrap(), (n(3000, 60), 2, 2), "kópia sa opravila");
        for s in SUBORY {
            std::fs::write(d.join(s), [0xff, 0, 1]).unwrap();
        }
        assert_eq!(citaj_z(&d).unwrap(), (n(0, 0), 0, 2));
        zapis_do(&d, n(4000, 0)).unwrap();
        assert_eq!(citaj_z(&d).unwrap(), (n(4000, 0), 2, 2));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// V pamäti: bez zmeny sa nezapisuje (denná kontrola), nárast a oprava kópie áno, chyba zápisu nič nezastaví.
    #[test]
    fn h500_zapis_len_ked_treba() {
        let mut z = Zaznam::default();
        // karta sa nedá prečítať → skúsi sa znova; potom dobrý záznam
        z.nacitaj(&mut || Err(io::Error::other("zaneprázdnená")));
        assert_eq!(z.najvyssie, n(0, 0));
        z.nacitaj(&mut || Ok((n(3000, 50), 2, 2)));
        assert_eq!(z.najvyssie, n(3000, 50));
        z.nacitaj(&mut || panic!("druhý raz sa nečíta"));
        let mut zapisy = Vec::new();
        let mut zapis = |x: Najvyssie| {
            zapisy.push(x);
            if zapisy.len() == 2 { Err(io::Error::other("plná")) } else { Ok(()) }
        };
        z.prijmi(n(3000, 50), &mut zapis);
        z.prijmi(n(0, 0), &mut zapis);
        z.prijmi(n(2000, 40), &mut zapis);
        z.prijmi(n(4000, 0), &mut zapis); // 1. zápis
        z.prijmi(n(4000, 70), &mut zapis); // 2. zápis zlyhá
        assert_eq!(z.najvyssie, n(4000, 70), "v pamäti platí aj po chybe zápisu");
        z.prijmi(n(4000, 70), &mut zapis); // 3. zápis – opakovaný
        z.prijmi(n(4000, 70), &mut zapis);
        assert_eq!(zapisy, [n(4000, 50), n(4000, 70), n(4000, 70)]);
        // karta s jednou dobrou kópiou – pri overenom stave sa doplní, aj keď hodnota nenarástla
        let mut z = Zaznam::default();
        z.nacitaj(&mut || Ok((n(5, 0), 1, 1)));
        let mut pocet = 0;
        z.prijmi(n(5, 0), &mut |_| {
            pocet += 1;
            Ok(())
        });
        assert_eq!(pocet, 1);
    }
}
