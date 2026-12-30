import type { Nalez, OtvorNalez } from '../komponenty/pocitac/pocitac'
import { app, oznam } from '../lib/stav.svelte'
/* Ukážkové nálezy s vetami, aké posiela motor (pc/prehravanie/src/kontrola.rs). */
export const NALEZY: Nalez[] = [
  { id: 'grafika-ovladac', nadpis: 'Chýba ovládač grafickej karty', veta: 'Grafická karta nemá vlastný ovládač, obraz preto počíta procesor a film sa môže trhať. Windows ho zvyčajne nájde sám, stačí vyhľadať aktualizácie.', upozornit: true, tlacidlo: 'Otvoriť Windows Update', inak: 'Ovládač od výrobcu karty' },
  { id: 'obrazovka', nadpis: 'Obrazovka je nastavená pomalšie, než vie', veta: 'Obrazovka sa obnovuje 30-krát za sekundu, hoci vie 60. Televízne vysielanie sa preto trhá. Zmeníš to v rozšírenom nastavení obrazovky, položka obnovovacia frekvencia.', upozornit: true, tlacidlo: 'Otvoriť nastavenie obrazovky', inak: null },
  { id: 'setric', nadpis: 'Šetrič batérie', veta: 'Je zapnutý šetrič batérie a počítač je pomalší. Ak sa film trhá, pripoj nabíjačku.', upozornit: false, tlacidlo: 'Otvoriť nastavenie batérie', inak: null },
]
/** Naraz sa ukáže len jedna vec. */
export const upozornenieNavrhu = () => app.kontrola.nalezy.find((n) => n.upozornit && !app.kontrola.zavrete.includes(n.id))
export const zavriNalez = () => { const n = upozornenieNavrhu(); if (n) app.kontrola.zavrete.push(n.id) }
export const otvorNalezNavrhu: OtvorNalez = (n, inak) => oznam(inak ? 'V programe sa otvorí stránka výrobcu karty' : `V programe: ${n.tlacidlo}`)
export function kontrolaZnova() { app.kontrola.bezi = true; setTimeout(() => (app.kontrola.bezi = false), 1400) }
