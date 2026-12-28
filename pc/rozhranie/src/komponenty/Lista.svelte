<script lang="ts">
  import { app, dalsia, dlzka, druha, hms, prehod, zvacsi } from '../lib/stav.svelte'
  import { TERAZ, cas, teraz } from '../lib/udaje'
  import Ikona from './Ikona.svelte'
  import Obraz from './Obraz.svelte'
  const h = $derived(app.hra!)
  const o = $derived(h.titul ?? h.album ?? h.stanica)
  const r = $derived(h.stanica ? teraz(h.stanica) : undefined)
  const p = $derived(r ? (TERAZ - r.od) / (r.do - r.od) : app.pozicia)
  const sekund = $derived(dlzka(h))
  const spat = $derived(druha())
  const obraz = $derived(h.druh === 'tv' || h.druh === 'video')
  const mmss = (s: number) => hms(s, sekund >= 3600)
</script>

<footer>
  <button class="co" onclick={() => zvacsi(true)} title="Otvoriť prehrávač">
    <span class="obal">{#if o}<Obraz scena={o.scena} paleta={o.paleta} />{:else}<i><Ikona meno="radio" v={24} /></i>{/if}</span>
    <span><b class="jeden">{r ? r.nazov : h.nazov}</b><small class="jeden">{r ? h.nazov : h.pod}</small></span>
  </button>
  <div class="stred">
    <div class="tlacidla">
      <button class="tl tiche ikona" onclick={() => dalsia(-1)} aria-label="Predchádzajúca"><Ikona meno="dozadu" /></button>
      <button class="hraj" onclick={() => (app.hra_bezi = !app.hra_bezi)} aria-label={app.hra_bezi ? 'Pozastaviť' : 'Prehrať'}><Ikona meno={app.hra_bezi ? 'pauza' : 'hrat'} v={22} /></button>
      <button class="tl tiche ikona" onclick={() => dalsia(1)} aria-label="Ďalšia"><Ikona meno="dopredu" /></button>
    </div>
    {#if h.druh === 'radio'}
      <span class="nazivo">Naživo</span>
    {:else}
      <div class="os">
        <span class="male cisla tlmene">{r ? cas(r.od) : mmss(p * sekund)}</span>
        <input type="range" min="0" max="1" step="0.001" value={p} disabled={!!r} style:--p={`${p * 100}%`} oninput={(e) => (app.pozicia = +e.currentTarget.value)} aria-label="Pozícia" />
        <span class="male cisla tlmene">{r ? cas(r.do) : mmss(sekund)}</span>
      </div>
    {/if}
  </div>
  <div class="koniec">
    {#if spat}<button class="tl spat" onclick={prehod} title={`Späť na ${spat.hra.nazov} (Alt B)`}><Ikona meno={spat.hra.druh === 'tv' ? 'ziva' : 'film'} v={18} /><span class="jeden">Späť na: {spat.hra.nazov}</span></button>{/if}
    <Ikona meno="zvuk" /><input type="range" min="0" max="100" bind:value={app.hlasitost} style:--p={`${app.hlasitost}%`} aria-label="Hlasitosť" />
    {#if obraz}<button class="tl tiche ikona" aria-pressed={app.okienko} onclick={() => zvacsi(false, !app.okienko)} aria-label="Malý obraz v rohu" title="Malý obraz v rohu"><Ikona meno="mensie" /></button>{/if}
    <button class="tl tiche ikona" onclick={() => zvacsi(true)} aria-label="Na celé okno" title="Na celé okno"><Ikona meno="cela" /></button>
    <button class="tl tiche ikona" onclick={() => (app.hra = null)} aria-label="Zavrieť prehrávanie" title="Zavrieť"><Ikona meno="x" /></button>
  </div>
</footer>

<style>
  footer { grid-area: lista; display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1.05fr) minmax(0, 1.25fr); align-items: center; gap: 20px; height: 82px; padding: 0 16px; background: var(--panel); box-shadow: inset 0 1px 0 var(--ciara); }
  .co { display: flex; align-items: center; gap: 13px; }
  .obal { position: relative; flex: none; width: 56px; height: 56px; border-radius: 10px; overflow: hidden; background: var(--akcent-jemny); color: var(--akcent-text); }
  .obal i { display: grid; place-items: center; height: 100%; }
  .co b, .co small { display: block; }
  .co b { font-weight: 650; }
  small { font-size: 13px; color: var(--text-3); }
  .stred { display: grid; justify-items: center; gap: 2px; }
  .tlacidla { display: flex; align-items: center; gap: 8px; }
  .hraj { display: grid; place-items: center; width: 40px; height: 40px; border-radius: 50%; background: var(--text); color: var(--pozadie); transition: transform 0.12s; }
  .hraj:hover { transform: scale(1.06); }
  .os { display: grid; grid-template-columns: 52px minmax(0, 1fr) 52px; align-items: center; gap: 10px; width: 100%; }
  .os span:first-child { text-align: right; }
  .nazivo { font-weight: 650; font-size: 13px; color: var(--akcent-text); }
  .koniec { display: flex; justify-content: flex-end; align-items: center; gap: 8px; color: var(--text-2); }
  .koniec input { width: 90px; flex: none; }
  .spat { max-width: 230px; margin-right: 8px; } .spat span { min-width: 0; }
  @media (max-width: 1240px) { .koniec input, .koniec > :global(svg) { display: none; } }
  @media (max-width: 860px) {
    footer { grid-template-columns: minmax(0, 1fr) auto; height: 68px; gap: 8px; padding: 0 10px; }
    .os, .nazivo, .koniec > :not(.spat), .tlacidla .tl { display: none; } footer { grid-template-columns: minmax(0, 1fr) auto auto; } .spat { width: 44px; padding: 0; margin: 0; } .spat span { display: none; }
    .obal { width: 48px; height: 48px; }
  }
</style>
