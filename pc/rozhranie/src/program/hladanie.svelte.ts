import { hra } from './hra.svelte'
import { PoleHladania } from './poleHladania.svelte'
import { app, cisty, nacitajLoga, obnov, obnovStranky } from './stav.svelte'
import { Tituly } from './tituly.svelte'
import { znovaPlagaty } from './vod.svelte'
import { ziva } from './zivaUdaje.svelte'
/* Jedno hľadanie v Televízii: stanice, filmy aj seriály. Hľadá sa v zoznamoch, ktoré už program má. */
const POCKAJ = 250
class Hladanie extends PoleHladania {
  tituly = { film: new Tituly('film', null), serial: new Tituly('serial', null) }
  /** Najprv tie, ktorých meno sa hľadaným začína. */
  stanice = $derived.by(() => {
    const q = cisty(this.text)
    if (!q) return []
    const z = app.stanice.map((s) => [cisty(s.meno), s] as const).filter(([m]) => m.includes(q))
    return [...z.filter(([m]) => m.startsWith(q)), ...z.filter(([m]) => !m.startsWith(q))].map(([, s]) => s)
  })
  viditelne = $state.raw<string[]>([])
  #spytaj: ReturnType<typeof setTimeout> | undefined
  #odtlacok = ''
  #stare = false
  koniec = $derived(Math.min(...this.viditelne.flatMap((k) => ziva.prave(k)?.teraz?.do ?? [])))
  vidno = (id: string[]) => { if (id.join() !== this.viditelne.join()) { this.viditelne = id; clearTimeout(this.#spytaj); if (id.length) this.#spytaj = setTimeout(() => void obnov(), POCKAJ) } }
  constructor() { super('tv', 'hladat', 'ziva') }
  protected async spytaj(t: string) { if (app.stav?.vod) await Promise.all(Object.values(this.tituly).map((x) => x.hladaj(t))) }
  zastaralo() { this.#stare = true }
  async obnov() {
    if (app.titul) return
    const o = JSON.stringify([app.stahovanie?.navrh.map((p) => p.kluc), app.stahovanie?.ulohy.map((u) => [u.id, u.stav]), hra.zmena])
    const z = this.hotove && app.stav?.vod ? Object.values(this.tituly).filter((t) => t.nacitava || this.#stare || (this.#odtlacok && o !== this.#odtlacok)) : []
    this.#odtlacok = o
    this.#stare = false
    znovaPlagaty()
    await Promise.all(z.map((t) => t.obnov()))
    if (!vypnute() && this.viditelne.length) await ziva.nacitajPrave(this.viditelne)
    await nacitajLoga(this.viditelne)
  }
}
/** Bez IPTV sa nepýta, čo na staniciach práve beží; program je z verejných stránok. */
const vypnute = () => !app.stav?.ucet
export const hladanie = new Hladanie()
obnovStranky.hladat = () => hladanie.obnov()
