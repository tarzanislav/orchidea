<script lang="ts">
  import Ikona from '../Ikona.svelte'
  /** Interpret vo výsledkoch hľadania. */
  let { nazov, pod, otvor }: { nazov: string; pod: string; otvor: () => void } = $props()
</script>

<button onclick={otvor}><Ikona meno="osoba" v={22} /><span><b class="jeden">{nazov}</b><small>{pod}</small></span></button>

<style>
  button { display: flex; align-items: center; gap: 14px; width: 100%; padding: 12px 16px; border-radius: 14px; background: var(--plocha); } button:hover { background: var(--plocha-2); } span { min-width: 0; } b, small { display: block; } b { font-weight: 680; } small { font-size: 13.5px; color: var(--text-2); }
</style>
