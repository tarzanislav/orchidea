<script lang="ts">
  import Ikona from './Ikona.svelte'
  import { cisty, type Riadok } from '../lib/stav.svelte'
  /** Ktoré riadky stránka ukáže a v akom poradí. Rovnaké na Domove aj v Kinovni. */
  let { riadky, zmen }: { riadky: Riadok[]; zmen: (r: Riadok[]) => void } = $props()
  let otvorene = $state(false)
  let koren: HTMLElement | undefined = $state()
  function posun(i: number, o: number) { const r = [...riadky], j = i + o; if (!r[j]) return; [r[i], r[j]] = [r[j]!, r[i]!]; zmen(r) }
</script>

<svelte:window onpointerdown={(e) => { if (otvorene && !koren?.contains(e.target as Node)) otvorene = false }} />

<div class="us" bind:this={koren}>
  <button class="tl tiche" aria-expanded={otvorene} onclick={() => (otvorene = !otvorene)}><Ikona meno="nastavenia" v={18} />Usporiadať</button>
  {#if otvorene}
    <div class="okno" role="group" aria-label="Usporiadať riadky">
      {#each riadky as r, i (r.id)}
        <div class="r"><label><input type="checkbox" id={`riadok-${cisty(r.id)}`} checked={r.vidno} onchange={() => zmen(riadky.map((x) => (x === r ? { ...x, vidno: !x.vidno } : x)))} />{r.nazov}</label>
          <button class="hore" onclick={() => posun(i, -1)} disabled={!i} aria-label={`${r.nazov} vyššie`} title="Vyššie"><Ikona meno="dole" v={16} /></button><button onclick={() => posun(i, 1)} disabled={i === riadky.length - 1} aria-label={`${r.nazov} nižšie`} title="Nižšie"><Ikona meno="dole" v={16} /></button></div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .us { position: relative; } .okno { position: absolute; right: 0; top: calc(100% + 6px); z-index: 20; width: 310px; padding: 8px; border-radius: 14px; background: var(--plocha); box-shadow: var(--tien), 0 0 0 1px var(--ciara); }
  .r { display: flex; align-items: center; height: 42px; padding: 0 4px 0 10px; border-radius: 9px; } .r:hover { background: var(--plocha-2); } label { flex: 1; display: flex; align-items: center; gap: 11px; height: 100%; font-weight: 600; cursor: pointer; } input { width: 18px; height: 18px; margin: 0; accent-color: var(--akcent); }
  .r button { display: grid; place-items: center; width: 32px; height: 32px; border-radius: 8px; color: var(--text-2); } .r button:hover { background: var(--plocha); } .r button:disabled { opacity: 0.25; } .hore { transform: rotate(180deg); }
</style>
