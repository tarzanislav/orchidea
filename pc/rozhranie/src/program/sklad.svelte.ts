import { prikaz } from './most'
const NAJVIAC = 600
/** Obrázky, ktoré sťahuje alebo zmenšuje program na pozadí. Pýta sa len to, čo je práve vidieť; nový zoznam v programe nahrádza
    predošlý, preto sa pri dvoch tvaroch striedajú. Po každej udalosti sa znova spýta na to, čo ešte chýba. */
export class SkladObrazkov<T extends string> {
  /** obrázky podľa tvaru a kľúča */
  #z: Record<T, Record<string, string>> = $state()!
  /** kto čo práve ukazuje: stránka, lišta dole, rad skladieb */
  #vidno = new Map<string, Partial<Record<T, string[]>>>()
  #caka = false
  #bezi = false
  #znova = false
  #casovac: ReturnType<typeof setTimeout> | undefined
  #tvary: T[]
  /** `sMam` = program chce celý zoznam a vedieť, čo už stránka má; inak sa pošle len to, čo chýba */
  constructor(readonly prikaz: string, tvary: T[], readonly sMam = true) { this.#tvary = [...tvary]; this.#z = Object.fromEntries(tvary.map((t) => [t, {}])) as Record<T, Record<string, string>> }
  daj(tvar: T, kluc: string): string | undefined { return this.#z[tvar][kluc] }
  ukaz(z: Partial<Record<T, string[]>>, kto = 'stranka') {
    this.#vidno.set(kto, z)
    clearTimeout(this.#casovac)
    this.#casovac = setTimeout(() => void this.obnov(), 120)
  }
  #treba(t: T) { return [...new Set([...this.#vidno.values()].flatMap((v) => v[t] ?? []))] }
  #chyba(t: T) { return this.#treba(t).filter((k) => !this.#z[t][k]) }
  async obnov(pokus = 0) {
    if (this.#bezi) { this.#znova = true; return }
    this.#bezi = true
    try {
      do {
        this.#znova = false
        const z = this.#tvary.filter((t) => this.#chyba(t).length)
        // predošlá stránka ešte niečo sťahovala a táto už všetko má
        if (!z.length && this.#caka) z.push(this.#tvary[0]!)
        let nove = 0
        for (const t of z) {
          const kluce = (this.sMam ? this.#treba(t) : this.#chyba(t)).slice(0, 200), mam = this.#z[t], o = await prikaz<Record<string, string>>(this.prikaz, { kluce, tvar: t, ...(this.sMam ? { mam: kluce.filter((k) => mam[k]) } : {}) })
          nove += Object.keys(o).length
          Object.assign(mam, o)
          const v = Object.keys(mam), treba = new Set(this.#treba(t))
          for (const k of v.slice(0, Math.max(0, v.length - NAJVIAC))) if (!treba.has(k)) delete mam[k]
        }
        const chyba = this.#tvary.filter((t) => this.#chyba(t).length)
        this.#caka = !!chyba.length
        if (chyba.length > 1) { this.#tvary.reverse(); if (nove || pokus < 2) { clearTimeout(this.#casovac); this.#casovac = setTimeout(() => void this.obnov(nove ? 0 : pokus + 1), 3000) } }
      } while (this.#znova)
    } catch { /* bez obrázka ostane farebná karta s názvom */ } finally { this.#bezi = false }
  }
  zabudni = () => { for (const t of this.#tvary) this.#z[t] = {}; this.#vidno.clear() }
}
