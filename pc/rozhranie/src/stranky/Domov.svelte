<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import Obraz from '../komponenty/Obraz.svelte'
  import Plagat from '../komponenty/Plagat.svelte'
  import { S } from '../lib/slovnik'
  import { chod, hraj, hrajAlbum, hrajTitul, otvor } from '../lib/stav.svelte'
  import { TERAZ, albumy, cas, stanice, teraz, titul, tituly } from '../lib/udaje'
  const hlavny = titul('majak')
  const dalsie = tituly.filter((t) => t.priebeh && t !== hlavny)
  const vecer = ['fatra', 'luna', 'orbis', 'arena', 'dunaj', 'retro'].map((id) => stanice.find((s) => s.id === id)!)
</script>

<div class="stranka">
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

  <section>
    <div class="nadpis"><h2>Práve v televízii</h2><button class="tl tiche" onclick={() => chod('program')} aria-label="TV program, zobraziť všetko">{S.vsetko}</button></div>
    <div class="tv">
      {#each vecer as s (s.id)}
        {@const r = teraz(s)}
        <button onclick={() => hraj({ druh: 'tv', nazov: s.nazov, pod: '', stanica: s }, true)}>
          <span class="logo" style:background={s.farba}>{s.skratka}</span>
          <span class="co"><b class="jeden">{r.nazov}</b><small class="jeden">{s.nazov} · do {cas(r.do)}</small><span class="cas"><i style:width={`${((TERAZ - r.od) / (r.do - r.od)) * 100}%`}></i></span></span>
        </button>
      {/each}
    </div>
  </section>

  <section>
    <div class="nadpis"><h2>Novinky</h2><button class="tl tiche" onclick={() => chod('prehlad')} aria-label="Kinovna, zobraziť všetko">{S.vsetko}</button></div>
    <div class="rad">{#each tituly.filter((t) => t.nove) as t (t.id)}<Plagat {t} sirka={168} />{/each}</div>
  </section>

  <section>
    <div class="nadpis"><h2>Na počúvanie</h2><button class="tl tiche" onclick={() => chod('hudba')} aria-label="Hudba, zobraziť všetko">{S.vsetko}</button></div>
    <div class="rad">
      {#each albumy as a (a.id)}
        <button class="album" onclick={() => hrajAlbum(a)}><span class="obal"><Obraz scena={a.scena} paleta={a.paleta} /><span class="hr"><Ikona meno="hrat" v={20} /></span></span><b class="jeden">{a.nazov}</b><small class="jeden">{a.autor}</small></button>
      {/each}
    </div>
  </section>
  <p class="male tlmene pozn">Klikací návrh. Filmy, stanice, programy aj hudba sú vymyslené, čas je zastavený na {cas(TERAZ)}.</p>
</div>

<style>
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
  .pozn { margin-top: 34px; }
  @media (max-width: 1080px) { .tv { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  @media (max-width: 560px) { .tv { grid-template-columns: minmax(0, 1fr); } }
  @media (max-width: 900px) {
    .hrdina { grid-template-columns: minmax(0, 1fr); } .dalsie { grid-template-columns: repeat(auto-fit, minmax(210px, 1fr)); }
    .kresba { position: absolute; inset: 0; transform: scale(1.4); transform-origin: 0 52%; }
  .hlavny .text { padding: 100px 20px 24px; }
  }
</style>
