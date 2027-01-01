<script lang="ts">
  /* Filmy, Seriály, Náhodný výber, Rozpozerané, Obľúbené a Chcem vidieť v Kinovni: vzhľad je ten istý ako v návrhu. */
  import Ikona from '../komponenty/Ikona.svelte'
  import Filtre, { ZIADNE } from '../komponenty/kinovna/Filtre.svelte'
  import Mriezka from '../komponenty/Mriezka.svelte'
  import Pismena from '../komponenty/Pismena.svelte'
  import PrazdneMiesto from '../komponenty/PrazdneMiesto.svelte'
  import Vyber from '../komponenty/Vyber.svelte'
  import { RADENIE } from '../lib/radenie'
  import { S } from '../lib/slovnik'
  import { kn, obrazky, titulKn } from './kn.svelte'
  import KnKarta from './KnKarta.svelte'
  import KnStranka from './KnStranka.svelte'
  import { filtre, moznosti, nahodny, strany, ulozFiltre, type StranaKnTitulov } from './knStrany.svelte'
  import type { KnTitul } from './most'
  import { app } from './stav.svelte'
  let { co }: { co: StranaKnTitulov | 'knnahodny' } = $props()
  const NADPIS = { knfilmy: 'Filmy', knserialy: 'Seriály', knnahodny: 'Náhodný výber', knrozpozerane: 'Rozpozerané', knoblubene: 'Obľúbené', knchcem: 'Chcem vidieť' }
  const PRAZDNE: Partial<Record<typeof co, string>> = { knrozpozerane: 'Film alebo seriál, ktorý nedopozeráš, nájdeš tu.', knoblubene: 'Pri filme alebo seriáli klikni na hviezdičku a nájdeš ho tu.', knchcem: 'Pri filme alebo seriáli klikni na záložku a nájdeš ho tu.' }
  // svelte-ignore state_referenced_locally – stránka sa pri zmene výberu vytvorí nanovo
  const k = co === 'knnahodny' ? null : strany[co], s = k ?? nahodny
  const pocet = $derived(k ? k.celkom : (nahodny.polozky?.length ?? null))
  const na = (i: number) => (k ? k.na(i) : nahodny.polozky?.[i])
  const pismena = $derived(k?.pismena ?? [])
  const m = $derived(moznosti(s.kategorie))
  const filtrovane = $derived(Object.values(s.f).some((x) => x.length))
  let mriezka: Mriezka | undefined = $state(), rozsah = $state<[number, number]>([0, 0])
  $effect(() => { if (!app.titul) obrazky.ukaz({ plagat: Array.from({ length: rozsah[1] - rozsah[0] }, (_, i) => na(rozsah[0] + i)).filter((t) => t && (t.plagat || t.serial)).map((t) => titulKn(t!).kluc) }) })
  /* Nový výber začína hore. */
  let koren: HTMLElement | undefined = $state()
  const hore = () => koren?.closest('.posuv')?.scrollTo(0, 0)
  const cislo = (n: number) => n.toLocaleString('sk')
</script>

<KnStranka {s}>{#snippet children(strana, otvor)}
  <div class="stranka" class:s-pismenami={pismena.length > 1} bind:this={koren}>
    <div class="hlava"><h1>{NADPIS[co]}</h1><span class="tlmene cisla">{k && pocet !== null && !k.nacitava ? cislo(pocet) : ''}</span><span class="volno"></span>
      {#if k}<Vyber nazov="Zoradiť" popis={false} vpravo moznosti={RADENIE} vybrane={[k.radenie]} zmen={(v) => { k.zorad(v[0]!); hore() }} />
      {:else}<button class="tl hlavne" onclick={nahodny.losuj}><Ikona meno="kocka" v={18} />Ďalšie návrhy</button>{/if}</div>
    <Filtre f={s.f} moznosti={m} zmen={(f) => { s.filtruj(f); hore() }} ulozene={filtre.ulozene} uloz={ulozFiltre} pocet={k ? undefined : { n: nahodny.pocet, zmen: (n) => (nahodny.pocet = n) }} />
    {#if pocet}
      <Mriezka {pocet} bind:this={mriezka} vidno={(od, po) => { rozsah = [od, po]; k?.vidno(od, po) }}>{#snippet prvok(i: number)}{@const t = na(i)}{#if t}<KnKarta {t} prelet={strana.prelet === t.kluc} otvor={() => otvor(t)} />{:else}<span class="caka"></span>{/if}{/snippet}</Mriezka>
      {#if !k}<p class="pata"><button class="tl" onclick={() => otvor(nahodny.polozky![Math.floor(Math.random() * pocet)] as KnTitul)}>Vybrať náhodný titul</button></p>{/if}
      {#if pismena.length > 1}<Pismena pismena={pismena.map((p) => p[0])} skoc={(_, i) => mriezka?.skoc(pismena[i]![1])} />{/if}
    {:else if s.chyba}<PrazdneMiesto ikona="pozor" kresba="bez-internetu" nadpis="Tituly sa nenačítali" text={s.chyba}><button class="tl" onclick={() => (k ? k.obnov(true) : nahodny.losuj())}>Skúsiť znova</button></PrazdneMiesto>
    {:else if pocet === null || s.nacitava || kn.stav?.nacitava}<PrazdneMiesto ikona="film" kresba="nacitavam-program" nadpis="Načítavam knižnicu …" caka text={kn.stav && kn.stav.filmov + kn.stav.serialov ? `Zatiaľ ${cislo(kn.stav.filmov + kn.stav.serialov)} titulov.` : ''} />
    {:else if filtrovane}<PrazdneMiesto ikona="filter" nadpis="Takému výberu nič nezodpovedá" text="Skús ubrať niektorý filter."><button class="tl" onclick={() => s.filtruj(ZIADNE())}>{S.vsetko}</button></PrazdneMiesto>
    {:else}<PrazdneMiesto ikona={co === 'knchcem' ? 'zalozka' : 'hviezda'} kresba="prazdny-stol" nadpis="Tu zatiaľ nič nie je" text={PRAZDNE[co] ?? ''} />{/if}
  </div>
{/snippet}</KnStranka>

<style>
  .hlava { margin-bottom: 14px; } .s-pismenami { padding-right: 56px; } .pata { margin-top: 26px; }
  .caka { display: block; aspect-ratio: 2 / 3; border-radius: var(--r-stred); background: var(--plocha-2); }
  @media (max-width: 640px) { .s-pismenami { padding-right: 16px; } }
</style>
