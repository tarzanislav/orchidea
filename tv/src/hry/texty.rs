//! **Texty hier** (H436 a H435; čeština, slovenčina, angličtina) – časť katalógu [`crate::texty`] vo vlastnom
//! súbore; prvý úsek kľúča je vždy `hry`.

/// Katalóg: kľúč, čeština, slovenčina, angličtina.
pub(crate) const KATALOG: &[(&str, &str, &str, &str)] = &[
    // kategórie záložky Hry (kap. 4.2)
    ("hry.kategoria.hudba", "Hudba", "Hudba", "Music"),
    ("hry.kategoria.jazyky", "Jazyky", "Jazyky", "Languages"),
    ("hry.kategoria.matematika", "Matematika", "Matematika", "Maths"),
    ("hry.kategoria.zemepis", "Zeměpis", "Zemepis", "Geography"),
    ("hry.kategoria.logika", "Logika", "Logika", "Logic"),
    ("hry.kategoria.informatika", "Informatika", "Informatika", "Computing"),
    ("hry.kategoria.veda", "Věda a bezpečnost", "Veda a bezpečnosť", "Science and safety"),
    ("hry.kyberbezpecnost.nazov", "Kyberbezpečnost", "Kyberbezpečnosť", "Cyber safety"),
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
    // kvíz (spoločné kolo)
    (
        "hry.kviz.napoveda_uvod",
        "OK – začít · Zpět – odejít",
        "OK – začať · Späť – odísť",
        "OK – start · Back – leave",
    ),
    (
        "hry.kviz.napoveda_kolo",
        "šipky nebo 1–4 – odpověď · OK – vybrat · Zpět – pauza",
        "šípky alebo 1–4 – odpoveď · OK – vybrať · Späť – pauza",
        "arrows or 1–4 – answer · OK – choose · Back – pause",
    ),
    ("hry.kviz.napoveda_vyhodnotenie", "OK – další", "OK – ďalej", "OK – next"),
    (
        "hry.kviz.napoveda_vysledok",
        "OK – znovu · Zpět – odejít",
        "OK – znova · Späť – odísť",
        "OK – play again · Back – leave",
    ),
    ("hry.kviz.body", "Body: {body}", "Body: {body}", "Score: {body}"),
    ("hry.kviz.pravda", "Pravda", "Pravda", "True"),
    ("hry.kviz.nepravda", "Nepravda", "Nepravda", "False"),
    ("hry.kviz.spravne", "Správně: {n} z {spolu}", "Správne: {n} z {spolu}", "Correct: {n} of {spolu}"),
    ("hry.kviz.pochvala3", "Výborně!", "Výborne!", "Excellent!"),
    ("hry.kviz.pochvala2", "Velmi dobře!", "Veľmi dobre!", "Very good!"),
    ("hry.kviz.pochvala1", "Dobře, jde ti to!", "Dobre, ide ti to!", "Good, you are getting it!"),
    (
        "hry.kviz.pochvala0",
        "Dobrý začátek – zkus to znovu!",
        "Dobrý začiatok – skús to znova!",
        "A good start – try again!",
    ),
    // kvíz zo sady otázok (vstavanej alebo učiteľa)
    ("hry.sada.bez_nazvu", "Kvíz", "Kvíz", "Quiz"),
    (
        "hry.sada.pravidla",
        "Přečti si otázku a vyber správnou odpověď šipkami a OK, nebo číslicí. Po každé odpovědi uvidíš vysvětlení.",
        "Prečítaj si otázku a vyber správnu odpoveď šípkami a OK, alebo číslicou. Po každej odpovedi uvidíš vysvetlenie.",
        "Read the question and choose the right answer with the arrows and OK, or with a digit. After each answer you will see why.",
    ),
    // Rýchlopočty (H436, kap. 2.4)
    ("hry.rychlopocty.nazov", "Rychlopočty", "Rýchlopočty", "Quick maths"),
    (
        "hry.rychlopocty.pravidla",
        "Spočítej příklad a vyber správný výsledek. Odpověď vybereš šipkami a OK, nebo číslicí 1 až 4. Po každé odpovědi uvidíš, jak se to počítá.",
        "Vypočítaj príklad a vyber správny výsledok. Odpoveď vyberieš šípkami a OK, alebo číslicou 1 až 4. Po každej odpovedi uvidíš, ako sa to počíta.",
        "Work out the sum and choose the right result. Choose with the arrows and OK, or with the digits 1 to 4. After each answer you will see how it is worked out.",
    ),
    (
        "hry.rychlopocty.poradie",
        "Nejdřív násobení: {nasobenie}, potom sčítání: {scitanie}.",
        "Najprv násobenie: {nasobenie}, potom sčítanie: {scitanie}.",
        "Multiplication first: {nasobenie}, then addition: {scitanie}.",
    ),
    (
        "hry.rychlopocty.zatvorky",
        "Nejdřív závorka: {zatvorka}, potom násobení: {nasobenie}.",
        "Najprv zátvorka: {zatvorka}, potom násobenie: {nasobenie}.",
        "Brackets first: {zatvorka}, then multiplication: {nasobenie}.",
    ),
    (
        "hry.rychlopocty.stvorec",
        "Druhá mocnina čísla {a} = ?",
        "Druhá mocnina čísla {a} = ?",
        "{a} squared = ?",
    ),
    ("hry.rychlopocty.mocnina2", "2 na {e} = ?", "2 na {e} = ?", "2 to the power of {e} = ?"),
    // Klaviatúra (H435)
    ("hry.klaviatura.nazov", "Klaviatura", "Klaviatúra", "Piano keys"),
    (
        "hry.klaviatura.pravidla",
        "Zahraj melodii na klávesách. Svítí klávesa, která je na řadě, nad ní je její tvar. Hraje se klávesnicí USB nebo ovladačem.",
        "Zahraj melódiu na klávesoch. Svieti kláves, ktorý je na rade, nad ním je jeho tvar. Hrá sa USB klávesnicou alebo ovládačom.",
        "Play the melody on the keys. The key whose turn it is lights up, with its shape above it. Play with a USB keyboard or the remote.",
    ),
    (
        "hry.klaviatura.napoveda_uvod",
        "šipky – volba · OK – začít · Zpět – odejít",
        "šípky – voľba · OK – začať · Späť – odísť",
        "arrows – choose · OK – start · Back – leave",
    ),
    ("hry.klaviatura.skladba", "Skladba: {nazov}", "Skladba: {nazov}", "Song: {nazov}"),
    ("hry.klaviatura.profil", "Profil: {profil}", "Profil: {profil}", "Level: {profil}"),
    ("hry.klaviatura.styl", "Styl: {styl}", "Štýl: {styl}", "Style: {styl}"),
    ("hry.klaviatura.styl_majak", "Maják", "Maják", "Beacon"),
    ("hry.klaviatura.styl_dazd", "Déšť not", "Dážď nôt", "Note rain"),
    ("hry.klaviatura.rychlost", "Rychlost: {p} %", "Rýchlosť: {p} %", "Speed: {p} %"),
    ("hry.klaviatura.mena", "Jména tónů: {ano}", "Mená tónov: {ano}", "Note names: {ano}"),
    ("hry.klaviatura.zacat", "Začít hrát", "Začať hrať", "Start playing"),
    ("hry.ano", "ano", "áno", "on"),
    ("hry.nie", "ne", "nie", "off"),
    (
        "hry.klaviatura.napoveda_kolo",
        "šipky – klávesa · OK – zahrát · Zpět – pauza",
        "šípky – kláves · OK – zahrať · Späť – pauza",
        "arrows – key · OK – play · Back – pause",
    ),
    (
        "hry.klaviatura.napoveda_vysledok",
        "OK – znovu · Zpět – odejít",
        "OK – znova · Späť – odísť",
        "OK – play again · Back – leave",
    ),
    ("hry.klaviatura.body", "Body: {body}", "Body: {body}", "Score: {body}"),
    ("hry.klaviatura.seria", "Nejdelší série: {n}", "Najdlhšia séria: {n}", "Longest streak: {n}"),
    ("hry.klaviatura.zahrane", "Zahrané tóny: {n}", "Zahrané tóny: {n}", "Notes played: {n}"),
    ("hry.klaviatura.perfektne", "Perfektně", "Perfektne", "Perfect"),
    ("hry.klaviatura.dobre", "Dobře", "Dobre", "Good"),
    ("hry.klaviatura.vedla", "Vedle", "Vedľa", "Miss"),
    ("hry.klaviatura.pochvala3", "Výborně!", "Výborne!", "Excellent!"),
    ("hry.klaviatura.pochvala2", "Velmi dobře!", "Veľmi dobre!", "Very good!"),
    ("hry.klaviatura.pochvala1", "Dobře, jde ti to!", "Dobre, ide ti to!", "Good, you are getting it!"),
    ("hry.klaviatura.pochvala0", "Skvělý začátek!", "Skvelý začiatok!", "A great start!"),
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
        let zdroje = [
            include_str!("profil.rs"),
            include_str!("casovac.rs"),
            include_str!("ramec.rs"),
            include_str!("klaviatura.rs"),
            include_str!("kviz.rs"),
            include_str!("rychlopocty.rs"),
            include_str!("obsah.rs"),
            include_str!("kviz_sady.rs"),
            include_str!("katalog.rs"),
        ];
        for (k, ..) in KATALOG {
            assert!(zdroje.iter().any(|z| z.contains(&format!("\"{k}\""))), "kľúč {k} sa v kóde nepoužíva");
        }
    }
}
