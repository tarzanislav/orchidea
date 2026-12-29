<script lang="ts">
  import type { Snippet } from 'svelte'
  import { app } from '../lib/stav.svelte'
  import type { MenoIkony } from './Ikona.svelte'
  import PrazdneMiesto from './PrazdneMiesto.svelte'
  /** Prázdne miesto klikacieho návrhu; kresby sa dajú vypnúť v Čo zobraziť. */
  let { ikona, kresba = 'nic-sa-nenaslo', nadpis, text, children }: { ikona: MenoIkony; kresba?: string; nadpis: string; text: string; children?: Snippet } = $props()
</script>

<PrazdneMiesto {ikona} kresba={app.ano.kresby ? kresba : undefined} {nadpis} {text} {children} />
