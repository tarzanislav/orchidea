import { app, chod, oznam } from './stav.svelte'
import type { Tematicky } from './tematicke'
/** Úkony s tematickým zoznamom na jednom mieste: pravé tlačidlo, tri bodky aj Čo zobraziť robia to isté. */
class Ponuka { otvorena = $state.raw<{ z: Tematicky; x: number; y: number } | null>(null); otazka = $state.raw<{ nadpis: string; text: string; ano: string; urob: () => void } | null>(null) }
export const ponuka = new Ponuka()
export function otvorPonuku(e: MouseEvent, z: Tematicky) {
  e.preventDefault()
  e.stopPropagation()
  const r = (e.currentTarget as HTMLElement).getBoundingClientRect(), mys = e.type === 'contextmenu' && (e.clientX || e.clientY)
  ponuka.otvorena = ponuka.otvorena?.z.id === z.id && !mys ? null : { z, x: mys ? e.clientX : r.left, y: mys ? e.clientY : r.bottom + 4 }
}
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
