import { app, oznam, prepniPozriet, stiahni } from './stav.svelte'
import { TERAZ, cas, stanice, titulRelacie, tituly, type Relacia, type Stanica } from './udaje'

/** Označovanie viacerých relácií naraz (spôsob podľa Večernice). Spoločné pre Stĺpce, Témy aj Zoznam:
 *  kým je zapnuté, klik reláciu označí a karta relácie sa neotvára. */
export type Ucel = 'stiahnut' | 'pozriet'
export const UCELY: { id: Ucel; nazov: string; ikona: 'stiahnut' | 'oko' }[] = [{ id: 'stiahnut', nazov: 'Na stiahnutie', ikona: 'stiahnut' }, { id: 'pozriet', nazov: 'Na zhliadnutie', ikona: 'oko' }]
export const oz = $state({ rezim: null as Ucel | null, stiahnut: [] as string[], pozriet: [] as string[] })
export const kluc = (s: Stanica, r: Relacia) => `${s.id}-${r.od}`
export const spolu = () => oz.stiahnut.length + oz.pozriet.length
export const vPozriet = (s: Stanica, r: Relacia) => app.pozriet.some((x) => x.stanica === s.id && x.od === r.od)
/** Prečo sa relácia nedá označiť; prázdny text = dá sa. */
export const neda = (s: Stanica, r: Relacia, u: Ucel | null = oz.rezim) => (s.archiv ? '' : r.do <= TERAZ ? 'Stanica nemá archív, relácia sa už nedá získať' : u === 'stiahnut' ? 'Stanica nemá archív, relácia sa nedá stiahnuť' : '')
export const jeOznacena = (s: Stanica, r: Relacia) => !!oz.rezim && oz[oz.rezim].includes(kluc(s, r))
export function oznac(s: Stanica, r: Relacia) {
  const u = oz.rezim!, k = kluc(s, r), preco = neda(s, r)
  if (preco) return oznam(preco)
  oz[u] = oz[u].includes(k) ? oz[u].filter((x) => x !== k) : [...oz[u], k]
}
export const zrus = () => Object.assign(oz, { stiahnut: [], pozriet: [] })
export const relacii = (n: number) => `${n} ${n === 1 ? 'relácia' : n < 5 ? 'relácie' : 'relácií'}`
export const stiahniRelaciu = (s: Stanica, r: Relacia) => stiahni({ nazov: r.nazov, pod: `Z archívu stanice ${s.nazov} · dnes ${cas(r.od)}`, scena: s.scena, paleta: s.paleta, gb: 2.4 })
export function potvrd() {
  const [st, po] = [oz.stiahnut.length, oz.pozriet.length]
  for (const s of stanice) for (const r of s.program) {
    if (oz.stiahnut.includes(kluc(s, r))) stiahniRelaciu(s, r)
    if (oz.pozriet.includes(kluc(s, r)) && !vPozriet(s, r)) prepniPozriet(s.id, r.od)
  }
  zrus()
  oz.rezim = null
  oznam([st && `Na stiahnutie: ${relacii(st)}`, po && `Na zhliadnutie: ${relacii(po)}`].filter(Boolean).join(' · '))
}
/** Relácia, ktorej karta je otvorená (raw: porovnáva sa s údajmi stanice). */
class Karta { r = $state.raw<{ s: Stanica; r: Relacia; pri: DOMRect } | null>(null) }
export const karta = new Karta()
export const klik = (s: Stanica, r: Relacia, e: Event) => { if (oz.rezim) oznac(s, r); else karta.r = karta.r?.r === r ? null : { s, r, pri: (e.currentTarget as HTMLElement).getBoundingClientRect() } }
/** Už pozretý titul; v programe je tichší. */
export const videna = (r: Relacia) => app.ano.videne && app.pozrete.some((id) => tituly.find((t) => t.id === id)?.nazov === titulRelacie(r))
