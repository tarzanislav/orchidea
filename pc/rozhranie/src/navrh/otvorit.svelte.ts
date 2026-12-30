import { jeAdresa, type OtvoritAkcie } from '../komponenty/otvorit/otvorit'
import { app, hrajVlastne, oznam, type Video } from '../lib/stav.svelte'
/* Otvoriť v klikacom návrhu: súbor sa nikdy nečíta ani neposiela, použije sa len jeho názov a obraz je kresba. */
export const VIDEA: Video[] = [['01 Cesta k moru', '0 h 12 min'], ['02 Prvý večer', '0 h 8 min'], ['03 Loď na ostrov', '0 h 24 min', 0.42], ['04 Maják nad zálivom', '0 h 17 min'], ['05 Trh v starom meste', '0 h 6 min'], ['06 Búrka', '0 h 4 min'], ['07 Posledný západ slnka', '0 h 11 min'], ['08 Domov cez hory', '0 h 31 min']].map(([nazov, dlzka, od], k) => ({ k, nazov: nazov as string, dlzka: dlzka as string, od: od as number | undefined }))
const VIDEO = /\.(mp4|m4v|mkv|webm|mov|avi|ts|m2ts|mts|mpg|mpeg|vob|flv|wmv|3gp|m3u8|mpd|mp3|aac|m4a|flac|ogg|opus|wav)$/i
const bezPripony = (n: string) => n.replace(/\.[a-z0-9]{2,5}$/i, '').replace(/[._]+/g, ' ').trim()
const video = (n: string, k = 0): Video => ({ k, nazov: bezPripony(n), dlzka: '1 h 20 min' })
export const otvoritNavrhu: OtvoritAkcie = {
  subor: () => { hrajVlastne('Súbor z počítača', [video('Výlet na Roháče.mp4')]); oznam('V programe si tu vyberieš súbor') },
  priecinok: () => { hrajVlastne('Dovolenka pri mori', VIDEA); oznam('V programe si tu vyberieš priečinok') },
  adresa: () => { app.adresa = { text: '', skusa: false, chyba: '' } },
}
/** Prečo sa adresa prehrať nedá; prázdny text = dá sa. V programe to zistí motor. */
export function webStranka(t: string) {
  let u: URL
  try { u = new URL(/^[a-z]+:\/\//i.test(t) ? t : `https://${t}`) } catch { return 'Toto nie je webová adresa. Začína sa https:// alebo http://' }
  if (!u.hostname.includes('.')) return 'Toto nie je webová adresa. Začína sa https:// alebo http://'
  return VIDEO.test(u.pathname) ? '' : 'Na tejto adrese je webová stránka, nie video. Potrebný je priamy odkaz, zvyčajne sa končí na .mp4, .mkv alebo .m3u8.'
}
export function otvorAdresu(t: string) {
  app.adresa = { text: t, skusa: true, chyba: '' }
  setTimeout(() => {
    if (app.adresa?.text !== t || !app.adresa.skusa) return
    const chyba = webStranka(t)
    if (chyba) return void Object.assign(app.adresa, { skusa: false, chyba })
    app.adresa = null
    hrajVlastne('Z internetu', [video(decodeURIComponent(t.split(/[?#]/)[0]!.split('/').pop()!))])
  }, 900)
}
export function vlozene(e: ClipboardEvent) {
  if (e.target instanceof HTMLInputElement || app.adresa) return
  const a = jeAdresa(e.clipboardData?.getData('text') ?? '')
  if (a) { e.preventDefault(); otvorAdresu(a) }
}
export function pustene(e: DragEvent) {
  const d = e.dataTransfer
  if (!d) return
  if (d.files.length) {
    if (d.items[0]?.webkitGetAsEntry?.()?.isDirectory) return hrajVlastne(d.files[0]!.name, VIDEA)
    const z = [...d.files].map((f) => f.name).filter((x) => VIDEO.test(x)).sort((a, b) => a.localeCompare(b, 'sk', { numeric: true }))
    return z.length ? hrajVlastne(z.length > 1 ? 'Vybrané súbory' : 'Súbor z počítača', z.map(video)) : oznam(`${d.files[0]!.name}: takýto súbor sa prehrať nedá`)
  }
  const a = jeAdresa(d.getData('text/uri-list').split('\n').find((x) => x && !x.startsWith('#')) ?? d.getData('text'))
  if (a) otvorAdresu(a)
}
