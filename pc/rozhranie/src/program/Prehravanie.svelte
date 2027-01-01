<script lang="ts">
  import { untrack } from 'svelte'
  import DielyPanel from '../komponenty/prehravac/DielyPanel.svelte'
  import ListaPrehravaca from '../komponenty/prehravac/ListaPrehravaca.svelte'
  import Ovladanie from '../komponenty/prehravac/Ovladanie.svelte'
  import type { Bocne } from '../komponenty/prehravac/prehravac'
  import Roh from '../komponenty/prehravac/Roh.svelte'
  import StanicePanel from '../komponenty/prehravac/StanicePanel.svelte'
  import Ikona from '../komponenty/Ikona.svelte'
  import LogoStanice from '../komponenty/program/LogoStanice.svelte'
  import { trvanie } from '../lib/slovnik'
  import { ODPOCET, hra } from './hra.svelte'
  import { karty } from './kostra.svelte'
  import { prikaz, type KnDetail, type KnSeria, type VodDetail, type VodDiel } from './most'
  import { obrazky } from './kn.svelte'
  import PrehravanieHudby from './PrehravanieHudby.svelte'
  import { obraz } from './obraz.svelte'
  import { okno } from './okno.svelte'
  import { prehravacProgramu } from './prehravac.svelte'
  import { vyber } from './stanice.svelte'
  import { app, nacitajLoga, obnov, obnovVzdy, odtien } from './stav.svelte'
  import { plagaty, vod } from './vod.svelte'
  import { ziva } from './zivaUdaje.svelte'
  /* Prehrávač v programe: ovládanie cez celé okno, obraz v rohu a lišta dole. Lišta patrí do kostry, preto ju dáva `Lista`. */
  let { lista = false }: { /** len lišta dole */ lista?: boolean } = $props()
  const p = prehravacProgramu()
  let kluda = $state(false)
  const s = $derived(hra.s)

  /* Čas sa dopočítava, len kým je ho vidieť; pod skrytým ovládaním sa stránka zobudí, až keď sa má niečo zmeniť. */
  $effect(() => {
    if (!lista || s?.stav !== 'hra') return
    const c = setInterval(hra.tik, 1000)
    return () => clearInterval(c)
  })
  $effect(() => {
    if (lista || !app.velky || kluda || (s?.stav !== 'hra' && !hra.vysielanie)) return
    hra.tik()
    const c = setInterval(() => { hra.tik(); if (untrack(() => hra.vysielanie)) ziva.hodiny() }, 500)
    return () => clearInterval(c)
  })
  $effect(() => {
    if (lista || !app.velky || s?.stav !== 'hra') return
    const teraz = hra.poloha, hranice = [...s.titulky.flatMap((t) => [t.od_ms, t.do_ms]), ...(s.uvod ? [s.uvod.od_ms, s.uvod.do_ms] : []), ...(s.zaver ? [s.zaver.od_ms] : [])].filter((h) => h > teraz)
    if (!hranice.length) return
    const c = setTimeout(hra.tik, Math.min(...hranice) - teraz + 5)
    return () => clearTimeout(c)
  })
  /* Odpočet k ďalšiemu dielu. */
  const odpocitava = $derived(hra.dalsiDiel && hra.sam && s?.stav !== 'pozastavene')
  $effect(() => {
    if (lista || !odpocitava) return
    hra.odpocet = ODPOCET
    const c = setInterval(() => { if (--hra.odpocet <= 0) { clearInterval(c); hra.posli('dalsi') } }, 1000)
    return () => clearInterval(c)
  })
  $effect(() => { if (!lista) obraz.umiestni() })

  /* Čo beží na stanici, ktorá hrá, a na staniciach v paneli. */
  let vidno = $state.raw<string[]>([])
  const pytaj = $derived(!lista && hra.stanica ? [hra.stanica, ...(app.velky && hra.bocne === 'zoznam' ? vidno : [])] : [])
  async function nacitaj() { if (!pytaj.length) return; ziva.hodiny(); await ziva.nacitajPrave(pytaj); await nacitajLoga(pytaj) }
  $effect(() => {
    if (lista) return
    obnovVzdy.push(nacitaj)
    return () => { obnovVzdy.splice(obnovVzdy.indexOf(nacitaj), 1) }
  })
  $effect(() => { void pytaj.join(); const c = setTimeout(() => untrack(() => void nacitaj()), 120); return () => clearTimeout(c) })
  const koniec = $derived(Math.min(...pytaj.flatMap((k) => ziva.prave(k)?.teraz?.do ?? [])))
  $effect(() => {
    if (!Number.isFinite(koniec)) return
    const c = setTimeout(() => void obnov(), Math.min(3600, Math.max(5, koniec - untrack(() => ziva.hodiny()) + 1)) * 1000)
    return () => clearTimeout(c)
  })

  /* Diely série, z ktorej sa pozerá; z IPTV alebo z Kinovny. */
  type Diely = { cislo: number; diely: (VodDiel & { dostupny?: boolean })[] }
  const knDiel = $derived(s?.co?.druh === 'kn_diel'), serialovy = $derived(s?.co?.druh === 'diel' || s?.co?.druh === 'kn_diel')
  const dielKluc = $derived(s?.co && serialovy && 'kluc' in s.co ? String(s.co.kluc) : ''), serial = $derived(dielKluc ? 's' + dielKluc.slice(1).split('.')[0] : null)
  let serie = $state.raw<{ serial: string; kn: boolean; z: Diely[] } | null>(null)
  const seria = $derived(serie?.serial === serial && serie?.kn === knDiel ? serie?.z.find((x) => x.diely.some((d) => d.kluc === dielKluc)) : undefined)
  async function nacitajDiely(serial: string, kn: boolean) {
    if (!kn) { const o = await prikaz<VodDetail>('vod_detail', { kluc: serial, znova: false }); if (!o.nacitava) serie = { serial, kn, z: o.serie }; return }
    const o = await prikaz<KnDetail>('kn_detail', { kluc: serial, znova: false })
    if (o.nacitava) return
    if (!o.serie.some((x) => x.diely.some((d) => d.kluc === dielKluc))) {
      // séria, ktorú hrá motor, ešte nie je načítaná; jej číslo je v názve dielu
      const c = +(/^(\d+)\. séria/.exec(s?.podnazov ?? '')?.[1] ?? 0), x = o.serie.find((y) => y.cislo === c)
      const q = x && !x.nacitane ? await prikaz<{ nacitava: boolean; serie: KnSeria[] }>('kn_seria', { kluc: x.kluc, znova: false }) : null
      if (!q || q.nacitava) return
      serie = { serial, kn, z: q.serie }
    } else serie = { serial, kn, z: o.serie }
  }
  $effect(() => {
    const [k, kn] = [serial, knDiel]
    if (lista || hra.bocne !== 'zoznam' || !k || untrack(() => seria)) return
    void [app.stahovanie, dielKluc]
    untrack(() => void nacitajDiely(k, kn).catch(() => {}))
  })
  $effect(() => { const k = seria?.diely.filter((d) => d.obrazok).map((d) => d.kluc), kn = knDiel; if (k?.length) untrack(() => { if (kn) obrazky.ukaz({ siroky: k }); else void plagaty(k) }) })
  $effect(() => {
    if (lista || hra.bocne !== 'udaje') return
    const c = setInterval(() => void hra.nacitajUdaje(), 2000)
    return () => clearInterval(c)
  })

  function klaves(e: KeyboardEvent) {
    if (lista || !hra.je || e.defaultPrevented) return
    const pise = e.target instanceof HTMLInputElement && e.target.type !== 'range'
    if (e.altKey && e.key.toLowerCase() === 'b') { e.preventDefault(); hra.prehod() }
    else if (e.key === ' ' && !pise && (app.velky || !(e.target instanceof HTMLButtonElement))) { e.preventDefault(); hra.prepni() }
    else if (e.key === 'Escape' && app.velky) { e.preventDefault(); if (hra.bocne) hra.bocne = ''; else hra.zmensi() }
  }
  const popis = $derived(p.m ? (hra.vysielanie && p.m.nadpis !== p.menoStanice ? `${p.menoStanice}: ${p.m.nadpis}` : p.m.nadpis) : '')
</script>

<svelte:window onkeydowncapture={klaves} onresize={obraz.okno} onmouseup={(e) => { if (!lista && e.button === 3 && app.velky) { e.preventDefault(); hra.zmensi() } }} />

{#snippet panel(b: Bocne)}
  {#if b === 'zoznam' && hra.druh === 'tv'}<StanicePanel stanice={vyber.stanice.map((x) => p.mapa.podla.get(x.kluc)!)} je={hra.stanica ?? undefined} prave={(x) => ziva.prave(x.id)} vidno={(id) => { if (id.join() !== vidno.join()) vidno = id }} vyber={(x) => hra.pust({ druh: 'stanica', kluc: x.id }, { panel: true })} />
  {:else if b === 'zoznam' && seria}<DielyPanel diely={seria.diely.filter((d) => d.dostupny !== false).map((d) => ({ id: d.kluc, cislo: d.cislo, nazov: d.nazov ?? 'diel', udaj: [d.dlzka_s ? trvanie(Math.max(1, Math.round(d.dlzka_s / 60))) : '', d.rozpozerane ? 'rozpozerané' : d.pozrete ? 'pozreté' : ''].filter(Boolean).join(', ') }))} je={dielKluc} vyber={(k) => hra.pust({ druh: knDiel ? 'kn_diel' : 'diel', kluc: k }, { panel: true })} obraz={nahlad} />
  {:else}<p class="caka">Načítavam …</p>{/if}
{/snippet}
{#snippet nahlad(k: string)}{@const o = knDiel ? obrazky.daj('siroky', k) : vod.plagaty[k]}{#if o}<img src={o} alt="" />{/if}{/snippet}
{#snippet obal()}{#if p.stanica}<LogoStanice s={p.stanica} v={56} p={19} r={10} />{:else}<i class="film" style:--h={odtien(p.m?.nadpis ?? '')}><Ikona meno="film" v={24} /></i>{/if}{/snippet}

{#if p.m && hra.druh === 'hudba'}<PrehravanieHudby m={p.m} {lista} bind:kluda />
{:else if p.m && lista}{#if !app.velky}<ListaPrehravaca m={p.m} {obal} zvacsi={hra.zvacsi} zavri={hra.zavri} roh={obraz.vPaneli ? undefined : { je: app.okienko, prepni: () => (app.okienko = !app.okienko) }} />{/if}
{:else if p.m}
  {#if app.velky}<Ovladanie m={p.m} bind:bocne={hra.bocne} bind:kluda karty={karty()} {okno} bezObrazu={!hra.obraz} {panel} />
  {:else if obraz.vRohu}<Roh {popis} zvacsi={hra.zvacsi} skry={() => (app.okienko = false)} bezObrazu={!hra.obraz} miesto={obraz.roh} />{/if}
{/if}

<style>
  .caka { padding: 8px 10px; color: var(--text-2); } .film { color: #fff; background: linear-gradient(160deg, oklch(42% 0.09 var(--h)), oklch(27% 0.07 var(--h))); }
</style>
