<script lang="ts">
  import Ikona from './Ikona.svelte'
  /** Zaškrtávací štvorček pri označovaní viacerých vecí naraz. */
  let { ozn }: { ozn: boolean } = $props()
</script>

<i class:ozn><Ikona meno="fajka" v={15} /></i>

<style>
  i { flex: none; display: grid; place-items: center; width: 20px; height: 20px; border-radius: 6px; color: transparent; background: var(--panel); box-shadow: inset 0 0 0 1.5px var(--ciara-2); } .ozn { background: var(--akcent); color: var(--na-akcente); box-shadow: none; }
</style>
