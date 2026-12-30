//! **Poradie vzoriek:** dekodéry dávajú blok po kanáloch (celý ľavý, potom celý pravý), merače, vokodér a obmedzovač
//! pracujú s prúdom, kde sa kanály striedajú po vzorkách.

/// Blok po kanáloch → striedavo; `von` sa prepíše. Neúplný rámec na konci sa vynechá.
pub fn striedavo(po_kanaloch: &[f32], kanaly: usize, von: &mut Vec<f32>) {
    von.clear();
    let ramcov = po_kanaloch.len() / kanaly.max(1);
    von.reserve(ramcov * kanaly);
    for i in 0..ramcov {
        von.extend((0..kanaly).map(|k| po_kanaloch[k * ramcov + i]));
    }
}

/// Striedavé vzorky → blok po kanáloch rovnakej dĺžky.
pub fn po_kanaloch(striedave: &[f32], kanaly: usize, von: &mut [f32]) {
    let ramcov = von.len() / kanaly.max(1);
    for (i, ramec) in striedave.chunks_exact(kanaly.max(1)).take(ramcov).enumerate() {
        for (k, x) in ramec.iter().enumerate() {
            von[k * ramcov + i] = *x;
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn tam_a_spat() {
        let blok = [1.0, 2.0, 3.0, 10.0, 20.0, 30.0];
        let mut s = Vec::new();
        striedavo(&blok, 2, &mut s);
        assert_eq!(s, [1.0, 10.0, 2.0, 20.0, 3.0, 30.0]);
        let mut b = [0.0; 6];
        po_kanaloch(&s, 2, &mut b);
        assert_eq!(b, blok);
        striedavo(&[], 2, &mut s);
        assert!(s.is_empty());
    }
}
