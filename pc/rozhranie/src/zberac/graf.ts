/** Výpočet grafov okna zberača: osi, krivky a stĺpce. Kreslí ich Graf.svelte. */
export interface Rad { c: number; farba: string; meno: string; body: [number, number | null][] }
export interface Moznosti {
  rady: Rad[]; popis: string; jedn: string; des?: number
  /** cieľ 60 °C a strop 70 °C */ pasma?: boolean; /** názvy dní alebo verzií; bez nich je os čas */ x?: string[]; /** dlhší názov do bubliny */ xNazov?: string[]
  ref?: [number, string]; stlpce?: boolean; /** počet aktualizácií nad stĺpcom */ znacky?: number[]; /** čiara pokračuje cez miesta bez hodnoty */ spoj?: boolean; /** čísla krabičiek na konci kriviek */ konce?: boolean
  x0?: number; x1?: number; xPopisy?: [number, string][]; xText?: (v: number) => string
}
export interface Napis { x: number; y: number; text: string; kotva?: 'start' | 'middle' | 'end'; trieda?: string }
export const CIEL = 60, STROP = 70

/** Číslo po slovensky: desatinná čiarka, znamienko mínus, bez zbytočnej nuly. */
export const sk = (x: number, d = 1) => x.toFixed(d).replace('.', ',').replace(/,0$/, '').replace('-', '−')
const pekne = (lo: number, hi: number, n: number): [number, number, number] => {
  const hrubo = (hi - lo) / n, m = 10 ** Math.floor(Math.log10(hrubo)), krok = ([1, 2, 2.5, 5, 10].find((x) => x * m >= hrubo) ?? 10) * m
  return [Math.floor(lo / krok) * krok, Math.ceil(hi / krok) * krok, krok]
}
const max = (v: number[], aspon: number) => v.reduce((a, b) => Math.max(a, b), aspon)

export function rozvrhni(o: Moznosti, W: number, H: number) {
  const maly = H < 120, L = maly ? 4 : 40, R = o.konce && !maly ? 34 : 12, T = maly ? 6 : 14, B = maly ? 6 : 28
  const { rady } = o, y = rady.flatMap((r) => r.body.flatMap((b) => (b[1] == null ? [] : [b[1]]))), xs0 = rady.flatMap((r) => r.body.map((b) => b[0]))
  const x0 = o.x0 ?? xs0.reduce((a, b) => Math.min(a, b), Infinity), x1 = o.x1 ?? max(xs0, -Infinity)
  let [yMin, yMax, krok] = o.stlpce ? pekne(0, max((o.x ?? []).map((_, i) => rady.reduce((a, r) => a + (r.body[i]?.[1] ?? 0), 0)), 4) + 1, 4)
    : o.pasma ? pekne(y.reduce((a, b) => Math.min(a, b), 38) - 1, max(y, 74) + 1, maly ? 2 : 5) : pekne(0, max(y, o.ref ? o.ref[0] * 1.3 : 1) * 1.06, 5)
  if (!o.pasma) yMin = 0
  const kat = o.x, pw = W - L - R, ph = H - T - B, krokX = kat ? pw / kat.length : 0
  const X = (v: number) => (kat ? L + krokX * (v + 0.5) : L + ((v - x0) / (x1 - x0 || 1)) * pw), Y = (v: number) => T + ph - ((v - yMin) / (yMax - yMin)) * ph
  const ciary: { y: number; zaklad: boolean }[] = [], napisy: Napis[] = [], hrany: Napis[] = [], konce: Napis[] = []
  if (!maly) {
    for (let v = yMin; v <= yMax + 1e-9; v += krok) { ciary.push({ y: Y(v), zaklad: v === yMin }); napisy.push({ x: L - 8, y: Y(v) + 4, text: sk(v), kotva: 'end' }) }
    if (kat) {
      const kazdy = Math.ceil(kat.length / Math.max(2, Math.floor(pw / 62)))
      kat.forEach((text, i) => { if ((kat.length - 1 - i) % kazdy === 0) napisy.push({ x: X(i), y: H - 8, text, kotva: 'middle' }) })
    } else (o.xPopisy ?? []).filter((_, i, a) => pw > 460 || i % 2 === 0 || a.length < 6).forEach(([v, text], i, a) => napisy.push({ x: X(v), y: H - 8, text, kotva: i === 0 ? 'start' : i === a.length - 1 ? 'end' : 'middle' }))
    if (o.pasma) hrany.push({ x: L + 6, y: Y(CIEL) - 6, text: `cieľ ${CIEL} °C` }, { x: L + 6, y: Y(STROP) - 6, text: `strop ${STROP} °C` })
  }
  if (o.ref) hrany.push({ x: L + 6, y: Y(o.ref[0]) - 6, text: o.ref[1] })
  const stlpce: { farba: string; d: string }[] = [], znacky: { x: number; y: number; n: number }[] = [], krivky: { farba: string; d: string; kruhy: { x: number; y: number }[] }[] = []
  if (o.stlpce && kat) {
    const sw = Math.min(26, krokX * 0.62)
    kat.forEach((_, i) => {
      let spolu = 0
      const zive = rady.filter((r) => (r.body[i]?.[1] ?? 0) > 0), l = X(i) - sw / 2
      zive.forEach((r, j) => {
        const v = r.body[i][1]!, hore = Y(spolu + v), vrch = j === zive.length - 1, h = Math.max(1, Y(spolu) - hore - (vrch ? 0 : 2)), z = Math.min(4, h)
        stlpce.push({ farba: r.farba, d: vrch ? `M${l} ${hore + h}V${hore + z}q0-${z} 4-${z}h${sw - 8}q4 0 4 ${z}V${hore + h}z` : `M${l} ${hore}h${sw}v${h}h-${sw}z` })
        spolu += v
      })
      const n = o.znacky?.[i]
      if (n) znacky.push({ x: X(i), y: Y(spolu), n })
    })
  } else for (const r of rady) {
    let d = '', pero = false
    const kruhy: { x: number; y: number }[] = []
    for (const [x, v] of r.body) {
      if (v == null) { pero &&= !!o.spoj; continue }
      d += `${pero ? 'L' : 'M'}${X(x).toFixed(1)} ${Y(v).toFixed(1)}`
      pero = true
      if (r.body.length <= 16) kruhy.push({ x: X(x), y: Y(v) })
    }
    krivky.push({ farba: r.farba, d, kruhy })
    const p = r.body.filter((b) => b[1] != null).at(-1)
    if (p && o.konce && !maly) konce.push({ x: W - R + 8, y: Y(p[1]!), text: String(r.c).padStart(2, '0'), trieda: 'silny' })
  }
  /* čísla na konci kriviek sa neprekrývajú */
  konce.sort((a, b) => a.y - b.y)
  for (let i = 1; i < konce.length; i++) if (konce[i].y - konce[i - 1].y < 14) konce[i].y = konce[i - 1].y + 14
  const pretek = konce.length ? konce.at(-1)!.y - (T + ph) : 0
  if (pretek > 0) konce.forEach((k) => (k.y -= pretek))
  konce.forEach((k) => (k.y += 4))
  const xs = kat ? kat.map((_, i) => i) : [...new Set(xs0)].sort((a, b) => a - b)
  return { maly, L, P: W - R, T, pw, ph, X, Y, ciary, napisy, hrany, konce, stlpce, znacky, krivky, xs, strop: o.pasma ? { y: Y(yMax), h: Y(STROP) - Y(yMax) } : null, tolerancia: kat ? 0 : (x1 - x0) * 0.02 }
}
/** Hodnota radu najbližšie k miestu `x`; merania krabičiek nemajú body v tých istých sekundách. */
export function hodnota(r: Rad, x: number, tolerancia: number): number | null {
  let naj: [number, number | null] | undefined
  for (const b of r.body) if (!naj || Math.abs(b[0] - x) < Math.abs(naj[0] - x)) naj = b
  return naj && Math.abs(naj[0] - x) <= tolerancia + 1e-9 ? naj[1] : null
}
