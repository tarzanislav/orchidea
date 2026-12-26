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

impl<M: MiestoS3 + Clone + Send + 'static> VlaknoS3<M> {
    /// Uložená knižnica z karty (raz za proces; pamäť iného servera sa nepoužije).
    fn nacitaj_kniznicu(&mut self) {
        use crate::s3_kniznica as sk;
        if self.kniznica.nacitane {
            return;
        }
        let server =
            adresa_servera(&self.m).ok().flatten().map(|a| sklenik_korene::oznacenia_s3::kluc_servera(&a));
        let b = self
            .m
            .otvor_pamat()
            .and_then(|o| citaj_slot_najviac(o.priecinok(), sk::SLOT, sk::NAJVIAC_BAJTOV));
        let n = self.kniznica.nacitaj(b.ok().flatten().as_deref(), server.as_deref());
        self.kniznica.server = server;
        (self.posli)(SpravaS3::Zaznam(format!("S3: knižnica titulov z karty: titulov {n}")));
    }

    /// O koľko zobudiť vlákno na krok obnovy knižnice (`None` = vypnuté).
    pub(super) fn budenie_kniznice(&self) -> Option<Duration> {
        self.kniznica_zapnuta
            .then(|| self.kniznica.budenie(Instant::now(), teraz_s()).max(Duration::from_millis(50)))
    }

    /// **Krok obnovy uloženej knižnice** (najviac jedna požiadavka); `true` = požiadavka bola. Nič počas filmu,
    /// bez siete pre prácu na pozadí (pohotovosť) a pred spárovaním – vtedy sa pozrie znova o minútu.
    pub(super) fn kniznica_na_pozadi(&mut self) -> bool {
        use crate::s3_kniznica as sk;
        let teraz = Instant::now();
        if !self.kniznica_zapnuta || !self.kniznica.treba_krok(teraz, teraz_s(), je_noc()) {
            return false;
        }
        if self.film.is_some() || (self.hra_film)() || !(self.siet_pozadia)() {
            self.kniznica.odloz(teraz, Duration::from_secs(60));
            return false;
        }
        if !self.kniznica.nacitane {
            self.nacitaj_kniznicu();
        }
        if !self.klient().is_some_and(|k| matches!(k.sparovane(), Ok(true))) {
            self.kniznica.odloz(teraz, Duration::from_secs(60));
            return false;
        }
        let Some(k) = self.klient.as_mut() else { return false };
        let mut nacitaj = |f: &lyra_s3::FilterPoloziek, u: crate::s3_strazca::Ucel| {
            crate::s3_strazca::s_ucelom(u, || k.polozky(f))
        };
        let po = self.kniznica.krok(teraz, teraz_s(), je_noc(), &mut nacitaj);
        if let Some(r) = po.riadok {
            (self.posli)(SpravaS3::Zaznam(r));
        }
        if self.kniznica.na_kartu && self.kniznica.pripravena() {
            self.kniznica.na_kartu = false;
            let t = self.kniznica.na_text();
            let r = self
                .m
                .otvor_pamat()
                .and_then(|o| zapis_slot_najviac(o.priecinok(), sk::SLOT, t.as_bytes(), sk::NAJVIAC_BAJTOV));
            if let Err(e) = r {
                (self.posli)(SpravaS3::Zaznam(format!("S3: knižnica titulov sa neuložila ({:?})", e.kind())));
            }
        }
        po.poziadavka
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
