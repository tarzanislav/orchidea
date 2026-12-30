// SPDX-License-Identifier: Apache-2.0
//! **Presná práca so snímkami** (strih): krok o snímku pri pozastavení a prehratie úseku, ktoré sa samo zastaví.
//!
//! Krok dopredu vezme ďalšiu snímku, ktorá už čaká dekódovaná. Krok dozadu je presný posun tesne za snímku pred
//! hľadanou, trvá teda toľko, čo dekódovanie od najbližšej kľúčovej. Hodiny zatiaľ stoja kdesi inde; pred pokračovaním
//! sa preto urobí posun na ukázanú snímku, aby obraz a zvuk začali spolu.

use super::snimky::OBNOVA_NS;
use super::{Faza, MS, Povod, Slucka};
use crate::vystup::{Dekoder, Platno};
use orchidea_media::r5::Obnova;

/// Najviac krokov naraz.
const NAJVIAC: i32 = 250;
/// Snímka, keď nič nepovie, aká je dlhá.
const SNIMKA_NS: i64 = 40 * MS;
/// Kratší odstup nemajú viditeľné snímky (240 za sekundu), len skryté po strihu.
const NAJKRATSIA_NS: i64 = 4 * MS;

/// Dekodér, ktorý bez ďalších paketov nič nevydá, a súbor, z ktorého sa pre plný zásobník zvuku nečíta.
const NIC_NEJDE_NS: i64 = 300 * MS;

/// Krok, ktorý potreboval posun v súbore.
#[derive(Debug, Clone, Copy)]
enum Cesta {
    /// pred snímku `pred` (`presne` = hneď pred ňu); posunulo sa o `o` pred ňu
    Spat { pred: i64, presne: bool, o: i64 },
    /// za snímku `od`
    Vpred { od: i64 },
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Krok {
    /// o koľko snímok sa má ešte pohnúť
    ziada: i32,
    cesta: Option<Cesta>,
    caka_od: Option<i64>,
    /// čas ukázanej snímky, keď už nesedí s hodinami
    pub miesto_ns: Option<i64>,
}

impl Krok {
    /// Čaká ešte na niečo, čo slučku samo nezobudí?
    pub fn caka(&self) -> bool {
        self.ziada != 0 || self.cesta.is_some()
    }

    fn dlho(&mut self, t: i64) -> bool {
        t - *self.caka_od.get_or_insert(t) > NIC_NEJDE_NS
    }
}

impl<D: Dekoder, P: Platno<D::Snimka>> Slucka<D, P> {
    /// O `o` snímok dopredu alebo dozadu; najprv pozastaví. Len súbor na disku: každý krok dozadu znamená posun a na
    /// server by to bola zakaždým nová požiadavka.
    pub fn krok_o(&mut self, o: i32, t: i64) {
        let ma_obraz = self.beh.as_ref().is_some_and(|b| b.dekoder.is_some());
        if !ma_obraz || self.povod != Povod::Subor {
            return;
        }
        self.zastav_na = None;
        if self.faza == Faza::Skoncene {
            if o > 0 {
                return;
            }
            self.zastav_na_konci(t);
        }
        self.pozastav(true, t);
        self.krok.ziada = self.krok.ziada.saturating_add(o).clamp(-NAJVIAC, NAJVIAC);
    }

    /// Zahrá úsek a na jeho konci pozastaví; posledná vidno snímku pred `po_ns`. Časy sú od začiatku diela.
    pub fn prehraj_usek(&mut self, od_ns: i64, po_ns: i64, t: i64) {
        if self.povod != Povod::Subor || self.beh.is_none() {
            return;
        }
        self.krok = Krok::default();
        if self.faza != Faza::Skoncene {
            self.pozastav(false, t);
        }
        self.posun(od_ns, t);
        self.zastav_na = Some(po_ns);
    }

    /// Dielo dohralo, ale nemá sa zavrieť: ostane pozastavené na poslednej snímke.
    pub(super) fn zastav_na_konci(&mut self, t: i64) {
        self.zastav_na = None;
        self.faza = Faza::Pozastavene;
        let hralo = !std::mem::replace(&mut self.pauza, true);
        if let Some(b) = self.beh.as_mut().filter(|_| hralo) {
            b.p.pauza(t);
            self.krok.miesto_ns = b.ukazana_ns;
        }
    }

    /// Koniec úseku v čase súboru, kým sa hrá.
    fn koniec_useku(&self) -> Option<i64> {
        let po = self.zastav_na.filter(|_| !self.pauza)?;
        Some(self.beh.as_ref()?.p.info().zaciatok_ns.unwrap_or(0).saturating_add(po))
    }

    /// Patrila by snímka pri obnove `o` už za koniec úseku?
    pub(super) fn za_usekom(&self, o: &Obnova) -> bool {
        let cas = self.beh.as_ref().and_then(|b| b.p.stav(o.monotonny_ns).cas_ns);
        let cas = cas.map(|c| c + self.volby.oneskorenie_obrazu_ns + o.perioda_ns / 2);
        self.koniec_useku().zip(cas).is_some_and(|(po, c)| c >= po)
    }

    /// Koľko ostáva do konca úseku; `None` = žiadny sa nehrá alebo hodiny ešte nebežia.
    pub(super) fn do_konca_useku(&self, t: i64) -> Option<i64> {
        Some(self.koniec_useku()? - self.beh.as_ref()?.p.stav(t).cas_ns?)
    }

    pub(super) fn over_usek(&mut self, t: i64) {
        if self.do_konca_useku(t).is_some_and(|z| z <= 0) {
            self.zastav_na = None;
            self.pozastav(true, t);
        }
    }

    /// Trvanie jednej snímky: z ukázaných, z tých, čo sú na ceste, z údajov súboru.
    fn trvanie_snimky(&self) -> i64 {
        let Some(b) = &self.beh else { return SNIMKA_NS };
        let video = b.p.info().video.as_ref().and_then(|v| b.p.stopy().get(v.stopa)?.video);
        let f = video.and_then(|v| v.snimkova_frekvencia).map_or(0.0, |f| f.ako_f64());
        let zo_suboru = (f > 1.0).then_some((1e9 / f) as i64);
        let mut casy: Vec<i64> = b.casy.values().copied().chain(b.ukazana_ns).collect();
        casy.sort_unstable();
        let odstupy = casy.windows(2).map(|w| w[1] - w[0]).filter(|d| *d >= NAJKRATSIA_NS);
        match (zo_suboru, b.trvanie_snimky.or(odstupy.min())) {
            // časy v súbore bývajú zaokrúhlené na milisekundy
            (Some(s), Some(d)) if (s - d).abs() > 3 * MS / 2 => d,
            (Some(s), _) => s,
            (None, d) => d.unwrap_or(SNIMKA_NS),
        }
    }

    /// Volá sa pri pozastavení, keď je po posune prvá snímka už vidno (alebo súbor skončil).
    pub(super) fn krokuj(&mut self, t: i64) -> Result<(), String> {
        if !self.dokonci_cestu(t)? {
            return Ok(());
        }
        let Some(b) = &self.beh else { return Ok(()) };
        let (ukazana, nacita_sa) = (b.ukazana_ns, b.p.stav(t).caka_na_udaje);
        match (self.krok.ziada, ukazana) {
            (0, _) => {}
            (n, _) if n < 0 => {
                self.krok.ziada = 0;
                // za koncom obrazu sa ráta od miesta, kam sa posunulo
                let pred = ukazana.unwrap_or(b.ciel_ns);
                let d = self.trvanie_snimky();
                self.spat(pred, n == -1, i64::from(-n) * d + d / 2, t);
            }
            (_, None) => self.krok.ziada = 0,
            _ if b.p.cakajucich_snimok() > 0 => {
                if self.ukaz_dalsiu(t)? {
                    self.krok.ziada -= 1;
                }
            }
            _ if b.koniec_videa && b.dekoder.as_ref().is_none_or(Dekoder::dokoncil) => self.krok.ziada = 0,
            // zásobník zvuku je plný a bez neho sa ďalej nečíta: začať odtiaľto znova
            (_, Some(od)) if !nacita_sa && (b.casy.is_empty() || self.krok.dlho(t)) => {
                self.krok.ziada -= 1;
                self.chod(Cesta::Vpred { od }, od + 1, t);
            }
            _ => {}
        }
        Ok(())
    }

    /// Po posune: je už vidno tú pravú? Inak sa hľadá ďalej.
    fn dokonci_cestu(&mut self, t: i64) -> Result<bool, String> {
        let Some((cesta, b)) = self.krok.cesta.zip(self.beh.as_ref()) else { return Ok(true) };
        let (ukazana, zaciatok) = (b.ukazana_ns, b.p.info().zaciatok_ns.unwrap_or(0));
        match cesta {
            // pred hľadanou je medzera: skúsiť z väčšej diaľky
            Cesta::Spat { pred, presne, o } if ukazana.is_none_or(|u| u >= pred) && pred - o > zaciatok => {
                self.spat(pred, presne, o.saturating_mul(2), t);
                return Ok(false);
            }
            Cesta::Spat { pred, presne: true, .. } if ukazana.is_some_and(|u| u < pred) => {
                let dalsia = b.snimky.keys().filter_map(|id| b.casy.get(id)).min().copied();
                let hotovo = b.koniec_videa && b.dekoder.as_ref().is_none_or(Dekoder::dokoncil);
                if dalsia.is_some_and(|d| d < pred) {
                    // snímky sú tu hustejšie: až po poslednú pred hľadanou
                    self.ukaz_dalsiu(t)?;
                    return Ok(false);
                }
                if dalsia.is_none() && !hotovo && !self.krok.dlho(t) {
                    return Ok(false);
                }
            }
            Cesta::Vpred { od } if ukazana.is_none() => {
                // za ňou už žiadna nie je
                self.krok = Krok { ziada: self.krok.ziada.min(0), ..Krok::default() };
                self.posun_na(od - zaciatok, t);
                return Ok(false);
            }
            _ => {}
        }
        (self.krok.cesta, self.krok.caka_od, self.krok.miesto_ns) = (None, None, ukazana);
        Ok(true)
    }

    /// `false`, keď ju obrazovka ešte neprevzala; skúsi sa o chvíľu.
    fn ukaz_dalsiu(&mut self, t: i64) -> Result<bool, String> {
        let Some(b) = &mut self.beh else { return Ok(false) };
        let (predtym, v) = (b.ukazana_ns, b.p.krok_vpred());
        self.zdrzania.rozbeh(t);
        if let Some(id) = v.zobraz {
            self.ukaz_snimku(&v, id, Obnova { monotonny_ns: t + OBNOVA_NS, perioda_ns: OBNOVA_NS }, t)?;
        }
        let teraz = self.beh.as_ref().and_then(|b| b.ukazana_ns);
        if teraz == predtym {
            return Ok(false);
        }
        (self.krok.miesto_ns, self.krok.caka_od) = (teraz, None);
        Ok(true)
    }

    fn spat(&mut self, pred: i64, presne: bool, o: i64, t: i64) {
        self.chod(Cesta::Spat { pred, presne, o }, pred - o, t);
    }

    fn chod(&mut self, cesta: Cesta, na: i64, t: i64) {
        let zaciatok = self.beh.as_ref().and_then(|b| b.p.info().zaciatok_ns).unwrap_or(0);
        self.krok = Krok { ziada: self.krok.ziada, cesta: Some(cesta), ..Krok::default() };
        self.posun_na(na - zaciatok, t);
    }
}
