import type { MenoIkony } from '../Ikona.svelte'
import type { OtvoritAkcie } from '../otvorit/otvorit'
/* Čo potrebuje ovládanie prehrávača vedieť. Návrh to skladá z vymyslených údajov, program zo stavu motora; ovládanie je jedno.
   Čo v modeli chýba, sa neukáže: tlačidlo bez činnosti tu nemá čo robiť. */
export type Bocne = '' | 'stopy' | 'zoznam' | 'nastavenia' | 'klavesy' | 'udaje'
export interface StopaP { id: string; text: string; /** formát, len cudzie vety */ pod?: string; je: boolean; vyber: () => void }
export interface VolbaP { id: string; nazov: string; moznosti: { id: string; text: string }[]; vybrane: string; zmen: (id: string) => void }
/** Zapnúť alebo vypnúť; `kde` je panel Zvuk a titulky alebo Nastavenia prehrávania. */
export interface PrepinacP { id: string; nazov: string; opis: string; je: boolean; zmen: (ano: boolean) => void; kde: 'zvuk' | 'obraz' }
export interface KrokP { nazov: string; text: string; zmen: (o: number) => void }
export interface TitulokP { text: string; hore?: boolean; kurziva?: boolean }
export interface OsP {
  /** poloha 0 až 1 */ p: number; /** pokiaľ sa vysielanie zatiaľ dostalo; ďalej sa posunúť nedá */ zivy?: number; lavy: string; pravy: string; /** celá dĺžka do lišty dole */ spolu?: string; cas: (x: number) => string
  /** značky na osi; prvá je začiatok */ kapitoly: { x: number; nazov: string }[]; /** bez neho sa len ukazuje */ posun?: (x: number) => void
}
export interface VedlaP { text: string; urob: () => void }
export interface ModelPrehravaca {
  nadpis: string; pod: string; /** to isté do lišty dole */ podKratko?: string; bezi: boolean; prepni: () => void
  stav: 'hra' | 'nacitava' | 'chyba'; /** čo sa práve načítava */ caka: string
  chyba?: { nadpis: string; text: string; kresba?: string; znova?: () => void; dalsia?: VedlaP }
  os?: OsP; /** o koľko sekúnd; `vpred` chýba, keď ďalej ešte nič nie je */ skok?: { spat: () => void; vpred?: () => void }
  predosly?: VedlaP; dalsi?: VedlaP
  /** bez neho 100; nad 100 sa zvuk zosilňuje */ maxHlasitost?: number
  hlasitost: number; ticho: boolean; zmenHlasitost: (n: number) => void; stis: () => void
  /** živé vysielanie */ nazivo?: { text: string; je: boolean; urob?: () => void; potom?: string }; /** poznámka pri hlasitosti, napríklad rýchlosť */ navyse?: string
  /** chvíľu po pokračovaní od zapamätaného miesta */ odZaciatku?: () => void
  uvod?: () => void; /** karta na konci dielu; bez odpočtu sa ďalší diel sám nepustí */ dalsiDiel?: { nazov: string; odpocet: number | null; pust: () => void; ostan: { text: string; urob: () => void } }
  zvuky: StopaP[]; titulky: StopaP[]; kroky: KrokP[]; prepinace?: PrepinacP[]; /** kam ide zvuk; `null` = ešte sa zisťuje */ vystupy?: { z: StopaP[] | null; otvor: () => void }; poznamka?: string; volby: VolbaP[]; titulok: TitulokP[]; /** v percentách */ velkostTitulkov: number
  /** čo je v paneli zoznamu */ zoznam?: { nadpis: string; tlacidlo: string }; /** riadky okna Údaje; `null` = ešte neprišli */ udaje?: { riadky: [string, string][] | null; otvor: () => void }
  /** vlastný súbor, priečinok alebo adresa */ otvorit?: OtvoritAkcie
  /** späť na poslednú stanicu alebo film */ spat?: { nazov: string; ikona: MenoIkony; urob: () => void }
  cela?: { je: boolean; prepni: () => void }; vlastneOkno?: () => void; zmensi: () => void
}
