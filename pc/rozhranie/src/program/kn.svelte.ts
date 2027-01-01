import { Odlozene } from './odlozene.svelte'
import { SkladObrazkov } from './sklad.svelte'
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
export const obrazky = new SkladObrazkov('kn_plagaty', ['siroky', 'plagat'])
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
