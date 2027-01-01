//! **H501 – dve cesty hlásení:** najprv vlastné relé (keď je na karte `hlasenia_rele2=` a `hlasenia_tema2=`), potom
//! záložná `ntfy.sh`. Na obe ide **ten istý riadok**; kľúč pre relé ide len na relé, záložná cesta o ňom nevie.
//!
//! | odpoveď relé | čo ďalej |
//! |---|---|
//! | 200 | hotovo |
//! | 400, 403, 413 | túto správu už na relé nie; záložná cesta |
//! | iný stav (aj presmerovanie), bez spojenia | záložná cesta hneď; relé znova s ďalšou správou najskôr o hodinu |
//! | 429 | to isté, čakanie podľa `Retry-After` |
//!
//! Keď nejde ani relé, ani záložná cesta pre chýbajúce spojenie, je bez siete krabička – relé sa vtedy neodkladá.

use sklenik_korene::hlasenia::rele::{KlucVolania, Odpoved, Rele2, posud};

/// Odpoveď servera: stav HTTP a pole `Retry-After`.
pub type Stav = (u16, Option<String>);

/// Odoslanie jednej správy (v skúškach miestny server).
pub trait Siet {
    /// `kluc` je len pri relé. Presmerovania sa nenasledujú. Chyba = bez spojenia (text pre konzolu).
    fn posli(&mut self, adresa: &str, kluc: Option<&KlucVolania>, riadok: &str) -> Result<Stav, String>;
}

/// Výsledok jednej správy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dorucenie {
    Hotovo,
    /// nešla žiadnou cestou; `rele_nie` – relé ju odmietlo, už naň nepôjde
    Nie {
        rele_nie: bool,
        chyba: String,
    },
}

/// Stav ciest – jeden pre celý beh krabičky.
#[derive(Debug, Default)]
pub struct Cesty {
    rele: Option<Rele2>,
    /// relé skúsiť najskôr v tomto čase (monotónne sekundy)
    rele_od: u64,
    /// počty od štartu: odoslané cez relé, cez záložnú cestu, odmietnuté relé
    pocty: [u32; 3],
    /// posledná ohlásená cesta a stav relé
    ohlasene: Option<(&'static str, Option<u16>)>,
    riadok: Option<String>,
}

impl Cesty {
    pub fn nove(rele: Option<Rele2>) -> Cesty {
        Cesty { rele, ..Cesty::default() }
    }

    /// Smie sa relé teraz skúsiť?
    pub fn rele_volne(&self, mono: u64) -> bool {
        self.rele.is_some() && mono >= self.rele_od
    }

    /// Riadok do denníka a čiernej skrinky, keď sa zmenila cesta alebo stav relé – len cesta, stav a počty.
    pub fn riadok_dennika(&mut self) -> Option<String> {
        self.riadok.take()
    }

    fn ohlas(&mut self, cesta: &'static str, stav: Option<u16>) {
        if self.rele.is_some() && self.ohlasene != Some((cesta, stav)) {
            self.ohlasene = Some((cesta, stav));
            let [r, z, o] = self.pocty;
            let stav = stav.map_or("bez_spojenia".to_string(), |s| s.to_string());
            self.riadok = Some(format!(
                "HLASENIA_CESTA cesta={cesta} rele_stav={stav} rele={r} zaloha={z} odmietnute={o} (H360)"
            ));
        }
    }

    /// Doručí jeden riadok: relé (ak smie), inak hneď záložná cesta `zaloha`.
    pub fn doruc(
        &mut self,
        siet: &mut dyn Siet,
        zaloha: &str,
        kluc: Option<&KlucVolania>,
        riadok: &str,
        mut rele_nie: bool,
        mono: u64,
    ) -> Dorucenie {
        let mut bez_spojenia = false;
        // stav relé pri tejto správe (vonkajšie `None` = relé sa neskúšalo)
        let mut stav_rele = None;
        if let (false, true, Some(r), Some(k)) = (rele_nie, self.rele_volne(mono), &self.rele, kluc) {
            let o = siet.posli(&r.odoslanie(), Some(k), riadok).ok();
            let stav = o.as_ref().map(|s| s.0);
            match posud(stav, o.as_ref().and_then(|s| s.1.as_deref())) {
                Odpoved::Prijata => {
                    self.pocty[0] += 1;
                    self.ohlas("rele", stav);
                    return Dorucenie::Hotovo;
                }
                Odpoved::Odmietnuta => {
                    rele_nie = true;
                    self.pocty[2] += 1;
                }
                Odpoved::Nedostupne { znova_o_s } => {
                    self.rele_od = mono.saturating_add(znova_o_s);
                    bez_spojenia = stav.is_none();
                }
            }
            stav_rele = Some(stav);
        }
        let chyba = match siet.posli(zaloha, None, riadok) {
            Ok((200, _)) => {
                self.pocty[1] += 1;
                if let Some(s) = stav_rele {
                    self.ohlas("zaloha", s);
                }
                return Dorucenie::Hotovo;
            }
            Ok((s, _)) => format!("relé odpovedalo {s}"),
            Err(e) => {
                if bez_spojenia {
                    self.rele_od = mono;
                }
                e
            }
        };
        if let (Some(s), false) = (stav_rele, bez_spojenia) {
            self.ohlas("ziadna", s);
        }
        Dorucenie::Nie { rele_nie, chyba }
    }
}

#[cfg(test)]
#[path = "../../../korene/tests/spolocne/napodobnene_rele.rs"]
#[allow(dead_code)]
mod napodobnene_rele;

#[cfg(test)]
mod skusky {
    use super::super::{Cakajuca, ODLOZENA_S, OPAKOVANIE_S, Planovac, posli_http};
    use super::napodobnene_rele::Rele;
    use super::*;
    use sklenik_korene::hlasenia::{Druh, KlucKrabicky, Pravidla, TEMA, adresa_odoslania};

    const RELE: &str = "https://rele.example.org";
    const T: &str = "skusobna_tema-0123456789ABCD";

    /// Miestne servery namiesto adries v programe; `None` = bez spojenia.
    struct Miestna {
        rele: Option<Rele>,
        ntfy: Option<Rele>,
    }

    impl Siet for Miestna {
        fn posli(&mut self, adresa: &str, kluc: Option<&KlucVolania>, riadok: &str) -> Result<Stav, String> {
            let kam = if adresa.starts_with(RELE) { &self.rele } else { &self.ntfy };
            let k = kam.as_ref().ok_or("bez spojenia")?;
            posli_http(&k.miestna(adresa), kluc, riadok, None)
        }
    }

    struct Skuska {
        siet: Miestna,
        cesty: Cesty,
        p: Planovac,
        k: KlucKrabicky,
        n: u64,
    }

    impl Skuska {
        fn nova() -> Skuska {
            let k = KlucKrabicky::novy(&std::array::from_fn(|i| (i as u8).wrapping_mul(71) ^ 0x39)).unwrap();
            let rele = Rele::spusti(Some(("Bearer citaci".into(), "Bearer registracny".into())));
            rele.stav().krabicky.insert(k.odtlacok_rele(), (k.pseudonym().into(), T.into()));
            Skuska {
                siet: Miestna { rele: Some(rele), ntfy: Some(Rele::spusti(None)) },
                cesty: Cesty::nove(Rele2::nove(RELE, T)),
                p: Planovac::novy(Pravidla::default(), 0),
                k,
                n: 0,
            }
        }

        /// Jedno kolo ako vo vlákne odosielania (najviac 4 správy); vráti riadky denníka.
        fn kolo(&mut self, mono: u64) -> Vec<String> {
            let mut dennik = Vec::new();
            for _ in 0..4 {
                let Some(Cakajuca { text, riadok, rele_nie, .. }) = self.p.vezmi(mono) else { break };
                self.n += 1;
                let r =
                    riadok.unwrap_or_else(|| self.k.zasifruj(&[self.n as u8; 16], self.n, &text).unwrap());
                self.p.zostavena(&r);
                let kluc = self.k.volanie_rele();
                let zaloha = adresa_odoslania("https://ntfy.sh", TEMA);
                let d = self.cesty.doruc(&mut self.siet, &zaloha, Some(&kluc), &r, rele_nie, mono);
                dennik.extend(self.cesty.riadok_dennika());
                let volne = self.cesty.rele_volne(mono);
                if !self.p.spracuj(&d, volne, mono) {
                    break;
                }
            }
            dennik
        }

        fn zarad(&mut self, texty: &[&str]) {
            self.p.zarad(Druh::Problem, texty.iter().map(|t| t.to_string()).collect());
        }

        /// (správ na relé, správ na záložnej ceste)
        fn prijate(&self) -> (Vec<String>, Vec<String>) {
            let v = |r: &Option<Rele>| {
                let t = |s: &(String, String)| self.k.desifruj(&s.1).unwrap().text;
                r.as_ref().map_or(Vec::new(), |r| r.stav().spravy.iter().map(t).collect())
            };
            (v(&self.siet.rele), v(&self.siet.ntfy))
        }
    }

    /// **H501:** relé prijíma – všetko ide naň s kľúčom krabičky, na záložnú cestu nič; denník len cesta, stav, počty.
    #[test]
    fn h501_hlavna_cesta() {
        let mut s = Skuska::nova();
        s.zarad(&["a", "b", "c"]);
        let d = s.kolo(0);
        assert_eq!(d, ["HLASENIA_CESTA cesta=rele rele_stav=200 rele=1 zaloha=0 odmietnute=0 (H360)"]);
        assert_eq!(s.prijate(), (vec!["a".into(), "b".into(), "c".into()], vec![]));
        let rele = s.siet.rele.clone().unwrap();
        let st = rele.stav();
        assert!(
            st.volania.iter().all(|v| v.autorizacia.as_deref() == Some(s.k.volanie_rele().autorizacia()))
        );
        assert!(s.siet.ntfy.as_ref().unwrap().stav().volania.is_empty());
    }

    /// **H501:** bez relé na karte – presne doterajšia cesta, bez riadku v denníku.
    #[test]
    fn h501_bez_rele() {
        let mut s = Skuska::nova();
        s.cesty = Cesty::nove(None);
        s.zarad(&["a"]);
        assert!(s.kolo(0).is_empty());
        assert_eq!(s.prijate(), (vec![], vec!["a".into()]));
        assert!(!s.cesty.rele_volne(0));
    }

    /// **H501:** 404, 429, 503, 500 a presmerovanie – záložná cesta hneď tým istým riadkom a bez kľúča, presmerovanie sa
    /// nenasleduje, relé sa skúsi až po čakaní.
    #[test]
    fn h501_nedostupne_rele() {
        for (stav, polia, caka) in [
            (404, vec![], 3600),
            (503, vec![("Retry-After", "300")], 3600),
            (500, vec![], 3600),
            (429, vec![("Retry-After", "7200")], 7200),
            (429, vec![], 3600),
            (307, vec![("Location", "NTFY")], 3600),
            (301, vec![("Location", "NTFY")], 3600),
        ] {
            let mut s = Skuska::nova();
            let ntfy = s.siet.ntfy.clone().unwrap();
            let rele = s.siet.rele.clone().unwrap();
            let kam = format!("http://{}/presmerovane", ntfy.adresa);
            let polia: Vec<(&str, &str)> =
                polia.into_iter().map(|(a, b)| (a, if b == "NTFY" { kam.as_str() } else { b })).collect();
            rele.vynut(stav, &polia);
            s.zarad(&["a", "b"]);
            let d = s.kolo(100);
            assert_eq!(
                d,
                [format!("HLASENIA_CESTA cesta=zaloha rele_stav={stav} rele=0 zaloha=1 odmietnute=0 (H360)")]
            );
            assert_eq!(s.prijate(), (vec![], vec!["a".into(), "b".into()]), "{stav}");
            assert_eq!(rele.stav().volania.len(), 1, "druhá správa už relé neskúša");
            {
                let n = ntfy.stav();
                assert_eq!(n.volania[0].telo, rele.stav().volania[0].telo, "ten istý riadok");
                assert!(n.volania.iter().all(|v| v.autorizacia.is_none() && v.cesta == format!("/{TEMA}")));
            }
            s.zarad(&["c"]);
            s.kolo(100 + caka - 1);
            assert_eq!(rele.stav().volania.len(), 1);
            s.zarad(&["d"]);
            let d = s.kolo(100 + caka);
            assert_eq!(s.prijate().0, ["d"]);
            assert!(d[0].starts_with("HLASENIA_CESTA cesta=rele rele_stav=200"), "{d:?}");
        }
    }

    /// **H501:** 400, 403, 413 – správa ide záložnou cestou, na relé už nie a ďalšie idú naň hneď. Keď pri tom nejde ani
    /// záložná cesta, odmietnutá sa odloží a ostatné nezdrží.
    #[test]
    fn h501_odmietnuta_sprava() {
        for stav in [400, 403, 413] {
            let mut s = Skuska::nova();
            let rele = s.siet.rele.clone().unwrap();
            rele.vynut(stav, &[]);
            s.zarad(&["zla", "b"]);
            let d = s.kolo(0);
            assert_eq!(s.prijate(), (vec!["b".into()], vec!["zla".into()]), "{stav}");
            assert!(d[0].contains(&format!("rele_stav={stav}")) && d[0].contains("odmietnute=1"), "{d:?}");
            // bez záložnej cesty
            let ntfy = s.siet.ntfy.take();
            rele.vynut(stav, &[]);
            s.zarad(&["zla2", "c", "d"]);
            s.kolo(1000);
            assert_eq!(s.prijate().0, ["b", "c", "d"]);
            assert_eq!(s.p.vo_fronte(), 1);
            let volani = rele.stav().volania.len();
            s.siet.ntfy = ntfy;
            s.kolo(1000 + ODLOZENA_S - 1);
            assert_eq!(s.p.vo_fronte(), 1);
            s.kolo(1000 + ODLOZENA_S);
            assert_eq!((s.p.vo_fronte(), s.prijate().1), (0, vec!["zla".into(), "zla2".into()]));
            assert_eq!(rele.stav().volania.len(), volani, "odmietnutá správa na relé už nejde");
        }
    }

    /// **H501:** výpadok relé (bez spojenia) – záložná cesta; krabička bez siete – nič sa nestratí a relé sa potom skúsi
    /// hneď; relé správu uložilo, ale odpoveď neprišla – na oboch cestách je ten istý riadok.
    #[test]
    fn h501_vypadky() {
        let mut s = Skuska::nova();
        let rele = s.siet.rele.take();
        s.zarad(&["a"]);
        let d = s.kolo(0);
        assert!(d[0].contains("cesta=zaloha rele_stav=bez_spojenia"), "{d:?}");
        assert_eq!(s.prijate().1, ["a"]);
        // celá sieť preč
        let mut s = Skuska::nova();
        let (r, n) = (s.siet.rele.take(), s.siet.ntfy.take());
        s.zarad(&["a", "b"]);
        assert!(s.kolo(0).is_empty());
        assert_eq!(s.p.vo_fronte(), 2);
        (s.siet.rele, s.siet.ntfy) = (r, n);
        s.kolo(OPAKOVANIE_S);
        assert_eq!(s.prijate(), (vec!["a".into(), "b".into()], vec![]));
        drop(rele);
    }
}
