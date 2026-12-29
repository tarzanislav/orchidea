//! Stopy zvuku, ako ich vidí prehrávač: predvolená podľa jazyka a všetky jazyky aj vtedy, keď sa číta len jeden.

use lyra_prud::volba_zvuku::{VolbaZvuku, zakladny_jazyk};
use orchidea_jadro::Vysledok;
use orchidea_media::kontajner::{FormatKontajnera, Kapitola, Kontajner, PolohaPaketu, Posun};
use orchidea_media::stopa::DruhStopy;
use orchidea_media::znacky::Znacky;
use orchidea_media::{Paket, Stopa};

/// Komentár tvorcov alebo opis pre nevidiacich; sám sa nevyberie.
fn nie_je_dej(s: &Stopa) -> bool {
    let m = s.meno.as_deref().map(lyra_iptv::bez_diakritiky).unwrap_or_default();
    ["koment", "comment", "descri", "popis", "nevidiac"].iter().any(|x| m.contains(x))
}

/// Označí ako predvolenú prvú stopu zvuku v najžiadanejšom jazyku. Keď taká nie je, ostane predvolená zo súboru.
pub fn uprednostni(k: Box<dyn Kontajner>, jazyky: &[String]) -> Box<dyn Kontajner> {
    let zvuky = || k.stopy().iter().enumerate().filter(|(_, s)| s.druh == DruhStopy::Zvuk);
    let v_jazyku = |j: &String| {
        let j = zakladny_jazyk(j);
        let sedi = |s: &Stopa| s.jazyk.as_deref().is_some_and(|x| zakladny_jazyk(x) == j);
        zvuky().find(|(_, s)| sedi(s) && !nie_je_dej(s)).map(|x| x.0)
    };
    let vybrana = jazyky.iter().find_map(v_jazyku);
    let Some(i) = vybrana.filter(|_| zvuky().count() > 1) else { return k };
    let mut stopy = k.stopy().to_vec();
    for (n, s) in stopy.iter_mut().enumerate().filter(|(_, s)| s.druh == DruhStopy::Zvuk) {
        s.predvolena = n == i;
    }
    Box::new(IneStopy { k, stopy, presun: None })
}

/// Ku stope zvuku, ktorá sa číta, pridá stopy ostatných vydaní HLS. Druhá hodnota = index prvej z nich (`None` = vydania
/// na výber nie sú).
pub(super) fn vsetky_vydania(
    k: Box<dyn Kontajner>,
    volba: &VolbaZvuku,
    ziadane: Option<usize>,
) -> (Box<dyn Kontajner>, Option<usize>) {
    let vydania = volba.vydania();
    let prva = k.stopy().iter().position(|s| s.druh == DruhStopy::Zvuk);
    // samostatné vydanie je jediný zvuk a ide za stopami obrazu
    let Some(prva) = prva.filter(|i| i + 1 == k.stopy().len() && vydania.len() > 1) else {
        return (k, None);
    };
    // vybrané vydanie sa nemuselo otvoriť a hrá náhradné: zvuk je dôležitejší než jeho meno
    let cita = ziadane.or(volba.aktualne()).unwrap_or(0).min(vydania.len() - 1);
    let mut stopy = k.stopy().to_vec();
    let vzor = stopy.remove(prva);
    for (i, v) in vydania.iter().enumerate() {
        let mut s = vzor.clone();
        s.cislo += (i as u64) << 32;
        (s.jazyk, s.meno, s.predvolena) = (v.jazyk.clone(), v.meno.clone(), i == cita);
        let kanalov = v.kanalov.filter(|_| i != cita).and_then(|k| u8::try_from(k).ok());
        if let (Some(z), Some(k)) = (&mut s.zvuk, kanalov) {
            z.kanalov = k;
        }
        stopy.push(s);
    }
    (Box::new(IneStopy { k, stopy, presun: Some((prva, prva + cita)) }), Some(prva))
}

/// Kontajner s inak opísanými stopami; `presun` = pakety prvej stopy patria druhej.
#[derive(Debug)]
struct IneStopy {
    k: Box<dyn Kontajner>,
    stopy: Vec<Stopa>,
    presun: Option<(usize, usize)>,
}

impl Kontajner for IneStopy {
    fn format(&self) -> FormatKontajnera {
        self.k.format()
    }

    fn stopy(&self) -> &[Stopa] {
        &self.stopy
    }

    fn trvanie_ns(&self) -> Option<i64> {
        self.k.trvanie_ns()
    }

    fn zaciatok_ns(&self) -> Option<i64> {
        self.k.zaciatok_ns()
    }

    fn dalsi_paket(&mut self) -> Vysledok<Option<Paket>> {
        let mut p = self.k.dalsi_paket()?;
        if let (Some(p), Some((zo, na))) = (&mut p, self.presun)
            && p.stopa == zo
        {
            p.stopa = na;
        }
        Ok(p)
    }

    fn caka_na_udaje(&self) -> bool {
        self.k.caka_na_udaje()
    }

    fn posun(&mut self, ciel_ns: i64, sposob: Posun) -> Vysledok<i64> {
        self.k.posun(ciel_ns, sposob)
    }

    fn znacky(&self) -> Option<&Znacky> {
        self.k.znacky()
    }

    fn kapitoly(&self) -> &[Kapitola] {
        self.k.kapitoly()
    }

    fn polohy_stopy(&self, stopa: usize) -> Option<Vec<PolohaPaketu>> {
        self.k.polohy_stopy(stopa)
    }

    fn paket_na(&mut self, stopa: usize, poloha: &PolohaPaketu) -> Vysledok<Option<Paket>> {
        self.k.paket_na(stopa, poloha)
    }
}
