<script lang="ts">
  import { app, fronta, prepniNahodne, prepniOpakovat, zvacsi } from '../lib/stav.svelte'
  import { prehravacNavrhu } from '../navrh/prehravac.svelte'
  import Ikona from './Ikona.svelte'
  import Obraz from './Obraz.svelte'
  import ListaPrehravaca from './prehravac/ListaPrehravaca.svelte'
  import RadOkno from './lyra/RadOkno.svelte'
  import TlacidloRadu from './lyra/TlacidloRadu.svelte'
  import RadSkladieb from './RadSkladieb.svelte'
  /** Lišta dole s vymyslenými údajmi. */
  const h = $derived(app.hra!), model = prehravacNavrhu(false)
  const o = $derived(h.titul ?? h.album ?? h.stanica)
  const hudba = $derived(h.druh === 'hudba')
</script>

{#snippet obal()}{#if o}<Obraz scena={o.scena} paleta={o.paleta} />{:else}<i style:background={h.radio?.farba} class:farba={h.radio}><Ikona meno="radio" v={24} /></i>{/if}{/snippet}
{#snippet stredPred()}{#if hudba}<TlacidloRadu co="nahodne" je={fronta.nahodne ? 'ano' : ''} klik={prepniNahodne} />{/if}{/snippet}
{#snippet stredPo()}{#if hudba}<TlacidloRadu co="opakovat" je={fronta.opakovat} klik={prepniOpakovat} />{/if}{/snippet}
{#snippet navyse()}{#if hudba}<button class="tl tiche ikona" data-rad aria-expanded={app.radVidno} aria-pressed={app.radVidno} onclick={() => (app.radVidno = !app.radVidno)} aria-label="Rad skladieb" title="Rad skladieb"><Ikona meno="zoznam" /></button>{/if}{/snippet}

<ListaPrehravaca m={model.m} {obal} zvacsi={() => zvacsi(true)} zavri={() => (app.hra = null)} roh={h.druh === 'tv' || h.druh === 'video' ? { je: app.okienko, prepni: () => zvacsi(false, !app.okienko) } : undefined} {stredPred} {stredPo} {navyse} />
{#if app.radVidno && hudba}<RadOkno zavri={() => (app.radVidno = false)}><RadSkladieb /></RadOkno>{/if}

<style>.farba { color: #fff; }</style>
