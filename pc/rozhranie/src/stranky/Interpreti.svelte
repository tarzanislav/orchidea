<script lang="ts">
  import AlbumKarta from '../komponenty/AlbumKarta.svelte'
  import Ikona from '../komponenty/Ikona.svelte'
  import Obraz from '../komponenty/Obraz.svelte'
  import Skladby from '../komponenty/Skladby.svelte'
  import { S, trvanie } from '../lib/slovnik'
  import { app, hrajSkladby } from '../lib/stav.svelte'
  import { otvorInterpreta } from '../lib/lyra'
  import { interpreti, minut, pocetAlbumov, pocetSkladieb, skladby } from '../lib/udaje'
  import BezHudby from './BezHudby.svelte'
  const kto = $derived(interpreti.find((x) => x.nazov === app.interpret))
  const jeho = $derived(kto ? kto.albumy.flatMap((a) => skladby.filter((x) => x.album === a)) : [])
</script>

{#if !app.ucty.hudba}<BezHudby />
{:else if kto}
  <div class="stranka">
    <button class="tl spat" onclick={() => (app.interpret = null)}><Ikona meno="vlavo" v={18} />{S.spat}</button>
    <div class="hlava"><div><h1>{kto.nazov}</h1><p class="tlmene">{pocetAlbumov(kto.albumy.length)} · {pocetSkladieb(jeho.length)}, {trvanie(minut(jeho))}</p></div><span class="volno"></span><button class="tl hlavne velke" onclick={() => hrajSkladby(jeho.map((x) => x.id))}><Ikona meno="hrat" />{S.prehrat}</button></div>
    <section><h2>Albumy</h2><div class="mriezka">{#each kto.albumy as a (a.id)}<AlbumKarta {a} rok />{/each}</div></section>
    <section><h2>Všetky skladby</h2><Skladby z={jeho} autor={false} /></section>
  </div>
{:else}
  <div class="stranka">
    <div class="hlava"><h1>Interpreti</h1><span class="tlmene cisla">{interpreti.length}</span></div>
    <div class="ludia">{#each interpreti as x (x.nazov)}<button onclick={() => otvorInterpreta(x.nazov)}><span class="kopa">{#each x.albumy.slice(0, 2) as a (a.id)}<span><Obraz scena={a.scena} paleta={a.paleta} /></span>{/each}</span><span><b>{x.nazov}</b><small>{pocetAlbumov(x.albumy.length)}</small></span></button>{/each}</div>
  </div>
{/if}

<style>
  .spat { margin-bottom: 16px; } section + section { margin-top: 32px; } h2 { margin-bottom: 12px; } .mriezka { display: grid; grid-template-columns: repeat(auto-fill, minmax(168px, 1fr)); gap: 26px 20px; }
  .ludia { display: grid; grid-template-columns: repeat(auto-fill, minmax(270px, 1fr)); gap: 12px; } .ludia button { display: flex; align-items: center; gap: 16px; padding: 12px 16px 12px 12px; border-radius: 16px; background: var(--plocha); } .ludia button:hover { background: var(--plocha-2); }
  .kopa { position: relative; flex: none; width: 76px; height: 60px; } .kopa span { position: absolute; left: 0; top: 0; z-index: 1; width: 60px; height: 60px; border-radius: 12px; overflow: hidden; box-shadow: 0 0 0 3px var(--plocha); } .kopa span + span { left: 16px; z-index: 0; opacity: 0.75; transform: scale(0.88); } b, small { display: block; } b { font: 720 16px/1.25 var(--pismo-titul); } small { margin-top: 2px; font-size: 13.5px; color: var(--text-2); }
</style>
