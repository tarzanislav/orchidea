<script lang="ts">
  import { kresli, type Paleta, type Scena } from '../lib/scena'
  let { scena, paleta, semienko = 3 }: { scena: Scena; paleta: Paleta; semienko?: number } = $props()
  const kod = $derived(kresli(scena, paleta, semienko))
</script>

<div class="obraz">{@html kod}</div>

<style>
  .obraz { position: absolute; inset: 0; overflow: hidden; border-radius: inherit; }
  .obraz :global(svg) { width: 100%; height: 100%; }
</style>
