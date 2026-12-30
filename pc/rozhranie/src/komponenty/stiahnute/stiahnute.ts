import type { Snippet } from 'svelte'
/* Sťahovanie: čo čaká, čo je hotové a orezanie hotového. Návrh sem dá vymyslené údaje, program skutočné. */
export interface Hotova {
  id: string; nazov: string; /** stanica a kedy sa vysielala, pri filme z IPTV rok */ pod: string; dlzka: string; velkost: string
  /** `orezana` = začiatok a koniec už človek vybral; `potvrdit` = nový súbor čaká na potvrdenie; `chyba` = súbor nie je na mieste */ stav: 'nova' | 'orezana' | 'reze' | 'potvrdit' | 'chyba'
  /** čo sa pri sťahovaní nepodarilo */ pozor?: string | null
}
/** Položka frontu s tým, čo o nej vie TMDB. Bez TMDB sú polia prázdne a karta je len s názvom. */
export interface Cakajuca {
  id: string; nazov: string; pod: string; obraz?: Snippet; udaje: string; hodnotenie?: string; popis?: string; vKinovni?: string
  zvuk: StopaSuboru[]; titulky: StopaSuboru[]
  /** namiesto výberu zvuku a titulkov: zisťujú sa, alebo prečo ich niet */ sprava?: { text: string; bezi?: boolean; znova?: () => void }
}
export interface StopaSuboru { id: number; meno: string; oznacena: boolean; /** vysvetlenie v bubline */ popis?: string; /** do súboru sa zapísať nedá */ neda?: boolean; vzdy?: { text: string; tlacidlo: string; urob: () => void } }
/** Prehrávač v editore. Časy sú v ms od začiatku súboru. */
export interface PrehravacStrihu { poloha: number; hra: boolean; posun: (ms: number) => void; /** o toľko snímok */ krok: (o: number) => void; prepni: () => void; /** prehrá úsek a zastaví sa */ ukaz: (od: number, po: number) => void }
export interface PriebehStrihu { stav: 'vyber' | 'reze' | 'hotovo'; podiel: number }

/** Najkratšie, čo po orezaní ostane. */
export const NAJMENEJ = 1000
/** Začiatok na mieste, ktoré vidno. Keď je až za doterajším koncom, koniec ustúpi na najbližšiu značku za ním, inak na koniec súboru. */
export function zaciatokTu(ms: number, po: number, celkom: number, znacky: number[]): [number, number] {
  const od = Math.max(0, Math.min(ms, celkom - NAJMENEJ))
  return [od, po >= od + NAJMENEJ ? po : Math.min(celkom, ...znacky.filter((z) => z >= od + NAJMENEJ))]
}
/** Koniec na mieste, ktoré vidno. Keď je pred doterajším začiatkom, ustúpi začiatok. */
export function koniecTu(ms: number, od: number, celkom: number, znacky: number[]): [number, number] {
  const po = Math.min(celkom, Math.max(ms, NAJMENEJ))
  return [od <= po - NAJMENEJ ? od : Math.max(0, ...znacky.filter((z) => z <= po - NAJMENEJ)), po]
}
/** 1:04:09, s desatinami 1:04:09,4 */
export function cas(ms: number, desatiny = false): string {
  const s = Math.max(0, ms) / 1000, h = Math.floor(s / 3600), m = Math.floor(s / 60) % 60, d = (x: number) => String(x).padStart(2, '0')
  return `${h}:${d(m)}:${d(Math.floor(s) % 60)}${desatiny ? `,${Math.floor(s * 10) % 10}` : ''}`
}
