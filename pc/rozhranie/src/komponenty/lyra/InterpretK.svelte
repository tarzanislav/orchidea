<script lang="ts">
  import type { Snippet } from 'svelte'
  import Ikona from '../Ikona.svelte'
  /** Interpret s kopou najviac dvoch obalov. */
  let { nazov, pod, obalov, obal, otvor }: { nazov: string; pod: string; obalov: number; obal: Snippet<[number]>; otvor: () => void } = $props()
</script>

<button onclick={otvor}><span class="kopa">{#each Array.from({ length: Math.min(2, obalov) }, (_, i) => i) as i (i)}<span>{@render obal(i)}</span>{:else}<span class="bez"><Ikona meno="osoba" v={26} /></span>{/each}</span><span><b>{nazov}</b><small>{pod}</small></span></button>

<style>
  button { display: flex; align-items: center; gap: 16px; width: 100%; padding: 12px 16px 12px 12px; border-radius: 16px; background: var(--plocha); } button:hover { background: var(--plocha-2); } button > span:last-child { min-width: 0; } .kopa span > :global(img) { display: block; width: 100%; height: 100%; object-fit: cover; } .kopa .bez { display: grid; place-items: center; background: var(--plocha-2); color: var(--text-3); }
  .kopa { position: relative; flex: none; width: 76px; height: 60px; } .kopa span { position: absolute; left: 0; top: 0; z-index: 1; width: 60px; height: 60px; border-radius: 12px; overflow: hidden; box-shadow: 0 0 0 3px var(--plocha); } .kopa span + span { left: 16px; z-index: 0; opacity: 0.75; transform: scale(0.88); } b, small { display: block; } b { font: 720 16px/1.25 var(--pismo-titul); overflow-wrap: anywhere; } small { margin-top: 2px; font-size: 13.5px; color: var(--text-2); }
</style>
