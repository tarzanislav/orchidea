<script lang="ts">
  import type { Snippet } from 'svelte'
  /** Diely série v paneli prehrávača. */
  let { diely, je, vyber, obraz }: { diely: { id: string; cislo: number; nazov: string; udaj: string }[]; /** ktorý hrá */ je?: string; vyber: (id: string) => void; obraz: Snippet<[string, number]> } = $props()
  const zameraj = (n: HTMLElement, ano: boolean) => { if (ano) n.scrollIntoView({ block: 'center' }) }
</script>

{#each diely as d, i (d.id)}<button class="polozka" class:je={d.id === je} aria-current={d.id === je ? 'true' : undefined} use:zameraj={d.id === je && i > 3} onclick={() => vyber(d.id)}><span class="ukazka">{@render obraz(d.id, i)}</span><span><b class="jeden">{d.cislo}. {d.nazov}</b><small>{d.id === je ? 'prehráva sa' : d.udaj}</small></span></button>{/each}

<style>
  .polozka { display: grid; grid-template-columns: 112px minmax(0, 1fr); gap: 14px; align-items: center; width: 100%; padding: 8px; border-radius: 13px; } .polozka:hover { background: var(--plocha-2); } .polozka.je { background: rgb(255 255 255 / 0.2); }
  .ukazka { position: relative; overflow: hidden; aspect-ratio: 16 / 9; border-radius: 9px; background: rgb(255 255 255 / 0.12); } .ukazka > :global(img) { display: block; width: 100%; height: 100%; object-fit: cover; }
  b, small { display: block; } b { font-weight: 680; } small { font-size: 13.5px; color: var(--text-2); }
</style>
