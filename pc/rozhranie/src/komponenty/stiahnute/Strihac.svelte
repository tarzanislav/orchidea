<script lang="ts">
  import type { Snippet } from 'svelte'
  import Ikona from '../Ikona.svelte'
  import { trvanie } from '../../lib/slovnik'
  import { cas, type Hotova, type PrehravacStrihu, type PriebehStrihu } from './stiahnute'
  /** Orezanie začiatku a konca. Človek si nájde miesto, klikne „začína tu“ a „končí tu“ a dá Orezať. */
  let { h, celkom, snimka = 40, od = $bindable(), po = $bindable(), p, priebeh, znacky = [], obraz, orez, nechaj, vrat, zavri }: {
    h: Hotova; celkom: number; /** trvanie jednej snímky */ snimka?: number; od: number; po: number; p: PrehravacStrihu; priebeh: PriebehStrihu
    /** začiatok a koniec podľa programu staníc */ znacky?: number[]; obraz: Snippet
    orez: () => void; nechaj: () => void; vrat: () => void; zavri: () => void
  } = $props()
  let os = $state<HTMLElement>()
  const pct = (ms: number) => `${(ms / celkom) * 100}%`
  const KROKY = [[-60_000, '1 min'], [-10_000, '10 s'], [-1_000, '1 s'], [0, 'snímka']] as const
  const na = (ms: number) => p.posun(Math.max(0, Math.min(celkom - snimka, Math.round(ms))))
  const minuty = (ms: number) => (ms < 60_000 ? `${Math.round(ms / 1000)}\u00a0s` : trvanie(Math.round(ms / 60_000)))
  const miesto = (e: PointerEvent) => { const r = os!.getBoundingClientRect(); return Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)) * celkom }
  let taha = $state<'od' | 'po' | 'cas' | null>(null)
  function daj(ms: number) {
    if (taha === 'od') od = Math.min(ms, po - 1000)
    if (taha === 'po') po = Math.max(ms, od + 1000)
    na(taha === 'po' ? ms - snimka : ms)
  }
  function chyt(e: PointerEvent, co: 'od' | 'po' | 'cas') { e.stopPropagation(); os!.setPointerCapture(e.pointerId); taha = co; daj(miesto(e)) }
  const kroky = (e: KeyboardEvent, co: 'od' | 'po') => {
    const k = { ArrowLeft: -1, ArrowRight: 1 }[e.key]
    if (!k) return
    e.preventDefault()
    const o = k * (e.shiftKey ? 1000 : snimka)
    if (co === 'od') { od = Math.max(0, Math.min(po - 1000, od + o)); na(od) } else { po = Math.min(celkom, Math.max(od + 1000, po + o)); na(po - snimka) }
  }
</script>

<section aria-label={`Orezať ${h.nazov}`}>
  <div class="hlavicka"><div><h2 class="jeden">{h.nazov}</h2><p class="jeden">{h.pod}</p></div><button class="tl tiche ikona" onclick={zavri} aria-label="Zavrieť" title="Zavrieť"><Ikona meno="x" v={19} /></button></div>
  <div class="obraz">{@render obraz()}{#if priebeh.stav === 'vyber'}<span class="cas cisla">{cas(p.poloha, true)}</span>{/if}</div>

  {#if priebeh.stav === 'vyber'}
    <!-- svelte-ignore a11y_no_static_element_interactions – klávesmi sa posúvajú obe hranice a tlačidlá nižšie -->
    <div class="os" bind:this={os} onpointerdown={(e) => chyt(e, 'cas')} onpointermove={(e) => taha && daj(miesto(e))} onpointerup={() => (taha = null)} onpointercancel={() => (taha = null)}>
      <i class="prec" style:left="0" style:width={pct(od)}></i><i class="ostane" style:left={pct(od)} style:width={pct(po - od)}></i><i class="prec" style:left={pct(po)} style:right="0"></i>
      {#each znacky as z (z)}<i class="znacka" style:left={pct(z)} title="Podľa programu staníc"></i>{/each}
      <i class="tu" style:left={pct(p.poloha)}></i>
      <button class="hrana" style:left={pct(od)} role="slider" aria-label="Začiatok" aria-valuemin={0} aria-valuemax={celkom} aria-valuenow={od} aria-valuetext={cas(od)} onpointerdown={(e) => chyt(e, 'od')} onkeydown={(e) => kroky(e, 'od')}></button>
      <button class="hrana kon" style:left={pct(po)} role="slider" aria-label="Koniec" aria-valuemin={0} aria-valuemax={celkom} aria-valuenow={po} aria-valuetext={cas(po)} onpointerdown={(e) => chyt(e, 'po')} onkeydown={(e) => kroky(e, 'po')}></button>
    </div>
    <div class="kroky">
      {#each KROKY as [o, t] (t)}<button class="tl" onclick={() => na(p.poloha + (o || -snimka))} aria-label={`Späť o ${t}`}>−{t}</button>{/each}
      <button class="tl ikona hraj" onclick={p.prepni} aria-label={p.hra ? 'Pozastaviť' : 'Prehrať'} title={p.hra ? 'Pozastaviť' : 'Prehrať'}><Ikona meno={p.hra ? 'pauza' : 'hrat'} v={20} /></button>
      {#each [...KROKY].reverse() as [o, t] (t)}<button class="tl" onclick={() => na(p.poloha + (-o || snimka))} aria-label={`Dopredu o ${t}`}>+{t}</button>{/each}
    </div>
    <div class="hranice">
      <div><button class="tl velke" onclick={() => (od = Math.min(p.poloha, po - 1000))}>Začína tu</button><button class="hodnota cisla" onclick={() => na(od)} title="Prejsť na začiatok">{cas(od, true)}</button><button class="tl tiche" onclick={() => p.ukaz(od, od + 5000)}><Ikona meno="hrat" v={16} />Skontrolovať</button></div>
      <div><button class="tl velke" onclick={() => (po = Math.max(p.poloha + snimka, od + 1000))}>Končí tu</button><button class="hodnota cisla" onclick={() => na(po - snimka)} title="Prejsť na koniec">{cas(po, true)}</button><button class="tl tiche" onclick={() => p.ukaz(po - 5000, po)}><Ikona meno="hrat" v={16} />Skontrolovať</button></div>
    </div>
    <div class="pata"><p>Ostane <b class="cisla">{minuty(po - od)}</b>, odreže sa {minuty(celkom - po + od)}. Titulky aj zvuk ostanú na mieste.</p><button class="tl hlavne velke" disabled={od === 0 && po === celkom} onclick={orez}>Orezať</button></div>
  {:else if priebeh.stav === 'reze'}
    <div class="stav"><p><b>Orezávam …</b> Kvalita sa nemení, len sa odloží, čo tam nepatrí.</p><div class="pas"><i style:width={`${priebeh.podiel * 100}%`}></i></div></div>
  {:else}
    <div class="stav"><p><b>Hotovo.</b> Pozri si začiatok a koniec. Pôvodný súbor sa zmaže, až keď to potvrdíš.</p>
      <div class="hotovo"><button class="tl" onclick={() => p.ukaz(0, 10_000)}><Ikona meno="hrat" v={17} />Začiatok</button><button class="tl" onclick={() => p.ukaz(po - od - 10_000, po - od)}><Ikona meno="hrat" v={17} />Koniec</button><span class="volno"></span><button class="tl" onclick={vrat}>Orezať inak</button><button class="tl hlavne" onclick={nechaj}><Ikona meno="fajka" v={18} />Je to dobré</button></div></div>
  {/if}
</section>

<style>
  section { display: flex; flex-direction: column; gap: 14px; min-height: 0; padding: 16px 18px 18px; border-radius: 16px; background: var(--plocha); box-shadow: inset 0 0 0 1px var(--ciara); }
  .hlavicka { display: flex; align-items: flex-start; gap: 12px; } .hlavicka div { flex: 1; min-width: 0; } h2 { font-size: 19px; } .hlavicka p { font-size: 14px; color: var(--text-2); }
  .obraz { position: relative; flex: 1; min-height: 180px; border-radius: 12px; overflow: hidden; background: #000; } .cas { position: absolute; right: 12px; bottom: 10px; padding: 4px 11px; border-radius: 9px; background: rgb(0 0 0 / 0.66); color: #fff; font-weight: 700; font-size: 17px; }
  .os { position: relative; height: 40px; margin: 0 7px; touch-action: none; cursor: pointer; } .os > i { position: absolute; top: 6px; bottom: 6px; pointer-events: none; }
  .ostane { background: var(--akcent-jemny); box-shadow: inset 0 2px 0 var(--akcent), inset 0 -2px 0 var(--akcent); } .prec { background: repeating-linear-gradient(-45deg, var(--plocha-2) 0 6px, transparent 6px 11px); box-shadow: inset 0 0 0 1px var(--ciara); }
  .os > .znacka { width: 2px; background: var(--text-3); opacity: 0.65; } .os > .tu { top: -1px; bottom: -1px; width: 3px; margin-left: -1px; border-radius: 2px; background: var(--text); box-shadow: 0 0 0 2px var(--plocha); }
  .hrana { position: absolute; top: 0; bottom: 0; width: 15px; margin-left: -14px; border-radius: 8px 2px 2px 8px; background: var(--akcent); cursor: ew-resize; touch-action: none; } .hrana.kon { margin-left: -1px; border-radius: 2px 8px 8px 2px; } .hrana::after { content: ''; position: absolute; inset: 13px 6px; border-radius: 2px; background: var(--na-akcente); }
  .kroky { display: flex; justify-content: center; flex-wrap: wrap; gap: 6px; } .kroky .tl { min-width: 72px; padding: 0 10px; font-variant-numeric: tabular-nums; } .kroky .hraj { min-width: 56px; background: var(--text); color: var(--pozadie); }
  .hranice { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; } .hranice > div { display: flex; align-items: center; gap: 12px; padding: 10px; border-radius: 13px; background: var(--panel); box-shadow: inset 0 0 0 1px var(--ciara); } .hranice .velke { background: var(--akcent-jemny); color: var(--akcent-text); }
  .hodnota { flex: 1; font: 780 20px var(--pismo-titul); text-align: left; } .hodnota:hover { color: var(--akcent-text); }
  .pata, .hotovo { display: flex; align-items: center; gap: 10px; } .pata p { flex: 1; } p { color: var(--text-2); } p b { color: var(--text); } .volno { flex: 1; } .tl:disabled { opacity: 0.45; cursor: default; }
  .stav { display: grid; gap: 14px; padding: 6px 2px 2px; } .pas { height: 10px; border-radius: 5px; background: var(--plocha-2); overflow: hidden; } .pas i { display: block; height: 100%; background: var(--akcent); }
  @media (max-width: 1250px) { .hranice { grid-template-columns: 1fr; } .kroky .tl { min-width: 0; } }
</style>
