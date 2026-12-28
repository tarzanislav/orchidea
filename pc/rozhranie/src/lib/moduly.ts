import type { MenoIkony } from '../komponenty/Ikona.svelte'

export type Modul = 'domov' | 'tv' | 'kinovna' | 'lyra' | 'tvorba' | 'stahovanie' | 'nastavenia'
export type Stranka =
  | 'domov' | 'ziva' | 'program' | 'vod' | 'prehlad' | 'filmy' | 'serialy' | 'rozpozerane' | 'chcem' | 'rozpravky' | 'fond'
  | 'hudba' | 'radia' | 'tvorba' | 'stahovanie' | 'nastavenia'
export interface Polozka { id: Stranka; text: string; ikona: MenoIkony }
export interface ModulDef { id: Modul; text: string; ikona: MenoIkony; menu: { nadpis: string; polozky: Polozka[] }[] }
const p = (id: Stranka, text: string, ikona: MenoIkony): Polozka => ({ id, text, ikona })

/** Jediné miesto, kde sú moduly opísané. Nový modul = jeden záznam; všetky rozloženia ponuky z neho vychádzajú. */
export const moduly: ModulDef[] = [
  { id: 'domov', text: 'Domov', ikona: 'domov', menu: [{ nadpis: '', polozky: [p('domov', 'Domov', 'domov')] }] },
  { id: 'tv', text: 'Televízia', ikona: 'ziva', menu: [{ nadpis: '', polozky: [p('ziva', 'Stanice', 'ziva'), p('program', 'TV program', 'program'), p('vod', 'Filmy z IPTV', 'film')] }] },
  { id: 'kinovna', text: 'Kinovna', ikona: 'film', menu: [
    { nadpis: '', polozky: [p('prehlad', 'Prehľad', 'mriezka'), p('filmy', 'Filmy', 'film'), p('serialy', 'Seriály', 'serial')] },
    { nadpis: 'Moje', polozky: [p('rozpozerane', 'Rozpozerané', 'archiv'), p('chcem', 'Chcem vidieť', 'zalozka')] },
    { nadpis: 'Zoznamy', polozky: [p('rozpravky', 'Rozprávky', 'hviezda'), p('fond', 'Zlatý fond', 'hviezda')] },
  ] },
  { id: 'lyra', text: 'LÝRA', ikona: 'hudba', menu: [{ nadpis: '', polozky: [p('hudba', 'Hudba', 'hudba'), p('radia', 'Rádiá', 'radio')] }] },
  { id: 'tvorba', text: 'Tvorba', ikona: 'paleta', menu: [{ nadpis: '', polozky: [p('tvorba', 'Tvorba', 'paleta')] }] },
]
export const spolocne: ModulDef[] = [
  { id: 'stahovanie', text: 'Sťahovanie', ikona: 'stiahnut', menu: [{ nadpis: '', polozky: [p('stahovanie', 'Sťahovanie', 'stiahnut')] }] },
  { id: 'nastavenia', text: 'Nastavenia', ikona: 'nastavenia', menu: [{ nadpis: '', polozky: [p('nastavenia', 'Nastavenia', 'nastavenia')] }] },
]
const vsetky = [...moduly, ...spolocne]
export const def = (m: Modul) => vsetky.find((x) => x.id === m)!
export const modulStranky = (s: Stranka) => vsetky.find((m) => m.menu.some((g) => g.polozky.some((x) => x.id === s)))!.id
/** Modul s jedinou stránkou vlastnú ponuku nepotrebuje. */
export const maPonuku = (m: Modul) => def(m).menu.flatMap((g) => g.polozky).length > 1
