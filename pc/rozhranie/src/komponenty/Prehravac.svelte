<script lang="ts">
  import { app, dalsia, dlzka as trvanie, druha, hms as cislo, oznam, prehod, zvacsi } from '../lib/stav.svelte'
  import { TERAZ, cas, dalej, stanice, teraz } from '../lib/udaje'
  import Ikona from './Ikona.svelte'
  import Karty from './Karty.svelte'
  import Obraz from './Obraz.svelte'
  const h = $derived(app.hra!)
  const o = $derived(h.titul ?? h.album ?? h.stanica ?? stanice[0]!)
  const r = $derived(h.stanica ? teraz(h.stanica) : null)
  const p = $derived(r ? (TERAZ - r.od) / (r.do - r.od) : app.pozicia)
  const dlzka = $derived(trvanie(h))
  const hms = (s: number) => cislo(s, dlzka >= 3600)
  const spat = $derived(druha())
  let ponuka = $state(false)
  let zvuk = $state(0)
  let tit = $state(1)
  const zvuky = $derived(h.titul?.zvuk ?? ['slovenský 2.0', 'pôvodný 5.1'])
  const titulky = $derived(['vypnuté', ...(h.titul?.titulky ?? ['slovenské'])])
  let kluda = $state(false)
  let c: ReturnType<typeof setTimeout>
  function pohyb() { kluda = false; clearTimeout(c); c = setTimeout(() => (kluda = !ponuka && app.hra_bezi), 3500) }
  const velke = (s: string) => s[0]!.toUpperCase() + s.slice(1)
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="film" class:kluda class:hudba={h.druh === 'hudba' || h.druh === 'radio'} onmousemove={pohyb}>
  <div class="platno" class:stoji={!app.hra_bezi}><Obraz scena={o.scena} paleta={o.paleta} /></div>
  <button class="plocha" onclick={() => { app.hra_bezi = !app.hra_bezi; ponuka = false }} aria-label={app.hra_bezi ? 'Pozastaviť' : 'Prehrať'}></button>
  {#if tit && h.druh === 'video'}<p class="titulok">Signál je dnes silnejší. Akoby niekto<br />svietil naspäť.</p>{/if}
  <div class="hore ov">
    <button class="tl tiche ikona velke" onclick={() => zvacsi(false, true)} aria-label="Späť do programu" title="Späť do programu (Esc)"><Ikona meno="dole" v={24} /></button>
    <div><h1>{r ? r.nazov : h.nazov}</h1><p>{r ? `${h.nazov} · naživo` : h.pod}</p></div>
    <span class="medzera"></span><Karty druh="obraz" />
  </div>
  <div class="dole ov">
    <div class="cas cisla"><span>{r ? cas(TERAZ) : hms(p * dlzka)}</span><input type="range" class="vzdy" min="0" max="1" step="0.0005" value={p} style:--p={`${p * 100}%`} oninput={(e) => (app.pozicia = +e.currentTarget.value)} disabled={!!r} aria-label="Pozícia" /><span>{r ? cas(r.do) : `−${hms((1 - p) * dlzka)}`}</span></div>
    <div class="tlacidla">
      <div>
        <Ikona meno="zvuk" v={22} /><input type="range" min="0" max="100" bind:value={app.hlasitost} style:--p={`${app.hlasitost}%`} aria-label="Hlasitosť" />
        {#if r && h.stanica && dalej(h.stanica)}<span class="potom jeden">Potom {cas(dalej(h.stanica)!.od)} {dalej(h.stanica)!.nazov}</span>{/if}
      </div>
      <div class="stred">
        <button class="tl tiche ikona velke" onclick={() => dalsia(-1)} aria-label={r ? 'Predchádzajúca stanica' : 'Predchádzajúca'}><Ikona meno="dozadu" v={22} /></button>
        {#if !r}<button class="tl tiche ikona velke" onclick={() => (app.pozicia = Math.max(0, app.pozicia - 10 / dlzka))} aria-label="O 10 sekúnd späť" title="O 10 sekúnd späť"><Ikona meno="minus10" v={24} /></button>{/if}
        <button class="hraj" onclick={() => (app.hra_bezi = !app.hra_bezi)} aria-label={app.hra_bezi ? 'Pozastaviť' : 'Prehrať'}><Ikona meno={app.hra_bezi ? 'pauza' : 'hrat'} v={30} /></button>
        {#if !r}<button class="tl tiche ikona velke" onclick={() => (app.pozicia = Math.min(1, app.pozicia + 10 / dlzka))} aria-label="O 10 sekúnd dopredu" title="O 10 sekúnd dopredu"><Ikona meno="plus10" v={24} /></button>{/if}
        <button class="tl tiche ikona velke" onclick={() => dalsia(1)} aria-label={r ? 'Ďalšia stanica' : 'Ďalšia'}><Ikona meno="dopredu" v={22} /></button>
      </div>
      <div class="vpravo">
        {#if spat}<button class="tl spat" onclick={prehod} title={`Späť na ${spat.hra.nazov} (Alt B)`}><Ikona meno={spat.hra.druh === 'tv' ? 'ziva' : 'film'} v={20} /><span class="jeden">Späť na: {spat.hra.nazov}</span></button>{/if}
        {#if h.druh === 'video' || h.druh === 'tv'}<button class="tl tiche velke" aria-expanded={ponuka} onclick={() => (ponuka = !ponuka)}><Ikona meno="titulky" v={22} /><span class="text">Zvuk a titulky</span></button>{/if}
        <button class="tl tiche ikona velke" onclick={() => { zvacsi(false, true); if (h.druh === 'hudba' || h.druh === 'radio') oznam('Prehráva sa ďalej v lište dole') }} aria-label="Zmenšiť do rohu" title="Zmenšiť do rohu"><Ikona meno="mensie" v={22} /></button>
      </div>
    </div>
  </div>
  {#if ponuka}
    <div class="ponuka" role="dialog" aria-label="Zvuk a titulky">
      <section><h3>Zvuk</h3>{#each zvuky as z, i (z)}<button aria-pressed={zvuk === i} onclick={() => (zvuk = i)}><span><Ikona meno="fajka" v={17} /></span>{velke(z)}</button>{/each}</section>
      <section><h3>Titulky</h3>{#each titulky as t, i (t)}<button aria-pressed={tit === i} onclick={() => (tit = i)}><span><Ikona meno="fajka" v={17} /></span>{velke(t)}</button>{/each}</section>
    </div>
  {/if}
</div>

<style>
  .film { position: fixed; inset: 0; z-index: 40; background: #05070d; color: #fff; --text: #fff; --text-2: rgb(255 255 255 / 0.86); --plocha-2: rgb(255 255 255 / 0.16); --pozadie: #0a0f1d; view-transition-name: obraz; }
  .platno { position: absolute; inset: 0; animation: plav 40s ease-in-out infinite alternate; }
  .stoji { animation-play-state: paused; }
  @keyframes plav { to { transform: scale(1.07); } }
  .hudba .platno { inset: 14vh auto auto 50%; width: min(48vh, 78vw); height: min(48vh, 78vw); margin-left: calc(min(48vh, 78vw) / -2); border-radius: 22px; box-shadow: 0 30px 90px rgb(0 0 0 / 0.6); animation: none; }
  .hudba { background: var(--akcent-jemny); }
  .plocha { position: absolute; inset: 0; cursor: default; }
  .ov { transition: opacity 0.35s; }
  .kluda .ov { opacity: 0; } .kluda { cursor: none; } .kluda .plocha { cursor: none; }
  .hore { position: absolute; inset: 0 0 auto; display: flex; align-items: center; gap: 12px; padding: 18px 22px 70px; background: linear-gradient(rgb(5 8 18 / 0.75), transparent); pointer-events: none; }
  .hore > :global(*) { pointer-events: auto; }
  .medzera { flex: 1; } .spat { max-width: 250px; height: 46px; background: rgb(255 255 255 / 0.16); } .spat:hover { background: rgb(255 255 255 / 0.26); }
  .hore h1 { font-size: 22px; } .hore p { color: var(--text-2); }
  .dole { position: absolute; inset: auto 0 0; padding: 90px 28px 22px; background: linear-gradient(transparent, rgb(5 8 18 / 0.88) 58%); pointer-events: none; }
  .dole > * { pointer-events: auto; }
  .cas { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; gap: 14px; align-items: center; font-weight: 600; font-size: 14px; }
  .tlacidla { display: grid; grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr); align-items: center; margin-top: 10px; }
  .tlacidla > div { display: flex; align-items: center; gap: 10px; }
  .tlacidla input { width: 112px; }
  .potom { margin-left: 14px; font-size: 14px; color: var(--text-2); }
  .vpravo { justify-content: flex-end; }
  .hraj { display: grid; place-items: center; width: 64px; height: 64px; margin: 0 6px; border-radius: 50%; background: #fff; color: #11162a; transition: transform 0.12s; }
  .hraj:hover { transform: scale(1.05); }
  .titulok { position: absolute; inset: auto 0 158px; text-align: center; font: 650 clamp(18px, 2.3vw, 30px)/1.35 var(--pismo); text-shadow: 0 0 4px #000, 0 2px 10px #000; pointer-events: none; transition: transform 0.35s; }
  .kluda .titulok { transform: translateY(96px); }
  .ponuka { position: absolute; right: 28px; bottom: 122px; display: grid; grid-template-columns: 1fr 1fr; gap: 10px; padding: 14px; border-radius: 16px; background: rgb(17 22 40 / 0.96); box-shadow: 0 20px 60px rgb(0 0 0 / 0.5); }
  .ponuka h3 { margin: 4px 12px 8px; color: var(--text-2); }
  .ponuka button { display: flex; align-items: center; gap: 9px; width: 100%; height: 40px; padding: 0 18px 0 10px; border-radius: 10px; font-size: 15px; white-space: nowrap; }
  .ponuka button:hover { background: var(--plocha-2); }
  .ponuka button span { opacity: 0; } .ponuka [aria-pressed='true'] span { opacity: 1; } .ponuka [aria-pressed='true'] { font-weight: 700; }
  @media (max-width: 860px) {
    .dole { padding: 80px 14px 16px; } .potom, .text, .spat span, .tlacidla > div:first-child { display: none; }
    .tlacidla { grid-template-columns: auto auto; justify-content: space-between; } .stred { gap: 2px; }
    .ponuka { right: 12px; left: 12px; }
  }
</style>
