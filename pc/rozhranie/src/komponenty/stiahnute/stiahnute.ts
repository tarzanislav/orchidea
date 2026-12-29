import type { Snippet } from 'svelte'
/* Sťahovanie: čo čaká, čo je hotové a orezanie hotového. Návrh sem dá vymyslené údaje, program skutočné. */
export interface Hotova {
  id: string; nazov: string; /** stanica a kedy sa vysielala, pri filme z IPTV rok */ pod: string; dlzka: string; velkost: string
  /** `orezana` = začiatok a koniec už človek vybral; `chyba` = súbor nie je na mieste */ stav: 'nova' | 'orezana' | 'chyba'
}
/** Položka frontu s tým, čo o nej vie TMDB. Bez TMDB sú polia prázdne a karta je len s názvom. */
export interface Cakajuca {
  id: string; nazov: string; pod: string; obraz?: Snippet; udaje: string; hodnotenie?: string; popis?: string; vKinovni?: string
  zvuk: { id: number; meno: string; oznacena: boolean }[]; titulky: { id: number; meno: string; oznacena: boolean }[]
}
/** Prehrávač v editore. Časy sú v ms od začiatku súboru. */
export interface PrehravacStrihu { poloha: number; hra: boolean; posun: (ms: number) => void; prepni: () => void; /** prehrá úsek a zastaví sa */ ukaz: (od: number, po: number) => void }
export interface PriebehStrihu { stav: 'vyber' | 'reze' | 'hotovo'; podiel: number }

/** 1:04:09, s desatinami 1:04:09,4 */
export function cas(ms: number, desatiny = false): string {
  const s = Math.max(0, ms) / 1000, h = Math.floor(s / 3600), m = Math.floor(s / 60) % 60, d = (x: number) => String(x).padStart(2, '0')
  return `${h}:${d(m)}:${d(Math.floor(s) % 60)}${desatiny ? `,${Math.floor(s * 10) % 10}` : ''}`
}
