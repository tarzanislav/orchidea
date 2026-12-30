//! **Prezeranie knižnice Kinovne:** výber, hľadanie, filtre a radenie nad zoznamom titulov v pamäti. Server o tom nevie.

use super::karta::Karta;
use lyra_iptv::bez_diakritiky;
use lyra_s3::TitulServera;
use std::cmp::Reverse;
use std::collections::HashMap;

/// Miesto titulu v zozname: druh (0 filmy, 1 seriály) a poradie.
pub type Miesto = (usize, usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Moje {
    #[default]
    Vsetko,
    Oblubene,
    Chcem,
    Rozpozerane,
    Pozrete,
}

/// Čo si človek vybral. V jednom filtri platí „alebo“, medzi filtrami „a zároveň“.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Vyber {
    /// `None` = filmy aj seriály
    pub druh: Option<usize>,
    pub moje: Moje,
    pub hladat: String,
    /// `pridane` (predvolené), `nazov`, `rok`, `hodnotenie`; `-` na konci naopak, `nahodne` podľa `semienko`
    pub radenie: String,
    pub semienko: u64,
    pub zanre: Vec<String>,
    pub kvalita: Vec<String>,
    pub krajiny: Vec<String>,
    pub jazyky: Vec<String>,
    pub od_roku: Option<u32>,
    pub do_roku: Option<u32>,
    pub nevidene: bool,
}

/// Z čoho sa dá vo filtroch vyberať a koľko titulov to má; čo server v zozname neposiela, je prázdne.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Moznosti {
    pub zanre: Vec<(String, usize)>,
    pub kvalita: Vec<(String, usize)>,
    pub krajiny: Vec<(String, usize)>,
    pub jazyky: Vec<(String, usize)>,
    pub roky: Option<(u32, u32)>,
}

/// Názvy pripravené na hľadanie a radenie; stačí raz pre jeden zoznam titulov.
#[derive(Debug, Default)]
pub struct Kniznica {
    verzia: u64,
    /// názov a pôvodný názov malými písmenami a bez diakritiky
    kluce: [Vec<(String, String)>; 2],
}

fn pozrety(k: &Karta, t: &TitulServera) -> bool {
    let u = k.udaje_titulu(t);
    u.pozrete || t.serial && u.zacate && u.nepozretych == Some(0)
}

impl Kniznica {
    pub fn obnov(&mut self, k: &Karta) {
        if self.verzia == k.verzia {
            return;
        }
        self.verzia = k.verzia;
        let kluc = |t: &TitulServera| {
            (bez_diakritiky(&t.nazov), t.povodny.as_deref().map(bez_diakritiky).unwrap_or_default())
        };
        self.kluce = [0, 1].map(|d| k.tituly[d].iter().map(kluc).collect());
    }

    /// Tituly druhu, ktoré človek chce vidieť, bez filtrov.
    fn zaklad(&self, k: &Karta, v: &Vyber) -> Vec<Miesto> {
        let slova: Vec<String> = bez_diakritiky(&v.hladat).split_whitespace().map(String::from).collect();
        let druhy = v.druh.map_or(0..2, |d| d..d + 1);
        let vsetky = druhy.flat_map(|d| (0..k.tituly[d].len()).map(move |i| (d, i)));
        vsetky
            .filter(|&(d, i)| {
                let t = &k.tituly[d][i];
                let u = k.udaje_titulu(t);
                let moje = match v.moje {
                    Moje::Vsetko => true,
                    Moje::Oblubene => u.oblubene,
                    Moje::Chcem => u.na_neskor,
                    Moje::Rozpozerane if t.serial => u.zacate && !pozrety(k, t),
                    Moje::Rozpozerane => !u.pozrete && u.priebeh.is_some_and(|p| p > 0.0 && p < 0.95),
                    Moje::Pozrete => pozrety(k, t),
                };
                let ma = |s: &String| {
                    let (nazov, povodny) = &self.kluce[d][i];
                    nazov.contains(s.as_str()) || povodny.contains(s.as_str())
                };
                moje && slova.iter().all(ma)
            })
            .collect()
    }

    /// Tituly podľa výberu, filtrov a radenia. Knižnica musí byť obnovená podľa tej istej karty.
    pub fn vyber(&self, k: &Karta, v: &Vyber) -> Vec<Miesto> {
        let titul = |m: &Miesto| &k.tituly[m.0][m.1];
        let nazov = |m: &Miesto| self.kluce[m.0][m.1].0.as_str();
        let mut z = self.zaklad(k, v);
        let sedi = |chce: &[String], ma: &[String]| chce.is_empty() || ma.iter().any(|x| chce.contains(x));
        z.retain(|m| {
            let t = titul(m);
            let rok = |hranica: Option<u32>, f: fn(&u32, &u32) -> bool| {
                hranica.is_none_or(|h| t.rok.is_some_and(|r| f(&r, &h)))
            };
            sedi(&v.zanre, &t.zanre)
                && sedi(&v.kvalita, &t.odznaky)
                && sedi(&v.krajiny, &t.krajiny)
                && sedi(&v.jazyky, t.jazyk.as_slice())
                && rok(v.od_roku, u32::ge)
                && rok(v.do_roku, u32::le)
                && !(v.nevidene && pozrety(k, t))
        });
        let (radenie, naopak) =
            v.radenie.strip_suffix('-').map_or((v.radenie.as_str(), false), |r| (r, true));
        // tituly, pri ktorých údaj chýba, sú vždy na konci
        let cislo = |c: Option<u32>| (c.is_none(), c.map(|c| if naopak { c } else { u32::MAX - c }));
        match radenie {
            "nazov" => z.sort_by(|a, b| nazov(a).cmp(nazov(b))),
            "rok" => z.sort_by_key(|m| cislo(titul(m).rok)),
            "hodnotenie" => {
                z.sort_by_key(|m| cislo(titul(m).hodnotenie.map(|h| (h.clamp(0.0, 10.0) * 100.0) as u32)));
            }
            "nahodne" => z.sort_by_cached_key(|m| {
                let kluc = format!("{}/{}", v.semienko, titul(m).id);
                (lyra_stiahnutie::plan::fnv1a(kluc.as_bytes()), *m)
            }),
            // zoznam je od naposledy pridaného; pri hľadaní sú prvé tie, ktoré sa hľadaným začínajú
            "" if !v.hladat.trim().is_empty() => {
                let h = bez_diakritiky(v.hladat.trim());
                z.sort_by_key(|m| Reverse(nazov(m).starts_with(&h)));
            }
            _ => {}
        }
        if naopak && matches!(radenie, "nazov" | "pridane") {
            z.reverse();
        }
        z
    }

    pub fn moznosti(&self, k: &Karta, v: &Vyber) -> Moznosti {
        #[derive(Default)]
        struct Pocty<'a>(HashMap<&'a str, usize>);
        impl<'a> Pocty<'a> {
            fn pridaj(&mut self, v: &'a [String]) {
                v.iter().for_each(|x| *self.0.entry(x.as_str()).or_default() += 1);
            }
            fn hotove(self) -> Vec<(String, usize)> {
                let mut v: Vec<_> = self.0.into_iter().map(|(m, n)| (m.to_string(), n)).collect();
                v.sort_by_cached_key(|(m, n)| (Reverse(*n), bez_diakritiky(m)));
                v
            }
        }
        let z = self.zaklad(k, v);
        let (mut zanre, mut kvalita) = (Pocty::default(), Pocty::default());
        let (mut krajiny, mut jazyky) = (Pocty::default(), Pocty::default());
        let (mut roky, mut so_zanrom): (Option<(u32, u32)>, usize) = (None, 0);
        for t in z.iter().map(|m| &k.tituly[m.0][m.1]) {
            zanre.pridaj(&t.zanre);
            so_zanrom += usize::from(!t.zanre.is_empty());
            kvalita.pridaj(&t.odznaky);
            krajiny.pridaj(&t.krajiny);
            jazyky.pridaj(t.jazyk.as_slice());
            if let Some(r) = t.rok {
                roky = Some(roky.map_or((r, r), |(a, b)| (a.min(r), b.max(r))));
            }
        }
        Moznosti {
            // žáner známy len pri pár otvorených tituloch by vo filtri klamal
            zanre: if so_zanrom * 2 > z.len() { zanre.hotove() } else { Vec::new() },
            kvalita: kvalita.hotove(),
            krajiny: krajiny.hotove(),
            jazyky: jazyky.hotove(),
            roky,
        }
    }

    /// Začiatočné písmená a miesto, kde ktoré začína; všetko okrem A – Z je pod #.
    pub fn pismena(&self, z: &[Miesto]) -> Vec<(char, usize)> {
        let mut v: Vec<(char, usize)> = Vec::new();
        for (i, m) in z.iter().enumerate() {
            let prve = self.kluce[m.0][m.1].0.chars().next().filter(char::is_ascii_alphabetic);
            let p = prve.map_or('#', |c| c.to_ascii_uppercase());
            if !v.iter().any(|x| x.0 == p) {
                v.push((p, i));
            }
        }
        v
    }

    /// Tituly s najviac spoločnými žánrami; bez známych žánrov nič.
    pub fn podobne(&self, k: &Karta, id: &str, zanre: &[String], pocet: usize) -> Vec<Miesto> {
        let Some(&(druh, i)) = k.index.get(id) else { return Vec::new() };
        let rok = k.tituly[druh][i].rok.unwrap_or(0);
        let mut z: Vec<(usize, u32, Miesto)> = Vec::new();
        for (j, t) in k.tituly[druh].iter().enumerate().filter(|(j, _)| *j != i) {
            let spolocne = t.zanre.iter().filter(|x| zanre.contains(x)).count();
            if spolocne > 0 {
                z.push((spolocne, t.rok.unwrap_or(0).abs_diff(rok), (druh, j)));
            }
        }
        z.sort_by_key(|(n, rozdiel, m)| (Reverse(*n), *rozdiel, *m));
        z.into_iter().take(pocet).map(|x| x.2).collect()
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use lyra_s3::UdajePouzivatela;
    use std::sync::Arc;

    fn titul(i: u32, nazov: &str, serial: bool) -> TitulServera {
        TitulServera {
            id: format!("{}{i}", if serial { 's' } else { 'f' }),
            serial,
            nazov: nazov.into(),
            rok: Some(1990 + i),
            hodnotenie: Some(f64::from(i % 7) + 0.5),
            odznaky: if i.is_multiple_of(2) { vec!["4K".into()] } else { Vec::new() },
            ..TitulServera::default()
        }
    }

    fn karta() -> Karta {
        let nazvy = ["Čierny les", "Biely most", "1 deň", "Les a voda", "Ágnes", "Zelený dom"];
        let mut filmy: Vec<_> = nazvy.iter().zip(0..).map(|(n, i)| titul(i, n, false)).collect();
        filmy[4].povodny = Some("The Forest".into());
        filmy[2].rok = None;
        filmy[1].pouzivatel = UdajePouzivatela { pozrete: true, oblubene: true, ..Default::default() };
        let mut serial = titul(9, "Lesníci", true);
        serial.pouzivatel = UdajePouzivatela { zacate: true, nepozretych: Some(3), ..Default::default() };
        let mut k = Karta::default();
        k.nastav_tituly([Arc::new(filmy), Arc::new(vec![serial])]);
        k
    }

    fn mena(k: &Karta, v: &Vyber) -> Vec<String> {
        let mut kn = Kniznica::default();
        kn.obnov(k);
        kn.vyber(k, v).iter().map(|m| k.tituly[m.0][m.1].nazov.clone()).collect()
    }

    #[test]
    fn hladanie_a_radenie() {
        let k = karta();
        let v = |f: fn(&mut Vyber)| {
            let mut v = Vyber::default();
            f(&mut v);
            mena(&karta(), &v)
        };
        assert_eq!(v(|v| v.hladat = " LES".into()), ["Les a voda", "Lesníci", "Čierny les"]);
        assert_eq!(v(|v| v.hladat = "forest".into()), ["Ágnes"], "aj pôvodný názov");
        assert_eq!(
            v(|v| (v.druh, v.radenie) = (Some(0), "nazov".into()))[..3],
            ["1 deň", "Ágnes", "Biely most"]
        );
        assert_eq!(v(|v| (v.druh, v.radenie) = (Some(0), "rok".into())).last().unwrap(), "1 deň");
        assert_eq!(v(|v| (v.druh, v.radenie) = (Some(0), "rok-".into())).last().unwrap(), "1 deň");
        assert_eq!(v(|v| (v.druh, v.radenie) = (Some(0), "pridane-".into()))[0], "Zelený dom");
        let nahodne = |s| mena(&k, &Vyber { radenie: "nahodne".into(), semienko: s, ..Vyber::default() });
        assert_eq!(nahodne(1), nahodne(1));
        assert!((2..9).any(|s| nahodne(s) != nahodne(1)));
        let mut kn = Kniznica::default();
        kn.obnov(&k);
        let z = kn.vyber(&k, &Vyber { radenie: "nazov".into(), druh: Some(0), ..Vyber::default() });
        assert_eq!(kn.pismena(&z), [('#', 0), ('A', 1), ('B', 2), ('C', 3), ('L', 4), ('Z', 5)]);
    }

    #[test]
    fn moje_a_filtre() {
        let mut k = karta();
        let moje = |k: &Karta, moje| mena(k, &Vyber { moje, ..Vyber::default() });
        assert_eq!(moje(&k, Moje::Oblubene), ["Biely most"]);
        assert_eq!(
            (moje(&k, Moje::Pozrete), moje(&k, Moje::Rozpozerane)),
            (vec!["Biely most".into()], vec!["Lesníci".into()])
        );
        // zmena platí hneď, aj keď ju zoznam ešte nemá
        k.udaje_mut("f0").na_neskor = true;
        k.udaje_mut("s9").nepozretych = Some(0);
        assert_eq!((moje(&k, Moje::Chcem), moje(&k, Moje::Pozrete).len()), (vec!["Čierny les".into()], 2));
        let f = |v: Vyber| mena(&k, &v);
        assert_eq!(f(Vyber { kvalita: vec!["4K".into()], ..Default::default() }).len(), 3);
        assert_eq!(f(Vyber { od_roku: Some(1994), do_roku: Some(1995), ..Default::default() }).len(), 2);
        assert_eq!(f(Vyber { nevidene: true, ..Default::default() }).len(), 5);
        let mut kn = Kniznica::default();
        kn.obnov(&k);
        let m = kn.moznosti(&k, &Vyber { druh: Some(0), ..Default::default() });
        assert_eq!((m.kvalita, m.roky), (vec![("4K".into(), 3)], Some((1990, 1995))));
        assert!(m.zanre.is_empty(), "žánre nie sú známe");
    }

    #[test]
    fn zanre_a_podobne() {
        let mut k = karta();
        let mut filmy = k.tituly[0].to_vec();
        for (t, z) in filmy.iter_mut().zip(["Krimi,Dráma", "Dráma", "Krimi", "Krimi,Dráma", ""]) {
            t.zanre = z.split(',').filter(|z| !z.is_empty()).map(String::from).collect();
        }
        k.nastav_tituly([Arc::new(filmy), Arc::default()]);
        let mut kn = Kniznica::default();
        kn.obnov(&k);
        let m = kn.moznosti(&k, &Vyber::default());
        assert_eq!(m.zanre, [("Dráma".into(), 3), ("Krimi".into(), 3)]);
        let krimi = Vyber { zanre: vec!["Krimi".into()], ..Default::default() };
        assert_eq!(kn.vyber(&k, &krimi).len(), 3);
        let p = kn.podobne(&k, "f0", &k.tituly[0][0].zanre, 2);
        assert_eq!(p, [(0, 3), (0, 1)], "najviac spoločných žánrov, potom blízky rok");
    }
}
