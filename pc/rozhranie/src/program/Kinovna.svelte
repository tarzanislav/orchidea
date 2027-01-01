<script lang="ts">
  /* Karta Kinovna: kým nie je pripojená, na každej stránke je pripojenie; potom tie isté stránky ako v návrhu. */
  import { kn } from './kn.svelte'
  import KnKniznica from './KnKniznica.svelte'
  import KnPrehlad from './KnPrehlad.svelte'
  import KnPripojit from './KnPripojit.svelte'
  import KnVysledky from './KnVysledky.svelte'
  import KnZoznamy from './KnZoznamy.svelte'
  import type { StranaKnTitulov } from './knStrany.svelte'
  import { app } from './stav.svelte'
</script>

{#if !kn.je || kn.prave}<KnPripojit />
{:else if app.stranka === 'prehlad'}<KnPrehlad />
{:else if app.stranka === 'knzoznamy'}<KnZoznamy />
{:else if app.stranka === 'knhladat'}<KnVysledky />
{:else}{#key app.stranka}<KnKniznica co={app.stranka as StranaKnTitulov | 'knnahodny'} />{/key}{/if}
