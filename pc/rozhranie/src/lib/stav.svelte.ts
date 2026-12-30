import { plynule } from './prechod'
import { tick } from 'svelte'
import { modulStranky, type Modul, type Stranka } from './moduly'
import type { Nalez } from '../komponenty/pocitac/pocitac'
import type { Paleta, Scena } from './scena'
import { VEREJNE, plati, type Tematicky } from './tematicke'
import { radia, skladba as skladbaId, stanice, diely, titul, tituly, ulohy, type Album, type Radio, type Stanica, type Titul, type Uloha } from './udaje'

export type { Modul, Stranka }
export type Rezim = 'auto' | 'den' | 'noc'
export interface Riadok { id: string; nazov: string; vidno: boolean }
export const cisty = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase()
const riadky = (...r: [string, string][]): Riadok[] => r.map(([id, nazov]) => ({ id, nazov, vidno: true }))
export interface Hra { druh: 'video' | 'tv' | 'hudba' | 'radio'; nazov: string; pod: string; titul?: Titul; stanica?: Stanica; album?: Album; radio?: Radio; skladba?: number; diel?: [number, number]; /** video z počítača alebo adresy; pri priečinku aj ostatné */ vlastne?: { odkial: string; z: Video[]; i: number } }
export interface Video { k: number; nazov: string; dlzka: string; od?: number }

/* Drobné voľby jedného počítača; bez pamäte platia do zatvorenia. */
const pamat = { citaj(k: string) { try { return localStorage.getItem(`navrh-${k}`) } catch { return null } }, pis(k: string, h: string) { try { localStorage.setItem(`navrh-${k}`, h) } catch { /* nič */ } } }

export const app = $state({
  uzke: false,
  stranka: 'domov' as Stranka,
  skupina: 'Všetky',
  detail: null as Titul | null,
  album: null as Album | null,
  hladanie: false,
  velky: false,
  hra: null as Hra | null,
  okienko: true,
  /** Plagát, z ktorého sa práve rozvíja detail. */
  prelet: '',
  posledne: {} as Partial<Record<'tv' | 'video', { hra: Hra; pozicia: number }>>,
  hra_bezi: true,
  pozicia: 0.18,
  hlasitost: 72,
  tema: 'phalaenopsis',
  rezim: 'den' as Rezim,
  /** Kategória filmov a seriálov z IPTV. */
  kategoria: { film: 'Všetky', serial: 'Všetky' } as Record<'film' | 'serial', string>,
  pripnute: ['Slovenské', 'České'] as string[],
  pohlad: (pamat.citaj('pohlad') ?? 'mriezka') as 'zoznam' | 'mriezka',
  /** Veľkosť staníc v percentách, spoločná pre mriežku aj zoznam. */
  velkost: Math.min(170, Math.max(80, +(pamat.citaj('velkost') ?? 100) || 100)),
  /** Text hľadania v ľavej ponuke; každý modul má svoj. */
  hladane: '',
  /** Relácie na zhliadnutie: stanica a začiatok. */
  pozriet: [] as { stanica: string; od: number }[],
  /** Pripojené zdroje: bez nich Domov a moduly ponúkajú pripojenie. */
  ucty: { iptv: true, kinovna: true, hudba: true },
  oblubeneTituly: ['linka', 'dazd', 'd13'] as string[],
  pozrete: tituly.filter((t) => t.videl).map((t) => t.id) as string[],
  zoznamy: [{ nazov: 'Na chalupu', tituly: ['hory', 'pole', 'd2', 'd15'] }, { nazov: 'S deťmi', tituly: ['pole', 'd6', 'd13', 'd23', 'hory'] }, { nazov: 'Severské', tituly: ['lad', 'd1', 'd7'] }],
  zoznam: null as string | null,
  /** Tematické zoznamy: verejné aj vlastné. Vypnuté jednotlivo sú v `vypnuteZoznamy`, celý blok vypína `ano.tematicke`. */
  tematicke: [...VEREJNE] as Tematicky[],
  tematicky: '',
  vypnuteZoznamy: [] as string[],
  /** Otvorený krok úkonu Urobiť tematický zoznam. */
  robim: '' as '' | 'udaje' | 'kontrola',
  /** Uverejniť zoznam pre všetkých smie len vlastník; ostatní túto voľbu nevidia. */
  vlastnik: true,
  riadkyDomova: riadky(['pokracovat', 'Pokračovať'], ['tv', 'Práve v televízii'], ['nove', 'Novinky'], ['tematicke', 'Tematické zoznamy'], ['hudba', 'Na počúvanie']),
  riadkyKinovne: riadky(['pokracovat', 'Pokračovať'], ['dalsie', 'Ďalšie diely'], ['filmy', 'Novo pridané filmy'], ['serialy', 'Novo pridané seriály'], ['chcem', 'Chcem vidieť'], ['tematicke', 'Tematické zoznamy']),
  /** Stav prehrávača v ukážke: obraz hrá, načítava sa, alebo zdroj neodpovedá. */
  video: 'hra' as 'hra' | 'nacitava' | 'chyba',
  /** Čo je v prehrávači otvorené vpravo. */
  bocne: '' as '' | 'stopy' | 'zoznam' | 'nastavenia' | 'klavesy' | 'udaje',
  rychlost: 1,
  /** Zvolené titulky; null = podľa pravidla (len k cudziemu zvuku). */
  titulky: null as number | null,
  /** Môj program: vlastné stanice v poradí, v akom ich človek chce. Hviezdička pri stanici mení ten istý zoznam. */
  mojProgram: ['fatra', 'luna', 'x17', 'orbis', 'vltava', 'dunaj', 'x23', 'arena'] as string[],
  /** Skupina staníc v TV programe; otvára sa Mojím programom. */
  skupinaProgramu: 'Môj program',
  zobrazenie: 'stlpce' as 'stlpce' | 'temy' | 'zoznam' | 'odporucane',
  /** Čo sa má ukazovať a robiť (Nastavenia, Čo zobraziť). Vypnuté sa ani nepočíta. */
  ano: { tv: true, kinovna: true, lyra: true, tvorba: true, temy: true, zoznam: true, farby: true, hodnotenie: true, reklamy: true, skoncene: true, videne: true, pripomenutia: true, kresby: true, uvitanie: true, pohyb: true, plagaty: true, svetlo: true, tematicke: true, interpreti: true, skladby: true, radia: true, ladenie: false, vizualizer: false, hlasitostVyrovnat: true, histra: false },
  chcem: ['orchidarium', 'hory'] as string[],
  sprava: '',
  /* ---- LÝRA ---- */
  interpret: null as string | null,
  zoznamS: null as string | null,
  oblubeneSkladby: ['polnoc-2', 'neon-0', 'a0-3', 'a4-1', 'zrno-4'] as string[],
  oblubeneAlbumy: ['polnoc', 'a6'] as string[],
  oblubeneRadia: ['r0', 'r6', 'r10'] as string[],
  naposledy: ['a9-2', 'polnoc-0', 'polnoc-1', 'ladove-3', 'a0-1', 'kvety-4', 'a4-0'] as string[],
  zoznamySkladieb: [{ nazov: 'Do auta', skladby: ['neon-0', 'neon-3', 'a5-1', 'a5-4', 'a1-0', 'a11-2'] }, { nazov: 'K opravovaniu písomiek', skladby: ['ladove-0', 'a8-2', 'a6-1', 'vysina-3'] }, { nazov: 'Nedeľné ráno', skladby: ['zrno-0', 'a2-2', 'polnoc-4', 'a9-0', 'dazdnik-1'] }],
  vlastneRadia: [] as Radio[],
  radVidno: false,
  /* ---- Otvoriť ---- */
  /** okno na adresu */ adresa: null as { text: string; skusa: boolean; chyba: string } | null,
  /** nad oknom sa niečo ťahá */ tahaSa: false,
  nahodneVidea: false,
  /** ponuka Otvoriť na Domove */ otvara: false,
  /* ---- Kontrola počítača ---- */
  kontrola: { bezi: false, nalezy: [] as Nalez[], zavrete: [] as string[] },
  hdrVonku: false, vyrovnat: false, orezat: false, vystup: 'predvoleny',
})

export const modul = () => modulStranky(app.stranka)
/** Zvislý posun obsahu; pri návrate do modulu sa obnoví. */
export const plocha: { el?: HTMLElement } = {}
const pamatModulov = new Map<Modul, { hladane: string; stranka: Stranka; detail: Titul | null; album: Album | null; y: number }>()
function zapamataj() {
  pamatModulov.set(modul(), { hladane: app.hladane, stranka: app.stranka, detail: app.detail, album: app.album, y: plocha.el?.scrollTop ?? 0 })
}
export const pohyb = { zapnuty: true }
export function prechod(zmen: () => void, y?: number) {
  const hotovo = async () => {
    zmen()
    await tick()
    if (y !== undefined) plocha.el?.scrollTo(0, y)
  }
  plynule(hotovo, pohyb.zapnuty && app.ano.pohyb)
}
export function zobraz(z: Partial<Pick<typeof app, 'pohlad' | 'velkost'>>) { Object.assign(app, z); for (const [k, h] of Object.entries(z)) pamat.pis(k, String(h)) }
export const zvacsi = (velky: boolean, okienko = app.okienko) => prechod(() => Object.assign(app, { velky, okienko }))
function ukaz(stranka: Stranka, detail: Titul | null, album: Album | null, y: number, navyse: Partial<typeof app> = {}) {
  prechod(() => Object.assign(app, { stranka, robim: '', detail, album, hladanie: false, velky: false, prelet: '', ...navyse }), y)
}
const odkialHladam: Partial<Record<Modul, Stranka>> = {}
/** Hľadanie z ľavej ponuky: výsledky sa ukážu hneď pri písaní, zmazanie vráti pôvodnú stránku. */
export function hladaj(text: string) {
  const m = modul(), vysledky: Stranka = m === 'kinovna' ? 'knhladat' : m === 'lyra' ? 'lyhladat' : 'tvhladat'
  app.hladane = text
  if (text.trim() && app.stranka !== vysledky) { odkialHladam[m] = app.stranka; Object.assign(app, { stranka: vysledky, detail: null, album: null }) }
  else if (text.trim()) Object.assign(app, { detail: null, album: null })
  else if (app.stranka === vysledky) app.stranka = odkialHladam[m] ?? (m === 'kinovna' ? 'prehlad' : m === 'lyra' ? 'hudba' : 'ziva')
}
/** `navyse` sa nastaví až s novou stránkou, aby stará počas prechodu ostala, aká bola. */
export function chod(s: Stranka, navyse?: Partial<typeof app>) {
  if (s !== 'tvhladat' && s !== 'knhladat' && s !== 'lyhladat') app.hladane = ''
  zapamataj()
  ukaz(s, null, null, 0, { interpret: null, zoznamS: null, ...navyse })
}
/** Tituly tematického zoznamu, ktoré v knižnici naozaj sú. */
export function titulyTematickeho(z: Tematicky): Titul[] {
  const id = z.z ? app.zoznamy.find((x) => x.nazov === z.z)?.tituly : z.tituly
  return tituly.filter((t) => (id ? id.includes(t.id) : t.zoznam === z.id))
}
/** Zoznamy v ponuke: dnes platia, nie sú vypnuté a majú aspoň jeden titul. Zlatý fond a Rozprávky sú vždy dole. */
export const platneZoznamy = () => (app.ano.tematicke ? app.tematicke.filter((z) => !app.vypnuteZoznamy.includes(z.id) && plati(z.kedy) && titulyTematickeho(z).length).sort((a, b) => +!!dole(a) - +!!dole(b)) : [])
const dole = (z: Tematicky) => !z.z && z.kedy.druh === 'stale'
/** Prepne modul a vráti ho presne tam, kde ostal. Druhé kliknutie na otvorený modul ide na jeho začiatok. */
export function prepni(m: Modul, prva: Stranka) {
  const bol = modul(), p = pamatModulov.get(m)
  zapamataj()
  app.hladane = m === bol ? (app.velky ? app.hladane : '') : (p?.hladane ?? '')
  if (m === bol && !app.velky) ukaz(prva, null, null, 0)
  else if (m === bol) ukaz(app.stranka, app.detail, app.album, plocha.el?.scrollTop ?? 0)
  else ukaz(p?.stranka ?? prva, p?.detail ?? null, p?.album ?? null, p?.y ?? 0)
}
let odkial = 0
/** Späť z detailu presne na miesto, z ktorého sa otvoril. */
export const spat = () => ukaz(app.stranka, null, null, odkial)
export const domaca = (t: Titul): Stranka => (t.zdroj === 'IPTV' ? (t.druh === 'film' ? 'tvfilmy' : 'tvserialy') : t.druh === 'film' ? 'filmy' : 'serialy')
export function otvor(t: Titul | string, vModule = false) {
  const x = typeof t === 'string' ? titul(t) : t
  if (vModule) { zapamataj(); app.hladane = '' }
  if (!app.detail) odkial = vModule ? 0 : (plocha.el?.scrollTop ?? 0)
  ukaz(vModule ? domaca(x) : app.stranka, x, app.album, 0)
}
export function hraj(h: Hra, velky = h.druh === 'video', pozicia = h.druh === 'video' ? (h.titul?.priebeh ?? 0.004) : h.druh === 'hudba' ? 0 : 1) {
  const zmen = () => {
    odloz()
    /* Zoznam staníc, dielov aj videí ostane otvorený, kým sa v ňom vyberá. */
    const bocne = velky && app.velky && app.bocne === 'zoznam' && app.hra?.druh === h.druh && !app.hra.vlastne === !h.vlastne ? 'zoznam' : ''
    Object.assign(app, { hra: h, hra_bezi: true, velky, hladanie: false, pozicia, video: 'hra', bocne, rychlost: 1, titulky: null })
  }
  if (h.druh === 'tv' || h.druh === 'video') prechod(zmen)
  else zmen()
}
function odloz() {
  const h = app.hra
  if (h?.druh === 'tv' || h?.druh === 'video') app.posledne[h.druh] = { hra: h, pozicia: app.pozicia }
}
/** Stanica ↔ film: posledná vec druhého druhu, na ktorú sa dá vrátiť jedným kliknutím. */
export const druha = () => (app.hra?.druh === 'tv' ? app.posledne.video : app.hra?.druh === 'video' ? app.posledne.tv : (app.posledne.video ?? app.posledne.tv))
export function prehod() {
  const d = druha()
  if (!d) return
  hraj(d.hra, app.velky, d.pozicia)
}
export const hrajTitul = (t: Titul, odZaciatku = false) =>
  t.druh === 'serial' ? hrajDiel(t, t.diel ? 2 : 1, t.diel ? 3 : 0, odZaciatku ? 0 : (t.priebeh ?? 0)) : hraj({ druh: 'video', nazov: t.nazov, pod: `${t.rok} · ${t.dlzka}`, titul: t }, true, odZaciatku ? 0.004 : (t.priebeh ?? 0.004))
/** Rad skladieb: čo hrá a čo príde potom. `k` je pôvodné poradie, podľa neho sa vráti po vypnutí náhodného poradia. */
export const fronta = $state({ z: [] as { k: number; id: string }[], i: 0, nahodne: false, opakovat: '' as '' | 'vsetko' | 'jednu' })
let kluc = 0
const doFronty = (ids: string[]) => ids.map((id) => ({ k: ++kluc, id }))
export function pustZFronty(i: number) {
  const s = skladbaId(fronta.z[i]!.id)
  fronta.i = i
  app.naposledy = [s.id, ...app.naposledy.filter((x) => x !== s.id)].slice(0, 40)
  hraj({ druh: 'hudba', nazov: s.nazov, pod: `${s.album.autor} · ${s.album.nazov}`, album: s.album, skladba: s.i }, app.velky && app.hra?.druh === 'hudba', 0)
}
function zamiesaj() {
  const z = fronta.z.splice(fronta.i + 1)
  for (let i = z.length - 1; i > 0; i--) { const j = Math.floor(Math.random() * (i + 1)); [z[i], z[j]] = [z[j]!, z[i]!] }
  fronta.z.push(...z)
}
export function hrajSkladby(ids: string[], i = 0) {
  fronta.z = doFronty(ids)
  if (fronta.nahodne) { fronta.z.unshift(...fronta.z.splice(i, 1)); fronta.i = 0; zamiesaj(); i = 0 }
  pustZFronty(i)
}
export function prepniNahodne() {
  fronta.nahodne = !fronta.nahodne
  if (fronta.nahodne) return zamiesaj()
  const hra = fronta.z[fronta.i]?.k
  fronta.z.sort((a, b) => a.k - b.k)
  fronta.i = Math.max(0, fronta.z.findIndex((x) => x.k === hra))
}
export function prepniOpakovat() { fronta.opakovat = fronta.opakovat === '' ? 'vsetko' : fronta.opakovat === 'vsetko' ? 'jednu' : '' }
/** Zaradí skladby hneď za práve hranú, alebo na koniec. Keď nič nehrá, začnú sa prehrávať. */
export function zarad(ids: string[], hned = false) {
  if (app.hra?.druh !== 'hudba' || !fronta.z.length) return hrajSkladby(ids)
  fronta.z.splice(hned ? fronta.i + 1 : fronta.z.length, 0, ...doFronty(ids))
  oznam(ids.length === 1 ? `${skladbaId(ids[0]!).nazov}: ${hned ? 'pôjde ako ďalšia' : 'na konci radu'}` : hned ? 'Pôjdu ako ďalšie' : 'Zaradené na koniec')
}
export const hrajAlbum = (a: Album, i = 0) => hrajSkladby(a.skladby.map((_, n) => `${a.id}-${n}`), i)
export const hrajRadio = (r: Radio) => hraj({ druh: 'radio', nazov: r.nazov, pod: r.hra, radio: r }, app.velky && app.hra?.druh === 'radio')
export function dalsia(o: number) {
  const h = app.hra
  if (h?.druh === 'hudba') {
    const i = fronta.i + o
    if (o < 0 && app.pozicia * dlzka(h) > 4) app.pozicia = 0
    else if (fronta.z[i]) pustZFronty(i)
    else if (o > 0 && fronta.opakovat === 'vsetko') pustZFronty(0)
    else if (o > 0) { app.hra_bezi = false; app.pozicia = 0 }
    else app.pozicia = 0
  } else if (h?.radio) hrajRadio(radia[(radia.findIndex((x) => x.id === h.radio!.id) + o + radia.length) % radia.length]!)
  else if (h?.vlastne) { const i = h.vlastne.i + o; if (h.vlastne.z[i]) hrajVlastne(h.vlastne.odkial, h.vlastne.z, i, app.velky) }
  else if (h?.titul && h.diel) hrajDiel(h.titul, h.diel[0], Math.max(0, Math.min(DIELOV - 1, h.diel[1] + o)))
  else if (h?.stanica) {
    const i = (stanice.findIndex((s) => s.id === h.stanica!.id) + o + stanice.length) % stanice.length
    hraj({ druh: 'tv', nazov: stanice[i]!.nazov, pod: '', stanica: stanice[i]! }, app.velky)
  }
}
export const hrajStanicu = (s: Stanica, velky = true) => hraj({ druh: 'tv', nazov: s.nazov, pod: '', stanica: s }, velky)
export const DIELOV = 8
/** Prehrá diel seriálu; `p` je podiel, od ktorého sa pokračuje. */
export const hrajDiel = (t: Titul, seria: number, i: number, p = 0) =>
  hraj({ druh: 'video', nazov: t.nazov, pod: `${seria}. séria, ${i + 1}. diel: ${diely[i]![0]}`, titul: { ...t, priebeh: p }, diel: [seria, i] }, true, p || 0.004)
/** Vlastné video. Názov je názov súboru; pri priečinku hrajú videá za sebou. */
export function hrajVlastne(odkial: string, z: Video[], i = 0, velky = true) {
  const v = z[i]!, m = titul((['hory', 'pole', 'dazd', 'lad', 'majak'] as const)[v.k % 5]!)
  hraj({ druh: 'video', nazov: v.nazov, pod: z.length > 1 ? `${odkial}, ${i + 1} z ${z.length}` : odkial, titul: { ...m, nazov: v.nazov, dlzka: v.dlzka, zdroj: 'Kinovna', zvuk: ['pôvodný stereo'], titulky: [], priebeh: v.od }, vlastne: { odkial, z, i } }, velky, v.od ?? 0.004)
}
export function prepniNahodneVidea() {
  const h = app.hra?.vlastne
  app.nahodneVidea = !app.nahodneVidea
  if (!h) return
  const hra = h.z[h.i]!, z = [...h.z]
  if (app.nahodneVidea) { z.splice(h.i, 1); for (let i = z.length - 1; i > 0; i--) { const j = Math.floor(Math.random() * (i + 1)); [z[i], z[j]] = [z[j]!, z[i]!] } z.unshift(hra) } else z.sort((a, b) => a.k - b.k)
  h.z = z; h.i = z.indexOf(hra); app.hra!.pod = `${h.odkial}, ${h.i + 1} z ${z.length}`
}
let casovac: ReturnType<typeof setTimeout>
export function oznam(t: string) {
  app.sprava = t
  clearTimeout(casovac)
  casovac = setTimeout(() => (app.sprava = ''), 3200)
}
export function prepniChcem(id: string) {
  const i = app.chcem.indexOf(id)
  if (i < 0) app.chcem.push(id)
  else app.chcem.splice(i, 1)
  oznam(i < 0 ? 'Pridané do Chcem vidieť' : 'Odobraté z Chcem vidieť')
}
function prepniV(z: string[], id: string, ano: string, nie: string) {
  const i = z.indexOf(id)
  if (i < 0) z.push(id)
  else z.splice(i, 1)
  oznam(i < 0 ? ano : nie)
}
export const prepniOblubenu = (co: 'oblubeneSkladby' | 'oblubeneAlbumy' | 'oblubeneRadia', id: string) => prepniV(app[co], id, 'Pridané k obľúbeným', 'Odobraté z obľúbených')
export const prepniOblubene = (id: string) => prepniV(app.oblubeneTituly, id, 'Pridané k obľúbeným', 'Odobraté z obľúbených')
export const prepniPozrete = (id: string) => prepniV(app.pozrete, id, 'Označené ako pozreté', 'Označené ako nepozreté')
export function oblubenaStanica(id: string) {
  const je = app.mojProgram.includes(id)
  app.mojProgram = je ? app.mojProgram.filter((x) => x !== id) : [...app.mojProgram, id]
  oznam(je ? 'Odobraté z Môjho programu' : 'Pridané na koniec Môjho programu')
}
export type Volba = keyof typeof app.ano
/** Stanice skupiny; Môj program ide v poradí, ktoré si človek zvolil. */
export const staniceSkupiny = (g: string): Stanica[] => (g === 'Môj program' ? app.mojProgram.flatMap((id) => stanice.find((s) => s.id === id) ?? []) : g === 'Všetky' ? stanice : stanice.filter((s) => s.skupina === g))
const jePozriet = (s: string, od: number) => app.pozriet.some((x) => x.stanica === s && x.od === od)
/** Zoznam Na zhliadnutie: čo ešte len príde, sa pripomenie; čo už bolo, sa prehrá z archívu. */
export function prepniPozriet(stanica: string, od: number) {
  app.pozriet = jePozriet(stanica, od) ? app.pozriet.filter((x) => x.stanica !== stanica || x.od !== od) : [...app.pozriet, { stanica, od }]
}

/** Rad sťahovania – jeden pre celý program (bočný panel, stránka Sťahovanie, tlačidlá Stiahnuť). */
export const rad = $state({ ulohy: structuredClone(ulohy) as Uloha[], bezi: true })
/** Relácie, ktoré sa stiahnuť nedajú, aj s dôvodom. */
export const nejde = $state({ z: [{ id: 1, nazov: 'Včerajší svet', pod: 'Luna Klasik · so 19. 12. 20:25', dovod: 'V archíve už nie je, stanica ho drží 7 dní.' }, { id: 2, nazov: 'Hity storočia', pod: 'Dunajka Plus · včera 20:55', dovod: 'Stanica nemá archív.' }] })
/** Účet IPTV dovolí jedno spojenie: kým sa z neho pozerá, sťahovanie počká a potom pokračuje samo. */
export const pozeraSa = () => app.hra_bezi && (app.hra?.druh === 'tv' || app.hra?.titul?.zdroj === 'IPTV')
export const rychlost = () => (rad.bezi ? rad.ulohy.filter((u) => u.stav === 'stahuje').reduce((a, u) => a + u.rychlost, 0) : 0)
export function stiahni(z: { nazov: string; pod: string; scena: Scena; paleta: Paleta; gb?: number; stopy?: string[] }) {
  if (rad.ulohy.some((u) => u.nazov === z.nazov && u.pod === z.pod)) return oznam(`${z.nazov} už v sťahovaní je`)
  const stopy = z.stopy ?? ['Slovenský zvuk', 'Pôvodný zvuk', 'Slovenské titulky']
  rad.ulohy.push({ id: 1 + Math.max(0, ...rad.ulohy.map((u) => u.id)), nazov: z.nazov, pod: z.pod, stav: 'caka', p: 0, gb: z.gb ?? 4.2, rychlost: 0, scena: z.scena, paleta: z.paleta, stopy: stopy.map((s) => [s, true]) })
  oznam(`${z.nazov}: pridané do sťahovania`)
}
export const stiahniTitul = (t: Titul) => stiahni({ nazov: t.nazov, pod: `${t.druh === 'film' ? 'Film' : 'Seriál'}, ${t.rok} · ${t.kvalita}`, scena: t.scena, paleta: t.paleta, gb: t.kvalita.startsWith('4K') ? 13.6 : 5.4, stopy: [...t.zvuk.map((z) => `${z[0]!.toUpperCase()}${z.slice(1)}`), ...t.titulky.map((z) => `${z[0]!.toUpperCase()}${z.slice(1)} titulky`)] })
/** Dĺžka prehrávaného v sekundách (v návrhu odvodená z údajov). */
export function dlzka(h: Hra): number {
  const s = h.album ? h.album.skladby[h.skladba ?? 0]![1] : (h.titul?.dlzka ?? '')
  if (h.album) { const [m, x] = s.split(':'); return +m! * 60 + +x! }
  const f = /(\d+) h (\d+) min/.exec(s)
  return f ? +f[1]! * 3600 + +f[2]! * 60 : 3060
}
export function hms(s: number, dlhe: boolean) {
  const z = Math.max(0, Math.round(s)), m = Math.floor(z / 60), d = (x: number) => String(x).padStart(2, '0')
  return dlhe ? `${Math.floor(m / 60)}:${d(m % 60)}:${d(z % 60)}` : `${m}:${d(z % 60)}`
}

const maj = titul('majak')
app.posledne.video = { hra: { druh: 'video', nazov: maj.nazov, pod: `${maj.rok} · ${maj.dlzka}`, titul: maj }, pozicia: maj.priebeh! }
