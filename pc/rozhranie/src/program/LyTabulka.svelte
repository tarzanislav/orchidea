<script lang="ts">
  import TabulkaSkladieb from '../komponenty/lyra/TabulkaSkladieb.svelte'
  import type { Ukon } from '../lib/ukony.svelte'
  import { hra } from './hra.svelte'
  import { dlzka, hrajSkladbu, jeHrana, obalSkladby, obaly, oblubene, prepniOblubene } from './ly.svelte'
  import type { Tabulka } from './lyStrany.svelte'
  import { ponukaSkladby } from './lyUkony.svelte'
  import type { LySkladba } from './most'
  /** Skutočné skladby v spoločnej tabuľke. */
  let { t, najviac, album = true, autor = true, zorad = false, disky = false, navyse, kto = 'tabulka' }: { t: Tabulka; /** ukázať len začiatok */ najviac?: number; album?: boolean; autor?: boolean; zorad?: boolean; /** nadpisy Disk 1, Disk 2 */ disky?: boolean; navyse?: (s: LySkladba) => Ukon[]; kto?: string } = $props()
  const pocet = $derived(Math.min(najviac ?? Infinity, t.celkom ?? 0))
  let rozsah = $state.raw<[number, number]>([0, 0])
  $effect(() => { const [a, b] = rozsah, k = kto; obaly.ukaz({ obal: album ? Array.from({ length: Math.max(0, Math.min(b, pocet) - a) }, (_, i) => t.na(a + i)).filter((s) => s?.obal).map((s) => s!.album_kluc) : [] }, k) })
  $effect(() => { const k = kto; return () => obaly.ukaz({}, k) })
  const nadpis = (i: number, s: LySkladba) => (disky && s.disk !== null && t.na(i - 1)?.disk !== s.disk ? `Disk ${s.disk}` : undefined)
</script>

{#snippet obal(i: number)}{@const s = t.na(i)}{@const o = obalSkladby(s)}{#if o}<img src={o} alt="" />{/if}{/snippet}
<TabulkaSkladieb {pocet} bezi={hra.bezi} {album} {autor} podla={t.podla} zorad={zorad ? t.zorad : undefined} {obal} vidno={(a, b) => { rozsah = [a, b]; t.vidno(a, Math.min(b, pocet)) }}
  riadok={(i) => { const s = t.na(i); return s && { id: s.kluc, cislo: s.cislo, nazov: s.nazov, autor: s.interpret, album: s.album, cas: dlzka(s.trvanie_s), hra: jeHrana(s.kluc), oblubena: oblubene(s.kluc, s.oblubena), nadpis: nadpis(i, s) } }}
  hraj={(i) => hrajSkladbu(t.co, i, t.na(i)!)} oblub={(i) => { const s = t.na(i)!; prepniOblubene(s.kluc, s.oblubena) }} ponuka={(e, i) => { const s = t.na(i)!; ponukaSkladby(e, s, navyse?.(s)) }} />
