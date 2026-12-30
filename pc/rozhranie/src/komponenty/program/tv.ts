import type { MenoIkony } from '../Ikona.svelte'
/* Čo potrebuje TV program vedieť. Návrh to skladá z vymyslených staníc, program zo skutočných; stránka je jedna. */
export type DruhTv = 'film' | 'serial' | 'sprava' | 'sport' | 'deti' | 'dokument' | 'zabava'
export const DRUHY: [DruhTv, string, string][] = [['film', 'Filmy', 'film'], ['serial', 'Seriály', 'seriál'], ['dokument', 'Dokumenty', 'dokument'], ['sport', 'Šport', 'šport'], ['deti', 'Pre deti', 'pre deti'], ['sprava', 'Spravodajstvo', 'spravodajstvo'], ['zabava', 'Zábava', 'zábava']]
export const slovo = Object.fromEntries(DRUHY.map(([d, , s]) => [d, s])) as Record<DruhTv, string>
/** Deň je rozdelený na pásy, aby sa dala porovnať rovnaká časť dňa na všetkých staniciach. Poradie je poradie času. */
export const PASY = [{ id: 'skor', nazov: 'Skôr dnes' }, { id: 'teraz', nazov: 'Práve beží' }, { id: 'dopoludnia', nazov: 'Dopoludnia' }, { id: 'popoludni', nazov: 'Popoludní' }, { id: 'vecer', nazov: 'Večer' }, { id: 'neskoro', nazov: 'Neskoro večer' }, { id: 'noc', nazov: 'V noci' }] as const
export type Pas = (typeof PASY)[number]['id']
/** Pás podľa miestnej hodiny začiatku. */
export const pasHodiny = (h: number): Pas => (h < 5 ? 'noc' : h < 12 ? 'dopoludnia' : h < 17 ? 'popoludni' : h < 22 ? 'vecer' : 'neskoro')

export interface StanicaTv { id: string; nazov: string; skratka: string; farba: string; logo?: string; pod: string; skupina: string; /** koľko dní dozadu; `null` = o archíve sa nehovorí (bez IPTV) */ archiv: number | null }
export interface RelaciaTv {
  id: string; s: StanicaTv; od: number; do: number; cas: string; casDo: string; pas: Pas; teraz: boolean; bolo: boolean; /** koľko z nej už prešlo, 0 až 1 */ cast: number
  /** „beží do 21:00“, „bolo 18:30“, „dnes 22:10“ */ kedy: string
  nazov: string; /** názov bez čísla dielu; podľa neho sa v Témach spájajú opakovania */ titul: string
  druh: DruhTv | null; trvanie: string; popis: string; hodnotenie?: number; temy: string[]; forma: string; krajiny: string[]
  /** krátka výplň (žrebovanie, teleshopping): jeden tichý riadok, v Témach nie je */ drobna: boolean
}
export interface ZnakTv { ikona: MenoIkony; text: string; trieda?: 'poz' | 'mas' }
export interface ZostavaTv { id: string; nazov: string; relacie: { r: RelaciaTv; preco: string }[] }
export interface ModelTv {
  /** čo je otvorené (skupina, hľadanie); po zmene sa začína od prvej stanice */ kluc: string
  den: string
  stanice: StanicaTv[]
  /** `null` = program stanice ešte neprišiel */ relacie: (s: StanicaTv) => RelaciaTv[] | null
  /** ktoré stanice treba mať; pýta sa len na ne */ vidno?: (id: string[]) => void
  /** koľko staníc naraz unesú Témy a Zoznam */ strop: number
  temy: string[]; krajiny: string[]; zostavy: ZostavaTv[]
  rezim: boolean; ozn: (r: RelaciaTv) => boolean; /** prečo sa nedá označiť; prázdne = dá sa */ neda: (r: RelaciaTv) => string; oznac: (r: RelaciaTv) => void
  znaky: (r: RelaciaTv) => ZnakTv[]; videna: (r: RelaciaTv) => boolean
  hrajStanicu?: (s: StanicaTv) => void
  ano: { farby: boolean; skoncene: boolean; hodnotenie: boolean; kresby: boolean }
}
/** Čo dostane každé zobrazenie. */
export interface VlastnostiTv { m: ModelTv; druh: DruhTv | null; dni: import('svelte').Snippet; druhy: import('svelte').Snippet; vyb: string; klik: (r: RelaciaTv, e: MouseEvent) => void; zavri: () => void }

/** Čo na stanici beží a čo je potom; stačí na zoznam staníc. */
export interface UsekTv { od: number; do: number; cas: string; casDo: string; nazov: string; cast: number }
export interface PraveTv { teraz: UsekTv | null; dalej: UsekTv | null; nacitava?: boolean }
/** Prehrávač v paneli Živej TV. Bez neho sa stanica len ukazuje. */
export interface PrehravacTv { /** stanica, ktorá hrá v paneli */ hra: string | null; bezi: boolean; hraj: (s: StanicaTv, cele: boolean) => void; prepni: () => void; zvacsi: () => void
  /** namiesto „Prehráva sa“, keď sa pripája alebo nehrá */ text?: string; /** obraz je pod stránkou; povie motoru, kde má byť */ miesto?: import('svelte/action').Action<HTMLElement> }
