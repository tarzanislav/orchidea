<script lang="ts">
  import Ikona from '../Ikona.svelte'
  /** Pripojenie Kinovny: najprv kódom (heslo sa v programe nepíše), druhá možnosť je meno a heslo. Čo motor nevie, sa neukáže. */
  let { ako = $bindable('kod'), kod, plati, pripojene, chyba = '', kopiruj, prehliadac, prihlas, hotovo, adresa }: {
    ako?: 'kod' | 'heslo'; /** `null` = kód ešte neprišiel */ kod: string | null; /** ešte koľko minút */ plati?: number | null; pripojene: boolean; chyba?: string
    kopiruj: () => void; /** otvorí stránku servera */ prehliadac?: () => void; prihlas?: (meno: string, heslo: string) => void; hotovo: () => void
    /** server; `treba` = bez adresy sa kód nedá vypýtať, `zmen` = vráti sa k adrese a kód zruší */ adresa: { treba: boolean; uloz: (a: string) => void; meno?: string | null; zmen?: () => void }
  } = $props()
  let ina = $state(false), text = $state(''), meno = $state(''), heslo = $state('')
  const uloz = (e: SubmitEvent) => { e.preventDefault(); if (text.trim()) { adresa.uloz(text.trim()); if (ina) text = ''; ina = false } }
  const prihlasit = (e: SubmitEvent) => { e.preventDefault(); prihlas!(meno, heslo); heslo = '' }
</script>

{#snippet server()}<label><span>Adresa servera</span><span class="vstup"><input id="kinovna-server" bind:value={text} placeholder="https://kinovna.priklad.sk" autocomplete="off" spellcheck="false" /></span></label>{/snippet}

<div class="stranka">
  <div class="karta">
    <div class="uvod"><h1>Pripojiť Kinovnu</h1><p>Filmy a seriály, rozpozerané tituly aj zoznamy budú rovnaké tu, na krabičke pri televízore aj v telefóne.</p>
      {#if prihlas && !pripojene}<div class="segment" role="group" aria-label="Spôsob prihlásenia"><button aria-pressed={ako === 'kod'} onclick={() => (ako = 'kod')}>Kódom</button><button aria-pressed={ako === 'heslo'} onclick={() => (ako = 'heslo')}>Menom a heslom</button></div>{/if}</div>
    {#if pripojene}
      <div class="hotove"><span><Ikona meno="fajka" v={28} /></span><div><h2>Pripojené</h2><p>Načítavam knižnicu. Zoznam titulov sa stiahne raz a potom sa už len dopĺňa.</p></div></div>
      <div class="dole"><button class="tl hlavne velke" onclick={hotovo}>Otvoriť Kinovnu</button></div>
    {:else if adresa.treba}
      <form onsubmit={uloz}>{@render server()}<div class="dole"><button class="tl hlavne velke" disabled={!text.trim()}>Pokračovať</button></div></form>
    {:else if ako === 'kod' || !prihlas}
      <div class="kod"><span class="male">Kód pre tento počítač</span><b class="cisla" class:caka={!kod}>{kod ?? '…'}</b><button class="tl" onclick={kopiruj} disabled={!kod}><Ikona meno="kopirovat" v={18} />Kopírovať kód</button></div>
      <ol><li><b>Otvor Kinovnu v prehliadači</b>alebo v telefóne, kde už si prihlásený.</li><li><b>Zadaj kód</b>v časti Zariadenia, Pridať zariadenie.</li><li><b>Hotovo</b>Program sa pripojí sám, sem už nič písať netreba.</li></ol>
      <div class="dole">{#if prehliadac}<button class="tl hlavne velke" onclick={prehliadac}><Ikona meno="von" v={19} />Otvoriť v prehliadači</button>{/if}<span class="caka" role="status"><i></i>{kod ? `Čakám na potvrdenie${plati ? `, kód platí ešte ${plati}\u00a0min` : ''}` : 'Pýtam si kód …'}</span></div>
    {:else}
      <form onsubmit={prihlasit}>
        <label><span>Meno alebo e-mail</span><span class="vstup"><input id="kinovna-meno" bind:value={meno} autocomplete="off" spellcheck="false" /></span></label>
        <label><span>Heslo</span><span class="vstup"><input id="kinovna-heslo" type="password" bind:value={heslo} autocomplete="off" /></span></label>
        <div class="dole"><button class="tl hlavne velke">Prihlásiť sa</button></div>
      </form>
    {/if}
    {#if chyba}<p class="chyba" role="alert">{chyba}</p>{/if}
    {#if adresa.zmen && !adresa.treba && !pripojene}<div class="server"><span>{adresa.meno ? `Pripája sa na ${adresa.meno}.` : 'Kód je pre server, ktorého adresu si zadal.'}</span><button type="button" class="odkaz" onclick={adresa.zmen}>Zmeniť server</button></div>{:else if !adresa.treba && !pripojene}<form class="server" onsubmit={uloz}>{#if ina}{@render server()}<button class="tl" disabled={!text.trim()}>Uložiť</button>{:else}<span>Pripája sa na server Kinovna.</span><button type="button" class="odkaz" onclick={() => (ina = true)}>Mám vlastný server</button>{/if}</form>{/if}
  </div>
</div>

<style>
  .karta { width: min(720px, 100%); margin: 3vh auto 0; } h1 { font-size: 34px; font-weight: 850; } .uvod p { max-width: 58ch; margin: 8px 0 20px; color: var(--text-2); font-size: 16px; } .segment { width: fit-content; margin-bottom: 22px; } .segment button { height: 36px; padding: 0 18px; }
  .kod { display: grid; justify-items: center; gap: 4px; padding: 30px 20px 26px; border-radius: 22px; background: var(--akcent-jemny); } .kod .male { font-weight: 600; } .kod b { font: 880 clamp(44px, 8vw, 78px)/1.1 var(--pismo-titul); letter-spacing: 0.02em; color: var(--akcent-text); } .kod .tl { margin-top: 10px; background: var(--plocha); }
  ol { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 22px; margin: 26px 0; padding: 0; list-style: none; counter-reset: k; color: var(--text-2); } li { counter-increment: k; } li::before { content: counter(k); display: grid; place-items: center; width: 30px; height: 30px; margin-bottom: 10px; border-radius: 50%; background: var(--plocha-2); color: var(--text); font-weight: 750; } li b { display: block; color: var(--text); }
  .dole { display: flex; flex-wrap: wrap; align-items: center; gap: 12px 20px; } span.caka { display: inline-flex; align-items: center; gap: 11px; color: var(--text-2); font-weight: 550; } .caka i { width: 11px; height: 11px; border-radius: 50%; background: var(--akcent); animation: tep 1.4s ease-in-out infinite; } @keyframes tep { 50% { opacity: 0.25; transform: scale(0.8); } }
  form:not(.server) { display: grid; gap: 16px; } label { display: grid; gap: 6px; font-weight: 650; flex: 1; } .vstup { display: flex; height: 48px; border-radius: 12px; background: var(--plocha); box-shadow: inset 0 0 0 1.5px var(--ciara-2); } .vstup:focus-within { box-shadow: inset 0 0 0 2px var(--akcent); } .vstup input { flex: 1; padding: 0 15px; border: 0; background: none; font-weight: 500; } .vstup input:focus-visible { outline: none; } .vstup input::placeholder { color: var(--text-3); opacity: 1; }
  .hotove { display: flex; align-items: center; gap: 20px; padding: 24px; margin-bottom: 20px; border-radius: 18px; background: var(--plocha); } .hotove > span { display: grid; place-items: center; width: 60px; height: 60px; border-radius: 50%; background: var(--dobre); color: var(--pozadie); } .hotove div { flex: 1; }
  .server { display: flex; flex-wrap: wrap; align-items: end; gap: 10px; margin-top: 30px; padding-top: 18px; border-top: 1px solid var(--ciara); color: var(--text-2); } .server .tl { height: 48px; } .odkaz { color: var(--akcent-text); font-weight: 650; } .odkaz:hover { text-decoration: underline; }
  .chyba { margin-top: 16px; color: var(--zle); font-weight: 600; } b.caka { opacity: 0.5; } .tl:disabled { opacity: 0.5; }
  @media (max-width: 640px) { ol { grid-template-columns: minmax(0, 1fr); } }
</style>
