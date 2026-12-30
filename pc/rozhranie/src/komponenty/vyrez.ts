/** Výrez v stránke, cez ktorý vidno obraz kreslený pod ňou. V bodoch okna, `r` je zaoblenie. */
export interface Diera { x: number; y: number; w: number; h: number; r: number }
/** `cele` = vyrezaná je celá kostra aj s obsahom (obraz v rohu alebo cez celé okno); inak len pozadie, takže nápisy nad
    obrazom ostanú. `pohyb` = výrez sa hýbe spolu s obrazom, rovnakou krivkou ako v motore. */
export interface Vyrez { diera: Diera; cele: boolean; pohyb: boolean }
export const POHYB_MS = 220
/** Všetko okrem diery; `w` a `h` sú rozmery orezávaného prvku, ktorý je v okne na mieste `x0`, `y0`. */
export function okrem(d: Diera, w: number, h: number, x0 = 0, y0 = 0): string {
  const x = d.x - x0, y = d.y - y0, r = Math.min(d.r, d.w / 2, d.h / 2), a = `A${r} ${r} 0 0 1`
  return `path(evenodd, "M0 0H${w}V${h}H0Z M${x + r} ${y}H${x + d.w - r}${a} ${x + d.w} ${y + r}V${y + d.h - r}${a} ${x + d.w - r} ${y + d.h}H${x + r}${a} ${x} ${y + d.h - r}V${y + r}${a} ${x + r} ${y}Z")`
}
