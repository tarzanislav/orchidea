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
console.log(chyb ? `Nájdené: ${chyb}` : 'Slová a jednotky sú vo všetkých moduloch rovnaké.')
process.exit(chyb ? 1 : 0)
