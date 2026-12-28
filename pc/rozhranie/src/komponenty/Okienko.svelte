<script lang="ts">
  import { app, zvacsi } from '../lib/stav.svelte'
  import { teraz } from '../lib/udaje'
  import Ikona from './Ikona.svelte'
  import Obraz from './Obraz.svelte'
  const h = $derived(app.hra!)
  const o = $derived(h.titul ?? h.stanica!)
</script>

<!-- Bežiaci obraz ostáva na tom istom mieste vo všetkých moduloch. -->
<div class="okienko">
  <button class="cele" onclick={() => zvacsi(true)} aria-label={`Zväčšiť ${h.nazov}`} title="Zväčšiť"><Obraz scena={o.scena} paleta={o.paleta} /><b class="jeden">{h.stanica ? `${h.nazov}${teraz(h.stanica) ? `: ${teraz(h.stanica)!.nazov}` : ''}` : h.nazov}</b></button>
  <button class="skry" onclick={() => zvacsi(false, false)} aria-label="Schovať obraz do lišty" title="Schovať obraz do lišty"><Ikona meno="dole" v={18} /></button>
</div>

<style>
  .okienko { position: fixed; right: 22px; bottom: 102px; z-index: 30; width: clamp(240px, 24vw, 372px); aspect-ratio: 16 / 9; border-radius: 14px; overflow: hidden; box-shadow: var(--tien), 0 0 0 1px var(--ciara); view-transition-name: obraz; }
  .cele { position: absolute; inset: 0; width: 100%; }
  b { position: absolute; inset: auto 0 0; padding: 30px 14px 10px; color: #fff; font-size: 14px; font-weight: 650; background: linear-gradient(transparent, rgb(5 8 18 / 0.8)); }
  .skry { position: absolute; top: 8px; right: 8px; display: grid; place-items: center; width: 34px; height: 34px; border-radius: 10px; background: rgb(8 12 26 / 0.72); color: #fff; } .skry:hover { background: rgb(8 12 26 / 0.92); }
  @media (max-width: 860px) { .okienko { width: 190px; right: 12px; bottom: 80px; } }
  @media (max-width: 640px) { .okienko { bottom: 138px; } b { display: none; } }
</style>
