//! **H478 – jedno pravidlo automatiky titulkov** pre film Kinovne (server S3 – priamo aj HLS) a film či diel IPTV
//! (bez servera – vydania HLS `SUBTITLES`, stopy kontajnera). Predtým dve pravidlá: po zmene zvuku H193
//! (`titulky_k_zvuku` – pevne CZ → SK, pri zvuku SK aj vynútené CZ) a pri štarte filmu IPTV H450
//! (`predvolene_titulky_hls` – podľa jazyka krabičky); pri krabici v angličtine dávala zmena na anglický zvuk
//! plné české titulky.
//!
//! Pravidlo (vlastník 25. 12.: „pri prepnutí zvuku na jazyk krabičky (cs/sk) sa samé zapnú titulky „… – vynútené“
//! (Forced) toho jazyka, ak sú; inak titulky vypnúť“; H193 a H450 pre cudzí zvuk):
//! - **domáci zvuk** – jazyk zvuku je medzi jazykmi krabičky ([`domace_jazyky`]: sk → sk, cs; cs → cs, sk; en → en)
//!   → len **vynútené v jazyku zvuku** (radšej bez SDH), inak **vypnuté**;
//! - **cudzí zvuk** a plné titulky dovolené (Inteligentný výber titulkov) → plné titulky v jazykoch krabičky
//!   (radšej bez SDH), potom angličtina, jazyk zvuku, stopa bez jazyka; potom vynútené v jazyku zvuku, inak vypnuté;
//! - cudzí zvuk bez Inteligentného výberu → vynútené v jazyku zvuku, inak vypnuté;
//! - jazyk zvuku nevedno → titulky sa nemenia.

use orchidea_tv::s3::StopaTitulkovOsd;

use super::jazyk_stopy;

/// **H478:** jazyky titulkov krabičky v poradí podľa jazyka obrazovky (ako H450): sk → sk, cs; cs → cs, sk;
/// en → en; iný jazyk → cs, sk.
pub(super) fn domace_jazyky(krabica: &str) -> &'static [&'static str] {
    match krabica {
        "sk" => &["sk", "cs"],
        "en" => &["en"],
        _ => &["cs", "sk"],
    }
}

/// **H478:** jazyk krabičky (obrazovky) pre automatiku titulkov – `sk`, `cs` alebo `en`.
pub(super) fn jazyk_krabicky() -> &'static str {
    match crate::tv_obrazovka::jazyk_karty() {
        orchidea_tv::texty::Jazyk::Sk => "sk",
        orchidea_tv::texty::Jazyk::En => "en",
        _ => "cs",
    }
}

/// **H478:** titulky k jazyku zvuku podľa spoločného pravidla (opis modulu). `plne` = Inteligentný výber titulkov
/// (plné titulky pri cudzom zvuku), `krabica` = jazyk krabičky. `Some(Some(i))` = zapnúť stopu `i`, `Some(None)` =
/// vypnúť, `None` = jazyk zvuku nevedno – titulky ostávajú.
pub(super) fn titulky_k_jazyku_zvuku(
    stopy: &[StopaTitulkovOsd],
    jazyk_zvuku: Option<&str>,
    plne: bool,
    krabica: &str,
) -> Option<Option<usize>> {
    let zvuk = jazyk_stopy(jazyk_zvuku)?;
    let jazyk = |t: &StopaTitulkovOsd| jazyk_stopy(t.jazyk.as_deref());
    // stopa v jazyku `j` (`None` = bez jazyka), radšej bez SDH
    let najdi = |j: Option<&str>, vynutene: bool| {
        [false, true].into_iter().find_map(|sdh| {
            stopy.iter().position(|t| t.vynutene == vynutene && t.sdh == sdh && jazyk(t).as_deref() == j)
        })
    };
    let domace = domace_jazyky(krabica);
    let vynutene_zvuku = najdi(Some(&zvuk), true);
    if domace.contains(&zvuk.as_str()) || !plne {
        return Some(vynutene_zvuku);
    }
    let plne_titulky = domace
        .iter()
        .copied()
        .chain(["en", zvuk.as_str()])
        .find_map(|j| najdi(Some(j), false))
        .or_else(|| najdi(None, false));
    Some(plne_titulky.or(vynutene_zvuku))
}

/// **H478 (H193):** titulky po zmene zvuku ako id stopy OSD – `Some(nové)` (`None` vnútri = vypnúť), `None` = jazyk
/// zvuku nevedno.
pub(super) fn titulky_k_zvuku(
    jazyk_zvuku: Option<&str>,
    stopy: &[StopaTitulkovOsd],
    plne: bool,
    krabica: &str,
) -> Option<Option<String>> {
    let i = titulky_k_jazyku_zvuku(stopy, jazyk_zvuku, plne, krabica)?;
    Some(i.map(|i| stopy[i].id.clone()))
}

/// **H478 (H450):** predvolené titulky HLS pri štarte filmu IPTV – to isté pravidlo; neznámy jazyk zvuku = vypnuté.
pub(super) fn predvolene_titulky_hls(
    stopy: &[StopaTitulkovOsd],
    jazyk_zvuku: Option<&str>,
    inteligentne: bool,
    jazyk_krabicky: &str,
) -> Option<usize> {
    titulky_k_jazyku_zvuku(stopy, jazyk_zvuku, inteligentne, jazyk_krabicky).flatten()
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn stopa(id: &str, jazyk: Option<&str>, sdh: bool, vynutene: bool) -> StopaTitulkovOsd {
        StopaTitulkovOsd { id: id.into(), nazov: None, jazyk: jazyk.map(str::to_string), sdh, vynutene }
    }

    /// **H193 → H478:** cudzí zvuk → plné v jazykoch krabičky (sk: SK → CZ; cs: CZ → SK; en: EN), potom EN, jazyk
    /// zvuku, bez jazyka (radšej bez SDH); domáci zvuk → len vynútené v jazyku zvuku, inak vypnuté (vlastník 25. 12.
    /// – predtým pri zvuku SK vynútené CZ); jazyk zvuku nevedno → nič sa nemení.
    #[test]
    fn h478_automatika_titulkov_k_zvuku() {
        let stopy = [
            stopa("cz_sdh", Some("cze"), true, false),
            stopa("cz", Some("ces"), false, false),
            stopa("cz_n", Some("cze"), false, true),
            stopa("sk", Some("slk"), false, false),
            stopa("sk_n", Some("slo"), false, true),
            stopa("en", Some("eng"), false, false),
            stopa("fr", Some("fre"), false, false),
        ];
        let id = |j: Option<&str>, st: &[StopaTitulkovOsd], k: &str| titulky_k_zvuku(j, st, true, k);
        assert_eq!(
            id(Some("eng"), &stopy, "cs"),
            Some(Some("cz".into())),
            "cudzí zvuk, krabica cs → plné CZ"
        );
        assert_eq!(id(Some("eng"), &stopy, "sk"), Some(Some("sk".into())), "krabica sk → plné SK");
        assert_eq!(id(Some("fre"), &stopy[3..], "cs"), Some(Some("sk".into())), "bez CZ → SK");
        assert_eq!(id(Some("fre"), &stopy[5..], "cs"), Some(Some("en".into())), "bez CZ/SK → EN");
        assert_eq!(id(Some("fre"), &stopy[6..], "cs"), Some(Some("fr".into())), "potom jazyk zvuku");
        assert_eq!(id(Some("cze"), &stopy, "cs"), Some(Some("cz_n".into())), "CZ zvuk → len vynútené CZ");
        assert_eq!(
            id(Some("cze"), &stopy, "sk"),
            Some(Some("cz_n".into())),
            "CZ zvuk na krabici sk – domáci"
        );
        assert_eq!(id(Some("slk"), &stopy, "cs"), Some(Some("sk_n".into())), "SK zvuk → vynútené SK");
        assert_eq!(id(Some("cs"), &stopy[3..], "cs"), Some(None), "CZ zvuk bez vynútených CZ → vypnuté");
        assert_eq!(id(Some("cs"), &stopy[..2], "cs"), Some(None), "bez vynútených → vypnuté");
        assert_eq!(id(Some("ger"), &stopy[..1], "cs"), Some(Some("cz_sdh".into())), "SDH, keď iné CZ nie sú");
        // krabica v angličtine: anglický zvuk je domáci (predtým plné CZ), český cudzí → plné EN
        assert_eq!(id(Some("en"), &stopy, "en"), Some(None), "EN zvuk na krabici en – vynútené EN nie sú");
        assert_eq!(id(Some("cs"), &stopy, "en"), Some(Some("en".into())));
        assert_eq!(id(None, &stopy, "cs"), None, "jazyk zvuku nevedno");
        assert_eq!(id(Some("und"), &stopy, "cs"), None);
        // bez Inteligentného výberu: len vynútené v jazyku zvuku
        assert_eq!(titulky_k_zvuku(Some("eng"), &stopy, false, "cs"), Some(None));
        assert_eq!(titulky_k_zvuku(Some("cze"), &stopy, false, "cs"), Some(Some("cz_n".into())));
    }

    /// **H450 → H478:** predvolené titulky HLS – vypnuté; vynútené v jazyku domáceho zvuku; plné v jazyku krabičky
    /// len pri cudzom zvuku a zapnutom Inteligentnom výbere titulkov; neznámy jazyk zvuku = nič.
    #[test]
    fn h478_predvolene_titulky_hls() {
        let stopy = [
            stopa("", Some("cze"), false, false),
            stopa("", Some("cze"), false, true),
            stopa("", Some("slk"), true, false),
            stopa("", Some("slk"), false, false),
            stopa("", Some("en"), false, false),
        ];
        assert_eq!(
            predvolene_titulky_hls(&stopy, Some("cs"), true, "sk"),
            Some(1),
            "český zvuk: vynútené české"
        );
        assert_eq!(predvolene_titulky_hls(&stopy, Some("ces"), false, "sk"), Some(1), "aj bez nastavenia");
        assert_eq!(
            predvolene_titulky_hls(&stopy, Some("sk"), true, "sk"),
            None,
            "vynútené SK nie sú → vypnuté"
        );
        assert_eq!(predvolene_titulky_hls(&stopy, Some("en"), true, "sk"), Some(3), "plné SK bez SDH");
        assert_eq!(predvolene_titulky_hls(&stopy[..2], Some("en"), true, "sk"), Some(0), "sk nie sú → cs");
        assert_eq!(predvolene_titulky_hls(&stopy, Some("en"), true, "cs"), Some(0));
        assert_eq!(predvolene_titulky_hls(&stopy, Some("en"), false, "sk"), None, "nastavenie nevyberá");
        assert_eq!(
            predvolene_titulky_hls(&stopy, Some("de"), true, "en"),
            Some(4),
            "nemecký zvuk, krabica en"
        );
        assert_eq!(predvolene_titulky_hls(&stopy, None, true, "sk"), None);
        assert_eq!(predvolene_titulky_hls(&stopy, Some("und"), true, "sk"), None);
        assert_eq!(domace_jazyky("sk"), ["sk", "cs"]);
        assert_eq!(domace_jazyky("de"), ["cs", "sk"]);
    }
}
