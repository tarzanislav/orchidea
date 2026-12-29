<script lang="ts">
  import Dlazdica from './Dlazdica.svelte'
  import type { VlastnostiTv } from './tv'
  /** Odporúčané z Večernice: dlaždice ako v Témach, pri každej je dôvod. */
  let { m, vyb, klik, zavri }: VlastnostiTv = $props()
</script>

<div class="telo posuv" onscroll={zavri}>
  {#each m.zostavy as z (z.id)}
    <section><div class="nadpis"><h2>{z.nazov} <span class="cisla">{z.relacie.length}</span></h2></div>
      <div class="tituly">{#each z.relacie as { r, preco }, i (`${r.id} ${i}`)}<Dlazdica {m} {r} {klik} vyb={vyb === r.id} pod={`${r.kedy} · ${r.s.nazov}`} {preco} />{/each}</div>
    </section>
  {/each}
</div>

<style>
  .telo { flex: 1; min-height: 0; margin: 0 -8px; padding: 2px 8px 24px; } section + section { margin-top: 26px; } h2 span { margin-left: 3px; font-weight: 550; font-size: 16px; color: var(--text-3); }
  .nadpis { display: flex; align-items: center; min-height: 38px; margin-bottom: 8px; }
  .tituly { display: grid; grid-template-columns: repeat(auto-fill, minmax(262px, 1fr)); gap: 8px; }
</style>
