//! **H355 – krabička u používateľa bez siete** (`rezim=pouzivatel`, H340; kľúč u kamaráta, bez zberača).
//!
//! Odporúčanie poradcu (21. 12. 2026): keď X96 u používateľa do 60 s po štarte nemá sieť (žiadna linka alebo žiadna
//! adresa IP z routera), človek to musí vedieť – inak vidí len prázdne dlaždice S3 a nevie prečo. Domov ukáže
//! jednoduchý oznam (panel s tlačidlom OK, ako poistka horúčavy H353) a do denníka ide jeden riadok
//! `SIET_BEZ_SPOJENIA` aj s menom čipu siete (PHY), aby sme ho videli, keď kamarát pošle denník.
//!
//! Pravidlá ([`OznamBezSiete::krok`]):
//! - spojenie = linka (kábel, `carrier`) **a** adresa IP z routera (DHCP); 60 s bez neho nepretržite od štartu (alebo
//!   od straty spojenia) = výpadok;
//! - oznam len mimo filmu (nikdy cez film) a keď Domov beží; počas filmu počká;
//! - zmizne sám, keď sa sieť objaví; po OK sa v tom istom výpadku neukáže znova – až po návrate a ďalšej strate siete;
//! - riadok do denníka raz za výpadok (na kartu najviac raz za štart – rozhoduje volajúci);
//! - krabičky vlastníka (bez `rezim=pouzivatel`) volajúci vôbec nevolá – nič sa nemení.

/// Bez spojenia nepretržite aspoň toľko sekúnd → oznam a riadok.
pub const PO_S: f64 = 60.0;

/// Druh oznamu pre Domov (`OTAZKA id=… druh=siet_bez_spojenia`, panel s tlačidlom OK).
pub const DRUH_OZNAMU: &str = "siet_bez_spojenia";

/// Súbor v `MERANIA` spúšťacieho disku (kľúča), do ktorého ide riadok `SIET_BEZ_SPOJENIA` (najviac raz za štart).
pub const SUBOR_NA_KLUCI: &str = "SIET_BEZ_SPOJENIA.TXT";

/// Sleduje sa spojenie vôbec? Len obraz u používateľa (`rezim=pouzivatel`), s televízorom (Domov) a so spusteným
/// internetom (R268 – inak by adresa IP nebola nikdy). Krabičky vlastníka (vývojový režim) nikdy.
pub fn sledovat(pouzivatel: bool, tv: bool, internet_bezi: bool) -> bool {
    pouzivatel && tv && internet_bezi
}

/// Čo krabička práve vidí.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pozorovanie {
    /// monotónny čas v sekundách (od štartu KLÍČA)
    pub teraz_s: f64,
    /// linka na káblovom rozhraní (kábel zapojený, router zapnutý)
    pub linka: bool,
    /// adresa IP z routera (platný prenájom DHCP)
    pub ip: bool,
    /// Domov beží a nehrá film (ani hybrid, ani zápis aktualizácie) – panel sa smie ukázať
    pub domov_moze: bool,
}

/// Čo má volajúci urobiť.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Akcie {
    /// riadok do denníka (raz za výpadok): `SIET_BEZ_SPOJENIA po_s=…` bez rozhrania a čipu – tie doplní volajúci
    pub riadok_po_s: Option<u64>,
    /// ukázať oznam (panel Domova)
    pub ukaz: bool,
    /// zavrieť ukázaný oznam (sieť sa objavila)
    pub zavri: bool,
}

/// Stav oznamu „krabička nemá pripojenie k sieti“.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OznamBezSiete {
    /// od kedy (s) je krabička bez spojenia; `None` = spojenie je; na začiatku = od štartu
    bez_od_s: Option<f64>,
    /// po štarte sa ešte nič nepozorovalo – výpadok sa počíta od času prvého pozorovania (štart KLÍČA)
    zacal: bool,
    /// riadok za tento výpadok už bol
    zapisany: bool,
    /// panel je otvorený
    pub ukazany: bool,
    /// človek dal OK – v tomto výpadku už nie
    potvrdeny: bool,
}

impl OznamBezSiete {
    /// Krok (volá sa každé kolo hlavnej slučky, stačí raz za sekundu).
    pub fn krok(&mut self, p: Pozorovanie) -> Akcie {
        let mut a = Akcie::default();
        if !self.zacal {
            self.zacal = true;
            // na začiatku bez spojenia – počíta sa od štartu (čas 0 hlavnej slučky), nie od prvého kroku
            self.bez_od_s = Some(0.0);
        }
        if p.linka && p.ip {
            // sieť je – oznam zmizne sám; ďalší výpadok sa počíta odznova (po OK sa znova ukáže až po návrate siete)
            self.bez_od_s = None;
            self.zapisany = false;
            self.potvrdeny = false;
            if self.ukazany {
                self.ukazany = false;
                a.zavri = true;
            }
            return a;
        }
        let od = *self.bez_od_s.get_or_insert(p.teraz_s);
        let trva = p.teraz_s - od;
        if trva < PO_S {
            return a;
        }
        if !self.zapisany {
            self.zapisany = true;
            a.riadok_po_s = Some(trva.round() as u64);
        }
        if !self.ukazany && !self.potvrdeny && p.domov_moze {
            self.ukazany = true;
            a.ukaz = true;
        }
        a
    }

    /// Človek oznam potvrdil (OK, Späť) – panel sa zavrie a v tomto výpadku sa už neukáže.
    pub fn potvrdeny(&mut self) {
        self.ukazany = false;
        self.potvrdeny = true;
    }

    /// Domov oznam neprijal (nebeží) – skúsi sa znova v ďalšom kroku.
    pub fn neukazany(&mut self) {
        self.ukazany = false;
    }
}

/// Riadok do denníka: `SIET_BEZ_SPOJENIA po_s=60 rozhranie=eth0 cip=ICPlus_IP1001_(0x02430d90) linka=nie ip=nie`.
pub fn riadok(po_s: u64, rozhranie: Option<&str>, cip: Option<&str>, linka: bool, ip: bool) -> String {
    let an = |b: bool| if b { "ano" } else { "nie" };
    format!(
        "SIET_BEZ_SPOJENIA po_s={po_s} rozhranie={} cip={} linka={} ip={} (H355)",
        rozhranie.unwrap_or("-"),
        cip.unwrap_or("-").replace(' ', "_"),
        an(linka),
        an(ip)
    )
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn p(teraz_s: f64, linka: bool, ip: bool, domov_moze: bool) -> Pozorovanie {
        Pozorovanie { teraz_s, linka, ip, domov_moze }
    }

    /// **H355:** bez siete od štartu – do 60 s nič, potom jeden riadok a oznam (mimo filmu); ďalšie kroky nič
    /// nové; sieť sa objaví → oznam zmizne sám.
    #[test]
    fn h355_oznam_po_60_s_bez_siete_zmizne_po_pripojeni() {
        let mut o = OznamBezSiete::default();
        for t in [1.0, 30.0, 59.0] {
            assert_eq!(o.krok(p(t, false, false, true)), Akcie::default(), "{t} s");
        }
        let a = o.krok(p(60.5, false, false, true));
        assert_eq!(a, Akcie { riadok_po_s: Some(61), ukaz: true, zavri: false });
        for t in [61.0, 120.0, 600.0] {
            assert_eq!(
                o.krok(p(t, true, false, true)),
                Akcie::default(),
                "linka bez IP je stále bez spojenia"
            );
        }
        let a = o.krok(p(601.0, true, true, true));
        assert_eq!(a, Akcie { riadok_po_s: None, ukaz: false, zavri: true });
        assert!(!o.ukazany);
        assert_eq!(o.krok(p(602.0, true, true, true)), Akcie::default());
    }

    /// **H355:** nikdy cez film – počas filmu len riadok, oznam až po filme (ak siete stále niet).
    #[test]
    fn h355_nie_pocas_filmu() {
        let mut o = OznamBezSiete::default();
        o.krok(p(0.5, false, false, false));
        let a = o.krok(p(61.0, false, false, false));
        assert_eq!(a, Akcie { riadok_po_s: Some(61), ukaz: false, zavri: false }, "film hrá – len riadok");
        assert_eq!(o.krok(p(300.0, false, false, false)), Akcie::default());
        assert!(o.krok(p(301.0, false, false, true)).ukaz, "po filme");
        // sieť sa objavila počas filmu → nič neostane
        let mut o = OznamBezSiete::default();
        o.krok(p(61.0, false, false, false));
        assert_eq!(o.krok(p(70.0, true, true, false)), Akcie::default(), "panel nebol – nič na zavretie");
        assert_eq!(o.krok(p(80.0, true, true, true)), Akcie::default());
    }

    /// **H355:** po OK sa v tom istom výpadku neukáže znova; po návrate a ďalšej strate siete (60 s) áno.
    #[test]
    fn h355_po_ok_len_po_navrate_a_strate_siete() {
        let mut o = OznamBezSiete::default();
        assert!(o.krok(p(61.0, false, false, true)).ukaz);
        o.potvrdeny();
        for t in [62.0, 200.0, 3600.0] {
            assert_eq!(o.krok(p(t, false, false, true)), Akcie::default(), "{t} s");
        }
        // sieť sa vrátila – nič na zavretie (panel bol potvrdený)
        assert_eq!(o.krok(p(3601.0, true, true, true)), Akcie::default());
        // kábel vytiahnutý – po 60 s znova riadok aj oznam
        assert_eq!(o.krok(p(4000.0, false, false, true)), Akcie::default());
        assert_eq!(o.krok(p(4059.0, false, false, true)), Akcie::default());
        let a = o.krok(p(4060.0, false, false, true));
        assert_eq!(a, Akcie { riadok_po_s: Some(60), ukaz: true, zavri: false });
    }

    /// **H355:** Domov oznam neprijal (nebežal) – ukáže sa v ďalšom kroku, riadok len raz.
    #[test]
    fn h355_domov_nebezal() {
        let mut o = OznamBezSiete::default();
        assert!(o.krok(p(61.0, false, false, true)).ukaz);
        o.neukazany();
        assert_eq!(
            o.krok(p(62.0, false, false, true)),
            Akcie { riadok_po_s: None, ukaz: true, zavri: false }
        );
    }

    /// **H355:** sieť je od začiatku – nič, ani po hodine.
    #[test]
    fn h355_so_sietou_nic() {
        let mut o = OznamBezSiete::default();
        for t in [1.0, 61.0, 3600.0] {
            assert_eq!(o.krok(p(t, true, true, true)), Akcie::default());
        }
    }

    /// **H355:** vývojový režim (krabičky vlastníka bez `rezim=pouzivatel`) nič – ani bez siete, ani s televízorom.
    #[test]
    fn h355_vyvojovy_rezim_nic() {
        assert!(sledovat(true, true, true));
        for (pouzivatel, tv, internet) in [(false, true, true), (true, false, true), (true, true, false)] {
            assert!(!sledovat(pouzivatel, tv, internet), "{pouzivatel} {tv} {internet}");
        }
    }

    /// **H355:** riadok denníka s menom čipu siete (PHY) – IP1001 (X96) aj RTL8211F.
    #[test]
    fn h355_riadok() {
        assert_eq!(
            riadok(60, Some("eth0"), Some("ICPlus IP1001 (0x02430d90)"), false, false),
            "SIET_BEZ_SPOJENIA po_s=60 rozhranie=eth0 cip=ICPlus_IP1001_(0x02430d90) linka=nie ip=nie (H355)"
        );
        assert_eq!(
            riadok(61, Some("eth0"), Some("RTL8211F Gigabit Ethernet"), true, false),
            "SIET_BEZ_SPOJENIA po_s=61 rozhranie=eth0 cip=RTL8211F_Gigabit_Ethernet linka=ano ip=nie (H355)"
        );
        assert!(riadok(60, None, None, false, false).contains("rozhranie=- cip=- linka=nie ip=nie"));
    }
}
