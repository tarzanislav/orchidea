<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import { S } from '../lib/slovnik'
  import { hrajRelaciu, hrajStanicu } from './hra.svelte'
  import { archiv, klik, oz, vofronte, type Skutocna } from './oznacenie.svelte'
  import { vyber } from './stanice.svelte'
  import { app, chod } from './stav.svelte'
  /** Čo sa dá s reláciou urobiť: tlačidlá karty v TV programe aj panela v Živej TV. */
  let { s, kratko = false }: { s: Skutocna; /** úzky panel: dlhé texty sú v bubline */ kratko?: boolean } = $props()
  const x = $derived(s.x), neda = $derived(oz.neda('stiahnut', s))
  const teraz = $derived(app.stav?.teraz ?? 0), cudzia = $derived(s.s.id.startsWith('~'))
  const zArchivu = $derived(s.od <= teraz && (x.stiahnute || s.od > teraz - archiv(s.s.id) * 86400)), hra = $derived(!vyber.bez && !cudzia && s.od <= teraz && (s.do > teraz || zArchivu))
  /** V prehrávaní je hlavné Prehrať, ostatné je vedľa. */
  const trieda = $derived(hra ? 'tl' : 'tl hlavne')
</script>

{#if hra}<button class="tl hlavne" onclick={() => (s.do > teraz ? hrajStanicu(s.s, !kratko) : hrajRelaciu(s.s.id, s.od, s.do))}><Ikona meno="hrat" v={18} />{S.prehrat}</button>
  {#if s.do > teraz && zArchivu && teraz - s.od > 240}<button class="tl" onclick={() => hrajRelaciu(s.s.id, s.od, s.do, !kratko)}><Ikona meno="archiv" v={18} />{S.odZaciatku}</button>{/if}{/if}
{#if vyber.bez}<p class="male tlmene">Stiahnuť sa dá až s IPTV.</p><button class="tl hlavne" onclick={() => (app.prihlasenie = true)}><Ikona meno="osoba" v={18} />Pridať IPTV</button>
{:else if vofronte(x)}<button class="tl" onclick={() => klik('stiahnut', s)}><Ikona meno="x" v={18} />{x.stav === 'oznacena' ? 'Nesťahovať' : kratko ? 'Odobrať' : 'Odobrať z Na stiahnutie'}</button>{#if x.stav !== 'oznacena' && !(hra && kratko)}<button class={trieda} onclick={() => chod('stahovanie')}>Otvoriť Na stiahnutie</button>{/if}
{:else if x.stav === 'uloha'}<button class={trieda} onclick={() => chod('stahovanie')}><Ikona meno="stiahnut" v={18} />Otvoriť Sťahovanie</button>
{:else if hra && kratko}<button class="tl ikona" disabled={!!neda} onclick={() => klik('stiahnut', s)} aria-label={S.stiahnut} title={neda || (x.stav === 'buduca' ? 'Stiahnuť, keď sa relácia skončí' : S.stiahnut)}><Ikona meno="stiahnut" v={18} /></button>
{:else}<button class={trieda} title={x.stav === 'buduca' ? 'Stiahne sa, keď sa relácia skončí' : undefined} disabled={!!neda} onclick={() => klik('stiahnut', s)}><Ikona meno="stiahnut" v={18} />{x.stav === 'buduca' && archiv(s.s.id) && !kratko ? 'Stiahnuť po odvysielaní' : S.stiahnut}</button>{/if}
{#if !oz.neda('pozriet', s)}<button class="tl" class:ikona={hra && kratko} aria-pressed={x.zhliadnut} onclick={() => klik('pozriet', s)} aria-label="Na zhliadnutie" title={hra && kratko ? 'Na zhliadnutie' : undefined}><Ikona meno={x.zhliadnut ? 'fajka' : 'oko'} v={18} />{#if !(hra && kratko)}Na zhliadnutie{/if}</button>{/if}
{#if neda && !hra && !vyber.bez && x.stav !== 'uloha'}<p class="male tlmene">{neda}</p>{/if}

<style>
  .tl:disabled { opacity: 0.45; cursor: default; } p { align-self: center; }
</style>
