/** Jeden jazyk pre všetky moduly: rovnaký úkon má všade to isté slovo a rovnaká veličina ten istý zápis.
 *  Zásada A11 konceptu („rovnaký pojem = rovnaké správanie všade“). Stráži to `npm run slova`. */
export const S = {
  prehrat: 'Prehrať', pokracovat: 'Pokračovať', odZaciatku: 'Od začiatku', stiahnut: 'Stiahnuť', pripomenut: 'Pripomenúť',
  vsetko: 'Zobraziť všetko', nahodne: 'Náhodný výber', spat: 'Späť',
} as const
const cislo = (x: number, miest = 1) => x.toLocaleString('sk', { maximumFractionDigits: miest })
/** Trvanie: „45 min“, „2 h“, „1 h 54 min“ – nikdy „114 min“. */
export const trvanie = (min: number) => (min < 60 ? `${min}\u00a0min` : min % 60 ? `${Math.floor(min / 60)}\u00a0h ${min % 60}\u00a0min` : `${min / 60}\u00a0h`)
/** „1 deň“, „3 dni“, „7 dní“ */
export const dniArchivu = (n: number) => (n ? `${n}\u00a0${n === 1 ? 'deň' : n < 5 ? 'dni' : 'dní'}` : 'bez archívu')
export const velkost = (gb: number) => `${cislo(gb)} GB`
export const tok = (mb: number) => `${cislo(mb)} MB/s`
