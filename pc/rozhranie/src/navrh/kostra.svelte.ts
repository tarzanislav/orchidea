import type { ComponentProps } from 'svelte'
import type Bok from '../komponenty/Bok.svelte'
import { stavStahovania, type Karta, type Kategoria } from '../komponenty/kostra'
import { def, moduly, spolocne, type Stranka } from '../lib/moduly'
import { otvorPonuku, ponuka } from '../lib/ponuka.svelte'
import { app, chod, hladaj, modul, platneZoznamy, prepni, rad, rychlost, titulyTematickeho, type Volba } from '../lib/stav.svelte'
import { KATEGORIE, POVODNE, albumy, interpreti, radia, skladby, stanice, tituly, vZdroji } from '../lib/udaje'
/* Vymyslené údaje klikacieho návrhu pre spoločnú kostru okna. Skutočný program má vlastné v src/program/kostra.svelte.ts. */
export function kartyNavrhu(spodok = false): Karta[] {
  const zapnute = moduly.filter((m) => m.id === 'domov' || app.ano[m.id as 'tv'])
  return (spodok ? [...zapnute.filter((m) => m.id !== 'tvorba'), spolocne[0]!] : zapnute).map((m) => ({ id: m.id, text: m.text, ikona: m.ikona, je: modul() === m.id, otvor: () => prepni(m.id, m.menu[0]!.polozky[0]!.id) }))
}
export const vrade = () => rad.ulohy.filter((u) => u.stav !== 'hotove').length
/** Koľko čoho je – priamo pri položke ponuky. */
const pocty = (): Partial<Record<Stranka, number>> => {
  const n = (druh: string, zdroj: 'IPTV' | 'Kinovna') => tituly.filter((t) => t.druh === druh && vZdroji(t, zdroj)).length
  return { ziva: stanice.length, tvfilmy: n('film', 'IPTV'), tvserialy: n('serial', 'IPTV'), tvpozriet: app.pozriet.length, filmy: n('film', 'Kinovna'), serialy: n('serial', 'Kinovna'),
    ...(app.ucty.hudba ? { hudba: albumy.length, interpreti: interpreti.length, skladby: skladby.length } : {}), radia: radia.length + app.vlastneRadia.length }
}
function kategorie(): Kategoria[] {
  const druh = app.stranka === 'tvfilmy' ? 'film' : app.stranka === 'tvserialy' ? 'serial' : null
  if (!druh && app.stranka !== 'ziva' && app.stranka !== 'program') return []
  const pevna = (m: string) => m === 'Všetky' || m === 'Môj program'
  let z: [string, number][]
  if (druh) {
    const t = tituly.filter((x) => x.druh === druh && vZdroji(x, 'IPTV'))
    z = [['Všetky', t.length], ...KATEGORIE[druh].map(([n, p]) => [n, t.filter(p).length] as [string, number])]
  } else {
    const mena = [...new Set(stanice.map((s) => s.skupina))].sort((a, b) => +app.pripnute.includes(b) - +app.pripnute.includes(a))
    z = [['Môj program', app.mojProgram.length], ['Všetky', stanice.length], ...mena.map((m) => [m, stanice.filter((s) => s.skupina === m).length] as [string, number])]
  }
  const vybrana = druh ? app.kategoria[druh] : app.stranka === 'program' ? app.skupinaProgramu : app.skupina
  return z.filter(([m, n]) => n || pevna(m)).map(([m, n]) => ({
    id: m, text: m, pocet: n, je: vybrana === m, popis: POVODNE[m],
    vyber: () => { if (druh) app.kategoria[druh] = m; else if (app.stranka === 'program') app.skupinaProgramu = m; else app.skupina = m },
    ...(m === 'Môj program' ? { uprav: { text: 'Zostaviť Môj program', urob: () => chod('mojprogram') } } : {}),
    ...(!druh && !pevna(m) ? { pripnuta: app.pripnute.includes(m), pripni: () => (app.pripnute = app.pripnute.includes(m) ? app.pripnute.filter((x) => x !== m) : [...app.pripnute, m]) } : {}),
  }))
}
export function bokNavrhu(): ComponentProps<typeof Bok> {
  const m = modul(), hladaSa = m === 'tv' ? 'Hľadať v televízii' : m === 'kinovna' ? 'Hľadať v Kinovni' : m === 'lyra' ? 'Hľadať v LÝRE' : ''
  const n = pocty(), tematicke = m === 'kinovna' ? platneZoznamy() : []
  const bezi = rad.bezi ? rad.ulohy.filter((u) => u.stav === 'stahuje') : []
  return {
    popis: `Ponuka ${def(m).text}`,
    hladanie: hladaSa ? { popis: hladaSa, text: app.hladane, zmen: hladaj } : undefined,
    casti: [
      ...def(m).menu.map((c) => ({ nadpis: c.nadpis, polozky: c.polozky.filter((x) => app.ano[x.id as Volba] !== false).map((x) => ({ ...x, pocet: n[x.id], je: app.stranka === x.id, otvor: () => chod(x.id) })) })),
      ...(tematicke.length ? [{ nadpis: 'Tematické zoznamy', polozky: tematicke.map((z) => ({ id: z.id, text: z.nazov, ikona: z.ikona ?? ('iskra' as const), pocet: titulyTematickeho(z).length, je: app.stranka === 'tematicky' && app.tematicky === z.id, otvor: () => chod('tematicky', { tematicky: z.id }), moznosti: (e: MouseEvent) => otvorPonuku(e, z), otvorene: ponuka.otvorena?.kluc === z.id })) }] : []),
    ],
    kategorie: kategorie(),
    stav: stavStahovania({ bezi: bezi.length, mbs: rychlost(), podiel: bezi.length ? bezi.reduce((a, u) => a + u.p * u.gb, 0) / bezi.reduce((a, u) => a + u.gb, 0) : 0, caka: vrade() }),
    stahovanie: () => chod('stahovanie'),
  }
}
