<script lang="ts">
  import PrazdneMiesto from '../komponenty/PrazdneMiesto.svelte'
  import VysledkyTv from '../komponenty/program/VysledkyTv.svelte'
  import { obrazky } from './kn.svelte'
  import KnKarta from './KnKarta.svelte'
  import KnStranka from './KnStranka.svelte'
  import { hladanieKn as h } from './knStrany.svelte'
  import type { DruhVod } from './most'
  import { app } from './stav.svelte'
  /* Výsledky hľadania v Kinovni. Hľadá sa v knižnici v počítači, server o tom nevie. */
  const CASTI: [DruhVod, string][] = [['film', 'Filmy'], ['serial', 'Seriály']]
  const chyba = $derived(CASTI.map(([d]) => h.tituly[d].chyba).find(Boolean))
  let vidiet = $state<Partial<Record<DruhVod, [number, number]>>>({})
  $effect(() => { if (!app.titul) obrazky.ukaz({ plagat: CASTI.flatMap(([d]) => { const [od, po] = vidiet[d] ?? [0, 0]; return Array.from({ length: po - od }, (_, i) => h.tituly[d].na(od + i)) }).filter((t) => t?.plagat).map((t) => t!.kluc) }) })
  let koren: HTMLElement | undefined = $state(), bolo = h.hotove
  $effect(() => { if (h.hotove !== bolo) { bolo = h.hotove; koren?.closest('.posuv')?.scrollTo(0, 0) } })
</script>

{#snippet prazdne()}<PrazdneMiesto ikona="hladat" kresba="nic-sa-nenaslo" nadpis="Nič sa nenašlo" text="Taký film ani seriál v Kinovni nie je."><button class="tl" onclick={() => h.zmen('')}>Zmazať hľadanie</button></PrazdneMiesto>{/snippet}
{#snippet stav()}<p class="zle">{chyba} <button class="odkaz" onclick={() => { for (const [d] of CASTI) void h.tituly[d].obnov(true) }}>Skúsiť znova</button></p>{/snippet}

<div bind:this={koren}><KnStranka s={h}>{#snippet children(strana, otvor)}
  {#snippet titul(druh: string, i: number)}{@const t = h.tituly[druh as DruhVod].na(i)}{#if t}<KnKarta {t} prelet={strana.prelet === t.kluc} otvor={() => otvor(t)} />{:else}<span class="caka"></span>{/if}{/snippet}
  <VysledkyTv text={h.text} stanice={null} podStanicou={() => ''} otvor={() => {}} tituly={CASTI.map(([id, nadpis]) => { const t = h.tituly[id]; return { id, nadpis, pocet: t.chyba ? 0 : !h.hotove || t.nacitava ? null : t.celkom, vidno: (od: number, po: number) => { vidiet[id] = [od, po]; t.vidno(od, po) } } })} {titul} stav={chyba ? stav : undefined} {prazdne} />
{/snippet}</KnStranka></div>

<style>
  .caka { display: block; aspect-ratio: 2 / 3; border-radius: var(--r-stred); background: var(--plocha-2); } .zle { color: var(--zle); font-weight: 600; } .odkaz { color: var(--akcent-text); font-weight: 650; text-decoration: underline; }
</style>
