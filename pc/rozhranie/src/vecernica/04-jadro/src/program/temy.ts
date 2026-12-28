// SPDX-License-Identifier: Apache-2.0
import type { Relacia, Stanica } from '../../../03-data/schema/program.ts';
import { hladkaj } from '../hladanie/text.ts';
import { vyrobaZOpisu } from './krajiny.ts';

/**
 * Témy delia celú ponuku podľa toho, o čo ide, nie podľa stanice. Jedna
 * relácia môže patriť do viacerých tém; čo sa nehodí do žiadnej, ostane
 * v poslednej skupine, aby sa nič nestratilo.
 */
export type Tema = 'umenie' | 'biografia' | 'film' | 'komedia' | 'krimi' | 'rozpravka' | 'deti' | 'dokument' | 'serial' | 'sport' | 'spravy' | 'zabava';
export type Forma = 'film' | 'serial' | 'ine';

export const TEMY: { id: Tema; nazov: string }[] = [
  { id: 'film', nazov: 'Celovečerné filmy' }, { id: 'komedia', nazov: 'Komédie' }, { id: 'krimi', nazov: 'Krimi a detektívky' },
  { id: 'biografia', nazov: 'Biografie' }, { id: 'umenie', nazov: 'Umelecké a klubové' },
  { id: 'rozpravka', nazov: 'Rozprávky' }, { id: 'deti', nazov: 'Pre deti' }, { id: 'dokument', nazov: 'Dokumenty' },
  { id: 'serial', nazov: 'Ostatné seriály' }, { id: 'sport', nazov: 'Šport' }, { id: 'spravy', nazov: 'Správy' }, { id: 'zabava', nazov: 'Zábava' },
];
/** Užšie delenie dokumentov podľa žánru. */
export const PODTEMY: Partial<Record<Tema, [zaner: string, nazov: string][]>> = {
  dokument: [['priroda', 'Prírodopisné'], ['historicky', 'Historické'], ['cestopis', 'Cestopisné'], ['veda', 'Vedecké']],
};

const minut = (r: Relacia) => (r.do - r.od) / 60_000;

/** Film, seriál, alebo iné vysielanie. Dlhý dokument či rozprávka bez častí je tiež film. */
export function forma(r: Relacia): Forma {
  if (r.tmdb) return r.tmdb.startsWith('tv/') ? 'serial' : 'film';
  if (r.druh === 'sport' || r.druh === 'spravy' || r.druh === 'zabava') return 'ine';
  if (r.druh === 'serial' || r.seria !== undefined || r.cast !== undefined) return 'serial';
  return r.druh === 'film' || minut(r) >= 60 ? 'film' : 'ine';
}

/** Stanice zamerané na umenie; ich filmy patria medzi klubové. */
export const jeUmeleckaStanica = (s: Pick<Stanica, 'nazov'>): boolean => /(^|[^a-z])(art|arte|kultura|mezzo)([^a-z]|$)/.test(hladkaj(s.nazov));

export function temyRelacie(r: Relacia, umeleckaStanica = false): Tema[] {
  const z = new Set(r.zanre), v: Tema[] = [], f = forma(r);
  const je = (t: Tema, ano: boolean) => { if (ano) v.push(t); };
  const komedia = z.has('komedia'), rozpravka = z.has('rozpravka');
  je('film', r.druh === 'film' && f === 'film' && !komedia && !rozpravka && minut(r) >= 60);
  je('komedia', komedia && f !== 'ine');
  je('krimi', z.has('krimi') && f !== 'ine');
  je('biografia', z.has('biografia'));
  je('umenie', r.druh === 'kultura' || z.has('umenie') || (umeleckaStanica && (f === 'film' || r.druh === 'dokument')));
  je('rozpravka', rozpravka);
  je('deti', r.druh === 'deti' || rozpravka);
  je('dokument', r.druh === 'dokument');
  if (f === 'serial' && v.length === 0) v.push('serial');
  if (r.druh === 'sport' || r.druh === 'spravy') v.push(r.druh);
  if (v.length === 0) v.push(r.druh === 'film' ? 'film' : 'zabava');
  return v;
}

const ZACIATOK = 90;
/**
 * Doplní, čo program prezradil iba slovom v opise: krajinu, rok a tri
 * témy, ktoré samostatnú kategóriu mávajú zriedka.
 */
export function doplnZTextu(r: Relacia): void {
  if (!r.krajiny?.length || r.rok === undefined) {
    const v = vyrobaZOpisu(r.opis);
    if (!r.krajiny?.length && v.krajiny.length) r.krajiny = v.krajiny;
    if (r.rok === undefined && v.rok) r.rok = v.rok;
  }
  const uvod = hladkaj(`${r.podnazov ?? ''} ${(r.opis ?? '').slice(0, ZACIATOK)}`);
  const pridaj = (zaner: string, ano: boolean) => { if (ano && !r.zanre.includes(zaner)) r.zanre.push(zaner); };
  pridaj('biografia', /\b(zivotopisn\w*|biografick\w*|biografia|biografie|biopic)\b/.test(uvod));
  pridaj('umenie', /\b(filmov\w+ klub\w*|klubov\w+ film\w*|artov\w+)\b/.test(uvod));
  if (r.druh === 'deti' || r.druh === 'film') pridaj('rozpravka', /\b(rozpravk[ay]|pohadk[ay])\b/.test(`${hladkaj(r.nazov)} ${uvod}`));
}
