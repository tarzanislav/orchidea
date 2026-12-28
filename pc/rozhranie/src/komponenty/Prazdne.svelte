<script lang="ts">
  import type { Snippet } from 'svelte'
  import { app } from '../lib/stav.svelte'
  import Ikona, { type MenoIkony } from './Ikona.svelte'
  /** Prázdny zoznam alebo porucha: čo sa stalo, čo s tým, a tlačidlá. Miesto 160 × 160 je pre kresbu; kým nie je, drží ho ikona. */
  let { ikona, nadpis, text, children }: { ikona: MenoIkony; nadpis: string; text: string; children?: Snippet } = $props()
</script>

<div class="nic">{#if app.ano.kresby}<span class="kresba"><Ikona meno={ikona} v={62} /></span>{/if}<h2>{nadpis}</h2><p>{text}</p>{#if children}<div class="tl-rad">{@render children()}</div>{/if}</div>

<style>
  .nic { display: grid; justify-items: center; gap: 8px; padding: 40px 20px; text-align: center; } p { max-width: 46ch; color: var(--text-2); }
  .kresba { display: grid; place-items: center; width: 160px; height: 160px; margin-bottom: 6px; border-radius: 50%; background: radial-gradient(circle at 50% 38%, var(--akcent-jemny), color-mix(in oklab, var(--akcent-jemny), transparent 70%) 68%, transparent 71%); color: var(--akcent-text); }
  .tl-rad { display: flex; flex-wrap: wrap; justify-content: center; gap: 8px; margin-top: 14px; }
</style>
