<script module lang="ts">
  /** Kde bol zoznam naposledy, aby sa po návrate z inej stránky otvoril na tom istom mieste. */
  let naposledy = { kluc: '', y: 0, riadok: 0 }
  /** Stránka sa nabudúce otvorí na vybranej stanici, nie tam, kde bol zoznam. */
  export function ukazVybranu() { naposledy = { ...naposledy, kluc: '' } }
</script>

<script lang="ts">
  import { tick, untrack, type Snippet } from 'svelte'
  import Ikona from '../Ikona.svelte'
  import Kresba from '../Kresba.svelte'
  import type { Moznost } from '../Vyber.svelte'
  import { S, dniArchivu } from '../../lib/slovnik'
  import LogoStanice from './LogoStanice.svelte'
  import type { PraveTv, PrehravacTv, RelaciaTv, StanicaTv } from './tv'
  /** Stránka Živá TV: rovnaká v klikacom návrhu aj v programe. Vľavo stanice s tým, čo práve beží, vpravo vybraná stanica a jej program. */
  let { kluc, nadpis, stanice, prave, vidno, vyb, vyber, moj, prepniMoj, pohlad, velkost, zobraz, skupiny, skupina, zmenSkupinu, uzke = false, spi = false, zostavit, obraz, prehravac, r, program, dni, den, zmenDen, zostava, kresby = true, akcie, akcieRiadku, prazdne }: {
    /** čo je otvorené (skupina, hľadanie); po zmene sa začína hore */ kluc: string; nadpis: string; stanice: StanicaTv[]; prave: (s: StanicaTv) => PraveTv | undefined; /** ktoré stanice sú na obrazovke */ vidno?: (id: string[]) => void
    vyb: StanicaTv | undefined; vyber: (s: StanicaTv) => void; moj?: (s: StanicaTv) => boolean; prepniMoj?: (s: StanicaTv) => void
    pohlad: 'mriezka' | 'zoznam'; velkost: number; zobraz: (z: { pohlad?: 'mriezka' | 'zoznam'; velkost?: number }) => void
    skupiny: Moznost[]; skupina: string; zmenSkupinu: (s: string) => void; uzke?: boolean; /** klávesy teraz patria niečomu inému (prehrávač, hľadanie) */ spi?: boolean; zostavit?: () => void
    /** obrázok stanice, kým nehrá */ obraz: Snippet<[StanicaTv]>; prehravac?: PrehravacTv
    /** podrobnosti toho, čo beží */ r: RelaciaTv | null; /** program vybranej stanice; `null` = ešte neprišiel */ program: RelaciaTv[] | null; dni: Moznost[]; den: string; zmenDen: (d: string) => void
    /** koľko chýba do konca */ zostava: (kedy: number) => string; kresby?: boolean; akcie: Snippet<[RelaciaTv | null]>; akcieRiadku: Snippet<[RelaciaTv, 'bolo' | 'teraz' | 'bude']>; prazdne: Snippet
  } = $props()
  /* Logo rastie naplno, písmo z polovice, aby pri malých okienkach ostalo čitateľné. */
  const z = $derived(velkost / 100)
  const miesto = (n: HTMLElement) => prehravac?.miesto?.(n)
  /** Stanica, ktorá práve hrá v paneli vpravo. */
  const hra = $derived(prehravac?.hra ? stanice.find((s) => s.id === prehravac.hra) ?? (vyb?.id === prehravac.hra ? vyb : null) : null)
  const n = $derived(vyb && prave(vyb))
  const teraz = $derived(r ?? n?.teraz ?? null)
  const stav = (x: RelaciaTv) => (den !== dni[0]?.id || x.bolo ? 'bolo' : x.teraz ? 'teraz' : 'bude')
  const archivu = (s: StanicaTv) => (s.archiv === null ? '' : dniArchivu(s.archiv))

  /* Staníc môžu byť tisíce, preto sa kreslia len riadky, ktoré vidno; miesto ostatných drží okraj zoznamu. */
  let ul: HTMLElement | undefined = $state(), plocha: HTMLElement | undefined = $state()
  let w = $state(0), hore = $state(0), vyskaOkna = $state(0), riadok = $state(naposledy.riadok)
  const mriezka = $derived(pohlad === 'mriezka')
  const medzera = $derived(mriezka ? 12 : 0), okraj = $derived(mriezka ? 0 : 6)
  const stlpcov = $derived(mriezka ? Math.max(1, Math.floor((w + 12) / (Math.min(w, 204 * z) + 12))) : 1)
  const krok = $derived((riadok || (mriezka ? 128 : 62) * z) + medzera), riadkov = $derived(Math.ceil(stanice.length / stlpcov))
  const prvy = $derived(Math.min(Math.max(0, Math.floor((-hore - okraj) / krok) - 2), Math.max(0, riadkov - 1))), posledny = $derived(w ? Math.min(riadkov, Math.max(prvy + 1, Math.ceil((vyskaOkna - hore) / krok) + 2)) : 0)
  const vidiet = $derived(stanice.slice(prvy * stlpcov, posledny * stlpcov))
  const okraje = $derived(`${okraj + prvy * krok}px ${okraj}px ${okraj + Math.max(0, riadkov - posledny) * krok}px`)
  function zmeraj() {
    if (!ul?.isConnected || !plocha) return
    const o = plocha.getBoundingClientRect(), u = ul.getBoundingClientRect(), vrch = Math.max(0, o.top)
    w = ul.clientWidth - 2 * okraj
    hore = u.top - vrch
    vyskaOkna = Math.min(innerHeight, o.bottom) - vrch
    riadok = ul.querySelector('li')?.getBoundingClientRect().height || riadok
  }
  function pripoj(e: HTMLElement) {
    ul = e
    const o = new ResizeObserver(zmeraj)
    o.observe(e)
    zmeraj()
    return { destroy() { o.disconnect(); if (ul === e) ul = undefined } }
  }
  $effect(() => { void [z, pohlad, stlpcov, vidiet, ul]; untrack(zmeraj) })
  /* Iná skupina začína hore; po návrate na stránku je zoznam tam, kde bol. */
  let otvorene: string | null = null
  $effect(() => {
    const k = kluc
    if (!plocha || otvorene === k) return
    const prvyRaz = otvorene === null
    otvorene = k
    if (prvyRaz && naposledy.kluc !== k) void untrack(naVybranu)
    else plocha.scrollTop = prvyRaz ? naposledy.y : 0
  })
  function posun() { zmeraj(); if (plocha) naposledy = { kluc, y: plocha.scrollTop, riadok } }
  /* Na to, čo beží, sa pýta, až keď sa zoznam na chvíľu zastaví. */
  let prvyRaz = true
  $effect(() => {
    if (!w || !vyskaOkna) return
    const od = Math.max(0, Math.floor((-hore - okraj) / krok)), po = Math.max(od + 1, Math.ceil((vyskaOkna - hore - okraj) / krok))
    const id = stanice.slice(od * stlpcov, po * stlpcov).map((s) => s.id)
    const c = setTimeout(() => vidno?.(id), prvyRaz ? 0 : 200)
    prvyRaz = false
    return () => clearTimeout(c)
  })
  function ukaz(i: number) {
    if (!plocha) return
    const y = okraj + Math.floor(i / stlpcov) * krok
    if (y < plocha.scrollTop) plocha.scrollTop = y - okraj
    else if (y + krok > plocha.scrollTop + plocha.clientHeight) plocha.scrollTop = y + krok - plocha.clientHeight + 8
  }
  /** Dva razy: až po prvom posune je vidieť, aké vysoké riadky naozaj sú. */
  async function naVybranu() { for (let i = 0; i < 2; i++) { await tick(); zmeraj(); await tick(); ukaz(Math.max(0, stanice.findIndex((s) => s.id === vyb?.id))) } }
  function klaves(e: KeyboardEvent) {
    if (spi || e.defaultPrevented || e.target instanceof HTMLInputElement) return
    const o = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0
    if (o) { e.preventDefault(); const i = Math.max(0, Math.min(stanice.length - 1, stanice.findIndex((s) => s.id === vyb?.id) + o)), s = stanice[i]; if (s) { vyber(s); ukaz(i) } }
    else if (e.key === 'Enter' && vyb && !(e.target instanceof HTMLButtonElement)) prehravac?.hraj(vyb, true)
  }
</script>

<svelte:window onkeydown={klaves} onscrollcapture={zmeraj} onresize={zmeraj} />

{#snippet logo(s: StanicaTv, v: number)}<LogoStanice {s} {v} p={v * 0.35} r={v * 0.24} />{/snippet}
{#snippet hviezda(s: StanicaTv)}{#if moj && prepniMoj}<button class="tl tiche ikona hv" aria-pressed={moj(s)} onclick={() => prepniMoj(s)} aria-label={`Môj program: ${s.nazov}`} title={moj(s) ? 'Odobrať z Môjho programu' : 'Pridať do Môjho programu'}><Ikona meno={moj(s) ? 'plna' : 'hviezda'} /></button>{/if}{/snippet}

<div class="stranka ziva">
  <div class="hlava">
    <h1>{nadpis}</h1><span class="tlmene cisla">{stanice.length.toLocaleString('sk')}</span>{#if zostavit}<button class="tl tiche" onclick={zostavit}><Ikona meno="nastavenia" v={18} />Zostaviť</button>{/if}<span class="volno"></span>
    <label class="mierka" title="Veľkosť staníc"><span class="maly"></span><input id="velkost-stanic" type="range" class="vzdy" min="80" max="170" step="5" value={velkost} style:--p={`${((velkost - 80) / 90) * 100}%`} oninput={(e) => zobraz({ velkost: +e.currentTarget.value })} aria-label="Veľkosť staníc" /><span class="velky"></span></label>
    <div class="segment" role="group" aria-label="Zobrazenie"><button aria-pressed={mriezka} onclick={() => zobraz({ pohlad: 'mriezka' })} title="Mriežka" aria-label="Mriežka"><Ikona meno="mriezka" v={19} /></button><button aria-pressed={!mriezka} onclick={() => zobraz({ pohlad: 'zoznam' })} title="Zoznam" aria-label="Zoznam"><Ikona meno="zoznam" v={19} /></button></div>
  </div>
  {#if uzke}<div class="pilulky">{#each skupiny as s (s.id)}<button class="pilulka" aria-pressed={skupina === s.id} onclick={() => zmenSkupinu(s.id)}>{s.text}</button>{/each}</div>{/if}
  <div class="dva">
    <div class="stanice posuv" bind:this={plocha} onscroll={posun} style:--z={z} style:--t={1 + (z - 1) * 0.5}>
    {#if !stanice.length}{@render prazdne()}
    {:else if !mriezka}
      <ul class="riadky" use:pripoj style:padding={okraje}>
        {#each vidiet as s (s.id)}
          {@const p = prave(s)}
          {@const t = p?.teraz}
          <li id={`st-${s.id}`} class:vyb={s.id === vyb?.id}>
            <button class="stanica" onclick={() => vyber(s)} ondblclick={() => prehravac?.hraj(s, true)}>
              {@render logo(s, 46 * z)}
              <span class="meno"><b class="jeden">{s.nazov}{#if hra?.id === s.id}<i class="hra" title="Prehráva sa"><u></u><u></u><u></u></i>{/if}</b><small class="jeden">{t ? t.nazov : !p || p.nacitava ? '…' : 'Bez programu'}</small></span>
              <span class="cas">{#if t}<small class="cisla">{t.cas} – {t.casDo}</small><span class="pas"><i style:width={`${t.cast * 100}%`}></i></span>{/if}</span>
              <span class="arch" class:bez={!s.archiv} title={s.archiv === null ? undefined : s.archiv ? `Archív ${archivu(s)} dozadu` : 'Stanica nemá archív'}>{#if s.archiv}<Ikona meno="archiv" v={15} />{/if}{archivu(s)}</span>
              <span class="potom jeden"><small>{#if p?.dalej}<span class="cisla">{p.dalej.cas}</span> {p.dalej.nazov}{/if}</small></span>
            </button>
            {@render hviezda(s)}
          </li>
        {/each}
      </ul>
    {:else}
      <ul class="karty" use:pripoj style:padding={okraje}>
        {#each vidiet as s (s.id)}
          {@const p = prave(s)}
          {@const t = p?.teraz}
          <li id={`st-${s.id}`} class:vyb={s.id === vyb?.id}>
            <button onclick={() => vyber(s)} ondblclick={() => prehravac?.hraj(s, true)}>
              <span class="hore">{@render logo(s, 42 * z)}<span><b class="jeden">{s.nazov}</b><small class="jeden">{hra?.id === s.id ? 'Prehráva sa' : s.skupina}</small></span></span>
              <span class="rel jeden">{t ? t.nazov : !p || p.nacitava ? '…' : 'Bez programu'}</span>
              <span class="pas" class:prazdny={!t}><i style:width={`${(t?.cast ?? 0) * 100}%`}></i></span>
              <span class="dolu"><small class="cisla">{t ? `do ${t.casDo}` : '\u00a0'}</small><small class="arch" class:bez={!s.archiv} title={s.archiv === null ? undefined : s.archiv ? `Archív ${archivu(s)} dozadu` : 'Stanica nemá archív'}>{#if s.archiv}<Ikona meno="archiv" v={15} />{/if}{archivu(s)}</small></span>
            </button>
            {@render hviezda(s)}
          </li>
        {/each}
      </ul>
    {/if}
    </div>
    {#if vyb}
    <aside>
      <div class="nahlad" class:zive={!!hra} style:view-transition-name={hra && !prehravac?.miesto ? 'obraz' : null} use:miesto>
        {@render obraz(hra ?? vyb)}
        {#if prehravac && hra}
          <button class="cele" onclick={() => prehravac.zvacsi()} aria-label={`Zväčšiť ${hra.nazov}`} title="Zväčšiť na celé okno (F)"></button>
          <span class="stitok jeden">{prehravac.text ?? `Prehráva sa: ${hra.nazov}`}</span>
          <span class="ovl"><button onclick={() => prehravac.prepni()} aria-label={prehravac.bezi ? 'Pozastaviť' : 'Prehrať'}><Ikona meno={prehravac.bezi ? 'pauza' : 'hrat'} v={18} /></button><button onclick={() => prehravac.zvacsi()} aria-label="Zväčšiť" title="Zväčšiť na celé okno"><Ikona meno="cela" v={18} /></button></span>
        {:else if prehravac}<button class="cele" onclick={() => prehravac.hraj(vyb, false)} aria-label={`${S.prehrat} ${vyb.nazov}`}><span class="hr"><Ikona meno="hrat" v={28} /></span></button>{/if}
      </div>
      <div class="pod posuv">
      <p class="kde">{@render logo(vyb, 30)}{vyb.nazov}{#if vyb.archiv !== null}<span class="tlmene">{vyb.archiv ? `archív ${archivu(vyb)}` : archivu(vyb)}</span>{/if}</p>
      {#if teraz}<h2>{teraz.nazov}</h2><p class="tlmene cisla">{teraz.cas} – {teraz.casDo}, zostáva {zostava(teraz.do)}</p>{#if r?.popis}<p class="opis">{r.popis}</p>{/if}
      {:else if !n || n.nacitava || !program}<h2 class="bezi">Načítavam program …</h2>
      {:else}<h2>Stanica neposiela program</h2>{#if kresby}<Kresba meno="stanica-nema-program" v={150} />{/if}{/if}
      <div class="tl-rad">{@render akcie(r)}</div>
      {#if !program || program.length || dni.length > 1}
        {#if dni.length > 1}<div class="dni" role="group" aria-label="Deň programu">{#each dni as d (d.id)}<button class="pilulka" aria-pressed={den === d.id} onclick={() => zmenDen(d.id)}>{d.text}</button>{/each}</div>{:else}<h3>Program</h3>{/if}
        {#if program?.length}<ol>
          {#each program as x (x.id)}
            {@const st = stav(x)}
            <li class={st}><span class="cisla">{x.cas}</span><span class="nazov">{x.nazov}</span><span class="akcie">{@render akcieRiadku(x, st)}</span></li>
          {/each}
        </ol>{:else}<p class="male" class:bezi={!program}>{program ? 'Na tento deň stanica program neposiela.' : 'Načítavam program …'}</p>{/if}
      {/if}
      </div>
    </aside>
    {/if}
  </div>
</div>

<style>
  /* Obraz vpravo sa neroluje: v programe ho kreslí motor pod stránkou. Zoznam a podrobnosti sa posúvajú každé samo. */
  .ziva { display: flex; flex-direction: column; height: 100%; padding-bottom: 0 !important; } .hlava { margin-bottom: 14px; }
  .dva { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr) 372px; gap: 22px; }
  .stanice { margin: 0 -8px; padding: 2px 8px 24px; } aside { display: flex; flex-direction: column; min-height: 0; } .pod { flex: 1; min-height: 0; padding: 14px 14px calc(16px + var(--okienko, 0px) * 0.6) 16px; border-radius: 18px 18px 0 0; background: var(--plocha); } .pod .pilulka:not([aria-pressed='true']) { background: var(--plocha-2); }
  .mierka { display: flex; align-items: center; gap: 9px; color: var(--text-3); } .mierka input { width: 116px; } .mierka span { border: 2px solid currentColor; border-radius: 3px; } .maly { width: 10px; height: 8px; } .velky { width: 17px; height: 13px; }
  li { position: relative; }
  .riadky { padding: 6px; border-radius: 18px; background: var(--plocha); }
  .riadky li { display: flex; align-items: center; border-radius: 14px; padding-right: 8px; }
  .riadky li:hover { background: var(--plocha-2); } .riadky li.vyb, .riadky li.vyb:hover { background: var(--akcent-jemny); }
  .stanica { flex: 1; display: grid; grid-template-columns: auto minmax(0, 1.25fr) 116px 78px minmax(0, 1fr); gap: 14px; align-items: center; padding: calc(8px * var(--z)) 10px; border-radius: 14px; }
  .vyb small, .vyb .arch { color: var(--text-2); }
  b { display: block; font-weight: 680; font-size: calc(15px * var(--t, 1)); } small { display: block; font-size: max(13px, calc(13.5px * var(--t, 1))); color: var(--text-2); } .potom small { overflow: hidden; text-overflow: ellipsis; color: var(--text-3); } .vyb .potom small { color: var(--text-2); }
  .arch { display: flex; align-items: center; gap: 5px; font-size: 13px; font-weight: 600; color: var(--text-2); white-space: nowrap; } .arch.bez { font-weight: 500; color: var(--text-3); }
  .pas { display: block; height: 4px; margin-top: 7px; border-radius: 2px; overflow: hidden; background: color-mix(in oklab, var(--plocha-2), var(--text) 14%); } .pas i { display: block; height: 100%; background: var(--akcent-nad); } .prazdny { opacity: 0; }
  .hv { flex: none; color: var(--text-3); } .hv[aria-pressed='true'] { color: var(--zlata); }
  .hra { display: inline-flex; align-items: flex-end; gap: 2px; height: 12px; margin-left: 9px; } .hra u { width: 3px; height: 100%; border-radius: 1px; background: var(--akcent-text); transform-origin: bottom; animation: skok 0.8s ease-in-out infinite alternate; } .hra u:nth-child(2) { animation-delay: -0.35s; } .hra u:nth-child(3) { animation-delay: -0.6s; }
  @keyframes skok { from { transform: scaleY(0.3); } }
  .karty { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, calc(204px * var(--z))), 1fr)); gap: 12px; }
  .karty li { border-radius: 16px; background: var(--plocha); } .karty li:hover { background: color-mix(in oklab, var(--plocha), var(--plocha-2) 60%); } .karty li.vyb, .karty li.vyb:hover { background: var(--akcent-jemny); }
  .karty li > button:first-child { width: 100%; padding: calc(13px * var(--t)); border-radius: 16px; } .hore { display: flex; align-items: center; gap: 11px; padding-right: 30px; margin-bottom: calc(11px * var(--z)); } .hore > span:last-child { flex: 1; } .rel { display: block; font-size: calc(14.5px * var(--t)); font-weight: 550; } .dolu { display: flex; justify-content: space-between; gap: 8px; margin-top: 7px; } .dolu small { white-space: nowrap; }
  .karty .hv { position: absolute; top: calc(9px * var(--z)); right: 6px; }
  .nahlad { position: relative; flex: none; aspect-ratio: 16 / 9; border-radius: var(--r-velky); overflow: hidden; margin-bottom: 14px; }
  .cele { position: absolute; inset: 0; width: 100%; }
  .hr { position: absolute; inset: 0; margin: auto; display: grid; place-items: center; width: 62px; height: 62px; border-radius: 50%; background: #fff; color: #11162a; box-shadow: 0 8px 30px rgb(0 0 0 / 0.35); transition: transform 0.15s; } .cele:hover .hr { transform: scale(1.08); }
  .stitok { position: absolute; left: 10px; top: 10px; max-width: calc(100% - 20px); padding: 3px 10px; border-radius: 9px; background: rgb(8 12 26 / 0.78); color: #fff; font-size: 13px; font-weight: 650; pointer-events: none; }
  .ovl { position: absolute; right: 10px; bottom: 10px; display: flex; gap: 6px; } .ovl button { display: grid; place-items: center; width: 38px; height: 38px; border-radius: 10px; background: rgb(8 12 26 / 0.78); color: #fff; } .ovl button:hover { background: rgb(8 12 26 / 0.95); }
  .kde { display: flex; align-items: center; gap: 10px; font-weight: 650; margin-bottom: 8px; } .kde .tlmene { margin-left: auto; font-size: 13.5px; font-weight: 500; }
  aside h2 { font-size: 24px; font-weight: 820; margin-bottom: 3px; } .opis { margin: 10px 0 0; color: var(--text-2); }
  .tl-rad { display: flex; gap: 6px; flex-wrap: wrap; margin-top: 16px; } aside h3 { margin: 20px 0 6px; }
  .dni { display: flex; gap: 5px; margin: 20px 0 8px; overflow-x: auto; scrollbar-width: none; } .dni .pilulka { flex: none; height: 32px; padding: 0 12px; }
  ol { margin: 0 0 14px; padding: 0; list-style: none; } ol li { display: grid; grid-template-columns: 46px minmax(0, 1fr) auto; gap: 10px; align-items: center; min-height: 40px; padding: 4px 6px 4px 10px; border-radius: 10px; }
  ol li:hover { background: var(--plocha-2); } ol .cisla { font-weight: 600; font-size: 14px; color: var(--text-2); } .bolo .nazov { color: var(--text-2); } .teraz { background: var(--akcent-jemny); font-weight: 680; }
  .akcie { display: flex; opacity: 0; } li:hover .akcie, .akcie:focus-within, .akcie:has(> :global([aria-pressed='true'])) { opacity: 1; } .akcie > :global(button) { display: grid; place-items: center; width: 32px; height: 32px; border-radius: 9px; color: var(--text-2); } .akcie > :global(button:hover) { background: var(--plocha-2); color: var(--text); }
  .akcie > :global([aria-pressed='true']) { color: var(--akcent-text); }
  .bezi { color: var(--text-2); animation: dych 1.4s ease-in-out infinite alternate; } @keyframes dych { to { opacity: 0.45; } }
  @media (max-width: 1420px) { .stanica { grid-template-columns: auto minmax(0, 1fr) 116px 78px; } .potom { display: none; } }
  @media (max-width: 1180px) { .dva { grid-template-columns: minmax(0, 1fr) 310px; gap: 18px; } .stanica { grid-template-columns: auto minmax(0, 1fr) 78px; } .cas { display: none; } }
  @media (max-width: 820px) { .ziva { height: auto; } .dva { display: flex; flex-direction: column; } .stanice { overflow: visible; } aside { order: -1; } .opis, .dni, aside h3, ol, .mierka { display: none; } }
</style>
