import { prikaz, type DruhVod, type VodKategorie, type VodTitul, type VodZoznam } from './most'
import { app, oznam, pamat } from './stav.svelte'

/* Filmy a seriály z IPTV. Môžu ich byť desaťtisíce, preto sa pýta len na to, čo je práve vidieť. */
const STRANA = 60
const PLAGATOV = 600
export type Moje = 'oblubene' | 'chcem' | 'rozpozerane'
const nova = () => ({ kategorie: null as VodKategorie | null, kategoria: null as string | null, moje: null as Moje | null, text: '', hladat: '', radenie: 'pridane' as string, celkom: null as number | null, nacitava: false, chyba: '', strany: {} as Record<number, VodTitul[]>, pismena: [] as [string, number][], rozpozerane: [] as VodTitul[], posun: 0 })
export const vod = $state({ film: nova(), serial: nova(), plagaty: {} as Record<string, string> })

/** Každý nový výber má svoje číslo; odpoveď na starší sa zahodí. */
const vyber = { film: 0, serial: 0 }
const bezi = new Set<string>()
/** `znova` = človek stlačil Skúsiť znova; bez toho sa program po chybe servera sám nepýta. */
async function strana(d: DruhVod, n: number, znova = false) {
  const k = vod[d], v = vyber[d], id = `${d} ${v} ${n}`
  if (bezi.has(id)) return
  bezi.add(id)
  try {
    const o = await prikaz<VodZoznam>('vod_zoznam', { druh: d, kategoria: k.kategoria, moje: k.moje, hladat: k.hladat.trim(), radenie: k.radenie, od: n * STRANA, pocet: STRANA, znova })
    if (v !== vyber[d]) return
    Object.assign(k, { celkom: o.celkom, nacitava: o.nacitava, chyba: '' })
    k.strany[n] = o.polozky
    if (n === 0) k.pismena = o.pismena ?? []
  } catch (e) {
    if (v === vyber[d]) Object.assign(k, { chyba: (e as Error).message, nacitava: false })
  } finally {
    bezi.delete(id)
  }
}
const strany = (od: number, po: number) => { const z = []; for (let n = Math.floor(od / STRANA); n * STRANA < po; n++) z.push(n); return z }
/** Donačíta tituly od – po, ktoré ešte nemá. */
export function ukaz(d: DruhVod, od: number, po: number) {
  for (const n of strany(od, Math.max(po, 1))) if (!vod[d].strany[n]) void strana(d, n)
}
export const titulNa = (d: DruhVod, i: number): VodTitul | undefined => vod[d].strany[Math.floor(i / STRANA)]?.[i % STRANA]

/** Počet v ponuke; kým sa zoznam neotvorí, je to posledný známy, server sa kvôli nemu nepýta. */
export const pocetVod = (d: DruhVod) => { const k = vod[d].kategorie; return k && !k.nacitava ? k.vsetky : app.stav?.skuska ? null : +(pamat.citaj(`pocet-${d}`) ?? 0) || null }
export async function nacitajKategorie(d: DruhVod, znova = false) {
  try {
    const o = vod[d].kategorie = await prikaz<VodKategorie>('vod_kategorie', { druh: d, znova })
    if (!o.nacitava && !app.stav?.skuska) pamat.pis(`pocet-${d}`, String(o.vsetky))
  } catch (e) { oznam((e as Error).message) }
}
const V_RADE = 8
/** Rad Pokračovať nad všetkými titulmi. */
export async function nacitajRozpozerane(d: DruhVod) {
  if (!vod[d].kategorie?.rozpozerane) { vod[d].rozpozerane = []; return }
  try { vod[d].rozpozerane = (await prikaz<VodZoznam>('vod_zoznam', { druh: d, kategoria: null, moje: 'rozpozerane', hladat: '', radenie: 'pridane', od: 0, pocet: V_RADE })).polozky } catch { /* bez radu sa dá zaobísť, chybu ukáže zoznam */ }
}
/** Iná kategória, hľadanie alebo radenie: zoznam sa začne odznova. */
export function vyberZ(d: DruhVod, z: Partial<Pick<ReturnType<typeof nova>, 'kategoria' | 'moje' | 'hladat' | 'radenie'>>, znova = false) {
  vyber[d]++
  Object.assign(vod[d], z, { strany: {}, pismena: [], celkom: null, chyba: '', posun: 0 })
  void strana(d, 0, znova)
}
/** Po zmene v programe obnoví, čo je vidieť; ostatné strany zahodí, aby neukazovali starý stav. */
export async function obnovVidene(d: DruhVod, od: number, po: number) {
  const z = strany(od, Math.max(po, 1))
  await Promise.all([nacitajKategorie(d).then(() => nacitajRozpozerane(d)), ...z.map((n) => strana(d, n))])
  for (const n of Object.keys(vod[d].strany)) if (!z.includes(+n)) delete vod[d].strany[+n]
}

const pytane = new Set<string>()
/** Plagáty viditeľných titulov. Čo program ešte nemá, vypýta sa znova až po ďalšej udalosti. */
export async function plagaty(kluce: string[]) {
  const z = kluce.filter((k) => !vod.plagaty[k] && !pytane.has(k))
  if (!z.length) return
  for (const k of z) pytane.add(k)
  try {
    Object.assign(vod.plagaty, await prikaz<Record<string, string>>('plagaty', { kluce: z }))
  } catch { /* bez plagátu ostane farebná karta s názvom */ }
  const vsetky = Object.keys(vod.plagaty)
  for (const k of vsetky.slice(0, Math.max(0, vsetky.length - PLAGATOV))) if (!kluce.includes(k)) { delete vod.plagaty[k]; pytane.delete(k) }
}
export const znovaPlagaty = () => { for (const k of pytane) if (!vod.plagaty[k]) pytane.delete(k) }

/* Ponuka vľavo: hľadanie a kategórie */
export const mojeTituly = (d: DruhVod) => ([['oblubene', 'Obľúbené', vod[d].kategorie?.oblubene ?? 0], ['chcem', 'Chcem vidieť', vod[d].kategorie?.chcem ?? 0], ['rozpozerane', 'Rozpozerané', vod[d].kategorie?.rozpozerane ?? 0]] as [Moje, string, number][]).filter(([id, , n]) => n || id === vod[d].moje)
let cakaj: ReturnType<typeof setTimeout>
/** Hľadá, až keď človek prestane písať; Enter hneď. */
export function hladajTitul(d: DruhVod, text: string, hned = false) {
  vod[d].text = text
  clearTimeout(cakaj)
  cakaj = setTimeout(() => { if (text.trim() !== vod[d].hladat.trim()) { app.titul = null; vyberZ(d, { hladat: text, kategoria: null, moje: null }) } }, hned ? 0 : 400)
}
export function vyberKategoriu(d: DruhVod, z: { kategoria?: string | null; moje?: Moje | null }) {
  clearTimeout(cakaj)
  vod[d].text = ''
  app.titul = null
  vyberZ(d, { kategoria: null, moje: null, hladat: '', ...z })
}
