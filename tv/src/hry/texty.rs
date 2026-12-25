//! **Texty hier** (H436 a H435; čeština, slovenčina, angličtina) – časť katalógu [`crate::texty`] vo vlastnom
//! súbore; prvý úsek kľúča je vždy `hry`.

/// Katalóg: kľúč, čeština, slovenčina, angličtina.
pub(crate) const KATALOG: &[(&str, &str, &str, &str)] = &[
    // profily obťažnosti – neutrálne mená (kap. 4.3)
    ("hry.profil.pokojne", "Klidné tempo", "Pokojné tempo", "Calm pace"),
    ("hry.profil.zaklad", "Základ", "Základ", "Basic"),
    ("hry.profil.pokrocile", "Pokročilé", "Pokročilé", "Advanced"),
    ("hry.profil.expert", "Expert", "Expert", "Expert"),
    // čas kola
    ("hry.cas.vypnuty", "Bez času", "Bez času", "No time limit"),
    ("hry.cas.normalny", "Běžný čas", "Bežný čas", "Normal time"),
    ("hry.cas.dvojnasobny", "Dvojnásobný čas", "Dvojnásobný čas", "Double time"),
    ("hry.cas.trojnasobny", "Trojnásobný čas", "Trojnásobný čas", "Triple time"),
    // pauza
    ("hry.pauza.nadpis", "Pauza", "Pauza", "Paused"),
    ("hry.pauza.text", "Opravdu skončit hru?", "Naozaj skončiť hru?", "Do you really want to end the game?"),
    ("hry.pauza.pokracovat", "Pokračovat", "Pokračovať", "Continue"),
    ("hry.pauza.skoncit", "Skončit", "Skončiť", "End game"),
];

#[cfg(test)]
mod skusky {
    use super::KATALOG;

    #[test]
    fn katalog_hier() {
        let p = orchidea_pismo::Pismo::stonka();
        for (i, (k, cs, sk, en)) in KATALOG.iter().enumerate() {
            assert!(k.starts_with("hry."), "{k}");
            assert!(KATALOG[i + 1..].iter().all(|(d, ..)| d != k), "{k} dvakrát");
            for t in [cs, sk, en] {
                assert!(!t.is_empty(), "{k}");
                assert!(
                    t.chars().all(|c| c.is_whitespace() || c == '{' || c == '}' || p.ma(c)),
                    "{k}: znak mimo písma"
                );
            }
        }
        let zdroje = [include_str!("profil.rs"), include_str!("casovac.rs"), include_str!("ramec.rs")];
        for (k, ..) in KATALOG {
            assert!(zdroje.iter().any(|z| z.contains(&format!("\"{k}\""))), "kľúč {k} sa v kóde nepoužíva");
        }
    }
}
