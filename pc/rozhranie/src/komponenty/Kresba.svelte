<script module lang="ts">
  const subory = import.meta.glob<string>('../kresby/*.svg', { query: '?raw', import: 'default', eager: true })
  const KRESBY = new Map(Object.entries(subory).map(([c, t]) => [c.slice(c.lastIndexOf('/') + 1, -4), t]))
</script>

<script lang="ts">
  /** Kresba z `src/kresby` vo farbách vzhľadu. Je to ozdoba, čítačke obrazovky sa neukazuje. */
  let { meno, v = 160 }: { meno: string; v?: number } = $props()
</script>

{#if KRESBY.has(meno)}<span style:width={`${v}px`} style:height={`${v}px`} aria-hidden="true">{@html KRESBY.get(meno)}</span>{/if}

<style>
  span { display: block; flex: none; --k1: oklch(31% calc(var(--c) * 3.2) var(--h)); --k2: var(--akcent); --k3: oklch(88% calc(var(--ca) * 0.3) var(--ha)); }
  :global([data-rezim='noc']) span { --k1: oklch(72% calc(var(--c) * 3) var(--h)); --k3: oklch(91% calc(var(--ca) * 0.18) var(--ha)); }
  span :global(svg) { display: block; width: 100%; height: 100%; }
  span :global(.f1) { fill: var(--k1); } span :global(.f2) { fill: var(--k2); } span :global(.f3) { fill: var(--k3); }
  span :global(.s1) { stroke: var(--k1); } span :global(.s2) { stroke: var(--k2); } span :global(.s3) { stroke: var(--k3); }
  /* orchidea je v každom vzhľade rovnaká, ako na logu */
  span :global(.kl) { fill: #fff; stroke: var(--k1); stroke-width: 5; stroke-linejoin: round; } span :global(.kp) { fill: #c2185b; } span :global(.kz) { fill: #e0a63a; }
</style>
