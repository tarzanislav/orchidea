<script lang="ts">
  import { obrazovky, ukaz } from '../lib/obrazovky'
  import Ikona from './Ikona.svelte'
  /** Lišta nad návrhom: obrazovky na schválenie po jednej, s číslom. Nie je súčasťou programu. */
  const zHashu = () => { const n = +(location.hash.match(/^#obrazovka-(\d+)$/)?.[1] ?? 0); return obrazovky[n - 1] ? n - 1 : -1 }
  let i = $state(zHashu())
  const o = $derived(obrazovky[i])
  function chod(n: number) { i = (n + obrazovky.length) % obrazovky.length; history.replaceState(null, '', `#obrazovka-${i + 1}`); ukaz(obrazovky[i]!) }
  const casti = [...new Set(obrazovky.map((x) => x.cast))]
  if (zHashu() >= 0) ukaz(obrazovky[zHashu()]!)
</script>

<svelte:window onhashchange={() => { const n = zHashu(); if (n >= 0 && n !== i) chod(n) }} />

<div class="lista" role="navigation" aria-label="Obrazovky návrhu">
  <b class="jeden">Klikací návrh</b>
  <button onclick={() => chod(i - 1)} aria-label="Predchádzajúca obrazovka" title="Predchádzajúca obrazovka"><Ikona meno="vlavo" v={18} /></button>
  <label><span class="skryte">Obrazovka návrhu</span><select id="obrazovka" value={i} onchange={(e) => chod(+e.currentTarget.value)}>{#if i < 0}<option value={-1}>Vyber obrazovku</option>{/if}{#each casti as c (c)}<optgroup label={c}>{#each obrazovky as x, n (n)}{#if x.cast === c}<option value={n}>{n + 1}. {x.nazov}</option>{/if}{/each}</optgroup>{/each}</select><Ikona meno="dole" v={14} /></label>
  <button onclick={() => chod(i + 1)} aria-label="Ďalšia obrazovka" title="Ďalšia obrazovka"><Ikona meno="vpravo" v={18} /></button>
  <p>{o?.co ?? `Údaje sú vymyslené. Šípkami prejdeš ${obrazovky.length} obrazoviek na schválenie.`}</p>
</div>

<style>
  .lista { display: flex; align-items: center; gap: 6px; height: 44px; padding: 0 16px; background: #fbe7a1; color: #2b2207; font-size: 14px; }
  b { margin-right: 10px; font-weight: 750; } button { flex: none; display: grid; place-items: center; width: 34px; height: 32px; border-radius: 8px; } button:hover { background: rgb(43 34 7 / 0.12); } :focus-visible { outline-color: #2b2207; }
  label { position: relative; flex: none; display: flex; align-items: center; } label :global(svg) { position: absolute; right: 11px; pointer-events: none; } select { height: 32px; width: 290px; padding: 0 32px 0 12px; border-radius: 8px; background: #fffaf0; color: #2b2207; } select option, optgroup { background: #fff; color: #2b2207; }
  p { flex: 1; margin-left: 12px; font-weight: 550; line-height: 1.25; max-height: 2.5em; overflow: hidden; }
  @media (max-width: 860px) { b, p { display: none; } label { flex: 1; } select { width: 100%; } }
</style>
