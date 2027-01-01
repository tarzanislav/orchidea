<script lang="ts">
  import PrazdneMiesto from '../komponenty/PrazdneMiesto.svelte'
  import type { StanicaTv } from '../komponenty/program/tv'
  import VysledkyTv from '../komponenty/program/VysledkyTv.svelte'
  import { dniArchivu } from '../lib/slovnik'
  import { hladanie as h } from './hladanie.svelte'
  import type { DruhVod, VodTitul } from './most'
  import { otvorStanicu } from './otvorStanicu'
  import { vyber } from './stanice.svelte'
  import { stranaTitulov } from './stranaTitulov.svelte'
  import { app, obnov } from './stav.svelte'
  import Titul from './Titul.svelte'
  import TitulKarta from './TitulKarta.svelte'
  import { mapaStanic } from './tv.svelte'
  import { plagaty } from './vod.svelte'
  import { ziva } from './zivaUdaje.svelte'
  /* Výsledky hľadania v Televízii: stránka je tá istá ako v návrhu, tu dostane skutočné stanice a tituly. */
  const mapa = mapaStanic(), strana = stranaTitulov(() => h)
  const stanice = $derived(h.stanice.map((s) => mapa.podla.get(s.kluc)!))
  const casti = $derived(app.stav?.vod ? ([['film', 'Filmy'], ['serial', 'Seriály']] as const).map(([id, nadpis]) => ({ id, nadpis, t: h.tituly[id] })) : [])
  const chyba = $derived(casti.find((x) => x.t.chyba)?.t.chyba)
  let vidiet = $state<Record<string, [number, number]>>({})
  /* Pri rýchlom posune sa plagáty pýtajú, až keď sa stránka na chvíľu zastaví. */
  $effect(() => {
    const z = casti.flatMap(({ id, t }) => { const [od, po] = vidiet[id] ?? [0, 0]; return Array.from({ length: po - od }, (_, i) => t.na(od + i)) }).filter((t) => t?.plagat).map((t) => t!.kluc)
    void app.stahovanie
    const c = setTimeout(() => void plagaty(z), 120)
    return () => clearTimeout(c)
  })
  $effect(() => {
    if (!Number.isFinite(h.koniec)) return
    const c = setTimeout(() => void obnov(), Math.min(3600, Math.max(20, h.koniec - (app.stav?.teraz ?? 0) + 1)) * 1000)
    return () => clearTimeout(c)
  })
  /* Nové hľadanie začína hore. */
  let koren: HTMLElement | undefined = $state(), bolo = h.hotove
  $effect(() => { if (h.hotove !== bolo) { bolo = h.hotove; koren?.closest('.posuv')?.scrollTo(0, 0) } })
  const archiv = (s: StanicaTv) => (vyber.bez ? '' : ` · ${s.archiv ? `archív ${dniArchivu(s.archiv)}` : dniArchivu(0)}`)
  const pod = (s: StanicaTv) => { if (vyber.bez) return s.skupina; const p = ziva.prave(s.id); return `${p?.teraz?.nazov ?? (!p || p.nacitava ? '…' : 'Bez programu')}${archiv(s)}` }
</script>

{#snippet titul(druh: string, i: number)}{@const t = h.tituly[druh as DruhVod].na(i)}{#if t}<TitulKarta {t} prelet={strana.prelet === t.kluc} otvor={() => strana.otvor(t)} />{:else}<span class="caka"></span>{/if}{/snippet}
{#snippet prazdne()}<PrazdneMiesto ikona="hladat" kresba="nic-sa-nenaslo" nadpis="Nič sa nenašlo" text={app.stav?.vod ? 'Takú stanicu, film ani seriál v televízii nemáš.' : 'Takú stanicu tu nemáš.'}><button class="tl" onclick={() => h.zmen('')}>Zmazať hľadanie</button></PrazdneMiesto>{/snippet}
{#snippet stav()}<p class="zle">{chyba} <button class="odkaz" onclick={() => { for (const x of casti) void x.t.obnov(true) }}>Skúsiť znova</button></p>{/snippet}

<div bind:this={koren} use:strana.pripoj>
  {#if app.titul}{#key app.titul.kluc}<Titul zaklad={app.titul as VodTitul} spat={strana.spat} />{/key}
  {:else}<VysledkyTv text={h.text} {stanice} hraj={!vyber.bez} podStanicou={pod} vidno={h.vidno} otvor={otvorStanicu}
    tituly={casti.map(({ id, nadpis, t }) => ({ id, nadpis, pocet: t.chyba ? 0 : !h.hotove || t.nacitava ? null : t.celkom, vidno: (od: number, po: number) => { vidiet[id] = [od, po]; t.vidno(od, po) } }))} {titul} stav={chyba ? stav : undefined} {prazdne} />{/if}
</div>

<style>
  .caka { display: block; aspect-ratio: 2 / 3; border-radius: var(--r-stred); background: var(--plocha-2); } .zle { color: var(--zle); font-weight: 600; } .odkaz { color: var(--akcent-text); font-weight: 650; text-decoration: underline; }
</style>
