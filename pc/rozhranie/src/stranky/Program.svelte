<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import Prazdne from '../komponenty/Prazdne.svelte'
  import KartaRelacie from '../komponenty/program/KartaRelacie.svelte'
  import ProgramTv from '../komponenty/program/ProgramTv.svelte'
  import type { RelaciaTv } from '../komponenty/program/tv'
  import { S, dniArchivu, trvanie } from '../lib/slovnik'
  import { app, chod, hrajStanicu, otvor, oznam, prepniPozriet, staniceSkupiny } from '../lib/stav.svelte'
  import { UCELY, oz, potvrd, relacii, spolu, stiahniRelaciu, vPozriet, zrus } from '../lib/oznacovanie.svelte'
  import { TERAZ, reklamy, skupiny, tituly, vZdroji, type Relacia } from '../lib/udaje'
  import { DNI, INE_DNI, modelNavrhu, zdroj } from '../navrh/program.svelte'
  let den = $state('Dnes')
  const m = $derived(modelNavrhu(den))
  const mozne = (v: string[]) => v.map((x) => ({ id: x, text: x }))
  const vKinovni = (r: Relacia) => (app.ano.kinovna ? tituly.find((t) => t.nazov === r.nazov && vZdroji(t, 'Kinovna')) : undefined)
  const POPIS = { stiahnut: 'Zapni a poklikaj relácie. Čo sa ešte neodvysielalo, stiahne sa po skončení.', pozriet: 'Zapni a poklikaj relácie. Čo už bolo, prehrá sa z archívu, na zvyšok ťa upozorním.' }
  $effect(() => () => { oz.rezim = null })
</script>

{#snippet nic()}<Prazdne ikona="program" kresba="vyber-si-stanice" nadpis="Môj program je zatiaľ prázdny" text="Vyber si stanice, ktoré naozaj sleduješ, a zoraď ich podľa seba."><button class="tl hlavne" onclick={() => chod('mojprogram')}>Zostaviť Môj program</button><button class="tl" onclick={() => (app.skupinaProgramu = 'Všetky')}>{S.vsetko}</button></Prazdne>{/snippet}

{#snippet karta(x: RelaciaTv, pri: DOMRect, zavri: () => void)}
  {@const [s, r] = zdroj(x)}
  {@const rek = app.ano.reklamy ? reklamy(s, r) : 0}
  <KartaRelacie r={x} {pri} {zavri} riadok={`${s.nazov}, ${den.toLowerCase()} ${x.cas} – ${x.casDo}`} udaj={`${x.trvanie}${rek ? `, z toho asi ${trvanie(rek)} reklám` : ''} · ${s.archiv ? `archív ${dniArchivu(s.archiv)}` : dniArchivu(0)}`}>
    {#snippet akcie()}
      {#if r.od <= TERAZ && (s.archiv || r.do > TERAZ)}<button class="tl hlavne" onclick={() => hrajStanicu(s)}><Ikona meno="hrat" v={18} />{S.prehrat}</button>
      {#if r.do > TERAZ && TERAZ - r.od > 4 && s.archiv}<button class="tl" onclick={() => { hrajStanicu(s); oznam('Prehráva sa od začiatku relácie') }}><Ikona meno="archiv" v={18} />{S.odZaciatku}</button>{/if}
      {:else if r.od > TERAZ && app.ano.pripomenutia}<button class="tl hlavne" onclick={() => oznam(`Pripomeniem ti ${r.nazov} päť minút vopred`)}><Ikona meno="zvonec" v={18} />{S.pripomenut}</button>{/if}
      <button class="tl" disabled={!s.archiv} onclick={() => stiahniRelaciu(s, r)}><Ikona meno="stiahnut" v={18} />{S.stiahnut}</button>
      <button class="tl" aria-pressed={vPozriet(s, r)} onclick={() => { prepniPozriet(s.id, r.od); oznam(vPozriet(s, r) ? `${r.nazov}: na zhliadnutie` : `${r.nazov}: odobraté`) }}><Ikona meno={vPozriet(s, r) ? 'fajka' : 'oko'} v={18} />Na zhliadnutie</button>
      {#if vKinovni(r)}<button class="tl" onclick={() => otvor(vKinovni(r)!, true)}><Ikona meno="film" v={18} />Otvoriť v Kinovni</button>{/if}
    {/snippet}
  </KartaRelacie>
{/snippet}

<ProgramTv {m} zobrazenia={['stlpce', ...(app.ano.temy ? ['temy'] : []), ...(app.ano.zoznam ? ['zoznam'] : []), 'odporucane']} zobrazenie={app.zobrazenie} zmenZobrazenie={(z) => (app.zobrazenie = z as typeof app.zobrazenie)}
  skupiny={mozne(skupiny)} skupina={app.skupinaProgramu} zmenSkupinu={(s) => (app.skupinaProgramu = s)} zostavit={app.skupinaProgramu === 'Môj program' ? () => chod('mojprogram') : undefined}
  dni={mozne(DNI.includes(den) ? DNI : [den, ...DNI.slice(1)])} inyDen={mozne(INE_DNI)} zmenDen={(d) => (den = d)}
  ucely={UCELY.map((u) => ({ id: u.id, nazov: u.nazov, pocet: oz[u.id].length, je: oz.rezim === u.id, popis: POPIS[u.id], prepni: () => (oz.rezim = oz.rezim === u.id ? null : u.id) }))}
  potvrdit={{ pocet: spolu(), slovo: relacii(spolu()).replace(/^\S+\s/, ''), urob: potvrd, zrus }}
  prazdne={staniceSkupiny(app.skupinaProgramu).length ? undefined : nic} {karta} zavriOkno={() => !!app.velky || !!app.hladanie} />
