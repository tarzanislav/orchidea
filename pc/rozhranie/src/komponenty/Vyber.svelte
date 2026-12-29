<script module lang="ts">
  export interface Moznost { id: string; text: string; pod?: string }
</script>

<script lang="ts">
  import Ikona, { type MenoIkony } from './Ikona.svelte'
  /** Rozbaľovací výber: jeden (hneď sa zavrie) alebo viac hodnôt (`viac`). Rovnaký pre zoradenie, filtre aj stopy. */
  let { nazov, moznosti, vybrane, zmen, viac = false, popis = true, vpravo = false, ikona }: { nazov: string; moznosti: (string | Moznost)[]; vybrane: string[]; zmen: (v: string[]) => void; viac?: boolean; popis?: boolean; vpravo?: boolean; /** namiesto textu len ikona, názov je v bubline */ ikona?: MenoIkony } = $props()
  let otvorene = $state(false)
  let koren: HTMLElement | undefined = $state()
  const m = $derived(moznosti.map((x) => (typeof x === 'string' ? { id: x, text: x } : x) as Moznost))
  const zhrnutie = $derived(m.filter((x) => vybrane.includes(x.id)).map((x) => x.text).join(', '))
  function klik(id: string) {
    if (viac) zmen(vybrane.includes(id) ? vybrane.filter((x) => x !== id) : [...vybrane, id])
    else { zmen([id]); otvorene = false }
  }
  function klaves(e: KeyboardEvent) {
    if (!otvorene) return
    const b = [...koren!.querySelectorAll<HTMLElement>('.ponuka button')], i = b.indexOf(document.activeElement as HTMLElement)
    if (e.key === 'Escape') { otvorene = false; koren!.querySelector('button')!.focus() }
    else if (e.key === 'ArrowDown') b[Math.min(b.length - 1, i + 1)]?.focus()
    else if (e.key === 'ArrowUp') b[Math.max(0, i - 1)]?.focus()
    else return
    e.preventDefault()
    e.stopPropagation()
  }
</script>

<svelte:window onpointerdown={(e) => { if (otvorene && !koren?.contains(e.target as Node)) otvorene = false }} />

<!-- svelte-ignore a11y_no_static_element_interactions – klávesy len dopĺňajú tlačidlá vo vnútri -->
<div class="vyber" bind:this={koren} onkeydown={klaves}>
  {#if ikona}<button type="button" class="tl tiche ikona" aria-label={nazov} title={nazov} aria-expanded={otvorene} aria-haspopup="true" onclick={() => (otvorene = !otvorene)}><Ikona meno={ikona} v={18} /></button>
  {:else}<button type="button" class="tl" class:plny={viac && vybrane.length} aria-expanded={otvorene} aria-haspopup="true" onclick={() => (otvorene = !otvorene)}>
    {#if popis}<span class="menovka">{nazov}{zhrnutie ? ':' : ''}</span>{/if}{#if zhrnutie}<span class="jeden">{zhrnutie}</span>{:else if !popis}{nazov}{/if}<Ikona meno="dole" v={15} />
  </button>{/if}
  {#if otvorene}
    <div class="ponuka posuv" class:vpravo role="group" aria-label={nazov}>
      {#each m as x (x.id)}
        <button type="button" aria-pressed={vybrane.includes(x.id)} onclick={() => klik(x.id)}><i class:viac><Ikona meno="fajka" v={16} /></i><span>{x.text}{#if x.pod}<small>{x.pod}</small>{/if}</span></button>
      {/each}
      {#if viac && vybrane.length}<button type="button" class="zrus" onclick={() => zmen([])}><i></i><span>Zrušiť výber</span></button>{/if}
    </div>
  {/if}
</div>

<style>
  .vyber { position: relative; flex: none; max-width: 100%; }
  .tl:not(.ikona) { max-width: 340px; padding-right: 12px; } .menovka { font-weight: 550; color: var(--text-2); }
  .plny { background: var(--akcent-jemny); color: var(--akcent-text); } .plny .menovka { color: inherit; }
  .ponuka { position: absolute; top: calc(100% + 6px); left: 0; z-index: 20; min-width: max(100%, 230px); width: max-content; max-width: 350px; max-height: 380px; padding: 6px; border-radius: 14px; background: var(--plocha); box-shadow: var(--tien), 0 0 0 1px var(--ciara); animation: dnu 0.14s var(--plynule); }
  .vpravo { left: auto; right: 0; }
  @keyframes dnu { from { opacity: 0; transform: translateY(-4px); } }
  .ponuka button { display: grid; grid-template-columns: 22px minmax(0, 1fr); align-items: center; gap: 10px; width: 100%; min-height: 38px; padding: 6px 14px 6px 10px; border-radius: 9px; font-weight: 600; font-size: 14.5px; }
  .ponuka button:hover, .ponuka button:focus-visible { background: var(--plocha-2); }
  i { display: grid; place-items: center; width: 20px; height: 20px; border-radius: 6px; color: transparent; } i.viac { box-shadow: inset 0 0 0 1.5px var(--ciara-2); }
  [aria-pressed='true'] i { color: var(--akcent-text); } [aria-pressed='true'] i.viac { background: var(--akcent); color: var(--na-akcente); box-shadow: none; }
  small { display: block; font-size: 13px; font-weight: 500; color: var(--text-2); } .zrus { color: var(--text-2); }
</style>
