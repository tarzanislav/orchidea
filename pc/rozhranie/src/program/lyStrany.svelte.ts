import { ly, odtlacokLy } from './ly.svelte'
import { prikaz, type LyAlbum, type LyAlbumCely, type LyHladanie, type LyInterpret, type LyInterpretCely, type LyOblubene, type LyRadenie, type LyRadia, type LySkladba, type LySkladby, type LyStrana, type LyVyber, type LyZoznam } from './most'
import { PoleHladania } from './poleHladania.svelte'
import { app, obnovStranky, type Stranka } from './stav.svelte'
import { Strany } from './strany.svelte'
import type { StlpecSkladieb } from '../komponenty/lyra/TabulkaSkladieb.svelte'
/* Stránky LÝRY. Knižnica je celá v programe, preto sa môže pýtať pri každej zmene výberu; dlhé zoznamy idú po stranách. */
const STLPEC: Record<StlpecSkladieb, string> = { nazov: 'nazov', autor: 'interpret', album: 'album', cas: 'dlzka' }

/** Tabuľka skladieb jedného výberu. */
export class Tabulka extends Strany<LySkladba> {
  trvanie = $state(0)
  podla = $state.raw<{ s: StlpecSkladieb; o: 1 | -1 } | null>(null)
  constructor(readonly vyber: () => LyVyber) {
    super(async (od, pocet) => { const o = await prikaz<LySkladby>('ly_skladby', { co: this.co, od, pocet }); this.trvanie = o.trvanie_s; return o })
  }
  /** To isté ide aj do prehrávača, aby ďalšie skladby išli v poradí, v akom ich človek vidí. */
  get co(): LyVyber { const p = this.podla; return p ? { ...this.vyber(), radenie: `${STLPEC[p.s]}${p.o < 0 ? '-' : ''}` as LyRadenie } : this.vyber() }
  zorad = (s: StlpecSkladieb) => { this.podla = this.podla?.s === s ? (this.podla.o === 1 ? { s, o: -1 } : null) : { s, o: 1 }; void this.nove() }
}
class Albumy extends Strany<LyAlbum> {
  radenie = $state('pridane')
  zanre = $state.raw<string[]>([])
  constructor() { super((od, pocet) => prikaz<LyStrana<LyAlbum>>('ly_albumy', { radenie: this.radenie, zanre: this.zanre, hladat: '', od, pocet })) }
  zmen(z: { radenie?: string; zanre?: string[] }) { Object.assign(this, z); void this.nove() }
}
export const albumy = new Albumy()
export const interpreti = new Strany<LyInterpret>((od, pocet) => prikaz<LyStrana<LyInterpret>>('ly_interpreti', { hladat: '', od, pocet }))
export const skladby = new Tabulka(() => ({ druh: 'skladby' }))
export const naposledy = new Tabulka(() => ({ druh: 'naposledy' }))

class Nacitane<T> {
  u = $state.raw<T | null>(null)
  constructor(readonly ziadost: () => Promise<T>) {}
  async obnov() { this.u = await this.ziadost() }
}
export const radia = new Nacitane(() => prikaz<LyRadia>('ly_radia'))
export const oblubene = { u: new Nacitane(() => prikaz<LyOblubene>('ly_oblubene')), t: new Tabulka(() => ({ druh: 'oblubene' })) }
export const zoznamy = new Nacitane(() => prikaz<LyZoznam[]>('ly_zoznamy'))

/** Otvorený album, interpret alebo zoznam skladieb. */
class Otvorene {
  album = $state.raw<LyAlbumCely | null>(null)
  interpret = $state.raw<LyInterpretCely | null>(null)
  zoznam = $state.raw<LyZoznam | null>(null)
  chyba = $state('')
  t = $state.raw<Tabulka | null>(null)
  #co = ''
  async obnov() {
    const x = app.lyra
    if (!x) return
    if (this.#co !== x.kluc) { this.#co = x.kluc; Object.assign(this, { album: null, interpret: null, zoznam: null, chyba: '' }); this.t = new Tabulka(() => ({ druh: x.druh, kluc: x.kluc })) }
    try {
      if (x.druh === 'album') this.album = await prikaz<LyAlbumCely>('ly_album', { kluc: x.kluc })
      else if (x.druh === 'interpret') this.interpret = await prikaz<LyInterpretCely>('ly_interpret', { kluc: x.kluc })
      else { const z = (await prikaz<LyZoznam[]>('ly_zoznamy')).find((y) => y.kluc === x.kluc); if (!z) throw new Error('Zoznam už nie je.'); this.zoznam = z }
      this.chyba = ''
      await this.t!.obnov()
    } catch (e) { this.chyba = (e as Error).message }
  }
}
export const otvorene = new Otvorene()

/** Hľadanie v LÝRE: interpreti, albumy, skladby a rádiá. */
class HladanieLy extends PoleHladania {
  interpreti = new Strany<LyInterpret>((od, pocet) => prikaz<LyStrana<LyInterpret>>('ly_interpreti', { hladat: this.text, od, pocet }))
  albumy = new Strany<LyAlbum>((od, pocet) => prikaz<LyStrana<LyAlbum>>('ly_albumy', { radenie: 'nazov', zanre: [], hladat: this.text, od, pocet }))
  t = new Tabulka(() => ({ druh: 'skladby', hladat: this.text }))
  u = $state.raw<LyHladanie | null>(null)
  constructor() { super('lyra', 'lyhladat', 'lyalbumy') }
  protected async spytaj(text: string) {
    await Promise.all([prikaz<LyHladanie>('ly_hladaj', { hladat: text, pocet: 60 }).then((u) => { if (text === this.text) this.u = u }), this.interpreti.nove(), this.albumy.nove(), this.t.nove()])
  }
  async obnov() { if (this.hotove) await Promise.all([prikaz<LyHladanie>('ly_hladaj', { hladat: this.hotove, pocet: 60 }).then((u) => (this.u = u)), this.interpreti.obnov(), this.albumy.obnov(), this.t.obnov()]) }
}
export const hladanieLy = new HladanieLy()

/* Stránka sa pýta znova, len keď sa v knižnici, obľúbených alebo zoznamoch niečo zmenilo alebo keď sa práve otvorila. */
const STRANKY: Partial<Record<Stranka, () => Promise<unknown>>> = {
  lyalbumy: () => albumy.obnov(), lyinterpreti: () => interpreti.obnov(), lyskladby: () => skladby.obnov(), lynaposledy: () => naposledy.obnov(), lyradia: () => radia.obnov(),
  lyoblubene: () => Promise.all([oblubene.u.obnov(), oblubene.t.obnov()]), lyzoznamy: () => zoznamy.obnov(), lyhladat: () => hladanieLy.obnov(),
}
let naposledyBolo = ''
/** Nové otvorenie stránky: vypýta si všetko znova. */
export const zastaraloLy = () => { naposledyBolo = '' }
for (const [id, f] of Object.entries(STRANKY) as [Stranka, () => Promise<unknown>][]) {
  obnovStranky[id] = async () => {
    await ly.nacitaj()
    /* Počet rádií v ponuke; zoznam je v programe. */
    if (!radia.u) await radia.obnov()
    /* Rádiá sa overujú na pozadí a pri hrajúcom sa mení, čo hrá; naposledy hrané sa mení s každou skladbou. */
    const samo = id === 'lyradia' || id === 'lyoblubene' ? JSON.stringify(ly.hra?.radio) + (radia.u?.radia.some((r) => r.stav === 'overuje') ? Math.random() : '') : id === 'lynaposledy' ? ly.kluc : ''
    const o = `${id} ${app.lyra?.kluc ?? ''} ${odtlacokLy()} ${samo}`
    if (o === naposledyBolo) return
    naposledyBolo = o
    await (app.lyra ? otvorene.obnov() : f())
  }
}
