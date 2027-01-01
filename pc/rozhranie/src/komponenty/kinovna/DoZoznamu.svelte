<script lang="ts">
  import Ikona from '../Ikona.svelte'
  /** Tlačidlo Pridať do zoznamu s ponukou vlastných zoznamov. */
  let { zoznamy, prepni, otvor, stav = '', novy }: {
    zoznamy: { id: string; nazov: string; je: boolean }[]; prepni: (id: string) => void; /** ponuka sa otvorila */ otvor?: () => void; /** kým zoznamy neprídu alebo keď neprišli */ stav?: string; /** nemá ešte žiadny: kde ho vytvorí */ novy?: () => void
  } = $props()
  let otvorene = $state(false), koren: HTMLElement | undefined = $state()
  function klik() { otvorene = !otvorene; if (otvorene) otvor?.() }
</script>

<svelte:window onpointerdown={(e) => { if (otvorene && !koren?.contains(e.target as Node)) otvorene = false }} onkeydowncapture={(e) => { if (otvorene && e.key === 'Escape') { otvorene = false; e.preventDefault() } }} />

<span class="zoz" bind:this={koren}><button class="tl ikona velke" aria-expanded={otvorene} onclick={klik} aria-label="Pridať do zoznamu" title="Pridať do zoznamu"><Ikona meno="doZoznamu" /></button>
  {#if otvorene}<span class="mz" role="group" aria-label="Pridať do zoznamu">{#each zoznamy as z (z.id)}<button aria-pressed={z.je} onclick={() => prepni(z.id)}><i><Ikona meno="fajka" v={15} /></i>{z.nazov}</button>{:else}{#if stav}<em>{stav}</em>{:else}<em>Zatiaľ nemáš žiadny zoznam.</em>{#if novy}<button onclick={novy}><Ikona meno="plus" v={16} />Nový zoznam</button>{/if}{/if}{/each}</span>{/if}</span>

<style>
  .zoz { position: relative; } .mz { position: absolute; top: calc(100% + 6px); left: 0; z-index: 20; display: grid; min-width: 220px; max-height: 320px; overflow: auto; padding: 6px; border-radius: 14px; background: var(--plocha); box-shadow: var(--tien), 0 0 0 1px var(--ciara); } .mz button { display: flex; align-items: center; gap: 10px; min-height: 38px; padding: 0 14px 0 10px; border-radius: 9px; font-weight: 600; white-space: nowrap; } .mz button:hover { background: var(--plocha-2); } .mz i { display: grid; place-items: center; width: 20px; height: 20px; border-radius: 6px; color: transparent; box-shadow: inset 0 0 0 1.5px var(--ciara-2); } .mz [aria-pressed='true'] i { background: var(--akcent); color: var(--na-akcente); box-shadow: none; }
  em { padding: 9px 12px; font-style: normal; color: var(--text-2); }
</style>
