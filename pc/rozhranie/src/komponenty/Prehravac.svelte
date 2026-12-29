<script lang="ts">
  import { DIELOV, app, dalsia, dlzka as trvanieS, druha, hms as cislo, hrajDiel, hrajStanicu, fronta, oznam, prehod, prepniNahodne, prepniOblubenu, prepniOpakovat, staniceSkupiny, zvacsi } from '../lib/stav.svelte'
  import { S, trvanie } from '../lib/slovnik'
  import { TERAZ, cas, cast, dalej, diely, podrobnosti, stanice, teraz } from '../lib/udaje'
  import Ikona from './Ikona.svelte'
  import { kartyNavrhu } from '../navrh/kostra.svelte'
  import Karty from './Karty.svelte'
  import Obraz from './Obraz.svelte'
  import RadSkladieb from './RadSkladieb.svelte'
  import Kresba from './Kresba.svelte'
  import Okna from './Okna.svelte'
  const h = $derived(app.hra!)
  const o = $derived(h.titul ?? h.album ?? h.stanica ?? stanice[0]!)
  const obraz = $derived(h.druh === 'video' || h.druh === 'tv')
  const hudba = $derived(h.druh === 'hudba')
  const idSkladby = $derived(hudba ? `${h.album!.id}-${h.skladba}` : '')
  const oblubena = $derived(hudba ? app.oblubeneSkladby.includes(idSkladby) : !!h.radio && app.oblubeneRadia.includes(h.radio.id))
  const archiv = $derived(h.druh === 'tv' && h.pod.startsWith('Z archívu'))
  const r = $derived(h.stanica ? teraz(h.stanica) : undefined)
  const nazivo = $derived(h.druh === 'tv' && !archiv)
  const zivy = $derived(cast(r))
  /* Živé vysielanie sa dá posunúť späť po začiatok relácie, ak má stanica archív. */
  const p = $derived(nazivo ? Math.min(app.pozicia, zivy) : app.pozicia)
  const dlzka = $derived(nazivo && r ? (r.do - r.od) * 60 : trvanieS(h))
  const pozadu = $derived(nazivo && r ? Math.round((zivy - p) * (r.do - r.od)) : 0)
  const hms = (s: number) => cislo(s, dlzka >= 3600)
  const naCase = (x: number) => (nazivo && r ? cas(Math.round(r.od + x * (r.do - r.od))) : hms(x * dlzka))
  const spat = $derived(druha())

  let vybZvuk = $state<number | null>(null), velkostT = $state(100), posunT = $state(0), posunZ = $state(0), pomer = $state('Pôvodný'), casovac = $state('Nevypínať'), verzia = $state('Automaticky'), ticho = $state(0)
  const velke = (s: string) => s[0]!.toUpperCase() + s.slice(1)
  const jazyk = (s: string) => velke(s).replace(/^Český/, 'Čeština').replace(/^Slovenský/, 'Slovenčina').replace(/^Pôvodný/, 'Pôvodný zvuk')
  const zvuky = $derived((h.titul?.zvuk ?? ['slovenský 2.0', 'pôvodný 5.1']).map(jazyk))
  const titulky = $derived(['Vypnuté', ...(h.titul?.titulky ?? ['slovenské']).map(velke), ...(h.titul ? ['České, len cudzie vety'] : [])])
  /* Pravidlo ako na krabičke: zvuk čeština, slovenčina, pôvodný; titulky len k cudziemu zvuku. */
  const autoZvuk = $derived(Math.max(0, ['Čeština', 'Slovenčina'].map((j) => zvuky.findIndex((z) => z.startsWith(j))).find((i) => i >= 0) ?? 0))
  const zvuk = $derived(vybZvuk ?? autoZvuk)
  const tit = $derived(app.titulky ?? (/^(Čeština|Slovenčina)/.test(zvuky[zvuk]!) ? 0 : Math.max(1, titulky.indexOf('České'))))
  const verzie = $derived(['Automaticky', ...(h.titul ? podrobnosti(h.titul).verzie.map((v) => v.nazov) : ['1080p', '720p'])])
  const kapitoly = $derived(h.druh === 'video' ? [[0, 'Úvod'], [0.17, 'Volanie z hmly'], [0.41, 'Príliv'], [0.66, 'Druhý breh'], [0.88, 'Ráno']] as [number, string][] : [])
  const uvod = $derived(!!h.diel && p > 0.008 && p < 0.05)
  const koniec = $derived(!!h.diel && h.diel[1] < DIELOV - 1 && p > 0.965)
  let ostat = $state(false), odpocet = $state(10)
  $effect(() => {
    if (!koniec || ostat) return void (odpocet = 10)
    const c = setInterval(() => { if (app.hra_bezi && --odpocet <= 0) { clearInterval(c); odpocet = 10; dalsia(1) } }, 1000)
    return () => clearInterval(c)
  })

  let kluda = $state(false), nad = $state<number | null>(null)
  let c: ReturnType<typeof setTimeout>
  function pohyb() { kluda = false; clearTimeout(c); c = setTimeout(() => (kluda = !app.bocne && app.hra_bezi && app.video === 'hra'), 3500) }
  const panel = (x: typeof app.bocne) => { app.bocne = app.bocne === x ? '' : x; pohyb() }
  const posun = (s: number) => (app.pozicia = Math.max(0, Math.min(nazivo ? zivy : 1, p + s / dlzka)))
  const hlas = (x: number) => { app.hlasitost = Math.max(0, Math.min(100, app.hlasitost + x)); pohyb() }
  function stis() { if (app.hlasitost) { ticho = app.hlasitost; app.hlasitost = 0 } else app.hlasitost = ticho || 70 }
  function cela() {
    if (document.fullscreenElement) void document.exitFullscreen()
    else document.documentElement.requestFullscreen?.().catch(() => oznam('Prehliadač celú obrazovku nedovolil, v programe pôjde'))
  }
  function klaves(e: KeyboardEvent) {
    if (app.hladanie || e.ctrlKey || e.altKey || (e.target instanceof HTMLInputElement && e.target.type !== 'range') || e.target instanceof HTMLSelectElement) return
    const k = e.key.toLowerCase()
    const co: Record<string, () => void> = { arrowleft: () => posun(-10), arrowright: () => posun(10), arrowup: () => hlas(5), arrowdown: () => hlas(-5), f: cela, m: stis, t: () => panel('stopy'), z: () => panel('zoznam'), n: () => dalsia(1), p: () => dalsia(-1), '?': () => panel('klavesy') }
    if (!co[k]) return
    e.preventDefault()
    co[k]()
    pohyb()
  }
  const KLAVESY: [string, string][] = [['Medzerník', 'Prehrať alebo pozastaviť'], ['← →', 'O 10 sekúnd späť, dopredu'], ['↑ ↓', 'Hlasitosť'], ['M', 'Stíšiť'], ['F', 'Celá obrazovka'], ['T', 'Zvuk a titulky'], ['Z', 'Stanice alebo diely'], ['N, P', 'Ďalšia, predchádzajúca'], ['Alt B', 'Späť na posledný film alebo stanicu'], ['Esc', 'Zmenšiť do programu']]
  const NADPIS = { stopy: 'Zvuk a titulky', zoznam: '', nastavenia: 'Nastavenia prehrávania', klavesy: 'Klávesové skratky', '': '' }
  const nadpisPanela = $derived(app.bocne === 'zoznam' ? (hudba ? 'Rad skladieb' : h.diel ? `Diely, ${h.diel[0]}. séria` : 'Stanice') : app.bocne === 'nastavenia' && !obraz ? 'Zvuk' : NADPIS[app.bocne])
  const dieloV = $derived(h.diel ? diely : [])
  const zameraj = (n: HTMLElement) => n.scrollIntoView({ block: 'center' })
</script>

<svelte:window onkeydown={klaves} />

{#snippet volba(nazov: string, moznosti: string[], h: string, zmen: (x: string) => void)}<section><h3>{nazov}</h3><div class="cipy">{#each moznosti as x (x)}<button aria-pressed={h === x} onclick={() => zmen(x)}>{x}</button>{/each}</div></section>{/snippet}
{#snippet krok(nazov: string, text: string, zmen: (o: number) => void)}<div class="krok"><span>{nazov}</span><span class="kr"><button onclick={() => zmen(-1)} aria-label={`${nazov}: menej`}>−</button><output class="cisla">{text}</output><button onclick={() => zmen(1)} aria-label={`${nazov}: viac`}>+</button></span></div>{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="film" class:kluda class:hudba={!obraz} style:--ton={h.radio?.farba ?? h.album?.paleta[1]} class:s-panelom={!!app.bocne} onmousemove={pohyb} onwheel={(e) => { if (!(e.target as HTMLElement).closest('.panel')) hlas(e.deltaY < 0 ? 5 : -5) }}>
  {#if !obraz && app.ano.vizualizer}<div class="viz" class:stojiV={!app.hra_bezi} aria-hidden="true">{#each Array.from({ length: 56 }, (_, i) => i) as i (i)}<i style:--v={0.25 + ((i * 37) % 70) / 100} style:animation-delay={`${-((i * 53) % 90) / 60}s`}></i>{/each}</div>{/if}
  <div class="platno" class:stoji={!app.hra_bezi || app.video !== 'hra'} class:tma={app.video !== 'hra'}>{#if h.radio}<span class="rlogo" style:background={h.radio.farba}><Ikona meno="radio" v={120} /></span>{:else}<Obraz scena={o.scena} paleta={o.paleta} />{/if}</div>
  <button class="plocha" onclick={() => { if (app.bocne) app.bocne = ''; else app.hra_bezi = !app.hra_bezi }} ondblclick={cela} aria-label={app.hra_bezi ? 'Pozastaviť' : 'Prehrať'}></button>
  {#if tit && h.druh === 'video' && app.video === 'hra' && !(koniec && !ostat)}<p class="titulok" style:--v={velkostT / 100}>Signál je dnes silnejší. Akoby niekto<br />svietil naspäť.</p>{/if}
  {#if app.video === 'nacitava'}<div class="stav" role="status"><span class="kolo"></span><p>{h.druh === 'tv' ? `Pripájam sa na stanicu ${h.nazov} …` : 'Pripravujem prehrávanie …'}</p></div>
  {:else if app.video === 'chyba'}<div class="stav" role="alert">{#if app.ano.kresby}<span data-rezim="noc"><Kresba meno="bez-internetu" v={170} /></span>{:else}<span class="kruh"><Ikona meno="pozor" v={32} /></span>{/if}<h2>{h.druh === 'tv' ? `Stanica ${h.nazov} neodpovedá` : 'Film sa nepodarilo prehrať'}</h2><p>Skúsil som to trikrát. Ostatné stanice z tohto zdroja fungujú, takže chyba bude na strane stanice.</p><div><button class="tl biele" onclick={() => { app.video = 'nacitava'; setTimeout(() => (app.video = 'hra'), 1300) }}><Ikona meno="znova" v={18} />Skúsiť znova</button><button class="tl" onclick={() => dalsia(1)}>Ďalšia stanica</button></div></div>{/if}

  <div class="hore ov">
    <button class="tl tiche ikona velke" onclick={() => zvacsi(false, true)} aria-label="Späť do programu" title="Späť do programu (Esc)"><Ikona meno="dole" v={24} /></button>
    <div class="co"><h1 class="jeden">{nazivo ? (r?.nazov ?? h.nazov) : h.nazov}</h1><p class="jeden">{nazivo ? `${h.nazov}${r ? ` · ${cas(r.od)} – ${cas(r.do)}` : ''}` : h.pod}</p></div>
    <span class="medzera"></span><Karty druh="obraz" karty={kartyNavrhu()} /><span class="okna"><Okna /></span>
  </div>

  {#if uvod}<button class="tl biele skok ov2" onclick={() => (app.pozicia = 0.05)}>Preskočiť úvod<Ikona meno="dopredu" v={18} /></button>{/if}
  {#if koniec && !ostat}
    <div class="dalsi" role="dialog" aria-label="Ďalší diel"><span class="ukazka"><Obraz scena={o.scena} paleta={o.paleta} semienko={h.diel![1] + 6} /></span><div><small>Ďalší diel o {odpocet} s</small><b>{h.diel![1] + 2}. {diely[h.diel![1] + 1]![0]}</b><div><button class="tl biele" onclick={() => dalsia(1)}><Ikona meno="hrat" v={18} />{S.prehrat}</button><button class="tl" onclick={() => (ostat = true)}>Dopozerať titulky</button></div></div></div>
  {/if}

  <div class="dole ov">
    {#if obraz || h.druh === 'hudba'}
      <div class="cas cisla"><span>{naCase(p)}</span>
        <div class="os" onmousemove={(e) => { const b = e.currentTarget.getBoundingClientRect(); nad = Math.max(0, Math.min(1, (e.clientX - b.left) / b.width)) }} onmouseleave={() => (nad = null)}>
          {#each kapitoly.slice(1) as [k] (k)}<i class="kap" style:left={`${k * 100}%`}></i>{/each}
          {#if nazivo}<i class="hranica" style:left={`${zivy * 100}%`}></i>{/if}
          <input type="range" class="vzdy" min="0" max="1" step="0.0005" value={p} style:--p={`${p * 100}%`} oninput={(e) => (app.pozicia = nazivo ? Math.min(zivy, +e.currentTarget.value) : +e.currentTarget.value)} disabled={nazivo && !h.stanica?.archiv} aria-label="Pozícia" />
          {#if nad !== null && obraz}<span class="bublina" style:left={`clamp(92px, ${nad * 100}%, calc(100% - 92px))`}><span class="ukazka"><Obraz scena={o.scena} paleta={o.paleta} semienko={Math.round(nad * 12)} /></span><b>{naCase(nad)}</b>{#if kapitoly.length}<small>{kapitoly.filter(([k]) => k <= nad!).pop()?.[1]}</small>{/if}</span>{/if}
        </div>
        <span>{nazivo ? (r ? cas(r.do) : '') : `−${hms((1 - p) * dlzka)}`}</span></div>
    {/if}
    <div class="tlacidla">
      <div>
        <button class="tl tiche ikona velke" onclick={stis} aria-label={app.hlasitost ? 'Stíšiť' : 'Zapnúť zvuk'} title={app.hlasitost ? 'Stíšiť (M)' : 'Zapnúť zvuk (M)'}><Ikona meno={app.hlasitost ? 'zvuk' : 'ticho'} v={22} /></button><input type="range" min="0" max="100" bind:value={app.hlasitost} style:--p={`${app.hlasitost}%`} aria-label="Hlasitosť" />
        {#if nazivo}<button class="nazivo" class:je={!pozadu} onclick={() => (app.pozicia = 1)} title="Vrátiť sa na živé vysielanie"><i></i>{pozadu ? `Pozadu ${trvanie(pozadu)}` : 'Naživo'}</button>
          {#if h.stanica && dalej(h.stanica)}<span class="potom jeden">Potom {cas(dalej(h.stanica)!.od)} {dalej(h.stanica)!.nazov}</span>{/if}{/if}
        {#if h.druh === 'radio'}<span class="nazivo je"><i></i>Naživo</span>{/if}
        {#if app.rychlost !== 1}<span class="potom">{app.rychlost.toLocaleString('sk')}×</span>{/if}
      </div>
      <div class="stred">
        {#if hudba}<button class="tl tiche ikona velke" aria-pressed={fronta.nahodne} onclick={prepniNahodne} aria-label="Náhodné poradie" title="Náhodné poradie"><Ikona meno="nahodne" v={21} /></button>{/if}
        {#if h.druh !== 'video' || h.diel}<button class="tl tiche ikona velke" onclick={() => dalsia(-1)} aria-label={h.diel ? 'Predchádzajúci diel' : r ? 'Predchádzajúca stanica' : 'Predchádzajúca'} title={h.diel ? 'Predchádzajúci diel (P)' : 'Predchádzajúca (P)'}><Ikona meno="dozadu" v={22} /></button>{/if}
        {#if obraz && (!nazivo || h.stanica?.archiv)}<button class="tl tiche ikona velke" onclick={() => posun(-10)} aria-label="O 10 sekúnd späť" title="O 10 sekúnd späť (←)"><Ikona meno="minus10" v={27} /></button>{/if}
        <button class="hraj" onclick={() => (app.hra_bezi = !app.hra_bezi)} aria-label={app.hra_bezi ? 'Pozastaviť' : 'Prehrať'}><Ikona meno={app.hra_bezi ? 'pauza' : 'hrat'} v={30} /></button>
        {#if obraz && (!nazivo || h.stanica?.archiv)}<button class="tl tiche ikona velke" onclick={() => posun(10)} disabled={nazivo && !pozadu} aria-label="O 10 sekúnd dopredu" title="O 10 sekúnd dopredu (→)"><Ikona meno="plus10" v={27} /></button>{/if}
        {#if h.druh !== 'video' || h.diel}<button class="tl tiche ikona velke" onclick={() => dalsia(1)} aria-label={h.diel ? 'Ďalší diel' : r ? 'Ďalšia stanica' : 'Ďalšia'} title={h.diel ? 'Ďalší diel (N)' : 'Ďalšia (N)'}><Ikona meno="dopredu" v={22} /></button>{/if}
        {#if hudba}<button class="tl tiche ikona velke" aria-pressed={!!fronta.opakovat} onclick={prepniOpakovat} aria-label={fronta.opakovat === 'jednu' ? 'Opakuje sa skladba' : fronta.opakovat ? 'Opakuje sa všetko' : 'Opakovať'} title={fronta.opakovat === 'jednu' ? 'Opakuje sa skladba' : fronta.opakovat ? 'Opakuje sa všetko' : 'Opakovať'}><Ikona meno="opakovat" v={21} />{#if fronta.opakovat === 'jednu'}<sup>1</sup>{/if}</button>{/if}
      </div>
      <div class="vpravo">
        {#if spat}<button class="tl spat" onclick={prehod} title={`Späť na ${spat.hra.nazov} (Alt B)`}><Ikona meno={spat.hra.druh === 'tv' ? 'ziva' : 'film'} v={20} /><span class="jeden">Späť na: {spat.hra.nazov}</span></button>{/if}
        {#if !obraz}<button class="tl tiche ikona velke" aria-pressed={oblubena} onclick={() => (hudba ? prepniOblubenu('oblubeneSkladby', idSkladby) : h.radio && prepniOblubenu('oblubeneRadia', h.radio.id))} aria-label="Obľúbené" title={oblubena ? 'Odobrať z obľúbených' : 'Pridať k obľúbeným'}><Ikona meno={oblubena ? 'plna' : 'hviezda'} v={23} /></button>
          {#if hudba}<button class="tl tiche ikona velke" aria-expanded={app.bocne === 'zoznam'} onclick={() => panel('zoznam')} aria-label="Rad skladieb" title="Rad skladieb (Z)"><Ikona meno="zoznam" v={23} /></button>{/if}
          <button class="tl tiche ikona velke" aria-expanded={app.bocne === 'nastavenia'} onclick={() => panel('nastavenia')} aria-label="Zvuk" title="Zvuk"><Ikona meno="nastavenia" v={23} /></button>{/if}
        {#if obraz}
          {#if h.druh === 'tv' || h.diel}<button class="tl tiche ikona velke" aria-expanded={app.bocne === 'zoznam'} onclick={() => panel('zoznam')} aria-label={h.diel ? 'Diely' : 'Stanice'} title={h.diel ? 'Diely (Z)' : 'Stanice (Z)'}><Ikona meno="zoznam" v={23} /></button>{/if}
          <button class="tl tiche ikona velke" aria-expanded={app.bocne === 'stopy'} onclick={() => panel('stopy')} aria-label="Zvuk a titulky" title="Zvuk a titulky (T)"><Ikona meno="titulky" v={23} /></button>
          <button class="tl tiche ikona velke" aria-expanded={app.bocne === 'nastavenia'} onclick={() => panel('nastavenia')} aria-label="Nastavenia prehrávania" title="Nastavenia prehrávania"><Ikona meno="nastavenia" v={23} /></button>
          <button class="tl tiche ikona velke navyse" onclick={() => { zvacsi(false, true); oznam('V programe sa obraz otvorí vo vlastnom okne, ktoré ostáva navrchu') }} aria-label="Vlastné okno" title="Vlastné okno, ostáva navrchu"><Ikona meno="okno" v={23} /></button>
        {/if}
        <button class="tl tiche ikona velke" onclick={() => { zvacsi(false, true); if (!obraz) oznam('Prehráva sa ďalej v lište dole') }} aria-label="Zmenšiť do rohu" title="Zmenšiť do rohu (Esc)"><Ikona meno="mensie" v={23} /></button>
        {#if obraz}<button class="tl tiche ikona velke" onclick={cela} aria-label="Celá obrazovka" title="Celá obrazovka (F)"><Ikona meno="cela" v={23} /></button>{/if}
      </div>
    </div>
  </div>

  {#if app.bocne}
    <aside class="panel posuv" aria-label={nadpisPanela} class:sRadom={hudba && app.bocne === 'zoznam'}>
      <div class="zahl"><h2>{nadpisPanela}</h2><button class="tl tiche ikona" onclick={() => (app.bocne = '')} aria-label="Zavrieť" title="Zavrieť"><Ikona meno="x" v={18} /></button></div>
      {#if app.bocne === 'stopy'}
        <section><h3>Zvuk</h3>{#each zvuky as z, i (z)}<button class="stopa" aria-pressed={zvuk === i} onclick={() => (vybZvuk = i)}><span><Ikona meno="fajka" v={17} /></span>{z}</button>{/each}</section>
        <section><h3>Titulky</h3>{#each titulky as t, i (t)}<button class="stopa" aria-pressed={tit === i} onclick={() => (app.titulky = i)}><span><Ikona meno="fajka" v={17} /></span>{t}</button>{/each}</section>
        <section class="ciara">{@render krok('Veľkosť titulkov', `${velkostT} %`, (o) => (velkostT = Math.max(60, Math.min(200, velkostT + o * 10))))}{@render krok('Titulky neskôr', `${posunT.toLocaleString('sk')} s`, (o) => (posunT = Math.round((posunT + o * 0.1) * 10) / 10))}{@render krok('Zvuk neskôr', `${posunZ} ms`, (o) => (posunZ += o * 50))}</section>
        <p class="male pozn">Program si voľbu zapamätá pre celý seriál.</p>
      {:else if app.bocne === 'zoznam' && hudba}<RadSkladieb />
      {:else if app.bocne === 'nastavenia' && !obraz}
        {#snippet zap(k: 'ladenie' | 'vizualizer' | 'hlasitostVyrovnat', n: string, t: string)}<label class="zap"><span>{n}<small>{t}</small></span><input type="checkbox" role="switch" id={`zvuk-${k}`} bind:checked={app.ano[k]} /></label>{/snippet}
        <section>{@render zap('hlasitostVyrovnat', 'Vyrovnať hlasitosť', 'Všetko znie rovnako nahlas')}{@render zap('ladenie', 'Ladenie 432 Hz', 'Všetko znie o kúsok nižšie')}{@render zap('vizualizer', 'Vizualizér', 'Pohyb v rytme, po 10 minútach zhasne')}</section>
        <section class="ciara"><div class="krok"><span>Nameraný tón A</span><span class="cisla">{app.ano.ladenie ? '432,1' : '440,3'} Hz</span></div>{#if hudba}<div class="krok"><span>Kvalita</span><span>{h.album!.kvalita}</span></div>{:else if h.radio?.kvalita}<div class="krok"><span>Kvalita</span><span>{h.radio.kvalita}</span></div>{/if}</section>
        {@render volba('Vypnúť prehrávanie', ['Nevypínať', '30\u00a0min', '1\u00a0h', '2\u00a0h'], casovac, (x) => { casovac = x; if (x !== 'Nevypínať') oznam(`Prehrávanie sa vypne: ${x.toLowerCase()}`) })}
      {:else if app.bocne === 'zoznam' && h.diel}
        {#each dieloV as [n, d], i (n)}<button class="polozka" class:je={i === h.diel[1]} onclick={() => { hrajDiel(h.titul!, h.diel![0], i); app.bocne = 'zoznam' }}><span class="ukazka"><Obraz scena={o.scena} paleta={o.paleta} semienko={i + 5} /></span><span><b class="jeden">{i + 1}. {n}</b><small>{i === h.diel[1] ? 'prehráva sa' : d}</small></span></button>{/each}
      {:else if app.bocne === 'zoznam'}
        {#each staniceSkupiny(app.skupina) as s (s.id)}{@const n = teraz(s)}
          {#if s.id === h.stanica?.id}<span use:zameraj></span>{/if}<button class="polozka st" class:je={s.id === h.stanica?.id} onclick={() => { hrajStanicu(s); app.bocne = 'zoznam' }}><span class="logo" style:background={s.farba}>{s.skratka}</span><span><b class="jeden">{s.nazov}</b><small class="jeden">{n ? n.nazov : 'Bez programu'}</small>{#if n}<span class="pas"><i style:width={`${cast(n) * 100}%`}></i></span>{/if}</span></button>{/each}
      {:else if app.bocne === 'nastavenia'}
        {@render volba('Kvalita', verzie, verzia, (x) => (verzia = x))}
        {#if !nazivo}{@render volba('Rýchlosť', ['0,75×', '1×', '1,25×', '1,5×', '2×'], `${app.rychlost.toLocaleString('sk')}×`, (x) => (app.rychlost = +x.replace('×', '').replace(',', '.')))}{/if}
        {@render volba('Obraz', ['Pôvodný', 'Vyplniť okno', '16 : 9', '4 : 3'], pomer, (x) => (pomer = x))}
        {@render volba('Vypnúť prehrávanie', ['Nevypínať', 'Po tomto diele', '30\u00a0min', '1\u00a0h', '2\u00a0h'].filter((x) => h.diel || x !== 'Po tomto diele'), casovac, (x) => { casovac = x; if (x !== 'Nevypínať') oznam(`Prehrávanie sa vypne: ${x.toLowerCase()}`) })}
        <button class="stopa odkaz" onclick={() => (app.bocne = 'klavesy')}>Klávesové skratky</button>
      {:else}<dl>{#each KLAVESY as [k, t] (k)}<div><dt><kbd>{k}</kbd></dt><dd>{t}</dd></div>{/each}</dl>{/if}
    </aside>
  {/if}
</div>

<style>
  .film { position: fixed; inset: 0; z-index: 40; overflow: hidden; background: #05070d; color: #fff; --text: #fff; --text-2: rgb(255 255 255 / 0.86); --text-3: rgb(255 255 255 / 0.74); --plocha-2: rgb(255 255 255 / 0.16); --pozadie: #0a0f1d; --akcent-nad: oklch(66% 0.19 358); --akcent-text: #ffc2d6; view-transition-name: obraz; }
  .platno { position: absolute; inset: 0; animation: plav 40s ease-in-out infinite alternate; transition: opacity 0.4s; } .stoji { animation-play-state: paused; } .tma { opacity: 0.22; }
  @keyframes plav { to { transform: scale(1.07); } }
  .hudba .platno { inset: 14vh auto auto 50%; width: min(48vh, 78vw); height: min(48vh, 78vw); margin-left: calc(min(48vh, 78vw) / -2); border-radius: 22px; box-shadow: 0 30px 90px rgb(0 0 0 / 0.6); animation: none; }
  .hudba { background: radial-gradient(90% 80% at 50% 30%, color-mix(in oklab, var(--ton) 48%, #0a0f1d), #0a0f1d 78%); } .rlogo { display: grid; place-items: center; height: 100%; color: #fff; }
  .hudba .platno { overflow: hidden; transition: margin-left 0.25s var(--plynule); } .hudba.s-panelom .platno { margin-left: calc(min(48vh, 78vw) / -2 - 192px); } .hudba.s-panelom .dole { display: block; right: 384px; } .hudba .stred [aria-pressed='true'], .hudba .vpravo [aria-pressed='true'] { color: #ffb3cd; } sup { position: absolute; margin: -14px 0 0 24px; font-size: 11px; font-weight: 800; }
  .viz { position: absolute; inset: auto 0 150px; display: flex; align-items: flex-end; justify-content: center; gap: 7px; height: 34vh; padding: 0 5vw; } .s-panelom .viz { right: 384px; } .viz i { flex: 1; max-width: 16px; height: 100%; border-radius: 6px 6px 0 0; background: linear-gradient(color-mix(in oklab, var(--ton), #fff 45%), transparent); opacity: 0.5; transform-origin: bottom; transform: scaleY(0.06); animation: skac 0.62s ease-in-out infinite alternate; } .stojiV i { animation-play-state: paused; } @keyframes skac { to { transform: scaleY(var(--v)); } }
  :global([data-pohyb='nie']) .viz i { animation: none; transform: scaleY(calc(var(--v) * 0.5)); }
  .sRadom { display: flex; flex-direction: column; } .zap { display: flex; align-items: center; gap: 14px; min-height: 58px; padding: 6px 10px; border-radius: 10px; font-weight: 600; cursor: pointer; } .zap:hover { background: var(--plocha-2); } .zap > span { flex: 1; } .zap small { display: block; font-size: 13.5px; font-weight: 500; color: var(--text-2); }
  .zap input { appearance: none; flex: none; width: 42px; height: 25px; margin: 0; border-radius: 13px; background: rgb(255 255 255 / 0.34); cursor: pointer; } .zap input::before { content: ''; display: block; width: 19px; height: 19px; margin: 3px; border-radius: 50%; background: #fff; transition: transform 0.18s var(--plynule); } .zap input:checked { background: var(--akcent-nad); } .zap input:checked::before { transform: translateX(17px); }
  .plocha { position: absolute; inset: 0; width: 100%; cursor: default; }
  .ov { transition: opacity 0.35s; } .kluda .ov { opacity: 0; pointer-events: none; } .kluda, .kluda .plocha { cursor: none; }
  .hore { position: absolute; inset: 0 0 auto; display: flex; align-items: center; gap: 12px; padding: 14px 0 70px 18px; background: linear-gradient(rgb(5 8 18 / 0.78), transparent); pointer-events: none; } .hore > :global(*) { pointer-events: auto; }
  .okna { align-self: flex-start; margin: -14px 0 0 6px; }
  .hore h1 { font-size: 22px; } .hore p { color: var(--text-2); } .co { max-width: 46%; } .medzera { flex: 1; }
  .dole { position: absolute; inset: auto 0 0; padding: 90px 24px 18px; background: linear-gradient(transparent, rgb(5 8 18 / 0.9) 55%); pointer-events: none; transition: opacity 0.35s, right 0.25s var(--plynule); } .dole > * { pointer-events: auto; }
  .s-panelom .dole, .s-panelom .hore :global(nav) { display: none; } .s-panelom .hore { z-index: 3; padding-bottom: 0; background: none; } .s-panelom .co { max-width: 40%; }
  .cas { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; gap: 14px; align-items: center; font-weight: 600; font-size: 14px; }
  .os { position: relative; } .os input { display: block; } .kap, .hranica { position: absolute; top: 6px; z-index: 1; width: 3px; height: 8px; margin-left: -1.5px; background: #0a0f1d; pointer-events: none; } .hranica { background: #fff; border-radius: 2px; top: 3px; height: 14px; }
  .bublina { position: absolute; bottom: 26px; transform: translateX(-50%); width: 176px; text-align: center; pointer-events: none; text-shadow: 0 1px 4px #000; } .bublina .ukazka { display: block; aspect-ratio: 16 / 9; margin-bottom: 6px; border-radius: 10px; box-shadow: 0 0 0 2px rgb(255 255 255 / 0.9), 0 10px 30px rgb(0 0 0 / 0.6); } .bublina b, .bublina small { display: block; font-size: 14px; } .bublina small { font-size: 13px; }
  .ukazka { position: relative; overflow: hidden; }
  .tlacidla { display: grid; grid-template-columns: minmax(0, 1fr) auto minmax(0, 1.15fr); align-items: center; gap: 12px; margin-top: 8px; } .tlacidla > div { display: flex; align-items: center; gap: 4px; } .tlacidla input { width: 104px; margin: 0 10px 0 2px; flex: none; }
  .tl:disabled { opacity: 0.4; } .tl[aria-expanded='true'], .tl[aria-expanded='true']:hover { background: #fff; color: #11162a; }
  .potom { margin-left: 12px; font-size: 14px; color: var(--text-2); }
  .nazivo { flex: none; display: flex; align-items: center; gap: 8px; height: 32px; padding: 0 12px; border-radius: 9px; background: var(--plocha-2); font-weight: 650; font-size: 14px; white-space: nowrap; } .nazivo:hover { background: rgb(255 255 255 / 0.28); } .nazivo i { width: 9px; height: 9px; border-radius: 50%; background: rgb(255 255 255 / 0.5); } .je i { background: #ff5a6e; }
  .vpravo { justify-content: flex-end; } .spat { max-width: 210px; height: 42px; margin-right: 6px; background: rgb(255 255 255 / 0.16); } .spat:hover { background: rgb(255 255 255 / 0.26); }
  .hraj { display: grid; place-items: center; width: 64px; height: 64px; margin: 0 8px; border-radius: 50%; background: #fff; color: #11162a; transition: transform 0.12s; } .hraj:hover { transform: scale(1.05); }
  .titulok { position: absolute; inset: auto 0 168px; z-index: 1; text-align: center; font: 650 calc(clamp(18px, 2.3vw, 30px) * var(--v))/1.35 var(--pismo); text-shadow: 0 0 4px #000, 0 2px 10px #000; pointer-events: none; transition: transform 0.35s, right 0.25s; } .kluda .titulok { transform: translateY(96px); } .s-panelom .titulok { right: 384px; }
  .biele { background: #fff; color: #11162a; } .biele:hover { background: rgb(255 255 255 / 0.88); }
  .skok { position: absolute; right: 28px; bottom: 156px; height: 46px; padding: 0 20px; box-shadow: 0 10px 34px rgb(0 0 0 / 0.45); } .s-panelom .skok { right: 408px; }
  .stav { position: absolute; inset: 0; display: grid; place-content: center; justify-items: center; gap: 10px; padding: 20px; text-align: center; pointer-events: none; } .stav > div { display: flex; flex-wrap: wrap; justify-content: center; gap: 8px; margin-top: 12px; pointer-events: auto; } .stav p { max-width: 48ch; color: var(--text-2); font-size: 16px; } .stav h2 { font-size: 28px; font-weight: 820; }
  .kolo { width: 62px; height: 62px; margin-bottom: 8px; border-radius: 50%; border: 5px solid rgb(255 255 255 / 0.22); border-top-color: #fff; animation: toc 0.9s linear infinite; } @keyframes toc { to { transform: rotate(1turn); } } .kruh { display: grid; place-items: center; width: 74px; height: 74px; border-radius: 50%; background: var(--plocha-2); }
  .dalsi { position: absolute; right: 28px; bottom: 152px; display: flex; gap: 16px; align-items: center; padding: 14px; border-radius: 18px; background: rgb(17 22 40 / 0.96); box-shadow: 0 20px 60px rgb(0 0 0 / 0.5); animation: dnu 0.25s var(--plynule); } @keyframes dnu { from { opacity: 0; transform: translateY(12px); } } .dalsi .ukazka { width: 188px; aspect-ratio: 16 / 9; border-radius: 11px; } .dalsi small { color: var(--text-2); font-size: 14px; } .dalsi b { display: block; margin: 2px 0 12px; font: 750 19px/1.2 var(--pismo-titul); } .dalsi div div { display: flex; gap: 8px; }
  .panel { position: absolute; inset: 0 0 0 auto; width: 384px; max-width: 100%; padding: 56px 16px 24px; background: rgb(14 18 34 / 0.97); animation: zboku 0.22s var(--plynule); scrollbar-color: rgb(255 255 255 / 0.3) transparent; } @keyframes zboku { from { transform: translateX(40px); opacity: 0; } }
  .zahl { position: sticky; top: -8px; z-index: 2; display: flex; align-items: center; justify-content: space-between; margin: 0 -16px 6px; padding: 8px 16px 10px 26px; background: rgb(14 18 34); }
  .panel h3 { margin: 14px 10px 8px; color: var(--text-2); }
  .stopa { display: flex; align-items: center; gap: 10px; width: 100%; min-height: 42px; padding: 0 12px 0 10px; border-radius: 10px; font-weight: 550; } .stopa:hover, .polozka:hover { background: var(--plocha-2); } .stopa span { opacity: 0; } .stopa[aria-pressed='true'] { font-weight: 720; } .stopa[aria-pressed='true'] span { opacity: 1; } .odkaz { margin-top: 16px; }
  .ciara { margin-top: 16px; padding-top: 10px; border-top: 1px solid rgb(255 255 255 / 0.16); } .krok { display: flex; align-items: center; justify-content: space-between; min-height: 48px; padding-left: 10px; font-weight: 550; } .kr { display: flex; align-items: center; border-radius: 10px; background: var(--plocha-2); } .kr button { width: 36px; height: 36px; text-align: center; font-size: 18px; border-radius: 10px; } .kr button:hover { background: var(--plocha-2); } output { min-width: 60px; text-align: center; font-weight: 650; font-size: 14px; } .pozn { padding: 12px 10px 0; color: var(--text-2); }
  .cipy { display: flex; flex-wrap: wrap; gap: 6px; padding: 0 10px; } .cipy button { height: 36px; padding: 0 14px; border-radius: 10px; background: var(--plocha-2); font-weight: 600; font-size: 14px; } .cipy button:hover { background: rgb(255 255 255 / 0.26); } .cipy [aria-pressed='true'] { background: #fff !important; color: #11162a; }
  .polozka { display: grid; grid-template-columns: 112px minmax(0, 1fr); gap: 14px; align-items: center; width: 100%; padding: 8px; border-radius: 13px; } .polozka.st { grid-template-columns: 44px minmax(0, 1fr); padding: 8px 12px; } .polozka.je { background: rgb(255 255 255 / 0.2); } .polozka .ukazka { aspect-ratio: 16 / 9; border-radius: 9px; } .polozka b, .polozka small { display: block; } .polozka b { font-weight: 680; } .polozka small { font-size: 13.5px; color: var(--text-2); }
  .logo { display: grid; place-items: center; width: 44px; height: 44px; border-radius: 11px; font: 850 15px var(--pismo-titul); } .pas { display: block; height: 3px; margin-top: 6px; border-radius: 2px; overflow: hidden; background: rgb(255 255 255 / 0.22); } .pas i { display: block; height: 100%; background: var(--akcent-nad); }
  dl { display: grid; gap: 12px; padding: 8px 10px; } dl div { display: grid; grid-template-columns: 112px minmax(0, 1fr); align-items: center; } kbd { padding: 4px 9px; border-radius: 7px; background: var(--plocha-2); font: 650 13px var(--pismo); }
  @media (max-width: 1320px) { .spat { width: 42px; padding: 0; } .spat span { display: none; } }
  @media (max-width: 1320px) { .s-panelom .potom, .s-panelom .navyse { display: none; } }
  @media (max-width: 1240px) { .s-panelom .tlacidla input, .s-panelom .stred .velke:first-child:not(:only-child) { display: none; } .s-panelom .tlacidla { gap: 4px; } }
  @media (max-width: 860px) {
    .dole { padding: 80px 14px 14px; } .s-panelom .dole, .s-panelom .hore { right: 0; } .potom, .navyse, .tlacidla input, .nazivo { display: none; } .hraj { width: 54px; height: 54px; }
    .tlacidla { grid-template-columns: minmax(0, 1fr); justify-items: center; } .tlacidla > div:first-child { display: none; } .co { max-width: 70%; } .dalsi { left: 14px; right: 14px; } .dalsi .ukazka { width: 110px; } .panel { width: 100%; }
  }
</style>
