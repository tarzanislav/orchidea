//! **H274 – pokus: priechod AC-3 / E-AC-3 (IEC 61937) cez I2S do vysielača HDMI dw-hdmi** (Amlogic S905X3 – 02 X96
//! Max Plus; vysielač Synopsys DesignWare HDMI TX, vstup I2S z TDMOUT_B cez TOHDMITX).
//!
//! **[F] 15. 12. 2026 (02, H271/H272):** bit NLPCM (AUD_CONF2 bit 1) nastavený, N/CTS správne (32 bitov), stav kanála
//! „nie PCM“ v registroch, InfoFrame CT 0 / CC 1 – a televízor mlčal. Slovo IEC 61937 išlo v bitoch 31–16 slotu I2S.
//!
//! **[F] zo zdrojov (čítané, nie kopírované):** Synopsys pri NLPCM (a HBR) neberie stav kanála z registrov – vzorkovač
//! I2S čaká **21-bitové slovo „BPCUV“**: B (začiatok bloku 192 rámcov), P (parita), C (bit stavu kanála), U, V a za nimi
//! 16 bitov údajov IEC 61937. Ovládač Rockchip (BSP) pri NLPCM nastavuje šírku I2S 21 bitov; oprava LibreELEC pre
//! Allwinner (J. Škrabec, 9/2026) prekladá podrámce IEC 60958 na slovo s B v bite 31, P C U V v bitoch 30–27 a údajmi
//! v 26–11 a nastaví šírku 21 a NLPCM. Vkladanie PCUV vysielačom (AUD_CONF2 bit 2, od verzie 2.10a) je len pre
//! lineárne PCM. Naše dáta v bitoch 31–16 teda vysielač pri NLPCM čítal ako B/P/C/U/V = náhodné bity dávky →
//! nezmyselný stav kanála → ticho.
//!
//! **[H] čo nevieme:** hlavné jadro nastaví pri 32-bitovej vzorke šírku I2S 24 bitov (AUD_CONF1 = 0x18), nie 21. Ak
//! vzorkovač 24 bitov zarovná k začiatku slotu, platí tvar [`TvarI2s::BpcuvHore`] (ako Allwinner); ak ich berie ako
//! 24-bitové číslo zarovnané vpravo, platí [`TvarI2s::BpcuvDole`] (všetko o 3 bity nižšie). Jadro sa po sieti
//! nemení (H262) – preto pokus len v používateľskom priestore: **každý štart filmu s priechodom cez I2S** vezme ďalší
//! variant z [`VARIANTY`] (počítadlo v `/run`, po reštarte krabičky od 1) a zapíše riadok `ZVUK_PRIECHOD_VARIANT`.
//! Vlastník povie pri každom štarte len „zvuk áno / ticho / šum“.
//!
//! Prevod slov robí [`crate::zvuk::film::PrudZvuku`] pri zápise (poradie rámca v zariadení → B a bit C), rovnako ako
//! podrámce IEC 60958 na Raspberry Pi (R5b).

use std::path::Path;

/// Tvar 32-bitového slova I2S pri priechode (vzorka S32_LE, prvý bit na linke = bit 31).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TvarI2s {
    /// Slovo IEC 61937 v bitoch 31–16, bez B/P/C/U/V (H261 – doteraz; s NLPCM ticho 15. 12.).
    Surove,
    /// 21-bitové slovo Synopsys na začiatku slotu: B bit 31, P C U V bity 30–27, údaje 26–11 (ako Allwinner).
    BpcuvHore,
    /// To isté zarovnané na koniec 24-bitového vzorkovania: B bit 28, P C U V 27–24, údaje 23–8.
    BpcuvDole,
}

impl TvarI2s {
    /// Posun 16-bitových údajov v slove (bit najnižšieho bitu údajov).
    pub fn posun_udajov(self) -> u32 {
        match self {
            TvarI2s::Surove => 16,
            TvarI2s::BpcuvHore => 11,
            TvarI2s::BpcuvDole => 8,
        }
    }

    /// Slovo nesie B/P/C/U/V (päť bitov hneď nad údajmi).
    pub fn ma_riadenie(self) -> bool {
        self != TvarI2s::Surove
    }

    pub fn meno(self) -> &'static str {
        match self {
            TvarI2s::Surove => "surove",
            TvarI2s::BpcuvHore => "bpcuv_hore",
            TvarI2s::BpcuvDole => "bpcuv_dole",
        }
    }

    /// Rozloženie bitov do denníka (`b31_pcuv30-27_data26-11`).
    pub fn bity(self) -> String {
        let p = self.posun_udajov();
        if self.ma_riadenie() {
            format!("b{}_pcuv{}-{}_data{}-{}", p + 20, p + 19, p + 16, p + 15, p)
        } else {
            format!("data{}-{}", p + 15, p)
        }
    }

    /// 16-bitové slovo IEC 61937 z 32-bitovej vzorky v tomto tvare (skúšky).
    #[cfg(test)]
    pub fn slovo(self, vzorka: u32) -> u16 {
        (vzorka >> self.posun_udajov()) as u16
    }
}

/// Jeden variant pokusu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Variant {
    /// Bit NLPCM vo vysielači (prepínač jadra `sklenik_nlpcm`): `false` = vysielač berie dáta ako PCM a stav kanála
    /// z registrov (PCM) – televízor dávky nájde len sám podľa preambúl Pa/Pb (inak hlasný šum).
    pub nlpcm: bool,
    pub tvar: TvarI2s,
    /// Bit platnosti V = 1 („nie je na prevod do analógu“ – IEC 60958; LibreELEC ho pri ne-PCM na S/PDIF nastaví).
    pub v: bool,
    /// **H324:** bit B (začiatok bloku 192 rámcov) v **oboch** slovách rámca 0, nie len v ľavom – pozri
    /// [`VARIANT_B_OBA`].
    pub b_oba: bool,
}

/// Poradie variantov (vlastník 16. 12.): najprv tvary podľa zdrojov s V = 0, potom s V = 1, posledný bez NLPCM
/// (možný hlasný šum – nízka hlasitosť televízora).
pub const VARIANTY: [Variant; 5] = [
    Variant { nlpcm: true, tvar: TvarI2s::BpcuvHore, v: false, b_oba: false },
    Variant { nlpcm: true, tvar: TvarI2s::BpcuvDole, v: false, b_oba: false },
    Variant { nlpcm: true, tvar: TvarI2s::BpcuvHore, v: true, b_oba: false },
    Variant { nlpcm: true, tvar: TvarI2s::BpcuvDole, v: true, b_oba: false },
    Variant { nlpcm: false, tvar: TvarI2s::Surove, v: false, b_oba: false },
];

/// Počítadlo štartov priechodu cez I2S (tmpfs – po reštarte krabičky od začiatku).
pub const POCITADLO: &str = "run/sklenik/priechod-pokus";

/// Variant pre `n`-tý štart (od 0) – dookola.
pub fn variant_pre(n: u64) -> Variant {
    VARIANTY[(n % VARIANTY.len() as u64) as usize]
}

/// Prečíta počítadlo (chýba alebo poškodené = 0), vráti číslo štartu a variant a zapíše ďalšie číslo.
/// `koren` = `/` (v skúškach dočasný priečinok).
pub fn dalsi_variant(koren: &Path) -> (u64, Variant) {
    let cesta = koren.join(POCITADLO);
    let n = std::fs::read_to_string(&cesta).ok().and_then(|t| t.trim().parse::<u64>().ok()).unwrap_or(0);
    if let Some(d) = cesta.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(&cesta, format!("{}\n", n + 1));
    (n, variant_startu(n))
}

/// Variant `n`-tého štartu (od 0): pevný ([`PEVNY_VARIANT`]) alebo ďalší z [`VARIANTY`]; **H324:** so zapnutým
/// [`STRIEDANIE_B_OBA`] každý druhý štart (2., 4., …) [`VARIANT_B_OBA`].
pub fn variant_startu(n: u64) -> Variant {
    variant_startu_s(n, STRIEDANIE_B_OBA)
}

fn variant_startu_s(n: u64, striedanie: bool) -> Variant {
    if striedanie && n % 2 == 1 {
        return VARIANT_B_OBA;
    }
    PEVNY_VARIANT.unwrap_or_else(|| variant_pre(n))
}

/// **H324 – pripravený ďalší pokus (vypnutý): bit B v oboch slovách rámca 0.** Dnes ide B len v ľavom slove (ako
/// oprava LibreELEC pre Allwinner, ktorá prekladá podrámce IEC 60958 – tam je preambula Z len v ľavom). Ovládač NXP
/// pre ten istý vysielač Synopsys (i.MX 6, rozhranie AHB – `sound/soc/fsl/imx-hdmi-dma.c`, čítané na pochopenie)
/// dáva B do slova **každého kanála** rámca 0 [F]. [H] Ak vysielač niekedy spáruje slová I2S posunuto o jedno (ľavé
/// slovo sa dostane na miesto pravého) a B berie len z jedného miesta, televízor začiatok bloku stavu kanála nikdy
/// nedostane; s B v oboch slovách ho dostane pri oboch spárovaniach. Pri správnom spárovaní sa nemení nič (paket
/// vzoriek HDMI má jeden bit B na rámec). Tvar a V ako variant 1.
pub const VARIANT_B_OBA: Variant = Variant { nlpcm: true, tvar: TvarI2s::BpcuvHore, v: false, b_oba: true };

/// **H324:** striedanie pokusu – nepárne štarty priechodu cez I2S (1., 3., …) variant 1, párne [`VARIANT_B_OBA`];
/// riadok `ZVUK_PRIECHOD_VARIANT … b=oba` povie, ktorý štart ktorý variant mal. **Vypnuté** – prvá skúška po H310b
/// a H324 (19. 12.) má byť čistá; zapnúť až keď AC-3 ostane náhodné (zvuk / ticho pri rovnakom denníku).
pub const STRIEDANIE_B_OBA: bool = false;

/// **A H295 (16. 12. 2026, skúška vlastníka 19:11):** DD 5.1 (AC-3) hral na TV správne pri variante 1
/// (NLPCM, `bpcuv_hore`, V = 0) – prvý štart po zapnutí; varianty 2 a 4 dali šum s tónom, 3 ticho, 5 šum. Pri 6. a 11.
/// štarte (variant 1 hneď po variante 5 bez NLPCM) ticho – návrat z variantu 5 nie je úplný [H]. Preto už žiadne
/// striedanie: každý štart priechodu cez I2S berie variant 1; počítadlo a riadok denníka ostávajú.
pub const PEVNY_VARIANT: Option<Variant> = Some(VARIANTY[0]);

/// Jedno slovo I2S: `slovo` = 16 bitov IEC 61937, `b` = začiatok bloku (len ľavý podrámec rámca 0 z 192), `c` = bit
/// stavu kanála tohto rámca, `v` = bit platnosti; U = 0. P = párna parita časových úsekov 4–31 podrámca IEC 60958
/// (údaje sú v úsekoch 12–27, úseky 4–11 nulové, plus V, U, C).
pub fn slovo_i2s(tvar: TvarI2s, slovo: u16, b: bool, c: bool, v: bool) -> u32 {
    let p = tvar.posun_udajov();
    let udaje = (slovo as u32) << p;
    if !tvar.ma_riadenie() {
        return udaje;
    }
    let parita = (slovo.count_ones() + c as u32 + v as u32) & 1;
    let riadenie = (b as u32) << 4 | parita << 3 | (c as u32) << 2 | v as u32;
    riadenie << (p + 16) | udaje
}

/// Bit stavu kanála rámca `r` (0–191) – prvý prenášaný bit je najnižší bit bajtu 0 (IEC 60958-3).
fn bit_stavu(stav: &[u8; 24], r: usize) -> bool {
    (stav[(r % 192) / 8] >> (r % 8)) & 1 == 1
}

/// Prevedie vzorky S32_LE zo jadra prehrávania (slovo IEC 61937 v bitoch 31–16) na tvar variantu a pridá ich do
/// `vystup`; `prvy` = poradie prvého rámca v zariadení (blok stavu kanála 192 rámcov), `kanalov` = kanály v rámci.
pub fn preved(data: &[u8], kanalov: usize, prvy: u64, stav: &[u8; 24], var: Variant, vystup: &mut Vec<u8>) {
    let na_ramec = kanalov * 4;
    for (i, ramec) in data.chunks_exact(na_ramec).enumerate() {
        let r = ((prvy + i as u64) % 192) as usize;
        let c = bit_stavu(stav, r);
        for (k, s) in ramec.chunks_exact(4).enumerate() {
            let slovo = (u32::from_le_bytes([s[0], s[1], s[2], s[3]]) >> 16) as u16;
            let w = slovo_i2s(var.tvar, slovo, r == 0 && (k == 0 || var.b_oba), c, var.v);
            vystup.extend_from_slice(&w.to_le_bytes());
        }
    }
}

/// Ticho IEC 61937 v už prevedenom slove (pauza programom): údaje nula, B/C/V ostanú, parita znova.
pub fn ticho_slova(tvar: TvarI2s, w: u32) -> u32 {
    if !tvar.ma_riadenie() {
        return 0;
    }
    let r = w >> (tvar.posun_udajov() + 16);
    slovo_i2s(tvar, 0, r & 0x10 != 0, r & 0x04 != 0, r & 0x01 != 0)
}

/// Zapíše prepínač NLPCM úpravy jadra (`sklenik_nlpcm`, 0644) – pred otvorením PCM (jadro ho číta pri `hw_params`).
pub fn nastav_nlpcm(koren: &Path, zapni: bool) -> std::io::Result<()> {
    std::fs::write(koren.join(crate::cesta_zvuku::PREPINAC_NLPCM), if zapni { "Y" } else { "N" })
}

/// Pri štarte filmu: prepínač NLPCM, ktorý vypol posledný variant pokusu (`N`), sa vráti na `Y` – inak by automatika
/// priechod cez I2S nepovolila. Vráti riadok denníka, ak sa niečo menilo.
pub fn obnov_nlpcm(koren: &Path) -> Option<String> {
    (crate::cesta_zvuku::jadro_nlpcm_v(koren) == Some(false)).then(|| match nastav_nlpcm(koren, true) {
        Ok(()) => "ZVUK_PRIECHOD_VARIANT obnova nlpcm=1 (po variante bez NLPCM)".to_string(),
        Err(e) => format!("ZVUK_PRIECHOD_VARIANT obnova nlpcm zlyhala ({e})"),
    })
}

/// Riadok denníka: `ZVUK_PRIECHOD_VARIANT start=3 cislo=3/5 nlpcm=1 tvar=bpcuv_hore bity=b31_pcuv30-27_data26-11
/// v=1 kodek=ac3 rychlost=48000 stav=06.00.00.02.00 zapis_nlpcm=ok`.
pub fn riadok(start: u64, var: Variant, kodek: &str, rychlost: u32, stav: &[u8; 24], zapis: &str) -> String {
    let cislo = VARIANTY.iter().position(|v| *v == var).map_or(0, |i| i + 1);
    // H324: `b=oba` len pri variante s B v oboch slovách (riadok variantu 1 ostáva ako doteraz)
    let b = if var.b_oba { " b=oba" } else { "" };
    format!(
        "ZVUK_PRIECHOD_VARIANT start={} cislo={cislo}/{} nlpcm={} tvar={} bity={} v={}{b} kodek={kodek} \
         rychlost={rychlost} stav={:02x}.{:02x}.{:02x}.{:02x}.{:02x} zapis_nlpcm={zapis}",
        start + 1,
        VARIANTY.len(),
        var.nlpcm as u8,
        var.tvar.meno(),
        var.tvar.bity(),
        var.v as u8,
        stav[0],
        stav[1],
        stav[2],
        stav[3],
        stav[4]
    )
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Rozloženie bitov: B, P, C, U, V hneď nad 16 bitmi údajov; surové slovo len posunuté.
    #[test]
    fn h274_rozlozenie_slova() {
        // Pa = 0xF872 (7 jednotiek + 1 + 2 = 0b1111_1000_0111_0010 → 9 jednotiek) – nepárne → P = 1 pri C = V = 0
        assert_eq!(slovo_i2s(TvarI2s::Surove, 0xF872, true, true, true), 0xF872_0000);
        assert_eq!(slovo_i2s(TvarI2s::BpcuvHore, 0xF872, false, false, false), (1 << 30) | (0xF872 << 11));
        assert_eq!(
            slovo_i2s(TvarI2s::BpcuvHore, 0xF872, true, false, false),
            (1 << 31) | (1 << 30) | (0xF872 << 11)
        );
        // C a V: parita sa mení, U je vždy 0
        assert_eq!(
            slovo_i2s(TvarI2s::BpcuvHore, 0x0001, false, true, true),
            (1 << 30) | (1 << 29) | (1 << 27) | (1 << 11)
        );
        assert_eq!(
            slovo_i2s(TvarI2s::BpcuvDole, 0x4E1F, true, true, false),
            (1 << 28) | (1 << 26) | (0x4E1F << 8)
        );
        assert_eq!(slovo_i2s(TvarI2s::BpcuvDole, 0, false, false, false), 0);
        assert_eq!(TvarI2s::BpcuvHore.bity(), "b31_pcuv30-27_data26-11");
        assert_eq!(TvarI2s::BpcuvDole.bity(), "b28_pcuv27-24_data23-8");
        assert_eq!(TvarI2s::Surove.bity(), "data31-16");
        for t in [TvarI2s::Surove, TvarI2s::BpcuvHore, TvarI2s::BpcuvDole] {
            assert_eq!(t.slovo(slovo_i2s(t, 0xABCD, true, true, true)), 0xABCD);
        }
    }

    /// Parita: počet jednotiek v časových úsekoch 4–31 podrámca IEC 60958 (údaje, V, U, C, P) je vždy párny.
    #[test]
    fn h274_parna_parita() {
        for t in [TvarI2s::BpcuvHore, TvarI2s::BpcuvDole] {
            for slovo in [0u16, 1, 0xF872, 0x4E1F, 0x0B77, 0xFFFF, 0x8000] {
                for (c, v) in [(false, false), (true, false), (false, true), (true, true)] {
                    let w = slovo_i2s(t, slovo, false, c, v);
                    // bez B: P C U V a údaje
                    let bez_b = w & !(1 << (t.posun_udajov() + 20));
                    assert_eq!(bez_b.count_ones() % 2, 0, "{t:?} {slovo:04x} c={c} v={v}");
                }
            }
        }
    }

    /// Prevod: B len v ľavom podráme rámca 0 bloku, bit C podľa stavu kanála (najnižší bit bajtu prvý), blok
    /// pokračuje podľa poradia rámca v zariadení.
    #[test]
    fn h274_prevod_blok_a_stav_kanala() {
        let mut stav = [0u8; 24];
        stav[0] = 0x06; // rámce 1 a 2 majú C = 1
        stav[3] = 0x02; // rámec 25 má C = 1
        let ramcov: u32 = 200;
        let mut data = Vec::new();
        for i in 0..ramcov {
            for k in 0..2u32 {
                data.extend_from_slice(&(((i * 2 + k) & 0xFFFF) << 16).to_le_bytes());
            }
        }
        let var = Variant { nlpcm: true, tvar: TvarI2s::BpcuvHore, v: false, b_oba: false };
        let mut von = Vec::new();
        preved(&data, 2, 190, &stav, var, &mut von);
        let w = |i: usize, k: usize| {
            let o = (i * 2 + k) * 4;
            u32::from_le_bytes([von[o], von[o + 1], von[o + 2], von[o + 3]])
        };
        let b = |x: u32| x >> 31 & 1;
        let c = |x: u32| x >> 29 & 1;
        // rámec 0 vstupu je v zariadení 190. – B až pri 192. (index 2), len ľavý
        assert_eq!((b(w(0, 0)), b(w(2, 0)), b(w(2, 1)), b(w(3, 0))), (0, 1, 0, 0));
        // C: poradie v bloku 1 a 2 → indexy 3 a 4; 25 → index 27; oba podrámce rovnako
        assert_eq!(
            (c(w(2, 0)), c(w(3, 0)), c(w(4, 1)), c(w(5, 0)), c(w(27, 1)), c(w(28, 0))),
            (0, 1, 1, 0, 1, 0)
        );
        // údaje bez zmeny
        assert_eq!(TvarI2s::BpcuvHore.slovo(w(7, 1)), 15);
        // ticho: údaje nula, B a C ostanú, parita sedí
        let t = ticho_slova(TvarI2s::BpcuvHore, w(2, 0) | (0xFFFF << 11));
        assert_eq!(t, slovo_i2s(TvarI2s::BpcuvHore, 0, true, false, false));
        assert_eq!(ticho_slova(TvarI2s::BpcuvDole, slovo_i2s(TvarI2s::BpcuvDole, 7, false, true, true)), {
            slovo_i2s(TvarI2s::BpcuvDole, 0, false, true, true)
        });
        assert_eq!(ticho_slova(TvarI2s::Surove, 0xF872_0000), 0);
    }

    /// **H324 – variant s B v oboch slovách rámca 0:** B v ľavom aj pravom slove rámca 0 bloku, inde nie; údaje, bit C
    /// a parita ako pri variante 1; ticho pauzy B zachová; striedanie – párne štarty, vypnuté = vždy variant 1;
    /// riadok denníka s `b=oba`.
    #[test]
    fn h324_b_v_oboch_slovach() {
        let mut stav = [0u8; 24];
        (stav[0], stav[3]) = (0x06, 0x0E);
        let data: Vec<u8> = (0..400u32).flat_map(|i| ((0x1000 + i) << 16).to_le_bytes()).collect();
        let (mut jeden, mut oba) = (Vec::new(), Vec::new());
        preved(&data, 2, 0, &stav, VARIANTY[0], &mut jeden);
        preved(&data, 2, 0, &stav, VARIANT_B_OBA, &mut oba);
        let w = |v: &[u8], i: usize| u32::from_le_bytes([v[i * 4], v[i * 4 + 1], v[i * 4 + 2], v[i * 4 + 3]]);
        // slová 0 a 1 = rámec 0, slová 384 a 385 = rámec 192 (ďalší blok)
        assert_eq!((w(&jeden, 0) >> 31, w(&jeden, 1) >> 31, w(&jeden, 385) >> 31), (1, 0, 0));
        assert_eq!(
            (w(&oba, 0) >> 31, w(&oba, 1) >> 31, w(&oba, 384) >> 31, w(&oba, 385) >> 31),
            (1, 1, 1, 1)
        );
        for i in 0..400 {
            let (a, b) = (w(&jeden, i), w(&oba, i));
            assert_eq!(a & 0x7FFF_FFFF, b & 0x7FFF_FFFF, "slovo {i}: P, C, U, V a údaje bez zmeny");
            assert_eq!(b >> 31, (i / 2 % 192 == 0) as u32, "slovo {i}: B len v rámci 0 bloku");
            assert_eq!((b & 0x7FFF_FFFF).count_ones() % 2, 0, "slovo {i}: parita");
        }
        assert_eq!(ticho_slova(TvarI2s::BpcuvHore, w(&oba, 1)) >> 31, 1, "ticho pauzy B zachová");
        assert_eq!((variant_startu_s(0, true), variant_startu_s(1, true)), (VARIANTY[0], VARIANT_B_OBA));
        assert_eq!((variant_startu_s(2, true), variant_startu_s(3, true)), (VARIANTY[0], VARIANT_B_OBA));
        assert_eq!((variant_startu_s(1, false), variant_startu_s(3, false)), (VARIANTY[0], VARIANTY[0]));
        assert_eq!(variant_startu(1), if STRIEDANIE_B_OBA { VARIANT_B_OBA } else { VARIANTY[0] });
        let r = riadok(1, VARIANT_B_OBA, "eac3", 192_000, &stav, "ok");
        assert!(
            r.contains("cislo=0/5 nlpcm=1 tvar=bpcuv_hore") && r.contains(" v=0 b=oba kodek=eac3"),
            "{r}"
        );
        assert!(!riadok(0, VARIANTY[0], "ac3", 48_000, &stav, "ok").contains(" b="));
    }

    /// Počítadlo: chýbajúce = 0, dookola cez všetky varianty, poškodené od začiatku; riadok denníka.
    #[test]
    fn h274_pocitadlo_a_riadok() {
        let d = std::env::temp_dir().join(format!("h274-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut videne = Vec::new();
        for _ in 0..VARIANTY.len() + 1 {
            videne.push(dalsi_variant(&d));
        }
        // A H295: pevný variant 1 pri každom štarte (počítadlo ide ďalej)
        assert_eq!(videne[0], (0, VARIANTY[0]));
        assert_eq!(videne[4], (4, VARIANTY[0]));
        assert_eq!(videne[5], (5, VARIANTY[0]));
        assert_eq!(variant_pre(4), VARIANTY[4]);
        std::fs::write(d.join(POCITADLO), "nezmysel").unwrap();
        assert_eq!(dalsi_variant(&d).0, 0);
        let mut stav = [0u8; 24];
        stav[0] = 0x06;
        stav[3] = 0x02;
        assert_eq!(
            riadok(2, VARIANTY[2], "ac3", 48_000, &stav, "ok"),
            "ZVUK_PRIECHOD_VARIANT start=3 cislo=3/5 nlpcm=1 tvar=bpcuv_hore bity=b31_pcuv30-27_data26-11 v=1 \
             kodek=ac3 rychlost=48000 stav=06.00.00.02.00 zapis_nlpcm=ok"
        );
        assert!(
            riadok(4, VARIANTY[4], "eac3", 192_000, &stav, "ok").contains("cislo=5/5 nlpcm=0 tvar=surove")
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Prepínač jadra: variant bez NLPCM zapíše `N`, pri ďalšom štarte filmu sa vráti `Y`; jadro bez úpravy – nič.
    #[test]
    fn h274_prepinac_nlpcm() {
        let d = std::env::temp_dir().join(format!("h274-nlpcm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(obnov_nlpcm(&d), None);
        let s = d.join(crate::cesta_zvuku::PREPINAC_NLPCM);
        std::fs::create_dir_all(s.parent().unwrap()).unwrap();
        std::fs::write(&s, "Y\n").unwrap();
        assert_eq!(obnov_nlpcm(&d), None);
        nastav_nlpcm(&d, false).unwrap();
        assert_eq!(crate::cesta_zvuku::jadro_nlpcm_v(&d), Some(false));
        assert!(obnov_nlpcm(&d).unwrap().contains("obnova nlpcm=1"));
        assert_eq!(crate::cesta_zvuku::jadro_nlpcm_v(&d), Some(true));
        let _ = std::fs::remove_dir_all(&d);
    }
}
