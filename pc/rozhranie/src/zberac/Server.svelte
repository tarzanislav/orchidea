<script lang="ts">
  import Fakty from './Fakty.svelte'
  import Graf from './Graf.svelte'
  import Priebeh from './Priebeh.svelte'
  import StavSlovo from './StavSlovo.svelte'
  import { trvanie } from '../lib/slovnik'
  import type { Aktualizacia, Krabicka, Server } from './most'
  import { farba } from './stav.svelte'
  /** Čo server zberača robí: práca, z čoho sa skladá a priebeh za 24 hodín. */
  let { server, aktualizacie }: { server: Krabicka['server']; aktualizacie: Aktualizacia[] } = $props()
  const s = $derived(server?.praca ? (server as Server) : null)
  const PASY = [{ nadpis: 'Procesor', pod: '% celého procesora', jedn: '%', popis: 'Vyťaženie procesora servera za 24 hodín' }, { nadpis: 'Teplota', pod: '°C', jedn: '°C', popis: 'Teplota servera za 24 hodín', pasma: true }, { nadpis: 'Sieť', pod: 'kB za minútu', jedn: 'kB/min', des: 0, popis: 'Prenos po sieti za 24 hodín' }]
  const HODINY: [number, string][] = [-24, -18, -12, -6, 0].map((v) => [v, v ? `pred ${-v} h` : 'teraz'])
  const kedy = (v: number) => { const m = Math.round(-v * 60); return m < 3 ? 'teraz' : `pred ${trvanie(m)}` }
  /** Keď server nebežal, čiara sa preruší. */
  const body = (i: number) => s!.graf.flatMap((b, j, a): [number, number | null][] => (j && b[0] - a[j - 1][0] > 0.4 ? [[a[j - 1][0] + 0.01, null], [b[0], b[i + 1]]] : [[b[0], b[i + 1]]]))
</script>

<div class="dve"><div class="stlpec">
  <div class="karta"><h2>Práca servera</h2>
    {#if s}<p style="color:var(--text-2)">{s.praca}</p>
      {#if s.zlepsit.length}{#each s.zlepsit as z (z)}<p style="margin-top:10px"><StavSlovo znak="pozor" text={z} /></p>{/each}{:else}<p style="margin-top:10px"><StavSlovo znak="ok" text="Nič netreba zlepšovať" /></p>{/if}
    {:else}<p class="tlmene">Server zatiaľ neposlal žiadne údaje o svojej práci. Prídu do niekoľkých minút po jeho zapnutí.</p>{/if}</div>
  {#if s}
    {#if s.cinnosti.length}{@const najviac = Math.max(50, ...s.cinnosti.map((c) => c.podiel))}<div class="karta"><h2>Čo server zamestnáva</h2><ul class="namaha">{#each s.cinnosti as c (c.co)}<li><span>{c.co}</span><span><span class="pruh" style="display:block;width:{(c.podiel / najviac) * 100}%"></span></span><span>{Math.round(c.podiel)} %</span></li>{/each}</ul><p class="pozn">{s.spolu}</p></div>{/if}
    <div class="karta"><h2>Podrobnosti</h2><Fakty fakty={s.fakty} /></div>
  {/if}
  <div class="karta"><h2>Aktualizácie tejto krabičky</h2><Priebeh zoznam={aktualizacie} prazdne="Zatiaľ žiadna aktualizácia po sieti." /></div></div>
  {#if s && s.graf.length > 1}
    <div class="karta"><h2>Posledných 24 hodín</h2>
      {#each PASY as p, i (p.nadpis)}<div class="graf-obal" style="margin-top:{i ? 14 : 0}px"><h3>{p.nadpis} <small>{p.pod}</small></h3>
        <Graf trieda="pas3" o={{ popis: p.popis, jedn: p.jedn, des: p.des, pasma: p.pasma, x0: -24, x1: 0, xPopisy: HODINY, xText: kedy, rady: [{ c: i + 1, farba: farba(i + 1), meno: p.nadpis, body: body(i) }] }} /></div>{/each}</div>
  {/if}
</div>
