<script lang="ts">
  import type { ModelPrehravaca } from './prehravac'
  import { naPosuvnik, zPosuvnika } from './hlasitost'
  /** Posuvník hlasitosti; nad 100 %, kde sa zvuk zosilňuje, má inú farbu a ukáže číslo. */
  let { m, sirka }: { m: Pick<ModelPrehravaca, 'hlasitost' | 'maxHlasitost' | 'ticho' | 'zmenHlasitost'>; sirka: number } = $props()
  const max = $derived(m.maxHlasitost ?? 100), h = $derived(m.ticho ? 0 : m.hlasitost), x = $derived(naPosuvnik(h, max))
</script>

<span class="hlas" class:viac={max > 100} class:nad={h > 100} style:width={`${sirka}px`}><input type="range" min="0" max="100" step="0.5" value={x} oninput={(e) => { const n = zPosuvnika(+e.currentTarget.value, max); m.zmenHlasitost(n); e.currentTarget.value = String(naPosuvnik(n, max)) }} style:--p={`${x}%`} aria-label="Hlasitosť" aria-valuetext={`${h} %`} title={max > 100 ? 'Za značkou sa zvuk zosilňuje až na dvojnásobok' : undefined} /></span>{#if h > 100}<output class="cisla">{h} %</output>{/if}

<style>
  .hlas { position: relative; flex: none; display: block; } input { display: block; width: 100%; }
  .viac::after { content: ''; position: absolute; left: 75%; top: 5px; width: 2px; height: 10px; margin-left: -1px; border-radius: 1px; background: currentColor; opacity: 0.75; pointer-events: none; }
  .nad { --zosilnene: var(--zlata); } .nad input::-webkit-slider-runnable-track { background: linear-gradient(90deg, var(--akcent-nad) 75%, var(--zosilnene) 75% var(--p), color-mix(in oklab, var(--plocha-2), var(--text) 14%) var(--p)); }
  .nad input::-moz-range-progress { background: var(--zosilnene); }
  output { flex: none; margin-left: 8px; font-size: 14px; font-weight: 650; }
</style>
