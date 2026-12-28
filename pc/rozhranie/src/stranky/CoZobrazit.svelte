<script lang="ts">
  import Ikona, { type MenoIkony } from '../komponenty/Ikona.svelte'
  import { app, chod, titulyTematickeho, type Volba } from '../lib/stav.svelte'
  import { obdobieText, plati } from '../lib/tematicke'
  import { prepniZoznam, upravZoznam, zapnuty, zrusZoznam } from '../lib/ponuka.svelte'
  import { poctom } from '../lib/udaje'
  /** Jedno miesto na vypínanie. Riadky Domova a Kinovne sú tie isté ako v tlačidle Usporiadať. */
  interface Skupina { id: string; nazov: string; ikona: MenoIkony; volby: [Volba, string, string][] }
  const SKUPINY: Skupina[] = [
    { id: 'moduly', nazov: 'Časti programu', ikona: 'mriezka', volby: [['tv', 'Televízia', 'Stanice, TV program, filmy z IPTV'], ['kinovna', 'Kinovna', 'Filmy a seriály z vlastného servera'], ['lyra', 'LÝRA', 'Hudba a rádiá'], ['tvorba', 'Tvorba', 'Úprava fotografií, zvuku a videa']] },
    { id: 'program', nazov: 'TV program', ikona: 'program', volby: [['temy', 'Zobrazenie Témy', 'Filmy, krimi, dokumenty pohromade'], ['zoznam', 'Zobrazenie Zoznam', 'Všetko natesno podľa času'], ['farby', 'Farby podľa druhu', 'Film, šport či správy na prvý pohľad'], ['hodnotenie', 'Hodnotenie', 'Známka pri filmoch a seriáloch'], ['reklamy', 'Odhad reklám', 'Koľko minút asi zaberú'], ['skoncene', 'Skončené relácie', 'Čo už dnes odvysielali'], ['videne', 'Pozreté tichšie', 'Čo si videl, nebude vyčnievať'], ['pripomenutia', 'Pripomenutia', 'Upozornenie päť minút vopred']] },
    { id: 'hudba', nazov: 'LÝRA', ikona: 'hudba', volby: [['interpreti', 'Interpreti', 'Hudba podľa toho, kto hrá'], ['skladby', 'Skladby', 'Jedna veľká tabuľka'], ['radia', 'Rádiá', 'Zoznam staníc sa obnoví raz za týždeň'], ['vizualizer', 'Vizualizér', 'Pohyb v rytme v prehrávači']] },
    { id: 'vzhlad', nazov: 'Vzhľad', ikona: 'paleta', volby: [['kresby', 'Kresby', 'V prázdnych zoznamoch a pri poruchách'], ['uvitanie', 'Uvítací obraz', 'Pri spustení programu'], ['pohyb', 'Pohyb a prechody', 'Plynulé otváranie a presúvanie'], ['plagaty', 'Plagáty', 'Bez nich sa ukážu len názvy'], ['svetlo', 'Svetlo obrazu', 'Okno sa jemne sfarbí podľa filmu']] },
    { id: 'sluzby', nazov: 'Histra', ikona: 'von', volby: [['histra', 'Zápis do Histry', 'Čo si videl a zoznam Na zhliadnutie']] },
  ]
  const maTituly = $derived(app.tematicke.filter((z) => titulyTematickeho(z).length)), bezTitulov = $derived(app.tematicke.filter((z) => !titulyTematickeho(z).length))
  const zapnute = (s: Skupina) => s.volby.filter(([k]) => app.ano[k]).length
  const posledny = (k: Volba) => ['tv', 'kinovna', 'lyra'].includes(k) && app.ano[k] && ['tv', 'kinovna', 'lyra'].filter((x) => app.ano[x as Volba]).length === 1
</script>

{#snippet prepinac(id: string, nazov: string, opis: string, h: boolean, zmen: () => void, zamok = false)}
  <label class:vyp={!h}><span><b>{nazov}</b>{#if opis}<small>{opis}</small>{/if}</span><input type="checkbox" role="switch" id={`ano-${id}`} checked={h} disabled={zamok} onchange={zmen} title={zamok ? 'Aspoň jedna časť musí ostať zapnutá' : undefined} /></label>
{/snippet}

<p class="uvod">Čo vypneš, zmizne a prestane aj pracovať na pozadí. Nič sa pritom nezmaže, po zapnutí je všetko späť.</p>
<div class="karty">
  {#each SKUPINY as s (s.id)}
    <section class={s.id}><h3><Ikona meno={s.ikona} v={19} />{s.nazov}<span class="cisla">{zapnute(s)} z {s.volby.length}</span></h3>
      <div class="volby">{#each s.volby as [k, n, o] (k)}{@render prepinac(k, n, o, app.ano[k], () => (app.ano[k] = !app.ano[k]), posledny(k))}{/each}</div>
      {#if s.id === 'sluzby'}<p class="male tlmene">Histra ešte nie je pripojená. Pripojíš ju v časti Účty.</p>{/if}
    </section>
  {/each}
  {#if app.ano.kinovna}<section class="domov"><h3><Ikona meno="iskra" v={19} />Tematické zoznamy<span class="cisla">{app.ano.tematicke ? app.tematicke.filter(zapnuty).length : 0} z {app.tematicke.length}</span></h3>
    <div class="volby">{@render prepinac('tematicke', 'V Kinovni aj na Domove', 'Sezónne sa objavia a zmiznú podľa dátumu', app.ano.tematicke, () => (app.ano.tematicke = !app.ano.tematicke))}
      {#if app.ano.tematicke}{#each maTituly as z (z.id)}{@render prepinac(`t-${z.id}`, z.nazov, `${poctom(titulyTematickeho(z).length)}, ${plati(z.kedy) ? obdobieText(z.kedy) : `ukáže sa ${obdobieText(z.kedy)}`}`, zapnuty(z), () => prepniZoznam(z, false))}{#if z.z}<p class="moje"><button class="odkaz" onclick={() => upravZoznam(z)}>Upraviť</button><button class="odkaz" onclick={() => zrusZoznam(z)}>Zrušiť zoznam</button><span class="tlmene male">{z.pre === 'vsetci' ? 'tvoj, pre všetkých' : 'tvoj, len pre teba'}</span></p>{/if}{/each}{/if}</div>
    {#if app.ano.tematicke && bezTitulov.length}<details><summary>Zatiaľ bez titulov ({bezTitulov.length})</summary><div class="volby">{#each bezTitulov as z (z.id)}{@render prepinac(`t-${z.id}`, z.nazov, obdobieText(z.kedy), zapnuty(z), () => prepniZoznam(z, false))}{/each}</div></details>{/if}</section>{/if}
  <section class="domov"><h3><Ikona meno="domov" v={19} />Riadky Domova<span class="cisla">{app.riadkyDomova.filter((r) => r.vidno).length} z {app.riadkyDomova.length}</span></h3>
    <div class="volby">{#each app.riadkyDomova as r (r.id)}{@render prepinac(`d-${r.id}`, r.nazov, '', r.vidno, () => (r.vidno = !r.vidno))}{/each}</div><button class="odkaz" onclick={() => chod('domov')}>Poradie zmeníš na Domove</button></section>
  {#if app.ano.kinovna}<section class="domov"><h3><Ikona meno="film" v={19} />Riadky Kinovne<span class="cisla">{app.riadkyKinovne.filter((r) => r.vidno).length} z {app.riadkyKinovne.length}</span></h3>
    <div class="volby">{#each app.riadkyKinovne as r (r.id)}{@render prepinac(`k-${r.id}`, r.nazov, '', r.vidno, () => (r.vidno = !r.vidno))}{/each}</div><button class="odkaz" onclick={() => chod('prehlad')}>Poradie zmeníš v Prehľade Kinovne</button></section>{/if}
</div>

<style>
  .uvod { max-width: 62ch; margin-bottom: 18px; color: var(--text-2); } .karty { columns: 2; column-gap: 14px; } section { break-inside: avoid; margin-bottom: 14px; padding: 16px 18px 14px; border-radius: 18px; background: var(--plocha); }
  h3 { display: flex; align-items: center; gap: 10px; margin-bottom: 8px; font: 750 17px var(--pismo-titul); } h3 span { margin-left: auto; font: 550 13px var(--pismo); color: var(--text-3); }
  label { display: flex; align-items: center; gap: 16px; min-height: 46px; padding: 5px 0; cursor: pointer; } label + label { border-top: 1px solid var(--ciara); } label > span { flex: 1; } b, small { display: block; } b { font-weight: 620; } small { font-size: 13px; color: var(--text-2); } .vyp b { color: var(--text-2); }
  .moje { display: flex; align-items: center; gap: 16px; padding-bottom: 9px; } .moje .odkaz { margin: 0; } .moje .male { margin: 0 0 0 auto; } .moje + :global(label) { border-top: 1px solid var(--ciara); }
  summary { padding: 12px 0 6px; border-top: 1px solid var(--ciara); font-weight: 650; font-size: 14px; color: var(--akcent-text); cursor: pointer; }
  .domov label { min-height: 40px; } .male { margin-top: 8px; } .odkaz { margin-top: 10px; color: var(--akcent-text); font-weight: 650; font-size: 14px; } .odkaz:hover { text-decoration: underline; }
  input { appearance: none; flex: none; width: 42px; height: 25px; margin: 0; border-radius: 13px; background: var(--ciara-2); cursor: pointer; transition: background-color 0.18s; } input::before { content: ''; display: block; width: 19px; height: 19px; margin: 3px; border-radius: 50%; background: #fff; transition: transform 0.18s var(--plynule); } input:checked { background: var(--akcent); } input:checked::before { transform: translateX(17px); } input:disabled { opacity: 0.5; cursor: default; }
  @media (max-width: 860px) { .karty { columns: 1; } }
</style>
