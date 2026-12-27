//! **Text na porovnanie** – malé písmená bez diakritiky ([`hladkaj`]), kľúč názvu ([`kluc_nazvu`]) a kmeň slova
//! ([`kmen`]). Správanie podľa vzorov Večernice: diakritika je to, čo sa podľa Unicode (kanonický rozklad, UAX #15)
//! rozloží na základné písmeno a kombinačný znak U+0300–U+036F; písmená bez rozkladu (`ł`, `ø`, `æ`, `ß`)
//! ostávajú. Tabuľka rozkladu je vygenerovaná z údajov Unicode (UnicodeData.txt, pole 5 – len dáta, bez kódu).

use std::collections::HashMap;
use std::sync::OnceLock;

/// Dvojice (znak s diakritikou, základné písmeno) – Latinka, gréčtina a cyrilika z BMP do U+1FFF.
const ROZKLAD: [&str; 20] = [
    "ÀAÁAÂAÃAÄAÅAÇCÈEÉEÊEËEÌIÍIÎIÏIÑNÒOÓOÔOÕOÖOÙUÚUÛUÜUÝYàaáaâaãaäaåaçcèeéeêeëeìiíiîi",
    "ïiñnòoóoôoõoöoùuúuûuüuýyÿyĀAāaĂAăaĄAąaĆCćcĈCĉcĊCċcČCčcĎDďdĒEēeĔEĕeĖEėeĘEęeĚEěeĜG",
    "ĝgĞGğgĠGġgĢGģgĤHĥhĨIĩiĪIīiĬIĭiĮIįiİIĴJĵjĶKķkĹLĺlĻLļlĽLľlŃNńnŅNņnŇNňnŌOōoŎOŏoŐOőo",
    "ŔRŕrŖRŗrŘRřrŚSśsŜSŝsŞSşsŠSšsŢTţtŤTťtŨUũuŪUūuŬUŭuŮUůuŰUűuŲUųuŴWŵwŶYŷyŸYŹZźzŻZżzŽZ",
    "žzƠOơoƯUưuǍAǎaǏIǐiǑOǒoǓUǔuǕUǖuǗUǘuǙUǚuǛUǜuǞAǟaǠAǡaǢÆǣæǦGǧgǨKǩkǪOǫoǬOǭoǮƷǯʒǰjǴGǵg",
    "ǸNǹnǺAǻaǼÆǽæǾØǿøȀAȁaȂAȃaȄEȅeȆEȇeȈIȉiȊIȋiȌOȍoȎOȏoȐRȑrȒRȓrȔUȕuȖUȗuȘSșsȚTțtȞHȟhȦAȧa",
    "ȨEȩeȪOȫoȬOȭoȮOȯoȰOȱoȲYȳÿ́̈΅¨ΆΑΈΕΉΗΊΙΌΟΎΥΏΩΐιΪΙΫΥάαέεήηίιΰυϊιϋυόούυώωϓϒϔϒЀЕЁЕЃГЇІ",
    "ЌКЍИЎУЙИйиѐеёеѓгїіќкѝиўуѶѴѷѵӁЖӂжӐАӑаӒАӓаӖЕӗеӚӘӛәӜЖӝжӞЗӟзӢИӣиӤИӥиӦОӧоӪӨӫөӬЭӭэӮУӯу",
    "ӰУӱуӲУӳуӴЧӵчӸЫӹыḀAḁaḂBḃbḄBḅbḆBḇbḈCḉcḊDḋdḌDḍdḎDḏdḐDḑdḒDḓdḔEḕeḖEḗeḘEḙeḚEḛeḜEḝeḞFḟf",
    "ḠGḡgḢHḣhḤHḥhḦHḧhḨHḩhḪHḫhḬIḭiḮIḯiḰKḱkḲKḳkḴKḵkḶLḷlḸLḹlḺLḻlḼLḽlḾMḿmṀMṁmṂMṃmṄNṅnṆNṇn",
    "ṈNṉnṊNṋnṌOṍoṎOṏoṐOṑoṒOṓoṔPṕpṖPṗpṘRṙrṚRṛrṜRṝrṞRṟrṠSṡsṢSṣsṤSṥsṦSṧsṨSṩsṪTṫtṬTṭtṮTṯt",
    "ṰTṱtṲUṳuṴUṵuṶUṷuṸUṹuṺUṻuṼVṽvṾVṿvẀWẁwẂWẃwẄWẅwẆWẇwẈWẉwẊXẋxẌXẍxẎYẏyẐZẑzẒZẓzẔZẕzẖhẗt",
    "ẘwẙyẛſẠAạaẢAảaẤAấaẦAầaẨAẩaẪAẫaẬAậaẮAắaẰAằaẲAẳaẴAẵaẶAặaẸEẹeẺEẻeẼEẽeẾEếeỀEềeỂEểeỄE",
    "ễeỆEệeỈIỉiỊIịiỌOọoỎOỏoỐOốoỒOồoỔOổoỖOỗoỘOộoỚOớoỜOờoỞOởoỠOỡoỢOợoỤUụuỦUủuỨUứuỪUừuỬU",
    "ửuỮUữuỰUựuỲYỳyỴYỵyỶYỷyỸYỹyἀαἁαἂαἃαἄαἅαἆαἇαἈΑἉΑἊΑἋΑἌΑἍΑἎΑἏΑἐεἑεἒεἓεἔεἕεἘΕἙΕἚΕἛΕἜΕ",
    "ἝΕἠηἡηἢηἣηἤηἥηἦηἧηἨΗἩΗἪΗἫΗἬΗἭΗἮΗἯΗἰιἱιἲιἳιἴιἵιἶιἷιἸΙἹΙἺΙἻΙἼΙἽΙἾΙἿΙὀοὁοὂοὃοὄοὅοὈΟ",
    "ὉΟὊΟὋΟὌΟὍΟὐυὑυὒυὓυὔυὕυὖυὗυὙΥὛΥὝΥὟΥὠωὡωὢωὣωὤωὥωὦωὧωὨΩὩΩὪΩὫΩὬΩὭΩὮΩὯΩὰαάαὲεέεὴηήηὶι",
    "ίιὸοόοὺυύυὼωώωᾀαᾁαᾂαᾃαᾄαᾅαᾆαᾇαᾈΑᾉΑᾊΑᾋΑᾌΑᾍΑᾎΑᾏΑᾐηᾑηᾒηᾓηᾔηᾕηᾖηᾗηᾘΗᾙΗᾚΗᾛΗᾜΗᾝΗᾞΗᾟΗᾠω",
    "ᾡωᾢωᾣωᾤωᾥωᾦωᾧωᾨΩᾩΩᾪΩᾫΩᾬΩᾭΩᾮΩᾯΩᾰαᾱαᾲαᾳαᾴαᾶαᾷαᾸΑᾹΑᾺΑΆΑᾼΑ῁¨ῂηῃηῄηῆηῇηῈΕΈΕῊΗΉΗῌΗ῍᾿῎᾿",
    "῏᾿ῐιῑιῒιΐιῖιῗιῘΙῙΙῚΙΊΙ῝῾῞῾῟῾ῠυῡυῢυΰυῤρῥρῦυῧυῨΥῩΥῪΥΎΥῬΡ῭¨΅¨ῲωῳωῴωῶωῷωῸΟΌΟῺΩΏΩῼΩ",
];

fn tabulka() -> &'static HashMap<char, char> {
    static T: OnceLock<HashMap<char, char>> = OnceLock::new();
    T.get_or_init(|| {
        let mut m = HashMap::new();
        for riadok in ROZKLAD {
            let z: Vec<char> = riadok.chars().collect();
            for p in z.chunks_exact(2) {
                m.insert(p[0], p[1]);
            }
        }
        m
    })
}

/// Základné písmeno znaku s diakritikou (`č` → `c`, `й` → `и`); iný znak `None`.
pub fn zaklad(c: char) -> Option<char> {
    tabulka().get(&c).copied()
}

/// Kombinačný znak (diakritika zapísaná samostatne).
pub fn je_kombinacny(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}' | '\u{20d0}'..='\u{20ff}' | '\u{fe20}'..='\u{fe2f}')
}

fn male(c: char, v: &mut String) {
    let mut m = c.to_lowercase();
    match (m.next(), m.next()) {
        (Some(x), None) => v.push(x),
        // zmena dĺžky (napr. İ) – znak ostane, aby sedeli pozície
        _ => v.push(c),
    }
}

/// Malé písmená bez diakritiky; počet znakov sa nemení (samostatný kombinačný znak za písmenom latinky sa
/// zahodí – v Unicode by sa s ním zložil).
pub fn hladkaj(text: &str) -> String {
    let mut v = String::with_capacity(text.len());
    let mut predtym: Option<char> = None;
    for c in text.chars() {
        if ('\u{300}'..='\u{36f}').contains(&c) && predtym.is_some_and(|p| p.is_ascii_alphabetic()) {
            continue;
        }
        male(zaklad(c).unwrap_or(c), &mut v);
        predtym = Some(c);
    }
    v
}

fn je_latinka(c: char) -> bool {
    matches!(c, 'A'..='Z' | 'a'..='z' | '\u{c0}'..='\u{24f}' | '\u{250}'..='\u{2af}' | '\u{1e00}'..='\u{1eff}')
}

/// Písmeno, číslica alebo kombinačný znak (`\p{L}\p{N}\p{M}`).
pub fn je_slovny(c: char) -> bool {
    c.is_alphanumeric() || je_kombinacny(c)
}

/// Písmeno alebo číslica (`\p{L}\p{N}`).
pub fn je_pismeno_cislo(c: char) -> bool {
    c.is_alphanumeric()
}

/// Nahradí každý úsek znakov, pre ktoré `ponechat` neplatí, jednou medzerou (bez orezania).
pub fn useky_na_medzery(t: &str, ponechat: impl Fn(char) -> bool) -> String {
    let mut v = String::with_capacity(t.len());
    let mut medzera = false;
    for c in t.chars() {
        if ponechat(c) {
            v.push(c);
            medzera = false;
        } else if !medzera {
            v.push(' ');
            medzera = true;
        }
    }
    v
}

/// Názov na porovnanie: malé písmená, latinka bez diakritiky, bez interpunkcie; iné písma ostávajú celé.
pub fn kluc_nazvu(nazov: &str) -> String {
    let mut bez = String::with_capacity(nazov.len());
    let mut latinka = false;
    for c in nazov.chars() {
        if je_kombinacny(c) {
            if !latinka {
                bez.push(c);
            }
            continue;
        }
        match zaklad(c) {
            Some(z) if je_latinka(z) => {
                bez.push(z);
                latinka = true;
            }
            _ => {
                bez.push(c);
                latinka = je_latinka(c);
            }
        }
    }
    let male: String = bez.to_lowercase();
    useky_na_medzery(&male, je_slovny).trim().to_string()
}

/// Kľúč názvu z voliteľného textu (chýbajúci = prázdny).
pub fn kluc_nazvu_opt(nazov: Option<&str>) -> String {
    nazov.map(kluc_nazvu).unwrap_or_default()
}

/// Základ slova bez bežnej koncovky („Hanksom“ → „hanks“); slovo kratšie ako 5 znakov alebo s číslicou ostane.
pub fn kmen(slovo: &str) -> String {
    if slovo.chars().count() < 5 || slovo.chars().any(|c| c.is_ascii_digit()) {
        return slovo.to_string();
    }
    // najdlhšia zhodná koncovka (vzor hľadá najľavejší začiatok)
    const KONCOVKY: [&str; 26] = [
        "ovou", "ovej", "ovho", "ovi", "och", "ami", "ymi", "imi", "ym", "im", "emu", "eho", "ych", "om",
        "em", "ou", "ej", "ia", "ie", "iu", "a", "e", "i", "o", "u", "y",
    ];
    let Some(k) = KONCOVKY.iter().filter(|k| slovo.ends_with(*k)).max_by_key(|k| k.len()) else {
        return slovo.to_string();
    };
    let v = &slovo[..slovo.len() - k.len()];
    if v.chars().count() >= 3 { v.to_string() } else { slovo.to_string() }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn diakritika() {
        assert_eq!(hladkaj("Žltý kôň ÚPĚL"), "zlty kon upel");
        assert_eq!(hladkaj("Łódź ærø Straße"), "łodz ærø straße");
        assert_eq!(kluc_nazvu("Oceľové  nebo!"), "ocelove nebo");
        assert_eq!(kluc_nazvu("Доктор Й"), "доктор й");
        assert_eq!(kmen("hanksom"), "hanks");
        assert_eq!(kmen("vymyslenym"), "vymyslen");
        assert_eq!(kmen("film"), "film");
    }
}
