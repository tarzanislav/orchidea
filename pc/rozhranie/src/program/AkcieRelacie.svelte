<script lang="ts">
  import Ikona from '../komponenty/Ikona.svelte'
  import { S } from '../lib/slovnik'
  import { archiv, klik, oz, vofronte, type Skutocna } from './oznacenie.svelte'
  import { vyber } from './stanice.svelte'
  import { app, chod } from './stav.svelte'
  /** Čo sa dá s reláciou urobiť: tlačidlá karty v TV programe aj panela v Živej TV. */
  let { s, kratko = false }: { s: Skutocna; /** úzky panel: dlhé texty sú v bubline */ kratko?: boolean } = $props()
  const x = $derived(s.x), neda = $derived(oz.neda('stiahnut', s))
</script>

{#if vyber.bez}<p class="male tlmene">Stiahnuť sa dá až s IPTV.</p><button class="tl hlavne" onclick={() => (app.prihlasenie = true)}><Ikona meno="osoba" v={18} />Pridať IPTV</button>
{:else if vofronte(x)}<button class="tl" onclick={() => klik('stiahnut', s)}><Ikona meno="x" v={18} />{x.stav === 'oznacena' ? 'Nesťahovať' : kratko ? 'Odobrať' : 'Odobrať z Na stiahnutie'}</button>{#if x.stav !== 'oznacena'}<button class="tl hlavne" onclick={() => chod('stahovanie')}>Otvoriť Na stiahnutie</button>{/if}
{:else if x.stav === 'uloha'}<button class="tl hlavne" onclick={() => chod('stahovanie')}><Ikona meno="stiahnut" v={18} />Otvoriť Sťahovanie</button>
{:else}<button class="tl hlavne" title={x.stav === 'buduca' ? 'Stiahne sa, keď sa relácia skončí' : undefined} disabled={!!neda} onclick={() => klik('stiahnut', s)}><Ikona meno="stiahnut" v={18} />{x.stav === 'buduca' && archiv(s.s.id) && !kratko ? 'Stiahnuť po odvysielaní' : S.stiahnut}</button>{/if}
{#if !oz.neda('pozriet', s)}<button class="tl" aria-pressed={x.zhliadnut} onclick={() => klik('pozriet', s)}><Ikona meno={x.zhliadnut ? 'fajka' : 'oko'} v={18} />Na zhliadnutie</button>{/if}
{#if neda && !vyber.bez && x.stav !== 'uloha'}<p class="male tlmene">{neda}</p>{/if}

<style>
  .tl:disabled { opacity: 0.45; cursor: default; } p { align-self: center; }
</style>
