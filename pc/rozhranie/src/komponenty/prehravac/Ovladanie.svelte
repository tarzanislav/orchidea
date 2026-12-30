<script lang="ts">
  import type { ComponentProps, Snippet } from 'svelte'
  import { S } from '../../lib/slovnik'
  import Ikona from '../Ikona.svelte'
  import Karty from '../Karty.svelte'
  import { chytOkno, type Okno } from '../kostra'
  import Kresba from '../Kresba.svelte'
  import Okna from '../Okna.svelte'
  import Otvorit from '../otvorit/Otvorit.svelte'
  import Hlasitost from './Hlasitost.svelte'
  import { krokHlasitosti } from './hlasitost'
  import type { Bocne, ModelPrehravaca, PrepinacP, VolbaP } from './prehravac'
  /** Ovládanie nad obrazom cez celé okno: rovnaké v klikacom návrhu aj v programe. V programe je obraz pod stránkou, preto
      je tam ovládanie priehľadné. Hudba používa ten istý rám a svoje tlačidlá dopĺňa cez úryvky. */
  let { m, bocne = $bindable(''), kluda = $bindable(false), spi = false, hudba = false, ton, karty, okno, pozadie, platno, bezObrazu = false, ukazka, panel, stredPred, stredPo, vpravo }: {
    m: ModelPrehravaca; /** čo je otvorené vpravo */ bocne?: Bocne; /** ovládanie je skryté */ kluda?: boolean; /** klávesy teraz patria niečomu inému */ spi?: boolean
    hudba?: boolean; ton?: string; karty: ComponentProps<typeof Karty>['karty']; okno?: Okno
    /** za obrazom, napríklad vizualizér */ pozadie?: Snippet
    /** obraz alebo obal; bez neho je obraz pod stránkou */ platno?: Snippet; /** obraz pod stránkou ešte nie je */ bezObrazu?: boolean; /** náhľad na osi (0 až 1) alebo ďalšieho dielu (`null`) */ ukazka?: Snippet<[number | null]>
    /** obsah panela zoznamu a pri hudbe aj zvuku */ panel?: Snippet<[Bocne]>; stredPred?: Snippet; stredPo?: Snippet; vpravo?: Snippet<[(x: Bocne) => void]>
  } = $props()
  /* Kým človek ťahá, os ide za ním; prehrávaču sa pošle až miesto, na ktorom pustí. */
  let otvara = $state(false)
  let taha = $state<number | null>(null), nad = $state<number | null>(null)
  const p = $derived(taha ?? m.os?.p ?? 0)
  const medze = (x: number) => Math.max(0, Math.min(m.os?.zivy ?? 1, x))
  const hra = $derived(m.bezi && m.stav === 'hra')
  let c: ReturnType<typeof setTimeout>
  function pohyb() { kluda = false; clearTimeout(c); c = setTimeout(() => (kluda = !bocne && !otvara && hra && taha === null && !m.dalsiDiel), 3500) }
  $effect(() => { void [hra, bocne, otvara]; pohyb(); return () => clearTimeout(c) })
  const otvor = (x: Bocne) => { bocne = bocne === x ? '' : x; if (bocne === 'udaje') m.udaje?.otvor(); if (bocne === 'stopy') m.vystupy?.otvor() }
  const krok = krokHlasitosti()
  const hlas = (x: number) => { m.zmenHlasitost(krok(m.hlasitost, x, m.maxHlasitost ?? 100)); pohyb() }
  function klaves(e: KeyboardEvent) {
    if (spi || e.ctrlKey || e.altKey || (e.target instanceof HTMLInputElement && e.target.type !== 'range') || e.target instanceof HTMLSelectElement) return
    const co: Record<string, (() => void) | undefined> = { arrowleft: m.skok?.spat, arrowright: m.skok?.vpred, arrowup: () => hlas(5), arrowdown: () => hlas(-5), f: m.cela?.prepni, m: m.stis, t: m.zvuky.length ? () => otvor('stopy') : undefined, z: m.zoznam && (() => otvor('zoznam')), n: m.dalsi?.urob, p: m.predosly?.urob, '?': () => otvor('klavesy') }
    const k = e.key.toLowerCase()
    if (!(k in co)) return
    e.preventDefault()
    co[k]?.()
    pohyb()
  }
  const KLAVESY: [string, string][] = [['Medzerník', 'Prehrať alebo pozastaviť'], ['← →', 'O 10 sekúnd späť, dopredu'], ['↑ ↓', 'Hlasitosť'], ['M', 'Stíšiť'], ['F', 'Celá obrazovka'], ['T', 'Zvuk a titulky'], ['Z', 'Stanice alebo diely'], ['N, P', 'Ďalšia, predchádzajúca'], ['Alt B', 'Späť na posledný film alebo stanicu'], ['Esc', 'Zmenšiť do programu']]
  const OTVORIT: [string, string][] = [['Ctrl O', 'Otvoriť súbor'], ['Ctrl V', 'Prehrať skopírovanú adresu']]
  const nadpisPanela = $derived(bocne ? { stopy: 'Zvuk a titulky', zoznam: m.zoznam?.nadpis ?? '', nastavenia: hudba ? 'Zvuk' : 'Nastavenia prehrávania', klavesy: 'Klávesové skratky', udaje: 'Údaje o prehrávaní' }[bocne] : '')
</script>

<svelte:window onkeydown={klaves} />

{#snippet volba(v: VolbaP)}<section><h3>{v.nazov}</h3><div class="cipy">{#each v.moznosti as x (x.id)}<button aria-pressed={v.vybrane === x.id} onclick={() => v.zmen(x.id)}>{x.text}</button>{/each}</div></section>{/snippet}

{#snippet prepinac(x: PrepinacP)}<label class="zap"><span>{x.nazov}<small>{x.opis}</small></span><input type="checkbox" role="switch" class="prepinac" id={`prehravac-${x.id}`} checked={x.je} onchange={(e) => x.zmen(e.currentTarget.checked)} /></label>{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="film" class:kluda class:hudba class:pod-strankou={!platno} class:bez={bezObrazu} style:--ton={ton} class:s-panelom={!!bocne} onmousemove={pohyb} onwheel={(e) => { if (!(e.target as HTMLElement).closest('.panel')) hlas(e.deltaY < 0 ? 5 : -5) }}>
  {@render pozadie?.()}
  {#if platno}<div class="platno" class:stoji={!m.bezi || m.stav !== 'hra'} class:tma={m.stav !== 'hra'}>{@render platno()}</div>{/if}
  <button class="plocha" onclick={() => { if (bocne) bocne = ''; else m.prepni() }} ondblclick={m.cela?.prepni} aria-label={m.bezi ? 'Pozastaviť' : S.prehrat}></button>
  {#each [false, true] as hore (hore)}{@const v = m.titulok.filter((t) => !!t.hore === hore)}{#if v.length}<p class="titulok" class:horny={hore} style:--v={m.velkostTitulkov / 100}>{#each v as t, i (i)}<span class:kurziva={t.kurziva}>{t.text}</span>{/each}</p>{/if}{/each}
  {#if m.stav === 'nacitava'}<div class="stav" role="status"><span class="kolo"></span><p>{m.caka}</p></div>
  {:else if m.stav === 'chyba' && m.chyba}<div class="stav" role="alert">{#if m.chyba.kresba}<span data-rezim="noc"><Kresba meno={m.chyba.kresba} v={170} /></span>{:else}<span class="kruh"><Ikona meno="pozor" v={32} /></span>{/if}<h2>{m.chyba.nadpis}</h2><p>{m.chyba.text}</p><div>{#if m.chyba.znova}<button class="tl biele" onclick={m.chyba.znova}><Ikona meno="znova" v={18} />Skúsiť znova</button>{/if}{#if m.chyba.dalsia}<button class="tl" onclick={m.chyba.dalsia.urob}>{m.chyba.dalsia.text}</button>{/if}</div></div>{/if}

  <div class="hore ov" onmousedown={(e) => chytOkno(okno, e)}>
    <button class="tl tiche ikona velke" onclick={m.zmensi} aria-label="Späť do programu" title="Späť do programu (Esc)"><Ikona meno="dole" v={24} /></button>
    <div class="co"><h1 class="jeden">{m.nadpis}</h1><p class="jeden">{m.pod}</p></div>
    <span class="medzera"></span>{#if m.otvorit && !bocne}<Otvorit akcie={m.otvorit} ikona bind:otvorene={otvara} />{/if}<Karty druh="obraz" {karty} /><span class="okna"><Okna {okno} /></span>
  </div>

  {#if m.uvod}<button class="tl biele skok ov2" onclick={m.uvod}>Preskočiť úvod<Ikona meno="dopredu" v={18} /></button>
  {:else if m.odZaciatku}<button class="tl biele skok ov2" onclick={m.odZaciatku}><Ikona meno="znova" v={18} />{S.odZaciatku}</button>{/if}
  {#if m.dalsiDiel}{@const d = m.dalsiDiel}
    <div class="dalsi" role="dialog" aria-label="Ďalší diel">{#if ukazka}<span class="ukazka">{@render ukazka(null)}</span>{/if}<div><small>{d.odpocet === null ? 'Ďalší diel' : `Ďalší diel o ${d.odpocet} s`}</small><b>{d.nazov}</b><div><button class="tl biele" onclick={d.pust}><Ikona meno="hrat" v={18} />{S.prehrat}</button><button class="tl" onclick={d.ostan.urob}>{d.ostan.text}</button></div></div></div>
  {/if}

  <div class="dole ov">
    {#if m.os}{@const os = m.os}
      <div class="cas cisla"><span>{os.lavy}</span>
        <div class="os" onmousemove={(e) => { const b = e.currentTarget.getBoundingClientRect(); nad = Math.max(0, Math.min(1, (e.clientX - b.left) / b.width)) }} onmouseleave={() => (nad = null)}>
          {#each os.kapitoly.slice(1) as k (k.x)}<i class="kap" style:left={`${k.x * 100}%`}></i>{/each}
          {#if os.zivy !== undefined}<i class="hranica" style:left={`${os.zivy * 100}%`}></i>{/if}
          <input type="range" class="vzdy" min="0" max="1" step="0.0005" value={p} style:--p={`${p * 100}%`} oninput={(e) => { taha = medze(+e.currentTarget.value); e.currentTarget.value = String(taha) }} onchange={() => { if (taha !== null) os.posun?.(taha); taha = null }} disabled={!os.posun} aria-label="Pozícia" />
          {#if (taha ?? nad) !== null && !hudba}{@const x = taha ?? nad!}<span class="bublina" class:len-cas={!ukazka} style:left={`clamp(92px, ${x * 100}%, calc(100% - 92px))`}>{#if ukazka}<span class="ukazka">{@render ukazka(x)}</span>{/if}<b>{os.cas(x)}</b>{#if os.kapitoly.length}<small>{os.kapitoly.filter((k) => k.x <= x).pop()?.nazov}</small>{/if}</span>{/if}
        </div>
        <span>{os.pravy}</span></div>
    {/if}
    <div class="tlacidla">
      <div>
        <button class="tl tiche ikona velke" onclick={m.stis} aria-label={m.ticho ? 'Zapnúť zvuk' : 'Stíšiť'} title={m.ticho ? 'Zapnúť zvuk (M)' : 'Stíšiť (M)'}><Ikona meno={m.ticho ? 'ticho' : 'zvuk'} v={22} /></button><Hlasitost {m} sirka={m.maxHlasitost ? 136 : 104} />
        {#if m.nazivo}{#if m.nazivo.urob}<button class="nazivo" class:je={m.nazivo.je} onclick={m.nazivo.urob} title="Vrátiť sa na živé vysielanie"><i></i>{m.nazivo.text}</button>{:else}<span class="nazivo" class:je={m.nazivo.je}><i></i>{m.nazivo.text}</span>{/if}
          {#if m.nazivo.potom}<span class="potom jeden">{m.nazivo.potom}</span>{/if}{/if}
        {#if m.navyse}<span class="potom">{m.navyse}</span>{/if}
      </div>
      <div class="stred">
        {@render stredPred?.()}
        {#if m.predosly}<button class="tl tiche ikona velke" onclick={m.predosly.urob} aria-label={m.predosly.text} title={`${m.predosly.text} (P)`}><Ikona meno="dozadu" v={22} /></button>{/if}
        {#if m.skok}<button class="tl tiche ikona velke" onclick={m.skok.spat} aria-label="O 10 sekúnd späť" title="O 10 sekúnd späť (←)"><Ikona meno="minus10" v={27} /></button>{/if}
        <button class="hraj" onclick={m.prepni} aria-label={m.bezi ? 'Pozastaviť' : S.prehrat}><Ikona meno={m.bezi ? 'pauza' : 'hrat'} v={30} /></button>
        {#if m.skok}<button class="tl tiche ikona velke" onclick={m.skok.vpred} disabled={!m.skok.vpred} aria-label="O 10 sekúnd dopredu" title="O 10 sekúnd dopredu (→)"><Ikona meno="plus10" v={27} /></button>{/if}
        {#if m.dalsi}<button class="tl tiche ikona velke" onclick={m.dalsi.urob} aria-label={m.dalsi.text} title={`${m.dalsi.text} (N)`}><Ikona meno="dopredu" v={22} /></button>{/if}
        {@render stredPo?.()}
      </div>
      <div class="vpravo">
        {#if m.spat}<button class="tl spat" onclick={m.spat.urob} title={`Späť na ${m.spat.nazov} (Alt B)`}><Ikona meno={m.spat.ikona} v={20} /><span class="jeden">Späť na: {m.spat.nazov}</span></button>{/if}
        {@render vpravo?.(otvor)}
        {#if !hudba}
          {#if m.zoznam}<button class="tl tiche ikona velke" aria-expanded={bocne === 'zoznam'} onclick={() => otvor('zoznam')} aria-label={m.zoznam.tlacidlo} title={`${m.zoznam.tlacidlo} (Z)`}><Ikona meno="zoznam" v={23} /></button>{/if}
          {#if m.zvuky.length}<button class="tl tiche ikona velke" aria-expanded={bocne === 'stopy'} onclick={() => otvor('stopy')} aria-label="Zvuk a titulky" title="Zvuk a titulky (T)"><Ikona meno="titulky" v={23} /></button>{/if}
          <button class="tl tiche ikona velke" aria-expanded={bocne === 'nastavenia'} onclick={() => otvor('nastavenia')} aria-label="Nastavenia prehrávania" title="Nastavenia prehrávania"><Ikona meno="nastavenia" v={23} /></button>
          {#if m.vlastneOkno}<button class="tl tiche ikona velke navyse" onclick={m.vlastneOkno} aria-label="Vlastné okno" title="Vlastné okno, ostáva navrchu"><Ikona meno="okno" v={23} /></button>{/if}
        {/if}
        <button class="tl tiche ikona velke" onclick={m.zmensi} aria-label="Zmenšiť do rohu" title="Zmenšiť do rohu (Esc)"><Ikona meno="mensie" v={23} /></button>
        {#if m.cela}<button class="tl tiche ikona velke" aria-pressed={m.cela.je} onclick={m.cela.prepni} aria-label="Celá obrazovka" title={m.cela.je ? 'Zrušiť celú obrazovku (F)' : 'Celá obrazovka (F)'}><Ikona meno="cela" v={23} /></button>{/if}
      </div>
    </div>
  </div>

  {#if bocne}
    <aside class="panel posuv" aria-label={nadpisPanela} class:sRadom={hudba && bocne === 'zoznam'}>
      <div class="zahl"><h2>{nadpisPanela}</h2><button class="tl tiche ikona" onclick={() => (bocne = '')} aria-label="Zavrieť" title="Zavrieť"><Ikona meno="x" v={18} /></button></div>
      {#if bocne === 'stopy'}
        {#each [['Zvuk', m.zvuky], ['Titulky', m.titulky]] as const as [nazov, z] (nazov)}{#if z.length}<section><h3>{nazov}</h3>{#each z as s (s.id)}<button class="stopa" aria-pressed={s.je} onclick={s.vyber}><span class="faj"><Ikona meno="fajka" v={17} /></span>{s.text}{#if s.pod}<small>{s.pod}</small>{/if}</button>{/each}</section>{/if}{/each}
        {#if m.kroky.length}<section class="ciara">{#each m.kroky as k (k.nazov)}<div class="krok"><span>{k.nazov}</span><span class="kr"><button onclick={() => k.zmen(-1)} aria-label={`${k.nazov}: menej`}>−</button><output class="cisla">{k.text}</output><button onclick={() => k.zmen(1)} aria-label={`${k.nazov}: viac`}>+</button></span></div>{/each}</section>{/if}
        {#each m.prepinace?.filter((x) => x.kde === 'zvuk') ?? [] as x (x.id)}{@render prepinac(x)}{/each}
        {#if m.vystupy?.z && m.vystupy.z.length > 1}<section class="ciara"><h3>Kam ide zvuk</h3>{#each m.vystupy.z as s (s.id)}<button class="stopa" aria-pressed={s.je} onclick={s.vyber}><span class="faj"><Ikona meno="fajka" v={17} /></span><span class="jeden">{s.text}</span>{#if s.pod}<small>{s.pod}</small>{/if}</button>{/each}</section>{/if}
        {#if m.poznamka}<p class="male pozn">{m.poznamka}</p>{/if}
      {:else if bocne === 'zoznam' || hudba}{@render panel?.(bocne)}{#if hudba && bocne === 'nastavenia'}{#each m.volby as v (v.id)}{@render volba(v)}{/each}{/if}
      {:else if bocne === 'nastavenia'}
        {#each m.volby as v (v.id)}{@render volba(v)}{#if v.id === 'pomer'}{#each m.prepinace?.filter((x) => x.kde === 'obraz') ?? [] as x (x.id)}{@render prepinac(x)}{/each}{/if}{/each}
        <button class="stopa odkaz" onclick={() => (bocne = 'klavesy')}>Klávesové skratky</button>
        {#if m.udaje}<button class="stopa" onclick={() => otvor('udaje')}>Údaje o prehrávaní</button>{/if}
      {:else if bocne === 'udaje'}{#if m.udaje?.riadky}<dl class="udaje">{#each m.udaje.riadky as [k, t] (k)}<div><dt>{k}</dt><dd>{t}</dd></div>{/each}</dl>{:else}<p class="male pozn">Zisťujem …</p>{/if}
      {:else}<dl>{#each [...KLAVESY, ...(m.otvorit ? OTVORIT : [])] as [k, t] (k)}<div><dt><kbd>{k}</kbd></dt><dd>{t}</dd></div>{/each}</dl>{/if}
    </aside>
  {/if}
</div>

<style>
  .film { position: fixed; inset: 0; z-index: 40; overflow: hidden; background: #05070d; color: #fff; --text: #fff; --text-2: rgb(255 255 255 / 0.86); --text-3: rgb(255 255 255 / 0.74); --plocha-2: rgb(255 255 255 / 0.16); --pozadie: #0a0f1d; --akcent-nad: oklch(66% 0.19 358); --akcent-text: #ffc2d6; --zlata: #ffb84a; view-transition-name: obraz; } .pod-strankou { background: none; view-transition-name: none; } .pod-strankou.bez { background: #05070d; }
  .platno { position: absolute; inset: 0; animation: plav 40s ease-in-out infinite alternate; transition: opacity 0.4s; } .stoji { animation-play-state: paused; } .tma { opacity: 0.22; }
  @keyframes plav { to { transform: scale(1.07); } }
  .hudba .platno { inset: 14vh auto auto 50%; width: min(48vh, 78vw); height: min(48vh, 78vw); margin-left: calc(min(48vh, 78vw) / -2); border-radius: 22px; box-shadow: 0 30px 90px rgb(0 0 0 / 0.6); animation: none; }
  .hudba { background: radial-gradient(90% 80% at 50% 30%, color-mix(in oklab, var(--ton) 48%, #0a0f1d), #0a0f1d 78%); }
  .hudba .platno { overflow: hidden; transition: margin-left 0.25s var(--plynule); } .hudba.s-panelom .platno { margin-left: calc(min(48vh, 78vw) / -2 - 192px); } .hudba.s-panelom .dole { display: block; right: 384px; } .hudba .stred > :global([aria-pressed='true']), .hudba .vpravo > :global([aria-pressed='true']) { color: #ffb3cd; }
  .sRadom { display: flex; flex-direction: column; }
  .plocha { position: absolute; inset: 0; width: 100%; cursor: default; }
  .ov { transition: opacity 0.35s; } .kluda .ov { opacity: 0; pointer-events: none; } .kluda, .kluda .plocha { cursor: none; }
  .hore { position: absolute; inset: 0 0 auto; display: flex; align-items: center; gap: 12px; padding: 14px 0 70px 18px; background: linear-gradient(rgb(5 8 18 / 0.82), rgb(5 8 18 / 0.66) 45%, transparent); pointer-events: none; } .hore > :global(*) { pointer-events: auto; }
  .okna { align-self: flex-start; margin: -14px 0 0 6px; }
  .hore h1 { font-size: 22px; } .hore p { color: rgb(255 255 255 / 0.86); } .co { max-width: 46%; } .medzera { flex: 1; }
  .dole { position: absolute; inset: auto 0 0; padding: 90px 24px 18px; background: linear-gradient(transparent, rgb(5 8 18 / 0.9) 55%); pointer-events: none; transition: opacity 0.35s, right 0.25s var(--plynule); } .dole > * { pointer-events: auto; }
  .s-panelom .dole, .s-panelom .hore :global(nav) { display: none; } .s-panelom .hore { z-index: 3; padding-bottom: 0; background: none; } .s-panelom .co { max-width: 40%; }
  .cas { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; gap: 14px; align-items: center; font-weight: 600; font-size: 14px; }
  .os { position: relative; } .os input { display: block; } .kap, .hranica { position: absolute; top: 6px; z-index: 1; width: 3px; height: 8px; margin-left: -1.5px; background: #0a0f1d; pointer-events: none; } .hranica { background: #fff; border-radius: 2px; top: 3px; height: 14px; }
  .bublina { position: absolute; bottom: 26px; transform: translateX(-50%); width: 176px; text-align: center; pointer-events: none; text-shadow: 0 1px 4px #000; } .bublina .ukazka { display: block; aspect-ratio: 16 / 9; margin-bottom: 6px; border-radius: 10px; box-shadow: 0 0 0 2px rgb(255 255 255 / 0.9), 0 10px 30px rgb(0 0 0 / 0.6); } .bublina b, .bublina small { display: block; font-size: 14px; } .bublina small { font-size: 13px; }
  .ukazka { position: relative; overflow: hidden; }
  .tlacidla { display: grid; grid-template-columns: minmax(0, 1fr) auto minmax(0, 1.15fr); align-items: center; gap: 12px; margin-top: 8px; } .tlacidla > div { display: flex; align-items: center; gap: 4px; } .tlacidla > div > :global(.hlas) { margin: 0 10px 0 2px; }
  .tl:disabled { opacity: 0.4; } .vpravo > :global([aria-expanded='true']), .vpravo > :global([aria-expanded='true']:hover) { background: #fff; color: #11162a; }
  .potom { margin-left: 12px; font-size: 14px; color: var(--text-2); }
  .nazivo { flex: none; display: flex; align-items: center; gap: 8px; height: 32px; padding: 0 12px; border-radius: 9px; background: var(--plocha-2); font-weight: 650; font-size: 14px; white-space: nowrap; } .nazivo:hover { background: rgb(255 255 255 / 0.28); } .nazivo i { width: 9px; height: 9px; border-radius: 50%; background: rgb(255 255 255 / 0.5); } .je i { background: #ff5a6e; }
  .vpravo { justify-content: flex-end; } .spat { max-width: 210px; height: 42px; margin-right: 6px; background: rgb(255 255 255 / 0.16); } .spat:hover { background: rgb(255 255 255 / 0.26); }
  .hraj { display: grid; place-items: center; width: 64px; height: 64px; margin: 0 8px; border-radius: 50%; background: #fff; color: #11162a; transition: transform 0.12s; } .hraj:hover { transform: scale(1.05); }
  .titulok { position: absolute; inset: auto 0 168px; z-index: 1; text-align: center; font: 650 calc(clamp(18px, 2.3vw, 30px) * var(--v))/1.35 var(--pismo); text-shadow: 0 0 4px #000, 0 2px 10px #000; white-space: pre-line; pointer-events: none; transition: transform 0.35s, right 0.25s; } .kluda .titulok { transform: translateY(96px); } .s-panelom .titulok { right: 384px; } .titulok.horny { inset: 96px 0 auto; transform: none; } .kurziva { font-style: italic; } .titulok span { display: block; }
  .biele { background: #fff; color: #11162a; } .biele:hover { background: rgb(255 255 255 / 0.88); }
  .skok { position: absolute; right: 28px; bottom: 156px; height: 46px; padding: 0 20px; box-shadow: 0 10px 34px rgb(0 0 0 / 0.45); } .s-panelom .skok { right: 408px; }
  .stav { position: absolute; inset: 0; display: grid; place-content: center; justify-items: center; gap: 10px; padding: 20px; text-align: center; pointer-events: none; } .stav > div { display: flex; flex-wrap: wrap; justify-content: center; gap: 8px; margin-top: 12px; pointer-events: auto; } .stav p { max-width: 48ch; color: var(--text-2); font-size: 16px; } .stav h2 { font-size: 28px; font-weight: 820; }
  .kolo { width: 62px; height: 62px; margin-bottom: 8px; border-radius: 50%; border: 5px solid rgb(255 255 255 / 0.22); border-top-color: #fff; animation: toc 0.9s linear infinite; } @keyframes toc { to { transform: rotate(1turn); } } .kruh { display: grid; place-items: center; width: 74px; height: 74px; border-radius: 50%; background: var(--plocha-2); }
  .dalsi { position: absolute; right: 28px; bottom: 152px; display: flex; gap: 16px; align-items: center; padding: 14px; border-radius: 18px; background: rgb(17 22 40 / 0.96); box-shadow: 0 20px 60px rgb(0 0 0 / 0.5); animation: dnu 0.25s var(--plynule); } @keyframes dnu { from { opacity: 0; transform: translateY(12px); } } .dalsi .ukazka { width: 188px; aspect-ratio: 16 / 9; border-radius: 11px; } .dalsi small { color: var(--text-2); font-size: 14px; } .dalsi b { display: block; margin: 2px 0 12px; font: 750 19px/1.2 var(--pismo-titul); } .dalsi div div { display: flex; gap: 8px; }
  .panel { position: absolute; inset: 0 0 0 auto; width: 384px; max-width: 100%; padding: 56px 16px 24px; background: rgb(14 18 34 / 0.97); animation: zboku 0.22s var(--plynule); scrollbar-color: rgb(255 255 255 / 0.3) transparent; } @keyframes zboku { from { transform: translateX(40px); opacity: 0; } }
  .zahl { position: sticky; top: -8px; z-index: 2; display: flex; align-items: center; justify-content: space-between; margin: 0 -16px 6px; padding: 8px 16px 10px 26px; background: rgb(14 18 34); } .zahl::before { content: ''; position: absolute; inset: auto 0 100%; height: 56px; background: inherit; }
  .panel h3 { margin: 14px 10px 8px; color: var(--text-2); }
  .stopa { display: flex; align-items: center; gap: 10px; width: 100%; min-height: 42px; padding: 0 12px 0 10px; border-radius: 10px; font-weight: 550; } .stopa:hover { background: var(--plocha-2); } .stopa .faj { opacity: 0; } .stopa[aria-pressed='true'] { font-weight: 720; } .stopa[aria-pressed='true'] .faj { opacity: 1; } .stopa small { margin-left: auto; font-size: 13px; font-weight: 500; color: var(--text-2); } .odkaz { margin-top: 16px; }
  .ciara { margin-top: 16px; padding-top: 10px; border-top: 1px solid rgb(255 255 255 / 0.16); } .krok { display: flex; align-items: center; justify-content: space-between; min-height: 48px; padding-left: 10px; font-weight: 550; } .kr { display: flex; align-items: center; border-radius: 10px; background: var(--plocha-2); } .kr button { width: 36px; height: 36px; text-align: center; font-size: 18px; border-radius: 10px; } .kr button:hover { background: var(--plocha-2); } output { min-width: 60px; text-align: center; font-weight: 650; font-size: 14px; } .pozn { padding: 12px 10px 0; color: var(--text-2); }
  .zap { display: flex; align-items: center; gap: 14px; min-height: 58px; margin-top: 6px; padding: 6px 10px; border-radius: 10px; font-weight: 600; cursor: pointer; } .zap:hover { background: var(--plocha-2); } .zap > span { flex: 1; } .zap small { display: block; font-size: 13.5px; font-weight: 500; color: var(--text-2); }
  .film :global(.prepinac) { appearance: none; flex: none; width: 42px; height: 25px; margin: 0; border-radius: 13px; background: rgb(255 255 255 / 0.34); cursor: pointer; } .film :global(.prepinac)::before { content: ''; display: block; width: 19px; height: 19px; margin: 3px; border-radius: 50%; background: #fff; transition: transform 0.18s var(--plynule); } .film :global(.prepinac:checked) { background: var(--akcent-nad); } .film :global(.prepinac:checked)::before { transform: translateX(17px); }
  .hore :global(.koren) { --plocha: rgb(17 22 40); --plocha-2: rgb(255 255 255 / 0.14); --ciara: rgb(255 255 255 / 0.16); }
  .cipy { display: flex; flex-wrap: wrap; gap: 6px; padding: 0 10px; } .cipy button { height: 36px; padding: 0 14px; border-radius: 10px; background: var(--plocha-2); font-weight: 600; font-size: 14px; } .cipy button:hover { background: rgb(255 255 255 / 0.26); } .cipy [aria-pressed='true'] { background: #fff !important; color: #11162a; }
  dl { display: grid; gap: 12px; padding: 8px 10px; } dl div { display: grid; grid-template-columns: 112px minmax(0, 1fr); align-items: center; } kbd { padding: 4px 9px; border-radius: 7px; background: var(--plocha-2); font: 650 13px var(--pismo); }
  .udaje div { grid-template-columns: 148px minmax(0, 1fr); align-items: baseline; } .udaje dt { color: var(--text-2); }
  .len-cas { width: auto; }
  @media (max-width: 1320px) { .spat { width: 42px; padding: 0; } .spat span { display: none; } }
  @media (max-width: 1320px) { .s-panelom .potom, .s-panelom .navyse { display: none; } }
  @media (max-width: 1240px) { .s-panelom .tlacidla :global(.hlas), .s-panelom .stred .velke:first-child:not(:only-child) { display: none; } .s-panelom .tlacidla { gap: 4px; } }
  @media (max-width: 860px) {
    .dole { padding: 80px 14px 14px; } .s-panelom .dole, .s-panelom .hore { right: 0; } .potom, .navyse, .tlacidla :global(.hlas), .nazivo { display: none; } .hraj { width: 54px; height: 54px; }
    .tlacidla { grid-template-columns: minmax(0, 1fr); justify-items: center; } .tlacidla > div:first-child { display: none; } .co { max-width: 70%; } .dalsi { left: 14px; right: 14px; } .dalsi .ukazka { width: 110px; } .panel { width: 100%; } .s-panelom .skok { display: none; }
  }
</style>
