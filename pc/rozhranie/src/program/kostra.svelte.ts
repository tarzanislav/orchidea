import type { ComponentProps } from 'svelte'
import type Bok from '../komponenty/Bok.svelte'
import { stavStahovania, type Karta, type Kategoria } from '../komponenty/kostra'
import type { DruhVod } from './most'
import { MOJ, S_ARCHIVOM, VSETKY, vyber } from './stanice.svelte'
import { casti, app, castStranky, chod, otvorCast, type Stranka } from './stav.svelte'
import { hladanie } from './hladanie.svelte'
import { kn } from './kn.svelte'
import { hladanieKn } from './knStrany.svelte'
import { cesta, ly } from './ly.svelte'
import { hladanieLy, radia } from './lyStrany.svelte'
import { mojeTituly, pocetVod, vod, vyberKategoriu } from './vod.svelte'
/* Skutočné údaje pre spoločnú kostru okna (src/komponenty/Kostra.svelte). */
export const karty = (): Karta[] => casti().map((c) => ({ id: c.id, text: c.text, ikona: c.ikona, je: castStranky(app.stranka) === c, otvor: () => otvorCast(c) }))
export const vrade = () => (app.stav?.v_rade ?? 0) + (app.stav?.navrh ?? 0)
const druhStranky = (s: Stranka): DruhVod | null => (s === 'filmy' ? 'film' : s === 'serialy' ? 'serial' : null)

function kategorie(druh: DruhVod | null): Kategoria[] {
  if (druh) {
    const k = vod[druh], je = (id: string | null, m: string | null = null) => k.kategoria === id && k.moje === m
    return [
      { id: '~vsetky', text: 'Všetky', pocet: k.kategorie?.vsetky ?? null, je: je(null), vyber: () => vyberKategoriu(druh, {}) },
      ...mojeTituly(druh).map(([id, text, pocet]) => ({ id: `~${id}`, text, pocet, je: je(null, id), vyber: () => vyberKategoriu(druh, { moje: id }) })),
      ...(k.kategorie?.kategorie ?? []).map((x) => ({ id: x.id, text: x.meno, pocet: x.pocet, je: je(x.id), vyber: () => vyberKategoriu(druh, { kategoria: x.id }) })),
    ]
  }
  if ((app.stranka !== 'program' && app.stranka !== 'ziva') || !app.stanice.length) return []
  const p = (id: string, text: string, pocet: number): Kategoria => ({ id, text, pocet, je: vyber.skupina === id, vyber: () => vyber.vyber(id) })
  return [
    ...(vyber.bez ? [] : [{ ...p(MOJ, 'Môj program', vyber.moje.length), uprav: { text: 'Zostaviť Môj program', urob: () => chod('mojprogram') } }]), p(VSETKY, 'Všetky', app.stanice.length),
    ...(vyber.bez ? [] : [p(S_ARCHIVOM, 'S archívom', app.stanice.filter((s) => s.archiv > 0).length)]),
    ...vyber.kategorie.map((k) => ({ ...p(k.id, k.meno, k.pocet), pripnuta: vyber.pripnute.includes(k.id), pripni: () => vyber.pripni(k.id) })),
  ]
}

export function bok(): ComponentProps<typeof Bok> | undefined {
  const c = castStranky(app.stranka)
  if (!c) return undefined
  const kinovna = c.id === 'kinovna'
  /* Kým Kinovna nie je pripojená, nie je ani čo vyberať. */
  if (kinovna && (!kn.je || kn.prave)) return undefined
  const druh = druhStranky(app.stranka), ulohy = app.stahovanie?.ulohy ?? [], bezia = ulohy.filter((u) => u.stav === 'bezi')
  const pocet = (s: Stranka) => { const d = druhStranky(s); return d ? pocetVod(d) : s === 'ziva' ? app.stanice.length : s === 'pozriet' ? app.stav?.zhliadnutie : s === 'knfilmy' ? kn.stav?.filmov : s === 'knserialy' ? kn.stav?.serialov : s === 'lyalbumy' ? ly.kniznica?.albumov || null : s === 'lyinterpreti' ? ly.kniznica?.interpretov || null : s === 'lyskladby' ? ly.kniznica?.skladieb || null : s === 'lyradia' ? radia.u?.radia.length : null }
  /* Bez IPTV nie sú filmy, Môj program ani čo prehrávať. */
  const ma = (s: Stranka) => (druhStranky(s) ? !!app.stav?.vod : s === 'oblubene' || s === 'historia' ? !!app.stav?.ucet : true)
  const stranky = c.stranky.filter(([id]) => ma(id))
  return {
    popis: `Ponuka ${c.text}`,
    hladanie: c.id === 'lyra' ? { popis: 'Hľadať v LÝRE', text: app.hladane.lyra, zmen: hladanieLy.zmen, potvrd: hladanieLy.potvrd } : kinovna ? { popis: 'Hľadať v Kinovni', text: app.hladane.kinovna, zmen: hladanieKn.zmen, potvrd: hladanieKn.potvrd } : { popis: app.stav?.vod ? 'Hľadať v televízii' : 'Hľadať stanicu', text: app.hladane.tv, zmen: hladanie.zmen, potvrd: hladanie.potvrd },
    casti: [...new Set(stranky.map((s) => s[3]))].map((nadpis) => ({ nadpis, polozky: stranky.filter((s) => s[3] === nadpis).map(([id, text, ikona]) => ({ id, text, ikona, pocet: pocet(id), je: app.stranka === id || (id === 'program' && app.stranka === 'mojprogram'), otvor: () => { if (c.id === 'lyra') cesta.zabudni(); chod(id) } })) })),
    kategorie: kategorie(druh),
    stav: stavStahovania({ bezi: bezia.length, mbs: bezia.reduce((a, u) => a + u.bajtov_s, 0) / 1e6, podiel: bezia.length ? bezia.reduce((a, u) => a + (u.podiel ?? 0), 0) / bezia.length : 0, caka: ulohy.filter((u) => u.stav === 'caka' || u.stav === 'pozastavena').length, front: app.stahovanie?.navrh.length }),
    stahovanie: () => chod('stahovanie'),
  }
}
