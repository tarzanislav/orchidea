<script lang="ts">
  /** Teplota od 30 do 85 °C s cieľom 60 a stropom 70; to isté hovorí číslo vedľa. */
  let { t, popis = false }: { t: number | null; popis?: boolean } = $props()
  const p = (v: number) => Math.max(0, Math.min(100, ((v - 30) / 55) * 100))
  const pasmo = $derived(t == null ? '' : t > 70 ? 'zasah' : t > 60 ? 'pozor' : '')
</script>

<span class="meradlo {pasmo}" class:popis aria-hidden="true">
  {#if t != null}<i style:width="{p(t)}%"></i>{/if}<u style:left="{p(60)}%"></u><u class="strop" style:left="{p(70)}%"></u>
  {#if popis}<span class="zn" style:left="{p(60)}%">cieľ 60 °C</span><span class="zn" style:left="{p(70)}%">strop 70 °C</span>{/if}
</span>
