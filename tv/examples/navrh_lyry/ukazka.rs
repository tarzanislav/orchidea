//! Ukážkové údaje aplikácie LÝRA – Moje médiá pre náhľady (`navrh_lyry`) a skúšky (`tests/lyra_*.rs`): vymyslené
//! mená a kreslené náhľady – žiadne skutočné fotky ani súbory.

use orchidea_tv::lyra::{
    DruhMiesta, DruhPolozky, Miesto, MojeMedia, Obsah, Polozka, Udalost, Zalozka, Ziadost, Zoradenie,
};
use orchidea_tv::s3::Plagat;
use orchidea_vzhlad::miery::StupnicaTv;

/// Miesta: USB kľúč, karta a médiá v krabičke.
pub fn miesta() -> Vec<Miesto> {
    vec![
        Miesto { id: 1, druh: DruhMiesta::Usb, podrobnost: "Kľúč 32 GB".into() },
        Miesto { id: 2, druh: DruhMiesta::Karta, podrobnost: "64 GB".into() },
        Miesto { id: 3, druh: DruhMiesta::Krabicka, podrobnost: String::new() },
    ]
}

fn subor(id: u32, druh: DruhPolozky, nazov: &str) -> Polozka {
    Polozka {
        id,
        druh,
        nazov: nazov.into(),
        pocet: None,
        velkost: Some(1_200_000 + u64::from(id) * 987_654),
        datum: Some((2026, 1 + (id % 12) as u8, 1 + (id % 28) as u8)),
        priebeh: None,
        popis: None,
    }
}

fn priecinok(id: u32, nazov: &str, pocet: u32) -> Polozka {
    Polozka {
        id,
        druh: DruhPolozky::Priecinok,
        nazov: nazov.into(),
        pocet: Some(pocet),
        velkost: None,
        datum: None,
        priebeh: None,
        popis: None,
    }
}

/// Fotky: dva albumy a `n` fotiek.
pub fn fotky(n: u32) -> Vec<Polozka> {
    let mut v = vec![
        priecinok(9001, "Dovolenka pri mori 2026 – Chorvátsko a ostrovy", 132),
        priecinok(9002, "Vianoce", 48),
    ];
    v.extend((0..n).map(|i| subor(100 + i, DruhPolozky::Fotka, &format!("IMG_{:04}", 1200 + i))));
    v
}

/// Videá: priečinok a súbory s dlhými menami, jedno rozpozerané.
pub fn videa() -> Vec<Polozka> {
    let mena = [
        "Svadba Zuzky a Petra – celý záznam z kostola aj z hostiny (2026)",
        "Škôlka – besiedka",
        "Lyžovačka Jasná",
        "VID_20260812_173455",
        "Oslava 70 rokov starej mamy",
        "Koncert základnej umeleckej školy",
        "Prvé kroky",
        "Dron – Tatry",
        "Rodinná kronika 1998",
        "Rozlúčka so školou",
        "Záhrada na jar",
        "Výlet na hrad",
    ];
    let mut v = vec![priecinok(9101, "Staré kazety", 7)];
    v.extend(mena.iter().enumerate().map(|(i, m)| {
        let mut p = subor(200 + i as u32, DruhPolozky::Video, m);
        p.velkost = Some(700_000_000 + i as u64 * 311_000_000);
        if i == 2 {
            p.priebeh = Some(0.4);
        }
        p
    }));
    v
}

/// Hudba: albumy.
pub fn hudba() -> Vec<Polozka> {
    vec![
        priecinok(9201, "Moje najlepšie", 24),
        priecinok(9202, "Ľudové piesne z Horehronia", 18),
        priecinok(9203, "Vážna hudba – Dvořák, Smetana, Janáček", 31),
        priecinok(9204, "Rozprávky na dobrú noc", 12),
    ]
}

/// Skladby jedného albumu.
pub fn skladby(n: u32) -> Vec<Polozka> {
    (0..n)
        .map(|i| subor(300 + i, DruhPolozky::Hudba, &format!("{:02} Pieseň číslo {}", i + 1, i + 1)))
        .collect()
}

/// Rádiá (záložka budúcej úlohy): skupiny staníc ako priečinky.
pub fn radia() -> Vec<Polozka> {
    vec![
        priecinok(9401, "Obľúbené", 6),
        priecinok(9402, "Slovensko a Česko", 42),
        priecinok(9403, "Vážna hudba", 18),
        priecinok(9404, "Na oddych", 25),
    ]
}

/// Stanice jednej skupiny.
pub fn stanice(n: u32) -> Vec<Polozka> {
    (0..n)
        .map(|i| Polozka {
            id: 700 + i,
            druh: DruhPolozky::Stanica,
            nazov: format!("Rádio Ukážka {}", i + 1),
            pocet: None,
            velkost: None,
            datum: None,
            priebeh: None,
            popis: None,
        })
        .collect()
}

/// Hry (záložka budúcej úlohy).
pub fn hry() -> Vec<Polozka> {
    ["Klaviatúra", "Poznávanie nôt", "Rytmus"]
        .iter()
        .enumerate()
        .map(|(i, m)| Polozka {
            id: 800 + i as u32,
            druh: DruhPolozky::Hra,
            nazov: (*m).into(),
            pocet: None,
            velkost: None,
            datum: None,
            priebeh: None,
            popis: None,
        })
        .collect()
}

/// Priečinky: všetko zmiešané.
pub fn priecinky() -> Vec<Polozka> {
    vec![
        priecinok(9301, "DCIM", 180),
        priecinok(9302, "Hudba", 85),
        priecinok(9303, "Filmy", 13),
        subor(400, DruhPolozky::Video, "Lyžovačka Jasná"),
        subor(401, DruhPolozky::Fotka, "pohľadnica"),
        subor(402, DruhPolozky::Hudba, "zvonenie"),
    ]
}

/// Kreslený náhľad `w × h` (farebný prechod podľa `id` – každá dlaždica iná).
pub fn nahlad(id: u32, w: usize, h: usize) -> Plagat {
    let (r0, g0, b0) = (40 + (id * 37 % 160), 60 + (id * 53 % 140), 80 + (id * 71 % 120));
    let mut body = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let t = (x * 255 / w.max(1)) as u32;
            let u = (y * 255 / h.max(1)) as u32;
            let r = (r0 * (255 - t) + 230 * t) / 255;
            let g = (g0 * (255 - u) + 200 * u) / 255;
            let b = (b0 * (255 - t) + 90 * t) / 255;
            body.push(r << 16 | g << 8 | b);
        }
    }
    Plagat { body, w, h }
}

/// Obsah pre žiadosť (ako hostiteľ): začiatok záložky alebo otvorený priečinok.
pub fn obsah(z: &Ziadost) -> Obsah {
    Obsah::Polozky(match (z.zalozka, z.priecinok) {
        (Zalozka::Fotky, None) => fotky(40),
        (Zalozka::Fotky, Some(_)) => {
            (0..9).map(|i| subor(500 + i, DruhPolozky::Fotka, &format!("DSC_{:04}", 10 + i))).collect()
        }
        (Zalozka::Videa, None) => videa(),
        (Zalozka::Videa, Some(_)) => {
            vec![subor(600, DruhPolozky::Video, "Kazeta 1"), subor(601, DruhPolozky::Video, "Kazeta 2")]
        }
        (Zalozka::Hudba, None) => hudba(),
        (Zalozka::Hudba, Some(_)) => skladby(24),
        (Zalozka::Radia, None) => radia(),
        (Zalozka::Radia, Some(_)) => stanice(18),
        (Zalozka::Hry, _) => hry(),
        (Zalozka::Priecinky, None) => priecinky(),
        (Zalozka::Priecinky, Some(9303)) => Vec::new(),
        (Zalozka::Priecinky, Some(_)) => fotky(5),
    })
}

/// Odpovie obrazovke na všetko, čo si pýta (obsah a náhľady) – ako hostiteľ s hotovým prehľadaním.
pub fn odpovedz(s: &mut MojeMedia) {
    while let Some(z) = s.potrebny_obsah() {
        let o = obsah(&z);
        s.udalost(Udalost::Obsah { ziadost: z, obsah: o, zamerat: None });
    }
    let (w, h) = s.rozmer_nahladu();
    let miesto = s.miesto().unwrap_or(0);
    for id in s.potrebne_nahlady() {
        // každý tretí náhľad len rýchly (malý) – ako z údajov fotoaparátu
        let ostry = id % 3 != 0;
        let obraz = if ostry { nahlad(id, w as usize, h as usize) } else { nahlad(id, 160, 120) };
        s.udalost(Udalost::Nahlad { miesto, id, obraz, ostry });
    }
}

/// Obrazovka so záložkami vlastných médií (to, čo hostiteľ ponúka dnes) a miestami na záložke `zalozka`; obsah a
/// náhľady dodané.
pub fn obrazovka(st: StupnicaTv, zalozka: Zalozka) -> MojeMedia {
    obrazovka_so(st, &Zalozka::MIESTNE, zalozka)
}

/// Obrazovka s ponukou záložiek `zalozky` (aj budúce Rádiá a Hry) a miestami; obsah a náhľady dodané.
pub fn obrazovka_so(st: StupnicaTv, zalozky: &[Zalozka], zalozka: Zalozka) -> MojeMedia {
    let mut s = MojeMedia::nove(st, zalozky, zalozka, Zoradenie::Nazov, true);
    s.udalost(Udalost::Miesta(miesta()));
    odpovedz(&mut s);
    s
}
