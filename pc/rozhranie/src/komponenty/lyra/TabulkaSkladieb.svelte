<script module lang="ts">
  export type StlpecSkladieb = 'nazov' | 'autor' | 'album' | 'cas'
  export interface RiadokSkladby { id: string; cislo: number | null; nazov: string; autor: string; album: string; cas: string; /** je v prehrávači */ hra: boolean; oblubena: boolean; /** nadpis pred riadkom, napríklad Disk 2 */ nadpis?: string }
</script>

<script lang="ts">
  import { untrack, type Snippet } from 'svelte'
  import Ikona from '../Ikona.svelte'
  import { vidneRiadky } from './riadky.svelte'
  /** Tabuľka skladieb na bielej ploche, unesie aj desaťtisíce riadkov. Klik na riadok prehrá skladbu a ostatné zaradí za ňu v poradí, v akom ich vidno. */
  let { pocet, riadok, bezi, album = true, autor = true, podla = null, zorad, hraj, oblub, ponuka, obal, vidno }: {
    pocet: number; /** `undefined` = ešte sa načítava */ riadok: (i: number) => RiadokSkladby | undefined; bezi: boolean; album?: boolean; autor?: boolean
    /** podľa čoho je zoradená; `o` je smer */ podla?: { s: StlpecSkladieb; o: 1 | -1 } | null; /** bez neho sa zoradiť nedá */ zorad?: (s: StlpecSkladieb) => void
    hraj: (i: number) => void; oblub: (i: number) => void; ponuka: (e: MouseEvent, i: number) => void; /** obal pri názve */ obal?: Snippet<[number]>; /** ktoré riadky sú na obrazovke */ vidno?: (od: number, po: number) => void
  } = $props()
  const r = vidneRiadky(46, () => pocet)
  $effect(() => { const [a, b] = r.vidno; if (b > a) untrack(() => vidno?.(a, b)) })
</script>

{#snippet hlavicka(s: StlpecSkladieb, t: string)}{#if zorad}<button class:je={podla?.s === s} onclick={() => zorad(s)} title={`Zoradiť: ${t}`} aria-label={`Zoradiť podľa stĺpca ${t}`}>{t}{#if podla?.s === s}<i class:hore={podla.o === 1}><Ikona meno="dole" v={14} /></i>{/if}</button>{:else}<span>{t}</span>{/if}{/snippet}

<div class="tab" class:bezAlbumu={!album} class:bezAutora={!autor}>
  <div class="r zah"><span class="n">#</span>{@render hlavicka('nazov', 'Názov')}{#if autor}{@render hlavicka('autor', 'Interpret')}{/if}{#if album}{@render hlavicka('album', 'Album')}{/if}<span></span><span class="cas">{@render hlavicka('cas', 'Dĺžka')}</span><span></span></div>
  <div class="riadky" use:r.pripoj style:padding-top={r.pred ? `${r.pred}px` : null} style:padding-bottom={r.za ? `${r.za}px` : null}>
  {#each Array.from({ length: Math.max(0, r.po - r.od) }, (_, k) => r.od + k) as i (i)}
    {@const x = riadok(i)}
    {#if x}
    {#if x.nadpis}<p class="disk">{x.nadpis}</p>{/if}
    <!-- svelte-ignore a11y_no_static_element_interactions – pravé tlačidlo len opakuje tri bodky -->
    <div class="r" class:hra={x.hra} oncontextmenu={(e) => ponuka(e, i)}>
      <button class="riadok" onclick={() => hraj(i)} aria-label={`${x.hra && bezi ? 'Pozastaviť' : 'Prehrať'} ${x.nazov}, ${x.autor}`}></button>
      <span class="n cisla"><em>{#if x.hra}<Ikona meno={bezi ? 'zvuk' : 'pauza'} v={17} />{:else}{album ? i + 1 : (x.cislo ?? i + 1)}{/if}</em><Ikona meno={x.hra && bezi ? 'pauza' : 'hrat'} v={17} /></span>
      <span class="naz">{#if album && obal}<span class="obal">{@render obal(i)}</span>{/if}<b class="jeden">{x.nazov}</b></span>
      {#if autor}<span class="jeden v">{x.autor}</span>{/if}{#if album}<span class="jeden v">{x.album}</span>{/if}
      <button class="mal hv" class:je={x.oblubena} aria-pressed={x.oblubena} onclick={() => oblub(i)} aria-label={`Obľúbené: ${x.nazov}`} title={x.oblubena ? 'Odobrať z obľúbených' : 'Pridať k obľúbeným'}><Ikona meno={x.oblubena ? 'plna' : 'hviezda'} v={18} /></button>
      <span class="cas cisla">{x.cas}</span>
      <button class="mal" data-ponuka onclick={(e) => ponuka(e, i)} aria-haspopup="menu" aria-label={`Možnosti: ${x.nazov}`} title="Možnosti"><Ikona meno="viac" v={18} /></button>
    </div>
    {:else}<div class="r"><span class="n cisla"><em>{i + 1}</em></span></div>{/if}
  {/each}
  </div>
</div>

<style>
  .riadky { overflow-anchor: none; }
  .tab { --s: 44px minmax(0, 1.5fr) minmax(0, 1fr) minmax(0, 1fr) 36px 58px 38px; padding: 6px 8px 10px; border-radius: 16px; background: var(--plocha); } .bezAlbumu { --s: 44px minmax(0, 1.5fr) minmax(0, 1fr) 36px 58px 38px; } .bezAlbumu.bezAutora { --s: 44px minmax(0, 1fr) 36px 58px 38px; } .bezAutora:not(.bezAlbumu) { --s: 44px minmax(0, 1.4fr) minmax(0, 1fr) 36px 58px 38px; }
 .obal > :global(img) { display: block; width: 100%; height: 100%; object-fit: cover; } .disk { padding: 16px 10px 6px 50px; font: 700 15px var(--pismo-titul); color: var(--text-2); }
  .r { position: relative; display: grid; grid-template-columns: var(--s); align-items: center; gap: 0 12px; min-height: 46px; padding: 0 6px 0 0; border-radius: 10px; } .r:not(.zah):hover { background: var(--plocha-2); } .r + .r:not(:hover)::before, .riadky > .r:first-child:not(:hover)::before { content: ''; position: absolute; inset: 0 8px auto 44px; height: 1px; background: var(--ciara); }
  .zah { min-height: 40px; font-size: 13.5px; font-weight: 600; color: var(--text-2); } .zah button { display: flex; align-items: center; gap: 5px; height: 32px; margin-left: -8px; padding: 0 8px; border-radius: 8px; } .zah button:hover { background: var(--plocha-2); color: var(--text); } .zah .je { color: var(--akcent-text); } .zah i { display: grid; } .hore { transform: rotate(180deg); }
  .riadok { position: absolute; inset: 0; border-radius: 10px; } .r > :not(.riadok, .mal) { position: relative; pointer-events: none; } .zah > :global(*) { pointer-events: auto !important; } .mal { position: relative; }
  .n { display: grid; justify-items: end; padding-right: 6px; color: var(--text-3); font-size: 14px; } .n em { font-style: normal; } .n > :global(svg) { display: none; } .r:not(.zah):hover .n em { display: none; } .r:hover .n > :global(svg) { display: block; color: var(--text); }
  .naz { display: flex; align-items: center; gap: 12px; } .obal { position: relative; flex: none; width: 34px; height: 34px; border-radius: 7px; overflow: hidden; } b { font-weight: 650; } .v { font-size: 14.5px; color: var(--text-2); }
  .hra b, .hra .n { color: var(--akcent-text); } .cas { text-align: right; justify-self: end; color: var(--text-2); font-size: 14px; }
  .mal { display: grid; place-items: center; width: 34px; height: 34px; border-radius: 9px; color: var(--text-3); opacity: 0; } .r:hover .mal, .mal:focus-visible, .hv.je { opacity: 1; } .mal:hover { background: var(--plocha); color: var(--text); } .hv.je { color: var(--zlata-text); }
  @media (max-width: 860px) { .tab, .bezAlbumu, .bezAlbumu.bezAutora { --s: 38px minmax(0, 1fr) 58px 38px; } .v, .hv, .zah > :global(:nth-child(3)), .zah > :global(:nth-child(4)) { display: none; } }
</style>
