//! **H497 – záväzná podmienka H496:** dvojité, stratené ani hromadené stlačenia nepošlú na server nič navyše. Počty
//! žiadostí ako v tabuľke správy, ale s bránou stlačení (`ovladanie::brana`) a časom kreslenia.

use super::*;
use crate::ovladac::Tlacidlo;
use crate::ovladanie::brana::Brana;
use orchidea_tv::Kluc;

/// Domov ako na krabičke: stlačenia čakajú v rade, kým sa kreslí; brána dostane čas stlačenia aj prenosu.
struct Krabicka {
    r: RelaciaS3,
    b: Brana,
    od: Instant,
    /// kedy slučka dokreslila poslednú obrazovku (ms)
    volna: u64,
    kreslenie: u64,
    prikazy: Vec<PrikazS3>,
}

impl Krabicka {
    fn nova(kreslenie: u64, v_pamati: bool) -> Krabicka {
        let (mut r, _) = RelaciaS3::nova(stupnica(), 1.0);
        r.detail_hned.plagat_z_ram = |_, _| None;
        let domov = lyra_s3::typy::rozober_domov(
            br#"{"blocks":[{"id":"b1","type":"row","layout":"poster","item_ids":["m1","m2","m3"]}],
                "items":{"m1":{"id":"m1","kind":"movie","title":"A"},"m2":{"id":"m2","kind":"movie","title":"B"},
                         "m3":{"id":"m3","kind":"movie","title":"C"}}}"#,
        )
        .unwrap();
        r.sprava(SpravaS3::Domov(orchidea_tv::s3::UdalostDomovaS3::Udaje(Box::new(domov))));
        if !v_pamati {
            crate::s3_detail::zamkni(&r.detail_hned.pamat).suhrny.zabudni();
        }
        let mut k =
            Krabicka { r, b: Brana::default(), od: Instant::now(), volna: 0, kreslenie, prikazy: Vec::new() };
        k.prenes();
        k.volna = 1000;
        k
    }

    fn cas(&self, ms: u64) -> Instant {
        self.od + Duration::from_millis(ms)
    }

    fn prenes(&mut self) {
        if let Some(s) = self.r.stopa() {
            self.b.obrazovka(s);
        }
        self.b.preneseny("S3", self.od + Duration::from_millis(self.volna));
    }

    fn krok(&mut self, v: VysledokS3) {
        self.prikazy.extend(v.prikazy);
        if v.krok != KrokS3::Nic {
            self.volna += self.kreslenie;
            self.prenes();
        }
    }

    fn stlac(&mut self, t: Tlacidlo, k: Kluc, ms: u64) {
        self.volna = self.volna.max(ms);
        if self.b.pusti(Some(t), Some(self.cas(ms)), 0, self.cas(self.volna)) {
            let v = self.r.kluc(k);
            self.krok(v);
        }
    }

    fn ok(&mut self, ms: u64) {
        self.stlac(Tlacidlo::Ok, Kluc::Ok, ms);
    }

    fn sprava(&mut self, s: SpravaS3, ms: u64) {
        self.volna = self.volna.max(ms);
        self.b.bez_klavesu();
        let v = self.r.sprava(s);
        self.krok(v);
    }

    /// (detaily, plány) poslané na server
    fn poslane(&self) -> (usize, usize) {
        let n = |f: fn(&PrikazS3) -> bool| self.prikazy.iter().filter(|p| f(p)).count();
        (n(|p| matches!(p, PrikazS3::Polozka(_))), n(|p| matches!(p, PrikazS3::Plan { .. })))
    }

    fn detail(&self) -> Option<&str> {
        match &self.r.obrazovka {
            ObrazovkaS3::Detail(d) => Some(d.id()),
            _ => None,
        }
    }
}

fn udaje(id: &str) -> SpravaS3 {
    let d = format!(r#"{{"id":"{id}","kind":"movie","title":"A","runtime_minutes":95}}"#);
    let d = lyra_s3::typy::rozober_detail(d.as_bytes()).unwrap();
    SpravaS3::Detail(orchidea_tv::s3::UdalostDetailuS3::Udaje(Box::new(d)))
}

/// 2× a 5× OK na plagáte (rýchle aj pomalé kreslenie, rozostup 100 až 200 ms) = **1 detail a žiadny film** – detail
/// v pamäti aj nie. Predtým: 1 detail a plán filmu (v pamäti), 2 a 5 detailov (mimo pamäte).
#[test]
fn h497_dvojite_ok_na_plagate_jeden_detail() {
    for kreslenie in [70, 150, 300] {
        for v_pamati in [true, false] {
            for (stlaceni, rozostup) in [(2, 100), (2, 200), (5, 100), (5, 150)] {
                let mut k = Krabicka::nova(kreslenie, v_pamati);
                for i in 0..stlaceni {
                    k.ok(1000 + i * rozostup);
                }
                // stlačenia, ktoré ešte padnú pred obraz detailu + 150 ms, sa nevykonajú; ďalšie človek už urobil na
                // obrazovke, ktorú videl
                let videl = 1000 + kreslenie + 150;
                let neskoro = v_pamati && 1000 + (stlaceni - 1) * rozostup >= videl;
                let (detaily, plany) = k.poslane();
                assert_eq!(detaily, 1, "kreslenie {kreslenie} pamäť {v_pamati} {stlaceni}× po {rozostup}");
                assert_eq!(plany, usize::from(neskoro), "{kreslenie} {v_pamati} {stlaceni}× po {rozostup}");
                assert_eq!(k.detail().is_some(), v_pamati);
            }
        }
    }
}

/// Detail mimo pamäte: prvé OK hneď ukáže „Načítavam…“ (kreslí sa), ďalšie nič neposielajú; odpoveď servera otvorí
/// detail bez hlásenia a OK stlačené pred ním film nepustí. Chyba hlásenie zruší a ďalšie OK sa vypýta znova.
#[test]
fn h497_nacitanie_detailu_je_vidiet() {
    let hlasenie = |k: &Krabicka| match &k.r.obrazovka {
        ObrazovkaS3::Domov(d) => d.hlasenie(),
        _ => None,
    };
    let mut k = Krabicka::nova(100, false);
    k.ok(1000);
    assert_eq!(hlasenie(&k), Some("s3.detail.nacitavam"));
    assert_eq!(k.volna, 1100, "obrazovka sa hneď zmenila");
    k.ok(1500);
    k.ok(2500);
    assert_eq!(k.poslane(), (1, 0));
    k.sprava(udaje("m1"), 3000);
    assert_eq!(k.detail(), Some("m1"));
    k.ok(3050); // stlačené, kým sa detail kreslil
    assert_eq!(k.poslane(), (1, 0));
    k.ok(3600);
    assert_eq!(k.poslane().1, 1, "Prehrať, ktoré človek videl");
    k.r.plan_od = None;
    k.r.okno_pripravy(false, &mut VysledokS3::nic());
    k.stlac(Tlacidlo::Spat, Kluc::Spat, 5000);
    assert_eq!((k.detail(), hlasenie(&k)), (None, None), "po návrate bez hlásenia");

    let mut k = Krabicka::nova(100, false);
    k.ok(1000);
    k.sprava(SpravaS3::Chyba { operacia: "detail", druh: "sieť" }, 2000);
    assert_eq!(hlasenie(&k), None);
    k.ok(3000);
    assert_eq!(k.poslane(), (2, 0), "po chybe znova");
}

/// Otvorenie a zatvorenie detailu a hneď znova otvorenie: kým je detail na ceste, druhá žiadosť nejde.
#[test]
fn h497_otvorit_zavriet_otvorit_jeden_detail() {
    let mut k = Krabicka::nova(80, true);
    k.ok(1000);
    k.stlac(Tlacidlo::Spat, Kluc::Spat, 1600);
    assert_eq!(k.detail(), None);
    k.ok(2200);
    assert_eq!((k.detail(), k.poslane()), (Some("m1"), (1, 0)));
    k.sprava(udaje("m1"), 2600);
    assert_eq!(k.detail(), Some("m1"), "doplnený, nie nový");
    assert_eq!(k.r.spat.len(), 1);
}

/// Dvojité Späť v detaile zavrie len detail; šípky v rade sa nestratia a OK po nich platí na titule, kam človek
/// došiel.
#[test]
fn h497_spat_a_sipky_v_rade() {
    let mut k = Krabicka::nova(200, true);
    k.ok(1000);
    assert!(k.detail().is_some());
    k.stlac(Tlacidlo::Spat, Kluc::Spat, 2000);
    k.stlac(Tlacidlo::Spat, Kluc::Spat, 2150);
    assert!(matches!(k.r.obrazovka, ObrazovkaS3::Domov(_)), "druhé Späť domov servera nezavrie");
    k.stlac(Tlacidlo::Vpravo, Kluc::Vpravo, 3000);
    k.stlac(Tlacidlo::Vpravo, Kluc::Vpravo, 3050);
    k.ok(3100);
    assert_eq!(k.detail(), Some("m3"));
}
