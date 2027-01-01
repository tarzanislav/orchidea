import { tick } from 'svelte'
import type { Action } from 'svelte/action'
import { POHYB_MS, type Diera, type Vyrez } from '../komponenty/vyrez'
import { hra } from './hra.svelte'
import { app } from './stav.svelte'
/* Kde v okne je obraz. Motor ho kreslí pod stránkou, stránka mu hlási miesto a na tom mieste sa vyreže. */
const siroke = matchMedia('(min-width: 821px)'), pokoj = matchMedia('(prefers-reduced-motion: reduce)')
class Obraz {
  siroke = $state(siroke.matches)
  /** V Živej TV hrá stanica v obdĺžniku vpravo, malý obraz v rohu by bol navyše. */
  vPaneli = $derived(app.stranka === 'ziva' && !app.velky && hra.je && hra.druh === 'tv' && this.siroke)
  vRohu = $derived(hra.je && hra.druh !== 'hudba' && !app.velky && !this.vPaneli && app.okienko)
  vyrez = $state.raw<Vyrez | null>(null)
  #panel = $state<HTMLElement | null>(null)
  #roh = $state<HTMLElement | null>(null)
  #strih = $state<HTMLElement | null>(null)
  #zmena = $state(0)
  #kde = ''
  #koniec: ReturnType<typeof setTimeout> | undefined
  constructor() { siroke.addEventListener('change', (e) => (this.siroke = e.matches)) }
  #miesto(k: 'panel' | 'roh' | 'strih'): Action<HTMLElement> {
    return (n) => {
      const nastav = (x: HTMLElement | null) => { if (k === 'panel') this.#panel = x; else if (k === 'roh') this.#roh = x; else this.#strih = x }
      nastav(n)
      const r = new ResizeObserver(() => this.#zmena++)
      r.observe(n)
      return { destroy: () => { r.disconnect(); nastav(null) } }
    }
  }
  panel = this.#miesto('panel')
  roh = this.#miesto('roh')
  strih = this.#miesto('strih')
  okno = () => { this.#zmena++ }
  /** Volá sa pri každej zmene toho, čo je vidieť. */
  umiestni() {
    void [this.#zmena, app.stav?.testovaci]
    const prvok = hra.strih ? this.#strih : this.vPaneli ? this.#panel : this.vRohu ? this.#roh : null, W = innerWidth, H = innerHeight
    if ((!hra.je || hra.druh === 'hudba') && !hra.strih) return this.#ukaz(null, '', false)
    if (app.velky && !hra.strih) return this.#ukaz({ x: 0, y: 0, w: W, h: H, r: 0 }, 'okno', true)
    if (!prvok) return this.#ukaz(null, 'skryty', false)
    const b = prvok.getBoundingClientRect()
    this.#ukaz({ x: b.left, y: b.top, w: b.width, h: b.height, r: parseFloat(getComputedStyle(prvok).borderTopLeftRadius) || 0 }, hra.strih ? 'strih' : this.vPaneli ? 'panel' : 'roh', !hra.strih && !this.vPaneli)
  }
  #bolo: { d: Diera; druh: string } | null = null
  #ukaz(d: Diera | null, druh: string, cele: boolean) {
    const dpr = devicePixelRatio, kde = druh === 'okno' ? 'okno' : d && { x: d.x * dpr, y: d.y * dpr, sirka: d.w * dpr, vyska: d.h * dpr }, text = JSON.stringify([kde, druh])
    const bolo = this.#bolo, pohyb = !!d && !!bolo && bolo.druh !== druh && druh !== 'strih' && bolo.druh !== 'strih' && !pokoj.matches
    if (druh && text !== this.#kde) hra.posli('plocha', { kde, ...(pohyb ? { za_ms: POHYB_MS } : {}) })
    this.#kde = druh ? text : ''
    this.#bolo = d && { d, druh }
    clearTimeout(this.#koniec)
    /* Kým obraz nie je, stránka ostane celá; tma cez celé okno ju len prekryje. */
    if (!d || (!hra.obraz && druh !== 'okno')) return void (this.vyrez = null)
    if (!pohyb) return void (this.vyrez = { diera: d, cele, pohyb: false })
    /* Obraz sa hýbe pod stránkou a výrez s ním; nápisy nad obrazom v paneli sa ukážu, až keď je na mieste. */
    this.vyrez = { diera: bolo!.d, cele: true, pohyb: false }
    void tick().then(() => { document.body.getBoundingClientRect(); this.vyrez = { diera: d, cele: true, pohyb: true } })
    this.#koniec = setTimeout(() => { this.vyrez = { diera: d, cele, pohyb: false } }, POHYB_MS + 20)
  }
}
export const obraz = new Obraz()
