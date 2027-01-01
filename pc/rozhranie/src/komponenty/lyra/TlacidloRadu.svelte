<script lang="ts">
  import Ikona from '../Ikona.svelte'
  /** Náhodné poradie alebo opakovanie vedľa tlačidla Prehrať, v lište aj cez celé okno. */
  let { co, velke = false, je, klik }: { co: 'nahodne' | 'opakovat'; velke?: boolean; /** pri opakovaní `vsetko` alebo `jednu` */ je: string; klik: () => void } = $props()
  const text = $derived(co === 'nahodne' ? 'Náhodné poradie' : je === 'jednu' ? 'Opakuje sa skladba' : je ? 'Opakuje sa všetko' : 'Opakovať')
</script>

<button class="tl tiche ikona" class:velke class:navyse={!velke} aria-pressed={!!je} onclick={klik} aria-label={text} title={text}><Ikona meno={co} v={velke ? 21 : 18} />{#if je === 'jednu'}<sup class:velke>1</sup>{/if}</button>

<style>sup { position: absolute; margin: -12px 0 0 22px; font-size: 11px; font-weight: 800; } sup.velke { margin: -14px 0 0 24px; }</style>
