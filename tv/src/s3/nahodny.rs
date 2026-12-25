//! **H172 – filtre Náhodného výberu** (vlastník 9. 12. 2026, body 3a–g a 9): obrazovka „Náhodný výber“ je režim
//! knižnice ([`super::KniznicaS3::nahodneho`]) – hlavička „Náhodný výber“, vpravo tlačidlá **Ďalšie návrhy**
//! a **Filtre:** so zhrnutím zvolených filtrov malým písmom („žiadny filter“), pod nimi mriežka N návrhov.
//!
//! Filtre: **Druh** (Všetko / Film / Seriál, predvolene Všetko – bod 9), **Žáner**, **Krajina pôvodu**, **Jazyk zvuku**,
//! **Jazyk titulkov** a **H411 Jazyk originálu** – v každom **viac hodnôt** (bod 3d; v rámci filtra „alebo“, medzi filtrami „a“) – a **Počet
//! návrhov** 1–20 (predvolene 10, bod 3g). Dotazy na server skladá klient `lyra-s3` (`kandidati` – jedna hodnota
//! na parameter); krajinu pôvodu server nemá – filtruje hostiteľ.
//!
//! Uložené nastavenie (slot `KNIZNICA`, riadok `nahodny …`): `v2;d=vsetko|film|serial;g=a,b;k=…;jo=…;zv=…;ti=…;n=10` –
//! hodnoty s `%`, `;`, `=`, `,` a riadiacimi znakmi ako `%XX`. Starý riadok `v1;g=…;k=…;zv=…;ti=…` (H121 – jedna
//! hodnota) sa prečíta ako zoznam s jednou hodnotou, druh Všetko, 10 návrhov.

use crate::texty::{self, Jazyk};

/// Najviac návrhov naraz (bod 3g).
pub const NAJVIAC_NAVRHOV: u8 = 20;
/// Predvolený počet návrhov.
pub const PREDVOLENE_NAVRHOV: u8 = 10;
/// Najviac hodnôt v jednom filtri (obrana – rovnaké ako klient).
const NAJVIAC_HODNOT: usize = 32;

/// Druh titulov náhodného výberu (bod 9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DruhNahodneho {
    #[default]
    Vsetko,
    Film,
    Serial,
}

impl DruhNahodneho {
    pub const VSETKY: [DruhNahodneho; 3] =
        [DruhNahodneho::Vsetko, DruhNahodneho::Film, DruhNahodneho::Serial];

    /// Kľúč textu (meno na obrazovke).
    pub fn kluc(self) -> &'static str {
        match self {
            DruhNahodneho::Vsetko => "s3.nahodny.vsetko",
            DruhNahodneho::Film => "s3.nahodny.film",
            DruhNahodneho::Serial => "s3.nahodny.serial",
        }
    }

    fn text_nastavenia(self) -> &'static str {
        match self {
            DruhNahodneho::Vsetko => "vsetko",
            DruhNahodneho::Film => "film",
            DruhNahodneho::Serial => "serial",
        }
    }

    /// `kind` servera (`None` = filmy aj seriály jedným dotazom).
    pub fn druh_servera(self) -> Option<&'static str> {
        match self {
            DruhNahodneho::Vsetko => None,
            DruhNahodneho::Film => Some("movie"),
            DruhNahodneho::Serial => Some("series"),
        }
    }
}

/// Filtre náhodného výberu (prázdny zoznam = bez filtra).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiltreNahodneho {
    pub druh: DruhNahodneho,
    /// mená žánrov zo servera (`GET /genres`)
    pub zanre: Vec<String>,
    /// krajiny pôvodu (ISO 3166-1 alebo meno, ako ich pozná hostiteľ)
    pub krajiny: Vec<String>,
    /// jazyky zvuku (ISO 639-1, napr. `cs`)
    pub jazyky_zvuku: Vec<String>,
    /// jazyky titulkov
    pub jazyky_titulkov: Vec<String>,
    /// **H411:** jazyky originálu (ISO 639-1 – jazyk, v ktorom bol titul natočený; filtruje hostiteľ, server ho nevie)
    pub jazyky_originalu: Vec<String>,
    /// počet návrhov 1–20
    pub pocet: u8,
}

impl Default for FiltreNahodneho {
    fn default() -> Self {
        FiltreNahodneho {
            druh: DruhNahodneho::Vsetko,
            zanre: Vec::new(),
            krajiny: Vec::new(),
            jazyky_zvuku: Vec::new(),
            jazyky_titulkov: Vec::new(),
            jazyky_originalu: Vec::new(),
            pocet: PREDVOLENE_NAVRHOV,
        }
    }
}

/// `%`, `;`, `=`, `,` a riadiace znaky ako `%XX`.
fn zakoduj(h: &str) -> String {
    let mut v = String::new();
    for c in h.chars() {
        if matches!(c, '%' | ';' | '=' | ',') || c.is_control() {
            let mut b = [0u8; 4];
            for x in c.encode_utf8(&mut b).bytes() {
                v.push_str(&format!("%{x:02X}"));
            }
        } else {
            v.push(c);
        }
    }
    v
}

fn dekoduj(h: &str) -> String {
    let b = h.as_bytes();
    let mut v = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
        if b[i] == b'%'
            && i + 2 < b.len()
            && let (Some(a), Some(c)) = (hex(b[i + 1]), hex(b[i + 2]))
        {
            v.push(a * 16 + c);
            i += 3;
        } else {
            v.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&v).into_owned()
}

/// Hodnoty oddelené čiarkou (dekódované, orezané, neprázdne, bez opakovania).
fn hodnoty(t: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for h in t.split(',').map(dekoduj) {
        let h = h.trim().to_string();
        if !h.is_empty() && !v.contains(&h) && v.len() < NAJVIAC_HODNOT {
            v.push(h);
        }
    }
    v
}

/// **H411:** jazyky v zozname filtra Jazyk originálu – najprv tie, v ktorých vlastník najčastejšie hľadá (kórejčina,
/// japončina, čínština – ich tituly sa podľa krajiny hľadali zle; čeština, slovenčina, angličtina), potom ostatné
/// bežné jazyky filmov. Mená v cs/sk/en dá tabuľka mien jazykov (`jazyky.rs`).
pub const JAZYKY_ORIGINALU: [&str; 30] = [
    "ko", "ja", "zh", "cs", "sk", "en", "fr", "de", "es", "it", "ru", "pl", "hu", "sv", "da", "no", "fi",
    "is", "nl", "pt", "el", "tr", "uk", "hi", "th", "he", "ar", "fa", "id", "ro",
];

/// **H411 (vlastník 24. 12.: „jazyk originálu sa na 90 % zhoduje s krajinou“):** hlavný jazyk krajiny pôvodu
/// (ISO 3166-1 → ISO 639-1) – záloha jazyka originálu, keď ho nedá server, zberač ani písmo pôvodného názvu.
/// Len krajiny s jedným jasne prevládajúcim jazykom filmov (nie napr. Belgicko, Švajčiarsko, Kanada) **\[H\]**.
pub fn jazyk_krajiny(kod: &str) -> Option<&'static str> {
    const TABULKA: [(&str, &str); 46] = [
        ("KR", "ko"),
        ("KP", "ko"),
        ("JP", "ja"),
        ("CN", "zh"),
        ("TW", "zh"),
        ("HK", "zh"),
        ("CZ", "cs"),
        ("SK", "sk"),
        ("US", "en"),
        ("GB", "en"),
        ("IE", "en"),
        ("AU", "en"),
        ("NZ", "en"),
        ("FR", "fr"),
        ("DE", "de"),
        ("AT", "de"),
        ("ES", "es"),
        ("MX", "es"),
        ("AR", "es"),
        ("CO", "es"),
        ("CL", "es"),
        ("IT", "it"),
        ("RU", "ru"),
        ("PL", "pl"),
        ("HU", "hu"),
        ("SE", "sv"),
        ("DK", "da"),
        ("NO", "no"),
        ("FI", "fi"),
        ("IS", "is"),
        ("NL", "nl"),
        ("PT", "pt"),
        ("BR", "pt"),
        ("GR", "el"),
        ("TR", "tr"),
        ("UA", "uk"),
        ("TH", "th"),
        ("IL", "he"),
        ("IR", "fa"),
        ("ID", "id"),
        ("RO", "ro"),
        ("HR", "hr"),
        ("RS", "sr"),
        ("SI", "sl"),
        ("BG", "bg"),
        ("VN", "vi"),
    ];
    let kod = kod.trim();
    TABULKA.iter().find(|(k, _)| k.eq_ignore_ascii_case(kod)).map(|(_, j)| *j)
}

/// **H411:** jazyk originálu z krajín pôvodu titulu – len keď všetky jeho krajiny majú ten istý jazyk
/// ([`jazyk_krajiny`]; „US, GB“ → `en`, koprodukcia „FR, DE“ → nevedno).
pub fn jazyk_z_krajin(krajiny: &[String]) -> Option<&'static str> {
    let mut jazyk = None;
    for k in krajiny {
        let j = jazyk_krajiny(&super::kniznica::kod_krajiny(k))?;
        if jazyk.is_some_and(|x| x != j) {
            return None;
        }
        jazyk = Some(j);
    }
    jazyk
}

/// **H411:** platný kód jazyka originálu (ISO 639-1 z tabuľky mien jazykov).
fn jazyk_originalu(h: &str) -> bool {
    super::jazyky::kod_639_1(h).is_some_and(|k| k == h)
}

/// Je to jazyk zo zoznamu nastavení (obrana proti poškodenému riadku).
fn jazyk(h: &str) -> bool {
    super::nastavenia::JAZYKY.contains(&h)
}

impl FiltreNahodneho {
    /// Z uloženého riadku (`v2;…`, starý `v1;…`); iná verzia alebo poškodený riadok = predvolené.
    pub fn z_nastavenia(t: &str) -> FiltreNahodneho {
        let mut f = FiltreNahodneho::default();
        let mut casti = t.trim().split(';');
        let v1 = match casti.next() {
            Some("v1") => true,
            Some("v2") => false,
            _ => return f,
        };
        for c in casti {
            let Some((kl, h)) = c.split_once('=') else { continue };
            let zoznam = if v1 { vec![dekoduj(h).trim().to_string()] } else { hodnoty(h) };
            let zoznam: Vec<String> = zoznam.into_iter().filter(|x| !x.is_empty()).collect();
            match kl {
                "d" => {
                    f.druh = match h {
                        "film" => DruhNahodneho::Film,
                        "serial" => DruhNahodneho::Serial,
                        _ => DruhNahodneho::Vsetko,
                    }
                }
                "g" => f.zanre = zoznam,
                // H207: krajiny ako kódy ISO 3166-1 (staré uložené mená sa prevedú, neznáme ostanú)
                "k" => {
                    let mut v: Vec<String> = Vec::new();
                    for h in zoznam.iter().map(|h| super::kniznica::kod_krajiny(h)) {
                        if !v.contains(&h) {
                            v.push(h);
                        }
                    }
                    f.krajiny = v;
                }
                "zv" => f.jazyky_zvuku = zoznam.into_iter().filter(|x| jazyk(x)).collect(),
                "ti" => f.jazyky_titulkov = zoznam.into_iter().filter(|x| jazyk(x)).collect(),
                // H411: jazyk originálu – kód ISO 639-1 z tabuľky mien jazykov
                "jo" => f.jazyky_originalu = zoznam.into_iter().filter(|x| jazyk_originalu(x)).collect(),
                "n" => f.pocet = h.parse::<u8>().unwrap_or(PREDVOLENE_NAVRHOV).clamp(1, NAJVIAC_NAVRHOV),
                // staré H121 (rok, rozlíšenie, HDR, Atmos) a neznáme časti sa vynechajú
                _ => {}
            }
        }
        f
    }

    /// Riadok nastavenia (verzia 2) – [`Self::z_nastavenia`] ho prečíta späť.
    pub fn nastavenie(&self) -> String {
        let mut v = vec!["v2".to_string(), format!("d={}", self.druh.text_nastavenia())];
        for (k, h) in [
            ("g", &self.zanre),
            ("k", &self.krajiny),
            ("zv", &self.jazyky_zvuku),
            ("ti", &self.jazyky_titulkov),
            ("jo", &self.jazyky_originalu),
        ] {
            if !h.is_empty() {
                v.push(format!("{k}={}", h.iter().map(|x| zakoduj(x)).collect::<Vec<_>>().join(",")));
            }
        }
        v.push(format!("n={}", self.pocet.clamp(1, NAJVIAC_NAVRHOV)));
        v.join(";")
    }

    /// Kľúč zásobníka kandidátov – filtre bez počtu (iný počet = ten istý zásobník).
    pub fn kluc_zasobnika(&self) -> String {
        FiltreNahodneho { pocet: PREDVOLENE_NAVRHOV, ..self.clone() }.nastavenie()
    }

    /// Hodnoty pre klienta servera (`lyra_s3::kandidati`) – bez krajín (server ich nevie).
    pub fn hodnoty(&self) -> lyra_s3::HodnotyFiltra {
        lyra_s3::HodnotyFiltra {
            druh: self.druh.druh_servera().map(String::from),
            zanre: self.zanre.clone(),
            jazyky_zvuku: self.jazyky_zvuku.clone(),
            jazyky_titulkov: self.jazyky_titulkov.clone(),
        }
    }

    /// Bez akéhokoľvek filtra (druh Všetko, žiadne hodnoty).
    pub fn bez_filtra(&self) -> bool {
        self.druh == DruhNahodneho::Vsetko
            && self.zanre.is_empty()
            && self.krajiny.is_empty()
            && self.jazyky_zvuku.is_empty()
            && self.jazyky_titulkov.is_empty()
            && self.jazyky_originalu.is_empty()
    }

    /// Počet zvolených hodnôt filtra `r` (riadok panela).
    pub fn pocet_hodnot(&self, r: RiadokNahodneho) -> usize {
        self.hodnoty_riadku(r).map_or(0, Vec::len)
    }

    /// Zoznam hodnôt riadku (Druh a Počet zoznam nemajú).
    pub fn hodnoty_riadku(&self, r: RiadokNahodneho) -> Option<&Vec<String>> {
        match r {
            RiadokNahodneho::Zaner => Some(&self.zanre),
            RiadokNahodneho::Krajina => Some(&self.krajiny),
            RiadokNahodneho::JazykZvuku => Some(&self.jazyky_zvuku),
            RiadokNahodneho::JazykTitulkov => Some(&self.jazyky_titulkov),
            RiadokNahodneho::JazykOriginalu => Some(&self.jazyky_originalu),
            RiadokNahodneho::Druh | RiadokNahodneho::Pocet => None,
        }
    }

    /// Zoznam hodnôt riadku na zmenu.
    pub fn hodnoty_riadku_mut(&mut self, r: RiadokNahodneho) -> Option<&mut Vec<String>> {
        match r {
            RiadokNahodneho::Zaner => Some(&mut self.zanre),
            RiadokNahodneho::Krajina => Some(&mut self.krajiny),
            RiadokNahodneho::JazykZvuku => Some(&mut self.jazyky_zvuku),
            RiadokNahodneho::JazykTitulkov => Some(&mut self.jazyky_titulkov),
            RiadokNahodneho::JazykOriginalu => Some(&mut self.jazyky_originalu),
            RiadokNahodneho::Druh | RiadokNahodneho::Pocet => None,
        }
    }

    /// Prepne hodnotu `h` v zozname riadku `r` (zvolená → preč, inak pridať na koniec).
    pub fn prepni(&mut self, r: RiadokNahodneho, h: &str) {
        if let Some(v) = self.hodnoty_riadku_mut(r) {
            match v.iter().position(|x| x == h) {
                Some(i) => {
                    v.remove(i);
                }
                None if v.len() < NAJVIAC_HODNOT => v.push(h.to_string()),
                None => {}
            }
        }
    }

    /// Meno hodnoty na obrazovke (jazyk menom, ostatné ako sú).
    pub fn meno_hodnoty(j: Jazyk, r: RiadokNahodneho, h: &str) -> String {
        match r {
            RiadokNahodneho::JazykZvuku
            | RiadokNahodneho::JazykTitulkov
            | RiadokNahodneho::JazykOriginalu => super::meno_jazyka(j, h),
            // H207: krajina menom v jazyku rozhrania (ISO 3166-1)
            RiadokNahodneho::Krajina => super::kniznica::meno_krajiny(j, h),
            _ => h.to_string(),
        }
    }

    /// Hodnota riadku vpravo v paneli („Všetky“, „Horor, Thriller“, „Film“, „10“).
    pub fn text_riadku(&self, j: Jazyk, r: RiadokNahodneho) -> String {
        match r {
            RiadokNahodneho::Druh => texty::text(j, self.druh.kluc()).to_string(),
            RiadokNahodneho::Pocet => self.pocet.to_string(),
            r => match self.hodnoty_riadku(r) {
                Some(v) if !v.is_empty() => {
                    v.iter().map(|h| Self::meno_hodnoty(j, r, h)).collect::<Vec<_>>().join(", ")
                }
                _ => texty::text(j, "s3.kniznica.f.vsetky").to_string(),
            },
        }
    }

    /// **Riadok zvolených filtrov** pod nadpisom obrazovky (bod 3a): „žiadny filter“ alebo „Film · Žáner – Horor,
    /// Thriller · Jazyk zvuku – Čeština“.
    pub fn zhrnutie(&self, j: Jazyk) -> String {
        self.zhrnutie_s(j, false)
    }

    /// **Nález H181 D3:** kratšie zhrnutie, keď sa celé nezmestí ani do dvoch riadkov – z každého filtra prvá
    /// hodnota a počet ďalších („Žáner – Horor +2“).
    pub fn zhrnutie_kratke(&self, j: Jazyk) -> String {
        self.zhrnutie_s(j, true)
    }

    fn zhrnutie_s(&self, j: Jazyk, kratke: bool) -> String {
        if self.bez_filtra() {
            return texty::text(j, "s3.nahodny.ziadny_filter").to_string();
        }
        let mut casti = Vec::new();
        if self.druh != DruhNahodneho::Vsetko {
            casti.push(texty::text(j, self.druh.kluc()).to_string());
        }
        for r in [
            RiadokNahodneho::Zaner,
            RiadokNahodneho::Krajina,
            RiadokNahodneho::JazykOriginalu,
            RiadokNahodneho::JazykZvuku,
            RiadokNahodneho::JazykTitulkov,
        ] {
            let n = self.pocet_hodnot(r);
            if n == 0 {
                continue;
            }
            let hodnota = match self.hodnoty_riadku(r).and_then(|v| v.first()) {
                Some(h) if kratke && n > 1 => format!("{} +{}", Self::meno_hodnoty(j, r, h), n - 1),
                _ => self.text_riadku(j, r),
            };
            casti.push(format!("{} – {hodnota}", texty::text(j, r.kluc())));
        }
        casti.join(" · ")
    }
}

/// Riadok panela filtrov náhodného výberu (v tomto poradí; za nimi „Zobraziť návrhy“).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RiadokNahodneho {
    Druh,
    Zaner,
    Krajina,
    /// **H411:** jazyk originálu (jazyk, v ktorom bol titul natočený – nie zvuková stopa)
    JazykOriginalu,
    JazykZvuku,
    JazykTitulkov,
    Pocet,
}

impl RiadokNahodneho {
    /// Kľúč textu riadku.
    pub fn kluc(self) -> &'static str {
        match self {
            RiadokNahodneho::Druh => "s3.nahodny.druh",
            RiadokNahodneho::Zaner => "s3.kniznica.f.zaner",
            RiadokNahodneho::Krajina => "s3.kniznica.f.krajina",
            RiadokNahodneho::JazykZvuku => "s3.kniznica.f.jazyk_zvuku",
            RiadokNahodneho::JazykTitulkov => "s3.kniznica.f.jazyk_titulkov",
            RiadokNahodneho::JazykOriginalu => "s3.kniznica.f.jazyk_originalu",
            RiadokNahodneho::Pocet => "s3.nahodny.pocet",
        }
    }

    /// Viac hodnôt (zaškrtávanie) – Druh a Počet majú jednu (krúžok).
    pub fn viac_hodnot(self) -> bool {
        !matches!(self, RiadokNahodneho::Druh | RiadokNahodneho::Pocet)
    }
}

/// Stav obrazovky Náhodný výber (hlásenie v mriežke, kým nie sú návrhy).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StavNahodneho {
    /// ešte nič (hostiteľ návrhy vypýta)
    #[default]
    Prazdny,
    /// hostiteľ hľadá – „Hľadám…“
    Hladam,
    /// návrhy sú na obrazovke (`z_kolkych` kandidátov, `opakuju_sa` = nevidených nebolo dosť)
    Navrhy { z_kolkych: usize, opakuju_sa: bool },
    /// pre filtre sa nič nenašlo (aj filter bez platnej hodnoty)
    Nic,
    /// **H224:** filter Krajina pôvodu zatiaľ nič nenašiel, krajiny titulov sa ešte dopĺňajú – `s_krajinou` z `titulov`
    /// zozbieraných titulov ju už má
    KrajinyDoplnaju { s_krajinou: usize, titulov: usize },
    /// priveľa kombinácií filtrov – zúžiť
    PrilisVela,
    /// server neodpovedá
    Chyba,
    /// **H172b (vlastník 10. 12. 19:05):** filtre vymazané – obrazovka prázdna, kým vlastník nezvolí filter,
    /// šablónu (Moje filtre) alebo Ďalšie návrhy
    Vymazane,
}

/// **H172b:** najviac šablón filtrov (Moje filtre) na konto.
pub const NAJVIAC_SABLON: usize = 30;
/// **H172b:** najdlhšie meno šablóny (znakov).
pub const NAJDLHSIE_MENO_SABLONY: usize = 40;

/// **H172b (vlastník 10. 12. 19:05–19:09) – šablóna filtrov („Moje filtre“):** meno a celá kombinácia filtrov
/// Náhodného výberu. **Súkromie:** `Debug` bez mena (mená šablón nikdy do denníka).
#[derive(Clone, PartialEq, Eq)]
pub struct SablonaFiltrov {
    pub meno: String,
    pub filtre: FiltreNahodneho,
}

impl std::fmt::Debug for SablonaFiltrov {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "SablonaFiltrov(meno {} znakov, {})",
            self.meno.chars().count(),
            self.filtre.pocet_hodnot_spolu()
        )
    }
}

impl FiltreNahodneho {
    /// Počet zvolených hodnôt všetkých filtrov (Druh iný ako Všetko sa ráta ako jedna) – do `Debug` šablóny.
    pub fn pocet_hodnot_spolu(&self) -> usize {
        usize::from(self.druh != DruhNahodneho::Vsetko)
            + self.zanre.len()
            + self.krajiny.len()
            + self.jazyky_zvuku.len()
            + self.jazyky_titulkov.len()
            + self.jazyky_originalu.len()
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// H411: jazyk originálu z krajín pôvodu – len keď majú všetky krajiny ten istý jazyk.
    #[test]
    fn jazyk_z_krajin_povodu() {
        let k = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(jazyk_z_krajin(&k(&["KR"])), Some("ko"));
        assert_eq!(jazyk_z_krajin(&k(&["US", "GB"])), Some("en"));
        assert_eq!(jazyk_z_krajin(&k(&["FR", "DE"])), None);
        assert_eq!(jazyk_z_krajin(&k(&["CH"])), None, "viacjazyčná krajina – nevedno");
        assert_eq!(jazyk_z_krajin(&[]), None);
        assert_eq!(jazyk_krajiny("kr"), Some("ko"));
    }

    #[test]
    fn nastavenie_v2_tam_a_spat_a_v1() {
        let f = FiltreNahodneho {
            druh: DruhNahodneho::Serial,
            zanre: vec!["Horor".into(), "Akcia, dobrodružstvo".into(), "50%;=x".into()],
            krajiny: vec!["CZ".into()],
            jazyky_zvuku: vec!["cs".into(), "sk".into()],
            jazyky_titulkov: Vec::new(),
            jazyky_originalu: vec!["ko".into(), "ja".into()],
            pocet: 7,
        };
        let t = f.nastavenie();
        assert!(
            t.starts_with(
                "v2;d=serial;g=Horor,Akcia%2C dobrodružstvo,50%25%3B%3Dx;k=CZ;zv=cs,sk;jo=ko,ja;n=7"
            ),
            "{t}"
        );
        assert_eq!(FiltreNahodneho::z_nastavenia(&t), f);
        // H411: neplatný kód jazyka originálu sa vynechá
        assert_eq!(FiltreNahodneho::z_nastavenia("v2;jo=ko,xx,KO").jazyky_originalu, ["ko"]);
        // starý riadok H121: jedna hodnota, neznáme časti preč, neplatný jazyk preč
        let s = FiltreNahodneho::z_nastavenia("v1;g=Dráma;k=FR;zv=cs;ti=xx;y=2020;h=1");
        assert_eq!(
            s,
            FiltreNahodneho {
                zanre: vec!["Dráma".into()],
                krajiny: vec!["FR".into()],
                jazyky_zvuku: vec!["cs".into()],
                ..Default::default()
            }
        );
        assert_eq!(FiltreNahodneho::z_nastavenia("zlé"), FiltreNahodneho::default());
        assert_eq!(FiltreNahodneho::z_nastavenia("v2;n=99").pocet, 20);
        assert_eq!(FiltreNahodneho::z_nastavenia("v2;n=0").pocet, 1);
        assert_eq!(FiltreNahodneho::default().nastavenie(), "v2;d=vsetko;n=10");
        assert_eq!(f.kluc_zasobnika(), FiltreNahodneho { pocet: 20, ..f.clone() }.kluc_zasobnika());
    }

    #[test]
    fn zhrnutie_a_hodnoty_pre_server() {
        assert_eq!(FiltreNahodneho::default().zhrnutie(Jazyk::Sk), "žiadny filter");
        let mut f = FiltreNahodneho { druh: DruhNahodneho::Film, ..Default::default() };
        f.prepni(RiadokNahodneho::Zaner, "Horor");
        f.prepni(RiadokNahodneho::Zaner, "Thriller");
        f.prepni(RiadokNahodneho::JazykZvuku, "cs");
        assert_eq!(f.zhrnutie(Jazyk::Sk), "Film · Žáner – Horor, Thriller · Jazyk zvuku – Čeština");
        // H181 D3: kratšie zhrnutie – prvá hodnota a počet ďalších
        f.prepni(RiadokNahodneho::JazykZvuku, "en");
        assert_eq!(f.zhrnutie_kratke(Jazyk::Sk), "Film · Žáner – Horor +1 · Jazyk zvuku – Čeština +1");
        f.prepni(RiadokNahodneho::JazykZvuku, "en");
        assert_eq!(FiltreNahodneho::default().zhrnutie_kratke(Jazyk::Sk), "žiadny filter");
        f.prepni(RiadokNahodneho::Zaner, "Horor");
        assert_eq!(f.zanre, ["Thriller"]);
        let h = f.hodnoty();
        assert_eq!(
            (h.druh.as_deref(), h.zanre.clone(), h.jazyky_zvuku.clone()),
            (Some("movie"), vec!["Thriller".to_string()], vec!["cs".to_string()])
        );
        assert_eq!(FiltreNahodneho::default().hodnoty().druh, None, "Všetko = filmy aj seriály");
        assert_eq!(f.text_riadku(Jazyk::Sk, RiadokNahodneho::JazykTitulkov), "Všetky");
    }
}
