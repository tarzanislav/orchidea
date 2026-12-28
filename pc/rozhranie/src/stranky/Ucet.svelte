<script lang="ts">
  import Ikona, { type MenoIkony } from '../komponenty/Ikona.svelte'
  import { S } from '../lib/slovnik'
  import { app, chod, oznam } from '../lib/stav.svelte'
  /** Pripojenie IPTV: štyri spôsoby, každý s vlastnými poľami. Údaje idú len do programu, nikdy späť. */
  const SPOSOBY: { id: string; nazov: string; opis: string; ikona: MenoIkony; polia: [string, string, string, string][] }[] = [
    { id: 'xtream', nazov: 'Meno a heslo', opis: 'Xtream Codes – najčastejší spôsob, dá aj filmy, seriály a archív', ikona: 'osoba', polia: [['server', 'Adresa servera', 'http://priklad.sk:8080', 'text'], ['meno', 'Meno', '', 'text'], ['heslo', 'Heslo', '', 'password']] },
    { id: 'm3u', nazov: 'Zoznam staníc', opis: 'Adresa alebo súbor M3U', ikona: 'zoznam', polia: [['adresa', 'Adresa zoznamu', 'http://priklad.sk/zoznam.m3u', 'text']] },
    { id: 'stalker', nazov: 'Portál', opis: 'Stalker – adresa portálu a číslo zariadenia', ikona: 'obraz', polia: [['portal', 'Adresa portálu', 'http://priklad.sk/c/', 'text'], ['mac', 'Číslo zariadenia (MAC)', '00:1A:79:00:00:00', 'text']] },
    { id: 'epg', nazov: 'Len TV program', opis: 'Adresa programu XMLTV, keď ho zdroj nemá', ikona: 'program', polia: [['epg', 'Adresa programu', 'http://priklad.sk/program.xml.gz', 'text']] },
  ]
  let sposob = $state('xtream')
  let ukaz = $state(false)
  let stav = $state<'' | 'overuje' | 'chyba' | 'hotovo'>('')
  let hodnoty = $state<Record<string, string>>({})
  const v = $derived(SPOSOBY.find((s) => s.id === sposob)!)
  function over(e: SubmitEvent) {
    e.preventDefault()
    if (v.polia.some(([k]) => !hodnoty[k]?.trim())) return void (stav = 'chyba')
    stav = 'overuje'
    setTimeout(() => (stav = 'hotovo'), 1400)
  }
</script>

<div class="stranka">
  <div class="karta">
    <h1>Pripojiť IPTV</h1>
    <p class="uvod">Údaje dostaneš od poskytovateľa. Ostanú zašifrované v tomto počítači a program ich nikomu neposiela.</p>
    {#if stav === 'hotovo'}
      <div class="hotovo"><span><Ikona meno="fajka" v={28} /></span><div><h2>Pripojené</h2><p>45 staníc, z toho 33 s archívom, filmy a seriály. Účet dovolí jedno spojenie naraz.</p></div></div>
      <div class="dole"><button class="tl hlavne velke" onclick={() => { app.ucty.iptv = true; chod('ziva') }}>Otvoriť Živú TV</button><button class="tl velke" onclick={() => { stav = ''; hodnoty = {} }}>Pridať ďalší zdroj</button></div>
    {:else}
      <div class="sposoby" role="radiogroup" aria-label="Spôsob pripojenia">
        {#each SPOSOBY as s (s.id)}<button role="radio" aria-checked={sposob === s.id} onclick={() => { sposob = s.id; stav = '' }}><Ikona meno={s.ikona} v={24} /><span><b>{s.nazov}</b><small>{s.opis}</small></span></button>{/each}
      </div>
      <form onsubmit={over}>
        {#each v.polia as [k, n, priklad, typ] (k)}
          <label><span>{n}</span><span class="vstup" class:zle={stav === 'chyba' && !hodnoty[k]?.trim()}><input id={`ucet-${k}`} type={typ === 'password' && !ukaz ? 'password' : 'text'} placeholder={priklad} autocomplete="off" spellcheck="false" value={hodnoty[k] ?? ''} oninput={(e) => { hodnoty[k] = e.currentTarget.value; stav = '' }} />{#if typ === 'password'}<button type="button" onclick={() => (ukaz = !ukaz)} aria-label={ukaz ? 'Skryť heslo' : 'Ukázať heslo'} title={ukaz ? 'Skryť heslo' : 'Ukázať heslo'} aria-pressed={ukaz}><Ikona meno="oko" v={19} /></button>{/if}</span></label>
        {/each}
        <label><span>Názov <small>nepovinné, podľa neho zdroj spoznáš</small></span><span class="vstup"><input id="ucet-nazov" placeholder="Doma" autocomplete="off" /></span></label>
        {#if stav === 'chyba'}<p class="chyba" role="alert"><Ikona meno="pozor" v={19} />Vyplň ešte označené pole.</p>{/if}
        <div class="dole"><button class="tl hlavne velke" disabled={stav === 'overuje'}>{stav === 'overuje' ? 'Overujem účet …' : 'Pripojiť'}</button><button type="button" class="tl tiche velke" onclick={() => { chod('domov'); oznam('IPTV pripojíš kedykoľvek v Nastaveniach') }}>{S.spat}</button></div>
      </form>
    {/if}
  </div>
</div>

<style>
  .karta { width: min(760px, 100%); margin: 2vh auto 0; } h1 { font-size: 34px; font-weight: 850; } .uvod { max-width: 60ch; margin: 8px 0 24px; color: var(--text-2); font-size: 16px; }
  .sposoby { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; margin-bottom: 26px; } .sposoby button { display: flex; align-items: center; gap: 15px; padding: 15px 18px; border-radius: 15px; background: var(--plocha); box-shadow: inset 0 0 0 1px var(--ciara); } .sposoby button:hover { background: var(--plocha-2); } .sposoby [aria-checked='true'] { box-shadow: inset 0 0 0 2px var(--akcent); background: var(--akcent-jemny); color: var(--akcent-text); }
  .sposoby span { flex: 1; color: var(--text); } b, small { display: block; } b { font-weight: 700; font-size: 16px; } small { font-size: 13.5px; color: var(--text-2); }
  form { display: grid; gap: 16px; } label { display: grid; gap: 6px; font-weight: 650; } label small { display: inline; font-weight: 500; }
  .vstup { display: flex; align-items: center; height: 48px; border-radius: 12px; background: var(--plocha); box-shadow: inset 0 0 0 1.5px var(--ciara-2); } .vstup:focus-within { box-shadow: inset 0 0 0 2px var(--akcent); } .zle { box-shadow: inset 0 0 0 2px var(--zle); } .vstup input { flex: 1; height: 100%; padding: 0 15px; border: 0; background: none; font-weight: 500; } .vstup input:focus-visible { outline: none; } .vstup input::placeholder { color: var(--text-3); opacity: 1; } .vstup button { width: 46px; height: 100%; display: grid; place-items: center; color: var(--text-2); }
  .chyba { display: flex; align-items: center; gap: 9px; color: var(--zle); font-weight: 650; } .dole { display: flex; flex-wrap: wrap; gap: 10px; margin-top: 8px; } .tl:disabled { opacity: 0.7; }
  .hotovo { display: flex; align-items: center; gap: 20px; padding: 24px; margin-bottom: 20px; border-radius: 18px; background: var(--plocha); } .hotovo > span { display: grid; place-items: center; width: 60px; height: 60px; border-radius: 50%; background: var(--dobre); color: var(--pozadie); } .hotovo div { flex: 1; }
  @media (max-width: 640px) { .sposoby { grid-template-columns: minmax(0, 1fr); } }
</style>
