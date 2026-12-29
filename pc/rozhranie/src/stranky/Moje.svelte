<script lang="ts">
  import Plagat from '../komponenty/Plagat.svelte'
  import Prazdne from '../komponenty/Prazdne.svelte'
  import MojeTv from '../komponenty/program/MojeTv.svelte'
  import { chod, hrajStanicu, app, oznam, staniceSkupiny } from '../lib/stav.svelte'
  import { stanice, teraz, tituly, vZdroji } from '../lib/udaje'
  import { stanicaNavrhu } from '../navrh/program.svelte'
  /** Obľúbené a História v Televízii s vymyslenými údajmi. */
  let { co }: { co: 'tvoblubene' | 'tvhistoria' } = $props()
  const obl = $derived(co === 'tvoblubene')
  let historia = $state(true)
  const najdi = (id: string) => stanice.find((s) => s.id === id)!
  const st = $derived(obl ? staniceSkupiny('Môj program').map((s) => s.id) : historia ? ['luna', 'fatra', 'orbis', 'arena', 'x24', 'dunaj'].filter(najdi) : [])
  const tt = $derived(tituly.filter((t) => vZdroji(t, 'IPTV') && (obl ? app.oblubeneTituly.includes(t.id) : historia && (t.priebeh || app.pozrete.includes(t.id)))))
  const podla = $derived<Record<string, typeof tituly>>({ film: tt.filter((t) => t.druh === 'film'), serial: tt.filter((t) => t.druh === 'serial') })
</script>

{#snippet titul(druh: string, i: number)}{@const t = podla[druh]![i]}{#if t}<Plagat {t} />{/if}{/snippet}
{#snippet prazdne()}<Prazdne ikona={obl ? 'hviezda' : 'archiv'} kresba={obl ? 'prazdny-stol' : 'stary-den-sa-nenasiel'} nadpis={obl ? 'Obľúbené zatiaľ nemáš' : 'Zatiaľ si nič nesledoval'} text={obl ? 'Klikni na hviezdičku pri stanici, filme alebo seriáli.' : 'Stanice, filmy a seriály, ktoré prehráš, sa ukážu tu.'}><button class="tl" onclick={() => chod('ziva')}>Živá TV</button></Prazdne>{/snippet}

<MojeTv nadpis={obl ? 'Obľúbené' : 'História'} vymazat={obl ? undefined : () => { historia = false; oznam('História je vymazaná') }} nadpisStanic={obl ? 'Môj program' : 'Stanice'} stanice={st.map(stanicaNavrhu)} zostavit={obl ? () => chod('mojprogram') : undefined}
  bezi={(s) => teraz(najdi(s.id))?.nazov ?? 'Bez programu'} otvor={(s) => hrajStanicu(najdi(s.id))} tituly={[{ id: 'film', nadpis: 'Filmy', pocet: podla.film!.length }, { id: 'serial', nadpis: 'Seriály', pocet: podla.serial!.length }]} {titul} {prazdne} />
