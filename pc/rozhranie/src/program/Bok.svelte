<script lang="ts">
  /* Ponuka otvorenej časti vľavo: hľadanie, stránky a pod nimi to, čo k otvorenej stránke patrí. */
  import type { Snippet } from 'svelte'
  import Ikona from '../komponenty/Ikona.svelte'
  import { app, castStranky, chod } from './stav.svelte'
  import { vod } from './vod.svelte'
  let { pole, children }: { pole: Snippet; children?: Snippet } = $props()
  const cast = $derived(castStranky(app.stranka))
  const stranky = $derived((cast?.stranky ?? []).filter(([id]) => id === 'program' || app.stav?.vod))
  const pocet = (id: string) => (id === 'filmy' ? vod.film : id === 'serialy' ? vod.serial : null)?.kategorie?.vsetky || null
</script>

<nav class="bok" aria-label={`Ponuka ${cast?.text}`}>
  {@render pole()}
  <div class="posuv">
    {#if stranky.length > 1}{#each stranky as [id, text, ikona] (id)}<button class="stranka-tv" aria-current={app.stranka === id ? 'page' : undefined} onclick={() => chod(id)}><Ikona meno={ikona} v={20} /><span>{text}</span>{#if pocet(id)}<small class="cisla">{pocet(id)!.toLocaleString('sk')}</small>{/if}</button>{/each}{/if}
    {@render children?.()}
  </div>
</nav>

<style>
  .bok { display: flex; flex-direction: column; min-height: 0; padding: 14px 0 0 12px; background: var(--panel); box-shadow: inset -1px 0 0 var(--ciara); }
  .bok :global(.pole) { width: auto; min-width: 0; height: 40px; margin: 0 12px 10px 0; padding: 0 10px 0 12px; } .bok :global(.pole input) { flex: 1; min-width: 0; } .bok :global(.pole button) { display: grid; padding: 4px; border-radius: 6px; }
  .posuv { flex: 1; min-height: 0; padding: 0 8px 16px 0; } .posuv :global(h2) { margin: 16px 12px 6px; font: 650 13.5px var(--pismo); color: var(--text-2); }
  .posuv > :global(button) { display: flex; align-items: center; gap: 12px; width: 100%; min-height: 40px; padding: 0 12px; border-radius: 11px; font-weight: 600; font-size: 14.5px; color: var(--text-2); } .posuv > :global(.kat) { min-height: 36px; } .posuv > :global(button:hover) { background: var(--plocha); color: var(--text); } .posuv > :global(button span) { flex: 1; } .posuv > :global(button small) { font-size: 13px; font-weight: 550; color: inherit; }
  .posuv > :global(button[aria-pressed='true']) { background: var(--plocha-2); color: var(--text); }
  .posuv > .stranka-tv[aria-current] { background: var(--akcent-jemny); color: var(--akcent-text); }
</style>
