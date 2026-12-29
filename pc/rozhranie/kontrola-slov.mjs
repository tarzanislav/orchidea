// Stráž jednotného jazyka: v obrazovkách sa nesmie objaviť druhé slovo pre úkon, ktorý už meno má (src/lib/slovnik.ts).
import { readdirSync, readFileSync } from 'node:fs'
const zakazane = [
  [/>\s*(Pozerať|Pustiť|Pusti|Spustiť|Hrať)\b|["'`](Pozerať|Pustiť|Pusti|Spustiť)\b/, 'Prehrať'],
  [/Vyber za mňa|Prekvap ma/, 'Náhodný výber'],
  [/Celý program|Celá hudba|Celá Kinovna|Ukázať všetk/, 'Zobraziť všetko'],
  [/Uložiť na disk|Prevziať|Nahrať do počítača/, 'Stiahnuť'],
  [/\}\s*min\b(?!út)/, 'trvanie() zo slovníka'],
]
let chyb = 0
for (const f of readdirSync('src', { recursive: true }).filter((x) => x.endsWith('.svelte')))
  readFileSync(`src/${f}`, 'utf8').split('\n').forEach((r, i) => { for (const [vzor, spravne] of zakazane) if (vzor.test(r) && !r.includes('slovnik: výnimka')) { console.log(`src/${f}:${i + 1}  „${r.match(vzor)[0].replace(/^[>\s"'`]+/, '')}“ → ${spravne}`); chyb++ } })
/* Windows nerozlišuje veľké a malé písmená: `Ziva.svelte` a `ziva.svelte.ts` by tam boli ten istý súbor. */
const mena = new Map()
for (const f of readdirSync('src', { recursive: true }).filter((x) => /\.(svelte|ts)$/.test(x))) {
  const k = f.replace(/\.ts$/, '').toLowerCase()
  if (mena.has(k)) { console.log(`src/${f} a src/${mena.get(k)} sa vo Windows nedajú rozlíšiť`); chyb++ } else mena.set(k, f)
}
console.log(chyb ? `Nájdené: ${chyb}` : 'Slová a jednotky sú vo všetkých moduloch rovnaké.')
process.exit(chyb ? 1 : 0)
