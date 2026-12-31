//! **Otázka na obrazovke** (H318, 18. 12. 2026 – klon karty priamo v krabičke): panel uprostred obrazovky s nadpisom,
//! textom, voliteľným pruhom priebehu a jedným až tromi tlačidlami vedľa seba – **H382:** pri štyroch a viac (ponuka
//! vypnutia: Vypnúť · Reštartovať · Vypnúť obraz · Späť) **pod sebou**, každé na celú šírku stĺpca, aby sa žiadny
//! text neorezal (H376: „Jen vypnout ob…“). Na rozdiel od oznamu ([`crate::oznam`])
//! texty prichádzajú hotové od hostiteľa (KLÍČ – údaje disku, priebeh, výsledok overenia), lebo sa menia počas behu.
//! ◀ ▶ (aj ▲ ▼) presúvajú zameranie, OK vyberie tlačidlo, Späť a Domov vrátia [`Volba::Spat`]. Obrazovka nemá časovač
//! (chladný systém) – prekreslí ju hostiteľ, keď dostane nový stav.

use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::s3::detail::skrat;
use crate::udalosti::Kluc;
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova, rozstup_riadkov};

const W: f32 = 1920.0;
const H: f32 = 1080.0;
/// Najviac tlačidiel vedľa seba (viac sa nezmestí pri najväčšom písme) – viac ide pod seba ([`NAJVIAC_POD_SEBOU`]).
pub const NAJVIAC_TLACIDIEL: usize = 3;
/// **H382:** najviac tlačidiel pod sebou (ponuka).
pub const NAJVIAC_POD_SEBOU: usize = 5;

/// **H382:** tlačidlá pod sebou, keď ich je viac, ako sa zmestí vedľa seba.
fn pod_sebou(n: usize) -> bool {
    n > NAJVIAC_TLACIDIEL
}

/// Čo urobil kláves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Volba {
    /// nič (pohyb zamerania – prekresliť)
    Pohyb,
    /// OK na tlačidle č. `n`
    Tlacidlo(usize),
    /// Späť alebo Domov
    Spat,
    /// kláves sa panelu netýka
    Nic,
}

/// Panel s otázkou.
#[derive(Debug, Clone, PartialEq)]
pub struct Otazka {
    stupnica: StupnicaTv,
    pub nadpis: String,
    /// odseky textu (zalomia sa na šírku panelu)
    pub text: Vec<String>,
    /// priebeh 0–1000 (‰); `None` = bez pruhu
    pub priebeh: Option<u16>,
    tlacidla: Vec<String>,
    zamerane: usize,
    /// **H497:** odpoveď je odoslaná a čaká sa na hostiteľa – vybraté tlačidlo (`None` = Späť) sa kreslí stlačené,
    /// ostatné stlmené
    odoslane: Option<Option<usize>>,
}

#[derive(Debug, Clone, PartialEq)]
struct Rozlozenie {
    panel: Obdlznik,
    p: f32,
    nadpis: f32,
    riadky: Vec<String>,
    /// H382: text sa nezmestil – posledný riadok končí „…“
    orezane: bool,
    text: f32,
    pruh: Option<Obdlznik>,
    tlacidla: Vec<Obdlznik>,
}

impl Otazka {
    /// Nový panel; `zamerane` = tlačidlo so zameraním na začiatku (pri nebezpečnej voľbe to bezpečné).
    pub fn nova(
        st: StupnicaTv,
        nadpis: String,
        text: Vec<String>,
        tlacidla: Vec<String>,
        zamerane: usize,
    ) -> Otazka {
        let mut tlacidla = tlacidla;
        tlacidla.truncate(NAJVIAC_POD_SEBOU);
        let zamerane = zamerane.min(tlacidla.len().saturating_sub(1));
        Otazka { stupnica: st, nadpis, text, priebeh: None, tlacidla, zamerane, odoslane: None }
    }

    pub fn zamerane(&self) -> usize {
        self.zamerane
    }

    /// **H497 (vlastník 31. 12.: „keď som vyvolal menu na vypnutie, dvakrát kliknúť“):** odpoveď odoslaná – panel to
    /// hneď ukáže (`tlacidlo` stlačené s „…“, ostatné stlmené); `None` = Späť. Zruší ju [`Self::nastav_tlacidla`]
    /// (nový stav od hostiteľa) alebo [`Self::zrus_odoslane`].
    pub fn odosli(&mut self, tlacidlo: Option<usize>) {
        self.odoslane = Some(tlacidlo);
    }

    pub fn zrus_odoslane(&mut self) {
        self.odoslane = None;
    }

    pub fn odoslane(&self) -> bool {
        self.odoslane.is_some()
    }

    pub fn tlacidla(&self) -> &[String] {
        &self.tlacidla
    }

    /// Nové texty tlačidiel – zameranie ostáva, ak je ich rovnako veľa, inak `zamerane`.
    pub fn nastav_tlacidla(&mut self, tlacidla: Vec<String>, zamerane: usize) {
        let mut tlacidla = tlacidla;
        tlacidla.truncate(NAJVIAC_POD_SEBOU);
        if tlacidla.len() != self.tlacidla.len() {
            self.zamerane = zamerane.min(tlacidla.len().saturating_sub(1));
        }
        self.tlacidla = tlacidla;
        self.odoslane = None;
    }

    /// Kláves ovládača. **H455 (posudok Fable 25. 12. – pohyb dookola):** ▶ ▼ z posledného tlačidla idú na prvé,
    /// ◀ ▲ z prvého na posledné – z predvoleného Späť (posledné, H453) vedie jedno ▶ na Vypnúť (prvé).
    pub fn kluc(&mut self, k: Kluc) -> Volba {
        let n = self.tlacidla.len();
        match k {
            Kluc::Spat | Kluc::Domov => Volba::Spat,
            Kluc::Ok if n > 0 => Volba::Tlacidlo(self.zamerane),
            Kluc::Vlavo | Kluc::Hore if n > 1 => {
                self.zamerane = (self.zamerane + n - 1) % n;
                Volba::Pohyb
            }
            Kluc::Vpravo | Kluc::Dole if n > 1 => {
                self.zamerane = (self.zamerane + 1) % n;
                Volba::Pohyb
            }
            _ => Volba::Nic,
        }
    }

    fn rozloz(&self, k: &Kreslic) -> Rozlozenie {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let p = r(40.0).clamp(28.0, 56.0);
        let w = r(1300.0).min(W - 2.0 * st.akcia_x());
        let vnutri = w - 2.0 * p;
        let th = st.text.velkost + r(40.0);
        let nadpis_h = (HORE - DOLE) * st.nadpis.velkost;
        let pruh_h = if self.priebeh.is_some() { r(24.0) + r(28.0) } else { 0.0 };
        let n = self.tlacidla.len();
        let medzera = r(32.0);
        // H382: pod sebou – nižšie tlačidlá a menšia medzera (stĺpec ponuky); keď by sa pri veľkom písme na malom
        // televízore nezmestil text, dva stĺpce vedľa seba
        let th_pod = st.text.velkost + r(24.0);
        let medzera_pod = r(12.0);
        let vyska_tlacidiel = |stlpce: usize| {
            let rady = n.div_ceil(stlpce.max(1)) as f32;
            r(32.0) + rady * th_pod + (rady - 1.0) * medzera_pod
        };
        let mut riadky: Vec<String> = Vec::new();
        for odsek in &self.text {
            riadky.extend(prvky_tv::zalom(k, odsek, vnutri, st.text));
        }
        let pevne_bez = 2.0 * p + nadpis_h + r(24.0) + pruh_h;
        let najviac_pri = |tlacidla_h: f32| {
            let volne = H - 2.0 * st.okraj_y() - pevne_bez - tlacidla_h;
            ((volne / rozstup_riadkov(st.text)).floor().max(1.0)) as usize
        };
        let stlpce = if pod_sebou(n) && riadky.len() > najviac_pri(vyska_tlacidiel(1)) { 2 } else { 1 };
        let tlacidla_h = if n == 0 {
            0.0
        } else if pod_sebou(n) {
            vyska_tlacidiel(stlpce)
        } else {
            r(32.0) + th
        };
        let pevne = pevne_bez + tlacidla_h;
        let najviac = najviac_pri(tlacidla_h);
        let orezane = riadky.len() > najviac;
        if orezane {
            riadky.truncate(najviac);
            if let Some(posledny) = riadky.last_mut() {
                *posledny = skrat(k, &format!("{posledny}…"), vnutri, st.text);
            }
        }
        let text_h = riadky.len() as f32 * rozstup_riadkov(st.text);
        let h = pevne + text_h;
        let panel = Obdlznik::novy((W - w) / 2.0, ((H - h) / 2.0).max(st.okraj_y() - p / 2.0), w, h);
        let nadpis = panel.y + p + HORE * st.nadpis.velkost;
        let text = nadpis - DOLE * st.nadpis.velkost + r(24.0) + HORE * st.text.velkost;
        let pruh = self.priebeh.map(|_| {
            let y = text - HORE * st.text.velkost + text_h + r(24.0);
            Obdlznik::novy(panel.x + p, y, vnutri, r(28.0))
        });
        // tlačidlá vedľa seba, spolu v strede; šírka podľa najdlhšieho textu (rovnaké – pokojný vzhľad)
        let najsirsie = self.tlacidla.iter().map(|t| k.sirka(t, st.text)).fold(0.0f32, f32::max);
        let tlacidla = if pod_sebou(n) {
            // H382: stĺpec (alebo dva) v strede, šírka podľa najdlhšieho textu (najviac vnútrajšok panelu), prvé hore
            let sc = stlpce as f32;
            let tw = (najsirsie + 2.0 * r(48.0)).max(r(480.0)).min((vnutri - (sc - 1.0) * medzera) / sc);
            let x0 = panel.x + (w - (sc * tw + (sc - 1.0) * medzera)) / 2.0;
            let ty0 = panel.y + h - p - (vyska_tlacidiel(stlpce) - r(32.0));
            (0..n)
                .map(|i| {
                    let (rad, stlpec) = ((i / stlpce) as f32, (i % stlpce) as f32);
                    Obdlznik::novy(
                        x0 + stlpec * (tw + medzera),
                        ty0 + rad * (th_pod + medzera_pod),
                        tw,
                        th_pod,
                    )
                })
                .collect()
        } else {
            let tw = if n == 0 {
                0.0
            } else {
                (najsirsie + 2.0 * r(48.0)).min((vnutri - medzera * (n as f32 - 1.0)) / n as f32)
            };
            let spolu = tw * n as f32 + medzera * (n as f32 - 1.0).max(0.0);
            let x0 = panel.x + (w - spolu) / 2.0;
            let ty = panel.y + h - p - th;
            (0..n).map(|i| Obdlznik::novy(x0 + i as f32 * (tw + medzera), ty, tw, th)).collect()
        };
        Rozlozenie { panel, p, nadpis, riadky, orezane, text, pruh, tlacidla }
    }

    /// **H382:** zmestia sa texty všetkých tlačidiel celé (bez skrátenia „…“)? Tá istá miera ako pri kreslení.
    pub fn tlacidla_sa_zmestia(&self) -> bool {
        let st = &self.stupnica;
        let k = Kreslic::novy(W, H, 1.0, 0x000000);
        let ro = self.rozloz(&k);
        ro.tlacidla.iter().zip(&self.tlacidla).all(|(o, t)| k.sirka(t, st.text) <= o.w - st.rozmer(24.0))
    }

    /// **H382:** zmestí sa celý text panelu (žiadny riadok sa neodrezal)?
    pub fn text_sa_zmesti(&self) -> bool {
        !self.rozloz(&Kreslic::novy(W, H, 1.0, 0x000000)).orezane
    }

    /// Nakreslí panel v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st) = (v.tema, &self.stupnica);
        let r = |b: f32| st.rozmer(b);
        let mut k = Kreslic::novy(W, H, mierka, t.okolie);
        prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None, st.okraje);
        let ro = self.rozloz(&k);
        let pn = ro.panel;
        prvky_tv::panel(&mut k, t, pn.x, pn.y, pn.w, pn.h, None, st.text);
        let x = pn.x + ro.p;
        let vnutri = pn.w - 2.0 * ro.p;
        k.text(&skrat(&k, &self.nadpis, vnutri, st.nadpis), x, ro.nadpis, st.nadpis, t.text);
        let mut y = ro.text;
        for riadok in &ro.riadky {
            k.text(riadok, x, y, st.text, t.text);
            y += rozstup_riadkov(st.text);
        }
        if let (Some(o), Some(p)) = (ro.pruh, self.priebeh) {
            k.obdlznik(o.x, o.y, o.w, o.h, o.h / 2.0, t.plocha_vyssia);
            let w = o.w * f32::from(p.min(1000)) / 1000.0;
            if w > 0.5 {
                k.obdlznik(o.x, o.y, w.max(o.h), o.h, o.h / 2.0, t.akcent);
            }
        }
        for (i, (o, text)) in ro.tlacidla.iter().zip(&self.tlacidla).enumerate() {
            // H497: po odoslaní odpovede je vybraté tlačidlo plné s „…“, ostatné splynú s panelom a rámik zmizne
            let stlacene = self.odoslane.map(|x| x == Some(i));
            let (farba, pismo) = match stlacene {
                Some(true) => (t.akcent_stlaceny, t.akcent_text),
                Some(false) => (t.plocha, t.text_vypnuty),
                None if i == self.zamerane => (zmiesaj(t.plocha_vyssia, t.akcent, 70), t.text),
                None => (t.plocha_vyssia, t.text),
            };
            k.obdlznik(o.x, o.y, o.w, o.h, r(12.0), farba);
            let text = if stlacene == Some(true) { format!("{text} …") } else { text.clone() };
            let text = skrat(&k, &text, o.w - r(24.0), st.text);
            k.text_v_strede(&text, o.x, o.w, zakladna_v_strede(o.y, o.h, st.text), st.text, pismo);
            if i == self.zamerane && stlacene.is_none() {
                prvky_tv::zameranie(&mut k, t, o.x, o.y, o.w, o.h, r(12.0));
            }
        }
        k
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_vzhlad::miery::{MeraniaObrazovky, VelkostPisma};

    fn otazka(st: StupnicaTv, tlacidiel: usize) -> Otazka {
        let mut o = Otazka::nova(
            st,
            "Kópia systému na nový disk".into(),
            vec![
                "Nájdený USB disk: SanDisk Ultra, 32,0 GB. Krabička z neho môže urobiť kópiu tejto karty."
                    .into(),
                "Overenie obsah disku nemení.".into(),
            ],
            ["Overiť disk", "Nie", "Zastaviť"].iter().take(tlacidiel).map(|s| s.to_string()).collect(),
            0,
        );
        o.priebeh = Some(420);
        o
    }

    /// Panel aj tlačidlá sú v bezpečnej ploche pri každej veľkosti písma; tlačidlá sa neprekrývajú.
    #[test]
    fn panel_v_bezpecnej_ploche() {
        for v in VelkostPisma::VSETKY {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(111, 62, v));
            for n in 1..=3 {
                let o = otazka(st, n);
                let k = Kreslic::novy(W, H, 1.0, 0x000000);
                let ro = o.rozloz(&k);
                assert!(ro.panel.x >= 0.0 && ro.panel.x + ro.panel.w <= W, "{}", v.text());
                assert!(
                    ro.panel.y >= 0.0 && ro.panel.y + ro.panel.h <= H + 1.0,
                    "{} {}",
                    v.text(),
                    ro.panel.h
                );
                assert_eq!(ro.tlacidla.len(), n);
                for d in ro.tlacidla.windows(2) {
                    assert!(d[0].x + d[0].w < d[1].x, "tlačidlá sa prekrývajú");
                }
                for t in &ro.tlacidla {
                    assert!(t.x >= ro.panel.x && t.x + t.w <= ro.panel.x + ro.panel.w);
                }
                assert!(ro.pruh.is_some());
                assert!(!ro.riadky.is_empty());
            }
        }
    }

    /// **H382:** štyri tlačidlá (ponuka vypnutia) pod sebou – v poradí zhora, neprekrývajú sa, sú v paneli a v bezpečnej
    /// ploche pri každej veľkosti písma a veľkosti televízora; texty celé (bez „…“) vo všetkých jazykoch; ▲ ▼ aj ◀ ▶
    /// posúvajú zameranie, OK vyberie zamerané.
    #[test]
    fn h382_ponuka_pod_sebou() {
        let ponuky: [[&str; 4]; 3] = [
            ["Vypnúť", "Reštartovať", "Vypnúť obraz", "Späť"],
            ["Vypnout", "Restartovat", "Vypnout obraz", "Zpět"],
            ["Turn off", "Restart", "Screen off", "Back"],
        ];
        for v in VelkostPisma::VSETKY {
            for (sirka_cm, vyska_cm) in [(52, 29), (95, 54), (111, 62), (164, 92)] {
                let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sirka_cm, vyska_cm, v));
                for texty in ponuky {
                    let o = Otazka::nova(
                        st,
                        "Vypnúť krabičku?".into(),
                        vec!["Znova ju zapnete ktorýmkoľvek tlačidlom ovládača.".into()],
                        texty.iter().map(|s| s.to_string()).collect(),
                        0,
                    );
                    let k = Kreslic::novy(W, H, 1.0, 0x000000);
                    let ro = o.rozloz(&k);
                    let p = format!("{} {sirka_cm}×{vyska_cm} {texty:?}", v.text());
                    assert_eq!(ro.tlacidla.len(), 4, "{p}");
                    assert!(o.tlacidla_sa_zmestia(), "orezaný text: {p}");
                    assert!(ro.panel.y >= 0.0 && ro.panel.y + ro.panel.h <= H + 1.0, "{p}");
                    // pod sebou (pri veľkom písme na malom televízore 2 × 2) – v poradí, neprekrývajú sa
                    for (i, a) in ro.tlacidla.iter().enumerate() {
                        for b in &ro.tlacidla[i + 1..] {
                            assert!(a.y + a.h < b.y || (a.y == b.y && a.x + a.w < b.x), "{p}");
                        }
                    }
                    for t in &ro.tlacidla {
                        assert!(t.x >= ro.panel.x && t.x + t.w <= ro.panel.x + ro.panel.w, "{p}");
                        assert!(t.y >= ro.panel.y && t.y + t.h <= ro.panel.y + ro.panel.h, "{p}");
                    }
                    assert!(!ro.riadky.is_empty() && !ro.orezane && o.text_sa_zmesti(), "orezaný text: {p}");
                    // jeden stĺpec všade okrem najväčšieho písma na malom televízore
                    if sirka_cm >= 95 || matches!(v, VelkostPisma::Mensie | VelkostPisma::Bezne) {
                        assert!(ro.tlacidla.windows(2).all(|d| d[0].x == d[1].x), "jeden stĺpec: {p}");
                    }
                }
            }
        }
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(111, 62, VelkostPisma::VSETKY[0]));
        let mut o =
            Otazka::nova(st, "x".into(), vec![], ponuky[0].iter().map(|s| s.to_string()).collect(), 0);
        assert_eq!((o.zamerane(), o.tlacidla().len()), (0, 4), "predvolené prvé – Vypnúť");
        assert_eq!(o.kluc(Kluc::Ok), Volba::Tlacidlo(0));
        assert_eq!(o.kluc(Kluc::Dole), Volba::Pohyb);
        assert_eq!(o.kluc(Kluc::Vpravo), Volba::Pohyb);
        assert_eq!(o.kluc(Kluc::Dole), Volba::Pohyb);
        assert_eq!(o.kluc(Kluc::Ok), Volba::Tlacidlo(3));
        assert_eq!(o.kluc(Kluc::Hore), Volba::Pohyb);
        assert_eq!(o.kluc(Kluc::Ok), Volba::Tlacidlo(2));
        // H455: dookola – ▼ z posledného (Späť) na prvé (Vypnúť)
        assert_eq!(o.kluc(Kluc::Dole), Volba::Pohyb);
        assert_eq!(o.kluc(Kluc::Dole), Volba::Pohyb);
        assert_eq!(o.kluc(Kluc::Ok), Volba::Tlacidlo(0));
        // tri a menej ostávajú vedľa seba
        let o3 = otazka(st, 3);
        let k = Kreslic::novy(W, H, 1.0, 0x000000);
        let ro = o3.rozloz(&k);
        assert!(ro.tlacidla.windows(2).all(|d| d[0].y == d[1].y));
        // z ponuky na „Reštartujem…“ bez tlačidiel (ten istý panel)
        o.nastav_tlacidla(Vec::new(), 0);
        assert!(o.tlacidla().is_empty() && o.kluc(Kluc::Ok) == Volba::Nic);
    }

    /// **H497:** odoslaná odpoveď zmení obraz hneď (stlačené tlačidlo, bez rámika) a nový stav hostiteľa ju zruší.
    #[test]
    fn h497_odoslana_odpoved_je_vidiet() {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(111, 62, VelkostPisma::VSETKY[0]));
        let v = Vzhlad {
            tema: &orchidea_vzhlad::tema::NOC,
            pozadie: PozadieDomova::Farebne,
            jazyk: crate::texty::Jazyk::Sk,
        };
        let mut o = otazka(st, 2);
        let pred = o.kresli(&v, 0.5).p.body;
        o.odosli(Some(0));
        assert!(o.odoslane());
        let stlacene = o.kresli(&v, 0.5).p.body;
        let zmenenych = pred.iter().zip(&stlacene).filter(|(a, b)| a != b).count();
        assert!(zmenenych > 1000, "{zmenenych}");
        o.odosli(None);
        assert_ne!(o.kresli(&v, 0.5).p.body, stlacene, "Späť – žiadne tlačidlo stlačené");
        o.zrus_odoslane();
        assert_eq!(o.kresli(&v, 0.5).p.body, pred);
        o.odosli(Some(1));
        o.nastav_tlacidla(vec!["A".into(), "B".into()], 0);
        assert!(!o.odoslane());
    }

    /// ◀ ▶ menia zameranie dookola (H455), OK vyberie zamerané, Späť a Domov vrátia Spat.
    #[test]
    fn klavesy() {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(111, 62, VelkostPisma::VSETKY[0]));
        let mut o = otazka(st, 2);
        assert_eq!(o.kluc(Kluc::Vlavo), Volba::Pohyb);
        assert_eq!(o.zamerane(), 1, "◀ z prvého na posledné");
        assert_eq!(o.kluc(Kluc::Vpravo), Volba::Pohyb);
        assert_eq!(o.zamerane(), 0, "▶ z posledného na prvé");
        assert_eq!(o.kluc(Kluc::Vpravo), Volba::Pohyb);
        assert_eq!(o.kluc(Kluc::Ok), Volba::Tlacidlo(1));
        assert_eq!(o.kluc(Kluc::Hore), Volba::Pohyb);
        assert_eq!(o.kluc(Kluc::Ok), Volba::Tlacidlo(0));
        assert_eq!(o.kluc(Kluc::Spat), Volba::Spat);
        assert_eq!(o.kluc(Kluc::Domov), Volba::Spat);
        // rovnaký počet tlačidiel – zameranie ostáva; iný počet – nové
        o.kluc(Kluc::Vpravo);
        o.nastav_tlacidla(vec!["A".into(), "B".into()], 0);
        assert_eq!(o.zamerane(), 1);
        o.nastav_tlacidla(vec!["OK".into()], 0);
        assert_eq!(o.zamerane(), 0);
        // bez tlačidiel OK nič nerobí; jedno tlačidlo – pohyb nič
        let mut bez = Otazka::nova(o.stupnica, "x".into(), vec![], vec![], 0);
        assert_eq!(bez.kluc(Kluc::Ok), Volba::Nic);
        assert_eq!(bez.kluc(Kluc::Vpravo), Volba::Nic);
        let mut jedno = Otazka::nova(o.stupnica, "x".into(), vec![], vec!["OK".into()], 0);
        assert_eq!((jedno.kluc(Kluc::Vpravo), jedno.kluc(Kluc::Vlavo)), (Volba::Nic, Volba::Nic));
        assert_eq!(jedno.kluc(Kluc::Ok), Volba::Tlacidlo(0));
    }

    /// **H455 (posudok Fable 25. 12.):** okno Vypnúť z dlaždice Domova – predvolené Späť (posledné, H453), jedno ▶
    /// dookola na Vypnúť (prvé): Domov → Vypnúť → OK → ▶ → OK = 3 stlačenia (predtým ◀◀◀ = 5). ◀ zo Späť ide na
    /// Vypnúť obraz.
    #[test]
    fn h455_spat_dookola_na_vypnut() {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(111, 62, VelkostPisma::VSETKY[0]));
        let tlacidla = ["Vypnúť", "Reštartovať", "Vypnúť obraz", "Späť"].map(String::from).to_vec();
        let mut o = Otazka::nova(st, "Vypnúť krabičku?".into(), vec![], tlacidla.clone(), 3);
        assert_eq!(o.zamerane(), 3, "predvolené Späť");
        assert_eq!(o.kluc(Kluc::Vpravo), Volba::Pohyb);
        assert_eq!(o.kluc(Kluc::Ok), Volba::Tlacidlo(0), "▶ zo Späť = Vypnúť");
        let mut o = Otazka::nova(st, "Vypnúť krabičku?".into(), vec![], tlacidla, 3);
        assert_eq!(o.kluc(Kluc::Vlavo), Volba::Pohyb);
        assert_eq!(o.kluc(Kluc::Ok), Volba::Tlacidlo(2));
    }
}
