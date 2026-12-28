<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import Obraz from '../komponenty/Obraz.svelte'
  import Plagat from '../komponenty/Plagat.svelte'
  import { S } from '../lib/slovnik'
  import { chod, hrajTitul, type Stranka } from '../lib/stav.svelte'
  import { tituly, vZdroji } from '../lib/udaje'
  const moje = tituly.filter((t) => vZdroji(t, 'Kinovna'))
  const rozpozerane = moje.filter((t) => t.priebeh)
  const rady: [string, Stranka, typeof moje][] = [
    ['Novo pridané', 'filmy', moje.filter((t) => t.nove)],
    ['Rozprávky', 'rozpravky', moje.filter((t) => t.zoznam === 'rozpravky')],
    ['Zlatý fond', 'fond', moje.filter((t) => t.zoznam === 'fond')],
  ]
</script>

<div class="stranka">
  <div class="hlava"><h1>Kinovna</h1></div>
  <section>
    <h2>Pokračovať</h2>
    <div class="siroke">
      {#each rozpozerane as t (t.id)}
        <button onclick={() => hrajTitul(t)}><Obraz scena={t.scena} paleta={t.paleta} /><span class="hr"><Ikona meno="hrat" v={20} /></span><span class="popis"><b class="jeden">{t.nazov}</b><small class="jeden">{t.diel ? `${t.diel}, ` : ''}zostáva {t.zostava}</small></span><span class="priebeh"><i style:width={`${t.priebeh! * 100}%`}></i></span></button>
      {/each}
    </div>
  </section>
  {#each rady as [n, kam, z] (n)}
    <section><div class="nadpis"><h2>{n}</h2><button class="tl tiche" onclick={() => chod(kam)} aria-label={`Zobraziť všetko: ${n}`}>{S.vsetko}</button></div><div class="rad">{#each z as t (t.id)}<Plagat {t} sirka={168} />{/each}</div></section>
  {/each}
</div>

<style>
  section + section { margin-top: 32px; } h2 { margin-bottom: 12px; }
  .nadpis { display: flex; align-items: center; justify-content: space-between; margin-bottom: 12px; } .nadpis h2 { margin: 0; }
  .siroke { display: grid; grid-template-columns: repeat(auto-fit, minmax(230px, 1fr)); gap: 14px; }
  .siroke button { position: relative; aspect-ratio: 16 / 9; max-height: 230px; width: 100%; border-radius: var(--r-velky); overflow: hidden; color: #fff; }
  .popis { position: absolute; inset: auto 0 0; padding: 48px 18px 17px; background: linear-gradient(transparent, rgb(6 12 28 / 0.84)); }
  b, small { display: block; } b { font: 780 19px/1.2 var(--pismo-titul); } small { font-size: 13.5px; color: rgb(255 255 255 / 0.86); }
  .hr { position: absolute; right: 14px; top: 14px; display: grid; place-items: center; width: 40px; height: 40px; border-radius: 50%; background: #fff; color: #11162a; opacity: 0; transition: opacity 0.15s; } button:hover .hr, button:focus-visible .hr { opacity: 1; }
  .priebeh { position: absolute; inset: auto 0 0; height: 5px; background: rgb(255 255 255 / 0.25); } .priebeh i { display: block; height: 100%; background: var(--akcent-nad); }
</style>
