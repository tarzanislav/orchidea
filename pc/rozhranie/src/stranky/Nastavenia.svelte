<script lang="ts">
  import Ikona, { type MenoIkony } from '../komponenty/Ikona.svelte'
  import { app, oznam } from '../lib/stav.svelte'
  import Kontrola from '../komponenty/pocitac/Kontrola.svelte'
  import { kontrolaZnova, otvorNalezNavrhu } from '../navrh/pocitac.svelte'
  import Casti from '../komponenty/nastavenia/Casti.svelte'
  import Vzhlad from '../komponenty/nastavenia/Vzhlad.svelte'
  import CoZobrazit from './CoZobrazit.svelte'
  import { albumy, skladby, stanice, tituly, vZdroji } from '../lib/udaje'
  const kolko = (d: 'film' | 'serial', z: 'IPTV' | 'Kinovna') => tituly.filter((t) => t.druh === d && vZdroji(t, z)).length
  const casti: [string, string, MenoIkony][] = [['vzhlad', 'Vzhľad', 'paleta'], ['zobrazit', 'Čo zobraziť', 'oko'], ['prehravanie', 'Prehrávanie', 'hrat'], ['hudba', 'Hudba', 'hudba'], ['stahovanie', 'Sťahovanie', 'stiahnut'], ['ucty', 'Účty', 'osoba'], ['program', 'TV program', 'program'], ['pocitac', 'Kontrola počítača', 'pozor']]
  let jazyky = $state(['Čeština', 'Slovenčina', 'Angličtina', 'Pôvodný zvuk'])
  let titulky = $state('auto')
  let velkost = $state(100)
  let naraz = $state(2)
  let linka = $state(75)
  let skor = $state(5)
  let dlhsie = $state(10)
  let menovanie = $state('bodky')
  let priecinky = $state(['Hudba'])
  let p = $state({ presne: false, nadviazat: true, gpu: true, obal: true, kapitoly: true, archiv: true })
  function posun(i: number, o: number) { const j = i + o; if (j < 0 || j >= jazyky.length) return; [jazyky[i], jazyky[j]] = [jazyky[j]!, jazyky[i]!] }
</script>

{#snippet prepinac(kluc: keyof typeof p, nazov: string, opis: string)}
  <label class="riadok"><span><b>{nazov}</b><small>{opis}</small></span><input type="checkbox" role="switch" id={`p-${kluc}`} bind:checked={p[kluc]} /></label>
{/snippet}
{#snippet krok(id: string, nazov: string, opis: string, h: number, jednotka: string, zmen: (o: number) => void)}
  <div class="riadok"><span><b id={id}>{nazov}</b><small>{opis}</small></span><div class="krok" role="group" aria-labelledby={id}><button onclick={() => zmen(-1)} aria-label="Menej">−</button><output class="cisla">{h}{jednotka}</output><button onclick={() => zmen(1)} aria-label="Viac">+</button></div></div>
{/snippet}

<Casti casti={casti.map(([id, text, ikona]) => ({ id, text, ikona }))}>
  <section id="vzhlad"><h2>Vzhľad</h2><Vzhlad rezim={app.rezim} tema={app.tema} zmenRezim={(r) => (app.rezim = r)} zmenTemu={(t) => (app.tema = t)} /></section>
  <section id="zobrazit"><h2>Čo zobraziť</h2><CoZobrazit /></section>
  <section id="prehravanie"><h2>Prehrávanie</h2>
    <div class="riadok hore"><span><b>Jazyk zvuku</b><small>Prvý, ktorý film má, sa pustí sám. Poradie zmeníš šípkami.</small></span><ol>{#each jazyky as j, i (j)}<li><span class="cisla">{i + 1}</span>{j}<button class="vyssie" onclick={() => posun(i, -1)} disabled={!i} aria-label={`${j} vyššie`}><Ikona meno="dole" v={16} /></button><button onclick={() => posun(i, 1)} disabled={i === jazyky.length - 1} aria-label={`${j} nižšie`}><Ikona meno="dole" v={16} /></button></li>{/each}</ol></div>
    <div class="riadok"><span><b>Titulky</b><small>Pri cudzom zvuku české, inak slovenské</small></span><div class="segment">{#each [['auto', 'Keď treba'], ['vzdy', 'Vždy'], ['nikdy', 'Nikdy']] as [h, t] (h)}<button aria-pressed={titulky === h} onclick={() => (titulky = h!)}>{t}</button>{/each}</div></div>
    <div class="riadok"><span><b>Veľkosť titulkov</b><small class="vzorka" style:font-size={`${(velkost / 100) * 16}px`}>Takto budú vyzerať.</small></span><div class="pos"><input id="velkost-titulkov" type="range" class="vzdy" min="70" max="160" step="5" bind:value={velkost} style:--p={`${((velkost - 70) / 90) * 100}%`} aria-label="Veľkosť titulkov" /><output class="cisla">{velkost} %</output></div></div>
    {@render prepinac('nadviazat', 'Ďalší diel pustiť sám', 'Po titulkoch na konci, s možnosťou zrušiť')}
    {@render prepinac('gpu', 'Video cez grafickú kartu', 'Tichší počítač a dlhšia výdrž batérie')}
    <label class="riadok" id="hdr"><span><b>Film v HDR posielať na HDR obrazovku</b><small>Skúšobné. HDR musí byť zapnuté aj vo Windows. Platí od ďalšieho filmu.</small></span><input type="checkbox" role="switch" id="p-hdr" bind:checked={app.hdrVonku} /></label>
  </section>
  <section id="hudba"><h2>Hudba</h2>
    {#each priecinky as x (x)}<div class="riadok"><span><b>{x}</b><small>{x === priecinky[0] ? `${albumy.length} albumov, ${skladby.length} skladieb` : 'Číta sa …'}</small></span><button class="tl tiche" onclick={() => (priecinky = priecinky.filter((y) => y !== x))}>Odobrať</button></div>{/each}
    <div class="riadok"><span><b>Priečinky s hudbou</b><small>Súbory ostávajú na mieste. Čo do priečinka pribudne, ukáže sa samo.</small></span><button class="tl" onclick={() => { if (!priecinky.includes('Zálohy › CD')) priecinky = [...priecinky, 'Zálohy › CD'] }}><Ikona meno="plus" v={18} />Pridať priečinok</button></div>
    <label class="riadok"><span><b>Vyrovnať hlasitosť</b><small>Skladby aj rádiá znejú rovnako nahlas</small></span><input type="checkbox" role="switch" id="n-hlasitost" bind:checked={app.ano.hlasitostVyrovnat} /></label>
    <label class="riadok"><span><b>Ladenie 432 Hz</b><small>Všetko znie o kúsok nižšie, tempo ostane rovnaké</small></span><input type="checkbox" role="switch" id="n-ladenie" bind:checked={app.ano.ladenie} /></label>
    {@render prepinac('presne', 'Presný výstup', 'Zvuk ide do karty bez úprav; iné programy vtedy mlčia')}
  </section>
  <section id="stahovanie"><h2>Sťahovanie</h2>
    <div class="riadok"><span><b>Priečinok</b><small>Videá › ORCHIDEA</small></span><button class="tl" onclick={() => oznam('Tu sa otvorí výber priečinka')}><Ikona meno="priecinok" v={18} />Zmeniť</button></div>
    {@render krok('naraz', 'Súčasne sťahovať', 'Koľko súborov naraz z jedného účtu', naraz, '', (o) => (naraz = Math.min(4, Math.max(1, naraz + o))))}
    <div class="riadok"><span><b>Rýchlosť linky</b><small>Zvyšok ostane pre domácnosť</small></span><div class="pos"><input id="linka" type="range" class="vzdy" min="25" max="100" step="5" bind:value={linka} style:--p={`${((linka - 25) / 75) * 100}%`} aria-label="Rýchlosť linky" /><output class="cisla">{linka} %</output></div></div>
    <div class="riadok"><span><b>Názvy súborov</b><small>{menovanie === 'bodky' ? 'Posledny.majak.2026.2160p.SK.CZ.mkv' : 'Posledný maják (2026).mkv'}</small></span><div class="segment"><button aria-pressed={menovanie === 'bodky'} onclick={() => (menovanie = 'bodky')}>S bodkami</button><button aria-pressed={menovanie === 'medzery'} onclick={() => (menovanie = 'medzery')}>S medzerami</button></div></div>
    {@render prepinac('kapitoly', 'Doplniť kapitoly', 'Keď ich video nemá, po desiatich minútach')}
  </section>
  <section id="ucty"><h2>Účty</h2>
    {#each [['Kinovna', `Prihlásené · ${kolko('film', 'Kinovna')} filmov · ${kolko('serial', 'Kinovna')} seriálov`, true], ['IPTV', `Prihlásené · ${stanice.length} staníc, z toho ${stanice.filter((s) => s.archiv).length} s archívom · ${kolko('film', 'IPTV')} filmov · ${kolko('serial', 'IPTV')} seriálov · jedno spojenie naraz`, true], ['Histra', 'Zapíše, čo si videl, a prinesie tvoje zoznamy. Nepovinné.', false]] as [n, o, ok] (n)}
      <div class="riadok"><span><b><i class="svetlo" class:ok></i>{n}</b><small>{o}</small></span><button class="tl" onclick={() => oznam(ok ? `Tu sa otvorí účet ${n}` : `Tu sa pripojí ${n}`)}>{ok ? 'Spravovať' : 'Pripojiť'}</button></div>
    {/each}
  </section>
  <section id="program"><h2>TV program</h2>
    {@render krok('skor', 'Začať skôr', 'Pri sťahovaní relácie z archívu', skor, ' min', (o) => (skor = Math.min(30, Math.max(0, skor + o))))}
    {@render krok('dlhsie', 'Skončiť neskôr', 'Aby koniec nechýbal, keď relácia mešká', dlhsie, ' min', (o) => (dlhsie = Math.min(60, Math.max(0, dlhsie + o * 5))))}
    {@render prepinac('archiv', 'Upozorniť pred koncom archívu', 'Deň predtým, ako označená relácia zmizne')}
  </section>
  <section id="pocitac"><h2>Kontrola počítača</h2><Kontrola nalezy={app.kontrola.nalezy} bezi={app.kontrola.bezi} znova={kontrolaZnova} otvor={otvorNalezNavrhu} /></section>
</Casti>
