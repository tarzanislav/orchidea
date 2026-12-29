import { prikaz, type Relacia } from './most'
import { app, obnov, oznam } from './stav.svelte'
import type { RelaciaTv } from '../komponenty/program/tv'
/* Označovanie relácií v TV programe: kým človek nepotvrdí, nič sa nepošle. Označená je relácia, ktorá už v Na
   stiahnutie je, alebo ju človek práve pridal; odznačením sa odoberie. */
export interface Skutocna extends RelaciaTv { x: Relacia }
export const vofronte = (x: Relacia) => x.stav === 'oznacena' || (x.stav === 'uloha' && !!x.popis?.includes('Na stiahnutie'))
class Oznacenie {
  rezim = $state(false)
  /** relácie, ktorým sa po potvrdení zmení stav */
  zmeny = $state.raw(new Map<string, Skutocna>())
  je(r: Skutocna) { return vofronte(r.x) !== this.zmeny.has(r.id) }
  /** Prečo sa relácia nedá označiť; prázdny text = dá sa. */
  neda(r: Skutocna) {
    if (r.s.id.startsWith('~')) return 'Túto stanicu v zozname nemáš'
    if (vofronte(r.x) || r.x.stav === 'stiahnut') return ''
    if (r.x.stav === 'uloha') return r.x.popis?.includes('stiahnuté') ? 'Už je stiahnutá' : 'Už sa sťahuje'
    if (r.x.stav === 'buduca') return archiv(r.s.id) ? '' : 'Stanica nemá archív, relácia sa nedá stiahnuť'
    return r.x.popis ?? 'Relácia sa nedá stiahnuť'
  }
  oznac(r: Skutocna) {
    const preco = this.neda(r)
    if (preco) return oznam(preco)
    const m = new Map(this.zmeny)
    if (!m.delete(r.id)) m.set(r.id, r)
    this.zmeny = m
  }
  zrus() { this.zmeny = new Map() }
  async potvrd() {
    const z = [...this.zmeny.values()], pridat = z.filter((r) => !vofronte(r.x)).length
    let chyba = ''
    for (const r of z) try { await prikaz('relacia', { stanica: r.s.id, od: r.od, urob: 'klik' }) } catch (e) { chyba = `${r.nazov}: ${(e as Error).message}` }
    this.zrus()
    this.rezim = false
    await obnov()
    oznam(chyba || [pridat && `Na stiahnutie: ${relacii(pridat)}`, z.length > pridat && `Odobraté: ${relacii(z.length - pridat)}`].filter(Boolean).join(' · '))
  }
}
export const oz = new Oznacenie()
export const archiv = (kluc: string) => app.stanice.find((s) => s.kluc === kluc)?.archiv ?? 0
export const relacii = (n: number) => `${n} ${n === 1 ? 'relácia' : n < 5 ? 'relácie' : 'relácií'}`
