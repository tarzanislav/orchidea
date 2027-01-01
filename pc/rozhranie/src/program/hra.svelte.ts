import type { Bocne } from '../komponenty/prehravac/prehravac'
import type { StanicaTv } from '../komponenty/program/tv'
import { naPrehravac, prikaz, type CoPrehrat, type StavPrehravaca, type VodDetail, type VodDiel } from './most'
import { vyber } from './stanice.svelte'
import { app, obnov, oznam } from './stav.svelte'
import { ziva } from './zivaUdaje.svelte'
/* Čo sa prehráva. Stav posiela motor po každej zmene; medzi správami si stránka polohu dopočíta sama a motora sa nepýta. */
type Druh = 'tv' | 'video' | 'hudba'
export interface Predosle { co: CoPrehrat; nazov: string }
const druhDiela = (co: CoPrehrat): Druh => (co.druh === 'stanica' || co.druh === 'relacia' ? 'tv' : co.druh === 'skladba' || co.druh === 'radio' ? 'hudba' : 'video')
const jeStrih = (co: CoPrehrat | null | undefined) => co?.druh === 'subor' && !!co.strih
const tie = (a: CoPrehrat | null | undefined, b: CoPrehrat | null | undefined) => JSON.stringify(a) === JSON.stringify(b)
/** Kliky a ťahanie prichádzajú rýchlejšie, ako ich má zmysel posielať: pošle sa posledný. */
const NESKOR = 250, ODPOCET = 10
const teraz = () => performance.now()

class Hra {
  s = $state.raw<StavPrehravaca | null>(null)
  bocne = $state<Bocne>('')
  #nieco = $derived(!!this.s?.co && this.s.stav !== 'nic')
  /** Prehrávač patrí editoru orezania: obraz je v ňom, ovládanie, lišta ani roh sa neukážu. */
  strih = $derived(this.#nieco && jeStrih(this.s?.co))
  /** hrá sa niečo, čo treba ukázať */
  je = $derived(this.#nieco && !this.strih)
  druh = $derived<Druh | null>(this.s?.co ? druhDiela(this.s.co) : null)
  bezi = $derived(this.s?.stav === 'hra' || this.s?.stav === 'nacitava')
  /** Motor už nakreslil aspoň jednu snímku; dovtedy je na mieste obrazu tma alebo obrázok stanice. */
  obraz = $state(false)
  stanica = $derived(this.s?.co?.druh === 'stanica' ? this.s.co.kluc : this.s?.co?.druh === 'relacia' ? this.s.co.stanica : null)
  posledne = $state.raw<Partial<Record<Druh, Predosle>>>({})
  /** čo hralo pred tým, čo hrá teraz */
  #predtym = $state<'tv' | 'video'>('video')
  /** druhá vec, na ktorú sa dá vrátiť: zo stanice na film a naopak, z hudby na to, čo hralo pred ňou */
  druha = $derived(this.druh === 'tv' ? this.posledne.video : this.druh === 'video' ? this.posledne.tv : this.posledne[this.#predtym])
  /** mení sa, keď sa prehrávanie zavrelo alebo zmenilo; vtedy majú zoznamy iné rozpozerané */
  zmena = $state(0)
  #kedy = $state(0)
  #tik = $state(0)
  uplynulo = $derived(Math.max(0, this.#tik - this.#kedy))
  poloha = $derived.by(() => { const s = this.s; return s ? Math.min(s.trvanie_ms ?? Infinity, s.poloha_ms + (s.stav === 'hra' ? this.uplynulo : 0)) : 0 })
  tik = () => (this.#tik = teraz())

  /* ---- správy motora ---- */
  /** dostanú každý stav, aj keď sa pre stránku nič nezmenilo */
  poslucha = new Set<(s: StavPrehravaca) => void>()
  prijmi(s: StavPrehravaca) {
    const bol = this.s
    if (s.co && !tie(bol?.co, s.co)) this.#zapamataj(bol, s.co)
    if (!tie(bol?.co, s.co)) { this.obraz = false; this.ostat = false; this.udaje = null }
    /* Hudba obraz nemá, na jeho mieste je obal. */
    const hudba = !!s.co && druhDiela(s.co) === 'hudba'
    if (hudba) this.obraz = false
    else if (s.stav === 'hra' || s.stav === 'pozastavene') this.obraz = true
    else if (s.stav !== 'nacitava') this.obraz = false
    // kým sa posun ešte neposlal, platí miesto, ktoré človek práve vybral
    this.s = this.#ciel === null ? s : { ...s, poloha_ms: this.#ciel }
    this.#kedy = this.#tik = teraz()
    if (s.upozornenie && s.upozornenie !== bol?.upozornenie) oznam(s.upozornenie[0]!.toUpperCase() + s.upozornenie.slice(1))
    for (const f of this.poslucha) f(s)
    if (jeStrih(s.co) || (s.stav === 'nic' && jeStrih(bol?.co))) return
    if (s.stav === 'nic' && bol?.co) this.#zavrete()
    if (s.stav === 'skoncene' && bol?.stav !== 'skoncene') this.#skoncilo(s)
    /* Ďalšia skladba nemení, čo je rozpozerané. */
    if (!tie(bol?.co, s.co) && s.co && !(hudba && bol?.co && druhDiela(bol.co) === 'hudba')) this.zmena++
  }
  #zavrete() { app.velky = false; this.bocne = ''; this.zmena++; void obnov() }
  /** Koniec diela: ďalší diel ponúkne karta, vysielanie nadviaže, inak sa prehrávač zavrie. */
  #skoncilo(s: StavPrehravaca) {
    /* Po skladbe pokračuje rad v programe; keď sa skončí, prehrávač sa zavrie. */
    if (s.co && druhDiela(s.co) === 'hudba') return void (s.dalsi || this.zavri())
    this.zmena++
    if (this.#nadviaz(s)) return
    if (s.dalsi && !s.vypnut_o?.po_dieli) {
      if (app.velky) return
      if (app.stav?.dalsi_sam) return this.posli('dalsi')
    }
    this.zavri()
  }
  #dohrate = 0
  /** Relácia pustená, kým ešte bežala, má len to, čo sa dovtedy odvysielalo. Zvyšok sa otvorí znova od toho miesta;
      kto vysielanie dobehol, ide naživo. */
  #nadviaz(s: StavPrehravaca): boolean {
    const co = s.co
    if (co?.druh !== 'relacia' || !co.do || !s.relacia) return false
    const ms = (s.trvanie_ms ?? s.poloha_ms) - s.relacia.od_ms, miesto = co.od + ms / 1000
    if (miesto > co.do - 20) return false
    // server nepridal nič nové: ďalší pokus by dopadol rovnako
    const nove = miesto > this.#dohrate + 5
    this.#dohrate = miesto
    if (nove && ziva.hodiny() - miesto > 30) this.pust(co, { od_relacie_ms: Math.max(0, Math.round(ms) - 2000), velky: app.velky, panel: true })
    else if (co.do > ziva.teraz) this.pust({ druh: 'stanica', kluc: co.stanica }, { velky: app.velky, panel: true })
    else return false
    return true
  }

  /* ---- príkazy ---- */
  posli(urob: string, v: Record<string, unknown> = {}) { void prikaz('prehravac', { urob, ...v }).catch((e: Error) => oznam(e.message)) }
  #pustene = { co: '', kedy: -1e9 }
  /** názov, ktorý stránka pozná skôr než motor */
  nazov = $state('')
  /** `panel` = zoznam v prehrávači ostane otvorený */
  pust(co: CoPrehrat, z: { nazov?: string; velky?: boolean; od_ms?: number; od_relacie_ms?: number; panel?: boolean } = {}) {
    const { velky = true, panel = false, nazov = '', ...odkial } = z, bolo = this.s
    /* Druhé kliknutie na to isté server neobťažuje. */
    const toto = JSON.stringify([co, odkial]), dvakrat = toto === this.#pustene.co && teraz() - this.#pustene.kedy < 1000
    this.#pustene = { co: toto, kedy: teraz() }
    if (dvakrat) return void (app.velky = velky)
    this.nazov = nazov
    this.#zapamataj(bolo, co)
    clearTimeout(this.#neskor)
    this.#ciel = null
    if (!panel) this.bocne = ''
    Object.assign(app, { velky, okienko: true })
    const kluc = 'stanica' in co ? co.stanica : co.druh === 'stanica' ? co.kluc : null
    if (kluc && ziva.vyb !== kluc) ziva.vyber(kluc)
    this.posli('prehrat', { co, ...odkial })
  }
  /** Film alebo stanica, ktorú vystriedalo niečo iné; dá sa na ňu vrátiť. */
  #zapamataj(bolo: StavPrehravaca | null, co: CoPrehrat) {
    if (!bolo?.co || jeStrih(bolo.co)) return
    const d = druhDiela(bolo.co)
    if (d !== 'hudba' && d !== druhDiela(co)) { this.#predtym = d; this.posledne = { ...this.posledne, [d]: { co: bolo.co, nazov: this.#meno(bolo) } } }
  }
  #meno(s: StavPrehravaca) { return (s.co?.druh === 'relacia' && s.podnazov) || s.nazov }
  prepni = () => this.posli(this.s?.stav === 'hra' || this.s?.stav === 'nacitava' ? 'pozastavit' : 'pokracovat')
  zavri = () => { app.velky = false; this.bocne = ''; this.posli('zastavit') }
  zvacsi = () => { app.velky = true }
  /** Do rohu, v Živej TV do obdĺžnika vpravo. */
  zmensi = () => { if (this.s?.cela_obrazovka) this.posli('cela_obrazovka', { ano: false }); Object.assign(app, { velky: false, okienko: true }); this.bocne = ''; this.zmena++ }
  prehod = () => { const d = this.druha; if (d) this.pust(d.co, { velky: app.velky || !this.je }) }

  #ciel: number | null = null
  #neskor: ReturnType<typeof setTimeout> | undefined
  /** Miesto v zázname. Pri opakovanom skoku sa pošle až to posledné. */
  posunNa(ms: number, hned = true) {
    const s = this.s
    if (!s) return
    this.#ciel = Math.max(0, Math.min((s.trvanie_ms ?? Infinity) - 500, ms))
    this.s = { ...s, poloha_ms: this.#ciel }
    this.#kedy = this.#tik = teraz()
    clearTimeout(this.#neskor)
    const urob = () => { const c = this.#ciel; this.#ciel = null; if (c !== null) this.posli('posun', { na_ms: Math.round(c) }) }
    if (hned) urob(); else this.#neskor = setTimeout(urob, NESKOR)
  }

  /* ---- živé vysielanie ---- */
  /** kam sa človek vo vysielaní práve presúva, v sekundách UTC */
  #casCiel = $state<number | null>(null)
  /** Relácia, v ktorej človek je, a miesto v nej; `null` = nie je to živé vysielanie alebo stanica program neposiela. */
  vysielanie = $derived.by(() => {
    const co = this.s?.co, s = this.s
    if (!s || !co || (co.druh !== 'stanica' && co.druh !== 'relacia')) return null
    const u = ziva.prave(this.stanica!), t = ziva.teraz
    if (co.druh === 'relacia') {
      if (!co.do || co.do <= t) return null
      const miesto = this.#casCiel ?? Math.min(t, co.od + (this.poloha - (s.relacia?.od_ms ?? 0)) / 1000)
      return { od: co.od, do: co.do, nazov: s.nazov || (u?.teraz?.nazov ?? ''), dalej: u?.dalej ?? null, miesto, pozadu: t - miesto, t }
    }
    const pozadu = ((s.pozadu_ms ?? 0) + (s.stav === 'pozastavene' ? this.uplynulo : 0)) / 1000, miesto = this.#casCiel ?? t - pozadu
    return { od: u?.teraz?.od ?? null, do: u?.teraz?.do ?? null, nazov: u?.teraz?.nazov ?? '', dalej: u?.dalej ?? null, miesto, pozadu: t - miesto, t }
  })
  /** Posun vo vysielaní: späť ide z archívu, na konci zase naživo. */
  posunNaCas(kedy: number, hned = true) {
    const v = this.vysielanie, co = this.s?.co
    if (!v || v.od === null || v.do === null || !co) return
    const { od } = v, koniec = v.do
    this.#casCiel = Math.max(od, Math.min(v.t, kedy))
    clearTimeout(this.#neskor)
    const urob = () => {
      const c = this.#casCiel, s = this.s
      this.#casCiel = null
      if (c === null || !s) return
      if (c >= ziva.teraz - 8) return this.nazivo()
      const ms = (c - od) * 1000
      if (co.druh === 'relacia' && s.relacia && s.relacia.od_ms + ms < (s.trvanie_ms ?? 0) - 3000) return this.posunNa(s.relacia.od_ms + ms)
      this.pust({ druh: 'relacia', stanica: this.stanica!, od, do: koniec }, { od_relacie_ms: Math.round(ms), velky: app.velky, panel: true })
    }
    if (hned) urob(); else this.#neskor = setTimeout(urob, 2 * NESKOR)
  }
  nazivo = () => {
    const co = this.s?.co
    if (co?.druh === 'relacia') this.pust({ druh: 'stanica', kluc: co.stanica }, { velky: app.velky, panel: true })
    else if ((this.s?.pozadu_ms ?? 0) > 1000 || this.s?.stav === 'pozastavene') this.posli('nazivo')
  }
  /** O koľko sekúnd skočiť; funguje rovnako pri filme aj pri vysielaní. */
  skoc = (o: number) => { const v = this.vysielanie; if (v) this.posunNaCas(v.miesto + o, false); else this.posunNa(this.poloha + o * 1000, false) }
  /** Susedná stanica v zozname, ktorý má človek pred sebou. */
  vedla(o: number) {
    const z = vyber.stanice, i = z.findIndex((s) => s.kluc === this.stanica), s = z[i < 0 ? 0 : (i + o + z.length) % z.length]
    if (s) this.pust({ druh: 'stanica', kluc: s.kluc }, { velky: app.velky, panel: true })
  }

  /* ---- hlasitosť ---- */
  #hlasCaka: ReturnType<typeof setTimeout> | undefined
  hlasitost(n: number) {
    if (!this.s) return
    this.s = { ...this.s, hlasitost: Math.round(n), stlmene: false }
    this.#hlasCaka ??= setTimeout(() => { this.#hlasCaka = undefined; this.posli('hlasitost', { hodnota: this.s!.hlasitost }); this.posli('stlmit', { ano: false }) }, 60)
  }
  stis = () => { if (this.s) this.posli('stlmit', { ano: !this.s.stlmene }) }

  /* ---- ďalší diel ---- */
  /** človek chce dopozerať titulky */
  ostat = $state(false)
  odpocet = $state(ODPOCET)
  #naKonci = $derived(this.druh === 'video' && !!this.s?.dalsi && app.velky && (this.s.stav === 'skoncene' || (!this.ostat && !!this.s.zaver && this.poloha >= this.s.zaver.od_ms)))
  dalsiDiel = $derived(this.#naKonci)
  sam = $derived(!!app.stav?.dalsi_sam && !this.s?.vypnut_o?.po_dieli)

  /* ---- okno Údaje ---- */
  udaje = $state.raw<UdajePrehravaca | null>(null)
  async nacitajUdaje() { try { this.udaje = await prikaz<UdajePrehravaca>('prehravac', { urob: 'udaje' }) } catch (e) { oznam((e as Error).message) } }
}
interface Miesto { poloha_ms: number; kolko: number; dovod: string; medzera_ms: number }
export interface UdajePrehravaca { obraz: { sirka: number; vyska: number; bitov: number; farby: 'bezne' | 'hdr10' | 'hlg'; jas: number | null } | null; dekoduje_karta: boolean; karta_zlyhala: string | null; zobrazenych: number; vynechanych: number; prerusenia_zvuku: number; vynechane: Miesto[]; prerusenia: Miesto[] }
export const hra = new Hra()
export { ODPOCET }

/** Prihlási sa na správy motora; volá sa raz. Po obnovení stránky sa spýta, čo hrá. */
export function pripojPrehravac() {
  naPrehravac((s) => hra.prijmi(s))
  void prikaz<StavPrehravaca>('prehravac').then((s) => { if (!hra.s) { hra.prijmi(s); if (hra.je) app.velky = false } }, () => { /* program bez prehrávača */ })
}
export const hrajStanicu = (s: Pick<StanicaTv, 'id'>, velky = true) => (hra.stanica === s.id && hra.s?.co?.druh === 'stanica' && hra.bezi ? void (app.velky = velky) : hra.pust({ druh: 'stanica', kluc: s.id }, { velky }))
export const hrajRelaciu = (stanica: string, od: number, koniec: number, velky = true) => hra.pust({ druh: 'relacia', stanica, od, do: koniec }, { velky })
/** Kde v seriáli pokračovať: rozpozeraný diel, inak prvý nepozretý, inak prvý. */
export function kdePokracovat(serie: { cislo: number; diely: VodDiel[] }[]): { seria: number; d: VodDiel } | null {
  const z = serie.flatMap((s) => s.diely.map((d) => ({ seria: s.cislo, d }))), bezne = z.filter((x) => x.seria > 0)
  return z.find((x) => x.d.rozpozerane) ?? bezne.find((x) => !x.d.pozrete) ?? bezne[0] ?? z[0] ?? null
}
/** Pustí film, alebo diel, ktorým sa v seriáli pokračuje. `false` = seriál ešte nemá načítané diely. */
export async function hrajTitul(t: { kluc: string; druh: 'film' | 'serial'; nazov: string }): Promise<boolean> {
  if (t.druh === 'film') { hra.pust({ druh: 'film', kluc: t.kluc }, { nazov: t.nazov }); return true }
  const o = await prikaz<VodDetail>('vod_detail', { kluc: t.kluc, znova: false }), kde = o.nacitava ? null : kdePokracovat(o.serie)
  if (kde) hra.pust({ druh: 'diel', kluc: kde.d.kluc }, { nazov: t.nazov })
  return !!kde
}
