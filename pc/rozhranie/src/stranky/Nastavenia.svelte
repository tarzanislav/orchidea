<script lang="ts">
  import Ikona, { type MenoIkony } from '../komponenty/Ikona.svelte'
  import { app, oznam, type Rezim } from '../lib/stav.svelte'
  import Kontrola from '../komponenty/pocitac/Kontrola.svelte'
  import { kontrolaZnova, otvorNalezNavrhu } from '../navrh/pocitac.svelte'
  import CoZobrazit from './CoZobrazit.svelte'
  import { albumy, skladby, stanice, tituly, vZdroji } from '../lib/udaje'
  const kolko = (d: 'film' | 'serial', z: 'IPTV' | 'Kinovna') => tituly.filter((t) => t.druh === d && vZdroji(t, z)).length
  const vzhlady = [['phalaenopsis', 'Phalaenopsis', 'Nočná modrá a purpur'], ['vanda', 'Vanda', 'Orchideová fialová'], ['dendrobium', 'Dendrobium', 'Morská modrá'], ['cymbidium', 'Cymbidium', 'Zelená ako list'], ['oncidium', 'Oncidium', 'Teplá zlatá'], ['grafit', 'Grafit', 'Neutrálna, pre prácu s farbou']]
  const rezimy: [Rezim, string][] = [['auto', 'Podľa Windows'], ['den', 'Deň'], ['noc', 'Noc']]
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
  let aktivna = $state('vzhlad')
  function posun(i: number, o: number) { const j = i + o; if (j < 0 || j >= jazyky.length) return; [jazyky[i], jazyky[j]] = [jazyky[j]!, jazyky[i]!] }
  function skoc(id: string) { aktivna = id; document.getElementById(id)?.scrollIntoView({ behavior: 'smooth', block: 'start' }) }
</script>

{#snippet prepinac(kluc: keyof typeof p, nazov: string, opis: string)}
  <label class="riadok"><span><b>{nazov}</b><small>{opis}</small></span><input type="checkbox" role="switch" id={`p-${kluc}`} bind:checked={p[kluc]} /></label>
{/snippet}
{#snippet krok(id: string, nazov: string, opis: string, h: number, jednotka: string, zmen: (o: number) => void)}
  <div class="riadok"><span><b id={id}>{nazov}</b><small>{opis}</small></span><div class="krok" role="group" aria-labelledby={id}><button onclick={() => zmen(-1)} aria-label="Menej">−</button><output class="cisla">{h}{jednotka}</output><button onclick={() => zmen(1)} aria-label="Viac">+</button></div></div>
{/snippet}

<div class="stranka">
  <h1>Nastavenia</h1>
  <div class="dva">
    <nav aria-label="Časti nastavení">{#each casti as [id, t, i] (id)}<button data-cast={id} aria-current={aktivna === id ? 'true' : undefined} onclick={() => skoc(id)}><Ikona meno={i} />{t}</button>{/each}</nav>
    <div class="casti">
      <section id="vzhlad"><h2>Vzhľad</h2>
        <div class="riadok"><span><b>Deň a noc</b><small>Každý vzhľad má oba režimy</small></span><div class="segment">{#each rezimy as [r, t] (r)}<button aria-pressed={app.rezim === r} onclick={() => (app.rezim = r)}>{t}</button>{/each}</div></div>
        <div class="vzhlady">{#each vzhlady as [id, n, o] (id)}
          <button class="vzhlad" aria-pressed={app.tema === id} onclick={() => (app.tema = id!)}>
            <span class="ukazka" data-tema={id} data-rezim={app.rezim === 'den' ? 'den' : 'noc'}><i class="bok"><u></u><u class="akt"></u><u></u></i><i class="pl"><u class="vel"></u><u class="tlac"></u></i></span>
            <span class="meno">{n}{#if app.tema === id}<Ikona meno="fajka" v={17} />{/if}</span><small>{o}</small>
          </button>{/each}</div>
      </section>
      <section id="zobrazit"><h2>Čo zobraziť</h2><CoZobrazit /></section>
      <section id="prehravanie"><h2>Prehrávanie</h2>
        <div class="riadok hore"><span><b>Jazyk zvuku</b><small>Prvý, ktorý film má, sa pustí sám. Poradie zmeníš šípkami.</small></span><ol>{#each jazyky as j, i (j)}<li><span class="cisla">{i + 1}</span>{j}<button onclick={() => posun(i, -1)} disabled={!i} aria-label={`${j} vyššie`}><Ikona meno="dole" v={16} /></button><button class="nad" onclick={() => posun(i, 1)} disabled={i === jazyky.length - 1} aria-label={`${j} nižšie`}><Ikona meno="dole" v={16} /></button></li>{/each}</ol></div>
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
    </div>
  </div>
</div>

<style>
  .dva { display: grid; grid-template-columns: 200px minmax(0, 820px); gap: 44px; margin-top: 24px; align-items: start; }
  nav { position: sticky; top: 24px; display: grid; gap: 2px; } nav button { display: flex; align-items: center; gap: 12px; height: 40px; padding: 0 12px; border-radius: 10px; font-weight: 600; color: var(--text-2); } nav button:hover { background: var(--plocha); } nav [aria-current] { background: var(--plocha); color: var(--text); }
  section { scroll-margin-top: 20px; } section + section { margin-top: 42px; } h2 { font-size: 22px; font-weight: 800; margin-bottom: 8px; }
  .riadok { display: flex; align-items: center; justify-content: space-between; gap: 14px 28px; min-height: 68px; padding: 12px 0; border-bottom: 1px solid var(--ciara); } .riadok > span { flex: 1; } .hore { align-items: flex-start; }
  b { display: block; font-weight: 650; } small { display: block; margin-top: 2px; font-size: 13.500px; color: var(--text-3); } .vzorka { color: var(--text); line-height: 1.3; }
  .segment { display: flex; padding: 3px; border-radius: 12px; background: var(--plocha-2); } .segment button { height: 34px; padding: 0 15px; border-radius: 9px; font-weight: 600; font-size: 14px; color: var(--text-2); white-space: nowrap; } .segment [aria-pressed='true'] { background: var(--plocha); color: var(--text); box-shadow: 0 1px 4px rgb(0 0 0 / 0.18); }
  :global([data-rezim='noc']) .segment [aria-pressed='true'] { background: color-mix(in oklab, var(--plocha-2), var(--text) 16%); }
  .vzhlady { display: grid; grid-template-columns: repeat(auto-fill, minmax(184px, 1fr)); gap: 16px; padding: 18px 0 6px; }
  .ukazka { display: flex; height: 104px; border-radius: 13px; overflow: hidden; background: var(--pozadie); margin-bottom: 9px; outline: 2px solid transparent; outline-offset: 3px; box-shadow: inset 0 0 0 1px var(--ciara); } .vzhlad:hover .ukazka { outline-color: var(--ciara-2); } .vzhlad[aria-pressed='true'] .ukazka { outline-color: var(--akcent-nad); }
  .ukazka i, .ukazka u { display: block; } .bok { width: 34%; padding: 14px 10px; background: var(--panel); } .bok u { height: 9px; margin-bottom: 8px; border-radius: 5px; background: var(--plocha-2); } .bok .akt { background: var(--akcent); } .pl { flex: 1; padding: 14px 12px; } .vel { height: 42px; border-radius: 8px; background: var(--plocha); } .tlac { width: 46%; height: 14px; margin-top: 10px; border-radius: 7px; background: var(--akcent); }
  .meno { display: flex; align-items: center; justify-content: space-between; font-weight: 650; }
  ol { margin: 0; padding: 0; list-style: none; width: 270px; } li { display: flex; align-items: center; gap: 10px; height: 42px; padding: 0 6px 0 12px; border-radius: 10px; background: var(--plocha); font-weight: 600; } li + li { margin-top: 5px; } li span { width: 14px; color: var(--text-3); } li button { display: grid; place-items: center; width: 30px; height: 30px; border-radius: 8px; color: var(--text-2); transform: rotate(180deg); } li button:first-of-type { margin-left: auto; } li .nad { transform: none; } li button:hover { background: var(--plocha-2); } li button:disabled { opacity: 0.25; }
  .pos { display: flex; align-items: center; gap: 14px; width: 270px; } output { min-width: 52px; text-align: right; font-weight: 650; }
  .krok { display: flex; align-items: center; border-radius: 11px; background: var(--plocha-2); } .krok button { width: 40px; height: 38px; font-size: 19px; font-weight: 600; text-align: center; border-radius: 11px; } .krok button:hover { background: color-mix(in oklab, var(--plocha-2), var(--text) 10%); } .krok output { text-align: center; min-width: 58px; }
  input[role='switch'] { appearance: none; flex: none; width: 46px; height: 27px; margin: 0; border-radius: 14px; background: var(--ciara-2); cursor: pointer; transition: background-color 0.18s; } input[role='switch']::before { content: ''; display: block; width: 21px; height: 21px; margin: 3px; border-radius: 50%; background: #fff; transition: transform 0.18s var(--plynule); } input[role='switch']:checked { background: var(--akcent); } input[role='switch']:checked::before { transform: translateX(19px); } label.riadok { cursor: pointer; }
  .svetlo { display: inline-block; width: 9px; height: 9px; margin-right: 9px; border-radius: 50%; background: var(--ciara-2); } .svetlo.ok { background: var(--dobre); }
  @media (max-width: 1100px) { .dva { grid-template-columns: minmax(0, 1fr); gap: 20px; } nav { position: static; display: flex; overflow-x: auto; } nav button { flex: none; } }
  @media (max-width: 640px) { .riadok { flex-wrap: wrap; } .riadok:has(.segment, ol, .pos) > span { flex-basis: 100%; } label.riadok { flex-wrap: nowrap; } }
</style>
