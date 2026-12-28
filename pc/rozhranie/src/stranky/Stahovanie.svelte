<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import Kvet from '../komponenty/Kvet.svelte'
  import Obraz from '../komponenty/Obraz.svelte'
  import { tok, trvanie, velkost } from '../lib/slovnik'
  import { chod, nejde, oznam, pozeraSa, rad, rychlost } from '../lib/stav.svelte'
  import type { Uloha } from '../lib/udaje'
  let otvorena = $state<number | null>(1)
  const bezi = $derived(rad.ulohy.filter((u) => u.stav !== 'hotove'))
  const hotove = $derived(rad.ulohy.filter((u) => u.stav === 'hotove'))
  const n = (x: number) => x.toLocaleString('sk', { maximumFractionDigits: 1 })
  const min = (u: Uloha) => Math.max(1, Math.round((u.gb * (1 - u.p) * 1000) / u.rychlost / 60))
  const caka = (u: Uloha) => pozeraSa() && u.pod.startsWith('Z archívu')
  const stav = (u: Uloha) => u.stav === 'stahuje' && rad.bezi && caka(u) ? 'Čaká, kým sa pozerá, potom bude pokračovať samo' : u.stav === 'stahuje' ? (rad.bezi ? `${n(u.p * u.gb)} z ${velkost(u.gb)}, zostáva ${trvanie(min(u))}` : 'Pozastavené') : u.stav === 'pauza' ? 'Pozastavené' : `Čaká v poradí, ${velkost(u.gb)}`
</script>

<div class="stranka">
  <div class="hlava"><h1>Sťahovanie</h1><span class="tlmene cisla">{tok(rychlost())}</span><span class="volno"></span>
    <button class="tl" onclick={() => oznam('Otvára sa priečinok Videá › ORCHIDEA')}><Ikona meno="priecinok" v={18} />Otvoriť priečinok</button>
    <button class="tl" onclick={() => (rad.bezi = !rad.bezi)}><Ikona meno={rad.bezi ? 'pauza' : 'hrat'} v={18} />{rad.bezi ? 'Pozastaviť všetko' : 'Pokračovať'}</button></div>
  <ul>
    {#each bezi as u (u.id)}
      <li>
        <div class="riadok">
          <Kvet p={u.p} v={74} stoji={u.stav !== 'stahuje' || !rad.bezi} />
          <div class="co"><h2 class="jeden">{u.nazov}</h2><p class="tlmene">{u.pod}</p><p class="cisla stav">{stav(u)}</p></div>
          <b class="perc cisla">{Math.round(u.p * 100)} %</b>
          <button class="tl tiche ikona" onclick={() => (u.stav = u.stav === 'stahuje' ? 'pauza' : 'stahuje', (u.rychlost ||= 5.2))} aria-label={u.stav === 'stahuje' ? 'Pozastaviť' : 'Sťahovať'} title={u.stav === 'stahuje' ? 'Pozastaviť' : 'Sťahovať hneď'}><Ikona meno={u.stav === 'stahuje' ? 'pauza' : 'hrat'} /></button>
          <button class="tl tiche ikona" class:hore={otvorena === u.id} onclick={() => (otvorena = otvorena === u.id ? null : u.id)} aria-expanded={otvorena === u.id} aria-label="Zvuk a titulky" title="Zvuk a titulky"><Ikona meno="dole" /></button>
          <button class="tl tiche ikona" onclick={() => (rad.ulohy = rad.ulohy.filter((x) => x !== u))} aria-label="Odstrániť" title="Odstrániť"><Ikona meno="x" /></button>
        </div>
        {#if otvorena === u.id}
          <div class="stopy"><span class="tlmene">Do súboru pôjde</span>{#each u.stopy as s (s[0])}<button aria-pressed={s[1]} onclick={() => (s[1] = !s[1])}>{#if s[1]}<Ikona meno="fajka" v={16} />{/if}{s[0]}</button>{/each}</div>
        {/if}
      </li>
    {:else}
      <li class="nic"><Kvet p={0} v={120} /><h2>Nič sa nesťahuje</h2><p>Pri filme, seriáli alebo relácii v archíve klikni na Stiahnuť.</p><button class="tl hlavne" onclick={() => chod('program')}>Vybrať z TV programu</button></li>
    {/each}
  </ul>
  {#if nejde.z.length}
    <h2 class="medzi">Nedajú sa stiahnuť</h2>
    <div class="nejde">{#each nejde.z as n (n.id)}<div><Ikona meno="pozor" v={20} /><span><b>{n.nazov}</b><small>{n.pod}</small></span><p>{n.dovod}</p><button class="tl tiche ikona" onclick={() => (nejde.z = nejde.z.filter((x) => x !== n))} aria-label={`Skryť ${n.nazov}`} title="Skryť"><Ikona meno="x" v={18} /></button></div>{/each}</div>
  {/if}
  {#if hotove.length}
    <h2 class="medzi">Hotové</h2>
    <div class="hotove">{#each hotove as u (u.id)}<div class="karta"><span class="obr"><Obraz scena={u.scena} paleta={u.paleta} /></span><div><b class="jeden">{u.nazov}</b><small class="jeden">{u.pod}</small><small class="cisla">{velkost(u.gb)}</small></div><Kvet p={1} v={40} /></div>{/each}</div>
  {/if}
</div>

<style>
  li { padding: 16px 14px 16px 18px; border-radius: 16px; background: var(--plocha); } li + li { margin-top: 8px; }
  .nejde { display: grid; gap: 6px; } .nejde > div { display: flex; align-items: center; gap: 14px; padding: 8px 10px 8px 16px; border-radius: 14px; background: var(--plocha); color: var(--zle); } .nejde span { width: 280px; color: var(--text); } .nejde p { flex: 1; color: var(--text); }
  .riadok { display: flex; align-items: center; gap: 18px; } .co { flex: 1; } .co h2 { font-size: 18px; } .co p { font-size: 14px; } .stav { color: var(--text-2); margin-top: 3px; }
  .perc { font: 820 26px var(--pismo-titul); min-width: 84px; text-align: right; } .hore :global(svg) { transform: rotate(180deg); }
  .stopy { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin: 14px 0 2px 92px; font-size: 14px; } .stopy > span { margin-right: 4px; }
  .stopy button { display: inline-flex; align-items: center; gap: 6px; height: 32px; padding: 0 13px; border-radius: 16px; font-weight: 600; font-size: 14px; color: var(--text-3); box-shadow: inset 0 0 0 1.500px var(--ciara); } .stopy button:hover { color: var(--text); }
  .stopy [aria-pressed='true'] { background: var(--akcent-jemny); color: var(--akcent-text); box-shadow: none; }
  .medzi { margin: 34px 0 12px; } .hotove { display: grid; grid-template-columns: repeat(auto-fill, minmax(320px, 1fr)); gap: 12px; }
  .karta { display: grid; grid-template-columns: 96px minmax(0, 1fr) auto; gap: 14px; align-items: center; padding: 10px 16px 10px 10px; border-radius: 14px; background: var(--plocha); } .obr { position: relative; aspect-ratio: 16 / 10; border-radius: 9px; }
  b, small { display: block; } b { font-weight: 650; } small { font-size: 13px; color: var(--text-3); }
  .nic { display: grid; justify-items: center; gap: 10px; padding: 44px 0; text-align: center; color: var(--text-2); } 
  @media (max-width: 700px) { .riadok { gap: 8px; } .riadok > :global(svg) { width: 52px; height: 52px; } .co h2 { white-space: normal; font-size: 16px; } .riadok .tl { width: 34px; } li { padding-inline: 0; } .perc { display: none; } .stopy { margin-left: 0; } .hotove { grid-template-columns: minmax(0, 1fr); } }
</style>
