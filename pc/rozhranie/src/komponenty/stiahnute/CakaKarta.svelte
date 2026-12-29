<script lang="ts">
  import Ikona from '../Ikona.svelte'
  import type { Cakajuca } from './stiahnute'
  /** Položka v Na stiahnutie: čo to je (TMDB), či to už v Kinovni je a čo pôjde do súboru. */
  let { c, stopa, stiahni, odober }: { c: Cakajuca; stopa: (id: number) => void; stiahni: () => void; odober: () => void } = $props()
</script>

<li class:bez={!c.obraz}>
  {#if c.obraz}<span class="plagat">{@render c.obraz()}</span>{/if}
  <div class="telo">
    <div class="hlavicka"><h3>{c.nazov}</h3><button class="tl tiche ikona" onclick={odober} title="Odobrať" aria-label={`Odobrať ${c.nazov}`}><Ikona meno="x" v={18} /></button></div>
    {#if c.udaje}<p class="udaje">{c.udaje}{#if c.hodnotenie}<b class="cisla"><Ikona meno="plna" v={14} />{c.hodnotenie}</b>{/if}</p>{/if}
    {#if c.vKinovni}<p class="mam"><Ikona meno="film" v={16} />{c.vKinovni}</p>{/if}
    {#if c.popis}<p class="popis">{c.popis}</p>{/if}
    <p class="kedy">{c.pod}</p>
    {#each [['Zvuk', c.zvuk], ['Titulky', c.titulky]] as const as [n, v] (n)}
      <div class="stopy"><span>{n}</span>{#each v as s (s.id)}<button aria-pressed={s.oznacena} onclick={() => stopa(s.id)}><Ikona meno={s.oznacena ? 'fajka' : 'x'} v={14} />{s.meno}</button>{:else}<i>žiadne</i>{/each}</div>
    {/each}
    <button class="tl dole" onclick={stiahni}><Ikona meno="stiahnut" v={17} />Stiahnuť</button>
  </div>
</li>

<style>
  li { display: grid; grid-template-columns: 116px minmax(0, 1fr); gap: 16px; padding: 14px; border-radius: 16px; background: var(--plocha); box-shadow: inset 0 0 0 1px var(--ciara); } .bez { grid-template-columns: minmax(0, 1fr); }
  .plagat { position: relative; align-self: start; aspect-ratio: 2 / 3; border-radius: 10px; overflow: hidden; } .plagat > :global(img) { width: 100%; height: 100%; object-fit: cover; }
  .telo { display: flex; flex-direction: column; gap: 6px; min-width: 0; } .hlavicka { display: flex; align-items: flex-start; gap: 8px; } h3 { flex: 1; font-size: 17px; } .hlavicka .tl { margin: -7px -8px -4px 0; }
  p { font-size: 14px; color: var(--text-2); } .udaje { display: flex; flex-wrap: wrap; gap: 4px 12px; } .udaje b { display: inline-flex; align-items: center; gap: 4px; color: var(--zlata-text); } .mam { display: flex; align-items: center; gap: 6px; font-weight: 700; color: var(--dobre); }
  .popis { display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; color: var(--text); } .kedy { font-weight: 600; }
  .stopy { display: flex; flex-wrap: wrap; align-items: center; gap: 5px; font-size: 13px; } .stopy span { width: 48px; font-weight: 650; color: var(--text-2); } .stopy i { font-style: normal; color: var(--text-3); }
  .stopy button { display: inline-flex; align-items: center; gap: 5px; height: 27px; padding: 0 10px 0 7px; border-radius: 14px; font-size: 13px; font-weight: 600; color: var(--text-3); text-decoration: line-through; box-shadow: inset 0 0 0 1.5px var(--ciara-2); } .stopy [aria-pressed='true'] { background: var(--akcent-jemny); color: var(--akcent-text); text-decoration: none; box-shadow: none; }
  .dole { align-self: flex-start; margin-top: auto; }
</style>
