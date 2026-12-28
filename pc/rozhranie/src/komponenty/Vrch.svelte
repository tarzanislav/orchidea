<script lang="ts">
  import { app, chod, rad } from '../lib/stav.svelte'
  import Ikona from './Ikona.svelte'
  import Karty from './Karty.svelte'
  const noc = $derived(app.rezim !== 'den')
  const karty = $derived(app.rozlozenie === 1 && !app.uzke)
  const vrade = $derived(rad.ulohy.filter((u) => u.stav !== 'hotove').length)
</script>

<!-- V programe je to horný okraj okna: dá sa zaň okno chytiť a presúvať. -->
<header class:karty>
  <div class="znacka"><img src="./orchidea.png" alt="" width="28" height="28" /><b>ORCHIDEA</b></div>
  {#if karty}<Karty druh="navrchu" />{/if}
  <button class="hladat" onclick={() => (app.hladanie = true)} title="Hľadať vo všetkom (Ctrl K)">
    <Ikona meno="hladat" v={18} /><span class="jeden">{karty ? 'Hľadať vo všetkom' : 'Hľadať film, stanicu alebo skladbu'}</span><kbd>Ctrl K</kbd>
  </button>
  <div class="vpravo">
    {#if karty || app.uzke}
      {#if karty}<button class="tl tiche ikona" aria-current={app.stranka === 'stahovanie' ? 'page' : undefined} onclick={() => chod('stahovanie')} title="Sťahovanie" aria-label={`Sťahovanie, v poradí ${vrade}`}><Ikona meno="stiahnut" v={20} />{#if vrade}<em class="cisla">{vrade}</em>{/if}</button>{/if}
      <button class="tl tiche ikona" aria-current={app.stranka === 'nastavenia' ? 'page' : undefined} onclick={() => chod('nastavenia')} title="Nastavenia" aria-label="Nastavenia"><Ikona meno="nastavenia" v={20} /></button>
    {/if}
    <button class="tl tiche ikona" onclick={() => (app.rezim = noc ? 'den' : 'noc')} title={noc ? 'Denný vzhľad' : 'Nočný vzhľad'} aria-label={noc ? 'Denný vzhľad' : 'Nočný vzhľad'}><Ikona meno={noc ? 'slnko' : 'mesiac'} v={18} /></button>
    <span class="okna" aria-hidden="true"><i class="min"></i><i class="max"></i><i class="zav"><Ikona meno="x" v={15} /></i></span>
  </div>
</header>

<style>
  header { grid-area: vrch; display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 520px) minmax(0, 1fr); align-items: center; gap: 14px; padding: 0 0 0 16px; background: var(--panel); }
  header.karty { grid-template-columns: auto auto minmax(38px, 1fr) auto; gap: 18px; }
  .znacka { display: flex; align-items: center; gap: 11px; }
  .znacka img { border-radius: 8px; }
  .znacka b { font: 850 16px var(--pismo-titul); letter-spacing: 0.045em; }
  .hladat { display: flex; align-items: center; gap: 10px; height: 34px; padding: 0 8px 0 13px; border-radius: 10px; background: var(--plocha); color: var(--text-3); font-size: 14px; transition: background-color 0.15s; }
  .karty .hladat { justify-self: end; width: min(300px, 100%); }
  .hladat:hover { background: var(--plocha-2); color: var(--text-2); }
  .hladat span { flex: 1; }
  kbd { font: 600 13px var(--pismo); padding: 2px 8px; border-radius: 6px; background: var(--panel); color: var(--text-3); white-space: nowrap; }
  .vpravo { display: flex; justify-content: flex-end; align-items: center; height: 100%; }
  .vpravo .tl { position: relative; } .vpravo [aria-current] { background: var(--akcent-jemny); color: var(--akcent-text); }
  em { position: absolute; top: 0; right: 0; min-width: 18px; padding: 0 5px; border-radius: 10px; background: var(--akcent); color: var(--na-akcente); font: 700 12px/18px var(--pismo); text-align: center; }
  .okna { display: flex; height: 100%; margin-left: 8px; color: var(--text-2); }
  .okna i { display: grid; place-items: center; width: 44px; height: 100%; }
  .okna i:hover { background: var(--plocha-2); }
  .okna .zav:hover { background: #c42b1c; color: #fff; }
  .min::before { content: ''; width: 11px; height: 1.5px; background: currentColor; }
  .max::before { content: ''; width: 10px; height: 10px; border: 1.5px solid currentColor; border-radius: 2px; }
  @media (max-width: 1240px) { .karty .znacka b { display: none; } header.karty { gap: 12px; } }
  @media (max-width: 1080px) { .karty .hladat { width: 38px; padding: 0; justify-content: center; } .karty .hladat span, .karty kbd { display: none; } }
  @media (max-width: 760px) {
    header { grid-template-columns: auto minmax(0, 1fr) auto; padding-left: 12px; }
    .znacka b, kbd { display: none; }
    .okna { display: none; }
  }
</style>
