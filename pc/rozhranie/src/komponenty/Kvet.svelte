<script lang="ts">
  /* Priebeh ako kvet: päť lístkov sa postupne otvára, hotový kvet je celý rozvitý. */
  let { p, v = 44, stoji = false }: { p: number; v?: number; stoji?: boolean } = $props()
  const uhly = [0, 74, 143, 217, 286]
  const listok = (i: number) => Math.min(1, Math.max(0, p * 5 - i))
</script>

<svg width={v} height={v} viewBox="-50 -50 100 100" role="img" aria-label={`Priebeh ${Math.round(p * 100)} %`} class:stoji>
  {#each uhly as u, i (u)}
    <g transform={`rotate(${u})`}>
      <path class="obrys" d="M0 -5C-22 -14 -19 -44 0 -46C19 -44 22 -14 0 -5Z" />
      <path class="listok" style:transform={`scale(${listok(i)})`} d="M0 -5C-22 -14 -19 -44 0 -46C19 -44 22 -14 0 -5Z" />
    </g>
  {/each}
  <circle class="stred" r="8.5" />
  <circle class="pel" r="3.4" />
</svg>

<style>
  .obrys { fill: color-mix(in oklab, var(--plocha-2), var(--text) 9%); }
  .listok { fill: var(--listok); stroke: var(--akcent-text); stroke-width: 1.2; transition: transform 0.7s var(--plynule); }
  .stred { fill: var(--akcent); }
  .pel { fill: var(--zlata); }
  .stoji { opacity: 0.55; }
  :global([data-rezim='den']) .listok { fill: color-mix(in oklab, var(--akcent) 42%, white); }
</style>
