//! **Sonda stôp pre Návrh k stiahnutiu** (H473) – krátka požiadavka na začiatok súboru alebo prúdu (Range
//! `bytes=0-…`, najviac [`SONDA_BAJTOV`]); spojenie sa zavrie hneď po prečítaní začiatku. Pri MP4 s `moov` na konci
//! (`ChybaSondy::TrebaUdaje`) ešte jedna požiadavka na koniec súboru. Stopy rozozná `lyra_stiahnutie::sonda_stop`
//! (mená a príznaky podľa pravidiel H471).
//!
//! **Pravidlo účtu:** jedno spojenie prúdu naraz – sondu riadenie spustí, len keď sa práve nič nesťahuje;
//! presmerovanie sa nasleduje najviac trikrát a nikdy z `https://` na `http://`. Chyba je krátke slovo, **nikdy
//! adresa** (adresa má v sebe meno a heslo účtu).

use lyra_iptv::TajnaAdresa;
use lyra_stiahnutie::{
    ChybaSondy, PlanStiahnutia, Rozsah, SietStiahnutia, SondaStop, StopaZdroja, sonda_stop, sonda_stop_casti,
};
use orchidea_tv::tvprogram::{DruhStopyNavrhu, RiadokStopy};
use std::io::Read;

/// Koľko bajtov zo začiatku stačí (MPEG-TS s titulkami radšej 8 MB).
pub const SONDA_BAJTOV: u64 = 8 << 20;
/// Najviac bajtov konca súboru (MP4 – `moov`).
pub const KONIEC_BAJTOV: u64 = 32 << 20;

/// Prečíta najviac `n` bajtov z adresy (s rozsahom od `od`); vráti bajty a celú dĺžku súboru, ak ju server
/// uviedol. Presmerovanie najviac 3×.
fn citaj(
    siet: &mut dyn SietStiahnutia,
    adresa: &TajnaAdresa,
    od: u64,
    n: u64,
) -> Result<(Vec<u8>, Option<u64>), String> {
    let mut a = adresa.clone();
    for _ in 0..4 {
        let rozsah = Rozsah { od, po: Some(od + n - 1) };
        let mut o = siet.ziskaj(&a, Some(rozsah))?;
        let h = o.hlavicky.clone();
        if (300..400).contains(&h.stav) {
            let ciel = absolutna(a.odkaz(), &h.presmerovanie.ok_or("presmerovanie bez cieľa")?);
            if a.odkaz().starts_with("https://") && ciel.starts_with("http://") {
                return Err("HTTPS nesmie prejsť na HTTP".into());
            }
            drop(o);
            a = TajnaAdresa::nova(ciel);
            continue;
        }
        if !(200..300).contains(&h.stav) {
            return Err(format!("server odpovedal {}", h.stav));
        }
        // celá dĺžka: „bytes 0-99/12345“ pri 206, inak Content-Length pri 200
        let celkom = match h.rozsah.as_deref().and_then(|r| r.rsplit_once('/')) {
            Some((_, d)) => d.trim().parse().ok(),
            None if h.stav == 200 => h.dlzka,
            None => None,
        };
        // server bez rozsahu (200) pošle celé telo od začiatku – pri od > 0 sa preskočí
        let preskocit = if h.stav == 200 { od } else { 0 };
        let mut v = Vec::new();
        let mut buf = vec![0u8; 64 << 10];
        let mut precitane = 0u64;
        while (v.len() as u64) < n {
            let k = o.telo.read(&mut buf).map_err(|_| "spojenie prerušené".to_string())?;
            if k == 0 {
                break;
            }
            let mut zac = 0;
            if precitane < preskocit {
                zac = ((preskocit - precitane) as usize).min(k);
            }
            precitane += k as u64;
            let zvysok = (n as usize).saturating_sub(v.len());
            v.extend_from_slice(&buf[zac..k][..(k - zac).min(zvysok)]);
        }
        // telo sa zahodí – spojenie sa zavrie (nesťahuje sa zvyšok prúdu)
        drop(o);
        return Ok((v, celkom));
    }
    Err("priveľa presmerovaní".into())
}

/// Absolútna adresa presmerovania (relatívna `/cesta` k serveru pôvodnej adresy).
fn absolutna(povodna: &str, ciel: &str) -> String {
    if ciel.contains("://") {
        return ciel.to_string();
    }
    let zac = povodna.find("://").map_or(0, |i| i + 3);
    let server = povodna[zac..].find('/').map_or(povodna.len(), |i| zac + i);
    if ciel.starts_with('/') {
        format!("{}{ciel}", &povodna[..server])
    } else {
        format!("{}/{ciel}", &povodna[..server])
    }
}

/// Sonda stôp plánu: skúša kandidátov v poradí (prvý, ktorý dá stopy). **H479:** zoznam HLS (aj po presmerovaní
/// archívu) rozozná `sonda_stop` z hlavného zoznamu – video, všetky zvukové vydania a titulky bez segmentov.
pub fn sonda_planu(siet: &mut dyn SietStiahnutia, plan: &PlanStiahnutia) -> Result<SondaStop, String> {
    let mut posledna = "bez adresy".to_string();
    for k in &plan.kandidati {
        let (zaciatok, celkom) = match citaj(siet, &k.adresa, 0, SONDA_BAJTOV) {
            Ok(x) => x,
            Err(e) => {
                posledna = e;
                continue;
            }
        };
        match sonda_stop(&zaciatok, celkom) {
            Ok(s) => return Ok(s),
            Err(ChybaSondy::TrebaUdaje { od }) => {
                let n = celkom.map_or(KONIEC_BAJTOV, |c| c.saturating_sub(od).min(KONIEC_BAJTOV)).max(1);
                match citaj(siet, &k.adresa, od, n) {
                    Ok((koniec, _)) => match sonda_stop_casti(vec![(0, zaciatok), (od, koniec)], celkom) {
                        Ok(s) => return Ok(s),
                        Err(e) => posledna = e.to_string(),
                    },
                    Err(e) => posledna = e,
                }
            }
            Err(e) => posledna = e.to_string(),
        }
    }
    Err(posledna)
}

/// Riadky obrazovky výberu stôp zo sondy (všetky zapísateľné označené).
pub fn riadky_stop(s: &SondaStop) -> Vec<RiadokStopy> {
    s.stopy.iter().map(riadok_stopy).collect()
}

/// Jedna stopa pre obrazovku.
pub fn riadok_stopy(x: &StopaZdroja) -> RiadokStopy {
    use lyra_stiahnutie::DruhMkv;
    let druh = match x.druh {
        Some(DruhMkv::Video) => DruhStopyNavrhu::Obraz,
        Some(DruhMkv::Zvuk) => DruhStopyNavrhu::Zvuk,
        Some(DruhMkv::Titulky) => DruhStopyNavrhu::Titulky,
        _ => DruhStopyNavrhu::Ine,
    };
    let mut p = vec![x.kodek.clone()];
    if let (Some(w), Some(h)) = (x.sirka, x.vyska) {
        p.push(format!("{w} × {h}"));
    }
    if let Some(k) = x.kanalov {
        p.push(format!("{k} kanály"));
    }
    for (ano, t) in [
        (x.predvolena, "predvolená"),
        (x.vynutena, "vynútené"),
        (x.pre_nepocujucich, "pre nepočujúcich"),
        (x.pre_nevidiacich, "pre nevidiacich"),
        (x.komentar, "komentár"),
    ] {
        if ano {
            p.push(t.into());
        }
    }
    if let Some(z) = &x.meno_zdroja {
        p.push(format!("v zdroji „{z}“"));
    }
    p.retain(|t| !t.is_empty());
    RiadokStopy {
        id: x.id,
        druh,
        // v súbore sa vynútené titulky volajú vždy len „Forced“, človek potrebuje vidieť aj jazyk
        meno: if x.meno == lyra_stiahnutie::pravidla::MENO_VYNUTENYCH {
            format!("{} – {}", x.meno_jazyka, x.meno)
        } else {
            x.meno.clone()
        },
        podrobnosti: p.join(" · "),
        zapisatelna: x.zapisatelna,
        dovod: x.dovod.clone(),
        oznacena: x.oznacena && x.zapisatelna,
    }
}
