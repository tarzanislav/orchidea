<script lang="ts">
  import Ikona from '../Ikona.svelte'
  /** Deň, noc a farebný vzhľad; každý vzhľad je hneď vidieť na ukážke. */
  type Rezim = 'auto' | 'den' | 'noc'
  let { rezim, tema, zmenRezim, zmenTemu }: { rezim: Rezim; tema: string; zmenRezim: (r: Rezim) => void; zmenTemu: (t: string) => void } = $props()
  const vzhlady = [['phalaenopsis', 'Phalaenopsis', 'Nočná modrá a purpur'], ['vanda', 'Vanda', 'Orchideová fialová'], ['dendrobium', 'Dendrobium', 'Morská modrá'], ['cymbidium', 'Cymbidium', 'Zelená ako list'], ['oncidium', 'Oncidium', 'Teplá zlatá'], ['grafit', 'Grafit', 'Neutrálna, pre prácu s farbou']] as const
  const rezimy = [['auto', 'Podľa Windows'], ['den', 'Deň'], ['noc', 'Noc']] as const
</script>

<div class="riadok"><span><b>Deň a noc</b><small>Každý vzhľad má oba režimy</small></span><div class="segment">{#each rezimy as [r, t] (r)}<button aria-pressed={rezim === r} onclick={() => zmenRezim(r)}>{t}</button>{/each}</div></div>
<div class="vzhlady">{#each vzhlady as [id, n, o] (id)}
  <button class="vzhlad" aria-pressed={tema === id} onclick={() => zmenTemu(id)}>
    <span class="ukazka" data-tema={id} data-rezim={rezim === 'den' ? 'den' : 'noc'}><i class="bok"><u></u><u class="akt"></u><u></u></i><i class="pl"><u class="vel"></u><u class="tlac"></u></i></span>
    <span class="meno">{n}{#if tema === id}<Ikona meno="fajka" v={17} />{/if}</span><small>{o}</small>
  </button>{/each}</div>

<style>
  .vzhlady { display: grid; grid-template-columns: repeat(auto-fill, minmax(184px, 1fr)); gap: 16px; padding: 18px 0 6px; }
  .ukazka { display: flex; height: 104px; border-radius: 13px; overflow: hidden; background: var(--pozadie); margin-bottom: 9px; outline: 2px solid transparent; outline-offset: 3px; box-shadow: inset 0 0 0 1px var(--ciara); } .vzhlad:hover .ukazka { outline-color: var(--ciara-2); } .vzhlad[aria-pressed='true'] .ukazka { outline-color: var(--akcent-nad); }
  .ukazka i, .ukazka u { display: block; } .bok { width: 34%; padding: 14px 10px; background: var(--panel); } .bok u { height: 9px; margin-bottom: 8px; border-radius: 5px; background: var(--plocha-2); } .bok .akt { background: var(--akcent); } .pl { flex: 1; padding: 14px 12px; } .vel { height: 42px; border-radius: 8px; background: var(--plocha); } .tlac { width: 46%; height: 14px; margin-top: 10px; border-radius: 7px; background: var(--akcent); }
  .meno { display: flex; align-items: center; justify-content: space-between; font-weight: 650; }
  small { display: block; margin-top: 2px; font-size: 13.5px; color: var(--text-3); }
</style>
