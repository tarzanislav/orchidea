<script lang="ts">
  import type { ModelTv, StanicaTv } from './tv'
  /** Riadok nad Témami a Zoznamom: koľko staníc ešte chýba a či skupina nemá viac staníc, než sa ukáže. */
  let { m, stanice }: { m: ModelTv; stanice: StanicaTv[] } = $props()
  const hotove = $derived(stanice.filter((s) => m.relacie(s)).length)
</script>

{#if hotove < stanice.length}<p class="male tlmene cisla">Načítavam program, hotových je {hotove} z {stanice.length} staníc …</p>
{:else if stanice.length < m.stanice.length}<p class="male tlmene cisla">Je tu prvých {stanice.length} staníc z {m.stanice.length}. Všetky ukážu Stĺpce, alebo si vyber menšiu skupinu.</p>{/if}

<style>
  p { margin: 0 0 10px; }
</style>
