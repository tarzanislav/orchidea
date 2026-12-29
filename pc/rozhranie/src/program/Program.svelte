<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import PrazdneMiesto from '../komponenty/PrazdneMiesto.svelte'
  import KartaRelacie from '../komponenty/program/KartaRelacie.svelte'
  import ProgramTv from '../komponenty/program/ProgramTv.svelte'
  import type { RelaciaTv } from '../komponenty/program/tv'
  import { S, trvanie } from '../lib/slovnik'
  import { archiv, oz, relacii, vofronte, type Skutocna } from './oznacenie.svelte'
  import { MOJ, S_ARCHIVOM, VSETKY, vyber } from './stanice.svelte'
  import { app, chod, kedy, obnov, oznam, pamat, urob } from './stav.svelte'
  import { dni, ineDni, modelTv } from './tv.svelte'
  /* TV program: stránka je tá istá ako v návrhu, tu dostane skutočné stanice a úkony. */
  const model = modelTv(), m = model.m
  $effect(() => {
    if (!Number.isFinite(model.koniec)) return
    const c = setTimeout(() => void obnov(), Math.min(3600, Math.max(20, model.koniec - (app.stav?.teraz ?? 0) + 1)) * 1000)
    return () => clearTimeout(c)
  })
  $effect(() => () => { oz.rezim = false })
  const skupiny = $derived([...(vyber.bez ? [] : [{ id: MOJ, text: 'Môj program' }]), { id: VSETKY, text: 'Všetky' }, ...(vyber.bez ? [] : [{ id: S_ARCHIVOM, text: 'S archívom' }]), ...vyber.kategorie.map((k) => ({ id: k.id, text: k.meno }))])
  function den(d: string) { app.den = +d; void obnov() }
  async function klik(r: Skutocna, sprava: string) { await urob('relacia', { stanica: r.s.id, od: r.od, urob: 'klik' }); oznam(`${r.nazov}: ${sprava}`) }
</script>

{#snippet pridaj()}<button class="tl hlavne" onclick={() => (app.prihlasenie = true)}><Ikona meno="osoba" v={18} />Pridať IPTV</button>{/snippet}

{#snippet nic()}
  {#if !app.stanice.length}
    {#if vyber.bez && app.stav?.stranky_nejdu}<PrazdneMiesto ikona="pozor" kresba="bez-internetu" nadpis="Program staníc sa nepodarilo načítať" text="Skontroluj internet, o chvíľu to skúsim znova." />
    {:else if app.stav?.stanice && !vyber.bez}<PrazdneMiesto ikona="program" kresba="prazdny-stol" nadpis="V účte nie sú žiadne stanice" />
    {:else}<PrazdneMiesto ikona="program" kresba="nacitavam-program" nadpis={vyber.bez ? 'Načítavam program staníc …' : 'Načítavam stanice …'} caka />{/if}
  {:else if vyber.hladat}<PrazdneMiesto ikona="hladat" kresba="nic-sa-nenaslo" nadpis="Takú stanicu tu nemáš" text="Skús kratší názov."><button class="tl" onclick={() => (vyber.hladat = '')}>{S.vsetko}</button></PrazdneMiesto>
  {:else if vyber.skupina === MOJ}<PrazdneMiesto ikona="program" kresba="vyber-si-stanice" nadpis="Môj program je zatiaľ prázdny" text="Vyber si stanice, ktoré naozaj sleduješ, a zoraď ich podľa seba."><button class="tl hlavne" onclick={() => chod('mojprogram')}>Zostaviť Môj program</button><button class="tl" onclick={() => vyber.vyber(VSETKY)}>{S.vsetko}</button></PrazdneMiesto>
  {:else}<PrazdneMiesto ikona="program" kresba="nic-sa-nenaslo" nadpis="V tejto skupine nie je žiadna stanica"><button class="tl" onclick={() => vyber.vyber(VSETKY)}>{S.vsetko}</button></PrazdneMiesto>{/if}
{/snippet}

{#snippet karta(r: RelaciaTv, pri: DOMRect, zavri: () => void)}
  {@const s = r as Skutocna}
  {@const x = s.x}
  {@const neda = oz.neda(s)}
  <KartaRelacie {r} {pri} {zavri} riadok={`${r.s.nazov}, ${kedy(r.od).replace(/\S+$/, '')}${r.cas} – ${r.casDo}`} udaj={[x.rok, `${r.trvanie}${x.reklamy ? `, z toho asi ${trvanie(x.reklamy)} reklám` : ''}`, r.s.pod.split(' · ')[1]].filter(Boolean).join(' · ')}>
    {#snippet znaky()}<div class="znaky">{#each m.znaky(r) as z (z.text)}<span class={z.trieda}><Ikona meno={z.ikona} v={15} />{z.text}</span>{/each}</div>{/snippet}
    {#snippet akcie()}
      {#if vyber.bez}<p class="male tlmene">Stiahnuť sa dá až s IPTV.</p>{@render pridaj()}
      {:else if vofronte(x)}<button class="tl" onclick={() => klik(s, 'odobraté')}><Ikona meno="x" v={18} />{x.stav === 'oznacena' ? 'Nesťahovať' : 'Odobrať z Na stiahnutie'}</button>{#if x.stav !== 'oznacena'}<button class="tl hlavne" onclick={() => chod('stahovanie')}>Otvoriť Na stiahnutie</button>{/if}
      {:else if x.stav === 'uloha'}<button class="tl hlavne" onclick={() => chod('stahovanie')}><Ikona meno="stiahnut" v={18} />Otvoriť Sťahovanie</button>
      {:else}<button class="tl hlavne" disabled={!!neda} onclick={() => klik(s, x.stav === 'buduca' ? 'stiahne sa po odvysielaní' : 'pridané do Na stiahnutie')}><Ikona meno="stiahnut" v={18} />{x.stav === 'buduca' && archiv(r.s.id) ? 'Stiahnuť po odvysielaní' : S.stiahnut}</button>{#if neda}<p class="male tlmene">{neda}</p>{/if}{/if}
    {/snippet}
  </KartaRelacie>
{/snippet}

<ProgramTv {m} zobrazenia={['stlpce', 'temy', 'zoznam', ...(m.zostavy.length ? ['odporucane'] : [])]} zobrazenie={app.zobrazenie} zmenZobrazenie={(z) => { app.zobrazenie = z; pamat.pis('zobrazenie', z) }}
  {skupiny} skupina={vyber.skupina} zmenSkupinu={(s) => vyber.vyber(s)} zostavit={!vyber.bez && vyber.skupina === MOJ ? () => chod('mojprogram') : undefined}
  dni={dni()} inyDen={ineDni()} zmenDen={den}
  ucely={vyber.bez || !app.stanice.length ? [] : [{ id: 'stiahnut', nazov: 'Na stiahnutie', pocet: oz.zmeny.size, je: oz.rezim, popis: 'Zapni a poklikaj relácie. Čo sa ešte neodvysielalo, stiahne sa po skončení.', prepni: () => (oz.rezim = !oz.rezim) }]}
  potvrdit={{ pocet: oz.zmeny.size, slovo: relacii(oz.zmeny.size).replace(/^\S+\s/, ''), urob: () => void oz.potvrd(), zrus: () => oz.zrus() }}
  akcia={vyber.bez ? pridaj : undefined} prazdne={vyber.stanice.length ? undefined : nic} {karta} />

<style>
  .znaky { display: flex; flex-wrap: wrap; gap: 4px 14px; margin-top: 10px; font-weight: 650; font-size: 13.5px; color: var(--akcent-text); } .znaky:empty { display: none; } .znaky span { display: flex; align-items: center; gap: 6px; } .poz { color: var(--dobre); } .mas { color: var(--zlata-text); }
  .tl:disabled { opacity: 0.45; cursor: default; } p { align-self: center; }
</style>
