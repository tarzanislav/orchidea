//! **H215 – obrázky návrhu Nastavení S3** (vlastník 10. 12. 18:59, 11. 12. 09:10 – „nie až príliš komplikované“) z
//! programu obrazovky (ten istý kód, ktorý pobeží na krabičke): Nastavenia S3 s tromi novými riadkami (Verzia filmu,
//! Seriály, Domov S3 – každý predvolene inteligentný s jedným riadkom popisu) na 02 (95 × 54 cm) pri bežnom
//! a najväčšom písme, podokno Domov S3 (zapnúť či vypnúť riadky, presun) a OSD dielu s odpočtom ďalšieho dielu;
//! H222: otázka „Pozeráš ešte?“ po 5 dieloch bez klávesu. **H238:** Verzia filmu a Seriály ako rozbaľovacia
//! ponuka, riadok Moje zoznamy (3 / 4 stĺpce) a „<meno S3> – menu“ (vymyslené meno „Kino“).
//!
//! `cargo run -p orchidea-tv --example navrh_nastaveni_s3 [priečinok]` (predvolený `vzhlad/navrh/varianty`).

use lyra_s3::typy::{DruhUseku, Usek};
use orchidea_pismo::Platno;
use orchidea_tv::Kluc;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::{
    NastaveniaS3, OsdS3, RiadokDomova, RiadokNastaveni, SluzbaNastaveni, TematickeNastavenia, UdajeNastaveni,
    UdajeOsd, UdalostNastaveni, UdalostOsd,
};
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, VelkostPisma};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;
use std::path::Path;

fn uloz(p: &Platno, priecinok: &Path, meno: &str) {
    let cesta = priecinok.join(meno);
    std::fs::write(&cesta, p.png()).expect("zápis obrázka");
    println!("{} ({} × {})", cesta.display(), p.sirka, p.vyska);
}

fn udaje() -> UdajeNastaveni {
    let r = |id: &str, nadpis: &str, zapnuty| RiadokDomova { id: id.into(), nadpis: nadpis.into(), zapnuty };
    UdajeNastaveni {
        jazyk_titulkov: Some("sk".into()),
        inteligentny_zvuk: true,
        inteligentne_titulky: true,
        sluzby: vec![SluzbaNastaveni {
            id: "s1".into(),
            nazov: "Služba sledovania pozretého".into(),
            prepojenie_kodom: true,
            prepojena: Some(true),
        }],
        tematicke: Some(TematickeNastavenia { blok: true, zoznamy: Vec::new() }),
        domov: Some(vec![
            r("orchidea:pokracovat", "", true),
            r("orchidea:dalsi-diel", "", true),
            r("recent", "Novo pridané", true),
            r("favorites", "Obľúbené", false),
            r("watchlist", "Chcem vidieť", true),
            r("tip", "Tip na dnes", true),
        ]),
        ..Default::default()
    }
}

fn na(n: &mut NastaveniaS3, r: RiadokNastaveni) {
    for _ in 0..20 {
        if n.zameranie() == Some(r) {
            return;
        }
        n.udalost(UdalostNastaveni::Kluc(Kluc::Dole));
    }
}

fn main() {
    let var = std::env::args().nth(1).unwrap_or_else(|| "vzhlad/navrh/varianty".into());
    let var = Path::new(&var);
    std::fs::create_dir_all(var).expect("priečinok");
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    for (vp, pripona) in [(VelkostPisma::Bezne, ""), (VelkostPisma::Najvacsie, "_najvacsie_pismo")] {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        let mut n = NastaveniaS3::nove(st, udaje());
        na(&mut n, RiadokNastaveni::VerziaFilmu);
        uloz(&n.kresli(&v, 1.0).p, var, &format!("s3_nastavenia_h215{pripona}.png"));
        // H238: rozbaľovacia ponuka Verzia filmu a Seriály, Moje zoznamy, meno S3 z dlaždice (vymyslené)
        orchidea_tv::s3::nastav_meno_s3(Some("Kino"));
        let mut m = NastaveniaS3::nove(st, udaje());
        na(&mut m, RiadokNastaveni::VerziaFilmu);
        m.udalost(UdalostNastaveni::Kluc(Kluc::Ok));
        uloz(&m.kresli(&v, 1.0).p, var, &format!("s3_nastavenia_h238_verzia{pripona}.png"));
        m.udalost(UdalostNastaveni::Kluc(Kluc::Spat));
        na(&mut m, RiadokNastaveni::Serialy);
        m.udalost(UdalostNastaveni::Kluc(Kluc::Ok));
        uloz(&m.kresli(&v, 1.0).p, var, &format!("s3_nastavenia_h238_serialy{pripona}.png"));
        m.udalost(UdalostNastaveni::Kluc(Kluc::Spat));
        na(&mut m, RiadokNastaveni::MojeZoznamy);
        m.udalost(UdalostNastaveni::Kluc(Kluc::Ok));
        uloz(&m.kresli(&v, 1.0).p, var, &format!("s3_nastavenia_h238_zoznamy{pripona}.png"));
        orchidea_tv::s3::nastav_meno_s3(None);
        na(&mut n, RiadokNastaveni::DomovS3);
        n.udalost(UdalostNastaveni::Kluc(Kluc::Ok));
        n.udalost(UdalostNastaveni::Kluc(Kluc::Dole));
        n.udalost(UdalostNastaveni::Kluc(Kluc::Dole));
        uloz(&n.kresli(&v, 1.0).p, var, &format!("s3_nastavenia_domov_s3{pripona}.png"));
        n.udalost(UdalostNastaveni::Kluc(Kluc::Vpravo));
        n.udalost(UdalostNastaveni::Kluc(Kluc::Hore));
        uloz(&n.kresli(&v, 1.0).p, var, &format!("s3_nastavenia_domov_s3_presun{pripona}.png"));
        // OSD dielu: odpočet ďalšieho dielu v záverečných titulkoch (nad tmavým obrazom)
        let mut o = OsdS3::z_udajov(
            st,
            UdajeOsd {
                nazov: "Horská stanica".into(),
                podnazov: Some("S2 · D3 · Prvý sneh".into()),
                dlzka_ms: 2_820_000,
                useky: vec![Usek { druh: DruhUseku::Zaver, od_ms: 2_700_000, do_ms: None }],
                dalsi_diel: true,
                dalsi_automaticky: true,
                ..Default::default()
            },
        );
        o.udalost(UdalostOsd::Stav { poloha_ms: 2_703_200, dlzka_ms: 2_820_000, pauza: false });
        uloz(&o.kresli(&v, 1.0, 0x1A2030).p, var, &format!("s3_osd_odpocet{pripona}.png"));
        // H222: 5. diel za sebou bez klávesu (Seriály: Inteligentne) – namiesto odpočtu otázka „Pozeráš ešte?“
        if pripona.is_empty() {
            let mut o = OsdS3::z_udajov(
                st,
                UdajeOsd {
                    nazov: "Horská stanica".into(),
                    podnazov: Some("S2 · D7 · Lavína".into()),
                    dlzka_ms: 2_820_000,
                    useky: vec![Usek { druh: DruhUseku::Zaver, od_ms: 2_700_000, do_ms: None }],
                    dalsi_diel: true,
                    dalsi_automaticky: true,
                    pozeras_este: true,
                    ..Default::default()
                },
            );
            o.udalost(UdalostOsd::Stav { poloha_ms: 2_703_200, dlzka_ms: 2_820_000, pauza: false });
            uloz(&o.kresli(&v, 1.0, 0x1A2030).p, var, "s3_osd_pozeras_este.png");
        }
    }
}
