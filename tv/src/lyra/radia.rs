//! **LÝRA – Rádiá** (H430, vlákno D): texty záložky Rádiá. Stanice a skupiny dodáva hostiteľ (KLÍČ, zoznam
//! z balíka `lyra-radia`) ako položky [`super::Polozka`] – skupiny ako priečinky, stanice ako
//! [`super::DruhPolozky::Stanica`]; tu sú len ich mená a druhý údaj riadku v jazyku obrazovky.

use crate::texty::{self, Jazyk};

/// Kód priečinka Obľúbené (skupiny majú kódy zo zoznamu staníc: `sk`, `cz`, `vazna` …).
pub const OBLUBENE: &str = "oblubene";
/// Kód priečinka Témy (v ňom skupiny podľa témy).
pub const TEMY: &str = "temy";

/// Meno priečinka skupiny v jazyku `j`; neznámy kód = kód sám (novšia verzia zoznamu).
pub fn nazov_skupiny(j: Jazyk, kod: &str) -> String {
    let kluc = match kod {
        OBLUBENE => "lyra.radia.oblubene",
        TEMY => "lyra.radia.temy",
        "sk" => "lyra.radia.skupina.sk",
        "cz" => "lyra.radia.skupina.cz",
        "vazna" => "lyra.radia.skupina.vazna",
        "jazz" => "lyra.radia.skupina.jazz",
        "relax" => "lyra.radia.skupina.relax",
        "detske" => "lyra.radia.skupina.detske",
        "spravy" => "lyra.radia.skupina.spravy",
        "vesmir" => "lyra.radia.skupina.vesmir",
        "svet" => "lyra.radia.skupina.svet",
        "pop" => "lyra.radia.skupina.pop",
        _ => return kod.to_string(),
    };
    texty::text(j, kluc).to_string()
}

/// Druhý údaj riadku stanice: „naposledy · obľúbená · AAC 192 kb/s · kvalita 5 z 5“ (`format` = formát a tok,
/// `kvalita` 1–5).
pub fn popis_stanice(j: Jazyk, format: &str, kvalita: u8, naposledy: bool, oblubena: bool) -> String {
    let mut casti: Vec<String> = Vec::new();
    if naposledy {
        casti.push(texty::text(j, "lyra.radia.naposledy").to_string());
    }
    if oblubena {
        casti.push(texty::text(j, "lyra.radia.oblubena").to_string());
    }
    casti.push(texty::text_s(
        j,
        "lyra.radia.popis",
        &[("format", format), ("n", &kvalita.clamp(1, 5).to_string())],
    ));
    casti.join(" · ")
}

/// H433: riadok prepínača ladenia v koreni Rádií (platí pre hudbu aj rádiá LÝRY).
pub fn nazov_ladenia(j: Jazyk, zapnute: bool) -> String {
    texty::text(j, if zapnute { "lyra.radia.ladenie_zap" } else { "lyra.radia.ladenie_vyp" }).to_string()
}

/// H433: druhý údaj riadku prepínača ladenia.
pub fn popis_ladenia(j: Jazyk) -> String {
    texty::text(j, "lyra.radia.ladenie_popis").to_string()
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn mena_skupin_a_popis() {
        assert_eq!(nazov_skupiny(Jazyk::Sk, "vazna"), "Vážna hudba");
        assert_eq!(nazov_skupiny(Jazyk::Cs, OBLUBENE), "Oblíbené");
        assert_eq!(nazov_skupiny(Jazyk::En, TEMY), "Topics");
        assert_eq!(nazov_skupiny(Jazyk::Sk, "nova-tema"), "nova-tema");
        assert_eq!(popis_stanice(Jazyk::Sk, "AAC 192 kb/s", 5, false, false), "AAC 192 kb/s · kvalita 5 z 5");
        assert_eq!(
            popis_stanice(Jazyk::Sk, "MP3 128 kb/s", 3, true, true),
            "naposledy · obľúbená · MP3 128 kb/s · kvalita 3 z 5"
        );
        assert_eq!(popis_stanice(Jazyk::En, "HLS", 9, false, false), "HLS · quality 5 of 5");
    }
}
