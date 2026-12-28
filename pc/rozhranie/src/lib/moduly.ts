import type { MenoIkony } from '../komponenty/Ikona.svelte'

export type Modul = 'domov' | 'tv' | 'kinovna' | 'lyra' | 'tvorba' | 'stahovanie' | 'nastavenia'
export type Stranka =
  | 'domov' | 'ziva' | 'program' | 'tvfilmy' | 'tvserialy' | 'tvoblubene' | 'tvhistoria' | 'tvpozriet' | 'mojprogram' | 'tvhladat' | 'knhladat' | 'ucet'
  | 'prehlad' | 'filmy' | 'serialy' | 'nahodny' | 'rozpozerane' | 'oblubene' | 'chcem' | 'zoznamy' | 'silvester' | 'rozpravky' | 'fond'
  | 'hudba' | 'radia' | 'tvorba' | 'stahovanie' | 'nastavenia'
export interface Polozka { id: Stranka; text: string; ikona: MenoIkony }
export interface ModulDef { id: Modul; text: string; ikona: MenoIkony; menu: { nadpis: string; polozky: Polozka[] }[] }
const p = (id: Stranka, text: string, ikona: MenoIkony): Polozka => ({ id, text, ikona })

/** Jediné miesto, kde sú moduly opísané. Nový modul = jeden záznam; všetky rozloženia ponuky z neho vychádzajú. */
export const moduly: ModulDef[] = [
  { id: 'domov', text: 'Domov', ikona: 'domov', menu: [{ nadpis: '', polozky: [p('domov', 'Domov', 'domov')] }] },
  { id: 'tv', text: 'Televízia', ikona: 'ziva', menu: [
    { nadpis: '', polozky: [p('ziva', 'Živá TV', 'ziva'), p('program', 'TV program', 'program'), p('tvfilmy', 'Filmy', 'film'), p('tvserialy', 'Seriály', 'serial')] },
    { nadpis: 'Moje', polozky: [p('tvoblubene', 'Obľúbené', 'hviezda'), p('tvpozriet', 'Na zhliadnutie', 'oko'), p('tvhistoria', 'História', 'archiv')] },
  ] },
  { id: 'kinovna', text: 'Kinovna', ikona: 'film', menu: [
    { nadpis: '', polozky: [p('prehlad', 'Prehľad', 'mriezka'), p('filmy', 'Filmy', 'film'), p('serialy', 'Seriály', 'serial'), p('nahodny', 'Náhodný výber', 'kocka')] },
    { nadpis: 'Moje', polozky: [p('rozpozerane', 'Rozpozerané', 'archiv'), p('oblubene', 'Obľúbené', 'hviezda'), p('chcem', 'Chcem vidieť', 'zalozka'), p('zoznamy', 'Moje zoznamy', 'zoznam')] },
    { nadpis: 'Zoznamy', polozky: [p('silvester', 'Silvester', 'iskra'), p('fond', 'Zlatý fond CZ/SK', 'pohar'), p('rozpravky', 'Rozprávky', 'kniha')] },
  ] },
  { id: 'lyra', text: 'LÝRA', ikona: 'hudba', menu: [{ nadpis: '', polozky: [p('hudba', 'Hudba', 'hudba'), p('radia', 'Rádiá', 'radio')] }] },
  { id: 'tvorba', text: 'Tvorba', ikona: 'paleta', menu: [{ nadpis: '', polozky: [p('tvorba', 'Tvorba', 'paleta')] }] },
]
export const spolocne: ModulDef[] = [
  { id: 'stahovanie', text: 'Sťahovanie', ikona: 'stiahnut', menu: [{ nadpis: '', polozky: [p('stahovanie', 'Sťahovanie', 'stiahnut')] }] },
  { id: 'nastavenia', text: 'Nastavenia', ikona: 'nastavenia', menu: [{ nadpis: '', polozky: [p('nastavenia', 'Nastavenia', 'nastavenia')] }] },
]
const vsetky = [...moduly, ...spolocne]
/** Stránky, ktoré v ponuke nie sú, ale do modulu patria. */
const MIMO: Partial<Record<Stranka, Modul>> = { ucet: 'tv', mojprogram: 'tv', tvhladat: 'tv', knhladat: 'kinovna' }
export const def = (m: Modul) => vsetky.find((x) => x.id === m)!
export const modulStranky = (s: Stranka) => MIMO[s] ?? vsetky.find((m) => m.menu.some((g) => g.polozky.some((x) => x.id === s)))!.id
/** Modul s jedinou stránkou vlastnú ponuku nepotrebuje. */
export const maPonuku = (m: Modul) => def(m).menu.flatMap((g) => g.polozky).length > 1
