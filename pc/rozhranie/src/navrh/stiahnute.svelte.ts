import type { Hotova, PrehravacStrihu, PriebehStrihu } from '../komponenty/stiahnute/stiahnute'
import { tituly } from '../lib/udaje'
/* Vymyslené stiahnuté súbory a prehrávač editora v klikacom návrhu. */
const H = 3_600_000, M = 60_000
export const hotove = $state<{ z: (Hotova & { titul: string; celkom: number; relacia: [number, number] })[] }>({
  z: [
    { id: 'a', titul: 'majak', nazov: 'Posledný maják', pod: 'Orbis · včera 20:10', dlzka: '2 h 29 min', velkost: '3,4 GB', stav: 'nova', celkom: 2 * H + 29 * M, relacia: [15 * M, 2 * H + 9 * M] },
    { id: 'b', titul: 'linka', nazov: 'Severná linka (4)', pod: 'Orbis Dva · včera 21:35', dlzka: '1 h 33 min', velkost: '2,1 GB', stav: 'nova', celkom: H + 33 * M, relacia: [15 * M, H + 13 * M] },
    { id: 'c', titul: 'mesto', nazov: 'Mesto po polnoci', pod: 'Lipa TV · po 23:05', dlzka: '2 h 08 min', velkost: '2,9 GB', stav: 'orezana', celkom: 2 * H + 8 * M, relacia: [0, 2 * H + 8 * M] },
    { id: 'd', titul: 'lad', nazov: 'Kde spí ľad', pod: 'film z IPTV, 2026', dlzka: '1 h 31 min', velkost: '9,8 GB', stav: 'nova', celkom: H + 31 * M, relacia: [0, H + 31 * M] },
    { id: 'e', titul: 'kvet', nazov: 'Orchidárium (3)', pod: 'Orbis · ne 19:00', dlzka: '52 min', velkost: '1,3 GB', stav: 'orezana', celkom: 52 * M, relacia: [0, 52 * M] },
    { id: 'f', titul: 'dazd', nazov: 'Klub hudby', pod: 'Fatra 2 · pi 21:30', dlzka: '1 h 10 min', velkost: '1,9 GB', stav: 'chyba', celkom: H + 10 * M, relacia: [0, H + 10 * M] },
  ],
})
export const obrazTitulu = (id: string) => tituly.find((t) => t.id === id) ?? tituly[0]!

export function prehravac(celkom: number, zaciatok: number): PrehravacStrihu & { koniec: () => void } {
  let poloha = $state(zaciatok), hra = $state(false), zarazka = celkom
  const casovac = setInterval(() => { if (!hra) return; poloha = Math.min(zarazka, poloha + 100); if (poloha >= zarazka) hra = false }, 100)
  return {
    get poloha() { return poloha }, get hra() { return hra },
    posun(ms) { poloha = ms; zarazka = celkom }, krok(o) { hra = false; poloha = Math.max(0, Math.min(celkom - 40, poloha + o * 40)) }, prepni() { zarazka = celkom; hra = !hra },
    ukaz(od, po) { poloha = od; zarazka = po; hra = true }, koniec: () => clearInterval(casovac),
  }
}
export function rezanie() {
  const p = $state<PriebehStrihu>({ stav: 'vyber', podiel: 0 })
  return { p, spusti() { p.stav = 'reze'; p.podiel = 0; const c = setInterval(() => { p.podiel += 0.04; if (p.podiel >= 1) { clearInterval(c); p.stav = 'hotovo' } }, 90) } }
}
