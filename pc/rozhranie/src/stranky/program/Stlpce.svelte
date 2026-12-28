<script lang="ts">
  import type { Snippet } from 'svelte'
  import Vyber from '../../komponenty/Vyber.svelte'
  import Ikona from '../../komponenty/Ikona.svelte'
  import Stvorec from '../../komponenty/Stvorec.svelte'
  import { S, trvanie } from '../../lib/slovnik'
  import { app, hrajStanicu } from '../../lib/stav.svelte'
  import { karta, jeOznacena, klik, kluc, neda, oz, vPozriet, videna } from '../../lib/oznacovanie.svelte'
  import { TERAZ, cas, cast, hodnotenieRelacie, tituly, vZdroji, type Druh, type Relacia, type Stanica } from '../../lib/udaje'
  let { stlpce, druh, slovo, dni, druhy }: { stlpce: Stanica[]; druh: Druh | null; slovo: Record<Druh, string>; dni: Snippet; druhy: Snippet } = $props()
  let podrobne = $state(true)
  let platno: HTMLElement | undefined = $state()
  /** Ten istý titul v Kinovni – netreba čakať na vysielanie. */
  const vKinovni = (r: Relacia) => app.ano.kinovna && tituly.some((t) => t.nazov === r.nazov && vZdroji(t, 'Kinovna'))
  /* Deň je rozdelený na pásy, aby sa dala porovnať rovnaká časť dňa na všetkých staniciach. */
  const PASY: { id: string; nazov: string; patri: (r: Relacia) => boolean }[] = [
    { id: 'skor', nazov: 'Skôr dnes', patri: (r) => r.do <= TERAZ },
    { id: 'teraz', nazov: 'Práve beží', patri: (r) => r.od <= TERAZ && r.do > TERAZ },
    { id: 'vecer', nazov: 'Večer', patri: (r) => r.od > TERAZ && r.od < 22 * 60 },
    { id: 'neskoro', nazov: 'Neskoro večer', patri: (r) => r.od >= 22 * 60 && r.od < 24 * 60 },
    { id: 'noc', nazov: 'V noci', patri: (r) => r.od >= 24 * 60 },
  ]
  const pasy = $derived(PASY.filter((p) => (p.id !== 'skor' || app.ano.skoncene) && stlpce.some((s) => s.program.some(p.patri))))
  function skoc(id: string, plynule = true) {
    const c = platno?.querySelector<HTMLElement>(`[data-pas="${id}"]`)
    platno?.scrollTo({ top: c ? c.offsetTop - 52 : 0, behavior: plynule && !matchMedia('(prefers-reduced-motion: reduce)').matches ? 'smooth' : 'auto' })
  }
  $effect(() => { if (platno) requestAnimationFrame(() => skoc('teraz', false)) })
</script>

<div class="rad2">
  {@render dni()}<span class="volno"></span>
  <div class="skoky">{#each pasy as p (p.id)}<button class="tl tiche" onclick={() => skoc(p.id)}>{p.nazov}</button>{/each}</div>
  <div class="skokyV"><Vyber nazov="Časť dňa" vpravo moznosti={pasy.map((p) => ({ id: p.id, text: p.nazov }))} vybrane={[]} zmen={(v) => skoc(v[0]!)} /></div>
  {@render druhy()}
  <button class="tl ikona" aria-pressed={podrobne} onclick={() => (podrobne = !podrobne)} aria-label="Podrobne" title={podrobne ? 'Ukázať stručne' : 'Ukázať podrobne'}><Ikona meno="zoznam" v={19} /></button>
</div>
<!-- svelte-ignore a11y_no_noninteractive_tabindex – oblasť sa posúva aj šípkami -->
<div class="stlpce posuv" class:farby={app.ano.farby} class:znacim={oz.rezim} bind:this={platno} onscroll={() => (karta.r = null)} style:--n={stlpce.length} role="region" aria-label="Program po staniciach" tabindex="0">
  <div class="roh"></div>
  {#each stlpce as s (s.id)}<button class="st" onclick={() => hrajStanicu(s)} title={`${S.prehrat} ${s.nazov}`}><span class="logo" style:background={s.farba}>{s.skratka}</span><b class="jeden">{s.nazov}</b></button>{/each}
  {#each pasy as p (p.id)}
    <div class="pas" data-pas={p.id}><span>{p.nazov}</span></div>
    {#each stlpce as s (s.id)}
      <div class="bunka {p.id}">
        {#each s.program.filter(p.patri) as r (r.od)}
          {@const ozn = jeOznacena(s, r)}
          {@const h = app.ano.hodnotenie && hodnotenieRelacie(r)}
          <button class="rel {r.druh}" data-druh={r.druh} class:mimo={(druh && r.druh !== druh) || (oz.rezim && neda(s, r))} class:vyb={karta.r?.r === r} class:ozn class:videna={videna(r)} aria-pressed={oz.rezim ? ozn : undefined} title={oz.rezim ? neda(s, r) || undefined : undefined} onclick={(e) => klik(s, r, e)}>
            <span class="kedy"><time class="cisla">{cas(r.od)}</time>{#if oz.rezim && !neda(s, r)}<Stvorec {ozn} />{/if}</span>
            <span><b>{r.nazov}</b>
              {#if p.id === 'teraz'}<span class="priebeh"><i style:width={`${cast(r) * 100}%`}></i></span>{/if}
              {#if podrobne}<small>{slovo[r.druh]} · {trvanie(r.do - r.od)}{h ? ` · ${h.toLocaleString('sk')}` : ''}</small>{/if}
              {#if podrobne && p.id !== 'skor'}<span class="opis">{r.popis}</span>{/if}
              {#if vKinovni(r)}<em class="mas"><Ikona meno="film" v={14} />máš v Kinovni</em>{/if}
              {#if oz.stiahnut.includes(kluc(s, r))}<em><Ikona meno="stiahnut" v={14} />na stiahnutie</em>{/if}
              {#if oz.pozriet.includes(kluc(s, r)) || vPozriet(s, r)}<em class="poz"><Ikona meno="oko" v={14} />na zhliadnutie</em>{/if}
            </span>
          </button>
        {/each}
      </div>
    {/each}
  {/each}
</div>

<style>
  .rad2 { display: flex; align-items: center; gap: 8px; margin-bottom: 10px; } .rad2 .volno { flex: 1; } .skoky { display: flex; flex: none; } .skoky .tl { padding: 0 10px; } .skokyV { display: none; }
  @media (max-width: 1390px) { .skoky { display: none; } .skokyV { display: block; } }
  .stlpce { position: relative; flex: 1; min-height: 320px; display: grid; grid-template-columns: 34px repeat(var(--n), minmax(196px, 1fr)); grid-template-rows: 52px; grid-auto-rows: max-content; border-radius: 14px; background: var(--plocha); box-shadow: 0 0 0 1px var(--ciara); }
  .stlpce:focus-visible { outline-offset: -2px; border-radius: 14px; }
  .roh { position: sticky; top: 0; left: 0; z-index: 4; background: var(--plocha); }
  .st { position: sticky; top: 0; z-index: 3; display: flex; align-items: center; gap: 10px; height: 52px; padding: 0 12px; background: var(--plocha); box-shadow: inset 0 -1px 0 var(--ciara-2); }
  .st:hover b { color: var(--akcent-text); } .st b { font: 750 15px var(--pismo-titul); }
  .logo { flex: none; display: grid; place-items: center; width: 32px; height: 32px; border-radius: 9px; color: #fff; font: 850 13px var(--pismo-titul); }
  .pas { position: sticky; left: 0; z-index: 2; display: flex; justify-content: center; background: var(--panel); border-top: 1px solid var(--ciara); }
  .pas span { position: sticky; top: 60px; height: fit-content; padding: 12px 0; writing-mode: vertical-rl; transform: rotate(180deg); font-weight: 650; font-size: 13px; color: var(--text-2); white-space: nowrap; }
  .bunka { display: flex; flex-direction: column; gap: 5px; padding: 8px 6px 12px; min-height: 112px; border-top: 1px solid var(--ciara); border-left: 1px solid var(--ciara); }
  .pas[data-pas='teraz'] { background: var(--akcent); } .pas[data-pas='teraz'] span { color: var(--na-akcente); }
  .rel { display: grid; grid-template-columns: 42px minmax(0, 1fr); gap: 8px; padding: 9px 10px 10px 9px; border-radius: 10px; box-shadow: inset 3px 0 0 var(--f); transition: background-color 0.15s, opacity 0.15s; }
  .rel.film { box-shadow: inset 4px 0 0 var(--f); }
  .rel:hover { background: var(--plocha-2); } 
  .rel.vyb, .stlpce:not(.farby) .rel.vyb { box-shadow: inset 0 0 0 2px var(--akcent); } .rel.mimo { opacity: 0.25; }
  time { font-weight: 600; font-size: 14px; color: var(--text-2); }
  .rel b { display: block; font-weight: 680; font-size: 15px; line-height: 1.3; } .film b { font-weight: 780; }
  small, .opis { display: block; font-size: 13px; line-height: 1.38; color: var(--text-2); } small { margin-top: 2px; }
  .opis { margin-top: 3px; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .priebeh { display: block; height: 4px; margin: 5px 0 4px; border-radius: 2px; overflow: hidden; background: color-mix(in oklab, var(--plocha-2), var(--text) 16%); } .priebeh i { display: block; height: 100%; background: var(--akcent-nad); }
  em { display: flex; align-items: center; gap: 5px; margin-top: 5px; font-style: normal; font-weight: 650; font-size: 13px; color: var(--akcent-text); }
  .poz { color: var(--dobre); } .mas { color: var(--zlata-text); }
  .kedy { display: grid; gap: 7px; align-content: start; justify-items: start; }
  .stlpce:not(.farby) .rel { box-shadow: inset 0 0 0 1px var(--ciara); background: var(--plocha); } .stlpce:not(.farby) .rel:hover { background: var(--plocha-2); }
  .znacim .rel, .znacim .rel.film { box-shadow: inset 0 0 0 1px var(--ciara-2); } .znacim .rel:hover { background: var(--plocha-2); } .znacim .rel.ozn, .znacim .rel.ozn:hover { box-shadow: inset 0 0 0 2px var(--akcent); background: var(--akcent-jemny); } .znacim .mimo { cursor: not-allowed; } .videna b { font-weight: 500; color: var(--text-2); }
  @media (max-width: 640px) { .stlpce { grid-template-columns: 30px repeat(var(--n), 172px); } }
</style>
