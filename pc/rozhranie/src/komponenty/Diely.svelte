<script module lang="ts">
  export interface Diel { id: string; cislo: number; nazov: string; udaj: string; opis?: string | null; podiel: number; pozrete: boolean; /** už čaká na stiahnutie alebo sa sťahuje */ stiahnut?: 'da' | 'caka' | 'nie'; /** súbor nie je, nedá sa pustiť */ chyba?: boolean }
</script>

<script lang="ts">
  import type { Snippet } from 'svelte'
  import Ikona from './Ikona.svelte'
  /** Diely seriálu po sériách. Bez `hraj` sa diel len ukazuje. */
  let { serie, seria, vyber, diely, obraz, hraj, stiahni, oznac, vsetko, vsetky, stav }: {
    serie: { id: number; text: string }[]; seria: number; vyber: (n: number) => void; diely: Diel[]; obraz: Snippet<[Diel, number]>
    hraj?: (d: Diel, i: number) => void; stiahni?: (d: Diel, i: number) => void; oznac: (d: Diel, i: number) => void
    /** stiahnuť celú sériu */ vsetko?: { ide: boolean; urob: () => void }; vsetky?: () => void; /** séria sa ešte načítava alebo neprišla */ stav?: Snippet
  } = $props()
</script>

{#snippet telo(d: Diel, i: number)}
  <span class="ukazka">{@render obraz(d, i)}{#if hraj && !d.chyba}<span class="hr"><Ikona meno="hrat" v={20} /></span>{/if}{#if d.podiel > 0 && d.podiel < 1}<span class="priebeh"><i style:width={`${d.podiel * 100}%`}></i></span>{/if}</span>
  <span class="text"><b>{d.cislo}. {d.nazov}</b><small class="cisla">{d.udaj}</small>{#if d.opis}<span class="deje">{d.opis}</span>{/if}</span>
{/snippet}

<section>
  <div class="hlava"><h2>Diely</h2><div class="pilulky">{#each serie as s (s.id)}<button class="pilulka" aria-pressed={seria === s.id} onclick={() => vyber(s.id)}>{s.text}</button>{/each}</div><span class="volno"></span>
    {#if vsetky}<button class="tl tiche" onclick={vsetky}><Ikona meno="fajka" v={18} />Celá séria pozretá</button>{/if}
    {#if vsetko}<button class="tl" disabled={!vsetko.ide} onclick={vsetko.urob}><Ikona meno="stiahnut" v={18} />Stiahnuť sériu</button>{/if}</div>
  {@render stav?.()}
  <ol>
    {#each diely as d, i (d.id)}
      <li>
        {#if hraj && !d.chyba}<button class="diel" onclick={() => hraj(d, i)}>{@render telo(d, i)}</button>{:else}<div class="diel">{@render telo(d, i)}</div>{/if}
        <span class="akcie">{#if stiahni}<button class="tl tiche ikona caka" class:je={d.stiahnut === 'caka'} disabled={d.stiahnut === 'nie'} aria-pressed={d.stiahnut === 'caka'} onclick={() => stiahni(d, i)} aria-label={d.stiahnut === 'caka' ? `Odobrať diel ${d.cislo} z Na stiahnutie` : `Stiahnuť diel ${d.cislo}`} title={d.stiahnut === 'caka' ? 'Odobrať z Na stiahnutie' : 'Stiahnuť diel'}><Ikona meno="stiahnut" v={19} /></button>{/if}<button class="tl tiche ikona videl" class:je={d.pozrete} aria-pressed={d.pozrete} onclick={() => oznac(d, i)} aria-label={`Diel ${d.cislo} pozretý`} title={d.pozrete ? 'Pozreté' : 'Označiť ako pozreté'}><Ikona meno="fajka" v={19} /></button></span>
      </li>
    {/each}
  </ol>
</section>

<style>
  ol { margin: 0; padding: 0; list-style: none; display: grid; gap: 4px; margin-inline: -10px; } ol li { display: flex; align-items: center; gap: 6px; padding-right: 10px; border-radius: 14px; } ol li:hover { background: var(--plocha); }
  .hr { position: absolute; inset: 0; margin: auto; display: grid; place-items: center; width: 44px; height: 44px; border-radius: 50%; background: #fff; color: #11162a; opacity: 0; transition: opacity 0.15s; } .diel:hover .hr, .diel:focus-visible .hr { opacity: 1; }
  .akcie { display: flex; } .akcie .tl { opacity: 0; } li:hover .akcie .tl, .akcie .tl:focus-visible, .akcie .je { opacity: 1; } .akcie .je { color: var(--dobre); }
  .priebeh { position: absolute; inset: auto 0 0; height: 5px; background: rgb(255 255 255 / 0.3); } .priebeh i { display: block; height: 100%; background: var(--akcent-nad); }
  .diel { flex: 1; display: grid; grid-template-columns: 176px minmax(0, 1fr); gap: 18px; align-items: center; padding: 10px; border-radius: 14px; } .ukazka { position: relative; display: block; aspect-ratio: 16 / 9; border-radius: var(--r-stred); overflow: hidden; } .text b { font-size: 16px; } .deje { display: block; margin-top: 4px; color: var(--text-2); }
  .ukazka > :global(img) { display: block; width: 100%; height: 100%; object-fit: cover; } .tl:disabled { opacity: 0.45; cursor: default; } .hlava { margin-bottom: 10px; } b, small { display: block; } b { font-weight: 680; } small { font-size: 13px; color: var(--text-3); } .akcie .caka.je { color: var(--akcent-text); } div.diel { user-select: text; }
  @media (max-width: 760px) { .diel { grid-template-columns: 112px minmax(0, 1fr); gap: 12px; } .deje { display: none; } }
</style>
