<script lang="ts">
  import LogoStanice from './LogoStanice.svelte'
  import type { StanicaTv } from './tv'
  /** Obrázok stanice: jej logo na jej farbe. Vyplní miesto, do ktorého sa vloží. */
  let { s, v = 104 }: { s: StanicaTv; /** veľkosť loga */ v?: number } = $props()
</script>

<div class="plocha" style:--farba={s.farba} style:--r={`${v * 0.24}px`}><LogoStanice {s} {v} podklad={false} p={v * 0.365} r={v * 0.24} /></div>

<style>
  .plocha { position: absolute; inset: 0; display: grid; place-items: center; border-radius: inherit; background: radial-gradient(circle at 50% 40%, color-mix(in oklab, var(--farba), white 22%), color-mix(in oklab, var(--farba), black 45%)); } .plocha > :global(.logo) { box-shadow: 0 10px 34px rgb(0 0 0 / 0.35); border-radius: var(--r); }
</style>
