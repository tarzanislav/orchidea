<script lang="ts">
  import Bok from './komponenty/Bok.svelte'
  import Hladanie from './komponenty/Hladanie.svelte'
  import Lista from './komponenty/Lista.svelte'
  import Prehravac from './komponenty/Prehravac.svelte'
  import Vrch from './komponenty/Vrch.svelte'
  import { app, oznam, rad } from './lib/stav.svelte'
  import Detail from './stranky/Detail.svelte'
  import Domov from './stranky/Domov.svelte'
  import Hudba from './stranky/Hudba.svelte'
  import Kniznica from './stranky/Kniznica.svelte'
  import Nastavenia from './stranky/Nastavenia.svelte'
  import Program from './stranky/Program.svelte'
  import Radia from './stranky/Radia.svelte'
  import Stahovanie from './stranky/Stahovanie.svelte'
  import Ziva from './stranky/Ziva.svelte'

  let obsah: HTMLElement | undefined = $state()
  const system = matchMedia('(prefers-color-scheme: light)')
  let svetly = $state(system.matches)
  system.addEventListener('change', (e) => (svetly = e.matches))

  $effect(() => {
    document.documentElement.dataset.tema = app.tema
    document.documentElement.dataset.rezim = app.rezim === 'auto' ? (svetly ? 'den' : 'noc') : app.rezim
  })
  $effect(() => {
    void [app.stranka, app.detail, app.album]
    obsah?.scrollTo(0, 0)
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
    } else if (e.key === 'Escape') {
      if (app.hladanie) app.hladanie = false
      else if (app.velky) app.velky = false
      else if (app.detail) app.detail = null
      else if (app.album) app.album = null
    } else if (e.key === ' ' && app.hra && !pise && !(e.target instanceof HTMLButtonElement)) {
      e.preventDefault()
      app.hra_bezi = !app.hra_bezi
    }
  }
</script>

<svelte:window onkeydown={klaves} />

<div class="okno" class:s-listou={app.hra && !app.velky}>
  <Vrch />
  <Bok />
  <main class="posuv" bind:this={obsah}>
    {#if app.detail}
      {#key app.detail.id}<Detail t={app.detail} />{/key}
    {:else if app.stranka === 'domov'}<Domov />
    {:else if app.stranka === 'ziva'}<Ziva />
    {:else if app.stranka === 'program'}<Program />
    {:else if app.stranka === 'filmy'}<Kniznica druh="film" />
    {:else if app.stranka === 'serialy'}<Kniznica druh="serial" />
    {:else if app.stranka === 'hudba'}<Hudba />
    {:else if app.stranka === 'radia'}<Radia />
    {:else if app.stranka === 'stahovanie'}<Stahovanie />
    {:else}<Nastavenia />{/if}
  </main>
  {#if app.hra && !app.velky}<Lista />{/if}
</div>
{#if app.velky && app.hra}<Prehravac />{/if}
{#if app.hladanie}<Hladanie />{/if}
<div class="oznam" role="status">{#if app.sprava}<span>{app.sprava}</span>{/if}</div>

<style>
  .okno { display: grid; height: 100%; grid-template: 48px minmax(0, 1fr) auto / var(--bok) minmax(0, 1fr); grid-template-areas: 'vrch vrch' 'bok obsah' 'lista lista'; }
  main { grid-area: obsah; background: var(--pozadie); border-top-left-radius: 14px; box-shadow: inset 1px 1px 0 var(--ciara); }
  .oznam { position: fixed; inset: auto 0 104px; display: grid; place-items: center; pointer-events: none; z-index: 60; }
  .oznam span { padding: 11px 18px; border-radius: 12px; background: var(--text); color: var(--pozadie); font-weight: 600; font-size: 14px; box-shadow: var(--tien); animation: hore 0.25s var(--plynule); }
  @keyframes hore { from { opacity: 0; transform: translateY(8px); } }
  @media (max-width: 1020px) { .okno { --bok: 68px; } }
  @media (max-width: 640px) {
    .okno { grid-template: 48px minmax(0, 1fr) auto 58px / minmax(0, 1fr); grid-template-areas: 'vrch' 'obsah' 'lista' 'bok'; }
    main { border-radius: 0; box-shadow: inset 0 1px 0 var(--ciara); }
    .oznam { inset: auto 0 140px; }
  }
</style>
