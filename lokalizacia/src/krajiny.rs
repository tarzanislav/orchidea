//! **H207 – krajiny podľa ISO 3166-1** (vlastník 10. 12. 18:40–18:41: filter Krajina pôvodu v Náhodnom výbere).
//!
//! Vlastná tabuľka: dvojpísmenový kód ISO 3166-1 alpha-2 a krátke meno krajiny v češtine, slovenčine a angličtine
//! (bežné krátke mená – napr. „Česko“, „Spojené kráľovstvo“, „United States“). Všetky oficiálne pridelené kódy
//! (249) a navyše **bývalé kódy** z ISO 3166-3, ktoré sa pri starších filmoch stále používajú: `CS`
//! (Československo), `SU` (Sovietsky zväz), `DD` (Nemecká demokratická republika), `YU` (Juhoslávia), a `XK`
//! (Kosovo – kód, ktorý používajú knižnice filmov). Krajina ≠ jazyk – v rámci jedného jazyka je viac krajín.
//!
//! [`kod`] prevedie, čo pošle server alebo knižnica filmov (kód v ľubovoľnej veľkosti písmen, meno v jednom z troch
//! jazykov, bežné anglické varianty ako „United States of America“, „Czech Republic“, kódy `XC`/`XG` niektorých
//! knižníc), na kód tabuľky – filter tak porovnáva kódy.

use crate::Jazyk;

/// Krajina: kód ISO 3166-1 alpha-2 a meno v češtine, slovenčine a angličtine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KrajinaIso {
    pub kod: &'static str,
    pub cs: &'static str,
    pub sk: &'static str,
    pub en: &'static str,
}

impl KrajinaIso {
    /// Meno v jazyku `j`.
    pub fn meno(&self, j: Jazyk) -> &'static str {
        match j {
            Jazyk::Cs => self.cs,
            Jazyk::Sk => self.sk,
            Jazyk::En => self.en,
        }
    }
}

const fn k(kod: &'static str, cs: &'static str, sk: &'static str, en: &'static str) -> KrajinaIso {
    KrajinaIso { kod, cs, sk, en }
}

/// Všetky krajiny – zoradené podľa kódu.
pub const KRAJINY: &[KrajinaIso] = &[
    k("AD", "Andorra", "Andorra", "Andorra"),
    k("AE", "Spojené arabské emiráty", "Spojené arabské emiráty", "United Arab Emirates"),
    k("AF", "Afghánistán", "Afganistan", "Afghanistan"),
    k("AG", "Antigua a Barbuda", "Antigua a Barbuda", "Antigua and Barbuda"),
    k("AI", "Anguilla", "Anguilla", "Anguilla"),
    k("AL", "Albánie", "Albánsko", "Albania"),
    k("AM", "Arménie", "Arménsko", "Armenia"),
    k("AO", "Angola", "Angola", "Angola"),
    k("AQ", "Antarktida", "Antarktída", "Antarctica"),
    k("AR", "Argentina", "Argentína", "Argentina"),
    k("AS", "Americká Samoa", "Americká Samoa", "American Samoa"),
    k("AT", "Rakousko", "Rakúsko", "Austria"),
    k("AU", "Austrálie", "Austrália", "Australia"),
    k("AW", "Aruba", "Aruba", "Aruba"),
    k("AX", "Alandy", "Alandy", "Aland Islands"),
    k("AZ", "Ázerbájdžán", "Azerbajdžan", "Azerbaijan"),
    k("BA", "Bosna a Hercegovina", "Bosna a Hercegovina", "Bosnia and Herzegovina"),
    k("BB", "Barbados", "Barbados", "Barbados"),
    k("BD", "Bangladéš", "Bangladéš", "Bangladesh"),
    k("BE", "Belgie", "Belgicko", "Belgium"),
    k("BF", "Burkina Faso", "Burkina Faso", "Burkina Faso"),
    k("BG", "Bulharsko", "Bulharsko", "Bulgaria"),
    k("BH", "Bahrajn", "Bahrajn", "Bahrain"),
    k("BI", "Burundi", "Burundi", "Burundi"),
    k("BJ", "Benin", "Benin", "Benin"),
    k("BL", "Svatý Bartoloměj", "Svätý Bartolomej", "Saint Barthélemy"),
    k("BM", "Bermudy", "Bermudy", "Bermuda"),
    k("BN", "Brunej", "Brunej", "Brunei"),
    k("BO", "Bolívie", "Bolívia", "Bolivia"),
    k("BQ", "Karibské Nizozemsko", "Karibské Holandsko", "Caribbean Netherlands"),
    k("BR", "Brazílie", "Brazília", "Brazil"),
    k("BS", "Bahamy", "Bahamy", "Bahamas"),
    k("BT", "Bhútán", "Bhután", "Bhutan"),
    k("BV", "Bouvetův ostrov", "Bouvetov ostrov", "Bouvet Island"),
    k("BW", "Botswana", "Botswana", "Botswana"),
    k("BY", "Bělorusko", "Bielorusko", "Belarus"),
    k("BZ", "Belize", "Belize", "Belize"),
    k("CA", "Kanada", "Kanada", "Canada"),
    k("CC", "Kokosové ostrovy", "Kokosové ostrovy", "Cocos (Keeling) Islands"),
    k("CD", "Demokratická republika Kongo", "Konžská demokratická republika", "DR Congo"),
    k("CF", "Středoafrická republika", "Stredoafrická republika", "Central African Republic"),
    k("CG", "Kongo", "Kongo", "Congo"),
    k("CH", "Švýcarsko", "Švajčiarsko", "Switzerland"),
    k("CI", "Pobřeží slonoviny", "Pobrežie Slonoviny", "Ivory Coast"),
    k("CK", "Cookovy ostrovy", "Cookove ostrovy", "Cook Islands"),
    k("CL", "Chile", "Čile", "Chile"),
    k("CM", "Kamerun", "Kamerun", "Cameroon"),
    k("CN", "Čína", "Čína", "China"),
    k("CO", "Kolumbie", "Kolumbia", "Colombia"),
    k("CR", "Kostarika", "Kostarika", "Costa Rica"),
    k("CS", "Československo", "Československo", "Czechoslovakia"),
    k("CU", "Kuba", "Kuba", "Cuba"),
    k("CV", "Kapverdy", "Kapverdy", "Cape Verde"),
    k("CW", "Curacao", "Curacao", "Curacao"),
    k("CX", "Vánoční ostrov", "Vianočný ostrov", "Christmas Island"),
    k("CY", "Kypr", "Cyprus", "Cyprus"),
    k("CZ", "Česko", "Česko", "Czechia"),
    k("DD", "Německá demokratická republika", "Nemecká demokratická republika", "East Germany"),
    k("DE", "Německo", "Nemecko", "Germany"),
    k("DJ", "Džibutsko", "Džibutsko", "Djibouti"),
    k("DK", "Dánsko", "Dánsko", "Denmark"),
    k("DM", "Dominika", "Dominika", "Dominica"),
    k("DO", "Dominikánská republika", "Dominikánska republika", "Dominican Republic"),
    k("DZ", "Alžírsko", "Alžírsko", "Algeria"),
    k("EC", "Ekvádor", "Ekvádor", "Ecuador"),
    k("EE", "Estonsko", "Estónsko", "Estonia"),
    k("EG", "Egypt", "Egypt", "Egypt"),
    k("EH", "Západní Sahara", "Západná Sahara", "Western Sahara"),
    k("ER", "Eritrea", "Eritrea", "Eritrea"),
    k("ES", "Španělsko", "Španielsko", "Spain"),
    k("ET", "Etiopie", "Etiópia", "Ethiopia"),
    k("FI", "Finsko", "Fínsko", "Finland"),
    k("FJ", "Fidži", "Fidži", "Fiji"),
    k("FK", "Falklandy", "Falklandy", "Falkland Islands"),
    k("FM", "Mikronésie", "Mikronézia", "Micronesia"),
    k("FO", "Faerské ostrovy", "Faerské ostrovy", "Faroe Islands"),
    k("FR", "Francie", "Francúzsko", "France"),
    k("GA", "Gabon", "Gabon", "Gabon"),
    k("GB", "Spojené království", "Spojené kráľovstvo", "United Kingdom"),
    k("GD", "Grenada", "Grenada", "Grenada"),
    k("GE", "Gruzie", "Gruzínsko", "Georgia"),
    k("GF", "Francouzská Guyana", "Francúzska Guyana", "French Guiana"),
    k("GG", "Guernsey", "Guernsey", "Guernsey"),
    k("GH", "Ghana", "Ghana", "Ghana"),
    k("GI", "Gibraltar", "Gibraltár", "Gibraltar"),
    k("GL", "Grónsko", "Grónsko", "Greenland"),
    k("GM", "Gambie", "Gambia", "Gambia"),
    k("GN", "Guinea", "Guinea", "Guinea"),
    k("GP", "Guadeloupe", "Guadeloupe", "Guadeloupe"),
    k("GQ", "Rovníková Guinea", "Rovníková Guinea", "Equatorial Guinea"),
    k("GR", "Řecko", "Grécko", "Greece"),
    k(
        "GS",
        "Jižní Georgie a Jižní Sandwichovy ostrovy",
        "Južná Georgia a Južné Sandwichove ostrovy",
        "South Georgia and the South Sandwich Islands",
    ),
    k("GT", "Guatemala", "Guatemala", "Guatemala"),
    k("GU", "Guam", "Guam", "Guam"),
    k("GW", "Guinea-Bissau", "Guinea-Bissau", "Guinea-Bissau"),
    k("GY", "Guyana", "Guyana", "Guyana"),
    k("HK", "Hongkong", "Hongkong", "Hong Kong"),
    k(
        "HM",
        "Heardův ostrov a McDonaldovy ostrovy",
        "Heardov ostrov a Macdonaldove ostrovy",
        "Heard Island and McDonald Islands",
    ),
    k("HN", "Honduras", "Honduras", "Honduras"),
    k("HR", "Chorvatsko", "Chorvátsko", "Croatia"),
    k("HT", "Haiti", "Haiti", "Haiti"),
    k("HU", "Maďarsko", "Maďarsko", "Hungary"),
    k("ID", "Indonésie", "Indonézia", "Indonesia"),
    k("IE", "Irsko", "Írsko", "Ireland"),
    k("IL", "Izrael", "Izrael", "Israel"),
    k("IM", "Ostrov Man", "Ostrov Man", "Isle of Man"),
    k("IN", "Indie", "India", "India"),
    k(
        "IO",
        "Britské indickooceánské území",
        "Britské indickooceánske územie",
        "British Indian Ocean Territory",
    ),
    k("IQ", "Irák", "Irak", "Iraq"),
    k("IR", "Írán", "Irán", "Iran"),
    k("IS", "Island", "Island", "Iceland"),
    k("IT", "Itálie", "Taliansko", "Italy"),
    k("JE", "Jersey", "Jersey", "Jersey"),
    k("JM", "Jamajka", "Jamajka", "Jamaica"),
    k("JO", "Jordánsko", "Jordánsko", "Jordan"),
    k("JP", "Japonsko", "Japonsko", "Japan"),
    k("KE", "Keňa", "Keňa", "Kenya"),
    k("KG", "Kyrgyzstán", "Kirgizsko", "Kyrgyzstan"),
    k("KH", "Kambodža", "Kambodža", "Cambodia"),
    k("KI", "Kiribati", "Kiribati", "Kiribati"),
    k("KM", "Komory", "Komory", "Comoros"),
    k("KN", "Svatý Kryštof a Nevis", "Svätý Krištof a Nevis", "Saint Kitts and Nevis"),
    k("KP", "Severní Korea", "Severná Kórea", "North Korea"),
    k("KR", "Jižní Korea", "Južná Kórea", "South Korea"),
    k("KW", "Kuvajt", "Kuvajt", "Kuwait"),
    k("KY", "Kajmanské ostrovy", "Kajmanie ostrovy", "Cayman Islands"),
    k("KZ", "Kazachstán", "Kazachstan", "Kazakhstan"),
    k("LA", "Laos", "Laos", "Laos"),
    k("LB", "Libanon", "Libanon", "Lebanon"),
    k("LC", "Svatá Lucie", "Svätá Lucia", "Saint Lucia"),
    k("LI", "Lichtenštejnsko", "Lichtenštajnsko", "Liechtenstein"),
    k("LK", "Srí Lanka", "Srí Lanka", "Sri Lanka"),
    k("LR", "Libérie", "Libéria", "Liberia"),
    k("LS", "Lesotho", "Lesotho", "Lesotho"),
    k("LT", "Litva", "Litva", "Lithuania"),
    k("LU", "Lucembursko", "Luxembursko", "Luxembourg"),
    k("LV", "Lotyšsko", "Lotyšsko", "Latvia"),
    k("LY", "Libye", "Líbya", "Libya"),
    k("MA", "Maroko", "Maroko", "Morocco"),
    k("MC", "Monako", "Monako", "Monaco"),
    k("MD", "Moldavsko", "Moldavsko", "Moldova"),
    k("ME", "Černá Hora", "Čierna Hora", "Montenegro"),
    k("MF", "Svatý Martin (francouzská část)", "Svätý Martin (francúzska časť)", "Saint Martin"),
    k("MG", "Madagaskar", "Madagaskar", "Madagascar"),
    k("MH", "Marshallovy ostrovy", "Marshallove ostrovy", "Marshall Islands"),
    k("MK", "Severní Makedonie", "Severné Macedónsko", "North Macedonia"),
    k("ML", "Mali", "Mali", "Mali"),
    k("MM", "Myanmar", "Mjanmarsko", "Myanmar"),
    k("MN", "Mongolsko", "Mongolsko", "Mongolia"),
    k("MO", "Macao", "Macao", "Macao"),
    k("MP", "Severní Mariany", "Severné Mariány", "Northern Mariana Islands"),
    k("MQ", "Martinik", "Martinik", "Martinique"),
    k("MR", "Mauritánie", "Mauritánia", "Mauritania"),
    k("MS", "Montserrat", "Montserrat", "Montserrat"),
    k("MT", "Malta", "Malta", "Malta"),
    k("MU", "Mauricius", "Maurícius", "Mauritius"),
    k("MV", "Maledivy", "Maldivy", "Maldives"),
    k("MW", "Malawi", "Malawi", "Malawi"),
    k("MX", "Mexiko", "Mexiko", "Mexico"),
    k("MY", "Malajsie", "Malajzia", "Malaysia"),
    k("MZ", "Mosambik", "Mozambik", "Mozambique"),
    k("NA", "Namibie", "Namíbia", "Namibia"),
    k("NC", "Nová Kaledonie", "Nová Kaledónia", "New Caledonia"),
    k("NE", "Niger", "Niger", "Niger"),
    k("NF", "Norfolk", "Norfolk", "Norfolk Island"),
    k("NG", "Nigérie", "Nigéria", "Nigeria"),
    k("NI", "Nikaragua", "Nikaragua", "Nicaragua"),
    k("NL", "Nizozemsko", "Holandsko", "Netherlands"),
    k("NO", "Norsko", "Nórsko", "Norway"),
    k("NP", "Nepál", "Nepál", "Nepal"),
    k("NR", "Nauru", "Nauru", "Nauru"),
    k("NU", "Niue", "Niue", "Niue"),
    k("NZ", "Nový Zéland", "Nový Zéland", "New Zealand"),
    k("OM", "Omán", "Omán", "Oman"),
    k("PA", "Panama", "Panama", "Panama"),
    k("PE", "Peru", "Peru", "Peru"),
    k("PF", "Francouzská Polynésie", "Francúzska Polynézia", "French Polynesia"),
    k("PG", "Papua Nová Guinea", "Papua-Nová Guinea", "Papua New Guinea"),
    k("PH", "Filipíny", "Filipíny", "Philippines"),
    k("PK", "Pákistán", "Pakistan", "Pakistan"),
    k("PL", "Polsko", "Poľsko", "Poland"),
    k("PM", "Saint-Pierre a Miquelon", "Saint Pierre a Miquelon", "Saint Pierre and Miquelon"),
    k("PN", "Pitcairnovy ostrovy", "Pitcairnove ostrovy", "Pitcairn Islands"),
    k("PR", "Portoriko", "Portoriko", "Puerto Rico"),
    k("PS", "Palestina", "Palestína", "Palestine"),
    k("PT", "Portugalsko", "Portugalsko", "Portugal"),
    k("PW", "Palau", "Palau", "Palau"),
    k("PY", "Paraguay", "Paraguaj", "Paraguay"),
    k("QA", "Katar", "Katar", "Qatar"),
    k("RE", "Réunion", "Réunion", "Réunion"),
    k("RO", "Rumunsko", "Rumunsko", "Romania"),
    k("RS", "Srbsko", "Srbsko", "Serbia"),
    k("RU", "Rusko", "Rusko", "Russia"),
    k("RW", "Rwanda", "Rwanda", "Rwanda"),
    k("SA", "Saúdská Arábie", "Saudská Arábia", "Saudi Arabia"),
    k("SB", "Šalamounovy ostrovy", "Šalamúnove ostrovy", "Solomon Islands"),
    k("SC", "Seychely", "Seychely", "Seychelles"),
    k("SD", "Súdán", "Sudán", "Sudan"),
    k("SE", "Švédsko", "Švédsko", "Sweden"),
    k("SG", "Singapur", "Singapur", "Singapore"),
    k(
        "SH",
        "Svatá Helena, Ascension a Tristan da Cunha",
        "Svätá Helena, Ascension a Tristan da Cunha",
        "Saint Helena, Ascension and Tristan da Cunha",
    ),
    k("SI", "Slovinsko", "Slovinsko", "Slovenia"),
    k("SJ", "Špicberky a Jan Mayen", "Svalbard a Jan Mayen", "Svalbard and Jan Mayen"),
    k("SK", "Slovensko", "Slovensko", "Slovakia"),
    k("SL", "Sierra Leone", "Sierra Leone", "Sierra Leone"),
    k("SM", "San Marino", "San Maríno", "San Marino"),
    k("SN", "Senegal", "Senegal", "Senegal"),
    k("SO", "Somálsko", "Somálsko", "Somalia"),
    k("SR", "Surinam", "Surinam", "Suriname"),
    k("SS", "Jižní Súdán", "Južný Sudán", "South Sudan"),
    k("ST", "Svatý Tomáš a Princův ostrov", "Svätý Tomáš a Princov ostrov", "Sao Tome and Principe"),
    k("SU", "Sovětský svaz", "Sovietsky zväz", "Soviet Union"),
    k("SV", "Salvador", "Salvádor", "El Salvador"),
    k("SX", "Svatý Martin (nizozemská část)", "Svätý Martin (holandská časť)", "Sint Maarten"),
    k("SY", "Sýrie", "Sýria", "Syria"),
    k("SZ", "Eswatini", "Eswatini", "Eswatini"),
    k("TC", "Turks a Caicos", "Turks a Caicos", "Turks and Caicos Islands"),
    k("TD", "Čad", "Čad", "Chad"),
    k(
        "TF",
        "Francouzská jižní a antarktická území",
        "Francúzske južné a antarktické územia",
        "French Southern Territories",
    ),
    k("TG", "Togo", "Togo", "Togo"),
    k("TH", "Thajsko", "Thajsko", "Thailand"),
    k("TJ", "Tádžikistán", "Tadžikistan", "Tajikistan"),
    k("TK", "Tokelau", "Tokelau", "Tokelau"),
    k("TL", "Východní Timor", "Východný Timor", "Timor-Leste"),
    k("TM", "Turkmenistán", "Turkménsko", "Turkmenistan"),
    k("TN", "Tunisko", "Tunisko", "Tunisia"),
    k("TO", "Tonga", "Tonga", "Tonga"),
    k("TR", "Turecko", "Turecko", "Türkiye"),
    k("TT", "Trinidad a Tobago", "Trinidad a Tobago", "Trinidad and Tobago"),
    k("TV", "Tuvalu", "Tuvalu", "Tuvalu"),
    k("TW", "Tchaj-wan", "Taiwan", "Taiwan"),
    k("TZ", "Tanzanie", "Tanzánia", "Tanzania"),
    k("UA", "Ukrajina", "Ukrajina", "Ukraine"),
    k("UG", "Uganda", "Uganda", "Uganda"),
    k("UM", "Menší odlehlé ostrovy USA", "Menšie odľahlé ostrovy USA", "U.S. Minor Outlying Islands"),
    k("US", "Spojené státy", "Spojené štáty", "United States"),
    k("UY", "Uruguay", "Uruguaj", "Uruguay"),
    k("UZ", "Uzbekistán", "Uzbekistan", "Uzbekistan"),
    k("VA", "Vatikán", "Vatikán", "Vatican City"),
    k("VC", "Svatý Vincenc a Grenadiny", "Svätý Vincent a Grenadíny", "Saint Vincent and the Grenadines"),
    k("VE", "Venezuela", "Venezuela", "Venezuela"),
    k("VG", "Britské Panenské ostrovy", "Britské Panenské ostrovy", "British Virgin Islands"),
    k("VI", "Americké Panenské ostrovy", "Americké Panenské ostrovy", "U.S. Virgin Islands"),
    k("VN", "Vietnam", "Vietnam", "Vietnam"),
    k("VU", "Vanuatu", "Vanuatu", "Vanuatu"),
    k("WF", "Wallis a Futuna", "Wallis a Futuna", "Wallis and Futuna"),
    k("WS", "Samoa", "Samoa", "Samoa"),
    k("XK", "Kosovo", "Kosovo", "Kosovo"),
    k("YE", "Jemen", "Jemen", "Yemen"),
    k("YT", "Mayotte", "Mayotte", "Mayotte"),
    k("YU", "Jugoslávie", "Juhoslávia", "Yugoslavia"),
    k("ZA", "Jihoafrická republika", "Južná Afrika", "South Africa"),
    k("ZM", "Zambie", "Zambia", "Zambia"),
    k("ZW", "Zimbabwe", "Zimbabwe", "Zimbabwe"),
    // H217: titul bez údaja o krajine pôvodu – kód ZZ (ISO 3166-1 ho necháva na vlastné použitie, „neznáme“)
    k("ZZ", "Země neznámá", "Krajina neznáma", "Unknown country"),
];

/// **H217:** „Krajina neznáma“ – titul bez údaja o krajine pôvodu (kód na vlastné použitie podľa ISO 3166-1).
pub const NEZNAMA: &str = "ZZ";

/// Bývalé a nepridelené kódy z ISO 3166-3 a knižníc filmov.
pub const BYVALE: [&str; 5] = ["CS", "DD", "SU", "XK", "YU"];

/// Ďalšie mená a kódy, ktoré knižnice filmov posielajú (malými písmenami) → kód tabuľky.
const INE_MENA: &[(&str, &str)] = &[
    ("united states of america", "US"),
    ("usa", "US"),
    ("u.s.a.", "US"),
    ("czech republic", "CZ"),
    ("česká republika", "CZ"),
    ("slovenská republika", "SK"),
    ("slovak republic", "SK"),
    ("great britain", "GB"),
    ("uk", "GB"),
    ("england", "GB"),
    ("korea", "KR"),
    ("republic of korea", "KR"),
    ("korea, republic of", "KR"),
    ("russian federation", "RU"),
    ("viet nam", "VN"),
    ("turkey", "TR"),
    ("türkei", "TR"),
    ("holland", "NL"),
    ("the netherlands", "NL"),
    ("côte d'ivoire", "CI"),
    ("czechoslovakia", "CS"),
    ("xc", "CS"),
    ("ussr", "SU"),
    ("german democratic republic", "DD"),
    ("xg", "DD"),
    ("west germany", "DE"),
    ("macedonia", "MK"),
    ("swaziland", "SZ"),
    ("burma", "MM"),
    ("hong kong sar china", "HK"),
];

/// Krajina s kódom `kod` (bez ohľadu na veľkosť písmen).
pub fn krajina(kod: &str) -> Option<&'static KrajinaIso> {
    let kod = kod.trim();
    if kod.len() != 2 {
        return None;
    }
    KRAJINY.iter().find(|k| k.kod.eq_ignore_ascii_case(kod))
}

/// Kód tabuľky pre to, čo pošle server alebo knižnica filmov: kód (aj malými písmenami), meno v češtine,
/// slovenčine či angličtine alebo bežný variant ([`INE_MENA`]). Neznáme = `None`.
pub fn kod(meno_alebo_kod: &str) -> Option<&'static str> {
    let t = meno_alebo_kod.trim();
    if t.is_empty() {
        return None;
    }
    if let Some(k) = krajina(t) {
        return Some(k.kod);
    }
    let male = t.to_lowercase();
    // H209 d7: mená malými písmenami raz za beh (nie 762 alokácií pri každom porovnaní)
    MENA.get_or_init(|| {
        let mut v: Vec<(String, &'static str)> = INE_MENA.iter().map(|(m, k)| (m.to_string(), *k)).collect();
        for k in KRAJINY {
            for m in [k.cs, k.sk, k.en] {
                v.push((m.to_lowercase(), k.kod));
            }
        }
        v
    })
    .iter()
    .find(|(m, _)| *m == male)
    .map(|(_, k)| *k)
}

/// Mená a varianty malými písmenami → kód (pozri [`kod`]).
static MENA: std::sync::OnceLock<Vec<(String, &'static str)>> = std::sync::OnceLock::new();

/// Meno krajiny s kódom `kod` v jazyku `j`; neznámy kód = `None`.
pub fn meno(kod: &str, j: Jazyk) -> Option<&'static str> {
    krajina(kod).map(|k| k.meno(j))
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn tabulka_uplna_a_bez_opakovania() {
        // 249 pridelených kódov ISO 3166-1 a 5 bývalých či knižníc filmov
        // H217: a „Krajina neznáma“ (ZZ)
        assert_eq!(KRAJINY.len(), 249 + BYVALE.len() + 1);
        assert_eq!(meno(NEZNAMA, Jazyk::Sk), Some("Krajina neznáma"));
        for w in KRAJINY.windows(2) {
            assert!(w[0].kod < w[1].kod, "poradie podľa kódu: {} {}", w[0].kod, w[1].kod);
        }
        for k in KRAJINY {
            assert!(k.kod.len() == 2 && k.kod.bytes().all(|b| b.is_ascii_uppercase()), "{}", k.kod);
            assert!(!k.cs.is_empty() && !k.sk.is_empty() && !k.en.is_empty(), "{}", k.kod);
        }
        for b in BYVALE {
            assert!(krajina(b).is_some(), "{b}");
        }
        for (_, kod) in INE_MENA {
            assert!(krajina(kod).is_some(), "{kod}");
        }
    }

    #[test]
    fn kod_z_mena_alebo_kodu() {
        assert_eq!(kod("cz"), Some("CZ"));
        assert_eq!(kod(" Slovensko "), Some("SK"));
        assert_eq!(kod("Česko"), Some("CZ"));
        assert_eq!(kod("United States of America"), Some("US"));
        assert_eq!(kod("Taliansko"), Some("IT"));
        assert_eq!(kod("Itálie"), Some("IT"));
        assert_eq!(kod("South Korea"), Some("KR"));
        assert_eq!(kod("XC"), Some("CS"), "Československo v knižniciach filmov");
        assert_eq!(kod("Nikde"), None);
        assert_eq!(kod(""), None);
        assert_eq!(meno("gb", Jazyk::Sk), Some("Spojené kráľovstvo"));
        assert_eq!(meno("US", Jazyk::Cs), Some("Spojené státy"));
        assert_eq!(meno("JP", Jazyk::En), Some("Japan"));
        assert_eq!(meno("QQ", Jazyk::En), None);
    }
}
