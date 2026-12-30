import { dniArchivu, trvanie } from '../lib/slovnik'
import { bezOpakovania, jeDrobna } from '../komponenty/program/drobne'
import { pasHodiny, type DruhTv, type ModelTv, type StanicaTv, type ZnakTv, type ZostavaTv } from '../komponenty/program/tv'
import type { Odporucana, Relacia, Stanica, Zostava } from './most'
import { hrajStanicu } from './hra.svelte'
import { oz, vofronte, type Skutocna } from './oznacenie.svelte'
import { MOJ, S_ARCHIVOM, VSETKY, vyber } from './stanice.svelte'
import { app, menoDna, obnov, odtien, plan } from './stav.svelte'
/* Skutočné stanice a relácie v tvare spoločnej stránky TV program (src/komponenty/program). */
const TEMY = ['Celovečerné filmy', 'Komédie', 'Krimi a detektívky', 'Biografie', 'Umelecké a klubové', 'Rozprávky', 'Pre deti', 'Dokumenty', 'Ostatné seriály', 'Šport', 'Správy', 'Zábava']
const DRUH: Record<string, DruhTv> = { film: 'film', seriál: 'serial', šport: 'sport', dokument: 'dokument', 'pre deti': 'deti', spravodajstvo: 'sprava', kultúra: 'zabava', zábava: 'zabava' }
const miestny = (t: number) => new Date((t + (app.stav?.pasmo_min ?? 0) * 60) * 1000)
export const cas = (t: number) => miestny(t).toISOString().slice(11, 16)
const DNI = ['Nedeľa', 'Pondelok', 'Utorok', 'Streda', 'Štvrtok', 'Piatok', 'Sobota']
/** Blízky deň menom, vzdialenejší dátumom. */
const den = (d: number) => (d === 0 ? 'Dnes' : d === -1 ? 'Včera' : d > 0 && d <= 5 ? DNI[miestny((app.stav?.teraz ?? 0) - 5 * 3600 + d * 86400).getUTCDay()]! : menoDna(d))
const NAJSTARSI = -30, NAJDALEJ = 7
export function dni() {
  const od = app.den < -1 ? Math.max(NAJSTARSI, app.den - 1) : app.den >= 5 ? NAJDALEJ - 6 : -1
  return Array.from({ length: 7 }, (_, i) => ({ id: String(od + i), text: den(od + i) }))
}
export const ineDni = () => (vyber.bez ? [] : Array.from({ length: 1 - NAJSTARSI }, (_, i) => ({ id: String(-i), text: den(-i) })))

export function stanicaTv(s: Pick<Stanica, 'kluc' | 'meno' | 'archiv' | 'kategoria'>, kategorie: Map<string, string>): StanicaTv {
  const skupina = (s.kategoria && kategorie.get(s.kategoria)) || 'Bez kategórie'
  return {
    id: s.kluc, nazov: s.meno, farba: `oklch(48% 0.12 ${odtien(s.meno)})`, pod: vyber.bez ? skupina : `${skupina} · ${s.archiv ? `archív ${dniArchivu(s.archiv)}` : dniArchivu(0)}`, skupina, archiv: vyber.bez ? null : s.archiv,
    skratka: s.meno.replace(/[^\p{L}\p{N} ]/gu, '').split(' ').filter(Boolean).map((x) => x[0]).join('').slice(0, 2).toUpperCase(),
    get logo() { return app.loga[s.kluc] },
  }
}
const znacky = (x: Relacia, oznacena: boolean, pozriet: boolean): ZnakTv[] => {
  const z: ZnakTv[] = []
  if (x.kinovna) z.push({ ikona: 'film', text: x.kinovna === 'serial' ? 'seriál je v Kinovni' : 'máš v Kinovni', trieda: 'mas' })
  if (oznacena) z.push({ ikona: 'stiahnut', text: 'na stiahnutie' })
  else if (x.stav === 'uloha' && !vofronte(x)) z.push({ ikona: 'stiahnut', text: x.popis ?? 'sťahuje sa' })
  if (pozriet) z.push({ ikona: 'oko', text: 'na zhliadnutie', trieda: 'poz' })
  if (x.stiahnute && x.stav !== 'uloha') z.push({ ikona: 'fajka', text: 'stiahnuté', trieda: 'poz' })
  else if (x.stiahnute_inde) z.push({ ikona: 'fajka', text: 'stiahnuté na inom počítači', trieda: 'poz' })
  if (x.rozpozerane) z.push({ ikona: 'hrat', text: `rozpozerané, ${Math.round(x.rozpozerane * 100)} %` })
  else if (x.pozrete) z.push({ ikona: 'fajka', text: 'videné', trieda: 'poz' })
  else if (x.chcem && !pozriet) z.push({ ikona: 'zalozkaplna', text: 'chcem vidieť', trieda: 'poz' })
  return z
}
export function relaciaTv(s: StanicaTv, x: Relacia, d: number): Skutocna {
  const teraz = app.stav?.teraz ?? 0, bezi = x.od <= teraz && teraz < x.do, bolo = d === 0 && x.do <= teraz
  const nazov = bezOpakovania(x.nazov), minut = Math.max(1, Math.round((x.do - x.od) / 60)), druh = x.druh ? (DRUH[x.druh] ?? null) : null, drobna = jeDrobna(nazov, minut, druh)
  return {
    x, id: `${s.id}|${x.od}`, s, od: x.od, do: x.do, cas: cas(x.od), casDo: cas(x.do), pas: bolo ? 'skor' : bezi ? 'teraz' : pasHodiny(miestny(x.od).getUTCHours()), teraz: bezi, bolo, cast: Math.max(0, Math.min(1, (teraz - x.od) / (x.do - x.od))),
    kedy: bezi ? `beží do ${cas(x.do)}` : bolo ? `bolo ${cas(x.od)}` : `${d ? den(d).toLowerCase() : 'dnes'} ${cas(x.od)}`, nazov, titul: nazov.replace(/ \(.*\)$/, ''), druh, drobna,
    trvanie: trvanie(minut), popis: [x.podnazov, x.opis].filter(Boolean).join('. '), hodnotenie: x.hodnotenie ?? undefined, temy: drobna ? [] : x.temy, forma: x.forma, krajiny: x.krajiny,
  }
}
const NAZVY: Record<Zostava['id'], string> = { plagaty: 'Dnes večer', jedalnicek: 'Jedálniček', tyzden: 'Tento týždeň' }
const DOVODY: Record<string, string> = { chcem: 'Chcem vidieť', pripnute: 'Vybrané vo Večernici', hodnotenie: 'Vysoko hodnotené', premiera: 'Premiéra', nazivo: 'Naživo', prehlad: 'Prehľad správ' }
const CHODY: Record<string, string> = { ranajky: 'Raňajky', dopoludnie: 'Desiata', obed: 'Obed', popoludnie: 'Olovrant', vecera: 'Večera', hlavny: 'Hlavný chod', dezert: 'Dezert' }

/** Stanice zo zoznamu v tvare spoločných stránok, podľa kľúča. */
export function mapaStanic() {
  const kategorie = $derived(new Map(app.kategorie.map((k) => [k.id, k.meno])))
  const podla = $derived(new Map(app.stanice.map((s) => [s.kluc, stanicaTv(s, kategorie)])))
  return { get podla() { return podla }, get kategorie() { return kategorie } }
}
/** Skupiny staníc do výberu; rovnaké v TV programe aj v Živej TV. */
export const skupinyTv = () => [...(vyber.bez ? [] : [{ id: MOJ, text: 'Môj program' }]), { id: VSETKY, text: 'Všetky' }, ...(vyber.bez ? [] : [{ id: S_ARCHIVOM, text: 'S archívom' }]), ...vyber.kategorie.map((k) => ({ id: k.id, text: k.meno }))]

/** Skutočné údaje pre stránku TV program. Volá sa raz pri otvorení stránky. */
export function modelTv() {
  const mapa = mapaStanic(), podla = $derived(mapa.podla), kategorie = $derived(mapa.kategorie)
  const stanice = $derived(vyber.stanice.map((s) => podla.get(s.kluc)!))
  const relacie = $derived(new Map([...(plan.den === app.den ? plan.stanice : [])].flatMap(([k, v]) => { const s = podla.get(k); return s ? [[k, v.map((x) => relaciaTv(s, x, app.den))] as const] : [] })))
  const krajiny = $derived.by(() => {
    const n = new Map<string, number>()
    for (const s of stanice.slice(0, STROP)) for (const r of relacie.get(s.id) ?? []) for (const k of r.krajiny) n.set(k, (n.get(k) ?? 0) + 1)
    return [...n].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0], 'sk')).map(([k]) => k)
  })
  const odporucana = (o: Odporucana) => relaciaTv((o.kluc && podla.get(o.kluc)) || { ...stanicaTv({ kluc: `~${o.stanica}`, meno: o.stanica ?? 'Stanica nie je v zozname', archiv: 0, kategoria: null }, kategorie), logo: undefined, pod: '' }, o.relacia, o.den)
  const zostavy = $derived(app.odporucania.map((z): ZostavaTv => ({ id: z.id, nazov: NAZVY[z.id], relacie: z.relacie.map((o) => ({ r: odporucana(o), preco: [o.chod && CHODY[o.chod], o.preco && DOVODY[o.preco]].filter(Boolean).join(' · ') })) })).filter((z) => z.relacie.length))
  const m: ModelTv = {
    get kluc() { return `${vyber.skupina} ${vyber.hladat}` }, get den() { return String(app.den) },
    get stanice() { return stanice }, relacie: (s) => relacie.get(s.id) ?? null, strop: STROP,
    hrajStanicu: vyber.bez ? undefined : (s) => hrajStanicu(s),
    vidno(id) { if (id.join() !== app.viditelne.join()) { app.viditelne = id; void obnov() } },
    temy: TEMY, get krajiny() { return krajiny }, get zostavy() { return zostavy },
    get rezim() { return !!oz.rezim }, ozn: (r) => !!oz.rezim && oz.je(oz.rezim, r as Skutocna), neda: (r) => (oz.rezim ? oz.neda(oz.rezim, r as Skutocna) : ''), oznac: (r) => oz.oznac(r as Skutocna),
    znaky: (r) => znacky((r as Skutocna).x, oz.je('stiahnut', r as Skutocna), oz.je('pozriet', r as Skutocna)), videna: (r) => (r as Skutocna).x.pozrete && !!app.stav?.stlmit_pozrete,
    get ano() { return { farby: true, skoncene: true, hodnotenie: true, kresby: true } },
  }
  /** Kedy skončí najbližšia relácia, ktorá práve beží; vtedy sa program obnoví, inak je v pokoji. */
  const koniec = $derived(Math.min(...app.viditelne.flatMap((k) => relacie.get(k)?.filter((r) => r.teraz).map((r) => r.do) ?? [])))
  return { m, get koniec() { return koniec } }
}
/** Toľko staníc naraz ukážu Témy a Zoznam: každá stanica je jedna otázka na server. */
const STROP = 40
