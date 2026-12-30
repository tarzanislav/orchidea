import { naPrehravac, prikaz, type CoPrehrat, type StavPrehravaca } from './most'
/* Stav prehrávača pre stránky. Udalosť príde pri zmene, nie pri plynutí času; polohu medzi nimi dopočíta `poloha()`. */
class Hrac {
  s = $state.raw<StavPrehravaca | null>(null)
  #prijate = 0
  #cas = $state(0)
  #cakaju = new Set<() => void>()
  constructor() {
    naPrehravac((s) => { this.#prijate = this.#cas = performance.now(); this.s = s; for (const f of this.#cakaju) f() })
    setInterval(() => { if (this.s?.stav === 'hra') this.#cas = performance.now() }, 100)
  }
  get poloha(): number {
    const s = this.s
    if (!s) return 0
    return s.stav === 'hra' ? Math.min(s.trvanie_ms ?? Infinity, s.poloha_ms + Math.max(0, this.#cas - this.#prijate)) : s.snimka_od_ms ?? s.poloha_ms
  }
  /** Počká na stav, ktorý vyhovuje, najviac `ms`. */
  pockaj(vyhovuje: (s: StavPrehravaca) => boolean, ms: number) {
    return new Promise<void>((hotovo) => {
      const skus = () => { if (this.s && vyhovuje(this.s)) koniec() }
      const koniec = () => { clearTimeout(c); this.#cakaju.delete(skus); hotovo() }
      const c = setTimeout(koniec, ms)
      this.#cakaju.add(skus)
    })
  }
  urob = (urob: string, v: Record<string, unknown> = {}) => prikaz('prehravac', { urob, ...v })
  prehraj = (co: CoPrehrat, od_ms?: number) => this.urob('prehrat', { co, od_ms })
}
export const hrac = new Hrac()
