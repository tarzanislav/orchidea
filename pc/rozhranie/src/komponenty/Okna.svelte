<script lang="ts">
  import Ikona from './Ikona.svelte'
  import type { Okno } from './kostra'
  /** Tlačidlá okna. Krížik je vždy vidieť vpravo hore, aj nad obrazom. Bez okna Windows sú len nakreslené. */
  let { okno }: { okno?: Okno } = $props()
</script>

<span class="okna" aria-hidden={okno ? undefined : 'true'}>
  <button class="min" tabindex={okno ? 0 : -1} onclick={okno?.mensie} aria-label="Minimalizovať" title={okno ? 'Minimalizovať' : undefined}></button>
  <button class="max" class:cele={okno?.jeCele} tabindex={okno ? 0 : -1} onclick={okno?.cele} aria-label={okno?.jeCele ? 'Obnoviť veľkosť' : 'Maximalizovať'} title={okno ? (okno.jeCele ? 'Obnoviť veľkosť' : 'Maximalizovať') : undefined}></button>
  <button class="zav" tabindex={okno ? 0 : -1} onclick={okno?.zavri} aria-label="Zavrieť" title={okno ? 'Zavrieť' : undefined}><Ikona meno="x" v={16} /></button>
</span>

<style>
  .okna { display: flex; flex: none; align-self: stretch; color: var(--text-2); } button { display: grid; place-items: center; width: 44px; height: 100%; min-height: 40px; } button:hover { background: var(--plocha-2); } button:focus-visible { outline-offset: -3px; } .zav { color: var(--text); } .zav:hover { background: #c42b1c; color: #fff; }
  .min::before { content: ''; width: 11px; height: 1.5px; background: currentColor; } .max::before { content: ''; width: 10px; height: 10px; border: 1.5px solid currentColor; border-radius: 2px; }
  .cele::before { border-top-width: 1.5px; box-shadow: 3px -3px 0 -1.5px var(--panel), 3px -3px 0 0 currentColor; width: 9px; height: 9px; transform: translate(-1px, 1.5px); }
  @media (max-width: 760px) { .okna { display: none; } }
</style>
