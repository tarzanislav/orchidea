<script lang="ts">
  import type { Snippet } from 'svelte'
  import Ikona from '../Ikona.svelte'
  /** Zoznam skladieb: najviac štyri obaly, názov a počet. */
  let { nazov, pod, obalov, obal, otvor }: { nazov: string; pod: string; obalov: number; obal: Snippet<[number]>; otvor: () => void } = $props()
</script>

<button class="zoz" onclick={otvor}><span class="styri">{#each Array.from({ length: Math.min(4, obalov) }, (_, i) => i) as i (i)}<span>{@render obal(i)}</span>{:else}<Ikona meno="hudba" v={40} />{/each}</span><b class="jeden">{nazov}</b><small>{pod}</small></button>

<style>
  .zoz { border-radius: 14px; } .styri { display: grid; grid-template-columns: 1fr 1fr; place-items: center; aspect-ratio: 1; margin-bottom: 10px; border-radius: 14px; overflow: hidden; background: var(--plocha-2); color: var(--text-3); } .styri > span { position: relative; width: 100%; height: 100%; } .styri > span:only-child { grid-column: span 2; grid-row: span 2; } .styri > span:nth-child(3):last-child { grid-column: span 2; } .styri > :global(svg:only-child) { grid-column: span 2; } .styri > span > :global(img) { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
  .zoz:hover .styri { box-shadow: var(--tien); } b, small { display: block; } b { font-weight: 680; } small { font-size: 13.5px; color: var(--text-2); }
</style>
