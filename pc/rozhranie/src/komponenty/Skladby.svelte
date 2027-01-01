<script lang="ts">
  import { app, cisty, hrajSkladby, prepniOblubenu } from '../lib/stav.svelte'
  import type { Ukon } from '../lib/ponuka.svelte'
  import { hraPrave, ponukaSkladby } from '../lib/lyra'
  import type { Skladba } from '../lib/udaje'
  import TabulkaSkladieb, { type StlpecSkladieb as Stlpec } from './lyra/TabulkaSkladieb.svelte'
  import Obraz from './Obraz.svelte'
  /** Vymyslené skladby klikacieho návrhu v spoločnej tabuľke. */
  let { z, album = true, autor = true, zorad = false, navyse }: { z: Skladba[]; album?: boolean; autor?: boolean; zorad?: boolean; navyse?: (id: string) => Ukon[] } = $props()
  let podla = $state<{ s: Stlpec; o: 1 | -1 } | null>(null)
  const h = (x: Skladba, s: Stlpec) => (s === 'nazov' ? cisty(x.nazov) : s === 'autor' ? cisty(x.album.autor) : s === 'album' ? cisty(x.album.nazov) : x.s)
  const vidno = $derived.by(() => { if (!podla) return z; const { s, o } = podla; return [...z].sort((a, b) => { const x = h(a, s), y = h(b, s); return (x < y ? -1 : x > y ? 1 : a.i - b.i) * o }) })
  const klik = (s: Stlpec) => (podla = podla?.s === s ? (podla.o === 1 ? { s, o: -1 } : null) : { s, o: 1 })
</script>

{#snippet obal(i: number)}<Obraz scena={vidno[i]!.album.scena} paleta={vidno[i]!.album.paleta} />{/snippet}
<TabulkaSkladieb pocet={vidno.length} bezi={app.hra_bezi} {album} {autor} {podla} zorad={zorad ? klik : undefined} obal={app.ano.plagaty ? obal : undefined}
  riadok={(i) => { const x = vidno[i]!; return { id: x.id, cislo: x.i + 1, nazov: x.nazov, autor: x.album.autor, album: x.album.nazov, cas: x.cas, hra: hraPrave(x.id), oblubena: app.oblubeneSkladby.includes(x.id) } }}
  hraj={(i) => (hraPrave(vidno[i]!.id) ? (app.hra_bezi = !app.hra_bezi) : hrajSkladby(vidno.map((y) => y.id), i))} oblub={(i) => prepniOblubenu('oblubeneSkladby', vidno[i]!.id)} ponuka={(e, i) => ponukaSkladby(e, vidno[i]!.id, navyse?.(vidno[i]!.id))} />
