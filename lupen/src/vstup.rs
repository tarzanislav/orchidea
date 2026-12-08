//! Vstup od okna (myš a klávesnica v bodoch plochy) a akcie pre ateliér.

/// Tlačidlo myši.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TlacidloMysi {
    Lave,
    Prave,
    Stredne,
}

/// Klávesy, ktorým Lupeň rozumie (ostatné rieši ateliér – povely, skratky).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Klaves {
    Tab,
    Enter,
    Medzera,
    Esc,
    Vlavo,
    Vpravo,
    Hore,
    Dole,
    Home,
    End,
    Backspace,
    Delete,
}

/// Prepínacie klávesy pri stlačení.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifikatory {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

/// Vstup v bodoch plochy (rovnaké súradnice ako rozloženie).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Vstup {
    /// pohyb myši
    Pohyb { x: f32, y: f32 },
    /// stlačenie tlačidla myši
    Stlac { x: f32, y: f32, tlacidlo: TlacidloMysi },
    /// pustenie tlačidla myši
    Pusti { x: f32, y: f32, tlacidlo: TlacidloMysi },
    /// myš opustila okno
    Opustila,
    /// kláves (s prepínacími klávesmi)
    Klaves { klaves: Klaves, mod_: Modifikatory },
    /// napísaný znak (už podľa rozloženia klávesnice)
    Znak(char),
}

/// Čo sa stalo – ateliér podľa toho zmení svoj stav. `I` je označenie prvku, ktoré si ateliér zvolil.
#[derive(Debug, Clone, PartialEq)]
pub enum Akcia<I> {
    /// stlačené tlačidlo (myšou – pustením nad ním, klávesnicou – Enter alebo medzera)
    Klik(I),
    /// nová hodnota posuvníka; `koniec` = posledná hodnota ťahania alebo krok klávesom (ateliér vtedy počíta plne,
    /// počas ťahania len náhľad)
    Hodnota { id: I, hodnota: f32, koniec: bool },
    /// prepínač alebo štítok prepnutý na `zapnute`
    Prepnute(I, bool),
    /// potvrdený text poľa (Enter, Tab alebo kliknutie mimo)
    Text(I, String),
    /// začalo sa písanie do poľa (kliknutie alebo Enter) – ateliér, ktorý písanie vedie sám (napr. číslo sa píše
    /// celé znova), si ho zapamätá; inak ho môže prehliadnuť
    ZacatePisanie(I),
    /// zameranie klávesnicou odišlo za posledný (dopredu) alebo pred prvý prvok plochy – ateliér ho dá ďalšej
    /// časti okna
    ZameranieVon { dopredu: bool },
}
