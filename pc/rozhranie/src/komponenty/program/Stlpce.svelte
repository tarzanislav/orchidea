<script module lang="ts">
  /** Kde bol program naposledy, aby sa po návrate z inej stránky otvoril na tom istom mieste. */
  let naposledy: { kluc: string; den: string; x: number; kotva: { pas: string; o: number } } | null = null
</script>

<script lang="ts">
  import { untrack } from 'svelte'
  import Ikona from '../Ikona.svelte'
  import PrazdneMiesto from '../PrazdneMiesto.svelte'
  import Stvorec from '../Stvorec.svelte'
  import Vyber from '../Vyber.svelte'
  import { S } from '../../lib/slovnik'
  import LogoStanice from './LogoStanice.svelte'
  import { PASY, slovo, type VlastnostiTv } from './tv'
  let { m, druh, dni, druhy, vyb, klik, zavri }: VlastnostiTv = $props()
  let podrobne = $state(true)
  let platno: HTMLElement | undefined = $state()
  /* Staníc môžu byť tisíce, preto sa kreslia len stĺpce, ktoré vidno, a len na ne sa pýta program. */
  let okno = $state(1280), sirka = $state(0), x = $state(0)
  const kolajnica = $derived(okno <= 640 ? 30 : 34)
  const stlpec = $derived(okno <= 640 ? 172 : Math.max(196, (sirka - kolajnica) / Math.max(1, m.stanice.length)))
  const od = $derived(Math.max(0, Math.floor(x / stlpec) - 1)), po = $derived(sirka ? Math.min(m.stanice.length, Math.ceil((x + sirka - kolajnica) / stlpec) + 1) : 0)
  const vid = $derived(m.stanice.slice(od, po).map((s, i) => ({ s, i: od + i })))
  const pasy = $derived(PASY.filter((p) => (p.id !== 'skor' || m.ano.skoncene) && m.stanice.some((s) => m.relacie(s)?.some((r) => r.pas === p.id))))
  const bunky = $derived(pasy.map((p) => vid.map(({ s }) => m.relacie(s)?.filter((r) => r.pas === p.id) ?? [])))
  /* Program je vždy celý; výber len posunie na časť dňa, Celý deň na jeho začiatok. */
  let cast = $state(0)
  const skoky = $derived(pasy.length > 1 ? [{ id: pasy[0]!.id, nazov: 'Celý deň' }, ...pasy.filter((p) => p.id !== 'skor')] : [])
  const caka = $derived(vid.some(({ s }) => !m.relacie(s)))
  /** výška hlavičky so stanicami */
  const HLAVICKA = 60
  const ZACIATOK = { pas: '', o: HLAVICKA }
  const pamat = untrack(() => (naposledy?.kluc === m.kluc && naposledy.den === m.den ? naposledy : null))
  /* Kotva: pás, ktorý je hore, a kde presne. Výška pásov sa mení so stanicami, bez nej by program pri posune do strán skákal. */
  let kotva = pamat?.kotva ?? ZACIATOK
  let den = untrack(() => m.den), nase = 0
  /* Dokedy trvá plynulý skok na časť dňa; keď medzitým prídu nové údaje, `drz` ho dokončí naraz. */
  let skok = 0
  const najdiPas = (id: string) => platno?.querySelector<HTMLElement>(`[data-pas="${id}"]`)
  function drz() {
    nase = performance.now()
    const c = kotva.pas ? najdiPas(kotva.pas) : (najdiPas('teraz') ?? najdiPas('vecer'))
    if (c && platno) platno.scrollTop = c.offsetTop - kotva.o
  }
  $effect(() => { void bunky; void podrobne; if (m.den !== den) { den = m.den; kotva = ZACIATOK; cast = 0 } drz() })
  function posun() {
    if (!platno) return
    const bok = platno.scrollLeft !== x
    x = platno.scrollLeft
    if (performance.now() - nase < 150 || performance.now() < skok) { if (bok) zavri(); return }
    zavri()
    const p = [...platno.querySelectorAll<HTMLElement>('[data-pas]')].filter((c) => c.offsetTop <= platno!.scrollTop + 53).pop()
    kotva = p ? { pas: p.dataset.pas!, o: p.offsetTop - platno.scrollTop } : ZACIATOK
  }
  function skoc(i: number) {
    const id = skoky[i]!.id, c = i ? najdiPas(id) : null
    cast = i
    kotva = { pas: id, o: HLAVICKA }
    skok = performance.now() + 1500
    platno?.scrollTo({ top: c ? c.offsetTop - HLAVICKA : 0, behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' })
  }
  let prvy = true
  $effect(() => {
    if (!sirka) return
    const id = m.stanice.slice(Math.floor(x / stlpec), Math.ceil((x + sirka - kolajnica) / stlpec - 0.02)).map((s) => s.id)
    const c = setTimeout(() => m.vidno?.(id), prvy ? 0 : 150)
    prvy = false
    return () => clearTimeout(c)
  })
  function pripoj(n: HTMLElement) {
    platno = n
    const zmeraj = () => { sirka = n.clientWidth; if (pamat && !x) n.scrollLeft = x = pamat.x }
    zmeraj()
    const r = new ResizeObserver(() => { zmeraj(); drz() })
    r.observe(n)
    return { destroy() { r.disconnect(); naposledy = { kluc, den, x, kotva } } }
  }
  const kluc = untrack(() => m.kluc)
</script>

<svelte:window bind:innerWidth={okno} />

<div class="rad2" class:vela={skoky.length > 5}>
  {@render dni()}<span class="volno"></span>
  <div class="skoky">{#each skoky as p, i (i)}<button class="tl tiche" aria-pressed={cast === i} onclick={() => skoc(i)}>{p.nazov}</button>{/each}</div>
  <div class="skokyV"><Vyber nazov="Časť dňa" vpravo moznosti={skoky.map((p, i) => ({ id: String(i), text: p.nazov }))} vybrane={[String(cast)]} zmen={(v) => skoc(Number(v[0]))} /></div>
  {@render druhy()}
  <button class="tl ikona" aria-pressed={podrobne} onclick={() => (podrobne = !podrobne)} aria-label="Podrobne" title={podrobne ? 'Ukázať stručne' : 'Ukázať podrobne'}><Ikona meno="zoznam" v={19} /></button>
</div>
<div class="ram">
<!-- svelte-ignore a11y_no_noninteractive_tabindex – oblasť sa posúva aj šípkami -->
<div class="stlpce posuv" class:farby={m.ano.farby} class:znacim={m.rezim} use:pripoj onscroll={posun} onscrollend={() => (skok = 0)} onwheel={() => { skok = 0; cast = 0 }} style:--n={m.stanice.length} role="region" aria-label="Program po staniciach" tabindex="0">
  <div class="roh" style:grid-area="1 / 1"></div>
  {#each vid as { s, i } (s.id)}<button class="st" class:hra={m.hrajStanicu} style:grid-area={`1 / ${i + 2}`} onclick={() => m.hrajStanicu?.(s)} title={m.hrajStanicu ? `${S.prehrat} ${s.nazov}` : s.nazov}><LogoStanice {s} v={36} p={14} /><b class="jeden">{s.nazov}</b></button>{/each}
  {#each pasy as p, j (p.id)}
    <div class="pas" data-pas={p.id} style:grid-area={`${j + 2} / 1`}><span>{p.nazov}</span></div>
    {#each vid as { s, i }, n (s.id)}
      <div class="bunka {p.id}" style:grid-area={`${j + 2} / ${i + 2}`}>
        {#each bunky[j]?.[n] ?? [] as r (r.id)}
          {@const ozn = m.rezim && m.ozn(r)}
          {@const neda = m.rezim ? m.neda(r) : ''}
          {@const h = m.ano.hodnotenie && r.hodnotenie}
          {#if r.drobna}
            <button class="rel drobna" class:mimo={(druh && r.druh !== druh) || neda} class:vyb={vyb === r.id} class:ozn aria-pressed={m.rezim ? ozn : undefined} title={neda || `${r.nazov}, ${r.trvanie}`} onclick={(e) => klik(r, e)}>
              <time class="cisla">{r.cas}</time><span class="jeden">{r.nazov}</span>{#each m.znaky(r) as z (z.text)}<em class={z.trieda} title={z.text}><Ikona meno={z.ikona} v={14} /></em>{/each}
            </button>
          {:else}
          <button class="rel {r.druh}" data-druh={r.druh ?? ''} class:mimo={(druh && r.druh !== druh) || neda} class:vyb={vyb === r.id} class:ozn class:videna={m.videna(r)} aria-pressed={m.rezim ? ozn : undefined} title={neda || undefined} onclick={(e) => klik(r, e)}>
            <span class="kedy"><time class="cisla">{r.cas}</time>{#if m.rezim && !neda}<Stvorec {ozn} />{/if}</span>
            <span><b>{r.nazov}</b>
              {#if p.id === 'teraz'}<span class="priebeh"><i style:width={`${r.cast * 100}%`}></i></span>{/if}
              {#if podrobne}<small>{[r.druh && slovo[r.druh], r.trvanie, h && h.toLocaleString('sk', { maximumFractionDigits: 1 })].filter(Boolean).join(' · ')}</small>{/if}
              {#if podrobne && p.id !== 'skor' && r.popis}<span class="opis">{r.popis}</span>{/if}
              {#each m.znaky(r) as z (z.text)}<em class={z.trieda}><Ikona meno={z.ikona} v={14} />{z.text}</em>{/each}
            </span>
          </button>
          {/if}
        {/each}
      </div>
    {/each}
  {/each}
</div>
{#if !pasy.length}<div class="prazdno">{#if caka}<PrazdneMiesto ikona="program" kresba={m.ano.kresby ? 'nacitavam-program' : undefined} nadpis="Načítavam program …" caka />{:else}<PrazdneMiesto ikona="program" nadpis="Program na tento deň stanice nemajú" />{/if}</div>{/if}
</div>

<style>
  .rad2 { display: flex; align-items: center; gap: 8px; margin-bottom: 10px; } .rad2 .volno { flex: 1; } .skoky { display: flex; flex: none; } .skoky .tl { padding: 0 10px; } .skokyV { display: none; }
  @media (max-width: 1700px) { .vela .skoky { display: none; } .vela .skokyV { display: block; } }
  @media (max-width: 1390px) { .skoky { display: none; } .skokyV { display: block; } }
  .ram { position: relative; flex: 1; display: flex; flex-direction: column; min-height: 320px; } .prazdno { position: absolute; inset: 60px 0 0; display: grid; place-content: center; pointer-events: none; }
  .stlpce { position: relative; flex: 1; min-height: 0; overflow-anchor: none; display: grid; grid-template-columns: 34px repeat(var(--n), minmax(196px, 1fr)); grid-template-rows: 60px; grid-auto-rows: max-content; border-radius: 14px; background: var(--plocha); box-shadow: 0 0 0 1px var(--ciara); }
  .stlpce:focus-visible { outline-offset: -2px; border-radius: 14px; }
  .roh { position: sticky; top: 0; left: 0; z-index: 4; background: var(--panel); box-shadow: inset 0 -2px 0 var(--ciara-2); }
  .st { position: sticky; top: 0; z-index: 3; display: flex; align-items: center; gap: 8px; height: 60px; padding: 0 6px 0 9px; background: var(--panel); box-shadow: inset 0 -2px 0 var(--ciara-2); }
  .st:not(.hra) { cursor: default; } .st.hra:hover b { color: var(--akcent-text); } .st b { font: 800 16.5px var(--pismo-titul); letter-spacing: -0.012em; }
  .pas { position: sticky; left: 0; z-index: 2; display: flex; justify-content: center; background: var(--panel); border-top: 1px solid var(--ciara); }
  .pas span { position: sticky; top: 68px; height: fit-content; padding: 12px 0; writing-mode: vertical-rl; transform: rotate(180deg); font-weight: 650; font-size: 13px; color: var(--text-2); white-space: nowrap; }
  .bunka { display: flex; flex-direction: column; gap: 5px; padding: 8px 6px 12px; min-height: 112px; border-top: 1px solid var(--ciara); border-left: 1px solid var(--ciara); }
  .pas[data-pas='teraz'] { background: var(--akcent); } .pas[data-pas='teraz'] span { color: var(--na-akcente); }
  .rel { display: grid; grid-template-columns: 42px minmax(0, 1fr); gap: 8px; padding: 9px 10px 10px 9px; border-radius: 10px; box-shadow: inset 3px 0 0 var(--f, var(--ciara-2)); transition: background-color 0.15s, opacity 0.15s; }
  .rel.film { box-shadow: inset 4px 0 0 var(--f); }
  .rel:hover { background: var(--plocha-2); } 
  /* Filmy majú jemný podklad vo svojej farbe, aby sa medzi reláciami našli na prvý pohľad. */
  .stlpce .rel.film:not(.ozn) { --podklad: 9%; background: color-mix(in oklab, var(--plocha), var(--f, var(--akcent)) var(--podklad)); } .stlpce .rel.film:not(.ozn):hover { --podklad: 16%; }
  .rel.vyb, .stlpce:not(.farby) .rel.vyb { box-shadow: inset 0 0 0 2px var(--akcent); } .rel.mimo { opacity: 0.25; }
  .rel.drobna, .stlpce:not(.farby) .rel.drobna, .znacim .rel.drobna:not(.ozn) { box-shadow: none; background: none; } .rel.drobna { grid-template-columns: 42px minmax(0, 1fr) auto; align-items: center; padding: 3px 10px 3px 9px; font-size: 13px; color: var(--text-2); } .rel.drobna:hover { background: var(--plocha-2); } .drobna time { font-size: 13px; font-weight: 500; } .drobna em { margin: 0; }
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
