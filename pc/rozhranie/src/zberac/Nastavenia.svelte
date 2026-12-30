<script lang="ts">
  import StavSlovo from './StavSlovo.svelte'
  import Znak from './Znak.svelte'
  import { prikaz, type Nastavenia } from './most'
  import { hlaska, okno, urob } from './stav.svelte'
  let n: Nastavenia | null = $state.raw(null), velkost = $state(''), chyba = $state('')
  let adresa = $state(''), token = $state(''), tmdb = $state(''), limit = $state(''), overuje = $state(false)
  let poleLimitu: HTMLInputElement | undefined = $state()
  async function nacitaj() {
    try { n = await prikaz<Nastavenia>('nastavenia'); adresa = n.sledovanie.adresa ?? ''; chyba = '' } catch (e) { chyba = (e as Error).message }
  }
  $effect(() => { void nacitaj().then(async () => { velkost = await prikaz<string>('velkost').catch(() => '') }) })
  async function uloz() {
    overuje = true
    const v = await urob<Nastavenia>('sledovanie', { adresa, token, tmdb }, 'Uložené, služba odpovedá.')
    overuje = false
    if (v) { n = v; adresa = v.sledovanie.adresa ?? ''; token = tmdb = '' }
  }
  async function odober() { const v = await urob<Nastavenia>('sledovanie_odober', {}, 'Nastavenie služby je odobrané.'); if (v) { n = v; adresa = token = tmdb = '' } }
  async function ulozLimit() {
    const v = await urob<string[]>('limit', { n: limit.replace('%', '').trim() }, 'Uložené.')
    if (v && n) { n = { ...n, limity: v }; limit = '' } else poleLimitu?.focus()
  }
  async function zmen() { await urob('priecinok'); void nacitaj() }
  /* starší zberač povel nepozná, len by sa nič nestalo */
  const ukonci = () => { if (n?.zberac.rozumie) void urob('ukonci'); else hlaska('Tento zberač je staršej verzie. Ukončíš ho pravým tlačidlom na jeho znaku pri hodinách.') }
</script>

<div class="stranka">
  <div class="hlava"><h1 tabindex="-1">Nastavenia</h1></div>
  {#if chyba}<div class="oznam" role="alert"><Znak meno="pozor" /><p><b>{chyba}</b> Zberač na tomto počítači zrejme ešte nebol spustený.</p></div>{/if}
  {#if n}
    <div class="dve"><div class="stlpec">
      <div class="karta"><h2>Sledovanie pozretého</h2><p style="color:var(--text-2);margin-bottom:12px">Krabičky si cez zberač pamätajú, čo si už videl a kde si skončil. Údaje ostávajú u teba doma.</p>
        <form class="stlpec" style="gap:12px" onsubmit={(e) => { e.preventDefault(); void uloz() }}>
          <label class="p">Adresa služby<span class="pole"><input bind:value={adresa} placeholder="napríklad https://sluzba.example" aria-label="Adresa služby" autocomplete="off" spellcheck="false" /></span></label>
          <label class="p">Prístupový kľúč<span class="pole"><input type="password" bind:value={token} placeholder={n.sledovanie.nastavena ? 'uložený – vlož nový, len ak ho meníš' : 'vlož kľúč zo služby'} aria-label="Prístupový kľúč" autocomplete="off" /></span></label>
          <label class="p">Kľúč databázy filmov (nepovinný)<span class="pole"><input type="password" bind:value={tmdb} placeholder={n.sledovanie.tmdb ? 'uložený – vlož nový, len ak ho meníš' : 'pre plagáty a popisy filmov'} aria-label="Kľúč databázy filmov" autocomplete="off" /></span></label>
          <div class="riadok"><button class="tl hlavne" disabled={overuje}>{overuje ? 'Overujem…' : 'Overiť a uložiť'}</button><button type="button" class="tl tiche" disabled={overuje || !n.sledovanie.nastavena} onclick={odober}>Odobrať službu</button>{#if n.sledovanie.nastavena}<StavSlovo znak="ok" text="Služba je nastavená" />{:else}<StavSlovo znak="info" text="Služba nie je nastavená" />{/if}</div>
        </form></div>
    </div><div class="stlpec">
      <div class="karta"><h2>Priečinok meraní</h2><p class="cisla" style="margin-bottom:12px;overflow-wrap:anywhere">{n.priecinok} <span class="tlmene">{velkost ? `· ${velkost} ` : ''}{n.volne ? `· voľných ${n.volne}` : ''}</span></p><div class="riadok"><button class="tl" onclick={() => urob('otvor', { co: 'merania' })}><Znak meno="priecinok" />Otvoriť</button><button class="tl tiche" onclick={zmen}>Zmeniť…</button></div><p class="pozn">V priečinku zberu meraní sa nikdy nič nemaže.</p></div>
      <div class="karta"><h2>Počasie</h2>{#if n.obec}<p style="color:var(--text-2)">Pre obec <b style="color:var(--text)">{n.obec}</b> (presnosť asi 10 km). Sťahuje ho server zberača päťkrát denne zo služby Open-Meteo.</p>{:else}<p class="tlmene">Obec zatiaľ nie je známa. Keď ju nastavíš na krabičke, počasie sa začne sťahovať samo.</p>{/if}</div>
      <div class="karta"><h2>Zápisník týždenného limitu</h2><p style="color:var(--text-2);margin-bottom:12px">Ručná poznámka pre vývoj. Ostáva len na tomto počítači.</p><form class="riadok" onsubmit={(e) => { e.preventDefault(); void ulozLimit() }}><label class="pole" style="width:120px"><input bind:this={poleLimitu} bind:value={limit} inputmode="numeric" aria-label="Týždenná spotreba v percentách" placeholder="0 – 100" /><span>%</span></label><button class="tl">Uložiť</button></form>
        {#if n.limity.length}<ul class="cisla tlmene male" style="margin-top:12px;display:grid;gap:3px">{#each n.limity as l, i (i)}<li>{l}</li>{/each}</ul>{/if}</div>
      <div class="karta"><h2>Zberač</h2><p style="color:var(--text-2);margin-bottom:12px">Zatvorením okna zberač nekončí, beží ďalej pri hodinách. Ukončiť ho treba len výnimočne – krabičky potom nemajú kam posielať údaje, ak nebeží ani server.</p>{#if n.zberac.bezi}<button class="tl" onclick={ukonci}>Ukončiť zberač…</button>{:else}<StavSlovo znak="info" text="Zberač teraz nebeží" />{/if}</div>
    </div></div>
  {/if}
</div>
