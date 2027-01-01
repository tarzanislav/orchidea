export interface Davka<T> { celkom: number; nacitava: boolean; polozky: T[]; pismena?: [string, number][] }
const STRANA = 60
/** Dlhý zoznam po stranách: pýta sa len na tie, ktoré vidno. */
export class Strany<T> {
  celkom = $state<number | null>(null)
  nacitava = $state(false)
  chyba = $state('')
  pismena = $state.raw<[string, number][]>([])
  #strany = $state.raw(new Map<number, T[]>())
  #bezi = new Set<number>()
  #vidno: [number, number] = [0, 1]
  /** číslo výberu; odpoveď na starší sa zahodí */
  #kolke = 0
  constructor(readonly ziadost: (od: number, pocet: number, znova: boolean) => Promise<Davka<T>>) {}
  na(i: number): T | undefined { return this.#strany.get(Math.floor(i / STRANA))?.[i % STRANA] }
  #cisla() { const z = []; for (let n = Math.floor(this.#vidno[0] / STRANA); n * STRANA < this.#vidno[1]; n++) z.push(n); return z }
  async #strana(n: number, znova = false) {
    const v = this.#kolke, bezi = this.#bezi
    if (bezi.has(n)) return
    bezi.add(n)
    try {
      const o = await this.ziadost(n * STRANA, STRANA, znova)
      if (v !== this.#kolke) return
      Object.assign(this, { celkom: o.celkom, nacitava: o.nacitava, chyba: '' })
      if (!n) this.pismena = o.pismena ?? []
      this.#strany = new Map(this.#strany).set(n, o.polozky)
    } catch (e) { if (v === this.#kolke) Object.assign(this, { chyba: (e as Error).message, nacitava: false }) } finally { bezi.delete(n) }
  }
  vidno = (od: number, po: number) => { this.#vidno = [od, Math.max(po, 1)]; for (const n of this.#cisla()) if (!this.#strany.has(n)) void this.#strana(n) }
  /** Znova sa spýta na to, čo je vidieť; ostatné strany zahodí, aby neukazovali starý stav. */
  async obnov(znova = false) {
    const z = this.#cisla()
    await Promise.all(z.map((n) => this.#strana(n, znova)))
    if ([...this.#strany.keys()].some((n) => !z.includes(n))) this.#strany = new Map([...this.#strany].filter(([n]) => z.includes(n)))
  }
  /** Zabudne všetko, čo má. */
  prazdne() { this.#kolke++; this.#bezi = new Set(); this.#vidno = [0, 1]; this.#strany = new Map(); this.celkom = null; this.pismena = [] }
  /** Iný výber (hľadanie, filter, zoradenie). Kým nepríde odpoveď, ostane vidieť predošlý výsledok. */
  async nove() {
    const v = ++this.#kolke
    this.#bezi = new Set()
    this.#vidno = [0, 1]
    await this.#strana(0)
    if (v === this.#kolke) this.#strany = new Map([...this.#strany].filter(([n]) => n === 0))
  }
}
