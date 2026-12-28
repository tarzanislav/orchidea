<script lang="ts">
  import { ponuka } from '../lib/ponuka.svelte'
  import Ikona from './Ikona.svelte'
  /** Ponuka úkonov (pravé tlačidlo, tri bodky) a otázka pred nevratným úkonom. */
  let vratit: HTMLElement | null = null
  function umiestni(n: HTMLElement, p: { x: number; y: number }) {
    vratit = document.activeElement as HTMLElement
    const daj = (q: { x: number; y: number }) => {
      const o = (n.closest('.ramec') ?? document.documentElement).getBoundingClientRect(), v = n.getBoundingClientRect()
      n.style.left = `${Math.max(8, Math.min(q.x - o.left, o.width - v.width - 8))}px`
      n.style.top = `${Math.max(8, Math.min(q.y - o.top, o.height - v.height - 8))}px`
    }
    daj(p)
    n.querySelector('button')!.focus({ preventScroll: true })
    return { update: daj }
  }
  function zameraj(n: HTMLElement) { n.querySelector<HTMLElement>('.nechat')!.focus() }
  function zavri() { ponuka.otvorena = null; ponuka.otazka = null; vratit?.focus({ preventScroll: true }) }
  function urob(co: () => void) { const p = ponuka.otvorena; co(); if (ponuka.otvorena === p) ponuka.otvorena = null }
  function klaves(e: KeyboardEvent) {
    if (!ponuka.otvorena && !ponuka.otazka) return
    const b = [...document.querySelectorAll<HTMLElement>(ponuka.otazka ? '.otazka button' : '.pz button')], i = b.indexOf(document.activeElement as HTMLElement), o = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : e.key === 'Tab' ? (e.shiftKey ? -1 : 1) : 0
    if (e.key === 'Escape') zavri()
    else if (o) b[(i + o + b.length) % b.length]?.focus()
    else return
    e.preventDefault()
    e.stopPropagation()
  }
</script>

<svelte:window onkeydowncapture={klaves} onresize={() => (ponuka.otvorena = null)} onpointerdown={(e) => { if (ponuka.otvorena && !(e.target as HTMLElement).closest('.pz, [data-ponuka]')) ponuka.otvorena = null }} />

{#if ponuka.otvorena}
  {@const { nazov, ukony, x, y } = ponuka.otvorena}
  <div class="pz posuv" role="menu" aria-label={nazov} use:umiestni={{ x, y }}>
    {#each ukony as u, i (i)}<button role="menuitem" class:zle={u.zle} onclick={() => urob(u.urob)}><Ikona meno={u.ikona} v={18} /><span>{u.text}{#if u.pod}<small>{u.pod}</small>{/if}</span></button>{/each}
  </div>
{/if}
{#if ponuka.otazka}
  {@const o = ponuka.otazka}
  <div class="zastri" role="presentation" onpointerdown={(e) => { if (e.target === e.currentTarget) zavri() }}>
    <div class="otazka" role="alertdialog" aria-modal="true" aria-label={o.nadpis} aria-describedby="otazka-text" use:zameraj>
      <h2>{o.nadpis}</h2><p id="otazka-text">{o.text}</p>
      <div class="tl-rad"><button class="tl velke nechat" onclick={zavri}>Nechať</button><button class="tl hlavne velke" onclick={() => { o.urob(); ponuka.otazka = null }}>{o.ano}</button></div>
    </div>
  </div>
{/if}

<style>
  .pz { position: fixed; z-index: 45; width: 268px; max-height: 420px; padding: 6px; border-radius: 14px; background: var(--plocha); box-shadow: var(--tien), 0 0 0 1px var(--ciara); }
  .pz button { display: flex; align-items: center; gap: 12px; width: 100%; padding: 8px 12px; border-radius: 10px; font-weight: 650; } .pz button:hover, .pz button:focus-visible { background: var(--plocha-2); } small { display: block; font-size: 13px; font-weight: 500; color: var(--text-2); } .zle { color: var(--zle); }
  .zastri { position: fixed; inset: 0; z-index: 50; display: grid; place-items: center; padding: 20px; background: rgb(6 12 28 / 0.42); }
  .otazka { width: 460px; max-width: 100%; padding: 26px 28px 24px; border-radius: 20px; background: var(--plocha); box-shadow: var(--tien); } h2 { font-size: 21px; text-wrap: balance; } p { margin-top: 10px; color: var(--text-2); } .tl-rad { display: flex; justify-content: flex-end; flex-wrap: wrap; gap: 10px; margin-top: 22px; }
</style>
