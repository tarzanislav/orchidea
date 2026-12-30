import { prikaz, type Odpoved, type Stav, type Strana, type Stranky } from './most'

export const STRANY = [['prehlad', 'Prehľad'], ['merania', 'Merania'], ['grafy', 'Grafy'], ['aktualizacie', 'Aktualizácie'], ['dennik', 'Denník']] as const
export type DruhGrafu = 'teplota' | 'najvyssia' | 'hevc' | 'aktivita' | 'vsetky'
export type Filter = 'vsetko' | 'dolezite' | 'aktualizacie' | 'merania' | 'vyvoj'
/** Ako často sa pýtať na zmeny, kým je okno vidieť. Bez zmeny odpovie motor prázdno a nič sa nekreslí. */
const OBNOVA_MS = 5000
const REZIM = 'zberac-rezim'
const ulozenyRezim = () => { try { return localStorage.getItem(REZIM) } catch { return null } }

/** Prečítaná stránka. Kým príde nová, na obrazovke ostáva predošlá. */
type Nacitana = { [S in Strana]: { strana: S; kr: number | null; obsah: Stranky[S] } }[Strana]
class Okno {
  strana = $state<Strana>('prehlad')
  kr = $state<number | null>(null)
  /** odkiaľ sa prišlo na stránku krabičky */
  odkial = $state<Strana>('prehlad')
  stav = $state.raw<Stav | null>(null)
  nacitane = $state.raw<Nacitana | null>(null)
  chyba = $state('')
  noc = $state(ulozenyRezim() !== 'den')
  hlaska = $state('')
  exportuje = $state(false)
  graf = $state<DruhGrafu>('teplota')
  tabulka = $state(false)
  skryte = $state<number[]>([])
  filter = $state<Filter>('vsetko')
  krabicka = $state('')
  hladaj = $state('')
}
export const okno = new Okno()
export const meno = (k: { c: number; nazov: string }) => `${String(k.c).padStart(2, '0')} ${k.nazov}`
export const krabicka = (c: number) => okno.stav?.krabicky.find((k) => k.c === c)
export const menoCisla = (c: number) => { const k = krabicka(c); return k ? meno(k) : String(c).padStart(2, '0') }
/** Farba krabičky je rovnaká vo všetkých grafoch; od deviatej sa opakujú. */
export const farba = (c: number) => `var(--s${((c - 1) % 8) + 1})`

function otazka(): Record<string, unknown> {
  const o = okno
  if (o.strana === 'krabicka') return { co: o.strana, c: o.kr }
  if (o.strana === 'dennik') return { co: o.strana, druh: o.filter, krabicka: o.krabicka ? +o.krabicka : null, hladaj: o.hladaj.trim() }
  return { co: o.strana }
}
let poradie = 0, caka = 0, poslednaOtazka = '', znacka = ''
/** Prečíta otvorenú stránku. Pri nezmenenej otázke pošle značku a bez zmeny sa nič nekreslí. */
export async function nacitaj() {
  const o = otazka(), kluc = JSON.stringify(o), { strana, kr } = okno, moje = ++poradie
  caka++
  try {
    const v = await prikaz<Odpoved | null>('obnov', kluc === poslednaOtazka ? { ...o, znacka } : o)
    if (moje !== poradie) return
    okno.chyba = ''
    if (!v) return
    okno.stav = v.stav
    okno.nacitane = { strana, kr, obsah: v.obsah } as Nacitana
    if (!ulozenyRezim()) okno.noc = !v.svetla
    ;[poslednaOtazka, znacka] = [kluc, v.znacka]
  } catch (e) {
    if (moje === poradie) okno.chyba = (e as Error).message
  } finally {
    caka--
  }
}
/** Obnovuje sa, len kým je okno vidieť. */
export function obnovuj() {
  const zisti = () => { if (!document.hidden && !caka) void nacitaj() }
  const c = setInterval(zisti, OBNOVA_MS)
  document.addEventListener('visibilitychange', zisti)
  /* zmenšené okno program nečíta; po návrate sa obnoví hneď */
  window.addEventListener('focus', zisti)
  void nacitaj()
  return () => { clearInterval(c); document.removeEventListener('visibilitychange', zisti); window.removeEventListener('focus', zisti) }
}
export function chod(strana: Strana, kr: number | null = null) {
  if (strana === 'krabicka' && okno.strana !== 'krabicka') okno.odkial = okno.strana
  okno.strana = strana
  okno.kr = kr
  void nacitaj()
}
export function prepniRezim() {
  okno.noc = !okno.noc
  try { localStorage.setItem(REZIM, okno.noc ? 'noc' : 'den') } catch { /* bez pamäte platí do zavretia okna */ }
}
let casHlasky: ReturnType<typeof setTimeout>
export function hlaska(t: string) {
  okno.hlaska = t
  clearTimeout(casHlasky)
  casHlasky = setTimeout(() => (okno.hlaska = ''), Math.max(2600, t.length * 70))
}
/** Vykoná príkaz, výsledok alebo chybu povie hláškou a stránku obnoví. */
export async function urob<T = string | null>(meno: string, v: Record<string, unknown> = {}, sprava = ''): Promise<T | undefined> {
  try {
    const o = await prikaz<T>(meno, v)
    const t = sprava || (typeof o === 'string' ? o : '')
    if (t) hlaska(t)
    void nacitaj()
    return o
  } catch (e) {
    hlaska((e as Error).message)
    return undefined
  }
}
