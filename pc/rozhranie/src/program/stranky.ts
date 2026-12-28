/** Program z verejných stránok staníc, keď divák nemá IPTV. Stránky sťahuje šetrne program (`verejny_program.rs`),
 *  tu sa len prečítajú čitateľmi z Večernice a výsledok sa vráti programu, ktorý ho uloží v počítači diváka. */
import { ZDROJE_STRANOK, zlozZoStranok, type Polozka, type ZdrojStranok } from '../vecernica/04-jadro/src/zdroje/stranky.ts'
import { prikaz } from './most'

const DEN = 86_400_000
/** Kým stránky chodia, celý program sa skladá najviac takto často. */
const ZLOZIT_PO = 8_000
let ohlasene = false, bezi = false, zlozene = 0, casovac: ReturnType<typeof setTimeout> | undefined

const posun = (den: string, o: number) => new Date(Date.parse(den) + o * DEN).toISOString().slice(0, 10)

/** Riadky programu po dňoch. Pokazená stránka vráti prázdny deň a ostatné fungujú ďalej. */
export function precitaj(z: ZdrojStranok, html: string, den: string): Record<string, Polozka[]> {
  const dni = z.naraz ? Array.from({ length: z.dniVpred + 2 }, (_, i) => posun(den, i - 1)) : [den]
  return Object.fromEntries(dni.map((d) => { try { return [d, z.citaj(html, d)] } catch { return [d, []] } }))
}

/** Neutrálny program (`program-stanic`): časy sú v sekundách, čitatelia ich majú v milisekundách. */
export function naSubor(polozky: Polozka[]) {
  const p = zlozZoStranok(polozky)
  return { format: 'program-stanic', verzia: 1, stanice: p.stanice, relacie: p.relacie.map((r) => ({ ...r, od: Math.round(r.od / 1000), do: Math.round(r.do / 1000) })) }
}

async function zloz() {
  casovac = undefined
  zlozene = Date.now()
  await prikaz('stranky_program', { program: naSubor(await prikaz<Polozka[]>('stranky_riadky')) })
}

/** `cakaju` = koľko stiahnutých stránok čaká na prečítanie. */
export async function spracuj(cakaju: number) {
  if (bezi || (ohlasene && !cakaju)) return
  bezi = true
  try {
    let v = await prikaz<{ id: string; den: string }[]>('stranky', { zdroje: ZDROJE_STRANOK.map((z) => ({ id: z.id, vpred: z.dniVpred, vcera: !z.bezVcerajska })) })
    ohlasene = true
    if (!v.length) return
    for (; v.length; v = await prikaz('stranky')) {
      for (const { id, den } of v) {
        const z = ZDROJE_STRANOK.find((x) => x.id === id), html = await prikaz<string | null>('stranka', { id, den })
        await prikaz('stranka_precitana', { id, den, dni: z && html ? precitaj(z, html, den) : {} })
      }
    }
    casovac ??= setTimeout(() => void zloz(), Math.max(0, zlozene + ZLOZIT_PO - Date.now()))
  } finally {
    bezi = false
  }
}
