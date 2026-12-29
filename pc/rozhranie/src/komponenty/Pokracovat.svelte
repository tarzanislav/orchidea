<script module lang="ts">
  export interface Rozpozerany { id: string; nazov: string; pod: string; podiel: number }
</script>

<script lang="ts">
  import type { Snippet } from 'svelte'
  import Ikona from './Ikona.svelte'
  /** Rad rozpozeraných titulov nad zoznamom. `hra` = klik hneď prehráva, inak otvorí podrobnosti. */
  let { tituly, obraz, otvor, hra = false }: { tituly: Rozpozerany[]; obraz: Snippet<[number]>; otvor: (i: number) => void; hra?: boolean } = $props()
</script>

<h2>Pokračovať</h2>
<div class="rozp">{#each tituly as t, i (t.id)}<button onclick={() => otvor(i)}><span class="ob">{@render obraz(i)}</span><span><b class="jeden">{t.nazov}</b><small class="jeden">{t.pod}</small><span class="pas"><i style:width={`${t.podiel * 100}%`}></i></span></span>{#if hra}<Ikona meno="hrat" v={20} />{/if}</button>{/each}</div>

<style>
  h2 { margin: 0 0 12px; }
  .rozp { display: grid; grid-template-columns: repeat(auto-fill, minmax(290px, 1fr)); gap: 12px; } .rozp button { display: grid; grid-template-columns: 112px minmax(0, 1fr) 20px; align-items: center; gap: 14px; padding: 8px 16px 8px 8px; border-radius: 14px; background: var(--plocha); color: var(--text-2); } .rozp button:hover { background: var(--plocha-2); } .ob { position: relative; aspect-ratio: 16 / 9; border-radius: 9px; } .rozp b, .rozp small { display: block; } .rozp b { color: var(--text); font-weight: 680; } .rozp small { font-size: 13px; }
  .pas { display: block; height: 4px; margin-top: 7px; border-radius: 2px; overflow: hidden; background: color-mix(in oklab, var(--plocha-2), var(--text) 14%); } .pas i { display: block; height: 100%; background: var(--akcent-nad); }
  .rozp { margin-bottom: 28px; } .ob { overflow: hidden; background: linear-gradient(160deg, oklch(42% 0.05 var(--h)), oklch(27% 0.045 var(--h))); } .ob > :global(img) { display: block; width: 100%; height: 100%; object-fit: cover; }
</style>
