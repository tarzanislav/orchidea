<script lang="ts">
  import { app, modul, prepni } from '../lib/stav.svelte'
  import { moduly, spolocne, type ModulDef } from '../lib/moduly'
  import Ikona from './Ikona.svelte'
  /** navrchu = karty v hlavičke, pas = zvislý pás vľavo, spodok = telefón, obraz = nad prehrávaným obrazom */
  let { druh }: { druh: 'navrchu' | 'pas' | 'spodok' | 'obraz' } = $props()
  const polozky: ModulDef[] = $derived(druh === 'pas' ? [...moduly, ...spolocne] : druh === 'spodok' ? [...moduly.filter((m) => m.id !== 'tvorba'), spolocne[0]!] : moduly)
</script>

<nav class={druh} aria-label="Moduly">
  {#each polozky as m (m.id)}
    <button class:dolu={m.id === 'stahovanie'} aria-current={modul() === m.id ? 'page' : undefined} onclick={() => prepni(m.id, m.menu[0]!.polozky[0]!.id)} title={m.text}>
      <Ikona meno={m.ikona} v={druh === 'navrchu' || druh === 'obraz' ? 19 : 23} /><span>{m.text}</span>
    </button>
  {/each}
</nav>

<style>
  nav { display: flex; }
  button { display: flex; align-items: center; color: var(--text-2); font-weight: 650; white-space: nowrap; transition: background-color 0.15s, color 0.15s; }
  button:hover { color: var(--text); background: var(--plocha); }
  .navrchu, .obraz { gap: 2px; height: 100%; align-items: center; }
  .navrchu button, .obraz button { gap: 9px; height: 40px; padding: 0 15px; border-radius: 11px; font-size: 15px; }
  .navrchu [aria-current], .pas [aria-current] { background: var(--akcent-jemny); color: var(--akcent-text); }
  .obraz button { color: #fff; } .obraz button:hover { background: rgb(255 255 255 / 0.18); }
  .pas { grid-area: pas; flex-direction: column; gap: 4px; padding: 8px 6px 14px; background: var(--panel); overflow-y: auto; scrollbar-width: none; }
  .pas button, .spodok button { flex-direction: column; justify-content: center; gap: 4px; height: 60px; border-radius: 12px; font-size: 13px; }
  .pas .dolu { margin-top: auto; }
  .spodok { grid-area: spodok; justify-content: space-around; background: var(--panel); box-shadow: inset 0 1px 0 var(--ciara); }
  .spodok button { flex: 1; height: 58px; } .spodok [aria-current] { color: var(--akcent-text); }
  @media (max-width: 1240px) { .navrchu button { padding: 0 11px; gap: 7px; } }
  @media (max-width: 900px) { .navrchu button :global(svg), .obraz { display: none; } }
</style>
