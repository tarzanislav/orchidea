//! Obrázky domovskej obrazovky TV (Domov) z programu obrazovky – vybraný návrh 2, mozaika dlaždíc (Mozaika),
//! prvé spustenie Počasia a šetrič. Kreslí ich ten istý kód, ktorý pobeží na krabičke.
//!
//! `cargo run --release -p orchidea-tv --example navrh_domova [priečinok]` (predvolený `vzhlad/navrh/varianty`).

mod h452;
#[path = "../../../vzhlad/examples/navrh/obrazky.rs"]
#[allow(dead_code)]
mod obrazky;
mod ukazka;

use orchidea_pismo::Platno;
use orchidea_tv::kreslenie::{self, Vzhlad};
use orchidea_tv::pocasie::OknoPocasia;
use orchidea_tv::texty::Jazyk;
use orchidea_tv::{Domov, Kluc, Udalost};
use orchidea_vzhlad::miery::{MeraniaObrazovky, OkrajeTv, StupnicaTv, VelkostPisma};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;
use std::path::Path;

fn uloz(p: &Platno, priecinok: &Path, meno: &str) {
    let cesta = priecinok.join(meno);
    std::fs::write(&cesta, p.png()).expect("zápis obrázka");
    println!("{} ({} × {})", cesta.display(), p.sirka, p.vyska);
}

/// **H394:** Domov s plagátmi Kinovne (vymyslené obrázky) – ako na krabičke, keď sú plagáty v pamäti.
fn so_stupnicou(u: orchidea_tv::UdajeDomova, st: StupnicaTv) -> Domov {
    let mut d = Domov::so_stupnicou(u, st);
    ukazka::plagaty(&mut d, 1.0);
    d
}

fn novy(u: orchidea_tv::UdajeDomova) -> Domov {
    so_stupnicou(u, StupnicaTv::REFERENCNA)
}

/// **H394:** Domov s radmi Kinovne – Pokračovať v sledovaní a Novo pridané (Mozaika, zameraný plagát, posunutý rad,
/// prázdny panel, väčšie a najväčšie písmo, tri jazyky).
fn kinovna(var: &Path) {
    // H452: `H452_LEN=1` – len obrázky IPTV Obľúbených so záložkami (na kontrolu, do repozitára nie)
    if std::env::var_os("H452_LEN").is_some() {
        h452::obrazky(var);
        std::process::exit(0);
    }
    use orchidea_tv::PrvokDomova as P;
    let vzhlad = |j| Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
    for (j, meno) in
        [(Jazyk::Sk, "h394_domov.png"), (Jazyk::Cs, "h394_domov_cs.png"), (Jazyk::En, "h394_domov_en.png")]
    {
        let mut d = novy(ukazka::udaje(j, true, 1.0));
        d.zamer(P::Aplikacia(orchidea_vzhlad::ikony_aplikacii::Aplikacia::MedialnyServer));
        uloz(&kreslenie::domov(&d, &vzhlad(j), 1.0).p, var, meno);
    }
    let sk = Jazyk::Sk;
    let mut d = novy(ukazka::udaje(sk, true, 1.0));
    d.zamer(P::Pokracovat(1));
    uloz(&kreslenie::domov(&d, &vzhlad(sk), 1.0).p, var, "h394_domov_zamerany_plagat.png");
    // H404: ▼ do radu Novo pridané (pod Pokračovať v sledovaní), šípkou doprava – rad sa posúva
    d.udalost(Udalost::Kluc(Kluc::Dole));
    for _ in 0..12 {
        d.udalost(Udalost::Kluc(Kluc::Vpravo));
    }
    uloz(&kreslenie::domov(&d, &vzhlad(sk), 1.0).p, var, "h394_domov_posun_radu.png");
    let mut u = ukazka::udaje(sk, true, 1.0);
    u.pokracovanie.clear();
    u.novinky.clear();
    uloz(&kreslenie::domov(&novy(u), &vzhlad(sk), 1.0).p, var, "h394_domov_bez_kinovne.png");
    let mut u = ukazka::udaje(sk, true, 1.0);
    u.pokracovanie.clear();
    uloz(&kreslenie::domov(&novy(u), &vzhlad(sk), 1.0).p, var, "h394_domov_len_novinky.png");
    for (vp, meno) in [
        (VelkostPisma::Mensie, "h394_domov_mensie_pismo.png"),
        (VelkostPisma::Vacsie, "h394_domov_vacsie_pismo.png"),
        (VelkostPisma::Najvacsie, "h394_domov_najvacsie_pismo.png"),
    ] {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(111, 62, vp));
        let mut d = so_stupnicou(ukazka::udaje(sk, true, 1.0), st);
        d.zamer(P::Pokracovat(0));
        uloz(&kreslenie::domov(&d, &vzhlad(sk), 1.0).p, var, meno);
    }
    // väčšie písmo na menšom televízore (Mozaika pri mierke ~1,2 – texty pod plagátom kratšie)
    let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(79, 0, VelkostPisma::Vacsie));
    let mut d = so_stupnicou(ukazka::udaje(sk, true, 1.0), st);
    d.zamer(P::Novinka(0));
    uloz(&kreslenie::domov(&d, &vzhlad(sk), 1.0).p, var, "h394_domov_mierka_1_2.png");
}

/// **H410:** prestavba Domova (vlastník 24. 12. 22:39) – 4 veľkosti písma, orezanie televízora, Štedrý deň
/// s vianočným vzhľadom (meniny v treťom riadku Dnes), podmenu Zdrojov, jeden dolný blok, tri jazyky.
fn h410(var: &Path) {
    use orchidea_tv::PrvokDomova as P;
    use orchidea_tv::udalosti::{Datum, Meniny};
    use orchidea_vzhlad::ikony_aplikacii::Aplikacia;
    use orchidea_vzhlad::tema::NOC_VIANOCE;
    let sk = Jazyk::Sk;
    let vz = |t, j| Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j };
    let vianoce = |j: Jazyk| {
        let mut u = ukazka::udaje(j, true, 1.0);
        u.datum = Datum { rok: 2026, mesiac: 12, den: 24, den_v_tyzdni: 4 };
        let m = |k: &str, v: &[&str]| Meniny {
            krajina: k.into(),
            mena: v.iter().map(|s| s.to_string()).collect(),
        };
        u.meniny = vec![m("CZ", &["Adam a Eva"]), m("SK", &["Adam", "Eva"])];
        u
    };
    for vp in VelkostPisma::VSETKY {
        for (sw, sh) in [(111u8, 62u8), (95, 54), (79, 0)] {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sw, sh, vp));
            let mut d = so_stupnicou(ukazka::udaje(sk, true, 1.0), st);
            d.zamer(P::Pokracovat(0));
            uloz(&kreslenie::domov(&d, &vz(&NOC, sk), 1.0).p, var, &format!("h410_{}_{sw}.png", vp.text()));
            let mut d = so_stupnicou(vianoce(sk), st);
            d.zamer(P::Zdroje);
            uloz(
                &kreslenie::domov(&d, &vz(&NOC_VIANOCE, sk), 1.0).p,
                var,
                &format!("h410_{}_{sw}_vianoce.png", vp.text()),
            );
        }
    }
    for j in [Jazyk::Cs, Jazyk::En] {
        let d = novy(vianoce(j));
        uloz(
            &kreslenie::domov(&d, &vz(&NOC_VIANOCE, j), 1.0).p,
            var,
            &format!("h410_vianoce_{}.png", j.kod()),
        );
    }
    let d = novy(vianoce(sk));
    uloz(&kreslenie::domov(&d, &vz(&NOC, sk), 1.0).p, var, "h410_vianoce_bez_temy.png");
    let mut d = novy(ukazka::udaje(sk, true, 1.0));
    d.zamer(P::Zdroje);
    d.udalost(Udalost::Kluc(Kluc::Ok));
    uloz(&kreslenie::domov(&d, &vz(&NOC, sk), 1.0).p, var, "h410_podmenu_zdrojov.png");
    d.udalost(Udalost::Kluc(Kluc::Spat));
    d.zamer(P::System(Aplikacia::Vypnut));
    uloz(&kreslenie::domov(&d, &vz(&NOC, sk), 1.0).p, var, "h410_zamerany_vypnut.png");
    for (st, meno) in [
        (StupnicaTv::REFERENCNA.s_okrajmi(OkrajeTv { x: 32, y: 32 }), "h410_orez_32.png"),
        (StupnicaTv::REFERENCNA.s_okrajmi(OkrajeTv { x: 48, y: 48 }), "h410_orez_48.png"),
    ] {
        let d = so_stupnicou(vianoce(sk), st);
        uloz(&kreslenie::domov(&d, &vz(&NOC_VIANOCE, sk), 1.0).p, var, meno);
    }
    let mut u = ukazka::udaje(sk, true, 1.0);
    u.pokracovanie.clear();
    uloz(&kreslenie::domov(&novy(u), &vz(&NOC, sk), 1.0).p, var, "h410_jeden_blok.png");
    let mut u = ukazka::udaje(sk, true, 1.0);
    u.pokracovanie.clear();
    u.novinky.clear();
    uloz(&kreslenie::domov(&novy(u), &vz(&NOC, sk), 1.0).p, var, "h410_bez_kinovne.png");
}

fn main() {
    let var =
        std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "vzhlad/navrh/varianty".into()));
    std::fs::create_dir_all(&var).expect("priečinok");
    // H410: `H410_LEN=1` – len obrázky prestavby Domova (na kontrolu, do repozitára nie)
    if std::env::var_os("H410_LEN").is_some() {
        h410(&var);
        return;
    }
    kinovna(&var);
    // H394: `H394_LEN=1` – len obrázky Domova s radmi Kinovne (snímky CI)
    if std::env::var_os("H394_LEN").is_some() {
        return;
    }
    let vzhlad = |pozadie, jazyk| Vzhlad { tema: &NOC, pozadie, jazyk };
    // obrázky návrhu po slovensky (ako doteraz) a Mozaika aj v češtine (predvolená) a angličtine
    for (j, meno) in
        [(Jazyk::Sk, "domov_2.png"), (Jazyk::Cs, "domov_2_cs.png"), (Jazyk::En, "domov_2_en.png")]
    {
        let d = novy(ukazka::udaje(j, true, 1.0));
        uloz(&kreslenie::domov(&d, &vzhlad(PozadieDomova::Farebne, j), 1.0).p, &var, meno);
    }
    let sk = Jazyk::Sk;
    let d = novy(ukazka::udaje(sk, true, 1.0));
    uloz(&kreslenie::domov(&d, &vzhlad(PozadieDomova::Atmosfera, sk), 1.0).p, &var, "domov_2_atmosfera.png");
    // H208: televízor, ktorý obraz oreže – okraje z kalibrácie (36 × 16 bodov = bezpečná plocha ako do H208)
    let orez = StupnicaTv::REFERENCNA.s_okrajmi(OkrajeTv::standardne(1920.0));
    let d_orez = so_stupnicou(ukazka::udaje(sk, true, 1.0), orez);
    uloz(
        &kreslenie::domov(&d_orez, &vzhlad(PozadieDomova::Farebne, sk), 1.0).p,
        &var,
        "domov_2_okraje_tv.png",
    );
    // zameranie na aplikácii LÝRA (o rad vyššie) – ukážka pohybu ovládačom
    let mut d2 = novy(ukazka::udaje(sk, true, 1.0));
    d2.udalost(Udalost::Kluc(Kluc::Hore));
    uloz(
        &kreslenie::domov(&d2, &vzhlad(PozadieDomova::Farebne, sk), 1.0).p,
        &var,
        "domov_2_zameranie_hore.png",
    );
    let bez = novy(ukazka::udaje(sk, false, 1.0));
    let mut okno = OknoPocasia::nove(ukazka::kraje(), false);
    okno.kluc(Kluc::Ok); // kraj Bratislavský → obce
    let k = kreslenie::prve_spustenie_pocasia(&bez, &vzhlad(PozadieDomova::Farebne, sk), 1.0, &okno);
    uloz(&k.p, &var, "domov_pocasie_prve_spustenie.png");
    uloz(&kreslenie::setric(&d, &vzhlad(PozadieDomova::Farebne, sk), 1.0).p, &var, "domov_setric.png");
    // najväčšie písmo (50″ z 5 m) – usporiadanie po radoch; po zameraní Systému sa obrazovka posunie nadol
    let najvacsie = StupnicaTv::pre(&MeraniaObrazovky::z_edid(111, 62, VelkostPisma::Najvacsie));
    for (j, meno) in [(sk, "domov_2_najvacsie_pismo.png"), (Jazyk::Cs, "domov_2_najvacsie_pismo_cs.png")] {
        let d = so_stupnicou(ukazka::udaje(j, true, 1.0), najvacsie);
        uloz(&kreslenie::domov(&d, &vzhlad(PozadieDomova::Farebne, j), 1.0).p, &var, meno);
    }
    // okno Počasia pri najväčšom písme – dva kroky (text o súkromí, potom zoznamy)
    let bez = so_stupnicou(ukazka::udaje(sk, false, 1.0), najvacsie);
    let mut okno = OknoPocasia::nove(ukazka::kraje(), true);
    let k = kreslenie::prve_spustenie_pocasia(&bez, &vzhlad(PozadieDomova::Farebne, sk), 1.0, &okno);
    uloz(&k.p, &var, "domov_pocasie_najvacsie_pismo_1.png");
    okno.kluc(Kluc::Ok);
    let k = kreslenie::prve_spustenie_pocasia(&bez, &vzhlad(PozadieDomova::Farebne, sk), 1.0, &okno);
    uloz(&k.p, &var, "domov_pocasie_najvacsie_pismo_2.png");
    let mut d = so_stupnicou(ukazka::udaje(sk, true, 1.0), najvacsie);
    // H410: posun na posledný rad (Novo pridané) – skupiny Zdroje a Systém sú preč
    d.zamer(orchidea_tv::PrvokDomova::Novinka(0));
    uloz(
        &kreslenie::domov(&d, &vzhlad(PozadieDomova::Farebne, sk), 1.0).p,
        &var,
        "domov_2_najvacsie_pismo_posun.png",
    );
    // H161: zameraná Živá TV pri najväčšom písme – podnázov „IPTV“ pod menom (po radoch sa zmestí)
    d.zamer(orchidea_tv::PrvokDomova::Aplikacia(orchidea_vzhlad::ikony_aplikacii::Aplikacia::ZivaTv));
    uloz(
        &kreslenie::domov(&d, &vzhlad(PozadieDomova::Farebne, sk), 1.0).p,
        &var,
        "domov_2_najvacsie_pismo_ziva_tv.png",
    );
    // počasie čaká na údaje (miesto zadané, bez siete) a okno „Vypnúť?“
    for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
        let mut u = ukazka::udaje(sk, true, 1.0);
        u.pocasie = orchidea_tv::PocasieDomova::Caka("Bratislava".into());
        let mut d = so_stupnicou(u, st);
        if pripona.is_empty() {
            uloz(
                &kreslenie::domov(&d, &vzhlad(PozadieDomova::Farebne, sk), 1.0).p,
                &var,
                "domov_pocasie_caka.png",
            );
        }
        d.zamer(orchidea_tv::PrvokDomova::System(orchidea_vzhlad::ikony_aplikacii::Aplikacia::Vypnut));
        d.udalost(Udalost::Kluc(Kluc::Ok));
        let meno = format!("domov_vypnut{pripona}.png");
        uloz(&kreslenie::domov(&d, &vzhlad(PozadieDomova::Farebne, sk), 1.0).p, &var, &meno);
    }
    // server médií S3 – párovanie kódom (bežné a najväčšie písmo)
    for (st, meno) in
        [(StupnicaTv::REFERENCNA, "s3_parovanie.png"), (najvacsie, "s3_parovanie_najvacsie_pismo.png")]
    {
        let (mut o, _) = orchidea_tv::s3::ObrazovkaParovania::nova(st);
        let kod = lyra_s3::typy::Parovanie { kod: "ABCD-1234".into(), plati_s: Some(600), interval_s: 5 };
        o.udalost(orchidea_tv::s3::UdalostParovania::Kod(kod, 0));
        uloz(&o.kresli(&vzhlad(PozadieDomova::Farebne, Jazyk::Cs), 1.0).p, &var, meno);
    }
    // server médií S3 – domov: začiatok (diely, banner) a posunutý (plagáty, zámok, oznam), bežné a najväčšie písmo
    use orchidea_tv::s3::{DomovS3, UdalostDomovaS3};
    for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
        let d = ukazka::domov_s3();
        let obr = ukazka::obrazky_s3(&d);
        let mut s = DomovS3::novy(d, st);
        for (id, p) in obr {
            s.udalost(UdalostDomovaS3::Obrazok(id, p));
        }
        let v = vzhlad(PozadieDomova::Farebne, Jazyk::Sk);
        uloz(&s.kresli(&v, 1.0).p, &var, &format!("s3_domov{pripona}.png"));
        for k in [Kluc::Dole, Kluc::Dole, Kluc::Vpravo, Kluc::Vpravo, Kluc::Vpravo] {
            s.udalost(UdalostDomovaS3::Kluc(k));
        }
        uloz(&s.kresli(&v, 1.0).p, &var, &format!("s3_domov_posun{pripona}.png"));
        // karta „Zobraziť všetko“ na konci radu
        for _ in 0..40 {
            s.udalost(UdalostDomovaS3::Kluc(Kluc::Vpravo));
        }
        uloz(&s.kresli(&v, 1.0).p, &var, &format!("s3_domov_vsetko{pripona}.png"));
    }
    // server médií S3 – detail filmu a seriálu (sezóny, diely), bežné a najväčšie písmo
    use orchidea_tv::s3::{DetailS3, UdalostDetailuS3};
    let obsluz = |d: &mut DetailS3| loop {
        let deti = d.potrebne_deti();
        let obr = d.potrebne_obrazky();
        if deti.is_empty() && obr.is_empty() {
            return;
        }
        for id in deti {
            let v = if id == "s1" { ukazka::sezony_s3() } else { ukazka::diely_s3(&id) };
            d.udalost(UdalostDetailuS3::Deti(id, v));
        }
        for (i, z) in obr.into_iter().enumerate() {
            let w = z.sirka as usize;
            d.udalost(UdalostDetailuS3::Obrazok(z.id, ukazka::obrazok_s3(i + 3, w, w * 9 / 16)));
        }
    };
    for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
        let v = vzhlad(PozadieDomova::Farebne, Jazyk::Sk);
        let mut f = DetailS3::novy(ukazka::detail_filmu_s3(), st);
        obsluz(&mut f);
        uloz(&f.kresli(&v, 1.0).p, &var, &format!("s3_detail_film{pripona}.png"));
        // pod hlavnou časťou: opis (pri veľkom písme), tvorcovia, herci
        let mut f2 = f.clone();
        for k in [Kluc::Dole, Kluc::Dole] {
            f2.udalost(UdalostDetailuS3::Kluc(k));
            obsluz(&mut f2);
        }
        uloz(&f2.kresli(&v, 1.0).p, &var, &format!("s3_detail_film_tvorcovia{pripona}.png"));
        // ponuka Verzia so zvukovými stopami a titulkami (postreh vlastníka 6. 12. 16:30)
        let mut f3 = f.clone();
        for k in [Kluc::Vpravo, Kluc::Vpravo, Kluc::Ok, Kluc::Dole] {
            f3.udalost(UdalostDetailuS3::Kluc(k));
        }
        uloz(&f3.kresli(&v, 1.0).p, &var, &format!("s3_detail_verzia{pripona}.png"));
        // H207: Pridať do zoznamu – Obľúbené, Chcem vidieť a vlastné zoznamy (vymyslené mená), ✓ kde titul je
        let mut f4 = f.clone();
        for k in
            [Kluc::Vpravo, Kluc::Vpravo, Kluc::Vpravo, Kluc::Vpravo, Kluc::Vpravo, Kluc::Vpravo, Kluc::Ok]
        {
            f4.udalost(UdalostDetailuS3::Kluc(k));
        }
        use orchidea_tv::s3::{DruhZoznamu, ZoznamOkna};
        let mut zoznamy = vec![
            ZoznamOkna { id: "f".into(), meno: "Obľúbené".into(), druh: DruhZoznamu::Oblubene },
            ZoznamOkna { id: "w".into(), meno: "Chcem vidieť".into(), druh: DruhZoznamu::ChcemVidiet },
        ];
        for (i, m) in ["Na víkend", "Severské krimi", "Zimné večery", "Pre deti"].iter().enumerate() {
            zoznamy.push(ZoznamOkna { id: format!("z{i}"), meno: m.to_string(), druh: DruhZoznamu::Vlastny });
        }
        f4.udalost(UdalostDetailuS3::Zoznamy { titul: "m2".into(), zoznamy: Some(zoznamy) });
        f4.udalost(UdalostDetailuS3::VZozname {
            titul: "m2".into(),
            zoznam: "z1".into(),
            pridane: true,
            ok: true,
        });
        f4.udalost(UdalostDetailuS3::Kluc(Kluc::Dole));
        f4.udalost(UdalostDetailuS3::Kluc(Kluc::Dole));
        f4.udalost(UdalostDetailuS3::Kluc(Kluc::Ok));
        uloz(&f4.kresli(&v, 1.0).p, &var, &format!("s3_detail_pridat_do_zoznamu{pripona}.png"));
        let mut s = DetailS3::novy(ukazka::detail_serialu_s3(), st);
        obsluz(&mut s);
        uloz(&s.kresli(&v, 1.0).p, &var, &format!("s3_detail_serial{pripona}.png"));
        for k in [Kluc::Dole, Kluc::Dole, Kluc::Vpravo, Kluc::Vpravo] {
            s.udalost(UdalostDetailuS3::Kluc(k));
            obsluz(&mut s);
        }
        uloz(&s.kresli(&v, 1.0).p, &var, &format!("s3_detail_diely{pripona}.png"));
    }
    // server médií S3 – zadanie adresy: prázdne pole a napísaná adresa, ktorú hostiteľ neprijal
    use orchidea_tv::s3::{ObrazovkaAdresy, UdalostAdresy};
    for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
        let v = vzhlad(PozadieDomova::Farebne, Jazyk::Sk);
        let o = ObrazovkaAdresy::nova(st, None);
        uloz(&o.kresli(&v, 1.0).p, &var, &format!("s3_adresa{pripona}.png"));
        let mut o = ObrazovkaAdresy::nova(st, Some("http://192.168.1.2"));
        o.udalost(UdalostAdresy::Kluc(Kluc::Znak('0')));
        o.udalost(UdalostAdresy::Neplatna);
        uloz(&o.kresli(&v, 1.0).p, &var, &format!("s3_adresa_chyba{pripona}.png"));
    }
    // H172: server médií S3 – Náhodný výber: návrhy s ľavým menu, panel filtrov a viac žánrov (zaškrtávanie),
    // bežné a najväčšie písmo
    for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
        use orchidea_tv::s3::{FiltreNahodneho, KniznicaS3, PolozkaNavigacie, UdalostKniznice, menu_s3};
        let v = vzhlad(PozadieDomova::Farebne, Jazyk::Sk);
        let menu = menu_s3(st, PolozkaNavigacie::NahodnyVyber, true);
        let filtre = FiltreNahodneho::z_nastavenia("v2;d=film;g=Horor,Thriller;zv=cs;n=10");
        let mut kn = KniznicaS3::nahodneho(st, filtre.clone());
        // H172b: Moje filtre – zvolená šablóna (vymyslené meno) a ďalšia
        kn.udalost(UdalostKniznice::Sablony(vec![
            orchidea_tv::s3::SablonaFiltrov { meno: "Večerné horory".into(), filtre },
            orchidea_tv::s3::SablonaFiltrov {
                meno: "Rodinné komédie".into(),
                filtre: FiltreNahodneho::z_nastavenia("v2;g=Komédia,Rodinný;zv=sk"),
            },
        ]));
        kn.nastav_lavy_okraj(menu.sirka());
        // H190 D2: druhý návrh je v Obľúbených – ★ v rohu karty
        let mut tituly = ukazka::strana_s3("navrh", 0, 10, None).polozky;
        tituly[1].pouzivatel.oblubene = true;
        kn.udalost(UdalostKniznice::Navrhy { tituly, z_kolkych: 236, opakuju_sa: false });
        for (i, z) in kn.potrebne_obrazky().into_iter().enumerate() {
            kn.udalost(UdalostKniznice::Obrazok(z.id, ukazka::obrazok_s3(i + 1, 210, 315)));
        }
        kn.udalost(UdalostKniznice::Kluc(Kluc::Dole));
        let mut k = kn.kresli(&v, 1.0);
        menu.kresli_na(&mut k, &v);
        uloz(&k.p, &var, &format!("s3_nahodny{pripona}.png"));
        let zanre = ["Akčný", "Dráma", "Horor", "Komédia", "Thriller"];
        kn.udalost(UdalostKniznice::Zanre(zanre.iter().map(|z| z.to_string()).collect()));
        kn.udalost(UdalostKniznice::Kluc(Kluc::Hore));
        kn.otvor_filtre_nahodneho();
        let mut k = kn.kresli(&v, 1.0);
        menu.kresli_na(&mut k, &v);
        uloz(&k.p, &var, &format!("s3_nahodny_filtre{pripona}.png"));
        kn.udalost(UdalostKniznice::Kluc(Kluc::Dole));
        kn.udalost(UdalostKniznice::Kluc(Kluc::Ok));
        let mut k = kn.kresli(&v, 1.0);
        menu.kresli_na(&mut k, &v);
        uloz(&k.p, &var, &format!("s3_nahodny_zanre{pripona}.png"));
        // H207: Krajina pôvodu – najčastejšie pozerané (štatistika krabičky), pevné, potom abeceda; viac krajín
        let mut kr = kn.clone();
        kr.udalost(UdalostKniznice::Kluc(Kluc::Spat));
        kr.udalost(UdalostKniznice::KrajinyPozerane(vec!["FR".into(), "KR".into()]));
        for kl in [Kluc::Dole, Kluc::Ok, Kluc::Dole, Kluc::Dole, Kluc::Dole, Kluc::Ok, Kluc::Dole, Kluc::Ok] {
            kr.udalost(UdalostKniznice::Kluc(kl));
        }
        let mut k = kr.kresli(&v, 1.0);
        menu.kresli_na(&mut k, &v);
        uloz(&k.p, &var, &format!("s3_nahodny_krajina{pripona}.png"));
        kr.udalost(UdalostKniznice::Kluc(Kluc::Znak('t')));
        let mut k = kr.kresli(&v, 1.0);
        menu.kresli_na(&mut k, &v);
        uloz(&k.p, &var, &format!("s3_nahodny_krajina_t{pripona}.png"));
        // H172b: Moje filtre ▾ – šablóny, pod čiarou Uložiť súčasné filtre a Upraviť šablóny
        kn.udalost(UdalostKniznice::Kluc(Kluc::Spat));
        kn.udalost(UdalostKniznice::Kluc(Kluc::Spat));
        kn.otvor_moje_filtre();
        let mut k = kn.kresli(&v, 1.0);
        menu.kresli_na(&mut k, &v);
        uloz(&k.p, &var, &format!("s3_nahodny_moje_filtre{pripona}.png"));
        // H200: Upraviť šablóny – pod čiarou súbor MOJE-FILTRE.TXT (Uložiť do súboru, Načítať zo súboru)
        kn.udalost(UdalostKniznice::Kluc(Kluc::Koniec));
        kn.udalost(UdalostKniznice::Kluc(Kluc::Ok));
        let mut k = kn.kresli(&v, 1.0);
        menu.kresli_na(&mut k, &v);
        uloz(&k.p, &var, &format!("s3_nahodny_upravit_sablony{pripona}.png"));
        kn.udalost(UdalostKniznice::Kluc(Kluc::Spat));
        // H200: Vymazať filtre – obrazovka prázdna (žiadny film), kým vlastník nezvolí filter, šablónu alebo
        // Ďalšie návrhy
        kn.udalost(UdalostKniznice::Kluc(Kluc::Spat));
        kn.vymaz_filtre();
        let mut k = kn.kresli(&v, 1.0);
        menu.kresli_na(&mut k, &v);
        uloz(&k.p, &var, &format!("s3_nahodny_vymazane{pripona}.png"));
        // H200 (nález H204 D3): Moje filtre bez šablón (nová krabička) – Upraviť šablóny… aj tak (Načítať z súboru)
        let mut kn = KniznicaS3::nahodneho(st, FiltreNahodneho::default());
        kn.nastav_lavy_okraj(menu.sirka());
        kn.udalost(UdalostKniznice::Navrhy {
            tituly: ukazka::strana_s3("navrh", 0, 10, None).polozky,
            z_kolkych: 236,
            opakuju_sa: false,
        });
        kn.otvor_moje_filtre();
        let mut k = kn.kresli(&v, 1.0);
        menu.kresli_na(&mut k, &v);
        uloz(&k.p, &var, &format!("s3_nahodny_moje_filtre_bez_sablon{pripona}.png"));
    }
    // IPTV (I3) – zoznam staníc: vymyslené stanice a vlastné jednoduché logá (žiadne skutočné značky)
    {
        use orchidea_tv::iptv::{
            PolozkaSkupin, RelaciaZoznamu, SkupinaZoznamu, StanicaZoznamu, UdajeStanic, UdalostStanic,
            ZoznamStanic,
        };
        let skupiny = ["Správy", "Šport", "Filmy", "Deti", "Hudba", "Dokumenty"];
        let mena = [
            "Mestská televízia",
            "Šport Plus",
            "Kino Klasik",
            "Rozprávka",
            "Hudba Non-stop",
            "Príroda HD",
            "Správy 24",
            "Šport Aréna",
            "Kino Akcia",
            "Detský svet",
            "Rádio s obrazom",
            "Cestovanie",
        ];
        let relacie = [
            "Večerné správy",
            "Hokej: semifinále",
            "Hory nad mestom",
            "Zvieratká z lesa",
            "Koncert pod hviezdami",
            "Tajomstvá oceánu",
            "Téma dňa",
            "Futbal: zostrih kola",
            "Noc v prístave",
            "Kreslené príbehy",
            "Hity týždňa",
            "Cesta okolo sveta",
        ];
        let teraz: i64 = 1_796_416_200;
        let udaje = UdajeStanic {
            zdroj: "Domáca IPTV".into(),
            skupiny: skupiny.iter().map(|m| SkupinaZoznamu { meno: (*m).into(), pocet: 2 }).collect(),
            stanice: mena
                .iter()
                .enumerate()
                .map(|(i, m)| StanicaZoznamu {
                    cislo: i as u32 + 1,
                    meno: (*m).into(),
                    skupina: Some(skupiny[i % 6].into()),
                    logo: true,
                    archiv: i % 4 == 0,
                })
                .collect(),
            oblubene: vec![0, 2, 6],
            posledna: Some(2),
            vod: true,
            menu_rozbalene: false,
            historia: vec![3, 0, 7],
            oblubene_vod: Vec::new(),
        };
        let logo = |i: usize| {
            // kruh farby skupiny na tmavom štvorci 16 : 9 a pásik – vlastný jednoduchý znak
            let farby = [0x3D7BD9, 0x2FA36B, 0xC9563C, 0xE0A63A, 0x9A5BD6, 0x3AA6B9];
            let (w, h) = (160usize, 90usize);
            let f = farby[i % 6];
            let body = (0..w * h)
                .map(|p| {
                    let (x, y) = ((p % w) as f32, (p / w) as f32);
                    let d = ((x - 52.0).powi(2) + (y - 45.0).powi(2)).sqrt();
                    if d < 30.0 {
                        f
                    } else if (88.0..142.0).contains(&x) && (38.0..52.0).contains(&y) {
                        0xE8E8E8
                    } else {
                        0x1E1F22
                    }
                })
                .collect();
            orchidea_tv::s3::Plagat { body, w, h }
        };
        let pripravene = |st: StupnicaTv| {
            let mut o = ZoznamStanic::nova(st, udaje.clone());
            o.udalost(UdalostStanic::Kluc(Kluc::Vlavo));
            o.udalost(UdalostStanic::Kluc(Kluc::Dole));
            o.udalost(UdalostStanic::Kluc(Kluc::Ok));
            o.udalost(UdalostStanic::Kluc(Kluc::Dole));
            o.udalost(UdalostStanic::Kluc(Kluc::Dole));
            o.udalost(UdalostStanic::Cas { teraz: teraz + 600, posun_s: 3600 });
            for i in o.potrebny_program() {
                let od = teraz - 1800 + (i as i64 % 4) * 600;
                o.udalost(UdalostStanic::Program {
                    stanica: i,
                    teraz: Some(RelaciaZoznamu { nazov: relacie[i].into(), od, koniec: Some(od + 3600) }),
                    dalej: Some(RelaciaZoznamu {
                        nazov: relacie[(i + 5) % 12].into(),
                        od: od + 3600,
                        koniec: Some(od + 7200),
                    }),
                });
            }
            for i in o.potrebne_loga() {
                o.udalost(UdalostStanic::Logo(i, logo(i)));
            }
            o
        };
        for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
            let v = vzhlad(PozadieDomova::Farebne, Jazyk::Sk);
            let mut o = pripravene(st);
            uloz(&o.kresli(&v, 1.0).p, &var, &format!("iptv_stanice{pripona}.png"));
            o.udalost(UdalostStanic::Kluc(Kluc::Vlavo));
            while o.zameranie().1 != Some(PolozkaSkupin::Skupina(1)) {
                o.udalost(UdalostStanic::Kluc(Kluc::Dole));
            }
            uloz(&o.kresli(&v, 1.0).p, &var, &format!("iptv_stanice_skupiny{pripona}.png"));
            // záložky Živé · Filmy · Seriály (zdroj Xtream), zameraná Filmy
            while o.zameranie().0 != orchidea_tv::iptv::ZonaStanic::Zalozky {
                o.udalost(UdalostStanic::Kluc(Kluc::Hore));
            }
            o.udalost(UdalostStanic::Kluc(Kluc::Vpravo));
            uloz(&o.kresli(&v, 1.0).p, &var, &format!("iptv_stanice_zalozky{pripona}.png"));
            // rozpísané číslo stanice v hlavičke
            o.udalost(UdalostStanic::Kluc(Kluc::Dole));
            o.udalost(UdalostStanic::Cislo(Some((5, 1))));
            uloz(&o.kresli(&v, 1.0).p, &var, &format!("iptv_stanice_cislo{pripona}.png"));
        }
        // Živá TV v novom rozložení: ľavé menu, kategórie s počtami, mriežka staníc s logami (vlastník 14:08)
        use orchidea_tv::iptv::ZivaTv;
        let ziva = |st: StupnicaTv, rozbalene: bool| {
            let mut o = ZivaTv::nova(
                st,
                UdajeStanic { menu_rozbalene: rozbalene, oblubene: vec![], ..udaje.clone() },
            );
            o.udalost(UdalostStanic::Cas { teraz: teraz + 600, posun_s: 3600 });
            for i in o.potrebny_program() {
                let od = teraz - 1800 + (i as i64 % 4) * 600;
                o.udalost(UdalostStanic::Program {
                    stanica: i,
                    teraz: Some(RelaciaZoznamu { nazov: relacie[i].into(), od, koniec: Some(od + 3600) }),
                    dalej: Some(RelaciaZoznamu {
                        nazov: relacie[(i + 5) % 12].into(),
                        od: od + 3600,
                        koniec: Some(od + 7200),
                    }),
                });
            }
            for i in o.potrebne_loga() {
                o.udalost(UdalostStanic::Logo(i, logo(i)));
            }
            o
        };
        for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
            let v = vzhlad(PozadieDomova::Farebne, Jazyk::Sk);
            let mut o = ziva(st, false);
            o.udalost(UdalostStanic::Kluc(Kluc::Vpravo));
            o.udalost(UdalostStanic::Kluc(Kluc::Dole));
            uloz(&o.kresli(&v, 1.0).p, &var, &format!("iptv_ziva{pripona}.png"));
            // menu s názvami, zamerané na Filmy
            let mut o = ziva(st, true);
            for _ in 0..10 {
                if o.zameranie().0 == orchidea_tv::iptv::ZonaZivej::Menu {
                    break;
                }
                o.udalost(UdalostStanic::Kluc(Kluc::Vlavo));
            }
            o.udalost(UdalostStanic::Kluc(Kluc::Dole));
            uloz(&o.kresli(&v, 1.0).p, &var, &format!("iptv_ziva_menu{pripona}.png"));
            // zobrazenie v riadkoch (vlastník 7. 12. 21:15) – stanice s logom, číslom, menom a programom
            let mut o = ziva(st, true);
            o.nastav_riadky(true);
            for i in o.potrebne_loga() {
                o.udalost(UdalostStanic::Logo(i, logo(i)));
            }
            o.udalost(UdalostStanic::Kluc(Kluc::Dole));
            uloz(&o.kresli(&v, 1.0).p, &var, &format!("iptv_ziva_riadky{pripona}.png"));
            // H202 (vlastník 10. 12. 19:59): Obľúbené filmy a seriály zvlášť od staníc – v stĺpci Obľúbené filmy
            // · Obľúbené seriály, plagáty s ★ (vymyslené tituly, vlastné obrázky)
            use orchidea_tv::iptv::{CastIptv, DruhVod, PolozkaVod, UdajeVod, UdalostVod};
            let mut o = ziva(st, true);
            o.nastav_vod_udaje(UdajeVod { zdroj: "Domáca IPTV".into(), ..UdajeVod::default() });
            o.nastav_oblubene_vod(
                (1..=5).map(|i| (DruhVod::Filmy, i)).chain([(DruhVod::Serialy, 9)]).collect(),
            );
            for _ in 0..10 {
                if o.zameranie().0 == orchidea_tv::iptv::ZonaZivej::Menu {
                    break;
                }
                o.udalost(UdalostStanic::Kluc(Kluc::Vlavo));
            }
            o.udalost(UdalostStanic::Kluc(Kluc::Zaciatok));
            while o.menu().zamerana() != Some(CastIptv::Oblubene) {
                o.udalost(UdalostStanic::Kluc(Kluc::Dole));
            }
            o.udalost(UdalostStanic::Kluc(Kluc::Ok));
            let tituly = ["Prvý sneh", "Noc v prístave", "Cesta domov", "Tichý les", "Starý mlyn"];
            while let Some(z) = o.vod_mut().and_then(|kn| kn.potrebne_polozky()) {
                let polozky = (1..=5u64)
                    .map(|i| PolozkaVod {
                        id: i,
                        meno: tituly[i as usize - 1].into(),
                        rok: Some(2010 + i as u32),
                        plagat: true,
                    })
                    .collect();
                o.vod_udalost(UdalostVod::Polozky { ziadost: z, polozky });
            }
            o.udalost(UdalostStanic::Kluc(Kluc::Vpravo));
            let plagaty = o.vod_mut().map(|kn| kn.potrebne_plagaty()).unwrap_or_default();
            for (d, id) in plagaty {
                o.vod_udalost(UdalostVod::Plagat(d, id, ukazka::obrazok_s3(id as usize, 200, 300)));
            }
            uloz(&o.kresli(&v, 1.0).p, &var, &format!("iptv_oblubene_vod{pripona}.png"));
        }
    }
    // IPTV – knižnica filmov a seriálov (vymyslené tituly, vlastné obrázky)
    {
        use orchidea_tv::iptv::{
            DruhVod, KategoriaVod, KniznicaVod, PolozkaKategorii, PolozkaVod, UdajeVod, UdalostVod,
        };
        let kat = |id: &str, meno: &str| KategoriaVod { id: id.into(), meno: meno.into() };
        let udaje = UdajeVod {
            zdroj: "Domáca IPTV".into(),
            kategorie_filmov: vec![
                kat("1", "Akčné"),
                kat("2", "Komédie"),
                kat("3", "Dokumentárne"),
                kat("4", "Rodinné"),
                kat("5", "Rozprávky"),
                kat("6", "Historické"),
            ],
            kategorie_serialov: vec![kat("10", "Krimi"), kat("11", "Sci-fi")],
        };
        let tituly = [
            "Hory nad mestom",
            "Prvý sneh",
            "Noc v prístave",
            "Cesta domov",
            "Svetlo v údolí",
            "Tichý les",
            "Posledný vlak",
            "Zimná rozprávka",
            "Most cez rieku",
            "Leto pri mori",
            "Hviezdy nad poľom",
            "Starý mlyn",
            "Dom na kopci",
            "Ranná hmla",
            "Biela zima",
            "Jesenný vietor",
            "Rieka",
            "Návrat",
        ];
        let pripravena = |st: StupnicaTv| {
            let mut o = KniznicaVod::nova(st, udaje.clone(), DruhVod::Filmy);
            while let Some(z) = o.potrebne_polozky() {
                let polozky = tituly
                    .iter()
                    .enumerate()
                    .map(|(i, t)| PolozkaVod {
                        id: i as u64,
                        meno: (*t).into(),
                        rok: Some(2008 + i as u32),
                        plagat: true,
                    })
                    .collect();
                o.udalost(UdalostVod::Polozky { ziadost: z, polozky });
            }
            o.udalost(UdalostVod::Kluc(Kluc::Vpravo));
            o.udalost(UdalostVod::Kluc(Kluc::Vpravo));
            for (d, id) in o.potrebne_plagaty() {
                let (w, h) = (200usize, 300usize);
                o.udalost(UdalostVod::Plagat(d, id, ukazka::obrazok_s3(id as usize, w, h)));
            }
            o
        };
        for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
            let v = vzhlad(PozadieDomova::Farebne, Jazyk::Sk);
            let mut o = pripravena(st).so_zivymi();
            uloz(&o.kresli(&v, 1.0).p, &var, &format!("iptv_vod{pripona}.png"));
            for _ in 0..6 {
                o.udalost(UdalostVod::Kluc(Kluc::Vlavo));
            }
            while o.zameranie().1 != Some(PolozkaKategorii::Kategoria(1)) {
                o.udalost(UdalostVod::Kluc(Kluc::Dole));
            }
            uloz(&o.kresli(&v, 1.0).p, &var, &format!("iptv_vod_kategorie{pripona}.png"));
        }
    }
    // IPTV – detail filmu a seriálu (vymyslené údaje, vlastný obrázok)
    for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
        use orchidea_tv::iptv::{DetailVod, DielVod, UdajeDetailuVod, UdalostDetailuVod};
        let v = vzhlad(PozadieDomova::Farebne, Jazyk::Sk);
        let film = UdajeDetailuVod {
            nazov: "Hory nad mestom".into(),
            rok: Some(2019),
            trvanie_min: Some(112),
            zaner: Some("Dráma, Rodinný".into()),
            hodnotenie: Some(7.8),
            popis: Some(
                "Malé mesto pod horami sa pripravuje na prvý sneh. Keď sa do domu na kraji lesa vráti stará \
                 rodina, všetko sa začne meniť – a nikto nevie, či k lepšiemu. Príbeh o návratoch, odpúšťaní \
                 a o tom, ako ďaleko je domov."
                    .into(),
            ),
            reziser: Some("Jana Nováková".into()),
            herci: Some("Peter Malý, Eva Veľká, Ján Stredný, Mária Dlhá".into()),
            plagat: true,
            sezony: Vec::new(),
            diely: Vec::new(),
        };
        let mut o = DetailVod::novy(st, film.clone());
        if o.potrebny_plagat() {
            o.udalost(UdalostDetailuVod::Plagat(ukazka::obrazok_s3(2, 340, 510)));
        }
        uloz(&o.kresli(&v, 1.0).p, &var, &format!("iptv_detail_film{pripona}.png"));
        // H202: film v Obľúbených filmoch a seriáloch – ★ pred údajmi, pri Prehrať nápoveda k ☰ (Ponuka)
        o.nastav_oblubeny(Some(true));
        uloz(&o.kresli(&v, 1.0).p, &var, &format!("iptv_detail_film_oblubeny{pripona}.png"));
        let diely = (1..=8)
            .map(|c| DielVod {
                id: format!("1-{c}"),
                sezona: 1,
                cislo: Some(c),
                meno: [
                    "Príchod",
                    "Prvá noc",
                    "Búrka",
                    "Svetlo v prístave",
                    "Stretnutie",
                    "Odchod",
                    "Návrat",
                    "Ráno",
                ][c as usize - 1]
                    .into(),
                trvanie_min: Some(44 + c),
            })
            .collect();
        let serial = UdajeDetailuVod {
            nazov: "Prístav".into(),
            trvanie_min: None,
            sezony: vec![1, 2, 3],
            diely,
            popis: Some(
                "Príbeh malého prístavného mesta a ľudí, ktorí v ňom zostali, keď more začalo ustupovať."
                    .into(),
            ),
            ..film
        };
        let mut o = DetailVod::novy(st, serial);
        if o.potrebny_plagat() {
            o.udalost(UdalostDetailuVod::Plagat(ukazka::obrazok_s3(5, 340, 510)));
        }
        o.udalost(UdalostDetailuVod::Kluc(Kluc::Dole));
        uloz(&o.kresli(&v, 1.0).p, &var, &format!("iptv_detail_serial{pripona}.png"));
    }
    // Doplnky – správa (vymyslené doplnky a hostitelia)
    for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
        use orchidea_tv::doplnky::{DoplnokZoznamu, SpravaDoplnkov, UdalostDoplnkov};
        let v = vzhlad(PozadieDomova::Farebne, Jazyk::Sk);
        let d = |meno: &str, verzia: &str, ozn: &str, zap: bool, p2p: bool, dosp: bool, zab: bool| {
            DoplnokZoznamu {
                meno: meno.into(),
                verzia: verzia.into(),
                oznacenie: ozn.into(),
                zapnuty: zap,
                p2p,
                dospely: dosp,
                zabezpeceny: zab,
            }
        };
        let zoznam = vec![
            d("Verejné filmy", "1.2.0", "filmy.priklad.sk · 3fa9c21b", true, false, false, true),
            d("Titulky celého sveta", "0.9", "titulky.priklad.org · 81aa0c3d", true, false, false, true),
            d("Domáci server", "2.0.1", "192.168.1.20 · 0c7e55aa", false, true, false, false),
        ];
        let mut o = SpravaDoplnkov::nova(st, zoznam);
        o.udalost(UdalostDoplnkov::Kluc(Kluc::Dole));
        uloz(&o.kresli(&v, 1.0).p, &var, &format!("doplnky{pripona}.png"));
        o.udalost(UdalostDoplnkov::Kluc(Kluc::Ok));
        uloz(&o.kresli(&v, 1.0).p, &var, &format!("doplnky_akcie{pripona}.png"));
    }
    // Doplnky – zoznam prúdov (vymyslené prúdy)
    for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
        use orchidea_tv::doplnky::{DovodPrudu, PrudZoznamu, UdalostPrudov, ZoznamPrudov};
        let v = vzhlad(PozadieDomova::Farebne, Jazyk::Sk);
        let p =
            |n: Option<&str>, popis: Option<&str>, d: &str, t: usize, nep: Option<DovodPrudu>| PrudZoznamu {
                nazov: n.map(Into::into),
                popis: popis.map(Into::into),
                doplnok: d.into(),
                titulkov: t,
                nepodporovany: nep,
            };
        let mut o = ZoznamPrudov::novy(st, "Hory nad mestom");
        o.udalost(UdalostPrudov::Dalsie(vec![
            p(Some("4K HDR"), Some("2160p · torrent"), "Verejné filmy", 0, Some(DovodPrudu::Torrent)),
            p(Some("1080p"), Some("HTTP · 2,1 GB"), "Verejné filmy", 3, None),
            p(Some("720p"), Some("HTTP · 900 MB"), "Domáci server", 1, None),
            p(Some("Ukážka"), None, "Verejné filmy", 0, Some(DovodPrudu::YouTube)),
            p(Some("SD"), Some("HTTP · 450 MB"), "Domáci server", 0, None),
        ]));
        o.udalost(UdalostPrudov::Hotovo);
        uloz(&o.kresli(&v, 1.0).p, &var, &format!("doplnky_prudy{pripona}.png"));
    }
    // Server médií – Moje zoznamy (vymyslené zoznamy)
    for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
        use orchidea_tv::s3::{DruhZoznamu, UdalostZoznamov, ZoznamTitulov, ZoznamyS3};
        let v = vzhlad(PozadieDomova::Farebne, Jazyk::Sk);
        let z = |id: &str, meno: &str, pocet: u32, druh: DruhZoznamu, prevzaty: bool, zdielany: bool| {
            ZoznamTitulov { id: id.into(), meno: meno.into(), pocet: Some(pocet), druh, prevzaty, zdielany }
        };
        let mut v_z = vec![
            z("1", "Obľúbené", 48, DruhZoznamu::Oblubene, false, false),
            z("2", "Chcem vidieť", 312, DruhZoznamu::ChcemVidiet, true, false),
            z("3", "Rodinné večery", 12, DruhZoznamu::Vlastny, false, true),
            z("4", "Klasika 80. rokov", 64, DruhZoznamu::Vlastny, true, false),
            z("5", "Dokumenty o prírode", 23, DruhZoznamu::Vlastny, false, false),
            z("6", "Vianoce", 9, DruhZoznamu::Vlastny, false, true),
        ];
        for i in 7..=20 {
            v_z.push(z(
                &i.to_string(),
                &format!("Zoznam {i}"),
                i * 3,
                DruhZoznamu::Vlastny,
                i % 3 == 0,
                false,
            ));
        }
        let mut o = ZoznamyS3::nova(st);
        o.udalost(UdalostZoznamov::Zoznamy(v_z));
        o.udalost(UdalostZoznamov::Kluc(Kluc::Vpravo));
        uloz(&o.kresli(&v, 1.0).p, &var, &format!("s3_zoznamy{pripona}.png"));
        // H238: 4 stĺpce z Nastavení S3 (meno tučne, počet titulov menší)
        let mut o4 = o.clone();
        o4.nastav_stlpce(orchidea_tv::s3::StlpceZoznamov::Styri);
        uloz(&o4.kresli(&v, 1.0).p, &var, &format!("s3_zoznamy_4_stlpce{pripona}.png"));
        // bočný panel servera médií nad Moje zoznamy (Ponuka)
        use orchidea_tv::s3::{NavigaciaS3, PolozkaNavigacie, UdalostNavigacie};
        let mut n = NavigaciaS3::nova(st, PolozkaNavigacie::MojeZoznamy);
        n.udalost(UdalostNavigacie::Kluc(Kluc::Hore));
        let mut kr = o.kresli(&v, 1.0);
        n.kresli_na(&mut kr, &v);
        uloz(&kr.p, &var, &format!("s3_panel{pripona}.png"));
    }
    // Doplnky – detail titulu so sériami a dielmi (vymyslený seriál)
    for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
        use orchidea_tv::doplnky::{DetailDoplnku, DielDoplnku, UdajeDetailuDoplnku, UdalostDetailuDoplnku};
        let v = vzhlad(PozadieDomova::Farebne, Jazyk::Sk);
        let mut diely = Vec::new();
        for s in 1..=3u32 {
            for e in 1..=8u32 {
                diely.push(DielDoplnku {
                    id: format!("{s}:{e}"),
                    seria: Some(s),
                    epizoda: Some(e),
                    nazov: [
                        "Príchod",
                        "Búrka nad prístavom",
                        "Maják",
                        "Odliv",
                        "Hmla",
                        "Sieť",
                        "Návrat",
                        "Svitanie",
                    ][(e - 1) as usize]
                        .into(),
                });
            }
        }
        diely.push(DielDoplnku { id: "x".into(), seria: None, epizoda: None, nazov: "Zo zákulisia".into() });
        let mut o = DetailDoplnku::novy(
            st,
            UdajeDetailuDoplnku {
                nazov: "Prístav".into(),
                roky: Some("2018–2022".into()),
                dlzka: Some("45 min".into()),
                zanre: vec!["Dráma".into(), "Napätie".into()],
                hodnotenie: Some("8.1".into()),
                popis: Some("Malé prístavné mesto, ktoré každú zimu odreže búrka od sveta. Keď sa po rokoch vráti stará kapitánka, začnú sa vynárať otázky, na ktoré nikto nechce odpovedať.".into()),
                reziseri: vec!["Jana Nováková".into()],
                obsadenie: vec!["Eva Veľká".into(), "Peter Malý".into(), "Ján Stredný".into()],
                plagat: true,
                diely,
            },
        );
        if o.potrebny_plagat() {
            let (w, h) = (120usize, 180usize);
            o.udalost(UdalostDetailuDoplnku::Plagat(orchidea_tv::s3::Plagat {
                body: (0..w * h)
                    .map(|i| {
                        let (x, y) = ((i % w) as u32, (i / w) as u32);
                        let b = 60 + y * 120 / h as u32;
                        (20 + x / 4) << 16 | (40 + y / 3) << 8 | b.min(255)
                    })
                    .collect(),
                w,
                h,
            }));
        }
        uloz(&o.kresli(&v, 1.0).p, &var, &format!("doplnky_detail{pripona}.png"));
    }
    // Doplnky – prehľad katalógov (vymyslené katalógy a tituly, vlastné obrázky)
    for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
        use orchidea_tv::doplnky::{
            KartaDoplnku, PrehladDoplnkov, RiadokKatalogu, TvarKarty, UdalostPrehladu,
        };
        let v = vzhlad(PozadieDomova::Farebne, Jazyk::Sk);
        let r = |n: &str, t: TvarKarty, z: &[&str]| RiadokKatalogu {
            nazov: n.into(),
            tvar: t,
            zanre: z.iter().map(|x| (*x).into()).collect(),
            strankovany: false,
        };
        let mut o = PrehladDoplnkov::novy(
            st,
            vec![
                r("Populárne filmy · Verejné filmy", TvarKarty::Plagat, &["Akčné", "Komédia", "Dráma"]),
                r("Kanály · Domáci server", TvarKarty::Stvorec, &[]),
                r("Novinky · Verejné filmy", TvarKarty::Siroky, &[]),
            ],
        );
        let tituly = [
            "Hory nad mestom",
            "Prvý sneh",
            "Noc v prístave",
            "Cesta domov",
            "Svetlo v údolí",
            "Tichý les",
            "Posledný vlak",
            "Most cez rieku",
            "Leto pri mori",
            "Starý mlyn",
            "Ranná hmla",
        ];
        for z in o.potrebne_riadky() {
            let polozky = tituly
                .iter()
                .enumerate()
                .map(|(i, t)| KartaDoplnku {
                    id: format!("{}-{i}", z.riadok),
                    nazov: (*t).into(),
                    rok: Some(format!("{}", 2010 + i)),
                    plagat: true,
                })
                .collect();
            o.udalost(UdalostPrehladu::Polozky { ziadost: z, polozky, koniec: true });
        }
        o.udalost(UdalostPrehladu::Kluc(Kluc::Vpravo));
        for (vysledky, riadok, id) in o.potrebne_plagaty() {
            let i: usize = id.rsplit('-').next().and_then(|x| x.parse().ok()).unwrap_or(0);
            o.udalost(UdalostPrehladu::Plagat {
                vysledky,
                riadok,
                id,
                plagat: ukazka::obrazok_s3(i + riadok * 3, 300, 450),
            });
        }
        uloz(&o.kresli(&v, 1.0).p, &var, &format!("doplnky_prehlad{pripona}.png"));
    }
    // IPTV – obrazovka chyby (stanice zdroja sa nenačítali)
    for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
        use orchidea_tv::iptv::{ChybaIptv, DruhChybyIptv};
        let v = vzhlad(PozadieDomova::Farebne, Jazyk::Sk);
        let o = ChybaIptv::nova(st, DruhChybyIptv::Siet, "Domáca IPTV");
        uloz(&o.kresli(&v, 1.0).p, &var, &format!("iptv_chyba{pripona}.png"));
    }
    // IPTV (I3) – pridanie zdroja: výber druhu, heslo (posledný znak viditeľný) a meno, ktoré server odmietol
    use orchidea_tv::iptv::{ChybaZdroja, PridanieZdroja, UdalostZdroja};
    for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
        let v = vzhlad(PozadieDomova::Farebne, Jazyk::Sk);
        let kl = |o: &mut PridanieZdroja, k: Kluc| {
            o.udalost(UdalostZdroja::Kluc(k));
        };
        let pis = |o: &mut PridanieZdroja, s: &str| {
            for c in s.chars() {
                o.udalost(UdalostZdroja::Kluc(Kluc::Znak(c)));
            }
        };
        let mut o = PridanieZdroja::nova(st);
        kl(&mut o, Kluc::Dole);
        uloz(&o.kresli(&v, 1.0).p, &var, &format!("iptv_zdroj{pripona}.png"));
        kl(&mut o, Kluc::Ok);
        pis(&mut o, "http://tv.priklad.sk:8080");
        kl(&mut o, Kluc::Ok);
        pis(&mut o, "jano");
        kl(&mut o, Kluc::Ok);
        pis(&mut o, "Tajne7");
        uloz(&o.kresli(&v, 1.0).p, &var, &format!("iptv_zdroj_heslo{pripona}.png"));
        kl(&mut o, Kluc::Ok);
        pis(&mut o, "Moja IPTV");
        kl(&mut o, Kluc::Ok);
        uloz(&o.kresli(&v, 1.0).p, &var, &format!("iptv_zdroj_overujem{pripona}.png"));
        o.udalost(UdalostZdroja::Chyba(ChybaZdroja::Prihlasenie));
        uloz(&o.kresli(&v, 1.0).p, &var, &format!("iptv_zdroj_chyba{pripona}.png"));
    }
    // server médií S3 – ovládanie prehrávania (OSD) nad snímkou filmu: panel v úvode pri pauze, posun na časovej
    // osi, výber zvukovej stopy
    use orchidea_tv::s3::{OsdS3, UdalostOsd};
    let snimka = ukazka::obrazok_s3(5, 1920, 1080);
    // IPTV – rozpísané číslo stanice nad obrazom
    for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
        let v = vzhlad(PozadieDomova::Farebne, Jazyk::Sk);
        let mut c = orchidea_tv::iptv::CisloStanice::nove(st);
        c.nastav(Some(orchidea_tv::iptv::RozpisaneCislo {
            cislo: 12,
            cislic: 2,
            meno: Some("Šport Plus".into()),
        }));
        let mut k = orchidea_vzhlad::kreslic::Kreslic::novy(1920.0, 1080.0, 1.0, 0);
        k.p.body.copy_from_slice(&snimka.body);
        c.kresli_do(&mut k, &v);
        uloz(&k.p, &var, &format!("iptv_cislo_nad_obrazom{pripona}.png"));
        // H202 (vlastník 10. 12. 19:59): panel stanice po prepnutí – logo, číslo a meno, práve vysielaná relácia
        // (vymyslené meno, vlastné logo); H205 d4: vianočné témy majú plochy panela rovnaké – kontrast v nich overuje
        // skúška `iptv_h202::panel_stanice_po_prepnuti`, obrázok len jeden
        let logo = orchidea_tv::s3::Plagat {
            body: (0..120 * 60)
                .map(|p| if (p / 120 / 10 + p % 120 / 10) % 2 == 0 { 0xFFE0_4040 } else { 0xFFF0_F0F0 })
                .collect(),
            w: 120,
            h: 60,
        };
        {
            let mut c = orchidea_tv::iptv::CisloStanice::nove(st);
            c.nastav_stanicu(Some(orchidea_tv::iptv::PanelStanice {
                cislo: 61,
                meno: "Šport Plus HD".into(),
                relacia: Some("Večerné správy a počasie".into()),
                logo: Some(logo.clone()),
            }));
            let mut k = orchidea_vzhlad::kreslic::Kreslic::novy(1920.0, 1080.0, 1.0, 0);
            k.p.body.copy_from_slice(&snimka.body);
            c.kresli_do(&mut k, &v);
            uloz(&k.p, &var, &format!("iptv_panel_stanice{pripona}.png"));
        }
    }
    for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
        let v = vzhlad(PozadieDomova::Farebne, Jazyk::Sk);
        let nad_filmom = |o: &OsdS3| {
            let mut k = orchidea_vzhlad::kreslic::Kreslic::novy(1920.0, 1080.0, 1.0, 0);
            k.p.body.copy_from_slice(&snimka.body);
            o.kresli_do(&mut k, &v);
            k.p
        };
        // H194: rozlíšenie hrajúceho videa naľavo od tlačidiel prehrávania
        let novy = || {
            let mut o = OsdS3::nove(
                st,
                "Hory nad mestom".into(),
                Some("S02E03 · Prvý sneh".into()),
                &ukazka::plan_s3(),
            );
            o.nastav_obraz(Some((1920, 1080)));
            o
        };
        let mut o = novy();
        o.udalost(UdalostOsd::Stav { poloha_ms: 75_000, dlzka_ms: 2_820_000, pauza: true });
        o.udalost(UdalostOsd::Kluc(Kluc::Dole));
        uloz(&nad_filmom(&o), &var, &format!("s3_osd{pripona}.png"));
        let mut o = novy();
        o.udalost(UdalostOsd::Stav { poloha_ms: 1_234_000, dlzka_ms: 2_820_000, pauza: false });
        for k in [Kluc::Dole, Kluc::Hore].into_iter().chain([Kluc::Vpravo; 9]) {
            o.udalost(UdalostOsd::Kluc(k));
        }
        uloz(&nad_filmom(&o), &var, &format!("s3_osd_posun{pripona}.png"));
        let mut o = novy();
        o.udalost(UdalostOsd::Stav { poloha_ms: 1_234_000, dlzka_ms: 2_820_000, pauza: false });
        o.udalost(UdalostOsd::Kluc(Kluc::Dole));
        for k in [Kluc::Vpravo, Kluc::Vpravo, Kluc::Ok, Kluc::Dole] {
            o.udalost(UdalostOsd::Kluc(k));
        }
        uloz(&nad_filmom(&o), &var, &format!("s3_osd_zvuk{pripona}.png"));
        // kapitoly: značky na osi a zoznam (zameraná aktuálna kapitola)
        let mut u = orchidea_tv::s3::UdajeOsd::z_planu(
            "Hory nad mestom".into(),
            Some("S02E03 · Prvý sneh".into()),
            &ukazka::plan_s3(),
        );
        let kap =
            |od_ms: u64, n: Option<&str>| orchidea_tv::s3::KapitolaOsd { od_ms, nazov: n.map(Into::into) };
        u.kapitoly = vec![
            kap(0, Some("Úvod")),
            kap(540_000, Some("Cesta do doliny")),
            kap(1_100_000, Some("Prvý sneh")),
            kap(1_900_000, None),
            kap(2_400_000, Some("Noc pod hrebeňom")),
        ];
        let mut o = OsdS3::z_udajov(st, u);
        o.udalost(UdalostOsd::Stav { poloha_ms: 1_234_000, dlzka_ms: 2_820_000, pauza: false });
        o.udalost(UdalostOsd::Kluc(Kluc::Dole));
        while o.zameranie().1 != orchidea_tv::s3::TlacidloOsd::Kapitoly {
            o.udalost(UdalostOsd::Kluc(Kluc::Vpravo));
        }
        uloz(&nad_filmom(&o), &var, &format!("s3_osd_kapitoly_tlacidlo{pripona}.png"));
        o.udalost(UdalostOsd::Kluc(Kluc::Ok));
        uloz(&nad_filmom(&o), &var, &format!("s3_osd_kapitoly{pripona}.png"));
    }
    // titulky nad snímkou filmu: dva súbežné titulky (farba, tučné) a pri zobrazenom OSD nad jeho panelom
    use orchidea_tv::s3::{TitulkyS3, UdalostTitulkov};
    let subor = orchidea_media::titulky::rozober(ukazka::TITULKY_S3.as_bytes()).expect("titulky");
    for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
        let v = vzhlad(PozadieDomova::Farebne, Jazyk::Sk);
        let mut t = TitulkyS3::nove(st);
        t.udalost(UdalostTitulkov::Nove(Some(Box::new(subor.clone()))));
        t.udalost(UdalostTitulkov::Cas(2_600));
        let mut k = orchidea_vzhlad::kreslic::Kreslic::novy(1920.0, 1080.0, 1.0, 0);
        k.p.body.copy_from_slice(&snimka.body);
        t.kresli_do(&mut k, &v);
        uloz(&k.p, &var, &format!("s3_titulky{pripona}.png"));
        let mut o =
            OsdS3::nove(st, "Hory nad mestom".into(), Some("S02E03 · Prvý sneh".into()), &ukazka::plan_s3());
        o.udalost(UdalostOsd::Stav { poloha_ms: 1_234_000, dlzka_ms: 2_820_000, pauza: true });
        o.udalost(UdalostOsd::Kluc(Kluc::Dole));
        t.udalost(UdalostTitulkov::Osd(o.horny_okraj()));
        t.udalost(UdalostTitulkov::Cas(1_000));
        let mut k = orchidea_vzhlad::kreslic::Kreslic::novy(1920.0, 1080.0, 1.0, 0);
        k.p.body.copy_from_slice(&snimka.body);
        o.kresli_do(&mut k, &v);
        t.kresli_do(&mut k, &v);
        uloz(&k.p, &var, &format!("s3_titulky_osd{pripona}.png"));
    }
    // knižnica: filmy (zameraná karta v druhom rade) a hľadanie s výsledkami
    use orchidea_tv::s3::{KniznicaS3, UdalostKniznice, Zalozka};
    let s_obrazkami = |s: &mut KniznicaS3| {
        for z in s.potrebne_obrazky() {
            let i: usize = z.id.trim_start_matches(char::is_alphabetic).parse().unwrap_or(0);
            s.udalost(UdalostKniznice::Obrazok(z.id, ukazka::obrazok_s3(i + 1, 210, 315)));
        }
    };
    for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
        let v = vzhlad(PozadieDomova::Farebne, Jazyk::Sk);
        let mut s = KniznicaS3::nova(st, Zalozka::Filmy);
        let f = s.potrebna_strana().expect("strana");
        s.udalost(UdalostKniznice::Strana(Box::new(f), Box::new(ukazka::strana_s3("m", 0, 60, Some("k2")))));
        for k in [Kluc::Dole, Kluc::Dole, Kluc::Vpravo, Kluc::Vpravo] {
            s.udalost(UdalostKniznice::Kluc(k));
        }
        s_obrazkami(&mut s);
        uloz(&s.kresli(&v, 1.0).p, &var, &format!("s3_kniznica{pripona}.png"));
        // tituly zoznamu (Moje zoznamy → zoznam)
        let mut s = KniznicaS3::zoznamu(st, "z1", "Rodinné večery");
        let f = s.potrebna_strana().expect("strana");
        s.udalost(UdalostKniznice::Strana(Box::new(f), Box::new(ukazka::strana_s3("z", 0, 30, None))));
        s.udalost(UdalostKniznice::Kluc(Kluc::Vpravo));
        s_obrazkami(&mut s);
        uloz(&s.kresli(&v, 1.0).p, &var, &format!("s3_zoznam_tituly{pripona}.png"));
        // H207: Hľadať – pole v hlavičke a tlačidlo Hľadať; klávesnica po vstupe do poľa, po vyhľadaní zmizne
        use orchidea_tv::s3::{PolozkaNavigacie, menu_s3};
        let menu = menu_s3(st, PolozkaNavigacie::Hladat, false);
        let mut s = KniznicaS3::nova(st, Zalozka::Hladat);
        s.nastav_lavy_okraj(menu.sirka());
        let mut k = s.kresli(&v, 1.0);
        menu.kresli_na(&mut k, &v);
        uloz(&k.p, &var, &format!("s3_hladanie_pole{pripona}.png"));
        s.udalost(UdalostKniznice::Kluc(Kluc::Ok));
        for c in "hory".chars() {
            s.udalost(UdalostKniznice::Kluc(Kluc::Znak(c)));
        }
        let f = s.potrebna_strana().expect("hľadanie");
        s.udalost(UdalostKniznice::Strana(Box::new(f), Box::new(ukazka::strana_s3("h", 9, 9, None))));
        for k in [Kluc::Dole, Kluc::Vpravo] {
            s.udalost(UdalostKniznice::Kluc(k));
        }
        s_obrazkami(&mut s);
        let mut k = s.kresli(&v, 1.0);
        menu.kresli_na(&mut k, &v);
        uloz(&k.p, &var, &format!("s3_hladanie{pripona}.png"));
        // kláves Hľadať (dolný rad) – výsledky cez celú šírku, ostane pole s textom
        for kl in
            [Kluc::Dole, Kluc::Dole, Kluc::Dole, Kluc::Dole, Kluc::Dole, Kluc::Vpravo, Kluc::Vpravo, Kluc::Ok]
        {
            s.udalost(UdalostKniznice::Kluc(kl));
        }
        s_obrazkami(&mut s);
        let mut k = s.kresli(&v, 1.0);
        menu.kresli_na(&mut k, &v);
        uloz(&k.p, &var, &format!("s3_hladanie_vysledky{pripona}.png"));
    }
    // prepojenie účtu služby kódom a kódom QR (vymyslená adresa)
    use lyra_s3::typy::KodPrepojenia;
    use orchidea_tv::s3::{ObrazovkaPrepojenia, UdalostPrepojenia};
    for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
        let v = vzhlad(PozadieDomova::Farebne, Jazyk::Sk);
        let (mut o, _) = ObrazovkaPrepojenia::nova(st, "Služba sledovania pozretého".into());
        let kod = KodPrepojenia {
            kod: "7KQ4-X2PM".into(),
            adresa_overenia: "https://sluzba.example/activate".into(),
            plati_s: Some(900),
            interval_s: 5,
        };
        o.udalost(UdalostPrepojenia::Kod(kod, 0));
        uloz(&o.kresli(&v, 1.0).p, &var, &format!("s3_prepojenie{pripona}.png"));
    }
    // nastavenia: zoznam (zameraný jazyk titulkov) a otvorený výber jazyka
    use orchidea_tv::s3::{NastaveniaS3, SluzbaNastaveni, UdajeNastaveni, UdalostNastaveni, VelkostTitulkov};
    let udaje = UdajeNastaveni {
        jazyk_zvuku: None,
        jazyk_titulkov: Some("sk".into()),
        // H193: predvolený inteligentný výber (popis pod riadkami)
        inteligentny_zvuk: true,
        inteligentne_titulky: true,
        velkost_titulkov: VelkostTitulkov::Stredne,
        sluzby: vec![SluzbaNastaveni {
            id: "s1".into(),
            nazov: "Služba sledovania pozretého".into(),
            prepojenie_kodom: true,
            prepojena: Some(false),
        }],
        tematicke: None,
        ..Default::default()
    };
    for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
        let v = vzhlad(PozadieDomova::Farebne, Jazyk::Sk);
        let mut n = NastaveniaS3::nove(st, udaje.clone());
        n.udalost(UdalostNastaveni::Kluc(Kluc::Dole));
        uloz(&n.kresli(&v, 1.0).p, &var, &format!("s3_nastavenia{pripona}.png"));
        n.udalost(UdalostNastaveni::Kluc(Kluc::Ok));
        uloz(&n.kresli(&v, 1.0).p, &var, &format!("s3_nastavenia_vyber{pripona}.png"));
    }
    // Nastavenia systému: začiatok (jazyk), otvorený výber režimu obrazu, koniec zoznamu (o systéme)
    use orchidea_tv::nastavenia::{
        DruhVystupu, NastaveniaSystemu, Pripojenie, RezimObrazu, RiadokSystemu, UdajeSystemu, UdalostSystemu,
        VystupZvuku,
    };
    let rezim =
        |sirka, vyska, obnovovanie_mhz, odporucany| RezimObrazu { sirka, vyska, obnovovanie_mhz, odporucany };
    let system = UdajeSystemu {
        jazyk: Jazyk::Sk,
        kalendar_mien: None,
        velkost_pisma: VelkostPisma::Bezne,
        rezimy: vec![
            rezim(3840, 2160, 60000, false),
            rezim(1920, 1080, 60000, true),
            rezim(1920, 1080, 50000, false),
            rezim(1280, 720, 60000, false),
        ],
        rezim: 1,
        ostrost_4k: Some(orchidea_tv::nastavenia::OstrostRozhrania::Usporna),
        televizor: Some("Televízor v obývačke".into()),
        vystupy_zvuku: vec![
            VystupZvuku { druh: DruhVystupu::Hdmi, meno: String::new() },
            VystupZvuku { druh: DruhVystupu::Analogovy, meno: String::new() },
        ],
        vystup_zvuku: 0,
        pripojenie: Pripojenie::Ethernet { rychlost_mbit: Some(100) },
        adresa_ip: Some("192.168.1.25".into()),
        verzia: "5. 12. 2026 15:50".into(),
        krabicka: "05 X96".into(),
        teplota_c: Some(52.0),
        // H68: API tokeny
        ..UdajeSystemu::default()
    };
    // H422: riadok `r` šípkami – na Základných, inak cez „Rozšírené nastavenia ›“ (Koniec a OK) v Rozšírených
    let na_riadok = |n: &mut NastaveniaSystemu, r: RiadokSystemu| {
        for stranka in 0..2 {
            for _ in 0..60 {
                if n.zameranie() == Some(r) {
                    return;
                }
                n.udalost(UdalostSystemu::Kluc(Kluc::Dole));
            }
            if stranka == 0 {
                n.udalost(UdalostSystemu::Kluc(Kluc::Koniec));
                n.udalost(UdalostSystemu::Kluc(Kluc::Ok));
            }
        }
        panic!("riadok {r:?} nie je");
    };
    for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
        let v = vzhlad(PozadieDomova::Farebne, Jazyk::Sk);
        let mut n = NastaveniaSystemu::nove(st, system.clone());
        uloz(&n.kresli(&v, 1.0).p, &var, &format!("nastavenia_systemu{pripona}.png"));
        // H422: Základné – koniec zoznamu (posun, „Rozšírené nastavenia ›“) a Rozšírené (začiatok)
        n.udalost(UdalostSystemu::Kluc(Kluc::Koniec));
        uloz(&n.kresli(&v, 1.0).p, &var, &format!("nastavenia_systemu_koniec{pripona}.png"));
        n.udalost(UdalostSystemu::Kluc(Kluc::Ok));
        uloz(&n.kresli(&v, 1.0).p, &var, &format!("nastavenia_systemu_rozsirene{pripona}.png"));
        let mut n = NastaveniaSystemu::nove(st, system.clone());
        na_riadok(&mut n, RiadokSystemu::Rezim);
        n.udalost(UdalostSystemu::Kluc(Kluc::Ok));
        uloz(&n.kresli(&v, 1.0).p, &var, &format!("nastavenia_systemu_obraz{pripona}.png"));
        n.udalost(UdalostSystemu::Kluc(Kluc::Hore));
        n.udalost(UdalostSystemu::Kluc(Kluc::Ok));
        n.udalost(UdalostSystemu::PotvrdRezim(Some(15)));
        uloz(&n.kresli(&v, 1.0).p, &var, &format!("nastavenia_systemu_potvrdenie{pripona}.png"));
        n.udalost(UdalostSystemu::Kluc(Kluc::Ok));
        na_riadok(&mut n, RiadokSystemu::Teplota);
        uloz(&n.kresli(&v, 1.0).p, &var, &format!("nastavenia_systemu_o_systeme{pripona}.png"));
        // H208: kalibrácia okrajov TV – rámik na orezaní 36 × 16 bodov (televízor, ktorý obraz oreže)
        let mut n = NastaveniaSystemu::nove(st, system.clone());
        while n.zameranie() != Some(RiadokSystemu::OkrajeTv) {
            n.udalost(UdalostSystemu::Kluc(Kluc::Dole));
        }
        uloz(&n.kresli(&v, 1.0).p, &var, &format!("nastavenia_systemu_okraje{pripona}.png"));
        n.udalost(UdalostSystemu::Kluc(Kluc::Ok));
        for _ in 0..9 {
            n.udalost(UdalostSystemu::Kluc(Kluc::Vlavo));
        }
        for _ in 0..4 {
            n.udalost(UdalostSystemu::Kluc(Kluc::Dole));
        }
        uloz(&n.kresli(&v, 1.0).p, &var, &format!("nastavenia_systemu_okraje_kalibracia{pripona}.png"));
        // šetrič obrazovky – rodinný album (vlastník 7. 12.): skupina v Nastaveniach a šetrič s vymyslenou fotkou
        use orchidea_tv::album::{FotkaAlbumu, SetricAlbum, UdalostAlbumu};
        use orchidea_tv::nastavenia::{DruhSetrica, NastaveniaSetrica};
        let album = NastaveniaSetrica { druh: DruhSetrica::Album, ..NastaveniaSetrica::default() };
        let mut n = NastaveniaSystemu::nove(st, UdajeSystemu { setric: album, ..system.clone() });
        while n.zameranie() != Some(RiadokSystemu::SetricNaObrazku) {
            n.udalost(UdalostSystemu::Kluc(Kluc::Dole));
        }
        uloz(&n.kresli(&v, 1.0).p, &var, &format!("nastavenia_systemu_setric{pripona}.png"));
        let mut s = SetricAlbum::novy(st, album);
        let obraz = ukazka::obrazok_s3(5, 1440, 1080);
        s.udalost(UdalostAlbumu::Fotka(Box::new(FotkaAlbumu {
            obraz: obraz.clone(),
            datum: Some((2025, 12, 24)),
            popis: Vec::new(),
            film: None,
        })));
        s.udalost(UdalostAlbumu::Cas { hodina: 21, minuta: 5 });
        uloz(&s.kresli(&v, 1.0).p, &var, &format!("setric_album{pripona}.png"));
        // H191 (krok 1 návrhu H185): popis obrázka vpravo dole – príprava na tematické obrázky a filmy (vymyslený
        // popis; rodinný album popis nemá)
        let mut s = SetricAlbum::novy(st, album);
        s.udalost(UdalostAlbumu::Fotka(Box::new(FotkaAlbumu {
            obraz,
            datum: None,
            popis: vec![
                "Hrad na skale nad riekou".into(),
                "Foto: Autor ukážky · CC BY-SA 4.0 · Wikimedia Commons".into(),
            ],
            film: None,
        })));
        s.udalost(UdalostAlbumu::Cas { hodina: 21, minuta: 5 });
        uloz(&s.kresli(&v, 1.0).p, &var, &format!("setric_popis{pripona}.png"));
        // H216: šetrič Filmy zo servera médií (pozadie na celú plochu – KLÍČ ho oreže na pomer obrazovky, vymyslený
        // názov) a Nastavenia pri Filmoch a pri striedaní šetričov
        let filmy = NastaveniaSetrica { druh: DruhSetrica::FilmyS3, ..NastaveniaSetrica::default() };
        // H238: hodiny a dnešný dátum vpravo hore, názov vľavo dole podľa jazyka (cs a sk názov servera, en pôvodný)
        let mut s = SetricAlbum::novy(st, filmy);
        s.udalost(UdalostAlbumu::Fotka(Box::new(FotkaAlbumu {
            obraz: ukazka::obrazok_s3(7, 1920, 1080),
            datum: None,
            popis: Vec::new(),
            film: Some(orchidea_tv::album::NazovFilmu {
                nazov: "Vymyšlený film".into(),
                povodny: Some("Imaginary Film".into()),
                rok: Some(2024),
            }),
        })));
        s.udalost(UdalostAlbumu::Den(orchidea_tv::udalosti::Datum {
            rok: 2026,
            mesiac: 12,
            den: 12,
            den_v_tyzdni: 5,
        }));
        s.udalost(UdalostAlbumu::Cas { hodina: 21, minuta: 5 });
        uloz(&s.kresli(&v, 1.0).p, &var, &format!("setric_filmy{pripona}.png"));
        if pripona.is_empty() {
            for j in [Jazyk::Cs, Jazyk::En] {
                let vj = Vzhlad { jazyk: j, ..v };
                uloz(&s.kresli(&vj, 1.0).p, &var, &format!("setric_filmy_{}.png", j.kod()));
            }
        }
        for (druh, meno, riadok) in [
            (DruhSetrica::FilmyS3, "filmy", RiadokSystemu::SetricInterval),
            (DruhSetrica::Striedat, "striedat", RiadokSystemu::SetricStriedat),
        ] {
            let ns = NastaveniaSetrica { druh, interval_s: 7_200, ..NastaveniaSetrica::default() };
            let mut n = NastaveniaSystemu::nove(st, UdajeSystemu { setric: ns, ..system.clone() });
            while n.zameranie() != Some(riadok) {
                n.udalost(UdalostSystemu::Kluc(Kluc::Dole));
            }
            uloz(&n.kresli(&v, 1.0).p, &var, &format!("nastavenia_systemu_setric_{meno}{pripona}.png"));
            // výber hodnoty (interval 2 h – 1 týždeň, sada šetričov)
            n.udalost(UdalostSystemu::Kluc(Kluc::Ok));
            uloz(&n.kresli(&v, 1.0).p, &var, &format!("nastavenia_systemu_setric_{meno}_vyber{pripona}.png"));
        }
    }
    // správa zdrojov IPTV: zoznam (otvorený zdroj vyznačený), potvrdenie odobratia, prázdny zoznam
    use orchidea_tv::iptv::{DruhZdroja, SpravaZdrojov, UdalostSpravyZdrojov, ZdrojZoznamu};
    let zdroje = vec![
        ZdrojZoznamu { menovka: "Doma".into(), druh: DruhZdroja::Xtream, aktivny: true },
        ZdrojZoznamu { menovka: "Chata".into(), druh: DruhZdroja::M3u, aktivny: false },
        ZdrojZoznamu { menovka: "Športové stanice".into(), druh: DruhZdroja::M3u, aktivny: false },
    ];
    for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
        let v = vzhlad(PozadieDomova::Farebne, Jazyk::Sk);
        let mut s = SpravaZdrojov::nova(st, zdroje.clone());
        s.udalost(UdalostSpravyZdrojov::Kluc(Kluc::Dole));
        uloz(&s.kresli(&v, 1.0).p, &var, &format!("iptv_sprava{pripona}.png"));
        s.udalost(UdalostSpravyZdrojov::Kluc(Kluc::Ponuka));
        uloz(&s.kresli(&v, 1.0).p, &var, &format!("iptv_sprava_odobrat{pripona}.png"));
        let s = SpravaZdrojov::nova(st, Vec::new());
        uloz(&s.kresli(&v, 1.0).p, &var, &format!("iptv_sprava_prazdna{pripona}.png"));
    }
    // ľavé menu našich aplikácií (vlastník 6. 12. 14:08) – len ikony (zameraná s bublinou) a ikony s názvami,
    // vedľa stĺpec kategórií s počtami; obsah vpravo len naznačený. H170 (d11 kontroly H179): skutočné menu IPTV
    // (Živá TV · Filmy · Seriály hore, písmo o 1/3 menšie tučné)
    for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
        use orchidea_tv::lave_menu::UdalostMenu;
        use orchidea_tv::stlpec_kategorii::StlpecKategorii;
        let v = vzhlad(PozadieDomova::Farebne, Jazyk::Sk);
        for (rozbalene, meno) in [(false, "lave_menu_ikony"), (true, "lave_menu_nazvy")] {
            let mut m = orchidea_tv::iptv::menu_iptv(st, orchidea_tv::iptv::CastIptv::ZivaTv, rozbalene);
            let mut s = StlpecKategorii::novy(
                st,
                m.sirka(),
                StlpecKategorii::odporucana_sirka(&st),
                orchidea_tv::texty::text(Jazyk::Sk, "menu.kategorie"),
                ukazka::kategorie_iptv(),
            );
            let mut k = orchidea_vzhlad::kreslic::Kreslic::novy(1920.0, 1080.0, 1.0, NOC.okolie);
            orchidea_vzhlad::prvky_tv::pozadie_domova(
                &mut k,
                &NOC,
                PozadieDomova::Farebne,
                None,
                OkrajeTv::ZIADNE,
            );
            if rozbalene {
                s.zameraj(true);
                s.udalost(orchidea_tv::stlpec_kategorii::UdalostStlpca::Kluc(Kluc::Dole));
                s.udalost(orchidea_tv::stlpec_kategorii::UdalostStlpca::Kluc(Kluc::Dole));
            } else {
                m.zameraj(true);
                m.udalost(UdalostMenu::Kluc(Kluc::Dole));
            }
            s.kresli_na(&mut k, &v);
            m.kresli_na(&mut k, &v);
            uloz(&k.p, &var, &format!("{meno}{pripona}.png"));
        }
    }
    // server médií s ľavým menu (spoločné s IPTV a Doplnkami): domov s ikonami, knižnica s názvami
    for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
        use orchidea_tv::s3::{
            DomovS3, KniznicaS3, PolozkaNavigacie, UdalostDomovaS3, UdalostKniznice, Zalozka, menu_s3,
        };
        let v = vzhlad(PozadieDomova::Farebne, Jazyk::Sk);
        let m = menu_s3(st, PolozkaNavigacie::Domov, false);
        let d = ukazka::domov_s3();
        let obr = ukazka::obrazky_s3(&d);
        let mut domov = DomovS3::novy(d, st);
        for (id, p) in obr {
            domov.udalost(UdalostDomovaS3::Obrazok(id, p));
        }
        domov.nastav_lavy_okraj(m.sirka());
        let mut k = domov.kresli(&v, 1.0);
        m.kresli_na(&mut k, &v);
        uloz(&k.p, &var, &format!("s3_domov_menu{pripona}.png"));
        let m = menu_s3(st, PolozkaNavigacie::Filmy, true);
        let mut kn = KniznicaS3::nova(st, Zalozka::Filmy);
        kn.nastav_lavy_okraj(m.sirka());
        let f = kn.potrebna_strana().unwrap();
        kn.udalost(UdalostKniznice::Strana(Box::new(f), Box::new(ukazka::strana_s3("movie", 0, 30, None))));
        for z in kn.potrebne_obrazky() {
            let i: usize = z.id.trim_start_matches(char::is_alphabetic).parse().unwrap_or(0);
            kn.udalost(UdalostKniznice::Obrazok(z.id, ukazka::obrazok_s3(i + 1, 210, 315)));
        }
        kn.udalost(UdalostKniznice::Kluc(Kluc::Dole));
        let mut k = kn.kresli(&v, 1.0);
        m.kresli_na(&mut k, &v);
        uloz(&k.p, &var, &format!("s3_kniznica_menu{pripona}.png"));
        // postreh vlastníka 7. 12.: Filmy bez záložiek, panel Zoradiť, panel Filtre a výber žánru
        kn.udalost(UdalostKniznice::Zanre(
            [
                "Akčný",
                "Animovaný",
                "Dobrodružný",
                "Dokumentárny",
                "Dráma",
                "Fantasy",
                "Komédia",
                "Krimi",
                "Rodinný",
            ]
            .iter()
            .map(|z| z.to_string())
            .collect(),
        ));
        let panel = |kn: &KniznicaS3, klavesy: &[Kluc], meno: &str| {
            let mut kn = kn.clone();
            for k in klavesy {
                kn.udalost(UdalostKniznice::Kluc(*k));
            }
            let mut k = kn.kresli(&v, 1.0);
            m.kresli_na(&mut k, &v);
            uloz(&k.p, &var, &format!("{meno}{pripona}.png"));
        };
        let hore = [Kluc::Hore, Kluc::Hore];
        panel(&kn, &[hore.as_slice(), &[Kluc::Ok]].concat(), "s3_kniznica_zoradenie");
        let filtre = [
            hore.as_slice(),
            &[Kluc::Vpravo, Kluc::Ok, Kluc::Ok, Kluc::Dole, Kluc::Dole, Kluc::Dole, Kluc::Dole, Kluc::Dole],
        ]
        .concat();
        panel(&kn, &filtre, "s3_kniznica_zaner");
        panel(
            &kn,
            &[filtre.as_slice(), &[Kluc::Ok, Kluc::Dole, Kluc::Dole, Kluc::Ok, Kluc::Dole, Kluc::Ok]]
                .concat(),
            "s3_kniznica_filtre",
        );
    }
    // Doplnky s ľavým menu (vymyslené katalógy a tituly)
    for (st, pripona) in [(StupnicaTv::REFERENCNA, ""), (najvacsie, "_najvacsie_pismo")] {
        use orchidea_tv::doplnky::{
            CastDoplnkov, KartaDoplnku, PrehladDoplnkov, RiadokKatalogu, TvarKarty, UdalostPrehladu,
            menu_doplnkov,
        };
        let v = vzhlad(PozadieDomova::Farebne, Jazyk::Sk);
        let m = menu_doplnkov(st, CastDoplnkov::Domov, false);
        let r = |n: &str, t: TvarKarty| RiadokKatalogu {
            nazov: n.into(),
            tvar: t,
            zanre: Vec::new(),
            strankovany: false,
        };
        let mut o = PrehladDoplnkov::novy(
            st,
            vec![
                r("Populárne filmy · Verejné filmy", TvarKarty::Plagat),
                r("Kanály · Domáci server", TvarKarty::Stvorec),
                r("Novinky · Verejné filmy", TvarKarty::Siroky),
            ],
        );
        o.nastav_lavy_okraj(m.sirka());
        loop {
            let z = o.potrebne_riadky();
            if z.is_empty() {
                break;
            }
            for z in z {
                let polozky = (0..12)
                    .map(|i| KartaDoplnku {
                        id: format!("{}-{i}", z.riadok),
                        nazov: format!("Titul {}", i + 1),
                        rok: Some(format!("{}", 2010 + i)),
                        plagat: true,
                    })
                    .collect();
                o.udalost(UdalostPrehladu::Polozky { ziadost: z, polozky, koniec: true });
            }
        }
        for (vysledky, riadok, id) in o.potrebne_plagaty() {
            let i: usize = id.rsplit('-').next().and_then(|x| x.parse().ok()).unwrap_or(0);
            let p = ukazka::obrazok_s3(i + riadok + 1, 120, 180);
            o.udalost(UdalostPrehladu::Plagat { vysledky, riadok, id, plagat: p });
        }
        let mut k = o.kresli(&v, 1.0);
        m.kresli_na(&mut k, &v);
        uloz(&k.p, &var, &format!("doplnky_menu{pripona}.png"));
    }
}
