import { app, hrajStanicu, staniceSkupiny } from '../lib/stav.svelte'
import { jeOznacena, neda, oz, oznac, videna, vPozriet, kluc } from '../lib/oznacovanie.svelte'
import { dniArchivu, trvanie } from '../lib/slovnik'
import { TEMY, TERAZ, cas, cast, dalej, hodnotenieRelacie, krajinaRelacie, stanice, temyRelacie, teraz as terazNa, titulRelacie, tituly, vZdroji, type Relacia, type Stanica } from '../lib/udaje'
import { jeDrobna } from '../komponenty/program/drobne'
import { pasHodiny, type ModelTv, type PraveTv, type RelaciaTv, type StanicaTv, type UsekTv, type ZnakTv } from '../komponenty/program/tv'
/* Vymyslené stanice a relácie v tvare spoločnej stránky TV program (src/komponenty/program). */
export const DNI = ['Včera', 'Dnes', 'Utorok', 'Streda', 'Štvrtok', 'Piatok', 'Sobota']
export const INE_DNI = ['po 21. 12.', 'ut 22. 12.', 'st 23. 12.', 'št 24. 12.', 'pi 25. 12.', 'so 26. 12.', ...DNI]
const zdrojS = new Map(stanice.map((s) => [s.id, s])), zdrojR = new Map<string, Relacia>()
export const stanicaTv = (s: Stanica): StanicaTv => ({ id: s.id, nazov: s.nazov, skratka: s.skratka, farba: s.farba, pod: `${s.skupina} · ${s.archiv ? `archív ${dniArchivu(s.archiv)}` : dniArchivu(0)}`, skupina: s.skupina, archiv: s.archiv })
const STANICE = new Map(stanice.map((s) => [s.id, stanicaTv(s)]))
/** `pred` = koľko dní dozadu; staršie dni sú v návrhu tie isté relácie v inom poradí. */
export function relaciaTv(s: Stanica, r: Relacia, pred = 0): RelaciaTv {
  const id = kluc(s, r) + (pred ? `~${pred}` : ''), bolo = r.do <= TERAZ, teraz = r.od <= TERAZ && !bolo
  zdrojR.set(id, r)
  return { id, s: STANICE.get(s.id)!, od: r.od, do: r.do, cas: cas(r.od), casDo: cas(r.do), pas: bolo ? 'skor' : teraz ? 'teraz' : pasHodiny(Math.floor(r.od / 60) % 24), teraz, bolo, cast: cast(r),
    kedy: teraz ? `beží do ${cas(r.do)}` : bolo ? `bolo ${cas(r.od)}` : `dnes ${cas(r.od)}`, nazov: r.nazov, titul: titulRelacie(r), druh: r.druh, drobna: jeDrobna(r.nazov, r.do - r.od, r.druh), trvanie: trvanie(r.do - r.od), popis: r.popis, hodnotenie: hodnotenieRelacie(r), temy: temyRelacie(r), forma: r.druh, krajiny: [krajinaRelacie(r)] }
}
const RELACIE = new Map(stanice.map((s) => [s.id, s.program.map((r) => relaciaTv(s, r))]))
export const stanicaNavrhu = (id: string) => STANICE.get(id)!
const usek = (x?: Relacia): UsekTv | null => (x ? { od: x.od, do: x.do, cas: cas(x.od), casDo: cas(x.do), nazov: x.nazov, cast: cast(x) } : null)
export const praveNavrhu = (s: StanicaTv): PraveTv => { const x = zdrojS.get(s.id)!; return { teraz: usek(terazNa(x)), dalej: usek(dalej(x)) } }
export const zdroj = (r: RelaciaTv) => [zdrojS.get(r.s.id)!, zdrojR.get(r.id)!] as const
const vKinovni = (r: RelaciaTv) => app.ano.kinovna && tituly.some((t) => t.nazov === r.nazov && vZdroji(t, 'Kinovna'))
const odporuc = (id: string[], preco: string[]) => id.flatMap((s, i) => { const r = RELACIE.get(s)?.filter((x) => !x.bolo && ['film', 'serial', 'dokument'].includes(x.druh!))[i % 2]; return r ? [{ r, preco: preco[i % preco.length]! }] : [] })
const ZOSTAVY = [{ id: 'plagaty', nazov: 'Dnes večer', relacie: odporuc(['luna', 'fatra', 'orbis', 'dunaj', 'klasik'], ['Vysoko hodnotené', 'Premiéra', 'Chcem vidieť']) }, { id: 'tyzden', nazov: 'Tento týždeň', relacie: odporuc(['meteor', 'fatra2', 'retro'], ['Vybrané vo Večernici', 'Vysoko hodnotené']) }]

export function modelNavrhu(den: string): ModelTv {
  return {
    kluc: app.skupinaProgramu, den, strop: Infinity,
    get stanice() { return staniceSkupiny(app.skupinaProgramu).map((s) => STANICE.get(s.id)!) },
    relacie: (s) => RELACIE.get(s.id)!,
    temy: TEMY, krajiny: ['Slovensko', 'Česko', 'Francúzsko', 'Nórsko', 'Japonsko', 'Spojené štáty'], zostavy: ZOSTAVY,
    get rezim() { return !!oz.rezim },
    ozn: (r) => jeOznacena(...zdroj(r)), neda: (r) => neda(...zdroj(r)), oznac: (r) => oznac(...zdroj(r)), videna: (r) => videna(zdroj(r)[1]),
    znaky(r) {
      const z: ZnakTv[] = []
      if (vKinovni(r)) z.push({ ikona: 'film', text: 'máš v Kinovni', trieda: 'mas' })
      if (oz.stiahnut.includes(r.id)) z.push({ ikona: 'stiahnut', text: 'na stiahnutie' })
      if (oz.pozriet.includes(r.id) || vPozriet(...zdroj(r))) z.push({ ikona: 'oko', text: 'na zhliadnutie', trieda: 'poz' })
      return z
    },
    hrajStanicu: (s) => hrajStanicu(zdrojS.get(s.id)!),
    get ano() { return app.ano },
  }
}
