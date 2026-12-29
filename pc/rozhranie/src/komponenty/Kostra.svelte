<script lang="ts">
  import type { Snippet } from 'svelte'
  import Bok from './Bok.svelte'
  import Vrch from './Vrch.svelte'
  import type { ComponentProps } from 'svelte'
  /** Rozloženie okna: horný pás, ponuka vľavo, obsah so svetlom, dole lišta prehrávača. */
  let { vrch, bok, popis, svetlo, okienko = false, plocha = $bindable(), pata, children }: {
    vrch: ComponentProps<typeof Vrch>; bok?: ComponentProps<typeof Bok>; popis: string; svetlo: string; okienko?: boolean; plocha?: HTMLElement | null; pata?: Snippet; children: Snippet
  } = $props()
</script>

<div class="okno" class:s-panelom={bok} class:s-okienkom={okienko} style:--svetlo={svetlo}>
  <Vrch {...vrch} />
  {#if bok}<Bok {...bok} />{/if}
  <main class="posuv" aria-label={popis} bind:this={plocha}>{@render children()}</main>
  {@render pata?.()}
</div>

<style>
  .okno { display: grid; height: 100%; grid-template: 56px minmax(0, 1fr) auto / auto minmax(0, 1fr); grid-template-areas: 'vrch vrch' 'bok obsah' 'lista lista'; }
  .okno { background: radial-gradient(90% 62% at 62% 0%, color-mix(in oklab, var(--svetlo) var(--sila), transparent), transparent 78%), var(--panel); transition: --svetlo 0.9s; }
  .okno :global(header), .okno :global(nav.bok) { background: none; }
  .okno :global(nav.bok) { width: var(--bok); }
  .s-okienkom { --okienko: clamp(240px, 24vw, 372px); }
  .s-okienkom main :global(.stranka) { padding-bottom: calc(var(--okienko) * 0.5625 + 44px); }
  main { grid-area: obsah; background: radial-gradient(80% 460px at 58% -40px, color-mix(in oklab, var(--svetlo) var(--sila), transparent), transparent), var(--pozadie); box-shadow: inset 0 1px 0 var(--ciara); }
  .s-panelom main { border-top-left-radius: 14px; box-shadow: inset 1px 1px 0 var(--ciara); }
  @media (max-width: 1020px) { .okno { --bok: 196px; } }
  @media (max-width: 640px) {
    .okno { grid-template: 48px auto minmax(0, 1fr) auto 58px / minmax(0, 1fr); grid-template-areas: 'vrch' 'bok' 'obsah' 'lista' 'spodok'; }
    .okno :global(nav.bok) { width: auto; }
    main, .s-panelom main { border-radius: 0; box-shadow: none; }
  }
</style>
