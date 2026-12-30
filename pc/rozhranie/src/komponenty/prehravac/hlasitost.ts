/* Hlasitosť 0 až 200 %. Bežná časť do 100 % má tri štvrtiny posuvníka, zosilnenie zvyšok; na 100 % sa posuvník zastaví. */
const BEZNA = 75, MAGNET = 2.5
export const naPosuvnik = (h: number, max: number) => (max <= 100 ? h : h <= 100 ? (h * BEZNA) / 100 : BEZNA + ((h - 100) * (100 - BEZNA)) / (max - 100))
export function zPosuvnika(x: number, max: number): number {
  if (max <= 100) return Math.round(x)
  if (Math.abs(x - BEZNA) <= MAGNET) return 100
  return Math.round(x < BEZNA ? (x * 100) / BEZNA : 100 + ((x - BEZNA) * (max - 100)) / (100 - BEZNA))
}
/** Koliesko a šípky sa na 100 % zastavia. Zosilní sa, až keď človek na chvíľu prestane a začne znova. */
export function krokHlasitosti() {
  let zastavene = -Infinity
  return (h: number, o: number, max: number, teraz = performance.now()): number => {
    const n = Math.max(0, Math.min(max, h + o))
    if (max > 100 && o > 0 && h <= 100 && n >= 100 && (h < 100 || teraz - zastavene < 700)) { zastavene = teraz; return 100 }
    return n
  }
}
