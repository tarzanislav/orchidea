import type { PrehravacStrihu, PriebehStrihu } from '../komponenty/stiahnute/stiahnute'
import { prikaz, type StiahnutySubor, type UdajeStrihu } from './most'
import { hra } from './hra.svelte'
import { hrac } from './hrac.svelte'
import { app, obnov, oznam } from './stav.svelte'
/* Orezanie stiahnutého súboru: ktorý súbor je otvorený, kde sa začína a končí a čo z neho vidno. Strihá motor. */
class Orezanie {
  id = $state<number | null>(null)
  udaje = $state.raw<UdajeStrihu | null>(null)
  od = $state(0)
  po = $state(0)
  /** prehrávač ukazuje orezaný súbor, nie pôvodný */
  novy = $state(false)
  /** kam sa obraz práve presúva; kým tam nie je, značka už stojí na novom mieste */
  #ciel = $state<number | null>(null)
  #posuva = false
  subor = $derived(app.stiahnute.find((s) => s.id === this.id) ?? null)
  priebeh = $derived.by((): PriebehStrihu => {
    const s = this.subor
    return { stav: s?.strih === 'reze' ? 'reze' : s?.strih === 'hotovo' ? 'hotovo' : 'vyber', podiel: s?.podiel ?? 0 }
  })
  /** hrá v prehrávači práve súbor, ktorý má? */
  #nas = $derived.by(() => { const c = hrac.s?.co; return c?.druh === 'subor' && c.id === this.id && !!c.novy === this.novy })
  hra = $derived(this.#nas && hrac.s?.stav === 'hra')
  vidno = $derived(this.#nas && (hrac.s?.stav === 'hra' || hrac.s?.stav === 'pozastavene'))
  chyba = $derived(this.#nas ? hrac.s?.chyba?.text ?? null : null)
  poloha = $derived(this.#ciel ?? (this.#nas ? hrac.poloha : 0))
  /** Dĺžka snímky zaokrúhlená nadol: časy snímok sú v celých ms, ďalšia snímka sa tak do súboru nedostane. */
  snimka = $derived(Math.max(1, Math.floor(this.udaje?.snimka_ms ?? 40)))
  prehravac: PrehravacStrihu
  constructor() {
    const o = this
    this.prehravac = {
      get poloha() { return o.poloha }, get hra() { return o.hra },
      posun: (ms) => { o.#ciel = Math.round(ms); void o.#posuvaj() },
      krok: (n) => void hrac.urob('krok', { o: n }).catch(povedz),
      prepni: () => void hrac.urob(o.hra ? 'pozastavit' : 'pokracovat').catch(povedz),
      ukaz: (od, po) => { o.#ciel = null; void hrac.urob('usek', { od_ms: Math.round(od), do_ms: Math.round(po) }).catch(povedz) },
    }
  }
  async otvor(s: StiahnutySubor) {
    try {
      const u = await prikaz<UdajeStrihu>('strih', { urob: 'udaje', id: s.id })
      Object.assign(this, { id: s.id, udaje: u, od: u.od_ms, po: u.do_ms, novy: s.strih === 'hotovo' })
      await this.#pusti(this.novy ? 0 : u.od_ms)
    } catch (e) { povedz(e) }
  }
  /** Súbor v prehrávači, zastavený na danom mieste. */
  async #pusti(ms: number) {
    this.#ciel = null
    await hrac.prehraj({ druh: 'subor', id: this.id!, novy: this.novy, strih: true }, ms)
    await hrac.urob('pozastavit')
  }
  /** Kým sa ťahá značka, prehrávač dostane vždy len posledné miesto, nie všetky po ceste. */
  async #posuvaj() {
    if (this.#posuva) return
    this.#posuva = true
    try {
      while (this.#ciel !== null) {
        const na = this.#ciel, skoncene = hrac.s?.stav === 'skoncene'
        await hrac.urob('posun', { na_ms: na })
        if (skoncene) await hrac.urob('pozastavit')
        await hrac.pockaj((s) => Math.abs((s.snimka_od_ms ?? s.poloha_ms) - na) < 1000 && (s.stav === 'hra' || s.stav === 'pozastavene'), 1500)
        if (this.#ciel === na) this.#ciel = null
      }
    } catch (e) { this.#ciel = null; povedz(e) } finally { this.#posuva = false }
  }
  /** Zavolá stránka, keď strih dobehne: v prehrávači sa ukáže nový súbor. */
  ukazNovy() { if (this.priebeh.stav === 'hotovo' && !this.novy) { this.novy = true; void this.#pusti(0).catch(povedz) } }
  async #strih(urob: string, v: Record<string, unknown> = {}) { await prikaz('strih', { urob, id: this.id, ...v }); await obnov() }
  orez = () => void this.#strih('orez', { od_ms: Math.round(this.od), do_ms: Math.round(this.po) }).catch(povedz)
  zrus = () => void this.#strih('zrus').catch(povedz)
  /** Nový súbor príde na miesto pôvodného. */
  nechaj = async () => {
    try {
      await hrac.urob('zastavit')
      await this.#strih('dobre')
      this.id = null
      oznam('Orezaný súbor je na mieste pôvodného')
    } catch (e) { povedz(e); await this.#pusti(0).catch(povedz) }
  }
  vrat = async () => {
    try {
      await hrac.urob('zastavit')
      await this.#strih('inak')
      this.novy = false
      await this.#pusti(this.od)
    } catch (e) { povedz(e) }
  }
  /** Keď medzitým hrá niečo iné, zavrie sa len editor. */
  zavri = () => { if (this.id === null) return; this.id = null; this.#ciel = null; if (!hra.je) void hrac.urob('zastavit').catch(povedz) }
}
const povedz = (e: unknown) => oznam((e as Error).message)
export const orezanie = new Orezanie()
