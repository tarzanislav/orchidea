//! Jadro okna prehliadača a editora fotografií (Pohľad) – nezávislé od systému okien, bez `unsafe`.
//!
//! **Chladný návrh (R208):** jadro nič nerobí samo od seba. Okno mu odovzdá vstup (`vstup`) alebo ho zobudí
//! pracovné vlákno (`spracuj_pozadie`); každá z týchto funkcií vráti, či treba prekresliť. Okno potom zavolá
//! `vykresli` – len vtedy. Bez vstupu a bez dokončenej práce na pozadí sa nepočíta nič (žiadny časovač ani
//! animácia), procesor spí v `GetMessage`.
//!
//! - **Načítanie na pozadí:** jedno pracovné vlákno s frontom (najprv aktuálny obraz, potom susedné, potom
//!   náhľady viditeľnej časti pásu); po každom výsledku zavolá `zobud` (okno si pošle správu).
//! - **Zobrazenie:** pyramída zmenšenín po polovici (priemer v lineárnom svetle), vykreslí sa len okno
//!   obrazovky: pri zmenšení z najbližšej väčšej úrovne bilineárne, pri zväčšení od 2× najbližší bod (ostré
//!   pixely). Priehľadnosť na šachovnici.
//! - **Porovnanie:** obraz A sa označí (`Oznac`), aktuálny je B; režimy delený (posuvná deliaca čiara) a rozdiel
//!   (|A − B| × 8), oba s rovnakým priblížením a posunom; PSNR a SSIM sa vypočítajú na pozadí.

use crate::herbar::{self, Herbar, Zaznam, ZmenaFotky};
use crate::nahlady::{self, Polozka};
use crate::nastavenia::{self, Nastavenia, Volba};
use crate::orezanie::{Orezanie, Pomer, Uchop};
use crate::panel::{self, PrvokMeta};
use crate::panel_uprav::{self, PrvokPanela, SVETLO_NEUTRALNE, Strana, SuhrnSvetla, Svetlo};
use crate::porovnanie;
use crate::upravy::{self, Historia, Uprava};
use crate::zobrazenie_gpu::UpravaBodov;
use orchidea_formaty::jpeg::bezstratovo::{self, Mriezka, Transformacia};
use orchidea_formaty::obraz::{Limity, Obraz, Vzorky};
use orchidea_jadro::paralel;
use orchidea_lupen::{Akcia, Klaves, Obdlznik, Plocha, Pozadie, Prvok, StavPlochy, TlacidloMysi};
use orchidea_pismo::{Farba, Pismo, Platno};
use orchidea_vzhlad::ikony::Ikona;
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{POLE, R_MALE, STITOK, TEXT as TEXT_REZ};
use orchidea_vzhlad::prvky::Druh;
use orchidea_vzhlad::tema::{TEMY, Tema};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};

/// Povel z klávesnice (mapovanie kláves robí okno).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Povel {
    Dalsi,
    Predosly,
    Prvy,
    Posledny,
    Priblizit,
    Oddialit,
    /// Zmestiť do okna.
    Prisposobit,
    /// 1 bod obrazu = 1 bod obrazovky.
    Skutocna,
    /// Označiť aktuálny obraz ako A na porovnanie (opakovane: zrušiť).
    Oznac,
    /// Prepnúť režim: jeden obraz → delený → rozdiel.
    Rezim,
    /// Ukázať / skryť pás náhľadov.
    Pas,
    /// Ukázať / skryť riadok s údajmi.
    Udaje,
    /// Úpravy (história späť / znova, uloženie vedľa pôvodného súboru).
    OtocVpravo,
    OtocVlavo,
    Zrkadlo,
    /// Orezať na zobrazený výrez.
    Orezat,
    /// Režim orezania: pomer strán (znova ten istý = na výšku / na šírku).
    OrezPomer(Pomer),
    /// Režim orezania: vymeniť na šírku / na výšku.
    OrezOtocPomer,
    /// Režim orezania: orezať na výber (Enter).
    OrezPotvrd,
    /// Režim orezania: zrušiť (Esc).
    OrezZrus,
    JasViac,
    JasMenej,
    KontrastViac,
    KontrastMenej,
    GamaViac,
    GamaMenej,
    /// V2: sýtosť × 1,1 / ÷ 1,1 (kláves S, Shift+S)
    SytostViac,
    SytostMenej,
    /// V2: teplota o 0,1 teplejšie / chladnejšie (kláves W, Shift+W – vyváženie bielej)
    TeplotaViac,
    TeplotaMenej,
    /// Kvalitné zmenšenie na polovicu.
    Zmensit,
    Spat,
    Znova,
    Ulozit,
    /// Prezentácia na celú obrazovku (zapnúť / vypnúť).
    Prezentacia,
    /// Prezentácia: pozastaviť / pokračovať v automatickom posune.
    Pauza,
    /// Nápoveda klávesov (zapnúť / vypnúť).
    Napoveda,
    /// Karta nastavení: téma vzhľadu, čas obrázka v prezentácii, kvalita JPEG (zapnúť / vypnúť).
    Nastavenia,
    /// Ukázať / skryť panel nástrojov.
    Panel,
    /// Výber v mriežke katalógu o riadok hore / dole.
    Hore,
    Dole,
    /// Katalóg fotografií (Herbár): otvoriť / zavrieť.
    Katalog,
    /// Pridať otvorený priečinok do katalógu.
    KatalogPridaj,
    /// Obnoviť katalóg (nové a zmenené súbory).
    KatalogObnov,
    /// Otvoriť obrázok dialógom okna.
    Otvorit,
    /// Hodnotenie aktuálnej fotky (0 = bez hodnotenia, 1–5) – zapíše sa do súboru XMP vedľa fotky.
    Hodnotenie(i8),
    /// Pole na nové kľúčové slovo.
    PridajKluc,
    /// Presunúť aktuálnu fotku (a súbory XMP vedľa nej) do koša – najprv karta potvrdenia (kláves Delete).
    DoKosa,
}

/// Tvar kurzora myši, ktorý jadro žiada od okna ([`Prehliadac::kurzor`]) – pri orezaní ukazuje, čo ťahanie urobí.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kurzor {
    /// bežná šípka
    #[default]
    Sipka,
    /// posun celého výberu
    Posun,
    /// nový výber ťahaním (mimo výberu na obraze)
    Kriz,
    /// ľavý alebo pravý okraj – vodorovne
    VodorovneZmena,
    /// horný alebo dolný okraj – zvisle
    ZvisleZmena,
    /// ľavý horný alebo pravý dolný roh
    ZmenaSzJv,
    /// pravý horný alebo ľavý dolný roh
    ZmenaSvJz,
}

impl Kurzor {
    /// Kurzor pre časť výberu orezania pod myšou.
    fn pre_uchop(u: Option<crate::orezanie::Uchop>) -> Kurzor {
        use crate::orezanie::Uchop as U;
        match u {
            None | Some(U::Novy) => Kurzor::Kriz,
            Some(U::Stred) => Kurzor::Posun,
            Some(U::Lavy | U::Pravy) => Kurzor::VodorovneZmena,
            Some(U::Horny | U::Dolny) => Kurzor::ZvisleZmena,
            Some(U::LavyHorny | U::PravyDolny) => Kurzor::ZmenaSzJv,
            Some(U::PravyHorny | U::LavyDolny) => Kurzor::ZmenaSvJz,
        }
    }
}

/// Žiadosť jadra na okno – systémový dialóg (jadro ho nevie ukázať samo).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZiadostOkna {
    /// Dialóg „Otvoriť“ – vybraný súbor sa pošle ako `Vstup::Otvor` (otvorí sa celý jeho priečinok).
    OtvorSubor { priecinok: Option<PathBuf> },
    /// Výber priečinka do katalógu – vybraný priečinok sa pošle ako `Vstup::Otvor` (v katalógu sa pridá).
    VyberPriecinok { priecinok: Option<PathBuf> },
}

/// Vstup od okna.
#[derive(Debug, Clone, PartialEq)]
pub enum Vstup {
    Povel(Povel),
    /// Nová veľkosť plochy okna v **pixeloch** (fyzických bodoch obrazovky). Ostatné súradnice vstupov sú
    /// v bodoch rozhrania (pixely / [`Vstup::Mierka`]).
    Velkost {
        sirka: usize,
        vyska: usize,
    },
    /// Koliesko: kladné = priblížiť, okolo bodu (x, y).
    Koliesko {
        krokov: f32,
        x: f32,
        y: f32,
    },
    /// Ťahanie ľavým tlačidlom (posun o dx, dy bodov).
    Tahaj {
        dx: f32,
        dy: f32,
    },
    /// Kliknutie ľavým tlačidlom.
    Klik {
        x: f32,
        y: f32,
    },
    /// Pohyb myši (v delenom režime posúva deliacu čiaru, ak je stlačené pravé tlačidlo).
    Delic {
        x: f32,
    },
    /// Posun priblíženého obrazu ťahaním pravým (`pravym`) alebo stredným tlačidlom. Ťahanie ľavým tlačidlom
    /// po obraze kreslí výber na orezanie (pri porovnaní a v prezentácii posúva).
    Posun {
        dx: f32,
        dy: f32,
        pravym: bool,
    },
    /// Otvoriť súbor alebo priečinok.
    Otvor(PathBuf),
    /// Časovač prezentácie (okno ho pošle len počas prezentácie).
    Tik,
    /// Napísaný znak (len keď `pise()` – pole hľadania katalógu); `\u{8}` zmaže, `\r` otvorí vybranú fotku.
    Znak(char),
    /// Pohyb myši bez stlačeného tlačidla (zvýraznenie tlačidla panela; prekreslí sa len pri zmene).
    Mys {
        x: f32,
        y: f32,
    },
    /// Pustenie ľavého tlačidla v bode (x, y). Ťahanie (posuvník, výber orezania) skončí hneď – nie až pri ďalšom
    /// pohybe myši; jadro ho spracuje ako pohyb bez tlačidla v tom bode.
    Pusti {
        x: f32,
        y: f32,
    },
    /// Mierka prostredia (HiDPI): pixelov na bod rozhrania – 1 = 100 %, 1,5 = 150 %, 2 = 200 %. Ovládacie prvky
    /// sa kreslia v tejto mierke ostro, fotka vo fyzických pixeloch (priblíženie 100 % = 1 bod fotky na 1 pixel).
    Mierka(f32),
}

/// Režim zobrazenia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rezim {
    Jeden,
    Deleny,
    Rozdiel,
}

/// Obraz pripravený na zobrazenie: pyramída RGBA 8 b (úroveň 0 = plné rozlíšenie).
#[derive(Debug)]
pub struct Snimka {
    pub sirka: usize,
    pub vyska: usize,
    /// pyramída po polovici; úrovne zdieľané (živý náhľad úpravy mení len hrubšie úrovne)
    urovne: Vec<Arc<Uroven>>,
    /// Pôvodný obraz na zobrazenie (8 b sRGB, natočený) – na porovnanie a úpravy ([`Snimka::obraz`]).
    obraz: Arc<ObrazSnimky>,
    /// Krátky popis (rozmery, hĺbka, formát).
    pub popis: String,
}

/// Úroveň pyramídy: šírka, výška, body RGBA.
type Uroven = (usize, usize, Vec<[u8; 4]>);

/// Obraz na zobrazenie bez druhej kópie bodov: body sú už v úrovni 0 pyramídy (RGBA), obraz sa z nej poskladá až pri
/// prvej potrebe (porovnanie, úpravy) – bit po bite ten istý. Fotka 12 Mpx v pamäti o 36 MB menej (susedné fotky
/// v pamäti prehliadača ho nikdy nepotrebujú).
#[derive(Debug)]
struct ObrazSnimky {
    /// obraz bez bodov (rozmery, model, metadáta) – alebo celý, keď sa z RGBA nedá poskladať presne
    sablona: Obraz,
    /// pôvodná úroveň 0 (aj keď živý náhľad úrovne v snímke nahradí)
    uroven0: Arc<Uroven>,
    plny: std::sync::OnceLock<Arc<Obraz>>,
}

impl ObrazSnimky {
    /// Z obrazu na zobrazenie a jeho úrovne 0 (z [`rgba`]): 8 b sivý, sivý s alfou, RGB, RGB s alfou sa dajú poskladať
    /// späť presne, iné tvary sa nechajú celé.
    fn novy(o: Obraz, uroven0: Arc<Uroven>) -> ObrazSnimky {
        let presne = matches!(o.vzorky, Vzorky::U8(_))
            && uroven0.2.len() == o.sirka * o.vyska
            && matches!((o.kanaly(), o.alfa), (1, false) | (2, true) | (3, false) | (4, true));
        let plny = std::sync::OnceLock::new();
        if !presne {
            let _ = plny.set(Arc::new(o.clone()));
            return ObrazSnimky { sablona: o, uroven0, plny };
        }
        let mut sablona = o;
        sablona.vzorky = Vzorky::U8(Vec::new());
        ObrazSnimky { sablona, uroven0, plny }
    }

    fn obraz(&self) -> Arc<Obraz> {
        self.plny
            .get_or_init(|| {
                let d = &self.uroven0.2;
                let v: Vec<u8> = match self.sablona.kanaly() {
                    1 => d.iter().map(|p| p[0]).collect(),
                    2 => d.iter().flat_map(|p| [p[0], p[3]]).collect(),
                    3 => d.iter().flat_map(|p| [p[0], p[1], p[2]]).collect(),
                    _ => d.iter().flat_map(|p| *p).collect(),
                };
                let mut o = self.sablona.clone();
                o.vzorky = Vzorky::U8(v);
                Arc::new(o)
            })
            .clone()
    }
}

/// Stĺpce obrazovky na úrovni pyramídy: úroveň, ostré body (od 2×), pre každý stĺpec (xa, xb, váha).
struct Stlpce {
    uroven: usize,
    ostre: bool,
    x: Vec<(usize, usize, f32)>,
}

fn rgba(o: &Obraz) -> Vec<[u8; 4]> {
    let Vzorky::U8(d) = &o.vzorky else { return Vec::new() };
    let k = o.kanaly();
    let alfa = o.alfa;
    let bod = move |p: &[u8]| match (k, alfa) {
        (1, _) => [p[0], p[0], p[0], 255],
        (2, true) => [p[0], p[0], p[0], p[1]],
        (3, _) => [p[0], p[1], p[2], 255],
        _ => [p[0], p[1], p[2], if alfa { p[3] } else { 255 }],
    };
    // po kusoch vo vláknach; bežné RGB vlastným cyklom so známou dĺžkou bodu
    const KUS: usize = 1 << 16;
    let mut v = vec![[0u8; 4]; d.len() / k.max(1)];
    paralel::pre_kusy(&mut v, KUS, |i, kus| {
        let zdroj = &d[i * KUS * k..];
        if k == 3 {
            for (o, p) in kus.iter_mut().zip(zdroj.as_chunks::<3>().0) {
                *o = [p[0], p[1], p[2], 255];
            }
        } else {
            for (o, p) in kus.iter_mut().zip(zdroj.chunks_exact(k)) {
                *o = bod(p);
            }
        }
    });
    v
}

/// Tabuľky sRGB ↔ lineárne (pre polovičné zmenšenie pyramídy).
fn tabulky() -> &'static (Vec<f32>, Vec<u8>) {
    static T: std::sync::OnceLock<(Vec<f32>, Vec<u8>)> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let s = orchidea_farba::Prenos::Srgb;
        let dek = (0..256).map(|i| s.do_linearneho(i as f64 / 255.0) as f32).collect();
        let kod = (0..4096).map(|i| (s.z_linearneho(i as f64 / 4095.0) * 255.0).round() as u8).collect();
        (dek, kod)
    })
}

/// Body úrovne pyramídy so živou úpravou (V2): Svetlo tabuľkou, sýtosť `upravy::sytost_bodu`, teplota maticou
/// v lineárnom sRGB (krivka sRGB tabuľkami). To isté robí kernel zobrazenia na GPU so štyrmi bodmi pred miešaním.
fn upravene_body(d: &[[u8; 4]], u: &UpravaBodov) -> Vec<[u8; 4]> {
    // po kúskoch na jadrách (bod nezávisí od susedov – výsledok je ten istý)
    fn po_bodoch(d: &[[u8; 4]], f: impl Fn([u8; 4]) -> [u8; 4] + Sync) -> Vec<[u8; 4]> {
        const KUS: usize = 1 << 14;
        let mut von = vec![[0u8; 4]; d.len()];
        paralel::pre_kusy(&mut von, KUS, |i, kus| {
            for (o, &p) in kus.iter_mut().zip(&d[i * KUS..]) {
                *o = f(p);
            }
        });
        von
    }
    match u {
        UpravaBodov::Ziadna => d.to_vec(),
        UpravaBodov::Tabulka(t) => {
            po_bodoch(d, |p| [t[p[0] as usize], t[p[1] as usize], t[p[2] as usize], p[3]])
        }
        UpravaBodov::Sytost(s) => {
            let t = upravy::jedna_255();
            po_bodoch(d, |p| {
                let c = upravy::sytost_bodu(t[p[0] as usize], t[p[1] as usize], t[p[2] as usize], *s);
                let b = |v: f32| upravy::zaokruhli_nezaporne(v.clamp(0.0, 1.0) * 255.0) as u8;
                [b(c[0]), b(c[1]), b(c[2]), p[3]]
            })
        }
        UpravaBodov::Matica(m) => {
            let (lin, kod) = upravy::tabulky_nahladu_matice();
            po_bodoch(d, |p| {
                let c = [lin[p[0] as usize], lin[p[1] as usize], lin[p[2] as usize]];
                let b = |r: [f32; 3]| {
                    let v = r[0] * c[0] + r[1] * c[1] + r[2] * c[2];
                    kod[upravy::zaokruhli_nezaporne(v.clamp(0.0, 1.0) * 4095.0) as usize]
                };
                [b(m[0]), b(m[1]), b(m[2]), p[3]]
            })
        }
    }
}

fn polovica(w: usize, h: usize, d: &[[u8; 4]]) -> (usize, usize, Vec<[u8; 4]>) {
    let (nw, nh) = (w.div_ceil(2), h.div_ceil(2));
    let (dek, kod) = tabulky();
    // pevné dĺžky tabuliek – index bajtom (a orezaný kód) netreba pri každom bode kontrolovať
    let dek: &[f32; 256] = dek.as_slice().try_into().expect("256 hodnôt");
    let kod: &[u8; 4096] = kod.as_slice().try_into().expect("4096 kódov");
    // krytie a / 255 tabuľkou (to isté delenie raz pre každú hodnotu)
    static KRYTIE: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
    let krytie = KRYTIE.get_or_init(|| std::array::from_fn(|a| a as f32 / 255.0));
    // `zaokruhli_nezaporne` z hodnoty 0–4095 dá najviac 4095 – `min` len ukáže prekladaču, že index je v tabuľke
    let zakoduj = |l: f32| kod[(upravy::zaokruhli_nezaporne(l.clamp(0.0, 1.0) * 4095.0) as usize).min(4095)];
    // nepriehľadné (bežná fotka): a = 1 presne, s · 1 = s – to isté ako všeobecný výpočet
    let nepriehladne = |p: [u8; 4], q: [u8; 4], r: [u8; 4], t: [u8; 4]| -> [u8; 4] {
        let mut o = [0, 0, 0, 255];
        for c in 0..3 {
            let s = ((dek[p[c] as usize] + dek[q[c] as usize]) + dek[r[c] as usize]) + dek[t[c] as usize];
            o[c] = zakoduj(s / 4.0);
        }
        o
    };
    // všeobecne: krytie, body mimo obrazu na okraji sa vynechajú
    let vseobecne = |x: usize, y: usize| -> [u8; 4] {
        let (x0, y0) = (2 * x, 2 * y);
        let body = [(x0, y0), (x0 + 1, y0), (x0, y0 + 1), (x0 + 1, y0 + 1)];
        let mut s = [0f32; 4];
        let mut n = 0.0;
        for (bx, by) in body {
            if bx < w && by < h {
                let p = d[by * w + bx];
                let a = krytie[p[3] as usize];
                for c in 0..3 {
                    s[c] += dek[p[c] as usize] * a;
                }
                s[3] += a;
                n += 1.0;
            }
        }
        let a = s[3] / n;
        let mut o = [0u8; 4];
        for c in 0..3 {
            let l = if s[3] > 0.0 { s[c] / s[3] } else { 0.0 };
            o[c] = zakoduj(l);
        }
        o[3] = upravy::zaokruhli_nezaporne(a * 255.0) as u8;
        o
    };
    let mut v = vec![[0u8; 4]; nw * nh];
    paralel::pre_kusy(&mut v, nw, |y, riadok| {
        let y0 = 2 * y;
        let mut hotovo = 0;
        if y0 + 1 < h {
            // dvojice bodov z dvoch riadkov zdroja bez výpočtu indexov; posledný stĺpec nepárnej šírky všeobecne
            let (horny, dolny) =
                (d[y0 * w..y0 * w + w].as_chunks::<2>().0, d[(y0 + 1) * w..(y0 + 2) * w].as_chunks::<2>().0);
            for (x, ((o, &[p, q]), &[r, t])) in riadok.iter_mut().zip(horny).zip(dolny).enumerate() {
                *o =
                    if p[3] & q[3] & r[3] & t[3] == 255 { nepriehladne(p, q, r, t) } else { vseobecne(x, y) };
            }
            hotovo = horny.len();
        }
        for (x, o) in riadok.iter_mut().enumerate().skip(hotovo) {
            *o = vseobecne(x, y);
        }
    });
    (nw, nh, v)
}

impl Snimka {
    /// Pripraví obraz na zobrazenie (prevod do sRGB, natočenie, pyramída).
    pub fn z_obrazu(o: Obraz, popis: String) -> orchidea_jadro::Vysledok<Snimka> {
        let o = nahlady::na_zobrazenie(o)?;
        let (w, h) = (o.sirka, o.vyska);
        let mut urovne = vec![(w, h, rgba(&o))];
        while urovne.last().is_some_and(|u| u.0 > 1 || u.1 > 1) && urovne.len() < 16 {
            let (uw, uh, d) = urovne.last().unwrap();
            let p = polovica(*uw, *uh, d);
            urovne.push(p);
        }
        let urovne: Vec<Arc<Uroven>> = urovne.into_iter().map(Arc::new).collect();
        let obraz = Arc::new(ObrazSnimky::novy(o, urovne[0].clone()));
        Ok(Snimka { sirka: w, vyska: h, urovne, obraz, popis })
    }

    /// Obraz na zobrazenie (8 b sRGB, natočený) – poskladá sa z úrovne 0 pri prvej potrebe, potom sa drží.
    pub fn obraz(&self) -> Arc<Obraz> {
        self.obraz.obraz()
    }

    /// Úroveň pyramídy, z ktorej kreslí [`Self::bod`] pri mierke `z`.
    fn uroven(&self, z: f32) -> usize {
        if z >= 2.0 {
            return 0;
        }
        let mut l = 0;
        while l + 1 < self.urovne.len() && z * (1 << (l + 1)) as f32 <= 1.0 {
            l += 1;
        }
        l
    }

    /// V2 – živý náhľad ťahaného posuvníka (Svetlo, sýtosť, teplota): body upravené len na úrovniach pyramídy,
    /// z ktorých sa pri mierke `z` kreslí (od [`Self::uroven`] po najhrubšiu); jemnejšie úrovne a pôvodný obraz sa
    /// zdieľajú. Plný výpočet príde po pustení posuvníka. S GPU sa nepočíta – úpravu urobí kernel zobrazenia.
    fn s_upravou(&self, z: f32, u: &UpravaBodov) -> Snimka {
        let l = self.uroven(z);
        let urovne = self
            .urovne
            .iter()
            .enumerate()
            .map(|(k, ur)| {
                if k < l {
                    return ur.clone();
                }
                let (w, h, d) = &**ur;
                Arc::new((*w, *h, upravene_body(d, u)))
            })
            .collect();
        Snimka {
            sirka: self.sirka,
            vyska: self.vyska,
            urovne,
            obraz: self.obraz.clone(),
            popis: self.popis.clone(),
        }
    }

    /// Stĺpce obrazovky pre [`Self::bod_stlpca`]: súradnice `ix` (plné rozlíšenie) → stĺpce úrovne pyramídy
    /// a váhy – spočítané raz za snímku, nie pre každý bod (chladný systém).
    fn stlpce(&self, ix: &[f32], z: f32) -> Stlpce {
        if z >= 2.0 {
            return Stlpce {
                uroven: 0,
                ostre: true,
                x: ix.iter().map(|&x| (x.floor() as usize, 0, 0.0)).collect(),
            };
        }
        let l = self.uroven(z);
        let k = (1 << l) as f32;
        let uw = self.urovne[l].0;
        let cl = |v: f32, m: usize| (v.max(0.0) as usize).min(m - 1);
        let x = ix
            .iter()
            .map(|&x| {
                let fx = x / k - 0.5;
                let x0 = fx.floor();
                (cl(x0, uw), cl(x0 + 1.0, uw), fx - x0)
            })
            .collect();
        Stlpce { uroven: l, ostre: false, x }
    }

    /// Riadok úrovne pyramídy a váha pre súradnicu `y` (plné rozlíšenie).
    fn riadok_stlpcov(&self, s: &Stlpce, y: f32) -> (usize, usize, f32) {
        if s.ostre {
            return (y.floor() as usize, 0, 0.0);
        }
        let k = (1 << s.uroven) as f32;
        let uh = self.urovne[s.uroven].1;
        let fy = y / k - 0.5;
        let y0 = fy.floor();
        let cl = |v: f32, m: usize| (v.max(0.0) as usize).min(m - 1);
        (cl(y0, uh), cl(y0 + 1.0, uh), fy - y0)
    }

    /// To isté ako [`Self::bod`] pre bod v obraze (stĺpec `x` zo [`Self::stlpce`], riadok
    /// z [`Self::riadok_stlpcov`]) – bod po bode rovnaké, len bez opakovaného výpočtu súradníc.
    #[cfg(test)]
    fn bod_stlpca(&self, s: &Stlpce, x: usize, (ya, yb, ty): (usize, usize, f32)) -> [u8; 4] {
        let (xa, xb, tx) = s.x[x];
        if s.ostre {
            return self.urovne[0].2[ya * self.sirka + xa];
        }
        let (uw, _, d) = &*self.urovne[s.uroven];
        let (p, q, r, t) = (d[ya * uw + xa], d[ya * uw + xb], d[yb * uw + xa], d[yb * uw + xb]);
        let mut o = [0u8; 4];
        for c in 0..4 {
            let hore = p[c] as f32 * (1.0 - tx) + q[c] as f32 * tx;
            let dole = r[c] as f32 * (1.0 - tx) + t[c] as f32 * tx;
            o[c] = (hore * (1.0 - ty) + dole * ty).round() as u8;
        }
        o
    }

    /// Riadok plochy fotky na procesore: pre každý stĺpec obrazovky bod ako [`Self::bod_stlpca`] na šachovnici
    /// ([`na_pozadi`]) – bod po bode to isté, len riadky úrovne sa vyberú raz, `1 − t` raz a zaokrúhlenie bez
    /// `roundf` (hodnota je nezáporná). Body mimo obrazu (`ixs` mimo 0 … šírka) sa nemenia. `y` = riadok obrazovky
    /// (šachovnica), `m` = mierka prostredia.
    #[allow(clippy::too_many_arguments)]
    fn kresli_riadok(
        &self,
        s: &Stlpce,
        (ya, yb, ty): (usize, usize, f32),
        ixs: &[f32],
        y: usize,
        m: f32,
        riadok: &mut [Farba],
    ) {
        let bw = self.sirka as f32;
        if s.ostre {
            let d = &self.urovne[0].2[ya * self.sirka..(ya + 1) * self.sirka];
            for ((x, o), &ix) in riadok.iter_mut().enumerate().zip(ixs) {
                if ix >= 0.0 && ix < bw {
                    *o = na_pozadi(d[s.x[x].0], x, y, m);
                }
            }
            return;
        }
        let (uw, _, d) = &*self.urovne[s.uroven];
        let (ra, rb) = (&d[ya * uw..(ya + 1) * uw], &d[yb * uw..(yb + 1) * uw]);
        let uy = 1.0 - ty;
        for (((x, o), &ix), &(xa, xb, tx)) in riadok.iter_mut().enumerate().zip(ixs).zip(&s.x) {
            if ix < 0.0 || ix >= bw {
                continue;
            }
            let (p, q, r, t) = (ra[xa], ra[xb], rb[xa], rb[xb]);
            let ux = 1.0 - tx;
            let mut b = [0u8; 4];
            for c in 0..4 {
                let hore = p[c] as f32 * ux + q[c] as f32 * tx;
                let dole = r[c] as f32 * ux + t[c] as f32 * tx;
                b[c] = upravy::zaokruhli_nezaporne(hore * uy + dole * ty) as u8;
            }
            *o = na_pozadi(b, x, y, m);
        }
    }

    /// V3 krok 3: tabuľky zobrazenia pre kernel na GPU – pre každý stĺpec a riadok obrazovky susedné body úrovne
    /// pyramídy a váha (ako [`Self::stlpce`] a [`Self::riadok_stlpcov`]; ostré body od 2× ako váha 0), bod mimo
    /// obrazu `u32::MAX`. Súradnice `ix`, `iy` v plnom rozlíšení.
    pub fn tabulky_zobrazenia(&self, ixs: &[f32], iys: &[f32], z: f32) -> crate::zobrazenie_gpu::Tabulky {
        let s = self.stlpce(ixs, z);
        let (bw, bh) = (self.sirka as f32, self.vyska as f32);
        let mut t = crate::zobrazenie_gpu::Tabulky {
            uroven: s.uroven,
            sirka_urovne: if s.ostre { self.sirka } else { self.urovne[s.uroven].0 },
            ..Default::default()
        };
        for (x, &ix) in ixs.iter().enumerate() {
            let (a, b, w) = s.x[x];
            let mimo = ix < 0.0 || ix >= bw;
            let (a, b, w) = if s.ostre { (a, a, 0.0) } else { (a, b, w) };
            t.stlpce.push(if mimo { (u32::MAX, 0, 0.0) } else { (a as u32, b as u32, w) });
        }
        for &iy in iys {
            let mimo = iy < 0.0 || iy >= bh;
            let (a, b, w) = self.riadok_stlpcov(&s, iy);
            let (a, b, w) = if s.ostre { (a, a, 0.0) } else { (a, b, w) };
            t.riadky.push(if mimo { (u32::MAX, 0, 0.0) } else { (a as u32, b as u32, w) });
        }
        t
    }

    /// Body úrovne pyramídy `l` (RGBA).
    pub fn body_urovne(&self, l: usize) -> &[[u8; 4]] {
        &self.urovne[l].2
    }

    /// Farba bodu v súradniciach plného rozlíšenia pri mierke `z` (bodov obrazovky na bod obrazu).
    fn bod(&self, x: f32, y: f32, z: f32) -> [u8; 4] {
        if z >= 2.0 {
            let (xi, yi) = (x.floor() as isize, y.floor() as isize);
            if xi < 0 || yi < 0 || xi >= self.sirka as isize || yi >= self.vyska as isize {
                return [0; 4];
            }
            return self.urovne[0].2[yi as usize * self.sirka + xi as usize];
        }
        // úroveň, ktorá je ešte aspoň taká jemná ako obrazovka
        let l = self.uroven(z);
        let k = (1 << l) as f32;
        let (uw, uh, d) = &*self.urovne[l];
        let (fx, fy) = (x / k - 0.5, y / k - 0.5);
        if x < 0.0 || y < 0.0 || x >= self.sirka as f32 || y >= self.vyska as f32 {
            return [0; 4];
        }
        let (x0, y0) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - x0, fy - y0);
        let cl = |v: f32, m: usize| (v.max(0.0) as usize).min(m - 1);
        let (xa, xb, ya, yb) = (cl(x0, *uw), cl(x0 + 1.0, *uw), cl(y0, *uh), cl(y0 + 1.0, *uh));
        let (p, q, r, s) = (d[ya * uw + xa], d[ya * uw + xb], d[yb * uw + xa], d[yb * uw + xb]);
        let mut o = [0u8; 4];
        for c in 0..4 {
            let hore = p[c] as f32 * (1.0 - tx) + q[c] as f32 * tx;
            let dole = r[c] as f32 * (1.0 - tx) + s[c] as f32 * tx;
            o[c] = (hore * (1.0 - ty) + dole * ty).round() as u8;
        }
        o
    }
}

// ---------------------------------------------------------------- práca na pozadí

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Ziadost {
    Snimka(usize),
    Nahlad(usize),
    Porovnanie(usize, usize),
    /// Náhľad úprav (obraz, generácia úprav).
    Uprav(usize, u64),
    /// Uloženie úprav (obraz, generácia úprav, kvalita JPEG).
    Uloz(usize, u64, u8),
    /// Práca s katalógom fotografií.
    Katalog(UlohaKatalogu),
    /// Hodnotenie a kľúčové slová fotky (fotka + súbory XMP vedľa nej).
    Meta(PathBuf),
    /// Zápis do súboru XMP vedľa fotky.
    ZapisXmp(PathBuf, ZmenaFotky),
}

/// Práca s katalógom na pozadí (súbor katalógu, ...).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum UlohaKatalogu {
    Nacitaj(PathBuf),
    Pridaj(PathBuf, PathBuf),
    Obnov(PathBuf),
}

enum Hotove {
    /// Výsledky nesú cestu – po zmene zoznamu sa staré výsledky zahodia.
    Snimka(usize, PathBuf, Result<Arc<Snimka>, String>),
    Nahlad(usize, PathBuf, Option<Arc<Snimka>>),
    Katalog(UlohaKatalogu, Result<(Herbar, Option<String>), String>),
    Meta(PathBuf, Result<Zaznam, String>),
    Zapisane(PathBuf, ZmenaFotky, Result<Zaznam, String>),
    Porovnanie(usize, usize, Result<porovnanie::Miery, String>),
    Upravena(usize, u64, Result<Arc<Snimka>, String>),
    Ulozene(usize, u64, Result<upravy::Ulozene, String>),
}

/// Front práce pracovného vlákna (nové žiadosti nahradia staré – bez zbytočnej práce).
struct Front {
    ziadosti: Mutex<(VecDeque<Ziadost>, bool)>,
    signal: Condvar,
}

/// Rozmery pásu náhľadov.
const PAS: usize = 96;
/// Riadok hľadania a dlaždice mriežky katalógu.
const HLADANIE: usize = 40;
const DLAZDICA_W: usize = 112;
const DLAZDICA_H: usize = 122;
const NAHLAD: usize = 80;
/// Šírka ovládania priblíženia.
const SIRKA_PRIBLIZENIA: f32 = 236.0;

/// Stav prehliadača.
pub struct Prehliadac {
    polozky: Vec<Polozka>,
    aktualny: usize,
    /// Rozmer okna v bodoch rozhrania (pixely / `mierka_ui`, nadol) – rozloženie a súradnice vstupov.
    sirka: usize,
    vyska: usize,
    /// Rozmer okna v pixeloch (plátno, fotka).
    px: (usize, usize),
    /// Mierka prostredia – pixelov na bod rozhrania (HiDPI).
    mierka_ui: f32,
    /// Priblíženie (bodov obrazovky na bod obrazu); `None` = zmestiť do okna.
    priblizenie: Option<f32>,
    /// Posun stredu obrazu od stredu plochy (v bodoch obrazovky).
    posun: (f32, f32),
    rezim: Rezim,
    oznaceny: Option<usize>,
    delic: f32,
    pas: bool,
    udaje: bool,
    snimky: HashMap<usize, Result<Arc<Snimka>, String>>,
    nahlady: HashMap<usize, Option<Arc<Snimka>>>,
    miery: Option<(usize, usize, Result<porovnanie::Miery, String>)>,
    front: Arc<Front>,
    vysledky: Receiver<Hotove>,
    cakajuce: std::collections::HashSet<Ziadost>,
    /// Nastavenia (téma, prezentácia, kvalita JPEG) a súbor, kam sa zapamätajú.
    nastavenia: Nastavenia,
    subor_nastaveni: Option<PathBuf>,
    /// Otvorená karta nastavení: riadok so zameraním a či sa ovláda klávesnicou (rámik zamerania).
    /// otvorená karta nastavení so stavom Lupeňa (pod myšou, zameranie)
    karta_nastaveni: Option<StavPlochy<Volba>>,
    /// Karta potvrdenia presunu do koša: (zameranie na Presunúť – predvolene Zrušiť, tlačidlo pod myšou).
    karta_kosa: Option<(bool, Option<bool>)>,
    /// Kôš na skúšky (inak kôš systému).
    #[cfg(all(unix, not(target_os = "android")))]
    kos_priecinok: Option<PathBuf>,
    chyba_nastaveni: Option<String>,
    pismo: Pismo,
    /// Počet vykreslení (na meranie chladu).
    pub vykresleni: u64,
    priecinok: Option<PathBuf>,
    zmena: bool,
    /// Cesty zdieľané s pracovným vláknom.
    zoznam_ciest: Arc<Mutex<Vec<PathBuf>>>,
    /// História úprav každého obrazu.
    historie: HashMap<usize, Historia>,
    /// Upravené zobrazenie (obraz → generácia, snímka).
    upravene: HashMap<usize, (u64, Arc<Snimka>)>,
    /// Kroky úprav podľa generácie (zdieľané s pracovným vláknom).
    ulohy: Arc<Mutex<HashMap<u64, Vec<Uprava>>>>,
    generacia: u64,
    posledna_uprava: HashMap<usize, u64>,
    /// Krátka správa v riadku s údajmi (uloženie, chyba úpravy).
    sprava: Option<String>,
    /// Prezentácia: (interval v ms, pozastavená).
    prezentacia: Option<(u32, bool)>,
    panel: bool,
    napoveda: bool,
    /// Tlačidlo panela pod kurzorom.
    pod_mysou: Option<&'static str>,
    /// Kliknutie začalo na paneli – ťahanie neposúva obraz.
    klik_v_paneli: bool,
    /// Režim orezania výberom (tlačidlo Orezať, X).
    orezanie: Option<Orezanie>,
    /// Poloha kurzora pri ťahaní výberu (body okna).
    orez_kurzor: (f32, f32),
    /// kurzor pri orezaní podľa poslednej polohy myši (mimo orezania vždy šípka)
    kurzor_orezania: Kurzor,
    /// Ľavé tlačidlo stlačené na obraze: odtiaľ sa ťahaním nakreslí nový výber (body okna).
    vyber_od: Option<(f32, f32)>,
    /// Súbor katalógu fotografií (Herbár).
    katalog_subor: Option<PathBuf>,
    herbar: Option<Herbar>,
    /// Zobrazená mriežka katalógu s hľadaním.
    katalog: bool,
    dotaz: String,
    /// Čísla záznamov katalógu pre položky (keď zoznam pochádza z katalógu).
    zaznamy_vysledkov: Vec<usize>,
    prvy_riadok: usize,
    /// Zoznam priečinka pred otvorením katalógu (položky, aktuálny, priečinok).
    predosle: Option<(Vec<Polozka>, usize, Option<PathBuf>)>,
    katalog_sprava: Option<String>,
    /// Okno vie ukázať systémové dialógy.
    dialogy: bool,
    /// Hodnotenie a kľúčové slová fotiek (fotka + súbory XMP vedľa nej), podľa cesty.
    meta: HashMap<PathBuf, Zaznam>,
    /// Chyba posledného zápisu do súboru XMP.
    chyba_xmp: Option<String>,
    /// Píše sa nové kľúčové slovo.
    kluc_vstup: Option<String>,
    /// V3: stav Lupeňa v riadku hodnotenia (pod myšou, zameranie poľa slova)
    stav_meta: StavPlochy<PrvokMeta>,
    /// Katalóg v pamäti sa zmenil (uloží sa pri zatvorení katalógu alebo okna).
    katalog_zmeneny: bool,
    ziadost_okna: Option<ZiadostOkna>,
    /// Prvok pravého panela úprav pod kurzorom.
    pod_mysou_uprav: Option<PrvokPanela>,
    /// V3: stav prvkov pravého panela na Lupeni (pod myšou, ťahanie) – plocha sa skladá zo stavu prehliadača pri
    /// vstupe aj kreslení ([`Prehliadac::plocha_panela`])
    stav_panela: StavPlochy<PrvokPanela>,
    /// poloha myši počas ťahania ľavým (okno posiela posuny)
    mys_tahu: (f32, f32),
    /// V3 krok 2d: stav tlačidiel lišty na Lupeni ([`Prehliadac::plocha_listy`])
    stav_listy: StavPlochy<&'static str>,
    /// V3: stav Lupeňa v ovládaní priblíženia
    stav_priblizenia: StavPlochy<&'static str>,
    /// Ťahaný posuvník Svetla.
    tah_posuvnika: Option<TahPosuvnika>,
    /// V2 – živý náhľad počas ťahania posuvníka Svetlo: obraz pred ťahaním a jeho náhľad s ťahanou úpravou
    nahlad_tahu: Option<NahladTahu>,
    /// náhľad po pustení posuvníka, kým nepríde plný výpočet: (obraz, generácia úprav, náhľad, mierka náhľadu,
    /// úprava, ktorú ešte urobí kernel na GPU)
    nahlad_do: Option<NahladDo>,
    /// Písanie rozmeru: pole (Veľkosť obrazu alebo rozmer výberu orezania) a číslice.
    rozmer_vstup: Option<(PrvokPanela, String)>,
    /// Kreslič dizajnového systému (plátno okna sa doň len vymení, písmo si pamätá tvary znakov).
    kreslic: Option<Kreslic>,
    /// Nakreslená plocha fotky – pri zmene len rozhrania (zvýraznenie, bublina) sa skopíruje (chladný systém).
    vrstva_fotky: Option<VrstvaFotky>,
    /// V3 krok 3: zariadenie GPU na kreslenie fotky (zatiaľ len na požiadanie – premenná `ORCHIDEA_POHLAD_GPU`)
    gpu: Option<GpuFotky>,
}

/// Kreslenie fotky na GPU: zariadenie a kernel; úroveň pyramídy zobrazenej fotky je v **trvalom bufferi** zariadenia
/// (nahrá sa raz, pri každej snímke idú do zariadenia len tabuľky stĺpcov a riadkov). Drží najviac jeden trvalý
/// buffer – uvoľní sa pri inej fotke alebo úrovni, bez fotky, v katalógu a pri zániku. Zariadenie bez trvalých
/// bufferov (Direct3D 12, Metal – zatiaľ) alebo úroveň nad limit (`gpu::zariadenie::NAJVIAC_TRVALYCH_BAJTOV`,
/// limit bufferu zariadenia): pri každej snímke sa nahrá len výrez, ktorý kernel číta.
struct GpuFotky {
    zariadenie: Arc<dyn orchidea_gpu::zariadenie::Zariadenie>,
    kernel: orchidea_gpu::ir::Kernel,
    /// snímka, úroveň a trvalý buffer (`None` – nahranie tejto úrovne zlyhalo, kreslí sa výrezom)
    trvala: Option<(Arc<Snimka>, usize, Option<orchidea_gpu::BufferId>)>,
    /// zariadenie trvalé buffery nevie
    bez_trvalych: bool,
    /// výrez úrovne pre kreslenie bez trvalého bufferu
    uroven: Option<VyrezGpu>,
}

/// Snímka, úroveň pyramídy, výrez (x0, y0, x1, y1) a jeho body pre kernel.
type VyrezGpu = (Arc<Snimka>, usize, [u32; 4], Vec<u32>);

impl Drop for GpuFotky {
    fn drop(&mut self) {
        self.uvolni();
    }
}

impl GpuFotky {
    fn nove(zariadenie: Arc<dyn orchidea_gpu::zariadenie::Zariadenie>) -> GpuFotky {
        GpuFotky {
            zariadenie,
            kernel: crate::zobrazenie_gpu::kernel(),
            trvala: None,
            bez_trvalych: false,
            uroven: None,
        }
    }

    /// Zariadenie podľa `ORCHIDEA_POHLAD_GPU`: prázdne / nenastavené = procesor (bez GPU), `vektor` = vektorový
    /// vykonávač (na skúšky), inak prvé GPU (Vulkan, Direct3D 12, Metal), ak je.
    fn z_prostredia() -> Option<GpuFotky> {
        let volba = std::env::var("ORCHIDEA_POHLAD_GPU").ok().filter(|v| !v.is_empty() && v != "0")?;
        let zariadenie: Arc<dyn orchidea_gpu::zariadenie::Zariadenie> = if volba == "vektor" {
            Arc::new(orchidea_gpu::zariadenie::Procesor::vektorovy())
        } else {
            orchidea_gpu::zariadenie::vsetky_zariadenia()
                .0
                .into_iter()
                .find(|d| d.popis().druh != orchidea_gpu::zariadenie::Druh::Procesor)?
        };
        Some(GpuFotky::nove(zariadenie))
    }

    /// Uvoľní trvalý buffer a výrez (zatvorená fotka, katalóg) – v pamäti zariadenia neostane nič.
    fn uvolni(&mut self) {
        if let Some((_, _, Some(id))) = self.trvala.take() {
            self.zariadenie.uvolni(id);
        }
        self.trvala = None;
        self.uroven = None;
    }

    /// Nakreslí plochu fotky (body XRGB po riadkoch); `None` pri chybe zariadenia (kreslí potom procesor).
    #[allow(clippy::too_many_arguments)]
    fn kresli(
        &mut self,
        b: &Arc<Snimka>,
        ixs: &[f32],
        iys: &[f32],
        zp: f32,
        pozadie: Farba,
        bunka: u32,
        prvy_riadok: u32,
        uprava: &crate::zobrazenie_gpu::UpravaBodov,
    ) -> Option<Vec<u32>> {
        use orchidea_gpu::{DataVazby, VazbaBufferu};
        let t = b.tabulky_zobrazenia(ixs, iys, zp);
        if !self.bez_trvalych {
            let platna = self.trvala.as_ref().is_some_and(|(s, l, _)| Arc::ptr_eq(s, b) && *l == t.uroven);
            if !platna {
                // iná fotka alebo úroveň: starý buffer preč, nový nahrať raz
                self.uvolni();
                let mut body = crate::zobrazenie_gpu::zbal_uroven(b.body_urovne(t.uroven));
                let id = match self.zariadenie.nahraj(&DataVazby::U32(&mut body)) {
                    Ok(id) => Some(id),
                    Err(orchidea_jadro::Chyba::Chybajuce(_)) => {
                        self.bez_trvalych = true;
                        None
                    }
                    Err(_) => None,
                };
                self.trvala = Some((b.clone(), t.uroven, id));
            }
            if let Some((_, _, Some(id))) = &self.trvala {
                return crate::zobrazenie_gpu::kresli(
                    self.zariadenie.as_ref(),
                    &self.kernel,
                    VazbaBufferu::Trvaly(*id),
                    &t,
                    pozadie,
                    bunka,
                    prvy_riadok,
                    uprava,
                )
                .ok();
            }
        }
        // do zariadenia len výrez, ktorý kernel číta (pri priblížení časť úrovne); celá plocha mimo obrazu → 1 bod
        let r = crate::zobrazenie_gpu::rozsah_vyrezu(&t).unwrap_or([0; 4]);
        let platna =
            self.uroven.as_ref().is_some_and(|(s, l, v, _)| Arc::ptr_eq(s, b) && *l == t.uroven && *v == r);
        if !platna {
            let body = crate::zobrazenie_gpu::zbal_vyrez(b.body_urovne(t.uroven), t.sirka_urovne, r);
            self.uroven = Some((b.clone(), t.uroven, r, body));
        }
        let t = crate::zobrazenie_gpu::tabulky_vo_vyreze(&t, r);
        let (_, _, _, body) = self.uroven.as_mut()?;
        crate::zobrazenie_gpu::kresli(
            self.zariadenie.as_ref(),
            &self.kernel,
            VazbaBufferu::Data(DataVazby::U32(body)),
            &t,
            pozadie,
            bunka,
            prvy_riadok,
            uprava,
        )
        .ok()
    }
}

/// Nakreslená plocha fotky (body okna) a čím je daná. Výpočet bodov fotky (úroveň pyramídy, bilineárne, šachovnica)
/// stál pri každom prekreslení [F] 57–135 ms pri okne 1280 × 800 až 1920 × 1080 a ≈ 440 ms pri 4K (2 jadrá) – aj keď
/// sa zmenilo len zvýraznenie tlačidla. Kým sa nezmení nič z kľúča, kreslenie ju len skopíruje.
struct VrstvaFotky {
    kluc: KlucVrstvy,
    body: Vec<Farba>,
}

/// Čím je daná plocha fotky: snímka B a A (drží ich – adresa sa preto nemôže použiť pre inú snímku), mierka,
/// poloha, porovnanie, rozmer okna, mierka prostredia, oblasť, farba pozadia a živá úprava na GPU.
struct KlucVrstvy {
    b: Arc<Snimka>,
    a: Option<Arc<Snimka>>,
    cisla: [u32; 4],
    rezim: Rezim,
    oblast: [usize; 6],
    pozadie: Farba,
    /// živá úprava na GPU (snímka B je potom obraz pred ťahaním posuvníka)
    uprava: Option<UpravaBodov>,
}

impl PartialEq for KlucVrstvy {
    fn eq(&self, o: &Self) -> bool {
        Arc::ptr_eq(&self.b, &o.b)
            && match (&self.a, &o.a) {
                (Some(x), Some(y)) => Arc::ptr_eq(x, y),
                (None, None) => true,
                _ => false,
            }
            && (self.cisla, self.rezim, self.oblast, self.pozadie) == (o.cisla, o.rezim, o.oblast, o.pozadie)
            && self.uprava == o.uprava
    }
}

/// Obdĺžnik na obrazovke daný okrajmi (x0, y0, x1, y1).
type Okraje = (f32, f32, f32, f32);

/// Náhľad po pustení posuvníka (pole `nahlad_do`).
type NahladDo = (usize, u64, Arc<Snimka>, f32, Option<UpravaBodov>);

/// V2 – živý náhľad ťahaného posuvníka (len keď je obraz pred ťahaním hotový – nič sa nepočíta na pozadí).
struct NahladTahu {
    /// index obrazu
    i: usize,
    /// obraz pred ťahaním (s doterajšími úpravami)
    zaklad: Arc<Snimka>,
    /// náhľad s ťahanou bodovou úpravou a mierka (pixelov obrazovky na bod fotky), pre ktorú platí
    nahlad: Option<(Arc<Snimka>, f32)>,
    /// V3 krok 3: úprava, ktorú pri kreslení urobí kernel na GPU (náhľad je potom obraz pred ťahaním)
    uprava_gpu: Option<UpravaBodov>,
}

/// Ťahanie posuvníka: jeden krok histórie, ktorý sa pri ťahaní nahrádza.
#[derive(Debug, Clone, Copy, PartialEq)]
struct TahPosuvnika {
    svetlo: Svetlo,
    /// Poloha posuvníka −1…1 (od Lupeňa).
    poloha: f32,
    /// Súhrn svetla pred ťahaním.
    zaklad: SuhrnSvetla,
    /// Krok už je v histórii.
    pridany: bool,
}

impl std::fmt::Debug for Prehliadac {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Prehliadac")
            .field("polozky", &self.polozky.len())
            .field("aktualny", &self.aktualny)
            .finish()
    }
}

fn pracuj(
    front: Arc<Front>,
    polozky: Arc<Mutex<Vec<PathBuf>>>,
    ulohy: Arc<Mutex<HashMap<u64, Vec<Uprava>>>>,
    tx: Sender<Hotove>,
    zobud: Arc<dyn Fn() + Send + Sync>,
) {
    let limity = Limity::default();
    let cesta_c = |i: usize| polozky.lock().ok().and_then(|p| p.get(i).cloned()).unwrap_or_default();
    let snimka = |i: usize| -> Result<Arc<Snimka>, String> {
        let cesta = polozky.lock().map_err(|_| "zámok")?.get(i).cloned().ok_or("mimo zoznamu")?;
        let d = std::fs::read(&cesta).map_err(|e| e.to_string())?;
        let format = orchidea_formaty::rozpoznaj(&d).map(|f| format!("{f:?}")).unwrap_or_default();
        let o = orchidea_formaty::citaj(&d, &limity).map_err(|e| e.to_string())?;
        let popis = format!("{} × {} · {} b · {format}", o.sirka, o.vyska, o.bitov);
        Snimka::z_obrazu(o, popis).map(Arc::new).map_err(|e| e.to_string())
    };
    let mut posledne: HashMap<usize, Arc<Snimka>> = HashMap::new();
    loop {
        let z = {
            let Ok(mut f) = front.ziadosti.lock() else { return };
            loop {
                if f.1 {
                    return;
                }
                if let Some(z) = f.0.pop_front() {
                    break z;
                }
                f = match front.signal.wait(f) {
                    Ok(f) => f,
                    Err(_) => return,
                };
            }
        };
        let v = match z {
            Ziadost::Snimka(i) => {
                let c = cesta_c(i);
                let r = snimka(i);
                if let Ok(s) = &r {
                    posledne.insert(i, s.clone());
                    if posledne.len() > 4 {
                        let k = *posledne.keys().find(|&&k| k != i).unwrap();
                        posledne.remove(&k);
                    }
                }
                Hotove::Snimka(i, c, r)
            }
            Ziadost::Nahlad(i) => {
                let c = cesta_c(i);
                let n = nahlady::nahlad(&c, NAHLAD, &limity)
                    .ok()
                    .and_then(|o| Snimka::z_obrazu(o, String::new()).ok())
                    .map(Arc::new);
                Hotove::Nahlad(i, c, n)
            }
            Ziadost::Katalog(u) => {
                let r = (|| -> orchidea_jadro::Vysledok<(Herbar, Option<String>)> {
                    let (subor, pridaj, obnov) = match &u {
                        UlohaKatalogu::Nacitaj(s) => (s, None, false),
                        UlohaKatalogu::Pridaj(s, p) => (s, Some(p), true),
                        UlohaKatalogu::Obnov(s) => (s, None, true),
                    };
                    let mut h = Herbar::nacitaj(subor)?;
                    if let Some(p) = pridaj {
                        h.pridaj_priecinok(p, true);
                    }
                    if !obnov {
                        return Ok((h, None));
                    }
                    let (n, p, z) = h.obnov(0, &limity);
                    h.uloz(subor)?;
                    Ok((h, Some(format!("prečítaných {n}, bez zmeny {p}, vynechaných {z}"))))
                })()
                .map_err(|e| e.to_string());
                Hotove::Katalog(u, r)
            }
            Ziadost::Porovnanie(a, b) => {
                let ziskaj = |i: usize| posledne.get(&i).cloned().map(Ok).unwrap_or_else(|| snimka(i));
                let r = match (ziskaj(a), ziskaj(b)) {
                    (Ok(x), Ok(y)) => porovnanie::porovnaj(&x.obraz(), &y.obraz()).map_err(|e| e.to_string()),
                    (Err(e), _) | (_, Err(e)) => Err(e),
                };
                Hotove::Porovnanie(a, b, r)
            }
            Ziadost::Uprav(i, g) => {
                let kroky = ulohy.lock().ok().and_then(|u| u.get(&g).cloned()).unwrap_or_default();
                let zaklad = posledne.get(&i).cloned().map(Ok).unwrap_or_else(|| snimka(i));
                let r = zaklad.and_then(|z| {
                    let o = upravy::aplikuj_vsetky(&z.obraz(), &kroky).map_err(|e| e.to_string())?;
                    let popis = format!("{} × {} · upravené", o.sirka, o.vyska);
                    Snimka::z_obrazu(o, popis).map(Arc::new).map_err(|e| e.to_string())
                });
                Hotove::Upravena(i, g, r)
            }
            Ziadost::Uloz(i, g, kvalita) => {
                let kroky = ulohy.lock().ok().and_then(|u| u.get(&g).cloned()).unwrap_or_default();
                let cesta = polozky.lock().ok().and_then(|p| p.get(i).cloned());
                let r = match cesta {
                    Some(c) => upravy::uloz(&c, &kroky, &limity, kvalita).map_err(|e| e.to_string()),
                    None => Err("mimo zoznamu".into()),
                };
                Hotove::Ulozene(i, g, r)
            }
            Ziadost::Meta(c) => {
                let r = herbar::zaznam_suboru(&c, &limity).map_err(|e| e.to_string());
                Hotove::Meta(c, r)
            }
            Ziadost::ZapisXmp(c, z) => {
                let r = herbar::zapis_xmp(&c, &z, &limity).map_err(|e| e.to_string());
                Hotove::Zapisane(c, z, r)
            }
        };
        if tx.send(v).is_err() {
            return;
        }
        zobud();
    }
}

impl Drop for Prehliadac {
    fn drop(&mut self) {
        if let Ok(mut f) = self.front.ziadosti.lock() {
            f.1 = true;
        }
        self.front.signal.notify_all();
    }
}

impl Prehliadac {
    /// Nový prehliadač; `zobud` sa zavolá z pracovného vlákna, keď je hotová práca (okno si má poslať správu
    /// a potom zavolať `spracuj_pozadie`).
    pub fn novy(zobud: Arc<dyn Fn() + Send + Sync>) -> Prehliadac {
        // vnútorná súbežnosť dekódovania: polovica jadier (chladne)
        paralel::obmedz_vlakna((paralel::pocet_vlakien() / 2).max(1));
        let front =
            Arc::new(Front { ziadosti: Mutex::new((VecDeque::new(), false)), signal: Condvar::new() });
        let (tx, rx) = channel();
        let polozky = Arc::new(Mutex::new(Vec::new()));
        let ulohy = Arc::new(Mutex::new(HashMap::new()));
        let f = front.clone();
        let p = polozky.clone();
        let u = ulohy.clone();
        std::thread::spawn(move || pracuj(f, p, u, tx, zobud));
        Prehliadac {
            polozky: Vec::new(),
            aktualny: 0,
            sirka: 1,
            vyska: 1,
            px: (1, 1),
            mierka_ui: 1.0,
            priblizenie: None,
            posun: (0.0, 0.0),
            rezim: Rezim::Jeden,
            oznaceny: None,
            delic: 0.5,
            pas: true,
            udaje: true,
            snimky: HashMap::new(),
            nahlady: HashMap::new(),
            miery: None,
            front,
            vysledky: rx,
            cakajuce: Default::default(),
            nastavenia: Nastavenia::default(),
            subor_nastaveni: None,
            karta_nastaveni: None,
            karta_kosa: None,
            #[cfg(all(unix, not(target_os = "android")))]
            kos_priecinok: None,
            chyba_nastaveni: None,
            pismo: Pismo::stonka(),
            vykresleni: 0,
            priecinok: None,
            zmena: true,
            zoznam_ciest: polozky,
            historie: HashMap::new(),
            upravene: HashMap::new(),
            ulohy,
            generacia: 0,
            posledna_uprava: HashMap::new(),
            sprava: None,
            prezentacia: None,
            panel: true,
            napoveda: false,
            pod_mysou: None,
            klik_v_paneli: false,
            orezanie: None,
            orez_kurzor: (0.0, 0.0),
            kurzor_orezania: Kurzor::Sipka,
            vyber_od: None,
            katalog_subor: None,
            herbar: None,
            katalog: false,
            dotaz: String::new(),
            zaznamy_vysledkov: Vec::new(),
            prvy_riadok: 0,
            predosle: None,
            katalog_sprava: None,
            dialogy: false,
            ziadost_okna: None,
            meta: HashMap::new(),
            chyba_xmp: None,
            kluc_vstup: None,
            stav_meta: StavPlochy::default(),
            katalog_zmeneny: false,
            pod_mysou_uprav: None,
            stav_panela: StavPlochy::default(),
            mys_tahu: (0.0, 0.0),
            stav_listy: StavPlochy::default(),
            stav_priblizenia: StavPlochy::default(),
            tah_posuvnika: None,
            nahlad_tahu: None,
            nahlad_do: None,
            rozmer_vstup: None,
            kreslic: None,
            vrstva_fotky: None,
            gpu: GpuFotky::z_prostredia(),
        }
    }

    /// Otvorí súbor (a jeho priečinok) alebo priečinok.
    pub fn otvor(&mut self, cesta: &Path) {
        // relatívna cesta („foto.jpg“) by mala prázdny priečinok – vždy úplná cesta
        let cesta = &std::path::absolute(cesta).unwrap_or_else(|_| cesta.to_path_buf());
        let (priecinok, vybrany) = if cesta.is_dir() {
            (cesta.to_path_buf(), None)
        } else {
            (cesta.parent().map(Path::to_path_buf).unwrap_or_default(), Some(cesta.to_path_buf()))
        };
        self.polozky = nahlady::zoznam(&priecinok).unwrap_or_default();
        if let Ok(mut z) = self.zoznam_ciest.lock() {
            *z = self.polozky.iter().map(|p| p.cesta.clone()).collect();
        }
        self.aktualny = vybrany.and_then(|v| self.polozky.iter().position(|p| p.cesta == v)).unwrap_or(0);
        self.snimky.clear();
        self.nahlady.clear();
        self.oznaceny = None;
        self.miery = None;
        self.cakajuce.clear();
        self.priecinok = Some(priecinok);
        self.historie.clear();
        self.upravene.clear();
        self.sprava = None;
        self.prisposob();
        self.naplanuj();
    }

    /// Rozmer okna v pixeloch a mierka prostredia → rozmer v bodoch rozhrania. Vráti, či sa niečo zmenilo.
    fn nastav_rozmer(&mut self, px: (usize, usize), mierka: f32) -> bool {
        let m = if mierka.is_finite() { mierka.clamp(0.5, 4.0) } else { 1.0 };
        let px = (px.0.max(1), px.1.max(1));
        if px == self.px && m == self.mierka_ui {
            return false;
        }
        // priblíženie 100 % ostane 1 bod fotky na 1 pixel aj po zmene mierky
        if let Some(z) = self.priblizenie.as_mut() {
            *z *= self.mierka_ui / m;
        }
        self.px = px;
        self.mierka_ui = m;
        self.sirka = ((px.0 as f32 / m).floor() as usize).max(1);
        self.vyska = ((px.1 as f32 / m).floor() as usize).max(1);
        self.zmena = true;
        self.naplanuj();
        true
    }

    /// Pixelov na bod rozhrania (HiDPI).
    pub fn mierka_rozhrania(&self) -> f32 {
        self.mierka_ui
    }

    /// Priblíženie v percentách pixelov obrazovky na bod fotky (100 % = 1 : 1).
    fn percenta(&self, s: &Snimka) -> f32 {
        self.mierka(s) * self.mierka_ui * 100.0
    }

    fn prisposob(&mut self) {
        self.priblizenie = None;
        self.posun = (0.0, 0.0);
        self.zmena = true;
    }

    /// Naplánuje prácu: aktuálny obraz, A pri porovnaní, susedné, porovnanie, viditeľné náhľady.
    fn naplanuj(&mut self) {
        let n = self.polozky.len();
        if n == 0 {
            return;
        }
        if self.katalog {
            // mriežka katalógu: len náhľady viditeľných dlaždíc (zhora)
            let (_, _, stlpcov, riadkov) = self.mriezka();
            let od = self.prvy_riadok * stlpcov;
            let po = (od + stlpcov * (riadkov + 1)).min(n);
            let chcem: Vec<Ziadost> =
                (od..po).filter(|i| !self.nahlady.contains_key(i)).map(Ziadost::Nahlad).collect();
            if let Ok(mut f) = self.front.ziadosti.lock() {
                f.0.retain(|z| {
                    matches!(
                        z,
                        Ziadost::Uprav(..) | Ziadost::Uloz(..) | Ziadost::Katalog(..) | Ziadost::ZapisXmp(..)
                    )
                });
                self.cakajuce.retain(|z| f.0.contains(z));
                for z in chcem {
                    f.0.push_back(z.clone());
                    self.cakajuce.insert(z);
                }
            }
            self.front.signal.notify_one();
            return;
        }
        let mut chcem = vec![Ziadost::Snimka(self.aktualny)];
        if let Some(p) = self.polozky.get(self.aktualny) {
            chcem.push(Ziadost::Meta(p.cesta.clone()));
        }
        if let Some(a) = self.oznaceny {
            chcem.push(Ziadost::Snimka(a));
        }
        if let (Some(a), true) = (self.oznaceny, self.rezim != Rezim::Jeden)
            && self.miery.as_ref().is_none_or(|m| (m.0, m.1) != (a, self.aktualny))
        {
            chcem.push(Ziadost::Porovnanie(a, self.aktualny));
        }
        chcem.push(Ziadost::Snimka((self.aktualny + 1) % n));
        chcem.push(Ziadost::Snimka((self.aktualny + n - 1) % n));
        if self.pas_viditelny() {
            let (od, po) = self.viditelne_nahlady();
            // od stredu pásu von
            let mut idx: Vec<usize> = (od..po).collect();
            idx.sort_by_key(|&i| (i as isize - self.aktualny as isize).abs());
            chcem.extend(idx.into_iter().map(Ziadost::Nahlad));
        }
        // zahodiť staré snímky ďaleko od aktuálnej (pamäť)
        let drz: Vec<usize> = [
            Some(self.aktualny),
            self.oznaceny,
            Some((self.aktualny + 1) % n),
            Some((self.aktualny + n - 1) % n),
        ]
        .into_iter()
        .flatten()
        .collect();
        self.snimky.retain(|k, _| drz.contains(k));
        self.upravene.retain(|k, _| drz.contains(k));
        let chcem: Vec<Ziadost> = chcem
            .into_iter()
            .filter(|z| match z {
                Ziadost::Snimka(i) => !self.snimky.contains_key(i),
                Ziadost::Nahlad(i) => !self.nahlady.contains_key(i),
                Ziadost::Meta(c) => !self.meta.contains_key(c),
                Ziadost::Porovnanie(..)
                | Ziadost::Uprav(..)
                | Ziadost::Uloz(..)
                | Ziadost::Katalog(..)
                | Ziadost::ZapisXmp(..) => true,
            })
            .collect();
        if let Ok(mut f) = self.front.ziadosti.lock() {
            // úpravy a uloženie sa nezahadzujú
            f.0.retain(|z| {
                matches!(
                    z,
                    Ziadost::Uprav(..) | Ziadost::Uloz(..) | Ziadost::Katalog(..) | Ziadost::ZapisXmp(..)
                )
            });
            self.cakajuce.retain(|z| f.0.contains(z));
            let mut videne = std::collections::HashSet::new();
            for z in chcem {
                if videne.insert(z.clone()) {
                    f.0.push_back(z.clone());
                    self.cakajuce.insert(z);
                }
            }
        }
        self.front.signal.notify_one();
    }

    /// Spracuje hotovú prácu z pozadia; vráti, či treba prekresliť.
    pub fn spracuj_pozadie(&mut self) -> bool {
        let mut zmena = false;
        while let Ok(v) = self.vysledky.try_recv() {
            match v {
                Hotove::Snimka(i, c, r) => {
                    self.cakajuce.remove(&Ziadost::Snimka(i));
                    if self.polozky.get(i).map(|p| &p.cesta) != Some(&c) {
                        continue;
                    }
                    let viditelna = i == self.aktualny || Some(i) == self.oznaceny;
                    self.snimky.insert(i, r);
                    zmena |= viditelna;
                }
                Hotove::Nahlad(i, c, n) => {
                    self.cakajuce.remove(&Ziadost::Nahlad(i));
                    if self.polozky.get(i).map(|p| &p.cesta) != Some(&c) {
                        continue;
                    }
                    self.nahlady.insert(i, n);
                    let stred =
                        if self.katalog { self.prvy_riadok * self.mriezka().2 } else { self.aktualny };
                    while self.nahlady.len() > 1024 {
                        let k = *self
                            .nahlady
                            .keys()
                            .max_by_key(|&&k| (k as isize - stred as isize).abs())
                            .unwrap();
                        self.nahlady.remove(&k);
                    }
                    zmena |= self.pas || self.katalog;
                }
                Hotove::Katalog(u, r) => {
                    let nacitane = matches!(u, UlohaKatalogu::Nacitaj(_));
                    self.cakajuce.remove(&Ziadost::Katalog(u));
                    match r {
                        Ok((h, sprava)) => {
                            // po načítaní hneď obnova na pozadí (len zmenené fotky a súbory XMP, aj od iných programov)
                            if nacitane
                                && !h.priecinky.is_empty()
                                && let Some(s) = self.katalog_subor.clone()
                            {
                                self.posli(Ziadost::Katalog(UlohaKatalogu::Obnov(s)));
                            } else {
                                self.katalog_zmeneny = false;
                            }
                            self.herbar = Some(h);
                            self.katalog_sprava = sprava;
                            if self.katalog {
                                self.hladaj_v_katalogu();
                            }
                        }
                        Err(e) => self.katalog_sprava = Some(format!("katalóg: {e}")),
                    }
                    zmena = true;
                }
                Hotove::Upravena(i, g, r) => {
                    self.cakajuce.remove(&Ziadost::Uprav(i, g));
                    if let Ok(mut u) = self.ulohy.lock() {
                        u.remove(&g);
                    }
                    // platí len najnovšia generácia úprav daného obrazu
                    let aktivna = self.historie.get(&i).is_some_and(|h| !h.aktivne().is_empty());
                    if aktivna && Some(&g) == self.posledna_uprava.get(&i) {
                        if self.nahlad_do.as_ref().is_some_and(|n| n.0 == i && n.1 == g) {
                            self.nahlad_do = None;
                        }
                        match r {
                            Ok(s) => {
                                self.upravene.insert(i, (g, s));
                            }
                            Err(e) => self.sprava = Some(format!("úprava zlyhala: {e}")),
                        }
                        zmena |= i == self.aktualny;
                    }
                }
                Hotove::Ulozene(i, g, r) => {
                    self.cakajuce.retain(|z| !matches!(z, Ziadost::Uloz(a, b, _) if *a == i && *b == g));
                    if let Ok(mut u) = self.ulohy.lock() {
                        u.remove(&g);
                    }
                    self.sprava = Some(match r {
                        Ok(u) => format!(
                            "uložené{}: {}",
                            if u.bezstratovo { " bezstratovo" } else { "" },
                            u.cesta.file_name().map(|m| m.to_string_lossy().into_owned()).unwrap_or_default()
                        ),
                        Err(e) => format!("uloženie zlyhalo: {e}"),
                    });
                    zmena = true;
                }
                Hotove::Meta(c, r) => {
                    self.cakajuce.remove(&Ziadost::Meta(c.clone()));
                    if let Ok(z) = r {
                        // čakajúci zápis tej istej fotky má prednosť (zobrazenie ostane podľa zmeny)
                        if !self.cakajuce.iter().any(|q| matches!(q, Ziadost::ZapisXmp(d, _) if *d == c)) {
                            self.meta.insert(c.clone(), z);
                        }
                    }
                    zmena |= self.polozky.get(self.aktualny).is_some_and(|p| p.cesta == c);
                }
                Hotove::Zapisane(c, zm, r) => {
                    self.cakajuce.remove(&Ziadost::ZapisXmp(c.clone(), zm));
                    match r {
                        Ok(z) => {
                            if let Some(h) = &mut self.herbar
                                && h.aktualizuj(z.clone())
                            {
                                self.katalog_zmeneny = true;
                            }
                            if !self.cakajuce.iter().any(|q| matches!(q, Ziadost::ZapisXmp(d, _) if *d == c))
                            {
                                self.meta.insert(c.clone(), z);
                            }
                        }
                        Err(e) => {
                            self.chyba_xmp = Some(format!("nezapísané: {e}"));
                            self.meta.remove(&c);
                            self.posli(Ziadost::Meta(c.clone()));
                        }
                    }
                    zmena = true;
                }
                Hotove::Porovnanie(a, b, r) => {
                    self.cakajuce.remove(&Ziadost::Porovnanie(a, b));
                    self.miery = Some((a, b, r));
                    zmena |= self.rezim != Rezim::Jeden;
                }
            }
        }
        self.zmena |= zmena;
        zmena
    }

    /// Čaká sa ešte na prácu na pozadí?
    pub fn pracuje(&self) -> bool {
        !self.cakajuce.is_empty()
    }

    /// Treba prekresliť?
    pub fn potrebuje_prekreslit(&self) -> bool {
        self.zmena
    }

    /// Interval časovača prezentácie v ms, ak beží a nie je pozastavená (okno podľa neho nastaví časovač –
    /// mimo prezentácie žiadny časovač nebeží).
    pub fn casovac(&self) -> Option<u32> {
        self.prezentacia.filter(|p| !p.1 && self.polozky.len() > 1).map(|p| p.0)
    }

    /// Beží prezentácia (okno na celú obrazovku)?
    pub fn prezentuje(&self) -> bool {
        self.prezentacia.is_some()
    }

    fn pas_viditelny(&self) -> bool {
        self.pas && self.polozky.len() > 1 && self.prezentacia.is_none()
    }

    fn udaje_viditelne(&self) -> bool {
        self.udaje && self.prezentacia.is_none()
    }

    fn panel_viditelny(&self) -> bool {
        self.panel && self.prezentacia.is_none()
    }

    /// Výška lišty nástrojov nad obrazom.
    fn hore(&self) -> usize {
        if self.panel_viditelny() { panel::VYSKA.min(self.vyska.saturating_sub(1)) } else { 0 }
    }

    /// Pravý panel úprav je vidieť (s lištou, mimo katalógu, v dosť veľkom okne).
    fn panel_uprav_viditelny(&self) -> bool {
        self.panel_viditelny() && !self.katalog && self.sirka >= 760 && self.vyska >= 360
    }

    /// Šírka pravého panela úprav.
    fn sirka_panela(&self) -> usize {
        if self.panel_uprav_viditelny() { panel_uprav::SIRKA } else { 0 }
    }

    /// Plocha fotky (vľavo od panela úprav, pod lištou, nad riadkami a pásom náhľadov).
    fn plocha(&self) -> (usize, usize) {
        let pas = if self.pas_viditelny() { PAS } else { 0 };
        let udaje = if self.udaje_viditelne() { 24 } else { 0 };
        let meta = if self.riadok_meta() && !self.katalog { panel::VYSKA_META } else { 0 };
        (
            self.sirka.saturating_sub(self.sirka_panela()).max(1),
            self.vyska.saturating_sub(pas + udaje + meta + self.hore()).max(1),
        )
    }

    fn rozlozenie_uprav(&self) -> Option<panel_uprav::Rozlozenie> {
        if !self.panel_uprav_viditelny() {
            return None;
        }
        let (x, y) = ((self.sirka - panel_uprav::SIRKA) as f32, self.hore() as f32);
        let vyska = (self.vyska - self.hore()) as f32;
        if let Some(o) = &self.orezanie {
            return Some(panel_uprav::rozloz_orezanie(&self.pismo, x, y, vyska, o.mriezka.is_some()));
        }
        let kluce = self.zobrazene_kluce();
        let udaje = self.udaje_panela();
        let obsah = panel_uprav::Obsah {
            fotka: self.meta_viditelna(),
            kluce: &kluce,
            vstup: self.kluc_vstup.as_deref(),
            udaje: &udaje,
        };
        Some(panel_uprav::rozloz(&self.pismo, x, y, vyska, &obsah))
    }

    /// Súhrn svetla aktuálneho obrazu (jas, kontrast, gama).
    /// Svetlo aj farba bez úprav (Obnoviť nemá čo vrátiť).
    fn svetlo_neutralne(&self) -> bool {
        self.svetlo() == SVETLO_NEUTRALNE
    }

    fn svetlo(&self) -> SuhrnSvetla {
        self.historie.get(&self.aktualny).map_or(SVETLO_NEUTRALNE, |h| {
            let (j, k, g) = h.svetlo();
            (j, k, g, h.sytost(), h.teplota())
        })
    }

    /// Panel úprav sa dá použiť (obraz načítaný, nie je orezanie).
    fn panel_uprav_aktivny(&self) -> bool {
        self.aktualna().is_some() && self.orezanie.is_none()
    }

    /// Meno a údaje súboru na lište.
    fn nazov_listy(&self) -> panel::Nazov {
        if self.katalog {
            let n = self.herbar.as_ref().map_or(0, |h| h.zaznamy.len());
            return panel::Nazov {
                meno: "Katalóg fotografií (Herbár)".into(),
                udaje: format!("fotiek: {n}"),
            };
        }
        let meno = self
            .polozky
            .get(self.aktualny)
            .and_then(|p| p.cesta.file_name())
            .map(|m| m.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Bez obrázka".into());
        let udaje = match self.snimky.get(&self.aktualny) {
            Some(Ok(s)) => {
                let format = s.popis.rsplit(" · ").next().unwrap_or("").to_uppercase();
                let (w, h) = self.aktualna().map_or((s.sirka, s.vyska), |a| (a.sirka, a.vyska));
                if format.is_empty() { format!("{w} × {h}") } else { format!("{w} × {h} · {format}") }
            }
            _ => String::new(),
        };
        panel::Nazov { meno, udaje }
    }

    /// Hodnotenie a kľúčové slová sa dajú meniť (s lištou, keď je vybraná fotka).
    fn meta_viditelna(&self) -> bool {
        self.panel_viditelny() && !self.polozky.is_empty()
    }

    /// Riadok hodnotenia pod obrazom (keď nie je pravý panel úprav – inak sú hodnotenie a slová v ňom).
    fn riadok_meta(&self) -> bool {
        self.meta_viditelna() && !self.panel_uprav_viditelny()
    }

    /// Výška, na ktorej začína riadok hodnotenia.
    fn y_meta(&self) -> usize {
        if self.katalog {
            let udaje = if self.udaje_viditelne() { 24 } else { 0 };
            self.vyska.saturating_sub(udaje + panel::VYSKA_META)
        } else {
            self.hore() + self.plocha().1
        }
    }

    fn v_meta(&self, y: f32) -> bool {
        let y0 = self.y_meta() as f32;
        self.riadok_meta() && y >= y0 && y < y0 + panel::VYSKA_META as f32
    }

    /// Hodnotenie a kľúčové slová vybranej fotky (`None`, kým sa nenačítajú).
    pub fn hodnotenie_a_kluce(&self) -> Option<(Option<i8>, Vec<String>)> {
        let p = self.polozky.get(self.aktualny)?;
        if let Some(z) = self.meta.get(&p.cesta) {
            return Some((z.hodnotenie, z.kluce.clone()));
        }
        if self.katalog
            && let (Some(h), Some(&i)) = (&self.herbar, self.zaznamy_vysledkov.get(self.aktualny))
            && let Some(z) = h.zaznamy.get(i)
            && z.cesta == p.cesta
        {
            return Some((z.hodnotenie, z.kluce.clone()));
        }
        None
    }

    /// Kľúčové slová na zobrazenie (vnútorné značky darktable „darktable|…“ sa neukazujú, ale ostávajú v súbore).
    fn zobrazene_kluce(&self) -> Vec<String> {
        self.hodnotenie_a_kluce()
            .map(|(_, k)| k.into_iter().filter(|k| !k.starts_with("darktable|")).collect())
            .unwrap_or_default()
    }

    fn rozlozenie_meta(&self) -> Vec<panel::UmiestnenieMeta> {
        if !self.riadok_meta() {
            return Vec::new();
        }
        let sirka = if self.katalog { self.sirka } else { self.plocha().0 };
        panel::rozloz_meta(&self.pismo, sirka, &self.zobrazene_kluce(), self.kluc_vstup.as_deref())
    }

    /// Stred prvku riadku hodnotenia (na skúšky a samotest okna).
    pub fn prvok_meta(&self, prvok: PrvokMeta) -> Option<(f32, f32)> {
        if let Some(r) = self.rozlozenie_uprav().filter(|_| self.meta_viditelna()) {
            return r.stred(PrvokPanela::z_meta(prvok));
        }
        let y = self.y_meta() as f32 + panel::VYSKA_META as f32 / 2.0;
        self.rozlozenie_meta().iter().find(|u| u.prvok == prvok).map(|u| (u.x + u.sirka / 2.0, y))
    }

    /// Zmena hodnotenia alebo kľúčových slov vybranej fotky: hneď sa ukáže, zápis beží na pozadí.
    fn zmen(&mut self, z: ZmenaFotky) -> bool {
        let Some(c) = self.polozky.get(self.aktualny).map(|p| p.cesta.clone()) else { return false };
        let mut zaznam = self.meta.get(&c).cloned().or_else(|| {
            let h = self.herbar.as_ref()?;
            h.zaznamy.iter().find(|z| z.cesta == c).cloned()
        });
        if let Some(zz) = &mut zaznam {
            match &z {
                ZmenaFotky::Hodnotenie(h) => zz.hodnotenie = Some(*h),
                ZmenaFotky::PridajKluc(k) if !zz.kluce.contains(k) => zz.kluce.push(k.clone()),
                ZmenaFotky::PridajKluc(_) => {}
                ZmenaFotky::OdoberKluc(k) => zz.kluce.retain(|x| x != k),
            }
            self.meta.insert(c.clone(), zz.clone());
        }
        self.chyba_xmp = None;
        self.posli(Ziadost::ZapisXmp(c, z));
        self.zmena = true;
        true
    }

    /// Písanie nového kľúčového slova.
    fn pis_kluc(&mut self, c: char) -> bool {
        let Some(t) = &mut self.kluc_vstup else { return false };
        match c {
            '\u{8}' => {
                t.pop();
            }
            '\r' | '\n' => {
                let k = t.trim().to_string();
                self.kluc_vstup = None;
                self.zmena = true;
                if !k.is_empty() {
                    return self.zmen(ZmenaFotky::PridajKluc(k));
                }
            }
            c if c.is_control() => return false,
            c if t.chars().count() < 100 => t.push(c),
            _ => return false,
        }
        self.zmena = true;
        true
    }

    /// Vstupy riadku hodnotenia (`None` – vstup patrí inam).
    fn vstup_meta(&mut self, v: &Vstup) -> Option<bool> {
        match v {
            Vstup::Znak(c) if self.kluc_vstup.is_some() => Some(self.pis_kluc(*c)),
            Vstup::Povel(Povel::Hodnotenie(h)) => Some(
                self.polozky.get(self.aktualny).is_some()
                    && self.zmen(ZmenaFotky::Hodnotenie((*h).clamp(-1, 5))),
            ),
            Vstup::Povel(Povel::PridajKluc) => {
                if !self.meta_viditelna() {
                    return Some(false);
                }
                self.kluc_vstup = Some(String::new());
                self.zmena = true;
                Some(true)
            }
            Vstup::Mys { x, y } if self.v_meta(*y) => self.vstup_meta_lupena(*x, *y, false),
            Vstup::Klik { x, y } if self.v_meta(*y) && !self.napoveda => self.vstup_meta_lupena(*x, *y, true),
            Vstup::Klik { .. } if self.kluc_vstup.is_some() => {
                // kliknutie mimo poľa zruší písanie a ide ďalej
                self.kluc_vstup = None;
                self.zmena = true;
                None
            }
            _ => None,
        }
    }

    /// Kliknutie na hviezdičku, odobratie alebo pridanie kľúčového slova (riadok hodnotenia aj panel úprav).
    fn akcia_meta(&mut self, m: PrvokMeta) -> bool {
        let hodnotenie = self.hodnotenie_a_kluce().and_then(|m| m.0);
        match m {
            PrvokMeta::Hviezda(n) => {
                let h = if hodnotenie == Some(n) { 0 } else { n };
                self.zmen(ZmenaFotky::Hodnotenie(h))
            }
            PrvokMeta::Odober(i) => match self.zobrazene_kluce().get(i) {
                Some(k) => self.zmen(ZmenaFotky::OdoberKluc(k.clone())),
                None => false,
            },
            PrvokMeta::Pridaj => {
                self.kluc_vstup = Some(String::new());
                self.zmena = true;
                true
            }
            PrvokMeta::Kluc(_) | PrvokMeta::Vstup => false,
        }
    }

    /// V3: riadok hodnotenia na Lupeni – hviezdičky (aj odmietnutie), slová s ×, „+ pridať“, pole slova a „+N“
    /// na miestach z `panel::rozloz_meta`; pozadie a popisy kreslí `panel::kresli_meta`. Hranice siahajú nad
    /// riadok, aby bublina bola nad prvkom.
    fn plocha_meta(&self) -> Option<Plocha<PrvokMeta>> {
        if !self.riadok_meta() {
            return None;
        }
        let u = self.rozlozenie_meta();
        let y0 = self.y_meta() as f32;
        let sirka = if self.katalog { self.sirka } else { self.plocha().0 } as f32;
        let hranice =
            Obdlznik::novy(0.0, (y0 - 44.0).max(0.0), sirka, y0.min(44.0) + panel::VYSKA_META as f32);
        let mut p = Plocha::nova(hranice, Pozadie::Ziadne, self.mierka_ui);
        p.nastav_klik_pri_stlaceni(true);
        let hodnotenie = self.hodnotenie_a_kluce().and_then(|m| m.0);
        let tip = |m| Some(panel::tip_meta(m, hodnotenie));
        let (y, h) = (y0 + (panel::VYSKA_META as f32 - STITOK) / 2.0, STITOK);
        for m in &u {
            let (prvok, r) = match m.prvok {
                PrvokMeta::Hviezda(n) => (
                    Prvok::Hviezda { n, hodnota: hodnotenie.unwrap_or(0), tip: tip(m.prvok) },
                    Obdlznik::novy(m.x, y, m.sirka, h),
                ),
                PrvokMeta::Kluc(usize::MAX) => {
                    (Prvok::Popis(m.text.clone()), Obdlznik::novy(m.x, y, m.sirka, h))
                }
                // slovo s × je jeden štítok (označený ako odobratie)
                PrvokMeta::Kluc(i) => (
                    Prvok::Slovo {
                        text: m.text.clone(),
                        tip: tip(m.prvok),
                        tip_odobrat: tip(PrvokMeta::Odober(i)),
                    },
                    Obdlznik::novy(m.x, y, m.sirka + 24.0, h),
                ),
                PrvokMeta::Odober(_) => continue,
                PrvokMeta::Pridaj => (
                    Prvok::Pridat { text: m.text.clone(), tip: tip(m.prvok) },
                    Obdlznik::novy(m.x, y, m.sirka, h),
                ),
                PrvokMeta::Vstup => (
                    Prvok::Pole {
                        meno: String::new(),
                        text: self.kluc_vstup.clone().unwrap_or_default(),
                        jednotka: String::new(),
                        len_cisla: false,
                        najviac_znakov: 100,
                    },
                    Obdlznik::novy(m.x, y0 + (panel::VYSKA_META as f32 - POLE) / 2.0, m.sirka, POLE),
                ),
            };
            let id = match m.prvok {
                PrvokMeta::Kluc(i) if i != usize::MAX => PrvokMeta::Odober(i),
                q => q,
            };
            p.pridaj_na(&self.pismo, id, prvok, r);
            if let PrvokMeta::Hviezda(_) = id {
                p.nastav_skupinu(id, 1);
            }
        }
        p.obnov_stav(self.stav_meta.clone());
        p.zamer(self.kluc_vstup.as_ref().map(|_| PrvokMeta::Vstup));
        Some(p)
    }

    /// Myš v riadku hodnotenia: pohyb alebo kliknutie (koná pri stlačení, pustenie sa pošle hneď – ako lišta).
    fn vstup_meta_lupena(&mut self, x: f32, y: f32, klik: bool) -> Option<bool> {
        let mut p = self.plocha_meta()?;
        let pred = p.stav();
        let mut akcie = Vec::new();
        let mut stlacene_na = None;
        if klik {
            stlacene_na = p.prvok_na(x, y);
            akcie = p.spracuj(orchidea_lupen::Vstup::Stlac { x, y, tlacidlo: TlacidloMysi::Lave }).akcie;
            p.spracuj(orchidea_lupen::Vstup::Pusti { x, y, tlacidlo: TlacidloMysi::Lave });
        } else {
            p.spracuj(orchidea_lupen::Vstup::Pohyb { x, y });
        }
        self.stav_meta = p.stav();
        let mut zmena = self.stav_meta != pred;
        if klik {
            self.klik_v_paneli = true;
            // kliknutie mimo poľa slova (a mimo „+ pridať“) písanie slova zruší
            if !matches!(stlacene_na, Some(PrvokMeta::Vstup | PrvokMeta::Pridaj)) {
                zmena |= self.kluc_vstup.take().is_some();
            }
        }
        for a in akcie {
            zmena |= match a {
                Akcia::Hodnota { id: PrvokMeta::Hviezda(_), hodnota, .. } => {
                    self.polozky.get(self.aktualny).is_some()
                        && self.zmen(ZmenaFotky::Hodnotenie((hodnota as i8).clamp(-1, 5)))
                }
                Akcia::Klik(m @ (PrvokMeta::Odober(_) | PrvokMeta::Pridaj)) => self.akcia_meta(m),
                Akcia::ZacatePisanie(PrvokMeta::Vstup) => {
                    // písanie slova vedie prehliadač
                    self.stav_meta.uprava = None;
                    false
                }
                _ => false,
            };
        }
        // lišta stratí zvýraznenie
        zmena |= self.pod_mysou.take().is_some();
        if zmena {
            self.zmena = true;
        }
        Some(zmena)
    }

    /// Vstupy pravého panela úprav (`None` – vstup patrí inam; `prekreslit` – zmenilo sa zvýraznenie).
    fn vstup_panela_uprav(&mut self, v: &Vstup, prekreslit: &mut bool) -> Option<bool> {
        if self.katalog {
            return None;
        }
        if let Some(r) = self.vstup_lupena(v, prekreslit) {
            return Some(r);
        }
        match v {
            Vstup::Znak(c) if self.rozmer_vstup.is_some() => Some(self.pis_rozmer(*c)),
            Vstup::Mys { x, y } => {
                // pohyb bez tlačidla: ťahanie posuvníka skončilo
                let mut zmena = self.tah_posuvnika.take().is_some();
                self.koniec_nahladu_tahu();
                let r = self.rozlozenie_uprav();
                let v_paneli = r.as_ref().is_some_and(|r| r.obsahuje(*x, *y));
                let nove = r
                    .filter(|_| v_paneli && !self.napoveda)
                    .and_then(|r| r.na_bode(*x, *y))
                    .filter(|p| self.prvok_panela_aktivny(*p));
                if nove != self.pod_mysou_uprav {
                    self.pod_mysou_uprav = nove;
                    zmena = true;
                }
                if v_paneli {
                    // lišta stratí zvýraznenie
                    zmena |= self.pod_mysou.take().is_some();
                }
                if zmena {
                    self.zmena = true;
                    *prekreslit = true;
                }
                v_paneli.then_some(zmena)
            }
            Vstup::Klik { x, y } => {
                self.tah_posuvnika = None;
                self.koniec_nahladu_tahu();
                let r = self.rozlozenie_uprav()?;
                if !r.obsahuje(*x, *y) || self.napoveda {
                    return None;
                }
                self.klik_v_paneli = true;
                let prvok = r.na_bode(*x, *y).filter(|p| self.prvok_panela_aktivny(*p));
                if prvok != Some(PrvokPanela::Vstup) && self.kluc_vstup.take().is_some() {
                    self.zmena = true;
                }
                if self.rozmer_vstup.take().is_some() {
                    self.zmena = true;
                }
                if let Some(m) = prvok.and_then(PrvokPanela::ako_meta) {
                    return Some(self.akcia_meta(m) || self.zmena);
                }
                // Svetlo, Zmenšiť a panel orezania vybavil Lupeň (`vstup_lupena`)
                Some(self.zmena)
            }
            _ => None,
        }
    }

    /// Písanie rozmeru: číslice, Backspace, Enter zmenší (pomer strán ostáva; len zmenšenie).
    fn pis_rozmer(&mut self, c: char) -> bool {
        let Some((pole, text)) = &mut self.rozmer_vstup else { return false };
        match c {
            '\u{8}' => {
                text.pop();
            }
            '\r' | '\n' => {
                let (pole, n) = (*pole, text.parse::<usize>().unwrap_or(0));
                self.rozmer_vstup = None;
                self.zmena = true;
                let strana = match pole {
                    PrvokPanela::RozmerVyberu(strana) => {
                        // rozmer výberu orezania (pri pevnom pomere sa druhá strana dopočíta)
                        if let Some(o) = self.orezanie.as_mut()
                            && n > 0
                        {
                            match strana {
                                Strana::Sirka => o.nastav_rozmer(Some(n), None),
                                Strana::Vyska => o.nastav_rozmer(None, Some(n)),
                            }
                        }
                        return true;
                    }
                    PrvokPanela::Rozmer(strana) => strana,
                    _ => return true,
                };
                let Some(s) = self.aktualna() else { return true };
                let (w, h) = (s.sirka, s.vyska);
                // druhá strana podľa pomeru; najdlhšia strana výsledku = parameter kvalitného zmenšenia
                let (nw, nh) = match strana {
                    Strana::Sirka => (n, (h as f64 * n as f64 / w as f64).round() as usize),
                    Strana::Vyska => ((w as f64 * n as f64 / h as f64).round() as usize, n),
                };
                if n == 0 || nw >= w || nh >= h {
                    self.sprava = Some("rozmer musí byť menší ako súčasný (zväčšenie nie je)".into());
                    return true;
                }
                self.historie
                    .entry(self.aktualny)
                    .or_default()
                    .pridaj(Uprava::Zmensi { max: nw.max(nh).max(1) });
                self.prisposob();
                self.po_uprave();
            }
            c if c.is_ascii_digit() && text.len() < 5 => text.push(c),
            _ => return false,
        }
        self.zmena = true;
        true
    }

    /// Prvok panela práve niečo urobí (hodnotenie a slová pri vybranej fotke, úpravy pri načítanom obraze).
    fn prvok_panela_aktivny(&self, p: PrvokPanela) -> bool {
        let o = self.orezanie.as_ref();
        match p {
            PrvokPanela::Pomer(_) | PrvokPanela::OrezZrus | PrvokPanela::RozmerVyberu(_) => o.is_some(),
            PrvokPanela::NaSirku | PrvokPanela::NaVysku => {
                o.is_some_and(|o| !matches!(o.pomer, Pomer::Volny | Pomer::Stvorec))
            }
            PrvokPanela::OrezPotvrd => o.is_some_and(|o| !o.cely_obraz()),
            PrvokPanela::Kluc(usize::MAX) => false,
            p if p.ako_meta().is_some() => self.meta_viditelna(),
            PrvokPanela::Obnovit => self.panel_uprav_aktivny() && !self.svetlo_neutralne(),
            _ => self.panel_uprav_aktivny(),
        }
    }

    /// Riadky Údajov v paneli úprav (z hlavičky súboru; kým sa nenačíta, aspoň rozmer z obrazu).
    fn udaje_panela(&self) -> Vec<(String, String)> {
        let mut v = Vec::new();
        let Some(pol) = self.polozky.get(self.aktualny) else { return v };
        let z = self.meta.get(&pol.cesta).or_else(|| {
            let h = self.herbar.as_ref()?;
            h.zaznamy.iter().find(|z| z.cesta == pol.cesta)
        });
        let desatinne = |x: f64, d: usize| format!("{x:.d$}").replace('.', ",");
        match (z, self.snimky.get(&self.aktualny)) {
            (Some(z), _) => v.push(("Rozmer".into(), format!("{} × {} bodov", z.sirka, z.vyska))),
            (None, Some(Ok(s))) => v.push(("Rozmer".into(), format!("{} × {} bodov", s.sirka, s.vyska))),
            _ => {}
        }
        if let Some(z) = z {
            if !z.format.is_empty() {
                v.push(("Formát".into(), format!("{}, {} bitov", z.format.to_uppercase(), z.bitov)));
            }
            let mb = z.bajtov as f64 / 1_000_000.0;
            let subor = if mb >= 1.0 {
                format!("{} MB", desatinne(mb, 1))
            } else {
                format!("{} kB", (z.bajtov as f64 / 1000.0).round())
            };
            v.push(("Súbor".into(), subor));
            // „RRRR-MM-DD hh:mm:ss“ → „D. M. RRRR hh:mm“
            if let (Some(d), Some(c)) = (z.datum.get(..10), z.datum.get(11..16)) {
                let c_d: Vec<&str> = d.split('-').collect();
                if let [r, m, dn] = c_d[..] {
                    let n = |t: &str| t.trim_start_matches('0').to_string();
                    v.push(("Dátum".into(), format!("{}. {}. {r} {c}", n(dn), n(m))));
                }
            }
            if !z.fotoaparat.is_empty() {
                v.push(("Fotoaparát".into(), z.fotoaparat.clone()));
            }
            if !z.objektiv.is_empty() {
                v.push(("Objektív".into(), z.objektiv.clone()));
            }
            let mut e = Vec::new();
            if let Some(t) = z.expozicia.filter(|t| *t > 0.0) {
                e.push(if t < 1.0 {
                    format!("1/{} s", (1.0 / t).round())
                } else {
                    format!("{} s", desatinne(t, 1))
                });
            }
            if let Some(c) = z.clona {
                e.push(format!("f/{}", desatinne(c, 1)));
            }
            if let Some(i) = z.iso {
                e.push(format!("ISO {i}"));
            }
            if let Some(o) = z.ohnisko {
                e.push(format!("{} mm", o.round()));
            }
            if !e.is_empty() {
                v.push(("Expozícia".into(), e.join(" · ")));
            }
        }
        v
    }

    /// Histogram zobrazeného obrazu z malej úrovne pyramídy (najviac ~65 000 bodov – chladne).
    fn histogram(&self) -> Option<[[u32; 64]; 3]> {
        let (s, uprava) = self.aktualna_s_upravou()?;
        let (_, _, d) = &**s.urovne.iter().find(|u| u.0 * u.1 <= 65_536).or(s.urovne.last())?;
        // živá úprava na GPU: malú úroveň upraví procesor (najviac ~65 000 bodov)
        let upravena;
        let d = match uprava {
            Some(u) => {
                upravena = upravene_body(d, u);
                &upravena
            }
            None => d,
        };
        let mut hist = [[0u32; 64]; 3];
        for b in d {
            for c in 0..3 {
                hist[c][b[c] as usize / 4] += 1;
            }
        }
        Some(hist)
    }

    /// Prvky pravého panela, ktoré už sú na Lupeni (V3 krok 2a–2c): Svetlo, Veľkosť (polia, reťaz, Zmenšiť)
    /// a panel orezania.
    fn na_lupeni(p: PrvokPanela) -> bool {
        matches!(
            p,
            PrvokPanela::Obnovit
                | PrvokPanela::Posuvnik(_)
                | PrvokPanela::Zmensit
                | PrvokPanela::Rozmer(_)
                | PrvokPanela::RozmerVyberu(_)
                | PrvokPanela::Retaz
                | PrvokPanela::Pomer(_)
                | PrvokPanela::NaSirku
                | PrvokPanela::NaVysku
                | PrvokPanela::OrezPotvrd
                | PrvokPanela::OrezZrus
                | PrvokPanela::Hviezda(_)
                | PrvokPanela::Kluc(_)
                | PrvokPanela::Odober(_)
                | PrvokPanela::Pridaj
                | PrvokPanela::Vstup
        )
    }

    /// V3: prvky pravého panela na Lupeni ([`Prehliadac::na_lupeni`]) – plocha zložená z rozloženia panela (miesta
    /// prvkov ostávajú), stavu prehliadača (hodnoty, vybrané a vypnuté prvky) a uloženého stavu Lupeňa. Pozadie
    /// kreslí panel; tlačidlá konajú pri stlačení ako lišta.
    fn plocha_panela(&self, r: &panel_uprav::Rozlozenie) -> Option<Plocha<PrvokPanela>> {
        let hranice = Obdlznik::novy(r.x, r.y, self.sirka as f32 - r.x, r.vyska);
        let mut p = Plocha::nova(hranice, Pozadie::Ziadne, self.mierka_ui);
        p.nastav_klik_pri_stlaceni(true);
        let suhrn = self.svetlo();
        let orez = self.orezanie.as_ref();
        let hodnotenie = self.hodnotenie_a_kluce().and_then(|m| m.0);
        let kluce = self.zobrazene_kluce();
        let ukazane =
            r.prvky.iter().filter(|(q, _)| matches!(q, PrvokPanela::Kluc(i) if *i != usize::MAX)).count();
        let mut prazdna = true;
        for &(pr, [x, y, mut w, h]) in r.prvky.iter().filter(|(p, _)| Self::na_lupeni(*p)) {
            let (tip, klaves) = pr.tip();
            let tlacidlo = |druh, ikona, text: Option<&str>, vybrane| Prvok::Tlacidlo {
                druh,
                ikona,
                text: text.map(str::to_string),
                tip: Some(tip.to_string()),
                klaves: klaves.map(str::to_string),
                vybrane,
                male: false,
            };
            let prvok = match pr {
                PrvokPanela::Posuvnik(s) => {
                    let hodnota = s.z(suhrn);
                    Prvok::Posuvnik {
                        meno: s.meno().to_string(),
                        hodnota: s.poloha(hodnota),
                        min: -1.0,
                        max: 1.0,
                        krok: 0.01,
                        od_stredu: true,
                        desatinne: 0,
                        jednotka: String::new(),
                        text: Some(s.text(hodnota)),
                        tip: Some(tip.to_string()),
                        klaves: klaves.map(str::to_string),
                    }
                }
                PrvokPanela::Obnovit => Prvok::odkaz("Obnoviť", Some(tip)),
                PrvokPanela::Zmensit => tlacidlo(Druh::Druhe, None, Some("Zmenšiť na polovicu"), false),
                PrvokPanela::Pomer(pm) => Prvok::Stitok {
                    vzorka: None,
                    text: panel_uprav::POMERY
                        .iter()
                        .find(|(q, _)| *q == pm)
                        .map_or("", |(_, t)| t)
                        .to_string(),
                    vybrany: orez.is_some_and(|o| o.pomer == pm),
                    tip: Some(tip.to_string()),
                },
                PrvokPanela::NaSirku | PrvokPanela::NaVysku => {
                    let vysku = pr == PrvokPanela::NaVysku;
                    let ik = if vysku { Ikona::NaVysku } else { Ikona::NaSirku };
                    let vybrane = self.prvok_panela_aktivny(pr) && orez.is_some_and(|o| o.na_vysku == vysku);
                    tlacidlo(Druh::Ikona, Some(ik), None, vybrane)
                }
                PrvokPanela::OrezPotvrd => tlacidlo(Druh::Hlavne, None, Some("Orezať"), false),
                // pomer strán ostáva vždy (informácia, kliknutie nič nerobí)
                PrvokPanela::Retaz => tlacidlo(Druh::Ikona, Some(Ikona::Retaz), None, true),
                PrvokPanela::Rozmer(strana) | PrvokPanela::RozmerVyberu(strana) => {
                    // číslo sa píše celé znova (písanie vedie prehliadač – `rozmer_vstup`)
                    let rozmer = match pr {
                        PrvokPanela::Rozmer(_) => self.aktualna().map(|s| (s.sirka, s.vyska)),
                        _ => orez.map(|o| {
                            let (_, _, w, h) = o.vysledok();
                            (w, h)
                        }),
                    };
                    let text = match &self.rozmer_vstup {
                        Some((q, t)) if *q == pr => t.clone(),
                        _ => rozmer
                            .map(|(w, h)| if strana == Strana::Sirka { w } else { h })
                            .map_or(String::new(), |v| v.to_string()),
                    };
                    Prvok::Pole {
                        meno: String::new(),
                        text,
                        jednotka: "bodov".into(),
                        len_cisla: true,
                        najviac_znakov: 5,
                    }
                }
                PrvokPanela::Hviezda(n) => Prvok::Hviezda {
                    n,
                    hodnota: hodnotenie.unwrap_or(0),
                    tip: Some(panel::tip_meta(PrvokMeta::Hviezda(n), hodnotenie)),
                },
                // slovo a × sú jeden štítok s odobratím (označený ako odobratie – kliknutie na × slovo odoberie)
                PrvokPanela::Odober(_) => continue,
                PrvokPanela::Kluc(usize::MAX) => {
                    Prvok::Popis(format!("+{}", kluce.len().saturating_sub(ukazane)))
                }
                PrvokPanela::Kluc(i) => {
                    let Some(k) = kluce.get(i) else { continue };
                    w += 24.0;
                    let slovo = Prvok::Slovo {
                        text: k.clone(),
                        tip: Some(panel::tip_meta(PrvokMeta::Kluc(i), hodnotenie)),
                        tip_odobrat: Some(panel::tip_meta(PrvokMeta::Odober(i), hodnotenie)),
                    };
                    let id = PrvokPanela::Odober(i);
                    p.pridaj_na(&self.pismo, id, slovo, Obdlznik::novy(x, y, w, h));
                    p.vypni(id, !self.prvok_panela_aktivny(id));
                    continue;
                }
                PrvokPanela::Pridaj => Prvok::Pridat {
                    text: "+ pridať".into(),
                    tip: Some(panel::tip_meta(PrvokMeta::Pridaj, hodnotenie)),
                },
                // písanie slova vedie prehliadač (`kluc_vstup`), Lupeň ho ukazuje
                PrvokPanela::Vstup => Prvok::Pole {
                    meno: String::new(),
                    text: self.kluc_vstup.clone().unwrap_or_default(),
                    jednotka: String::new(),
                    len_cisla: false,
                    najviac_znakov: 100,
                },
                _ => tlacidlo(Druh::Druhe, None, Some("Zrušiť"), false),
            };
            p.pridaj_na(&self.pismo, pr, prvok, Obdlznik::novy(x, y, w, h));
            p.vypni(pr, !self.prvok_panela_aktivny(pr));
            if let PrvokPanela::Hviezda(_) = pr {
                p.nastav_skupinu(pr, 1);
            }
            prazdna = false;
        }
        if prazdna {
            return None;
        }
        p.obnov_stav(self.stav_panela.clone());
        // zameranie Lupeňa zatiaľ len pri písaní rozmeru a kľúčového slova (klávesnica v paneli – krok 2 bod 5)
        let pise = self.rozmer_vstup.as_ref().map(|(q, _)| *q);
        p.zamer(pise.or(self.kluc_vstup.as_ref().map(|_| PrvokPanela::Vstup)));
        Some(p)
    }

    /// V3: vstup do prvkov panela na Lupeni; `None` = vstup patrí inam (iným prvkom panela). Okno posiela pri
    /// ťahaní posuny a pustenie ako pohyb bez tlačidla – tu sa preložia na polohu a pustenie pre Lupeň.
    fn vstup_lupena(&mut self, v: &Vstup, prekreslit: &mut bool) -> Option<bool> {
        let r = self.rozlozenie_uprav()?;
        let mut p = self.plocha_panela(&r)?;
        let pred = p.stav();
        let vstup = match *v {
            // pohyb bez tlačidla po stlačení = pustenie (okno ho posiela ako pohyb – `Vstup::Pusti` sa mení na `Mys`)
            Vstup::Mys { x, y } if pred.tahanie || pred.stlaceny.is_some() => {
                orchidea_lupen::Vstup::Pusti { x, y, tlacidlo: TlacidloMysi::Lave }
            }
            Vstup::Mys { x, y } if !self.napoveda => orchidea_lupen::Vstup::Pohyb { x, y },
            Vstup::Mys { .. } => orchidea_lupen::Vstup::Opustila,
            Vstup::Klik { x, y } if !self.napoveda => {
                self.mys_tahu = (x, y);
                orchidea_lupen::Vstup::Stlac { x, y, tlacidlo: TlacidloMysi::Lave }
            }
            Vstup::Tahaj { dx, dy } if pred.tahanie => {
                self.mys_tahu = (self.mys_tahu.0 + dx, self.mys_tahu.1 + dy);
                orchidea_lupen::Vstup::Pohyb { x: self.mys_tahu.0, y: self.mys_tahu.1 }
            }
            _ => return None,
        };
        // vstup patrí Lupeňu, ak je myš nad jeho prvkom alebo sa ťahá; stlačenie inde (pustenie po ťahaní okno
        // neoznámilo) ťahanie v Lupeni dokončí, ale patrí tomu, kde sa stlačilo (napr. Späť na lište)
        let stlacene_na = match vstup {
            orchidea_lupen::Vstup::Stlac { x, y, .. } => p.prvok_na(x, y),
            _ => None,
        };
        let jeho = match vstup {
            orchidea_lupen::Vstup::Stlac { .. } => stlacene_na.is_some(),
            orchidea_lupen::Vstup::Pohyb { x, y } | orchidea_lupen::Vstup::Pusti { x, y, .. } => {
                pred.tahanie || p.prvok_na(x, y).is_some()
            }
            _ => false,
        };
        let o = p.spracuj(vstup);
        self.stav_panela = p.stav();
        let mut zmena = self.stav_panela != pred;
        for a in o.akcie {
            zmena |= self.akcia_panela(a);
        }
        if !jeho {
            if zmena {
                self.zmena = true;
                *prekreslit = true;
            }
            return None;
        }
        // v sekcii Svetlo: iné prvky panela a lišta stratia zvýraznenie, kliknutie zruší písanie slova a rozmeru
        zmena |= self.pod_mysou_uprav.take().is_some() | self.pod_mysou.take().is_some();
        if let Vstup::Klik { .. } = v {
            self.klik_v_paneli = true;
            // kliknutie mimo poľa slova (a mimo „+ pridať“) písanie slova zruší
            if !matches!(stlacene_na, Some(PrvokPanela::Vstup | PrvokPanela::Pridaj)) {
                zmena |= self.kluc_vstup.take().is_some();
            }
            // kliknutie mimo poľa, do ktorého sa píše, písanie zruší
            if self.rozmer_vstup.as_ref().is_some_and(|(q, _)| Some(*q) != stlacene_na) {
                self.rozmer_vstup = None;
                zmena = true;
            }
        }
        if zmena {
            self.zmena = true;
            *prekreslit = true;
        }
        Some(zmena)
    }

    /// Ťahanie posuvníka v paneli, ktorého pustenie okno neoznámilo, sa dokončí (stlačenie inde – lišta).
    fn dokonci_tah_panela(&mut self) {
        if !self.stav_panela.tahanie {
            return;
        }
        let Some(mut p) = self.rozlozenie_uprav().and_then(|r| self.plocha_panela(&r)) else { return };
        let o = p.spracuj(orchidea_lupen::Vstup::Stlac { x: -1.0, y: -1.0, tlacidlo: TlacidloMysi::Lave });
        p.spracuj(orchidea_lupen::Vstup::Pusti { x: -1.0, y: -1.0, tlacidlo: TlacidloMysi::Lave });
        self.stav_panela = p.stav();
        for a in o.akcie {
            self.akcia_panela(a);
        }
    }

    /// Akcia Lupeňa v sekcii Svetlo: posuvník (začiatok ťahania so živým náhľadom, poloha, koniec) a Obnoviť.
    fn akcia_panela(&mut self, a: Akcia<PrvokPanela>) -> bool {
        match a {
            Akcia::Hodnota { id: PrvokPanela::Posuvnik(s), hodnota, koniec } => {
                if self.tah_posuvnika.is_none_or(|t| t.svetlo != s) {
                    self.tah_posuvnika = Some(TahPosuvnika {
                        svetlo: s,
                        poloha: hodnota,
                        zaklad: self.svetlo(),
                        pridany: false,
                    });
                    // V2: živý náhľad z hotového obrazu pred ťahaním (keď sa nič nepočíta na pozadí)
                    let i = self.aktualny;
                    let pocita = self.cakajuce.iter().any(|z| matches!(z, Ziadost::Uprav(j, _) if *j == i));
                    self.nahlad_tahu =
                        if pocita || koniec {
                            None
                        } else {
                            // nie z náhľadu, ktorý ešte upravuje GPU (čaká sa na plný výpočet)
                            self.aktualna_s_upravou()
                                .filter(|(_, u)| u.is_none())
                                .map(|(zaklad, _)| NahladTahu { i, zaklad, nahlad: None, uprava_gpu: None })
                        };
                }
                if let Some(t) = self.tah_posuvnika.as_mut() {
                    t.poloha = hodnota;
                }
                let zmena = self.nastav_posuvnik();
                if koniec {
                    self.tah_posuvnika = None;
                    self.koniec_nahladu_tahu();
                }
                self.zmena = true;
                zmena || koniec
            }
            Akcia::Klik(PrvokPanela::Obnovit) => {
                if self.svetlo_neutralne() {
                    return false;
                }
                self.historie.entry(self.aktualny).or_default().pridaj(Uprava::ObnovSvetlo);
                self.po_uprave();
                true
            }
            Akcia::Klik(PrvokPanela::Zmensit) => self.vstup(Vstup::Povel(Povel::Zmensit)),
            Akcia::Prepnute(PrvokPanela::Pomer(p), _) => self.vstup(Vstup::Povel(Povel::OrezPomer(p))),
            Akcia::Klik(q @ (PrvokPanela::NaSirku | PrvokPanela::NaVysku)) => {
                let na_vysku = self.orezanie.as_ref().is_some_and(|o| o.na_vysku);
                if na_vysku != (q == PrvokPanela::NaVysku) {
                    self.vstup(Vstup::Povel(Povel::OrezOtocPomer))
                } else {
                    false
                }
            }
            Akcia::Klik(PrvokPanela::OrezPotvrd) => self.vstup(Vstup::Povel(Povel::OrezPotvrd)),
            Akcia::ZacatePisanie(pole @ (PrvokPanela::Rozmer(_) | PrvokPanela::RozmerVyberu(_))) => {
                // písanie vedie prehliadač (číslo celé znova, Enter zmenší / nastaví výber)
                self.rozmer_vstup = Some((pole, String::new()));
                self.stav_panela.uprava = None;
                self.zmena = true;
                true
            }
            Akcia::Klik(PrvokPanela::OrezZrus) => self.vstup(Vstup::Povel(Povel::OrezZrus)),
            // hodnotenie (Lupeň už vybral nové: na nastavenom zruší) a kľúčové slová
            Akcia::Hodnota { id: PrvokPanela::Hviezda(_), hodnota, .. } => {
                self.polozky.get(self.aktualny).is_some()
                    && self.zmen(ZmenaFotky::Hodnotenie((hodnota as i8).clamp(-1, 5)))
            }
            Akcia::Klik(PrvokPanela::Odober(i)) => self.akcia_meta(PrvokMeta::Odober(i)),
            Akcia::Klik(PrvokPanela::Pridaj) => self.akcia_meta(PrvokMeta::Pridaj),
            Akcia::ZacatePisanie(PrvokPanela::Vstup) => {
                // písanie slova vedie prehliadač
                self.stav_panela.uprava = None;
                false
            }
            _ => false,
        }
    }

    /// Ťahaný posuvník na polohe od Lupeňa: jeden krok histórie s rozdielom od hodnoty pred ťahaním.
    fn nastav_posuvnik(&mut self) -> bool {
        let (Some(_), Some(t)) = (self.rozlozenie_uprav(), self.tah_posuvnika) else { return false };
        let s = t.svetlo;
        let nova = s.hodnota(t.poloha);
        let u = s.rozdiel(s.z(t.zaklad), nova);
        // bez zmeny hodnoty posuvníka voči stavu pred ťahaním (teplota je stav – poloha 0 nemusí byť bez zmeny)
        let neutralny = (nova - s.z(t.zaklad)).abs() < 1e-6;
        if neutralny && !t.pridany {
            return false;
        }
        let h = self.historie.entry(self.aktualny).or_default();
        if t.pridany {
            if h.aktivne().last() == Some(&u) {
                return false;
            }
            h.nahrad_posledny(u.clone());
        } else {
            h.pridaj(u.clone());
        }
        if let Some(t) = self.tah_posuvnika.as_mut() {
            t.pridany = true;
        }
        // V2: počas ťahania len náhľad z obrazu pred ťahaním (úrovne pyramídy na obrazovke), plný výpočet po pustení
        let z = self.nahlad_tahu.as_ref().filter(|n| n.i == self.aktualny).map(|n| self.mierka(&n.zaklad));
        let na_gpu = self.gpu.is_some();
        if let (Some(z), Some(n)) = (z, self.nahlad_tahu.as_mut()) {
            let zp = z * self.mierka_ui;
            let uprava = match u {
                _ if neutralny => None,
                Uprava::Bodova { jas, kontrast, gama } => {
                    Some(UpravaBodov::Tabulka(Box::new(upravy::tabulka_bodovej(jas, kontrast, gama))))
                }
                Uprava::Sytost { nasobok } => Some(UpravaBodov::Sytost(nasobok)),
                Uprava::Teplota { poloha } => {
                    // obraz pred ťahaním už má starú teplotu: náhľad = nová · stará⁻¹ (približne – presne po pustení)
                    let m = upravy::matica_teploty(poloha).unwrap_or(orchidea_farba::matica::JEDNOTKOVA);
                    let stara = upravy::matica_teploty(t.zaklad.4)
                        .and_then(|s| orchidea_farba::matica::inverzna(&s))
                        .unwrap_or(orchidea_farba::matica::JEDNOTKOVA);
                    let m = orchidea_farba::matica::nasob(&m, &stara);
                    Some(UpravaBodov::Matica(m.map(|r| r.map(|v| v as f32))))
                }
                _ => None,
            };
            // V3 krok 3: s GPU upraví body kernel zobrazenia – procesor úrovne pyramídy nepočíta
            let nahlad = match &uprava {
                Some(ub) if !na_gpu => Arc::new(n.zaklad.s_upravou(zp, ub)),
                _ => n.zaklad.clone(),
            };
            n.uprava_gpu = uprava.filter(|_| na_gpu);
            n.nahlad = Some((nahlad, zp));
            self.sprava = None;
            self.zmena = true;
            return true;
        }
        self.po_uprave();
        true
    }

    /// Koniec ťahania posuvníka so živým náhľadom: plný výpočet na pozadí; náhľad sa ukazuje, kým nepríde.
    fn koniec_nahladu_tahu(&mut self) {
        let Some(n) = self.nahlad_tahu.take() else { return };
        let Some((nahlad, zp)) = n.nahlad else { return };
        if n.i != self.aktualny {
            return;
        }
        self.po_uprave();
        if let Some(&g) = self.posledna_uprava.get(&n.i) {
            self.nahlad_do = Some((n.i, g, nahlad, zp, n.uprava_gpu));
        }
    }

    /// Uloží katalóg, ak sa v pamäti zmenil (pri zatvorení katalógu alebo okna).
    pub fn pri_zatvoreni(&mut self) {
        if self.katalog_zmeneny
            && let (Some(h), Some(s)) = (&self.herbar, &self.katalog_subor)
            && h.uloz(s).is_ok()
        {
            self.katalog_zmeneny = false;
        }
    }

    fn rozlozenie(&self) -> Vec<panel::Umiestnenie> {
        let prvky = if self.katalog {
            panel::KATALOG
        } else if self.orezanie.is_some() && !self.panel_uprav_viditelny() {
            // bez panela úprav: pomer strán, Orezať a Zrušiť na lište
            panel::OREZANIE
        } else {
            panel::PREHLIADAC
        };
        if !self.panel_viditelny() {
            return Vec::new();
        }
        let nazov = panel::sirka_nazvu(&self.pismo, &self.nazov_listy(), 220.0).max(80.0);
        panel::rozloz(prvky, &self.pismo, self.sirka, self.plocha().0, nazov)
    }

    /// Nastaví súbor katalógu fotografií (Herbár); načíta sa, až keď sa katalóg otvorí.
    pub fn nastav_katalog(&mut self, cesta: PathBuf) {
        self.katalog_subor = Some(cesta);
        self.herbar = None;
        self.zmena = true;
    }

    /// Okno vie ukázať dialógy „Otvoriť“ a výber priečinka (bez nich pridá katalóg otvorený priečinok).
    pub fn povol_dialogy(&mut self) {
        self.dialogy = true;
        self.zmena = true;
    }

    /// Vezme žiadosť o dialóg (okno ho ukáže a výsledok pošle ako `Vstup::Otvor`).
    pub fn vezmi_ziadost_okna(&mut self) -> Option<ZiadostOkna> {
        self.ziadost_okna.take()
    }

    /// Píše sa do poľa hľadania (okno má posielať znaky ako `Vstup::Znak`, nie ako povely)?
    pub fn pise(&self) -> bool {
        self.katalog || self.kluc_vstup.is_some() || self.rozmer_vstup.is_some()
    }

    /// Mriežka katalógu: (x začiatku, y začiatku, stĺpcov, celých riadkov).
    fn mriezka(&self) -> (usize, usize, usize, usize) {
        let y0 = self.hore() + HLADANIE;
        let udaje = if self.udaje_viditelne() { 24 } else { 0 };
        let meta = if self.riadok_meta() { panel::VYSKA_META } else { 0 };
        let h = self.vyska.saturating_sub(y0 + udaje + meta);
        let stlpcov = (self.sirka / DLAZDICA_W).max(1);
        let x0 = self.sirka.saturating_sub(stlpcov * DLAZDICA_W) / 2;
        (x0, y0, stlpcov, (h / DLAZDICA_H).max(1))
    }

    /// Vymení zoznam položiek; úpravy ostanú pri súboroch (podľa cesty).
    fn nastav_polozky(&mut self, nove: Vec<Polozka>, aktualny: usize) {
        let mut podla_cesty: HashMap<PathBuf, Historia> = HashMap::new();
        for (i, h) in self.historie.drain() {
            if let Some(p) = self.polozky.get(i) {
                podla_cesty.insert(p.cesta.clone(), h);
            }
        }
        self.polozky = nove;
        for (i, p) in self.polozky.iter().enumerate() {
            if let Some(h) = podla_cesty.remove(&p.cesta) {
                self.historie.insert(i, h);
            }
        }
        if let Ok(mut z) = self.zoznam_ciest.lock() {
            *z = self.polozky.iter().map(|p| p.cesta.clone()).collect();
        }
        self.aktualny = aktualny.min(self.polozky.len().saturating_sub(1));
        self.snimky.clear();
        self.nahlady.clear();
        self.upravene.clear();
        self.posledna_uprava.clear();
        self.oznaceny = None;
        self.rezim = Rezim::Jeden;
        self.miery = None;
        self.zmena = true;
    }

    /// Hľadá v katalógu podľa `dotaz` a výsledky dá do zoznamu.
    fn hladaj_v_katalogu(&mut self) {
        let Some(h) = &self.herbar else {
            self.nastav_polozky(Vec::new(), 0);
            self.zaznamy_vysledkov.clear();
            return;
        };
        let mut vysledky = Vec::new();
        let mut polozky = Vec::new();
        for i in h.hladaj_indexy(&self.dotaz) {
            if let Some(p) = h.zaznamy[i].polozka() {
                vysledky.push(i);
                polozky.push(p);
            }
        }
        // rovnaké výsledky (návrat z fotky) – výber ostane
        let rovnake = vysledky == self.zaznamy_vysledkov && polozky.len() == self.polozky.len();
        let vyber = if rovnake { self.aktualny } else { 0 };
        if !rovnake {
            self.nastav_polozky(polozky, 0);
            self.prvy_riadok = 0;
        }
        self.zaznamy_vysledkov = vysledky;
        self.aktualny = vyber;
        self.ukaz_vyber();
        self.zmena = true;
        self.naplanuj();
    }

    /// Posunie mriežku tak, aby bol vybraný záznam vidieť.
    fn ukaz_vyber(&mut self) {
        let (_, _, stlpcov, riadkov) = self.mriezka();
        let r = self.aktualny / stlpcov;
        if r < self.prvy_riadok {
            self.prvy_riadok = r;
        } else if r >= self.prvy_riadok + riadkov {
            self.prvy_riadok = r + 1 - riadkov;
        }
    }

    fn otvor_katalog(&mut self) {
        if self.predosle.is_none() {
            self.predosle = Some((self.polozky.clone(), self.aktualny, self.priecinok.clone()));
        }
        self.katalog = true;
        self.napoveda = false;
        self.prezentacia = None;
        self.pod_mysou = None;
        if self.herbar.is_none()
            && let Some(c) = self.katalog_subor.clone()
        {
            self.posli(Ziadost::Katalog(UlohaKatalogu::Nacitaj(c)));
        }
        self.hladaj_v_katalogu();
    }

    /// Zavrie katalóg a vráti zoznam priečinka spred otvorenia.
    fn zavri_katalog(&mut self) {
        self.pri_zatvoreni();
        self.katalog = false;
        self.pod_mysou = None;
        if let Some((polozky, aktualny, priecinok)) = self.predosle.take() {
            self.nastav_polozky(polozky, aktualny);
            self.priecinok = priecinok;
        }
        self.zaznamy_vysledkov.clear();
        self.prisposob();
        self.naplanuj();
    }

    /// Otvorí vybranú fotku z výsledkov (zoznam ostane – listuje sa vo výsledkoch).
    fn otvor_vysledok(&mut self, i: usize) {
        if i >= self.polozky.len() {
            return;
        }
        self.katalog = false;
        self.pod_mysou = None;
        self.aktualny = i;
        self.prisposob();
        self.naplanuj();
    }

    /// Priečinok, ktorý tlačidlo „Pridať priečinok“ pridá do katalógu.
    fn priecinok_na_pridanie(&self) -> Option<PathBuf> {
        self.predosle.as_ref().and_then(|p| p.2.clone()).or_else(|| self.priecinok.clone())
    }

    fn katalog_pracuje(&self) -> bool {
        self.cakajuce.iter().any(|z| matches!(z, Ziadost::Katalog(..)))
    }

    /// Urobí povel tlačidla panela niečo? (Neaktívne tlačidlá sú sivé.)
    fn povel_aktivny(&self, p: Povel) -> bool {
        let obraz = self.aktualna().is_some();
        let h = self.historie.get(&self.aktualny);
        match p {
            Povel::Katalog => self.katalog_subor.is_some(),
            Povel::KatalogPridaj => {
                self.katalog_subor.is_some()
                    && !self.katalog_pracuje()
                    && (self.dialogy || self.priecinok_na_pridanie().is_some())
            }
            Povel::Otvorit => self.dialogy,
            Povel::Hodnotenie(_) | Povel::PridajKluc => obraz || (self.katalog && !self.polozky.is_empty()),
            Povel::KatalogObnov => {
                !self.katalog_pracuje() && self.herbar.as_ref().is_some_and(|h| !h.priecinky.is_empty())
            }
            Povel::Spat => h.is_some_and(|h| h.moze_spat()),
            Povel::Znova => h.is_some_and(|h| h.moze_znova()),
            Povel::Ulozit => obraz && h.is_some_and(|h| !h.aktivne().is_empty()),
            Povel::Rezim => self.oznaceny.is_some() && self.polozky.len() > 1,
            Povel::Prezentacia => !self.polozky.is_empty(),
            Povel::Napoveda | Povel::Nastavenia => true,
            Povel::DoKosa => {
                obraz
                    && !self.katalog
                    && self.prezentacia.is_none()
                    && self.orezanie.is_none()
                    && self.priecinok.is_some()
            }
            Povel::OrezPomer(_) | Povel::OrezOtocPomer | Povel::OrezZrus => self.orezanie.is_some(),
            Povel::OrezPotvrd => self.orezanie.as_ref().is_some_and(|o| !o.cely_obraz()),
            _ => obraz,
        }
    }

    /// Stred tlačidla panela podľa mena (na skúšky a samotest okna).
    ///
    /// Pravý panel úprav: `obnovit_svetlo`, `zmensit`, posuvníky `jas`, `kontrast`, `gama` (stred) a `jas_viac`,
    /// `jas_menej`, … – bod na stope o jeden krok klávesu od súčasnej hodnoty (kliknutie = ako kláves).
    pub fn tlacidlo(&self, id: &str) -> Option<(f32, f32)> {
        if self.karta_nastaveni.is_some() {
            return nastavenia::rozloz(&self.pismo, self.sirka as f32, self.vyska as f32).stred(id);
        }
        if let Some(b) = panel::stred_tlacidla(&self.rozlozenie(), id) {
            return Some(b);
        }
        if let Some((_, _, [x, y, w, h])) = self.prvky_priblizenia().into_iter().find(|(i, ..)| *i == id) {
            return Some((x + w / 2.0, y + h / 2.0));
        }
        let r = self.rozlozenie_uprav()?;
        if let Some((p, _)) = r.prvky.iter().find(|(p, _)| p.id() == id) {
            return r.stred(*p);
        }
        let (meno, viac) = id.rsplit_once('_')?;
        let viac = match viac {
            "viac" => true,
            "menej" => false,
            _ => return None,
        };
        let s = Svetlo::VSETKY.into_iter().find(|s| PrvokPanela::Posuvnik(*s).id() == meno)?;
        r.bod_polohy(s, s.poloha(s.krok(s.z(self.svetlo()), viac)))
    }

    /// Esc: zavrie nápovedu alebo prezentáciu; vráti `false`, ak nie je čo zavrieť (okno sa má zavrieť).
    /// Téma vzhľadu z nastavení.
    pub fn tema(&self) -> &'static Tema {
        self.nastavenia.tema
    }

    pub fn nastavenia(&self) -> &Nastavenia {
        &self.nastavenia
    }

    /// Súbor nastavení (okno ho určí podľa systému): načíta zapamätanú voľbu, zmeny sa doň zapíšu.
    pub fn nastav_subor_nastaveni(&mut self, cesta: PathBuf) {
        self.nastavenia = Nastavenia::nacitaj(&cesta);
        self.subor_nastaveni = Some(cesta);
        self.zmena = true;
    }

    /// Otvorená karta nastavení.
    pub fn karta_nastaveni(&self) -> bool {
        self.karta_nastaveni.is_some()
    }

    fn zavri_nastavenia(&mut self) {
        self.karta_nastaveni = None;
        self.chyba_nastaveni = None;
        self.zmena = true;
    }

    /// Zmení nastavenie a zapamätá ho (chyba zápisu sa ukáže na karte, voľba platí do zatvorenia programu).
    fn zmen_nastavenie(&mut self, v: Volba) {
        if v == Volba::Zavriet {
            self.zavri_nastavenia();
            return;
        }
        if self.nastavenia.nastav(v) {
            self.chyba_nastaveni = match &self.subor_nastaveni {
                Some(c) => self.nastavenia.uloz(c).err().map(|e| e.to_string()),
                None => None,
            };
        }
        self.zmena = true;
    }

    /// Vstup pri otvorenej karte nastavení (karta je modálna – iné vstupy okrem veľkosti okna, otvorenia súboru
    /// a časovača zachytí). Bez karty otvorí kartu povel Nastavenia.
    fn vstup_nastaveni(&mut self, v: &Vstup) -> Option<bool> {
        if self.karta_nastaveni.is_none() {
            if *v == Vstup::Povel(Povel::Nastavenia) && self.orezanie.is_none() && self.prezentacia.is_none()
            {
                // zameranie na vybranej téme, rámik až po klávesnici
                let tema = Volba::v_riadku(0, self.nastavenia.vybrana(0));
                self.karta_nastaveni = Some(StavPlochy { zamerany: Some(tema), ..StavPlochy::default() });
                self.napoveda = false;
                self.kluc_vstup = None;
                self.rozmer_vstup = None;
                self.pod_mysou = None;
                self.zmena = true;
                return Some(true);
            }
            return None;
        }
        let karta = nastavenia::rozloz(&self.pismo, self.sirka as f32, self.vyska as f32);
        let klaves = |k| orchidea_lupen::Vstup::Klaves { klaves: k, mod_: Default::default() };
        let vstup = match *v {
            Vstup::Velkost { .. } | Vstup::Otvor(_) | Vstup::Tik => return None,
            Vstup::Povel(Povel::Nastavenia | Povel::OrezPotvrd) | Vstup::Znak('\r') => {
                self.zavri_nastavenia();
                return Some(true);
            }
            Vstup::Klik { x, y } if !karta.obsahuje(x, y) => {
                self.zavri_nastavenia();
                return Some(true);
            }
            // riadky sú skupiny volieb: hore a dole po riadkoch, vľavo a vpravo voľba v riadku
            Vstup::Povel(Povel::Hore) => klaves(Klaves::Hore),
            Vstup::Povel(Povel::Dole) => klaves(Klaves::Dole),
            Vstup::Povel(Povel::Dalsi) => klaves(Klaves::Vpravo),
            Vstup::Povel(Povel::Predosly) => klaves(Klaves::Vlavo),
            Vstup::Klik { x, y } => orchidea_lupen::Vstup::Stlac { x, y, tlacidlo: TlacidloMysi::Lave },
            Vstup::Mys { x, y } => orchidea_lupen::Vstup::Pohyb { x, y },
            _ => return Some(false),
        };
        let mut p = self.plocha_nastaveni(&karta);
        let mut akcie = p.spracuj(vstup).akcie;
        if let Vstup::Klik { x, y } = *v {
            // karta koná pri stlačení; pustenie sa pošle hneď (ako lišta)
            akcie
                .extend(p.spracuj(orchidea_lupen::Vstup::Pusti { x, y, tlacidlo: TlacidloMysi::Lave }).akcie);
        }
        let stav = p.stav();
        let mut zmena = self.karta_nastaveni.as_ref() != Some(&stav);
        self.karta_nastaveni = Some(stav);
        for a in akcie {
            match a {
                // voľba v riadku (kliknutie na už vybranú nič nemení – voľba ostáva)
                Akcia::Prepnute(volba, true) | Akcia::Klik(volba) => {
                    self.zmen_nastavenie(volba);
                    zmena = true;
                }
                _ => {}
            }
        }
        if zmena {
            self.zmena = true;
        }
        Some(zmena)
    }

    /// V3: voľby karty nastavení na Lupeni – miesta z `nastavenia::rozloz`; každý riadok je skupina volieb, téma
    /// so vzorkou farieb, Zavrieť; prvky na vyššej vrstve (karta). Pozadie, nadpisy a poznámku kreslí karta.
    fn plocha_nastaveni(&self, karta: &nastavenia::Karta) -> Plocha<Volba> {
        let hranice = Obdlznik::novy(karta.x, karta.y, karta.w, karta.h);
        let mut p = Plocha::nova(hranice, Pozadie::Ziadne, self.mierka_ui);
        p.nastav_klik_pri_stlaceni(true);
        p.nastav_vyssiu_vrstvu(true);
        for u in &karta.prvky {
            let prvok = match u.volba {
                Volba::Zavriet => Prvok::tlacidlo(&u.volba.text(), false),
                v => Prvok::Stitok {
                    text: v.text(),
                    vybrany: v.riadok().is_some_and(|r| Volba::v_riadku(r, self.nastavenia.vybrana(r)) == v),
                    tip: None,
                    vzorka: match v {
                        Volba::Tema(i) => TEMY.get(i).map(|t| (t.plocha, t.akcent)),
                        _ => None,
                    },
                },
            };
            p.pridaj_na(&self.pismo, u.volba, prvok, Obdlznik::novy(u.x, u.y, u.w, u.h));
            if let Some(r) = u.volba.riadok() {
                p.nastav_skupinu(u.volba, r as u32);
            }
        }
        if let Some(s) = &self.karta_nastaveni {
            p.obnov_stav(s.clone());
        }
        p
    }

    /// Otvorená karta potvrdenia presunu do koša.
    pub fn karta_kosa(&self) -> bool {
        self.karta_kosa.is_some()
    }

    /// Tvar kurzora myši, ktorý má okno ukázať: pri orezaní podľa časti výberu pod myšou (okraj, roh, posun, nový
    /// výber), inak šípka. Mení sa len pri vstupe `Mys` – okno sa pýta po ňom.
    pub fn kurzor(&self) -> Kurzor {
        if self.orezanie.is_some() && self.karta_kosa.is_none() {
            self.kurzor_orezania
        } else {
            Kurzor::Sipka
        }
    }

    /// Kôš na skúšky a samotest (inak kôš systému).
    #[cfg(all(unix, not(target_os = "android")))]
    pub fn nastav_kos(&mut self, priecinok: PathBuf) {
        self.kos_priecinok = Some(priecinok);
    }

    fn do_kosa(&self, cesta: &Path) -> std::io::Result<()> {
        #[cfg(all(unix, not(target_os = "android")))]
        if let Some(k) = &self.kos_priecinok {
            return crate::kos::unix::do_kosa(cesta, k);
        }
        crate::kos::do_kosa(cesta)
    }

    /// Presunie aktuálnu fotku a súbory XMP vedľa nej do koša; otvorí ďalšiu (pri poslednej predošlú).
    fn presun_do_kosa(&mut self) {
        let Some(foto) = self.polozky.get(self.aktualny).map(|p| p.cesta.clone()) else { return };
        let dalsia = self
            .polozky
            .get(self.aktualny + 1)
            .or_else(|| self.aktualny.checked_sub(1).and_then(|i| self.polozky.get(i)))
            .map(|p| p.cesta.clone());
        for s in crate::kos::subory_fotky(&foto) {
            if let Err(e) = self.do_kosa(&s) {
                let meno = s.file_name().map(|m| m.to_string_lossy().into_owned()).unwrap_or_default();
                self.sprava = Some(format!("Do koša sa nepresunulo ({meno}): {e}"));
                self.zmena = true;
                return;
            }
        }
        let meno = foto.file_name().map(|m| m.to_string_lossy().into_owned()).unwrap_or_default();
        match dalsia {
            Some(d) => self.otvor(&d),
            None => {
                // posledná fotka priečinka: prázdny zoznam
                self.polozky.clear();
                self.aktualny = 0;
                self.snimky.clear();
                self.nahlady.clear();
                self.historie.clear();
                self.upravene.clear();
                self.oznaceny = None;
            }
        }
        self.sprava = Some(format!("Presunuté do koša: {meno}"));
        self.zmena = true;
    }

    /// Vstup pri karte potvrdenia presunu do koša (modálna); bez karty ju otvorí povel DoKosa.
    fn vstup_kosa(&mut self, v: &Vstup) -> Option<bool> {
        let Some((presunut, pod_mysou)) = self.karta_kosa else {
            if *v == Vstup::Povel(Povel::DoKosa) && self.povel_aktivny(Povel::DoKosa) {
                self.karta_kosa = Some((false, None));
                self.napoveda = false;
                self.kluc_vstup = None;
                self.rozmer_vstup = None;
                self.zmena = true;
                return Some(true);
            }
            return None;
        };
        let karta = crate::kos::rozloz(&self.pismo, self.sirka as f32, self.vyska as f32);
        let r = match v {
            Vstup::Velkost { .. } | Vstup::Tik => return None,
            Vstup::Povel(Povel::Dalsi | Povel::Predosly) => {
                self.karta_kosa = Some((!presunut, pod_mysou));
                true
            }
            Vstup::Povel(Povel::OrezPotvrd) | Vstup::Znak('\r') => {
                self.karta_kosa = None;
                if presunut {
                    self.presun_do_kosa();
                }
                true
            }
            Vstup::Povel(Povel::DoKosa) => {
                self.karta_kosa = None;
                true
            }
            Vstup::Klik { x, y } => {
                match karta.na_bode(*x, *y) {
                    Some(true) => {
                        self.karta_kosa = None;
                        self.presun_do_kosa();
                    }
                    Some(false) => self.karta_kosa = None,
                    None if !karta.obsahuje(*x, *y) => self.karta_kosa = None,
                    None => return Some(false),
                }
                true
            }
            Vstup::Mys { x, y } => {
                let nove = karta.na_bode(*x, *y);
                if nove == pod_mysou {
                    return Some(false);
                }
                self.karta_kosa = Some((presunut, nove));
                true
            }
            _ => false,
        };
        self.zmena |= r;
        Some(r)
    }

    pub fn esc(&mut self) -> bool {
        if self.karta_nastaveni.is_some() {
            self.zavri_nastavenia();
            return true;
        }
        if self.karta_kosa.take().is_some() {
            self.zmena = true;
            return true;
        }
        // najprv písanie rozmeru (aj pri orezaní – Esc zruší len písanie)
        if self.rozmer_vstup.take().is_some() {
            self.zmena = true;
            return true;
        }
        if self.orezanie.take().is_some() {
            self.zmena = true;
            true
        } else if self.napoveda {
            self.napoveda = false;
            self.zmena = true;
            true
        } else if self.kluc_vstup.is_some() {
            self.kluc_vstup = None;
            self.zmena = true;
            true
        } else if self.katalog {
            self.zavri_katalog();
            true
        } else if self.prezentacia.is_some() {
            self.vstup(Vstup::Povel(Povel::Prezentacia));
            true
        } else {
            false
        }
    }

    fn viditelne_nahlady(&self) -> (usize, usize) {
        let n = self.polozky.len();
        let vidno = (self.plocha().0 / PAS).max(1) + 2;
        let od = self.aktualny.saturating_sub(vidno / 2);
        (od, (od + vidno).min(n))
    }

    fn mierka(&self, s: &Snimka) -> f32 {
        let (w, h) = self.plocha();
        self.priblizenie.unwrap_or_else(|| {
            (w as f32 / s.sirka as f32).min(h as f32 / s.vyska as f32).min(1.0 / self.mierka_ui)
        })
    }

    fn aktualna(&self) -> Option<Arc<Snimka>> {
        self.aktualna_s_upravou().map(|(s, _)| s)
    }

    /// Zobrazená snímka a živá úprava, ktorú pri kreslení ešte urobí kernel na GPU (V3 krok 3; bez GPU vždy `None`
    /// – náhľad má upravené úrovne pyramídy).
    fn aktualna_s_upravou(&self) -> Option<(Arc<Snimka>, Option<&UpravaBodov>)> {
        // V2: živý náhľad počas ťahania posuvníka a po pustení, kým nepríde plný výpočet tej istej generácie
        if let Some(n) = self.nahlad_tahu.as_ref().filter(|n| n.i == self.aktualny)
            && let Some((s, _)) = &n.nahlad
        {
            return Some((s.clone(), n.uprava_gpu.as_ref()));
        }
        // po pustení, kým nepríde plný výpočet – len pri mierke, pre ktorú má náhľad upravené úrovne (úpravu na GPU
        // kernel urobí na každej úrovni)
        if let Some((i, g, s, zp, u)) = &self.nahlad_do
            && *i == self.aktualny
            && self.posledna_uprava.get(i) == Some(g)
            && self.upravene.get(i).is_none_or(|u| u.0 != *g)
            && (u.is_some() || s.uroven(self.mierka(s) * self.mierka_ui) >= s.uroven(*zp))
        {
            return Some((s.clone(), u.as_ref()));
        }
        if self.historie.get(&self.aktualny).is_some_and(|h| !h.aktivne().is_empty())
            && let Some((_, s)) = self.upravene.get(&self.aktualny)
        {
            return Some((s.clone(), None));
        }
        self.snimky.get(&self.aktualny).and_then(|r| r.as_ref().ok().cloned()).map(|s| (s, None))
    }

    /// Po zmene histórie: naplánuje náhľad úprav na pozadí.
    fn po_uprave(&mut self) {
        let i = self.aktualny;
        let kroky = self.historie.get(&i).map(Historia::ucinne).unwrap_or_default();
        self.sprava = None;
        self.zmena = true;
        if kroky.is_empty() {
            self.upravene.remove(&i);
            self.posledna_uprava.remove(&i);
            self.nahlad_do = None;
            return;
        }
        self.generacia += 1;
        let g = self.generacia;
        self.posledna_uprava.insert(i, g);
        if let Ok(mut u) = self.ulohy.lock() {
            u.insert(g, kroky);
        }
        // staršie čakajúce náhľady toho istého obrazu sa nepočítajú (ťahanie posuvníka – chladne)
        if let Ok(mut f) = self.front.ziadosti.lock() {
            f.0.retain(|z| !matches!(z, Ziadost::Uprav(j, _) if *j == i));
        }
        self.cakajuce.retain(|z| !matches!(z, Ziadost::Uprav(j, _) if *j == i));
        self.posli(Ziadost::Uprav(i, g));
    }

    fn posli(&mut self, z: Ziadost) {
        if let Ok(mut f) = self.front.ziadosti.lock() {
            // úpravy majú prednosť (používateľ čaká na výsledok)
            f.0.push_front(z.clone());
            self.cakajuce.insert(z);
        }
        self.front.signal.notify_one();
    }

    /// Zobrazený výrez v súradniciach obrazu (ak nie je vidno celý obraz).
    fn zobrazeny_vyrez(&self, s: &Snimka) -> Option<(usize, usize, usize, usize)> {
        let (w, h) = self.plocha();
        let z = self.mierka(s);
        let ox = w as f32 / 2.0 + self.posun.0 - s.sirka as f32 * z / 2.0;
        let oy = h as f32 / 2.0 + self.posun.1 - s.vyska as f32 * z / 2.0;
        let x0 = ((-ox) / z).max(0.0).floor() as usize;
        let y0 = ((-oy) / z).max(0.0).floor() as usize;
        let x1 = (((w as f32 - ox) / z).ceil().max(0.0) as usize).min(s.sirka);
        let y1 = (((h as f32 - oy) / z).ceil().max(0.0) as usize).min(s.vyska);
        (x1 > x0 && y1 > y0 && (x0, y0, x1, y1) != (0, 0, s.sirka, s.vyska)).then_some((
            x0,
            y0,
            x1 - x0,
            y1 - y0,
        ))
    }

    /// Zapne režim orezania: výber = zobrazený výrez (ak je obraz priblížený), inak celý obraz.
    fn zacni_orezanie(&mut self) {
        let Some(s) = self.aktualna() else { return };
        let vyrez = self.zobrazeny_vyrez(&s);
        let mriezka = self.mriezka_bezstratovo();
        self.orezanie = Some(Orezanie::novy(s.sirka, s.vyska, vyrez, mriezka));
        self.sprava = None;
        self.zmena = true;
    }

    /// Dá sa ťahaním nakresliť výber? (jeden obraz, nie porovnanie ani prezentácia)
    fn mozno_kreslit_vyber(&self) -> bool {
        let porovnanie = self.oznaceny.is_some() && self.rezim != Rezim::Jeden;
        !porovnanie && self.prezentacia.is_none() && !self.napoveda && self.aktualna().is_some()
    }

    /// Prvé ťahanie po stlačení na obraze: nový výber od bodu stlačenia (aj bez režimu orezania).
    fn zacni_kreslenie(&mut self) {
        let Some((x, y)) = self.vyber_od.take() else { return };
        let Some(s) = self.aktualna() else { return };
        let z = self.mierka(&s);
        let (w, h) = self.plocha();
        let ox = w as f32 / 2.0 + self.posun.0 - s.sirka as f32 * z / 2.0;
        let oy = h as f32 / 2.0 + self.posun.1 - s.vyska as f32 * z / 2.0;
        let (bx, by) = ((x - ox) / z, (y - self.hore() as f32 - oy) / z);
        match self.orezanie.as_mut() {
            Some(o) => o.nakresli_od(bx, by),
            None => {
                let m = self.mriezka_bezstratovo();
                self.orezanie = Some(Orezanie::nakreslene(s.sirka, s.vyska, bx, by, m));
                self.sprava = None;
            }
        }
        self.orez_kurzor = (x, y);
        self.zmena = true;
    }

    /// Mriežka bezstratového orezania aktuálneho JPEG (len ak doterajšie úpravy sú geometrické a bez orezania).
    fn mriezka_bezstratovo(&self) -> Option<Mriezka> {
        use std::io::Read;
        let t = match self.historie.get(&self.aktualny).map(|h| h.bezstratova()) {
            None => Transformacia::Ziadna,
            Some(Some((t, None))) => t,
            _ => return None,
        };
        let cesta = &self.polozky.get(self.aktualny)?.cesta;
        // stačí hlavička (Exif s natočením a SOF)
        let mut d = Vec::new();
        std::fs::File::open(cesta).ok()?.take(1 << 20).read_to_end(&mut d).ok()?;
        if orchidea_formaty::rozpoznaj(&d) != Some(orchidea_formaty::Format::Jpeg) {
            return None;
        }
        let n = orchidea_formaty::citaj_popis(&d, &Limity::default()).map_or(1, |p| p.metadata.natocenie);
        bezstratovo::mriezka(&d, Transformacia::z_natocenia(n).potom(t))
    }

    /// Potvrdí orezanie (Enter, tlačidlo Orezať); výber celého obrazu nič neoreže.
    fn potvrd_orezanie(&mut self) -> bool {
        let Some(o) = self.orezanie.take() else { return false };
        self.zmena = true;
        if o.cely_obraz() {
            return true;
        }
        let (x, y, sirka, vyska) = o.vysledok();
        self.historie.entry(self.aktualny).or_default().pridaj(Uprava::Orez { x, y, sirka, vyska });
        self.prisposob();
        self.po_uprave();
        true
    }

    /// Vstup v režime orezania; `None` = spracuje sa ako obvykle (panel, priblíženie …).
    fn vstup_orezania(&mut self, v: &Vstup) -> Option<bool> {
        let s = self.aktualna()?;
        let z = self.mierka(&s);
        let (w, h) = self.plocha();
        let hore = self.hore() as f32;
        let ox = w as f32 / 2.0 + self.posun.0 - s.sirka as f32 * z / 2.0;
        let oy = h as f32 / 2.0 + self.posun.1 - s.vyska as f32 * z / 2.0;
        let do_obrazu = |x: f32, y: f32| ((x - ox) / z, (y - hore - oy) / z);
        // úchop 8 bodov obrazovky
        let tolerancia = 8.0 / z;
        let v_ploche = |y: f32| y >= hore && y < hore + h as f32;
        match v {
            Vstup::Povel(p) => match p {
                Povel::Orezat | Povel::OrezPotvrd => Some(self.potvrd_orezanie()),
                Povel::OrezZrus => {
                    self.orezanie = None;
                    self.zmena = true;
                    Some(true)
                }
                Povel::OrezPomer(pomer) => {
                    self.orezanie.as_mut()?.nastav_pomer(*pomer);
                    self.zmena = true;
                    Some(true)
                }
                Povel::OrezOtocPomer => {
                    self.orezanie.as_mut()?.otoc_pomer();
                    self.zmena = true;
                    Some(true)
                }
                // Uložiť: najprv orezať na výber, potom uložiť
                Povel::Ulozit => {
                    self.potvrd_orezanie();
                    None
                }
                Povel::Napoveda
                | Povel::Panel
                | Povel::Priblizit
                | Povel::Oddialit
                | Povel::Prisposobit
                | Povel::Skutocna
                | Povel::Udaje
                | Povel::Pas => None,
                // iný povel (ďalší obraz, otočenie …) orezanie zruší
                _ => {
                    self.orezanie = None;
                    self.zmena = true;
                    None
                }
            },
            Vstup::Klik { x, y } if v_ploche(*y) && !self.napoveda => {
                let (bx, by) = do_obrazu(*x, *y);
                self.orez_kurzor = (*x, *y);
                self.klik_v_paneli = false;
                // mimo výberu: ťahaním sa nakreslí nový, samotné kliknutie výber zruší
                if !self.orezanie.as_mut()?.zacni(bx, by, tolerancia) {
                    self.vyber_od = Some((*x, *y));
                }
                self.zmena = true;
                Some(true)
            }
            Vstup::Klik { .. } => {
                self.orezanie.as_mut()?.pusti();
                None
            }
            Vstup::Tahaj { dx, dy } if self.orezanie.as_ref().is_some_and(Orezanie::taha) => {
                self.orez_kurzor = (self.orez_kurzor.0 + dx, self.orez_kurzor.1 + dy);
                let (bx, by) = do_obrazu(self.orez_kurzor.0, self.orez_kurzor.1);
                let zmena = self.orezanie.as_mut()?.tahaj(bx, by);
                self.zmena |= zmena;
                Some(zmena)
            }
            Vstup::Mys { x, y } => {
                // kliknutie mimo výberu bez ťahania = zrušiť výber
                if self.vyber_od.take().is_some() {
                    self.orezanie = None;
                    self.zmena = true;
                    return None;
                }
                // pohyb bez tlačidla = ťahanie skončilo; zvýrazní sa časť výberu pod myšou
                let nove = if v_ploche(*y) {
                    let (bx, by) = do_obrazu(*x, *y);
                    self.orezanie.as_ref()?.uchop_na(bx, by, tolerancia)
                } else {
                    None
                };
                self.kurzor_orezania = if v_ploche(*y) { Kurzor::pre_uchop(nove) } else { Kurzor::Sipka };
                let o = self.orezanie.as_mut()?;
                o.pusti();
                if nove != o.pod_mysou {
                    o.pod_mysou = nove;
                    self.zmena = true;
                }
                None
            }
            Vstup::Otvor(_) => {
                self.orezanie = None;
                self.vyber_od = None;
                None
            }
            _ => None,
        }
    }

    /// Spracuje vstup; vráti, či treba prekresliť.
    pub fn vstup(&mut self, v: Vstup) -> bool {
        // pustenie tlačidla = pohyb bez tlačidla v tom bode (skončí ťahanie, spustí plný výpočet po posuvníku)
        let v = match v {
            Vstup::Pusti { x, y } => Vstup::Mys { x, y },
            v => v,
        };
        // V2: živý náhľad posuvníka platí len počas ťahania – iný vstup (pustenie a pohyb, kláves, priblíženie…)
        // spustí plný výpočet (náhľad má upravené len úrovne pyramídy pre súčasnú mierku)
        if self.nahlad_tahu.is_some() && !matches!(v, Vstup::Tahaj { .. }) {
            self.koniec_nahladu_tahu();
        }
        if let Vstup::Mierka(m) = v {
            return self.nastav_rozmer(self.px, m);
        }
        let pred = self.polozky.get(self.aktualny).map(|p| p.cesta.clone());
        let mut prekreslit = false;
        if let Vstup::Mys { y, .. } = &v
            && !self.v_meta(*y)
            && self.stav_meta.pod_mysou.take().is_some()
        {
            self.zmena = true;
            prekreslit = true;
        }
        if let Some(r) = self.vstup_nastaveni(&v) {
            return r;
        }
        if let Some(r) = self.vstup_kosa(&v) {
            return r;
        }
        if let Some(r) = self.vstup_listy(&v) {
            return r || prekreslit;
        }
        if let Some(r) = self.vstup_priblizenia(&v) {
            return r || prekreslit;
        }
        let r = match self.vstup_panela_uprav(&v, &mut prekreslit).or_else(|| self.vstup_meta(&v)) {
            Some(r) => r,
            None if self.katalog => self.vstup_katalogu(v),
            None => self.vstup_prehliadaca(v),
        };
        // iná fotka: písanie slova a chyba zápisu sa zrušia
        if self.polozky.get(self.aktualny).map(|p| &p.cesta) != pred.as_ref() {
            self.kluc_vstup = None;
            self.rozmer_vstup = None;
            self.chyba_xmp = None;
            self.stav_meta = StavPlochy::default();
        }
        r || prekreslit
    }

    fn vstup_prehliadaca(&mut self, v: Vstup) -> bool {
        if let Vstup::Tahaj { dx, dy } = v
            && (dx != 0.0 || dy != 0.0)
            && self.vyber_od.is_some()
            && self.mozno_kreslit_vyber()
        {
            self.zacni_kreslenie();
        }
        if self.orezanie.is_some()
            && let Some(r) = self.vstup_orezania(&v)
        {
            return r;
        }
        let n = self.polozky.len();
        let povodny = self.aktualny;
        match v {
            // mierku a pustenie (ako pohyb) vybaví `vstup` skôr
            Vstup::Znak(_) | Vstup::Mierka(_) | Vstup::Pusti { .. } => return false,
            Vstup::Otvor(c) => {
                self.predosle = None;
                self.zaznamy_vysledkov.clear();
                // nové otvorenie: hodnotenia a kľúčové slová sa prečítajú znova (mohol ich zmeniť iný program)
                let cakajuce: Vec<PathBuf> = self
                    .cakajuce
                    .iter()
                    .filter_map(|q| match q {
                        Ziadost::ZapisXmp(d, _) => Some(d.clone()),
                        _ => None,
                    })
                    .collect();
                self.meta.retain(|c, _| cakajuce.contains(c));
                self.otvor(&c);
            }
            Vstup::Tik => {
                if self.casovac().is_none() || n == 0 {
                    return false;
                }
                // ďalší obraz je už načítaný vopred – pri tiku sa len prekreslí
                self.aktualny = (self.aktualny + 1) % n;
            }
            Vstup::Velkost { sirka, vyska } => {
                if !self.nastav_rozmer((sirka, vyska), self.mierka_ui) {
                    return false;
                }
            }
            Vstup::Povel(p) => match p {
                Povel::Dalsi if n > 0 => self.aktualny = (self.aktualny + 1) % n,
                Povel::Predosly if n > 0 => self.aktualny = (self.aktualny + n - 1) % n,
                Povel::Prvy => self.aktualny = 0,
                Povel::Posledny => self.aktualny = n.saturating_sub(1),
                Povel::Priblizit | Povel::Oddialit => {
                    let (w, h) = self.plocha();
                    let k = if p == Povel::Priblizit { 1.0 } else { -1.0 };
                    return self.vstup(Vstup::Koliesko { krokov: k, x: w as f32 / 2.0, y: h as f32 / 2.0 });
                }
                Povel::Prisposobit => self.prisposob(),
                Povel::Skutocna => {
                    self.priblizenie = Some(1.0 / self.mierka_ui);
                    self.posun = (0.0, 0.0);
                    self.zmena = true;
                }
                Povel::Oznac => {
                    self.oznaceny =
                        if self.oznaceny == Some(self.aktualny) { None } else { Some(self.aktualny) };
                    if self.oznaceny.is_none() {
                        self.rezim = Rezim::Jeden;
                    }
                    self.miery = None;
                    self.zmena = true;
                    self.naplanuj();
                }
                Povel::Rezim => {
                    self.rezim = match (self.rezim, self.oznaceny) {
                        (_, None) => Rezim::Jeden,
                        (Rezim::Jeden, _) => Rezim::Deleny,
                        (Rezim::Deleny, _) => Rezim::Rozdiel,
                        (Rezim::Rozdiel, _) => Rezim::Jeden,
                    };
                    self.zmena = true;
                    self.naplanuj();
                }
                Povel::Pas => {
                    self.pas = !self.pas;
                    self.zmena = true;
                    self.naplanuj();
                }
                Povel::Udaje => {
                    self.udaje = !self.udaje;
                    self.zmena = true;
                }
                Povel::Prezentacia => {
                    self.prezentacia = match self.prezentacia {
                        Some(_) => None,
                        None => Some((self.nastavenia.prezentacia_s * 1000, false)),
                    };
                    self.prisposob();
                    self.naplanuj();
                }
                Povel::Napoveda => {
                    self.napoveda = !self.napoveda;
                    self.zmena = true;
                }
                Povel::Katalog if self.katalog_subor.is_some() => self.otvor_katalog(),
                Povel::Otvorit if self.dialogy => {
                    self.ziadost_okna = Some(ZiadostOkna::OtvorSubor { priecinok: self.priecinok.clone() });
                    return false;
                }
                Povel::Panel => {
                    self.panel = !self.panel;
                    self.pod_mysou = None;
                    self.zmena = true;
                }
                Povel::Pauza => {
                    if let Some(p) = self.prezentacia.as_mut() {
                        p.1 = !p.1;
                        self.zmena = true;
                    }
                }
                Povel::Spat | Povel::Znova => {
                    let h = self.historie.entry(self.aktualny).or_default();
                    let zmena = if p == Povel::Spat { h.spat() } else { h.znova() };
                    if zmena {
                        self.prisposob();
                        self.po_uprave();
                    }
                }
                Povel::Ulozit => {
                    let kroky = self.historie.get(&self.aktualny).map(Historia::ucinne).unwrap_or_default();
                    self.generacia += 1;
                    let g = self.generacia;
                    if let Ok(mut u) = self.ulohy.lock() {
                        u.insert(g, kroky);
                    }
                    self.sprava = Some("ukladám…".into());
                    self.zmena = true;
                    self.posli(Ziadost::Uloz(self.aktualny, g, self.nastavenia.kvalita_jpeg));
                }
                Povel::OtocVpravo
                | Povel::OtocVlavo
                | Povel::Zrkadlo
                | Povel::Orezat
                | Povel::JasViac
                | Povel::JasMenej
                | Povel::KontrastViac
                | Povel::KontrastMenej
                | Povel::GamaViac
                | Povel::GamaMenej
                | Povel::SytostViac
                | Povel::SytostMenej
                | Povel::TeplotaViac
                | Povel::TeplotaMenej
                | Povel::Zmensit => {
                    let Some(s) = self.aktualna() else { return false };
                    let b = |jas: f32, kontrast: f32, gama: f32| Uprava::Bodova { jas, kontrast, gama };
                    let u = match p {
                        Povel::OtocVpravo => Uprava::Transformacia(Transformacia::Otoc90),
                        Povel::OtocVlavo => Uprava::Transformacia(Transformacia::Otoc270),
                        Povel::Zrkadlo => Uprava::Transformacia(Transformacia::ZrkadloVodorovne),
                        Povel::Orezat => {
                            self.zacni_orezanie();
                            return true;
                        }
                        Povel::JasViac => b(0.05, 1.0, 1.0),
                        Povel::JasMenej => b(-0.05, 1.0, 1.0),
                        Povel::KontrastViac => b(0.0, 1.1, 1.0),
                        Povel::KontrastMenej => b(0.0, 1.0 / 1.1, 1.0),
                        Povel::GamaViac => b(0.0, 1.0, 1.1),
                        Povel::GamaMenej => b(0.0, 1.0, 1.0 / 1.1),
                        Povel::SytostViac => Uprava::Sytost { nasobok: 1.1 },
                        Povel::SytostMenej => Uprava::Sytost { nasobok: 1.0 / 1.1 },
                        Povel::TeplotaViac | Povel::TeplotaMenej => {
                            // teplota je stav: nová poloha = doterajšia ± 0,1
                            let t = self.historie.get(&self.aktualny).map_or(0.0, Historia::teplota);
                            let d = if p == Povel::TeplotaViac { 0.1 } else { -0.1 };
                            Uprava::Teplota { poloha: ((t + d) * 100.0).round().clamp(-100.0, 100.0) / 100.0 }
                        }
                        _ => Uprava::Zmensi { max: (s.sirka.max(s.vyska) / 2).max(1) },
                    };
                    self.historie.entry(self.aktualny).or_default().pridaj(u);
                    if matches!(p, Povel::OtocVpravo | Povel::OtocVlavo | Povel::Orezat | Povel::Zmensit) {
                        self.prisposob();
                    }
                    self.po_uprave();
                }
                _ => {}
            },
            Vstup::Koliesko { krokov, x, y } => {
                let y = y - self.hore() as f32;
                let Some(s) = self.aktualna() else { return false };
                let stara = self.mierka(&s);
                let nova = (stara * 1.25f32.powf(krokov)).clamp(1.0 / 64.0, 64.0);
                // bod pod kurzorom ostane na mieste
                let (w, h) = self.plocha();
                let (cx, cy) = (w as f32 / 2.0 + self.posun.0, h as f32 / 2.0 + self.posun.1);
                let k = nova / stara;
                self.posun = (x - (x - cx) * k - w as f32 / 2.0, y - (y - cy) * k - h as f32 / 2.0);
                self.priblizenie = Some(nova);
                self.zmena = true;
            }
            Vstup::Tahaj { dx, dy } => {
                // ťahanie ľavým po obraze kreslí výber (vyššie); posúva len pri porovnaní a v prezentácii
                if (dx == 0.0 && dy == 0.0)
                    || self.klik_v_paneli
                    || self.napoveda
                    || self.mozno_kreslit_vyber()
                {
                    return false;
                }
                self.posun.0 += dx;
                self.posun.1 += dy;
                self.zmena = true;
            }
            Vstup::Posun { dx, dy, pravym } => {
                // pravým tlačidlom sa v delenom porovnaní posúva deliaca čiara, nie obraz
                if (dx == 0.0 && dy == 0.0)
                    || (pravym && self.rezim == Rezim::Deleny && self.oznaceny.is_some())
                {
                    return false;
                }
                self.posun.0 += dx;
                self.posun.1 += dy;
                self.zmena = true;
            }
            Vstup::Delic { x } => {
                let d = (x / self.plocha().0 as f32).clamp(0.0, 1.0);
                if self.rezim != Rezim::Deleny || d == self.delic {
                    return false;
                }
                self.delic = d;
                self.zmena = true;
            }
            Vstup::Mys { x, y } => {
                self.vyber_od = None;
                let nove = panel::na_bode(&self.rozlozenie(), x, y)
                    .filter(|t| self.povel_aktivny(t.povel))
                    .map(|t| t.id);
                if nove == self.pod_mysou {
                    return false;
                }
                self.pod_mysou = nove;
                self.zmena = true;
            }
            Vstup::Klik { x, y } => {
                self.klik_v_paneli = false;
                if self.napoveda {
                    self.napoveda = false;
                    self.zmena = true;
                    return true;
                }
                if self.panel_viditelny() && y < self.hore() as f32 {
                    self.klik_v_paneli = true;
                    if let Some(t) = panel::na_bode(&self.rozlozenie(), x, y)
                        && self.povel_aktivny(t.povel)
                    {
                        return self.vstup(Vstup::Povel(t.povel));
                    }
                    return false;
                }
                let (_, h) = self.plocha();
                // stlačenie na obraze: ťahaním sa nakreslí výber na orezanie
                if y >= self.hore() as f32 && y < (self.hore() + h) as f32 {
                    self.vyber_od = Some((x, y));
                }
                let h = h + self.hore();
                let h = h + if self.riadok_meta() { panel::VYSKA_META } else { 0 };
                if self.pas_viditelny() && y >= (h + if self.udaje_viditelne() { 24 } else { 0 }) as f32 {
                    let (od, po) = self.viditelne_nahlady();
                    let (pod, _) = self.pozicia_pasu(od);
                    let i = od as isize + ((x - pod) / PAS as f32).floor() as isize;
                    if i >= od as isize && (i as usize) < po {
                        self.aktualny = i as usize;
                    }
                }
            }
        }
        if self.aktualny != povodny {
            if self.priblizenie.is_some() && self.rezim == Rezim::Jeden {
                self.prisposob();
            }
            self.miery = None;
            self.zmena = true;
            self.sprava = None;
            self.naplanuj();
            if self.historie.get(&self.aktualny).is_some_and(|h| !h.aktivne().is_empty())
                && !self.upravene.contains_key(&self.aktualny)
            {
                self.po_uprave();
            }
        }
        self.zmena
    }

    /// Vstup v mriežke katalógu.
    fn vstup_katalogu(&mut self, v: Vstup) -> bool {
        let n = self.polozky.len();
        let (x0, y0, stlpcov, riadkov) = self.mriezka();
        let povodny = (self.aktualny, self.prvy_riadok);
        match v {
            Vstup::Mierka(_) => return false,
            Vstup::Znak(c) => {
                match c {
                    '\u{8}' => {
                        if self.dotaz.pop().is_none() {
                            return false;
                        }
                    }
                    '\r' | '\n' => {
                        self.otvor_vysledok(self.aktualny);
                        return true;
                    }
                    c if c.is_control() => return false,
                    c => {
                        if self.dotaz.chars().count() >= 200 {
                            return false;
                        }
                        self.dotaz.push(c);
                    }
                }
                self.hladaj_v_katalogu();
                return true;
            }
            Vstup::Otvor(c) => {
                let priecinok = if c.is_dir() { Some(c) } else { c.parent().map(Path::to_path_buf) };
                if let (Some(s), Some(p)) = (self.katalog_subor.clone(), priecinok) {
                    self.posli(Ziadost::Katalog(UlohaKatalogu::Pridaj(s, p)));
                    self.katalog_sprava = Some("pridávam priečinok…".into());
                    self.zmena = true;
                }
                return true;
            }
            Vstup::Velkost { sirka, vyska } => {
                if !self.nastav_rozmer((sirka, vyska), self.mierka_ui) {
                    return false;
                }
                self.ukaz_vyber();
                return true;
            }
            Vstup::Povel(p) => match p {
                Povel::Dalsi if n > 0 => self.aktualny = (self.aktualny + 1).min(n - 1),
                Povel::Predosly => self.aktualny = self.aktualny.saturating_sub(1),
                Povel::Dole if n > 0 => self.aktualny = (self.aktualny + stlpcov).min(n - 1),
                Povel::Hore => self.aktualny = self.aktualny.saturating_sub(stlpcov),
                Povel::Prvy => self.aktualny = 0,
                Povel::Posledny => self.aktualny = n.saturating_sub(1),
                Povel::Katalog => {
                    self.zavri_katalog();
                    return true;
                }
                Povel::KatalogPridaj if self.dialogy => {
                    self.ziadost_okna =
                        Some(ZiadostOkna::VyberPriecinok { priecinok: self.priecinok_na_pridanie() });
                    return false;
                }
                Povel::KatalogPridaj => {
                    if let (Some(s), Some(p)) = (self.katalog_subor.clone(), self.priecinok_na_pridanie()) {
                        self.posli(Ziadost::Katalog(UlohaKatalogu::Pridaj(s, p)));
                        self.katalog_sprava = Some("pridávam priečinok…".into());
                        self.zmena = true;
                    }
                    return true;
                }
                Povel::KatalogObnov => {
                    if let Some(s) = self.katalog_subor.clone() {
                        self.posli(Ziadost::Katalog(UlohaKatalogu::Obnov(s)));
                        self.katalog_sprava = Some("obnovujem…".into());
                        self.zmena = true;
                    }
                    return true;
                }
                Povel::Napoveda => {
                    self.napoveda = !self.napoveda;
                    self.zmena = true;
                    return true;
                }
                Povel::Panel => {
                    self.panel = !self.panel;
                    self.zmena = true;
                    self.naplanuj();
                    return true;
                }
                Povel::Udaje => {
                    self.udaje = !self.udaje;
                    self.zmena = true;
                    self.naplanuj();
                    return true;
                }
                _ => return false,
            },
            Vstup::Koliesko { krokov, .. } => {
                let riadkov_spolu = n.div_ceil(stlpcov);
                let max = riadkov_spolu.saturating_sub(riadkov);
                let k = (-krokov * 2.0).round() as isize;
                self.prvy_riadok = (self.prvy_riadok as isize + k).clamp(0, max as isize) as usize;
            }
            Vstup::Mys { x, y } => {
                let nove = panel::na_bode(&self.rozlozenie(), x, y)
                    .filter(|t| self.povel_aktivny(t.povel))
                    .map(|t| t.id);
                if nove == self.pod_mysou {
                    return false;
                }
                self.pod_mysou = nove;
                self.zmena = true;
                return true;
            }
            Vstup::Klik { x, y } => {
                if self.napoveda {
                    self.napoveda = false;
                    self.zmena = true;
                    return true;
                }
                if self.panel_viditelny() && y < self.hore() as f32 {
                    if let Some(t) = panel::na_bode(&self.rozlozenie(), x, y)
                        && self.povel_aktivny(t.povel)
                    {
                        return self.vstup_katalogu(Vstup::Povel(t.povel));
                    }
                    return false;
                }
                if y < y0 as f32 || x < x0 as f32 {
                    return false;
                }
                let s = ((x as usize) - x0) / DLAZDICA_W;
                let r = ((y as usize) - y0) / DLAZDICA_H + self.prvy_riadok;
                if s < stlpcov && r * stlpcov + s < n {
                    self.otvor_vysledok(r * stlpcov + s);
                    return true;
                }
                return false;
            }
            Vstup::Tahaj { .. }
            | Vstup::Delic { .. }
            | Vstup::Posun { .. }
            | Vstup::Tik
            | Vstup::Pusti { .. } => {
                return false;
            }
        }
        if (self.aktualny, self.prvy_riadok) == povodny {
            return false;
        }
        if self.aktualny != povodny.0 {
            self.ukaz_vyber();
        }
        self.zmena = true;
        self.naplanuj();
        true
    }

    fn pozicia_pasu(&self, od: usize) -> (f32, f32) {
        // aktuálny náhľad v strede pásu
        let stred = self.plocha().0 as f32 / 2.0 - PAS as f32 / 2.0;
        (stred - (self.aktualny - od) as f32 * PAS as f32, 0.0)
    }

    /// Titulok okna.
    pub fn titulok(&self) -> String {
        if self.katalog {
            let spolu = self.herbar.as_ref().map_or(0, |h| h.zaznamy.len());
            return format!(
                "katalóg fotografií (Herbár) – nájdených {} z {spolu} – prehliadač a editor fotografií (Pohľad)",
                self.polozky.len()
            );
        }
        match self.polozky.get(self.aktualny) {
            Some(p) => format!(
                "{} ({}/{}) – prehliadač a editor fotografií (Pohľad)",
                p.cesta.file_name().map(|m| m.to_string_lossy().into_owned()).unwrap_or_default(),
                self.aktualny + 1,
                self.polozky.len()
            ),
            None => {
                "prehliadač a editor fotografií (Pohľad) – pretiahnite sem obrázok alebo priečinok".into()
            }
        }
    }

    /// Vykreslí stav do plátna (veľkosť plátna = veľkosť okna v pixeloch). Ovládacie prvky sa kreslia v mierke
    /// prostredia, fotka a náhľady vo fyzických pixeloch.
    pub fn vykresli(&mut self, p: &mut Platno) {
        self.vykresleni += 1;
        self.zmena = false;
        let pozadie = if self.prezentacia.is_some() { 0 } else { self.tema().okolie };
        if (p.sirka, p.vyska) != self.px {
            *p = Platno::nove(self.px.0, self.px.1, pozadie);
        } else {
            p.body.fill(pozadie);
        }
        // plátno okna sa len vymení s kresličom (bez kopírovania)
        let mut k = self.kreslic.take().unwrap_or_else(|| Kreslic::novy(0.0, 0.0, 1.0, 0));
        k.mierka = self.mierka_ui;
        std::mem::swap(&mut k.p, p);
        if self.katalog {
            // v katalógu sa fotka nekreslí – trvalý buffer zariadenia sa uvoľní
            if let Some(g) = self.gpu.as_mut() {
                g.uvolni();
            }
            self.kresli_katalog(&mut k);
        } else {
            let mut vrstva = self.vrstva_fotky.take();
            let mut gpu = self.gpu.take();
            self.kresli_prehliadac(&mut k.p, &mut vrstva, &mut gpu, pozadie);
            self.vrstva_fotky = vrstva;
            self.gpu = gpu;
            self.kresli_uchopy(&mut k);
            self.kresli_porovnanie(&mut k);
            self.kresli_pas(&mut k);
            self.kresli_priblizenie(&mut k);
            self.kresli_meta_lupena(&mut k);
        }
        self.kresli_panel_uprav(&mut k);
        self.kresli_listu(&mut k);
        if self.karta_nastaveni.is_some() {
            let karta = nastavenia::rozloz(&self.pismo, self.sirka as f32, self.vyska as f32);
            nastavenia::kresli(&mut k, self.tema(), &karta, self.chyba_nastaveni.as_deref());
            self.plocha_nastaveni(&karta).kresli(&mut k, self.tema());
        }
        if let Some((presunut, pod_mysou)) = self.karta_kosa {
            let karta = crate::kos::rozloz(&self.pismo, self.sirka as f32, self.vyska as f32);
            let meno = self
                .polozky
                .get(self.aktualny)
                .and_then(|p| p.cesta.file_name())
                .map(|m| m.to_string_lossy().into_owned())
                .unwrap_or_default();
            crate::kos::kresli(&mut k, self.tema(), &karta, &meno, presunut, pod_mysou);
        }
        if self.napoveda {
            panel::kresli_napovedu(&mut k, self.tema(), panel::NAPOVEDA);
        }
        std::mem::swap(&mut k.p, p);
        self.kreslic = Some(k);
    }

    /// Plocha fotky, riadky pod ňou a pás náhľadov (bez lišty a panela úprav). Plochu fotky vezme z `vrstva`,
    /// ak sa nezmenilo nič, čím je daná; inak ju nakreslí a uloží.
    fn kresli_prehliadac(
        &self,
        p: &mut Platno,
        vrstva: &mut Option<VrstvaFotky>,
        gpu: &mut Option<GpuFotky>,
        pozadie: Farba,
    ) {
        let (w, h) = self.plocha();
        let hore = self.hore();
        let m = self.mierka_ui;
        // plocha fotky v pixeloch (body rozhrania × mierka)
        let px_hore = ((hore as f32 * m).round() as usize).min(self.px.1);
        let px_w = ((w as f32 * m).round() as usize).min(self.px.0);
        let px_h = (((hore + h) as f32 * m).round() as usize).min(self.px.1) - px_hore;
        let (b, uprava) = self.aktualna_s_upravou().map_or((None, None), |(b, u)| (Some(b), u));
        let a = self.oznaceny.and_then(|i| self.snimky.get(&i)).and_then(|r| r.as_ref().ok().cloned());
        if b.is_none() {
            // bez fotky sa uložená plocha (a snímka, ktorú drží) uvoľní, aj trvalý buffer zariadenia
            *vrstva = None;
            if let Some(g) = gpu.as_mut() {
                g.uvolni();
            }
        }
        if let Some(b) = &b {
            let z = self.mierka(b);
            // ľavý horný roh obrazu na obrazovke
            let ox = w as f32 / 2.0 + self.posun.0 - b.sirka as f32 * z / 2.0;
            let oy = h as f32 / 2.0 + self.posun.1 - b.vyska as f32 * z / 2.0;
            let delic = (self.delic * w as f32 * m) as usize;
            let rezim = if a.is_some() { self.rezim } else { Rezim::Jeden };
            let (a_ref, b_ref) = (a.as_deref(), b.as_ref());
            // pixelov obrazovky na bod fotky (výber úrovne pyramídy a ostrých bodov)
            let zp = z * m;
            // riadky plátna majú šírku okna, kreslí sa len plocha fotky vľavo od panela úprav
            let sw = self.px.0;
            let kluc = KlucVrstvy {
                b: b.clone(),
                a: a.clone(),
                cisla: [z.to_bits(), ox.to_bits(), oy.to_bits(), m.to_bits()],
                rezim,
                oblast: [px_hore, px_w, px_h, delic, sw, self.px.1],
                pozadie,
                uprava: uprava.cloned(),
            };
            let ulozena = vrstva.as_ref().is_some_and(|v| v.kluc == kluc && v.body.len() == px_w * px_h);
            if ulozena && let Some(v) = vrstva.as_ref() {
                for (y, r) in v.body.chunks_exact(px_w.max(1)).enumerate() {
                    let i = (px_hore + y) * sw;
                    p.body[i..i + px_w].copy_from_slice(r);
                }
            } else {
                // V3 krok 3: jedna fotka na GPU (ak je zvolené) – bod po bode ako na procesore
                let na_gpu = match gpu.as_mut().filter(|_| rezim == Rezim::Jeden || a_ref.is_none()) {
                    Some(g) => {
                        let ixs: Vec<f32> = (0..px_w).map(|x| ((x as f32 + 0.5) / m - ox) / z).collect();
                        let iys: Vec<f32> = (0..px_h).map(|y| ((y as f32 + 0.5) / m - oy) / z).collect();
                        let bunka = ((8.0 * m).round() as usize).max(1) as u32;
                        g.kresli(
                            b,
                            &ixs,
                            &iys,
                            zp,
                            pozadie,
                            bunka,
                            px_hore as u32,
                            uprava.unwrap_or(&UpravaBodov::Ziadna),
                        )
                    }
                    None => None,
                };
                // bez GPU (pri chybe zariadenia alebo pri porovnaní) živú úpravu urobí procesor
                let upravena;
                let b_ref = match uprava {
                    Some(u) if na_gpu.is_none() => {
                        upravena = b.s_upravou(zp, u);
                        &upravena
                    }
                    _ => b_ref,
                };
                if let Some(body) = na_gpu {
                    for (y, r) in body.chunks_exact(px_w.max(1)).enumerate() {
                        let i = (px_hore + y) * sw;
                        p.body[i..i + px_w].copy_from_slice(r);
                    }
                } else if rezim == Rezim::Jeden || a_ref.is_none() {
                    // jedna fotka: súradnice stĺpcov raz za snímku (bod po bode rovnaké ako `bod`)
                    let ixs: Vec<f32> = (0..px_w).map(|x| ((x as f32 + 0.5) / m - ox) / z).collect();
                    let stlpce = b_ref.stlpce(&ixs, zp);
                    let bh = b_ref.vyska as f32;
                    paralel::pre_kusy(&mut p.body[px_hore * sw..(px_hore + px_h) * sw], sw, |y, riadok| {
                        let iy = ((y as f32 + 0.5) / m - oy) / z;
                        if iy < 0.0 || iy >= bh {
                            return;
                        }
                        let r = b_ref.riadok_stlpcov(&stlpce, iy);
                        b_ref.kresli_riadok(&stlpce, r, &ixs, y + px_hore, m, &mut riadok[..px_w]);
                    });
                } else {
                    paralel::pre_kusy(&mut p.body[px_hore * sw..(px_hore + px_h) * sw], sw, |y, riadok| {
                        let iy = ((y as f32 + 0.5) / m - oy) / z;
                        for (x, o) in riadok[..px_w].iter_mut().enumerate() {
                            let ix = ((x as f32 + 0.5) / m - ox) / z;
                            if ix < 0.0 || iy < 0.0 || ix >= b_ref.sirka as f32 || iy >= b_ref.vyska as f32 {
                                continue;
                            }
                            // A sa mapuje na rozmer B (rôzne veľké obrazy sa porovnajú v rovnakej polohe)
                            let z_a = |s: &Snimka| {
                                s.bod(
                                    ix * s.sirka as f32 / b_ref.sirka as f32,
                                    iy * s.vyska as f32 / b_ref.vyska as f32,
                                    zp,
                                )
                            };
                            let bod = match (rezim, a_ref) {
                                (Rezim::Deleny, Some(sa)) if x < delic => z_a(sa),
                                (Rezim::Rozdiel, Some(sa)) => {
                                    let (u, v) = (z_a(sa), b_ref.bod(ix, iy, zp));
                                    let r = |c: usize| {
                                        ((u[c] as i32 - v[c] as i32).unsigned_abs() * 8).min(255) as u8
                                    };
                                    [r(0), r(1), r(2), 255]
                                }
                                _ => b_ref.bod(ix, iy, zp),
                            };
                            *o = na_pozadi(bod, x, y + px_hore, m);
                        }
                    });
                }
                let mut body = Vec::with_capacity(px_w * px_h);
                for y in 0..px_h {
                    let i = (px_hore + y) * sw;
                    body.extend_from_slice(&p.body[i..i + px_w]);
                }
                *vrstva = Some(VrstvaFotky { kluc, body });
            }
            // deliaca čiara a štítky A, B kreslí `kresli_porovnanie` v dizajnovom systéme
            if let Some(o) = &self.orezanie {
                self.kresli_orezanie(p, o, b, (ox, oy + hore as f32), z, (hore, h));
            }
        } else if let Some(Err(e)) = self.snimky.get(&self.aktualny) {
            let t = format!("Obrázok sa nedá zobraziť: {e}");
            let mut p = panel::PlatnoVMierke { p: &mut *p, m };
            p.text(&self.pismo, &t, 16.0, (hore + h / 2) as f32, 15.0, 1.0, self.tema().text);
        } else if self.polozky.is_empty() {
            let mut p = panel::PlatnoVMierke { p: &mut *p, m };
            let t = "Pretiahnite sem obrázok alebo priečinok";
            let x = (w as f32 - self.pismo.sirka(t, 18.0, 1.0)) / 2.0;
            p.text(&self.pismo, t, x, (hore + h / 2) as f32, 18.0, 1.0, self.tema().text);
            let t = "F1 alebo ? – nápoveda klávesov";
            let x = (w as f32 - self.pismo.sirka(t, 14.0, 1.0)) / 2.0;
            p.text(&self.pismo, t, x, (hore + h / 2) as f32 + 30.0, 14.0, 1.0, self.tema().text_druhy);
        }
        // riadok hodnotenia a kľúčových slov
        let mut y = h + hore;
        if self.riadok_meta() {
            self.kresli_meta(p, y);
            y += panel::VYSKA_META;
        }
        // riadok s údajmi
        if self.udaje_viditelne() {
            let mut p = panel::PlatnoVMierke { p: &mut *p, m };
            p.vypln(0, y as i32, w as i32, 24, self.tema().plocha);
            p.vypln(0, y as i32, w as i32, 1, self.tema().okraj);
            let t = self.text_udajov(b.as_deref(), a.as_deref());
            let t = self.pismo.skrat(&t, w as f32 - 16.0, 13.0, 1.0);
            p.text(&self.pismo, &t, 8.0, y as f32 + 17.0, 13.0, 1.0, self.tema().text);
            y += 24;
        }
        debug_assert!(!self.pas_viditelny() || y == self.y_pasu());
    }

    /// Porovnanie A/B: deliaca čiara v akcente a štítky A a B (delený pohľad), štítok rozdielu.
    fn kresli_porovnanie(&self, k: &mut Kreslic) {
        if self.oznaceny.is_none() || self.rezim == Rezim::Jeden || self.aktualna().is_none() {
            return;
        }
        let (w, h) = self.plocha();
        let hore = self.hore() as f32;
        let stitok = |k: &mut Kreslic, text: &str, x: f32, vpravo: bool| {
            let tw = k.sirka(text, TEXT_REZ) + 20.0;
            let x = if vpravo { x - tw } else { x };
            k.obdlznik_a(x, hore + 12.0, tw, 24.0, 12.0, 0x101113, 200.0);
            let z = orchidea_vzhlad::kreslic::zakladna_v_strede(hore + 12.0, 24.0, TEXT_REZ);
            k.text(text, x + 10.0, z, TEXT_REZ, 0xFFFFFF);
        };
        match self.rezim {
            Rezim::Deleny => {
                // čiara 1 bod na stĺpci deliča (ako bod obrazu vľavo od neho ostane A, vpravo B)
                let d = (self.delic * w as f32).floor();
                k.obdlznik(d, hore, 1.0, h as f32, 0.0, self.tema().akcent);
                if self.panel_viditelny() {
                    stitok(k, "A", d - 12.0, true);
                    stitok(k, "B", d + 12.0, false);
                }
            }
            Rezim::Rozdiel if self.panel_viditelny() => stitok(k, "Rozdiel |A \u{2212} B| × 8", 12.0, false),
            Rezim::Rozdiel => {}
            Rezim::Jeden => {}
        }
    }

    /// Horný okraj pásu náhľadov.
    fn y_pasu(&self) -> usize {
        let meta = if self.riadok_meta() { panel::VYSKA_META } else { 0 };
        let udaje = if self.udaje_viditelne() { 24 } else { 0 };
        self.hore() + self.plocha().1 + meta + udaje
    }

    /// Pás náhľadov: aktuálny v strede s rámikom v akcente, obraz A s rámikom farby hviezdičiek, počet vpravo.
    fn kresli_pas(&self, k: &mut Kreslic) {
        if !self.pas_viditelny() {
            return;
        }
        let w = self.plocha().0 as f32;
        let y = self.y_pasu() as f32;
        k.obdlznik(0.0, y, w, PAS as f32, 0.0, self.tema().plocha);
        let (od, po) = self.viditelne_nahlady();
        let (x0, _) = self.pozicia_pasu(od);
        for i in od..po {
            let cx = (x0 + (i - od) as f32 * PAS as f32 + PAS as f32 / 2.0).round();
            let cy = (y + PAS as f32 / 2.0).round();
            let (nw, nh) = match self.nahlady.get(&i) {
                Some(Some(n)) => {
                    kresli_nahlad(k, n, cx as i32, cy as i32);
                    (n.sirka as f32, n.vyska as f32)
                }
                _ => {
                    k.obdlznik(cx - 40.0, cy - 27.0, 80.0, 54.0, R_MALE, self.tema().prvok);
                    (80.0, 54.0)
                }
            };
            if i == self.aktualny || Some(i) == self.oznaceny {
                let f = if i == self.aktualny { self.tema().akcent } else { self.tema().hviezda };
                let (rx, ry) = ((cx - (nw / 2.0).floor()) - 4.0, (cy - (nh / 2.0).floor()) - 4.0);
                k.ram(rx, ry, nw + 8.0, nh + 8.0, R_MALE, 2.0, f);
            }
        }
        // počet vpravo na vlastnom podklade (náhľady pod ním sa skryjú)
        let t = format!("{} z {}", self.aktualny + 1, self.polozky.len());
        let tw = k.sirka_cisel(&t, TEXT_REZ) + 32.0;
        k.obdlznik(w - tw, y, tw, PAS as f32, 0.0, self.tema().plocha);
        let z = orchidea_vzhlad::kreslic::zakladna_v_strede(y, PAS as f32, TEXT_REZ);
        k.cisla_vpravo(&t, w - 16.0, z, TEXT_REZ, self.tema().text_druhy);
        k.obdlznik(0.0, y, w, 1.0, 0.0, self.tema().okraj);
    }

    /// Ovládanie priblíženia nad pásom (ľavý horný roh); len pri zobrazenom obraze v dosť veľkej ploche.
    fn poloha_priblizenia(&self) -> Option<(f32, f32)> {
        let (w, h) = self.plocha();
        (self.panel_viditelny() && self.aktualna().is_some() && w >= 300 && h >= 160)
            .then(|| (((w as f32 - SIRKA_PRIBLIZENIA) / 2.0).round(), (self.hore() + h) as f32 - 16.0 - 36.0))
    }

    /// Prvky ovládania priblíženia: (meno, povel, obdĺžnik).
    fn prvky_priblizenia(&self) -> Vec<(&'static str, Povel, [f32; 4])> {
        let Some((x, y)) = self.poloha_priblizenia() else { return Vec::new() };
        vec![
            ("oddialit", Povel::Oddialit, [x + 4.0, y + 4.0, 28.0, 28.0]),
            ("priblizit", Povel::Priblizit, [x + 94.0, y + 4.0, 28.0, 28.0]),
            ("prisposobit", Povel::Prisposobit, [x + 133.0, y + 4.0, SIRKA_PRIBLIZENIA - 137.0, 28.0]),
        ]
    }

    /// V3: ovládanie priblíženia na Lupeni – oddialiť a priblížiť (okrúhle tlačidlá), Prispôsobiť (tichá akcia
    /// textom); pilulku, percento a oddeľovač kreslí `kresli_priblizenie`. Hranice sú celá plocha obrazu (bublina
    /// nad pilulkou).
    fn plocha_priblizenia(&self) -> Option<Plocha<&'static str>> {
        if self.katalog || self.napoveda {
            return None;
        }
        let prvky = self.prvky_priblizenia();
        if prvky.is_empty() {
            return None;
        }
        let (w, h) = self.plocha();
        let hranice = Obdlznik::novy(0.0, self.hore() as f32, w as f32, h as f32);
        let mut p = Plocha::nova(hranice, Pozadie::Ziadne, self.mierka_ui);
        p.nastav_klik_pri_stlaceni(true);
        for (id, _, [x, y, pw, ph]) in prvky {
            let okruhle = |ikona, tip: &str, kl: &str| Prvok::Okruhle {
                ikona,
                tip: Some(tip.into()),
                klaves: Some(kl.into()),
            };
            let prvok = match id {
                "oddialit" => okruhle(Ikona::Oddialit, "Oddialiť", "-"),
                "priblizit" => okruhle(Ikona::Priblizit, "Priblížiť", "+"),
                _ => Prvok::TichyText {
                    text: "Prispôsobiť".into(),
                    tip: Some("Zmestiť do okna".into()),
                    klaves: Some("0".into()),
                },
            };
            p.pridaj_na(&self.pismo, id, prvok, Obdlznik::novy(x, y, pw, ph));
        }
        p.obnov_stav(self.stav_priblizenia.clone());
        Some(p)
    }

    /// Myš nad ovládaním priblíženia (koná pri stlačení, pustenie sa pošle hneď – ako lišta).
    fn vstup_priblizenia(&mut self, v: &Vstup) -> Option<bool> {
        let mut p = self.plocha_priblizenia()?;
        let pred = p.stav();
        let (x, y, klik) = match *v {
            Vstup::Mys { x, y } => (x, y, false),
            Vstup::Klik { x, y } => (x, y, true),
            _ => return None,
        };
        let jeho = p.prvok_na(x, y).is_some();
        let mut akcie = Vec::new();
        if klik {
            if jeho {
                self.dokonci_tah_panela();
            }
            akcie = p.spracuj(orchidea_lupen::Vstup::Stlac { x, y, tlacidlo: TlacidloMysi::Lave }).akcie;
            p.spracuj(orchidea_lupen::Vstup::Pusti { x, y, tlacidlo: TlacidloMysi::Lave });
        } else {
            p.spracuj(orchidea_lupen::Vstup::Pohyb { x, y });
        }
        self.stav_priblizenia = p.stav();
        let mut zmena = self.stav_priblizenia != pred;
        if !jeho {
            if zmena {
                self.zmena = true;
            }
            return None;
        }
        // nad ovládaním priblíženia: iné zvýraznenia zhasnú
        zmena |= self.pod_mysou.take().is_some() | self.stav_meta.pod_mysou.take().is_some();
        for a in akcie {
            if let Akcia::Klik(id) = a
                && let Some((_, pv, _)) = self.prvky_priblizenia().into_iter().find(|(i, ..)| *i == id)
            {
                self.klik_v_paneli = true;
                zmena |= self.vstup(Vstup::Povel(pv));
            }
        }
        if zmena {
            self.zmena = true;
        }
        Some(zmena)
    }

    /// Ovládanie priblíženia: oddialiť, percento, priblížiť | prispôsobiť (variant A návrhu).
    fn kresli_priblizenie(&self, k: &mut Kreslic) {
        let (Some((x, y)), Some(s)) = (self.poloha_priblizenia(), self.aktualna()) else { return };
        let t = self.tema();
        let (w, h) = (SIRKA_PRIBLIZENIA, 36.0);
        k.tien(x, y, w, h, h / 2.0, 10.0, t.tien);
        k.obdlznik(x, y, w, h, h / 2.0, t.plocha_vyssia);
        k.ram_dnu(x, y, w, h, h / 2.0, 1.0, t.okraj);
        let z = orchidea_vzhlad::kreslic::zakladna_v_strede(y, h, TEXT_REZ);
        let pct = format!("{:.0} %", self.percenta(&s));
        let rez = orchidea_vzhlad::miery::TEXT_SILNY;
        let pw = k.sirka_cisel(&pct, rez);
        k.cisla(&pct, x + 32.0 + (62.0 - pw) / 2.0, z, rez, t.text);
        k.obdlznik(x + 128.0, y + 8.0, 1.0, 20.0, 0.0, t.okraj);
        // tlačidlá a ich bublinu kreslí Lupeň
        if let Some(p) = self.plocha_priblizenia() {
            p.kresli(k, t);
        }
    }

    /// Katalóg: riadok hľadania (pole so zameraním – písanie hneď hľadá), mriežka výsledkov s náhľadmi,
    /// riadok s údajmi o vybranej fotke – v téme vzhľadu V1.
    fn kresli_katalog(&self, k: &mut Kreslic) {
        use orchidea_vzhlad::kreslic::zakladna_v_strede;
        use orchidea_vzhlad::miery::{POPIS as POPIS_REZ, TEXT_SILNY};
        let t = self.tema();
        let hore = self.hore() as f32;
        let sirka = self.sirka as f32;
        let (x0, y0, stlpcov, riadkov) = self.mriezka();
        // riadok hľadania
        k.obdlznik(0.0, hore, sirka, HLADANIE as f32, 0.0, t.plocha);
        k.obdlznik(0.0, hore + HLADANIE as f32 - 1.0, sirka, 1.0, 0.0, t.okraj);
        let z = zakladna_v_strede(hore, HLADANIE as f32, TEXT_REZ);
        let x = k.text("Hľadať", 16.0, z, TEXT_REZ, t.text_druhy) + 12.0;
        let spolu = self.herbar.as_ref().map_or(0, |h| h.zaznamy.len());
        let info = if self.katalog_pracuje() {
            "pracujem…".to_string()
        } else if self.herbar.is_some() {
            format!("nájdených {} z {spolu}", self.polozky.len())
        } else {
            String::new()
        };
        let iw = k.sirka_cisel(&info, TEXT_REZ);
        let pole = (sirka - x - iw - 40.0).max(80.0);
        let (py, ph) = (hore + (HLADANIE as f32 - POLE) / 2.0, POLE);
        let dotaz = k.pismo.skrat(&self.dotaz, pole - 30.0, TEXT_REZ.velkost, TEXT_REZ.hrubka);
        orchidea_vzhlad::prvky::pole(k, t, orchidea_vzhlad::prvky::Stav::Zamerany, x, py, pole, &dotaz, "");
        let _ = ph;
        k.cisla_vpravo(&info, sirka - 16.0, z, TEXT_REZ, t.text_druhy);
        // mriežka
        let n = self.polozky.len();
        if n == 0 {
            let (riadok1, riadok2) = match (&self.herbar, self.katalog_pracuje()) {
                (_, true) => ("Pracujem na katalógu…", String::new()),
                (None, _) => ("Katalóg sa načítava.", String::new()),
                (Some(h), _) if h.zaznamy.is_empty() => (
                    "Katalóg je prázdny. Pretiahnite sem priečinok s fotografiami alebo stlačte „Pridať priečinok“.",
                    "Fotky ostanú na svojom mieste – katalóg si pamätá len ich údaje.".to_string(),
                ),
                _ => (
                    "Nič sa nenašlo.",
                    "Príklady: kvet -vianoce   datum:2024-05   fotoaparat:canon   iso>=800   gps:ano"
                        .to_string(),
                ),
            };
            for (i, (text, rez, f)) in
                [(riadok1.to_string(), TEXT_SILNY, t.text), (riadok2, TEXT_REZ, t.text_druhy)]
                    .into_iter()
                    .enumerate()
            {
                let text = k.pismo.skrat(&text, sirka - 32.0, rez.velkost, rez.hrubka);
                k.text_v_strede(&text, 0.0, sirka, y0 as f32 + 60.0 + i as f32 * 28.0, rez, f);
            }
        }
        let od = self.prvy_riadok * stlpcov;
        let po = (od + stlpcov * (riadkov + 1)).min(n);
        for i in od..po {
            let (s, r) = ((i - od) % stlpcov, (i - od) / stlpcov);
            let (x, y) = ((x0 + s * DLAZDICA_W) as f32, (y0 + r * DLAZDICA_H) as f32);
            if i == self.aktualny {
                k.obdlznik(
                    x + 3.0,
                    y + 3.0,
                    DLAZDICA_W as f32 - 6.0,
                    DLAZDICA_H as f32 - 6.0,
                    R_MALE,
                    t.prvok_pod_mysou,
                );
                k.ram(
                    x + 3.0,
                    y + 3.0,
                    DLAZDICA_W as f32 - 6.0,
                    DLAZDICA_H as f32 - 6.0,
                    R_MALE,
                    2.0,
                    t.akcent,
                );
            }
            let (cx, cy) = (x + DLAZDICA_W as f32 / 2.0, y + 8.0 + NAHLAD as f32 / 2.0);
            match self.nahlady.get(&i) {
                Some(Some(nh)) => kresli_nahlad(k, nh, cx as i32, cy as i32),
                Some(None) => k.text_v_strede("?", x, DLAZDICA_W as f32, cy + 6.0, TEXT_SILNY, t.text_druhy),
                None => k.obdlznik(cx - 40.0, y + 8.0, 80.0, NAHLAD as f32, R_MALE, t.prvok),
            }
            let meno = self.polozky[i]
                .cesta
                .file_name()
                .map(|m| m.to_string_lossy().into_owned())
                .unwrap_or_default();
            let meno = k.pismo.skrat(&meno, DLAZDICA_W as f32 - 12.0, POPIS_REZ.velkost, POPIS_REZ.hrubka);
            k.text_v_strede(&meno, x, DLAZDICA_W as f32, y + 8.0 + NAHLAD as f32 + 18.0, POPIS_REZ, t.text);
            // hviezdičky pod menom
            let hodnotenie = self.meta.get(&self.polozky[i].cesta).map(|z| z.hodnotenie).or_else(|| {
                let h = self.herbar.as_ref()?;
                let &j = self.zaznamy_vysledkov.get(i)?;
                h.zaznamy.get(j).map(|z| z.hodnotenie)
            });
            if let Some(Some(h)) = hodnotenie
                && h > 0
            {
                // plné hviezdy (polomer 6 bodov) vo farbe hviezdičiek témy
                let sx = cx - (h as f32 - 1.0) * 7.0;
                let m = k.mierka;
                for q in 0..h {
                    panel::hviezda(
                        &mut k.p,
                        (sx + q as f32 * 14.0) * m,
                        (y + 8.0 + NAHLAD as f32 + 29.0) * m,
                        6.0 * m,
                        t.hviezda,
                    );
                }
            }
        }
        if self.riadok_meta() && n > 0 {
            self.kresli_meta(&mut k.p, self.y_meta());
            self.kresli_meta_lupena(k);
        }
        // riadok s údajmi o vybranej fotke
        if self.udaje_viditelne() {
            let y = self.vyska as f32 - 24.0;
            k.obdlznik(0.0, y, sirka, 24.0, 0.0, t.plocha);
            k.obdlznik(0.0, y, sirka, 1.0, 0.0, t.okraj);
            let text = self.text_udajov_katalogu();
            let text = k.pismo.skrat(&text, sirka - 16.0, TEXT_REZ.velkost, TEXT_REZ.hrubka);
            k.text(&text, 8.0, zakladna_v_strede(y, 24.0, TEXT_REZ), TEXT_REZ, t.text);
        }
    }

    fn text_udajov_katalogu(&self) -> String {
        let mut t = Vec::new();
        if let (Some(h), Some(&i)) = (&self.herbar, self.zaznamy_vysledkov.get(self.aktualny))
            && let Some(z) = h.zaznamy.get(i)
            && !self.polozky.is_empty()
        {
            let z = self.meta.get(&z.cesta).unwrap_or(z);
            t.push(z.cesta.file_name().map(|m| m.to_string_lossy().into_owned()).unwrap_or_default());
            if !z.datum.is_empty() {
                t.push(z.datum.clone());
            }
            if !z.fotoaparat.is_empty() {
                t.push(z.fotoaparat.clone());
            }
            t.push(format!("{} × {}", z.sirka, z.vyska));
            if let Some(iso) = z.iso {
                t.push(format!("ISO {iso}"));
            }
            if !z.kluce.is_empty() {
                t.push(format!("kľúčové slová: {}", z.kluce.join(", ")));
            }
            if !z.nazov.is_empty() {
                t.push(z.nazov.clone());
            }
            if let Some(r) = z.hodnotenie {
                t.push(format!("hodnotenie {r}/5"));
            }
            if let Some(p) = z.cesta.parent() {
                t.push(p.display().to_string());
            }
        }
        if let Some(m) = &self.katalog_sprava {
            t.push(m.clone());
        }
        if t.is_empty() {
            t.push("Enter alebo kliknutie otvorí fotku · Esc zavrie katalóg".into());
        }
        t.join(" · ")
    }

    fn kresli_meta(&self, p: &mut Platno, y: usize) {
        let p = &mut panel::PlatnoVMierke { p, m: self.mierka_ui };
        let u = self.rozlozenie_meta();
        panel::kresli_meta(p, &self.pismo, self.tema(), y as i32, &u, self.chyba_xmp.as_deref());
    }

    /// Prvky riadku hodnotenia (Lupeň) a ich bublina – kreslia sa po obraze a ovládaní priblíženia.
    fn kresli_meta_lupena(&self, k: &mut Kreslic) {
        if let Some(p) = self.plocha_meta() {
            p.kresli(k, self.tema());
        }
    }

    /// Výber orezania: stmavené okolie, rám, tretiny, úchopy a rozmer v bodoch.
    fn kresli_orezanie(
        &self,
        p: &mut Platno,
        o: &Orezanie,
        s: &Snimka,
        (ox, oy): (f32, f32),
        z: f32,
        (hore, h): (usize, usize),
    ) {
        let (x, y, w, vy) = o.vysledok();
        // body rozhrania → pixely; čiary hrubé 1 bod
        let m = self.mierka_ui;
        let na_obrazovku =
            |bx: f32, by: f32| (((ox + bx * z) * m).round() as i32, ((oy + by * z) * m).round() as i32);
        let t = (m.round() as i32).max(1);
        let (hore, h) = {
            let h0 = (hore as f32 * m).round() as usize;
            (h0, ((hore + h) as f32 * m).round() as usize - h0)
        };
        let (ix0, iy0) = na_obrazovku(0.0, 0.0);
        let (ix1, iy1) = na_obrazovku(s.sirka as f32, s.vyska as f32);
        let (sx0, sy0) = na_obrazovku(x as f32, y as f32);
        let (sx1, sy1) = na_obrazovku((x + w) as f32, (y + vy) as f32);
        let (pw, ph) = (p.sirka as i32, p.vyska as i32);
        let (r0, r1) = (iy0.max(hore as i32), iy1.min((hore + h) as i32).min(ph));
        for r in r0.max(0)..r1 {
            for c in ix0.max(0)..ix1.min(pw) {
                if c < sx0 || c >= sx1 || r < sy0 || r >= sy1 {
                    let i = r as usize * p.sirka + c as usize;
                    p.body[i] = orchidea_pismo::zmiesaj(p.body[i], 0, 150);
                }
            }
        }
        // obdĺžnik zmiešaný s farbou, orezaný na plochu obrazu (nezasiahne panel ani riadky pod obrazom)
        let dolu = ((hore + h) as i32).min(ph);
        let ciara = |p: &mut Platno, x: i32, y: i32, cw: i32, ch: i32, f: Farba, a: u8| {
            for r in y.max(hore as i32)..(y + ch).min(dolu) {
                for c in x.max(0)..(x + cw).min(pw) {
                    let i = r as usize * p.sirka + c as usize;
                    p.body[i] = orchidea_pismo::zmiesaj(p.body[i], f, a);
                }
            }
        };
        // tretiny (pravidlo tretín) a rám
        for k in 1..3 {
            let tx = sx0 + (sx1 - sx0) * k / 3;
            let ty = sy0 + (sy1 - sy0) * k / 3;
            ciara(p, tx, sy0, t, sy1 - sy0, 0xFFFFFF, 70);
            ciara(p, sx0, ty, sx1 - sx0, t, 0xFFFFFF, 70);
        }
        ciara(p, sx0, sy0, sx1 - sx0, t, 0xFFFFFF, 255);
        ciara(p, sx0, sy1 - t, sx1 - sx0, t, 0xFFFFFF, 255);
        ciara(p, sx0, sy0, t, sy1 - sy0, 0xFFFFFF, 255);
        ciara(p, sx1 - t, sy0, t, sy1 - sy0, 0xFFFFFF, 255);
        // úchopy a rozmer kreslí `kresli_uchopy` v dizajnovom systéme
    }

    /// Výber orezania na obrazovke (x0, y0, x1, y1) a zvislý rozsah plochy fotky.
    fn vyber_na_obrazovke(&self) -> Option<(Okraje, (f32, f32))> {
        let (o, s) = (self.orezanie.as_ref()?, self.aktualna()?);
        let (w, h) = self.plocha();
        let hore = self.hore() as f32;
        let z = self.mierka(&s);
        let ox = w as f32 / 2.0 + self.posun.0 - s.sirka as f32 * z / 2.0;
        let oy = h as f32 / 2.0 + self.posun.1 - s.vyska as f32 * z / 2.0 + hore;
        let (x, y, vw, vh) = o.vysledok();
        let n = |bx: usize, by: usize| ((ox + bx as f32 * z).round(), (oy + by as f32 * z).round());
        let (x0, y0) = n(x, y);
        let (x1, y1) = n(x + vw, y + vh);
        Some(((x0, y0, x1, y1), (hore, hore + h as f32)))
    }

    /// Úchopy výberu orezania: rohy v tvare L, úchopy v strede hrán (ťahá sa aj za hrany) a rozmer v bodoch
    /// (variant A návrhu, `pohlad_a_orezanie.png`). Úchop pod myšou je v akcente.
    fn kresli_uchopy(&self, k: &mut Kreslic) {
        let (Some(o), Some(((x0, y0, x1, y1), (hore, dolu)))) =
            (self.orezanie.as_ref(), self.vyber_na_obrazovke())
        else {
            return;
        };
        let farba = |u: Uchop| if o.pod_mysou == Some(u) { self.tema().akcent } else { 0xFFFFFF };
        let (d, hr) = (20.0f32.min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(6.0), 4.0);
        // rohy: dve ramená zvonka rámu
        for (u, x, y, sx, sy) in [
            (Uchop::LavyHorny, x0, y0, 1.0, 1.0),
            (Uchop::PravyHorny, x1, y0, -1.0, 1.0),
            (Uchop::LavyDolny, x0, y1, 1.0, -1.0),
            (Uchop::PravyDolny, x1, y1, -1.0, -1.0),
        ] {
            // vodorovné rameno smerom dovnútra (sx), zvislé smerom dovnútra (sy); obe na ráme
            let ax = if sx > 0.0 { x - hr / 2.0 } else { x - d + hr / 2.0 };
            let vy = if sy > 0.0 { y - hr / 2.0 } else { y - d + hr / 2.0 };
            k.obdlznik(ax, y - hr / 2.0, d, hr, 1.0, farba(u));
            k.obdlznik(x - hr / 2.0, vy, hr, d, 1.0, farba(u));
        }
        let (cx, cy) = (((x0 + x1) / 2.0).round(), ((y0 + y1) / 2.0).round());
        k.obdlznik(cx - d / 2.0, y0 - hr / 2.0, d, hr, 1.0, farba(Uchop::Horny));
        k.obdlznik(cx - d / 2.0, y1 - hr / 2.0, d, hr, 1.0, farba(Uchop::Dolny));
        k.obdlznik(x0 - hr / 2.0, cy - d / 2.0, hr, d, 1.0, farba(Uchop::Lavy));
        k.obdlznik(x1 - hr / 2.0, cy - d / 2.0, hr, d, 1.0, farba(Uchop::Pravy));
        // rozmer v bodoch na tmavom štítku vnútri výberu (pri malom výbere pod ním), vždy v ploche fotky
        let (_, _, w, h) = o.vysledok();
        let mut t = format!("{w} × {h}");
        if o.mriezka.is_some() {
            t += " · bezstratovo";
        }
        let tw = k.sirka_cisel(&t, TEXT_REZ) + 20.0;
        let (lx, mut ly) = (x0 + 8.0, y0 + 8.0);
        if y1 - y0 < 44.0 {
            ly = y1 + 8.0;
        }
        let ly = ly.clamp(hore + 4.0, (dolu - 26.0).max(hore + 4.0));
        k.obdlznik_a(lx, ly, tw, 22.0, 11.0, 0x101113, 210.0);
        let z = orchidea_vzhlad::kreslic::zakladna_v_strede(ly, 22.0, TEXT_REZ);
        k.cisla(&t, lx + 10.0, z, TEXT_REZ, 0xFFFFFF);
    }

    /// Lišta nástrojov s bublinou pod kurzorom.
    fn kresli_listu(&self, k: &mut Kreslic) {
        if !self.panel_viditelny() {
            return;
        }
        let u = self.rozlozenie();
        let nazov = self.nazov_listy();
        // pozadie, meno súboru a oddeľovače kreslí lišta, tlačidlá a ich bublinu Lupeň
        panel::kresli(
            k,
            self.tema(),
            &u,
            &nazov,
            None,
            |pv| self.povel_aktivny(pv),
            |pv| self.nastroj_zapnuty(pv),
        );
        if let Some(p) = self.plocha_listy() {
            p.kresli(k, self.tema());
        }
    }

    /// Nástroj lišty je zapnutý (pásik pod ikonou).
    fn nastroj_zapnuty(&self, pv: Povel) -> bool {
        match (pv, &self.orezanie) {
            (Povel::OrezPomer(x), Some(o)) => o.pomer == x,
            (Povel::Oznac, _) => self.oznaceny.is_some() && self.oznaceny == Some(self.aktualny),
            (Povel::Orezat, Some(_)) => true,
            (Povel::Rezim, _) => self.oznaceny.is_some() && self.rezim != Rezim::Jeden,
            (Povel::Nastavenia, _) => self.karta_nastaveni.is_some(),
            _ => false,
        }
    }

    /// V3 krok 2d: tlačidlá lišty na Lupeni – miesta z rozloženia lišty, zapnuté a vypnuté povely zo stavu
    /// prehliadača; konajú pri stlačení, bublina pod lištou. Hranice siahajú pod lištu (bublina nad fotkou).
    fn plocha_listy(&self) -> Option<Plocha<&'static str>> {
        if !self.panel_viditelny() {
            return None;
        }
        let hranice = Obdlznik::novy(0.0, 0.0, self.sirka as f32, panel::VYSKA as f32 + 52.0);
        let mut p = Plocha::nova(hranice, Pozadie::Ziadne, self.mierka_ui);
        p.nastav_klik_pri_stlaceni(true);
        let spodok = panel::Y_TLACIDLA + panel::VYSKA_TLACIDLA;
        p.nastav_bublinu_pod(Some(panel::VYSKA as f32 + 6.0 - spodok));
        for m in self.rozlozenie() {
            let panel::Prvok::Tlacidlo(tl) = m.prvok else { continue };
            let prvok = Prvok::Tlacidlo {
                druh: tl.druh,
                ikona: tl.ikona,
                text: (!m.text.is_empty()).then(|| m.text.to_string()),
                tip: Some(tl.tip.to_string()),
                klaves: tl.klaves.map(str::to_string),
                vybrane: self.nastroj_zapnuty(tl.povel),
                male: false,
            };
            let r = Obdlznik::novy(m.x, panel::Y_TLACIDLA, m.sirka, panel::VYSKA_TLACIDLA);
            p.pridaj_na(&self.pismo, tl.id, prvok, r);
            p.vypni(tl.id, !self.povel_aktivny(tl.povel));
        }
        p.obnov_stav(self.stav_listy.clone());
        Some(p)
    }

    /// V3 krok 2d: vstup do tlačidiel lišty (Lupeň); `None` = vstup patrí inam.
    fn vstup_listy(&mut self, v: &Vstup) -> Option<bool> {
        if self.napoveda {
            return None;
        }
        let mut p = self.plocha_listy()?;
        let pred = p.stav();
        let vstup = match *v {
            Vstup::Mys { x, y } => orchidea_lupen::Vstup::Pohyb { x, y },
            Vstup::Klik { x, y } => orchidea_lupen::Vstup::Stlac { x, y, tlacidlo: TlacidloMysi::Lave },
            _ => return None,
        };
        let (x, y) = match vstup {
            orchidea_lupen::Vstup::Pohyb { x, y } | orchidea_lupen::Vstup::Stlac { x, y, .. } => (x, y),
            _ => (-1.0, -1.0),
        };
        let jeho = p.prvok_na(x, y).is_some();
        if jeho && matches!(vstup, orchidea_lupen::Vstup::Stlac { .. }) {
            self.dokonci_tah_panela();
        }
        let o = p.spracuj(vstup);
        // tlačidlo sa nepúšťa (koná pri stlačení) – stlačenie sa hneď uvoľní, aby ďalší vstup išiel inam
        if matches!(vstup, orchidea_lupen::Vstup::Stlac { .. }) {
            p.spracuj(orchidea_lupen::Vstup::Pusti { x, y, tlacidlo: TlacidloMysi::Lave });
        }
        self.stav_listy = p.stav();
        let mut zmena = self.stav_listy != pred;
        if !jeho {
            if zmena {
                self.zmena = true;
            }
            return None;
        }
        // nad tlačidlom lišty: iné zvýraznenia zhasnú
        zmena |= self.pod_mysou.take().is_some()
            | self.pod_mysou_uprav.take().is_some()
            | self.stav_meta.pod_mysou.take().is_some();
        for a in o.akcie {
            if let Akcia::Klik(id) = a
                && let Some(pv) = self.rozlozenie().iter().find_map(|m| match m.prvok {
                    panel::Prvok::Tlacidlo(t) if t.id == id => Some(t.povel),
                    _ => None,
                })
            {
                self.klik_v_paneli = true;
                zmena |= self.vstup(Vstup::Povel(pv));
            }
        }
        if zmena {
            self.zmena = true;
        }
        Some(zmena)
    }

    /// Pravý panel úprav s bublinou pod kurzorom.
    fn kresli_panel_uprav(&self, k: &mut Kreslic) {
        let Some(r) = self.rozlozenie_uprav() else { return };
        let histogram = self.histogram();
        let udaje = self.udaje_panela();
        let hodnotenie = self.hodnotenie_a_kluce().and_then(|m| m.0);
        let stav = panel_uprav::StavPanela {
            svetlo: self.svetlo(),
            aktivny: self.panel_uprav_aktivny(),
            rozmer: self.aktualna().map(|s| (s.sirka, s.vyska)),
            pod_mysou: self.pod_mysou_uprav,
            tah: self.tah_posuvnika.map(|t| t.svetlo),
            histogram: histogram.as_ref(),
            hodnotenie,
            vstup: self.kluc_vstup.as_deref(),
            udaje: &udaje,
            chyba: self.chyba_xmp.as_deref(),
            rozmer_vstup: self.rozmer_vstup.as_ref().map(|(q, t)| (*q, t.as_str())),
            orezanie: self.orezanie.as_ref().map(|o| {
                let (_, _, w, h) = o.vysledok();
                panel_uprav::StavOrezania {
                    pomer: o.pomer,
                    na_vysku: o.na_vysku,
                    rozmer: (w, h),
                    mriezka: o.mriezka.map(|m| m.mcu),
                    potvrdit: !o.cely_obraz(),
                }
            }),
        };
        panel_uprav::kresli(k, self.tema(), &r, &stav);
        // V3: prvky na Lupeni (Svetlo, Zmenšiť, panel orezania) kreslí Lupeň (aj ich bublinu)
        if let Some(p) = self.plocha_panela(&r) {
            p.kresli(k, self.tema());
        }
        if let Some(pr) =
            self.pod_mysou_uprav.filter(|p| self.tah_posuvnika.is_none() && !Self::na_lupeni(*p))
            && let Some((cx, cy)) = r.stred(pr)
        {
            let tip_meta = pr.ako_meta().map(|m| panel::tip_meta(m, hodnotenie));
            let (tip, klaves) = match &tip_meta {
                Some(t) => (t.as_str(), None),
                None => pr.tip(),
            };
            let tw = k.sirka(tip, orchidea_vzhlad::miery::TEXT);
            let kw = klaves.map_or(0.0, |s| k.sirka(s, orchidea_vzhlad::miery::POPIS) + 20.0);
            let w = tw + 20.0 + kw;
            let cx = cx.min(self.sirka as f32 - 4.0 - w / 2.0).max(4.0 + w / 2.0);
            let y = if matches!(pr, PrvokPanela::Posuvnik(_)) { cy - 18.0 } else { cy - 16.0 };
            orchidea_vzhlad::prvky::bublina(k, self.tema(), cx, y - 2.0, tip, klaves);
        }
    }

    fn text_udajov(&self, b: Option<&Snimka>, a: Option<&Snimka>) -> String {
        let meno = |i: usize| {
            self.polozky
                .get(i)
                .and_then(|p| p.cesta.file_name())
                .map(|m| m.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        let mut t = String::new();
        if let Some(b) = b {
            t = format!("{} · {} · {:.0} %", meno(self.aktualny), b.popis, self.percenta(b));
        }
        if let (Some(ia), Some(b)) = (self.oznaceny, a.and(b)) {
            // písmo STONKA nemá „|“ ani „−“ – použijú sa „/“ a „-“
            let rezim = match self.rezim {
                Rezim::Jeden => "A označený (C = porovnať)",
                Rezim::Deleny => "delený A / B",
                Rezim::Rozdiel => "rozdiel A-B × 8",
            };
            t = format!("A: {} · B: {} · {:.0} % · {rezim}", meno(ia), meno(self.aktualny), self.percenta(b));
            match &self.miery {
                Some((x, y, Ok(m))) if (*x, *y) == (ia, self.aktualny) => {
                    let ssim = m.ssim.map_or("–".into(), |s| format!("{s:.4}"));
                    let psnr = if m.psnr.is_finite() { format!("{:.2} dB", m.psnr) } else { "zhoda".into() };
                    t += &format!(" · PSNR {psnr} · SSIM {ssim} · najviac {}", m.najviac);
                }
                Some((x, y, Err(e))) if (*x, *y) == (ia, self.aktualny) => t += &format!(" · {e}"),
                _ if self.rezim != Rezim::Jeden => t += " · počítam…",
                _ => {}
            }
        }
        if let Some(o) = &self.orezanie {
            let (_, _, w, h) = o.vysledok();
            t = format!(
                "Orezanie {w} × {h} · ťahajte rohy a okraje, vnútri posun · Enter orezať, Esc zrušiť"
            );
            if let Some(m) = o.mriezka {
                t += &format!(" · JPEG bezstratovo (začiatok na mriežke {} × {})", m.mcu.0, m.mcu.1);
            }
            return t;
        }
        if let Some(h) = self.historie.get(&self.aktualny).filter(|h| !h.aktivne().is_empty()) {
            t += &format!(" · úprav: {} (Ctrl+Z späť, Ctrl+S uložiť)", h.aktivne().len());
        }
        if let Some(m) = &self.sprava {
            t += &format!(" · {m}");
        }
        if self.polozky.len() > 1 {
            t += &format!(" · {}/{}", self.aktualny + 1, self.polozky.len());
        }
        t
    }

    /// Počet obrázkov v priečinku.
    pub fn pocet(&self) -> usize {
        self.polozky.len()
    }
}

/// Nakreslí náhľad so stredom v (cx, cy) bodoch rozhrania; bod náhľadu má rozmer jedného bodu rozhrania (pri
/// mierke prostredia nad 1 sa zväčší z pyramídy náhľadu).
fn kresli_nahlad(k: &mut Kreslic, n: &Snimka, cx: i32, cy: i32) {
    let m = k.mierka;
    let p = &mut k.p;
    let (nx, ny) = (cx - n.sirka as i32 / 2, cy - n.vyska as i32 / 2);
    if m == 1.0 {
        let d = &n.urovne[0].2;
        for r in 0..n.vyska {
            for s in 0..n.sirka {
                let (px, py) = (nx + s as i32, ny + r as i32);
                if px >= 0 && (px as usize) < p.sirka && py >= 0 && (py as usize) < p.vyska {
                    p.body[py as usize * p.sirka + px as usize] =
                        na_pozadi(d[r * n.sirka + s], px as usize, py as usize, 1.0);
                }
            }
        }
        return;
    }
    let na_px = |v: i32| (v as f32 * m).round() as i32;
    let (x0, y0) = (na_px(nx), na_px(ny));
    let (x1, y1) = (na_px(nx + n.sirka as i32), na_px(ny + n.vyska as i32));
    let (sx, sy) = (n.sirka as f32 / (x1 - x0).max(1) as f32, n.vyska as f32 / (y1 - y0).max(1) as f32);
    for py in y0.max(0)..y1.min(p.vyska as i32) {
        for px in x0.max(0)..x1.min(p.sirka as i32) {
            let b = n.bod((px - x0) as f32 * sx + sx / 2.0, (py - y0) as f32 * sy + sy / 2.0, m);
            p.body[py as usize * p.sirka + px as usize] = na_pozadi(b, px as usize, py as usize, m);
        }
    }
}

/// Zloží bod s alfou na šachovnicu (políčka 8 × 8 bodov rozhrania; `x`, `y` a `m` v pixeloch).
/// Jeden riadok merania [`zmeraj_zobrazenie`].
#[derive(Debug, Clone)]
pub struct MeranieZobrazenia {
    /// zariadenie GPU (popis)
    pub zariadenie: String,
    /// pixelov obrazovky na bod fotky
    pub mierka: f32,
    /// živá úprava: „bez“ alebo „sýtosť“
    pub uprava: &'static str,
    /// medián snímky na procesore (ms) – pri úprave vrátane úprav úrovní pyramídy (živý náhľad bez GPU)
    pub procesor_ms: f64,
    /// prvá snímka na GPU vrátane nahrania úrovne (ms)
    pub gpu_prva_ms: f64,
    /// medián ďalších snímok na GPU (ms)
    pub gpu_ms: f64,
    /// bodov, v ktorých sa GPU líši od procesora, a najväčší rozdiel zložky (0–255)
    pub rozdielnych: usize,
    pub najviac: u32,
}

/// V3 krok 3 – meranie zobrazenia fotky na skutočnom GPU (príkaz `prikazy gpu`): plocha `sirka × vyska` s fotkou
/// prispôsobenou, 1 : 1 a 2× priblíženou, bez úpravy a so živou sýtosťou – procesor (ako okno Pohľadu) proti každému
/// GPU (`gpu::vsetky_zariadenia`, aj vektorový vykonávač). Čas procesora a GPU je medián `opakovani` snímok; prvá
/// snímka GPU zvlášť (nahranie úrovne do trvalého bufferu).
pub fn zmeraj_zobrazenie(
    obraz: Obraz,
    sirka: usize,
    vyska: usize,
    opakovani: usize,
) -> orchidea_jadro::Vysledok<Vec<MeranieZobrazenia>> {
    let s = Arc::new(Snimka::z_obrazu(obraz, String::new())?);
    let opakovani = opakovani.max(1);
    let median = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    let prisposobena = (sirka as f32 / s.sirka as f32).min(vyska as f32 / s.vyska as f32);
    let zariadenia = orchidea_gpu::zariadenie::vsetky_zariadenia().0;
    let mut von = Vec::new();
    for zp in [prisposobena, 1.0, 2.0] {
        // stred fotky v strede plochy
        let ox = sirka as f32 / 2.0 - s.sirka as f32 * zp / 2.0;
        let oy = vyska as f32 / 2.0 - s.vyska as f32 * zp / 2.0;
        let ixs: Vec<f32> = (0..sirka).map(|x| (x as f32 + 0.5 - ox) / zp).collect();
        let iys: Vec<f32> = (0..vyska).map(|y| (y as f32 + 0.5 - oy) / zp).collect();
        for (meno, uprava) in [("bez", UpravaBodov::Ziadna), ("sýtosť", UpravaBodov::Sytost(1.5))] {
            // procesor: to isté ako kresli_prehliadac pri jednej fotke (živá úprava – úrovne pyramídy nanovo)
            let mut ocak = Vec::new();
            let mut casy = Vec::new();
            for _ in 0..opakovani {
                let t = std::time::Instant::now();
                let upravena;
                let b: &Snimka = match uprava {
                    UpravaBodov::Ziadna => &s,
                    _ => {
                        upravena = s.s_upravou(zp, &uprava);
                        &upravena
                    }
                };
                let st = b.stlpce(&ixs, zp);
                let mut body = vec![0u32; sirka * vyska];
                paralel::pre_kusy(&mut body, sirka.max(1), |y, riadok| {
                    let iy = iys[y];
                    if iy < 0.0 || iy >= b.vyska as f32 {
                        return;
                    }
                    let r = b.riadok_stlpcov(&st, iy);
                    b.kresli_riadok(&st, r, &ixs, y, 1.0, riadok);
                });
                casy.push(t.elapsed().as_secs_f64() * 1e3);
                ocak = body;
            }
            let procesor_ms = median(casy);
            for z in &zariadenia {
                let mut g = GpuFotky::nove(z.clone());
                let t = std::time::Instant::now();
                let Some(mut body) = g.kresli(&s, &ixs, &iys, zp, 0, 8, 0, &uprava) else { continue };
                let gpu_prva_ms = t.elapsed().as_secs_f64() * 1e3;
                let mut casy = Vec::new();
                for _ in 0..opakovani {
                    let t = std::time::Instant::now();
                    if let Some(b) = g.kresli(&s, &ixs, &iys, zp, 0, 8, 0, &uprava) {
                        body = b;
                    }
                    casy.push(t.elapsed().as_secs_f64() * 1e3);
                }
                // body mimo fotky: procesor ich nechal 0 (= pozadie 0 pri GPU)
                let rozdielnych = body.iter().zip(&ocak).filter(|(a, b)| a != b).count();
                let najviac = body
                    .iter()
                    .zip(&ocak)
                    .flat_map(|(a, b)| {
                        (0..3).map(move |c| ((a >> (8 * c)) & 255).abs_diff((b >> (8 * c)) & 255))
                    })
                    .max()
                    .unwrap_or(0);
                von.push(MeranieZobrazenia {
                    zariadenie: z.popis().to_string(),
                    mierka: zp,
                    uprava: meno,
                    procesor_ms,
                    gpu_prva_ms,
                    gpu_ms: median(casy),
                    rozdielnych,
                    najviac,
                });
            }
        }
    }
    Ok(von)
}

fn na_pozadi(b: [u8; 4], x: usize, y: usize, m: f32) -> Farba {
    // nepriehľadný bod: (v · 255 + 127) / 255 = v – šachovnica netreba
    if b[3] == 255 {
        return ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
    }
    let bunka = ((8.0 * m).round() as usize).max(1);
    let s = if ((x / bunka) + (y / bunka)).is_multiple_of(2) { 0x3A } else { 0x2E };
    let a = b[3] as u32;
    let c = |v: u8| (v as u32 * a + s * (255 - a) + 127) / 255;
    (c(b[0]) << 16) | (c(b[1]) << 8) | c(b[2])
}

#[cfg(test)]
mod skusky_mierky {
    //! Mierka prostredia (HiDPI): rozloženie v bodoch rozhrania, fotka v pixeloch, 100 % = 1 : 1.
    use super::*;
    use orchidea_formaty::{Model, Obraz, Vzorky};

    fn fotky(meno: &str) -> PathBuf {
        let koren = std::env::temp_dir().join(format!("pohlad_mierka_{meno}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&koren);
        std::fs::create_dir_all(&koren).unwrap();
        for (i, m) in ["a.png", "b.png", "c.png"].iter().enumerate() {
            let mut v = Vec::with_capacity(96 * 64 * 3);
            for y in 0..64u32 {
                for x in 0..96u32 {
                    v.extend_from_slice(&[(x * 2) as u8, (y * 3) as u8, 60 * i as u8 + 30]);
                }
            }
            let o = Obraz::novy(96, 64, Model::Rgb, false, Vzorky::U8(v)).unwrap();
            std::fs::write(
                koren.join(m),
                orchidea_formaty::zapis(&o, orchidea_formaty::Format::Png).unwrap(),
            )
            .unwrap();
        }
        koren
    }

    fn cakaj(p: &mut Prehliadac) {
        let start = std::time::Instant::now();
        while p.pracuje() && start.elapsed() < std::time::Duration::from_secs(30) {
            p.spracuj_pozadie();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        p.spracuj_pozadie();
    }

    fn prehliadac(koren: &Path, px: (usize, usize), m: f32) -> Prehliadac {
        let mut p = Prehliadac::novy(Arc::new(|| {}));
        p.vstup(Vstup::Mierka(m));
        p.vstup(Vstup::Velkost { sirka: px.0, vyska: px.1 });
        p.vstup(Vstup::Otvor(koren.join("b.png")));
        cakaj(&mut p);
        p
    }

    fn snimka(p: &mut Prehliadac) -> Platno {
        let mut pl = Platno::nove(1, 1, 0);
        p.vykresli(&mut pl);
        pl
    }

    /// Priemerný rozdiel zložiek medzi snímkou pri mierke 1 a snímkou pri mierke 2 zmenšenou priemerom 2 × 2.
    fn rozdiel_po_zmenseni(a: &Platno, b: &Platno) -> f64 {
        assert_eq!((b.sirka, b.vyska), (a.sirka * 2, a.vyska * 2));
        let mut sucet = 0u64;
        for y in 0..a.vyska {
            for x in 0..a.sirka {
                for c in [16, 8, 0] {
                    let z = |dx: usize, dy: usize| (b.body[(2 * y + dy) * b.sirka + 2 * x + dx] >> c) & 0xFF;
                    let priemer = (z(0, 0) + z(1, 0) + z(0, 1) + z(1, 1) + 2) / 4;
                    sucet += (priemer as i64 - ((a.body[y * a.sirka + x] >> c) & 0xFF) as i64).unsigned_abs();
                }
            }
        }
        sucet as f64 / (a.sirka * a.vyska * 3) as f64
    }

    /// V2 – živý náhľad posuvníka: počas ťahania sa na pozadí nič nepočíta a obraz sa mení hneď (náhľad z úrovní
    /// pyramídy); po pustení plný výpočet a výsledok blízky náhľadu (pri mierke 1 aj 2, fotka väčšia ako okno).
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn zivy_nahlad_posuvnika_svetla() {
        let koren = std::env::temp_dir().join(format!("pohlad_v2_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&koren);
        std::fs::create_dir_all(&koren).unwrap();
        let (fw, fh) = (1600u32, 1100u32);
        let mut v = Vec::with_capacity((fw * fh * 3) as usize);
        for y in 0..fh {
            for x in 0..fw {
                v.extend_from_slice(&[
                    (x * 255 / fw) as u8,
                    (y * 255 / fh) as u8,
                    ((x + y) % 256) as u8 / 2 + 40,
                ]);
            }
        }
        let o = Obraz::novy(fw as usize, fh as usize, Model::Rgb, false, Vzorky::U8(v)).unwrap();
        std::fs::write(
            koren.join("b.png"),
            orchidea_formaty::zapis(&o, orchidea_formaty::Format::Png).unwrap(),
        )
        .unwrap();
        for (m, sv) in [
            (1.0f32, Svetlo::Jas),
            (2.0, Svetlo::Jas),
            (1.0, Svetlo::Sytost),
            (2.0, Svetlo::Sytost),
            (1.0, Svetlo::Teplota),
        ] {
            let mut p = prehliadac(&koren, ((1200.0 * m) as usize, (800.0 * m) as usize), m);
            let pred = snimka(&mut p);
            let r = p.rozlozenie_uprav().expect("panel úprav");
            let (x0, y) = r.bod_polohy(sv, 0.0).unwrap();
            let (x1, _) = r.bod_polohy(sv, 0.5).unwrap();
            p.vstup(Vstup::Klik { x: x0, y });
            p.vstup(Vstup::Tahaj { dx: x1 - x0, dy: 0.0 });
            let nic_na_pozadi = !p.cakajuce.iter().any(|z| matches!(z, Ziadost::Uprav(..)));
            assert!(nic_na_pozadi, "mierka {m}: počas ťahania sa plný výpočet nespúšťa");
            let nahlad = snimka(&mut p);
            // V3 krok 3: s GPU (vektorový vykonávač) procesor úrovne nepočíta, úpravu urobí kernel – okno bod po bode
            // rovnaké ako živý náhľad na procesore
            let mut q = prehliadac(&koren, ((1200.0 * m) as usize, (800.0 * m) as usize), m);
            q.gpu = Some(GpuFotky::nove(Arc::new(orchidea_gpu::zariadenie::Procesor::vektorovy())));
            snimka(&mut q);
            q.vstup(Vstup::Klik { x: x0, y });
            q.vstup(Vstup::Tahaj { dx: x1 - x0, dy: 0.0 });
            let zaklad = q.nahlad_tahu.as_ref().map(|n| n.zaklad.clone());
            assert!(
                q.aktualna_s_upravou()
                    .is_some_and(|(s, u)| u.is_some() && zaklad.is_some_and(|z| Arc::ptr_eq(&s, &z))),
                "mierka {m}: s GPU je náhľad obraz pred ťahaním a úpravu robí kernel"
            );
            let nahlad_gpu = snimka(&mut q);
            let zle = nahlad_gpu.body.iter().zip(&nahlad.body).filter(|(a, b)| a != b).count();
            assert_eq!(zle, 0, "mierka {m}, {sv:?}: náhľad na GPU sa líši v {zle} bodoch");
            q.vstup(Vstup::Pusti { x: x1, y });
            if !q.upravene.contains_key(&q.aktualny) {
                assert!(
                    q.nahlad_do.as_ref().is_some_and(|n| n.4.is_some()),
                    "mierka {m}: po pustení kreslí úpravu ďalej kernel"
                );
            }
            cakaj(&mut q);
            let jas = |pl: &Platno| pl.body.iter().map(|b| ((b >> 8) & 0xFF) as u64).sum::<u64>();
            // pestrosť: rozdiely zložiek bodu
            let pestrost = |pl: &Platno| {
                pl.body
                    .iter()
                    .map(|b| {
                        let (r, g, bl) = ((b >> 16) & 0xFF, (b >> 8) & 0xFF, b & 0xFF);
                        (r.abs_diff(g) + g.abs_diff(bl)) as u64
                    })
                    .sum::<u64>()
            };
            // teplejšie: červená voči modrej rastie
            let tepla = |pl: &Platno| {
                pl.body.iter().map(|b| ((b >> 16) & 0xFF) as i64 - (b & 0xFF) as i64).sum::<i64>()
            };
            match sv {
                Svetlo::Jas => assert!(jas(&nahlad) > jas(&pred), "mierka {m}: náhľad je hneď svetlejší"),
                Svetlo::Teplota => {
                    assert!(tepla(&nahlad) > tepla(&pred), "mierka {m}: náhľad je hneď teplejší")
                }
                _ => assert!(pestrost(&nahlad) > pestrost(&pred), "mierka {m}: náhľad je hneď sýtejší"),
            }
            // pustenie tlačidla → plný výpočet hneď (nie až pri ďalšom pohybe myši), kým nepríde, ostáva náhľad
            p.vstup(Vstup::Pusti { x: x1, y });
            assert!(p.tah_posuvnika.is_none(), "mierka {m}: ťahanie skončilo pustením");
            assert!(
                p.cakajuce.iter().any(|z| matches!(z, Ziadost::Uprav(..))),
                "mierka {m}: plný výpočet po pustení"
            );
            // kým nepríde plný výpočet, ukazuje sa náhľad (nie obraz pred ťahaním)
            if !p.upravene.contains_key(&p.aktualny) {
                let s = p.aktualna().unwrap();
                assert!(
                    p.nahlad_do.as_ref().is_some_and(|n| Arc::ptr_eq(&s, &n.2)),
                    "mierka {m}: náhľad do výsledku"
                );
            }
            cakaj(&mut p);
            let plny = snimka(&mut p);
            assert_eq!(
                p.historie.get(&p.aktualny).map(|h| h.aktivne().len()),
                Some(1),
                "jeden krok histórie"
            );
            // náhľad (tabuľka na zmenšených úrovniach) a plný výpočet sa líšia len zaokrúhlením a poradím priemeru;
            // len plocha fotky (lišta a panel sa po pustení menia podľa myši)
            let (pw, ph) = p.plocha();
            let x_po = (pw as f32 * m) as usize;
            let (y_od, y_po) = ((p.hore() as f32 * m) as usize, ((p.hore() + ph) as f32 * m) as usize);
            let (mut sucet, mut n) = (0f64, 0f64);
            for yy in y_od..y_po {
                for xx in 0..x_po {
                    let (a, b) = (nahlad.body[yy * nahlad.sirka + xx], plny.body[yy * plny.sirka + xx]);
                    for c in 0..3 {
                        sucet +=
                            (((a >> (8 * c)) & 0xFF) as i32 - ((b >> (8 * c)) & 0xFF) as i32).abs() as f64;
                    }
                    n += 3.0;
                }
            }
            let r = sucet / n;
            assert!(r < 1.5, "{sv:?}, mierka {m}: náhľad sa od plného výpočtu líši priemerne o {r:.2}");
        }
        let _ = std::fs::remove_dir_all(&koren);
    }

    /// Kliknutie na posuvník bez pustenia (samotest, okno bez správy o pustení) a hneď Späť na lište: ťahanie
    /// v Lupeni sa dokončí, kliknutie patrí lište – úprava sa vráti (rozhodca „posuvník Jas a Späť“).
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn klik_na_posuvnik_a_spat_na_liste() {
        let koren = fotky("jas_spat");
        let mut p = prehliadac(&koren, (1200, 800), 1.0);
        let (x, y) = p.tlacidlo("jas_viac").unwrap();
        p.vstup(Vstup::Klik { x, y });
        assert!(p.historie.get(&p.aktualny).is_some_and(|h| !h.aktivne().is_empty()), "jas zmenený");
        let (x, y) = p.tlacidlo("spat").unwrap();
        p.vstup(Vstup::Klik { x, y });
        assert!(p.historie.get(&p.aktualny).is_none_or(|h| h.aktivne().is_empty()), "Späť vrátilo jas");
        assert!(p.tah_posuvnika.is_none() && !p.stav_panela.tahanie, "ťahanie dokončené");
    }

    /// V3 krok 2b: panel orezania na Lupeni – štítok pomeru, na výšku, Zrušiť (konajú pri stlačení ako lišta),
    /// bublina štítku pod myšou; Zmenšiť na polovicu v paneli úprav. Pri mierke 1 aj 2.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn panel_orezania_na_lupeni() {
        let koren = fotky("orez_lupen");
        for m in [1.0, 2.0] {
            let mut p = prehliadac(&koren, ((1200.0 * m) as usize, (800.0 * m) as usize), m);
            let stred =
                |p: &Prehliadac, pr: PrvokPanela| p.rozlozenie_uprav().and_then(|r| r.stred(pr)).unwrap();
            // Zmenšiť na polovicu – kliknutie zmenší obraz (krok histórie)
            let (x, y) = stred(&p, PrvokPanela::Zmensit);
            assert!(p.vstup(Vstup::Klik { x, y }), "mierka {m}: Zmenšiť");
            assert!(p.historie.get(&p.aktualny).is_some_and(|h| !h.aktivne().is_empty()), "mierka {m}");
            p.vstup(Vstup::Pusti { x, y });
            p.vstup(Vstup::Povel(Povel::Spat));
            p.vstup(Vstup::Povel(Povel::Orezat));
            cakaj(&mut p);
            let (x, y) = stred(&p, PrvokPanela::Pomer(Pomer::P4x3));
            p.vstup(Vstup::Mys { x, y });
            assert_eq!(p.stav_panela.pod_mysou, Some(PrvokPanela::Pomer(Pomer::P4x3)));
            p.vstup(Vstup::Klik { x, y });
            p.vstup(Vstup::Pusti { x, y });
            assert_eq!(p.orezanie.as_ref().map(|o| o.pomer), Some(Pomer::P4x3), "mierka {m}: pomer 4:3");
            let (x, y) = stred(&p, PrvokPanela::NaVysku);
            p.vstup(Vstup::Klik { x, y });
            p.vstup(Vstup::Pusti { x, y });
            assert!(p.orezanie.as_ref().is_some_and(|o| o.na_vysku), "mierka {m}: na výšku");
            // pole rozmeru výberu: kliknutie začne písanie (číslo celé znova), pustenie ho nezruší, Enter nastaví
            let (x, y) = stred(&p, PrvokPanela::RozmerVyberu(Strana::Sirka));
            p.vstup(Vstup::Klik { x, y });
            p.vstup(Vstup::Pusti { x, y });
            assert_eq!(
                p.rozmer_vstup,
                Some((PrvokPanela::RozmerVyberu(Strana::Sirka), String::new())),
                "mierka {m}"
            );
            assert!(p.pise(), "okno posiela znaky");
            for c in "30\r".chars() {
                p.vstup(Vstup::Znak(c));
            }
            assert!(p.rozmer_vstup.is_none());
            assert_eq!(p.orezanie.as_ref().map(|o| o.vysledok().2), Some(30), "mierka {m}: šírka výberu 30");
            // kliknutie na iný prvok písanie zruší
            p.vstup(Vstup::Klik { x, y });
            p.vstup(Vstup::Pusti { x, y });
            let (x, y) = stred(&p, PrvokPanela::Pomer(Pomer::Volny));
            p.vstup(Vstup::Klik { x, y });
            assert!(p.rozmer_vstup.is_none(), "mierka {m}: písanie zrušené kliknutím inde");
            p.vstup(Vstup::Pusti { x, y });
            // panel sa nakreslí aj s Lupeňom (bez pádu, v mierke)
            let _ = snimka(&mut p);
            let (x, y) = stred(&p, PrvokPanela::OrezZrus);
            p.vstup(Vstup::Klik { x, y });
            assert!(p.orezanie.is_none(), "mierka {m}: Zrušiť pri stlačení");
            p.vstup(Vstup::Pusti { x, y });
        }
    }

    /// V3 krok 2: hodnotenie a kľúčové slová pravého panela na Lupeni – hviezdička nastaví a na nastavenej zruší,
    /// odmietnutie, „+ pridať“ otvorí pole (kliknutie naň písanie nezruší), slovo sa kliknutím neodoberie, × áno.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn hodnotenie_a_slova_v_paneli_na_lupeni() {
        let koren = fotky("meta_lupen");
        for m in [1.0, 2.0] {
            let mut p = prehliadac(&koren, ((1200.0 * m) as usize, (800.0 * m) as usize), m);
            let stred =
                |p: &Prehliadac, pr: PrvokPanela| p.rozlozenie_uprav().and_then(|r| r.stred(pr)).unwrap();
            let klik = |p: &mut Prehliadac, pr: PrvokPanela| {
                let (x, y) = stred(p, pr);
                p.vstup(Vstup::Mys { x, y });
                p.vstup(Vstup::Klik { x, y });
                p.vstup(Vstup::Pusti { x, y });
                cakaj(p);
            };
            let hodnotenie = |p: &Prehliadac| p.hodnotenie_a_kluce().and_then(|m| m.0).unwrap_or(0);
            klik(&mut p, PrvokPanela::Hviezda(3));
            assert_eq!(hodnotenie(&p), 3, "mierka {m}");
            klik(&mut p, PrvokPanela::Hviezda(3));
            assert_eq!(hodnotenie(&p), 0, "mierka {m}: na nastavenej hviezdičke zrušené");
            klik(&mut p, PrvokPanela::Hviezda(-1));
            assert_eq!(hodnotenie(&p), -1, "mierka {m}: odmietnutá");
            // náhľad pod myšou
            let (x, y) = stred(&p, PrvokPanela::Hviezda(4));
            p.vstup(Vstup::Mys { x, y });
            assert_eq!(p.stav_panela.pod_mysou, Some(PrvokPanela::Hviezda(4)), "mierka {m}");
            // kľúčové slovo: „+ pridať“, písanie, Enter
            klik(&mut p, PrvokPanela::Pridaj);
            assert_eq!(p.kluc_vstup.as_deref(), Some(""), "mierka {m}: pole na slovo");
            klik(&mut p, PrvokPanela::Vstup);
            assert_eq!(p.kluc_vstup.as_deref(), Some(""), "mierka {m}: kliknutie do poľa písanie nezruší");
            for c in "kvet\r".chars() {
                p.vstup(Vstup::Znak(c));
            }
            cakaj(&mut p);
            assert_eq!(p.zobrazene_kluce(), vec!["kvet".to_string()], "mierka {m}");
            let _ = snimka(&mut p);
            // kliknutie na slovo ho neodoberie, na × áno
            klik(&mut p, PrvokPanela::Kluc(0));
            assert_eq!(p.zobrazene_kluce().len(), 1, "mierka {m}: slovo ostáva");
            klik(&mut p, PrvokPanela::Odober(0));
            assert!(p.zobrazene_kluce().is_empty(), "mierka {m}: × odobralo slovo");
            klik(&mut p, PrvokPanela::Hviezda(-1));
            assert_eq!(hodnotenie(&p), 0, "mierka {m}");
        }
    }

    /// V3 krok 2: riadok hodnotenia pod fotkou (úzke okno bez pravého panela) na Lupeni – rovnaké prvky ako panel.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn riadok_hodnotenia_na_lupeni() {
        let koren = fotky("riadok_lupen");
        for m in [1.0, 2.0] {
            let mut p = prehliadac(&koren, ((700.0 * m) as usize, (500.0 * m) as usize), m);
            assert!(p.riadok_meta(), "mierka {m}: riadok pod fotkou");
            let klik = |p: &mut Prehliadac, pr: PrvokMeta| {
                let (x, y) = p.prvok_meta(pr).unwrap();
                p.vstup(Vstup::Mys { x, y });
                p.vstup(Vstup::Klik { x, y });
                p.vstup(Vstup::Pusti { x, y });
                cakaj(p);
            };
            let hodnotenie = |p: &Prehliadac| p.hodnotenie_a_kluce().and_then(|m| m.0).unwrap_or(0);
            klik(&mut p, PrvokMeta::Hviezda(4));
            assert_eq!(hodnotenie(&p), 4, "mierka {m}");
            klik(&mut p, PrvokMeta::Hviezda(4));
            assert_eq!(hodnotenie(&p), 0, "mierka {m}: zrušené");
            let (x, y) = p.prvok_meta(PrvokMeta::Hviezda(2)).unwrap();
            p.vstup(Vstup::Mys { x, y });
            assert_eq!(p.stav_meta.pod_mysou, Some(PrvokMeta::Hviezda(2)), "mierka {m}: náhľad");
            klik(&mut p, PrvokMeta::Pridaj);
            assert_eq!(p.kluc_vstup.as_deref(), Some(""), "mierka {m}");
            klik(&mut p, PrvokMeta::Vstup);
            assert_eq!(p.kluc_vstup.as_deref(), Some(""), "mierka {m}: kliknutie do poľa písanie nezruší");
            for c in "strom\r".chars() {
                p.vstup(Vstup::Znak(c));
            }
            cakaj(&mut p);
            assert_eq!(p.zobrazene_kluce(), vec!["strom".to_string()], "mierka {m}");
            let (x, y) = p.prvok_meta(PrvokMeta::Odober(0)).unwrap();
            p.vstup(Vstup::Mys { x, y });
            assert!(p.stav_meta.na_odobrati, "mierka {m}: myš nad ×");
            let _ = snimka(&mut p);
            klik(&mut p, PrvokMeta::Kluc(0));
            assert_eq!(p.zobrazene_kluce().len(), 1, "mierka {m}: slovo ostáva");
            klik(&mut p, PrvokMeta::Odober(0));
            assert!(p.zobrazene_kluce().is_empty(), "mierka {m}: × odobralo slovo");
        }
    }

    /// V3 krok 2: karta nastavení na Lupeni – riadky sú skupiny volieb (hore a dole po riadkoch, vľavo a vpravo
    /// voľba, rámik až po klávesnici), kliknutie vyberie, Zavrieť a kliknutie mimo kartu ju zavrú.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn karta_nastaveni_na_lupeni() {
        let koren = fotky("nastavenia_lupen");
        for m in [1.0, 2.0] {
            let mut p = prehliadac(&koren, ((1000.0 * m) as usize, (700.0 * m) as usize), m);
            assert!(p.vstup(Vstup::Povel(Povel::Nastavenia)));
            assert!(p.karta_nastaveni());
            let stav = |p: &Prehliadac| p.karta_nastaveni.clone().unwrap();
            assert!(!stav(&p).zameranie_viditelne, "mierka {m}: rámik až po klávesnici");
            // dole: riadok prezentácie na vybraný čas, vpravo ďalší čas
            let cas = p.nastavenia().prezentacia_s;
            p.vstup(Vstup::Povel(Povel::Dole));
            assert_eq!(stav(&p).zamerany, Some(Volba::v_riadku(1, p.nastavenia().vybrana(1))), "mierka {m}");
            assert!(stav(&p).zameranie_viditelne);
            p.vstup(Vstup::Povel(Povel::Dalsi));
            assert_ne!(p.nastavenia().prezentacia_s, cas, "mierka {m}: vpravo zmení čas");
            p.vstup(Vstup::Povel(Povel::Predosly));
            assert_eq!(p.nastavenia().prezentacia_s, cas, "mierka {m}");
            // kliknutie na tému Ľan, na už vybranú nič nemení
            let (x, y) = p.tlacidlo("tema_lan").unwrap();
            p.vstup(Vstup::Mys { x, y });
            assert_eq!(stav(&p).pod_mysou, Some(Volba::Tema(1)));
            p.vstup(Vstup::Klik { x, y });
            assert_eq!(p.tema().meno, "Ľan", "mierka {m}");
            p.vstup(Vstup::Klik { x, y });
            assert_eq!(p.tema().meno, "Ľan", "mierka {m}: voľba ostáva");
            let _ = snimka(&mut p);
            let (x, y) = p.tlacidlo("tema_noc").unwrap();
            p.vstup(Vstup::Klik { x, y });
            assert_eq!(p.tema().meno, "Noc");
            let (x, y) = p.tlacidlo("nastavenia_zavriet").unwrap();
            p.vstup(Vstup::Klik { x, y });
            assert!(!p.karta_nastaveni(), "mierka {m}: Zavrieť");
            // kliknutie mimo kartu ju zavrie
            p.vstup(Vstup::Povel(Povel::Nastavenia));
            p.vstup(Vstup::Klik { x: 2.0, y: 300.0 });
            assert!(!p.karta_nastaveni(), "mierka {m}: kliknutie mimo");
        }
    }

    /// V3 krok 2: ovládanie priblíženia na Lupeni – priblížiť a oddialiť pri stlačení, Prispôsobiť, pod myšou
    /// zvýraznenie (iné zvýraznenia zhasnú), kreslenie v mierke 1 aj 2.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn priblizenie_na_lupeni() {
        let koren = fotky("priblizenie_lupen");
        for m in [1.0, 2.0] {
            let mut p = prehliadac(&koren, ((1200.0 * m) as usize, (800.0 * m) as usize), m);
            let percenta = |p: &Prehliadac| p.aktualna().map(|s| p.percenta(&s)).unwrap();
            let povodne = percenta(&p);
            let (x, y) = p.tlacidlo("priblizit").unwrap();
            p.vstup(Vstup::Mys { x, y });
            assert_eq!(p.stav_priblizenia.pod_mysou, Some("priblizit"), "mierka {m}");
            assert!(p.vstup(Vstup::Klik { x, y }), "mierka {m}: priblížiť");
            p.vstup(Vstup::Pusti { x, y });
            cakaj(&mut p);
            assert!(percenta(&p) > povodne, "mierka {m}: {} → {}", povodne, percenta(&p));
            let _ = snimka(&mut p);
            let (x, y) = p.tlacidlo("prisposobit").unwrap();
            p.vstup(Vstup::Klik { x, y });
            cakaj(&mut p);
            assert!((percenta(&p) - povodne).abs() < 0.01, "mierka {m}: prispôsobiť");
            // odchod myšou z ovládania zvýraznenie zruší
            p.vstup(Vstup::Mys { x: 20.0, y: 200.0 });
            assert_eq!(p.stav_priblizenia.pod_mysou, None, "mierka {m}");
        }
    }

    /// Uložená plocha fotky: pri zmene len rozhrania sa skopíruje (bez výpočtu bodov), a obraz je vždy bod po bode
    /// rovnaký ako nakreslený nanovo – aj po priblížení, posune, úprave, inej fotke a porovnaní A/B (mierka 1 a 2).
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn ulozena_plocha_fotky_ako_nakreslena_nanovo() {
        let koren = fotky("vrstva_fotky");
        for m in [1.0, 2.0] {
            let mut p = prehliadac(&koren, ((1000.0 * m) as usize, (700.0 * m) as usize), m);
            let mut predosla: Option<*const Farba> = None;
            let kroky: [(&str, Option<Vstup>); 9] = [
                ("pokoj", None),
                ("myš nad lištou", Some(Vstup::Mys { x: 240.0, y: 26.0 })),
                ("priblížiť", Some(Vstup::Povel(Povel::Priblizit))),
                ("posun", Some(Vstup::Tahaj { dx: 13.0, dy: -7.0 })),
                ("jas", Some(Vstup::Povel(Povel::JasViac))),
                ("označiť A", Some(Vstup::Povel(Povel::Oznac))),
                ("ďalšia fotka", Some(Vstup::Povel(Povel::Dalsi))),
                ("porovnanie", Some(Vstup::Povel(Povel::Rezim))),
                ("myš nad lištou znova", Some(Vstup::Mys { x: 280.0, y: 26.0 })),
            ];
            for (meno, v) in kroky {
                if let Some(v) = v {
                    p.vstup(v);
                }
                cakaj(&mut p);
                let a = snimka(&mut p);
                let len_rozhranie = meno.starts_with("myš");
                let teraz = p.vrstva_fotky.as_ref().map(|v| v.body.as_ptr());
                if len_rozhranie {
                    assert_eq!(teraz, predosla, "mierka {m}, {meno}: plocha fotky sa len skopírovala");
                }
                p.vrstva_fotky = None;
                let b = snimka(&mut p);
                assert!(a.body == b.body, "mierka {m}, {meno}: uložená plocha sa líši od nakreslenej nanovo");
                predosla = p.vrstva_fotky.as_ref().map(|v| v.body.as_ptr());
            }
        }
    }

    /// Súradnice stĺpcov raz za snímku (`stlpce`, `riadok_stlpcov`, `bod_stlpca`) dávajú bod po bode to isté ako
    /// `bod` – pri zmenšení (rôzne úrovne pyramídy), 1 : 1, medzi 1 a 2 aj ostré body od 2× a pri polohe so zlomkom.
    #[test]
    fn stlpce_ako_bod() {
        let (w, h) = (301usize, 203usize);
        let mut v = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            for x in 0..w {
                v.extend_from_slice(&[
                    (x * 7 + y) as u8,
                    (y * 5) as u8,
                    (x ^ y) as u8,
                    if (x + y) % 9 == 0 { 128 } else { 255 },
                ]);
            }
        }
        let o = Obraz::novy(w, h, Model::Rgb, true, Vzorky::U8(v)).unwrap();
        let s = Snimka::z_obrazu(o, String::new()).unwrap();
        for zp in [0.07f32, 0.2, 0.33, 0.5, 0.77, 1.0, 1.5, 2.0, 3.25] {
            for (ox, m) in [(0.0f32, 1.0f32), (-13.37, 1.0), (7.25, 2.0)] {
                let ixs: Vec<f32> = (0..400).map(|x| ((x as f32 + 0.5) / m - ox) / zp).collect();
                let st = s.stlpce(&ixs, zp);
                for y in (0..300).step_by(7) {
                    let iy = ((y as f32 + 0.5) / m + 3.3) / zp;
                    if iy < 0.0 || iy >= h as f32 {
                        continue;
                    }
                    let r = s.riadok_stlpcov(&st, iy);
                    for (x, &ix) in ixs.iter().enumerate() {
                        if ix < 0.0 || ix >= w as f32 {
                            continue;
                        }
                        assert_eq!(
                            s.bod_stlpca(&st, x, r),
                            s.bod(ix, iy, zp),
                            "z {zp}, ox {ox}, m {m}, ({x}, {y})"
                        );
                    }
                    // celý riadok naraz (okno Pohľadu): to isté ako bod po bode na šachovnici, body mimo obrazu
                    // ostanú
                    let mut riadok = vec![0x123456u32; ixs.len()];
                    s.kresli_riadok(&st, r, &ixs, y, m, &mut riadok);
                    for (x, &ix) in ixs.iter().enumerate() {
                        let ocak = if ix < 0.0 || ix >= w as f32 {
                            0x123456
                        } else {
                            na_pozadi(s.bod_stlpca(&st, x, r), x, y, m)
                        };
                        assert_eq!(riadok[x], ocak, "riadok: z {zp}, ox {ox}, m {m}, ({x}, {y})");
                    }
                }
            }
        }
        // šachovnica: nepriehľadný bod bez nej, ako vzorec
        for b in [[0, 0, 0, 255], [255, 128, 3, 255], [10, 20, 30, 128], [9, 9, 9, 0]] {
            let a = b[3] as u32;
            let c = |v: u8, s: u32| (v as u32 * a + s * (255 - a) + 127) / 255;
            let ocak = (c(b[0], 0x3A) << 16) | (c(b[1], 0x3A) << 8) | c(b[2], 0x3A);
            assert_eq!(na_pozadi(b, 0, 0, 1.0), ocak);
        }
    }

    /// V3 krok 3: kernel zobrazenia fotky (`zobrazenie_gpu`) na zariadení procesora (vektorový vykonávač aj
    /// referenčný interpret) dáva bod po bode to isté ako kreslenie fotky na procesore – zmenšenie (rôzne úrovne),
    /// 1 : 1, 1,5×, ostré body od 2×, poloha so zlomkom, mierka 2, priehľadnosť so šachovnicou, okraj mimo obrazu.
    #[test]
    fn kernel_zobrazenia_ako_procesor() {
        use orchidea_gpu::zariadenie::{Procesor, Zariadenie};
        let (w, h) = (157usize, 101usize);
        let mut v = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            for x in 0..w {
                let a = if (x + 2 * y) % 7 == 0 { 90 } else { 255 };
                v.extend_from_slice(&[(x * 7 + y) as u8, (y * 5) as u8, (x ^ y) as u8, a]);
            }
        }
        let o = Obraz::novy(w, h, Model::Rgb, true, Vzorky::U8(v)).unwrap();
        let s = Snimka::z_obrazu(o, String::new()).unwrap();
        let kernel = crate::zobrazenie_gpu::kernel();
        kernel.over().unwrap();
        // procesor (vektorový vykonávač, referenčný interpret) a GPU, ak sú (Vulkan, Direct3D 12, Metal)
        let gpu = orchidea_gpu::zariadenie::vsetky_zariadenia().0.into_iter();
        let zariadenia: Vec<(String, std::sync::Arc<dyn Zariadenie>)> = [
            (
                "vektor".to_string(),
                std::sync::Arc::new(Procesor::vektorovy()) as std::sync::Arc<dyn Zariadenie>,
            ),
            ("interpret".to_string(), std::sync::Arc::new(Procesor::default())),
        ]
        .into_iter()
        .chain(
            gpu.filter(|d| d.popis().druh != orchidea_gpu::zariadenie::Druh::Procesor)
                .map(|d| (d.popis().to_string(), d)),
        )
        .collect();
        for zp in [0.13f32, 0.5, 0.77, 1.0, 1.5, 2.0, 3.25] {
            for (ox, oy, m) in [(3.0f32, 2.0f32, 1.0f32), (-13.37, 7.5, 1.0), (7.25, -4.0, 2.0)] {
                let (pw, ph) = (180usize, 120usize);
                let ixs: Vec<f32> = (0..pw).map(|x| ((x as f32 + 0.5) / m - ox) / zp).collect();
                let iys: Vec<f32> = (0..ph).map(|y| ((y as f32 + 0.5) / m - oy) / zp).collect();
                let t = s.tabulky_zobrazenia(&ixs, &iys, zp);
                let mut uroven = crate::zobrazenie_gpu::zbal_uroven(s.body_urovne(t.uroven));
                let (pozadie, prvy) = (0x131416u32, 52u32);
                let bunka = ((8.0 * m).round() as usize).max(1) as u32;
                // procesor: to isté ako kresli_prehliadac (bod mimo obrazu = pozadie)
                let st = s.stlpce(&ixs, zp);
                let mut ocak = vec![pozadie; pw * ph];
                for (y, &iy) in iys.iter().enumerate() {
                    if iy < 0.0 || iy >= h as f32 {
                        continue;
                    }
                    let r = s.riadok_stlpcov(&st, iy);
                    for (x, &ix) in ixs.iter().enumerate() {
                        if ix < 0.0 || ix >= w as f32 {
                            continue;
                        }
                        ocak[y * pw + x] = na_pozadi(s.bod_stlpca(&st, x, r), x, y + prvy as usize, m);
                    }
                }
                for (meno, z) in &zariadenia {
                    if meno == "interpret" && zp != 0.5 {
                        continue; // interpret je pomalý – jedna mierka stačí
                    }
                    let von = crate::zobrazenie_gpu::kresli(
                        z.as_ref(),
                        &kernel,
                        orchidea_gpu::VazbaBufferu::Data(orchidea_gpu::DataVazby::U32(&mut uroven)),
                        &t,
                        pozadie,
                        bunka,
                        prvy,
                        &crate::zobrazenie_gpu::UpravaBodov::Ziadna,
                    )
                    .unwrap();
                    let zle = von.iter().zip(&ocak).filter(|(a, b)| a != b).count();
                    if meno == "vektor" {
                        // len výrez úrovne, ktorý kernel číta – to isté
                        let r = crate::zobrazenie_gpu::rozsah_vyrezu(&t).unwrap_or([0; 4]);
                        let mut vyrez =
                            crate::zobrazenie_gpu::zbal_vyrez(s.body_urovne(t.uroven), t.sirka_urovne, r);
                        assert!(vyrez.len() <= uroven.len());
                        let tv = crate::zobrazenie_gpu::tabulky_vo_vyreze(&t, r);
                        let von_v = crate::zobrazenie_gpu::kresli(
                            z.as_ref(),
                            &kernel,
                            orchidea_gpu::VazbaBufferu::Data(orchidea_gpu::DataVazby::U32(&mut vyrez)),
                            &tv,
                            pozadie,
                            bunka,
                            prvy,
                            &crate::zobrazenie_gpu::UpravaBodov::Ziadna,
                        )
                        .unwrap();
                        assert!(von_v == ocak, "výrez {r:?}: z {zp}, ({ox}, {oy}), m {m}");
                    }
                    // trvalý buffer (nahraný raz) – to isté ako dáta pri volaní
                    if let Ok(id) = z.nahraj(&orchidea_gpu::DataVazby::U32(&mut uroven)) {
                        let von_t = crate::zobrazenie_gpu::kresli(
                            z.as_ref(),
                            &kernel,
                            orchidea_gpu::VazbaBufferu::Trvaly(id),
                            &t,
                            pozadie,
                            bunka,
                            prvy,
                            &crate::zobrazenie_gpu::UpravaBodov::Ziadna,
                        );
                        z.uvolni(id);
                        assert!(von_t.unwrap() == von, "{meno}: trvalý buffer, z {zp}, ({ox}, {oy}), m {m}");
                    }
                    if meno == "vektor" || meno == "interpret" {
                        assert_eq!(zle, 0, "{meno}: z {zp}, ({ox}, {oy}), m {m}: {zle} bodov sa líši");
                    } else {
                        // GPU: očakáva sa zhoda (len presne zaokrúhlené operácie); hranica 1/255 podľa plánu V3
                        let najviac = von
                            .iter()
                            .zip(&ocak)
                            .flat_map(|(a, b)| {
                                (0..3).map(move |c| ((a >> (8 * c)) & 255).abs_diff((b >> (8 * c)) & 255))
                            })
                            .max()
                            .unwrap_or(0);
                        if zle > 0 {
                            eprintln!("{meno}: z {zp}: {zle} bodov sa líši, najviac o {najviac}");
                        }
                        assert!(najviac <= 1, "{meno}: z {zp}, ({ox}, {oy}), m {m}: rozdiel {najviac}");
                    }
                }
            }
        }
    }

    /// Meranie `prikazy gpu`: každé zariadenie, tri mierky, bez úpravy aj so sýtosťou – vektorový vykonávač a Vulkan
    /// (llvmpipe) bod po bode ako procesor, časy kladné.
    #[test]
    fn meranie_zobrazenia_na_gpu() {
        let (w, h) = (203usize, 151usize);
        let v: Vec<u8> = (0..w * h).flat_map(|i| [(i * 7) as u8, (i / w * 3) as u8, (i % w) as u8]).collect();
        let o = Obraz::novy(w, h, Model::Rgb, false, Vzorky::U8(v)).unwrap();
        let r = zmeraj_zobrazenie(o, 160, 120, 1).unwrap();
        assert!(r.len() >= 6, "aspoň vektorový vykonávač × 3 mierky × 2 úpravy");
        for m in &r {
            assert!(m.procesor_ms > 0.0 && m.gpu_ms > 0.0 && m.gpu_prva_ms > 0.0, "{m:?}");
            if m.zariadenie.starts_with("Procesor") || m.zariadenie.contains("llvmpipe") {
                assert_eq!(m.rozdielnych, 0, "{m:?}");
            } else {
                assert!(m.najviac <= 1, "{m:?}");
            }
        }
    }

    /// V3 krok 3 – živé úpravy na GPU: kernel s úpravou bodov (Svetlo, sýtosť, teplota) kreslí to isté ako procesor
    /// zo snímky so živým náhľadom (`s_upravou`) – vektorový vykonávač bod po bode,
    /// GPU najviac o 1/255.
    #[test]
    fn ziva_uprava_na_gpu_ako_na_procesore() {
        use crate::zobrazenie_gpu::UpravaBodov;
        use orchidea_gpu::zariadenie::{Procesor, Zariadenie};
        let (w, h) = (143usize, 97usize);
        let mut v = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            for x in 0..w {
                let a = if (x + 3 * y) % 11 == 0 { 140 } else { 255 };
                v.extend_from_slice(&[(x * 9 + y) as u8, (y * 7 + x / 3) as u8, (x * y % 256) as u8, a]);
            }
        }
        let o = Obraz::novy(w, h, Model::Rgb, true, Vzorky::U8(v)).unwrap();
        let s = Snimka::z_obrazu(o, String::new()).unwrap();
        let kernel = crate::zobrazenie_gpu::kernel();
        kernel.over().unwrap();
        let zariadenia: Vec<(String, std::sync::Arc<dyn Zariadenie>)> = [(
            "vektor".to_string(),
            std::sync::Arc::new(Procesor::vektorovy()) as std::sync::Arc<dyn Zariadenie>,
        )]
        .into_iter()
        .chain(
            orchidea_gpu::zariadenie::vsetky_zariadenia()
                .0
                .into_iter()
                .filter(|d| d.popis().druh != orchidea_gpu::zariadenie::Druh::Procesor)
                .map(|d| (d.popis().to_string(), d)),
        )
        .collect();
        let teplota = upravy::matica_teploty(0.6).unwrap();
        let chladnejsie = upravy::matica_teploty(-0.8).unwrap();
        let (pozadie, prvy, m, pw, ph) = (0x131416u32, 30u32, 1.0f32, 160usize, 110usize);
        for zp in [0.3f32, 0.8, 1.0, 2.5] {
            let (ox, oy) = (5.5f32, -3.0f32);
            let ixs: Vec<f32> = (0..pw).map(|x| ((x as f32 + 0.5) / m - ox) / zp).collect();
            let iys: Vec<f32> = (0..ph).map(|y| ((y as f32 + 0.5) / m - oy) / zp).collect();
            let pripady = [
                ("svetlo", UpravaBodov::Tabulka(Box::new(upravy::tabulka_bodovej(0.15, 0.25, 0.8)))),
                ("sýtosť 1,8", UpravaBodov::Sytost(1.8)),
                ("sýtosť 0,3", UpravaBodov::Sytost(0.3)),
                ("sýtosť 0", UpravaBodov::Sytost(0.0)),
                ("teplota", UpravaBodov::Matica(teplota.map(|r| r.map(|v| v as f32)))),
                ("teplota −", UpravaBodov::Matica(chladnejsie.map(|r| r.map(|v| v as f32)))),
            ];
            for (nazov, uprava) in &pripady {
                let nahlad = s.s_upravou(zp, uprava);
                let st = nahlad.stlpce(&ixs, zp);
                let mut ocak = vec![pozadie; pw * ph];
                for (y, &iy) in iys.iter().enumerate() {
                    if iy < 0.0 || iy >= h as f32 {
                        continue;
                    }
                    let r = nahlad.riadok_stlpcov(&st, iy);
                    for (x, &ix) in ixs.iter().enumerate() {
                        if ix >= 0.0 && ix < w as f32 {
                            ocak[y * pw + x] =
                                na_pozadi(nahlad.bod_stlpca(&st, x, r), x, y + prvy as usize, m);
                        }
                    }
                }
                // kernel číta pôvodnú úroveň (bez úpravy) a upraví body sám
                let t = s.tabulky_zobrazenia(&ixs, &iys, zp);
                let mut uroven = crate::zobrazenie_gpu::zbal_uroven(s.body_urovne(t.uroven));
                for (meno, z) in &zariadenia {
                    let von = crate::zobrazenie_gpu::kresli(
                        z.as_ref(),
                        &kernel,
                        orchidea_gpu::VazbaBufferu::Data(orchidea_gpu::DataVazby::U32(&mut uroven)),
                        &t,
                        pozadie,
                        8,
                        prvy,
                        uprava,
                    )
                    .unwrap();
                    let najviac = von
                        .iter()
                        .zip(&ocak)
                        .flat_map(|(a, b)| {
                            (0..3).map(move |c| ((a >> (8 * c)) & 255).abs_diff((b >> (8 * c)) & 255))
                        })
                        .max()
                        .unwrap_or(0);
                    let zle = von.iter().zip(&ocak).filter(|(a, b)| a != b).count();
                    if meno == "vektor" {
                        assert_eq!(
                            zle, 0,
                            "{meno}: {nazov}, z {zp}: {zle} bodov sa líši (najviac o {najviac})"
                        );
                    } else {
                        if zle > 0 {
                            eprintln!("{meno}: {nazov}, z {zp}: {zle} bodov sa líši, najviac o {najviac}");
                        }
                        assert!(najviac <= 1, "{meno}: {nazov}, z {zp}: rozdiel {najviac}");
                    }
                }
            }
        }
    }

    /// V3 krok 3: celé okno Pohľadu s fotkou kreslenou na zariadení (vektorový vykonávač; GPU, ak je) je bod po bode
    /// rovnaké ako s fotkou kreslenou na procesore – prispôsobené, priblížené, posunuté, po úprave jasu (mierka 1 a 2).
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn okno_s_fotkou_na_gpu_ako_na_procesore() {
        let koren = fotky("gpu_okno");
        let zariadenia: Vec<std::sync::Arc<dyn orchidea_gpu::zariadenie::Zariadenie>> =
            std::iter::once(std::sync::Arc::new(orchidea_gpu::zariadenie::Procesor::vektorovy())
                as std::sync::Arc<dyn orchidea_gpu::zariadenie::Zariadenie>)
            .chain(
                orchidea_gpu::zariadenie::vsetky_zariadenia()
                    .0
                    .into_iter()
                    .filter(|d| d.popis().druh != orchidea_gpu::zariadenie::Druh::Procesor),
            )
            .collect();
        for m in [1.0, 2.0] {
            let mut p = prehliadac(&koren, ((900.0 * m) as usize, (600.0 * m) as usize), m);
            for krok in [None, Some(Povel::Priblizit), Some(Povel::Priblizit), Some(Povel::JasViac)] {
                if let Some(pv) = krok {
                    p.vstup(Vstup::Povel(pv));
                }
                p.vstup(Vstup::Tahaj { dx: 7.0, dy: -3.0 });
                cakaj(&mut p);
                p.gpu = None;
                p.vrstva_fotky = None;
                let cpu = snimka(&mut p);
                for z in &zariadenia {
                    p.gpu = Some(GpuFotky::nove(z.clone()));
                    p.vrstva_fotky = None;
                    let gpu = snimka(&mut p);
                    let zle = cpu.body.iter().zip(&gpu.body).filter(|(a, b)| a != b).count();
                    let meno = z.popis().to_string();
                    if z.popis().druh == orchidea_gpu::zariadenie::Druh::Procesor
                        || z.popis().druh == orchidea_gpu::zariadenie::Druh::Vulkan
                    {
                        assert!(
                            p.gpu.as_ref().is_some_and(|g| matches!(g.trvala, Some((_, _, Some(_))))),
                            "{meno}: úroveň v trvalom bufferi"
                        );
                    }
                    if meno.starts_with("Procesor") || meno.contains("llvmpipe") {
                        assert_eq!(zle, 0, "{meno}, mierka {m}, {krok:?}: {zle} bodov sa líši");
                    } else {
                        let najviac = cpu
                            .body
                            .iter()
                            .zip(&gpu.body)
                            .flat_map(|(a, b)| {
                                (0..3).map(move |c| ((a >> (8 * c)) & 255).abs_diff((b >> (8 * c)) & 255))
                            })
                            .max()
                            .unwrap_or(0);
                        assert!(najviac <= 1, "{meno}, mierka {m}, {krok:?}: rozdiel {najviac}");
                    }
                }
                p.gpu = None;
            }
        }
    }

    /// V3 krok 3: trvalý buffer úrovne sa uvoľní pri inej fotke (nahrá sa nový), v katalógu a pri zániku – v pamäti
    /// zariadenia ostáva najviac jeden.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn trvaly_buffer_fotky_sa_uvolni() {
        let koren = fotky("gpu_uvolni");
        let zariadenie = Arc::new(orchidea_gpu::zariadenie::Procesor::vektorovy());
        let mut p = prehliadac(&koren, (600, 400), 1.0);
        p.gpu = Some(GpuFotky::nove(zariadenie.clone()));
        snimka(&mut p);
        let prva = p.gpu.as_ref().and_then(|g| g.trvala.as_ref().map(|t| (t.0.clone(), t.2)));
        let (s1, id1) = prva.expect("úroveň prvej fotky v trvalom bufferi");
        let id1 = id1.expect("nahraná");
        p.vstup(Vstup::Povel(Povel::Dalsi));
        cakaj(&mut p);
        snimka(&mut p);
        let (s2, id2) = p.gpu.as_ref().and_then(|g| g.trvala.as_ref().map(|t| (t.0.clone(), t.2))).unwrap();
        assert!(!Arc::ptr_eq(&s1, &s2) && id2.is_some() && id2 != Some(id1), "druhá fotka – nový buffer");
        // starý je uvoľnený: zariadenie ho už nepozná
        let k = crate::zobrazenie_gpu::kernel();
        let t = s2.tabulky_zobrazenia(&[0.5], &[0.5], 1.0);
        let stary = crate::zobrazenie_gpu::kresli(
            zariadenie.as_ref(),
            &k,
            orchidea_gpu::VazbaBufferu::Trvaly(id1),
            &t,
            0,
            8,
            0,
            &crate::zobrazenie_gpu::UpravaBodov::Ziadna,
        );
        assert!(stary.is_err(), "buffer prvej fotky uvoľnený");
        // katalóg: nič v pamäti zariadenia
        p.katalog = true;
        snimka(&mut p);
        assert!(
            p.gpu.as_ref().is_some_and(|g| g.trvala.is_none() && g.uroven.is_none()),
            "v katalógu uvoľnené"
        );
        let id2 = id2.unwrap();
        let s = crate::zobrazenie_gpu::kresli(
            zariadenie.as_ref(),
            &k,
            orchidea_gpu::VazbaBufferu::Trvaly(id2),
            &t,
            0,
            8,
            0,
            &crate::zobrazenie_gpu::UpravaBodov::Ziadna,
        );
        assert!(s.is_err(), "buffer druhej fotky uvoľnený v katalógu");
        // zánik prehliadača uvoľní aj posledný
        p.katalog = false;
        p.vrstva_fotky = None; // uložená plocha fotky by sa len skopírovala
        snimka(&mut p);
        let id3 = p.gpu.as_ref().and_then(|g| g.trvala.as_ref().and_then(|t| t.2)).unwrap();
        drop(p);
        let s = crate::zobrazenie_gpu::kresli(
            zariadenie.as_ref(),
            &k,
            orchidea_gpu::VazbaBufferu::Trvaly(id3),
            &t,
            0,
            8,
            0,
            &crate::zobrazenie_gpu::UpravaBodov::Ziadna,
        );
        assert!(s.is_err(), "zánik prehliadača uvoľní buffer");
    }

    /// Obraz snímky sa drží len raz (body v úrovni 0) a pri potrebe sa poskladá späť bit po bite rovnaký ako obraz
    /// na zobrazenie – sivý, sivý s alfou, RGB, RGB s alfou, aj natočený podľa Exif; živý náhľad úrovne ho nezmení.
    #[test]
    fn obraz_snimky_z_urovne_0_ako_povodny() {
        use orchidea_formaty::obraz::Model;
        for (model, alfa) in
            [(Model::Siva, false), (Model::Siva, true), (Model::Rgb, false), (Model::Rgb, true)]
        {
            for natocenie in [1u8, 6] {
                let (w, h) = (37, 23);
                let k = if model == Model::Siva { 1 } else { 3 } + usize::from(alfa);
                let d: Vec<u8> = (0..w * h * k).map(|i| (i as u64 * 2_654_435_761 % 251) as u8).collect();
                let mut o = Obraz::novy(w, h, model, alfa, Vzorky::U8(d)).unwrap();
                o.metadata.natocenie = natocenie;
                let ocakavany = nahlady::na_zobrazenie(o.clone()).unwrap();
                let s = Snimka::z_obrazu(o, String::new()).unwrap();
                assert!(s.obraz.plny.get().is_none(), "{model:?} {alfa}: body sa nedržia dvakrát");
                let n =
                    s.s_upravou(1.0, &UpravaBodov::Tabulka(Box::new(std::array::from_fn(|i| 255 - i as u8))));
                assert_eq!(*n.obraz(), ocakavany, "{model:?} alfa {alfa} natočenie {natocenie}");
                assert_eq!(*s.obraz(), ocakavany);
                assert!(Arc::ptr_eq(&s.obraz(), &n.obraz()), "poskladá sa raz");
            }
        }
    }

    /// Polovičné zmenšenie pyramídy (rýchla cesta pre nepriehľadné body, zaokrúhlenie bez `roundf`) dáva bit po bite
    /// to isté ako pôvodný výpočet – nepárne rozmery, priehľadnosť, úplne priehľadné body.
    #[test]
    fn polovica_ako_povodna() {
        fn povodna(w: usize, h: usize, d: &[[u8; 4]]) -> Vec<[u8; 4]> {
            let (nw, nh) = (w.div_ceil(2), h.div_ceil(2));
            let (dek, kod) = tabulky();
            let mut v = vec![[0u8; 4]; nw * nh];
            for y in 0..nh {
                for x in 0..nw {
                    let o = &mut v[y * nw + x];
                    let body =
                        [(2 * x, 2 * y), (2 * x + 1, 2 * y), (2 * x, 2 * y + 1), (2 * x + 1, 2 * y + 1)];
                    let mut s = [0f32; 4];
                    let mut n = 0.0;
                    for (bx, by) in body {
                        if bx < w && by < h {
                            let p = d[by * w + bx];
                            let a = p[3] as f32 / 255.0;
                            for c in 0..3 {
                                s[c] += dek[p[c] as usize] * a;
                            }
                            s[3] += a;
                            n += 1.0;
                        }
                    }
                    let a = s[3] / n;
                    for c in 0..3 {
                        let l = if s[3] > 0.0 { s[c] / s[3] } else { 0.0 };
                        o[c] = kod[(l.clamp(0.0, 1.0) * 4095.0).round() as usize];
                    }
                    o[3] = (a * 255.0).round() as u8;
                }
            }
            v
        }
        let mut x: u32 = 12345;
        let mut nahodne = || {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x
        };
        for (w, h) in [(1, 1), (2, 2), (3, 5), (64, 48), (257, 129)] {
            for druh in 0..3 {
                let d: Vec<[u8; 4]> = (0..w * h)
                    .map(|_| {
                        let r = nahodne();
                        let a = match druh {
                            0 => 255,
                            1 => [0u8, 1, 128, 254, 255][(r % 5) as usize],
                            _ => (r >> 24) as u8,
                        };
                        [r as u8, (r >> 8) as u8, (r >> 16) as u8, a]
                    })
                    .collect();
                assert_eq!(polovica(w, h, &d).2, povodna(w, h, &d), "{w} × {h}, druh {druh}");
            }
        }
        // všetky hodnoty 0–255 v jednom obraze (každá úroveň jasu cez obe cesty)
        let d: Vec<[u8; 4]> =
            (0..256 * 4).map(|i| [(i % 256) as u8, (i / 4 % 256) as u8, (i * 7 % 256) as u8, 255]).collect();
        assert_eq!(polovica(64, 16, &d).2, povodna(64, 16, &d));
    }

    /// Kurzor pri orezaní (plán V1 – kurzory pri úchopoch): okraj vodorovne / zvisle, rohy šikmo, vnútri posun, mimo
    /// výberu na obraze kríž (nový výber), na lište šípka; bez orezania vždy šípka. Rovnako pri mierke 1 aj 2.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn kurzor_pri_uchopoch_orezania() {
        let koren = fotky("kurzor");
        for m in [1.0, 2.0] {
            let mut p = prehliadac(&koren, ((1000.0 * m) as usize, (700.0 * m) as usize), m);
            let na = |p: &mut Prehliadac, x: f32, y: f32| {
                p.vstup(Vstup::Mys { x, y });
                p.kurzor()
            };
            assert_eq!(na(&mut p, 500.0, 350.0), Kurzor::Sipka, "bez orezania šípka");
            p.vstup(Vstup::Povel(Povel::Orezat));
            cakaj(&mut p);
            // vodorovne cez stred: kríž, ľavý okraj, posun, pravý okraj, kríž
            let y = p.hore() as f32 + p.plocha().1 as f32 / 2.0;
            let riadok: Vec<(f32, Kurzor)> =
                (0..p.sirka).map(|x| (x as f32, na(&mut p, x as f32, y))).collect();
            let mut usek: Vec<(Kurzor, f32, f32)> = Vec::new();
            for &(x, k) in &riadok {
                match usek.last_mut() {
                    Some(u) if u.0 == k => u.2 = x,
                    _ => usek.push((k, x, x)),
                }
            }
            let druhy: Vec<Kurzor> = usek.iter().map(|u| u.0).filter(|k| *k != Kurzor::Sipka).collect();
            assert_eq!(
                druhy,
                [Kurzor::Kriz, Kurzor::VodorovneZmena, Kurzor::Posun, Kurzor::VodorovneZmena, Kurzor::Kriz],
                "mierka {m}: {usek:?}"
            );
            let lavy =
                usek.iter().find(|u| u.0 == Kurzor::VodorovneZmena).map(|u| (u.1 + u.2) / 2.0).unwrap();
            let pravy =
                usek.iter().rfind(|u| u.0 == Kurzor::VodorovneZmena).map(|u| (u.1 + u.2) / 2.0).unwrap();
            // zvisle cez stred výberu: horný a dolný okraj
            let x = (lavy + pravy) / 2.0;
            let stlpec: Vec<(f32, Kurzor)> =
                (p.hore()..p.hore() + p.plocha().1).map(|y| (y as f32, na(&mut p, x, y as f32))).collect();
            let zvisle: Vec<f32> =
                stlpec.iter().filter(|u| u.1 == Kurzor::ZvisleZmena).map(|u| u.0).collect();
            assert!(!zvisle.is_empty(), "mierka {m}: horný a dolný okraj");
            let (horny, dolny) = (zvisle[0] + 1.0, zvisle[zvisle.len() - 1] - 1.0);
            assert_eq!(na(&mut p, lavy, horny), Kurzor::ZmenaSzJv, "mierka {m}: ľavý horný roh");
            assert_eq!(na(&mut p, pravy, dolny), Kurzor::ZmenaSzJv, "mierka {m}: pravý dolný roh");
            assert_eq!(na(&mut p, pravy, horny), Kurzor::ZmenaSvJz, "mierka {m}: pravý horný roh");
            assert_eq!(na(&mut p, lavy, dolny), Kurzor::ZmenaSvJz, "mierka {m}: ľavý dolný roh");
            assert_eq!(na(&mut p, x, 5.0), Kurzor::Sipka, "mierka {m}: na lište šípka");
            p.vstup(Vstup::Povel(Povel::OrezZrus));
            assert_eq!(p.kurzor(), Kurzor::Sipka, "mierka {m}: po zrušení orezania šípka");
        }
        let _ = std::fs::remove_dir_all(&koren);
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn mierka_2_je_ostrejsia_kopia_mierky_1() {
        let koren = fotky("dva");
        for povely in [vec![], vec![Povel::Pas, Povel::Udaje], vec![Povel::Orezat], vec![Povel::Napoveda]] {
            let mut p1 = prehliadac(&koren, (1000, 700), 1.0);
            let mut p2 = prehliadac(&koren, (2000, 1400), 2.0);
            for v in &povely {
                p1.vstup(Vstup::Povel(*v));
                p2.vstup(Vstup::Povel(*v));
                cakaj(&mut p1);
                cakaj(&mut p2);
            }
            assert_eq!((p2.sirka, p2.vyska), (1000, 700), "rozloženie v bodoch rovnaké");
            let (a, b) = (snimka(&mut p1), snimka(&mut p2));
            assert_eq!((b.sirka, b.vyska), (2000, 1400), "plátno v pixeloch");
            let (r, h) = (rozdiel_po_zmenseni(&a, &b), if povely == [Povel::Napoveda] { 6.5 } else { 3.0 });
            assert!(r < h, "{povely:?}: mierka 2 zmenšená sa líši od mierky 1 priemerne o {r:.2}");
        }
        let _ = std::fs::remove_dir_all(&koren);
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn zasahy_mysou_v_bodoch() {
        // tie isté body rozhrania zvýraznia to isté pri mierke 1 aj 2 (lišta a pravý panel)
        let koren = fotky("mys");
        let zmeny = |m: f32| {
            let mut p = prehliadac(&koren, ((1200.0 * m) as usize, (800.0 * m) as usize), m);
            let zaklad = snimka(&mut p).body;
            let body = (0..150)
                .map(|i| (i as f32 * 8.0 + 4.0, 20.0))
                .chain((0..120).map(|j| (1050.0, j as f32 * 6.0 + 60.0)));
            body.filter(|&(x, y)| {
                let mut q = prehliadac(&koren, ((1200.0 * m) as usize, (800.0 * m) as usize), m);
                q.vstup(Vstup::Mys { x, y });
                snimka(&mut q).body != zaklad
            })
            .collect::<Vec<_>>()
        };
        let (z1, z2) = (zmeny(1.0), zmeny(2.0));
        assert!(z1.len() > 20, "myš niečo zvýrazní: {}", z1.len());
        assert_eq!(z1, z2);
        let _ = std::fs::remove_dir_all(&koren);
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn sto_percent_je_pixel_na_bod_fotky() {
        let koren = fotky("sto");
        let mut p = prehliadac(&koren, (1000, 700), 2.0);
        p.vstup(Vstup::Povel(Povel::Skutocna));
        let s = p.aktualna().unwrap();
        assert_eq!(p.percenta(&s), 100.0);
        assert_eq!(p.mierka(&s), 0.5, "bodov rozhrania na bod fotky");
        // fotka 96 × 64 zaberie na plátne 96 × 64 pixelov
        let pl = snimka(&mut p);
        let (w, h) = p.plocha();
        let hore = (p.hore() as f32 * 2.0) as usize;
        let stred = (w, hore + h);
        let riadok = stred.1;
        let farebne = pl.body[riadok * pl.sirka..(riadok + 1) * pl.sirka]
            .iter()
            .take(w * 2)
            .filter(|&&b| b & 0xFF == 90)
            .count();
        assert_eq!(farebne, 96, "šírka fotky v pixeloch pri 100 %");
        // zmena mierky prostredia nechá 100 % = 1 : 1
        p.vstup(Vstup::Mierka(1.0));
        assert_eq!(p.percenta(&s), 100.0);
        // prispôsobenie oknu malú fotku nezväčší nad 100 %
        let p = prehliadac(&koren, (3000, 2000), 1.5);
        let s = p.aktualna().unwrap();
        assert!((p.percenta(&s) - 100.0).abs() < 1e-3, "{}", p.percenta(&s));
        let _ = std::fs::remove_dir_all(&koren);
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn zlomkova_mierka_a_neparne_rozmery() {
        let koren = fotky("zlomok");
        for m in [1.25f32, 1.5, 1.75, 3.0] {
            for (w, h) in [(1001usize, 701usize), (640, 480), (1923, 1081)] {
                let mut p = prehliadac(&koren, (w, h), m);
                for v in [Povel::Pas, Povel::Udaje, Povel::Orezat, Povel::Katalog] {
                    p.vstup(Vstup::Povel(v));
                    cakaj(&mut p);
                    let pl = snimka(&mut p);
                    assert_eq!((pl.sirka, pl.vyska), (w, h), "plátno = okno v pixeloch ({m}, {v:?})");
                }
                assert_eq!(p.sirka, (w as f32 / m) as usize);
            }
        }
        let _ = std::fs::remove_dir_all(&koren);
    }
}
