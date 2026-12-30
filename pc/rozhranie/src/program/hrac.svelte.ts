import { hra } from './hra.svelte'
import { prikaz, type CoPrehrat, type StavPrehravaca } from './most'
/* Prehrávač pre orezanie. Stav a dopočítaný čas sú tie isté ako pri pozeraní (`hra`), len príkazy vracajú chybu a dá sa
   počkať na výsledok. */
const cakaju = new Set<(s: StavPrehravaca) => void>()
hra.poslucha.add((s) => { for (const f of cakaju) f(s) })
export const hrac = {
  get s() { return hra.s },
  get poloha() { const s = hra.s; return s ? (s.stav === 'hra' ? hra.poloha : s.snimka_od_ms ?? s.poloha_ms) : 0 },
  /** Počká na stav, ktorý vyhovuje, najviac `ms`. */
  pockaj: (vyhovuje: (s: StavPrehravaca) => boolean, ms: number) => new Promise<void>((hotovo) => {
    const skus = (s: StavPrehravaca) => { if (vyhovuje(s)) koniec() }
    const koniec = () => { clearTimeout(c); cakaju.delete(skus); hotovo() }
    const c = setTimeout(koniec, ms)
    cakaju.add(skus)
  }),
  urob: (urob: string, v: Record<string, unknown> = {}) => prikaz('prehravac', { urob, ...v }),
  prehraj: (co: CoPrehrat, od_ms?: number) => prikaz('prehravac', { urob: 'prehrat', co, od_ms }),
}
