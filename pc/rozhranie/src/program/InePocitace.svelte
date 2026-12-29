<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import type { Vymena } from './most'
  import { prikaz } from './most'
  import { app, kedy, oznam } from './stav.svelte'
  let { v, zmena }: { v: Vymena; zmena: () => Promise<void> } = $props()
  let adresa = $state(''), kod = $state(''), pozvanka = $state(''), ukaz = $state(''), mazat = $state(false), vypnut = $state(false), cezInternet = $state(false)
  const zapnuta = $derived(v.stav !== 'vypnuta')
  $effect(() => { if (!zapnuta) { ukaz = ''; mazat = false; vypnut = false } })
  const cas = $derived(v.kedy ? kedy(v.kedy) : '')
  const popis = $derived({
    vypnuta: '', pripaja: 'Pripája sa',
    hotova: `Naposledy zosúladené ${cas}`,
    odmietnuta: `Server časť údajov neprijal, zajtra sa to skúsi znova. Ostatné je zosúladené ${cas}.`,
    caka: cas ? `Teraz sa to nedá, program to skúsi znova sám. Naposledy zosúladené ${cas}.` : 'Teraz sa to nedá, program to skúsi znova sám.',
    plna: 'Na serveri už nie je miesto, nové zmeny sa neposielajú',
    neznama: 'Server túto synchronizáciu už nepozná. Údaje v počítači ostali.',
    zrusena: 'Synchronizácia bola zrušená. Údaje v počítači ostali.',
  }[v.stav])
  async function urob(co: string, a = '', b = ''): Promise<string | null | undefined> {
    try { const o = await prikaz<string | null>('vymena', { urob: co, a, b }); await zmena(); return o } catch (e) { oznam((e as Error).message) }
  }
  async function zaloz() { if (await urob('zaloz', adresa, kod) !== undefined) kod = '' }
  async function pripoj() { if (await urob('pripoj', pozvanka) !== undefined) pozvanka = '' }
  async function kopiruj() { try { await navigator.clipboard.writeText(ukaz); oznam('Pozvánka je skopírovaná.') } catch { oznam('Označ text pozvánky a skopíruj ho cez Ctrl+C.') } }
</script>

{#if app.stav?.testovaci}
<section><h2>Večernica</h2>
  <div class="riadok"><span><b>Večernica na tomto počítači</b>{#if v.vecernica}<small class="ma"><Ikona meno="fajka" v={15} />Prepojená, naposledy sa ozvala {kedy(v.vecernica)}</small>{:else}<small>Zapni testovací režim aj vo Večernici. Programy sa prepoja samy, nič nezadávaš.</small>{/if}</span></div>
</section>
{/if}
<section><h2>Iné počítače</h2>
  {#if !zapnuta && app.stav?.testovaci && !cezInternet}
    <div class="riadok"><span><b>Skúška medzi dvoma počítačmi</b><small>Na jednom počítači ju netreba</small></span><button class="tl" onclick={() => (cezInternet = true)}>Ukázať</button></div>
  {:else if !zapnuta}
    <p class="riadok pozn"><span>Synchronizácia je vypnutá, kým ju nezapneš. Program potom posiela zoznam tvojich TV staníc a to, čo si videl, stiahol alebo chceš vidieť, a ukáže ti to isté z iných počítačov. Údaje zašifruje v tomto počítači, server ich prečítať nevie. Vidí iba čas, počet a veľkosť záznamov a adresu tvojho pripojenia.{#if app.stav?.testovaci} <b>V testovacom režime sa posielajú len vymyslené údaje.</b>{/if}</span></p>
    {#if v.ponuka}
      <div class="riadok"><span><b>Na tomto počítači už synchronizuje iný program</b><small>Napríklad Večernica. Pripojí sa aj ORCHIDEA? Kód netreba opisovať. Služba: {v.ponuka}</small></span>
        <div class="polia"><button class="tl" onclick={() => urob('nechcem')}>Nie</button><button class="tl hlavne" onclick={() => urob('prijmi')}>Pripojiť</button></div></div>
    {/if}
    <form class="riadok" onsubmit={(e) => { e.preventDefault(); void pripoj() }}><span><b>Mám pozvánku</b><small>Synchronizácia už beží na inom počítači. Pozvánka je tam v Nastaveniach.</small></span>
      <div class="polia"><input id="pozvanka" bind:value={pozvanka} placeholder="Pozvánka" aria-label="Pozvánka z iného počítača" autocomplete="off" spellcheck="false" /><button class="tl hlavne" disabled={!pozvanka.trim()}>Pripojiť</button></div></form>
    <form class="riadok" onsubmit={(e) => { e.preventDefault(); void zaloz() }}><span><b>Zapnúť prvýkrát</b><small>Zakladací kód má správca služby</small></span>
      <div class="polia"><input id="vymena-adresa" bind:value={adresa} placeholder="Adresa služby" aria-label="Adresa služby" autocomplete="off" spellcheck="false" /><input id="vymena-kod" type="password" bind:value={kod} placeholder="Zakladací kód" aria-label="Zakladací kód" autocomplete="off" /><button class="tl hlavne" disabled={!adresa.trim() || !kod.trim()}>Zapnúť</button></div></form>
  {:else}
    <div class="riadok"><span><b>Synchronizácia</b><small class:ma={v.stav === 'hotova'} class:zle={v.stav === 'neznama' || v.stav === 'zrusena' || v.stav === 'plna' || v.stav === 'odmietnuta'}>{#if v.stav === 'hotova'}<Ikona meno="fajka" v={15} />{/if}{popis}</small></span>
      <div class="polia">{#if v.stav !== 'zrusena'}<button class="tl" onclick={() => urob('teraz')}>Zosúladiť teraz</button>{/if}<button class="tl" onclick={() => (vypnut = true)}>Vypnúť tu</button></div></div>
    {#if vypnut}
      <div class="riadok"><span><b>Vypnúť synchronizáciu na tomto počítači?</b><small>Údaje tohto počítača ostanú zašifrované na serveri najviac 90 dní. Ak je to tvoj posledný počítač, vyber radšej Zmazať všetko zo servera.</small></span>
        <div class="polia"><button class="tl" onclick={() => (vypnut = false)}>Nechať</button><button class="tl hlavne" onclick={() => { vypnut = false; void urob('odpoj') }}>Vypnúť tu</button></div></div>
    {/if}
    {#if v.stav !== 'zrusena' && v.stav !== 'neznama'}
      <div class="riadok"><span><b>Pridať počítač</b><small>{ukaz ? 'Vlož tento text na druhom počítači. Kto ho má, uvidí tvoje údaje, nikomu inému ho nedávaj.' : 'Pozvánka je text na vloženie v druhom počítači'}</small>{#if ukaz}<output class="text">{ukaz}</output>{/if}</span>
        <div class="polia">{#if ukaz}<button class="tl hlavne" onclick={kopiruj}>Kopírovať</button><button class="tl" onclick={() => (ukaz = '')}>Skryť</button>{:else}<button class="tl" onclick={async () => { ukaz = (await urob('pozvanka')) ?? '' }}>Ukázať pozvánku</button>{/if}</div></div>
      <div class="riadok"><span><b>Zmazať všetko zo servera</b><small>{mazat ? 'Synchronizácia sa zruší na všetkých počítačoch. Údaje v nich ostanú. Zašifrované údaje môžu v zálohe servera ostať ešte 7 dní.' : 'Zruší synchronizáciu na všetkých počítačoch'}</small></span>
        <div class="polia">{#if mazat}<button class="tl" onclick={() => (mazat = false)}>Nechať</button><button class="tl nebezpecne" onclick={() => { mazat = false; void urob('zmaz') }}>Zmazať</button>{:else}<button class="tl" onclick={() => (mazat = true)}>Zmazať</button>{/if}</div></div>
    {/if}
  {/if}
</section>

<style>
  section { max-width: 940px; margin-bottom: 26px; } h2 { margin-bottom: 10px; }
  .riadok { display: flex; align-items: center; gap: 24px; padding: 14px 18px; background: var(--plocha); box-shadow: 0 0 0 1px var(--ciara); min-height: 66px; } h2 + .riadok { border-radius: 14px 14px 0 0; } .riadok:last-child { border-radius: 0 0 14px 14px; } h2 + .riadok:last-child { border-radius: 14px; }
  .riadok > span { flex: 1; } .riadok b { display: block; font-weight: 680; } small { display: block; font-size: 14px; color: var(--text-2); } .pozn { min-height: 0; font-size: 14px; color: var(--text-2); }
  .ma { display: flex; align-items: center; gap: 5px; color: var(--dobre); font-weight: 650; }
  .polia { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 8px; } .polia input { width: 250px; height: 38px; padding: 0 13px; border: 1.5px solid var(--ciara-2); border-radius: 10px; background: var(--pozadie); } #vymena-kod { width: 170px; }
  .text { display: block; margin-top: 8px; font-weight: 700; font-variant-numeric: tabular-nums; overflow-wrap: anywhere; user-select: text; }
  .zle { color: var(--zle); font-weight: 650; } .polia .nebezpecne { background: var(--zle); color: #fff; } .tl:disabled { opacity: 0.45; }
</style>
