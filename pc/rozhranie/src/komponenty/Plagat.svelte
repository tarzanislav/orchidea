<script lang="ts">
  import { app, otvor } from '../lib/stav.svelte'
  import type { Titul } from '../lib/udaje'
  import Obraz from './Obraz.svelte'
  import PlagatKarta from './PlagatKarta.svelte'
  /** Plagát klikacieho návrhu: vymyslený titul v spoločnej karte. */
  let { t, sirka }: { t: Titul; sirka?: number } = $props()
  const uid = $props.id()
</script>

{#snippet kresba()}<Obraz scena={t.scena} paleta={t.paleta} />{/snippet}
<PlagatKarta nazov={t.nazov} pod={`${t.rok} · ${t.druh === 'serial' ? t.dlzka : t.zaner[0]}`} obraz={app.ano.plagaty ? kresba : undefined} sNazvom znacka={t.nove ? 'Nové' : ''} chcem={app.chcem.includes(t.id)} pozrete={app.pozrete.includes(t.id)} priebeh={t.priebeh} {sirka} prelet={app.prelet === uid} otvor={() => { app.prelet = uid; otvor(t) }} />
