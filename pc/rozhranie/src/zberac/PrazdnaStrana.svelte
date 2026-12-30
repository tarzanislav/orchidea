<script lang="ts">
  import KvetStavu from './KvetStavu.svelte'
  /** Pravdivý prázdny stav: čo chýba a čo ho naplní. */
  let { nadpis, text, kroky = [], hlavny = false }: { nadpis: string; text: string; kroky?: string[]; /** je to nadpis celej stránky */ hlavny?: boolean } = $props()
</script>

<div class="prazdne">
  <KvetStavu stavy={[]} />
  <svelte:element this={hlavny ? 'h1' : 'h2'} tabindex="-1" style="font-size:22px">{nadpis}</svelte:element>
  <p>{text}</p>
  {#if kroky.length}<ol>{#each kroky as k (k)}<li>{k}</li>{/each}</ol>{/if}
</div>
