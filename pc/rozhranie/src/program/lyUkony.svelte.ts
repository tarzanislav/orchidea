import { otvorUkony, ponuka, type Ukon } from '../lib/ukony.svelte'
import { cesta, ly, oblubene, prepniOblubene, skladieb, zarad } from './ly.svelte'
import { prikaz, type LyAlbum, type LyRadio, type LySkladba, type LyVyber, type LyZoznam } from './most'
import { obnov, oznam } from './stav.svelte'
/* Čo sa dá urobiť so skladbou, albumom a rádiom. Rovnaké v tabuľke, v rade, v zozname aj v prehrávači. */
interface Upraveny { kluc: string; nazov: string; pridanych: number }
export async function upravZoznam<T = null>(urob: string, v: Record<string, unknown>): Promise<T | undefined> {
  try { const o = await prikaz<T>('ly_zoznam_uprav', { urob, ...v }); ly.zmena++; void obnov(); return o ?? (true as T) } catch (e) { oznam((e as Error).message); return undefined }
}
export async function novyZoznam(nazov: string, co?: LyVyber) { const o = await upravZoznam<Upraveny>('novy', { nazov, ...(co ? { co } : {}) }); if (o) oznam(`${o.nazov}: zoznam je vytvorený`); return o }
async function doZoznamu(z: LyZoznam, co: LyVyber) { const o = await upravZoznam<Upraveny>('pridaj', { kluc: z.kluc, co }); if (o) oznam(o.pridanych ? `${z.nazov}: pridané, ${skladieb(o.pridanych)}` : `${z.nazov}: už to tam je`) }
/** Ponuka sa prepne na zoznamy, kam sa dá pridať. */
async function vyberZoznam(co: LyVyber) {
  const o = ponuka.otvorena
  if (!o) return
  try {
    const z = await prikaz<LyZoznam[]>('ly_zoznamy')
    ponuka.otvorena = { ...o, kluc: `${o.kluc}-z`, ukony: [...z.map((x): Ukon => ({ ikona: 'zoznam', text: x.nazov, pod: skladieb(x.skladieb), urob: () => void doZoznamu(x, co) })), { ikona: 'plus', text: 'Vytvoriť nový zoznam', urob: () => void novyZoznam('Nový zoznam', co) }] }
  } catch (e) { oznam((e as Error).message) }
}
const DO_ZOZNAMU = 'Pridať do zoznamu'
/** Zoznamy prídu až o chvíľu; ponuka dovtedy ostane otvorená. */
const podrzPonuku = (co: LyVyber) => { const o = ponuka.otvorena; void vyberZoznam(co); if (o) ponuka.otvorena = { ...o } }
export function ponukaSkladby(e: MouseEvent, s: LySkladba, navyse: Ukon[] = []) {
  const obl = oblubene(s.kluc, s.oblubena), co: LyVyber = { druh: 'kluce', kluce: [s.kluc] }
  otvorUkony(e, `s-${s.kluc}`, s.nazov, [
    { ikona: 'dopredu', text: 'Prehrať ako ďalšiu', urob: () => void zarad(co, 'dalsie', s.nazov) },
    { ikona: 'zoznam', text: 'Zaradiť na koniec', urob: () => void zarad(co, 'koniec', s.nazov) },
    { ikona: 'doZoznamu', text: DO_ZOZNAMU, urob: () => podrzPonuku(co) },
    { ikona: obl ? 'plna' : 'hviezda', text: obl ? 'Odobrať z obľúbených' : 'Pridať k obľúbeným', urob: () => prepniOblubene(s.kluc, s.oblubena) },
    { ikona: 'album', text: 'Otvoriť album', pod: s.album, urob: () => cesta.otvor('album', s.album_kluc) },
    { ikona: 'osoba', text: 'Otvoriť interpreta', pod: s.interpret, urob: () => cesta.otvor('interpret', s.interpret_kluc) },
    ...navyse,
  ])
}
export function ponukaAlbumu(e: MouseEvent, a: LyAlbum) {
  const obl = oblubene(a.kluc, a.oblubeny), co: LyVyber = { druh: 'album', kluc: a.kluc }
  otvorUkony(e, `a-${a.kluc}`, a.nazov, [
    { ikona: 'dopredu', text: 'Prehrať ako ďalší', urob: () => void zarad(co, 'dalsie') },
    { ikona: 'zoznam', text: 'Zaradiť na koniec', urob: () => void zarad(co, 'koniec') },
    { ikona: 'doZoznamu', text: DO_ZOZNAMU, urob: () => podrzPonuku(co) },
    { ikona: obl ? 'plna' : 'hviezda', text: obl ? 'Odobrať z obľúbených' : 'Pridať k obľúbeným', urob: () => prepniOblubene(a.kluc, a.oblubeny) },
    ...(a.interpret_kluc ? [{ ikona: 'osoba', text: 'Otvoriť interpreta', pod: a.interpret, urob: () => cesta.otvor('interpret', a.interpret_kluc!) } satisfies Ukon] : []),
  ])
}
/** Úpravy sa dajú len pri rádiu, ktoré človek pridal sám. */
export function ponukaRadia(e: MouseEvent, r: LyRadio, premenuj: () => void) {
  const urob = async (co: string) => { try { await prikaz('ly_radio_uprav', { urob: co, kluc: r.kluc }); ly.zmena++; await obnov() } catch (x) { oznam((x as Error).message) } }
  otvorUkony(e, r.kluc, r.nazov, [
    { ikona: 'znova', text: 'Overiť adresu znova', urob: () => void urob('over') },
    { ikona: 'nastavenia', text: 'Premenovať', urob: premenuj },
    { ikona: 'x', text: 'Odobrať rádio', zle: true, urob: () => { ponuka.otazka = { nadpis: `Odobrať rádio ${r.nazov}?`, text: 'Zmizne zo zoznamu aj z obľúbených. Znova ho pridáš adresou.', ano: 'Odobrať', urob: () => void urob('odober') } } },
  ])
}
