import { prikaz, type DruhVod, type PozrietRelacia, type VodTitul, type VodZoznam } from './most'
import { app, nacitajLoga, obnov, obnovStranky } from './stav.svelte'
import { hra } from './hra.svelte'
import { znovaPlagaty } from './vod.svelte'
import { ziva } from './zivaUdaje.svelte'
/* Moje v Televízii: Obľúbené, História a Na zhliadnutie. */
const STRANA = 60
/** Obľúbené alebo pozerané tituly jedného druhu. Chodia po stranách, pýta sa len na tie, ktoré vidno. */
class Tituly {
  celkom = $state<number | null>(null)
  nacitava = $state(false)
  chyba = $state('')
  #strany = $state.raw(new Map<number, VodTitul[]>())
  #bezi = new Set<number>()
  #vidno: [number, number] = [0, 1]
  constructor(readonly druh: DruhVod, readonly moje: 'oblubene' | 'historia') {}
  na(i: number): VodTitul | undefined { return this.#strany.get(Math.floor(i / STRANA))?.[i % STRANA] }
  #cisla() { const z = []; for (let n = Math.floor(this.#vidno[0] / STRANA); n * STRANA < this.#vidno[1]; n++) z.push(n); return z }
  async #strana(n: number, znova = false) {
    if (this.#bezi.has(n)) return
    this.#bezi.add(n)
    try {
      const o = await prikaz<VodZoznam>('vod_zoznam', { druh: this.druh, kategoria: null, moje: this.moje, hladat: '', radenie: this.moje === 'historia' ? '' : 'nazov', od: n * STRANA, pocet: STRANA, znova })
      Object.assign(this, { celkom: o.celkom, nacitava: o.nacitava, chyba: '' })
      this.#strany = new Map(this.#strany).set(n, o.polozky)
    } catch (e) { Object.assign(this, { chyba: (e as Error).message, nacitava: false }) } finally { this.#bezi.delete(n) }
  }
  vidno = (od: number, po: number) => { this.#vidno = [od, Math.max(po, 1)]; for (const n of this.#cisla()) if (!this.#strany.has(n)) void this.#strana(n) }
  /** Znova sa spýta na to, čo je vidieť; ostatné strany zahodí, aby neukazovali starý stav. */
  async obnov(znova = false) {
    const z = this.#cisla()
    await Promise.all(z.map((n) => this.#strana(n, znova)))
    if ([...this.#strany.keys()].some((n) => !z.includes(n))) this.#strany = new Map([...this.#strany].filter(([n]) => z.includes(n)))
  }
}
class Moje {
  tituly: Record<DruhVod, Tituly>
  /** pozerané stanice od poslednej; pri Obľúbených je to Môj program */
  historia = $state.raw<string[] | null>(null)
  viditelne = $state.raw<string[]>([])
  /** kde bola stránka posunutá */
  posun = 0
  #stare = true
  #odtlacok = ''
  constructor(readonly co: 'oblubene' | 'historia') { this.tituly = { film: new Tituly('film', co), serial: new Tituly('serial', co) } }
  vidno = (id: string[]) => { if (id.join() !== this.viditelne.join()) { this.viditelne = id; void obnov() } }
  /** Kedy skončí najbližšia viditeľná relácia; vtedy sa treba spýtať znova. */
  koniec = $derived(Math.min(...this.viditelne.flatMap((k) => ziva.prave(k)?.teraz?.do ?? [])))
  /** Stránka sa otvorila alebo sa na nej niečo zmenilo: tituly si pri najbližšom obnovení vypýta znova. */
  zastaralo() { this.#stare = true }
  async obnov() {
    if (!app.stav?.ucet || app.titul) return
    if (this.co === 'historia') this.historia = await prikaz<string[]>('historia')
    if (app.stav.vod) {
      const o = JSON.stringify([app.stahovanie?.navrh.map((p) => p.kluc), app.stahovanie?.ulohy.map((u) => [u.id, u.stav]), hra.zmena])
      const z = Object.values(this.tituly).filter((t) => this.#stare || t.nacitava || o !== this.#odtlacok)
      this.#stare = false
      this.#odtlacok = o
      znovaPlagaty()
      await Promise.all(z.map((t) => t.obnov()))
    }
    await ziva.nacitajPrave(this.viditelne)
    await nacitajLoga(this.viditelne)
  }
  async vymaz() { await prikaz('historia', { urob: 'vymazat' }); this.zastaralo(); await obnov() }
}
export const moje = { oblubene: new Moje('oblubene'), historia: new Moje('historia') }

class Pozriet {
  polozky = $state.raw<PozrietRelacia[] | null>(null)
  /** o koľko sa hodiny posunuli od posledného obnovenia */
  posun = $state(0)
  teraz = $derived((app.stav?.teraz ?? 0) + this.posun)
  /** Kedy sa najbližšia relácia začne alebo skončí; vtedy sa presunie do inej skupiny. */
  zmena = $derived(Math.min(...(this.polozky ?? []).flatMap((p) => [p.od, p.do]).filter((t) => t > (app.stav?.teraz ?? 0))))
  async obnov() {
    this.posun = 0
    this.polozky = (await prikaz<{ polozky: PozrietRelacia[] }>('na_zhliadnutie')).polozky
    await nacitajLoga(this.polozky.map((p) => p.stanica))
  }
}
export const pozriet = new Pozriet()
obnovStranky.oblubene = () => moje.oblubene.obnov()
obnovStranky.historia = () => moje.historia.obnov()
obnovStranky.pozriet = () => pozriet.obnov()
