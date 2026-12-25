//! Obrazovky LÝRY pre domáci mediálny server **S3** (fáza S3-3, `claude/lyra-s3.md`): párovanie televízora kódom,
//! domov, knižnica, detail, sezóny a diely, hľadanie, OSD prehrávača, nastavenia.
//!
//! Ako domovská obrazovka TV: **model** (stav, zameranie, odozva na kláves a na údaje zo servera) a **kreslenie** do
//! plátna – nezávisle od hostiteľa (KLÍČ na KMS alebo okno LÝRY). Sieť nerobí táto knižnica: hostiteľ volá
//! rozhranie servera (balík `lyra-s3`), výsledky pošle obrazovke a vykoná [`AkciaS3`]. Meno ani adresa servera sa
//! na obrazovke nepíšu – v textoch je „server médií“.
//!
//! **Chladný systém:** obrazovky nemajú vlastný časovač ani animáciu; prekreslí sa len to, čo sa zmenilo.

pub mod adresa;
pub mod detail;
pub mod domov;
mod jazyky;
pub mod kniznica;
pub mod nahodny;
pub mod nastavenia;
pub mod navigacia;
pub mod osd;
pub mod parovanie;
pub mod plagat;
pub mod prepojenie;
pub mod tematicke;
pub mod titulky;
pub mod titulky_pgs;
pub mod zoznamy;

pub use adresa::{AdresaServera, ObrazovkaAdresy, UdalostAdresy};
pub use detail::{
    DetailS3, JAZYKY_DABINGU, OknoDetailu, UdalostDetailuS3, Zona as ZonaDetailu, ZoznamOkna,
    dovod_nehratelnej, poradie_verzii, poradie_verzii_jazykov, poradie_verzii_volby, verzia_automaticky,
    verzia_hratelna,
};
pub use domov::{
    DomovS3, NAJVIAC_NA_DOMOVE_TV, RAD_NOVO_FILMY, RAD_NOVO_SERIALY, RAD_POKRACOVAT, RAD_SERVERA_NOVE_FILMY,
    RAD_SERVERA_NOVE_SERIALY, RAD_SERVERA_POKRACOVAT, UdalostDomovaS3, kluc_radu_domova, poradie_blokov,
    riadky_domova, titul_domova_tv, tituly_domova_tv, ziadost_plagatu_domova_tv,
};
pub use kniznica::{
    Filter, FiltreKniznice, KniznicaS3, NAJVIAC_POZERANYCH_KRAJIN, OknoMazania, PEVNE_KRAJINY,
    PriebehMazania, StranaKlavesnice, Triedenie, UdalostKniznice, VOLBY, VolbaKniznice, Zalozka,
    ZonaKniznice, kod_krajiny, meno_krajiny,
};
pub use nahodny::{
    DruhNahodneho, FiltreNahodneho, JAZYKY_ORIGINALU, NAJDLHSIE_MENO_SABLONY, NAJVIAC_SABLON,
    RiadokNahodneho, SablonaFiltrov, StavNahodneho, jazyk_krajiny, jazyk_z_krajin,
};
pub use nastavenia::{DIELOV_DO_OTAZKY, PocitadloDielov};
pub use nastavenia::{
    NastaveniaS3, OdozvaNastaveni, OknoNastaveni, PrikazNastaveni, RiadokDomova, RiadokNastaveni,
    SluzbaNastaveni, StlpceZoznamov, TematickeNastavenia, TematickyRiadok, UdajeNastaveni, UdalostNastaveni,
    VelkostTitulkov, VolbaSerialov, VolbaVerzie, nadpis_menu, nadpis_menu_s3, nastav_meno_s3,
    nastav_volbu_verzie, volba_verzie,
};
pub use navigacia::{
    NavigaciaS3, OdozvaNavigacie, POLOZKY_MENU, PolozkaNavigacie, PrikazNavigacie, UdalostNavigacie, menu_s3,
    menu_s3_s_tematickymi, menu_s3_so_stalymi,
};
pub use osd::{
    CastRoviny, KapitolaOsd, ODPOCET_MS, OdozvaOsd, OdpocetOsd, OsdS3, PozadieRoviny, PrikazOsd, RovinaArgb,
    StopaTitulkovOsd, StopaZvukuOsd, TlacidloOsd, UdajeOsd, UdalostOsd, ZonaOsd, argb_roviny,
    text_rozlisenia,
};
pub use parovanie::{ObrazovkaParovania, StavObrazovkyParovania, UdalostParovania};
pub use plagat::{Plagat, je_prazdny, ma_priehladnost, na_podklad, na_rozmer, plagat_z_bajtov, rozmaz};
pub use prepojenie::{ObrazovkaPrepojenia, StavObrazovkyPrepojenia, UdalostPrepojenia};
pub use titulky::{TitulkyS3, UdalostTitulkov};
pub use titulky_pgs::TitulkyPgs;
pub use zoznamy::{
    CielZoznamov, DruhZoznamu, OdozvaZoznamov, POLE_NOVEHO_ZOZNAMU, POLE_SABLONY, PrikazZoznamov,
    UdalostZoznamov, ZameranieZoznamov, ZoznamTitulov, ZoznamyS3,
};

use crate::navigacia::Obdlznik;

thread_local! {
    /// **H411:** písmo obrazovky raz na vlákno – len otázka, či znak má (`Pismo` nie je `Sync`).
    static PISMO_NAZVOV: orchidea_pismo::Pismo = orchidea_pismo::Pismo::stonka();
}

/// **H411:** text má písmo obrazovky celý – bez prepisu do latinky (medzery sa nerátajú).
pub fn zobrazitelny(t: &str) -> bool {
    PISMO_NAZVOV.with(|p| p.zobrazi(t))
}

/// **H411 (vlastník 24. 12.: kórejské názvy ako „????“ – „vtedy nech tam dáva anglický názov“):** názov titulu na
/// obrazovku. Server S3 posiela názov v jazyku svojich metadát (`title`) a pôvodný názov (`original_title`); keď
/// metadáta prekladu nemajú, je aj `title` v pôvodnom písme. Poradie:
/// 1. názov servera (jazyk rozhrania), ak ho písmo má celý;
/// 2. anglický názov (`anglicky` – `SuhrnPolozky::anglicky_nazov`; dodá ho zberač v dátovom vydaní);
/// 3. pôvodný názov, ak ho písmo má (latinka);
/// 4. inak názov servera – písmo ho pri kreslení **prepíše do latinky** (`orchidea_pismo::prepis`: hangul, kana,
///    azbuka, gréčtina; „Goyohan Bam“ namiesto „??? ?“).
pub fn nazov_na_obrazovku<'a>(
    nazov: &'a str,
    povodny: Option<&'a str>,
    anglicky: Option<&'a str>,
) -> &'a str {
    let dobry = |t: &&str| !t.trim().is_empty() && zobrazitelny(t);
    if dobry(&nazov) {
        return nazov;
    }
    anglicky.filter(dobry).or_else(|| povodny.filter(dobry)).unwrap_or(nazov)
}

/// **H411:** názov položky servera na obrazovku ([`nazov_na_obrazovku`]).
pub fn nazov_polozky(p: &lyra_s3::typy::SuhrnPolozky) -> &str {
    nazov_na_obrazovku(&p.nazov, p.povodny_nazov.as_deref(), p.anglicky_nazov.as_deref())
}

/// **H411:** pôvodný názov do riadku detailu – len keď sa líši od názvu na obrazovke a písmo ho má celý (text, ktorý
/// by bol len prepisom či otáznikmi, sa vynechá – vlastník 24. 12.: „· ??? ?? ????“).
pub fn povodny_nazov_riadku(p: &lyra_s3::typy::SuhrnPolozky) -> Option<&str> {
    let ukazany = nazov_polozky(p);
    p.povodny_nazov
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty() && *t != ukazany && *t != p.nazov && zobrazitelny(t))
}

/// **H253 (vlastník 12. 12. skúška 16:22–17:40):** označenie dielu všade rovnako ako na obaloch a v zoznamoch dielov –
/// „S01E01“ (sezóna a diel vždy aspoň dve číslice, E = epizóda, bez medzery a bodky); dvojdiel „S01E05–E06“.
/// Nahrádza „S1 · D1“ (texty `s3.polozka.diel`) – rovnaké v každom jazyku.
pub fn kod_dielu(sezona: u32, diel: u32, diel_do: Option<u32>) -> String {
    match diel_do {
        Some(e) if e > diel => format!("S{sezona:02}E{diel:02}\u{2013}E{e:02}"),
        _ => format!("S{sezona:02}E{diel:02}"),
    }
}

/// Čo má hostiteľ urobiť po udalosti na obrazovke S3.
#[derive(Debug, Clone, PartialEq)]
pub enum AkciaS3 {
    /// nič sa nezmenilo – neprekresľovať
    Nic,
    /// prekresliť oblasť (body 1920 × 1080)
    Prekresli(Obdlznik),
    /// párovanie: požiadať server o nový kód (`POST /auth/pair/start`)
    NovyKod,
    /// párovanie schválené – tokeny sú uložené, prejsť na domov S3
    Prihlaseny,
    /// zavrieť obrazovku (Späť) – návrat na predošlú
    Zavriet,
    /// otvoriť detail položky (identifikátor)
    Otvor(String),
    /// prehrať položku (film, diel; pri seriáli ďalší diel alebo seriál – vyberie server); `od_zaciatku` = nie od
    /// uloženej pozície
    Prehraj { id: String, od_zaciatku: bool },
    /// adresa servera zo zadania (Hotovo) – hostiteľ ju overí; neplatnú vráti `UdalostAdresy::Neplatna`
    Adresa(AdresaServera),
    /// karta „Zobraziť všetko“ na konci radu domova – celý rad ako mriežka (identifikátor bloku; hostiteľ
    /// otvorí knižnicu s triedením alebo zoznam podľa bloku – A 7456077686)
    ZobrazVsetko(String),
    /// prehrať so zvolenou verziou alebo stopami (detail – Verzie, Stopy): `verzia` = `media_file_id`, `zvuk` =
    /// index zvukového prúdu, `titulky` = zvolené titulky (`None` = podľa servera)
    PrehrajVolbu {
        id: String,
        od_zaciatku: bool,
        verzia: Option<String>,
        zvuk: Option<u32>,
        titulky: Option<StopaTitulkov>,
    },
    /// označiť položku (detail – okrúhle tlačidlá): `zapnut` = nový stav; obrazovka ho ukáže hneď, server ho
    /// potvrdí novými údajmi detailu
    Oznac { id: String, co: Oznacenie, zapnut: bool },
    /// pridať položku do zoznamu (detail – Pridať do zoznamu): **H207** – detail otvoril okno so zoznamami, hostiteľ
    /// mu pošle zoznamy používateľa ([`UdalostDetailuS3::Zoznamy`])
    DoZoznamu(String),
    /// **H207:** okno Pridať do zoznamu – titul `id` do vlastného zoznamu `zoznam` (`pridat`) alebo z neho; obrazovka
    /// ✓ prepla hneď, hostiteľ pošle zmenu serveru a výsledok ([`UdalostDetailuS3::VZozname`])
    ZoznamPolozka { zoznam: String, id: String, pridat: bool },
    /// **H207:** okno Pridať do zoznamu → „+ Nový zoznam“: hostiteľ sa spýta na meno, vytvorí zoznam a titul `id`
    /// doň hneď pridá
    NovyZoznamPreTitul(String),
    /// náhodný výber (H121: panel filtrov náhodného výberu v knižnici – „Vybrať náhodný titul“): hostiteľ vyberie
    /// náhodný titul podľa filtra (druh a filtre – bez zoradenia a strany) a otvorí jeho detail; nič →
    /// [`UdalostKniznice::NahodnyNic`]
    Nahodny(Box<lyra_s3::ziadosti::FilterPoloziek>),
    /// **H172 – Náhodný výber** (body 3a–g): hostiteľ vypýta návrhy podľa filtrov (`filtre.pocet` titulov);
    /// `dalsie` = iné ako tie na obrazovke (tlačidlo Ďalšie návrhy, OK na Náhodnom výbere v menu, Zobraziť návrhy).
    /// Obrazovka už ukazuje „Hľadám…“ – hostiteľ ju prekreslí.
    NahodneNavrhy { filtre: Box<FiltreNahodneho>, dalsie: bool },
    /// **H172b:** Moje filtre → „+ Uložiť súčasné filtre“ – hostiteľ sa spýta na meno (zadanie textu) a uloží
    /// šablónu s filtrami na obrazovke
    UlozSablonu,
    /// **H172b:** Upraviť šablóny → Premenovať šablónu s týmto indexom (hostiteľ sa spýta na nové meno)
    PremenujSablonu(usize),
    /// **H172b:** Upraviť šablóny → Zmazať šablónu s týmto indexom
    ZmazSablonu(usize),
    /// **H200:** Upraviť šablóny → Uložiť do súboru `MOJE-FILTRE.TXT` (1. oddiel karty / USB kľúča) – šablóny konta;
    /// hostiteľ odpovie [`UdalostKniznice::Hlasenie`]
    UlozSablonyDoSuboru,
    /// **H200:** Upraviť šablóny → Načítať zo súboru `MOJE-FILTRE.TXT` – pridá a zmení šablóny konta (rovnaké meno
    /// = nové filtre), nič nezmaže; hostiteľ pošle nové šablóny a hlásenie
    NacitajSablonyZoSuboru,
    /// **H248 (vlastník 12. 12. 11:43):** Obľúbené → Vymazať všetko → Áno: hostiteľ zruší obľúbené zoznamu (id
    /// zoznamu na obrazovke) na serveri postupne (najviac ~2 žiadosti za sekundu) a posiela priebeh
    /// ([`UdalostKniznice::Mazanie`])
    VymazOblubene(String),
    /// **H248:** Späť počas mazania – hostiteľ zastaví (vymazané ostanú vymazané) a pošle koniec
    ZastavMazanie,
}

/// Čo sa na položke označuje (detail – okrúhle tlačidlá).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Oznacenie {
    Pozrete,
    Oblubene,
    ChcemVidiet,
}

/// Titulky zvolené v okne Stopy pred prehraním.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopaTitulkov {
    Vypnute,
    /// vložené titulky – index prúdu v súbore
    Prud(u32),
    /// externé titulky – identifikátor stopy zo servera
    Externa(String),
}

/// Obrázok, ktorý má hostiteľ stiahnuť (`Klient::adresa_obrazka(odkaz, Some(šírka × mierka))` + `otvor`),
/// dekódovať ([`plagat_z_bajtov`]) a poslať obrazovke.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZiadostObrazka {
    /// identifikátor položky
    pub id: String,
    /// podpísaná relatívna adresa obrázka zo servera
    pub odkaz: String,
    /// **H224:** záložné obrázky v poradí skúšania, keď `odkaz` nejde stiahnuť ani dekódovať (diel bez záberu →
    /// obrázok seriálu); prázdne = len `odkaz`
    pub zalohy: Vec<String>,
    /// šírka karty v bodoch
    pub sirka: u32,
}

// H168: mená jazykov v jazyku rozhrania (bod 12 vlastníka 9. 12.) – `jazyky.rs`
pub(crate) use jazyky::{meno_jazyka, meno_stopy};

#[cfg(test)]
mod skusky_nazvov {
    use super::*;

    /// **H411:** názov na obrazovku – názov servera, keď ho písmo zobrazí; inak anglický, inak pôvodný v latinke,
    /// inak názov servera (písmo ho prepíše do latinky, nikdy „????“). Vymyslené údaje.
    #[test]
    fn nazov_zobrazitelny_a_zalohy() {
        assert_eq!(nazov_na_obrazovku("Tichá noc", Some("고요한 밤"), None), "Tichá noc");
        assert_eq!(nazov_na_obrazovku("고요한 밤", Some("Silent Night"), None), "Silent Night");
        assert_eq!(nazov_na_obrazovku("고요한 밤", Some("고요한 밤"), Some("Quiet Night")), "Quiet Night");
        assert_eq!(
            nazov_na_obrazovku("고요한 밤", None, Some("  ")),
            "고요한 밤",
            "prázdny anglický sa nepočíta"
        );
        assert!(zobrazitelny("Ďaleko, ďaleko – 2!") && !zobrazitelny("밤"));
        // písmo pri kreslení prepíše hangul do latinky – žiadny „?“
        let p = orchidea_pismo::Pismo::stonka();
        let t = p.do_pisma("고요한 밤");
        assert!(t.chars().all(|c| p.ma(c) || c == ' ') && !t.contains('?'), "{t}");
    }

    /// **H411:** riadok pôvodného názvu v detaile – len zobraziteľný a iný ako názov na obrazovke.
    #[test]
    fn povodny_nazov_len_zobrazitelny() {
        let j = |t: &str, p: Option<&str>| {
            let mut v =
                vec![("id".to_string(), orchidea_media::json::Json::from("x")), ("title".into(), t.into())];
            if let Some(p) = p {
                v.push(("original_title".into(), p.into()));
            }
            orchidea_media::json::Json::Objekt(v)
        };
        let s = |t: &str, p: Option<&str>| lyra_s3::typy::rozober_suhrn(&j(t, p)).expect("súhrn");
        assert_eq!(povodny_nazov_riadku(&s("Tichá noc", Some("Silent Night"))), Some("Silent Night"));
        assert_eq!(
            povodny_nazov_riadku(&s("Tichá noc", Some("고요한 밤"))),
            None,
            "nezobraziteľný – vynechať"
        );
        assert_eq!(
            povodny_nazov_riadku(&s("고요한 밤", Some("Silent Night"))),
            None,
            "už je názvom na obrazovke"
        );
        assert_eq!(nazov_polozky(&s("고요한 밤", Some("Silent Night"))), "Silent Night");
    }
}
