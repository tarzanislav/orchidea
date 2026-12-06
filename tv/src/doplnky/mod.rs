//! Obrazovky doplnkov LÝRY (`claude/lyra-doplnky.md`, časť 4 – C): správa doplnkov; ďalej katalógy, detail
//! a prúdy. Model a kreslenie nezávislé od hostiteľa (sieť, uloženie a klient doplnkov robí KLÍČ – A, F). Meno
//! protokolu ani aplikácie sa nikde nepíše (pravidlo S2).

pub mod detail;
pub mod prehlad;
pub mod prudy;
pub mod sprava;

pub use detail::{
    DetailDoplnku, DielDoplnku, OdozvaDetailuDoplnku, PrikazDetailuDoplnku, UdajeDetailuDoplnku,
    UdalostDetailuDoplnku,
};
pub use prehlad::{
    KartaDoplnku, OdozvaPrehladu, PrehladDoplnkov, PrikazPrehladu, RiadokKatalogu, TvarKarty,
    UdalostPrehladu, ZameraniePrehladu, ZiadostRiadku,
};
pub use prudy::{DovodPrudu, OdozvaPrudov, PrikazPrudov, PrudZoznamu, UdalostPrudov, ZoznamPrudov};
pub use sprava::{
    AkciaDoplnku, ChybaDoplnku, DoplnokZoznamu, OdozvaDoplnkov, PrikazDoplnkov, SpravaDoplnkov, StavDoplnkov,
    UdalostDoplnkov,
};
