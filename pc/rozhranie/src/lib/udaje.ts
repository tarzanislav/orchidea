/* Vymyslené údaje pre návrh a skúšky – žiadne skutočné filmy, stanice ani poskytovatelia. */
import type { Paleta, Scena } from './scena'

export interface Titul {
  id: string; nazov: string; druh: 'film' | 'serial'; rok: number; dlzka: string; zaner: string[]; hodnotenie: number
  popis: string; scena: Scena; paleta: Paleta; kvalita: string; zvuk: string[]; titulky: string[]; zdroj: 'Kinovna' | 'IPTV'
  priebeh?: number; zostava?: string; diel?: string; nove?: boolean; videl?: boolean; chcem?: boolean; sezony?: number
  /** Ten istý titul aj v druhom zdroji – v zoznamoch je len raz. */
  aj?: { zdroj: 'Kinovna' | 'IPTV'; kvalita: string; zvuk: string }; zoznam?: 'rozpravky' | 'fond'
}
const P: Record<string, Paleta> = {
  noc: ['#0b1733', '#2a4a78', '#ffe2a3', '#1d3a5f', '#142b4b', '#081325'],
  zora: ['#33285f', '#f08a6c', '#ffd9a0', '#a35a78', '#5c3866', '#241a3c'],
  mesto: ['#1b1440', '#a83f7c', '#ffc46b', '#4e2a6b', '#2b1c50', '#140d2c'],
  les: ['#0f3a36', '#9fc6a0', '#f3f2c4', '#3f7a68', '#1f5148', '#0a2422'],
  den: ['#5fa8cf', '#f3e6cf', '#fff6df', '#8fb6b8', '#4d7f7c', '#1f4548'],
  hviezdy: ['#090b1e', '#251a4c', '#f6c0d8', '#d77aa6', '#8a4f9e', '#2c1b54'],
  zlato: ['#e8733a', '#ffd884', '#fff3c9', '#b9643b', '#c98a34', '#4a2a1c'],
  lad: ['#a9d6e8', '#e8f6fa', '#bfe6f2', '#5aa3c0', '#2b7a9c', '#0f3f5a'],
  piesok: ['#c0463b', '#f6b067', '#ffe3ae', '#d98046', '#b9582f', '#4c1f1c'],
  hmla: ['#6f8296', '#dbe0e2', '#fff4e2', '#93a3b0', '#53677b', '#2c3c4e'],
  orchidea: ['#0d2138', '#1f4d78', '#ffcf7d', '#d9d6ea', '#f1ecf6', '#c42a74'],
  dazd: ['#122033', '#3b5e74', '#ffd59a', '#4a6b7f', '#1b3044', '#0b1520'],
  ruza: ['#3a1038', '#d8537f', '#ffd3c4', '#8f2f62', '#5d1c4d', '#260a26'],
  more: ['#0c3b52', '#58b3b0', '#fdf0c0', '#2a7f8d', '#15586b', '#082c3c'],
}
const t = (id: string, nazov: string, druh: Titul['druh'], rok: number, dlzka: string, zaner: string[], hodnotenie: number, scena: Scena, paleta: keyof typeof P, popis: string, x: Partial<Titul> = {}): Titul => ({
  id, nazov, druh, rok, dlzka, zaner, hodnotenie, scena, paleta: P[paleta]!, popis, kvalita: '1080p', zvuk: ['slovenský 5.1', 'pôvodný 5.1'], titulky: ['slovenské', 'české'], zdroj: 'Kinovna', ...x,
})
export const tituly: Titul[] = [
  t('majak', 'Posledný maják', 'film', 2026, '1 h 54 min', ['Dráma', 'Záhada'], 8.1, 'majak', 'noc', 'Strážca opusteného majáka zachytí volanie lode, ktorá sa podľa záznamov potopila pred štyridsiatimi rokmi. Každú noc je signál o míľu bližšie.', { kvalita: '4K HDR10', zvuk: ['slovenský 5.1', 'český 5.1', 'pôvodný 7.1'], priebeh: 0.62, zostava: '43 min', aj: { zdroj: 'IPTV', kvalita: '1080p', zvuk: 'slovenský 2.0' } }),
  t('linka', 'Severná linka', 'serial', 2025, '3 sezóny', ['Krimi', 'Dráma'], 8.6, 'vlak', 'zora', 'Nočný expres vozí cez hory poštu, turistov a jedno nevyriešené zmiznutie. Rušňovodička Ema Hronská prestane veriť cestovnému poriadku.', { priebeh: 0.31, zostava: '35 min', diel: '2. séria, 4. diel', sezony: 3 }),
  t('mesto', 'Mesto po polnoci', 'film', 2024, '2 h 08 min', ['Triler'], 7.4, 'mesto', 'mesto', 'Taxikár má jednu noc na to, aby našiel majiteľa kufríka, ktorý mu ostal na zadnom sedadle.', { kvalita: '4K Dolby Vision', nove: true, aj: { zdroj: 'IPTV', kvalita: '1080p', zvuk: 'český 2.0' } }),
  t('orchidarium', 'Orchidárium', 'serial', 2026, '1 sezóna', ['Dokument', 'Príroda'], 8.9, 'kvet', 'orchidea', 'Šesť dielov o rastline, ktorá sa naučila klamať hmyz, čas aj ľudí.', { kvalita: '4K HDR10', nove: true, sezony: 1, chcem: true }),
  t('orbita', 'Hlas z orbity', 'film', 2025, '1 h 47 min', ['Sci-fi'], 7.8, 'orbita', 'hviezdy', 'Posádka stanice počuje v rádiu vlastné rozhovory – o tri dni skôr, ako sa odohrajú.', { kvalita: '4K HDR10', priebeh: 0.12, zostava: '1 h 34 min' }),
  t('pole', 'Dom na konci poľa', 'film', 2023, '1 h 39 min', ['Rodinný', 'Dráma'], 7.9, 'pole', 'zlato', 'Dvaja súrodenci zdedia dom, v ktorom sa každé ráno objaví nová izba.', { videl: true, zoznam: 'rozpravky' }),
  t('tichy', 'Tichý les', 'serial', 2024, '2 sezóny', ['Mysteriózny'], 8.2, 'les', 'les', 'Lesníčka mapuje stromy, ktoré na žiadnej mape nie sú.', { sezony: 2, zdroj: 'IPTV' }),
  t('lad', 'Kde spí ľad', 'film', 2026, '1 h 28 min', ['Dokument'], 8.3, 'lad', 'lad', 'Rok s výskumníkmi, ktorí počúvajú, ako sa láme ľadovec.', { kvalita: '4K HDR10', nove: true }),
  t('duny', 'Soľná cesta', 'film', 2022, '2 h 21 min', ['Dobrodružný', 'Historický'], 7.6, 'duny', 'piesok', 'Karavána stratí vodcu a mapu nosí v pamäti len dvanásťročné dievča.', { zdroj: 'IPTV', videl: true }),
  t('most', 'Most cez hmlu', 'film', 2025, '1 h 52 min', ['Romantický', 'Dráma'], 7.1, 'most', 'hmla', 'Dvaja mostní inžinieri stavajú z opačných brehov a stretnú sa skôr, ako čakali.', { nove: true, zoznam: 'fond' }),
  t('dazd', 'Dáždnikár', 'film', 2021, '1 h 33 min', ['Komédia'], 7.7, 'dazd', 'dazd', 'V meste, kde prší tristo dní v roku, prestane pršať. Majster dáždnikár hľadá vinníka.', { zoznam: 'fond', aj: { zdroj: 'IPTV', kvalita: '720p', zvuk: 'slovenský 2.0' } }),
  t('hory', 'Hodina medu', 'film', 2026, '1 h 44 min', ['Rodinný', 'Príroda'], 8.0, 'hory', 'ruza', 'Včelár z horskej dediny naučí mestské dieťa čítať počasie z úľov.', { chcem: true, nove: true, zoznam: 'rozpravky' }),
  t('vlny', 'Prístav Rosalka', 'serial', 2023, '4 sezóny', ['Komédia', 'Rodinný'], 7.3, 'majak', 'more', 'Malý prístav, veľa rodín a jedna loď, ktorá vždy mešká.', { sezony: 4, zdroj: 'IPTV' }),
  t('strechy', 'Strechy', 'serial', 2026, '1 sezóna', ['Krimi'], 7.9, 'mesto', 'dazd', 'Kominár vidí z komína niečo, čo nemal.', { sezony: 1, nove: true }),
]
/** Je titul v danom zdroji (hlavnom alebo druhom)? */
export const vZdroji = (t: Titul, z: Titul['zdroj']) => t.zdroj === z || t.aj?.zdroj === z
export const titul = (id: string) => tituly.find((x) => x.id === id)!

export const diely = [
  ['Odchod o 23:10', '52 min', 1], ['Prázdne kupé', '49 min', 1], ['Výhybka', '51 min', 1], ['Pasažier bez lístka', '51 min', 0.31], ['Tunel', '53 min', 0], ['Poštový vozeň', '48 min', 0], ['Zastávka na znamenie', '50 min', 0], ['Príchod', '1 h 02 min', 0],
] as [string, string, number][]

/* ---- televízia: ukážkový čas 20:24 ---- */
export const TERAZ = 20 * 60 + 24
export const cas = (m: number) => `${String(Math.floor(m / 60) % 24).padStart(2, '0')}:${String(m % 60).padStart(2, '0')}`
export type Druh = 'film' | 'serial' | 'sprava' | 'sport' | 'deti' | 'dokument' | 'zabava'
export interface Relacia { od: number; do: number; nazov: string; druh: Druh; popis: string }
export interface Stanica { id: string; cislo: number; nazov: string; skratka: string; farba: string; skupina: string; oblubena?: boolean; archiv: number; scena: Scena; paleta: Paleta; program: Relacia[] }

const popisy: Record<Druh, string> = {
  film: 'Celovečerný film v slovenskom znení, s pôvodným zvukom a titulkami.', serial: 'Ďalší diel seriálu. Predchádzajúce diely nájdeš v archíve.', sprava: 'Prehľad dňa z domova aj zo sveta, počasie a šport.',
  sport: 'Priamy prenos s komentárom a rozborom v prestávke.', deti: 'Program pre najmenších.', dokument: 'Dokument s českým komentárom a slovenskými titulkami.', zabava: 'Zábavný program pre celú rodinu.',
}
const program = (zaciatok: number, ...r: [string, Druh, number][]): Relacia[] => {
  let c = zaciatok
  return r.map(([nazov, druh, d]) => ({ od: c, do: (c += d), nazov, druh, popis: popisy[druh] }))
}
const s = (id: string, cislo: number, nazov: string, skratka: string, farba: string, skupina: string, archiv: number, scena: Scena, paleta: keyof typeof P, pr: Relacia[], oblubena = false): Stanica => ({ id, cislo, nazov, skratka, farba, skupina, archiv, scena, paleta: P[paleta]!, program: pr, oblubena })
export const stanice: Stanica[] = [
  s('fatra', 1, 'Fatra', 'F', '#c2405f', 'Slovenské', 30, 'most', 'zora', program(1050, ['Regióny', 'sprava', 30], ['Kvíz Tri kľúče', 'zabava', 60], ['Správy Fatra', 'sprava', 45], ['Šport a počasie', 'sprava', 15], ['Strieborný potok', 'film', 120], ['Nočné správy', 'sprava', 25], ['Hudba po polnoci', 'zabava', 95]), true),
  s('fatra2', 2, 'Fatra 2', 'F2', '#3a6ea8', 'Slovenské', 30, 'lad', 'lad', program(1035, ['Rozprávkovo', 'deti', 60], ['Svet zblízka', 'dokument', 55], ['Večerníček', 'deti', 15], ['Kde spí ľad', 'dokument', 90], ['Klub hudby', 'zabava', 80], ['Umenie dnes', 'dokument', 70]), true),
  s('dunaj', 3, 'Dunajka', 'D', '#2f8f83', 'Slovenské', 7, 'vlak', 'zora', program(1040, ['Doma o piatej', 'zabava', 65], ['Hlavné noviny', 'sprava', 55], ['Zlaté ruky', 'zabava', 50], ['Severná linka (2/4)', 'serial', 65], ['Severná linka (2/5)', 'serial', 65], ['Strechy (1)', 'serial', 60])),
  s('vltava', 4, 'Vltava 24', 'V24', '#4458b8', 'Spravodajské', 7, 'mesto', 'mesto', program(1020, ['Události dne', 'sprava', 60], ['Studio 24', 'sprava', 90], ['Hyde Park', 'sprava', 60], ['Zprávy ve 20', 'sprava', 30], ['Interview', 'sprava', 45], ['Horizont', 'sprava', 45], ['Noční přehled', 'sprava', 120]), true),
  s('luna', 5, 'Luna Film', 'LF', '#7d4bb0', 'Filmové', 7, 'orbita', 'hviezdy', program(1030, ['Dáždnikár', 'film', 95], ['Hlas z orbity', 'film', 110], ['Mesto po polnoci', 'film', 130], ['Soľná cesta', 'film', 145]), true),
  s('klasik', 6, 'Luna Klasik', 'LK', '#9a6a3a', 'Filmové', 7, 'most', 'hmla', program(1010, ['Most cez hmlu', 'film', 115], ['Dom na konci poľa', 'film', 100], ['Včerajší svet', 'film', 125], ['Nočný salón', 'film', 110])),
  s('orbis', 7, 'Orbis', 'O', '#287a9c', 'Dokumenty', 14, 'kvet', 'orchidea', program(1025, ['Mapy oceánov', 'dokument', 55], ['Stavby storočia', 'dokument', 60], ['Orchidárium (3)', 'dokument', 55], ['Vlaky sveta', 'dokument', 50], ['Hlbina', 'dokument', 60], ['Kamene hovoria', 'dokument', 90])),
  s('arena', 8, 'Arena', 'A', '#3f8a42', 'Športové', 7, 'pole', 'zlato', program(1030, ['Štúdio Arena', 'sport', 60], ['Hokej: Medvede – Rysy', 'sport', 150], ['Góly večera', 'sport', 40], ['Snooker', 'sport', 110])),
  s('arena2', 9, 'Arena 2', 'A2', '#55772a', 'Športové', 7, 'hory', 'den', program(1000, ['Biatlon: štafety', 'sport', 110], ['Lyžovanie: nočný slalom', 'sport', 130], ['Tenis zo štvorhry', 'sport', 120], ['Magazín hôr', 'dokument', 70])),
  s('bublinka', 10, 'Bublinka', 'B', '#d0713a', 'Detské', 7, 'pole', 'den', program(1035, ['Ježko a hviezdy', 'deti', 40], ['Malí stavitelia', 'deti', 45], ['Prístav Rosalka', 'deti', 60], ['Dobrú noc, lúka', 'deti', 20], ['Rozprávka na želanie', 'deti', 70], ['Nočná hudba', 'zabava', 160])),
  s('retro', 11, 'Kolotoč', 'K', '#b0486f', 'Zábava', 7, 'duny', 'ruza', program(1015, ['Pesničky na želanie', 'zabava', 85], ['Prístav Rosalka (12)', 'serial', 50], ['Prístav Rosalka (13)', 'serial', 50], ['Silvestrovská estráda', 'zabava', 100], ['Humor zo skrinky', 'zabava', 95])),
  s('meteor', 12, 'Meteor', 'M', '#54607c', 'Dokumenty', 14, 'les', 'les', program(1040, ['Veda v kocke', 'dokument', 50], ['Tichý les (1)', 'serial', 55], ['Tichý les (2)', 'serial', 55], ['Zvuky vesmíru', 'dokument', 60], ['Stroje', 'dokument', 90])),
]
export const skupiny = ['Všetky', 'Obľúbené', ...new Set(stanice.map((s) => s.skupina))]
export const teraz = (x: Stanica) => x.program.find((r) => r.od <= TERAZ && r.do > TERAZ) ?? x.program[0]!
export const dalej = (x: Stanica) => x.program[x.program.indexOf(teraz(x)) + 1]

/* ---- LÝRA ---- */
export interface Album { id: string; nazov: string; autor: string; rok: number; scena: Scena; paleta: Paleta; skladby: [string, string][] }
const a = (id: string, nazov: string, autor: string, rok: number, scena: Scena, paleta: keyof typeof P, ...skladby: [string, string][]): Album => ({ id, nazov, autor, rok, scena, paleta: P[paleta]!, skladby })
const bezne: [string, string][] = [['Prvé svetlo', '3:42'], ['Okná', '4:10'], ['Dlhá cesta', '5:03'], ['Medzi stanicami', '3:27'], ['Tichá voda', '4:51'], ['Domov', '6:12']]
export const albumy: Album[] = [
  a('polnoc', 'Polnočné pobrežie', 'Trio Lampáš', 2026, 'majak', 'more', ['Maják', '4:18'], ['Soľ na perách', '3:55'], ['Príliv', '5:21'], ['Rádio z lode', '3:09'], ['Hmla', '4:44'], ['Posledná vlna', '6:02']),
  a('kvety', 'Kvety pre strojovňu', 'Elektra Malina', 2025, 'kvet', 'orchidea', ...bezne),
  a('vysina', 'Vysočina', 'Sláčikové kvarteto Jaseň', 2024, 'hory', 'zora', ...bezne),
  a('neon', 'Neónové nedele', 'Mesto Dva', 2026, 'mesto', 'mesto', ...bezne),
  a('zrno', 'Zrno', 'Hana Brezová', 2023, 'pole', 'zlato', ...bezne),
  a('obeh', 'Obeh', 'Kapitán Kozmos', 2025, 'orbita', 'hviezdy', ...bezne),
  a('ladove', 'Ľadové ticho', 'Severák', 2022, 'lad', 'lad', ...bezne),
  a('dazdnik', 'Dáždniky', 'Kaviareň 8', 2024, 'dazd', 'dazd', ...bezne),
]
export const radia = [
  ['Rádio Lipa', 'Hity a správy', 'Jarné ráno – Skupina Vietor', '#3f8a42'], ['Nočný vlak', 'Jazz a pokoj', 'Medzi stanicami – Trio Lampáš', '#4458b8'], ['Rádio Sonáta', 'Vážna hudba', 'Kvarteto č. 3 – Jaseň', '#9a6a3a'],
  ['Praha Vlny', 'Slovo a kultúra', 'Čtení na pokračování', '#c2405f'], ['Rádio Iskra', 'Rock', 'Drôty – Mesto Dva', '#b0486f'], ['Elektráreň', 'Elektronická hudba', 'Kvety pre strojovňu – Elektra Malina', '#7d4bb0'],
] as [string, string, string, string][]

/* ---- sťahovanie ---- */
export interface Uloha { id: number; nazov: string; pod: string; stav: 'stahuje' | 'caka' | 'hotove' | 'pauza'; p: number; gb: number; rychlost: number; scena: Scena; paleta: Paleta; stopy: [string, boolean][] }
export const ulohy: Uloha[] = [
  { id: 1, nazov: 'Posledný maják', pod: 'Film, 2026 · 4K HDR10', stav: 'stahuje', p: 0.68, gb: 14.2, rychlost: 11.4, scena: 'majak', paleta: P.noc!, stopy: [['Slovenský dabing 5.1', true], ['Český dabing 5.1', true], ['Pôvodný zvuk 7.1', true], ['Zvukový opis', false], ['Slovenské titulky', true], ['České titulky', true]] },
  { id: 2, nazov: 'Orchidárium (3)', pod: 'Z archívu stanice Orbis · 26. 12. 19:00', stav: 'stahuje', p: 0.24, gb: 2.6, rychlost: 6.1, scena: 'kvet', paleta: P.orchidea!, stopy: [['Český zvuk', true], ['Pôvodný zvuk', true], ['Slovenské titulky', true]] },
  { id: 3, nazov: 'Severná linka, 2. séria', pod: '8 dielov · 1080p', stav: 'caka', p: 0, gb: 18.9, rychlost: 0, scena: 'vlak', paleta: P.zora!, stopy: [['Slovenský dabing 5.1', true], ['Pôvodný zvuk 5.1', true], ['Slovenské titulky', true]] },
  { id: 4, nazov: 'Kde spí ľad', pod: 'Dokument, 2026 · 4K HDR10', stav: 'hotove', p: 1, gb: 9.8, rychlost: 0, scena: 'lad', paleta: P.lad!, stopy: [['Slovenský komentár', true], ['Pôvodný zvuk', true], ['Slovenské titulky', true]] },
  { id: 5, nazov: 'Klub hudby', pod: 'Z archívu stanice Fatra 2 · 25. 12. 21:30', stav: 'hotove', p: 1, gb: 1.9, rychlost: 0, scena: 'dazd', paleta: P.ruza!, stopy: [['Slovenský zvuk', true]] },
]
