<script lang="ts">
  import { app, chod, rad, rychlost, type Stranka } from '../lib/stav.svelte'
  import Ikona, { type MenoIkony } from './Ikona.svelte'
  import Kvet from './Kvet.svelte'
  type P = [Stranka, string, MenoIkony]
  const skupiny: [string, P[]][] = [
    ['', [['domov', 'Domov', 'domov']]],
    ['Pozerať', [['ziva', 'Živá TV', 'ziva'], ['program', 'TV program', 'program'], ['filmy', 'Filmy', 'film'], ['serialy', 'Seriály', 'serial']]],
    ['Počúvať', [['hudba', 'Hudba', 'hudba'], ['radia', 'Rádiá', 'radio']]],
    ['Moje', [['stahovanie', 'Sťahovanie', 'stiahnut'], ['nastavenia', 'Nastavenia', 'nastavenia']]],
  ]
  const bezi = $derived(rad.bezi ? rad.ulohy.filter((u) => u.stav === 'stahuje') : [])
  const vrade = $derived(rad.ulohy.filter((u) => u.stav !== 'hotove').length)
  const celkom = $derived(bezi.length ? bezi.reduce((a, u) => a + u.p * u.gb, 0) / bezi.reduce((a, u) => a + u.gb, 0) : vrade ? 0 : 1)
</script>

<nav aria-label="Hlavná ponuka">
  {#each skupiny as [meno, polozky] (meno)}
    {#if meno}<h2>{meno}</h2>{/if}
    <ul>
      {#each polozky as [id, text, ikona] (id)}
        <li class:mobil={['domov', 'ziva', 'filmy', 'hudba', 'stahovanie'].includes(id)}>
          <button aria-current={app.stranka === id ? 'page' : undefined} onclick={() => chod(id)} title={text}>
            <Ikona meno={ikona} v={21} /><span>{text}</span>
            {#if id === 'stahovanie' && vrade}<em class="cisla">{vrade}</em>{/if}
          </button>
        </li>
      {/each}
    </ul>
  {/each}
  <button class="prave" onclick={() => chod('stahovanie')} title="Otvoriť sťahovanie">
    <Kvet p={celkom} v={42} />
    <span><b class="cisla">{bezi.length ? `${rychlost().toLocaleString('sk', { maximumFractionDigits: 1 })} MB/s` : 'Pokoj'}</b><small>{bezi.length ? (bezi.length === 1 ? 'Sťahuje sa 1 súbor' : `Sťahujú sa ${bezi.length} súbory`) : 'Nič sa nesťahuje'}</small></span>
  </button>
</nav>

<style>
  nav { grid-area: bok; display: flex; flex-direction: column; padding: 10px 12px 14px; background: var(--panel); overflow-y: auto; scrollbar-width: none; }
  h2 { margin: 18px 12px 6px; font: 600 13px var(--pismo); letter-spacing: 0; color: var(--text-3); }
  li + li { margin-top: 2px; }
  li button { position: relative; display: flex; align-items: center; gap: 13px; width: 100%; height: 40px; padding: 0 12px; border-radius: 11px; font-weight: 600; color: var(--text-2); transition: background-color 0.15s, color 0.15s; }
  li button:hover { background: var(--plocha); color: var(--text); }
  li button[aria-current] { background: var(--akcent-jemny); color: var(--akcent-text); }
  li span { flex: 1; }
  em { min-width: 23px; padding: 1px 7px; border-radius: 12px; background: var(--akcent); color: var(--na-akcente); font: 700 13px/1.5 var(--pismo); text-align: center; }
  .prave { display: flex; align-items: center; gap: 12px; margin-top: auto; padding: 10px 12px; border-radius: 14px; background: var(--plocha); }
  .prave:hover { background: var(--plocha-2); }
  .prave b { display: block; font: 750 17px/1.2 var(--pismo-titul); }
  .prave small { font-size: 13px; color: var(--text-3); }
  @media (max-width: 1020px) {
    nav { align-items: center; padding-inline: 10px; }
    h2 { height: 1px; width: 26px; margin: 9px auto; background: var(--ciara); font-size: 0; }
    li button { width: 48px; justify-content: center; padding: 0; }
    li span, .prave span { display: none; }
    em { position: absolute; top: 1px; right: 0; min-width: 19px; padding: 0 5px; }
    .prave { padding: 4px; background: none; }
  }
  @media (max-width: 640px) {
    nav { flex-direction: row; justify-content: space-around; padding: 0 6px; box-shadow: inset 0 1px 0 var(--ciara); }
    ul { display: contents; }
    li:not(.mobil), h2, .prave { display: none; }
    li + li { margin: 0; }
  }
</style>
