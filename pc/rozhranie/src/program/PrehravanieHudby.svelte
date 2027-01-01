<script lang="ts">
  import { onMount } from 'svelte'
  import Ikona from '../komponenty/Ikona.svelte'
  import RadOkno from '../komponenty/lyra/RadOkno.svelte'
  import TlacidloRadu from '../komponenty/lyra/TlacidloRadu.svelte'
  import Vizualizer from '../komponenty/lyra/Vizualizer.svelte'
  import ZvukHudby from '../komponenty/lyra/ZvukHudby.svelte'
  import ListaPrehravaca from '../komponenty/prehravac/ListaPrehravaca.svelte'
  import Ovladanie from '../komponenty/prehravac/Ovladanie.svelte'
  import type { Bocne, ModelPrehravaca } from '../komponenty/prehravac/prehravac'
  import { hra } from './hra.svelte'
  import { karty } from './kostra.svelte'
  import LyRad from './LyRad.svelte'
  import { ly, obalSkladby, obaly, oblubene, prepniOblubene, rad } from './ly.svelte'
  import { naVizualizer, prikaz } from './most'
  import { okno } from './okno.svelte'
  import { app, obnov, odtien } from './stav.svelte'
  /* Hudba a rádio v lište dole aj cez celé okno. Ovládanie je to isté ako pri filme, obraz nahradí obal. */
  let { m, lista, kluda = $bindable(false) }: { m: ModelPrehravaca; lista: boolean; kluda?: boolean } = $props()
  const h = $derived(ly.hra), skladba = $derived(h?.skladba ?? null), radio = $derived(h?.radio ?? null), jeRadio = $derived(hra.s?.co?.druh === 'radio')
  const ako = $derived(rad.h && !lista ? rad.h : h)
  /* Nová skladba: čo o nej LÝRA vie, sa spýta hneď, nie až pri najbližšej udalosti. */
  $effect(() => { void ly.kluc; if (lista) void ly.nacitajHru().catch(() => {}) })
  $effect(() => { const a = skladba?.obal ? skladba.album_kluc : ''; if (lista) obaly.ukaz({ obal: a ? [a] : [], ...(app.velky && a ? { velky: [a] } : {}) }, 'hra') })
  const vec = $derived(skladba ? { kluc: skladba.kluc, ano: skladba.oblubena } : radio ? { kluc: radio.kluc, ano: radio.oblubene } : null), jeOblubena = $derived(!!vec && oblubene(vec.kluc, vec.ano))
  const ton = $derived(radio ? radio.farba : `oklch(46% 0.11 ${odtien(skladba?.album ?? '')})`)
  const opakovat = $derived(!ako || ako.opakovat === 'nie' ? '' : ako.opakovat)

  /* ---- vizualizér: program ho počíta, len kým ho je naozaj vidieť; bez pohybu myši po desiatich minútach zhasne ---- */
  const ZHASNE = 600000
  let hodnoty = $state.raw<number[] | null>(null), vidno = $state(document.visibilityState === 'visible'), zhasnuty = $state(false), casovac: ReturnType<typeof setTimeout> | undefined
  const chce = $derived(!lista && app.velky && !!ly.zvuk?.vizualizer), viz = $derived(chce && hra.bezi && vidno && !zhasnuty)
  const ziv = () => { if (lista) return; zhasnuty = false; clearTimeout(casovac); casovac = setTimeout(() => (zhasnuty = true), ZHASNE) }
  const poslat = (ano: boolean) => void prikaz('ly_vizualizer', { ano }).catch(() => {})
  $effect(() => { if (!viz) return; poslat(true); return () => { poslat(false); hodnoty = null } })
  onMount(() => {
    if (lista) return
    void ly.nacitajZvuk()
    ziv()
    naVizualizer((v) => (hodnoty = v))
    return () => { clearTimeout(casovac); naVizualizer(() => {}) }
  })
  const ZVUK = [['vyrovnat', 'Vyrovnať hlasitosť', 'Všetko znie rovnako nahlas'], ['ladenie', 'Ladenie 432 Hz', 'Všetko znie o kúsok nižšie'], ['vizualizer', 'Vizualizér', 'Pohyb v rytme, po 10 minútach zhasne']] as const
  const riadky = $derived<[string, string][]>([['Nameraný tón A', h?.ton_a ? `${h.ton_a.toLocaleString('sk', { minimumFractionDigits: 1, maximumFractionDigits: 1 })} Hz` : 'meria sa …'], ...((skladba?.kvalita || radio?.kvalita ? [['Kvalita', skladba?.kvalita || radio!.kvalita]] : []) as [string, string][])])
  const otvorRad = () => { app.radVidno = !app.radVidno; if (app.radVidno) void obnov() }
</script>

<svelte:document onvisibilitychange={() => (vidno = document.visibilityState === 'visible')} />
<svelte:window onmousemove={ziv} onkeydown={ziv} onpagehide={() => { if (viz) poslat(false) }} />

{#snippet obal()}{@const o = obalSkladby(skladba ?? undefined)}{#if o}<img src={o} alt="" />{:else}<i style:background={ton} class="farba"><Ikona meno={jeRadio ? 'radio' : 'hudba'} v={24} /></i>{/if}{/snippet}
{#snippet pred(velke: boolean)}{#if !jeRadio}<TlacidloRadu co="nahodne" {velke} je={ako?.nahodne ? 'ano' : ''} klik={rad.nahodne} />{/if}{/snippet}
{#snippet po(velke: boolean)}{#if !jeRadio}<TlacidloRadu co="opakovat" {velke} je={opakovat} klik={rad.opakovat} />{/if}{/snippet}

{#if lista}
  {#if !app.velky}
    <ListaPrehravaca {m} {obal} zvacsi={hra.zvacsi} zavri={() => { app.radVidno = false; hra.zavri() }}>
      {#snippet stredPred()}{@render pred(false)}{/snippet}{#snippet stredPo()}{@render po(false)}{/snippet}
      {#snippet navyse()}{#if !jeRadio}<button class="tl tiche ikona" data-rad aria-expanded={app.radVidno} aria-pressed={app.radVidno} onclick={otvorRad} aria-label="Rad skladieb" title="Rad skladieb"><Ikona meno="zoznam" /></button>{/if}{/snippet}
    </ListaPrehravaca>
    {#if app.radVidno && !jeRadio}<RadOkno zavri={() => (app.radVidno = false)}><LyRad /></RadOkno>{/if}
  {/if}
{:else if app.velky}
  {#snippet pozadie()}{#if chce}<Vizualizer stoji={!viz} {hodnoty} />{/if}{/snippet}
  {#snippet platno()}{@const o = skladba?.obal ? (obaly.daj('velky', skladba.album_kluc) ?? obaly.daj('obal', skladba.album_kluc)) : undefined}{#if o}<img src={o} alt="" />{:else}<span class="logo" style:background={ton}><Ikona meno={jeRadio ? 'radio' : 'hudba'} v={120} /></span>{/if}{/snippet}
  {#snippet vpravo(panel: (x: Bocne) => void)}
    {#if vec}<button class="tl tiche ikona velke" aria-pressed={jeOblubena} onclick={() => prepniOblubene(vec.kluc, vec.ano)} aria-label="Obľúbené" title={jeOblubena ? 'Odobrať z obľúbených' : 'Pridať k obľúbeným'}><Ikona meno={jeOblubena ? 'plna' : 'hviezda'} v={23} /></button>{/if}
    {#if !jeRadio}<button class="tl tiche ikona velke" aria-expanded={hra.bocne === 'zoznam'} onclick={() => panel('zoznam')} aria-label="Rad skladieb" title="Rad skladieb (Z)"><Ikona meno="zoznam" v={23} /></button>{/if}
    <button class="tl tiche ikona velke" aria-expanded={hra.bocne === 'nastavenia'} onclick={() => panel('nastavenia')} aria-label="Zvuk" title="Zvuk"><Ikona meno="nastavenia" v={23} /></button>
  {/snippet}
  {#snippet panel(b: Bocne)}{#if b === 'zoznam'}<LyRad />{:else if ly.zvuk}{@const z = ly.zvuk}<ZvukHudby prepinace={ZVUK.map(([id, nazov, opis]) => ({ id, nazov, opis, je: z[id], zmen: (ano) => void ly.nacitajZvuk({ [id]: ano }) }))} {riadky} />{/if}{/snippet}
  <Ovladanie {m} bind:bocne={hra.bocne} bind:kluda hudba {ton} karty={karty()} {okno} {pozadie} {platno} {panel} {vpravo}>{#snippet stredPred()}{@render pred(true)}{/snippet}{#snippet stredPo()}{@render po(true)}{/snippet}</Ovladanie>
{/if}

<style>
  .farba { color: #fff; } .logo { display: grid; place-items: center; height: 100%; color: #fff; } img { display: block; width: 100%; height: 100%; object-fit: cover; }
</style>
