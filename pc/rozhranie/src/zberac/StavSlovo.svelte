<script lang="ts">
  import Znak from './Znak.svelte'
  import type { Znacka } from './most'
  /** Stav: vždy znak a slovo, farba je len navyše. */
  let { znak, text }: { znak: Znacka; text: string } = $props()
</script>

<span class="stav s-{znak}"><Znak meno={znak} />{text}</span>
