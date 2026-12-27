//! **H99 – knižnica servera S3 z pamäte** (vlastník: okamžitá odozva): prvá strana knižnice Filmy a Seriály pre
//! každé zoradenie a filtre (kľúč = cesta žiadosti `GET /items` bez kurzora – iný filter = iná položka) v RAM
//! procesu TV a na karte v `ORCHIDEA/PAMAT/S3/` (slot `kniznice`, dva sloty s CRC-32 ako domov H71). Najviac
//! [`NAJVIAC_STRAN`] strán, najdlhšie nepoužitá ide preč (LRU). Relácia ukáže stranu z pamäte **pred prvým
//! kreslením** a vlákno ju na pozadí overí so serverom (`s3.rs`).
//!
//! Na karte len obsah strany v tvare servera: adresy obrázkov **bez podpisu** ([`crate::s3::odkaz_na_ulozenie`]),
//! bez tokenov a adresy servera; kľúč je relatívna cesta žiadosti (druh, zoradenie, filtre).

use std::io;
use std::time::{Duration, Instant};

use crate::s3::{MiestoS3, ZdrojDomova};

/// Značka zápisu (verzia) – iná značka = riadok sa nepoužije.
const ZNACKA: &str = "s3-kniznica-1";
/// Slot pamäte knižníc na karte (vedľa `domov`).
const SLOT: &str = "kniznice";
/// Najviac bajtov slotu (4 strany po 60 súhrnoch s popisom deja ≈ 4 × 50 kB).
const NAJVIAC_BAJTOV: usize = 1 << 20;
/// Najviac strán v pamäti (napr. Filmy a Seriály, každé s dvoma filtrami).
pub const NAJVIAC_STRAN: usize = 4;
/// Id jediného bloku v zápise strany (strana sa ukladá v tvare domova – poradie položiek je poradie bloku).
const BLOK: &str = "kniznica";

/// Kľúč pamäte pre filter: len prvá strana Filmov alebo Seriálov (bez hľadania, osoby a kurzora) – cesta žiadosti
/// `GET /items` (ustálené poradie parametrov); inak `None` (taká strana sa do pamäte nedáva).
pub fn kluc(f: &lyra_s3::FilterPoloziek) -> Option<String> {
    let druh = f.druh.as_deref()?;
    if f.kurzor.is_some() || f.hladaj.is_some() || f.osoba.is_some() || !matches!(druh, "movie" | "series") {
        return None;
    }
    // H121: krajinu pôvodu filtruje krabička (v ceste žiadosti nie je) – iná krajina = iná položka pamäte
    let cesta = lyra_s3::ziadosti::polozky(f).cesta;
    Some(match &f.krajina {
        Some(k) => format!("{cesta}#krajina={}", k.trim().to_lowercase()),
        None => cesta,
    })
}

/// Záložka filtra do denníka (`Filmy`, `Seriály`).
pub fn zalozka(f: &lyra_s3::FilterPoloziek) -> &'static str {
    match f.druh.as_deref() {
        Some("series") => "Seriály",
        _ => "Filmy",
    }
}

/// Strana v tvare domova (jeden blok s položkami v poradí strany) – [`lyra_s3::typy::domov_na_ulozenie`] ju zapíše
/// bez podpisov adries a [`lyra_s3::typy::rozober_domov`] rozloží späť.
fn ako_domov(s: &lyra_s3::StranaPoloziek) -> lyra_s3::Domov {
    lyra_s3::Domov {
        bloky: vec![lyra_s3::typy::Blok {
            id: BLOK.into(),
            druh: lyra_s3::typy::DruhBloku::Riadok,
            nazov: None,
            polozky: s.polozky.iter().map(|p| p.id.clone()).collect(),
            text: None,
            surovy: orchidea_media::json::Json::Null,
        }],
        polozky: s.polozky.iter().map(|p| (p.id.clone(), p.clone())).collect(),
        ..Default::default()
    }
}

/// Odtlačok obsahu strany (položky bez podpisov adries; kurzor nie) – rovnaký obsah s novými podpismi = ten istý.
pub fn obsah(s: &lyra_s3::StranaPoloziek) -> u64 {
    let j = lyra_s3::typy::domov_na_ulozenie(&ako_domov(s), &crate::s3::odkaz_na_ulozenie);
    crate::s3::odtlacok_bajtov(j.zapis().as_bytes())
}

/// Riadok zápisu strany: JSON so značkou, kľúčom, kurzorom a časom uloženia (sekundy UNIX – vek po reštarte);
/// a odtlačok obsahu ([`obsah`]).
pub(crate) fn na_ulozenie(kluc: &str, s: &lyra_s3::StranaPoloziek, cas_s: u64) -> (String, u64) {
    use orchidea_media::json::Json;
    let mut j = lyra_s3::typy::domov_na_ulozenie(&ako_domov(s), &crate::s3::odkaz_na_ulozenie);
    let h = crate::s3::odtlacok_bajtov(j.zapis().as_bytes());
    if let Json::Objekt(o) = &mut j {
        let kurzor = s.dalsi_kurzor.as_deref().map_or(Json::Null, Json::from);
        o.splice(
            0..0,
            [
                ("orchidea".to_string(), Json::from(ZNACKA)),
                ("kluc".into(), kluc.into()),
                ("next_cursor".into(), kurzor),
                ("cas".into(), cas_s.into()),
            ],
        );
    }
    (j.zapis(), h)
}

/// Strana z riadku zápisu: (kľúč, strana, odtlačok obsahu, čas uloženia v sekundách UNIX); iná značka alebo
/// poškodený riadok → `None`.
pub(crate) fn z_ulozenia(r: &[u8]) -> Option<(String, lyra_s3::StranaPoloziek, u64, u64)> {
    if !r.starts_with(format!("{{\"orchidea\":\"{ZNACKA}\"").as_bytes()) {
        return None;
    }
    let j = orchidea_media::json::rozober(r).ok()?;
    let kluc = j.kluc("kluc")?.text()?;
    let kurzor = j.kluc("next_cursor").and_then(|k| k.text());
    let cas = j.kluc("cas").and_then(|c| c.cele()).unwrap_or(0);
    let d = lyra_s3::typy::rozober_domov(r).ok()?;
    let b = d.bloky.iter().find(|b| b.id == BLOK)?;
    let polozky = b.polozky.iter().filter_map(|id| d.polozky.get(id).cloned()).collect();
    let s = lyra_s3::StranaPoloziek { polozky, dalsi_kurzor: kurzor };
    let h = obsah(&s);
    Some((kluc, s, h, cas))
}

/// Kľúč zápisu súhrnov verejných zoznamov (H268) – iný ako kľúč strany knižnice, nikdy sa nezamení.
const KLUC_VEREJNYCH: &str = "#verejne-zoznamy";

/// **H268:** súhrny titulov verejných zoznamov na kartu – ten istý tvar ako strana knižnice (adresy obrázkov bez
/// podpisu, bez tokenov). Vráti riadok a odtlačok obsahu ([`obsah`]).
pub(crate) fn suhrny_na_ulozenie(polozky: &[lyra_s3::typy::SuhrnPolozky]) -> (String, u64) {
    let s = lyra_s3::StranaPoloziek { polozky: polozky.to_vec(), dalsi_kurzor: None };
    na_ulozenie(KLUC_VEREJNYCH, &s, teraz_s())
}

/// **H268:** súhrny z karty a odtlačok ich obsahu; iný kľúč, iná značka či poškodený zápis → `None`.
pub(crate) fn suhrny_z_ulozenia(b: &[u8]) -> Option<(Vec<lyra_s3::typy::SuhrnPolozky>, u64)> {
    let r = b.split(|&c| c == b'\n').find(|r| !r.is_empty())?;
    let (kluc, s, h, _) = z_ulozenia(r)?;
    (kluc == KLUC_VEREJNYCH).then_some((s.polozky, h))
}

/// Sekundy UNIX z hodín systému (0 = neznáme).
fn teraz_s() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Strana knižnice v pamäti.
#[derive(Clone)]
pub struct StranaVPamati {
    /// kľúč ([`kluc`])
    pub kluc: String,
    pub strana: lyra_s3::StranaPoloziek,
    /// odtlačok obsahu ([`obsah`])
    pub obsah: u64,
    /// kedy prišla zo servera (z karty: odhad podľa času uloženia)
    pub od: Instant,
    pub zdroj: ZdrojDomova,
}

impl std::fmt::Debug for StranaVPamati {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "StranaVPamati(položiek {}, {}, vek {:?})",
            self.strana.polozky.len(),
            self.zdroj.text(),
            self.od.elapsed()
        )
    }
}

#[derive(Default)]
struct Vnutro {
    /// strany – posledná použitá na konci
    strany: Vec<StranaVPamati>,
    /// karta už prečítaná (raz za beh procesu; po zabudnutí znova nie – karta je zmazaná)
    karta_citana: bool,
    /// odtlačky obsahu strán na karte (kľúč, obsah) – zapisuje sa len pri zmene
    na_karte: Vec<(String, u64)>,
    /// Moje zoznamy (len RAM)
    zoznamy: PamatZoznamov,
}

/// **H99:** pamäť strán knižnice – spoločná pre vlákno S3 (zapisuje po odpovedi servera, číta kartu) a reláciu
/// (číta pri otvorení Filmov či Seriálov **bez čakania na vlákno**). Len RAM procesu `klic --tv`. Aj Moje zoznamy
/// relácie ([`PamatKniznicS3::zoznamy`]) – ďalšie otvorenie S3 ich ukáže hneď.
#[derive(Clone, Default)]
pub struct PamatKniznicS3(std::sync::Arc<std::sync::Mutex<Vnutro>>);

impl std::fmt::Debug for PamatKniznicS3 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PamatKniznicS3(strán {})", self.vnutro().strany.len())
    }
}

impl PamatKniznicS3 {
    fn vnutro(&self) -> std::sync::MutexGuard<'_, Vnutro> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Strana pre kľúč (kópia) – zároveň posledná použitá.
    pub fn najdi(&self, kluc: &str) -> Option<StranaVPamati> {
        let mut v = self.vnutro();
        let i = v.strany.iter().position(|s| s.kluc == kluc)?;
        let s = v.strany.remove(i);
        v.strany.push(s.clone());
        Some(s)
    }

    /// **H216:** položky všetkých strán v pamäti (kópia) – katalóg šetriča Filmy (bez siete).
    pub fn polozky(&self) -> Vec<lyra_s3::typy::SuhrnPolozky> {
        self.vnutro().strany.iter().flat_map(|s| s.strana.polozky.iter().cloned()).collect()
    }

    /// Počet strán (skúšky).
    #[cfg(test)]
    pub fn pocet(&self) -> usize {
        self.vnutro().strany.len()
    }

    /// Strana zo servera do pamäte (nahradí starú s tým istým kľúčom; najstaršia nad [`NAJVIAC_STRAN`] preč).
    /// Vráti, či sa obsah zmenil oproti pamäti.
    pub fn vloz(&self, kluc: String, strana: lyra_s3::StranaPoloziek) -> bool {
        let h = obsah(&strana);
        let mut v = self.vnutro();
        let stara = v.strany.iter().position(|s| s.kluc == kluc).map(|i| v.strany.remove(i));
        let zmena = stara.is_none_or(|s| s.obsah != h || s.strana.dalsi_kurzor != strana.dalsi_kurzor);
        v.strany.push(StranaVPamati {
            kluc,
            strana,
            obsah: h,
            od: Instant::now(),
            zdroj: ZdrojDomova::Server,
        });
        while v.strany.len() > NAJVIAC_STRAN {
            v.strany.remove(0);
        }
        zmena
    }

    /// **H190 D1:** stav Obľúbených titulu `id` potvrdený serverom – v stranách knižníc aj v tituloch zoznamov
    /// (otvorenie Filmov z pamäte ukáže nový stav).
    pub fn nastav_oblubene(&self, id: &str, oblubene: bool) {
        let mut v = self.vnutro();
        for s in &mut v.strany {
            let mut zmena = false;
            for p in s.strana.polozky.iter_mut().filter(|p| p.id == id && p.pouzivatel.oblubene != oblubene) {
                p.pouzivatel.oblubene = oblubene;
                zmena = true;
            }
            if zmena {
                s.obsah = obsah(&s.strana);
            }
        }
        for (_, _, s) in &mut v.zoznamy.tituly {
            for p in s.polozky.iter_mut().filter(|p| p.id == id) {
                p.pouzivatel.oblubene = oblubene;
            }
        }
    }

    /// Zabudne všetko v RAM (odhlásenie, iný server) aj Moje zoznamy; karta sa potom už nečíta (zmaže ju
    /// [`zmaz_z_karty`]).
    pub fn zabudni(&self) {
        let mut v = self.vnutro();
        v.strany.clear();
        v.na_karte.clear();
        v.karta_citana = true;
        v.zoznamy = PamatZoznamov::default();
    }

    /// Moje zoznamy, kým platia ([`PLATNOST`]) – kópia a vek.
    pub fn zoznamy(&self) -> Option<(Duration, Vec<orchidea_tv::s3::ZoznamTitulov>)> {
        self.vnutro().zoznamy.zoznamy().map(|(vek, z)| (vek, z.to_vec()))
    }

    pub fn uloz_zoznamy(&self, z: Vec<orchidea_tv::s3::ZoznamTitulov>) {
        self.vnutro().zoznamy.uloz_zoznamy(z);
    }

    /// Zabudne Moje zoznamy (chyba služby – ďalšie otvorenie sa pýta znova).
    pub fn zabudni_zoznamy(&self) {
        self.vnutro().zoznamy.zabudni_zoznamy();
    }

    /// **H194:** zabudne tituly všetkých zoznamov (zmena Obľúbených či Chcem vidieť – ďalšie otvorenie zo servera).
    pub fn zabudni_tituly(&self) {
        self.vnutro().zoznamy.tituly.clear();
    }

    /// **H392:** zabudne tituly verejných zoznamov (`verejny:…`) – prišiel nový výsledok párovania; ďalšie otvorenie
    /// zoznamu ich vypýta od vlákna (Moje zoznamy ostanú).
    pub fn zabudni_tituly_verejnych(&self) {
        let p = orchidea_tv::s3::tematicke::PREDPONA_ID;
        self.vnutro().zoznamy.tituly.retain(|t| !t.0.starts_with(p));
    }

    /// Tituly zoznamu `id`, kým platia – kópia a vek.
    pub fn tituly(&self, id: &str) -> Option<(Duration, lyra_s3::StranaPoloziek)> {
        self.vnutro().zoznamy.tituly(id).map(|(vek, s)| (vek, s.clone()))
    }

    pub fn uloz_tituly(&self, id: &str, s: lyra_s3::StranaPoloziek) {
        self.vnutro().zoznamy.uloz_tituly(id, s);
    }

    /// Karta → RAM, raz za beh procesu (predohrev, prvý stav alebo prvá strana knižnice): strany, ktoré RAM ešte
    /// nemá. Vráti riadok do denníka (`None` = karta už čítaná alebo prázdna).
    pub fn nacitaj_z_karty(&self, m: &impl MiestoS3) -> Option<String> {
        if self.vnutro().karta_citana {
            return None;
        }
        let t = Instant::now();
        let b =
            m.otvor_pamat().and_then(|o| crate::s3::citaj_slot_najviac(o.priecinok(), SLOT, NAJVIAC_BAJTOV));
        let mut v = self.vnutro();
        if v.karta_citana {
            return None;
        }
        v.karta_citana = true;
        let b = match b {
            Ok(Some(b)) => b,
            Ok(None) => return None,
            Err(e) => return Some(format!("S3: knižnica – pamäť z karty nie ({:?})", e.kind())),
        };
        let (teraz, mut zle) = (teraz_s(), 0);
        // poradie zápisu je poradie LRU (najstaršia prvá); strany z karty pred tie, čo už prišli zo servera
        let mut z_karty = Vec::new();
        for r in b.split(|&c| c == b'\n').filter(|r| !r.is_empty()) {
            let Some((kluc, strana, h, cas)) = z_ulozenia(r) else {
                zle += 1;
                continue;
            };
            v.na_karte.push((kluc.clone(), h));
            if v.strany.iter().any(|s| s.kluc == kluc) {
                continue;
            }
            let vek = Duration::from_secs(if cas > 0 && teraz >= cas { teraz - cas } else { 0 });
            let od = Instant::now().checked_sub(vek).unwrap_or_else(Instant::now);
            z_karty.push(StranaVPamati { kluc, strana, obsah: h, od, zdroj: ZdrojDomova::Karta });
        }
        let n = z_karty.len();
        v.strany.splice(0..0, z_karty);
        while v.strany.len() > NAJVIAC_STRAN {
            v.strany.remove(0);
        }
        Some(format!(
            "S3: knižnica – pamäť z karty do RAM (strán {n}{}) za {} ms",
            if zle > 0 { format!(", poškodených {zle}") } else { String::new() },
            t.elapsed().as_millis()
        ))
    }

    /// RAM → karta, len keď sa obsah strán (alebo ich zoznam) líši od karty. Vráti riadok do denníka (`None` = bez
    /// zmeny). Nezmestí sa → najstaršie strany sa na kartu nedajú.
    pub fn uloz_na_kartu(&self, m: &impl MiestoS3) -> Option<String> {
        let (riadky, odtlacky) = {
            let v = self.vnutro();
            let odtlacky: Vec<(String, u64)> = v.strany.iter().map(|s| (s.kluc.clone(), s.obsah)).collect();
            let mut a = odtlacky.clone();
            let mut b = v.na_karte.clone();
            a.sort();
            b.sort();
            if a == b {
                return None;
            }
            let cas = teraz_s();
            let riadky: Vec<String> =
                v.strany.iter().map(|s| na_ulozenie(&s.kluc, &s.strana, cas).0).collect();
            (riadky, odtlacky)
        };
        let t = Instant::now();
        // od najnovšej: čo sa zmestí (najstaršie ostanú len v RAM)
        let mut od = riadky.len();
        let mut dlzka = 0;
        while od > 0 && dlzka + riadky[od - 1].len() < NAJVIAC_BAJTOV {
            od -= 1;
            dlzka += riadky[od].len() + 1;
        }
        let text: String = riadky[od..].iter().map(|r| format!("{r}\n")).collect();
        let r = m.otvor_pamat().and_then(|o| {
            crate::s3::zapis_slot_najviac(o.priecinok(), SLOT, text.as_bytes(), NAJVIAC_BAJTOV)
        });
        Some(match r {
            Ok(_) => {
                self.vnutro().na_karte = odtlacky[od..].to_vec();
                format!(
                    "S3: knižnica – pamäť na kartu (strán {}, {} kB) za {} ms",
                    riadky.len() - od,
                    text.len() / 1024,
                    t.elapsed().as_millis()
                )
            }
            Err(e) => format!("S3: knižnica – pamäť na kartu nie ({:?})", e.kind()),
        })
    }
}

/// Zmaže pamäť knižníc z karty (odhlásenie, iný server).
pub fn zmaz_z_karty(m: &impl MiestoS3) -> io::Result<()> {
    let o = m.otvor_pamat()?;
    crate::s3::zmaz_slot_najviac(o.priecinok(), SLOT, NAJVIAC_BAJTOV)
}

/// Rovnaký obsah dvoch strán (položky bez podpisov adries obrázkov; kurzor nie) – relácia podľa toho rozhodne, či
/// knižnicu z pamäte po overení so serverom obnoví.
pub fn rovnaky_obsah(a: &lyra_s3::StranaPoloziek, b: &lyra_s3::StranaPoloziek) -> bool {
    a.polozky.len() == b.polozky.len() && obsah(a) == obsah(b)
}

// -------------------------------------------------------------------------------------------- Moje zoznamy

/// **H99:** Moje zoznamy v pamäti procesu (časť [`PamatKniznicS3`]) – zoznamy (karty obrazovky) a tituly zoznamov
/// (strana knižnice) s časom; platia [`PLATNOST`] – dovtedy náhľad ani OK nič nesťahuje. Len RAM (na kartu nie –
/// čítanie zo služby je lacné a vlákno ich má tiež 15 min).
#[derive(Default)]
struct PamatZoznamov {
    zoznamy: Option<(Instant, Vec<orchidea_tv::s3::ZoznamTitulov>)>,
    /// id zoznamu → (kedy, strana titulov)
    tituly: Vec<(String, Instant, lyra_s3::StranaPoloziek)>,
}

/// Ako dlho platia Moje zoznamy v pamäti (rovnako ako tituly zoznamu vo vlákne – 15 min).
pub const PLATNOST: Duration = Duration::from_secs(15 * 60);
/// Najviac zoznamov s titulmi v pamäti.
const NAJVIAC_TITULOV: usize = 8;

impl PamatZoznamov {
    /// Platné zoznamy a ich vek.
    fn zoznamy(&self) -> Option<(Duration, &[orchidea_tv::s3::ZoznamTitulov])> {
        let (od, z) = self.zoznamy.as_ref()?;
        (od.elapsed() < PLATNOST).then(|| (od.elapsed(), z.as_slice()))
    }

    fn uloz_zoznamy(&mut self, z: Vec<orchidea_tv::s3::ZoznamTitulov>) {
        self.zoznamy = Some((Instant::now(), z));
    }

    /// Zabudne zoznamy (chyba služby – ďalšie otvorenie sa pýta znova).
    fn zabudni_zoznamy(&mut self) {
        self.zoznamy = None;
    }

    /// Platné tituly zoznamu `id` a ich vek.
    fn tituly(&self, id: &str) -> Option<(Duration, &lyra_s3::StranaPoloziek)> {
        self.tituly.iter().find(|t| t.0 == id && t.1.elapsed() < PLATNOST).map(|t| (t.1.elapsed(), &t.2))
    }

    fn uloz_tituly(&mut self, id: &str, s: lyra_s3::StranaPoloziek) {
        self.tituly.retain(|t| t.0 != id);
        self.tituly.push((id.to_string(), Instant::now(), s));
        while self.tituly.len() > NAJVIAC_TITULOV {
            self.tituly.remove(0);
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn strana(pred: &str, podpis: &str, n: usize, kurzor: Option<&str>) -> lyra_s3::StranaPoloziek {
        let p: Vec<String> = (0..n)
            .map(|i| {
                format!(
                    r#"{{"id":"{pred}{i}","kind":"movie","title":"Film {i}","rating":7.5,
                    "images":{{"poster":"/api/v1/images/p{i}?uid=u1&exp=9&sig={podpis}"}},
                    "user_data":{{"progress":0.25}}}}"#
                )
            })
            .collect();
        let k = kurzor.map_or("null".to_string(), |k| format!("\"{k}\""));
        lyra_s3::typy::rozober_stranu(
            format!(r#"{{"items":[{}],"next_cursor":{k}}}"#, p.join(",")).as_bytes(),
        )
        .unwrap()
    }

    #[test]
    fn kluc_len_prva_strana_filmov_a_serialov() {
        let f = lyra_s3::FilterPoloziek {
            druh: Some("movie".into()),
            triedenie: Some("added".into()),
            poradie: Some("desc".into()),
            limit: Some(60),
            ..Default::default()
        };
        assert_eq!(kluc(&f).as_deref(), Some("/items?kind=movie&sort=added&order=desc&limit=60"));
        let g = lyra_s3::FilterPoloziek { zaner: Some("Drama".into()), ..f.clone() };
        assert_ne!(kluc(&g), kluc(&f), "iný filter = iná položka");
        // H121: krajinu filtruje krabička – v ceste žiadosti nie je, v kľúči pamäte áno
        let cz = lyra_s3::FilterPoloziek { krajina: Some("CZ".into()), ..f.clone() };
        assert_eq!(kluc(&cz).as_deref(), Some("/items?kind=movie&sort=added&order=desc&limit=60#krajina=cz"));
        assert_ne!(kluc(&cz), kluc(&lyra_s3::FilterPoloziek { krajina: Some("SK".into()), ..f.clone() }));
        assert_eq!(zalozka(&lyra_s3::FilterPoloziek { druh: Some("series".into()), ..f.clone() }), "Seriály");
        for zly in [
            lyra_s3::FilterPoloziek { kurzor: Some("c2".into()), ..f.clone() },
            lyra_s3::FilterPoloziek { hladaj: Some("x".into()), ..f.clone() },
            lyra_s3::FilterPoloziek { druh: None, ..f.clone() },
            lyra_s3::FilterPoloziek { druh: Some("episode".into()), ..f },
        ] {
            assert_eq!(kluc(&zly), None, "{zly:?}");
        }
    }

    #[test]
    fn zapis_strany_bez_podpisov_a_spat() {
        let s = strana("f", "TAJNY", 3, Some("c2"));
        let (r, h) = na_ulozenie("/items?kind=movie", &s, 1_800_000_000);
        assert!(
            !r.contains("TAJNY") && !r.contains("sig=") && !r.contains("uid=") && !r.contains('\n'),
            "{r}"
        );
        let (k, s2, h2, cas) = z_ulozenia(r.as_bytes()).expect("riadok");
        assert_eq!((k.as_str(), h2, cas), ("/items?kind=movie", h, 1_800_000_000));
        assert_eq!(s2.dalsi_kurzor.as_deref(), Some("c2"));
        let ids: Vec<&str> = s2.polozky.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["f0", "f1", "f2"], "poradie strany");
        assert_eq!(s2.polozky[1].hodnotenie, Some(7.5));
        assert_eq!(s2.polozky[1].pouzivatel.priebeh, Some(0.25));
        // nový podpis = ten istý obsah; iný titul = iný
        assert!(rovnaky_obsah(&s, &strana("f", "INY", 3, Some("c9"))));
        assert!(!rovnaky_obsah(&s, &strana("g", "TAJNY", 3, Some("c2"))));
        // iná značka, poškodený riadok
        assert!(z_ulozenia(r.replace(ZNACKA, "s3-kniznica-0").as_bytes()).is_none());
        assert!(z_ulozenia(&r.as_bytes()[..r.len() / 2]).is_none());
    }

    #[test]
    fn pamat_lru_a_karta() {
        let p = PamatKniznicS3::default();
        for i in 0..NAJVIAC_STRAN + 1 {
            assert!(p.vloz(format!("k{i}"), strana("f", "x", 2, None)));
        }
        assert_eq!(p.pocet(), NAJVIAC_STRAN);
        assert!(p.najdi("k0").is_none(), "najstaršia preč");
        assert!(p.najdi("k1").is_some());
        // k1 použitá – ďalšia nová vytlačí k2
        p.vloz("k9".into(), strana("f", "x", 2, None));
        assert!(p.najdi("k1").is_some() && p.najdi("k2").is_none());
        assert!(!p.vloz("k9".into(), strana("f", "iny-podpis", 2, None)), "rovnaký obsah");
        // karta: zápis len pri zmene, po reštarte (nová pamäť) z karty v tom istom poradí
        let d = std::env::temp_dir().join(format!("s3-h99-pamat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let m = crate::s3::Priecinok(d.clone());
        assert!(p.uloz_na_kartu(&m).is_some_and(|r| r.contains("strán 4")));
        assert!(p.uloz_na_kartu(&m).is_none(), "bez zmeny");
        let q = PamatKniznicS3::default();
        assert!(q.nacitaj_z_karty(&m).is_some_and(|r| r.contains("strán 4)")));
        assert!(q.nacitaj_z_karty(&m).is_none(), "raz za beh");
        let u = q.najdi("k9").expect("z karty");
        assert_eq!(u.zdroj, ZdrojDomova::Karta);
        assert!(u.od.elapsed() < Duration::from_secs(5));
        assert!(q.uloz_na_kartu(&m).is_none(), "z karty – nič nové");
        p.zabudni();
        assert_eq!(p.pocet(), 0);
        zmaz_z_karty(&m).unwrap();
        assert!(PamatKniznicS3::default().nacitaj_z_karty(&m).is_none());
        let _ = std::fs::remove_dir_all(d);
    }
}
