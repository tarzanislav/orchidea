import type { Paleta, Scena } from './scena'
import { albumy, stanice, titul, ulohy, type Album, type Stanica, type Titul, type Uloha } from './udaje'

export type Stranka = 'domov' | 'ziva' | 'program' | 'filmy' | 'serialy' | 'hudba' | 'radia' | 'stahovanie' | 'nastavenia'
export type Rezim = 'auto' | 'den' | 'noc'
export interface Hra { druh: 'video' | 'tv' | 'hudba' | 'radio'; nazov: string; pod: string; titul?: Titul; stanica?: Stanica; album?: Album; skladba?: number }

export const app = $state({
  stranka: 'domov' as Stranka,
  detail: null as Titul | null,
  album: null as Album | null,
  hladanie: false,
  velky: false,
  hra: null as Hra | null,
  hra_bezi: true,
  pozicia: 0.18,
  hlasitost: 72,
  tema: 'phalaenopsis',
  rezim: 'noc' as Rezim,
  oblubene: new Set(stanice.filter((s) => s.oblubena).map((s) => s.id)) as Set<string>,
  chcem: ['orchidarium', 'hory'] as string[],
  sprava: '',
})

export function chod(s: Stranka) {
  app.stranka = s
  app.detail = null
  app.album = null
  app.hladanie = false
  app.velky = false
}
export function otvor(t: Titul | string) {
  app.detail = typeof t === 'string' ? titul(t) : t
  app.hladanie = false
  app.velky = false
}
export function hraj(h: Hra, velky = h.druh === 'video') {
  app.hra = h
  app.hra_bezi = true
  app.velky = velky
  app.hladanie = false
  app.pozicia = h.druh === 'video' ? (h.titul?.priebeh ?? 0.004) : h.druh === 'hudba' ? 0.18 : 1
}
export const hrajTitul = (t: Titul) =>
  hraj({ druh: 'video', nazov: t.nazov, pod: t.diel ?? (t.druh === 'serial' ? '1. séria, 1. diel' : `${t.rok} · ${t.dlzka}`), titul: t })
export const hrajAlbum = (a: Album, i = 0) => hraj({ druh: 'hudba', nazov: a.skladby[i]![0], pod: `${a.autor} · ${a.nazov}`, album: a, skladba: i })
export function dalsia(o: number) {
  const h = app.hra
  if (h?.album && h.skladba !== undefined) hrajAlbum(h.album, (h.skladba + o + h.album.skladby.length) % h.album.skladby.length)
  else if (h?.stanica) {
    const i = (stanice.indexOf(h.stanica) + o + stanice.length) % stanice.length
    hraj({ druh: 'tv', nazov: stanice[i]!.nazov, pod: '', stanica: stanice[i]! }, app.velky)
  }
}
let casovac: ReturnType<typeof setTimeout>
export function oznam(t: string) {
  app.sprava = t
  clearTimeout(casovac)
  casovac = setTimeout(() => (app.sprava = ''), 3200)
}
export function prepniChcem(id: string) {
  const i = app.chcem.indexOf(id)
  if (i < 0) app.chcem.push(id)
  else app.chcem.splice(i, 1)
  oznam(i < 0 ? 'Pridané do Chcem vidieť' : 'Odobraté z Chcem vidieť')
}
export const vsetkyAlbumy = albumy

/** Rad sťahovania – jeden pre celý program (bočný panel, stránka Sťahovanie, tlačidlá Stiahnuť). */
export const rad = $state({ ulohy: structuredClone(ulohy) as Uloha[], bezi: true })
export const rychlost = () => (rad.bezi ? rad.ulohy.filter((u) => u.stav === 'stahuje').reduce((a, u) => a + u.rychlost, 0) : 0)
export function stiahni(z: { nazov: string; pod: string; scena: Scena; paleta: Paleta; gb?: number; stopy?: string[] }) {
  if (rad.ulohy.some((u) => u.nazov === z.nazov && u.pod === z.pod)) return oznam(`${z.nazov} už v sťahovaní je`)
  const stopy = z.stopy ?? ['Slovenský zvuk', 'Pôvodný zvuk', 'Slovenské titulky']
  rad.ulohy.push({ id: Date.now(), nazov: z.nazov, pod: z.pod, stav: 'caka', p: 0, gb: z.gb ?? 4.2, rychlost: 0, scena: z.scena, paleta: z.paleta, stopy: stopy.map((s) => [s, true]) })
  oznam(`${z.nazov}: pridané do sťahovania`)
}
export const stiahniTitul = (t: Titul) => stiahni({ nazov: t.nazov, pod: `${t.druh === 'film' ? 'Film' : 'Seriál'}, ${t.rok} · ${t.kvalita}`, scena: t.scena, paleta: t.paleta, gb: t.kvalita.startsWith('4K') ? 13.6 : 5.4, stopy: [...t.zvuk.map((z) => `${z[0]!.toUpperCase()}${z.slice(1)}`), ...t.titulky.map((z) => `${z[0]!.toUpperCase()}${z.slice(1)} titulky`)] })
/** Dĺžka prehrávaného v sekundách (v návrhu odvodená z údajov). */
export function dlzka(h: Hra): number {
  const s = h.album ? h.album.skladby[h.skladba ?? 0]![1] : (h.titul?.dlzka ?? '')
  if (h.album) { const [m, x] = s.split(':'); return +m! * 60 + +x! }
  const f = /(\d+) h (\d+) min/.exec(s)
  return f ? +f[1]! * 3600 + +f[2]! * 60 : 3060
}
export function hms(s: number, dlhe: boolean) {
  const z = Math.max(0, Math.round(s)), m = Math.floor(z / 60), d = (x: number) => String(x).padStart(2, '0')
  return dlhe ? `${Math.floor(m / 60)}:${d(m % 60)}:${d(z % 60)}` : `${m}:${d(z % 60)}`
}
