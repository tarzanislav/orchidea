<script lang="ts">
  import { app, hrajSkladby, prepniOblubenu } from '../lib/stav.svelte'
  import type { Ukon } from '../lib/ponuka.svelte'
  import { hraPrave, ponukaSkladby } from '../lib/lyra'
  import { cisty } from '../lib/stav.svelte'
  import type { Skladba } from '../lib/udaje'
  import Ikona from './Ikona.svelte'
  import Obraz from './Obraz.svelte'
  /** Tabuľka skladieb na bielej ploche. Klik na riadok prehrá skladbu a ostatné zaradí za ňu v poradí, v akom ich vidno. */
  let { z, album = true, autor = true, zorad = false, navyse }: { z: Skladba[]; album?: boolean; autor?: boolean; zorad?: boolean; navyse?: (id: string) => Ukon[] } = $props()
  type Stlpec = 'nazov' | 'autor' | 'album' | 'cas'
  let podla = $state<{ s: Stlpec; o: 1 | -1 } | null>(null)
  const h = (x: Skladba, s: Stlpec) => (s === 'nazov' ? cisty(x.nazov) : s === 'autor' ? cisty(x.album.autor) : s === 'album' ? cisty(x.album.nazov) : x.s)
  const vidno = $derived.by(() => { if (!podla) return z; const { s, o } = podla; return [...z].sort((a, b) => { const x = h(a, s), y = h(b, s); return (x < y ? -1 : x > y ? 1 : a.i - b.i) * o }) })
  const klik = (s: Stlpec) => (podla = podla?.s === s ? (podla.o === 1 ? { s, o: -1 } : null) : { s, o: 1 })
</script>

{#snippet hlavicka(s: Stlpec, t: string)}{#if zorad}<button class:je={podla?.s === s} onclick={() => klik(s)} title={`Zoradiť: ${t}`} aria-label={`Zoradiť podľa stĺpca ${t}`}>{t}{#if podla?.s === s}<i class:hore={podla.o === 1}><Ikona meno="dole" v={14} /></i>{/if}</button>{:else}<span>{t}</span>{/if}{/snippet}

<div class="tab" class:bezAlbumu={!album} class:bezAutora={!autor}>
  <div class="r zah"><span class="n">#</span>{@render hlavicka('nazov', 'Názov')}{#if autor}{@render hlavicka('autor', 'Interpret')}{/if}{#if album}{@render hlavicka('album', 'Album')}{/if}<span></span><span class="cas">{@render hlavicka('cas', 'Dĺžka')}</span><span></span></div>
  {#each vidno as x, i (x.id)}
    {@const hra = hraPrave(x.id)}
    {@const obl = app.oblubeneSkladby.includes(x.id)}
    <!-- svelte-ignore a11y_no_static_element_interactions – pravé tlačidlo len opakuje tri bodky -->
    <div class="r" class:hra oncontextmenu={(e) => ponukaSkladby(e, x.id, navyse?.(x.id))}>
      <button class="riadok" onclick={() => (hra ? (app.hra_bezi = !app.hra_bezi) : hrajSkladby(vidno.map((y) => y.id), i))} aria-label={`${hra && app.hra_bezi ? 'Pozastaviť' : 'Prehrať'} ${x.nazov}, ${x.album.autor}`}></button>
      <span class="n cisla"><em>{#if hra}<Ikona meno={app.hra_bezi ? 'zvuk' : 'pauza'} v={17} />{:else}{album ? i + 1 : x.i + 1}{/if}</em><Ikona meno={hra && app.hra_bezi ? 'pauza' : 'hrat'} v={17} /></span>
      <span class="naz">{#if album && app.ano.plagaty}<span class="obal"><Obraz scena={x.album.scena} paleta={x.album.paleta} /></span>{/if}<b class="jeden">{x.nazov}</b></span>
      {#if autor}<span class="jeden v">{x.album.autor}</span>{/if}{#if album}<span class="jeden v">{x.album.nazov}</span>{/if}
      <button class="mal hv" class:je={obl} aria-pressed={obl} onclick={() => prepniOblubenu('oblubeneSkladby', x.id)} aria-label={`Obľúbené: ${x.nazov}`} title={obl ? 'Odobrať z obľúbených' : 'Pridať k obľúbeným'}><Ikona meno={obl ? 'plna' : 'hviezda'} v={18} /></button>
      <span class="cas cisla">{x.cas}</span>
      <button class="mal" data-ponuka onclick={(e) => ponukaSkladby(e, x.id, navyse?.(x.id))} aria-haspopup="menu" aria-label={`Možnosti: ${x.nazov}`} title="Možnosti"><Ikona meno="viac" v={18} /></button>
    </div>
  {/each}
</div>

<style>
  .tab { --s: 44px minmax(0, 1.5fr) minmax(0, 1fr) minmax(0, 1fr) 36px 58px 38px; padding: 6px 8px 10px; border-radius: 16px; background: var(--plocha); } .bezAlbumu { --s: 44px minmax(0, 1.5fr) minmax(0, 1fr) 36px 58px 38px; } .bezAlbumu.bezAutora { --s: 44px minmax(0, 1fr) 36px 58px 38px; } .bezAutora:not(.bezAlbumu) { --s: 44px minmax(0, 1.4fr) minmax(0, 1fr) 36px 58px 38px; }
  .r { position: relative; display: grid; grid-template-columns: var(--s); align-items: center; gap: 0 12px; min-height: 46px; padding: 0 6px 0 0; border-radius: 10px; } .r:not(.zah):hover { background: var(--plocha-2); } .r + .r:not(:hover)::before { content: ''; position: absolute; inset: 0 8px auto 44px; height: 1px; background: var(--ciara); }
  .zah { min-height: 40px; font-size: 13.5px; font-weight: 600; color: var(--text-2); } .zah button { display: flex; align-items: center; gap: 5px; height: 32px; margin-left: -8px; padding: 0 8px; border-radius: 8px; } .zah button:hover { background: var(--plocha-2); color: var(--text); } .zah .je { color: var(--akcent-text); } .zah i { display: grid; } .hore { transform: rotate(180deg); }
  .riadok { position: absolute; inset: 0; border-radius: 10px; } .r > :not(.riadok, .mal) { position: relative; pointer-events: none; } .zah > :global(*) { pointer-events: auto !important; } .mal { position: relative; }
  .n { display: grid; justify-items: end; padding-right: 6px; color: var(--text-3); font-size: 14px; } .n em { font-style: normal; } .n > :global(svg) { display: none; } .r:not(.zah):hover .n em { display: none; } .r:hover .n > :global(svg) { display: block; color: var(--text); }
  .naz { display: flex; align-items: center; gap: 12px; } .obal { position: relative; flex: none; width: 34px; height: 34px; border-radius: 7px; overflow: hidden; } b { font-weight: 650; } .v { font-size: 14.5px; color: var(--text-2); }
  .hra b, .hra .n { color: var(--akcent-text); } .cas { text-align: right; justify-self: end; color: var(--text-2); font-size: 14px; }
  .mal { display: grid; place-items: center; width: 34px; height: 34px; border-radius: 9px; color: var(--text-3); opacity: 0; } .r:hover .mal, .mal:focus-visible, .hv.je { opacity: 1; } .mal:hover { background: var(--plocha); color: var(--text); } .hv.je { color: var(--zlata-text); }
  @media (max-width: 860px) { .tab, .bezAlbumu, .bezAlbumu.bezAutora { --s: 38px minmax(0, 1fr) 58px 38px; } .v, .hv, .zah > :global(:nth-child(3)), .zah > :global(:nth-child(4)) { display: none; } }
</style>
