//! **H384 (vlákno A, 23. 12. 2026) – prevzatie súkromných údajov z obrazu pre používateľa** (Zapisovač
//! `sklenik/sadic/src/pribalenie.rs`; návrh: posudok Fable `h380-fable-zoznamy-krajiny-setrice.md`). Krabička
//! u používateľa nemá zberač – pri prvom štarte, keď vlákno S3 pozná adresu servera a pamäť krajín je z karty
//! načítaná ([`VlaknoS3::krajiny_na_pozadi`]), prečíta z koreňa 1. oddielu (USB kľúča) [`SUBOR_OZNACENI`]
//! a [`SUBOR_KRAJIN`]:
//!
//! 1. `server=` musí byť kľúč jej adresy S3 (`oznacenia_s3::kluc_servera`) – iný server → nič sa neprevezme a súbory
//!    ostanú (adresa sa ešte môže zmeniť; potom sa skúsi znova);
//! 2. do pamäte párovania (slot `verejne-parovanie`) pribudnú **len chýbajúce id** (deň 0 – mimo denného limitu ako
//!    od zberača H252), najviac `s3_parovanie::NAJVIAC_V_PAMATI`; do pamäte krajín (slot `krajiny`) len tituly, ktoré
//!    ešte nemá; označenia aj krajinám pôvodu (ako pri načítaní párovania);
//! 3. po zápise oboch slotov sa súbory z 1. oddielu **zmažú** (inventár súkromnej knižnice nemá ostať na kľúči).
//!
//! **H428:** tretí súbor [`SUBOR_JAZYKOV`] (jazyk originálu a anglický názov, Zapisovač `pribalenie::SUBOR_JAZYKOV`)
//! – do pamäte jazykov (slot `jazyky`) len tituly, ktoré ešte nemá; zmaže sa spolu s ostatnými.
//!
//! Karta sa otvára vždy len raz naraz (H372 – zámok karty nie je vnorený). Chyba karty → znova najskôr po
//! [`ZNOVA_PO`], najviac [`NAJVIAC_POKUSOV`] raz za adresu. Do záznamu len počty.

use super::*;
use crate::s3_parovanie as sp;
use sklenik_korene::krajiny as kk;

/// Označenia S3 z obrazu pre používateľa (koreň 1. oddielu; Zapisovač `pribalenie::SUBOR_OZNACENI`).
pub const SUBOR_OZNACENI: &str = "S3OZNAC.TXT";
/// Krajiny pôvodu z obrazu pre používateľa (koreň 1. oddielu; Zapisovač `pribalenie::SUBOR_KRAJIN`).
pub const SUBOR_KRAJIN: &str = "S3KRAJIN.TXT";
/// **H428:** jazyk originálu a anglický názov z obrazu pre používateľa (Zapisovač `pribalenie::SUBOR_JAZYKOV`).
pub const SUBOR_JAZYKOV: &str = "S3JAZYK.TXT";
/// Najviac bajtov jedného súboru.
const NAJVIAC_BAJTOV: u64 = 4 << 20;
/// Odstup ďalšieho pokusu po chybe karty.
pub const ZNOVA_PO: Duration = Duration::from_secs(60);
/// Najviac pokusov za adresu servera.
pub const NAJVIAC_POKUSOV: u32 = 10;

/// Stav prevzatia vo vlákne S3 (pamäť procesu).
#[derive(Debug, Default)]
pub(super) struct Stav {
    /// adresa, pre ktorú platí `hotove` a počet pokusov
    adresa: Option<String>,
    hotove: bool,
    pokus: Option<Instant>,
    pokusov: u32,
}

/// Súbory z 1. oddielu (`None` = nie sú).
#[derive(Default)]
pub(super) struct Subory {
    pub oznacenia: Option<String>,
    pub krajiny: Option<String>,
    /// **H428**
    pub jazyky: Option<String>,
}

impl Subory {
    fn ziadne(&self) -> bool {
        self.oznacenia.is_none() && self.krajiny.is_none() && self.jazyky.is_none()
    }
}

/// Výsledok zlúčenia (len počty).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Prevzate {
    /// súbory sú pre iný server – nič neprevzaté
    InyServer,
    /// (označení v súbore, nových v pamäti párovania, titulov krajín v súbore, nových v pamäti krajín, **H428:**
    /// titulov jazykov v súbore, nových v pamäti jazykov)
    Prevzate {
        oznaceni: usize,
        novych: usize,
        krajin: usize,
        novych_krajin: usize,
        jazykov: usize,
        novych_jazykov: usize,
    },
}

/// Oba súbory z priečinka `d` (koreň 1. oddielu).
pub(super) fn citaj(d: &Path) -> io::Result<Subory> {
    Ok(Subory {
        oznacenia: citaj_subor_karty(d, SUBOR_OZNACENI, NAJVIAC_BAJTOV)?,
        krajiny: citaj_subor_karty(d, SUBOR_KRAJIN, NAJVIAC_BAJTOV)?,
        jazyky: citaj_subor_karty(d, SUBOR_JAZYKOV, NAJVIAC_BAJTOV)?,
    })
}

/// Zmaže oba súbory z priečinka `d` (aj `….txt`, ktorý by `citaj_subor_karty` prečítal); chýbajúci nevadí.
pub(super) fn zmaz(d: &Path) -> io::Result<()> {
    for m in [SUBOR_OZNACENI, SUBOR_KRAJIN, SUBOR_JAZYKOV] {
        for n in [m.to_string(), format!("{m}.txt")] {
            match fs::remove_file(d.join(n)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
    }
    if let Ok(p) = File::open(d) {
        let _ = p.sync_all();
    }
    Ok(())
}

/// Rozbor [`SUBOR_OZNACENI`]: kľúč servera a označenia (id, TMDB, IMDb); iná verzia alebo bez `server=` → `None`.
pub(super) fn rozober_oznacenia(t: &str) -> Option<(String, Vec<(String, lyra_s3::Oznacenia)>)> {
    let mut riadky = t.lines();
    if riadky.next()?.trim() != "v1" {
        return None;
    }
    let (mut server, mut v) = (None, Vec::new());
    for r in riadky {
        if let Some(k) = r.strip_prefix("server=") {
            server = Some(k.trim().to_string());
        } else if let Some(o) = r.strip_prefix("o=") {
            let p: Vec<&str> = o.split('\t').collect();
            let [id, tmdb, imdb, _] = p.as_slice() else { continue };
            if id.is_empty() || id.len() > 200 || id.chars().any(char::is_control) {
                continue;
            }
            let tmdb = tmdb.trim().parse::<u64>().ok().filter(|&n| n > 0);
            let imdb = Some(imdb.trim()).filter(|i| kk::platne_imdb(i)).map(str::to_string);
            let oz = lyra_s3::Oznacenia { tmdb, imdb };
            if !oz.ziadne() {
                v.push((id.to_string(), oz));
            }
        }
    }
    server.filter(|k| sklenik_korene::oznacenia_s3::platny_kluc(k)).map(|k| (k, v))
}

/// **Zlúčenie** súborov do pamäte párovania (načítanej z karty) a krajín: len chýbajúce id a tituly. Súbor
/// označení pre iný server ako `adresa` → [`Prevzate::InyServer`] a nič sa nezmení (ani krajiny).
pub(super) fn zluc(
    adresa: &str,
    s: &Subory,
    parovanie: &mut sp::Parovanie,
    krajiny: &mut crate::s3_krajiny::Stav,
    dnes: u32,
    teraz: Instant,
) -> Prevzate {
    let oznacenia = match s.oznacenia.as_deref().map(rozober_oznacenia) {
        Some(Some((k, v))) if k == sklenik_korene::oznacenia_s3::kluc_servera(adresa) => v,
        Some(_) => return Prevzate::InyServer,
        None => Vec::new(),
    };
    // H428: jazyky – pred krajinami (nacitaj nižšie vyradí z radu tituly, ktoré pamäť pozná aj s jazykom)
    let (mut jazykov, mut novych_jazykov) = (0, 0);
    if let Some(t) = &s.jazyky {
        for z in t.lines().filter_map(sklenik_korene::jazyky::ZaznamJazyka::z_riadku) {
            jazykov += 1;
            if krajiny.jazyky.najdi(&z.titul).is_none() {
                krajiny.jazyky.pridaj(z);
                novych_jazykov += 1;
            }
        }
    }
    // krajiny – najprv, aby označenia nižšie nepýtali tituly, ktoré už súbor pozná
    let (mut krajin, mut novych_krajin) = (0, 0);
    if let Some(t) = &s.krajiny {
        for z in t.lines().filter_map(kk::Zaznam::z_riadku) {
            krajin += 1;
            if krajiny.pamat.najdi(&z.titul).is_none() {
                krajiny.pamat.pridaj(z);
                novych_krajin += 1;
            }
        }
        if novych_krajin > 0 || novych_jazykov > 0 {
            // tituly na opýtanie, ktoré už pamäť pozná, preč (ako po načítaní z karty)
            let t = krajiny.pamat.riadky();
            krajiny.nacitaj(Some(&t));
        }
    }
    // párovanie – len chýbajúce id, najviac NAJVIAC_V_PAMATI
    let zname: std::collections::HashSet<String> = parovanie.zapamatane().map(|(id, _)| id.clone()).collect();
    let mut miesta = sp::NAJVIAC_V_PAMATI.saturating_sub(zname.len());
    let mut pridat = String::new();
    let mut nove = Vec::new();
    for (id, oz) in &oznacenia {
        if miesta == 0 {
            break;
        }
        if zname.contains(id) || nove.iter().any(|(x, _): &(String, lyra_s3::Oznacenia)| x == id) {
            continue;
        }
        pridat += &format!(
            "o={id}\t{}\t{}\t0\n",
            oz.tmdb.map_or("-".to_string(), |n| n.to_string()),
            oz.imdb.as_deref().unwrap_or("-")
        );
        nove.push((id.clone(), oz.clone()));
        miesta -= 1;
    }
    if !nove.is_empty() {
        let t = parovanie.text_pamate() + &pridat;
        parovanie.nacitaj(Some(&t));
        for (id, oz) in &nove {
            krajiny.pridaj_oznacenia(id, None, oz.clone(), dnes, teraz);
        }
    }
    Prevzate::Prevzate {
        oznaceni: oznacenia.len(),
        novych: nove.len(),
        krajin,
        novych_krajin,
        jazykov,
        novych_jazykov,
    }
}

impl<M: MiestoS3 + Clone + Send + 'static> VlaknoS3<M> {
    /// **H384:** prevzatie [`SUBOR_OZNACENI`] a [`SUBOR_KRAJIN`] z 1. oddielu (raz za adresu servera; opis modulu).
    pub(super) fn prevezmi_z_obrazu(&mut self) {
        use crate::s3_krajiny as sk;
        let Some(adresa) = self.adresa_klienta.clone() else { return };
        let teraz = Instant::now();
        let st = &mut self.prevzatie_obrazu;
        if st.adresa.as_deref() != Some(adresa.as_str()) {
            *st = Stav { adresa: Some(adresa.clone()), ..Stav::default() };
        }
        if st.hotove
            || st.pokusov >= NAJVIAC_POKUSOV
            || st.pokus.is_some_and(|p| teraz.saturating_duration_since(p) < ZNOVA_PO)
        {
            return;
        }
        st.pokus = Some(teraz);
        st.pokusov += 1;
        // 1. súbory z 1. oddielu (karta otvorená len na čítanie týchto dvoch súborov)
        let subory = match self.m.otvor_koren().and_then(|o| citaj(o.priecinok())) {
            Ok(s) => s,
            Err(e) => {
                (self.posli)(SpravaS3::Zaznam(format!(
                    "S3: údaje z obrazu pre používateľa – 1. oddiel sa nedá čítať ({:?})",
                    e.kind()
                )));
                return;
            }
        };
        if subory.ziadne() {
            self.prevzatie_obrazu.hotove = true;
            return;
        }
        // 2. zlúčenie do pamäte párovania (z karty) a krajín
        if !self.parovanie.nacitane {
            self.nacitaj_parovanie();
        }
        let dnes = kk::dnes();
        let vysledok = {
            let mut g = crate::posledna_sanca::zamkni(&self.krajiny);
            zluc(&adresa, &subory, &mut self.parovanie, &mut g, dnes, teraz)
        };
        let Prevzate::Prevzate { oznaceni, novych, krajin, novych_krajin, jazykov, novych_jazykov } =
            vysledok
        else {
            (self.posli)(SpravaS3::Zaznam(
                "S3: údaje z obrazu pre používateľa sú pre iný server S3 – nič neprevzaté (súbory ostávajú)"
                    .into(),
            ));
            self.prevzatie_obrazu.hotove = true;
            return;
        };
        // 3. sloty na kartu (každý samostatným otvorením), potom zmazanie súborov z 1. oddielu
        let t = self.parovanie.text_pamate();
        let r1 = self.m.otvor_pamat().and_then(|o| {
            zapis_slot_najviac(o.priecinok(), sp::SLOT, t.as_bytes(), sp::NAJVIAC_BAJTOV_SLOTU).map(|_| ())
        });
        let (k, j) = {
            let g = crate::posledna_sanca::zamkni(&self.krajiny);
            sk::nastav_zname_kody(g.pamat.vsetky_kody());
            (g.pamat.riadky(), (novych_jazykov > 0).then(|| g.jazyky.riadky()))
        };
        let r2 = r1.and_then(|()| {
            self.m.otvor_pamat().and_then(|o| {
                zapis_slot_najviac(o.priecinok(), sk::SLOT, k.as_bytes(), sk::NAJVIAC_BAJTOV_SLOTU)
                    .map(|_| ())
            })
        });
        // H428: slot jazykov len pri nových tituloch
        let r3 = r2.and_then(|()| match &j {
            Some(j) => self.m.otvor_pamat().and_then(|o| {
                zapis_slot_najviac(
                    o.priecinok(),
                    sk::SLOT_JAZYKOV,
                    j.as_bytes(),
                    sk::NAJVIAC_BAJTOV_SLOTU_JAZYKOV,
                )
                .map(|_| ())
            }),
            None => Ok(()),
        });
        let r = r3.and_then(|()| self.m.otvor_koren().and_then(|o| zmaz(o.priecinok())));
        match r {
            Ok(()) => {
                self.prevzatie_obrazu.hotove = true;
                (self.posli)(SpravaS3::Zaznam(format!(
                    "S3: údaje z obrazu pre používateľa prevzaté – označení {oznaceni} (nových {novych}), krajín \
                     {krajin} (nových {novych_krajin}), jazykov {jazykov} (nových {novych_jazykov}); súbory z 1. \
                     oddielu zmazané"
                )));
            }
            Err(e) => (self.posli)(SpravaS3::Zaznam(format!(
                "S3: údaje z obrazu pre používateľa – zápis na kartu zlyhal ({:?}), skúsim znova",
                e.kind()
            ))),
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    const ADRESA: &str = "http://server.example:8096";

    fn subory(server: &str) -> Subory {
        Subory {
            oznacenia: Some(format!(
                "v1\nserver={}\nvyrobene=2026-12-23\no=a1\t603\ttt0133093\t0\no=b2\t-\ttt0000002\t0\n\
                 o=zle\t-\t-\t0\no=c3\t11\t-\t0\n",
                sklenik_korene::oznacenia_s3::kluc_servera(server)
            )),
            krajiny: Some(
                "# hlavička\ntt0133093|603-film|US|2026-12-01|wikidata\ntt0000009|-film|FR|2026-12-02|wikidata\n"
                    .into(),
            ),
            // H428: vymyslené názvy
            jazyky: Some("# hlavička\n-|11-film|ko|Invented Title|2026-12-25|wikidata\n".into()),
        }
    }

    /// **H384 – prevzatie:** len chýbajúce id (známe ostane, ako bolo), krajiny len nové tituly; zlý server = nič.
    #[test]
    fn h384_zlucenie_len_chybajuce_a_zly_server() {
        let mut p = sp::Parovanie::default();
        p.nacitaj(Some("v1\no=a1\t999\t-\t20000\n"));
        let mut k = crate::s3_krajiny::Stav::default();
        k.nacitaj(Some("tt0000009|-film|DE|2026-11-01|wikidata\n"));
        let teraz = Instant::now();
        // zlý server – nič
        assert_eq!(
            zluc(ADRESA, &subory("http://iny.example:8096"), &mut p, &mut k, 20_810, teraz),
            Prevzate::InyServer
        );
        assert_eq!(p.zapamatane().count(), 1);
        assert_eq!(k.pamat.pocet(), (1, 0));
        // správny server (adresa s lomkou a veľkými písmenami – ten istý kľúč)
        let r = zluc("HTTP://server.example:8096/", &subory(ADRESA), &mut p, &mut k, 20_810, teraz);
        assert_eq!(
            r,
            Prevzate::Prevzate {
                oznaceni: 3,
                novych: 2,
                krajin: 2,
                novych_krajin: 1,
                jazykov: 1,
                novych_jazykov: 1
            }
        );
        // H428: jazyk a anglický názov titulu c3 (TMDB 11) v pamäti jazykov
        let t11 = kk::Titul::novy(kk::Druh::Film, None, Some(11)).unwrap();
        assert_eq!(k.jazyky.udaje(&t11), (Some("ko".into()), Some("Invented Title".into())));
        let z: std::collections::HashMap<&String, &lyra_s3::Oznacenia> = p.zapamatane().collect();
        assert_eq!(z.len(), 3);
        assert_eq!(z[&"a1".to_string()].tmdb, Some(999), "známe id sa neprepíše");
        assert_eq!(z[&"b2".to_string()].imdb.as_deref(), Some("tt0000002"));
        assert_eq!(z[&"c3".to_string()].tmdb, Some(11));
        // krajiny: nový titul áno, známy (DE) sa neprepíše
        let t = kk::Titul::novy(kk::Druh::Film, Some("tt0133093"), Some(603)).unwrap();
        assert_eq!(k.pamat.najdi(&t).unwrap().kody, ["US"]);
        let t = kk::Titul::novy(kk::Druh::Film, Some("tt0000009"), None).unwrap();
        assert_eq!(k.pamat.najdi(&t).unwrap().kody, ["DE"]);
        // pamäť párovania na kartu a späť – nové id sú v nej
        let mut q = sp::Parovanie::default();
        q.nacitaj(Some(&p.text_pamate()));
        assert_eq!(q.zapamatane().count(), 3);
        // druhé zlúčenie nič nepridá
        let r = zluc(ADRESA, &subory(ADRESA), &mut p, &mut k, 20_810, teraz);
        assert_eq!(
            r,
            Prevzate::Prevzate {
                oznaceni: 3,
                novych: 0,
                krajin: 2,
                novych_krajin: 0,
                jazykov: 1,
                novych_jazykov: 0
            }
        );
        // poškodený súbor (iná verzia) – ako iný server, nič
        let zly = Subory { oznacenia: Some("v9\nserver=x\n".into()), krajiny: None, jazyky: None };
        assert_eq!(zluc(ADRESA, &zly, &mut p, &mut k, 20_810, teraz), Prevzate::InyServer);
    }

    /// **H384 – súbory na 1. oddiele:** čítanie, zmazanie po prevzatí (aj `….txt`), chýbajúce nevadia.
    #[test]
    fn h384_citanie_a_zmazanie_suborov() {
        let d = std::env::temp_dir().join(format!("klic-h384-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        assert!(citaj(&d).unwrap().ziadne());
        let s = subory(ADRESA);
        fs::write(d.join(SUBOR_OZNACENI), s.oznacenia.as_ref().unwrap()).unwrap();
        fs::write(d.join(format!("{SUBOR_KRAJIN}.txt")), s.krajiny.as_ref().unwrap()).unwrap();
        fs::write(d.join("SKLENIK.TXT"), "x").unwrap();
        let c = citaj(&d).unwrap();
        assert_eq!(c.oznacenia, s.oznacenia);
        assert_eq!(c.krajiny, s.krajiny);
        assert_eq!(c.jazyky, None);
        fs::write(d.join(SUBOR_JAZYKOV), s.jazyky.as_ref().unwrap()).unwrap();
        assert_eq!(citaj(&d).unwrap().jazyky, s.jazyky);
        zmaz(&d).unwrap();
        assert!(citaj(&d).unwrap().ziadne());
        assert!(d.join("SKLENIK.TXT").exists(), "iné súbory ostanú");
        zmaz(&d).unwrap();
        let _ = fs::remove_dir_all(&d);
    }
    /// **H384 – vlákno S3:** bez adresy nič; iný server – nič neprevzaté a súbory ostanú; správny server – sloty
    /// párovania a krajín na karte a súbory z 1. oddielu zmazané; potom už nič.
    #[test]
    fn h384_vlakno_prevezme_a_zmaze() {
        let d = std::env::temp_dir().join(format!("klic-h384-vlakno-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let spravy: std::sync::Arc<std::sync::Mutex<Vec<SpravaS3>>> = Default::default();
        let s2 = spravy.clone();
        let mut v = VlaknoS3::novy(
            Priecinok(d.clone()),
            Box::new(|_: &Priecinok| lyra_s3::Schopnosti::nove()),
            Box::new(|_: &str, _, _| Err(lyra_s3::Chyba::Nesparovane)),
            Box::new(move |s| s2.lock().unwrap().push(s)),
            std::sync::Arc::new(|_: &str, _| {}),
            std::sync::Arc::new(|_| {}),
            Box::new(|| None),
            PamatDomovaS3::default(),
            PORADIE_JAZYKOV,
            crate::s3_pamat::PamatKniznicS3::default(),
        );
        let s = subory(ADRESA);
        fs::write(d.join(SUBOR_OZNACENI), s.oznacenia.as_ref().unwrap()).unwrap();
        fs::write(d.join(SUBOR_KRAJIN), s.krajiny.as_ref().unwrap()).unwrap();
        fs::write(d.join(SUBOR_JAZYKOV), s.jazyky.as_ref().unwrap()).unwrap();
        let zaznamy = || {
            spravy
                .lock()
                .unwrap()
                .iter()
                .filter_map(|x| if let SpravaS3::Zaznam(z) = x { Some(z.clone()) } else { None })
                .collect::<Vec<String>>()
        };
        // bez adresy servera nič
        v.prevezmi_z_obrazu();
        assert!(d.join(SUBOR_OZNACENI).exists() && zaznamy().is_empty());
        // iný server – nič, súbory ostanú
        v.adresa_klienta = Some("http://iny.example:8096".into());
        v.prevezmi_z_obrazu();
        assert!(d.join(SUBOR_OZNACENI).exists() && d.join(SUBOR_KRAJIN).exists());
        assert!(zaznamy().iter().any(|z| z.contains("iný server")), "{:?}", zaznamy());
        assert!(citaj_slot_najviac(&d, sp::SLOT, sp::NAJVIAC_BAJTOV_SLOTU).unwrap().is_none());
        // správny server – prevzaté a zmazané
        v.adresa_klienta = Some(ADRESA.into());
        v.prevezmi_z_obrazu();
        assert!(!d.join(SUBOR_OZNACENI).exists() && !d.join(SUBOR_KRAJIN).exists());
        assert!(!d.join(SUBOR_JAZYKOV).exists());
        let z = zaznamy();
        let posledny = z.last().unwrap();
        assert!(
            posledny.contains("prevzaté – označení 3 (nových 3), krajín 2 (nových 2), jazykov 1 (nových 1)"),
            "{z:?}"
        );
        assert!(!posledny.contains("Invented"), "len počty");
        let j = String::from_utf8(
            citaj_slot_najviac(
                &d,
                crate::s3_krajiny::SLOT_JAZYKOV,
                crate::s3_krajiny::NAJVIAC_BAJTOV_SLOTU_JAZYKOV,
            )
            .unwrap()
            .unwrap(),
        )
        .unwrap();
        assert!(j.contains("-|11-film|ko|Invented Title|2026-12-25|wikidata"), "{j}");
        assert!(!posledny.contains("tt0") && !posledny.contains("example"), "len počty");
        let p =
            String::from_utf8(citaj_slot_najviac(&d, sp::SLOT, sp::NAJVIAC_BAJTOV_SLOTU).unwrap().unwrap())
                .unwrap();
        assert!(p.contains("o=b2\t-\ttt0000002\t0\n"), "{p}");
        let k = String::from_utf8(
            citaj_slot_najviac(&d, crate::s3_krajiny::SLOT, crate::s3_krajiny::NAJVIAC_BAJTOV_SLOTU)
                .unwrap()
                .unwrap(),
        )
        .unwrap();
        assert!(k.contains("tt0133093|603-film|US|2026-12-01|wikidata"), "{k}");
        // druhý raz nič (ani záznam)
        let n = zaznamy().len();
        v.prevezmi_z_obrazu();
        assert_eq!(zaznamy().len(), n);
        let _ = fs::remove_dir_all(&d);
    }
}
