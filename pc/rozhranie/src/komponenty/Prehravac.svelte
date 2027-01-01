<script lang="ts">
  import { app, fronta, hrajDiel, hrajStanicu, hrajVlastne, prepniNahodneVidea, prepniNahodne, prepniOblubenu, prepniOpakovat, staniceSkupiny } from '../lib/stav.svelte'
  import { diely, stanice } from '../lib/udaje'
  import { kartyNavrhu } from '../navrh/kostra.svelte'
  import { prehravacNavrhu } from '../navrh/prehravac.svelte'
  import { praveNavrhu, stanicaNavrhu } from '../navrh/program.svelte'
  import Ikona from './Ikona.svelte'
  import Obraz from './Obraz.svelte'
  import DielyPanel from './prehravac/DielyPanel.svelte'
  import Ovladanie from './prehravac/Ovladanie.svelte'
  import type { Bocne } from './prehravac/prehravac'
  import SuboryPanel from './prehravac/SuboryPanel.svelte'
  import StanicePanel from './prehravac/StanicePanel.svelte'
  import RadSkladieb from './RadSkladieb.svelte'
  import TlacidloRadu from './lyra/TlacidloRadu.svelte'
  import Vizualizer from './lyra/Vizualizer.svelte'
  import ZvukHudby from './lyra/ZvukHudby.svelte'
  /** Prehrávač s vymyslenými údajmi. Obraz a hudba majú to isté ovládanie, hudba si dopĺňa svoje tlačidlá. */
  const h = $derived(app.hra!), model = prehravacNavrhu(true)
  const o = $derived(h.titul ?? h.album ?? h.stanica ?? stanice[0]!)
  const obraz = $derived(h.druh === 'video' || h.druh === 'tv'), hudba = $derived(h.druh === 'hudba')
  const idSkladby = $derived(hudba ? `${h.album!.id}-${h.skladba}` : '')
  const ZVUK = [['hlasitostVyrovnat', 'Vyrovnať hlasitosť', 'Všetko znie rovnako nahlas'], ['ladenie', 'Ladenie 432 Hz', 'Všetko znie o kúsok nižšie'], ['vizualizer', 'Vizualizér', 'Pohyb v rytme, po 10 minútach zhasne']] as const
  const oblubena = $derived(hudba ? app.oblubeneSkladby.includes(idSkladby) : !!h.radio && app.oblubeneRadia.includes(h.radio.id))
</script>

{#snippet pozadie()}{#if !obraz && app.ano.vizualizer}<Vizualizer stoji={!app.hra_bezi} />{/if}{/snippet}
{#snippet platno()}{#if h.radio}<span class="rlogo" style:background={h.radio.farba}><Ikona meno="radio" v={120} /></span>{:else}<Obraz scena={o.scena} paleta={o.paleta} />{/if}{/snippet}
{#snippet ukazka(x: number | null)}<Obraz scena={o.scena} paleta={o.paleta} semienko={x === null ? h.diel![1] + 6 : Math.round(x * 12)} />{/snippet}
{#snippet stredPred()}{#if hudba}<TlacidloRadu co="nahodne" velke je={fronta.nahodne ? 'ano' : ''} klik={prepniNahodne} />{/if}{/snippet}
{#snippet stredPo()}{#if hudba}<TlacidloRadu co="opakovat" velke je={fronta.opakovat} klik={prepniOpakovat} />{/if}{/snippet}
{#snippet vpravo(panel: (x: Bocne) => void)}{#if !obraz}<button class="tl tiche ikona velke" aria-pressed={oblubena} onclick={() => (hudba ? prepniOblubenu('oblubeneSkladby', idSkladby) : h.radio && prepniOblubenu('oblubeneRadia', h.radio.id))} aria-label="Obľúbené" title={oblubena ? 'Odobrať z obľúbených' : 'Pridať k obľúbeným'}><Ikona meno={oblubena ? 'plna' : 'hviezda'} v={23} /></button>
  {#if hudba}<button class="tl tiche ikona velke" aria-expanded={app.bocne === 'zoznam'} onclick={() => panel('zoznam')} aria-label="Rad skladieb" title="Rad skladieb (Z)"><Ikona meno="zoznam" v={23} /></button>{/if}
  <button class="tl tiche ikona velke" aria-expanded={app.bocne === 'nastavenia'} onclick={() => panel('nastavenia')} aria-label="Zvuk" title="Zvuk"><Ikona meno="nastavenia" v={23} /></button>{/if}{/snippet}
{#snippet obrazDielu(_: string, i: number)}<Obraz scena={o.scena} paleta={o.paleta} semienko={i + 5} />{/snippet}
{#snippet panel(b: Bocne)}
  {#if b === 'zoznam' && hudba}<RadSkladieb />
  {:else if b === 'zoznam' && h.vlastne}{@const x = h.vlastne}<SuboryPanel subory={x.z.map((v) => ({ id: String(v.k), nazov: v.nazov, udaj: v.dlzka.replace(/^0 h /, '') }))} je={String(x.z[x.i]!.k)} vyber={(id) => { hrajVlastne(x.odkial, x.z, x.z.findIndex((v) => String(v.k) === id)); app.bocne = 'zoznam' }} nahodne={app.nahodneVidea} prepniNahodne={prepniNahodneVidea} />
  {:else if b === 'zoznam' && h.diel}<DielyPanel diely={diely.map(([nazov, udaj], i) => ({ id: String(i), cislo: i + 1, nazov, udaj }))} je={String(h.diel[1])} vyber={(i) => { hrajDiel(h.titul!, h.diel![0], +i); app.bocne = 'zoznam' }} obraz={obrazDielu} />
  {:else if b === 'zoznam'}<StanicePanel stanice={staniceSkupiny(app.skupina).map((s) => stanicaNavrhu(s.id))} je={h.stanica?.id} prave={praveNavrhu} vyber={(s) => { hrajStanicu(stanice.find((x) => x.id === s.id)!); app.bocne = 'zoznam' }} />
  {:else}<ZvukHudby prepinace={ZVUK.map(([id, nazov, opis]) => ({ id, nazov, opis, je: app.ano[id], zmen: (ano) => (app.ano[id] = ano) }))} riadky={[['Nameraný tón A', `${app.ano.ladenie ? '432,1' : '440,3'} Hz`], ...((hudba ? [['Kvalita', h.album!.kvalita]] : h.radio?.kvalita ? [['Kvalita', h.radio.kvalita]] : []) as [string, string][])]} />{/if}
{/snippet}

<Ovladanie m={model.m} bind:bocne={app.bocne} spi={!!app.hladanie} hudba={!obraz} ton={h.radio?.farba ?? h.album?.paleta[1]} karty={kartyNavrhu()} {pozadie} {platno} {ukazka} {panel} {stredPred} {stredPo} {vpravo} />

<style>
  .rlogo { display: grid; place-items: center; height: 100%; color: #fff; }
</style>
