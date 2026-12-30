<script lang="ts">
  import { tick } from 'svelte'
  import Okna from '../komponenty/Okna.svelte'
  import { chytOkno } from '../komponenty/kostra'
  import { okno as ram } from '../program/okno.svelte'
  import Aktualizacie from './Aktualizacie.svelte'
  import Dennik from './Dennik.svelte'
  import Export from './Export.svelte'
  import Grafy from './Grafy.svelte'
  import Krabicka from './Krabicka.svelte'
  import KvetStavu from './KvetStavu.svelte'
  import Merania from './Merania.svelte'
  import Nastavenia from './Nastavenia.svelte'
  import Prehlad from './Prehlad.svelte'
  import Znak from './Znak.svelte'
  import { STRANY, chod, obnovuj, okno, prepniRezim } from './stav.svelte'
  let main: HTMLElement | undefined = $state(), tlacidloExportu: HTMLElement | undefined = $state()
  /** Prvé čítanie veľkého priečinka chvíľu trvá; krátke sa neohlasuje. */
  let dlho = $state(false)
  const n = $derived(okno.nacitane), stav = $derived(okno.stav)
  const miesto = $derived(n ? `${n.strana}-${n.kr}` : '')
  const oStrane = (id: string) => okno.strana === id || (okno.strana === 'krabicka' && okno.odkial === id)

  $effect(() => { document.documentElement.dataset.rezim = okno.noc ? 'noc' : 'den' })
  $effect(obnovuj)
  $effect(() => { const c = setTimeout(() => (dlho = true), 400); return () => clearTimeout(c) })
  /* nová stránka začína hore a čítačka obrazovky povie jej nadpis */
  $effect(() => {
    if (!miesto) return
    void tick().then(() => { if (main) main.scrollTop = 0; main?.querySelector('h1')?.focus({ preventScroll: true }) })
  })
  function zavriExport() { okno.exportuje = false; void tick().then(() => tlacidloExportu?.focus()) }
  function klaves(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      if (okno.exportuje) zavriExport()
      else if (okno.strana === 'krabicka' && !(e.target as HTMLElement).closest?.('.graf')) chod(okno.odkial)
    } else if (e.ctrlKey && !e.altKey && e.key >= '1' && e.key <= '5' && !okno.exportuje) {
      chod(STRANY[+e.key - 1][0])
      e.preventDefault()
    }
  }
</script>

<svelte:window onkeydown={klaves} />

<div class="okno" inert={okno.exportuje}>
  <!-- svelte-ignore a11y_no_static_element_interactions – presúvanie okna; to isté robia klávesy Windows a šípky -->
  <header onmousedown={(e) => chytOkno(ram, e)}>
    <div class="znacka"><KvetStavu stavy={['ok', 'ok', 'ok', 'ok', 'ok']} v={30} /><b><span>ORCHIDEA</span><small>Zberač</small></b></div>
    <nav class="karty" aria-label="Časti okna">
      {#each STRANY as [id, text], i (id)}
        <button aria-current={oStrane(id) ? 'page' : undefined} title="{text} (Ctrl+{i + 1})" onclick={() => chod(id)}><Znak meno={id} />{text}{#if id === 'prehlad' && stav?.treba}<em aria-label="treba urobiť: {stav.treba}">{stav.treba}</em>{/if}</button>
      {/each}
    </nav>
    <span></span>
    <div class="vpravo">
      <button class="tl tiche" bind:this={tlacidloExportu} onclick={() => (okno.exportuje = true)} title="Exportovať merania do súboru"><Znak meno="export" />Exportovať</button>
      <button class="tl tiche ikona" aria-current={okno.strana === 'nastavenia' ? 'page' : undefined} onclick={() => chod('nastavenia')} title="Nastavenia" aria-label="Nastavenia"><Znak meno="nastavenia" /></button>
      <button class="tl tiche ikona" onclick={prepniRezim} title={okno.noc ? 'Svetlý vzhľad' : 'Tmavý vzhľad'} aria-label={okno.noc ? 'Svetlý vzhľad' : 'Tmavý vzhľad'}><Znak meno={okno.noc ? 'slnko' : 'mesiac'} /></button>
      <Okna okno={ram} />
    </div>
  </header>
  <div></div>
  <main bind:this={main}>
    {#if okno.chyba}<div class="stranka" style="padding-bottom:0"><div class="oznam" role="alert"><Znak meno="pozor" /><p><b>Údaje sa nepodarilo prečítať.</b> {okno.chyba}</p></div></div>{/if}
    {#if n?.strana === 'prehlad'}<Prehlad obsah={n.obsah} />
    {:else if n?.strana === 'merania'}<Merania obsah={n.obsah} />
    {:else if n?.strana === 'grafy'}<Grafy obsah={n.obsah} />
    {:else if n?.strana === 'aktualizacie'}<Aktualizacie obsah={n.obsah} />
    {:else if n?.strana === 'dennik'}<Dennik obsah={n.obsah} />
    {:else if n?.strana === 'krabicka'}{#key n.kr}<Krabicka obsah={n.obsah} />{/key}
    {:else if n?.strana === 'nastavenia'}<Nastavenia />
    {:else if dlho && !okno.chyba}<div class="prazdne" role="status"><KvetStavu stavy={[]} /><p>Čítam údaje zberača…</p></div>{/if}
  </main>
  <footer>
    {#if stav}<span class="bod" class:zly={!stav.spojenie.dobre}></span><span>{stav.spojenie.text}</span><span class="sirsie">· obnovené {stav.cas}</span>{/if}
  </footer>
</div>
{#if okno.exportuje}<Export zavri={zavriExport} />{/if}
{#if okno.hlaska}<div class="hlaska" role="status">{okno.hlaska}</div>{/if}
