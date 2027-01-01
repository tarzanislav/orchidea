import { tick } from 'svelte'
import { plynule } from '../lib/prechod'
import type { KnTitul, VodTitul } from './most'
import { app, obnov } from './stav.svelte'
/** Stránka s titulmi, z ktorej sa otvárajú podrobnosti a ktorá sa potom vráti presne tam, kde bola. */
export type StranaTitulov = ReturnType<typeof stranaTitulov>
export function stranaTitulov(z: () => { posun: number; zastaralo: () => void }) {
  let plocha: HTMLElement | undefined, prelet = $state('')
  /* Počas prechodu prehliadač posun nehlási, preto ho mriežkam ohlási sama. */
  async function naMiesto() { const y = z().posun; await tick(); plocha?.scrollTo(0, y); plocha?.dispatchEvent(new Event('scroll')); await tick() }
  return {
    /** plagát, z ktorého sa práve rozvíjajú podrobnosti */
    get prelet() { return prelet },
    /** Na koreň stránky. */
    pripoj(n: HTMLElement) {
      const s = z(), p = plocha = n.closest<HTMLElement>('.posuv') ?? undefined
      s.zastaralo()
      void obnov()
      void naMiesto()
      const posun = () => { if (!app.titul) s.posun = p!.scrollTop }
      p?.addEventListener('scroll', posun, { passive: true })
      return { destroy() { p?.removeEventListener('scroll', posun) } }
    },
    otvor(t: VodTitul | KnTitul) {
      const y = plocha?.scrollTop ?? 0
      prelet = t.kluc
      plynule(async () => { await tick(); prelet = ''; z().posun = y; app.titul = t; await tick(); plocha?.scrollTo(0, 0) })
    },
    spat() {
      const kluc = app.titul?.kluc
      z().zastaralo()
      plynule(async () => { app.titul = null; await naMiesto(); document.getElementById(`t-${kluc}`)?.focus({ preventScroll: true }) })
      void obnov()
    },
  }
}
