//! **Prúd z Kinovny tak, ako ho vidí prehrávač:** čas od začiatku filmu, všetky stopy zvuku aj titulky mimo súboru.
//! O nový plán (vypršaná adresa, skok v HLS mimo pripravenej časti) sa stará sám a prehrávač pritom nečaká.

use super::titulky::Vonkajsie;
use super::{Prehratelne, Pride, Relacia, Spojka, Zadanie, otvor_prud};
use crate::prehravanie::overenie;
use lyra_prud::OtvaracHttp;
use lyra_prud::rozsah::Ovladanie;
use lyra_prud::s3::OtvorenyPlan;
use lyra_s3::{Hratelnost, MoznostZvuku};
use orchidea_jadro::{Chyba, Vysledok as VysledokJadra};
use orchidea_media::cas::{na_ns, z_ns};
use orchidea_media::kontajner::{FormatKontajnera, Kapitola, Kontajner, PolohaPaketu, Posun};
use orchidea_media::stopa::DruhStopy;
use orchidea_media::znacky::Znacky;
use orchidea_media::{Paket, Stopa};
use std::sync::Arc;
use std::sync::mpsc::TryRecvError;
use std::time::{Duration, Instant};

const MS: i64 = 1_000_000;
/// O toľko skôr, než majú byť vidno, dostane prehrávač titulky mimo súboru.
const TITULKY_VOPRED_NS: i64 = 1_000 * MS;
/// Po stiahnutí uprostred filmu patria k veci aj titulky, ktoré sa začali nedávno.
const TITULKY_SPAT_NS: i64 = 15_000 * MS;
/// Posun o menej sa pri novom otvorení HLS nerobí: server začína na najbližšej kľúčovej snímke.
const BLIZKO_NS: i64 = 1_500 * MS;
/// Kľúčová snímka pred miestom posunu býva bližšie; ďalej znamená, že prúd tam ešte nesiaha.
const DALEKO_NS: i64 = 15_000 * MS;
/// Keď server odmietne aj novú adresu, ďalšia sa pýta najskôr po tomto čase a potom vždy dvakrát redšie.
const ADRESA_ZNOVA: Duration = Duration::from_secs(5);

/// Keď človek skáče po filme rýchlo za sebou, plán sa pýta až pre miesto, na ktorom ostane.
const SKACE: Duration = Duration::from_secs(2);
const USTALENIE: Duration = Duration::from_millis(300);

/// HLS sa presúva inam.
enum Presun {
    Ustaluje(Instant),
    Plan(Pride),
    Otvara(Box<OtvorenyPlan>, Box<Prehratelne>),
}

struct Titulky {
    t: Arc<Vonkajsie>,
    /// ďalší titulok; `None` = ešte nie sú stiahnuté
    dalsi: Option<usize>,
}

pub(super) struct Prud {
    k: Box<dyn Kontajner>,
    stopy: Vec<Stopa>,
    /// stopa zvuku prúdu a stopa, za ktorú sa vydáva (HLS má len jednu)
    presunuta: Option<(usize, usize)>,
    titulky: Vec<Titulky>,
    prva_pridana: usize,
    spojka: Spojka,
    z: Zadanie,
    zvuk: Option<u32>,
    relacia: Arc<Relacia>,
    hls: bool,
    /// relácia HLS na serveri
    prud_servera: Option<String>,
    /// čas filmu mínus čas prúdu
    posun_ns: i64,
    trvanie_ns: Option<i64>,
    /// čas filmu, po ktorý prehrávač už niečo dostal
    cas_ns: i64,
    zacate: bool,
    presun: Option<(Presun, i64)>,
    presunute: Option<Instant>,
    /// po posune ešte neprišiel paket: chyba znamená, že prúd tam nesiaha
    po_posune: Option<i64>,
    ovladanie: Option<Ovladanie>,
    adresa: Option<Pride>,
    adresa_o: Option<Instant>,
    /// koľko adries za sebou neprinieslo ani jeden paket
    adries: u32,
}

impl std::fmt::Debug for Prud {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Prud(HLS {}, {:?})", self.hls, self.k)
    }
}

/// Čas zo servera v nanosekundách. Nezmysel (viac než tisíc hodín) sa oreže, aby sa s ním dalo počítať.
fn z_ms(ms: u64) -> i64 {
    i64::try_from(ms.min(1_000 * 3_600_000)).unwrap_or(0) * MS
}

/// Čas filmu, ktorým sa prúd začína, mínus čas jeho prvého paketu.
fn posun_osi(p: &Prehratelne, k: &dyn Kontajner) -> i64 {
    if !p.plan.je_hls() {
        return 0;
    }
    z_ms(p.plan.posun_prudu_ms.unwrap_or(0)) - k.zaciatok_ns().unwrap_or(0)
}

impl Prud {
    pub fn novy(
        k: Box<dyn Kontajner>,
        p: &Prehratelne,
        spojka: Spojka,
        z: Zadanie,
        zvuk: Option<u32>,
        relacia: Arc<Relacia>,
    ) -> Prud {
        let hls = p.plan.je_hls();
        let dlzka = p.plan.dlzka_ms.map(z_ms);
        Prud {
            stopy: k.stopy().to_vec(),
            presunuta: None,
            titulky: Vec::new(),
            prva_pridana: k.stopy().len(),
            spojka,
            z,
            zvuk,
            relacia,
            hls,
            prud_servera: p.plan.relacia.clone(),
            posun_ns: posun_osi(p, &*k),
            trvanie_ns: if hls { dlzka } else { k.trvanie_ns().or(dlzka) },
            cas_ns: 0,
            zacate: false,
            presun: None,
            presunute: None,
            po_posune: None,
            ovladanie: None,
            adresa: None,
            adresa_o: None,
            adries: 0,
            k,
        }
    }

    pub fn nastav_ovladanie(&mut self, o: Option<Ovladanie>) {
        self.ovladanie = o;
    }

    /// Predvolená bude stopa `i`; bez nej ostane, ako ju má súbor.
    pub fn predvol_zvuk(&mut self, i: Option<usize>) {
        let Some(i) = i else { return };
        for (n, s) in self.stopy.iter_mut().enumerate().filter(|(_, s)| s.druh == DruhStopy::Zvuk) {
            s.predvolena = n == i;
        }
    }

    /// Popri zvuku, ktorý server práve posiela, ukáže aj ostatné; vráti číslo stopy na serveri ku každej stope.
    pub fn pridaj_zvuky(&mut self, v: &[MoznostZvuku], hra: Option<u32>) -> Vec<Option<u32>> {
        let mut ponuka = vec![None; self.stopy.len()];
        let zvuk = self.stopy.iter().position(|s| s.druh == DruhStopy::Zvuk);
        let v: Vec<_> = v.iter().filter(|m| m.hratelnost != Hratelnost::Nie && m.prud.is_some()).collect();
        let Some(zvuk) = zvuk.filter(|z| z + 1 == self.stopy.len() && v.iter().any(|m| m.prud == hra)) else {
            return ponuka;
        };
        let vzor = self.stopy.remove(zvuk);
        ponuka.truncate(zvuk);
        for (n, m) in v.iter().enumerate() {
            let mut s = vzor.clone();
            s.cislo += (n as u64) << 32;
            (s.jazyk, s.meno, s.predvolena) = (m.jazyk.clone(), m.nazov.clone(), m.prud == hra);
            if m.prud == hra {
                self.presunuta = Some((zvuk, self.stopy.len()));
            }
            self.stopy.push(s);
            ponuka.push(m.prud);
        }
        self.prva_pridana = self.stopy.len();
        ponuka
    }

    /// Pridá stopu titulkov a vráti jej index.
    pub fn pridaj_titulky(&mut self, t: Arc<Vonkajsie>) -> usize {
        let mut s = t.stopa.clone();
        s.cislo = (1 << 48) + self.stopy.len() as u64;
        self.stopy.push(s);
        self.titulky.push(Titulky { t, dalsi: None });
        self.stopy.len() - 1
    }

    /// Titulok, ktorý je na rade.
    fn dalsi_titulok(&mut self) -> Option<Paket> {
        let cas = self.cas_ns;
        for (n, x) in self.titulky.iter_mut().enumerate() {
            let Some(v) = x.t.hotove() else { continue };
            let i = *x.dalsi.get_or_insert_with(|| v.partition_point(|u| u.1 <= cas - TITULKY_SPAT_NS));
            let Some((od, po, text)) = v.get(i).filter(|u| u.0 <= cas + TITULKY_VOPRED_NS) else { continue };
            x.dalsi = Some(i + 1);
            return Some(Paket {
                stopa: self.prva_pridana + n,
                data: text.clone().into_bytes(),
                pts: Some(od / MS),
                dts: None,
                trvanie: Some((po - od) / MS),
                klucovy: true,
                prerusenie: false,
                orezat_zaciatok: 0,
                orezat_koniec: 0,
                pozicia: 0,
            });
        }
        None
    }

    /// Server podpísanú adresu odmietol (vypršala): čítanie čaká na novú, vypýta sa popri ňom.
    fn obnov_adresu(&mut self) {
        let Some(o) = self.ovladanie.as_ref().filter(|o| o.treba_novu_adresu()) else { return };
        if let Some(rx) = &self.adresa {
            let p = match rx.plan.try_recv() {
                Err(TryRecvError::Empty) => return,
                Ok(Ok(p)) => Some(p),
                _ => None,
            };
            self.adresa = None;
            if let Some(o2) = p.and_then(|p| OtvaracHttp::novy(&p.adresa, overenie(&p.adresa)).ok()) {
                o.vymen(Arc::new(o2));
            }
        } else if self.adresa_o.is_none_or(|a| a.elapsed() >= ADRESA_ZNOVA * (1 << self.adries.min(6)) / 2) {
            (self.adresa_o, self.adries) = (Some(Instant::now()), self.adries + 1);
            self.adresa = Some(self.spojka.vypytaj(&self.z, self.zvuk, None));
        }
    }

    /// Server začne HLS pripravovať od iného miesta.
    fn presun_na(&mut self, ciel_ns: i64) {
        self.spojka.koniec_prudu(self.prud_servera.take());
        let skace = self.presunute.replace(Instant::now()).is_some_and(|p| p.elapsed() < SKACE);
        let p = if skace { Presun::Ustaluje(Instant::now()) } else { self.plan_od(ciel_ns) };
        (self.presun, self.po_posune) = (Some((p, ciel_ns)), None);
    }

    fn plan_od(&self, ciel_ns: i64) -> Presun {
        let od = u64::try_from(ciel_ns / MS).unwrap_or(0);
        Presun::Plan(self.spojka.vypytaj(&self.z, self.zvuk, Some(od)))
    }

    /// Posunie presun ďalej; `true` = ešte sa čaká.
    fn presuva_sa(&mut self) -> VysledokJadra<bool> {
        let chyba = |t: String| Chyba::VstupVystup(format!("sieť: {t}"));
        let Some((p, ciel)) = self.presun.take() else { return Ok(false) };
        let dalej = match p {
            Presun::Ustaluje(od) if od.elapsed() < USTALENIE => Presun::Ustaluje(od),
            Presun::Ustaluje(_) => self.plan_od(ciel),
            Presun::Plan(rx) => match rx.plan.try_recv() {
                Err(TryRecvError::Empty) => Presun::Plan(rx),
                Ok(Ok(p)) => {
                    self.prud_servera = p.plan.relacia.clone();
                    self.relacia.iny_prud(p.plan.relacia.clone());
                    Presun::Otvara(Box::new(otvor_prud(&p).map_err(chyba)?), Box::new(p))
                }
                Ok(Err(e)) => return Err(chyba(e.text)),
                Err(TryRecvError::Disconnected) => return Err(chyba("plán neprišiel".into())),
            },
            Presun::Otvara(mut o, p) => match o.otvaranie.hotove() {
                None => Presun::Otvara(o, p),
                Some(k) => {
                    let k: Box<dyn Kontajner> = Box::new(k?);
                    self.posun_ns = posun_osi(&p, &*k);
                    self.k = k;
                    let zaciatok = self.zaciatok_prudu();
                    if ciel - zaciatok > BLIZKO_NS {
                        self.k.posun(ciel - self.posun_ns, Posun::Presny)?;
                    }
                    return Ok(false);
                }
            },
        };
        self.presun = Some((dalej, ciel));
        Ok(true)
    }

    /// Čas filmu, ktorým sa pripravený prúd začína.
    fn zaciatok_prudu(&self) -> i64 {
        self.k.zaciatok_ns().unwrap_or(0) + self.posun_ns
    }

    fn cas_paketu(&self, p: &Paket) -> Option<i64> {
        let z = self.k.stopy().get(p.stopa)?.zakladna;
        na_ns(p.pts.or(p.dts)?, z).map(|t| t + self.posun_ns)
    }

    /// Paket prúdu s časom filmu a stopou, ktorú pozná prehrávač.
    fn preloz(&mut self, mut p: Paket) -> Paket {
        if let Some(z) = self.k.stopy().get(p.stopa).map(|s| s.zakladna) {
            if self.posun_ns != 0
                && let Some(o) = z_ns(self.posun_ns, z)
            {
                (p.pts, p.dts) = (p.pts.map(|t| t + o), p.dts.map(|t| t + o));
            }
            if let Some(t) = p.pts.and_then(|t| na_ns(t, z)) {
                self.cas_ns = self.cas_ns.max(t);
            }
        }
        if let Some((_, na)) = self.presunuta.filter(|x| x.0 == p.stopa) {
            p.stopa = na;
        }
        p
    }
}

impl Kontajner for Prud {
    fn format(&self) -> FormatKontajnera {
        self.k.format()
    }

    fn stopy(&self) -> &[Stopa] {
        &self.stopy
    }

    fn trvanie_ns(&self) -> Option<i64> {
        self.trvanie_ns
    }

    fn zaciatok_ns(&self) -> Option<i64> {
        // HLS má čas filmu, súbor svoj vlastný
        if self.hls { None } else { self.k.zaciatok_ns() }
    }

    fn dalsi_paket(&mut self) -> VysledokJadra<Option<Paket>> {
        if self.hls && !std::mem::replace(&mut self.zacate, true) && self.zaciatok_prudu() > BLIZKO_NS {
            // server pripravil miesto, kde divák skončil, ale hrať sa má od začiatku
            self.presun_na(0);
        }
        if self.presuva_sa()? {
            return Ok(None);
        }
        self.obnov_adresu();
        if let Some(t) = self.dalsi_titulok() {
            return Ok(Some(t));
        }
        match self.k.dalsi_paket() {
            Ok(Some(p)) => {
                self.adries = 0;
                let ciel = self.po_posune.take();
                if let Some(ciel) = ciel.filter(|c| self.cas_paketu(&p).is_some_and(|t| c - t > DALEKO_NS)) {
                    // prúd ide len po koniec pripravenej časti
                    self.presun_na(ciel);
                    return Ok(None);
                }
                Ok(Some(self.preloz(p)))
            }
            Ok(None) => Ok(None),
            Err(e) => match self.po_posune.take() {
                Some(ciel) => {
                    self.presun_na(ciel);
                    Ok(None)
                }
                None => Err(e),
            },
        }
    }

    fn caka_na_udaje(&self) -> bool {
        self.presun.is_some() || self.k.caka_na_udaje()
    }

    fn posun(&mut self, ciel_ns: i64, sposob: Posun) -> VysledokJadra<i64> {
        self.cas_ns = ciel_ns;
        for x in &mut self.titulky {
            x.dalsi = x.t.hotove().map(|v| v.partition_point(|u| u.1 <= ciel_ns));
        }
        if !self.hls {
            return self.k.posun(ciel_ns, sposob);
        }
        let prvy = !std::mem::replace(&mut self.zacate, true);
        self.relacia.posun(u64::try_from(ciel_ns / MS).unwrap_or(0));
        let od_zaciatku = ciel_ns - self.zaciatok_prudu();
        if self.presun.is_some() || od_zaciatku < -BLIZKO_NS {
            self.presun_na(ciel_ns);
            return Ok(ciel_ns);
        }
        if prvy && od_zaciatku.abs() < BLIZKO_NS {
            return Ok(self.zaciatok_prudu());
        }
        self.po_posune = Some(ciel_ns);
        match self.k.posun((ciel_ns - self.posun_ns).max(self.k.zaciatok_ns().unwrap_or(0)), sposob) {
            Ok(t) => Ok(t + self.posun_ns),
            Err(_) => {
                self.presun_na(ciel_ns);
                Ok(ciel_ns)
            }
        }
    }

    fn znacky(&self) -> Option<&Znacky> {
        self.k.znacky()
    }

    fn kapitoly(&self) -> &[Kapitola] {
        self.k.kapitoly()
    }

    fn polohy_stopy(&self, stopa: usize) -> Option<Vec<PolohaPaketu>> {
        (stopa < self.k.stopy().len()).then(|| self.k.polohy_stopy(stopa))?
    }

    fn paket_na(&mut self, stopa: usize, poloha: &PolohaPaketu) -> VysledokJadra<Option<Paket>> {
        self.k.paket_na(stopa, poloha)
    }
}

impl Drop for Prud {
    fn drop(&mut self) {
        self.spojka.koniec_prudu(self.prud_servera.take());
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn nezmyselny_cas_zo_servera() {
        assert_eq!(z_ms(1_500), 1_500 * MS);
        // so zvyškom osi filmu sa dá ďalej počítať bez pretečenia
        assert!(z_ms(u64::MAX).checked_add(z_ms(u64::MAX)).is_some());
    }
}
