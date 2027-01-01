<script lang="ts">
  import type { Snippet } from 'svelte'
  import Ikona from '../Ikona.svelte'
  /** Rad skladieb nad lištou dole. */
  let { zavri, children }: { zavri: () => void; children: Snippet } = $props()
</script>

<aside class="fronta" aria-label="Rad skladieb"><div class="zahl"><h2>Rad skladieb</h2><button class="tl tiche ikona" onclick={zavri} aria-label="Zavrieť" title="Zavrieť"><Ikona meno="x" v={18} /></button></div>{@render children()}</aside>

<style>
  .fronta { position: fixed; right: 14px; bottom: 94px; z-index: 30; display: flex; flex-direction: column; width: 380px; max-width: calc(100% - 28px); max-height: min(620px, calc(100% - 200px)); padding: 12px 16px 14px; border-radius: 20px; background: var(--plocha); box-shadow: var(--tien), 0 0 0 1px var(--ciara-2); animation: hore 0.16s var(--plynule); } @keyframes hore { from { opacity: 0; transform: translateY(10px); } } .zahl { display: flex; align-items: center; justify-content: space-between; margin-bottom: 8px; }
</style>
