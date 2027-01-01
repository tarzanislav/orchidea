//! **Jadro prehrávania LÝRY (R5d, úloha D2)** – neutrálny stroj, ktorý spojí kontajner, prevod videa pre hardvérový
//! dekodér (R5a), dekódovanie a prevod zvuku pre HDMI (R5b), hodiny prehrávania z meraní zvuku (R5c) a výber snímky
//! pri každom obnovení displeja (L6).
//!
//! **Kto ho volá:** udalostná slučka ORCHIDEA OS (prúd A – KLÍČ; neskôr LÝRA na PC). Stroj nemá vlákna, nečaká
//! a nič nezisťuje sám – každé volanie je krátke a odpovedá na udalosť:
//!
//! | udalosť v systéme | volanie |
//! |---|---|
//! | V4L2 má voľný buffer OUTPUT | [`Prehravanie::dalsi_paket_videa`] |
//! | V4L2 vrátil dekódovanú snímku (CAPTURE, časová značka = `id`) | [`Prehravanie::snimka`] |
//! | blíži sa obnovenie displeja (udalosť DRM) | [`Prehravanie::obnova`] → ktorú snímku zobraziť, ktoré uvoľniť |
//! | ALSA má miesto (dopĺňanie pri polovici vyrovnávacej pamäte – R306) | [`Prehravanie::dalsi_zvuk`] (opakovane) |
//! | po zápise do zariadenia zvuku (stačí 4× za sekundu) | [`Prehravanie::meranie_zvuku`] |
//! | používateľ: pauza, pokračovanie, posun | [`Prehravanie::pauza`], [`Prehravanie::pokracuj`], [`Prehravanie::posun`] |
//!
//! **Chladne:** pakety sa čítajú v poradí súboru (čítačky čítajú dopredu po dávkach – úložisko medzi dávkami spí);
//! fronty stôp sú ohraničené, takže čítanie nepredbehne prehrávanie o viac, ako treba; zvuk sa dekóduje len vtedy,
//! keď má zariadenie miesto (≈ 4 budenia za sekundu), pri priechode AC-3/E-AC-3 sa nedekóduje vôbec.
//!
//! **Čas:** všetko na časovej osi média v ns. Hodiny prehrávania vzniknú z prvého bloku zvuku po začiatku alebo po
//! posune (`HodinyPrehravania::zo_zvuku`); súbor bez zvuku má monotónne hodiny od prvého obnovenia displeja.
//!
//! **H111 – zvuk hladuje, obraz ide ďalej:** keď zariadenie zvuku dohrá všetko, čo dostalo, a ďalší zvuk nie je
//! (fronta paketov zvuku je prázdna – živý prúd, výpadok zvuku – alebo ďalší blok je až za dierou v zvuku), hodiny
//! pri obnovení displeja prejdú na monotónne ([`UdalostZvuku::Hladuje`]) a obraz ide ďalej v reálnom čase. Zvuk, ktorý
//! potom príde, sa **dorovná k hodinám**: čo je pred nimi, sa zahodí (dekódovaný zvuk sa oreže na rámec), blok
//! ďaleko pred nimi počká na svoj čas; prvý odovzdaný rámec je nová kotva hodín a hodiny zvuk prevezmú pri prvom
//! meraní, keď ho zariadenie hrá ([`UdalostZvuku::Obnoveny`]). Obraz neskočí dozadu. Keď počas hladovania nemá
//! čo ukázať ani obraz (prúd stojí celý – sieť), hodiny **počkajú** (ako načítavanie): čas sa zastaví, keď hodiny
//! prejdú zobrazenú snímku o [`STOJ_NS`] a nič ďalšie nečaká; zvuk vtedy čaká tiež a ide až s prvou novou snímkou
//! (alebo sám, keď obraz nepríde do [`ZVUK_BEZ_OBRAZU_NS`]) – nič z filmu sa nepreskočí. Bez videa (len zvuk) sa
//! nič nemení.

use crate::cas::na_ns;
use crate::hdmi::{CestaZvuku, PrevodnikZvuku, VolbyZvuku};
use crate::hodiny::{HodinyPrehravania, RezimHodin, StatistikaSynchronizacie, Synchronizacia};
use crate::kontajner::{FormatKontajnera, Kontajner, Posun};
use crate::paket::Paket;
use crate::r5::{
    MeranieZvuku, NastavenieHdmi, Obnova, PaketVidea, PrevodnikVidea, SchopnostiHdmi, TokVidea, ZvukHdmi,
};
use crate::stopa::{DruhStopy, Kodek, ParametreVidea, Stopa};
use crate::zvuk::{BlokZvuku, DekoderZvuku, VzorkyZvuku, dekoder_zvuku, orez};
use orchidea_jadro::{Chyba, Vysledok};
use std::collections::VecDeque;

/// Voľby prehrávania.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VolbyPrehravania {
    pub zvuk: VolbyZvuku,
    /// Výslovne zvolené stopy (index do `Kontajner::stopy()`); inak predvolená, potom prvá použiteľná.
    pub stopa_videa: Option<usize>,
    pub stopa_zvuku: Option<usize>,
    /// Uprednostnený jazyk zvuku (napr. „sk“, „slk“, „slo“, „sk-SK“ – ISO 639-1, 639-2/B a /T aj BCP 47).
    pub jazyk_zvuku: Option<String>,
    /// Oneskorenie obrazu voči zvuku na výstupe (rovina + televízor), ns – pozri `Synchronizacia`.
    pub oneskorenie_obrazu_ns: i64,
    /// Najviac bajtov paketov čakajúcich vo fronte jednej stopy (čítanie dopredu kvôli prekladaniu stôp).
    pub max_fronta_bajtov: usize,
    /// Vonkajší dekodér zvuku pre kodeky, ktoré jadro ešte nedekóduje (žiadosť A5, bod 6 – dočasne AAC
    /// v `lyra-mpv`): použije sa, len keď vlastný [`dekoder_zvuku`] kodek nepozná.
    pub vonkajsi_dekoder_zvuku: Option<VonkajsiDekoderZvuku>,
}

/// Výroba vonkajšieho dekodéra zvuku pre stopu: `None` = tento kodek nevie ani vonkajší dekodér.
pub type VyrobaDekoderaZvuku =
    dyn Fn(&crate::stopa::Stopa) -> Option<Vysledok<Box<dyn DekoderZvuku>>> + Send + Sync;

/// Vonkajší dekodér zvuku vo [`VolbyPrehravania`] (dve voľby sú rovnaké, ak ukazujú na tú istú výrobu).
#[derive(Clone)]
pub struct VonkajsiDekoderZvuku(pub std::sync::Arc<VyrobaDekoderaZvuku>);

impl std::fmt::Debug for VonkajsiDekoderZvuku {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("VonkajsiDekoderZvuku")
    }
}

impl PartialEq for VonkajsiDekoderZvuku {
    fn eq(&self, o: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &o.0)
    }
}

impl Eq for VonkajsiDekoderZvuku {}

/// Dekodér zvuku stopy: vlastný, a ak kodek ešte nepozná, vonkajší z volieb (ak ho má).
/// **H233:** rámcov (vzoriek na kanál) paketu AC-3 / E-AC-3 – nezávislé rámce programu 0 (závislé podtoky a iné
/// programy nie); `None` pri inom kodeku, nečitateľnej hlavičke alebo nad 512 rámcov či 8 × 1536 vzoriek (ako limit
/// dekodéra – paket z poškodeného súboru nevyhradí veľa pamäte).
fn ramcov_ac3(kodek: &Kodek, data: &[u8]) -> Option<usize> {
    if !matches!(kodek, Kodek::Ac3 | Kodek::Eac3) {
        return None;
    }
    let (mut o, mut ramcov, mut n) = (0, 0, 0usize);
    while o < data.len() {
        let h = crate::ramce::ac3(&data[o..])?;
        if !crate::ramce::pokracovanie_eac3(&h, &data[o..]) {
            n += h.vzoriek as usize;
        }
        ramcov += 1;
        if ramcov > 512 || n > 8 * 1536 {
            return None;
        }
        o += h.dlzka.max(2);
    }
    (n > 0).then_some(n)
}

fn dekoder_stopy(
    s: &crate::stopa::Stopa,
    vonkajsi: Option<&VonkajsiDekoderZvuku>,
) -> Vysledok<Box<dyn DekoderZvuku>> {
    match dekoder_zvuku(s) {
        Err(Chyba::MimoRozsahu(e)) => match vonkajsi.and_then(|v| (v.0)(s)) {
            Some(d) => d,
            None => Err(Chyba::MimoRozsahu(e)),
        },
        r => r,
    }
}

/// Prevodník HDMI a dekodér pre stopu zvuku: priechod (AC-3, E-AC-3) podľa kontajnera, inak najprv dekodér
/// a výstup HDMI podľa **jeho** parametrov – HE-AAC má inú frekvenciu (SBR) a pri PS iné kanály ako kontajner
/// (ADTS a MPEG-TS hlásia jadro, napr. 24 kHz mono). LÝRA podľa toho otvára zariadenie pred jadrom prehrávania.
pub fn vystup_zvuku(
    s: &Stopa,
    schopnosti: &SchopnostiHdmi,
    volby: VolbyZvuku,
    vonkajsi: Option<&VonkajsiDekoderZvuku>,
) -> Vysledok<(PrevodnikZvuku, Option<Box<dyn DekoderZvuku>>)> {
    let priechod = PrevodnikZvuku::novy(s, schopnosti, volby)
        .ok()
        .filter(|p| matches!(p.cesta(), CestaZvuku::Priechod(_)));
    if let Some(p) = priechod {
        return Ok((p, None));
    }
    let mut d = dekoder_stopy(s, vonkajsi)?;
    // A Fable zvuk: AAC-LC do 24 kHz bez SBR a televízor takú frekvenciu neprijme, dvojnásobnú áno → výstup na
    // dvojnásobku bankou QMF dekodéra (inak „televízor neprijme 24000 Hz“ a film bez zvuku)
    let f = d.parametre().frekvencia;
    let prijme = |f: u32| schopnosti.frekvencie.is_empty() || schopnosti.frekvencie.contains(&f);
    if s.kodek == Kodek::Aac
        && !prijme(f)
        && prijme(2 * f)
        && let Some(p) = s.zvuk
        && let Some(n) = crate::aac::AacDekoder::novy_s_dvojnasobkom(&s.konfiguracia, p)
    {
        d = Box::new(n);
    }
    // H332: kompresia dynamiky z toku (AC-3, E-AC-3 dynrng) podľa voľby – predvolene plná dynamika
    d.kompresia_dynamiky(volby.kompresia_dynamiky);
    // H229: výstup prijme menej kanálov ako stopa (E-AC-3 7.1 a televízor 5.1) – dekodér smie dekódovať menej
    // (len podtok programu 0); stereo rieši zmiešanie pred IMDCT nižšie (H124)
    let max = schopnosti.max_kanalov;
    if !volby.stereo && (3..8).contains(&max) && d.parametre().kanalov > max {
        d.vystupnych_kanalov(max);
    }
    let vystup = Stopa { zvuk: Some(*d.parametre()), ..s.clone() };
    let mut p = PrevodnikZvuku::novy(&vystup, schopnosti, volby)?;
    // H124: zmiešanie na stereo v dekodéri (AC-3 pred IMDCT – 2 transformácie namiesto 6 na blok) tými istými
    // koeficientmi; prevodník potom robí len obmedzovač a zaokrúhlenie. Výstup 5.1 a priechod bez zmeny.
    // H146: AAC len s voľbou `aac_pred_bankou` (rozhodnutie vlastníka 9. 12.: iba X96) – inak po banke ako doteraz.
    let smie = match s.kodek {
        Kodek::Aac | Kodek::AacLatm => volby.aac_pred_bankou,
        _ => true,
    };
    if p.cesta() == CestaZvuku::ZmiesanieNaStereo && smie && d.zmiesavaj_na_stereo(p.koeficienty_zmiesania())
    {
        p.zmiesane_v_dekoderi();
        // H332: zosilnenie podľa hlasitosti reči v toku (len pri stereo výstupe – špičky stráži obmedzovač)
        d.hlasitost_tv(volby.hlasitost_tv);
    }
    Ok((p, Some(d)))
}

impl Default for VolbyPrehravania {
    fn default() -> Self {
        VolbyPrehravania {
            zvuk: VolbyZvuku::default(),
            stopa_videa: None,
            stopa_zvuku: None,
            jazyk_zvuku: None,
            oneskorenie_obrazu_ns: 0,
            max_fronta_bajtov: 64 << 20,
            vonkajsi_dekoder_zvuku: None,
        }
    }
}

/// Zvolené video.
#[derive(Debug, Clone, PartialEq)]
pub struct InfoVidea {
    pub stopa: usize,
    pub tok: TokVidea,
    /// Rozmery, snímková frekvencia (pre výber obnovy displeja podľa videa) a farba.
    pub parametre: Option<ParametreVidea>,
}

/// Zvolený zvuk.
#[derive(Debug, Clone, PartialEq)]
pub struct InfoZvuku {
    pub stopa: usize,
    pub kodek: Kodek,
    pub cesta: CestaZvuku,
    /// Nastavenie zariadenia HDMI (formát, frekvencia linky, kanály, CA, stav kanála IEC 60958).
    pub nastavenie: NastavenieHdmi,
    /// H146: pri [`CestaZvuku::ZmiesanieNaStereo`] zmiešava dekodér pred bankou filtrov (AC-3 H124, AAC H146 na X96),
    /// inak prevodník HDMI po dekódovaní všetkých kanálov.
    pub zmiesane_v_dekoderi: bool,
    /// **H229:** dekóduje náš dekodér (`zvuk::vlastny_dekoder`); `false` pri priechode a pri vonkajšom dekodéri.
    pub vlastny_dekoder: bool,
}

impl InfoZvuku {
    /// H146: kde sa zmiešava na stereo – `pred_bankou` (dekodér pred IMDCT), `po_banke` (prevodník HDMI po
    /// dekódovaní všetkých kanálov), `-` (nezmiešava sa) – pole `zmiesanie=` v riadkoch `FILM`, `FILM_ZVUK` KLÍČa.
    pub fn zmiesanie(&self) -> &'static str {
        match (self.cesta, self.zmiesane_v_dekoderi) {
            (CestaZvuku::ZmiesanieNaStereo, true) => "pred_bankou",
            (CestaZvuku::ZmiesanieNaStereo, false) => "po_banke",
            _ => "-",
        }
    }

    /// **H229:** kto zvuk dekóduje – `priechod` (IEC 61937 do televízora, procesor nič), `vlastny` (náš dekodér,
    /// napr. E-AC-3 dekodérom AC-3 – H228), `vonkajsi` (dekodér z volieb) – pole `dekoder_zvuku=` riadku `FILM`.
    pub fn dekoder(&self) -> &'static str {
        match (self.cesta, self.vlastny_dekoder) {
            (CestaZvuku::Priechod(_), _) => "priechod",
            (_, true) => "vlastny",
            (_, false) => "vonkajsi",
        }
    }
}

/// Čo sa prehráva.
#[derive(Debug, Clone, PartialEq)]
pub struct InfoPrehravania {
    pub format: FormatKontajnera,
    pub trvanie_ns: Option<i64>,
    /// H105: začiatok časovej osi kontajnera ([`Kontajner::zaciatok_ns`] – MPEG-TS a HLS spravidla nie 0, fMP4
    /// a Matroska podľa prvých vzoriek – H110);
    /// `None` = os od 0. Čas hodín a cieľ posunu sú v tej istej osi, trvanie sa ráta od tohto začiatku.
    pub zaciatok_ns: Option<i64>,
    pub video: Option<InfoVidea>,
    pub zvuk: Option<InfoZvuku>,
    /// Prečo sa zvuk neprehrá (stopa je, ale kodek alebo výstup nejde) – na zobrazenie v LÝRE.
    pub chyba_zvuku: Option<String>,
    pub chyba_videa: Option<String>,
}

/// Čo urobiť so snímkou, ktorú dekodér práve vrátil.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrijatieSnimky {
    /// Snímka čaká na svoje obnovenie displeja (stroj ju vráti v `VyberSnimky`).
    Caka,
    /// Snímku hneď uvoľniť (je pred cieľom presného posunu alebo patrí k toku pred posunom).
    Zahod,
}

/// Rozhodnutie pri obnovení displeja.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VyberSnimky {
    /// Snímka (`id`), ktorá sa má zobraziť od tohto obnovenia; `None` = ostáva doterajšia.
    pub zobraz: Option<u64>,
    /// Snímky uvoľnené bez zobrazenia (dobiehanie zvuku).
    pub vynechane: Vec<u64>,
    /// Doterajšia zobrazená snímka – uvoľniť až po dokončení prepnutia na `zobraz`.
    pub nahradena: Option<u64>,
}

/// Stav na zobrazenie a do štatistiky.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StavPrehravania {
    /// Čas média v ns v okamihu `t` (podľa hodín prehrávania), ak sú hodiny už v chode.
    pub cas_ns: Option<i64>,
    pub pauza: bool,
    /// Súbor nemá ďalšie pakety videa, resp. zvuku (fronty sú prázdne).
    pub koniec_videa: bool,
    pub koniec_zvuku: bool,
    pub synchronizacia: StatistikaSynchronizacie,
    /// Skoky hodín (podtečenie zvuku, chyba) – pozri `HodinyPrehravania`.
    pub skokov_hodin: u64,
    pub chybnych_paketov_zvuku: u64,
    pub chybnych_paketov_videa: u64,
    /// Snímky, ktoré dekodér vrátil s neznámou časovou značkou (pred posunom) – uvoľnené.
    pub neznamych_snimok: u64,
    /// Živý prúd čaká na údaje zo siete (na zobrazenie „načítava sa“ v LÝRE).
    pub caka_na_udaje: bool,
    /// H111: zvuk hladuje – hodiny bežia monotónne, kým zvuk znova nepríde a hodiny ho neprevezmú.
    pub zvuk_hladuje: bool,
}

/// H111: prechod hladovania zvuku – pre riadky denníka prehrávača (`FILM_ZVUK_HLADUJE`, `FILM_ZVUK_OBNOVENY`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UdalostZvuku {
    /// Zariadenie dohralo všetko, čo dostalo, a ďalší zvuk nie je: hodiny od času média `cas_ns` monotónne.
    /// `prazdna_ns` = ako dlho bola fronta paketov zvuku prázdna (0 = nebola: ďalší blok je za dierou v zvuku).
    Hladuje { prazdna_ns: i64, cas_ns: i64 },
    /// Hodiny prevzali zvuk po `po_ns` hladovania; `zahodene_ns` zvuku pred hodinami sa zahodilo, `stalo_ns` =
    /// ako dlho hodiny stáli (nebol ani obraz), `odchylka_ns` = čas zvuku − monotónne hodiny pri prevzatí (kladná =
    /// zvuk bol vpredu; hodiny ho prevzali skokom).
    Obnoveny { po_ns: i64, zahodene_ns: i64, stalo_ns: i64, odchylka_ns: i64 },
}

/// H111: pri hladovaní zvuku hodiny počkajú, keď prejdú zobrazenú snímku o toľko a ďalšia snímka nečaká (stojí aj
/// obraz) – o niečo viac ako trvanie snímky 24 snímok/s, aby sa po návrate ukázala ďalšia snímka, nie vynechala.
pub const STOJ_NS: i64 = 50_000_000;
/// H111: hodiny stoja a zvuk už je, obraz nie – po tomto čase ide zvuk sám (obraz sa pridá, keď príde).
pub const ZVUK_BEZ_OBRAZU_NS: i64 = 500_000_000;

/// H111: diera v čase zvuku, nad ktorou blok počká na svoj čas (menšia ide hneď – ako doteraz).
pub const PRAH_DIERY_NS: i64 = 100_000_000;
/// H111: najdlhšia diera, na ktorú blok čaká; väčší skok času je nespojitosť prúdu (blok ide hneď).
pub const NAJDLHSIA_DIERA_NS: i64 = 10_000_000_000;

/// H111: jedna epizóda hladovania zvuku.
#[derive(Debug, Clone, Copy)]
struct Hlad {
    /// monotónny čas začiatku
    od: i64,
    /// čas prvého bloku zvuku po hladovaní (pred zahodením) – na súčet zahodeného
    prvy_pts: Option<i64>,
    zahodene_ns: i64,
    /// hodiny stoja od (nebol zvuk ani obraz) a koľko stáli spolu; odkedy počas státia čaká zvuk (obraz nie)
    stoji_od: Option<i64>,
    stalo_ns: i64,
    zvuk_caka_od: Option<i64>,
}

/// H81 (A, 8. 12. 2026): práca jadra prehrávania od otvorenia – kde ide čas procesora v slučke prehrávača
/// (riadok `FILM_TEPLO` KLÍČA) a prečo sa snímky z dekodéra zahodili. Časy merané monotónnymi hodinami okolo
/// volaní (`Instant`, pár desiatok ns na paket) – len súčty a najdlhšie jedno volanie.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PracaJadra {
    /// čítanie paketov z kontajnera (rozbor MKV/MP4/TS; pri zdroji zo siete vo vlákne len odobratie z fronty)
    pub demux_ns: u64,
    /// najdlhšie jedno čítanie paketu (dlhé = čakanie na zdroj alebo zámok)
    pub demux_najviac_ns: u64,
    pub paketov: u64,
    /// kontajner nemal paket, hoci súbor nekončí (zdroj zo siete ešte neposlal) – koľkokrát jadro chcelo a nedostalo
    pub bez_udajov: u64,
    /// dekódovanie zvuku (AC-3, AAC, …)
    pub dekodovanie_zvuku_ns: u64,
    /// prevod pre HDMI: zmiešanie na stereo alebo poradie kanálov a zaokrúhlenie (bez priechodu)
    pub prevod_zvuku_ns: u64,
    pub blokov_zvuku: u64,
    /// zahodené snímky: pred cieľom presného posunu, plná fronta čakajúcich, dvakrát to isté `id`, neznáme `id`
    pub zahodenych_pred_cielom: u64,
    pub zahodenych_plna_fronta: u64,
    pub zahodenych_dvojitych: u64,
    pub zahodenych_neznamych: u64,
}

/// Výsledok posunu.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Posunute {
    /// Čas, od ktorého sa číta (prvý kľúčový paket); pri presnom posune sa zobrazí a zahrá až od cieľa.
    pub cas_ns: i64,
    /// Čakajúce dekódované snímky – uvoľniť (dekodér treba vyprázdniť: prvý ďalší paket má `prerusenie`).
    pub uvolni: Vec<u64>,
}

/// Stav jadra pred výberom snímky, ktorý sa dá vrátiť (zobrazenie sa nepodarilo).
#[derive(Debug)]
struct ZalohaVyberu {
    zobraz: u64,
    pts: i64,
    nahradena: Option<u64>,
    prva_snimka: bool,
    sync: Synchronizacia,
}

#[derive(Debug)]
struct Video {
    index: usize,
    prevodnik: PrevodnikVidea,
    fronta: VecDeque<Paket>,
    bajtov: usize,
    /// `id` odoslaných paketov a ich čas zobrazenia (najviac `MAX_ODOSLANYCH`).
    odoslane: VecDeque<(u64, Option<i64>)>,
    /// Dekódované snímky čakajúce na obnovenie: (pts, id) vzostupne podľa pts.
    cakajuce: Vec<(i64, u64)>,
    zobrazena: Option<u64>,
}

#[derive(Debug)]
struct Zvuk {
    index: usize,
    stopa: Stopa,
    dekoder: Option<Box<dyn DekoderZvuku>>,
    prevodnik: PrevodnikZvuku,
    fronta: VecDeque<Paket>,
    bajtov: usize,
    blok: BlokZvuku,
    /// dekodér už dekódoval – ďalší paket s `prerusenie` (nespojitosť živého prúdu, nový článok Ogg, strata
    /// synchronizácie) ho vynuluje; prvý paket nie (pre-skip na začiatku toku zahodí dekodér sám)
    dekodoval: bool,
    /// H81: buffer bajtov pre ďalší blok HDMI – vrátený prehrávačom ([`Prehravanie::vrat_zvuk`]), bez alokácie
    volny: Vec<u8>,
    /// H111: blok za dierou v zvuku – čaká na svoj čas
    odlozeny: Option<ZvukHdmi>,
}

/// Paket zvolenej stopy titulkov (obrazové PGS a pod.) s časom zobrazenia v ns osi kontajnera.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaketTitulkov {
    pub pts_ns: Option<i64>,
    /// trvanie udalosti z kontajnera (textové titulky Matrosky – `BlockDuration`), ak ho udáva
    pub trvanie_ns: Option<i64>,
    pub data: Vec<u8>,
}

/// Stopa titulkov, ktorej pakety sa pri čítaní kontajnera odkladajú (číta ich prehrávač – OSD).
#[derive(Debug)]
struct Titulky {
    index: usize,
    zakladna: orchidea_jadro::Zlomok,
    fronta: VecDeque<PaketTitulkov>,
}

/// Najviac odložených paketov titulkov (staršie sa zahodia – prehrávač ich má odoberať v každom kole).
const MAX_PAKETOV_TITULKOV: usize = 512;

/// **H193:** posledné pakety všetkých stôp titulkov (aj nezvolených) – pri zapnutí stopy sa hneď použijú, titulok
/// sa ukáže od ďalšieho kola, nie až po pakete, ktorý jadro prečíta po voľbe. Ohraničené počtom aj bajtmi
/// (obrazové PGS majú desiatky kB na obrazovku).
const ZASOBA_TITULKOV: usize = 96;
const ZASOBA_TITULKOV_BAJTOV: usize = 4 << 20;

/// Dekodér HEVC/H.264 drží len niekoľko snímok; viac odoslaných `id` netreba pamätať.
const MAX_ODOSLANYCH: usize = 512;
/// Najviac čakajúcich dekódovaných snímok (dekodér ich viac nemá – CAPTURE buffery).
const MAX_CAKAJUCICH: usize = 64;
/// Ak dekodér obrazu do 2 s nevráti snímku, zvuk sa spustí aj tak.
const NAJDLHSIE_CAKANIE_NA_OBRAZ_NS: i64 = 2_000_000_000;

/// Jadro prehrávania jedného súboru.
#[derive(Debug)]
pub struct Prehravanie {
    k: Box<dyn Kontajner>,
    info: InfoPrehravania,
    video: Option<Video>,
    zvuk: Option<Zvuk>,
    /// zvolená stopa titulkov (pakety pre prehrávač)
    titulky: Option<Titulky>,
    /// H193: posledné pakety ostatných stôp titulkov (index stopy, paket) a ich bajty – [`ZASOBA_TITULKOV`]
    zasoba_titulkov: VecDeque<(usize, PaketTitulkov)>,
    zasoba_titulkov_bajtov: usize,
    max_fronta: usize,
    koniec_suboru: bool,
    hodiny: Option<HodinyPrehravania>,
    sync: Synchronizacia,
    pauza: bool,
    /// Presný posun: snímky a vzorky pred týmto časom sa nezobrazia ani nezahrajú.
    ciel_ns: Option<i64>,
    /// Po začiatku a po posune zvuk čaká na prvú dekódovanú snímku (inak by hodiny zo zvuku utiekli obrazu);
    /// poistka: najviac `NAJDLHSIE_CAKANIE_NA_OBRAZ_NS` podľa obnovení displeja.
    caka_na_obraz: bool,
    caka_od: Option<i64>,
    /// Prvá snímka po začiatku alebo posune sa ukáže hneď (ešte pred hodinami) – používateľ vidí cieľ posunu.
    prva_snimka: bool,
    /// Stav pred posledným výberom snímky – pre [`Prehravanie::vyber_neprijaty`].
    zaloha: Option<ZalohaVyberu>,
    stav: StavPrehravania,
    /// H81: práca jadra (časy, dôvody zahodenia snímok)
    praca: PracaJadra,
    /// H111: rámce zvuku odovzdané zariadeniu od začiatku alebo posunu (ako `MeranieZvuku::odovzdanych_ramcov`)
    odovzdanych_ramcov: u64,
    /// H111: posledný `dalsi_zvuk` nedostal paket (fronta zvuku prázdna, súbor nekončí) a odkedy (čas obnovenia)
    bez_paketu: bool,
    prazdna_od: Option<i64>,
    /// H111: čas posledného obnovenia displeja (cieľ dorovnania zvuku pri hladovaní)
    posledna_obnova: Option<i64>,
    hlad: Option<Hlad>,
    udalosti_zvuku: Vec<UdalostZvuku>,
    /// H111: čas zobrazenej snímky (hodiny pri hladovaní čakajú, keď ju prejdú a ďalšia nie je)
    zobrazena_pts: Option<i64>,
    /// **H349:** schopnosti výstupu a voľby zvuku z otvorenia – pre výmenu dekodéra zvuku za behu
    /// ([`Prehravanie::vymen_zvuk`]) tým istým postupom ako pri otvorení
    schopnosti: SchopnostiHdmi,
    volby_zvuku: VolbyZvuku,
    vonkajsi_dekoder_zvuku: Option<VonkajsiDekoderZvuku>,
    /// **H349:** dekodér zvuku sa vymenil, posun ešte nebol – pakety zvuku z kontajnera sa zahadzujú (môžu byť ešte
    /// zo starej stopy, nový dekodér by ich nepoznal); najbližší [`Prehravanie::posun`] príznak zruší
    zvuk_do_posunu: bool,
    /// H433: úprava zvuku pred prevodom na HDMI (432 Hz v LÝRE); predvolene žiadna – filmy sa nemenia
    uprava_zvuku: Option<Box<dyn crate::zvuk::UpravaZvuku>>,
    /// oneskorenie úpravy zvuku, s ktorým hodiny počítajú
    oneskorenie_upravy_ns: i64,
}

/// H81: nanosekundy od `od` (pre súčty v [`PracaJadra`]).
fn ns_od(od: std::time::Instant) -> u64 {
    od.elapsed().as_nanos().min(u64::MAX as u128) as u64
}

/// Kód jazyka na porovnanie: BCP 47 bez oblasti („sk-SK“ → „sk“), ISO 639-1 a 639-2/B → 639-2/T
/// (Matroska a MP4 používajú ISO 639-2 v oboch tvaroch, BCP 47 dvojpísmenové kódy).
fn jazyk_kod(j: &str) -> String {
    let j = j.split(['-', '_']).next().unwrap_or("").to_ascii_lowercase();
    const TABULKA: [(&str, &str, &str); 24] = [
        ("sk", "slo", "slk"),
        ("cs", "cze", "ces"),
        ("en", "eng", "eng"),
        ("de", "ger", "deu"),
        ("fr", "fre", "fra"),
        ("hu", "hun", "hun"),
        ("pl", "pol", "pol"),
        ("uk", "ukr", "ukr"),
        ("ru", "rus", "rus"),
        ("es", "spa", "spa"),
        ("it", "ita", "ita"),
        ("pt", "por", "por"),
        ("nl", "dut", "nld"),
        ("hr", "hrv", "hrv"),
        ("sl", "slv", "slv"),
        ("sr", "srp", "srp"),
        ("ro", "rum", "ron"),
        ("bg", "bul", "bul"),
        ("el", "gre", "ell"),
        ("tr", "tur", "tur"),
        ("sv", "swe", "swe"),
        ("fi", "fin", "fin"),
        ("ja", "jpn", "jpn"),
        ("zh", "chi", "zho"),
    ];
    TABULKA
        .iter()
        .find(|(a, b, t)| j == *a || j == *b || j == *t)
        .map_or(j.clone(), |(_, _, t)| (*t).to_string())
}

fn index_stopy(stopy: &[Stopa], druh: DruhStopy, zvolena: Option<usize>, jazyk: Option<&str>) -> Vec<usize> {
    if let Some(i) = zvolena {
        return if stopy.get(i).is_some_and(|s| s.druh == druh) { vec![i] } else { vec![] };
    }
    let mut kandidati: Vec<usize> = (0..stopy.len()).filter(|&i| stopy[i].druh == druh).collect();
    // poradie: jazyk, predvolená, poradie v súbore
    let jazyk = jazyk.map(jazyk_kod);
    kandidati.sort_by_key(|&i| {
        let s = &stopy[i];
        let zhoda = jazyk.as_ref().is_some_and(|j| s.jazyk.as_deref().is_some_and(|l| jazyk_kod(l) == *j));
        (!zhoda, !s.predvolena, i)
    });
    kandidati
}

impl Prehravanie {
    /// Otvorí prehrávanie kontajnera: vyberie video (ak ide do hardvérového dekodéra) a zvuk (dekodér alebo priechod
    /// podľa schopností HDMI). Chyba len vtedy, keď sa nedá prehrať nič.
    pub fn otvor(
        k: Box<dyn Kontajner>,
        schopnosti: &SchopnostiHdmi,
        volby: &VolbyPrehravania,
    ) -> Vysledok<Prehravanie> {
        let stopy = k.stopy().to_vec();
        let mut info = InfoPrehravania {
            format: k.format(),
            trvanie_ns: k.trvanie_ns(),
            zaciatok_ns: k.zaciatok_ns(),
            video: None,
            zvuk: None,
            chyba_zvuku: None,
            chyba_videa: None,
        };
        let mut video = None;
        for i in index_stopy(&stopy, DruhStopy::Video, volby.stopa_videa, None) {
            match PrevodnikVidea::novy(&stopy[i]) {
                Ok(p) => {
                    info.video = Some(InfoVidea { stopa: i, tok: p.tok(), parametre: stopy[i].video });
                    video = Some(Video {
                        index: i,
                        prevodnik: p,
                        fronta: VecDeque::new(),
                        bajtov: 0,
                        odoslane: VecDeque::new(),
                        cakajuce: Vec::new(),
                        zobrazena: None,
                    });
                    break;
                }
                Err(e) => {
                    info.chyba_videa.get_or_insert_with(|| e.to_string());
                }
            }
        }
        let mut zvuk = None;
        for i in index_stopy(&stopy, DruhStopy::Zvuk, volby.stopa_zvuku, volby.jazyk_zvuku.as_deref()) {
            let s = &stopy[i];
            let pokus = vystup_zvuku(s, schopnosti, volby.zvuk, volby.vonkajsi_dekoder_zvuku.as_ref());
            match pokus {
                Ok((prevodnik, dekoder)) => {
                    let p = dekoder.as_ref().map(|d| *d.parametre()).or(s.zvuk);
                    let (f, r) = p.map_or((48_000, crate::zvuk::RozlozenieKanalov::STEREO), |p| {
                        (p.frekvencia, p.rozlozenie)
                    });
                    info.zvuk = Some(InfoZvuku {
                        stopa: i,
                        kodek: s.kodek.clone(),
                        cesta: prevodnik.cesta(),
                        nastavenie: prevodnik.nastavenie().clone(),
                        zmiesane_v_dekoderi: prevodnik.zmiesava_dekoder(),
                        vlastny_dekoder: dekoder.is_some() && crate::zvuk::dekoduje_vlastny(&s.kodek),
                    });
                    info.chyba_zvuku = None;
                    zvuk = Some(Zvuk {
                        index: i,
                        stopa: s.clone(),
                        dekoder,
                        prevodnik,
                        fronta: VecDeque::new(),
                        bajtov: 0,
                        blok: BlokZvuku::f32(f, r),
                        dekodoval: false,
                        volny: Vec::new(),
                        odlozeny: None,
                    });
                    break;
                }
                Err(e) => {
                    info.chyba_zvuku.get_or_insert_with(|| format!("stopa {}: {e}", s.kodek.meno()));
                }
            }
        }
        let caka_na_obraz = video.is_some();
        let (ma_video, ma_zvuk) = (video.is_some(), zvuk.is_some());
        if video.is_none() && zvuk.is_none() {
            let dovod =
                info.chyba_zvuku.clone().or(info.chyba_videa.clone()).unwrap_or_else(|| "bez stôp".into());
            return Err(Chyba::MimoRozsahu(format!("súbor sa nedá prehrať: {dovod}")));
        }
        Ok(Prehravanie {
            k,
            info,
            video,
            zvuk,
            titulky: None,
            zasoba_titulkov: VecDeque::new(),
            zasoba_titulkov_bajtov: 0,
            max_fronta: volby.max_fronta_bajtov.max(1 << 20),
            koniec_suboru: false,
            hodiny: None,
            sync: Synchronizacia::nova(volby.oneskorenie_obrazu_ns),
            pauza: false,
            ciel_ns: None,
            caka_na_obraz,
            caka_od: None,
            prva_snimka: true,
            zaloha: None,
            // stopa, ktorá v súbore nie je (alebo nejde), je hneď na konci
            stav: StavPrehravania {
                koniec_videa: !ma_video,
                koniec_zvuku: !ma_zvuk,
                ..StavPrehravania::default()
            },
            praca: PracaJadra::default(),
            odovzdanych_ramcov: 0,
            bez_paketu: false,
            prazdna_od: None,
            posledna_obnova: None,
            hlad: None,
            udalosti_zvuku: Vec::new(),
            zobrazena_pts: None,
            schopnosti: schopnosti.clone(),
            volby_zvuku: volby.zvuk,
            vonkajsi_dekoder_zvuku: volby.vonkajsi_dekoder_zvuku.clone(),
            zvuk_do_posunu: false,
            uprava_zvuku: None,
            oneskorenie_upravy_ns: 0,
        })
    }

    /// **H349 – iná zvuková stopa bez nového prehrávača** (vlastník 21. 12.: Android na X96 pri prepnutí CZ AC-3 5.1
    /// → SK 2.0 stojí ¼ s, u nás nový prehrávač 2–4 s): nový dekodér zvuku a prevodník HDMI pre stopu `s` (iný
    /// kodek, počet kanálov, konfigurácia) tým istým postupom ako pri otvorení ([`vystup_zvuku`] so schopnosťami
    /// a voľbami z otvorenia). **Zariadenie zvuku sa neprenastavuje:** výmena sa urobí, len keď nová stopa potrebuje
    /// **to isté nastavenie výstupu** (formát, frekvencia, kanály, CA, stav kanála, priechod) – napr. AC-3 5.1 →
    /// AC-3 2.0 alebo AAC 2.0 pri výstupe stereo 48 kHz (zmiešanie do stereo). Inak `Err` a **nič sa nezmení**
    /// (prehrávač vráti `false`, hostiteľ spustí nový prehrávač ako doteraz).
    ///
    /// Po výmene sa pakety zvuku zahadzujú až do najbližšieho [`Prehravanie::posun`] – volajúci musí posun urobiť
    /// (prepnutie stopy v kontajneri ide vždy s posunom na tú istú polohu, H168).
    pub fn vymen_zvuk(&mut self, s: &Stopa) -> Result<(), String> {
        self.vymen_zvuk_s(s, false)
    }

    /// **H451 – iná zvuková stopa filmu IPTV cez HLS** (vlastník 25. 12.: „čeština AAC“ → „čeština E-AC-3“ sa
    /// neprepla): ako [`Prehravanie::vymen_zvuk`]; s `prisposobit` sa nová stopa, ktorá by potrebovala iné
    /// nastavenie výstupu (priechod E-AC-3, 5.1 namiesto stereo), skúsi **dekódovať a zmiešať do doterajšieho
    /// výstupu** (bez priechodu, potom aj stereo) – zariadenie zvuku sa ani tak neprenastavuje. Pakety zvuku sa po
    /// výmene zahadzujú do [`Prehravanie::prijimaj_zvuk`] (kontajner HLS najprv zahodí starý zvuk z fronty) alebo
    /// do posunu.
    pub fn vymen_zvuk_s(&mut self, s: &Stopa, prisposobit: bool) -> Result<(), String> {
        let Some(z) = self.zvuk.as_ref() else { return Err("bez_zvuku".into()) };
        if s.druh != DruhStopy::Zvuk {
            return Err("nie_zvuk".into());
        }
        if s.zakladna != z.stopa.zakladna {
            // fronta vlákna a jadro rátajú čas paketov zvukovej stopy podľa časovej základne z otvorenia
            return Err("ina_casova_zakladna".into());
        }
        let nastavenie = z.prevodnik.nastavenie();
        let mut pokusy = vec![(self.schopnosti.clone(), self.volby_zvuku)];
        if prisposobit {
            let bez_priechodu =
                SchopnostiHdmi { priechod_ac3: false, priechod_eac3: false, ..self.schopnosti.clone() };
            pokusy.push((bez_priechodu.clone(), self.volby_zvuku));
            pokusy.push((bez_priechodu, VolbyZvuku { stereo: true, ..self.volby_zvuku }));
        }
        let mut chyba = String::from("iny_vystup");
        let mut najdene = None;
        for (schopnosti, volby) in &pokusy {
            match vystup_zvuku(s, schopnosti, *volby, self.vonkajsi_dekoder_zvuku.as_ref()) {
                Ok((p, d)) if p.nastavenie() == nastavenie => {
                    najdene = Some((p, d));
                    break;
                }
                Ok(_) => chyba = "iny_vystup".into(),
                Err(e) => chyba = format!("dekoder({e})"),
            }
        }
        let Some((prevodnik, dekoder)) = najdene else { return Err(chyba) };
        let p = dekoder.as_ref().map(|d| *d.parametre()).or(s.zvuk);
        let (f, r) =
            p.map_or((48_000, crate::zvuk::RozlozenieKanalov::STEREO), |p| (p.frekvencia, p.rozlozenie));
        let vlastny = dekoder.is_some() && crate::zvuk::dekoduje_vlastny(&s.kodek);
        if let Some(i) = self.info.zvuk.as_mut() {
            i.kodek = s.kodek.clone();
            i.cesta = prevodnik.cesta();
            i.zmiesane_v_dekoderi = prevodnik.zmiesava_dekoder();
            i.vlastny_dekoder = vlastny;
        }
        let Some(z) = self.zvuk.as_mut() else { return Err("bez_zvuku".into()) };
        z.stopa = s.clone();
        z.dekoder = dekoder;
        z.prevodnik = prevodnik;
        z.fronta.clear();
        z.bajtov = 0;
        z.blok = BlokZvuku::f32(f, r);
        z.dekodoval = false;
        z.odlozeny = None;
        self.zvuk_do_posunu = true;
        Ok(())
    }

    /// **H451:** po [`Prehravanie::vymen_zvuk_s`] bez posunu – kontajner HLS už zahodil starý zvuk z fronty vlákna
    /// (ďalšie pakety zvuku sú z novej stopy), jadro ich znova prijíma.
    pub fn prijimaj_zvuk(&mut self) {
        self.zvuk_do_posunu = false;
    }

    /// **H349:** čaká sa na posun po výmene dekodéra zvuku ([`Prehravanie::vymen_zvuk`]).
    pub fn zvuk_caka_na_posun(&self) -> bool {
        self.zvuk_do_posunu
    }

    /// H118: rámce, pri ktorých obmedzovač zmiešania na stereo stlmil zvuk (špička by inak bola orezaná); 0 bez
    /// zmiešania.
    pub fn obmedzenych_ramcov_zvuku(&self) -> u64 {
        self.zvuk.as_ref().map_or(0, |z| z.prevodnik.obmedzenych_ramcov())
    }

    /// H332: hlasitosť posledného rámca zvuku podľa toku a uplatnené zosilnenie (AC-3, E-AC-3; inak `None`).
    pub fn hlasitost_toku_zvuku(&self) -> Option<crate::zvuk::HlasitostToku> {
        self.zvuk.as_ref().and_then(|z| z.dekoder.as_ref()).and_then(|d| d.hlasitost_toku())
    }

    pub fn info(&self) -> &InfoPrehravania {
        &self.info
    }

    /// Značky kontajnera (názov, interpret, obal …). Živý prúd ich môže meniť – Ogg z Icecastu pri každom novom
    /// článku (názov skladby); LÝRA ich porovná, keď paket zvuku nesie `prerusenie` alebo pri zobrazení času.
    pub fn znacky(&self) -> Option<&crate::znacky::Znacky> {
        self.k.znacky()
    }

    /// Číta pakety kontajnera, kým fronta žiadanej stopy nie je neprázdna. Pakety druhej stopy idú do jej fronty;
    /// ak by tá prerástla limit (zlé prekladanie v súbore), čítanie sa zastaví – druhá stopa sa najprv odoberie.
    fn napln(&mut self, chce_video: bool) -> Vysledok<()> {
        loop {
            let (moja, ina) = if chce_video {
                (self.video.as_ref().map(|v| v.fronta.len()), self.zvuk.as_ref().map(|z| z.bajtov))
            } else {
                (self.zvuk.as_ref().map(|z| z.fronta.len()), self.video.as_ref().map(|v| v.bajtov))
            };
            if moja.is_none_or(|n| n > 0) || self.koniec_suboru || ina.is_some_and(|b| b > self.max_fronta) {
                return Ok(());
            }
            let od = std::time::Instant::now();
            let paket = self.k.dalsi_paket();
            let trvanie = ns_od(od);
            self.praca.demux_ns += trvanie;
            self.praca.demux_najviac_ns = self.praca.demux_najviac_ns.max(trvanie);
            let Some(p) = paket? else {
                // živý prúd bez nových údajov nie je koniec – pokračuje sa pri ďalšej udalosti (nečaká sa)
                self.koniec_suboru = !self.k.caka_na_udaje();
                if !self.koniec_suboru {
                    self.praca.bez_udajov += 1;
                }
                return Ok(());
            };
            self.praca.paketov += 1;
            if let Some(v) = self.video.as_mut().filter(|v| v.index == p.stopa) {
                v.bajtov += p.data.len();
                v.fronta.push_back(p);
            } else if self.zvuk_do_posunu && self.zvuk.as_ref().is_some_and(|z| z.index == p.stopa) {
                // H349: po výmene dekodéra zvuku do posunu nič (paket môže byť ešte zo starej stopy)
            } else if let Some(z) = self.zvuk.as_mut().filter(|z| z.index == p.stopa) {
                z.bajtov += p.data.len();
                z.fronta.push_back(p);
            } else if let Some(t) = self.titulky.as_mut().filter(|t| t.index == p.stopa) {
                if t.fronta.len() >= MAX_PAKETOV_TITULKOV {
                    t.fronta.pop_front();
                }
                let pts_ns = p.pts.and_then(|x| crate::cas::na_ns(x, t.zakladna));
                let trvanie_ns = p.trvanie.and_then(|x| crate::cas::na_ns(x, t.zakladna));
                t.fronta.push_back(PaketTitulkov { pts_ns, trvanie_ns, data: p.data });
            } else if let Some(s) = self.k.stopy().get(p.stopa).filter(|s| s.druh == DruhStopy::Titulky) {
                // H193: nezvolená stopa titulkov – do malej zásoby (zapnutie stopy ju hneď použije)
                let pts_ns = p.pts.and_then(|x| crate::cas::na_ns(x, s.zakladna));
                let trvanie_ns = p.trvanie.and_then(|x| crate::cas::na_ns(x, s.zakladna));
                self.zasoba_titulkov_bajtov += p.data.len();
                self.zasoba_titulkov.push_back((p.stopa, PaketTitulkov { pts_ns, trvanie_ns, data: p.data }));
                while self.zasoba_titulkov.len() > ZASOBA_TITULKOV
                    || self.zasoba_titulkov_bajtov > ZASOBA_TITULKOV_BAJTOV
                {
                    let Some((_, z)) = self.zasoba_titulkov.pop_front() else { break };
                    self.zasoba_titulkov_bajtov -= z.data.len();
                }
            }
        }
    }

    /// Stopy kontajnera (index = poradie, ako ho používajú voľby a [`Prehravanie::vyber_titulky`]).
    pub fn stopy(&self) -> &[Stopa] {
        self.k.stopy()
    }

    /// Zvolí stopu titulkov, ktorej pakety sa budú odkladať pre prehrávač (`None` = žiadna). Vráti `false`, ak
    /// index nie je stopa titulkov. Odložené pakety predošlej stopy sa zahodia.
    ///
    /// **H193:** pakety novej stopy, ktoré kontajner prečítal pred voľbou (zásoba posledných paketov všetkých stôp
    /// titulkov), idú hneď do fronty – titulok, ktorý práve beží alebo príde o chvíľu, sa ukáže hneď. Pakety
    /// predošlej stopy idú späť do zásoby (prepnutie späť je tiež hneď).
    pub fn vyber_titulky(&mut self, index: Option<usize>) -> bool {
        if let Some(t) = self.titulky.take() {
            for p in t.fronta {
                self.zasoba_titulkov_bajtov += p.data.len();
                self.zasoba_titulkov.push_back((t.index, p));
            }
        }
        let Some(i) = index else { return true };
        let Some(s) = self.k.stopy().get(i).filter(|s| s.su_titulky()) else { return false };
        let mut fronta = VecDeque::new();
        let mut zvysok = VecDeque::new();
        for (j, p) in self.zasoba_titulkov.drain(..) {
            if j == i {
                self.zasoba_titulkov_bajtov -= p.data.len();
                fronta.push_back(p);
            } else {
                zvysok.push_back((j, p));
            }
        }
        self.zasoba_titulkov = zvysok;
        self.titulky = Some(Titulky { index: i, zakladna: s.zakladna, fronta });
        true
    }

    /// **H193:** index zvolenej stopy titulkov ([`Prehravanie::vyber_titulky`]).
    pub fn titulky_zvolene(&self) -> Option<usize> {
        self.titulky.as_ref().map(|t| t.index)
    }

    /// Odloží pakety zvolenej stopy titulkov, ktoré kontajner doteraz prečítal (číta ich video a zvuk dopredu).
    pub fn pakety_titulkov(&mut self) -> Vec<PaketTitulkov> {
        self.titulky.as_mut().map(|t| t.fronta.drain(..).collect()).unwrap_or_default()
    }

    /// Ďalší paket pre hardvérový dekodér (R5a); `None` = koniec videa alebo súbor nemá video (alebo čítanie čaká,
    /// kým sa odoberie zvuk – potom treba volať znova).
    pub fn dalsi_paket_videa(&mut self) -> Vysledok<Option<PaketVidea>> {
        self.napln(true)?;
        let Some(v) = self.video.as_mut() else { return Ok(None) };
        let Some(p) = v.fronta.pop_front() else {
            self.stav.koniec_videa = self.koniec_suboru;
            if self.koniec_suboru {
                self.caka_na_obraz = false;
            }
            return Ok(None);
        };
        v.bajtov -= p.data.len();
        match v.prevodnik.prevod(&p) {
            Ok(pv) => {
                if v.odoslane.len() >= MAX_ODOSLANYCH {
                    v.odoslane.pop_front();
                }
                v.odoslane.push_back((pv.id, pv.pts_ns));
                Ok(Some(pv))
            }
            Err(e) => {
                self.stav.chybnych_paketov_videa += 1;
                Err(e)
            }
        }
    }

    /// Dekodér vrátil snímku s časovou značkou `id` (z `PaketVidea::id`).
    pub fn snimka(&mut self, id: u64) -> PrijatieSnimky {
        let Some(v) = self.video.as_mut() else { return PrijatieSnimky::Zahod };
        let Some(pts) = v.odoslane.iter().find(|(i, _)| *i == id).map(|(_, t)| t.unwrap_or(i64::MIN)) else {
            self.stav.neznamych_snimok += 1;
            self.praca.zahodenych_neznamych += 1;
            return PrijatieSnimky::Zahod;
        };
        // pred cieľom presného posunu, plná fronta, alebo druhá snímka s tým istým `id` (dve polia v jednom pakete)
        // H81: dôvod do `PracaJadra` (X96 7. 12.: 693 zo 4062 zahodených pri pretáčaní – posun alebo výkon?)
        let dovod = if self.ciel_ns.is_some_and(|c| pts < c) {
            Some(&mut self.praca.zahodenych_pred_cielom)
        } else if v.cakajuce.len() >= MAX_CAKAJUCICH {
            Some(&mut self.praca.zahodenych_plna_fronta)
        } else if v.zobrazena == Some(id) || v.cakajuce.iter().any(|&(_, i)| i == id) {
            Some(&mut self.praca.zahodenych_dvojitych)
        } else {
            None
        };
        if let Some(n) = dovod {
            *n += 1;
            return PrijatieSnimky::Zahod;
        }
        let i = v.cakajuce.partition_point(|&(t, _)| t <= pts);
        v.cakajuce.insert(i, (pts, id));
        self.caka_na_obraz = false;
        PrijatieSnimky::Caka
    }

    /// **H433:** úprava zvuku pred prevodom na HDMI (preladenie LÝRY na 432 Hz – `lyra-ladenie`); `None` = žiadna.
    /// Platí pre zvuk PCM (pri priechode nespracovaného prúdu do TV sa nepoužije); blok ostane rovnako dlhý.
    pub fn nastav_upravu_zvuku(&mut self, mut u: Option<Box<dyn crate::zvuk::UpravaZvuku>>) {
        if let Some(x) = u.as_mut() {
            x.replaygain(self.k.znacky().and_then(|z| z.replaygain()).as_ref());
            if let Some(z) = self.zvuk.as_mut() {
                let max = self.schopnosti.max_bitov;
                z.prevodnik.po_uprave(if max == 0 { 24 } else { u32::from(max) });
            }
        }
        self.uprava_zvuku = u;
    }

    /// Úprava aj s rozpracovaným zvukom pre ďalšiu skladbu, ktorá ide bez medzery; táto potom hrá bez úpravy.
    pub fn vezmi_upravu_zvuku(&mut self) -> Option<Box<dyn crate::zvuk::UpravaZvuku>> {
        self.uprava_zvuku.take()
    }

    /// O koľko rámcov je zvuk za vstupom úpravy ([`crate::zvuk::UpravaZvuku::oneskorenie_ramcov`]).
    pub fn oneskorenie_upravy(&self) -> usize {
        self.uprava_zvuku.as_ref().map_or(0, |u| u.oneskorenie_ramcov())
    }

    /// Po konci súboru: posledný zvuk, ktorý úprava ešte drží. Raz; keď hneď nadväzuje ďalšia skladba, netreba.
    pub fn zvysok_upravy(&mut self) -> Vysledok<Option<ZvukHdmi>> {
        let (Some(u), Some(z)) = (self.uprava_zvuku.as_mut(), self.zvuk.as_mut()) else { return Ok(None) };
        let n = u.oneskorenie_ramcov();
        if n == 0 {
            return Ok(None);
        }
        z.blok.ramcov = n;
        z.blok.pts_ns = None;
        z.blok.vzorky = VzorkyZvuku::F32(vec![0.0; z.blok.kanalov() * n]);
        u.uprav(&mut z.blok);
        let mut data = std::mem::take(&mut z.volny);
        z.prevodnik.pcm_do(&z.blok, &mut data)?;
        Ok(Some(ZvukHdmi { data, ramcov: n, pts_ns: None }))
    }

    /// Je zapnutá úprava zvuku ([`Self::nastav_upravu_zvuku`])?
    pub fn ma_upravu_zvuku(&self) -> bool {
        self.uprava_zvuku.is_some()
    }

    /// Čo na konci filmu povie úprava zvuku do záznamu.
    pub fn zaznam_upravy(&self) -> Option<String> {
        self.uprava_zvuku.as_ref()?.zaznam()
    }

    /// **H351:** neskorú snímku pri obnove ≥ 2× snímkovej frekvencie (23,976 na 60 Hz) radšej o jedno obnovenie
    /// oneskoriť ako vynechať ([`crate::hodiny::Synchronizacia::nastav_odklad`]).
    pub fn nastav_odklad(&mut self, zapnuty: bool) {
        self.sync.nastav_odklad(zapnuty);
    }

    /// **H351:** počet dekódovaných snímok čakajúcich na zobrazenie (bez zobrazenej) – zásoba pred obnovením.
    pub fn cakajucich_snimok(&self) -> usize {
        self.video.as_ref().map_or(0, |v| v.cakajuce.len())
    }

    /// Obnovenie displeja: ktorú snímku zobraziť (L6 – `Synchronizacia`).
    pub fn obnova(&mut self, o: Obnova) -> VyberSnimky {
        if self.video.is_none() {
            return VyberSnimky::default();
        }
        self.posledna_obnova = Some(o.monotonny_ns);
        self.kontrola_hladu(o.monotonny_ns);
        let Some(v) = self.video.as_mut() else { return VyberSnimky::default() };
        if self.caka_na_obraz {
            let od = *self.caka_od.get_or_insert(o.monotonny_ns);
            if o.monotonny_ns.saturating_sub(od) > NAJDLHSIE_CAKANIE_NA_OBRAZ_NS {
                self.caka_na_obraz = false;
            }
        }
        if self.hodiny.is_none() && self.zvuk.is_none() {
            // bez zvuku: monotónne hodiny od prvej snímky
            if let Some(&(pts, _)) = v.cakajuce.first() {
                let mut h = HodinyPrehravania::monotonne(pts, o.monotonny_ns);
                // H118: posun počas pauzy – hodiny stoja až do pokračovania
                if self.pauza {
                    h.pauza(o.monotonny_ns);
                }
                self.hodiny = Some(h);
            }
        }
        let Some(h) = self.hodiny.as_ref() else {
            // hodiny ešte nebežia (zvuk sa spúšťa): prvá snímka sa ukáže hneď, ďalšie čakajú na hodiny
            if self.prva_snimka
                && let Some(&(pts, id)) = v.cakajuce.first()
            {
                v.cakajuce.remove(0);
                self.prva_snimka = false;
                self.zobrazena_pts = Some(pts);
                let nahradena = v.zobrazena.replace(id);
                self.zaloha = Some(ZalohaVyberu {
                    zobraz: id,
                    pts,
                    nahradena,
                    prva_snimka: true,
                    sync: self.sync.clone(),
                });
                return VyberSnimky { zobraz: Some(id), vynechane: Vec::new(), nahradena };
            }
            return VyberSnimky::default();
        };
        if self.pauza {
            return VyberSnimky::default();
        }
        let fronta: Vec<i64> = v.cakajuce.iter().map(|&(t, _)| t).collect();
        let pred = self.sync.clone();
        let r = self.sync.obnova(h, o, &fronta);
        let Some(i) = r.zobraz else { return VyberSnimky::default() };
        let prva_snimka = std::mem::replace(&mut self.prva_snimka, false);
        let vybrane: Vec<(i64, u64)> = v.cakajuce.drain(..=i).collect();
        let (vynechane, zobraz) = vybrane.split_at(r.vynechat.min(vybrane.len() - 1));
        let (pts, id) = zobraz[0];
        self.zobrazena_pts = Some(pts);
        let nahradena = v.zobrazena.replace(id);
        self.zaloha = Some(ZalohaVyberu { zobraz: id, pts, nahradena, prva_snimka, sync: pred });
        VyberSnimky { zobraz: Some(id), vynechane: vynechane.iter().map(|&(_, id)| id).collect(), nahradena }
    }

    /// Krok o snímku pri pozastavení (30. 12. 2026): najbližšia čakajúca snímka bez ohľadu na hodiny. Tie sa nemenia,
    /// pred pokračovaním preto treba posun na jej čas. Neprijatú snímku vráti [`Prehravanie::vyber_neprijaty`].
    pub fn krok_vpred(&mut self) -> VyberSnimky {
        let Some(v) = self.video.as_mut().filter(|v| !v.cakajuce.is_empty()) else {
            return VyberSnimky::default();
        };
        let (pts, id) = v.cakajuce.remove(0);
        self.zobrazena_pts = Some(pts);
        let prva_snimka = std::mem::replace(&mut self.prva_snimka, false);
        let nahradena = v.zobrazena.replace(id);
        self.zaloha = Some(ZalohaVyberu { zobraz: id, pts, nahradena, prva_snimka, sync: self.sync.clone() });
        VyberSnimky { zobraz: Some(id), vynechane: Vec::new(), nahradena }
    }

    /// Zobrazenie posledného výberu z [`Prehravanie::obnova`] sa **nepodarilo** (prepnutie zlyhalo, snímka nemá
    /// rámec displeja, alebo predošlé prepnutie ešte nie je dokončené): stav jadra sa vráti ako pred výberom –
    /// `zobraz` sa vráti medzi čakajúce snímky (systém ju ďalej drží a dostane ju znova), `nahradena` ostane
    /// zobrazená (systém ju neuvoľní), hodiny a štatistika synchronizácie ako pred výberom. `vynechane` systém
    /// uvoľní aj tak (tie sa už nezobrazia). Vráti `false`, ak `vyber` nie je posledný výber s `zobraz` (nič sa
    /// nezmení) – napríklad po posune alebo pri výbere bez novej snímky.
    pub fn vyber_neprijaty(&mut self, vyber: &VyberSnimky) -> bool {
        let Some(v) = self.video.as_mut() else { return false };
        let sedi = self
            .zaloha
            .as_ref()
            .is_some_and(|z| vyber.zobraz == Some(z.zobraz) && vyber.nahradena == z.nahradena);
        if !sedi || v.zobrazena != vyber.zobraz {
            return false;
        }
        let Some(z) = self.zaloha.take() else { return false };
        v.zobrazena = z.nahradena;
        let i = v.cakajuce.partition_point(|&(t, _)| t <= z.pts);
        v.cakajuce.insert(i, (z.pts, z.zobraz));
        self.prva_snimka = z.prva_snimka;
        self.sync = z.sync;
        true
    }

    /// Ďalší blok zvuku pre zariadenie HDMI (R5b); `None` = koniec zvuku (alebo čítanie čaká na odobratie videa).
    /// Pri priechode E-AC-3 sa pakety zbierajú do dávok po 6 blokoch – vráti sa až celá dávka.
    pub fn dalsi_zvuk(&mut self) -> Vysledok<Option<ZvukHdmi>> {
        if self.caka_na_obraz && self.video.is_some() {
            return Ok(None);
        }
        // H111: hladovanie a hodiny stoja (nie je ani obraz) – zvuk počká, začne spolu s obrazom
        if !self.pauza && self.hodiny.as_ref().is_some_and(|h| h.rezim() == RezimHodin::Hlad && h.stoji()) {
            return Ok(None);
        }
        // H111: blok za dierou v zvuku čaká na svoj čas
        if let Some(b) = self.zvuk.as_mut().and_then(|z| z.odlozeny.take()) {
            if !self.na_rade(&b, true) {
                if let Some(z) = self.zvuk.as_mut() {
                    z.odlozeny = Some(b);
                }
                return Ok(None);
            }
            return Ok(Some(self.odovzdaj(b)));
        }
        // H111: zvuk hladuje – čo je pred hodinami, sa zahodí (ako pred cieľom presného posunu)
        let ciel_hladu = self.ciel_hladu();
        let orez_do = match (self.ciel_ns, ciel_hladu) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
        loop {
            self.napln(false)?;
            let Some(z) = self.zvuk.as_mut() else { return Ok(None) };
            let Some(p) = z.fronta.pop_front() else {
                self.stav.koniec_zvuku = self.koniec_suboru;
                self.bez_paketu = !self.koniec_suboru;
                return Ok(None);
            };
            z.bajtov -= p.data.len();
            let von = match z.dekoder.as_mut() {
                None => match z.prevodnik.priechod(&p) {
                    Ok(v) => v,
                    Err(_) => {
                        self.stav.chybnych_paketov_zvuku += 1;
                        continue;
                    }
                },
                Some(d) => {
                    if p.prerusenie && z.dekodoval {
                        d.reset();
                    }
                    z.dekodoval = true;
                    let od = std::time::Instant::now();
                    let dekodovane = d.dekoduj(&p, &mut z.blok);
                    self.praca.dekodovanie_zvuku_ns += ns_od(od);
                    if dekodovane.is_err() {
                        self.stav.chybnych_paketov_zvuku += 1;
                        // H233: odmietnutý rámec AC-3/E-AC-3 (napr. ECPL) – ticho jeho dĺžky namiesto vynechania:
                        // hodiny zo zvuku idú ďalej, obraz neodbehne od zvuku a film so samými odmietnutými rámcami
                        // nestojí na prvej snímke (iné kodeky ako doteraz – paket sa vynechá)
                        let Some(n) = ramcov_ac3(&z.stopa.kodek, &p.data) else { continue };
                        let par = *d.parametre();
                        let mut v = match std::mem::replace(&mut z.blok.vzorky, VzorkyZvuku::F32(Vec::new()))
                        {
                            VzorkyZvuku::F32(v) => v,
                            VzorkyZvuku::Cele { .. } => Vec::new(),
                        };
                        v.clear();
                        v.resize(par.kanalov as usize * n, 0.0);
                        z.blok.frekvencia = par.frekvencia;
                        z.blok.rozlozenie = par.rozlozenie;
                        z.blok.ramcov = n;
                        z.blok.vzorky = VzorkyZvuku::F32(v);
                        orez(&mut z.blok, p.orezat_zaciatok as usize, p.orezat_koniec as usize);
                    }
                    // čas prvej vzorky po orezaní začiatku (dekodér orezanie už uplatnil)
                    let f = z.blok.frekvencia.max(1) as i64;
                    z.blok.pts_ns = p
                        .pts
                        .and_then(|t| na_ns(t, z.stopa.zakladna))
                        .map(|t| t + p.orezat_zaciatok as i64 * 1_000_000_000 / f);
                    if let (Some(h), Some(t)) =
                        (self.hlad.as_mut().filter(|_| ciel_hladu.is_some()), z.blok.pts_ns)
                    {
                        h.prvy_pts.get_or_insert(t);
                    }
                    if let (Some(c), Some(t)) = (orez_do, z.blok.pts_ns)
                        && t < c
                    {
                        let zahod = ((c - t) as u128 * f as u128).div_ceil(1_000_000_000) as usize;
                        let n = z.blok.ramcov;
                        orez(&mut z.blok, zahod.min(n), 0);
                    }
                    if z.blok.ramcov == 0 {
                        continue;
                    }
                    // H433: úprava zvuku (432 Hz v LÝRE) – blok ostane rovnako dlhý, čas prvej vzorky sa nemení
                    let mut oneskorenie = 0;
                    if let Some(u) = self.uprava_zvuku.as_mut().and_then(|u| u.treba().then_some(u)) {
                        crate::zvuk::na_plavajuce(&mut z.blok);
                        u.uprav(&mut z.blok);
                        oneskorenie = u.oneskorenie_ns();
                    }
                    // oneskorený zvuk: prvá vzorka bloku je v skutočnosti staršia, obraz na ňu počká
                    z.blok.pts_ns = z.blok.pts_ns.map(|t| t - oneskorenie);
                    let zmena = std::mem::replace(&mut self.oneskorenie_upravy_ns, oneskorenie) - oneskorenie;
                    if let Some(h) = self.hodiny.as_mut().filter(|_| zmena != 0) {
                        h.posun_zvuk(zmena);
                    }
                    // H81: buffer vrátený prehrávačom ([`Prehravanie::vrat_zvuk`]) – bez alokácie v slučke
                    let od = std::time::Instant::now();
                    let mut data = std::mem::take(&mut z.volny);
                    z.prevodnik.pcm_do(&z.blok, &mut data)?;
                    self.praca.prevod_zvuku_ns += ns_od(od);
                    self.praca.blokov_zvuku += 1;
                    ZvukHdmi { data, ramcov: z.blok.ramcov, pts_ns: z.blok.pts_ns }
                }
            };
            if von.ramcov == 0 {
                continue;
            }
            // priechod: dávky pred cieľom presného posunu (H111: pred hodinami pri hladovaní) sa nezahrajú
            if z.dekoder.is_none() {
                if let (Some(h), Some(t)) = (self.hlad.as_mut().filter(|_| ciel_hladu.is_some()), von.pts_ns)
                {
                    h.prvy_pts.get_or_insert(t);
                }
                if orez_do.zip(von.pts_ns).is_some_and(|(c, t)| t < c) {
                    continue;
                }
            }
            if self.hodiny.is_none() {
                let mut h =
                    HodinyPrehravania::zo_zvuku(z.prevodnik.nastavenie().frekvencia, von.pts_ns.unwrap_or(0));
                // H118: posun počas pauzy – nové hodiny stoja až do pokračovania (inak by bežali počas pauzy
                // a po pokračovaní by obraz preskakoval; čas pri čakaní na meranie nie je potrebný)
                if self.pauza {
                    h.pauza(0);
                }
                self.hodiny = Some(h);
            }
            // H111: diera v zvuku – blok ďaleko za koncom odovzdaného zvuku čaká na svoj čas (obraz ide ďalej)
            if !self.na_rade(&von, false) {
                if let Some(z) = self.zvuk.as_mut() {
                    z.odlozeny = Some(von);
                }
                return Ok(None);
            }
            return Ok(Some(self.odovzdaj(von)));
        }
    }

    /// H111: cieľ dorovnania zvuku – čas hodín pri poslednom obnovení displeja, keď zvuk hladuje.
    fn ciel_hladu(&self) -> Option<i64> {
        let h = self.hodiny.as_ref().filter(|h| h.rezim() == RezimHodin::Hlad)?;
        h.cas_ns(self.posledna_obnova?)
    }

    /// H111: blok `b` smie do zariadenia – nie je za dierou v zvuku (čas ďalej ako [`PRAH_DIERY_NS`] za koncom
    /// odovzdaného zvuku, pri hladovaní za hodinami; najviac [`NAJDLHSIA_DIERA_NS`] – väčší skok je nespojitosť).
    /// Odložený blok (`odlozeny`) ide, až keď zariadenie dohralo a hodiny dobehli jeho čas – zaznie načas.
    fn na_rade(&self, b: &ZvukHdmi, odlozeny: bool) -> bool {
        let (Some(h), Some(pts), Some(_)) = (self.hodiny.as_ref(), b.pts_ns, self.video.as_ref()) else {
            return true;
        };
        let ocakavany = match h.rezim() {
            RezimHodin::Zvuk | RezimHodin::Prevzatie => h.koniec_ns(self.odovzdanych_ramcov),
            RezimHodin::Hlad => match self.ciel_hladu() {
                Some(c) => c,
                None => return true,
            },
            RezimHodin::Caka | RezimHodin::Monotonne => return true,
        };
        let diera = pts.saturating_sub(ocakavany);
        if diera > NAJDLHSIA_DIERA_NS {
            return true;
        }
        if odlozeny {
            return h.rezim() == RezimHodin::Hlad && diera <= 0;
        }
        diera <= PRAH_DIERY_NS
    }

    /// Blok ide do zariadenia: rámce sa započítajú; po hladovaní je jeho prvý rámec nová kotva hodín (H111).
    fn odovzdaj(&mut self, b: ZvukHdmi) -> ZvukHdmi {
        self.bez_paketu = false;
        let ciel = self.ciel_hladu();
        if let Some(h) = self.hodiny.as_mut()
            && h.rezim() == RezimHodin::Hlad
        {
            let zaciatok = b.pts_ns.or(ciel).unwrap_or_else(|| h.koniec_ns(self.odovzdanych_ramcov));
            h.znova_zvuk(zaciatok, self.odovzdanych_ramcov);
            if let Some(hl) = self.hlad.as_mut()
                && let Some(prvy) = hl.prvy_pts.take()
            {
                hl.zahodene_ns += zaciatok.saturating_sub(prvy).max(0);
            }
        }
        self.odovzdanych_ramcov += b.ramcov as u64;
        b
    }

    /// H111: pri obnovení displeja – zariadenie dohralo všetko, čo dostalo, a ďalší zvuk nie je (fronta prázdna
    /// alebo blok za dierou) → hodiny monotónne (len s videom, mimo pauzy, pred koncom zvuku). Pri hladovaní hodiny
    /// počkajú, keď nemá čo ukázať ani obraz, a idú ďalej s novou snímkou alebo so zvukom.
    fn kontrola_hladu(&mut self, t: i64) {
        let (Some(z), Some(v)) = (self.zvuk.as_ref(), self.video.as_ref()) else { return };
        if self.bez_paketu {
            self.prazdna_od.get_or_insert(t);
        } else {
            self.prazdna_od = None;
        }
        let Some(h) = self.hodiny.as_mut().filter(|_| !self.pauza) else { return };
        // hodiny stoja (nebol ani obraz): ďalej s prvou čakajúcou snímkou; zvuk, ktorý už je, čaká s nimi (začnú
        // spolu), najviac ZVUK_BEZ_OBRAZU_NS – potom ide sám
        if h.stoji() {
            let zvuk_je = !z.fronta.is_empty() || z.odlozeny.is_some();
            let zvuk_od = self.hlad.as_mut().and_then(|hl| {
                if !zvuk_je {
                    hl.zvuk_caka_od = None;
                }
                zvuk_je.then(|| *hl.zvuk_caka_od.get_or_insert(t))
            });
            let zvuk_sam = zvuk_od.is_some_and(|od| t.saturating_sub(od) >= ZVUK_BEZ_OBRAZU_NS);
            if !v.cakajuce.is_empty() || zvuk_sam || h.rezim() != RezimHodin::Hlad {
                h.pokracuj(t);
                if let Some(hl) = self.hlad.as_mut() {
                    if let Some(od) = hl.stoji_od.take() {
                        hl.stalo_ns += t.saturating_sub(od);
                    }
                    hl.zvuk_caka_od = None;
                }
            }
            return;
        }
        // hodiny idú (napr. pokračovanie po pauze používateľa počas státia) – státie skončilo
        if let Some(hl) = self.hlad.as_mut()
            && let Some(od) = hl.stoji_od.take()
        {
            hl.stalo_ns += t.saturating_sub(od);
            hl.zvuk_caka_od = None;
        }
        let diera = z.odlozeny.is_some();
        if !self.stav.koniec_zvuku
            && (self.bez_paketu || diera)
            && matches!(h.rezim(), RezimHodin::Zvuk | RezimHodin::Prevzatie)
            && let Some(c) = h.cas_ns(t)
            && c >= h.koniec_ns(self.odovzdanych_ramcov)
            && h.zacni_hlad(t)
            // z prevzatia späť do hladu: tá istá epizóda (zvuk prišiel len na chvíľu)
            && self.hlad.is_none()
        {
            self.hlad = Some(Hlad {
                od: t,
                prvy_pts: None,
                zahodene_ns: 0,
                stoji_od: None,
                stalo_ns: 0,
                zvuk_caka_od: None,
            });
            let prazdna_ns = self.prazdna_od.map_or(0, |p| t.saturating_sub(p));
            self.udalosti_zvuku.push(UdalostZvuku::Hladuje { prazdna_ns, cas_ns: c });
        }
        // hladuje a ani obraz nemá čo ukázať (hodiny prešli zobrazenú snímku): hodiny počkajú – nič sa nepreskočí
        if h.rezim() == RezimHodin::Hlad
            && v.cakajuce.is_empty()
            && let (Some(c), Some(p)) = (h.cas_ns(t), self.zobrazena_pts)
            && c >= p.saturating_add(STOJ_NS)
        {
            h.pauza(t);
            if let Some(hl) = self.hlad.as_mut() {
                hl.stoji_od = Some(t);
            }
        }
    }

    /// H111: prechody hladovania zvuku od posledného volania (pre riadky denníka).
    pub fn udalosti_zvuku(&mut self) -> Vec<UdalostZvuku> {
        std::mem::take(&mut self.udalosti_zvuku)
    }

    /// H81: bajty bloku z [`Prehravanie::dalsi_zvuk`], ktoré sú už v zariadení – pamäť sa použije pre ďalší blok
    /// (pri stálom formáte bez alokácie). Nevrátený buffer nevadí (ďalší blok si pamäť vypýta).
    pub fn vrat_zvuk(&mut self, data: Vec<u8>) {
        if let Some(z) = self.zvuk.as_mut()
            && data.capacity() > z.volny.capacity()
        {
            z.volny = data;
        }
    }

    /// H81: práca jadra od otvorenia (časy čítania kontajnera a zvuku, dôvody zahodenia snímok).
    pub fn praca(&self) -> PracaJadra {
        self.praca
    }

    /// Meranie zvukového zariadenia (R5c) – rámce od začiatku prehrávania alebo od posledného posunu.
    pub fn meranie_zvuku(&mut self, m: MeranieZvuku) {
        if let Some(h) = self.hodiny.as_mut()
            && self.zvuk.is_some()
        {
            h.meranie(&m);
            // H111: hodiny prevzali zvuk po hladovaní
            if let Some(odchylka_ns) = h.vezmi_prevzatie()
                && h.rezim() == RezimHodin::Zvuk
            {
                let hl = self.hlad.take();
                self.udalosti_zvuku.push(UdalostZvuku::Obnoveny {
                    po_ns: hl.map_or(0, |hl| m.monotonny_ns.saturating_sub(hl.od)),
                    zahodene_ns: hl.map_or(0, |hl| hl.zahodene_ns),
                    stalo_ns: hl.map_or(0, |hl| hl.stalo_ns),
                    odchylka_ns,
                });
            }
        }
    }

    pub fn pauza(&mut self, t: i64) {
        self.pauza = true;
        if let Some(h) = self.hodiny.as_mut() {
            h.pauza(t);
        }
    }

    pub fn pokracuj(&mut self, t: i64) {
        self.pauza = false;
        if let Some(h) = self.hodiny.as_mut() {
            h.pokracuj(t);
        }
    }

    /// Zmení [`VolbyPrehravania::oneskorenie_obrazu_ns`] počas prehrávania – posun zvuku, ktorý si zvolí človek.
    pub fn nastav_oneskorenie_obrazu(&mut self, ns: i64) {
        self.sync.oneskorenie_obrazu_ns = ns;
    }

    /// Posun na `ciel_ns` (časová os média). Systém potom vyprázdni dekodér videa (prvý ďalší paket má
    /// `prerusenie`) a zariadenie zvuku (zahodí nezahraté rámce; ďalšie merania rátajú rámce od nuly).
    pub fn posun(&mut self, ciel_ns: i64, sposob: Posun) -> Vysledok<Posunute> {
        let r = self.k.posun(ciel_ns, sposob);
        // H349: aj pri chybe posunu – radšej zvuk novým dekodérom ako ticho do konca filmu
        self.zvuk_do_posunu = false;
        let cas = r?;
        self.koniec_suboru = false;
        self.stav.koniec_videa = self.video.is_none();
        self.stav.koniec_zvuku = self.zvuk.is_none();
        // H195: pretáčanie – od kľúča, najskôr 1 s pred cieľom (H196 D4: vedúce snímky otvoreného GOP nie)
        self.ciel_ns = match sposob {
            Posun::Presny => Some(ciel_ns),
            Posun::KlucBlizko => Some(crate::kontajner::prah_kluca_blizko(ciel_ns, cas)),
            Posun::KlucovyPred => None,
        };
        self.sync.prerusenie();
        self.zaloha = None;
        self.caka_na_obraz = self.video.is_some();
        self.caka_od = None;
        self.prva_snimka = true;
        // nové hodiny: zo zvuku z prvého bloku po posune, bez zvuku od prvej snímky
        self.hodiny = None;
        // H111: zariadenie sa vyprázdni (rámce od nuly), hladovanie a odložený blok preč
        self.odovzdanych_ramcov = 0;
        self.bez_paketu = false;
        self.prazdna_od = None;
        self.hlad = None;
        self.zobrazena_pts = None;
        let mut uvolni = Vec::new();
        if let Some(v) = self.video.as_mut() {
            v.fronta.clear();
            v.bajtov = 0;
            v.odoslane.clear();
            v.prevodnik.prerusenie();
            uvolni.extend(v.cakajuce.drain(..).map(|(_, id)| id));
        }
        if let Some(t) = self.titulky.as_mut() {
            t.fronta.clear();
        }
        self.zasoba_titulkov.clear();
        self.zasoba_titulkov_bajtov = 0;
        if let Some(z) = self.zvuk.as_mut() {
            z.fronta.clear();
            z.bajtov = 0;
            z.odlozeny = None;
            z.prevodnik.prerusenie();
            if let Some(d) = z.dekoder.as_mut() {
                d.reset();
            }
        }
        if let Some(u) = self.uprava_zvuku.as_mut() {
            u.prerusenie();
        }
        Ok(Posunute { cas_ns: cas, uvolni })
    }

    /// **B 26. 12. 2026 (pretáčanie zo siete):** od akého času sa po poslednom posune zobrazujú snímky (a hrá zvuk)
    /// – `None` = od prvej snímky ([`Posun::KlucovyPred`]).
    pub fn prah_posunu(&self) -> Option<i64> {
        self.ciel_ns
    }

    /// **B 26. 12. 2026 (pretáčanie zo siete):** zmena prahu posledného posunu – volá sa hneď po
    /// [`Prehravanie::posun`] (pred ďalším paketom a blokom zvuku), alebo pri prvom kľúčovom pakete obrazu po posune
    /// len **zvýšenie** na čas kľúča (vedúce snímky otvorenej skupiny pred kľúčom sa nezobrazia – H196 D4).
    pub fn nastav_prah_posunu(&mut self, prah: Option<i64>) {
        self.ciel_ns = prah;
    }

    /// H74 (A, 7. 12. 2026): obraz odznova **bez posunu kontajnera** – systém reštartuje dekodér videa (živý prúd
    /// bez obrazu niekoľko sekúnd po štarte). Čakajúce snímky sa zahodia (vráti ich `id` – systém ich vráti
    /// dekodéru), odoslané pakety sa zabudnú, prvá ďalšia snímka sa ukáže ako po štarte. Zobrazená snímka ostáva,
    /// kým ju ďalšia nenahradí; hodiny a zvuk bežia ďalej.
    pub fn znova_obraz(&mut self) -> Vec<u64> {
        let Some(v) = self.video.as_mut() else { return Vec::new() };
        v.odoslane.clear();
        self.zaloha = None;
        self.prva_snimka = true;
        v.cakajuce.drain(..).map(|(_, id)| id).collect()
    }

    /// Stav v okamihu `t` (monotónny čas systému, ns).
    pub fn stav(&self, t: i64) -> StavPrehravania {
        let mut s = self.stav;
        s.cas_ns = self.hodiny.as_ref().and_then(|h| h.cas_ns(t));
        s.pauza = self.pauza;
        s.synchronizacia = *self.sync.statistika();
        s.skokov_hodin = self.hodiny.as_ref().map_or(0, |h| h.skokov());
        s.caka_na_udaje = self.k.caka_na_udaje();
        s.zvuk_hladuje = self.hlad.is_some();
        s
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::cas::zakladna_z_frekvencie;
    use crate::r5::FormatVzoriekHdmi;
    use crate::stopa::{CisloPcm, ParametreZvuku, PopisPcm, PoradieBajtov};
    use crate::zvuk::RozlozenieKanalov;
    use orchidea_jadro::Zlomok;

    /// Syntetický kontajner: H.264 24000/1001 snímok/s (čas v ms) a PCM 48 kHz stereo po 1024 rámcoch, prekladané
    /// v poradí času ako v skutočnom súbore. Obsah snímky nesie jej poradové číslo.
    #[derive(Debug)]
    struct Umely {
        stopy: Vec<Stopa>,
        pakety: Vec<Paket>,
        i: usize,
        /// H111: živý prúd – čas simulácie a čas príchodu každého paketu (pakety sú v poradí príchodu)
        zivy: Option<(std::rc::Rc<std::cell::Cell<i64>>, Vec<i64>)>,
    }

    const SNIMOK: i64 = 240;
    const RAMCOV_ZVUKU: i64 = 1024;

    fn ns_snimky(n: i64) -> i64 {
        n * 1_001_000_000_000 / 24_000
    }

    impl Umely {
        fn novy(so_zvukom: bool, s_videom: bool) -> Umely {
            let mut v = Stopa::nova(1, Kodek::H264, Zlomok::novy(1, 1_000_000_000).unwrap());
            v.predvolena = true;
            let mut z = Stopa::nova(
                2,
                Kodek::Pcm(PopisPcm {
                    bitov: 16,
                    bajtov: 2,
                    poradie: PoradieBajtov::MaloKoncove,
                    cislo: CisloPcm::SoZnamienkom,
                }),
                zakladna_z_frekvencie(48_000).unwrap(),
            );
            z.zvuk = Some(ParametreZvuku {
                frekvencia: 48_000,
                kanalov: 2,
                rozlozenie: RozlozenieKanalov::STEREO,
                bitov: Some(16),
            });
            let mut stopy = Vec::new();
            let (iv, iz) = match (s_videom, so_zvukom) {
                (true, true) => (0, 1),
                (true, false) => (0, usize::MAX),
                _ => (usize::MAX, 0),
            };
            if s_videom {
                stopy.push(v);
            }
            if so_zvukom {
                stopy.push(z);
            }
            let mut pakety = Vec::new();
            let koniec = ns_snimky(SNIMOK);
            let (mut n, mut a) = (0i64, 0i64);
            loop {
                let tv = if s_videom && n < SNIMOK { ns_snimky(n) } else { i64::MAX };
                let ta = if so_zvukom && a * RAMCOV_ZVUKU * 1_000_000_000 / 48_000 < koniec {
                    a * RAMCOV_ZVUKU * 1_000_000_000 / 48_000
                } else {
                    i64::MAX
                };
                if tv == i64::MAX && ta == i64::MAX {
                    break;
                }
                if tv <= ta {
                    let mut d = vec![0, 0, 0, 1, 0x65];
                    d.extend_from_slice(&(n as u32).to_be_bytes());
                    pakety.push(paket(iv, d, tv, n % 24 == 0));
                    n += 1;
                } else {
                    // zvuk: rampa – hodnota vzorky = číslo rámca mod 30 000 (kontrola súvislosti)
                    let mut d = Vec::new();
                    for r in 0..RAMCOV_ZVUKU {
                        let x = (((a * RAMCOV_ZVUKU + r) % 30_000) as i16).to_le_bytes();
                        d.extend_from_slice(&x);
                        d.extend_from_slice(&x);
                    }
                    pakety.push(paket(iz, d, a * RAMCOV_ZVUKU, true));
                    a += 1;
                }
            }
            Umely { stopy, pakety, i: 0, zivy: None }
        }

        /// Čas paketu na osi média (video v ns, zvuk v rámcoch 48 kHz).
        fn ns_paketu(&self, p: &Paket) -> i64 {
            if self.stopy[p.stopa].druh == DruhStopy::Video {
                p.pts.unwrap()
            } else {
                p.pts.unwrap() * 1_000_000_000 / 48_000
            }
        }

        /// H111: zvuk s časom v `[od, do)` vypadne zo súboru (obraz v tom čase má).
        fn bez_zvuku(mut self, od: i64, po: i64) -> Umely {
            let pakety = std::mem::take(&mut self.pakety);
            self.pakety = pakety
                .into_iter()
                .filter(|p| {
                    let t = self.ns_paketu(p);
                    self.stopy[p.stopa].druh == DruhStopy::Video || t < od || t >= po
                })
                .collect();
            self
        }

        /// H111: živý prúd – paket príde `predstih` pred svojím časom (simulácia začína v čase `zaciatok`); zvuk
        /// (`aj_obraz`: aj obraz) v `[od, do)` príde až s paketmi času `do` (oneskorený zvuk zo siete, stojaca sieť).
        fn zivy(
            mut self,
            hodiny: &std::rc::Rc<std::cell::Cell<i64>>,
            zaciatok: i64,
            predstih: i64,
            oneskoreny: Option<(i64, i64, bool)>,
        ) -> Umely {
            let mut s_casom: Vec<(i64, Paket)> = std::mem::take(&mut self.pakety)
                .into_iter()
                .map(|p| {
                    let mut t = self.ns_paketu(&p);
                    if let Some((od, po, aj_obraz)) = oneskoreny
                        && (aj_obraz || self.stopy[p.stopa].druh == DruhStopy::Zvuk)
                        && (od..po).contains(&t)
                    {
                        t = po;
                    }
                    ((zaciatok + t - predstih).max(0), p)
                })
                .collect();
            s_casom.sort_by_key(|(t, _)| *t);
            let prichod = s_casom.iter().map(|(t, _)| *t).collect();
            self.pakety = s_casom.into_iter().map(|(_, p)| p).collect();
            self.zivy = Some((hodiny.clone(), prichod));
            self
        }
    }

    fn paket(stopa: usize, data: Vec<u8>, pts: i64, klucovy: bool) -> Paket {
        Paket {
            stopa,
            data,
            pts: Some(pts),
            dts: None,
            trvanie: None,
            klucovy,
            prerusenie: false,
            orezat_zaciatok: 0,
            orezat_koniec: 0,
            pozicia: 0,
        }
    }

    impl Kontajner for Umely {
        fn format(&self) -> FormatKontajnera {
            FormatKontajnera::Matroska
        }
        fn stopy(&self) -> &[Stopa] {
            &self.stopy
        }
        fn trvanie_ns(&self) -> Option<i64> {
            Some(ns_snimky(SNIMOK))
        }
        fn dalsi_paket(&mut self) -> Vysledok<Option<Paket>> {
            if let Some((hodiny, prichod)) = &self.zivy
                && prichod.get(self.i).is_some_and(|&t| t > hodiny.get())
            {
                return Ok(None);
            }
            self.i += 1;
            Ok(self.pakety.get(self.i - 1).cloned())
        }
        fn caka_na_udaje(&self) -> bool {
            self.zivy.is_some() && self.i < self.pakety.len()
        }
        fn posun(&mut self, ciel_ns: i64, _sposob: Posun) -> Vysledok<i64> {
            // kľúčový paket videa ≤ cieľ (každá 24. snímka); zvuk od toho istého času
            let kluc =
                self.pakety.iter().filter(|p| p.klucovy && self.stopy[p.stopa].druh == DruhStopy::Video);
            let t = kluc.map(|p| p.pts.unwrap()).filter(|&t| t <= ciel_ns).max().unwrap_or(0);
            self.i = self
                .pakety
                .iter()
                .position(|p| {
                    let ns = if self.stopy[p.stopa].druh == DruhStopy::Video {
                        p.pts.unwrap()
                    } else {
                        p.pts.unwrap() * 1_000_000_000 / 48_000
                    };
                    ns >= t
                })
                .unwrap_or(self.pakety.len());
            let mut p = self.pakety.clone();
            if let Some(x) = p.get_mut(self.i) {
                x.prerusenie = true;
            }
            self.pakety = p;
            Ok(t)
        }
    }

    fn hdmi() -> SchopnostiHdmi {
        SchopnostiHdmi {
            formaty: vec![FormatVzoriekHdmi::S16Le],
            max_kanalov: 2,
            frekvencie: vec![44_100, 48_000],
            max_bitov: 16,
            ..SchopnostiHdmi::default()
        }
    }

    /// Simulácia systému: dekodér videa (4 buffery OUTPUT, 8 CAPTURE, 1 snímka na paket, oneskorenie 2 obnovenia),
    /// zvukové zariadenie (0,5 s, kryštál +120 ppm, dopĺňanie pri polovici, meranie 4×/s), displej 60 Hz
    /// (−60 ppm). Vráti (zobrazené snímky v poradí, rámcov zvuku, budení zvuku, prehrávanie).
    struct Simulacia {
        p: Prehravanie,
        t: i64,
        zobrazene: Vec<u64>,
        obsah: std::collections::HashMap<u64, u32>,
        v_dekoderi: VecDeque<(u64, i64)>,
        odovzdanych: u64,
        zahranych: f64,
        budeni: u64,
        prvy_ramec_zvuku: Vec<i16>,
        koniec_zvuku: bool,
        drzane: usize,
        najviac_drzanych: usize,
        /// Každý n-tý výber so snímkou sa „nepodarí zobraziť“ ([`Prehravanie::vyber_neprijaty`]).
        odmietni_kazdy: Option<u64>,
        vyberov: u64,
        odmietnutych: u64,
        /// H111: čas simulácie pre živý prúd; bloky zvuku v zariadení (prvý rámec, čas média); zobrazené snímky
        /// (čas obnovenia, poradie) a odchýlka obrazu od zvuku, ktorý práve znie (čas, pts − čas zvuku)
        hodiny_prudu: Option<std::rc::Rc<std::cell::Cell<i64>>>,
        bloky_zvuku: Vec<(u64, Option<i64>)>,
        casy_snimok: Vec<(i64, u32)>,
        av: Vec<(i64, i64)>,
        udalosti: Vec<(i64, UdalostZvuku)>,
    }

    impl Simulacia {
        fn nova(p: Prehravanie) -> Simulacia {
            Simulacia {
                p,
                t: 1_000_000_000,
                zobrazene: vec![],
                obsah: Default::default(),
                v_dekoderi: VecDeque::new(),
                odovzdanych: 0,
                zahranych: 0.0,
                budeni: 0,
                prvy_ramec_zvuku: vec![],
                koniec_zvuku: false,
                drzane: 0,
                najviac_drzanych: 0,
                odmietni_kazdy: None,
                vyberov: 0,
                odmietnutych: 0,
                hodiny_prudu: None,
                bloky_zvuku: Vec::new(),
                casy_snimok: Vec::new(),
                av: Vec::new(),
                udalosti: Vec::new(),
            }
        }

        /// H111: čas média zvuku, ktorý zariadenie práve hrá (`None` = zariadenie je prázdne).
        fn cas_zvuku(&self) -> Option<i64> {
            let r = self.zahranych as u64;
            if r >= self.odovzdanych {
                return None;
            }
            let i = self.bloky_zvuku.partition_point(|&(z, _)| z <= r).checked_sub(1)?;
            let (z, pts) = self.bloky_zvuku[i];
            pts.map(|p| p + ((r - z) * 1_000_000_000 / 48_000) as i64)
        }

        /// Beh `sekund` simulovaného času po krokoch obnovenia displeja.
        fn bez(&mut self, sekund: f64, pauza_od: Option<f64>) {
            let perioda = (1e9 / 60.0 * (1.0 + 60e-6)) as i64;
            let start = self.t;
            let mut pauza = false;
            while ((self.t - start) as f64) < sekund * 1e9 {
                if let Some(h) = &self.hodiny_prudu {
                    h.set(self.t);
                }
                if let Some(od) = pauza_od
                    && !pauza
                    && (self.t - start) as f64 >= od * 1e9
                {
                    pauza = true;
                    self.p.pauza(self.t);
                }
                // dekodér: snímky hotové po 2 obnoveniach
                while self.v_dekoderi.front().is_some_and(|&(_, hotovo)| hotovo <= self.t) {
                    let (id, _) = self.v_dekoderi.pop_front().unwrap();
                    match self.p.snimka(id) {
                        PrijatieSnimky::Caka => {
                            self.drzane += 1;
                            self.najviac_drzanych = self.najviac_drzanych.max(self.drzane);
                        }
                        PrijatieSnimky::Zahod => {}
                    }
                }
                // 8 bufferov CAPTURE: rozpracované + držané snímky
                while self.v_dekoderi.len() < 4 && self.v_dekoderi.len() + self.drzane < 8 {
                    match self.p.dalsi_paket_videa().unwrap() {
                        Some(pv) => {
                            let n = u32::from_be_bytes(pv.data[pv.data.len() - 4..].try_into().unwrap());
                            self.obsah.insert(pv.id, n);
                            self.v_dekoderi.push_back((pv.id, self.t + 2 * perioda));
                        }
                        None => break,
                    }
                }
                // zvuk: zariadenie hrá, ak nie je pauza
                if !pauza {
                    self.zahranych = (self.zahranych + perioda as f64 * 48_000.0 * (1.0 + 120e-6) / 1e9)
                        .min(self.odovzdanych as f64);
                }
                let vo_fronte = self.odovzdanych as f64 - self.zahranych;
                // zvuk: budenie pri polovici (0,25 s), doplnenie na 0,5 s, po zápise meranie (R5c)
                if !pauza && !self.koniec_zvuku && vo_fronte < 12_000.0 {
                    let pred = self.odovzdanych;
                    while (self.odovzdanych as f64 - self.zahranych) < 24_000.0 {
                        match self.p.dalsi_zvuk().unwrap() {
                            Some(z) => {
                                self.bloky_zvuku.push((self.odovzdanych, z.pts_ns));
                                if self.prvy_ramec_zvuku.is_empty() {
                                    self.prvy_ramec_zvuku = z.data[..4]
                                        .chunks(2)
                                        .map(|c| i16::from_le_bytes([c[0], c[1]]))
                                        .collect();
                                }
                                self.odovzdanych += z.ramcov as u64;
                            }
                            None => {
                                self.koniec_zvuku = self.p.stav(self.t).koniec_zvuku;
                                break;
                            }
                        }
                    }
                    if self.odovzdanych > pred {
                        self.budeni += 1;
                        // chvenie hlásenia ±2 ms (pevná postupnosť)
                        let chvenie = ((self.t / perioda) % 5 - 2) * 1_000_000;
                        self.p.meranie_zvuku(MeranieZvuku {
                            odovzdanych_ramcov: self.odovzdanych,
                            oneskorenie_ramcov: (self.odovzdanych as f64 - self.zahranych) as u64,
                            monotonny_ns: self.t + chvenie,
                        });
                    }
                }
                let v = self.p.obnova(Obnova { monotonny_ns: self.t, perioda_ns: perioda });
                // vynechané sa uvoľnia vždy; nahradená až po úspešnom prepnutí
                self.drzane -= v.vynechane.len();
                if let Some(id) = v.zobraz {
                    self.vyberov += 1;
                    if self.odmietni_kazdy.is_some_and(|n| self.vyberov.is_multiple_of(n)) {
                        assert!(self.p.vyber_neprijaty(&v), "výber sa má dať vrátiť");
                        assert!(!self.p.vyber_neprijaty(&v), "druhýkrát nie");
                        self.odmietnutych += 1;
                    } else {
                        self.drzane -= v.nahradena.is_some() as usize;
                        self.zobrazene.push(id);
                        let n = self.obsah[&id];
                        self.casy_snimok.push((self.t, n));
                        if let Some(a) = self.cas_zvuku() {
                            self.av.push((self.t, ns_snimky(n as i64) - a));
                        }
                    }
                }
                for u in self.p.udalosti_zvuku() {
                    self.udalosti.push((self.t, u));
                }
                self.t += perioda;
            }
        }

        fn poradove(&self) -> Vec<u32> {
            self.zobrazene.iter().map(|id| self.obsah[id]).collect()
        }
    }

    /// H111: priebeh filmu so zvukom, ktorý na 3 s vypadne – obraz ide v reálnom čase (čas obnovenia − pts snímky
    /// sa nemení o viac ako 100 ms, každá snímka sa zobrazí), po návrate zvuku je odchýlka obrazu od zvuku do 100 ms;
    /// práve jedno hladovanie a jedno prevzatie. Vráti udalosti.
    fn vypadok_zvuku(k: Umely, hodiny: Option<std::rc::Rc<std::cell::Cell<i64>>>) -> Vec<UdalostZvuku> {
        let p = Prehravanie::otvor(Box::new(k), &hdmi(), &VolbyPrehravania::default()).unwrap();
        let mut s = Simulacia::nova(p);
        s.hodiny_prudu = hodiny;
        s.bez(12.0, None);
        assert_eq!(s.poradove(), (0..SNIMOK as u32).collect::<Vec<_>>(), "každá snímka raz, v poradí");
        // obraz v reálnom čase: od 2. sekundy (po nábehu) sa posun obnovenia voči pts nemení
        let posun: Vec<i64> = s
            .casy_snimok
            .iter()
            .filter(|&&(_, n)| ns_snimky(n as i64) >= 2_000_000_000)
            .map(|&(t, n)| t - ns_snimky(n as i64))
            .collect();
        let (min, max) = (posun.iter().min().unwrap(), posun.iter().max().unwrap());
        assert!(max - min < 100_000_000, "obraz stál alebo skákal: posun {min}..{max} ns");
        // zvuk po návrate (≥ 7 s média): odchýlka obrazu od zvuku do 100 ms; zvuk naozaj hrá
        let po: Vec<i64> =
            s.av.iter()
                .filter(|&&(t, _)| {
                    s.casy_snimok.iter().any(|&(u, n)| u == t && ns_snimky(n as i64) >= 7_000_000_000)
                })
                .map(|&(_, d)| d)
                .collect();
        assert!(po.len() > 40, "zvuk po návrate nehrá: {} snímok so zvukom", po.len());
        let najviac = po.iter().map(|d| d.abs()).max().unwrap();
        assert!(najviac <= 100_000_000, "odchýlka A/V po návrate zvuku {najviac} ns");
        // pred výpadkom bez zmeny (jadro ako doteraz)
        let pred: Vec<i64> =
            s.av.iter()
                .filter(|&&(t, _)| {
                    s.casy_snimok.iter().any(|&(u, n)| u == t && ns_snimky(n as i64) < 2_500_000_000)
                })
                .map(|&(_, d)| d.abs())
                .collect();
        assert!(pred.iter().all(|&d| d < 30_000_000), "{pred:?}");
        let u: Vec<UdalostZvuku> = s.udalosti.iter().map(|&(_, u)| u).collect();
        assert_eq!(u.len(), 2, "{u:?}");
        let UdalostZvuku::Hladuje { cas_ns, .. } = u[0] else { panic!("{u:?}") };
        assert!((cas_ns - 3_000_000_000).abs() < 60_000_000, "hladuje od {cas_ns}");
        let UdalostZvuku::Obnoveny { po_ns, odchylka_ns, .. } = u[1] else { panic!("{u:?}") };
        assert!(odchylka_ns.abs() < 60_000_000, "{u:?}");
        assert!((1_500_000_000..4_000_000_000).contains(&po_ns), "{u:?}");
        assert!(!s.p.stav(s.t).zvuk_hladuje);
        assert_eq!(s.p.stav(s.t).skokov_hodin, 0, "bez skoku hodín");
        u
    }

    /// H111: v súbore chýba zvuk 3–6 s (obraz má) – blok za dierou počká na svoj čas, nič sa nezahodí.
    #[test]
    fn h111_diera_v_zvuku_suboru() {
        let k = Umely::novy(true, true).bez_zvuku(3_000_000_000, 6_000_000_000);
        let u = vypadok_zvuku(k, None);
        let UdalostZvuku::Hladuje { prazdna_ns, .. } = u[0] else { unreachable!() };
        assert_eq!(prazdna_ns, 0, "fronta nebola prázdna – diera");
        let UdalostZvuku::Obnoveny { zahodene_ns, .. } = u[1] else { unreachable!() };
        assert_eq!(zahodene_ns, 0);
    }

    /// H111: živý prúd, zvuk 3–6 s sa zo siete stratí (obraz ide) – po návrate zvuk od hodín.
    #[test]
    fn h111_zivy_prud_strateny_zvuk() {
        let h = std::rc::Rc::new(std::cell::Cell::new(0));
        let k = Umely::novy(true, true).bez_zvuku(3_000_000_000, 6_000_000_000).zivy(
            &h,
            1_000_000_000,
            1_000_000_000,
            None,
        );
        let u = vypadok_zvuku(k, Some(h));
        let UdalostZvuku::Hladuje { prazdna_ns, .. } = u[0] else { unreachable!() };
        assert!(prazdna_ns > 200_000_000, "fronta prázdna {prazdna_ns}");
    }

    /// H111: živý prúd, zvuk 3–6 s príde zo siete až s časom 6 s (visiace spojenie) – čo je pred hodinami, sa
    /// zahodí (≈ 2 s), obraz nečaká a neskočí dozadu.
    #[test]
    fn h111_zivy_prud_oneskoreny_zvuk() {
        let h = std::rc::Rc::new(std::cell::Cell::new(0));
        let k = Umely::novy(true, true).zivy(
            &h,
            1_000_000_000,
            1_000_000_000,
            Some((3_000_000_000, 6_000_000_000, false)),
        );
        let u = vypadok_zvuku(k, Some(h));
        let UdalostZvuku::Obnoveny { zahodene_ns, .. } = u[1] else { unreachable!() };
        assert!((1_500_000_000..2_500_000_000).contains(&zahodene_ns), "{u:?}");
    }

    /// H111: živý prúd celý stojí 3 s (zvuk aj obraz príde až s časom 6 s, napr. sieť) – hodiny počkajú ako pri
    /// načítavaní: každá snímka sa zobrazí, film sa posunie raz o čas státia (nič sa nepreskočí ani nezahodí), po
    /// návrate odchýlka A/V do 100 ms.
    #[test]
    fn h111_zivy_prud_stoji_cely() {
        let h = std::rc::Rc::new(std::cell::Cell::new(0));
        let k = Umely::novy(true, true).zivy(
            &h,
            1_000_000_000,
            1_000_000_000,
            Some((3_000_000_000, 6_000_000_000, true)),
        );
        let p = Prehravanie::otvor(Box::new(k), &hdmi(), &VolbyPrehravania::default()).unwrap();
        let mut s = Simulacia::nova(p);
        s.hodiny_prudu = Some(h);
        s.bez(14.0, None);
        assert_eq!(s.poradove(), (0..SNIMOK as u32).collect::<Vec<_>>(), "každá snímka raz, v poradí");
        let posun = |od: i64, po: i64| -> (i64, i64) {
            let x: Vec<i64> = s
                .casy_snimok
                .iter()
                .filter(|&&(_, n)| (od..po).contains(&ns_snimky(n as i64)))
                .map(|&(t, n)| t - ns_snimky(n as i64))
                .collect();
            (*x.iter().min().unwrap(), *x.iter().max().unwrap())
        };
        let (a0, a1) = posun(1_500_000_000, 2_900_000_000);
        let (b0, b1) = posun(3_100_000_000, 10_000_000_000);
        assert!(a1 - a0 < 30_000_000 && b1 - b0 < 60_000_000, "{a0}..{a1} {b0}..{b1}");
        // film sa posunul raz o čas státia: dáta 3 s prišli o 2 s neskôr, ako boli treba (predstih 1 s)
        assert!((1_800_000_000..2_200_000_000).contains(&(b0 - a0)), "státie {}", b0 - a0);
        let po: Vec<i64> = s.av.iter().filter(|&&(t, _)| t > 8_500_000_000).map(|&(_, d)| d.abs()).collect();
        assert!(po.len() > 40 && po.iter().all(|&d| d <= 100_000_000), "{po:?}");
        let u: Vec<UdalostZvuku> = s.udalosti.iter().map(|&(_, u)| u).collect();
        assert_eq!(u.len(), 2, "{u:?}");
        let UdalostZvuku::Obnoveny { zahodene_ns, stalo_ns, odchylka_ns, .. } = u[1] else { panic!("{u:?}") };
        assert!(zahodene_ns < 100_000_000, "{u:?}");
        assert!((1_700_000_000..2_200_000_000).contains(&stalo_ns), "{u:?}");
        assert!(odchylka_ns.abs() < 60_000_000, "{u:?}");
        assert_eq!(s.p.stav(s.t).skokov_hodin, 0);
    }

    /// H111: prúd stojí celý a vráti sa len zvuk (obraz už nepríde) – hodiny stoja, zvuk čaká najviac
    /// [`ZVUK_BEZ_OBRAZU_NS`] a potom ide sám (nezamrzne naveky).
    #[test]
    fn h111_po_stati_len_zvuk() {
        let h = std::rc::Rc::new(std::cell::Cell::new(0));
        let mut k = Umely::novy(true, true);
        k.pakety.retain(|p| p.stopa != 0 || p.pts.unwrap() < 3_000_000_000);
        let k = k.zivy(&h, 1_000_000_000, 1_000_000_000, Some((3_000_000_000, 6_000_000_000, true)));
        let p = Prehravanie::otvor(Box::new(k), &hdmi(), &VolbyPrehravania::default()).unwrap();
        let mut s = Simulacia::nova(p);
        s.hodiny_prudu = Some(h);
        s.bez(9.0, None);
        let u: Vec<UdalostZvuku> = s.udalosti.iter().map(|&(_, u)| u).collect();
        assert_eq!(u.len(), 2, "{u:?}");
        let UdalostZvuku::Obnoveny { stalo_ns, .. } = u[1] else { panic!("{u:?}") };
        // stálo, kým zvuk neprišiel (≈ 2 s) a ešte ZVUK_BEZ_OBRAZU_NS
        assert!((2_200_000_000..2_800_000_000).contains(&stalo_ns), "{u:?}");
        let c = s.p.stav(s.t).cas_ns.unwrap();
        assert!(c > 5_500_000_000, "zvuk ide sám, čas {c}");
        assert!(s.cas_zvuku().is_some_and(|a| (a - c).abs() < 100_000_000), "{:?} {c}", s.cas_zvuku());
    }

    /// H111: pauza počas hladovania zvuku (diera v súbore) – čas stojí, po pokračovaní obraz ide ďalej a zvuk sa
    /// po diere dorovná; pauza sa nepokazí.
    #[test]
    fn h111_pauza_pocas_hladovania() {
        let k = Umely::novy(true, true).bez_zvuku(3_000_000_000, 6_000_000_000);
        let p = Prehravanie::otvor(Box::new(k), &hdmi(), &VolbyPrehravania::default()).unwrap();
        let mut s = Simulacia::nova(p);
        s.bez(4.5, None);
        assert!(s.p.stav(s.t).zvuk_hladuje);
        let pred = s.zobrazene.len();
        let t1 = s.p.stav(s.t).cas_ns.unwrap();
        s.bez(1.0, Some(0.0));
        assert!(s.p.stav(s.t).pauza);
        assert_eq!(s.p.stav(s.t).cas_ns.unwrap(), t1, "pauza: čas stojí aj pri hladovaní");
        assert!(s.zobrazene.len() <= pred + 1, "počas pauzy sa obraz nehýbe");
        s.p.pokracuj(s.t);
        s.bez(7.0, None);
        assert_eq!(s.poradove(), (0..SNIMOK as u32).collect::<Vec<_>>(), "každá snímka raz, v poradí");
        let po: Vec<i64> = s.av.iter().filter(|&&(t, _)| t > 9_000_000_000).map(|&(_, d)| d.abs()).collect();
        assert!(po.len() > 40 && po.iter().all(|&d| d <= 100_000_000), "{po:?}");
        assert!(!s.p.stav(s.t).zvuk_hladuje);
    }

    /// Titulky PGS v kontajneri: pakety zvolenej stopy sa pri čítaní odložia s časom v ns, posun ich zahodí.
    #[test]
    fn pakety_stopy_titulkov() {
        let mut k = Umely::novy(true, true);
        // stopa 2: PGS so základňou 1/48 000 (posun umelého kontajnera počíta nevideo v tejto základni)
        k.stopy.push(Stopa::nova(3, Kodek::Pgs, zakladna_z_frekvencie(48_000).unwrap()));
        let mut pakety = Vec::new();
        for p in std::mem::take(&mut k.pakety) {
            let ns = if p.stopa == 0 { p.pts.unwrap() } else { p.pts.unwrap() * 1_000_000_000 / 48_000 };
            // každú sekundu jeden blok titulkov (pred paketmi s neskorším časom)
            if pakety.iter().filter(|x: &&Paket| x.stopa == 2).count() as i64 <= ns / 1_000_000_000 {
                let s = pakety.iter().filter(|x: &&Paket| x.stopa == 2).count() as i64;
                pakety.push(paket(2, vec![0x16, 0, 1, s as u8], s * 48_000, true));
            }
            pakety.push(p);
        }
        k.pakety = pakety;
        let mut p = Prehravanie::otvor(Box::new(k), &hdmi(), &VolbyPrehravania::default()).unwrap();
        assert!(!p.vyber_titulky(Some(0)), "video nie je stopa titulkov");
        assert!(p.vyber_titulky(Some(2)) && p.stopy()[2].kodek == Kodek::Pgs);
        for _ in 0..60 {
            let _ = p.dalsi_paket_videa().unwrap();
            let _ = p.dalsi_zvuk().unwrap();
        }
        let t = p.pakety_titulkov();
        assert!(t.len() >= 2, "{}", t.len());
        assert_eq!(
            t[1],
            PaketTitulkov { pts_ns: Some(1_000_000_000), trvanie_ns: None, data: vec![0x16, 0, 1, 1] }
        );
        assert!(p.pakety_titulkov().is_empty(), "odobraté");
        for _ in 0..10 {
            let _ = p.dalsi_paket_videa().unwrap();
        }
        p.posun(5_000_000_000, Posun::KlucovyPred).unwrap();
        assert!(p.pakety_titulkov().is_empty(), "posun zahodí odložené");
        assert!(p.vyber_titulky(None) && p.pakety_titulkov().is_empty());
        // H193: nezvolená stopa – pakety čakajú v zásobe, zapnutie ich vydá hneď (nie až po ďalšom čítaní)
        for _ in 0..30 {
            let _ = p.dalsi_paket_videa().unwrap();
            let _ = p.dalsi_zvuk().unwrap();
        }
        assert!(p.vyber_titulky(Some(2)));
        let z = p.pakety_titulkov();
        assert!(!z.is_empty(), "zásoba vydaná hneď");
        assert!(z.iter().all(|x| x.pts_ns.is_some_and(|t| t >= 4_000_000_000)), "len po posune: {z:?}");
        // vypnutie vráti nevydané do zásoby, opätovné zapnutie ich vydá
        let _ = p.dalsi_paket_videa().unwrap();
        assert!(p.vyber_titulky(None));
        assert!(p.vyber_titulky(Some(2)));
        assert!(p.pakety_titulkov().len() <= 2);
    }

    #[test]
    fn film_so_zvukom_synchronne() {
        let p = Prehravanie::otvor(Box::new(Umely::novy(true, true)), &hdmi(), &VolbyPrehravania::default())
            .unwrap();
        assert_eq!(p.info().video.as_ref().unwrap().tok, TokVidea::H264);
        assert_eq!(p.info().zvuk.as_ref().unwrap().cesta, CestaZvuku::BitovoPresne);
        let mut s = Simulacia::nova(p);
        s.bez(11.0, None);
        let poradie = s.poradove();
        // každá snímka práve raz a v poradí (24 fps na 60 Hz – kadencia 3:2 bez vynechania)
        assert_eq!(poradie, (0..SNIMOK as u32).collect::<Vec<_>>(), "zobrazené {}", poradie.len());
        let st = s.p.stav(s.t);
        assert!(st.koniec_videa && st.koniec_zvuku);
        assert_eq!(st.synchronizacia.vynechanych, 0);
        // odchýlka nástupu: hodiny zo zvuku, obraz v cieli (≤ P/2 + P/8 + 2 ms ≈ 12,4 ms pri 60 Hz)
        let sy = st.synchronizacia;
        assert!(sy.najvacsia_odchylka_ns < 12_500_000, "{sy:?}");
        assert!(sy.priemerna_odchylka_ns().abs() < 4_000_000, "{sy:?}");
        // zvuk celý, bitovo (rampa od 0), budenia ≈ 4/s (dopĺňanie pri polovici 0,5 s)
        assert_eq!(
            s.odovzdanych,
            (ns_snimky(SNIMOK) as u64 * 48_000).div_ceil(1_000_000_000 * RAMCOV_ZVUKU as u64) * 1024
        );
        assert_eq!(s.prvy_ramec_zvuku, vec![0, 0]);
        assert!((34..=44).contains(&s.budeni), "budení {}", s.budeni);
        assert!(s.najviac_drzanych <= 8);
    }

    #[test]
    fn presny_posun_a_pauza() {
        let p = Prehravanie::otvor(Box::new(Umely::novy(true, true)), &hdmi(), &VolbyPrehravania::default())
            .unwrap();
        let mut s = Simulacia::nova(p);
        s.bez(2.0, None);
        // posun na 6,0 s: kľúčová snímka 144 (6,006 s) je za cieľom → číta sa od 120 (5,005 s)
        let r = s.p.posun(6_000_000_000, Posun::Presny).unwrap();
        assert_eq!(r.cas_ns, ns_snimky(120));
        s.drzane -= r.uvolni.len();
        s.v_dekoderi.clear();
        s.odovzdanych = 0;
        s.zahranych = 0.0;
        s.prvy_ramec_zvuku.clear();
        s.koniec_zvuku = false;
        let pred = s.zobrazene.len();
        s.bez(2.0, Some(1.0));
        let po: Vec<u32> = s.zobrazene[pred..].iter().map(|id| s.obsah[id]).collect();
        // prvá zobrazená snímka po posune je prvá s pts ≥ 6 s (144 = 6,006 s), ďalej v poradí bez medzier
        assert_eq!(po[0], 144, "{po:?}");
        assert!(po.windows(2).all(|w| w[1] == w[0] + 1), "{po:?}");
        // zvuk začína presne v cieli: rámec 288 000 (6 s × 48 kHz) mod 30 000 = 18 000
        assert_eq!(s.prvy_ramec_zvuku, vec![18_000, 18_000]);
        // pauza od 1 s: čas stojí, ďalšie snímky sa nezobrazia (≈ 1 s × 24 snímok, menej o čas, kým dekodér
        // prejde 24 snímok pred cieľom)
        assert!((15..=27).contains(&po.len()), "po posune {} snímok", po.len());
        let t1 = s.p.stav(s.t).cas_ns.unwrap();
        s.bez(0.5, Some(0.0));
        assert_eq!(s.p.stav(s.t).cas_ns.unwrap(), t1);
        assert!(s.p.stav(s.t).pauza);
    }

    /// **H195:** pretáčanie `KlucBlizko` – čítačka (tu bez indexu) začne kľúčom 120 (5,005 s) pred cieľom 6 s; jadro
    /// zobrazí všetko od kľúča (najskôr 1 s pred cieľom), teda hneď kľúč 120 (nie až 144 po 24 nezobrazených snímkach
    /// ako `Presny`).
    #[test]
    fn h195_kluc_blizko_od_sekundy_pred_cielom() {
        let p = Prehravanie::otvor(Box::new(Umely::novy(true, true)), &hdmi(), &VolbyPrehravania::default())
            .unwrap();
        let mut s = Simulacia::nova(p);
        s.bez(2.0, None);
        let r = s.p.posun(6_000_000_000, Posun::KlucBlizko).unwrap();
        assert_eq!(r.cas_ns, ns_snimky(120));
        s.drzane -= r.uvolni.len();
        s.v_dekoderi.clear();
        s.odovzdanych = 0;
        s.zahranych = 0.0;
        s.prvy_ramec_zvuku.clear();
        s.koniec_zvuku = false;
        let pred = s.zobrazene.len();
        s.bez(2.0, None);
        let po: Vec<u32> = s.zobrazene[pred..].iter().map(|id| s.obsah[id]).collect();
        assert_eq!(po[0], 120, "{po:?}");
        assert!(po.windows(2).all(|w| w[1] == w[0] + 1), "{po:?}");
    }

    /// **B 26. 12. (pretáčanie zo siete):** `Presny` na 6 s, prah hneď znížený na 4 s – zobrazí sa hneď kľúč 120
    /// (5,005 s) a zvuk ide od neho; zvýšenie prahu (čas kľúča 130) – od snímky 130.
    #[test]
    fn b_prah_posunu_znizeny_a_zvyseny() {
        for (prah, prva) in [(4_000_000_000, 120), (ns_snimky(130), 130)] {
            let p =
                Prehravanie::otvor(Box::new(Umely::novy(true, true)), &hdmi(), &VolbyPrehravania::default())
                    .unwrap();
            let mut s = Simulacia::nova(p);
            s.bez(2.0, None);
            let r = s.p.posun(6_000_000_000, Posun::Presny).unwrap();
            assert_eq!(s.p.prah_posunu(), Some(6_000_000_000));
            s.p.nastav_prah_posunu(Some(prah));
            assert_eq!(s.p.prah_posunu(), Some(prah));
            s.drzane -= r.uvolni.len();
            s.v_dekoderi.clear();
            s.odovzdanych = 0;
            s.zahranych = 0.0;
            s.prvy_ramec_zvuku.clear();
            s.koniec_zvuku = false;
            let pred = s.zobrazene.len();
            s.bez(2.0, None);
            let po: Vec<u32> = s.zobrazene[pred..].iter().map(|id| s.obsah[id]).collect();
            assert_eq!(po[0], prva, "{po:?}");
            assert!(po.windows(2).all(|w| w[1] == w[0] + 1), "{po:?}");
        }
    }

    /// Krok o snímku pri pozastavení: ďalšia čakajúca bez ohľadu na hodiny, neprijatá sa vráti.
    #[test]
    fn krok_vpred_v_pauze() {
        let p = Prehravanie::otvor(Box::new(Umely::novy(false, true)), &hdmi(), &VolbyPrehravania::default())
            .unwrap();
        let mut s = Simulacia::nova(p);
        s.bez(1.0, None);
        s.p.pauza(s.t);
        let cas = s.p.stav(s.t).cas_ns;
        let posledna = s.obsah[s.zobrazene.last().unwrap()];
        let caka = s.p.cakajucich_snimok();
        assert!(caka > 1);
        for n in 1..=caka as u32 {
            let v = s.p.krok_vpred();
            assert!(s.p.vyber_neprijaty(&v));
            assert_eq!(s.p.krok_vpred(), v, "neprijatá príde znova");
            assert_eq!(s.obsah[&v.zobraz.unwrap()], posledna + n);
            assert!(v.nahradena.is_some() && v.vynechane.is_empty());
        }
        assert_eq!(s.p.krok_vpred(), VyberSnimky::default());
        assert_eq!(s.p.stav(s.t).cas_ns, cas, "hodiny stoja");
    }

    /// **H118:** posun počas pauzy – hodiny z prvého bloku zvuku po posune stoja až do pokračovania (prehrávač berie
    /// zvuk do stojaceho zariadenia aj počas pauzy); predtým bežali počas pauzy a po pokračovaní obraz preskočil.
    #[test]
    fn h118_posun_pocas_pauzy_hodiny_stoja() {
        let p = Prehravanie::otvor(Box::new(Umely::novy(true, true)), &hdmi(), &VolbyPrehravania::default())
            .unwrap();
        let mut s = Simulacia::nova(p);
        s.bez(2.0, None);
        s.p.pauza(s.t);
        let r = s.p.posun(6_000_000_000, Posun::Presny).unwrap();
        s.drzane -= r.uvolni.len();
        s.v_dekoderi.clear();
        // počas pauzy dekodér dá snímky (zvuk už nečaká na obraz), prehrávač vezme blok zvuku do zariadenia
        s.bez(1.0, Some(0.0));
        let b = s.p.dalsi_zvuk().unwrap().expect("blok zvuku po posune");
        assert!(b.pts_ns.is_some_and(|t| t >= 6_000_000_000));
        let t0 = s.t;
        s.p.meranie_zvuku(MeranieZvuku {
            odovzdanych_ramcov: b.ramcov as u64,
            oneskorenie_ramcov: b.ramcov as u64,
            monotonny_ns: t0,
        });
        let c0 = s.p.stav(t0).cas_ns;
        assert_eq!(s.p.stav(t0 + 5_000_000_000).cas_ns, c0, "počas pauzy hodiny stoja");
        // pokračovanie o 5 s: čas ide od cieľa posunu, nie od cieľa + 5 s
        let t1 = t0 + 5_000_000_000;
        s.p.pokracuj(t1);
        s.p.meranie_zvuku(MeranieZvuku {
            odovzdanych_ramcov: b.ramcov as u64,
            oneskorenie_ramcov: b.ramcov as u64,
            monotonny_ns: t1,
        });
        let c = s.p.stav(t1 + 100_000_000).cas_ns.unwrap();
        assert!((c - 6_100_000_000).abs() < 50_000_000, "čas po pokračovaní {c}");
    }

    /// Zobrazenie sa občas nepodarí (zlyhané prepnutie, chýbajúci rámec, prepnutie ešte čaká – A6 na X96):
    /// po `vyber_neprijaty` sa nestratí žiadna snímka ani buffer CAPTURE a film dobehne do konca.
    #[test]
    fn neprijaty_vyber_nic_nestrati() {
        for n in [2, 3, 7] {
            let p =
                Prehravanie::otvor(Box::new(Umely::novy(true, true)), &hdmi(), &VolbyPrehravania::default())
                    .unwrap();
            let mut s = Simulacia::nova(p);
            s.odmietni_kazdy = Some(n);
            s.bez(12.0, None);
            let poradie = s.poradove();
            assert!(s.odmietnutych > 20, "odmietnutých {}", s.odmietnutych);
            // každá zobrazená snímka raz a v poradí; neskorá sa smie vynechať, ale nestratí sa buffer
            assert!(poradie.windows(2).all(|w| w[1] > w[0]), "n = {n}: {poradie:?}");
            assert_eq!(*poradie.last().unwrap(), SNIMOK as u32 - 1, "n = {n}: posledná snímka");
            let st = s.p.stav(s.t);
            assert!(st.koniec_videa, "n = {n}: film dobehol");
            assert_eq!(
                poradie.len() as u64 + st.synchronizacia.vynechanych,
                SNIMOK as u64,
                "n = {n}: zobrazené + vynechané = všetky"
            );
            assert!(s.drzane <= 1, "n = {n}: drží sa {} snímok – únik", s.drzane);
            assert!(s.najviac_drzanych <= 8);
            if n == 7 {
                assert_eq!(poradie.len(), SNIMOK as usize, "pri každom 7. odmietnutí sa nič nevynechá");
            }
        }
        // výber bez snímky a po posune sa vrátiť nedá
        let mut p =
            Prehravanie::otvor(Box::new(Umely::novy(false, true)), &hdmi(), &VolbyPrehravania::default())
                .unwrap();
        assert!(!p.vyber_neprijaty(&VyberSnimky::default()));
        let id = p.dalsi_paket_videa().unwrap().unwrap().id;
        assert_eq!(p.snimka(id), PrijatieSnimky::Caka);
        let v = p.obnova(Obnova { monotonny_ns: 1, perioda_ns: 16_666_667 });
        assert_eq!(v.zobraz, Some(id));
        p.posun(0, Posun::KlucovyPred).unwrap();
        assert!(!p.vyber_neprijaty(&v));
    }

    #[test]
    fn rovnake_id_dvakrat() {
        let mut p =
            Prehravanie::otvor(Box::new(Umely::novy(false, true)), &hdmi(), &VolbyPrehravania::default())
                .unwrap();
        let id = p.dalsi_paket_videa().unwrap().unwrap().id;
        assert_eq!(p.snimka(id), PrijatieSnimky::Caka);
        assert_eq!(p.snimka(id), PrijatieSnimky::Zahod);
        assert_eq!(p.snimka(999), PrijatieSnimky::Zahod);
        assert_eq!(p.stav(0).neznamych_snimok, 1);
    }

    #[test]
    fn len_video_a_len_zvuk() {
        // bez zvuku: monotónne hodiny od prvej snímky
        let p = Prehravanie::otvor(Box::new(Umely::novy(false, true)), &hdmi(), &VolbyPrehravania::default())
            .unwrap();
        assert!(p.info().zvuk.is_none());
        assert!(p.stav(0).koniec_zvuku);
        let mut s = Simulacia::nova(p);
        s.bez(11.0, None);
        assert_eq!(s.poradove(), (0..SNIMOK as u32).collect::<Vec<_>>());
        // bez videa (hudba): zvuk a hodiny
        let p = Prehravanie::otvor(Box::new(Umely::novy(true, false)), &hdmi(), &VolbyPrehravania::default())
            .unwrap();
        assert!(p.info().video.is_none());
        assert!(p.stav(0).koniec_videa && !p.stav(0).koniec_zvuku);
        let mut s = Simulacia::nova(p);
        s.bez(3.0, None);
        assert!(s.p.stav(s.t).cas_ns.unwrap() > 2_400_000_000);
    }

    #[test]
    fn vonkajsi_dekoder_zvuku() {
        // kodek, ktorý jadro ešte nedekóduje (DTS): bez vonkajšieho dekodéra video bez zvuku a dôvod
        let mut u = Umely::novy(true, true);
        let pcm = u.stopy[1].kodek.clone();
        u.stopy[1].kodek = Kodek::Dts;
        let p = Prehravanie::otvor(Box::new(u), &hdmi(), &VolbyPrehravania::default()).unwrap();
        assert!(p.info().zvuk.is_none());
        assert!(
            p.info().chyba_zvuku.as_deref().is_some_and(|c| c.contains("DTS")),
            "{:?}",
            p.info().chyba_zvuku
        );
        // s vonkajším: ten dostane stopu DTS (tu dekóduje PCM paketov umelého kontajnera), čas zvuku beží
        let Kodek::Pcm(popis) = pcm else { unreachable!() };
        let vyroba = move |s: &Stopa| -> Option<Vysledok<Box<dyn DekoderZvuku>>> {
            (s.kodek == Kodek::Dts).then(|| {
                crate::pcm::PcmDekoder::novy(popis, s.zvuk.unwrap())
                    .map(|d| Box::new(d) as Box<dyn DekoderZvuku>)
            })
        };
        let volby = VolbyPrehravania {
            vonkajsi_dekoder_zvuku: Some(VonkajsiDekoderZvuku(std::sync::Arc::new(vyroba))),
            ..VolbyPrehravania::default()
        };
        assert_eq!(volby.clone(), volby);
        let mut u = Umely::novy(true, false);
        u.stopy[0].kodek = Kodek::Dts;
        let p = Prehravanie::otvor(Box::new(u), &hdmi(), &volby).unwrap();
        assert_eq!(p.info().zvuk.as_ref().map(|z| z.stopa), Some(0));
        let mut s = Simulacia::nova(p);
        s.bez(1.0, None);
        assert!(s.p.stav(s.t).cas_ns.unwrap() > 700_000_000);
    }

    /// **H229:** rámec E-AC-3 (48 kHz, 2/0, bsid 16) s `n` bajtmi; `kod_blokov` = numblkscod (0–3 → 1, 2, 3, 6
    /// blokov), `zavisly` = závislý podtok (strmtyp 1).
    fn ramec_eac3(kod_blokov: u8, zavisly: bool, n: usize) -> Vec<u8> {
        let frmsiz = n / 2 - 1;
        let mut r = vec![
            0x0B,
            0x77,
            if zavisly { 0x40 } else { 0 } | (frmsiz >> 8) as u8,
            frmsiz as u8,
            (kod_blokov << 4) | (2 << 1),
            16 << 3,
            0,
            0,
        ];
        r.resize(n, 0x5A);
        r
    }

    /// **H229:** dočasný falošný dekodér E-AC-3 (namiesto dekodéra H228): pre každý nezávislý rámec paketu vráti
    /// 256 × bloky rámcov ticha; počíta závislé podtoky, ktoré prišli v tom istom pakete.
    #[derive(Debug)]
    struct FalosnyEac3 {
        parametre: ParametreZvuku,
        zavislych: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    }

    /// **H229:** falošný dekodér E-AC-3 7.1, ktorý vie vydať len 5.1 (podtok programu 0) – skúška rozhrania
    /// `DekoderZvuku::vystupnych_kanalov`.
    #[derive(Debug)]
    struct Falosny71 {
        parametre: ParametreZvuku,
    }

    impl DekoderZvuku for Falosny71 {
        fn parametre(&self) -> &ParametreZvuku {
            &self.parametre
        }
        fn dekoduj(&mut self, _paket: &Paket, vystup: &mut BlokZvuku) -> Vysledok<()> {
            let k = self.parametre.kanalov as usize;
            vystup.frekvencia = 48_000;
            vystup.rozlozenie = self.parametre.rozlozenie;
            vystup.ramcov = 1536;
            vystup.vzorky = crate::zvuk::VzorkyZvuku::F32(vec![0.0; k * 1536]);
            Ok(())
        }
        fn predbeh_ns(&self) -> i64 {
            0
        }
        fn reset(&mut self) {}
        fn vystupnych_kanalov(&mut self, kanalov: u8) -> bool {
            if kanalov < 6 {
                return false;
            }
            self.parametre.kanalov = 6;
            self.parametre.rozlozenie = RozlozenieKanalov::S5_1;
            true
        }
    }

    /// **H229 – počet výstupných kanálov:** E-AC-3 7.1 a televízor s 6 kanálmi LPCM → dekodér vydá 5.1 (podtok
    /// programu 0) a ide sa bez zmiešania na stereo; televízor s 8 kanálmi → 7.1; stereo → zmiešanie (H124).
    #[test]
    fn h229_vystupnych_kanalov_eac3_71() {
        let vyroba = |s: &Stopa| -> Option<Vysledok<Box<dyn DekoderZvuku>>> {
            (s.kodek == Kodek::Eac3)
                .then(|| Ok(Box::new(Falosny71 { parametre: s.zvuk.unwrap() }) as Box<dyn DekoderZvuku>))
        };
        let volby = VolbyPrehravania {
            vonkajsi_dekoder_zvuku: Some(VonkajsiDekoderZvuku(std::sync::Arc::new(vyroba))),
            ..VolbyPrehravania::default()
        };
        let kanaly = |max: u8| {
            let mut u = Umely::novy(true, true);
            u.stopy[1].kodek = Kodek::Eac3;
            u.stopy[1].zvuk = Some(ParametreZvuku {
                frekvencia: 48_000,
                kanalov: 8,
                rozlozenie: RozlozenieKanalov::S7_1,
                bitov: None,
            });
            let tv = SchopnostiHdmi { max_kanalov: max, ..hdmi() };
            crate::zvuk::nastav_eac3_v_skuske(Some(false));
            let p = Prehravanie::otvor(Box::new(u), &tv, &volby).unwrap();
            crate::zvuk::nastav_eac3_v_skuske(None);
            let z = p.info().zvuk.clone().unwrap();
            (z.nastavenie.kanalov, z.cesta)
        };
        assert_eq!(kanaly(6), (6, CestaZvuku::Pcm), "5.1 z podtoku programu 0, nie stereo");
        assert_eq!(kanaly(8), (8, CestaZvuku::Pcm), "7.1 celé");
        assert_eq!(kanaly(2).1, CestaZvuku::ZmiesanieNaStereo);
    }

    impl DekoderZvuku for FalosnyEac3 {
        fn parametre(&self) -> &ParametreZvuku {
            &self.parametre
        }
        fn dekoduj(&mut self, paket: &Paket, vystup: &mut BlokZvuku) -> Vysledok<()> {
            let (mut o, mut ramcov) = (0, 0usize);
            while o < paket.data.len() {
                let h = crate::ramce::ac3(&paket.data[o..])
                    .ok_or_else(|| Chyba::PoskodeneData("falošný E-AC-3: rámec".into()))?;
                if h.zavisly {
                    self.zavislych.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                } else {
                    ramcov += h.vzoriek as usize;
                }
                o += h.dlzka;
            }
            vystup.frekvencia = 48_000;
            vystup.rozlozenie = RozlozenieKanalov::STEREO;
            vystup.ramcov = ramcov;
            vystup.vzorky = crate::zvuk::VzorkyZvuku::F32(vec![0.0; 2 * ramcov]);
            Ok(())
        }
        fn predbeh_ns(&self) -> i64 {
            0
        }
        fn reset(&mut self) {}
    }

    /// **H229 – hodiny zo zvuku (R305) pri E-AC-3 s 1, 2, 3 a 6 blokmi na rámec:** pakety ako z kontajnerov – jeden
    /// rámec po 1, 2, 3 blokoch (Matroska, MPEG-TS), rámec so závislým podtokom (7.1) a vzorka MP4 s dvoma rámcami
    /// po 3 blokoch. Dekodér (tu falošný namiesto H228) dostane celý paket so závislými podtokmi; každá snímka sa
    /// zobrazí raz v poradí, obraz od zvuku najviac 40 ms, všetky rámce zvuku odovzdané a zvuk sa dopĺňa po dávkach
    /// (R306 – najviac ~4 budenia za sekundu, nie po každom rámci 5–32 ms).
    #[test]
    fn h229_eac3_hodiny_zo_zvuku_1_2_3_bloky() {
        // paket: (rámce (kód blokov, závislý), vzoriek)
        let vzor: [(&[(u8, bool)], i64); 5] = [
            (&[(0, false)], 256),
            (&[(1, false)], 512),
            (&[(2, false)], 768),
            (&[(3, false), (3, true)], 1536),
            (&[(2, false), (2, false)], 1536),
        ];
        let mut u = Umely::novy(true, true);
        u.stopy[1].kodek = Kodek::Eac3;
        u.stopy[1].zvuk = Some(ParametreZvuku {
            frekvencia: 48_000,
            kanalov: 2,
            rozlozenie: RozlozenieKanalov::STEREO,
            bitov: None,
        });
        let koniec = ns_snimky(SNIMOK) * 48_000 / 1_000_000_000;
        let (mut zvuk, mut t, mut i, mut zavislych) = (Vec::new(), 0i64, 0usize, 0usize);
        while t < koniec {
            let (ramce, n) = vzor[i % vzor.len()];
            let data: Vec<u8> = ramce.iter().flat_map(|&(k, z)| ramec_eac3(k, z, 64)).collect();
            zavislych += ramce.iter().filter(|r| r.1).count();
            zvuk.push(paket(1, data, t, true));
            t += n;
            i += 1;
        }
        let vzoriek = t as u64;
        let mut pakety: Vec<Paket> = u.pakety.drain(..).filter(|p| p.stopa == 0).chain(zvuk).collect();
        pakety.sort_by_key(|p| u.ns_paketu(p));
        u.pakety = pakety;
        let dostal = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let d = dostal.clone();
        let vyroba = move |s: &Stopa| -> Option<Vysledok<Box<dyn DekoderZvuku>>> {
            (s.kodek == Kodek::Eac3).then(|| {
                Ok(Box::new(FalosnyEac3 { parametre: s.zvuk.unwrap(), zavislych: d.clone() })
                    as Box<dyn DekoderZvuku>)
            })
        };
        let volby = VolbyPrehravania {
            vonkajsi_dekoder_zvuku: Some(VonkajsiDekoderZvuku(std::sync::Arc::new(vyroba))),
            ..VolbyPrehravania::default()
        };
        // vlastný dekodér E-AC-3 v tejto skúške nie (falošný ho zastúpi aj po zlúčení s H228)
        crate::zvuk::nastav_eac3_v_skuske(Some(false));
        let p = Prehravanie::otvor(Box::new(u), &hdmi(), &volby).unwrap();
        crate::zvuk::nastav_eac3_v_skuske(None);
        assert_eq!(p.info().zvuk.as_ref().map(|z| (z.stopa, z.kodek.clone())), Some((1, Kodek::Eac3)));
        assert_eq!(p.info().zvuk.as_ref().map(|z| z.dekoder()), Some("vonkajsi"), "falošný = vonkajší");
        let mut s = Simulacia::nova(p);
        s.bez(11.0, None);
        assert_eq!(s.poradove(), (0..SNIMOK as u32).collect::<Vec<_>>(), "každá snímka raz, v poradí");
        assert_eq!(s.odovzdanych, vzoriek, "všetky rámce zvuku (256 × bloky)");
        assert_eq!(dostal.load(std::sync::atomic::Ordering::Relaxed), zavislych, "závislé podtoky s paketom");
        assert_eq!(s.p.stav(s.t).chybnych_paketov_zvuku, 0);
        let najviac = s.av.iter().filter(|(t, _)| *t > 2_000_000_000).map(|(_, d)| d.abs()).max().unwrap();
        assert!(najviac < 40_000_000, "obraz od zvuku {najviac} ns");
        assert!(s.budeni <= 11 * 5, "zvuk po dávkach – budení {}", s.budeni);
        // pole `dekoder_zvuku=` riadku FILM: vlastný dekodér (PCM) a priechod E-AC-3 do televízora (procesor nič)
        let p = Prehravanie::otvor(Box::new(Umely::novy(true, true)), &hdmi(), &VolbyPrehravania::default());
        assert_eq!(p.unwrap().info().zvuk.as_ref().map(|z| z.dekoder()), Some("vlastny"));
        let mut u = Umely::novy(true, true);
        u.stopy[1].kodek = Kodek::Eac3;
        let tv = SchopnostiHdmi { priechod_eac3: true, ..hdmi() };
        let p = Prehravanie::otvor(Box::new(u), &tv, &VolbyPrehravania::default()).unwrap();
        assert_eq!(
            p.info().zvuk.as_ref().map(|z| (z.dekoder(), z.nastavenie.frekvencia)),
            Some(("priechod", 192_000))
        );
    }

    /// HE-AAC v ADTS (jadro 24 kHz, SBR 48 kHz, mono s PS → stereo): výstup HDMI podľa dekodéra, nie podľa
    /// kontajnera – televízor 24 kHz neprijme, 48 kHz áno; zvuk beží.
    #[test]
    fn he_aac_vystup_podla_dekodera() {
        let (tok, _) = orchidea_aac_dekoder::skusobne::adts_he(true, 6, 64);
        let k =
            crate::kontajner::otvor(crate::zdroj::PametovyZdroj::novy(tok), crate::limity::Limity::default())
                .unwrap();
        assert_eq!(k.stopy()[0].zvuk.map(|z| (z.frekvencia, z.kanalov)), Some((24_000, 1)));
        let p = Prehravanie::otvor(k, &hdmi(), &VolbyPrehravania::default()).unwrap();
        let z = p.info().zvuk.as_ref().unwrap_or_else(|| panic!("{:?}", p.info().chyba_zvuku));
        assert_eq!((z.nastavenie.frekvencia, z.nastavenie.kanalov), (48_000, 2));
        let mut s = Simulacia::nova(p);
        s.bez(1.0, None);
        assert!(s.p.stav(s.t).cas_ns.unwrap() > 700_000_000);
    }

    #[test]
    fn zvuk_ktory_nejde_a_vyber_jazyka() {
        // televízor bez 48 kHz: zvuk sa neprehrá, video áno, dôvod pre LÝRU
        let mut h = hdmi();
        h.frekvencie = vec![44_100];
        let p =
            Prehravanie::otvor(Box::new(Umely::novy(true, true)), &h, &VolbyPrehravania::default()).unwrap();
        assert!(p.info().zvuk.is_none());
        assert!(p.info().chyba_zvuku.is_some());
        // bez videa a bez zvuku: chyba
        assert!(
            Prehravanie::otvor(Box::new(Umely::novy(true, false)), &h, &VolbyPrehravania::default()).is_err()
        );
        // jazyk: zo dvoch stôp sa vyberie „slk“ aj pri požiadavke „sk“
        let mut u = Umely::novy(true, true);
        let mut druha = u.stopy[1].clone();
        druha.jazyk = Some("slk".into());
        u.stopy[1].jazyk = Some("eng".into());
        u.stopy[1].predvolena = true;
        u.stopy.push(druha);
        let volby = VolbyPrehravania { jazyk_zvuku: Some("sk".into()), ..VolbyPrehravania::default() };
        let p = Prehravanie::otvor(Box::new(u), &hdmi(), &volby).unwrap();
        assert_eq!(p.info().zvuk.as_ref().unwrap().stopa, 2);
        assert_eq!(jazyk_kod("slo"), "slk");
        assert_eq!(jazyk_kod("sk-SK"), "slk");
        assert_eq!(jazyk_kod("CZE"), "ces");
        assert_eq!(jazyk_kod("tlh"), "tlh");
    }

    /// **H349 – výmena dekodéra zvuku za behu** (CZ AC-3 5.1 → SK 2.0 → späť, televízor stereo): E-AC-3 5.1
    /// (falošný dekodér, zmiešanie na stereo) → PCM stereo → AC-3 2.0 (náš dekodér) → späť E-AC-3 5.1 – výstup
    /// ostáva 2 kanály 48 kHz, jadro sa neotvára znova; do posunu sa pakety zvuku zahadzujú, po posune ide zvuk
    /// novým dekodérom. Iný výstup (44,1 kHz), iná časová základňa a stopa videa → `Err` a nič sa nezmení.
    #[test]
    fn h349_vymena_dekodera_zvuku() {
        let vyroba = |s: &Stopa| -> Option<Vysledok<Box<dyn DekoderZvuku>>> {
            (s.kodek == Kodek::Eac3)
                .then(|| Ok(Box::new(Falosny71 { parametre: s.zvuk.unwrap() }) as Box<dyn DekoderZvuku>))
        };
        let volby = VolbyPrehravania {
            vonkajsi_dekoder_zvuku: Some(VonkajsiDekoderZvuku(std::sync::Arc::new(vyroba))),
            ..VolbyPrehravania::default()
        };
        let u = Umely::novy(true, true);
        let pcm = u.stopy[1].clone();
        let mut eac3 = pcm.clone();
        eac3.kodek = Kodek::Eac3;
        eac3.zvuk = Some(ParametreZvuku {
            frekvencia: 48_000,
            kanalov: 6,
            rozlozenie: RozlozenieKanalov::S5_1,
            bitov: None,
        });
        let mut ac3 = pcm.clone();
        ac3.kodek = Kodek::Ac3;
        ac3.zvuk = Some(ParametreZvuku { bitov: None, ..pcm.zvuk.unwrap() });
        let mut u = u;
        u.stopy[1] = eac3.clone();
        crate::zvuk::nastav_eac3_v_skuske(Some(false));
        let mut p = Prehravanie::otvor(Box::new(u), &hdmi(), &volby).unwrap();
        let z0 = p.info().zvuk.clone().unwrap();
        assert_eq!((z0.kodek.clone(), z0.cesta), (Kodek::Eac3, CestaZvuku::ZmiesanieNaStereo));
        assert_eq!((z0.nastavenie.kanalov, z0.nastavenie.frekvencia), (2, 48_000));
        // 5.1 → stereo PCM: to isté nastavenie výstupu
        p.vymen_zvuk(&pcm).expect("PCM stereo");
        assert!(p.zvuk_caka_na_posun());
        let z1 = p.info().zvuk.clone().unwrap();
        assert_eq!((z1.kodek.clone(), &z1.nastavenie), (pcm.kodek.clone(), &z0.nastavenie));
        // do posunu sa zvuk nečíta (pakety môžu byť ešte zo starej stopy)
        while p.dalsi_paket_videa().unwrap().is_some() {
            assert!(p.zvuk.as_ref().unwrap().fronta.is_empty(), "paket zvuku pred posunom");
        }
        p.posun(0, Posun::KlucovyPred).unwrap();
        assert!(!p.zvuk_caka_na_posun());
        // po posune ide zvuk novým dekodérom (PCM: rampa rámcov)
        p.caka_na_obraz = false;
        let b = p.dalsi_zvuk().unwrap().expect("zvuk po posune");
        assert_eq!((b.ramcov, b.pts_ns), (RAMCOV_ZVUKU as usize, Some(0)));
        // stereo → AC-3 2.0 (náš dekodér) → späť E-AC-3 5.1
        p.vymen_zvuk(&ac3).expect("AC-3 2.0");
        let z2 = p.info().zvuk.clone().unwrap();
        assert_eq!(
            (z2.kodek.clone(), z2.vlastny_dekoder, &z2.nastavenie),
            (Kodek::Ac3, true, &z0.nastavenie)
        );
        p.vymen_zvuk(&eac3).expect("späť E-AC-3 5.1");
        assert_eq!(p.info().zvuk.as_ref().unwrap(), &z0);
        // iný výstup (44,1 kHz), iná časová základňa, stopa videa – nič sa nezmení
        let mut ina = ac3.clone();
        ina.zvuk = Some(ParametreZvuku { frekvencia: 44_100, ..ac3.zvuk.unwrap() });
        ina.zakladna = zakladna_z_frekvencie(44_100).unwrap();
        assert_eq!(p.vymen_zvuk(&ina), Err("ina_casova_zakladna".into()));
        ina.zakladna = ac3.zakladna;
        assert_eq!(p.vymen_zvuk(&ina), Err("iny_vystup".into()));
        let video = p.stopy()[0].clone();
        assert_eq!(p.vymen_zvuk(&video), Err("nie_zvuk".into()));
        assert_eq!(p.info().zvuk.as_ref().unwrap(), &z0);
        // opakované prepínanie E-AC-3 5.1 ↔ stereo ↔ AC-3 (vlastník: oneskorenie sa v Androide hromadilo) – po
        // každom posune hodiny odznova z prvého bloku nového zvuku: čas zvuku = cieľ posunu, nič sa nepripočíta
        for (n, s) in [&pcm, &eac3, &pcm, &eac3, &pcm].into_iter().enumerate() {
            p.vymen_zvuk(s).expect("výmena");
            let ciel = (n as i64 + 1) * 1_000_000_000;
            p.posun(ciel, Posun::Presny).unwrap();
            assert!(p.hodiny.is_none(), "hodiny ukotvené odznova");
            p.caka_na_obraz = false;
            let b = p.dalsi_zvuk().unwrap().unwrap_or_else(|| panic!("zvuk po posune ({n}. výmena)"));
            // (presný posun oreže blok na celú vzorku – najviac 1/48 000 s za cieľom)
            let o = b.pts_ns.unwrap() - ciel;
            assert!((0..=20_834).contains(&o), "prvý blok od cieľa ({n}. výmena): {o} ns");
            // zariadenie: všetko odovzdané ešte nezaznelo – hodiny stoja na začiatku nového zvuku
            p.meranie_zvuku(MeranieZvuku {
                odovzdanych_ramcov: b.ramcov as u64,
                oneskorenie_ramcov: b.ramcov as u64,
                monotonny_ns: 7_000_000_000,
            });
            let h = p.stav(7_000_000_000).cas_ns.unwrap() - ciel;
            assert!((0..=20_834).contains(&h), "hodiny od cieľa, bez oneskorenia ({n}. výmena): {h} ns");
        }
        crate::zvuk::nastav_eac3_v_skuske(None);
        // bez zvuku (výstup sa neotvoril) – výmena nejde
        let mut b = Prehravanie::otvor(Box::new(Umely::novy(true, true)), &SchopnostiHdmi::default(), &volby)
            .unwrap();
        assert_eq!(b.vymen_zvuk(&ac3), Err("bez_zvuku".into()));
    }

    /// **H451:** vydanie HLS s iným kodekom (AAC stereo → E-AC-3 5.1) pri televízore s 5.1 LPCM a priechodom
    /// E-AC-3: bežná výmena by potrebovala iný výstup (`iny_vystup`); s prispôsobením sa nový zvuk dekóduje
    /// a zmieša do doterajšieho výstupu stereo. Po výmene sa pakety zahadzujú do [`Prehravanie::prijimaj_zvuk`].
    #[test]
    fn h451_vymena_zvuku_prisposobena_vystupu() {
        let vyroba = |s: &Stopa| -> Option<Vysledok<Box<dyn DekoderZvuku>>> {
            (s.kodek == Kodek::Eac3)
                .then(|| Ok(Box::new(Falosny71 { parametre: s.zvuk.unwrap() }) as Box<dyn DekoderZvuku>))
        };
        let volby = VolbyPrehravania {
            vonkajsi_dekoder_zvuku: Some(VonkajsiDekoderZvuku(std::sync::Arc::new(vyroba))),
            ..VolbyPrehravania::default()
        };
        let u = Umely::novy(true, true);
        let pcm = u.stopy[1].clone();
        let mut eac3 = pcm.clone();
        eac3.kodek = Kodek::Eac3;
        eac3.zvuk = Some(ParametreZvuku {
            frekvencia: 48_000,
            kanalov: 6,
            rozlozenie: RozlozenieKanalov::S5_1,
            bitov: None,
        });
        let tv = SchopnostiHdmi { max_kanalov: 6, priechod_eac3: true, ..hdmi() };
        crate::zvuk::nastav_eac3_v_skuske(Some(false));
        let mut p = Prehravanie::otvor(Box::new(u), &tv, &volby).unwrap();
        let z0 = p.info().zvuk.clone().unwrap();
        assert_eq!(z0.nastavenie.kanalov, 2);
        assert!(p.vymen_zvuk(&eac3).is_err(), "bez prispôsobenia iný výstup");
        assert_eq!(p.info().zvuk.as_ref().unwrap(), &z0, "nič sa nezmenilo");
        p.vymen_zvuk_s(&eac3, true).expect("E-AC-3 zmiešaný do stereo");
        let z1 = p.info().zvuk.clone().unwrap();
        assert_eq!((z1.kodek.clone(), &z1.nastavenie), (Kodek::Eac3, &z0.nastavenie));
        assert!(p.zvuk_caka_na_posun());
        p.prijimaj_zvuk();
        assert!(!p.zvuk_caka_na_posun(), "pakety zvuku znova prijíma bez posunu");
        // späť na doterajšiu stopu (prepnutie neprešlo)
        p.vymen_zvuk_s(&pcm, true).expect("späť PCM");
        assert_eq!(p.info().zvuk.as_ref().unwrap().kodek, pcm.kodek);
        crate::zvuk::nastav_eac3_v_skuske(None);
    }

    /// **H233:** falošný dekodér E-AC-3, ktorý odmietne každý `n`-tý paket (0 = všetky – napr. film so samými
    /// rámcami ECPL, ktoré dekodér H228 bezpečne odmietne); ostatné pakety dajú 1536 rámcov ticha.
    #[derive(Debug)]
    struct OdmietajuciEac3 {
        parametre: ParametreZvuku,
        n: u64,
        i: u64,
    }

    impl DekoderZvuku for OdmietajuciEac3 {
        fn parametre(&self) -> &ParametreZvuku {
            &self.parametre
        }
        fn dekoduj(&mut self, _paket: &Paket, vystup: &mut BlokZvuku) -> Vysledok<()> {
            self.i += 1;
            if self.n == 0 || self.i.is_multiple_of(self.n) {
                return Err(Chyba::PoskodeneData("E-AC-3: rozšírená väzba (ECPL) nie je podporovaná".into()));
            }
            vystup.frekvencia = 48_000;
            vystup.rozlozenie = RozlozenieKanalov::STEREO;
            vystup.ramcov = 1536;
            vystup.vzorky = crate::zvuk::VzorkyZvuku::F32(vec![0.0; 2 * 1536]);
            Ok(())
        }
        fn predbeh_ns(&self) -> i64 {
            0
        }
        fn reset(&mut self) {}
    }

    /// **H233 – odmietnutý rámec E-AC-3 = ticho jeho dĺžky:** pri odmietnutí každého 10. paketu aj všetkých (film so
    /// samými rámcami ECPL) sa každá snímka zobrazí raz v poradí, hodiny zo zvuku idú (všetky rámce odovzdané – ticho
    /// za odmietnuté) a obraz je od zvuku najviac 40 ms. Doteraz sa odmietnutý paket vynechal: obraz odbiehal od zvuku
    /// až o 100 ms (prah diery H111) a pri všetkých odmietnutých stál obraz na prvej snímke (hodiny sa nespustili).
    #[test]
    fn h233_odmietnuty_ramec_eac3_je_ticho() {
        for n in [0u64, 10] {
            let mut u = Umely::novy(true, true);
            u.stopy[1].kodek = Kodek::Eac3;
            let koniec = ns_snimky(SNIMOK) * 48_000 / 1_000_000_000;
            let (mut zvuk, mut t) = (Vec::new(), 0i64);
            while t < koniec {
                zvuk.push(paket(1, ramec_eac3(3, false, 64), t, true));
                t += 1536;
            }
            let paketov = zvuk.len() as u64;
            let mut pakety: Vec<Paket> = u.pakety.drain(..).filter(|p| p.stopa == 0).chain(zvuk).collect();
            pakety.sort_by_key(|p| u.ns_paketu(p));
            u.pakety = pakety;
            let vyroba = move |s: &Stopa| -> Option<Vysledok<Box<dyn DekoderZvuku>>> {
                Some(Ok(Box::new(OdmietajuciEac3 { parametre: s.zvuk.unwrap(), n, i: 0 })
                    as Box<dyn DekoderZvuku>))
            };
            let volby = VolbyPrehravania {
                vonkajsi_dekoder_zvuku: Some(VonkajsiDekoderZvuku(std::sync::Arc::new(vyroba))),
                ..VolbyPrehravania::default()
            };
            crate::zvuk::nastav_eac3_v_skuske(Some(false));
            let p = Prehravanie::otvor(Box::new(u), &hdmi(), &volby).unwrap();
            crate::zvuk::nastav_eac3_v_skuske(None);
            let mut s = Simulacia::nova(p);
            s.bez(11.0, None);
            assert_eq!(
                s.poradove(),
                (0..SNIMOK as u32).collect::<Vec<_>>(),
                "n={n}: každá snímka raz, v poradí"
            );
            assert_eq!(s.odovzdanych, paketov * 1536, "n={n}: ticho za odmietnuté rámce");
            let chybnych = s.p.stav(s.t).chybnych_paketov_zvuku;
            assert_eq!(chybnych, paketov.checked_div(n).unwrap_or(paketov), "n={n}");
            let najviac =
                s.av.iter().filter(|(t, _)| *t > 2_000_000_000).map(|(_, d)| d.abs()).max().unwrap();
            assert!(najviac < 40_000_000, "n={n}: obraz od zvuku {najviac} ns");
        }
        // iný kodek ako AC-3/E-AC-3 a nečitateľný paket – dĺžka nie je známa (paket sa vynechá ako doteraz)
        assert_eq!(ramcov_ac3(&Kodek::Aac, &ramec_eac3(3, false, 64)), None);
        assert_eq!(ramcov_ac3(&Kodek::Eac3, &[0, 1, 2, 3, 4, 5, 6, 7]), None);
        let celok = [ramec_eac3(2, false, 64), ramec_eac3(2, true, 64), ramec_eac3(2, false, 64)].concat();
        assert_eq!(ramcov_ac3(&Kodek::Eac3, &celok), Some(1536), "2 × 3 bloky, závislý podtok sa neráta");
        assert_eq!(ramcov_ac3(&Kodek::Eac3, &ramec_eac3(3, false, 8).repeat(600)), None, "nad 512 rámcov");
    }
}
