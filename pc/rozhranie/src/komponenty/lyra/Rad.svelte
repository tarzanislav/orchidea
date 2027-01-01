<script module lang="ts">
  export interface PolozkaRadu { k: number; nazov: string; autor: string; /** nedala sa prehrať, rad ju preskočil */ zla?: boolean }
</script>

<script lang="ts">
  import { untrack, type Snippet } from 'svelte'
  import { flip } from 'svelte/animate'
  import Ikona from '../Ikona.svelte'
  import { vidneRiadky } from './riadky.svelte'
  /** Rad skladieb: čo hrá a čo príde potom. Poradie sa mení ťahaním alebo šípkami; von ide až výsledok. */
  let { pocet, polozka, teraz, bezi, sucet, nahodne, opakovat, prepniNahodne, prepniOpakovat, hraj, presun, odober, ponuka, uloz, vyprazdni, obal, vidno, pohyb = true, prazdne }: {
    pocet: number; /** podľa poradia; `undefined` = ešte sa načítava */ polozka: (i: number) => PolozkaRadu | undefined; /** ktorá hrá */ teraz: number; bezi: boolean; /** „12 skladieb, ešte 48 min“ */ sucet: string
    nahodne: boolean; opakovat: '' | 'vsetko' | 'jednu'; prepniNahodne: () => void; prepniOpakovat: () => void
    hraj: (i: number) => void; presun: (k: number, na: number) => void; odober: (k: number, i: number) => void; ponuka: (e: MouseEvent, i: number) => void; uloz: () => void; vyprazdni: () => void
    obal: Snippet<[number]>; vidno?: (od: number, po: number) => void; pohyb?: boolean; prazdne: Snippet
  } = $props()
  const VYSKA = 54
  let zoznam: HTMLElement | undefined = $state()
  /** čo sa ťahá, odkiaľ a kam */
  let t = $state<{ k: number; od: number; na: number } | null>(null)
  const r = vidneRiadky(VYSKA, () => pocet, true)
  $effect(() => { const [a, b] = r.vidno; if (b > a) untrack(() => vidno?.(a, b)) })
  /** Ktorá položka je na tomto mieste, kým sa ťahá. */
  const naMieste = (i: number) => { if (!t) return i; if (i === t.na) return t.od; if (t.od < t.na && i >= t.od && i < t.na) return i + 1; if (t.od > t.na && i > t.na && i <= t.od) return i - 1; return i }
  /** kde je počas ťahania to, čo hrá */
  const hrajuca = $derived(!t ? teraz : t.od === teraz ? t.na : teraz + (t.od < teraz && t.na >= teraz ? -1 : t.od > teraz && t.na <= teraz ? 1 : 0))
  const medze = (n: number) => Math.max(0, Math.min(pocet - 1, n))
  function tahaj(e: PointerEvent) {
    if (!t || !zoznam) return
    const b = zoznam.getBoundingClientRect()
    if (e.clientY < b.top + 26) zoznam.scrollTop -= 10
    else if (e.clientY > b.bottom - 26) zoznam.scrollTop += 10
    const na = medze(Math.floor((e.clientY - b.top + zoznam.scrollTop) / VYSKA))
    if (na !== t.na) t = { ...t, na }
  }
  function pusti() { const x = t; t = null; if (x && x.na !== x.od) presun(x.k, x.na) }
  function klaves(e: KeyboardEvent, i: number, k: number) {
    const o = e.key === 'ArrowUp' ? -1 : e.key === 'ArrowDown' ? 1 : 0
    if (!o) return
    e.preventDefault()
    e.stopPropagation()
    if (medze(i + o) !== i) presun(k, i + o)
    requestAnimationFrame(() => document.getElementById(`fr-${k}`)?.focus())
  }
  /* Otvorí sa pri tom, čo hrá. */
  const naHrajucu = (n: HTMLElement) => { n.scrollTop = Math.max(0, (teraz - 1) * VYSKA); n.dispatchEvent(new Event('scroll')) }
  /* Kým po zmene poradia prichádzajú ďalšie časti radu, môže byť tá istá položka chvíľu na dvoch miestach; kľúč má vtedy len prvá. */
  const riadky = $derived.by(() => { const boli = new Set<number>(); return Array.from({ length: Math.max(0, r.po - r.od) }, (_, n) => { const i = r.od + n, z = naMieste(i), x = polozka(z), kluc = x && !boli.has(x.k) ? x.k : -1 - i; boli.add(kluc); return { i, z, x, kluc } }) })
</script>

<div class="ovl">
  <button class="tl" aria-pressed={nahodne} onclick={prepniNahodne}><Ikona meno="nahodne" v={18} />Náhodné poradie</button>
  <button class="tl" aria-pressed={!!opakovat} onclick={prepniOpakovat}><Ikona meno="opakovat" v={18} />{opakovat === 'jednu' ? 'Opakovať skladbu' : opakovat ? 'Opakovať všetko' : 'Opakovať'}</button>
</div>
{#if pocet}
  <p class="sucet cisla">{sucet}</p>
  <ol class="posuv" bind:this={zoznam} use:r.pripoj use:naHrajucu onpointermove={tahaj} onpointerup={pusti} onpointercancel={() => (t = null)}>
    {#if r.pred}<li class="miesto" aria-hidden="true" style:height={`${r.pred}px`}></li>{/if}
    {#each riadky as { i, z, x, kluc } (kluc)}
      <li class:hra={z === teraz} class:bola={i < hrajuca} class:zla={x?.zla} class:tahana={!!t && t.k === x?.k} animate:flip={{ duration: pohyb && t ? 150 : 0 }} style:height={`${VYSKA}px`} oncontextmenu={(e) => { if (x) ponuka(e, z) }}>
        {#if x}
        <button class="skl" onclick={() => hraj(z)} aria-label={`Prehrať ${x.nazov}`}><span class="obal">{@render obal(z)}{#if z === teraz}<i><Ikona meno={bezi ? 'zvuk' : 'pauza'} v={18} /></i>{/if}</span><span><b class="jeden">{x.nazov}</b><small class="jeden">{x.zla ? 'Nedala sa prehrať' : x.autor}</small></span></button>
        {#if z !== teraz}<button class="mal" onclick={() => odober(x.k, z)} aria-label={`Odobrať ${x.nazov}`} title="Odobrať z radu"><Ikona meno="x" v={16} /></button>{/if}
        <button class="mal chyt" id={`fr-${x.k}`} onpointerdown={(e) => { if (e.button) return; e.preventDefault(); t = { k: x.k, od: z, na: z }; e.currentTarget.setPointerCapture(e.pointerId) }} onkeydown={(e) => klaves(e, i, x.k)} aria-label={`${x.nazov}, ${i + 1}. v poradí. Šípkami hore a dole zmeníš poradie.`} title="Ťahaním alebo šípkami zmeníš poradie"><Ikona meno="uchop" v={18} /></button>
        {:else}<span class="skl caka"><span class="obal"></span></span>{/if}
      </li>
    {/each}
    {#if r.za}<li class="miesto" aria-hidden="true" style:height={`${r.za}px`}></li>{/if}
  </ol>
  <div class="pata"><button class="tl" onclick={uloz}><Ikona meno="doZoznamu" v={18} />Uložiť ako zoznam</button><button class="tl tiche" onclick={vyprazdni} disabled={pocet < 2}>Vyprázdniť</button></div>
{:else}{@render prazdne()}{/if}

<style>
  .ovl { display: flex; flex-wrap: wrap; gap: 8px; } .ovl .tl[aria-pressed='true'] { background: var(--akcent-jemny); color: var(--akcent-text); } .sucet { margin: 12px 4px 6px; font-size: 13.5px; color: var(--text-2); }
  ol { overflow-anchor: none; flex: 1; min-height: 0; margin: 0 -6px; padding: 0; list-style: none; } li { display: flex; align-items: center; gap: 2px; padding: 0 4px 0 6px; border-radius: 11px; } li:hover { background: var(--plocha-2); } .bola .skl { opacity: 0.62; } .tahana { position: relative; z-index: 2; background: var(--plocha-2); box-shadow: inset 0 0 0 2px var(--akcent); }
  .skl { flex: 1; display: flex; align-items: center; gap: 12px; height: 100%; } .skl > span:last-child { flex: 1; } .obal { position: relative; flex: none; width: 40px; height: 40px; border-radius: 8px; overflow: hidden; } .obal > :global(img) { display: block; width: 100%; height: 100%; object-fit: cover; } .obal i { position: absolute; inset: 0; display: grid; place-items: center; background: rgb(8 12 26 / 0.6); color: #fff; } b, small { display: block; } b { font-weight: 660; font-size: 14.5px; } small { font-size: 13px; color: var(--text-2); } .hra b { color: var(--akcent-text); }
  .mal { display: grid; place-items: center; flex: none; width: 30px; height: 34px; border-radius: 8px; color: var(--text-3); } .mal:hover { color: var(--text); background: var(--plocha); } li:not(:hover) .mal:not(.chyt, :focus-visible) { opacity: 0; } .chyt { cursor: grab; touch-action: none; }
  .pata { display: flex; justify-content: space-between; gap: 8px; margin-top: 10px; }
  .miesto { padding: 0; } .miesto:hover { background: none; } .caka { opacity: 0.5; } li.zla .skl { opacity: 0.45; }
</style>
