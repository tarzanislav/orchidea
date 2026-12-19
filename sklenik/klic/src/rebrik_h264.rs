//! **H323 (A, 18. 12. 2026) – „rebrík“ jednosnímkových tokov H.264 v samomeraní** (posudok H320, časť 4).
//!
//! Zmerané [F]: na 02 X96 Max Plus sú toky x264 High 1920 × 1080 zlé už v prvej snímke (0/24, samomeranie 17. 12.)
//! a bloky PCM s vypnutým odblokovaním majú zlé spodné 4 riadky každého radu makroblokov (R242). Bloky PCM so
//! zapnutým filtrom sú presné – to však o filtri nič nehovorí: pri I_PCM je QP 0, α = 0 a filter nezmení ani bod
//! (ITU-T H.264 8.7.2.2). **Odblokovanie na hardvéri teda doteraz nebolo overené** (nález H320).
//!
//! Rebrík preto pridáva na každom stupni **jeden nástroj dekodéra** a hardvér porovná **bod po bode** s vlastným
//! softvérovým dekodérom B (`h264-dekoder`, v CI bitovo zhodný s FFmpeg). Stačí 1 až 3 snímky, bez televízora
//! a bez vlastníka – beží na 01 aj 02 ako časť skúšky videa:
//!
//! | stupeň | nástroj navyše | zdroj toku |
//! |---|---|---|
//! | 1 | bloky PCM, odblokovanie vypnuté (známa chyba – kontrola) | vlastný kód |
//! | 2 | vnútorná predikcia Intra 16×16 bez zvyškov | vlastný kód |
//! | 3 | zvyšky s CAVLC (snímka I), bez filtra | vlastný kód (koeficient DC) a x264 (celé zvyšky, Intra 4×4) |
//! | 4a | filter zapnutý **bez účinku** (kontrola príznaku filtra) | vlastný kód |
//! | 4 | odblokovací filter, ktorý obraz naozaj mení | vlastný kód a x264 |
//! | 5 | CABAC | x264 |
//! | 6 | transformácia 8 × 8 | x264 |
//! | 7 | snímky P a B (kompenzácia pohybu, referencie) | x264 |
//!
//! Vlastné toky (`video::h264_pcm`, `video::h264_rebrik`) má KLÍČ v sebe – bežia hneď. Toky x264
//! (`nastroje/rebrik_h264.sh`, FFmpeg a x264 len zapisujú a FFmpeg je rozhodca v CI) sú skúšobné médiá `h264/rebrik_*`
//! – krabička ich má po stiahnutí médií (A18); kým nie sú, stupeň sa ohlási ako vynechaný.
//!
//! **H331 (A, 19. 12. 2026) – stupeň 8 „8 rezov, idc 2“ a obchádzky** (`obchadzka_h264`). Film s pruhmi na 02 má
//! 8 rezov na snímku, všetky s `disable_deblocking_filter_idc` = 2; toky x264 stupňov 3 až 7 boli 18. 12. zlé vo
//! všetkých riadkoch, lebo majú jediný obraz IDR a **prvý obraz po spustení dekodéra** je na SM1 zlý (R249, R255).
//! Rebrík preto pridáva:
//!
//! | stupeň | nástroj | zdroj | čo má vyjsť na SM1 |
//! |---|---|---|---|
//! | 8a | `8rezov_idc0` – 8 rezov, filter aj cez hrany rezov (kontrola) | vlastný | presne |
//! | 8 | `8rezov_idc2` – 8 rezov, filter nie cez hrany rezov | vlastný a x264 (I, P, P; CABAC, 8 × 8) | zlé riadky 12–15 nad hranami rezov (dôkaz chyby) |
//! | 8 | `8rezov_idc2+prepis` – ten istý tok po prepise idc 2 → 0 | vlastný | **presne** (proti B na prepísanom toku) |
//! | 3–8 | `…+rozbeh` – tok x264 s rozbehovou snímkou pred prvým IDR | x264 | **presne** – snímka navyše je rozbehová |
//! | 3, 8 | `…+rozbeh+prepis` – aj prepis idc 1 alebo 2 → 0 | x264 | **presne** (proti B na prepísanom toku) |
//!
//! Čakaný obraz upraveného stupňa dáva B z **upraveného** toku (rozbehová snímka je prvá čakaná snímka). Súhrn:
//! ```text
//! REBRIK_H264_OBCHADZKA rozbeh=<pomaha|nepomaha|nemerane>:<presných>/<stupňov> bez_rozbehu=<presných>/<stupňov> prepis=<presny|nepresny|nemerane>:<presných>/<stupňov> idc2_bez_prepisu=<zlé riadky|presne|-> pamat=<zapisane|bez_zmeny|karta_nejde|-> (H331)
//! REBRIK_H264_SW tok=<meno> snimok=<n> ms=<n> snimok_za_s=<n> (H331: vlastný dekodér B na tejto krabičke, jedno volanie – či by softvér stíhal 1080p25)
//! ```
//! `rozbeh=nepomaha` sa zapíše na kartu (`obchadzka_h264::SLOT`) a prehrávač potom rozbehovú snímku na tejto krabičke
//! neposiela; `pomaha` záznam zmaže (prepíše).
//!
//! Riadky v zázname (časť „video“):
//! ```text
//! REBRIK_H264 stupen=<1|2|3|4a|4|5|6|7|8a|8> nastroj=<meno> zdroj=vlastny|x264 kodek=jadro|vlastny rozmer=<š>x<v> snimok=<vydaných>/<čakaných> presnych=<n> zle_riadky_y=<napr. 12–15|ziadne|vsetky> body_y=<16 počtov> body_c=<8 počtov> rozdiel_max=<n> prva_zla=<poradie|-> chybnych_jadro=<n|?> stav=ok|zle|chyba|vynechane (H323)
//! REBRIK_H264_VYSLEDOK kodek=<…> stupnov=<n> presnych=<n> prvy_zly=<stupeň:nástroj:zdroj|-> zle=<zoznam|-> zaver=<…> (H323)
//! ```
//! `body_y` = odlišné body jasu podľa riadku v makrobloku (riadok obrazu mod 16, súčet za všetky snímky), `body_c`
//! to isté pre farbu (mod 8). `zle_riadky_y` = riadky makrobloku, ktoré nesú aspoň 5 % odlišných bodov.

use crate::video::{self, FilterRebrika, Obraz};
use sklenik_v4l2::{Cakane, Porovnanie};
use std::cell::RefCell;
use std::path::Path;
use std::time::Duration;

/// Parameter jadra: vlastný kodek H.264 (`sklenik_h264.c`) od ďalšieho spustenia dekodéra.
const PREPINAC: &str = "/sys/module/meson_vdec/parameters/sklenik_h264";
/// Parameter jadra: snímky s príznakom chyby mikrokódu v poslednej relácii vlastného kodeku.
const CHYBNYCH: &str = "/sys/module/meson_vdec/parameters/sklenik_h264_chybnych";

/// **Druhý prechod rebríkom s vlastným kodekom v jadre** (`sklenik_h264` = 1; po prechode späť 0). Vypnuté: vlastný
/// kodek na krabičke ešte nikdy nebežal a pred skúškou pri televízore (19. 12.) sa neskúša naslepo – zapne ho
/// relácia A, keď má prvý prechod výsledky.
const AJ_VLASTNY_KODEK: bool = false;

/// Rozmer vlastných stupňov 2 až 4: ako film 1080p (68 radov makroblokov, bez orezania).
const VLASTNY_ROZMER: (usize, usize) = (1920, 1088);
/// Rozmer stupňa 1: prístupová jednotka PCM 1920 × 1088 (3,1 MB) sa nezmestí do buffra toku (2 MiB).
const PCM_ROZMER: (usize, usize) = (1280, 720);
/// Snímok vo vlastnom toku (na SM1 býva prvá dekódovaná snímka iná ako ďalšie – R249).
const VLASTNYCH_SNIMOK: usize = 3;
/// Riadok makrobloku sa ráta medzi zlé, keď nesie aspoň toľko percent odlišných bodov roviny.
const PRAH_RIADKU_PCT: u64 = 5;

/// Odkiaľ je tok stupňa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zdroj {
    Vlastny,
    X264,
}

impl Zdroj {
    fn slovo(self) -> &'static str {
        match self {
            Zdroj::Vlastny => "vlastny",
            Zdroj::X264 => "x264",
        }
    }
}

/// Jeden stupeň rebríka.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stupen {
    /// označenie v zázname (`1` … `7`, `4a` = kontrola)
    pub cislo: &'static str,
    /// nástroj, ktorý stupeň pridáva
    pub nastroj: &'static str,
    pub zdroj: Zdroj,
}

/// Stupne v poradí, v akom bežia: najprv vlastné toky (KLÍČ ich má v sebe), potom toky x264 zo skúšobných médií.
/// H331: nástroj s príponou `+rozbeh` / `+prepis` je ten istý tok po obchádzke (`obchadzka_h264`).
pub const STUPNE: [Stupen; 21] = [
    Stupen { cislo: "1", nastroj: "pcm_bez_filtra", zdroj: Zdroj::Vlastny },
    Stupen { cislo: "2", nastroj: "predikcia_bez_zvyskov", zdroj: Zdroj::Vlastny },
    Stupen { cislo: "3", nastroj: "i_cavlc_bez_filtra", zdroj: Zdroj::Vlastny },
    Stupen { cislo: "4a", nastroj: "i_cavlc_filter_bez_ucinku", zdroj: Zdroj::Vlastny },
    Stupen { cislo: "4", nastroj: "i_cavlc_s_filtrom", zdroj: Zdroj::Vlastny },
    Stupen { cislo: "8a", nastroj: "8rezov_idc0", zdroj: Zdroj::Vlastny },
    Stupen { cislo: "8", nastroj: "8rezov_idc2", zdroj: Zdroj::Vlastny },
    Stupen { cislo: "8", nastroj: "8rezov_idc2+prepis", zdroj: Zdroj::Vlastny },
    Stupen { cislo: "3", nastroj: "i_cavlc_bez_filtra", zdroj: Zdroj::X264 },
    Stupen { cislo: "4", nastroj: "i_cavlc_s_filtrom", zdroj: Zdroj::X264 },
    Stupen { cislo: "5", nastroj: "cabac", zdroj: Zdroj::X264 },
    Stupen { cislo: "6", nastroj: "transformacia_8x8", zdroj: Zdroj::X264 },
    Stupen { cislo: "7", nastroj: "snimky_p_b", zdroj: Zdroj::X264 },
    Stupen { cislo: "8", nastroj: "8rezov_idc2", zdroj: Zdroj::X264 },
    Stupen { cislo: "3", nastroj: "i_cavlc_bez_filtra+rozbeh+prepis", zdroj: Zdroj::X264 },
    Stupen { cislo: "4", nastroj: "i_cavlc_s_filtrom+rozbeh", zdroj: Zdroj::X264 },
    Stupen { cislo: "5", nastroj: "cabac+rozbeh", zdroj: Zdroj::X264 },
    Stupen { cislo: "6", nastroj: "transformacia_8x8+rozbeh", zdroj: Zdroj::X264 },
    Stupen { cislo: "7", nastroj: "snimky_p_b+rozbeh", zdroj: Zdroj::X264 },
    Stupen { cislo: "8", nastroj: "8rezov_idc2+rozbeh", zdroj: Zdroj::X264 },
    Stupen { cislo: "8", nastroj: "8rezov_idc2+rozbeh+prepis", zdroj: Zdroj::X264 },
];

/// Počet rezov stupňa 8 (film s pruhmi na 02: `na_jednotku=8-8`).
pub const REZOV: usize = 8;

impl Stupen {
    /// Nástroj bez prípon obchádzok (`cabac+rozbeh` → `cabac`).
    pub fn zaklad(&self) -> &'static str {
        self.nastroj.split('+').next().unwrap_or(self.nastroj)
    }

    /// H331: pred prvý IDR ide rozbehová snímka (`obchadzka_h264::Obchadzka::rozbeh`).
    pub fn rozbeh(&self) -> bool {
        self.nastroj.contains("+rozbeh")
    }

    /// H331: rezy s idc 1 a 2 sa prepíšu na idc 0 (`obchadzka_h264::Obchadzka::paket`).
    pub fn prepis(&self) -> bool {
        self.nastroj.contains("+prepis")
    }

    /// Meno súboru toku x264 v skúšobných médiách (`h264/<meno>.h264`, `nastroje/rebrik_h264.sh`).
    pub fn subor(&self) -> String {
        format!("rebrik_{}_{}", self.cislo, self.zaklad())
    }
}

/// **H331:** obchádzky stupňa na jeho prístupových jednotkách – prepis idc a rozbehová snímka pred prvou jednotkou
/// (tie isté funkcie ako v prehrávači). Chyba = obchádzka sa neuplatnila (stupeň by nemeral, čo má).
pub fn uprav(s: &Stupen, jednotky: Vec<Vec<u8>>) -> Result<Vec<Vec<u8>>, String> {
    if !s.rozbeh() && !s.prepis() {
        return Ok(jednotky);
    }
    let mut o = crate::obchadzka_h264::Obchadzka::nova(s.rozbeh(), s.prepis());
    let mut von = Vec::with_capacity(jednotky.len() + 1);
    for mut j in jednotky {
        o.paket(&mut j);
        if let Some((rozbeh, _)) = o.rozbeh(&j) {
            von.push(rozbeh);
        }
        von.push(j);
    }
    if s.rozbeh() && o.rozbehov != 1 {
        return Err(format!("rozbehová snímka sa nezostavila ({})", o.riadok().unwrap_or_default()));
    }
    if s.prepis() && (o.prepisanych == 0 || o.prepisanych != o.idc1 + o.idc2) {
        return Err(format!("prepis idc sa neuplatnil ({})", o.riadok().unwrap_or_default()));
    }
    Ok(von)
}

/// Je to tok rebríka (`rebrik_*`)? Všeobecná skúška tokov x264 (A13) ho vynechá – beží tu.
pub fn je_tok_rebrika(meno: &str) -> bool {
    meno.starts_with("rebrik_")
}

/// Vlastný tok stupňa: prístupové jednotky a čakané obrazy z vlastného dekodéra B.
pub fn vlastny_tok(
    s: &Stupen,
    rozmer: (usize, usize),
    snimok: usize,
) -> Result<(Vec<Vec<u8>>, Vec<Obraz>), String> {
    let obrazy: Vec<Obraz> = (0..snimok).map(|n| video::vzor(rozmer.0, rozmer.1, n)).collect();
    let toky = match s.zaklad() {
        "pcm_bez_filtra" => video::h264_pcm(&obrazy),
        "predikcia_bez_zvyskov" => video::h264_rebrik(&obrazy, false, FilterRebrika::Vypnuty),
        "i_cavlc_bez_filtra" => video::h264_rebrik(&obrazy, true, FilterRebrika::Vypnuty),
        "i_cavlc_filter_bez_ucinku" => video::h264_rebrik(&obrazy, true, FilterRebrika::BezUcinku),
        "i_cavlc_s_filtrom" => video::h264_rebrik(&obrazy, true, FilterRebrika::Ucinny),
        // H331: 8 rezov s účinným filtrom – cez hrany rezov (idc 0) a bez nich (idc 2)
        "8rezov_idc0" => video::h264_rebrik_rezy(&obrazy, true, FilterRebrika::Ucinny, REZOV, false),
        "8rezov_idc2" => video::h264_rebrik_rezy(&obrazy, true, FilterRebrika::Ucinny, REZOV, true),
        iny => return Err(format!("stupeň {iny} nemá vlastný tok")),
    };
    let toky = uprav(s, toky)?;
    let cakane = video::h264_sw_obrazy(&toky.concat())?;
    if cakane.len() != snimok {
        return Err(format!("B dekódoval {} snímok z {snimok}", cakane.len()));
    }
    Ok((toky, cakane))
}

/// Odlišné body podľa riadku v makrobloku za všetky snímky jedného stupňa.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Zber {
    /// jas: riadok obrazu mod 16
    pub y: [u64; 16],
    /// farba (Cb + Cr): riadok roviny mod 8
    pub c: [u64; 8],
    pub rozdiel_max: u8,
    /// poradie prvej nepresnej snímky (od 1)
    pub prva_zla: Option<usize>,
}

impl Zber {
    fn rovina(pocty: &mut [u64], najviac: &mut u8, cakane: &[u8], prislo: &[u8], sirka: usize) -> bool {
        let blok = pocty.len();
        let mut zhoda = cakane.len() == prislo.len();
        if sirka == 0 {
            return zhoda;
        }
        for (i, (&a, &b)) in cakane.iter().zip(prislo).enumerate() {
            if a != b {
                pocty[(i / sirka) % blok] += 1;
                *najviac = (*najviac).max(a.abs_diff(b));
                zhoda = false;
            }
        }
        zhoda
    }

    /// Pridá jednu snímku; vráti, či je presná.
    pub fn pridaj(&mut self, poradie: usize, cakany: &Obraz, y: &[u8], cb: &[u8], cr: &[u8]) -> bool {
        let mut presna = Self::rovina(&mut self.y, &mut self.rozdiel_max, &cakany.y, y, cakany.sirka);
        for (c, p) in [(&cakany.cb, cb), (&cakany.cr, cr)] {
            presna &= Self::rovina(&mut self.c, &mut self.rozdiel_max, c, p, cakany.sirka / 2);
        }
        if !presna && self.prva_zla.is_none() {
            self.prva_zla = Some(poradie + 1);
        }
        presna
    }

    /// Riadky makrobloku (jas), ktoré nesú aspoň [`PRAH_RIADKU_PCT`] % odlišných bodov: „12–15“, „vsetky“, „ziadne“.
    pub fn zle_riadky_y(&self) -> String {
        let spolu: u64 = self.y.iter().sum();
        if spolu == 0 {
            return "ziadne".into();
        }
        let zle: Vec<usize> = (0..16).filter(|&r| self.y[r] * 100 >= spolu * PRAH_RIADKU_PCT).collect();
        if zle.len() == 16 {
            return "vsetky".into();
        }
        let mut casti = Vec::new();
        let mut i = 0;
        while i < zle.len() {
            let mut j = i;
            while j + 1 < zle.len() && zle[j + 1] == zle[j] + 1 {
                j += 1;
            }
            casti.push(if i == j { zle[i].to_string() } else { format!("{}–{}", zle[i], zle[j]) });
            i = j + 1;
        }
        casti.join(",")
    }
}

/// Čakané obrazy so zberom odlišných bodov po riadkoch makrobloku.
struct Meranie<'a> {
    cakane: &'a [Obraz],
    zber: RefCell<Zber>,
}

impl Cakane for Meranie<'_> {
    fn rozmer(&self) -> (usize, usize) {
        self.cakane.first().map_or((0, 0), |o| (o.sirka, o.vyska))
    }
    fn pocet(&self) -> usize {
        self.cakane.len()
    }
    fn porovnaj(&self, i: usize, y: &[u8], cb: &[u8], cr: &[u8], _podrobne: bool) -> Porovnanie {
        let Some(c) = self.cakane.get(i) else {
            return Porovnanie { presna: false, najblizsi: (i, 0), chyba: Some("snímka navyše".into()) };
        };
        let pred: u64 = {
            let z = self.zber.borrow();
            z.y.iter().chain(&z.c).sum()
        };
        let presna = self.zber.borrow_mut().pridaj(i, c, y, cb, cr);
        let z = self.zber.borrow();
        let bodov = (z.y.iter().chain(&z.c).sum::<u64>() - pred) as usize;
        Porovnanie { presna, najblizsi: (i, bodov), chyba: None }
    }
}

/// Výsledok jedného stupňa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vysledok {
    pub stupen: Stupen,
    pub rozmer: (usize, usize),
    pub cakanych: usize,
    pub vydanych: usize,
    pub presnych: usize,
    pub zber: Zber,
    /// snímky s príznakom chyby mikrokódu (len vlastný kodek v jadre)
    pub chybnych_jadro: Option<u32>,
    pub stav: Stav,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stav {
    /// všetky snímky bod po bode presné
    Ok,
    /// dekodér vydal snímky, ale nie presné (alebo nie všetky)
    Zle,
    /// skúška sa nedala vykonať (dekodér, tok)
    Chyba(String),
    /// tok nie je (médiá ešte nie sú stiahnuté)
    Vynechane(String),
}

impl Vysledok {
    fn bez_merania(stupen: Stupen, stav: Stav) -> Vysledok {
        Vysledok {
            stupen,
            rozmer: (0, 0),
            cakanych: 0,
            vydanych: 0,
            presnych: 0,
            zber: Zber::default(),
            chybnych_jadro: None,
            stav,
        }
    }

    /// Riadok `REBRIK_H264` (jeden za stupeň).
    pub fn riadok(&self, vlastny_kodek: bool) -> String {
        let pocty = |p: &[u64]| p.iter().map(u64::to_string).collect::<Vec<_>>().join("/");
        let (stav, dovod) = match &self.stav {
            Stav::Ok => ("ok", String::new()),
            Stav::Zle => ("zle", String::new()),
            Stav::Chyba(e) => ("chyba", format!(" dovod={}", e.replace(' ', "_"))),
            Stav::Vynechane(e) => ("vynechane", format!(" dovod={}", e.replace(' ', "_"))),
        };
        format!(
            "REBRIK_H264 stupen={} nastroj={} zdroj={} kodek={} rozmer={}x{} snimok={}/{} presnych={} \
             zle_riadky_y={} body_y={} body_c={} rozdiel_max={} prva_zla={} chybnych_jadro={} stav={stav}{dovod} (H323)",
            self.stupen.cislo,
            self.stupen.nastroj,
            self.stupen.zdroj.slovo(),
            kodek(vlastny_kodek),
            self.rozmer.0,
            self.rozmer.1,
            self.vydanych,
            self.cakanych,
            self.presnych,
            self.zber.zle_riadky_y(),
            pocty(&self.zber.y),
            pocty(&self.zber.c),
            self.zber.rozdiel_max,
            self.zber.prva_zla.map_or("-".into(), |p| p.to_string()),
            self.chybnych_jadro.map_or("?".into(), |n| n.to_string()),
        )
    }
}

fn kodek(vlastny: bool) -> &'static str {
    if vlastny { "vlastny" } else { "jadro" }
}

/// Riadok `REBRIK_H264_VYSLEDOK`: prvý zlý stupeň (nástroj, pri ktorom chyba vzniká) a záver.
pub fn zaver(vysledky: &[Vysledok], vlastny_kodek: bool) -> String {
    let merane: Vec<&Vysledok> = vysledky.iter().filter(|v| matches!(v.stav, Stav::Ok | Stav::Zle)).collect();
    let meno = |v: &Vysledok| format!("{}:{}:{}", v.stupen.cislo, v.stupen.nastroj, v.stupen.zdroj.slovo());
    let zle: Vec<&&Vysledok> = merane.iter().filter(|v| v.stav == Stav::Zle).collect();
    let ok = |n: &str, z: Zdroj| {
        merane.iter().any(|v| v.stupen.nastroj == n && v.stupen.zdroj == z && v.stav == Stav::Ok)
    };
    let zly = |n: &str, z: Zdroj| zle.iter().any(|v| v.stupen.nastroj == n && v.stupen.zdroj == z);
    // prvý zlý stupeň okrem stupňa 1 (známa chyba – kontrola)
    let prvy = zle.iter().find(|v| v.stupen.cislo != "1");
    let zaver = if merane.is_empty() {
        "nemerane"
    } else if zle.is_empty() {
        "vsetko_presne"
    } else if prvy.is_none() {
        // zlý len stupeň 1: známa chyba PCM bez filtra, ostatné nástroje sú presné
        "len_pcm_bez_filtra"
    } else if zly("i_cavlc_s_filtrom", Zdroj::Vlastny)
        && ok("i_cavlc_filter_bez_ucinku", Zdroj::Vlastny)
        && ok("i_cavlc_bez_filtra", Zdroj::Vlastny)
    {
        "chyba_v_odblokovani"
    } else if zly("predikcia_bez_zvyskov", Zdroj::Vlastny)
        && zly("i_cavlc_bez_filtra", Zdroj::Vlastny)
        && ok("i_cavlc_filter_bez_ucinku", Zdroj::Vlastny)
    {
        // bez filtra zle, s príznakom filtra presne – chyba vypnutého filtra (R242) platí aj mimo PCM
        "chyba_vypnuteho_filtra"
    } else {
        "pozri_prvy_zly_stupen"
    };
    format!(
        "REBRIK_H264_VYSLEDOK kodek={} stupnov={} presnych={} prvy_zly={} zle={} zaver={zaver} (H323)",
        kodek(vlastny_kodek),
        merane.len(),
        merane.len() - zle.len(),
        prvy.map_or("-".into(), |v| meno(v)),
        if zle.is_empty() { "-".into() } else { zle.iter().map(|v| meno(v)).collect::<Vec<_>>().join(",") },
    )
}

fn citaj_cislo(cesta: &str) -> Option<u32> {
    std::fs::read_to_string(cesta).ok()?.trim().parse().ok()
}

/// Jeden stupeň na hardvéri: jednotky do dekodéra, snímky bod po bode proti `cakane`.
fn zmeraj(
    dekoder: &str,
    stupen: Stupen,
    jednotky: &[Vec<u8>],
    cakane: &[Obraz],
    vlastny_kodek: bool,
) -> Vysledok {
    let rozmer = cakane.first().map_or((0, 0), |o| (o.sirka, o.vyska));
    let m = Meranie { cakane, zber: RefCell::new(Zber::default()) };
    let r = crate::v4l2::skus_s(dekoder, crate::v4l2::H264, jednotky, &m, Duration::from_secs(20), true);
    let zber = m.zber.into_inner();
    let chybnych_jadro = vlastny_kodek.then(|| citaj_cislo(CHYBNYCH)).flatten();
    match r {
        Ok(v) => Vysledok {
            stupen,
            rozmer,
            cakanych: cakane.len(),
            vydanych: v.snimok,
            presnych: v.presnych,
            zber,
            chybnych_jadro,
            stav: if v.presnych == cakane.len() && v.snimok == cakane.len() { Stav::Ok } else { Stav::Zle },
        },
        Err(e) => Vysledok {
            stupen,
            rozmer,
            cakanych: cakane.len(),
            vydanych: 0,
            presnych: 0,
            zber,
            chybnych_jadro,
            stav: Stav::Chyba(e.to_string()),
        },
    }
}

/// Prístupové jednotky stupňa, čakané obrazy z B a čas, za ktorý B pôvodný tok dekódoval.
type TokStupna = (Vec<Vec<u8>>, Vec<Obraz>, Duration);

/// Tok x264 stupňa zo skúšobných médií: jednotky a čakané obrazy z B (overené proti odtlačkom FFmpeg) a čas, za
/// ktorý B tok dekódoval. H331: stupeň s obchádzkou – jednotky po úprave a čakané obrazy z B na upravenom toku
/// (rozbehová snímka je prvá).
fn tok_x264(priecinok: Option<&Path>, s: &Stupen) -> Result<TokStupna, Stav> {
    let Some(p) = priecinok else { return Err(Stav::Vynechane(crate::media::NESTIAHNUTE.into())) };
    let tok = p.join(format!("{}.h264", s.subor()));
    let Ok(data) = std::fs::read(&tok) else { return Err(Stav::Vynechane(crate::media::NESTIAHNUTE.into())) };
    let od = std::time::Instant::now();
    let cakane = video::h264_sw_obrazy(&data).map_err(Stav::Chyba)?;
    let trvanie = od.elapsed();
    // rozhodca: odtlačky snímok od FFmpeg z CI – B musí sedieť, inak čakaný obraz neplatí
    if let Some(odt) = std::fs::read_to_string(tok.with_extension("odtlacky"))
        .ok()
        .and_then(|t| video::OdtlackyToku::z_textu(&t))
    {
        let sedi = odt.snimky.len() == cakane.len()
            && cakane.iter().enumerate().all(|(i, o)| odt.porovnaj_snimku(i, &o.y, &o.cb, &o.cr, false).0);
        if !sedi {
            return Err(Stav::Chyba("B sa nezhoduje s odtlačkami FFmpeg".into()));
        }
    }
    if cakane.is_empty() {
        return Err(Stav::Chyba("tok bez snímok".into()));
    }
    let jednotky = video::jednotky_h264(&data);
    if !s.rozbeh() && !s.prepis() {
        return Ok((jednotky, cakane, trvanie));
    }
    let povodnych = cakane.len();
    let jednotky = uprav(s, jednotky).map_err(Stav::Chyba)?;
    let cakane = video::h264_sw_obrazy(&jednotky.concat()).map_err(Stav::Chyba)?;
    if cakane.len() != povodnych + usize::from(s.rozbeh()) {
        return Err(Stav::Chyba(format!("B dekódoval z upraveného toku {} snímok", cakane.len())));
    }
    Ok((jednotky, cakane, trvanie))
}

/// **H331 – súhrn obchádzok** z výsledkov rebríka (riadok `REBRIK_H264_OBCHADZKA` bez poľa `pamat`) a či sa má
/// rozbehová snímka na tejto krabičke posielať (`None` = nemerané – záznam na karte sa nemení).
pub fn suhrn_obchadzok(vysledky: &[Vysledok]) -> (String, Option<bool>) {
    let merane = |f: &dyn Fn(&Stupen) -> bool| -> (usize, usize) {
        let v: Vec<&Vysledok> =
            vysledky.iter().filter(|v| matches!(v.stav, Stav::Ok | Stav::Zle) && f(&v.stupen)).collect();
        (v.iter().filter(|v| v.stav == Stav::Ok).count(), v.len())
    };
    // rozbeh sám (bez prepisu, s filtrom cez všetky hrany): stupne 4 až 7 z x264
    let ciste = |s: &Stupen| s.zdroj == Zdroj::X264 && !s.prepis() && !s.zaklad().contains("idc2");
    let s_rozbehom = merane(&|s| ciste(s) && s.rozbeh());
    let bez = merane(&|s| ciste(s) && !s.rozbeh() && s.zaklad() != "i_cavlc_bez_filtra");
    let prepis = merane(&|s| s.prepis());
    let pomaha = (s_rozbehom.1 > 0).then_some(s_rozbehom.0 == s_rozbehom.1);
    let idc2 = vysledky
        .iter()
        .find(|v| v.stupen.nastroj == "8rezov_idc2" && v.stupen.zdroj == Zdroj::Vlastny)
        .filter(|v| matches!(v.stav, Stav::Ok | Stav::Zle))
        .map_or("-".into(), |v| if v.stav == Stav::Ok { "presne".into() } else { v.zber.zle_riadky_y() });
    let riadok = format!(
        "REBRIK_H264_OBCHADZKA rozbeh={}:{}/{} bez_rozbehu={}/{} prepis={}:{}/{} idc2_bez_prepisu={idc2}",
        match pomaha {
            Some(true) => "pomaha",
            Some(false) => "nepomaha",
            None => "nemerane",
        },
        s_rozbehom.0,
        s_rozbehom.1,
        bez.0,
        bez.1,
        match prepis {
            (_, 0) => "nemerane",
            (a, b) if a == b => "presny",
            _ => "nepresny",
        },
        prepis.0,
        prepis.1,
    );
    (riadok, pomaha)
}

/// **Rebrík na hardvérovom dekodéri** `dekoder` (cesta zariadenia V4L2). `priecinok_x264` – skúšobné médiá `h264`
/// (toky `rebrik_*`), ak sú. Riadky idú cez `pridaj`; `prerusena` = kláves počas merania (zvyšok sa vynechá).
pub fn spusti(
    dekoder: &str,
    priecinok_x264: Option<&Path>,
    pridaj: &dyn Fn(String),
    prerusena: &dyn Fn() -> bool,
) {
    let prepinac_je = Path::new(PREPINAC).exists();
    let kodeky: &[bool] = if AJ_VLASTNY_KODEK && prepinac_je { &[false, true] } else { &[false] };
    pridaj(format!(
        "REBRIK_H264 start stupnov={} kodeky={} prepinac_sklenik_h264={} (H323: každý stupeň pridá jeden nástroj; \
         hardvér bod po bode proti vlastnému dekodéru B)",
        STUPNE.len(),
        kodeky.iter().map(|&k| kodek(k)).collect::<Vec<_>>().join(","),
        if prepinac_je { "je" } else { "nie_je" },
    ));
    for &vlastny_kodek in kodeky {
        if vlastny_kodek && std::fs::write(PREPINAC, "1").is_err() {
            pridaj("REBRIK_H264 kodek=vlastny stav=chyba dovod=prepínač_sa_nedal_zapísať (H323)".into());
            continue;
        }
        let mut vysledky = Vec::new();
        for s in STUPNE {
            if prerusena() {
                break;
            }
            let tok = match s.zdroj {
                Zdroj::Vlastny => {
                    let rozmer = if s.cislo == "1" { PCM_ROZMER } else { VLASTNY_ROZMER };
                    vlastny_tok(&s, rozmer, VLASTNYCH_SNIMOK).map_err(Stav::Chyba)
                }
                Zdroj::X264 => tok_x264(priecinok_x264, &s).map(|(jednotky, cakane, trvanie)| {
                    // H331: rýchlosť vlastného dekodéra B na tejto krabičke (tok s 8 rezmi ako film s pruhmi)
                    if s.nastroj == "8rezov_idc2" {
                        let ms = trvanie.as_millis().max(1);
                        pridaj(format!(
                            "REBRIK_H264_SW tok={} snimok={} ms={ms} snimok_za_s={:.1} (H331: vlastný dekodér B na \
                             tejto krabičke, jedno volanie – či by softvér stíhal 1080p25)",
                            s.subor(),
                            cakane.len(),
                            cakane.len() as f64 * 1000.0 / ms as f64
                        ));
                    }
                    (jednotky, cakane)
                }),
            };
            let v = match tok {
                Ok((jednotky, cakane)) => zmeraj(dekoder, s, &jednotky, &cakane, vlastny_kodek),
                Err(stav) => Vysledok::bez_merania(s, stav),
            };
            pridaj(v.riadok(vlastny_kodek));
            vysledky.push(v);
        }
        if vlastny_kodek {
            // späť na kodek hlavného jadra – platí od ďalšieho spustenia dekodéra
            let _ = std::fs::write(PREPINAC, "0");
        }
        pridaj(zaver(&vysledky, vlastny_kodek));
        // H331: obchádzky – pomáha rozbehová snímka, je prepis idc presný? Výsledok rozbehu na kartu (len kodek
        // hlavného jadra – ten prehrávač používa): „nepomaha“ ju v prehrávači na tejto krabičke vypne
        let (riadok, pomaha) = suhrn_obchadzok(&vysledky);
        let pamat = match pomaha.filter(|_| !vlastny_kodek) {
            None => "-",
            Some(p) => {
                match crate::pocasie_domova::karta().map(|k| crate::obchadzka_h264::zapis_vysledok(&k, p)) {
                    Some(Ok(true)) => "zapisane",
                    Some(Ok(false)) => "bez_zmeny",
                    _ => "karta_nejde",
                }
            }
        };
        pridaj(format!("{riadok} pamat={pamat} (H331)"));
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn stupen(nastroj: &str, zdroj: Zdroj) -> Stupen {
        *STUPNE.iter().find(|s| s.nastroj == nastroj && s.zdroj == zdroj).unwrap()
    }

    /// Vlastné stupne 2 až 4: B ich dekóduje, predikcia obraz naozaj tvorí, zvyšky ho menia, filter bez účinku
    /// nemení nič a účinný filter mení len body pri hranách makroblokov.
    #[test]
    fn h323_vlastne_stupne_rebrika() {
        let rozmer = (160, 96);
        let tok = |n: &str| vlastny_tok(&stupen(n, Zdroj::Vlastny), rozmer, 3).unwrap();
        let (_, pcm) = tok("pcm_bez_filtra");
        let vzory: Vec<Obraz> = (0..3).map(|n| video::vzor(rozmer.0, rozmer.1, n)).collect();
        assert_eq!(pcm, vzory, "stupeň 1: PCM je presne vzor");
        let (j2, bez) = tok("predikcia_bez_zvyskov");
        let (_, zvysky) = tok("i_cavlc_bez_filtra");
        let (_, naprazdno) = tok("i_cavlc_filter_bez_ucinku");
        let (_, filter) = tok("i_cavlc_s_filtrom");
        assert_eq!(j2.len(), 3, "jedna prístupová jednotka na snímku");
        for (i, o) in bez.iter().enumerate() {
            // ľavý stĺpec a horný rad makroblokov sú PCM – presne vzor
            assert_eq!(o.y[..16 * rozmer.0], vzory[i].y[..16 * rozmer.0]);
            // vnútro je predikcia, nie vzor ani jedna hodnota
            let vnutro: Vec<u8> =
                (16..rozmer.1).flat_map(|r| o.y[r * rozmer.0 + 16..(r + 1) * rozmer.0].to_vec()).collect();
            assert!(vnutro.iter().any(|&b| b != vnutro[0]), "predikcia nesie obsah zo zdrojových blokov PCM");
            assert_ne!(o.y, vzory[i].y);
        }
        assert_ne!(bez, zvysky, "koeficienty DC menia obraz");
        assert_eq!(zvysky, naprazdno, "filter s posunmi −12 nezmení ani bod");
        assert_ne!(zvysky, filter, "účinný filter obraz mení");
        // filter mení len 3 body na každej strane hrany (norma 8.7.2: p0–p2, q0–q2) – stred bloku 4 × 4 nie vždy,
        // ale bloky PCM (QP 0) ostávajú bez zmeny
        let mut z = Zber::default();
        for i in 0..3 {
            assert!(!z.pridaj(i, &zvysky[i], &filter[i].y, &filter[i].cb, &filter[i].cr));
            assert_eq!(filter[i].y[..16 * rozmer.0], zvysky[i].y[..16 * rozmer.0], "rad PCM bez zmeny");
        }
        let spolu: u64 = z.y.iter().sum();
        assert!(spolu * 50 > (3 * rozmer.0 * rozmer.1) as u64, "filter mení aspoň 2 % bodov jasu ({spolu})");
        assert_eq!(z.prva_zla, Some(1));
    }

    /// Zber po riadkoch makrobloku: chyba v spodných 4 riadkoch každého radu (R242) dá „12–15“.
    #[test]
    fn h323_zber_riadkov_makrobloku() {
        let o = video::vzor(64, 48, 0);
        let mut z = Zber::default();
        assert!(z.pridaj(0, &o, &o.y, &o.cb, &o.cr));
        assert_eq!((z.zle_riadky_y().as_str(), z.prva_zla), ("ziadne", None));
        let mut y = o.y.clone();
        for r in (0..48).filter(|r| r % 16 >= 12) {
            for b in &mut y[r * 64..(r + 1) * 64] {
                *b ^= 0x10;
            }
        }
        let mut cb = o.cb.clone();
        cb[7 * 32] ^= 1;
        assert!(!z.pridaj(1, &o, &y, &cb, &o.cr));
        assert_eq!(z.zle_riadky_y(), "12–15");
        assert_eq!(z.y[12..], [192, 192, 192, 192]);
        assert_eq!(z.y[..12], [0; 12]);
        assert_eq!(z.c, [0, 0, 0, 0, 0, 0, 0, 1]);
        assert_eq!((z.rozdiel_max, z.prva_zla), (16, Some(2)));
        // celá snímka iná → „vsetky“; kratšia rovina nie je presná
        let mut z = Zber::default();
        let ine: Vec<u8> = o.y.iter().map(|b| b ^ 0x80).collect();
        assert!(!z.pridaj(0, &o, &ine, &o.cb, &o.cr));
        assert_eq!(z.zle_riadky_y(), "vsetky");
        assert!(!Zber::default().pridaj(0, &o, &o.y[..100], &o.cb, &o.cr));
    }

    /// CI (rozhodca FFmpeg): `SKLENIK_VIDEO=… cargo test -p sklenik-klic -- --ignored h323_zapis_rebrik` zapíše
    /// vlastné stupne rebríka (`rebrik_<stupeň>.h264`) a čakané obrazy z B (`rebrik_<stupeň>.yuv`) – FFmpeg ich
    /// musí dekódovať bit po bite rovnako. Plný rozmer ako na krabičke.
    #[test]
    #[ignore]
    fn h323_zapis_rebrik() {
        let dir =
            std::env::var("SKLENIK_VIDEO").unwrap_or_else(|_| std::env::temp_dir().display().to_string());
        for s in STUPNE.iter().filter(|s| s.zdroj == Zdroj::Vlastny) {
            let rozmer = if s.cislo == "1" { PCM_ROZMER } else { VLASTNY_ROZMER };
            let (toky, cakane) = vlastny_tok(s, rozmer, VLASTNYCH_SNIMOK).unwrap();
            assert!(
                toky.iter().all(|t| t.len() < 2 << 20),
                "prístupová jednotka sa zmestí do buffra toku 2 MiB"
            );
            // H331: stupeň s prepisom má vlastný súbor (`rebrik_8p`) – FFmpeg tak potvrdí aj prepísaný tok
            let meno = format!("{}{}", s.cislo, if s.prepis() { "p" } else { "" });
            std::fs::write(format!("{dir}/rebrik_{meno}.h264"), toky.concat()).unwrap();
            let mut yuv = Vec::new();
            for o in &cakane {
                yuv.extend_from_slice(&o.y);
                yuv.extend_from_slice(&o.cb);
                yuv.extend_from_slice(&o.cr);
            }
            std::fs::write(format!("{dir}/rebrik_{meno}.yuv"), yuv).unwrap();
            println!(
                "H323_REBRIK stupen={meno} nastroj={} zdroj=vlastny rozmer={}x{} snimok={} bajtov={}",
                s.nastroj,
                rozmer.0,
                rozmer.1,
                cakane.len(),
                toky.iter().map(Vec::len).sum::<usize>()
            );
        }
    }

    /// CI: toky x264 rebríka (`nastroje/rebrik_h264.sh`, priečinok v `SKLENIK_H264_TOKY`) – B ich dekóduje presne
    /// podľa odtlačkov FFmpeg, počty snímok a nástroje v hlavičkách sedia so stupňom.
    #[test]
    #[ignore]
    fn h323_rebrik_x264() {
        let Ok(dir) = std::env::var("SKLENIK_H264_TOKY") else {
            println!("H323_REBRIK vynechané – SKLENIK_H264_TOKY nie je");
            return;
        };
        for s in STUPNE.iter().filter(|s| s.zdroj == Zdroj::X264) {
            let cesta = Path::new(&dir).join(format!("{}.h264", s.subor()));
            assert!(cesta.with_extension("odtlacky").exists(), "{} bez odtlačkov", s.subor());
            let (jednotky, cakane, _) = match tok_x264(Some(Path::new(&dir)), s) {
                Ok(t) => t,
                Err(e) => panic!("{}: {e:?}", s.subor()),
            };
            let snimok = if matches!(s.zaklad(), "snimky_p_b" | "8rezov_idc2") { 3 } else { 1 };
            let caka = snimok + usize::from(s.rozbeh());
            assert_eq!((jednotky.len(), cakane.len()), (caka, caka), "{}", s.nastroj);
            assert_eq!((cakane[0].sirka, cakane[0].vyska), (1920, 1080));
            // nástroje stupňa podľa hlavičiek (rozbor toku H310)
            let mut r = crate::rozbor_toku::RozborToku::novy(true, None, None, 50.0);
            for (i, j) in jednotky.iter().enumerate() {
                r.pridaj(j, Some(i as i64 * 40_000_000));
            }
            let riadky = r.riadky().join(" ");
            // H331: stupeň 8 má 8 rezov na snímku, všetky s idc 2 (ako film s pruhmi); po prepise žiadny
            if s.nastroj == "8rezov_idc2" {
                assert!(
                    riadky.contains("na_jednotku=8-8") && riadky.contains("odblokovanie=0:0/1:0/2:24"),
                    "{riadky}"
                );
                assert!(riadky.contains("entropia=cabac"), "{riadky}");
            }
            if s.prepis() {
                assert!(riadky.contains("/1:0/2:0"), "po prepise len idc 0: {riadky}");
            }
            // H331: upravený tok (rozbehová snímka, prepis idc) a čakaný obraz z B do `SKLENIK_VIDEO` – FFmpeg ako
            // rozhodca ho v CI musí dekódovať bit po bite rovnako (rozbehová snímka je prvá, čierna)
            if (s.rozbeh() || s.prepis())
                && let Ok(von) = std::env::var("SKLENIK_VIDEO")
            {
                let meno = format!("{von}/x264_{}_{}", s.cislo, s.nastroj.replace('+', "_"));
                std::fs::write(format!("{meno}.h264"), jednotky.concat()).unwrap();
                let mut yuv = Vec::new();
                for o in &cakane {
                    yuv.extend_from_slice(&o.y);
                    yuv.extend_from_slice(&o.cb);
                    yuv.extend_from_slice(&o.cr);
                }
                std::fs::write(format!("{meno}.yuv"), yuv).unwrap();
            }
            if s.rozbeh() {
                assert!(cakane[0].y.iter().all(|&b| b == 16), "rozbehová snímka je čierna");
            }
            println!(
                "H323_REBRIK stupen={} nastroj={} zdroj=x264 snimok={caka} {riadky}",
                s.cislo, s.nastroj
            );
        }
    }

    /// **H331 – stupeň 8 (8 rezov) z vlastného kódu:** B dekóduje tok s idc 0 aj idc 2, líšia sa len pri hranách
    /// rezov; stupeň s prepisom dá bit po bite obraz toku s idc 0 (hardvér ho má dekódovať presne).
    #[test]
    fn h331_stupne_8_rezov() {
        let rozmer = (320, 256);
        let tok = |n: &str| vlastny_tok(&stupen(n, Zdroj::Vlastny), rozmer, 3).unwrap();
        let (j0, idc0) = tok("8rezov_idc0");
        let (j2, idc2) = tok("8rezov_idc2");
        let (jp, prepis) = tok("8rezov_idc2+prepis");
        assert!(idc0 != idc2, "filter cez hranu rezu obraz mení");
        assert!(jp != j0 && jp.len() == j0.len() && prepis == idc0, "prepis idc 2 → 0 = obraz toku s idc 0");
        let mut r = crate::rozbor_toku::RozborToku::novy(true, None, None, 50.0);
        for (i, j) in j2.iter().enumerate() {
            r.pridaj(j, Some(i as i64 * 40_000_000));
        }
        let riadky = r.riadky().join(" ");
        assert!(
            riadky.contains("na_jednotku=8-8") && riadky.contains("odblokovanie=0:0/1:0/2:24"),
            "{riadky}"
        );
        // proti jednému rezu: iný obraz (predikcia cez hranu rezu nejde), ale rad a stĺpec PCM rovnaké
        let (_, jeden) = tok("i_cavlc_s_filtrom");
        assert!(jeden != idc0);
        assert!(jeden[0].y[..16 * rozmer.0] == idc0[0].y[..16 * rozmer.0]);
        // mená a úpravy stupňov
        let s = stupen("8rezov_idc2+rozbeh+prepis", Zdroj::X264);
        assert_eq!(
            (s.subor().as_str(), s.zaklad(), s.rozbeh(), s.prepis()),
            ("rebrik_8_8rezov_idc2", "8rezov_idc2", true, true)
        );
        let s = stupen("cabac", Zdroj::X264);
        assert!(!s.rozbeh() && !s.prepis());
        assert!(uprav(&stupen("cabac+rozbeh", Zdroj::X264), vec![vec![0, 0, 0, 1, 0x41, 0x9A]]).is_err());
    }

    /// **H331 – súhrn obchádzok:** rozbehová snímka pomáha (stupne s ňou presné, bez nej zlé), nepomáha, nemerané;
    /// prepis presný a nepresný.
    #[test]
    fn h331_suhrn_obchadzok() {
        use Zdroj::{Vlastny, X264};
        let ciste = ["i_cavlc_s_filtrom", "cabac", "transformacia_8x8", "snimky_p_b"];
        let mut v: Vec<Vysledok> = ciste.iter().map(|n| vysledok(n, X264, Stav::Zle)).collect();
        v.push(vysledok("i_cavlc_bez_filtra", X264, Stav::Zle));
        v.push(vysledok("8rezov_idc2", Vlastny, Stav::Zle));
        v.push(vysledok("8rezov_idc2", X264, Stav::Zle));
        assert_eq!(
            suhrn_obchadzok(&v),
            (
                "REBRIK_H264_OBCHADZKA rozbeh=nemerane:0/0 bez_rozbehu=0/4 prepis=nemerane:0/0 \
                 idc2_bez_prepisu=12–15"
                    .to_string(),
                None
            )
        );
        let mut pomaha = v.clone();
        for n in ["i_cavlc_s_filtrom+rozbeh", "cabac+rozbeh", "transformacia_8x8+rozbeh", "snimky_p_b+rozbeh"]
        {
            pomaha.push(vysledok(n, X264, Stav::Ok));
        }
        pomaha.push(vysledok("8rezov_idc2+rozbeh", X264, Stav::Zle));
        pomaha.push(vysledok("8rezov_idc2+prepis", Vlastny, Stav::Ok));
        pomaha.push(vysledok("8rezov_idc2+rozbeh+prepis", X264, Stav::Ok));
        pomaha.push(vysledok("i_cavlc_bez_filtra+rozbeh+prepis", X264, Stav::Ok));
        assert_eq!(
            suhrn_obchadzok(&pomaha),
            (
                "REBRIK_H264_OBCHADZKA rozbeh=pomaha:4/4 bez_rozbehu=0/4 prepis=presny:3/3 idc2_bez_prepisu=12–15"
                    .to_string(),
                Some(true)
            )
        );
        let mut nie = v.clone();
        nie.push(vysledok("cabac+rozbeh", X264, Stav::Zle));
        nie.push(vysledok("snimky_p_b+rozbeh", X264, Stav::Ok));
        nie.push(vysledok("8rezov_idc2+prepis", Vlastny, Stav::Zle));
        let (riadok, p) = suhrn_obchadzok(&nie);
        assert_eq!(p, Some(false));
        assert!(
            riadok.contains("rozbeh=nepomaha:1/2 ") && riadok.contains("prepis=nepresny:0/1 "),
            "{riadok}"
        );
        // vynechané stupne (médiá nestiahnuté) sa nerátajú
        let vyn = [vysledok("cabac+rozbeh", X264, Stav::Vynechane(crate::media::NESTIAHNUTE.into()))];
        assert_eq!(suhrn_obchadzok(&vyn).1, None);
    }

    fn vysledok(nastroj: &str, zdroj: Zdroj, stav: Stav) -> Vysledok {
        let mut v = Vysledok::bez_merania(stupen(nastroj, zdroj), stav.clone());
        if matches!(stav, Stav::Ok | Stav::Zle) {
            (v.rozmer, v.cakanych, v.vydanych) = ((1920, 1088), 3, 3);
            v.presnych = if stav == Stav::Ok { 3 } else { 0 };
        }
        if stav == Stav::Zle {
            v.zber.y[12..].copy_from_slice(&[10, 20, 30, 40]);
            v.zber.rozdiel_max = 7;
            v.zber.prva_zla = Some(1);
        }
        v
    }

    /// Riadky záznamu a závery: chyba až pri účinnom filtri, chyba vypnutého filtra, len PCM, všetko presne.
    #[test]
    fn h323_riadky_a_zaver_rebrika() {
        use Zdroj::{Vlastny, X264};
        let v = vysledok("i_cavlc_s_filtrom", Vlastny, Stav::Zle);
        assert_eq!(
            v.riadok(false),
            "REBRIK_H264 stupen=4 nastroj=i_cavlc_s_filtrom zdroj=vlastny kodek=jadro rozmer=1920x1088 snimok=3/3 \
             presnych=0 zle_riadky_y=12–15 body_y=0/0/0/0/0/0/0/0/0/0/0/0/10/20/30/40 body_c=0/0/0/0/0/0/0/0 \
             rozdiel_max=7 prva_zla=1 chybnych_jadro=? stav=zle (H323)"
        );
        let vynechany = vysledok("cabac", X264, Stav::Vynechane(crate::media::NESTIAHNUTE.into()));
        assert!(vynechany.riadok(true).ends_with(
            "kodek=vlastny rozmer=0x0 snimok=0/0 presnych=0 zle_riadky_y=ziadne body_y=0/0/0/0/0/0/0/0/0/0/0/0/0/0/0/0 \
             body_c=0/0/0/0/0/0/0/0 rozdiel_max=0 prva_zla=- chybnych_jadro=? stav=vynechane \
             dovod=médiá_ešte_nie_sú_stiahnuté_(A18) (H323)"
        ));
        // hypotéza H1: bez filtra a s filtrom bez účinku presne, s účinným filtrom zle
        let h1 = [
            vysledok("pcm_bez_filtra", Vlastny, Stav::Zle),
            vysledok("predikcia_bez_zvyskov", Vlastny, Stav::Ok),
            vysledok("i_cavlc_bez_filtra", Vlastny, Stav::Ok),
            vysledok("i_cavlc_filter_bez_ucinku", Vlastny, Stav::Ok),
            v.clone(),
            vynechany.clone(),
        ];
        assert_eq!(
            zaver(&h1, false),
            "REBRIK_H264_VYSLEDOK kodek=jadro stupnov=5 presnych=3 prvy_zly=4:i_cavlc_s_filtrom:vlastny \
             zle=1:pcm_bez_filtra:vlastny,4:i_cavlc_s_filtrom:vlastny zaver=chyba_v_odblokovani (H323)"
        );
        // vypnutý filter kazí aj makrobloky mimo PCM; s príznakom filtra presne
        let vyp = [
            vysledok("pcm_bez_filtra", Vlastny, Stav::Zle),
            vysledok("predikcia_bez_zvyskov", Vlastny, Stav::Zle),
            vysledok("i_cavlc_bez_filtra", Vlastny, Stav::Zle),
            vysledok("i_cavlc_filter_bez_ucinku", Vlastny, Stav::Ok),
            vysledok("i_cavlc_s_filtrom", Vlastny, Stav::Ok),
        ];
        assert!(zaver(&vyp, false).ends_with("prvy_zly=2:predikcia_bez_zvyskov:vlastny zle=1:pcm_bez_filtra:vlastny,2:predikcia_bez_zvyskov:vlastny,3:i_cavlc_bez_filtra:vlastny zaver=chyba_vypnuteho_filtra (H323)"));
        let len_pcm = [
            vysledok("pcm_bez_filtra", Vlastny, Stav::Zle),
            vysledok("predikcia_bez_zvyskov", Vlastny, Stav::Ok),
            vysledok("cabac", X264, Stav::Ok),
        ];
        assert!(
            zaver(&len_pcm, false).ends_with(
                "presnych=2 prvy_zly=- zle=1:pcm_bez_filtra:vlastny zaver=len_pcm_bez_filtra (H323)"
            )
        );
        let cabac = [
            vysledok("i_cavlc_s_filtrom", Vlastny, Stav::Ok),
            vysledok("i_cavlc_s_filtrom", X264, Stav::Ok),
            vysledok("cabac", X264, Stav::Zle),
            vysledok("snimky_p_b", X264, Stav::Zle),
        ];
        assert!(zaver(&cabac, true).ends_with("kodek=vlastny stupnov=4 presnych=2 prvy_zly=5:cabac:x264 zle=5:cabac:x264,7:snimky_p_b:x264 zaver=pozri_prvy_zly_stupen (H323)"));
        assert!(zaver(&[vysledok("cabac", X264, Stav::Ok)], false).ends_with("zaver=vsetko_presne (H323)"));
        assert!(
            zaver(&[vynechany], false)
                .ends_with("stupnov=0 presnych=0 prvy_zly=- zle=- zaver=nemerane (H323)")
        );
        // mená súborov médií a vynechanie zo všeobecnej skúšky x264
        assert_eq!(stupen("snimky_p_b", X264).subor(), "rebrik_7_snimky_p_b");
        assert!(je_tok_rebrika("rebrik_5_cabac") && !je_tok_rebrika("x264_1920x1080"));
    }
}
