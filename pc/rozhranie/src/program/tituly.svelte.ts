import { prikaz, type DruhVod, type VodTitul, type VodZoznam } from './most'
import { Strany } from './strany.svelte'
/** Tituly jedného druhu z IPTV: obľúbené, pozerané alebo nájdené. */
export class Tituly extends Strany<VodTitul> {
  /** čo sa hľadá; bez toho sa ukážu `moje` */
  #hladat = ''
  constructor(druh: DruhVod, moje: 'oblubene' | 'historia' | null) {
    super((od, pocet, znova) => prikaz<VodZoznam>('vod_zoznam', { druh, kategoria: null, moje, hladat: this.#hladat, radenie: moje === 'historia' ? '' : 'nazov', od, pocet, znova }))
  }
  hladaj(text: string) { this.#hladat = text; return this.nove() }
}
