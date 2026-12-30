import type { StanicaTv } from '../komponenty/program/tv'
import { ukazVybranu } from '../komponenty/program/ZivaTv.svelte'
import { hrajStanicu } from './hra.svelte'
import { MOJ, VSETKY, vyber } from './stanice.svelte'
import { chod } from './stav.svelte'
import { ziva } from './zivaUdaje.svelte'
/** Stanica hrá hneď; po zmenšení je v Živej TV vybraná. Bez IPTV sa v nej len ukáže, čo práve beží. */
export function otvorStanicu(s: StanicaTv) {
  vyber.vyber(vyber.moje.some((x) => x.kluc === s.id) ? MOJ : VSETKY)
  ukazVybranu()
  if (vyber.bez) { ziva.vyber(s.id); chod('ziva') } else hrajStanicu(s)
}
