<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import { chod, hraj, oznam, stiahni } from '../lib/stav.svelte'
  import { TERAZ, cas, stanice, type Druh, type Relacia, type Stanica } from '../lib/udaje'
  const OD = 17 * 60, DO = 25 * 60, B = 6.2
  const dni = ['Včera', 'Dnes', 'Utorok', 'Streda', 'Štvrtok', 'Piatok', 'Sobota']
  const druhy: [Druh, string][] = [['film', 'Filmy'], ['serial', 'Seriály'], ['dokument', 'Dokumenty'], ['sport', 'Šport'], ['deti', 'Pre deti'], ['sprava', 'Spravodajstvo'], ['zabava', 'Zábava']]
  let den = $state('Dnes')
  let druh = $state<Druh | null>(null)
  let vyb = $state<{ s: Stanica; r: Relacia } | null>(null)
  let oznacene = $state<string[]>(['orbis-1160'])
  let platno: HTMLElement | undefined = $state()
  const kluc = (s: Stanica, r: Relacia) => `${s.id}-${r.od}`
  $effect(() => platno?.scrollTo({ left: (TERAZ - 50 - OD) * B }))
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
    <button class="tl" onclick={() => platno?.scrollTo({ left: (TERAZ - 50 - OD) * B, behavior: 'smooth' })}>Teraz {cas(TERAZ)}</button>
    <button class="tl hlavne" disabled={!oznacene.length} onclick={stiahniOznacene}><Ikona meno="stiahnut" v={18} />Stiahnuť označené ({oznacene.length})</button>
  </div>
  <div class="pilulky filtre"><button class="pilulka" aria-pressed={!druh} onclick={() => (druh = null)}>Všetko</button>{#each druhy as [d, t] (d)}<button class="pilulka" aria-pressed={druh === d} onclick={() => (druh = druh === d ? null : d)}><i class="bod {d}"></i>{t}</button>{/each}</div>

  <div class="mriezka posuv" bind:this={platno}>
    <div class="plocha" style:width={`${150 + (DO - OD) * B}px`}>
      <div class="hodiny"><span class="roh"></span>{#each Array.from({ length: (DO - OD) / 30 }, (_, i) => OD + i * 30) as m (m)}<span class="cisla" style:left={`${150 + (m - OD) * B}px`}>{cas(m)}</span>{/each}</div>
      <div class="teraz" style:left={`${150 + (TERAZ - OD) * B}px`}></div>
      {#each stanice as s (s.id)}
        <div class="riadok">
          <button class="st" onclick={() => hraj({ druh: 'tv', nazov: s.nazov, pod: '', stanica: s }, true)} title={`Pustiť ${s.nazov}`}><span class="logo" style:background={s.farba}>{s.skratka}</span><b class="jeden">{s.nazov}</b></button>
          {#each s.program.filter((r) => r.do > OD && r.od < DO) as r (r.od)}
            {@const od = Math.max(r.od, OD)}
            <button class="rel {r.druh}" class:bolo={r.do <= TERAZ} class:prave={r.od <= TERAZ && r.do > TERAZ} class:mimo={druh && r.druh !== druh} class:vyb={vyb?.r === r} style:left={`${150 + (od - OD) * B}px`} style:width={`${(Math.min(r.do, DO) - od) * B - 4}px`} onclick={() => (vyb = { s, r })}>
              <b class="jeden">{r.nazov}</b><small class="cisla">{cas(r.od)}{#if oznacene.includes(kluc(s, r))}<Ikona meno="stiahnut" v={15} />{/if}</small>
            </button>
          {/each}
        </div>
      {/each}
    </div>
  </div>
</div>

{#if vyb}
  {@const { s, r } = vyb}
  <div class="karta" role="dialog" aria-label={r.nazov}>
    <span class="logo" style:background={s.farba}>{s.skratka}</span>
    <div class="info"><h2>{r.nazov}</h2><p class="tlmene cisla">{s.nazov}, {den.toLowerCase()} {cas(r.od)} – {cas(r.do)} ({r.do - r.od} min)</p><p>{r.popis}</p></div>
    <div class="tl-rad">
      {#if r.od <= TERAZ}<button class="tl hlavne" onclick={() => hraj({ druh: 'tv', nazov: s.nazov, pod: '', stanica: s }, true)}><Ikona meno={r.do <= TERAZ ? 'archiv' : 'hrat'} v={18} />{r.do <= TERAZ ? 'Pustiť z archívu' : 'Pozerať'}</button>
      {:else}<button class="tl hlavne" onclick={() => oznam(`Pripomeniem ti ${r.nazov} päť minút vopred`)}><Ikona meno="zvonec" v={18} />Pripomenúť</button>{/if}
      <button class="tl" aria-pressed={oznacene.includes(kluc(s, r))} onclick={() => oznac(s, r)}><Ikona meno={oznacene.includes(kluc(s, r)) ? 'fajka' : 'stiahnut'} v={18} />{oznacene.includes(kluc(s, r)) ? 'Označené' : 'Stiahnuť'}</button>
      <button class="tl tiche ikona" onclick={() => (vyb = null)} aria-label="Zavrieť"><Ikona meno="x" v={18} /></button>
    </div>
  </div>
{/if}

<style>
  .stranka { display: flex; flex-direction: column; height: 100%; padding-bottom: 18px; }
  .hlava { margin-bottom: 14px; } .filtre { margin-bottom: 16px; }
  .filtre .pilulka { display: inline-flex; align-items: center; gap: 8px; }
  .bod { width: 9px; height: 9px; border-radius: 50%; background: var(--f); }
  .film { --f: oklch(68% 0.16 358); } .serial { --f: oklch(68% 0.14 300); } .dokument { --f: oklch(72% 0.11 200); } .sport { --f: oklch(74% 0.14 145); } .deti { --f: oklch(80% 0.14 85); } .sprava { --f: oklch(70% 0.09 256); } .zabava { --f: oklch(74% 0.14 48); }
  .tl:disabled { opacity: 0.45; }
  .mriezka { flex: 1; min-height: 320px; border-radius: 14px; background: var(--panel); }
  .plocha { position: relative; }
  .hodiny { position: sticky; top: 0; z-index: 4; height: 38px; background: var(--panel); box-shadow: 0 1px 0 var(--ciara); }
  .hodiny > .cisla { position: absolute; top: 9px; padding-left: 8px; font-size: 14px; font-weight: 600; color: var(--text-2); }
  .roh { position: sticky; left: 0; display: block; width: 150px; height: 38px; background: var(--panel); z-index: 1; }
  .teraz { position: absolute; top: 38px; bottom: 0; width: 2px; background: var(--zlata); z-index: 2; pointer-events: none; }
  .teraz::before { content: ''; position: absolute; top: -5px; left: -4px; width: 10px; height: 10px; border-radius: 50%; background: inherit; }
  .riadok { position: relative; height: 62px; }
  .st { position: sticky; left: 0; z-index: 3; display: flex; align-items: center; gap: 10px; width: 150px; height: 62px; padding: 0 8px 0 12px; background: var(--panel); }
  .st:hover b { color: var(--akcent-text); } .st b { font-size: 14px; font-weight: 650; }
  .logo { flex: none; display: grid; place-items: center; width: 38px; height: 38px; border-radius: 10px; color: #fff; font: 850 14px var(--pismo-titul); }
  .rel { position: absolute; top: 3px; height: 56px; padding: 0 12px; border-radius: 10px; background: color-mix(in oklab, var(--plocha), var(--f) 13%); transition: background-color 0.15s, opacity 0.15s; overflow: clip; }
  .rel:hover, .rel.vyb { background: color-mix(in oklab, var(--plocha), var(--f) 32%); }
  .rel.vyb { box-shadow: inset 0 0 0 2px var(--f); }
  .rel.prave { background: color-mix(in oklab, var(--plocha), var(--f) 26%); } .rel.bolo { background: color-mix(in oklab, var(--panel), var(--f) 8%); color: var(--text-2); } .rel.mimo { opacity: 0.28; }
  .rel b, .rel small { position: sticky; left: 162px; width: fit-content; max-width: 100%; }
  .rel b { display: block; font-weight: 650; font-size: 14.500px; } .rel small { display: flex; gap: 6px; align-items: center; font-size: 13px; color: var(--text-2); }
  .karta { position: sticky; bottom: 14px; z-index: 6; display: flex; align-items: center; gap: 18px; margin: 0 32px 14px; padding: 16px 18px; border-radius: 16px; background: var(--plocha-2); box-shadow: var(--tien); animation: hore 0.2s var(--plynule); }
  @keyframes hore { from { transform: translateY(12px); opacity: 0; } }
  .karta .logo { width: 52px; height: 52px; font-size: 18px; } .info { flex: 1; } .tl-rad { display: flex; gap: 8px; }
  .karta .tl:not(.hlavne) { background: var(--plocha); }
  @media (max-width: 900px) { .karta { flex-wrap: wrap; margin-inline: 16px; } .info p:last-child { display: none; } .hlava .volno { display: none; } }
</style>
