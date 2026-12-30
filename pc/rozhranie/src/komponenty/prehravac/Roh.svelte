<script lang="ts">
  import type { Snippet } from 'svelte'
  import type { Action } from 'svelte/action'
  import Ikona from '../Ikona.svelte'
  /** Bežiaci obraz v rohu ostáva na tom istom mieste vo všetkých častiach. V programe je obraz pod stránkou. */
  let { popis, zvacsi, skry, obraz, bezObrazu = false, miesto = () => {} }: { popis: string; zvacsi: () => void; skry: () => void; obraz?: Snippet; /** obraz pod stránkou ešte nie je */ bezObrazu?: boolean; /** povie motoru, kde obraz je */ miesto?: Action<HTMLElement> } = $props()
</script>

<div class="okienko" class:pod-strankou={!obraz} class:bez={bezObrazu} use:miesto>
  <button class="cele" onclick={zvacsi} aria-label={`Zväčšiť ${popis}`} title="Zväčšiť">{@render obraz?.()}<b class="jeden">{popis}</b></button>
  <button class="skry" onclick={skry} aria-label="Schovať obraz do lišty" title="Schovať obraz do lišty"><Ikona meno="dole" v={18} /></button>
</div>

<style>
  .okienko { position: fixed; right: 22px; bottom: 102px; z-index: 30; width: clamp(240px, 24vw, 372px); aspect-ratio: 16 / 9; border-radius: 14px; overflow: hidden; box-shadow: var(--tien), 0 0 0 1px var(--ciara); view-transition-name: obraz; } .pod-strankou { view-transition-name: none; } .bez { background: #05070d; }
  .cele { position: absolute; inset: 0; width: 100%; }
  b { position: absolute; inset: auto 0 0; padding: 30px 14px 10px; color: #fff; font-size: 14px; font-weight: 650; background: linear-gradient(transparent, rgb(5 8 18 / 0.8)); }
  .skry { position: absolute; top: 8px; right: 8px; display: grid; place-items: center; width: 34px; height: 34px; border-radius: 10px; background: rgb(8 12 26 / 0.72); color: #fff; } .skry:hover { background: rgb(8 12 26 / 0.92); }
  @media (max-width: 860px) { .okienko { width: 190px; right: 12px; bottom: 80px; } }
  @media (max-width: 640px) { .okienko { bottom: 138px; } b { display: none; } }
</style>
