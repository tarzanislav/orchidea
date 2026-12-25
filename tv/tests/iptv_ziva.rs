//! Živá TV v novom rozložení – ľavé menu, kategórie s počtami, mriežka staníc: pohyb medzi časťami, výber
//! kategórie, prehratie, obľúbená, príkazy menu (Filmy, História, Zdroje, prepínač), hľadanie cez hostiteľa,
//! program a logá len pre viditeľné (každé raz), myš; obraz pri každej veľkosti písma a v troch jazykoch
//! (bezpečná plocha, popis, prekrytie, kontrast, jeden rámik).

use orchidea_tv::iptv::{
    CastIptv, DruhVod, KategoriaStanic, OdozvaStanic, PrikazStanic, RelaciaZoznamu, SkupinaZoznamu,
    StanicaZoznamu, UdajeStanic, UdalostStanic, ZivaTv, ZonaZivej,
};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::Plagat;
use orchidea_tv::texty::Jazyk;
use orchidea_tv::{Kluc, Mys};
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, StupnicaTv, TV_AKCIA_BEZ_OREZANIA_X, TV_AKCIA_BEZ_OREZANIA_Y, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, TEMY, Tema};

const PLNE: bool = cfg!(target_arch = "x86_64");
const TERAZ: i64 = 1_796_416_200;
const SKUPINY: [&str; 5] =
    ["Správy", "Šport", "Filmy", "Deti", "Dokumenty a príroda z celého sveta vo vysokom rozlíšení"];

fn stupnica(v: VelkostPisma) -> StupnicaTv {
    StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, v))
}

fn udaje() -> UdajeStanic {
    let stanice: Vec<StanicaZoznamu> = (0..60)
        .map(|i| StanicaZoznamu {
            cislo: i as u32 + 1,
            meno: if i == 7 {
                "Stanica s veľmi dlhým menom, ktoré sa nezmestí".into()
            } else {
                format!("{} {}", SKUPINY[i % 5].split(' ').next().unwrap(), i + 1)
            },
            skupina: Some(SKUPINY[i % 5].into()),
            logo: i % 3 != 2,
            archiv: i % 4 == 0,
        })
        .collect();
    UdajeStanic {
        zdroj: "Domáca IPTV".into(),
        skupiny: SKUPINY.iter().map(|s| SkupinaZoznamu { meno: (*s).into(), pocet: 12 }).collect(),
        stanice,
        oblubene: vec![3, 10],
        posledna: Some(10),
        vod: true,
        menu_rozbalene: false,
        historia: Vec::new(),
        oblubene_vod: Vec::new(),
    }
}

fn k(o: &mut ZivaTv, kl: Kluc) -> OdozvaStanic {
    o.udalost(UdalostStanic::Kluc(kl))
}

fn do_zony(o: &mut ZivaTv, z: ZonaZivej) {
    for _ in 0..20 {
        if o.zameranie().0 == z {
            return;
        }
        k(o, Kluc::Vlavo);
    }
    panic!("zóna {z:?} nedosiahnutá");
}

/// H170: zameranie menu na Hľadať (blok pod Živou TV, Filmami a Seriálmi – vlastník 9. 12., bod 30).
fn na_hladat(o: &mut ZivaTv) {
    k(o, Kluc::Zaciatok);
    while o.menu().zamerana() != Some(orchidea_tv::iptv::CastIptv::Hladat) {
        k(o, Kluc::Dole);
    }
}

fn rel(nazov: &str, od: i64, koniec: i64) -> RelaciaZoznamu {
    RelaciaZoznamu { nazov: nazov.into(), od, koniec: Some(koniec) }
}

/// Odpovie programom a logami na všetko, čo obrazovka pýta.
fn odpovedz(o: &mut ZivaTv) {
    o.udalost(UdalostStanic::Cas { teraz: TERAZ, posun_s: 3600 });
    for i in o.potrebny_program() {
        let (teraz, dalej) = match i % 4 {
            0 => (None, None),
            1 => (
                Some(rel("Večerné správy a počasie", TERAZ - 900, TERAZ + 1800)),
                Some(rel("Šport", TERAZ + 1800, TERAZ + 3600)),
            ),
            _ => {
                (Some(rel("Film", TERAZ - 3000, TERAZ + 2400)), Some(rel("Noc", TERAZ + 2400, TERAZ + 9000)))
            }
        };
        o.udalost(UdalostStanic::Program { stanica: i, teraz, dalej });
    }
    for i in o.potrebne_loga() {
        let (w, h) = if i % 2 == 0 { (160, 90) } else { (64, 64) };
        let body = (0..w * h).map(|p| if (p / w + p % w) % 16 < 8 { 0xE04040 } else { 0xF0F0F0 }).collect();
        o.udalost(UdalostStanic::Logo(i, Plagat { body, w, h }));
    }
}

#[test]
fn kategorie_mriezka_prehratie_a_oblubene() {
    // väčšie písmo: 60 staníc sa nezmestí na jednu obrazovku (pri Bežnom áno – hustá mriežka)
    let mut o = ZivaTv::nova(stupnica(VelkostPisma::Vacsie), udaje());
    assert_eq!(o.aktivna_kategoria(), KategoriaStanic::Oblubene);
    assert_eq!(o.stanice(), [3, 10]);
    assert_eq!(o.zameranie(), (ZonaZivej::Mriezka, Some(10)), "posledná pozeraná");
    // do kategórií, na Všetky
    do_zony(&mut o, ZonaZivej::Kategorie);
    k(&mut o, Kluc::Dole);
    k(&mut o, Kluc::Ok);
    assert_eq!(o.aktivna_kategoria(), KategoriaStanic::Vsetky);
    assert_eq!(o.stanice().len(), 60);
    assert_eq!(o.zameranie(), (ZonaZivej::Mriezka, Some(0)));
    // mriežka: ▶ o stanicu, ▼ o rad; zameraná stále viditeľná
    k(&mut o, Kluc::Vpravo);
    assert_eq!(o.zameranie().1, Some(1));
    for _ in 0..8 {
        k(&mut o, Kluc::Dole);
    }
    let z = o.zameranie().1.unwrap();
    assert!(z > 8 && o.viditelne().contains(&z) && !o.viditelne().contains(&0), "{z}");
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, Some(PrikazStanic::Prehraj(z)));
    assert_eq!(k(&mut o, Kluc::Ponuka).prikaz, Some(PrikazStanic::Oblubena(z, true)));
    assert_eq!(k(&mut o, Kluc::Ponuka).prikaz, Some(PrikazStanic::Oblubena(z, false)));
    // Home / End, skok na písmeno
    k(&mut o, Kluc::Koniec);
    assert_eq!(o.zameranie().1, Some(59));
    k(&mut o, Kluc::Zaciatok);
    assert_eq!(o.zameranie().1, Some(0));
    k(&mut o, Kluc::Znak('d'));
    assert_eq!(o.zameranie().1, Some(3), "Deti 4");
    // skupina zdroja: len jej stanice
    do_zony(&mut o, ZonaZivej::Kategorie);
    k(&mut o, Kluc::Dole);
    k(&mut o, Kluc::Dole);
    k(&mut o, Kluc::Ok);
    assert_eq!(o.aktivna_kategoria(), KategoriaStanic::Skupina(1));
    assert_eq!(o.stanice(), (0..60).filter(|i| i % 5 == 1).collect::<Vec<_>>());
    assert_eq!(k(&mut o, Kluc::Spat).prikaz, Some(PrikazStanic::Zavriet));
}

#[test]
fn prikazy_menu_a_prepinac() {
    let mut o = ZivaTv::nova(StupnicaTv::REFERENCNA, udaje());
    do_zony(&mut o, ZonaZivej::Menu);
    // H120: aktívna časť menu = obsah – H452: kategória Obľúbené v stĺpci patrí Živej TV, zameranie v menu na nej
    assert_eq!(o.menu().zamerana(), Some(CastIptv::ZivaTv));
    // H170 (vlastník 9. 12., bod 30): blok Živá TV · Filmy · Seriály hore, Hľadať · Obľúbené · História pod ním
    k(&mut o, Kluc::Zaciatok);
    assert_eq!(o.menu().zamerana(), Some(CastIptv::ZivaTv));
    k(&mut o, Kluc::Dole);
    // H120: Filmy v tej istej obrazovke – kategórie VOD si vypýta od hostiteľa, zameranie do stĺpca kategórií
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, Some(PrikazStanic::Vod(DruhVod::Filmy)));
    assert_eq!(o.menu().aktivna(), CastIptv::Filmy, "aktívne sú Filmy (obsah ich ukazuje)");
    assert_eq!(o.zameranie().0, ZonaZivej::Kategorie);
    assert!(o.vod().is_some());
    k(&mut o, Kluc::Vlavo);
    k(&mut o, Kluc::Dole);
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, Some(PrikazStanic::Vod(DruhVod::Serialy)));
    k(&mut o, Kluc::Vlavo);
    assert_eq!(o.menu().zamerana(), Some(CastIptv::Serialy));
    // H452: Hľadať · Obľúbené · História
    for _ in 0..3 {
        k(&mut o, Kluc::Dole);
    }
    assert_eq!(o.menu().zamerana(), Some(CastIptv::Historia));
    // História = kategória obrazovky (prázdna: hlásenie, zameranie ostane v menu)
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, None);
    assert_eq!(o.aktivna_kategoria(), KategoriaStanic::Historia);
    assert!(o.kategorie().contains(&KategoriaStanic::Historia));
    assert_eq!(o.zameranie().0, ZonaZivej::Menu);
    k(&mut o, Kluc::Koniec);
    k(&mut o, Kluc::Hore);
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, Some(PrikazStanic::Zdroje));
    // prepínač: obsah sa posunie (stĺpec ďalej vpravo)
    let pred = o.menu().sirka();
    k(&mut o, Kluc::Dole);
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, Some(PrikazStanic::MenuRozbalene(true)));
    assert!(o.menu().sirka() > pred);
    // Obľúbené v menu = záložky Filmy · Seriály · TV (obľúbené sú len stanice – TV), zameranie do stĺpca záložiek;
    // OK na záložke do mriežky
    k(&mut o, Kluc::Zaciatok);
    while o.menu().zamerana() != Some(CastIptv::Oblubene) {
        k(&mut o, Kluc::Dole);
    }
    k(&mut o, Kluc::Ok);
    assert_eq!(o.aktivna_kategoria(), KategoriaStanic::Oblubene);
    assert_eq!(o.zalozka_oblubenych(), Some(orchidea_tv::iptv::ZalozkaOblubenych::Tv));
    assert_eq!(o.zameranie().0, ZonaZivej::Kategorie);
    k(&mut o, Kluc::Ok);
    assert_eq!(o.zameranie().0, ZonaZivej::Mriezka);
}

#[test]
fn hladanie_cez_hostitela() {
    let mut o = ZivaTv::nova(StupnicaTv::REFERENCNA, udaje());
    do_zony(&mut o, ZonaZivej::Menu);
    na_hladat(&mut o);
    k(&mut o, Kluc::Ok);
    assert!(o.hladanie().is_some());
    for c in "šport".chars() {
        k(&mut o, Kluc::Znak(c));
    }
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, Some(PrikazStanic::Hladaj("šport".into())));
    assert!(o.hladanie().is_none());
    assert_eq!(o.aktivna_kategoria(), KategoriaStanic::Vysledky);
    assert!(o.kategorie().contains(&KategoriaStanic::Vysledky));
    assert!(o.stanice().is_empty(), "kým hostiteľ neodpovie");
    o.udalost(UdalostStanic::Vysledky(vec![1, 6, 999]));
    assert_eq!(o.stanice(), [1, 6], "neplatný index sa zahodí");
    k(&mut o, Kluc::Vpravo);
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, Some(PrikazStanic::Prehraj(1)));
}

/// H70 (vlastník 7. 12. 21:01 na 02): v hľadaní ◀ najprv pohyb v klávesnici, na ľavom okraji zavrie hľadanie
/// a zameria ľavé menu na Hľadať (aktívna časť ostane Živá TV); OK v menu otvorí hľadanie znova, Späť ho zavrie.
#[test]
fn h70_hladanie_vlavo_do_menu() {
    use orchidea_tv::iptv::CastIptv;
    let mut o = ZivaTv::nova(StupnicaTv::REFERENCNA, udaje());
    do_zony(&mut o, ZonaZivej::Menu);
    na_hladat(&mut o);
    k(&mut o, Kluc::Ok);
    assert!(o.hladanie().is_some());
    k(&mut o, Kluc::Znak('a'));
    k(&mut o, Kluc::Hore);
    k(&mut o, Kluc::Vpravo);
    k(&mut o, Kluc::Vlavo);
    assert!(o.hladanie().is_some(), "◀ v klávesnici = pohyb");
    let mut n = 0;
    while o.hladanie().is_some() && n < 20 {
        k(&mut o, Kluc::Vlavo);
        n += 1;
    }
    assert!(o.hladanie().is_none(), "◀ na ľavom okraji zavrie hľadanie");
    assert_eq!(o.zameranie().0, ZonaZivej::Menu);
    assert!(o.menu().v_menu());
    assert_eq!(o.menu().zamerana(), Some(CastIptv::Hladat));
    // H120: aktívna časť menu = obsah (H452: kategória Obľúbené v stĺpci Živej TV)
    assert_eq!(o.menu().aktivna(), CastIptv::ZivaTv);
    k(&mut o, Kluc::Ok);
    assert!(o.hladanie().is_some(), "OK v menu = hľadanie znova");
    k(&mut o, Kluc::Spat);
    assert!(o.hladanie().is_none());
}

#[test]
fn program_a_loga_len_pre_viditelne_a_raz() {
    let mut o = ZivaTv::nova(stupnica(VelkostPisma::Vacsie), UdajeStanic { oblubene: vec![], ..udaje() });
    o.udalost(UdalostStanic::Cas { teraz: TERAZ, posun_s: 0 });
    let v = o.viditelne();
    assert!(v.len() >= 6 && v.len() < 60, "viditeľných {}", v.len());
    assert_eq!(o.potrebny_program(), v);
    assert!(o.potrebny_program().is_empty(), "každá raz");
    assert_eq!(o.potrebne_loga(), v.iter().copied().filter(|i| i % 3 != 2).collect::<Vec<_>>());
    assert!(o.potrebne_loga().is_empty());
}

#[test]
fn mys_menu_kategorie_a_karty() {
    let mut o = ZivaTv::nova(StupnicaTv::REFERENCNA, UdajeStanic { oblubene: vec![], ..udaje() });
    // karta pod kurzorom sa zameria, klik prehrá
    let karta = o.zamerana_karta().unwrap();
    let (x, y) = (karta.x + karta.w * 1.5 + 20.0, karta.y + karta.h / 2.0);
    assert!(o.mys(Mys::Pohyb { x, y }).prekresli.is_some());
    let z = o.zameranie().1.unwrap();
    assert_eq!(o.mys(Mys::Stlacenie { x, y }).prikaz, Some(PrikazStanic::Prehraj(z)));
    // ikona menu: zameranie do menu a OK
    // H170: Filmy sú druhá položka (blok Živá TV · Filmy · Seriály hore)
    let m = o.menu().polozka(1);
    let o2 = o.mys(Mys::Stlacenie { x: m.x + m.w / 2.0, y: m.y + m.h / 2.0 });
    assert_eq!(o2.prikaz, Some(PrikazStanic::Vod(DruhVod::Filmy)));
    // H120: Filmy v tej istej obrazovke – klik ako OK: zameranie do stĺpca kategórií VOD
    assert_eq!(o.zameranie().0, ZonaZivej::Kategorie);
}

/// H116: vodorovne bezpečná plocha akcie (3,5 %, ako knižnica S3), zvislo 5 %.
fn v_bezpecnej_ploche(x: f32, y: f32, w: f32, h: f32) -> bool {
    x >= TV_AKCIA_BEZ_OREZANIA_X - 0.5
        && x + w <= 1920.0 - TV_AKCIA_BEZ_OREZANIA_X + 0.5
        && y >= TV_AKCIA_BEZ_OREZANIA_Y - 0.5
        && y + h <= 1080.0 - TV_AKCIA_BEZ_OREZANIA_Y + 0.5
}

/// Súvislé oblasti bodov presne farby `f` väčšie ako 40 × 40 (rámiky zamerania).
fn ramiky(p: &orchidea_pismo::Platno, f: u32) -> usize {
    let (w, h) = (p.sirka, p.vyska);
    let mut videny = vec![false; w * h];
    let mut pocet = 0;
    for start in 0..w * h {
        if videny[start] || p.body[start] != f {
            continue;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        let mut z = vec![start];
        videny[start] = true;
        while let Some(i) = z.pop() {
            let (x, y) = (i % w, i / w);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            for j in [i.wrapping_sub(1), i + 1, i.wrapping_sub(w), i + w] {
                if j < w * h && (j / w == y || j % w == x) && !videny[j] && p.body[j] == f {
                    videny[j] = true;
                    z.push(j);
                }
            }
        }
        // H130: pri mierke 0,55 (Menšie na 55″) je prepínač zobrazenia nižší ako 40 bodov
        if x1 - x0 >= 40 && y1 - y0 >= 30 {
            pocet += 1;
        }
    }
    pocet
}

/// Stavy na kontrolu obrazu: mriežka, kategórie, menu s názvami, menu len s ikonami (bublina), prázdne Obľúbené.
#[test]
fn historia_ako_kategoria() {
    let n = udaje().stanice.len();
    let mut o =
        ZivaTv::nova(StupnicaTv::REFERENCNA, UdajeStanic { historia: vec![5, 2, 5, n + 3], ..udaje() });
    let kat = o.kategorie().to_vec();
    let i = kat.iter().position(|&q| q == KategoriaStanic::Historia).expect("História v stĺpci");
    assert_eq!(kat[i - 1], KategoriaStanic::Oblubene, "História hneď za Obľúbenými");
    // z menu: kategória História, zameranie v mriežke, poradie od najnovšej, bez opakovania a mimo zoznamu
    do_zony(&mut o, ZonaZivej::Menu);
    // H120: zameranie v menu je na aktívnej časti (obsah – Obľúbené) – na Históriu od začiatku
    k(&mut o, Kluc::Zaciatok);
    while o.menu().zamerana() != Some(CastIptv::Historia) {
        k(&mut o, Kluc::Dole);
    }
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, None);
    assert_eq!(o.aktivna_kategoria(), KategoriaStanic::Historia);
    assert_eq!(o.stanice(), &[5, 2]);
    assert_eq!(o.zameranie(), (ZonaZivej::Mriezka, Some(5)));
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, Some(PrikazStanic::Prehraj(5)));
    // prázdna História zmizne zo stĺpca po prechode inam
    let mut p = ZivaTv::nova(StupnicaTv::REFERENCNA, udaje());
    assert!(!p.kategorie().contains(&KategoriaStanic::Historia));
    do_zony(&mut p, ZonaZivej::Menu);
    // H120: zameranie na aktívnej časti (Obľúbené) – na Históriu od začiatku
    k(&mut p, Kluc::Zaciatok);
    while p.menu().zamerana() != Some(CastIptv::Historia) {
        k(&mut p, Kluc::Dole);
    }
    k(&mut p, Kluc::Ok);
    assert!(p.kategorie().contains(&KategoriaStanic::Historia));
    while p.menu().zamerana() != Some(CastIptv::ZivaTv) {
        k(&mut p, Kluc::Hore);
    }
    k(&mut p, Kluc::Ok);
    assert_eq!(p.aktivna_kategoria(), KategoriaStanic::Vsetky);
    assert!(!p.kategorie().contains(&KategoriaStanic::Historia));
}

/// Stavy obrazovky na skúšku čitateľnosti: (meno, obrazovka, kľúč mena v bubline menu – leží nad stĺpcom).
fn stavy(st: StupnicaTv) -> Vec<(&'static str, ZivaTv, Option<&'static str>)> {
    let mut v = Vec::new();
    let mut o = ZivaTv::nova(st, UdajeStanic { oblubene: vec![], ..udaje() });
    odpovedz(&mut o);
    v.push(("mriežka", o.clone(), None));
    do_zony(&mut o, ZonaZivej::Kategorie);
    k(&mut o, Kluc::Dole);
    v.push(("kategórie", o.clone(), None));
    do_zony(&mut o, ZonaZivej::Menu);
    k(&mut o, Kluc::Dole);
    v.push(("menu ikony", o.clone(), Some("menu.filmy")));
    let mut m = ZivaTv::nova(st, UdajeStanic { oblubene: vec![], menu_rozbalene: true, ..udaje() });
    odpovedz(&mut m);
    do_zony(&mut m, ZonaZivej::Menu);
    v.push(("menu názvy", m, None));
    let mut p = ZivaTv::nova(st, UdajeStanic { oblubene: vec![0], ..udaje() });
    odpovedz(&mut p);
    k(&mut p, Kluc::Ponuka);
    v.push(("prázdne obľúbené", p, None));
    let mut h = ZivaTv::nova(st, UdajeStanic { oblubene: vec![], ..udaje() });
    odpovedz(&mut h);
    do_zony(&mut h, ZonaZivej::Menu);
    while h.menu().zamerana() != Some(CastIptv::Historia) {
        k(&mut h, Kluc::Dole);
    }
    k(&mut h, Kluc::Ok);
    v.push(("prázdna história", h, Some("menu.historia")));
    // zobrazenie v riadkoch (vlastník 7. 12. 21:15): stanice s programom, bez programu, dlhé meno, obľúbené
    let mut rr = ZivaTv::nova(st, udaje());
    odpovedz(&mut rr);
    do_zony(&mut rr, ZonaZivej::Kategorie);
    k(&mut rr, Kluc::Dole);
    k(&mut rr, Kluc::Ok);
    rr.nastav_riadky(true);
    odpovedz(&mut rr);
    k(&mut rr, Kluc::Dole);
    k(&mut rr, Kluc::Dole);
    v.push(("riadky", rr.clone(), None));
    k(&mut rr, Kluc::Zaciatok);
    k(&mut rr, Kluc::Hore);
    v.push(("prepínač zobrazenia", rr, None));
    v
}

/// Prepínač Mriežka · Riadky (vlastník 7. 12. 21:15): z prvého radu ▲ na prepínač, OK prepne, ▼ späť do staníc;
/// v riadkoch jeden stĺpec, ▲▼ po staniciach, OK prehrá; voľba ostane pri výmene zoznamu.
#[test]
fn riadky_a_prepinac_zobrazenia() {
    let mut o = ZivaTv::nova(stupnica(VelkostPisma::Bezne), UdajeStanic { oblubene: vec![], ..udaje() });
    k(&mut o, Kluc::Zaciatok);
    assert_eq!(o.zameranie(), (ZonaZivej::Mriezka, Some(0)));
    assert!(k(&mut o, Kluc::Hore).prekresli.is_some());
    assert_eq!(o.zameranie().0, ZonaZivej::Zobrazenie);
    assert!(!o.riadky());
    assert!(k(&mut o, Kluc::Ok).prekresli.is_some());
    assert!(o.riadky());
    let (s, r) = o.rozmer_mriezky();
    assert!(s == 1 && r >= 5, "riadky: {s} × {r}");
    k(&mut o, Kluc::Dole);
    assert_eq!(o.zameranie(), (ZonaZivej::Mriezka, Some(0)));
    k(&mut o, Kluc::Dole);
    assert_eq!(o.zameranie().1, Some(1));
    assert_eq!(k(&mut o, Kluc::Vpravo), OdozvaStanic::default(), "v riadkoch nie je stĺpec vpravo");
    assert_eq!(k(&mut o, Kluc::Ok).prikaz, Some(PrikazStanic::Prehraj(1)));
    for _ in 0..20 {
        k(&mut o, Kluc::Dole);
    }
    let z = o.zameranie().1.unwrap();
    assert!(z >= 20 && o.viditelne().contains(&z) && !o.viditelne().contains(&0), "posun po riadkoch: {z}");
    o.vymen_udaje(udaje());
    assert!(o.riadky(), "voľba ostane pri novom zozname");
    o.nastav_riadky(false);
    assert!(o.rozmer_mriezky().0 > 1);
    // z prepínača ◀ do kategórií
    k(&mut o, Kluc::Zaciatok);
    k(&mut o, Kluc::Hore);
    k(&mut o, Kluc::Vlavo);
    assert_eq!(o.zameranie().0, ZonaZivej::Kategorie);
}

#[test]
fn obraz_citatelny_pri_kazdej_velkosti_a_jazyku() {
    let velkosti = if PLNE { VelkostPisma::VSETKY.to_vec() } else { vec![VelkostPisma::Najvacsie] };
    // televízor pri 05 (95 × 54 cm) vo všetkých jazykoch; 32″ a 55″ (zásada vlastníka 16:46 – kompozícia
    // pri každej veľkosti písma a viacerých televízoroch) v češtine a téme Noc
    let televizory: &[(u8, u8)] = if PLNE { &[(95, 54), (71, 40), (121, 68)] } else { &[(95, 54)] };
    let mut chyby = Vec::new();
    for &(sw, sh) in televizory {
        for &vp in &velkosti {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp));
            let hlavny = (sw, sh) == (95, 54);
            let jazyky = if hlavny && matches!(vp, VelkostPisma::Bezne | VelkostPisma::Najvacsie) {
                Jazyk::VSETKY.to_vec()
            } else {
                vec![Jazyk::Cs]
            };
            let temy: Vec<&Tema> = if PLNE && hlavny && vp == VelkostPisma::Bezne {
                TEMY.iter().copied().filter(|t| t.tmava).collect()
            } else {
                vec![&NOC]
            };
            let stavy = stavy(st);
            for j in jazyky {
                for t in &temy {
                    for (n, o, bublina) in &stavy {
                        let meno = format!("TV {sw}×{sh} {} {} {} {n}", vp.text(), j.kod(), t.meno);
                        merat_kontrast(true);
                        let mut kr =
                            o.kresli(&Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j }, 1.0);
                        merat_kontrast(false);
                        assert_eq!(ramiky(&kr.p, t.zameranie), 1, "{meno}: rámikov zamerania");
                        let merania: Vec<Meranie> = kr.merania.take().unwrap_or_default();
                        for m in &merania {
                            if let Some(min) = pozadovany_kontrast(t, m, true)
                                && m.najmensi + 1e-6 < min
                            {
                                chyby.push(format!(
                                    "{meno}: „{}“ {:.2} : 1, treba {min} ({:.0}, {:.0})",
                                    m.co, m.najmensi, m.x, m.y
                                ));
                            }
                        }
                        let texty: Vec<&Meranie> =
                            merania.iter().filter(|m| !m.ikona && !m.co.trim().is_empty()).collect();
                        assert!(texty.len() >= 4, "{meno}: málo textov");
                        for m in &texty {
                            assert!(v_bezpecnej_ploche(m.x, m.y, m.w, m.h), "{meno}: „{}“ mimo", m.co);
                            // H116: mená staníc, relácie a stĺpec kategórií o 1/3 menšie – najmenší rez názvu karty
                            assert!(
                                m.velkost + 1e-3 >= st.nazov_karty().velkost,
                                "{meno}: „{}“ menší ako názov karty",
                                m.co
                            );
                        }
                        // bublina mena v menu leží nad stĺpcom kategórií – prekrytie s ňou je zámer
                        let meno_bubliny = bublina.map(|kl| orchidea_tv::texty::text(j, kl));
                        for (i, a) in texty.iter().enumerate() {
                            for b in &texty[i + 1..] {
                                if meno_bubliny.is_some_and(|mb| a.co == mb || b.co == mb) {
                                    continue;
                                }
                                let prekryv =
                                    a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y;
                                assert!(!prekryv, "{meno}: „{}“ cez „{}“", a.co, b.co);
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

/// Hustota mriežky: 6. 12. 16:35 vlastník chcel hustejšiu (5 × 3 → 8 × 6), 7. 12. 21:15 menej stĺpcov (nie 7 –
/// okolo 5 pri 1080p podľa veľkosti písma) a širší stĺpec kategórií. [F] TV pri 05 (95 × 54 cm), Bežné: 5 × 4 pri menu
/// s ikonami, 4 × 4 s názvami; pri každej veľkosti písma a televízore aspoň 3 × 2. H116 (8. 12.: pásy, užšie menu
/// a stĺpec kategórií): karta ~228 bodov ako 7. 12., o stĺpec viac – 5 × 4 s názvami (skúška rozlozenie_obrazovky).
/// **H202 (10. 12. 19:14):** Mriežka v dvoch stĺpcoch s názvom relácie – pri Bežnom písme 2 × aspoň 8; pri každej
/// veľkosti písma a televízore aspoň 1 × 3.
#[test]
fn husta_mriezka_pri_beznom_pisme() {
    let stanice: Vec<StanicaZoznamu> = (0..100)
        .map(|i| StanicaZoznamu {
            cislo: i + 1,
            meno: format!("S {i}"),
            skupina: None,
            logo: true,
            archiv: false,
        })
        .collect();
    let o = ZivaTv::nova(stupnica(VelkostPisma::Bezne), UdajeStanic { stanice: stanice.clone(), ..udaje() });
    let (s, r) = o.rozmer_mriezky();
    // H202 (vlastník 10. 12. 19:14): dva stĺpce s reláciou (18 staníc naraz; predtým 6 × 4 logá bez relácie)
    assert!(s == 2 && r >= 8, "Bežné písmo: {s} × {r}");
    for vp in VelkostPisma::VSETKY {
        for (sw, sh) in [(95, 54), (71, 40), (121, 68)] {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp));
            for menu_rozbalene in [false, true] {
                let o = ZivaTv::nova(st, UdajeStanic { stanice: stanice.clone(), menu_rozbalene, ..udaje() });
                let (s, r) = o.rozmer_mriezky();
                assert!(s >= 1 && r >= 3, "TV {sw}×{sh} {} (názvy {menu_rozbalene}): {s} × {r}", vp.text());
            }
        }
    }
}

/// H57: pozadie a podložky stĺpca a menu v pamäti – obraz z pamäte je bod po bode rovnaký ako po novom nakreslení
/// podkladu (aj po prepnutí stavu menu, témy či mierky a späť).
#[test]
fn podklad_z_pamate_rovnaky_obraz() {
    let st = stupnica(VelkostPisma::Bezne);
    let stavy = stavy(st);
    let temy: &[&Tema] = if PLNE { &[&NOC, TEMY[1]] } else { &[&NOC] };
    for &tema in temy {
        let v = Vzhlad { tema, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
        // vzor: pred každým kreslením iná mierka – podklad sa nakreslí nanovo
        let vzory: Vec<_> = stavy
            .iter()
            .map(|(_, s, _)| {
                let _ = s.kresli(&v, 0.5);
                s.kresli(&v, 1.0).p
            })
            .collect();
        for (i, (meno, s, _)) in stavy.iter().enumerate().rev() {
            assert!(s.kresli(&v, 1.0).p == vzory[i], "{meno}: obraz z pamäte iný");
            assert!(s.kresli(&v, 1.0).p == vzory[i], "{meno}: druhé kreslenie z pamäte iné");
        }
    }
}

/// H57 bod 4: obrazovka bez menu a menu nakreslené hostiteľom (`kresli_podlozky` + `kresli_polozky`) dajú ten istý
/// obraz ako celé kreslenie – bod po bode, vo všetkých stavoch (aj menu s názvami a zamerané).
#[test]
fn bez_menu_a_menu_hostitela_ako_cele() {
    let st = stupnica(VelkostPisma::Bezne);
    let mierky: &[f32] = if PLNE { &[2.0 / 3.0, 1.0] } else { &[1.0] };
    for &m in mierky {
        let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
        for (meno, s, _) in stavy(st) {
            let cele = s.kresli(&v, m).p;
            let mut k = s.kresli_bez_menu(&v, m);
            s.menu().kresli_podlozky(&mut k, &v);
            s.menu().kresli_polozky(&mut k, &v);
            let rozdiel = cele.body.iter().zip(&k.p.body).filter(|(a, b)| a != b).count();
            assert_eq!(rozdiel, 0, "{meno}, mierka {m}: {rozdiel} bodov iných ako celé kreslenie");
        }
    }
}

/// H57 bod 3: pri pohybe v mriežke (bez posunu) sa prekreslí len stará a nová karta a riadok pod mriežkou (dve
/// časti); `kresli_oblast` aj `kresli_casti` dajú výrezy bod po bode rovnaké ako tie isté kusy z celého kreslenia
/// a zmenené body ležia v častiach – v mriežke, v kategóriách aj v menu, s menu aj bez neho, pri 720p a 1080p.
#[test]
fn kresli_oblast_ako_kus_celeho() {
    let st = stupnica(VelkostPisma::Bezne);
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let mierky: &[f32] = if PLNE { &[2.0 / 3.0, 1.0] } else { &[1.0] };
    let kroky = [
        Kluc::Vpravo,
        Kluc::Vpravo,
        Kluc::Dole,
        Kluc::Vlavo,
        Kluc::Hore,
        Kluc::Dole,
        Kluc::Dole,
        Kluc::Dole,
        Kluc::Dole,
        Kluc::Dole,
        Kluc::Dole,
        Kluc::Hore,
        Kluc::Vlavo,
        Kluc::Vlavo,
        Kluc::Vlavo,
        Kluc::Vlavo,
        Kluc::Vlavo,
        Kluc::Vlavo,
        Kluc::Vlavo,
        Kluc::Vlavo,
        Kluc::Vlavo,
        Kluc::Dole,
        Kluc::Vpravo,
    ];
    for &m in mierky {
        for s_menu in [true, false] {
            let mut o = ZivaTv::nova(st, UdajeStanic { oblubene: vec![], ..udaje() });
            odpovedz(&mut o);
            let kresli = |o: &ZivaTv| if s_menu { o.kresli(&v, m) } else { o.kresli_bez_menu(&v, m) };
            let mut pred = kresli(&o).p;
            let mut male = 0;
            for (n, &kl) in kroky.iter().enumerate() {
                let odozva = k(&mut o, kl);
                // časti hneď po klávese (odpoveď s programom a logami ich zmaže – potom platí celá oblasť)
                let casti_hned = o.casti_prekreslenia().to_vec();
                odpovedz(&mut o);
                let cele = kresli(&o);
                let Some(oblast) = odozva.prekresli else {
                    assert!(cele.p == pred, "krok {n} {kl:?}: bez prekreslenia, ale obraz sa zmenil");
                    continue;
                };
                // H120: odpoveď (program, logá) má vlastné časti – platia časti klávesu, inak jeho celá oblasť
                let casti = if casti_hned.is_empty() { vec![oblast] } else { casti_hned.clone() };
                let plocha = if casti_hned.is_empty() { &casti } else { &casti_hned };
                if plocha.iter().map(|c| c.w * c.h).sum::<f32>() < 1920.0 * 1080.0 / 4.0 {
                    male += 1;
                }
                let v_castiach = |bx: f32, by: f32| {
                    casti.iter().any(|c| {
                        bx >= (c.x * m).floor()
                            && bx < ((c.x + c.w) * m).ceil()
                            && by >= (c.y * m).floor()
                            && by < ((c.y + c.h) * m).ceil()
                    })
                };
                for (i, (a, b)) in pred.body.iter().zip(&cele.p.body).enumerate() {
                    if a != b {
                        let (bx, by) = ((i % cele.p.sirka) as f32, (i / cele.p.sirka) as f32);
                        assert!(
                            v_castiach(bx, by),
                            "krok {n} {kl:?} (mierka {m}, menu {s_menu}): zmenený bod ({bx}, {by}) mimo {casti:?}"
                        );
                    }
                }
                let (skutocna, vyrez) = o.kresli_oblast(&v, m, oblast, s_menu);
                let (skutocna2, vzor) = orchidea_tv::kreslenie::vyrez(&cele, oblast);
                assert_eq!(skutocna, skutocna2);
                assert!(
                    vyrez == vzor,
                    "krok {n} {kl:?} (mierka {m}, menu {s_menu}): výrez iný ako kus celého"
                );
                for ((sk, vy), c) in o.kresli_casti(&v, m, &casti, s_menu).into_iter().zip(&casti) {
                    let (sk2, vz) = orchidea_tv::kreslenie::vyrez(&cele, *c);
                    assert!(
                        sk == sk2 && vy == vz,
                        "krok {n} {kl:?} (mierka {m}, menu {s_menu}): časť {c:?} iná"
                    );
                }
                pred = cele.p;
            }
            assert!(male >= 5, "pohyb v mriežke prekreslí malú oblasť ({male}×)");
        }
    }
}

/// H82 (A 7502245377): nový zoznam staníc z obnovy zo siete – zameranie ostane na tej istej stanici (podľa čísla
/// a mena) aj pri inom poradí, skupina podľa mena, logá a program staníc, ktoré ostali, sa nepýtajú znova;
/// zmiznutá stanica → tá istá pozícia; prázdne Obľúbené → Všetky.
#[test]
fn vymena_zoznamu_zachova_miesto() {
    let mut o = ZivaTv::nova(stupnica(VelkostPisma::Vacsie), udaje());
    // skupina Šport (Obľúbené, Všetky, Správy, Šport), tretia stanica v nej
    do_zony(&mut o, ZonaZivej::Kategorie);
    for _ in 0..3 {
        k(&mut o, Kluc::Dole);
    }
    k(&mut o, Kluc::Ok);
    assert_eq!(o.aktivna_kategoria(), KategoriaStanic::Skupina(1));
    k(&mut o, Kluc::Vpravo);
    k(&mut o, Kluc::Vpravo);
    odpovedz(&mut o);
    let stara = o.zameranie().1.unwrap();
    let meno = udaje().stanice[stara].meno.clone();
    // nový zoznam: opačné poradie, bez prvej stanice, skupiny v inom poradí
    let mut u = udaje();
    u.stanice.remove(0);
    u.stanice.reverse();
    u.skupiny.reverse();
    u.oblubene = Vec::new();
    u.posledna = None;
    let u2 = u.clone();
    o.vymen_udaje(u);
    let sport = u2.skupiny.iter().position(|s| s.meno == "Šport").unwrap();
    assert_eq!(o.aktivna_kategoria(), KategoriaStanic::Skupina(sport), "skupina podľa mena");
    let (zona, nova) = o.zameranie();
    assert_eq!(zona, ZonaZivej::Mriezka);
    assert_eq!(u2.stanice[nova.unwrap()].meno, meno, "tá istá stanica");
    assert!(o.viditelne().contains(&nova.unwrap()));
    assert!(o.potrebne_loga().is_empty() && o.potrebny_program().is_empty(), "nič sa nepýta znova");
    // zmiznutá zameraná stanica → tá istá pozícia
    let poz = o.stanice().iter().position(|&i| Some(i) == nova).unwrap();
    let mut u3 = u2.clone();
    u3.stanice.remove(nova.unwrap());
    o.vymen_udaje(u3);
    assert_eq!(
        o.stanice().iter().position(|&i| Some(i) == o.zameranie().1),
        Some(poz.min(o.stanice().len() - 1))
    );
    // Obľúbené bez staníc → Všetky
    let mut o = ZivaTv::nova(stupnica(VelkostPisma::Bezne), udaje());
    assert_eq!(o.aktivna_kategoria(), KategoriaStanic::Oblubene);
    o.vymen_udaje(UdajeStanic { oblubene: Vec::new(), ..udaje() });
    assert_eq!(o.aktivna_kategoria(), KategoriaStanic::Vsetky);
    assert_eq!(o.zameranie().1, Some(10), "zameraná stanica ostala");
}

/// Menu bez OK v Živej TV: po pokoji sa kategória (Obľúbené, História, Živá TV) ukáže hneď a zameranie ostane
/// v menu; Filmy pošlú hostiteľovi príkaz VOD; Hľadať len cez OK (klávesnica by vzala klávesy).
#[test]
fn menu_bez_ok_v_zivej_tv() {
    let mut o = ZivaTv::nova(stupnica(VelkostPisma::Bezne), UdajeStanic { historia: vec![2, 5], ..udaje() });
    odpovedz(&mut o);
    assert_eq!(o.potrebny_pokoj(), None, "zameranie v obsahu");
    do_zony(&mut o, ZonaZivej::Menu);
    // H120: zameranie v menu je na aktívnej časti (obsah – Obľúbené) – na Históriu od začiatku
    k(&mut o, Kluc::Zaciatok);
    while o.menu().zamerana() != Some(CastIptv::Historia) {
        k(&mut o, Kluc::Dole);
    }
    assert!(o.potrebny_pokoj().is_some());
    let r = o.udalost(UdalostStanic::Pokoj);
    assert!(r.prekresli.is_some() && r.prikaz.is_none());
    assert_eq!(o.aktivna_kategoria(), KategoriaStanic::Historia);
    assert_eq!(o.zameranie().0, ZonaZivej::Menu, "zameranie ostáva v menu");
    assert_eq!(o.potrebny_pokoj(), None);
    k(&mut o, Kluc::Hore);
    // H452: nad Históriou jedna položka Obľúbené (záložky Filmy · Seriály · TV – obľúbené sú len stanice)
    assert_eq!(o.menu().zamerana(), Some(CastIptv::Oblubene));
    o.udalost(UdalostStanic::Pokoj);
    assert_eq!(o.aktivna_kategoria(), KategoriaStanic::Oblubene);
    k(&mut o, Kluc::Hore);
    assert_eq!(o.menu().zamerana(), Some(CastIptv::Hladat));
    assert_eq!(o.udalost(UdalostStanic::Pokoj).prikaz, None);
    assert_eq!(o.zameranie().0, ZonaZivej::Menu, "Hľadať len cez OK");
    while o.menu().zamerana() != Some(CastIptv::Filmy) {
        k(&mut o, Kluc::Hore);
    }
    assert_eq!(o.udalost(UdalostStanic::Pokoj).prikaz, Some(PrikazStanic::Vod(DruhVod::Filmy)));
}

/// **H176 d1 (A):** hlásenie „Nedostupná (server odmietol)“ na živej TV ukáže číslo stanice „23“, nie „0023“.
#[test]
fn h176_hlasenie_cislo_bez_nul() {
    let mut o = ZivaTv::nova(StupnicaTv::REFERENCNA, udaje());
    odpovedz(&mut o);
    assert!(
        o.udalost(UdalostStanic::Hlasenie(Some((23, "Nedostupná (server odmietol)".into()))))
            .prekresli
            .is_some()
    );
    let c = o.cislo().unwrap();
    assert_eq!((c.text().as_str(), c.meno.as_deref()), ("23", Some("Nedostupná (server odmietol)")));
    assert!(o.udalost(UdalostStanic::Hlasenie(None)).prekresli.is_some());
    assert!(o.cislo().is_none());
}
