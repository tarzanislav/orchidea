<script lang="ts">
  import Znak from './Znak.svelte'
  import type { Fakt } from './most'
  let { fakty }: { fakty: Fakt[] } = $props()
</script>

<dl class="fakty">
  {#each fakty as f (f.co)}
    <dt>{f.co}</dt>
    <dd>{#if f.znak}<span class="s-{f.znak}"><Znak meno={f.znak} slovo /></span>{/if}<span class="cisla">{f.hodnota}{#if f.pozn}<small>{f.pozn}</small>{/if}</span></dd>
  {/each}
</dl>
