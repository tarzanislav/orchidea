<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import KartaZoznamu from '../komponenty/KartaZoznamu.svelte'
  import Kresba from '../komponenty/Kresba.svelte'
  import Obraz from '../komponenty/Obraz.svelte'
  import Plagat from '../komponenty/Plagat.svelte'
  import Otvorit from '../komponenty/otvorit/Otvorit.svelte'
  import Usporiadat from '../komponenty/Usporiadat.svelte'
  import { otvoritNavrhu } from '../navrh/otvorit.svelte'
  import { S } from '../lib/slovnik'
  import { app, chod, hrajAlbum, hrajStanicu, hrajTitul, otvor, oznam, platneZoznamy } from '../lib/stav.svelte'
  import { albumy, cas, cast, stanice, teraz, titul, tituly } from '../lib/udaje'
  const hlavny = titul('majak')
  const dalsie = tituly.filter((t) => t.priebeh && t !== hlavny)
  const vecer = ['fatra', 'luna', 'orbis', 'arena', 'dunaj', 'retro'].map((id) => stanice.find((s) => s.id === id)!)
  const tematicke = $derived(platneZoznamy())
  const pripojene = $derived(app.ucty.iptv || app.ucty.kinovna || app.ucty.hudba)
  const PRVE = [
    { modul: 'tv', kresba: 'vyber-si-stanice', ikona: 'ziva', nazov: 'Televízia', text: 'Stanice, TV program, archív, filmy a seriály od poskytovateľa IPTV.', tlacidlo: 'Pripojiť IPTV', ako: () => chod('ucet') },
    { modul: 'kinovna', kresba: 'film', ikona: 'film', nazov: 'Kinovna', text: 'Filmy a seriály, rozpozerané a zoznamy, rovnaké ako na krabičke.', tlacidlo: 'Pripojiť Kinovnu', ako: () => chod('prehlad') },
    { modul: 'lyra', kresba: 'hudba-a-divadlo', ikona: 'hudba', nazov: 'Hudba', text: 'Vyber priečinok s hudbou. Rádiá hrajú hneď, netreba nič pripájať.', tlacidlo: 'Vybrať priečinok', ako: () => { app.ucty.hudba = true; chod('hudba') } },
  ] as const
</script>

{#if !pripojene}
<div class="stranka prve">
  <img src="./orchidea.png" alt="" width="84" height="84" />
  <h1>Čo chceš mať v ORCHIDEI?</h1>
  <p class="uvod">Začni čímkoľvek z toho. Ostatné pridáš kedykoľvek neskôr v Nastaveniach.</p>
  <div class="tri">{#each PRVE.filter((p) => app.ano[p.modul]) as p (p.nazov)}<article>{#if app.ano.kresby}<Kresba meno={p.kresba} v={150} />{:else}<span><Ikona meno={p.ikona} v={54} /></span>{/if}<h2>{p.nazov}</h2><p>{p.text}</p><button class="tl hlavne velke" onclick={p.ako}>{p.tlacidlo}</button></article>{/each}</div>
  <div class="hned"><span>Máš film v počítači? Netreba nič pripájať.</span><Otvorit akcie={otvoritNavrhu} /></div>
</div>
{:else}
<div class="stranka">
  <div class="hlava uzka"><h1 class="skryte">Domov</h1><span class="volno"></span><Otvorit akcie={otvoritNavrhu} bind:otvorene={app.otvara} /><Usporiadat riadky={app.riadkyDomova} zmen={(r) => (app.riadkyDomova = r)} /></div>
  {#each app.riadkyDomova.filter((r) => r.vidno && (r.id === 'pokracovat' ? app.ucty.iptv || app.ucty.kinovna : r.id === 'tv' ? app.ano.tv && app.ucty.iptv : r.id === 'nove' ? app.ano.kinovna && app.ucty.kinovna : r.id === 'tematicke' ? app.ano.kinovna && app.ucty.kinovna && tematicke.length : r.id === 'hudba' ? app.ano.lyra && app.ucty.hudba : true)) as riadok (riadok.id)}
  {#if riadok.id === 'pokracovat'}
  <section class="hrdina">
    <div class="hlavny">
      <div class="kresba"><Obraz scena={hlavny.scena} paleta={hlavny.paleta} /></div>
      <div class="text">
        <p class="pokr">Pokračovať, zostáva {hlavny.zostava}</p>
        <h1>{hlavny.nazov}</h1>
        <p class="opis">{hlavny.popis}</p>
        <div class="tl-rad">
          <button class="tl hlavne velke" onclick={() => hrajTitul(hlavny)}><Ikona meno="hrat" />Pokračovať</button>
          <button class="tl velke sklo" onclick={() => otvor(hlavny)}>Podrobnosti</button>
        </div>
      </div>
      <span class="priebeh"><i style:width={`${hlavny.priebeh! * 100}%`}></i></span>
    </div>
    <div class="dalsie">
      {#each dalsie as t (t.id)}
        <button class="mala" onclick={() => hrajTitul(t)}>
          <Obraz scena={t.scena} paleta={t.paleta} />
          <span class="popis"><b class="jeden">{t.nazov}</b><small class="jeden">{t.diel ? `${t.diel} · ` : ''}zostáva {t.zostava}</small></span>
          <span class="hr"><Ikona meno="hrat" v={20} /></span>
          <span class="priebeh"><i style:width={`${t.priebeh! * 100}%`}></i></span>
        </button>
      {/each}
    </div>
  </section>
  {:else if riadok.id === 'tv'}
  <section>
    <div class="nadpis"><h2>Práve v televízii</h2><button class="tl tiche" onclick={() => chod('ziva')} aria-label="Živá TV, zobraziť všetko">{S.vsetko}</button></div>
    <div class="tv">
      {#each vecer as s (s.id)}
        {@const r = teraz(s)}
        <button onclick={() => hrajStanicu(s)}>
          <span class="logo" style:background={s.farba}>{s.skratka}</span>
          <span class="co"><b class="jeden">{r?.nazov}</b><small class="jeden">{s.nazov} · do {cas(r?.do ?? 0)}</small><span class="cas"><i style:width={`${cast(r) * 100}%`}></i></span></span>
        </button>
      {/each}
    </div>
  </section>
  {:else if riadok.id === 'tematicke'}
  <section>
    <div class="nadpis"><h2>{riadok.nazov}</h2></div>
    <div class="temy">{#each tematicke as z (z.id)}<KartaZoznamu {z} />{/each}</div>
  </section>
  {:else if riadok.id === 'nove'}
  <section>
    <div class="nadpis"><h2>Novinky</h2><button class="tl tiche" onclick={() => chod('prehlad')} aria-label="Kinovna, zobraziť všetko">{S.vsetko}</button></div>
    <div class="rad">{#each tituly.filter((t) => t.nove) as t (t.id)}<Plagat {t} sirka={168} />{/each}</div>
  </section>
  {:else}
  <section>
    <div class="nadpis"><h2>Na počúvanie</h2><button class="tl tiche" onclick={() => chod('hudba')} aria-label="Hudba, zobraziť všetko">{S.vsetko}</button></div>
    <div class="rad">
      {#each albumy as a (a.id)}
        <button class="album" onclick={() => hrajAlbum(a)}><span class="obal"><Obraz scena={a.scena} paleta={a.paleta} /><span class="hr"><Ikona meno="hrat" v={20} /></span></span><b class="jeden">{a.nazov}</b><small class="jeden">{a.autor}</small></button>
      {/each}
    </div>
  </section>
  {/if}
  {/each}
</div>
{/if}

<style>
  .uzka { margin-bottom: 10px; }
  .prve { display: grid; justify-items: center; align-content: center; min-height: 100%; text-align: center; } .prve img { border-radius: 22px; margin-bottom: 20px; } .prve h1 { font-size: clamp(30px, 4vw, 46px); font-weight: 870; } .uvod { margin: 10px 0 34px; font-size: 17px; color: var(--text-2); }
  .tri { display: grid; grid-template-columns: repeat(auto-fit, minmax(250px, 1fr)); gap: 16px; width: min(1000px, 100%); } article { display: grid; justify-items: center; align-content: start; grid-template-rows: auto auto 1fr auto; gap: 8px; padding: 32px 26px 26px; border-radius: 22px; background: var(--plocha); } article > span:not([aria-hidden]) { display: grid; place-items: center; width: 132px; height: 132px; margin-bottom: 6px; border-radius: 50%; background: var(--akcent-jemny); color: var(--akcent-text); } article p { margin-bottom: 16px; color: var(--text-2); }
  .hned { display: flex; align-items: center; flex-wrap: wrap; justify-content: center; gap: 10px 16px; margin-top: 26px; color: var(--text-2); font-weight: 550; }
  section + section { margin-top: 34px; }
  .hrdina { display: grid; grid-template-columns: minmax(0, 2.35fr) minmax(0, 1fr); gap: 14px; }
  .hlavny { position: relative; min-height: clamp(330px, 46vh, 470px); border-radius: var(--r-velky); overflow: hidden; color: #fff; display: flex; align-items: flex-end; }
  .kresba { position: absolute; inset: 0; transform: scale(1.4); transform-origin: 0 52%; }
  .hlavny .text { position: relative; width: 100%; padding: 120px 34px 34px; background: linear-gradient(transparent, rgb(6 12 28 / 0.8) 70%); }
  .hlavny h1 { font-size: clamp(30px, 3.6vw, 50px); font-weight: 880; letter-spacing: -0.025em; line-height: 1.02; }
  .pokr { font-weight: 650; margin-bottom: 8px; }
  .opis { max-width: 56ch; margin: 12px 0 20px; color: rgb(255 255 255 / 0.86); }
  .tl-rad { display: flex; gap: 10px; flex-wrap: wrap; }
  .sklo { background: rgb(255 255 255 / 0.18); color: #fff; } .sklo:hover { background: rgb(255 255 255 / 0.28); }
  .priebeh { position: absolute; inset: auto 0 0; height: 5px; background: rgb(255 255 255 / 0.25); }
  .priebeh i { display: block; height: 100%; background: var(--akcent-nad); }
  .dalsie { display: grid; gap: 14px; grid-auto-rows: 1fr; }
  .mala { position: relative; min-height: 150px; border-radius: var(--r-velky); overflow: hidden; color: #fff; display: flex; align-items: flex-end; }
  .popis { position: relative; width: 100%; padding: 54px 18px 18px; background: linear-gradient(transparent, rgb(6 12 28 / 0.82)); }
  .popis b { display: block; font: 780 19px/1.2 var(--pismo-titul); } .popis small { display: block; font-size: 13.5px; color: rgb(255 255 255 / 0.84); }
  .hr { position: absolute; right: 14px; top: 14px; display: grid; place-items: center; width: 40px; height: 40px; border-radius: 50%; background: #fff; color: #11162a; opacity: 0; transform: scale(0.85); transition: 0.18s var(--plynule); }
  button:hover > .hr, button:hover .obal .hr, button:focus-visible .hr { opacity: 1; transform: none; }
  .nadpis { display: flex; align-items: center; justify-content: space-between; margin-bottom: 12px; }
  .tv { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 10px; }
  .tv button { display: flex; align-items: center; gap: 13px; padding: 12px; border-radius: 14px; background: var(--plocha); transition: background-color 0.15s; }
  .tv button:hover { background: var(--plocha-2); }
  .logo { flex: none; display: grid; place-items: center; width: 50px; height: 50px; border-radius: 12px; color: #fff; font: 850 17px var(--pismo-titul); }
  .co { flex: 1; } .co b, .co small { display: block; } .co small, .album small { font-size: 13px; color: var(--text-3); }
  .cas { display: block; height: 4px; margin-top: 8px; border-radius: 2px; background: color-mix(in oklab, var(--plocha-2), var(--text) 12%); overflow: hidden; }
  .cas i { display: block; height: 100%; background: var(--akcent-nad); }
  .album { width: 168px; } .album b, .album small { display: block; }
  .obal { position: relative; display: block; aspect-ratio: 1; border-radius: var(--r-stred); overflow: hidden; margin-bottom: 9px; }
  .obal .hr { top: auto; bottom: 12px; right: 12px; }
  @media (max-width: 1080px) { .tv { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  @media (max-width: 560px) { .tv { grid-template-columns: minmax(0, 1fr); } }
  @media (max-width: 900px) {
    .hrdina { grid-template-columns: minmax(0, 1fr); } .dalsie { grid-template-columns: repeat(auto-fit, minmax(210px, 1fr)); }
    .kresba { position: absolute; inset: 0; transform: scale(1.4); transform-origin: 0 52%; }
  .hlavny .text { padding: 100px 20px 24px; }
  }
</style>
