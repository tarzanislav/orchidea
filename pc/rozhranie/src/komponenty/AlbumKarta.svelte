<script lang="ts">
  import { app, hrajAlbum } from '../lib/stav.svelte'
  import { otvorAlbum, ponukaAlbumu } from '../lib/lyra'
  import type { Album } from '../lib/udaje'
  import AlbumK from './lyra/AlbumK.svelte'
  import Obraz from './Obraz.svelte'
  /** Vymyslený album klikacieho návrhu v spoločnej karte. */
  let { a, rok = false }: { a: Album; rok?: boolean } = $props()
  const hra = $derived(app.hra?.album?.id === a.id)
</script>

{#snippet kresba()}<Obraz scena={a.scena} paleta={a.paleta} />{/snippet}
<AlbumK nazov={a.nazov} pod={String(rok ? a.rok : a.autor)} {hra} bezi={app.hra_bezi} obraz={app.ano.plagaty ? kresba : undefined} otvor={() => otvorAlbum(a)} hraj={() => (hra ? (app.hra_bezi = !app.hra_bezi) : hrajAlbum(a))} ponuka={(e) => ponukaAlbumu(e, a)} />
