<script lang="ts">
  import type { Snippet } from 'svelte'
  import Ikona, { type MenoIkony } from './Ikona.svelte'
  /** Prázdny zoznam alebo porucha: čo sa stalo, čo s tým, a tlačidlá. */
  let { ikona, nadpis, text, children }: { ikona: MenoIkony; nadpis: string; text: string; children?: Snippet } = $props()
</script>

<div class="nic"><span class="kruh"><Ikona meno={ikona} v={30} /></span><h2>{nadpis}</h2><p>{text}</p>{#if children}<div class="tl-rad">{@render children()}</div>{/if}</div>

<style>
  .nic { display: grid; justify-items: center; gap: 8px; padding: 64px 20px; text-align: center; } p { max-width: 46ch; color: var(--text-2); }
  .kruh { display: grid; place-items: center; width: 68px; height: 68px; margin-bottom: 8px; border-radius: 50%; background: var(--akcent-jemny); color: var(--akcent-text); }
  .tl-rad { display: flex; flex-wrap: wrap; justify-content: center; gap: 8px; margin-top: 14px; }
</style>
