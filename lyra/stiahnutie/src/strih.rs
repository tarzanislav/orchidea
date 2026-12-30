//! **Strih hotového súboru MKV bez prekódovania** (vlastník 30. 12. 2026): orezanie zľava a sprava, prípadne vybratie
//! úsekov uprostred. Obraz, všetky zvuky aj titulky sa režú **tým istým časom**, preto po strihu ostanú pri sebe.
//!
//! - **HEVC sa strihá na snímku presne.** Od začiatku úseku po najbližšiu kľúčovú snímku pred ním sú v súbore snímky,
//!   bez ktorých sa obraz nedá dekódovať; dostanú značku, že sa nemajú ukázať ([`orchidea_hevc::skrytie`]). To isté
//!   platí pre snímky za koncom, na ktoré sa posledné ukázané odkazujú. Na spoji úsekov sa kľúčová snímka označí ako
//!   začiatok pripojeného toku.
//! - **Iný obraz** takú značku nemá: úsek sa začne kľúčovou snímkou pred žiadaným časom a skončí pred prvou snímkou
//!   (v poradí dekódovania), ktorá patrí za koniec. Vybrať úsek uprostred sa pri ňom nedá.
//! - Kde sa naozaj strihlo, je vo výsledku ([`SkutocnyUsek`]).
//! - **Titulok**, ktorý hranicu presahuje, sa skráti; textový, čo sa začal pred úsekom, začne s ním.
//! - Popis stôp, názov, značky a kapitoly ostanú, kapitoly sa posunú. Zdrojový súbor sa nemení.

use crate::citanie;
use crate::kapitoly::{Kapitola, PRESAH, ZACIATOK_RELACIE};
use crate::mkv::{DruhMkv, PopisStopy, VolbyMkv, ZapisovacMkv};
use crate::subory::{HLAVICKA_MKV, stopa_z_mkv};
use orchidea_hevc::skrytie::{Skrytie, premenuj_na_bla};
use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::cas::na_ns;
use orchidea_media::kontajner::{FormatKontajnera, Kontajner, Posun};
use orchidea_media::zdroj::ZdrojBajtov;
use orchidea_media::{Limity, Paket, Stopa};
use std::io::{Seek, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

const MS: i64 = 1_000_000;
/// O koľko skôr sa začne čítať, aby sa našiel titulok, ktorý už beží.
const PRED_TITULOK_NS: i64 = 15_000 * MS;
/// Stopy sú v súbore preložené; po takomto čase za koncom už do úseku nič nepríde.
const DOBEH_NS: i64 = 5_000 * MS;
/// Toľko snímok za sebou patriacich za hranicu znamená, že v poradí dekódovania už žiadna pred ňu nepríde (viac ako
/// 15 ich norma preskupiť nedovolí, ITU-T H.265 §7.4.3.2.1).
const ZA_HRANICOU: u32 = 16;
/// Najväčšie prevzaté značky súboru.
const NAJVIAC_ZNACIEK: u64 = 1 << 20;

/// Čo má zo súboru ostať, v čase prehrávania (ms od začiatku súboru).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Usek {
    pub od_ms: i64,
    pub do_ms: i64,
}

/// Na čom strih je; číta a ruší sa z iného vlákna.
#[derive(Debug, Default)]
pub struct Priebeh {
    pub zrusit: AtomicBool,
    /// hotová časť v tisícinách
    pub promile: AtomicU32,
}

/// Čo treba vedieť pred strihom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Podrobnosti {
    pub nazov: Option<String>,
    pub trvanie_ms: i64,
    /// dĺžka jednej snímky
    pub snimka_us: i64,
    /// strihá sa na snímku presne a dajú sa vybrať aj úseky uprostred
    pub presne: bool,
    /// začiatok a koniec relácie podľa programu staníc (z kapitol, ktoré píše sťahovanie z archívu)
    pub relacia: Option<Usek>,
    /// súbor zapísala ORCHIDEA
    pub nas: bool,
}

/// Ako sa úsek naozaj strihol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkutocnyUsek {
    /// začiatok a koniec v pôvodnom súbore
    pub od_ms: i64,
    pub do_ms: i64,
    /// začiatok v novom súbore
    pub na_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuhrnStrihu {
    pub useky: Vec<SkutocnyUsek>,
    pub trvanie_ms: i64,
    /// zapísané bloky podľa stôp nového súboru
    pub blokov: Vec<u64>,
}

struct Zdrojovy {
    k: Box<dyn Kontajner>,
    stopy: Vec<Stopa>,
    popisy: Vec<PopisStopy>,
    video: usize,
    /// začiatok časovej osi súboru
    os: i64,
    skrytie: Option<Skrytie>,
}

/// Jeden úsek v čase pôvodného súboru (ns).
#[derive(Debug, Clone, Copy)]
struct Hranice {
    /// kľúčová snímka, od ktorej sa číta
    kluc: i64,
    /// prvá ukázaná snímka a koniec poslednej ukázanej
    od: i64,
    po: i64,
    /// posledná potrebná snímka v poradí dekódovania
    posledna: i64,
    /// skryté snímky pred začiatkom
    pred: i64,
}

impl Zdrojovy {
    fn cas(&self, p: &Paket) -> Option<i64> {
        Some(na_ns(p.pts?, self.stopy[p.stopa].zakladna)? - self.os)
    }

    fn trvanie(&self, p: &Paket) -> Option<i64> {
        p.trvanie.and_then(|t| na_ns(t, self.stopy[p.stopa].zakladna))
    }

    /// Ďalšia snímka obrazu: čas, dĺžka a či je kľúčová.
    fn snimka(&mut self) -> Vysledok<Option<(i64, i64, bool)>> {
        while let Some(p) = self.k.dalsi_paket()? {
            if p.stopa == self.video
                && let Some(t) = self.cas(&p)
            {
                let dlzka = self.popisy[self.video].predvolene_trvanie_ns.map(|n| n as i64);
                return Ok(Some((t, dlzka.or(self.trvanie(&p)).unwrap_or(40 * MS), p.klucovy)));
            }
        }
        Ok(None)
    }

    fn posun(&mut self, na: i64) -> Vysledok<()> {
        self.k.posun(na.max(0) + self.os, Posun::KlucovyPred).map(|_| ())
    }

    /// Kde sa úsek naozaj začne a skončí; `None` = nie je v ňom žiadna snímka.
    fn hranice(&mut self, u: &Usek) -> Vysledok<Option<Hranice>> {
        let (od, po) = (u.od_ms * MS, u.do_ms * MS);
        // začiatok: posledná kľúčová snímka pred ním a všetko medzi nimi
        self.posun(od)?;
        let (mut kluc, mut prva, mut pred, mut za) = (None, i64::MAX, 0, 0);
        while let Some((t, dlzka, klucova)) = self.snimka()? {
            // čas uprostred snímky patrí k bližšej hranici
            let patri = t + dlzka / 2 > od;
            if klucova && (!patri || kluc.is_none()) {
                (kluc, prva, pred) = (Some(t), i64::MAX, 0);
            }
            let Some(k) = kluc else { continue };
            if patri {
                prva = prva.min(t.max(k));
            } else if t >= k {
                pred += 1;
            }
            za = if patri { za + 1 } else { 0 };
            if za >= ZA_HRANICOU {
                break;
            }
        }
        let Some(kluc) = kluc.filter(|_| prva < i64::MAX) else { return Ok(None) };
        let presne = self.skrytie.is_some();
        if !presne {
            (prva, pred) = (kluc, 0);
        }
        // koniec
        self.posun((po - MS).max(kluc))?;
        let (mut koniec, mut dalsia, mut posledna, mut za) = (prva, i64::MAX, kluc, 0);
        while let Some((t, dlzka, _)) = self.snimka()? {
            if t + dlzka / 2 > po {
                if !presne {
                    break;
                }
                dalsia = dalsia.min(t);
                za += 1;
                if za >= ZA_HRANICOU {
                    break;
                }
                continue;
            }
            koniec = koniec.max(t + dlzka);
            (posledna, za) = (t, 0);
        }
        Ok((koniec > prva).then_some(Hranice { kluc, od: prva, po: koniec.min(dalsia), posledna, pred }))
    }
}

fn otvor<Z: ZdrojBajtov + 'static>(zdroj: Z) -> Vysledok<(Zdrojovy, VolbyMkv, bool)> {
    let zdroj = Arc::new(zdroj);
    let mut h = vec![0u8; zdroj.dlzka().min(HLAVICKA_MKV as u64) as usize];
    let n = zdroj.citaj_na(0, &mut h)?;
    h.truncate(n);
    if orchidea_media::rozpoznaj(&h[..n.min(1024)]) != Some(FormatKontajnera::Matroska) {
        return Err(Chyba::Chybajuce("strih: súbor nie je MKV".into()));
    }
    let hlavicka = citanie::hlavicka(&h)?;
    let volby = VolbyMkv {
        nazov: hlavicka.nazov.clone(),
        znacky_ebml: hlavicka.poloha_seek(crate::id::TAGS).map_or(Vec::new(), |p| prvok(zdroj.as_ref(), p)),
        ..VolbyMkv::default()
    };
    let k = orchidea_media::otvor(zdroj, Limity::default())?;
    let stopy = k.stopy().to_vec();
    let mut popisy = Vec::new();
    for (i, s) in stopy.iter().enumerate() {
        // o žiadnu stopu sa strihom nesmie prísť potichu
        let t = hlavicka
            .stopy
            .iter()
            .find(|t| t.cislo == s.cislo && !t.kodovanie)
            .ok_or_else(|| Chyba::Chybajuce(format!("strih: stopu {} sa nedá preniesť", s.cislo)))?;
        popisy.push(stopa_z_mkv(t, i).map_err(Chyba::Chybajuce)?.popis);
    }
    let video = popisy
        .iter()
        .position(|p| p.druh == DruhMkv::Video)
        .ok_or_else(|| Chyba::Chybajuce("strih: súbor nemá obraz".into()))?;
    let os = k.zaciatok_ns().unwrap_or(0);
    let hevc = popisy[video].kodek == "V_MPEGH/ISO/HEVC";
    let skrytie = hevc.then(|| Skrytie::nove(&popisy[video].privatne).ok()).flatten();
    if let Some(s) = &skrytie {
        popisy[video].privatne = s.konfiguracia().to_vec();
    }
    let nas = hlavicka.writing_app.is_some_and(|a| a.starts_with("ORCHIDEA"));
    Ok((Zdrojovy { k, stopy, popisy, video, os, skrytie }, volby, nas))
}

/// Prečíta hlavičku súboru; obsah filmu nie.
pub fn podrobnosti<Z: ZdrojBajtov + 'static>(zdroj: Z) -> Vysledok<Podrobnosti> {
    let (z, volby, nas) = otvor(zdroj)?;
    let trvanie_ms = z.k.trvanie_ns().unwrap_or(0) / MS;
    let kde = |meno: &str| {
        let k = z.k.kapitoly().iter().find(|k| k.nazov.as_deref() == Some(meno))?;
        Some((k.od_ns - z.os) / MS)
    };
    let od_ms = kde(ZACIATOK_RELACIE);
    let relacia = od_ms.map(|od_ms| Usek { od_ms, do_ms: kde(PRESAH).unwrap_or(trvanie_ms) });
    Ok(Podrobnosti {
        nazov: volby.nazov,
        trvanie_ms,
        snimka_us: z.popisy[z.video].predvolene_trvanie_ns.map_or(40_000, |n| n as i64 / 1000),
        presne: z.skrytie.is_some(),
        relacia: relacia.filter(|r| r.do_ms > r.od_ms),
        nas,
    })
}

/// Celý prvok EBML s hlavičkou z polohy `na`; čo sa nedá prečítať, je prázdne.
fn prvok<Z: ZdrojBajtov + ?Sized>(z: &Z, na: u64) -> Vec<u8> {
    let mut h = [0u8; 12];
    if z.citaj_na(na, &mut h).unwrap_or(0) < h.len() || h[4] == 0 {
        return Vec::new();
    }
    // štvorbajtové ID a dĺžka (RFC 8794 §4)
    let sirka = h[4].leading_zeros() as usize + 1;
    let dlzka = h[5..4 + sirka].iter().fold(h[4] as u64 & (0xFF >> sirka), |a, b| a << 8 | *b as u64);
    if dlzka > NAJVIAC_ZNACIEK {
        return Vec::new();
    }
    let mut d = vec![0u8; 4 + sirka + dlzka as usize];
    match z.citaj_na(na, &mut d) {
        Ok(n) if n == d.len() => d,
        _ => Vec::new(),
    }
}

/// Zapíše do `vystup` nový súbor, v ktorom ostanú len `useky` (vzostupne, bez prekrytia).
pub fn strihaj<Z: ZdrojBajtov + 'static, W: Write + Seek>(
    zdroj: Z,
    vystup: W,
    useky: &[Usek],
    priebeh: &Priebeh,
) -> Vysledok<(W, SuhrnStrihu)> {
    if useky.is_empty()
        || useky.iter().any(|u| u.od_ms < 0 || u.do_ms <= u.od_ms)
        || useky.windows(2).any(|u| u[1].od_ms < u[0].do_ms)
    {
        return Err(Chyba::MimoRozsahu("strih: úseky musia ísť za sebou a nesmú byť prázdne".into()));
    }
    let (mut z, volby, _) = otvor(zdroj)?;
    let celkom: i64 = useky.iter().map(|u| (u.do_ms - u.od_ms) * MS).sum();
    if useky.len() > 1 && z.skrytie.is_none() {
        return Err(Chyba::Chybajuce("strih: vybrať úsek uprostred sa dá len pri obraze HEVC".into()));
    }
    let mut zap = ZapisovacMkv::novy(vystup, volby, z.popisy.clone())?;
    let mut blokov = vec![0u64; z.stopy.len()];
    let mut hotove = Vec::new();
    let mut kapitoly: Vec<Kapitola> = Vec::new();
    let mut na = 0i64;
    for u in useky {
        let Some(h) = z.hranice(u)? else { continue };
        // skryté snímky majú v novom súbore po milisekunde; za ten čas ich dekodér stihne spracovať
        let zac = na + h.pred * MS;
        let po = prenes(&mut z, &mut zap, &h, na, &mut blokov, (priebeh, celkom))?;
        for (i, k) in z.k.kapitoly().iter().enumerate() {
            let t = k.od_ns - z.os;
            // kapitola, v ktorej sa súbor začína, patrí na začiatok
            let prva = na == 0 && t < h.od && z.k.kapitoly().get(i + 1).is_none_or(|d| d.od_ns - z.os > h.od);
            if prva || (h.od..h.po).contains(&t) {
                let od_ms = if prva { 0 } else { (zac + t - h.od) / MS };
                kapitoly.push(Kapitola { od_ms, meno: k.nazov.clone().unwrap_or_default() });
            }
        }
        hotove.push(SkutocnyUsek { od_ms: h.od / MS, do_ms: h.po / MS, na_ms: zac / MS });
        na = po;
    }
    if hotove.is_empty() {
        return Err(Chyba::MimoRozsahu("strih: vo vybranom úseku nie je žiadna snímka".into()));
    }
    let jazyk = z.popisy.iter().find_map(|p| p.jazyk.clone()).unwrap_or_else(|| "und".into());
    zap.nastav_kapitoly(kapitoly, &jazyk);
    let trvanie_ms = zap.trvanie_ms();
    Ok((zap.dokonci()?, SuhrnStrihu { useky: hotove, trvanie_ms, blokov }))
}

/// Prenesie úsek do nového súboru od času `na`; vráti, kde v ňom skončil.
fn prenes<W: Write + Seek>(
    z: &mut Zdrojovy,
    zap: &mut ZapisovacMkv<W>,
    h: &Hranice,
    na: i64,
    blokov: &mut [u64],
    (priebeh, celkom): (&Priebeh, i64),
) -> Vysledok<i64> {
    z.posun(h.od.min(h.kluc) - PRED_TITULOK_NS)?;
    let zac = na + h.pred * MS;
    let (mut poradie, mut skrytych_pred) = (0u32, 0);
    let mut koniec = zac + h.po - h.od;
    let mut obraz_hotovy = false;
    while let Some(mut p) = z.k.dalsi_paket()? {
        poradie = poradie.wrapping_add(1);
        if priebeh.zrusit.load(Ordering::Relaxed) {
            return Err(Chyba::Limit("strih zrušený".into()));
        }
        let Some(t) = z.cas(&p).filter(|_| !p.data.is_empty()) else { continue };
        if poradie.is_multiple_of(256) {
            let hotove = (na + (t - h.od).clamp(0, h.po - h.od)) as i128 * 1000 / celkom.max(1) as i128;
            priebeh.promile.store(hotove.min(1000) as u32, Ordering::Relaxed);
        }
        let popis = &z.popisy[p.stopa];
        if popis.druh != DruhMkv::Titulky && t >= h.po + DOBEH_NS {
            break;
        }
        let trvanie = z.trvanie(&p);
        let (cas, trvanie) = match popis.druh {
            DruhMkv::Video => {
                if t < h.kluc || obraz_hotovy {
                    continue;
                }
                obraz_hotovy = t == h.posledna;
                if t == h.kluc && na > 0 {
                    premenuj_na_bla(&popis.privatne, &mut p.data);
                }
                let cas = if t < h.od {
                    skrytych_pred += 1;
                    na + (skrytych_pred - 1) * MS
                } else if t >= h.po {
                    koniec += MS;
                    koniec - MS
                } else {
                    zac + t - h.od
                };
                if !(h.od..h.po).contains(&t) {
                    let s = z.skrytie.as_ref().ok_or_else(|| Chyba::Chybajuce("strih: skrytie".into()))?;
                    p.data = s.skry(&p.data)?;
                }
                (cas, trvanie)
            }
            DruhMkv::Zvuk if (h.od..h.po).contains(&t) => (zac + t - h.od, trvanie),
            DruhMkv::Titulky => {
                let po = trvanie.map_or(t + 1, |d| t + d);
                // obrázkový titulok sa skladá z viacerých častí, do ktorých sa uprostred vstúpiť nedá
                if t >= h.po || po <= h.od || (t < h.od && !popis.kodek.starts_with("S_TEXT")) {
                    continue;
                }
                let od = t.max(h.od);
                (zac + od - h.od, trvanie.map(|_| po.min(h.po) - od))
            }
            DruhMkv::Zvuk => continue,
        };
        let cas = cas + popis.oneskorenie_kodeku_ns.map_or(0, |n| n as i64);
        let klucovy = p.klucovy || popis.druh != DruhMkv::Video;
        zap.zapis_blok(p.stopa, (cas + MS / 2) / MS, trvanie.map(|d| (d + MS / 2) / MS), klucovy, &p.data)?;
        blokov[p.stopa] += 1;
    }
    Ok(koniec)
}
