import { tick } from 'svelte'
import { modulStranky, type Modul, type Stranka } from './moduly'
import type { Paleta, Scena } from './scena'
import { albumy, stanice, titul, ulohy, type Album, type Stanica, type Titul, type Uloha } from './udaje'

export type { Modul, Stranka }
/** 1 = karty navrchu, 2 = pás modulov vľavo, 3 = jeden panel so všetkým. Len na porovnanie v návrhu. */
export type Rozlozenie = 1 | 2 | 3
export type Rezim = 'auto' | 'den' | 'noc'
export interface Hra { druh: 'video' | 'tv' | 'hudba' | 'radio'; nazov: string; pod: string; titul?: Titul; stanica?: Stanica; album?: Album; skladba?: number }

export const app = $state({
  rozlozenie: 1 as Rozlozenie,
  uzke: false,
  stranka: 'domov' as Stranka,
  skupina: 'Všetky',
  detail: null as Titul | null,
  album: null as Album | null,
  hladanie: false,
  velky: false,
  hra: null as Hra | null,
  okienko: true,
  /** Plagát, z ktorého sa práve rozvíja detail. */
  prelet: '',
  posledne: {} as Partial<Record<'tv' | 'video', { hra: Hra; pozicia: number }>>,
  hra_bezi: true,
  pozicia: 0.18,
  hlasitost: 72,
  tema: 'phalaenopsis',
  rezim: 'noc' as Rezim,
  oblubene: new Set(stanice.filter((s) => s.oblubena).map((s) => s.id)) as Set<string>,
  chcem: ['orchidarium', 'hory'] as string[],
  sprava: '',
})

export const modul = () => modulStranky(app.stranka)
/** Zvislý posun obsahu; pri návrate do modulu sa obnoví. */
export const plocha: { el?: HTMLElement } = {}
const pamat = new Map<Modul, { stranka: Stranka; detail: Titul | null; album: Album | null; y: number }>()
function zapamataj() {
  pamat.set(modul(), { stranka: app.stranka, detail: app.detail, album: app.album, y: plocha.el?.scrollTop ?? 0 })
}
/** Zmena obrazovky ako jeden plynulý pohyb: čo má v oboch stavoch rovnaké meno (obraz, plagat), preletí na nové miesto. */
export function prechod(zmen: () => void, y?: number) {
  const hotovo = async () => {
    zmen()
    await tick()
    if (y !== undefined) plocha.el?.scrollTo(0, y)
  }
  if (!document.startViewTransition || matchMedia('(prefers-reduced-motion: reduce)').matches) return void hotovo()
  document.startViewTransition(hotovo).ready.catch(() => {})
}
export const zvacsi = (velky: boolean, okienko = app.okienko) => prechod(() => Object.assign(app, { velky, okienko }))
function ukaz(stranka: Stranka, detail: Titul | null, album: Album | null, y: number) {
  prechod(() => Object.assign(app, { stranka, detail, album, hladanie: false, velky: false, prelet: '' }), y)
}
export function chod(s: Stranka) {
  zapamataj()
  ukaz(s, null, null, 0)
}
/** Prepne modul a vráti ho presne tam, kde ostal. Druhé kliknutie na otvorený modul ide na jeho začiatok. */
export function prepni(m: Modul, prva: Stranka) {
  const bol = modul(), p = pamat.get(m)
  zapamataj()
  if (m === bol && !app.velky) ukaz(prva, null, null, 0)
  else if (m === bol) ukaz(app.stranka, app.detail, app.album, plocha.el?.scrollTop ?? 0)
  else ukaz(p?.stranka ?? prva, p?.detail ?? null, p?.album ?? null, p?.y ?? 0)
}
let odkial = 0
/** Späť z detailu presne na miesto, z ktorého sa otvoril. */
export const spat = () => ukaz(app.stranka, null, null, odkial)
export const domaca = (t: Titul): Stranka => (t.zdroj === 'IPTV' ? 'vod' : t.druh === 'film' ? 'filmy' : 'serialy')
export function otvor(t: Titul | string, vModule = false) {
  const x = typeof t === 'string' ? titul(t) : t
  if (vModule) zapamataj()
  if (!app.detail) odkial = vModule ? 0 : (plocha.el?.scrollTop ?? 0)
  ukaz(vModule ? domaca(x) : app.stranka, x, app.album, 0)
}
export function hraj(h: Hra, velky = h.druh === 'video', pozicia = h.druh === 'video' ? (h.titul?.priebeh ?? 0.004) : h.druh === 'hudba' ? 0.18 : 1) {
  const zmen = () => {
    odloz()
    Object.assign(app, { hra: h, hra_bezi: true, velky, hladanie: false, pozicia })
  }
  if (h.druh === 'tv' || h.druh === 'video') prechod(zmen)
  else zmen()
}
function odloz() {
  const h = app.hra
  if (h?.druh === 'tv' || h?.druh === 'video') app.posledne[h.druh] = { hra: h, pozicia: app.pozicia }
}
/** Stanica ↔ film: posledná vec druhého druhu, na ktorú sa dá vrátiť jedným kliknutím. */
export const druha = () => (app.hra?.druh === 'tv' ? app.posledne.video : app.hra?.druh === 'video' ? app.posledne.tv : (app.posledne.video ?? app.posledne.tv))
export function prehod() {
  const d = druha()
  if (!d) return
  hraj(d.hra, app.velky, d.pozicia)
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

const maj = titul('majak')
app.posledne.video = { hra: { druh: 'video', nazov: maj.nazov, pod: `${maj.rok} · ${maj.dlzka}`, titul: maj }, pozicia: maj.priebeh! }
