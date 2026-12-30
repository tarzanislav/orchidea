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
    // riadok voľby profilu v koreni záložky Hry (LÝRA)
    ("hry.profil.riadok", "Profil: {profil}", "Profil: {profil}", "Profile: {profil}"),
    (
        "hry.profil.popis",
        "OK – změnit · platí pro všechny hry",
        "OK – zmeniť · platí pre všetky hry",
        "OK – change · applies to all games",
    ),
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
    // Kde leží obec? (kap. 2.3)
    ("hry.mapa.nazov", "Kde leží obec?", "Kde leží obec?", "Where is the town?"),
    (
        "hry.mapa.pravidla",
        "Objeví se jméno obce. Šipkami posuň zaměřovač na mapě tam, kde podle tebe leží, a potvrď OK. Když se \
         šipkou vrátíš opačným směrem, krok se zmenší – tak se dá mířit přesně. Čím blíž, tím víc bodů.",
        "Ukáže sa meno obce. Šípkami posuň zameriavač na mape tam, kde podľa teba leží, a potvrď OK. Keď sa \
         šípkou vrátiš opačným smerom, krok sa zmenší – tak sa dá mieriť presne. Čím bližšie, tým viac bodov.",
        "A town name appears. Use the arrows to move the crosshair on the map to where you think it is and press \
         OK. Going back in the opposite direction makes the step smaller, so you can aim precisely. The closer, \
         the more points.",
    ),
    (
        "hry.mapa.pravidla_kraj",
        "Objeví se jméno krajského města. Šipkami posuň zaměřovač do kraje, ve kterém leží, a potvrď OK. Dole \
         vidíš, ve kterém kraji zaměřovač je.",
        "Ukáže sa meno krajského mesta. Šípkami posuň zameriavač do kraja, v ktorom leží, a potvrď OK. Dole \
         vidíš, v ktorom kraji zameriavač je.",
        "The name of a regional capital appears. Use the arrows to move the crosshair into its region and press \
         OK. The region under the crosshair is shown at the bottom.",
    ),
    ("hry.mapa.slovensko", "Slovensko", "Slovensko", "Slovakia"),
    ("hry.mapa.cesko", "Česko", "Česko", "Czechia"),
    ("hry.mapa.mapa", "Mapa: {krajina}", "Mapa: {krajina}", "Map: {krajina}"),
    ("hry.mapa.otazka", "Kde leží {obec}?", "Kde leží {obec}?", "Where is {obec}?"),
    ("hry.mapa.zameriavac", "Zaměřovač: {kraj}", "Zameriavač: {kraj}", "Crosshair: {kraj}"),
    ("hry.mapa.mimo", "mimo mapu", "mimo mapy", "off the map"),
    (
        "hry.mapa.vzdialenost",
        "Vzdálenost {km} km · +{body} bodů",
        "Vzdialenosť {km} km · +{body} bodov",
        "Distance {km} km · +{body} points",
    ),
    (
        "hry.mapa.spravny_kraj",
        "Správně – je to v tomto kraji.",
        "Správne – je to v tomto kraji.",
        "Correct – it is in this region.",
    ),
    (
        "hry.mapa.iny_kraj",
        "Leží v jiném kraji – správné místo má značku ✓.",
        "Leží v inom kraji – správne miesto má značku ✓.",
        "It is in another region – the right place is marked ✓.",
    ),
    (
        "hry.mapa.priemer",
        "Průměrná vzdálenost: {km} km",
        "Priemerná vzdialenosť: {km} km",
        "Average distance: {km} km",
    ),
    (
        "hry.mapa.napoveda_uvod",
        "vlevo, vpravo – mapa · OK – začít · Zpět – odejít",
        "vľavo, vpravo – mapa · OK – začať · Späť – odísť",
        "left, right – map · OK – start · Back – leave",
    ),
    (
        "hry.mapa.napoveda_kolo",
        "šipky – posun (zpět = menší krok) · OK – tady · Zpět – pauza",
        "šípky – posun (naspäť = menší krok) · OK – tu · Späť – pauza",
        "arrows – move (back = smaller step) · OK – here · Back – pause",
    ),
    // Robot na mriežke (kap. 2.11)
    ("hry.robot.nazov", "Robot na mřížce", "Robot na mriežke", "Robot on a grid"),
    (
        "hry.robot.pravidla",
        "Sestav robotovi program, aby došel do cíle a cestou sebral všechny hvězdy. Nahoru přidá krok, vlevo \
         a vpravo otočení, číslice 2 až 9 opakování (příkazy za ní se opakují, dolů ho ukončí), 0 smaže příkaz. \
         OK program spustí – robot jde krok za krokem a dalším OK ho popoženeš. Když narazí, oprav program.",
        "Zostav robotovi program, aby došiel do cieľa a cestou zobral všetky hviezdy. Hore pridá krok, vľavo \
         a vpravo otočenie, číslica 2 až 9 opakovanie (príkazy za ňou sa opakujú, dole ho ukončí), 0 zmaže \
         príkaz. OK program spustí – robot ide krok za krokom a ďalším OK ho popoženieš. Keď narazí, oprav \
         program.",
        "Build a program that gets the robot to the goal and collects all the stars on the way. Up adds a step, \
         left and right add a turn, a digit 2 to 9 adds a repeat (the commands after it repeat, down ends it), \
         0 deletes a command. OK runs the program – the robot goes step by step and another OK speeds it up. If \
         it crashes, fix the program.",
    ),
    (
        "hry.robot.pravidla_pokojne",
        "Sestav robotovi program, aby došel do cíle. Nahoru přidá krok, vlevo a vpravo otočení, 0 smaže příkaz. \
         Tečky ukazují, kam robot půjde. OK program spustí.",
        "Zostav robotovi program, aby došiel do cieľa. Hore pridá krok, vľavo a vpravo otočenie, 0 zmaže \
         príkaz. Bodky ukazujú, kam robot pôjde. OK program spustí.",
        "Build a program that gets the robot to the goal. Up adds a step, left and right add a turn, 0 deletes a \
         command. The dots show where the robot will go. OK runs the program.",
    ),
    ("hry.robot.krok", "krok", "krok", "step"),
    ("hry.robot.vlavo", "vlevo", "vľavo", "left"),
    ("hry.robot.vpravo", "vpravo", "vpravo", "right"),
    ("hry.robot.opakuj", "{n}× (", "{n}× (", "{n}× ("),
    ("hry.robot.prikazov", "Příkazů: {n}", "Príkazov: {n}", "Commands: {n}"),
    (
        "hry.robot.prikazov_najviac",
        "Příkazů: {n} · nejvýš {max}",
        "Príkazov: {n} · najviac {max}",
        "Commands: {n} · at most {max}",
    ),
    (
        "hry.robot.najdi_chybu",
        "V programu je chyba – najdi ji a oprav.",
        "V programe je chyba – nájdi ju a oprav.",
        "The program has a bug – find it and fix it.",
    ),
    (
        "hry.robot.legenda",
        "nahoru krok · vlevo, vpravo otoč · 2–9 opakuj · dolů konec opakování · 0 smaž · CH–, CH+ kurzor · \
         Menu přeskočit",
        "hore krok · vľavo, vpravo otoč · 2–9 opakuj · dole koniec opakovania · 0 zmaž · CH–, CH+ kurzor · \
         Ponuka preskočiť",
        "up step · left, right turn · 2–9 repeat · down end repeat · 0 delete · CH–, CH+ cursor · Menu skip",
    ),
    (
        "hry.robot.legenda_pokojne",
        "nahoru krok · vlevo, vpravo otoč · 0 smaž · Menu přeskočit",
        "hore krok · vľavo, vpravo otoč · 0 zmaž · Ponuka preskočiť",
        "up step · left, right turn · 0 delete · Menu skip",
    ),
    (
        "hry.robot.napoveda_kolo",
        "OK – spustit · Menu – přeskočit · Zpět – pauza",
        "OK – spusti · Ponuka – preskočiť · Späť – pauza",
        "OK – run · Menu – skip · Back – pause",
    ),
    (
        "hry.robot.napoveda_beh",
        "OK – další krok hned · Zpět – pauza",
        "OK – ďalší krok hneď · Späť – pauza",
        "OK – next step now · Back – pause",
    ),
    (
        "hry.robot.naraz",
        "Robot narazil – {n}. příkaz. Oprav program a spusť znovu.",
        "Robot narazil – {n}. príkaz. Oprav program a spusti znova.",
        "The robot crashed – command {n}. Fix the program and run it again.",
    ),
    (
        "hry.robot.nedosiel",
        "Program skončil, robot není v cíli. Přidej nebo oprav příkazy.",
        "Program skončil, robot nie je v cieli. Pridaj alebo oprav príkazy.",
        "The program ended and the robot is not at the goal. Add or fix commands.",
    ),
    (
        "hry.robot.hviezdy",
        "Robot je v cíli, ale nesebral všechny hvězdy.",
        "Robot je v cieli, ale nezobral všetky hviezdy.",
        "The robot reached the goal but did not collect all the stars.",
    ),
    (
        "hry.robot.vela",
        "Program má {n} příkazů, nejvýš smí mít {max}. Zkus opakování.",
        "Program má {n} príkazov, najviac smie mať {max}. Skús opakovanie.",
        "The program has {n} commands, at most {max} are allowed. Try a repeat.",
    ),
    (
        "hry.robot.ciel",
        "Robot je v cíli! Příkazů: {n} (nejkratší řešení: {min}) · +{body} bodů",
        "Robot je v cieli! Príkazov: {n} (najkratšie riešenie: {min}) · +{body} bodov",
        "The robot made it! Commands: {n} (shortest solution: {min}) · +{body} points",
    ),
    // tímový režim bez telefónov (kap. 3.3, bod 4)
    ("hry.timy.nazov", "Kyberbezpečnost – týmy", "Kyberbezpečnosť – tímy", "Cyber safety – teams"),
    (
        "hry.timy.pravidla",
        "Hra pro třídu bez telefonů. Týmy odpovídají nahlas nebo kartičkou A–D. Učitel stiskne OK a ukáže \
         správnou odpověď, potom číslicí 1–4 dá bod týmům, které měly pravdu. Nic se neukládá.",
        "Hra pre triedu bez telefónov. Tímy odpovedajú nahlas alebo kartičkou A–D. Učiteľ stlačí OK a ukáže \
         správnu odpoveď, potom číslicou 1–4 dá bod tímom, ktoré mali pravdu. Nič sa neukladá.",
        "A class game without phones. Teams answer aloud or with an A–D card. The teacher presses OK to show the \
         right answer, then gives a point with digits 1–4 to the teams that were right. Nothing is saved.",
    ),
    ("hry.timy.rezim", "Pro třídu", "Pre triedu", "For the class"),
    ("hry.timy.pocet", "Počet týmů: {n}", "Počet tímov: {n}", "Number of teams: {n}"),
    ("hry.timy.tim", "Tým {n}: {body}", "Tím {n}: {body}", "Team {n}: {body}"),
    ("hry.timy.vitaz", "Vyhrává tým {n}!", "Vyhráva tím {n}!", "Team {n} wins!"),
    (
        "hry.timy.remiza",
        "Nerozhodně – výborně všichni!",
        "Nerozhodne – výborne všetci!",
        "A draw – well done everyone!",
    ),
    (
        "hry.timy.napoveda_uvod",
        "vlevo, vpravo – počet týmů · OK – začít · Zpět – odejít",
        "vľavo, vpravo – počet tímov · OK – začať · Späť – odísť",
        "left, right – number of teams · OK – start · Back – leave",
    ),
    (
        "hry.timy.napoveda_kolo",
        "OK – ukázat správnou odpověď · Zpět – pauza",
        "OK – ukázať správnu odpoveď · Späť – pauza",
        "OK – show the right answer · Back – pause",
    ),
    (
        "hry.timy.napoveda_vyhodnotenie",
        "1–4 – bod týmu · OK – další otázka",
        "1–4 – bod tímu · OK – ďalšia otázka",
        "1–4 – point for a team · OK – next question",
    ),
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
            include_str!("mapa.rs"),
            include_str!("robot.rs"),
            include_str!("katalog.rs"),
        ];
        for (k, ..) in KATALOG {
            assert!(zdroje.iter().any(|z| z.contains(&format!("\"{k}\""))), "kľúč {k} sa v kóde nepoužíva");
        }
    }
}
