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
  /** Prehrávač s vymyslenými údajmi. Obraz a hudba majú to isté ovládanie, hudba si dopĺňa svoje tlačidlá. */
  const h = $derived(app.hra!), model = prehravacNavrhu(true)
  const o = $derived(h.titul ?? h.album ?? h.stanica ?? stanice[0]!)
  const obraz = $derived(h.druh === 'video' || h.druh === 'tv'), hudba = $derived(h.druh === 'hudba')
  const idSkladby = $derived(hudba ? `${h.album!.id}-${h.skladba}` : '')
  const oblubena = $derived(hudba ? app.oblubeneSkladby.includes(idSkladby) : !!h.radio && app.oblubeneRadia.includes(h.radio.id))
</script>

{#snippet pozadie()}{#if !obraz && app.ano.vizualizer}<div class="viz" class:stojiV={!app.hra_bezi} aria-hidden="true">{#each Array.from({ length: 56 }, (_, i) => i) as i (i)}<i style:--v={0.25 + ((i * 37) % 70) / 100} style:animation-delay={`${-((i * 53) % 90) / 60}s`}></i>{/each}</div>{/if}{/snippet}
{#snippet platno()}{#if h.radio}<span class="rlogo" style:background={h.radio.farba}><Ikona meno="radio" v={120} /></span>{:else}<Obraz scena={o.scena} paleta={o.paleta} />{/if}{/snippet}
{#snippet ukazka(x: number | null)}<Obraz scena={o.scena} paleta={o.paleta} semienko={x === null ? h.diel![1] + 6 : Math.round(x * 12)} />{/snippet}
{#snippet stredPred()}{#if hudba}<button class="tl tiche ikona velke" aria-pressed={fronta.nahodne} onclick={prepniNahodne} aria-label="Náhodné poradie" title="Náhodné poradie"><Ikona meno="nahodne" v={21} /></button>{/if}{/snippet}
{#snippet stredPo()}{@const text = fronta.opakovat === 'jednu' ? 'Opakuje sa skladba' : fronta.opakovat ? 'Opakuje sa všetko' : 'Opakovať'}{#if hudba}<button class="tl tiche ikona velke" aria-pressed={!!fronta.opakovat} onclick={prepniOpakovat} aria-label={text} title={text}><Ikona meno="opakovat" v={21} />{#if fronta.opakovat === 'jednu'}<sup>1</sup>{/if}</button>{/if}{/snippet}
{#snippet vpravo(panel: (x: Bocne) => void)}{#if !obraz}<button class="tl tiche ikona velke" aria-pressed={oblubena} onclick={() => (hudba ? prepniOblubenu('oblubeneSkladby', idSkladby) : h.radio && prepniOblubenu('oblubeneRadia', h.radio.id))} aria-label="Obľúbené" title={oblubena ? 'Odobrať z obľúbených' : 'Pridať k obľúbeným'}><Ikona meno={oblubena ? 'plna' : 'hviezda'} v={23} /></button>
  {#if hudba}<button class="tl tiche ikona velke" aria-expanded={app.bocne === 'zoznam'} onclick={() => panel('zoznam')} aria-label="Rad skladieb" title="Rad skladieb (Z)"><Ikona meno="zoznam" v={23} /></button>{/if}
  <button class="tl tiche ikona velke" aria-expanded={app.bocne === 'nastavenia'} onclick={() => panel('nastavenia')} aria-label="Zvuk" title="Zvuk"><Ikona meno="nastavenia" v={23} /></button>{/if}{/snippet}
{#snippet zap(k: 'ladenie' | 'vizualizer' | 'hlasitostVyrovnat', n: string, t: string)}<label class="zap"><span>{n}<small>{t}</small></span><input type="checkbox" role="switch" id={`zvuk-${k}`} bind:checked={app.ano[k]} /></label>{/snippet}
{#snippet obrazDielu(_: string, i: number)}<Obraz scena={o.scena} paleta={o.paleta} semienko={i + 5} />{/snippet}
{#snippet panel(b: Bocne)}
  {#if b === 'zoznam' && hudba}<RadSkladieb />
  {:else if b === 'zoznam' && h.vlastne}{@const x = h.vlastne}<SuboryPanel subory={x.z.map((v) => ({ id: String(v.k), nazov: v.nazov, udaj: v.dlzka.replace(/^0 h /, '') }))} je={String(x.z[x.i]!.k)} vyber={(id) => { hrajVlastne(x.odkial, x.z, x.z.findIndex((v) => String(v.k) === id)); app.bocne = 'zoznam' }} nahodne={app.nahodneVidea} prepniNahodne={prepniNahodneVidea} />
  {:else if b === 'zoznam' && h.diel}<DielyPanel diely={diely.map(([nazov, udaj], i) => ({ id: String(i), cislo: i + 1, nazov, udaj }))} je={String(h.diel[1])} vyber={(i) => { hrajDiel(h.titul!, h.diel![0], +i); app.bocne = 'zoznam' }} obraz={obrazDielu} />
  {:else if b === 'zoznam'}<StanicePanel stanice={staniceSkupiny(app.skupina).map((s) => stanicaNavrhu(s.id))} je={h.stanica?.id} prave={praveNavrhu} vyber={(s) => { hrajStanicu(stanice.find((x) => x.id === s.id)!); app.bocne = 'zoznam' }} />
  {:else}<section>{@render zap('hlasitostVyrovnat', 'Vyrovnať hlasitosť', 'Všetko znie rovnako nahlas')}{@render zap('ladenie', 'Ladenie 432 Hz', 'Všetko znie o kúsok nižšie')}{@render zap('vizualizer', 'Vizualizér', 'Pohyb v rytme, po 10 minútach zhasne')}</section>
    <section class="ciara"><div class="krok"><span>Nameraný tón A</span><span class="cisla">{app.ano.ladenie ? '432,1' : '440,3'} Hz</span></div>{#if hudba}<div class="krok"><span>Kvalita</span><span>{h.album!.kvalita}</span></div>{:else if h.radio?.kvalita}<div class="krok"><span>Kvalita</span><span>{h.radio.kvalita}</span></div>{/if}</section>{/if}
{/snippet}

<Ovladanie m={model.m} bind:bocne={app.bocne} spi={!!app.hladanie} hudba={!obraz} ton={h.radio?.farba ?? h.album?.paleta[1]} karty={kartyNavrhu()} {pozadie} {platno} {ukazka} {panel} {stredPred} {stredPo} {vpravo} />

<style>
  .viz { position: absolute; inset: auto 0 150px; display: flex; align-items: flex-end; justify-content: center; gap: 7px; height: 34vh; padding: 0 5vw; } :global(.s-panelom) .viz { right: 384px; } .viz i { flex: 1; max-width: 16px; height: 100%; border-radius: 6px 6px 0 0; background: linear-gradient(color-mix(in oklab, var(--ton), #fff 45%), transparent); opacity: 0.5; transform-origin: bottom; transform: scaleY(0.06); animation: skac 0.62s ease-in-out infinite alternate; } .stojiV i { animation-play-state: paused; } @keyframes skac { to { transform: scaleY(var(--v)); } }
  :global([data-pohyb='nie']) .viz i { animation: none; transform: scaleY(calc(var(--v) * 0.5)); }
  .zap input { appearance: none; flex: none; width: 42px; height: 25px; margin: 0; border-radius: 13px; background: rgb(255 255 255 / 0.34); cursor: pointer; } .zap input::before { content: ''; display: block; width: 19px; height: 19px; margin: 3px; border-radius: 50%; background: #fff; transition: transform 0.18s var(--plynule); } .zap input:checked { background: var(--akcent-nad); } .zap input:checked::before { transform: translateX(17px); }
  .rlogo { display: grid; place-items: center; height: 100%; color: #fff; } sup { position: absolute; margin: -14px 0 0 24px; font-size: 11px; font-weight: 800; }
  .zap { display: flex; align-items: center; gap: 14px; min-height: 58px; padding: 6px 10px; border-radius: 10px; font-weight: 600; cursor: pointer; } .zap:hover { background: var(--plocha-2); } .zap > span { flex: 1; } .zap small { display: block; font-size: 13.5px; font-weight: 500; color: var(--text-2); }
  .ciara { margin-top: 16px; padding-top: 10px; border-top: 1px solid rgb(255 255 255 / 0.16); } .krok { display: flex; align-items: center; justify-content: space-between; min-height: 48px; padding: 0 0 0 10px; font-weight: 550; }
</style>
