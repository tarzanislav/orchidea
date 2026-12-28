import { app, chod, fronta, oznam, prepniOblubenu, zarad } from './stav.svelte'
import { otvorUkony, ponuka, type Ukon } from './ponuka.svelte'
import { albumy, pocetSkladieb, skladba, type Album } from './udaje'
/** Čo sa dá urobiť so skladbou alebo s celým albumom. Rovnaké v tabuľke, v rade, v zozname aj v prehrávači. */
export function doZoznamu(nazov: string, ids: string[]) {
  const z = app.zoznamySkladieb.find((x) => x.nazov === nazov)!, nove = ids.filter((x) => !z.skladby.includes(x))
  z.skladby.push(...nove)
  oznam(nove.length ? `${nazov}: pridané, ${pocetSkladieb(nove.length)}` : `${nazov}: už to tam je`)
}
export function novyZoznam(nazov: string, ids: string[] = []) {
  let n = nazov, i = 2
  while (app.zoznamySkladieb.some((x) => x.nazov === n)) n = `${nazov} ${i++}`
  app.zoznamySkladieb.push({ nazov: n, skladby: [...ids] })
  oznam(`${n}: zoznam je vytvorený`)
  return n
}
function vyberZoznam(ids: string[]) {
  const o = ponuka.otvorena!
  ponuka.otvorena = { ...o, kluc: `${o.kluc}-z`, ukony: [...app.zoznamySkladieb.map((z): Ukon => ({ ikona: 'zoznam', text: z.nazov, pod: pocetSkladieb(z.skladby.length), urob: () => doZoznamu(z.nazov, ids) })), { ikona: 'plus', text: 'Vytvoriť nový zoznam', urob: () => novyZoznam('Nový zoznam', ids) }] }
}
export const otvorAlbum = (a: Album) => chod('hudba', { album: a })
export const otvorInterpreta = (n: string) => chod('interpreti', { interpret: n })
export function ponukaSkladby(e: MouseEvent, id: string, navyse: Ukon[] = []) {
  const s = skladba(id), obl = app.oblubeneSkladby.includes(id)
  otvorUkony(e, `s-${id}`, s.nazov, [
    { ikona: 'dopredu', text: 'Prehrať ako ďalšiu', urob: () => zarad([id], true) },
    { ikona: 'zoznam', text: 'Zaradiť na koniec', urob: () => zarad([id]) },
    { ikona: 'doZoznamu', text: 'Pridať do zoznamu', urob: () => vyberZoznam([id]) },
    { ikona: obl ? 'plna' : 'hviezda', text: obl ? 'Odobrať z obľúbených' : 'Pridať k obľúbeným', urob: () => prepniOblubenu('oblubeneSkladby', id) },
    { ikona: 'album', text: 'Otvoriť album', pod: s.album.nazov, urob: () => otvorAlbum(s.album) },
    { ikona: 'osoba', text: 'Otvoriť interpreta', pod: s.album.autor, urob: () => otvorInterpreta(s.album.autor) },
    ...navyse,
  ])
}
export function ponukaAlbumu(e: MouseEvent, a: Album) {
  const ids = a.skladby.map((_, i) => `${a.id}-${i}`), obl = app.oblubeneAlbumy.includes(a.id)
  otvorUkony(e, `a-${a.id}`, a.nazov, [
    { ikona: 'dopredu', text: 'Prehrať ako ďalší', urob: () => zarad(ids, true) },
    { ikona: 'zoznam', text: 'Zaradiť na koniec', urob: () => zarad(ids) },
    { ikona: 'doZoznamu', text: 'Pridať do zoznamu', urob: () => vyberZoznam(ids) },
    { ikona: obl ? 'plna' : 'hviezda', text: obl ? 'Odobrať z obľúbených' : 'Pridať k obľúbeným', urob: () => prepniOblubenu('oblubeneAlbumy', a.id) },
    { ikona: 'osoba', text: 'Otvoriť interpreta', pod: a.autor, urob: () => otvorInterpreta(a.autor) },
  ])
}
export const hraPrave = (id: string) => app.hra?.druh === 'hudba' && fronta.z[fronta.i]?.id === id
export const albumPodla = (id: string) => albumy.find((a) => a.id === id)!
