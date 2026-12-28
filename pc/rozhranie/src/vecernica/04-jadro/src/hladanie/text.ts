// SPDX-License-Identifier: Apache-2.0
/** Malé písmená bez diakritiky. Počet znakov sa nemení, takže sedia aj pozície. */
export function hladkaj(text: string): string {
  let v = '';
  for (const znak of text.normalize('NFC')) {
    const casti = znak.normalize('NFD');
    // iba skutočná diakritika; napríklad kórejské slabiky ostanú celé
    const z = (casti.length > 1 && /[\u0300-\u036f]/.test(casti[1]) ? casti[0] : znak).toLowerCase();
    v += z.length === znak.length ? z : znak;
  }
  return v;
}

/**
 * Názov na porovnanie: malé písmená, latinka bez diakritiky, bez interpunkcie.
 * Iné písma ostávajú celé (hladkaj by z kórejčiny nechal len začiatky slabík).
 */
export function klucNazvu(nazov: string | undefined): string {
  return (nazov ?? '').normalize('NFD').replace(/(\p{Script=Latin})\p{Mn}+/gu, '$1').normalize('NFC')
    .toLowerCase().replace(/[^\p{L}\p{N}\p{M}]+/gu, ' ').trim();
}
