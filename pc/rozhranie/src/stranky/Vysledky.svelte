<script lang="ts">
  import Plagat from '../komponenty/Plagat.svelte'
  import Prazdne from '../komponenty/Prazdne.svelte'
  import VysledkyTv from '../komponenty/program/VysledkyTv.svelte'
  import { dniArchivu } from '../lib/slovnik'
  import { app, cisty, hladaj, hrajStanicu, modul } from '../lib/stav.svelte'
  import { podrobnosti, stanice, teraz, tituly, vZdroji, type Stanica } from '../lib/udaje'
  import { stanicaNavrhu } from '../navrh/program.svelte'
  /** Výsledky hľadania z ľavej ponuky s vymyslenými údajmi, v Televízii aj v Kinovni. */
  const tv = $derived(modul() === 'tv')
  const q = $derived(cisty(app.hladane.trim()))
  const podla = (id: string): Stanica => stanice.find((s) => s.id === id)!
  const st = $derived(tv ? stanice.filter((s) => cisty(s.nazov).includes(q)).concat(stanice.filter((s) => !cisty(s.nazov).includes(q) && cisty(teraz(s)?.nazov ?? '').includes(q))).map((s) => stanicaNavrhu(s.id)) : null)
  const tt = $derived(tituly.filter((t) => vZdroji(t, tv ? 'IPTV' : 'Kinovna') && cisty(`${t.nazov} ${podrobnosti(t).original}`).includes(q)))
  const z = $derived({ film: tt.filter((t) => t.druh === 'film'), serial: tt.filter((t) => t.druh === 'serial') })
</script>

{#snippet titul(id: string, i: number)}{@const t = z[id as 'film' | 'serial'][i]}{#if t}<Plagat {t} />{/if}{/snippet}
{#snippet prazdne()}<Prazdne ikona="hladat" nadpis="Nič sa nenašlo" text={tv ? 'Takú stanicu, film ani seriál v televízii nemáš. Hľadanie hore prejde aj Kinovnu a hudbu.' : 'Taký film ani seriál v Kinovni nie je. Hľadanie hore prejde aj televíziu a hudbu.'}><button class="tl" onclick={() => hladaj('')}>Zmazať hľadanie</button></Prazdne>{/snippet}

<VysledkyTv text={app.hladane.trim()} stanice={st} podStanicou={(s) => { const x = podla(s.id); return `${teraz(x)?.nazov ?? 'Bez programu'} · ${x.archiv ? `archív ${dniArchivu(x.archiv)}` : dniArchivu(0)}` }} otvor={(s) => hrajStanicu(podla(s.id))} tituly={[{ id: 'film', nadpis: 'Filmy', pocet: z.film.length }, { id: 'serial', nadpis: 'Seriály', pocet: z.serial.length }]} {titul} {prazdne} />
