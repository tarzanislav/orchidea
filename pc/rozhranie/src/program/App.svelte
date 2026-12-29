<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import { CASTI, app, castStranky, chod, otvorCast, spusti, vzhlad } from './stav.svelte'
  import Kniznica from './Kniznica.svelte'
  import Nastavenia from './Nastavenia.svelte'
  import Prihlasenie from './Prihlasenie.svelte'
  import Program from './Program.svelte'
  import Stahovanie from './Stahovanie.svelte'
  const system = matchMedia('(prefers-color-scheme: light)')
  let svetly = $state(system.matches)
  system.addEventListener('change', (e) => (svetly = e.matches))
  const rezim = $derived(app.rezim === 'auto' ? (svetly ? 'den' : 'noc') : app.rezim)
  const vrade = $derived((app.stav?.v_rade ?? 0) + (app.stav?.navrh ?? 0))
  $effect(() => { document.documentElement.dataset.tema = app.tema; document.documentElement.dataset.rezim = rezim })
  spusti()
</script>

<svelte:window onkeydown={(e) => { const c = CASTI[+e.key - 1]; if (e.altKey && c) { e.preventDefault(); otvorCast(c) } }} oncontextmenu={(e) => { if (!(e.target instanceof HTMLInputElement)) e.preventDefault() }} />

{#if app.stav?.prihlasit && (app.stav.ucet || app.prihlasenie)}
  <Prihlasenie />
{:else if app.stav}
  <div class="okno">
    <header>
      <div class="znacka"><img src="./orchidea.png" alt="" width="30" height="30" /><b>ORCHIDEA</b></div>
      <nav aria-label="Časti programu">
        {#each CASTI as c (c.id)}<button aria-current={castStranky(app.stranka) === c ? 'page' : undefined} onclick={() => otvorCast(c)}><Ikona meno={c.ikona} v={19} /><span>{c.text}</span></button>{/each}
      </nav>
      <div class="vpravo">
        <button class="tl tiche" aria-current={app.stranka === 'stahovanie' ? 'page' : undefined} onclick={() => chod('stahovanie')}><Ikona meno="stiahnut" v={20} /><span>Sťahovanie</span>{#if vrade}<em class="cisla">{vrade}</em>{/if}</button>
        <button class="tl tiche ikona" aria-current={app.stranka === 'nastavenia' ? 'page' : undefined} onclick={() => chod('nastavenia')} title="Nastavenia" aria-label="Nastavenia"><Ikona meno="nastavenia" v={20} /></button>
        <button class="tl tiche ikona" onclick={() => vzhlad({ rezim: rezim === 'den' ? 'noc' : 'den' })} title={rezim === 'den' ? 'Nočný vzhľad' : 'Denný vzhľad'} aria-label={rezim === 'den' ? 'Nočný vzhľad' : 'Denný vzhľad'}><Ikona meno={rezim === 'den' ? 'mesiac' : 'slnko'} v={18} /></button>
      </div>
    </header>
    <main>
      {#if app.stranka === 'program'}<Program />{:else if app.stranka === 'filmy'}<Kniznica druh="film" />{:else if app.stranka === 'serialy'}<Kniznica druh="serial" />{:else if app.stranka === 'stahovanie'}<Stahovanie />{:else}<Nastavenia />{/if}
    </main>
  </div>
{/if}
<div class="oznam" role="status">{#if app.sprava}<span>{app.sprava}</span>{/if}</div>

<style>
  .okno { display: grid; height: 100%; grid-template-rows: 58px minmax(0, 1fr); background: radial-gradient(90% 62% at 62% 0%, color-mix(in oklab, #2f7fa8 var(--sila), transparent), transparent 78%), var(--panel); }
  header { display: flex; align-items: center; gap: 22px; padding: 0 16px 0 18px; }
  .znacka { display: flex; align-items: center; gap: 11px; } .znacka img { border-radius: 8px; } .znacka b { font: 850 16px var(--pismo-titul); letter-spacing: 0.045em; }
  nav { flex: 1; display: flex; gap: 3px; }
  nav button { display: flex; align-items: center; gap: 9px; height: 40px; padding: 0 15px; border-radius: 11px; color: var(--text-2); font-weight: 650; white-space: nowrap; transition: background-color 0.15s, color 0.15s; }
  nav button:hover { background: var(--plocha); color: var(--text); }
  header [aria-current] { background: var(--akcent-jemny) !important; color: var(--akcent-text) !important; }
  .vpravo { display: flex; align-items: center; gap: 4px; }
  em { min-width: 20px; padding: 0 6px; border-radius: 10px; background: var(--akcent); color: var(--na-akcente); font: 700 12px/20px var(--pismo); text-align: center; }
  main { min-height: 0; overflow: hidden; background: var(--pozadie); box-shadow: inset 0 1px 0 var(--ciara); }
  .oznam { position: fixed; inset: auto 0 26px; display: grid; place-items: center; pointer-events: none; z-index: 60; }
  .oznam span { max-width: min(760px, 90vw); padding: 12px 20px; border-radius: 12px; background: var(--text); color: var(--pozadie); font-weight: 600; font-size: 15px; box-shadow: var(--tien); animation: hore 0.25s var(--plynule); }
  @keyframes hore { from { opacity: 0; transform: translateY(8px); } }
  nav button { flex: none; } @media (max-width: 1080px) { nav button { padding: 0 11px; } .znacka b { display: none; } }
</style>
