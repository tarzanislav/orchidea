<script lang="ts">
  import Znak from './Znak.svelte'
  import { okno } from './stav.svelte'
  /** Pás hore na stránke, keď sú údaje staršie, než by mali byť. */
  const o = $derived(okno.stav?.oznam)
</script>

{#if o}<div class="oznam"><Znak meno="pozor" /><p><b>{o.nadpis}</b> {o.text}</p></div>{/if}
