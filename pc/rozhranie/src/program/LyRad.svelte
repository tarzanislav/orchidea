<script lang="ts">
  import Rad from '../komponenty/lyra/Rad.svelte'
  import PrazdneMiesto from '../komponenty/PrazdneMiesto.svelte'
  import { hra } from './hra.svelte'
  import { minuty, obalSkladby, obaly, rad, skladieb } from './ly.svelte'
  import { novyZoznam, ponukaSkladby } from './lyUkony.svelte'
  import { obnov } from './stav.svelte'
  /* Rad drží motor; stránka z neho berie len to, čo vidno, a posiela až hotové poradie. */
  const h = $derived(rad.h), p = rad.polozky, pohyb = !matchMedia('(prefers-reduced-motion: reduce)').matches
  let rozsah = $state.raw<[number, number]>([0, 0])
  $effect(() => { void obnov() })
  $effect(() => { const [a, b] = rozsah; obaly.ukaz({ obal: Array.from({ length: b - a }, (_, i) => p.na(a + i)).filter((s) => s?.obal).map((s) => s!.album_kluc) }, 'rad') })
  $effect(() => () => obaly.ukaz({}, 'rad'))
</script>

{#snippet obal(i: number)}{@const o = obalSkladby(p.na(i))}{#if o}<img src={o} alt="" />{/if}{/snippet}
{#snippet prazdne()}<PrazdneMiesto ikona="zoznam" kresba="hudba-a-divadlo" nadpis="V rade nič nie je" text="Prehraj album alebo skladbu a ďalšie sa zaradia za ňu." />{/snippet}
{#if h}<Rad pocet={h.celkom} polozka={(i) => { const s = p.na(i); return s && { k: s.k, nazov: s.nazov, autor: s.interpret, zla: s.chyba } }} teraz={h.teraz ?? -1} bezi={hra.bezi} sucet={`${skladieb(h.celkom)}, ešte ${minuty(h.zostava_s)}`}
  nahodne={h.nahodne} opakovat={h.opakovat === 'nie' ? '' : h.opakovat} prepniNahodne={rad.nahodne} prepniOpakovat={rad.opakovat} hraj={(i) => (i === h.teraz ? hra.prepni() : void rad.uprav('pusti', { k: p.na(i)!.k }))}
  presun={(k, na) => void rad.uprav('presun', { k, na })} odober={(k) => void rad.uprav('odober', { k })} ponuka={(e, i) => ponukaSkladby(e, p.na(i)!)} uloz={() => void novyZoznam('Nový zoznam', { druh: 'rad' })} vyprazdni={() => void rad.uprav('vyprazdni')}
  {obal} {prazdne} {pohyb} vidno={(a, b) => { rozsah = [a, b]; p.vidno(a, b) }} />{/if}
