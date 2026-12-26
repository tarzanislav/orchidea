//! **Riadok nápovedy** na obrazovkách TV (posudok Fable 25. 12., bod 7; fronta C bod 1): dole na obrazovke jeden
//! riadok – čo robia tlačidlá ovládača práve tu. Kreslenie klávesov je spoločné vo [`orchidea_vzhlad::napoveda`], tu
//! sú texty (cs/sk/en) a pás dole na obrazovke: obrazovka zmenší svoj obsah o [`vyska_pasu`] a nakreslí riadok
//! funkciou [`kresli`].
//!
//! Kde by pás dole vzal obsah (Nastavenia – dlhý zoznam, na 02 X96 Max Plus by poznámky a riadky vypadli na ďalšiu
//! stranu), je riadok **vpravo v riadku nadpisu** ([`kresli_pri_nadpise`]) – bez zmeny rozloženia.
//!
//! Riadok je **stály pre stav obrazovky** (zoznam, otvorené okno výberu …), nie pre každý zameraný prvok – pri pohybe
//! šípkami sa neprekresľuje (chladný systém); mení sa len pri otvorení a zatvorení okna.

use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::texty::{self, Jazyk};
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::napoveda::{self as vn, Polozka, Zarovnanie};
pub use orchidea_vzhlad::napoveda::{FarbaTlacidla, Tlacidlo};

/// Výška plochy obrazovky TV v bodoch návrhu.
const H: f32 = 1080.0;

/// Texty riadku nápovedy – krátke slovesá malým písmenom („OK otvoriť“), ako doterajšie nápovedy IPTV.
pub const KATALOG: &[(&str, &str, &str, &str)] = &[
    ("napoveda.otvorit", "otevřít", "otvoriť", "open"),
    ("napoveda.zbalit", "sbalit", "zbaliť", "collapse"),
    ("napoveda.vybrat", "vybrat", "vybrať", "select"),
    ("napoveda.zrusit", "zrušit", "zrušiť", "cancel"),
    ("napoveda.zavriet", "zavřít", "zavrieť", "close"),
    ("napoveda.spat", "zpět", "späť", "back"),
    ("napoveda.potvrdit", "potvrdit", "potvrdiť", "confirm"),
    ("napoveda.volba", "změnit volbu", "zmeniť voľbu", "change choice"),
    ("napoveda.detail", "podrobnosti", "podrobnosti", "details"),
    ("napoveda.oblubene", "oblíbené", "obľúbené", "favourite"),
    ("napoveda.menu", "nabídka", "menu", "menu"),
    ("napoveda.strana", "o stranu", "o stranu", "page"),
    ("napoveda.pismeno", "skok na písmeno", "skok na písmeno", "jump to letter"),
    ("napoveda.prehrat", "přehrát", "prehrať", "play"),
    ("napoveda.hladat", "hledat", "hľadať", "search"),
    ("napoveda.pisat", "psaní", "písanie", "typing"),
    ("napoveda.zmazat", "smazat", "zmazať", "delete"),
    ("napoveda.zmenit_obec", "změnit obec", "zmeniť obec", "change place"),
    ("napoveda.predlzit", "ještě 15 minut", "ešte 15 minút", "15 more minutes"),
    ("napoveda.posun", "posun", "posun", "scroll"),
    ("napoveda.zmenit", "změnit", "zmeniť", "change"),
    ("napoveda.dalej", "další", "ďalej", "next"),
    ("napoveda.posunut", "posunout", "posunúť", "move"),
    ("napoveda.hotovo", "hotovo", "hotovo", "done"),
    ("napoveda.pripomenut", "připomenout", "pripomenúť", "remind me"),
    ("napoveda.prepnut", "přepnout", "prepnúť", "switch"),
];

/// Výška pásu nápovedy dole na obrazovke (obrazovka o ňu zmenší svoj obsah).
pub fn vyska_pasu(st: &StupnicaTv) -> f32 {
    vn::vyska_pasu(st)
}

/// Dno obsahu obrazovky nad pásom nápovedy (plocha grafiky – texty bez podložky končia na [`StupnicaTv::okraj_y`]).
pub fn dno_obsahu(st: &StupnicaTv) -> f32 {
    dno_pasu(st) - vyska_pasu(st)
}

fn dno_pasu(st: &StupnicaTv) -> f32 {
    H - st.okraj_y()
}

/// Oblasť pásu nápovedy na obrazovke širokej `sirka` bodov (na prekreslenie pri zmene riadku).
pub fn oblast(st: &StupnicaTv, sirka: f32) -> Obdlznik {
    let dno = dno_pasu(st);
    let h = vyska_pasu(st);
    Obdlznik::novy(0.0, dno - h, sirka, h + st.okraj_y())
}

/// Nakreslí riadok nápovedy `polozky` (tlačidlo, kľúč textu) do pásu dole na obrazovke širokej `sirka` bodov, zľava
/// od okraja grafiky. Čo sa nezmestí, vypadne od konca (položky sú v poradí dôležitosti).
pub fn kresli(k: &mut Kreslic, v: &Vzhlad, st: &StupnicaTv, sirka: f32, polozky: &[(Tlacidlo, &str)]) {
    let j = v.jazyk;
    let p: Vec<Polozka> = polozky.iter().map(|(t, kl)| Polozka::nova(*t, texty::text(j, kl))).collect();
    let z = vn::zakladna_v_pase(st, dno_pasu(st));
    vn::kresli(k, v.tema, st, st.okraj_x(), sirka - st.okraj_x(), z, &p, Zarovnanie::Vlavo);
}

/// Koľko položiek `polozky` sa v jazyku `j` zmestí do riadku obrazovky širokej `sirka` (skúšky: dôležité položky
/// nesmú vypadnúť).
pub fn kolko_sa_zmesti(st: &StupnicaTv, sirka: f32, j: Jazyk, polozky: &[(Tlacidlo, &str)]) -> usize {
    let k = Kreslic::novy(1.0, 1.0, 1.0, 0);
    let p: Vec<Polozka> = polozky.iter().map(|(t, kl)| Polozka::nova(*t, texty::text(j, kl))).collect();
    vn::kolko_sa_zmesti(&k, st, sirka - 2.0 * st.okraj_x(), &p)
}

/// Nakreslí riadok nápovedy `polozky` **vpravo v riadku nadpisu** obrazovky: medzi `x0` (za nadpisom) a `x1`
/// (pravý okraj grafiky), na úrovni nadpisu s účarím `zakladna` a rezom `rez_nadpisu`. Vráti nakreslenú oblasť
/// (na prekreslenie pri zmene stavu) – prázdnu, keď sa nezmestí nič.
#[allow(clippy::too_many_arguments)]
pub fn kresli_pri_nadpise(
    k: &mut Kreslic,
    v: &Vzhlad,
    st: &StupnicaTv,
    x0: f32,
    x1: f32,
    zakladna: f32,
    rez_nadpisu: orchidea_vzhlad::miery::Rez,
    polozky: &[(Tlacidlo, &str)],
) -> Obdlznik {
    let j = v.jazyk;
    let p: Vec<Polozka> = polozky.iter().map(|(t, kl)| Polozka::nova(*t, texty::text(j, kl))).collect();
    let z = vn::zakladna_pri_nadpise(st, zakladna, rez_nadpisu);
    let (x, y, w, h) = vn::kresli(k, v.tema, st, x0, x1, z, &p, Zarovnanie::Vpravo);
    Obdlznik::novy(x, y, w, h)
}

/// Šírka celého riadku nápovedy (všetky položky) – koľko miesta nechať nadpisu.
pub fn sirka_riadku_pri_nadpise(k: &Kreslic, j: Jazyk, st: &StupnicaTv, polozky: &[(Tlacidlo, &str)]) -> f32 {
    let p: Vec<Polozka> = polozky.iter().map(|(t, kl)| Polozka::nova(*t, texty::text(j, kl))).collect();
    vn::sirka_riadku(k, st, &p)
}

/// Oblasť riadku nápovedy v riadku nadpisu (na prekreslenie): od `x0` po `x1`, výška riadku nadpisu.
pub fn oblast_pri_nadpise(
    st: &StupnicaTv,
    x0: f32,
    x1: f32,
    zakladna: f32,
    rez_nadpisu: orchidea_vzhlad::miery::Rez,
) -> Obdlznik {
    let z = vn::zakladna_pri_nadpise(st, zakladna, rez_nadpisu);
    let h = vn::vyska_klavesy(st);
    let y = z - 0.5 * st.popis.velkost - h / 2.0;
    Obdlznik::novy(x0, y - 4.0, (x1 - x0).max(0.0), h + 8.0)
}
