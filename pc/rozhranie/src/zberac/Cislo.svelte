<script lang="ts">
  import { farba } from './stav.svelte'
  /** Číslo krabičky s jej farbou. */
  let { c, male = false }: { c: number; male?: boolean } = $props()
</script>

<span class="cislo" class:male style:--f={farba(c)}>{String(c).padStart(2, '0')}</span>
