/** Čítanie verejných stránok staníc mimo okna: týždeň programu sa skladá vyše sekundy a okno by dovtedy stálo. */
import { ZDROJE_STRANOK, zlozZoStranok, type Polozka, type ZdrojStranok } from '../vecernica/04-jadro/src/zdroje/stranky.ts'

const posun = (den: string, o: number) => new Date(Date.parse(den) + o * 86_400_000).toISOString().slice(0, 10)

/** Riadky programu po dňoch. Pokazená stránka vráti prázdny deň a ostatné fungujú ďalej. */
function precitaj(z: ZdrojStranok, html: string, den: string): Record<string, Polozka[]> {
  const dni = z.naraz ? Array.from({ length: z.dniVpred + 2 }, (_, i) => posun(den, i - 1)) : [den]
  return Object.fromEntries(dni.map((d) => { try { return [d, z.citaj(html, d)] } catch { return [d, []] } }))
}

/** Neutrálny program (`program-stanic`): časy sú v sekundách, čitatelia ich majú v milisekundách. */
function zloz(riadky: string): string {
  const p = zlozZoStranok(JSON.parse(riadky) as Polozka[])
  return JSON.stringify({ format: 'program-stanic', verzia: 1, stanice: p.stanice, relacie: p.relacie.map((r) => ({ ...r, od: Math.round(r.od / 1000), do: Math.round(r.do / 1000) })) })
}

const ulohy = {
  /** Čo čitatelia vedia: koľko dní dopredu a či aj včerajšok. */
  zdroje: () => ZDROJE_STRANOK.map((z) => ({ id: z.id, vpred: z.dniVpred, vcera: !z.bezVcerajska })),
  precitaj: (id: string, html: string, den: string) => { const z = ZDROJE_STRANOK.find((x) => x.id === id); return z ? precitaj(z, html, den) : {} },
  zloz,
}
export type Ulohy = typeof ulohy

self.onmessage = (e: MessageEvent<[number, keyof Ulohy, unknown[]]>) => {
  const [cislo, meno, v] = e.data
  try { self.postMessage([cislo, (ulohy[meno] as (...v: unknown[]) => unknown)(...v)]) } catch (x) { self.postMessage([cislo, null, String(x)]) }
}
