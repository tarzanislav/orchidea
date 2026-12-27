//! **H470 – tlačidlo Nainštalovať teraz v Stave krabičky** (vlastník 27. 12. 2026 9:33: „treba tam doplniť tlačidlo
//! nainštalovať, a nie čakať ako čakateľ na dôchodok“): stav od hostiteľa → tlačidlo (popis podľa stavu) → ◀ ▶
//! zameranie → OK otázka s predvoleným Áno → príkaz hostiteľovi; Zrušiť a Späť nič nespustia; tlačidlo a otázka
//! v ploche pri každej veľkosti písma a jazyku.

use orchidea_tv::Kluc;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::stav_krabicky::{
    InstalaciaStavu, KontrolaAktualizacie, OdozvaStavu, StavKrabicky, UdajeStavu,
};
use orchidea_tv::texty::{self, Jazyk};
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, VelkostPisma};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;

fn stupnica(v: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, v))
}

fn s_instalaciou(i: Option<InstalaciaStavu>) -> UdajeStavu {
    UdajeStavu { instalacia: i, ..UdajeStavu::default() }
}

/// Stav → tlačidlo → príkaz: bez stavu tlačidlo nie je (OK = Skontrolovať teraz ako H453); so stavom je zamerané,
/// OK otvorí otázku s predvoleným Áno, Áno → Nainštalovať (na obrazovke „Pripravujem inštaláciu…“, ďalšie OK nič),
/// Zrušiť aj Späť otázku zavrú bez príkazu; ◀ ▶ prepínajú na Skontrolovať teraz a späť.
#[test]
fn h470_stav_tlacidlo_prikaz() {
    let st = stupnica(VelkostPisma::Bezne);
    // bez stavu: ako doteraz
    let mut s = StavKrabicky::nova(st, UdajeStavu::default());
    assert!(s.tlacidlo_instalacie(Jazyk::Sk).is_none() && !s.zamerane_na_instalacii());
    assert_eq!(s.kluc(Kluc::Vpravo), OdozvaStavu::Nic, "šípky bez tlačidla nič");
    assert_eq!(s.kluc(Kluc::Ok), OdozvaStavu::Skontrolovat);
    // tlačidlo prišlo pri obnove údajov – zameranie naň
    assert!(s.nastav_udaje(s_instalaciou(Some(InstalaciaStavu::Nainstalovat))));
    assert!(s.zamerane_na_instalacii() && s.tlacidlo_instalacie(Jazyk::Sk).is_some());
    // otvorená pri štarte obrazovky so stavom
    let mut s = StavKrabicky::nova(st, s_instalaciou(Some(InstalaciaStavu::Nainstalovat)));
    assert!(s.zamerane_na_instalacii());
    assert_eq!(s.kluc(Kluc::Vpravo), OdozvaStavu::Prekreslit);
    assert!(!s.zamerane_na_instalacii(), "◀ ▶ na Skontrolovať teraz");
    assert_eq!(s.kluc(Kluc::Vlavo), OdozvaStavu::Prekreslit);
    assert!(s.zamerane_na_instalacii());
    // OK → otázka s predvoleným Áno
    assert_eq!(s.kluc(Kluc::Ok), OdozvaStavu::Prekreslit);
    assert_eq!(s.potvrdenie(), Some(0), "predvolené Áno");
    let o = s.otazka_instalacie(Jazyk::Sk).unwrap();
    assert_eq!(o.tlacidla(), ["Áno", "Zrušiť"]);
    assert_eq!(o.nadpis, "Nainštalovať novú verziu?");
    assert_eq!(o.text, ["Krabička sa reštartuje a nabehne v novej verzii (asi 1 min). Pokračovať?"]);
    // Späť zavrie otázku, obrazovka ostane
    assert_eq!(s.kluc(Kluc::Spat), OdozvaStavu::Prekreslit);
    assert_eq!(s.potvrdenie(), None);
    // Zrušiť (▶ a OK) – nič
    s.kluc(Kluc::Ok);
    assert_eq!(s.kluc(Kluc::Vpravo), OdozvaStavu::Prekreslit);
    assert_eq!(s.potvrdenie(), Some(1));
    assert_eq!(s.kluc(Kluc::Ok), OdozvaStavu::Prekreslit, "Zrušiť – žiadny príkaz");
    assert_eq!(s.kontrola(), &KontrolaAktualizacie::Nic);
    // Áno → príkaz hostiteľovi, „Pripravujem inštaláciu…“, ďalšie OK nič
    s.kluc(Kluc::Ok);
    assert_eq!(s.kluc(Kluc::Ok), OdozvaStavu::Nainstalovat);
    assert_eq!(s.kontrola(), &KontrolaAktualizacie::Instaluje);
    let a = s.riadky_aktualizacii(Jazyk::Sk);
    assert_eq!(a.last().unwrap(), &("stav.kontrola", "Pripravujem inštaláciu…".to_string()));
    assert_eq!(s.kluc(Kluc::Ok), OdozvaStavu::Nic, "počas inštalácie nič");
    assert!(s.nastav_vysledok_kontroly("instaluje"));
    assert_eq!(
        s.riadky_aktualizacii(Jazyk::Sk).last().unwrap().1,
        "Inštalujem – krabička sa o chvíľu reštartuje a nabehne v novej verzii."
    );
    // stav zmizol (napr. verzia sa nainštalovala) – zameranie aj otázka preč
    s.kluc(Kluc::Ok);
    s.nastav_udaje(s_instalaciou(None));
    assert!(!s.zamerane_na_instalacii() && s.potvrdenie().is_none());
    // Späť a Domov bez otázky zavrú obrazovku
    for k in [Kluc::Spat, Kluc::Domov] {
        assert_eq!(s.kluc(k), OdozvaStavu::Zavriet);
    }
}

/// Popis tlačidla podľa stavu (vo všetkých jazykoch) – tlačidlo je v paneli Aktualizácie vľavo od Skontrolovať
/// teraz, neprekrýva ho a popis sa zmestí pri každej veľkosti písma; otázka sa nakreslí a jej text sa zmestí.
#[test]
fn h470_tlacidlo_v_ploche() {
    for vp in VelkostPisma::VSETKY {
        for (i, kl) in [
            (InstalaciaStavu::Nainstalovat, "stav.instalacia.tlacidlo"),
            (InstalaciaStavu::Stiahnut, "stav.instalacia.stiahnut"),
        ] {
            let mut s = StavKrabicky::nova(stupnica(vp), s_instalaciou(Some(i)));
            for j in Jazyk::VSETKY {
                let b = s.tlacidlo_instalacie(j).unwrap();
                let c = s.tlacidlo_kontroly(j);
                let a = s.panely(j)[0];
                assert!(
                    b.x - 8.0 >= a.x && b.y - 8.0 >= a.y && b.y + b.h + 8.0 <= a.y + a.h,
                    "{} {j:?}: {b:?} mimo panela {a:?}",
                    vp.text()
                );
                assert!(b.x + b.w + 8.0 <= c.x, "{} {j:?}: prekrýva Skontrolovať teraz", vp.text());
                let k = Kreslic::novy(16.0, 16.0, 1.0, 0);
                for (kl, w) in [(kl, b.w), ("stav.kontrola.tlacidlo", c.w)] {
                    let t = k.sirka(texty::text(j, kl), s.stupnica().text);
                    assert!(t <= w - 16.0, "{} {j:?}: „{}“ sa nezmestí", vp.text(), texty::text(j, kl));
                }
            }
            s.kluc(Kluc::Ok);
            for j in Jazyk::VSETKY {
                let o = s.otazka_instalacie(j).unwrap();
                assert!(o.text_sa_zmesti(), "{} {j:?}: text otázky", vp.text());
                let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
                let k = s.kresli(&v, 1.0);
                assert_eq!((k.p.sirka, k.p.vyska), (1920, 1080));
            }
        }
    }
}
