<script lang="ts">
  import Kostra from '../komponenty/Kostra.svelte'
  import PonukaUkonov from '../komponenty/PonukaUkonov.svelte'
  import { bok, karty, vrade } from './kostra.svelte'
  import { okno } from './okno.svelte'
  import { app, casti, castStranky, chod, odtien, otvorCast, spusti, testovaciRezim, vzhlad } from './stav.svelte'
  import Kniznica from './Kniznica.svelte'
  import Kinovna from './Kinovna.svelte'
  import Lyra from './Lyra.svelte'
  import Moje from './Moje.svelte'
  import MojProgram from './MojProgram.svelte'
  import Nastavenia from './Nastavenia.svelte'
  import { pripojPrehravac } from './hra.svelte'
  import { obraz } from './obraz.svelte'
  import Prehravanie from './Prehravanie.svelte'
  import Pozriet from './Pozriet.svelte'
  import Prihlasenie from './Prihlasenie.svelte'
  import Program from './Program.svelte'
  import Stahovanie from './Stahovanie.svelte'
  import Vysledky from './Vysledky.svelte'
  import Ziva from './Ziva.svelte'
  const system = matchMedia('(prefers-color-scheme: light)')
  let svetly = $state(system.matches)
  system.addEventListener('change', (e) => (svetly = e.matches))
  const rezim = $derived(app.rezim === 'auto' ? (svetly ? 'den' : 'noc') : app.rezim)
  const prihlasenie = $derived(!!app.stav?.prihlasit && (app.stav.ucet || app.prihlasenie))
  /* Svetlo okna: farba otvorenej časti, pri otvorenom titule farba jeho karty. */
  const svetlo = $derived(app.titul ? `oklch(50% 0.11 ${odtien(app.titul.nazov)})` : { tv: '#2f7fa8', kinovna: '#8a4f9e', lyra: '#c42a74', ina: '#3b5f9e' }[castStranky(app.stranka)?.id ?? 'ina'])
  $effect(() => { document.documentElement.dataset.tema = app.tema; document.documentElement.dataset.rezim = rezim })
  /* Obraz je pod stránkou: kde ho vidno, tam nesmie mať pozadie ani stránka sama. */
  $effect(() => { document.documentElement.classList.toggle('s-obrazom', !!obraz.vyrez) })
  pripojPrehravac()
  spusti()
</script>

<svelte:window onkeydown={(e) => { const c = casti()[+e.key - 1]; if (e.altKey && c) { e.preventDefault(); otvorCast(c) } }} oncontextmenu={(e) => { if (!(e.target instanceof HTMLInputElement)) e.preventDefault() }} />

<Kostra popis={castStranky(app.stranka)?.text ?? (app.stranka === 'stahovanie' ? 'Sťahovanie' : 'Nastavenia')} {svetlo} okienko={obraz.vRohu} vyrez={obraz.vyrez} skryta={app.velky} bok={app.stav && !prihlasenie ? bok() : undefined}
  pas={app.stav?.testovaci ? { nadpis: 'Testovací režim', text: 'Vidíš len vymyslené údaje, tvoje ostali bez zmeny.', tlacidlo: 'Vypnúť', urob: () => void testovaciRezim(false) } : undefined}
  vrch={{ karty: app.stav && !prihlasenie ? karty() : [], okno, noc: rezim === 'noc', prepniRezim: () => vzhlad({ rezim: rezim === 'den' ? 'noc' : 'den' }),
    ...(app.stav && !prihlasenie ? { stahovanie: { pocet: vrade(), je: app.stranka === 'stahovanie', otvor: () => chod('stahovanie') }, nastavenia: { je: app.stranka === 'nastavenia', otvor: () => chod('nastavenia') } } : {}) }}>
  {#if prihlasenie}<Prihlasenie />{:else if app.stav}
    {#if castStranky(app.stranka)?.id === 'kinovna'}<Kinovna />{:else if castStranky(app.stranka)?.id === 'lyra'}<Lyra />{:else if app.stranka === 'ziva'}<Ziva />{:else if app.stranka === 'program'}<Program />{:else if app.stranka === 'mojprogram'}<MojProgram />{:else if app.stranka === 'filmy'}<Kniznica druh="film" />{:else if app.stranka === 'serialy'}<Kniznica druh="serial" />{:else if app.stranka === 'oblubene' || app.stranka === 'historia'}{#key app.stranka}<Moje co={app.stranka} />{/key}{:else if app.stranka === 'pozriet'}<Pozriet />{:else if app.stranka === 'hladat'}<Vysledky />{:else if app.stranka === 'stahovanie'}<Stahovanie />{:else}<Nastavenia />{/if}
  {/if}
  {#snippet pata()}<Prehravanie lista />{/snippet}
</Kostra>
<Prehravanie />
<PonukaUkonov />
<div class="oznam" role="status">{#if app.sprava}<span>{app.sprava}</span>{/if}</div>

<style>
  :global(.s-obrazom), :global(.s-obrazom body) { background: transparent; }
  .oznam { position: fixed; inset: auto 0 104px; display: grid; place-items: center; pointer-events: none; z-index: 60; }
  .oznam span { max-width: min(760px, 90vw); padding: 11px 18px; border-radius: 12px; background: var(--text); color: var(--pozadie); font-weight: 600; font-size: 14px; box-shadow: var(--tien); animation: hore 0.25s var(--plynule); }
  @keyframes hore { from { opacity: 0; transform: translateY(8px); } }
</style>
