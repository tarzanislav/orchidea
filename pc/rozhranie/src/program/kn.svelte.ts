import { Odlozene } from './odlozene.svelte'
import { hra } from './hra.svelte'
import { prikaz, type KnTitul, type Kinovna } from './most'
import { app, chod, obnov, obnovVzdy, oznam } from './stav.svelte'
/* Kinovna v programe: pripojenie, obrázky a označovanie titulov. Príkazy na server nečakajú; čo ešte nie je, ohlási udalosť. */

/** Pripojenie kódom. Kód si vypýta až človek, samo otvorenie karty na server nejde. */
class Pripojenie {
  stav = $state.raw<Kinovna | null>(null)
  je = $derived(!!app.stav?.kinovna)
  /** kód je vypýtaný, ale ešte neprišiel */
  pyta = $state(false)
  /** práve sa pripojila; človek to najprv uvidí */
  prave = $state(false)
  #kedy = $state(0)
  #teraz = $state(0)
  #najdlhsie: ReturnType<typeof setTimeout> | undefined
  /** o koľko minút kód prepadne */
  plati = $derived(this.stav?.plati_s ? Math.ceil(Math.max(0, this.stav.plati_s - (this.#teraz - this.#kedy) / 1000) / 60) : null)
  tik = () => { this.#teraz = performance.now() }
  async nacitaj() {
    const bolo = this.stav, s = await prikaz<Kinovna>('kn_stav')
    if (s.kod || s.sparovana || s.sprava) this.pyta = false
    if (s.sparovana && bolo?.stav === 'caka') this.prave = true
    if (bolo?.sparovana && !s.sparovana) for (const f of poOdpojeni) f()
    this.stav = s
    this.#kedy = this.#teraz = performance.now()
  }
  pripoj = async (adresa: string) => {
    if (this.pyta || this.stav?.kod) return
    this.pyta = true
    clearTimeout(this.#najdlhsie)
    this.#najdlhsie = setTimeout(() => (this.pyta = false), 60000)
    try {
      /* Stará chyba musí najprv zmiznúť, inak by sa nedala rozoznať od novej. */
      if (this.stav?.sprava) { await prikaz('kn_zrus'); for (let i = 0; i < 10 && (this.stav = await prikaz<Kinovna>('kn_stav')).sprava; i++) await new Promise((r) => setTimeout(r, 60)) }
      await prikaz('kn_pripoj', { adresa })
    } catch (e) { this.pyta = false; this.stav = { ...this.stav!, sprava: (e as Error).message } }
  }
  zrus = async () => { this.pyta = false; await prikaz('kn_zrus').catch((e: Error) => oznam(e.message)); await obnov() }
  odpoj = async () => { await prikaz('kn_odpoj').catch((e: Error) => oznam(e.message)); await obnov() }
  hotovo = () => { this.prave = false; chod('prehlad') }
}
/** Čo po odpojení zabudnúť. */
export const poOdpojeni: (() => void)[] = []
export const kn = new Pripojenie()

/* ---- obrázky ---- */
type Tvar = 'plagat' | 'siroky'
const TVARY: Tvar[] = ['siroky', 'plagat'], NAJVIAC = 600
/** Len to, čo je práve vidieť. Nový zoznam v programe nahrádza predošlý, preto sa pri oboch tvaroch striedajú. */
class Obrazky {
  plagat = $state<Record<string, string>>({})
  siroky = $state<Record<string, string>>({})
  #vidno: Record<Tvar, string[]> = { plagat: [], siroky: [] }
  #caka = false
  #bezi = false
  #znova = false
  #casovac: ReturnType<typeof setTimeout> | undefined
  ukaz(z: Partial<Record<Tvar, string[]>>) {
    this.#vidno = { plagat: [...new Set(z.plagat)], siroky: [...new Set(z.siroky)] }
    clearTimeout(this.#casovac)
    this.#casovac = setTimeout(() => void this.obnov(), 120)
  }
  #chyba(t: Tvar) { return this.#vidno[t].filter((k) => !this[t][k]) }
  async obnov(pokus = 0) {
    if (this.#bezi) { this.#znova = true; return }
    this.#bezi = true
    try {
      do {
        this.#znova = false
        const z = TVARY.filter((t) => this.#chyba(t).length)
        // predošlá stránka ešte niečo sťahovala a táto už všetko má
        if (!z.length && this.#caka) z.push('plagat')
        let nove = 0
        for (const t of z) {
          const kluce = this.#vidno[t].slice(0, 200), o = await prikaz<Record<string, string>>('kn_plagaty', { kluce, tvar: t, mam: kluce.filter((k) => this[t][k]) })
          nove += Object.keys(o).length
          Object.assign(this[t], o)
          const v = Object.keys(this[t])
          for (const k of v.slice(0, Math.max(0, v.length - NAJVIAC))) if (!this.#vidno[t].includes(k)) delete this[t][k]
        }
        const chyba = TVARY.filter((t) => this.#chyba(t).length)
        this.#caka = !!chyba.length
        if (chyba.length > 1) { TVARY.reverse(); if (nove || pokus < 2) { clearTimeout(this.#casovac); this.#casovac = setTimeout(() => void this.obnov(nove ? 0 : pokus + 1), 3000) } }
      } while (this.#znova)
    } catch { /* bez obrázka ostane farebná karta s názvom */ } finally { this.#bezi = false }
  }
  zabudni = () => { Object.assign(this, { plagat: {}, siroky: {} }); this.#vidno = { plagat: [], siroky: [] } }
}
export const obrazky = new Obrazky()
poOdpojeni.push(obrazky.zabudni)
/* Po každej udalosti programu sa spýta na to, čo ešte chýba; keď nechýba nič, nepýta sa. */
obnovVzdy.push(async () => void obrazky.obnov())

/* ---- označovanie ---- */
export type Znacka = 'pozrete' | 'oblubene' | 'chcem'
class Znacky {
  #z = new Odlozene()
  /** mení sa po každom odoslanom označení; zoznamy sa potom spýtajú znova */
  zmena = $state(0)
  /** posledné, pre zoznam, ktorý sa znova spýtať nemôže (náhodný výber) */
  posledna = $state.raw<{ kluc: string; co: Znacka; ano: boolean } | null>(null)
  je(t: { kluc: string } & Partial<Record<Znacka, boolean>>, co: Znacka) { return this.#z.je(`${t.kluc} ${co}`, !!t[co]) }
  prepni(t: { kluc: string } & Partial<Record<Znacka, boolean>>, co: Znacka) {
    this.#z.prepni(`${t.kluc} ${co}`, !!t[co], async (ano) => {
      try { await prikaz('kn_oznac', { kluc: t.kluc, co, ano }) } catch (e) { oznam((e as Error).message) }
      this.posledna = { kluc: t.kluc, co, ano }
      this.zmena++
      await obnov()
    })
  }
}
export const znacky = new Znacky()

/** Podľa čoho sa pozná, že zoznamy Kinovny už nie sú rovnaké. */
export const odtlacok = () => JSON.stringify([kn.stav?.filmov, kn.stav?.serialov, kn.stav?.nacitava, znacky.zmena, hra.zmena])

/** Pustí film alebo diel z Kinovny; motor pokračuje tam, kde divák skončil. `false` = účet ho prehrať nesmie. */
export function hrajKn(t: Pick<KnTitul, 'kluc' | 'druh' | 'nazov' | 'zamknute'>): boolean {
  if (t.zamknute || (t.druh !== 'film' && t.druh !== 'diel')) return false
  hra.pust({ druh: t.druh === 'film' ? 'kn_film' : 'kn_diel', kluc: t.kluc }, { nazov: t.nazov })
  return true
}
/** Titul, ktorého podrobnosti sa otvoria; pri diele a sérii je to seriál. */
export const titulKn = (t: KnTitul): KnTitul => (t.serial && t.druh !== 'serial' ? { ...t, kluc: t.serial, druh: 'serial', podnazov: null, pozrete: false, oblubene: false, chcem: false, rozpozerane: null, zostava_min: null, plagat: true } : t)
