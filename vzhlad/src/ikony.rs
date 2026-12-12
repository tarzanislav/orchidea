//! Vlastné vektorové ikony ORCHIDEE – ťahy na jednej mriežke 20 × 20 bodov (živá plocha 2,5–17,5), jedna hrúbka
//! ťahu (`miery::TAH_IKONY`) s okrúhlymi koncami. Pri inej veľkosti sa ťah mení v pomere – všetky ikony vedľa
//! seba majú rovnakú váhu. Vyplnené tvary (trojuholník Prehrať, hviezda) sú mnohouholníky.

/// Ikona – meno je zároveň popis v bublinách.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ikona {
    Otvorit,
    OtocVlavo,
    OtocVpravo,
    Zrkadlit,
    Orezat,
    /// vrátiť úpravu (undo) – opak Znova; „Späť“ znamená len návrat (`Dozadu`)
    Vratit,
    Znova,
    Porovnat,
    Prezentacia,
    Katalog,
    Ulozit,
    Napoveda,
    Prehrat,
    Pauza,
    Predosla,
    Dalsia,
    Hlasitost,
    Nahodne,
    Opakovat,
    Hladat,
    Nastavenia,
    Info,
    Zavriet,
    Dozadu,
    Domov,
    Film,
    Hudba,
    Fotka,
    Titulky,
    Plus,
    Upravy,
    Zoznam,
    Tema,
    Hviezda,
    /// neobsadená hviezda hodnotenia – obrys (stav sa rozlíši tvarom, nielen farbou)
    HviezdaPrazdna,
    CelaObrazovka,
    Spat10,
    Dopredu10,
    ZvukovaStopa,
    Stlmit,
    /// USB zariadenie – kľúč alebo pevný disk (H242: text „USB zariadenie“, meno typu ostáva)
    UsbKluc,
    Priblizit,
    Oddialit,
    Odstranit,
    Ponuka,
    Retaz,
    NaSirku,
    NaVysku,
    /// záložka (zoznam „chcem vidieť“)
    Zalozka,
    /// **H194:** vyplnená záložka – titul je v „Chcem vidieť“ (ako plná hviezda pri Obľúbených)
    ZalozkaPlna,
    /// fajka – pozreté, zvolená možnosť
    Fajka,
    /// živá televízia – obrazovka so stojanom a znakom prehrávania (ľavé menu IPTV)
    ZivaTv,
    /// seriály – dve obrazovky za sebou
    Serial,
    /// história – hodiny so šípkou proti smeru hodín
    Historia,
    /// rozbaliť ľavé menu (ikony s názvami) – »
    Rozbalit,
    /// odmietnutá fotka (hodnotenie −1, norma XMP) – kruh s priečkou
    Odmietnut,
    /// zbaliť ľavé menu (len ikony) – «
    Zbalit,
}

/// Všetky ikony (na list dizajnového systému a skúšky).
pub const VSETKY: [Ikona; 57] = [
    Ikona::Otvorit,
    Ikona::OtocVlavo,
    Ikona::OtocVpravo,
    Ikona::Zrkadlit,
    Ikona::Orezat,
    Ikona::Vratit,
    Ikona::Znova,
    Ikona::Porovnat,
    Ikona::Prezentacia,
    Ikona::Katalog,
    Ikona::Ulozit,
    Ikona::Napoveda,
    Ikona::Prehrat,
    Ikona::Pauza,
    Ikona::Predosla,
    Ikona::Dalsia,
    Ikona::Hlasitost,
    Ikona::Nahodne,
    Ikona::Opakovat,
    Ikona::Hladat,
    Ikona::Nastavenia,
    Ikona::Info,
    Ikona::Zavriet,
    Ikona::Dozadu,
    Ikona::Domov,
    Ikona::Film,
    Ikona::Hudba,
    Ikona::Fotka,
    Ikona::Titulky,
    Ikona::Plus,
    Ikona::Upravy,
    Ikona::Zoznam,
    Ikona::Tema,
    Ikona::Hviezda,
    Ikona::HviezdaPrazdna,
    Ikona::CelaObrazovka,
    Ikona::Spat10,
    Ikona::Dopredu10,
    Ikona::ZvukovaStopa,
    Ikona::Stlmit,
    Ikona::UsbKluc,
    Ikona::Priblizit,
    Ikona::Oddialit,
    Ikona::Odstranit,
    Ikona::Ponuka,
    Ikona::Retaz,
    Ikona::NaSirku,
    Ikona::NaVysku,
    Ikona::Zalozka,
    Ikona::ZalozkaPlna,
    Ikona::Fajka,
    Ikona::ZivaTv,
    Ikona::Serial,
    Ikona::Historia,
    Ikona::Rozbalit,
    Ikona::Zbalit,
    Ikona::Odmietnut,
];

/// Lomená čiara – body na mriežke 20 × 20.
pub type Tah = Vec<(f32, f32)>;

/// Oblúk kružnice (uhly v stupňoch, v smere hodinových ručičiek, 0° = vpravo).
pub fn obluk(cx: f32, cy: f32, r: f32, od: f32, po: f32) -> Tah {
    let n = (((po - od).abs() / 15.0).ceil() as usize).max(4);
    (0..=n)
        .map(|i| {
            let u = (od + (po - od) * i as f32 / n as f32).to_radians();
            (cx + r * u.cos(), cy + r * u.sin())
        })
        .collect()
}

fn obdlznik(x0: f32, y0: f32, x1: f32, y1: f32) -> Tah {
    vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)]
}

/// Päťcípa hviezda (vonkajší polomer 8, vnútorný 3,4; ťažisko opticky o 0,6 nižšie), zmenšená `k`-krát.
fn hviezda(k: f32) -> Tah {
    (0..10)
        .map(|j| {
            let u = (-90.0 + j as f32 * 36.0f32).to_radians();
            let r = k * if j % 2 == 0 { 8.0 } else { 3.4 };
            (10.0 + r * u.cos(), 10.6 + r * u.sin())
        })
        .collect()
}

/// Ohniviek reťaze – „kapsula“ okolo úsečky A–B s polomerom `r`.
fn kapsula(a: (f32, f32), b: (f32, f32), r: f32) -> Tah {
    let uhol = (b.1 - a.1).atan2(b.0 - a.0).to_degrees();
    let mut t = obluk(b.0, b.1, r, uhol - 90.0, uhol + 90.0);
    t.extend(obluk(a.0, a.1, r, uhol + 90.0, uhol + 270.0));
    t.push(t[0]);
    t
}

/// Číslica 10 do stredu kruhovej šípky (jednotka a nula).
fn desat() -> Vec<Tah> {
    vec![vec![(7.6, 8.8), (8.6, 8.0), (8.6, 13.2)], obluk(12.0, 10.6, 2.0, 0.0, 360.0)]
}

/// Bodka (krátky ťah – okrúhly koniec spraví bod).
fn bodka(x: f32, y: f32) -> Tah {
    vec![(x, y), (x, y + 0.01)]
}

impl Ikona {
    /// Popis ikony (bublina, nápoveda).
    pub fn meno(self) -> &'static str {
        match self {
            Ikona::Otvorit => "Otvoriť",
            Ikona::OtocVlavo => "Otočiť doľava",
            Ikona::OtocVpravo => "Otočiť doprava",
            Ikona::Zrkadlit => "Zrkadliť",
            Ikona::Orezat => "Orezať",
            Ikona::Vratit => "Vrátiť",
            Ikona::Znova => "Znova",
            Ikona::Porovnat => "Porovnať",
            Ikona::Prezentacia => "Prezentácia",
            Ikona::Katalog => "Katalóg",
            Ikona::Ulozit => "Uložiť",
            Ikona::Napoveda => "Nápoveda",
            Ikona::Prehrat => "Prehrať",
            Ikona::Pauza => "Pauza",
            Ikona::Predosla => "Predošlá",
            Ikona::Dalsia => "Ďalšia",
            Ikona::Hlasitost => "Hlasitosť",
            Ikona::Nahodne => "Náhodne",
            Ikona::Opakovat => "Opakovať",
            Ikona::Hladat => "Hľadať",
            Ikona::Nastavenia => "Nastavenia",
            Ikona::Info => "Informácie",
            Ikona::Zavriet => "Zavrieť",
            Ikona::Dozadu => "Späť",
            Ikona::Domov => "Domov",
            Ikona::Film => "Filmy",
            Ikona::Hudba => "Hudba",
            Ikona::Fotka => "Fotky",
            Ikona::Titulky => "Titulky",
            Ikona::Plus => "Pridať",
            Ikona::Upravy => "Úpravy",
            Ikona::Zoznam => "Zoznam",
            Ikona::Zalozka => "Záložka",
            Ikona::ZalozkaPlna => "Záložka (v zozname)",
            Ikona::Fajka => "Pozreté, zvolené",
            Ikona::ZivaTv => "Živá TV",
            Ikona::Serial => "Seriály",
            Ikona::Historia => "História",
            Ikona::Rozbalit => "Rozbaliť menu",
            Ikona::Zbalit => "Zbaliť menu",
            Ikona::Odmietnut => "Odmietnuť fotku",
            Ikona::Tema => "Téma vzhľadu",
            Ikona::Hviezda => "Hodnotenie",
            Ikona::HviezdaPrazdna => "Bez hodnotenia",
            Ikona::CelaObrazovka => "Celá obrazovka",
            Ikona::Spat10 => "O 10 s späť",
            Ikona::Dopredu10 => "O 10 s dopredu",
            Ikona::ZvukovaStopa => "Zvuková stopa",
            Ikona::Stlmit => "Stlmiť",
            Ikona::UsbKluc => "USB zariadenie",
            Ikona::Priblizit => "Priblížiť",
            Ikona::Oddialit => "Oddialiť",
            Ikona::Odstranit => "Odstrániť",
            Ikona::Ponuka => "Ponuka",
            Ikona::Retaz => "Zachovať pomer strán",
            Ikona::NaSirku => "Na šírku",
            Ikona::NaVysku => "Na výšku",
        }
    }

    /// Ťahy ikony.
    pub fn tahy(self) -> Vec<Tah> {
        match self {
            Ikona::Otvorit => vec![vec![
                (2.5, 5.5),
                (8.0, 5.5),
                (10.0, 7.5),
                (17.5, 7.5),
                (17.5, 15.5),
                (2.5, 15.5),
                (2.5, 5.5),
            ]],
            Ikona::OtocVpravo => {
                vec![obluk(10.0, 11.0, 6.0, 200.0, 470.0), vec![(14.5, 3.5), (16.0, 7.3), (12.0, 7.8)]]
            }
            Ikona::OtocVlavo => {
                vec![obluk(10.0, 11.0, 6.0, -110.0, 160.0), vec![(5.5, 3.5), (4.0, 7.3), (8.0, 7.8)]]
            }
            Ikona::Zrkadlit => vec![
                vec![(10.0, 2.5), (10.0, 4.5)],
                vec![(10.0, 7.5), (10.0, 9.5)],
                vec![(10.0, 12.5), (10.0, 14.5)],
                vec![(10.0, 16.5), (10.0, 17.5)],
                vec![(7.5, 5.0), (2.5, 15.0), (7.5, 15.0), (7.5, 5.0)],
                vec![(12.5, 5.0), (17.5, 15.0), (12.5, 15.0), (12.5, 5.0)],
            ],
            Ikona::Orezat => {
                vec![vec![(5.5, 2.5), (5.5, 14.5), (17.5, 14.5)], vec![(2.5, 5.5), (14.5, 5.5), (14.5, 17.5)]]
            }
            Ikona::Vratit => {
                vec![obluk(11.0, 11.5, 5.5, 180.0, 400.0), vec![(3.0, 8.0), (5.5, 11.5), (8.5, 9.0)]]
            }
            // presné zrkadlo Vrátiť podľa zvislej osi x = 10 (uhol θ → 180° − θ)
            Ikona::Znova => {
                vec![obluk(9.0, 11.5, 5.5, 140.0, 360.0), vec![(17.0, 8.0), (14.5, 11.5), (11.5, 9.0)]]
            }
            Ikona::Porovnat => vec![obdlznik(2.5, 4.5, 17.5, 15.5), vec![(10.0, 2.5), (10.0, 17.5)]],
            Ikona::Prezentacia => vec![
                obdlznik(2.5, 4.0, 17.5, 14.0),
                vec![(8.5, 6.5), (12.5, 9.0), (8.5, 11.5), (8.5, 6.5)],
                vec![(7.0, 17.0), (13.0, 17.0)],
            ],
            Ikona::Katalog => vec![
                obdlznik(3.0, 3.0, 8.5, 8.5),
                obdlznik(11.5, 3.0, 17.0, 8.5),
                obdlznik(3.0, 11.5, 8.5, 17.0),
                obdlznik(11.5, 11.5, 17.0, 17.0),
            ],
            Ikona::Ulozit => vec![
                vec![(10.0, 3.0), (10.0, 12.0)],
                vec![(6.0, 8.5), (10.0, 12.5), (14.0, 8.5)],
                vec![(3.0, 13.0), (3.0, 17.0), (17.0, 17.0), (17.0, 13.0)],
            ],
            Ikona::Napoveda => vec![
                obluk(10.0, 10.0, 7.5, 0.0, 360.0),
                obluk(10.0, 8.0, 2.5, 180.0, 400.0),
                vec![(11.9, 9.6), (10.0, 11.0), (10.0, 12.0)],
                bodka(10.0, 14.5),
            ],
            Ikona::Prehrat | Ikona::Hviezda => vec![],
            Ikona::Pauza => vec![vec![(7.0, 4.5), (7.0, 15.5)], vec![(13.0, 4.5), (13.0, 15.5)]],
            Ikona::Predosla => {
                vec![vec![(5.0, 4.5), (5.0, 15.5)], vec![(15.5, 4.5), (8.0, 10.0), (15.5, 15.5), (15.5, 4.5)]]
            }
            Ikona::Dalsia => {
                vec![vec![(15.0, 4.5), (15.0, 15.5)], vec![(4.5, 4.5), (12.0, 10.0), (4.5, 15.5), (4.5, 4.5)]]
            }
            Ikona::Hlasitost => vec![
                vec![(3.0, 7.5), (6.0, 7.5), (10.0, 4.0), (10.0, 16.0), (6.0, 12.5), (3.0, 12.5), (3.0, 7.5)],
                obluk(10.0, 10.0, 4.0, -45.0, 45.0),
                obluk(10.0, 10.0, 7.0, -45.0, 45.0),
            ],
            Ikona::Nahodne => vec![
                vec![(2.5, 6.0), (6.0, 6.0), (13.0, 14.0), (17.0, 14.0)],
                vec![(2.5, 14.0), (6.0, 14.0), (13.0, 6.0), (17.0, 6.0)],
                vec![(15.0, 4.0), (17.0, 6.0), (15.0, 8.0)],
                vec![(15.0, 12.0), (17.0, 14.0), (15.0, 16.0)],
            ],
            Ikona::Opakovat => vec![
                vec![(4.0, 9.0), (4.0, 6.0), (15.5, 6.0)],
                vec![(13.5, 4.0), (15.5, 6.0), (13.5, 8.0)],
                vec![(16.0, 11.0), (16.0, 14.0), (4.5, 14.0)],
                vec![(6.5, 12.0), (4.5, 14.0), (6.5, 16.0)],
            ],
            Ikona::Hladat => vec![obluk(8.5, 8.5, 5.5, 0.0, 360.0), vec![(12.5, 12.5), (17.0, 17.0)]],
            // ozubené koleso: jeden uzavretý obrys so 6 zubami ako lichobežníky (nie lúče – tie sa čítajú ako
            // slnko, ktoré je v editore Jas) a otvor v strede
            Ikona::Nastavenia => {
                let (r_paty, r_hlavy) = (5.3, 7.5);
                let mut obrys = Vec::new();
                for i in 0..6 {
                    let s = i as f32 * 60.0;
                    let bod = |r: f32, uhol: f32| {
                        let u = (uhol - 90.0f32).to_radians();
                        (10.0 + r * u.cos(), 10.0 + r * u.sin())
                    };
                    obrys.push(bod(r_paty, s - 17.0));
                    obrys.push(bod(r_hlavy, s - 9.0));
                    obrys.push(bod(r_hlavy, s + 9.0));
                    obrys.push(bod(r_paty, s + 17.0));
                    // päta medzi zubami po kružnici
                    for k in 1..4 {
                        obrys.push(bod(r_paty, s + 17.0 + k as f32 * 6.5));
                    }
                }
                obrys.push(obrys[0]);
                vec![obrys, obluk(10.0, 10.0, 2.3, 0.0, 360.0)]
            }
            Ikona::Info => {
                vec![obluk(10.0, 10.0, 7.5, 0.0, 360.0), vec![(10.0, 9.0), (10.0, 14.0)], bodka(10.0, 6.0)]
            }
            Ikona::Zavriet => vec![vec![(5.0, 5.0), (15.0, 15.0)], vec![(15.0, 5.0), (5.0, 15.0)]],
            Ikona::Dozadu => {
                vec![vec![(16.5, 10.0), (3.5, 10.0)], vec![(8.5, 5.0), (3.5, 10.0), (8.5, 15.0)]]
            }
            Ikona::Domov => vec![
                vec![(2.5, 9.5), (10.0, 3.0), (17.5, 9.5)],
                vec![(4.5, 8.0), (4.5, 17.0), (15.5, 17.0), (15.5, 8.0)],
                vec![(8.5, 17.0), (8.5, 12.0), (11.5, 12.0), (11.5, 17.0)],
            ],
            Ikona::Film => vec![
                obdlznik(2.5, 3.5, 17.5, 16.5),
                vec![(6.5, 3.5), (6.5, 16.5)],
                vec![(13.5, 3.5), (13.5, 16.5)],
                vec![(2.5, 7.8), (6.5, 7.8)],
                vec![(2.5, 12.2), (6.5, 12.2)],
                vec![(13.5, 7.8), (17.5, 7.8)],
                vec![(13.5, 12.2), (17.5, 12.2)],
            ],
            Ikona::Hudba => vec![
                vec![(7.5, 14.0), (7.5, 5.5), (16.0, 3.5), (16.0, 12.0)],
                obluk(5.5, 14.5, 2.0, 0.0, 360.0),
                obluk(14.0, 12.5, 2.0, 0.0, 360.0),
            ],
            Ikona::Fotka => vec![
                obdlznik(2.5, 4.5, 17.5, 15.5),
                vec![(2.5, 13.5), (7.0, 9.0), (10.5, 12.5), (12.5, 10.5), (17.5, 15.0)],
                obluk(13.5, 7.8, 1.4, 0.0, 360.0),
            ],
            Ikona::Titulky => vec![
                obdlznik(2.5, 4.5, 17.5, 15.5),
                vec![(5.5, 10.0), (9.0, 10.0)],
                vec![(11.0, 10.0), (14.5, 10.0)],
                vec![(5.5, 12.8), (14.5, 12.8)],
            ],
            Ikona::Plus => vec![vec![(10.0, 4.0), (10.0, 16.0)], vec![(4.0, 10.0), (16.0, 10.0)]],
            // záložka: pás so zárezom dole
            // H194: vyplnená záložka – obrys ten istý (hrana ťahom), vnútro výplňou
            Ikona::Zalozka | Ikona::ZalozkaPlna => {
                vec![vec![(5.5, 3.0), (14.5, 3.0), (14.5, 17.0), (10.0, 13.0), (5.5, 17.0), (5.5, 3.0)]]
            }
            Ikona::Fajka => vec![vec![(3.5, 10.5), (8.0, 15.0), (16.5, 5.5)]],
            Ikona::ZivaTv => vec![
                obdlznik(2.5, 3.5, 17.5, 14.0),
                vec![(6.5, 17.0), (13.5, 17.0)],
                vec![(8.6, 6.4), (12.6, 8.75), (8.6, 11.1), (8.6, 6.4)],
            ],
            Ikona::Serial => {
                vec![obdlznik(2.5, 6.5, 14.5, 16.5), vec![(5.5, 3.5), (17.5, 3.5), (17.5, 13.5)]]
            }
            // hodiny: oblúk s medzerou vľavo hore, na začiatku šípka; ručičky
            Ikona::Historia => vec![
                obluk(10.0, 10.0, 7.0, 200.0, 520.0),
                vec![(2.0, 5.2), (3.4, 7.6), (6.0, 6.9)],
                vec![(10.0, 6.0), (10.0, 10.0), (12.8, 11.8)],
            ],
            Ikona::Rozbalit => vec![
                vec![(4.5, 5.0), (9.5, 10.0), (4.5, 15.0)],
                vec![(10.5, 5.0), (15.5, 10.0), (10.5, 15.0)],
            ],
            // kruh a priečka zľava hore doprava dole (znak zákazu)
            Ikona::Odmietnut => vec![obluk(10.0, 10.0, 7.0, 0.0, 360.0), vec![(5.0, 5.0), (15.0, 15.0)]],
            Ikona::Zbalit => vec![
                vec![(9.5, 5.0), (4.5, 10.0), (9.5, 15.0)],
                vec![(15.5, 5.0), (10.5, 10.0), (15.5, 15.0)],
            ],
            Ikona::Upravy => vec![
                vec![(2.5, 6.0), (10.2, 6.0)],
                vec![(13.8, 6.0), (17.5, 6.0)],
                obluk(12.0, 6.0, 1.8, 0.0, 360.0),
                vec![(2.5, 10.0), (5.2, 10.0)],
                vec![(8.8, 10.0), (17.5, 10.0)],
                obluk(7.0, 10.0, 1.8, 0.0, 360.0),
                vec![(2.5, 14.0), (11.2, 14.0)],
                vec![(14.8, 14.0), (17.5, 14.0)],
                obluk(13.0, 14.0, 1.8, 0.0, 360.0),
            ],
            Ikona::Zoznam => vec![
                vec![(7.0, 5.5), (17.0, 5.5)],
                vec![(7.0, 10.0), (17.0, 10.0)],
                vec![(7.0, 14.5), (17.0, 14.5)],
                bodka(3.5, 5.5),
                bodka(3.5, 10.0),
                bodka(3.5, 14.5),
            ],
            Ikona::Tema => vec![obluk(10.0, 10.0, 7.5, 0.0, 360.0)],
            // štyri rohy – obraz sa roztiahne do rohov obrazovky
            Ikona::CelaObrazovka => vec![
                vec![(3.0, 7.5), (3.0, 3.5), (7.0, 3.5)],
                vec![(13.0, 3.5), (17.0, 3.5), (17.0, 7.5)],
                vec![(17.0, 12.5), (17.0, 16.5), (13.0, 16.5)],
                vec![(7.0, 16.5), (3.0, 16.5), (3.0, 12.5)],
            ],
            // kruhová šípka proti smeru hodinových ručičiek s číslom 10 (Dopredu10 je jej presné zrkadlo)
            Ikona::Spat10 => {
                let mut v =
                    vec![obluk(10.0, 10.5, 7.0, -100.0, 200.0), vec![(1.8, 5.3), (3.4, 8.6), (6.8, 7.4)]];
                v.extend(desat());
                v
            }
            Ikona::Dopredu10 => {
                let mut v =
                    vec![obluk(10.0, 10.5, 7.0, -20.0, 280.0), vec![(18.2, 5.3), (16.6, 8.6), (13.2, 7.4)]];
                v.extend(desat());
                v
            }
            // bublina reči s vlnou zvuku – výber jazyka zvukovej stopy
            Ikona::ZvukovaStopa => vec![
                vec![
                    (4.5, 3.5),
                    (15.5, 3.5),
                    (17.5, 5.5),
                    (17.5, 12.0),
                    (15.5, 14.0),
                    (8.5, 14.0),
                    (4.5, 17.5),
                ],
                vec![(4.5, 17.5), (4.5, 14.0), (2.5, 12.0), (2.5, 5.5), (4.5, 3.5)],
                vec![(6.5, 8.0), (6.5, 9.5)],
                vec![(8.8, 6.5), (8.8, 11.0)],
                vec![(11.2, 7.3), (11.2, 10.2)],
                vec![(13.5, 6.0), (13.5, 11.5)],
            ],
            Ikona::Stlmit => vec![
                vec![(3.0, 7.5), (6.0, 7.5), (10.0, 4.0), (10.0, 16.0), (6.0, 12.5), (3.0, 12.5), (3.0, 7.5)],
                vec![(12.5, 7.5), (17.5, 12.5)],
                vec![(17.5, 7.5), (12.5, 12.5)],
            ],
            Ikona::UsbKluc => vec![
                vec![(6.0, 9.0), (14.0, 9.0), (14.0, 18.0), (6.0, 18.0), (6.0, 9.0)],
                obdlznik(7.5, 2.5, 12.5, 9.0),
                bodka(9.0, 5.5),
                bodka(11.0, 5.5),
            ],
            Ikona::Priblizit => vec![
                obluk(8.5, 8.5, 5.5, 0.0, 360.0),
                vec![(12.5, 12.5), (17.0, 17.0)],
                vec![(6.0, 8.5), (11.0, 8.5)],
                vec![(8.5, 6.0), (8.5, 11.0)],
            ],
            Ikona::Oddialit => {
                vec![
                    obluk(8.5, 8.5, 5.5, 0.0, 360.0),
                    vec![(12.5, 12.5), (17.0, 17.0)],
                    vec![(6.0, 8.5), (11.0, 8.5)],
                ]
            }
            Ikona::Odstranit => vec![
                vec![(3.0, 5.5), (17.0, 5.5)],
                vec![(7.5, 5.5), (7.5, 3.0), (12.5, 3.0), (12.5, 5.5)],
                vec![(4.8, 5.5), (5.8, 17.0), (14.2, 17.0), (15.2, 5.5)],
                vec![(8.5, 8.5), (8.5, 14.0)],
                vec![(11.5, 8.5), (11.5, 14.0)],
            ],
            Ikona::Ponuka => vec![bodka(4.5, 10.0), bodka(10.0, 10.0), bodka(15.5, 10.0)],
            // dve ohnivká reťaze – šírka a výška sa menia spolu
            Ikona::Retaz => {
                vec![kapsula((4.6, 15.4), (8.4, 11.6), 2.6), kapsula((11.6, 8.4), (15.4, 4.6), 2.6)]
            }
            Ikona::NaSirku => vec![obdlznik(2.5, 5.5, 17.5, 14.5)],
            Ikona::NaVysku => vec![obdlznik(5.5, 2.5, 14.5, 17.5)],
            // obrys o polovicu ťahu dnu – vonkajší okraj sedí s plnou hviezdou
            Ikona::HviezdaPrazdna => {
                let mut b = hviezda(1.0 - 0.85 / 8.0);
                b.push(b[0]);
                vec![b]
            }
        }
    }

    /// Vyplnená časť ikony (mnohouholník), ak ju má.
    pub fn vypln(self) -> Option<Tah> {
        match self {
            // trojuholník je o 0,8 bodu vpravo od geometrického stredu – opticky stojí v strede kruhu
            Ikona::Prehrat => Some(vec![(7.3, 4.5), (16.3, 10.0), (7.3, 15.5)]),
            Ikona::Hviezda => Some(hviezda(1.0)),
            Ikona::ZalozkaPlna => {
                Some(vec![(5.5, 3.0), (14.5, 3.0), (14.5, 17.0), (10.0, 13.0), (5.5, 17.0)])
            }
            Ikona::Tema => Some(obluk(10.0, 10.0, 7.5, 90.0, 270.0)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn ikony_su_na_mriezke_a_v_zivej_ploche() {
        // ťah s polovičnou hrúbkou nesmie vyjsť z mriežky 20 × 20
        for ik in VSETKY {
            let mut body: Vec<(f32, f32)> = ik.tahy().into_iter().flatten().collect();
            body.extend(ik.vypln().unwrap_or_default());
            assert!(!body.is_empty(), "{ik:?} nemá ťahy");
            for (x, y) in body {
                assert!(
                    (1.5..=18.5).contains(&x) && (1.5..=18.5).contains(&y),
                    "{ik:?}: bod ({x}, {y}) mimo plochy"
                );
            }
        }
    }

    #[test]
    fn znova_je_presne_zrkadlo_vratit() {
        let body = |ik: Ikona, zrkadlo: bool| {
            let mut b: Vec<(i32, i32)> = ik
                .tahy()
                .into_iter()
                .flatten()
                .map(|(x, y)| {
                    (
                        ((if zrkadlo { 20.0 - x } else { x }) * 100.0).round() as i32,
                        (y * 100.0).round() as i32,
                    )
                })
                .collect();
            b.sort_unstable();
            b
        };
        assert_eq!(body(Ikona::Znova, false), body(Ikona::Vratit, true));
        assert_eq!(body(Ikona::Dopredu10, false).len(), body(Ikona::Spat10, true).len());
    }

    #[test]
    fn mena_ikon_su_jedinecne() {
        for (i, a) in VSETKY.iter().enumerate() {
            assert!(VSETKY[i + 1..].iter().all(|b| b.meno() != a.meno()), "{a:?}");
        }
    }
}
