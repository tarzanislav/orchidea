//! **„Čo je nové“ po aktualizácii** (fronta C bod 6; posudok Fable 25. 12.: „Čo je nové po aktualizácii, jednou
//! obrazovkou“). Po aktualizácii systému hostiteľ raz ukáže okno s novinkami vydaní, ktoré ešte nevidel (posledné
//! videné vydanie si pamätá na karte – hostiteľ); OK alebo Späť ho zavrie.
//!
//! Novinky sú v programe (cs/sk/en) – nič sa nesťahuje. Nové vydanie = nová položka na začiatku [`VYDANIA`]
//! (identifikátor je dátum vydania `RRRR-MM-DD`; viac aktualizácií v jeden deň = jedno vydanie). Krátke vety pre
//! rodinu, nie pre znalca: čo sa dá robiť, nie ako je to urobené.

use crate::kreslenie::Vzhlad;
use crate::napoveda::{self, Tlacidlo};
use crate::navigacia::Obdlznik;
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use orchidea_pismo::{DOLE, HORE};
use orchidea_vzhlad::ikony::Ikona;
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{R_VELKE, StupnicaTv};
use orchidea_vzhlad::prvky_tv;

/// Výška plochy obrazovky TV v bodoch návrhu.
const H: f32 = 1080.0;

/// **Zapojenie (Domov):** okno noviniek nad Domovom pod tmavou clonou – celý obraz (ako okno predpovede).
pub fn kresli_nad_domovom(d: &crate::domov::Domov, v: &Vzhlad, mierka: f32, okno: &OknoNoviniek) -> Kreslic {
    let mut k = crate::kreslenie::domov(d, v, mierka);
    k.clona(0.0, 0.0, d.stupnica().sirka_plochy, H, orchidea_vzhlad::tema::CLONA_OBRAZU, 200);
    // Domov pod tmavou clonou nie je na čítanie – meria sa len okno
    if let Some(m) = k.merania.as_mut() {
        m.clear();
    }
    let st = *d.stupnica();
    okno.kresli(&mut k, v, &st, st.sirka_plochy);
    k
}

/// Jedna novinka: ikona a veta v troch jazykoch (cs, sk, en).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Novinka {
    pub ikona: Ikona,
    pub cs: &'static str,
    pub sk: &'static str,
    pub en: &'static str,
}

impl Novinka {
    pub fn text(&self, j: Jazyk) -> &'static str {
        match j {
            Jazyk::Cs => self.cs,
            Jazyk::Sk => self.sk,
            Jazyk::En => self.en,
        }
    }
}

/// Vydanie systému s novinkami; `id` = dátum vydania `RRRR-MM-DD` (porovnáva sa ako text).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vydanie {
    pub id: &'static str,
    pub novinky: &'static [Novinka],
}

/// Vydania od najnovšieho. **Pri zlúčení do aktualizácie pre používateľa doplní A** novinky ostatných vlákien
/// (Rádiá, Moje médiá, klávesnica Kinovne, zvuk a titulky IPTV …) – len tie, ktoré v aktualizácii naozaj sú.
pub const VYDANIA: &[Vydanie] = &[
    // H482: aktualizácia H (27. 12. 2026) – vety pre rodinu (časovač vypnutia a predpoveď počasia sú už vo vydaní
    // 2026-12-25); poslednú (rádiá) A zmaže, ak vetva rádií nie je zlúčená. Najviac 7 – na prvú obrazovku okna.
    Vydanie {
        id: "2026-12-27",
        novinky: &[
            Novinka {
                ikona: Ikona::Znova,
                cs: "Krabička se aktualizuje sama. Novou verzi lze nainstalovat hned tlačítkem Nainstalovat teď ve Stavu krabičky.",
                sk: "Krabička sa aktualizuje sama. Novú verziu možno nainštalovať hneď tlačidlom Nainštalovať teraz v Stave krabičky.",
                en: "The box updates itself. A new version can be installed right away with Install now in Box status.",
            },
            Novinka {
                ikona: Ikona::Info,
                cs: "Nahlásit problém – krátký popis, i s fotkou z mobilu.",
                sk: "Nahlásiť problém – krátky popis, aj s fotkou z mobilu.",
                en: "Report a problem – a short description, even with a photo from your phone.",
            },
            Novinka {
                ikona: Ikona::UsbKluc,
                cs: "Vyrobit nový klíč – kopie systému na další USB klíč.",
                sk: "Vyrobiť nový kľúč – kópia systému na ďalší USB kľúč.",
                en: "Make a new key – a copy of the system on another USB key.",
            },
            Novinka {
                ikona: Ikona::Predosla,
                cs: "U seriálů je tlačítko Předchozí díl.",
                sk: "Pri seriáloch je tlačidlo Predchádzajúci diel.",
                en: "Series have a Previous episode button.",
            },
            Novinka {
                ikona: Ikona::Titulky,
                cs: "Když změníte jazyk zvuku, titulky se zapnou samy.",
                sk: "Keď zmeníte jazyk zvuku, titulky sa zapnú samy.",
                en: "When you change the audio language, subtitles turn on by themselves.",
            },
            Novinka {
                ikona: Ikona::Film,
                cs: "OK na spořiči obrazovky otevře film, který se právě ukazuje.",
                sk: "OK na šetriči obrazovky otvorí film, ktorý sa práve ukazuje.",
                en: "OK on the screensaver opens the film it is showing.",
            },
            Novinka {
                ikona: Ikona::Hudba,
                cs: "Rádia znovu hrají.",
                sk: "Rádiá opäť hrajú.",
                en: "Radio stations play again.",
            },
        ],
    },
    Vydanie {
        id: "2026-12-25",
        novinky: &[
            Novinka {
                ikona: Ikona::Napoveda,
                cs: "Na obrazovkách je nápověda – co dělají tlačítka ovladače (OK, Zpět, Nabídka, číslice).",
                sk: "Na obrazovkách je nápoveda – čo robia tlačidlá ovládača (OK, Späť, Ponuka, číslice).",
                en: "Screens show a help line – what the remote buttons do (OK, Back, Menu, digits).",
            },
            Novinka {
                ikona: Ikona::Info,
                cs: "OK na Počasí na Domově ukáže předpověď na nejbližší hodiny a dny.",
                sk: "OK na Počasí na Domove ukáže predpoveď na najbližšie hodiny a dni.",
                en: "OK on the Weather tile on Home shows the forecast for the next hours and days.",
            },
            Novinka {
                ikona: Ikona::Pauza,
                cs: "Časovač vypnutí – krabička se vypne za zvolený čas nebo po skončení filmu.",
                sk: "Časovač vypnutia – krabička sa vypne o zvolený čas alebo po skončení filmu.",
                en: "Sleep timer – the box turns off after the chosen time or when the film ends.",
            },
            Novinka {
                ikona: Ikona::Hlasitost,
                cs: "Když hlasitost mění krabička, ukáže ji na obrazovce.",
                sk: "Keď hlasitosť mení krabička, ukáže ju na obrazovke.",
                en: "When the box changes the volume, it shows it on screen.",
            },
        ],
    },
];

/// Texty okna noviniek (cs/sk/en).
pub const KATALOG: &[(&str, &str, &str, &str)] = &[
    ("novinky.nadpis", "Co je nového", "Čo je nové", "What's new"),
    ("novinky.vydanie", "Aktualizace {datum}", "Aktualizácia {datum}", "Update {datum}"),
];

/// Vydania novšie ako `posledne_videne` (od najnovšieho); `None` = krabička ešte nič nevidela → len najnovšie
/// (prvý štart nového systému neukáže celú históriu).
pub fn nevidene(posledne_videne: Option<&str>) -> Vec<&'static Vydanie> {
    match posledne_videne {
        None => VYDANIA.first().into_iter().collect(),
        Some(v) => VYDANIA.iter().filter(|x| x.id > v).collect(),
    }
}

/// Identifikátor najnovšieho vydania (hostiteľ si ho zapamätá po zatvorení okna).
pub fn najnovsie() -> Option<&'static str> {
    VYDANIA.first().map(|v| v.id)
}

/// „2026-12-25“ → dátum v jazyku obrazovky („25. 12. 2026“, en „25/12/2026“ podľa lokalizácie).
fn datum(j: Jazyk, id: &str) -> String {
    let mut c = id.split('-').map(|x| x.parse::<u32>().unwrap_or(0));
    let (r, m, d) = (c.next().unwrap_or(0), c.next().unwrap_or(0), c.next().unwrap_or(0));
    orchidea_lokalizacia::datum_cislami(r as i32, m as u8, d as u8, j)
}

/// Výsledok klávesu v okne noviniek.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AkciaNoviniek {
    Nic,
    /// posun – prekresliť okno
    Prekresli,
    /// OK alebo Späť – zavrieť (hostiteľ si zapamätá [`najnovsie`])
    Zavriet,
}

/// Riadok okna: nadpis vydania alebo novinka (zalomená do riadkov).
#[derive(Debug, Clone, PartialEq)]
enum Riadok {
    Vydanie(String),
    Novinka(Ikona, Vec<String>),
}

/// Okno noviniek.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OknoNoviniek {
    vydania: Vec<&'static Vydanie>,
    /// prvý zobrazený riadok (posun pri dlhom zozname)
    posun: usize,
}

impl OknoNoviniek {
    pub fn nove(vydania: Vec<&'static Vydanie>) -> OknoNoviniek {
        OknoNoviniek { vydania, posun: 0 }
    }

    pub fn posun(&self) -> usize {
        self.posun
    }

    /// Kláves: OK, Späť, Domov zavrú; ▲ ▼ a CH± posun (keď je čo posúvať).
    pub fn kluc(&mut self, k: Kluc) -> AkciaNoviniek {
        let n = self.vydania.iter().map(|v| 1 + v.novinky.len()).sum::<usize>();
        match k {
            Kluc::Ok | Kluc::Spat | Kluc::Domov => AkciaNoviniek::Zavriet,
            Kluc::Dole | Kluc::StranaDole if self.posun + 1 < n => {
                self.posun += 1;
                AkciaNoviniek::Prekresli
            }
            Kluc::Hore | Kluc::StranaHore if self.posun > 0 => {
                self.posun -= 1;
                AkciaNoviniek::Prekresli
            }
            _ => AkciaNoviniek::Nic,
        }
    }

    pub fn riadok_napovedy(&self) -> Vec<(Tlacidlo, &'static str)> {
        vec![(Tlacidlo::Ok, "napoveda.zavriet"), (Tlacidlo::HoreDole, "napoveda.posun")]
    }

    /// Obdĺžnik okna na ploche širokej `sirka` (celá výška bezpečnej plochy grafiky).
    pub fn oblast(st: &StupnicaTv, sirka: f32) -> Obdlznik {
        let w = st.rozmer(1280.0).min(sirka - 2.0 * st.okraj_x());
        let h = H - 2.0 * st.okraj_y();
        Obdlznik::novy(((sirka - w) / 2.0).round(), st.okraj_y(), w, h)
    }

    fn riadky(&self, k: &Kreslic, j: Jazyk, st: &StupnicaTv, w: f32) -> Vec<Riadok> {
        let ik = ikona(st);
        let mut v = Vec::new();
        for vyd in &self.vydania {
            v.push(Riadok::Vydanie(texty::text_s(j, "novinky.vydanie", &[("datum", &datum(j, vyd.id))])));
            for n in vyd.novinky {
                v.push(Riadok::Novinka(
                    n.ikona,
                    prvky_tv::zalom(k, n.text(j), w - ik - st.rozmer(20.0), st.text),
                ));
            }
        }
        v
    }

    /// Nakreslí okno na hotový obraz `k` (hostiteľ pod ním stmaví obrazovku clonou).
    pub fn kresli(&self, k: &mut Kreslic, v: &Vzhlad, st: &StupnicaTv, sirka: f32) {
        let (t, j) = (v.tema, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let o = Self::oblast(st, sirka);
        k.tien(o.x, o.y, o.w, o.h, R_VELKE, 32.0, t.tien.max(6));
        k.obdlznik(o.x, o.y, o.w, o.h, R_VELKE, t.plocha_vyssia);
        let p = r(48.0);
        let (x0, w) = (o.x + p, o.w - 2.0 * p);
        let zn = o.y + p + HORE * st.nadpis.velkost;
        let nadpis = prvky_tv::skrat_na(k, texty::text(j, "novinky.nadpis"), w * 0.55, st.nadpis);
        k.text(&nadpis, x0, zn, st.nadpis, t.text);
        let x_nap = x0 + k.sirka(&nadpis, st.nadpis) + r(48.0);
        let hore = zn - DOLE * st.nadpis.velkost + r(24.0);
        let dno = o.y + o.h - p;
        let rt = prvky_tv::rozstup_riadkov(st.text);
        let ik = ikona(st);
        let riadky = self.riadky(k, j, st, w);
        let vyska = |riadok: &Riadok| match riadok {
            Riadok::Vydanie(_) => prvky_tv::rozstup_riadkov(st.popis) + r(8.0),
            Riadok::Novinka(_, rr) => (rr.len() as f32 * rt).max(ik) + r(16.0),
        };
        // „▲▼ posun“ len keď sa všetko nezmestí
        let vsetko = self.posun == 0 && riadky.iter().map(vyska).sum::<f32>() <= dno - hore + 0.5;
        let mut polozky = self.riadok_napovedy();
        if vsetko {
            polozky.retain(|(t, _)| *t != Tlacidlo::HoreDole);
        }
        napoveda::kresli_pri_nadpise(k, v, st, x_nap, x0 + w, zn, st.nadpis, &polozky);
        let mut y = hore;
        let mut posledny = 0;
        for (i, riadok) in riadky.iter().enumerate().skip(self.posun) {
            let h = vyska(riadok);
            if y + h > dno + 0.5 {
                break;
            }
            match riadok {
                Riadok::Vydanie(s) => {
                    k.text(
                        &prvky_tv::skrat_na(k, s, w, st.popis),
                        x0,
                        y + HORE * st.popis.velkost,
                        st.popis,
                        t.text_druhy,
                    );
                }
                Riadok::Novinka(ikona_, rr) => {
                    k.ikona(*ikona_, x0, y + (HORE - 1.0) * st.text.velkost * 0.5, ik, t.akcent_v_texte);
                    let mut z = y + HORE * st.text.velkost;
                    for s in rr {
                        k.text(s, x0 + ik + r(20.0), z, st.text, t.text);
                        z += rt;
                    }
                }
            }
            y += h;
            posledny = i;
        }
        // posuvník, keď sa všetko nezmestí
        if self.posun > 0 || posledny + 1 < riadky.len() {
            let n = riadky.len().max(1) as f32;
            prvky_tv::posuvnik(
                k,
                t,
                o.x + o.w - r(24.0),
                hore,
                r(prvky_tv::SIRKA_POSUVNIKA),
                dno - hore,
                self.posun as f32 / n * (dno - hore),
                (posledny + 1 - self.posun) as f32 / n * (dno - hore),
                dno - hore,
            );
        }
    }
}

fn ikona(st: &StupnicaTv) -> f32 {
    (st.text.velkost * 1.4).round()
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn novinky_vydania_od_najnovsieho_a_nevidene() {
        for w in VYDANIA.windows(2) {
            assert!(w[0].id > w[1].id, "vydania od najnovšieho: {} {}", w[0].id, w[1].id);
        }
        for v in VYDANIA {
            assert_eq!(v.id.len(), 10, "{}", v.id);
            assert!(!v.novinky.is_empty(), "{}", v.id);
        }
        assert_eq!(nevidene(None).len(), 1, "prvý štart – len najnovšie");
        assert!(nevidene(najnovsie()).is_empty());
        assert_eq!(nevidene(Some("2000-01-01")).len(), VYDANIA.len());
    }

    #[test]
    fn novinky_klavesy() {
        let mut o = OknoNoviniek::nove(nevidene(None));
        assert_eq!(o.kluc(Kluc::Hore), AkciaNoviniek::Nic);
        assert_eq!(o.kluc(Kluc::Dole), AkciaNoviniek::Prekresli);
        assert_eq!(o.posun(), 1);
        assert_eq!(o.kluc(Kluc::Hore), AkciaNoviniek::Prekresli);
        assert_eq!(o.kluc(Kluc::Ok), AkciaNoviniek::Zavriet);
        assert_eq!(o.kluc(Kluc::Spat), AkciaNoviniek::Zavriet);
    }

    #[test]
    fn novinky_kazdy_znak_v_pisme() {
        let p = orchidea_pismo::Pismo::stonka();
        for v in VYDANIA {
            for n in v.novinky {
                for j in Jazyk::VSETKY {
                    for c in n.text(j).chars().filter(|c| !c.is_whitespace()) {
                        assert!(p.ma(c), "{}: „{c}“ nie je v písme", v.id);
                    }
                }
            }
        }
    }
}
