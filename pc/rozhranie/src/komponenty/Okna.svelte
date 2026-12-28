<script lang="ts">
  import Ikona from './Ikona.svelte'
  /** Tlačidlá okna. Krížik je vždy vidieť vpravo hore, aj nad obrazom. V programe ich obslúži okno Windows. */
</script>

<span class="okna" aria-hidden="true"><i class="min"></i><i class="max"></i><i class="zav"><Ikona meno="x" v={16} /></i></span>

<style>
  .okna { display: flex; flex: none; align-self: stretch; color: var(--text-2); } i { display: grid; place-items: center; width: 44px; height: 100%; min-height: 40px; } i:hover { background: var(--plocha-2); } .zav { color: var(--text); } .zav:hover { background: #c42b1c; color: #fff; }
  .min::before { content: ''; width: 11px; height: 1.5px; background: currentColor; } .max::before { content: ''; width: 10px; height: 10px; border: 1.5px solid currentColor; border-radius: 2px; }
  @media (max-width: 760px) { .okna { display: none; } }
</style>
