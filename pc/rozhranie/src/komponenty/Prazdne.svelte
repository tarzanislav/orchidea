<script lang="ts">
  import type { Snippet } from 'svelte'
  import Kresba from './Kresba.svelte'
  import { app } from '../lib/stav.svelte'
  import Ikona, { type MenoIkony } from './Ikona.svelte'
  /** Prázdny zoznam alebo porucha: čo sa stalo, čo s tým, a tlačidlá. Pri vypnutých kresbách ostane ikona. */
  let { ikona, kresba = 'nic-sa-nenaslo', nadpis, text, children }: { ikona: MenoIkony; kresba?: string; nadpis: string; text: string; children?: Snippet } = $props()
</script>

<div class="nic">{#if app.ano.kresby}<Kresba meno={kresba} v={170} />{:else}<span class="kruh"><Ikona meno={ikona} v={30} /></span>{/if}<h2>{nadpis}</h2><p>{text}</p>{#if children}<div class="tl-rad">{@render children()}</div>{/if}</div>

<style>
  .nic { display: grid; justify-items: center; gap: 8px; padding: 40px 20px; text-align: center; } p { max-width: 46ch; color: var(--text-2); }
  .kruh { display: grid; place-items: center; width: 68px; height: 68px; margin-bottom: 8px; border-radius: 50%; background: var(--akcent-jemny); color: var(--akcent-text); }
  .tl-rad { display: flex; flex-wrap: wrap; justify-content: center; gap: 8px; margin-top: 14px; }
</style>
