import { trvanie } from '../lib/slovnik'
import { naOznam, pocuvaj, prikaz, type Co, type Kategoria, type Program, type Relacia, type Stahovanie, type Stanica, type Stav, type StiahnutySubor, type KnTitul, type VKinovni, type VodTitul, type Zostava } from './most'
import { spracuj } from './stranky'

/** Časti programu: karta navrchu a jej stránky v ponuke vľavo. IPTV (Televízia) a Kinovna sú oddelené, každá má vlastné
    Filmy a Seriály a človek môže mať len jednu z nich. Nová časť (Domov, Kinovna, LÝRA, Tvorba) je tu jeden záznam;
    pribudne, až keď je hotová. */
/* Stránka: označenie, názov, ikona a nadpis skupiny v ponuke. */
export const CASTI = [
  { id: 'tv', text: 'Televízia', ikona: 'ziva', stranky: [
    ['ziva', 'Živá TV', 'ziva', ''], ['program', 'TV program', 'program', ''], ['filmy', 'Filmy', 'film', ''], ['serialy', 'Seriály', 'serial', ''],
    ['oblubene', 'Obľúbené', 'hviezda', 'Moje'], ['pozriet', 'Na zhliadnutie', 'oko', 'Moje'], ['historia', 'História', 'archiv', 'Moje'],
  ] },
  { id: 'kinovna', text: 'Kinovna', ikona: 'film', stranky: [
    ['prehlad', 'Prehľad', 'mriezka', ''], ['knfilmy', 'Filmy', 'film', ''], ['knserialy', 'Seriály', 'serial', ''], ['knnahodny', 'Náhodný výber', 'kocka', ''],
    ['knrozpozerane', 'Rozpozerané', 'archiv', 'Moje'], ['knoblubene', 'Obľúbené', 'hviezda', 'Moje'], ['knchcem', 'Chcem vidieť', 'zalozka', 'Moje'], ['knzoznamy', 'Moje zoznamy', 'zoznam', 'Moje'],
  ] },
  { id: 'lyra', text: 'LÝRA', ikona: 'hudba', stranky: [
    ['lyalbumy', 'Albumy', 'album', ''], ['lyinterpreti', 'Interpreti', 'osoba', ''], ['lyskladby', 'Skladby', 'hudba', ''], ['lyradia', 'Rádiá', 'radio', ''],
    ['lyoblubene', 'Obľúbené', 'hviezda', 'Moje'], ['lynaposledy', 'Naposledy hrané', 'archiv', 'Moje'], ['lyzoznamy', 'Zoznamy skladieb', 'zoznam', 'Moje'],
  ] },
] as const
type Cast = (typeof CASTI)[number]
export type Stranka = Cast['stranky'][number][0] | 'mojprogram' | 'hladat' | 'knhladat' | 'lyhladat' | 'stahovanie' | 'nastavenia'
export const castStranky = (s: Stranka) => CASTI.find((c) => c.stranky.some(([id]) => id === s) || (c.id === 'tv' ? s === 'mojprogram' || s === 'hladat' : s === (c.id === 'kinovna' ? 'knhladat' : 'lyhladat')))
/** Karty navrchu. V testovacom režime sa Kinovna ani hudba pripojiť nedajú, preto tam ich karty nie sú. */
export const casti = () => (app.stav?.testovaci ? CASTI.filter((c) => c.id === 'tv') : [...CASTI])
export type Rezim = 'auto' | 'den' | 'noc'
export const pamat = { citaj(k: string) { try { return localStorage.getItem(k) } catch { return null } }, pis(k: string, h: string) { try { localStorage.setItem(k, h) } catch { /* bez pamäte platí do zatvorenia */ } } }

export const app = $state({
  stranka: 'program' as Stranka,
  stav: null as Stav | null,
  stanice: [] as Stanica[],
  kategorie: [] as Kategoria[],
  loga: {} as Record<string, string>,
  stahovanie: null as Stahovanie | null,
  stiahnute: [] as StiahnutySubor[],
  /** záložka v Sťahovaní */
  zalozka: 'caka' as 'caka' | 'hotove',
  odporucania: [] as Zostava[],
  /** deň programu voči dnešku a stanice, ktoré sú práve vidieť */
  den: 0,
  viditelne: [] as string[],
  skupina: null as string | null,
  /** text hľadania v ponuke vľavo, každá časť má svoj */
  hladane: { tv: '', kinovna: '', lyra: '' },
  /** Stĺpce, Témy, Zoznam alebo Tipy */
  zobrazenie: pamat.citaj('zobrazenie') ?? 'stlpce',
  sprava: '',
  /** prehrávač je cez celé okno; inak je obraz v rohu, v Živej TV vpravo, alebo len v lište dole */
  velky: false,
  okienko: true,
  /** otvorený film alebo seriál */
  titul: null as VodTitul | KnTitul | null,
  /** otvorený zoznam v Mojich zoznamoch Kinovny */
  knZoznam: null as { id: string; nazov: string } | null,
  /** otvorený album, interpret alebo zoznam skladieb v LÝRE */
  lyra: null as { druh: 'album' | 'interpret' | 'zoznam'; kluc: string } | null,
  /** rad skladieb nad lištou dole */
  radVidno: false,
  /** divák bez IPTV si otvoril prihlásenie */
  prihlasenie: false,
  rezim: (pamat.citaj('rezim') ?? 'den') as Rezim,
  tema: pamat.citaj('tema') ?? 'phalaenopsis',
})
export function vzhlad(z: Partial<{ rezim: Rezim; tema: string }>) {
  Object.assign(app, z)
  for (const [k, h] of Object.entries(z)) pamat.pis(k, h)
}

let casovac: ReturnType<typeof setTimeout>
export function oznam(t: string) {
  app.sprava = t
  clearTimeout(casovac)
  casovac = setTimeout(() => (app.sprava = ''), Math.max(3500, t.length * 70))
}
naOznam(oznam)
/** Motor prejde na vymyslené údaje alebo späť; stránka sa potom načíta celá odznova. */
export async function testovaciRezim(ano: boolean) {
  try {
    await prikaz('testovaci_rezim', { ano })
    location.reload()
  } catch (e) { oznam((e as Error).message) }
}
/** Príkaz, ktorého chybu treba len ukázať. */
export async function urob(meno: string, v: Record<string, unknown> = {}) {
  try {
    await prikaz(meno, v)
  } catch (e) {
    oznam((e as Error).message)
  }
  await obnov()
}

export async function obnovStanice() {
  const s = await prikaz<{ kategorie: Kategoria[]; stanice: Stanica[] }>('stanice')
  app.stanice = s.stanice
  app.kategorie = s.kategorie
  if (mojeCaka) zorad(mojeCaka)
}
/* Môj program: zmenu je vidieť hneď, programu sa pošle, až keď človek chvíľu nič nepresúva. */
let mojeCaka: string[] | null = null, ulozNeskor: ReturnType<typeof setTimeout>
function zorad(kluce: string[]) {
  const p = new Map(kluce.map((k, i) => [k, i]))
  for (const s of app.stanice) { const i = p.get(s.kluc); s.oblubena = i !== undefined; s.poradie = i ?? null }
}
export function zmenMoje(kluce: string[]) {
  mojeCaka = kluce
  zorad(kluce)
  clearTimeout(ulozNeskor)
  ulozNeskor = setTimeout(async () => { await urob('moj_program', { stanice: kluce }); if (mojeCaka === kluce) mojeCaka = null }, 500)
}
/** Program staníc jedného dňa. Pýta sa len na tie, ktoré práve treba; ostatné ostanú, ako prišli naposledy. */
class Plan {
  den = $state(0)
  stanice = $state.raw(new Map<string, Relacia[]>())
  prijmi(den: number, p: Program) {
    const m = this.den === den ? new Map(this.stanice) : new Map<string, Relacia[]>()
    this.den = den
    for (const s of p.stanice) if (s.relacie) m.set(s.kluc, s.relacie)
    this.stanice = m
  }
  zabudni() { this.stanice = new Map() }
}
export const plan = new Plan()
async function obnovProgram() {
  const stanice = app.viditelne, den = app.den
  if (!stanice.length) return
  const p = await prikaz<Program>('program', { stanice, den })
  // medzitým sa vybral iný deň alebo iné stanice – starú odpoveď zahodiť
  if (den === app.den && stanice === app.viditelne) plan.prijmi(den, p)
  await nacitajLoga(stanice)
}
export async function nacitajLoga(kluce: string[]) {
  const chybaju = app.stanice.filter((s) => s.logo && !app.loga[s.kluc] && kluce.includes(s.kluc)).map((s) => s.kluc)
  if (chybaju.length) Object.assign(app.loga, await prikaz<Record<string, string>>('loga', { stanice: chybaju }))
}
/** Čo načítať pri každom obnovení, nech je otvorená ktorákoľvek stránka (prehrávač). */
export const obnovVzdy: (() => Promise<void>)[] = []
/** Čo má stránka navyše načítať pri každom obnovení, kým je otvorená. */
export const obnovStranky: Partial<Record<Stranka, () => Promise<void>>> = {
  stahovanie: async () => { app.stiahnute = await prikaz<StiahnutySubor[]>('stiahnute') },
}
/** Kedy prišiel posledný `stav`; hodiny sa odvtedy dopočítajú. */
export const stavPrisiel = { kedy: 0 }
let bezi: Promise<void> | null = null, znova = false
/** Načíta, čo je na obrazovke. Súbežné volania sa zlejú do jedného ďalšieho. */
export function obnov(): Promise<void> {
  if (bezi) {
    znova = true
    return bezi
  }
  bezi = (async () => {
    do {
      znova = false
      try {
        app.stav = await prikaz<Stav>('stav')
        stavPrisiel.kedy = performance.now()
        const zdroj = `${app.stav.server} ${app.stav.moje_stanice}`
        if (app.stav.stanice && (!app.stanice.length || nacitane !== zdroj)) {
          if (nacitane.split(' ')[0] !== app.stav.server) plan.zabudni()
          nacitane = zdroj
          await obnovStanice()
        } else if (!app.stav.stanice) app.stanice = []
        if (app.stav.ucet) app.prihlasenie = false
        else void spracuj(app.stav.stranky).catch((e: Error) => oznam(e.message))
        app.stahovanie = await prikaz<Stahovanie>('stahovanie')
        if (app.stranka === 'program') {
          app.odporucania = (await prikaz<{ zostavy: Zostava[] }>('odporucania')).zostavy
          await obnovProgram()
        }
        await obnovStranky[app.stranka]?.()
        for (const f of obnovVzdy) await f()
      } catch (e) {
        oznam((e as Error).message)
      }
    } while (znova)
    bezi = null
  })()
  return bezi
}
/** Každá časť si pamätá stránku, na ktorej v nej človek skončil. */
const naposledy: Partial<Record<Cast['id'], Stranka>> = {}
/** Iná stránka tej istej časti hľadanie zmaže; zo Sťahovania a Nastavení sa dá k výsledkom vrátiť. */
export function chod(s: Stranka) {
  const c = castStranky(app.stranka), nova = castStranky(s)
  if (s !== 'hladat' && s !== 'knhladat' && s !== 'lyhladat' && nova) app.hladane[nova.id] = ''
  if (c) naposledy[c.id] = app.stranka
  Object.assign(app, { stranka: s, titul: null, knZoznam: null, lyra: null, velky: false })
  void obnov()
}
/** Karta navrchu; druhý klik na otvorenú kartu ide na jej začiatok. */
export function otvorCast(c: Cast) {
  const predtym = castStranky(app.stranka)
  if (predtym) naposledy[predtym.id] = app.stranka
  const zaciatok = c.stranky[0][0]
  if (castStranky(app.stranka) === c) { if (app.velky) app.velky = false; else chod(zaciatok) }
  else { Object.assign(app, { stranka: naposledy[c.id] ?? zaciatok, velky: false }); void obnov() }
}
/** účet a moje stanice, pre ktoré je načítaný zoznam staníc */
let nacitane = ''
export const spusti = () => { void obnov(); void pocuvaj(() => void obnov()) }

/* Čas a texty. Miestny čas počíta program (pasmo_min), nie prehliadač – rovnaký je potom všade. */
const posun = (t: number) => new Date((t + (app.stav?.pasmo_min ?? 0) * 60) * 1000)
export const hodiny = (t: number) => { const d = posun(t); return `${d.getUTCHours()}:${String(d.getUTCMinutes()).padStart(2, '0')}` }
const DNI = ['ne', 'po', 'ut', 'st', 'št', 'pi', 'so']
/** Deň voči dnešku: „Dnes“, „Včera“, „so 26. 12.“ */
export function menoDna(rozdiel: number): string {
  if (rozdiel === 0) return 'Dnes'
  if (rozdiel === -1) return 'Včera'
  if (rozdiel === 1) return 'Zajtra'
  const d = posun((app.stav?.teraz ?? 0) - 5 * 3600 + rozdiel * 86400)
  return `${DNI[d.getUTCDay()]} ${d.getUTCDate()}. ${d.getUTCMonth() + 1}.`
}
/** Po polnoci patrí relácia ešte k predošlému dňu programu. */
export const vNoci = (t: number) => (posun(t).getUTCHours() < 5 ? 'v noci ' : '')
export function kedy(t: number): string {
  const den = (x: number) => Math.floor((x + (app.stav?.pasmo_min ?? 0) * 60 - 5 * 3600) / 86400)
  const r = den(t) - den(app.stav?.teraz ?? t)
  return `${menoDna(r).replace(/^(Dnes|Včera|Zajtra)$/, (x) => x.toLowerCase())} ${vNoci(t)}${hodiny(t)}`
}
/** „Stanica · včera 20:00 · 1 h 30 min“ */
export const riadok = (c: Co) => [c.stanica, c.od ? kedy(c.od) : null, c.dlzka_s ? trvanie(Math.max(1, Math.round(c.dlzka_s / 60))) : null].filter(Boolean).join(' · ')
export const vKinovni = (k: VKinovni) => (k === 'serial' ? 'Seriál je v Kinovni' : 'Máš v Kinovni')
export const cisty = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase()
/** Stála farba podľa názvu, kým obrázok nie je. */
export const odtien = (m: string) => { let h = 0; for (const c of m) h = (h * 31 + c.codePointAt(0)!) % 360; return h }
