/** Spojenie s motorom okna zberača (`aplikacia/zberac-okno`). V okne cez Tauri, na skúšanie cez miestny server
 *  (`cargo run -p orchidea-zberac-okno --features ukazky --example zberac_server`). Kľúče idú len smerom do motora. */
interface Tauri { core: { invoke<T>(prikaz: string, v?: Record<string, unknown>): Promise<T> } }
const tauri = (window as unknown as { __TAURI__?: Tauri }).__TAURI__

/** Vždy znak a slovo, farba je len navyše. */
export type Znacka = 'ok' | 'pracuje' | 'pozor' | 'zasah' | 'vypnuta' | 'neozyva' | 'info' | 'bodka'
export interface Karticka { c: number; nazov: string; popis: string | null; server: boolean; stav: Znacka; slovo: string; tep: number | null; co: string; ver: string }
export interface Stav {
  cas: string; datum: string; hodiny: string; spojenie: { dobre: boolean; text: string }; oznam: { nadpis: string; text: string } | null
  /** koľko vecí treba urobiť */ treba: number; /** číslo servera zberača */ server: number | null; krabicky: Karticka[]
}
export interface Fakt { co: string; znak: Znacka | null; hodnota: string; pozn: string | null }
export interface Znamka { text: string; farba: Znacka | null }
/** `**text**` je zvýraznený */
export interface Tlacidlo { text: string; urob: 'krabicka' | 'nepouzivam' | 'instaluj' | 'spusti'; c: number | null; hlavne: boolean }
export interface Uloha { nadpis: string; text: string; tlacidla: Tlacidlo[] }
export interface Pocasie { cas: string; stare: boolean; ikona: 'slnko' | 'sneh' | 'oblak'; teplota: string | null; text: string; detail: string; dni: { den: string; text: string; teploty: string }[] }
export interface Prehlad { nadpis: string; veta: string; treba: Uloha[]; vediet: Uloha[]; dnes: { cislo: string; text: string }[]; pocasie: Pocasie | null; sprava: { kedy: string | null; riadky: string[] } | null }
export interface RiadokMerania { c: number; znamka: Znamka | null; tmax?: number | null; hevc?: number | null; preco?: string; kedy?: string }
export interface Merania { /** `null` = ešte žiadne dokončené meranie */ riadky: RiadokMerania[] | null; statistika: { c: number; spolu: number; dnes: number; dokoncenych: number; miesto: string }[]; teraz: { znak: Znacka | null; nadpis: string; text: string }[] }
type PoDnoch = { c: number; body: (number | null)[] }[]
export interface Grafy {
  dni: string[]; /** [minúta merania, °C] */ teplota: { c: number; body: [number, number][] }[]; najvyssia: PoDnoch
  hevc: { verzie: string[]; nazvy: string[]; rady: PoDnoch }; aktivita: { rady: PoDnoch; aktualizacie: number[] }
}
export interface Aktualizacia { c: number; kedy: string; na: string; detail: string; znak: Znacka; text: string }
interface Karta { text: string; pozn: string }
export interface Server { praca: string | null; zlepsit: string[]; cinnosti: { co: string; podiel: number }[]; spolu: string; fakty: Fakt[]; /** [hodiny voči teraz, procesor %, °C, kB/min] */ graf: [number, number, number | null, number][] }
export interface Krabicka {
  krabicka: Karticka; oznam: { druh: '' | 'cerveny' | 'sivy'; znak: Znacka; nadpis: string; text: string } | null
  karty: { teraz: boolean; teplota: number | null; verzia: Karta | null; ozvala: Karta | null; posledna: Karta | null }
  /** `null` pri serveri */ nepouzivana: boolean | null
  hra: { nadpis: string; meta: string; fakty: Fakt[] } | null; rychlost: Fakt[] | null
  meranie: { znamka: Znamka | null; meta: string; preco: string; fakty: Fakt[]; zaznam: boolean } | null
  iskra: { dni: string[]; body: (number | null)[] } | null; server: Server | { praca: null } | null; aktualizacie: Aktualizacia[]
}
export interface Aktualizacie {
  krabicky: { c: number; verzia: string | null; znak: Znacka; text: string }[]; pocet: string | null; pozn: string; pocitac: { fakty: Fakt[]; nova: string | null }
  posledne: Aktualizacia[]; karty: { kedy: string; disk: string; meno: string | null; pozn: string; stav: { znak: Znacka; text: string } | null }[]; obrazy: Fakt[] | null
}
export interface Dennik { riadky: { den: string; cas: string; c: number | null; znak: Znacka; text: string; vyvoj: boolean; kolkokrat: number }[]; prazdny: boolean; bez_krabiciek: boolean; pozn: string }
export interface Nastavenia { sledovanie: { adresa: string | null; nastavena: boolean; tmdb: boolean }; priecinok: string; volne: string | null; obec: string | null; limity: string[]; zberac: { bezi: boolean; rozumie: boolean } }
export interface Stranky { prehlad: Prehlad; merania: Merania; grafy: Grafy | null; aktualizacie: Aktualizacie; dennik: Dennik; krabicka: Krabicka | null; nastavenia: null }
export type Strana = keyof Stranky
export interface Odpoved { stav: Stav | null; obsah: unknown; svetla: boolean; znacka: string }

/** Príkaz motora; chyba je text pre človeka. */
export async function prikaz<T = null>(meno: string, v: Record<string, unknown> = {}): Promise<T> {
  const text = JSON.stringify({ prikaz: meno, ...v })
  const o = JSON.parse(tauri ? await tauri.core.invoke<string>('zberac', { prikaz: text }) : await (await fetch(`/zberac${location.search}`, { method: 'POST', body: text })).text()) as { ok?: T; chyba?: string }
  if (o.chyba !== undefined) throw new Error(o.chyba)
  return o.ok as T
}
