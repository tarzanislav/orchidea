//! **H424 – LÝRA – Moje médiá:** model hlavnej obrazovky (záložky v ľavom menu, rad miest, zoznam a mriežka),
//! dosiahnuteľnosť každého prvku šípkami, žiadosti o obsah a náhľady (každá raz, pamäť náhľadov ohraničená), stavy
//! bez ticha (bez zariadenia, prázdne, nečitateľné, odpojené, hlásenia), budúce záložky Rádiá a Hry bez zariadenia;
//! kreslenie pri každej veľkosti písma, veľkosti televízora, režime a jazyku: text v bezpečnej ploche, bez prekrytia,
//! kontrast; čiastočné kreslenie bod po bode rovnaké ako celé. Fotka na celej obrazovke a obrazovka hudby.

#[allow(dead_code)]
#[path = "../examples/navrh_lyry/ukazka.rs"]
mod ukazka;

use orchidea_tv::Kluc;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::lyra::{
    ChybaFotky, Hlasenie, KrokCesty, MIESTO_BEZ_ZARIADENIA, MojeMedia, Obsah, Odozva, PopisFotky,
    PopisSkladby, PrehliadacFotiek, PrehravaHudbu, Prekreslenie, Prikaz, PrikazFotky, PrikazHudby, PrvokRadu,
    StavHudby, Udalost, UdalostFotky, Zalozka, Ziadost, Zona, Zoradenie, media::NAJVIAC_NAHLADOV,
};
use orchidea_tv::texty::{self, Jazyk};
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Kreslic, Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_AKCIA_BEZ_OREZANIA_X, TV_AKCIA_BEZ_OREZANIA_Y, TV_OKRAJ_BEZ_OREZANIA_X,
    TV_OKRAJ_BEZ_OREZANIA_Y, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;

const PLNE: bool = cfg!(target_arch = "x86_64");

fn stupnica(vp: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp))
}

fn bezna() -> StupnicaTv {
    stupnica(VelkostPisma::Bezne)
}

/// Kláves a potom všetko, čo si obrazovka pýta (ako hostiteľ s hotovým prehľadom).
fn kluc(s: &mut MojeMedia, k: Kluc) -> Odozva {
    let o = s.udalost(Udalost::Kluc(k));
    ukazka::odpovedz(s);
    o
}

fn zamerana(s: &MojeMedia) -> u32 {
    s.zamerana().map(|p| p.id).expect("zameraná položka")
}

#[test]
fn zalozky_poradie_kody_a_ponuka() {
    // poradie rozhodnutia vlastníka 25. 12.: Rádiá · Hudba · Videá · Fotky · Hry, Priečinky navyše na konci
    let kody: Vec<&str> = Zalozka::VSETKY.iter().map(|z| z.kod()).collect();
    assert_eq!(kody, ["radia", "hudba", "videa", "fotky", "hry", "priecinky"]);
    for z in Zalozka::VSETKY {
        assert_eq!(Zalozka::z_kodu(z.kod()), Some(z));
        assert_eq!(z.zo_zariadenia(), !matches!(z, Zalozka::Radia | Zalozka::Hry), "{z:?}");
    }
    assert_eq!(Zalozka::z_kodu(" fotky\n"), Some(Zalozka::Fotky));
    assert_eq!(Zalozka::z_kodu("ine"), None);
    for z in [Zoradenie::Nazov, Zoradenie::Datum] {
        assert_eq!(Zoradenie::z_kodu(z.kod()), Some(z));
    }
    assert_eq!(Zoradenie::z_kodu("?"), None);
    // ponuka je v poradí obrazovky bez ohľadu na poradie od hostiteľa; záložka mimo ponuky = prvá ponúkaná
    let s =
        MojeMedia::nove(bezna(), &[Zalozka::Fotky, Zalozka::Hudba], Zalozka::Videa, Zoradenie::Nazov, true);
    assert_eq!(s.zalozky(), [Zalozka::Hudba, Zalozka::Fotky]);
    assert_eq!(s.zalozka(), Zalozka::Hudba);
    // prázdna ponuka = záložky vlastných médií
    let s = MojeMedia::nove(bezna(), &[], Zalozka::Fotky, Zoradenie::Datum, false);
    assert_eq!(s.zalozky(), Zalozka::MIESTNE);
    assert_eq!((s.zalozka(), s.zoradenie(), s.menu_rozbalene()), (Zalozka::Fotky, Zoradenie::Datum, false));
    // dnešná ponuka hostiteľa: bez Rádií a Hier
    assert!(Zalozka::MIESTNE.iter().all(|z| z.zo_zariadenia()));
}

#[test]
fn otvorenie_ziadost_raz_a_posledna_polozka() {
    let mut s = MojeMedia::nove(bezna(), &Zalozka::MIESTNE, Zalozka::Fotky, Zoradenie::Nazov, true);
    assert!(s.bez_zariadenia());
    assert_eq!((s.ziadost(), s.potrebny_obsah()), (None, None));
    assert_eq!(s.udalost(Udalost::Miesta(ukazka::miesta())).prekresli, Prekreslenie::Vsetko);
    assert_eq!(s.udalost(Udalost::Miesta(ukazka::miesta())), Odozva::default(), "rovnaké miesta – nič");
    assert_eq!(s.miesto(), Some(1), "prvé miesto");
    let z = s.potrebny_obsah().expect("žiadosť");
    assert_eq!(
        z,
        Ziadost { zalozka: Zalozka::Fotky, miesto: 1, priecinok: None, zoradenie: Zoradenie::Nazov }
    );
    assert_eq!(s.potrebny_obsah(), None, "každá žiadosť raz");
    // kým hostiteľ prehľadáva, obrazovka to povie
    assert_eq!(s.udalost(Udalost::Prehladava(true)).prekresli, Prekreslenie::Vsetko);
    assert_eq!(s.udalost(Udalost::Prehladava(true)), Odozva::default());
    // obsah pre inú žiadosť (staré miesto) sa zahodí
    let ina = Ziadost { miesto: 2, ..z };
    let o = s.udalost(Udalost::Obsah { ziadost: ina, obsah: ukazka::obsah(&ina), zamerat: None });
    assert_eq!(o, Odozva::default());
    assert!(s.polozky().is_none());
    // obsah so zameraním na poslednú položku (hostiteľ ju pozná z karty)
    s.udalost(Udalost::Obsah { ziadost: z, obsah: ukazka::obsah(&z), zamerat: Some(125) });
    assert_eq!(s.polozky().map(<[_]>::len), Some(42));
    assert_eq!(zamerana(&s), 125);
    assert_eq!(s.zona(), Zona::Obsah, "po otvorení je zameranie hneď v obsahu");
    assert_eq!(s.potrebny_obsah(), None);
    // zameraná položka je na obrazovke
    assert!(s.obdlzniky_poloziek().iter().any(|(id, _)| *id == 125));
    // posledná položka, ktorá už nie je (zmazaná), = prvá
    let mut s = MojeMedia::nove(bezna(), &Zalozka::MIESTNE, Zalozka::Videa, Zoradenie::Nazov, true);
    s.udalost(Udalost::Miesta(ukazka::miesta()));
    let z = s.potrebny_obsah().unwrap();
    s.udalost(Udalost::Obsah { ziadost: z, obsah: ukazka::obsah(&z), zamerat: Some(77_777) });
    assert_eq!(zamerana(&s), 9101);
}

/// Celá cesta ovládačom: obsah → rad miest (miesto sa otvára až cez OK) → zoradenie → ľavé menu (záložka sa prepne
/// po pokoji alebo ▶) → priečinok → Späť.
#[test]
fn ovladanie_obsah_rad_miest_menu_a_priecinky() {
    let mut s = ukazka::obrazovka(bezna(), Zalozka::Fotky);
    let (stlpcov, radov) = s.rozmer_obsahu();
    assert!(stlpcov >= 3 && radov >= 2, "{stlpcov} × {radov}");
    assert_eq!(zamerana(&s), 9001);
    // ▶ v rade a ▼ o rad nižšie: len časti obrazovky
    let o = kluc(&mut s, Kluc::Vpravo);
    assert!(matches!(o.prekresli, Prekreslenie::Casti(ref c) if c.len() >= 2), "{o:?}");
    assert_eq!(zamerana(&s), 9002);
    kluc(&mut s, Kluc::Dole);
    let ocakavana = s.polozky().unwrap()[1 + stlpcov].id;
    assert_eq!(zamerana(&s), ocakavana);
    // ▲ späť a ▲ z prvého radu = rad miest so zameraním na aktívnom mieste
    kluc(&mut s, Kluc::Hore);
    kluc(&mut s, Kluc::Hore);
    assert_eq!(s.zona(), Zona::Rad);
    assert_eq!(s.zamerany_prvok_radu(), Some(PrvokRadu::Miesto(1)));
    assert_eq!(
        s.prvky_radu(),
        [PrvokRadu::Miesto(1), PrvokRadu::Miesto(2), PrvokRadu::Miesto(3), PrvokRadu::Zoradenie]
    );
    // ▶ len zameria druhé miesto – otvorí sa až cez OK (prechod ponad zariadenie ho nesmie začať prehľadávať)
    let o = s.udalost(Udalost::Kluc(Kluc::Vpravo));
    assert!(matches!(o.prekresli, Prekreslenie::Casti(_)), "{o:?}");
    assert_eq!(s.zamerany_prvok_radu(), Some(PrvokRadu::Miesto(2)));
    assert_eq!((s.miesto(), s.potrebny_obsah()), (Some(1), None));
    let o = s.udalost(Udalost::Kluc(Kluc::Ok));
    assert_eq!((o.prikaz, o.prekresli), (None, Prekreslenie::Vsetko));
    assert_eq!((s.miesto(), s.zona()), (Some(2), Zona::Obsah));
    let z = s.potrebny_obsah().expect("obsah druhého miesta");
    assert_eq!((z.miesto, z.priecinok), (2, None));
    s.udalost(Udalost::Obsah { ziadost: z, obsah: ukazka::obsah(&z), zamerat: None });
    // zoradenie: posledný prvok radu, OK ho prepne a zameranie ostáva v rade
    kluc(&mut s, Kluc::Hore);
    assert_eq!(s.zamerany_prvok_radu(), Some(PrvokRadu::Miesto(2)), "rad začína na aktívnom mieste");
    kluc(&mut s, Kluc::Vpravo);
    kluc(&mut s, Kluc::Vpravo);
    assert_eq!(s.zamerany_prvok_radu(), Some(PrvokRadu::Zoradenie));
    assert_eq!(s.udalost(Udalost::Kluc(Kluc::Vpravo)), Odozva::default(), "koniec radu");
    s.udalost(Udalost::Kluc(Kluc::Ok));
    assert_eq!((s.zoradenie(), s.zona()), (Zoradenie::Datum, Zona::Rad));
    assert_eq!(s.potrebny_obsah().map(|z| z.zoradenie), Some(Zoradenie::Datum));
    ukazka::odpovedz(&mut s);
    assert_eq!(s.potrebny_obsah(), None);
    // ▼ späť do obsahu; Ponuka prepne zoradenie odkiaľkoľvek
    kluc(&mut s, Kluc::Dole);
    assert_eq!(s.zona(), Zona::Obsah);
    kluc(&mut s, Kluc::Ponuka);
    assert_eq!(s.zoradenie(), Zoradenie::Nazov);
    // ◀ na ľavom okraji = ľavé menu, zameraná je otvorená záložka (pokoj netreba)
    assert_eq!(s.udalost(Udalost::Kluc(Kluc::Vlavo)).prekresli, Prekreslenie::Vsetko);
    assert_eq!((s.zona(), s.potrebny_pokoj()), (Zona::Menu, None));
    // ▼ = Priečinky zamerané; obsah sa prepne až po pokoji, zameranie ostáva v menu
    let o = s.udalost(Udalost::Kluc(Kluc::Dole));
    assert!(matches!(o.prekresli, Prekreslenie::Casti(_)), "{o:?}");
    assert_eq!((s.zalozka(), s.potrebny_pokoj()), (Zalozka::Fotky, Some(300)));
    assert_eq!(s.udalost(Udalost::Pokoj).prekresli, Prekreslenie::Vsetko);
    assert_eq!((s.zalozka(), s.zona(), s.potrebny_pokoj()), (Zalozka::Priecinky, Zona::Menu, None));
    assert_eq!(s.potrebny_obsah().map(|z| z.zalozka), Some(Zalozka::Priecinky));
    ukazka::odpovedz(&mut s);
    assert_eq!(s.udalost(Udalost::Pokoj), Odozva::default(), "pokoj len raz po pohybe");
    // ▲ ▲ = Videá zamerané; ▶ skôr než pokoj ich otvorí (ako OK) a zameranie ide do obsahu
    s.udalost(Udalost::Kluc(Kluc::Hore));
    s.udalost(Udalost::Kluc(Kluc::Hore));
    assert_eq!(s.zalozka(), Zalozka::Priecinky);
    kluc(&mut s, Kluc::Vpravo);
    assert_eq!((s.zalozka(), s.zona()), (Zalozka::Videa, Zona::Obsah));
    assert_eq!(zamerana(&s), 9101);
    // OK na priečinku ho otvorí (cesta), OK na videu = príkaz hostiteľovi
    let o = s.udalost(Udalost::Kluc(Kluc::Ok));
    assert_eq!(o.prikaz, None);
    assert_eq!(s.cesta(), [KrokCesty { id: 9101, nazov: "Staré kazety".into() }]);
    let z = s.potrebny_obsah().expect("obsah priečinka");
    assert_eq!(z.priecinok, Some(9101));
    s.udalost(Udalost::Obsah { ziadost: z, obsah: ukazka::obsah(&z), zamerat: None });
    assert_eq!(s.udalost(Udalost::Kluc(Kluc::Ok)).prikaz, Some(Prikaz::Otvor { ziadost: z, id: 600 }));
    // tlačidlo Prehrať na súbore
    kluc(&mut s, Kluc::Dole);
    assert_eq!(s.udalost(Udalost::Prehraj).prikaz, Some(Prikaz::Prehraj { ziadost: z, id: 601 }));
    // Späť = o priečinok vyššie so zameraním na ňom; tlačidlo Prehrať na priečinku = prehrať celý
    kluc(&mut s, Kluc::Spat);
    assert!(s.cesta().is_empty());
    assert_eq!(zamerana(&s), 9101);
    let o = s.udalost(Udalost::Prehraj);
    assert!(matches!(o.prikaz, Some(Prikaz::Prehraj { id: 9101, .. })), "{o:?}");
    // prepínač názvov na konci menu = príkaz hostiteľovi (uloží voľbu)
    kluc(&mut s, Kluc::Vlavo);
    for _ in 0..3 {
        s.udalost(Udalost::Kluc(Kluc::Dole));
    }
    assert_eq!(s.potrebny_pokoj(), None, "prepínač nie je záložka");
    assert_eq!(s.udalost(Udalost::Kluc(Kluc::Ok)).prikaz, Some(Prikaz::MenuRozbalene(false)));
    assert!(!s.menu_rozbalene());
    assert_eq!(s.zalozka(), Zalozka::Videa, "prechod ponad záložky bez pokoja ich neprepol");
    // Späť v menu aj z koreňa obsahu = zavrieť
    assert_eq!(s.udalost(Udalost::Kluc(Kluc::Spat)).prikaz, Some(Prikaz::Zavriet));
    kluc(&mut s, Kluc::Vpravo);
    assert_eq!(s.zona(), Zona::Obsah);
    assert_eq!(s.udalost(Udalost::Kluc(Kluc::Spat)).prikaz, Some(Prikaz::Zavriet));
}

/// Každá položka obsahu, každý prvok radu miest a každá záložka sa dá dosiahnuť šípkami.
#[test]
fn kazdy_prvok_je_dosiahnutelny_sipkami() {
    for vp in VelkostPisma::VSETKY {
        for z in Zalozka::MIESTNE {
            let mut s = ukazka::obrazovka(stupnica(vp), z);
            let vsetky: Vec<u32> = s.polozky().unwrap().iter().map(|p| p.id).collect();
            let (stlpcov, _) = s.rozmer_obsahu();
            // po riadkoch: ▶ do konca radu, ▼, ◀ na začiatok radu (nie do menu)
            let mut videne = vec![zamerana(&s)];
            loop {
                let i = vsetky.iter().position(|id| *id == zamerana(&s)).unwrap();
                if (i + 1) % stlpcov != 0 && i + 1 < vsetky.len() {
                    kluc(&mut s, Kluc::Vpravo);
                } else if i + 1 < vsetky.len() {
                    kluc(&mut s, Kluc::Dole);
                    for _ in 0..stlpcov {
                        let j = vsetky.iter().position(|id| *id == zamerana(&s)).unwrap();
                        if j % stlpcov == 0 {
                            break;
                        }
                        kluc(&mut s, Kluc::Vlavo);
                    }
                } else {
                    break;
                }
                assert_eq!(s.zona(), Zona::Obsah, "{vp:?} {z:?}");
                videne.push(zamerana(&s));
                assert!(
                    s.obdlzniky_poloziek().iter().any(|(id, _)| *id == zamerana(&s)),
                    "zameraná je vidno"
                );
            }
            videne.sort_unstable();
            videne.dedup();
            let mut ocakavane = vsetky.clone();
            ocakavane.sort_unstable();
            assert_eq!(videne, ocakavane, "{vp:?} {z:?}");
            // prvá a posledná položka, strana
            kluc(&mut s, Kluc::Zaciatok);
            assert_eq!(zamerana(&s), vsetky[0]);
            kluc(&mut s, Kluc::Koniec);
            assert_eq!(zamerana(&s), *vsetky.last().unwrap());
            kluc(&mut s, Kluc::StranaHore);
            assert_ne!(zamerana(&s), *vsetky.last().unwrap());
            // rad miest: z prvého radu ▲, všetky prvky ▶
            kluc(&mut s, Kluc::Zaciatok);
            kluc(&mut s, Kluc::Hore);
            assert_eq!(s.zona(), Zona::Rad, "{vp:?} {z:?}");
            let mut v_rade = vec![s.zamerany_prvok_radu().unwrap()];
            while !matches!(s.udalost(Udalost::Kluc(Kluc::Vpravo)).prekresli, Prekreslenie::Nic) {
                v_rade.push(s.zamerany_prvok_radu().unwrap());
            }
            assert_eq!(v_rade, s.prvky_radu(), "{vp:?} {z:?}");
            // prvky radu sú na obrazovke vedľa seba a neprekrývajú sa
            for j in Jazyk::VSETKY {
                let o = s.obdlzniky_radu(j);
                assert_eq!(o.len(), s.prvky_radu().len());
                for (i, (_, a)) in o.iter().enumerate() {
                    assert!(
                        a.w > 0.0 && a.x + a.w <= 1920.0 - TV_AKCIA_BEZ_OREZANIA_X + 0.5,
                        "{vp:?} {j:?} {a:?}"
                    );
                    for (_, b) in &o[i + 1..] {
                        assert!(a.x + a.w <= b.x + 0.5, "{vp:?} {z:?} {j:?}: prvky radu sa prekrývajú");
                    }
                }
            }
            // ◀ z prvého prvku radu = menu; ▲ na prvú záložku a ▼ cez všetky (každú otvorí pokoj)
            while s.zona() == Zona::Rad {
                s.udalost(Udalost::Kluc(Kluc::Vlavo));
            }
            assert_eq!(s.zona(), Zona::Menu);
            for _ in 0..8 {
                s.udalost(Udalost::Kluc(Kluc::Hore));
            }
            let mut zalozky = Vec::new();
            for _ in 0..8 {
                s.udalost(Udalost::Pokoj);
                ukazka::odpovedz(&mut s);
                zalozky.push(s.zalozka());
                s.udalost(Udalost::Kluc(Kluc::Dole));
            }
            zalozky.dedup();
            assert_eq!(zalozky, Zalozka::MIESTNE, "{vp:?} {z:?}");
        }
    }
}

#[test]
fn bez_zariadenia_tlacidlo_menu_a_navrat_zariadenia() {
    let mut s = MojeMedia::nove(bezna(), &Zalozka::MIESTNE, Zalozka::Hudba, Zoradenie::Nazov, true);
    assert!(s.bez_zariadenia() && s.prvky_radu().is_empty());
    assert!(s.obdlznik_tlacidla(Jazyk::Sk).is_some());
    // jediné tlačidlo: Hľadať znova; ostatné klávesy nič
    assert_eq!(s.udalost(Udalost::Kluc(Kluc::Ok)).prikaz, Some(Prikaz::HladajZariadenia));
    assert_eq!(s.udalost(Udalost::Prehraj), Odozva::default());
    for k in [Kluc::Hore, Kluc::Dole, Kluc::Vpravo, Kluc::Ponuka, Kluc::StranaDole, Kluc::Znak('a')] {
        assert_eq!(s.udalost(Udalost::Kluc(k)), Odozva::default(), "{k:?}");
    }
    // ◀ = ľavé menu (záložky sú dosiahnuteľné aj bez zariadenia), ▶ späť na tlačidlo
    s.udalost(Udalost::Kluc(Kluc::Vlavo));
    assert_eq!(s.zona(), Zona::Menu);
    s.udalost(Udalost::Kluc(Kluc::Vpravo));
    assert_eq!(s.zona(), Zona::Obsah);
    assert_eq!(s.udalost(Udalost::Kluc(Kluc::Spat)).prikaz, Some(Prikaz::Zavriet));
    // zariadenie pribudne: obsah sa pýta sám; zmizne: znova výzva
    s.udalost(Udalost::Miesta(ukazka::miesta()[..1].to_vec()));
    assert!(!s.bez_zariadenia() && s.obdlznik_tlacidla(Jazyk::Sk).is_none());
    assert!(s.ziadost().is_some());
    ukazka::odpovedz(&mut s);
    assert!(s.polozky().is_some());
    kluc(&mut s, Kluc::Hore);
    assert_eq!(s.zona(), Zona::Rad);
    assert_eq!(s.udalost(Udalost::Miesta(Vec::new())).prekresli, Prekreslenie::Vsetko);
    assert!(s.bez_zariadenia());
    assert_eq!((s.miesto(), s.zona()), (None, Zona::Obsah), "rad zmizol – zameranie na tlačidle");
    assert_eq!(s.potrebny_obsah(), None);
}

#[test]
fn miesta_sa_menia_cesty_a_vyber_miesta() {
    let mut s = ukazka::obrazovka(bezna(), Zalozka::Videa);
    // vnútri priečinka na mieste 1
    kluc(&mut s, Kluc::Ok);
    assert_eq!(s.cesta().len(), 1);
    assert_eq!(s.cesta_zalozky(Zalozka::Videa).len(), 1);
    assert_eq!(s.cesta_zalozky(Zalozka::Fotky).len(), 0);
    assert_eq!(s.zamerana_zalozky(Zalozka::Videa), Some(600));
    // pribudne ďalšie miesto: aktívne ostáva, cesta tiež
    let mut m = ukazka::miesta();
    m.push(orchidea_tv::lyra::Miesto {
        id: 9,
        druh: orchidea_tv::lyra::DruhMiesta::Usb,
        podrobnost: "Disk 2 TB".into(),
    });
    s.udalost(Udalost::Miesta(m.clone()));
    assert_eq!((s.miesto(), s.cesta().len()), (Some(1), 1));
    assert_eq!(s.potrebny_obsah(), None);
    // hostiteľ vyberie miesto (práve zasunuté): cesta a zameranie záložiek sa zahodia, obsah sa pýta znova
    assert!(!s.vyber_miesto(1), "už je aktívne");
    assert!(!s.vyber_miesto(777), "neznáme miesto");
    assert!(s.vyber_miesto(9));
    assert_eq!((s.miesto(), s.cesta().len()), (Some(9), 0));
    assert_eq!(s.zamerana_zalozky(Zalozka::Videa), None);
    assert_eq!(s.ziadost().map(|z| (z.miesto, z.priecinok)), Some((9, None)));
    ukazka::odpovedz(&mut s);
    assert!(s.polozky().is_some());
    // aktívne miesto odpojili: prvé zo zvyšných
    m.pop();
    s.udalost(Udalost::Miesta(m));
    assert_eq!(s.miesto(), Some(1));
    assert_eq!(s.potrebny_obsah().map(|z| z.miesto), Some(1));
    // hostiteľ obnoví poslednú cestu záložky (pred odpoveďou na žiadosť) – obsah sa vypýta pre priečinok
    s.nastav_cestu(Zalozka::Videa, vec![KrokCesty { id: 9101, nazov: "Staré kazety".into() }]);
    assert_eq!(s.ziadost().map(|z| z.priecinok), Some(Some(9101)));
    ukazka::odpovedz(&mut s);
    assert_eq!(s.polozky().map(<[_]>::len), Some(2));
    // zameranie na položku od hostiteľa (posledná fotka prehliadača)
    assert!(s.zameraj(601));
    assert_eq!(zamerana(&s), 601);
    assert!(!s.zameraj(601) && !s.zameraj(424_242));
}

/// Obnova obsahu po prehrávaní (pásik pozretého): zameranie ani posun zoznamu sa nepohnú.
#[test]
fn obnova_obsahu_drzi_zameranie_a_posun() {
    let mut s = ukazka::obrazovka(bezna(), Zalozka::Fotky);
    for _ in 0..4 {
        kluc(&mut s, Kluc::StranaDole);
    }
    let (id, viditelne) = (zamerana(&s), s.obdlzniky_poloziek());
    s.obnov_obsah();
    assert!(s.polozky().is_some(), "obsah ostáva na obrazovke, kým príde nový");
    let z = s.potrebny_obsah().expect("žiadosť o obnovu");
    assert_eq!(s.potrebny_obsah(), None);
    let Obsah::Polozky(mut p) = ukazka::obsah(&z) else { panic!() };
    p[10].priebeh = Some(0.3);
    assert_eq!(
        s.udalost(Udalost::Obsah { ziadost: z, obsah: Obsah::Polozky(p), zamerat: None }).prekresli,
        Prekreslenie::Vsetko
    );
    assert_eq!(zamerana(&s), id);
    assert_eq!(s.obdlzniky_poloziek(), viditelne, "zoznam neposkočil");
    assert_eq!(s.polozky().unwrap()[10].priebeh, Some(0.3));
    assert_eq!(s.potrebny_obsah(), None);
    // obnova počas načítavania nič nezmení
    let mut s = MojeMedia::nove(bezna(), &Zalozka::MIESTNE, Zalozka::Videa, Zoradenie::Nazov, true);
    s.udalost(Udalost::Miesta(ukazka::miesta()));
    s.obnov_obsah();
    assert!(s.potrebny_obsah().is_some());
    assert_eq!(s.potrebny_obsah(), None);
}

#[test]
fn nahlady_len_viditelne_kazdy_raz_a_pamat_ohranicena() {
    let mut s = MojeMedia::nove(bezna(), &Zalozka::MIESTNE, Zalozka::Fotky, Zoradenie::Nazov, true);
    s.udalost(Udalost::Miesta(ukazka::miesta()));
    let z = s.potrebny_obsah().unwrap();
    s.udalost(Udalost::Obsah { ziadost: z, obsah: Obsah::Polozky(ukazka::fotky(400)), zamerat: None });
    let (stlpcov, radov) = s.rozmer_obsahu();
    let prve = s.potrebne_nahlady();
    // dva albumy na začiatku náhľad nemajú
    assert_eq!(prve.len(), stlpcov * radov - 2);
    assert!(s.potrebne_nahlady().is_empty(), "každý náhľad sa pýta raz");
    s.zabudni_ziadosti();
    assert_eq!(s.potrebne_nahlady(), prve);
    // rýchly náhľad: prekreslí sa len jeho dlaždica; čaká na zaostrenie
    let (w, h) = s.rozmer_nahladu();
    assert!(w >= 120 && h >= 90 && w > h);
    let maly = |id| Udalost::Nahlad { miesto: 1, id, obraz: ukazka::nahlad(id, 160, 120), ostry: false };
    let ostry = |id| Udalost::Nahlad {
        miesto: 1,
        id,
        obraz: ukazka::nahlad(id, w as usize, h as usize),
        ostry: true,
    };
    let o = s.udalost(maly(prve[0]));
    assert!(matches!(o.prekresli, Prekreslenie::Casti(ref c) if c.len() == 1), "{o:?}");
    assert_eq!(s.nahlady_na_zaostrenie(), [prve[0]]);
    // ostrý ho nahradí; rýchly ostrý už neprepíše
    s.udalost(ostry(prve[0]));
    assert!(s.nahlady_na_zaostrenie().is_empty());
    assert_eq!(s.udalost(maly(prve[0])), Odozva::default());
    assert_eq!(s.pocet_nahladov(), 1);
    // náhľad iného miesta sa zahodí
    let cudzi = Udalost::Nahlad { miesto: 2, id: prve[1], obraz: ukazka::nahlad(1, 16, 12), ostry: true };
    assert_eq!(s.udalost(cudzi), Odozva::default());
    assert_eq!(s.pocet_nahladov(), 1);
    // pod oknom s hlásením sa dlaždica nekreslí
    s.udalost(Udalost::Hlasenie(Some(Hlasenie::Necitatelny)));
    assert_eq!(s.udalost(maly(prve[2])).prekresli, Prekreslenie::Nic);
    s.udalost(Udalost::Hlasenie(None));
    // listovanie cez 400 fotiek: pýtajú sa len viditeľné a pamäť je ohraničená
    let mut spolu = 0;
    for _ in 0..80 {
        kluc_bez_nahladov(&mut s, Kluc::StranaDole);
        let ziadane = s.potrebne_nahlady();
        assert!(ziadane.len() <= stlpcov * radov);
        spolu += ziadane.len();
        for id in ziadane {
            s.udalost(ostry(id));
            assert!(s.pocet_nahladov() <= NAJVIAC_NAHLADOV, "{}", s.pocet_nahladov());
        }
    }
    assert!(spolu > NAJVIAC_NAHLADOV * 2, "prešlo sa viac fotiek, ako sa zmestí do pamäte ({spolu})");
    // zoznam (Videá) náhľady nepýta ani nezaostruje
    let mut s = ukazka::obrazovka(bezna(), Zalozka::Priecinky);
    s.zabudni_ziadosti();
    assert!(s.potrebne_nahlady().is_empty() && s.nahlady_na_zaostrenie().is_empty());
}

/// Kláves a obsah bez náhľadov (skúška náhľady dodáva sama).
fn kluc_bez_nahladov(s: &mut MojeMedia, k: Kluc) {
    s.udalost(Udalost::Kluc(k));
    while let Some(z) = s.potrebny_obsah() {
        let obsah = if z.zalozka == Zalozka::Fotky && z.priecinok.is_none() {
            Obsah::Polozky(ukazka::fotky(400))
        } else {
            ukazka::obsah(&z)
        };
        s.udalost(Udalost::Obsah { ziadost: z, obsah, zamerat: None });
    }
}

#[test]
fn hlasenie_je_okno_ktore_zavrie_ok_alebo_spat() {
    let mut s = ukazka::obrazovka(bezna(), Zalozka::Videa);
    let pred = zamerana(&s);
    let h = Hlasenie::NepodporovaneVideo(Some("MPEG-2".into()));
    assert_eq!(s.udalost(Udalost::Hlasenie(Some(h.clone()))).prekresli, Prekreslenie::Vsetko);
    assert_eq!(s.udalost(Udalost::Hlasenie(Some(h.clone()))), Odozva::default());
    assert_eq!(s.hlasenie(), Some(&h));
    // šípky a Ponuka pod oknom nič nerobia
    for k in [Kluc::Dole, Kluc::Hore, Kluc::Vlavo, Kluc::Vpravo, Kluc::Ponuka, Kluc::StranaDole] {
        assert_eq!(s.udalost(Udalost::Kluc(k)), Odozva::default(), "{k:?}");
    }
    assert_eq!((zamerana(&s), s.zona(), s.potrebny_pokoj()), (pred, Zona::Obsah, None));
    // OK zavrie (a nič neotvorí), Späť zavrie (a LÝRU nezavrie), tlačidlo Prehrať tiež
    for u in [Udalost::Kluc(Kluc::Ok), Udalost::Kluc(Kluc::Spat), Udalost::Prehraj] {
        s.udalost(Udalost::Hlasenie(Some(Hlasenie::ChybaPrehravania)));
        let o = s.udalost(u);
        assert_eq!((o.prikaz, o.prekresli), (None, Prekreslenie::Vsetko));
        assert_eq!(s.hlasenie(), None);
    }
    assert_eq!(zamerana(&s), pred);
}

/// Budúce záložky Rádiá a Hry: fungujú bez zariadenia, obsah je zoznam od hostiteľa (skupiny ako priečinky), rad
/// miest ani zoradenie nemajú a zmena zariadení sa ich netýka.
#[test]
fn radia_a_hry_bez_zariadenia_a_bez_prestavby() {
    let mut s = MojeMedia::nove(bezna(), &Zalozka::VSETKY, Zalozka::Radia, Zoradenie::Nazov, true);
    assert_eq!(s.zalozky(), Zalozka::VSETKY);
    assert!(!s.bez_zariadenia() && s.prvky_radu().is_empty());
    let z = s.potrebny_obsah().expect("rádiá sa pýtajú aj bez zariadenia");
    assert_eq!((z.zalozka, z.miesto, z.priecinok), (Zalozka::Radia, MIESTO_BEZ_ZARIADENIA, None));
    s.udalost(Udalost::Obsah { ziadost: z, obsah: ukazka::obsah(&z), zamerat: None });
    assert_eq!(s.polozky().map(<[_]>::len), Some(4));
    // rad miest nie je: ▲ z prvého radu a Ponuka nič
    assert_eq!(s.udalost(Udalost::Kluc(Kluc::Hore)), Odozva::default());
    assert_eq!(s.udalost(Udalost::Kluc(Kluc::Ponuka)), Odozva::default());
    assert_eq!(s.zona(), Zona::Obsah);
    // skupina staníc sa otvorí ako priečinok; OK na stanici = príkaz hostiteľovi
    kluc(&mut s, Kluc::Dole);
    kluc(&mut s, Kluc::Ok);
    assert_eq!(s.cesta().len(), 1);
    assert_eq!(s.polozky().map(<[_]>::len), Some(18));
    let o = s.udalost(Udalost::Kluc(Kluc::Ok));
    assert!(
        matches!(o.prikaz, Some(Prikaz::Otvor { id: 700, ziadost }) if ziadost.zalozka == Zalozka::Radia),
        "{o:?}"
    );
    // zariadenie pribudne a zmizne: obsah ani cesta Rádií sa nepohnú
    s.udalost(Udalost::Miesta(ukazka::miesta()));
    assert_eq!((s.cesta().len(), s.polozky().map(<[_]>::len)), (1, Some(18)));
    assert_eq!(s.potrebny_obsah(), None);
    s.udalost(Udalost::Miesta(Vec::new()));
    assert_eq!((s.cesta().len(), s.polozky().map(<[_]>::len)), (1, Some(18)));
    // cez menu na Fotky bez zariadenia: výzva; späť na Rádiá: obsah sa pýta, cesta ostala
    s.udalost(Udalost::Kluc(Kluc::Vlavo));
    assert_eq!(s.zona(), Zona::Menu);
    for _ in 0..3 {
        s.udalost(Udalost::Kluc(Kluc::Dole));
    }
    s.udalost(Udalost::Kluc(Kluc::Ok));
    assert_eq!(s.zalozka(), Zalozka::Fotky);
    assert!(s.bez_zariadenia());
    assert_eq!(s.potrebny_obsah(), None);
    assert_eq!(s.udalost(Udalost::Kluc(Kluc::Ok)).prikaz, Some(Prikaz::HladajZariadenia));
    // Hry: o záložku nižšie
    s.udalost(Udalost::Kluc(Kluc::Vlavo));
    s.udalost(Udalost::Kluc(Kluc::Dole));
    s.udalost(Udalost::Kluc(Kluc::Ok));
    assert_eq!(s.zalozka(), Zalozka::Hry);
    let z = s.potrebny_obsah().expect("hry");
    assert_eq!((z.zalozka, z.miesto), (Zalozka::Hry, MIESTO_BEZ_ZARIADENIA));
    s.udalost(Udalost::Obsah { ziadost: z, obsah: ukazka::obsah(&z), zamerat: None });
    assert_eq!(s.polozky().map(<[_]>::len), Some(3));
    assert!(matches!(s.udalost(Udalost::Kluc(Kluc::Ok)).prikaz, Some(Prikaz::Otvor { id: 800, .. })));
    // prázdna záložka bez zariadenia má vlastný text (nie „na tomto zariadení“)
    let mut s = MojeMedia::nove(bezna(), &Zalozka::VSETKY, Zalozka::Hry, Zoradenie::Nazov, true);
    let z = s.potrebny_obsah().unwrap();
    s.udalost(Udalost::Obsah { ziadost: z, obsah: Obsah::Polozky(Vec::new()), zamerat: None });
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    merat_kontrast(true);
    let mut k = s.kresli(&v, 1.0);
    merat_kontrast(false);
    let texty_obrazu: Vec<String> = k.merania.take().unwrap().into_iter().map(|m| m.co).collect();
    assert!(
        texty_obrazu.iter().any(|t| t == texty::text(Jazyk::Sk, "lyra.prazdne.zatial")),
        "{texty_obrazu:?}"
    );
}

// ------------------------------------------------------------------------------------------------------ kreslenie

/// Texty obrazovky s ľavým menu: v bezpečnej ploche akcie, nie menšie ako `najmensi`, s kontrastom; `prekrytie` =
/// kontrolovať aj to, že sa texty neprekrývajú.
#[allow(clippy::too_many_arguments)]
fn skontroluj(
    n: &str,
    k: &mut Kreslic,
    m: f32,
    najmensi: f32,
    okraj: (f32, f32),
    prekrytie: bool,
    najmenej_textov: usize,
    chyby: &mut Vec<String>,
) -> Vec<String> {
    assert_eq!((k.p.sirka, k.p.vyska), ((1920.0 * m).round() as usize, (1080.0 * m).round() as usize), "{n}");
    let merania: Vec<Meranie> = k.merania.take().unwrap_or_default();
    for x in &merania {
        if let Some(min) = pozadovany_kontrast(&NOC, x, true)
            && x.najmensi + 1e-6 < min
        {
            chyby.push(format!("{n}: „{}“ {:.2} : 1, treba {min}", x.co, x.najmensi));
        }
    }
    let texty: Vec<&Meranie> = merania.iter().filter(|x| !x.ikona && !x.co.trim().is_empty()).collect();
    if texty.len() < najmenej_textov {
        chyby.push(format!("{n}: len {} textov", texty.len()));
    }
    for x in &texty {
        let v_ploche = x.x >= okraj.0 - 0.5
            && x.x + x.w <= 1920.0 - okraj.0 + 0.5
            && x.y >= okraj.1 - 0.5
            && x.y + x.h <= 1080.0 - okraj.1 + 0.5;
        if !v_ploche {
            chyby.push(format!("{n}: „{}“ mimo bezpečnej plochy {:?}", x.co, (x.x, x.y, x.w, x.h)));
        }
        if x.velkost + 1e-3 < najmensi {
            chyby.push(format!(
                "{n}: „{}“ menší ({}) ako najmenší rez obrazovky ({najmensi})",
                x.co, x.velkost
            ));
        }
    }
    if prekrytie {
        for (i, a) in texty.iter().enumerate() {
            for b in &texty[i + 1..] {
                if a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y {
                    chyby.push(format!("{n}: „{}“ sa prekrýva s „{}“", a.co, b.co));
                }
            }
        }
    }
    texty.iter().map(|x| x.co.clone()).collect()
}

const AKCIA: (f32, f32) = (TV_AKCIA_BEZ_OREZANIA_X, TV_AKCIA_BEZ_OREZANIA_Y);
const OKRAJ: (f32, f32) = (TV_OKRAJ_BEZ_OREZANIA_X, TV_OKRAJ_BEZ_OREZANIA_Y);

/// Stavy hlavnej obrazovky: (meno, obrazovka, kontrolovať prekrytie textov, text, ktorý na nej musí byť).
fn stavy(st: StupnicaTv) -> Vec<(&'static str, MojeMedia, bool, Option<&'static str>)> {
    let mut v: Vec<(&'static str, MojeMedia, bool, Option<&'static str>)> = Vec::new();
    for (meno, z) in [
        ("fotky", Zalozka::Fotky),
        ("videá", Zalozka::Videa),
        ("hudba", Zalozka::Hudba),
        ("priečinky", Zalozka::Priecinky),
    ] {
        let mut s = ukazka::obrazovka(st, z);
        kluc(&mut s, Kluc::Dole);
        kluc(&mut s, Kluc::Vpravo);
        v.push((meno, s, true, None));
    }
    // rad miest zameraný (zoradenie), zoradenie od najnovšieho
    let mut s = ukazka::obrazovka(st, Zalozka::Videa);
    kluc(&mut s, Kluc::Hore);
    for _ in 0..3 {
        kluc(&mut s, Kluc::Vpravo);
    }
    kluc(&mut s, Kluc::Ok);
    v.push(("rad miest", s, true, None));
    // ľavé menu zamerané: pri málo mieste (veľké písmo) sú názvy nad obsahom – prekrytie sa nekontroluje
    let mut s = ukazka::obrazovka(st, Zalozka::Hudba);
    kluc(&mut s, Kluc::Vlavo);
    s.udalost(Udalost::Kluc(Kluc::Dole));
    v.push(("menu", s, false, None));
    // len ikony v menu, jedno miesto, vnútri priečinka s dlhým menom
    let mut s = MojeMedia::nove(st, &Zalozka::MIESTNE, Zalozka::Fotky, Zoradenie::Datum, false);
    s.udalost(Udalost::Miesta(ukazka::miesta()[..1].to_vec()));
    ukazka::odpovedz(&mut s);
    kluc(&mut s, Kluc::Ok);
    v.push(("priečinok, ikony", s, true, None));
    // bez zariadenia
    let s = MojeMedia::nove(st, &Zalozka::MIESTNE, Zalozka::Fotky, Zoradenie::Nazov, true);
    v.push(("bez zariadenia", s, true, Some("lyra.bez_zdroja.nadpis")));
    // načítava, prehľadáva, prázdne, prázdny priečinok, nečitateľné, odpojené
    let nove = |z| {
        let mut s = MojeMedia::nove(st, &Zalozka::MIESTNE, z, Zoradenie::Nazov, true);
        s.udalost(Udalost::Miesta(ukazka::miesta()));
        s
    };
    v.push(("načítava", nove(Zalozka::Hudba), true, Some("lyra.nacitavam")));
    let mut s = nove(Zalozka::Hudba);
    s.udalost(Udalost::Prehladava(true));
    v.push(("prehľadáva", s, true, Some("lyra.prehladavam")));
    for (meno, z, obsah, text) in [
        ("prázdne videá", Zalozka::Videa, Obsah::Polozky(Vec::new()), "lyra.prazdne.videa"),
        ("prázdna hudba", Zalozka::Hudba, Obsah::Polozky(Vec::new()), "lyra.prazdne.hudba"),
        ("prázdne fotky", Zalozka::Fotky, Obsah::Polozky(Vec::new()), "lyra.prazdne.fotky"),
        ("nečitateľné", Zalozka::Fotky, Obsah::Necitatelne, "lyra.chyba.necitatelne"),
        ("odpojené", Zalozka::Videa, Obsah::Odpojene, "lyra.chyba.odpojene"),
    ] {
        let mut s = nove(z);
        let ziadost = s.potrebny_obsah().unwrap();
        s.udalost(Udalost::Obsah { ziadost, obsah, zamerat: None });
        v.push((meno, s, true, Some(text)));
    }
    let mut s = ukazka::obrazovka(st, Zalozka::Priecinky);
    kluc(&mut s, Kluc::Dole);
    kluc(&mut s, Kluc::Dole);
    kluc(&mut s, Kluc::Ok);
    v.push(("prázdny priečinok", s, true, Some("lyra.prazdne.priecinky")));
    // hlásenia (okno nad obsahom – texty pod ním sa neporovnávajú)
    for (meno, h, text) in [
        ("hlásenie video", Hlasenie::NepodporovaneVideo(Some("MPEG-2".into())), "lyra.hlasenie.video.nadpis"),
        ("hlásenie video bez", Hlasenie::NepodporovaneVideo(None), "lyra.hlasenie.video.nadpis"),
        ("hlásenie zvuk", Hlasenie::NepodporovanyZvuk(Some("WAV".into())), "lyra.hlasenie.zvuk.nadpis"),
        ("hlásenie zvuk bez", Hlasenie::NepodporovanyZvuk(None), "lyra.hlasenie.zvuk.nadpis"),
        ("hlásenie súbor", Hlasenie::Necitatelny, "lyra.hlasenie.subor.nadpis"),
        ("hlásenie prehrávanie", Hlasenie::ChybaPrehravania, "lyra.hlasenie.prehravanie.nadpis"),
        ("hlásenie veľký", Hlasenie::Privelky, "lyra.hlasenie.velky.nadpis"),
        ("hlásenie odpojené", Hlasenie::Odpojene, "lyra.hlasenie.odpojene.nadpis"),
        ("hlásenie teplo", Hlasenie::Teplo, "lyra.hlasenie.teplo.nadpis"),
        ("hlásenie stanica", Hlasenie::StanicaNehra, "lyra.hlasenie.stanica.nadpis"),
    ] {
        let mut s = ukazka::obrazovka(st, Zalozka::Fotky);
        s.udalost(Udalost::Hlasenie(Some(h)));
        v.push((meno, s, false, Some(text)));
    }
    // všetky záložky (budúce Rádiá a Hry): so zariadením aj bez
    for (meno, z) in [("rádiá", Zalozka::Radia), ("hry", Zalozka::Hry)] {
        let mut s = MojeMedia::nove(st, &Zalozka::VSETKY, z, Zoradenie::Nazov, true);
        ukazka::odpovedz(&mut s);
        v.push((meno, s, true, None));
    }
    let mut s = ukazka::obrazovka_so(st, &Zalozka::VSETKY, Zalozka::Fotky);
    kluc(&mut s, Kluc::Vlavo);
    v.push(("všetky záložky, menu", s, false, None));
    v
}

#[test]
fn obraz_citatelny_pri_kazdej_velkosti_televizore_rezime_a_jazyku() {
    let televizory: &[(u8, u8)] = if PLNE { &[(70, 39), (95, 54), (143, 80)] } else { &[(95, 54)] };
    let mut chyby = Vec::new();
    for &(sw, sh) in televizory {
        for vp in VelkostPisma::VSETKY {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp));
            for (meno, s, prekrytie, text) in stavy(st) {
                let najmensi = st.popis.velkost.min(s.rez_menu().velkost);
                // ostatné režimy a jazyky len pri strednom televízore (rozloženie je v bodoch – režim mení len ostrosť)
                let rezimy: &[f32] =
                    if PLNE && (sw, sh) == (95, 54) { &[1.0, 2.0 / 3.0, 2.0] } else { &[1.0] };
                for &m in rezimy {
                    let jazyky: &[Jazyk] = if m == 1.0 { &Jazyk::VSETKY } else { &[Jazyk::Sk] };
                    for &j in jazyky {
                        let n = format!("{sw}×{sh} {} {meno} ×{m:.2} {}", vp.text(), j.kod());
                        let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
                        merat_kontrast(true);
                        let mut k = s.kresli(&v, m);
                        merat_kontrast(false);
                        let na_obraze = skontroluj(&n, &mut k, m, najmensi, AKCIA, prekrytie, 3, &mut chyby);
                        // hlásenie stavu je na obrazovke (aspoň začiatok – dlhý text sa zalomí)
                        if let Some(kluc_textu) = text {
                            let cely = texty::text(j, kluc_textu);
                            let zaciatok: String =
                                cely.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
                            if !na_obraze.iter().any(|t| t.starts_with(&zaciatok)) {
                                chyby.push(format!("{n}: chýba text „{cely}“"));
                            }
                        }
                    }
                }
            }
        }
    }
    chyby.sort();
    chyby.dedup();
    assert!(chyby.is_empty(), "{} chýb:\n{}", chyby.len(), chyby.join("\n"));
}

/// Čo obrazovka po klávese označí na prekreslenie, stačí: plátno kreslené po častiach je bod po bode rovnaké ako
/// celé kreslenie.
#[test]
fn ciastocne_kreslenie_je_rovnake_ako_cele() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let kluce = [
        Kluc::Vpravo,
        Kluc::Vpravo,
        Kluc::Dole,
        Kluc::Vlavo,
        Kluc::Dole,
        Kluc::Dole,
        Kluc::Dole,
        Kluc::StranaDole,
        Kluc::Hore,
        Kluc::Koniec,
        Kluc::Zaciatok,
        Kluc::Hore,
        Kluc::Vpravo,
        Kluc::Vpravo,
        Kluc::Vlavo,
        Kluc::Ok,
        Kluc::Dole,
        Kluc::Ok,
        Kluc::Vpravo,
        Kluc::Spat,
        Kluc::Vlavo,
        Kluc::Vlavo,
        Kluc::Dole,
        Kluc::Dole,
        Kluc::Hore,
        Kluc::Ok,
        Kluc::Dole,
        Kluc::Dole,
        Kluc::Ponuka,
        Kluc::Hore,
    ];
    let rezimy: &[f32] = if PLNE { &[1.0, 2.0 / 3.0] } else { &[1.0] };
    for &m in rezimy {
        for vp in [VelkostPisma::Bezne, VelkostPisma::Najvacsie] {
            for rozbalene in [true, false] {
                let mut s = MojeMedia::nove(
                    stupnica(vp),
                    &Zalozka::MIESTNE,
                    Zalozka::Fotky,
                    Zoradenie::Nazov,
                    rozbalene,
                );
                let mut k = Kreslic::novy(1920.0, 1080.0, m, 0);
                let mut uplatni = |s: &MojeMedia, k: &mut Kreslic, p: Prekreslenie| match p {
                    Prekreslenie::Nic => {}
                    Prekreslenie::Vsetko => s.kresli_do(k, &v),
                    Prekreslenie::Casti(c) => {
                        for r in c {
                            s.kresli_cast_do(k, &v, r);
                        }
                    }
                };
                // hostiteľ: obsah a náhľady, každá odozva sa uplatní na plátno
                let obsluz =
                    |s: &mut MojeMedia,
                     k: &mut Kreslic,
                     uplatni: &mut dyn FnMut(&MojeMedia, &mut Kreslic, Prekreslenie)| {
                        while let Some(z) = s.potrebny_obsah() {
                            let o = s.udalost(Udalost::Obsah {
                                ziadost: z,
                                obsah: ukazka::obsah(&z),
                                zamerat: None,
                            });
                            uplatni(s, k, o.prekresli);
                        }
                        let (w, h) = s.rozmer_nahladu();
                        let miesto = s.miesto().unwrap_or(0);
                        for id in s.potrebne_nahlady() {
                            let obraz = ukazka::nahlad(id, w as usize, h as usize);
                            let o = s.udalost(Udalost::Nahlad { miesto, id, obraz, ostry: id % 2 == 0 });
                            uplatni(s, k, o.prekresli);
                        }
                    };
                let o = s.udalost(Udalost::Miesta(ukazka::miesta()));
                uplatni(&s, &mut k, o.prekresli);
                obsluz(&mut s, &mut k, &mut uplatni);
                for (i, kl) in kluce.iter().enumerate() {
                    let o = s.udalost(Udalost::Kluc(*kl));
                    uplatni(&s, &mut k, o.prekresli);
                    obsluz(&mut s, &mut k, &mut uplatni);
                    // pokoj v menu (prepnutie záložky bez OK)
                    if s.potrebny_pokoj().is_some() {
                        let o = s.udalost(Udalost::Pokoj);
                        uplatni(&s, &mut k, o.prekresli);
                        obsluz(&mut s, &mut k, &mut uplatni);
                    }
                    let cele = s.kresli(&v, m);
                    assert!(
                        k.p.body == cele.p.body,
                        "{vp:?} ×{m:.2} rozbalené {rozbalene}: po klávese {i} ({kl:?}) sa čiastočné kreslenie líši \
                         (zóna {:?}, záložka {:?})",
                        s.zona(),
                        s.zalozka()
                    );
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------- fotka

fn popis_fotky(i: usize, n: usize) -> PopisFotky {
    PopisFotky { poradie: i, pocet: n, nazov: format!("IMG_{i:04}"), datum: Some((2026, 8, 12)) }
}

#[test]
fn fotka_ovladanie_a_prezentacia() {
    let mut f = PrehliadacFotiek::novy(bezna(), popis_fotky(2, 5));
    assert!(!f.ma_obraz() && !f.prezentacia());
    assert_eq!(f.text_popisu(Jazyk::Sk), "2 / 5 · IMG_0002 · 12. 8. 2026");
    // šípky = predošlá a ďalšia fotka, Home a End prvá a posledná
    for (k, p) in [
        (Kluc::Vpravo, PrikazFotky::Posun(1)),
        (Kluc::Dole, PrikazFotky::Posun(1)),
        (Kluc::StranaDole, PrikazFotky::Posun(1)),
        (Kluc::Vlavo, PrikazFotky::Posun(-1)),
        (Kluc::Hore, PrikazFotky::Posun(-1)),
        (Kluc::StranaHore, PrikazFotky::Posun(-1)),
        (Kluc::Zaciatok, PrikazFotky::Prva),
        (Kluc::Koniec, PrikazFotky::Posledna),
        (Kluc::Spat, PrikazFotky::Zavriet),
    ] {
        assert_eq!(f.udalost(UdalostFotky::Kluc(k)).prikaz, Some(p), "{k:?}");
    }
    assert_eq!(f.udalost(UdalostFotky::Kluc(Kluc::Ponuka)).prikaz, None);
    // obraz patrí popisu; nový popis = predošlá fotka ostáva, kým príde nová
    assert!(f.udalost(UdalostFotky::Obraz(ukazka::nahlad(1, 320, 240))).prekresli);
    assert!(f.ma_obraz());
    assert!(f.udalost(UdalostFotky::Popis(popis_fotky(3, 5))).prekresli, "popis novej fotky hneď");
    assert!(!f.ma_obraz());
    assert_eq!(f.popis().poradie, 3);
    // čas prezentácie bez prezentácie nič
    assert_eq!(f.udalost(UdalostFotky::Dalsia).prikaz, None);
    // OK = prezentácia; čas = ďalšia fotka; nový popis sa počas prezentácie nekreslí (obrazovka je čistá)
    assert_eq!(f.udalost(UdalostFotky::Kluc(Kluc::Ok)).prikaz, Some(PrikazFotky::Prezentacia(true)));
    assert!(f.prezentacia());
    assert_eq!(f.udalost(UdalostFotky::Dalsia).prikaz, Some(PrikazFotky::Posun(1)));
    assert!(!f.udalost(UdalostFotky::Popis(popis_fotky(4, 5))).prekresli);
    assert!(f.udalost(UdalostFotky::Obraz(ukazka::nahlad(2, 320, 240))).prekresli);
    // Späť počas prezentácie ju len zastaví, druhé Späť zavrie
    assert_eq!(f.udalost(UdalostFotky::Kluc(Kluc::Spat)).prikaz, Some(PrikazFotky::Prezentacia(false)));
    assert!(!f.prezentacia());
    assert_eq!(f.udalost(UdalostFotky::Kluc(Kluc::Spat)).prikaz, Some(PrikazFotky::Zavriet));
    // tlačidlo Prehrať prepína prezentáciu
    assert_eq!(f.udalost(UdalostFotky::Prehraj).prikaz, Some(PrikazFotky::Prezentacia(true)));
    assert_eq!(f.udalost(UdalostFotky::Prehraj).prikaz, Some(PrikazFotky::Prezentacia(false)));
    // chyba fotky: obraz preč, text na obrazovke
    assert!(f.udalost(UdalostFotky::Chyba(ChybaFotky::Privelka)).prekresli);
    assert!(!f.ma_obraz());
    // popis bez mena a dátumu
    let f = PrehliadacFotiek::novy(bezna(), PopisFotky { poradie: 1, pocet: 1, ..PopisFotky::default() });
    assert_eq!(f.text_popisu(Jazyk::En), "1 / 1");
}

#[test]
fn fotka_obraz_citatelny() {
    let mut chyby = Vec::new();
    for vp in VelkostPisma::VSETKY {
        let st = stupnica(vp);
        for j in Jazyk::VSETKY {
            let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
            let dlhy = PopisFotky {
                poradie: 1234,
                pocet: 5678,
                nazov: "Dovolenka pri mori – západ slnka nad zálivom, pohľad z terasy (upravené)".into(),
                datum: Some((2026, 12, 24)),
            };
            for (meno, popis, obraz, chyba, prezentacia, text) in [
                ("fotka", popis_fotky(2, 5), Some((1440, 1080)), None, false, "lyra.napoveda.fotka"),
                ("na výšku", popis_fotky(2, 5), Some((608, 1080)), None, false, "lyra.napoveda.fotka"),
                ("malá", popis_fotky(2, 5), Some((64, 48)), None, false, "lyra.napoveda.fotka"),
                ("dlhý popis", dlhy, Some((1920, 1080)), None, false, ""),
                (
                    "prezentácia",
                    popis_fotky(2, 5),
                    Some((1920, 1080)),
                    None,
                    true,
                    "lyra.napoveda.prezentacia",
                ),
                ("číta sa", popis_fotky(2, 5), None, None, false, "lyra.napoveda.fotka"),
                (
                    "chyba",
                    popis_fotky(2, 5),
                    None,
                    Some(ChybaFotky::Nezobrazitelna),
                    false,
                    "lyra.fotka.chyba",
                ),
                ("veľká", popis_fotky(2, 5), None, Some(ChybaFotky::Privelka), false, "lyra.fotka.velka"),
            ] {
                let mut f = PrehliadacFotiek::novy(st, popis);
                if let Some((w, h)) = obraz {
                    f.udalost(UdalostFotky::Obraz(ukazka::nahlad(5, w, h)));
                }
                if let Some(c) = chyba {
                    f.udalost(UdalostFotky::Chyba(c));
                }
                if prezentacia {
                    f.udalost(UdalostFotky::Prehraj);
                }
                let n = format!("fotka {} {meno} {}", vp.text(), j.kod());
                merat_kontrast(true);
                let mut k = f.kresli(&v, 1.0);
                merat_kontrast(false);
                let na_obraze = skontroluj(&n, &mut k, 1.0, st.popis.velkost, OKRAJ, true, 1, &mut chyby);
                if !text.is_empty() {
                    let cely = texty::text(j, text);
                    let zaciatok: String = cely.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
                    if !na_obraze.iter().any(|t| t.starts_with(&zaciatok)) {
                        chyby.push(format!("{n}: chýba text „{cely}“ ({na_obraze:?})"));
                    }
                }
            }
            // ďalšia fotka prezentácie je čistá – bez textu
            let mut f = PrehliadacFotiek::novy(st, popis_fotky(1, 3));
            f.udalost(UdalostFotky::Prehraj);
            f.udalost(UdalostFotky::Obraz(ukazka::nahlad(1, 1920, 1080)));
            merat_kontrast(true);
            let mut k = f.kresli(&v, 1.0);
            merat_kontrast(false);
            let textov = k.merania.take().unwrap_or_default().iter().filter(|m| !m.ikona).count();
            assert_eq!(textov, 0, "prezentácia je čistá");
            // stred obrazovky má farbu fotky (fotka je nakreslená), rohy sú čierne pri fotke na výšku
            let mut f = PrehliadacFotiek::novy(st, popis_fotky(1, 3));
            f.udalost(UdalostFotky::Obraz(ukazka::nahlad(1, 608, 1080)));
            let k = f.kresli(&v, 1.0);
            assert_ne!(k.p.body[540 * 1920 + 960] & 0xFF_FFFF, 0);
            assert_eq!(k.p.body[100 * 1920 + 100] & 0xFF_FFFF, 0);
        }
    }
    chyby.sort();
    chyby.dedup();
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

// ---------------------------------------------------------------------------------------------------------- hudba

#[test]
fn hudba_ovladanie_stav_a_obraz() {
    let skladba = |i: usize, n: usize| PopisSkladby {
        nazov: "03 Tichá noc, svätá noc – spieva detský zbor základnej umeleckej školy s orchestrom".into(),
        album: "Vianočné koledy a piesne z celého sveta v podaní detských zborov".into(),
        poradie: i,
        pocet: n,
    };
    let mut h = PrehravaHudbu::nova(bezna(), skladba(3, 12));
    assert_eq!(h.stav(), StavHudby::Otvara);
    for (k, p) in [
        (Kluc::Ok, PrikazHudby::PrehrajPauza),
        (Kluc::Vpravo, PrikazHudby::Dalsia),
        (Kluc::Dole, PrikazHudby::Dalsia),
        (Kluc::Vlavo, PrikazHudby::Predosla),
        (Kluc::Hore, PrikazHudby::Predosla),
        (Kluc::Spat, PrikazHudby::Zastav),
    ] {
        assert_eq!(h.kluc(k), Some(p), "{k:?}");
    }
    assert_eq!(h.kluc(Kluc::Ponuka), None);
    // stav sa kreslí len pri zmene
    assert!(h.nastav_stav(StavHudby::Hra));
    assert!(!h.nastav_stav(StavHudby::Hra));
    assert_eq!(h.text_stavu(Jazyk::Sk), format!("3 / 12 · {}", texty::text(Jazyk::Sk, "lyra.hudba.hra")));
    assert!(h.nastav_stav(StavHudby::Pauza));
    // nová skladba sa otvára
    assert!(h.nastav_skladbu(skladba(4, 12)));
    assert_eq!((h.stav(), h.skladba().poradie), (StavHudby::Otvara, 4));
    assert!(!h.nastav_skladbu(skladba(4, 12)));
    // jediná skladba bez poradia
    let jedna = PrehravaHudbu::nova(
        bezna(),
        PopisSkladby { nazov: "Pieseň".into(), poradie: 1, pocet: 1, ..Default::default() },
    );
    assert_eq!(jedna.text_stavu(Jazyk::En), texty::text(Jazyk::En, "lyra.hudba.otvara"));
    let mut chyby = Vec::new();
    for vp in VelkostPisma::VSETKY {
        let st = stupnica(vp);
        for j in Jazyk::VSETKY {
            let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
            for stav in [StavHudby::Otvara, StavHudby::Hra, StavHudby::Pauza] {
                for s in [
                    skladba(3, 12),
                    PopisSkladby { nazov: "a".into(), poradie: 1, pocet: 1, ..Default::default() },
                ] {
                    let mut h = PrehravaHudbu::nova(st, s);
                    h.nastav_stav(stav);
                    let n = format!("hudba {} {stav:?} {}", vp.text(), j.kod());
                    merat_kontrast(true);
                    let mut k = h.kresli(&v, 1.0);
                    merat_kontrast(false);
                    let na_obraze = skontroluj(&n, &mut k, 1.0, st.popis.velkost, OKRAJ, true, 3, &mut chyby);
                    if !na_obraze.contains(&h.text_stavu(j)) {
                        chyby.push(format!("{n}: chýba stav „{}“ ({na_obraze:?})", h.text_stavu(j)));
                    }
                    // stmavená obrazovka: priemerný jas plátna je nízky (najchladnejší režim, nič nesvieti naplno)
                    let jas: u64 =
                        k.p.body
                            .iter()
                            .map(|b| {
                                u64::from((b >> 16) & 0xFF) + u64::from((b >> 8) & 0xFF) + u64::from(b & 0xFF)
                            })
                            .sum();
                    let priemer = jas / (3 * k.p.body.len() as u64);
                    if priemer > 40 {
                        chyby.push(format!("{n}: obrazovka hudby je svetlá (priemer {priemer})"));
                    }
                }
            }
        }
    }
    chyby.sort();
    chyby.dedup();
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}
