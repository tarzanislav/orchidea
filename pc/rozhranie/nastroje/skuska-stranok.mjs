// Prečíta stránky stiahnuté príkladom `verejne_stranky` a vypíše len počty: koľko relácií má ktorá stanica.
// node nastroje/skuska-stranok.mjs            → id čitateľov (pre príklad)
// node nastroje/skuska-stranok.mjs <priečinok>
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { ZDROJE_STRANOK, zlozZoStranok } from '../src/vecernica/04-jadro/src/zdroje/stranky.ts'

const priecinok = process.argv[2]
if (!priecinok) { console.log(ZDROJE_STRANOK.map((z) => z.id).join(' ')); process.exit() }
const subory = existsSync(priecinok) ? readdirSync(priecinok).filter((f) => f.endsWith('.html')) : []
let polozky = [], prazdne = []
for (const z of ZDROJE_STRANOK) {
  const f = subory.find((x) => x.startsWith(`${z.id}_`))
  const v = f ? z.citaj(readFileSync(`${priecinok}/${f}`, 'utf8'), f.slice(z.id.length + 1, -5)) : []
  if (!v.length) prazdne.push(`${z.id} ${f ? 'stránka sa zmenila' : 'nestiahnuté'}`)
  polozky.push(...v)
}
const p = zlozZoStranok(polozky)
for (const s of p.stanice) console.log(`${s.nazov.padEnd(18)} ${s.krajina ?? '– '}  ${p.relacie.filter((r) => r.stanica === s.id).length}`)
console.log(`\nstaníc ${p.stanice.length}, relácií ${p.relacie.length}`)
if (prazdne.length) console.log(`bez programu: ${prazdne.join(', ')}`)
process.exit(p.stanice.length >= 20 ? 0 : 1)
