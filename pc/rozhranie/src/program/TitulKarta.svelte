<script lang="ts">
  import PlagatKarta from '../komponenty/PlagatKarta.svelte'
  import type { VodTitul } from './most'
  import { vod } from './vod.svelte'
  /** Skutočný film alebo seriál v spoločnej karte plagátu. */
  let { t, prelet, otvor }: { t: VodTitul; prelet: boolean; otvor: () => void } = $props()
  const plagat = $derived(vod.plagaty[t.kluc])
  const znacka = $derived(t.stav === 'front' ? 'Na stiahnutie' : t.stav === 'uloha' ? 'Sťahuje sa' : t.stiahnute ? 'Stiahnuté' : '')
</script>

{#snippet obrazok()}<img src={plagat} alt="" />{/snippet}
<PlagatKarta id={`t-${t.kluc}`} nazov={t.nazov} pod={[t.rok, t.zaner?.split(/[,/|]/)[0]?.trim()].filter(Boolean).join(' · ')} obraz={plagat ? obrazok : undefined} {znacka} chcem={t.chcem} pozrete={t.pozrete} priebeh={t.rozpozerane} {prelet} {otvor} />
