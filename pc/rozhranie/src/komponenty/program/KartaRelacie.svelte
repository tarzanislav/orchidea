<script lang="ts">
  import type { Snippet } from 'svelte'
  import Ikona from '../Ikona.svelte'
  import LogoStanice from './LogoStanice.svelte'
  import type { RelaciaTv } from './tv'
  /** Podrobnosti relácie vedľa miesta, kde sa na ňu kliklo. */
  let { r, pri, riadok, udaj, znaky, akcie, zavri }: { r: RelaciaTv; pri: DOMRect; riadok: string; udaj: string; znaky?: Snippet; akcie: Snippet; zavri: () => void } = $props()
  /** Karta relácie sa otvorí vedľa nej: vpravo, a keď tam nie je miesto, vľavo. Vždy je celá v okne. */
  function umiestni(n: HTMLElement, pri: DOMRect) {
    const daj = (p: DOMRect) => {
      const o = (n.closest('.ramec') ?? document.documentElement).getBoundingClientRect(), v = n.getBoundingClientRect()
      const vpravo = p.right + 8 + v.width < o.right - 8
      n.style.left = `${Math.max(8, vpravo ? p.right + 8 - o.left : p.left - v.width - 8 - o.left)}px`
      n.style.top = `${Math.max(8, Math.min(p.top - o.top, o.height - v.height - 12))}px`
    }
    daj(pri)
    return { update: (p: DOMRect) => daj(p) }
  }
</script>

<div class="karta" role="dialog" aria-label={r.nazov} use:umiestni={pri}>
  <div class="nad"><LogoStanice s={r.s} v={46} p={16} r={11} /><div><h2>{r.nazov}</h2><p class="cisla">{riadok}</p></div><button class="tl tiche ikona" onclick={zavri} aria-label="Zavrieť" title="Zavrieť"><Ikona meno="x" v={18} /></button></div>
  <p class="popis posuv">{r.popis}</p><p class="tlmene male">{udaj}</p>{@render znaky?.()}
  <div class="tl-rad">{@render akcie()}</div>
</div>

<style>
  .karta { position: fixed; z-index: 25; width: 392px; max-width: calc(100% - 16px); padding: 16px; border-radius: 18px; background: var(--plocha); box-shadow: var(--tien), 0 0 0 1px var(--ciara-2); animation: dnu 0.14s var(--plynule); } @keyframes dnu { from { opacity: 0; transform: scale(0.98); } }
  .nad { display: flex; align-items: flex-start; gap: 13px; margin-bottom: 10px; } .nad > div { flex: 1; } .nad p { color: var(--text-2); font-size: 14px; } .karta > .male { margin-top: 6px; }
  .popis { max-height: 190px; user-select: text; } .tl-rad { display: flex; gap: 8px; flex-wrap: wrap; margin-top: 14px; }
</style>
