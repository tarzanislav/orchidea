<script lang="ts">
  /* LÝRA: hudba v počítači a rádiá. Stránky sú tie isté ako v klikacom návrhu, skladby, albumy aj rad dodáva motor. */
  import { tick, untrack } from 'svelte'
  import Ikona from '../komponenty/Ikona.svelte'
  import AlbumHlavicka from '../komponenty/lyra/AlbumHlavicka.svelte'
  import InterpretK from '../komponenty/lyra/InterpretK.svelte'
  import InterpretMaly from '../komponenty/lyra/InterpretMaly.svelte'
  import NazovZoznamu from '../komponenty/lyra/NazovZoznamu.svelte'
  import ZoznamK from '../komponenty/lyra/ZoznamK.svelte'
  import Mriezka from '../komponenty/Mriezka.svelte'
  import Pismena from '../komponenty/Pismena.svelte'
  import PrazdneMiesto from '../komponenty/PrazdneMiesto.svelte'
  import Vyber from '../komponenty/Vyber.svelte'
  import { S } from '../lib/slovnik'
  import { ponuka } from '../lib/ukony.svelte'
  import { albumov, cesta, hrajVyber, ly, minuty, obaly, oblubene as jeOblubene, prepniOblubene, skladieb, zarad } from './ly.svelte'
  import LyAlbumy from './LyAlbumy.svelte'
  import LyRadia from './LyRadia.svelte'
  import LyRadioK from './LyRadioK.svelte'
  import { albumy, hladanieLy as h, interpreti, naposledy, oblubene, otvorene as o, skladby, zastaraloLy, zoznamy } from './lyStrany.svelte'
  import LyTabulka from './LyTabulka.svelte'
  import { novyZoznam, ponukaAlbumu, upravZoznam } from './lyUkony.svelte'
  import type { LyInterpret } from './most'
  import { app, chod, obnov, oznam, urob } from './stav.svelte'
  const RADENIE = [{ id: 'pridane', text: 'Pridané, od najnovších' }, { id: 'nazov', text: 'Názov, A – Ž' }, { id: 'interpret', text: 'Interpret, A – Ž' }, { id: 'rok', text: 'Rok, od najnovších' }]
  const cislo = (n: number | null) => (n === null ? '' : n.toLocaleString('sk'))
  let nove = $state(false), premen = $state(false), druh = $state('')
  let koren: HTMLElement | undefined = $state(), zoznamAlbumov: LyAlbumy | undefined = $state(), ludia: Mriezka | undefined = $state()
  /* Otvorenie albumu začína hore, návrat ide tam, odkiaľ sa odišlo. */
  $effect(() => { const n = koren; void [app.stranka, app.lyra]; if (n) untrack(() => { cesta.plocha = n.closest<HTMLElement>('.posuv') ?? undefined; nove = premen = false; zastaraloLy(); void obnov(); const y = cesta.ciel; void tick().then(() => { cesta.plocha?.scrollTo(0, y); cesta.plocha?.dispatchEvent(new Event('scroll')) }) }) })
  const s = $derived(app.stranka), x = $derived(app.lyra)
  const kn = $derived(ly.kniznica), cita = $derived(kn?.stav === 'cita')
  /** Albumy, Interpreti a Skladby bez priečinka nemajú čo ukázať; rádiá a obľúbené áno. */
  const bezHudby = $derived(ly.bez && (s === 'lyalbumy' || s === 'lyinterpreti' || s === 'lyskladby') && !x)
  function zmaz() { const z = o.zoznam!; ponuka.otazka = { nadpis: `Zmazať zoznam ${z.nazov}?`, text: 'Skladby ostanú v počítači, zmaže sa len zoznam.', ano: 'Zmazať zoznam', urob: () => void upravZoznam('zmaz', { kluc: z.kluc }).then((ok) => { if (ok) { cesta.spat(); oznam(`${z.nazov}: zoznam je zmazaný`) } }) } }
  function premenuj(n: string) { premen = false; if (n && n !== o.zoznam?.nazov) void upravZoznam('premenuj', { kluc: o.zoznam!.kluc, nazov: n }) }
  async function vytvor(n: string) { nove = false; if (!n) return; const z = await novyZoznam(n); if (z) cesta.otvor('zoznam', z.kluc) }

  /* ---- hľadanie ---- */
  const NARAZ = { interpreti: 8, albumy: 12, skladby: 20, radia: 12 }
  const casti = $derived([['interpreti', 'Interpreti', h.interpreti.celkom], ['albumy', 'Albumy', h.albumy.celkom], ['skladby', 'Skladby', h.t.celkom], ['radia', 'Rádiá', h.u?.radia.celkom ?? null]] as [keyof typeof NARAZ, string, number | null][])
  const spolu = $derived(casti.reduce((a, c) => a + (c[2] ?? 0), 0))
  const vyb = $derived(casti.find((c) => c[0] === druh)?.[2] ? druh : '')
  const ukaz = (id: string, n: number | null) => !!n && (!vyb || vyb === id)
  const kolko = (id: keyof typeof NARAZ, n: number | null) => (vyb === id ? (n ?? 0) : Math.min(n ?? 0, NARAZ[id]))

  /* ---- obaly interpretov a zoznamov ---- */
  let vidI = $state.raw<[number, number]>([0, 0])
  const obalyStranky = $derived(x ? [] : s === 'lyinterpreti' ? Array.from({ length: vidI[1] - vidI[0] }, (_, i) => interpreti.na(vidI[0] + i)).flatMap((i) => i?.obaly ?? []) : s === 'lyzoznamy' ? (zoznamy.u ?? []).flatMap((z) => z.obaly) : [])
  $effect(() => { const v = [...obalyStranky, ...(x?.druh === 'album' && o.album?.obal ? [o.album.kluc] : [])]; untrack(() => obaly.ukaz({ obal: v }, 'stranka')) })
  const OTVORENE = { album: 'Albumy', interpret: 'Interpreti', zoznam: 'Zoznamy skladieb' }
</script>

{#snippet interpret(i: LyInterpret)}<InterpretK nazov={i.nazov} pod={albumov(i.albumov)} obalov={i.obaly.length} otvor={() => cesta.otvor('interpret', i.kluc)}>{#snippet obal(k)}{@const q = obaly.daj('obal', i.obaly[k]!)}{#if q}<img src={q} alt="" />{/if}{/snippet}</InterpretK>{/snippet}
{#snippet ludiaM(z: typeof interpreti)}<Mriezka bind:this={ludia} pocet={z.celkom!} karta={{ sirka: 270, vyska: 84, medzera: 12 }} vidno={(a, b) => { vidI = [a, b]; z.vidno(a, b) }}>{#snippet prvok(i: number)}{@const y = z.na(i)}{#if y}{@render interpret(y)}{:else}<span class="caka"></span>{/if}{/snippet}</Mriezka>{/snippet}
{#snippet nacitavam()}{#if cita}<PrazdneMiesto ikona="hudba" kresba="nacitavam-program" nadpis="Čítam hudbu …" caka text={kn?.priebeh?.celkom ? `${cislo(kn.priebeh.hotovo)} z ${cislo(kn.priebeh.celkom)} súborov. Čo je prečítané, môžeš hneď hrať.` : 'Hľadám súbory v priečinku.'} />{/if}{/snippet}
{#snippet priebeh()}{#if cita && kn?.priebeh}<span class="tlmene cisla">číta sa{kn.priebeh.celkom ? `, ${Math.floor((100 * kn.priebeh.hotovo) / kn.priebeh.celkom)} %` : ''}</span>{/if}{/snippet}
{#snippet vsetko(id: keyof typeof NARAZ, n: number | null)}{#if !vyb && (n ?? 0) > NARAZ[id]}<button class="tl tiche" onclick={() => { druh = id; cesta.plocha?.scrollTo(0, 0) }}>{S.vsetko}</button>{/if}{/snippet}

<svelte:window onkeydown={(e) => { if (e.key === 'Escape' && app.lyra && !app.velky && !e.defaultPrevented) cesta.spat() }} onmouseup={(e) => { if (e.button === 3 && app.lyra && !app.velky && !e.defaultPrevented) { e.preventDefault(); cesta.spat() } }} />

<div class="stranka" bind:this={koren}>
  {#if x}
    <button class="tl spat" class:pri-albume={x.druh === 'album'} onclick={cesta.spat}><Ikona meno="vlavo" v={18} />{S.spat}</button>
    {#if o.chyba}<PrazdneMiesto ikona="pozor" nadpis={OTVORENE[x.druh]} text={o.chyba} />
    {:else if x.druh === 'album' && o.album}{@const a = o.album}{@const q = obaly.daj('obal', a.kluc)}
      {#snippet obal()}<img src={q} alt="" />{/snippet}
      <AlbumHlavicka nazov={a.nazov} autor={a.interpret} otvorAutora={a.interpret_kluc ? () => cesta.otvor('interpret', a.interpret_kluc!) : undefined} udaj={[a.rok, a.zaner, `${skladieb(a.skladieb)}, ${minuty(a.trvanie_s)}`, a.kvalita].filter(Boolean).join(' · ')} obal={q ? obal : undefined} hraj={() => hrajVyber({ druh: 'album', kluc: a.kluc })} zarad={() => void zarad({ druh: 'album', kluc: a.kluc }, 'koniec')} oblubeny={jeOblubene(a.kluc, a.oblubeny)} oblub={() => prepniOblubene(a.kluc, a.oblubeny)} ponuka={(e) => ponukaAlbumu(e, a)} />
      {#if o.t}<LyTabulka t={o.t} album={false} autor={!a.interpret_kluc} disky={a.disky && a.skladieb <= 120} />{/if}
      {#if a.dalsie.length}<section class="po-albume"><h2>Ďalšie albumy: {a.interpret}</h2><LyAlbumy pocet={a.dalsie.length} na={(i) => a.dalsie[i]} rok /></section>{/if}
    {:else if x.druh === 'interpret' && o.interpret}{@const i = o.interpret}
      <div class="hlava"><div><h1>{i.nazov}</h1><p class="tlmene">{i.albumov ? `${albumov(i.albumov)} · ` : ''}{skladieb(i.skladieb)}, {minuty(i.trvanie_s)}</p></div><span class="volno"></span><button class="tl hlavne velke" onclick={() => hrajVyber({ druh: 'interpret', kluc: i.kluc })}><Ikona meno="hrat" />{S.prehrat}</button></div>
      {#if i.albumy.length}<section class="pri-interpretovi"><h2>Albumy</h2><LyAlbumy pocet={i.albumy.length} na={(n) => i.albumy[n]} rok /></section>{/if}
      <section class="pri-interpretovi"><h2>Všetky skladby</h2>{#if o.t}<LyTabulka t={o.t} autor={false} />{/if}</section>
    {:else if x.druh === 'zoznam' && o.zoznam}{@const z = o.zoznam}
      <div class="hlava">{#if premen}<NazovZoznamu id="premenovat" text={z.nazov} tlacidlo="Premenovať" hotovo={premenuj} />{:else}<div><h1>{z.nazov}</h1><p class="tlmene">{skladieb(z.skladieb)}{z.skladieb ? `, ${minuty(z.trvanie_s)}` : ''}</p></div>{/if}<span class="volno"></span>
        <button class="tl tiche" onclick={zmaz}>Zmazať zoznam</button><button class="tl" onclick={() => (premen = true)}>Premenovať</button>{#if z.skladieb}<button class="tl hlavne" onclick={() => hrajVyber({ druh: 'zoznam', kluc: z.kluc })}><Ikona meno="hrat" v={18} />{S.prehrat}</button>{/if}</div>
      {#if z.skladieb && o.t}<LyTabulka t={o.t} navyse={(q) => [{ ikona: 'x', text: 'Odobrať zo zoznamu', zle: true, urob: () => void upravZoznam('odober', { kluc: z.kluc, skladba: q.kluc }) }]} />
      {:else}<PrazdneMiesto ikona="zoznam" kresba="hudba-a-divadlo" nadpis="Zoznam je zatiaľ prázdny" text="Pri skladbe klikni na tri bodky a zvoľ Pridať do zoznamu."><button class="tl" onclick={() => chod('lyskladby')}>Skladby</button></PrazdneMiesto>{/if}
    {/if}
  {:else if bezHudby}
    <PrazdneMiesto ikona="hudba" kresba="hudba-a-divadlo" nadpis="Kde máš hudbu?" text="Vyber priečinok v počítači. Súbory ostanú na mieste, ORCHIDEA si len prečíta názvy, interpretov a obaly. Rádiá hrajú aj bez toho."><button class="tl hlavne velke" onclick={() => urob('ly_priecinok', { urob: 'vyber' })}><Ikona meno="priecinok" />Vybrať priečinok</button><button class="tl velke" onclick={() => chod('lyradia')}><Ikona meno="radio" />Rádiá</button></PrazdneMiesto>
  {:else if s === 'lyalbumy'}
    <div class="hlava"><h1>Albumy</h1><span class="tlmene cisla">{cislo(albumy.celkom)}</span>{@render priebeh()}<span class="volno"></span>
      <button class="tl" disabled={!albumy.celkom} onclick={() => hrajVyber({ druh: 'nahodny_album', zanre: albumy.zanre })}><Ikona meno="kocka" v={18} />{S.nahodne}</button>
      {#if (kn?.zanre.length ?? 0) > 1}<Vyber nazov="Žáner" viac vpravo moznosti={kn!.zanre.map((z) => ({ id: z.nazov, text: z.nazov, pod: albumov(z.albumov) }))} vybrane={albumy.zanre} zmen={(v) => albumy.zmen({ zanre: v })} />{/if}<Vyber nazov="Zoradiť" popis={false} vpravo moznosti={RADENIE} vybrane={[albumy.radenie]} zmen={(v) => { albumy.zmen({ radenie: v[0]! }); cesta.plocha?.scrollTo(0, 0) }} /></div>
    {#if albumy.celkom}<div class:s-pismenami={albumy.pismena.length > 1}><LyAlbumy pocet={albumy.celkom} na={(i) => albumy.na(i)} vidno={albumy.vidno} bind:this={zoznamAlbumov} />{#if albumy.pismena.length > 1}<Pismena pismena={albumy.pismena.map((p) => p[0])} skoc={(_, i) => zoznamAlbumov?.skoc(albumy.pismena[i]![1])} />{/if}</div>
    {:else if cita}{@render nacitavam()}{:else if albumy.zanre.length}<PrazdneMiesto ikona="filter" nadpis="Takému výberu nič nezodpovedá"><button class="tl" onclick={() => albumy.zmen({ zanre: [] })}>{S.vsetko}</button></PrazdneMiesto>
    {:else if albumy.celkom === 0}<PrazdneMiesto ikona="hudba" kresba="prazdny-stol" nadpis="V priečinku nie je hudba" text="Iný priečinok pridáš v Nastaveniach, časť Hudba."><button class="tl" onclick={() => chod('nastavenia')}>Nastavenia</button></PrazdneMiesto>{/if}
  {:else if s === 'lyinterpreti'}
    <div class="hlava"><h1>Interpreti</h1><span class="tlmene cisla">{cislo(interpreti.celkom)}</span>{@render priebeh()}</div>
    {#if interpreti.celkom}<div class:s-pismenami={interpreti.pismena.length > 1}>{@render ludiaM(interpreti)}{#if interpreti.pismena.length > 1}<Pismena pismena={interpreti.pismena.map((p) => p[0])} skoc={(_, i) => ludia?.skoc(interpreti.pismena[i]![1])} />{/if}</div>{:else}{@render nacitavam()}{/if}
  {:else if s === 'lyskladby'}
    <div class="hlava"><h1>Skladby</h1><span class="tlmene cisla">{cislo(skladby.celkom)}</span>{#if skladby.celkom}<span class="tlmene">{minuty(skladby.trvanie)}</span>{/if}{@render priebeh()}<span class="volno"></span><button class="tl hlavne" disabled={!skladby.celkom} onclick={() => hrajVyber(skladby.co, { nahodne: true })}><Ikona meno="nahodne" v={18} />{S.nahodne}</button></div>
    {#if skladby.celkom}<LyTabulka t={skladby} zorad />{:else}{@render nacitavam()}{/if}
  {:else if s === 'lyradia'}<LyRadia />
  {:else if s === 'lyoblubene'}{@const u = oblubene.u.u}
    <div class="hlava"><h1>Obľúbené</h1><span class="volno"></span>{#if u?.skladieb}<button class="tl hlavne" onclick={() => hrajVyber({ druh: 'oblubene' })}><Ikona meno="hrat" v={18} />{S.prehrat} skladby</button>{/if}</div>
    {#if u && !u.skladieb && !u.albumy.length && !u.radia.length}<PrazdneMiesto ikona="hviezda" kresba="prazdny-stol" nadpis="Obľúbené zatiaľ nemáš" text="Klikni na hviezdičku pri skladbe, albume alebo rádiu." />{/if}
    {#if u?.radia.length}<section><h2>Rádiá</h2><div class="radia">{#each u.radia as r (r.kluc)}<LyRadioK {r} />{/each}</div></section>{/if}
    {#if u?.albumy.length}<section><h2>Albumy</h2><LyAlbumy pocet={u.albumy.length} na={(i) => u.albumy[i]} /></section>{/if}
    {#if u?.skladieb}<section><h2>Skladby</h2><LyTabulka t={oblubene.t} /></section>{/if}
  {:else if s === 'lynaposledy'}
    <div class="hlava"><h1>Naposledy hrané</h1><span class="volno"></span>{#if naposledy.celkom}<button class="tl" onclick={() => { void urob('ly_naposledy_vymaz').then(() => { ly.zmena++; void obnov() }); oznam('Zoznam je prázdny') }}>Vymazať</button>{/if}</div>
    {#if naposledy.celkom}<LyTabulka t={naposledy} />{:else if naposledy.celkom === 0}<PrazdneMiesto ikona="archiv" kresba="stary-den-sa-nenasiel" nadpis="Zatiaľ nič nehralo" text="Skladby, ktoré prehráš, sa ukážu tu." />{/if}
  {:else if s === 'lyzoznamy'}
    <div class="hlava"><h1>Zoznamy skladieb</h1><span class="volno"></span>{#if !nove}<button class="tl hlavne" onclick={() => (nove = true)}><Ikona meno="plus" v={18} />Nový zoznam</button>{:else}<NazovZoznamu id="novy-zoznam-skladieb" popis="Názov zoznamu" tlacidlo="Vytvoriť" hotovo={vytvor} zavri={() => (nove = false)} />{/if}</div>
    {#if zoznamy.u?.length}<div class="mriezka">{#each zoznamy.u as z (z.kluc)}<ZoznamK nazov={z.nazov} pod={`${skladieb(z.skladieb)}${z.skladieb ? `, ${minuty(z.trvanie_s)}` : ''}`} obalov={z.obaly.length} otvor={() => cesta.otvor('zoznam', z.kluc)}>{#snippet obal(i)}{@const q = obaly.daj('obal', z.obaly[i]!)}{#if q}<img src={q} alt="" />{/if}{/snippet}</ZoznamK>{/each}</div>
    {:else if zoznamy.u}<PrazdneMiesto ikona="zoznam" kresba="prazdny-stol" nadpis="Zoznamy zatiaľ nemáš" text="Vytvor si ho tu alebo ulož rad skladieb, ktorý práve hrá." />{/if}
  {:else if s === 'lyhladat'}
    <div class="hlava"><h1>Nájdené pre „{h.text}“</h1></div>
    {#if h.hotove && !spolu}<PrazdneMiesto ikona="hladat" kresba="nic-sa-nenaslo" nadpis="Nič sa nenašlo" text="Takú skladbu, album, interpreta ani rádio v LÝRE nemáš."><button class="tl" onclick={() => h.zmen('')}>Zmazať hľadanie</button></PrazdneMiesto>
    {:else if h.hotove}
      <div class="pilulky"><button class="pilulka" aria-pressed={!vyb} onclick={() => (druh = '')}>Všetko <span class="cisla">{cislo(spolu)}</span></button>{#each casti as [id, nazov, n] (id)}<button class="pilulka" aria-pressed={vyb === id} disabled={!n} onclick={() => (druh = id)}>{nazov} <span class="cisla">{cislo(n)}</span></button>{/each}</div>
      {#each casti as [id, nazov, n] (id)}{#if ukaz(id, n)}<section><div class="nadpis"><h2>{nazov}</h2>{@render vsetko(id, n)}</div>
        {#if id === 'interpreti'}<Mriezka pocet={kolko(id, n)} karta={{ sirka: 230, vyska: 66, medzera: 10 }} vidno={h.interpreti.vidno}>{#snippet prvok(i: number)}{@const y = h.interpreti.na(i)}{#if y}<InterpretMaly nazov={y.nazov} pod={albumov(y.albumov)} otvor={() => cesta.otvor('interpret', y.kluc)} />{/if}{/snippet}</Mriezka>
        {:else if id === 'albumy'}<LyAlbumy pocet={kolko(id, n)} na={(i) => h.albumy.na(i)} vidno={h.albumy.vidno} />
        {:else if id === 'skladby'}<LyTabulka t={h.t} najviac={kolko(id, n)} />
        {:else}<div class="radia">{#each (h.u?.radia.polozky ?? []).slice(0, kolko(id, n)) as r (r.kluc)}<LyRadioK {r} />{/each}</div>{/if}</section>{/if}{/each}
    {/if}
  {/if}
</div>

<style>
  .spat { margin-bottom: 16px; } .pri-albume { margin-bottom: 18px; } section { margin-top: 26px; } .po-albume { margin-top: 34px; } .po-albume h2, .pri-interpretovi h2 { margin-bottom: 12px; } .pri-interpretovi + .pri-interpretovi { margin-top: 32px; } .hlava + section { margin-top: 0; } h2 { margin-bottom: 11px; } .pilulka:disabled, .tl:disabled { opacity: 0.5; cursor: default; }
  .mriezka { display: grid; grid-template-columns: repeat(auto-fill, minmax(168px, 1fr)); gap: 26px 20px; } .caka { display: block; height: 84px; border-radius: 16px; background: var(--plocha); } .s-pismenami { padding-right: 40px; }
  .nadpis { display: flex; align-items: center; justify-content: space-between; margin-bottom: 11px; } .nadpis h2 { margin: 0; }
  @media (max-width: 760px) { .mriezka { grid-template-columns: repeat(auto-fill, minmax(130px, 1fr)); } } @media (max-width: 640px) { .s-pismenami { padding-right: 0; } }
</style>
