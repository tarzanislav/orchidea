//! **Príjem v slučkách Domova** (vyňaté z `tv_obrazovka.rs`, H497 – strážca veľkosti H423): správa alebo kláves z kanála
//! so začiatkom merania odozvy (H27), zlučovanie čakajúcich šípok (H57) a brána stlačení – OK, ▶ a Späť stlačené skôr,
//! než človek videl terajšiu obrazovku, sa nevykonajú ([`crate::ovladanie::brana`]).

use super::*;

/// H96: kláves prijatý vláknom vstupu, ktorý slučka ešte nespracovala (v kanáli alebo odložený pri zlučovaní).
pub(super) fn kluc_caka() -> bool {
    odozva().kluc_caka()
}

/// H27: slučka obrazovky vybrala z kanála správu – pri klávese začína meranie odozvy. H57: iná správa (sieť,
/// vlákno) po klávese bez obrazu sa poznačí (obraz čakal na údaje). **H497:** `false` = OK, ▶ alebo Späť stlačené skôr,
/// než človek videl terajšiu obrazovku – nevykoná sa (`ovladanie::brana`).
pub(super) fn zaznac_vstup<E>(prijate: &Result<Vstup, E>) -> bool {
    use crate::ovladanie::brana;
    let teraz = std::time::Instant::now();
    match prijate {
        Ok(x @ (Vstup::Klaves(..) | Vstup::Tlacidlo(_))) => {
            let t = match x {
                Vstup::Tlacidlo(t) => Some(*t),
                Vstup::Klaves(kod, _) => ovladac::z_klavesu(*kod),
                _ => None,
            };
            let mut o = odozva();
            if !brana::pusti(t, o.prijate.front().copied(), o.prijate.len(), teraz) {
                o.prijate.pop_front();
                return false;
            }
            o.vybrany(teraz);
        }
        Ok(Vstup::Obraz(_) | Vstup::Setric | Vstup::Koniec) => {}
        Err(_) => brana::bez_klavesu(),
        Ok(x) => {
            brana::bez_klavesu();
            match x {
                Vstup::Prehravac(r) => brana::riadok_filmu(r),
                Vstup::PrehravacKoniec => brana::film_skoncil(),
                _ => {}
            }
            odozva().sprava(teraz);
        }
    }
    true
}

/// H497: súhrn ovládania (raz za 10 min, len keď sa stláčalo) – pri prebudení slučky, ktoré aj tak je.
pub(super) fn suhrn_ovladania() {
    if let Some(r) = crate::ovladanie::brana::suhrn(std::time::Instant::now()) {
        println!("{r}");
    }
}

/// H497: riadok klávesu pre prehrávač s časom stlačenia práve vybraného klávesu (meranie pokračovania po pauze).
pub(super) fn s_casom_klavesu(r: String) -> String {
    let vek = odozva().vybrany.map(|(stlaceny, _)| stlaceny.elapsed().as_millis() as u64);
    let teraz = crate::ovladanie::teraz_ms();
    vek.map_or_else(|| r.clone(), |v| crate::ovladanie::s_casom(&r, teraz.saturating_sub(v)))
}

/// H57: správa odložená pri zlučovaní (plagáty H42, klávesy H57) – vybraná z kanála skôr, spracuje sa až teraz;
/// meranie odozvy klávesu začína až tu (pri odložení by prepísalo meranie klávesu, ktorý ešte čaká na obraz).
pub(super) fn z_odlozenych(navyse: &mut Option<Vstup>) -> Option<Vstup> {
    let x: Result<Vstup, ()> = Ok(navyse.take()?);
    if zaznac_vstup(&x) { x.ok() } else { None }
}

/// H57: smerové tlačidlo – šípky a o stranu; pri podržaní sa opakuje (ovládač aj klávesnica), čakajúce sa zlúčia.
pub(super) fn smerove(t: Tlacidlo) -> bool {
    matches!(
        t,
        Tlacidlo::Hore
            | Tlacidlo::Dole
            | Tlacidlo::Vlavo
            | Tlacidlo::Vpravo
            | Tlacidlo::StranaHore
            | Tlacidlo::StranaDole
    )
}

/// H57 (vlastník 7. 12.: „pohyb po menu musí byť svižný“): ďalší **už čakajúci** smerový kláves (tlačidlo
/// ovládača alebo šípka klávesnice) – volajúci ho vybaví bez kreslenia a nakreslí raz po celom rade. Podržaná
/// šípka tak nečaká na kreslenie každého medzikroku (denník 6. 12.: IPTV na 02 – 6 klávesov za sekundu, každý
/// ~175 ms kreslenia, posledný čakal 534 ms) a zameranie po pustení nebeží ďalej. Nečaká sa nič – len to, čo už je
/// v kanáli. Iná správa sa odloží do `navyse` (spracuje sa po kreslení) a vráti sa `None`.
pub(super) fn dalsi_smerovy(vstup: &mpsc::Receiver<Vstup>, navyse: &mut Option<Vstup>) -> Option<Tlacidlo> {
    if navyse.is_some() {
        return None;
    }
    let x = vyber_hned(vstup).ok()?;
    let t = match &x {
        Vstup::Tlacidlo(t) => Some(*t),
        Vstup::Klaves(kod, _) => ovladac::z_klavesu(*kod),
        _ => None,
    };
    match t {
        Some(t) if smerove(t) => {
            odozva().zluceny(std::time::Instant::now());
            crate::ovladanie::brana::zlucena();
            Some(t)
        }
        _ => {
            *navyse = Some(x);
            None
        }
    }
}

/// H57: ďalší čakajúci smerový kláves ako kláves obrazovky (pozri [`dalsi_smerovy`]).
pub(super) fn dalsi_smerovy_kluc(vstup: &mpsc::Receiver<Vstup>, navyse: &mut Option<Vstup>) -> Option<Kluc> {
    dalsi_smerovy(vstup, navyse).and_then(kluc_domova)
}

/// H57: kláves relácie S3 a hneď čakajúce smerové klávesy do toho istého kreslenia – kým krok len kreslí. **H497:** aj
/// pri písaní v Hľadať (šípka je tam pohyb po klávesnici na obrazovke, znak píše až OK): 02 31. 12. kreslila každý
/// z 8 krokov po 68 ms a posledný čakal 781 ms.
pub(super) fn kluc_s3_so_sipkami(
    r: &mut crate::s3::RelaciaS3,
    k: Kluc,
    vstup: &mpsc::Receiver<Vstup>,
    navyse: &mut Option<Vstup>,
) -> crate::s3::VysledokS3 {
    use crate::s3::KrokS3 as K;
    let mut krok = r.kluc(k);
    while matches!(krok.krok, K::Nic | K::Kresli | K::KresliMenu | K::KresliOblast { .. })
        && let Some(k2) = dalsi_smerovy_kluc(vstup, navyse)
    {
        krok.pridaj(r.kluc(k2));
    }
    krok
}

/// H43: hlavná slučka začína čakať na vstup – odpoveď na čakajúcu otázku `ZIJES` (len s otvorenou obrazovkou).
pub(super) fn zacni_cakanie() {
    if POTVRDENIE.zacni_cakanie() {
        println!("{ODPOVED_ZIJEM}");
    }
}

/// Správa z kanála slučky (čaká najviac `cakaj`) – H27: so zápisom začiatku merania odozvy.
pub(super) fn prijmi_do(
    vstup: &mpsc::Receiver<Vstup>,
    cakaj: Duration,
) -> Result<Vstup, mpsc::RecvTimeoutError> {
    zacni_cakanie();
    let do_kedy = std::time::Instant::now().checked_add(cakaj);
    let r = loop {
        // `Duration::MAX` = bez termínu
        let zostava = do_kedy.map_or(cakaj, |t| t.saturating_duration_since(std::time::Instant::now()));
        let r = vstup.recv_timeout(zostava);
        if zaznac_vstup(&r) {
            break r;
        }
    };
    POTVRDENIE.skonci_cakanie();
    suhrn_ovladania();
    // H70: obraz po časovači nie je odpoveď na kláves bez obrazu (`SledovanieOdozvy::casovac`)
    if matches!(r, Err(mpsc::RecvTimeoutError::Timeout)) {
        odozva().casovac();
    }
    r
}

/// Správa z kanála slučky (čaká bez obmedzenia) – H27: so zápisom začiatku merania odozvy.
pub(super) fn prijmi(vstup: &mpsc::Receiver<Vstup>) -> Result<Vstup, mpsc::RecvError> {
    zacni_cakanie();
    let r = loop {
        let r = vstup.recv();
        if zaznac_vstup(&r) {
            break r;
        }
    };
    POTVRDENIE.skonci_cakanie();
    suhrn_ovladania();
    r
}

/// Správa z kanála slučky bez čakania – H27: so zápisom začiatku merania odozvy.
pub(super) fn prijmi_hned(vstup: &mpsc::Receiver<Vstup>) -> Result<Vstup, mpsc::TryRecvError> {
    loop {
        let r = vyber_hned(vstup);
        if zaznac_vstup(&r) {
            return r;
        }
    }
}

/// H57: správa z kanála bez čakania a bez merania – pri zlučovaní (plagáty, klávesy); odložená správa sa zmeria
/// až pri spracovaní ([`z_odlozenych`]).
pub(super) fn vyber_hned(vstup: &mpsc::Receiver<Vstup>) -> Result<Vstup, mpsc::TryRecvError> {
    zacni_cakanie();
    let r = vstup.try_recv();
    POTVRDENIE.skonci_cakanie();
    r
}
