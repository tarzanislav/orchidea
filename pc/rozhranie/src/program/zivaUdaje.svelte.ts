import type { PraveTv, UsekTv } from '../komponenty/program/tv'
import { prikaz, type PraveBezi, type Program, type Relacia, type Usek } from './most'
import { app, nacitajLoga, obnov, obnovStranky, pamat, stavPrisiel } from './stav.svelte'
import { cas } from './tv.svelte'
/* Živá TV: čo práve beží na staniciach, ktoré vidno, a program vybranej stanice. */
const POCKAJ = 250
class Ziva {
  vyb = $state<string | null>(null)
  /** deň programu vybranej stanice, 0 = dnes, -1 = včera */
  den = $state(0)
  pohlad = $state<'mriezka' | 'zoznam'>(pamat.citaj('ziva-pohlad') === 'zoznam' ? 'zoznam' : 'mriezka')
  velkost = $state(Math.min(170, Math.max(80, +(pamat.citaj('ziva-velkost') ?? 100) || 100)))
  viditelne = $state.raw<string[]>([])
  #useky = $state.raw(new Map<string, PraveBezi['stanice'][number]>())
  #program = $state.raw<{ kluc: string; den: number; relacie: Relacia[] | null } | null>(null)
  /** O koľko sa hodiny posunuli od posledného obnovenia; pokrok relácie sa tak hýbe aj bez otázok. */
  posun = $state(0)
  teraz = $derived((app.stav?.teraz ?? 0) + this.posun)
  /** Dopočíta presný čas; volá ho, kto ho práve ukazuje. */
  hodiny() { this.posun = Math.round((performance.now() - stavPrisiel.kedy) / 1000); return this.teraz }
  zobraz = (z: { pohlad?: 'mriezka' | 'zoznam'; velkost?: number }) => { Object.assign(this, z); for (const [k, h] of Object.entries(z)) pamat.pis(`ziva-${k}`, String(h)) }
  #usek(u: Usek | null): UsekTv | null { return u && { ...u, cas: cas(u.od), casDo: cas(u.do), cast: Math.max(0, Math.min(1, (this.teraz - u.od) / (u.do - u.od))) } }
  prave(kluc: string): PraveTv | undefined { const u = this.#useky.get(kluc); return u && { nacitava: u.nacitava, teraz: this.#usek(u.teraz), dalej: this.#usek(u.dalej) } }
  /** Relácie vybranej stanice v zvolenom dni; `null` = ešte neprišli. */
  program = $derived(this.#program && this.#program.kluc === this.vyb && this.#program.den === this.den ? this.#program.relacie : null)
  /** Kedy skončí najbližšia viditeľná relácia; vtedy sa treba spýtať znova. */
  koniec = $derived(Math.min(...[...this.viditelne, this.vyb ?? ''].flatMap((k) => this.#useky.get(k)?.teraz?.do ?? [])))
  vidno = (id: string[]) => { if (id.join() !== this.viditelne.join()) { this.viditelne = id; void obnov() } }
  #cakaj: ReturnType<typeof setTimeout> | undefined
  /** Pri rýchlom prechode šípkami sa na program spýta až pri stanici, na ktorej človek ostane. */
  vyber(kluc: string, den = 0) {
    Object.assign(this, { vyb: kluc, den })
    clearTimeout(this.#cakaj)
    this.#cakaj = setTimeout(() => void obnov(), POCKAJ)
  }
  /** Dopýta sa, čo beží na staniciach, ktoré vidno. */
  async nacitajPrave(kluce: string[]) {
    if (!kluce.length) return
    const o = await prikaz<PraveBezi>('prave_bezi', { stanice: kluce.slice(0, 200) }), m = new Map(this.#useky)
    for (const s of o.stanice) m.set(s.kluc, s)
    this.#useky = m
  }
  async obnov() {
    this.hodiny()
    const kluc = this.vyb, den = this.den, v = [...new Set([...this.viditelne, ...(kluc ? [kluc] : [])])]
    if (!v.length) return
    await this.nacitajPrave(v)
    if (kluc) {
      const p = await prikaz<Program>('program', { stanice: [kluc], den })
      if (kluc === this.vyb && den === this.den) this.#program = { kluc, den, relacie: p.stanice[0]?.relacie ?? null }
    }
    await nacitajLoga(v)
  }
}
export const ziva = new Ziva()
obnovStranky.ziva = () => ziva.obnov()
