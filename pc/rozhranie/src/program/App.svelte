<script lang="ts">
  import Ikona, { type MenoIkony } from '../komponenty/Ikona.svelte'
  import { app, obnov, spusti, urob, vzhlad, type Stranka } from './stav.svelte'
  import Nastavenia from './Nastavenia.svelte'
  import Prihlasenie from './Prihlasenie.svelte'
  import Program from './Program.svelte'
  import Stahovanie from './Stahovanie.svelte'
  const karty: [Stranka, string, MenoIkony][] = [['program', 'TV program', 'program'], ['stahovanie', 'Sťahovanie', 'stiahnut'], ['nastavenia', 'Nastavenia', 'nastavenia']]
  const system = matchMedia('(prefers-color-scheme: light)')
  let svetly = $state(system.matches)
  system.addEventListener('change', (e) => (svetly = e.matches))
  const rezim = $derived(app.rezim === 'auto' ? (svetly ? 'den' : 'noc') : app.rezim)
  const vrade = $derived((app.stav?.v_rade ?? 0) + (app.stav?.navrh ?? 0))
  $effect(() => { document.documentElement.dataset.tema = app.tema; document.documentElement.dataset.rezim = rezim })
  function chod(s: Stranka) { app.stranka = s; void obnov() }
  spusti()
</script>

<svelte:window onkeydown={(e) => { const k = karty[+e.key - 1]; if (e.altKey && k) { e.preventDefault(); chod(k[0]) } }} oncontextmenu={(e) => { if (!(e.target instanceof HTMLInputElement)) e.preventDefault() }} />

{#if app.stav?.prihlasit}
  <Prihlasenie />
{:else if app.stav}
  <div class="okno">
    <header>
      <div class="znacka"><img src="./orchidea.png" alt="" width="30" height="30" /><b>ORCHIDEA</b></div>
      <nav aria-label="Časti programu">
        {#each karty as [id, text, ikona] (id)}
          <button aria-current={app.stranka === id ? 'page' : undefined} onclick={() => chod(id)}><Ikona meno={ikona} v={19} /><span>{text}</span>{#if id === 'stahovanie' && vrade}<em class="cisla">{vrade}</em>{/if}</button>
        {/each}
      </nav>
      <button class="tl tiche" onclick={() => vzhlad({ rezim: rezim === 'den' ? 'noc' : 'den' })}><Ikona meno={rezim === 'den' ? 'mesiac' : 'slnko'} v={18} />{rezim === 'den' ? 'Nočný vzhľad' : 'Denný vzhľad'}</button>
    </header>
    <main>
      {#if app.stranka === 'program'}<Program />{:else if app.stranka === 'stahovanie'}<Stahovanie />{:else}<Nastavenia />{/if}
    </main>
  </div>
{/if}
{#if app.stav?.otazka_stanice && !app.stav.prihlasit}
  {@const o = app.stav.otazka_stanice}
  <div class="zavoj"><div class="otazka" role="alertdialog" aria-labelledby="otazka-n">
    <h2 id="otazka-n">Ktoré Moje TV stanice platia?</h2>
    <p>ORCHIDEA a Večernica majú odteraz jeden spoločný zoznam. Teraz sa líšia, preto raz vyber, čím začať.</p>
    <button class="tl hlavne velke" onclick={() => urob('moje_stanice', { vyber: 'vecernica' })}>Z Večernice ({o.vecernica})</button>
    <button class="tl velke" onclick={() => urob('moje_stanice', { vyber: 'orchidea' })}>Z ORCHIDEY ({o.orchidea})</button>
    <button class="tl velke" onclick={() => urob('moje_stanice', { vyber: 'spolu' })}>Spojiť oba zoznamy</button>
  </div></div>
{/if}
<div class="oznam" role="status">{#if app.sprava}<span>{app.sprava}</span>{/if}</div>

<style>
  .okno { display: grid; height: 100%; grid-template-rows: 58px minmax(0, 1fr); background: radial-gradient(90% 62% at 62% 0%, color-mix(in oklab, #2f7fa8 var(--sila), transparent), transparent 78%), var(--panel); }
  header { display: flex; align-items: center; gap: 22px; padding: 0 16px 0 18px; }
  .znacka { display: flex; align-items: center; gap: 11px; } .znacka img { border-radius: 8px; } .znacka b { font: 850 16px var(--pismo-titul); letter-spacing: 0.045em; }
  nav { flex: 1; display: flex; gap: 3px; }
  nav button { display: flex; align-items: center; gap: 9px; height: 40px; padding: 0 15px; border-radius: 11px; color: var(--text-2); font-weight: 650; white-space: nowrap; transition: background-color 0.15s, color 0.15s; }
  nav button:hover { background: var(--plocha); color: var(--text); }
  nav [aria-current] { background: var(--akcent-jemny) !important; color: var(--akcent-text) !important; }
  em { min-width: 20px; padding: 0 6px; border-radius: 10px; background: var(--akcent); color: var(--na-akcente); font: 700 12px/20px var(--pismo); text-align: center; }
  main { min-height: 0; overflow: hidden; background: var(--pozadie); box-shadow: inset 0 1px 0 var(--ciara); }
  .zavoj { position: fixed; inset: 0; z-index: 50; display: grid; place-items: center; background: color-mix(in oklab, var(--pozadie), transparent 25%); }
  .otazka { display: grid; gap: 10px; width: min(460px, 92vw); padding: 28px; border-radius: 20px; background: var(--plocha); box-shadow: 0 0 0 1px var(--ciara-2), var(--tien); } .otazka p { margin-bottom: 8px; color: var(--text-2); }
  .oznam { position: fixed; inset: auto 0 26px; display: grid; place-items: center; pointer-events: none; z-index: 60; }
  .oznam span { max-width: min(760px, 90vw); padding: 12px 20px; border-radius: 12px; background: var(--text); color: var(--pozadie); font-weight: 600; font-size: 15px; box-shadow: var(--tien); animation: hore 0.25s var(--plynule); }
  @keyframes hore { from { opacity: 0; transform: translateY(8px); } }
  @media (max-width: 860px) { .znacka b, header > .tl { display: none; } }
</style>
