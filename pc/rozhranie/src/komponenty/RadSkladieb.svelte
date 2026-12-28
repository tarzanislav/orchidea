<script lang="ts">
  import { flip } from 'svelte/animate'
  import { app, fronta, prepniNahodne, prepniOpakovat, pustZFronty } from '../lib/stav.svelte'
  import { novyZoznam, ponukaSkladby } from '../lib/lyra'
  import { minut, pocetSkladieb, skladba } from '../lib/udaje'
  import { trvanie } from '../lib/slovnik'
  import Ikona from './Ikona.svelte'
  import Obraz from './Obraz.svelte'
  import Prazdne from './Prazdne.svelte'
  /** Rad skladieb: čo hrá a čo príde potom. Poradie sa mení ťahaním alebo šípkami. */
  const VYSKA = 54
  let tahana = $state(0), zoznam: HTMLElement | undefined = $state()
  const ostava = $derived(minut(fronta.z.slice(fronta.i).map((x) => skladba(x.id))))
  function posun(k: number, na: number) {
    const hra = fronta.z[fronta.i]?.k, od = fronta.z.findIndex((x) => x.k === k), kam = Math.max(0, Math.min(fronta.z.length - 1, na))
    if (od === kam) return
    fronta.z.splice(kam, 0, ...fronta.z.splice(od, 1))
    fronta.i = Math.max(0, fronta.z.findIndex((x) => x.k === hra))
  }
  function odober(k: number) { const i = fronta.z.findIndex((x) => x.k === k); fronta.z.splice(i, 1); if (i < fronta.i) fronta.i-- }
  function tahaj(e: PointerEvent) {
    if (!tahana || !zoznam) return
    const b = zoznam.getBoundingClientRect()
    if (e.clientY < b.top + 26) zoznam.scrollTop -= 10
    else if (e.clientY > b.bottom - 26) zoznam.scrollTop += 10
    posun(tahana, Math.floor((e.clientY - b.top + zoznam.scrollTop) / VYSKA))
  }
  function klaves(e: KeyboardEvent, i: number, k: number) {
    const o = e.key === 'ArrowUp' ? -1 : e.key === 'ArrowDown' ? 1 : 0
    if (!o) return
    e.preventDefault()
    e.stopPropagation()
    posun(k, i + o)
    requestAnimationFrame(() => document.getElementById(`fr-${k}`)?.focus())
  }
  const naHrajucu = (n: HTMLElement) => { n.scrollTop = Math.max(0, (fronta.i - 1) * VYSKA) }
</script>

<div class="ovl">
  <button class="tl" aria-pressed={fronta.nahodne} onclick={prepniNahodne}><Ikona meno="nahodne" v={18} />Náhodné poradie</button>
  <button class="tl" aria-pressed={!!fronta.opakovat} onclick={prepniOpakovat}><Ikona meno="opakovat" v={18} />{fronta.opakovat === 'jednu' ? 'Opakovať skladbu' : fronta.opakovat ? 'Opakovať všetko' : 'Opakovať'}</button>
</div>
{#if fronta.z.length}
  <p class="sucet cisla">{pocetSkladieb(fronta.z.length)}, ešte {trvanie(ostava)}</p>
  <ol class="posuv" bind:this={zoznam} use:naHrajucu onpointermove={tahaj} onpointerup={() => (tahana = 0)} onpointercancel={() => (tahana = 0)}>
    {#each fronta.z as x, i (x.k)}
      {@const s = skladba(x.id)}
      <li class:hra={i === fronta.i} class:bola={i < fronta.i} class:tahana={tahana === x.k} animate:flip={{ duration: app.ano.pohyb ? 150 : 0 }} style:height={`${VYSKA}px`} oncontextmenu={(e) => ponukaSkladby(e, x.id)}>
        <button class="skl" onclick={() => (i === fronta.i ? (app.hra_bezi = !app.hra_bezi) : pustZFronty(i))} aria-label={`Prehrať ${s.nazov}`}><span class="obal"><Obraz scena={s.album.scena} paleta={s.album.paleta} />{#if i === fronta.i}<i><Ikona meno={app.hra_bezi ? 'zvuk' : 'pauza'} v={18} /></i>{/if}</span><span><b class="jeden">{s.nazov}</b><small class="jeden">{s.album.autor}</small></span></button>
        {#if i !== fronta.i}<button class="mal" onclick={() => odober(x.k)} aria-label={`Odobrať ${s.nazov}`} title="Odobrať z radu"><Ikona meno="x" v={16} /></button>{/if}
        <button class="mal chyt" id={`fr-${x.k}`} onpointerdown={(e) => { if (e.button) return; e.preventDefault(); tahana = x.k; e.currentTarget.setPointerCapture(e.pointerId) }} onkeydown={(e) => klaves(e, i, x.k)} aria-label={`${s.nazov}, ${i + 1}. v poradí. Šípkami hore a dole zmeníš poradie.`} title="Ťahaním alebo šípkami zmeníš poradie"><Ikona meno="uchop" v={18} /></button>
      </li>
    {/each}
  </ol>
  <div class="pata"><button class="tl" onclick={() => novyZoznam('Nový zoznam', [...new Set(fronta.z.map((x) => x.id))])}><Ikona meno="doZoznamu" v={18} />Uložiť ako zoznam</button><button class="tl tiche" onclick={() => { fronta.z.splice(fronta.i + 1); fronta.z.splice(0, fronta.i); fronta.i = 0 }} disabled={fronta.z.length < 2}>Vyprázdniť</button></div>
{:else}<Prazdne ikona="zoznam" kresba="hudba-a-divadlo" nadpis="V rade nič nie je" text="Prehraj album alebo skladbu a ďalšie sa zaradia za ňu." />{/if}

<style>
  .ovl { display: flex; flex-wrap: wrap; gap: 8px; } .ovl .tl[aria-pressed='true'] { background: var(--akcent-jemny); color: var(--akcent-text); } .sucet { margin: 12px 4px 6px; font-size: 13.5px; color: var(--text-2); }
  ol { flex: 1; min-height: 0; margin: 0 -6px; padding: 0; list-style: none; } li { display: flex; align-items: center; gap: 2px; padding: 0 4px 0 6px; border-radius: 11px; } li:hover { background: var(--plocha-2); } .bola .skl { opacity: 0.62; } .tahana { position: relative; z-index: 2; background: var(--plocha-2); box-shadow: inset 0 0 0 2px var(--akcent); }
  .skl { flex: 1; display: flex; align-items: center; gap: 12px; height: 100%; } .skl > span:last-child { flex: 1; } .obal { position: relative; flex: none; width: 40px; height: 40px; border-radius: 8px; overflow: hidden; } .obal i { position: absolute; inset: 0; display: grid; place-items: center; background: rgb(8 12 26 / 0.6); color: #fff; } b, small { display: block; } b { font-weight: 660; font-size: 14.5px; } small { font-size: 13px; color: var(--text-2); } .hra b { color: var(--akcent-text); }
  .mal { display: grid; place-items: center; flex: none; width: 30px; height: 34px; border-radius: 8px; color: var(--text-3); } .mal:hover { color: var(--text); background: var(--plocha); } li:not(:hover) .mal:not(.chyt, :focus-visible) { opacity: 0; } .chyt { cursor: grab; touch-action: none; }
  .pata { display: flex; justify-content: space-between; gap: 8px; margin-top: 10px; }
</style>
