<script lang="ts">
  import type { StanicaTv } from './tv'
  /** Logo stanice; kým obrázok nie je, sú to začiatočné písmená na jej farbe. */
  let { s, v = 32, p = 13, r = 9 }: { s: StanicaTv; v?: number; p?: number; r?: number } = $props()
</script>

{#if s.logo}<img class="logo" src={s.logo} alt="" style:width={`${v}px`} style:height={`${v}px`} />{:else}<span class="logo" style:background={s.farba} style:width={`${v}px`} style:height={`${v}px`} style:font-size={`${p}px`} style:border-radius={`${r}px`}>{s.skratka}</span>{/if}

<style>
  .logo { flex: none; display: grid; place-items: center; color: #fff; font: 850 13px var(--pismo-titul); object-fit: contain; }
</style>
