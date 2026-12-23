//! **H242 (vlastník 12. 12. 2026 11:07) – dlaždica S2 na Domove vždy, keď je S2 nastavené v `_domov/S2`** (meno
//! alebo ikona v balíku zberača / Zapisovača – `domov_zberaca.rs`, H162, H165), aj keď hybrid a balík na karte
//! ešte nie sú. Doteraz bola dlaždica len s hybridom a balíkom na karte (`je_aplikacia_hybridu`, H37).
//!
//! - Stav „S2 nastavené“ prichádza s balíkom zberača ([`nastav`] pri `Vstup::DomovZberaca`) a pamätá sa aj
//!   v `/run` ([`SUBOR`] – jeden bajt v pamäti): Domov po hybride, filme či meraní ho vie hneď pri štarte, bez
//!   čakania na kartu (inak by sa Domov po každom štarte rozložil dvakrát – bez S2 a s ňou).
//! - **OK na dlaždici bez aplikácie na karte** → krátky oznam (C `orchidea_tv::oznam`), čo treba urobiť (Zapisovač →
//!   Pripraviť hybrid); OK, Späť aj Domov ho zavrú. Mená aplikácií nikde – len texty katalógu.
//! - Do denníka len áno/nie.
//! - **H391 (vlastník 23. 12.):** obraz u používateľa B (`pouzivatel_dlazdica=s2` – iba S2 + IPTV) dlaždicu S2 má,
//!   ale len s aplikáciou na kľúči (hybridný obraz a balík) – [`je_dlazdica_pre`].

use super::{
    KoniecSetrica, KrokObrazu, Obrazovka, Vstup, kluce_vstupu, prijmi, setric_nad_relaciou, zhasni_relaciu,
};
use crate::domov_zberaca::DlazdiceZberaca;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::oznam::{DruhOznamu, Oznam};
use orchidea_vzhlad::miery::StupnicaTv;
use std::sync::{Mutex, mpsc};

/// Posledný známy stav „S2 nastavené v `_domov/S2`“ pre ďalší štart Domova v tom istom behu krabičky.
const SUBOR: &str = "/run/sklenik/domov-s2";
/// `None` = ešte nečítané z [`SUBOR`].
static S2: Mutex<Option<bool>> = Mutex::new(None);

/// Je S2 v balíku zberača nastavené (meno alebo ikona)?
pub(super) fn nastavene(d: Option<&DlazdiceZberaca>) -> bool {
    d.is_some_and(|d| d.s2.meno.is_some() || d.s2.ikona.is_some())
}

/// S2 nastavené v `_domov/S2` (posledný balík; pri štarte Domova z [`SUBOR`]).
pub(super) fn zo_zberaca() -> bool {
    let mut s = S2.lock().unwrap_or_else(|e| e.into_inner());
    *s.get_or_insert_with(|| std::fs::read(SUBOR).is_ok_and(|b| b.first() == Some(&b'1')))
}

/// Nový stav z balíka zberača; `true` = zmenil sa (zoznam aplikácií Domova treba obnoviť).
pub(super) fn nastav(je: bool) -> bool {
    let zmena = zo_zberaca() != je;
    *S2.lock().unwrap_or_else(|e| e.into_inner()) = Some(je);
    if zmena {
        let _ = std::fs::create_dir_all("/run/sklenik");
        let _ = std::fs::write(SUBOR, if je { b"1" } else { b"0" });
        println!("TV dlaždica S2: {} (podľa _domov/S2)", if je { "áno" } else { "nie" });
    }
    zmena
}

/// Je na Domove dlaždica S2 – aplikácia na karte (hybrid a balík) alebo S2 nastavené v `_domov/S2`? **H340:** v obraze
/// u používateľa A (`rezim=pouzivatel`, S3 + IPTV) nikdy – nič, čo by mýlilo. **H391:** v obraze u používateľa B
/// (`pouzivatel_dlazdica=s2`) áno, ale len s aplikáciou na kľúči ([`je_dlazdica_pre`]).
pub(super) fn je_dlazdica() -> bool {
    je_dlazdica_pre(super::druh_obrazu_pouzivatela(), super::je_aplikacia_hybridu(), zo_zberaca())
}

/// **H391 – rozhodnutie o dlaždici S2** podľa druhu obrazu (`None` = krabička vlastníka), aplikácie hybridu na
/// karte (obraz hybridu a balík `.deb`) a S2 nastaveného v `_domov/S2`:
///
/// - krabička vlastníka: aplikácia na karte **alebo** S2 v `_domov/S2` (H242 – bez aplikácie OK ukáže oznam, čo
///   urobiť v Zapisovači);
/// - obraz u používateľa A (S3 + IPTV): nikdy (H340);
/// - obraz u používateľa B (iba S2 + IPTV): **len s aplikáciou na kľúči** – meno a ikonu dá balík `_domov` (S2), ale
///   bez hybridu by OK ukázal len technický oznam o Zapisovači, ktorý u používateľa nikomu nepomôže; vtedy na Domove
///   ostane IPTV.
pub(super) fn je_dlazdica_pre(
    druh: Option<sklenik_karta::DlazdicaPouzivatela>,
    aplikacia_na_karte: bool,
    nastavene_v_domove: bool,
) -> bool {
    use sklenik_karta::DlazdicaPouzivatela as D;
    match druh {
        None => aplikacia_na_karte || nastavene_v_domove,
        Some(D::S3) => false,
        Some(D::S2) => aplikacia_na_karte,
    }
}

/// **Oznam „aplikácia nie je na karte“** nad Domovom – vlastná krátka slučka bez časovača (šetrič a zhasnutie
/// ako ostatné relácie). Ostatné vstupy odloží do `ine`. Vráti `true`, ak správca systému zavrel vstup.
pub(super) fn relacia_oznamu(
    o: &mut Obrazovka,
    st: StupnicaTv,
    vstup: &mpsc::Receiver<Vstup>,
    v: &Vzhlad,
    ine: &mut Vec<Vstup>,
) -> bool {
    // balík na karte sa ešte číta (prvý štart po zmene karty – vlákno H37): o chvíľu bude dlaždica spúšťať aplikáciu,
    // oznam „nie je na karte“ by klamal
    if super::VLAKNO_BALIKA
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .is_some_and(|v| !v.is_finished())
    {
        println!("TV aplikácia hybridu: balík na karte sa ešte číta – OK bez oznamu");
        return false;
    }
    o.meno = "Oznam S2";
    let mut z = Oznam::novy(st, DruhOznamu::S2NieJeNaKarte);
    o.prenes(&z.kresli(v, o.mierka));
    println!("TV aplikácia hybridu: na karte nie je – oznam");
    let meno = o.meno;
    loop {
        let prijate = prijmi(vstup).map_err(|_| mpsc::RecvTimeoutError::Disconnected);
        match o.krok_obrazu(&prijate) {
            KrokObrazu::Spracuj => {}
            KrokObrazu::Nic => continue,
            KrokObrazu::Prebud => {
                o.prenes(&z.kresli(v, o.mierka));
                o.zapni(matches!(prijate, Ok(Vstup::Tlacidlo(_) | Vstup::Klaves(_))));
                continue;
            }
            KrokObrazu::Setric => {
                match setric_nad_relaciou(o, st, v, vstup, "oznam S2", false) {
                    KoniecSetrica::Prebud { klaves } => {
                        o.meno = meno;
                        o.prenes(&z.kresli(v, o.mierka));
                        o.zapni(klaves);
                    }
                    KoniecSetrica::Zhasnuty => {}
                    KoniecSetrica::KoniecVstupu => return true,
                }
                continue;
            }
            KrokObrazu::Zhasni(s) => {
                zhasni_relaciu(o, s, "oznam S2");
                continue;
            }
        }
        match prijate {
            Err(_) | Ok(Vstup::Koniec) => return true,
            Ok(Vstup::Obraz(_) | Vstup::Setric) => {}
            Ok(x @ (Vstup::Tlacidlo(_) | Vstup::Klaves(_))) => {
                if let Some(&k) = kluce_vstupu(&x, false, None).first()
                    && z.kluc(k)
                {
                    return false;
                }
            }
            Ok(x) => ine.push(x),
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::domov_zberaca::Pole;

    #[test]
    fn s2_nastavene_menom_alebo_ikonou() {
        assert!(!nastavene(None));
        assert!(!nastavene(Some(&DlazdiceZberaca::default())));
        let s3 = Pole { meno: Some("x".into()), ikona: None };
        assert!(!nastavene(Some(&DlazdiceZberaca { s2: Pole::default(), s3 })), "len S3");
        let meno = Pole { meno: Some("x".into()), ikona: None };
        assert!(nastavene(Some(&DlazdiceZberaca { s2: meno, s3: Pole::default() })));
        let ikona = Pole { meno: None, ikona: Some(vec![1, 2, 3]) };
        assert!(nastavene(Some(&DlazdiceZberaca { s2: ikona, s3: Pole::default() })));
    }

    /// **H391:** krabička vlastníka ako doteraz (H37, H242), obraz u používateľa A nikdy, B len s aplikáciou na kľúči.
    #[test]
    fn h391_dlazdica_s2_podla_druhu_obrazu() {
        use sklenik_karta::DlazdicaPouzivatela as D;
        for (aplikacia, domov) in [(false, false), (true, false), (false, true), (true, true)] {
            let p = format!("aplikácia {aplikacia}, _domov/S2 {domov}");
            assert_eq!(je_dlazdica_pre(None, aplikacia, domov), aplikacia || domov, "vlastník – {p}");
            assert!(!je_dlazdica_pre(Some(D::S3), aplikacia, domov), "A – {p}");
            assert_eq!(je_dlazdica_pre(Some(D::S2), aplikacia, domov), aplikacia, "B – {p}");
        }
    }
}
