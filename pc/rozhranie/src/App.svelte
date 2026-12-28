<script lang="ts">
  import Bok from './komponenty/Bok.svelte'
  import Karty from './komponenty/Karty.svelte'
  import Okienko from './komponenty/Okienko.svelte'
  import Skuska from './komponenty/Skuska.svelte'
  import Hladanie from './komponenty/Hladanie.svelte'
  import Lista from './komponenty/Lista.svelte'
  import Prehravac from './komponenty/Prehravac.svelte'
  import Vrch from './komponenty/Vrch.svelte'
  import { def, maPonuku, moduly, type Modul } from './lib/moduly'
  import { app, modul, oznam, plocha, prehod, prepni, rad, spat, zvacsi } from './lib/stav.svelte'
  import Tvorba from './stranky/Tvorba.svelte'
  import Detail from './stranky/Detail.svelte'
  import Domov from './stranky/Domov.svelte'
  import Hudba from './stranky/Hudba.svelte'
  import Kniznica from './stranky/Kniznica.svelte'
  import Nastavenia from './stranky/Nastavenia.svelte'
  import Prehlad from './stranky/Prehlad.svelte'
  import Program from './stranky/Program.svelte'
  import Radia from './stranky/Radia.svelte'
  import Stahovanie from './stranky/Stahovanie.svelte'
  import Ziva from './stranky/Ziva.svelte'

  const telefon = matchMedia('(max-width: 640px)')
  app.uzke = telefon.matches
  telefon.addEventListener('change', (e) => (app.uzke = e.matches))
  const rozlozenie = $derived(app.uzke ? 1 : app.rozlozenie)
  const ponuka = $derived(rozlozenie === 3 || maPonuku(modul()))
  /* Svetlo obrazu: okno sa jemne sfarbí podľa otvoreného titulu alebo toho, čo hrá. */
  const TON: Record<Modul, string> = { domov: '#3b5f9e', tv: '#2f7fa8', kinovna: '#8a4f9e', lyra: '#c42a74', tvorba: '#b9643b', stahovanie: '#3b5f9e', nastavenia: '#3b5f9e' }
  const zdroj = $derived(app.detail ?? app.hra?.titul ?? app.hra?.stanica ?? app.hra?.album ?? null)
  const svetlo = $derived(zdroj ? zdroj.paleta[1] : TON[modul()])
  const okienko = $derived(!!app.hra && (app.hra.druh === 'tv' || app.hra.druh === 'video') && !app.velky && app.okienko)
  const system = matchMedia('(prefers-color-scheme: light)')
  let svetly = $state(system.matches)
  system.addEventListener('change', (e) => (svetly = e.matches))

  $effect(() => {
    document.documentElement.dataset.tema = app.tema
    document.documentElement.dataset.rezim = app.rezim === 'auto' ? (svetly ? 'den' : 'noc') : app.rezim
  })
  // ukážkové plynutie času – v programe ho pošle prehrávač
  $effect(() => {
    if (!app.hra || !app.hra_bezi || app.hra.druh === 'tv' || app.hra.druh === 'radio') return
    const c = setInterval(() => (app.pozicia = Math.min(1, app.pozicia + (app.hra?.druh === 'hudba' ? 0.004 : 0.0002))), 1000)
    return () => clearInterval(c)
  })

  $effect(() => {
    if (!rad.bezi) return
    const c = setInterval(() => {
      for (const u of rad.ulohy) if (u.stav === 'stahuje' && (u.p = Math.min(1, u.p + u.rychlost / u.gb / 500)) >= 1) {
        u.stav = 'hotove'
        oznam(`${u.nazov} je stiahnuté`)
        const caka = rad.ulohy.find((x) => x.stav === 'caka')
        if (caka) { caka.stav = 'stahuje'; caka.rychlost = 9.3 }
      }
    }, 1000)
    return () => clearInterval(c)
  })

  function klaves(e: KeyboardEvent) {
    const pise = e.target instanceof HTMLInputElement && e.target.type !== 'range'
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
      e.preventDefault()
      app.hladanie = !app.hladanie
    } else if (e.altKey && moduly[+e.key - 1]) {
      e.preventDefault()
      const m = moduly[+e.key - 1]!
      prepni(m.id, m.menu[0]!.polozky[0]!.id)
    } else if (e.altKey && e.key.toLowerCase() === 'b') {
      e.preventDefault()
      prehod()
    } else if (e.key === 'Escape') {
      if (app.hladanie) app.hladanie = false
      else if (app.velky) zvacsi(false)
      else if (app.detail) spat()
      else if (app.album) app.album = null
    } else if (e.key === ' ' && app.hra && !pise && !(e.target instanceof HTMLButtonElement)) {
      e.preventDefault()
      app.hra_bezi = !app.hra_bezi
    }
  }
</script>

<svelte:window onkeydown={klaves} />

<Skuska />
<div class="okno" class:s-panelom={ponuka} class:s-pasom={rozlozenie === 2} class:s-okienkom={okienko} data-rozlozenie={rozlozenie} style:--svetlo={svetlo}>
  <Vrch />
  {#if rozlozenie === 2}<Karty druh="pas" />{/if}
  {#if ponuka}<Bok />{/if}
  <main class="posuv" aria-label={def(modul()).text} bind:this={plocha.el}>
    {#if app.detail}
      {#key app.detail.id}<Detail t={app.detail} />{/key}
    {:else if app.stranka === 'domov'}<Domov />
    {:else if app.stranka === 'ziva'}<Ziva />
    {:else if app.stranka === 'program'}<Program />
    {:else if app.stranka === 'prehlad'}<Prehlad />
    {:else if app.stranka === 'hudba'}<Hudba />
    {:else if app.stranka === 'radia'}<Radia />
    {:else if app.stranka === 'tvorba'}<Tvorba />
    {:else if app.stranka === 'stahovanie'}<Stahovanie />
    {:else if app.stranka === 'nastavenia'}<Nastavenia />
    {:else}{#key app.stranka}<Kniznica co={app.stranka} />{/key}{/if}
  </main>
  {#if app.hra && !app.velky}<Lista />{/if}
  {#if app.uzke}<Karty druh="spodok" />{/if}
</div>
{#if okienko}<Okienko />{/if}
{#if app.velky && app.hra}<Prehravac />{/if}
{#if app.hladanie}<Hladanie />{/if}
<div class="oznam" role="status">{#if app.sprava}<span>{app.sprava}</span>{/if}</div>

<style>
  .okno { display: grid; height: calc(100% - 38px); grid-template: 48px minmax(0, 1fr) auto / auto auto minmax(0, 1fr); grid-template-areas: 'vrch vrch vrch' 'pas bok obsah' 'lista lista lista'; }
  .okno { background: radial-gradient(90% 62% at 62% 0%, color-mix(in oklab, var(--svetlo) var(--sila), transparent), transparent 78%), var(--panel); transition: --svetlo 0.9s; }
  .okno :global(header), .okno :global(nav.bok), .okno :global(nav.pas) { background: none; }
  .okno[data-rozlozenie='1'] { grid-template-rows: 56px minmax(0, 1fr) auto; }
  .okno :global(nav.pas) { width: 84px; } .okno :global(nav.bok) { width: var(--bok); }
  .s-okienkom { --okienko: clamp(240px, 24vw, 372px); }
  .s-okienkom main :global(.stranka) { padding-bottom: calc(var(--okienko) * 0.5625 + 44px); }
  main { grid-area: obsah; background: radial-gradient(80% 460px at 58% -40px, color-mix(in oklab, var(--svetlo) var(--sila), transparent), transparent), var(--pozadie); box-shadow: inset 0 1px 0 var(--ciara); }
  .s-panelom main, .s-pasom main { border-top-left-radius: 14px; box-shadow: inset 1px 1px 0 var(--ciara); }
  .oznam { position: fixed; inset: auto 0 104px; display: grid; place-items: center; pointer-events: none; z-index: 60; }
  .oznam span { padding: 11px 18px; border-radius: 12px; background: var(--text); color: var(--pozadie); font-weight: 600; font-size: 14px; box-shadow: var(--tien); animation: hore 0.25s var(--plynule); }
  @keyframes hore { from { opacity: 0; transform: translateY(8px); } }
  @media (max-width: 1020px) { .okno { --bok: 196px; } .okno[data-rozlozenie='3'] { --bok: 68px; } }
  @media (max-width: 640px) {
    .okno, .okno[data-rozlozenie='1'] { height: 100%; grid-template: 48px auto minmax(0, 1fr) auto 58px / minmax(0, 1fr); grid-template-areas: 'vrch' 'bok' 'obsah' 'lista' 'spodok'; }
    .okno :global(nav.bok) { width: auto; }
    main, .s-panelom main { border-radius: 0; box-shadow: none; }
    .oznam { inset: auto 0 140px; }
  }
</style>
