//! **H424:** náhľady aplikácie LÝRA – Moje médiá: záložky Hudba, Videá, Fotky a Priečinky, ľavé menu, rad miest,
//! prázdne stavy, hlásenia, fotka na celej obrazovke a prehrávanie hudby – pri bežnom a najväčšom písme,
//! slovensky, česky a anglicky; navyše obrazovka so všetkými záložkami (budúce Rádiá a Hry). Obrázky sa do
//! repozitára neukladajú.
//!
//! `cargo run --release -p orchidea-tv --example navrh_lyry [priečinok]` (predvolený `/tmp/nahlad_lyry`).

mod ukazka;

use orchidea_tv::Kluc;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::lyra::{
    ChybaFotky, Hlasenie, MojeMedia, Obsah, PopisFotky, PopisSkladby, PrehliadacFotiek, PrehravaHudbu,
    StavHudby, Udalost, UdalostFotky, Zalozka, Zoradenie,
};
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, VelkostPisma};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::NOC;
use std::path::Path;

fn uloz(k: &Kreslic, priecinok: &Path, meno: &str) {
    let cesta = priecinok.join(format!("{meno}.png"));
    std::fs::write(&cesta, k.p.png()).expect("zápis obrázka");
    println!("{} ({} × {})", cesta.display(), k.p.sirka, k.p.vyska);
}

fn main() {
    let var = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "/tmp/nahlad_lyry".into()));
    std::fs::create_dir_all(&var).expect("priečinok");
    let j = Jazyk::Sk;
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
    let bezne = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne));
    let najvacsie = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Najvacsie));
    for (st, pripona) in [(bezne, ""), (najvacsie, "_najvacsie")] {
        for (z, meno) in [
            (Zalozka::Fotky, "fotky"),
            (Zalozka::Videa, "videa"),
            (Zalozka::Hudba, "hudba"),
            (Zalozka::Priecinky, "priecinky"),
        ] {
            let mut s = ukazka::obrazovka(st, z);
            for _ in 0..3 {
                s.udalost(Udalost::Kluc(Kluc::Dole));
            }
            s.udalost(Udalost::Kluc(Kluc::Vpravo));
            ukazka::odpovedz(&mut s);
            uloz(&s.kresli(&v, 1.0), &var, &format!("lyra_{meno}{pripona}"));
        }
        // ľavé menu zamerané (o záložku nižšie), rad miest zameraný (druhé miesto)
        let mut s = ukazka::obrazovka(st, Zalozka::Videa);
        s.udalost(Udalost::Kluc(Kluc::Vlavo));
        s.udalost(Udalost::Kluc(Kluc::Dole));
        uloz(&s.kresli(&v, 1.0), &var, &format!("lyra_menu{pripona}"));
        let mut s = ukazka::obrazovka(st, Zalozka::Hudba);
        s.udalost(Udalost::Kluc(Kluc::Hore));
        s.udalost(Udalost::Kluc(Kluc::Vpravo));
        uloz(&s.kresli(&v, 1.0), &var, &format!("lyra_rad{pripona}"));
        // len ikony v ľavom menu
        let mut s = MojeMedia::nove(st, &Zalozka::MIESTNE, Zalozka::Fotky, Zoradenie::Datum, false);
        s.udalost(Udalost::Miesta(ukazka::miesta()[..1].to_vec()));
        ukazka::odpovedz(&mut s);
        uloz(&s.kresli(&v, 1.0), &var, &format!("lyra_fotky_ikony{pripona}"));
        // všetky záložky (budúce Rádiá a Hry): rádiá bez zariadenia, hry
        for (z, meno) in [(Zalozka::Radia, "radia"), (Zalozka::Hry, "hry")] {
            let mut s = MojeMedia::nove(st, &Zalozka::VSETKY, z, Zoradenie::Nazov, true);
            ukazka::odpovedz(&mut s);
            uloz(&s.kresli(&v, 1.0), &var, &format!("lyra_{meno}{pripona}"));
        }
        // prázdne stavy a hlásenia
        let bez = MojeMedia::nove(st, &Zalozka::MIESTNE, Zalozka::Hudba, Zoradenie::Nazov, true);
        uloz(&bez.kresli(&v, 1.0), &var, &format!("lyra_bez_zariadenia{pripona}"));
        let mut prazdne = MojeMedia::nove(st, &Zalozka::MIESTNE, Zalozka::Videa, Zoradenie::Nazov, true);
        prazdne.udalost(Udalost::Miesta(ukazka::miesta()));
        let z = prazdne.potrebny_obsah().expect("žiadosť");
        prazdne.udalost(Udalost::Obsah { ziadost: z, obsah: Obsah::Polozky(Vec::new()), zamerat: None });
        uloz(&prazdne.kresli(&v, 1.0), &var, &format!("lyra_prazdne{pripona}"));
        let mut hlasenie = ukazka::obrazovka(st, Zalozka::Videa);
        hlasenie.udalost(Udalost::Hlasenie(Some(Hlasenie::NepodporovaneVideo(Some("MPEG-2".into())))));
        uloz(&hlasenie.kresli(&v, 1.0), &var, &format!("lyra_hlasenie{pripona}"));
        // fotka na celej obrazovke a hudba
        let popis =
            PopisFotky { poradie: 12, pocet: 132, nazov: "IMG_1211".into(), datum: Some((2026, 8, 12)) };
        let mut f = PrehliadacFotiek::novy(st, popis);
        f.udalost(UdalostFotky::Obraz(ukazka::nahlad(7, 1440, 1080)));
        uloz(&f.kresli(&v, 1.0), &var, &format!("lyra_fotka{pripona}"));
        f.udalost(UdalostFotky::Kluc(Kluc::Ok));
        uloz(&f.kresli(&v, 1.0), &var, &format!("lyra_prezentacia{pripona}"));
        f.udalost(UdalostFotky::Chyba(ChybaFotky::Privelka));
        uloz(&f.kresli(&v, 1.0), &var, &format!("lyra_fotka_chyba{pripona}"));
        let skladba = PopisSkladby {
            nazov: "03 Tichá noc, svätá noc – spieva detský zbor".into(),
            album: "Vianočné koledy".into(),
            poradie: 3,
            pocet: 12,
        };
        let mut h = PrehravaHudbu::nova(st, skladba);
        h.nastav_stav(StavHudby::Hra);
        uloz(&h.kresli(&v, 1.0), &var, &format!("lyra_hraje{pripona}"));
    }
    for (jazyk, kod) in [(Jazyk::Cs, "cs"), (Jazyk::En, "en")] {
        let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk };
        let s = ukazka::obrazovka(bezne, Zalozka::Fotky);
        uloz(&s.kresli(&v, 1.0), &var, &format!("lyra_fotky_{kod}"));
    }
}
