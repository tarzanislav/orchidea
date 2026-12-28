<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import { app, hraj } from '../lib/stav.svelte'
  import { radia } from '../lib/udaje'
</script>

<div class="stranka">
  <div class="hlava"><h1>Rádiá</h1></div>
  <div class="mriezka">
    {#each radia as [n, z, s, f] (n)}
      {@const hra = app.hra?.nazov === n}
      <button class:hra style:--f={f} onclick={() => (hra ? (app.hra_bezi = !app.hra_bezi) : hraj({ druh: 'radio', nazov: n, pod: s }))}>
        <svg viewBox="0 0 120 60" aria-hidden="true">{#each Array.from({ length: 15 }, (_, i) => i) as i (i)}<rect x={i * 8 + 1} y={30 - (9 + ((i * 37 + n.length * 13) % 20))} width="4.500" height={(9 + ((i * 37 + n.length * 13) % 20)) * 2} rx="2.200" style:animation-delay={`${-i * 0.17}s`} style:animation-play-state={hra && app.hra_bezi ? 'running' : 'paused'} />{/each}</svg>
        <span><b>{n}</b><small>{z}</small><em class="jeden">{s}</em></span>
        <i><Ikona meno={hra && app.hra_bezi ? 'pauza' : 'hrat'} v={22} /></i>
      </button>
    {/each}
  </div>
</div>

<style>
  .mriezka { display: grid; grid-template-columns: repeat(auto-fill, minmax(380px, 1fr)); gap: 14px; }
  button { display: grid; grid-template-columns: 104px minmax(0, 1fr) 46px; gap: 18px; align-items: center; padding: 20px; border-radius: var(--r-velky); background: color-mix(in oklab, var(--plocha), var(--f) 16%); transition: background-color 0.15s; }
  button:hover, .hra { background: color-mix(in oklab, var(--plocha), var(--f) 32%); }
  rect { fill: color-mix(in oklab, var(--f), var(--text) 34%); transform-origin: center; animation: vlna 0.9s ease-in-out infinite alternate; }
  @keyframes vlna { from { transform: scaleY(1); } to { transform: scaleY(0.35); } }
  b { display: block; font: 780 19px/1.2 var(--pismo-titul); } small { display: block; font-size: 14px; color: var(--text-2); } em { display: block; margin-top: 7px; font-style: normal; font-size: 13.500px; color: var(--text-2); }
  i { display: grid; place-items: center; width: 46px; height: 46px; border-radius: 50%; background: var(--text); color: var(--pozadie); }
  @media (max-width: 480px) { .mriezka { grid-template-columns: minmax(0, 1fr); } button { grid-template-columns: minmax(0, 1fr) 46px; } svg { display: none; } }
</style>
