//! **Pomocník na krabičke** (fronta C bod 3; posudok Fable 25. 12.: „chýba Pomocník na krabičke – návod H415 je len
//! ako dokument“). Krátky návod priamo na televízore: vľavo témy, vpravo text vybranej témy (posúva sa šípkami).
//!
//! Obsah je skrátený návod pre domácnosť (`docs/navod-pouzivatel-cs.md`, H415) v troch jazykoch – len to, čo
//! človek pri televízore potrebuje: tlačidlá, Živá TV, filmy, prehrávanie, hľadanie, vypnutie a čo robiť, keď niečo
//! nejde. Nič sa nesťahuje ani neukladá; kreslí sa len po klávese.
//!
//! Klávesy: v zozname tém ▲ ▼ téma, ▶ alebo OK do textu, Späť zavrieť; v texte ▲ ▼ posun, ◀ alebo Späť späť na
//! témy; Domov zavrie vždy.

use crate::kreslenie::Vzhlad;
use crate::napoveda::{self, Tlacidlo};
use crate::navigacia::Obdlznik;
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{R_VELKE, StupnicaTv};
use orchidea_vzhlad::prvky_tv;

/// Výška plochy obrazovky TV v bodoch návrhu.
const H: f32 = 1080.0;

/// Témy v poradí (kľúč katalógu bez `pomocnik.` a prípony).
pub const TEMY: [&str; 10] = [
    "ovladac",
    "ziva_tv",
    "filmy",
    "prehravanie",
    "hladanie",
    "vypnutie",
    "obraz",
    "zvuk",
    "nespusti",
    "pomoc",
];

/// Texty Pomocníka (cs/sk/en): `pomocnik.<téma>.nadpis` a `pomocnik.<téma>.text` (odseky oddelené `\n`).
pub const KATALOG: &[(&str, &str, &str, &str)] = &[
    ("pomocnik.nadpis", "Pomocník", "Pomocník", "Help"),
    ("pomocnik.ovladac.nadpis", "Tlačítka ovladače", "Tlačidlá ovládača", "Remote buttons"),
    (
        "pomocnik.ovladac.text",
        "Šipky – pohyb po obrazovce.\nOK – otevřít, potvrdit, přehrát.\nZpět – o krok zpět.\nDomů (domeček) – kdykoli zpět na Domov.\nNabídka (tři čárky) – přidat do Oblíbených nebo odebrat.\nNapájení – vypnutí krabičky.\nNa obrazovkách je řádek nápovědy – ukazuje, co tlačítka právě dělají.",
        "Šípky – pohyb po obrazovke.\nOK – otvoriť, potvrdiť, prehrať.\nSpäť – o krok späť.\nDomov (domček) – kedykoľvek späť na Domov.\nPonuka (tri čiarky) – pridať do Obľúbených alebo odobrať.\nNapájanie – vypnutie krabičky.\nNa obrazovkách je riadok nápovedy – ukazuje, čo tlačidlá práve robia.",
        "Arrows – move around the screen.\nOK – open, confirm, play.\nBack – one step back.\nHome (house) – back Home at any time.\nMenu (three lines) – add to Favourites or remove.\nPower – switch the box off.\nScreens show a help line – it tells you what the buttons do right now.",
    ),
    ("pomocnik.ziva_tv.nadpis", "Živá TV", "Živá TV", "Live TV"),
    (
        "pomocnik.ziva_tv.text",
        "Na Domově otevřete Živá TV, vyberte stanici a stiskněte OK.\nNahoru a dolů (nebo CH+ a CH−) – další a předchozí stanice.\nČíslice – přímo číslo stanice.\nDoleva a doprava – jiný jazyk zvuku, pokud ho stanice má.\nOK nebo Zpět – seznam stanic. Nabídka – oblíbená stanice.",
        "Na Domove otvorte Živá TV, vyberte stanicu a stlačte OK.\nHore a dole (alebo CH+ a CH−) – ďalšia a predošlá stanica.\nČíslice – priamo číslo stanice.\nDoľava a doprava – iný jazyk zvuku, ak ho stanica má.\nOK alebo Späť – zoznam staníc. Ponuka – obľúbená stanica.",
        "On Home open Live TV, pick a channel and press OK.\nUp and down (or CH+ and CH−) – next and previous channel.\nDigits – a channel number directly.\nLeft and right – another audio language, if the channel has one.\nOK or Back – channel list. Menu – favourite channel.",
    ),
    ("pomocnik.filmy.nadpis", "Filmy a Kinovna", "Filmy a Kinovňa", "Films and the cinema"),
    (
        "pomocnik.filmy.text",
        "Filmy a seriály z IPTV najdete v Živé TV v levém menu – Filmy a Seriály.\nKinovna jsou filmy a seriály ze serveru médií. Vyberte titul, stiskněte OK a pak Přehrát nebo Pokračovat.\nU seriálů může další díl začít sám. Po několika dílech za sebou se krabička zeptá, jestli se ještě díváte.",
        "Filmy a seriály z IPTV nájdete v Živej TV v ľavom menu – Filmy a Seriály.\nKinovňa sú filmy a seriály zo servera médií. Vyberte titul, stlačte OK a potom Prehrať alebo Pokračovať.\nPri seriáloch môže ďalší diel začať sám. Po niekoľkých dieloch za sebou sa krabička opýta, či ešte pozeráte.",
        "IPTV films and series are in Live TV, in the left menu – Films and Series.\nThe cinema holds films and series from your media server. Pick a title, press OK, then Play or Continue.\nWith series the next episode may start by itself. After several episodes in a row the box asks whether you are still watching.",
    ),
    ("pomocnik.prehravanie.nadpis", "Při přehrávání filmu", "Pri prehrávaní filmu", "While a film plays"),
    (
        "pomocnik.prehravanie.text",
        "OK – ukáže ovládání; na časové ose pozastavit nebo přehrát.\nDoleva a doprava – přetáčení; každé další stisknutí skočí dál.\nDolů při ovládání – Zvuk, Titulky, Kapitoly.\nZpět – skryje ovládání; když ovládání není vidět, film skončí.",
        "OK – ukáže ovládanie; na časovej osi pozastaviť alebo prehrať.\nDoľava a doprava – pretáčanie; každé ďalšie stlačenie skočí ďalej.\nDole pri ovládaní – Zvuk, Titulky, Kapitoly.\nSpäť – skryje ovládanie; keď ovládanie nie je vidieť, film skončí.",
        "OK – shows the controls; on the timeline pause or play.\nLeft and right – seek; each further press jumps further.\nDown with the controls – Audio, Subtitles, Chapters.\nBack – hides the controls; when they are hidden, the film ends.",
    ),
    ("pomocnik.hladanie.nadpis", "Hledání a psaní", "Hľadanie a písanie", "Search and typing"),
    (
        "pomocnik.hladanie.text",
        "Stanici najdete v Živé TV přes Hledat, film přes Hledat film nebo v Kinovně na záložce Hledat.\nStačí část jména, na diakritice nezáleží.\nNa klávesnici na obrazovce vyberete písmeno šipkami a stisknete OK.\nDo USB portu krabičky můžete připojit i obyčejnou USB klávesnici.",
        "Stanicu nájdete v Živej TV cez Hľadať, film cez Hľadať film alebo v Kinovni na záložke Hľadať.\nStačí časť mena, na diakritike nezáleží.\nNa klávesnici na obrazovke vyberiete písmeno šípkami a stlačíte OK.\nDo USB portu krabičky môžete pripojiť aj obyčajnú USB klávesnicu.",
        "Find a channel in Live TV with Search, a film with Search film or in the cinema on the Search tab.\nPart of the name is enough; accents do not matter.\nOn the on-screen keyboard pick a letter with the arrows and press OK.\nYou can also plug an ordinary USB keyboard into the box.",
    ),
    (
        "pomocnik.vypnutie.nadpis",
        "Vypnutí a aktualizace",
        "Vypnutie a aktualizácie",
        "Switching off and updates",
    ),
    (
        "pomocnik.vypnutie.text",
        "Tlačítko napájení – nabídka Vypnout, Restartovat, Vypnout obraz, Zpět. Zapnete ji kterýmkoli tlačítkem nebo zapnutím televizoru.\nČasovač vypnutí najdete v Nastaveních.\nKrabičku nechte v zásuvce – aktualizuje se sama, když se nedíváte.\nNikdy nevytahujte USB klíč – je na něm celý systém.",
        "Tlačidlo napájania – ponuka Vypnúť, Reštartovať, Vypnúť obraz, Späť. Zapnete ju ktorýmkoľvek tlačidlom alebo zapnutím televízora.\nČasovač vypnutia nájdete v Nastaveniach.\nKrabičku nechajte v zásuvke – aktualizuje sa sama, keď sa nepozeráte.\nNikdy nevyťahujte USB kľúč – je na ňom celý systém.",
        "Power button – menu Switch off, Restart, Screen off, Back. Any button or switching the TV on wakes it.\nThe sleep timer is in Settings.\nKeep the box plugged in – it updates itself while you are not watching.\nNever pull out the USB stick – the whole system is on it.",
    ),
    ("pomocnik.obraz.nadpis", "Není obraz", "Nie je obraz", "No picture"),
    (
        "pomocnik.obraz.text",
        "Zkontrolujte vstup HDMI na televizoru a stiskněte tlačítko ovladače krabičky – možná je jen v pohotovosti.\nZkuste jiný kabel HDMI nebo jiný vstup.\nKdyž je obraz useknutý na okrajích: Nastavení, skupina Obraz, Přizpůsobit okraje TV.",
        "Skontrolujte vstup HDMI na televízore a stlačte tlačidlo ovládača krabičky – možno je len v pohotovosti.\nSkúste iný kábel HDMI alebo iný vstup.\nKeď je obraz orezaný na okrajoch: Nastavenia, skupina Obraz, Prispôsobiť okraje TV.",
        "Check the HDMI input on the TV and press a button on the box remote – it may just be on standby.\nTry another HDMI cable or input.\nIf the picture is cut at the edges: Settings, Picture group, Adjust TV edges.",
    ),
    ("pomocnik.zvuk.nadpis", "Není zvuk", "Nie je zvuk", "No sound"),
    (
        "pomocnik.zvuk.text",
        "Zkontrolujte hlasitost a ztlumení na televizoru.\nU stanice zkuste doleva a doprava – možná hraje jiná stopa.\nU filmu: OK, pak dolů a Zvuk – vyberte jinou stopu.\nKdyž nemají zvuk jen některé filmy: Nastavení, Prostorový zvuk do TV, Jen stereo.",
        "Skontrolujte hlasitosť a stlmenie na televízore.\nPri stanici skúste doľava a doprava – možno hrá iná stopa.\nPri filme: OK, potom dole a Zvuk – vyberte inú stopu.\nKeď nemajú zvuk len niektoré filmy: Nastavenia, Priestorový zvuk do TV, Len stereo.",
        "Check the volume and mute on the TV.\nOn a channel try left and right – another track may be playing.\nIn a film: OK, then down and Audio – pick another track.\nIf only some films are silent: Settings, Surround sound to TV, Stereo only.",
    ),
    ("pomocnik.nespusti.nadpis", "Film se nespustí", "Film sa nespustí", "A film won't start"),
    (
        "pomocnik.nespusti.text",
        "Zkuste to znovu za chvíli nebo vyberte jinou stanici.\nÚčet IPTV smí hrát jen na jednom zařízení najednou – vypněte IPTV na jiném zařízení.\nKdyž je krabička příliš horká, film se zastaví – nechte ji vychladnout na místě s volným vzduchem.",
        "Skúste to znova o chvíľu alebo vyberte inú stanicu.\nÚčet IPTV smie hrať len na jednom zariadení naraz – vypnite IPTV na inom zariadení.\nKeď je krabička príliš horúca, film sa zastaví – nechajte ju vychladnúť na mieste s voľným vzduchom.",
        "Try again in a moment or pick another channel.\nAn IPTV account may play on one device at a time – stop IPTV on the other device.\nIf the box gets too hot, the film stops – let it cool down somewhere with free air around it.",
    ),
    ("pomocnik.pomoc.nadpis", "Když to nepomůže", "Keď to nepomôže", "If nothing helps"),
    (
        "pomocnik.pomoc.text",
        "Otevřete Stav krabičky – je tam verze systému, teplota a připojení k síti.\nTyto údaje řekněte tomu, kdo vám krabičku připravil.",
        "Otvorte Stav krabičky – je tam verzia systému, teplota a pripojenie k sieti.\nTieto údaje povedzte tomu, kto vám krabičku pripravil.",
        "Open Box status – it shows the system version, temperature and network connection.\nTell these to whoever set up the box for you.",
    ),
];

/// Čo má hostiteľ urobiť po klávese.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AkciaPomocnika {
    Nic,
    Prekresli,
    Zavriet,
}

/// Kde je zameranie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZonaPomocnika {
    Temy,
    Text,
}

/// Pomocník (témy a text).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pomocnik {
    tema: usize,
    zona: ZonaPomocnika,
    posun: usize,
}

impl Default for Pomocnik {
    fn default() -> Self {
        Pomocnik { tema: 0, zona: ZonaPomocnika::Temy, posun: 0 }
    }
}

impl Pomocnik {
    pub fn tema(&self) -> usize {
        self.tema
    }

    pub fn zona(&self) -> ZonaPomocnika {
        self.zona
    }

    pub fn posun(&self) -> usize {
        self.posun
    }

    /// Kláves. Posun textu sa obmedzí pri kreslení (dĺžka závisí od písma) – tu len rastie po `NAJVIAC_POSUN`.
    pub fn kluc(&mut self, k: Kluc) -> AkciaPomocnika {
        match (self.zona, k) {
            (_, Kluc::Domov) => AkciaPomocnika::Zavriet,
            (ZonaPomocnika::Temy, Kluc::Spat) => AkciaPomocnika::Zavriet,
            (ZonaPomocnika::Temy, Kluc::Hore) if self.tema > 0 => {
                self.tema -= 1;
                self.posun = 0;
                AkciaPomocnika::Prekresli
            }
            (ZonaPomocnika::Temy, Kluc::Dole) if self.tema + 1 < TEMY.len() => {
                self.tema += 1;
                self.posun = 0;
                AkciaPomocnika::Prekresli
            }
            (ZonaPomocnika::Temy, Kluc::Vpravo | Kluc::Ok) => {
                self.zona = ZonaPomocnika::Text;
                AkciaPomocnika::Prekresli
            }
            (ZonaPomocnika::Text, Kluc::Vlavo | Kluc::Spat) => {
                self.zona = ZonaPomocnika::Temy;
                AkciaPomocnika::Prekresli
            }
            (ZonaPomocnika::Text, Kluc::Hore) if self.posun > 0 => {
                self.posun -= 1;
                AkciaPomocnika::Prekresli
            }
            (ZonaPomocnika::Text, Kluc::Dole) if self.posun < NAJVIAC_POSUN => {
                self.posun += 1;
                AkciaPomocnika::Prekresli
            }
            _ => AkciaPomocnika::Nic,
        }
    }

    /// Posun obmedzený dĺžkou textu (hostiteľ ho pri kreslení nastaví – [`Pomocnik::obmedz_posun`]).
    pub fn obmedz_posun(&mut self, najviac: usize) {
        self.posun = self.posun.min(najviac);
    }

    pub fn riadok_napovedy(&self) -> Vec<(Tlacidlo, &'static str)> {
        match self.zona {
            ZonaPomocnika::Temy => vec![
                (Tlacidlo::HoreDole, "napoveda.vybrat"),
                (Tlacidlo::Ok, "napoveda.otvorit"),
                (Tlacidlo::Spat, "napoveda.zavriet"),
            ],
            ZonaPomocnika::Text => {
                vec![(Tlacidlo::HoreDole, "napoveda.posun"), (Tlacidlo::Spat, "napoveda.spat")]
            }
        }
    }

    /// Celá plocha Pomocníka (vnútri okrajov grafiky).
    pub fn oblast(st: &StupnicaTv, sirka: f32) -> Obdlznik {
        Obdlznik {
            x: st.okraj_x(),
            y: st.okraj_y(),
            w: sirka - 2.0 * st.okraj_x(),
            h: H - 2.0 * st.okraj_y(),
        }
    }

    /// Riadky textu témy zalomené na šírku `w` (odseky oddelené prázdnym miestom – `None`).
    fn riadky_textu(k: &Kreslic, j: Jazyk, st: &StupnicaTv, tema: usize, w: f32) -> Vec<Option<String>> {
        let text = texty::text(j, &format!("pomocnik.{}.text", TEMY[tema]));
        let mut v = Vec::new();
        for (i, odsek) in text.split('\n').enumerate() {
            if i > 0 {
                v.push(None);
            }
            v.extend(prvky_tv::zalom(k, odsek, w, st.text).into_iter().map(Some));
        }
        v
    }

    /// Najväčší zmysluplný posun textu pri tejto stupnici (posledný riadok na spodku plochy textu).
    pub fn najviac_posun(&self, k: &Kreslic, j: Jazyk, st: &StupnicaTv, sirka: f32) -> usize {
        let (_, tw, hore, dno) = rozlozenie_textu(st, sirka);
        let riadky = Self::riadky_textu(k, j, st, self.tema, tw);
        let viditelne = ((dno - hore) / vyska_riadku_textu(st)).floor().max(1.0) as usize;
        riadky.len().saturating_sub(viditelne)
    }

    /// Celá obrazovka Pomocníka.
    pub fn kresli(&self, k: &mut Kreslic, v: &Vzhlad, st: &StupnicaTv, sirka: f32) {
        let (t, j) = (v.tema, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        k.obdlznik(0.0, 0.0, sirka, H, 0.0, t.okolie);
        let o = Self::oblast(st, sirka);
        // nadpis a nápoveda v riadku nadpisu
        let zn = o.y + HORE * st.nadpis.velkost;
        let nadpis = texty::text(j, "pomocnik.nadpis");
        k.text(nadpis, o.x, zn, st.nadpis, t.text);
        let x_nap = o.x + k.sirka(nadpis, st.nadpis) + r(48.0);
        napoveda::kresli_pri_nadpise(k, v, st, x_nap, o.x + o.w, zn, st.nadpis, &self.riadok_napovedy());
        // vľavo témy
        let (sx, sw) = stlpec_tem(st, sirka);
        let hore = zn - DOLE * st.nadpis.velkost + r(32.0);
        let dno = o.y + o.h;
        k.obdlznik(sx, hore, sw, dno - hore, R_VELKE, t.plocha);
        let vyber = zmiesaj(t.plocha, t.akcent, 70);
        let (x, w) = (sx + r(12.0), sw - r(24.0));
        // témy na 1–2 riadky (dlhší názov pri veľkom písme sa zalomí, nie skráti)
        let rt = prvky_tv::rozstup_riadkov(st.text);
        let riadky: Vec<Vec<String>> = TEMY
            .iter()
            .map(|tema| {
                let mut z = prvky_tv::zalom(
                    k,
                    texty::text(j, &format!("pomocnik.{tema}.nadpis")),
                    w - r(32.0),
                    st.text,
                );
                if z.len() > 2 {
                    let zvysok = z[1..].join(" ");
                    z.truncate(1);
                    z.push(prvky_tv::skrat_na(k, &zvysok, w - r(32.0), st.text));
                }
                z
            })
            .collect();
        let vyska = |n: usize| (HORE - DOLE) * st.text.velkost + (n.max(1) - 1) as f32 * rt + r(28.0);
        // zoznam sa posunie, aby bola zvolená téma vidieť
        let miesto = (dno - hore) - r(32.0);
        let mut prvy = 0;
        while prvy < self.tema
            && riadky[prvy..=self.tema].iter().map(|z| vyska(z.len())).sum::<f32>() > miesto
        {
            prvy += 1;
        }
        let mut y = hore + r(16.0);
        for (i, z) in riadky.iter().enumerate().skip(prvy) {
            let h = vyska(z.len()) - r(6.0);
            if y + h > dno - r(16.0) + 0.5 {
                break;
            }
            if i == self.tema {
                k.obdlznik(x, y, w, h, r(12.0), vyber);
            }
            let z0 = y + r(14.0) + HORE * st.text.velkost;
            for (n, riadok) in z.iter().enumerate() {
                k.text(riadok, x + r(16.0), z0 + n as f32 * rt, st.text, t.text);
            }
            if i == self.tema && self.zona == ZonaPomocnika::Temy {
                prvky_tv::zameranie(k, t, x, y, w, h, r(12.0));
            }
            y += h + r(6.0);
        }
        // vpravo text témy
        let (tx, tw, th, tdno) = rozlozenie_textu(st, sirka);
        let px = tx - r(32.0);
        k.obdlznik(px, hore, o.x + o.w - px, dno - hore, R_VELKE, t.plocha);
        if self.zona == ZonaPomocnika::Text {
            prvky_tv::zameranie(k, t, px, hore, o.x + o.w - px, dno - hore, R_VELKE);
        }
        let riadky = Self::riadky_textu(k, j, st, self.tema, tw);
        let rt = vyska_riadku_textu(st);
        let mut y = th;
        let najviac = self.najviac_posun(k, j, st, sirka);
        for riadok in riadky.iter().skip(self.posun.min(najviac)) {
            if y + rt > tdno + 0.5 {
                break;
            }
            if let Some(riadok) = riadok {
                k.text(riadok, tx, y + HORE * st.text.velkost, st.text, t.text);
            }
            y += rt;
        }
        // posuvník, keď sa celý text nezmestí
        if najviac > 0 {
            let (bx, bw) = (o.x + o.w - r(16.0), r(6.0));
            let (by, bh) = (th, tdno - th);
            k.obdlznik(bx, by, bw, bh, bw / 2.0, zmiesaj(t.plocha, t.text_druhy, 60));
            let podiel = 1.0 / (najviac + 1) as f32;
            let hb = (bh * podiel).max(r(24.0));
            let yb = by + (bh - hb) * (self.posun.min(najviac) as f32 / najviac as f32);
            k.obdlznik(bx, yb, bw, hb, bw / 2.0, t.text_druhy);
        }
    }
}

/// Najväčší posun (len poistka modelu; skutočný strop dá [`Pomocnik::najviac_posun`]).
const NAJVIAC_POSUN: usize = 64;

fn vyska_riadku_textu(st: &StupnicaTv) -> f32 {
    prvky_tv::rozstup_riadkov(st.text)
}

/// Stĺpec tém: x a šírka (najširšia téma v ktoromkoľvek jazyku by sa nemusela zmestiť – skráti sa).
fn stlpec_tem(st: &StupnicaTv, sirka: f32) -> (f32, f32) {
    let o = Pomocnik::oblast(st, sirka);
    (o.x, (o.w * 0.36).min(st.rozmer(620.0)).max(o.w * 0.28))
}

/// Plocha textu témy: x, šírka, horná a dolná hranica riadkov.
fn rozlozenie_textu(st: &StupnicaTv, sirka: f32) -> (f32, f32, f32, f32) {
    let r = |b: f32| st.rozmer(b);
    let o = Pomocnik::oblast(st, sirka);
    let (sx, sw) = stlpec_tem(st, sirka);
    let px = sx + sw + r(24.0);
    let tx = px + r(32.0);
    let hore = o.y + (HORE - DOLE) * st.nadpis.velkost + r(32.0);
    (tx, o.x + o.w - r(40.0) - tx, hore + r(32.0), o.y + o.h - r(24.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c3_klavesy() {
        let mut p = Pomocnik::default();
        assert_eq!(p.kluc(Kluc::Hore), AkciaPomocnika::Nic, "na začiatku nič");
        assert_eq!(p.kluc(Kluc::Dole), AkciaPomocnika::Prekresli);
        assert_eq!(p.tema(), 1);
        assert_eq!(p.kluc(Kluc::Ok), AkciaPomocnika::Prekresli);
        assert_eq!(p.zona(), ZonaPomocnika::Text);
        assert_eq!(p.kluc(Kluc::Dole), AkciaPomocnika::Prekresli);
        assert_eq!(p.posun(), 1);
        p.obmedz_posun(0);
        assert_eq!(p.posun(), 0);
        assert_eq!(p.kluc(Kluc::Spat), AkciaPomocnika::Prekresli);
        assert_eq!(p.zona(), ZonaPomocnika::Temy);
        assert_eq!(p.kluc(Kluc::Spat), AkciaPomocnika::Zavriet);
        for _ in 0..20 {
            p.kluc(Kluc::Dole);
        }
        assert_eq!(p.tema(), TEMY.len() - 1, "na konci stojí");
        assert_eq!(p.kluc(Kluc::Domov), AkciaPomocnika::Zavriet);
    }

    #[test]
    fn c3_katalog_ma_kazdu_temu() {
        for t in TEMY {
            for suf in ["nadpis", "text"] {
                let kl = format!("pomocnik.{t}.{suf}");
                assert!(KATALOG.iter().any(|(k, ..)| *k == kl), "{kl}");
            }
        }
    }
}
