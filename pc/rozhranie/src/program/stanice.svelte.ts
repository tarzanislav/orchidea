import { app, cisty } from './stav.svelte'
/* Ktoré stanice TV program ukazuje: Môj program, s archívom, všetky alebo kategória od poskytovateľa. */
export const S_ARCHIVOM = '~archiv', MOJ = '~oblubene', VSETKY = '~vsetky'
const PAMAT = 'pripnute'
class Vyber {
  hladat = $state('')
  pripnute = $state<string[]>(citaj())
  /** Bez IPTV je program z verejných stránok staníc: bez archívu a Môjho programu. */
  bez = $derived(!app.stav?.ucet)
  skupina = $derived(this.bez ? (app.kategorie.some((k) => k.id === app.skupina) ? app.skupina! : VSETKY) : app.skupina ?? (app.stanice.some((s) => s.oblubena) ? MOJ : app.stanice.some((s) => s.archiv > 0) ? S_ARCHIVOM : VSETKY))
  /** Vlastné poradie, rovnaké ako vo Večernici. */
  moje = $derived(app.stanice.filter((s) => s.oblubena).sort((a, b) => a.poradie! - b.poradie!))
  stanice = $derived(this.hladat ? app.stanice.filter((s) => cisty(s.meno).includes(cisty(this.hladat))) : this.skupina === MOJ ? this.moje : app.stanice.filter((s) => this.skupina === VSETKY || (this.skupina === S_ARCHIVOM ? s.archiv > 0 : s.kategoria === this.skupina)))
  /** Kategória bez staníc sa neukáže, pripnuté sú hore. */
  kategorie = $derived.by(() => {
    const pocty = new Map<string | null, number>()
    for (const s of app.stanice) pocty.set(s.kategoria, (pocty.get(s.kategoria) ?? 0) + 1)
    return app.kategorie.map((k) => ({ id: k.id, meno: k.meno, pocet: pocty.get(k.id) ?? 0 })).filter((k) => k.pocet).sort((a, b) => +this.pripnute.includes(b.id) - +this.pripnute.includes(a.id))
  })
  vyber(id: string) { app.skupina = id; this.hladat = '' }
  pripni(id: string) {
    this.pripnute = this.pripnute.includes(id) ? this.pripnute.filter((x) => x !== id) : [...this.pripnute, id]
    if (!app.stav?.testovaci) try { localStorage.setItem(PAMAT, JSON.stringify(this.pripnute)) } catch { /* bez pamäte platí do zatvorenia */ }
  }
}
function citaj(): string[] {
  try { const z: unknown = JSON.parse(localStorage.getItem(PAMAT) ?? '[]'); return Array.isArray(z) ? z.filter((x): x is string => typeof x === 'string') : [] } catch { return [] }
}
export const vyber = new Vyber()
