<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import Kresba from '../komponenty/Kresba.svelte'
  import Obraz from '../komponenty/Obraz.svelte'
  import Prazdne from '../komponenty/Prazdne.svelte'
  import { S, dniArchivu, trvanie } from '../lib/slovnik'
  import { app, chod, hraj, hrajStanicu, oblubenaStanica, oznam, staniceSkupiny, stiahni, zobraz, zvacsi } from '../lib/stav.svelte'
  import { TERAZ, cas, cast, dalej, programDna, skupiny, stanice, teraz, type Relacia, type Stanica } from '../lib/udaje'
  // raw: porovnáva sa s položkami zoznamu, preto nesmie byť obalená
  let vyb = $state.raw<Stanica>(stanice[4]!)
  let pred = $state(0)
  const zoznam = $derived(staniceSkupiny(app.skupina))
  /* Logo rastie naplno, písmo z polovice, aby pri malých okienkach ostalo čitateľné. */
  const z = $derived(app.velkost / 100)
  const r = $derived(teraz(vyb))
  /** Stanica, ktorá práve hrá v paneli vpravo. */
  const hra = $derived(app.hra?.druh === 'tv' && !app.velky ? stanice.find((s) => s.id === app.hra!.stanica!.id)! : null)
  $effect.pre(() => { const s = stanice.find((x) => x.id === app.hra?.stanica?.id); if (s) { vyb = s; pred = 0 } })
  const hlavna = $derived(hra ?? vyb)
  const dni = $derived(['Dnes', 'Včera', 'so 26. 12.', 'pi 25. 12.', 'št 24. 12.', 'st 23. 12.', 'ut 22. 12.'].slice(0, Math.min(7, vyb.archiv + 1)))
  const program = $derived(programDna(vyb, pred))
  const stav = (x: Relacia) => (pred || x.do <= TERAZ ? 'bolo' : x.od <= TERAZ ? 'teraz' : 'bude')
  function vyberStanicu(s: Stanica) { vyb = s; pred = 0 }
  function zArchivu(x: Relacia) { hraj({ druh: 'tv', nazov: vyb.nazov, pod: `Z archívu, ${dni[pred]!.toLowerCase()} ${cas(x.od)}`, stanica: vyb }, true); oznam(`${x.nazov}: prehráva sa z archívu`) }
  const stiahniRel = (x: Relacia) => stiahni({ nazov: x.nazov, pod: `Z archívu stanice ${vyb.nazov} · ${dni[pred]!.toLowerCase()} ${cas(x.od)}`, scena: vyb.scena, paleta: vyb.paleta, gb: 2.4 })
  function klaves(e: KeyboardEvent) {
    if (app.velky || app.hladanie || e.target instanceof HTMLInputElement) return
    const o = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0
    if (o) { e.preventDefault(); const n = zoznam[Math.max(0, Math.min(zoznam.length - 1, zoznam.indexOf(vyb) + o))]; if (n) { vyberStanicu(n); document.getElementById(`st-${n.id}`)?.scrollIntoView({ block: 'nearest' }) } }
    else if (e.key === 'Enter' && !(e.target instanceof HTMLButtonElement)) hrajStanicu(vyb)
  }
</script>

<svelte:window onkeydown={klaves} />

{#snippet logo(s: Stanica, v: number)}<span class="logo" style:background={s.farba} style:width={`${v}px`} style:height={`${v}px`} style:font-size={`${v * 0.35}px`}>{s.skratka}</span>{/snippet}
{#snippet hviezda(s: Stanica)}<button class="tl tiche ikona hv" aria-pressed={app.mojProgram.includes(s.id)} onclick={() => oblubenaStanica(s.id)} aria-label={`Môj program: ${s.nazov}`} title={app.mojProgram.includes(s.id) ? 'Odobrať z Môjho programu' : 'Pridať do Môjho programu'}><Ikona meno={app.mojProgram.includes(s.id) ? 'plna' : 'hviezda'} /></button>{/snippet}

<div class="stranka ziva">
  <div class="hlava">
    <h1>{app.skupina === 'Všetky' ? 'Živá TV' : app.skupina}</h1><span class="tlmene cisla">{zoznam.length}</span>{#if app.skupina === 'Môj program' && zoznam.length}<button class="tl tiche" onclick={() => chod('mojprogram')}><Ikona meno="nastavenia" v={18} />Zostaviť</button>{/if}<span class="volno"></span>
    <label class="mierka" title="Veľkosť staníc"><span class="maly"></span><input id="velkost-stanic" type="range" class="vzdy" min="80" max="170" step="5" value={app.velkost} style:--p={`${((app.velkost - 80) / 90) * 100}%`} oninput={(e) => zobraz({ velkost: +e.currentTarget.value })} aria-label="Veľkosť staníc" /><span class="velky"></span></label>
    <div class="segment" role="group" aria-label="Zobrazenie"><button aria-pressed={app.pohlad === 'mriezka'} onclick={() => zobraz({ pohlad: 'mriezka' })} title="Mriežka" aria-label="Mriežka"><Ikona meno="mriezka" v={19} /></button><button aria-pressed={app.pohlad === 'zoznam'} onclick={() => zobraz({ pohlad: 'zoznam' })} title="Zoznam" aria-label="Zoznam"><Ikona meno="zoznam" v={19} /></button></div>
  </div>
  {#if app.uzke}<div class="pilulky">{#each skupiny as s (s)}<button class="pilulka" aria-pressed={app.skupina === s} onclick={() => (app.skupina = s)}>{s}</button>{/each}</div>{/if}
  <div class="dva">
    <div class="stanice posuv" style:--z={z} style:--t={1 + (z - 1) * 0.5}>
    {#if !zoznam.length}
      <Prazdne ikona="hviezda" kresba="vyber-si-stanice" nadpis="Môj program je zatiaľ prázdny" text="Klikni na hviezdičku pri stanici alebo si ho zostav naraz."><button class="tl hlavne" onclick={() => chod('mojprogram')}>Zostaviť Môj program</button><button class="tl" onclick={() => (app.skupina = 'Všetky')}>{S.vsetko}</button></Prazdne>
    {:else if app.pohlad === 'zoznam'}
      <ul class="riadky">
        {#each zoznam as s (s.id)}
          {@const n = teraz(s)}
          <li id={`st-${s.id}`} class:vyb={s === vyb}>
            <button class="stanica" onclick={() => vyberStanicu(s)} ondblclick={() => hrajStanicu(s)}>
              {@render logo(s, 46 * z)}
              <span class="meno"><b class="jeden">{s.nazov}{#if hra === s}<i class="hra" title="Prehráva sa"><u></u><u></u><u></u></i>{/if}</b><small class="jeden">{n ? n.nazov : 'Bez programu'}</small></span>
              <span class="cas">{#if n}<small class="cisla">{cas(n.od)} – {cas(n.do)}</small><span class="pas"><i style:width={`${cast(n) * 100}%`}></i></span>{/if}</span>
              <span class="arch" class:bez={!s.archiv} title={s.archiv ? `Archív ${dniArchivu(s.archiv)} dozadu` : 'Stanica nemá archív'}>{#if s.archiv}<Ikona meno="archiv" v={15} />{/if}{dniArchivu(s.archiv)}</span>
              <span class="potom jeden"><small>{#if dalej(s)}<span class="cisla">{cas(dalej(s)!.od)}</span> {dalej(s)!.nazov}{/if}</small></span>
            </button>
            {@render hviezda(s)}
          </li>
        {/each}
      </ul>
    {:else}
      <ul class="karty">
        {#each zoznam as s (s.id)}
          {@const n = teraz(s)}
          <li id={`st-${s.id}`} class:vyb={s === vyb}>
            <button onclick={() => vyberStanicu(s)} ondblclick={() => hrajStanicu(s)}>
              <span class="hore">{@render logo(s, 42 * z)}<span><b class="jeden">{s.nazov}</b><small class="jeden">{hra === s ? 'Prehráva sa' : s.skupina}</small></span></span>
              <span class="rel jeden">{n ? n.nazov : 'Bez programu'}</span>
              <span class="pas" class:prazdny={!n}><i style:width={`${cast(n) * 100}%`}></i></span>
              <span class="dolu"><small class="cisla">{n ? `do ${cas(n.do)}` : ''}</small><small class="arch" class:bez={!s.archiv} title={s.archiv ? `Archív ${dniArchivu(s.archiv)} dozadu` : 'Stanica nemá archív'}>{#if s.archiv}<Ikona meno="archiv" v={15} />{/if}{dniArchivu(s.archiv)}</small></span>
            </button>
            {@render hviezda(s)}
          </li>
        {/each}
      </ul>
    {/if}
    </div>
    <aside>
      <div class="nahlad" class:zive={!!hra} style:view-transition-name={hra ? 'obraz' : null}>
        <Obraz scena={hlavna.scena} paleta={hlavna.paleta} />
        {#if hra}
          <button class="cele" onclick={() => zvacsi(true)} aria-label={`Zväčšiť ${hra.nazov}`} title="Zväčšiť na celé okno (F)"></button>
          <span class="stitok">Prehráva sa: {hra.nazov}</span>
          <span class="ovl"><button onclick={() => (app.hra_bezi = !app.hra_bezi)} aria-label={app.hra_bezi ? 'Pozastaviť' : 'Prehrať'}><Ikona meno={app.hra_bezi ? 'pauza' : 'hrat'} v={18} /></button><button onclick={() => zvacsi(true)} aria-label="Zväčšiť" title="Zväčšiť na celé okno"><Ikona meno="cela" v={18} /></button></span>
        {:else}<button class="cele" onclick={() => hrajStanicu(vyb, false)} aria-label={`${S.prehrat} ${vyb.nazov}`}><span class="hr"><Ikona meno="hrat" v={28} /></span></button>{/if}
      </div>
      <div class="pod posuv">
      <p class="kde">{@render logo(vyb, 30)}{vyb.nazov}<span class="tlmene">{vyb.archiv ? `archív ${dniArchivu(vyb.archiv)}` : dniArchivu(0)}</span></p>
      <h2>{r ? r.nazov : 'Stanica neposiela program'}</h2>
      {#if !r && app.ano.kresby}<Kresba meno="stanica-nema-program" v={150} />{/if}
      {#if r}<p class="tlmene cisla">{cas(r.od)} – {cas(r.do)}, zostáva {trvanie(r.do - TERAZ)}</p><p class="opis">{r.popis}</p>{/if}
      <div class="tl-rad"><button class="tl hlavne" onclick={() => hrajStanicu(vyb, false)}><Ikona meno="hrat" v={18} />{S.prehrat}</button>{#if r && vyb.archiv}<button class="tl" onclick={() => { hrajStanicu(vyb); oznam('Prehráva sa od začiatku relácie') }}><Ikona meno="archiv" v={18} />{S.odZaciatku}</button><button class="tl ikona" onclick={() => stiahniRel(r)} aria-label={S.stiahnut} title="Stiahnuť, keď sa relácia skončí"><Ikona meno="stiahnut" v={18} /></button>{/if}</div>
      {#if vyb.program.length}
        {#if dni.length > 1}<div class="dni" role="group" aria-label="Deň programu">{#each dni as d, i (d)}<button class="pilulka" aria-pressed={pred === i} onclick={() => (pred = i)}>{d}</button>{/each}</div>{:else}<h3>Program</h3>{/if}
        <ol>
          {#each program.filter((x) => pred || x.do > TERAZ - 90) as x (x.od)}
            {@const st = stav(x)}
            <li class={st}><span class="cisla">{cas(x.od)}</span><span class="nazov">{x.nazov}</span>
              {#if st === 'bolo' && vyb.archiv}<span class="akcie"><button onclick={() => zArchivu(x)} aria-label={`${S.prehrat} ${x.nazov}`} title="Prehrať z archívu"><Ikona meno="hrat" v={17} /></button><button onclick={() => stiahniRel(x)} aria-label={`${S.stiahnut} ${x.nazov}`} title={S.stiahnut}><Ikona meno="stiahnut" v={17} /></button></span>
              {:else if st === 'bude'}<span class="akcie"><button onclick={() => oznam(`Pripomeniem ti ${x.nazov} päť minút vopred`)} aria-label={`${S.pripomenut} ${x.nazov}`} title={S.pripomenut}><Ikona meno="zvonec" v={17} /></button></span>{/if}</li>
          {/each}
        </ol>
      {/if}
      </div>
    </aside>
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
  .logo { flex: none; display: grid; place-items: center; border-radius: 24%; color: #fff; font-weight: 850; font-family: var(--pismo-titul); }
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
  .stitok { position: absolute; left: 10px; top: 10px; padding: 3px 10px; border-radius: 9px; background: rgb(8 12 26 / 0.78); color: #fff; font-size: 13px; font-weight: 650; pointer-events: none; }
  .ovl { position: absolute; right: 10px; bottom: 10px; display: flex; gap: 6px; } .ovl button { display: grid; place-items: center; width: 38px; height: 38px; border-radius: 10px; background: rgb(8 12 26 / 0.78); color: #fff; } .ovl button:hover { background: rgb(8 12 26 / 0.95); }
  .kde { display: flex; align-items: center; gap: 10px; font-weight: 650; margin-bottom: 8px; } .kde .tlmene { margin-left: auto; font-size: 13.5px; font-weight: 500; }
  aside h2 { font-size: 24px; font-weight: 820; margin-bottom: 3px; } .opis { margin: 10px 0 0; color: var(--text-2); }
  .tl-rad { display: flex; gap: 8px; flex-wrap: wrap; margin-top: 16px; } aside h3 { margin: 20px 0 6px; }
  .dni { display: flex; gap: 5px; margin: 20px 0 8px; overflow-x: auto; scrollbar-width: none; } .dni .pilulka { flex: none; height: 32px; padding: 0 12px; }
  ol { margin: 0 0 14px; padding: 0; list-style: none; } ol li { display: grid; grid-template-columns: 46px minmax(0, 1fr) auto; gap: 10px; align-items: center; min-height: 40px; padding: 4px 6px 4px 10px; border-radius: 10px; }
  ol li:hover { background: var(--plocha-2); } ol .cisla { font-weight: 600; font-size: 14px; color: var(--text-2); } .bolo .nazov { color: var(--text-2); } .teraz { background: var(--akcent-jemny); font-weight: 680; }
  .akcie { display: flex; opacity: 0; } li:hover .akcie, .akcie:focus-within { opacity: 1; } .akcie button { display: grid; place-items: center; width: 32px; height: 32px; border-radius: 9px; color: var(--text-2); } .akcie button:hover { background: var(--plocha-2); color: var(--text); }
  @media (max-width: 1420px) { .stanica { grid-template-columns: auto minmax(0, 1fr) 116px 78px; } .potom { display: none; } }
  @media (max-width: 1180px) { .dva { grid-template-columns: minmax(0, 1fr) 310px; gap: 18px; } .stanica { grid-template-columns: auto minmax(0, 1fr) 78px; } .cas { display: none; } }
  @media (max-width: 820px) { .ziva { height: auto; } .dva { display: flex; flex-direction: column; } .stanice { overflow: visible; } aside { order: -1; } .opis, .dni, aside h3, ol, .mierka { display: none; } }
</style>
