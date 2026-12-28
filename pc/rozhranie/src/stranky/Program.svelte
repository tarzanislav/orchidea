<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import { S, trvanie } from '../lib/slovnik'
  import { app, chod, hraj, otvor, oznam, stiahni } from '../lib/stav.svelte'
  import { TERAZ, cas, skupiny, stanice, tituly, vZdroji, type Druh, type Relacia, type Stanica } from '../lib/udaje'
  const dni = ['Včera', 'Dnes', 'Utorok', 'Streda', 'Štvrtok', 'Piatok', 'Sobota']
  const druhy: [Druh, string, string][] = [['film', 'Filmy', 'film'], ['serial', 'Seriály', 'seriál'], ['dokument', 'Dokumenty', 'dokument'], ['sport', 'Šport', 'šport'], ['deti', 'Pre deti', 'pre deti'], ['sprava', 'Spravodajstvo', 'spravodajstvo'], ['zabava', 'Zábava', 'zábava']]
  const slovo = Object.fromEntries(druhy.map(([d, , s]) => [d, s])) as Record<Druh, string>
  let den = $state('Dnes')
  let druh = $state<Druh | null>(null)
  let podrobne = $state(true)
  let vyb = $state.raw<{ s: Stanica; r: Relacia } | null>(null)
  let oznacene = $state<string[]>(['orbis-1160'])
  let platno: HTMLElement | undefined = $state()
  const kluc = (s: Stanica, r: Relacia) => `${s.id}-${r.od}`
  /** Ten istý titul v Kinovni – netreba čakať na vysielanie. */
  const vKinovni = (r: Relacia) => tituly.find((t) => t.nazov === r.nazov && vZdroji(t, 'Kinovna'))
  const stlpce = $derived(stanice.filter((s) => app.skupina === 'Všetky' || (app.skupina === 'Obľúbené' ? app.oblubene.has(s.id) : s.skupina === app.skupina)))

  /* Deň je rozdelený na pásy, aby sa dala porovnať rovnaká časť dňa na všetkých staniciach. */
  const pasy: { id: string; nazov: string; patri: (r: Relacia) => boolean }[] = [
    { id: 'skor', nazov: 'Skôr dnes', patri: (r) => r.do <= TERAZ },
    { id: 'teraz', nazov: 'Práve beží', patri: (r) => r.od <= TERAZ && r.do > TERAZ },
    { id: 'vecer', nazov: 'Večer', patri: (r) => r.od > TERAZ && r.od < 22 * 60 },
    { id: 'neskoro', nazov: 'Neskoro večer', patri: (r) => r.od >= 22 * 60 && r.od < 24 * 60 },
    { id: 'noc', nazov: 'V noci', patri: (r) => r.od >= 24 * 60 },
  ]
  function skoc(id: string, plynule = true) {
    const c = platno?.querySelector<HTMLElement>(`[data-pas="${id}"]`)
    platno?.scrollTo({ top: c ? c.offsetTop - 52 : 0, behavior: plynule && !matchMedia('(prefers-reduced-motion: reduce)').matches ? 'smooth' : 'auto' })
  }
  $effect(() => { if (platno) skoc('teraz', false) })
  function stiahniOznacene() {
    for (const s of stanice) for (const r of s.program) if (oznacene.includes(kluc(s, r))) stiahni({ nazov: r.nazov, pod: `Z archívu stanice ${s.nazov} · dnes ${cas(r.od)}`, scena: s.scena, paleta: s.paleta, gb: 2.4 })
    oznacene = []
    chod('stahovanie')
  }
  function oznac(s: Stanica, r: Relacia) {
    const k = kluc(s, r), i = oznacene.indexOf(k)
    if (i < 0) oznacene.push(k)
    else oznacene.splice(i, 1)
    oznam(i < 0 ? `${r.nazov}: pridané na stiahnutie` : `${r.nazov}: odobraté zo sťahovania`)
  }
</script>

<div class="stranka">
  <div class="hlava">
    <h1>TV program</h1>
    <div class="pilulky">{#each dni as d (d)}<button class="pilulka" aria-pressed={den === d} onclick={() => (den = d)}>{d}</button>{/each}</div>
    <span class="volno"></span>
    <button class="tl hlavne" disabled={!oznacene.length} onclick={stiahniOznacene}><Ikona meno="stiahnut" v={18} />Stiahnuť označené ({oznacene.length})</button>
  </div>
  {#if app.uzke}<div class="pilulky filtre">{#each skupiny as s (s)}<button class="pilulka" aria-pressed={app.skupina === s} onclick={() => (app.skupina = s)}>{s}</button>{/each}</div>{/if}
  <div class="filtre rad2">
    <div class="pilulky">{#each pasy as p (p.id)}<button class="pilulka skok" onclick={() => skoc(p.id)}>{p.nazov}</button>{/each}</div>
    <span class="volno"></span>
    <label class="vyber"><span class="skryte">Druh</span><select id="druh" bind:value={druh}><option value={null}>Všetky druhy</option>{#each druhy as [d, t] (d)}<option value={d}>{t}</option>{/each}</select><Ikona meno="dole" v={15} /></label>
    <button class="tl" aria-pressed={podrobne} onclick={() => (podrobne = !podrobne)}>Podrobne</button>
  </div>

  <!-- svelte-ignore a11y_no_noninteractive_tabindex – oblasť sa posúva aj šípkami -->
  <div class="stlpce posuv" bind:this={platno} style:--n={stlpce.length} role="region" aria-label="Program po staniciach" tabindex="0">
    <div class="roh"></div>
    {#each stlpce as s (s.id)}<button class="st" onclick={() => hraj({ druh: 'tv', nazov: s.nazov, pod: '', stanica: s }, true)} title={`${S.prehrat} ${s.nazov}`}><span class="logo" style:background={s.farba}>{s.skratka}</span><b class="jeden">{s.nazov}</b></button>{/each}
    {#each pasy as p (p.id)}
      <div class="pas" data-pas={p.id}><span>{p.nazov}</span></div>
      {#each stlpce as s (s.id)}
        <div class="bunka {p.id}">
          {#each s.program.filter(p.patri) as r (r.od)}
            <button class="rel {r.druh}" class:mimo={druh && r.druh !== druh} class:vyb={vyb?.r === r} onclick={() => (vyb = { s, r })}>
              <time class="cisla">{cas(r.od)}</time>
              <span><b>{r.nazov}</b>
                {#if p.id === 'teraz'}<span class="priebeh"><i style:width={`${((TERAZ - r.od) / (r.do - r.od)) * 100}%`}></i></span>{/if}
                {#if podrobne}<small>{slovo[r.druh]} · {trvanie(r.do - r.od)}</small>{/if}
                {#if podrobne && p.id !== 'skor'}<span class="opis">{r.popis}</span>{/if}
                {#if vKinovni(r)}<em class="mas"><Ikona meno="film" v={14} />máš v Kinovni</em>{/if}
                {#if oznacene.includes(kluc(s, r))}<em><Ikona meno="stiahnut" v={14} />na stiahnutie</em>{/if}
              </span>
            </button>
          {/each}
        </div>
      {/each}
    {/each}
  </div>
</div>

{#if vyb}
  {@const { s, r } = vyb}
  <div class="karta" role="dialog" aria-label={r.nazov}>
    <span class="logo" style:background={s.farba}>{s.skratka}</span>
    <div class="info"><h2>{r.nazov}</h2><p class="tlmene cisla">{s.nazov}, {den.toLowerCase()} {cas(r.od)} – {cas(r.do)} ({trvanie(r.do - r.od)})</p><p>{r.popis}</p></div>
    <div class="tl-rad">
      {#if r.od <= TERAZ}<button class="tl hlavne" onclick={() => hraj({ druh: 'tv', nazov: s.nazov, pod: '', stanica: s }, true)}><Ikona meno="hrat" v={18} />{S.prehrat}</button>
      {#if r.do > TERAZ && TERAZ - r.od > 4}<button class="tl" onclick={() => { hraj({ druh: 'tv', nazov: s.nazov, pod: '', stanica: s }, true); oznam('Prehráva sa od začiatku relácie') }}><Ikona meno="archiv" v={18} />{S.odZaciatku}</button>{/if}
      {:else}<button class="tl hlavne" onclick={() => oznam(`Pripomeniem ti ${r.nazov} päť minút vopred`)}><Ikona meno="zvonec" v={18} />{S.pripomenut}</button>{/if}
      {#if vKinovni(r)}<button class="tl" onclick={() => otvor(vKinovni(r)!, true)}><Ikona meno="film" v={18} />Otvoriť v Kinovni</button>{/if}
      <button class="tl" aria-pressed={oznacene.includes(kluc(s, r))} onclick={() => oznac(s, r)}><Ikona meno={oznacene.includes(kluc(s, r)) ? 'fajka' : 'stiahnut'} v={18} />{oznacene.includes(kluc(s, r)) ? 'Označené' : S.stiahnut}</button>
      <button class="tl tiche ikona" onclick={() => (vyb = null)} aria-label="Zavrieť"><Ikona meno="x" v={18} /></button>
    </div>
  </div>
{/if}

<style>
  .stranka { display: flex; flex-direction: column; height: 100%; padding-bottom: 18px !important; }
  .hlava { margin-bottom: 12px; } .filtre { margin-bottom: 14px; }
  .rad2 { display: flex; align-items: center; gap: 8px; } .rad2 .volno { flex: 1; }
  .skok { background: none; box-shadow: inset 0 0 0 1px var(--ciara); }
  .vyber { position: relative; flex: none; display: flex; align-items: center; } .vyber :global(svg) { position: absolute; right: 13px; pointer-events: none; }
  .film { --f: oklch(68% 0.16 358); } .serial { --f: oklch(68% 0.14 300); } .dokument { --f: oklch(72% 0.11 200); } .sport { --f: oklch(74% 0.14 145); } .deti { --f: oklch(80% 0.14 85); } .sprava { --f: oklch(70% 0.09 256); } .zabava { --f: oklch(74% 0.14 48); }
  .tl:disabled { opacity: 0.45; }
  .stlpce { position: relative; flex: 1; min-height: 320px; display: grid; grid-template-columns: 34px repeat(var(--n), minmax(196px, 1fr)); grid-template-rows: 52px; grid-auto-rows: max-content; border-radius: 14px; background: var(--panel); }
  .stlpce:focus-visible { outline-offset: -2px; border-radius: 14px; }
  .roh { position: sticky; top: 0; left: 0; z-index: 4; background: var(--panel); }
  .st { position: sticky; top: 0; z-index: 3; display: flex; align-items: center; gap: 10px; height: 52px; padding: 0 12px; background: var(--panel); box-shadow: inset 0 -1px 0 var(--ciara-2); }
  .st:hover b { color: var(--akcent-text); } .st b { font: 750 15px var(--pismo-titul); }
  .logo { flex: none; display: grid; place-items: center; width: 32px; height: 32px; border-radius: 9px; color: #fff; font: 850 13px var(--pismo-titul); }
  .pas { position: sticky; left: 0; z-index: 2; display: flex; justify-content: center; background: var(--plocha); border-top: 1px solid var(--ciara); }
  .pas span { position: sticky; top: 60px; height: fit-content; padding: 12px 0; writing-mode: vertical-rl; transform: rotate(180deg); font-weight: 650; font-size: 13px; color: var(--text-2); white-space: nowrap; }
  .bunka { display: flex; flex-direction: column; gap: 5px; padding: 8px 6px 12px; min-height: 112px; border-top: 1px solid var(--ciara); border-left: 1px solid var(--ciara); }
  .bunka.teraz, .pas[data-pas='teraz'] { background: color-mix(in oklab, var(--panel), var(--text) 5%); }
  .rel { display: grid; grid-template-columns: 42px minmax(0, 1fr); gap: 8px; padding: 9px 10px 10px 9px; border-radius: 10px; box-shadow: inset 3px 0 0 var(--f); transition: background-color 0.15s, opacity 0.15s; }
  .rel.film { box-shadow: none; background: color-mix(in oklab, var(--panel), var(--f) 24%); }
  .rel:hover { background: color-mix(in oklab, var(--panel), var(--f) 20%); } .rel.film:hover { background: color-mix(in oklab, var(--panel), var(--f) 34%); }
  .rel.vyb { box-shadow: inset 0 0 0 2px var(--f); } .rel.mimo { opacity: 0.25; }
  time { font-weight: 600; font-size: 14px; color: var(--text-2); }
  .rel b { display: block; font-weight: 680; font-size: 15px; line-height: 1.3; } .film b { font-weight: 780; }
  small, .opis { display: block; font-size: 13px; line-height: 1.38; color: var(--text-2); } small { margin-top: 2px; }
  .opis { margin-top: 3px; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .priebeh { display: block; height: 4px; margin: 5px 0 4px; border-radius: 2px; overflow: hidden; background: color-mix(in oklab, var(--plocha-2), var(--text) 16%); } .priebeh i { display: block; height: 100%; background: var(--akcent-nad); }
  em { display: flex; align-items: center; gap: 5px; margin-top: 5px; font-style: normal; font-weight: 650; font-size: 13px; color: var(--akcent-text); }
  .mas { color: var(--zlata-text); }
  .karta { position: sticky; bottom: 14px; z-index: 6; display: flex; align-items: center; gap: 18px; margin: 0 calc(32px + var(--okienko, 0px)) 14px 32px; padding: 16px 18px; border-radius: 16px; background: var(--plocha-2); box-shadow: var(--tien); animation: hore 0.2s var(--plynule); }
  @keyframes hore { from { transform: translateY(12px); opacity: 0; } }
  .karta .logo { width: 52px; height: 52px; font-size: 18px; } .info { flex: 1; } .tl-rad { display: flex; gap: 8px; flex-wrap: wrap; justify-content: flex-end; }
  .karta .tl:not(.hlavne) { background: var(--plocha); }
  @media (max-width: 900px) { .karta { flex-wrap: wrap; margin-inline: 16px; } .info p:last-child { display: none; } .hlava .volno { display: none; } }
  @media (max-width: 640px) { .stlpce { grid-template-columns: 30px repeat(var(--n), 172px); } .rad2 .volno, .rad2 .tl { display: none; } .rad2 { overflow: clip; } }
</style>
