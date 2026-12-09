//! **Stanice pre obrazovky** – spoločný tvar pre zoznam M3U aj službu Xtream: skupiny, číslo stanice, meno,
//! logo, identifikátor v programe (EPG), archív (spätné prehrávanie – len údaje zo zdroja), adresa prúdu
//! a hlavičky. Obrazovky (vlákno C) kreslia [`ZoznamIptv`]; obľúbené a posledná stanica sú v
//! [`crate::StavIptv`] podľa [`KlucStanice`].

use std::collections::{HashMap, HashSet};

use orchidea_media::m3u::{Archiv, Stanica, ZoznamStanic};
use orchidea_media::odkaz::bez_hesla;
use orchidea_media::xtream::{KategoriaXtream, PrihlasenieXtream, StanicaXtream};

use crate::zdroje::{NAJDLHSI_KLUC, StavIptv};

/// Kľúč stanice – zdroj a stanica v ňom; ostáva rovnaký aj po novom načítaní zoznamu (obľúbené, posledná stanica).
///
/// Stanica: Xtream `x<stream_id>` (číslo prúdu služby – stále); M3U `n:<meno>` (najviac 128 B) – adresa prúdu sa
/// pri zoznamoch s tokenmi mení a `tvg-id` majú rovnaké varianty HD a SD. **\[H\]** Poskytovateľ stanicu
/// premenuje → obľúbená sa stratí; dve stanice s rovnakým menom v jednom zozname majú rovnaký kľúč.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KlucStanice {
    /// identifikátor zdroja ([`crate::ZdrojIptv::id`])
    pub zdroj: String,
    pub stanica: String,
}

impl KlucStanice {
    /// Kľúč stanice Xtream.
    pub fn xtream(zdroj: &str, stream_id: u64) -> KlucStanice {
        KlucStanice { zdroj: zdroj.into(), stanica: format!("x{stream_id}") }
    }

    /// Kľúč stanice zo zoznamu M3U (meno skrátené na hranici znaku).
    pub fn m3u(zdroj: &str, meno: &str) -> KlucStanice {
        let mut k = String::from("n:");
        for c in meno.chars() {
            if k.len() + c.len_utf8() > NAJDLHSI_KLUC {
                break;
            }
            k.push(c);
        }
        KlucStanice { zdroj: zdroj.into(), stanica: k }
    }
}

/// Adresa, v ktorej môže byť meno a heslo (prúd Xtream `/live/meno/heslo/…`, `xmltv.php?username=…`, zoznam
/// s tokenom). `Debug` aj [`TajnaAdresa::na_zobrazenie`] ich skryjú ([`bez_hesla`]); celú adresu dá len
/// [`TajnaAdresa::odkaz`] – pre prehrávač a sieť, nikdy do záznamu.
#[derive(Clone, PartialEq, Eq)]
pub struct TajnaAdresa(String);

impl TajnaAdresa {
    pub fn nova(adresa: impl Into<String>) -> TajnaAdresa {
        TajnaAdresa(adresa.into())
    }

    /// Celá adresa – len pre prehrávač a sieť.
    pub fn odkaz(&self) -> &str {
        &self.0
    }

    /// Adresa na obrazovku a do záznamu – bez mena a hesla.
    pub fn na_zobrazenie(&self) -> String {
        bez_hesla(&self.0)
    }
}

impl std::fmt::Debug for TajnaAdresa {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", bez_hesla(&self.0))
    }
}

/// Skupina staníc (M3U `group-title`, Xtream kategória).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skupina {
    /// identifikátor kategórie Xtream (`category_id`); M3U nemá
    pub id: Option<String>,
    pub meno: String,
    /// počet staníc v skupine
    pub pocet: usize,
}

/// Stanica na obrazovku.
#[derive(Debug, Clone, PartialEq)]
pub struct StanicaIptv {
    pub kluc: KlucStanice,
    /// číslo na ovládači: zo zdroja (M3U `tvg-chno`, Xtream `num`), inak poradie v zozname (od 1)
    pub cislo: u32,
    pub meno: String,
    /// meno skupiny ([`ZoznamIptv::skupiny`])
    pub skupina: Option<String>,
    /// adresa loga (M3U `tvg-logo`, Xtream `stream_icon`)
    pub logo: Option<String>,
    /// identifikátor v programe (M3U `tvg-id`, Xtream `epg_channel_id`) – kľúč do [`crate::Program`]
    pub epg_id: Option<String>,
    /// archív (spätné prehrávanie) podľa zdroja: M3U `catchup`, `catchup-days`, `catchup-source`; Xtream
    /// `tv_archive`, `tv_archive_duration` (spôsob `xc`) – len údaje, adresu archívu zatiaľ neskladáme
    pub archiv: Option<Archiv>,
    /// adresa prúdu pre prehrávač (D)
    pub adresa: TajnaAdresa,
    /// hlavička `User-Agent` pre prúd, ak ju zoznam predpisuje
    pub user_agent: Option<String>,
    /// hlavička `Referer` pre prúd
    pub referer: Option<String>,
}

/// Stanice jedného zdroja.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ZoznamIptv {
    /// identifikátor zdroja
    pub zdroj: String,
    /// skupiny v poradí zdroja (Xtream: poradie kategórií; M3U: prvý výskyt)
    pub skupiny: Vec<Skupina>,
    pub stanice: Vec<StanicaIptv>,
    /// adresy programu XMLTV: zadaná pri zdroji, z hlavičky M3U (`url-tvg`, `x-tvg-url`) alebo `xmltv.php`
    pub program: Vec<TajnaAdresa>,
    /// odchýlky zoznamu (na zobrazenie, nikdy dôvod na pád)
    pub odchylky: Vec<String>,
    /// **H135 (nález H134 d1):** telo zoznamu M3U skončilo koncom spojenia TLS bez close_notify – zoznam môže byť
    /// skrátený (pamäť staníc ho pri veľkom úbytku neprepíše hneď); Xtream a riadne ukončené telo `false`
    pub bez_close_notify: bool,
}

/// Malé písmená bez diakritiky – hľadanie „jednotka“ nájde „Jednotka HD“, „cesko“ nájde „Česko“.
pub fn bez_diakritiky(t: &str) -> String {
    let mut v = String::with_capacity(t.len());
    for c in t.chars().flat_map(char::to_lowercase) {
        v.push(match c {
            'á' | 'ä' | 'à' | 'â' | 'ã' | 'å' | 'ą' | 'ă' => 'a',
            'č' | 'ć' | 'ç' => 'c',
            'ď' | 'đ' => 'd',
            'é' | 'ě' | 'ë' | 'è' | 'ê' | 'ę' => 'e',
            'í' | 'ï' | 'ì' | 'î' => 'i',
            'ĺ' | 'ľ' | 'ł' => 'l',
            'ň' | 'ń' | 'ñ' => 'n',
            'ó' | 'ô' | 'ö' | 'ò' | 'õ' | 'ő' | 'ø' => 'o',
            'ŕ' | 'ř' => 'r',
            'š' | 'ś' | 'ş' | 'ș' => 's',
            'ť' | 'ţ' | 'ț' => 't',
            'ú' | 'ů' | 'ü' | 'ù' | 'û' | 'ű' => 'u',
            'ý' | 'ÿ' => 'y',
            'ž' | 'ź' | 'ż' => 'z',
            c => c,
        });
    }
    v
}

impl ZoznamIptv {
    /// Stanice zo zoznamu M3U ([`orchidea_media::m3u::rozober_stanice`]); `epg` = program zadaný pri zdroji –
    /// nahradí `url-tvg` / `x-tvg-url` z hlavičky zoznamu (vlastník vybral iný program; dva veľké programy sa
    /// nesťahujú).
    pub fn z_m3u(zdroj: &str, z: &ZoznamStanic, epg: Option<&str>) -> ZoznamIptv {
        let mut v = ZoznamIptv { zdroj: zdroj.into(), odchylky: z.odchylky.clone(), ..ZoznamIptv::default() };
        match epg {
            Some(e) => v.program.push(TajnaAdresa::nova(e)),
            None => {
                for a in &z.program {
                    if !v.program.iter().any(|p| p.odkaz() == a) {
                        v.program.push(TajnaAdresa::nova(a.clone()));
                    }
                }
            }
        }
        for s in &z.stanice {
            let kluc = KlucStanice::m3u(zdroj, &s.meno);
            v.pridaj(s, kluc, None);
        }
        v
    }

    /// Stanice služby Xtream: kategórie v poradí služby, stanice s adresou prúdu s príponou `pripona`
    /// ([`orchidea_media::xtream::UcetXtream::pripona`] – `ts`, ak ho služba dovolí, rozhodnutie D5).
    pub fn z_xtream(
        zdroj: &str,
        p: &PrihlasenieXtream,
        pripona: &str,
        kategorie: &[KategoriaXtream],
        stanice: &[StanicaXtream],
    ) -> ZoznamIptv {
        let mut v = ZoznamIptv { zdroj: zdroj.into(), ..ZoznamIptv::default() };
        v.program.push(TajnaAdresa::nova(crate::xtream::adresa_xmltv(p)));
        for k in kategorie {
            if !v.skupiny.iter().any(|s| s.id.as_deref() == Some(&k.id)) {
                v.skupiny.push(Skupina { id: Some(k.id.clone()), meno: k.meno.clone(), pocet: 0 });
            }
        }
        for s in stanice {
            let m = s.do_stanice(p, pripona, kategorie);
            let id_skupiny = s.kategorie.first().cloned();
            v.pridaj(&m, KlucStanice::xtream(zdroj, s.id), id_skupiny);
        }
        // kategórie bez staníc sa nezobrazia
        v.skupiny.retain(|s| s.pocet > 0);
        v
    }

    fn pridaj(&mut self, s: &Stanica, kluc: KlucStanice, id_skupiny: Option<String>) {
        let poradie = u32::try_from(self.stanice.len() + 1).unwrap_or(u32::MAX);
        if let Some(g) = &s.skupina {
            match self.skupiny.iter_mut().find(|x| &x.meno == g) {
                Some(x) => x.pocet += 1,
                None => self.skupiny.push(Skupina { id: id_skupiny, meno: g.clone(), pocet: 1 }),
            }
        }
        self.stanice.push(StanicaIptv {
            kluc,
            cislo: s.cislo.unwrap_or(poradie),
            meno: s.meno.clone(),
            skupina: s.skupina.clone(),
            logo: s.logo.clone(),
            epg_id: s.tvg_id.clone(),
            archiv: s.archiv.clone(),
            adresa: TajnaAdresa::nova(s.adresa.clone()),
            user_agent: s.user_agent.clone(),
            referer: s.referer.clone(),
        });
    }

    /// Stanice skupiny v poradí zdroja.
    pub fn v_skupine<'a>(&'a self, skupina: &'a str) -> impl Iterator<Item = &'a StanicaIptv> + 'a {
        self.stanice.iter().filter(move |s| s.skupina.as_deref() == Some(skupina))
    }

    /// Hľadanie v menách staníc – bez ohľadu na veľkosť písmen a diakritiku; každé slovo musí byť v mene.
    pub fn hladaj(&self, text: &str) -> Vec<&StanicaIptv> {
        let slova: Vec<String> = bez_diakritiky(text).split_whitespace().map(str::to_string).collect();
        if slova.is_empty() {
            return Vec::new();
        }
        self.stanice
            .iter()
            .filter(|s| {
                let m = bez_diakritiky(&s.meno);
                slova.iter().all(|w| m.contains(w.as_str()))
            })
            .collect()
    }

    /// Stanica podľa čísla (prvá s týmto číslom).
    pub fn podla_cisla(&self, cislo: u32) -> Option<&StanicaIptv> {
        self.stanice.iter().find(|s| s.cislo == cislo)
    }

    /// Stanica podľa kľúča (prvá s týmto kľúčom).
    pub fn podla_kluca(&self, k: &KlucStanice) -> Option<&StanicaIptv> {
        self.stanice.iter().find(|s| &s.kluc == k)
    }

    /// Obľúbené stanice tohto zdroja v poradí pridania medzi obľúbené.
    pub fn oblubene<'a>(&'a self, stav: &StavIptv) -> Vec<&'a StanicaIptv> {
        let mut prve: HashMap<&KlucStanice, &StanicaIptv> = HashMap::new();
        for s in &self.stanice {
            prve.entry(&s.kluc).or_insert(s);
        }
        stav.oblubene.iter().filter_map(|k| prve.get(k).copied()).collect()
    }

    /// Identifikátory v programe všetkých staníc (filter pre [`crate::FiltrProgramu`]).
    pub fn epg_idy(&self) -> HashSet<String> {
        self.stanice.iter().filter_map(|s| s.epg_id.clone()).collect()
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_media::m3u;

    #[test]
    fn m3u_na_obrazovku() {
        let t = "#EXTM3U url-tvg=\"http://epg.iptv.example/a.xml\"\n\
#EXTINF:-1 tvg-id=\"jednotka.sk\" tvg-logo=\"http://iptv.example/j.png\" group-title=\"Správy\" tvg-chno=\"1\" catchup=\"default\" catchup-days=\"3\",Jednotka HD\n\
http://iptv.example/live/jan/Tajne1/101.ts\n\
#EXTINF:-1 group-title=\"Šport\",Šport 2\n\
http://iptv.example/s2.m3u8?token=xyz\n\
#EXTINF:-1 group-title=\"Správy\" user-agent=\"Prehravac/2\",Česká stanica\n\
http://iptv.example/c.ts\n";
        let z = m3u::rozober_stanice(t, "http://iptv.example/zoznam.m3u").unwrap();
        assert_eq!(ZoznamIptv::z_m3u("z1", &z, None).program[0].odkaz(), "http://epg.iptv.example/a.xml");
        let v = ZoznamIptv::z_m3u("z1", &z, Some("https://epg.iptv.example/b.xml.gz"));
        assert_eq!(
            v.program.iter().map(TajnaAdresa::odkaz).collect::<Vec<_>>(),
            ["https://epg.iptv.example/b.xml.gz"],
            "program zadaný pri zdroji nahradí url-tvg"
        );
        assert_eq!(
            v.skupiny,
            [
                Skupina { id: None, meno: "Správy".into(), pocet: 2 },
                Skupina { id: None, meno: "Šport".into(), pocet: 1 }
            ]
        );
        let j = &v.stanice[0];
        assert_eq!(
            (j.cislo, j.kluc.stanica.as_str(), j.epg_id.as_deref()),
            (1, "n:Jednotka HD", Some("jednotka.sk"))
        );
        assert_eq!(j.archiv.as_ref().and_then(|a| a.dni), Some(3));
        assert_eq!((v.stanice[1].cislo, v.stanice[2].cislo), (2, 3), "bez tvg-chno → poradie");
        assert_eq!(v.stanice[2].user_agent.as_deref(), Some("Prehravac/2"));
        assert!(!format!("{v:?}").contains("Tajne1"), "adresa prúdu bez hesla v Debug");
        assert_eq!(j.adresa.na_zobrazenie(), "http://iptv.example/live/…/…/101.ts");
        assert_eq!(v.v_skupine("Správy").count(), 2);
        assert_eq!(v.hladaj("cesKA").len(), 1);
        assert_eq!(v.hladaj("sport 2")[0].meno, "Šport 2");
        assert!(v.hladaj("  ").is_empty());
        assert_eq!(v.podla_cisla(3).unwrap().meno, "Česká stanica");
        let mut stav = StavIptv::default();
        stav.prepni_oblubenu(&KlucStanice::m3u("z1", "Česká stanica")).unwrap();
        stav.prepni_oblubenu(&KlucStanice::m3u("z9", "Jednotka HD")).unwrap();
        stav.prepni_oblubenu(&KlucStanice::m3u("z1", "Jednotka HD")).unwrap();
        let o: Vec<&str> = v.oblubene(&stav).iter().map(|s| s.meno.as_str()).collect();
        assert_eq!(o, ["Česká stanica", "Jednotka HD"]);
        assert_eq!(v.epg_idy().len(), 1);
        assert_eq!(KlucStanice::m3u("z1", &"ž".repeat(200)).stanica.len(), NAJDLHSI_KLUC);
    }
}
