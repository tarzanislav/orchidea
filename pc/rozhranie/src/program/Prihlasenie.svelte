<script lang="ts">
  import Kvet from '../komponenty/Kvet.svelte'
  import { prikaz } from './most'
  import { app, obnov, urob } from './stav.svelte'
  let server = $state(''), meno = $state(''), heslo = $state(''), chyba = $state('')
  async function prihlas(e: SubmitEvent) {
    e.preventDefault()
    chyba = ''
    try {
      await prikaz('prihlas', { server, meno, heslo })
    } catch (x) {
      chyba = (x as Error).message
    }
    await obnov()
  }
  const overuje = $derived(!!app.stav?.overuje)
</script>

<div class="cele">
  <form onsubmit={prihlas}>
    <div class="hore"><Kvet p={overuje ? 0.6 : 1} v={72} /><div><h1>Prihlásenie k IPTV</h1><p>Údaje máš od svojho poskytovateľa (Xtream Codes). Uložia sa zašifrované len v tomto počítači.</p></div></div>
    <label>Server<input id="server" bind:value={server} placeholder="http://adresa:port" autocomplete="off" spellcheck="false" required disabled={overuje} /></label>
    <p class="male tlmene">Môžeš sem vložiť aj celú adresu zoznamu M3U – meno a heslo sa z nej vezmú samy.</p>
    <label>Meno<input id="meno" bind:value={meno} autocomplete="off" spellcheck="false" disabled={overuje} /></label>
    <label>Heslo<input id="heslo" type="password" bind:value={heslo} autocomplete="off" disabled={overuje} /></label>
    {#if chyba}<p class="chyba" role="alert">{chyba}</p>{/if}
    <div class="tlacidla"><button class="tl hlavne velke" disabled={overuje}>{overuje ? 'Overujem …' : 'Prihlásiť'}</button><button type="button" class="tl velke" onclick={() => { app.prihlasenie = false; void urob('zrus_prihlasenie') }}>Späť</button></div>
  </form>
</div>

<style>
  .cele { display: grid; align-items: center; justify-items: start; height: 100%; padding: 24px clamp(24px, 9vw, 180px); overflow: auto; background: #eef2f8 url('../obrazky/uvitanie-den.webp') right center / cover no-repeat; }
  :global([data-rezim='noc']) .cele { background-color: #0b162f; background-image: url('../obrazky/uvitanie-noc.webp'); }
  @media (max-width: 1000px) { .cele, :global([data-rezim='noc']) .cele { justify-items: center; background-image: none; } }
  form { display: grid; gap: 14px; width: min(520px, 92vw); padding: 32px; border-radius: 22px; background: var(--plocha); box-shadow: var(--tien); }
  .hore { display: flex; gap: 20px; align-items: center; margin-bottom: 8px; } .hore p { margin-top: 6px; color: var(--text-2); }
  label { display: grid; gap: 6px; font-weight: 650; }
  input { height: 46px; padding: 0 15px; border: 1.5px solid var(--ciara-2); border-radius: 11px; background: var(--pozadie); font-size: 16px; font-weight: 500; user-select: text; }
  input:focus { border-color: var(--akcent); outline: 2px solid var(--akcent-jemny); }
  .chyba { color: var(--zle); font-weight: 600; } .tlacidla { display: flex; gap: 10px; margin-top: 8px; } .tl:disabled { opacity: 0.6; }
</style>
