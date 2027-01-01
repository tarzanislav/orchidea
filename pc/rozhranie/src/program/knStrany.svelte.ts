import { ZIADNE, type HodnotyFiltrov } from '../komponenty/kinovna/Filtre.svelte'
import { kn, odtlacok, poOdpojeni, znacky } from './kn.svelte'
import { prikaz, type DruhVod, type KnKategorie, type KnMojZoznam, type KnMoznost, type KnPrehlad, type KnTitul, type KnZoznam } from './most'
import { PoleHladania } from './poleHladania.svelte'
import { app, obnov, obnovStranky, oznam, pamat } from './stav.svelte'
import { Strany } from './strany.svelte'
import type { Riadok } from '../lib/stav.svelte'
/* Stránky Kinovny. Knižnica je celá v počítači: zoznam, hľadanie ani filtre sa servera nepýtajú. */
type Druh = DruhVod | ''
const naPolia = (f: HodnotyFiltrov) => ({ zanre: f.zaner, kvalita: f.kvalita, krajiny: f.krajina, jazyky: f.jazyk })
const meno = (co: 'region' | 'language', id: string) => { try { const m = new Intl.DisplayNames('sk', { type: co }).of(id) ?? id; return m[0]!.toUpperCase() + m.slice(1) } catch { return id } }
const cislo = (n: number) => n.toLocaleString('sk')
/** Filter, ktorý server v zozname neuvádza, možnosti nemá a neukáže sa. */
export function moznosti(k: KnKategorie | null) {
  const m = k?.moznosti, z = (v: KnMoznost[] | null | undefined, text: (id: string) => string = (x) => x) => (v ?? []).map((x) => ({ id: x.id, text: text(x.id), pod: cislo(x.pocet) }))
  return { druh: [{ id: 'film', text: 'Film' }, { id: 'serial', text: 'Seriál' }], zaner: z(m?.zanre), kvalita: z(m?.kvalita), krajina: z(m?.krajiny, (x) => meno('region', x)), jazyk: z(m?.jazyky, (x) => meno('language', x)) }
}

/** Filmy, Seriály, Rozpozerané, Obľúbené alebo Chcem vidieť. */
class Zoznam extends Strany<KnTitul> {
  kategorie = $state.raw<KnKategorie | null>(null)
  radenie = $state('pridane')
  f = $state.raw(ZIADNE())
  posun = 0
  #odtlacok = ''
  constructor(readonly druh: Druh, readonly moje: 'oblubene' | 'chcem' | 'rozpozerane' | null) {
    super((od, pocet, znova) => prikaz<KnZoznam>('kn_zoznam', { druh, moje, hladat: '', radenie: this.radenie, od, pocet, znova, ...naPolia(this.f) }))
  }
  zastaralo() { this.#odtlacok = '' }
  filtruj = (f: HodnotyFiltrov) => { this.f = f; void this.nove() }
  zorad = (r: string) => { if (r !== this.radenie) { this.radenie = r; void this.nove() } }
  async obnovStranu() {
    if (app.titul) return
    const o = odtlacok(), ine = o !== this.#odtlacok
    this.#odtlacok = o
    if (ine || !this.kategorie || this.kategorie.nacitava) this.kategorie = await prikaz<KnKategorie>('kn_kategorie', { druh: this.druh })
    if (ine || this.celkom === null || this.nacitava) await this.obnov()
  }
  zabudni = () => { Object.assign(this, { kategorie: null, celkom: null, chyba: '', f: ZIADNE(), posun: 0 }); this.#odtlacok = ''; void this.prazdne() }
}

/** Náhodný výber. Návrhy sa menia, len keď to človek chce; udalosti programu ich nechajú tak. */
class Nahodny {
  readonly druh = ''
  kategorie = $state.raw<KnKategorie | null>(null)
  /** vypýta sa dvadsať, ukáže sa ich `pocet`: pri zmene počtu sa netreba pýtať */
  #polozky = $state.raw<KnTitul[] | null>(null)
  pocet = $state(10)
  f = $state.raw(ZIADNE())
  chyba = $state('')
  nacitava = $state(false)
  spolu = $state(0)
  posun = 0
  #kolke = 0
  #upravene: unknown = null
  polozky = $derived(this.#polozky?.slice(0, this.pocet) ?? null)
  losuj = async () => {
    const v = ++this.#kolke, d = this.f.druh.length === 1 ? this.f.druh[0] : ''
    try {
      const o = await prikaz<KnZoznam>('kn_nahodne', { druh: d, pocet: 20, ...naPolia(this.f) })
      if (v === this.#kolke) { this.#polozky = o.polozky; Object.assign(this, { spolu: o.celkom, nacitava: o.nacitava, chyba: '' }) }
    } catch (e) { if (v === this.#kolke) this.chyba = (e as Error).message }
  }
  filtruj = (f: HodnotyFiltrov) => { this.f = f; void this.losuj() }
  zastaralo() { /* návrhy ostanú, aké sú */ }
  async obnovStranu() {
    const z = znacky.posledna
    if (z && z !== this.#upravene) this.#polozky = this.#polozky?.map((t) => (t.kluc === z.kluc ? { ...t, [z.co]: z.ano, ...(z.co === 'pozrete' ? { rozpozerane: null, zostava_min: null } : {}) } : t)) ?? null
    this.#upravene = z
    if (app.titul) return
    if (!this.kategorie || this.kategorie.nacitava) this.kategorie = await prikaz<KnKategorie>('kn_kategorie', { druh: '' })
    if (!this.#polozky || (this.nacitava && !this.#polozky.length)) await this.losuj()
  }
  zabudni = () => { this.#polozky = null; Object.assign(this, { kategorie: null, f: ZIADNE(), posun: 0 }) }
}
export type StranaKnTitulov = 'knfilmy' | 'knserialy' | 'knrozpozerane' | 'knoblubene' | 'knchcem'
export const strany: Record<StranaKnTitulov, Zoznam> = { knfilmy: new Zoznam('film', null), knserialy: new Zoznam('serial', null), knrozpozerane: new Zoznam('', 'rozpozerane'), knoblubene: new Zoznam('', 'oblubene'), knchcem: new Zoznam('', 'chcem') }
export const nahodny = new Nahodny()

/* Uložené filtre si pamätá tento počítač; server ich nemá. */
type Ulozene = [string, Partial<HodnotyFiltrov>][]
const citaj = <T>(k: string, inak: T): T => { try { return (JSON.parse(pamat.citaj(k) ?? 'null') as T | null) ?? inak } catch { return inak } }
export const filtre = $state({ ulozene: citaj<Ulozene>('kn-filtre', []) })
export function ulozFiltre(n: string, f: HodnotyFiltrov) {
  filtre.ulozene = [...filtre.ulozene.filter((s) => s[0] !== n), [n, { ...f }]]
  pamat.pis('kn-filtre', JSON.stringify(filtre.ulozene))
  oznam(`Filtre sú uložené ako ${n}`)
}

/** Úvodná stránka: čo človek pozerá a čo pribudlo. */
const RIADKY: Riadok[] = ([['pokracovat', 'Pokračovať'], ['dalsie', 'Ďalšie diely'], ['filmy', 'Novo pridané filmy'], ['serialy', 'Novo pridané seriály'], ['chcem', 'Chcem vidieť']] as const).map(([id, nazov]) => ({ id, nazov, vidno: true }))
class Prehlad {
  u = $state.raw<KnPrehlad | null>(null)
  riadky = $state.raw<Riadok[]>(this.#ulozene())
  posun = 0
  #odtlacok = ''
  #ulozene() {
    const z = citaj<[string, boolean][]>('kn-riadky', []), po = z.flatMap(([id, vidno]) => RIADKY.filter((r) => r.id === id).map((r) => ({ ...r, vidno })))
    return [...po, ...RIADKY.filter((r) => !po.some((x) => x.id === r.id))]
  }
  usporiadaj = (r: Riadok[]) => { this.riadky = r; pamat.pis('kn-riadky', JSON.stringify(r.map((x) => [x.id, x.vidno]))) }
  zastaralo() { this.#odtlacok = '' }
  nacitaj = async (znova = false) => { this.u = await prikaz<KnPrehlad>('kn_prehlad', { znova }) }
  async obnovStranu() {
    if (app.titul) return
    const o = odtlacok()
    if (o === this.#odtlacok && this.u && !this.u.nacitava) return
    this.#odtlacok = o
    await this.nacitaj()
  }
  zabudni = () => { this.u = null; this.posun = 0; this.#odtlacok = '' }
}
export const prehlad = new Prehlad()

/** Vlastné zoznamy diváka. Obľúbené a Chcem vidieť majú v ponuke svoje stránky. */
const KOP = 12
class Zoznamy {
  vsetky = $state.raw<KnMojZoznam[] | null>(null)
  nacitava = $state(false)
  chyba = $state('')
  /** prvé tri tituly zoznamu na kope */
  kopy = $state<Record<string, KnTitul[]>>({})
  posun = 0
  /** mení sa po každej vlastnej úprave */
  #zmena = 0
  #odtlacok = ''
  #obsah: { id: string; s: Strany<KnTitul> } | null = $state.raw(null)
  vlastne = $derived(this.vsetky?.filter((z) => z.druh === 'vlastny') ?? [])
  obsah = $derived(this.#obsah?.s)
  zastaralo() { this.#odtlacok = '' }
  nacitaj = async (znova = false) => {
    try {
      const o = await prikaz<{ nacitava: boolean; zoznamy: KnMojZoznam[] }>('kn_zoznamy', { znova })
      this.nacitava = o.nacitava
      if (!o.nacitava || o.zoznamy.length) this.vsetky = o.zoznamy
      this.chyba = ''
    } catch (e) { Object.assign(this, { chyba: (e as Error).message, nacitava: false }) }
  }
  otvor(id: string) { if (this.#obsah?.id !== id) this.#obsah = { id, s: new Strany((od, pocet, znova) => prikaz<KnZoznam>('kn_zoznam', { zoznam: id, od, pocet, znova })) } }
  async obnovStranu() {
    if (app.titul) return
    const o = `${odtlacok()} ${this.#zmena}`, ine = o !== this.#odtlacok
    this.#odtlacok = o
    if (ine || this.nacitava) await this.nacitaj()
    const s = app.knZoznam && this.obsah
    if (s) { if (ine || s.celkom === null || s.nacitava) await s.obnov() } else await this.#dalsiaKopa(ine)
  }
  /** Obsah zoznamov sa pýta po jednom: ďalší, až keď predošlý príde. */
  async #dalsiaKopa(znova: boolean) {
    for (const z of this.vlastne.slice(0, KOP)) {
      if (z.pocet === 0) { delete this.kopy[z.id]; continue }
      if (this.kopy[z.id] && !znova) continue
      try {
        const o = await prikaz<KnZoznam>('kn_zoznam', { zoznam: z.id, od: 0, pocet: 3 })
        if (o.nacitava) return
        this.kopy[z.id] = o.polozky
      } catch { this.kopy[z.id] = [] }
    }
  }
  async uprav(urob: string, v: Record<string, unknown>): Promise<boolean> {
    try { await prikaz('kn_zoznam_uprav', { urob, ...v }) } catch (e) { oznam((e as Error).message); return false }
    this.#zmena++
    void obnov()
    return true
  }
  zabudni = () => { this.#obsah = null; Object.assign(this, { vsetky: null, kopy: {}, posun: 0, chyba: '' }); this.#odtlacok = '' }
}
export const zoznamy = new Zoznamy()

/** Hľadanie v Kinovni: v názve aj v pôvodnom názve, len v počítači. */
class HladanieKn extends PoleHladania {
  tituly = Object.fromEntries((['film', 'serial'] as const).map((druh) => [druh, new Strany<KnTitul>((od, pocet, znova) => prikaz<KnZoznam>('kn_zoznam', { druh, kategoria: null, moje: null, hladat: this.text, radenie: 'nazov', od, pocet, znova }))])) as Record<DruhVod, Strany<KnTitul>>
  #odtlacok = ''
  constructor() { super('kinovna', 'knhladat', 'prehlad') }
  protected spytaj() { return Promise.all(Object.values(this.tituly).map((t) => t.nove())) }
  zastaralo() { this.#odtlacok = '' }
  async obnovStranu() {
    if (app.titul || !this.hotove) return
    const o = odtlacok(), ine = o !== this.#odtlacok
    this.#odtlacok = o
    await Promise.all(Object.values(this.tituly).filter((t) => ine || t.nacitava).map((t) => t.obnov()))
  }
}
export const hladanieKn = new HladanieKn()

for (const s of [...Object.values(strany), nahodny, prehlad, zoznamy]) poOdpojeni.push(s.zabudni)
/* Každá stránka Kinovny sa najprv spýta, či je pripojená. */
for (const [id, s] of Object.entries({ ...strany, knnahodny: nahodny, prehlad, knzoznamy: zoznamy, knhladat: hladanieKn }) as [keyof typeof obnovStranky, { obnovStranu(): Promise<void> }][])
  obnovStranky[id] = async () => { await kn.nacitaj(); if (kn.je && !kn.prave) await s.obnovStranu() }
