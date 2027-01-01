<script lang="ts">
  /* Moje zoznamy v Kinovni: vlastné zoznamy diváka, rovnaké na krabičke aj v telefóne. */
  import { untrack } from 'svelte'
  import Ikona from '../komponenty/Ikona.svelte'
  import MojeZoznamy from '../komponenty/kinovna/MojeZoznamy.svelte'
  import Mriezka from '../komponenty/Mriezka.svelte'
  import PrazdneMiesto from '../komponenty/PrazdneMiesto.svelte'
  import { S } from '../lib/slovnik'
  import { obrazky, titulKn } from './kn.svelte'
  import KnKarta from './KnKarta.svelte'
  import KnStranka from './KnStranka.svelte'
  import { zoznamy } from './knStrany.svelte'
  import { app, obnov, odtien, oznam } from './stav.svelte'
  const pocet = (n: number) => `${n} ${n === 1 ? 'titul' : n > 1 && n < 5 ? 'tituly' : 'titulov'}`
  const je = $derived(app.knZoznam && zoznamy.vlastne.find((z) => z.id === app.knZoznam!.id)), o = $derived(app.knZoznam ? zoznamy.obsah : undefined)
  let rozsah = $state<[number, number]>([0, 0]), maze = $state(false)
  $effect(() => { if (!app.titul) obrazky.ukaz({ plagat: (o ? Array.from({ length: rozsah[1] - rozsah[0] }, (_, i) => o.na(rozsah[0] + i)) : Object.values(zoznamy.kopy).flat()).filter((t) => t && (t.plagat || t.serial)).map((t) => titulKn(t!).kluc) }) })
  /* Nový zoznam, ktorý medzitým zmizol (zmazaný na inom zariadení), zavrie aj jeho stránku. */
  $effect(() => { if (app.knZoznam && zoznamy.vsetky && !zoznamy.nacitava && !je) untrack(() => zavri()) })
  function otvor(id: string) { const z = zoznamy.vlastne.find((x) => x.id === id)!; zoznamy.otvor(id); rozsah = [0, 0]; app.knZoznam = { id, nazov: z.nazov }; zoznamy.zastaralo(); void obnov() }
  function zavri() { maze = false; app.knZoznam = null; zoznamy.zastaralo(); void obnov() }
  async function vytvor(nazov: string) {
    if (zoznamy.vlastne.some((z) => z.nazov.toLowerCase() === nazov.toLowerCase())) return oznam(`Zoznam ${nazov} už máš`)
    if (await zoznamy.uprav('novy', { nazov })) oznam(`Zoznam ${nazov} je vytvorený`)
  }
  async function zmaz() { const z = app.knZoznam!; maze = false; if (await zoznamy.uprav('zmaz', { id: z.id })) { zavri(); oznam(`Zoznam ${z.nazov} je zmazaný`) } }
</script>

<svelte:window onkeydown={(e) => { if (e.key === 'Escape' && app.knZoznam && !app.titul && !app.velky && !e.defaultPrevented) zavri() }} />

{#snippet kopa(id: string, i: number)}{@const t = zoznamy.kopy[id]![i]!}{@const p = obrazky.plagat[titulKn(t).kluc]}{#if p}<img src={p} alt="" />{:else}<i class="bez" style:--h={odtien(t.nazov)}></i>{/if}{/snippet}
{#snippet stav()}
  {#if zoznamy.chyba}<PrazdneMiesto ikona="pozor" kresba="bez-internetu" nadpis="Zoznamy sa nenačítali" text={zoznamy.chyba}><button class="tl" onclick={() => zoznamy.nacitaj(true)}>Skúsiť znova</button></PrazdneMiesto>
  {:else if !zoznamy.vsetky}<PrazdneMiesto ikona="zoznam" nadpis="Načítavam zoznamy …" caka />
  {:else if !zoznamy.vlastne.length}<PrazdneMiesto ikona="zoznam" kresba="prazdny-stol" nadpis="Zatiaľ nemáš žiadny zoznam" text="Vytvor si ho a pri filme alebo seriáli zvoľ Pridať do zoznamu." />{/if}
{/snippet}

<KnStranka s={zoznamy}>{#snippet children(strana, otvorTitul)}
  <div class="stranka">
    {#if app.knZoznam}
      <button class="tl spat" onclick={zavri}><Ikona meno="vlavo" v={18} />{S.spat}</button>
      <div class="hlava"><h1>{app.knZoznam.nazov}</h1><span class="tlmene cisla">{o?.celkom != null && !o.nacitava ? o.celkom : ''}</span><span class="volno"></span>
        {#if je?.smie_upravit && je.vlastny}{#if maze}<span class="tlmene">Zoznam sa zmaže aj na ostatných zariadeniach.</span><button class="tl hlavne" onclick={zmaz}>Áno, zmazať</button><button class="tl tiche" onclick={() => (maze = false)}>Nechať</button>{:else}<button class="tl tiche" onclick={() => (maze = true)}>Zmazať zoznam</button>{/if}{/if}</div>
      {#if o?.celkom}<Mriezka pocet={o.celkom} vidno={(od, po) => { rozsah = [od, po]; o.vidno(od, po) }}>{#snippet prvok(i: number)}{@const t = o.na(i)}{#if t}<KnKarta {t} prelet={strana.prelet === t.kluc} otvor={() => otvorTitul(t)} />{:else}<span class="caka"></span>{/if}{/snippet}</Mriezka>
      {:else if o?.chyba}<PrazdneMiesto ikona="pozor" kresba="bez-internetu" nadpis="Zoznam sa nenačítal" text={o.chyba}><button class="tl" onclick={() => o.obnov(true)}>Skúsiť znova</button></PrazdneMiesto>
      {:else if !o || o.celkom === null || o.nacitava}<PrazdneMiesto ikona="zoznam" nadpis="Načítavam zoznam …" caka />
      {:else}<PrazdneMiesto ikona="zoznam" kresba="prazdny-stol" nadpis="Zoznam je zatiaľ prázdny" text="Pri filme alebo seriáli zvoľ Pridať do zoznamu." />{/if}
    {:else}<MojeZoznamy zoznamy={zoznamy.vlastne.map((z) => ({ id: z.id, nazov: z.nazov, pod: z.pocet === null ? ' ' : pocet(z.pocet), obrazkov: zoznamy.kopy[z.id]?.length ?? 0 }))} {otvor} {vytvor} obraz={kopa} {stav} />{/if}
  </div>
{/snippet}</KnStranka>

<style>
  .spat { margin-bottom: 16px; } .caka { display: block; aspect-ratio: 2 / 3; border-radius: var(--r-stred); background: var(--plocha-2); }
  .bez { display: block; height: 100%; border-radius: 10px; background: linear-gradient(160deg, oklch(42% 0.05 var(--h)), oklch(27% 0.045 var(--h))); }
</style>
