//! **H394, H440 – plagát Kinovne na Domove TV:** relácia S3 otvorená plagátom Domova TV (Pokračovať v sledovaní,
//! Novo pridané). H394: detail titulu hneď ([`RelaciaS3::otvor_z_domova_tv`]), Späť z neho zavrie reláciu
//! ([`RelaciaS3::spat_na_domov_tv`]). **H440 (posudok Fable 25. 12., bod 1 – pokračovanie na 1 stlačenie):** OK či ▶
//! – detail a hneď prehrávanie ([`RelaciaS3::prehraj_z_domova_tv`]). Presunuté zo `s3.rs` (strážca veľkosti H423).

use super::*;

impl RelaciaS3 {
    /// **H394 (vlastník 23. 12. 20:04 – plagáty Kinovne na Domove TV):** OK na plagáte Domova TV – detail titulu `id`
    /// hneď (súhrn `suhrn` z domova servera v pamäti do pamäte detailov – bez čakania na sieť), tlačidlo Prehrať
    /// zamerané (rozpozeraný titul: „Pokračovať (zostáva N min)“). Pod detailom je domov Kinovne z pamäte, ale Späť
    /// z detailu zavrie reláciu – návrat na Domov TV. Relácia vznikla [`RelaciaS3::nova_z_pamate`].
    pub fn otvor_z_domova_tv(&mut self, id: String, suhrn: Option<lyra_s3::SuhrnPolozky>) -> VysledokS3 {
        let mut v = VysledokS3::nic();
        if let Some(s) = suhrn.filter(|s| s.id == id) {
            crate::s3_detail::zamkni(&self.detail_hned.pamat).suhrny.vloz(&s);
        }
        // detail nemá ľavé menu – zameranie v obsahu (nova_z_pamate zameria menu); obraz domova Kinovne z pamäte
        // (H62 – `navrat`) neplatí, na obrazovku ide detail
        if self.menu.v_menu() {
            let _ = self.menu.zameraj(false);
        }
        self.navrat = None;
        self.domov_tv = Some(id.clone());
        v.zaznam.push("S3: detail z Domova TV (plagát Kinovne)".into());
        self.akcia(orchidea_tv::s3::AkciaS3::Otvor(id), &mut v);
        if v.krok == KrokS3::Nic {
            v.krok = KrokS3::Kresli;
        }
        v
    }

    /// **H440 (posudok Fable 25. 12., bod 1 – pokračovanie na 1 stlačenie):** plagát Kinovne na Domove TV, OK či ▶ –
    /// detail titulu ako [`RelaciaS3::otvor_z_domova_tv`] a **hneď prehrávanie** ako tlačidlo Prehrať v detaile:
    /// `od_zaciatku = false` od uloženej polohy (Pokračovať v sledovaní), `true` od začiatku (Novo pridané); seriál –
    /// diel vyberie vlákno ako Prehrať v detaile seriálu (rozpozeraný, inak prvý nepozretý). Okno „Pripravujem
    /// film…“ nad detailom, film prehrá hostiteľ ako z detailu; po filme detail (nová poloha), Späť → Domov TV.
    /// Keď detail z pamäte nie je (čaká na server) alebo sa práve pripravuje iný plán, ostane len detail.
    pub fn prehraj_z_domova_tv(
        &mut self,
        id: String,
        od_zaciatku: bool,
        suhrn: Option<lyra_s3::SuhrnPolozky>,
    ) -> VysledokS3 {
        let mut v = self.otvor_z_domova_tv(id.clone(), suhrn);
        let serial = match &self.obrazovka {
            ObrazovkaS3::Detail(d) if d.id() == id => d.je_serial(),
            _ => {
                v.zaznam.push("S3: prehrať z Domova TV – detail ešte nie je, ostáva detail (H440)".into());
                return v;
            }
        };
        if self.plan_od.is_some_and(|t| t.elapsed() < PLAN_CAKA) {
            v.zaznam.push("S3: prehrať z Domova TV – plán sa ešte pripravuje, ostáva detail (H440)".into());
            return v;
        }
        v.zaznam.push(format!(
            "S3: prehrať z Domova TV ({}) – žiadam plán (H440)",
            match (serial, od_zaciatku) {
                (true, _) => "seriál – vyberám diel",
                (false, false) => "od uloženej polohy",
                (false, true) => "od začiatku",
            }
        ));
        self.film = Some(id.clone());
        self.plan_od = Some(Instant::now());
        self.okno_pripravy(true, &mut v);
        v.prikazy.push(if serial {
            PrikazS3::PlanSerialu { serial: id }
        } else {
            PrikazS3::Plan { polozka: id, od_zaciatku }
        });
        v.krok = KrokS3::Kresli;
        v
    }

    /// **H394:** Späť má zavrieť reláciu – na obrazovke je detail otvorený z Domova TV (nie detail otvorený z neho).
    pub(super) fn spat_na_domov_tv(&self) -> bool {
        match (&self.domov_tv, &self.obrazovka) {
            (Some(id), ObrazovkaS3::Detail(d)) => {
                d.id() == id && !self.spat.iter().any(|o| matches!(o, ObrazovkaS3::Detail(_)))
            }
            _ => false,
        }
    }
}
