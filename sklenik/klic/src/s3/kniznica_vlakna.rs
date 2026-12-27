//! **H460 – uložená knižnica titulov vo vlákne S3** ([`crate::s3_kniznica`]): načítanie z karty, krok obnovy na
//! pozadí (prvé načítanie raz, novinky raz za deň, týždenná kontrola v noci) a čitatelia bez siete – párovanie
//! verejných zoznamov, index Moje zoznamy, súhrny seriálov Domova, Novo pridané. Presunuté mimo `s3.rs` (strážca
//! veľkosti H423).

use super::*;

/// Párovanie verejných zoznamov (H214) nad uloženou knižnicou: strany z pamäte (bez siete), detail zo servera
/// (v prevádzke sa automaticky nepýta – `AUTOMATICKYCH_DETAILOV_ZA_DEN` = 0).
pub(super) struct ZdrojZPamate<'a> {
    pub kniznica: &'a crate::s3_kniznica::Kniznica,
    pub klient: &'a mut lyra_s3::Klient,
}

impl crate::s3_parovanie::ZdrojKniznice for ZdrojZPamate<'_> {
    fn strana(
        &mut self,
        f: &lyra_s3::FilterPoloziek,
    ) -> Result<(lyra_s3::StranaPoloziek, Vec<lyra_s3::Oznacenia>), crate::s3_verejne::ChybaZdroja> {
        let serial = f.druh.as_deref() == Some("series");
        let s = self.kniznica.strana(serial, f.kurzor.as_deref(), f.limit.unwrap_or(200) as usize);
        let o = s.polozky.iter().map(|p| p.oznacenia.clone()).collect();
        Ok((s, o))
    }
    fn detail(
        &mut self,
        id: &str,
    ) -> Result<(lyra_s3::SuhrnPolozky, lyra_s3::Oznacenia), crate::s3_verejne::ChybaZdroja> {
        crate::s3_parovanie::ZdrojKniznice::detail(&mut *self.klient, id)
    }
}

/// Miestna noc pre týždennú kontrolu.
fn je_noc() -> bool {
    crate::aktualizacia_pouzivatel::miestny_cas().is_some_and(|m| {
        let h = (m.rem_euclid(86_400) / 3600) as u8;
        (crate::s3_kniznica::NOC_OD..crate::s3_kniznica::NOC_DO).contains(&h)
    })
}

/// Sekundy UNIX, keď hodiny majú čas zo siete (inak 0).
fn teraz_s() -> u64 {
    crate::aktualizacia_pouzivatel::miestny_cas().map_or(0, |_| {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
    })
}

/// Pokoj pred prvým načítaním knižnice (nie hneď po štarte, kým sa ovláda Domov – teplo).
const POKOJ_PRVEHO: Duration = Duration::from_secs(20);
/// Pokoj pre úplnú kontrolu cez deň (po 14 dňoch bez nočnej).
const POKOJ_KONTROLY: Duration = Duration::from_secs(10 * 60);
/// **H460 2. fáza:** odpoveď zberača (cez proces 1) sa čaká najviac toľko – proces 1 sa pýta po odpovedi zberača
/// (rytmus ~2 min); mimo domácej siete odpoveď nepríde a krabička ide na server sama.
const CAKANIE_NA_ZBERAC: Duration = Duration::from_secs(4 * 60);
/// Zberač sa po odpovedi (aj „nic“) či bez nej pýta znova najskôr o toľko.
const ZBERAC_ZNOVA: Duration = Duration::from_secs(6 * 3600);
/// Zápis knižnice na kartu zlyhal – znova najskôr o toľko.
const ZAPIS_PO_CHYBE: Duration = Duration::from_secs(10 * 60);

impl<M: MiestoS3 + Clone + Send + 'static> VlaknoS3<M> {
    /// **Posudok D5, H460 2. fáza:** kľúč pamäte = server (odtlačok adresy) a účet (používateľ a rola z prístupového
    /// tokenu – `lyra_s3::Klient::ucet`; nepriehľadný token → id zariadenia) – krabičky toho istého účtu majú ten
    /// istý kľúč (zdieľanie cez zberač), iný účet knižnicu nepoužije; bez tokenov.
    fn kluc_kniznice(&mut self) -> Option<String> {
        let server =
            adresa_servera(&self.m).ok().flatten().map(|a| sklenik_korene::oznacenia_s3::kluc_servera(&a))?;
        let k = self.klient()?;
        let ucet = k.ucet().or_else(|| k.zariadenie().ok().flatten())?;
        Some(sklenik_korene::kniznica_s3::kluc(&server, &ucet))
    }

    /// O koľko zobudiť vlákno na krok obnovy knižnice (`None` = vypnuté).
    pub(super) fn budenie_kniznice(&self) -> Option<Duration> {
        self.kniznica_zapnuta
            .then(|| self.kniznica.budenie(Instant::now(), teraz_s()).max(Duration::from_millis(50)))
    }

    /// Čítanie a zápis karty mimo vlákna S3 (posudok D4): hotové čítanie prevezme, výsledok zápisu vyhodnotí.
    /// `true` = karta je načítaná (smie sa pokračovať krokom).
    fn karta_kniznice(&mut self, kluc: Option<String>) -> bool {
        use crate::s3_kniznica as sk;
        if let Some(z) = self.kniznica.zapis.clone() {
            match z.lock().unwrap_or_else(|e| e.into_inner()).take() {
                None => {}
                Some(true) => self.kniznica.zapis = None,
                Some(false) => {
                    self.kniznica.zapis = None;
                    self.kniznica.na_kartu = true;
                    self.kniznica.zapis_po = Some(Instant::now() + ZAPIS_PO_CHYBE);
                    (self.posli)(SpravaS3::Zaznam(
                        "S3: knižnica titulov sa neuložila (karta) – znova o 10 min".into(),
                    ));
                }
            }
        }
        if self.kniznica.nacitane {
            return true;
        }
        if let Some(c) = self.kniznica.citanie.clone() {
            let hotove = c.lock().unwrap_or_else(|e| e.into_inner()).take();
            if let Some(k) = hotove {
                self.kniznica.citanie = None;
                let n = k.polozky().len();
                self.kniznica.prevezmi(k);
                (self.posli)(SpravaS3::Zaznam(format!("S3: knižnica titulov z karty: titulov {n}")));
                return true;
            }
            return false;
        }
        let vysledok = std::sync::Arc::new(std::sync::Mutex::new(None));
        self.kniznica.citanie = Some(std::sync::Arc::clone(&vysledok));
        let m = self.m.clone();
        let _ = std::thread::Builder::new().name("s3-kniznica".into()).spawn(move || {
            let b =
                m.otvor_pamat().and_then(|o| citaj_slot_najviac(o.priecinok(), sk::SLOT, sk::NAJVIAC_BAJTOV));
            let mut k = crate::s3_kniznica::Kniznica::default();
            k.nacitaj(b.ok().flatten().as_deref(), kluc.as_deref());
            k.server = kluc;
            *vysledok.lock().unwrap_or_else(|e| e.into_inner()) = Some(k);
        });
        false
    }

    /// Zápis knižnice na kartu mimo vlákna – len jeden naraz, po chybe s odkladom.
    fn zapis_kniznice(&mut self) {
        use crate::s3_kniznica as sk;
        let teraz = Instant::now();
        let zberacu = self.kniznica.poslat_zberacu && self.kniznica.pripravena();
        if !(self.kniznica.na_kartu || zberacu)
            || self.kniznica.zapis.is_some()
            || self.kniznica.zapis_po.is_some_and(|t| t > teraz)
        {
            return;
        }
        let na_kartu = std::mem::take(&mut self.kniznica.na_kartu);
        self.kniznica.poslat_zberacu = false;
        // H460 2. fáza: knižnica zo servera aj zberaču (proces 1 ju nahrá) – priečinok výmeny a kľúč
        let zberac = self.kniznica.zberac_run.clone().zip(self.kniznica.server.clone()).filter(|_| zberacu);
        let snimka = self.kniznica.snimka();
        let vysledok = std::sync::Arc::new(std::sync::Mutex::new(None));
        self.kniznica.zapis = Some(std::sync::Arc::clone(&vysledok));
        let m = self.m.clone();
        let r = std::thread::Builder::new().name("s3-kniznica".into()).spawn(move || {
            let cas = snimka.cas();
            let t = snimka.na_text();
            let ok = !na_kartu
                || m.otvor_pamat()
                    .and_then(|o| {
                        zapis_slot_najviac(o.priecinok(), sk::SLOT, t.as_bytes(), sk::NAJVIAC_BAJTOV)
                    })
                    .is_ok();
            if let Some((run, kluc)) = zberac {
                let d = crate::kniznica_zberaca::na_poslanie(&kluc, cas, t.as_bytes());
                let _ = crate::s3_krajiny::zapis_run(&run, crate::kniznica_zberaca::SUBOR_NA_POSLANIE, &d);
            }
            *vysledok.lock().unwrap_or_else(|e| e.into_inner()) = Some(ok);
        });
        if r.is_err() {
            self.kniznica.zapis = None;
            self.kniznica.na_kartu = true;
            self.kniznica.zapis_po = Some(teraz + ZAPIS_PO_CHYBE);
        }
    }

    /// **Krok obnovy uloženej knižnice** (najviac jedna požiadavka); `true` = požiadavka bola. Nič počas filmu,
    /// bez siete pre prácu na pozadí (pohotovosť) a pred spárovaním; prvé načítanie až v pokoji a v chlade.
    pub(super) fn kniznica_na_pozadi(&mut self) -> bool {
        // H483: celý katalóg pre pozadia z TMDB a šetrič Filmy (len pri novej verzii – bez siete)
        if self.kniznica.pripravena() {
            crate::setric_pozadia_tmdb::zverejni_katalog(self.kniznica.verzia(), self.kniznica.polozky());
        }
        let teraz = Instant::now();
        let pokoj = (self.pokoj_klaves)();
        let dlhy_pokoj = pokoj.is_none_or(|p| p >= POKOJ_KONTROLY);
        if !self.kniznica_zapnuta {
            return false;
        }
        if self.kniznica.nacitane
            && (self.kniznica.zapis.is_some() || self.kniznica.na_kartu || self.kniznica.poslat_zberacu)
        {
            let _ = self.karta_kniznice(None);
            self.zapis_kniznice();
        }
        if !self.kniznica.treba_krok(teraz, teraz_s(), je_noc(), dlhy_pokoj) {
            return false;
        }
        if self.film.is_some() || (self.hra_film)() || !(self.siet_pozadia)() {
            self.kniznica.odloz(teraz, Duration::from_secs(60));
            return false;
        }
        if !self.klient().is_some_and(|k| matches!(k.sparovane(), Ok(true))) {
            self.kniznica.odloz(teraz, Duration::from_secs(60));
            return false;
        }
        if !self.kniznica.nacitane {
            let kluc = self.kluc_kniznice();
            if !self.karta_kniznice(kluc) {
                self.kniznica.odloz(teraz, Duration::from_millis(200));
                return false;
            }
        }
        // H460 2. fáza: pred požiadavkou na server S3 najprv zberač v domácej sieti (iná krabička ju už stiahla)
        if self.kniznica.zacina() && self.kniznica_zo_zberaca() {
            return false;
        }
        // prvé načítanie (aj pokračovanie) až v pokoji a v chlade – nie počas ovládania Domova po štarte
        if !self.kniznica.pripravena() && (pokoj.is_some_and(|p| p < POKOJ_PRVEHO) || (self.teplo)()) {
            self.kniznica.odloz(teraz, Duration::from_secs(15));
            return false;
        }
        let Some(k) = self.klient.as_mut() else { return false };
        let mut nacitaj = |f: &lyra_s3::FilterPoloziek, u: crate::s3_strazca::Ucel| {
            crate::s3_strazca::s_ucelom(u, || k.polozky(f))
        };
        let po = self.kniznica.krok(teraz, teraz_s(), je_noc(), dlhy_pokoj, &mut nacitaj);
        if let Some(r) = po.riadok {
            (self.posli)(SpravaS3::Zaznam(r));
        }
        self.zapis_kniznice();
        po.poziadavka
    }

    /// **Posudok B1:** stav strážcu požiadaviek – pri štarte z karty (keď `/run` nič nemal – reštart krabičky), potom
    /// raz za 10 min na kartu; riadok `S3_POZIADAVKY` raz za hodinu.
    pub(super) fn strazca_kazdu_chvilu(&mut self) {
        use crate::s3_strazca as st;
        if let Some(r) = st::riadok_hodiny() {
            (self.posli)(SpravaS3::Zaznam(r));
        }
        if cfg!(test) {
            return;
        }
        // H462: denný súhrn `S3_POZIADAVKY_DEN` (počty dňa v /run a na karte – prežijú reštart)
        {
            use crate::s3_poziadavky_den as pd;
            let m = &self.m;
            let citaj = || {
                let b =
                    m.otvor_pamat().and_then(|o| citaj_slot_najviac(o.priecinok(), pd::SLOT_KARTY, 1 << 12));
                b.ok().flatten().map(|b| String::from_utf8_lossy(&b).into_owned())
            };
            let zapis = |t: &str| {
                let _ = m
                    .otvor_pamat()
                    .and_then(|o| zapis_slot_najviac(o.priecinok(), pd::SLOT_KARTY, t.as_bytes(), 1 << 12));
            };
            if let Some(r) = pd::krok_spolocny(citaj, zapis) {
                (self.posli)(SpravaS3::Zaznam(r));
            }
        }
        let teraz = Instant::now();
        if self.strazca_na_karte.is_some_and(|t| teraz.saturating_duration_since(t) < st::NA_KARTU_KAZDYCH) {
            return;
        }
        let prvy = self.strazca_na_karte.is_none();
        self.strazca_na_karte = Some(teraz);
        if prvy {
            if let Ok(Some(b)) =
                self.m.otvor_pamat().and_then(|o| citaj_slot_najviac(o.priecinok(), st::SLOT_KARTY, 1 << 16))
                && st::nacitaj_z_karty(&String::from_utf8_lossy(&b))
            {
                (self.posli)(SpravaS3::Zaznam(
                    "S3: strop požiadaviek – stav z karty (reštart krabičky)".into(),
                ));
            }
            return;
        }
        if let Some(t) = st::text_spolocneho() {
            let _ = self
                .m
                .otvor_pamat()
                .and_then(|o| zapis_slot_najviac(o.priecinok(), st::SLOT_KARTY, t.as_bytes(), 1 << 16));
        }
    }

    /// **H460 2. fáza:** knižnica zo zberača pred požiadavkou na server – žiadosť procesu 1 (`ziadost`) a čakanie na
    /// odpoveď (`prijate`, najviac [`CAKANIE_NA_ZBERAC`]). Čerstvá (< 1 deň) a novšia ako vlastná → prevezme sa
    /// (na server nič); „nic“, stará alebo bez odpovede (mimo domácej siete) → server, zberač znova o
    /// [`ZBERAC_ZNOVA`]. `true` = teraz krok nie (čaká sa alebo prevzaté).
    fn kniznica_zo_zberaca(&mut self) -> bool {
        use crate::kniznica_zberaca as kz;
        let (Some(run), Some(kluc)) = (self.kniznica.zberac_run.clone(), self.kniznica.server.clone()) else {
            return false;
        };
        let teraz = Instant::now();
        if let Some(od) = self.kniznica.zberac_od {
            let prijate = run.join(kz::SUBOR_PRIJATE);
            if let Ok(b) = std::fs::read(&prijate) {
                let _ = std::fs::remove_file(&prijate);
                self.kniznica.zberac_od = None;
                self.kniznica.zberac_az = Some(teraz + ZBERAC_ZNOVA);
                return self.prevezmi_zo_zberaca(&b, &kluc);
            }
            if teraz.saturating_duration_since(od) < CAKANIE_NA_ZBERAC {
                self.kniznica.odloz(teraz, Duration::from_secs(2));
                return true;
            }
            let _ = std::fs::remove_file(run.join(kz::SUBOR_ZIADOSTI));
            self.kniznica.zberac_od = None;
            self.kniznica.zberac_az = Some(teraz + ZBERAC_ZNOVA);
            (self.posli)(SpravaS3::Zaznam("S3: knižnica titulov – zberač neodpovedal, zo servera".into()));
            return false;
        }
        if self.kniznica.zberac_az.is_some_and(|t| t > teraz) {
            return false;
        }
        let _ = std::fs::remove_file(run.join(kz::SUBOR_PRIJATE));
        if crate::s3_krajiny::zapis_run(&run, kz::SUBOR_ZIADOSTI, kz::ziadost_text(&kluc).as_bytes()).is_err()
        {
            self.kniznica.zberac_az = Some(teraz + ZBERAC_ZNOVA);
            return false;
        }
        self.kniznica.zberac_od = Some(teraz);
        self.kniznica.odloz(teraz, Duration::from_secs(2));
        true
    }

    /// Knižnica od zberača: prevezme sa, keď je pre ten istý kľúč, celá, čerstvá a novšia ako vlastná.
    fn prevezmi_zo_zberaca(&mut self, b: &[u8], kluc: &str) -> bool {
        let Some((_, obsah)) = sklenik_korene::kniznica_s3::subor_z_bajtov(b) else { return false };
        let mut k = crate::s3_kniznica::Kniznica::default();
        let n = k.nacitaj(Some(obsah), Some(kluc));
        let cerstva = teraz_s().saturating_sub(k.novinky_s()) <= sklenik_korene::kniznica_s3::CERSTVA_S;
        if n == 0 || !k.pripravena() || !cerstva || k.novinky_s() <= self.kniznica.novinky_s() {
            return false;
        }
        k.server = Some(kluc.to_string());
        self.kniznica.prevezmi(k);
        self.kniznica.na_kartu = true;
        self.zapis_kniznice();
        (self.posli)(SpravaS3::Zaznam(format!(
            "S3: knižnica titulov zo zberača: titulov {n} (zo servera nič)"
        )));
        true
    }

    /// **Posudok D2:** hľadanie (Hľadať) z uloženej knižnice – 0 požiadaviek; bez knižnice na server až od 3 znakov
    /// (kratší text = prázdny výsledok). `true` = vybavené (relácia dostala stranu).
    pub(super) fn hladanie_z_kniznice(&mut self, f: &lyra_s3::FilterPoloziek) -> bool {
        if !self.kniznica_zapnuta {
            return false;
        }
        // H460 (minimum): mriežka Filmy či Seriály z pamäte, keď zoradenie a filtre pamäť vie
        if f.hladaj.is_none()
            && let Some(strana) = self.kniznica.mriezka(f)
        {
            let u = orchidea_tv::s3::UdalostKniznice::Strana(Box::new(f.clone()), Box::new(strana));
            (self.posli)(SpravaS3::Kniznica(u));
            return true;
        }
        let Some(q) = f.hladaj.as_deref() else { return false };
        let len_nazov = f.zaner.is_none() && f.osoba.is_none() && f.rok.is_none() && f.rozlisenie.is_none();
        let strana = if self.kniznica.pripravena() && len_nazov {
            self.kniznica.hladaj(q, f.druh.as_deref(), f.kurzor.as_deref(), f.limit.unwrap_or(60) as usize)
        } else if q.trim().chars().count() < 3 {
            lyra_s3::StranaPoloziek::default()
        } else {
            return false;
        };
        let u = orchidea_tv::s3::UdalostKniznice::Strana(Box::new(f.clone()), Box::new(strana));
        (self.posli)(SpravaS3::Kniznica(u));
        true
    }

    /// Index Moje zoznamy z uloženej knižnice (bez siete) – len keď sa knižnica zmenila; riadok do denníka.
    pub(super) fn index_z_kniznice(&mut self) -> Option<String> {
        if !self.kniznica.pripravena() || self.kniznica_index == Some(self.kniznica.verzia()) {
            return None;
        }
        let mut i = IndexKniznice::default();
        for p in self.kniznica.polozky() {
            i.pridaj(p.clone());
        }
        self.kniznica_index = Some(self.kniznica.verzia());
        let r = format!("z uloženej knižnice, položiek {}", i.zname.len());
        let teraz = Instant::now();
        self.index_kniznice = Some((teraz, teraz, i));
        Some(r)
    }

    /// Náhodný výber (príkaz relácie): jednoduchý filter z indexu knižnice bez siete, inak zo servera (H154).
    pub(super) fn nahodny_prikaz(&mut self, f: &lyra_s3::FilterPoloziek) {
        let nahoda = nahodne_cislo();
        // H460: index z uloženej knižnice platí, kým sa knižnica nezmení
        let z_indexu = (jednoduchy_nahodny(f) && self.index_plati())
            .then(|| {
                self.index_kniznice
                    .as_ref()
                    .map(|x| nahodny_z_indexu(&x.2, f.druh.as_deref(), f.krajina.as_deref(), nahoda))
            })
            .flatten();
        let (id, riadok) = match z_indexu {
            Some(id) => (id, "S3: náhodný výber – z indexu knižnice".to_string()),
            None => {
                // H154: pomer filmov a seriálov z indexu (aj staršieho) – z ľavého menu potom len jeden
                // druh; H158 (nález H157 d6): počíta sa len keď index nevybral (zoradenie celého indexu)
                let pomer = self.index_kniznice.as_ref().map(|(_, _, i)| pocty_druhov(i));
                match self.klient().map(|k| nahodny_titul(k, f, nahoda, pomer)) {
                    Some(Ok((id, n))) => (id, format!("S3: náhodný výber – z {n} titulov")),
                    Some(Err(e)) => (None, format!("S3: náhodný výber – chyba ({})", druh_chyby(&e))),
                    None => (None, "S3: náhodný výber – bez spojenia".into()),
                }
            }
        };
        (self.posli)(SpravaS3::Zaznam(riadok));
        (self.posli)(SpravaS3::Nahodny(id));
    }

    /// Index knižnice platí pre Náhodný výber: z uloženej knižnice (kým sa nezmení), inak najviac deň.
    pub(super) fn index_plati(&mut self) -> bool {
        if self.kniznica_zapnuta && (self.index_z_kniznice().is_some() || self.kniznica_index.is_some()) {
            return true;
        }
        self.index_kniznice.as_ref().is_some_and(|(_, cely, _)| cely.elapsed() < PLATNOST_CELEHO_INDEXU)
    }

    /// Súhrny seriálov dielov Domova (H273) z uloženej knižnice – len s podpísaným obrázkom (súhrn z karty adresy
    /// obrázkov bez podpisu nemá; taký seriál ostane na detail po jednom). Vráti doplnok riadku.
    pub(super) fn serialy_z_kniznice(&mut self, chybajuce: &std::collections::BTreeSet<String>) -> String {
        if !self.kniznica.pripravena() {
            return String::new();
        }
        let teraz = Instant::now();
        let mut n = 0;
        for p in self.kniznica.druhu(true).filter(|p| chybajuce.contains(&p.id)) {
            let podpisany = p
                .obrazky
                .plagat
                .as_deref()
                .or(p.obrazky.pozadie.as_deref())
                .is_some_and(|o| o.contains("sig="));
            if podpisany && !self.serialy_domova.contains_key(&p.id) {
                self.serialy_domova.insert(p.id.clone(), (teraz, p.clone()));
                n += 1;
            }
        }
        format!(" · zo uloženej knižnice {n}")
    }

    /// Novo pridané (filmy aj seriály spolu, najnovšie prvé) z uloženej knižnice; `None` = knižnica ešte nie je.
    pub(super) fn novo_pridane_z_kniznice(
        &self,
        druh: Option<lyra_s3::DruhPolozky>,
        n: usize,
    ) -> Option<Vec<lyra_s3::SuhrnPolozky>> {
        (self.kniznica_zapnuta && self.kniznica.pripravena()).then(|| {
            self.kniznica
                .polozky()
                .iter()
                .filter(|p| druh.as_ref().is_none_or(|d| p.druh == *d))
                .take(n)
                .cloned()
                .collect()
        })
    }
}
