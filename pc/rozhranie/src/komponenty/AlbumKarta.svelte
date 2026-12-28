<script lang="ts">
  import { app, hrajAlbum } from '../lib/stav.svelte'
  import { otvorAlbum, ponukaAlbumu } from '../lib/lyra'
  import type { Album } from '../lib/udaje'
  import Ikona from './Ikona.svelte'
  import Obraz from './Obraz.svelte'
  /** Album: klik otvorí skladby, kruh ho prehrá, pravé tlačidlo ukáže ostatné. */
  let { a, rok = false }: { a: Album; rok?: boolean } = $props()
  const hra = $derived(app.hra?.album?.id === a.id)
</script>

<div class="karta"><button class="otv" onclick={() => otvorAlbum(a)} oncontextmenu={(e) => ponukaAlbumu(e, a)}><span class="obal">{#if app.ano.plagaty}<Obraz scena={a.scena} paleta={a.paleta} />{:else}<i><Ikona meno="album" v={44} /></i>{/if}</span><b class="jeden" class:hra>{a.nazov}</b><small class="jeden">{rok ? a.rok : a.autor}</small></button>
  <button class="hr" onclick={() => (hra ? (app.hra_bezi = !app.hra_bezi) : hrajAlbum(a))} aria-label={`${hra && app.hra_bezi ? 'Pozastaviť' : 'Prehrať'} ${a.nazov}`}><Ikona meno={hra && app.hra_bezi ? 'pauza' : 'hrat'} v={22} /></button></div>

<style>
  .karta { position: relative; } .otv { display: block; width: 100%; border-radius: 14px; }
  .obal { position: relative; display: block; aspect-ratio: 1; margin-bottom: 10px; border-radius: 14px; overflow: hidden; background: var(--plocha-2); transition: box-shadow 0.2s; } .karta:hover .obal { box-shadow: var(--tien); } i { display: grid; place-items: center; height: 100%; color: var(--text-3); }
  .hr { position: absolute; right: 10px; top: 10px; display: grid; place-items: center; width: 46px; height: 46px; border-radius: 50%; background: var(--akcent); color: var(--na-akcente); opacity: 0; transition: opacity 0.15s; } .karta:hover .hr, .hr:focus-visible { opacity: 1; }
  b, small { display: block; } b { font-weight: 680; } b.hra { color: var(--akcent-text); } small { font-size: 13.5px; color: var(--text-2); }
</style>
