import { app, chod, type Stranka } from './stav.svelte'
const POCKAJ = 250
/** Pole hľadania v ponuke vľavo: výsledky sa ukážu hneď pri písaní, zmazanie vráti pôvodnú stránku. */
export abstract class PoleHladania {
  /** text, na ktorý už prišla odpoveď; dovtedy sú počty titulov neznáme */
  hotove = $state('')
  get text() { return app.hladane[this.cast].trim() }
  /** kde boli výsledky posunuté */
  posun = 0
  #odkial: Stranka
  #cakaj: ReturnType<typeof setTimeout> | undefined
  constructor(readonly cast: 'tv' | 'kinovna' | 'lyra', readonly stranka: Stranka, odkial: Stranka) { this.#odkial = odkial }
  protected abstract spytaj(text: string): Promise<unknown>
  zmen = (t: string) => {
    clearTimeout(this.#cakaj)
    if (!t.trim()) { app.hladane[this.cast] = t; if (app.stranka === this.stranka) chod(this.#odkial); return }
    if (app.stranka !== this.stranka) { this.#odkial = app.stranka; this.hotove = ''; chod(this.stranka) }
    app.titul = null
    app.lyra = null
    app.hladane[this.cast] = t
    this.#cakaj = setTimeout(this.potvrd, POCKAJ)
  }
  potvrd = () => {
    clearTimeout(this.#cakaj)
    const t = this.text
    if (!t || t === this.hotove) return
    this.posun = 0
    void this.spytaj(t).then(() => { if (t === this.text) this.hotove = t })
  }
}
