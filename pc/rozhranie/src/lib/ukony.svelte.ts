import type { MenoIkony } from '../komponenty/Ikona.svelte'
/** Jedna ponuka úkonov pre celý program: pravé tlačidlo aj tri bodky otvoria to isté. */
export interface Ukon { ikona: MenoIkony; text: string; pod?: string; zle?: boolean; urob: () => void }
class Ponuka { otvorena = $state.raw<{ kluc: string; nazov: string; ukony: Ukon[]; x: number; y: number } | null>(null); otazka = $state.raw<{ nadpis: string; text: string; ano: string; urob: () => void } | null>(null) }
export const ponuka = new Ponuka()
export function otvorUkony(e: MouseEvent, kluc: string, nazov: string, ukony: Ukon[]) {
  e.preventDefault()
  e.stopPropagation()
  const r = (e.currentTarget as HTMLElement).getBoundingClientRect(), mys = e.type === 'contextmenu' && (e.clientX || e.clientY)
  ponuka.otvorena = ponuka.otvorena?.kluc === kluc && !mys ? null : { kluc, nazov, ukony, x: mys ? e.clientX : r.left, y: mys ? e.clientY : r.bottom + 4 }
}
