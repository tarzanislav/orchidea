<script lang="ts">
  import Ikona from './Ikona.svelte'
  import type { Karta } from './kostra'
  /** navrchu = karty v hlavičke, spodok = telefón, obraz = nad prehrávaným obrazom */
  let { druh, karty }: { druh: 'navrchu' | 'spodok' | 'obraz'; karty: Karta[] } = $props()
</script>

<nav class={druh} aria-label="Moduly">
  {#each karty as m (m.id)}
    <button aria-current={m.je ? 'page' : undefined} onclick={m.otvor} title={m.text}>
      <Ikona meno={m.ikona} v={druh === 'spodok' ? 23 : 19} /><span>{m.text}</span>
    </button>
  {/each}
</nav>

<style>
  nav { display: flex; }
  button { display: flex; align-items: center; color: var(--text-2); font-weight: 650; white-space: nowrap; transition: background-color 0.15s, color 0.15s; }
  button:hover { color: var(--text); background: var(--plocha); }
  .navrchu, .obraz { gap: 2px; height: 100%; align-items: center; }
  .navrchu button, .obraz button { gap: 9px; height: 40px; padding: 0 15px; border-radius: 11px; font-size: 15px; }
  .navrchu [aria-current] { background: var(--akcent-jemny); color: var(--akcent-text); }
  .obraz button { color: #fff; } .obraz button:hover { background: rgb(255 255 255 / 0.18); }
  .spodok button { flex-direction: column; justify-content: center; gap: 4px; height: 60px; border-radius: 12px; font-size: 13px; }
  .spodok { grid-area: spodok; justify-content: space-around; background: var(--panel); box-shadow: inset 0 1px 0 var(--ciara); }
  .spodok button { flex: 1; height: 58px; } .spodok [aria-current] { color: var(--akcent-text); }
  @media (max-width: 1240px) { .navrchu button { padding: 0 11px; gap: 7px; } }
  @media (max-width: 900px) { .navrchu button :global(svg), .obraz { display: none; } }
</style>
