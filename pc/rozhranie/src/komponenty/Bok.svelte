<script lang="ts">
  import { app, chod, modul, rad, rychlost } from '../lib/stav.svelte'
  import { def, moduly, spolocne } from '../lib/moduly'
  import { tok } from '../lib/slovnik'
  import { skupiny } from '../lib/udaje'
  import Ikona from './Ikona.svelte'
  import Kvet from './Kvet.svelte'
  const vsetko = $derived(app.rozlozenie === 3 && !app.uzke)
  const casti = $derived(vsetko ? [...moduly, ...spolocne].map((m) => ({ nadpis: m.menu.flatMap((g) => g.polozky).length > 1 ? m.text : '', polozky: m.menu.flatMap((g) => g.polozky).filter((x) => !['rozpravky', 'fond'].includes(x.id)) })) : def(modul()).menu)
  const bezi = $derived(rad.bezi ? rad.ulohy.filter((u) => u.stav === 'stahuje') : [])
  const vrade = $derived(rad.ulohy.filter((u) => u.stav !== 'hotove').length)
  const celkom = $derived(bezi.length ? bezi.reduce((a, u) => a + u.p * u.gb, 0) / bezi.reduce((a, u) => a + u.gb, 0) : vrade ? 0 : 1)
</script>

<nav class="bok" class:vsetko aria-label={vsetko ? 'Hlavná ponuka' : `Ponuka ${def(modul()).text}`}>
  {#each casti as { nadpis, polozky } (polozky[0]!.id)}
    {#if nadpis}<h2>{nadpis}</h2>{/if}
    <ul>
      {#each polozky as { id, text, ikona } (id)}
        <li>
          <button aria-current={app.stranka === id ? 'page' : undefined} onclick={() => chod(id)} title={text}>
            <Ikona meno={ikona} v={21} /><span>{text}</span>
            {#if id === 'stahovanie' && vrade}<em class="cisla">{vrade}</em>{/if}
          </button>
        </li>
      {/each}
    </ul>
  {/each}
  {#if !vsetko && (app.stranka === 'ziva' || app.stranka === 'program')}
    <h2 class="sirsie">Skupiny staníc</h2>
    <ul class="skupiny sirsie">{#each skupiny as s (s)}<li><button aria-pressed={app.skupina === s} onclick={() => (app.skupina = s)}>{s}</button></li>{/each}</ul>
  {/if}
  <button class="prave" onclick={() => chod('stahovanie')} title="Otvoriť sťahovanie">
    <Kvet p={celkom} v={42} />
    <span><b class="cisla">{bezi.length ? tok(rychlost()) : 'Pokoj'}</b><small>{bezi.length ? (bezi.length === 1 ? 'Sťahuje sa 1 súbor' : `Sťahujú sa ${bezi.length} súbory`) : 'Nič sa nesťahuje'}</small></span>
  </button>
</nav>

<style>
  nav { grid-area: bok; display: flex; flex-direction: column; padding: 10px 12px 14px; background: var(--panel); overflow-y: auto; scrollbar-width: none; }
  h2 { margin: 18px 12px 6px; font: 600 13px var(--pismo); letter-spacing: 0; color: var(--text-3); }
  .vsetko h2 { margin-top: 13px; }
  li + li { margin-top: 2px; }
  li button { position: relative; display: flex; align-items: center; gap: 13px; width: 100%; height: 40px; padding: 0 12px; border-radius: 11px; font-weight: 600; color: var(--text-2); transition: background-color 0.15s, color 0.15s; }
  .vsetko li button { height: 36px; }
  li button:hover { background: var(--plocha); color: var(--text); }
  li button[aria-current] { background: var(--akcent-jemny); color: var(--akcent-text); }
  .skupiny button { height: 34px; } .skupiny [aria-pressed='true'] { background: var(--plocha-2); color: var(--text); }
  li span { flex: 1; }
  em { min-width: 23px; padding: 1px 7px; border-radius: 12px; background: var(--akcent); color: var(--na-akcente); font: 700 13px/1.5 var(--pismo); text-align: center; }
  .prave { display: flex; align-items: center; gap: 12px; margin-top: auto; padding: 10px 12px; border-radius: 14px; background: var(--plocha); }
  .prave:hover { background: var(--plocha-2); }
  .prave b { display: block; font: 750 17px/1.2 var(--pismo-titul); }
  .prave small { font-size: 13px; color: var(--text-3); }
  @media (max-width: 1020px) and (min-width: 641px) {
    .vsetko { align-items: center; padding-inline: 10px; }
    .vsetko h2 { height: 1px; width: 26px; margin: 9px auto; background: var(--ciara); font-size: 0; }
    .vsetko li button { width: 48px; justify-content: center; padding: 0; }
    .vsetko li span, .vsetko .prave span { display: none; }
    .vsetko em { position: absolute; top: 1px; right: 0; min-width: 19px; padding: 0 5px; }
    .vsetko .prave { padding: 4px; background: none; }
  }
  @media (max-width: 640px) {
    nav { flex-direction: row; gap: 6px; padding: 8px 14px; overflow-x: auto; }
    ul { display: contents; } li + li { margin: 0; } li { flex: none; }
    li button { height: 36px; padding: 0 14px; gap: 8px; border-radius: 18px; background: var(--plocha); font-size: 14px; }
    h2, .prave, .sirsie { display: none; }
  }
</style>
