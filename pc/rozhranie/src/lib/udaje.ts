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
  t('linka', 'Severná linka', 'serial', 2025, '3 série', ['Krimi', 'Dráma'], 8.6, 'vlak', 'zora', 'Nočný expres vozí cez hory poštu, turistov a jedno nevyriešené zmiznutie. Rušňovodička Ema Hronská prestane veriť cestovnému poriadku.', { priebeh: 0.31, zostava: '35 min', diel: '2. séria, 4. diel', sezony: 3 }),
  t('mesto', 'Mesto po polnoci', 'film', 2024, '2 h 08 min', ['Triler'], 7.4, 'mesto', 'mesto', 'Taxikár má jednu noc na to, aby našiel majiteľa kufríka, ktorý mu ostal na zadnom sedadle.', { kvalita: '4K Dolby Vision', nove: true, aj: { zdroj: 'IPTV', kvalita: '1080p', zvuk: 'český 2.0' } }),
  t('orchidarium', 'Orchidárium', 'serial', 2026, '1 séria', ['Dokument', 'Príroda'], 8.9, 'kvet', 'orchidea', 'Šesť dielov o rastline, ktorá sa naučila klamať hmyz, čas aj ľudí.', { kvalita: '4K HDR10', nove: true, sezony: 1, chcem: true }),
  t('orbita', 'Hlas z orbity', 'film', 2025, '1 h 47 min', ['Sci-fi'], 7.8, 'orbita', 'hviezdy', 'Posádka stanice počuje v rádiu vlastné rozhovory – o tri dni skôr, ako sa odohrajú.', { kvalita: '4K HDR10', priebeh: 0.12, zostava: '1 h 34 min' }),
  t('pole', 'Dom na konci poľa', 'film', 2023, '1 h 39 min', ['Rodinný', 'Dráma'], 7.9, 'pole', 'zlato', 'Dvaja súrodenci zdedia dom, v ktorom sa každé ráno objaví nová izba.', { videl: true, zoznam: 'rozpravky' }),
  t('tichy', 'Tichý les', 'serial', 2024, '2 série', ['Mysteriózny'], 8.2, 'les', 'les', 'Lesníčka mapuje stromy, ktoré na žiadnej mape nie sú.', { sezony: 2, zdroj: 'IPTV' }),
  t('lad', 'Kde spí ľad', 'film', 2026, '1 h 28 min', ['Dokument'], 8.3, 'lad', 'lad', 'Rok s výskumníkmi, ktorí počúvajú, ako sa láme ľadovec.', { kvalita: '4K HDR10', nove: true }),
  t('duny', 'Soľná cesta', 'film', 2022, '2 h 21 min', ['Dobrodružný', 'Historický'], 7.6, 'duny', 'piesok', 'Karavána stratí vodcu a mapu nosí v pamäti len dvanásťročné dievča.', { zdroj: 'IPTV', videl: true }),
  t('most', 'Most cez hmlu', 'film', 2025, '1 h 52 min', ['Romantický', 'Dráma'], 7.1, 'most', 'hmla', 'Dvaja mostní inžinieri stavajú z opačných brehov a stretnú sa skôr, ako čakali.', { nove: true, zoznam: 'fond' }),
  t('dazd', 'Dáždnikár', 'film', 2021, '1 h 33 min', ['Komédia'], 7.7, 'dazd', 'dazd', 'V meste, kde prší tristo dní v roku, prestane pršať. Majster dáždnikár hľadá vinníka.', { zoznam: 'fond', aj: { zdroj: 'IPTV', kvalita: '720p', zvuk: 'slovenský 2.0' } }),
  t('hory', 'Hodina medu', 'film', 2026, '1 h 44 min', ['Rodinný', 'Príroda'], 8.0, 'hory', 'ruza', 'Včelár z horskej dediny naučí mestské dieťa čítať počasie z úľov.', { chcem: true, nove: true, zoznam: 'rozpravky' }),
  t('vlny', 'Prístav Rosalka', 'serial', 2023, '4 série', ['Komédia', 'Rodinný'], 7.3, 'majak', 'more', 'Malý prístav, veľa rodín a jedna loď, ktorá vždy mešká.', { sezony: 4, zdroj: 'IPTV' }),
  t('strechy', 'Strechy', 'serial', 2026, '1 séria', ['Krimi'], 7.9, 'mesto', 'dazd', 'Kominár vidí z komína niečo, čo nemal.', { sezony: 1, nove: true }),
]
/* Ďalšie tituly, aby bolo vidieť, ako sa obrazovky správajú pri plnšej knižnici: názov | druh | rok | žánre | scéna | paleta | zdroj */
const DALSIE = `Tretia plachta|film|2024|Dobrodružný,Rodinný|duny|more|I
Zimný maratón|film|2026|Dráma,Športový|hory|lad|K
Klobúk pani Horváthovej|film|2019|Komédia|mesto|zlato|K
Pod hladinou jazera Morské oko strážia tajomstvo|film|2023|Dokument|lad|more|I
Lampár|film|2020|Dráma,Historický|dazd|noc|K
Číslo neexistuje|film|2025|Triler|mesto|hviezdy|I
Papierový drak|film|2022|Rodinný,Animovaný|pole|den|K
Stanica Sever|serial|2025|Sci-fi,Triler|lad|noc|K
Dve minúty ticha|film|2026|Triler,Dráma|vlak|dazd|I
Ovocný sad|serial|2022|Rodinný,Dráma|pole|zora|I
Meteorológ|film|2021|Komédia,Romantický|dazd|hmla|K
Tisíc a jedna zástavka|serial|2024|Dobrodružný|vlak|piesok|I
Kolónia Vega|serial|2026|Sci-fi|orbita|more|K
Rozprávka o medenom kohútovi|film|1978|Rozprávka|hory|zora|K
Skleník|serial|2023|Mysteriózny,Dráma|kvet|les|I
Polárny deň|film|2025|Dokument,Príroda|lad|den|K
Mlyn na konci sveta|film|1969|Rozprávka,Rodinný|pole|hmla|K
Zlatá brána|film|1966|Dráma,Historický|most|zlato|K
Detektív Vrana|serial|2025|Krimi|mesto|noc|I
Orchester bez dirigenta|film|2024|Komédia,Hudobný|mesto|ruza|I
Sokolie hniezdo|film|2018|Dobrodružný,Rodinný|hory|les|I
Listy z ostrova|film|2023|Romantický|majak|zora|K
Pán zo štvrtého poschodia|serial|2021|Komédia|mesto|zora|I
Vlk a hviezda|film|1984|Rozprávka,Animovaný|les|hviezdy|K
Bridlica|film|2026|Krimi,Dráma|hory|dazd|I
Trinásta loď|film|2025|Dobrodružný|majak|more|I
Nočná zmena|serial|2026|Dráma,Triler|dazd|mesto|K
Atlas snov|film|2022|Sci-fi,Animovaný|orbita|ruza|I`.split('\n')
DALSIE.forEach((r, i) => {
  const [nazov, druh, rok, zanre, scena, paleta, z] = r.split('|') as [string, Titul['druh'], string, string, Scena, keyof typeof P, string]
  const serii = 1 + (i % 4)
  const dlzka = druh === 'film' ? `1 h ${20 + ((i * 7) % 38)} min` : `${serii} ${serii === 1 ? 'séria' : 'série'}`
  tituly.push(t(`d${i}`, nazov, druh, +rok, dlzka, zanre.split(','), 6.4 + ((i * 7) % 25) / 10, scena, paleta, `${druh === 'film' ? 'Príbeh' : 'Séria príbehov'} o ľuďoch, ktorí hľadali jednoduchú odpoveď a našli zložitejšiu otázku.`, {
    zdroj: z === 'I' ? 'IPTV' : 'Kinovna', kvalita: ['1080p', '4K HDR10', '720p', '1080p'][i % 4]!, ...(druh === 'serial' ? { sezony: serii } : {}), ...(+rok === 2026 ? { nove: true } : {}),
    ...(zanre.includes('Rozprávka') ? { zoznam: 'rozpravky' as const } : +rok < 1970 ? { zoznam: 'fond' as const } : {}), ...(i % 9 === 4 ? { videl: true } : {}),
    zvuk: [['český 5.1', 'slovenský 5.1', 'pôvodný 5.1'], ['český 2.0'], ['slovenský 2.0', 'pôvodný 5.1'], ['pôvodný 5.1']][i % 4]!,
  }))
})

/* ---- podrobnosti titulu (vymyslené mená) ---- */
export interface Verzia { nazov: string; kvalita: string; gb: number; zvuk: string[]; titulky: string[]; subor: string }
export interface Podrobnosti { original: string; vek: string; krajina: string; jazyk: string; rezia: string; scenar: string; hudba: string; kamera: string; herci: [string, string][]; verzie: Verzia[] }
const LUDIA = ['Ema Hronská', 'Ján Brezina', 'Klára Vodičková', 'Samuel Lipa', 'Nora Kvetná', 'Tomáš Jaseň', 'Viera Lúčna', 'Oto Mráz', 'Lea Riečna', 'Marek Dubec', 'Iva Zimová', 'Petr Skalák', 'Hana Brezová', 'Adam Poľný', 'Zora Malinová', 'Karel Sýkora']
const POSTAVY = ['strážca', 'kapitánka', 'doktor Vlk', 'Anna', 'starosta', 'sestra', 'cudzinec', 'mladý Tomáš']
export const KRAJINY = ['Slovensko', 'Česko', 'Francúzsko', 'Nórsko', 'Japonsko', 'Spojené štáty']
const JAZYKY = ['slovenčina', 'čeština', 'francúzština', 'nórčina', 'japončina', 'angličtina']
const znak = (s: string) => [...s].reduce((a, c) => (a * 31 + c.codePointAt(0)!) % 9973, 7)
export function podrobnosti(x: Titul): Podrobnosti {
  const n = znak(x.id), k = x.rok < 1990 ? n % 2 : n % KRAJINY.length, kto = (i: number) => LUDIA[(n + i * 5) % LUDIA.length]!
  const uhd = x.kvalita.startsWith('4K')
  return {
    original: k < 2 ? x.nazov : ['', '', 'Le dernier signal', 'Det siste lyset', 'Saigo no hikari', 'The Last Signal'][k]!, vek: ['pre všetkých', 'od 7 rokov', 'od 12 rokov', 'od 15 rokov'][n % 4]!,
    krajina: KRAJINY[k]!, jazyk: JAZYKY[k]!, rezia: kto(1), scenar: kto(2), hudba: kto(3), kamera: kto(4), herci: POSTAVY.map((p, i) => [kto(i + 5), p] as [string, string]),
    verzie: [
      ...(uhd ? [{ nazov: x.kvalita, kvalita: '2160p, HEVC', gb: 14.2 + (n % 60) / 10, zvuk: x.zvuk, titulky: x.titulky, subor: 'mkv' }] : []),
      { nazov: uhd ? '1080p' : x.kvalita, kvalita: `${uhd ? '1080p' : x.kvalita}, H.264`, gb: 5.1 + (n % 30) / 10, zvuk: x.zvuk.slice(0, 2), titulky: x.titulky, subor: 'mkv' },
      { nazov: '720p', kvalita: '720p, H.264', gb: 1.9 + (n % 9) / 10, zvuk: x.zvuk.slice(0, 1).map((z) => z.replace(/ \d\.\d/, ' 2.0')), titulky: x.titulky.slice(0, 1), subor: 'mp4' },
    ].filter((v, i, a) => a.findIndex((w) => w.nazov === v.nazov) === i),
  }
}
/** Kategórie, ako ich pomenoval dodávateľ IPTV – dlhé aj krátke názvy, veľa ich je. */
export const KATEGORIE: Record<'film' | 'serial', [string, (t: Titul) => boolean][]> = {
  film: [
    ['Novinky 2026', (x) => x.rok === 2026], ['Filmy s českým a slovenským dabingom', (x) => /český|slovenský/.test(x.zvuk.join())], ['Pôvodné znenie s titulkami', (x) => x.zvuk[0]!.startsWith('pôvodný')], ['4K', (x) => x.kvalita.startsWith('4K')],
    ['Akčné a dobrodružné', (x) => x.zaner.includes('Dobrodružný')], ['Komédie', (x) => x.zaner.includes('Komédia')], ['Krimi, mysteriózne a trilery', (x) => /Krimi|Triler|Myst/.test(x.zaner.join())], ['Drámy', (x) => x.zaner.includes('Dráma')], ['Romantické', (x) => x.zaner.includes('Romantický')], ['Dokumenty', (x) => x.zaner.includes('Dokument')], ['Pre deti a rodinu', (x) => /Rodinný|Animovaný|Rozprávka/.test(x.zaner.join())],
  ],
  serial: [
    ['Nové série', (x) => x.rok >= 2025], ['Seriály s českým a slovenským dabingom', (x) => /český|slovenský/.test(x.zvuk.join())], ['Krimi, mysteriózne a trilery', (x) => /Krimi|Triler|Myst/.test(x.zaner.join())], ['Komédie', (x) => x.zaner.includes('Komédia')], ['Drámy', (x) => x.zaner.includes('Dráma')], ['Pre deti a rodinu', (x) => x.zaner.includes('Rodinný')],
  ],
}
/** Je titul v danom zdroji (hlavnom alebo druhom)? */
export const vZdroji = (t: Titul, z: Titul['zdroj']) => t.zdroj === z || t.aj?.zdroj === z
export const poctom = (n: number) => `${n} ${n === 1 ? 'titul' : n > 1 && n < 5 ? 'tituly' : 'titulov'}`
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
  s('dunaj', 3, 'Dunajka', 'D', '#23766c', 'Slovenské', 7, 'vlak', 'zora', program(1040, ['Doma o piatej', 'zabava', 65], ['Hlavné noviny', 'sprava', 55], ['Zlaté ruky', 'zabava', 50], ['Severná linka (2/4)', 'serial', 65], ['Severná linka (2/5)', 'serial', 65], ['Strechy (1)', 'serial', 60])),
  s('vltava', 4, 'Vltava 24', 'V24', '#4458b8', 'Spravodajské', 7, 'mesto', 'mesto', program(1020, ['Události dne', 'sprava', 60], ['Studio 24', 'sprava', 90], ['Hyde Park', 'sprava', 60], ['Zprávy ve 20', 'sprava', 30], ['Interview', 'sprava', 45], ['Horizont', 'sprava', 45], ['Noční přehled', 'sprava', 120]), true),
  s('luna', 5, 'Luna Film', 'LF', '#7d4bb0', 'Filmové', 7, 'orbita', 'hviezdy', program(1030, ['Dáždnikár', 'film', 95], ['Hlas z orbity', 'film', 110], ['Mesto po polnoci', 'film', 130], ['Soľná cesta', 'film', 145]), true),
  s('klasik', 6, 'Luna Klasik', 'LK', '#9a6a3a', 'Filmové', 7, 'most', 'hmla', program(1010, ['Most cez hmlu', 'film', 115], ['Dom na konci poľa', 'film', 100], ['Včerajší svet', 'film', 125], ['Nočný salón', 'film', 110])),
  s('orbis', 7, 'Orbis', 'O', '#287a9c', 'Dokumenty', 14, 'kvet', 'orchidea', program(1025, ['Mapy oceánov', 'dokument', 55], ['Stavby storočia', 'dokument', 60], ['Orchidárium (3)', 'dokument', 55], ['Vlaky sveta', 'dokument', 50], ['Hlbina', 'dokument', 60], ['Kamene hovoria', 'dokument', 90])),
  s('arena', 8, 'Arena', 'A', '#34793a', 'Športové', 7, 'pole', 'zlato', program(1030, ['Štúdio Arena', 'sport', 60], ['Hokej: Medvede – Rysy', 'sport', 150], ['Góly večera', 'sport', 40], ['Snooker', 'sport', 110])),
  s('arena2', 9, 'Arena 2', 'A2', '#4f7026', 'Športové', 7, 'hory', 'den', program(1000, ['Biatlon: štafety', 'sport', 110], ['Lyžovanie: nočný slalom', 'sport', 130], ['Tenis zo štvorhry', 'sport', 120], ['Magazín hôr', 'dokument', 70])),
  s('bublinka', 10, 'Bublinka', 'B', '#ae5320', 'Detské', 7, 'pole', 'den', program(1035, ['Ježko a hviezdy', 'deti', 40], ['Malí stavitelia', 'deti', 45], ['Prístav Rosalka', 'deti', 60], ['Dobrú noc, lúka', 'deti', 20], ['Rozprávka na želanie', 'deti', 70], ['Nočná hudba', 'zabava', 160])),
  s('retro', 11, 'Kolotoč', 'K', '#b0486f', 'Zábava', 7, 'duny', 'ruza', program(1015, ['Pesničky na želanie', 'zabava', 85], ['Prístav Rosalka (12)', 'serial', 50], ['Prístav Rosalka (13)', 'serial', 50], ['Silvestrovská estráda', 'zabava', 100], ['Humor zo skrinky', 'zabava', 95])),
  s('meteor', 12, 'Meteor', 'M', '#54607c', 'Dokumenty', 14, 'les', 'les', program(1040, ['Veda v kocke', 'dokument', 50], ['Tichý les (1)', 'serial', 55], ['Tichý les (2)', 'serial', 55], ['Zvuky vesmíru', 'dokument', 60], ['Stroje', 'dokument', 90])),
]
/* Ďalšie stanice: skutočný účet ich má stovky, niektoré bez programu, bez archívu a s dlhými menami. */
const NA: Record<Druh, [string, number][]> = {
  film: [['Posledná plavba', 105], ['Dom nad riekou', 95], ['Nočný expres', 118], ['Letná búrka', 92], ['Stratený kľúč', 110]], serial: [['Detektív Vrana (6)', 55], ['Ovocný sad (11)', 50], ['Skleník (2)', 55], ['Nemocnica Sever (31)', 60]], sprava: [['Správy', 30], ['Téma dňa', 45], ['Počasie', 10], ['Ekonomika', 35], ['Svet dnes', 40]],
  sport: [['Futbal: Lipany – Dubová', 115], ['Cyklistika', 90], ['Plávanie', 60], ['Športový magazín', 35]], deti: [['Medvedík Bruno', 25], ['Lietajúci vláčik', 30], ['Tajná záhrada', 45], ['Kreslíme spolu', 20]], dokument: [['Život pod ľadom', 55], ['Veľké mosty', 50], ['Hlasy pralesa', 60], ['Remeslá', 40]], zabava: [['Hudobná siesta', 60], ['Varíme doma', 45], ['Šou o deviatej', 85], ['Hity storočia', 70]],
}
const FARBY = ['#c2405f', '#3a6ea8', '#23766c', '#4458b8', '#7d4bb0', '#9a6a3a', '#287a9c', '#34793a', '#b0486f', '#54607c']
const SC: Record<Druh, [Scena, keyof typeof P][]> = { film: [['most', 'zora'], ['orbita', 'hviezdy'], ['majak', 'noc']], serial: [['vlak', 'zora'], ['mesto', 'dazd']], sprava: [['mesto', 'mesto'], ['most', 'hmla']], sport: [['pole', 'zlato'], ['hory', 'den']], deti: [['pole', 'den'], ['kvet', 'orchidea']], dokument: [['lad', 'lad'], ['les', 'les']], zabava: [['duny', 'ruza'], ['dazd', 'dazd']] }
const VIAC: [string, Druh[], string][] = [
  ['Slovenské', ['zabava', 'serial', 'sprava'], 'Dunajka Plus,Javorina,Tatranka,Váh Regionálna televízia'], ['České', ['serial', 'film', 'sprava'], 'Otava,Otava 2,Sázavka,Morávka,Šumavanka,Ještědka'], ['Spravodajské', ['sprava'], 'Horizont 24,Ozvena'], ['Filmové', ['film'], 'Luna Akcia,Luna Komédia,Kinoskop,Projektor'],
  ['Dokumenty', ['dokument'], 'Lupa,Kompas Svet,Zelená planéta'], ['Športové', ['sport'], 'Arena 3,Arena Extra,Štadión'], ['Detské', ['deti'], 'Vláčik,Bambuľka'], ['Zábava', ['zabava', 'serial'], 'Pohoda,Kaleidoskop'], ['Hudobné', ['zabava'], 'Nota,Nota Klasik,Refrén'],
  ['Nemčina', ['film', 'sprava'], 'Rheinblick,Donauwelle,Alpenruf'], ['Maďarčina', ['zabava', 'sprava'], 'Tiszavirág,Dunahíd'], ['Poľština', ['sprava', 'film'], 'Wisełka'], ['Rôzne', ['zabava'], 'Kamera Lomnické sedlo,Infokanál'],
]
let dalsieCislo = 13
for (const [skupina, druhy, mena] of VIAC) for (const meno of mena.split(',')) {
  const c = dalsieCislo++, bez = skupina === 'Rôzne' || meno === 'Refrén', r: [string, Druh, number][] = []
  for (let i = 0, d = 0; d < 520 && !bez; i++) { const dr = druhy[(i + c) % druhy.length]!, [n, min] = NA[dr][(i * 2 + c) % NA[dr].length]!; r.push([n, dr, min]); d += min }
  const [sc, pa] = SC[druhy[0]!][c % SC[druhy[0]!].length]!
  stanice.push(s(`x${c}`, c, meno, meno.split(' ').map((w) => w[0]).join('').slice(0, 2).toUpperCase(), FARBY[c % FARBY.length]!, skupina, bez ? 0 : [7, 7, 3, 0, 14][c % 5]!, sc, pa, program(1010 + (c % 5) * 5, ...r)))
}
/** Zahraničné skupiny majú krátky názov podľa jazyka; ako ich volá dodávateľ, ukáže bublina. */
export const POVODNE: Record<string, string> = { Nemčina: 'Zahraničné – nemecké a rakúske stanice', Maďarčina: 'Zahraničné – maďarské stanice', Poľština: 'Zahraničné – poľské stanice' }
export const skupiny = ['Môj program', 'Všetky', ...new Set(stanice.map((s) => s.skupina))]
export const teraz = (x: Stanica): Relacia | undefined => x.program.find((r) => r.od <= TERAZ && r.do > TERAZ)
export const dalej = (x: Stanica): Relacia | undefined => x.program[x.program.indexOf(teraz(x)!) + 1]
/** Koľko z relácie už prešlo (0 až 1). */
export const cast = (r?: Relacia) => (r ? (TERAZ - r.od) / (r.do - r.od) : 0)
/** Program staršieho dňa – v návrhu tie isté relácie v inom poradí. */
export function programDna(x: Stanica, pred: number): Relacia[] {
  if (!pred) return x.program
  let c = 1000
  return [...x.program.slice(pred % 3), ...x.program.slice(0, pred % 3)].map((r) => { const od = c; c += r.do - r.od; return { ...r, od, do: c } })
}

/* ---- LÝRA ---- */
export interface Album { id: string; nazov: string; autor: string; rok: number; scena: Scena; paleta: Paleta; skladby: [string, string][]; zaner: string; kvalita: string }
const a = (id: string, nazov: string, autor: string, rok: number, scena: Scena, paleta: keyof typeof P, ...skladby: [string, string][]): Album => ({ id, nazov, autor, rok, scena, paleta: P[paleta]!, skladby, zaner: ['Jazz', 'Elektronická', 'Vážna', 'Rock', 'Folk', 'Ambient'][znak(id) % 6]!, kvalita: 'FLAC 16/44' })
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
/* názov | interpret | rok | žáner | scéna | paleta | kvalita */
const DALSIE_ALBUMY = `Most cez rieku|Trio Lampáš|2023|Jazz|most|hmla|FLAC 24/96
Kominárske blues|Ľudo Komín|2019|Blues|mesto|noc|FLAC 16/44
Zimná pošta|Hana Brezová|2025|Folk|lad|den|FLAC 24/48
Piesne z kopcov|Ženský zbor Podhorie|2018|Ľudová|hory|zlato|MP3 320
Štvrtá planéta|Kapitán Kozmos|2022|Elektronická|orbita|piesok|FLAC 24/96
Nočné autobusy|Mesto Dva|2023|Rock|mesto|hviezdy|FLAC 16/44
Kvartetá pre štyri ročné obdobia|Sláčikové kvarteto Jaseň|2021|Vážna|les|les|FLAC 24/192
Skleník|Elektra Malina|2023|Elektronická|kvet|ruza|FLAC 24/48
Ďaleko od brehu|Severák|2024|Ambient|majak|hmla|FLAC 24/96
Vlak do mora|Kaviareň 8|2022|Jazz|vlak|zora|MP3 320
Pesničky pod perinu|Teta Nota|2020|Detská|pole|den|MP3 256
Púštne rádio|Karavána|2025|Svetová|duny|piesok|FLAC 16/44`.split('\n')
const SLOVA = ['Ráno na stanici', 'Modrá tehla', 'Kľúč pod rohožkou', 'Štyri okná', 'Vietor z juhu', 'Papierové lode', 'Dlhá zima', 'Prvý vlak', 'Lampy', 'Tieň jablone', 'Posledný autobus', 'Zrnko soli', 'Tichý výťah', 'Sedem schodov', 'Hodinár', 'Kamenná ulica', 'Dvere do záhrady', 'Mapa bez mien', 'Druhý breh', 'Poštový holub', 'Sneh na streche', 'Krátka noc', 'Žltý dáždnik', 'Návrat']
DALSIE_ALBUMY.forEach((x, n) => {
  const [nazov, autor, rok, zaner, scena, paleta, kvalita] = x.split('|') as [string, string, string, string, Scena, keyof typeof P, string]
  albumy.push({ ...a(`a${n}`, nazov, autor, +rok, scena, paleta, ...Array.from({ length: 6 + (n * 5) % 6 }, (_, i): [string, string] => [SLOVA[(n * 7 + i * 5) % SLOVA.length]!, `${2 + (n + i * 3) % 5}:${String((n * 13 + i * 17) % 60).padStart(2, '0')}`])), zaner, kvalita })
})
/** Skladba ako samostatná vec: v tabuľke, v rade aj v zozname. */
export interface Skladba { id: string; nazov: string; cas: string; s: number; album: Album; i: number }
export const skladby: Skladba[] = albumy.flatMap((x) => x.skladby.map(([nazov, cas], i) => { const [m, s] = cas.split(':'); return { id: `${x.id}-${i}`, nazov, cas, s: +m! * 60 + +s!, album: x, i } }))
export const skladba = (id: string) => skladby.find((x) => x.id === id)!
export const pocetSkladieb = (n: number) => `${n} ${n === 1 ? 'skladba' : n > 1 && n < 5 ? 'skladby' : 'skladieb'}`
export const pocetAlbumov = (n: number) => `${n} ${n === 1 ? 'album' : n > 1 && n < 5 ? 'albumy' : 'albumov'}`
export const minut = (z: Skladba[]) => Math.max(1, Math.round(z.reduce((n, x) => n + x.s, 0) / 60))
export const interpreti = [...new Set(albumy.map((x) => x.autor))].sort((x, y) => x.localeCompare(y, 'sk')).map((nazov) => ({ nazov, albumy: albumy.filter((x) => x.autor === nazov).sort((x, y) => y.rok - x.rok) }))

export interface Radio { id: string; nazov: string; krajina: 'Slovensko' | 'Česko' | 'Svet'; temy: string[]; hra: string; farba: string; kvalita: string; znaky: string }
/* názov | krajina | témy | čo hrá | farba | kvalita | znaky */
export const radia: Radio[] = `Rádio Lipka|Slovensko|Hity,Správy|Jarné ráno – Skupina Vietor|#34793a|AAC 192|
Rádio Čajka|Slovensko|Hity|Papierové lode – Hana Brezová|#1f7a8c|MP3 192|
Rádio Sonáta|Slovensko|Vážna hudba|Kvarteto č. 3 – Jaseň|#9a6a3a|AAC 160|verejnoprávne, bez reklám
Rádio Dolina|Slovensko|Ľudová|Piesne z kopcov – Podhorie|#7c6a1c|MP3 128|
Rádio Breza|Slovensko|Správy,Slovo|Popoludnie s hosťom|#4a6b3c|AAC 128|verejnoprávne
Rádio Bublinka|Slovensko|Pre deti|Pesničky pod perinu – Teta Nota|#ae5320|MP3 128|bez reklám
Nočný vlak|Slovensko|Jazz,Na pokoj|Medzi stanicami – Trio Lampáš|#4458b8|AAC 256|bez reklám
Rádio Iskra|Slovensko|Rock|Drôty – Mesto Dva|#b0486f|MP3 192|
Praha Vlny|Česko|Slovo|Čtení na pokračování|#c2405f|AAC 160|verejnoprávne, bez reklám
Rádio Javor|Česko|Hity|Krátka noc – Severák|#a3421f|AAC 192|
Rádio Moldau|Česko|Vážna hudba|Vltava – živý záznam|#2f5f9e|FLAC|verejnoprávne, bez reklám
Klub Jazz|Česko|Jazz|Vlak do mora – Kaviareň 8|#6a4a9c|AAC 256|bez reklám
Rádio Zpráva|Česko|Správy|Publicistika|#5a6472|AAC 128|verejnoprávne
Elektráreň|Česko|Elektronická|Kvety pre strojovňu – Elektra Malina|#7d4bb0|MP3 320|
Rádio Pohádka|Česko|Pre deti|Medvědí pohádky|#b3541e|AAC 128|bez reklám
Fjord FM|Svet|Na pokoj|Ľadové ticho – Severák|#2b7480|AAC 256|bez reklám, podporujú poslucháči
Radio Orbit|Svet|Na pokoj,Elektronická|Štvrtá planéta – Kapitán Kozmos|#3d4f8f|AAC 256|bez reklám, podporujú poslucháči
Radio Karawane|Svet|Svetová|Púštne rádio – Karavána|#9c5a24|MP3 192|
Classic Harbour|Svet|Vážna hudba|Nokturno|#7a4e2f|FLAC|bez reklám
Blue Cellar|Svet|Jazz,Blues|Kominárske blues – Ľudo Komín|#2f5596|MP3 256|`.split('\n').map((x, i) => { const [nazov, krajina, temy, hra, farba, kvalita, znaky] = x.split('|') as string[]; return { id: `r${i}`, nazov: nazov!, krajina: krajina as Radio['krajina'], temy: temy!.split(','), hra: hra!, farba: farba!, kvalita: kvalita!, znaky: znaky! } })

/* ---- sťahovanie ---- */
export interface Uloha { id: number; nazov: string; pod: string; stav: 'stahuje' | 'caka' | 'hotove' | 'pauza'; p: number; gb: number; rychlost: number; scena: Scena; paleta: Paleta; stopy: [string, boolean][] }
export const ulohy: Uloha[] = [
  { id: 1, nazov: 'Posledný maják', pod: 'Film, 2026 · 4K HDR10', stav: 'stahuje', p: 0.68, gb: 14.2, rychlost: 11.4, scena: 'majak', paleta: P.noc!, stopy: [['Slovenský dabing 5.1', true], ['Český dabing 5.1', true], ['Pôvodný zvuk 7.1', true], ['Zvukový opis', false], ['Slovenské titulky', true], ['České titulky', true]] },
  { id: 2, nazov: 'Orchidárium (3)', pod: 'Z archívu stanice Orbis · 26. 12. 19:00', stav: 'stahuje', p: 0.24, gb: 2.6, rychlost: 6.1, scena: 'kvet', paleta: P.orchidea!, stopy: [['Český zvuk', true], ['Pôvodný zvuk', true], ['Slovenské titulky', true]] },
  { id: 3, nazov: 'Severná linka, 2. séria', pod: '8 dielov · 1080p', stav: 'caka', p: 0, gb: 18.9, rychlost: 0, scena: 'vlak', paleta: P.zora!, stopy: [['Slovenský dabing 5.1', true], ['Pôvodný zvuk 5.1', true], ['Slovenské titulky', true]] },
  { id: 4, nazov: 'Kde spí ľad', pod: 'Dokument, 2026 · 4K HDR10', stav: 'hotove', p: 1, gb: 9.8, rychlost: 0, scena: 'lad', paleta: P.lad!, stopy: [['Slovenský komentár', true], ['Pôvodný zvuk', true], ['Slovenské titulky', true]] },
  { id: 5, nazov: 'Klub hudby', pod: 'Z archívu stanice Fatra 2 · 25. 12. 21:30', stav: 'hotove', p: 1, gb: 1.9, rychlost: 0, scena: 'dazd', paleta: P.ruza!, stopy: [['Slovenský zvuk', true]] },
]

/* ---- témy, hodnotenie a reklamy relácií (v návrhu odhadnuté z názvu; v programe ich dá motor) ---- */
const PODLA_ZANRU: [RegExp, string][] = [[/Komédia/, 'Komédie'], [/Krimi|Triler|Myst/, 'Krimi a detektívky'], [/Rozprávka/, 'Rozprávky'], [/Dokument/, 'Dokumenty'], [/Historický/, 'Umelecké a klubové']]
export const TEMY = ['Celovečerné filmy', 'Komédie', 'Krimi a detektívky', 'Umelecké a klubové', 'Rozprávky', 'Pre deti', 'Dokumenty', 'Ostatné seriály', 'Šport', 'Správy', 'Zábava']
const cistyNazov = (r: Relacia) => r.nazov.replace(/ \(.*\)$/, '')
export function temyRelacie(r: Relacia): string[] {
  const t = tituly.find((x) => x.nazov === cistyNazov(r)), z = t ? PODLA_ZANRU.filter(([v]) => v.test(t.zaner.join())).map((x) => x[1]) : r.druh === 'film' ? [['Komédie'], ['Krimi a detektívky'], [], ['Umelecké a klubové']][znak(r.nazov) % 4]! : r.druh === 'serial' && /Detektív/.test(r.nazov) ? ['Krimi a detektívky'] : []
  const zaklad: Record<Druh, string> = { film: 'Celovečerné filmy', serial: z.length ? '' : 'Ostatné seriály', dokument: 'Dokumenty', sport: 'Šport', deti: /ozpráv/.test(r.nazov) ? 'Rozprávky' : 'Pre deti', sprava: 'Správy', zabava: 'Zábava' }
  return [...new Set([zaklad[r.druh], ...z])].filter(Boolean)
}
export const hodnotenieRelacie = (r: Relacia) => tituly.find((x) => x.nazov === cistyNazov(r))?.hodnotenie ?? (['film', 'serial', 'dokument'].includes(r.druh) ? 5.8 + (znak(r.nazov) % 30) / 10 : undefined)
export const krajinaRelacie = (r: Relacia) => { const t = tituly.find((x) => x.nazov === cistyNazov(r)); return t ? podrobnosti(t).krajina : KRAJINY[znak(r.nazov) % KRAJINY.length]! }
export const titulRelacie = cistyNazov
/** Odhad reklám v minútach; verejnoprávne a detské programy ich nemajú. */
export const reklamy = (s: Stanica, r: Relacia) => (/^Fatra|^Vltava/.test(s.nazov) || r.druh === 'deti' || r.do - r.od < 45 ? 0 : Math.round((r.do - r.od) * 0.16))
