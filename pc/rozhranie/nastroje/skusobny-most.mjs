/* Náhrada programu na skúšanie obrazoviek: odpovedá na príkazy mosta vymyslenými údajmi. Nič nesťahuje ani neprehráva.
 * npm run program && node nastroje/skusobny-most.mjs [port] [navrh]   →   http://127.0.0.1:8099/program.html
 * `navrh` = filmy a seriály tie isté ako v klikacom návrhu, aby sa obrazovky dali porovnať; inak ich je päťtisíc. */
import { readFile } from 'node:fs/promises'
import { createServer } from 'node:http'
import { extname, join, normalize } from 'node:path'
import { createServer as vite } from 'vite'
/* Stanice sú tie isté ako v klikacom návrhu, aby sa obrazovky dali porovnať vedľa seba. */
const v = await vite({ configFile: false, root: new URL('..', import.meta.url).pathname, server: { middlewareMode: true, ws: false }, optimizeDeps: { noDiscovery: true }, appType: 'custom', logLevel: 'error' })
const U = await v.ssrLoadModule('/src/lib/udaje.ts'), { stanice: STANICE } = U, { kresli } = await v.ssrLoadModule('/src/lib/scena.ts')
const NAVRH = process.argv.includes('navrh')
await v.close()
const MOJE = ['fatra', 'luna', 'x17', 'orbis', 'vltava', 'dunaj', 'x23', 'arena']
const KOREN = new URL('../../okno/stranka/', import.meta.url).pathname
const TERAZ = Math.floor(Date.now() / 1000)
const A = ['Tichý', 'Posledný', 'Modrý', 'Stratený', 'Papierový', 'Zimný', 'Druhý', 'Sklenený', 'Nočný', 'Kamenný', 'Zabudnutý', 'Dlhý', 'Starý', 'Medený', 'Biely', 'Čierny'], B = ['maják', 'vlak', 'dážď', 'most', 'hodinár', 'prameň', 'pasažier', 'klobúk', 'maratón', 'dom', 'ostrov', 'dvor', 'kohút', 'lampár', 'mlyn', 'autobus', 'sad'], C = ['', '', ' v hmle', ' na konci sveta', ' 2', ' bez mena', ' u starej mlynárky a jej troch zabudnutých synov', ' v noci', ' za riekou']
const ZANRE = ['Komédia', 'Krimi', 'Dráma', 'Rozprávka', 'Dokument', 'Triler', 'Rodinný', 'Sci-fi']
const nahoda = (n) => { let x = (n * 2654435761) >>> 0; x ^= x >>> 15; return ((x * 2246822519) >>> 0) / 4294967296 }
const cisty = (s) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase()
const stav = () => ({ stav: 'nic', popis: null, podiel: null, stiahnute: false, pozrete: false, rozpozerane: null })
const vytvor = (druh, pocet, o) => Array.from({ length: pocet }, (_, i) => { const r = (k) => nahoda(i * 7 + k + o); return { kluc: `${druh[0]}${i}`, druh, nazov: A[Math.floor(r(1) * A.length)] + ' ' + B[Math.floor(r(2) * B.length)] + C[Math.floor(r(3) * C.length)], rok: r(4) < 0.06 ? null : 1958 + Math.floor(r(5) * 69), zaner: r(6) < 0.05 ? null : ZANRE[Math.floor(r(7) * 8)], hodnotenie: r(8) < 0.1 ? null : Math.round(r(9) * 60 + 35) / 10, plagat: r(10) > 0.12, ...stav(), oblubene: i % 97 === 3, chcem: i % 131 === 5, kinovna: r(11) < 0.08 ? druh : null, kat: `k${Math.floor(r(12) * 24)}` } })
const minuty = (s) => { const [, h, m] = /(?:(\d+) h ?)?(?:(\d+) min)?/.exec(s); return (+(h ?? 0) * 60 + +(m ?? 0)) * 60 }
const zNavrhu = (druh) => U.tituly.filter((x) => x.druh === druh && U.vZdroji(x, 'IPTV')).map((x, i) => { const p = U.podrobnosti(x); return { ...stav(), kluc: `${druh[0]}${i}`, druh, nazov: x.nazov, rok: x.rok, zaner: x.zaner.join(', '), hodnotenie: x.hodnotenie, plagat: true, oblubene: false, chcem: !!x.chcem, pozrete: !!x.videl, rozpozerane: x.priebeh ?? null, kinovna: null, kat: '', x, p } })
const TITULY = NAVRH ? { film: zNavrhu('film'), serial: zNavrhu('serial') } : { film: vytvor('film', 4312, 0), serial: vytvor('serial', 806, 90000) }
if (!NAVRH) { TITULY.film[2].pozrete = true; TITULY.film[4].rozpozerane = 0.4; TITULY.film[6].stiahnute = true }
const DIELY = new Map()
const POPISY = ['Vlak odchádza o hodinu skôr a nikto nevie prečo.', 'V kupé ostal len kabát a lístok bez dátumu.', 'Ema nájde v archíve dve mapy tej istej trate.', 'Pasažier, ktorého nikto nevidel nastúpiť, chce vystúpiť.', 'Uprostred tunela zhasnú svetlá aj rádio.', 'List bez adresy sa vráti po dvadsiatich rokoch.', 'Zastávka na znamenie, ktorú nikto nedal.', 'Na konečnej čaká niekto, kto tam nemal byť.']
const serieNavrhu = (t) => Array.from({ length: t.x.sezony }, (_, s) => ({ kluc: `${t.kluc}.${s + 1}`, cislo: s + 1, diely: U.diely.map(([nazov, dlzka, podiel], d) => { const v = s < 1 ? 1 : s > 1 ? 0 : podiel; return { ...stav(), kluc: `${t.kluc}.${s + 1}.${d + 1}`, cislo: d + 1, nazov, dlzka_s: minuty(dlzka), opis: POPISY[d], obrazok: true, pozrete: v === 1, rozpozerane: v > 0 && v < 1 ? v : null } }) }))
const serie = (t) => { if (!DIELY.has(t.kluc)) { const n = 1 + (+t.kluc.slice(1) % 5); DIELY.set(t.kluc, t.x ? serieNavrhu(t) : Array.from({ length: n }, (_, s) => ({ kluc: `${t.kluc}.${s + 1}`, cislo: s + 1, diely: Array.from({ length: 6 + s }, (_, d) => ({ kluc: `${t.kluc}.${s + 1}.${d + 1}`, cislo: d + 1, nazov: d === 3 ? null : `${A[(d * 3 + s) % 16]} ${B[(d * 5 + s) % 17]}`, dlzka_s: 2400 + d * 130, opis: d % 3 ? 'Vlak odchádza o hodinu skôr a nikto nevie prečo. V kupé ostal len kabát a lístok bez dátumu.' : null, obrazok: s === 0, ...stav(), pozrete: s === 0 && d < 2 })) }))) } return DIELY.get(t.kluc) }
const najdi = (k) => { const [z] = k.split('.'); const t = TITULY[z[0] === 'f' ? 'film' : 'serial'].find((x) => x.kluc === z); if (!k.includes('.')) return { t, ciele: [t] }; const s = serie(t).find((x) => k === x.kluc || k.startsWith(x.kluc + '.')); return { t, s, ciele: k === s.kluc ? s.diely : s.diely.filter((d) => d.kluc === k) } }
let front = [], ulohy = [], dalsie = 1, cakajuci = [], prve = { film: true, serial: true }
const zmena = () => { for (const f of cakajuci.splice(0)) f() }
const svg = (k, w, h) => { const o = Math.floor(nahoda([...k].reduce((a, c) => a * 31 + c.charCodeAt(0), 7) >>> 0) * 360); return 'data:image/svg+xml,' + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}"><rect width="${w}" height="${h}" fill="hsl(${o} 45% 38%)"/><circle cx="${w * 0.6}" cy="${h * 0.35}" r="${w * 0.2}" fill="hsl(${(o + 50) % 360} 70% 66%)"/><path d="M0 ${h * 0.75}L${w * 0.4} ${h * 0.5} ${w * 0.7} ${h * 0.72} ${w} ${h * 0.58}V${h}H0z" fill="hsl(${o} 50% 18%)"/></svg>`) }
const bezKat = ({ kat, x, p, ...t }) => t
const obrazok = (k, w, h) => { const { t } = najdi(k.replace('p', '')); return t.x ? 'data:image/svg+xml,' + encodeURIComponent(kresli(t.x.scena, t.x.paleta, k.includes('.') ? +k.split('.')[2] + 4 : 3).replace('<svg ', '<svg xmlns="http://www.w3.org/2000/svg" ')) : svg(k, w, h) }
const NAST = { priecinok: 'D:\\Filmy', predstih_min: 5, presah_min: 10, jazyky: 'slk, ces', len_moje_zvuk: true, len_moje_titulky: true, zvukovy_opis: false, vynechane: [], tempo: 0, kapitoly: true, nazvoslovie: 0, tmdb: false, histra: false, histra_stav: '', kinovna: { server: null, sparovana: false, kod: null, sprava: null, nacitava: false, filmov: 0, serialov: 0 }, kinovna_filmy: true, kinovna_serialy: true, odporucania: false, stlmit_pozrete: false, vymena: null }
const P = {
  stav: () => ({ teraz: Math.floor(Date.now() / 1000), pasmo_min: 60, ucet: true, server: 'skuska', prihlasit: false, overuje: false, stanice: true, v_rade: ulohy.length, navrh: front.length, verzia: 'skúšobný most', moje_stanice: '', stranky: 0, stranky_nejdu: false, stlmit_pozrete: false, vod: true, skuska: process.argv.includes('skuska') }),
  stanice: () => ({ kategorie: [...new Set(STANICE.map((s) => s.skupina))].map((m) => ({ id: m, meno: m })), stanice: STANICE.map((s, i) => ({ kluc: s.id, meno: s.nazov, cislo: i + 1, archiv: s.archiv ?? 0, kategoria: s.skupina, logo: false, oblubena: MOJE.includes(s.id), poradie: MOJE.includes(s.id) ? MOJE.indexOf(s.id) : null })) }),
  oblubena: ({ stanica }) => { if (MOJE.includes(stanica)) MOJE.splice(MOJE.indexOf(stanica), 1); else MOJE.push(stanica); zmena(); return null },
  program: ({ stanice, den }) => ({ dnes: 0, den, teraz: TERAZ, stanice: stanice.map((kluc, k) => ({ kluc, chyba: false, relacie: Array.from({ length: 12 }, (_, i) => { const od = TERAZ - 6 * 3600 + i * 5400 + k * 600 + den * 86400; return { od, do: od + 5400, nazov: `${A[(i * 3 + k) % 16]} ${B[(i * 5 + k) % 17]}`, podnazov: null, opis: 'Vymyslená relácia.', rok: 2020, druh: 'film', stav: od + 5400 < TERAZ ? 'stiahnut' : 'buduca', popis: null, podiel: null, kinovna: null, stiahnute: false, stiahnute_inde: false, pozrete: false, chcem: false, rozpozerane: null } }) })) }),
  loga: () => ({}), odporucania: () => ({ zostavy: [] }), nastavenia: () => NAST,
  stahovanie: () => ({ ulohy, navrh: front, cakajuce: [], nedostupne: [], priecinok: NAST.priecinok }),
  vod_kategorie: ({ druh }) => { const z = TITULY[druh]; return NAVRH ? { nacitava: false, vsetky: z.length, kategorie: U.KATEGORIE[druh].map(([meno, f], i) => ({ id: `k${i}`, meno, pocet: z.filter((t) => f(t.x)).length })), oblubene: 0, chcem: 0, rozpozerane: z.filter((t) => t.rozpozerane).length } : { nacitava: false, vsetky: z.length, kategorie: Array.from({ length: 24 }, (_, i) => ({ id: `k${i}`, meno: i === 5 ? 'Rodinné a detské filmy s dabingom na celý víkend' : `${ZANRE[i % 8]} ${['SK', 'CZ', '4K'][Math.floor(i / 8)]}`, pocet: i === 7 ? null : z.filter((t) => t.kat === `k${i}`).length })), oblubene: z.filter((t) => t.oblubene).length, chcem: z.filter((t) => t.chcem).length, rozpozerane: z.filter((t) => t.rozpozerane).length } },
  vod_zoznam: ({ druh, kategoria, moje, hladat, radenie, od, pocet }) => {
    if (prve[druh]) { prve[druh] = false; setTimeout(zmena, 900); return { nacitava: true, celkom: 0, polozky: [] } }
    const h = cisty(hladat ?? ''); if (h === 'chyba') throw new Error('Server zoznam neposlal. Skús to o chvíľu.')
    const z = TITULY[druh].filter((t) => (!kategoria || (NAVRH ? U.KATEGORIE[druh][+kategoria.slice(1)][1](t.x) : t.kat === kategoria)) && (!moje || t[moje]) && (!h || cisty(t.nazov).includes(h)))
    const naopak = radenie.endsWith('-'), r = radenie.replace('-', ''), cislo = (t) => t[r] === null ? 1e9 : naopak ? t[r] : -t[r]
    if (r === 'nazov') z.sort((a, b) => cisty(a.nazov).localeCompare(cisty(b.nazov), 'sk')); if (r === 'rok' || r === 'hodnotenie') z.sort((a, b) => cislo(a) - cislo(b)); else if (naopak) z.reverse()
    const pismena = []; if (r === 'nazov' && !od) z.forEach((t, i) => { const p = cisty(t.nazov)[0].toUpperCase(); if (!pismena.some((x) => x[0] === p)) pismena.push([p, i]) })
    return { nacitava: false, celkom: z.length, polozky: z.slice(od, od + pocet).map(bezKat), ...(r === 'nazov' && !od ? { pismena } : {}) } },
  plagaty: ({ kluce }) => Object.fromEntries(kluce.map((k) => [k, k.includes('.') ? obrazok(k, 320, 180) : obrazok(k, 200, 300)])),
  vod_detail: ({ kluc }) => { const { t } = najdi(kluc), i = +t.kluc.slice(1); if (t.p) return { nacitava: false, ...bezKat(t), povodny: t.p.original, opis: t.x.popis, dlzka_s: t.druh === 'film' ? minuty(t.x.dlzka) : null, krajina: t.p.krajina, rezia: t.p.rezia, herci: t.p.herci.map((h) => h[0]), pozadie: true, serie: t.druh === 'serial' ? serie(t) : [] }; return { nacitava: false, ...bezKat(t), povodny: i % 3 ? null : 'The Quiet Original', opis: i % 7 === 6 ? null : 'Strážca opusteného majáka zachytí volanie lode, ktorá sa podľa záznamov potopila pred štyridsiatimi rokmi. Každú noc je signál o míľu bližšie.', dlzka_s: t.druh === 'film' ? 5400 + (i % 50) * 60 : null, krajina: 'Slovensko, Česko', rezia: 'Jana Vymyslená', herci: ['Adam Nikto', 'Eva Lipová', 'Peter Brezový'], pozadie: i % 2 === 0, serie: t.druh === 'serial' ? serie(t) : [] } },
  vod_pozadie: ({ kluc }) => ({ nacitava: false, obrazok: obrazok(kluc + 'p', 1280, 720) }),
  vod_oznac: ({ kluc, co, ano }) => { for (const c of najdi(kluc).ciele) c[co] = ano; zmena(); return null },
  vod_stiahni: ({ kluc, ano }) => { const { t, s, ciele } = najdi(kluc); for (const c of ciele) { if (ano ? c.stav !== 'nic' || (ciele.length > 1 && c.stiahnute) : c.stav !== 'front') continue; c.stav = ano ? 'front' : 'nic'; front = front.filter((p) => p.kluc !== c.kluc); if (ano) front.push({ kluc: c.kluc, polozka: { nazov: s ? `${t.nazov}, ${s.cislo}. séria, ${c.cislo}. diel` : t.nazov, stanica: null, od: null, dlzka_s: c.dlzka_s ?? 6000 }, stav: 'hotovo', sprava: null, kinovna: t.kinovna, stopy: [{ id: 1, druh: 'zvuk', meno: 'čeština', podrobnosti: 'AC-3 5.1', zapisatelna: true, dovod: null, oznacena: true, vynechat: null }, { id: 2, druh: 'titulky', meno: 'slovenčina', podrobnosti: '', zapisatelna: true, dovod: null, oznacena: true, vynechat: null }] }) } zmena(); return null },
  navrh: ({ urob, kluc }) => { const z = front.filter((p) => !kluc || p.kluc === kluc); front = front.filter((p) => !z.includes(p)); for (const p of z) { const c = najdi(p.kluc).ciele[0]; c.stav = urob === 'odobrat' ? 'nic' : 'uloha'; if (urob !== 'odobrat') { c.popis = 'Čaká v poradí'; ulohy.push({ id: dalsie++, polozka: p.polozka, stav: 'caka', chyba: null, podiel: null, bajtov: 0, bajtov_s: 0, subor: null, trvanie_s: null, zvuk: null, titulky: null, stopy: p.stopy }) } } zmena(); return null },
}
const TYPY = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.woff2': 'font/woff2', '.png': 'image/png', '.webp': 'image/webp' }
createServer(async (q, o) => {
  const cesta = normalize(decodeURIComponent(new URL(q.url, 'http://x').pathname))
  if (q.method === 'POST') {
    let t = ''; for await (const c of q) t += c
    const daj = (v) => { o.setHeader('content-type', 'application/json'); o.end(JSON.stringify(v)) }
    if (cesta === '/udalost') { const c = setTimeout(() => daj([]), 20000); cakajuci.push(() => { clearTimeout(c); daj([{ oznam: null }]) }); return }
    try { const { prikaz, ...v } = JSON.parse(t); if (!P[prikaz]) throw new Error(`Skúšobný most nepozná príkaz ${prikaz}`); const r = P[prikaz](v); await new Promise((f) => setTimeout(f, prikaz.startsWith('vod_') || prikaz === 'plagaty' ? 60 : 0)); daj({ ok: r }) } catch (e) { daj({ chyba: e.message }) }
    return
  }
  try { const s = await readFile(join(KOREN, cesta === '/' ? 'program.html' : cesta)); o.setHeader('content-type', TYPY[extname(cesta)] ?? 'text/html'); o.end(s) } catch { o.statusCode = 404; o.end() }
}).listen(+(process.argv[2] ?? 8099), '127.0.0.1', () => console.log(`http://127.0.0.1:${process.argv[2] ?? 8099}/`))
