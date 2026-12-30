<script lang="ts">
  import { app, fronta, prepniNahodne, prepniOpakovat, zvacsi } from '../lib/stav.svelte'
  import { prehravacNavrhu } from '../navrh/prehravac.svelte'
  import Ikona from './Ikona.svelte'
  import Obraz from './Obraz.svelte'
  import ListaPrehravaca from './prehravac/ListaPrehravaca.svelte'
  import RadSkladieb from './RadSkladieb.svelte'
  /** Lišta dole s vymyslenými údajmi. */
  const h = $derived(app.hra!), model = prehravacNavrhu(false)
  const o = $derived(h.titul ?? h.album ?? h.stanica)
  const hudba = $derived(h.druh === 'hudba')
</script>

{#snippet obal()}{#if o}<Obraz scena={o.scena} paleta={o.paleta} />{:else}<i style:background={h.radio?.farba} class:farba={h.radio}><Ikona meno="radio" v={24} /></i>{/if}{/snippet}
{#snippet stredPred()}{#if hudba}<button class="tl tiche ikona navyse" aria-pressed={fronta.nahodne} onclick={prepniNahodne} aria-label="Náhodné poradie" title="Náhodné poradie"><Ikona meno="nahodne" v={18} /></button>{/if}{/snippet}
{#snippet stredPo()}{@const text = fronta.opakovat === 'jednu' ? 'Opakuje sa skladba' : fronta.opakovat ? 'Opakuje sa všetko' : 'Opakovať'}{#if hudba}<button class="tl tiche ikona navyse" aria-pressed={!!fronta.opakovat} onclick={prepniOpakovat} aria-label={text} title={text}><Ikona meno="opakovat" v={18} />{#if fronta.opakovat === 'jednu'}<sup>1</sup>{/if}</button>{/if}{/snippet}
{#snippet navyse()}{#if hudba}<button class="tl tiche ikona" data-rad aria-expanded={app.radVidno} aria-pressed={app.radVidno} onclick={() => (app.radVidno = !app.radVidno)} aria-label="Rad skladieb" title="Rad skladieb"><Ikona meno="zoznam" /></button>{/if}{/snippet}

<ListaPrehravaca m={model.m} {obal} zvacsi={() => zvacsi(true)} zavri={() => (app.hra = null)} roh={h.druh === 'tv' || h.druh === 'video' ? { je: app.okienko, prepni: () => zvacsi(false, !app.okienko) } : undefined} {stredPred} {stredPo} {navyse} />
{#if app.radVidno && hudba}<aside class="fronta" aria-label="Rad skladieb"><div class="zahl"><h2>Rad skladieb</h2><button class="tl tiche ikona" onclick={() => (app.radVidno = false)} aria-label="Zavrieť" title="Zavrieť"><Ikona meno="x" v={18} /></button></div><RadSkladieb /></aside>{/if}

<style>
  .fronta { position: fixed; right: 14px; bottom: 94px; z-index: 30; display: flex; flex-direction: column; width: 380px; max-width: calc(100% - 28px); max-height: min(620px, calc(100% - 200px)); padding: 12px 16px 14px; border-radius: 20px; background: var(--plocha); box-shadow: var(--tien), 0 0 0 1px var(--ciara-2); animation: hore 0.16s var(--plynule); } @keyframes hore { from { opacity: 0; transform: translateY(10px); } } .zahl { display: flex; align-items: center; justify-content: space-between; margin-bottom: 8px; } .farba { color: #fff; } sup { position: absolute; margin: -12px 0 0 22px; font-size: 11px; font-weight: 800; }
</style>
