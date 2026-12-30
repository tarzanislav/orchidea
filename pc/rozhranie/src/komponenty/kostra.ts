import type { MenoIkony } from './Ikona.svelte'
import { tok } from '../lib/slovnik'
/* Kostra okna je jedna pre skutočný program aj klikací návrh. Tieto prvky nevedia, odkiaľ údaje sú: program im dáva
   skutočné (src/program), návrh vymyslené (src/navrh). Vzhľad sa preto mení len tu a rozísť sa nemôže. */
export interface Karta { id: string; text: string; ikona: MenoIkony; je: boolean; otvor: () => void }
export interface PolozkaPonuky extends Karta { pocet?: number | null; /** tri bodky a pravé tlačidlo */ moznosti?: (e: MouseEvent) => void; otvorene?: boolean }
export interface CastPonuky { nadpis: string; polozky: PolozkaPonuky[] }
export interface Kategoria { id: string; text: string; pocet?: number | null; je: boolean; vyber: () => void; popis?: string; uprav?: { text: string; urob: () => void }; pripnuta?: boolean; pripni?: () => void }
export interface Hladanie { popis: string; text: string; zmen: (t: string) => void; potvrd?: () => void }
export interface StavStahovania { podiel: number; stoji: boolean; hore: string; dole: string }
/** Čo vie okno Windows. Bez neho (prehliadač, návrh) sú tlačidlá okna len nakreslené. */
export interface Okno { tahaj: () => void; mensie: () => void; cele: () => void; zavri: () => void; jeCele: boolean }
/** Horný okraj: okno sa zaň chytí a presúva, dvojklik ho zväčší. Tlačidlá na ňom ostávajú tlačidlami. */
export function chytOkno(okno: Okno | undefined, e: MouseEvent) {
  if (!okno || e.button || (e.target as HTMLElement).closest('button, input, a')) return
  if (e.detail === 2) okno.cele(); else okno.tahaj()
}

const suborov = (n: number) => (n === 1 ? 'Sťahuje sa 1 súbor' : n < 5 ? `Sťahujú sa ${n} súbory` : `Sťahuje sa ${n} súborov`)
/** Kvet dole v ponuke. `front` sú položky v Na stiahnutie, ktoré čakajú na potvrdenie. */
export function stavStahovania(z: { bezi: number; mbs: number; podiel: number; caka: number; front?: number }): StavStahovania {
  if (z.bezi) return { podiel: z.podiel, stoji: false, hore: tok(z.mbs), dole: suborov(z.bezi) }
  if (z.caka) return { podiel: z.podiel, stoji: true, hore: 'Pozastavené', dole: `${z.caka} v poradí` }
  if (z.front) return { podiel: 0, stoji: true, hore: 'Na stiahnutie', dole: `${z.front} čaká na potvrdenie` }
  return { podiel: 1, stoji: false, hore: 'Stiahnuté', dole: 'Nič nečaká' }
}
