//! Prehľad katalógov doplnkov (`claude/lyra-doplnky.md`, časť 4 – C): hlavička **Hľadať · Spravovať doplnky**,
//! pod ňou riadky katalógov (`Zbierka::katalogy_prehladu`) s kartami podľa tvaru plagátu (2 : 3, štvorec, 16 : 9).
//! **Ponuka** na karte otvorí žánre katalógu (`DefiniciaKatalogu::zanre`); pri konci riadku si obrazovka vypýta
//! ďalšiu stranu (stránkovaný katalóg). Hľadanie robí hostiteľ – výsledky prídu ako riadky. Pod viditeľnými
//! riadkami vykuká ďalší katalóg (nadpis a vrch kariet) – náznak, že zoznam pokračuje, ako na Domove.
//!
//! Údaje si obrazovka pýta len pre viditeľné riadky a karty, každé raz; pamäť plagátov je ohraničená. Mená
//! a texty od doplnku sú bez riadiacich znakov; meno protokolu ani aplikácie sa nepíše (S2).

use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::s3::Plagat;
use crate::s3::detail::skrat;
use crate::texty;
use crate::udalosti::Kluc;
use crate::zadanie::{DruhKlavesnice, OdozvaZadania, Pole, UdalostZadania, ZadanieTextu};
use orchidea_pismo::{DOLE, HORE, Platno, zmiesaj};
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::prvky_tv::{self, KartaPlagatu, PozadieDomova, rozstup_riadkov};
use std::collections::{BTreeMap, BTreeSet};

const H: f32 = 1080.0;
// H116 (vlastník 8. 12.: „nevyužité pásy vľavo a vpravo“): pravý okraj obsahu na hranici bezpečnej plochy akcie
// (3,5 %, ako knižnica S3 a Živá TV – `kniznica::pravy`, H130 na šírke plochy).
use crate::s3::kniznica::pravy;
const NAJVIAC_PLAGATOV: usize = 60;
/// Medzera medzi kartami v riadku (bodov × mierka) – ako na domove servera médií.
const MEDZERA_KARIET: f32 = 18.0;

/// Ďalšia strana sa vypýta, keď je zameraná karta najviac toľko od konca.
const PRED_KONCOM: usize = 3;

/// Tvar karty (z `TvarPlagatu`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TvarKarty {
    #[default]
    Plagat,
    Stvorec,
    Siroky,
}

impl TvarKarty {
    /// Šírka a výška karty v bodoch referenčnej stupnice.
    fn rozmery(self) -> (f32, f32) {
        match self {
            // kompaktné ako na domove servera médií (zásada vlastníka 6. 12. 16:46)
            TvarKarty::Plagat => (150.0, 225.0),
            TvarKarty::Stvorec => (150.0, 150.0),
            TvarKarty::Siroky => (240.0, 135.0),
        }
    }
}

/// Riadok katalógu (z `DefiniciaKatalogu` a mena doplnku).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RiadokKatalogu {
    /// „Populárne · Verejné filmy“
    pub nazov: String,
    pub tvar: TvarKarty,
    pub zanre: Vec<String>,
    /// katalóg má ďalšie strany (`skip`)
    pub strankovany: bool,
}

/// Karta v riadku (z `NahladMeta`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KartaDoplnku {
    pub id: String,
    pub nazov: String,
    /// `releaseInfo` (rok, roky)
    pub rok: Option<String>,
    pub plagat: bool,
}

/// Žiadosť o položky riadku: riadok, žáner a od ktorej položky.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ZiadostRiadku {
    pub riadok: usize,
    pub zaner: Option<String>,
    pub od: usize,
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub enum UdalostPrehladu {
    Kluc(Kluc),
    /// položky riadku; `koniec` = ďalšia strana nie je
    Polozky {
        ziadost: ZiadostRiadku,
        polozky: Vec<KartaDoplnku>,
        koniec: bool,
    },
    Chyba(ZiadostRiadku),
    /// plagát karty (`vysledky` = riadok výsledkov hľadania)
    Plagat {
        vysledky: bool,
        riadok: usize,
        id: String,
        plagat: Plagat,
    },
    /// výsledky hľadania: riadky s položkami
    Vysledky(Vec<(RiadokKatalogu, Vec<KartaDoplnku>)>),
    /// tvar kariet riadku podľa položiek (definícia katalógu tvar nemá – hostiteľ ho pošle napr. podľa
    /// `posterShape` prvej položky; žiadosť A 7454126555); `vysledky` = riadok výsledkov hľadania
    TvarRiadku {
        vysledky: bool,
        riadok: usize,
        tvar: TvarKarty,
    },
}

/// Príkaz pre hostiteľa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrikazPrehladu {
    /// otvoriť detail (riadok katalógu alebo výsledkov)
    Otvor {
        vysledky: bool,
        riadok: usize,
        id: String,
    },
    Hladaj(String),
    /// otvoriť správu doplnkov
    Sprava,
    Zavriet,
}

/// Odozva obrazovky.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OdozvaPrehladu {
    pub prikaz: Option<PrikazPrehladu>,
    pub prekresli: Option<Obdlznik>,
}

/// Zameranie navonok.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZameraniePrehladu {
    /// tlačidlo hlavičky: 0 = Hľadať, 1 = Spravovať doplnky
    Hlavicka(usize),
    /// riadok a id karty
    Karta(usize, Option<String>),
    /// okno žánrov riadku, zameraný žáner (`None` = všetky)
    Zanre(usize, Option<String>),
}

#[derive(Debug, Clone, PartialEq)]
enum Stav {
    Nacitava,
    Polozky(Vec<KartaDoplnku>, bool),
    Chyba,
}

#[derive(Debug, Clone)]
struct Riadok {
    r: RiadokKatalogu,
    zaner: Option<String>,
    stav: Stav,
    i: usize,
    prvy: usize,
}

impl Riadok {
    fn novy(r: RiadokKatalogu) -> Riadok {
        Riadok { r, zaner: None, stav: Stav::Nacitava, i: 0, prvy: 0 }
    }

    fn polozky(&self) -> &[KartaDoplnku] {
        match &self.stav {
            Stav::Polozky(v, _) => v,
            _ => &[],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Zona {
    Hlavicka(usize),
    Riadky,
    Zanre(usize),
}

fn ocisti(t: &str) -> String {
    t.chars().filter(|c| !c.is_control()).collect()
}

const POLE_HLADANIA: Pole = Pole {
    nadpis: "doplnky.hladat_nadpis",
    navod: Some("iptv.stanice.hladat_navod"),
    napoveda: None,
    klavesnica: DruhKlavesnice::Text,
    skryte: false,
    povinne: true,
    udaje: false,
    potvrdit: "iptv.stanice.hladat",
    spat: "s3.spat_zrusit",
};

/// Prehľad katalógov doplnkov.
#[derive(Debug, Clone)]
pub struct PrehladDoplnkov {
    /// H62: verzia obrazu – nová pri každej zmene, ktorá môže zmeniť obraz ([`PrehladDoplnkov::verzia_obrazu`])
    verzia: u64,
    stupnica: StupnicaTv,
    /// H116: šírka vzorového názvu v reze názvu karty – najužší stĺpec karty (zmeraná raz pri vzniku)
    sirka_vzoru: f32,
    katalogy: Vec<Riadok>,
    vysledky: Option<(String, Vec<Riadok>)>,
    zona: Zona,
    riadok: usize,
    prvy_riadok: usize,
    ziadane: BTreeSet<ZiadostRiadku>,
    plagaty: BTreeMap<(bool, usize, String), Plagat>,
    ziadane_plagaty: BTreeSet<(bool, usize, String)>,
    hladanie: Option<Box<ZadanieTextu>>,
    /// ľavý okraj obsahu (za ľavým menu – `nastav_lavy_okraj`)
    lavy: f32,
    /// zameranie v obsahu (nie v ľavom menu) – [`Self::nastav_aktivny`]
    aktivny: bool,
    /// Hľadať · Spravovať v hlavičke – [`Self::nastav_tlacidla_hlavicky`]
    tlacidla_hlavicky: bool,
    /// H57: časti poslednej oblasti `prekresli` (prázdne = celá oblasť) – [`PrehladDoplnkov::casti_prekreslenia`]
    casti: Vec<Obdlznik>,
}

impl PrehladDoplnkov {
    /// H62 (A 7488953200): verzia obrazu – mení sa pri každej udalosti a nastavení, ktoré môžu zmeniť obraz.
    /// Hostiteľ si pri odchode do zásobníka uloží obraz s verziou; pri návrate s rovnakou verziou ho len prenesie.
    pub fn verzia_obrazu(&self) -> u64 {
        self.verzia
    }

    /// Hľadať a Spravovať doplnky sú v ľavom menu – hlavička bez tlačidiel ([`Self::nastav_tlacidla_hlavicky`]).
    fn s_menu(&self) -> bool {
        !self.tlacidla_hlavicky
    }

    /// Tlačidlá Hľadať · Spravovať doplnky v hlavičke (predvolene áno). Hostiteľ s ľavým menu ich vypne – v menu
    /// sú tie isté položky (žiadosť A 7. 12., H53); hľadanie potom otvorí [`Self::otvor_hladanie`].
    pub fn nastav_tlacidla_hlavicky(&mut self, ano: bool) {
        self.verzia = crate::domov::nova_verzia();
        self.tlacidla_hlavicky = ano;
        if !ano && matches!(self.zona, Zona::Hlavicka(_)) && !self.riadky().is_empty() {
            self.zona = Zona::Riadky;
            self.posun();
        }
    }

    /// Otvorí hľadanie (položka Hľadať v ľavom menu – žiadosť A 7. 12., H53); zameranie v obsahu ostane, takže po
    /// zrušení je obrazovka ako predtým.
    pub fn otvor_hladanie(&mut self) -> OdozvaPrehladu {
        self.verzia = crate::domov::nova_verzia();
        self.hladanie =
            Some(Box::new(ZadanieTextu::nove(self.stupnica, POLE_HLADANIA, None).s_vychodom_vlavo()));
        OdozvaPrehladu { prikaz: None, prekresli: self.cela() }
    }

    /// Zameranie je v obsahu. Hostiteľ dá `false`, keď je zamerané ľavé menu – obsah sa potom kreslí bez rámika
    /// a akcentovej plochy zamerania (na obrazovke je len jedno zameranie, v menu – žiadosť A 7. 12., H53). Vracia,
    /// či sa stav zmenil (vtedy prekresliť celý obsah).
    pub fn nastav_aktivny(&mut self, aktivny: bool) -> bool {
        self.verzia = crate::domov::nova_verzia();
        let zmena = self.aktivny != aktivny;
        self.aktivny = aktivny;
        zmena
    }

    /// Ľavý okraj obsahu – za ľavým menu (`LaveMenu::sirka`); predvolene okraj bezpečnej plochy.
    pub fn nastav_lavy_okraj(&mut self, x: f32) {
        // rovnaký okraj: obraz aj verzia ostanú (hostiteľ ho volá po každej zmene obrazovky – F 7490904498)
        let x = x.max(self.stupnica.akcia_x());
        if x == self.lavy {
            return;
        }
        self.verzia = crate::domov::nova_verzia();
        self.lavy = x;
        self.posun();
    }

    /// Nový prehľad s riadkami katalógov (zameraná prvá karta prvého riadku, bez katalógov Hľadať).
    pub fn novy(st: StupnicaTv, katalogy: Vec<RiadokKatalogu>) -> PrehladDoplnkov {
        let katalogy: Vec<Riadok> = katalogy
            .into_iter()
            .map(|r| {
                Riadok::novy(RiadokKatalogu {
                    nazov: ocisti(&r.nazov),
                    zanre: r.zanre.iter().map(|z| ocisti(z)).collect(),
                    ..r
                })
            })
            .collect();
        let zona = if katalogy.is_empty() { Zona::Hlavicka(0) } else { Zona::Riadky };
        PrehladDoplnkov {
            verzia: crate::domov::nova_verzia(),
            stupnica: st,
            katalogy,
            vysledky: None,
            zona,
            riadok: 0,
            prvy_riadok: 0,
            ziadane: BTreeSet::new(),
            plagaty: BTreeMap::new(),
            ziadane_plagaty: BTreeSet::new(),
            hladanie: None,
            lavy: st.okraj_x(),
            sirka_vzoru: crate::s3::kniznica::sirka_vzoru(&st),
            aktivny: true,
            tlacidla_hlavicky: true,
            casti: Vec::new(),
        }
    }

    pub fn stupnica(&self) -> &StupnicaTv {
        &self.stupnica
    }

    /// Ukazujú sa výsledky hľadania?
    pub fn vysledky(&self) -> bool {
        self.vysledky.is_some()
    }

    pub fn hladanie(&self) -> Option<&ZadanieTextu> {
        self.hladanie.as_deref()
    }

    pub fn pocet_plagatov(&self) -> usize {
        self.plagaty.len()
    }

    fn riadky(&self) -> &[Riadok] {
        match &self.vysledky {
            Some((_, v)) => v,
            None => &self.katalogy,
        }
    }

    fn riadky_mut(&mut self) -> &mut Vec<Riadok> {
        match &mut self.vysledky {
            Some((_, v)) => v,
            None => &mut self.katalogy,
        }
    }

    pub fn zameranie(&self) -> ZameraniePrehladu {
        match self.zona {
            Zona::Hlavicka(i) => ZameraniePrehladu::Hlavicka(i),
            Zona::Riadky => {
                let r = self.riadky().get(self.riadok);
                ZameraniePrehladu::Karta(
                    self.riadok,
                    r.and_then(|r| r.polozky().get(r.i)).map(|k| k.id.clone()),
                )
            }
            Zona::Zanre(z) => {
                let r = &self.riadky()[self.riadok];
                ZameraniePrehladu::Zanre(self.riadok, z.checked_sub(1).map(|i| r.r.zanre[i].clone()))
            }
        }
    }

    // ------------------------------------------------------------------------------------- rozloženie

    fn hlavicka_h(&self) -> f32 {
        let st = &self.stupnica;
        st.text.velkost * (1.0 - 2.0 * DOLE) + st.rozmer(16.0)
    }

    fn hore(&self) -> f32 {
        self.stupnica.akcia_y() + self.hlavicka_h() + self.stupnica.rozmer(28.0)
    }

    /// Rozmery karty riadku (šírka, výška) a výška celého riadku s nadpisom a textami pod kartami (H116: dva
    /// riadky názvu a rok).
    fn rozmery_riadku(&self, tvar: TvarKarty) -> (f32, f32, f32) {
        let st = &self.stupnica;
        let (w, h) = tvar.rozmery();
        let (w, h) = (st.rozmer(w), st.rozmer(h));
        let nadpis = rozstup_riadkov(st.text) + st.rozmer(8.0);
        let pod = prvky_tv::TextyKarty::vyska_pod_kartou(st.nazov_karty(), st.rok_karty(), h);
        (w, h, nadpis + h * 1.025 + 12.0 + pod + st.rozmer(12.0))
    }

    /// H116: šírka stĺpca karty – karta v jeho strede, názov (bežný v jednom riadku) v celej šírke; vypočíta sa
    /// raz pri novej stupnici ([`Self::novy`]).
    fn stlpec_riadku(&self, tvar: TvarKarty) -> f32 {
        self.rozmery_riadku(tvar).0.max(self.sirka_vzoru)
    }

    /// H116: krok kariet v riadku a posun karty v jej stĺpci.
    fn krok_riadku(&self, tvar: TvarKarty) -> (f32, f32) {
        let sw = self.stlpec_riadku(tvar);
        (sw + self.stupnica.rozmer(MEDZERA_KARIET), ((sw - self.rozmery_riadku(tvar).0) / 2.0).round())
    }

    /// Viditeľné riadky (index, horný okraj).
    fn viditelne_riadky(&self) -> Vec<(usize, f32)> {
        let mut v = Vec::new();
        let mut y = self.hore();
        for i in self.prvy_riadok..self.riadky().len() {
            let (_, _, rh) = self.rozmery_riadku(self.riadky()[i].r.tvar);
            if y + rh > H - self.stupnica.akcia_y() + 0.5 && !v.is_empty() {
                break;
            }
            v.push((i, y));
            y += rh;
        }
        v
    }

    /// Ďalší riadok pod viditeľnými (index, horný okraj) – vykuká dole ako na Domove: náznak, že zoznam pokračuje
    /// (vlastník 5. 12.). Kreslí sa z neho nadpis (len v bezpečnej ploche) a vrch kariet bez textov.
    fn naznaceny_riadok(&self) -> Option<(usize, f32)> {
        let v = self.viditelne_riadky();
        let &(i, y) = v.last()?;
        let (_, _, rh) = self.rozmery_riadku(self.riadky()[i].r.tvar);
        let st = &self.stupnica;
        // najviac o medzeru za riadkom (bez textov) vyššie, aby sa nadpis zmestil do bezpečnej plochy
        let y = (y + rh).min(H - st.akcia_y() - HORE * st.text.velkost).max(y + rh - st.rozmer(12.0) - 12.0);
        let n = i + 1;
        (n < self.riadky().len() && y + rozstup_riadkov(st.text) + st.rozmer(8.0) < H).then_some((n, y))
    }

    /// Viditeľné riadky a pod nimi naznačený (údaje a plagáty sa pýtajú aj preň).
    fn riadky_s_naznakom(&self) -> Vec<usize> {
        let mut v: Vec<usize> = self.viditelne_riadky().into_iter().map(|(i, _)| i).collect();
        v.extend(self.naznaceny_riadok().map(|(i, _)| i));
        v
    }

    fn kariet_v_riadku(&self, tvar: TvarKarty) -> usize {
        let (krok, _) = self.krok_riadku(tvar);
        (((pravy(&self.stupnica) - self.lavy + self.stupnica.rozmer(MEDZERA_KARIET)) / krok).floor() as usize)
            .max(1)
    }

    fn posun(&mut self) {
        // riadok: aby zameraný bol viditeľný
        if self.riadok < self.prvy_riadok {
            self.prvy_riadok = self.riadok;
        }
        while !self.viditelne_riadky().iter().any(|&(i, _)| i == self.riadok)
            && self.prvy_riadok < self.riadok
        {
            self.prvy_riadok += 1;
        }
        // karta v riadku
        let riadok = self.riadok;
        if let Some(tvar) = self.riadky().get(riadok).map(|r| r.r.tvar) {
            let n = self.kariet_v_riadku(tvar);
            if let Some(r) = self.riadky_mut().get_mut(riadok) {
                if r.i < r.prvy {
                    r.prvy = r.i;
                } else if r.i >= r.prvy + n {
                    r.prvy = r.i + 1 - n;
                }
            }
        }
    }

    // ------------------------------------------------------------------------------------- údaje

    /// Riadky katalógov, ktoré treba načítať (viditeľné, prvá strana alebo ďalšia pri konci) – každý raz.
    pub fn potrebne_riadky(&mut self) -> Vec<ZiadostRiadku> {
        self.verzia = crate::domov::nova_verzia();
        if self.vysledky.is_some() {
            return Vec::new();
        }
        let mut v = Vec::new();
        for i in self.riadky_s_naznakom() {
            let r = &self.katalogy[i];
            let z = match &r.stav {
                Stav::Nacitava => Some(ZiadostRiadku { riadok: i, zaner: r.zaner.clone(), od: 0 }),
                Stav::Polozky(p, false) if r.r.strankovany && r.i + PRED_KONCOM >= p.len() => {
                    Some(ZiadostRiadku { riadok: i, zaner: r.zaner.clone(), od: p.len() })
                }
                _ => None,
            };
            if let Some(z) = z
                && self.ziadane.insert(z.clone())
            {
                v.push(z);
            }
        }
        v
    }

    /// H42 (A): zabudne, ktoré obrázky si už vypýtala – ďalšie `potrebne_*` vráti **všetky** chýbajúce viditeľné
    /// (a najbližšie) v poradí obrazovky; hostiteľ (služba plagátov KLÍČA) tak dostane celý zoznam s prioritou
    /// a zruší, čo už nie je potrebné. Obrázky, ktoré už má, ostanú.
    pub fn zabudni_ziadosti(&mut self) {
        self.verzia = crate::domov::nova_verzia();
        self.ziadane_plagaty.clear();
    }

    /// Plagáty viditeľných kariet – každý raz.
    pub fn potrebne_plagaty(&mut self) -> Vec<(bool, usize, String)> {
        self.verzia = crate::domov::nova_verzia();
        let vys = self.vysledky.is_some();
        let mut v = Vec::new();
        for i in self.riadky_s_naznakom() {
            let r = &self.riadky()[i];
            let n = self.kariet_v_riadku(r.r.tvar);
            for k in r.polozky().iter().skip(r.prvy).take(n + 1).filter(|k| k.plagat) {
                let kl = (vys, i, k.id.clone());
                if !self.plagaty.contains_key(&kl) && !self.ziadane_plagaty.contains(&kl) {
                    v.push(kl);
                }
            }
        }
        self.ziadane_plagaty.extend(v.iter().cloned());
        v
    }

    /// H65 (A 7491027490): plagáty na **predčítanie** (nižšia priorita; hostiteľ prvé berie aj zo siete, ďalšie
    /// len z karty do RAM) – v poradí blízkosti: vo viditeľných riadkoch ďalšia šírka obrazovky za kartami
    /// z [`Self::potrebne_plagaty`], prvé karty dvoch riadkov pod nimi a riadku nad, potom druhá šírka obrazovky
    /// a ďalšie dva riadky pod. Bez tých, čo už sú alebo sú vypýtané; nič nemení.
    pub fn predcitanie_plagatov(&self) -> Vec<(bool, usize, String)> {
        let vys = self.vysledky.is_some();
        let riadky = self.riadky();
        let viditelne = self.riadky_s_naznakom();
        let Some(&posledny) = viditelne.iter().max() else { return Vec::new() };
        let mut v: Vec<(bool, usize, String)> = Vec::new();
        let mut pridaj = |i: usize, od: usize, n: usize| {
            let Some(r) = riadky.get(i) else { return };
            for k in r.polozky().iter().skip(od).take(n).filter(|k| k.plagat) {
                let kl = (vys, i, k.id.clone());
                if !self.plagaty.contains_key(&kl) && !self.ziadane_plagaty.contains(&kl) && !v.contains(&kl)
                {
                    v.push(kl);
                }
            }
        };
        let n_riadku = |i: usize| riadky.get(i).map_or(0, |r| self.kariet_v_riadku(r.r.tvar));
        // 1. ďalšia šírka obrazovky vo viditeľných riadkoch, dva riadky pod a riadok nad
        for &i in &viditelne {
            let (prvy, n) = (riadky[i].prvy, n_riadku(i));
            pridaj(i, prvy + n + 1, n);
        }
        for i in posledny + 1..=posledny + 2 {
            pridaj(i, riadky.get(i).map_or(0, |r| r.prvy), n_riadku(i) + 1);
        }
        if let Some(i) = self.prvy_riadok.checked_sub(1) {
            pridaj(i, riadky.get(i).map_or(0, |r| r.prvy), n_riadku(i) + 1);
        }
        // 2. druhá šírka obrazovky a ďalšie dva riadky pod (z karty – H65)
        for &i in &viditelne {
            let (prvy, n) = (riadky[i].prvy, n_riadku(i));
            pridaj(i, prvy + 2 * n + 1, n);
        }
        for i in posledny + 3..=posledny + 4 {
            pridaj(i, riadky.get(i).map_or(0, |r| r.prvy), n_riadku(i) + 1);
        }
        v
    }

    fn cela(&self) -> Option<Obdlznik> {
        Some(Obdlznik::novy(0.0, 0.0, self.stupnica.sirka_plochy, H))
    }

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostPrehladu) -> OdozvaPrehladu {
        self.verzia = crate::domov::nova_verzia();
        self.casti.clear();
        let nic = OdozvaPrehladu::default();
        match u {
            UdalostPrehladu::Kluc(k) if self.hladanie.is_some() => {
                let z = self.hladanie.as_mut().expect("hľadanie");
                match z.udalost(UdalostZadania::Kluc(k)) {
                    OdozvaZadania::Nic => nic,
                    OdozvaZadania::Prekresli(o) => OdozvaPrehladu { prikaz: None, prekresli: Some(o) },
                    OdozvaZadania::Hotovo(t) => {
                        self.hladanie = None;
                        self.vysledky = Some((t.clone(), Vec::new()));
                        self.zona = Zona::Hlavicka(0);
                        self.riadok = 0;
                        self.prvy_riadok = 0;
                        OdozvaPrehladu { prikaz: Some(PrikazPrehladu::Hladaj(t)), prekresli: self.cela() }
                    }
                    OdozvaZadania::Spat => {
                        self.hladanie = None;
                        OdozvaPrehladu { prikaz: None, prekresli: self.cela() }
                    }
                }
            }
            UdalostPrehladu::Kluc(k) => self.kluc(k),
            UdalostPrehladu::Polozky { ziadost, polozky, koniec } => {
                self.ziadane.remove(&ziadost);
                let Some(r) = self.katalogy.get_mut(ziadost.riadok) else { return nic };
                if r.zaner != ziadost.zaner {
                    return nic;
                }
                let polozky: Vec<KartaDoplnku> = polozky
                    .into_iter()
                    .map(|k| KartaDoplnku { nazov: ocisti(&k.nazov), rok: k.rok.map(|r| ocisti(&r)), ..k })
                    .collect();
                match &mut r.stav {
                    Stav::Polozky(v, k) if ziadost.od > 0 && ziadost.od == v.len() => {
                        v.extend(polozky);
                        *k = koniec;
                    }
                    _ if ziadost.od == 0 => r.stav = Stav::Polozky(polozky, koniec),
                    _ => return nic,
                }
                if self.vysledky.is_none() && self.hladanie.is_none() {
                    OdozvaPrehladu { prikaz: None, prekresli: self.cela() }
                } else {
                    nic
                }
            }
            UdalostPrehladu::Chyba(ziadost) => {
                self.ziadane.remove(&ziadost);
                if let Some(r) = self.katalogy.get_mut(ziadost.riadok)
                    && r.zaner == ziadost.zaner
                    && ziadost.od == 0
                {
                    r.stav = Stav::Chyba;
                }
                if self.vysledky.is_none() {
                    OdozvaPrehladu { prikaz: None, prekresli: self.cela() }
                } else {
                    nic
                }
            }
            UdalostPrehladu::Plagat { vysledky, riadok, id, plagat } => {
                let kl = (vysledky, riadok, id);
                self.ziadane_plagaty.remove(&kl);
                self.plagaty.insert(kl, plagat);
                if self.plagaty.len() > NAJVIAC_PLAGATOV {
                    let vys = self.vysledky.is_some();
                    let mut viditelne = BTreeSet::new();
                    for (i, _) in self.viditelne_riadky() {
                        let r = &self.riadky()[i];
                        let n = self.kariet_v_riadku(r.r.tvar);
                        for k in r.polozky().iter().skip(r.prvy).take(n + 1) {
                            viditelne.insert((vys, i, k.id.clone()));
                        }
                    }
                    self.plagaty.retain(|k, _| viditelne.contains(k));
                }
                if self.hladanie.is_none() {
                    OdozvaPrehladu { prikaz: None, prekresli: self.cela() }
                } else {
                    nic
                }
            }
            UdalostPrehladu::Vysledky(v) => {
                let Some((_, riadky)) = &mut self.vysledky else { return nic };
                *riadky = v
                    .into_iter()
                    .map(|(r, p)| Riadok {
                        stav: Stav::Polozky(
                            p.into_iter()
                                .map(|k| KartaDoplnku {
                                    nazov: ocisti(&k.nazov),
                                    rok: k.rok.map(|r| ocisti(&r)),
                                    ..k
                                })
                                .collect(),
                            true,
                        ),
                        ..Riadok::novy(RiadokKatalogu {
                            nazov: ocisti(&r.nazov),
                            zanre: Vec::new(),
                            strankovany: false,
                            ..r
                        })
                    })
                    .collect();
                if self.zona == Zona::Hlavicka(0) && !riadky.is_empty() {
                    self.zona = Zona::Riadky;
                }
                OdozvaPrehladu { prikaz: None, prekresli: self.cela() }
            }
            UdalostPrehladu::TvarRiadku { vysledky, riadok, tvar } => {
                if vysledky != self.vysledky.is_some() {
                    return nic;
                }
                let Some(r) = self.riadky_mut().get_mut(riadok) else { return nic };
                if r.r.tvar == tvar {
                    return nic;
                }
                r.r.tvar = tvar;
                // iná výška riadku a počet kariet – zameranie musí ostať viditeľné
                self.posun();
                OdozvaPrehladu { prikaz: None, prekresli: self.cela() }
            }
        }
    }

    fn kluc(&mut self, k: Kluc) -> OdozvaPrehladu {
        let nic = OdozvaPrehladu::default();
        let cela = OdozvaPrehladu { prikaz: None, prekresli: self.cela() };
        match self.zona {
            // s ľavým menu sú Hľadať a Spravovať v menu – hlavička nemá tlačidlá
            Zona::Hlavicka(_) if self.s_menu() => match k {
                Kluc::Dole if !self.riadky().is_empty() => {
                    self.zona = Zona::Riadky;
                    self.posun();
                    cela
                }
                Kluc::Spat => self.spat(),
                _ => nic,
            },
            Zona::Hlavicka(i) => match k {
                Kluc::Vlavo if i > 0 => {
                    self.zona = Zona::Hlavicka(0);
                    cela
                }
                Kluc::Vpravo if i == 0 && self.vysledky.is_none() => {
                    self.zona = Zona::Hlavicka(1);
                    cela
                }
                Kluc::Dole if !self.riadky().is_empty() => {
                    self.zona = Zona::Riadky;
                    self.posun();
                    cela
                }
                Kluc::Ok if i == 0 => {
                    self.hladanie = Some(Box::new(
                        ZadanieTextu::nove(self.stupnica, POLE_HLADANIA, None).s_vychodom_vlavo(),
                    ));
                    cela
                }
                Kluc::Ok => OdozvaPrehladu { prikaz: Some(PrikazPrehladu::Sprava), prekresli: None },
                Kluc::Spat => self.spat(),
                _ => nic,
            },
            Zona::Zanre(z) => {
                let n = self.riadky()[self.riadok].r.zanre.len() + 1;
                match k {
                    Kluc::Hore if z > 0 => {
                        self.zona = Zona::Zanre(z - 1);
                        cela
                    }
                    Kluc::Dole if z + 1 < n => {
                        self.zona = Zona::Zanre(z + 1);
                        cela
                    }
                    Kluc::Ok => {
                        let riadok = self.riadok;
                        let r = &mut self.katalogy[riadok];
                        let zaner = z.checked_sub(1).map(|i| r.r.zanre[i].clone());
                        if zaner != r.zaner {
                            r.zaner = zaner;
                            r.stav = Stav::Nacitava;
                            r.i = 0;
                            r.prvy = 0;
                        }
                        self.zona = Zona::Riadky;
                        cela
                    }
                    Kluc::Spat => {
                        self.zona = Zona::Riadky;
                        cela
                    }
                    _ => nic,
                }
            }
            Zona::Riadky => {
                let riadok = self.riadok;
                let pocet = self.riadky()[riadok].polozky().len();
                let i = self.riadky()[riadok].i;
                let pred = self.stav_posunu();
                match k {
                    Kluc::Vlavo if i > 0 => {
                        self.riadky_mut()[riadok].i = i - 1;
                        self.posun();
                        self.zmena_v_riadkoch(pred)
                    }
                    Kluc::Vpravo if i + 1 < pocet => {
                        self.riadky_mut()[riadok].i = i + 1;
                        self.posun();
                        self.zmena_v_riadkoch(pred)
                    }
                    Kluc::Hore if riadok > 0 => {
                        self.riadok -= 1;
                        self.posun();
                        self.zmena_v_riadkoch(pred)
                    }
                    Kluc::Hore if !self.s_menu() => {
                        self.zona = Zona::Hlavicka(0);
                        cela
                    }
                    Kluc::Dole if riadok + 1 < self.riadky().len() => {
                        self.riadok += 1;
                        self.posun();
                        self.zmena_v_riadkoch(pred)
                    }
                    // napísané písmeno skočí v riadku na ďalší titul, ktorý ním začína (vlastník 6. 12.,
                    // `tv::zoznam`)
                    k if pocet > 0 && crate::zoznam::je_skok(k) => {
                        let mena = self.riadky()[riadok].polozky().iter().map(|p| p.nazov.as_str());
                        match crate::zoznam::skok(mena, i, k) {
                            Some(ni) if ni != i => {
                                self.riadky_mut()[riadok].i = ni;
                                self.posun();
                                self.zmena_v_riadkoch(pred.clone())
                            }
                            _ => nic,
                        }
                    }
                    // H41: v riadku o stranu (CH±, Page Up / Page Down – karty na obrazovke) a prvý / posledný
                    // titul (Home / End; na konci načítaných sa vypýta ďalšia strana) – `tv::zoznam`
                    k if crate::zoznam::je_presun(k) => {
                        let tvar = self.riadky()[riadok].r.tvar;
                        match crate::zoznam::presun(k, i, pocet, self.kariet_v_riadku(tvar)) {
                            Some(ni) if ni != i => {
                                self.riadky_mut()[riadok].i = ni;
                                self.posun();
                                self.zmena_v_riadkoch(pred.clone())
                            }
                            _ => nic,
                        }
                    }
                    Kluc::Ok if pocet > 0 => OdozvaPrehladu {
                        prikaz: Some(PrikazPrehladu::Otvor {
                            vysledky: self.vysledky.is_some(),
                            riadok,
                            id: self.riadky()[riadok].polozky()[i].id.clone(),
                        }),
                        prekresli: None,
                    },
                    Kluc::Ponuka if self.vysledky.is_none() && !self.katalogy[riadok].r.zanre.is_empty() => {
                        let r = &self.katalogy[riadok];
                        let z = r
                            .zaner
                            .as_ref()
                            .and_then(|z| r.r.zanre.iter().position(|x| x == z))
                            .map_or(0, |i| i + 1);
                        self.zona = Zona::Zanre(z);
                        cela
                    }
                    Kluc::Spat => self.spat(),
                    _ => nic,
                }
            }
        }
    }

    /// Stav pred pohybom v riadkoch: prvý viditeľný riadok, zameraný riadok, karta v ňom a prvé karty riadkov.
    fn stav_posunu(&self) -> (usize, usize, usize, Vec<usize>) {
        let r = self.riadky();
        (
            self.prvy_riadok,
            self.riadok,
            r.get(self.riadok).map_or(0, |x| x.i),
            r.iter().map(|x| x.prvy).collect(),
        )
    }

    /// H57: po pohybe v riadkoch bez posunu sa mení len stará a nová karta a pásy nadpisov ich riadkov (celý
    /// názov zameranej karty vpravo) – časti; pri posune celá obrazovka ako doteraz.
    fn zmena_v_riadkoch(&mut self, pred: (usize, usize, usize, Vec<usize>)) -> OdozvaPrehladu {
        let cela = OdozvaPrehladu { prikaz: None, prekresli: self.cela() };
        let prvy: Vec<usize> = self.riadky().iter().map(|x| x.prvy).collect();
        if pred.0 != self.prvy_riadok || pred.3 != prvy {
            return cela;
        }
        let nove = (self.riadok, self.riadky().get(self.riadok).map_or(0, |x| x.i));
        let casti = [
            self.kresba_karty(pred.1, pred.2, true),
            self.pas_nadpisu(pred.1),
            self.kresba_karty(nove.0, nove.1, true),
            self.pas_nadpisu(nove.0),
        ];
        let mut v: Vec<Obdlznik> = Vec::new();
        for o in casti {
            let Some(o) = o else { return cela };
            if !v.contains(&o) {
                v.push(o);
            }
        }
        let spolu = v.iter().skip(1).fold(v[0], |a, b| a.spoj(b));
        self.casti = v;
        OdozvaPrehladu { prikaz: None, prekresli: Some(spolu) }
    }

    /// Horný okraj viditeľného riadku `ri` (alebo naznačeného pod nimi).
    fn y_riadku(&self, ri: usize) -> Option<(f32, bool)> {
        self.viditelne_riadky()
            .into_iter()
            .map(|(i, y)| (i, y, false))
            .chain(self.naznaceny_riadok().map(|(i, y)| (i, y, true)))
            .find(|&(i, _, _)| i == ri)
            .map(|(_, y, n)| (y, n))
    }

    /// Pás nadpisu riadku `ri` na obrazovke.
    fn pas_nadpisu(&self, ri: usize) -> Option<Obdlznik> {
        let (y, _) = self.y_riadku(ri)?;
        Some(Obdlznik::novy(
            0.0,
            y - 8.0,
            self.stupnica.sirka_plochy,
            rozstup_riadkov(self.stupnica.text) + 16.0,
        ))
    }

    /// Kam karta `ki` riadku `ri` naozaj kreslí (aj texty pod ňou): zameraná so zväčšením, rámikom a tieňom.
    fn kresba_karty(&self, ri: usize, ki: usize, zamerana: bool) -> Option<Obdlznik> {
        let (y, _) = self.y_riadku(ri)?;
        let rd = self.riadky().get(ri)?;
        let st = &self.stupnica;
        let (_, h, rh) = self.rozmery_riadku(rd.r.tvar);
        let (krok, _) = self.krok_riadku(rd.r.tvar);
        let sw = self.stlpec_riadku(rd.r.tvar);
        let s = ki.checked_sub(rd.prvy)?;
        let x = self.lavy + s as f32 * krok;
        let ky = y + rozstup_riadkov(st.text) + st.rozmer(8.0) + h * 0.0125 + 12.0;
        let d = if zamerana { 56.0 } else { 4.0 };
        Some(Obdlznik::novy(x - d, ky - d, sw + 2.0 * d, (y + rh - ky) + 2.0 * d))
    }

    /// H57: časti poslednej oblasti `prekresli` – zmenené body ležia len v nich. Prázdne = celá oblasť. Platí do
    /// ďalšej udalosti.
    pub fn casti_prekreslenia(&self) -> &[Obdlznik] {
        &self.casti
    }

    /// H57 (A 7483156962 bod 3): nakreslí len oblasť `o` – výrez bod po bode rovnaký ako ten istý kus z
    /// [`Self::kresli`] (vráti skutočný obdĺžnik na celých obrazových bodoch a obraz).
    pub fn kresli_oblast(&self, v: &Vzhlad, mierka: f32, o: Obdlznik) -> (Obdlznik, Platno) {
        let k = self.kresli_s(v, mierka, Some(&[o]));
        crate::kreslenie::vyrez(&k, o)
    }

    /// H57: nakreslí naraz len časti `casti` a vráti výrez každej (ako [`Self::kresli_oblast`]).
    pub fn kresli_casti(&self, v: &Vzhlad, mierka: f32, casti: &[Obdlznik]) -> Vec<(Obdlznik, Platno)> {
        let k = self.kresli_s(v, mierka, Some(casti));
        casti.iter().map(|&o| crate::kreslenie::vyrez(&k, o)).collect()
    }

    /// Späť: z výsledkov na katalógy, inak zavrieť.
    fn spat(&mut self) -> OdozvaPrehladu {
        if self.vysledky.take().is_some() {
            self.zona = if self.katalogy.is_empty() { Zona::Hlavicka(0) } else { Zona::Riadky };
            self.riadok = 0;
            self.prvy_riadok = 0;
            self.posun();
            return OdozvaPrehladu { prikaz: None, prekresli: self.cela() };
        }
        OdozvaPrehladu { prikaz: Some(PrikazPrehladu::Zavriet), prekresli: None }
    }

    // ------------------------------------------------------------------------------------- kreslenie

    /// Obdĺžniky tlačidiel hlavičky (podľa šírky textov).
    fn tlacidla(&self, k: &Kreslic, j: texty::Jazyk) -> Vec<(Obdlznik, String)> {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        if self.s_menu() {
            // s ľavým menu sú Hľadať a Spravovať doplnky v menu (žiadosť A 7. 12., H53)
            return Vec::new();
        }
        let mut texty_tl = vec![texty::text(j, "iptv.stanice.hladat").to_string()];
        if self.vysledky.is_none() {
            texty_tl.push(texty::text(j, "doplnky.spravovat").to_string());
        }
        let mut x = self.lavy;
        texty_tl
            .into_iter()
            .map(|t| {
                let w = k.sirka(&t, st.text) + 2.0 * r(28.0);
                let o = Obdlznik::novy(x, st.akcia_y(), w, self.hlavicka_h());
                x += w + r(16.0);
                (o, t)
            })
            .collect()
    }

    /// Nakreslí obrazovku v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        self.kresli_s(v, mierka, None)
    }

    fn kresli_s(&self, v: &Vzhlad, mierka: f32, oblast: Option<&[Obdlznik]>) -> Kreslic {
        let mut k = Kreslic::novy(self.stupnica.sirka_plochy, H, mierka, v.tema.okolie);
        self.kresli_s_do(&mut k, v, oblast);
        k
    }

    /// H57 (A 7483156962 bod 6): nakreslí obrazovku do kresliča `k` (jeho mierka) – plátno a písmo (pamäť znakov) sa
    /// znova použijú, nová pamäť len pri inom rozmere. Bod po bode ako [`Self::kresli`].
    pub fn kresli_do(&self, k: &mut Kreslic, v: &Vzhlad) {
        k.priprav(self.stupnica.sirka_plochy, H, v.tema.okolie);
        self.kresli_s_do(k, v, None);
    }

    /// H57: ako [`Self::kresli_casti`], ale do kresliča `k` (bez novej pamäte).
    pub fn kresli_casti_do(
        &self,
        k: &mut Kreslic,
        v: &Vzhlad,
        casti: &[Obdlznik],
    ) -> Vec<(Obdlznik, Platno)> {
        k.priprav(self.stupnica.sirka_plochy, H, v.tema.okolie);
        self.kresli_s_do(k, v, Some(casti));
        casti.iter().map(|&o| crate::kreslenie::vyrez(k, o)).collect()
    }

    /// `oblast` = kresliť len prvky, ktoré do nej zasahujú (zvyšok plátna je len pozadie).
    fn kresli_s_do(&self, k: &mut Kreslic, v: &Vzhlad, oblast: Option<&[Obdlznik]>) {
        if let Some(z) = &self.hladanie {
            z.kresli_namiesto(k, v, oblast);
            return;
        }
        let dnu = |r: Obdlznik| oblast.is_none_or(|o| o.iter().any(|o| o.prekryva(&r)));
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        prvky_tv::pozadie_domova(k, t, PozadieDomova::Farebne, None, st.okraje);
        let x1 = pravy(&self.stupnica);
        // hlavička: tlačidlá, vpravo „Doplnky“ alebo „Výsledky: text“
        let tl = self.tlacidla(k, j);
        let v_hlavicke = dnu(Obdlznik::novy(
            0.0,
            0.0,
            self.stupnica.sirka_plochy,
            st.akcia_y() + self.hlavicka_h() + 24.0,
        ));
        for (i, (o, txt)) in tl.iter().enumerate().filter(|_| v_hlavicke) {
            let zam = self.aktivny && self.zona == Zona::Hlavicka(i);
            k.obdlznik(
                o.x,
                o.y,
                o.w,
                o.h,
                r(12.0),
                if zam { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha_vyssia },
            );
            k.text_v_strede(txt, o.x, o.w, zakladna_v_strede(o.y, o.h, st.text), st.text, t.text);
            if zam {
                prvky_tv::zameranie(k, t, o.x, o.y, o.w, o.h, r(12.0));
            }
        }
        let posledne = tl.last().map_or(self.lavy, |(o, _)| o.x + o.w);
        let vpravo = match &self.vysledky {
            Some((h, _)) => texty::text_s(j, "doplnky.vysledky", &[("text", h)]),
            None => texty::text(j, "doplnky.nadpis").to_string(),
        };
        let vpravo = skrat(k, &vpravo, x1 - posledne - r(48.0), st.text);
        if v_hlavicke {
            k.text_vpravo(
                &vpravo,
                x1,
                zakladna_v_strede(st.akcia_y(), self.hlavicka_h(), st.text),
                st.text,
                t.text_druhy,
            );
        }
        // riadky
        let riadky = self.riadky();
        if riadky.is_empty()
            && dnu(Obdlznik::novy(0.0, self.hore() - 8.0, self.stupnica.sirka_plochy, H - self.hore() + 8.0))
        {
            let kl = if self.vysledky.is_some() { "iptv.stanice.hladam" } else { "doplnky.ziadne_katalogy" };
            let mut y = self.hore() + HORE * st.text.velkost;
            for riadok in prvky_tv::zalom(k, texty::text(j, kl), x1 - self.lavy, st.text).iter().take(3) {
                k.text(riadok, self.lavy, y, st.text, t.text_druhy);
                y += rozstup_riadkov(st.text);
            }
        }
        let vys = self.vysledky.is_some();
        // okno žánrov stojí samo – riadky sa pod ním nekreslia
        // pod viditeľnými riadkami vykuká ďalší (naznak = true)
        let mut riadky_vidno: Vec<(usize, f32, bool)> = Vec::new();
        if !matches!(self.zona, Zona::Zanre(_)) {
            riadky_vidno.extend(self.viditelne_riadky().into_iter().map(|(i, y)| (i, y, false)));
            riadky_vidno.extend(self.naznaceny_riadok().map(|(i, y)| (i, y, true)));
        }
        for (ri, y, naznak) in riadky_vidno {
            let rd = &riadky[ri];
            let (w, h, _) = self.rozmery_riadku(rd.r.tvar);
            // nadpis riadku (so žánrom); naznačeného len vtedy, keď je jeho pás po výšku veľkých písmen v bezpečnej
            // ploche (ako merajú skúšky čitateľnosti)
            let mut nadpis = rd.r.nazov.clone();
            if let Some(z) = &rd.zaner {
                nadpis = format!("{nadpis} · {z}");
            }
            let pas =
                Obdlznik::novy(0.0, y - 8.0, self.stupnica.sirka_plochy, rozstup_riadkov(st.text) + 16.0);
            if (!naznak || y + HORE * st.text.velkost <= H - st.akcia_y()) && dnu(pas) {
                let nadpis = skrat(k, &nadpis, x1 - self.lavy, st.text);
                k.text(&nadpis, self.lavy, y + HORE * st.text.velkost, st.text, t.text);
                // H116 (vlastník 8. 12.: „netreba ho tam písať, názov je na posteri“): názov zameranej karty už nie
                // vpravo v pase nadpisu – celý je pod kartou (stĺpec širší ako karta, dva riadky)
            }
            let ky = y + rozstup_riadkov(st.text) + r(8.0) + h * 0.0125 + 12.0;
            // stav bez kariet: text v riadku; zameraný riadok má rámik okolo neho (vždy jedno zameranie)
            let stav_riadku = match &rd.stav {
                Stav::Nacitava => Some("s3.detail.nacitavam"),
                Stav::Chyba => Some("doplnky.chyba_katalogu"),
                Stav::Polozky(p, _) if p.is_empty() => Some("iptv.stanice.nic"),
                _ => None,
            };
            let (_, _, rh) = self.rozmery_riadku(rd.r.tvar);
            if let Some(kl) = stav_riadku.filter(|_| {
                !naznak && dnu(Obdlznik::novy(0.0, ky - 8.0, self.stupnica.sirka_plochy, y + rh - ky + 16.0))
            }) {
                let txt = texty::text(j, kl);
                let (tx, th) = (self.lavy + r(20.0), st.text.velkost * (1.0 - 2.0 * DOLE) + r(24.0));
                k.text(txt, tx, zakladna_v_strede(ky, th, st.text), st.text, t.text_druhy);
                if self.aktivny && self.zona == Zona::Riadky && ri == self.riadok {
                    let tw = k.sirka(txt, st.text) + r(40.0);
                    prvky_tv::zameranie(k, t, self.lavy, ky, tw, th, r(12.0));
                }
            }
            match &rd.stav {
                Stav::Nacitava | Stav::Chyba => {}
                Stav::Polozky(p, _) if p.is_empty() => {}
                Stav::Polozky(p, _) => {
                    let n = self.kariet_v_riadku(rd.r.tvar);
                    let (krok, posun) = self.krok_riadku(rd.r.tvar);
                    let sw = self.stlpec_riadku(rd.r.tvar);
                    for (s, (ki, karta)) in p.iter().enumerate().skip(rd.prvy).take(n + 1).enumerate() {
                        let sx = self.lavy + s as f32 * krok;
                        let x = sx + posun;
                        let cela_karta = s < n;
                        let kp = KartaPlagatu {
                            obraz: self.plagaty.get(&(vys, ri, karta.id.clone())).map(|p| p.obrazok()),
                            nazov: &karta.nazov,
                            podnazov: karta.rok.as_deref(),
                            priebeh: None,
                            stitky: [None, None],
                            tlmena: false,
                        };
                        let zam = self.aktivny
                            && !naznak
                            && self.zona == Zona::Riadky
                            && ri == self.riadok
                            && ki == rd.i;
                        if x > x1 {
                            continue;
                        }
                        let d = if zam { 56.0 } else { 4.0 };
                        if !dnu(Obdlznik::novy(sx - d, ky - d, sw + 2.0 * d, (y + rh - ky) + 2.0 * d)) {
                            continue;
                        }
                        let bez_textu = !cela_karta || naznak;
                        let texty = crate::s3::kniznica::texty_karty(st, sx, sw);
                        prvky_tv::karta_plagatu_v_stlpci(
                            k,
                            t,
                            &kp,
                            (x, ky, w, h),
                            st.popis,
                            texty,
                            zam,
                            bez_textu,
                        );
                    }
                }
            }
        }
        if let Zona::Zanre(z) = self.zona {
            self.kresli_zanre(k, v, z);
        }
    }

    fn kresli_zanre(&self, k: &mut Kreslic, v: &Vzhlad, zamerany: usize) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let rd = &self.katalogy[self.riadok];
        let mut polozky = vec![texty::text(j, "doplnky.vsetky_zanre").to_string()];
        polozky.extend(rd.r.zanre.iter().cloned());
        let p = r(32.0);
        let rh = st.text.velkost * (HORE - DOLE) + r(20.0);
        let nadpis_h = rozstup_riadkov(st.text) + r(8.0);
        let w = r(560.0).min(self.stupnica.sirka_plochy - 2.0 * self.stupnica.akcia_x());
        let max_h = H - 2.0 * st.akcia_y();
        let vidno = (((max_h - 2.0 * p - nadpis_h) / rh).floor() as usize).max(1).min(polozky.len());
        let h = 2.0 * p + nadpis_h + vidno as f32 * rh;
        let (x, y) = (pravy(&self.stupnica) - w, ((H - h) / 2.0).max(st.akcia_y()));
        prvky_tv::panel(k, t, x, y, w, h, None, st.text);
        let nadpis = skrat(k, texty::text(j, "doplnky.zaner"), w - 2.0 * p, st.text);
        k.text(&nadpis, x + p, y + p + HORE * st.text.velkost, st.text, t.text_druhy);
        let prvy = zamerany.saturating_sub(vidno - 1);
        for (n, (i, txt)) in polozky.iter().enumerate().skip(prvy).take(vidno).enumerate() {
            let ry = y + p + nadpis_h + n as f32 * rh;
            let zam = i == zamerany;
            let (bx, bw, bh) = (x + p - r(12.0), w - 2.0 * p + r(24.0), rh - r(4.0));
            if zam {
                k.obdlznik(bx, ry, bw, bh, r(12.0), zmiesaj(t.plocha_vyssia, t.akcent, 70));
            }
            let vybrany = match &rd.zaner {
                None => i == 0,
                Some(z) => i > 0 && rd.r.zanre[i - 1] == *z,
            };
            if vybrany {
                k.obdlznik(bx + r(4.0), ry + bh * 0.2, r(5.0), bh * 0.6, r(2.0), t.akcent);
            }
            let txt = skrat(k, txt, bw - r(48.0), st.text);
            k.text(&txt, bx + r(24.0), zakladna_v_strede(ry, bh, st.text), st.text, t.text);
            if zam {
                prvky_tv::zameranie(k, t, bx, ry, bw, bh, r(12.0));
            }
        }
    }
}
