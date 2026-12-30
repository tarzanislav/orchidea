<script lang="ts">
  import Ikona from '../Ikona.svelte'
  import type { Nalez, OtvorNalez } from './pocitac'
  /** Pokojný pás pod kartami: jedna vec, ktorá kazí prehrávanie, a čo s ňou. Po zavretí sa na ňu program už sám neozve. */
  let { n, otvor, zavri }: { n: Nalez; otvor: OtvorNalez; zavri: () => void } = $props()
</script>

<div class="upoz" role="status">
  <span class="ik"><Ikona meno="pozor" v={21} /></span><p><b>{n.nadpis}</b>{n.veta}</p>
  <div class="tl-rad">{#if n.tlacidlo}<button class="tl hlavne" onclick={() => otvor(n, false)}>{n.tlacidlo}</button>{/if}{#if n.inak}<button class="tl" onclick={() => otvor(n, true)}>{n.inak}</button>{/if}<button class="tl tiche ikona" onclick={zavri} aria-label="Zavrieť, viac neupozorňovať" title="Viac neupozorňovať"><Ikona meno="x" v={18} /></button></div>
</div>

<style>
  .upoz { display: flex; align-items: center; gap: 10px 16px; margin: 0 14px 10px; padding: 11px 10px 11px 14px; border-radius: 14px; background: var(--plocha); box-shadow: 0 0 0 1px var(--ciara); }
  .ik { flex: none; display: grid; place-items: center; width: 38px; height: 38px; border-radius: 11px; background: color-mix(in oklab, var(--plocha), var(--zlata) 24%); color: var(--zlata-text); }
  p { flex: 1; min-width: 0; max-width: 116ch; font-size: 14px; line-height: 1.4; color: var(--text-2); } b { display: block; font-size: 15px; font-weight: 700; color: var(--text); } .tl-rad { display: flex; align-items: center; gap: 8px; margin-left: auto; }
  @media (max-width: 1180px) { .upoz { flex-wrap: wrap; } p { flex-basis: calc(100% - 60px); } }
  @media (max-width: 640px) { .tl-rad { flex-wrap: wrap; margin: 0; } }
</style>
