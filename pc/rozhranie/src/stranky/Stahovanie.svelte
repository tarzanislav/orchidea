<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import Kvet from '../komponenty/Kvet.svelte'
  import Obraz from '../komponenty/Obraz.svelte'
  import { tok, trvanie, velkost } from '../lib/slovnik'
  import { chod, nejde, oznam, pozeraSa, rad, rychlost } from '../lib/stav.svelte'
  import { tituly, type Uloha } from '../lib/udaje'
  import CakaKarta from '../komponenty/stiahnute/CakaKarta.svelte'
  import Stiahnute from '../komponenty/stiahnute/Stiahnute.svelte'
  import Strihac from '../komponenty/stiahnute/Strihac.svelte'
  import type { Hotova } from '../komponenty/stiahnute/stiahnute'
  import { hotove as subory, obrazTitulu, prehravac, rezanie } from '../navrh/stiahnute.svelte'
  let otvorena = $state<number | null>(1)
  const bezi = $derived(rad.ulohy.filter((u) => u.stav !== 'hotove'))
  let zalozka = $state<'caka' | 'hotove'>('caka')
  const zvuk = (v: string[], od: number) => v.map((meno, i) => ({ id: od + i, meno, oznacena: !meno.startsWith('zvukový') }))
  let front = $state(['mesto', 'lad', 'linka', 'kvet'].flatMap((id, i) => { const t = tituly.find((x) => x.id === id); return t ? [{ t, pod: ['Lipa TV · včera 23:05 · 2 h 10 min', 'Orbis · včera 20:10 · 1 h 40 min', 'Orbis Dva · po 21:35 · 58 min', 'Fatra 2 · ne 19:00 · 52 min'][i]!, vKinovni: i === 1 ? 'Už máš v Kinovni' : undefined, zvuk: zvuk(['slovenčina', 'pôvodný zvuk', 'zvukový opis'], 0), titulky: zvuk(['slovenčina'], 10) }] : [] }))
  let strih = $state.raw<{ h: Hotova; celkom: number; relacia: [number, number]; p: ReturnType<typeof prehravac>; r: ReturnType<typeof rezanie>; titul: string } | null>(null)
  let od = $state(0), po = $state(0)
  function orez(h: Hotova) {
    const x = subory.z.find((y) => y.id === h.id)!
    strih?.p.koniec()
    ;[od, po] = x.relacia
    strih = { h, celkom: x.celkom, relacia: x.relacia, p: prehravac(x.celkom, x.relacia[0]), r: rezanie(), titul: x.titul }
  }
  const zavri = () => { strih?.p.koniec(); strih = null }
  const n = (x: number) => x.toLocaleString('sk', { maximumFractionDigits: 1 })
  const min = (u: Uloha) => Math.max(1, Math.round((u.gb * (1 - u.p) * 1000) / u.rychlost / 60))
  const caka = (u: Uloha) => pozeraSa() && u.pod.startsWith('Z archívu')
  const stav = (u: Uloha) => u.stav === 'stahuje' && rad.bezi && caka(u) ? 'Čaká, kým sa pozerá, potom bude pokračovať samo' : u.stav === 'stahuje' ? (rad.bezi ? `${n(u.p * u.gb)} z ${velkost(u.gb)}, zostáva ${trvanie(min(u))}` : 'Pozastavené') : u.stav === 'pauza' ? 'Pozastavené' : `Čaká v poradí, ${velkost(u.gb)}`
</script>

{#snippet scena()}{#if strih}{@const t = obrazTitulu(strih.titul)}<Obraz scena={t.scena} paleta={t.paleta} />{/if}{/snippet}
{#snippet editor()}{#if strih}<Strihac h={strih.h} celkom={strih.celkom} znacky={strih.relacia} bind:od bind:po p={strih.p} priebeh={strih.r.p} obraz={scena} orez={strih.r.spusti} vrat={() => (strih!.r.p.stav = 'vyber')} nechaj={() => { subory.z.find((x) => x.id === strih!.h.id)!.stav = 'orezana'; zavri(); oznam('Orezaný súbor je na mieste pôvodného') }} {zavri} />{/if}{/snippet}

<div class="stranka" class:plna={zalozka === 'hotove'}>
  <div class="hlava"><h1>Sťahovanie</h1>
    <div class="segment" role="tablist" aria-label="Sťahovanie">{#each [['caka', 'Na stiahnutie', front.length], ['hotove', 'Stiahnuté', subory.z.length]] as const as [id, t, n] (id)}<button role="tab" aria-selected={zalozka === id} onclick={() => { zalozka = id; zavri() }}>{t} <span class="cisla">{n}</span></button>{/each}</div>
    <span class="tlmene cisla">{tok(rychlost())}</span><span class="volno"></span>
    <button class="tl" onclick={() => oznam('Otvára sa priečinok Videá › ORCHIDEA')}><Ikona meno="priecinok" v={18} />Otvoriť priečinok</button>
    <button class="tl" onclick={() => (rad.bezi = !rad.bezi)}><Ikona meno={rad.bezi ? 'pauza' : 'hrat'} v={18} />{rad.bezi ? 'Pozastaviť všetko' : 'Pokračovať'}</button></div>
  {#if zalozka === 'hotove'}
    <Stiahnute polozky={subory.z} vybrana={strih?.h.id ?? null} {orez} hraj={(h) => oznam(`Prehráva sa ${h.nazov}`)} ukaz={() => oznam('Otvára sa priečinok Videá › ORCHIDEA')} odober={(h) => (subory.z = subory.z.filter((x) => x.id !== h.id))} {editor} />
  {:else}
  <ul class="ulohy">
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
  {#if front.length}
    <div class="medzi nadpis"><h2>Na stiahnutie <span class="tlmene cisla">{front.length}</span></h2><span class="volno"></span><button class="tl hlavne" onclick={() => oznam('Do sťahovania pribudli štyri položky')}><Ikona meno="stiahnut" v={18} />Stiahnuť všetko</button></div>
    <ul class="front">{#each front as f (f.t.id)}
      {#snippet plagat()}<Obraz scena={f.t.scena} paleta={f.t.paleta} />{/snippet}
      <CakaKarta c={{ id: f.t.id, nazov: f.t.nazov, pod: f.pod, obraz: plagat, udaje: [f.t.rok, ...f.t.zaner].join(' · '), hodnotenie: f.t.hodnotenie.toLocaleString('sk'), popis: f.t.popis, vKinovni: f.vKinovni, zvuk: f.zvuk, titulky: f.titulky }} stopa={(id) => { const s = [...f.zvuk, ...f.titulky].find((x) => x.id === id)!; s.oznacena = !s.oznacena }} stiahni={() => { oznam(`${f.t.nazov} sa začne sťahovať`); front = front.filter((x) => x !== f) }} odober={() => (front = front.filter((x) => x !== f))} />{/each}</ul>
  {/if}
  {#if nejde.z.length}
    <h2 class="medzi">Nedajú sa stiahnuť</h2>
    <div class="nejde">{#each nejde.z as n (n.id)}<div><Ikona meno="pozor" v={20} /><span><b>{n.nazov}</b><small>{n.pod}</small></span><p>{n.dovod}</p><button class="tl tiche ikona" onclick={() => (nejde.z = nejde.z.filter((x) => x !== n))} aria-label={`Skryť ${n.nazov}`} title="Skryť"><Ikona meno="x" v={18} /></button></div>{/each}</div>
  {/if}
  {/if}
</div>

<style>
  .plna { display: flex; flex-direction: column; height: 100%; padding-bottom: 20px; }
  .segment { display: flex; padding: 3px; border-radius: 12px; background: var(--plocha-2); } .segment button { height: 36px; padding: 0 17px; border-radius: 10px; font-weight: 650; font-size: 15px; color: var(--text-2); } .segment span { margin-left: 3px; opacity: 0.7; } .segment [aria-selected='true'] { background: var(--plocha); color: var(--text); box-shadow: 0 1px 4px rgb(0 0 0 / 0.14); }
  .front { display: grid; grid-template-columns: repeat(auto-fill, minmax(430px, 1fr)); gap: 12px; } .nadpis { display: flex; align-items: center; gap: 12px; } .nadpis .volno { flex: 1; }
  .ulohy li { padding: 16px 14px 16px 18px; border-radius: 16px; background: var(--plocha); } .ulohy li + li { margin-top: 8px; }
  .nejde { display: grid; gap: 6px; } .nejde > div { display: flex; align-items: center; gap: 14px; padding: 8px 10px 8px 16px; border-radius: 14px; background: var(--plocha); color: var(--zle); } .nejde span { width: 280px; color: var(--text); } .nejde p { flex: 1; color: var(--text); }
  .riadok { display: flex; align-items: center; gap: 18px; } .co { flex: 1; } .co h2 { font-size: 18px; } .co p { font-size: 14px; } .stav { color: var(--text-2); margin-top: 3px; }
  .perc { font: 820 26px var(--pismo-titul); min-width: 84px; text-align: right; } .hore :global(svg) { transform: rotate(180deg); }
  .stopy { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin: 14px 0 2px 92px; font-size: 14px; } .stopy > span { margin-right: 4px; }
  .stopy button { display: inline-flex; align-items: center; gap: 6px; height: 32px; padding: 0 13px; border-radius: 16px; font-weight: 600; font-size: 14px; color: var(--text-3); box-shadow: inset 0 0 0 1.500px var(--ciara); } .stopy button:hover { color: var(--text); }
  .stopy [aria-pressed='true'] { background: var(--akcent-jemny); color: var(--akcent-text); box-shadow: none; }
  .medzi { margin: 34px 0 12px; }
  b, small { display: block; } b { font-weight: 650; } small { font-size: 13px; color: var(--text-3); }
  .nic { display: grid; justify-items: center; gap: 10px; padding: 44px 0; text-align: center; color: var(--text-2); } 
  @media (max-width: 700px) { .riadok { gap: 8px; } .riadok > :global(svg) { width: 52px; height: 52px; } .co h2 { white-space: normal; font-size: 16px; } .riadok .tl { width: 34px; } li { padding-inline: 0; } .perc { display: none; } .stopy { margin-left: 0; } .front { grid-template-columns: minmax(0, 1fr); } }
</style>
