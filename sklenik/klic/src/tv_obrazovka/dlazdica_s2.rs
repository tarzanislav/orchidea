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
/// u používateľa (`rezim=pouzivatel`) nikdy – iba S3, nič, čo by mýlilo.
pub(super) fn je_dlazdica() -> bool {
    !super::obraz_u_pouzivatela() && (super::je_aplikacia_hybridu() || zo_zberaca())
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
    println!("TV aplikácia hybridu: na karte nie je – oznam");
    relacia_oznamu_druhu(o, st, vstup, v, ine, DruhOznamu::S2NieJeNaKarte)
}

/// **H455 (posudok Fable 25. 12.):** Zdroje → USB bez filmu (alebo bez USB zariadenia) – oznam namiesto ticha;
/// vstupy, ktoré prišli počas oznamu, idú späť do frontu. Vráti `true`, keď správca systému zavrel vstup.
pub(super) fn usb_bez_filmu(
    o: &mut Obrazovka,
    st: StupnicaTv,
    vstup: &mpsc::Receiver<Vstup>,
    v: &Vzhlad,
    odosli: &mpsc::Sender<Vstup>,
    chyba: &str,
) -> bool {
    println!("TV USB kľúč: {chyba} – oznam (H455)");
    let mut ine = Vec::new();
    if relacia_oznamu_druhu(o, st, vstup, v, &mut ine, DruhOznamu::UsbBezFilmu) {
        return true;
    }
    for x in ine {
        let _ = odosli.send(x);
    }
    false
}

/// **H410:** oznam `druh` nad Domovom (OK, Späť aj Domov ho zavrú) – S2 bez aplikácie na karte (H242) a dlaždice,
/// ktoré ešte nič neotvárajú (LÝRA, Všetky, Pridať modul – posudok Fable 25. 12.: po OK boli tiché). Vráti `true`,
/// keď správca systému zavrel vstup.
pub(super) fn relacia_oznamu_druhu(
    o: &mut Obrazovka,
    st: StupnicaTv,
    vstup: &mpsc::Receiver<Vstup>,
    v: &Vzhlad,
    ine: &mut Vec<Vstup>,
    druh: DruhOznamu,
) -> bool {
    o.meno = match druh {
        DruhOznamu::S2NieJeNaKarte => "Oznam S2",
        DruhOznamu::UsbBezFilmu => "Oznam USB",
        _ => "Oznam dlaždice",
    };
    let mut z = Oznam::novy(st, druh);
    o.prenes(&z.kresli(v, o.mierka));
    let meno = o.meno;
    loop {
        let prijate = prijmi(vstup).map_err(|_| mpsc::RecvTimeoutError::Disconnected);
        match o.krok_obrazu(&prijate) {
            KrokObrazu::Spracuj => {}
            KrokObrazu::Nic => continue,
            KrokObrazu::Prebud => {
                o.prenes(&z.kresli(v, o.mierka));
                o.zapni(matches!(prijate, Ok(Vstup::Tlacidlo(_) | Vstup::Klaves(..))));
                continue;
            }
            KrokObrazu::Setric => {
                match setric_nad_relaciou(o, st, v, vstup, meno, false) {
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
                zhasni_relaciu(o, s, meno);
                continue;
            }
        }
        match prijate {
            Err(_) | Ok(Vstup::Koniec) => return true,
            Ok(Vstup::Obraz(_) | Vstup::Setric) => {}
            Ok(x @ (Vstup::Tlacidlo(_) | Vstup::Klaves(..))) => {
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
}
