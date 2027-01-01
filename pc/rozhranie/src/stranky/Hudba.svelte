<script lang="ts">
  import AlbumKarta from '../komponenty/AlbumKarta.svelte'
  import Ikona from '../komponenty/Ikona.svelte'
  import AlbumHlavicka from '../komponenty/lyra/AlbumHlavicka.svelte'
  import Obraz from '../komponenty/Obraz.svelte'
  import Skladby from '../komponenty/Skladby.svelte'
  import Vyber from '../komponenty/Vyber.svelte'
  import { S, trvanie } from '../lib/slovnik'
  import { app, cisty, hrajAlbum, prepniOblubenu, zarad } from '../lib/stav.svelte'
  import { otvorInterpreta, ponukaAlbumu } from '../lib/lyra'
  import { albumy, minut, pocetAlbumov, pocetSkladieb, skladby } from '../lib/udaje'
  import BezHudby from './BezHudby.svelte'
  /** Albumy z priečinkov počítača; otvorený album ukáže skladby. */
  const a = $derived(app.album)
  const jeho = $derived(a ? skladby.filter((x) => x.album.id === a.id) : [])
  const ine = $derived(a ? albumy.filter((x) => x.autor === a.autor && x.id !== a.id) : [])
  const obl = $derived(!!a && app.oblubeneAlbumy.includes(a.id))
  let radenie = $state('pridane'), zaner = $state<string[]>([])
  const RADENIE = [{ id: 'pridane', text: 'Pridané, od najnovších' }, { id: 'nazov', text: 'Názov, A – Ž' }, { id: 'autor', text: 'Interpret, A – Ž' }, { id: 'rok', text: 'Rok, od najnovších' }]
  const zoznam = $derived.by(() => {
    const z = albumy.filter((x) => !zaner.length || zaner.includes(x.zaner))
    if (radenie === 'rok') z.sort((x, y) => y.rok - x.rok); else if (radenie !== 'pridane') z.sort((x, y) => cisty(radenie === 'nazov' ? x.nazov : x.autor).localeCompare(cisty(radenie === 'nazov' ? y.nazov : y.autor), 'sk'))
    return z
  })
</script>

{#if !app.ucty.hudba}<BezHudby />
{:else if a}
  <div class="stranka">
    <button class="tl spat" onclick={() => (app.album = null)}><Ikona meno="vlavo" v={18} />{S.spat}</button>
    {#snippet obal()}<Obraz scena={a.scena} paleta={a.paleta} />{/snippet}
    <AlbumHlavicka nazov={a.nazov} autor={a.autor} otvorAutora={() => otvorInterpreta(a.autor)} udaj={`${a.rok} · ${a.zaner} · ${pocetSkladieb(jeho.length)}, ${trvanie(minut(jeho))} · ${a.kvalita}`} {obal} hraj={() => hrajAlbum(a)} zarad={() => zarad(jeho.map((x) => x.id))} oblubeny={obl} oblub={() => prepniOblubenu('oblubeneAlbumy', a.id)} ponuka={(e) => ponukaAlbumu(e, a)} />
    <Skladby z={jeho} album={false} autor={false} />
    {#if ine.length}<section><h2>Ďalšie albumy: {a.autor}</h2><div class="mriezka">{#each ine as x (x.id)}<AlbumKarta a={x} rok />{/each}</div></section>{/if}
  </div>
{:else}
  <div class="stranka">
    <div class="hlava"><h1>Albumy</h1><span class="tlmene cisla">{zoznam.length}</span><span class="volno"></span>
      <button class="tl" onclick={() => hrajAlbum(zoznam[Math.floor(Math.random() * zoznam.length)]!)}><Ikona meno="kocka" v={18} />{S.nahodne}</button>
      <Vyber nazov="Žáner" viac vpravo moznosti={[...new Set(albumy.map((x) => x.zaner))].sort((x, y) => x.localeCompare(y, 'sk'))} vybrane={zaner} zmen={(v) => (zaner = v)} /><Vyber nazov="Zoradiť" popis={false} vpravo moznosti={RADENIE} vybrane={[radenie]} zmen={(v) => (radenie = v[0]!)} /></div>
    <div class="mriezka" aria-label={pocetAlbumov(zoznam.length)}>{#each zoznam as x (x.id)}<AlbumKarta a={x} />{/each}</div>
  </div>
{/if}

<style>
  .mriezka { display: grid; grid-template-columns: repeat(auto-fill, minmax(168px, 1fr)); gap: 26px 20px; } .spat { margin-bottom: 18px; }
  section { margin-top: 34px; } h2 { margin-bottom: 12px; }
  @media (max-width: 760px) { .mriezka { grid-template-columns: repeat(auto-fill, minmax(130px, 1fr)); } }
</style>
