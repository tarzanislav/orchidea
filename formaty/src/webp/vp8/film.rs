//! **Film VP8** (WebM, staršie videohovory): kľúčové snímky aj medzisnímky podľa RFC 6386.
//!
//! Medzisnímka skladá makroblok z posunutého kúska jednej z troch predlôh – poslednej, zlatej alebo náhradnej
//! snímky – a pripočíta zvyšok. Koeficienty, transformácie, predikcia vnútri snímky a slučkový filter sú tie isté
//! ako pri obrázku WebP.

use super::*;

/// Pohybový vektor v štvrtinách bodu jasu.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Mv {
    y: i32,
    x: i32,
}

impl Mv {
    const NULA: Mv = Mv { y: 0, x: 0 };

    fn plus(self, o: Mv) -> Mv {
        Mv { y: self.y + o.y, x: self.x + o.x }
    }
}

/// Pravdepodobnosti, ktoré platia, kým ich nezmení ďalšia snímka.
#[derive(Clone)]
struct Pravdepodobnosti {
    koef: tab::Pravdepodobnosti,
    y: [u8; 4],
    uv: [u8; 3],
    mv: [tab::PravVektora; 2],
}

impl Pravdepodobnosti {
    const ZACIATOK: Self =
        Self { koef: tab::KOEF, y: tab::PRAV_Y_MEDZI, uv: tab::PRAV_UV_MEDZI, mv: tab::PRAV_VEKTORA };
}

/// Úpravy kvantizácie a filtra po segmentoch (9.3).
#[derive(Debug, Clone, Copy, Default)]
struct Segmenty {
    absolutne: bool,
    q: [i32; 4],
    filter: [i32; 4],
}

/// Čo si dekodér pamätá z hlavičiek predošlých snímok.
#[derive(Clone)]
struct Pamat {
    prav: Pravdepodobnosti,
    segmenty: Segmenty,
    /// úprava filtra podľa predlohy (vnútri snímky, posledná, zlatá, náhradná) a podľa režimu
    delta_predlohy: [i32; 4],
    delta_rezimu: [i32; 4],
    /// vektory do tejto predlohy majú opačné znamienko
    opacne: [bool; 4],
}

impl Pamat {
    const ZACIATOK: Self = Self {
        prav: Pravdepodobnosti::ZACIATOK,
        segmenty: Segmenty { absolutne: false, q: [0; 4], filter: [0; 4] },
        delta_predlohy: [0; 4],
        delta_rezimu: [0; 4],
        opacne: [false; 4],
    };
}

/// Makroblok tak, ako ho potrebujú susedia. Predloha 0 = predikcia vnútri snímky (a okolie mimo obrazu).
#[derive(Debug, Clone, Copy, Default)]
struct Sused {
    predloha: u8,
    rezim: u8,
    bloky: [Mv; 16],
}

impl Sused {
    /// Vektor celého makrobloku; pri delenom je to vektor posledného bloku.
    fn mv(&self) -> Mv {
        self.bloky[15]
    }
}

/// Hlavička jednej snímky.
struct Hlavicka {
    klucova: bool,
    verzia: u8,
    segmentacia: bool,
    /// pravdepodobnosti mapy segmentov, ak ju snímka mení
    mapa: Option<[u8; 3]>,
    jednoduchy: bool,
    uroven: i32,
    ostrost: i32,
    delty: bool,
    kvant: [Kvant; 4],
    p_preskok: Option<u8>,
    p_medzi: u8,
    p_posledna: u8,
    p_zlata: u8,
    obnov_poslednu: bool,
    /// nová zlatá a náhradná snímka: 0 = ostáva, 1 = posledná, 2 = tá druhá, 3 = práve dekódovaná
    zlata: u8,
    nahradna: u8,
}

/// Koľko snímok si dekodér necháva na ďalšie použitie.
const ZASOBA: usize = 6;

/// Dekodér filmu VP8.
#[allow(missing_debug_implementations)]
pub struct Dekoder {
    limity: Limity,
    rozmer: (usize, usize),
    pamat: Pamat,
    /// segment každého makrobloku; snímka ho nemusí posielať znova
    mapa: Vec<u8>,
    /// posledná, zlatá a náhradná snímka
    predlohy: Option<[Arc<Snimka>; 3]>,
    zasoba: Vec<Arc<Snimka>>,
}

impl Dekoder {
    pub fn novy(limity: Limity) -> Self {
        Self {
            limity,
            rozmer: (0, 0),
            pamat: Pamat::ZACIATOK,
            mapa: Vec::new(),
            predlohy: None,
            zasoba: Vec::new(),
        }
    }

    /// Zabudne predlohy; pokračuje sa od najbližšej kľúčovej snímky.
    pub fn reset(&mut self) {
        self.predlohy = None;
    }

    /// Dekóduje jeden paket. Druhá hodnota hovorí, či sa má snímka ukázať; náhradná snímka slúži len ako predloha.
    /// Po chybe ostávajú predlohy aj nastavenia, ako boli.
    pub fn dekoduj(&mut self, data: &[u8]) -> Vysledok<(Arc<Snimka>, bool)> {
        let znacka = match data {
            [a, b, c, ..] => *a as usize | (*b as usize) << 8 | (*c as usize) << 16,
            _ => return Err(chyba("krátky paket")),
        };
        let klucova = znacka & 1 == 0;
        let verzia = (znacka >> 1 & 7) as u8;
        if verzia > 3 {
            return Err(chyba("neznáma verzia"));
        }
        let rozmer = if klucova { rozmery(data)? } else { self.rozmer };
        if klucova {
            self.limity.over(rozmer.0 as u64, rozmer.1 as u64, 4)?;
        } else if self.predlohy.is_none() {
            return Err(chyba("film nezačal kľúčovou snímkou"));
        }
        let zaciatok = if klucova { 10 } else { 3 };
        let prvy = znacka >> 5;
        let hlava =
            data.get(zaciatok..zaciatok + prvy).ok_or_else(|| chyba("prvý oddiel presahuje údaje"))?;
        let mut b = Bool::novy(hlava);
        let mut pamat = if klucova { Pamat::ZACIATOK } else { self.pamat.clone() };
        let (h, oddielov, po_snimke) = hlavicka(&mut b, klucova, verzia, &mut pamat);
        let mut oddiely = oddiely(data, zaciatok + prvy, oddielov)?;

        let (mbw, mbh) = (rozmer.0.div_ceil(16), rozmer.1.div_ceil(16));
        if rozmer != self.rozmer || self.mapa.len() != mbw * mbh {
            self.rozmer = rozmer;
            self.zasoba.clear();
            self.mapa = vec![0; mbw * mbh];
        }
        let mut ciel = self.volna(mbw, mbh);
        // jediný odkaz na snímku máme my
        let s = Arc::get_mut(&mut ciel).ok_or_else(|| chyba("snímka sa ešte používa"))?;
        let predlohy = if klucova { None } else { self.predlohy.as_ref() };
        let info = makrobloky(&mut b, &mut oddiely, &h, &pamat, &mut self.mapa, predlohy, s, (mbw, mbh));
        // úroveň 0 v hlavičke vypne filter celej snímky (aj keď by segmenty alebo delty dali viac)
        if h.uroven > 0 {
            filtruj_snimku(s, mbw, mbh, &info, &sily(h.ostrost, klucova), h.jednoduchy);
        }

        pamat.prav = po_snimke.unwrap_or(pamat.prav);
        self.pamat = pamat;
        self.vymen_predlohy(&h, &ciel);
        Ok((ciel, znacka >> 4 & 1 == 1))
    }

    /// Snímka na zápis: najprv taká, ktorú už nikto nepoužíva.
    fn volna(&mut self, mbw: usize, mbh: usize) -> Arc<Snimka> {
        if let Some(i) = self.zasoba.iter().position(|s| Arc::strong_count(s) == 1) {
            return self.zasoba.swap_remove(i);
        }
        let (sirka, vyska) = self.rozmer;
        let (y_krok, uv_krok) = (mbw * 16, mbw * 8);
        Arc::new(Snimka {
            sirka,
            vyska,
            y: vec![0; y_krok * mbh * 16],
            u: vec![0; uv_krok * mbh * 8],
            v: vec![0; uv_krok * mbh * 8],
            y_krok,
            uv_krok,
        })
    }

    /// Nové predlohy po snímke (9.7, 9.8).
    fn vymen_predlohy(&mut self, h: &Hlavicka, nova: &Arc<Snimka>) {
        let [posledna, zlata, nahradna] =
            self.predlohy.take().unwrap_or_else(|| std::array::from_fn(|_| nova.clone()));
        // Najprv sa kopírujú staršie snímky, náhradná pred zlatou; až potom sa uloží práve dekódovaná. Norma poradie
        // neurčuje, takto to robí libvpx, ktorým filmy vznikajú.
        let kopia = |co: u8, sama: Arc<Snimka>, druha: &Arc<Snimka>| match co {
            1 => posledna.clone(),
            2 => druha.clone(),
            _ => sama,
        };
        let nahradna = kopia(h.nahradna, nahradna, &zlata);
        let zlata = kopia(h.zlata, zlata, &nahradna);
        let alebo_nova = |ano: bool, s: Arc<Snimka>| if ano { nova.clone() } else { s };
        self.predlohy = Some([
            alebo_nova(h.obnov_poslednu, posledna.clone()),
            alebo_nova(h.zlata == 3, zlata),
            alebo_nova(h.nahradna == 3, nahradna),
        ]);
        if self.zasoba.len() < ZASOBA {
            self.zasoba.push(nova.clone());
        }
    }
}

/// Hlavička v prvom oddiele (19.2). Zmeny, ktoré platia aj ďalej, zapíše do `p`. Vráti aj počet oddielov
/// koeficientov a pravdepodobnosti, ku ktorým sa má po snímke vrátiť (keď platili len pre ňu).
fn hlavicka(
    b: &mut Bool,
    klucova: bool,
    verzia: u8,
    p: &mut Pamat,
) -> (Hlavicka, usize, Option<Pravdepodobnosti>) {
    let priznak = |b: &mut Bool| b.bit(128);
    if klucova {
        // farebný priestor a či netreba orezávať: výsledok je v oboch prípadoch rovnaký
        b.cislo(2);
    }
    let segmentacia = priznak(b);
    let mut mapa = None;
    if segmentacia {
        let meni_mapu = priznak(b);
        if priznak(b) {
            p.segmenty.absolutne = priznak(b);
            p.segmenty.q = std::array::from_fn(|_| b.volitelne(7));
            p.segmenty.filter = std::array::from_fn(|_| b.volitelne(6));
        }
        if meni_mapu {
            mapa = Some(std::array::from_fn(|_| if b.bit(128) { b.cislo(8) as u8 } else { 255 }));
        }
    }
    let jednoduchy = priznak(b);
    let uroven = b.cislo(6) as i32;
    let ostrost = b.cislo(3) as i32;
    let delty = priznak(b);
    if delty && priznak(b) {
        for d in p.delta_predlohy.iter_mut().chain(&mut p.delta_rezimu) {
            if b.bit(128) {
                *d = b.so_znamienkom(6);
            }
        }
    }
    let oddielov = 1usize << b.cislo(2);
    let q = b.cislo(7) as i32;
    let dq: [i32; 5] = std::array::from_fn(|_| b.volitelne(4));
    let (mut zlata, mut nahradna) = (3, 3);
    if !klucova {
        let (nova_zlata, nova_nahradna) = (priznak(b), priznak(b));
        if !nova_zlata {
            zlata = b.cislo(2) as u8;
        }
        if !nova_nahradna {
            nahradna = b.cislo(2) as u8;
        }
        // hodnota 3 nie je v norme určená, nič sa nekopíruje
        for (v, nova) in [(&mut zlata, nova_zlata), (&mut nahradna, nova_nahradna)] {
            if *v == 3 && !nova {
                *v = 0;
            }
        }
        p.opacne = [false, false, priznak(b), priznak(b)];
    }
    let natrvalo = priznak(b);
    let po_snimke = (!natrvalo).then(|| p.prav.clone());
    let obnov_poslednu = klucova || priznak(b);
    for (nove, zmena) in p
        .prav
        .koef
        .as_flattened_mut()
        .as_flattened_mut()
        .as_flattened_mut()
        .iter_mut()
        .zip(tab::AKTUALIZACIA.as_flattened().as_flattened().as_flattened())
    {
        if b.bit(*zmena) {
            *nove = b.cislo(8) as u8;
        }
    }
    let p_preskok = priznak(b).then(|| b.cislo(8) as u8);
    let (mut p_medzi, mut p_posledna, mut p_zlata) = (0, 0, 0);
    if !klucova {
        p_medzi = b.cislo(8) as u8;
        p_posledna = b.cislo(8) as u8;
        p_zlata = b.cislo(8) as u8;
        if priznak(b) {
            p.prav.y = std::array::from_fn(|_| b.cislo(8) as u8);
        }
        if priznak(b) {
            p.prav.uv = std::array::from_fn(|_| b.cislo(8) as u8);
        }
        for (v, zmena) in
            p.prav.mv.as_flattened_mut().iter_mut().zip(tab::AKTUALIZACIA_VEKTORA.as_flattened())
        {
            if b.bit(*zmena) {
                *v = (b.cislo(7) as u8 * 2).max(1);
            }
        }
    }
    let kvant = std::array::from_fn(|s| {
        let z = match (segmentacia, p.segmenty.absolutne) {
            (false, _) => q,
            (true, true) => p.segmenty.q[s],
            (true, false) => q + p.segmenty.q[s],
        };
        let i = |d: i32| (z.clamp(0, 127) + d).clamp(0, 127) as usize;
        Kvant {
            y1: [tab::DC_Q[i(dq[0])], tab::AC_Q[i(0)]],
            y2: [tab::DC_Q[i(dq[1])] * 2, (tab::AC_Q[i(dq[2])] * 155 / 100).max(8)],
            uv: [tab::DC_Q[i(dq[3])].min(132), tab::AC_Q[i(dq[4])]],
        }
    });
    let h = Hlavicka {
        klucova,
        verzia,
        segmentacia,
        mapa,
        jednoduchy,
        uroven,
        ostrost,
        delty,
        kvant,
        p_preskok,
        p_medzi,
        p_posledna,
        p_zlata,
        obnov_poslednu,
        zlata,
        nahradna,
    };
    (h, oddielov, po_snimke)
}

/// Oddiely koeficientov (9.5): dĺžky všetkých okrem posledného, za nimi údaje.
fn oddiely(data: &[u8], mut poz: usize, pocet: usize) -> Vysledok<Vec<Bool<'_>>> {
    let dlzky = data.get(poz..poz + 3 * (pocet - 1)).ok_or_else(|| chyba("chýba tabuľka oddielov"))?;
    poz += dlzky.len();
    let mut von = Vec::with_capacity(pocet);
    for d in dlzky.as_chunks::<3>().0 {
        let n = u32::from_le_bytes([d[0], d[1], d[2], 0]) as usize;
        von.push(Bool::novy(data.get(poz..poz + n).ok_or_else(|| chyba("oddiel presahuje údaje"))?));
        poz += n;
    }
    von.push(Bool::novy(&data[poz..]));
    Ok(von)
}

/// Limity filtra pre všetky úrovne (15.4).
fn sily(ostrost: i32, klucova: bool) -> [SilaFiltra; 64] {
    std::array::from_fn(|u| {
        let uroven = u as i32;
        let mut vnutorna = uroven;
        if ostrost > 0 {
            vnutorna = (vnutorna >> if ostrost > 4 { 2 } else { 1 }).min(9 - ostrost);
        }
        let hev = match (uroven, klucova) {
            (40.., true) => 2,
            (40.., false) => 3,
            (20.., false) => 2,
            (15.., _) => 1,
            _ => 0,
        };
        SilaFiltra { uroven, vnutorna: vnutorna.max(1), hev }
    })
}

/// Úroveň filtra makrobloku: základ alebo segment, potom úprava podľa predlohy a režimu.
fn uroven_filtra(h: &Hlavicka, p: &Pamat, segment: u8, predloha: u8, rezim: u8) -> u8 {
    let zaklad = match (h.segmentacia, p.segmenty.absolutne) {
        (false, _) => h.uroven,
        (true, true) => p.segmenty.filter[segment as usize],
        (true, false) => h.uroven + p.segmenty.filter[segment as usize],
    };
    let mut u = zaklad.clamp(0, 63);
    if h.delty {
        u += p.delta_predlohy[predloha as usize];
        u += match (predloha, rezim) {
            (0, tab::B) => p.delta_rezimu[0],
            (0, _) => 0,
            (_, tab::MV_NULA) => p.delta_rezimu[1],
            (_, tab::MV_DELENY) => p.delta_rezimu[3],
            _ => p.delta_rezimu[2],
        };
    }
    u.clamp(0, 63) as u8
}

/// Prečíta a poskladá všetky makrobloky snímky.
#[allow(clippy::too_many_arguments)]
fn makrobloky(
    b: &mut Bool,
    oddiely: &mut [Bool],
    h: &Hlavicka,
    p: &Pamat,
    mapa: &mut [u8],
    predlohy: Option<&[Arc<Snimka>; 3]>,
    s: &mut Snimka,
    (mbw, mbh): (usize, usize),
) -> Vec<InfoMb> {
    let mut info = Vec::with_capacity(mbw * mbh);
    // kontexty: režimy blokov 4 × 4 nad (dolný rad makrobloku nad) a vľavo; nenulové bloky nad a vľavo
    let mut rezimy_nad = vec![[tab::B_DC; 4]; if h.klucova { mbw } else { 0 }];
    let mut nz_nad = vec![Nenulove::default(); mbw];
    // susedia o jeden stĺpec posunutí, aby mal aj prvý makroblok suseda vľavo hore
    let mut nad = vec![Sused::default(); if h.klucova { 0 } else { mbw + 1 }];
    let mut koef = [0i32; 400];
    for mby in 0..mbh {
        let mut rezimy_vlavo = [tab::B_DC; 4];
        let mut nz_vlavo = Nenulove::default();
        let (mut vlavo, mut roh) = (Sused::default(), Sused::default());
        let oddiel = &mut oddiely[mby % oddiely.len()];
        for mbx in 0..mbw {
            let segment = &mut mapa[mby * mbw + mbx];
            if let Some(ps) = h.mapa {
                *segment = if b.bit(ps[0]) { 2 + b.bit(ps[2]) as u8 } else { b.bit(ps[1]) as u8 };
            } else if h.klucova {
                *segment = 0;
            }
            let segment = if h.segmentacia { *segment } else { 0 };
            let preskoc = h.p_preskok.is_some_and(|p| b.bit(p));
            let medzi = predlohy.filter(|_| b.bit(h.p_medzi));

            let mut bmody = [0u8; 16];
            let mut uvmod = 0;
            let (predloha, rezim) = if let Some(vsetky) = medzi {
                let m = makroblok_s_pohybom(b, h, p, (&nad[mbx + 1], &vlavo, &roh), (mbx, mby), (mbw, mbh));
                predikuj(s, &vsetky[m.predloha as usize - 1], &m, h.verzia, (mbx, mby));
                roh = std::mem::replace(&mut nad[mbx + 1], m);
                vlavo = m;
                (m.predloha, m.rezim)
            } else {
                let ymod;
                if h.klucova {
                    ymod = b.strom(&tab::STROM_Y, &tab::PRAV_Y);
                    bmody = rezimy_klucovej(b, ymod, &mut rezimy_nad[mbx], &mut rezimy_vlavo);
                    uvmod = b.strom(&tab::STROM_UV, &tab::PRAV_UV);
                } else {
                    ymod = b.strom(&tab::STROM_Y_MEDZI, &p.prav.y);
                    if ymod == tab::B {
                        bmody = std::array::from_fn(|_| b.strom(&tab::STROM_B, &tab::PRAV_B_MEDZI));
                    }
                    uvmod = b.strom(&tab::STROM_UV, &p.prav.uv);
                    roh = std::mem::take(&mut nad[mbx + 1]);
                    vlavo = Sused::default();
                }
                (0, ymod)
            };
            // makroblok delený na bloky nemá spoločný blok jednosmerných zložiek
            let cely = rezim != if predloha == 0 { tab::B } else { tab::MV_DELENY };
            let mut stav = [Zvysok::Ziadny; 25];
            let nenulove = if preskoc {
                nz_nad[mbx].vynuluj(cely);
                nz_vlavo.vynuluj(cely);
                false
            } else {
                koef = [0; 400];
                let q = &h.kvant[segment as usize];
                koeficienty(
                    oddiel,
                    &p.prav.koef,
                    q,
                    cely,
                    &mut nz_nad[mbx],
                    &mut nz_vlavo,
                    &mut koef,
                    &mut stav,
                )
            };
            if predloha == 0 {
                rekonstruuj(s, mbx, mby, mbw, rezim, &bmody, uvmod, &koef, &stav);
            } else if !preskoc {
                zvysky_jasu(s, mbx, mby, &koef, &stav);
                zvysky_farby(s, mbx, mby, &koef, &stav);
            }
            let uroven = uroven_filtra(h, p, segment, predloha, rezim);
            info.push(InfoMb { uroven, vnutri: !cely || nenulove });
        }
    }
    info
}

/// Režimy blokov 4 × 4 v kľúčovej snímke závisia od blokov nad a vľavo (11.3).
fn rezimy_klucovej(b: &mut Bool, ymod: u8, nad: &mut [u8; 4], vlavo: &mut [u8; 4]) -> [u8; 16] {
    let mut m = match ymod {
        tab::V => [tab::B_VE; 16],
        tab::H => [tab::B_HE; 16],
        tab::TM => [tab::B_TM; 16],
        _ => [tab::B_DC; 16],
    };
    if ymod == tab::B {
        for i in 0..16 {
            let hore = if i < 4 { nad[i] } else { m[i - 4] };
            let pred = if i & 3 == 0 { vlavo[i >> 2] } else { m[i - 1] };
            m[i] = b.strom(&tab::STROM_B, &tab::PRAV_B[hore as usize][pred as usize]);
        }
    }
    *nad = [m[12], m[13], m[14], m[15]];
    *vlavo = [m[3], m[7], m[11], m[15]];
    m
}

// ----------------------------------------------------------------------------------- pohybové vektory

/// Zložka vektora (17.1): malé hodnoty zo stromu, veľké po bitoch.
fn zlozka(b: &mut Bool, p: &tab::PravVektora) -> i32 {
    let mut v = 0;
    if b.bit(p[tab::MV_DLHY]) {
        for i in [0, 1, 2, 9, 8, 7, 6, 5, 4] {
            v |= (b.bit(p[tab::MV_BITY + i]) as i32) << i;
        }
        // dlhý tvar začína od 8: keď nie je žiadny vyšší bit, tretí je istý a neposiela sa
        if v < 16 || b.bit(p[tab::MV_BITY + 3]) {
            v += 8;
        }
    } else {
        v = b.strom(&tab::STROM_MV_KRATKY, &p[tab::MV_KRATKY..tab::MV_BITY]) as i32;
    }
    if v != 0 && b.bit(p[tab::MV_ZNAMIENKO]) { -v } else { v }
}

fn vektor(b: &mut Bool, p: &[tab::PravVektora; 2]) -> Mv {
    let y = zlozka(b, &p[0]);
    Mv { y, x: zlozka(b, &p[1]) }
}

/// Čo vyplýva zo susedov nad, vľavo a vľavo hore (16.3).
struct Okolie {
    /// východisko nového vektora
    zaklad: Mv,
    najblizsi: Mv,
    blizky: Mv,
    vahy: [u8; 4],
}

fn okolie_vektorov(
    susedia: [&Sused; 3],
    predloha: u8,
    opacne: &[bool; 4],
    orez: impl Fn(Mv) -> Mv,
) -> Okolie {
    let mut mv = [Mv::NULA; 4];
    let mut vahy = [0u8; 4];
    let mut n = 0;
    for (s, vaha) in susedia.into_iter().zip([2, 2, 1]) {
        if s.predloha == 0 {
            continue;
        }
        let mut v = s.mv();
        if v == Mv::NULA {
            vahy[0] += vaha;
            continue;
        }
        if opacne[s.predloha as usize] != opacne[predloha as usize] {
            v = Mv { y: -v.y, x: -v.x };
        }
        // porovnáva sa len s naposledy pridaným vektorom
        if v != mv[n] {
            n += 1;
            mv[n] = v;
        }
        vahy[n] += vaha;
    }
    // tri rôzne zápisy, pričom prvý a tretí sú ten istý vektor
    if vahy[3] > 0 && mv[3] == mv[1] {
        vahy[1] += 1;
    }
    // štvrtá váha hovorí, koľko susedov je delených (susedia bez predlohy majú režim 0)
    let delene = susedia.map(|s| u8::from(s.rezim == tab::MV_DELENY));
    vahy[3] = 2 * delene[0] + 2 * delene[1] + delene[2];
    if vahy[2] > vahy[1] {
        vahy.swap(1, 2);
        mv.swap(1, 2);
    }
    let zaklad = if vahy[1] >= vahy[0] { mv[1] } else { Mv::NULA };
    Okolie { zaklad: orez(zaklad), najblizsi: orez(mv[1]), blizky: orez(mv[2]), vahy }
}

/// Predloha, režim a vektory makrobloku (16.2 – 16.4).
fn makroblok_s_pohybom(
    b: &mut Bool,
    h: &Hlavicka,
    p: &Pamat,
    (nad, vlavo, roh): (&Sused, &Sused, &Sused),
    (mbx, mby): (usize, usize),
    (mbw, mbh): (usize, usize),
) -> Sused {
    let predloha = if !b.bit(h.p_posledna) { 1 } else { 2 + b.bit(h.p_zlata) as u8 };
    // vektor zo susedov smie ukázať najviac celý makroblok za okraj obrazu
    let orez = |v: Mv| {
        let os = |v: i32, mb: usize, n: usize| v.clamp(-(mb as i32 + 1) * 64, (n - mb) as i32 * 64);
        Mv { y: os(v.y, mby, mbh), x: os(v.x, mbx, mbw) }
    };
    let o = okolie_vektorov([nad, vlavo, roh], predloha, &p.opacne, orez);
    let prav: [u8; 4] = std::array::from_fn(|i| tab::PRAV_MV[o.vahy[i] as usize][i]);
    let rezim = b.strom(&tab::STROM_MV, &prav);
    let bloky = match rezim {
        tab::MV_NULA => [Mv::NULA; 16],
        tab::MV_NAJBLIZSI => [o.najblizsi; 16],
        tab::MV_BLIZKY => [o.blizky; 16],
        tab::MV_NOVY => [vektor(b, &p.prav.mv).plus(o.zaklad); 16],
        _ => delene_vektory(b, p, o.zaklad, nad, vlavo),
    };
    Sused { predloha, rezim, bloky }
}

/// Vektory častí deleného makrobloku (16.4).
fn delene_vektory(b: &mut Bool, p: &Pamat, zaklad: Mv, nad: &Sused, vlavo: &Sused) -> [Mv; 16] {
    let casti = &tab::CASTI[b.strom(&tab::STROM_DELENIA, &tab::PRAV_DELENIA) as usize];
    let mut mv = [Mv::NULA; 16];
    for cast in 0..=casti[15] {
        // susedia prvého bloku časti; môžu byť aj v inom makrobloku
        let i = casti.iter().position(|&c| c == cast).unwrap_or(0);
        let l = if i & 3 == 0 { vlavo.bloky[i + 3] } else { mv[i - 1] };
        let a = if i < 4 { nad.bloky[i + 12] } else { mv[i - 4] };
        let kontext = match (l == a, l == Mv::NULA, a == Mv::NULA) {
            (true, true, _) => 4,
            (true, ..) => 3,
            (_, _, true) => 2,
            (_, true, _) => 1,
            _ => 0,
        };
        let v = match b.strom(&tab::STROM_CASTI, &tab::PRAV_CASTI[kontext]) {
            0 => l,
            1 => a,
            2 => Mv::NULA,
            _ => vektor(b, &p.prav.mv).plus(zaklad),
        };
        for (m, _) in mv.iter_mut().zip(casti).filter(|(_, c)| **c == cast) {
            *m = v;
        }
    }
    mv
}

// ----------------------------------------------------------------------------------- predikcia z inej snímky

/// Rovina predlohy; za okrajom sa opakuje krajný bod.
struct Predloha<'a> {
    v: &'a [u8],
    krok: usize,
}

/// Jeden rad výsledku zo šiestich radov (alebo stĺpcov) predlohy. Súčet kladných váh je najviac 160, takže všetko
/// sa zmestí do 16 bitov; `wrapping` len dovolí prekladaču robiť všetky body naraz.
#[inline(always)]
fn jadro<const N: usize>(a: [&[u8; N]; 6], f: &[u16; 6]) -> [u8; N] {
    let mut von = [0u8; N];
    for i in 0..N {
        let c = |k: usize| (a[k][i] as u16).wrapping_mul(f[k]);
        let plus = c(0).wrapping_add(c(2)).wrapping_add(c(3)).wrapping_add(c(5)).wrapping_add(64);
        let minus = c(1).wrapping_add(c(4));
        von[i] = (plus.saturating_sub(minus) >> 7).min(255) as u8;
    }
    von
}

#[inline(always)]
fn sest<const N: usize>(riadok: &[u8]) -> [&[u8; N]; 6] {
    std::array::from_fn(|k| riadok[k..k + N].try_into().expect("N bodov"))
}

/// Blok `N` × `vyska` z predlohy od bodu (`x`, `y`) v osminách bodu (18.3).
#[inline(always)]
fn posunuty_blok<const N: usize>(
    z: &Predloha,
    (x, y): (i32, i32),
    vyska: usize,
    dvojbodovo: bool,
    ciel: &mut [u8],
    krok: usize,
) {
    /// pri posune treba 2 body pred blokom a 3 za ním
    const OKRAJ: usize = 5;
    let (fx, fy) = ((x & 7) as usize, (y & 7) as usize);
    let (x, y) = ((x >> 3) - 2, (y >> 3) - 2);
    let (w, h) = (z.krok as i32, (z.v.len() / z.krok) as i32);
    let mut kopia = [0u8; (16 + OKRAJ) * (16 + OKRAJ)];
    let vnutri = x >= 0 && y >= 0 && x + (N + OKRAJ) as i32 <= w && y + (vyska + OKRAJ) as i32 <= h;
    let (v, zk) = if vnutri {
        (&z.v[y as usize * z.krok + x as usize..], z.krok)
    } else {
        for (j, r) in kopia.chunks_exact_mut(N + OKRAJ).take(vyska + OKRAJ).enumerate() {
            let riadok = &z.v[(y + j as i32).clamp(0, h - 1) as usize * z.krok..][..z.krok];
            for (i, b) in r.iter_mut().enumerate() {
                *b = riadok[(x + i as i32).clamp(0, w - 1) as usize];
            }
        }
        (&kopia[..], N + OKRAJ)
    };
    let vahy = |f: usize| {
        if dvojbodovo { [0, 0, 128 - 16 * f as u16, 16 * f as u16, 0, 0] } else { tab::SEST_BODOV[f] }
    };
    let riadok = |j: usize| &v[j * zk..j * zk + N + OKRAJ];
    let von = ciel.chunks_mut(krok).take(vyska);
    let (hx, hy) = (vahy(fx), vahy(fy));
    if fy == 0 {
        for (j, c) in von.enumerate() {
            let r = riadok(j + 2);
            if fx == 0 {
                c[..N].copy_from_slice(&r[2..2 + N]);
            } else {
                c[..N].copy_from_slice(&jadro::<N>(sest(r), &hx));
            }
        }
        return;
    }
    // najprv vodorovne (aj s riadkami navyše), potom zvisle
    let mut t = [[0u8; N]; 16 + OKRAJ];
    for (j, t) in t.iter_mut().take(vyska + OKRAJ).enumerate() {
        let r = riadok(j);
        if fx == 0 {
            t.copy_from_slice(&r[2..2 + N]);
        } else {
            *t = jadro::<N>(sest(r), &hx);
        }
    }
    for (j, c) in von.enumerate() {
        c[..N].copy_from_slice(&jadro::<N>(std::array::from_fn(|k| &t[j + k]), &hy));
    }
}

/// Predikcia celého makrobloku z predlohy do `s`.
fn predikuj(s: &mut Snimka, z: &Snimka, m: &Sused, verzia: u8, (mbx, mby): (usize, usize)) {
    let dvojbodovo = verzia != 0;
    // verzia 3 posúva farbu len o celé body
    let cele = |v: i32| if verzia == 3 { v & !7 } else { v };
    let (yk, uk) = (s.y_krok, s.uv_krok);
    let jas = Predloha { v: &z.y, krok: z.y_krok };
    let farby = [Predloha { v: &z.u, krok: z.uv_krok }, Predloha { v: &z.v, krok: z.uv_krok }];
    let ciele = [&mut s.u, &mut s.v];
    // vektor jasu je v štvrtinách bodu; to isté číslo sú osminy bodu farby
    let bod = |mb: usize, posun: usize| ((mb + posun) * 8) as i32;
    if m.rezim != tab::MV_DELENY {
        let mv = m.mv();
        let od = (bod(mbx * 16, 0) + 2 * mv.x, bod(mby * 16, 0) + 2 * mv.y);
        posunuty_blok::<16>(&jas, od, 16, dvojbodovo, &mut s.y[mby * 16 * yk + mbx * 16..], yk);
        let od = (bod(mbx * 8, 0) + cele(mv.x), bod(mby * 8, 0) + cele(mv.y));
        for (c, z) in ciele.into_iter().zip(&farby) {
            posunuty_blok::<8>(z, od, 8, dvojbodovo, &mut c[mby * 8 * uk + mbx * 8..], uk);
        }
        return;
    }
    for (i, mv) in m.bloky.iter().enumerate() {
        let (x, y) = (i % 4 * 4, i / 4 * 4);
        let od = (bod(mbx * 16, x) + 2 * mv.x, bod(mby * 16, y) + 2 * mv.y);
        posunuty_blok::<4>(&jas, od, 4, dvojbodovo, &mut s.y[(mby * 16 + y) * yk + mbx * 16 + x..], yk);
    }
    for (c, z) in ciele.into_iter().zip(&farby) {
        for i in 0..4 {
            let (x, y) = (i % 2 * 4, i / 2 * 4);
            // priemer štyroch blokov jasu, polovica sa zaokrúhli od nuly (18.1)
            let priemer = |f: fn(&Mv) -> i32| {
                let v: i32 = [0, 1, 4, 5].iter().map(|j| f(&m.bloky[y * 2 + x / 2 + j])).sum();
                cele(if v < 0 { -((2 - v) >> 2) } else { (v + 2) >> 2 })
            };
            let od = (bod(mbx * 8, x) + priemer(|m| m.x), bod(mby * 8, y) + priemer(|m| m.y));
            posunuty_blok::<4>(z, od, 4, dvojbodovo, &mut c[(mby * 8 + y) * uk + mbx * 8 + x..], uk);
        }
    }
}
