<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import Obraz from '../komponenty/Obraz.svelte'
  import { S, trvanie } from '../lib/slovnik'
  import { app, hraj, oznam, stiahni } from '../lib/stav.svelte'
  import { TERAZ, cas, skupiny, stanice, teraz, type Stanica } from '../lib/udaje'
  let q = $state('')
  let vyb = $state<Stanica>(app.hra?.stanica ?? stanice[4]!)
  const vPanele = $derived(app.rozlozenie !== 3 && !app.uzke)
  const cisty = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase()
  const zoznam = $derived(stanice.filter((s) => (app.skupina === 'Všetky' || (app.skupina === 'Obľúbené' ? app.oblubene.has(s.id) : s.skupina === app.skupina)) && cisty(`${s.nazov} ${teraz(s).nazov}`).includes(cisty(q))))
  const r = $derived(teraz(vyb))
  const pusti = (s: Stanica) => hraj({ druh: 'tv', nazov: s.nazov, pod: '', stanica: s }, true)
  function hviezda(id: string) {
    const n = new Set(app.oblubene)
    if (!n.delete(id)) n.add(id)
    app.oblubene = n
  }
</script>

<div class="stranka">
  <div class="hlava">
    <h1>Stanice</h1>{#if vPanele && app.skupina !== 'Všetky'}<span class="tlmene">{app.skupina}</span>{/if}<span class="volno"></span>
    <label class="filter"><Ikona meno="hladat" v={17} /><input id="filter-stanic" bind:value={q} placeholder="Stanica alebo relácia" aria-label="Hľadať v staniciach" /></label>
  </div>
  {#if !vPanele}<div class="pilulky">{#each skupiny as s (s)}<button class="pilulka" aria-pressed={app.skupina === s} onclick={() => (app.skupina = s)}>{s}</button>{/each}</div>{/if}
  <div class="dva">
    <ul>
      {#each zoznam as s (s.id)}
        {@const n = teraz(s)}
        <li class:vyb={s === vyb}>
          <button class="stanica" onclick={() => (vyb = s)} ondblclick={() => pusti(s)}>
            <span class="cislo cisla">{s.cislo}</span><span class="logo" style:background={s.farba}>{s.skratka}</span>
            <span class="meno"><b class="jeden">{s.nazov}</b><small class="jeden">{n.nazov}</small></span>
            <span class="cas"><small class="cisla">{cas(n.od)} – {cas(n.do)}</small><span><i style:width={`${((TERAZ - n.od) / (n.do - n.od)) * 100}%`}></i></span></span>
          </button>
          <button class="tl tiche ikona hv" aria-pressed={app.oblubene.has(s.id)} onclick={() => hviezda(s.id)} aria-label={`Obľúbená ${s.nazov}`} title={app.oblubene.has(s.id) ? 'Odobrať z obľúbených' : 'Pridať k obľúbeným'}><Ikona meno={app.oblubene.has(s.id) ? 'plna' : 'hviezda'} /></button>
        </li>
      {:else}<li class="nic">Tomuto hľadaniu nezodpovedá žiadna stanica. <button class="tl" onclick={() => { q = ''; app.skupina = 'Všetky' }}>{S.vsetko}</button></li>{/each}
    </ul>
    <aside>
      <button class="nahlad" onclick={() => pusti(vyb)} aria-label={`${S.prehrat} ${vyb.nazov}`}><Obraz scena={vyb.scena} paleta={vyb.paleta} /><span class="hr"><Ikona meno="hrat" v={28} /></span></button>
      <p class="kde"><span class="logo maly" style:background={vyb.farba}>{vyb.skratka}</span>{vyb.nazov}</p>
      <h2>{r.nazov}</h2>
      <p class="tlmene cisla">{cas(r.od)} – {cas(r.do)}, zostáva {trvanie(r.do - TERAZ)}</p>
      <p class="opis">{r.popis}</p>
      <div class="tl-rad"><button class="tl hlavne" onclick={() => pusti(vyb)}><Ikona meno="hrat" v={18} />{S.prehrat}</button><button class="tl" onclick={() => { pusti(vyb); oznam('Prehráva sa od začiatku relácie') }}><Ikona meno="archiv" v={18} />{S.odZaciatku}</button><button class="tl ikona" onclick={() => stiahni({ nazov: r.nazov, pod: `Z archívu stanice ${vyb.nazov} · dnes ${cas(r.od)}`, scena: vyb.scena, paleta: vyb.paleta, gb: 2.4 })} aria-label={S.stiahnut} title="Stiahnuť, keď sa relácia skončí"><Ikona meno="stiahnut" v={18} /></button></div>
      <h3>Potom</h3>
      <ol>{#each vyb.program.filter((x) => x.od >= r.do) as x (x.od)}<li><span class="cisla tlmene">{cas(x.od)}</span><span>{x.nazov}</span></li>{/each}</ol>
      <p class="male tlmene">Archív {vyb.archiv} dní dozadu</p>
    </aside>
  </div>
</div>

<style>
  .filter { display: flex; align-items: center; gap: 9px; width: 270px; height: 38px; padding: 0 13px; border-radius: 10px; background: var(--plocha); color: var(--text-3); }
  .filter input { width: 100%; border: 0; background: none; color: var(--text); }
  .filter input::placeholder { color: var(--text-3); }
  .dva { display: grid; grid-template-columns: minmax(0, 1fr) 372px; gap: 26px; margin-top: 18px; align-items: start; }
  ul > li { display: flex; align-items: center; border-radius: 14px; padding-right: 8px; }
  ul > li:hover { background: var(--plocha); } li.vyb { background: var(--akcent-jemny) !important; }
  .stanica { flex: 1; display: grid; grid-template-columns: 26px 46px minmax(0, 1fr) 132px; gap: 14px; align-items: center; padding: 9px 10px; border-radius: 14px; }
  .cislo { text-align: right; color: var(--text-3); font-weight: 600; }
  .logo { display: grid; place-items: center; width: 46px; height: 46px; border-radius: 11px; color: #fff; font: 850 16px var(--pismo-titul); }
  .maly { display: inline-grid; width: 30px; height: 30px; border-radius: 8px; font-size: 13px; }
  b { display: block; font-weight: 650; } small { display: block; font-size: 13.500px; color: var(--text-2); }
  .cas span { display: block; height: 4px; margin-top: 7px; border-radius: 2px; overflow: hidden; background: color-mix(in oklab, var(--plocha-2), var(--text) 14%); }
  .cas i { display: block; height: 100%; background: var(--akcent-nad); }
  .hv { color: var(--text-3); } .hv[aria-pressed='true'] { color: var(--zlata); }
  .nic { gap: 14px; flex-wrap: wrap; padding: 24px 14px; color: var(--text-2); } .nic:hover { background: none; }
  aside { position: sticky; top: 24px; }
  .nahlad { position: relative; display: block; width: 100%; aspect-ratio: 16 / 9; border-radius: var(--r-velky); overflow: hidden; margin-bottom: 16px; }
  .hr { position: absolute; inset: 0; margin: auto; display: grid; place-items: center; width: 62px; height: 62px; border-radius: 50%; background: #fff; color: #11162a; box-shadow: 0 8px 30px rgb(0 0 0 / 0.35); transition: transform 0.15s; }
  .nahlad:hover .hr { transform: scale(1.08); }
  .kde { display: flex; align-items: center; gap: 10px; font-weight: 650; margin-bottom: 8px; }
  aside h2 { font-size: 24px; font-weight: 820; margin-bottom: 3px; } .opis { margin: 12px 0 16px; color: var(--text-2); }
  .tl-rad { display: flex; gap: 8px; flex-wrap: wrap; } aside h3 { margin: 22px 0 6px; }
  ol { margin: 0 0 14px; padding: 0; list-style: none; } ol li { display: grid; grid-template-columns: 50px minmax(0, 1fr); gap: 10px; padding: 6px 0; }
  @media (max-width: 1180px) { .dva { grid-template-columns: minmax(0, 1fr) 310px; gap: 18px; } .stanica { grid-template-columns: 24px 46px minmax(0, 1fr); } .cas { display: none; } }
  @media (max-width: 820px) { .tl-rad { margin-top: 12px; } .dva { grid-template-columns: minmax(0, 1fr); } aside { order: -1; position: static; } .opis, aside h3, ol, aside > .male { display: none; } .filter { width: 100%; } }
</style>
