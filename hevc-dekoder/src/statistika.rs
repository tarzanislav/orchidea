//! Výsledky overenia bitovej zhody – spoločné pre 8-bitový aj 10-bitový dekodér.

/// Výsledky overenia bitovej zhody.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Statistika {
    /// dekódované obrazy
    pub obrazov: usize,
    /// obrazy s odtlačkom MD5 v SEI, ktorý sa zhoduje
    pub zhoda: usize,
    /// obrazy, ktorých odtlačok sa nezhoduje (poradie v dekódovaní, POC)
    pub nezhoda: Vec<(usize, i32)>,
    /// obrazy bez odtlačku MD5
    pub bez_odtlacku: usize,
    /// chyby dekódovania (poškodený tok, nepodporovaná vlastnosť)
    pub chyby: Vec<String>,
    /// preskočené obrazy RASL po náhodnom prístupe a obrazy pred prvým IRAP
    pub preskocene: usize,
    /// obrazy bez odkazov preskočené pri [`crate::Dekoder::preskakuj_nereferencne`]
    pub preskocene_nereferencne: usize,
    /// obrazy, ktoré nie sú IRAP, preskočené v režime [`crate::Dekoder::len_irap`]
    pub preskocene_len_irap: usize,
    /// opis rezov prvých obrazov s nezhodou (ladenie na diaľku – záznam CI)
    pub opis_nezhody: Vec<String>,
}

impl Statistika {
    /// Pripočíta výsledky ďalšieho dekodéra (pri zmene bitovej hĺbky toku).
    pub fn pridaj(&mut self, s: Statistika) {
        self.obrazov += s.obrazov;
        self.zhoda += s.zhoda;
        self.nezhoda.extend(s.nezhoda);
        self.bez_odtlacku += s.bez_odtlacku;
        self.chyby.extend(s.chyby);
        self.preskocene += s.preskocene;
        self.preskocene_nereferencne += s.preskocene_nereferencne;
        self.preskocene_len_irap += s.preskocene_len_irap;
        self.opis_nezhody.extend(s.opis_nezhody);
    }
}
