import { hra } from './hra.svelte'
import { app, chod, cisty, nacitajLoga, obnov, obnovStranky, type Stranka } from './stav.svelte'
import { Tituly } from './tituly.svelte'
import { znovaPlagaty } from './vod.svelte'
import { ziva } from './zivaUdaje.svelte'
/* Jedno hľadanie v Televízii: stanice, filmy aj seriály. Hľadá sa v zoznamoch, ktoré už program má. */
const POCKAJ = 250
class Hladanie {
  tituly = { film: new Tituly('film', null), serial: new Tituly('serial', null) }
  /** text, na ktorý už prišla odpoveď; dovtedy sú počty titulov neznáme */
  hotove = $state('')
  text = $derived(app.hladane.trim())
  /** Najprv tie, ktorých meno sa hľadaným začína. */
  stanice = $derived.by(() => {
    const q = cisty(this.text)
    if (!q) return []
    const z = app.stanice.map((s) => [cisty(s.meno), s] as const).filter(([m]) => m.includes(q))
    return [...z.filter(([m]) => m.startsWith(q)), ...z.filter(([m]) => !m.startsWith(q))].map(([, s]) => s)
  })
  viditelne = $state.raw<string[]>([])
  /** kde boli výsledky posunuté */
  posun = 0
  #odkial: Stranka = 'ziva'
  #cakaj: ReturnType<typeof setTimeout> | undefined
  #spytaj: ReturnType<typeof setTimeout> | undefined
  #odtlacok = ''
  #stare = false
  koniec = $derived(Math.min(...this.viditelne.flatMap((k) => ziva.prave(k)?.teraz?.do ?? [])))
  vidno = (id: string[]) => { if (id.join() !== this.viditelne.join()) { this.viditelne = id; clearTimeout(this.#spytaj); if (id.length) this.#spytaj = setTimeout(() => void obnov(), POCKAJ) } }
  /** Výsledky sa ukážu hneď pri písaní, zmazanie vráti pôvodnú stránku. */
  zmen = (t: string) => {
    if (!t.trim()) { clearTimeout(this.#cakaj); app.hladane = t; if (app.stranka === 'hladat') chod(this.#odkial); return }
    if (app.stranka !== 'hladat') { this.#odkial = app.stranka; this.hotove = ''; chod('hladat') }
    app.titul = null
    app.hladane = t
    clearTimeout(this.#cakaj)
    this.#cakaj = setTimeout(this.potvrd, POCKAJ)
  }
  potvrd = () => {
    clearTimeout(this.#cakaj)
    const t = this.text
    if (!t || t === this.hotove) return
    this.posun = 0
    if (!app.stav?.vod) { this.hotove = t; return }
    void Promise.all(Object.values(this.tituly).map((x) => x.hladaj(t))).then(() => { if (t === this.text) this.hotove = t })
  }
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
