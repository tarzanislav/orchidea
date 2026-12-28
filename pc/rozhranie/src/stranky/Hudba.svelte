<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import Obraz from '../komponenty/Obraz.svelte'
  import { S } from '../lib/slovnik'
  import { app, hrajAlbum } from '../lib/stav.svelte'
  import { albumy } from '../lib/udaje'
  const a = $derived(app.album)
</script>

{#if a}
  <div class="stranka">
    <button class="tl" onclick={() => (app.album = null)}><Ikona meno="vlavo" v={18} />Všetky albumy</button>
    <div class="album">
      <div class="obal velky"><Obraz scena={a.scena} paleta={a.paleta} /></div>
      <div>
        <h1>{a.nazov}</h1><p class="autor">{a.autor}, {a.rok}</p>
        <button class="tl hlavne velke" onclick={() => hrajAlbum(a)}><Ikona meno="hrat" />{S.prehrat}</button>
        <ol>
          {#each a.skladby as [n, d], i (n)}
            {@const hra = app.hra?.album === a && app.hra.skladba === i}
            <li><button class:hra onclick={() => hrajAlbum(a, i)}><span class="cisla">{#if hra}<Ikona meno={app.hra_bezi ? 'zvuk' : 'pauza'} v={17} />{:else}{i + 1}{/if}</span><b class="jeden">{n}</b><span class="cisla tlmene">{d}</span></button></li>
          {/each}
        </ol>
      </div>
    </div>
  </div>
{:else}
  <div class="stranka">
    <div class="hlava"><h1>Hudba</h1><span class="tlmene cisla">{albumy.length} albumov</span><span class="volno"></span><button class="tl" onclick={() => hrajAlbum(albumy[Math.floor(Math.random() * albumy.length)]!)}>{S.nahodne}</button></div>
    <div class="mriezka">
      {#each albumy as x (x.id)}
        <div class="karta"><button class="obal" onclick={() => (app.album = x)} aria-label={`Otvoriť ${x.nazov}`}><Obraz scena={x.scena} paleta={x.paleta} /></button><button class="hr" onclick={() => hrajAlbum(x)} aria-label={`Prehrať ${x.nazov}`}><Ikona meno="hrat" v={22} /></button><b class="jeden">{x.nazov}</b><small class="jeden">{x.autor}</small></div>
      {/each}
    </div>
  </div>
{/if}

<style>
  .mriezka { display: grid; grid-template-columns: repeat(auto-fill, minmax(188px, 1fr)); gap: 28px 20px; }
  .karta { position: relative; } .obal { position: relative; display: block; width: 100%; aspect-ratio: 1; border-radius: 14px; overflow: hidden; margin-bottom: 10px; }
  .hr { position: absolute; right: 12px; bottom: 62px; display: grid; place-items: center; width: 46px; height: 46px; border-radius: 50%; background: var(--akcent); color: var(--na-akcente); opacity: 0; transform: translateY(6px); transition: 0.18s var(--plynule); }
  .karta:hover .hr, .hr:focus-visible { opacity: 1; transform: none; }
  b, small { display: block; } b { font-weight: 650; } small { font-size: 13px; color: var(--text-3); }
  .album { display: grid; grid-template-columns: minmax(0, 340px) minmax(0, 1fr); gap: 38px; margin-top: 22px; align-items: start; }
  .velky { border-radius: 20px; box-shadow: var(--tien); position: sticky; top: 26px; }
  h1 { font-size: clamp(28px, 3.6vw, 46px); font-weight: 860; } .autor { margin: 8px 0 20px; color: var(--text-2); font-size: 17px; }
  ol { margin: 22px 0 0; padding: 0; list-style: none; }
  li button { display: grid; grid-template-columns: 30px minmax(0, 1fr) auto; gap: 12px; align-items: center; width: 100%; height: 48px; padding: 0 14px 0 8px; border-radius: 10px; } li button:hover { background: var(--plocha); }
  li span:first-child { display: grid; justify-items: end; color: var(--text-3); } .hra, .hra span:first-child { color: var(--akcent-text); }
  @media (max-width: 860px) { .album { grid-template-columns: minmax(0, 1fr); } .velky { position: relative; top: 0; max-width: 300px; } .mriezka { grid-template-columns: repeat(auto-fill, minmax(140px, 1fr)); } }
</style>
