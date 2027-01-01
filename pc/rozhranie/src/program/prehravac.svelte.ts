import type { ModelPrehravaca, OsP, StopaP } from '../komponenty/prehravac/prehravac'
import { trvanie } from '../lib/slovnik'
import { hra } from './hra.svelte'
import type { StavPrehravaca } from './most'
import { app, urob } from './stav.svelte'
import { cas, mapaStanic } from './tv.svelte'
/* Skutočný stav motora v tvare spoločného ovládania (src/komponenty/prehravac). Čo motor nevie, v modeli chýba. */
const velke = (t: string) => t && t[0]!.toUpperCase() + t.slice(1)
const hms = (ms: number, dlhe: boolean) => { const z = Math.max(0, Math.floor(ms / 1000)), m = Math.floor(z / 60), d = (x: number) => String(x).padStart(2, '0'); return dlhe ? `${Math.floor(m / 60)}:${d(m % 60)}:${d(z % 60)}` : `${m}:${d(z % 60)}` }
const POMERY: { id: StavPrehravaca['pomer']; text: string }[] = [{ id: 'povodny', text: 'Pôvodný' }, { id: 'vyplnit', text: 'Vyplniť okno' }, { id: '16:9', text: '16 : 9' }, { id: '4:3', text: '4 : 3' }]
const CASY = [['30', '30\u00a0min'], ['60', '1\u00a0h'], ['120', '2\u00a0h']] as const
const FARBY = { bezne: '', hdr10: 'HDR10', hlg: 'HLG' }
const cislo = (n: number) => n.toLocaleString('sk')
/** Do 10 sekúnd je to stále naživo: vysielanie samo chodí s oneskorením. */
const NAZIVO = 10
let vypnutie = $state('')

export function prehravacProgramu() {
  const mapa = mapaStanic()
  const s = $derived(hra.s), tv = $derived(hra.druh === 'tv'), v = $derived(hra.vysielanie)
  const st = $derived(hra.stanica ? mapa.podla.get(hra.stanica) : undefined)
  const menoStanice = $derived(st?.nazov ?? (s?.co?.druh === 'relacia' ? s.podnazov : s?.nazov) ?? 'Stanica')
  const archiv = $derived(!!st?.archiv)
  const zvuky = $derived(s?.stopy.filter((x) => x.druh === 'zvuk') ?? []), titulky = $derived(s?.stopy.filter((x) => x.druh === 'titulky') ?? [])
  const os = $derived.by((): OsP | undefined => {
    if (!s) return undefined
    if (v) {
      if (v.od === null || v.do === null) return undefined
      const { od } = v, dlzka = v.do - v.od, x = (t: number) => Math.max(0, Math.min(1, (t - od) / dlzka)), kedy = (p: number) => cas(Math.round(od + p * dlzka))
      return { p: x(v.miesto), zivy: x(v.t), lavy: kedy(x(v.miesto)), pravy: cas(v.do), cas: kedy, kapitoly: [], posun: archiv ? (p) => hra.posunNaCas(od + p * dlzka) : undefined }
    }
    const t = s.trvanie_ms
    if (!t || s.zivo) return undefined
    const dlhe = t >= 3600000, naCase = (p: number) => hms(p * t, dlhe), r = s.relacia
    const kapitoly = s.kapitoly.length ? s.kapitoly.map((k) => ({ x: k.od_ms / t, nazov: k.nazov })) : r ? [{ x: 0, nazov: 'Pred začiatkom' }, { x: r.od_ms / t, nazov: s.nazov }, { x: r.do_ms / t, nazov: 'Po skončení' }].filter((k) => k.x < 1) : []
    return { p: Math.min(1, hra.poloha / t), lavy: hms(hra.poloha, dlhe), pravy: `−${hms(t - hra.poloha, dlhe)}`, spolu: hms(t, dlhe), cas: naCase, kapitoly, posun: (p) => hra.posunNa(p * t) }
  })
  const pozadu = $derived(v && v.pozadu > NAZIVO ? v.pozadu : 0)
  const diel = $derived(!!(s?.dalsi || s?.predosly))
  const stopa = (x: StavPrehravaca['stopy'][number], druh: 'zvuk' | 'titulky'): StopaP => ({ id: String(x.id), text: velke(x.meno), pod: [x.podrobnosti, x.vynutene ? 'len cudzie vety' : ''].filter(Boolean).join(', '), je: x.oznacena, vyber: () => hra.posli('stopa', { druh, id: x.id }) })
  const posunStopy = (druh: 'zvuk' | 'titulky', nazov: string, z: StavPrehravaca['stopy'], krok: number, max: number, text: (n: number) => string) => {
    const o = z.find((x) => x.oznacena)
    return o ? [{ nazov, text: text(o.posun_ms), zmen: (k: number) => hra.posli('posun_stopy', { druh, o_ms: Math.max(-max, Math.min(max, o.posun_ms + k * krok)) }) }] : []
  }
  const vypnut = $derived(s?.vypnut_o)
  const chyba = $derived(s?.stav === 'chyba' ? s.chyba : undefined)
  const vyraz = $derived(hra.poloha)
  const udaje = $derived.by((): [string, string][] | null => {
    const u = hra.udaje, o = zvuky.find((x) => x.oznacena), miesta = (z: { poloha_ms: number; dovod: string; medzera_ms: number }[]) => z.slice(0, 4).map((m) => `${hms(m.poloha_ms, false)} ${m.dovod}, ${m.medzera_ms} ms`).join('; ')
    if (!u) return null
    const z: [string, string | null | undefined][] = [
      ['Obraz', u.obraz && [`${u.obraz.sirka} × ${u.obraz.vyska}`, `${u.obraz.bitov} bitov`, FARBY[u.obraz.farby], u.obraz.jas ? `${cislo(u.obraz.jas)} cd/m²` : ''].filter(Boolean).join(', ')],
      ['Dekóduje', u.obraz ? (u.dekoduje_karta ? 'grafická karta' : 'procesor') : null], ['Grafická karta', u.karta_zlyhala], ['Zvuk', o && [o.meno, o.podrobnosti].filter(Boolean).join(', ')],
      ['Zobrazené snímky', cislo(u.zobrazenych)], ['Vynechané snímky', cislo(u.vynechanych)], ['Kde vynechal', miesta(u.vynechane)], ['Prerušenia zvuku', cislo(u.prerusenia_zvuku)], ['Kde stíchol', miesta(u.prerusenia)],
    ]
    return z.filter((x): x is [string, string] => !!x[1])
  })

  const vypni = (): ModelPrehravaca['volby'][number] => ({ id: 'vypnut', nazov: vypnut?.zostava_min ? `Vypnúť prehrávanie, o ${trvanie(vypnut.zostava_min)}` : 'Vypnúť prehrávanie', vybrane: !vypnut ? '' : vypnut.po_dieli ? 'diel' : vypnutie, moznosti: [{ id: '', text: 'Nevypínať' }, ...(diel && hra.druh === 'video' ? [{ id: 'diel', text: 'Po tomto diele' }] : []), ...CASY.map(([id, text]) => ({ id, text }))],
    zmen: (x) => { vypnutie = x; hra.posli('vypnut_o', x === 'diel' ? { po_dieli: true } : { min: x ? +x : null }) } })
  const spat = (): ModelPrehravaca['spat'] => hra.druha && { nazov: hra.druha.nazov, ikona: hra.druha.co.druh === 'stanica' || hra.druha.co.druh === 'relacia' ? 'ziva' : 'film', urob: hra.prehod }
  /** Hudba a rádio: to isté ovládanie, bez obrazu a stôp. */
  const hudba = (s: StavPrehravaca): ModelPrehravaca => {
    const radio = s.co?.druh === 'radio', nazov = s.nazov || hra.nazov
    return {
      nadpis: nazov, pod: s.podnazov ?? '', bezi: hra.bezi, prepni: hra.prepni, stav: s.stav === 'nacitava' ? 'nacitava' : s.stav === 'chyba' ? 'chyba' : 'hra', caka: radio ? (s.pokus > 1 ? `Spojenie vypadlo, skúšam to znova (${s.pokus}. pokus) …` : 'Pripájam sa na rádio …') : 'Pripravujem skladbu …',
      chyba: chyba && { nadpis: radio ? `${nazov} nehrá` : 'Skladba sa nedá prehrať', text: chyba.text, kresba: chyba.znova && radio ? 'bez-internetu' : undefined, znova: chyba.znova ? () => hra.posli('pokracovat') : undefined, dalsia: s.dalsi ? { text: radio ? 'Ďalšie rádio' : 'Ďalšia skladba', urob: () => hra.posli('dalsi') } : { text: 'Zavrieť', urob: hra.zavri } },
      os: radio ? undefined : os, nazivo: radio ? { text: 'Naživo', je: !chyba } : undefined,
      predosly: s.predosly || !radio ? { text: 'Predchádzajúca', urob: () => hra.posli('predosly') } : undefined, dalsi: s.dalsi ? { text: 'Ďalšia', urob: () => hra.posli('dalsi') } : undefined,
      hlasitost: s.hlasitost, ticho: s.stlmene || !s.hlasitost, zmenHlasitost: (n) => hra.hlasitost(n), stis: hra.stis, zvuky: [], titulky: [], kroky: [], volby: [vypni()], titulok: [], velkostTitulkov: 100,
      zoznam: radio ? undefined : { nadpis: 'Rad skladieb', tlacidlo: 'Rad skladieb' }, spat: spat(), zmensi: hra.zmensi,
    }
  }

  const m = $derived.by((): ModelPrehravaca | null => {
    if (!s?.co || !hra.je) return null
    if (hra.druh === 'hudba') return hudba(s)
    const nadpis = v ? v.nazov || menoStanice : s.nazov || (tv ? menoStanice : hra.nazov), nacitava = tv ? `Pripájam sa na stanicu ${menoStanice} …` : 'Pripravujem prehrávanie …'
    return {
      nadpis, pod: v ? (v.od !== null ? `${menoStanice} · ${cas(v.od)} – ${cas(v.do!)}` : nadpis === menoStanice ? '' : menoStanice) : s.co.druh === 'relacia' ? `Z archívu, ${menoStanice}` : (s.podnazov ?? ''), podKratko: v ? (nadpis === menoStanice ? '' : menoStanice) : undefined,
      bezi: hra.bezi, prepni: hra.prepni, stav: s.stav === 'nacitava' ? 'nacitava' : s.stav === 'chyba' ? 'chyba' : 'hra', caka: s.pokus > 1 ? `Spojenie vypadlo, skúšam to znova (${s.pokus}. pokus) …` : nacitava,
      chyba: chyba && { nadpis: tv ? `Stanica ${menoStanice} nehrá` : 'Nedá sa prehrať', text: chyba.text, kresba: chyba.znova ? 'bez-internetu' : undefined, znova: chyba.znova ? () => hra.posli('pokracovat') : undefined, dalsia: tv ? { text: 'Ďalšia stanica', urob: () => hra.vedla(1) } : { text: 'Zavrieť', urob: hra.zavri } },
      os, skok: v ? (archiv && v.od !== null ? { spat: () => hra.skoc(-10), vpred: pozadu ? () => hra.skoc(10) : undefined } : undefined) : os ? { spat: () => hra.skoc(-10), vpred: () => hra.skoc(10) } : undefined,
      ...(tv ? { predosly: { text: 'Predchádzajúca stanica', urob: () => hra.vedla(-1) }, dalsi: { text: 'Ďalšia stanica', urob: () => hra.vedla(1) } }
        : { predosly: s.predosly ? { text: 'Predchádzajúci diel', urob: () => hra.posli('predosly') } : undefined, dalsi: s.dalsi ? { text: 'Ďalší diel', urob: () => hra.posli('dalsi') } : undefined }),
      hlasitost: s.hlasitost, ticho: s.stlmene || !s.hlasitost, zmenHlasitost: (n) => hra.hlasitost(n), stis: hra.stis,
      nazivo: v ? { text: pozadu ? `Pozadu ${pozadu < 60 ? `${Math.round(pozadu)}\u00a0s` : trvanie(Math.round(pozadu / 60))}` : 'Naživo', je: !pozadu && !chyba, urob: hra.nazivo, potom: v.dalej ? `Potom ${v.dalej.cas} ${v.dalej.nazov}` : undefined } : undefined,
      uvod: s.uvod && vyraz >= s.uvod.od_ms && vyraz < s.uvod.do_ms - 1000 ? () => hra.posunNa(s.uvod!.do_ms) : undefined,
      dalsiDiel: hra.dalsiDiel ? { nazov: s.dalsi!.nazov, odpocet: hra.sam ? hra.odpocet : null, pust: () => hra.posli('dalsi'), ostan: s.stav === 'skoncene' ? { text: 'Zavrieť', urob: hra.zavri } : { text: 'Dopozerať titulky', urob: () => (hra.ostat = true) } } : undefined,
      zvuky: zvuky.map((x) => stopa(x, 'zvuk')), titulky: titulky.length ? [{ id: 'nic', text: 'Vypnuté', je: !titulky.some((x) => x.oznacena), vyber: () => hra.posli('stopa', { druh: 'titulky', id: null }) }, ...titulky.map((x) => stopa(x, 'titulky'))] : [],
      kroky: [
        ...(titulky.length ? [{ nazov: 'Veľkosť titulkov', text: `${app.stav?.titulky_velkost ?? 100} %`, zmen: (o: number) => { const n = Math.max(70, Math.min(160, (app.stav?.titulky_velkost ?? 100) + o * 10)); if (app.stav) app.stav.titulky_velkost = n; void urob('nastav', { kluc: 'titulky_velkost', hodnota: String(n) }) } }] : []),
        ...posunStopy('titulky', 'Titulky neskôr', titulky, 100, 60000, (n) => `${(n / 1000).toLocaleString('sk')} s`), ...posunStopy('zvuk', 'Zvuk neskôr', zvuky, 50, 2000, (n) => `${n} ms`),
      ],
      prepinace: [{ id: 'vyrovnat', nazov: 'Vyrovnať hlasitosť', opis: 'Tiché dialógy hlasnejšie, výbuchy tichšie', je: s.vyrovnanie, zmen: (ano) => hra.posli('vyrovnanie', { ano }), kde: 'zvuk' }],
      volby: [
        { id: 'pomer', nazov: 'Obraz', moznosti: POMERY, vybrane: s.pomer, zmen: (x) => hra.posli('pomer', { hodnota: x }) },
        vypni(),
      ],
      titulok: s.titulky.filter((x) => vyraz >= x.od_ms && vyraz < x.do_ms).map((x) => ({ text: x.text, hore: x.poloha === 'hore', kurziva: x.kurziva })), velkostTitulkov: app.stav?.titulky_velkost ?? 100,
      zoznam: tv ? { nadpis: 'Stanice', tlacidlo: 'Stanice' } : s.co.druh === 'diel' || s.co.druh === 'kn_diel' ? { nadpis: 'Diely', tlacidlo: 'Diely' } : undefined, udaje: { riadky: udaje, otvor: () => void hra.nacitajUdaje() },
      spat: spat(),
      cela: { je: s.cela_obrazovka, prepni: () => hra.posli('cela_obrazovka', { ano: !s.cela_obrazovka }) }, zmensi: hra.zmensi,
    }
  })
  return { get m() { return m }, get stanica() { return st }, get menoStanice() { return menoStanice }, mapa }
}
