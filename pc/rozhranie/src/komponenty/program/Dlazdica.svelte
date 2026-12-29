<script lang="ts">
  import Ikona from '../Ikona.svelte'
  import Stvorec from '../Stvorec.svelte'
  import LogoStanice from './LogoStanice.svelte'
  import type { ModelTv, RelaciaTv } from './tv'
  /** Relácia ako dlaždica: logo, názov a kedy je. Rovnaká v Témach aj v Odporúčaných. */
  let { m, r, vyb, pod, preco = '', klik }: { m: ModelTv; r: RelaciaTv; vyb: boolean; pod: string; /** prečo ju Večernica odporúča */ preco?: string; klik: (r: RelaciaTv, e: MouseEvent) => void } = $props()
  const ozn = $derived(m.rezim && m.ozn(r)), neda = $derived(m.rezim ? m.neda(r) : ''), h = $derived(m.ano.hodnotenie && r.hodnotenie)
</script>

<button class="titul" class:farby={m.ano.farby} class:znacim={m.rezim} data-druh={r.druh ?? ''} class:ozn class:mimo={neda} class:vyb class:bolo={r.bolo} class:videna={m.videna(r)} aria-pressed={m.rezim ? ozn : undefined} title={neda || undefined} onclick={(e) => klik(r, e)}>
  <LogoStanice s={r.s} v={36} />
  <span class="t"><b class="jeden">{r.nazov}</b><small class="jeden cisla">{pod}</small>{#if preco}<small class="preco jeden">{preco}</small>{/if}
    {#each m.znaky(r).filter((z) => z.trieda !== 'mas') as z (z.text)}<em class={z.trieda}><Ikona meno={z.ikona} v={14} />{z.text}</em>{/each}</span>
  {#if m.rezim}{#if !neda}<Stvorec {ozn} />{/if}{:else if h}<span class="hod cisla">{h.toLocaleString('sk', { minimumFractionDigits: 1, maximumFractionDigits: 1 })}</span>{/if}
</button>

<style>
  .titul { display: flex; align-items: center; gap: 12px; width: 100%; padding: 10px 13px 10px 11px; border-radius: 13px; background: var(--plocha); transition: background-color 0.15s; } .titul.farby { box-shadow: inset 3px 0 0 var(--f, var(--ciara-2)); } .titul:hover { background: var(--plocha-2); } .titul.vyb { box-shadow: inset 0 0 0 2px var(--akcent); }
  .t { flex: 1; } b, small { display: block; } b { font-weight: 700; } small { font-size: 13px; color: var(--text-2); } .hod { font-weight: 700; font-size: 14px; color: var(--text-2); }
  .bolo b, .videna b { font-weight: 500; color: var(--text-2); }
  .titul.znacim { box-shadow: inset 0 0 0 1px var(--ciara-2); } .titul.znacim.ozn { box-shadow: inset 0 0 0 2px var(--akcent); background: var(--akcent-jemny); } .mimo { opacity: 0.35; cursor: not-allowed; }
  .preco { margin-top: 1px; font-weight: 650; }
  em { display: flex; align-items: center; gap: 5px; margin-top: 3px; font-style: normal; font-weight: 650; font-size: 13px; color: var(--akcent-text); } .poz { color: var(--dobre); }
</style>
