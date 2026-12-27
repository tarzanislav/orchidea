//! **Katalóg hier pre záložku Hry v LÝRE** (H436, kap. 4.2) a jedna obrazovka hry pre hostiteľa.
//!
//! Záložka Hry je v LÝRE zoznam [`Polozka`] ako ostatné záložky ([`crate::lyra::MojeMedia`]): v koreni
//! **kategórie** (priečinky – Hudba, Matematika, Informatika …, len tie, ktoré už majú hru), v kategórii **hry**
//! ([`DruhPolozky::Hra`]). Hostiteľ na žiadosť o obsah záložky odpovie [`polozky`] a pri [`crate::lyra::Prikaz::Otvor`]
//! spustí hru cez [`spusti`]. Identifikátory sú stále (kategórie od 1000, hry od 1).
//!
//! [`HraNaObrazovke`] zjednotí ovládanie všetkých hier: klávesy ovládača, USB klávesnica (Klaviatúra), tiky (len
//! keď ich hra potrebuje), kreslenie a pauza – hostiteľ nemusí poznať jednotlivé hry.

use super::casovac::VolbaCasu;
use super::klaviatura::{Klaviatura, PrikazKlaviatury};
use super::kviz::{Kviz, ZvukKvizu};
use super::kviz_sady::KvizSady;
use super::mapa::KdeLeziObec;
use super::obsah::kyberbezpecnost;
use super::profil::Profil;
use super::robot::Robot;
use super::rychlopocty::Rychlopocty;
use crate::kreslenie::Vzhlad;
use crate::lyra::{DruhPolozky, Polozka};
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::StupnicaTv;

/// Kategória hier (poradie v záložke).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kategoria {
    Hudba,
    Jazyky,
    Matematika,
    Zemepis,
    Logika,
    Informatika,
    VedaABezpecnost,
}

impl Kategoria {
    pub const VSETKY: [Kategoria; 7] = [
        Kategoria::Hudba,
        Kategoria::Jazyky,
        Kategoria::Matematika,
        Kategoria::Zemepis,
        Kategoria::Logika,
        Kategoria::Informatika,
        Kategoria::VedaABezpecnost,
    ];

    /// Stály identifikátor priečinka kategórie.
    pub fn id(self) -> u32 {
        1000 + Self::VSETKY.iter().position(|&k| k == self).unwrap_or(0) as u32
    }

    pub fn kluc_textu(self) -> &'static str {
        match self {
            Kategoria::Hudba => "hry.kategoria.hudba",
            Kategoria::Jazyky => "hry.kategoria.jazyky",
            Kategoria::Matematika => "hry.kategoria.matematika",
            Kategoria::Zemepis => "hry.kategoria.zemepis",
            Kategoria::Logika => "hry.kategoria.logika",
            Kategoria::Informatika => "hry.kategoria.informatika",
            Kategoria::VedaABezpecnost => "hry.kategoria.veda",
        }
    }
}

/// Hra v katalógu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HraId {
    Klaviatura,
    Rychlopocty,
    Kyberbezpecnost,
    KdeLeziObec,
    Robot,
    /// tímový režim bez telefónov (kap. 3.3) so sadou Kyberbezpečnosť
    TimovyKviz,
}

impl HraId {
    pub const VSETKY: [HraId; 6] = [
        HraId::Klaviatura,
        HraId::Rychlopocty,
        HraId::KdeLeziObec,
        HraId::Robot,
        HraId::Kyberbezpecnost,
        HraId::TimovyKviz,
    ];

    /// Stály identifikátor položky hry.
    pub fn id(self) -> u32 {
        match self {
            HraId::Klaviatura => 1,
            HraId::Rychlopocty => 2,
            HraId::Kyberbezpecnost => 3,
            HraId::KdeLeziObec => 4,
            HraId::Robot => 5,
            HraId::TimovyKviz => 6,
        }
    }

    pub fn z_id(id: u32) -> Option<HraId> {
        Self::VSETKY.into_iter().find(|h| h.id() == id)
    }

    /// Kód do súborov (rebríček, posledná hra).
    pub fn kod(self) -> &'static str {
        match self {
            HraId::Klaviatura => "klaviatura",
            HraId::Rychlopocty => "rychlopocty",
            HraId::Kyberbezpecnost => "kyberbezpecnost",
            HraId::KdeLeziObec => "kde_lezi_obec",
            HraId::Robot => "robot",
            HraId::TimovyKviz => "timy_kyberbezpecnost",
        }
    }

    pub fn kategoria(self) -> Kategoria {
        match self {
            HraId::Klaviatura => Kategoria::Hudba,
            HraId::Rychlopocty => Kategoria::Matematika,
            HraId::Kyberbezpecnost => Kategoria::Informatika,
            HraId::KdeLeziObec => Kategoria::Zemepis,
            HraId::Robot | HraId::TimovyKviz => Kategoria::Informatika,
        }
    }

    pub fn kluc_nazvu(self) -> &'static str {
        match self {
            HraId::Klaviatura => "hry.klaviatura.nazov",
            HraId::Rychlopocty => "hry.rychlopocty.nazov",
            HraId::Kyberbezpecnost => "hry.kyberbezpecnost.nazov",
            HraId::KdeLeziObec => "hry.mapa.nazov",
            HraId::Robot => "hry.robot.nazov",
            HraId::TimovyKviz => "hry.timy.nazov",
        }
    }
}

fn polozka(id: u32, druh: DruhPolozky, nazov: &str, pocet: Option<u32>) -> Polozka {
    Polozka {
        id,
        druh,
        nazov: nazov.to_string(),
        pocet,
        velkost: None,
        datum: None,
        priebeh: None,
        popis: None,
    }
}

/// Identifikátor riadku voľby profilu hráča na konci koreňa záložky Hry (OK ho prepne – hostiteľ).
pub const ID_PROFILU: u32 = 900;

/// Riadok voľby profilu hráča (koreň záložky Hry): „Profil: Základ“, OK prepne na ďalší ([`dalsi_profil`]).
pub fn polozka_profilu(profil: Profil, j: Jazyk) -> Polozka {
    let mut p = polozka(
        ID_PROFILU,
        DruhPolozky::Nastavenie,
        &texty::text(j, "hry.profil.riadok").replace("{profil}", texty::text(j, profil.kluc_textu())),
        None,
    );
    p.popis = Some(texty::text(j, "hry.profil.popis").to_string());
    p
}

/// Ďalší profil v poradí Pokojné tempo → Základ → Pokročilé → Expert → Pokojné tempo.
pub fn dalsi_profil(p: Profil) -> Profil {
    let i = Profil::VSETKY.iter().position(|&x| x == p).unwrap_or(0);
    Profil::VSETKY[(i + 1) % Profil::VSETKY.len()]
}

/// Obsah záložky Hry pre cestu (prázdna = koreň s kategóriami, `[id kategórie]` = hry v nej).
pub fn polozky(cesta: &[u32], j: Jazyk) -> Vec<Polozka> {
    match cesta {
        [] => Kategoria::VSETKY
            .into_iter()
            .filter_map(|k| {
                let n = HraId::VSETKY.iter().filter(|h| h.kategoria() == k).count() as u32;
                (n > 0)
                    .then(|| polozka(k.id(), DruhPolozky::Priecinok, texty::text(j, k.kluc_textu()), Some(n)))
            })
            .collect(),
        [id, ..] => match Kategoria::VSETKY.into_iter().find(|k| k.id() == *id) {
            Some(k) => HraId::VSETKY
                .into_iter()
                .filter(|h| h.kategoria() == k)
                .map(|h| polozka(h.id(), DruhPolozky::Hra, texty::text(j, h.kluc_nazvu()), None))
                .collect(),
            None => Vec::new(),
        },
    }
}

/// Zvuk, ktorý má hostiteľ zahrať.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZvukHry {
    /// tón Klaviatúry (stlač / pusti) – hudobný stroj `lyra-klaviatura`
    Ton(PrikazKlaviatury),
    /// krátky zvuk kvízu
    Kviz(ZvukKvizu),
}

/// Odozva hry.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OdozvaHry {
    pub prekreslit: bool,
    pub odchod: bool,
    pub zvuk: Vec<ZvukHry>,
}

/// Spustená hra.
#[derive(Clone, Debug)]
pub enum HraNaObrazovke {
    Klaviatura(Box<Klaviatura>),
    Rychlopocty(Box<Rychlopocty>),
    Kviz(Box<KvizSady>),
    Mapa(Box<KdeLeziObec>),
    Robot(Box<Robot>),
    /// tímový kvíz bez telefónov
    Timy(Box<Kviz>),
}

/// Údaje hier, ktoré má hostiteľ (súbory systému, nie hry).
#[derive(Clone, Copy, Debug, Default)]
pub struct UdajeHier<'a> {
    /// zoznam obcí a krajov SK a CZ (`krajina<TAB>kraj<TAB>obec<TAB>šírka<TAB>dĺžka` – súbor okna Počasia);
    /// bez neho hra Kde leží obec? nemá mapu
    pub obce: &'a str,
}

/// Spustí hru `id` (z [`crate::lyra::Prikaz::Otvor`]); `semienko` dáva hostiteľ (napr. čas), aby boli príklady
/// a poradie otázok zakaždým iné; `udaje` – súbory systému (zoznam obcí pre mapu).
#[allow(clippy::too_many_arguments)]
pub fn spusti(
    id: u32,
    st: StupnicaTv,
    profil: Profil,
    semienko: u64,
    volba_casu: VolbaCasu,
    j: Jazyk,
    udaje: &UdajeHier,
) -> Option<HraNaObrazovke> {
    Some(match HraId::z_id(id)? {
        HraId::Klaviatura => {
            let skladby = lyra_klaviatura::SKLADBY
                .iter()
                .filter_map(|(_, t)| lyra_klaviatura::abc::citaj(t).ok())
                .collect();
            HraNaObrazovke::Klaviatura(Box::new(Klaviatura::nova(st, skladby, profil, 100)))
        }
        HraId::Rychlopocty => {
            HraNaObrazovke::Rychlopocty(Box::new(Rychlopocty::nova(st, profil, semienko, volba_casu, j)))
        }
        HraId::Kyberbezpecnost => HraNaObrazovke::Kviz(Box::new(KvizSady::nova(
            st,
            kyberbezpecnost(j),
            profil,
            semienko,
            volba_casu,
            j,
        ))),
        HraId::KdeLeziObec => {
            if udaje.obce.is_empty() {
                return None;
            }
            HraNaObrazovke::Mapa(Box::new(KdeLeziObec::nova(st, udaje.obce, profil, semienko, volba_casu, j)))
        }
        HraId::Robot => HraNaObrazovke::Robot(Box::new(Robot::nova(st, profil))),
        HraId::TimovyKviz => {
            // všetky štyri možnosti (tímy odpovedajú kartičkou A–D), profil hráča sa nepoužije
            let ulohy = kyberbezpecnost(j).ulohy(semienko, super::kviz_sady::OTAZOK, 4, j);
            HraNaObrazovke::Timy(Box::new(Kviz::timovy(
                st,
                texty::text(j, "hry.timy.nazov").to_string(),
                texty::text(j, "hry.timy.pravidla").to_string(),
                ulohy,
            )))
        }
    })
}

impl HraNaObrazovke {
    pub fn kluc(&mut self, k: Kluc, j: Jazyk) -> OdozvaHry {
        match self {
            HraNaObrazovke::Klaviatura(h) => {
                let o = h.kluc(k, j);
                OdozvaHry {
                    prekreslit: o.prekreslit,
                    odchod: o.odchod,
                    zvuk: o.zvuk.into_iter().map(ZvukHry::Ton).collect(),
                }
            }
            HraNaObrazovke::Rychlopocty(h) => kviz(h.kluc(k, j)),
            HraNaObrazovke::Kviz(h) => kviz(h.kluc(k, j)),
            HraNaObrazovke::Mapa(h) => kviz(h.kluc(k, j)),
            HraNaObrazovke::Robot(h) => kviz(h.kluc(k, j)),
            HraNaObrazovke::Timy(h) => kviz(h.kluc(k, j)),
        }
    }

    /// Kláves USB klávesnice (kód evdev) – len Klaviatúra; ostatné hry dostávajú klávesy ako [`Kluc`] od hostiteľa.
    pub fn klaves(&mut self, kod: u16, stlaceny: bool) -> OdozvaHry {
        match self {
            HraNaObrazovke::Klaviatura(h) => {
                let o = h.klaves(kod, stlaceny);
                OdozvaHry {
                    prekreslit: o.prekreslit,
                    odchod: o.odchod,
                    zvuk: o.zvuk.into_iter().map(ZvukHry::Ton).collect(),
                }
            }
            _ => OdozvaHry::default(),
        }
    }

    /// Chce hra surové klávesy USB klávesnice (Klaviatúra)?
    pub fn chce_klavesy(&self) -> bool {
        matches!(self, HraNaObrazovke::Klaviatura(_))
    }

    pub fn potrebuje_tiky(&self) -> bool {
        match self {
            HraNaObrazovke::Klaviatura(h) => h.potrebuje_tiky(),
            HraNaObrazovke::Rychlopocty(h) => h.potrebuje_tiky(),
            HraNaObrazovke::Kviz(h) => h.potrebuje_tiky(),
            HraNaObrazovke::Mapa(h) => h.potrebuje_tiky(),
            HraNaObrazovke::Robot(h) => h.potrebuje_tiky(),
            HraNaObrazovke::Timy(h) => h.potrebuje_tiky(),
        }
    }

    pub fn tik(&mut self, ms: u32) -> OdozvaHry {
        match self {
            HraNaObrazovke::Klaviatura(h) => {
                let o = h.tik(f64::from(ms));
                OdozvaHry {
                    prekreslit: o.prekreslit,
                    odchod: o.odchod,
                    zvuk: o.zvuk.into_iter().map(ZvukHry::Ton).collect(),
                }
            }
            HraNaObrazovke::Rychlopocty(h) => kviz(h.tik(ms)),
            HraNaObrazovke::Kviz(h) => kviz(h.tik(ms)),
            HraNaObrazovke::Mapa(h) => kviz(h.tik(ms)),
            HraNaObrazovke::Robot(h) => kviz(h.tik(ms)),
            HraNaObrazovke::Timy(h) => kviz(h.tik(ms)),
        }
    }

    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        match self {
            HraNaObrazovke::Klaviatura(h) => h.kresli(v, mierka),
            HraNaObrazovke::Rychlopocty(h) => h.kresli(v, mierka),
            HraNaObrazovke::Kviz(h) => h.kresli(v, mierka),
            HraNaObrazovke::Mapa(h) => h.kresli(v, mierka),
            HraNaObrazovke::Robot(h) => h.kresli(v, mierka),
            HraNaObrazovke::Timy(h) => h.kresli(v, mierka),
        }
    }

    pub fn kresli_pauzu(&self, v: &Vzhlad, mierka: f32) -> Option<Kreslic> {
        match self {
            HraNaObrazovke::Klaviatura(h) => h.kresli_pauzu(v, mierka),
            HraNaObrazovke::Rychlopocty(h) => h.kresli_pauzu(v, mierka),
            HraNaObrazovke::Kviz(h) => h.kresli_pauzu(v, mierka),
            HraNaObrazovke::Mapa(h) => h.kresli_pauzu(v, mierka),
            HraNaObrazovke::Robot(h) => h.kresli_pauzu(v, mierka),
            HraNaObrazovke::Timy(h) => h.kresli_pauzu(v, mierka),
        }
    }
}

fn kviz(o: super::kviz::OdozvaKvizu) -> OdozvaHry {
    OdozvaHry {
        prekreslit: o.prekreslit,
        odchod: o.odchod,
        zvuk: o.zvuk.map(ZvukHry::Kviz).into_iter().collect(),
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_vzhlad::miery::{MeraniaObrazovky, VelkostPisma};

    #[test]
    fn katalog_kategorie_a_hry() {
        let koren = polozky(&[], Jazyk::Sk);
        let mena: Vec<&str> = koren.iter().map(|p| p.nazov.as_str()).collect();
        assert_eq!(mena, ["Hudba", "Matematika", "Zemepis", "Informatika"], "len kategórie s hrou, v poradí");
        assert!(koren.iter().all(|p| p.druh == DruhPolozky::Priecinok));
        let pocty: Vec<Option<u32>> = koren.iter().map(|p| p.pocet).collect();
        assert_eq!(pocty, [Some(1), Some(1), Some(1), Some(3)], "Informatika: Robot, Kyberbezpečnosť, tímy");
        let hudba = polozky(&[Kategoria::Hudba.id()], Jazyk::Sk);
        assert_eq!((hudba.len(), hudba[0].id, hudba[0].druh), (1, 1, DruhPolozky::Hra));
        assert_eq!(hudba[0].nazov, "Klaviatúra");
        assert!(polozky(&[999], Jazyk::Sk).is_empty());
        for h in HraId::VSETKY {
            assert_eq!(HraId::z_id(h.id()), Some(h));
        }
        assert_eq!(HraId::z_id(Kategoria::Hudba.id()), None, "kategória nie je hra");
    }

    #[test]
    fn spustenie_kazdej_hry_a_jednotne_ovladanie() {
        let udaje = UdajeHier { obce: include_str!("../../../sklenik/klic/data/obce-sk-cz.tsv") };
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne));
        let v = Vzhlad {
            tema: &orchidea_vzhlad::tema::NOC,
            pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne,
            jazyk: Jazyk::Sk,
        };
        for h in HraId::VSETKY {
            let mut hra =
                spusti(h.id(), st, Profil::Zaklad, 1, VolbaCasu::Normalny, Jazyk::Sk, &udaje).expect("hra");
            assert_eq!(hra.chce_klavesy(), h == HraId::Klaviatura);
            assert!(!hra.potrebuje_tiky(), "{h:?}: na úvode bez tikov");
            assert!(hra.kluc(Kluc::Ok, Jazyk::Sk).prekreslit, "{h:?}: OK začne");
            // Robot nemá čas kola (tiky len počas behu programu), tímy idú tempom učiteľa
            let bez_casu = matches!(h, HraId::Robot | HraId::TimovyKviz);
            assert_eq!(hra.potrebuje_tiky(), !bez_casu, "{h:?}: Základ má čas / rytmus");
            let k = hra.kresli(&v, 0.5);
            assert_eq!(k.p.sirka, (st.sirka_plochy * 0.5).round() as usize);
            hra.kluc(Kluc::Spat, Jazyk::Sk);
            assert!(hra.kresli_pauzu(&v, 0.5).is_some(), "{h:?}: pauza");
            hra.kluc(Kluc::Vpravo, Jazyk::Sk);
            assert!(hra.kluc(Kluc::Ok, Jazyk::Sk).odchod, "{h:?}: Skončiť");
        }
        assert!(
            spusti(Kategoria::Hudba.id(), st, Profil::Zaklad, 1, VolbaCasu::Normalny, Jazyk::Sk, &udaje)
                .is_none()
        );
        // bez zoznamu obcí sa mapa nespustí (hostiteľ ju potom neponúkne)
        assert!(
            spusti(4, st, Profil::Zaklad, 1, VolbaCasu::Normalny, Jazyk::Sk, &UdajeHier::default()).is_none()
        );
        // Klaviatúra: USB klávesnica dáva tón
        let mut k = spusti(1, st, Profil::Zaklad, 1, VolbaCasu::Normalny, Jazyk::Sk, &udaje).unwrap();
        assert_eq!(
            k.klaves(30, true).zvuk,
            [ZvukHry::Ton(PrikazKlaviatury::Stlac { nota: 60, sila: super::super::klaviatura::SILA })]
        );
    }
}
