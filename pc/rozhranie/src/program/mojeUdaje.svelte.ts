import { prikaz, type DruhVod, type PozrietRelacia } from './most'
import { app, nacitajLoga, obnov, obnovStranky } from './stav.svelte'
import { hra } from './hra.svelte'
import { Tituly } from './tituly.svelte'
import { znovaPlagaty } from './vod.svelte'
import { ziva } from './zivaUdaje.svelte'
/* Moje v Televízii: Obľúbené, História a Na zhliadnutie. */
class Moje {
  tituly: Record<DruhVod, Tituly>
  /** pozerané stanice od poslednej; pri Obľúbených je to Môj program */
  historia = $state.raw<string[] | null>(null)
  viditelne = $state.raw<string[]>([])
  /** kde bola stránka posunutá */
  posun = 0
  #stare = true
  #odtlacok = ''
  constructor(readonly co: 'oblubene' | 'historia') { this.tituly = { film: new Tituly('film', co), serial: new Tituly('serial', co) } }
  vidno = (id: string[]) => { if (id.join() !== this.viditelne.join()) { this.viditelne = id; void obnov() } }
  /** Kedy skončí najbližšia viditeľná relácia; vtedy sa treba spýtať znova. */
  koniec = $derived(Math.min(...this.viditelne.flatMap((k) => ziva.prave(k)?.teraz?.do ?? [])))
  /** Stránka sa otvorila alebo sa na nej niečo zmenilo: tituly si pri najbližšom obnovení vypýta znova. */
  zastaralo() { this.#stare = true }
  async obnov() {
    if (!app.stav?.ucet || app.titul) return
    if (this.co === 'historia') this.historia = await prikaz<string[]>('historia')
    if (app.stav.vod) {
      const o = JSON.stringify([app.stahovanie?.navrh.map((p) => p.kluc), app.stahovanie?.ulohy.map((u) => [u.id, u.stav]), hra.zmena])
      const z = Object.values(this.tituly).filter((t) => this.#stare || t.nacitava || o !== this.#odtlacok)
      this.#stare = false
      this.#odtlacok = o
      znovaPlagaty()
      await Promise.all(z.map((t) => t.obnov()))
    }
    await ziva.nacitajPrave(this.viditelne)
    await nacitajLoga(this.viditelne)
  }
  async vymaz() { await prikaz('historia', { urob: 'vymazat' }); this.zastaralo(); await obnov() }
}
export const moje = { oblubene: new Moje('oblubene'), historia: new Moje('historia') }

class Pozriet {
  polozky = $state.raw<PozrietRelacia[] | null>(null)
  /** o koľko sa hodiny posunuli od posledného obnovenia */
  posun = $state(0)
  teraz = $derived((app.stav?.teraz ?? 0) + this.posun)
  /** Kedy sa najbližšia relácia začne alebo skončí; vtedy sa presunie do inej skupiny. */
  zmena = $derived(Math.min(...(this.polozky ?? []).flatMap((p) => [p.od, p.do]).filter((t) => t > (app.stav?.teraz ?? 0))))
  async obnov() {
    this.posun = 0
    this.polozky = (await prikaz<{ polozky: PozrietRelacia[] }>('na_zhliadnutie')).polozky
    await nacitajLoga(this.polozky.map((p) => p.stanica))
  }
}
export const pozriet = new Pozriet()
obnovStranky.oblubene = () => moje.oblubene.obnov()
obnovStranky.historia = () => moje.historia.obnov()
obnovStranky.pozriet = () => pozriet.obnov()
