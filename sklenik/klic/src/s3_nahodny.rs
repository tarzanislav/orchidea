//! **H172 – Náhodný výber v KLÍČi** (vlastník 9. 12. 2026, body 3e, 3g): zásobník kandidátov podľa filtra
//! (`lyra_s3::ZberKandidatov` – id a súhrny titulov, RAM 30 min), odpoveď po prvej strane prvej kombinácie, ďalšie
//! strany na pozadí (H181: menšie strany, len keď vlákno S3 nemá iný príkaz, nehrá žiadny film, krabička nie je
//! teplá a ovládač aj relácia mlčia [`POKOJ_ZBERU`] – chladný systém) a **pamäť videných návrhov**
//! na karte: titul, ktorý sa už navrhol, sa **7 dní** neponúkne znova (keď nevidených nie je dosť, prídu najdávnejšie
//! videné). Táto časť je čistá (bez siete a karty) – vlákno ju volá z `s3.rs`.
//!
//! Zápis na karte (slot `nahodne-videne` v pamäti S3, dva sloty s CRC): riadok na titul `id<TAB>sekundy od 1970`,
//! najviac [`NAJVIAC_VIDENYCH`] najnovších; staršie ako okno sa pri zápise vynechajú. Len id položiek servera – žiadne
//! názvy titulov.

use std::collections::HashMap;
use std::time::Duration;

/// Okno pamäte videných návrhov (bod 3g – navrhnuté 7 dní).
pub const OKNO_VIDENYCH: Duration = Duration::from_secs(7 * 24 * 3600);
/// Najviac zapamätaných videných titulov.
pub const NAJVIAC_VIDENYCH: usize = 2000;
/// Zásobník kandidátov platí v RAM.
pub const PLATNOST_ZASOBNIKA: Duration = Duration::from_secs(30 * 60);
/// Najviac zásobníkov (filtrov) v RAM naraz.
pub const NAJVIAC_ZASOBNIKOV: usize = 4;
/// Pamäť videných sa na kartu zapíše najviac raz za minútu (karta – menej zápisov).
pub const ZAPIS_VIDENYCH_PO: Duration = Duration::from_secs(60);
/// Slot pamäte videných v `ORCHIDEA/PAMAT/S3/`.
pub const SLOT_VIDENYCH: &str = "nahodne-videne";
/// Najväčší zápis pamäte videných (2000 × ~60 B).
pub const NAJVIAC_BAJTOV_VIDENYCH: usize = 256 * 1024;
/// Najviac krokov zberu pred prvou odpoveďou (kombinácie s prázdnou prvou stranou, opakované chyby).
pub const NAJVIAC_KROKOV_PRED_ODPOVEDOU: usize = 16;
/// Po dočasnej chybe servera (bez `Retry-After`) sa zber na pozadí odloží.
pub const ODKLAD_ZBERU: Duration = Duration::from_secs(5);
/// **Nález H181 d3:** najdlhší odklad zberu po chybách siete za sebou ([`odklad_po_chybe`]).
pub const NAJDLHSI_ODKLAD_ZBERU: Duration = Duration::from_secs(5 * 60);
/// **H181 d3:** toľko chýb za sebou s odkladom [`ODKLAD_ZBERU`], potom sa odklad zdvojuje.
pub const CHYB_BEZ_ZDVOJENIA: u32 = 3;
/// **Nález H181 D1:** zber na pozadí len po tomto pokoji – od posledného príkazu relácie aj klávesu ovládača (strana
/// sa nedá prerušiť; kým vlastník vyberá kartu alebo filtre, vlákno S3 je voľné). **H190 D6:** 5 s – pri čítaní
/// kariet a klikaní zber zriedka zasiahne.
pub const POKOJ_ZBERU: Duration = Duration::from_secs(5);
/// **H181 D1:** strana zberu na pozadí (titulov) – menšia ako strana na odpoveď (200), kratšia požiadavka.
pub const STRANA_NA_POZADI: u32 = 100;
/// **H181 D1:** teplá krabička – zber na pozadí čaká, teplota sa pozrie znova po tomto čase.
pub const TEPLO_ZNOVA: Duration = Duration::from_secs(60);

/// **H181 d3:** odklad zberu po `n`-tej chybe za sebou (od 1): 3× [`ODKLAD_ZBERU`], potom zdvojovanie
/// (10, 20, 40 … s) do [`NAJDLHSI_ODKLAD_ZBERU`].
pub fn odklad_po_chybe(n: u32) -> Duration {
    let navyse = n.saturating_sub(CHYB_BEZ_ZDVOJENIA).min(16);
    ODKLAD_ZBERU.saturating_mul(1 << navyse).min(NAJDLHSI_ODKLAD_ZBERU)
}

/// Pamäť videných návrhov: id titulu → kedy bol naposledy navrhnutý (sekundy od 1970).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PamatVidenych {
    mapa: HashMap<String, u64>,
}

impl PamatVidenych {
    /// Zo zápisu na karte; poškodené riadky sa vynechajú.
    pub fn z_textu(t: &str) -> PamatVidenych {
        let mut mapa = HashMap::new();
        for r in t.lines() {
            if let Some((id, cas)) = r.split_once('\t')
                && !id.is_empty()
                && !id.chars().any(char::is_control)
                && let Ok(cas) = cas.trim().parse::<u64>()
            {
                let x = mapa.entry(id.to_string()).or_insert(cas);
                *x = (*x).max(cas);
            }
        }
        PamatVidenych { mapa }
    }

    /// Zápis na kartu: len záznamy v okne (vzhľadom na `teraz`), najviac [`NAJVIAC_VIDENYCH`] najnovších, zoradené.
    pub fn na_text(&self, teraz: u64) -> String {
        let okno = OKNO_VIDENYCH.as_secs();
        let mut v: Vec<(&String, &u64)> = self
            .mapa
            .iter()
            .filter(|(_, c)| teraz.saturating_sub(**c) < okno && **c <= teraz + okno)
            .collect();
        v.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        v.truncate(NAJVIAC_VIDENYCH);
        v.iter().map(|(id, c)| format!("{id}\t{c}\n")).collect()
    }

    /// Pred koľkými sekundami bol titul navrhnutý (`None` = nikdy alebo čas v budúcnosti – hodiny pred SNTP).
    pub fn vek(&self, id: &str, teraz: u64) -> Option<u64> {
        self.mapa.get(id).and_then(|c| teraz.checked_sub(*c))
    }

    /// Titul(y) navrhnuté teraz; pamäť sa udrží pod [`NAJVIAC_VIDENYCH`] (preč najstaršie).
    pub fn zapamataj<'a>(&mut self, ids: impl IntoIterator<Item = &'a str>, teraz: u64) {
        for id in ids {
            self.mapa.insert(id.to_string(), teraz);
        }
        if self.mapa.len() > NAJVIAC_VIDENYCH {
            let mut v: Vec<(String, u64)> = self.mapa.drain().collect();
            v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            v.truncate(NAJVIAC_VIDENYCH);
            self.mapa = v.into_iter().collect();
        }
    }

    #[cfg(test)]
    pub fn dlzka(&self) -> usize {
        self.mapa.len()
    }
}

// ------------------------------------------------------------------ H172b: šablóny filtrov (Moje filtre)

/// **H172b:** slot šablón filtrov v nastaveniach S3 na karte (`ORCHIDEA/NASTAVENIA/S3/`, dva sloty s CRC) – prežije
/// vypnutie. Riadok na šablónu: `konto<TAB>meno<TAB>filtre` (filtre ako nastavenie v2, meno s `%XX` pre `%`,
/// tabulátor a koniec riadku). Konto = odtlačok adresy servera a id používateľa ([`konto_sablon`]) – iné konto
/// má iné šablóny, mená sa nikam inam nedostanú.
pub const SLOT_SABLON: &str = "SABLONY";
/// Najväčší zápis šablón (všetky kontá).
pub const NAJVIAC_BAJTOV_SABLON: usize = 64 * 1024;

/// **H172b:** konto šablón – odtlačok FNV-1a (64 b) adresy servera a id používateľa (`GET /me`), 16 číslic.
/// Na karte nie je ani adresa, ani id.
pub fn konto_sablon(adresa: &str, id_pouzivatela: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in adresa.trim_end_matches('/').bytes().chain(*b"\n").chain(id_pouzivatela.bytes()) {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn zakoduj_meno(m: &str) -> String {
    let mut v = String::new();
    for c in m.chars() {
        match c {
            '%' | '\t' | '\n' | '\r' => v.push_str(&format!("%{:02X}", c as u32)),
            c if c.is_control() => {}
            c => v.push(c),
        }
    }
    v
}

fn odkoduj_meno(m: &str) -> Option<String> {
    let mut v = String::new();
    let mut it = m.chars();
    while let Some(c) = it.next() {
        if c == '%' {
            let h: String = it.by_ref().take(2).collect();
            v.push(char::from(u8::from_str_radix(&h, 16).ok()?));
        } else {
            v.push(c);
        }
    }
    Some(v)
}

/// **H172b:** šablóny konta `konto` zo zápisu na karte (meno, filtre v2) v poradí zápisu; poškodené riadky,
/// prázdne mená a opakované mená sa vynechajú, najviac [`orchidea_tv::s3::NAJVIAC_SABLON`].
pub fn sablony_z_textu(t: &str, konto: &str) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = Vec::new();
    for r in t.lines() {
        let mut casti = r.splitn(3, '\t');
        let (Some(k), Some(m), Some(f)) = (casti.next(), casti.next(), casti.next()) else { continue };
        let Some(m) = odkoduj_meno(m) else { continue };
        let m = m.trim().to_string();
        if k != konto || m.is_empty() || v.iter().any(|x| x.0 == m) {
            continue;
        }
        v.push((m, f.trim().to_string()));
        if v.len() >= orchidea_tv::s3::NAJVIAC_SABLON {
            break;
        }
    }
    v
}

/// **H172b:** nový zápis na kartu – šablóny konta `konto` nahradia jeho staré, šablóny iných kont ostanú.
pub fn sablony_na_text(stary: &str, konto: &str, nove: &[(String, String)]) -> String {
    let mut v = String::new();
    for r in stary.lines() {
        if r.split('\t').next().is_some_and(|k| k != konto) && r.split('\t').count() >= 3 {
            v.push_str(r);
            v.push('\n');
        }
    }
    for (m, f) in nove.iter().take(orchidea_tv::s3::NAJVIAC_SABLON) {
        let f: String = f.chars().filter(|c| !c.is_control()).collect();
        v.push_str(&format!("{konto}\t{}\t{f}\n", zakoduj_meno(m.trim())));
    }
    v
}

/// Riadok záznamu o filtri – len počty (žiadne mená žánrov ani titulov).
pub fn popis_filtra(f: &orchidea_tv::s3::FiltreNahodneho) -> String {
    use orchidea_tv::s3::DruhNahodneho;
    let druh = match f.druh {
        DruhNahodneho::Vsetko => "vsetko",
        DruhNahodneho::Film => "film",
        DruhNahodneho::Serial => "serial",
    };
    format!(
        "druh={druh} žánrov={} krajín={} zvuk={} titulky={} počet={}",
        f.zanre.len(),
        f.krajiny.len(),
        f.jazyky_zvuku.len(),
        f.jazyky_titulkov.len(),
        f.pocet
    )
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn h172b_sablony_na_karte_podla_konta() {
        let a = konto_sablon("http://10.0.0.5:8096/", "u1");
        assert_eq!(a, konto_sablon("http://10.0.0.5:8096", "u1"), "lomka na konci nemení konto");
        let b = konto_sablon("http://10.0.0.5:8096", "u2");
        assert_ne!(a, b);
        assert_eq!(a.len(), 16);
        assert!(!a.contains("10.0.0.5") && !a.contains("u1"));
        let mine = vec![
            ("Kórejské thrillery".to_string(), "v2;d=film;g=Thriller;zv=ko;n=10".to_string()),
            ("Tab\tа % nový\nriadok".to_string(), "v2;n=5".to_string()),
        ];
        let t = sablony_na_text("", &a, &mine);
        let t = sablony_na_text(&t, &b, &[("Iné konto".into(), "v2;n=3".into())]);
        assert_eq!(t.lines().count(), 3);
        assert_eq!(sablony_z_textu(&t, &a), mine, "tam a späť (aj tabulátor, %, koniec riadku)");
        assert_eq!(sablony_z_textu(&t, &b), [("Iné konto".to_string(), "v2;n=3".to_string())]);
        // nové šablóny konta a nahradia staré, konto b ostane
        let t2 = sablony_na_text(&t, &a, &mine[..1]);
        assert_eq!(sablony_z_textu(&t2, &a).len(), 1);
        assert_eq!(sablony_z_textu(&t2, &b).len(), 1);
        // poškodené riadky, prázdne a opakované mená preč
        let zle = format!("{a}\tbez filtra\n{a}\t \tv2\n{a}\tX\tv2;n=1\n{a}\tX\tv2;n=2\n{a}\t%ZZ\tv2\n");
        assert_eq!(sablony_z_textu(&zle, &a), [("X".to_string(), "v2;n=1".to_string())]);
    }

    #[test]
    fn h181_odklad_po_chybach_siete_rastie() {
        let s: Vec<u64> = (1..=10).map(|n| odklad_po_chybe(n).as_secs()).collect();
        assert_eq!(s, [5, 5, 5, 10, 20, 40, 80, 160, 300, 300]);
        assert_eq!(odklad_po_chybe(0), ODKLAD_ZBERU);
        assert_eq!(odklad_po_chybe(u32::MAX), NAJDLHSI_ODKLAD_ZBERU);
    }

    #[test]
    fn pamat_videnych_okno_strop_a_zapis() {
        let teraz = 1_800_000_000;
        let mut p = PamatVidenych::default();
        p.zapamataj(["a", "b"], teraz - 3600);
        p.zapamataj(["c"], teraz - 8 * 86_400);
        assert_eq!(p.vek("a", teraz), Some(3600));
        assert_eq!(p.vek("x", teraz), None);
        assert_eq!(p.vek("a", teraz - 7200), None, "čas pred zápisom (hodiny pred SNTP) = nikdy");
        let t = p.na_text(teraz);
        assert_eq!(t, format!("a\t{0}\nb\t{0}\n", teraz - 3600), "staršie ako 7 dní sa nezapíšu");
        let q = PamatVidenych::z_textu(&format!("{t}zlý riadok\nd\tx\n\tc\n"));
        assert_eq!(q.dlzka(), 2);
        assert_eq!(q.vek("b", teraz), Some(3600));
        // strop: najstaršie preč
        let mut p = PamatVidenych::default();
        let ids: Vec<String> = (0..NAJVIAC_VIDENYCH + 5).map(|i| format!("t{i}")).collect();
        for (i, id) in ids.iter().enumerate() {
            p.zapamataj([id.as_str()], teraz - (ids.len() - i) as u64);
        }
        assert_eq!(p.dlzka(), NAJVIAC_VIDENYCH);
        assert_eq!(p.vek("t0", teraz), None);
        assert!(p.vek(&ids[ids.len() - 1], teraz).is_some());
    }

    #[test]
    fn popis_filtra_len_pocty() {
        let f = orchidea_tv::s3::FiltreNahodneho::z_nastavenia("v2;d=film;g=Horor,Thriller;zv=cs;n=12");
        let t = popis_filtra(&f);
        assert_eq!(t, "druh=film žánrov=2 krajín=0 zvuk=1 titulky=0 počet=12");
        assert!(!t.contains("Horor"));
    }
}
