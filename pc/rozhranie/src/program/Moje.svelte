<script lang="ts">
  import { onMount, tick } from 'svelte'
  import PrazdneMiesto from '../komponenty/PrazdneMiesto.svelte'
  import MojeTv from '../komponenty/program/MojeTv.svelte'
  import type { StanicaTv } from '../komponenty/program/tv'
  import { ukazVybranu } from '../komponenty/program/ZivaTv.svelte'
  import { plynule } from '../lib/prechod'
  import type { DruhVod, VodTitul } from './most'
  import { hrajStanicu } from './hra.svelte'
  import { moje } from './mojeUdaje.svelte'
  import { MOJ, VSETKY, vyber } from './stanice.svelte'
  import { app, chod, obnov, oznam } from './stav.svelte'
  import Titul from './Titul.svelte'
  import TitulKarta from './TitulKarta.svelte'
  import { mapaStanic } from './tv.svelte'
  import { plagaty } from './vod.svelte'
  import { ziva } from './zivaUdaje.svelte'
  /* Obľúbené a História: stránka je tá istá ako v návrhu, tu dostane skutočné stanice a tituly. */
  let { co }: { co: 'oblubene' | 'historia' } = $props()
  const m = $derived(moje[co]), obl = $derived(co === 'oblubene')
  const mapa = mapaStanic()
  const stanice = $derived(obl ? vyber.moje.map((s) => mapa.podla.get(s.kluc)!) : (m.historia ?? []).flatMap((k) => mapa.podla.get(k) ?? []))
  const casti = $derived(app.stav?.vod ? ([['film', 'Filmy'], ['serial', 'Seriály']] as const).map(([id, nadpis]) => ({ id, nadpis, t: m.tituly[id] })) : [])
  const chyba = $derived(casti.find((x) => x.t.chyba)?.t.chyba)
  const caka = $derived(!chyba && (casti.some((x) => x.t.nacitava || x.t.celkom === null) || (!obl && !m.historia)))
  let koren: HTMLElement | undefined = $state(), plocha: HTMLElement | undefined
  let prelet = $state('')
  let vidiet = $state<Record<string, [number, number]>>({})
  /* Pri rýchlom posune sa plagáty pýtajú, až keď sa stránka na chvíľu zastaví. */
  $effect(() => {
    const z = casti.flatMap(({ id, t }) => { const [od, po] = vidiet[id] ?? [0, 0]; return Array.from({ length: po - od }, (_, i) => t.na(od + i)) }).filter((t) => t?.plagat).map((t) => t!.kluc)
    void app.stahovanie
    const c = setTimeout(() => void plagaty(z), 120)
    return () => clearTimeout(c)
  })
  $effect(() => {
    if (!Number.isFinite(m.koniec)) return
    const c = setTimeout(() => void obnov(), Math.min(3600, Math.max(20, m.koniec - (app.stav?.teraz ?? 0) + 1)) * 1000)
    return () => clearTimeout(c)
  })
  onMount(() => {
    const z = m
    plocha = koren?.closest<HTMLElement>('.posuv') ?? undefined
    z.zastaralo()
    void obnov()
    void naMiesto()
    const posun = () => { if (!app.titul) z.posun = plocha!.scrollTop }
    plocha?.addEventListener('scroll', posun, { passive: true })
    return () => plocha?.removeEventListener('scroll', posun)
  })
  /** Vráti stránku tam, kde bola. Počas prechodu prehliadač posun nehlási, preto ho mriežkam ohlási sama. */
  async function naMiesto() { const y = m.posun; await tick(); plocha?.scrollTo(0, y); plocha?.dispatchEvent(new Event('scroll')); await tick() }
  const otvorTitul = (t: VodTitul) => {
    const y = plocha?.scrollTop ?? 0
    prelet = t.kluc
    plynule(async () => { await tick(); prelet = ''; m.posun = y; app.titul = t; await tick(); plocha?.scrollTo(0, 0) })
  }
  function spat() {
    const kluc = app.titul?.kluc
    m.zastaralo()
    plynule(async () => { app.titul = null; await naMiesto(); document.getElementById(`t-${kluc}`)?.focus({ preventScroll: true }) })
    void obnov()
  }
  /** Stanica hrá hneď; po zmenšení je v Živej TV vybraná. */
  function otvor(s: StanicaTv) {
    vyber.vyber(vyber.moje.some((x) => x.kluc === s.id) ? MOJ : VSETKY)
    ukazVybranu()
    hrajStanicu(s)
  }
  const bezi = (s: StanicaTv) => { const p = ziva.prave(s.id); return p?.teraz?.nazov ?? (!p || p.nacitava ? '…' : 'Bez programu') }
</script>

{#snippet titul(druh: string, i: number)}{@const t = m.tituly[druh as DruhVod].na(i)}{#if t}<TitulKarta {t} prelet={prelet === t.kluc} otvor={() => otvorTitul(t)} />{:else}<span class="caka"></span>{/if}{/snippet}
{#snippet prazdne()}<PrazdneMiesto ikona={obl ? 'hviezda' : 'archiv'} kresba={obl ? 'prazdny-stol' : 'stary-den-sa-nenasiel'} nadpis={obl ? 'Obľúbené zatiaľ nemáš' : 'Zatiaľ si nič nesledoval'} text={obl ? 'Klikni na hviezdičku pri stanici, filme alebo seriáli.' : 'Stanice, filmy a seriály, ktoré prehráš, sa ukážu tu.'}><button class="tl" onclick={() => chod('ziva')}>Živá TV</button></PrazdneMiesto>{/snippet}
{#snippet stav()}{#if chyba}<p class="zle">{chyba} <button class="odkaz" onclick={() => { for (const x of casti) void x.t.obnov(true) }}>Skúsiť znova</button></p>{:else}<p class="bezi">Načítavam {obl ? 'obľúbené' : 'históriu'} …</p>{/if}{/snippet}

<div bind:this={koren}>
  {#if app.titul}{#key app.titul.kluc}<Titul zaklad={app.titul} {spat} />{/key}
  {:else}<MojeTv nadpis={obl ? 'Obľúbené' : 'História'} vymazat={obl ? undefined : () => void m.vymaz().then(() => oznam('História je vymazaná'), (e: Error) => oznam(e.message))} nadpisStanic={obl ? 'Môj program' : 'Stanice'} {stanice} zostavit={obl ? () => chod('mojprogram') : undefined}
    {bezi} vidno={m.vidno} {otvor} tituly={casti.map(({ id, nadpis, t }) => ({ id, nadpis, pocet: t.celkom ?? 0, vidno: (od: number, po: number) => { vidiet[id] = [od, po]; t.vidno(od, po) } }))} {titul} stav={chyba || caka ? stav : undefined} {prazdne} />{/if}
</div>

<style>
  .caka { display: block; aspect-ratio: 2 / 3; border-radius: var(--r-stred); background: var(--plocha-2); }
  .bezi { color: var(--text-2); animation: dych 1.4s ease-in-out infinite alternate; } @keyframes dych { to { opacity: 0.45; } } .zle { color: var(--zle); font-weight: 600; } .odkaz { color: var(--akcent-text); font-weight: 650; text-decoration: underline; }
</style>
