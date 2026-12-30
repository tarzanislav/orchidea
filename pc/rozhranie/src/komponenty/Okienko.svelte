<script lang="ts">
  import { app, zvacsi } from '../lib/stav.svelte'
  import { teraz } from '../lib/udaje'
  import Obraz from './Obraz.svelte'
  import Roh from './prehravac/Roh.svelte'
  const h = $derived(app.hra!)
  const o = $derived(h.titul ?? h.stanica!)
</script>

{#snippet obraz()}<Obraz scena={o.scena} paleta={o.paleta} />{/snippet}
<Roh popis={h.stanica ? `${h.nazov}${teraz(h.stanica) ? `: ${teraz(h.stanica)!.nazov}` : ''}` : h.nazov} zvacsi={() => zvacsi(true)} skry={() => zvacsi(false, false)} {obraz} />
