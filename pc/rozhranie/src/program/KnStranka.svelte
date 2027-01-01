<script lang="ts">
  import { tick, type Snippet } from 'svelte'
  import { plynule } from '../lib/prechod'
  import { titulKn } from './kn.svelte'
  import KnTitulPodrobne from './KnTitulPodrobne.svelte'
  import type { KnTitul } from './most'
  import { stranaTitulov, type StranaTitulov } from './stranaTitulov.svelte'
  import { app } from './stav.svelte'
  /** Stránka Kinovny, z ktorej sa otvárajú podrobnosti. Z podobného titulu sa Späť vráti na ten predošlý. */
  let { s, children }: { s: { posun: number; zastaralo: () => void }; children: Snippet<[StranaTitulov, (t: KnTitul) => void]> } = $props()
  // svelte-ignore state_referenced_locally – stránka sa pri zmene výberu vytvorí nanovo
  const strana = stranaTitulov(() => s)
  let cesta: KnTitul[] = []
  function otvor(t: KnTitul) { cesta = []; const x = titulKn(t); strana.otvor(x === t ? t : { ...x }) }
  function vedla(t: KnTitul) { cesta.push(app.titul as KnTitul); plynule(async () => { app.titul = t; await tick(); hore() }) }
  function spat() { const t = cesta.pop(); if (t) plynule(async () => { app.titul = t; await tick(); hore() }); else strana.spat() }
  let koren: HTMLElement | undefined = $state()
  const hore = () => koren?.closest('.posuv')?.scrollTo(0, 0)
</script>

<div use:strana.pripoj bind:this={koren}>
  {#if app.titul}{#key app.titul.kluc}<KnTitulPodrobne zaklad={app.titul as KnTitul} {spat} otvor={vedla} />{/key}
  {:else}{@render children(strana, otvor)}{/if}
</div>
