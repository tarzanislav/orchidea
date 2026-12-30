<script lang="ts">
  import Cislo from './Cislo.svelte'
  import StavSlovo from './StavSlovo.svelte'
  import type { Aktualizacia } from './most'
  /** Aktualizácie za sebou, najnovšia hore. */
  let { zoznam, prazdne }: { zoznam: Aktualizacia[]; prazdne: string } = $props()
</script>

<ol class="casova cisla">
  {#each zoznam as a, i (i)}
    <li><time>{a.kedy}</time><Cislo c={a.c} male /><span>na <b>{a.na}</b>{#if a.detail}<small>{a.detail}</small>{/if}</span><StavSlovo znak={a.znak} text={a.text} /></li>
  {:else}<li style="display:block" class="tlmene">{prazdne}</li>{/each}
</ol>
