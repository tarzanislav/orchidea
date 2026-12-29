import type { DruhTv } from './tv'
/* Čo v TV programe len vypĺňa čas medzi reláciami. Ukáže sa jedným tichým riadkom, nič sa neskrýva. */
const HRY = /žrebovan|losov[aá]n|tipujúc|sázejíc|\bkeno\b|\bloto\b|\blotto\b|eurojackpot|euromili|extra rent|šťastných 10|výsledky športky/i
const PREDAJ = /tele ?shop+ing|tele ?n[áa]kup|\btv ?shop/i
/** Krátke, ale ľudia ich hľadajú. */
const DOLEZITE = /počas|predpove[ďd]|předpověd|správy|zprávy|noviny|večerníč/i

export function jeDrobna(nazov: string, minut: number, druh: DruhTv | null): boolean {
  if (druh === 'film' || druh === 'serial') return false
  if (PREDAJ.test(nazov)) return true
  if (HRY.test(nazov)) return minut <= 20
  return minut <= 5 && !DOLEZITE.test(nazov) && (druh === null || druh === 'zabava')
}

/** Program stanice niekedy zopakuje názov aj ako názov časti: „Hra (52): Hra (pondelok)“ → „Hra (52)“, „Hra: Hra (2)“ → „Hra (2)“. */
export function bezOpakovania(nazov: string): string {
  const i = nazov.indexOf(': ')
  if (i < 0) return nazov
  const prvy = nazov.slice(0, i), druhy = nazov.slice(i + 2), zaklad = (t: string) => t.replace(/\s*\([^)]*\)$/, '').toLowerCase()
  if (!zaklad(prvy) || zaklad(prvy) !== zaklad(druhy)) return nazov
  return prvy.endsWith(')') || !druhy.endsWith(')') ? prvy : druhy
}
