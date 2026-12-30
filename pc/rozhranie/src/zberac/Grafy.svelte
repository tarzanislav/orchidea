<script lang="ts">
  import Cislo from './Cislo.svelte'
  import Graf from './Graf.svelte'
  import OznamServera from './OznamServera.svelte'
  import PrazdnaStrana from './PrazdnaStrana.svelte'
  import { trvanie } from '../lib/slovnik'
  import { hodnota, sk, type Moznosti, type Rad } from './graf'
  import type { Grafy } from './most'
  import { chod, farba, krabicka, menoCisla, okno, type DruhGrafu } from './stav.svelte'
  let { obsah: o }: { obsah: Grafy | null } = $props()
  type Jeden = Exclude<DruhGrafu, 'vsetky'>
  const DRUHY: [DruhGrafu, string][] = [['teplota', 'Teplota merania'], ['najvyssia', 'Najvyššia teplota'], ['hevc', 'Výkon HEVC 1080p'], ['aktivita', 'Aktivita'], ['vsetky', 'Všetky štyri']]
  const POPIS: Record<Jeden, [string, string]> = {
    teplota: ['Teplota počas posledného merania', '°C, minúty od začiatku merania'], najvyssia: ['Najvyššia teplota merania', '°C, posledných 14 dní'],
    hevc: ['Výkon videa HEVC 1080p', 'snímok za sekundu, podľa verzie systému'], aktivita: ['Aktivita', 'počet meraní za deň, posledných 14 dní'],
  }
  const krabicky = $derived(o ? [...new Set([o.teplota, o.najvyssia, o.hevc.rady, o.aktivita.rady].flatMap((r) => r.map((x) => x.c)))].sort((a, b) => a - b) : [])
  const rad = (c: number, body: Rad['body']): Rad => ({ c, farba: farba(c), meno: menoCisla(c), body })
  const poradie = (r: { c: number; body: (number | null)[] }[]) => r.map((x) => rad(x.c, x.body.map((v, i) => [i, v])))
  /** Os času merania: krabičky merajú rôzne dlho, najmenej sa ukáže 12 minút. */
  const minuty = $derived.by(() => {
    const najviac = Math.max(12, ...(o?.teplota ?? []).map((r) => r.body.at(-1)?.[0] ?? 0)), krok = [2, 5, 10, 20, 60].find((k) => najviac / k <= 7.5) ?? 60, koniec = Math.ceil(najviac / krok) * krok
    return Array.from({ length: koniec / krok + 1 }, (_, i) => i * krok)
  })
  function moznosti(d: Jeden, g: Grafy): Moznosti {
    const popis = POPIS[d].join(', '), konce = d !== 'aktivita'
    const m: Moznosti = d === 'teplota' ? { popis, konce, jedn: '°C', pasma: true, rady: g.teplota.map((r) => rad(r.c, r.body)), x0: 0, x1: minuty.at(-1), xPopisy: minuty.map((v) => [v, v ? trvanie(v) : 'začiatok']), xText: (v) => { const s = Math.round(v * 60); return `${trvanie(Math.floor(s / 60))} ${String(s % 60).padStart(2, '0')} s` } }
      : d === 'najvyssia' ? { popis, konce, jedn: '°C', pasma: true, rady: poradie(g.najvyssia), x: g.dni }
      : d === 'hevc' ? { popis, konce, jedn: 'snímok/s', /* krabička nezmeria každú verziu */ spoj: true, rady: poradie(g.hevc.rady), x: g.hevc.verzie, xNazov: g.hevc.nazvy.map((n) => `verzia ${n}`), ref: [24, 'film potrebuje 24'] }
      : { popis, jedn: '×', des: 0, stlpce: true, rady: poradie(g.aktivita.rady), x: g.dni, znacky: g.aktivita.aktualizacie }
    return { ...m, rady: m.rady.filter((r) => !okno.skryte.includes(r.c)) }
  }
  const prepni = (c: number) => (okno.skryte = okno.skryte.includes(c) ? okno.skryte.filter((x) => x !== c) : [...okno.skryte, c])
</script>

{#snippet tabulka(d: Jeden, m: Moznosti)}
  {@const xs = m.x ? m.x.map((t, i): [number, string] => [i, m.xNazov?.[i].replace('verzia ', '') ?? t]) : minuty.map((v): [number, string] => [v, trvanie(v)])}
  <table><thead><tr><th>{d === 'hevc' ? 'Verzia' : d === 'teplota' ? 'Čas merania' : 'Deň'}</th>{#each m.rady as r (r.c)}<th class="c"><Cislo c={r.c} male /></th>{/each}</tr></thead>
    <tbody>{#each xs as [x, t] (x)}<tr><td>{t}</td>{#each m.rady as r (r.c)}{@const v = hodnota(r, x, m.x ? 0 : 0.25)}<td class="c">{v == null ? '–' : sk(v, m.des ?? 1)}</td>{/each}</tr>{/each}</tbody></table>
{/snippet}
{#snippet jeden(d: Jeden, g: Grafy, maly = false)}
  {@const m = moznosti(d, g)}
  <div class="karta graf-obal"><h3>{POPIS[d][0]}<small>{POPIS[d][1]}</small></h3>
    {#if okno.tabulka}{@render tabulka(d, m)}{:else}<Graf o={m} trieda={maly ? 'maly' : ''} />{#if d === 'aktivita'}<p class="pozn" style="margin-top:4px">◆ nad stĺpcom = v ten deň prebehla aktualizácia (číslo: koľko krabičiek).</p>{/if}{/if}</div>
{/snippet}

<div class="stranka">
  <div class="hlava"><h1 tabindex="-1">Grafy</h1><span class="volno"></span>
    {#if o}<div class="segment" role="group" aria-label="Zobrazenie"><button aria-pressed={!okno.tabulka} onclick={() => (okno.tabulka = false)}>Graf</button><button aria-pressed={okno.tabulka} onclick={() => (okno.tabulka = true)}>Tabuľka</button></div>{/if}</div>
  {#if !o}
    <PrazdnaStrana nadpis="Grafy sa nakreslia po prvom meraní" text="Stačí jedno dokončené meranie jednej krabičky. Porovnanie v čase pribudne po niekoľkých dňoch." />
  {:else}
    <OznamServera />
    <div class="pilulky" role="group" aria-label="Druh grafu" style="margin-bottom:10px">{#each DRUHY as [d, t] (d)}<button class="pilulka" aria-pressed={okno.graf === d} onclick={() => (okno.graf = d)}>{t}</button>{/each}</div>
    <div class="legenda" role="group" aria-label="Krabičky v grafe">
      {#each krabicky as c (c)}<button aria-pressed={!okno.skryte.includes(c)} onclick={() => prepni(c)} style:--f={farba(c)} title="Zobraziť alebo skryť"><i></i>{menoCisla(c)}{#if krabicka(c)?.popis}<span class="tlmene">{krabicka(c)?.popis}</span>{/if}</button>{/each}
      {#if okno.graf !== 'hevc' && okno.graf !== 'aktivita'}<span class="ciary"><span><svg width="24" height="2"><line x2="24" y1="1" y2="1" stroke="var(--text-3)" stroke-width="1.5" stroke-dasharray="5 5" /></svg>cieľ 60 °C</span><span><svg width="24" height="2"><line x2="24" y1="1" y2="1" stroke="var(--text)" stroke-width="1.5" /></svg>strop 70 °C</span></span>{/if}
    </div>
    {#if okno.graf === 'vsetky'}<div class="mriezka-grafov">{#each ['teplota', 'najvyssia', 'hevc', 'aktivita'] as const as d (d)}{@render jeden(d, o, true)}{/each}</div>
    {:else}{#key okno.graf}{@render jeden(okno.graf, o)}{/key}{/if}
    <p class="pozn">Grafy porovnávajú krabičky medzi sebou.{#if okno.stav?.server != null}{' '}Priebeh servera zberača za 24 hodín je na <button onclick={() => chod('krabicka', okno.stav!.server)}>stránke krabičky {String(okno.stav.server).padStart(2, '0')}</button>.{/if}</p>
  {/if}
</div>
