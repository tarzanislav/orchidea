<script lang="ts">
  import type { Snippet } from 'svelte'
  import { S } from '../../lib/slovnik'
  import Ikona from '../Ikona.svelte'
  import type { ModelPrehravaca } from './prehravac'
  /** Lišta dole, kým prehrávač nie je cez celé okno. */
  let { m, obal, zvacsi, zavri, roh, stredPred, stredPo, navyse }: {
    m: ModelPrehravaca; obal: Snippet; zvacsi: () => void; zavri: () => void; /** malý obraz v rohu */ roh?: { je: boolean; prepni: () => void }; stredPred?: Snippet; stredPo?: Snippet; navyse?: Snippet
  } = $props()
  let taha = $state<number | null>(null)
  const p = $derived(taha ?? m.os?.p ?? 0)
</script>

<footer>
  <button class="co" onclick={zvacsi} title="Otvoriť prehrávač">
    <span class="obal">{@render obal()}</span>
    <span><b class="jeden">{m.nadpis}</b><small class="jeden">{m.stav === 'chyba' ? m.chyba?.nadpis : m.stav === 'nacitava' ? m.caka : (m.podKratko ?? m.pod)}</small></span>
  </button>
  <div class="stred">
    <div class="tlacidla">
      {@render stredPred?.()}
      {#if m.predosly}<button class="tl tiche ikona" onclick={m.predosly.urob} aria-label={m.predosly.text} title={m.predosly.text}><Ikona meno="dozadu" /></button>{/if}
      <button class="hraj" onclick={m.prepni} aria-label={m.bezi ? 'Pozastaviť' : S.prehrat}><Ikona meno={m.bezi ? 'pauza' : 'hrat'} v={22} /></button>
      {#if m.dalsi}<button class="tl tiche ikona" onclick={m.dalsi.urob} aria-label={m.dalsi.text} title={m.dalsi.text}><Ikona meno="dopredu" /></button>{/if}
      {@render stredPo?.()}
    </div>
    {#if m.os}{@const os = m.os}
      <div class="os">
        <span class="male cisla tlmene">{os.lavy}</span>
        <input type="range" min="0" max="1" step="0.001" value={p} disabled={!os.posun || os.zivy !== undefined} style:--p={`${p * 100}%`} oninput={(e) => (taha = +e.currentTarget.value)} onchange={() => { if (taha !== null) os.posun?.(taha); taha = null }} aria-label="Pozícia" />
        <span class="male cisla tlmene">{os.spolu ?? os.pravy}</span>
      </div>
    {:else if m.nazivo}<span class="nazivo">{m.nazivo.text}</span>{/if}
  </div>
  <div class="koniec">
    {#if m.spat}<button class="tl spat" onclick={m.spat.urob} title={`Späť na ${m.spat.nazov} (Alt B)`}><Ikona meno={m.spat.ikona} v={18} /><span class="jeden">Späť na: {m.spat.nazov}</span></button>{/if}
    <Ikona meno={m.ticho ? 'ticho' : 'zvuk'} /><input type="range" min="0" max="100" value={m.ticho ? 0 : m.hlasitost} oninput={(e) => m.zmenHlasitost(+e.currentTarget.value)} style:--p={`${m.ticho ? 0 : m.hlasitost}%`} aria-label="Hlasitosť" />
    {@render navyse?.()}
    {#if roh}<button class="tl tiche ikona" aria-pressed={roh.je} onclick={roh.prepni} aria-label="Malý obraz v rohu" title="Malý obraz v rohu"><Ikona meno="mensie" /></button>{/if}
    <button class="tl tiche ikona" onclick={zvacsi} aria-label="Na celé okno" title="Na celé okno"><Ikona meno="cela" /></button>
    <button class="tl tiche ikona" onclick={zavri} aria-label="Zavrieť prehrávanie" title="Zavrieť"><Ikona meno="x" /></button>
  </div>
</footer>

<style>
  footer { grid-area: lista; display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1.05fr) minmax(0, 1.25fr); align-items: center; gap: 20px; height: 82px; padding: 0 16px; background: var(--panel); box-shadow: inset 0 1px 0 var(--ciara); }
  .co { display: flex; align-items: center; gap: 13px; }
  .obal { position: relative; flex: none; width: 56px; height: 56px; border-radius: 10px; overflow: hidden; background: var(--akcent-jemny); color: var(--akcent-text); }
  .obal > :global(i) { display: grid; place-items: center; height: 100%; }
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
    .os, .nazivo, .koniec > :global(:not(.spat)), .tlacidla :global(.tl) { display: none; } footer { grid-template-columns: minmax(0, 1fr) auto auto; } .spat { width: 44px; padding: 0; margin: 0; } .spat span { display: none; }
    .obal { width: 48px; height: 48px; }
  }
</style>
