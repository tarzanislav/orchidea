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

/// **H447:** od toľkých písmen hľadá ponuka obcí aj **časť mena** (nielen začiatok) – vlastník 25. 12.: „políčko
/// vyhľadávania, aby sme sa iba nepreklikávali“.
pub const PISMEN_PRE_CAST: usize = 3;

/// **Ponuka obcí** pre text poľa (najviac `najviac`): najprv presná zhoda mena (bez diakritiky a veľkosti písmen),
/// potom začiatok mena, **H447:** potom (od [`PISMEN_PRE_CAST`] písmen) časť mena kdekoľvek („bystr“ → aj „Banská
/// Bystrica“); v skupine abecedne podľa mena, pri rovnakom mene krajina `prednost` („SK“, „CZ“ – podľa jazyka okna)
/// skôr, potom kraj. Text s krajom („Obec (kraj)“) zúži na ten kraj.
pub fn hladaj_obce(zoznam: &str, text: &str, prednost: &str, najviac: usize) -> Vec<ObecZoznamu> {
    let (meno, kraj) = rozober_text(text);
    if meno.is_empty() {
        return Vec::new();
    }
    let aj_cast = meno.chars().count() >= PISMEN_PRE_CAST;
    let mut v: Vec<(u8, String, bool, ObecZoznamu)> = obce(zoznam)
        .filter_map(|o| {
            let z = zjednot(&o.obec);
            let skupina = if z == meno {
                0
            } else if z.starts_with(&meno) {
                1
            } else if aj_cast && z.contains(&meno) {
                2
            } else {
                return None;
            };
            kraj.as_ref()
                .is_none_or(|k| zjednot(&o.kraj).contains(k.as_str()))
                .then(|| (skupina, z, o.krajina != prednost, o))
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

/// **H447 – okno:** položka, ktorá sa v ponuke vyberie sama: jednoznačná podľa textu ([`jednoznacna_v_ponuke`]) alebo
/// jediná položka ponuky (napísaná časť mena „zilin“ → „Žilina (Žilinský kraj)“ bez klikania); inak nič.
pub fn vyber_v_ponuke(ponuka: &[ObecZoznamu], text: &str) -> Option<usize> {
    jednoznacna_v_ponuke(ponuka, text).or((ponuka.len() == 1).then_some(0))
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

// ---------------------------------------------------------------------------------------------------------------
// H370: IPTV na hlavnej záložke a jedna obec pre obraz u používateľa
// ---------------------------------------------------------------------------------------------------------------

/// **H370:** polia IPTV na záložke „Zápis karty“ v poradí prvkov okna (server Xtream alebo zoznam M3U, používateľ,
/// heslo). Je to **to isté nastavenie** ako polia karty Setup s týmto `id` – jedna hodnota, dve miesta (okno ich
/// zrkadlí [`zrkadli`], DPAPI ukladá len polia karty Setup).
pub const POLIA_IPTV: [&str; 3] = ["iptv_adresa", "iptv_meno", "iptv_heslo"];

/// **H370:** index poľa karty Setup (`nastavenie_krabicky::POLIA`) pre `i`-te pole IPTV hlavnej záložky.
pub fn pole_setup_iptv(i: usize) -> Option<usize> {
    let id = POLIA_IPTV.get(i)?;
    crate::nastavenie_krabicky::POLIA.iter().position(|p| p.id == *id)
}

/// **H370 – zrkadlenie poľa:** nový text druhého poľa po zmene prvého; `None` = už je rovnaký a okno ho nemení (inak
/// by zmena druhého poľa znova zmenila prvé a tak dokola).
pub fn zrkadli(zmenene: &str, druhe: &str) -> Option<String> {
    (zmenene != druhe).then(|| zmenene.to_string())
}

/// **H370:** hodnoty karty Setup s IPTV z hlavnej záložky (`iptv` v poradí [`POLIA_IPTV`]; prázdne pole = bez
/// hodnoty). Ostatné polia ostanú.
pub fn s_iptv(setup: &Hodnoty, iptv: &[String; 3]) -> Hodnoty {
    let mut h = setup.clone();
    for (id, v) in POLIA_IPTV.iter().zip(iptv) {
        if v.trim().is_empty() {
            h.0.retain(|(k, _)| k != id);
        } else {
            h.nastav(id, v);
        }
    }
    h
}

/// **H457 – „Bez IPTV“:** hodnoty bez polí IPTV – [`POLIA_IPTV`] aj ostatné `iptv_…` (XMLTV – adresa môže niesť
/// prihlásenie účtu, skryté skupiny, automatika); S3 a ostatné ostanú.
pub fn bez_iptv(h: &Hodnoty) -> Hodnoty {
    let mut h = h.clone();
    h.0.retain(|(k, _)| !crate::obraz_pouzivatela::je_kluc_iptv(k));
    h
}

/// **H370 – IPTV z obrazu u používateľa:** `ponechat` = obraz má IPTV a používateľ ho v okne nezmenil → hodnoty
/// bez polí IPTV (na kľúči ostane IPTV z obrazu – [`zapis_na_kluc`] súbor obrazu doplní); inak bez zmeny.
pub fn iptv_z_obrazu(h: &Hodnoty, ponechat: bool) -> Hodnoty {
    let mut h = h.clone();
    if ponechat {
        h.0.retain(|(k, _)| !POLIA_IPTV.contains(k));
    }
    h
}

/// **H372 – zásada obrazu u používateľa (vlastník, 22. 12. 2026):** pri zápise kľúča z obrazu `…-pouzivatel.img`
/// hodnota z okna **prepíše hodnotu z obrazu len vtedy, keď ju používateľ v okne zmenil**; prázdne alebo nezmenené
/// pole (aj predvyplnené z DPAPI či z obrazu) nechá hodnotu obrazu. `v_obraze` = polia s hodnotou v obraze
/// ([`crate::obraz_pouzivatela::ZObrazu::polia`]), `zmenene(id)` = používateľ pole zmenil. Polia, ktoré obraz nemá,
/// ostanú (doplnia sa).
pub fn ponechaj_z_obrazu(h: &Hodnoty, v_obraze: &[&str], zmenene: &dyn Fn(&str) -> bool) -> Hodnoty {
    let mut h = h.clone();
    h.0.retain(|(k, _)| !v_obraze.contains(k) || zmenene(k));
    h
}

/// **H372:** pole „Server S3“ hlavnej záložky je zmena proti obrazu – neprázdne a v tvare pre krabičku iné ako adresa
/// v obraze (predvyplnená a nezmenená = nie je zmena; prázdne = nie je zmena, adresa obrazu ostane).
pub fn s3_zmenena(pole: &str, v_obraze: Option<&str>) -> bool {
    !pole.trim().is_empty() && over_adresu_s3(pole).ok().as_deref() != v_obraze
}

/// **H372 – súhrn kľúča u používateľa po zápise** (len áno/nie, nikdy hodnoty): čo je na 1. oddiele kľúča.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SuhrnKluca {
    pub jazyk: bool,
    pub s3: bool,
    pub iptv: bool,
    pub obec: bool,
    pub ikona: bool,
}

/// **H372:** [`SuhrnKluca`] z 1. oddielu kľúča `koren` (SKLENIK.TXT, `API-TOKENY.TXT`, [`SUBOR_POLOHY`],
/// `DOMOVS3.BAL`).
pub fn suhrn_kluca(koren: &Path) -> SuhrnKluca {
    let citaj = |m: &str| std::fs::read(koren.join(m)).ok().map(|b| String::from_utf8_lossy(&b).into_owned());
    let sklenik = citaj(crate::nastavenie_krabicky::SUBOR_NASTAVENIA).unwrap_or_default();
    let tokeny = citaj(crate::nastavenie_krabicky::SUBOR_TOKENOV)
        .map(|t| crate::obraz_pouzivatela::zluc_tokeny(&t, &Hodnoty::default()))
        .unwrap_or_default();
    let ikona = std::fs::read(koren.join(crate::obraz_pouzivatela::SUBOR_DOMOVA))
        .ok()
        .and_then(|b| sklenik_korene::domov::Balik::z_bajtov(&b).ok())
        .is_some_and(|b| b.s3.ikona.is_some());
    SuhrnKluca {
        jazyk: sklenik_karta::NastavenieZariadenia::z_textu(&sklenik).0.jazyk.is_some(),
        s3: tokeny.hodnota("s3_adresa").is_some(),
        iptv: POLIA_IPTV.iter().any(|id| tokeny.hodnota(id).is_some()),
        obec: citaj(SUBOR_POLOHY).and_then(|t| kp::z_textu(&t)).is_some()
            || tokeny.hodnota("pocasie_obec").is_some(),
        ikona,
    }
}

/// **H372:** text súhrnu do okna („Na kľúči je: jazyk áno · S3 áno …“).
pub fn text_suhrnu(j: crate::texty::Jazyk, s: &SuhrnKluca) -> String {
    let an = |b: bool| crate::texty::text(j, if b { "okno.kluc.ano" } else { "okno.kluc.nie" });
    crate::texty::text(j, "okno.kluc.suhrn")
        .replace("{jazyk}", an(s.jazyk))
        .replace("{s3}", an(s.s3))
        .replace("{iptv}", an(s.iptv))
        .replace("{obec}", an(s.obec))
        .replace("{ikona}", an(s.ikona))
}

/// **H372 – výstraha pred „Pre používateľa“ a „Zapísať“:** čo kľúču u používateľa chýba (S3, IPTV); prázdne = nič.
/// Text pre začiatok potvrdenia (preklad z katalógu).
pub fn vystraha_chyba(j: crate::texty::Jazyk, s3: bool, iptv: bool) -> String {
    let mut polia = Vec::new();
    if !s3 {
        polia.push(crate::texty::text(j, "okno.pouzivatel.chyba_s3"));
    }
    if !iptv {
        polia.push(crate::texty::text(j, "okno.pouzivatel.chyba_iptv"));
    }
    if polia.is_empty() {
        return String::new();
    }
    crate::texty::text(j, "okno.pouzivatel.chybajuce").replace("{polia}", &polia.join(", "))
}

/// **H370:** obec zoznamu pre miesto z `POLOHA.TXT` (meno a súradnice na 0,1°) – okno ju ukáže ako „Obec (kraj)“,
/// aby bola jednoznačná aj pri rovnakom mene vo viacerých krajoch. Nenájdená → `None`.
pub fn obec_z_polohy(zoznam: &str, p: &kp::Poloha) -> Option<ObecZoznamu> {
    let meno = zjednot(&p.obec);
    let blizko = |o: &ObecZoznamu| (o.sirka - p.sirka).abs() < 0.051 && (o.dlzka - p.dlzka).abs() < 0.051;
    let rovnake: Vec<ObecZoznamu> = obce(zoznam).filter(|o| zjednot(&o.obec) == meno).collect();
    rovnake.iter().find(|o| blizko(o)).or(rovnake.first()).cloned()
}

/// Hodnoty bez `pocasie_obec=` (voľba obce karty Setup).
fn bez_obce_setup(h: &Hodnoty) -> Hodnoty {
    let mut h = h.clone();
    h.0.retain(|(k, _)| *k != "pocasie_obec");
    h
}

/// **H370 – nastavenia obrazu u používateľa** (`API-TOKENY.TXT` v obraze): karta Setup bez Wi-Fi a **bez
/// `pocasie_obec=`**, nad ňou adresa servera S3 z okna (ako [`hodnoty_kluca`]). Obec pre počasie platí len z poľa
/// „Obec – počasie“ hlavnej záložky (pri zápise kľúča [`SUBOR_POLOHY`]); nevyplnená → krabička sa pri prvom štarte
/// opýta (okno Počasia na Domove). Tak sa nemôžu pobiť dve obce. Chyba je pevný text bez obsahu.
pub fn hodnoty_obrazu_pouzivatela(setup: &Hodnoty, adresa_s3: &str) -> Result<Hodnoty, &'static str> {
    let h = hodnoty_kluca(setup, adresa_s3, None)?;
    Ok(bez_obce_setup(&crate::nastavenie_krabicky::bez_wifi(&h)))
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
    let h = match zlucene_s_obrazom(koren, h, obec.is_some())? {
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
/// **H370:** na kľúči u používateľa platí len obec hlavnej záložky – `pocasie_obec=` karty Setup z okna sa vynechá
/// ([`hodnoty_obrazu_pouzivatela`]). **H372:** `pocasie_obec=` zo staršieho obrazu sa vynechá, len keď okno zapíše
/// obec (`obec_okna` – [`SUBOR_POLOHY`]); inak ostane (prázdne pole obrazu neprepíše). Súbor obrazu, ktorý na kľúči
/// je, ale nedá sa prečítať, sa **neprepíše** (chyba) – inak by hodnoty okna zmazali IPTV a S3 z obrazu.
fn zlucene_s_obrazom(koren: &Path, h: &Hodnoty, obec_okna: bool) -> Result<Option<Hodnoty>, String> {
    let Ok(sklenik) = std::fs::read_to_string(koren.join(crate::nastavenie_krabicky::SUBOR_NASTAVENIA))
    else {
        return Ok(None);
    };
    if !sklenik_karta::rezim_pouzivatela_v_texte(&sklenik) {
        return Ok(None);
    }
    let h = bez_obce_setup(h);
    let subor = crate::nastavenie_krabicky::SUBOR_TOKENOV;
    let t = match std::fs::read(koren.join(subor)) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Some(h)),
        Err(e) => {
            return Err(format!("{subor} z obrazu sa nedá prečítať ({:?}) – nič sa neprepísalo", e.kind()));
        }
    };
    let t = String::from_utf8_lossy(&t);
    let s_obcou =
        crate::obraz_pouzivatela::zluc_tokeny(&t, &Hodnoty::default()).hodnota("pocasie_obec").is_some();
    // nič nové z okna a nie je čo vynechať – súbor z obrazu ostane ako je (prázdne = nič sa nezapíše)
    if h.vyplnene().is_empty() && !(obec_okna && s_obcou) {
        return Ok(Some(Hodnoty::default()));
    }
    let z = crate::obraz_pouzivatela::zluc_tokeny(&t, &h);
    Ok(Some(if obec_okna { bez_obce_setup(&z) } else { z }))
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
        // H447: časť mena (od 3 písmen) aj bez diakritiky; jediná položka sa vyberie sama
        let cast = hladaj_obce(ZOZNAM, "ilin", "SK", 10);
        assert_eq!(cast.iter().map(ObecZoznamu::popis).collect::<Vec<_>>(), ["Žilina (Žilinský kraj)"]);
        assert_eq!(vyber_v_ponuke(&cast, "ilin"), Some(0));
        assert_eq!(hladaj_obce(ZOZNAM, "ŽILÍN", "SK", 10).len(), 1, "s diakritikou aj veľkými písmenami");
        assert!(hladaj_obce(ZOZNAM, "il", "SK", 10).is_empty(), "2 písmená – len začiatok mena");
        assert_eq!(vyber_v_ponuke(&ponuka, "Trnava"), None, "viacznačné sa samo nevyberie");
        assert_eq!(vyber_v_ponuke(&ponuka, "Trnava (Trnavský kraj)"), Some(0));
        let bystr = hladaj_obce(OBCE, "bystr", "SK", NAJVIAC_PONUKA);
        let i = |m: &str| bystr.iter().position(|o| o.obec.starts_with(m));
        assert!(i("Banská Bystrica").is_some(), "časť mena kdekoľvek");
        assert!(i("Bystr").unwrap() < i("Banská Bystrica").unwrap(), "začiatok mena pred časťou");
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

    // -----------------------------------------------------------------------------------------------------------
    // H370
    // -----------------------------------------------------------------------------------------------------------

    fn hodnoty(p: &[(&'static str, &str)]) -> Hodnoty {
        let mut h = Hodnoty::default();
        for (k, v) in p {
            h.nastav(k, v);
        }
        h
    }

    /// **H370 – jedna hodnota, dve miesta:** polia IPTV hlavnej záložky sú polia karty Setup (na kartu, heslo
    /// skryté); zrkadlenie dvojice sa po jednom kroku zastaví (model EN_CHANGE okna); DPAPI uloží tú istú hodnotu.
    #[test]
    fn h370_synchronizacia_iptv() {
        use crate::nastavenie_krabicky::POLIA;
        let k: Vec<usize> = (0..3).map(|i| pole_setup_iptv(i).expect("pole IPTV na karte Setup")).collect();
        assert_eq!(k.iter().map(|&i| POLIA[i].id).collect::<Vec<_>>(), POLIA_IPTV);
        assert!(k.iter().all(|&i| POLIA[i].na_kartu && POLIA[i].sekcia == POLIA[k[0]].sekcia));
        assert!(POLIA[k[2]].tajne, "heslo IPTV je skryté");
        assert_eq!(pole_setup_iptv(3), None);
        // model okna: [hlavná záložka, karta Setup]; EN_CHANGE po každom nastavení textu
        fn zmen(polia: &mut [String; 2], ktore: usize, t: &str) -> usize {
            polia[ktore] = t.to_string();
            let (mut z, mut krokov) = (ktore, 0);
            while let Some(n) = zrkadli(&polia[z], &polia[1 - z]) {
                krokov += 1;
                assert!(krokov < 10, "zrkadlenie sa nezastavilo");
                polia[1 - z] = n;
                z = 1 - z;
            }
            krokov
        }
        let mut polia = [String::new(), String::new()];
        assert_eq!(zmen(&mut polia, 0, "http://iptv.example:8080"), 1);
        assert_eq!(polia[1], "http://iptv.example:8080");
        assert_eq!(zmen(&mut polia, 1, "http://iptv.example:9090"), 1);
        assert_eq!(polia[0], "http://iptv.example:9090");
        zmen(&mut polia, 0, "");
        assert_eq!(polia, [String::new(), String::new()]);
        assert_eq!(zrkadli("a", "a"), None);
        // hlavná záložka nad kartou Setup; prázdne pole = bez hodnoty; ostatné polia ostanú
        let setup =
            hodnoty(&[("iptv_adresa", "http://stare.example"), ("iptv_meno", "stary"), ("tmdb", "t")]);
        let iptv = ["http://iptv.example:8080".to_string(), String::new(), "h".to_string()];
        let h = s_iptv(&setup, &iptv);
        assert_eq!(h.hodnota("iptv_adresa"), Some("http://iptv.example:8080"));
        assert_eq!(h.hodnota("iptv_meno"), None);
        assert_eq!(h.hodnota("iptv_heslo"), Some("h"));
        assert_eq!(h.hodnota("tmdb"), Some("t"));
        // DPAPI (nastavenia_pc) uloží a načíta tie isté hodnoty
        let spat = crate::nastavenia_pc::z_textu(&crate::nastavenia_pc::text_ulozenia(&h).unwrap());
        for id in POLIA_IPTV {
            assert_eq!(spat.hodnota(id), h.hodnota(id), "{id}");
        }
    }

    /// **H370:** obraz pre používateľa berie IPTV z hlavnej záložky a S3 z okna; Wi-Fi nie.
    #[test]
    fn h370_obraz_pouzivatela_iptv_z_hlavnej() {
        let setup =
            hodnoty(&[("iptv_adresa", "http://stare.example"), ("wifi", "Domov"), ("wifi_heslo", "x")]);
        let iptv = ["http://iptv.example:8080".to_string(), "m".to_string(), "h".to_string()];
        let h = hodnoty_obrazu_pouzivatela(&s_iptv(&setup, &iptv), "server.example:8096").unwrap();
        let t = crate::nastavenie_krabicky::text_tokenov(&h).unwrap().unwrap();
        assert!(t.contains("iptv_adresa=http://iptv.example:8080\r\n"), "{t}");
        assert!(t.contains("iptv_meno=m\r\n") && t.contains("iptv_heslo=h\r\n"));
        assert!(t.contains("s3_adresa=http://server.example:8096\r\n"));
        assert!(!t.contains("stare.example") && !t.contains("Domov"), "{t}");
        assert!(t.contains("wifi=\r\n") && t.contains("wifi_heslo=\r\n"), "Wi-Fi prázdne: {t}");
        assert!(hodnoty_obrazu_pouzivatela(&setup, "ftp://zle").is_err());
    }

    /// **H370:** `pocasie_obec` karty Setup sa do obrazu pre používateľa ani na kľúč u používateľa nedostane (platí len
    /// obec hlavnej záložky – POLOHA.TXT); pri bežnom zápise karty ostáva ako doteraz.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h370_obec_setup_nejde_do_obrazu_pouzivatela() {
        use crate::nastavenie_krabicky::SUBOR_TOKENOV;
        let setup = hodnoty(&[("pocasie_obec", "Žilina"), ("iptv_adresa", "http://iptv.example:8080")]);
        let h = hodnoty_obrazu_pouzivatela(&setup, "").unwrap();
        assert_eq!(h.hodnota("pocasie_obec"), None);
        let t = crate::nastavenie_krabicky::text_tokenov(&h).unwrap().unwrap();
        assert!(t.contains("pocasie_obec=\r\n") && !t.contains("Žilina"), "{t}");
        // bežný zápis karty: bez obce hlavnej záložky ostáva obec karty Setup (ako doteraz)
        assert_eq!(hodnoty_kluca(&setup, "", None).unwrap().hodnota("pocasie_obec"), Some("Žilina"));
        // zápis kľúča: u používateľa bez obce karty Setup z okna, inak ako doteraz
        let d = std::env::temp_dir().join(format!("sadic-h370-kluc-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let obraz = "iptv_adresa=http://iptv.example:8080\r\npocasie_obec=Brno\r\n";
        for (sklenik, pouzivatel) in [("meno=a\nrezim=pouzivatel\n", true), ("meno=a\n", false)] {
            for okno in [hodnoty(&[("pocasie_obec", "Žilina")]), Hodnoty::default()] {
                std::fs::write(d.join("SKLENIK.TXT"), sklenik).unwrap();
                std::fs::write(d.join(SUBOR_TOKENOV), obraz).unwrap();
                zapis_na_kluc(&d, crate::texty::Jazyk::Sk, &okno, None).unwrap();
                let t = std::fs::read_to_string(d.join(SUBOR_TOKENOV)).unwrap();
                if pouzivatel {
                    // H372: obec karty Setup z okna nie; obec obrazu ostane, keď okno obec nezapíše (prázdne pole)
                    assert!(!t.contains("Žilina") && t.contains("pocasie_obec=Brno"), "{t}");
                    assert!(t.contains("iptv_adresa=http://iptv.example:8080"), "IPTV z obrazu ostane: {t}");
                } else {
                    // kľúč vlastníka: súbor z okna (s obcou karty Setup) alebo pôvodný, keď okno nič nemá
                    assert!(t.contains("pocasie_obec=Žilina") || t == obraz, "{t}");
                }
            }
        }
        // kľúč u používateľa, obraz bez obce a okno len s obcou karty Setup – súbor obrazu ostane celý
        let bez_obce = "iptv_adresa=http://iptv.example:8080\r\n";
        std::fs::write(d.join("SKLENIK.TXT"), "rezim=pouzivatel\n").unwrap();
        std::fs::write(d.join(SUBOR_TOKENOV), bez_obce).unwrap();
        zapis_na_kluc(&d, crate::texty::Jazyk::Sk, &hodnoty(&[("pocasie_obec", "Žilina")]), None).unwrap();
        assert_eq!(std::fs::read_to_string(d.join(SUBOR_TOKENOV)).unwrap(), bez_obce);
        let _ = std::fs::remove_dir_all(&d);
    }

    // -----------------------------------------------------------------------------------------------------------
    // H372
    // -----------------------------------------------------------------------------------------------------------

    /// `API-TOKENY.TXT` na kľúči po celej ceste skúšky H372 – ten istý súbor prečíta skúška krabičky
    /// (`api_tokeny::skusky::h372_s3_adresa_z_obrazu_pouzivatela`).
    const H372_NA_KLUCI: &str = include_str!("../../klic/data/skuska-h372-api-tokeny.txt");

    /// Obraz u používateľa ako po „Pre používateľa“ (H370: S3 `https://example.org` bez portu, IPTV Xtream z hlavnej
    /// záložky, obec Žilina, jazyk cs, hlásenia áno) a jeho nastavenia na predvyplnenie okna.
    fn h372_obraz() -> (std::io::Cursor<Vec<u8>>, crate::obraz_pouzivatela::ZObrazu) {
        use crate::obraz_pouzivatela as op;
        let mut f = std::io::Cursor::new(sklenik_karta::skusobny_obraz(80));
        let iptv =
            ["http://iptv.example:8080".to_string(), "pouzivatel".to_string(), "heslo-iptv-77".to_string()];
        let setup = s_iptv(&hodnoty(&[("pocasie_obec", "Brno"), ("wifi", "Domov")]), &iptv);
        let h = hodnoty_obrazu_pouzivatela(&setup, "https://example.org").unwrap();
        let t = crate::nastavenie_krabicky::text_tokenov(&h).unwrap().unwrap();
        let obec = vyber_obce(OBCE, "Žilina (Žilinský kraj)").unwrap();
        let volby = op::Volby {
            hlasenia_von: true,
            jazyk: Some("cs".into()),
            poloha: obec.poloha(),
            ..Default::default()
        };
        op::uprav(&mut f, Some(&t), None, &volby, 1_797_000_000).unwrap();
        let z = op::nacitaj_z_obrazu(&mut f).expect("obraz u používateľa");
        (f, z)
    }

    /// „Zapísať“ obrazu na kľúč a Windows pripojí 1. oddiel: súbory 1. oddielu do priečinka `d` (SKLENIK.TXT ako ho
    /// zapíše Zapisovač – nastavenie okna s režimom z obrazu, `vykonaj_s`).
    fn h372_zapis_obrazu(f: &mut std::io::Cursor<Vec<u8>>, d: &Path, n: &mut sklenik_karta::Nastavenie) {
        let _ = std::fs::remove_dir_all(d);
        std::fs::create_dir_all(d).unwrap();
        let sklenik = sklenik_karta::citaj_nastavenie(f).unwrap();
        crate::obraz_pouzivatela::prenes_rezim(n, Some(&sklenik));
        std::fs::write(d.join("SKLENIK.TXT"), n.text()).unwrap();
        let tok = sklenik_karta::citaj_subor(f, "API-TO~1.TXT").unwrap();
        std::fs::write(d.join(crate::nastavenie_krabicky::SUBOR_TOKENOV), tok).unwrap();
        let pol = sklenik_karta::citaj_subor(f, SUBOR_POLOHY).unwrap();
        std::fs::write(d.join(SUBOR_POLOHY), pol).unwrap();
        let bal = sklenik_karta::citaj_subor(f, crate::obraz_pouzivatela::SUBOR_DOMOVA).unwrap();
        std::fs::write(d.join(crate::obraz_pouzivatela::SUBOR_DOMOVA), bal).unwrap();
    }

    /// **H372 – zásada vlastníka:** pri zápise kľúča z obrazu u používateľa prázdne alebo nezmenené pole okna
    /// **neprepíše nič** z obrazu – S3, IPTV (adresa, meno, heslo), obec (POLOHA.TXT aj `pocasie_obec=`), jazyk,
    /// hlásenia ani ďalšie tokeny; hodnoty z DPAPI na karte Setup tiež nie. Prepíše sa len zmenené pole.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h372_nic_neprepise_prazdne() {
        use crate::nastavenie_krabicky::SUBOR_TOKENOV;
        use crate::obraz_pouzivatela as op;
        let (mut f, z) = h372_obraz();
        assert_eq!(z.s3_adresa.as_deref(), Some("https://example.org"), "S3 HTTPS bez portu v obraze");
        assert_eq!(z.polia, ["s3_adresa", "iptv_adresa", "iptv_meno", "iptv_heslo"]);
        assert!(z.iptv && z.hlasenia_von && z.jazyk == "cs" && z.poloha.is_some());
        let tokeny_obrazu =
            String::from_utf8(sklenik_karta::citaj_subor(&mut f, "API-TO~1.TXT").unwrap()).unwrap();
        // okno: karta Setup z DPAPI s inými hodnotami (aj S3 a IPTV), pole Server S3 prázdne, obec prázdna, nič
        // nezmenené; Jazyk a hlásenia predvyplnené z obrazu
        let dpapi = hodnoty(&[
            ("s3_adresa", "http://192.0.2.1:1"),
            ("iptv_adresa", "http://ine.example"),
            ("iptv_meno", "iny"),
            ("iptv_heslo", "ine-heslo"),
            ("pocasie_obec", "Trnava"),
        ]);
        let nic = |_: &str| false;
        let okno = |s3: &str, zmenene: &dyn Fn(&str) -> bool| {
            let h = hodnoty_kluca(&iptv_z_obrazu(&dpapi, true), s3, None).unwrap();
            ponechaj_z_obrazu(&crate::nastavenie_krabicky::bez_wifi(&h), &z.polia, zmenene)
        };
        // pole Server S3: prázdne ani predvyplnené (= obraz) nie je zmena, iná adresa áno
        assert!(!s3_zmenena("", z.s3_adresa.as_deref()));
        assert!(!s3_zmenena(" HTTPS://example.org ", z.s3_adresa.as_deref()));
        assert!(s3_zmenena("https://ine.example", z.s3_adresa.as_deref()));
        let d = std::env::temp_dir().join(format!("sadic-h372-kluc-{}", std::process::id()));
        let mut n = sklenik_karta::Nastavenie::z_argumentov(
            [format!("jazyk={}", op::jazyk_zapisu("sk", false, Some(&z)))].iter().map(String::as_str),
        )
        .unwrap();
        n.hlasenia_von = Some(z.hlasenia_von);
        h372_zapis_obrazu(&mut f, &d, &mut n);
        let poloha_obrazu = std::fs::read(d.join(SUBOR_POLOHY)).unwrap();
        let h = okno("", &nic);
        // z DPAPI ostane len obec karty Setup – na kľúč u používateľa nejde (H370)
        assert_eq!(h.vyplnene(), ["pocasie_obec"]);
        assert!(bez_obce_setup(&h).vyplnene().is_empty(), "nič nezmenené – nič z okna");
        zapis_na_kluc(&d, crate::texty::Jazyk::Sk, &h, None).unwrap();
        assert_eq!(
            std::fs::read_to_string(d.join(SUBOR_TOKENOV)).unwrap(),
            tokeny_obrazu,
            "súbor obrazu ostane"
        );
        assert_eq!(std::fs::read(d.join(SUBOR_POLOHY)).unwrap(), poloha_obrazu, "obec z obrazu ostane");
        let sk = sklenik_karta::NastavenieZariadenia::z_textu(
            &std::fs::read_to_string(d.join("SKLENIK.TXT")).unwrap(),
        )
        .0;
        assert!(
            sk.pouzivatel && sk.hlasenia_von == Some(true) && sk.jazyk.as_deref() == Some("cs"),
            "{sk:?}"
        );
        // predvyplnené pole Server S3 (= obraz) tiež nie je zmena
        assert!(bez_obce_setup(&okno("https://example.org", &nic)).vyplnene().is_empty());
        // nový token, ktorý obraz nemá, sa doplní; obraz ostane
        let mut s_tmdb = okno("", &nic);
        s_tmdb.nastav("tmdb", "0123456789abcdef0123456789abcdef");
        zapis_na_kluc(&d, crate::texty::Jazyk::Sk, &s_tmdb, None).unwrap();
        let t = std::fs::read_to_string(d.join(SUBOR_TOKENOV)).unwrap();
        assert!(t.contains("\r\ntmdb=0123456789abcdef0123456789abcdef\r\n"), "{t}");
        for r in tokeny_obrazu.lines().filter(|r| r.contains("=") && !r.ends_with('=') && !r.starts_with('#'))
        {
            assert!(t.contains(r), "z obrazu ostane {r}: {t}");
        }
        // zmenené pole Server S3 prepíše len S3; IPTV ostane z obrazu
        h372_zapis_obrazu(&mut f, &d, &mut n);
        let h = okno("https://ine.example", &|id| id == "s3_adresa");
        assert_eq!(bez_obce_setup(&h).vyplnene(), ["s3_adresa"]);
        zapis_na_kluc(&d, crate::texty::Jazyk::Sk, &h, None).unwrap();
        let t = std::fs::read_to_string(d.join(SUBOR_TOKENOV)).unwrap();
        assert!(
            t.contains("s3_adresa=https://ine.example\r\n") && t.contains("iptv_meno=pouzivatel\r\n"),
            "{t}"
        );
        // zmenené IPTV na karte Setup prepíše IPTV
        h372_zapis_obrazu(&mut f, &d, &mut n);
        let h = ponechaj_z_obrazu(&dpapi, &z.polia, &|id| id.starts_with("iptv_"));
        assert_eq!(h.hodnota("s3_adresa"), None, "S3 z DPAPI nezmenené – obraz ostane");
        zapis_na_kluc(&d, crate::texty::Jazyk::Sk, &bez_obce_setup(&h), None).unwrap();
        let t = std::fs::read_to_string(d.join(SUBOR_TOKENOV)).unwrap();
        assert!(t.contains("iptv_meno=iny\r\n") && t.contains("s3_adresa=https://example.org\r\n"), "{t}");
        // obec: prázdne pole – `pocasie_obec=` staršieho obrazu ostane; zadaná obec – POLOHA.TXT a bez nej
        std::fs::write(
            d.join(SUBOR_TOKENOV),
            "iptv_adresa=http://iptv.example:8080\r\npocasie_obec=Brno\r\n",
        )
        .unwrap();
        zapis_na_kluc(&d, crate::texty::Jazyk::Sk, &s_tmdb, None).unwrap();
        assert!(std::fs::read_to_string(d.join(SUBOR_TOKENOV)).unwrap().contains("pocasie_obec=Brno"));
        let o = vyber_obce(OBCE, "Brno").unwrap();
        zapis_na_kluc(&d, crate::texty::Jazyk::Sk, &Hodnoty::default(), Some(&o)).unwrap();
        let t = std::fs::read_to_string(d.join(SUBOR_TOKENOV)).unwrap();
        assert!(!t.contains("Brno") && t.contains("iptv_adresa=http://iptv.example:8080"), "{t}");
        // súbor obrazu na kľúči sa nedá prečítať (tu priečinok s tým menom) – neprepíše sa, chyba
        std::fs::remove_file(d.join(SUBOR_TOKENOV)).unwrap();
        std::fs::create_dir(d.join(SUBOR_TOKENOV)).unwrap();
        assert!(zapis_na_kluc(&d, crate::texty::Jazyk::Sk, &s_tmdb, None).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H372 – celá cesta S3 `https://` bez portu:** „Pre používateľa“ s `https://example.org` → „Zapísať“ s prázdnym
    /// poľom Server S3 (a karta Setup z DPAPI) → obsah 1. oddielu kľúča = súbor, ktorý skúška krabičky prenesie do S3
    /// (`klic`: `h372_s3_adresa_z_obrazu_pouzivatela` – S3 potom má server a ukáže párovanie).
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h372_s3_https_cela_cesta() {
        use crate::nastavenie_krabicky::SUBOR_TOKENOV;
        let (mut f, z) = h372_obraz();
        let d = std::env::temp_dir().join(format!("sadic-h372-cesta-{}", std::process::id()));
        let mut n = sklenik_karta::Nastavenie::z_argumentov(["jazyk=cs"].into_iter()).unwrap();
        h372_zapis_obrazu(&mut f, &d, &mut n);
        // okno po pretiahnutí obrazu: pole Server S3 vymazané, Setup z DPAPI (iný server), nič nezmenené
        let dpapi = hodnoty(&[("s3_adresa", "http://192.0.2.1:1"), ("iptv_adresa", "http://ine.example")]);
        let h = hodnoty_kluca(&iptv_z_obrazu(&dpapi, z.iptv), "", None).unwrap();
        let h = ponechaj_z_obrazu(&h, &z.polia, &|id| {
            id == "s3_adresa" && s3_zmenena("", z.s3_adresa.as_deref())
        });
        zapis_na_kluc(&d, crate::texty::Jazyk::Cs, &h, None).unwrap();
        let t = std::fs::read_to_string(d.join(SUBOR_TOKENOV)).unwrap();
        assert!(t.contains("\r\ns3_adresa=https://example.org\r\n"), "{t}");
        assert_eq!(
            t.replace("\r\n", "\n"),
            H372_NA_KLUCI.replace("\r\n", "\n"),
            "obsah 1. oddielu sa zmenil – aktualizuj sklenik/klic/data/skuska-h372-api-tokeny.txt (číta ho skúška krabičky)"
        );
        // súhrn po zápise (áno/nie, bez hodnôt) a výstraha pred zápisom
        let suhrn = suhrn_kluca(&d);
        assert_eq!(suhrn, SuhrnKluca { jazyk: true, s3: true, iptv: true, obec: true, ikona: true });
        let t = text_suhrnu(crate::texty::Jazyk::Sk, &suhrn);
        assert_eq!(t, "Na kľúči je: jazyk áno · S3 áno · IPTV áno · obec áno · ikona S3 áno");
        assert!(!t.contains("example") && !t.contains("Žilina"));
        assert_eq!(suhrn_kluca(&d.join("nic")), SuhrnKluca::default());
        assert!(vystraha_chyba(crate::texty::Jazyk::Sk, true, true).is_empty());
        let v = vystraha_chyba(crate::texty::Jazyk::Sk, false, false);
        assert!(v.starts_with("⚠ CHÝBA: adresa servera S3, IPTV"), "{v}");
        assert!(vystraha_chyba(crate::texty::Jazyk::En, true, false).contains("MISSING: IPTV"));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Celé číslo konštanty `const MENO: i32 = 694 + POSUN;` zo zdrojového textu (súčet čísel a konštánt).
    fn konstanta(zdroj: &str, meno: &str) -> i32 {
        let r = zdroj.lines().find(|r| r.starts_with(&format!("const {meno}: i32 = "))).expect(meno);
        let v = r.split('=').nth(1).unwrap().trim().trim_end_matches(';');
        v.split('+').map(str::trim).map(|c| c.parse::<i32>().unwrap_or_else(|_| konstanta(zdroj, c))).sum()
    }

    /// Tabuľka rozloženia `meno` zo zdrojového textu `okno.rs`: (prvok, [x, y, šírka, výška]); zoznamy (COMBOBOX) majú
    /// v tabuľke výšku s ponukou – v okne sú vysoké ako riadok (28 bodov).
    fn tabulka_rozlozenia(zdroj: &str, meno: &str) -> Vec<(String, [i32; 4])> {
        let zaciatok = zdroj
            .find(&format!("const {meno}: &[(i32, i32, i32, i32, i32)] = &["))
            .unwrap_or_else(|| panic!("tabuľka {meno}"));
        let tabulka = &zdroj[zaciatok..zaciatok + zdroj[zaciatok..].find("\n];").unwrap()];
        let zoznamy = ["ID_KARTA", "ID_OBEC_VYBER", "ID_JAZYK", "ID_ULOHA", "ID_SYSTEM", "ID_SCHEMA"];
        let mut prvky = Vec::new();
        for r in tabulka.lines().skip(1).map(str::trim).filter(|r| r.starts_with('(')) {
            let c: Vec<&str> =
                r.trim_start_matches('(').trim_end_matches("),").split(',').map(str::trim).collect();
            assert_eq!(c.len(), 5, "{meno}: {r}");
            let n: Vec<i32> = c[1..].iter().map(|x| x.parse().unwrap()).collect();
            let v = if zoznamy.contains(&c[0]) { 28 } else { n[3] };
            prvky.push((c[0].to_string(), [n[0], n[1], n[2], v]));
        }
        prvky
    }

    /// **H389 (nález Fable 23. 12., H370) – rozloženia okna Zapisovača bez okna** (okno len vo Windows): hlavná záložka
    /// a všetky úlohy rozšíreného režimu – každý prvok vnútri okna (šírka `SIRKA`, výška `VYSKA` alebo
    /// `VYSKA_ROZSIRENA` s posunom `POSUN`), žiadne dva sa neprekrývajú pri 100 %, 125 %, 150 %, 175 % a 200 % (rovnaké
    /// zaokrúhlenie ako `skaluj` – nadol) a **okno má najviac 640 bodov** (pri 150 % na obrazovke 1920 × 1080 sa
    /// zmestí aj s lištou okna). Na hlavnej záložke je len to, čo treba pri bežnom zápise; meno, Wi-Fi, server
    /// zberača, zachovanie, 1 GiB, hybrid a obrazy sú v rozšírenom režime. Poradie tabulátora (poradie vytvorenia
    /// polí) ide zhora nadol.
    #[test]
    fn h389_rozlozenia_bez_prekrytia_do_640() {
        let zdroj = include_str!("okno.rs");
        let (sirka, posun) = (konstanta(zdroj, "SIRKA"), konstanta(zdroj, "POSUN"));
        let (vyska, rozsirena, setup) =
            (konstanta(zdroj, "VYSKA"), konstanta(zdroj, "VYSKA_ROZSIRENA"), konstanta(zdroj, "VYSKA_SETUP"));
        for (m, v) in [("VYSKA", vyska), ("VYSKA_ROZSIRENA", rozsirena), ("VYSKA_SETUP", setup)] {
            assert!(v <= 640, "{m} = {v} bodov – okno sa pri 150 % na 1920 × 1080 nezmestí (najviac 640)");
        }
        let skaluj = |v: i32, dpi: i32| (v as i64 * dpi as i64 / 96) as i32;
        for (meno, vyska) in [
            ("ROZLOZENIE", vyska),
            ("ROZSIRENE_ZAPIS", rozsirena),
            ("ROZSIRENE_NAPAL", rozsirena),
            ("ROZSIRENE_FORMAT", rozsirena),
            ("ROZSIRENE_KONTROLA", rozsirena),
        ] {
            let prvky = tabulka_rozlozenia(zdroj, meno);
            assert!(prvky.len() >= 14, "{meno}: málo prvkov ({})", prvky.len());
            for id in ["ID_ZAPIS", "ID_ROZSIRENE", "ID_PRIEBEH", "ID_STAV"] {
                assert!(prvky.iter().any(|(p, _)| p == id), "{meno}: {id} chýba");
            }
            for dpi in [96, 120, 144, 168, 192] {
                let r: Vec<(&str, [i32; 4])> = prvky
                    .iter()
                    .map(|(p, [x, y, w, v])| {
                        let (x, y) = (skaluj(*x, dpi), skaluj(*y + posun, dpi));
                        (p.as_str(), [x, y, x + skaluj(*w, dpi), y + skaluj(*v, dpi)])
                    })
                    .collect();
                for (p, [x0, y0, x1, y1]) in &r {
                    assert!(*x0 >= 0 && *y0 >= skaluj(posun, dpi), "{meno}: {p} pri {dpi} DPI");
                    assert!(
                        *x1 <= skaluj(sirka, dpi) && *y1 <= skaluj(vyska, dpi),
                        "{meno}: {p} pretečie okno pri {dpi} DPI"
                    );
                }
                for (i, (a, ra)) in r.iter().enumerate() {
                    for (b, rb) in &r[i + 1..] {
                        let prekryv = ra[0] < rb[2] && rb[0] < ra[2] && ra[1] < rb[3] && rb[1] < ra[3];
                        assert!(!prekryv, "{meno}: {a} a {b} sa prekrývajú pri {dpi} DPI: {ra:?} {rb:?}");
                    }
                }
            }
        }
        // hlavná záložka: len to, čo treba pri bežnom zápise (vlastník 23. 12.)
        let hlavna = tabulka_rozlozenia(zdroj, "ROZLOZENIE");
        let ma = |t: &[(String, [i32; 4])], id: &str| t.iter().any(|(p, _)| p == id);
        for id in [
            "ID_OBRAZ",
            "ID_VYBER",
            "ID_KARTA",
            "ID_OBNOV",
            "ID_JAZYK",
            "ID_S3",
            "ID_IPTV_ADRESA",
            "ID_IPTV_MENO",
            "ID_IPTV_HESLO",
            "ID_OBEC",
            "ID_OBEC_VYBER",
            "219",
            "ID_POUZIVATEL",
            "ID_ZAPIS",
            "ID_PRIEBEH",
            "ID_STAV",
            "ID_ROZSIRENE",
        ] {
            assert!(ma(&hlavna, id), "hlavná záložka: {id} chýba");
        }
        let presunute = [
            "ID_MENO",
            "ID_WIFI",
            "ID_HESLO",
            "ID_ZBERAC",
            "ID_ZACHOVAT",
            "ID_PRVY_1GIB",
            "ID_HYBRID",
            "ID_OBRAZY",
        ];
        let zapis = tabulka_rozlozenia(zdroj, "ROZSIRENE_ZAPIS");
        for id in presunute {
            assert!(!ma(&hlavna, id), "hlavná záložka: {id} má byť v Rozšírené…");
            assert!(ma(&zapis, id), "Rozšírené – zápis: {id} chýba");
        }
        assert!(!ma(&hlavna, "ID_PATA"), "päta na hlavnej záložke nie (je v Rozšírené…)");
        assert!(
            !zdroj.contains("ID_HLASENIA") && !zdroj.contains("ID_PRIBALIT"),
            "hlásenia a pribalenie sú v okne „Pre používateľa“"
        );
        // H370: poradie riadkov – jazyk, S3, IPTV (používateľ a heslo v jednom riadku), obec, nápoveda pod ňou
        let y = |id: &str| hlavna.iter().find(|(p, _)| p == id).unwrap().1[1];
        assert!(y("ID_JAZYK") < y("ID_S3") && y("ID_S3") < y("ID_IPTV_ADRESA"));
        assert!(y("ID_IPTV_ADRESA") < y("ID_IPTV_MENO") && y("ID_IPTV_MENO") == y("ID_IPTV_HESLO"));
        assert!(y("ID_IPTV_HESLO") < y("ID_OBEC") && y("ID_OBEC") < y("219") && y("219") < y("ID_ZAPIS"));
        // poradie tabulátora: polia sa vytvárajú v poradí riadkov zhora nadol (hlavná záložka, potom rozšírené)
        let tvorba = &zdroj[zdroj.find("pub fn spusti(").unwrap()..];
        let poradie = [
            "ID_KARTA);",
            "ID_JAZYK);",
            "ID_S3);",
            "(ID_IPTV_ADRESA, false)",
            "ID_OBEC);",
            "ID_OBEC_VYBER);",
            "(ID_MENO, false)",
            "ID_ZBERAC);",
            "ID_PRVY_1GIB);",
            "ID_ZACHOVAT);",
            "ID_ZAPIS);",
            "ID_POUZIVATEL);",
            "ID_ROZSIRENE);",
        ];
        let miesta: Vec<usize> =
            poradie.iter().map(|p| tvorba.find(p).unwrap_or_else(|| panic!("{p}"))).collect();
        assert!(miesta.windows(2).all(|m| m[0] < m[1]), "poradie tabulátora: {miesta:?}");
        assert!(tvorba.contains("[(ID_IPTV_ADRESA, false), (ID_IPTV_MENO, false), (ID_IPTV_HESLO, true)]"));
        // okno „Pre používateľa“: predvolené voľby – opýtať sa na hlásenia áno, pribaliť áno
        assert!(zdroj.contains("hlasenia: true,\n                pribalit: true,"));
        // H389 (vlastník 23. 12. 20:20): voľba B (S2 + IPTV) až po Vianociach – v okne žiadny prepínač druhu obrazu
        assert!(!zdroj.contains("ID_V_S2"), "prepínač A/B v okne „Pre používateľa“ zatiaľ nie");
    }
}
