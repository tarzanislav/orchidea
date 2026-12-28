<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import Kresba from '../komponenty/Kresba.svelte'
  import Obraz from '../komponenty/Obraz.svelte'
  import Plagat from '../komponenty/Plagat.svelte'
  import Usporiadat from '../komponenty/Usporiadat.svelte'
  import { S } from '../lib/slovnik'
  import { app, chod, hrajDiel, hrajTitul, platneZoznamy, titulyTematickeho, type Stranka } from '../lib/stav.svelte'
  import { diely, poctom, tituly, vZdroji, type Titul } from '../lib/udaje'
  const moje = tituly.filter((t) => vZdroji(t, 'Kinovna'))
  const rozpozerane = moje.filter((t) => t.priebeh)
  /** Seriály, pri ktorých je dopozeraný diel a čaká ďalší. */
  const dalsie = moje.filter((t) => t.druh === 'serial' && !t.priebeh).slice(0, 5).map((t, i) => ({ t, seria: 1, diel: 1 + i }))
  const tematicke = $derived(platneZoznamy())
  const RADY = $derived<Record<string, [Stranka, Titul[]]>>({
    filmy: ['filmy', moje.filter((t) => t.nove && t.druh === 'film')], serialy: ['serialy', moje.filter((t) => t.nove && t.druh === 'serial')], chcem: ['chcem', tituly.filter((t) => app.chcem.includes(t.id))],
  })
</script>

<div class="stranka">
  <div class="hlava"><h1>Kinovna</h1><span class="volno"></span><Usporiadat riadky={app.riadkyKinovne} zmen={(r) => (app.riadkyKinovne = r)} /></div>
  {#each app.riadkyKinovne.filter((r) => r.vidno) as r (r.id)}
    {#if r.id === 'pokracovat'}
      <section><h2>{r.nazov}</h2><div class="siroke">
        {#each rozpozerane as t (t.id)}
          <button onclick={() => hrajTitul(t)}><Obraz scena={t.scena} paleta={t.paleta} /><span class="hr"><Ikona meno="hrat" v={20} /></span><span class="popis"><b class="jeden">{t.nazov}</b><small class="jeden">{t.diel ? `${t.diel}, ` : ''}zostáva {t.zostava}</small></span><span class="priebeh"><i style:width={`${t.priebeh! * 100}%`}></i></span></button>
        {/each}
      </div></section>
    {:else if r.id === 'dalsie'}
      <section><h2>{r.nazov}</h2><div class="rad">{#each dalsie as { t, seria, diel } (t.id)}<button class="diel" onclick={() => hrajDiel(t, seria, diel)}><span class="ob"><Obraz scena={t.scena} paleta={t.paleta} semienko={diel + 5} /><span class="hr"><Ikona meno="hrat" v={20} /></span></span><b class="jeden">{t.nazov}</b><small class="jeden">{seria}. séria, {diel + 1}. diel: {diely[diel]![0]}</small></button>{/each}</div></section>
    {:else if r.id === 'tematicke'}{#if tematicke.length}
      <section><h2>{r.nazov}</h2><div class="tem">{#each tematicke as z (z.id)}{@const t = titulyTematickeho(z)}<button onclick={() => chod('tematicky', { tematicky: z.id })}>{#if app.ano.kresby && z.kresba}<Kresba meno={z.kresba} v={64} />{:else}<span class="kr"><Ikona meno={z.ikona ?? 'iskra'} v={26} /></span>{/if}<span><b>{z.nazov}</b><small>{poctom(t.length)}</small></span></button>{/each}</div></section>{/if}
    {:else if RADY[r.id]?.[1].length}
      <section><div class="nadpis"><h2>{r.nazov}</h2><button class="tl tiche" onclick={() => chod(RADY[r.id]![0])} aria-label={`Zobraziť všetko: ${r.nazov}`}>{S.vsetko}</button></div><div class="rad">{#each RADY[r.id]![1] as t (t.id)}<Plagat {t} sirka={168} />{/each}</div></section>
    {/if}
  {/each}
</div>

<style>
  .hlava { margin-bottom: 8px; }
  .diel { width: 250px; } .ob { position: relative; display: block; aspect-ratio: 16 / 9; margin-bottom: 9px; border-radius: var(--r-stred); } .diel b { font: 680 15px/1.35 var(--pismo); } .diel small { color: var(--text-3); }
  section + section { margin-top: 32px; } h2 { margin-bottom: 12px; }
  .nadpis { display: flex; align-items: center; justify-content: space-between; margin-bottom: 12px; } .nadpis h2 { margin: 0; }
  .tem { display: grid; grid-template-columns: repeat(auto-fill, minmax(230px, 1fr)); gap: 12px; } .tem button { display: flex; align-items: center; gap: 14px; min-height: 84px; padding: 10px 16px; border-radius: 16px; background: var(--plocha); } .tem button:hover { background: var(--plocha-2); } .tem b { font-size: 16px; } .tem small { color: var(--text-2); } .kr { display: grid; place-items: center; width: 64px; height: 64px; border-radius: 14px; background: var(--akcent-jemny); color: var(--akcent-text); }
  .siroke { display: grid; grid-template-columns: repeat(auto-fit, minmax(230px, 1fr)); gap: 14px; }
  .siroke button { position: relative; aspect-ratio: 16 / 9; max-height: 230px; width: 100%; border-radius: var(--r-velky); overflow: hidden; color: #fff; }
  .popis { position: absolute; inset: auto 0 0; padding: 48px 18px 17px; background: linear-gradient(transparent, rgb(6 12 28 / 0.84)); }
  b, small { display: block; } b { font: 780 19px/1.2 var(--pismo-titul); } small { font-size: 13.5px; color: rgb(255 255 255 / 0.86); }
  .hr { position: absolute; right: 14px; top: 14px; display: grid; place-items: center; width: 40px; height: 40px; border-radius: 50%; background: #fff; color: #11162a; opacity: 0; transition: opacity 0.15s; } button:hover .hr, button:focus-visible .hr { opacity: 1; }
  .priebeh { position: absolute; inset: auto 0 0; height: 5px; background: rgb(255 255 255 / 0.25); } .priebeh i { display: block; height: 100%; background: var(--akcent-nad); }
</style>
