<script lang="ts">
  import Kostra from './komponenty/Kostra.svelte'
  import Adresa from './komponenty/otvorit/Adresa.svelte'
  import Pustit from './komponenty/otvorit/Pustit.svelte'
  import Karty from './komponenty/Karty.svelte'
  import Sprievodca from './komponenty/Sprievodca.svelte'
  import Okienko from './komponenty/Okienko.svelte'
  import Hladanie from './komponenty/Hladanie.svelte'
  import Lista from './komponenty/Lista.svelte'
  import Prehravac from './komponenty/Prehravac.svelte'
  import { bokNavrhu, kartyNavrhu, vrade } from './navrh/kostra.svelte'
  import { otvorAdresu, otvoritNavrhu, pustene, vlozene } from './navrh/otvorit.svelte'
  import { otvorNalezNavrhu, upozornenieNavrhu, zavriNalez } from './navrh/pocitac.svelte'
  import { def, maPonuku, moduly, type Modul } from './lib/moduly'
  import { app, chod, dalsia, fronta, hladaj, modul, oznam, plocha, pozeraSa, prehod, prepni, rad, spat, zvacsi } from './lib/stav.svelte'
  import Tvorba from './stranky/Tvorba.svelte'
  import Detail from './stranky/Detail.svelte'
  import Domov from './stranky/Domov.svelte'
  import Hudba from './stranky/Hudba.svelte'
  import PonukaUkonov from './komponenty/PonukaUkonov.svelte'
  import Kniznica from './stranky/Kniznica.svelte'
  import MojProgram from './stranky/MojProgram.svelte'
  import Moje from './stranky/Moje.svelte'
  import Nastavenia from './stranky/Nastavenia.svelte'
  import Pozriet from './stranky/Pozriet.svelte'
  import Vysledky from './stranky/Vysledky.svelte'
  import Parovanie from './stranky/Parovanie.svelte'
  import Ucet from './stranky/Ucet.svelte'
  import Zoznamy from './stranky/Zoznamy.svelte'
  import Prehlad from './stranky/Prehlad.svelte'
  import Program from './stranky/Program.svelte'
  import Interpreti from './stranky/Interpreti.svelte'
  import LyraMoje from './stranky/LyraMoje.svelte'
  import Radia from './stranky/Radia.svelte'
  import Stahovanie from './stranky/Stahovanie.svelte'
  import Ziva from './stranky/Ziva.svelte'

  const zapnute = $derived(moduly.filter((m) => m.id === 'domov' || app.ano[m.id as 'tv']))
  const telefon = matchMedia('(max-width: 640px)')
  app.uzke = telefon.matches
  telefon.addEventListener('change', (e) => (app.uzke = e.matches))
  const nepripojene = $derived((modul() === 'kinovna' && !app.ucty.kinovna) || (modul() === 'tv' && !app.ucty.iptv) || app.stranka === 'ucet')
  const ponuka = $derived(maPonuku(modul()) && !nepripojene)
  /* V Živej TV hrá stanica v paneli vpravo, malý obraz v rohu by bol navyše. */
  const siroke = matchMedia('(min-width: 821px)')
  const vPaneli = $derived(app.stranka === 'ziva' && !app.detail && app.hra?.druh === 'tv' && siroke.matches)
  /* Svetlo obrazu: okno sa jemne sfarbí podľa otvoreného titulu alebo toho, čo hrá. */
  const TON: Record<Modul, string> = { domov: '#3b5f9e', tv: '#2f7fa8', kinovna: '#8a4f9e', lyra: '#c42a74', tvorba: '#b9643b', stahovanie: '#3b5f9e', nastavenia: '#3b5f9e' }
  const zdroj = $derived(app.detail ?? app.hra?.titul ?? app.hra?.stanica ?? app.hra?.album ?? null)
  const svetlo = $derived(!app.ano.svetlo ? '#8fa0b8' : zdroj ? zdroj.paleta[1] : TON[modul()])
  const okienko = $derived(!!app.hra && (app.hra.druh === 'tv' || app.hra.druh === 'video') && !app.velky && app.okienko && !vPaneli)
  const system = matchMedia('(prefers-color-scheme: light)')
  let svetly = $state(system.matches)
  system.addEventListener('change', (e) => (svetly = e.matches))

  $effect(() => {
    document.documentElement.dataset.tema = app.tema
    document.documentElement.dataset.pohyb = app.ano.pohyb ? 'ano' : 'nie'
    document.documentElement.dataset.rezim = app.rezim === 'auto' ? (svetly ? 'den' : 'noc') : app.rezim
  })
  // ukážkové plynutie času – v programe ho pošle prehrávač
  $effect(() => {
    if (!app.hra || !app.hra_bezi || app.hra.druh === 'tv' || app.hra.druh === 'radio') return
    const c = setInterval(() => {
      app.pozicia = Math.min(1, app.pozicia + (app.hra?.druh === 'hudba' ? 0.004 : 0.0002))
      if (app.pozicia >= 1 && app.hra?.druh === 'hudba') { if (fronta.opakovat === 'jednu') app.pozicia = 0; else dalsia(1) }
    }, 1000)
    return () => clearInterval(c)
  })

  $effect(() => {
    if (!rad.bezi) return
    const c = setInterval(() => {
      for (const u of rad.ulohy) if (u.stav === 'stahuje' && !(pozeraSa() && u.pod.startsWith('Z archívu')) && (u.p = Math.min(1, u.p + u.rychlost / u.gb / 500)) >= 1) {
        u.stav = 'hotove'
        oznam(`${u.nazov} je stiahnuté`)
        const caka = rad.ulohy.find((x) => x.stav === 'caka')
        if (caka) { caka.stav = 'stahuje'; caka.rychlost = 9.3 }
      }
    }, 1000)
    return () => clearInterval(c)
  })

  /* Súbor, priečinok alebo odkaz nad oknom. Ťahanie vnútri programu (poradie) sa tu nerieši. */
  function taha(e: DragEvent) { if (!e.dataTransfer?.types.some((t) => t === 'Files' || t === 'text/uri-list')) return; e.preventDefault(); e.dataTransfer.dropEffect = 'copy'; app.tahaSa = true }
  function klaves(e: KeyboardEvent) {
    const pise = e.target instanceof HTMLInputElement && e.target.type !== 'range'
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'o') {
      e.preventDefault()
      otvoritNavrhu.subor()
    } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
      e.preventDefault()
      app.hladanie = !app.hladanie
    } else if (e.altKey && zapnute[+e.key - 1]) {
      e.preventDefault()
      const m = zapnute[+e.key - 1]!
      prepni(m.id, m.menu[0]!.polozky[0]!.id)
    } else if (e.altKey && e.key.toLowerCase() === 'b') {
      e.preventDefault()
      prehod()
    } else if (e.key === 'Escape') {
      if (app.hladanie) app.hladanie = false
      else if (app.radVidno && !app.velky) app.radVidno = false
      else if (app.velky && app.bocne) app.bocne = ''
      else if (app.velky) zvacsi(false)
      else if (app.detail) spat()
      else if (app.hladane) hladaj('')
      else if (app.album) app.album = null
      else if (app.interpret) app.interpret = null
      else if (app.zoznamS) app.zoznamS = null
    } else if (e.key === ' ' && app.hra && !pise && !(e.target instanceof HTMLButtonElement)) {
      e.preventDefault()
      app.hra_bezi = !app.hra_bezi
    }
  }
</script>

<svelte:window onkeydown={klaves} onpaste={vlozene} ondragenter={taha} ondragover={taha} ondragleave={(e) => { if (!e.relatedTarget) app.tahaSa = false }} ondrop={(e) => { e.preventDefault(); app.tahaSa = false; pustene(e) }} />

<Sprievodca />
<div class="ramec">
<Kostra vrch={{ karty: kartyNavrhu(), uzke: app.uzke, hladaj: () => (app.hladanie = true), otvorit: app.uzke ? undefined : otvoritNavrhu, stahovanie: { pocet: vrade(), je: app.stranka === 'stahovanie', otvor: () => chod('stahovanie') }, nastavenia: { je: app.stranka === 'nastavenia', otvor: () => chod('nastavenia') }, noc: app.rezim !== 'den', prepniRezim: () => (app.rezim = app.rezim === 'den' ? 'noc' : 'den') }}
  upozornenie={upozornenieNavrhu() && { n: upozornenieNavrhu()!, otvor: otvorNalezNavrhu, zavri: zavriNalez }}
  bok={ponuka ? bokNavrhu() : undefined} popis={def(modul()).text} {svetlo} {okienko} bind:plocha={plocha.el}>
    {#if app.detail}
      {#key app.detail.id}<Detail t={app.detail} />{/key}
    {:else if nepripojene}{#if modul() === 'kinovna'}<Parovanie />{:else}<Ucet />{/if}
    {:else if app.stranka === 'domov'}<Domov />
    {:else if app.stranka === 'ziva'}<Ziva />
    {:else if app.stranka === 'program'}<Program />
    {:else if app.stranka === 'prehlad'}<Prehlad />
    {:else if app.stranka === 'tvhladat' || app.stranka === 'knhladat'}<Vysledky />
    {:else if app.stranka === 'mojprogram'}<MojProgram />
    {:else if app.stranka === 'tvpozriet'}<Pozriet />
    {:else if app.stranka === 'zoznamy'}<Zoznamy />
    {:else if app.stranka === 'tvoblubene' || app.stranka === 'tvhistoria'}{#key app.stranka}<Moje co={app.stranka} />{/key}
    {:else if app.stranka === 'hudba'}<Hudba />
    {:else if app.stranka === 'interpreti'}<Interpreti />
    {:else if app.stranka === 'radia'}<Radia />
    {:else if app.stranka === 'skladby' || app.stranka.startsWith('ly') || app.stranka === 'zoznamyskladieb'}{#key app.stranka}<LyraMoje co={app.stranka} />{/key}
    {:else if app.stranka === 'tvorba'}<Tvorba />
    {:else if app.stranka === 'stahovanie'}<Stahovanie />
    {:else if app.stranka === 'nastavenia'}<Nastavenia />
    {:else}{#key app.stranka + app.tematicky}<Kniznica co={app.stranka} />{/key}{/if}
  {#snippet pata()}
    {#if app.hra && !app.velky}<Lista />{/if}
    <PonukaUkonov />
    {#if app.uzke}<Karty druh="spodok" karty={kartyNavrhu(true)} />{/if}
  {/snippet}
</Kostra>
{#if okienko}<Okienko />{/if}
{#if app.velky && app.hra}<Prehravac />{/if}
{#if app.hladanie}<Hladanie />{/if}
{#if app.adresa}<Adresa bind:text={app.adresa.text} skusa={app.adresa.skusa} chyba={app.adresa.chyba} otvor={otvorAdresu} zavri={() => (app.adresa = null)} />{/if}
{#if app.tahaSa}<Pustit hra={!!app.hra} />{/if}
<div class="oznam" role="status">{#if app.sprava}<span>{app.sprava}</span>{/if}</div>
</div>

<style>
  /* rámec okna: pevné prvky (prehrávač, malý obraz) ostanú v ňom, nie pod lištou návrhu */
  .ramec { position: relative; height: calc(100% - 44px); transform: translate(0); }
  .oznam { position: fixed; inset: auto 0 104px; display: grid; place-items: center; pointer-events: none; z-index: 60; }
  .oznam span { padding: 11px 18px; border-radius: 12px; background: var(--text); color: var(--pozadie); font-weight: 600; font-size: 14px; box-shadow: var(--tien); animation: hore 0.25s var(--plynule); }
  @keyframes hore { from { opacity: 0; transform: translateY(8px); } }
  @media (max-width: 640px) { .oznam { inset: auto 0 140px; } }
</style>
