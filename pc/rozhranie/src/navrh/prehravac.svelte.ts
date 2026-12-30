import type { ModelPrehravaca, StopaP } from '../komponenty/prehravac/prehravac'
import { trvanie } from '../lib/slovnik'
import { DIELOV, app, dalsia, dlzka as trvanieS, druha, hms as cislo, oznam, prehod, zvacsi } from '../lib/stav.svelte'
import { otvoritNavrhu } from './otvorit.svelte'
import { cas, cast, dalej, diely, podrobnosti, teraz } from '../lib/udaje'
/* Prehrávač s vymyslenými údajmi v tvare spoločného ovládania (src/komponenty/prehravac). Volá sa pri vytvorení súčasti. */
const velke = (s: string) => s[0]!.toUpperCase() + s.slice(1)
const jazyk = (s: string) => velke(s).replace(/^Český/, 'Čeština').replace(/^Slovenský/, 'Slovenčina').replace(/^Pôvodný/, 'Pôvodný zvuk')
const KAPITOLY: [number, string][] = [[0, 'Úvod'], [0.17, 'Volanie z hmly'], [0.41, 'Príliv'], [0.66, 'Druhý breh'], [0.88, 'Ráno']]
const VYSTUPY = [['predvoleny', 'Podľa Windows', 'Reproduktory'], ['tv', 'Televízor (HDMI)', undefined], ['sluchadla', 'Slúchadlá', undefined]] as const
let ticho = 0
export function prehravacNavrhu(celeOkno: boolean) {
  const h = $derived(app.hra!)
  const obraz = $derived(h.druh === 'video' || h.druh === 'tv'), hudba = $derived(h.druh === 'hudba')
  const archiv = $derived(h.druh === 'tv' && h.pod.startsWith('Z archívu'))
  const r = $derived(h.stanica ? teraz(h.stanica) : undefined)
  const nazivo = $derived(h.druh === 'tv' && !archiv)
  const zivy = $derived(cast(r))
  /* Živé vysielanie sa dá posunúť späť po začiatok relácie, ak má stanica archív. */
  const p = $derived(nazivo ? Math.min(app.pozicia, zivy) : app.pozicia)
  const dlzka = $derived(nazivo && r ? (r.do - r.od) * 60 : trvanieS(h))
  const pozadu = $derived(nazivo && r ? Math.round((zivy - p) * (r.do - r.od)) : 0)
  const hms = (s: number) => cislo(s, dlzka >= 3600)
  const naCase = (x: number) => (nazivo && r ? cas(Math.round(r.od + x * (r.do - r.od))) : hms(x * dlzka))
  const spat = $derived(druha())

  let vybZvuk = $state<number | null>(null), velkostT = $state(100), posunT = $state(0), posunZ = $state(0), pomer = $state('Pôvodný'), casovac = $state('Nevypínať'), verzia = $state('Automaticky')
  const zvuky = $derived((h.titul?.zvuk ?? ['slovenský 2.0', 'pôvodný 5.1']).map(jazyk))
  const titulky = $derived(h.vlastne ? [] : ['Vypnuté', ...(h.titul?.titulky ?? ['slovenské']).map(velke), ...(h.titul ? ['České, len cudzie vety'] : [])])
  /* Pravidlo ako na krabičke: zvuk čeština, slovenčina, pôvodný; titulky len k cudziemu zvuku. */
  const autoZvuk = $derived(Math.max(0, ['Čeština', 'Slovenčina'].map((j) => zvuky.findIndex((z) => z.startsWith(j))).find((i) => i >= 0) ?? 0))
  const zvuk = $derived(vybZvuk ?? autoZvuk)
  const tit = $derived(app.titulky ?? (/^(Čeština|Slovenčina)/.test(zvuky[zvuk]!) ? 0 : Math.max(1, titulky.indexOf('České'))))
  const stopy = (z: string[], je: number, vyber: (i: number) => void): StopaP[] => z.map((text, i) => ({ id: text, text, je: je === i, vyber: () => vyber(i) }))
  const mozne = (z: string[]) => z.map((x) => ({ id: x, text: x }))
  const dalsie = $derived(h.vlastne ? h.vlastne.z[h.vlastne.i + 1] : undefined)
  const koniec = $derived((h.diel ? h.diel[1] < DIELOV - 1 : !!dalsie) && p > 0.965)
  /* Po pokračovaní od zapamätaného miesta sa chvíľu ponúka začiatok. */
  let odVtedy = $state(false)
  $effect(() => { if (!celeOkno || !h.vlastne?.z[h.vlastne.i]!.od) return void (odVtedy = false); odVtedy = true; const c = setTimeout(() => (odVtedy = false), 10000); return () => clearTimeout(c) })
  let ostat = $state(false), odpocet = $state(10)
  $effect(() => {
    if (!celeOkno || !koniec || ostat) return void (odpocet = 10)
    const c = setInterval(() => { if (app.hra_bezi && --odpocet <= 0) { clearInterval(c); odpocet = 10; dalsia(1) } }, 1000)
    return () => clearInterval(c)
  })
  const posun = (s: number) => (app.pozicia = Math.max(0, Math.min(nazivo ? zivy : 1, p + s / dlzka)))
  const vypni = { id: 'vypnut', nazov: 'Vypnúť prehrávanie', zmen: (x: string) => { casovac = x; if (x !== 'Nevypínať') oznam(`Prehrávanie sa vypne: ${x.toLowerCase()}`) } }
  const vedla = $derived(h.vlastne ? ['Predchádzajúce video', 'Ďalšie video'] : h.diel ? ['Predchádzajúci diel', 'Ďalší diel'] : r ? ['Predchádzajúca stanica', 'Ďalšia stanica'] : ['Predchádzajúca', 'Ďalšia'])
  const m = $derived<ModelPrehravaca>({
    nadpis: nazivo ? (r?.nazov ?? h.nazov) : h.nazov, pod: nazivo ? `${h.nazov}${r ? ` · ${cas(r.od)} – ${cas(r.do)}` : ''}` : h.pod, podKratko: r ? h.nazov : h.pod,
    bezi: app.hra_bezi, prepni: () => (app.hra_bezi = !app.hra_bezi), stav: app.video, caka: h.druh === 'tv' ? `Pripájam sa na stanicu ${h.nazov} …` : 'Pripravujem prehrávanie …',
    chyba: { nadpis: h.druh === 'tv' ? `Stanica ${h.nazov} neodpovedá` : 'Film sa nepodarilo prehrať', text: 'Skúsil som to trikrát. Ostatné stanice z tohto zdroja fungujú, takže chyba bude na strane stanice.', kresba: app.ano.kresby ? 'bez-internetu' : undefined, znova: () => { app.video = 'nacitava'; setTimeout(() => (app.video = 'hra'), 1300) }, dalsia: { text: 'Ďalšia stanica', urob: () => dalsia(1) } },
    os: h.druh === 'radio' ? undefined : { p, zivy: nazivo ? zivy : undefined, lavy: naCase(p), pravy: nazivo ? (r ? cas(r.do) : '') : `−${hms((1 - p) * dlzka)}`, spolu: nazivo ? undefined : hms(dlzka), cas: naCase, kapitoly: h.druh === 'video' && !h.vlastne ? KAPITOLY.map(([x, nazov]) => ({ x, nazov })) : [], posun: nazivo && !h.stanica?.archiv ? undefined : (x) => (app.pozicia = x) },
    skok: obraz && (!nazivo || h.stanica?.archiv) ? { spat: () => posun(-10), vpred: nazivo && !pozadu ? undefined : () => posun(10) } : undefined,
    ...(h.vlastne ? { predosly: h.vlastne.i ? { text: vedla[0]!, urob: () => dalsia(-1) } : undefined, dalsi: dalsie ? { text: vedla[1]!, urob: () => dalsia(1) } : undefined } : h.druh !== 'video' || h.diel ? { predosly: { text: vedla[0]!, urob: () => dalsia(-1) }, dalsi: { text: vedla[1]!, urob: () => dalsia(1) } } : {}),
    maxHlasitost: obraz ? 200 : undefined, otvorit: obraz ? otvoritNavrhu : undefined,
    odZaciatku: odVtedy ? () => { odVtedy = false; app.pozicia = 0 } : undefined,
    hlasitost: app.hlasitost, ticho: !app.hlasitost, zmenHlasitost: (n) => (app.hlasitost = n), stis: () => { if (app.hlasitost) { ticho = app.hlasitost; app.hlasitost = 0 } else app.hlasitost = ticho || 70 },
    nazivo: h.druh === 'radio' ? { text: 'Naživo', je: true } : nazivo ? { text: pozadu ? `Pozadu ${trvanie(pozadu)}` : 'Naživo', je: !pozadu, urob: () => (app.pozicia = 1), potom: h.stanica && dalej(h.stanica) ? `Potom ${cas(dalej(h.stanica)!.od)} ${dalej(h.stanica)!.nazov}` : undefined } : undefined,
    navyse: app.rychlost !== 1 ? `${app.rychlost.toLocaleString('sk')}×` : undefined,
    uvod: h.diel && p > 0.008 && p < 0.05 ? () => (app.pozicia = 0.05) : undefined,
    dalsiDiel: koniec && !ostat ? { nazov: dalsie ? dalsie.nazov : `${h.diel![1] + 2}. ${diely[h.diel![1] + 1]![0]}`, odpocet, pust: () => dalsia(1), ostan: { text: 'Dopozerať titulky', urob: () => (ostat = true) } } : undefined,
    zvuky: obraz ? stopy(zvuky, zvuk, (i) => (vybZvuk = i)) : [], titulky: stopy(titulky, tit, (i) => (app.titulky = i)),
    kroky: [
      { nazov: 'Veľkosť titulkov', text: `${velkostT} %`, zmen: (o) => (velkostT = Math.max(70, Math.min(160, velkostT + o * 10))) },
      { nazov: 'Titulky neskôr', text: `${posunT.toLocaleString('sk')} s`, zmen: (o) => (posunT = Math.round((posunT + o * 0.1) * 10) / 10) },
      { nazov: 'Zvuk neskôr', text: `${posunZ} ms`, zmen: (o) => (posunZ += o * 50) },
    ],
    prepinace: obraz ? [
      { id: 'vyrovnat', nazov: 'Vyrovnať hlasitosť', opis: 'Tiché dialógy hlasnejšie, výbuchy tichšie', je: app.vyrovnat, zmen: (x) => (app.vyrovnat = x), kde: 'zvuk' },
      { id: 'orezat', nazov: 'Orezať čierne pruhy', opis: 'Obraz sa zväčší asi po šiestich sekundách', je: app.orezat, zmen: (x) => (app.orezat = x), kde: 'obraz' },
    ] : undefined,
    vystupy: obraz ? { z: VYSTUPY.map(([id, text, pod]) => ({ id, text, pod, je: app.vystup === id, vyber: () => (app.vystup = id) })), otvor: () => {} } : undefined,
    poznamka: h.diel ? 'Zvuk a titulky si program zapamätá pre celý seriál.' : undefined,
    volby: obraz ? [
      ...(h.vlastne ? [] : [{ id: 'kvalita', nazov: 'Kvalita', moznosti: mozne(['Automaticky', ...(h.titul ? podrobnosti(h.titul).verzie.map((v) => v.nazov) : ['1080p', '720p'])]), vybrane: verzia, zmen: (x: string) => (verzia = x) }]),
      ...(nazivo ? [] : [{ id: 'rychlost', nazov: 'Rýchlosť', moznosti: mozne(['0,75×', '1×', '1,25×', '1,5×', '2×']), vybrane: `${app.rychlost.toLocaleString('sk')}×`, zmen: (x: string) => (app.rychlost = +x.replace('×', '').replace(',', '.')) }]),
      { id: 'pomer', nazov: 'Obraz', moznosti: mozne(['Pôvodný', 'Vyplniť okno', '16 : 9', '4 : 3']), vybrane: pomer, zmen: (x) => (pomer = x) },
      { ...vypni, moznosti: mozne(['Nevypínať', ...(h.diel ? ['Po tomto diele'] : dalsie ? ['Po tomto videu'] : []), '30\u00a0min', '1\u00a0h', '2\u00a0h']), vybrane: casovac },
    ] : [{ ...vypni, moznosti: mozne(['Nevypínať', '30\u00a0min', '1\u00a0h', '2\u00a0h']), vybrane: casovac }],
    udaje: { riadky: [['Obraz', '1920 × 1080, 8 bitov'], ['Dekóduje', 'grafická karta'], ['Zvuk', 'Dolby Digital 5.1'], ['Vynechané snímky', '0'], ['Prerušenia zvuku', '0']], otvor: () => {} },
    titulok: tit && h.druh === 'video' && !h.vlastne && app.video === 'hra' && !(koniec && !ostat) ? [{ text: 'Signál je dnes silnejší. Akoby niekto\nsvietil naspäť.' }] : [], velkostTitulkov: velkostT,
    zoznam: hudba ? { nadpis: 'Rad skladieb', tlacidlo: 'Rad skladieb' } : h.vlastne ? (h.vlastne.z.length > 1 ? { nadpis: h.vlastne.odkial, tlacidlo: 'Videá v priečinku' } : undefined) : h.diel ? { nadpis: `Diely, ${h.diel[0]}. séria`, tlacidlo: 'Diely' } : h.druh === 'tv' ? { nadpis: 'Stanice', tlacidlo: 'Stanice' } : undefined,
    spat: spat ? { nazov: spat.hra.nazov, ikona: spat.hra.druh === 'tv' ? 'ziva' : 'film', urob: prehod } : undefined,
    cela: obraz ? { je: false, prepni: () => { if (document.fullscreenElement) void document.exitFullscreen(); else document.documentElement.requestFullscreen?.().catch(() => oznam('Prehliadač celú obrazovku nedovolil, v programe pôjde')) } } : undefined,
    vlastneOkno: obraz ? () => { zvacsi(false, true); oznam('V programe sa obraz otvorí vo vlastnom okne, ktoré ostáva navrchu') } : undefined,
    zmensi: () => { zvacsi(false, true); if (!obraz) oznam('Prehráva sa ďalej v lište dole') },
  })
  return { get m() { return m } }
}
