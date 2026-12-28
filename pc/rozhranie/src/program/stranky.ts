/** Program z verejných stránok staníc, keď divák nemá IPTV. Stránky sťahuje šetrne program (`verejny_program.rs`),
 *  tu sa len prečítajú čitateľmi z Večernice a výsledok sa vráti programu, ktorý ho uloží v počítači diváka. */
import { prikaz } from './most'
import type { Ulohy } from './stranky.worker'

/** Kým stránky chodia, celý program sa skladá najviac takto často. */
const ZLOZIT_PO = 8_000
let citatelia: Worker | null = null, cislo = 0
const cakajuce = new Map<number, [(v: unknown) => void, (e: Error) => void]>()
function uloha<K extends keyof Ulohy>(meno: K, ...v: Parameters<Ulohy[K]>): Promise<ReturnType<Ulohy[K]>> {
  if (!citatelia) {
    citatelia = new Worker(new URL('./stranky.worker.ts', import.meta.url), { type: 'module' })
    citatelia.onmessage = (e: MessageEvent<[number, unknown, string?]>) => {
      const [n, ok, chyba] = e.data, c = cakajuce.get(n)
      cakajuce.delete(n)
      if (chyba) c?.[1](new Error(chyba)); else c?.[0](ok)
    }
    citatelia.onerror = () => { for (const [, nie] of cakajuce.values()) nie(new Error('Program staníc sa nepodarilo prečítať.')); cakajuce.clear() }
  }
  return new Promise((ano, nie) => { cakajuce.set(++cislo, [ano as (v: unknown) => void, nie]); citatelia!.postMessage([cislo, meno, v]) })
}

let ohlasene = false, bezi = false, zlozene = 0, casovac: ReturnType<typeof setTimeout> | undefined
async function zloz() {
  casovac = undefined
  zlozene = Date.now()
  await prikaz('stranky_program', { program: await uloha('zloz', await prikaz<string>('stranky_riadky')) })
}

/** `cakaju` = koľko stiahnutých stránok čaká na prečítanie. */
export async function spracuj(cakaju: number) {
  if (bezi || (ohlasene && !cakaju)) return
  bezi = true
  try {
    let v = await prikaz<{ id: string; den: string }[]>('stranky', { zdroje: await uloha('zdroje') })
    ohlasene = true
    if (!v.length) return
    for (; v.length; v = await prikaz('stranky')) {
      for (const { id, den } of v) {
        const html = await prikaz<string | null>('stranka', { id, den })
        await prikaz('stranka_precitana', { id, den, dni: html ? await uloha('precitaj', id, html, den) : {} })
      }
    }
    casovac ??= setTimeout(() => void zloz(), Math.max(0, zlozene + ZLOZIT_PO - Date.now()))
  } finally {
    bezi = false
  }
}
