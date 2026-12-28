<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import { app, chod, oznam } from '../lib/stav.svelte'
  /** Pripojenie Kinovny: najprv kódom (heslo sa v programe nepíše), druhá možnosť je meno a heslo. */
  let ako = $state<'kod' | 'heslo'>('kod')
  let stav = $state<'caka' | 'potvrdene'>('caka')
  let ina = $state(false)
  const KOD = 'KVET-4827'
  function kopiruj() { navigator.clipboard?.writeText(KOD).then(() => oznam('Kód je skopírovaný'), () => oznam('Kód sa nepodarilo skopírovať, opíš ho ručne')) }
  function hotovo() { app.ucty.kinovna = true; chod('prehlad') }
</script>

<div class="stranka">
  <div class="karta">
    <div class="uvod"><h1>Pripojiť Kinovnu</h1><p>Filmy a seriály, rozpozerané tituly aj zoznamy budú rovnaké tu, na krabičke pri televízore aj v telefóne.</p>
      <div class="segment" role="group" aria-label="Spôsob prihlásenia"><button aria-pressed={ako === 'kod'} onclick={() => (ako = 'kod')}>Kódom</button><button aria-pressed={ako === 'heslo'} onclick={() => (ako = 'heslo')}>Menom a heslom</button></div></div>
    {#if ako === 'kod' && stav === 'caka'}
      <div class="kod"><span class="male">Kód pre tento počítač</span><b class="cisla">{KOD}</b><button class="tl" onclick={kopiruj}><Ikona meno="kopirovat" v={18} />Kopírovať kód</button></div>
      <ol><li><b>Otvor Kinovnu v prehliadači</b>alebo v telefóne, kde už si prihlásený.</li><li><b>Zadaj kód</b>v časti Zariadenia, Pridať zariadenie.</li><li><b>Hotovo</b>Program sa pripojí sám, sem už nič písať netreba.</li></ol>
      <div class="dole"><button class="tl hlavne velke" onclick={() => { oznam('Tu sa otvorí stránka Kinovny v prehliadači'); setTimeout(() => (stav = 'potvrdene'), 1800) }}><Ikona meno="von" v={19} />Otvoriť v prehliadači</button><span class="caka" role="status"><i></i>Čakám na potvrdenie, kód platí ešte 9 min</span></div>
    {:else if ako === 'kod'}
      <div class="hotove"><span><Ikona meno="fajka" v={28} /></span><div><h2>Pripojené</h2><p>Načítavam knižnicu. Zoznam titulov sa stiahne raz a potom sa už len dopĺňa.</p></div></div>
      <div class="dole"><button class="tl hlavne velke" onclick={hotovo}>Otvoriť Kinovnu</button></div>
    {:else}
      <form onsubmit={(e) => { e.preventDefault(); hotovo() }}>
        <label><span>Meno alebo e-mail</span><span class="vstup"><input id="kinovna-meno" autocomplete="off" /></span></label>
        <label><span>Heslo</span><span class="vstup"><input id="kinovna-heslo" type="password" autocomplete="off" /></span></label>
        <div class="dole"><button class="tl hlavne velke">Prihlásiť sa</button></div>
      </form>
    {/if}
    <div class="server">{#if ina}<label><span>Adresa servera</span><span class="vstup"><input id="kinovna-server" placeholder="https://kinovna.priklad.sk" autocomplete="off" /></span></label><button class="tl" onclick={() => { ina = false; oznam('Adresa servera je uložená') }}>Uložiť</button>{:else}<span>Pripája sa na server Kinovna.</span><button class="odkaz" onclick={() => (ina = true)}>Mám vlastný server</button>{/if}</div>
  </div>
</div>

<style>
  .karta { width: min(720px, 100%); margin: 3vh auto 0; } h1 { font-size: 34px; font-weight: 850; } .uvod p { max-width: 58ch; margin: 8px 0 20px; color: var(--text-2); font-size: 16px; } .segment { width: fit-content; margin-bottom: 22px; } .segment button { height: 36px; padding: 0 18px; }
  .kod { display: grid; justify-items: center; gap: 4px; padding: 30px 20px 26px; border-radius: 22px; background: var(--akcent-jemny); } .kod .male { font-weight: 600; } .kod b { font: 880 clamp(44px, 8vw, 78px)/1.1 var(--pismo-titul); letter-spacing: 0.02em; color: var(--akcent-text); } .kod .tl { margin-top: 10px; background: var(--plocha); }
  ol { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 22px; margin: 26px 0; padding: 0; list-style: none; counter-reset: k; color: var(--text-2); } li { counter-increment: k; } li::before { content: counter(k); display: grid; place-items: center; width: 30px; height: 30px; margin-bottom: 10px; border-radius: 50%; background: var(--plocha-2); color: var(--text); font-weight: 750; } li b { display: block; color: var(--text); }
  .dole { display: flex; flex-wrap: wrap; align-items: center; gap: 12px 20px; } .caka { display: inline-flex; align-items: center; gap: 11px; color: var(--text-2); font-weight: 550; } .caka i { width: 11px; height: 11px; border-radius: 50%; background: var(--akcent); animation: tep 1.4s ease-in-out infinite; } @keyframes tep { 50% { opacity: 0.25; transform: scale(0.8); } }
  form { display: grid; gap: 16px; } label { display: grid; gap: 6px; font-weight: 650; flex: 1; } .vstup { display: flex; height: 48px; border-radius: 12px; background: var(--plocha); box-shadow: inset 0 0 0 1.5px var(--ciara-2); } .vstup:focus-within { box-shadow: inset 0 0 0 2px var(--akcent); } .vstup input { flex: 1; padding: 0 15px; border: 0; background: none; font-weight: 500; } .vstup input:focus-visible { outline: none; } .vstup input::placeholder { color: var(--text-3); opacity: 1; }
  .hotove { display: flex; align-items: center; gap: 20px; padding: 24px; margin-bottom: 20px; border-radius: 18px; background: var(--plocha); } .hotove > span { display: grid; place-items: center; width: 60px; height: 60px; border-radius: 50%; background: var(--dobre); color: var(--pozadie); } .hotove div { flex: 1; }
  .server { display: flex; flex-wrap: wrap; align-items: end; gap: 10px; margin-top: 30px; padding-top: 18px; border-top: 1px solid var(--ciara); color: var(--text-2); } .server .tl { height: 48px; } .odkaz { color: var(--akcent-text); font-weight: 650; } .odkaz:hover { text-decoration: underline; }
  @media (max-width: 640px) { ol { grid-template-columns: minmax(0, 1fr); } }
</style>
