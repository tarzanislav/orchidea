<script lang="ts">
  /* Filmy alebo seriály z IPTV: stránka je tá istá ako v návrhu, len tituly sú skutočné a chodia po stranách. */
  import { onMount, tick, untrack } from 'svelte'
  import Mriezka from '../komponenty/Mriezka.svelte'
  import Pismena from '../komponenty/Pismena.svelte'
  import Pokracovat from '../komponenty/Pokracovat.svelte'
  import PrazdneMiesto from '../komponenty/PrazdneMiesto.svelte'
  import Vyber from '../komponenty/Vyber.svelte'
  import { plynule } from '../lib/prechod'
  import { RADENIE } from '../lib/radenie'
  import { hra, hrajTitul } from './hra.svelte'
  import type { DruhVod, VodTitul } from './most'
  import { app, oznam } from './stav.svelte'
  import Titul from './Titul.svelte'
  import TitulKarta from './TitulKarta.svelte'
  import { mojeTituly, nacitajKategorie, nacitajRozpozerane, obnovVidene, plagaty, titulNa, ukaz, vod, vyberKategoriu, vyberZ, znovaPlagaty } from './vod.svelte'
  let { druh }: { druh: DruhVod } = $props()
  const k = $derived(vod[druh])
  const film = $derived(druh === 'film')
  const vsetko = $derived(!k.hladat.trim() && !k.moje && !k.kategoria)
  const nadpis = $derived(k.hladat.trim() ? `Nájdené pre „${k.hladat.trim()}“` : ((k.moje ? mojeTituly(druh).find(([id]) => id === k.moje)?.[1] : k.kategorie?.kategorie.find((x) => x.id === k.kategoria)?.meno) ?? (film ? 'Filmy' : 'Seriály')))
  const rozpozerane = $derived(vsetko ? k.rozpozerane : [])
  let mriezka: Mriezka | undefined = $state()
  let koren: HTMLElement | undefined = $state()
  let plocha: HTMLElement | undefined
  let rozsah = $state<[number, number]>([0, 0])
  let prelet = $state('')
  /* Pri rýchlom posune sa plagáty pýtajú, až keď sa zoznam na chvíľu zastaví. */
  $effect(() => {
    const [od, po] = rozsah
    const z = [...rozpozerane, ...Array.from({ length: po - od }, (_, i) => titulNa(druh, od + i))].filter((t) => t?.plagat).map((t) => t!.kluc)
    void app.stahovanie
    const c = setTimeout(() => void plagaty(z), 120)
    return () => clearTimeout(c)
  })
  /* Zmenu v programe spozná podľa toho, čo je vo fronte a čo sa sťahuje, nie podľa percent. */
  const odtlacok = $derived(JSON.stringify([app.stahovanie?.navrh.map((p) => p.kluc), app.stahovanie?.ulohy.map((u) => [u.id, u.stav]), hra.zmena]))
  let stary = ''
  $effect(() => {
    void app.stahovanie
    const o = odtlacok
    untrack(() => {
      znovaPlagaty()
      if (k.nacitava || k.kategorie?.nacitava || (stary && o !== stary)) void obnovVidene(druh, ...rozsah)
      stary = o
    })
  })
  /* Nový výber začína hore. */
  let vyber = ''
  $effect(() => {
    const v = JSON.stringify([k.kategoria, k.moje, k.hladat, k.radenie])
    if (vyber && v !== vyber) plocha?.scrollTo(0, 0)
    vyber = v
  })
  onMount(() => {
    plocha = koren?.closest<HTMLElement>('.posuv') ?? undefined
    if (!k.kategorie) void nacitajKategorie(druh).then(() => nacitajRozpozerane(druh))
    if (k.celkom === null) vyberZ(druh, {})
    if (!app.titul) void naMiesto()
    const posun = () => { if (!app.titul && k.celkom) k.posun = plocha!.scrollTop }
    plocha?.addEventListener('scroll', posun, { passive: true })
    return () => plocha?.removeEventListener('scroll', posun)
  })
  /** Vráti zoznam presne tam, kde bol. */
  async function naMiesto() { const y = k.posun; await tick(); plocha?.scrollTo(0, y); mriezka?.zmeraj(); await tick() }
  const otvor = (t: VodTitul) => {
    const y = plocha?.scrollTop ?? 0
    prelet = t.kluc
    plynule(async () => { await tick(); prelet = ''; k.posun = y; app.titul = t; await tick(); plocha?.scrollTo(0, 0) })
  }
  function spat() {
    const kluc = app.titul?.kluc
    plynule(async () => { app.titul = null; await naMiesto(); document.getElementById(`t-${kluc}`)?.focus({ preventScroll: true }) })
  }
  const cislo = (n: number) => n.toLocaleString('sk')
</script>

<div bind:this={koren}>
  {#if app.titul}{#key app.titul.kluc}<Titul zaklad={app.titul} {spat} />{/key}
  {:else}
    <div class="stranka" class:s-pismenami={k.pismena.length > 1}>
      <div class="hlava"><h1>{nadpis}</h1><span class="tlmene cisla">{k.celkom !== null && !k.nacitava ? cislo(k.celkom) : ''}</span><span class="volno"></span>
        <Vyber nazov="Zoradiť" popis={false} vpravo moznosti={RADENIE} vybrane={[k.radenie]} zmen={(v) => vyberZ(druh, { radenie: v[0]! })} /></div>
      {#if k.celkom}
        {#if rozpozerane.length}
          <Pokracovat hra tituly={rozpozerane.map((t) => ({ id: t.kluc, nazov: t.nazov, pod: `zostáva ${Math.max(1, Math.round((1 - (t.rozpozerane ?? 0)) * 100))} %`, podiel: t.rozpozerane ?? 0 }))} otvor={(i) => { const t = rozpozerane[i]!; hrajTitul(t).then((ano) => { if (!ano) otvor(t) }, (e: Error) => oznam(e.message)) }}>{#snippet obraz(i: number)}{@const p = vod.plagaty[rozpozerane[i]!.kluc]}{#if p}<img src={p} alt="" />{/if}{/snippet}</Pokracovat>
          <h2>Všetky {film ? 'filmy' : 'seriály'}</h2>
        {/if}
        <Mriezka pocet={k.celkom} bind:this={mriezka} vidno={(od, po) => { rozsah = [od, po]; ukaz(druh, od, po) }}>{#snippet prvok(i: number)}{@const t = titulNa(druh, i)}{#if t}<TitulKarta {t} prelet={prelet === t.kluc} otvor={() => otvor(t)} />{:else}<span class="caka"></span>{/if}{/snippet}</Mriezka>
        {#if k.pismena.length > 1}<Pismena pismena={k.pismena.map((p) => p[0])} skoc={(_, i) => mriezka?.skoc(k.pismena[i]![1])} />{/if}
      {:else if app.stav?.bez_spojenia}<PrazdneMiesto ikona="pozor" kresba="bez-internetu" nadpis="Server neodpovedá" text="Skontroluj internet, skúšam sa pripojiť znova." />
      {:else if k.chyba}<PrazdneMiesto ikona="pozor" kresba="bez-internetu" nadpis={film ? 'Filmy sa nenačítali' : 'Seriály sa nenačítali'} text={k.chyba}><button class="tl" onclick={() => { void nacitajKategorie(druh, true); vyberZ(druh, {}, true) }}>Skúsiť znova</button></PrazdneMiesto>
      {:else if k.celkom === null || k.nacitava}<PrazdneMiesto ikona="film" kresba="nacitavam-program" nadpis={`Načítavam ${film ? 'filmy' : 'seriály'} …`} caka />
      {:else if k.hladat.trim()}<PrazdneMiesto ikona="hladat" kresba="nic-sa-nenaslo" nadpis={`Taký ${film ? 'film' : 'seriál'} tu nie je`} text="Skús kratšie slovo."><button class="tl" onclick={() => vyberKategoriu(druh, {})}>Zobraziť všetko</button></PrazdneMiesto>
      {:else}<PrazdneMiesto ikona="hviezda" kresba="prazdny-stol" nadpis="Tu zatiaľ nič nie je">{#if !vsetko}<button class="tl" onclick={() => vyberKategoriu(druh, {})}>Zobraziť všetko</button>{/if}</PrazdneMiesto>{/if}
    </div>
  {/if}
</div>

<style>
  .hlava { margin-bottom: 14px; } h2 { margin: 0 0 12px; } .s-pismenami { padding-right: 56px; }
  .caka { display: block; aspect-ratio: 2 / 3; border-radius: var(--r-stred); background: var(--plocha-2); }
  @media (max-width: 640px) { .s-pismenami { padding-right: 16px; } }
</style>
