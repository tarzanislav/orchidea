//! **H339 (vlákno A, 20. 12. 2026) – Zapisovač pre kľúč u používateľa** (vlastník: kľúč pre rodinu kamaráta – X96
//! Max Plus, bez techniky; kamarát dostane len obraz a Zapisovač pre Windows). V okne „Zápis karty“ sú dve nepovinné
//! polia a obe idú na 1. oddiel kľúča po zápise obrazu (prázdne = ako doteraz):
//!
//! 1. **Adresa servera S3** ([`over_adresu_s3`]) – riadok `s3_adresa=` v `API-TOKENY.TXT` (H69/H79, pole karty Setup
//!    má prednosť len keď je hlavné pole prázdne). KLÍČ ho pri štarte prevezme do slotu `server` S3 bez otázky do
//!    siete (`api_tokeny::prenes_zo_suboru`, `nastavenia_krabicky::over` – `zo_suboru`); Domov → S3 potom dostane
//!    od vlákna S3 „server áno, nespárované“ a ukáže rovno **párovaciu obrazovku** (kód), nie zadávanie adresy.
//!    Overenie ako krabička (`s3::over_adresu` – bez schémy `http://`, len tlačiteľné ASCII, najviac
//!    [`NAJDLHSIA_ADRESA_S3`] znakov, meno počítača) a navyše schéma len http/https, port 1–65535, bez mena a hesla
//!    v adrese a bez `?`/`#`.
//! 2. **Obec pre počasie** ([`hladaj_obce`], [`vyber_obce`]) z miestneho zoznamu obcí SK a CZ (ten istý súbor ako
//!    okno Počasia na TV – `sklenik/klic/data/obce-sk-cz.tsv`): píše sa meno, ponuka ukáže „Obec (kraj)“. Na kľúč
//!    ide súbor [`SUBOR_POLOHY`] s riadkom v tvare `_poloha.txt` zberača (`obec=… sirka=… dlzka=…`, zaokrúhlené na
//!    0,1° – [`sklenik_korene::poloha`]); krabička ho pri štarte Domova použije ako **miesto domácnosti** (pravidlo
//!    H337 `pocasie_domova::pouzit_domacnost` – nezadané → použije, voľba používateľa platí; zberač má prednosť,
//!    keď odpovie). Okno výberu počasia sa tak neotvorí. Na rozdiel od `pocasie_obec=` v `API-TOKENY.TXT` nemôže
//!    byť viacznačná (obec je vybraná so súradnicami) a chyba obce nezastaví prevzatie ostatných nastavení.
//!
//! **Súkromie:** adresa ani obec nikdy do denníka, výstupu ani `Debug` ([`ObecZoznamu`] obsah skryje); okno ukáže
//! len „adresa servera S3“, „obec pre počasie“.

use std::io::Write;
use std::path::Path;

use sklenik_korene::poloha as kp;

use crate::nastavenie_krabicky::Hodnoty;

/// Súbor s miestom domácnosti pre počasie na 1. oddiele kľúča (vedľa `API-TOKENY.TXT`).
pub const SUBOR_POLOHY: &str = "POLOHA.TXT";
/// Najdlhšia adresa servera S3 (ako krabička `s3::NAJDLHSIA_ADRESA`).
pub const NAJDLHSIA_ADRESA_S3: usize = 200;
/// Miestny zoznam obcí SK a CZ (krajina, kraj, obec, šírka, dĺžka – Wikidata CC0, súradnice na 0,1°).
pub const OBCE: &str = include_str!("../../klic/data/obce-sk-cz.tsv");
/// Najviac položiek ponuky obcí.
pub const NAJVIAC_PONUKA: usize = 40;

// ---------------------------------------------------------------------------------------------------------------
// adresa servera S3
// ---------------------------------------------------------------------------------------------------------------

/// **Adresa servera S3 → tvar pre krabičku** (`http://` doplní, schéma malými písmenami). Chyba je pevný text bez
/// obsahu (preklad v katalógu okna, `jadro.s3.*`).
pub fn over_adresu_s3(a: &str) -> Result<String, &'static str> {
    let a = a.trim();
    if a.is_empty() {
        return Err("adresa servera S3 je prázdna");
    }
    if !a.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("adresa servera S3 smie mať len písmená, číslice a znaky bez medzier");
    }
    let (schema, zvysok) = match a.split_once("://") {
        Some((s, z)) => match s.to_ascii_lowercase().as_str() {
            "http" => ("http", z),
            "https" => ("https", z),
            _ => return Err("adresa servera S3 musí začínať http:// alebo https://"),
        },
        None => ("http", a),
    };
    let s = format!("{schema}://{zvysok}");
    if s.len() > NAJDLHSIA_ADRESA_S3 {
        return Err("adresa servera S3 je pridlhá");
    }
    if zvysok.contains(['?', '#']) {
        return Err("adresa servera S3 nesmie mať otázku ani kotvu (? #)");
    }
    let autorita = zvysok.split('/').next().unwrap_or("");
    if autorita.contains('@') {
        return Err("adresa servera S3 nesmie obsahovať meno ani heslo");
    }
    let (hostitel, port) = if let Some(z) = autorita.strip_prefix('[') {
        // IPv6 v hranatých zátvorkách (RFC 3986 3.2.2)
        let Some((ip, za)) = z.split_once(']') else {
            return Err("meno počítača v adrese servera S3 nie je správne");
        };
        if ip.parse::<std::net::Ipv6Addr>().is_err() {
            return Err("meno počítača v adrese servera S3 nie je správne");
        }
        match za {
            "" => (ip, None),
            p => match p.strip_prefix(':') {
                Some(p) => (ip, Some(p)),
                None => return Err("meno počítača v adrese servera S3 nie je správne"),
            },
        }
    } else {
        match autorita.split_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (autorita, None),
        }
    };
    if hostitel.is_empty() {
        return Err("adresa servera S3 nemá meno ani adresu počítača");
    }
    if !autorita.starts_with('[')
        && (!hostitel.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_'))
            || hostitel.starts_with(['.', '-'])
            || hostitel.ends_with('-')
            || hostitel.contains(".."))
    {
        return Err("meno počítača v adrese servera S3 nie je správne");
    }
    if let Some(p) = port
        && !(p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u16>().is_ok_and(|p| p > 0))
    {
        return Err("port v adrese servera S3 nie je správny (1–65535)");
    }
    Ok(s)
}

// ---------------------------------------------------------------------------------------------------------------
// obec pre počasie
// ---------------------------------------------------------------------------------------------------------------

/// Obec z miestneho zoznamu. `Debug` obsah skryje.
#[derive(Clone, PartialEq)]
pub struct ObecZoznamu {
    pub krajina: String,
    pub kraj: String,
    pub obec: String,
    pub sirka: f64,
    pub dlzka: f64,
}

impl std::fmt::Debug for ObecZoznamu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ObecZoznamu(skryté)")
    }
}

impl ObecZoznamu {
    /// Text ponuky: „Obec (kraj)“.
    pub fn popis(&self) -> String {
        format!("{} ({})", self.obec, self.kraj)
    }

    /// Miesto domácnosti (súradnice zaokrúhlené na 0,1° – [`kp::Poloha::nova`]).
    pub fn poloha(&self) -> Option<kp::Poloha> {
        kp::Poloha::nova(&self.obec, self.sirka, self.dlzka)
    }
}

/// Malé písmená bez diakritiky (slovenčina a čeština) a bez medzier na okrajoch – porovnanie mien obcí.
fn zjednot(s: &str) -> String {
    s.trim()
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'ä' => 'a',
            'č' => 'c',
            'ď' => 'd',
            'é' | 'ě' => 'e',
            'í' => 'i',
            'ĺ' | 'ľ' => 'l',
            'ň' => 'n',
            'ó' | 'ô' | 'ö' => 'o',
            'ŕ' | 'ř' => 'r',
            'š' => 's',
            'ť' => 't',
            'ú' | 'ů' | 'ü' => 'u',
            'ý' => 'y',
            'ž' => 'z',
            c => c,
        })
        .collect()
}

/// Obce zoznamu (riadky `#` sú poznámky, neúplné riadky sa preskočia).
fn obce(zoznam: &str) -> impl Iterator<Item = ObecZoznamu> + '_ {
    zoznam.lines().filter(|r| !r.starts_with('#')).filter_map(|r| {
        let c: Vec<&str> = r.split('\t').collect();
        let &[krajina, kraj, obec, s, d] = c.as_slice() else { return None };
        Some(ObecZoznamu {
            krajina: krajina.into(),
            kraj: kraj.into(),
            obec: obec.into(),
            sirka: s.trim().parse().ok()?,
            dlzka: d.trim().parse().ok()?,
        })
    })
}

/// Text poľa → (meno obce, kraj) – „Obec (kraj)“ z ponuky, „Obec, kraj“ alebo len meno.
fn rozober_text(text: &str) -> (String, Option<String>) {
    let t = text.trim();
    let t = t.strip_suffix(')').unwrap_or(t);
    match t.split_once([',', '(']) {
        Some((o, k)) => (zjednot(o), Some(zjednot(k)).filter(|k| !k.is_empty())),
        None => (zjednot(t), None),
    }
}

/// **Ponuka obcí** pre text poľa (najviac `najviac`): najprv presná zhoda mena (bez diakritiky a veľkosti písmen),
/// potom začiatok mena; v skupine abecedne podľa mena, pri rovnakom mene krajina `prednost` („SK“, „CZ“ – podľa
/// jazyka okna) skôr, potom kraj. Text s krajom („Obec (kraj)“) zúži na ten kraj.
pub fn hladaj_obce(zoznam: &str, text: &str, prednost: &str, najviac: usize) -> Vec<ObecZoznamu> {
    let (meno, kraj) = rozober_text(text);
    if meno.is_empty() {
        return Vec::new();
    }
    let mut v: Vec<(bool, String, bool, ObecZoznamu)> = obce(zoznam)
        .filter_map(|o| {
            let z = zjednot(&o.obec);
            let presne = z == meno;
            let zhoda = (presne || z.starts_with(&meno))
                && kraj.as_ref().is_none_or(|k| zjednot(&o.kraj).contains(k.as_str()));
            zhoda.then(|| (!presne, z, o.krajina != prednost, o))
        })
        .collect();
    v.sort_by(|a, b| (a.0, &a.1, a.2, &a.3.kraj).cmp(&(b.0, &b.1, b.2, &b.3.kraj)));
    v.into_iter().take(najviac).map(|(.., o)| o).collect()
}

/// **Okno:** položka ponuky, ktorú text poľa jednoznačne určuje ([`vyber_obce`]) – tá sa vyberie sama; viacznačné
/// meno („Trnava“) → nič, používateľ vyberie kraj.
pub fn jednoznacna_v_ponuke(ponuka: &[ObecZoznamu], text: &str) -> Option<usize> {
    let o = vyber_obce(OBCE, text).ok()?;
    ponuka.iter().position(|x| *x == o)
}

/// **Okno:** obec pre kľúč – položka vybraná v ponuke, inak text poľa ([`vyber_obce`]); prázdne pole = bez obce.
pub fn obec_z_okna(
    ponuka: &[ObecZoznamu],
    vybrana: Option<usize>,
    text: &str,
) -> Result<Option<ObecZoznamu>, &'static str> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    match vybrana.and_then(|i| ponuka.get(i)) {
        Some(o) => Ok(Some(o.clone())),
        None => vyber_obce(OBCE, text).map(Some),
    }
}

/// **Nastavenia na kľúč z okna:** hodnoty karty Setup a nad nimi adresa servera S3 z okna „Zápis karty“ (overená,
/// v tvare pre krabičku). S obcou z okna sa `pocasie_obec=` karty Setup vynechá – počasie ide cez [`SUBOR_POLOHY`]
/// (miesto domácnosti, nie voľba používateľa). Chyba je pevný text bez obsahu.
pub fn hodnoty_kluca(
    setup: &Hodnoty,
    adresa_s3: &str,
    obec: Option<&ObecZoznamu>,
) -> Result<Hodnoty, &'static str> {
    let mut h = setup.clone();
    if !adresa_s3.trim().is_empty() {
        h.nastav("s3_adresa", &over_adresu_s3(adresa_s3)?);
    }
    if obec.is_some() {
        h.0.retain(|(k, _)| *k != "pocasie_obec");
    }
    Ok(h)
}

/// **Obec z textu poľa:** „Obec (kraj)“ z ponuky alebo meno, ktoré je v zozname práve raz. Chyba je pevný text bez
/// obsahu.
pub fn vyber_obce(zoznam: &str, text: &str) -> Result<ObecZoznamu, &'static str> {
    let (meno, kraj) = rozober_text(text);
    if meno.is_empty() {
        return Err("obec nie je v zozname obcí");
    }
    let presne: Vec<ObecZoznamu> = obce(zoznam)
        .filter(|o| zjednot(&o.obec) == meno)
        .filter(|o| kraj.as_ref().is_none_or(|k| zjednot(&o.kraj) == *k))
        .collect();
    match presne.as_slice() {
        [] => Err("obec nie je v zozname obcí"),
        [o] => Ok(o.clone()),
        // rovnaké meno aj kraj (v zozname len zriedka) – prvá; rovnaké meno vo viacerých krajoch – treba vybrať
        [o, ..] if presne.iter().all(|x| x.kraj == o.kraj) => Ok(o.clone()),
        _ => Err("obec je vo viacerých krajoch – vyberte ju v ponuke"),
    }
}

/// **Text `POLOHA.TXT`:** poznámka a riadok `obec=… sirka=… dlzka=…` (tvar `_poloha.txt` – krabička ho rozoberie
/// [`kp::z_textu`]), CRLF pre Poznámkový blok.
pub fn text_polohy(p: &kp::Poloha) -> String {
    format!(
        "# ORCHIDEA – obec pre počasie na Domove (zapísal ORCHIDEA Zapisovač)\r\n\
         # Krabička ju pri štarte použije, kým v Domove nevyberiete iné miesto.\r\n\
         obec={} sirka={:.1} dlzka={:.1}\r\n",
        p.obec, p.sirka, p.dlzka
    )
}

/// **Zapíše `POLOHA.TXT`** do koreňa 1. oddielu kľúča `koren` (prepíše starý; `fsync`). Chyba bez obsahu.
pub fn zapis_polohu(koren: &Path, p: &kp::Poloha) -> Result<(), String> {
    let mut f = std::fs::File::create(koren.join(SUBOR_POLOHY))
        .map_err(|e| format!("{SUBOR_POLOHY}: {:?}", e.kind()))?;
    f.write_all(text_polohy(p).as_bytes())
        .and_then(|_| f.sync_all())
        .map_err(|e| format!("{SUBOR_POLOHY}: {:?}", e.kind()))
}

/// **Po zápise obrazu na kľúč** (okno, časovač – keď Windows 1. oddiel pripojí): `API-TOKENY.TXT` z hodnôt (ako
/// doteraz, `nastavenie_krabicky::zapis_na_kartu`) a s obcou aj [`SUBOR_POLOHY`]. Vráti popis bez hodnôt (mená
/// sekcií a „obec pre počasie“); `Ok(vec![])` = nebolo čo zapísať.
pub fn zapis_na_kluc(
    koren: &Path,
    j: crate::texty::Jazyk,
    h: &Hodnoty,
    obec: Option<&ObecZoznamu>,
) -> Result<Vec<String>, String> {
    // H340: obraz u používateľa už má API-TOKENY.TXT (IPTV, S3) – hodnoty z okna ho doplnia, neprepíšu
    let zlucene;
    let h = match zlucene_s_obrazom(koren, h) {
        Some(z) => {
            zlucene = z;
            &zlucene
        }
        None => h,
    };
    let mut popis = crate::nastavenie_krabicky::zapis_na_kartu(koren, j, h)?;
    if let Some(o) = obec {
        let p = o.poloha().ok_or_else(|| "obec nie je v zozname obcí".to_string())?;
        zapis_polohu(koren, &p)?;
        popis.push(crate::texty::text(j, "okno.kluc.obec").to_string());
    }
    Ok(popis)
}

/// **H340:** kľúč s obrazom u používateľa (`rezim=pouzivatel` v SKLENIK.TXT) a s `API-TOKENY.TXT` z obrazu → hodnoty
/// zlúčené ([`crate::obraz_pouzivatela::zluc_tokeny`]); inak `None` (ako doteraz – súbor sa prepíše).
fn zlucene_s_obrazom(koren: &Path, h: &Hodnoty) -> Option<Hodnoty> {
    let sklenik = std::fs::read_to_string(koren.join(crate::nastavenie_krabicky::SUBOR_NASTAVENIA)).ok()?;
    if !sklenik_karta::rezim_pouzivatela_v_texte(&sklenik) || h.vyplnene().is_empty() {
        return None;
    }
    let t = std::fs::read(koren.join(crate::nastavenie_krabicky::SUBOR_TOKENOV)).ok()?;
    Some(crate::obraz_pouzivatela::zluc_tokeny(&String::from_utf8_lossy(&t), h))
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Vymyslený zoznam v tvare `obce-sk-cz.tsv` (trojica „Trnava“ ako v skutočnom zozname).
    const ZOZNAM: &str = "# krajina\tkraj\tobec\tsirka\tdlzka\n\
        SK\tTrnavský kraj\tTrnava\t48.4\t17.6\n\
        CZ\tZlínský kraj\tTrnava\t49.3\t17.8\n\
        CZ\tKraj Vysočina\tTrnava\t49.3\t15.9\n\
        SK\tTrnavský kraj\tTrnovec\t48.2\t17.9\n\
        SK\tŽilinský kraj\tŽilina\t49.2\t18.7\n\
        CZ\tJihomoravský kraj\tBrno\t49.2\t16.6\n\
        zlý riadok\n";

    #[test]
    fn h339_adresa_servera_s3() {
        for (a, ok) in [
            ("server.example:8096", "http://server.example:8096"),
            ("https://server.example:8096", "https://server.example:8096"),
            ("HTTPS://server.example", "https://server.example"),
            (" http://192.0.2.10:8096/s3 ", "http://192.0.2.10:8096/s3"),
            ("http://[fd00::10]:8096", "http://[fd00::10]:8096"),
            ("media_server.local", "http://media_server.local"),
        ] {
            assert_eq!(over_adresu_s3(a).as_deref(), Ok(ok), "{a}");
        }
        for (a, e) in [
            ("", "prázdna"),
            ("server example", "bez medzier"),
            ("ftp://server.example", "http:// alebo https://"),
            ("http://", "nemá meno"),
            ("http://:8096", "nemá meno"),
            ("http://server.example:0", "port"),
            ("http://server.example:70000", "port"),
            ("http://server.example:80a", "port"),
            ("http://meno:heslo@server.example", "meno ani heslo"),
            ("http://server.example/?x=1", "otázku"),
            ("http://server..example", "meno počítača"),
            ("http://-server.example", "meno počítača"),
            ("http://[fd00::zz]:1", "meno počítača"),
            ("http://[fd00::1]x", "meno počítača"),
        ] {
            let r = over_adresu_s3(a);
            assert!(r.as_ref().is_err_and(|t| t.contains(e)), "{a}: {r:?}");
        }
        // limit dĺžky ako krabička (200 znakov spolu so schémou)
        let dlha = format!("http://{}.example", "a".repeat(NAJDLHSIA_ADRESA_S3 - 15));
        assert_eq!(dlha.len(), NAJDLHSIA_ADRESA_S3);
        assert!(over_adresu_s3(&dlha).is_ok());
        assert_eq!(over_adresu_s3(&format!("{dlha}x")), Err("adresa servera S3 je pridlhá"));
        // chyby sú pevné texty – adresa v nich nie je
        assert!(over_adresu_s3("http://tajny.example:99999").is_err_and(|t| !t.contains("tajny")));
    }

    #[test]
    fn h339_vyber_obce_zo_zoznamu() {
        // ponuka: presná zhoda pred začiatkom mena, bez diakritiky; rovnaké meno v troch krajoch → tri položky
        let popisy = |text: &str, prednost: &str| -> Vec<String> {
            hladaj_obce(ZOZNAM, text, prednost, 10).iter().map(ObecZoznamu::popis).collect()
        };
        assert_eq!(
            popisy("trn", "SK"),
            [
                "Trnava (Trnavský kraj)",
                "Trnava (Kraj Vysočina)",
                "Trnava (Zlínský kraj)",
                "Trnovec (Trnavský kraj)"
            ]
        );
        assert_eq!(
            popisy("Trnava", "CZ"),
            ["Trnava (Kraj Vysočina)", "Trnava (Zlínský kraj)", "Trnava (Trnavský kraj)"]
        );
        assert_eq!(popisy("zilina", "SK"), ["Žilina (Žilinský kraj)"]);
        assert_eq!(popisy("Trnava (Zlínský kraj)", "SK"), ["Trnava (Zlínský kraj)"], "kraj zúži ponuku");
        assert_eq!(hladaj_obce(ZOZNAM, "t", "SK", 2).len(), 2, "najviac");
        assert!(popisy("  ", "SK").is_empty());
        // výber: z ponuky (aj bez diakritiky), jednoznačné meno; viacznačné a neznáme = chyba
        let o = vyber_obce(ZOZNAM, "Trnava (Zlínský kraj)").unwrap();
        assert_eq!((o.krajina.as_str(), o.sirka, o.dlzka), ("CZ", 49.3, 17.8));
        assert_eq!(vyber_obce(ZOZNAM, "trnava, trnavsky kraj").unwrap().krajina, "SK");
        assert_eq!(vyber_obce(ZOZNAM, "brno").unwrap().popis(), "Brno (Jihomoravský kraj)");
        assert_eq!(vyber_obce(ZOZNAM, "Trnava"), Err("obec je vo viacerých krajoch – vyberte ju v ponuke"));
        assert_eq!(vyber_obce(ZOZNAM, "Trnava (Prešovský kraj)"), Err("obec nie je v zozname obcí"));
        assert_eq!(vyber_obce(ZOZNAM, "Atlantída"), Err("obec nie je v zozname obcí"));
        // skutočný zoznam: Trnava je v ňom vo viacerých krajoch, na Slovensku raz
        let ponuka = hladaj_obce(OBCE, "Trnava", "SK", NAJVIAC_PONUKA);
        assert!(ponuka.len() >= 2 && ponuka[0].popis() == "Trnava (Trnavský kraj)", "{:?}", ponuka.len());
        assert_eq!(vyber_obce(OBCE, "Trnava (Trnavský kraj)").unwrap().krajina, "SK");
        // okno: viacznačné meno sa samo nevyberie, „Obec (kraj)“ áno; vybraná položka má prednosť pred textom
        assert_eq!(jednoznacna_v_ponuke(&ponuka, "Trnava"), None);
        assert_eq!(jednoznacna_v_ponuke(&ponuka, "Trnava (Trnavský kraj)"), Some(0));
        assert_eq!(obec_z_okna(&ponuka, None, "  "), Ok(None));
        assert_eq!(
            obec_z_okna(&ponuka, None, "Trnava").unwrap_err(),
            "obec je vo viacerých krajoch – vyberte ju v ponuke"
        );
        assert_eq!(obec_z_okna(&ponuka, Some(1), "Trnava").unwrap(), Some(ponuka[1].clone()));
        assert_eq!(
            obec_z_okna(&ponuka, Some(99), "Trnava (Trnavský kraj)").unwrap(),
            Some(ponuka[0].clone())
        );
        // súkromie: Debug bez obsahu
        assert_eq!(format!("{o:?}"), "ObecZoznamu(skryté)");
    }

    #[test]
    fn h339_hodnoty_kluca_z_okna() {
        use crate::nastavenie_krabicky::text_tokenov;
        let mut setup = Hodnoty::default();
        setup.nastav("s3_adresa", "192.0.2.1:1");
        setup.nastav("pocasie_obec", "Žilina");
        // prázdne polia okna = ako doteraz (karta Setup)
        assert_eq!(hodnoty_kluca(&setup, " ", None).unwrap(), setup);
        // adresa z okna má prednosť a je v tvare pre krabičku; obec z okna vynechá voľbu `pocasie_obec`
        let o = vyber_obce(ZOZNAM, "Brno").unwrap();
        let h = hodnoty_kluca(&setup, "server.example:8096", Some(&o)).unwrap();
        assert_eq!(h.hodnota("s3_adresa"), Some("http://server.example:8096"));
        assert_eq!(h.hodnota("pocasie_obec"), None);
        let t = text_tokenov(&h).unwrap().unwrap();
        assert!(
            t.contains("\r\ns3_adresa=http://server.example:8096\r\n") && t.contains("\r\npocasie_obec=\r\n"),
            "{t}"
        );
        assert_eq!(
            hodnoty_kluca(&setup, "ftp://x", None),
            Err("adresa servera S3 musí začínať http:// alebo https://")
        );
        // zlá adresa v karte Setup – zápis ju odmietne ešte v okne (krabička by odmietla celý súbor)
        let mut zla = Hodnoty::default();
        zla.nastav("s3_adresa", "http://server.example:99999");
        assert_eq!(text_tokenov(&zla), Err("port v adrese servera S3 nie je správny (1–65535)"));
        // súkromie: Debug bez adresy
        assert!(!format!("{h:?}").contains("server.example"));
    }

    /// Každá chyba adresy a obce má v okne preklad (katalóg `jadro.s3.*`, `jadro.obec.*`).
    #[test]
    fn h339_chyby_su_prelozene() {
        use crate::texty::{Jazyk, preloz};
        let mut chyby: Vec<&str> =
            ["", "a b", "ftp://x", "http://x?", "http://a@x", "http://", "http://-x", "http://x:0"]
                .iter()
                .map(|a| over_adresu_s3(a).unwrap_err())
                .collect();
        chyby.push(over_adresu_s3(&format!("http://{}", "a".repeat(NAJDLHSIA_ADRESA_S3))).unwrap_err());
        chyby.push(vyber_obce(ZOZNAM, "Atlantída").unwrap_err());
        chyby.push(vyber_obce(ZOZNAM, "Trnava").unwrap_err());
        for e in chyby {
            for j in [Jazyk::Cs, Jazyk::En] {
                assert_ne!(preloz(j, e), e, "{j:?}: {e}");
            }
        }
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h339_poloha_na_kluc_a_spat() {
        let d = std::env::temp_dir().join(format!("h339-kluc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let o = vyber_obce(ZOZNAM, "Trnava (Trnavský kraj)").unwrap();
        let p = o.poloha().unwrap();
        zapis_polohu(&d, &p).unwrap();
        let t = std::fs::read_to_string(d.join(SUBOR_POLOHY)).unwrap();
        assert!(t.ends_with("obec=Trnava sirka=48.4 dlzka=17.6\r\n"), "{t}");
        // krabička (aj zberač) ho rozoberie tým istým pravidlom ako `_poloha.txt`
        assert_eq!(kp::z_textu(&t), Some(p.clone()));
        let m = kp::MiestoDomacnosti { poloha: Some(p) };
        assert_eq!(kp::MiestoDomacnosti { poloha: kp::z_textu(&t) }.odtlacok(), m.odtlacok());
        // prepísanie
        let p2 = vyber_obce(ZOZNAM, "Brno").unwrap().poloha().unwrap();
        zapis_polohu(&d, &p2).unwrap();
        assert_eq!(kp::z_textu(&std::fs::read_to_string(d.join(SUBOR_POLOHY)).unwrap()), Some(p2));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Celý zápis na „kľúč“ (priečinok): `API-TOKENY.TXT` s adresou a `POLOHA.TXT`; popis bez hodnôt; prázdne polia
    /// = nič nové na kľúči.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h339_zapis_na_kluc() {
        use crate::texty::Jazyk;
        let d = std::env::temp_dir().join(format!("h339-zapis-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        assert_eq!(zapis_na_kluc(&d, Jazyk::Sk, &Hodnoty::default(), None), Ok(Vec::new()));
        assert!(std::fs::read_dir(&d).unwrap().next().is_none(), "prázdne polia – nič na kľúči");
        let o = vyber_obce(ZOZNAM, "Trnava (Trnavský kraj)").unwrap();
        let h = hodnoty_kluca(&Hodnoty::default(), "https://server.example:8096", Some(&o)).unwrap();
        let popis = zapis_na_kluc(&d, Jazyk::Sk, &h, Some(&o)).unwrap();
        assert_eq!(popis, ["Domáci server S3", "obec pre počasie"]);
        let tokeny = std::fs::read_to_string(d.join(crate::nastavenie_krabicky::SUBOR_TOKENOV)).unwrap();
        assert!(tokeny.contains("\r\ns3_adresa=https://server.example:8096\r\n"), "{tokeny}");
        let poloha = std::fs::read_to_string(d.join(SUBOR_POLOHY)).unwrap();
        assert_eq!(kp::z_textu(&poloha), o.poloha());
        // len obec – API-TOKENY.TXT sa nezapíše znova (nie je čo), POLOHA.TXT áno
        std::fs::remove_file(d.join(crate::nastavenie_krabicky::SUBOR_TOKENOV)).unwrap();
        let popis = zapis_na_kluc(&d, Jazyk::En, &Hodnoty::default(), Some(&o)).unwrap();
        assert_eq!(popis, ["town for the weather"]);
        assert!(!d.join(crate::nastavenie_krabicky::SUBOR_TOKENOV).exists());
        // popis nemá adresu ani obec
        assert!(popis.iter().all(|r| !r.contains("Trnava") && !r.contains("server.example")));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H340:** zápis kľúča z obrazu u používateľa – adresa S3 z okna doplní IPTV z obrazu; kľúč vlastníka (bez
    /// režimu) ako doteraz – súbor sa prepíše.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h340_kluc_z_obrazu_pouzivatela_dopln_tokeny() {
        let d = std::env::temp_dir().join(format!("sadic-h340-kluc-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let tokeny_obrazu = "iptv_adresa=http://iptv.example:8080\r\niptv_meno=m\r\niptv_heslo=h\r\n";
        let mut h = Hodnoty::default();
        h.nastav("s3_adresa", "http://server.example:8096");
        for (sklenik, zluc) in [("meno=a\nrezim=pouzivatel\n", true), ("meno=a\n", false)] {
            std::fs::write(d.join("SKLENIK.TXT"), sklenik).unwrap();
            std::fs::write(d.join("API-TOKENY.TXT"), tokeny_obrazu).unwrap();
            zapis_na_kluc(&d, crate::texty::Jazyk::Sk, &h, None).unwrap();
            let t = std::fs::read_to_string(d.join("API-TOKENY.TXT")).unwrap();
            assert!(t.contains("s3_adresa=http://server.example:8096"));
            assert_eq!(t.contains("iptv_adresa=http://iptv.example:8080"), zluc, "{sklenik}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
