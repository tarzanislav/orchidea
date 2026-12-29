<script lang="ts">
  import type { Snippet } from 'svelte'
  import Ikona from './Ikona.svelte'
  /** Podrobnosti filmu alebo seriálu: obraz cez celú šírku, text na pevnej ploche. Pod nimi sú oddiely stránky. */
  let { obraz, plagat, prelet = false, spat, nazov, povodny, hodnotenie, udaje, popis, akcie, volby, children }: {
    obraz?: Snippet; /** celý plagát vpravo, keď veľký obraz nie je */ plagat?: string; prelet?: boolean; spat: () => void; nazov: string; povodny?: string | null; hodnotenie?: number | null; udaje: string[]; popis?: Snippet; akcie: Snippet; volby?: Snippet; children?: Snippet
  } = $props()
</script>

<article>
  <div class="pozadie" style:view-transition-name={prelet ? 'plagat' : null}>{@render obraz?.()}</div>
  {#if plagat}<img class="plagat" src={plagat} alt="" />{/if}
  <button class="tl spat" onclick={spat}><Ikona meno="vlavo" v={18} />Späť</button>
  <div class="hlavna">
    <h1>{nazov}</h1>
    {#if povodny && povodny !== nazov}<p class="orig">{povodny}</p>{/if}
    <p class="udaje">{#if hodnotenie}<span class="hv"><Ikona meno="plna" v={17} />{hodnotenie.toLocaleString('sk', { maximumFractionDigits: 1 })}</span>{/if}{#each udaje as u, i (i)}<span>{u}</span>{/each}</p>
    <div class="popis">{@render popis?.()}</div>
    <div class="tl-rad">{@render akcie()}</div>
    {@render volby?.()}
  </div>
</article>
{#if children}<div class="stranka oddiely">{@render children()}</div>{/if}

<style>
  article { position: relative; min-height: min(640px, 78vh); display: flex; align-items: flex-end; border-top-left-radius: 14px; }
  .pozadie { position: absolute; inset: 0; overflow: hidden; border-top-left-radius: 14px; mask-image: linear-gradient(#000 45%, transparent); } .pozadie > :global(.obraz) { transform: scale(1.34); transform-origin: 0 58%; }
  article::after { content: ''; position: absolute; inset: 0; background: linear-gradient(90deg, var(--pozadie) 44%, color-mix(in oklab, var(--pozadie) 70%, transparent) 60%, transparent 82%), linear-gradient(transparent 56%, var(--pozadie)); }
  .spat { position: absolute; top: 20px; left: 32px; z-index: 2; background: var(--panel); }
  .hlavna { position: relative; z-index: 1; width: min(900px, 100%); padding: 84px 32px 18px; }
  h1 { font-size: clamp(32px, 4vw, 54px); font-weight: 880; letter-spacing: -0.03em; line-height: 1.02; }
  .orig { margin-top: 6px; color: var(--text-2); font-weight: 550; }
  .udaje { display: flex; flex-wrap: wrap; gap: 4px 18px; margin: 14px 0 12px; font-weight: 600; } .hv { display: inline-flex; align-items: center; gap: 6px; } .hv :global(svg) { color: var(--zlata); }
  .popis { max-width: 58ch; font-size: 16px; line-height: 1.55; }
  .tl-rad { display: flex; gap: 10px; margin: 20px 0 14px; flex-wrap: wrap; }
  .plagat { position: absolute; z-index: 1; right: 7%; bottom: 40px; height: min(74%, 480px); aspect-ratio: 2 / 3; object-fit: cover; border-radius: 16px; box-shadow: var(--tien); }
  .hlavna { user-select: text; } .oddiely > :global(section + section) { margin-top: 36px; } .oddiely > :global(section > h2) { margin-bottom: 14px; }
  @media (max-width: 1240px) { article::after { background: linear-gradient(90deg, var(--pozadie) 56%, color-mix(in oklab, var(--pozadie) 70%, transparent) 74%, transparent), linear-gradient(transparent 50%, var(--pozadie)); } }
  @media (max-width: 1240px) { .plagat { right: 32px; height: 52%; bottom: auto; top: 32px; } } @media (max-width: 960px) { .plagat { display: none; } }
  @media (max-width: 760px) { .hlavna { padding-inline: 16px; } .spat { left: 16px; } article::after { background: linear-gradient(transparent, var(--pozadie) 62%); } }
</style>
