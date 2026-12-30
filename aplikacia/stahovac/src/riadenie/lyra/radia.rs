//! Rádiá karty LÝRA: zabudovaný zoznam ([`lyra_radia`]) a vlastné rádiá človeka. Adresa ostáva v programe.

use super::KartaLyry;
use super::tvar::Polia;
use crate::hudba::moje::VlastneRadio;
use crate::hudba::radio::StavAdresy;
use crate::riadenie::most::{obj, volitelny};
use lyra_radia::{Skupina, Stanica, Vlajky, Zoznam};
use orchidea_media::json::Json;
use orchidea_tv::lyra::radia::nazov_skupiny;
use orchidea_tv::texty::Jazyk;
use std::sync::OnceLock;

/// Téma vlastných rádií.
const MOJE: &str = "Moje";

fn zabudovane() -> &'static Zoznam {
    static ZOZNAM: OnceLock<Zoznam> = OnceLock::new();
    ZOZNAM.get_or_init(Zoznam::zabudovany)
}

fn krajina(kod: &str) -> &'static str {
    match kod {
        "SK" => "Slovensko",
        "CZ" => "Česko",
        _ => "Svet",
    }
}

fn temy(s: &Stanica) -> Vec<String> {
    let v = s.skupiny.iter().filter(|x| Skupina::TEMY.contains(x));
    v.map(|x| nazov_skupiny(Jazyk::Sk, x.kod())).collect()
}

/// Farba pod písmenami; logá zoznam nemá. Podľa čísla rádia, aby bola vždy rovnaká.
fn farba(id: &str) -> &'static str {
    const FARBY: [&str; 10] = [
        "#2f5596", "#34793a", "#9c5a24", "#7a3f8f", "#8a2f46", "#256f79", "#5a6472", "#3d4f8f", "#7d6a1f",
        "#8b4a3a",
    ];
    FARBY[(lyra_stiahnutie::plan::fnv1a(id.as_bytes()) % FARBY.len() as u64) as usize]
}

/// Rádio pod kľúčom stránky: zo zoznamu alebo vlastné (`r.<číslo>`; bodku čísla v zozname nemajú).
pub enum Radio<'a> {
    ZoZoznamu(&'static Stanica),
    Vlastne(&'a VlastneRadio),
}

impl Radio<'_> {
    /// Číslo bez písmena druhu.
    pub fn id(&self) -> String {
        match self {
            Radio::ZoZoznamu(s) => s.id.clone(),
            Radio::Vlastne(r) => format!(".{}", r.id),
        }
    }
    pub fn nazov(&self) -> &str {
        match self {
            Radio::ZoZoznamu(s) => &s.meno,
            Radio::Vlastne(r) => &r.nazov,
        }
    }
}

impl KartaLyry {
    /// Všetky rádiá: vlastné prvé, ostatné v poradí zoznamu (verejnoprávne najprv).
    pub(super) fn radia(&self) -> Vec<Radio<'_>> {
        let vlastne = self.moje.vlastne_radia.iter().map(Radio::Vlastne);
        vlastne.chain(zabudovane().stanice().iter().map(Radio::ZoZoznamu)).collect()
    }

    pub(super) fn radio(&self, id: &str) -> Option<Radio<'_>> {
        match id.strip_prefix('.') {
            Some(n) => {
                let n = n.parse().ok()?;
                self.moje.vlastne_radia.iter().find(|r| r.id == n).map(Radio::Vlastne)
            }
            None => zabudovane().najdi(id).map(Radio::ZoZoznamu),
        }
    }

    pub(super) fn radio_json(&self, r: &Radio) -> Json {
        let id = r.id();
        let hra = self.hra_radio.as_ref().filter(|h| h.0 == id).and_then(|h| h.1.as_deref());
        let mut v: Polia = vec![
            ("kluc", format!("r{id}").into()),
            ("nazov", r.nazov().into()),
            ("hra", volitelny(hra)),
            ("farba", farba(&id).into()),
            ("logo", Json::Null),
            ("oblubene", self.moje.radia.contains(&id).into()),
        ];
        v.extend(match r {
            Radio::ZoZoznamu(s) => {
                let kvalita = if s.tok == 0 {
                    s.kodek.nazov().into()
                } else {
                    format!("{} {}", s.kodek.nazov(), s.tok)
                };
                vec![
                    ("krajina", krajina(&s.krajina).into()),
                    ("temy", Json::Pole(temy(s).into_iter().map(Json::from).collect())),
                    ("kvalita", kvalita.into()),
                    ("verejnopravne", s.vlajky.ma(Vlajky::VEREJNOPRAVNE).into()),
                    ("bez_reklam", s.vlajky.ma(Vlajky::BEZ_REKLAMY).into()),
                    ("posluchaci", s.vlajky.ma(Vlajky::POSLUCHACI).into()),
                    ("vlastne", false.into()),
                    ("stav", "dobre".into()),
                    ("chyba", Json::Null),
                ]
            }
            Radio::Vlastne(x) => {
                let stav = self.overenie.stav(x.id);
                let (slovo, kvalita, chyba) = match &stav {
                    StavAdresy::Neznamy => ("dobre", "", None),
                    StavAdresy::Overuje => ("overuje", "", None),
                    StavAdresy::Dobra(k) => ("dobre", k.as_str(), None),
                    StavAdresy::Zla(e) => ("chyba", "", Some(e.as_str())),
                };
                vec![
                    ("krajina", krajina(&x.krajina).into()),
                    ("temy", Json::Pole(vec![MOJE.into()])),
                    ("kvalita", kvalita.into()),
                    ("verejnopravne", false.into()),
                    ("bez_reklam", false.into()),
                    ("posluchaci", false.into()),
                    ("vlastne", true.into()),
                    ("stav", slovo.into()),
                    ("chyba", volitelny(chyba)),
                ]
            }
        });
        obj(v)
    }

    pub(super) fn radia_json(&self) -> Json {
        let v = self.radia();
        let mut t: Vec<String> = v
            .iter()
            .flat_map(|r| match r {
                Radio::ZoZoznamu(s) => temy(s),
                Radio::Vlastne(_) => vec![MOJE.into()],
            })
            .collect();
        t.sort_by_key(|t| crate::hudba::text::abeceda(t));
        t.dedup();
        obj(vec![
            ("radia", Json::Pole(v.iter().map(|r| self.radio_json(r)).collect())),
            ("temy", Json::Pole(t.into_iter().map(Json::from).collect())),
        ])
    }

    /// Rádiá, ktoré majú každé slovo v názve alebo v téme.
    pub(super) fn hladaj_radia(&self, hladat: &str) -> Vec<Radio<'_>> {
        let q = crate::hudba::text::slova(hladat);
        let sedi = |r: &Radio| {
            let temy = match r {
                Radio::ZoZoznamu(s) => temy(s).join(" "),
                Radio::Vlastne(_) => MOJE.into(),
            };
            let t = crate::hudba::text::rovnako(&format!("{} {temy}", r.nazov()));
            !q.is_empty() && q.iter().all(|s| t.contains(s.as_str()))
        };
        self.radia().into_iter().filter(sedi).collect()
    }
}
