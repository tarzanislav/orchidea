import { prikaz, type Relacia } from './most'
import { app, obnov, oznam } from './stav.svelte'
import type { RelaciaTv } from '../komponenty/program/tv'
/* Označovanie relácií v TV programe: kým človek nepotvrdí, nič sa nepošle. Označená je relácia, ktorá už v Na
   stiahnutie je, alebo ju človek práve pridal; odznačením sa odoberie. */
export interface Skutocna extends RelaciaTv { x: Relacia }
export const vofronte = (x: Relacia) => x.stav === 'oznacena' || (x.stav === 'uloha' && !!x.popis?.includes('Na stiahnutie'))
/** Na stiahnutie alebo Na zhliadnutie; označovať sa dá do oboch naraz, potvrdí sa raz. */
export type Ucel = 'stiahnut' | 'pozriet'
const jeTeraz = (u: Ucel, x: Relacia) => (u === 'stiahnut' ? vofronte(x) : x.zhliadnut)
class Oznacenie {
  rezim = $state<Ucel | null>(null)
  /** relácie, ktorým sa po potvrdení zmení stav */
  zmeny = $state.raw<Record<Ucel, Map<string, Skutocna>>>({ stiahnut: new Map(), pozriet: new Map() })
  spolu = $derived(this.zmeny.stiahnut.size + this.zmeny.pozriet.size)
  je(u: Ucel, r: Skutocna) { return jeTeraz(u, r.x) !== this.zmeny[u].has(r.id) }
  /** Prečo sa relácia nedá označiť; prázdny text = dá sa. */
  neda(u: Ucel, r: Skutocna) {
    if (jeTeraz(u, r.x)) return ''
    if (r.s.id.startsWith('~')) return 'Túto stanicu v zozname nemáš'
    if (u === 'pozriet') return r.do <= (app.stav?.teraz ?? 0) && r.x.stav !== 'stiahnut' && r.x.stav !== 'uloha' ? 'Relácia sa už nedá získať' : ''
    if (r.x.stav === 'stiahnut') return ''
    if (r.x.stav === 'uloha') return r.x.popis?.includes('stiahnuté') ? 'Už je stiahnutá' : 'Už sa sťahuje'
    if (r.x.stav === 'buduca') return archiv(r.s.id) ? '' : 'Stanica nemá archív, relácia sa nedá stiahnuť'
    return r.x.popis ?? 'Stiahnuť sa dá až s IPTV'
  }
  oznac(r: Skutocna) {
    const u = this.rezim!, preco = this.neda(u, r)
    if (preco) return oznam(preco)
    const m = new Map(this.zmeny[u])
    if (!m.delete(r.id)) m.set(r.id, r)
    this.zmeny = { ...this.zmeny, [u]: m }
  }
  zrus() { this.zmeny = { stiahnut: new Map(), pozriet: new Map() } }
  async potvrd() {
    const veta: string[] = []
    let chyba = '', odobrate = 0
    for (const [u, nazov] of [['stiahnut', 'Na stiahnutie'], ['pozriet', 'Na zhliadnutie']] as const) {
      const z = [...this.zmeny[u].values()], pridat = z.filter((r) => !jeTeraz(u, r.x)).length
      for (const r of z) try { await posli(u, r) } catch (e) { chyba = `${r.nazov}: ${(e as Error).message}` }
      if (pridat) veta.push(`${nazov}: ${relacii(pridat)}`)
      odobrate += z.length - pridat
    }
    if (odobrate) veta.push(`Odobraté: ${relacii(odobrate)}`)
    this.zrus()
    this.rezim = null
    await obnov()
    oznam(chyba || veta.join(' · '))
  }
}
/** Pridá reláciu, alebo ju odoberie, keď tam už je. */
export const posli = (u: Ucel, r: Skutocna) => (u === 'stiahnut' ? prikaz('relacia', { stanica: r.s.id, od: r.od, urob: 'klik' }) : prikaz('zhliadnut', { stanica: r.s.id, od: r.od, ano: !r.x.zhliadnut }))
export const oz = new Oznacenie()
export const archiv = (kluc: string) => app.stanice.find((s) => s.kluc === kluc)?.archiv ?? 0
export const relacii = (n: number) => `${n} ${n === 1 ? 'relácia' : n < 5 ? 'relácie' : 'relácií'}`
/** Jedna relácia z karty alebo zo zoznamu: pošle sa hneď a výsledok sa ohlási. */
export async function klik(u: Ucel, r: Skutocna) {
  const sprava = jeTeraz(u, r.x) ? 'odobraté' : u === 'pozriet' ? 'na zhliadnutie' : r.x.stav === 'buduca' ? 'stiahne sa po odvysielaní' : 'pridané do Na stiahnutie'
  let chyba = ''
  try { await posli(u, r) } catch (e) { chyba = (e as Error).message }
  await obnov()
  oznam(chyba || `${r.nazov}: ${sprava}`)
}
