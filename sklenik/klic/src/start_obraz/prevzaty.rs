//! **H495 (A, 31. 12. 2026) – text obrazovky štartu sa nakreslí raz a už sa nepohne.** Vlastník 31. 12. (02 X96):
//! obrázok orchidey je celý čas v poriadku, ale text pod ním sa po prvom zobrazení raz zmení – iný rozostup písmen.
//!
//! **Príčina:** po aktualizácii kreslí obrazovku štartu ako prvý štartér (KLÍČ z karty), ktorý aktualizácia nikdy
//! nemení. Písmo STONKA dostalo 26. 12. (H461) medzery podľa tvaru písmen – štartér zo staršej karty kreslí „Štartuje…“
//! široké 202 bodov, nová verzia 189 – a nová verzia ten istý text nakreslila znova po svojom.
//!
//! **Riešenie:** nová verzia si text štartéra prečíta z obrazovky jadra (fbdev) a ďalej ho kreslí ako hotové body –
//! obrazovka jadra, KLÍČ (KMS) aj Domov (samostatný proces, súbor v `/run`). Nezávisí od toho, čo sa v písme zmenilo,
//! takže platí aj pre budúce zmeny. Preberá sa len text, ktorý je na obrázku štartu našimi farbami ([`platny`]);
//! čokoľvek iné (text jadra, čierna, iný obrázok) = nakreslí sa vlastný text ako doteraz. Keď sa **slová** zmenia
//! (prvý štart, iný jazyk krabičky), nakreslí sa vlastný text; riadok s rovnakými slovami ostáva.
//!
//! Čas: číta sa ~64 000 bodov (dva pásy textu, nie obrazovka) a vlastný text sa potom nekreslí.

use super::{POZNAMKA, TEXT, TextStartu, texty};
use orchidea_pismo::{Farba, Platno, zmiesaj};
use std::path::PathBuf;

/// Pásy textu (nadpis, poznámka) v bodoch pri 1080p: šírka na stred obrazovky, y od, výška. Neprekrývajú pás
/// priebehu (y 932–938) a ležia na tmavej časti obrázka.
const PASY: [(f32, f32, f32); 2] = [(400.0, 828.0, 78.0), (680.0, 956.0, 54.0)];
/// Najväčšia obrazovka (poistka pri čítaní súboru).
const NAJVIAC: usize = 8192;
const ZNACKA: &[u8; 8] = b"H495\x01\0\0\0";

/// Obdĺžnik jedného riadku textu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Oblast {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}

/// Oblasti textu na obrazovke `sirka × vyska`; `None` = nezmestia sa (úzka obrazovka).
fn oblasti(sirka: usize, vyska: usize) -> Option<[Oblast; 2]> {
    let j = vyska as f32 / 1080.0;
    let o = |(w, y, h): (f32, f32, f32)| {
        let w = (w * j) as usize;
        Oblast { x: sirka.saturating_sub(w) / 2, y: (y * j) as usize, w, h: (h * j) as usize }
    };
    let v = PASY.map(o);
    let dobre = |o: &Oblast| o.w > 2 && o.h > 2 && o.x + o.w <= sirka && o.y + o.h <= vyska;
    (sirka <= NAJVIAC && vyska <= NAJVIAC && v.iter().all(dobre)).then_some(v)
}

/// Text štartéra: dva pásy hotových bodov (obrázok pod textom a text).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Pasy {
    sirka: usize,
    vyska: usize,
    body: [Vec<Farba>; 2],
    /// `None` = ešte sa neporovnal s obrázkom štartu (urobí to prvé kreslenie), `Some(false)` = nie je to náš text
    platne: Option<bool>,
}

/// Je `c` farba `text` na podklade `b` (ľubovoľné krytie)? Vráti krytie 0–255.
fn krytie(c: Farba, b: Farba, text: Farba) -> Option<u8> {
    if c == b {
        return Some(0);
    }
    let zelena = |f: Farba| ((f >> 8) & 0xFF) as i32;
    let rozsah = zelena(text) - zelena(b);
    if rozsah <= 0 {
        return None;
    }
    let a = ((zelena(c) - zelena(b)) * 255 + rozsah / 2) / rozsah;
    let a = u8::try_from(a).ok()?;
    let z = zmiesaj(b, text, a);
    let blizko = [16, 8, 0].iter().all(|s| ((z >> s) & 0xFF).abs_diff((c >> s) & 0xFF) <= 2);
    blizko.then_some(a)
}

/// **Overenie:** je pás text farby `text` na obrázku štartu `p` (bez textu)? Každý bod je obrázok alebo text cez obrázok, okraj pásu
/// je čistý obrázok (text je v páse celý) a textu je primerane (nie prázdno, nie plocha).
fn platny(p: &Platno, o: Oblast, body: &[Farba], text: Farba) -> bool {
    if body.len() != o.w * o.h {
        return false;
    }
    let mut bodov_textu = 0;
    for (y, riadok) in body.chunks_exact(o.w).enumerate() {
        let od = (o.y + y) * p.sirka + o.x;
        for (x, (&c, &b)) in riadok.iter().zip(&p.body[od..od + o.w]).enumerate() {
            let Some(a) = krytie(c, b, text) else { return false };
            if a > 0 {
                if x == 0 || y == 0 || x + 1 == o.w || y + 1 == o.h {
                    return false;
                }
                bodov_textu += 1;
            }
        }
    }
    (o.w * o.h / 100..o.w * o.h / 3).contains(&bodov_textu)
}

#[cfg(not(test))]
static PASY_STARTERA: std::sync::Mutex<Option<Pasy>> = std::sync::Mutex::new(None);

#[cfg(not(test))]
fn stav<R>(f: impl FnOnce(&mut Option<Pasy>) -> R) -> R {
    f(&mut PASY_STARTERA.lock().unwrap_or_else(|e| e.into_inner()))
}

// skúšky bežia súbežne v jednom procese – každá má svoj stav (ako samostatný proces KLÍČA)
#[cfg(test)]
thread_local!(static PASY_STARTERA: std::cell::RefCell<Option<Pasy>> = const { std::cell::RefCell::new(None) });

#[cfg(test)]
fn stav<R>(f: impl FnOnce(&mut Option<Pasy>) -> R) -> R {
    PASY_STARTERA.with(|s| f(&mut s.borrow_mut()))
}

/// Prečíta text štartéra z obrazovky `sirka × vyska`; `riadok(x, y, w)` = body úseku riadka (`None` = nedá sa). Text sa
/// overí a použije pri najbližšom kreslení obrazovky štartu. `true` = prečítané.
pub fn precitaj(
    sirka: usize,
    vyska: usize,
    mut riadok: impl FnMut(usize, usize, usize) -> Option<Vec<Farba>>,
) -> bool {
    let nacitane = oblasti(sirka, vyska).and_then(|v| {
        let mut body = [Vec::new(), Vec::new()];
        for (o, b) in v.iter().zip(&mut body) {
            b.reserve_exact(o.w * o.h);
            for y in o.y..o.y + o.h {
                b.extend(riadok(o.x, y, o.w).filter(|r| r.len() == o.w)?);
            }
        }
        Some(Pasy { sirka, vyska, body, platne: None })
    });
    let ano = nacitane.is_some();
    stav(|s| *s = nacitane);
    ano
}

/// Kreslí sa text štartéra (prečítaný a overený)?
pub fn prevzaty() -> bool {
    stav(|s| s.as_ref().is_some_and(|p| p.platne == Some(true)))
}

/// Koniec štartu – ďalšia obrazovka štartu (po páde Domova) už nemá na čo nadviazať.
pub(super) fn uvolni() {
    stav(|s| *s = None);
}

/// Text štartéra do plátna `p` s obrázkom štartu (ešte bez textu). Vráti, ktoré riadky `slova` (nadpis, poznámka) sú
/// hotové – štartér píše vždy bežný štart v predvolenom jazyku, iné slová nakreslí volajúci.
pub(super) fn vloz(p: &mut Platno, slova: (&str, &str)) -> [bool; 2] {
    stav(|s| {
        let Some(pasy) = s.as_mut().filter(|s| (s.sirka, s.vyska) == (p.sirka, p.vyska)) else {
            return [false; 2];
        };
        let Some(v) = oblasti(p.sirka, p.vyska) else { return [false; 2] };
        let platne = *pasy.platne.get_or_insert_with(|| {
            platny(p, v[0], &pasy.body[0], TEXT) && platny(p, v[1], &pasy.body[1], POZNAMKA)
        });
        if !platne {
            return [false; 2];
        }
        let startera = texty(TextStartu::Startuje, None);
        let hotove = [slova.0 == startera.0, slova.1 == startera.1];
        for ((o, body), _) in v.iter().zip(&pasy.body).zip(hotove).filter(|(_, h)| *h) {
            for (y, r) in body.chunks_exact(o.w).enumerate() {
                let od = (o.y + y) * p.sirka + o.x;
                p.body[od..od + o.w].copy_from_slice(r);
            }
        }
        hotove
    })
}

/// Súbor, ktorým KLÍČ odovzdá text štartéra Domovu (pamäť, nie karta).
fn subor() -> PathBuf {
    if cfg!(test) {
        std::env::temp_dir().join(format!("orchidea-start-text-{}", std::process::id()))
    } else {
        "/run/sklenik/start-text".into()
    }
}

/// (KLÍČ) pred spustením Domova: text štartéra do súboru. `false` = nie je čo odovzdať alebo sa nedá zapísať.
pub(super) fn odovzdaj() -> bool {
    let data = stav(|s| {
        s.as_ref().filter(|p| p.platne == Some(true)).map(|p| {
            let mut v = Vec::with_capacity(16 + 4 * (p.body[0].len() + p.body[1].len()));
            v.extend_from_slice(ZNACKA);
            for x in [p.sirka as u32, p.vyska as u32] {
                v.extend_from_slice(&x.to_le_bytes());
            }
            v.extend(p.body.iter().flatten().flat_map(|b| b.to_le_bytes()));
            v
        })
    });
    let Some(data) = data else { return false };
    let s = subor();
    let _ = s.parent().map(std::fs::create_dir_all);
    std::fs::write(s, data).is_ok()
}

/// (Domov) text štartéra od KLÍČA – raz, súbor sa hneď zmaže. Overí sa pri prvom kreslení rovnako ako z obrazovky.
pub(super) fn prevezmi() {
    let s = subor();
    let data = std::fs::read(&s).ok();
    let _ = std::fs::remove_file(&s);
    let pasy = data.as_deref().and_then(zo_suboru);
    stav(|s| *s = pasy);
}

fn zo_suboru(data: &[u8]) -> Option<Pasy> {
    let u = |b: &[u8]| Some(u32::from_le_bytes(b.try_into().ok()?));
    let zvysok = data.strip_prefix(ZNACKA)?;
    let (sirka, vyska) = (u(zvysok.get(..4)?)? as usize, u(zvysok.get(4..8)?)? as usize);
    let (v, zvysok) = (oblasti(sirka, vyska)?, &zvysok[8..]);
    let n = v.map(|o| o.w * o.h);
    if zvysok.len() != 4 * (n[0] + n[1]) {
        return None;
    }
    let farby = |b: &[u8]| -> Vec<Farba> {
        b.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()
    };
    let (a, b) = zvysok.split_at(4 * n[0]);
    Some(Pasy { sirka, vyska, body: [farby(a), farby(b)], platne: None })
}

#[cfg(test)]
mod skusky {
    use super::super::{FAZY, nakresli, uvolni};
    use super::*;
    use orchidea_vzhlad::Kreslic;
    use orchidea_vzhlad::miery::Rez;

    /// Obrazovka štartu, ako ju nakreslil starší štartér: ten istý obrázok a pás, text s inými medzerami (každé písmeno
    /// zvlášť bez dvojíc – tak kreslilo písmo pred H461).
    fn obraz_stareho_startera(w: usize, h: usize) -> Platno {
        uvolni();
        let novy = nakresli(w, h, TextStartu::Startuje, None, 1, FAZY.len(), 0);
        let j = h as f32 / 1080.0;
        let mut k = Kreslic::novy(w as f32, h as f32, 1.0, 0);
        k.p = super::super::podklad(w, h).p;
        let od = (925.0 * j) as usize * w;
        let po = (945.0 * j) as usize * w;
        k.p.body[od..po].copy_from_slice(&novy.body[od..po]);
        let (nadpis, poznamka) = texty(TextStartu::Startuje, None);
        for (t, y, v, hr, f) in
            [(nadpis, 872.0 + 34.0 * 0.35, 34.0, 0.09, TEXT), (poznamka, 992.0, 24.0, 0.08, POZNAMKA)]
        {
            let rez = Rez { meno: "stary", velkost: v * j, hrubka: v * j * hr };
            let medzera = 0.14 * rez.velkost + rez.hrubka;
            let sirky: Vec<f32> = t.chars().map(|c| k.sirka(&c.to_string(), rez) + medzera).collect();
            let mut x = (w as f32 - sirky.iter().sum::<f32>()) / 2.0;
            for (c, s) in t.chars().zip(sirky) {
                k.text(&c.to_string(), x, y * j, rez, f);
                x += s;
            }
        }
        k.p
    }

    fn precitaj_z(p: &Platno) -> bool {
        precitaj(p.sirka, p.vyska, |x, y, w| Some(p.body[y * p.sirka + x..][..w].to_vec()))
    }

    /// Prvý bod mimo pásu priebehu, v ktorom sa obrazy líšia.
    fn rozdiel(a: &Platno, b: &Platno) -> Option<(usize, usize)> {
        let j = a.vyska as f32 / 1080.0;
        let pas = (930.0 * j) as usize..(941.0 * j).ceil() as usize;
        assert_eq!((a.sirka, a.vyska), (b.sirka, b.vyska));
        (0..a.body.len())
            .find(|&i| a.body[i] != b.body[i] && !pas.contains(&(i / a.sirka)))
            .map(|i| (i % a.sirka, i / a.sirka))
    }

    /// **H495 – všetky kroky štartu bod po bode:** štartér z karty (starší rozostup písmen) → obrazovka jadra novej
    /// verzie → KLÍČ (KMS) → prekresľovanie priebehu v slučke → Domov (iný proces, text cez súbor). Mimo pásu
    /// priebehu sa nesmie zmeniť ani bod; bez prevzatia by sa text pohol (dôkaz, že skúška chybu vidí).
    #[test]
    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    fn h495_text_sa_od_startera_po_domov_nepohne() {
        use super::super::{premenna_startu, start_od_premennej};
        for (w, h) in [(1920, 1080), (1280, 720), (3840, 2160)] {
            let prvy = obraz_stareho_startera(w, h);
            let n = FAZY.len();
            let bez = nakresli(w, h, TextStartu::Startuje, None, 1, n, 0);
            assert!(rozdiel(&prvy, &bez).is_some(), "{w}×{h}: starý text sa má líšiť");

            // nová verzia: číta obrazovku jadra cez skutočný formát bodov a kreslí
            let fb = crate::obrazovka::FormatBodu { bajtov: 4, r: (16, 8), g: (8, 8), b: (0, 8), a: (24, 8) };
            let mut bajty = Vec::new();
            fb.preved(&prvy.body, &mut bajty);
            assert!(precitaj(w, h, |x, y, s| fb.spat(&bajty[(y * w + x) * 4..][..s * 4])));
            let jadro = nakresli(w, h, TextStartu::Startuje, None, 1, n, 0);
            assert!(prevzaty(), "{w}×{h}");
            assert_eq!(rozdiel(&prvy, &jadro), None, "{w}×{h}: štartér → obrazovka jadra");
            // KLÍČ (KMS, jazyk už zo SKLENIK.TXT) a slučka (viac fáz, tep)
            for (hotovych, tep) in [(5, 0), (6, 1), (7, 2)] {
                let p = nakresli(w, h, TextStartu::Startuje, Some("sk"), hotovych, n, tep);
                assert_eq!(rozdiel(&prvy, &p), None, "{w}×{h}: KLÍČ, fáz {hotovych}");
            }
            // Domov: nový proces (bez stavu KLÍČA), text zo súboru
            let v = premenna_startu(TextStartu::Startuje, 7, Some("sk"));
            assert!(v.ends_with(" pismo=startera"), "{v}");
            uvolni();
            let start = start_od_premennej(&v).unwrap();
            assert!(!subor().exists(), "súbor sa po prevzatí zmaže");
            let mut pamat = vec![0u8; w * h * 4];
            assert!(crate::tv_obrazovka::kresli_start_do(
                &mut pamat,
                w * 4,
                w as u32,
                h as u32,
                crate::kms::XRGB8888,
                &start
            ));
            let mut domov = Platno::nove(w, h, 0);
            for (b, z) in domov.body.iter_mut().zip(pamat.chunks_exact(4)) {
                *b = u32::from_le_bytes([z[0], z[1], z[2], z[3]]);
            }
            assert_eq!(rozdiel(&prvy, &domov), None, "{w}×{h}: KLÍČ → Domov");
            // po štarte nič neostane – ďalšia obrazovka štartu je celá nová
            uvolni();
            assert!(!prevzaty());
            assert_eq!(premenna_startu(TextStartu::Startuje, 7, None), "text=startuje hotovych=7 jazyk=-");
        }
    }

    /// H495: štartér rovnakej verzie (nová karta) – prevzatý text je bod po bode ten istý ako vlastný.
    #[test]
    fn h495_rovnaka_verzia_bez_zmeny() {
        let vlastny = nakresli(1280, 720, TextStartu::Startuje, None, 1, FAZY.len(), 0);
        assert!(precitaj_z(&vlastny));
        let znova = nakresli(1280, 720, TextStartu::Startuje, None, 1, FAZY.len(), 0);
        assert!(prevzaty());
        assert!(vlastny == znova);
    }

    /// H495: iné slová sa nakreslia po svojom (prvý štart, jazyk), rovnaký riadok ostáva (dlhý štart – nadpis).
    #[test]
    fn h495_ine_slova() {
        let (w, h, n) = (1280, 720, FAZY.len());
        let prvy = obraz_stareho_startera(w, h);
        let vlastny = |t, j| {
            uvolni();
            nakresli(w, h, t, j, 1, n, 0)
        };
        let v = [
            (TextStartu::PrvyStart, None, false),
            (TextStartu::Startuje, Some("en"), false),
            (TextStartu::Dlhy, None, true),
        ];
        for (t, jazyk, nadpis_ostava) in v {
            let cisty = vlastny(t, jazyk);
            assert!(precitaj_z(&prvy));
            let p = nakresli(w, h, t, jazyk, 1, n, 0);
            assert!(prevzaty());
            let o = oblasti(w, h).unwrap();
            let pas = |p: &Platno, o: Oblast| -> Vec<Farba> {
                (o.y..o.y + o.h).flat_map(|y| p.body[y * w + o.x..][..o.w].to_vec()).collect()
            };
            assert_eq!(pas(&p, o[0]) == pas(&prvy, o[0]), nadpis_ostava, "{t:?} {jazyk:?}");
            assert!(pas(&p, o[1]) == pas(&cisty, o[1]), "{t:?} {jazyk:?}: poznámka vlastná");
            assert!(nadpis_ostava || p == cisty, "{t:?} {jazyk:?}");
        }
    }

    /// H495: čo nie je náš text na obrázku štartu, sa nepreberie – čierna, text jadra, plocha, text cez okraj pásu, iný
    /// rozmer, nečitateľná obrazovka; výsledok je vždy vlastná obrazovka.
    #[test]
    fn h495_cudzi_obsah_sa_nepreberie() {
        let (w, h, n) = (1280, 720, FAZY.len());
        let vlastny = nakresli(w, h, TextStartu::Startuje, None, 1, n, 0);
        let o = oblasti(w, h).unwrap();
        let s = |uprav: &dyn Fn(&mut Platno)| {
            let mut p = vlastny.clone();
            uprav(&mut p);
            p
        };
        let bez_textu = super::super::podklad(w, h).p;
        let pokusy: [(&str, Platno); 6] = [
            ("čierna", Platno::nove(w, h, 0)),
            ("bez textu", bez_textu),
            ("text jadra", s(&|p| p.body[(o[0].y + 5) * w + o[0].x + 9] = 0xAAAAAA)),
            (
                "plocha farby textu",
                s(&|p| {
                    for y in o[1].y + 1..o[1].y + o[1].h - 1 {
                        p.body[y * w + o[1].x + 1..][..o[1].w - 2].fill(POZNAMKA);
                    }
                }),
            ),
            ("cez okraj", s(&|p| p.body[(o[0].y + 9) * w + o[0].x] = TEXT)),
            ("iný rozmer", nakresli(960, 540, TextStartu::Startuje, None, 1, n, 0)),
        ];
        for (co, p) in &pokusy {
            assert!(precitaj_z(p), "{co}");
            let q = nakresli(w, h, TextStartu::Startuje, None, 1, n, 0);
            assert!(!prevzaty(), "{co}");
            assert!(q == vlastny, "{co}");
        }
        assert!(!precitaj(w, h, |_, _, _| None));
        assert!(!precitaj(300, 1080, |_, _, s| Some(vec![0; s])), "úzka obrazovka");
        // súbor od KLÍČA: orezaný alebo cudzí
        assert_eq!(zo_suboru(b""), None);
        assert_eq!(zo_suboru(b"H495\x01\0\0\0\xff\xff\xff\xff\xff\xff\xff\xff"), None);
        assert_eq!(zo_suboru(&[ZNACKA.as_slice(), &[0, 5, 0, 0, 0xD0, 2, 0, 0], &[0; 100]].concat()), None);
    }

    /// H495: pásy textu neprekrývajú pás priebehu a pre vlastný text je v nich rezerva.
    #[test]
    fn h495_oblasti() {
        for (w, h) in [(1920, 1080), (1280, 720), (3840, 2160), (960, 540), (2560, 1080), (1024, 768)] {
            let v = oblasti(w, h).unwrap();
            let j = h as f32 / 1080.0;
            assert!(((v[0].y + v[0].h) as f32) < 930.0 * j && v[1].y as f32 > 940.0 * j, "{w}×{h}");
        }
        assert_eq!(oblasti(400, 1080), None);
        assert_eq!(oblasti(0, 0), None);
    }
}
