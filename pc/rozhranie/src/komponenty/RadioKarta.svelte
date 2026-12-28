<script lang="ts">
  import { app, hrajRadio, prepniOblubenu } from '../lib/stav.svelte'
  import type { Radio } from '../lib/udaje'
  import Ikona from './Ikona.svelte'
  let { r }: { r: Radio } = $props()
  const hra = $derived(app.hra?.radio?.id === r.id), obl = $derived(app.oblubeneRadia.includes(r.id))
  const skratka = $derived(r.nazov.replace(/^(Rádio|Radio) /, '').split(' ').map((x) => x[0]).join('').slice(0, 2).toUpperCase())
</script>

<div class="r" class:hra>
  <button class="cele" onclick={() => (hra ? (app.hra_bezi = !app.hra_bezi) : hrajRadio(r))} aria-label={`${hra && app.hra_bezi ? 'Pozastaviť' : 'Prehrať'} ${r.nazov}`}></button>
  <span class="logo" style:background={r.farba}><em>{skratka}</em><i><Ikona meno={hra && app.hra_bezi ? 'pauza' : 'hrat'} v={22} /></i></span>
  <span class="t"><b class="jeden">{r.nazov}</b><small class="jeden">{r.hra || r.temy.join(', ')}</small><small class="jeden druhy">{[r.temy.join(', '), r.znaky, r.kvalita].filter(Boolean).join(' · ')}</small></span>
  <button class="hv" class:je={obl} aria-pressed={obl} onclick={() => prepniOblubenu('oblubeneRadia', r.id)} aria-label={`Obľúbené: ${r.nazov}`} title={obl ? 'Odobrať z obľúbených' : 'Pridať k obľúbeným'}><Ikona meno={obl ? 'plna' : 'hviezda'} v={20} /></button>
</div>

<style>
  .r { position: relative; display: flex; align-items: center; gap: 14px; padding: 12px; border-radius: 16px; background: var(--plocha); } .r:hover { background: var(--plocha-2); } .hra { background: var(--akcent-jemny) !important; } .cele { position: absolute; inset: 0; border-radius: 16px; }
  .logo { position: relative; flex: none; display: grid; place-items: center; width: 56px; height: 56px; border-radius: 14px; color: #fff; pointer-events: none; } .logo em { font: 850 19px var(--pismo-titul); } .logo i { display: none; } .r:hover .logo i, .hra .logo i { display: grid; } .r:hover .logo em, .hra .logo em { display: none; }
  .t { flex: 1; min-width: 0; pointer-events: none; position: relative; } b, small { display: block; } b { font: 720 16px/1.3 var(--pismo-titul); } small { font-size: 14px; color: var(--text); } .druhy { margin-top: 2px; font-size: 13px; color: var(--text-2); } .hra b { color: var(--akcent-text); }
  .hv { position: relative; flex: none; display: grid; place-items: center; width: 38px; height: 38px; border-radius: 10px; color: var(--text-3); } .hv:hover { background: var(--plocha); color: var(--text); } .hv.je { color: var(--zlata-text); }
</style>
