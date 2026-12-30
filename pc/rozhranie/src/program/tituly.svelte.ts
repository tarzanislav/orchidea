import { prikaz, type DruhVod, type VodTitul, type VodZoznam } from './most'
const STRANA = 60
/** Tituly jedného druhu: obľúbené, pozerané alebo nájdené. Chodia po stranách, pýta sa len na tie, ktoré vidno. */
export class Tituly {
  celkom = $state<number | null>(null)
  nacitava = $state(false)
  chyba = $state('')
  #strany = $state.raw(new Map<number, VodTitul[]>())
  #bezi = new Set<number>()
  #vidno: [number, number] = [0, 1]
  /** čo sa hľadá; bez toho sa ukážu `moje` */
  #hladat = ''
  /** číslo hľadania; odpoveď na staršie sa zahodí */
  #kolke = 0
  constructor(readonly druh: DruhVod, readonly moje: 'oblubene' | 'historia' | null) {}
  na(i: number): VodTitul | undefined { return this.#strany.get(Math.floor(i / STRANA))?.[i % STRANA] }
  #cisla() { const z = []; for (let n = Math.floor(this.#vidno[0] / STRANA); n * STRANA < this.#vidno[1]; n++) z.push(n); return z }
  async #strana(n: number, znova = false) {
    const v = this.#kolke, bezi = this.#bezi
    if (bezi.has(n)) return
    bezi.add(n)
    try {
      const o = await prikaz<VodZoznam>('vod_zoznam', { druh: this.druh, kategoria: null, moje: this.moje, hladat: this.#hladat, radenie: this.moje === 'historia' ? '' : 'nazov', od: n * STRANA, pocet: STRANA, znova })
      if (v !== this.#kolke) return
      Object.assign(this, { celkom: o.celkom, nacitava: o.nacitava, chyba: '' })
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
  /** Nové hľadanie. Kým nepríde odpoveď, ostane vidieť predošlý výsledok. */
  async hladaj(text: string) {
    this.#kolke++
    this.#bezi = new Set()
    this.#hladat = text
    this.#vidno = [0, 1]
    const v = this.#kolke
    await this.#strana(0)
    if (v === this.#kolke) this.#strany = new Map([...this.#strany].filter(([n]) => n === 0))
  }
}
