//! Vymyslený priečinok meraní na skúšky a na porovnanie stránky so schváleným návrhom. Krabičky, časy a hodnoty sú
//! tie isté ako v klikacom návrhu; adresy, mená aj čísla sú vymyslené.

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Hodiny ukážky: 30. 12. 2026 14:32:05 (miestny čas).
pub const TERAZ: u64 = 1_798_637_525;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scena {
    /// bežný deň s jedným problémom
    Bezny,
    Pokoj,
    /// prvé spustenie, nič sa neozvalo
    Prazdne,
    BezSpojenia,
}

impl Scena {
    pub fn z_textu(t: &str) -> Option<Scena> {
        match t {
            "bezny" => Some(Scena::Bezny),
            "pokoj" => Some(Scena::Pokoj),
            "prazdne" => Some(Scena::Prazdne),
            "bezspojenia" => Some(Scena::BezSpojenia),
            _ => None,
        }
    }
}

/// Vytvorený priečinok nastavení a meraní.
#[derive(Debug, Clone)]
pub struct Ukazka {
    pub nastavenia: PathBuf,
    pub merania: PathBuf,
}

const NOVA: &str = "a1b2c30";
const STARA: &str = "b2c3d41";
const STARSIA: &str = "c3d4e52";
/// (odtlačok, miestny čas v SEČ)
const VERZIE: [(&str, &str); 8] = [
    ("d4e5f63", "2026-12-18 09:30"),
    ("e5f6a74", "2026-12-20 17:00"),
    ("f6a7b85", "2026-12-22 08:10"),
    ("a7b8c96", "2026-12-23 19:45"),
    ("b8c9da7", "2026-12-26 11:20"),
    (STARSIA, "2026-12-28 18:05"),
    (STARA, "2026-12-29 21:40"),
    (NOVA, "2026-12-30 14:20"),
];

const ZARIADENIA: [(&str, &str); 7] = [
    ("02-00-00-00-00-01", "ODROID C4"),
    ("02-00-00-00-00-02", "X96 Max Plus"),
    ("02-00-00-00-00-03", "RPi 3 B+ kovový chladič"),
    ("02-00-00-00-00-04", "RPi 3 B+ plastová krabička"),
    ("02-00-00-00-00-05", "RPi 400"),
    ("02-00-00-00-00-06", "RPi 5"),
    ("02-00-00-00-00-07", "Server zberača (RPi 4)"),
];
/// Najvyššia teplota, HEVC 1080p, HEVC 720p.
const VYKON: [(f64, f64, f64); 6] = [
    (58.0, 61.0, 118.0),
    (59.0, 38.0, 77.0),
    (64.0, 19.0, 41.0),
    (66.0, 18.0, 39.0),
    (57.0, 34.0, 70.0),
    (72.0, 88.0, 171.0),
];

fn kto(c: usize) -> String {
    let (mac, nazov) = ZARIADENIA[c - 1];
    format!("{c:02} {nazov} ({mac})")
}

/// Sekundy od 1970 z miestneho zimného času.
fn unix(t: &str) -> u64 {
    let c = sklenik_merania::prehlad::cas_z_textu(t).unwrap_or((1970, 1, 1, 0, 0, 0));
    (sklenik_merania::prehlad::poradie(c) - 3600).max(0) as u64
}

/// Opakovateľná náhoda 0 až 1.
struct Nahoda(u32);

impl Nahoda {
    fn dalsia(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(self.0 >> 8) / f64::from(1u32 << 24)
    }
}

/// Riadky denníka, zoradia sa podľa času.
#[derive(Default)]
struct Dennik(Vec<(String, String)>);

impl Dennik {
    /// `t` je „29. 21:15:00“ v decembri 2026.
    fn r(&mut self, t: &str, text: impl Into<String>) {
        let (d, h) = t.split_once(". ").unwrap_or(("30", t));
        let h = if h.len() == 5 { format!("{h}:00") } else { h.to_string() };
        self.0.push((format!("2026-12-{d:0>2} {h}"), text.into()));
    }

    fn k(&mut self, t: &str, c: usize, text: &str) {
        self.r(t, format!("{}: {text}", kto(c)));
    }

    /// Celá aktualizácia krabičky.
    fn aktualizacia(&mut self, den: &str, pred: &str, po: &str, c: usize, z: &str, na: &str) {
        let v = format!("{den}. {pred}");
        self.k(&v, c, &format!("ponúkam aktualizáciu {z} → {na} (43.5 MB, R264)"));
        self.k(&format!("{v}:20"), c, &format!("sťahuje aktualizáciu {na}"));
        self.k(&format!("{v}:40"), c, &format!("aktualizácia {na} pripravená na karte – reštart hneď"));
        self.k(&format!("{den}. {po}"), c, &format!("aktualizácia {na} potvrdená (beží, zberač odpovedá)"));
    }

    fn film(&mut self, t: &str, c: usize, zdroj: &str) {
        self.k(t, c, &format!("TV (A8): TV FILM verzia=1 subor={zdroj} dekoder=hw fps=25.000"));
        self.k(
            &format!("{t}:01"),
            c,
            "strážca: chladné prehrávanie – strop 1000 MHz, jadrá 2 (začiatok filmu, hw, úroveň 1/3)",
        );
    }

    fn usek(&mut self, t: &str, c: usize, s: u32, teplota: &str, vynechanych: u32) {
        let d = s * 25;
        self.k(t, c, &format!(
            "TV (A8): TV FILM_TEPLO cast=usek cas_s={s} teplota={teplota} takt_mhz=600/712/1000 strop_mhz=1000/2000 jadier=2/4 \
             osd_najviac_ms=8 kolo_najviac_ms=22 dekodovanych={d} zobrazenych={} vynechanych={vynechanych} zahodenych=0 chladne=1/3",
            d - vynechanych
        ));
    }

    fn vysledok(&mut self, t: &str, c: usize, s: u32, teplota: &str, vynechanych: u32) {
        let d = s * 25;
        self.k(t, c, &format!(
            "TV (A8): TV FILM_VYSLEDOK cas_s={s} dekodovanych={d} zobrazenych={} vynechanych={vynechanych} zahodenych=0 chybnych=0 \
             teplota={teplota} stav=ok",
            d - vynechanych
        ));
    }

    fn text(mut self) -> String {
        self.0.sort_by(|a, b| a.0.cmp(&b.0));
        self.0.iter().map(|(t, x)| format!("{t}  {x}\r\n")).collect()
    }
}

/// Vytvorí ukážku v prázdnom priečinku `kde`.
pub fn vytvor(kde: &Path, scena: Scena) -> io::Result<Ukazka> {
    let u = Ukazka { nastavenia: kde.join("nastavenia"), merania: kde.join("RPI").join("ZBER_MERANI") };
    fs::create_dir_all(&u.nastavenia)?;
    fs::create_dir_all(&u.merania)?;
    let m = &u.merania;
    fs::write(
        u.nastavenia.join("zberac.txt"),
        format!("# ORCHIDEA\npriecinok={}\ntema=tmava\n", m.display()),
    )?;
    let mut pc = Dennik::default();
    pc.r("30. 06:02", format!("zberač spustený · verzia 0.1.0 · {STARA} · priečinok ukážky"));
    if scena == Scena::Prazdne {
        pc.r("30. 06:03", "server zberača sa po štarte nenašiel – krabičkám odpovedá PC");
        fs::write(m.join("_zariadenia.txt"), "# Zoznam zariadení\r\n")?;
        fs::write(m.join("_dennik-zberaca.txt"), pc.text())?;
        return Ok(u);
    }
    spolocne(&u)?;
    let mlci = scena == Scena::BezSpojenia;
    let server = dennik_servera(scena, &mut pc);
    fs::write(m.join("_dennik-servera.txt"), server.text())?;
    pc.r(
        "30. 06:03",
        "server zberača beží (skúšobná adresa) – PC je záložný zberač (zrkadlo), krabičkám odpovedá server",
    );
    pc.r("30. 09:14", "synchronizácia so serverom: stiahnuté 98 kB, nahraté 0 kB, súborov 128");
    pc.r(
        "30. 12:40",
        "obrazy: stabilný obraz 2026-12-30 14-20 a1b2c30 stiahnutý a overený (SHA-256, 412 MB)",
    );
    pc.r("30. 13:48", "synchronizácia so serverom: stiahnuté 9 kB, nahraté 0 kB, súborov 3");
    if mlci {
        pc.r("30. 13:52", "server zberača neodpovedá – krabičkám odpovedá znova PC");
    } else {
        pc.r("30. 14:30", "synchronizácia so serverom: stiahnuté 4 kB, nahraté 0 kB, súborov 2");
        pc.r(
            "30. 14:25",
            format!("nová verzia zberača {NOVA} prevzatá zo servera a overená – nainštaluje sa sama"),
        );
    }
    fs::write(m.join("_dennik-zberaca.txt"), pc.text())?;
    let spojenia = if mlci { "2026-12-30 13:40" } else { "2026-12-30 14:24" };
    fs::write(
        m.join("_spojenia.txt"),
        format!(
            "{spojenia} · spojenie: bez spojenia {} od 29. 12. 21:16{}\r\n",
            kto(4),
            if scena == Scena::Bezny { format!(" · {} od 30. 12. 13:50", kto(3)) } else { String::new() }
        ),
    )?;
    merania(m, scena)?;
    dohlad(m, if mlci { "13:48" } else { "14:31" })?;
    Ok(u)
}

fn spolocne(u: &Ukazka) -> io::Result<()> {
    let m = &u.merania;
    let zoznam: String = ZARIADENIA
        .iter()
        .enumerate()
        .map(|(i, (mac, n))| format!("{} | {} | {n}\r\n", i + 1, mac.replace('-', ":")))
        .collect();
    fs::write(m.join("_zariadenia.txt"), format!("# Zoznam zariadení\r\n{zoznam}"))?;
    let verzie: String = VERZIE.iter().map(|(o, t)| format!("{o} | {} | klic\r\n", unix(t))).collect();
    fs::write(m.join("_verzie.txt"), format!("# ORCHIDEA – verzie\r\n{verzie}"))?;
    fs::write(m.join("_poloha.txt"), "obec=Vzorová Lehota sirka=48.7 dlzka=19.1\n")?;
    fs::write(
        m.join("_spotreba-limitu.txt"),
        "2026-12-28 21:02  týždeň 18 %\r\n2026-12-29 20:45  týždeň 33 %\r\n2026-12-30 09:10  týždeň 41 %\r\n",
    )?;
    fs::create_dir_all(m.join("_pocasie"))?;
    fs::write(
        m.join("_pocasie/2026-12-30.txt"),
        "# počasie\n06:00 teraz teplota=-4 vlhkost=88 kod=3 vietor_kmh=9\n\
         12:02 teraz teplota=-2 vlhkost=86 kod=73 vietor_kmh=14 | den=2026-12-30 kod=73 max=-1 min=-5 | \
         den=2026-12-31 kod=3 max=0 min=-6 | den=2027-01-01 kod=2 max=-2 min=-9 | den=2027-01-02 kod=0 max=-3 min=-11\n",
    )?;
    fs::create_dir_all(m.join("_suhrn"))?;
    fs::write(
        m.join("_suhrn/2026-12-30 07-30.txt"),
        "- Hotové: plynulejšie pretáčanie filmov, rýchlejšie otváranie Kinovne.\r\n- Chystá sa: nový vzhľad televízneho \
         programu.\r\n- Od teba netreba nič.\r\n",
    )?;
    fs::write(
        u.nastavenia.join("zapisane.txt"),
        format!(
            "cas_unix={} · disk 2 (Skúšobný disk, USB, 8 GB) · obraz sklenik-rpi.zip · meno 02 X96 Max Plus · zberac áno · odtlacok \
             00 · druhý oddiel nie – málo miesta\r\ncas_unix={} · disk 3 (Generic STORAGE DEVICE, USB, 16 GB) · obraz \
             sklenik-rpi.zip · meno 03 RPi 3 B+ · zberac áno · odtlacok 01 · druhý oddiel ORCHIDEA 11 GB\r\ncas_unix={} · disk 3 \
             (Generic STORAGE DEVICE, USB, 32 GB) · obraz sklenik-rpi.zip · meno 06 RPi 5 · zberac áno · odtlacok 02 · druhý oddiel \
             ORCHIDEA 27 GB\r\n",
            unix("2026-12-12 19:02"),
            unix("2026-12-19 10:15"),
            unix("2026-12-28 17:40")
        ),
    )?;
    let z = m.join("_aktualizacia/zberac-windows-x86_64");
    fs::create_dir_all(&z)?;
    fs::write(z.join("orchidea-zberac.exe"), "ukážka")?;
    fs::write(
        z.join("popis.txt"),
        format!(
            "druh=zberac\narch=windows-x86_64\nverzia={NOVA}\ncas={}\nsubor=orchidea-zberac.exe {} {}\n",
            unix(VERZIE[7].1),
            "ukážka".len(),
            "0".repeat(64)
        ),
    )?;
    for (kde, kanal, cas, velkost, stiahnute) in [
        ("STABILNY/2026-12-30 14-20 a1b2c30", "stabilny", "2026-12-30T13:20:00Z", 412u64, "2026-12-30 12:40"),
        ("SKUSOBNY", "skusobny", "2026-12-30T15:05:00Z", 415, "2026-12-30 14:10"),
    ] {
        let d = m.with_file_name("OBRAZY").join("A-OFICIALNY-S3").join(kde);
        fs::create_dir_all(&d)?;
        fs::write(d.join("sklenik-rpi.zip"), "ukážka")?;
        fs::write(
            d.join("popis.txt"),
            format!(
                "druh=A-OFICIALNY-S3\nkanal={kanal}\nverzia={NOVA}\ncas_commitu={cas}\nsubor=sklenik-rpi.zip {} sha256:{}\n\
                 stiahnute={stiahnute}\n",
                velkost << 20,
                "0".repeat(64)
            ),
        )?;
    }
    Ok(())
}

/// Denník servera; čo krabičky hlásili po výpadku servera, je v denníku počítača.
fn dennik_servera(scena: Scena, pc: &mut Dennik) -> Dennik {
    let mut d = Dennik::default();
    let pokoj = scena != Scena::Bezny;
    d.r("24. 09:10", format!("zberač spustený · verzia 0.1.0 · {STARSIA} · priečinok ukážky"));
    for c in 1..=7 {
        d.aktualizacia(
            "28",
            &format!("19:{:02}", 10 + c),
            &format!("19:{:02}", 20 + c),
            c,
            "b8c9da7",
            STARSIA,
        );
        d.k("29. 18:00", c, "film (A6): FILM verzia=1 subor=film_a6.mkv dekoder=hw fps=24.000");
        let vyn = if c == 3 || c == 4 { 65 } else { 0 };
        d.k("29. 18:00:30", c, &format!(
            "film (A6): FILM_VYSLEDOK cas_s=30 dekodovanych=720 zobrazenych={} vynechanych={vyn} zahodenych=0 chybnych=0 teplota=45.0-50.0 stav=ok",
            720 - vyn
        ));
    }
    // včera
    d.film("29. 18:25", 1, "film.mkv");
    d.vysledok("29. 20:05", 1, 5700, "44.0-52.0", 142);
    d.film("29. 17:10", 3, "film.mkv");
    d.vysledok("29. 18:45", 3, 5700, "50.0-60.0", 5415);
    d.k("29. 20:09", 4, &format!("ponúkam aktualizáciu {STARSIA} → {STARA} (43.5 MB, R264)"));
    d.k("29. 20:10", 4, &format!("sťahuje aktualizáciu {STARA}"));
    d.k("29. 20:12", 4, &format!("aktualizácia {STARA} zlyhala: po reštarte sa krabička nepotvrdila do 5 minút, vrátila sa k pôvodnej verzii"));
    for (pred, po, c) in [
        ("20:24", "20:31", 4),
        ("21:45", "21:52", 6),
        ("21:51", "21:58", 5),
        ("22:03", "22:10", 3),
        ("22:12", "22:19", 1),
        ("22:21", "22:28", 2),
        ("22:30", "22:37", 7),
    ] {
        d.aktualizacia("29", pred, po, c, STARSIA, STARA);
    }
    d.k("29. 21:14", 4, "DOMOV_POKOJ obraz=domov teplota=49.0 (48.0-49.5) takt=600/1400");
    d.k("29. 21:15", 4, "POHOTOVOST zacatok dovod=pouzivatel ako=ponuka tv_ukazoval_krabicku=ano (H382)");
    // dnes
    d.film("30. 08:05", 1, "s3");
    d.vysledok("30. 09:45", 1, 6000, "44.0-56.0", 300);
    d.film("30. 11:22", 6, "prud");
    d.k("30. 11:40", 6, "TV (A8): TV FILM_OBNOVA pokus=1 cakanie_ms=2000 skok_na_okraj=nie");
    d.k("30. 11:52", 6, "TV (A8): TV FILM_OBNOVA pokus=1 cakanie_ms=4000 skok_na_okraj=ano");
    d.usek("30. 12:09", 6, 2880, "58.0-66.0", 144);
    d.vysledok("30. 12:10", 6, 2880, "58.0-66.0", 144);
    d.r(
        "30. 12:31",
        "aktualizacia-klic: GitHub – server neodpovedal včas, druhý pokus úspešný (chyba siete)",
    );
    d.r(
        "30. 12:42",
        format!("GitHub: nové vydanie aktualizacia-klic → {NOVA} stiahnuté a overené – ponúkam krabičkám"),
    );
    d.r("30. 12:48", format!("nasadenie {NOVA} (H328): skúšobná krabička je 01 – ostatné počkajú na jej samomeranie a 60 min bez chyby"));
    for (pred, po, c) in
        [("12:48", "12:55", 1), ("13:13", "13:20", 7), ("13:34", "13:41", 2), ("13:51", "13:58", 6)]
    {
        if scena != Scena::BezSpojenia || po < "13:48" {
            d.aktualizacia("30", pred, po, c, STARA, NOVA);
        } else {
            pc.aktualizacia("30", pred, po, c, STARA, NOVA);
        }
    }
    for (t, c) in [("11:20", 3), ("13:15", 1), ("13:35", 2), ("13:35", 5)] {
        d.k(&format!("30. {t}"), c, "meranie dokončené (15 min od začiatku pri nečinnosti, prerušené 0×)");
    }
    for c in [1, 2, 5, 6] {
        d.k("30. 10:00", c, "TV (A8): TV S3: otvorenie z pamäte 700 ms (skúška)");
        d.k(
            "30. 10:01",
            c,
            "TV (A8): TV IPTV: načítanie – kategórie 120 ms, stanice 1200 ms (300), blokovaný vstup 90 ms",
        );
        d.k(
            "30. 10:02",
            c,
            "TV (A8): TV plagáty: 12 – rozpis ms (priemer/najdlhšie): prvý z karty 300/545, zámok karty 1/2",
        );
    }
    d.k("30. 10:00", 3, "TV (A8): TV S3: otvorenie z pamäte 900 ms (skúška)");
    d.k(
        "30. 10:01",
        3,
        "TV (A8): TV IPTV: načítanie – kategórie 220 ms, stanice 2800 ms (300), blokovaný vstup 110 ms",
    );
    // krabička 02 práve prehráva
    d.film("30. 13:19", 2, "s3");
    d.k("30. 14:31", 7, "HYFA rezim zmena=dovod (H334)");
    let (z, kam): (&str, &mut Dennik) = if scena == Scena::BezSpojenia {
        d.0.retain(|r| r.0.as_str() < "2026-12-30 13:48:30");
        ("14:31:10", pc)
    } else {
        ("14:31:10", &mut d)
    };
    let z = format!("30. {z}");
    let pokojne = |t: &str| format!("DOMOV_POKOJ obraz=domov teplota={t} (40.0-60.0) takt=600/1800");
    kam.usek(&z, 2, 4320, "55.0-57.0", 216);
    kam.k(&z, 1, &pokojne("46.0"));
    if pokoj {
        kam.aktualizacia("30", "14:01", "14:08", 3, STARA, NOVA);
        kam.aktualizacia("30", "14:11", "14:18", 5, STARA, NOVA);
        kam.k("30. 14:30:10", 3, &pokojne("48.0"));
        kam.k(&z, 5, &pokojne("51.0"));
        kam.k(&z, 6, &pokojne("53.0"));
    } else {
        kam.k("30. 13:50", 3, &pokojne("49.0"));
        kam.k(
            "30. 14:20",
            3,
            "neozvala sa 30 min (naposledy 2026-12-30 13:50) – je vypnutá, bez siete alebo zamrznutá? (A3)",
        );
        kam.k("30. 14:30", 5, &format!("ponúkam aktualizáciu {STARA} → {NOVA} (43.5 MB, R264)"));
        kam.k("30. 14:30:05", 5, &format!("sťahuje aktualizáciu {NOVA}"));
        kam.k("30. 14:30:10", 5, &pokojne("51.0"));
        kam.k("30. 14:02", 6, "meranie spustené pri nečinnosti (11 min bez klávesu)");
        kam.k("30. 14:05", 6, &pokojne("72.0"));
        kam.k(
            "30. 14:05:01",
            6,
            "meranie počká – krabička je nečinná, ale čip je nad cieľom strážcu (chladný systém)",
        );
        kam.k(&z, 6, &pokojne("72.0"));
    }
    d
}

/// Merania za 14 dní; dnešné počty a časy sú ako v návrhu.
fn merania(m: &Path, scena: Scena) -> io::Result<()> {
    let mut r = Nahoda(7);
    let dnes: [&[&str]; 6] =
        [&["09-50", "13-00"], &["09-20", "13-20"], &["11-05"], &[], &["13-20"], &["08-10", "10-20", "14-02"]];
    for c in 1..=6usize {
        let zar = m.join(kto(c));
        let (tmax, hevc, hevc720) = VYKON[c - 1];
        let tmax = if c == 6 && scena != Scena::Bezny { 61.0 } else { tmax };
        for den in 17..=30u32 {
            let casy: Vec<String> = if den == 30 {
                dnes[c - 1].iter().map(|x| x.to_string()).collect()
            } else if den == 29 && c == 4 {
                vec!["20-25".into()]
            } else {
                (0..1 + usize::from(r.dalsia() > 0.6)).map(|i| format!("{:02}-15", 9 + i * 6)).collect()
            };
            for (i, cas) in casy.iter().enumerate() {
                let posledne = i + 1 == casy.len();
                let prerusene = c == 6 && den == 30 && posledne && scena == Scena::Bezny;
                let verzia = VERZIE
                    .iter()
                    .rev()
                    .find(|v| v.1 < format!("2026-12-{den:02} {}", cas.replace('-', ":")).as_str());
                let verzia = if den == 30 && (c != 3 || scena != Scena::Bezny) && c != 5 {
                    NOVA
                } else {
                    verzia.map_or("d4e5f63", |v| v.0)
                };
                let t = match (c, den) {
                    // krabička 06 sa posledné dni otepľuje
                    (6, 28..=30) if scena == Scena::Bezny => [63.0, 67.0, 72.0][den as usize - 28],
                    (6, 0..=29) => 59.0 + r.dalsia() * 3.0,
                    // posledné meranie je to z tabuľky (krabička 04 je od včera vypnutá)
                    _ if den == 30 || (c == 4 && den == 29) => tmax,
                    _ => tmax - 2.0 + r.dalsia() * 2.0,
                };
                let p = zar.join(format!("2026-12-{den:02} {cas} {verzia}"));
                fs::create_dir_all(&p)?;
                let podiel = 0.8 + 0.2 * f64::from(den - 17) / 13.0;
                fs::write(p.join("01-zaznam.txt"), zaznam(c, t, hevc * podiel, hevc720 * podiel))?;
                if !prerusene {
                    let (h, min) = cas.split_once('-').unwrap_or(("9", "0"));
                    let min = min.parse::<u32>().unwrap_or(0) + 15;
                    let h = h.parse::<u32>().unwrap_or(0) + min / 60;
                    fs::write(
                        p.join("HOTOVE.txt"),
                        format!("meranie dobehlo (HOTOVÉ) 2026-12-{den:02} {h:02}:{:02}\r\n", min % 60),
                    )?;
                }
            }
        }
    }
    Ok(())
}

fn zaznam(c: usize, tmax: f64, hevc: f64, hevc720: f64) -> String {
    let t0 = 39.0 + (c % 3) as f64 * 2.0;
    let krivka: Vec<(u32, f64)> = (0..49u32)
        .map(|i| {
            let s = i * 15;
            let hore = t0 + (tmax + 1.2 - t0) * (1.0 - (-f64::from(s) / (130.0 + c as f64 * 12.0)).exp());
            (s, (hore - f64::from(s.saturating_sub(600)) / 22.0).min(tmax))
        })
        .collect();
    let koniec = krivka.last().map_or(t0, |b| b.1);
    let mut t = format!(
        "ORCHIDEA OS – samomeranie · záznam 1/1\nteplota: 0. min {t0:.1} · 3. min {:.1} · 12. min {koniec:.1} °C\n\
         najvyššia {tmax:.1} °C (v 9:30) · najnižšia {t0:.1} °C\nustálená od 8:00 (±0,5 °C okolo {:.1} °C)\n\
         vyťaženie procesora: priemer 31 %, najviac 100 %\n\
         film1080 1920×1080: bitová zhoda ✓ (ukážka) · 1 vlákno {:.1} obr./s · 4 vlákna {hevc:.1} obr./s\n\
         film720 1280×720: bitová zhoda ✓ (ukážka) · 1 vlákno {:.1} obr./s · 4 vlákna {hevc720:.1} obr./s\n",
        krivka[12].1,
        tmax - 2.0,
        hevc / 3.0,
        hevc720 / 3.0
    );
    for r in ["320×240", "640×480", "1280×720", "1920×1080"] {
        let _ = writeln!(t, "H.264 {r}: 8/8 snímok presne, 42 ms");
    }
    t += "zvuk HDMI: podtečení 0 · nameraný takt 48000 Hz (ukážka)\n\
          monitor card0-HDMI-A-1: ukážka · jadro nastavilo 1920x1080 · EDID 256 B\nKRIVKA TEPLOTY\nčas teplota\n";
    for (s, v) in krivka {
        let _ = writeln!(t, "    {}:{:02}    {v:.1} °C   100 %   1400 /   600 MHz", s / 60, s % 60);
    }
    t
}

/// Dohľad servera za tri dni po minútach.
fn dohlad(m: &Path, po: &str) -> io::Result<()> {
    let mut r = Nahoda(3);
    let mut tep = 43.0;
    fs::create_dir_all(m.join("_server"))?;
    for den in 28..=30u32 {
        let mut t = String::from("# dohľad servera\n");
        for i in 0..1440u32 {
            let hm = format!("{:02}:{:02}", i / 60, i % 60);
            if den == 30 && hm.as_str() > po {
                break;
            }
            // štyrikrát denne sa sťahujú nové verzie
            let spicka = [240, 640, 880, 1240].iter().any(|s| (*s..s + 4).contains(&i));
            let cpu: f64 = 2.0 + r.dalsia() * 3.4 + if spicka { 12.0 + r.dalsia() * 10.0 } else { 0.0 };
            tep += (42.5 + cpu * 0.22 - tep) * 0.1 + (r.dalsia() - 0.5) * 0.3;
            let siet = 100.0 + r.dalsia() * 60.0 + if spicka { 900.0 + r.dalsia() * 500.0 } else { 0.0 };
            let v = if spicka { 9000 } else { 60 };
            let _ = writeln!(
                t,
                "{hm} interval_s=60 cpu={cpu:.1} iowait=0.6 v_stahovanie={v} v_prenos=82 v_kratke_spojenia=55 v_dennik=31 v_pocasie=16 \
                 v_hladanie=15 v_dohlad_spojeni=7 v_ine=5 siet_prijate_kb={siet:.0} siet_odoslane_kb=20 karta_zapis_kb=27 \
                 teplota={:.1} pamat_volna_mb={}",
                tep.min(47.0),
                1430 + (r.dalsia() * 90.0) as u32
            );
        }
        fs::write(m.join(format!("_server/2026-12-{den}.txt")), t)?;
    }
    Ok(())
}
