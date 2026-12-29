<script lang="ts">
  import type { Snippet } from 'svelte'
  import Ikona, { type MenoIkony } from './Ikona.svelte'
  import Kresba from './Kresba.svelte'
  /** Prázdny zoznam alebo porucha: čo sa stalo, čo s tým, a tlačidlá. Bez kresby je tam ikona. */
  let { ikona, kresba, nadpis, text = '', caka = false, children }: { ikona: MenoIkony; kresba?: string; nadpis: string; text?: string; /** ešte sa načítava */ caka?: boolean; children?: Snippet } = $props()
</script>

<div class="nic">{#if kresba}<Kresba meno={kresba} v={170} />{:else}<span class="kruh"><Ikona meno={ikona} v={30} /></span>{/if}<h2 class:caka>{nadpis}</h2>{#if text}<p>{text}</p>{/if}{#if children}<div class="tl-rad">{@render children()}</div>{/if}</div>

<style>
  .nic { display: grid; justify-items: center; gap: 8px; padding: 40px 20px; text-align: center; } p { max-width: 46ch; color: var(--text-2); }
  .kruh { display: grid; place-items: center; width: 68px; height: 68px; margin-bottom: 8px; border-radius: 50%; background: var(--akcent-jemny); color: var(--akcent-text); }
  .tl-rad { display: flex; flex-wrap: wrap; justify-content: center; gap: 8px; margin-top: 14px; }
  .caka { animation: dych 1.4s ease-in-out infinite alternate; } @keyframes dych { to { opacity: 0.45; } }
</style>
