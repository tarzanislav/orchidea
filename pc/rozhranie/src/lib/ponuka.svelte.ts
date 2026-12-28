import type { MenoIkony } from '../komponenty/Ikona.svelte'
import { app, chod, oznam } from './stav.svelte'
import type { Tematicky } from './tematicke'
/** Jedna ponuka úkonov pre celý program: pravé tlačidlo aj tri bodky otvoria to isté. */
export interface Ukon { ikona: MenoIkony; text: string; pod?: string; zle?: boolean; urob: () => void }
class Ponuka { otvorena = $state.raw<{ kluc: string; nazov: string; ukony: Ukon[]; x: number; y: number } | null>(null); otazka = $state.raw<{ nadpis: string; text: string; ano: string; urob: () => void } | null>(null) }
export const ponuka = new Ponuka()
export function otvorUkony(e: MouseEvent, kluc: string, nazov: string, ukony: Ukon[]) {
  e.preventDefault()
  e.stopPropagation()
  const r = (e.currentTarget as HTMLElement).getBoundingClientRect(), mys = e.type === 'contextmenu' && (e.clientX || e.clientY)
  ponuka.otvorena = ponuka.otvorena?.kluc === kluc && !mys ? null : { kluc, nazov, ukony, x: mys ? e.clientX : r.left, y: mys ? e.clientY : r.bottom + 4 }
}
export const otvorPonuku = (e: MouseEvent, z: Tematicky) => otvorUkony(e, z.id, z.nazov, [
  zapnuty(z) ? { ikona: 'oko', text: 'Vypnúť', pod: 'Skryje sa len tebe', urob: () => prepniZoznam(z) } : { ikona: 'oko', text: 'Zapnúť', pod: 'Vráti sa do ponuky', urob: () => prepniZoznam(z) },
  ...(z.z ? [{ ikona: 'nastavenia', text: 'Upraviť', pod: 'Nadpis, obdobie a pre koho', urob: () => upravZoznam(z) }, { ikona: 'x', text: 'Zrušiť zoznam', pod: z.pre === 'vsetci' ? 'Zmizne všetkým' : 'Pôvodný v Mojich zoznamoch ostane', zle: true, urob: () => zrusZoznam(z) }] satisfies Ukon[] : []),
])
export const zapnuty = (z: Tematicky) => !app.vypnuteZoznamy.includes(z.id)
export function prepniZoznam(z: Tematicky, povedz = true) {
  const bol = zapnuty(z)
  app.vypnuteZoznamy = bol ? [...app.vypnuteZoznamy, z.id] : app.vypnuteZoznamy.filter((x) => x !== z.id)
  if (povedz) oznam(bol ? `${z.nazov}: vypnuté, zapneš ho v Nastaveniach, Čo zobraziť` : `${z.nazov}: zapnuté`)
}
export const upravZoznam = (z: Tematicky) => chod('zoznamy', { zoznam: z.z!, robim: 'udaje' })
const komu = (z: Tematicky) => (z.pre === 'vsetci' ? 'Zmizne všetkým, ktorí ho majú v ponuke, nielen tebe.' : 'Zmizne z tvojej ponuky.')
function odober(z: Tematicky) { app.tematicke = app.tematicke.filter((t) => t.id !== z.id); app.vypnuteZoznamy = app.vypnuteZoznamy.filter((x) => x !== z.id) }
export function zrusZoznam(z: Tematicky) {
  ponuka.otazka = { nadpis: `Zrušiť tematický zoznam ${z.nazov}?`, text: `${komu(z)} Zoznam ${z.z} v Mojich zoznamoch ostane.`, ano: z.pre === 'vsetci' ? 'Zrušiť všetkým' : 'Zrušiť zoznam', urob: () => {
    odober(z)
    if (app.stranka === 'tematicky' && app.tematicky === z.id) chod('zoznamy', { zoznam: z.z! })
    oznam(`${z.nazov}: tematický zoznam je zrušený`)
  } }
}
export function zmazZoznam(nazov: string) {
  const t = app.tematicke.find((x) => x.z === nazov)
  ponuka.otazka = { nadpis: `Zmazať zoznam ${nazov}?`, text: `Filmy a seriály ostanú v knižnici, zmaže sa len zoznam.${t ? ` S ním aj tematický zoznam ${t.nazov}. ${komu(t)}` : ''}`, ano: 'Zmazať zoznam', urob: () => {
    if (t) odober(t)
    app.zoznamy = app.zoznamy.filter((x) => x.nazov !== nazov)
    app.zoznam = null
    oznam(`${nazov}: zoznam je zmazaný`)
  } }
}
