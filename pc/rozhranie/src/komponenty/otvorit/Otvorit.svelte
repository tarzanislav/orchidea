<script lang="ts">
  import Ikona from '../Ikona.svelte'
  import { CESTY, type OtvoritAkcie } from './otvorit'
  /** Tlačidlo Otvoriť s ponukou Súbor, Priečinok, Adresa. */
  let { akcie, ikona = false, velke = false, vlavo = false, otvorene = $bindable(false) }: { akcie: OtvoritAkcie; /** len ikona, do horného pásu a prehrávača */ ikona?: boolean; velke?: boolean; /** ponuka sa zarovná k ľavému okraju tlačidla */ vlavo?: boolean; otvorene?: boolean } = $props()
  let koren: HTMLElement | undefined = $state()
  function klaves(e: KeyboardEvent) {
    if (!otvorene) return
    const b = [...koren!.querySelectorAll<HTMLElement>('.ponuka button')], i = b.indexOf(document.activeElement as HTMLElement), o = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0
    if (e.key === 'Escape') { otvorene = false; koren!.querySelector('button')!.focus() }
    else if (o) b[(i + o + b.length) % b.length]?.focus()
    else return
    e.preventDefault()
    e.stopPropagation()
  }
</script>

<svelte:window onkeydowncapture={klaves} onpointerdown={(e) => { if (otvorene && !koren?.contains(e.target as Node)) otvorene = false }} />

<div class="koren" bind:this={koren}>
  <button class={['tl', { tiche: ikona, ikona, velke }]} aria-haspopup="menu" aria-expanded={otvorene} onclick={() => (otvorene = !otvorene)} aria-label={ikona ? 'Otvoriť video' : undefined} title="Otvoriť video zo súboru, priečinka alebo adresy"><Ikona meno="priecinok" v={ikona ? 20 : 18} />{#if !ikona}Otvoriť{/if}</button>
  {#if otvorene}
    <div class="ponuka" class:vlavo role="menu" aria-label="Otvoriť">
      {#each CESTY as c (c.id)}<button role="menuitem" onclick={() => { otvorene = false; akcie[c.id]() }}><Ikona meno={c.ikona} v={20} /><span><b>{c.text}</b><small>{c.pod}</small></span>{#if c.klaves}<kbd>{c.klaves}</kbd>{/if}</button>{/each}
      <p>Všetko sa dá do okna aj pretiahnuť.</p>
    </div>
  {/if}
</div>

<style>
  .koren { position: relative; flex: none; }
  .ponuka { position: absolute; right: 0; top: calc(100% + 8px); z-index: 45; width: 330px; padding: 6px; border-radius: 14px; background: var(--plocha); color: var(--text); box-shadow: var(--tien), 0 0 0 1px var(--ciara); animation: dnu 0.14s var(--plynule); } .vlavo { right: auto; left: 0; } @keyframes dnu { from { opacity: 0; transform: translateY(-5px); } }
  .ponuka button { display: flex; align-items: center; gap: 13px; width: 100%; padding: 9px 12px; border-radius: 10px; } .ponuka button:hover, .ponuka button:focus-visible { background: var(--plocha-2); } .ponuka button > span { flex: 1; } b, small { display: block; } b { font-weight: 680; } small { font-size: 13.5px; color: var(--text-2); }
  kbd { padding: 2px 8px; border-radius: 6px; background: var(--plocha-2); font: 600 13px var(--pismo); color: var(--text-2); white-space: nowrap; } button:hover kbd { background: var(--plocha); }
  p { margin: 6px 6px 4px; padding: 10px 6px 4px; border-top: 1px solid var(--ciara); font-size: 13.5px; color: var(--text-2); }
  @media (max-width: 640px) { .ponuka { position: fixed; inset: auto 12px 72px; width: auto; } }
</style>
