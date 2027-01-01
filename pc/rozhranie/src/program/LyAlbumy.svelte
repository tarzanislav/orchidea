<script lang="ts">
  import AlbumK from '../komponenty/lyra/AlbumK.svelte'
  import Mriezka from '../komponenty/Mriezka.svelte'
  import { hra } from './hra.svelte'
  import { cesta, hraAlbum, hrajAlbum, obaly } from './ly.svelte'
  import { ponukaAlbumu } from './lyUkony.svelte'
  import type { LyAlbum } from './most'
  /** Mriežka albumov; kreslí sa len to, čo vidno. */
  let { pocet, na, vidno, rok = false, kto = 'albumy' }: { pocet: number; na: (i: number) => LyAlbum | undefined; vidno?: (od: number, po: number) => void; /** pod názvom rok namiesto interpreta */ rok?: boolean; kto?: string } = $props()
  let rozsah = $state.raw<[number, number]>([0, 0]), mriezka: Mriezka | undefined = $state()
  $effect(() => { const [a, b] = rozsah, k = kto; obaly.ukaz({ obal: Array.from({ length: Math.max(0, Math.min(b, pocet) - a) }, (_, i) => na(a + i)).filter((x) => x?.obal).map((x) => x!.kluc) }, k) })
  $effect(() => { const k = kto; return () => obaly.ukaz({}, k) })
  export const skoc = (i: number) => mriezka?.skoc(i)
</script>

<Mriezka {pocet} tvorec bind:this={mriezka} vidno={(a, b) => { rozsah = [a, b]; vidno?.(a, b) }}>{#snippet prvok(i: number)}{@const a = na(i)}{#if a}{@const o = obaly.daj('obal', a.kluc)}{#snippet obal()}<img src={o} alt="" />{/snippet}<AlbumK nazov={a.nazov} pod={rok ? String(a.rok ?? '') : a.interpret} hra={hraAlbum(a.kluc)} bezi={hra.bezi} obraz={o ? obal : undefined} otvor={() => cesta.otvor('album', a.kluc)} hraj={() => hrajAlbum(a)} ponuka={(e) => ponukaAlbumu(e, a)} />{:else}<span class="caka"></span>{/if}{/snippet}</Mriezka>

<style>.caka { display: block; aspect-ratio: 1; border-radius: 14px; background: var(--plocha-2); }</style>
