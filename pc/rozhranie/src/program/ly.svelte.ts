import { hra } from './hra.svelte'
import { prikaz, type LyAlbum, type LyHra, type LyKniznica, type LyRad, type LyPolozkaRadu, type LySkladba, type LyVyber, type LyZvuk } from './most'
import { Odlozene } from './odlozene.svelte'
import { SkladObrazkov } from './sklad.svelte'
import { app, chod, obnov, obnovVzdy, oznam, type Stranka } from './stav.svelte'
import { Strany } from './strany.svelte'
import { trvanie } from '../lib/slovnik'
/* LÝRA v programe: hudba v počítači a rádiá. Knižnicu aj rad drží motor, stránka len ukazuje, čo z nich vidno. */
export const minuty = (s: number) => trvanie(Math.max(1, Math.round(s / 60)))
export const dlzka = (s: number | null) => { if (s === null) return ''; const z = Math.round(s), h = Math.floor(z / 3600), m = Math.floor(z / 60) % 60, d = (x: number) => String(x).padStart(2, '0'); return h ? `${h}:${d(m)}:${d(z % 60)}` : `${m}:${d(z % 60)}` }
const tvary = (n: number, a: string, b: string, c: string) => `${n.toLocaleString('sk')} ${n === 1 ? a : n > 1 && n < 5 ? b : c}`
export const skladieb = (n: number) => tvary(n, 'skladba', 'skladby', 'skladieb')
export const albumov = (n: number) => tvary(n, 'album', 'albumy', 'albumov')

class Ly {
  kniznica = $state.raw<LyKniznica | null>(null)
  /** čo z LÝRY hrá; `null` = nehrá hudba */
  hra = $state.raw<LyHra | null>(null)
  zvuk = $state.raw<LyZvuk | null>(null)
  /** mení sa po každej vlastnej úprave obľúbených a zoznamov */
  zmena = $state(0)
  bez = $derived(this.kniznica?.stav === 'bez')
  /** kľúč skladby alebo rádia v prehrávači */
  kluc = $derived(hra.druh === 'hudba' && hra.s?.co && 'kluc' in hra.s.co ? String(hra.s.co.kluc) : '')
  async nacitaj() { this.kniznica = await prikaz<LyKniznica>('ly_kniznica') }
  async nacitajHru() { this.hra = hra.druh === 'hudba' ? await prikaz<LyHra>('ly_hra') : null }
  async nacitajZvuk(zmen: Partial<LyZvuk> = {}) { try { this.zvuk = await prikaz<LyZvuk>('ly_zvuk', zmen) } catch (e) { oznam((e as Error).message) } }
}
export const ly = new Ly()
/** Podľa čoho sa pozná, že zoznamy LÝRY už nie sú rovnaké. */
export const odtlacokLy = () => JSON.stringify([ly.kniznica?.stav, ly.kniznica?.skladieb, ly.kniznica?.albumov, ly.kniznica?.interpretov, ly.zmena])

export const obaly = new SkladObrazkov('ly_obaly', ['obal', 'velky'], false)
/** Obal skladby je obal jej albumu, aby sa nesťahoval dvakrát. */
export const obalSkladby = (s: Pick<LySkladba, 'obal' | 'album_kluc'> | undefined) => (s?.obal ? obaly.daj('obal', s.album_kluc) : undefined)

/* ---- obľúbené ---- */
const hviezdy = new Odlozene()
export const oblubene = (kluc: string, zProgramu: boolean) => hviezdy.je(kluc, zProgramu)
export const prepniOblubene = (kluc: string, zProgramu: boolean) => hviezdy.prepni(kluc, zProgramu, async (ano) => {
  try { await prikaz('ly_oblub', { kluc, ano }) } catch (e) { oznam((e as Error).message) }
  ly.zmena++
  await obnov()
})

/* ---- hranie ---- */
let naposledy = { co: '', kedy: -1e9 }
/** Všetko z výberu ide do radu a hrá sa od miesta `od`. Druhé kliknutie na to isté sa neposiela. */
export function hrajVyber(co: LyVyber, z: { od?: number; kluc?: string; nahodne?: boolean } = {}) {
  const toto = JSON.stringify([co, z])
  if (toto === naposledy.co && performance.now() - naposledy.kedy < 1000) return
  naposledy = { co: toto, kedy: performance.now() }
  void prikaz('ly_prehrat', { co, ...z }).catch((e: Error) => oznam(e.message))
}
export const jeHrana = (kluc: string) => !!kluc && ly.kluc === kluc
/** Skladba z tabuľky: tá, čo hrá, sa pozastaví. */
export function hrajSkladbu(co: LyVyber, od: number, s: LySkladba) { if (jeHrana(s.kluc)) hra.prepni(); else hrajVyber(co, { od, kluc: s.kluc }) }
export const hraAlbum = (kluc: string) => hra.druh === 'hudba' && ly.hra?.skladba?.album_kluc === kluc
export function hrajAlbum(a: Pick<LyAlbum, 'kluc'>) { if (hraAlbum(a.kluc)) hra.prepni(); else hrajVyber({ druh: 'album', kluc: a.kluc }) }
export function hrajRadio(r: { kluc: string; nazov: string }) { if (jeHrana(r.kluc)) hra.prepni(); else hra.pust({ druh: 'radio', kluc: r.kluc }, { nazov: r.nazov, velky: app.velky && hra.druh === 'hudba' }) }
export async function zarad(co: LyVyber, kam: 'dalsie' | 'koniec', nazov = '') {
  try {
    const nehralo = hra.druh !== 'hudba' || !ly.hra?.skladba, o = await prikaz<{ pridanych: number }>('ly_zarad', { co, kam })
    if (!nehralo) oznam(o.pridanych === 1 && nazov ? `${nazov}: ${kam === 'dalsie' ? 'pôjde ako ďalšia' : 'na konci radu'}` : kam === 'dalsie' ? 'Pôjdu ako ďalšie' : 'Zaradené na koniec')
  } catch (e) { oznam((e as Error).message) }
}

/* ---- rad ---- */
class Rad {
  h = $state.raw<LyRad | null>(null)
  polozky = new Strany<LyPolozkaRadu>(async (od, pocet) => { const o = await prikaz<LyRad>('ly_rad', { od, pocet }); this.h = o; return { ...o, nacitava: false } })
  pocet = $derived(this.h?.celkom ?? null)
  async uprav(urob: string, v: Record<string, unknown> = {}) {
    try { await prikaz('ly_rad_uprav', { urob, ...v }) } catch (e) { oznam((e as Error).message) }
    await obnov()
  }
  nahodne = () => void this.uprav('nahodne', { ano: !(this.h ?? ly.hra)?.nahodne })
  opakovat = () => { const o = (this.h ?? ly.hra)?.opakovat; void this.uprav('opakovat', { ako: o === 'vsetko' ? 'jednu' : o === 'jednu' ? 'nie' : 'vsetko' }) }
}
export const rad = new Rad()
export const radVidno = () => hra.druh === 'hudba' && (app.velky ? hra.bocne === 'zoznam' : app.radVidno)

/* ---- otvorený album, interpret a zoznam ---- */
const KDE = { album: 'lyalbumy', interpret: 'lyinterpreti', zoznam: 'lyzoznamy' } as const
interface Zastavka { stranka: Stranka; lyra: typeof app.lyra; y: number }
class Cesta {
  #z: Zastavka[] = []
  /** kam posunúť stránku, na ktorú sa práve vrátilo */
  ciel = 0
  plocha: HTMLElement | undefined
  otvor(druh: 'album' | 'interpret' | 'zoznam', kluc: string) {
    if (app.lyra?.druh === druh && app.lyra.kluc === kluc) { if (app.velky) app.velky = false; return }
    const z = castLyry(app.stranka) ? [...this.#z, { stranka: app.stranka, lyra: app.lyra, y: app.velky ? 0 : (this.plocha?.scrollTop ?? 0) }] : []
    const hladane = app.hladane.lyra
    chod(KDE[druh])
    /* Hľadaný text ostane, aby sa dalo vrátiť k výsledkom. */
    if (z.some((x) => x.stranka === 'lyhladat')) app.hladane.lyra = hladane
    this.#z = z
    this.ciel = 0
    app.lyra = { druh, kluc }
    void obnov()
  }
  spat = () => {
    const x = this.#z.pop(), z = this.#z
    if (!x) { app.lyra = null; this.ciel = 0; void obnov(); return }
    const hladane = app.hladane.lyra
    chod(x.stranka)
    app.hladane.lyra = x.stranka === 'lyhladat' || z.some((y) => y.stranka === 'lyhladat') ? hladane : ''
    this.#z = z
    app.lyra = x.lyra
    this.ciel = x.y
    void obnov()
  }
  /** Iná stránka z ponuky: cesta späť už neplatí. */
  zabudni() { this.#z = []; this.ciel = 0 }
}
export const castLyry = (s: Stranka) => s.startsWith('ly')
export const cesta = new Cesta()

/* Čo hrá, treba vedieť na každej stránke kvôli lište dole; rad, len keď je otvorený. */
obnovVzdy.push(async () => {
  if (hra.druh === 'hudba') await ly.nacitajHru()
  if (radVidno()) await rad.polozky.obnov()
  void obaly.obnov()
})
