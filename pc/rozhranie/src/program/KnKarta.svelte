<script lang="ts">
  import PlagatKarta from '../komponenty/PlagatKarta.svelte'
  import { obrazky, titulKn, znacky } from './kn.svelte'
  import type { KnTitul } from './most'
  /** Titul z Kinovny v spoločnej karte plagátu. */
  let { t, prelet = false, sirka, otvor }: { t: KnTitul; prelet?: boolean; sirka?: number; otvor: () => void } = $props()
  const plagat = $derived(obrazky.daj('plagat', titulKn(t).kluc))
  const dielov = (n: number) => `${n} ${n === 1 ? 'nový diel' : n < 5 ? 'nové diely' : 'nových dielov'}`
  const pod = $derived(t.podnazov ?? [t.rok, t.zaner?.split(/[,/|]/)[0]?.trim() || (t.druh === 'serial' && t.nepozretych && t.rozpozerane ? dielov(t.nepozretych) : t.kvalita[0])].filter(Boolean).join(' · '))
</script>

{#snippet obrazok()}<img src={plagat} alt="" />{/snippet}
<PlagatKarta id={`t-${t.kluc}`} nazov={t.nazov} {pod} obraz={plagat ? obrazok : undefined} znacka={t.zamknute ? 'Zamknuté' : ''} chcem={znacky.je(t, 'chcem')} pozrete={znacky.je(t, 'pozrete')} priebeh={t.rozpozerane} {sirka} {prelet} {otvor} />
