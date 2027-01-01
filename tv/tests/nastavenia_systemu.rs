//! Nastavenia systému TV krabičky: pohyb po riadkoch (nadpisy skupín sa preskakujú, obrazovka sa posúva), výber
//! hodnoty, príkazy pre hostiteľa (jazyk, kalendár mien, veľkosť písma, režim obrazu, výstup zvuku, odkazy na
//! zdroje), riadky len s informáciou; nakreslený obraz pri každej veľkosti písma × 3 jazyky (text v bezpečnej
//! ploche, nie menší ako popis, bez prekrytia, kontrast, jeden rámik); prekreslenie len zmien.

use orchidea_lokalizacia::KalendarMien;
use orchidea_tv::Kluc;
use orchidea_tv::api_tokeny::DruhApi;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::nastavenia::{
    DruhVystupu, NastaveniaSystemu, OknoSystemu, OstrostRozhrania, PrikazSystemu, Pripojenie, RezimObrazu,
    RiadokSystemu, StrankaSystemu, UdajeSystemu, UdalostSystemu, VystupZvuku, nazov_s3_po_starte,
};
use orchidea_tv::navigacia::Obdlznik;
use orchidea_tv::texty::Jazyk;
use orchidea_vzhlad::kontrast::pozadovany_kontrast;
use orchidea_vzhlad::kreslic::{Meranie, merat_kontrast};
use orchidea_vzhlad::miery::{
    MeraniaObrazovky, OkrajeTv, StupnicaTv, TV_AKCIA_BEZ_OREZANIA_X, TV_OKRAJ_BEZ_OREZANIA_X,
    TV_OKRAJ_BEZ_OREZANIA_Y, TV_ZAMERANIE_HRUBKA, TV_ZAMERANIE_ODSTUP, VelkostPisma,
};
use orchidea_vzhlad::prvky_tv::PozadieDomova;
use orchidea_vzhlad::tema::{NOC, TEMY, Tema};

fn udaje(plne: bool) -> UdajeSystemu {
    let rezim =
        |sirka, vyska, obnovovanie_mhz, odporucany| RezimObrazu { sirka, vyska, obnovovanie_mhz, odporucany };
    UdajeSystemu {
        jazyk: Jazyk::Sk,
        kalendar_mien: None,
        velkost_pisma: VelkostPisma::Bezne,
        rezimy: if plne {
            vec![
                rezim(3840, 2160, 60000, false),
                rezim(1920, 1080, 60000, true),
                rezim(1920, 1080, 59940, false),
                rezim(1920, 1080, 50000, false),
                rezim(1280, 720, 60000, false),
            ]
        } else {
            Vec::new()
        },
        rezim: 1,
        ostrost_4k: plne.then_some(OstrostRozhrania::Usporna),
        televizor: plne.then(|| "Televízor v obývačke s veľmi dlhým menom z EDID".to_string()),
        vystupy_zvuku: if plne {
            vec![
                VystupZvuku { druh: DruhVystupu::Hdmi, meno: "Televízor".into() },
                VystupZvuku { druh: DruhVystupu::Analogovy, meno: String::new() },
            ]
        } else {
            vec![VystupZvuku { druh: DruhVystupu::Hdmi, meno: String::new() }]
        },
        vystup_zvuku: 0,
        // H239: riadok „Priestorový zvuk do TV“ – v skúške H239 a rozloženia na 02
        priestorovy_zvuk: None,
        priechod_vzdy: false,
        pripojenie: if plne {
            Pripojenie::Wifi { siet: "Domáca sieť na poschodí".into(), signal: Some(72) }
        } else {
            Pripojenie::Ethernet { rychlost_mbit: Some(100) }
        },
        adresa_ip: plne.then(|| "192.168.1.25".to_string()),
        verzia: "5. 12. 2026 15:50 (c5feeaa)".into(),
        krabicka: "05 X96".into(),
        teplota_c: plne.then_some(52.4),
        // H68: API tokeny – maska od hostiteľa, meno služby z karty
        api_tmdb: plne.then(|| "…cdef".to_string()),
        api_sledovanie: None,
        meno_sledovania: plne.then(|| "Moja služba sledovania z karty s dlhým menom".to_string()),
        // šetrič – rodinný album: pri plných údajoch všetky riadky (interval, H191 „Na obrázku“ – hodiny
        // a prelínanie)
        setric: if plne {
            orchidea_tv::nastavenia::NastaveniaSetrica {
                druh: orchidea_tv::nastavenia::DruhSetrica::Album,
                prelinanie: true,
                ..Default::default()
            }
        } else {
            Default::default()
        },
        // H504: vyrovnanie hlasitosti filmov – v skúške H504
        vyrovnanie_filmov: None,
        // H240: stav balíkov šetriča s fotkami
        stav_balikov: plne.then(|| "Slovensko 120 · Zem z vesmíru 87".to_string()),
        // H241: výsledok importu súkromného balíka do Albumu
        stav_albumu: plne
            .then(|| "Album: zip 1, pridané 12, rovnaké 0, preskočené 0, chyby 0 (950 ms)".to_string()),
        // H174, H201: vzhľad podľa obdobia – predvolene Automaticky
        vzhlad_obdobia: Default::default(),
        okraje_tv: Default::default(),
        okraje_vlastne: false,
        // H327: riadok „Kópia systému“ – v skúške H327
        kopia_systemu: false,
        // H340: server médií hneď po štarte – pri plných údajoch zapnuté a s menom S3
        s3_po_starte: plne,
        meno_s3: plne.then(|| "Kino".to_string()),
        // H383: počet dní počasia na Domove
        dni_pocasia: 3,
        // H357: riadok „Hlásenia chýb“ len v obraze u používateľa – v skúške H357
        hlasenia_von: None,
        // H376: riadok „Vypnúť krabičku“ – v skúške H376
        vypnut_krabicku: false,
        // H409: kvalita filmov IPTV (karta je) – pri plných údajoch predvolené Full HD
        iptv_kvalita_4k: plne.then_some(false),
        // H441: pamätať polohu IPTV – v skúške H441 (`iptv_h441.rs`)
        iptv_pamatat_polohu: None,
        // H420: rozloženie klávesnice – predvolené podľa jazyka
        klavesnica: Vec::new(),
        // H437: abecedná klávesnica, písanie číslicami
        klavesnica_abecedna: plne,
        pisanie_prediktivne: false,
        // fronta C bod 7: časovač vypnutia (riadok v skupine Filmy a televízia)
        casovac: plne.then_some(Some(orchidea_tv::casovac::VolbaCasovaca::Minuty(30))),
    }
}

fn k(n: &mut NastaveniaSystemu, kl: Kluc) -> Option<PrikazSystemu> {
    n.udalost(UdalostSystemu::Kluc(kl)).prikaz
}

/// Posunie zameranie na riadok `r` šípkami – **H422:** hľadá od začiatku otvorenej stránky (Dole po koniec), potom
/// na druhej stránke (zo Základných „Rozšírené nastavenia ›“ – Koniec a OK, z Rozšírených Späť).
fn na(n: &mut NastaveniaSystemu, r: RiadokSystemu) {
    for _ in 0..3 {
        k(n, Kluc::Zaciatok);
        loop {
            if n.zameranie() == Some(r) {
                return;
            }
            let pred = n.zameranie();
            k(n, Kluc::Dole);
            if n.zameranie() == pred {
                break;
            }
        }
        prepni(n);
    }
    panic!("riadok {r:?} nie je");
}

/// **H422:** druhá stránka ovládačom – zo Základných posledný riadok „Rozšírené nastavenia ›“ a OK, z Rozšírených
/// Späť.
fn prepni(n: &mut NastaveniaSystemu) {
    match n.stranka() {
        StrankaSystemu::Zakladne => {
            k(n, Kluc::Koniec);
            assert_eq!(n.zameranie(), Some(RiadokSystemu::Rozsirene), "posledný riadok Základných");
            assert_eq!(k(n, Kluc::Ok), None);
            assert_eq!(n.stranka(), StrankaSystemu::Rozsirene);
        }
        StrankaSystemu::Rozsirene => {
            assert_eq!(k(n, Kluc::Spat), None);
            assert_eq!(n.stranka(), StrankaSystemu::Zakladne);
        }
    }
}

/// **H422:** nové Nastavenia otvorené na stránke Rozšírené (ovládačom).
fn rozsirene(st: StupnicaTv, u: UdajeSystemu) -> NastaveniaSystemu {
    let mut n = NastaveniaSystemu::nove(st, u);
    prepni(&mut n);
    n
}

/// H41 (vlastník 6. 12.): Home / End = prvý / posledný riadok, Page Up / Page Down (CH±) o stranu – nie o 1;
/// vo výbere rovnako.
#[test]
fn zaciatok_koniec_strana() {
    let mut n = NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, udaje(true));
    assert_eq!(n.zameranie(), Some(RiadokSystemu::Jazyk));
    assert!(n.udalost(UdalostSystemu::Kluc(Kluc::Koniec)).prekresli.is_some());
    // H422: posledný riadok Základných – „Rozšírené nastavenia ›“
    assert_eq!(n.zameranie(), Some(RiadokSystemu::Rozsirene));
    assert_eq!(n.udalost(UdalostSystemu::Kluc(Kluc::Koniec)).prekresli, None, "na konci nič");
    assert_eq!(n.udalost(UdalostSystemu::Kluc(Kluc::StranaDole)).prekresli, None);
    k(&mut n, Kluc::Zaciatok);
    assert_eq!(n.zameranie(), Some(RiadokSystemu::Jazyk));
    assert_eq!(n.udalost(UdalostSystemu::Kluc(Kluc::StranaHore)).prekresli, None, "na začiatku nič");
    // strana dole preskočí viac riadkov ako šípka; strana hore sa vráti
    k(&mut n, Kluc::StranaDole);
    let z = n.zameranie().unwrap();
    assert!(
        !matches!(z, RiadokSystemu::Jazyk | RiadokSystemu::KalendarMien | RiadokSystemu::VelkostPisma),
        "strana = viac riadkov: {z:?}"
    );
    k(&mut n, Kluc::StranaHore);
    assert_eq!(n.zameranie(), Some(RiadokSystemu::Jazyk));
    // výber veľkosti písma: End → Najväčšie, Home → Bežné (prvá), PgDn na koniec krátkeho výberu
    na(&mut n, RiadokSystemu::VelkostPisma);
    k(&mut n, Kluc::Ok);
    k(&mut n, Kluc::Koniec);
    assert_eq!(n.okno(), OknoSystemu::Vyber(RiadokSystemu::VelkostPisma, 3));
    k(&mut n, Kluc::Zaciatok);
    assert_eq!(n.okno(), OknoSystemu::Vyber(RiadokSystemu::VelkostPisma, 0));
    k(&mut n, Kluc::StranaDole);
    assert_eq!(n.okno(), OknoSystemu::Vyber(RiadokSystemu::VelkostPisma, 3));
}

/// Skok na písmeno (vlastník 6. 12.): v zozname podľa mena riadka (V → Veľkosť písma, opakované → Výstup zvuku,
/// Verzia systému), vo výbere podľa mena voľby.
#[test]
fn skok_na_pismeno() {
    let mut n = NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, udaje(true));
    k(&mut n, Kluc::Znak('v'));
    assert_eq!(n.zameranie(), Some(RiadokSystemu::VelkostPisma));
    // H174, H201: Vzhľad (skupina Obraz) je medzi Veľkosťou písma a Výstupom zvuku
    k(&mut n, Kluc::Znak('V'));
    assert_eq!(n.zameranie(), Some(RiadokSystemu::VzhladObdobia));
    k(&mut n, Kluc::Znak('v'));
    assert_eq!(n.zameranie(), Some(RiadokSystemu::VystupZvuku));
    // H173: „Vyskúšať šetrič“
    k(&mut n, Kluc::Znak('v'));
    assert_eq!(n.zameranie(), Some(RiadokSystemu::SetricUkazka));
    k(&mut n, Kluc::Znak('v'));
    assert_eq!(n.zameranie(), Some(RiadokSystemu::Verzia));
    // H422: „Rozšírené nastavenia“
    k(&mut n, Kluc::Znak('r'));
    assert_eq!(n.zameranie(), Some(RiadokSystemu::Rozsirene));
    k(&mut n, Kluc::Cislica(5));
    assert_eq!(n.zameranie(), Some(RiadokSystemu::Jazyk), "5 = j k l");
    // výber veľkosti písma: N → Najväčšie
    na(&mut n, RiadokSystemu::VelkostPisma);
    k(&mut n, Kluc::Ok);
    k(&mut n, Kluc::Znak('n'));
    assert_eq!(n.okno(), OknoSystemu::Vyber(RiadokSystemu::VelkostPisma, 3));
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::VelkostPisma(VelkostPisma::Najvacsie)));
}

#[test]
fn pohyb_vyber_a_prikazy() {
    use RiadokSystemu as R;
    let mut n = NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, udaje(true));
    // H422: Základné – to, čo potrebuje rodina; na konci „Rozšírené nastavenia ›“
    assert_eq!(n.stranka(), StrankaSystemu::Zakladne);
    assert_eq!(
        n.riadky(),
        [
            R::Jazyk,
            R::KalendarMien,
            // H420: rozloženie klávesnice
            R::Klavesnica,
            R::VelkostPisma,
            R::OkrajeTv,
            R::VzhladObdobia,
            // H383: počet dní počasia na Domove
            R::DniPocasia,
            R::VystupZvuku,
            R::SetricDruh,
            R::SetricPo,
            R::SetricInterval,
            // H191: hodiny a prelínanie v jednom riadku
            R::SetricNaObrazku,
            R::AlbumSukromne,
            // H173: „Vyskúšať šetrič“
            R::SetricUkazka,
            // fronta C bod 7: časovač vypnutia; H409: kvalita filmov IPTV; H340: server médií hneď po štarte
            R::CasovacVypnutia,
            R::IptvKvalita,
            R::S3PoStarte,
            R::Verzia,
            // fronta C bod 3: Pomocník
            R::Pomocnik,
            R::Rozsirene,
        ]
    );
    assert_eq!(n.zameranie(), Some(R::Jazyk));
    // jazyk: výber začína na vybranom (slovenčina je druhá), hore na češtinu
    assert_eq!(k(&mut n, Kluc::Ok), None);
    assert_eq!(n.okno(), OknoSystemu::Vyber(R::Jazyk, 1));
    k(&mut n, Kluc::Hore);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::Jazyk(Jazyk::Cs)));
    assert_eq!(n.okno(), OknoSystemu::Ziadne);
    // kalendár: bez uloženej voľby platí predvolený pre jazyk (teraz čeština → české prednostne)
    k(&mut n, Kluc::Dole);
    k(&mut n, Kluc::Ok);
    assert_eq!(n.okno(), OknoSystemu::Vyber(R::KalendarMien, 0));
    k(&mut n, Kluc::Dole);
    k(&mut n, Kluc::Dole);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::KalendarMien(KalendarMien::Ziadny)));
    // H420: rozloženie klávesnice – bez voľby podľa jazyka (teraz čeština → České + anglické), ◀ zavrie bez zmeny
    k(&mut n, Kluc::Dole);
    k(&mut n, Kluc::Ok);
    assert_eq!(n.okno(), OknoSystemu::Vyber(R::Klavesnica, 1));
    assert_eq!(k(&mut n, Kluc::Vlavo), None);
    assert_eq!(n.okno(), OknoSystemu::Ziadne);
    // veľkosť písma
    k(&mut n, Kluc::Dole);
    assert_eq!(n.zameranie(), Some(R::VelkostPisma));
    k(&mut n, Kluc::Ok);
    k(&mut n, Kluc::Dole);
    k(&mut n, Kluc::Dole);
    k(&mut n, Kluc::Dole);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::VelkostPisma(VelkostPisma::Najvacsie)));
    // výstup zvuku (dva – v Základných)
    na(&mut n, R::VystupZvuku);
    k(&mut n, Kluc::Ok);
    k(&mut n, Kluc::Dole);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::VystupZvuku(1)));
    // šetrič obrazovky (vlastník 7. 12.): album → Nočná orchidea (riadky albumu zmiznú) a späť, po 15 min,
    // prelínanie vypnúť
    use orchidea_tv::nastavenia::DruhSetrica;
    na(&mut n, R::SetricDruh);
    k(&mut n, Kluc::Ok);
    assert_eq!(n.okno(), OknoSystemu::Vyber(R::SetricDruh, 1));
    k(&mut n, Kluc::Hore);
    let Some(PrikazSystemu::Setric(s)) = k(&mut n, Kluc::Ok) else { panic!("šetrič") };
    assert_eq!(s.druh, DruhSetrica::NocnaOrchidea);
    assert!(!n.riadky().contains(&R::SetricInterval) && n.zameranie() == Some(R::SetricDruh));
    k(&mut n, Kluc::Ok);
    k(&mut n, Kluc::Dole);
    let Some(PrikazSystemu::Setric(s)) = k(&mut n, Kluc::Ok) else { panic!("šetrič") };
    assert_eq!(s.druh, DruhSetrica::Album);
    assert!(n.riadky().contains(&R::SetricNaObrazku));
    k(&mut n, Kluc::Dole);
    k(&mut n, Kluc::Ok);
    // H173: voľby „Zapnúť po“ 1, 3, 5, 10 … – 10 min je štvrtá
    assert_eq!(n.okno(), OknoSystemu::Vyber(R::SetricPo, 3));
    k(&mut n, Kluc::Dole);
    let Some(PrikazSystemu::Setric(s)) = k(&mut n, Kluc::Ok) else { panic!("šetrič") };
    assert_eq!((s.po_min, s.druh), (15, DruhSetrica::Album));
    // H191: „Na obrázku“ – Hodiny a prelínanie (uložené) → Hodiny (prelínanie vypnúť)
    na(&mut n, R::SetricNaObrazku);
    k(&mut n, Kluc::Ok);
    assert_eq!(n.okno(), OknoSystemu::Vyber(R::SetricNaObrazku, 1));
    k(&mut n, Kluc::Hore);
    let Some(PrikazSystemu::Setric(s)) = k(&mut n, Kluc::Ok) else { panic!("šetrič") };
    assert!(!s.prelinanie && s.hodiny && s.po_min == 15);
    // H409 kvalita filmov IPTV a pod ňou H340 „Spustiť … hneď po štarte“, potom O systéme
    na(&mut n, R::IptvKvalita);
    k(&mut n, Kluc::Dole);
    assert_eq!(n.zameranie(), Some(R::S3PoStarte));
    k(&mut n, Kluc::Dole);
    assert_eq!(n.zameranie(), Some(R::Verzia));
    assert_eq!(k(&mut n, Kluc::Ok), None, "verzia je len informácia");
    // fronta C bod 3: Pomocník – OK je príkaz pre hostiteľa (obrazovku Pomocníka otvorí on)
    k(&mut n, Kluc::Dole);
    assert_eq!(n.zameranie(), Some(R::Pomocnik));
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::Pomocnik));
    // H422: Rozšírené nastavenia – OK otvorí stránku Rozšírené na prvom riadku
    k(&mut n, Kluc::Dole);
    assert_eq!(n.zameranie(), Some(R::Rozsirene));
    assert_eq!(n.udalost(UdalostSystemu::Kluc(Kluc::Dole)).prekresli, None, "na konci Základných");
    assert_eq!(
        n.udalost(UdalostSystemu::Kluc(Kluc::Ok)).prekresli,
        Some(Obdlznik::novy(0.0, 0.0, 1920.0, 1080.0))
    );
    assert_eq!(n.stranka(), StrankaSystemu::Rozsirene);
    assert_eq!(
        n.riadky(),
        [
            R::Format,
            // H437: abecedná klávesnica, písanie číslicami (T9)
            R::KlavesnicaAbecedna,
            R::PisanieCislicami,
            R::Rezim,
            R::Ostrost4k,
            R::Televizor,
            R::Pripojenie,
            R::ServerMedii,
            R::Doplnky,
            R::ZdrojeIptv,
            R::ApiTelefon,
            R::ApiTmdb,
            R::ApiSledovanie,
            R::Krabicka,
            R::Teplota
        ]
    );
    // formát je len informácia
    assert_eq!(n.zameranie(), Some(R::Format));
    assert_eq!(k(&mut n, Kluc::Ok), None);
    assert_eq!(n.okno(), OknoSystemu::Ziadne);
    // H437: abecedná klávesnica (údaje skúšky: zapnutá), ◀ zavrie bez zmeny
    k(&mut n, Kluc::Dole);
    assert_eq!(n.zameranie(), Some(R::KlavesnicaAbecedna));
    k(&mut n, Kluc::Ok);
    assert_eq!(n.okno(), OknoSystemu::Vyber(R::KlavesnicaAbecedna, 1));
    assert_eq!(k(&mut n, Kluc::Vlavo), None);
    // H437: písanie číslicami – vybrané Viacnásobné stlačenie, ◀ zavrie bez zmeny
    k(&mut n, Kluc::Dole);
    assert_eq!(n.zameranie(), Some(R::PisanieCislicami));
    k(&mut n, Kluc::Ok);
    assert_eq!(n.okno(), OknoSystemu::Vyber(R::PisanieCislicami, 0));
    assert_eq!(k(&mut n, Kluc::Vlavo), None);
    assert_eq!(n.okno(), OknoSystemu::Ziadne);
    // režim obrazu: vybraný druhý (odporúčaný), ◀ zavrie bez zmeny, potom 4K
    k(&mut n, Kluc::Dole);
    k(&mut n, Kluc::Ok);
    assert_eq!(n.okno(), OknoSystemu::Vyber(R::Rezim, 1));
    assert_eq!(k(&mut n, Kluc::Vlavo), None);
    assert_eq!(n.okno(), OknoSystemu::Ziadne);
    k(&mut n, Kluc::Ok);
    k(&mut n, Kluc::Hore);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::Rezim(0)));
    // H49: ostrosť rozhrania pri 4K – vybraná Úsporná, dole Ostrá
    k(&mut n, Kluc::Dole);
    assert_eq!(n.zameranie(), Some(R::Ostrost4k));
    k(&mut n, Kluc::Ok);
    assert_eq!(n.okno(), OknoSystemu::Vyber(R::Ostrost4k, 0));
    k(&mut n, Kluc::Dole);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::Ostrost4k(OstrostRozhrania::Ostra)));
    assert_eq!(n.udaje().ostrost_4k, Some(OstrostRozhrania::Ostra));
    // odkazy na zdroje (server médií – F 7456956623)
    na(&mut n, R::ServerMedii);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::ServerMedii));
    k(&mut n, Kluc::Dole);
    assert_eq!(n.zameranie(), Some(R::Doplnky));
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::Doplnky));
    k(&mut n, Kluc::Dole);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::ZdrojeIptv));
    // H68: API tokeny – telefón alebo PC; TMDB zadaný (Zmeniť, Odobrať); služba nezadaná (len Zadať)
    k(&mut n, Kluc::Dole);
    assert_eq!(n.zameranie(), Some(R::ApiTelefon));
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::ApiSparovanie));
    k(&mut n, Kluc::Dole);
    assert_eq!(k(&mut n, Kluc::Ok), None);
    assert_eq!(n.okno(), OknoSystemu::Vyber(R::ApiTmdb, 0));
    k(&mut n, Kluc::Dole);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::ApiOdober(DruhApi::Tmdb)));
    k(&mut n, Kluc::Ok);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::ApiZadaj(DruhApi::Tmdb)));
    k(&mut n, Kluc::Dole);
    k(&mut n, Kluc::Ok);
    assert_eq!(n.okno(), OknoSystemu::Vyber(R::ApiSledovanie, 0));
    assert_eq!(k(&mut n, Kluc::Dole), None, "služba nezadaná – len Zadať");
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::ApiZadaj(DruhApi::Sledovanie)));
    // o systéme – len informácie, na konci zoznamu ďalej nejde
    na(&mut n, R::Teplota);
    assert_eq!(k(&mut n, Kluc::Ok), None);
    assert_eq!(k(&mut n, Kluc::Dole), None, "na konci zoznamu");
    // H422: Späť z Rozšírených – Základné so zameraním na „Rozšírené nastavenia“; Späť zo Základných zavrie
    assert_eq!(k(&mut n, Kluc::Spat), None);
    assert_eq!((n.stranka(), n.zameranie()), (StrankaSystemu::Zakladne, Some(R::Rozsirene)));
    // znova otvorené Rozšírené – na riadku, z ktorého sa odišlo
    k(&mut n, Kluc::Ok);
    assert_eq!((n.stranka(), n.zameranie()), (StrankaSystemu::Rozsirene, Some(R::Teplota)));
    k(&mut n, Kluc::Spat);
    assert_eq!(k(&mut n, Kluc::Spat), Some(PrikazSystemu::Zavriet));
    // nové údaje bez teploty a 4K: zameranie ostane; s jedným výstupom zvuku je výstup len informácia v Rozšírených
    n.udalost(UdalostSystemu::Udaje(Box::new(udaje(false))));
    assert_eq!(n.zameranie(), Some(R::Rozsirene));
    assert!(!n.riadky().contains(&R::VystupZvuku), "jeden výstup – nie je na výber");
    prepni(&mut n);
    assert_eq!(n.zameranie(), Some(R::Format), "Teplota už nie je – prvý riadok");
    assert!(!n.riadky().contains(&R::Rezim) && !n.riadky().contains(&R::Teplota));
    assert!(!n.riadky().contains(&R::Ostrost4k), "bez 4K (doska alebo televízor) riadok ostrosti nie je");
    na(&mut n, R::VystupZvuku);
    assert_eq!(k(&mut n, Kluc::Ok), None);
    assert_eq!(n.okno(), OknoSystemu::Ziadne);
    // potvrdenie rozlíšenia: odpočet od hostiteľa, predvolene zamerané Vrátiť (náhodné OK nepotvrdí)
    n.udalost(UdalostSystemu::PotvrdRezim(Some(15)));
    assert_eq!(n.okno(), OknoSystemu::PotvrdenieRezimu(15, false));
    assert_eq!(k(&mut n, Kluc::Dole), None, "šípky hore a dole okno ignoruje");
    n.udalost(UdalostSystemu::PotvrdRezim(Some(14)));
    assert_eq!(n.okno(), OknoSystemu::PotvrdenieRezimu(14, false));
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::VratRezim));
    assert_eq!(n.okno(), OknoSystemu::Ziadne);
    n.udalost(UdalostSystemu::PotvrdRezim(Some(15)));
    k(&mut n, Kluc::Vlavo);
    assert_eq!(n.okno(), OknoSystemu::PotvrdenieRezimu(15, true));
    n.udalost(UdalostSystemu::PotvrdRezim(Some(9)));
    assert_eq!(n.okno(), OknoSystemu::PotvrdenieRezimu(9, true), "zameranie ostane pri odpočte");
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::PonechajRezim));
    n.udalost(UdalostSystemu::PotvrdRezim(Some(15)));
    assert_eq!(k(&mut n, Kluc::Spat), Some(PrikazSystemu::VratRezim));
    n.udalost(UdalostSystemu::PotvrdRezim(Some(1)));
    assert!(n.udalost(UdalostSystemu::PotvrdRezim(None)).prekresli.is_some());
    assert_eq!(n.okno(), OknoSystemu::Ziadne);
    assert_eq!(n.udalost(UdalostSystemu::PotvrdRezim(None)).prekresli, None, "zatvorené už bolo");
    // nová stupnica (väčšie písmo): zameranie a stránka ostanú; H170 (K1 kontroly H179) – Rozšírené ostanú
    // v hustej stupnici a v dvoch stĺpcoch, Základné v bežnej (veľkosť písma sa mení práve touto udalosťou)
    let nova = StupnicaTv::pre(&MeraniaObrazovky::z_edid(111, 62, VelkostPisma::Najvacsie));
    n.udalost(UdalostSystemu::Stupnica(nova));
    assert_eq!((n.stranka(), n.zameranie()), (StrankaSystemu::Rozsirene, Some(R::VystupZvuku)));
    assert_eq!(*n.stupnica(), nova.husta());
    assert_eq!(n.stlpcov(), 2);
    k(&mut n, Kluc::Spat);
    assert_eq!(*n.stupnica(), nova, "Základné v bežnej stupnici");
}

fn ramiky(p: &orchidea_pismo::Platno, f: u32) -> usize {
    let (w, h) = (p.sirka, p.vyska);
    let mut videny = vec![false; w * h];
    let mut pocet = 0;
    for start in 0..w * h {
        if videny[start] || p.body[start] != f {
            continue;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        let mut z = vec![start];
        videny[start] = true;
        while let Some(i) = z.pop() {
            let (x, y) = (i % w, i / w);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            for j in [i.wrapping_sub(1), i + 1, i.wrapping_sub(w), i + w] {
                if j < w * h && (j / w == y || j % w == x) && !videny[j] && p.body[j] == f {
                    videny[j] = true;
                    z.push(j);
                }
            }
        }
        if x1 - x0 >= 40 && y1 - y0 >= 40 {
            pocet += 1;
        }
    }
    pocet
}

#[test]
fn obraz_citatelny_pri_kazdej_velkosti_a_jazyku() {
    let velkosti = if cfg!(target_arch = "x86_64") {
        VelkostPisma::VSETKY.to_vec()
    } else {
        vec![VelkostPisma::Najvacsie]
    };
    let mut chyby = Vec::new();
    for vp in velkosti {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        let temy: Vec<&Tema> = if vp == VelkostPisma::Bezne {
            TEMY.iter().copied().filter(|t| t.tmava).collect()
        } else {
            vec![&NOC]
        };
        let mut stavy: Vec<(&str, NastaveniaSystemu)> = Vec::new();
        stavy.push(("začiatok", NastaveniaSystemu::nove(st, udaje(true))));
        // H422: koniec Základných (posun, „Rozšírené nastavenia ›“), začiatok a koniec Rozšírených, výber veľkosti
        // písma (Základné, bežná stupnica)
        let mut z = NastaveniaSystemu::nove(st, udaje(true));
        k(&mut z, Kluc::Koniec);
        stavy.push(("koniec Základných", z));
        stavy.push(("Rozšírené", rozsirene(st, udaje(true))));
        let mut a = NastaveniaSystemu::nove(st, udaje(true));
        na(&mut a, RiadokSystemu::Teplota);
        stavy.push(("koniec", a));
        let mut vp_ = NastaveniaSystemu::nove(st, udaje(true));
        na(&mut vp_, RiadokSystemu::VelkostPisma);
        k(&mut vp_, Kluc::Ok);
        stavy.push(("výber veľkosti písma", vp_));
        let mut b = NastaveniaSystemu::nove(st, udaje(true));
        na(&mut b, RiadokSystemu::Rezim);
        k(&mut b, Kluc::Ok);
        stavy.push(("výber režimu", b));
        let mut c = NastaveniaSystemu::nove(st, udaje(true));
        na(&mut c, RiadokSystemu::KalendarMien);
        k(&mut c, Kluc::Ok);
        stavy.push(("výber kalendára", c));
        let mut d = NastaveniaSystemu::nove(st, udaje(false));
        na(&mut d, RiadokSystemu::Krabicka);
        stavy.push(("málo údajov", d));
        // H68: API tokeny – riadok služby (meno z karty) a výber pri kľúči TMDB
        let mut a1 = NastaveniaSystemu::nove(st, udaje(true));
        na(&mut a1, RiadokSystemu::ApiSledovanie);
        stavy.push(("API tokeny", a1));
        let mut a2 = NastaveniaSystemu::nove(st, udaje(true));
        na(&mut a2, RiadokSystemu::ApiTmdb);
        k(&mut a2, Kluc::Ok);
        stavy.push(("výber TMDB", a2));
        for (s, ponechat) in [(15, true), (8, false)] {
            let mut e = NastaveniaSystemu::nove(st, udaje(true));
            na(&mut e, RiadokSystemu::Rezim);
            e.udalost(UdalostSystemu::PotvrdRezim(Some(s)));
            if ponechat {
                k(&mut e, Kluc::Vlavo);
            }
            stavy.push((if ponechat { "potvrdenie ponechať" } else { "potvrdenie vrátiť" }, e));
        }
        for j in Jazyk::VSETKY {
            for t in &temy {
                let v = Vzhlad { tema: t, pozadie: PozadieDomova::Farebne, jazyk: j };
                for (meno_stavu, s) in &stavy {
                    let meno = format!("{} {} {} {meno_stavu}", vp.text(), j.kod(), t.meno);
                    merat_kontrast(true);
                    let mut kr = s.kresli(&v, 1.0);
                    merat_kontrast(false);
                    let m: Vec<Meranie> = kr.merania.take().unwrap_or_default();
                    for x in &m {
                        if let Some(min) = pozadovany_kontrast(t, x, true)
                            && x.najmensi + 1e-6 < min
                        {
                            chyby.push(format!("{meno}: „{}“ {:.2} : 1, treba {min}", x.co, x.najmensi));
                        }
                        // H170: texty v bezpečnej ploche grafiky (5 % – D2 kontroly H179; podložky riadkov
                        // na 3,5 %); písmo hustej stupnice obrazovky (o 1/3 menšie), nie menšie ako jej popis ani
                        // ako rok pod plagátom (najmenší rez TV)
                        let v_ploche = x.x >= TV_OKRAJ_BEZ_OREZANIA_X - 0.5
                            && x.x + x.w <= 1920.0 - TV_OKRAJ_BEZ_OREZANIA_X + 0.5
                            && x.y >= TV_OKRAJ_BEZ_OREZANIA_Y - 0.5
                            && x.y + x.h <= 1080.0 - TV_OKRAJ_BEZ_OREZANIA_Y + 0.5;
                        if !v_ploche {
                            chyby.push(format!("{meno}: „{}“ mimo bezpečnej plochy", x.co));
                        }
                        let najmensi = s.stupnica().popis.velkost.max(st.rok_karty().velkost);
                        if x.velkost + 1e-3 < najmensi {
                            chyby.push(format!("{meno}: „{}“ menší ako popis", x.co));
                        }
                    }
                    if s.okno() == OknoSystemu::Ziadne {
                        for (i, a) in m.iter().enumerate() {
                            for b in &m[i + 1..] {
                                if a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y {
                                    chyby.push(format!("{meno}: „{}“ sa prekrýva s „{}“", a.co, b.co));
                                }
                            }
                        }
                    }
                    let r = ramiky(&kr.p, t.zameranie);
                    if r != 1 {
                        chyby.push(format!("{meno}: rámikov {r}"));
                    }
                }
            }
        }
    }
    chyby.sort();
    chyby.dedup();
    assert!(chyby.is_empty(), "{}", chyby.join("\n"));
}

#[test]
fn prekreslenie_len_zmien() {
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    for vp in [VelkostPisma::Bezne, VelkostPisma::Najvacsie] {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        let mut n = NastaveniaSystemu::nove(st, udaje(true));
        let mut pred = n.kresli(&v, 1.0).p;
        let mut kroky =
            vec![Kluc::Dole, Kluc::Ok, Kluc::Dole, Kluc::Ok, Kluc::Dole, Kluc::Dole, Kluc::Dole, Kluc::Ok];
        kroky.extend([Kluc::Dole; 14]);
        kroky.extend([Kluc::Hore; 14]);
        kroky.push(Kluc::Spat);
        // H422: do Rozšírených a späť (celé prekreslenie), pohyb v nich
        kroky.extend([Kluc::Koniec, Kluc::Ok, Kluc::Dole, Kluc::Dole, Kluc::Vpravo, Kluc::Spat, Kluc::Hore]);
        let mut udalosti: Vec<UdalostSystemu> = kroky.into_iter().map(UdalostSystemu::Kluc).collect();
        // potvrdenie rozlíšenia: otvorenie, odpočet (len okno), prepnutie, zatvorenie hostiteľom
        udalosti.extend([
            UdalostSystemu::PotvrdRezim(Some(15)),
            UdalostSystemu::PotvrdRezim(Some(14)),
            UdalostSystemu::PotvrdRezim(Some(9)),
            UdalostSystemu::Kluc(Kluc::Vpravo),
            UdalostSystemu::PotvrdRezim(Some(8)),
            UdalostSystemu::PotvrdRezim(None),
            UdalostSystemu::PotvrdRezim(Some(15)),
            UdalostSystemu::Kluc(Kluc::Ok),
        ]);
        for (i, u) in udalosti.into_iter().enumerate() {
            let kl = u.clone();
            let o = n.udalost(u);
            let po = n.kresli(&v, 1.0).p;
            for (b, (x, y)) in pred.body.iter().zip(&po.body).enumerate() {
                if x != y {
                    let (bx, by) = ((b % 1920) as f32 + 0.5, (b / 1920) as f32 + 0.5);
                    let r = o
                        .prekresli
                        .unwrap_or_else(|| panic!("{} krok {i} {kl:?}: zmena bez prekreslenia", vp.text()));
                    assert!(
                        bx >= r.x && bx <= r.x + r.w && by >= r.y && by <= r.y + r.h,
                        "{} krok {i} {kl:?}: {bx},{by} mimo {r:?}",
                        vp.text()
                    );
                }
            }
            pred = po;
        }
    }
}

/// H64 (A 7488953200): podmienky TMDB – veta o použití rozhrania je v skupine O systéme (H422: Rozšírených) pod posledným riadkom
/// a pri jeho zameraní je celá na obrazovke (každá veľkosť písma, každý jazyk; anglická veta vždy).
#[test]
fn veta_tmdb_v_o_systeme() {
    for vp in VelkostPisma::VSETKY {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        for j in Jazyk::VSETKY {
            // H422: v Rozšírených (O systéme) pod posledným riadkom
            let mut n = rozsirene(st, udaje(true));
            k(&mut n, Kluc::Koniec);
            let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
            merat_kontrast(true);
            let mut kr = n.kresli(&v, 1.0);
            merat_kontrast(false);
            let texty: String =
                kr.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect::<Vec<_>>().join(" ");
            assert!(
                texty.contains("This product uses the TMDB API but is not endorsed or certified by TMDB."),
                "{vp:?} {j:?}: veta TMDB nie je na obrazovke: …{}",
                &texty[texty.len().saturating_sub(200)..]
            );
        }
    }
}

/// **H164 (kontrola šetriča, bod 2):** pri šetriči Rodinný album je pod jeho riadkami poznámka, kam dať fotky
/// (`ORCHIDEA/ALBUM` na 2. oddiele karty) a že bez fotiek sa ukáže Nočná orchidea – pri zameraní posledného riadku
/// albumu celá na obrazovke (každá veľkosť písma, každý jazyk); pri Nočnej orchidei poznámka nie je.
#[test]
fn h164_poznamka_albumu_kam_dat_fotky() {
    let koniec = |j: Jazyk| match j {
        Jazyk::Cs => "Noční orchidej.",
        Jazyk::Sk => "Nočná orchidea.",
        _ => "Night orchid is shown.",
    };
    let texty = |n: &NastaveniaSystemu, j: Jazyk| {
        let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
        merat_kontrast(true);
        let mut kr = n.kresli(&v, 1.0);
        merat_kontrast(false);
        kr.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect::<Vec<_>>().join(" ")
    };
    for vp in VelkostPisma::VSETKY {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        for j in Jazyk::VSETKY {
            let mut n = NastaveniaSystemu::nove(st, UdajeSystemu { jazyk: j, ..udaje(true) });
            na(&mut n, RiadokSystemu::SetricNaObrazku);
            let t = texty(&n, j);
            assert!(t.contains("ORCHIDEA/ALBUM"), "{vp:?} {j:?}: poznámka albumu chýba: {t}");
            assert!(t.contains(koniec(j)), "{vp:?} {j:?}: poznámka albumu nie je celá: {t}");
            // Nočná orchidea – riadky albumu ani poznámka nie sú
            let mut n = NastaveniaSystemu::nove(st, UdajeSystemu { jazyk: j, ..udaje(false) });
            na(&mut n, RiadokSystemu::SetricPo);
            assert!(!texty(&n, j).contains("ORCHIDEA/ALBUM"), "{vp:?} {j:?}: poznámka pri Nočnej orchidei");
        }
    }
}

/// **H170** (vlastník 9. 12. na 02, bod 38) a **H174 (D2 kontroly H183):** odborné nastavenia (**H422: stránka
/// Rozšírené**) sú na 02 (43″, bežné písmo) **všetky nad spodkom plochy bez posunu** – s voľbou ostrosti 4K aj bez
/// nej, s riadkom „Vždy AC-3 do TV“, každý jazyk, okraje TV. **H422:** Základné (bežná stupnica, väčšie písmo) sa
/// smú posúvať, ale **každý riadok pri zameraní leží celý v ploche pod nadpisom** – pri každom druhu šetriča.
///
/// **H191 (krok 1 návrhu H185 §4.4):** skupina Šetrič má najviac [`NAJVIAC_RIADKOV_SETRICA`] riadkov pri každom
/// druhu ([`DruhSetrica::VSETKY`]).
#[test]
fn h174_vsetky_riadky_nad_spodkom_na_02() {
    use RiadokSystemu as R;
    use orchidea_tv::nastavenia::{DruhSetrica, NAJVIAC_RIADKOV_SETRICA};
    let mut zle = Vec::new();
    // H208: televízor bez orezania (02) aj s orezaním podľa EDID „vždy“ (bezpečná plocha ako do H208)
    for okraje in [OkrajeTv::ZIADNE, OkrajeTv::standardne(1920.0)] {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne)).s_okrajmi(okraje);
        for jazyk in Jazyk::VSETKY {
            for ostrost in [None, Some(OstrostRozhrania::Usporna)] {
                let mut u = UdajeSystemu { jazyk, ..udaje(true) };
                u.ostrost_4k = ostrost;
                // H239: aj s riadkom „Priestorový zvuk do TV“ (a v Rozšírených „Vždy AC-3 do TV“)
                u.priestorovy_zvuk = Some(true);
                u.hlasenia_von = Some(true);
                u.kopia_systemu = true;
                for z in pod_spodkom_na_02(&u, VelkostPisma::Bezne, okraje) {
                    zle.push(format!("Rozšírené okraje {} {jazyk:?} ostrosť {ostrost:?}: {z}", okraje.kod()));
                }
                for druh in DruhSetrica::VSETKY {
                    u.setric.druh = druh;
                    let mut n = NastaveniaSystemu::nove(st, u.clone());
                    for z in mimo_pri_zamerani(&mut n) {
                        zle.push(format!("Základné okraje {} {druh:?} {jazyk:?}: {z}", okraje.kod()));
                    }
                    let setric = n.riadky().into_iter().filter(|r| r.je_setric()).count();
                    if setric > NAJVIAC_RIADKOV_SETRICA {
                        zle.push(format!("{druh:?}: skupina Šetrič má {setric} riadkov"));
                    }
                    assert_eq!(n.riadky().last(), Some(&R::Rozsirene));
                }
            }
        }
    }
    assert!(zle.is_empty(), "riadky mimo plochy na 02:\n{}", zle.join("\n"));
}

/// **H422:** riadky otvorenej stránky, ktoré pri zameraní (šípka Dole od začiatku) nie sú celé v ploche zoznamu
/// (pod nadpisom obrazovky, nad spodkom plochy grafiky, vodorovne v ploche akcie) – a riadky, na ktoré sa šípkami
/// nedá dostať.
fn mimo_pri_zamerani(n: &mut NastaveniaSystemu) -> Vec<String> {
    let st = *n.stupnica();
    let hore = st.okraj_y() + (orchidea_pismo::HORE - orchidea_pismo::DOLE) * st.nadpis.velkost;
    let mut zle = Vec::new();
    let mut videne = Vec::new();
    k(n, Kluc::Zaciatok);
    loop {
        let r = n.zameranie().expect("zameraný riadok");
        videne.push(r);
        let o = n.obdlznik_riadku(r).unwrap();
        if o.y < hore - 0.01
            || o.y + o.h > 1080.0 - st.okraj_y() + 0.01
            || o.x < st.akcia_x() - 0.01
            || o.x + o.w > 1920.0 - st.akcia_x() + 0.01
        {
            zle.push(format!("{r:?} pri zameraní {o:?}"));
        }
        let pred = n.zameranie();
        k(n, Kluc::Dole);
        if n.zameranie() == pred {
            break;
        }
    }
    if videne != n.riadky() {
        zle.push(format!("šípkami {videne:?}, na stránke {:?}", n.riadky()));
    }
    zle
}

/// **H191 (krok 1 návrhu H185 §4.4):** riadok **„Na obrázku“** namiesto dvoch (Prelínanie, Hodiny) – spätne
/// kompatibilne: každá uložená dvojica (hodiny, prelínanie) – aj zo staršej verzie, z telefónu, PC či súboru na karte
/// (kľúče `setric_hodiny`, `setric_prelinanie` ostávajú) – sa ukáže ako jedna zo štyroch volieb a každá voľba
/// vráti hostiteľovi obe hodnoty (ostatné voľby šetriča sa nezmenia). Riadok je len pri albume.
#[test]
fn h191_na_obrazku_jeden_riadok_spatne_kompatibilne() {
    use RiadokSystemu as R;
    use orchidea_tv::nastavenia::{DruhSetrica, NastaveniaSetrica, SETRIC_NA_OBRAZKU};
    let texty = [
        (Jazyk::Sk, ["Hodiny", "Hodiny a prelínanie", "Bez hodín", "Bez hodín, s prelínaním"]),
        (Jazyk::Cs, ["Hodiny", "Hodiny a prolínání", "Bez hodin", "Bez hodin, s prolínáním"]),
        (Jazyk::En, ["Clock", "Clock and crossfade", "No clock", "No clock, with crossfade"]),
    ];
    assert_eq!(SETRIC_NA_OBRAZKU, [(true, false), (true, true), (false, false), (false, true)]);
    for (jazyk, volby) in texty {
        for (i, &(hodiny, prelinanie)) in SETRIC_NA_OBRAZKU.iter().enumerate() {
            let ulozene = NastaveniaSetrica {
                druh: DruhSetrica::Album,
                po_min: 3,
                interval_s: 300,
                hodiny,
                prelinanie,
                ..NastaveniaSetrica::default()
            };
            assert_eq!(ulozene.na_obrazku(), i);
            let mut n = NastaveniaSystemu::nove(
                StupnicaTv::REFERENCNA,
                UdajeSystemu { jazyk, setric: ulozene, ..udaje(true) },
            );
            na(&mut n, R::SetricNaObrazku);
            k(&mut n, Kluc::Ok);
            assert_eq!(
                n.okno(),
                OknoSystemu::Vyber(R::SetricNaObrazku, i),
                "{jazyk:?} {hodiny} {prelinanie}"
            );
            let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk };
            merat_kontrast(true);
            let mut kr = n.kresli(&v, 1.0);
            merat_kontrast(false);
            let na_obrazovke: Vec<String> =
                kr.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect();
            for t in volby {
                assert!(na_obrazovke.iter().any(|x| x == t), "{jazyk:?}: voľba „{t}“ chýba vo výbere");
            }
            // každá voľba → obe hodnoty, ostatné ostanú
            for (j, &cakane) in SETRIC_NA_OBRAZKU.iter().enumerate() {
                let mut m = NastaveniaSystemu::nove(
                    StupnicaTv::REFERENCNA,
                    UdajeSystemu { jazyk, setric: ulozene, ..udaje(true) },
                );
                na(&mut m, R::SetricNaObrazku);
                k(&mut m, Kluc::Ok);
                for _ in 0..i {
                    k(&mut m, Kluc::Hore);
                }
                for _ in 0..j {
                    k(&mut m, Kluc::Dole);
                }
                let Some(PrikazSystemu::Setric(s)) = k(&mut m, Kluc::Ok) else {
                    panic!("šetrič {i} → {j}")
                };
                assert_eq!((s.hodiny, s.prelinanie), cakane, "{i} → {j}");
                assert_eq!(s, NastaveniaSetrica { hodiny: cakane.0, prelinanie: cakane.1, ..ulozene });
            }
        }
    }
    // Nočná orchidea a Čierna obrazovka – riadok nie je (nič z neho neplatí)
    for druh in [DruhSetrica::NocnaOrchidea, DruhSetrica::Cierna] {
        let mut u = udaje(true);
        u.setric.druh = druh;
        let n = NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, u);
        assert!(!n.riadky().contains(&R::SetricNaObrazku), "{druh:?}");
    }
}

#[test]
fn h170_husta_stupnica_a_dva_stlpce() {
    use RiadokSystemu as R;
    for vp in VelkostPisma::VSETKY {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        // H422: Základné v bežnej stupnici obrazoviek TV, Rozšírené v hustej
        assert_eq!(*NastaveniaSystemu::nove(st, udaje(true)).stupnica(), st, "{vp:?}");
        let n = rozsirene(st, udaje(true));
        let h = n.stupnica();
        assert_eq!(*h, st.husta(), "{vp:?}");
        assert!(
            h.text.velkost <= (st.text.velkost * 2.0 / 3.0).ceil() + 2.0 && h.text.velkost < st.text.velkost,
            "{vp:?}: text {} pri {}",
            h.text.velkost,
            st.text.velkost
        );
        assert!(n.stlpcov() >= 2, "{vp:?}: aspoň dva stĺpce");
        let (a, b) = (n.obdlznik_riadku(R::Format).unwrap(), n.obdlznik_riadku(R::Teplota).unwrap());
        assert_eq!(
            (n.stlpec_riadku(R::Format), n.stlpec_riadku(R::Teplota)),
            (Some(0), Some(n.stlpcov() - 1)),
            "{vp:?}"
        );
        assert!((a.x - TV_AKCIA_BEZ_OREZANIA_X).abs() < 0.5, "{vp:?}: vľavo od okraja akcie {a:?}");
        let vpravo = 1920.0 - TV_AKCIA_BEZ_OREZANIA_X - (b.x + b.w);
        assert!(vpravo <= h.rozmer(32.0) + 1.0, "{vp:?}: vpravo ostáva {vpravo} (posuvník)");
    }
    // bežné písmo na 43″ ako na 02 (televízor bez 4K): všetky riadky Rozšírených na jednej obrazovke (bez posunu)
    let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne));
    let u02 = UdajeSystemu { ostrost_4k: None, ..udaje(true) };
    let mut n = rozsirene(st, u02.clone());
    let posledny = n.stlpcov() - 1;
    assert!((2..=3).contains(&n.stlpcov()), "02: dva alebo tri stĺpce, nie {}", n.stlpcov());
    let prvy = n.obdlznik_riadku(R::Format).unwrap();
    k(&mut n, Kluc::Koniec);
    assert_eq!(n.zameranie(), Some(R::Teplota));
    assert_eq!(n.obdlznik_riadku(R::Format), Some(prvy), "bez posunu – všetko na obrazovke");
    // ◀ ▶: do susedných stĺpcov na najbližší riadok a späť
    k(&mut n, Kluc::Zaciatok);
    assert_eq!(n.zameranie(), Some(R::Format));
    assert!(n.udalost(UdalostSystemu::Kluc(Kluc::Vpravo)).prekresli.is_some());
    let z = n.zameranie().unwrap();
    assert_eq!(n.stlpec_riadku(z), Some(1), "{z:?}");
    for _ in 1..posledny {
        k(&mut n, Kluc::Vpravo);
    }
    assert_eq!(n.stlpec_riadku(n.zameranie().unwrap()), Some(posledny));
    assert_eq!(n.udalost(UdalostSystemu::Kluc(Kluc::Vpravo)).prekresli, None, "vpravo už nie je stĺpec");
    for _ in 0..posledny {
        k(&mut n, Kluc::Vlavo);
    }
    assert_eq!(n.zameranie(), Some(R::Format));
    assert_eq!(n.udalost(UdalostSystemu::Kluc(Kluc::Vlavo)).prekresli, None);
    // dole z posledného riadka prvého stĺpca na prvý riadok druhého
    let prvy_druheho = n.riadky().into_iter().find(|r| n.stlpec_riadku(*r) == Some(1)).unwrap();
    let posledny_prveho = n.riadky().into_iter().rev().find(|r| n.stlpec_riadku(*r) == Some(0)).unwrap();
    na(&mut n, posledny_prveho);
    k(&mut n, Kluc::Dole);
    assert_eq!(n.zameranie(), Some(prvy_druheho));
    // výber hodnoty (riadok Rozlíšenie v prvom stĺpci) na mieste druhého stĺpca: druhý stĺpec sa nekreslí
    let mut v = rozsirene(st, u02.clone());
    na(&mut v, R::Rezim);
    assert_eq!(v.stlpec_riadku(R::Rezim), Some(0));
    k(&mut v, Kluc::Ok);
    assert_eq!(v.okno(), OknoSystemu::Vyber(R::Rezim, 1));
    let vz = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    merat_kontrast(true);
    let mut kr = v.kresli(&vz, 1.0);
    merat_kontrast(false);
    let m = kr.merania.take().unwrap_or_default();
    let druhy = n.obdlznik_riadku(prvy_druheho).unwrap();
    assert!(m.iter().any(|x| x.co.starts_with("3840") && x.x >= druhy.x - 8.0), "voľby vo výbere vpravo");
    let nazov_druheho = orchidea_tv::texty::text(Jazyk::Sk, "nastavenia.pripojenie");
    if posledny == 1 && n.stlpec_riadku(R::Pripojenie) == Some(1) {
        assert!(!m.iter().any(|x| x.co == nazov_druheho), "druhý stĺpec pod výberom sa nekreslí");
    }
    // d2 kontroly H179: výber pri riadku v ľavom stĺpci (vpravo od neho) zatvára ◀, ▶ nič
    assert_eq!(v.udalost(UdalostSystemu::Kluc(Kluc::Vpravo)).prekresli, None);
    assert_eq!(v.okno(), OknoSystemu::Vyber(R::Rezim, 1));
    k(&mut v, Kluc::Vlavo);
    assert_eq!(v.okno(), OknoSystemu::Ziadne);
    // pri riadku v poslednom stĺpci (výber vľavo od neho) zatvára ▶, ◀ nič
    let mut w = rozsirene(st, UdajeSystemu { hlasenia_von: Some(true), ..u02.clone() });
    let s_vyberom = [R::ApiTmdb, R::ApiSledovanie, R::HlaseniaVon]
        .into_iter()
        .find(|r| w.stlpec_riadku(*r) == Some(w.stlpcov() - 1))
        .expect("riadok s výberom v poslednom stĺpci");
    na(&mut w, s_vyberom);
    k(&mut w, Kluc::Ok);
    assert!(matches!(w.okno(), OknoSystemu::Vyber(r, _) if r == s_vyberom));
    let okno = w.okno();
    assert_eq!(w.udalost(UdalostSystemu::Kluc(Kluc::Vlavo)).prekresli, None);
    assert_eq!(w.okno(), okno);
    k(&mut w, Kluc::Vpravo);
    assert_eq!(w.okno(), OknoSystemu::Ziadne);
    // d1: rámik zameraného riadka sa nedotkne susedného riadka v stĺpci (medzera väčšia ako rámik) – obe stránky
    let okolo = TV_ZAMERANIE_ODSTUP + TV_ZAMERANIE_HRUBKA;
    for vp in VelkostPisma::VSETKY {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        for n in [NastaveniaSystemu::nove(st, udaje(true)), rozsirene(st, udaje(true))] {
            let riadky: Vec<_> =
                n.riadky().into_iter().map(|r| (n.stlpec_riadku(r), n.obdlznik_riadku(r).unwrap())).collect();
            for d in riadky.windows(2) {
                let ((c1, a), (c2, b)) = (d[0], d[1]);
                if c1 == c2 && b.y > a.y {
                    assert!(
                        b.y - (a.y + a.h) > okolo + 0.5,
                        "{vp:?} {:?}: medzera {} pri rámiku {okolo}",
                        n.stranka(),
                        b.y - (a.y + a.h)
                    );
                }
            }
        }
    }
}

/// **H173 (vlastník 9. 12., bod 44):** „Čierna obrazovka“ je tretia voľba šetriča (riadky albumu pri nej nie sú),
/// „Zapnúť po“ ponúka aj 1 a 3 min a riadok „Vyskúšať šetrič“ (úkon, vpravo „Spustiť“) pošle hostiteľovi príkaz.
#[test]
fn h173_cierna_obrazovka_zapnut_po_a_vyskusat() {
    use orchidea_tv::nastavenia::{DruhSetrica, SETRIC_PO_MIN};
    type R = RiadokSystemu;
    assert_eq!(SETRIC_PO_MIN[..2], [1, 3]);
    let mut n = NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, udaje(false));
    na(&mut n, R::SetricDruh);
    k(&mut n, Kluc::Ok);
    // H238: výber začína na predvolenom šetriči – Filmy zo servera médií
    let filmy = DruhSetrica::VSETKY.iter().position(|d| *d == DruhSetrica::FilmyS3).unwrap();
    assert_eq!(n.okno(), OknoSystemu::Vyber(R::SetricDruh, filmy));
    // H216: Čierna obrazovka ostáva posledná (pred ňou Filmy a Striedať)
    let cierna = DruhSetrica::VSETKY.iter().position(|d| *d == DruhSetrica::Cierna).unwrap();
    assert_eq!(cierna, DruhSetrica::VSETKY.len() - 1);
    for _ in filmy..cierna {
        k(&mut n, Kluc::Dole);
    }
    let Some(PrikazSystemu::Setric(s)) = k(&mut n, Kluc::Ok) else { panic!("šetrič") };
    assert_eq!(s.druh, DruhSetrica::Cierna);
    assert!(!n.riadky().contains(&R::SetricInterval) && n.zameranie() == Some(R::SetricDruh));
    // znova otvorený výber ukazuje Čiernu obrazovku ako vybranú
    k(&mut n, Kluc::Ok);
    assert_eq!(n.okno(), OknoSystemu::Vyber(R::SetricDruh, cierna));
    k(&mut n, Kluc::Spat);
    // „Zapnúť po“ 1 min
    k(&mut n, Kluc::Dole);
    k(&mut n, Kluc::Ok);
    assert_eq!(n.okno(), OknoSystemu::Vyber(R::SetricPo, 3));
    for _ in 0..3 {
        k(&mut n, Kluc::Hore);
    }
    let Some(PrikazSystemu::Setric(s)) = k(&mut n, Kluc::Ok) else { panic!("šetrič") };
    assert_eq!((s.po_min, s.druh), (1, DruhSetrica::Cierna));
    // „Vyskúšať šetrič“ hneď pod šetričom
    k(&mut n, Kluc::Dole);
    assert_eq!(n.zameranie(), Some(R::SetricUkazka));
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::SetricUkazka));
    assert_eq!(n.okno(), OknoSystemu::Ziadne);
}

/// **H208 (d3, d6, d7 kontroly H211):** kalibrácia okrajov TV – OK na riadku otvorí rámik na okrajoch, ktoré
/// platia; šípky o 4 body v hraniciach 0 … 192 × 108 (pri hranici nič – ani prekreslenie); OK uloží, Späť nič,
/// 0 aj Ponuka = automaticky; počas kalibrácie sa kreslí len ona (Nastavenia pod ňou nie) a nové údaje (teplota)
/// obraz neprekreslia.
#[test]
fn h208_kalibracia_okrajov_klavesy() {
    use RiadokSystemu as R;
    let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    let u = UdajeSystemu { okraje_tv: OkrajeTv { x: 8, y: 4 }, okraje_vlastne: true, ..udaje(true) };
    let mut n = NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, u.clone());
    na(&mut n, R::OkrajeTv);
    assert_eq!(k(&mut n, Kluc::Ok), None);
    assert_eq!(n.okno(), OknoSystemu::OkrajeTv(OkrajeTv { x: 8, y: 4 }));
    // šípka vpravo širší (menší okraj), hore vyšší; pri 0 nič
    for _ in 0..2 {
        k(&mut n, Kluc::Vpravo);
        k(&mut n, Kluc::Hore);
    }
    assert_eq!(n.okno(), OknoSystemu::OkrajeTv(OkrajeTv::ZIADNE));
    let o = n.udalost(UdalostSystemu::Kluc(Kluc::Vpravo));
    assert_eq!((o.prikaz, o.prekresli), (None, None), "pri hranici 0 nič");
    // vľavo užší, dole nižší – zastanú na 192 × 108
    for _ in 0..60 {
        k(&mut n, Kluc::Vlavo);
        k(&mut n, Kluc::Dole);
    }
    assert_eq!(n.okno(), OknoSystemu::OkrajeTv(OkrajeTv::NAJVIAC));
    let o = n.udalost(UdalostSystemu::Kluc(Kluc::Dole));
    assert_eq!((o.prikaz, o.prekresli), (None, None), "pri hranici 108 nič");
    // počas kalibrácie: len rámik a návod (žiadny riadok Nastavení), nové údaje obraz neprekreslia
    merat_kontrast(true);
    let mut kr = n.kresli(&v, 1.0);
    merat_kontrast(false);
    let texty: Vec<String> = kr.merania.take().unwrap_or_default().into_iter().map(|m| m.co).collect();
    assert!(texty.iter().any(|t| t == "Okraje obrazu TV"), "{texty:?}");
    assert!(!texty.iter().any(|t| t == "Jazyk" || t == "Nastavenia systému"), "{texty:?}");
    assert!(texty.iter().any(|t| t.contains("Ponuka")), "návod uvádza 0 aj Ponuku: {texty:?}");
    assert_eq!(n.udalost(UdalostSystemu::Udaje(Box::new(u.clone()))).prekresli, None);
    k(&mut n, Kluc::Hore);
    k(&mut n, Kluc::Vpravo);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::OkrajeTv(Some(OkrajeTv { x: 188, y: 104 }))));
    assert_eq!(n.okno(), OknoSystemu::Ziadne);
    // Späť nič neuloží
    assert_eq!(k(&mut n, Kluc::Ok), None);
    k(&mut n, Kluc::Vlavo);
    assert_eq!(k(&mut n, Kluc::Spat), None);
    assert_eq!(n.okno(), OknoSystemu::Ziadne);
    // 0 aj Ponuka = automaticky podľa televízora
    for kl in [Kluc::Cislica(0), Kluc::Ponuka] {
        assert_eq!(k(&mut n, Kluc::Ok), None);
        assert_eq!(k(&mut n, kl), Some(PrikazSystemu::OkrajeTv(None)), "{kl:?}");
        assert_eq!(n.okno(), OknoSystemu::Ziadne);
    }
}

/// **H216 (vlastník 9. 12., bod 41b–d; 10. 12.):** nové druhy šetriča – **Filmy zo servera médií** (Obrázok každých,
/// Na obrázku a poznámka, odkiaľ sú pozadia) a **Striedať šetriče** (riadok „Striedajú sa“ – každá dvojica alebo všetky
/// tri: Orchidea, Album, Filmy); „Obrázok každých“ aj **2 h, 6 h, 12 h, 1 deň, 1 týždeň** – každá voľba vráti
/// hostiteľovi presne svoju hodnotu (ostatné voľby šetriča ostanú); skupina nikdy nad
/// [`orchidea_tv::nastavenia::NAJVIAC_RIADKOV_SETRICA`] riadkov (rozloženie na 02 – `h174_vsetky_riadky_nad_spodkom_na_02`).
#[test]
fn h216_filmy_striedanie_a_dlhe_intervaly() {
    use RiadokSystemu as R;
    use orchidea_tv::nastavenia::{
        DruhSetrica, NastaveniaSetrica, SETRIC_INTERVAL_S, SETRIC_STRIEDAT, SadaSetricov, text_intervalu,
        text_sady,
    };
    // riadky podľa druhu
    let riadky = |druh| {
        let mut u = udaje(true);
        u.setric.druh = druh;
        NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, u)
            .riadky()
            .into_iter()
            .filter(|r| r.je_setric())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        riadky(DruhSetrica::FilmyS3),
        [R::SetricDruh, R::SetricPo, R::SetricInterval, R::SetricNaObrazku, R::SetricUkazka]
    );
    assert_eq!(
        riadky(DruhSetrica::Striedat),
        [
            R::SetricDruh,
            R::SetricPo,
            R::SetricStriedat,
            R::SetricInterval,
            R::SetricNaObrazku,
            R::SetricUkazka
        ]
    );
    for d in [DruhSetrica::NocnaOrchidea, DruhSetrica::Cierna] {
        assert_eq!(riadky(d), [R::SetricDruh, R::SetricPo, R::SetricUkazka], "{d:?}");
    }
    // texty intervalov a sád v troch jazykoch
    let sk: Vec<String> = SETRIC_INTERVAL_S.iter().map(|&s| text_intervalu(Jazyk::Sk, s)).collect();
    assert_eq!(
        sk,
        [
            "10 s",
            "30 s",
            "1 min",
            "5 min",
            "15 min",
            "2 h",
            "6 h",
            "12 h",
            "1 deň",
            "1 týždeň",
            "Automaticky podľa obdobia"
        ]
    );
    assert_eq!(text_intervalu(Jazyk::Cs, 604_800), "1 týden");
    assert_eq!(text_intervalu(Jazyk::En, 86_400), "1 day");
    // H240: predvolené striedanie aj s fotkami (Slovensko, Zem z vesmíru); H241: všetky (aj umenie) krátko
    assert_eq!(text_sady(Jazyk::Sk, SadaSetricov(31)), "Orchidea · Album · Filmy · Slovensko · Zem");
    assert_eq!(text_sady(Jazyk::Sk, SadaSetricov::VSETKY), "Všetky šetriče");
    assert_eq!(text_sady(Jazyk::Sk, SadaSetricov(7)), "Orchidea · Album · Filmy");
    assert_eq!(text_sady(Jazyk::Cs, SadaSetricov(5)), "Orchidej · Filmy");
    assert_eq!(text_sady(Jazyk::En, SadaSetricov(6)), "Album · Films");
    assert!(SETRIC_STRIEDAT.iter().all(|s| s.druhy().len() >= 2), "striedanie = aspoň dva druhy");
    // H246 S6: predvolené striedanie ako pred H240 (Orchidea · Album · Filmy) – fotky a umenie len po voľbe
    assert_eq!(SadaSetricov::default(), SadaSetricov::PREDVOLENA);
    assert_eq!(SadaSetricov::PREDVOLENA, SadaSetricov(7));
    assert!(SETRIC_STRIEDAT.contains(&SadaSetricov::PREDVOLENA));
    assert!(
        !SadaSetricov::VSETKY.obsahuje(DruhSetrica::Cierna)
            && !SadaSetricov::VSETKY.obsahuje(DruhSetrica::Striedat)
    );
    // výber: každý interval a každá sada → presne tá hodnota, ostatné voľby ostanú
    let ulozene = NastaveniaSetrica { druh: DruhSetrica::Striedat, ..NastaveniaSetrica::default() };
    for (riadok, pocet) in
        [(R::SetricInterval, SETRIC_INTERVAL_S.len()), (R::SetricStriedat, SETRIC_STRIEDAT.len())]
    {
        for j in 0..pocet {
            let mut m = NastaveniaSystemu::nove(
                StupnicaTv::REFERENCNA,
                UdajeSystemu { setric: ulozene, ..udaje(true) },
            );
            na(&mut m, riadok);
            k(&mut m, Kluc::Ok);
            let OknoSystemu::Vyber(_, c) = m.okno() else { panic!("výber {riadok:?}") };
            for _ in 0..c {
                k(&mut m, Kluc::Hore);
            }
            for _ in 0..j {
                k(&mut m, Kluc::Dole);
            }
            let Some(PrikazSystemu::Setric(s)) = k(&mut m, Kluc::Ok) else { panic!("{riadok:?} {j}") };
            let cakane = match riadok {
                R::SetricInterval => NastaveniaSetrica { interval_s: SETRIC_INTERVAL_S[j], ..ulozene },
                _ => NastaveniaSetrica { striedat: SETRIC_STRIEDAT[j], ..ulozene },
            };
            assert_eq!(s, cakane, "{riadok:?} {j}");
        }
    }
    // druh Filmy a Striedať sa dá zvoliť z riadku Šetrič (poradie VSETKY)
    for (i, d) in DruhSetrica::VSETKY.iter().enumerate() {
        let mut m = NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, udaje(true));
        na(&mut m, R::SetricDruh);
        k(&mut m, Kluc::Ok);
        let OknoSystemu::Vyber(_, c) = m.okno() else { panic!("výber druhu") };
        for _ in 0..c {
            k(&mut m, Kluc::Hore);
        }
        for _ in 0..i {
            k(&mut m, Kluc::Dole);
        }
        let Some(PrikazSystemu::Setric(s)) = k(&mut m, Kluc::Ok) else { panic!("{d:?}") };
        assert_eq!(s.druh, *d);
    }
}

/// Riadky Rozšírených nastavení (H422 – husté, na jednej obrazovke) na 02 (43″, `z_edid(95, 54)`), ktoré sú pod
/// spodkom plochy, alebo ktoré Koniec posunie.
fn pod_spodkom_na_02(u: &UdajeSystemu, vp: VelkostPisma, okraje: OkrajeTv) -> Vec<String> {
    let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp)).s_okrajmi(okraje);
    let mut n = rozsirene(st, u.clone());
    let mut zle = Vec::new();
    for r in n.riadky() {
        let o = n.obdlznik_riadku(r).unwrap();
        if o.y + o.h > 1080.0 - st.okraj_y() + 0.01 {
            zle.push(format!("{r:?} končí na {:.1}", o.y + o.h));
        }
    }
    let prvy = n.obdlznik_riadku(RiadokSystemu::Format);
    k(&mut n, Kluc::Koniec);
    if n.obdlznik_riadku(RiadokSystemu::Format) != prvy {
        zle.push("Koniec posunie obrazovku".into());
    }
    zle
}

/// **H239 – Priestorový zvuk do TV** (skupina Zvuk): riadok len keď hostiteľ ponúkne (televízor priechod podľa EDID
/// vie), Automaticky / Len stereo → príkaz pre hostiteľa (`zvuk_vystup=`), hodnota v riadku, jednoriadková
/// poznámka pod ním. **H422:** v Základných Automaticky / Len stereo, „Vždy AC-3 do TV“ (H331) ako riadok
/// Rozšírených (Vypnuté / Zapnuté – Vypnuté = Automaticky); Rozšírené sa na 02 pri menšom a bežnom písme
/// neposúvajú, v Základných je každý riadok pri zameraní v ploche (každé písmo, jazyk, okraje TV, druh šetriča).
#[test]
fn h239_priestorovy_zvuk_do_tv() {
    use RiadokSystemu as R;
    use orchidea_tv::nastavenia::DruhSetrica;
    // televízor bez AC-3 a E-AC-3: riadok ani poznámka nie sú
    let n = NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, udaje(true));
    assert!(!n.riadky().contains(&R::PriestorovyZvuk));
    let vz = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
    merat_kontrast(true);
    let mut kr = n.kresli(&vz, 1.0);
    merat_kontrast(false);
    let m = kr.merania.take().unwrap_or_default();
    assert!(!m.iter().any(|x| x.co.contains("AC-3")), "bez priechodu bez poznámky");
    // televízor s priechodom: riadok hneď za výstupom zvuku, hodnota Automaticky, poznámka pod ním
    let u = UdajeSystemu { priestorovy_zvuk: Some(true), ..udaje(true) };
    let mut n = NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, u.clone());
    let r = n.riadky();
    let i = r.iter().position(|x| *x == R::VystupZvuku).unwrap();
    assert_eq!(r[i + 1], R::PriestorovyZvuk);
    // fronta C bod 1: pod zoznamom je riadok nápovedy – pri plných údajoch je skupina Zvuk až po posune; poznámka
    // je pod zameraným riadkom
    na(&mut n, R::PriestorovyZvuk);
    merat_kontrast(true);
    let mut kr = n.kresli(&vz, 1.0);
    merat_kontrast(false);
    let m = kr.merania.take().unwrap_or_default();
    let vsetko = m.iter().map(|x| x.co.as_str()).collect::<Vec<_>>().join(" ");
    for t in ["Priestorový zvuk do TV", "Automaticky: 2 reproduktory = stereo."] {
        assert!(vsetko.contains(t), "{t}: {vsetko}");
    }
    // na 02 (43″, bežné písmo) je poznámka jeden riadok v každom jazyku
    let st02 = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne));
    for j in Jazyk::VSETKY {
        let n =
            NastaveniaSystemu::nove(st02, UdajeSystemu { jazyk: j, setric: Default::default(), ..u.clone() });
        let vz = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
        merat_kontrast(true);
        let mut kr = n.kresli(&vz, 1.0);
        merat_kontrast(false);
        let m = kr.merania.take().unwrap_or_default();
        let t = orchidea_tv::texty::text(j, "nastavenia.priestorovy_zvuk.poznamka");
        assert!(
            m.iter().any(|x| x.co == t),
            "{j:?}: poznámka nie je jeden riadok na 02 – {:?}",
            m.iter().map(|x| &x.co).collect::<Vec<_>>()
        );
    }
    // Automaticky → Len stereo → Automaticky (H422: v Základných len tieto dve voľby)
    na(&mut n, R::PriestorovyZvuk);
    assert_eq!(n.stranka(), StrankaSystemu::Zakladne);
    assert_eq!(k(&mut n, Kluc::Ok), None);
    assert_eq!(n.okno(), OknoSystemu::Vyber(R::PriestorovyZvuk, 0));
    k(&mut n, Kluc::Dole);
    assert_eq!(n.udalost(UdalostSystemu::Kluc(Kluc::Dole)).prekresli, None, "dve voľby");
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::PriestorovyZvuk(false)));
    assert_eq!(n.udaje().priestorovy_zvuk, Some(false));
    k(&mut n, Kluc::Ok);
    assert_eq!(n.okno(), OknoSystemu::Vyber(R::PriestorovyZvuk, 1), "výber začína na Len stereo");
    k(&mut n, Kluc::Hore);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::PriestorovyZvuk(true)));
    // H331, H422: „Vždy AC-3 do TV“ – riadok Rozšírených (Vypnuté / Zapnuté); Vypnuté pri vypnutom nič nemení
    na(&mut n, R::PriechodVzdy);
    assert_eq!(n.stranka(), StrankaSystemu::Rozsirene);
    k(&mut n, Kluc::Ok);
    assert_eq!(n.okno(), OknoSystemu::Vyber(R::PriechodVzdy, 0));
    assert_eq!(k(&mut n, Kluc::Ok), None, "platná voľba – nič");
    assert_eq!(n.okno(), OknoSystemu::Ziadne);
    k(&mut n, Kluc::Ok);
    k(&mut n, Kluc::Dole);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::PriestorovyZvukVzdy));
    assert_eq!((n.udaje().priestorovy_zvuk, n.udaje().priechod_vzdy), (Some(false), true));
    k(&mut n, Kluc::Ok);
    assert_eq!(n.okno(), OknoSystemu::Vyber(R::PriechodVzdy, 1), "výber začína na Zapnuté");
    k(&mut n, Kluc::Spat);
    // v Základných vidno, čo platí: tretia voľba „Vždy AC-3 do TV“ len teraz, výber začína na nej
    na(&mut n, R::PriestorovyZvuk);
    k(&mut n, Kluc::Ok);
    assert_eq!(n.okno(), OknoSystemu::Vyber(R::PriestorovyZvuk, 2), "výber začína na Vždy AC-3 do TV");
    k(&mut n, Kluc::Hore);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::PriestorovyZvuk(false)));
    assert!(!n.udaje().priechod_vzdy);
    // Vždy AC-3 → Vypnuté = Automaticky
    n.udalost(UdalostSystemu::Udaje(Box::new(UdajeSystemu {
        priestorovy_zvuk: Some(false),
        priechod_vzdy: true,
        ..u.clone()
    })));
    na(&mut n, R::PriechodVzdy);
    k(&mut n, Kluc::Ok);
    k(&mut n, Kluc::Hore);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::PriestorovyZvuk(true)));
    assert_eq!((n.udaje().priestorovy_zvuk, n.udaje().priechod_vzdy), (Some(true), false));
    // bez priechodu (televízor ho nevie) riadok v Rozšírených nie je
    assert!(!rozsirene(StupnicaTv::REFERENCNA, udaje(true)).riadky().contains(&R::PriechodVzdy));
    // Len stereo v riadku – každý jazyk
    for (j, t) in [(Jazyk::Sk, "Len stereo"), (Jazyk::Cs, "Jen stereo"), (Jazyk::En, "Stereo only")] {
        let n = NastaveniaSystemu::nove(
            StupnicaTv::REFERENCNA,
            UdajeSystemu { jazyk: j, priestorovy_zvuk: Some(false), ..udaje(false) },
        );
        let vz = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
        merat_kontrast(true);
        let mut kr = n.kresli(&vz, 1.0);
        merat_kontrast(false);
        let m = kr.merania.take().unwrap_or_default();
        assert!(m.iter().any(|x| x.co == t), "{j:?}: {t}");
    }
    // 02: Rozšírené bez posunu pri menšom a bežnom písme; Základné – každý riadok pri zameraní v ploche (každé písmo)
    let mut zle = Vec::new();
    for vp in VelkostPisma::VSETKY {
        for okraje in [OkrajeTv::ZIADNE, OkrajeTv::standardne(1920.0)] {
            for jazyk in Jazyk::VSETKY {
                for ostrost in [None, Some(OstrostRozhrania::Usporna)] {
                    let mut u = UdajeSystemu { jazyk, priestorovy_zvuk: Some(true), ..udaje(true) };
                    u.ostrost_4k = ostrost;
                    let popis = format!("{vp:?} okraje {} {jazyk:?} ostrosť {ostrost:?}", okraje.kod());
                    if matches!(vp, VelkostPisma::Mensie | VelkostPisma::Bezne) {
                        for z in pod_spodkom_na_02(&u, vp, okraje) {
                            zle.push(format!("Rozšírené {popis}: {z}"));
                        }
                    }
                    for druh in DruhSetrica::VSETKY {
                        u.setric.druh = druh;
                        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp)).s_okrajmi(okraje);
                        for z in mimo_pri_zamerani(&mut NastaveniaSystemu::nove(st, u.clone())) {
                            zle.push(format!("Základné {popis} {druh:?}: {z}"));
                        }
                    }
                }
            }
        }
    }
    assert!(zle.is_empty(), "Nastavenia na 02:\n{}", zle.join("\n"));
}

/// **H504:** Vyrovnanie hlasitosti filmov v skupine Zvuk – tri voľby, v riadku krátko, v ponuke s vysvetlením;
/// poznámka o AC-3 len vtedy, keď smie ísť priamo do televízora. Na 02 je pri zameraní celé v ploche.
#[test]
fn h504_vyrovnanie_hlasitosti_filmov() {
    use RiadokSystemu as R;
    use lyra_ladenie::vyrovnanie_filmu::Rezim;
    let texty_obrazovky = |n: &NastaveniaSystemu, jazyk: Jazyk| {
        merat_kontrast(true);
        let mut kr = n.kresli(&Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk }, 1.0);
        merat_kontrast(false);
        kr.merania.take().unwrap_or_default().into_iter().map(|x| x.co).collect::<Vec<_>>()
    };
    let poznamka = |j| orchidea_tv::texty::text(j, "nastavenia.vyrovnanie_filmov.poznamka").to_string();
    // jediný výstup zvuku a televízor bez AC-3: skupina Zvuk je aj tak, bez poznámky
    let u = UdajeSystemu { vyrovnanie_filmov: Some(Rezim::Vypnute), ..udaje(false) };
    let mut n = NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, u);
    na(&mut n, R::VyrovnanieFilmov);
    assert_eq!(n.stranka(), StrankaSystemu::Zakladne);
    let t = texty_obrazovky(&n, Jazyk::Sk);
    assert!(
        t.iter().any(|x| x == "Vyrovnanie hlasitosti filmov") && !t.contains(&poznamka(Jazyk::Sk)),
        "{t:?}"
    );
    k(&mut n, Kluc::Ok);
    assert_eq!(n.okno(), OknoSystemu::Vyber(R::VyrovnanieFilmov, 0));
    k(&mut n, Kluc::Dole);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::VyrovnanieFilmov(Rezim::Automaticky)));
    assert!(texty_obrazovky(&n, Jazyk::Sk).iter().any(|x| x == "Automaticky"));
    k(&mut n, Kluc::Ok);
    k(&mut n, Kluc::Dole);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::VyrovnanieFilmov(Rezim::Vzdy)));
    // televízor s priechodom: poznámka sa ukáže a pri Len stereo hneď zmizne
    let u = UdajeSystemu {
        priestorovy_zvuk: Some(true),
        vyrovnanie_filmov: Some(Rezim::Automaticky),
        ..udaje(true)
    };
    let mut n = NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, u.clone());
    na(&mut n, R::VyrovnanieFilmov);
    assert!(texty_obrazovky(&n, Jazyk::Sk).contains(&poznamka(Jazyk::Sk)));
    na(&mut n, R::PriestorovyZvuk);
    k(&mut n, Kluc::Ok);
    k(&mut n, Kluc::Dole);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::PriestorovyZvuk(false)));
    assert_eq!(n.zameranie(), Some(R::PriestorovyZvuk));
    na(&mut n, R::VyrovnanieFilmov);
    assert!(!texty_obrazovky(&n, Jazyk::Sk).contains(&poznamka(Jazyk::Sk)));
    let mut zle = Vec::new();
    for vp in VelkostPisma::VSETKY {
        for jazyk in Jazyk::VSETKY {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp))
                .s_okrajmi(OkrajeTv::standardne(1920.0));
            let mut n = NastaveniaSystemu::nove(st, UdajeSystemu { jazyk, ..u.clone() });
            for z in mimo_pri_zamerani(&mut n) {
                zle.push(format!("{vp:?} {jazyk:?}: {z}"));
            }
            na(&mut n, R::VyrovnanieFilmov);
            let t = texty_obrazovky(&n, jazyk);
            if !t.contains(&poznamka(jazyk)) {
                zle.push(format!("{vp:?} {jazyk:?}: poznámka nie je celá v jednom riadku – {t:?}"));
            }
            // ponuka výberu s vysvetlením celá
            k(&mut n, Kluc::Ok);
            let t = texty_obrazovky(&n, jazyk);
            for kl in
                ["nastavenia.vyrovnanie_filmov.automaticky_opis", "nastavenia.vyrovnanie_filmov.vzdy_opis"]
            {
                let co = orchidea_tv::texty::text(jazyk, kl);
                if !t.iter().any(|x| x == co) {
                    zle.push(format!("{vp:?} {jazyk:?}: „{co}“ sa nezmestí – {t:?}"));
                }
            }
        }
    }
    assert!(zle.is_empty(), "{}", zle.join("\n"));
}

/// **H240 (vlastník 12. 12. 09:09):** šetriče s fotkami – „Fotky – Slovensko“ a „Fotky – Zem z vesmíru“ v riadku
/// Šetrič; pri nich 6 riadkov (aj „Balíky šetriča“ – nikdy viac ako [`orchidea_tv::nastavenia::NAJVIAC_RIADKOV_SETRICA`]);
/// výber v riadku Balíky dá hostiteľovi import alebo export; hodnota riadku = stav od hostiteľa; balík druhu.
#[test]
fn h240_fotky_a_baliky_setrica() {
    use RiadokSystemu as R;
    use orchidea_tv::nastavenia::{DruhSetrica, NAJVIAC_RIADKOV_SETRICA, NastaveniaSetrica};
    for druh in [DruhSetrica::FotkySlovensko, DruhSetrica::FotkyZem] {
        let ulozene = NastaveniaSetrica { druh, ..NastaveniaSetrica::default() };
        let u = UdajeSystemu { setric: ulozene, ..udaje(true) };
        let riadky: Vec<R> = NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, u.clone())
            .riadky()
            .into_iter()
            .filter(|r| r.je_setric())
            .collect();
        assert_eq!(
            riadky,
            [
                R::SetricDruh,
                R::SetricPo,
                R::SetricInterval,
                R::SetricNaObrazku,
                R::SetricBaliky,
                R::SetricUkazka
            ]
        );
        assert!(riadky.len() <= NAJVIAC_RIADKOV_SETRICA);
        for (i, cakany) in [PrikazSystemu::SetricImport, PrikazSystemu::SetricExport].into_iter().enumerate()
        {
            let mut m = NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, u.clone());
            na(&mut m, R::SetricBaliky);
            k(&mut m, Kluc::Ok);
            assert!(matches!(m.okno(), OknoSystemu::Vyber(R::SetricBaliky, 0)), "úkony – zameraný prvý");
            for _ in 0..i {
                k(&mut m, Kluc::Dole);
            }
            assert_eq!(k(&mut m, Kluc::Ok), Some(cakany));
        }
    }
    assert_eq!(DruhSetrica::FotkySlovensko.balik(), Some("slovensko"));
    assert_eq!(DruhSetrica::z_balika("zem-z-vesmiru"), Some(DruhSetrica::FotkyZem));
    assert_eq!(DruhSetrica::Album.balik(), None);
    // ostatné druhy riadok Balíky nemajú
    for druh in [DruhSetrica::NocnaOrchidea, DruhSetrica::Album, DruhSetrica::FilmyS3, DruhSetrica::Striedat]
    {
        let u = UdajeSystemu { setric: NastaveniaSetrica { druh, ..Default::default() }, ..udaje(true) };
        assert!(
            !NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, u).riadky().contains(&R::SetricBaliky),
            "{druh:?}"
        );
    }
}

/// **H241 (vlastník 12. 12.):** šetriče s umením – „Svetové maliarstvo“ a „Slovenské umenie“ v riadku Šetrič
/// (balíky `svetove-maliarstvo`, `slovenske-umenie`), riadky ako pri fotkách (aj Balíky šetriča); pri Albume riadok
/// „Súkromné fotky“ s úkonom importu súkromného balíka (hodnota = výsledok od hostiteľa, len počty); sada „všetky“
/// má krátky text.
#[test]
fn h241_umenie_a_sukromny_album() {
    use RiadokSystemu as R;
    use orchidea_tv::nastavenia::{
        DruhSetrica, NAJVIAC_RIADKOV_SETRICA, NastaveniaSetrica, SETRIC_STRIEDAT, SadaSetricov, text_sady,
    };
    assert_eq!(DruhSetrica::SvetoveMaliarstvo.balik(), Some("svetove-maliarstvo"));
    assert_eq!(DruhSetrica::z_balika("slovenske-umenie"), Some(DruhSetrica::SlovenskeUmenie));
    assert!(DruhSetrica::STRIEDATELNE.contains(&DruhSetrica::SlovenskeUmenie));
    assert_eq!(SadaSetricov::VSETKY.druhy().len(), 7);
    assert_eq!(SETRIC_STRIEDAT[0], SadaSetricov::VSETKY);
    assert!(SETRIC_STRIEDAT.contains(&SadaSetricov(31)), "voľba spred H241 ostáva platná");
    assert_eq!(text_sady(Jazyk::Sk, SadaSetricov::VSETKY), "Všetky šetriče");
    assert_eq!(text_sady(Jazyk::En, SadaSetricov(96)), "Painting · Slovak art");
    for druh in [DruhSetrica::SvetoveMaliarstvo, DruhSetrica::SlovenskeUmenie] {
        let u = UdajeSystemu { setric: NastaveniaSetrica { druh, ..Default::default() }, ..udaje(true) };
        let riadky: Vec<R> = NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, u)
            .riadky()
            .into_iter()
            .filter(|r| r.je_setric())
            .collect();
        assert_eq!(
            riadky,
            [
                R::SetricDruh,
                R::SetricPo,
                R::SetricInterval,
                R::SetricNaObrazku,
                R::SetricBaliky,
                R::SetricUkazka
            ]
        );
    }
    // Album: riadok Súkromné fotky – úkon importu; hodnota od hostiteľa
    let mut u = UdajeSystemu {
        setric: NastaveniaSetrica { druh: DruhSetrica::Album, ..Default::default() },
        ..udaje(true)
    };
    u.stav_albumu = Some("Album: zip 1, pridané 12, rovnaké 0, preskočené 0, chyby 0 (950 ms)".into());
    let mut m = NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, u.clone());
    let riadky: Vec<R> = m.riadky().into_iter().filter(|r| r.je_setric()).collect();
    assert!(riadky.contains(&R::AlbumSukromne) && riadky.len() <= NAJVIAC_RIADKOV_SETRICA, "{riadky:?}");
    na(&mut m, R::AlbumSukromne);
    k(&mut m, Kluc::Ok);
    assert!(matches!(m.okno(), OknoSystemu::Vyber(R::AlbumSukromne, 0)));
    assert_eq!(k(&mut m, Kluc::Ok), Some(PrikazSystemu::AlbumImport));
    // H429: druhý úkon – Poslať fotky z telefónu (fotorámik z mobilu)
    let mut m = NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, u.clone());
    na(&mut m, R::AlbumSukromne);
    k(&mut m, Kluc::Ok);
    k(&mut m, Kluc::Dole);
    assert_eq!(k(&mut m, Kluc::Ok), Some(PrikazSystemu::AlbumZTelefonu));
    // ostatné druhy riadok Súkromné fotky nemajú
    for druh in [DruhSetrica::NocnaOrchidea, DruhSetrica::FotkySlovensko, DruhSetrica::SvetoveMaliarstvo] {
        let u = UdajeSystemu { setric: NastaveniaSetrica { druh, ..Default::default() }, ..udaje(true) };
        assert!(!NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, u).riadky().contains(&R::AlbumSukromne));
    }
}

/// **H327 – „Kópia systému na disk USB“** (skupina O systéme): riadok len keď to hostiteľ vie (správca systému
/// s klonom karty H318); OK → príkaz pre hostiteľa, ktorý sa spýta otázkami – obrazovka sama nič nespúšťa. Na disk,
/// na ktorom sú údaje, vedie ku kópii len táto cesta (sama sa ponúkne iba pri úplne prázdnom disku). **Na 02 sa
/// Nastavenia s týmto riadkom neposúvajú** pri menšom ani bežnom písme (každý jazyk, druh šetriča, okraje TV,
/// s ostrosťou 4K aj riadkom H239).
#[test]
fn h327_kopia_systemu_len_na_ziadost() {
    use RiadokSystemu as R;
    use orchidea_tv::nastavenia::DruhSetrica;
    let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne));
    // hostiteľ kópiu nevie: riadok nie je
    let n = rozsirene(st, udaje(true));
    assert!(!n.riadky().contains(&R::KopiaSystemu));
    // vie: riadok je (H422: v Rozšírených) za Krabičkou a OK vráti príkaz (nie výber, nie zmenu nastavení)
    let u = UdajeSystemu { kopia_systemu: true, ..udaje(true) };
    assert!(!NastaveniaSystemu::nove(st, u.clone()).riadky().contains(&R::KopiaSystemu), "nie v Základných");
    let mut n = rozsirene(st, u.clone());
    let r = n.riadky();
    let i = r.iter().position(|x| *x == R::KopiaSystemu).expect("riadok Kópia systému");
    assert!(r[..i].contains(&R::Krabicka), "v skupine O systéme za Krabičkou: {r:?}");
    na(&mut n, R::KopiaSystemu);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::KopiaSystemu));
    assert_eq!(n.zameranie(), Some(R::KopiaSystemu), "Nastavenia ostali, ako boli");
    // H477: Nahlásiť problém hneď za ním – OK vráti príkaz (obrazovku otvorí hostiteľ)
    assert_eq!(r.get(i + 1), Some(&R::NahlasitProblem));
    na(&mut n, R::NahlasitProblem);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::NahlasitProblem));
    // na 02 sa nič neposúva
    let mut zle = Vec::new();
    for vp in [VelkostPisma::Mensie, VelkostPisma::Bezne] {
        for okraje in [OkrajeTv::ZIADNE, OkrajeTv::standardne(1920.0)] {
            for druh in DruhSetrica::VSETKY {
                for jazyk in Jazyk::VSETKY {
                    for ostrost in [None, Some(OstrostRozhrania::Usporna)] {
                        let mut u = UdajeSystemu { jazyk, kopia_systemu: true, ..udaje(true) };
                        u.setric.druh = druh;
                        u.ostrost_4k = ostrost;
                        u.priestorovy_zvuk = Some(true);
                        for z in pod_spodkom_na_02(&u, vp, okraje) {
                            zle.push(format!(
                                "{vp:?} okraje {} {druh:?} {jazyk:?} {ostrost:?}: {z}",
                                okraje.kod()
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(zle.is_empty(), "riadok Kópia systému posunul Nastavenia na 02:\n{}", zle.join("\n"));
}

/// **H376 – „Vypnúť krabičku“** (rodina – nie len obraz): riadok len keď to hostiteľ vie (správca systému je proces
/// 1), H422: v Základných v skupine O systéme za Verziou (pred „Rozšírené nastavenia ›“); OK → príkaz pre hostiteľa – ponuka vypnutia (H382: Vypnúť =
/// pohotovosť · Reštartovať · Vypnúť obraz · Späť) je správcu systému, obrazovka sama nič nevypína. Hodnota „Vypnúť“ (sk/cs/en). **Na 02 sa
/// Nastavenia s týmto riadkom (aj s Kópiou systému) neposúvajú** pri menšom ani bežnom písme.
#[test]
fn h376_vypnut_krabicku_v_nastaveniach() {
    use RiadokSystemu as R;
    use orchidea_tv::nastavenia::DruhSetrica;
    use orchidea_tv::texty;
    let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne));
    assert!(!NastaveniaSystemu::nove(st, udaje(true)).riadky().contains(&R::VypnutKrabicku));
    let u = UdajeSystemu { kopia_systemu: true, vypnut_krabicku: true, ..udaje(true) };
    let mut n = NastaveniaSystemu::nove(st, u);
    let r = n.riadky();
    // H422: v Základných (O systéme) za Verziou, pred „Rozšírené nastavenia ›“
    let i = r.iter().position(|x| *x == R::VypnutKrabicku).expect("riadok Vypnúť krabičku");
    // fronta C bod 3: medzi Verziou a Vypnúť krabičku je Pomocník
    assert_eq!((r[i - 2], r[i - 1], r[i + 1]), (R::Verzia, R::Pomocnik, R::Rozsirene), "{r:?}");
    assert_eq!(i, r.len() - 2, "predposledný riadok");
    na(&mut n, R::VypnutKrabicku);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::VypnutKrabicku));
    assert_eq!(n.zameranie(), Some(R::VypnutKrabicku), "obrazovka nič nevypla ani nezmenila");
    for (j, nazov, akcia) in [
        (Jazyk::Sk, "Vypnúť krabičku", "Vypnúť"),
        (Jazyk::Cs, "Vypnout krabičku", "Vypnout"),
        (Jazyk::En, "Turn off the box", "Turn off"),
    ] {
        assert_eq!(texty::text(j, "nastavenia.vypnut_krabicku"), nazov);
        assert_eq!(texty::text(j, "nastavenia.vypnut_krabicku.akcia"), akcia);
    }
    let mut zle = Vec::new();
    for vp in [VelkostPisma::Mensie, VelkostPisma::Bezne] {
        for okraje in [OkrajeTv::ZIADNE, OkrajeTv::standardne(1920.0)] {
            for druh in DruhSetrica::VSETKY {
                for jazyk in Jazyk::VSETKY {
                    for ostrost in [None, Some(OstrostRozhrania::Usporna)] {
                        let mut u =
                            UdajeSystemu { jazyk, kopia_systemu: true, vypnut_krabicku: true, ..udaje(true) };
                        u.setric.druh = druh;
                        u.ostrost_4k = ostrost;
                        u.priestorovy_zvuk = Some(true);
                        for z in pod_spodkom_na_02(&u, vp, okraje) {
                            zle.push(format!(
                                "{vp:?} okraje {} {druh:?} {jazyk:?} {ostrost:?}: {z}",
                                okraje.kod()
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(zle.is_empty(), "riadok Vypnúť krabičku posunul Nastavenia na 02:\n{}", zle.join("\n"));
}

/// **H340:** riadok „Spustiť … hneď po štarte“ (H422: v Základných, skupina Filmy a televízia) – s menom dlaždice S3, bez neho
/// „server médií“; Vypnuté / Zapnuté a príkaz pre hostiteľa.
#[test]
fn h340_s3_po_starte() {
    let st = StupnicaTv::REFERENCNA;
    let mut n =
        NastaveniaSystemu::nove(st, UdajeSystemu { s3_po_starte: false, meno_s3: None, ..udaje(false) });
    let r = n.riadky();
    // H422: v Základných v skupine Filmy a televízia (bez karty bez Kvality filmov IPTV) – nad O systéme
    let i = r.iter().position(|x| *x == RiadokSystemu::S3PoStarte).expect("riadok");
    assert_eq!((r[i - 1], r[i + 1]), (RiadokSystemu::SetricUkazka, RiadokSystemu::Verzia));
    let r = NastaveniaSystemu::nove(st, udaje(true)).riadky();
    let i = r.iter().position(|x| *x == RiadokSystemu::S3PoStarte).expect("riadok");
    assert_eq!(r[i - 1], RiadokSystemu::IptvKvalita);
    assert_eq!(nazov_s3_po_starte(Jazyk::Sk, None), "Spustiť Kinovnu hneď po štarte");
    assert_eq!(nazov_s3_po_starte(Jazyk::Sk, Some("Kino")), "Spustiť Kino hneď po štarte");
    assert_eq!(nazov_s3_po_starte(Jazyk::En, Some(" ")), "Start Kinovna right after start-up");
    // OK na riadku → výber, Dole a OK → Zapnuté
    while n.zameranie() != Some(RiadokSystemu::S3PoStarte) {
        n.udalost(UdalostSystemu::Kluc(Kluc::Dole));
    }
    n.udalost(UdalostSystemu::Kluc(Kluc::Ok));
    n.udalost(UdalostSystemu::Kluc(Kluc::Dole));
    let o = n.udalost(UdalostSystemu::Kluc(Kluc::Ok));
    assert_eq!(o.prikaz, Some(PrikazSystemu::S3PoStarte(true)));
    assert!(n.udaje().s3_po_starte);
}

/// **H357, H364:** riadok „Hlásenia chýb“ len v obraze u používateľa (v skupine O systéme za Krabičkou); hodnota
/// zapnuté s vysvetlením (technické údaje o krabičke, nikdy názvy filmov ani staníc – nie „anonymné“) alebo vypnuté;
/// vypnúť jedným výberom – príkaz pre hostiteľa.
#[test]
fn h357_hlasenia_chyb() {
    let st = StupnicaTv::REFERENCNA;
    assert!(!rozsirene(st, udaje(true)).riadky().contains(&RiadokSystemu::HlaseniaVon));
    // H422: v Rozšírených (O systéme) za Krabičkou
    let mut n = rozsirene(st, UdajeSystemu { hlasenia_von: Some(true), ..udaje(true) });
    let r = n.riadky();
    let i = r.iter().position(|x| *x == RiadokSystemu::HlaseniaVon).expect("riadok");
    assert_eq!(r[i - 1], RiadokSystemu::Krabicka);
    // nakreslí sa vo všetkých jazykoch (dlhá hodnota sa skráti, nič nepretečie)
    for j in Jazyk::VSETKY {
        let mut m =
            NastaveniaSystemu::nove(st, UdajeSystemu { jazyk: j, hlasenia_von: Some(true), ..udaje(true) });
        na(&mut m, RiadokSystemu::HlaseniaVon);
        let _ = m.kresli(&Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j }, 1.0);
    }
    na(&mut n, RiadokSystemu::HlaseniaVon);
    assert_eq!(k(&mut n, Kluc::Ok), None);
    assert_eq!(
        n.okno(),
        OknoSystemu::Vyber(RiadokSystemu::HlaseniaVon, 1),
        "zameraná platná voľba – zapnuté"
    );
    k(&mut n, Kluc::Hore);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::HlaseniaVon(false)));
    assert_eq!(n.udaje().hlasenia_von, Some(false));
    let sk = orchidea_tv::texty::text(Jazyk::Sk, "nastavenia.hlasenia_von.zapnute");
    assert_eq!(sk, "zapnuté – technické údaje o krabičke; nikdy názvy filmov ani staníc");
    assert_eq!(orchidea_tv::texty::text(Jazyk::Sk, "nastavenia.hlasenia_von"), "Hlásenia chýb");
}

/// **H364:** texty hlásení chýb na TV bez „anonymné“ a bez „žiadne údaje o sledovaní“ vo všetkých jazykoch.
#[test]
fn h364_texty_bez_anonymne() {
    for j in Jazyk::VSETKY {
        for kluc in
            ["nastavenia.hlasenia_von", "nastavenia.hlasenia_von.vypnute", "nastavenia.hlasenia_von.zapnute"]
        {
            let t = orchidea_tv::texty::text(j, kluc).to_lowercase();
            for zle in ["anonym", "sledov", "watch"] {
                assert!(!t.contains(zle), "{j:?} {kluc}: {t}");
            }
        }
    }
    assert_eq!(orchidea_tv::texty::text(Jazyk::Sk, "nastavenia.hlasenia_von.vypnute"), "vypnuté");
}

/// **H383 (vlastník 23. 12.):** „Počasie na Domove“ – 3 dni / 5 dní / 7 dní v skupine Obraz pod vzhľadom obdobia,
/// predvolené 3; výber → príkaz pre hostiteľa (uloží ho a dá Domovu).
#[test]
fn h383_dni_pocasia() {
    let st = StupnicaTv::REFERENCNA;
    let mut n = NastaveniaSystemu::nove(st, udaje(true));
    let r = n.riadky();
    let i = r.iter().position(|x| *x == RiadokSystemu::DniPocasia).expect("riadok Počasie na Domove");
    assert_eq!(r[i - 1], RiadokSystemu::VzhladObdobia);
    assert_eq!(n.udaje().dni_pocasia, 3, "predvolené 3 dni");
    for (j, nazov) in
        [(Jazyk::Sk, "Počasie na Domove"), (Jazyk::Cs, "Počasí na Domově"), (Jazyk::En, "Weather on Home")]
    {
        assert_eq!(orchidea_tv::texty::text(j, "nastavenia.dni_pocasia"), nazov);
    }
    na(&mut n, RiadokSystemu::DniPocasia);
    n.udalost(UdalostSystemu::Kluc(Kluc::Ok));
    n.udalost(UdalostSystemu::Kluc(Kluc::Dole));
    n.udalost(UdalostSystemu::Kluc(Kluc::Dole));
    let o = n.udalost(UdalostSystemu::Kluc(Kluc::Ok));
    assert_eq!(o.prikaz, Some(PrikazSystemu::DniPocasia(7)));
    assert_eq!(n.udaje().dni_pocasia, 7);
    // nakreslí sa vo všetkých jazykoch a pri každej voľbe
    for j in Jazyk::VSETKY {
        for d in [3u8, 5, 7] {
            let mut m = NastaveniaSystemu::nove(st, UdajeSystemu { jazyk: j, dni_pocasia: d, ..udaje(true) });
            na(&mut m, RiadokSystemu::DniPocasia);
            let _ = m.kresli(&Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j }, 1.0);
        }
    }
}

/// **H420:** „Rozloženie klávesnice“ v skupine Jazyk a oblasť (H422: Základné, za Kalendárom mien) – predvolené podľa jazyka (sk → SK + EN,
/// cs → CZ + EN, en → EN), výber → príkaz pre hostiteľa so zoznamom; zoznam z karty, ktorý medzi voľbami nie je, sa
/// ukáže ako posledná voľba a nestratí sa. Nakreslí sa v každom jazyku.
#[test]
fn h420_rozlozenie_klavesnice() {
    use orchidea_lokalizacia::klavesnica::Rozlozenie as Rz;
    use orchidea_tv::klavesnica::ZoznamRozlozeni;
    let st = StupnicaTv::REFERENCNA;
    let mut n = NastaveniaSystemu::nove(st, udaje(true));
    let r = n.riadky();
    let i = r.iter().position(|x| *x == RiadokSystemu::Klavesnica).expect("riadok Rozloženie klávesnice");
    assert_eq!(r[i - 1], RiadokSystemu::KalendarMien);
    for (j, nazov) in [
        (Jazyk::Sk, "Rozloženie klávesnice"),
        (Jazyk::Cs, "Rozložení klávesnice"),
        (Jazyk::En, "Keyboard layout"),
    ] {
        assert_eq!(orchidea_tv::texty::text(j, "nastavenia.klavesnica"), nazov);
    }
    // predvolené SK + EN (prvá voľba) → Dole → CZ + EN
    na(&mut n, RiadokSystemu::Klavesnica);
    n.udalost(UdalostSystemu::Kluc(Kluc::Ok));
    n.udalost(UdalostSystemu::Kluc(Kluc::Dole));
    let o = n.udalost(UdalostSystemu::Kluc(Kluc::Ok));
    assert_eq!(o.prikaz, Some(PrikazSystemu::Klavesnica(ZoznamRozlozeni::novy(&[Rz::Cz, Rz::En]))));
    assert_eq!(n.udaje().klavesnica, vec![Rz::Cz, Rz::En]);
    // čeština bez voľby → CZ + EN vybrané; angličtina → EN
    for (j, cakane) in [(Jazyk::Cs, vec![Rz::Cz, Rz::En]), (Jazyk::En, vec![Rz::En])] {
        let mut m = NastaveniaSystemu::nove(st, UdajeSystemu { jazyk: j, ..udaje(true) });
        na(&mut m, RiadokSystemu::Klavesnica);
        m.udalost(UdalostSystemu::Kluc(Kluc::Ok));
        let o = m.udalost(UdalostSystemu::Kluc(Kluc::Ok));
        assert_eq!(o.prikaz, Some(PrikazSystemu::Klavesnica(ZoznamRozlozeni::novy(&cakane))), "{j:?}");
    }
    // zoznam z karty, ktorý medzi voľbami nie je (EN, SK) – posledná voľba, OK ho ponechá
    let mut m = NastaveniaSystemu::nove(st, UdajeSystemu { klavesnica: vec![Rz::En, Rz::Sk], ..udaje(true) });
    na(&mut m, RiadokSystemu::Klavesnica);
    m.udalost(UdalostSystemu::Kluc(Kluc::Ok));
    let o = m.udalost(UdalostSystemu::Kluc(Kluc::Ok));
    assert_eq!(o.prikaz, Some(PrikazSystemu::Klavesnica(ZoznamRozlozeni::novy(&[Rz::En, Rz::Sk]))));
    // nakreslí sa vo všetkých jazykoch, s výberom aj bez
    for j in Jazyk::VSETKY {
        let mut m = NastaveniaSystemu::nove(st, UdajeSystemu { jazyk: j, ..udaje(true) });
        na(&mut m, RiadokSystemu::Klavesnica);
        let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
        let _ = m.kresli(&v, 1.0);
        m.udalost(UdalostSystemu::Kluc(Kluc::Ok));
        let _ = m.kresli(&v, 1.0);
    }
}

/// **H409 (vlastník 24. 12.: „predvolene najviac FHD, voľbu 4K si zapne používateľ“):** riadok „Kvalita filmov
/// IPTV“ (H422: v Základných, skupina Filmy a televízia) – Full HD (predvolené) / 4K, ak je k dispozícii; výber → príkaz pre
/// hostiteľa (zapíše slot karty), hodnota v riadku krátko; bez karty (`None`) riadok nie je. Nakreslí sa v každom
/// jazyku, pri každej veľkosti písma a v režimoch 720p, 1080p a 4K bez presahu textu z riadka; obe voľby výberu celé.
#[test]
fn h409_kvalita_filmov_iptv() {
    use RiadokSystemu as R;
    let st = StupnicaTv::REFERENCNA;
    let mut n = NastaveniaSystemu::nove(st, udaje(true));
    let r = n.riadky();
    // H422: v Základných – skupina Filmy a televízia (za šetričom a časovačom vypnutia – fronta C bod 7, nad Serverom
    // médií po štarte)
    let i = r.iter().position(|x| *x == R::IptvKvalita).expect("riadok Kvalita filmov IPTV");
    assert_eq!((r[i - 1], r[i + 1]), (R::CasovacVypnutia, R::S3PoStarte));
    assert_eq!(n.udaje().iptv_kvalita_4k, Some(false), "predvolené Full HD");
    // bez karty riadok nie je
    let bez = NastaveniaSystemu::nove(st, UdajeSystemu { iptv_kvalita_4k: None, ..udaje(true) });
    assert!(!bez.riadky().contains(&R::IptvKvalita));
    for (j, nazov, fhd, uhd) in [
        (Jazyk::Sk, "Kvalita filmov IPTV", "Full HD (predvolené)", "4K, ak je k dispozícii"),
        (Jazyk::Cs, "Kvalita filmů IPTV", "Full HD (výchozí)", "4K, pokud je k dispozici"),
        (Jazyk::En, "IPTV movie quality", "Full HD (default)", "4K, if available"),
    ] {
        let t = |k| orchidea_tv::texty::text(j, k);
        assert_eq!(
            [
                t("nastavenia.iptv_kvalita"),
                t("nastavenia.iptv_kvalita.fhd"),
                t("nastavenia.iptv_kvalita.uhd")
            ],
            [nazov, fhd, uhd]
        );
    }
    // výber začína na Full HD (predvolené), dole 4K → príkaz; potom späť na Full HD
    na(&mut n, R::IptvKvalita);
    assert_eq!(k(&mut n, Kluc::Ok), None);
    assert_eq!(n.okno(), OknoSystemu::Vyber(R::IptvKvalita, 0));
    k(&mut n, Kluc::Dole);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::IptvKvalita4k(true)));
    assert_eq!(n.udaje().iptv_kvalita_4k, Some(true));
    k(&mut n, Kluc::Ok);
    assert_eq!(n.okno(), OknoSystemu::Vyber(R::IptvKvalita, 1));
    k(&mut n, Kluc::Hore);
    assert_eq!(k(&mut n, Kluc::Ok), Some(PrikazSystemu::IptvKvalita4k(false)));
    assert_eq!(n.udaje().iptv_kvalita_4k, Some(false));
    // kreslenie: každá veľkosť písma, jazyk, voľba a režim (720p, 1080p, 4K)
    let mut zle = Vec::new();
    let mierky: &[f32] = if cfg!(target_arch = "x86_64") { &[2.0 / 3.0, 1.0, 2.0] } else { &[1.0] };
    for vp in VelkostPisma::VSETKY {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        for j in Jazyk::VSETKY {
            let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
            for uhd in [false, true] {
                let mut m = NastaveniaSystemu::nove(
                    st,
                    UdajeSystemu { jazyk: j, iptv_kvalita_4k: Some(uhd), ..udaje(true) },
                );
                na(&mut m, R::IptvKvalita);
                let o = m.obdlznik_riadku(R::IptvKvalita).expect("riadok na obrazovke");
                let krat = orchidea_tv::texty::text(
                    j,
                    if uhd {
                        "nastavenia.iptv_kvalita.uhd_kratko"
                    } else {
                        "nastavenia.iptv_kvalita.fhd_kratko"
                    },
                );
                for &mierka in mierky {
                    let meno = format!("{} {j:?} 4K {uhd} mierka {mierka:.2}", vp.text());
                    merat_kontrast(true);
                    let mut kr = m.kresli(&v, mierka);
                    merat_kontrast(false);
                    let merania: Vec<Meranie> = kr.merania.take().unwrap_or_default();
                    let v_riadku: Vec<&Meranie> = merania
                        .iter()
                        .filter(|x| {
                            !x.ikona
                                && x.y + x.h > o.y
                                && x.y < o.y + o.h
                                && x.x + x.w > o.x
                                && x.x < o.x + o.w
                        })
                        .collect();
                    if !v_riadku.iter().any(|x| x.co == krat) {
                        zle.push(format!("{meno}: hodnota „{krat}“ nie je v riadku"));
                    }
                    for x in v_riadku {
                        if x.x < o.x - 0.5
                            || x.x + x.w > o.x + o.w + 0.5
                            || x.y < o.y - 0.5
                            || x.y + x.h > o.y + o.h + 0.5
                        {
                            zle.push(format!("{meno}: „{}“ presahuje riadok", x.co));
                        }
                    }
                }
                // otvorený výber – obe voľby sa nakreslia celé (bez „…“)
                k(&mut m, Kluc::Ok);
                merat_kontrast(true);
                let mut kr = m.kresli(&v, 1.0);
                merat_kontrast(false);
                let merania: Vec<Meranie> = kr.merania.take().unwrap_or_default();
                for kl in ["nastavenia.iptv_kvalita.fhd", "nastavenia.iptv_kvalita.uhd"] {
                    let text = orchidea_tv::texty::text(j, kl);
                    if !merania.iter().any(|x| x.co == text) {
                        zle.push(format!("{} {j:?}: voľba „{text}“ nie je celá vo výbere", vp.text()));
                    }
                }
            }
        }
    }
    assert!(zle.is_empty(), "{}", zle.join("\n"));
}

/// Údaje so všetkými voliteľnými riadkami (H239, H327, H357, H376, H409 …) – zaradenie H422.
fn udaje_vsetky() -> UdajeSystemu {
    UdajeSystemu {
        priestorovy_zvuk: Some(true),
        kopia_systemu: true,
        hlasenia_von: Some(true),
        vypnut_krabicku: true,
        ..udaje(true)
    }
}

/// **H422 (bod 7 posudku Fable 25. 12.):** zaradenie riadkov – **Základné** (rodina) a **Rozšírené** (odborné
/// voľby); každý riadok je práve na jednej stránke (pri každom druhu šetriča spolu všetky riadky obrazovky – nič sa
/// neodstránilo), „Rozšírené nastavenia ›“ je posledný riadok Základných. Výstup zvuku: pri viacerých výstupoch
/// (voľba) v Základných, pri jednom (len informácia) v Rozšírených.
#[test]
fn h422_zaradenie_zakladne_a_rozsirene() {
    use RiadokSystemu as R;
    use orchidea_tv::nastavenia::DruhSetrica;
    let st = StupnicaTv::REFERENCNA;
    let zakladne = NastaveniaSystemu::nove(st, udaje_vsetky()).riadky();
    assert_eq!(
        zakladne,
        [
            R::Jazyk,
            R::KalendarMien,
            // H420: rozloženie klávesnice
            R::Klavesnica,
            R::VelkostPisma,
            R::OkrajeTv,
            R::VzhladObdobia,
            R::DniPocasia,
            R::VystupZvuku,
            R::PriestorovyZvuk,
            R::SetricDruh,
            R::SetricPo,
            R::SetricInterval,
            R::SetricNaObrazku,
            R::AlbumSukromne,
            R::SetricUkazka,
            R::CasovacVypnutia,
            R::IptvKvalita,
            R::S3PoStarte,
            R::Verzia,
            R::Pomocnik,
            R::VypnutKrabicku,
            R::Rozsirene,
        ]
    );
    let rozsir = rozsirene(st, udaje_vsetky()).riadky();
    assert_eq!(
        rozsir,
        [
            R::Format,
            // H437: abecedná klávesnica, písanie číslicami (T9)
            R::KlavesnicaAbecedna,
            R::PisanieCislicami,
            R::Rezim,
            R::Ostrost4k,
            R::Televizor,
            R::PriechodVzdy,
            R::Pripojenie,
            R::ServerMedii,
            R::Doplnky,
            R::ZdrojeIptv,
            R::ApiTelefon,
            R::ApiTmdb,
            R::ApiSledovanie,
            R::Krabicka,
            R::HlaseniaVon,
            R::Teplota,
            R::KopiaSystemu,
            // H477: Nahlásiť problém za Vyrobiť nový kľúč ORCHIDEA
            R::NahlasitProblem,
        ]
    );
    // všetky riadky obrazovky (aj podľa druhu šetriča) – každý práve na jednej stránke
    let vsetky = [
        R::Jazyk,
        R::KalendarMien,
        R::Format,
        R::Rezim,
        R::Ostrost4k,
        R::VelkostPisma,
        R::Televizor,
        R::VystupZvuku,
        R::PriestorovyZvuk,
        R::Pripojenie,
        R::Doplnky,
        R::ZdrojeIptv,
        R::ServerMedii,
        R::Verzia,
        R::Krabicka,
        R::Teplota,
        R::ApiTelefon,
        R::ApiTmdb,
        R::ApiSledovanie,
        R::VzhladObdobia,
        R::OkrajeTv,
        R::SetricDruh,
        R::SetricPo,
        R::SetricInterval,
        R::SetricNaObrazku,
        R::SetricUkazka,
        R::SetricStriedat,
        R::SetricBaliky,
        R::AlbumSukromne,
        R::KopiaSystemu,
        R::NahlasitProblem,
        R::S3PoStarte,
        R::DniPocasia,
        R::HlaseniaVon,
        R::VypnutKrabicku,
        R::IptvKvalita,
        R::CasovacVypnutia,
        R::Pomocnik,
        R::Rozsirene,
        R::PriechodVzdy,
        R::Klavesnica,
        R::KlavesnicaAbecedna,
        R::PisanieCislicami,
    ];
    let mut videne = Vec::new();
    for druh in DruhSetrica::VSETKY {
        let mut u = udaje_vsetky();
        u.setric.druh = druh;
        let z = NastaveniaSystemu::nove(st, u.clone()).riadky();
        let r = rozsirene(st, u).riadky();
        for x in &z {
            assert!(!r.contains(x), "{druh:?}: {x:?} na oboch stránkach");
        }
        assert_eq!(z.last(), Some(&R::Rozsirene));
        videne.extend(z.into_iter().chain(r));
    }
    for r in vsetky {
        assert!(videne.contains(&r), "riadok {r:?} nie je na žiadnej stránke");
    }
    // jeden výstup zvuku: len informácia v Rozšírených (Základné bez skupiny Zvuk, keď priechod televízor nevie)
    let u = UdajeSystemu { priestorovy_zvuk: None, ..udaje(false) };
    assert!(!NastaveniaSystemu::nove(st, u.clone()).riadky().contains(&R::VystupZvuku));
    assert!(rozsirene(st, u).riadky().contains(&R::VystupZvuku));
}

/// **H422:** Základné v bežnej stupnici obrazoviek TV – text pri referenčnom televízore (50″, 3 m) aspoň 16′
/// (hranica čitateľnosti) a popis (nadpisy skupín, poznámky) aspoň [`UHOL_NAJMENEJ`] projektu; Rozšírené v hustej
/// stupnici (menšie). Pri každej veľkosti písma je text Základných väčší ako text Rozšírených a na obrazovke nie je
/// nič menšie ako popis stupnice stránky.
#[test]
fn h422_pismo_zakladnych() {
    use orchidea_vzhlad::miery::{
        TV_RIADKY, TV_UHLOPRIECKA_PALCE, TV_VZDIALENOST_M, UHOL_NAJMENEJ, uhol_znaku,
    };
    let uhol = |b: f32| uhol_znaku(b, TV_RIADKY, TV_UHLOPRIECKA_PALCE, TV_VZDIALENOST_M);
    let z = NastaveniaSystemu::nove(StupnicaTv::REFERENCNA, udaje(true));
    let r = rozsirene(StupnicaTv::REFERENCNA, udaje(true));
    let (tz, pz) = (z.stupnica().text.velkost, z.stupnica().popis.velkost);
    eprintln!(
        "H422: Základné text {tz} b ({:.1}′), popis {pz} b ({:.1}′); Rozšírené text {} b ({:.1}′), popis {} b ({:.1}′)",
        uhol(tz),
        uhol(pz),
        r.stupnica().text.velkost,
        uhol(r.stupnica().text.velkost),
        r.stupnica().popis.velkost,
        uhol(r.stupnica().popis.velkost)
    );
    assert!(uhol(tz) >= 16.0, "text Základných {:.1}′", uhol(tz));
    assert!(uhol(pz) >= UHOL_NAJMENEJ, "popis Základných {:.1}′", uhol(pz));
    for vp in VelkostPisma::VSETKY {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
        let z = NastaveniaSystemu::nove(st, udaje(true));
        let r = rozsirene(st, udaje(true));
        assert!(z.stupnica().text.velkost > r.stupnica().text.velkost, "{vp:?}");
        for n in [&z, &r] {
            let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk };
            merat_kontrast(true);
            let mut kr = n.kresli(&v, 1.0);
            merat_kontrast(false);
            for m in kr.merania.take().unwrap_or_default() {
                assert!(
                    m.velkost + 1e-3 >= n.stupnica().popis.velkost,
                    "{vp:?} {:?}: „{}“ {} b",
                    n.stranka(),
                    m.co,
                    m.velkost
                );
            }
        }
    }
}

/// **H422:** na každom televízore (32″, 43″, 55″, 65″, neznámy rozmer), pri každej veľkosti písma a okrajoch TV sa
/// na každý riadok oboch stránok dá dostať šípkami a pri zameraní je celý v ploche zoznamu; texty nakreslenej
/// obrazovky (začiatok a koniec každej stránky, tri jazyky) ležia v bezpečnej ploche grafiky stupnice a sa
/// neprekrývajú; nadpis obrazovky podľa stránky.
#[test]
fn h422_kazdy_riadok_dosiahnutelny_a_v_ploche() {
    let televizory: &[(u8, u8)] = if cfg!(target_arch = "x86_64") {
        &[(71, 40), (95, 54), (121, 68), (144, 81), (0, 0)]
    } else {
        &[(95, 54)]
    };
    let mut zle = Vec::new();
    for &(sirka, vyska) in televizory {
        for vp in VelkostPisma::VSETKY {
            for okraje in [OkrajeTv::ZIADNE, OkrajeTv::standardne(1920.0)] {
                let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(sirka, vyska, vp)).s_okrajmi(okraje);
                let tv = format!("{sirka}×{vyska} {} okraje {}", vp.text(), okraje.kod());
                let mut z = NastaveniaSystemu::nove(st, udaje_vsetky());
                let mut r = rozsirene(st, udaje_vsetky());
                for n in [&mut z, &mut r] {
                    for chyba in mimo_pri_zamerani(n) {
                        zle.push(format!("{tv} {:?}: {chyba}", n.stranka()));
                    }
                }
                if okraje == OkrajeTv::ZIADNE {
                    continue;
                }
                for n in [&mut z, &mut r] {
                    for kl in [Kluc::Zaciatok, Kluc::Koniec] {
                        k(n, kl);
                        for j in Jazyk::VSETKY {
                            let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
                            merat_kontrast(true);
                            let mut kr = n.kresli(&v, 1.0);
                            merat_kontrast(false);
                            let m: Vec<Meranie> = kr.merania.take().unwrap_or_default();
                            let nadpis = orchidea_tv::texty::text(
                                j,
                                match n.stranka() {
                                    StrankaSystemu::Zakladne => "nastavenia.nadpis",
                                    StrankaSystemu::Rozsirene => "nastavenia.rozsirene",
                                },
                            );
                            if !m.iter().any(|x| x.co == nadpis) {
                                zle.push(format!("{tv} {:?} {j:?}: nadpis „{nadpis}“ chýba", n.stranka()));
                            }
                            for x in &m {
                                let v_ploche = x.x >= st.okraj_x() - 0.5
                                    && x.x + x.w <= 1920.0 - st.okraj_x() + 0.5
                                    && x.y >= st.okraj_y() - 0.5
                                    && x.y + x.h <= 1080.0 - st.okraj_y() + 0.5;
                                if !v_ploche {
                                    zle.push(format!(
                                        "{tv} {:?} {j:?} {kl:?}: „{}“ mimo plochy",
                                        n.stranka(),
                                        x.co
                                    ));
                                }
                            }
                            for (i, a) in m.iter().enumerate() {
                                for b in &m[i + 1..] {
                                    if a.x < b.x + b.w
                                        && a.x + a.w > b.x
                                        && a.y < b.y + b.h
                                        && a.y + a.h > b.y
                                    {
                                        zle.push(format!("{tv} {j:?}: „{}“ prekrýva „{}“", a.co, b.co));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    zle.sort();
    zle.dedup();
    assert!(zle.is_empty(), "{}", zle.join("\n"));
}

/// **H422:** texty nových položiek v troch jazykoch.
#[test]
fn h422_texty() {
    use orchidea_tv::texty::text;
    for (j, rozsirene, filmy, vypnute, zapnute) in [
        (Jazyk::Cs, "Rozšířená nastavení", "Filmy a televize", "Vypnuto", "Zapnuto"),
        (Jazyk::Sk, "Rozšírené nastavenia", "Filmy a televízia", "Vypnuté", "Zapnuté"),
        (Jazyk::En, "Advanced settings", "Films and TV", "Off", "On"),
    ] {
        assert_eq!(
            [
                text(j, "nastavenia.rozsirene"),
                text(j, "nastavenia.skupina.filmy"),
                text(j, "nastavenia.vypnute"),
                text(j, "nastavenia.zapnute")
            ],
            [rozsirene, filmy, vypnute, zapnute]
        );
    }
}

/// **H437:** „Abecedná klávesnica“ (Vypnuté / Zapnuté) a „Písanie číslicami“ – výber → príkaz pre hostiteľa.
/// H454 (zlúčenie s H422): oba riadky v Rozšírených za Formátom (Základné ostávajú ako v H422).
#[test]
fn h437_abecedna_klavesnica() {
    let st = StupnicaTv::REFERENCNA;
    let r = NastaveniaSystemu::nove(st, udaje(true)).riadky();
    assert!(!r.contains(&RiadokSystemu::KlavesnicaAbecedna));
    assert!(!r.contains(&RiadokSystemu::PisanieCislicami));
    let mut n = rozsirene(st, UdajeSystemu { klavesnica_abecedna: false, ..udaje(true) });
    let rr = n.riadky();
    let f = rr.iter().position(|x| *x == RiadokSystemu::Format).expect("Formát");
    assert_eq!(rr[f + 1..f + 3], [RiadokSystemu::KlavesnicaAbecedna, RiadokSystemu::PisanieCislicami]);
    let mut roz = rozsirene(st, udaje(true));
    na(&mut roz, RiadokSystemu::PisanieCislicami);
    roz.udalost(UdalostSystemu::Kluc(Kluc::Ok));
    roz.udalost(UdalostSystemu::Kluc(Kluc::Dole));
    let o = roz.udalost(UdalostSystemu::Kluc(Kluc::Ok));
    assert_eq!(o.prikaz, Some(PrikazSystemu::PisanieCislicami(true)));
    assert!(roz.udaje().pisanie_prediktivne);
    for (j, nazov) in [
        (Jazyk::Sk, "Abecedná klávesnica"),
        (Jazyk::Cs, "Abecední klávesnice"),
        (Jazyk::En, "Alphabetical keyboard"),
    ] {
        assert_eq!(orchidea_tv::texty::text(j, "nastavenia.klavesnica_abecedna"), nazov);
    }
    na(&mut n, RiadokSystemu::KlavesnicaAbecedna);
    n.udalost(UdalostSystemu::Kluc(Kluc::Ok));
    n.udalost(UdalostSystemu::Kluc(Kluc::Dole));
    let o = n.udalost(UdalostSystemu::Kluc(Kluc::Ok));
    assert_eq!(o.prikaz, Some(PrikazSystemu::KlavesnicaAbecedna(true)));
    assert!(n.udaje().klavesnica_abecedna);
    for j in Jazyk::VSETKY {
        let m = NastaveniaSystemu::nove(st, UdajeSystemu { jazyk: j, ..udaje(true) });
        let v = Vzhlad { tema: &NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
        let _ = m.kresli(&v, 1.0);
    }
}
