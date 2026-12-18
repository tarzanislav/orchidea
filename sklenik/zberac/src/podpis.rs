//! **H328 – podpis balíkov aktualizácie** (mapa rizík H326, bod 4). **Pripravené, vypnuté** – zapne sa vložením
//! verejného kľúča do [`VEREJNE_KLUCE`] a voľbou [`REZIM`] (rozhodnutie vlastníka: kde je súkromný kľúč).
//!
//! Odtlačky BLAKE3 sú v tom istom balíku ako súbory (`popis.txt`) – chránia pred poškodením, nie pred podvrhom:
//! kto vie nahrať súbor vydania na GitHub (ukradnutý účet, token CI) alebo podvrhnúť spojenie, vyrobí balík
//! s vlastnými odtlačkami. Podpis to uzatvára: **súkromný kľúč nie je v repozitári ani v balíku**, verejný kľúč
//! je zostavený do zberača.
//!
//! - **Čo sa podpisuje:** `SHA-256("ORCHIDEA balik aktualizacie v1\n" ‖ popis.txt)` – popis nesie druh, procesor,
//!   verziu, čas zostavenia a odtlačok BLAKE3 každého súboru, takže podpis popisu kryje celý balík. Predpona
//!   ([`OBLAST`]) bráni použitiu podpisu na iný účel.
//! - **Podpis:** ECDSA na krivke P-256 so SHA-256 (FIPS 186-5); overuje vlastný kód `orchidea_kryptografia::ec`.
//! - **Súbor `popis.podpis`** vedľa `popis.txt` (nie je v zozname súborov popisu – staršie zberače a krabičky si
//!   ho nevšímajú):
//!
//!   ```text
//!   # ORCHIDEA – podpis popisu balíka (H328)
//!   alg=ecdsa-p256-sha256
//!   podpis=<šestnástkovo: DER SEQUENCE { r, s } alebo r ‖ s (64 bajtov)>
//!   ```
//!
//! - **Kde sa overuje:** na **serveri zberača** hneď po stiahnutí vydania z GitHubu
//!   ([`crate::stahovanie`]), pred ponukou krabičkám aj zberaču na PC. Krabičky a PC berú balík len od servera
//!   kanálom šifrovaným kľúčom domácnosti, takže jedno miesto kryje podvrh zvonka. (Overenie aj v krabičke je
//!   ďalší krok – chráni pred podvrhom zvnútra domácej siete.)
//! - **Prechod:** [`Rezim::Hlasi`] podpis overí a výsledok len zapíše do denníka; [`Rezim::Vyzaduje`] nepodpísaný
//!   alebo zle podpísaný balík odmietne (ostane predošlý). Viac kľúčov naraz = výmena kľúča bez výpadku.

use orchidea_kryptografia::Odtlacok;
use orchidea_kryptografia::ec;
use orchidea_kryptografia::sha2::Sha256;

/// Súbor podpisu v priečinku balíka.
pub const SUBOR: &str = "popis.podpis";
/// Predpona podpisovanej správy (oddelenie oblasti použitia kľúča).
pub const OBLAST: &[u8] = b"ORCHIDEA balik aktualizacie v1\n";

/// Čo zberač robí s podpisom balíka.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // prepínač: „hlási“ a „vyžaduje“ zapne vlastník spolu s verejným kľúčom
pub enum Rezim {
    /// Podpis sa neoveruje (správanie pred H328).
    Vypnuty,
    /// Podpis sa overí a výsledok ide do denníka; balík sa prijme aj bez platného podpisu.
    Hlasi,
    /// Balík bez platného podpisu sa odmietne.
    Vyzaduje,
}

/// **Prepínač podpisu.** Bez kľúča v [`VEREJNE_KLUCE`] platí vždy [`Rezim::Vypnuty`].
pub const REZIM: Rezim = Rezim::Vypnuty;

/// Verejné kľúče vydavateľa: nekomprimovaný bod P-256 (`04 ‖ X ‖ Y`, 65 bajtov) šestnástkovo. Platí podpis
/// ktorýmkoľvek z nich. **Prázdne = podpis vypnutý.**
pub const VEREJNE_KLUCE: &[&str] = &[];

/// Platný režim pre dané kľúče (bez kľúča vypnutý).
pub fn rezim(rezim: Rezim, kluce: &[&str]) -> Rezim {
    if kluce.is_empty() { Rezim::Vypnuty } else { rezim }
}

fn z_hex(t: &str) -> Option<Vec<u8>> {
    let t = t.trim();
    if !t.len().is_multiple_of(2) || !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..t.len()).step_by(2).map(|i| u8::from_str_radix(&t[i..i + 2], 16).ok()).collect()
}

/// Odtlačok podpisovanej správy: SHA-256([`OBLAST`] ‖ `popis`).
pub fn odtlacok_spravy(popis: &[u8]) -> Vec<u8> {
    let mut m = Vec::with_capacity(OBLAST.len() + popis.len());
    m.extend_from_slice(OBLAST);
    m.extend_from_slice(popis);
    Sha256::z(&m)
}

/// Jedno celé číslo DER (`02 dĺžka hodnota`) na začiatku `d` → (hodnota bez úvodných núl, zvyšok). Len krátky
/// tvar dĺžky (číslo P-256 má najviac 33 bajtov) a len nezáporné číslo v najkratšom tvare (X.690, 8.3).
fn cislo_der(d: &[u8]) -> Option<(&[u8], &[u8])> {
    let (&znacka, d) = d.split_first()?;
    let (&dlzka, d) = d.split_first()?;
    let dlzka = usize::from(dlzka);
    if znacka != 0x02 || dlzka == 0 || dlzka > 33 || d.len() < dlzka {
        return None;
    }
    let (h, zvysok) = d.split_at(dlzka);
    if h[0] & 0x80 != 0 || (h.len() > 1 && h[0] == 0 && h[1] & 0x80 == 0) {
        return None;
    }
    let h = if h[0] == 0 && h.len() > 1 { &h[1..] } else { h };
    (h.len() <= 32).then_some((h, zvysok))
}

/// Podpis (r, s) z bajtov: DER `SEQUENCE { INTEGER r, INTEGER s }` (RFC 3279, 2.2.3 – tak ho vydá bežný nástroj),
/// alebo r ‖ s po 32 bajtoch.
pub fn rozloz(d: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    if d.len() == 64 {
        return Some((d[..32].to_vec(), d[32..].to_vec()));
    }
    let [0x30, dlzka, telo @ ..] = d else { return None };
    if usize::from(*dlzka) != telo.len() || *dlzka >= 0x80 {
        return None;
    }
    let (r, zvysok) = cislo_der(telo)?;
    let (s, zvysok) = cislo_der(zvysok)?;
    zvysok.is_empty().then(|| (r.to_vec(), s.to_vec()))
}

/// Podpis zo súboru `popis.podpis`.
pub fn z_textu(t: &str) -> Result<(Vec<u8>, Vec<u8>), String> {
    let mut alg = None;
    let mut podpis = None;
    for r in t.lines().map(str::trim).filter(|r| !r.is_empty() && !r.starts_with('#')) {
        match r.split_once('=') {
            Some(("alg", h)) => alg = Some(h.trim()),
            Some(("podpis", h)) => podpis = Some(h.trim()),
            _ => {}
        }
    }
    if alg != Some("ecdsa-p256-sha256") {
        return Err(format!("neznámy algoritmus podpisu ({})", alg.unwrap_or("chýba")));
    }
    let d = podpis.and_then(z_hex).ok_or("podpis chýba alebo nie je šestnástkový")?;
    rozloz(&d).ok_or_else(|| "podpis nemá tvar DER ani r‖s".to_string())
}

/// Súbor `popis.podpis` z bajtov podpisu (DER alebo r ‖ s) – pre nástroj vydania.
pub fn do_textu(podpis: &[u8]) -> String {
    let hex: String = podpis.iter().map(|b| format!("{b:02x}")).collect();
    format!("# ORCHIDEA – podpis popisu balíka (H328)\nalg=ecdsa-p256-sha256\npodpis={hex}\n")
}

/// Overí podpis `podpis` (text súboru `popis.podpis`) popisu `popis` niektorým z kľúčov `kluce`.
pub fn over(popis: &[u8], podpis: &str, kluce: &[&str]) -> Result<(), String> {
    let (r, s) = z_textu(podpis)?;
    let odtlacok = odtlacok_spravy(popis);
    let mut platny_kluc = false;
    for k in kluce {
        let Some(k) = z_hex(k).filter(|k| k.len() == 65) else { continue };
        platny_kluc = true;
        if ec::over(ec::Krivka::P256, &k, &odtlacok, &r, &s).is_ok() {
            return Ok(());
        }
    }
    Err(if platny_kluc {
        "podpis nesedí so žiadnym verejným kľúčom"
    } else {
        "žiadny platný verejný kľúč"
    }
    .into())
}

/// Posúdi balík pri režime `rezim`: `Ok(None)` = neoveruje sa; `Ok(Some(riadok))` = prijatý, riadok do denníka;
/// `Err` = odmietnutý. `podpis` = text súboru `popis.podpis`, ak v balíku je.
pub fn posud(
    rezim: Rezim,
    kluce: &[&str],
    popis: &[u8],
    podpis: Option<&str>,
) -> Result<Option<String>, String> {
    let rezim = self::rezim(rezim, kluce);
    if rezim == Rezim::Vypnuty {
        return Ok(None);
    }
    let vysledok = match podpis {
        Some(p) => over(popis, p, kluce),
        None => Err(format!("balík nemá podpis ({SUBOR})")),
    };
    match (vysledok, rezim) {
        (Ok(()), _) => Ok(Some("podpis vydavateľa ✓ (ECDSA P-256, H328)".into())),
        (Err(e), Rezim::Vyzaduje) => Err(format!("podpis vydavateľa ✗ – {e} (H328)")),
        (Err(e), _) => {
            Ok(Some(format!("podpis vydavateľa ✗ – {e}; balík prijatý, podpis sa zatiaľ len hlási (H328)")))
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Skúšobný pár kľúčov vyrobený len pre túto skúšku nezávislým nástrojom (OpenSSL 3, `ecparam prime256v1`,
    /// `dgst -sha256 -sign`); súkromný kľúč bol hneď zmazaný. Nie je to kľúč vydavateľa.
    const KLUC: &str = "046526bfba7b5ad552e177617d9885db5d206e7c79ea98db8cb12554bab102518bce1ea1df8e5ee195506af2ee2edd6\
                        3d369f537636798837801b47aed169884db";
    const PODPIS_DER: &str = "304402201ccf867ef8808b584d3e5a8e8761f74f3c645317539a382e34b6da847e078cf602202f982388879dd6\
                              b5be5d6e58e376b4cbd619ee5edb0406a23896732baaf6ae56";
    const POPIS: &str = "# ORCHIDEA – balík aktualizácie (R264)\ndruh=klic\narch=aarch64\nverzia=abc1234\n\
                         cas=1797600000\nsubor=init 3 6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85\n";

    fn subor() -> String {
        do_textu(&z_hex(PODPIS_DER).unwrap())
    }

    #[test]
    fn odtlacok_spravy_ako_nezavisly_nastroj() {
        let hex: String = odtlacok_spravy(POPIS.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "d5c260c2aaae15425f9e24514e9d7feb402c386a04e48f6248cf16270336ab65");
    }

    #[test]
    fn podpis_nezavisleho_nastroja_sedi_a_zmena_nie() {
        assert_eq!(over(POPIS.as_bytes(), &subor(), &[KLUC]), Ok(()));
        // r ‖ s namiesto DER
        let (r, s) = z_textu(&subor()).unwrap();
        let mut rs = vec![0u8; 32 - r.len()];
        rs.extend(&r);
        rs.extend(vec![0u8; 32 - s.len()]);
        rs.extend(&s);
        assert_eq!(over(POPIS.as_bytes(), &do_textu(&rs), &[KLUC]), Ok(()));
        // zmenený popis (iný odtlačok súboru, iná verzia), zmenený podpis, cudzí kľúč
        let iny = POPIS.replace("6437b3", "6437b4");
        assert!(over(iny.as_bytes(), &subor(), &[KLUC]).is_err());
        assert!(over(POPIS.replace("abc1234", "abc1235").as_bytes(), &subor(), &[KLUC]).is_err());
        let zly = subor().replace("1ccf867e", "1ccf867f");
        assert!(over(POPIS.as_bytes(), &zly, &[KLUC]).is_err());
        let cudzi = KLUC.replace("6526bf", "6526be");
        assert!(over(POPIS.as_bytes(), &subor(), &[&cudzi]).is_err(), "bod mimo krivky alebo iný kľúč");
        // viac kľúčov (výmena kľúča): stačí jeden; neplatné texty kľúčov sa preskočia
        assert_eq!(over(POPIS.as_bytes(), &subor(), &["zle", &cudzi, KLUC]), Ok(()));
        assert!(over(POPIS.as_bytes(), &subor(), &["zle"]).unwrap_err().contains("žiadny platný"));
        // podpis bez predpony oblasti neplatí (podpis samotného popisu na iný účel)
        assert_ne!(odtlacok_spravy(POPIS.as_bytes()), Sha256::z(POPIS.as_bytes()));
    }

    #[test]
    fn tvar_podpisu() {
        assert!(z_textu("alg=rsa\npodpis=00\n").unwrap_err().contains("algoritmus"));
        assert!(z_textu("podpis=00\n").is_err());
        assert!(z_textu("alg=ecdsa-p256-sha256\n").is_err());
        assert!(z_textu("alg=ecdsa-p256-sha256\npodpis=xyz\n").is_err());
        let der = z_hex(PODPIS_DER).unwrap();
        assert!(rozloz(&der).is_some());
        // skrátený, predĺžený, zlá dĺžka, zlá značka, záporné číslo, zbytočná nula, dlhý tvar dĺžky
        assert!(rozloz(&der[..der.len() - 1]).is_none());
        let mut dlhsi = der.clone();
        dlhsi.push(0);
        assert!(rozloz(&dlhsi).is_none());
        let mut zla = der.clone();
        zla[0] = 0x31;
        assert!(rozloz(&zla).is_none());
        assert!(rozloz(&[0x30, 6, 2, 1, 0x80, 2, 1, 1]).is_none(), "záporné r");
        assert!(rozloz(&[0x30, 7, 2, 2, 0, 1, 2, 1, 1]).is_none(), "zbytočná úvodná nula");
        assert!(rozloz(&[0x30, 0x81, 6, 2, 1, 1, 2, 1, 1]).is_none(), "dlhý tvar dĺžky");
        assert_eq!(rozloz(&[0x30, 7, 2, 2, 0, 0x80, 2, 1, 1]), Some((vec![0x80], vec![1])));
        assert!(rozloz(&[]).is_none() && rozloz(&[0x30]).is_none());
    }

    #[test]
    fn rezimy_prechodu() {
        let p = POPIS.as_bytes();
        // bez kľúča je podpis vždy vypnutý – aj keby bol režim „vyžaduje“ (dnešný stav)
        assert_eq!(posud(Rezim::Vyzaduje, &[], p, None), Ok(None));
        assert_eq!(posud(REZIM, VEREJNE_KLUCE, p, None), Ok(None));
        assert_eq!(posud(Rezim::Vypnuty, &[KLUC], p, Some("čokoľvek")), Ok(None));
        // hlási: prijme aj nepodpísaný, s riadkom
        assert!(posud(Rezim::Hlasi, &[KLUC], p, None).unwrap().unwrap().contains("✗"));
        assert!(posud(Rezim::Hlasi, &[KLUC], p, Some(&subor())).unwrap().unwrap().contains("✓"));
        // vyžaduje: nepodpísaný alebo zle podpísaný odmietne
        assert!(posud(Rezim::Vyzaduje, &[KLUC], p, None).unwrap_err().contains("nemá podpis"));
        assert!(posud(Rezim::Vyzaduje, &[KLUC], b"iny popis", Some(&subor())).is_err());
        assert!(posud(Rezim::Vyzaduje, &[KLUC], p, Some(&subor())).unwrap().unwrap().contains("✓"));
    }
}
