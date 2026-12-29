<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import KartaRelacie from '../komponenty/program/KartaRelacie.svelte'
  import ProgramTv from '../komponenty/program/ProgramTv.svelte'
  import type { RelaciaTv } from '../komponenty/program/tv'
  import { trvanie } from '../lib/slovnik'
  import AkcieRelacie from './AkcieRelacie.svelte'
  import BezStanic from './BezStanic.svelte'
  import { oz, relacii, type Skutocna, type Ucel } from './oznacenie.svelte'
  import { MOJ, vyber } from './stanice.svelte'
  import { app, chod, kedy, obnov, pamat } from './stav.svelte'
  import { dni, ineDni, modelTv, skupinyTv } from './tv.svelte'
  /* TV program: stránka je tá istá ako v návrhu, tu dostane skutočné stanice a úkony. */
  const model = modelTv(), m = model.m
  $effect(() => {
    if (!Number.isFinite(model.koniec)) return
    const c = setTimeout(() => void obnov(), Math.min(3600, Math.max(20, model.koniec - (app.stav?.teraz ?? 0) + 1)) * 1000)
    return () => clearTimeout(c)
  })
  $effect(() => () => { oz.rezim = null })
  const skupiny = $derived(skupinyTv())
  function den(d: string) { app.den = +d; void obnov() }
  const UCELY: { id: Ucel; nazov: string; popis: string }[] = [
    { id: 'stiahnut', nazov: 'Na stiahnutie', popis: 'Zapni a poklikaj relácie. Čo sa ešte neodvysielalo, stiahne sa po skončení.' },
    { id: 'pozriet', nazov: 'Na zhliadnutie', popis: 'Zapni a poklikaj relácie, ktoré si chceš pozrieť. Nič sa nesťahuje.' },
  ]
</script>

{#snippet pridaj()}<button class="tl hlavne" onclick={() => (app.prihlasenie = true)}><Ikona meno="osoba" v={18} />Pridať IPTV</button>{/snippet}

{#snippet nic()}<BezStanic />{/snippet}

{#snippet karta(r: RelaciaTv, pri: DOMRect, zavri: () => void)}
  {@const s = r as Skutocna}
  {@const x = s.x}
  <KartaRelacie {r} {pri} {zavri} riadok={`${r.s.nazov}, ${kedy(r.od).replace(/\S+$/, '')}${r.cas} – ${r.casDo}`} udaj={[x.rok, `${r.trvanie}${x.reklamy ? `, z toho asi ${trvanie(x.reklamy)} reklám` : ''}`, r.s.pod.split(' · ')[1]].filter(Boolean).join(' · ')}>
    {#snippet znaky()}<div class="znaky">{#each m.znaky(r) as z (z.text)}<span class={z.trieda}><Ikona meno={z.ikona} v={15} />{z.text}</span>{/each}</div>{/snippet}
    {#snippet akcie()}<AkcieRelacie {s} />{/snippet}
  </KartaRelacie>
{/snippet}

<ProgramTv {m} zobrazenia={['stlpce', 'temy', 'zoznam', ...(m.zostavy.length ? ['odporucane'] : [])]} zobrazenie={app.zobrazenie} zmenZobrazenie={(z) => { app.zobrazenie = z; pamat.pis('zobrazenie', z) }}
  {skupiny} skupina={vyber.skupina} zmenSkupinu={(s) => vyber.vyber(s)} zostavit={!vyber.bez && vyber.skupina === MOJ ? () => chod('mojprogram') : undefined}
  dni={dni()} inyDen={ineDni()} zmenDen={den}
  ucely={app.stanice.length ? UCELY.filter((u) => u.id === 'pozriet' || !vyber.bez).map((u) => ({ ...u, pocet: oz.zmeny[u.id].size, je: oz.rezim === u.id, prepni: () => (oz.rezim = oz.rezim === u.id ? null : u.id) })) : []}
  potvrdit={{ pocet: oz.spolu, slovo: relacii(oz.spolu).replace(/^\S+\s/, ''), urob: () => void oz.potvrd(), zrus: () => oz.zrus() }}
  akcia={vyber.bez ? pridaj : undefined} prazdne={vyber.stanice.length ? undefined : nic} {karta} />

<style>
  .znaky { display: flex; flex-wrap: wrap; gap: 4px 14px; margin-top: 10px; font-weight: 650; font-size: 13.5px; color: var(--akcent-text); } .znaky:empty { display: none; } .znaky span { display: flex; align-items: center; gap: 6px; } .poz { color: var(--dobre); } .mas { color: var(--zlata-text); }
</style>
