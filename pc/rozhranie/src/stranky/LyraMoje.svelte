<script lang="ts">
  import AlbumKarta from '../komponenty/AlbumKarta.svelte'
  import Ikona from '../komponenty/Ikona.svelte'
  import Obraz from '../komponenty/Obraz.svelte'
  import Prazdne from '../komponenty/Prazdne.svelte'
  import RadioKarta from '../komponenty/RadioKarta.svelte'
  import Skladby from '../komponenty/Skladby.svelte'
  import { S, trvanie } from '../lib/slovnik'
  import { app, chod, cisty, hrajSkladby, hladaj, oznam, type Stranka } from '../lib/stav.svelte'
  import { albumPodla, novyZoznam, otvorInterpreta } from '../lib/lyra'
  import { ponuka } from '../lib/ponuka.svelte'
  import { albumy, interpreti, minut, pocetAlbumov, pocetSkladieb, radia, skladba, skladby } from '../lib/udaje'
  import BezHudby from './BezHudby.svelte'
  /** Skladby, Obľúbené, Naposledy hrané, Zoznamy skladieb a výsledky hľadania – všetko sú tie isté tabuľky a karty. */
  let { co }: { co: Stranka } = $props()
  const vsetkyRadia = $derived([...app.vlastneRadia, ...radia])
  const oblS = $derived(app.oblubeneSkladby.map(skladba)), oblA = $derived(app.oblubeneAlbumy.map(albumPodla)), oblR = $derived(vsetkyRadia.filter((r) => app.oblubeneRadia.includes(r.id)))
  const nap = $derived(app.naposledy.map(skladba))
  const zoz = $derived(app.zoznamySkladieb.find((z) => z.nazov === app.zoznamS))
  const vzoz = $derived(zoz ? zoz.skladby.map(skladba) : [])
  let nove = $state<string | null>(null), premen = $state<string | null>(null)
  const zameraj = (n: HTMLInputElement) => { n.focus(); n.select() }
  function premenuj(e: Event) {
    e.preventDefault()
    const n = premen!.trim()
    if (n && n !== zoz!.nazov) { if (app.zoznamySkladieb.some((z) => z.nazov === n)) return oznam(`Zoznam ${n} už máš`); zoz!.nazov = n; app.zoznamS = n }
    premen = null
  }
  function zmaz(n: string) { ponuka.otazka = { nadpis: `Zmazať zoznam ${n}?`, text: 'Skladby ostanú v počítači, zmaže sa len zoznam.', ano: 'Zmazať zoznam', urob: () => { app.zoznamySkladieb = app.zoznamySkladieb.filter((z) => z.nazov !== n); app.zoznamS = null; oznam(`${n}: zoznam je zmazaný`) } } }
  /* hľadanie */
  const q = $derived(cisty(app.hladane.trim()))
  let druh = $state('Všetko')
  const hS = $derived(skladby.filter((x) => cisty(x.nazov).includes(q))), hA = $derived(albumy.filter((x) => cisty(x.nazov).includes(q))), hI = $derived(interpreti.filter((x) => cisty(x.nazov).includes(q))), hR = $derived(app.ano.radia ? vsetkyRadia.filter((x) => cisty(`${x.nazov} ${x.temy.join(' ')}`).includes(q)) : [])
  const karty = $derived<[string, number][]>([['Všetko', hS.length + hA.length + hI.length + hR.length], ['Interpreti', hI.length], ['Albumy', hA.length], ['Skladby', hS.length], ['Rádiá', hR.length]])
  const vidno = (d: string, n: number) => n > 0 && (druh === 'Všetko' || druh === d)
  $effect(() => { if (druh !== 'Všetko' && !karty.find(([d]) => d === druh)?.[1]) druh = 'Všetko' })
</script>

{#snippet albumyM(z: typeof albumy)}<div class="mriezka">{#each z as a (a.id)}<AlbumKarta {a} />{/each}</div>{/snippet}
{#snippet radiaM(z: typeof radia)}<div class="radia">{#each z as r (r.id)}<RadioKarta {r} />{/each}</div>{/snippet}

<div class="stranka">
  {#if co === 'skladby' && !app.ucty.hudba}<BezHudby />
  {:else if co === 'skladby'}
    <div class="hlava"><h1>Skladby</h1><span class="tlmene cisla">{skladby.length}</span><span class="tlmene">{trvanie(minut(skladby))}</span><span class="volno"></span><button class="tl hlavne" onclick={() => hrajSkladby(skladby.map((x) => x.id), Math.floor(Math.random() * skladby.length))}><Ikona meno="nahodne" v={18} />{S.nahodne}</button></div>
    <Skladby z={skladby} zorad />
  {:else if co === 'lyoblubene'}
    <div class="hlava"><h1>Obľúbené</h1><span class="volno"></span>{#if oblS.length}<button class="tl hlavne" onclick={() => hrajSkladby(app.oblubeneSkladby)}><Ikona meno="hrat" v={18} />{S.prehrat} skladby</button>{/if}</div>
    {#if !oblS.length && !oblA.length && !oblR.length}<Prazdne ikona="hviezda" kresba="prazdny-stol" nadpis="Obľúbené zatiaľ nemáš" text="Klikni na hviezdičku pri skladbe, albume alebo rádiu." />{/if}
    {#if oblR.length}<section><h2>Rádiá</h2>{@render radiaM(oblR)}</section>{/if}
    {#if oblA.length}<section><h2>Albumy</h2>{@render albumyM(oblA)}</section>{/if}
    {#if oblS.length}<section><h2>Skladby</h2><Skladby z={oblS} /></section>{/if}
  {:else if co === 'lyhistoria'}
    <div class="hlava"><h1>Naposledy hrané</h1><span class="volno"></span>{#if nap.length}<button class="tl" onclick={() => { app.naposledy = []; oznam('Zoznam je prázdny') }}>Vymazať</button>{/if}</div>
    {#if nap.length}<Skladby z={nap} />{:else}<Prazdne ikona="archiv" kresba="stary-den-sa-nenasiel" nadpis="Zatiaľ nič nehralo" text="Skladby, ktoré prehráš, sa ukážu tu." />{/if}
  {:else if co === 'zoznamyskladieb' && zoz}
    <button class="tl spat" onclick={() => (app.zoznamS = null)}><Ikona meno="vlavo" v={18} />{S.spat}</button>
    <div class="hlava">{#if premen !== null}<form onsubmit={premenuj}><label class="pole"><input id="premenovat" use:zameraj bind:value={premen} aria-label="Názov zoznamu" /></label><button class="tl hlavne">Premenovať</button></form>{:else}<div><h1>{zoz.nazov}</h1><p class="tlmene">{pocetSkladieb(vzoz.length)}{vzoz.length ? `, ${trvanie(minut(vzoz))}` : ''}</p></div>{/if}<span class="volno"></span>
      <button class="tl tiche" onclick={() => zmaz(zoz.nazov)}>Zmazať zoznam</button><button class="tl" onclick={() => (premen = zoz.nazov)}>Premenovať</button>{#if vzoz.length}<button class="tl hlavne" onclick={() => hrajSkladby(zoz.skladby)}><Ikona meno="hrat" v={18} />{S.prehrat}</button>{/if}</div>
    {#if vzoz.length}<Skladby z={vzoz} navyse={(id) => [{ ikona: 'x', text: 'Odobrať zo zoznamu', zle: true, urob: () => { zoz.skladby = zoz.skladby.filter((x) => x !== id) } }]} />{:else}<Prazdne ikona="zoznam" kresba="hudba-a-divadlo" nadpis="Zoznam je zatiaľ prázdny" text="Pri skladbe klikni na tri bodky a zvoľ Pridať do zoznamu."><button class="tl" onclick={() => chod('skladby')}>Skladby</button></Prazdne>{/if}
  {:else if co === 'zoznamyskladieb'}
    <div class="hlava"><h1>Zoznamy skladieb</h1><span class="volno"></span>{#if nove === null}<button class="tl hlavne" onclick={() => (nove = '')}><Ikona meno="plus" v={18} />Nový zoznam</button>{:else}<form onsubmit={(e) => { e.preventDefault(); if (nove!.trim()) app.zoznamS = novyZoznam(nove!.trim()); nove = null }}><label class="pole"><input id="novy-zoznam-skladieb" use:zameraj bind:value={nove} placeholder="Názov zoznamu" aria-label="Názov zoznamu" /></label><button class="tl hlavne">Vytvoriť</button><button type="button" class="tl tiche" onclick={() => (nove = null)}>Zavrieť</button></form>{/if}</div>
    {#if app.zoznamySkladieb.length}<div class="mriezka">{#each app.zoznamySkladieb as z (z.nazov)}{@const s = z.skladby.map(skladba)}<button class="zoz" onclick={() => (app.zoznamS = z.nazov)}><span class="styri">{#each [...new Set(s.map((x) => x.album))].slice(0, 4) as a (a.id)}<span><Obraz scena={a.scena} paleta={a.paleta} /></span>{:else}<Ikona meno="hudba" v={40} />{/each}</span><b class="jeden">{z.nazov}</b><small>{pocetSkladieb(s.length)}{s.length ? `, ${trvanie(minut(s))}` : ''}</small></button>{/each}</div>
    {:else}<Prazdne ikona="zoznam" kresba="prazdny-stol" nadpis="Zoznamy zatiaľ nemáš" text="Vytvor si ho tu alebo ulož rad skladieb, ktorý práve hrá." />{/if}
  {:else}
    <div class="hlava"><h1>Nájdené pre „{app.hladane.trim()}“</h1></div>
    {#if !karty[0]![1]}<Prazdne ikona="hladat" nadpis="Nič sa nenašlo" text="Takú skladbu, album, interpreta ani rádio v LÝRE nemáš."><button class="tl" onclick={() => hladaj('')}>Zmazať hľadanie</button></Prazdne>
    {:else}
      <div class="pilulky">{#each karty as [d, n] (d)}<button class="pilulka" aria-pressed={druh === d} disabled={!n} onclick={() => (druh = d)}>{d} <span class="cisla">{n}</span></button>{/each}</div>
      {#if vidno('Interpreti', hI.length)}<section><h2>Interpreti</h2><div class="ludia">{#each hI as x (x.nazov)}<button onclick={() => otvorInterpreta(x.nazov)}><Ikona meno="osoba" v={22} /><span><b class="jeden">{x.nazov}</b><small>{pocetAlbumov(x.albumy.length)}</small></span></button>{/each}</div></section>{/if}
      {#if vidno('Albumy', hA.length)}<section><h2>Albumy</h2>{@render albumyM(hA)}</section>{/if}
      {#if vidno('Skladby', hS.length)}<section><h2>Skladby</h2><Skladby z={hS} /></section>{/if}
      {#if vidno('Rádiá', hR.length)}<section><h2>Rádiá</h2>{@render radiaM(hR)}</section>{/if}
    {/if}
  {/if}
</div>

<style>
  .spat { margin-bottom: 16px; } section { margin-top: 26px; } .hlava + section { margin-top: 0; } h2 { margin-bottom: 11px; } form { display: flex; gap: 8px; } .pilulka:disabled { opacity: 0.5; cursor: default; }
  .mriezka { display: grid; grid-template-columns: repeat(auto-fill, minmax(168px, 1fr)); gap: 26px 20px; }
  .zoz { border-radius: 14px; } .styri { display: grid; grid-template-columns: 1fr 1fr; place-items: center; aspect-ratio: 1; margin-bottom: 10px; border-radius: 14px; overflow: hidden; background: var(--plocha-2); color: var(--text-3); } .styri > span { position: relative; width: 100%; height: 100%; } .styri > span:only-child { grid-column: span 2; grid-row: span 2; } .styri > span:nth-child(3):last-child { grid-column: span 2; } .styri > :global(svg:only-child) { grid-column: span 2; }
  .zoz:hover .styri { box-shadow: var(--tien); } b, small { display: block; } b { font-weight: 680; } small { font-size: 13.5px; color: var(--text-2); }
  .ludia { display: grid; grid-template-columns: repeat(auto-fill, minmax(230px, 1fr)); gap: 10px; } .ludia button { display: flex; align-items: center; gap: 14px; padding: 12px 16px; border-radius: 14px; background: var(--plocha); } .ludia button:hover { background: var(--plocha-2); }
</style>
