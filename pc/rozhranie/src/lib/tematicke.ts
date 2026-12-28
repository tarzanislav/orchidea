import type { MenoIkony } from '../komponenty/Ikona.svelte'
/** Kedy sa tematický zoznam ukazuje. Dni sú mesiac × 100 + deň, rovnaké pravidlá má `ZOZNAMY.TXT` v ORCHIDEI OS. */
export type Obdobie = { druh: 'stale' } | { druh: 'dni'; od: number; do: number } | { druh: 'sviatok'; co: string }
export interface Tematicky {
  id: string; nazov: string; kedy: Obdobie; tituly?: string[]; ikona?: MenoIkony; kresba?: string
  /** Zoznam z Mojich zoznamov, z ktorého vznikol; tituly berie z neho. */
  z?: string
  pre?: 'mna' | 'vsetci'; cs?: string; en?: string
  /** Tituly, ktoré sú práve uverejnené; keď sa líšia od zoznamu, ponúkne sa uverejniť zmeny. */
  uverejnene?: string[]
}
/** V návrhu je deň pevný, aby bola ukážka vždy rovnaká. */
export const DNES = new Date(2026, 11, 28)
const d = (rok: number, md: number, o = 0) => new Date(rok, Math.floor(md / 100) - 1, (md % 100) + o)
function velkaNoc(r: number): Date {
  const a = r % 19, b = Math.floor(r / 100), c = r % 100, e = b % 4, g = Math.floor((8 * b + 13) / 25), h = (19 * a + b - Math.floor(b / 4) - g + 15) % 30
  const l = (32 + 2 * e + 2 * Math.floor(c / 4) - h - (c % 4)) % 7, m = Math.floor((a + 11 * h + 22 * l) / 451), n = h + l - 7 * m + 114
  return new Date(r, Math.floor(n / 31) - 1, (n % 31) + 1)
}
/** Štvrtá nedeľa pred 25. decembrom. */
const advent = (r: number) => d(r, 1224, -new Date(r, 11, 24).getDay() - 21)
const plus = (x: Date, n: number) => new Date(x.getFullYear(), x.getMonth(), x.getDate() + n)
/** Začiatky ročných období sú tu zaokrúhlené na deň, motor ich vie presne. */
export const SVIATKY: Record<string, { nazov: string; rozsah: (rok: number) => [Date, Date] }> = {
  vianoce: { nazov: 'Vianoce', rozsah: (r) => [advent(r), d(r + 1, 108)] },
  valentin: { nazov: 'Valentín', rozsah: (r) => [d(r, 211), d(r, 216)] },
  mdz: { nazov: 'MDŽ', rozsah: (r) => [d(r, 306), d(r, 309)] },
  velkanoc: { nazov: 'Veľká noc', rozsah: (r) => [plus(velkaNoc(r), -7), plus(velkaNoc(r), 1)] },
  snp: { nazov: 'SNP', rozsah: (r) => [d(r, 827), d(r, 830)] },
  jar: { nazov: 'Jar', rozsah: (r) => [d(r, 320), d(r, 620)] },
  leto: { nazov: 'Leto', rozsah: (r) => [d(r, 621), d(r, 922)] },
  jesen: { nazov: 'Jeseň', rozsah: (r) => [d(r, 923), d(r, 1130)] },
  zima: { nazov: 'Zima', rozsah: (r) => [d(r, 1201), d(r + 1, 319)] },
}
/** Najbližšie obdobie, ktoré ešte neskončilo; null = zoznam platí stále. */
export function rozsah(o: Obdobie, dnes = DNES): [Date, Date] | null {
  if (o.druh === 'stale') return null
  const r = dnes.getFullYear()
  for (const rok of [r - 1, r, r + 1]) {
    const [od, po] = o.druh === 'sviatok' ? SVIATKY[o.co]!.rozsah(rok) : [d(rok, o.od), d(o.do < o.od ? rok + 1 : rok, o.do)]
    if (po >= dnes) return [od, po]
  }
  return null
}
export const plati = (o: Obdobie, dnes = DNES) => { const x = rozsah(o, dnes); return !x || x[0] <= dnes }
export const denMesiac = (x: Date) => `${x.getDate()}. ${x.getMonth() + 1}.`
export function obdobieText(o: Obdobie) { const x = rozsah(o); return x ? `${denMesiac(x[0])} – ${denMesiac(x[1])}` : 'po celý rok' }
/** Verejné zoznamy, rovnaké ako v ORCHIDEI OS. Kým zoznam nemá v knižnici žiadny titul, v ponuke nie je. */
export const VEREJNE: Tematicky[] = [
  { id: 'vianoce-czsk', nazov: 'Vianoce CZ/SK', kedy: { druh: 'sviatok', co: 'vianoce' }, ikona: 'stromcek', kresba: 'vianoce', tituly: ['d13', 'd16', 'd2', 'd4', 'dazd'] },
  { id: 'vianoce', nazov: 'Vianoce', kedy: { druh: 'sviatok', co: 'vianoce' }, ikona: 'stromcek', kresba: 'vianoce', tituly: ['d10', 'd6', 'd23', 'd21'] },
  { id: 'valentin', nazov: 'Valentín', kedy: { druh: 'sviatok', co: 'valentin' } },
  { id: 'jarne-prazdniny', nazov: 'Jarné prázdniny', kedy: { druh: 'dni', od: 201, do: 314 } },
  { id: 'mdz', nazov: 'MDŽ', kedy: { druh: 'sviatok', co: 'mdz' } },
  { id: 'velka-noc', nazov: 'Veľká noc', kedy: { druh: 'sviatok', co: 'velkanoc' } },
  { id: 'snp', nazov: 'SNP', kedy: { druh: 'sviatok', co: 'snp' } },
  { id: 'zima', nazov: 'Zima', kedy: { druh: 'sviatok', co: 'zima' }, ikona: 'vlocka', kresba: 'zimne-sporty', tituly: ['d1', 'd15', 'd7', 'lad'] },
  { id: 'jar', nazov: 'Jar', kedy: { druh: 'sviatok', co: 'jar' } },
  { id: 'leto', nazov: 'Leto', kedy: { druh: 'sviatok', co: 'leto' } },
  { id: 'jesen', nazov: 'Jeseň', kedy: { druh: 'sviatok', co: 'jesen' } },
  { id: 'fond', nazov: 'Zlatý fond CZ/SK', kedy: { druh: 'stale' }, ikona: 'pohar', kresba: 'film' },
  { id: 'rozpravky', nazov: 'Rozprávky', kedy: { druh: 'stale' }, ikona: 'kniha', kresba: 'rozpravka' },
]
